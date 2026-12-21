//! Claude Code session status on the Mac: the local server's messages, the tray of session rows
//! above the pet in the bottom-right corner, the jump to a session, sounds and hot keys. The status
//! logic itself lives in `winter-claude`.
//!
//! Everything here works whether snow is showing or paused. Only the lights part of the look needs
//! the overlays (see `StatusGlow`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSSound, NSWorkspace};
use objc2_foundation::NSString;
use winter_claude::limits;
use winter_claude::present::{self, CLAUDE_APP_BUNDLE, GHOSTTY_BUNDLE};
use winter_claude::tray::{self, Row, RowKind, Tray};
use winter_claude::{settings_file, Change, Decision, Host, PendingRequest, Server, ServerMsg, SessionState, Sessions};
use winter_core::AppSettings;
use winter_festive::{StatusGlow, DONE_BLINK};

use super::awake::{Hold, LidHold};
use super::corner::Corner;
use super::delegate::Delegate;
use super::hotkeys::{self, HotKeys};
use super::petart::{self, PetInfo};
use super::rowlook::RowState;
use super::with_app;

/// Port the hooks post to
pub const PORT: u16 = 47823;
/// Tag numbers from here on are tray rows; below are permission request ids
const ROW_BASE: u64 = 1 << 40;

/// Messages from the server threads, drained on the main thread
static INBOX: Mutex<Vec<ServerMsg>> = Mutex::new(Vec::new());

/// What a button in a tray row does. Its tag is `CardAction::tag(number, action)`, where the number
/// is a request id (the request buttons) or a row number (everything else).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardAction {
    Allow,
    AlwaysAllow,
    Deny,
    InTerminal,
    Open,
    Dismiss,
    /// Show or hide everything Claude said, in a tray row
    Expand,
    /// Open or close the reply box of a tray row
    Reply,
    /// Switch keeping the Mac awake for a tray row's session on or off
    Awake,
}

impl CardAction {
    const ALL: [CardAction; 9] = [
        CardAction::Allow,
        CardAction::AlwaysAllow,
        CardAction::Deny,
        CardAction::InTerminal,
        CardAction::Open,
        CardAction::Dismiss,
        CardAction::Expand,
        CardAction::Reply,
        CardAction::Awake,
    ];

    pub fn tag(number: u64, a: CardAction) -> isize {
        let i = CardAction::ALL.iter().position(|x| *x == a).unwrap_or(5) as u64;
        ((number << 4) | i) as isize
    }

    /// A tag no button carries (an action number past the list) reads as Expand, which is harmless
    pub fn decode(tag: isize) -> (u64, CardAction) {
        let t = tag as u64;
        (t >> 4, CardAction::ALL.get((t & 15) as usize).copied().unwrap_or(CardAction::Expand))
    }
}

/// What the number in a tag stands for
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// An open permission request (the server's id)
    Request(u64),
    /// A tray row (a number from `row_nos`)
    Row(u64),
}

fn target(n: u64) -> Target {
    if n >= ROW_BASE {
        Target::Row(n)
    } else {
        Target::Request(n)
    }
}

/// The session whose row has number `n`
fn session_of_row(row_nos: &HashMap<String, u64>, n: u64) -> Option<String> {
    row_nos.iter().find(|(_, v)| **v == n).map(|(k, _)| k.clone())
}

/// The newest open request: the largest id
fn newest_request(requests: &[PendingRequest]) -> Option<u64> {
    requests.iter().map(|r| r.id).max()
}

/// The pet with id `id`, else the first one
fn pick_pet<'a>(list: &'a [PetInfo], id: &str) -> Option<&'a PetInfo> {
    list.iter().find(|p| p.id == id).or(list.first())
}

/// Rows (unfolded) of a kind other than Working that appeared since the last call: true when one
/// did. `alerted` remembers, per session, the `seq` it was last alerted for.
fn new_alerts(rows: &[Row], seq_of: impl Fn(&str) -> Option<u64>, alerted: &mut HashMap<String, u64>) -> bool {
    let mut any = false;
    for r in rows.iter().filter(|r| r.kind != RowKind::Working) {
        let Some(seq) = seq_of(&r.session) else { continue };
        if alerted.get(&r.session) != Some(&seq) {
            alerted.insert(r.session.clone(), seq);
            any = true;
        }
    }
    any
}

/// A second click within this long after answering one request, on a DIFFERENT request, is taken
/// as a double click that landed on the row that slid under the pointer, and ignored
const ANSWER_GUARD: f64 = 0.4;

/// True when a click answering request `id` at `now` should be ignored: another request was
/// answered less than [`ANSWER_GUARD`] seconds ago
fn ignore_click_answer(last: Option<(u64, f64)>, id: u64, now: f64) -> bool {
    last.is_some_and(|(prev, at)| prev != id && now - at < ANSWER_GUARD)
}

/// Opening a row dismisses it only when it is news to read: a done or failed row. A working row,
/// a question or a permission request stays.
fn dismiss_on_open(state: SessionState, asks: bool) -> bool {
    match state {
        SessionState::Done => !asks,
        SessionState::Error => true,
        _ => false,
    }
}

/// How a reply reaches its session
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Delivery {
    /// Typed into the Ghostty terminal in the session's folder
    Ghostty,
    /// Typed into the tmux pane in the session's folder
    Tmux,
    /// Pasted into the session's chat in the Claude app
    ClaudeApp,
    /// Put on the clipboard and the session brought forward, to paste by hand
    ClipboardAndJump,
}

/// How to deliver a reply to session `id`. Ghostty and tmux find the terminal by folder, so when
/// another live session runs in the same folder on the same host the text could land in the wrong
/// one: then it goes on the clipboard instead. The Claude app (or an unknown host) gets the text
/// only when the session's chat can be found (`chat_found`, asked only then); otherwise it would
/// be pasted into whatever chat is in front.
fn reply_delivery(sessions: &Sessions, id: &str, chat_found: impl FnOnce() -> bool) -> Delivery {
    let Some(s) = sessions.get(id) else { return Delivery::ClipboardAndJump };
    let shared = sessions.list().iter().any(|o| o.id != s.id && o.cwd == s.cwd && o.host == s.host);
    match &s.host {
        Host::Ghostty if !shared => Delivery::Ghostty,
        Host::Terminal(t) if t == "tmux" && !shared => Delivery::Tmux,
        Host::ClaudeApp | Host::Unknown => {
            if chat_found() {
                Delivery::ClaudeApp
            } else {
                Delivery::ClipboardAndJump
            }
        }
        _ => Delivery::ClipboardAndJump,
    }
}

/// How often a session with no name yet may be searched for one in the Claude app's records
/// (seconds). The search reads every record (about 30 files, several MB), so a burst of tool
/// events must not repeat it.
const TITLE_SCAN_NAMELESS: f64 = 5.0;
/// The same, for a Claude app session named from its transcript while its record was not found yet
const TITLE_SCAN_NAMED: f64 = 60.0;

/// May a session be searched for its Claude app record at `now`, last searched at `last`?
fn may_scan(last: Option<f64>, now: f64, named: bool) -> bool {
    let every = if named { TITLE_SCAN_NAMED } else { TITLE_SCAN_NAMELESS };
    last.is_none_or(|t| now - t >= every)
}

/// Where a session's name comes from, remembered so it can be read again cheaply
#[derive(Default)]
struct TitleSource {
    /// The transcript (from the hooks), its size when its name was last read, and that name
    transcript: String,
    transcript_len: Option<u64>,
    transcript_title: String,
    /// The Claude app's record file once found, its time when last read, and its name
    desktop: Option<PathBuf>,
    desktop_mtime: Option<SystemTime>,
    desktop_title: String,
    /// When the records were last searched for this session (`now()` seconds)
    last_scan: Option<f64>,
}

/// Ways an open permission request leaves
#[derive(Clone, Copy, Debug)]
enum Leave<'a> {
    /// The user answered request `id` from its row (the caller sends the decision)
    Answered(u64),
    /// The server says request `id` ended (answered in Claude Code, connection closed, timed out)
    Gone(u64),
    /// The session stopped, ended or was interrupted: its requests go back to Claude Code
    Session(&'a str),
    /// The tray was switched off: every request goes back to Claude Code
    All,
}

/// Forget the requests that leave `how`, in `requests` and in `Session::pending`. Returns the ids
/// to hand back to Claude Code (`Decision::Release`).
fn close_requests(sessions: &mut Sessions, requests: &mut Vec<PendingRequest>, how: Leave, now: f64) -> Vec<u64> {
    let (gone, release): (Vec<u64>, bool) = match how {
        Leave::Answered(id) | Leave::Gone(id) => (vec![id], false),
        Leave::Session(s) => (requests.iter().filter(|r| r.session_id == s).map(|r| r.id).collect(), true),
        Leave::All => (requests.iter().map(|r| r.id).collect(), true),
    };
    for id in &gone {
        sessions.remove_pending(*id, now);
    }
    requests.retain(|r| !gone.contains(&r.id));
    if let Leave::Session(s) = how {
        // Ids the session still lists without a request here: a row with no buttons; drop them
        let stale: Vec<u64> = sessions.get(s).map(|x| x.pending.clone()).unwrap_or_default();
        for id in stale {
            sessions.remove_pending(id, now);
        }
    }
    if release {
        gone
    } else {
        Vec::new()
    }
}

/// Whether the change of rows between two refreshes wants a look: a row that is new, or whose
/// kind changed, and that is anything but Working now
fn wants_wake<K: PartialEq>(before: &[(K, RowKind)], after: &[(K, RowKind)]) -> bool {
    after.iter().any(|(id, kind)| *kind != RowKind::Working && !before.iter().any(|(b, k)| b == id && k == kind))
}

/// The few settings `refresh` needs, copied at `apply_settings`
struct View {
    /// `claude_cards`: show the tray; off hands every request straight back to Claude Code
    tray_on: bool,
    /// `claude_tray_folded`
    folded: bool,
    /// `claude_snowman`: show the pet
    pet_on: bool,
    /// `respect_reduce_motion` and the system setting
    reduce_motion: bool,
    /// `claude_limits_open`: the numbers card beside the gauge is open
    limits_open: bool,
}

pub struct Claude {
    server: Option<Server>,
    pub sessions: Sessions,
    /// Open permission requests, oldest first
    requests: Vec<PendingRequest>,
    /// The pet and the tray of rows above it
    pub corner: Corner,
    tray: Tray,
    /// The number each session's row uses in its tags; never reused in a run
    row_nos: HashMap<String, u64>,
    next_row: u64,
    /// Sessions whose row shows everything Claude said
    expanded: HashSet<String>,
    /// The session whose row has its reply box open
    replying: Option<String>,
    /// Sessions the user chose to keep the Mac awake for (their row's "Awake" switch is on). Kept
    /// for this run of the app only, and dropped when the session ends.
    awake: HashSet<String>,
    /// The hold on idle sleep, taken while a chosen session needs it (`winter_claude::awake`)
    hold: Hold,
    /// The hold on sleep when the lid closes: with `hold`, but only on the power adapter
    lid: LidHold,
    /// The Mac runs on battery, as the app's power check last saw it. True until the first check,
    /// so the lid is never held before the power source is known.
    on_battery: bool,
    /// Per session, the `seq` an alert was last raised for
    alerted: HashMap<String, u64>,
    /// Per session, where its name is read from
    titles: HashMap<String, TitleSource>,
    /// Cached at `refresh` for the lights (drawn every frame): the most urgent row, and whether an
    /// undismissed done row is up (false while the tray is off)
    top: Option<RowKind>,
    unread: bool,
    view: View,
    /// `apply_settings` ran once: until then `refresh` draws nothing
    applied: bool,
    /// The pet id last asked for and the size it is drawn at
    pet_id: Option<String>,
    pet_size: Option<f64>,
    /// The id of the pet actually loaded
    pet_loaded: Option<String>,
    /// The pet has waved since it (or this pet) first showed
    greeted: bool,
    clock: Instant,
    done_at: Option<Instant>,
    error_at: Option<Instant>,
    /// When the newest row that wants a look appeared
    alert_at: Option<Instant>,
    /// The request answered last and when (`now()` seconds), for the double-click guard
    last_answer: Option<(u64, f64)>,
    hot_keys: HotKeys,
    hot_keys_on: bool,
    /// The app's hooks are in Claude Code's settings (even when the server could not start)
    hooks_installed: bool,
    /// Why the server is not running, for the Preferences tab
    pub problem: Option<String>,
    /// The launch update of the hook entries failed: shown whether or not the server runs
    hooks_problem: Option<String>,
    /// The plan's usage limits, for the gauge beside the pet, its numbers card and the menu
    limits: limits::Reader,
    /// Each row's session and kind at the last `refresh` (unfolded), for `wants_wake`
    row_kinds: Vec<(String, RowKind)>,
}

fn s(t: &str) -> Retained<NSString> {
    NSString::from_str(t)
}

/// The text of `~/.claude/settings.json`; `Ok(None)` when it does not exist yet
fn read_settings_file() -> Result<(std::path::PathBuf, Option<String>), String> {
    let path = settings_file::default_path().ok_or("HOME is not set")?;
    match std::fs::read_to_string(&path) {
        Ok(t) => Ok((path, Some(t))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((path, None)),
        Err(e) => Err(format!("Could not read {}: {e}", path.display())),
    }
}

/// 32 hex characters from the system's random source
fn new_token() -> String {
    use std::io::Read;
    let mut b = [0u8; 16];
    let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_ok();
    if !ok {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
        b = (t ^ (std::process::id() as u128) << 64).to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn play(name: &str) {
    if let Some(sound) = NSSound::soundNamed(&s(name)) {
        sound.play();
    }
}

/// Seconds since 1970, the clock the limits use
fn epoch() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Reduce Motion as the snow takes it: the system setting, when the app follows it
fn reduce_motion(st: &AppSettings) -> bool {
    st.respect_reduce_motion && NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

impl Claude {
    pub fn new(mtm: MainThreadMarker, delegate: Retained<Delegate>) -> Self {
        Claude {
            server: None,
            sessions: Sessions::new(),
            requests: Vec::new(),
            corner: Corner::new(mtm, delegate),
            tray: Tray::default(),
            row_nos: HashMap::new(),
            next_row: ROW_BASE,
            expanded: HashSet::new(),
            replying: None,
            awake: HashSet::new(),
            hold: Hold::default(),
            lid: LidHold::new(),
            on_battery: true,
            alerted: HashMap::new(),
            titles: HashMap::new(),
            top: None,
            unread: false,
            view: View { tray_on: true, folded: false, pet_on: false, reduce_motion: false, limits_open: false },
            applied: false,
            pet_id: None,
            pet_size: None,
            pet_loaded: None,
            greeted: false,
            clock: Instant::now(),
            done_at: None,
            error_at: None,
            alert_at: None,
            last_answer: None,
            hot_keys: HotKeys::default(),
            hot_keys_on: true,
            hooks_installed: false,
            problem: None,
            hooks_problem: None,
            limits: limits::Reader::new(&std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()),
            row_kinds: Vec::new(),
        }
    }

    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    /// The app's hooks are in Claude Code's settings: Preferences offers Disconnect
    pub fn connected(&self) -> bool {
        self.hooks_installed || self.server.is_some()
    }

    /// The server is running and sessions are tracked
    pub fn listening(&self) -> bool {
        self.server.is_some()
    }

    /// One line for the Preferences tab
    pub fn status_line(&self) -> String {
        let line = match (&self.server, &self.problem) {
            (Some(_), _) => {
                let n = self.sessions.list().len();
                format!("Connected to Claude Code. {n} active session{}.", if n == 1 { "" } else { "s" })
            }
            (None, Some(p)) => p.clone(),
            (None, None) => "Not connected. Connect adds WinterIsComing's hooks to ~/.claude/settings.json.".into(),
        };
        match &self.hooks_problem {
            Some(p) => format!("{line} {p}"),
            None => line,
        }
    }

    // MARK: Server

    fn start_server(&mut self, port: u16, token: String) {
        let notify = Arc::new(|m: ServerMsg| {
            if let Ok(mut inbox) = INBOX.lock() {
                inbox.push(m);
            }
            dispatch2::DispatchQueue::main().exec_async(|| {
                with_app(|a| a.claude_drain());
            });
        });
        match Server::start(port, token, notify) {
            Ok(server) => {
                server.set_cards_enabled(self.view.tray_on);
                self.server = Some(server);
                self.problem = None;
            }
            Err(e) => {
                self.problem = Some(format!(
                    "Claude Code is connected, but port {port} is busy ({e}). Quit the other app that uses it (for example Clawd on Desk), then reopen WinterIsComing."
                ));
            }
        }
        self.refresh();
    }

    /// At launch: listen when the hooks are already in Claude Code's settings
    pub fn start_if_connected(&mut self) {
        let Ok((path, Some(text))) = read_settings_file() else { return };
        let (Some(port), Some(token)) = (settings_file::connected_port(&text), settings_file::connected_token(&text)) else {
            return;
        };
        // An older install lacks the newer hooks: add them, keeping the port and token. A failure
        // has its own field: `problem` belongs to the server start.
        self.hooks_problem = None;
        if !settings_file::is_current(&text, port, &token) {
            let written = settings_file::connect(Some(&text), port, &token)
                .map_err(|e| e.to_string())
                .and_then(|new| settings_file::write_with_backup(&path, &new).map_err(|e| format!("Could not write {}: {e}", path.display())));
            if let Err(e) = written {
                self.hooks_problem = Some(format!("Could not update Claude Code's hooks: {e}"));
            }
        }
        self.hooks_installed = true;
        self.start_server(port, token);
    }

    pub fn connect(&mut self) -> Result<(), String> {
        let (path, text) = read_settings_file()?;
        let token = new_token();
        let new = settings_file::connect(text.as_deref(), PORT, &token).map_err(|e| e.to_string())?;
        settings_file::write_with_backup(&path, &new).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        self.hooks_installed = true;
        self.hooks_problem = None;
        if let Some(mut old) = self.server.take() {
            old.stop();
        }
        self.start_server(PORT, token);
        Ok(())
    }

    pub fn disconnect(&mut self) -> Result<(), String> {
        let (path, text) = read_settings_file()?;
        if let Some(text) = text {
            let new = settings_file::disconnect(&text).map_err(|e| e.to_string())?;
            settings_file::write_with_backup(&path, &new).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        }
        self.hooks_installed = false;
        self.hooks_problem = None;
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
        self.requests.clear();
        self.sessions = Sessions::new();
        self.expanded.clear();
        self.replying = None;
        self.alerted.clear();
        self.problem = None;
        self.refresh();
        Ok(())
    }

    pub fn shutdown(&mut self) {
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
        self.requests.clear();
        self.awake.clear();
        self.hold.set(false);
        self.lid.set(false);
        self.corner.set_tray_visible(false);
        self.corner.set_pet_visible(false);
        self.hot_keys.set(false);
    }

    pub fn apply_settings(&mut self, st: &AppSettings) {
        self.hot_keys_on = st.claude_hotkeys;
        self.view.tray_on = st.claude_cards;
        if let Some(server) = &self.server {
            // Off hands every open request back to Claude Code
            server.set_cards_enabled(st.claude_cards);
        }
        if !st.claude_cards {
            let now = self.now();
            for id in close_requests(&mut self.sessions, &mut self.requests, Leave::All, now) {
                self.release(id);
            }
        }
        self.view.folded = st.claude_tray_folded;
        self.view.pet_on = st.claude_snowman;
        // The art is decoded only when the pet itself changes; a new size re-lays out what is loaded
        if self.pet_id.as_deref() != Some(st.claude_pet.as_str()) {
            self.load_pet(&st.claude_pet, st.claude_pet_size);
            self.pet_id = Some(st.claude_pet.clone());
            self.pet_size = Some(st.claude_pet_size);
        } else if self.pet_size != Some(st.claude_pet_size) {
            self.corner.set_size(st.claude_pet_size);
            self.pet_size = Some(st.claude_pet_size);
        }
        self.set_reduce_motion(reduce_motion(st));
        if !self.applied {
            // The gauge has its numbers from the start, not from the first slow tick
            self.poll_limits();
            // The key that switches the pet's hover on and off works for as long as the app runs
            self.hot_keys.register_toggle();
        }
        self.corner.set_hover_mode(st.claude_pet_hover);
        if st.claude_limits_open != self.view.limits_open {
            self.view.limits_open = st.claude_limits_open;
            if st.claude_limits_open {
                // Fresh text before the card appears: nothing kept it current while it was closed
                self.push_limits(epoch());
            }
            self.corner.set_limits_open(st.claude_limits_open);
        }
        self.applied = true;
        self.refresh();
    }

    /// Load pet `id` (else the first pet found) drawn `size` points wide
    fn load_pet(&mut self, id: &str, size: f64) {
        let list = petart::list();
        let art = pick_pet(&list, id).and_then(petart::load);
        let loaded = art.as_ref().map(|a| a.info.id.clone());
        self.corner.set_art(art, size);
        if loaded != self.pet_loaded {
            // A different pet: it waves again when it shows
            self.greeted = false;
            self.pet_loaded = loaded;
        }
    }

    fn set_reduce_motion(&mut self, on: bool) {
        self.view.reduce_motion = on;
        self.corner.set_reduce_motion(on);
    }

    /// Give request `id` back to Claude Code, which then asks the user itself
    fn release(&self, id: u64) {
        if let Some(server) = &self.server {
            server.answer(id, Decision::Release);
        }
    }

    // MARK: Messages

    /// Handle every waiting server message, then redraw once. Returns true when something changed.
    pub fn drain(&mut self, st: &AppSettings) -> bool {
        let msgs = match INBOX.lock() {
            Ok(mut inbox) => std::mem::take(&mut *inbox),
            Err(_) => return false,
        };
        if msgs.is_empty() {
            return false;
        }
        for m in msgs {
            self.handle(m, st);
        }
        self.refresh();
        true
    }

    fn sound(&self, st: &AppSettings, name: &str) {
        if st.claude_sounds && !st.muted {
            play(name);
        }
    }

    /// One server message; `drain` refreshes after the batch
    fn handle(&mut self, m: ServerMsg, st: &AppSettings) {
        let now = self.now();
        match m {
            ServerMsg::Event(ev, host) => {
                let id = ev.session_id.clone();
                let was = self.sessions.get(&id).map(|s| s.state());
                let change = self.sessions.apply(&ev, host, now);
                // The chat's name: looked up on any event while the session has none (or its Claude
                // app record is not found yet), at most every few seconds; the slow tick keeps it
                // current after that (`refresh_titles`)
                if self.sessions.get(&id).is_some() {
                    let src = self.titles.entry(id.clone()).or_default();
                    if !ev.transcript_path.is_empty() {
                        src.transcript = ev.transcript_path.clone();
                    }
                    let (named, app) = self.sessions.get(&id).map_or((false, false), |s| (!s.title.is_empty(), s.host == Host::ClaudeApp));
                    let wanted = src.desktop.is_none() && (!named || app);
                    if wanted && may_scan(src.last_scan, now, named) {
                        src.last_scan = Some(now);
                        self.update_title(&id, true);
                    }
                }
                // Back at work, from whatever event moved it there (UserPromptSubmit, SessionStart,
                // PreToolUse, PostToolUse, PostToolUseFailure): the old row's expansion and reply
                // box are stale
                let back_at_work = self.sessions.get(&id).is_some_and(|s| s.state() == SessionState::Working)
                    && was != Some(SessionState::Working);
                if back_at_work {
                    self.clear_row_state(&id);
                }
                // Escape: Claude Code dropped its open requests; hand them back so none waits on a row
                if ev.hook_event_name == "Interrupt" {
                    self.release_session(&id);
                }
                match change {
                    Some(Change::Done(id)) | Some(Change::Error(id)) => {
                        let failed = self.sessions.get(&id).is_some_and(|s| s.state() == SessionState::Error);
                        if failed {
                            self.error_at = Some(Instant::now());
                        } else {
                            self.done_at = Some(Instant::now());
                        }
                        self.release_session(&id);
                        self.sound(st, "Tink");
                    }
                    Some(Change::Waiting(_)) => self.sound(st, "Tink"),
                    Some(Change::Ended(id)) => {
                        self.release_session(&id);
                        self.clear_row_state(&id);
                        self.row_nos.remove(&id);
                        self.alerted.remove(&id);
                        self.titles.remove(&id);
                        self.tray.forget(&self.sessions);
                    }
                    None => {}
                }
            }
            ServerMsg::Permission(p) => {
                if !self.view.tray_on {
                    // The tray went off while this request came in: Claude Code asks itself
                    self.release(p.id);
                    return;
                }
                self.sessions.add_pending(&p.session_id, &p.cwd, p.host.clone(), p.id, now);
                self.sound(st, "Glass");
                self.requests.retain(|r| r.id != p.id);
                self.requests.push(p);
            }
            ServerMsg::PermissionGone(id) => {
                close_requests(&mut self.sessions, &mut self.requests, Leave::Gone(id), now);
            }
        }
    }

    /// Hand every open request of `session` back to Claude Code, so it never waits on a row that is
    /// gone (the session stopped, ended or was interrupted)
    fn release_session(&mut self, session: &str) {
        let now = self.now();
        for id in close_requests(&mut self.sessions, &mut self.requests, Leave::Session(session), now) {
            self.release(id);
        }
    }

    /// Close the expansion and reply box of `session`'s row
    fn clear_row_state(&mut self, session: &str) {
        self.expanded.remove(session);
        if self.replying.as_deref() == Some(session) {
            self.replying = None;
        }
    }

    pub fn prune(&mut self) {
        let now = self.now();
        let before = self.sessions.list().len();
        self.sessions.prune(now);
        self.tray.forget(&self.sessions);
        // Only when a session went: rebuilding the rows every few seconds would disturb a reply
        if self.sessions.list().len() != before {
            self.refresh();
        }
    }

    /// Turn working sessions that went silent into quiet ones; follow the system's Reduce Motion
    pub fn settle(&mut self, st: &AppSettings) {
        let rm = reduce_motion(st);
        if rm != self.view.reduce_motion {
            self.set_reduce_motion(rm);
        }
        let now = self.now();
        let quieted = self.sessions.settle(now);
        let renamed = self.refresh_titles();
        if quieted || renamed {
            self.refresh();
        }
        // Time alone can end a hold (a chosen session waited on the user for too long)
        self.update_hold();
    }

    /// Take or give back the hold on idle sleep, as the chosen sessions need it now, and show it
    /// on the pet
    fn update_hold(&mut self) {
        let on = winter_claude::awake::hold(&self.sessions, &self.awake, self.now());
        if on != self.hold.on() {
            self.hold.set(on);
            self.corner.set_awake(on);
        }
        self.lid.set(winter_claude::awake::lid_hold(on, self.on_battery));
    }

    /// The app's power check saw the Mac on battery or on the adapter
    pub fn set_on_battery(&mut self, on_battery: bool) {
        if on_battery != self.on_battery {
            self.on_battery = on_battery;
            self.update_hold();
        }
    }

    /// At launch (the real app only, never a snapshot run): if an earlier run died while it kept
    /// the lid from sleeping the Mac, give the system its normal setting back
    pub fn recover_lid(&mut self) {
        self.lid.recover();
    }


    /// Read every session's name again from where it was found, without searching: the Claude
    /// app's record only when its file changed, the transcript only when it grew. True when a
    /// name changed.
    fn refresh_titles(&mut self) -> bool {
        let ids: Vec<String> = self.sessions.list().iter().map(|s| s.id.clone()).collect();
        let mut changed = false;
        for id in ids {
            changed |= self.update_title(&id, false);
        }
        changed
    }

    /// Bring session `id`'s name up to date: the Claude app's name for the chat, else the name in
    /// its transcript. `scan` allows searching all app records when its record is not known yet.
    /// True when the name changed.
    fn update_title(&mut self, id: &str, scan: bool) -> bool {
        let Some(current) = self.sessions.get(id).map(|s| s.title.clone()) else { return false };
        let src = self.titles.entry(id.to_string()).or_default();
        let mtime = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        if let Some(path) = src.desktop.clone() {
            let now_mtime = mtime(&path);
            if now_mtime.is_none() {
                // The record is gone: search again later
                src.desktop = None;
                src.desktop_title.clear();
            } else if now_mtime != src.desktop_mtime {
                src.desktop_mtime = now_mtime;
                match winter_claude::desktop::reread(&path, id) {
                    Some(d) => src.desktop_title = d.title,
                    None => {
                        src.desktop = None;
                        src.desktop_title.clear();
                    }
                }
            }
        } else if scan {
            if let Some(d) = winter_claude::desktop::find(id) {
                src.desktop_mtime = mtime(&d.path);
                src.desktop = Some(d.path);
                src.desktop_title = d.title;
            }
        }
        let mut new = src.desktop_title.clone();
        if new.is_empty() && !src.transcript.is_empty() {
            let len = std::fs::metadata(&src.transcript).map(|m| m.len()).ok();
            if len.is_some() && len != src.transcript_len {
                src.transcript_len = len;
                src.transcript_title = winter_claude::summary::chat_title(&src.transcript).unwrap_or_default();
            }
            new = src.transcript_title.clone();
        }
        if new.is_empty() || new == current {
            return false;
        }
        self.sessions.set_title(id, new);
        true
    }

    // MARK: Corner

    /// The pet's frame timer fired
    pub fn corner_tick(&mut self) {
        self.corner.tick();
    }

    /// The pointer entered or left the pet
    pub fn corner_hover(&mut self, inside: bool) {
        self.corner.hover(inside);
    }

    /// The pointer entered or left the limits gauge
    pub fn gauge_hover(&mut self, inside: bool) {
        self.corner.gauge_hover(inside);
    }

    // MARK: Limits

    /// Look at the limit files again (each is read only when it changed) and bring the gauge up to
    /// date, and the numbers card while it is open (its "resets in" counts down). Each redraws only
    /// when what it shows changed. Called on the slow tick and when the menu opens, never per frame.
    pub fn poll_limits(&mut self) {
        let now = epoch();
        self.limits.poll(now);
        self.corner.set_gauge(&limits::gauge(self.limits.limits().as_ref(), now));
        if self.view.limits_open {
            self.push_limits(now);
        }
    }

    /// Give the numbers card its text as of `now`
    fn push_limits(&mut self, now: f64) {
        self.corner.set_limits(&limits::view(self.limits.limits().as_ref(), now));
    }

    /// Whether any limit numbers have been read yet
    pub fn has_limits(&self) -> bool {
        self.limits.limits().is_some()
    }

    /// The limits as one line for the menu, as of now
    pub fn limits_menu_line(&self) -> String {
        limits::menu_line(self.limits.limits().as_ref(), epoch())
    }

    /// The pointer entered or left the row numbered `row_no`. The row view shows and hides its
    /// hover controls itself, so nothing is rebuilt here: a rebuild would replace the view under
    /// the pointer and wipe a reply being typed.
    pub fn row_hover(&mut self, _row_no: u64, _inside: bool) {}

    fn row_no(&mut self, session: &str) -> u64 {
        if let Some(n) = self.row_nos.get(session) {
            return *n;
        }
        let n = self.next_row;
        self.next_row += 1;
        self.row_nos.insert(session.to_string(), n);
        n
    }

    /// Push the sessions into the corner: rows, badge, the pet's animation and visibility; the
    /// lights' cache; the hot keys
    fn refresh(&mut self) {
        // At launch the server starts before the settings arrive: draw nothing until they have
        if !self.applied {
            return;
        }
        self.tray.forget(&self.sessions);
        let sessions = &self.sessions;
        self.row_nos.retain(|k, _| sessions.get(k).is_some());
        self.alerted.retain(|k, _| sessions.get(k).is_some());
        self.titles.retain(|k, _| sessions.get(k).is_some());
        self.expanded.retain(|k| sessions.get(k).is_some());
        self.awake.retain(|k| sessions.get(k).is_some());
        if self.replying.as_ref().is_some_and(|r| sessions.get(r).is_none()) {
            self.replying = None;
        }

        // The pet is the only fold control: without it the tray shows unfolded
        let pet = self.view.pet_on && self.listening() && self.pet_loaded.is_some();
        let folded = self.view.folded && pet;

        // Unfolded, for the alert. With the tray off the rows are still recorded as seen, so
        // switching it on later does not alert for old rows.
        self.tray.folded = false;
        let all = self.tray.rows(&self.sessions, &self.requests);
        let sessions = &self.sessions;
        if new_alerts(&all, |id| sessions.get(id).map(|s| s.seq), &mut self.alerted) && self.view.tray_on {
            self.alert_at = Some(Instant::now());
        }
        // The corner turns solid for news (a row that now wants a look) and stays solid while a
        // session waits for an answer; like the pet, whether or not the tray shows the rows
        let kinds: Vec<(String, RowKind)> = all.iter().map(|r| (r.session.clone(), r.kind)).collect();
        let news = wants_wake(&self.row_kinds, &kinds);
        // Only a permission request holds it solid: that blocks a session until it is answered. A
        // question can sit unanswered for hours, so it wakes the corner like any other news.
        let needs_answer = kinds.iter().any(|(_, k)| matches!(k, RowKind::Permission));
        self.row_kinds = kinds;
        self.tray.folded = folded;
        // The pet follows the sessions even with the tray off; the lights only follow drawn rows
        self.top = self.tray.top(&self.sessions, &self.requests);
        self.unread = self.view.tray_on && self.tray.has(RowKind::Done, &self.sessions, &self.requests);

        let rows = if folded { self.tray.rows(&self.sessions, &self.requests) } else { all };
        let mut list = Vec::with_capacity(rows.len());
        for row in rows {
            let n = self.row_no(&row.session);
            let st = RowState {
                expanded: self.expanded.contains(&row.session),
                replying: self.replying.as_deref() == Some(row.session.as_str()),
                awake: self.awake.contains(&row.session),
                // The row view tracks the pointer itself
                hovered: false,
            };
            let host = self.sessions.get(&row.session).map(|s| s.host.clone()).unwrap_or_default();
            list.push((row, n, st, reply_placeholder(&host)));
        }
        self.corner.set_rows(&list);
        let n = if folded && self.view.tray_on { self.tray.count(&self.sessions, &self.requests) } else { 0 };
        self.corner.set_badge(n, self.top);
        self.corner.set_anim(tray::anim(self.top));
        self.corner.set_tray_visible(self.view.tray_on);

        self.corner.set_pet_visible(pet);
        self.corner.set_needs_answer(needs_answer);
        self.update_hold();
        if news {
            self.corner.wake();
        }
        if pet && !self.greeted {
            self.corner.greet();
            self.greeted = true;
        }
        self.update_hot_keys();
    }

    // MARK: Look

    /// How many sessions wait for the user (the number beside the menu-bar icon)
    pub fn attention(&self) -> usize {
        let s = self.sessions.summary();
        s.needs_permission + s.waiting_input
    }

    /// The light strand's status at model time `model_time`
    pub fn glow(&self, model_time: f64) -> StatusGlow {
        let s = self.sessions.summary();
        if s.needs_permission > 0 {
            return StatusGlow::Waiting;
        }
        // Claude ended on a question and its row is the most urgent one in the tray
        if s.waiting_input > 0 || (self.view.tray_on && self.top == Some(RowKind::Question)) {
            return StatusGlow::Input;
        }
        let recent = |t: Option<Instant>| t.map(|t| t.elapsed().as_secs_f64()).filter(|e| *e < DONE_BLINK);
        // The most recent news wins
        match (recent(self.done_at), recent(self.error_at)) {
            (Some(d), Some(e)) if e < d => return StatusGlow::Error { since: model_time - e },
            (Some(d), _) => return StatusGlow::Done { since: model_time - d },
            (None, Some(e)) => return StatusGlow::Error { since: model_time - e },
            _ => {}
        }
        // After the flash, a done row not yet dismissed keeps the strand gently green and gold
        if self.unread {
            return StatusGlow::Unread;
        }
        if s.working > 0 {
            StatusGlow::Working
        } else {
            StatusGlow::None
        }
    }

    /// Seconds since the newest row that wants a look appeared (infinity if none yet)
    pub fn alert_age(&self) -> f64 {
        self.alert_at.map_or(f64::INFINITY, |t| t.elapsed().as_secs_f64())
    }

    // MARK: Actions

    /// A button or click in a tray row (`claudeCard:`)
    pub fn card_action(&mut self, tag: isize) {
        self.act(tag, true);
    }

    /// `click`: from the mouse (the double-click guard applies), else from a hot key
    fn act(&mut self, tag: isize, click: bool) {
        let (n, action) = CardAction::decode(tag);
        match target(n) {
            Target::Request(id) => self.request_action(id, action, click),
            Target::Row(n) => self.row_action(n, action),
        }
        self.refresh();
    }

    fn request_action(&mut self, id: u64, action: CardAction, click: bool) {
        let now = self.now();
        if click && ignore_click_answer(self.last_answer, id, now) {
            return;
        }
        let (session, tool) = match self.requests.iter().find(|r| r.id == id) {
            Some(r) => (Some(r.session_id.clone()), r.tool.clone()),
            None => (None, String::new()),
        };
        let decision = match action {
            CardAction::Allow => Decision::Allow,
            CardAction::AlwaysAllow => Decision::AllowAlways,
            CardAction::Deny => Decision::Deny,
            CardAction::InTerminal => Decision::Release,
            // Only the four request buttons carry a request id
            CardAction::Open | CardAction::Dismiss | CardAction::Expand | CardAction::Reply | CardAction::Awake => return,
        };
        if let Some(server) = &self.server {
            server.answer(id, decision);
        }
        self.last_answer = Some((id, now));
        if let Some(s) = &session {
            match action {
                CardAction::InTerminal => self.jump(s),
                // The denied tool will not run: it must not stay as the "running" line
                CardAction::Deny => self.sessions.drop_denied_tool(s, &tool),
                _ => {}
            }
        }
        close_requests(&mut self.sessions, &mut self.requests, Leave::Answered(id), now);
    }

    fn row_action(&mut self, n: u64, action: CardAction) {
        // A row gone by the time its event arrives: nothing to do
        let Some(session) = session_of_row(&self.row_nos, n) else { return };
        match action {
            CardAction::Open => {
                self.jump(&session);
                let news = self.sessions.get(&session).is_some_and(|s| dismiss_on_open(s.state(), s.asks));
                if news {
                    self.tray.dismiss(&session, &self.sessions);
                    self.clear_row_state(&session);
                }
            }
            CardAction::Dismiss => {
                self.tray.dismiss(&session, &self.sessions);
                self.clear_row_state(&session);
            }
            CardAction::Expand => {
                if !self.expanded.remove(&session) {
                    self.expanded.insert(session);
                }
            }
            CardAction::Reply => {
                // A second press, or Escape in the box, closes it again
                if self.replying.as_deref() == Some(session.as_str()) {
                    self.replying = None;
                } else {
                    self.replying = Some(session);
                    // The box must exist before it can take the keys
                    self.refresh();
                    self.corner.focus_reply(n);
                }
            }
            CardAction::Awake => {
                if !self.awake.remove(&session) {
                    self.awake.insert(session);
                }
            }
            CardAction::Allow | CardAction::AlwaysAllow | CardAction::Deny | CardAction::InTerminal => {}
        }
    }

    /// Return in a row's reply box (`row` is the row's number): send `text` to the row's session as
    /// the next prompt, then close the box. Ghostty and tmux get it typed in; elsewhere it goes on
    /// the clipboard and the session opens, ready to paste (also when the terminal could be another
    /// session's, see `reply_delivery`). If the session is gone by now, the text waits on the
    /// clipboard.
    pub fn reply(&mut self, row: u64, text: &str) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let session = session_of_row(&self.row_nos, row).filter(|id| self.sessions.get(id).is_some());
        let Some(session) = session else {
            copy_to_clipboard(&text);
            return;
        };
        let cwd = self.sessions.get(&session).map(|s| s.cwd.clone()).unwrap_or_default();
        let id = session.clone();
        match reply_delivery(&self.sessions, &session, || winter_claude::desktop::find(&id).is_some()) {
            Delivery::Ghostty => reply_ghostty(cwd, text),
            Delivery::Tmux => reply_tmux(cwd, text),
            Delivery::ClaudeApp => {
                // Ask macOS for Accessibility at most once per launch; until it is granted the reply
                // waits on the clipboard
                static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !winter_platform::DockTracker::has_access() && !ASKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    winter_platform::DockTracker::request_access();
                }
                reply_claude_app(session.clone(), text);
            }
            Delivery::ClipboardAndJump => {
                copy_to_clipboard(&text);
                self.jump(&session);
            }
        }
        if self.replying.as_deref() == Some(session.as_str()) {
            self.replying = None;
        }
        self.refresh();
    }

    /// Control-Shift-Y / N: answer the newest open permission request
    pub fn hot_key(&mut self, key: u32) {
        let Some(id) = newest_request(&self.requests) else { return };
        let action = if key == hotkeys::ALLOW { CardAction::Allow } else { CardAction::Deny };
        self.act(CardAction::tag(id, action), false);
    }

    /// Bring forward the place where session `id` runs
    pub fn jump(&self, id: &str) {
        let Some(session) = self.sessions.get(id) else {
            open_bundle(CLAUDE_APP_BUNDLE);
            return;
        };
        match &session.host {
            Host::Ghostty => {
                let script = present::ghostty_focus_script(&session.cwd);
                // osascript runs on its own, so a first-time Automation prompt never blocks the app
                if !run_detached(Command::new("/usr/bin/osascript").arg("-e").arg(script)) {
                    open_bundle(GHOSTTY_BUNDLE);
                }
            }
            // tmux sets TERM_PROGRAM to "tmux" inside its panes
            Host::Terminal(t) if t == "tmux" => jump_tmux(&session.cwd),
            Host::Terminal(t) if t == "Apple_Terminal" => open_bundle("com.apple.Terminal"),
            Host::Terminal(t) if t == "iTerm.app" => open_bundle("com.googlecode.iterm2"),
            Host::Terminal(t) if t == "vscode" => open_bundle("com.microsoft.VSCode"),
            _ => open_claude_app_session(id),
        }
    }

    /// The hot keys are registered while a request is open
    fn update_hot_keys(&mut self) {
        let want = self.hot_keys_on && !self.requests.is_empty();
        self.hot_keys.set(want);
    }
}

/// Open Claude Code session `id` in the Claude app: exactly that chat when the app knows it, else
/// just the app
fn open_claude_app_session(id: &str) {
    let id = id.to_string();
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        match winter_claude::desktop::find(&id) {
            Some(d) => {
                let _ = Command::new("/usr/bin/open").arg(d.url()).status();
            }
            None => {
                let _ = Command::new("/usr/bin/open").arg("-b").arg(CLAUDE_APP_BUNDLE).status();
            }
        }
        focus_with_yabai(CLAUDE_APP_BUNDLE);
    });
}

fn reply_placeholder(host: &Host) -> &'static str {
    match host {
        Host::Ghostty => "Reply to Claude…",
        Host::Terminal(t) if t == "tmux" => "Reply to Claude…",
        Host::ClaudeApp | Host::Unknown if winter_platform::DockTracker::has_access() => "Reply to Claude…",
        _ => "Reply (copied, then the chat opens)…",
    }
}

/// Send `text` to Claude app chat `id`: open exactly that chat, paste the text into its message box
/// and press Return, through System Events. That needs Accessibility permission; without it, or
/// if the Claude app is not in front by then, the text stays on the clipboard to paste by hand.
/// Whatever was on the clipboard before comes back once the reply is sent.
fn reply_claude_app(id: String, text: String) {
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        let before = Command::new("/usr/bin/pbpaste").output().ok().map(|o| o.stdout);
        pbcopy(&text);
        match winter_claude::desktop::find(&id) {
            Some(d) => {
                let _ = Command::new("/usr/bin/open").arg(d.url()).status();
            }
            None => {
                let _ = Command::new("/usr/bin/open").arg("-b").arg(CLAUDE_APP_BUNDLE).status();
            }
        }
        focus_with_yabai(CLAUDE_APP_BUNDLE);
        if !winter_platform::DockTracker::has_access() {
            return;
        }
        // Give the chat a moment to open and focus its message box
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let script = "tell application \"System Events\"\n\
                      \tif not (exists process \"Claude\") then return \"none\"\n\
                      \tif not (frontmost of process \"Claude\") then return \"behind\"\n\
                      \tkeystroke \"v\" using command down\n\
                      \tdelay 0.3\n\
                      \tkey code 36\n\
                      end tell\n\
                      return \"ok\"";
        let sent = Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(script)
            .output()
            .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "ok");
        if sent {
            std::thread::sleep(std::time::Duration::from_millis(600));
            if let Some(b) = before {
                pbcopy(&String::from_utf8_lossy(&b));
            }
        }
    });
}

fn copy_to_clipboard(text: &str) {
    let pb = objc2_app_kit::NSPasteboard::generalPasteboard();
    pb.clearContents();
    unsafe { pb.setString_forType(&NSString::from_str(text), objc2_app_kit::NSPasteboardTypeString) };
}

/// Type `text` into the session's Ghostty terminal and press Return. If no terminal is in that
/// folder, put it on the clipboard and bring Ghostty forward instead.
fn reply_ghostty(cwd: String, text: String) {
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        let script = present::ghostty_reply_script(&cwd, &text);
        let ok = Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(script)
            .output()
            .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "ok");
        if !ok {
            pbcopy(&text);
            let _ = Command::new("/usr/bin/open").arg("-b").arg(GHOSTTY_BUNDLE).status();
        }
    });
}

/// Type `text` into the tmux pane of the session and press Return (clipboard if none is found)
fn reply_tmux(cwd: String, text: String) {
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        let sent = tmux_pane(&cwd).is_some_and(|(tmux, pane)| {
            let one = text.replace('\n', " ");
            let run = |args: &[&str]| Command::new(&tmux).args(args).status().is_ok_and(|s| s.success());
            run(&["send-keys", "-t", &pane, "-l", &one]) && run(&["send-keys", "-t", &pane, "Enter"])
        });
        if !sent {
            pbcopy(&text);
        }
    });
}

fn pbcopy(text: &str) {
    use std::io::Write;
    if let Ok(mut c) = Command::new("/usr/bin/pbcopy").stdin(std::process::Stdio::piped()).spawn() {
        if let Some(mut i) = c.stdin.take() {
            let _ = i.write_all(text.as_bytes());
        }
        let _ = c.wait();
    }
}

fn tmux_path() -> Option<&'static str> {
    ["/opt/homebrew/bin/tmux", "/usr/local/bin/tmux", "/usr/bin/tmux"].into_iter().find(|p| std::path::Path::new(p).exists())
}

/// The tmux pane running in folder `cwd`, preferring one running Claude Code: (tmux path, pane id)
fn tmux_pane(cwd: &str) -> Option<(String, String)> {
    // tmux reports real paths (/private/tmp, not /tmp): compare both sides resolved
    let real = |p: &str| std::fs::canonicalize(p).map(|r| r.to_string_lossy().into_owned()).unwrap_or_else(|_| p.trim_end_matches('/').to_string());
    let cwd = real(cwd);
    let tmux = tmux_path()?;
    let out = Command::new(tmux).args(["list-panes", "-a", "-F", "#{pane_id}\t#{pane_current_path}\t#{pane_current_command}"]).output().ok()?;
    let panes = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut pick: Option<(String, bool)> = None;
    for line in panes.lines() {
        let mut f = line.split('\t');
        let (Some(id), Some(path), cmd) = (f.next(), f.next(), f.next().unwrap_or("")) else { continue };
        if real(path) != cwd {
            continue;
        }
        let claude = cmd.contains("claude") || cmd == "node";
        if pick.as_ref().is_none_or(|(_, c)| claude && !c) {
            pick = Some((id.to_string(), claude));
        }
    }
    pick.map(|(p, _)| (tmux.to_string(), p))
}

fn open_bundle(bundle: &str) {
    let bundle = bundle.to_string();
    // On a small thread: `open` and yabai each take a moment, and the app must not wait for them
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        let _ = Command::new("/usr/bin/open").arg("-b").arg(&bundle).status();
        focus_with_yabai(&bundle);
    });
}

/// A session inside tmux: switch the attached tmux client to the pane running in the session's
/// folder (preferring one running Claude Code), then bring forward the terminal that shows it.
fn jump_tmux(cwd: &str) {
    let cwd = cwd.to_string();
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        let Some(tmux) = tmux_path() else { return };
        let run = |args: &[&str]| -> Option<String> {
            let out = Command::new(tmux).args(args).output().ok()?;
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
        };
        let pick = tmux_pane(&cwd).map(|(_, p)| (p, true));
        let clients = run(&["list-clients", "-F", "#{client_name}\t#{client_termname}"]).unwrap_or_default();
        let client = clients.lines().next().map(|l| {
            let mut f = l.split('\t');
            (f.next().unwrap_or("").to_string(), f.next().unwrap_or("").to_string())
        });
        if let (Some((pane, _)), Some((name, _))) = (&pick, &client) {
            let _ = run(&["switch-client", "-c", name, "-t", pane]);
            let _ = run(&["select-window", "-t", pane]);
            let _ = run(&["select-pane", "-t", pane]);
        }
        // The terminal tmux runs in: Ghostty unless the client says otherwise
        let term = client.map(|(_, t)| t).unwrap_or_default();
        let bundle = if term.contains("iterm") {
            "com.googlecode.iterm2"
        } else if term == "xterm-256color" && !std::path::Path::new("/Applications/Ghostty.app").exists() {
            "com.apple.Terminal"
        } else {
            GHOSTTY_BUNDLE
        };
        let _ = Command::new("/usr/bin/open").arg("-b").arg(bundle).status();
        focus_with_yabai(bundle);
    });
}

/// With the yabai window manager, activating an app can leave none of its windows focused (and
/// one on another Space out of sight). When yabai is installed, ask it to focus one of the app's
/// windows: the one on the current Space if there is one, else the first that is not minimized.
fn focus_with_yabai(bundle: &str) {
    let Some(yabai) = ["/opt/homebrew/bin/yabai", "/usr/local/bin/yabai"].into_iter().find(|p| std::path::Path::new(p).exists())
    else {
        return;
    };
    let Some(pid) = running_pid(bundle) else { return };
    let query = |args: &[&str]| -> Option<String> {
        let out = Command::new(yabai).args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let Some(windows) = query(&["-m", "query", "--windows"]) else { return };
    let space = query(&["-m", "query", "--spaces", "--space"]).and_then(|s| field(&s, "index"));
    let mut pick = None;
    for w in windows.split("},{").chain(std::iter::empty()) {
        if field(w, "pid").as_deref() != Some(&pid.to_string()) || field(w, "is-minimized").as_deref() == Some("true") {
            continue;
        }
        let Some(id) = field(w, "id") else { continue };
        let here = space.is_some() && field(w, "space") == space;
        if here || pick.is_none() {
            pick = Some(id);
        }
        if here {
            break;
        }
    }
    if let Some(id) = pick {
        let _ = Command::new(yabai).args(["-m", "window", "--focus", &id]).status();
    }
}

/// The value of `"key":value` in yabai's JSON (one object), without quotes
fn field(json: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\":");
    let rest = &json[json.find(&k)? + k.len()..];
    let end = rest.find([',', '\n', '}']).unwrap_or(rest.len());
    Some(rest[..end].trim().trim_matches('"').to_string())
}

fn running_pid(bundle: &str) -> Option<i32> {
    let apps = objc2_app_kit::NSRunningApplication::runningApplicationsWithBundleIdentifier(&objc2_foundation::NSString::from_str(bundle));
    apps.iter().next().map(|a| a.processIdentifier())
}

/// Start a short helper program and reap it on a small thread. False when it could not start.
fn run_detached(cmd: &mut Command) -> bool {
    match cmd.spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new().stack_size(32 * 1024).spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use winter_claude::tray::RowKind;

    #[test]
    fn news_wakes_the_corner_but_work_does_not() {
        use RowKind::*;
        let rows = |r: &[(&'static str, RowKind)]| r.to_vec();
        // A new row that wants a look, or one that turned into such a row
        assert!(wants_wake(&[], &rows(&[("a", Done)])));
        assert!(wants_wake(&rows(&[("a", Working)]), &rows(&[("a", Permission)])));
        assert!(wants_wake(&rows(&[("a", Working)]), &rows(&[("a", Failed)])));
        assert!(wants_wake(&rows(&[("a", Done)]), &rows(&[("a", Question)])));
        // Work starting or going on, nothing changing, rows leaving: no
        assert!(!wants_wake(&[], &rows(&[("a", Working)])));
        assert!(!wants_wake(&rows(&[("a", Done)]), &rows(&[("a", Working)])));
        assert!(!wants_wake(&rows(&[("a", Done), ("b", Working)]), &rows(&[("b", Working), ("a", Done)])));
        assert!(!wants_wake(&rows(&[("a", Done)]), &[]));
        // Another session's news among old rows
        assert!(wants_wake(&rows(&[("a", Done)]), &rows(&[("a", Done), ("b", Done)])));
    }

    #[test]
    fn card_tags_round_trip() {
        for a in CardAction::ALL {
            for id in [1u64, 77, super::ROW_BASE + 3] {
                assert_eq!(CardAction::decode(CardAction::tag(id, a)), (id, a));
            }
        }
    }

    #[test]
    fn tag_numbers_tell_requests_from_rows() {
        assert_eq!(target(7), Target::Request(7));
        assert_eq!(target(ROW_BASE - 1), Target::Request(ROW_BASE - 1));
        assert_eq!(target(ROW_BASE), Target::Row(ROW_BASE));
        let (n, a) = CardAction::decode(CardAction::tag(ROW_BASE + 2, CardAction::Reply));
        assert_eq!((target(n), a), (Target::Row(ROW_BASE + 2), CardAction::Reply));
    }

    #[test]
    fn row_numbers_find_their_session() {
        let mut m = HashMap::new();
        m.insert("a".to_string(), ROW_BASE);
        m.insert("b".to_string(), ROW_BASE + 1);
        assert_eq!(session_of_row(&m, ROW_BASE + 1).as_deref(), Some("b"));
        assert_eq!(session_of_row(&m, ROW_BASE + 9), None);
    }

    fn req(id: u64) -> PendingRequest {
        PendingRequest {
            id,
            session_id: "s".into(),
            cwd: String::new(),
            host: Host::Unknown,
            tool: "Bash".into(),
            summary: String::new(),
            suggestion: None,
        }
    }

    #[test]
    fn hot_keys_take_the_newest_request() {
        assert_eq!(newest_request(&[]), None);
        assert_eq!(newest_request(&[req(4), req(9), req(2)]), Some(9));
    }

    #[test]
    fn pet_by_id_else_the_first() {
        let p = |id: &str| PetInfo { id: id.into(), name: id.into(), dir: std::path::PathBuf::new() };
        let list = [p("clawd"), p("other")];
        assert_eq!(pick_pet(&list, "other").map(|p| p.id.as_str()), Some("other"));
        assert_eq!(pick_pet(&list, "gone").map(|p| p.id.as_str()), Some("clawd"));
        assert!(pick_pet(&[], "clawd").is_none());
    }

    fn row(session: &str, kind: RowKind) -> Row {
        Row {
            session: session.into(),
            kind,
            title: String::new(),
            body: String::new(),
            detail: String::new(),
            requests: Vec::new(),
            can_reply: true,
            can_dismiss: true,
            updated: 0.0,
        }
    }

    #[test]
    fn alert_once_per_row_and_seq_and_never_for_working() {
        let mut alerted = HashMap::new();
        let seq = std::cell::Cell::new(1u64);
        let seq_of = |_: &str| Some(seq.get());
        assert!(!new_alerts(&[row("a", RowKind::Working)], seq_of, &mut alerted));
        assert!(new_alerts(&[row("a", RowKind::Done)], seq_of, &mut alerted));
        assert!(!new_alerts(&[row("a", RowKind::Done)], seq_of, &mut alerted));
        seq.set(2);
        assert!(new_alerts(&[row("a", RowKind::Question)], seq_of, &mut alerted));
    }

    fn req_in(id: u64, session: &str) -> PendingRequest {
        PendingRequest { session_id: session.into(), ..req(id) }
    }

    /// Sessions a and b with requests 1, 2 (a) and 3 (b) open
    fn open_three() -> (Sessions, Vec<PendingRequest>) {
        let mut s = Sessions::new();
        s.add_pending("a", "/p", Host::Ghostty, 1, 0.0);
        s.add_pending("a", "/p", Host::Ghostty, 2, 0.0);
        s.add_pending("b", "/q", Host::Ghostty, 3, 0.0);
        (s, vec![req_in(1, "a"), req_in(2, "a"), req_in(3, "b")])
    }

    fn ids(r: &[PendingRequest]) -> Vec<u64> {
        r.iter().map(|r| r.id).collect()
    }

    #[test]
    fn answered_request_leaves_without_a_hand_back() {
        let (mut s, mut r) = open_three();
        assert!(close_requests(&mut s, &mut r, Leave::Answered(1), 5.0).is_empty());
        assert_eq!(ids(&r), [2, 3]);
        assert_eq!(s.get("a").unwrap().pending, [2]);
        assert_eq!(s.get("a").unwrap().state(), SessionState::NeedsPermission);
    }

    #[test]
    fn server_ended_request_leaves_without_a_hand_back() {
        let (mut s, mut r) = open_three();
        assert!(close_requests(&mut s, &mut r, Leave::Gone(3), 5.0).is_empty());
        assert_eq!(ids(&r), [1, 2]);
        assert_eq!(s.get("b").unwrap().state(), SessionState::Working);
        // An id nobody knows changes nothing
        assert!(close_requests(&mut s, &mut r, Leave::Gone(99), 5.0).is_empty());
        assert_eq!(ids(&r), [1, 2]);
    }

    #[test]
    fn stopped_session_hands_back_only_its_requests() {
        let (mut s, mut r) = open_three();
        assert_eq!(close_requests(&mut s, &mut r, Leave::Session("a"), 5.0), [1, 2]);
        assert_eq!(ids(&r), [3]);
        assert!(s.get("a").unwrap().pending.is_empty());
        assert_eq!(s.get("b").unwrap().pending, [3]);
    }

    #[test]
    fn session_ids_without_a_request_are_dropped() {
        // Request 7 is listed by the session but the app never got its record: no row buttons
        let (mut s, mut r) = open_three();
        s.add_pending("a", "/p", Host::Ghostty, 7, 0.0);
        assert_eq!(close_requests(&mut s, &mut r, Leave::Session("a"), 5.0), [1, 2]);
        assert!(s.get("a").unwrap().pending.is_empty());
    }

    #[test]
    fn ended_or_interrupted_session_hands_back_too() {
        // Ended: the session is already gone from Sessions; its requests still go back
        let (mut s, mut r) = open_three();
        let end = winter_claude::HookInput { hook_event_name: "SessionEnd".into(), session_id: "b".into(), ..Default::default() };
        s.apply(&end, Host::Unknown, 1.0);
        assert_eq!(close_requests(&mut s, &mut r, Leave::Session("b"), 5.0), [3]);
        assert_eq!(ids(&r), [1, 2]);
        // Interrupted: Sessions cleared `pending`; the records here still go back
        let int = winter_claude::HookInput { hook_event_name: "Interrupt".into(), session_id: "a".into(), ..Default::default() };
        s.apply(&int, Host::Unknown, 2.0);
        assert_eq!(close_requests(&mut s, &mut r, Leave::Session("a"), 5.0), [1, 2]);
        assert!(r.is_empty());
    }

    #[test]
    fn tray_off_hands_back_every_request() {
        let (mut s, mut r) = open_three();
        assert_eq!(close_requests(&mut s, &mut r, Leave::All, 5.0), [1, 2, 3]);
        assert!(r.is_empty());
        assert!(s.list().iter().all(|x| x.pending.is_empty()));
    }

    fn sessions_with(list: &[(&str, &str, Host)]) -> Sessions {
        let mut s = Sessions::new();
        for (id, cwd, host) in list {
            let ev = winter_claude::HookInput { hook_event_name: "UserPromptSubmit".into(), session_id: (*id).into(), cwd: (*cwd).into(), ..Default::default() };
            s.apply(&ev, host.clone(), 0.0);
        }
        s
    }

    #[test]
    fn replies_are_typed_only_where_they_cannot_go_astray() {
        let tmux = || Host::Terminal("tmux".into());
        let s = sessions_with(&[("a", "/p", Host::Ghostty), ("b", "/q", tmux()), ("c", "/r", Host::ClaudeApp), ("d", "/s", Host::Unknown)]);
        assert_eq!(reply_delivery(&s, "a", || false), Delivery::Ghostty);
        assert_eq!(reply_delivery(&s, "b", || false), Delivery::Tmux);
        assert_eq!(reply_delivery(&s, "c", || true), Delivery::ClaudeApp);
        assert_eq!(reply_delivery(&s, "c", || false), Delivery::ClipboardAndJump, "Claude app, chat not found");
        assert_eq!(reply_delivery(&s, "d", || true), Delivery::ClaudeApp);
        assert_eq!(reply_delivery(&s, "d", || false), Delivery::ClipboardAndJump, "unknown host, chat not found");
        assert_eq!(reply_delivery(&s, "gone", || true), Delivery::ClipboardAndJump);
    }

    #[test]
    fn a_shared_folder_and_host_goes_to_the_clipboard() {
        let tmux = || Host::Terminal("tmux".into());
        let s = sessions_with(&[("a", "/p", Host::Ghostty), ("b", "/p", Host::Ghostty), ("c", "/q", tmux()), ("d", "/q", tmux()), ("e", "/p", tmux())]);
        assert_eq!(reply_delivery(&s, "a", || true), Delivery::ClipboardAndJump);
        assert_eq!(reply_delivery(&s, "c", || true), Delivery::ClipboardAndJump);
        // Same folder, other host: no clash
        assert_eq!(reply_delivery(&s, "e", || true), Delivery::Tmux);
    }

    #[test]
    fn a_quick_second_click_on_another_request_is_ignored() {
        assert!(!ignore_click_answer(None, 5, 10.0));
        assert!(ignore_click_answer(Some((4, 10.0)), 5, 10.2));
        assert!(!ignore_click_answer(Some((4, 10.0)), 5, 10.0 + ANSWER_GUARD));
        assert!(!ignore_click_answer(Some((5, 10.0)), 5, 10.1), "the same request is not a slid row");
    }

    #[test]
    fn open_dismisses_only_news() {
        assert!(dismiss_on_open(SessionState::Done, false));
        assert!(dismiss_on_open(SessionState::Error, false));
        assert!(!dismiss_on_open(SessionState::Done, true), "a question stays");
        assert!(!dismiss_on_open(SessionState::Working, false));
        assert!(!dismiss_on_open(SessionState::WaitingInput, true));
        assert!(!dismiss_on_open(SessionState::NeedsPermission, false));
    }

    #[test]
    fn name_searches_are_throttled() {
        assert!(may_scan(None, 0.0, false));
        assert!(!may_scan(Some(10.0), 10.0 + TITLE_SCAN_NAMELESS - 0.1, false), "a burst of tool events scans once");
        assert!(may_scan(Some(10.0), 10.0 + TITLE_SCAN_NAMELESS, false));
        assert!(!may_scan(Some(10.0), 10.0 + TITLE_SCAN_NAMELESS, true), "named: much rarer");
        assert!(may_scan(Some(10.0), 10.0 + TITLE_SCAN_NAMED, true));
    }
}

//! Claude Code session status on the Mac: the local server's messages, the cards, the jump to a
//! session, sounds and hot keys. The status logic itself lives in `winter-claude`.
//!
//! Everything here works whether snow is showing or paused. Only the lights part of the look needs
//! the overlays (see `StatusGlow`).

use std::collections::HashMap;
use std::process::Command;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSColor, NSControlSize, NSEvent, NSFont, NSLineBreakMode, NSPanel, NSScreen, NSSound,
    NSStatusWindowLevel, NSTextField, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSTimer};
use winter_claude::present::{self, CardText, CLAUDE_APP_BUNDLE, GHOSTTY_BUNDLE};
use winter_claude::{settings_file, Change, Decision, Host, PendingRequest, Server, ServerMsg, Sessions};
use winter_core::AppSettings;
use winter_festive::{SnowmanMood, StatusGlow, DONE_BLINK, SNOWMAN_NEWS};

use super::delegate::Delegate;
use super::hotkeys::{self, HotKeys};
use super::with_app;

/// Port the hooks post to
pub const PORT: u16 = 47823;
const CARD_W: f64 = 400.0;
const PERMISSION_H: f64 = 132.0;
const SESSION_H: f64 = 104.0;
const MARGIN: f64 = 12.0;
const GAP: f64 = 8.0;
const MAX_CARDS: usize = 4;
/// Seconds a done or waiting card stays
const SESSION_CARD_SECONDS: f64 = 10.0;
/// Card ids from here on are session cards; below are permission request ids
const SESSION_CARD_BASE: u64 = 1 << 40;

/// Messages from the server threads, drained on the main thread
static INBOX: Mutex<Vec<ServerMsg>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardAction {
    Allow,
    AlwaysAllow,
    Deny,
    InTerminal,
    Open,
    Dismiss,
}

impl CardAction {
    const ALL: [CardAction; 6] =
        [CardAction::Allow, CardAction::AlwaysAllow, CardAction::Deny, CardAction::InTerminal, CardAction::Open, CardAction::Dismiss];

    pub fn tag(card: u64, a: CardAction) -> isize {
        let i = CardAction::ALL.iter().position(|x| *x == a).unwrap_or(5) as u64;
        ((card << 3) | i) as isize
    }

    pub fn decode(tag: isize) -> (u64, CardAction) {
        let t = tag as u64;
        (t >> 3, CardAction::ALL[((t & 7) as usize).min(5)])
    }
}

struct Card {
    id: u64,
    session: String,
    permission: bool,
    panel: Retained<NSPanel>,
    height: f64,
    timer: Option<Retained<NSTimer>>,
    /// Session cards close at this time (the timer does it; `prune` catches a missed one)
    expires: Option<Instant>,
}

impl Card {
    fn close(self) {
        if let Some(t) = self.timer {
            t.invalidate();
        }
        self.panel.orderOut(None);
        self.panel.close();
    }
}

pub struct Claude {
    mtm: MainThreadMarker,
    delegate: Retained<Delegate>,
    server: Option<Server>,
    pub sessions: Sessions,
    /// Oldest first
    cards: Vec<Card>,
    requests: HashMap<u64, PendingRequest>,
    next_card: u64,
    clock: Instant,
    done_at: Option<Instant>,
    error_at: Option<Instant>,
    hot_keys: HotKeys,
    cards_on: bool,
    hot_keys_on: bool,
    /// The app's hooks are in Claude Code's settings (even when the server could not start)
    hooks_installed: bool,
    /// Why the server is not running, for the Preferences tab
    pub problem: Option<String>,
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

impl Claude {
    pub fn new(mtm: MainThreadMarker, delegate: Retained<Delegate>) -> Self {
        Claude {
            mtm,
            delegate,
            server: None,
            sessions: Sessions::new(),
            cards: Vec::new(),
            requests: HashMap::new(),
            next_card: SESSION_CARD_BASE,
            clock: Instant::now(),
            done_at: None,
            error_at: None,
            hot_keys: HotKeys::default(),
            cards_on: true,
            hot_keys_on: true,
            hooks_installed: false,
            problem: None,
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
        match (&self.server, &self.problem) {
            (Some(_), _) => {
                let n = self.sessions.list().len();
                format!("Connected to Claude Code. {n} active session{}.", if n == 1 { "" } else { "s" })
            }
            (None, Some(p)) => p.clone(),
            (None, None) => "Not connected. Connect adds WinterIsComing's hooks to ~/.claude/settings.json.".into(),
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
                server.set_cards_enabled(self.cards_on);
                self.server = Some(server);
                self.problem = None;
            }
            Err(e) => {
                self.problem = Some(format!(
                    "Claude Code is connected, but port {port} is busy ({e}). Quit the other app that uses it (for example Clawd on Desk), then reopen WinterIsComing."
                ));
            }
        }
    }

    /// At launch: listen when the hooks are already in Claude Code's settings
    pub fn start_if_connected(&mut self) {
        let Ok((_, Some(text))) = read_settings_file() else { return };
        let (Some(port), Some(token)) = (settings_file::connected_port(&text), settings_file::connected_token(&text)) else {
            return;
        };
        self.hooks_installed = true;
        self.start_server(port, token);
    }

    pub fn connect(&mut self) -> Result<(), String> {
        let (path, text) = read_settings_file()?;
        let token = new_token();
        let new = settings_file::connect(text.as_deref(), PORT, &token).map_err(|e| e.to_string())?;
        settings_file::write_with_backup(&path, &new).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        self.hooks_installed = true;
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
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
        for c in self.cards.drain(..) {
            c.close();
        }
        self.requests.clear();
        self.sessions = Sessions::new();
        self.problem = None;
        self.hot_keys.set(false);
        Ok(())
    }

    pub fn shutdown(&mut self) {
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
        for c in self.cards.drain(..) {
            c.close();
        }
        self.hot_keys.set(false);
    }

    pub fn apply_settings(&mut self, st: &AppSettings) {
        self.cards_on = st.claude_cards;
        self.hot_keys_on = st.claude_hotkeys;
        if let Some(server) = &self.server {
            server.set_cards_enabled(st.claude_cards);
        }
        if !st.claude_cards {
            let ids: Vec<u64> = self.cards.iter().map(|c| c.id).collect();
            for id in ids {
                self.close_card(id);
            }
        }
        self.update_hot_keys();
    }

    // MARK: Messages

    /// Handle every waiting server message. Returns true when something changed.
    pub fn drain(&mut self, st: &AppSettings) -> bool {
        let msgs = match INBOX.lock() {
            Ok(mut inbox) => std::mem::take(&mut *inbox),
            Err(_) => return false,
        };
        let changed = !msgs.is_empty();
        for m in msgs {
            self.handle(m, st);
        }
        changed
    }

    fn sound(&self, st: &AppSettings, name: &str) {
        if st.claude_sounds && !st.muted {
            play(name);
        }
    }

    fn handle(&mut self, m: ServerMsg, st: &AppSettings) {
        let now = self.now();
        match m {
            ServerMsg::Event(ev, host) => {
                let back_at_work = matches!(ev.hook_event_name.as_str(), "UserPromptSubmit" | "SessionStart");
                let id = ev.session_id.clone();
                match self.sessions.apply(&ev, host, now) {
                    Some(Change::Done(id)) | Some(Change::Error(id)) => {
                        let failed = self.sessions.get(&id).is_some_and(|s| s.state() == winter_claude::SessionState::Error);
                        if failed {
                            self.error_at = Some(Instant::now());
                        } else {
                            self.done_at = Some(Instant::now());
                        }
                        self.close_session_cards(&id, true);
                        self.sound(st, "Tink");
                        self.show_session_card(&id);
                    }
                    Some(Change::Waiting(id)) => {
                        self.close_session_cards(&id, false);
                        self.sound(st, "Tink");
                        self.show_session_card(&id);
                    }
                    Some(Change::Ended(id)) => self.close_session_cards(&id, true),
                    None => {
                        if back_at_work {
                            self.close_session_cards(&id, false);
                        }
                    }
                }
            }
            ServerMsg::Permission(p) => {
                if !self.cards_on {
                    // Cards went off while this request came in: Claude Code asks itself
                    if let Some(server) = &self.server {
                        server.answer(p.id, Decision::Release);
                    }
                    return;
                }
                self.sessions.add_pending(&p.session_id, &p.cwd, p.host.clone(), p.id, now);
                self.close_session_cards(&p.session_id, false);
                self.show_permission_card(&p);
                self.sound(st, "Glass");
                self.requests.insert(p.id, p);
            }
            ServerMsg::PermissionGone(id) => {
                self.sessions.remove_pending(id);
                self.requests.remove(&id);
                self.close_card(id);
            }
        }
        self.update_hot_keys();
    }

    pub fn prune(&mut self) {
        let now = self.now();
        self.sessions.prune(now);
        let late: Vec<u64> = self.cards.iter().filter(|c| c.expires.is_some_and(|t| Instant::now() >= t)).map(|c| c.id).collect();
        for id in late {
            self.close_card(id);
        }
    }

    // MARK: Look

    /// How many sessions wait for the user (the number beside the menu-bar icon)
    pub fn attention(&self) -> usize {
        let s = self.sessions.summary();
        s.needs_permission + s.waiting_input
    }

    /// The light strand's status at model time `model_time`
    pub fn glow(&self, model_time: f64) -> StatusGlow {
        if self.attention() > 0 {
            return StatusGlow::Waiting;
        }
        match self.done_at {
            Some(t) if t.elapsed().as_secs_f64() < DONE_BLINK => StatusGlow::Done { since: model_time - t.elapsed().as_secs_f64() },
            _ => StatusGlow::None,
        }
    }

    /// What the snowman shows at model time `model_time`
    pub fn snowman(&self, model_time: f64, enabled: bool) -> SnowmanMood {
        if !enabled || !self.listening() {
            return SnowmanMood::Hidden;
        }
        if self.attention() > 0 {
            return SnowmanMood::Waiting;
        }
        let recent = |t: Option<Instant>| t.map(|t| t.elapsed().as_secs_f64()).filter(|e| *e < SNOWMAN_NEWS);
        // The most recent news wins
        match (recent(self.done_at), recent(self.error_at)) {
            (Some(d), Some(e)) if e < d => return SnowmanMood::Error { since: model_time - e },
            (Some(d), _) => return SnowmanMood::Done { since: model_time - d },
            (None, Some(e)) => return SnowmanMood::Error { since: model_time - e },
            _ => {}
        }
        if self.sessions.summary().working > 0 {
            SnowmanMood::Working
        } else {
            SnowmanMood::Idle
        }
    }

    // MARK: Actions

    pub fn card_action(&mut self, tag: isize) {
        let (id, action) = CardAction::decode(tag);
        let decision = match action {
            CardAction::Allow => Some(Decision::Allow),
            CardAction::AlwaysAllow => Some(Decision::AllowAlways),
            CardAction::Deny => Some(Decision::Deny),
            CardAction::InTerminal => Some(Decision::Release),
            CardAction::Open => {
                if let Some(session) = self.cards.iter().find(|c| c.id == id).map(|c| c.session.clone()) {
                    self.jump(&session);
                }
                if id >= SESSION_CARD_BASE {
                    self.close_card(id);
                }
                return;
            }
            CardAction::Dismiss => {
                self.close_card(id);
                return;
            }
        };
        if let (Some(d), Some(server)) = (decision, &self.server) {
            server.answer(id, d);
        }
        if action == CardAction::InTerminal {
            if let Some(session) = self.cards.iter().find(|c| c.id == id).map(|c| c.session.clone()) {
                self.jump(&session);
            }
        }
        self.close_card(id);
        self.update_hot_keys();
    }

    /// Control-Shift-Y / N: answer the newest permission card
    pub fn hot_key(&mut self, key: u32) {
        let Some(id) = self.cards.iter().rev().find(|c| c.permission).map(|c| c.id) else { return };
        let action = if key == hotkeys::ALLOW { CardAction::Allow } else { CardAction::Deny };
        self.card_action(CardAction::tag(id, action));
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
            _ => open_bundle(CLAUDE_APP_BUNDLE),
        }
    }



    // MARK: Cards

    fn update_hot_keys(&mut self) {
        let want = self.hot_keys_on && self.cards.iter().any(|c| c.permission);
        self.hot_keys.set(want);
    }

    fn show_permission_card(&mut self, p: &PendingRequest) {
        let text = present::permission_card(p);
        let mut buttons = vec![("Allow", CardAction::Allow)];
        if p.suggestion.is_some() {
            buttons.push(("Always Allow", CardAction::AlwaysAllow));
        }
        buttons.push(("Deny", CardAction::Deny));
        if !matches!(p.host, Host::ClaudeApp) {
            buttons.push(("Answer in Terminal", CardAction::InTerminal));
        }
        self.add_card(p.id, &p.session_id, true, &text, &buttons);
    }

    fn show_session_card(&mut self, session: &str) {
        if !self.cards_on {
            return;
        }
        let Some(text) = self.sessions.get(session).and_then(present::session_card) else { return };
        let id = self.next_card;
        self.next_card += 1;
        self.add_card(id, session, false, &text, &[("Dismiss", CardAction::Dismiss)]);
        let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
            with_app(|a| a.claude.close_card(id));
        });
        let t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(SESSION_CARD_SECONDS, false, &block) };
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            c.timer = Some(t);
            c.expires = Some(Instant::now() + std::time::Duration::from_secs_f64(SESSION_CARD_SECONDS));
        }
    }

    /// Close the cards of `session`: its done and waiting cards, and with `all` its permission cards too
    /// Permission cards closed this way hand their request back to Claude Code, so it never waits on a
    /// card that is gone.
    fn close_session_cards(&mut self, session: &str, all: bool) {
        let ids: Vec<(u64, bool)> =
            self.cards.iter().filter(|c| c.session == session && (all || !c.permission)).map(|c| (c.id, c.permission)).collect();
        for (id, permission) in ids {
            if permission {
                if let Some(server) = &self.server {
                    server.answer(id, Decision::Release);
                }
                self.requests.remove(&id);
            }
            self.close_card(id);
        }
        if all {
            // Requests of this session that never got a card (cards off, or more than fit)
            let open: Vec<u64> = self.requests.values().filter(|r| r.session_id == session).map(|r| r.id).collect();
            for id in open {
                if let Some(server) = &self.server {
                    server.answer(id, Decision::Release);
                }
                self.requests.remove(&id);
            }
        }
    }

    pub fn close_card(&mut self, id: u64) {
        if let Some(i) = self.cards.iter().position(|c| c.id == id) {
            self.cards.remove(i).close();
            self.layout();
            self.update_hot_keys();
        }
    }

    fn add_card(&mut self, id: u64, session: &str, permission: bool, text: &CardText, buttons: &[(&str, CardAction)]) {
        let mtm = self.mtm;
        let h = if permission { PERMISSION_H } else { SESSION_H };
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(CARD_W, h));
        let panel = {
            NSPanel::initWithContentRect_styleMask_backing_defer(
                NSPanel::alloc(mtm),
                frame,
                NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setHidesOnDeactivate(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setFloatingPanel(true);
        panel.setLevel(NSStatusWindowLevel);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );

        let fx = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
        fx.setMaterial(NSVisualEffectMaterial::HUDWindow);
        fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        fx.setState(NSVisualEffectState::Active);
        fx.setWantsLayer(true);
        if let Some(layer) = fx.layer() {
            layer.setCornerRadius(12.0);
            layer.setMasksToBounds(true);
        }

        let pad = 14.0;
        let title = NSTextField::labelWithString(&s(&text.title), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        title.setFrame(NSRect::new(NSPoint::new(pad, h - 30.0), NSSize::new(CARD_W - 2.0 * pad, 18.0)));
        fx.addSubview(&title);

        let body = NSTextField::wrappingLabelWithString(&s(&text.body), mtm);
        body.setFont(Some(&NSFont::systemFontOfSize(12.0)));
        body.setTextColor(Some(&NSColor::secondaryLabelColor()));
        body.setMaximumNumberOfLines(if permission { 3 } else { 2 });
        body.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let body_y = 46.0;
        body.setFrame(NSRect::new(NSPoint::new(pad, body_y), NSSize::new(CARD_W - 2.0 * pad, h - 36.0 - body_y)));
        fx.addSubview(&body);

        // Buttons left to right, Open on the right edge
        let make = |label: &str, action: CardAction| {
            let b = unsafe {
                NSButton::buttonWithTitle_target_action(&s(label), Some(&self.delegate), Some(sel!(claudeCard:)), mtm)
            };
            b.setControlSize(NSControlSize::Small);
            b.setFont(Some(&NSFont::systemFontOfSize(11.0)));
            b.setTag(CardAction::tag(id, action));
            b.sizeToFit();
            b
        };
        let mut x = pad - 4.0;
        for (label, action) in buttons {
            let b = make(label, *action);
            let w = b.frame().size.width;
            b.setFrame(NSRect::new(NSPoint::new(x, 10.0), NSSize::new(w, 26.0)));
            x += w + 4.0;
            fx.addSubview(&b);
        }
        let open = make("Open", CardAction::Open);
        let w = open.frame().size.width;
        open.setFrame(NSRect::new(NSPoint::new(CARD_W - pad + 4.0 - w, 10.0), NSSize::new(w, 26.0)));
        fx.addSubview(&open);

        panel.setContentView(Some(&fx));
        self.cards.push(Card { id, session: session.to_string(), permission, panel, height: h, timer: None, expires: None });
        self.layout();
    }

    /// Stack the newest cards at the top right of the screen with the pointer
    fn layout(&self) {
        let mtm = self.mtm;
        let mouse = NSEvent::mouseLocation();
        let screens = NSScreen::screens(mtm);
        let screen = screens
            .iter()
            .find(|sc| {
                let f = sc.frame();
                mouse.x >= f.origin.x && mouse.x < f.origin.x + f.size.width && mouse.y >= f.origin.y && mouse.y < f.origin.y + f.size.height
            })
            .or_else(|| NSScreen::mainScreen(mtm));
        let Some(screen) = screen else { return };
        let v = screen.visibleFrame();
        let mut top = v.origin.y + v.size.height - MARGIN;
        let x = v.origin.x + v.size.width - CARD_W - MARGIN;
        // Newest first, permission cards ahead of session cards, so a request is never hidden
        let order = self.cards.iter().rev().filter(|c| c.permission).chain(self.cards.iter().rev().filter(|c| !c.permission));
        for (n, c) in order.enumerate() {
            if n >= MAX_CARDS {
                c.panel.orderOut(None);
                continue;
            }
            let frame = NSRect::new(NSPoint::new(x, top - c.height), NSSize::new(CARD_W, c.height));
            c.panel.setFrame_display(frame, true);
            c.panel.orderFrontRegardless();
            top -= c.height + GAP;
        }
    }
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
    // tmux reports real paths (/private/tmp, not /tmp): compare both sides resolved
    let real = |p: &str| std::fs::canonicalize(p).map(|r| r.to_string_lossy().into_owned()).unwrap_or_else(|_| p.trim_end_matches('/').to_string());
    let cwd = real(cwd);
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        let Some(tmux) = ["/opt/homebrew/bin/tmux", "/usr/local/bin/tmux", "/usr/bin/tmux"]
            .into_iter()
            .find(|p| std::path::Path::new(p).exists())
        else {
            return;
        };
        let run = |args: &[&str]| -> Option<String> {
            let out = Command::new(tmux).args(args).output().ok()?;
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
        };
        let panes = run(&["list-panes", "-a", "-F", "#{pane_id}\t#{pane_current_path}\t#{pane_current_command}"]).unwrap_or_default();
        let mut pick: Option<(String, bool)> = None;
        for line in panes.lines() {
            let mut f = line.split('\t');
            let (Some(id), Some(path), cmd) = (f.next(), f.next(), f.next().unwrap_or("")) else { continue };
            if real(path) != cwd {
                continue;
            }
            let claude = cmd.contains("claude") || cmd == "node";
            if pick.as_ref().map_or(true, |(_, c)| claude && !c) {
                pick = Some((id.to_string(), claude));
            }
        }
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
    use super::CardAction;

    #[test]
    fn card_tags_round_trip() {
        for a in CardAction::ALL {
            for id in [1u64, 77, super::SESSION_CARD_BASE + 3] {
                assert_eq!(CardAction::decode(CardAction::tag(id, a)), (id, a));
            }
        }
    }
}

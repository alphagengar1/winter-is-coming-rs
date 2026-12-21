//! App state and behaviour (`AppDelegate.swift`, `OverlayController.swift`, the frame half of
//! `SnowScene.swift`).

use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSApplication, NSCellImagePosition, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength, NSWindow,
};
use objc2_foundation::{NSProcessInfo, NSString, NSTimer};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use winter_audio::BellAudio;
use winter_core::{AppSettings, AtmosEvent, BellEvent, CursorPreset, DisplayInfo, LightMode, Season, SnowPreset, SurfaceManager, Theme, TrailStyle};
use winter_festive::{DisplayView, FestiveArt};
use winter_platform::{displays_into, mac::displays::screen_for, DockTracker, SuspendReasons, SystemEvent};
use winter_play::PlayArt;
use winter_render::{Gpu, SeasonLook};

use super::claude::Claude;
use super::delegate::Delegate;
use super::host::SystemHost;
use super::overlay::{MouseKind, Overlay};
use super::prefs::Preferences;
use super::scene;
use super::{with_app, Launch};
use crate::model::{AudioOut, SnowModel};

/// What a menu item does, packed into its tag
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    TogglePause,
    Theme(usize),
    Weather(usize),
    Companion(usize),
    Trail(usize),
    Lights(usize),
    ToggleBells,
    ToggleMute,
    FlySanta,
    ShowEvent,
    TogglePlay,
    ClearSnow,
    Preferences,
    Quit,
    /// Switch the pet's hover on or off
    TogglePetHover,
    /// Jump to the n-th Claude Code session in the menu
    ClaudeSession(usize),
    None,
}

impl MenuAction {
    pub fn encode(self) -> isize {
        match self {
            MenuAction::TogglePause => 1,
            MenuAction::Theme(i) => 100 + i as isize,
            MenuAction::Weather(i) => 200 + i as isize,
            MenuAction::Companion(i) => 300 + i as isize,
            MenuAction::Trail(i) => 400 + i as isize,
            MenuAction::Lights(i) => 500 + i as isize,
            MenuAction::ClaudeSession(i) => 600 + i.min(99) as isize,
            MenuAction::ToggleBells => 2,
            MenuAction::ToggleMute => 3,
            MenuAction::FlySanta => 4,
            MenuAction::ShowEvent => 5,
            MenuAction::TogglePlay => 6,
            MenuAction::ClearSnow => 7,
            MenuAction::Preferences => 8,
            MenuAction::Quit => 9,
            MenuAction::TogglePetHover => 10,
            MenuAction::None => 0,
        }
    }

    pub fn decode(tag: isize) -> Self {
        let i = (tag % 100) as usize;
        match tag {
            1 => MenuAction::TogglePause,
            2 => MenuAction::ToggleBells,
            3 => MenuAction::ToggleMute,
            4 => MenuAction::FlySanta,
            5 => MenuAction::ShowEvent,
            6 => MenuAction::TogglePlay,
            7 => MenuAction::ClearSnow,
            8 => MenuAction::Preferences,
            9 => MenuAction::Quit,
            10 => MenuAction::TogglePetHover,
            100..=199 => MenuAction::Theme(i),
            200..=299 => MenuAction::Weather(i),
            300..=399 => MenuAction::Companion(i),
            400..=499 => MenuAction::Trail(i),
            500..=599 => MenuAction::Lights(i),
            600..=699 => MenuAction::ClaudeSession(i),
            _ => MenuAction::None,
        }
    }
}

struct Audio<'a>(&'a mut BellAudio);

impl AudioOut for Audio<'_> {
    fn update(&mut self, dt: f64, shimmer_gain: f64, event: Option<BellEvent>, wind: f64) {
        self.0.update(dt, shimmer_gain, event, wind);
    }
    fn running(&self) -> bool {
        self.0.running()
    }
}

extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
}

pub struct App {
    mtm: MainThreadMarker,
    delegate: Retained<Delegate>,
    launch: Launch,
    pub settings: AppSettings,
    settings_path: Option<PathBuf>,
    pub model: SnowModel,
    host: SystemHost,
    audio: BellAudio,
    gpu: Gpu,
    overlays: Vec<Overlay>,
    festive_art: Option<FestiveArt>,
    play_art: Option<PlayArt>,
    status_item: Option<Retained<NSStatusItem>>,
    prefs: Option<Preferences>,
    timers: Vec<Retained<NSTimer>>,
    display_buf: Vec<DisplayInfo>,
    displays_generation: u64,
    /// Paused from the menu: overlays are taken off screen
    paused: bool,
    /// Paused by the power settings (on battery, Low Power Mode)
    auto_paused: bool,
    /// Rendering stopped by the system (display asleep, screen locked, user switched)
    suspended: bool,
    event_cursor: usize,
    last_play_now: f64,
    started: Instant,
    trimmed_heap: bool,
    /// Claude Code session status
    pub claude: Claude,
    /// Number shown beside the menu-bar icon (sessions waiting for the user)
    shown_attention: usize,
    /// Session ids in the order the menu listed them when it last opened
    menu_sessions: Vec<String>,
    /// The ground height last given to the corner pet (global y); `None` = none sent, or the screen's bottom edge
    pet_ground: Option<f64>,
    /// How the season showing is drawn (`None`: winter, or no season), and which season that is for
    look: Option<SeasonLook>,
    look_for: Option<Season>,
}

/// `~/Library/Application Support/WinterIsComing/settings.v3.json`
fn settings_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join("Library/Application Support/WinterIsComing").join(AppSettings::FILE_NAME)
}

/// Window corners are rounder from macOS 26 on. The radius is not available from the system, so this is
/// the standard window's value; the snow line follows it.
fn corner_radius() -> f64 {
    let v = NSProcessInfo::processInfo().operatingSystemVersion();
    if v.majorVersion >= 26 { 16.0 } else { 10.0 }
}

impl App {
    pub fn launch(mtm: MainThreadMarker, delegate: Retained<Delegate>, launch: Launch) -> Self {
        let (mut settings, settings_path) = match launch.smoke {
            Some(_) => (launch.smoke_settings.as_ref().map_or_else(AppSettings::default, |f| AppSettings::load(Path::new(f))), None),
            None => {
                let p = settings_path();
                (AppSettings::load(&p), Some(p))
            }
        };
        if let Some(p) = launch.smoke_preset {
            settings.companion = p;
        }
        let mut host = SystemHost::new(mtm);
        let mut displays = Vec::new();
        displays_into(mtm, &mut displays);
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(1);
        let model = SnowModel::new(&displays, &mut host, settings.weather, seed, corner_radius());
        let gpu = match Gpu::new() {
            Ok(g) => g,
            Err(e) => {
                eprintln!("WinterIsComing: Metal is not available: {e}");
                std::process::exit(1);
            }
        };
        let displays_generation = host.events.displays_generation();
        let claude = Claude::new(mtm, delegate.clone());
        App {
            mtm,
            delegate,
            launch,
            settings,
            settings_path,
            model,
            host,
            audio: BellAudio::new(),
            gpu,
            overlays: Vec::new(),
            festive_art: None,
            play_art: None,
            status_item: None,
            prefs: None,
            timers: Vec::new(),
            display_buf: displays,
            displays_generation,
            paused: false,
            auto_paused: false,
            suspended: false,
            event_cursor: 0,
            last_play_now: 0.0,
            started: Instant::now(),
            trimmed_heap: false,
            claude,
            shown_attention: 0,
            menu_sessions: Vec::new(),
            pet_ground: None,
            look: None,
            look_for: None,
        }
    }

    /// Second half of launch, once the state is installed (timers and handlers call back into it)
    pub fn after_launch(&mut self) {
        self.sync_screens();
        if self.launch.smoke.is_none() {
            self.claude.start_if_connected();
        }
        self.apply();
        self.setup_menu();
        let s = self.system_suspended();
        self.set_suspended(s);

        // Stop rendering and sound while nobody can see it; follow display changes
        self.host.events.set_handler(|e| {
            with_app(|a| a.system_event(e));
        });

        // Automatic pausing (battery, Low Power Mode) is checked every few seconds, also while paused
        let block = RcBlock::new(|_t: NonNull<NSTimer>| {
            with_app(|a| a.periodic());
        });
        let t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(5.0, true, &block) };
        t.setTolerance(2.0);
        self.timers.push(t);
        self.check_auto_pause();
        self.update_running();

        if let Some(seconds) = self.launch.smoke {
            let block = RcBlock::new(|_t: NonNull<NSTimer>| {
                with_app(|a| a.smoke_report());
                let mtm = MainThreadMarker::new().expect("main thread");
                NSApplication::sharedApplication(mtm).terminate(None);
            });
            let t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) };
            self.timers.push(t);
        }
    }

    pub fn shutdown(&mut self) {
        for t in self.timers.drain(..) {
            t.invalidate();
        }
        self.audio.stop();
        self.claude.shutdown();
        self.save();
        for o in self.overlays.drain(..) {
            o.close();
        }
    }

    fn smoke_report(&mut self) {
        let seconds = self.launch.smoke.unwrap_or(1.0);
        println!("smoke: {}", self.model.performance_report());
        println!(
            "smoke: {:.1} model frames/s, {} windows tracked, snow {:.0} px², click-through {}, {:.0} s",
            self.model.stats.frames as f64 / seconds,
            self.model.surfaces.window_count(),
            self.model.surfaces.total_area(),
            if self.overlays.iter().all(|o| !o.capture) { "yes" } else { "NO" },
            self.started.elapsed().as_secs_f64()
        );
        if self.hidden() || self.suspended {
            println!(
                "smoke: not drawing (paused {}, auto-paused {}, suspended {:?})",
                self.paused,
                self.auto_paused,
                self.host.events.suspended()
            );
        }
    }

    fn save(&self) {
        if let Some(p) = &self.settings_path {
            if let Err(e) = self.settings.save(p) {
                eprintln!("WinterIsComing: could not save settings: {e}");
            }
        }
    }

    /// Every change is saved at once and pushed into the running app
    pub fn set_settings(&mut self, s: AppSettings) {
        self.settings = s.clamped();
        self.save();
        self.apply();
    }

    /// Push every setting into the running app
    fn apply(&mut self) {
        let s = self.settings.clone();
        self.model.apply(&s);
        // Mute and switching sound off stop the engine at once
        let (bells, ambience) = self.audio.apply_settings(&s);
        if !bells && !ambience {
            self.audio.stop();
        }
        self.model.refresh_environment(&mut self.host);
        self.check_auto_pause();
        self.claude.apply_settings(&s);
        self.refresh_preferences();
    }

    // MARK: Pausing

    fn hidden(&self) -> bool {
        self.paused || self.auto_paused
    }

    /// Show or hide the overlays and start or stop their display links to match the state
    fn update_running(&mut self) {
        let visible = !self.hidden();
        let running = visible && !self.suspended;
        for o in &mut self.overlays {
            o.order(visible);
            o.set_running(running);
            if !running {
                // Nothing is drawn: give back drawables and buffers
                o.renderer.release();
                o.strip.release();
            }
        }
        // The pet is its own window and stays while the snow is paused; with no snow drawn it stands
        // on the screen's bottom edge
        if !visible {
            self.pet_ground = None;
            self.claude.corner.set_ground(None);
        }
        if !running {
            self.audio.stop();
            self.model.reset_clock();
            self.last_play_now = 0.0;
        }
    }

    fn set_paused(&mut self, p: bool) {
        self.paused = p;
        self.update_running();
    }

    fn check_auto_pause(&mut self) {
        let p = winter_platform::read_power(self.host.events.suspended());
        let pause = p.auto_pause(self.settings.pause_on_battery, self.settings.pause_on_low_power);
        if pause != self.auto_paused {
            self.auto_paused = pause;
            self.update_running();
        }
    }

    fn periodic(&mut self) {
        self.check_auto_pause();
        // Messages that arrived while the app was busy, and sessions that went quiet long ago
        self.claude_drain();
        self.claude.prune();
        self.claude.settle(&self.settings);
        self.claude.poll_limits();
        self.update_status_title();
        self.refresh_suspended();
        // A display change that arrived while the app was busy
        if self.host.events.displays_generation() != self.displays_generation {
            self.sync_screens();
        }
        // Launch work (shader compile, drawing the festive art) leaves freed heap pages behind;
        // give them back to the system once that is over
        if !self.trimmed_heap {
            self.trimmed_heap = true;
            unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
        }
    }

    /// Why the system stops drawing right now. The screen-lock part is read from the session itself:
    /// AppKit holds back distributed notifications (where lock and unlock arrive) while a menu-bar
    /// app is inactive, so an unlock could go unnoticed and the snow would never come back.
    fn system_suspended(&self) -> bool {
        if self.launch.smoke.is_some() {
            return false; // a smoke run is a measurement and draws regardless
        }
        let mut r = self.host.events.suspended();
        r.remove(SuspendReasons::LOCK);
        if screen_locked() {
            r.insert(SuspendReasons::LOCK);
        }
        !r.is_empty()
    }

    /// The one place `suspended` is set: the pet's timer follows it
    fn set_suspended(&mut self, on: bool) {
        self.suspended = on;
        self.claude.corner.set_suspended(on);
    }

    fn refresh_suspended(&mut self) {
        let s = self.system_suspended();
        if s != self.suspended {
            self.set_suspended(s);
            self.update_running();
        }
    }

    fn system_event(&mut self, e: SystemEvent) {
        match e {
            SystemEvent::DisplaysChanged => self.sync_screens(),
            SystemEvent::SuspendChanged(_) => self.refresh_suspended(),
            SystemEvent::AccessibilityChanged => self.model.refresh_environment(&mut self.host),
            SystemEvent::SpaceChanged => {}
        }
    }

    // MARK: Displays

    /// Displays were connected, disconnected, rearranged or changed resolution or scaling
    fn sync_screens(&mut self) {
        self.displays_generation = self.host.events.displays_generation();
        displays_into(self.mtm, &mut self.display_buf);
        self.model.set_displays(&self.display_buf);
        let list = std::mem::take(&mut self.display_buf);
        let mut keep = Vec::with_capacity(list.len());
        for o in self.overlays.drain(..) {
            if list.iter().any(|d| d.id == o.id) {
                keep.push(o);
            } else {
                o.close();
            }
        }
        for d in &list {
            let Some(screen) = screen_for(self.mtm, d.id) else { continue };
            let scale = render_scale(screen.backingScaleFactor());
            match keep.iter_mut().find(|o| o.id == d.id) {
                Some(o) => {
                    if o.rect != d.rect {
                        o.set_frame(d.rect, &screen, scale);
                    }
                }
                None => keep.push(Overlay::new(self.mtm, &self.gpu, d.id, d.rect, &screen, scale)),
            }
        }
        self.overlays = keep;
        self.display_buf = list;
        self.claude.corner.reposition();
        self.update_running();
    }

    /// Stand the corner pet on the snow below it: the same ground lookup the old in-snow pet used
    /// (the ground of the main display, at the pet's x, at most 120 pt high). Sent only when it moved
    /// by a point or more.
    fn place_pet(&mut self, id: i64) {
        let Some(d) = self.overlays.iter().find(|o| o.id == id).map(|o| o.rect) else { return };
        if d.min_x != 0.0 || d.min_y != 0.0 {
            return; // only the main display
        }
        let Some(x) = self.claude.corner.pet_x() else { return };
        let x = x.round();
        let ground = self
            .model
            .surfaces
            .surface(SurfaceManager::ground_id(id))
            .and_then(|g| g.field.col(x).map(|c| g.field.surface(c)))
            .unwrap_or(d.min_y)
            .clamp(d.min_y, d.min_y + 120.0);
        if self.pet_ground.is_none_or(|g| (g - ground).abs() >= 1.0) {
            self.pet_ground = Some(ground);
            self.claude.corner.set_ground(Some(ground));
        }
    }

    // MARK: Frame loop

    /// One display-link tick for display `id` at host time `now` (seconds)
    pub fn frame(&mut self, id: i64, now: f64) {
        if self.hidden() || self.suspended {
            return;
        }
        // Whichever display ticks first advances the shared model
        let mut audio = Audio(&mut self.audio);
        self.model.advance_to(now, &mut self.host, Some(&mut audio));
        if now > self.last_play_now {
            let dt = if self.last_play_now == 0.0 { 0.0 } else { (now - self.last_play_now).min(0.1) };
            self.last_play_now = now;
            self.model.step_play(dt);
        }

        let status = self.claude.glow(self.model.time());
        let alert_age = self.claude.alert_age();
        self.place_pet(id);
        let Some(o) = self.overlays.iter_mut().find(|o| o.id == id) else { return };
        let model = &mut self.model;
        let light = model.light_background();
        // Only the drawing counts as render time (the model step is measured on its own)
        let t0 = Instant::now();
        let mut f = o.renderer.begin(&mut self.gpu);
        let festive_art = *self.festive_art.get_or_insert_with(|| FestiveArt::register(&mut f));
        let play_art = self.play_art.get_or_insert_with(|| PlayArt::register(&mut f));
        // The season's pictures go into the atlas the first time it shows (winter has none)
        let season = model.season();
        if self.look_for != Some(season) {
            self.look = winter_seasons::look(season, &mut f);
            self.look_for = Some(season);
        }
        scene::draw_falling(&mut f, model, id, self.look.as_ref(), light);
        let view = DisplayView {
            display_id: id,
            display: o.rect,
            top_inset: o.top_inset,
            time: model.time(),
            settings: model.settings(),
            surfaces: &model.surfaces,
            wind: &model.wind,
            status,
            alert_age,
        };
        festive_art.draw_scene(&mut f, &model.festive, &view);
        let cursor = (model.cursor.x, model.cursor.y);
        let mut wants_mouse = false;
        if let Some(d) = model.display_mut(id) {
            if d.play.is_active() {
                d.play.draw(play_art, &mut f);
            }
            wants_mouse = d.play.wants_mouse(cursor);
        }
        f.finish();
        // The lights, sharp, in their own band
        let view = DisplayView {
            display_id: id,
            display: o.rect,
            top_inset: o.top_inset,
            time: model.time(),
            settings: model.settings(),
            surfaces: &model.surfaces,
            wind: &model.wind,
            status,
            alert_age,
        };
        let mut f = o.strip.begin(&mut self.gpu);
        festive_art.draw_lights(&mut f, &view);
        f.finish();
        // Play Mode: catch clicks only over a snowball
        o.set_capture(wants_mouse);
        // The user's frame-rate limit, halved while the system is short of power or running hot
        o.set_fps(model.target_fps());
        model.add_sync_time(t0.elapsed().as_nanos() as u64);
    }

    pub fn mouse(&mut self, id: i64, kind: MouseKind) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let _ = mtm;
        let p = objc2_app_kit::NSEvent::mouseLocation();
        let Some(d) = self.model.display_mut(id) else { return };
        match kind {
            MouseKind::Down => d.play.mouse_down((p.x, p.y)),
            MouseKind::Dragged => d.play.mouse_dragged((p.x, p.y)),
            MouseKind::Up => d.play.mouse_up(),
        }
    }

    // MARK: Menu

    fn setup_menu(&mut self) {
        let bar = NSStatusBar::systemStatusBar();
        let item = bar.statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = item.button(self.mtm) {
            let name = NSString::from_str("snowflake");
            let desc = NSString::from_str("WinterIsComing");
            match NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, Some(&desc)) {
                Some(image) => {
                    image.setTemplate(true);
                    button.setImage(Some(&image));
                }
                None => button.setTitle(&NSString::from_str("❄︎")),
            }
        }
        let menu = NSMenu::new(self.mtm);
        menu.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*self.delegate)));
        item.setMenu(Some(&menu));
        self.status_item = Some(item);
    }

    fn item(&self, title: &str, action: MenuAction, key: &str, on: bool) -> Retained<NSMenuItem> {
        let it = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm),
                &NSString::from_str(title),
                Some(sel!(menuAction:)),
                &NSString::from_str(key),
            )
        };
        unsafe { it.setTarget(Some(&self.delegate)) };
        it.setTag(action.encode());
        it.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        it
    }

    fn submenu(&self, title: &str, items: Vec<Retained<NSMenuItem>>) -> Retained<NSMenuItem> {
        let parent = self.item(title, MenuAction::None, "", false);
        unsafe { parent.setAction(None) };
        let sub = NSMenu::new(self.mtm);
        for i in &items {
            sub.addItem(i);
        }
        parent.setSubmenu(Some(&sub));
        parent
    }

    /// Rebuilt each time the menu opens, so it always shows the current settings
    pub fn fill_menu(&mut self, menu: &NSMenu) {
        menu.removeAllItems();
        let s = self.settings.clone();
        let sep = || NSMenuItem::separatorItem(self.mtm);

        menu.addItem(&self.item(if self.paused { "Resume Snow" } else { "Pause Snow" }, MenuAction::TogglePause, "p", false));
        if self.auto_paused {
            let note = self.item("Paused automatically (power settings)", MenuAction::None, "", false);
            unsafe { note.setAction(None) };
            note.setEnabled(false);
            menu.addItem(&note);
        }
        menu.addItem(&sep());
        let themes = Theme::ALL.iter().enumerate().map(|(i, t)| self.item(t.display_name(), MenuAction::Theme(i), "", false)).collect();
        menu.addItem(&self.submenu("Theme", themes));
        for (i, p) in SnowPreset::ALL.iter().enumerate() {
            menu.addItem(&self.item(p.display_name(), MenuAction::Weather(i), "", *p == s.weather));
        }
        menu.addItem(&sep());
        let companions = CursorPreset::ALL
            .iter()
            .enumerate()
            .map(|(i, p)| self.item(p.display_name(), MenuAction::Companion(i), "", *p == s.companion))
            .collect();
        menu.addItem(&self.submenu("Cursor Effect", companions));
        let trails = TrailStyle::ALL
            .iter()
            .enumerate()
            .map(|(i, t)| self.item(t.display_name(), MenuAction::Trail(i), "", *t == s.trail))
            .collect();
        menu.addItem(&self.submenu("Cursor Trail", trails));
        let lights = LightMode::ALL
            .iter()
            .enumerate()
            .map(|(i, m)| self.item(m.display_name(), MenuAction::Lights(i), "", *m == s.lights))
            .collect();
        menu.addItem(&self.submenu("Christmas Lights", lights));
        menu.addItem(&self.item("Sleigh Bells", MenuAction::ToggleBells, "", s.bells));
        menu.addItem(&self.item("Mute All Sound", MenuAction::ToggleMute, "m", s.muted));
        menu.addItem(&sep());
        menu.addItem(&self.item("Fly Santa Now", MenuAction::FlySanta, "", false));
        menu.addItem(&self.item("Show an Event Now", MenuAction::ShowEvent, "", false));
        menu.addItem(&self.item("Play Mode (Snowballs)", MenuAction::TogglePlay, "", self.model.play_mode()));
        menu.addItem(&self.item("Clear Snow", MenuAction::ClearSnow, "c", false));
        menu.addItem(&sep());
        self.menu_sessions.clear();
        // The plan's limits, read again now so the line is current each time the menu opens.
        // Without Claude Code connected it shows only once there are numbers.
        self.claude.poll_limits();
        let listening = self.claude.listening();
        let limits = listening || self.claude.has_limits();
        if limits {
            let line = self.item(&self.claude.limits_menu_line(), MenuAction::None, "", false);
            unsafe { line.setAction(None) };
            line.setEnabled(false);
            menu.addItem(&line);
        }
        if listening {
            menu.addItem(&self.item("Pet Wakes on Hover", MenuAction::TogglePetHover, "", self.settings.claude_pet_hover));
            let header = self.item("Claude Sessions", MenuAction::None, "", false);
            unsafe { header.setAction(None) };
            header.setEnabled(false);
            menu.addItem(&header);
            let list = self.claude.sessions.list();
            if list.is_empty() {
                let none = self.item("No active sessions", MenuAction::None, "", false);
                unsafe { none.setAction(None) };
                none.setEnabled(false);
                menu.addItem(&none);
            }
            for (i, sess) in list.iter().enumerate().take(100) {
                let it = self.item(&winter_claude::present::menu_line(sess), MenuAction::ClaudeSession(i), "", false);
                it.setIndentationLevel(1);
                menu.addItem(&it);
            }
            self.menu_sessions = list.iter().take(100).map(|s| s.id.clone()).collect();
        }
        if limits {
            menu.addItem(&sep());
        }
        menu.addItem(&self.item("Preferences…", MenuAction::Preferences, ",", false));
        menu.addItem(&self.item("Quit WinterIsComing", MenuAction::Quit, "q", false));
    }

    pub fn menu_action(&mut self, action: MenuAction) {
        let mut s = self.settings.clone();
        match action {
            MenuAction::TogglePause => {
                self.set_paused(!self.paused);
                return;
            }
            MenuAction::Theme(i) => s = Theme::ALL[i.min(Theme::ALL.len() - 1)].apply(&s),
            MenuAction::Weather(i) => s.weather = SnowPreset::ALL[i.min(SnowPreset::ALL.len() - 1)],
            MenuAction::Companion(i) => s.companion = CursorPreset::ALL[i.min(CursorPreset::ALL.len() - 1)],
            MenuAction::Trail(i) => s.trail = TrailStyle::ALL[i.min(TrailStyle::ALL.len() - 1)],
            MenuAction::Lights(i) => s.lights = LightMode::ALL[i.min(LightMode::ALL.len() - 1)],
            MenuAction::ToggleBells => s.bells = !s.bells,
            MenuAction::ToggleMute => s.muted = !s.muted,
            MenuAction::FlySanta => {
                self.fly_santa_now();
                return;
            }
            MenuAction::ShowEvent => {
                self.show_event_now();
                return;
            }
            MenuAction::TogglePlay => {
                let on = !self.model.play_mode();
                self.model.set_play_mode(on);
                return;
            }
            MenuAction::ClearSnow => {
                self.model.clear_all();
                return;
            }
            MenuAction::Preferences => {
                if self.prefs.is_none() {
                    self.prefs = Some(Preferences::new(self.mtm, &self.delegate));
                }
                self.refresh_preferences();
                return;
            }
            MenuAction::Quit => {
                NSApplication::sharedApplication(self.mtm).terminate(None);
                return;
            }
            MenuAction::ClaudeSession(i) => {
                if let Some(id) = self.menu_sessions.get(i) {
                    self.claude.jump(id);
                }
                return;
            }
            MenuAction::TogglePetHover => {
                self.toggle_pet_hover();
                return;
            }
            MenuAction::None => return,
        }
        self.set_settings(s);
    }

    pub fn fly_santa_now(&mut self) {
        self.model.start_flyover();
    }

    /// Cycles through the atmospheric events, for seeing how each looks
    pub fn show_event_now(&mut self) {
        let e = AtmosEvent::ALL[self.event_cursor % AtmosEvent::ALL.len()];
        self.model.trigger(e);
        self.event_cursor += 1;
    }

    // MARK: Preferences

    pub fn preferences_window(&self) -> Option<Retained<NSWindow>> {
        self.prefs.as_ref().map(|p| p.window.clone())
    }

    pub fn refresh_preferences(&mut self) {
        if let Some(p) = &self.prefs {
            p.refresh(&self.settings, self.launch_at_login(), DockTracker::has_access(), self.claude.connected(), &self.claude.status_line());
        }
    }

    /// A Preferences control changed. Returns an alert to show when something failed.
    pub fn pref_changed(&mut self, tag: isize, sender: &AnyObject) -> Option<Retained<NSAlert>> {
        let Some(p) = &self.prefs else { return None };
        match p.read(tag, sender, &self.settings) {
            super::prefs::Change::Settings(s) => self.set_settings(s),
            super::prefs::Change::LaunchAtLogin(on) => {
                if let Err(msg) = self.set_launch_at_login(on) {
                    let alert = NSAlert::new(self.mtm);
                    alert.setMessageText(&NSString::from_str("Could not change Launch at Login"));
                    alert.setInformativeText(&NSString::from_str(&format!(
                        "{msg}\n\nMove WinterIsComing.app to the Applications folder and try again, or check System Settings → General → Login Items."
                    )));
                    return Some(alert);
                }
                self.refresh_preferences();
            }
            super::prefs::Change::DockAccess => DockTracker::request_access(),
            super::prefs::Change::ClaudeConnect => {
                let r = if self.claude.connected() { self.claude.disconnect() } else { self.claude.connect() };
                self.refresh_preferences();
                self.update_status_title();
                if let Err(msg) = r {
                    let alert = NSAlert::new(self.mtm);
                    alert.setMessageText(&NSString::from_str("Could not change the Claude Code connection"));
                    alert.setInformativeText(&NSString::from_str(&format!(
                        "{msg}\n\nNothing in ~/.claude/settings.json was changed. Fix the file, or add the hooks by hand, then try again."
                    )));
                    return Some(alert);
                }
            }
            super::prefs::Change::FlySanta => self.fly_santa_now(),
            super::prefs::Change::ShowEvent => self.show_event_now(),
            super::prefs::Change::None => {}
        }
        None
    }

    // MARK: Claude Code status

    /// Handle the server's waiting messages (runs on the main queue after each message)
    pub fn claude_drain(&mut self) {
        let s = self.settings.clone();
        if self.claude.drain(&s) {
            self.update_status_title();
            if let Some(p) = &self.prefs {
                if p.window.isVisible() {
                    self.refresh_preferences();
                }
            }
        }
    }

    pub fn claude_card(&mut self, tag: isize) {
        self.claude.card_action(tag);
        self.update_status_title();
    }

    pub fn claude_reply(&mut self, tag: isize, text: &str) {
        self.claude.reply(tag as u64, text);
        self.update_status_title();
    }

    /// The pet's frame timer fired
    pub fn claude_corner_tick(&mut self) {
        self.claude.corner_tick();
    }

    /// The pointer entered or left the pet
    pub fn claude_corner_hover(&mut self, inside: bool) {
        self.claude.corner_hover(inside);
    }

    /// The pointer entered or left the limits gauge
    pub fn claude_gauge_hover(&mut self, inside: bool) {
        self.claude.gauge_hover(inside);
    }

    /// A click on the pet: folds or unfolds the tray
    pub fn claude_pet_clicked(&mut self) {
        self.settings.claude_tray_folded = !self.settings.claude_tray_folded;
        self.save();
        let s = self.settings.clone();
        self.claude.apply_settings(&s);
        self.claude.corner.wake();
        self.refresh_preferences();
    }

    /// A click on the limits gauge: opens or closes the numbers card beside it
    pub fn claude_limits_clicked(&mut self) {
        self.settings.claude_limits_open = !self.settings.claude_limits_open;
        self.save();
        let s = self.settings.clone();
        self.claude.apply_settings(&s);
        self.claude.corner.wake();
    }

    /// The pointer entered or left a tray row; `row_no` is the number in the row's tags
    pub fn claude_row_hover(&mut self, row_no: u64, inside: bool) {
        self.claude.row_hover(row_no, inside);
    }

    pub fn claude_hot_key(&mut self, key: u32) {
        if key == super::hotkeys::TOGGLE_HOVER {
            self.toggle_pet_hover();
            return;
        }
        self.claude.hot_key(key);
        self.update_status_title();
    }

    /// Switch between the pet's two modes (the hot key, or the menu item): the pointer on the pet
    /// or gauge turns them solid, or only news does.
    fn toggle_pet_hover(&mut self) {
        let mut s = self.settings.clone();
        s.claude_pet_hover = !s.claude_pet_hover;
        let on = s.claude_pet_hover;
        self.set_settings(s);
        // Switched on: solid for a moment in answer. Switched off: it goes to rest at once.
        if on {
            self.claude.corner.wake();
        }
    }

    /// The number of sessions that wait for the user, beside the menu-bar icon
    fn update_status_title(&mut self) {
        let n = self.claude.attention();
        if n == self.shown_attention {
            return;
        }
        self.shown_attention = n;
        let Some(item) = &self.status_item else { return };
        let Some(button) = item.button(self.mtm) else { return };
        let title = if n == 0 { String::new() } else { format!(" {n}") };
        button.setTitle(&NSString::from_str(&title));
        button.setImagePosition(if n == 0 { NSCellImagePosition::ImageOnly } else { NSCellImagePosition::ImageLeft });
    }

    // MARK: Launch at login

    /// Only an app bundle can be registered; running from the build folder it is unavailable
    pub fn can_launch_at_login() -> bool {
        let url = objc2_foundation::NSBundle::mainBundle().bundleURL();
        url.pathExtension().map(|e| e.to_string() == "app").unwrap_or(false)
    }

    fn launch_at_login(&self) -> bool {
        Self::can_launch_at_login() && unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled
    }

    fn set_launch_at_login(&mut self, on: bool) -> Result<(), String> {
        let service = unsafe { SMAppService::mainAppService() };
        let r = unsafe { if on { service.registerAndReturnError() } else { service.unregisterAndReturnError() } };
        r.map_err(|e| e.localizedDescription().to_string())
    }
}

/// Backing scale for the overlays' Metal drawables. Snow is soft and small, so it is drawn at one pixel
/// per point and the window server scales it up: a quarter of the memory of a Retina-sized drawable.
/// `WINTER_RETINA=1` draws at the display's full scale instead.
pub fn render_scale(backing: f64) -> f64 {
    if std::env::var_os("WINTER_RETINA").is_some() { backing } else { 1.0 }
}

/// True while the login session's screen is locked
fn screen_locked() -> bool {
    use objc2_core_foundation::{CFBoolean, CFString, CFType};
    let Some(dict) = objc2_core_graphics::CGSessionCopyCurrentDictionary() else { return false };
    let key = CFString::from_static_str("CGSSessionScreenIsLocked");
    let v = unsafe { dict.value((&*key as *const CFString).cast()) };
    if v.is_null() {
        return false;
    }
    let v: &CFType = unsafe { &*v.cast() };
    v.downcast_ref::<CFBoolean>().is_some_and(|b| b.as_bool())
}

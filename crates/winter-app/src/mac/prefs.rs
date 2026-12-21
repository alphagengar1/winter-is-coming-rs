//! The Preferences window (`Preferences.swift`): plain AppKit controls in tabs, each bound to one field
//! of `AppSettings`. Every change applies immediately and is saved; there is no OK button.
//!
//! Each control's tag is its index in a table of getters and setters, and all of them send
//! `prefChanged:` to the app delegate.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::NSAppearanceCustomization;
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSBackingStoreType, NSBitmapImageFileType, NSButton, NSColor,
    NSControlStateValueOff, NSControlStateValueOn, NSFont, NSGridCell, NSGridRowAlignment, NSGridCellPlacement,
    NSGridView, NSLayoutConstraintOrientation, NSPopUpButton, NSSlider, NSStackView, NSTabView, NSTabViewItem,
    NSTextAlignment, NSTextField, NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSDictionary, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};
use winter_core::{AppSettings, CursorPreset, LightMode, Season, SeasonTuning, SnowPreset, Theme, TrailStyle};

use super::app::{season_menu_name, App};
use super::calendar;
use super::delegate::Delegate;

type GetF = fn(&AppSettings) -> f64;
type SetF = fn(&mut AppSettings, f64);
type GetB = fn(&AppSettings) -> bool;
type SetB = fn(&mut AppSettings, bool);
type GetI = fn(&AppSettings) -> Option<usize>;
type SetI = fn(&mut AppSettings, usize);
type TuneGetF = fn(&SeasonTuning) -> f64;
type TuneSetF = fn(&mut SeasonTuning, f64);
type TuneGetB = fn(&SeasonTuning) -> bool;
type TuneSetB = fn(&mut SeasonTuning, bool);

enum Kind {
    Slider(Retained<NSSlider>, GetF, SetF),
    Toggle(Retained<NSButton>, GetB, SetB),
    Popup(Retained<NSPopUpButton>, GetI, SetI),
    /// A slider for one number of the tuning of the season showing
    Tune(Retained<NSSlider>, TuneGetF, TuneSetF),
    /// A switch of the tuning of the season showing; `true` marks the one that needs a season
    /// that can pile
    TuneToggle(Retained<NSButton>, TuneGetB, TuneSetB, bool),
    /// The line that says which season is showing
    SeasonNote(Retained<NSTextField>),
    /// The line under the season's controls
    SeasonHelp(Retained<NSTextField>),
    Theme,
    Reset,
    LaunchAtLogin(Retained<NSButton>),
    DockButton(Retained<NSButton>),
    DockStatus(Retained<NSTextField>),
    FlySanta,
    ShowEvent,
    ClaudeConnect(Retained<NSButton>),
    ClaudeStatus(Retained<NSTextField>),
}

/// What a control change asks the app to do
pub enum Change {
    Settings(AppSettings),
    LaunchAtLogin(bool),
    DockAccess,
    /// Connect to Claude Code, or disconnect when connected
    ClaudeConnect,
    FlySanta,
    ShowEvent,
    None,
}

pub struct Preferences {
    pub window: Retained<NSWindow>,
    controls: Vec<Kind>,
}

macro_rules! num {
    ($f:ident) => {
        (|s: &AppSettings| s.$f as f64, |s: &mut AppSettings, v: f64| s.$f = v as _)
    };
}
macro_rules! flag {
    ($f:ident) => {
        (|s: &AppSettings| s.$f, |s: &mut AppSettings, v: bool| s.$f = v)
    };
}
/// A popup over a fixed list of values for one field
macro_rules! choice {
    ($f:ident, $list:expr) => {
        (
            |s: &AppSettings| $list.iter().position(|v| *v == s.$f),
            |s: &mut AppSettings, i: usize| {
                if let Some(v) = $list.get(i) {
                    s.$f = *v
                }
            },
        )
    };
}

/// One number of a season's tuning
macro_rules! tune {
    ($f:ident) => {
        (|t: &SeasonTuning| t.$f, |t: &mut SeasonTuning, v: f64| t.$f = v)
    };
}
/// One switch of a season's tuning
macro_rules! tune_flag {
    ($f:ident) => {
        (|t: &SeasonTuning| t.$f, |t: &mut SeasonTuning, v: bool| t.$f = v)
    };
}

const MONTHS: [&str; 13] = [
    "None",
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Whether a season has a tuning of its own: every season but Winter (which has its own tabs) and
/// no season
fn tunable(season: Season) -> bool {
    !matches!(season, Season::None | Season::Winter)
}

/// The line on the Season tab that says which season is showing
pub fn season_note(s: &AppSettings) -> String {
    match (s.season, s.season_follows_calendar) {
        (Season::None, true) => "Showing now: no season, although the calendar is followed.".to_string(),
        (Season::None, false) => "Showing now: no season. Nothing falls; Clawd, his tray and the status lights keep working.".to_string(),
        (season, true) => format!("Showing now: {}, picked by the calendar.", season.display_name()),
        (season, false) => format!("Showing now: {}, picked by hand.", season.display_name()),
    }
}

/// The line under the season's own controls
pub fn season_help(season: Season) -> String {
    match season {
        Season::Winter => "Winter's own settings are on the Snow, Cursor and Decorations tabs.".to_string(),
        Season::None => "With no season nothing falls, so there is nothing to adjust here.".to_string(),
        s => format!("These settings belong to {}. Every season keeps its own.", s.display_name()),
    }
}

/// The birthday month popup changed to entry `i` ("None", then January to December). A birthday
/// needs both halves: "None" clears the day too, and a month picked with no day takes the 1st.
/// While the calendar is followed the season is looked at again, in case today is the day.
pub fn set_birthday_month(s: &mut AppSettings, i: usize, today: Option<calendar::Today>) {
    s.birthday_month = i.min(12) as i64;
    if i == 0 {
        s.birthday_day = 0;
    } else if s.birthday_day == 0 {
        s.birthday_day = 1;
    }
    calendar::follow(s, s.season_follows_calendar, today);
}

/// The birthday day popup changed to entry `i` ("None", then 1 to 31). "None" clears the month
/// too, and a day picked with no month takes January.
pub fn set_birthday_day(s: &mut AppSettings, i: usize, today: Option<calendar::Today>) {
    s.birthday_day = i.min(31) as i64;
    if i == 0 {
        s.birthday_month = 0;
    } else if s.birthday_month == 0 {
        s.birthday_month = 1;
    }
    calendar::follow(s, s.season_follows_calendar, today);
}

const CURSOR_CHOICES: [f64; 4] = [0.0, 0.5, 1.0, 2.0];
const CURSOR_LABELS: [&str; 4] = ["Off", "Subtle", "Normal", "Strong"];
const DENSITY_CHOICES: [f64; 3] = [38.0, 26.0, 18.0];
const DENSITY_LABELS: [&str; 3] = ["Sparse", "Normal", "Dense"];
const FROST_CHOICES: [f64; 3] = [0.0, 0.6, 1.0];
const FROST_LABELS: [&str; 3] = ["Off", "Light", "Heavy"];
const FLYOVER_CHOICES: [f64; 4] = [0.0, 3600.0, 1200.0, 300.0];
const FLYOVER_LABELS: [&str; 4] = ["Off", "Rare (about hourly)", "Sometimes (about every 20 min)", "Often (about every 5 min)"];
const FPS_CHOICES: [i64; 2] = [30, 60];
const FPS_LABELS: [&str; 2] = ["30 fps", "60 fps"];

fn s(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

struct Builder<'a> {
    mtm: MainThreadMarker,
    target: &'a Delegate,
    controls: Vec<Kind>,
}

impl Builder<'_> {
    fn tag(&self) -> isize {
        self.controls.len() as isize
    }

    fn wire(&self, control: &AnyObject) {
        let tag = self.tag();
        let target: &AnyObject = self.target.as_ref();
        unsafe {
            let _: () = msg_send![control, setTag: tag];
            let _: () = msg_send![control, setTarget: target];
            let _: () = msg_send![control, setAction: sel!(prefChanged:)];
        }
    }

    fn label(&self, text: &str) -> Retained<NSView> {
        let l = NSTextField::labelWithString(&s(text), self.mtm);
        l.setAlignment(NSTextAlignment::Right);
        l.into_super().into_super()
    }

    fn small(&self, text: &str) -> Retained<NSTextField> {
        let l = NSTextField::labelWithString(&s(text), self.mtm);
        l.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
        l.setTextColor(Some(&NSColor::secondaryLabelColor()));
        l
    }

    fn empty(&self) -> Retained<NSView> {
        NSGridCell::emptyContentView(self.mtm)
    }

    fn slider(&mut self, title: &str, (get, set): (GetF, SetF), lo: f64, hi: f64, low: &str, high: &str) -> Vec<Retained<NSView>> {
        let sl = unsafe { NSSlider::sliderWithValue_minValue_maxValue_target_action(lo, lo, hi, None, None, self.mtm) };
        self.wire(&sl);
        sl.widthAnchor().constraintEqualToConstant(200.0).setActive(true);
        let views: Vec<Retained<NSView>> = vec![
            self.small(low).into_super().into_super(),
            sl.clone().into_super().into_super(),
            self.small(high).into_super().into_super(),
        ];
        let row = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&views), self.mtm);
        row.setSpacing(6.0);
        self.controls.push(Kind::Slider(sl, get, set));
        vec![self.label(title), row.into_super()]
    }

    fn toggle(&mut self, title: &str, (get, set): (GetB, SetB)) -> Vec<Retained<NSView>> {
        let b = unsafe { NSButton::checkboxWithTitle_target_action(&s(title), None, None, self.mtm) };
        self.wire(&b);
        self.controls.push(Kind::Toggle(b.clone(), get, set));
        vec![self.empty(), b.into_super().into_super()]
    }

    fn popup(&mut self, title: &str, labels: &[&str], (get, set): (GetI, SetI)) -> Vec<Retained<NSView>> {
        let p = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(self.mtm), NSRect::ZERO, false);
        for l in labels {
            p.addItemWithTitle(&s(l));
        }
        self.wire(&p);
        self.controls.push(Kind::Popup(p.clone(), get, set));
        vec![self.label(title), p.into_super().into_super().into_super()]
    }

    /// A popup without a label of its own, so two can share a row
    fn bare_popup(&mut self, labels: &[&str], (get, set): (GetI, SetI)) -> Retained<NSView> {
        let p = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(self.mtm), NSRect::ZERO, false);
        for l in labels {
            p.addItemWithTitle(&s(l));
        }
        self.wire(&p);
        self.controls.push(Kind::Popup(p.clone(), get, set));
        p.into_super().into_super().into_super()
    }

    /// A slider for one number of the tuning of the season showing
    fn tune(&mut self, title: &str, (get, set): (TuneGetF, TuneSetF), lo: f64, hi: f64, low: &str, high: &str) -> Vec<Retained<NSView>> {
        let sl = unsafe { NSSlider::sliderWithValue_minValue_maxValue_target_action(lo, lo, hi, None, None, self.mtm) };
        self.wire(&sl);
        sl.widthAnchor().constraintEqualToConstant(200.0).setActive(true);
        let views: Vec<Retained<NSView>> = vec![
            self.small(low).into_super().into_super(),
            sl.clone().into_super().into_super(),
            self.small(high).into_super().into_super(),
        ];
        let row = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&views), self.mtm);
        row.setSpacing(6.0);
        self.controls.push(Kind::Tune(sl, get, set));
        vec![self.label(title), row.into_super()]
    }

    /// A switch of the tuning of the season showing; `piling` marks the one that only a season
    /// that can pile may use
    fn tune_toggle(&mut self, title: &str, (get, set): (TuneGetB, TuneSetB), piling: bool) -> Vec<Retained<NSView>> {
        let b = unsafe { NSButton::checkboxWithTitle_target_action(&s(title), None, None, self.mtm) };
        self.wire(&b);
        self.controls.push(Kind::TuneToggle(b.clone(), get, set, piling));
        vec![self.empty(), b.into_super().into_super()]
    }

    /// A small note whose text follows the settings; `kind` says which text it shows
    fn live_note(&mut self, kind: fn(Retained<NSTextField>) -> Kind) -> Vec<Retained<NSView>> {
        let l = NSTextField::wrappingLabelWithString(&s(""), self.mtm);
        l.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
        l.setTextColor(Some(&NSColor::secondaryLabelColor()));
        l.setPreferredMaxLayoutWidth(330.0);
        self.controls.push(kind(l.clone()));
        vec![self.empty(), l.into_super().into_super()]
    }

    fn button(&mut self, title: &str, kind: Kind) -> Retained<NSButton> {
        let b = unsafe { NSButton::buttonWithTitle_target_action(&s(title), None, None, self.mtm) };
        self.wire(&b);
        self.controls.push(kind);
        b
    }

    fn note(&self, text: &str) -> Vec<Retained<NSView>> {
        let l = NSTextField::wrappingLabelWithString(&s(text), self.mtm);
        l.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
        l.setTextColor(Some(&NSColor::secondaryLabelColor()));
        l.setPreferredMaxLayoutWidth(330.0);
        vec![self.empty(), l.into_super().into_super()]
    }

    fn tab(&self, title: &str, rows: Vec<Vec<Retained<NSView>>>) -> Retained<NSTabViewItem> {
        let rows: Vec<Retained<NSArray<NSView>>> = rows.into_iter().map(|r| NSArray::from_retained_slice(&r)).collect();
        let grid = NSGridView::gridViewWithViews(&NSArray::from_retained_slice(&rows), self.mtm);
        grid.setRowSpacing(9.0);
        grid.setColumnSpacing(10.0);
        grid.columnAtIndex(0).setXPlacement(NSGridCellPlacement::Trailing);
        grid.setRowAlignment(NSGridRowAlignment::FirstBaseline);
        grid.setTranslatesAutoresizingMaskIntoConstraints(false);
        let container = NSView::new(self.mtm);
        container.addSubview(&grid);
        grid.topAnchor().constraintEqualToAnchor_constant(&container.topAnchor(), 18.0).setActive(true);
        grid.centerXAnchor().constraintEqualToAnchor(&container.centerXAnchor()).setActive(true);
        grid.bottomAnchor().constraintLessThanOrEqualToAnchor_constant(&container.bottomAnchor(), -18.0).setActive(true);
        let item = unsafe { NSTabViewItem::initWithIdentifier(NSTabViewItem::alloc(), Some(&s(title))) };
        item.setLabel(&s(title));
        item.setView(Some(&container));
        item
    }
}

impl Preferences {
    pub fn new(mtm: MainThreadMarker, delegate: &Delegate) -> Self {
        let mut b = Builder { mtm, target: delegate, controls: Vec::new() };
        let tabs = NSTabView::new(mtm);

        // Season: which one shows, the calendar, the birthday, and the tuning of the season showing
        let seasons: Vec<&str> = Season::ALL.iter().map(|s| season_menu_name(*s)).collect();
        let days: Vec<String> = std::iter::once("None".to_string()).chain((1..=31).map(|d| d.to_string())).collect();
        let days: Vec<&str> = days.iter().map(String::as_str).collect();
        let mut season = vec![
            b.popup(
                "Season:",
                &seasons,
                (
                    |s: &AppSettings| Some(s.season.index()),
                    |s: &mut AppSettings, i: usize| {
                        if let Some(v) = Season::ALL.get(i) {
                            // Picked by hand: the calendar no longer decides
                            calendar::pick(s, *v)
                        }
                    },
                ),
            ),
            b.toggle(
                "Follow the calendar",
                (|s: &AppSettings| s.season_follows_calendar, |s: &mut AppSettings, on: bool| calendar::follow(s, on, calendar::today())),
            ),
            b.note("The date picks the season: spring from March, summer from June, autumn from September, winter from December, and Halloween, Valentine's Day and New Year on their days."),
        ];
        let month = b.bare_popup(
            &MONTHS,
            (
                |s: &AppSettings| Some(s.birthday_month.clamp(0, 12) as usize),
                |s: &mut AppSettings, i: usize| set_birthday_month(s, i, calendar::today()),
            ),
        );
        let day = b.bare_popup(
            &days,
            (
                |s: &AppSettings| Some(s.birthday_day.clamp(0, 31) as usize),
                |s: &mut AppSettings, i: usize| set_birthday_day(s, i, calendar::today()),
            ),
        );
        let birthday = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&[month, day]), mtm);
        birthday.setSpacing(6.0);
        season.push(vec![b.label("Birthday:"), birthday.into_super()]);
        season.push(b.note("On your birthday the calendar gives Confetti."));
        season.push(b.live_note(Kind::SeasonNote));
        season.push(b.tune("Amount:", tune!(amount), 0.3, 2.0, "Sparse", "Heavy"));
        season.push(b.tune("Size:", tune!(size), 0.6, 1.6, "Small", "Large"));
        season.push(b.tune("Speed:", tune!(speed), 0.5, 1.8, "Drifting", "Fast"));
        season.push(b.tune("Wind:", tune!(wind), 0.0, 2.0, "Still", "Blustery"));
        season.push(b.tune_toggle("Piles up", tune_flag!(piles), true));
        season.push(b.tune_toggle("Lights in the season's colours", tune_flag!(lights), false));
        season.push(b.live_note(Kind::SeasonHelp));
        tabs.addTabViewItem(&b.tab("Season", season));

        let weather: Vec<&str> = SnowPreset::ALL.iter().map(|p| p.display_name()).collect();
        let snow = vec![
            b.popup("Weather:", &weather, choice!(weather, SnowPreset::ALL)),
            b.slider("Density:", num!(density), 0.3, 2.0, "Sparse", "Heavy"),
            b.slider("Flake size:", num!(flake_size), 0.6, 1.6, "Fine", "Large"),
            b.slider("Falling speed:", num!(fall_speed), 0.5, 1.8, "Drifting", "Fast"),
            b.slider("Wind:", num!(wind), 0.0, 2.0, "Still", "Blustery"),
            b.toggle("Snow piles up on windows, the Dock and the ground", flag!(accumulation)),
            b.slider("Accumulation speed:", num!(accumulation_speed), 0.25, 3.0, "Slow", "Fast"),
            b.slider("Maximum height:", num!(max_height), 0.25, 1.0, "Thin", "Deep"),
            b.toggle("Gradual melting", flag!(melting)),
            b.toggle("Some snow falls in front of windows", flag!(snow_in_front)),
            b.toggle("Snow piles up on windows", flag!(window_snow)),
            b.popup("Cursor stirs snow:", &CURSOR_LABELS, choice!(cursor_stir, CURSOR_CHOICES)),
        ];
        tabs.addTabViewItem(&b.tab("Snow", snow));

        let companions: Vec<&str> = CursorPreset::ALL.iter().map(|p| p.display_name()).collect();
        let trails: Vec<&str> = TrailStyle::ALL.iter().map(|t| t.display_name()).collect();
        let cursor = vec![
            b.popup("Companion:", &companions, choice!(companion, CursorPreset::ALL)),
            b.slider("Companion size:", num!(companion_size), 0.6, 1.6, "Small", "Large"),
            b.slider("Animation:", num!(animation), 0.0, 1.5, "Calm", "Lively"),
            b.popup("Trail:", &trails, choice!(trail, TrailStyle::ALL)),
            b.slider("Trail intensity:", num!(trail_intensity), 0.25, 2.0, "Faint", "Rich"),
            b.note("The real pointer is never replaced: the companion follows beside it and fades while you type."),
        ];
        tabs.addTabViewItem(&b.tab("Cursor", cursor));

        let audio = vec![
            b.toggle("Sleigh bells when the cursor moves and Santa flies over", flag!(bells)),
            b.slider("Bell volume:", num!(bell_volume), 0.0, 1.0, "Quiet", "Louder"),
            b.toggle("Wind ambience", flag!(wind_ambience)),
            b.slider("Ambient volume:", num!(ambient_volume), 0.0, 1.0, "Quiet", "Louder"),
            b.toggle("Mute all sound", flag!(muted)),
            b.note("All sound is synthesized in the app, plays at a low ceiling and stops a few seconds after it goes quiet."),
        ];
        tabs.addTabViewItem(&b.tab("Audio", audio));

        let lights: Vec<&str> = LightMode::ALL.iter().map(|m| m.display_name()).collect();
        let mut deco = vec![
            b.popup("Christmas lights:", &lights, choice!(lights, LightMode::ALL)),
            b.slider("Light brightness:", num!(light_brightness), 0.4, 1.5, "Dim", "Bright"),
            b.popup("Light density:", &DENSITY_LABELS, choice!(light_spacing, DENSITY_CHOICES)),
            b.popup("Window frost:", &FROST_LABELS, choice!(frost, FROST_CHOICES)),
            b.popup("Santa flyovers:", &FLYOVER_LABELS, choice!(flyover_gap, FLYOVER_CHOICES)),
            b.toggle("Atmospheric events (shooting stars, gusts, …)", flag!(events)),
            b.toggle("Animated characters (a penguin on the snow)", flag!(characters)),
        ];
        let fly = b.button("Fly Santa Now", Kind::FlySanta);
        let event = b.button("Show an Event", Kind::ShowEvent);
        let buttons: Vec<Retained<NSView>> = vec![fly.into_super().into_super(), event.into_super().into_super()];
        let row = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&buttons), mtm);
        deco.push(vec![b.empty(), row.into_super()]);
        tabs.addTabViewItem(&b.tab("Decorations", deco));

        let perf = vec![
            b.popup("Frame rate:", &FPS_LABELS, choice!(frame_rate, FPS_CHOICES)),
            b.slider("Particle budget:", num!(particle_budget), 0.25, 1.0, "Light", "Full"),
            b.toggle("Battery saver: 30 fps and thinner snow on battery", flag!(battery_saver)),
            b.toggle("Pause on battery power", flag!(pause_on_battery)),
            b.toggle("Pause in Low Power Mode", flag!(pause_on_low_power)),
            b.toggle("Follow the system's Reduce Motion setting", flag!(respect_reduce_motion)),
            b.note("Snow also pauses while displays sleep or the screen is locked, and thins out by itself if frames get expensive."),
        ];
        tabs.addTabViewItem(&b.tab("Performance", perf));

        // Claude Code
        let claude_status = NSTextField::wrappingLabelWithString(&s(""), mtm);
        claude_status.setPreferredMaxLayoutWidth(330.0);
        b.controls.push(Kind::ClaudeStatus(claude_status.clone()));
        let claude_button = b.button("Connect Claude Code", Kind::FlySanta);
        let last = b.controls.len() - 1;
        b.controls[last] = Kind::ClaudeConnect(claude_button.clone());
        let claude = vec![
            vec![b.empty(), claude_status.into_super().into_super()],
            vec![b.empty(), claude_button.into_super().into_super()],
            b.note("Connect adds WinterIsComing's hooks to ~/.claude/settings.json (a backup is kept next to it). Disconnect takes them out again. Other hooks stay as they are."),
            b.toggle("Show the tray of sessions above the pet", flag!(claude_cards)),
            b.toggle("Play a sound when Claude needs you or is done", flag!(claude_sounds)),
            b.toggle("Control-Shift-Y allows and Control-Shift-N denies the newest request", flag!(claude_hotkeys)),
            b.toggle("Show the Claude pet (Clawd) in the season's hat", flag!(claude_snowman)),
            b.slider("Pet size:", num!(claude_pet_size), 64.0, 160.0, "Small", "Large"),
        ];
        let mut claude = claude;
        let pets = super::petart::list();
        if pets.len() > 1 {
            let names: Vec<&str> = pets.iter().map(|p| p.name.as_str()).collect();
            claude.push(b.popup(
                "Pet:",
                &names,
                (
                    |s: &AppSettings| super::petart::list().iter().position(|p| p.id == s.claude_pet),
                    |s: &mut AppSettings, i: usize| {
                        if let Some(p) = super::petart::list().get(i) {
                            s.claude_pet = p.id.clone()
                        }
                    },
                ),
            ));
        }
        claude.push(b.note("The lights under the menu bar glow amber while a session waits for you and blink when one is done, also when Christmas lights are off. Click the pet to fold the tray."));
        tabs.addTabViewItem(&b.tab("Claude", claude));

        // General
        let login = unsafe { NSButton::checkboxWithTitle_target_action(&s("Launch at login"), None, None, mtm) };
        b.wire(&login);
        b.controls.push(Kind::LaunchAtLogin(login.clone()));
        login.setEnabled(App::can_launch_at_login());
        let dock_status = NSTextField::labelWithString(&s(""), mtm);
        b.controls.push(Kind::DockStatus(dock_status.clone()));
        let dock_button = b.button("Allow Dock Snow…", Kind::FlySanta);
        let last = b.controls.len() - 1;
        b.controls[last] = Kind::DockButton(dock_button.clone());
        let version = objc2_foundation::NSBundle::mainBundle()
            .objectForInfoDictionaryKey(&s("CFBundleShortVersionString"))
            .and_then(|o| o.downcast::<NSString>().ok())
            .map(|v| v.to_string())
            .unwrap_or_else(|| "development build".to_string());
        let general = vec![
            vec![b.empty(), login.into_super().into_super()],
            b.note(if App::can_launch_at_login() {
                "Starts quietly in the menu bar when you log in."
            } else {
                "Available when running WinterIsComing.app (build it with Scripts/bundle.sh)."
            }),
            vec![b.empty(), dock_status.into_super().into_super()],
            vec![b.empty(), dock_button.into_super().into_super()],
            b.note("Accessibility access is used only to read where the Dock is. Everything else works without it. After granting it, quit and reopen the app."),
            b.note(&format!("WinterIsComing {version}. Based on WINTER_IS_COMING by Shi Yike.")),
        ];
        tabs.addTabViewItem(&b.tab("General", general));

        // Themes and reset sit above the tabs
        let themes = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, true);
        themes.addItemWithTitle(&s("Apply a Theme"));
        for t in Theme::ALL {
            themes.addItemWithTitle(&s(t.display_name()));
        }
        b.wire(&themes);
        b.controls.push(Kind::Theme);
        let reset = b.button("Restore Defaults", Kind::Reset);
        let top_views: Vec<Retained<NSView>> =
            vec![themes.into_super().into_super().into_super(), reset.into_super().into_super()];
        let top = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&top_views), mtm);
        top.setSpacing(10.0);

        let root_views: Vec<Retained<NSView>> = vec![top.into_super(), tabs.clone().into_super()];
        let root = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&root_views), mtm);
        root.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        root.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        root.setEdgeInsets(NSEdgeInsets { top: 14.0, left: 16.0, bottom: 16.0, right: 16.0 });
        root.setSpacing(10.0);
        tabs.widthAnchor().constraintEqualToConstant(560.0).setActive(true);
        tabs.heightAnchor().constraintEqualToConstant(470.0).setActive(true);
        let _ = NSLayoutConstraintOrientation::Horizontal;

        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(592.0, 540.0)),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&s("WinterIsComing Preferences"));
        window.setContentView(Some(&root));
        window.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(delegate)));
        window.center();
        Preferences { window, controls: b.controls }
    }

    /// Re-read every control from the settings (after a theme, a menu change or "Restore Defaults")
    pub fn refresh(&self, s: &AppSettings, launch_at_login: bool, dock_access: bool, claude_connected: bool, claude_status: &str) {
        for k in &self.controls {
            match k {
                Kind::Slider(c, get, _) => c.setDoubleValue(get(s)),
                Kind::Toggle(c, get, _) => c.setState(if get(s) { NSControlStateValueOn } else { NSControlStateValueOff }),
                Kind::Popup(c, get, _) => c.selectItemAtIndex(get(s).map(|i| i as isize).unwrap_or(-1)),
                // The season's own controls show the tuning of the season showing. Winter and no
                // season have none: there they are greyed out and change nothing.
                Kind::Tune(c, get, _) => {
                    c.setEnabled(tunable(s.season));
                    c.setDoubleValue(get(&s.season_tuning.get(s.season)));
                }
                Kind::TuneToggle(c, get, _, piling) => {
                    c.setState(if get(&s.season_tuning.get(s.season)) { NSControlStateValueOn } else { NSControlStateValueOff });
                    let can = tunable(s.season) && (!piling || winter_seasons::spec(s.season).pile_height > 0.0);
                    c.setEnabled(can);
                }
                Kind::SeasonNote(l) => l.setStringValue(&NSString::from_str(&season_note(s))),
                Kind::SeasonHelp(l) => l.setStringValue(&NSString::from_str(&season_help(s.season))),
                Kind::LaunchAtLogin(c) => {
                    c.setState(if launch_at_login { NSControlStateValueOn } else { NSControlStateValueOff })
                }
                Kind::DockStatus(l) => l.setStringValue(&NSString::from_str(if dock_access {
                    "Snow on the Dock: on"
                } else {
                    "Snow on the Dock: needs Accessibility access"
                })),
                Kind::DockButton(b) => b.setHidden(dock_access),
                Kind::ClaudeConnect(b) => b.setTitle(&NSString::from_str(if claude_connected {
                    "Disconnect Claude Code"
                } else {
                    "Connect Claude Code"
                })),
                Kind::ClaudeStatus(l) => l.setStringValue(&NSString::from_str(claude_status)),
                _ => {}
            }
        }
    }

    /// The control with this tag changed: what should happen?
    pub fn read(&self, tag: isize, sender: &AnyObject, current: &AppSettings) -> Change {
        let Some(k) = usize::try_from(tag).ok().and_then(|i| self.controls.get(i)) else { return Change::None };
        let mut s = current.clone();
        match k {
            Kind::Slider(c, _, set) => set(&mut s, c.doubleValue()),
            Kind::Toggle(c, _, set) => set(&mut s, c.state() == NSControlStateValueOn),
            Kind::Popup(c, _, set) => {
                let i = c.indexOfSelectedItem();
                if i < 0 {
                    return Change::None;
                }
                set(&mut s, i as usize);
            }
            Kind::Tune(c, _, set) => match s.season_tuning.get_mut(s.season) {
                Some(t) => set(t, c.doubleValue()),
                None => return Change::None,
            },
            Kind::TuneToggle(c, _, set, _) => match s.season_tuning.get_mut(s.season) {
                Some(t) => set(t, c.state() == NSControlStateValueOn),
                None => return Change::None,
            },
            Kind::Theme => {
                let i: isize = unsafe { msg_send![sender, indexOfSelectedItem] };
                if i < 1 {
                    return Change::None;
                }
                s = Theme::ALL[(i as usize - 1).min(Theme::ALL.len() - 1)].apply(&s);
            }
            Kind::Reset => s = AppSettings::default(),
            Kind::LaunchAtLogin(c) => return Change::LaunchAtLogin(c.state() == NSControlStateValueOn),
            Kind::DockButton(_) => return Change::DockAccess,
            Kind::FlySanta => return Change::FlySanta,
            Kind::ShowEvent => return Change::ShowEvent,
            Kind::DockStatus(_) | Kind::ClaudeStatus(_) | Kind::SeasonNote(_) | Kind::SeasonHelp(_) => return Change::None,
            Kind::ClaudeConnect(_) => return Change::ClaudeConnect,
        }
        Change::Settings(s)
    }
}

/// Renders every tab to `<prefix>-<tab>.png` without showing anything on screen (layout checks),
/// with the default settings. One more picture, `<prefix>-Season-other.png`, shows the Season tab
/// as it looks in a season other than winter (Autumn, picked by the calendar, with a birthday and
/// its own tuning), where the season's controls are live.
pub fn snapshot_tabs(mtm: MainThreadMarker, prefix: &str) -> i32 {
    let delegate = Delegate::new(mtm, Default::default());
    let p = Preferences::new(mtm, &delegate);
    p.refresh(&AppSettings::default(), false, false, false, "Not connected.");
    let Some(root) = p.window.contentView() else { return 1 };
    unsafe { p.window.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameAqua).as_deref()) };
    let subviews = root.subviews();
    let Some(tabs) = subviews.iter().find_map(|v| v.downcast::<NSTabView>().ok()) else { return 1 };
    let mut ok = 0;
    let mut shoot = |path: String| {
        root.layoutSubtreeIfNeeded();
        let Some(rep) = root.bitmapImageRepForCachingDisplayInRect(root.bounds()) else { return };
        root.cacheDisplayInRect_toBitmapImageRep(root.bounds(), &rep);
        let props = NSDictionary::new();
        let Some(data) = (unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }) else {
            return;
        };
        if std::fs::write(&path, data.to_vec()).is_ok() {
            println!("wrote {path}");
            ok += 1;
        }
    };
    // The very first drawing of the window comes out unfinished (no tab titles, greyed sliders
    // caught half way to their place), so one drawing is thrown away and the window is given a
    // moment to settle before the pictures are taken
    root.layoutSubtreeIfNeeded();
    if let Some(rep) = root.bitmapImageRepForCachingDisplayInRect(root.bounds()) {
        root.cacheDisplayInRect_toBitmapImageRep(root.bounds(), &rep);
    }
    objc2_foundation::NSRunLoop::currentRunLoop().runUntilDate(&objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.4));
    for item in tabs.tabViewItems().iter() {
        tabs.selectTabViewItem(Some(&item));
        shoot(format!("{prefix}-{}.png", item.label()));
    }
    // The Season tab again, in another season
    let mut other = AppSettings { season: Season::Autumn, season_follows_calendar: true, birthday_month: 7, birthday_day: 4, ..AppSettings::default() };
    other.season_tuning.autumn = SeasonTuning { amount: 1.6, size: 0.8, speed: 1.3, wind: 0.4, piles: true, lights: true };
    p.refresh(&other, false, false, false, "Not connected.");
    tabs.selectTabViewItemAtIndex(0);
    shoot(format!("{prefix}-Season-other.png"));
    if ok > 0 { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: u32, day: u32) -> Option<calendar::Today> {
        Some(calendar::Today { month, day, hour: 12 })
    }

    #[test]
    fn the_note_names_the_season_and_who_picked_it() {
        let mut s = AppSettings::default();
        assert_eq!(season_note(&s), "Showing now: Winter, picked by hand.");
        s.season = Season::Valentines;
        s.season_follows_calendar = true;
        assert_eq!(season_note(&s), "Showing now: Valentine's Day, picked by the calendar.");
        s.season = Season::None;
        s.season_follows_calendar = false;
        assert!(season_note(&s).starts_with("Showing now: no season."));
    }

    #[test]
    fn winter_points_at_its_own_tabs() {
        assert_eq!(season_help(Season::Winter), "Winter's own settings are on the Snow, Cursor and Decorations tabs.");
        assert!(season_help(Season::Autumn).contains("Autumn"));
        assert!(season_help(Season::None).contains("nothing to adjust"));
    }

    #[test]
    fn only_the_other_seasons_have_a_tuning() {
        for s in Season::ALL {
            // The same answer as the settings give: a tuning to change, or none
            assert_eq!(tunable(s), AppSettings::default().season_tuning.get_mut(s).is_some(), "{s:?}");
        }
    }

    #[test]
    fn a_birthday_is_kept_whole() {
        let mut s = AppSettings::default();
        // A month first: the day becomes the 1st, so the pair survives the settings' own check
        set_birthday_month(&mut s, 7, day(1, 10));
        assert_eq!((s.birthday_month, s.birthday_day), (7, 1));
        assert_eq!(s.clamped().birthday(), Some((7, 1)));
        set_birthday_day(&mut s, 4, day(1, 10));
        assert_eq!(s.clamped().birthday(), Some((7, 4)));
        // A day first: the month becomes January
        let mut s = AppSettings::default();
        set_birthday_day(&mut s, 20, day(1, 10));
        assert_eq!(s.clamped().birthday(), Some((1, 20)));
        // "None" in either popup clears both
        set_birthday_month(&mut s, 0, day(1, 10));
        assert_eq!((s.birthday_month, s.birthday_day), (0, 0));
        let mut s = AppSettings { birthday_month: 3, birthday_day: 9, ..AppSettings::default() };
        set_birthday_day(&mut s, 0, day(1, 10));
        assert_eq!((s.birthday_month, s.birthday_day), (0, 0));
        assert_eq!(s.clamped().birthday(), None);
    }

    #[test]
    fn a_birthday_set_to_today_brings_confetti_only_while_the_calendar_is_followed() {
        let mut s = AppSettings { season: Season::Summer, season_follows_calendar: true, birthday_day: 4, birthday_month: 6, ..AppSettings::default() };
        set_birthday_month(&mut s, 7, day(7, 4));
        assert_eq!(s.season, Season::Confetti);
        // Moved away again: back to the plain season
        set_birthday_day(&mut s, 5, day(7, 4));
        assert_eq!(s.season, Season::Summer);
        // Not followed: the season picked by hand stays
        let mut s = AppSettings { season: Season::Rain, birthday_day: 4, ..AppSettings::default() };
        set_birthday_month(&mut s, 7, day(7, 4));
        assert_eq!((s.season, s.season_follows_calendar), (Season::Rain, false));
    }

    #[test]
    fn the_month_list_is_none_then_twelve_months() {
        assert_eq!(MONTHS.len(), 13);
        assert_eq!((MONTHS[0], MONTHS[1], MONTHS[12]), ("None", "January", "December"));
    }
}

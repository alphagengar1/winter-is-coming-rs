//! Behaviour tests for the festive controller and drawing, on a one-display world.

use winter_core::*;
use winter_festive::*;
use winter_render::{layer, RecordingSink};

const DT: f64 = 1.0 / 60.0;

struct Sim {
    surfaces: SurfaceManager,
    wind: WindField,
    weather: Weather,
    powder: PowderSystem,
    displays: Vec<DisplayInfo>,
    festive: Festive,
    settings: AppSettings,
    time: f64,
    status: StatusGlow,
    pet: PetMood,
}

impl Sim {
    fn new() -> Self {
        let displays = vec![DisplayInfo::new(1, Rect::new(0.0, 0.0, 1440.0, 900.0))];
        let mut surfaces = SurfaceManager::new(&displays, 7);
        let mut powder = PowderSystem::new(2400, 7);
        let win = [WindowInfo::new(11, Rect::new(200.0, 100.0, 700.0, 500.0))];
        surfaces.update(&win, DT, 0.0, &mut powder, |_, _| VanishDecision::Keep);
        let settings = AppSettings { events: false, flyover_gap: 0.0, ..Default::default() };
        Self {
            surfaces,
            wind: WindField::new(1440.0, 900.0, 7),
            weather: Weather::new(SnowPreset::Gentle, 7),
            powder,
            displays,
            festive: Festive::new(7),
            settings,
            time: 0.0,
            status: StatusGlow::None,
            pet: PetMood::Hidden,
        }
    }

    fn step(&mut self, cursor: &CursorState) -> FestiveAudio {
        self.time += DT;
        let world = World {
            weather: &mut self.weather,
            wind: &self.wind,
            surfaces: &mut self.surfaces,
            powder: &mut self.powder,
            displays: &self.displays,
        };
        let out = self.festive.step(DT, self.time, &self.settings, false, cursor, world);
        self.powder.step(DT, self.time, &self.wind, &mut self.surfaces);
        out
    }

    fn view(&self) -> DisplayView<'_> {
        DisplayView {
            display_id: 1,
            display: self.displays[0].rect,
            top_inset: 24.0,
            time: self.time,
            settings: &self.settings,
            surfaces: &self.surfaces,
            wind: &self.wind,
            status: self.status,
            alert_age: f64::INFINITY,
            pet: self.pet,
        }
    }

    fn count(&self, kind: u8) -> usize {
        self.powder.grains().iter().filter(|g| g.kind == kind).count()
    }
}

/// A cursor sweeping right and back at about 600 pt/s
fn sweep(t: f64) -> CursorState {
    let x = 700.0 + 400.0 * (t * 1.5).sin();
    CursorState { x, y: 450.0, vx: 600.0 * (t * 1.5).cos(), vy: 0.0, typing: false }
}

#[test]
fn sleigh_follows_the_cursor_and_sheds_a_gold_trail() {
    let mut s = Sim::new();
    s.settings.companion = CursorPreset::Sleigh;
    s.settings.trail = TrailStyle::Gold;
    let mut most = 0;
    for _ in 0..120 {
        let c = sweep(s.time);
        s.step(&c);
        most = most.max(s.count(PowderSystem::SPARKLE_KIND));
    }
    let c = s.festive.companion();
    assert!(s.festive.companion_alpha() > 0.9);
    assert!((c.y - 450.0).abs() < 60.0, "companion rides near the cursor, y = {}", c.y);
    assert!(most >= 5, "at most {most} sparkles alive");
    assert_eq!(s.count(PowderSystem::TRAIL_FLAKE_KIND), 0, "gold trails have no flakes");
}

#[test]
fn a_still_cursor_leaves_no_trail_and_typing_fades_the_companion() {
    let mut s = Sim::new();
    s.settings.companion = CursorPreset::Hat;
    s.settings.trail = TrailStyle::Festive;
    let still = CursorState { x: 500.0, y: 500.0, typing: true, ..Default::default() };
    for _ in 0..120 {
        s.step(&still);
    }
    assert_eq!(s.powder.count(), 0);
    assert!((s.festive.companion_alpha() - 0.2).abs() < 0.02);
}

#[test]
fn bells_ring_only_when_switched_on_and_not_muted() {
    let mut s = Sim::new();
    s.settings.companion = CursorPreset::Sleigh;
    let mut rang = 0;
    for _ in 0..600 {
        let c = sweep(s.time);
        rang += s.step(&c).bell.is_some() as usize;
    }
    assert_eq!(rang, 0);
    s.settings.bells = true;
    let mut shimmer = 0.0f64;
    for _ in 0..600 {
        let c = sweep(s.time);
        let out = s.step(&c);
        rang += out.bell.is_some() as usize;
        shimmer = shimmer.max(out.shimmer_gain);
    }
    assert!(rang > 0 && shimmer > 0.0);
    s.settings.muted = true;
    let out = s.step(&sweep(s.time));
    assert!(out.bell.is_none() && out.shimmer_gain == 0.0);
}

#[test]
fn flyover_crosses_the_display_and_ends() {
    let mut s = Sim::new();
    s.settings.bells = true;
    s.festive.start_flyover(s.time, &s.displays);
    assert!(s.festive.flyover_active());
    let mut bells = 0;
    let mut seconds = 0.0;
    while s.festive.flyover_active() && seconds < 20.0 {
        bells += s.step(&CursorState::default()).bell.is_some() as usize;
        seconds += DT;
    }
    assert!(!s.festive.flyover_active());
    // (1440 + 280) / 230 s at 230 pt/s
    assert!((seconds - 1720.0 / 230.0).abs() < 0.1, "took {seconds}");
    assert!(bells >= 5, "distant bells: {bells}");
}

#[test]
fn shooting_star_and_formation_emit_glowing_particles() {
    let mut s = Sim::new();
    {
        let mut w = World { weather: &mut s.weather, wind: &s.wind, surfaces: &mut s.surfaces, powder: &mut s.powder, displays: &s.displays };
        s.festive.trigger(AtmosEvent::Formation, 0.0, &mut w);
    }
    assert_eq!(s.powder.count(), 25);
    {
        let mut w = World { weather: &mut s.weather, wind: &s.wind, surfaces: &mut s.surfaces, powder: &mut s.powder, displays: &s.displays };
        s.festive.trigger(AtmosEvent::ShootingStar, 0.0, &mut w);
    }
    assert!(s.festive.shooting_star_active());
    for _ in 0..40 {
        s.step(&CursorState::default());
    }
    assert!(!s.festive.shooting_star_active());
    assert!(s.count(PowderSystem::GLOW_KIND) > 10);
}

#[test]
fn the_director_sends_events_when_enabled() {
    let mut s = Sim::new();
    s.settings.flyover_gap = 60.0;
    let mut saw = false;
    for _ in 0..(60 * 150) {
        s.step(&CursorState::default());
        saw |= s.festive.flyover_active();
    }
    assert!(saw, "a flyover happens within 150 s at a 60 s mean gap");
}

#[test]
fn penguin_wanders_while_characters_are_on() {
    let mut s = Sim::new();
    s.settings.characters = true;
    for _ in 0..600 {
        s.step(&CursorState::default());
    }
    let w = s.festive.walker(1).expect("a penguin on display 1");
    assert!(w.x >= 24.0 && w.x <= 1416.0);
    s.settings.characters = false;
    s.step(&CursorState::default());
    assert!(s.festive.walker(1).is_none());
}

#[test]
fn drawing_registers_art_once_and_pushes_expected_sprites() {
    let mut s = Sim::new();
    let mut sink = RecordingSink::default();
    let art = FestiveArt::register(&mut sink);
    assert_eq!(sink.slots.len(), 19); // 13 festive textures + the Santa cap, a blush and 4 bubbles for the Claude pet
    let atlas_bytes: u32 = sink.slots.iter().map(|(_, w, h)| w * h * 4).sum();
    assert!(atlas_bytes < 320_000, "festive art uses {atlas_bytes} bytes");

    // Nothing on: nothing drawn
    art.draw(&mut sink, &s.festive, &s.view());
    assert!(sink.sprites.is_empty());

    // Sleigh: 8 legs, sleigh, 2 deer, 2 reins, all in front
    s.settings.companion = CursorPreset::Sleigh;
    for _ in 0..30 {
        s.step(&sweep(s.time));
    }
    art.draw(&mut sink, &s.festive, &s.view());
    assert_eq!(sink.sprites.len(), 13);
    assert!(sink.sprites.iter().all(|p| p.layer == layer::FRONT && p.w.is_finite()));
    assert_eq!(sink.sprites[8].tex, art.sleigh);

    // Lights: one string under the menu bar, none on windows
    sink.sprites.clear();
    s.settings.companion = CursorPreset::None;
    s.settings.lights = LightMode::Multi;
    s.step(&CursorState::default());
    art.draw(&mut sink, &s.festive, &s.view());
    let bulbs = sink.sprites.iter().filter(|p| (p.tex == art.bulb || p.tex == art.bulb_big)).count();
    let glows = sink.sprites.iter().filter(|p| p.tex == art.light_glow).count();
    let top = lights::count(1420.0, s.settings.light_spacing) + 1;
    // Each bulb has its own halo and a share of the warm haze along the strand
    assert!(bulbs == top && glows == 2 * bulbs, "bulbs {bulbs}, glows {glows}, top string {top}");
    // Light halos blend normally: additive light on the transparent overlay never reaches the screen
    assert!(sink.sprites.iter().filter(|p| p.tex == art.light_glow).all(|p| p._pad & 1 == 0));
    // Bulbs hang just under the menu bar
    let first = sink.sprites.iter().find(|p| (p.tex == art.bulb || p.tex == art.bulb_big)).unwrap();
    assert!(first.y < 900.0 - 24.0 && first.y > 900.0 - 24.0 - 14.0);
}

#[test]
fn frost_grows_on_still_windows_and_penguin_stands_on_snow() {
    let mut s = Sim::new();
    s.settings.frost = 1.0;
    s.settings.characters = true;
    for _ in 0..60 {
        s.surfaces.settle(1.0, 0.0, 0.02);
    }
    for _ in 0..60 {
        s.step(&CursorState::default());
    }
    let mut sink = RecordingSink::default();
    let art = FestiveArt::register(&mut sink);
    art.draw(&mut sink, &s.festive, &s.view());
    let frost: Vec<_> = sink.sprites.iter().filter(|p| art.frost.contains(&p.tex)).collect();
    assert_eq!(frost.len(), 2, "two bottom corners");
    assert!(frost.iter().any(|p| p.w < 0.0), "right corner is mirrored");
    assert!(frost.iter().all(|p| p.layer == layer::FESTIVE_BEHIND));
    let peng = sink.sprites.iter().filter(|p| p.tex == art.penguin).count();
    let x = s.festive.walker(1).unwrap().x;
    // The window (200...900) covers the ground under it from the sky, so the penguin hides there
    let ground = &s.surfaces.surface(SurfaceManager::ground_id(1)).unwrap().field;
    let covered = !ground.col(x).is_some_and(|c| ground.visible()[c]);
    assert_eq!(peng, if covered { 0 } else { 1 });
}

#[test]
fn status_glow_draws_when_lights_off() {
    let mut s = Sim::new();
    let mut sink = RecordingSink::default();
    let art = FestiveArt::register(&mut sink);
    s.settings.lights = LightMode::Off;
    s.step(&CursorState::default());
    let bulbs = |sink: &RecordingSink| sink.sprites.iter().filter(|p| (p.tex == art.bulb || p.tex == art.bulb_big)).count();

    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    assert_eq!(bulbs(&sink), 0, "lights off and no status: nothing");

    // A waiting session: a short amber strand in the middle of the menu bar
    sink.sprites.clear();
    s.status = StatusGlow::Waiting;
    art.draw(&mut sink, &s.festive, &s.view());
    let n = bulbs(&sink);
    assert!(n > 4 && n <= (STATUS_STRAND / s.settings.light_spacing) as usize + 1, "{n} bulbs");
    assert!(sink.sprites.iter().filter(|p| (p.tex == art.bulb || p.tex == art.bulb_big)).all(|p| (p.x - 720.0).abs() <= STATUS_STRAND as f32 / 2.0 + 2.0));
    let amber = sink.sprites.iter().find(|p| (p.tex == art.bulb || p.tex == art.bulb_big)).unwrap().rgba;
    assert!(amber[0] > amber[2], "amber, not blue: {amber:?}");

    // Done: blinks for a few seconds, then goes away
    s.status = StatusGlow::Done { since: s.time };
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    assert!(bulbs(&sink) > 0);
    s.status = StatusGlow::Done { since: s.time - DONE_BLINK - 0.1 };
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    assert_eq!(bulbs(&sink), 0);

    // With lights on, the full strand takes the status colour
    s.settings.lights = LightMode::Multi;
    s.status = StatusGlow::Waiting;
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    let colours: std::collections::HashSet<[u8; 4]> =
        sink.sprites.iter().filter(|p| (p.tex == art.bulb || p.tex == art.bulb_big)).map(|p| p.rgba).collect();
    assert_eq!(colours.len(), 1, "every bulb shows the status colour");
}

#[test]
fn each_status_has_its_own_colour() {
    let mut s = Sim::new();
    let mut sink = RecordingSink::default();
    let art = FestiveArt::register(&mut sink);
    s.settings.lights = LightMode::Off;
    s.step(&CursorState::default());
    let mut bulbs = |s: &Sim, status: StatusGlow| {
        sink.sprites.clear();
        let mut s2 = s.view();
        s2.status = status;
        art.draw(&mut sink, &s.festive, &s2);
        sink.sprites.iter().filter(|p| (p.tex == art.bulb || p.tex == art.bulb_big)).map(|p| p.rgba).collect::<Vec<_>>()
    };
    let t = s.time;

    // Done: happy greens and golds, no blue, no red
    let done = bulbs(&s, StatusGlow::Done { since: t - 1.0 });
    assert!(done.iter().any(|c| c[1] > c[0] && c[1] > c[2]), "some green: {done:?}");
    assert!(done.iter().any(|c| c[0] > 200 && c[1] > 170 && c[2] < 150), "some gold: {done:?}");
    assert!(done.iter().all(|c| c[1] > c[2]), "never blue: {done:?}");

    // Waiting for an answer: blue
    let input = bulbs(&s, StatusGlow::Input);
    assert!(!input.is_empty() && input.iter().all(|c| c[2] > c[0]), "blue: {input:?}");

    // Error: red, then gone
    let error = bulbs(&s, StatusGlow::Error { since: t - 0.5 });
    assert!(!error.is_empty() && error.iter().all(|c| c[0] > 2 * c[1] && c[0] > 2 * c[2]), "red: {error:?}");
    assert!(bulbs(&s, StatusGlow::Error { since: t - DONE_BLINK - 0.1 }).is_empty());

    // Working shows nothing on its own
    assert!(bulbs(&s, StatusGlow::Working).is_empty());
}

#[test]
fn status_halo_is_clearly_bigger_than_a_plain_twinkle() {
    let mut s = Sim::new();
    let mut sink = RecordingSink::default();
    let art = FestiveArt::register(&mut sink);
    s.settings.lights = LightMode::Multi;
    s.step(&CursorState::default());
    let mut biggest = |status: StatusGlow| {
        sink.sprites.clear();
        let mut v = s.view();
        v.status = status;
        art.draw(&mut sink, &s.festive, &v);
        sink.sprites.iter().filter(|p| p.tex == art.light_glow).map(|p| p.w).fold(0.0f32, f32::max)
    };
    let plain = biggest(StatusGlow::None);
    let done = biggest(StatusGlow::Done { since: s.time - 0.5 });
    // The user asked for more glow on events: a wide bloom around every bulb
    assert!(done > plain * 1.3, "an event halo stands out: {plain} → {done}");
    assert!(biggest(StatusGlow::Waiting) > plain);
}

/// A stand-in for a Clawd on Desk SVG (the real art is not in this repo): a clay-orange body on the
/// Clawd grid
const PET_FIXTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-15 -25 45 45" width="500" height="500">
  <rect x="2" y="6" width="11" height="7" fill="#DE886D"/>
  <rect x="3" y="13" width="9" height="2" fill="#DE886D"/>
</svg>"##;

#[test]
fn claude_pet_shows_status_on_the_main_display() {
    let mut s = Sim::new();
    let mut sink = RecordingSink::default();
    let mut art = FestiveArt::register(&mut sink);
    s.step(&CursorState::default());
    let count = |sink: &RecordingSink, tex: u16| sink.sprites.iter().filter(|p| p.tex == tex).count();

    // Without Clawd on Desk art there is no pet, even when connected
    s.pet = PetMood::Idle;
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    assert_eq!(count(&sink, art.cap), 0, "no art, no pet");

    let img = winter_festive::pet::render(PET_FIXTURE.as_bytes()).unwrap();
    let poses = (0..5).map(|_| winter_festive::pet::PetImage { w_px: img.w_px, h_px: img.h_px, rgba: img.rgba.clone(), feet: img.feet, head: img.head }).collect();
    art.register_pet(&mut sink, &winter_festive::pet::PetArt { poses });

    s.pet = PetMood::Hidden;
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    assert_eq!(count(&sink, art.pet[0]), 0, "hidden until Claude Code is connected");

    s.pet = PetMood::Idle;
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    assert_eq!(count(&sink, art.pet[0]), 1);
    assert_eq!(count(&sink, art.cap), 1, "a Santa cap");
    assert!(art.bubbles.iter().all(|b| count(&sink, *b) == 0), "no bubble while idle");
    let body = sink.sprites.iter().find(|p| p.tex == art.pet[0]).unwrap();
    assert!(body.layer == layer::FRONT && body.x > 1300.0 && body.y < 120.0, "bottom right: {} {}", body.x, body.y);
    let cap = sink.sprites.iter().find(|p| p.tex == art.cap).unwrap();
    assert!(cap.y > body.y, "the cap is above the feet");

    for (mood, pose, bubble) in [
        (PetMood::Working, 1, art.bubbles[3]),
        (PetMood::Waiting, 2, art.bubbles[0]),
        (PetMood::Done { since: s.time }, 3, art.bubbles[1]),
        (PetMood::Error { since: s.time }, 4, art.bubbles[2]),
    ] {
        s.pet = mood;
        sink.sprites.clear();
        art.draw(&mut sink, &s.festive, &s.view());
        assert_eq!(count(&sink, art.pet[pose]), 1, "{mood:?}");
        assert_eq!(count(&sink, bubble), 1, "{mood:?}");
    }

    // Old news: back to idle
    s.pet = PetMood::Done { since: s.time - PET_NEWS - 1.0 };
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &s.view());
    assert!(art.bubbles.iter().all(|b| count(&sink, *b) == 0));

    // Not on a second display
    let mut v = s.view();
    v.display = Rect::new(1440.0, 0.0, 1280.0, 800.0);
    v.pet = PetMood::Waiting;
    sink.sprites.clear();
    art.draw(&mut sink, &s.festive, &v);
    assert_eq!(count(&sink, art.cap), 0);
}

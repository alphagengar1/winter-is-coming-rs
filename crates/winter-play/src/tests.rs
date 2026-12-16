use super::*;
use winter_core::{VanishDecision, WindowInfo};

const W: f64 = 1200.0;
const H: f64 = 800.0;
const DT: f64 = 1.0 / 60.0;

struct World {
    surfaces: SurfaceManager,
    powder: PowderSystem,
    play: PlayController,
    time: f64,
}

impl World {
    fn new() -> Self {
        let mut w = Self {
            surfaces: SurfaceManager::single(W, H, 1),
            powder: PowderSystem::new(2400, 1),
            play: PlayController::new(0, Rect::new(0.0, 0.0, W, H), 9),
            time: 0.0,
        };
        w.play.set_enabled(true);
        w
    }

    fn ground_id() -> i64 {
        SurfaceManager::ground_id(0)
    }

    fn snow_on(&mut self, id: i64, depth: f64) {
        let f = &mut self.surfaces.surface_mut(id).unwrap().field;
        let mut x = f.min_x() + 0.5;
        while x < f.max_x() {
            f.deposit(x, depth * SnowField::COL_W);
            x += SnowField::COL_W;
        }
    }

    fn area(&self, id: i64) -> f64 {
        self.surfaces.surface(id).unwrap().field.area()
    }

    fn frame(&mut self, mouse: (f64, f64)) {
        self.time += DT;
        self.play.step(DT, mouse, &mut self.surfaces, &mut self.powder, self.time);
    }

    /// Move the mouse from x0 to x1 at height y in `n` frames
    fn sweep(&mut self, x0: f64, x1: f64, y: f64, n: usize) {
        for k in 0..=n {
            self.frame((x0 + (x1 - x0) * k as f64 / n as f64, y));
        }
    }

    fn windows(&mut self, infos: &[WindowInfo]) {
        let t = self.time;
        self.surfaces.update(infos, DT, t, &mut self.powder, |_, _| VanishDecision::Drop);
    }
}

fn ground_y(w: &World) -> f64 {
    w.surfaces.surface(World::ground_id()).unwrap().field.top_y() + 4.0
}

#[test]
fn nothing_happens_outside_play_mode() {
    let mut w = World::new();
    w.play.set_enabled(false);
    w.snow_on(World::ground_id(), 10.0);
    let before = w.area(World::ground_id());
    let y = ground_y(&w);
    w.sweep(100.0, 600.0, y, 60);
    assert!(w.play.balls().is_empty());
    assert_eq!(w.area(World::ground_id()), before);
    assert!(!w.play.wants_mouse((100.0, y)));
}

#[test]
fn rolling_over_snow_grows_a_ball_and_takes_snow() {
    let mut w = World::new();
    let g = World::ground_id();
    w.snow_on(g, 10.0);
    let before = w.area(g);
    let y = ground_y(&w);
    w.sweep(100.0, 500.0, y, 120);
    assert_eq!(w.play.balls().len(), 1);
    let b = w.play.balls()[0];
    assert!(b.r > START_RADIUS * 3.0, "r = {}", b.r);
    assert!(b.r <= MAX_RADIUS);
    assert!((b.x - 500.0).abs() < 1.0);
    assert!(w.area(g) < before);
    assert_eq!(b.surface, Some(g));
    // It sits on the pile's base line, slightly sunk in
    assert!((b.y - (w.surfaces.surface(g).unwrap().field.top_y() + b.r - 1.5)).abs() < 1e-9);
}

#[test]
fn no_snow_no_ball() {
    let mut w = World::new();
    let y = ground_y(&w);
    w.sweep(100.0, 500.0, y, 60);
    assert!(w.play.balls().is_empty());
}

#[test]
fn mouse_off_this_display_does_nothing() {
    let mut w = World::new();
    w.snow_on(World::ground_id(), 10.0);
    w.sweep(1300.0, 1700.0, 4.0, 60);
    assert!(w.play.balls().is_empty());
}

#[test]
fn dropped_ball_falls_and_splats_back_into_snow() {
    let mut w = World::new();
    let g = World::ground_id();
    w.snow_on(g, 10.0);
    let y = ground_y(&w);
    w.sweep(100.0, 400.0, y, 90);
    let b = w.play.balls()[0];
    assert!(w.play.wants_mouse((b.x, b.y)));
    w.play.mouse_down((b.x, b.y));
    assert!(w.play.wants_mouse((0.0, 700.0)), "dragging keeps the mouse");
    for k in 0..30 {
        let m = (b.x, b.y + 10.0 * k as f64);
        w.play.mouse_dragged(m);
        w.frame(m);
    }
    assert!(w.play.balls()[0].y > 250.0);
    let before = w.area(g);
    w.play.mouse_up();
    assert!(w.play.balls()[0].falling);
    for _ in 0..120 {
        w.frame((0.0, 700.0));
    }
    assert!(w.play.balls().is_empty(), "the ball burst on landing");
    assert!(w.area(g) > before, "its snow became a mound");
    assert!(w.powder.count() > 0, "with a puff of powder");
}

/// Roll a ball between x0 and x1 on the ground and return its id
fn roll_one(w: &mut World, x0: f64, x1: f64) -> u32 {
    let y = ground_y(w);
    w.sweep(x0, x1, y, 90);
    w.frame((x1, 700.0)); // lift the mouse away so the next sweep starts a new ball
    w.play.balls().iter().find(|b| (b.x - x1).abs() < 1.0).unwrap().id
}

fn carry(w: &mut World, id: u32, to: (f64, f64)) {
    let b = *w.play.balls().iter().find(|b| b.id == id).unwrap();
    w.play.mouse_down((b.x, b.y));
    w.play.mouse_dragged(to);
    w.frame(to);
    w.play.mouse_up();
    w.frame(to);
}

#[test]
fn three_stacked_balls_make_a_snowman() {
    let mut w = World::new();
    w.snow_on(World::ground_id(), 20.0);
    let a = roll_one(&mut w, 50.0, 350.0);
    let b = roll_one(&mut w, 450.0, 700.0);
    let c = roll_one(&mut w, 800.0, 1000.0);
    let base = *w.play.balls().iter().find(|x| x.id == a).unwrap();
    carry(&mut w, b, (base.x, base.y + base.r + 10.0));
    let mid = *w.play.balls().iter().find(|x| x.id == b).unwrap();
    assert_eq!(mid.below, Some(a));
    assert!(!mid.falling);
    carry(&mut w, c, (mid.x, mid.y + mid.r + 10.0));
    let get = |w: &World, id| *w.play.balls().iter().find(|x| x.id == id).unwrap();
    assert_eq!(get(&w, c).below, Some(b));
    assert_eq!(get(&w, c).decor, Some(Decor::Head));
    assert_eq!(get(&w, b).decor, Some(Decor::Body));
    assert_eq!(get(&w, a).decor, None);
    assert!(get(&w, c).z > get(&w, b).z && get(&w, b).z > get(&w, a).z);
    // Head sits on the body
    let (hb, bb) = (get(&w, c), get(&w, b));
    assert!((hb.y - (bb.y + bb.r + hb.r * 0.82)).abs() < 1e-9);

    // Grabbing the body knocks the head off and removes the decor
    w.play.mouse_down((bb.x, bb.y));
    assert!(get(&w, c).falling);
    assert_eq!(get(&w, b).decor, None);
    w.frame((0.0, 700.0));
    assert_eq!(get(&w, c).decor, None, "a falling ball loses its decor");
    w.play.mouse_up();
}

#[test]
fn the_bottom_of_a_snowman_does_not_roll() {
    let mut w = World::new();
    w.snow_on(World::ground_id(), 20.0);
    let a = roll_one(&mut w, 50.0, 350.0);
    let b = roll_one(&mut w, 600.0, 900.0);
    let base = *w.play.balls().iter().find(|x| x.id == a).unwrap();
    carry(&mut w, b, (base.x, base.y + base.r + 10.0));
    let y = ground_y(&w);
    w.sweep(base.x - 2.0, base.x + 40.0, y, 20);
    let after = *w.play.balls().iter().find(|x| x.id == a).unwrap();
    assert_eq!(after.x, base.x);
}

#[test]
fn a_rolling_ball_pushes_the_next_one() {
    let mut w = World::new();
    w.snow_on(World::ground_id(), 20.0);
    let a = roll_one(&mut w, 600.0, 700.0);
    let ax = w.play.balls()[0].x;
    let b = roll_one(&mut w, 100.0, 400.0);
    let y = ground_y(&w);
    w.sweep(400.0, 690.0, y, 60);
    let get = |id| *w.play.balls().iter().find(|x| x.id == id).unwrap();
    let (pa, pb) = (get(a), get(b));
    assert!(pa.x > ax, "pushed from {ax} to {}", pa.x);
    assert!((pa.x - pb.x - (pa.r + pb.r)).abs() < 3.0, "touching");
}

#[test]
fn a_rolled_ball_stays_on_its_window() {
    let mut w = World::new();
    w.windows(&[WindowInfo::new(1, Rect::new(300.0, 300.0, 400.0, 200.0))]);
    w.snow_on(1, 8.0);
    let top = w.surfaces.surface(1).unwrap().field.top_y() + 3.0;
    w.sweep(320.0, 680.0, top, 60);
    w.sweep(680.0, 720.0, top, 4);
    let b = w.play.balls()[0];
    assert!(!b.falling && b.surface == Some(1));
    assert!(b.x <= 700.0, "it stays on the window while rolled");
}

#[test]
fn shaking_the_window_knocks_a_ball_loose() {
    let mut w = World::new();
    let info = |x: f64| [WindowInfo::new(1, Rect::new(x, 300.0, 600.0, 300.0))];
    w.windows(&info(300.0));
    w.snow_on(1, 14.0);
    let top = w.surfaces.surface(1).unwrap().field.top_y() + 3.0;
    w.sweep(350.0, 600.0, top, 60);
    w.frame((600.0, 100.0));
    assert_eq!(w.play.balls().len(), 1);
    let mut t = 0.0;
    let mut fell = false;
    for _ in 0..36 {
        t += DT;
        let sx = 300.0 + 70.0 * (t * 2.0 * std::f64::consts::PI * 5.0).sin();
        w.windows(&info(sx));
        w.frame((600.0, 100.0));
        fell |= w.play.balls().first().is_none_or(|b| b.falling);
    }
    assert!(w.surfaces.surface(1).unwrap().shed_serial() > 0);
    assert!(fell, "the ball went with the shed snow");
}

#[test]
fn closing_the_window_drops_its_ball() {
    let mut w = World::new();
    w.windows(&[WindowInfo::new(1, Rect::new(300.0, 300.0, 600.0, 300.0))]);
    w.snow_on(1, 14.0);
    let top = w.surfaces.surface(1).unwrap().field.top_y() + 3.0;
    w.sweep(350.0, 600.0, top, 60);
    w.windows(&[]);
    w.windows(&[]);
    assert!(w.surfaces.surface(1).is_none());
    w.frame((600.0, 100.0));
    assert!(w.play.balls()[0].falling);
}

#[test]
fn old_balls_are_trimmed() {
    let mut w = World::new();
    w.snow_on(World::ground_id(), 20.0);
    let y = ground_y(&w);
    for k in 0..30 {
        let x = 20.0 + k as f64 * 39.0;
        w.frame((x, 700.0));
        w.sweep(x, x + 3.0, y, 3);
    }
    assert!(w.play.balls().len() <= MAX_BALLS);
    assert!(w.play.balls().len() >= MAX_BALLS - 1);
}

#[test]
fn turning_play_off_drops_the_dragged_ball() {
    let mut w = World::new();
    w.snow_on(World::ground_id(), 10.0);
    let y = ground_y(&w);
    w.sweep(100.0, 400.0, y, 60);
    let b = w.play.balls()[0];
    w.play.mouse_down((b.x, b.y));
    w.play.set_enabled(false);
    assert!(w.play.balls()[0].falling);
    assert!(!w.play.wants_mouse((b.x, b.y)));
}

struct Sink {
    sprites: Vec<Sprite>,
    slots: u16,
}

impl SpriteSink for Sink {
    fn push(&mut self, s: Sprite) {
        self.sprites.push(s);
    }
    fn atlas_slot(&mut self, _key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        self.slots += 1;
        self.slots
    }
}

#[test]
fn draw_emits_body_specks_and_decor() {
    let mut w = World::new();
    w.snow_on(World::ground_id(), 20.0);
    let a = roll_one(&mut w, 50.0, 350.0);
    let b = roll_one(&mut w, 450.0, 700.0);
    let c = roll_one(&mut w, 800.0, 1000.0);
    let base = *w.play.balls().iter().find(|x| x.id == a).unwrap();
    carry(&mut w, b, (base.x, base.y + base.r + 10.0));
    let mid = *w.play.balls().iter().find(|x| x.id == b).unwrap();
    carry(&mut w, c, (mid.x, mid.y + mid.r + 10.0));

    let mut sink = Sink { sprites: Vec::new(), slots: 0 };
    let art = PlayArt::register(&mut sink);
    w.play.draw(&art, &mut sink);
    assert_eq!(sink.sprites.len(), 3 * 2 + 2);
    assert!(sink.sprites.iter().all(|s| s.layer == LAYER_BALLS));
    // Bottom ball first, head decor last
    assert_eq!(sink.sprites[0].tex, art.body);
    assert_eq!(sink.sprites.last().unwrap().tex, art.head);

    // A dragged ball goes on the front layer
    let head = *w.play.balls().iter().find(|x| x.id == c).unwrap();
    w.play.mouse_down((head.x, head.y));
    sink.sprites.clear();
    w.play.draw(&art, &mut sink);
    assert_eq!(sink.sprites.last().unwrap().layer, LAYER_DRAG);
}

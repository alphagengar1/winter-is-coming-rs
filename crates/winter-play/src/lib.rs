//! Play Mode: roll snowballs out of the snow, push them, carry them, stack three into a snowman.
//!
//! Port of `Play/Snowball.swift` and `Play/SnowballController.swift`.
//!
//! Nothing here runs unless [`PlayController::set_enabled`] turned it on. Outside Play mode no snowball
//! is ever created and [`PlayController::wants_mouse`] is always false, so the overlay never takes a
//! click and ordinary mouse movement cannot turn snow into anything.
//!
//! There is one controller per display. Each only reacts while the cursor is on its own display, and
//! its snowballs live (and are drawn) there. All positions are global coordinates, y up.
//!
//! The controller holds no references into the simulation. Balls remember their surface by id and the
//! ball below them by ball id, so a closed window or a removed ball simply reads as "gone".
//! After the first few frames nothing allocates: the ball list and scratch lists keep their capacity.

pub mod art;

use winter_core::{PowderSystem, Rect, SeededRng, SnowField, Surface, SurfaceManager};
use winter_render::{Sprite, SpriteSink};

/// A new snowball starts this small
pub const START_RADIUS: f64 = 3.0;
/// and stops growing at this size
pub const MAX_RADIUS: f64 = 28.0;
/// Oldest resting snowballs are removed beyond this
pub const MAX_BALLS: usize = 20;
pub const GRAVITY: f64 = 900.0;

/// Sprite layer for resting, rolling, falling and stacked balls (above piles and mid flakes, below near flakes)
pub const LAYER_BALLS: u8 = winter_render::layer::FESTIVE_BEHIND;
/// Sprite layer for the ball being dragged (in front of everything else)
pub const LAYER_DRAG: u8 = winter_render::layer::FRONT;

const Z_REST: f32 = 6.5;
const Z_DRAG: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decor {
    Head,
    Body,
}

/// One snowball
#[derive(Clone, Copy, Debug)]
pub struct Snowball {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    /// Id of the surface it rests on (None while falling, dragged or stacked)
    pub surface: Option<i64>,
    /// Id of the ball it is stacked on (snowman), if any
    pub below: Option<u32>,
    pub falling: bool,
    pub dragging: bool,
    pub vx: f64,
    pub vy: f64,
    /// Snowman face/scarf or buttons/arms drawn on this ball
    pub decor: Option<Decor>,
    /// Last shake of the surface this ball has reacted to
    pub shed_seen: u64,
    /// Hidden behind a window in front, or its surface is off screen
    pub hidden: bool,
    /// Rotation of the speck layer (radians); shows the ball rolling
    pub spin: f64,
    /// Draw order (Swift zPosition)
    pub z: f32,
}

impl Snowball {
    fn new(id: u32, spin: f64) -> Self {
        Self {
            id,
            x: 0.0,
            y: 0.0,
            r: START_RADIUS,
            surface: None,
            below: None,
            falling: false,
            dragging: false,
            vx: 0.0,
            vy: 0.0,
            decor: None,
            shed_seen: 0,
            hidden: false,
            spin,
            z: Z_REST,
        }
    }

    fn rest_on(&mut self, s: &Surface) {
        self.surface = Some(s.id);
        self.shed_seen = s.shed_serial();
    }

    fn drop(&mut self, vx: f64, vy: f64) {
        self.falling = true;
        self.dragging = false;
        self.surface = None;
        self.below = None;
        self.vx = vx;
        self.vy = vy;
    }
}

/// Atlas slots for the snowball art. Register once per sink with [`PlayArt::register`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayArt {
    pub body: u16,
    pub specks: u16,
    pub head: u16,
    pub torso: u16,
}

impl PlayArt {
    /// Draw the four textures and register them. The pixel buffers are freed again on return.
    pub fn register(sink: &mut impl SpriteSink) -> Self {
        let n = art::BALL_PX as u32;
        let d = art::DECOR_PX as u32;
        Self {
            body: sink.atlas_slot("play.snowball", n, n, &art::snowball_body().px),
            specks: sink.atlas_slot("play.specks", n, n, &art::snowball_specks(0x5EED_BA11).px),
            head: sink.atlas_slot("play.snowman.head", d, d, &art::snowman_head().px),
            torso: sink.atlas_slot("play.snowman.body", d, d, &art::snowman_body().px),
        }
    }
}

/// Play mode for one display
pub struct PlayController {
    display_id: i64,
    display_rect: Rect,
    enabled: bool,
    balls: Vec<Snowball>,
    next_id: u32,
    active: Option<u32>,
    last_mouse_x: Option<f64>,
    mouse: Option<(f64, f64)>,
    drag: Option<u32>,
    drag_target: (f64, f64),
    drag_offset: (f64, f64),
    drag_vx: f64,
    drag_vy: f64,
    rng: SeededRng,
    scratch: Vec<usize>,
}

impl PlayController {
    pub fn new(display_id: i64, display_rect: Rect, seed: u64) -> Self {
        Self {
            display_id,
            display_rect,
            enabled: false,
            balls: Vec::with_capacity(MAX_BALLS + 8),
            next_id: 1,
            active: None,
            last_mouse_x: None,
            mouse: None,
            drag: None,
            drag_target: (0.0, 0.0),
            drag_offset: (0.0, 0.0),
            drag_vx: 0.0,
            drag_vy: 0.0,
            rng: SeededRng::new(seed),
            scratch: Vec::with_capacity(MAX_BALLS + 8),
        }
    }

    /// The display moved or changed size
    pub fn set_display(&mut self, display_id: i64, rect: Rect) {
        self.display_id = display_id;
        self.display_rect = rect;
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Turn Play mode on or off. Turning it off lets go of a dragged ball; existing balls stay.
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if on {
            return;
        }
        self.active = None;
        if let Some(id) = self.drag.take() {
            if let Some(b) = self.ball_mut(id) {
                b.z = Z_REST;
                b.drop(0.0, 0.0);
            }
        }
    }

    pub fn balls(&self) -> &[Snowball] {
        &self.balls
    }

    /// True while something needs stepping (balls exist or Play mode is on)
    pub fn is_active(&self) -> bool {
        self.enabled || !self.balls.is_empty()
    }

    /// Remove every snowball
    pub fn clear(&mut self) {
        self.balls.clear();
        self.drag = None;
        self.active = None;
    }

    fn rnd(&mut self, a: f64, b: f64) -> f64 {
        self.rng.range(a, b)
    }

    fn idx(&self, id: u32) -> Option<usize> {
        self.balls.iter().position(|b| b.id == id)
    }

    fn ball_mut(&mut self, id: u32) -> Option<&mut Snowball> {
        self.balls.iter_mut().find(|b| b.id == id)
    }

    fn on_display(&self, m: (f64, f64)) -> Option<(f64, f64)> {
        self.display_rect.contains(m.0, m.1).then_some(m)
    }

    // MARK: Per frame

    /// Advance one frame. `mouse` is the global cursor position.
    pub fn step(&mut self, dt: f64, mouse: (f64, f64), surfaces: &mut SurfaceManager, powder: &mut PowderSystem,
                time: f64) {
        self.mouse = Some(mouse);
        if self.enabled && dt > 0.0 {
            if let Some(id) = self.drag {
                self.step_drag(id, dt);
            } else {
                self.update_rolling(surfaces);
            }
        }
        if !self.balls.is_empty() && dt > 0.0 {
            self.step_balls(dt, surfaces, powder, time);
        }
    }

    // MARK: Dragging & snowmen

    /// The overlay lets every click through. Only in Play mode, and only while the mouse is over a
    /// snowball (or dragging one), should it catch clicks so the ball can be grabbed.
    /// The app sets the overlay window's `ignoresMouseEvents` to `!wants_mouse(...)` each frame.
    pub fn wants_mouse(&self, mouse: (f64, f64)) -> bool {
        if !self.enabled {
            return false;
        }
        if self.drag.is_some() {
            return true;
        }
        self.on_display(mouse).and_then(|m| self.ball_at(m)).is_some()
    }

    /// The visible, resting snowball under a point (top of a stack first)
    fn ball_at(&self, m: (f64, f64)) -> Option<usize> {
        let mut best: Option<usize> = None;
        for (i, b) in self.balls.iter().enumerate() {
            if b.falling || b.hidden {
                continue;
            }
            let (dx, dy) = (m.0 - b.x, m.1 - b.y);
            if dx * dx + dy * dy <= (b.r + 2.0) * (b.r + 2.0) && best.is_none_or(|k| b.y > self.balls[k].y) {
                best = Some(i);
            }
        }
        best
    }

    fn above(&self, id: u32) -> Option<usize> {
        self.balls.iter().position(|b| b.below == Some(id))
    }

    fn base_of(&self, mut i: usize) -> usize {
        let mut guard = 0;
        while let Some(k) = self.balls[i].below.and_then(|id| self.idx(id)) {
            i = k;
            guard += 1;
            if guard > 16 {
                break;
            }
        }
        i
    }

    /// Balls in a stack from the bottom up, into `out` (at most 10)
    fn stack_into(&self, base: usize, out: &mut Vec<usize>) {
        out.clear();
        out.push(base);
        while out.len() < 10 {
            match self.above(self.balls[*out.last().unwrap()].id) {
                Some(a) => out.push(a),
                None => break,
            }
        }
    }

    fn stack_len(&self, base: usize) -> usize {
        let mut n = 1;
        let mut i = base;
        while n < 10 {
            match self.above(self.balls[i].id) {
                Some(a) => {
                    i = a;
                    n += 1;
                }
                None => break,
            }
        }
        n
    }

    fn remove_decor_of_stack(&mut self, i: usize) {
        let mut st = std::mem::take(&mut self.scratch);
        self.stack_into(self.base_of(i), &mut st);
        for &k in &st {
            self.balls[k].decor = None;
        }
        self.scratch = st;
    }

    /// Mouse button pressed on the overlay (global point)
    pub fn mouse_down(&mut self, m: (f64, f64)) {
        if !self.enabled {
            return;
        }
        let Some(bi) = self.ball_at(m) else { return };
        let bid = self.balls[bi].id;
        // Anything stacked on top of the grabbed ball tumbles off
        let mut a = self.above(bid);
        while let Some(x) = a {
            a = self.above(self.balls[x].id);
            let (vx, vy) = (self.rnd(-50.0, 50.0), self.rnd(40.0, 100.0));
            self.balls[x].drop(vx, vy);
        }
        self.remove_decor_of_stack(bi);
        let b = &mut self.balls[bi];
        b.surface = None;
        b.below = None;
        b.dragging = true;
        b.z = Z_DRAG;
        self.drag_offset = (b.x - m.0, b.y - m.1);
        self.drag = Some(bid);
        self.active = None;
        self.drag_target = m;
        self.drag_vx = 0.0;
        self.drag_vy = 0.0;
    }

    pub fn mouse_dragged(&mut self, m: (f64, f64)) {
        self.drag_target = m;
    }

    pub fn mouse_up(&mut self) {
        let Some(id) = self.drag.take() else { return };
        let Some(bi) = self.idx(id) else { return };
        self.balls[bi].dragging = false;
        if let Some(ti) = self.stack_target(bi) {
            let tid = self.balls[ti].id;
            let b = &mut self.balls[bi];
            b.below = Some(tid);
            b.vx = 0.0;
            b.vy = 0.0;
            let mut st = std::mem::take(&mut self.scratch);
            self.stack_into(self.base_of(bi), &mut st);
            for (n, &k) in st.iter().enumerate() {
                self.balls[k].z = Z_REST + n as f32 * 0.3;
            }
            if st.len() == 3 {
                // Three stacked balls become a snowman: face and scarf on the head, buttons and arms on the body
                for &k in &st {
                    self.balls[k].decor = None;
                }
                self.balls[st[1]].decor = Some(Decor::Body);
                self.balls[st[2]].decor = Some(Decor::Head);
            }
            self.scratch = st;
        } else {
            let (vx, vy) = ((self.drag_vx * 0.5).clamp(-600.0, 600.0), (self.drag_vy * 0.5).clamp(-400.0, 400.0));
            let b = &mut self.balls[bi];
            b.z = Z_REST;
            // Let go: it falls (with a bit of the throw) and lands on whatever is below
            b.drop(vx, vy);
        }
    }

    fn step_drag(&mut self, id: u32, dt: f64) {
        let (tx, ty) = (self.drag_target.0 + self.drag_offset.0, self.drag_target.1 + self.drag_offset.1);
        let Some(bi) = self.idx(id) else {
            self.drag = None;
            return;
        };
        let b = &mut self.balls[bi];
        self.drag_vx = self.drag_vx * 0.7 + (tx - b.x) / dt * 0.3;
        self.drag_vy = self.drag_vy * 0.7 + (ty - b.y) / dt * 0.3;
        b.spin -= (tx - b.x) / b.r;
        b.x = tx;
        b.y = ty;
        self.last_mouse_x = self.mouse.map(|m| m.0);
    }

    /// A ball dropped just above another ball (that isn't already a full snowman) gets stacked on it
    fn stack_target(&self, bi: usize) -> Option<usize> {
        let b = &self.balls[bi];
        let mut best = None;
        let mut best_dist = f64::MAX;
        for (ci, c) in self.balls.iter().enumerate() {
            if ci == bi || c.falling || c.dragging || c.hidden {
                continue;
            }
            if self.above(c.id).is_some() || self.stack_len(self.base_of(ci)) >= 3 {
                continue;
            }
            let dx = (b.x - c.x).abs();
            let dy = b.y - c.y;
            if !(dx < c.r * 0.9 + b.r * 0.3 && dy > 0.0 && dy < c.r + b.r + 30.0) {
                continue;
            }
            if dx < best_dist {
                best = Some(ci);
                best_dist = dx;
            }
        }
        best
    }

    // MARK: Rolling

    /// Is the mouse inside the snow band of this surface (a bit below the edge up to a bit above the snow)?
    fn mouse_over(s: &Surface, mx: f64, my: f64) -> bool {
        let f = &s.field;
        let Some(c) = f.col(mx) else { return false };
        f.visible()[c] && my >= f.top_y() - 6.0 && my <= f.surface(c) + 14.0
    }

    /// Which snow surface is the mouse hovering over? Dock first, then windows front to back, then the ground.
    fn surface_under_mouse(&self, surfaces: &SurfaceManager, mx: f64, my: f64) -> Option<i64> {
        // Hovering over a snowball counts as hovering over the snow it sits on. Without this, a big ball
        // stops rolling as soon as the cursor rises above the thin snow band, which makes pushing jerky.
        for b in &self.balls {
            if b.falling || b.dragging || b.hidden || b.below.is_some() {
                continue;
            }
            let Some(s) = b.surface.and_then(|id| surfaces.surface(id)) else { continue };
            if (mx - b.x).abs() >= b.r + 8.0 {
                continue;
            }
            let top = s.field.top_y();
            if my >= top - 6.0 && my <= top + 2.0 * b.r + 8.0 {
                return Some(s.id);
            }
        }
        if let Some(d) = surfaces.dock().filter(|d| d.on_screen()) {
            if Self::mouse_over(d, mx, my) {
                return Some(d.id);
            }
            if d.rect().contains(mx, my) {
                return None;
            }
        }
        for s in surfaces.windows() {
            if Self::mouse_over(s, mx, my) {
                return Some(s.id);
            }
            if s.rect().contains(mx, my) {
                return None; // over a window's content
            }
        }
        let g = surfaces.surface(SurfaceManager::ground_id(self.display_id))?;
        Self::mouse_over(g, mx, my).then_some(g.id)
    }

    fn update_rolling(&mut self, surfaces: &mut SurfaceManager) {
        let Some((mx, my)) = self.mouse.and_then(|m| self.on_display(m)) else {
            self.active = None;
            return;
        };
        let dx = mx - self.last_mouse_x.unwrap_or(mx);
        self.last_mouse_x = Some(mx);
        let Some(sid) = self.surface_under_mouse(surfaces, mx, my) else {
            self.active = None;
            return;
        };
        if dx.abs() <= 0.2 {
            return;
        }

        // Keep rolling the current ball, pick up a resting one under the mouse, or start a new one
        let kept = self.active.and_then(|id| self.idx(id)).filter(|&i| {
            let b = &self.balls[i];
            b.surface == Some(sid) && self.above(b.id).is_none() && (b.x - (mx - dx)).abs() < b.r + 25.0
        });
        let bi = if let Some(i) = kept {
            i
        } else if let Some(i) = self
            .balls
            .iter()
            .position(|b| !b.falling && b.surface == Some(sid) && (b.x - mx).abs() < b.r + 10.0)
        {
            if self.above(self.balls[i].id).is_some() {
                self.active = None; // don't roll the bottom of a snowman
                return;
            }
            self.active = Some(self.balls[i].id);
            i
        } else {
            let s = surfaces.surface(sid).expect("surface under mouse exists");
            match s.field.col(mx) {
                Some(c) if s.field.h()[c] > 1.5 => {
                    let spin = self.rnd(0.0, std::f64::consts::TAU);
                    let mut b = Snowball::new(self.next_id, spin);
                    self.next_id = self.next_id.wrapping_add(1).max(1);
                    b.x = mx;
                    b.rest_on(s);
                    b.y = s.field.top_y() + b.r - 1.5;
                    let id = b.id;
                    self.balls.push(b);
                    self.active = Some(id);
                    self.trim_balls();
                    match self.idx(id) {
                        Some(i) => i,
                        None => return,
                    }
                }
                _ => {
                    self.active = None;
                    return;
                }
            }
        };

        // Move the ball to the mouse, staying on the surface
        let Some(s) = surfaces.surface_mut(sid) else { return };
        let b = &self.balls[bi];
        let (lo, hi) = (s.field.min_x() + b.r, s.field.max_x() - b.r);
        let new_x = if lo < hi { mx.clamp(lo, hi) } else { b.x };
        let moved = new_x - b.x;
        if moved.abs() <= 0.01 {
            return;
        }
        let old_x = b.x;
        roll(&mut self.balls[bi], &mut s.field, new_x);
        self.push(bi, old_x, if moved > 0.0 { 1.0 } else { -1.0 }, sid, &mut s.field);
    }

    /// The moving ball pushes any ball it touches in front of it; that ball can push the next one, and so on.
    /// A ball pushed past the end of a surface falls off.
    fn push(&mut self, bi: usize, old_x: f64, dir: f64, sid: i64, field: &mut SnowField) {
        // Look for balls ahead of where the pusher *was*: after a fast mouse move it may already have
        // jumped past a ball, and that ball must still be pushed instead of being passed through.
        let mut ahead = std::mem::take(&mut self.scratch);
        ahead.clear();
        for (i, o) in self.balls.iter().enumerate() {
            if i != bi && !o.falling && !o.dragging && o.surface == Some(sid) && (o.x - old_x) * dir > 0.0 {
                ahead.push(i);
            }
        }
        let balls = &self.balls;
        ahead.sort_unstable_by(|&a, &b| {
            (balls[a].x - old_x).abs().total_cmp(&(balls[b].x - old_x).abs()).then(a.cmp(&b))
        });
        let mut pusher = bi;
        for &oi in &ahead {
            let (px, pr) = (self.balls[pusher].x, self.balls[pusher].r);
            let o = &mut self.balls[oi];
            let need = px + dir * (pr + o.r); // where o must be to just touch the pusher
            if (need - o.x) * dir <= 0.0 {
                break; // not touching: the chain stops here
            }
            let (lo, hi) = (field.min_x() + o.r, field.max_x() - o.r);
            if need < lo || need > hi {
                o.x = need;
                o.drop(dir * 140.0, 40.0); // pushed off the edge
            } else {
                roll(o, field, need);
            }
            pusher = oi;
        }
        self.scratch = ahead;
    }

    fn trim_balls(&mut self) {
        while self.balls.len() > MAX_BALLS {
            let active = self.active;
            let Some(i) = self
                .balls
                .iter()
                .position(|b| !b.falling && !b.dragging && b.decor.is_none() && Some(b.id) != active)
            else {
                break;
            };
            self.balls.remove(i);
        }
    }

    // MARK: Physics

    fn step_balls(&mut self, dt: f64, surfaces: &mut SurfaceManager, powder: &mut PowderSystem, time: f64) {
        let bounds = self.display_rect;
        let mut i = self.balls.len();
        while i > 0 {
            i -= 1;
            let mut gone = false;
            let b = self.balls[i];
            if b.falling {
                let prev_bottom = b.y - b.r;
                let b = &mut self.balls[i];
                b.decor = None;
                b.z = Z_REST;
                b.vy -= GRAVITY * dt;
                b.x += b.vx * dt;
                b.y += b.vy * dt;
                b.spin -= b.vx * dt / b.r;
                let b = *b;
                if b.vy < 0.0 {
                    if let Some(sid) = self.landing_surface(surfaces, b.x, prev_bottom, b.y - b.r) {
                        // Falling snowballs burst into a heap of snow
                        if let Some(s) = surfaces.surface_mut(sid) {
                            splat(&b, &mut s.field, powder, time);
                        }
                        gone = true;
                    }
                }
                if !gone
                    && (b.y < bounds.min_y - b.r * 2.0 || b.x < bounds.min_x - 100.0 || b.x > bounds.max_x() + 100.0)
                {
                    gone = true;
                }
            } else if b.dragging {
                // position is set by step_drag
            } else if let Some(under) = b.below.and_then(|id| self.idx(id)).map(|k| self.balls[k]) {
                if under.falling || under.dragging {
                    let (rx, ry) = (self.rnd(-40.0, 40.0), self.rnd(30.0, 80.0));
                    self.balls[i].drop(under.vx + rx, under.vy.max(0.0) + ry);
                } else {
                    let b = &mut self.balls[i];
                    b.x = under.x;
                    b.y = under.y + under.r + b.r * 0.82; // sits slightly sunk into the ball below
                    b.hidden = under.hidden;
                }
            } else if let Some(s) = b.surface.and_then(|id| surfaces.surface(id)) {
                let mut falling = false;
                if s.shed_serial() != b.shed_seen {
                    // The window was shaken hard enough to throw snow: the ball goes with it
                    self.balls[i].shed_seen = s.shed_serial();
                    if s.last_shed_fraction() > 0.3 {
                        let (rvx, rvy) = s.release_velocity();
                        let (jx, jy) = (self.rnd(-30.0, 30.0), self.rnd(20.0, 80.0));
                        self.balls[i].drop(rvx + jx, rvy + jy);
                        falling = true;
                    }
                }
                if !falling {
                    let hidden = match s.field.col(b.x) {
                        Some(c) if s.on_screen() => !s.field.visible()[c], // hidden behind a window in front
                        _ => true,
                    };
                    let b = &mut self.balls[i];
                    b.hidden = hidden;
                    b.y = s.field.top_y() + b.r - 1.5; // sits slightly sunk into the snow
                }
            } else {
                // Lost its support (window closed, ball below removed)
                self.balls[i].drop(0.0, 0.0);
            }
            if gone {
                self.balls.remove(i);
            }
        }
    }

    /// First surface a falling ball hits between two heights: the Dock, then window tops (front to back),
    /// then the bottom of the screen. Returns None if it hits nothing this frame.
    fn landing_surface(&self, surfaces: &SurfaceManager, x: f64, top: f64, bottom: f64) -> Option<i64> {
        let crosses = |s: &Surface| {
            let Some(c) = s.field.col(x) else { return false };
            if !s.field.visible()[c] {
                return false;
            }
            let y = s.field.surface(c);
            top >= y && bottom < y
        };
        if let Some(d) = surfaces.dock().filter(|d| d.on_screen() && crosses(d)) {
            return Some(d.id);
        }
        if let Some(s) = surfaces.windows().find(|s| crosses(s)) {
            return Some(s.id);
        }
        // The ground catches everything that reaches the bottom, even where a window covers it
        let g = surfaces.surface(SurfaceManager::ground_id(self.display_id))?;
        let c = g.field.col(x)?;
        (bottom < g.field.surface(c)).then_some(g.id)
    }

    // MARK: Drawing

    /// Push this display's snowballs as sprites. Hidden balls are skipped. Draw order follows the Swift
    /// z positions: resting balls, then stacks bottom to top, then the dragged ball on its own layer.
    pub fn draw(&mut self, art: &PlayArt, sink: &mut impl SpriteSink) {
        let mut order = std::mem::take(&mut self.scratch);
        order.clear();
        order.extend((0..self.balls.len()).filter(|&i| !self.balls[i].hidden));
        let balls = &self.balls;
        order.sort_unstable_by(|&a, &b| balls[a].z.total_cmp(&balls[b].z).then(a.cmp(&b)));
        const WHITE: [u8; 4] = [255; 4];
        for &i in &order {
            let b = &self.balls[i];
            let layer = if b.z >= Z_DRAG { LAYER_DRAG } else { LAYER_BALLS };
            let (x, y, d) = (b.x as f32, b.y as f32, (b.r * 2.0) as f32);
            let quad = |tex: u16, size: f32, rot: f32| Sprite {
                x, y, w: size, h: size, rot, tex, layer, _pad: 0, rgba: WHITE,
            };
            sink.push(quad(art.body, d, 0.0));
            sink.push(quad(art.specks, d, b.spin as f32));
            match b.decor {
                Some(Decor::Head) => sink.push(quad(art.head, (b.r * art::HEAD_SPAN) as f32, 0.0)),
                Some(Decor::Body) => sink.push(quad(art.torso, (b.r * art::BODY_SPAN) as f32, 0.0)),
                None => {}
            }
        }
        self.scratch = order;
    }
}

/// Roll a ball to `new_x`: it picks up snow from the columns it passes over and grows
fn roll(b: &mut Snowball, field: &mut SnowField, new_x: f64) {
    let moved = new_x - b.x;
    if moved.abs() <= 0.01 {
        return;
    }
    if b.r < MAX_RADIUS {
        let mut collected = 0.0;
        let from = b.x.min(new_x) - b.r * 0.8;
        let to = b.x.max(new_x) + b.r * 0.8;
        let frac = (0.6 * moved.abs() / (1.6 * b.r)).min(0.6);
        if let (Some(c0), Some(c1)) = (field.col(from.max(field.min_x())), field.col(to.min(field.max_x() - 0.1))) {
            for c in c0..=c1 {
                if field.visible()[c] {
                    collected += field.take(c, frac);
                }
            }
        }
        // Ball area grows by the snow area it picked up
        let area = std::f64::consts::PI * b.r * b.r + collected * SnowField::COL_W * 0.8;
        b.r = MAX_RADIUS.min((area / std::f64::consts::PI).sqrt());
    }
    b.x = new_x;
    b.spin -= moved / b.r; // roll
}

/// A falling ball bursts where it lands: its snow becomes a mound on that surface, plus a puff of powder
fn splat(b: &Snowball, field: &mut SnowField, powder: &mut PowderSystem, time: f64) {
    if let Some(c0) = field.col(b.x) {
        let snow = std::f64::consts::PI * b.r * b.r * 0.7 / SnowField::COL_W; // ball area -> total column height
        let half = ((b.r * 1.4 / SnowField::COL_W) as i64).max(2);
        let weight = |o: i64| 1.0 - o.abs() as f64 / (half + 1) as f64;
        let sum: f64 = (-half..=half).map(weight).sum();
        for o in -half..=half {
            let i = c0 as i64 + o;
            if i < 0 || i as usize >= field.count() || !field.visible()[i as usize] {
                continue;
            }
            field.add_height(i as usize, snow * weight(o) / sum);
        }
    }
    powder.burst(b.x, b.y - b.r * 0.5, b.r * 0.5, 6.0 + b.r * 2.5, b.vx * 0.2, 90.0, 110.0, i64::MIN, time);
}

#[cfg(test)]
mod tests;

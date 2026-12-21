//! Every snow surface across all displays: window tops, the Dock, and the bottom of each display.

use crate::geometry::{Rect, WindowInfo};
use crate::kinematics::{ShedResult, WindowKinematics};
use crate::powder::PowderSystem;
use crate::snow_field::SnowField;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    Window,
    Dock,
    Ground,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceState {
    /// On screen
    Present,
    /// Just left the screen; not yet known whether it was closed, minimized or moved to another Space
    Limbo,
    /// Off screen but alive (another Space); its snow is kept
    Hidden,
}

/// A place snow can pile up.
#[derive(Clone, Debug)]
pub struct Surface {
    pub id: i64,
    pub kind: SurfaceKind,
    pub field: SnowField,
    rect: Rect,
    state: SurfaceState,
    kin: WindowKinematics,
    slide_carry: f64,
    vanished_at: f64,
    frost: f64,
    shed_serial: u64,
    last_shed_fraction: f64,
    release_vx: f64,
    release_vy: f64,
}

impl Surface {
    fn new(id: i64, kind: SurfaceKind, field: SnowField, rect: Rect) -> Self {
        Self {
            id,
            kind,
            field,
            rect,
            state: SurfaceState::Present,
            kin: WindowKinematics::default(),
            slide_carry: 0.0,
            vanished_at: 0.0,
            frost: 0.0,
            shed_serial: 0,
            last_shed_fraction: 0.0,
            release_vx: 0.0,
            release_vy: 0.0,
        }
    }

    /// The window's (or Dock's) rectangle
    pub fn rect(&self) -> Rect {
        self.rect
    }
    pub fn state(&self) -> SurfaceState {
        self.state
    }
    /// How frosted the window's corners are, 0...1
    pub fn frost(&self) -> f64 {
        self.frost
    }
    /// Bumped each time the window shakes snow off; Play mode uses it to knock snowballs loose
    pub fn shed_serial(&self) -> u64 {
        self.shed_serial
    }
    pub fn last_shed_fraction(&self) -> f64 {
        self.last_shed_fraction
    }
    pub fn release_velocity(&self) -> (f64, f64) {
        (self.release_vx, self.release_vy)
    }
    pub fn kinematics(&self) -> &WindowKinematics {
        &self.kin
    }
    /// True while the surface is where the user can see it and snow can land on it
    pub fn on_screen(&self) -> bool {
        self.state == SurfaceState::Present
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Contact {
    None,
    /// Landed on a surface; the value is how much of its snow stuck (px²)
    Landed(f64),
    /// Passed behind a window
    Behind,
}

/// One connected display, in global coordinates (origin bottom-left of the primary display, y up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayInfo {
    pub id: i64,
    pub rect: Rect,
    /// A window whose top is this close to the top of the display has no visible snow line (its
    /// top edge is under the menu bar), so flakes are not spawned above it at all
    pub sky_band: f64,
}

impl DisplayInfo {
    /// With the menu bar's height unknown, a guess that covers every menu bar: 60 points
    pub const fn new(id: i64, rect: Rect) -> Self {
        Self { id, rect, sky_band: 60.0 }
    }

    /// The same display, with the height of what covers its top (the menu bar; 0 for none). Only a
    /// window that starts inside that band, or right at its edge, counts as having a hidden top. A
    /// window a little lower (a tiled window with a gap below the menu bar) shows its top edge, so
    /// snow must fall on it.
    pub fn with_top_inset(mut self, inset: f64) -> Self {
        self.sky_band = inset.max(0.0) + Self::EDGE_SLACK;
        self
    }

    /// How far below the menu bar a top edge may sit and still count as hidden
    pub const EDGE_SLACK: f64 = 4.0;
}

/// What to do with the snow of a window that has left the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VanishDecision {
    /// The window still exists somewhere (another Space): keep the snow for when it returns
    Keep,
    /// The window is gone or put away (closed, minimized, app hidden): the snow falls
    Drop,
    /// Not known yet; ask again on the next update
    Wait,
}

#[derive(Clone, Copy, Debug)]
struct SkyBlock {
    min_x: f64,
    max_x: f64,
    display: usize,
}

/// Owns every snow surface across all displays, keeps them in step with the window list, and answers
/// "what does a falling particle hit?". All coordinates are global.
///
/// Window surfaces live in a slab (`Vec<Option<Surface>>`); the on-screen order, limbo and hidden sets
/// hold slab indices, so the per-particle collision loop touches no hash map.
#[derive(Debug)]
pub struct SurfaceManager {
    displays: Vec<DisplayInfo>,
    grounds: Vec<Surface>,
    bounds: Rect,
    slab: Vec<Option<Surface>>,
    free: Vec<usize>,
    by_id: HashMap<i64, usize>,
    /// Slab indices of windows on screen, front to back
    windows: Vec<usize>,
    /// Slab indices of windows that just left the screen
    limbo: Vec<usize>,
    hidden: HashSet<usize>,
    dock: Option<Surface>,
    layout_version: u64,
    skipped_updates: u64,
    /// Corner radius given to new window surfaces
    pub corner_radius: f64,
    height_scale: f64,
    sky_blocked: Vec<SkyBlock>,
    scratch: Vec<usize>,
    seen: HashSet<i64>,
    last_infos: Vec<WindowInfo>,
    rect_scratch: Vec<Rect>,
    settling: bool,
    seed: u64,
    /// Until this time, windows that move only sideways are part of a desktop (Space) slide: their
    /// snow rides along with no shaking, sliding or shedding
    space_slide_until: f64,
    /// Height (global y) of the surface the last landing hit
    last_landing_y: f64,
}

impl SurfaceManager {
    pub const DOCK_ID: i64 = -2;
    pub const WINDOW_PILE_MAX: f64 = 16.0;
    pub const GROUND_PILE_MAX: f64 = 34.0;
    pub const DOCK_PILE_MAX: f64 = 18.0;

    pub fn ground_id(display: i64) -> i64 {
        -1000 - display
    }

    pub fn new(displays: &[DisplayInfo], seed: u64) -> Self {
        let mut m = Self {
            displays: Vec::new(),
            grounds: Vec::new(),
            bounds: Rect::default(),
            slab: Vec::new(),
            free: Vec::new(),
            by_id: HashMap::new(),
            windows: Vec::new(),
            limbo: Vec::new(),
            hidden: HashSet::new(),
            dock: None,
            layout_version: 0,
            skipped_updates: 0,
            corner_radius: 0.0,
            height_scale: 1.0,
            sky_blocked: Vec::new(),
            scratch: Vec::new(),
            seen: HashSet::new(),
            last_infos: Vec::new(),
            rect_scratch: Vec::new(),
            settling: false,
            space_slide_until: f64::NEG_INFINITY,
            last_landing_y: 0.0,
            seed,
        };
        m.set_displays(displays);
        m
    }

    /// A single display at the origin
    pub fn single(width: f64, height: f64, seed: u64) -> Self {
        Self::new(&[DisplayInfo::new(0, Rect::new(0.0, 0.0, width, height))], seed)
    }

    // Accessors

    pub fn displays(&self) -> &[DisplayInfo] {
        &self.displays
    }
    /// One per display, in the same order as `displays()`
    pub fn grounds(&self) -> &[Surface] {
        &self.grounds
    }
    pub fn ground_mut(&mut self, k: usize) -> &mut Surface {
        &mut self.grounds[k]
    }
    /// The first display's ground
    pub fn ground(&self) -> &Surface {
        &self.grounds[0]
    }
    /// Bounding box of all displays
    pub fn bounds(&self) -> Rect {
        self.bounds
    }
    pub fn dock(&self) -> Option<&Surface> {
        self.dock.as_ref()
    }
    /// Bumped when window geometry or order changes
    pub fn layout_version(&self) -> u64 {
        self.layout_version
    }
    /// Number of updates that found nothing changed and skipped all work
    pub fn skipped_updates(&self) -> u64 {
        self.skipped_updates
    }
    pub fn hidden_count(&self) -> usize {
        self.hidden.len()
    }
    pub fn window_count(&self) -> usize {
        self.windows.len()
    }
    pub fn limbo_count(&self) -> usize {
        self.limbo.len()
    }
    /// Where the last `Contact::Landed` happened: the global y of the surface line it hit (a window's
    /// top, the Dock's top or the bottom of a display) plus the height of the pile at that spot as it
    /// was just before the landing. With no pile it is the surface line itself.
    pub fn last_landing_y(&self) -> f64 {
        self.last_landing_y
    }

    #[inline(always)]
    fn at(&self, k: usize) -> &Surface {
        self.slab[k].as_ref().expect("live slab slot")
    }

    #[inline(always)]
    fn at_mut(&mut self, k: usize) -> &mut Surface {
        self.slab[k].as_mut().expect("live slab slot")
    }

    /// Window `i` on screen, front to back
    pub fn window(&self, i: usize) -> &Surface {
        self.at(self.windows[i])
    }

    /// Windows on screen, front to back
    pub fn windows(&self) -> impl Iterator<Item = &Surface> + '_ {
        self.windows.iter().map(move |&k| self.at(k))
    }

    /// Knock all the snow off every window on screen, as loose powder that falls from where it
    /// lay: what a hard shake does to one window, for all of them at once (Mission Control)
    pub fn shed_windows(&mut self, powder: &mut PowderSystem, time: f64) {
        for i in 0..self.windows.len() {
            let k = self.windows[i];
            let s = self.slab[k].as_mut().expect("live slab slot");
            if s.state == SurfaceState::Present && s.field.area() > 0.0 {
                shed(s, 1.0, 0.0, 0.0, powder, time);
                s.kin.reset();
            }
        }
    }

    /// Windows that just left the screen and are still drawn while their fate is decided
    pub fn limbo(&self) -> impl Iterator<Item = &Surface> + '_ {
        self.limbo.iter().map(move |&k| self.at(k))
    }

    pub fn surface(&self, id: i64) -> Option<&Surface> {
        if id == Self::DOCK_ID {
            return self.dock.as_ref();
        }
        if id <= -1000 {
            return self.grounds.iter().find(|g| g.id == id);
        }
        self.by_id.get(&id).map(|&k| self.at(k))
    }

    pub fn surface_mut(&mut self, id: i64) -> Option<&mut Surface> {
        if id == Self::DOCK_ID {
            return self.dock.as_mut();
        }
        if id <= -1000 {
            return self.grounds.iter_mut().find(|g| g.id == id);
        }
        let k = *self.by_id.get(&id)?;
        self.slab[k].as_mut()
    }

    /// Fraction of the built-in maximum pile heights (a user preference), applied to every pile
    pub fn height_scale(&self) -> f64 {
        self.height_scale
    }

    pub fn set_height_scale(&mut self, v: f64) {
        let old = self.height_scale;
        self.height_scale = v;
        if v == old || !(old > 0.0) {
            return;
        }
        let rescale = |s: &mut Surface| {
            let m = s.field.max_h() / old * v;
            s.field.set_max_h(m);
        };
        self.slab.iter_mut().flatten().for_each(rescale);
        self.grounds.iter_mut().for_each(rescale);
        if let Some(d) = self.dock.as_mut() {
            rescale(d);
        }
    }

    fn insert(&mut self, s: Surface) -> usize {
        let id = s.id;
        let k = if let Some(k) = self.free.pop() {
            self.slab[k] = Some(s);
            k
        } else {
            self.slab.push(Some(s));
            self.slab.len() - 1
        };
        self.by_id.insert(id, k);
        k
    }

    fn release(&mut self, k: usize) {
        if let Some(s) = self.slab[k].take() {
            self.by_id.remove(&s.id);
            self.free.push(k);
        }
    }

    // Displays

    /// Displays were connected, disconnected, resized or rearranged. Ground snow on a display that is
    /// still there is kept (remapped if its width changed); window snow is untouched.
    pub fn set_displays(&mut self, list: &[DisplayInfo]) {
        if list == self.displays.as_slice() {
            return;
        }
        let mut old: Vec<Option<Surface>> = std::mem::take(&mut self.grounds).into_iter().map(Some).collect();
        let mut new_grounds = Vec::with_capacity(list.len());
        for d in list {
            let id = Self::ground_id(d.id);
            let rect = Rect::new(d.rect.min_x, d.rect.min_y - 1.0, d.rect.width, 1.0);
            if let Some(mut g) = old.iter_mut().find(|g| g.as_ref().is_some_and(|g| g.id == id)).and_then(Option::take) {
                // Keep the snow at the same distance from the display's left edge
                g.field.move_to(d.rect.min_x, d.rect.min_y);
                if (g.field.width() - d.rect.width).abs() > 0.5 {
                    g.field.resize(d.rect.min_x, d.rect.width, |_, _, _| {});
                }
                g.rect = rect;
                new_grounds.push(g);
            } else {
                let field = SnowField::new(
                    d.rect.min_x,
                    d.rect.min_y,
                    d.rect.width,
                    Self::GROUND_PILE_MAX * self.height_scale,
                    self.seed ^ 0x6001 ^ (d.id as u64).wrapping_mul(0x9E37),
                    0.0,
                );
                new_grounds.push(Surface::new(id, SurfaceKind::Ground, field, rect));
            }
        }
        self.displays = list.to_vec();
        self.grounds = new_grounds;
        if let Some(first) = list.first() {
            let (mut min_x, mut min_y, mut max_x, mut max_y) =
                (first.rect.min_x, first.rect.min_y, first.rect.max_x(), first.rect.max_y());
            for d in &list[1..] {
                min_x = min_x.min(d.rect.min_x);
                min_y = min_y.min(d.rect.min_y);
                max_x = max_x.max(d.rect.max_x());
                max_y = max_y.max(d.rect.max_y());
            }
            self.bounds = Rect::new(min_x, min_y, max_x - min_x, max_y - min_y);
        }
        self.recompute_occlusion();
        self.layout_version += 1;
    }

    // Following the window list

    /// Bring surfaces in line with the current on-screen windows (front to back, global coordinates).
    ///
    /// - A moved window carries its snow; how much comes off depends on its velocity and acceleration.
    /// - A resized window keeps the snow that still has a surface under it.
    /// - A window that leaves the screen is held briefly, then `classify(id, seconds_since_it_left)`
    ///   decides whether its snow is kept for later or falls.
    ///
    /// When the list is identical to the previous one and nothing is still in motion, this returns
    /// immediately.
    pub fn update(&mut self, infos: &[WindowInfo], dt: f64, time: f64, powder: &mut PowderSystem,
                  mut classify: impl FnMut(i64, f64) -> VanishDecision) {
        if !self.settling && self.limbo.is_empty() && infos == self.last_infos.as_slice() {
            self.skipped_updates += 1;
            return;
        }
        self.last_infos.clear();
        self.last_infos.extend_from_slice(infos);
        self.settling = false;
        let mut changed = false;
        self.seen.clear();
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();

        // A desktop slide moves every window sideways by the same amount at once. That is not a jerk
        // of one window: snow must ride along, not fly off.
        if self.is_space_slide(infos) {
            self.space_slide_until = time + 0.5;
        }
        let space_slide = time < self.space_slide_until;

        for info in infos {
            if !self.seen.insert(info.id) {
                continue;
            }
            let r = info.rect;
            if let Some(&k) = self.by_id.get(&info.id) {
                let mut now_hidden_removed = false;
                let mut settling = false;
                {
                    let s = self.slab[k].as_mut().expect("live slab slot");
                    if s.state != SurfaceState::Present {
                        // Back from another Space, or reappeared before its fate was decided
                        now_hidden_removed = s.state == SurfaceState::Hidden;
                        s.state = SurfaceState::Present;
                        s.kin.reset();
                        s.slide_carry = 0.0;
                        if (s.rect.width - r.width).abs() <= 0.5 {
                            s.rect = r;
                        }
                        s.field.move_to(r.min_x, r.max_y());
                        changed = true;
                    }
                    let old = s.rect;
                    if (old.width - r.width).abs() > 0.5 {
                        powder.begin_batch(s.field.area());
                        let id = info.id;
                        s.field.resize(r.min_x, r.width, |x, y, area| {
                            powder.add(x, y, 0.0, area, 0.0, 10.0, 30.0, id, time);
                        });
                        powder.end_batch();
                        s.field.move_to(r.min_x, r.max_y());
                        s.kin.reset();
                        changed = true;
                    } else {
                        let dx = r.min_x - old.min_x;
                        let dy = r.max_y() - old.max_y();
                        let result = if space_slide && dy == 0.0 {
                            s.kin.reset();
                            Default::default()
                        } else {
                            s.kin.update(dx, dy, dt)
                        };
                        if dx != 0.0 || dy != 0.0 {
                            s.field.move_to(r.min_x, r.max_y());
                            changed = true;
                        }
                        apply(result, s, powder, time);
                        if s.kin.speed() > 1.0 {
                            settling = true;
                        }
                    }
                    if old != r {
                        changed = true;
                    }
                    s.rect = r;
                }
                if now_hidden_removed {
                    self.hidden.remove(&k);
                }
                if settling {
                    self.settling = true;
                }
                scratch.push(k);
            } else {
                let field = SnowField::new(
                    r.min_x,
                    r.max_y(),
                    r.width,
                    Self::WINDOW_PILE_MAX * self.height_scale,
                    self.seed ^ (info.id as u64).wrapping_mul(0x9E37_79B9),
                    self.corner_radius,
                );
                let k = self.insert(Surface::new(info.id, SurfaceKind::Window, field, r));
                scratch.push(k);
                changed = true;
            }
        }

        // Windows that were on screen last time and are not now
        for i in 0..self.windows.len() {
            let k = self.windows[i];
            let id = self.at(k).id;
            if !self.seen.contains(&id) {
                let s = self.at_mut(k);
                s.state = SurfaceState::Limbo;
                s.vanished_at = time;
                self.limbo.push(k);
                changed = true;
            }
        }
        if !self.limbo.is_empty() {
            let mut limbo = std::mem::take(&mut self.limbo);
            limbo.retain(|&k| {
                let s = self.slab[k].as_mut().expect("live slab slot");
                if s.state == SurfaceState::Present {
                    return false; // it came back
                }
                match classify(s.id, time - s.vanished_at) {
                    VanishDecision::Wait => true,
                    VanishDecision::Keep => {
                        s.state = SurfaceState::Hidden;
                        self.hidden.insert(k);
                        false
                    }
                    VanishDecision::Drop => {
                        shed(s, 1.0, 0.0, 0.0, powder, time);
                        self.release(k);
                        false
                    }
                }
            });
            self.limbo = limbo;
        }

        if !changed && scratch.len() == self.windows.len() {
            changed = scratch != self.windows;
        } else {
            changed = true;
        }
        std::mem::swap(&mut self.windows, &mut scratch);
        self.scratch = scratch;
        if changed {
            self.recompute_occlusion();
            self.layout_version += 1;
        }
    }

    /// Every window still on screen moved sideways by the same amount (at least two of them), or
    /// one did while new windows slid in from beyond the screen edge: a desktop slide
    fn is_space_slide(&self, infos: &[WindowInfo]) -> bool {
        let mut shift: Option<f64> = None;
        let mut matched = 0;
        let mut arrived = false;
        for info in infos {
            let Some(&k) = self.by_id.get(&info.id) else {
                arrived = true;
                continue;
            };
            let Some(s) = self.slab[k].as_ref() else { continue };
            if s.state != SurfaceState::Present {
                arrived = true;
                continue;
            }
            let dx = info.rect.min_x - s.rect.min_x;
            if info.rect.max_y() != s.rect.max_y() || (info.rect.width - s.rect.width).abs() > 0.5 || dx == 0.0 {
                return false;
            }
            match shift {
                None => shift = Some(dx),
                Some(d) if (d - dx).abs() <= 1.0 => {}
                Some(_) => return false,
            }
            matched += 1;
        }
        matched >= 2 || (matched == 1 && arrived)
    }

    /// Forget hidden windows that no longer exist (closed while on another Space)
    pub fn prune_hidden(&mut self, mut still_exists: impl FnMut(i64) -> bool) {
        let gone: Vec<usize> = self.hidden.iter().copied().filter(|&k| !still_exists(self.at(k).id)).collect();
        for k in gone {
            self.hidden.remove(&k);
            self.release(k);
        }
    }

    /// Tell the manager where the Dock is (`None` = hidden or unknown). Snow sits along the top edge of
    /// the rectangle, wherever the Dock is. A hidden Dock keeps its snow; a Dock that changes size keeps
    /// what still fits.
    pub fn set_dock(&mut self, rect: Option<Rect>, powder: &mut PowderSystem, time: f64) {
        let Some(r) = rect else {
            if let Some(d) = self.dock.as_mut() {
                d.state = SurfaceState::Hidden;
            }
            return;
        };
        if let Some(d) = self.dock.as_mut() {
            d.state = SurfaceState::Present;
            if (d.rect.width - r.width).abs() > 0.5 {
                powder.begin_batch(d.field.area());
                d.field.resize(r.min_x, r.width, |x, y, area| {
                    powder.add(x, y, 0.0, area, 0.0, 10.0, 30.0, Self::DOCK_ID, time);
                });
                powder.end_batch();
            }
            d.field.move_to(r.min_x, r.max_y());
            d.rect = r;
        } else {
            let field = SnowField::new(r.min_x, r.max_y(), r.width, Self::DOCK_PILE_MAX * self.height_scale,
                                       self.seed ^ 0xD0C4, 0.0);
            self.dock = Some(Surface::new(Self::DOCK_ID, SurfaceKind::Dock, field, r));
        }
    }

    // Slow processes

    /// Slumping and optional melting; call a few times a second. `melt_rate` is px of height per second.
    /// `frost_rate` is frost growth per second (0 = frost off); it should follow the weather.
    pub fn settle(&mut self, dt: f64, melt_rate: f64, frost_rate: f64) {
        let dh = melt_rate * dt;
        // With melting on, frost thaws back to a thin rim instead of covering the corner
        let frost_cap = if melt_rate > 0.0 { 0.4 } else { 1.0 };
        for i in 0..self.windows.len() {
            let k = self.windows[i];
            let s = self.at_mut(k);
            if frost_rate > 0.0 {
                s.frost = if s.frost < frost_cap {
                    frost_cap.min(s.frost + frost_rate * dt)
                } else {
                    frost_cap.max(s.frost - 0.004 * dt)
                };
            } else {
                s.frost = (s.frost - 0.02 * dt).max(0.0);
            }
            s.field.relax();
            if dh > 0.0 {
                s.field.melt(dh);
            }
        }
        if dh > 0.0 {
            for &k in &self.hidden {
                self.slab[k].as_mut().expect("live slab slot").field.melt(dh);
            }
        }
        for g in self.grounds.iter_mut().chain(self.dock.as_mut()) {
            g.field.relax();
            if dh > 0.0 {
                g.field.melt(dh);
            }
        }
    }

    /// The wind lifts a little loose snow off one pile (atmospheric event). Returns false if there was
    /// nothing worth lifting.
    pub fn blow_powder(&mut self, wind_u: f64, pick: i64, powder: &mut PowderSystem, time: f64) -> bool {
        // Candidates: windows first, then grounds; encoded as (is_ground, index)
        let mut n = 0usize;
        for &k in &self.windows {
            if self.at(k).field.area() > 150.0 {
                n += 1;
            }
        }
        let n_windows = n;
        n += self.grounds.iter().filter(|g| g.field.area() > 150.0).count();
        if n == 0 {
            return false;
        }
        let choice = (pick.unsigned_abs() as usize) % n;
        let vx = wind_u * 2.5 + if wind_u < 0.0 { -60.0 } else { 60.0 };
        let s: &mut Surface = if choice < n_windows {
            let k = *self
                .windows
                .iter()
                .filter(|&&k| self.at(k).field.area() > 150.0)
                .nth(choice)
                .expect("counted above");
            self.at_mut(k)
        } else {
            self.grounds.iter_mut().filter(|g| g.field.area() > 150.0).nth(choice - n_windows).expect("counted above")
        };
        shed(s, 0.05, vx, 25.0, powder, time);
        true
    }

    pub fn clear_all(&mut self) {
        for s in self.slab.iter_mut().flatten() {
            s.field.clear();
            s.frost = 0.0;
        }
        for g in self.grounds.iter_mut().chain(self.dock.as_mut()) {
            g.field.clear();
        }
    }

    /// Total snow lying on every surface (px²)
    pub fn total_area(&self) -> f64 {
        let mut a = self.dock.as_ref().map_or(0.0, |d| d.field.area());
        a += self.grounds.iter().map(|g| g.field.area()).sum::<f64>();
        a += self.slab.iter().flatten().map(|s| s.field.area()).sum::<f64>();
        a
    }

    // Occlusion

    /// Which columns of each pile can be seen (on some display, not covered by a window in front), and
    /// where flakes should not spawn. Works on x-intervals and only runs when the layout changed.
    fn recompute_occlusion(&mut self) {
        self.sky_blocked.clear();
        let mut rects = std::mem::take(&mut self.rect_scratch);
        rects.clear();
        rects.extend(self.windows.iter().map(|&k| self.slab[k].as_ref().expect("live slab slot").rect));
        for i in 0..self.windows.len() {
            let k = self.windows[i];
            let s = self.slab[k].as_mut().expect("live slab slot");
            let py = s.field.top_y() + 1.0;
            // Visible only where the top edge lies on a display
            s.field.set_all_visible(false);
            for d in &self.displays {
                if py > d.rect.min_y && py <= d.rect.max_y() {
                    s.field.set_visible(true, d.rect.min_x, d.rect.max_x());
                }
            }
            for r in &rects[..i] {
                if py >= r.min_y && py < r.max_y() {
                    s.field.set_visible(false, r.min_x, r.max_x());
                }
            }
            let sr = s.rect;
            for (di, d) in self.displays.iter().enumerate() {
                if sr.max_y() >= d.rect.max_y() - d.sky_band
                    && sr.min_y < d.rect.max_y()
                    && sr.max_x() > d.rect.min_x
                    && sr.min_x < d.rect.max_x()
                {
                    self.sky_blocked.push(SkyBlock { min_x: sr.min_x, max_x: sr.max_x(), display: di });
                }
            }
        }
        for (di, g) in self.grounds.iter_mut().enumerate() {
            let py = self.displays[di].rect.min_y + 1.0;
            g.field.set_all_visible(true);
            for r in &rects {
                if r.min_y <= py && r.max_y() > py {
                    g.field.set_visible(false, r.min_x, r.max_x());
                }
            }
        }
        self.rect_scratch = rects;
    }

    /// True if a flake spawned above display `display` at `x` would land straight away on snow nobody can see
    #[inline(always)]
    pub fn is_sky_blocked(&self, x: f64, display: usize) -> bool {
        self.sky_blocked.iter().any(|b| b.display == display && x >= b.min_x && x < b.max_x)
    }

    // Collision

    /// What a particle hits when it falls from `prev_y` to `y` at `x`.
    ///
    /// Order: the Dock (always in front), then window tops front to back, then the ground of display
    /// `display` (`None` = whichever display the particle is over). With `cull`, a particle inside a
    /// window's rectangle is reported as `Behind`. `ignore` names one surface the particle cannot land
    /// on (the one it just came off); pass `i64::MIN` for none.
    #[allow(clippy::too_many_arguments)]
    pub fn contact(&mut self, x: f64, prev_y: f64, y: f64, area: f64, hit_windows: bool, cull: bool, ignore: i64,
                   dock_gain: f64, display: Option<usize>) -> Contact {
        if let Some(d) = self.dock.as_mut() {
            if d.state == SurfaceState::Present && d.id != ignore && x >= d.field.min_x() && x < d.field.max_x() {
                if let Some(c) = d.field.col(x) {
                    let s = d.field.surface(c);
                    if prev_y >= s && y < s {
                        self.last_landing_y = s;
                        return Contact::Landed(d.field.deposit(x, area * dock_gain));
                    }
                }
            }
        }
        if hit_windows || cull {
            for i in 0..self.windows.len() {
                let k = self.windows[i];
                let s = self.slab[k].as_mut().expect("live slab slot");
                let min_x = s.field.min_x();
                if x < min_x || x >= min_x + s.field.width() {
                    continue;
                }
                let top = s.field.top_y();
                if hit_windows && s.id != ignore && prev_y >= top - s.field.corner_radius && y < top + s.field.max_h() {
                    if let Some(c) = s.field.col(x) {
                        if s.field.visible()[c] {
                            let surf = s.field.surface(c);
                            if prev_y >= surf && y < surf {
                                self.last_landing_y = surf;
                                return Contact::Landed(s.field.deposit(x, area));
                            }
                        }
                    }
                }
                if cull && s.rect.contains(x, y) {
                    return Contact::Behind;
                }
            }
        }
        let k = match display {
            Some(k) => Some(k),
            None => {
                let mut best: Option<usize> = None;
                for (i, d) in self.displays.iter().enumerate() {
                    if x >= d.rect.min_x && x < d.rect.max_x() && prev_y >= d.rect.min_y {
                        // Of the displays under this x, the one whose floor is nearest below the particle
                        if best.is_none_or(|b| d.rect.min_y > self.displays[b].rect.min_y) {
                            best = Some(i);
                        }
                    }
                }
                best
            }
        };
        if let Some(k) = k {
            if let Some(g) = self.grounds.get_mut(k) {
                if let Some(c) = g.field.col(x) {
                    if y < g.field.surface(c) {
                        self.last_landing_y = g.field.surface(c);
                        let stuck = if g.field.visible()[c] { g.field.deposit(x, area) } else { 0.0 };
                        return Contact::Landed(stuck);
                    }
                }
            }
        }
        Contact::None
    }
}

fn apply(result: ShedResult, s: &mut Surface, powder: &mut PowderSystem, time: f64) {
    if result.slide != 0.0 {
        s.slide_carry += result.slide;
        let cols = (s.slide_carry / SnowField::COL_W).trunc() as i64;
        if cols != 0 {
            s.slide_carry -= cols as f64 * SnowField::COL_W;
            let id = s.id;
            let vx = s.kin.prev_vx() * 0.5;
            s.field.slide(cols, result.slide_fraction, |x, y, area| {
                powder.burst(x, y, 0.0, area, vx, 15.0, 45.0, id, time);
            });
        }
    }
    if result.fraction > 0.0005 {
        let (vx, vy) = (s.kin.prev_vx() * 0.6, s.kin.prev_vy() * 0.6);
        shed(s, result.fraction, vx, vy, powder, time);
    }
}

fn shed(s: &mut Surface, fraction: f64, vx: f64, vy: f64, powder: &mut PowderSystem, time: f64) {
    if fraction > 0.3 {
        s.frost *= 0.5; // a good shake cracks the frost off too
    }
    if fraction > 0.02 {
        s.shed_serial += 1;
        s.last_shed_fraction = fraction;
        s.release_vx = vx;
        s.release_vy = vy;
    }
    let spread = 70.0 + (vx.hypot(vy) * 0.25).min(260.0);
    powder.begin_batch(s.field.area() * fraction);
    let id = s.id;
    s.field.shed(fraction, |x, base_y, height_before, area, visible| {
        // Snow hidden behind another window comes off without a visible cloud
        if visible {
            powder.add(x, base_y, height_before, area, vx, vy + 12.0, spread, id, time);
        }
    });
    powder.end_batch();
}

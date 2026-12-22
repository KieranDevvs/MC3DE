//! The light trails (pool DAT_00614640, city.md "Light trails", W-04): the lights of prop types with `hasleds`
//! (+0x98) leave screen-space streaks behind them. The pool (0x4460 bytes, FUN_001D0068 → FUN_001CFD88) holds 32
//! trails of 32 ring points; a drawn prop's visible light takes one (FUN_0038D9C0) and queues its position every
//! update, the update (FUN_001D0190) fades the points, and the view draw (FUN_001D0420, `mc3_render::trails`) turns
//! each queued position into a new head point and draws each busy trail as one strip.

use glam::{Mat4, Vec3};
use mc3_assets::prop::PlacedLight;
use mc3_render::trails::{Sample, StripVertex, TrailDraw, LED_SIZE, POINTS, TRAILS};
use std::collections::HashMap;

/// Pool +0x00..+0x1C: the rate factors FUN_001D0190 builds each trail's from. The third, +0x08, is `speed_rate`'s.
const RATES: [f32; 8] = [1.0, 2.331, 1.0, 1.0, 1.0, 1.0, 0.8, 1.0];
/// FUN_005124B8 in the front end and the garage (app states 7 and 5): the trails go five times as fast.
pub const FRONT_END_RATE: f32 = 5.0;

/// FUN_005124B8: pool +0x08 for the only local player: 2 − r² with r the car's speed over 140 mph (0..1), so the
/// trails last longer the faster it goes; three times that while Zone is active.
pub fn speed_rate(speed: f32, zone: bool) -> f32 {
    let r = (speed * 2.237 / 140.0).clamp(0.0, 1.0);
    (2.0 - r * r) * if zone { 3.0 } else { 1.0 }
}
/// Pool +0x24 / +0x28: the screen step (|Δ ndc x|) over which a new point's alpha fades out.
const STEP_FADE: (f32, f32) = (0.02, 0.223);
/// Pool +0x2C / +0x30: the depth fade (also each trail's +0x10 / +0x14), and +0x30 the range of FUN_0038D9C0.
const DEPTH_FADE: (f32, f32) = (20.0, 115.0);
pub const RANGE: f32 = 115.0;
/// FUN_001D2000: a channel below 3 / 255 is zero.
const FLOOR: f32 = 0.011_764_706;
/// FUN_001D0EA0's clamp of the projected point (beyond it the trail breaks).
const EDGE: f32 = 0.99;
/// The PS2 frame (camera DAT_0070E50C +0x174 / +0x178, DAT_0070E510 / DAT_0070E514).
const FRAME: (f32, f32) = (512.0, 448.0);
/// FUN_001D0878's half width of the strip along a point's side vector.
const HALF_WIDTH: f32 = 0.025;

/// A ring point (0x2C bytes): +0x00 rgba, +0x10 / +0x14 the screen position, +0x18 the depth (−clip z), +0x1C the side
/// vector, +0x28 the break flag.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    rgba: [f32; 4],
    ndc: [f32; 2],
    depth: f32,
    side: Vec3,
    broken: bool,
}

/// A trail (0x220 bytes, FUN_001D0638).
#[derive(Clone, Debug, PartialEq)]
struct Trail {
    /// +0x00..+0x0C: the fade per second of each channel.
    rates: [f32; 4],
    /// +0x10 / +0x14.
    fade: (f32, f32),
    /// +0x1C / +0x20: the column and row in the `led` target (0, 2 · i).
    column: f32,
    row: f32,
    points: [Point; POINTS],
    /// +0x38 the head (the next point written), +0x3C the live count (FUN_001D2000).
    head: usize,
    live: i32,
    /// +0x40: the distance the marked point moves along the direction to the camera, negated (−1 while taken).
    pull: f32,
    /// +0x5C..+0x64 the colour, +0x68 the alpha.
    color: [f32; 3],
    alpha: f32,
    /// +0x70: the next point breaks the strip.
    broken: bool,
    /// +0x78 / +0x1F8 / +0x218: the queued positions and their flags (at most +0x34 − 1).
    queue: Vec<(Vec3, bool)>,
}

impl Trail {
    /// FUN_001D0638, then FUN_001CFD88's column / row and FUN_001D21E0.
    fn new(i: usize) -> Trail {
        let point = Point { rgba: [0.0; 4], ndc: [0.0; 2], depth: 0.0, side: Vec3::X, broken: false };
        let mut t = Trail {
            rates: [4.0; 4],
            fade: (30.0, 60.0),
            column: 0.0,
            row: (2 * i) as f32,
            points: [point; POINTS],
            head: 0,
            live: 0,
            pull: 0.0,
            color: [1.0, 1.0, 0.6],
            alpha: 1.0,
            broken: true,
            queue: Vec::new(),
        };
        t.reset();
        t
    }

    /// FUN_001D21E0: every point (r, g, b, a) = (0, 1, 1, 0), the queue emptied, the next point a break.
    fn reset(&mut self) {
        for p in &mut self.points {
            p.rgba = [0.0, 1.0, 1.0, 0.0];
        }
        self.queue.clear();
        self.broken = true;
    }

    /// FUN_001D2000: each point's channels fall by rate · dt (to 0 below 3 / 255), counting the live points (alpha
    /// kept and no break); a camera cut (the player camera's +0x6C → +0x5C) resets the trail instead.
    fn fade_points(&mut self, dt: f32, cut: bool) {
        self.live = 0;
        if cut {
            self.reset();
            return;
        }
        for p in &mut self.points {
            for (c, r) in p.rgba.iter_mut().zip(self.rates) {
                *c -= r * dt;
                if *c < FLOOR {
                    *c = 0.0;
                }
            }
            if p.rgba[3] != 0.0 && !p.broken {
                self.live += 1;
            }
        }
    }

    /// FUN_001D0E48: queue a position while fewer than +0x34 − 1 are.
    fn push(&mut self, p: Vec3, flag: bool) {
        if self.queue.len() < POINTS - 1 {
            self.queue.push((p, flag));
        }
    }

    fn previous(&self) -> &Point {
        &self.points[(self.head + POINTS - 1) % POINTS]
    }
}

/// The camera a draw projects with.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub view_proj: Mat4,
    pub eye: Vec3,
    /// The camera's near / far planes (the PS2 projection's clip z, FUN_005311F0).
    pub near: f32,
    pub far: f32,
}

impl View {
    /// The GL projection's clip z at view depth `w` (FUN_005311F0: −(f + n) / (f − n) · z − 2 f n / (f − n), z = −w).
    fn clip_z(&self, w: f32) -> f32 {
        let (n, f) = (self.near, self.far);
        ((f + n) * w - 2.0 * f * n) / (f - n)
    }
}

/// The pool, the prop manager's list of props with trails (DAT_00617F68 +0x0C, 32 slots) and each light's trail
/// (the class vt+0x30 / vt+0x58), by (prop, light).
#[derive(Clone, Debug)]
pub struct Pool {
    trails: Vec<Trail>,
    busy: [bool; TRAILS],
    /// +0x34: the `led` target is cleared at the next draw.
    clear: bool,
    /// DAT_00694700 (FUN_001D02D0).
    table: [f32; 256],
    slots: [Option<usize>; 32],
    owners: HashMap<(usize, usize), usize>,
}

impl Default for Pool {
    fn default() -> Pool {
        Pool::new()
    }
}

/// FUN_001D02D0: entry i of x = i / 255 is the sum of exp(−((x + c) · a)²) · b over (a, b, c) = (5.287, 1, −0.991)
/// and (1.847, 0.21, −0.76) (DAT_00614648.. / DAT_00614650.. / DAT_00614658..), clamped to 0..1 after each term;
/// entry 0 is 0.
fn alpha_table() -> [f32; 256] {
    let terms = [(5.287f32, 1.0f32, -0.991f32), (1.847, 0.21, -0.76)];
    let mut t = [0.0; 256];
    for (i, e) in t.iter_mut().enumerate().skip(1) {
        let x = (i as f32 / 255.0).abs();
        let mut v = 0.0f32;
        for (a, b, c) in terms {
            let s = (x + c) * a;
            v += 1.0 / (s * s).exp() * b;
            v = v.min(1.0).max(0.0);
        }
        *e = v;
    }
    t
}

/// A colour channel as a byte: (int)(c · 255) & 0xFF.
fn byte(c: f32) -> u32 {
    ((c * 255.0) as i32 & 0xFF) as u32
}

impl Pool {
    /// FUN_001CFD88: the 32 trails reset, the target cleared at the first draw, the alpha table built.
    pub fn new() -> Pool {
        Pool { trails: (0..TRAILS).map(Trail::new).collect(), busy: [false; TRAILS], clear: true, table: alpha_table(), slots: [None; 32], owners: HashMap::new() }
    }

    /// FUN_001D0288 (the level reset at 0x1A3CC8): the target cleared again and every trail reset.
    pub fn level_reset(&mut self) {
        self.clear = true;
        for t in &mut self.trails {
            t.reset();
        }
    }

    /// FUN_001D00D8: the first free trail, marked busy and reset.
    fn take(&mut self) -> Option<usize> {
        let i = self.busy.iter().position(|b| !b)?;
        self.busy[i] = true;
        self.trails[i].reset();
        Some(i)
    }

    /// FUN_001D0140.
    fn release(&mut self, i: usize) {
        self.busy[i] = false;
        self.trails[i].reset();
    }

    /// FUN_0038ECC0 / FUN_0038D8C0: every light trail of prop `k` released (+0x40 = 0, vt+0x58(i, 0)).
    fn release_prop(&mut self, k: usize) {
        let mine: Vec<(usize, usize)> = self.owners.keys().filter(|o| o.0 == k).copied().collect();
        for o in mine {
            if let Some(i) = self.owners.remove(&o) {
                self.trails[i].pull = 0.0;
                self.release(i);
            }
        }
    }

    /// FUN_00392190's sweep before the walks: a listed prop whose trails are all dead (FUN_0038EC30: no live count)
    /// and that the last collection did not keep (FUN_0038CE88 over the four views' lists) has its trails released
    /// and leaves the list.
    pub fn sweep(&mut self, collected: impl Fn(usize) -> bool) {
        for s in 0..self.slots.len() {
            let Some(k) = self.slots[s] else { continue };
            let live = self.owners.iter().any(|(o, &i)| o.0 == k && 0 < self.trails[i].live);
            if !live && !collected(k) {
                self.release_prop(k);
                self.slots[s] = None;
            }
        }
    }

    /// FUN_0038D9C0's trail part for prop `k` (a type with lights and `hasleds`) at `position` (vt+0x0C), its frame
    /// `rows`: beyond 115 m of the camera every light's trail is released; else each light with flags bits 3 (its
    /// glow queued last frame) and 0 has its point P = the definition's +0x18 through the frame, raised by
    /// `flare_offset` (+0xA0). Without a trail, when the 0.5 m sphere at P is in the view (FUN_0039C9C0) at |depth| <
    /// 115 and not occluded (FUN_0039E8E0), the prop is listed (FUN_00392568) and a trail taken with the light's
    /// `flare_color` and +0x40 = −1; with a trail whose live count is 0, it is released when the sphere leaves the
    /// view or is occluded. Then P is queued.
    #[allow(clippy::too_many_arguments)]
    pub fn prop(&mut self, k: usize, lights: &[PlacedLight], rows: [Vec3; 4], position: Vec3, eye: Vec3, depth: &dyn Fn(Vec3, f32) -> Option<f32>, occluded: &dyn Fn(Vec3, f32) -> bool) {
        if RANGE * RANGE <= position.distance_squared(eye) {
            self.release_prop(k);
            return;
        }
        let [x, y, z, o] = rows;
        for (j, l) in lights.iter().enumerate() {
            if l.flags & 8 == 0 || l.flags & 1 == 0 {
                continue;
            }
            let d = l.def.position;
            let p = x * d.x + y * d.y + z * d.z + o + Vec3::new(0.0, l.def.flare_offset, 0.0);
            let mut flag = false;
            let trail = match self.owners.get(&(k, j)).copied() {
                None => {
                    let seen = depth(p, 0.5).is_some_and(|w| w.abs() < RANGE) && !occluded(p, 0.5);
                    if !seen {
                        continue;
                    }
                    if let Some(s) = self.slots.iter_mut().find(|s| s.is_none()) {
                        *s = Some(k);
                    }
                    let Some(i) = self.take() else { continue };
                    self.owners.insert((k, j), i);
                    let t = &mut self.trails[i];
                    let c = l.def.flare_color;
                    t.color = [c.x, c.y, c.z];
                    t.pull = -1.0;
                    t.alpha = c.w;
                    i
                }
                Some(i) => {
                    if self.trails[i].live == 0 && (depth(p, 0.5).is_none() || occluded(p, 0.5)) {
                        self.release(i);
                        self.owners.remove(&(k, j));
                        flag = true;
                    }
                    i
                }
            };
            // A released trail still gets the point (flagged); its queue is emptied when it is taken again.
            self.trails[trail].push(p, flag);
        }
    }

    /// FUN_001D0190 (App_UpdateWorld, after the props): each trail's rates (pool +0x10..+0x1C × +0x04 · +0x08), alpha
    /// (+0x00 · +0x0C) and depth fade (+0x2C / +0x30), then each busy one's FUN_001D2000 with dt = DAT_00618E54.
    pub fn update(&mut self, dt: f32, cut: bool, rate: f32) {
        let r = RATES[1] * rate;
        for (i, t) in self.trails.iter_mut().enumerate() {
            t.rates = [RATES[4] * r, RATES[5] * r, RATES[6] * r, RATES[7] * r];
            t.alpha = RATES[0] * RATES[3];
            t.fade = DEPTH_FADE;
            if self.busy[i] {
                t.fade_points(dt, cut);
            }
        }
    }

    /// FUN_001D0420 for one view: the busy trails' queued points (FUN_001D0EA0), then their strips (FUN_001D0878).
    pub fn draw(&mut self, v: &View) -> TrailDraw {
        let mut out = TrailDraw { clear: std::mem::take(&mut self.clear), ..Default::default() };
        for i in 0..TRAILS {
            if !self.busy[i] {
                continue;
            }
            let t = &mut self.trails[i];
            for (p, flag) in std::mem::take(&mut t.queue) {
                if let Some(s) = head_point(t, v, p, flag) {
                    out.samples.push(s);
                }
            }
            out.strips.push(strip(t, &self.table));
        }
        out
    }
}

/// FUN_001D0EA0: queued position `p` projected; off screen (w < 0 or |ndc| > 0.99, clamped) the trail breaks. When it
/// moved more than a pixel from the last head: the copy of the mark at the point moved 1 m toward the camera, and the
/// new head point (screen position, depth −clip z, the side vector from the step, the trail's colour and its alpha
/// faded by the screen step; zero after a break or for a flagged position).
fn head_point(t: &mut Trail, v: &View, p: Vec3, flag: bool) -> Option<Sample> {
    let c = v.view_proj * p.extend(1.0);
    let behind = c.w < 0.0;
    let w = c.w.abs();
    let (x, y) = (c.x / w, c.y / w);
    let clipped = behind || !(-EDGE..=EDGE).contains(&x) || !(-EDGE..=EDGE).contains(&y);
    let (x, y) = (x.clamp(-EDGE, EDGE), y.clamp(-EDGE, EDGE));
    if clipped {
        t.broken = true;
    }
    let prev = *t.previous();
    if (x - prev.ndc[0]).abs() <= 2.0 / FRAME.0 && (y - prev.ndc[1]).abs() <= 2.0 / FRAME.1 {
        return None;
    }
    // The marked point: P moved toward the camera by −(+0x40).
    let to_eye = (v.eye - p).normalize_or_zero();
    let marked = p + to_eye * -t.pull;
    let m = v.view_proj * marked.extend(1.0);
    let sample = Sample {
        texel: [t.head as u32 + t.column as u32, t.row as u32],
        pixel: [((x * 0.5 + 0.5) * FRAME.0) as i32, ((1.0 - (y * 0.5 + 0.5)) * FRAME.1) as i32],
        depth: m.z / m.w,
        marked: !clipped,
    };
    let depth = -v.clip_z(c.w);
    let step = Vec3::new(x - prev.ndc[0], y - prev.ndc[1], depth - prev.depth).normalize_or_zero();
    let n = Vec3::new(x, y, depth - 10.0).normalize_or_zero();
    let mut side = step.cross(n).normalize_or_zero();
    if side.y < 0.0 {
        side = -side;
    }
    let point = &mut t.points[t.head];
    point.ndc = [x, y];
    point.depth = depth;
    point.side = side;
    if !t.broken {
        let f = (((x - prev.ndc[0]).abs() - STEP_FADE.0) / (STEP_FADE.1 - STEP_FADE.0)).min(1.0).max(0.0);
        point.rgba = [t.color[0], t.color[1], t.color[2], t.alpha * (1.0 - f)];
        point.broken = false;
    } else {
        t.broken = false;
        point.rgba = [0.0; 4];
        point.broken = true;
    }
    if flag {
        point.rgba = [0.0; 4];
    }
    t.head = (t.head + 1) % POINTS;
    Some(sample)
}

/// FUN_001D0878's strip: 2 · 32 vertices around the ring from the head (the oldest point), ± 0.025 · the side
/// vector, the colour's RGB halved and its alpha DAT_00694700[a] · (1 − clamp((depth − 20) / 95)), UV (k + column +
/// ½, row + 1.5 / row − ½) over the 64 × 64 target.
fn strip(t: &Trail, table: &[f32; 256]) -> [StripVertex; 2 * POINTS] {
    let size = LED_SIZE as f32;
    let mut out = [StripVertex::default(); 2 * POINTS];
    for k in 0..POINTS {
        let idx = (t.head + k) % POINTS;
        let p = &t.points[idx];
        let u = (t.column + idx as f32 + 0.5) / size;
        let fade = ((-p.depth - t.fade.0) / (t.fade.1 - t.fade.0)).min(1.0).max(0.0);
        let a = ((table[byte(p.rgba[3]) as usize] * (1.0 - fade) * 255.0) as i32 & 0xFF) as u32;
        let rgb = |c: f32| ((byte(c) & 0xFE) >> 1) as f32 / 128.0;
        let color = [rgb(p.rgba[0]), rgb(p.rgba[1]), rgb(p.rgba[2]), ((a + 1) >> 1) as f32 / 128.0];
        let s = p.side * HALF_WIDTH;
        out[2 * k] = StripVertex { ndc: [p.ndc[0] + s.x, p.ndc[1] + s.y, p.depth + s.z], uv: [u, (t.row + 1.5) / size], color };
        out[2 * k + 1] = StripVertex { ndc: [p.ndc[0] - s.x, p.ndc[1] - s.y, p.depth - s.z], uv: [u, (t.row - 0.5) / size], color };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;
    use mc3_assets::prop::LightDef;

    fn view() -> View {
        let proj = crate::camera::perspective_rh(1.0, 512.0 / 448.0, 0.5, 600.0);
        View { view_proj: proj, eye: Vec3::ZERO, near: 0.5, far: 600.0 }
    }

    fn light(flags: u8) -> PlacedLight {
        let def = LightDef {
            kind: 1,
            intensity: 50.0,
            range: 20.0,
            position: Vec3::new(0.0, 5.0, 0.0),
            direction: Vec3::Z,
            color: Vec4::ONE,
            glow_color: Vec4::ONE,
            cone_color: Vec4::ONE,
            flare_color: Vec4::new(1.0, 0.5, 0.25, 0.75),
            reflection_color: Vec4::ONE,
            draw_glow: true,
            draw_cone: false,
            draw_flare: true,
            decay_rate: 100.0,
            spot_angle: 180.0,
            spot_dropoff: 1.0,
            glow_offset: 0.0,
            cone_size: 0.0,
            cone_intensity: 0.0,
            cone_offset: 0.0,
            flare_offset: 0.5,
            flare_size: 2.0,
            flags: 0,
        };
        PlacedLight { position: Vec3::ZERO, direction: Vec3::Z, cell: 0, flags, def }
    }

    const ROWS: [Vec3; 4] = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(0.0, 0.0, -30.0)];

    #[test]
    fn alpha_table_peaks_near_full_alpha() {
        let t = alpha_table();
        assert_eq!(t[0], 0.0);
        // x = 0.991 · 255 ≈ 253: the first term is 1, clamped.
        assert_eq!(t[253], 1.0);
        // x = 0.5: exp(−(5.287 · 0.491)²) + 0.21 · exp(−(1.847 · 0.26)²).
        let x = 127.0f32 / 255.0;
        let want = (-(5.287f32 * (x - 0.991)).powi(2)).exp() + 0.21 * (-(1.847f32 * (x - 0.76)).powi(2)).exp();
        assert!((t[127] - want).abs() < 1e-5, "{} {want}", t[127]);
    }

    #[test]
    fn a_seen_light_takes_a_trail_and_queues_its_point() {
        let mut pool = Pool::new();
        let lights = [light(1 | 8), light(1)];
        pool.prop(3, &lights, ROWS, ROWS[3], Vec3::ZERO, &|p, _| Some(-p.z), &|_, _| false);
        // Only the light whose glow was queued (bit 3).
        assert_eq!(pool.owners.len(), 1);
        let i = pool.owners[&(3, 0)];
        assert!(pool.busy[i]);
        assert_eq!(pool.slots[0], Some(3));
        let t = &pool.trails[i];
        assert_eq!((t.color, t.alpha, t.pull), ([1.0, 0.5, 0.25], 0.75, -1.0));
        assert_eq!(t.queue, vec![(Vec3::new(0.0, 5.5, -30.0), false)]);
        // Beyond 115 m every trail is released.
        pool.prop(3, &lights, ROWS, Vec3::new(0.0, 0.0, -200.0), Vec3::ZERO, &|p, _| Some(-p.z), &|_, _| false);
        assert!(pool.owners.is_empty() && !pool.busy[i]);
    }

    #[test]
    fn the_update_fades_and_counts_live_points() {
        let mut pool = Pool::new();
        pool.prop(0, &[light(9)], ROWS, ROWS[3], Vec3::ZERO, &|p, _| Some(-p.z), &|_, _| false);
        let i = pool.owners[&(0, 0)];
        let v = view();
        // The first point after a take breaks (rgba 0); the second moved more than a pixel keeps the colour.
        pool.draw(&v);
        pool.trails[i].push(Vec3::new(0.5, 5.5, -30.0), false);
        let d = pool.draw(&v);
        assert_eq!(d.samples.len(), 1);
        let p = pool.trails[i].points[1];
        assert_eq!(&p.rgba[..3], &[1.0, 0.5, 0.25]);
        assert!(!p.broken && 0.0 < p.rgba[3]);
        pool.update(0.1, false, 1.0);
        let t = &pool.trails[i];
        assert_eq!(t.live, 1);
        assert!((t.points[1].rgba[0] - (1.0 - 0.2331)).abs() < 1e-6);
        assert!((t.points[1].rgba[2] - (0.25 - 0.8 * 0.2331)).abs() < 1e-6);
        // A camera cut resets the trail.
        pool.update(0.1, true, 1.0);
        assert_eq!((pool.trails[i].live, pool.trails[i].points[1].rgba), (0, [0.0, 1.0, 1.0, 0.0]));
    }

    #[test]
    fn head_points_need_a_pixel_of_movement_and_break_off_screen() {
        let mut t = Trail::new(5);
        let v = view();
        t.color = [1.0; 3];
        // The reset points sit at the screen centre: a point there moved less than a pixel.
        assert!(head_point(&mut t, &v, Vec3::new(0.0, 0.0, -30.0), false).is_none());
        // x = 2 / 30 · 1.6016 = 0.1068 → pixel int(0.5534 · 512) = 283.
        let s = head_point(&mut t, &v, Vec3::new(2.0, 0.0, -30.0), false).unwrap();
        assert_eq!((s.texel, s.pixel, s.marked), ([0, 10], [283, 224], true));
        assert!(t.points[0].broken, "the first point after a reset");
        assert!(head_point(&mut t, &v, Vec3::new(2.001, 0.0, -30.0), false).is_none());
        let s = head_point(&mut t, &v, Vec3::new(2.2, 0.0, -30.0), false).unwrap();
        assert_eq!(s.texel, [1, 10]);
        assert!(!t.points[1].broken && t.points[1].rgba[3] == 1.0, "a step under 0.02 ndc keeps the alpha");
        // Behind the camera: clamped, unmarked, a break.
        let s = head_point(&mut t, &v, Vec3::new(-2.2, 0.0, 30.0), false).unwrap();
        assert!(!s.marked && t.points[2].broken && t.points[2].rgba == [0.0; 4]);
        // The depth is −clip z: about −(d − 1) at d = 30 with near 0.5.
        assert!((t.points[1].depth + v.clip_z(30.0)).abs() < 1e-3 && (t.points[1].depth + 29.0).abs() < 0.1);
    }

    #[test]
    fn strips_start_at_the_oldest_point() {
        let mut t = Trail::new(1);
        t.head = 30;
        t.points[30].rgba = [1.0, 1.0, 1.0, 1.0];
        t.points[30].depth = -10.0;
        t.points[30].side = Vec3::Y;
        let s = strip(&t, &alpha_table());
        // Ring index 30 first: u = 30.5 / 64, v = (2 + 1.5) / 64 and (2 − 0.5) / 64.
        assert_eq!((s[0].uv, s[1].uv), ([30.5 / 64.0, 3.5 / 64.0], [30.5 / 64.0, 1.5 / 64.0]));
        assert_eq!((s[0].ndc, s[1].ndc), ([0.0, 0.025, -10.0], [0.0, -0.025, -10.0]));
        // RGB 255 → 0xFE >> 1 = 127; alpha table[255] = 1 → 255 → (255 + 1) >> 1 = 128.
        assert_eq!(s[0].color, [127.0 / 128.0, 127.0 / 128.0, 127.0 / 128.0, 1.0]);
        // Then index 31 and 0 (reset: alpha 0).
        assert_eq!(s[4].uv[0], 0.5 / 64.0);
        assert_eq!(s[4].color[3], 0.0);
    }
}

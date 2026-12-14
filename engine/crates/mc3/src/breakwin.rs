//! The breakable windows (the manager DAT_006145F8, FUN_001C2D70; docs/formats/city.md "Breakable windows"): a prop
//! type with a window definition (+0x60; on the disc only `a_prop_breakwin_02x`, which has no mesh) gets a window
//! object per placed instance (FUN_0038B8A8 → FUN_001C2E98 / FUN_001C3198). Unbroken, the pane is drawn as a
//! textured quad (FUN_001C4E70); the prop's activation (FUN_00388FB0) gives the object the impact point and velocity
//! in the window's frame and shatters it into 168 shards (FUN_001C3290) in one of four slots, which fly for 3 s, while
//! the manager's emitter (`tune/vehicle/ambientWindowGlass`, 96, `fx_ambient_glass`) bursts glass (FUN_001C64B0).

use crate::particles::Emitter;
use crate::props::{WindowHit, since_activation};
use crate::sound::GameRand;
use glam::Vec3;
use mc3_assets::prop::{PlacedWindow, WindowDef};

/// A matrix as row vectors x, y, z and the origin (p' = x·r₀ + y·r₁ + z·r₂ + r₃).
pub type Rows = [Vec3; 4];

fn through(m: &Rows, p: Vec3) -> Vec3 {
    m[0] * p.x + m[1] * p.y + m[2] * p.z + m[3]
}

fn turn(m: &Rows, v: Vec3) -> Vec3 {
    m[0] * v.x + m[1] * v.y + m[2] * v.z
}

/// FUN_0023E2B8(out, a, b): `a` then `b`.
fn compose(a: &Rows, b: &Rows) -> Rows {
    [turn(b, a[0]), turn(b, a[1]), turn(b, a[2]), through(b, a[3])]
}

/// The shard slots (DAT_006145FC, round robin) and the shards per shatter (4 edges · 6 rings · 7 steps).
pub const SLOTS: usize = 4;
pub const SHARDS: usize = 168;

/// FUN_001C2FC0's alpha reference (FUN_0052EEE0(100), on the GS's 0..128 alpha scale).
pub const ALPHA_REF: f32 = 100.0 / 128.0;

/// One shard record (0x6C bytes at DAT_00679E28 + slot · 0x46E0 + i · 0x6C): its centre (+0x00), its corners P₀, Q₀,
/// P₁, Q₁ less the centre (+0x18 / +0x24 / +0x30 / +0x3C) and their uv (+0x48..+0x64).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shard {
    pub centre: Vec3,
    pub corners: [Vec3; 4],
    pub uv: [[f32; 2]; 4],
}

/// A window object (0x60 bytes).
#[derive(Clone, Debug)]
pub struct Window {
    /// The prop's (class, index): the physics bodies' key.
    pub key: (u32, u32),
    /// +0x00..+0x2C: the prop's matrix at the fixup with its origin raised 1.5 m (FUN_001C3198).
    pub rows: Rows,
    /// +0x30: the shard slot of its last shatter.
    slot: usize,
    /// +0x34: its colour (FUN_001C66B8: 0x807F7F7F, ABGR on the GS's 0..128 scale).
    color: u32,
    /// +0x38 the impact point, +0x44 the radius that flies at once, +0x48 the velocity (in the window's frame).
    impact: Vec3,
    radius: f32,
    velocity: Vec3,
    /// The prop's activation clock (its state +0x2F set and its stamp +0x2C), None while unbroken.
    broken: Option<f32>,
}

/// The textured triangles of one frame's windows, by layer.
#[derive(Default)]
pub struct Draw {
    /// The panes (window texture, [`mc3_render::DynKind::WindowPane`]).
    pub panes: Vec<mc3_render::DynTri>,
    /// The shards' first pass (window texture, [`mc3_render::DynKind::WindowShard`]).
    pub shards: Vec<mc3_render::DynTri>,
    /// The shards' second pass (the renderer's white texture DAT_006F4864, [`mc3_render::DynKind::WindowSheen`]).
    pub sheen: Vec<mc3_render::DynTri>,
}

/// The windows of a props library and the manager's state.
pub struct Windows {
    def: WindowDef,
    pub list: Vec<Window>,
    /// DAT_006145FC.
    next_slot: usize,
    /// DAT_0068B9A8: the windows' own LCG (seed · 0x343FD + 0x269EC3), 1 from the static initialiser at 0x1C66C8.
    seed: u32,
    /// DAT_0070E590: each slot's shard count, and the shards.
    shards: Vec<Vec<Shard>>,
    /// DAT_0070E5A0: each slot's glass burst (255 at the shatter, falling while drawn).
    burst: [u8; SLOTS],
    /// The manager's emitter (+4): FUN_001D9980(`tune/vehicle/ambientWindowGlass`, 96), texture `fx_ambient_glass`.
    pub emitter: Option<Emitter>,
}

fn step(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
    *seed
}

fn unit(seed: u32) -> f32 {
    ((seed >> 16) & 0x7FFF) as f32 * 3.0517578e-05
}

/// The packed colour's channels on the GS scale (0x80 = 1.0).
fn color(c: u32) -> [f32; 4] {
    crate::propfx::color(c)
}

impl Windows {
    /// The library's windows (all of one type on the disc; the first one's definition is used for all) with the
    /// manager's emitter. None without any.
    pub fn new(placed: &[PlacedWindow], emitter: Option<Emitter>) -> Option<Windows> {
        let def = placed.first()?.def;
        let list = placed
            .iter()
            .map(|p| {
                let mut rows = p.rows;
                rows[3].y += 1.5;
                Window { key: (p.class, p.index), rows, slot: 0, color: 0x807F_7F7F, impact: Vec3::ZERO, radius: 0.0, velocity: Vec3::ZERO, broken: None }
            })
            .collect();
        Some(Windows { def, list, next_slot: 0, seed: 1, shards: vec![Vec::new(); SLOTS], burst: [0; SLOTS], emitter })
    }

    /// The props' reset FUN_003920C8: class 9's vtable (0x62CB88, FUN_003878D8's) has vt+0x50 = FUN_00388318, which
    /// sets the prop's state +0x2F = 0, and the draw FUN_001C4E70 takes a window as unbroken by that byte, so every
    /// window is whole again. The slots' shards, the burst bytes DAT_0070E5A0 and the emitter's glass are not touched.
    pub fn reset(&mut self) {
        for w in &mut self.list {
            w.broken = None;
        }
    }

    /// FUN_00388FB0's window part for an activated prop: the striking body's velocity × 0.8 and the window's world
    /// frame W = the prop's matrix then the definition's frame (FUN_0023E2B8); with a contact list, +0x38 = its point
    /// (+0x2C) in W (FUN_00240B20's inverse), +0x48 = the velocity turned into W and +0x44 = 1.5; without one both
    /// zero and +0x44 = 0.5. Then FUN_001C3290. Struck by a blast's sphere (a type-0x0E bound of a type-11 object):
    /// d = |the prop's matrix origin − the blast's centre|, the velocity (prop − centre) / d · 17 · clamp(1 − d / 20,
    /// 0, 1) turned into W (no × 0.8), +0x38 = 0 and +0x44 = 5.
    pub fn hit(&mut self, h: &WindowHit) {
        let Some(k) = self.list.iter().position(|w| w.key == h.key) else { return };
        let w = compose(&h.rows, &self.def.frame);
        let local = |v: Vec3| Vec3::new(v.dot(w[0]), v.dot(w[1]), v.dot(w[2]));
        let v = h.velocity * 0.8;
        let win = &mut self.list[k];
        match (h.blast, h.point) {
            (Some(c), _) => {
                let to = h.rows[3] - c;
                let d = to.length();
                win.impact = Vec3::ZERO;
                win.velocity = local(to / d * (17.0 * (1.0 - d / 20.0).clamp(0.0, 1.0)));
                win.radius = 5.0;
            }
            (None, Some(p)) => {
                win.impact = local(p - w[3]);
                win.velocity = local(v);
                win.radius = 1.5;
            }
            (None, None) => {
                win.impact = Vec3::ZERO;
                win.velocity = Vec3::ZERO;
                win.radius = 0.5;
            }
        }
        win.broken = Some(h.clock);
        self.shatter(k);
    }

    /// FUN_001C3290: the window takes the next slot, then for each edge of the pane in turn (top, bottom, left,
    /// right) and each ring r = 0..5, the strip between the edge points at r / 6 and (r + 1) / 6 walks toward the
    /// impact point I in seven steps: k = 4 puts both ends at I, else P_k = P_{k−1} + (I − P_{k−1}) · 2u₁ · k / 8 and
    /// Q_k likewise with u₂; each step is one shard (its centre the mean of the four points, its corners less the
    /// centre, uv = ((x + w/2) / w · u-scale, (y + h/2) / h · v-scale)). The slot's count becomes 168 and its burst
    /// 255.
    fn shatter(&mut self, k: usize) {
        let (hw, hh) = (self.def.width.abs() * 0.5, self.def.height.abs() * 0.5);
        let (us, vs) = (self.def.u_scale, self.def.v_scale);
        let slot = self.next_slot;
        self.list[k].slot = slot;
        self.next_slot += 1;
        if 3 < self.next_slot {
            self.next_slot = 0;
        }
        let impact = self.list[k].impact;
        let (fw, fh) = (hw + hw, hh + hh);
        let uv = |p: Vec3| [(p.x + hw) / fw * us, (p.y + hh) / fh * vs];
        let edges = [
            (Vec3::new(-hw, hh, 0.0), Vec3::new(hw, hh, 0.0)),
            (Vec3::new(-hw, -hh, 0.0), Vec3::new(hw, -hh, 0.0)),
            (Vec3::new(-hw, -hh, 0.0), Vec3::new(-hw, hh, 0.0)),
            (Vec3::new(hw, -hh, 0.0), Vec3::new(hw, hh, 0.0)),
        ];
        let mut out = Vec::with_capacity(SHARDS);
        for (a, b) in edges {
            for r in 0..6 {
                let (f0, f1) = (r as f32 / 6.0, (r + 1) as f32 / 6.0);
                let mut p = a + (b - a) * f0;
                let mut q = a + (b - a) * f1;
                for k in 1..=7 {
                    let (np, nq) = if k == 4 {
                        (impact, impact)
                    } else {
                        let step_k = (2 * k) as f32 * 0.0625;
                        let u1 = unit(step(&mut self.seed));
                        let u2 = unit(step(&mut self.seed));
                        let f = step_k + (u1 + u1 - 1.0) * step_k;
                        let g = step_k + (u2 + u2 - 1.0) * step_k;
                        (p + (impact - p) * f, q + (impact - q) * g)
                    };
                    let c = (p + q + np + nq) * 0.25;
                    out.push(Shard { centre: c, corners: [p - c, q - c, np - c, nq - c], uv: [uv(p), uv(q), uv(np), uv(nq)] });
                    (p, q) = (np, nq);
                }
            }
        }
        self.shards[slot] = out;
        self.burst[slot] = 255;
    }

    /// FUN_001C2FC0 → FUN_001C4E70 per window, for one view: the seed steps once before the windows and is reset to
    /// that step's value after them. A whole window (its prop's state +0x2F clear) draws its pane when the sphere at
    /// its origin of radius w/2 + h/2 is in the view (FUN_00531B68) at a depth of at most 220 and not occluded
    /// (FUN_0039E8E0): a quad of the texture through its matrix, colour +0x34. A broken one bursts glass while its
    /// slot's burst is set (FUN_001C64B0) and, for 3 s after the activation (FUN_00388620), draws its slot's shards:
    /// each shard i reseeds the LCG with int(i · x · y · z) (the window's origin); a shard within the radius of the
    /// impact flies at once (turning u₀ · 10 · t about its x, moving ((vx + (2u₁ − 1) · 5) t, (vy + (u₂ − ½) · 20) t −
    /// 9.8 t², (vz + (2u₃ − 1) · 5) t)), the others after (d² − r²) / w² s (τ: ((u₁ − ½) τ, (u₂ − ½) τ − 9.8 τ², (u₃ −
    /// ½) τ), no turn); its two triangles (P₀, Q₀, P₁), (Q₀, Q₁, P₁) are drawn with the texture and the window's colour,
    /// then on the white texture with blend preset 7 and the grey g = 1 − m₁₁⁴ of the placed shard (rgb (g / 2 · 255
    /// & 0xFE) / 2, alpha ignored by the blend).
    pub fn draw(&mut self, clock: f32, dt: f32, visible: impl Fn(Vec3, f32) -> bool, rand: &mut GameRand) -> Draw {
        let mut out = Draw::default();
        let hold = (step(&mut self.seed) as i32 >> 16) as u32;
        let (hw, hh) = (self.def.width * 0.5, self.def.height * 0.5);
        let (us, vs) = (self.def.u_scale, self.def.v_scale);
        for k in 0..self.list.len() {
            let win = self.list[k].clone();
            let Some(stamp) = win.broken else {
                if !visible(win.rows[3], hw + hh) {
                    continue;
                }
                let c = color(win.color);
                let v = [Vec3::new(-hw, -hh, 0.0), Vec3::new(-hw, hh, 0.0), Vec3::new(hw, -hh, 0.0), Vec3::new(hw, hh, 0.0)].map(|p| through(&win.rows, p));
                let uv = [[0.0, 0.0], [0.0, vs], [us, 0.0], [us, vs]];
                out.panes.push(mc3_render::DynTri { corners: [v[0], v[1], v[2]], uv: [uv[0], uv[1], uv[2]], colors: [c; 3] });
                out.panes.push(mc3_render::DynTri { corners: [v[1], v[3], v[2]], uv: [uv[1], uv[3], uv[2]], colors: [c; 3] });
                continue;
            };
            if self.burst[win.slot] != 0 {
                self.burst_glass(&win, dt, rand);
            }
            let t = since_activation(stamp, clock);
            if 3.0 < t {
                continue;
            }
            let r2 = win.radius * win.radius;
            let inv_w2 = 1.0 / (self.def.width * self.def.width);
            let o = win.rows[3];
            let c = color(win.color);
            for (i, s) in self.shards[win.slot].iter().enumerate() {
                self.seed = ((i as f32 * o.x * o.y * o.z) as i32 as u32).wrapping_mul(0x343FD).wrapping_add(0x269EC3);
                let d2 = (s.centre - win.impact).length_squared();
                let (angle, offset) = if d2 < r2 {
                    let angle = unit(self.seed) * 10.0 * t;
                    let u1 = unit(step(&mut self.seed));
                    let u2 = unit(step(&mut self.seed));
                    let u3 = unit(step(&mut self.seed));
                    let x = win.velocity.x + ((u1 - 0.5) + (u1 - 0.5)) * 5.0;
                    let y = win.velocity.y + (u2 - 0.5) * 4.0 * 5.0;
                    let z = win.velocity.z + ((u3 - 0.5) + (u3 - 0.5)) * 5.0;
                    (angle, Vec3::new(x * t, y * t + t * t * -9.8, z * t))
                } else {
                    let delay = (d2 - r2) * inv_w2;
                    if delay < t {
                        let tau = t - delay;
                        let u1 = unit(step(&mut self.seed)) - 0.5;
                        let u2 = unit(step(&mut self.seed)) - 0.5;
                        let u3 = unit(step(&mut self.seed)) - 0.5;
                        (0.0, Vec3::new(u1 * tau, u2 * tau + tau * tau * -9.8, u3 * tau))
                    } else {
                        (0.0, Vec3::ZERO)
                    }
                };
                // FUN_0023F088 about (1, 0, 0) (FUN_0023F738: rows (1, 0, 0), (0, c, s), (0, −s, c)) at c + offset.
                let (sn, cs) = (angle as f32).sin_cos();
                let shard = [Vec3::X, Vec3::new(0.0, cs, sn), Vec3::new(0.0, -sn, cs), s.centre + offset];
                let m = compose(&shard, &win.rows);
                let p = s.corners.map(|q| through(&m, q));
                let tri = |colors: [f32; 4]| {
                    [
                        mc3_render::DynTri { corners: [p[0], p[1], p[2]], uv: [s.uv[0], s.uv[1], s.uv[2]], colors: [colors; 3] },
                        mc3_render::DynTri { corners: [p[1], p[3], p[2]], uv: [s.uv[1], s.uv[3], s.uv[2]], colors: [colors; 3] },
                    ]
                };
                out.shards.extend(tri(c));
                let g = 1.0 - m[1].y.powf(4.0);
                let half = ((g * 0.5 * 255.0) as i32 & 0xFF & 0xFE) >> 1;
                let grey = half as f32 / 128.0;
                out.sheen.extend(tri([grey, grey, grey, 1.0]));
            }
        }
        self.seed = hold & 0x7FFF;
        out
    }

    /// FUN_001C64B0: the emitter's `Velocity` = (vx, vy + 1, vz) and `PositionVar` = (|w| / 2, |h| / 2, 0) (the
    /// window's frame), at the window's origin, n = clamp(int(|w| · |h| · burst / 255 · 1.5 · 46), 1, 50) through
    /// vt+0x1C (FUN_001F49A8, turned by the window's rows); then the burst falls by int(dt · 50 · 30), clamped 0..255.
    fn burst_glass(&mut self, win: &Window, dt: f32, rand: &mut GameRand) {
        let (w, h) = (self.def.width.abs(), self.def.height.abs());
        let b = &mut self.burst[win.slot];
        if let Some(e) = &mut self.emitter {
            e.ptx.velocity = Vec3::new(win.velocity.x, win.velocity.y + 1.0, win.velocity.z);
            e.ptx.position_var = Vec3::new(w * 0.5, h * 0.5, 0.0);
            e.position = win.rows[3];
            let n = ((w * h * (*b as f32 / 255.0) * 1.5 * 46.0) as i32).clamp(1, 50);
            e.spawn_rotated(n as usize, [win.rows[0], win.rows[1], win.rows[2]], rand);
        }
        *b = (*b as i32 - (dt * 50.0 * 30.0) as i32).clamp(0, 255) as u8;
    }

    /// How many windows are broken.
    #[cfg(test)]
    fn broken(&self) -> usize {
        self.list.iter().filter(|w| w.broken.is_some()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def() -> WindowDef {
        WindowDef { frame: [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(0.0, 1.5, 0.0)], width: 4.0, height: 3.0, u_scale: 1.0, v_scale: 1.0 }
    }

    fn one() -> Windows {
        let rows = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(10.0, 0.15, 20.0)];
        Windows::new(&[PlacedWindow { class: 9, index: 3, rows, def: def() }], None).unwrap()
    }

    /// The shatter: 168 shards whose 4th step of each strip meets at the impact, whose first strip starts at the
    /// top edge's first sixth, with uv from the pane's corners.
    #[test]
    fn shatter_makes_168_shards() {
        let mut w = one();
        let rows = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(10.0, 0.15, 20.0)];
        // A hit at the window's centre (world origin + 1.5 up), at 10 m/s along x.
        w.hit(&WindowHit { key: (9, 3), rows, velocity: Vec3::new(10.0, 0.0, 0.0), point: Some(Vec3::new(10.0, 1.65, 20.0)), clock: 5.0, blast: None });
        assert_eq!(w.broken(), 1);
        let s = &w.shards[0];
        assert_eq!(s.len(), SHARDS);
        let win = &w.list[0];
        assert!(win.impact.length() < 1e-5 && (win.velocity - Vec3::new(8.0, 0.0, 0.0)).length() < 1e-5 && win.radius == 1.5);
        // Shard 0 starts at (−2, 1.5) and (−2 + 4 / 6, 1.5).
        let p0 = s[0].centre + s[0].corners[0];
        let q0 = s[0].centre + s[0].corners[1];
        assert!((p0 - Vec3::new(-2.0, 1.5, 0.0)).length() < 1e-5 && (q0 - Vec3::new(-2.0 + 4.0 / 6.0, 1.5, 0.0)).length() < 1e-5);
        assert_eq!(s[0].uv[0], [0.0, 1.0]);
        // Step k = 4 (index 3) ends at the impact; steps 5..7 stay there.
        for k in 3..7 {
            assert!((s[k].centre + s[k].corners[2]).length() < 1e-5);
        }
        assert!(s[4..7].iter().all(|x| x.centre.length() < 1e-5));
        assert_eq!(w.next_slot, 1);
        assert_eq!(w.burst[0], 255);
        // The props' reset: whole again (prop +0x2F = 0); the slot's shards and burst stay.
        w.reset();
        assert_eq!(w.broken(), 0);
        assert_eq!((w.shards[0].len(), w.burst[0], w.next_slot), (SHARDS, 255, 1));
    }

    /// A blast 10 m off the prop: the velocity away from its centre at 17 · (1 − 10 / 20), no impact point, radius 5.
    #[test]
    fn a_blast_breaks_the_window_outward() {
        let mut w = one();
        let rows = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(10.0, 0.15, 20.0)];
        w.hit(&WindowHit { key: (9, 3), rows, velocity: Vec3::new(50.0, 0.0, 0.0), point: Some(Vec3::ONE), clock: 1.0, blast: Some(Vec3::new(10.0, 0.15, 10.0)) });
        let win = &w.list[0];
        assert_eq!((win.impact, win.radius), (Vec3::ZERO, 5.0));
        assert!((win.velocity - Vec3::new(0.0, 0.0, 8.5)).length() < 1e-5);
        assert_eq!(w.broken(), 1);
    }

    /// The pane is a two-triangle quad 1.5 m above the prop while whole; broken, the shards fly for 3 s.
    #[test]
    fn draw_pane_then_shards() {
        let mut w = one();
        let mut rand = GameRand::new(1);
        let d = w.draw(0.0, 1.0 / 60.0, |_, _| true, &mut rand);
        assert_eq!((d.panes.len(), d.shards.len()), (2, 0));
        assert!((d.panes[0].corners[0] - Vec3::new(8.0, 0.15, 20.0)).length() < 1e-5);
        let none = w.draw(0.0, 1.0 / 60.0, |_, _| false, &mut rand);
        assert!(none.panes.is_empty());
        let rows = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(10.0, 0.15, 20.0)];
        w.hit(&WindowHit { key: (9, 3), rows, velocity: Vec3::ZERO, point: None, clock: 1.0, blast: None });
        let d = w.draw(1.5, 1.0 / 60.0, |_, _| true, &mut rand);
        assert_eq!((d.panes.len(), d.shards.len(), d.sheen.len()), (0, 2 * SHARDS, 2 * SHARDS));
        // The burst falls by int(1/60 · 1500) = 25 a frame.
        assert_eq!(w.burst[0], 230);
        assert!(w.draw(4.5, 1.0 / 60.0, |_, _| true, &mut rand).shards.is_empty());
        w.reset();
        assert_eq!(w.draw(4.5, 1.0 / 60.0, |_, _| true, &mut rand).panes.len(), 2);
    }

    /// The disc's window: `a_prop_breakwin_02x` in Atlanta's library, 4 × 3 at (0, 1.5, 0) in the prop's frame.
    #[test]
    fn library_windows_on_the_disc() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/prop");
        let Ok(d) = mc3_assets::overlay::read(dir.join("atlanta_midnight_clear_props.pck")) else { return };
        let ws = mc3_assets::prop::library_windows(&d).unwrap();
        assert_eq!(ws.len(), 20);
        assert!(ws.iter().all(|w| w.class == 9 && w.def == def()));
    }
}

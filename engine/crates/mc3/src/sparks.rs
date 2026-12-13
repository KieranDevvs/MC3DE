//! Impact sparks (docs/formats/particles.md "Sparks"): the `fx_spark` ring of 512 records DAT_00694E58, emitted by
//! FUN_001D4ED0 and FUN_001D5410 (the scatter, e.g. the R* logo's), stepped by FUN_001D5878 and drawn by FUN_001D5B08 (streaked sprites with one local player)
//! through sprite program 4 (`exhaust::billboards`), see [`Sparks::sprites`].

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::particles::Sprite;
use crate::sound::GameRand;

/// The ring size (the slot wraps at 0x200).
pub const RING: usize = 512;
/// DAT_0069CE58..60 (set at 0x1D637C / 0x1D6444).
pub const GRAVITY: Vec3 = Vec3::new(0.0, -9.8, 0.0);

#[derive(Clone, Copy, Debug, Default)]
pub struct Spark {
    /// +0x00 (1 at the emit) bit 0: the next draw only caches the screen position (set by the emit and when the draw clips it).
    pub fresh: bool,
    /// +0x28 / +0x2C: the screen position (clip x / w, y / w) the last draw cached.
    pub screen: Vec2,
    /// +0x04 / +0x08: age and lifetime (both 1.0 after the reset FUN_001D53C8).
    pub age: f32,
    pub life: f32,
    /// +0x0C: the floor height it bounces on.
    pub floor: f32,
    pub position: Vec3,
    pub velocity: Vec3,
    /// +0x34: the sprite size.
    pub size: f32,
    /// +0x38 / +0x3C: colours A / B, packed RGBA (r in the low byte).
    pub colour_a: u32,
    pub colour_b: u32,
}

/// A draw from the game's LCG (DAT_006D5558) in [0, 1): bits 16..30 / 32768.
fn unit(rng: &mut GameRand) -> f32 {
    rng.next() as f32 * 3.0517578e-05
}

#[derive(Clone, Debug)]
pub struct Sparks {
    pub ring: Vec<Spark>,
    /// DAT_006146A8: the next slot.
    pub next: usize,
    /// DAT_00614698: set by the update, cleared by the draw; FUN_001D5410 emits nothing while it is set.
    pub updated: bool,
}

impl Default for Sparks {
    fn default() -> Self {
        Sparks { ring: vec![Spark { age: 1.0, life: 1.0, ..Default::default() }; RING], next: 0, updated: false }
    }
}

fn pack(c: [f32; 4]) -> u32 {
    let b = |x: f32| ((x * 255.0) as i32 as u32) & 0xFF;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16 | ((c[3] * 255.0) as i32 as u32) << 24
}

impl Sparks {
    /// FUN_001D4ED0(life, floor, size, count, from, to, velocity, spread, colour A, colour B); `step` is the game
    /// step DAT_00618E20 × DAT_0061469C.
    #[allow(clippy::too_many_arguments)]
    pub fn emit(&mut self, rng: &mut GameRand, life: f32, floor: f32, size: f32, count: usize, from: Vec3, to: Vec3, velocity: Vec3, spread: Vec3, a: [f32; 4], b: [f32; 4], step: f32) {
        for k in 0..count {
            let f = k as f32 / count as f32;
            let r = [unit(rng) - 0.5, unit(rng) - 0.5, unit(rng) - 0.5];
            self.ring[self.next] = Spark {
                fresh: true,
                screen: Vec2::ZERO,
                age: 0.0,
                life,
                floor,
                position: from + (to - from) * f + velocity * f * step,
                velocity: velocity + Vec3::new(2.0 * r[0], 2.0 * r[1], 2.0 * r[2]) * spread,
                size,
                colour_a: pack(a),
                colour_b: pack(b),
            };
            self.next = (self.next + 1) % RING;
        }
    }

    /// FUN_001D5410(life, floor, size, count, from, velocity, spread, colour A, colour B), skipped while the last
    /// update has not been drawn (DAT_00614698): record k (f = k / count) at from + velocity · f · `step`, moving at
    /// velocity + (2r − 1) · spread per axis (three LCG draws, x, y, z), the screen cache left as it was (the record's
    /// +0 = 1 makes the next draw cache it).
    #[allow(clippy::too_many_arguments)]
    pub fn scatter(&mut self, rng: &mut GameRand, life: f32, floor: f32, size: f32, count: usize, from: Vec3, velocity: Vec3, spread: Vec3, a: [f32; 4], b: [f32; 4], step: f32) {
        if self.updated {
            return;
        }
        for k in 0..count {
            let f = k as f32 / count as f32;
            let r = [unit(rng) - 0.5, unit(rng) - 0.5, unit(rng) - 0.5];
            let s = &mut self.ring[self.next];
            *s = Spark {
                fresh: true,
                screen: s.screen,
                age: 0.0,
                life,
                floor,
                position: from + velocity * f * step,
                velocity: velocity + Vec3::new(2.0 * r[0], 2.0 * r[1], 2.0 * r[2]) * spread,
                size,
                colour_a: pack(a),
                colour_b: pack(b),
            };
            self.next = (self.next + 1) % RING;
        }
    }

    /// FUN_001D5878: every record ages; the living fall, damp 3 %, move and bounce on their floor. Returns the
    /// draw list (indices). `dt` is DAT_00618E20 (the bounce's 30 · dt), `step` as for [`Self::emit`].
    pub fn update(&mut self, rng: &mut GameRand, dt: f32, step: f32) -> Vec<usize> {
        let mut list = Vec::new();
        self.updated = true;
        for (i, s) in self.ring.iter_mut().enumerate() {
            s.age += step;
            if s.age >= s.life {
                continue;
            }
            s.velocity += GRAVITY * step;
            s.velocity -= s.velocity * 0.03;
            list.push(i);
            s.position += s.velocity * step;
            if s.position.y < s.floor {
                s.position.y = s.floor + 0.001;
                if s.velocity.y < 0.0 {
                    let r = unit(rng) * 0.4 + 0.4;
                    let k = r * 30.0 * dt;
                    s.velocity = Vec3::new(s.velocity.x * k, -s.velocity.y * r * 30.0 * dt, s.velocity.z * k);
                }
            }
        }
        list
    }

    /// FUN_001D5B08 for the update's draw `list`: a spark whose clip w (`view_proj`, the camera's projection ·
    /// view: x / w, y / w in −1..1) is at most 0.5 is skipped and drawn fresh next time. With `streaks` (one local
    /// player, DAT_00619B10 +0x50 < 2) each is stretched along its screen motion since the last draw: L = min(5 ·
    /// |Δscreen| · w, 200), angle atan2(Δy, Δx) in [0, π), brightness (max(0, 1 − 0.1 L) + 0.15) · 0.85 (× 2 (w −
    /// 0.5) up to w = 1) as the alpha's scale, radii (size / 2 + size · L, size / 2). Otherwise a square of radius
    /// size, unrotated. The colours are the blends by age / life, bytes / 255 (the sprite program's colour).
    pub fn sprites(&mut self, list: &[usize], view_proj: Mat4, streaks: bool) -> Vec<Sprite> {
        self.updated = false;
        let mut out = Vec::with_capacity(list.len());
        for &i in list {
            let s = &mut self.ring[i];
            let clip = view_proj * s.position.extend(1.0);
            if clip.w <= 0.5 {
                s.fresh = true;
                continue;
            }
            let t = s.age / s.life;
            if !streaks {
                out.push(Sprite { position: s.position, tile: 0, radius: Vec2::splat(s.size), angle: 0.0, color: unpack(blend(t, s.colour_a, s.colour_b, None)) });
                continue;
            }
            let at = Vec2::new(clip.x, clip.y) / clip.w;
            let d = if s.fresh { Vec2::ZERO } else { at - s.screen };
            s.fresh = false;
            s.screen = at;
            let length = (d.length() * clip.w * 5.0).min(200.0);
            let mut angle = if d == Vec2::ZERO { 0.0 } else { d.y.atan2(d.x) };
            if angle < 0.0 {
                angle += std::f32::consts::PI;
            }
            let mut b = ((1.0 - length * 0.1).max(0.0) + 0.15) * 0.85;
            if clip.w <= 1.0 {
                b *= 2.0 * (clip.w - 0.5);
            }
            let half = s.size * 0.5;
            out.push(Sprite {
                position: s.position,
                tile: 0,
                radius: Vec2::new(half + s.size * length, half),
                angle,
                color: unpack(blend(t, s.colour_a, s.colour_b, Some(b))),
            });
        }
        out
    }
}

fn unpack(c: u32) -> Vec4 {
    Vec4::new((c & 0xFF) as f32, (c >> 8 & 0xFF) as f32, (c >> 16 & 0xFF) as f32, (c >> 24) as f32) / 255.0
}

/// FUN_001D43F0 / FUN_001D4518: per-byte lerp A → B by t through the float trick (b → 1 + b / 256, the result's
/// mantissa bits 15..22); with `brightness` the alpha is ((lerp − 1) · brightness + 1).
pub fn blend(t: f32, a: u32, b: u32, brightness: Option<f32>) -> u32 {
    let mut out = 0;
    for ch in 0..4 {
        let fa = 1.0 + ((a >> (8 * ch)) & 0xFF) as f32 / 256.0;
        let fb = 1.0 + ((b >> (8 * ch)) & 0xFF) as f32 / 256.0;
        let mut x = fa + t * (fb - fa);
        if ch == 3 && let Some(k) = brightness {
            x = (x - 1.0) * k + 1.0;
        }
        out |= ((x.to_bits() & 0x7F_FFFF) >> 15) << (8 * ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparks_fall_bounce_and_expire() {
        let (mut s, mut rng) = (Sparks::default(), GameRand::new(1));
        let step = 1.0 / 60.0;
        s.emit(&mut rng, 0.5, 0.0, 0.1, 4, Vec3::new(0.0, 0.05, 0.0), Vec3::new(1.0, 0.05, 0.0), Vec3::new(0.0, -6.0, 0.0), Vec3::ZERO, [1.0; 4], [0.0; 4], step);
        assert_eq!(s.next, 4);
        let list = s.update(&mut rng, step, step);
        assert_eq!(list, vec![0, 1, 2, 3]);
        // Falling at ~6 m/s from 5 cm: on the floor after one step, bounced upward at 0.4..0.8 × 0.5 of the speed.
        let p = s.ring[0];
        assert!((p.position.y - 0.001).abs() < 1e-6 && p.velocity.y > 0.0 && p.velocity.y < 6.2 * 0.4 + 0.01, "{p:?}");
        for _ in 0..40 {
            s.update(&mut rng, step, step);
        }
        assert!(s.update(&mut rng, step, step).is_empty());
    }

    #[test]
    fn a_moving_spark_streaks_along_its_screen_motion() {
        let (mut s, mut rng) = (Sparks::default(), GameRand::new(1));
        s.emit(&mut rng, 2.0, -100000.0, 0.1, 1, Vec3::new(0.0, 0.0, -10.0), Vec3::new(0.0, 0.0, -10.0), Vec3::ZERO, Vec3::ZERO, [1.0; 4], [1.0; 4], 0.0);
        let vp = glam::camera::rh::proj::opengl::perspective(1.0, 1.0, 0.1, 100.0);
        // The first draw only caches: an unstretched streak.
        let first = s.sprites(&[0], vp, true);
        assert_eq!(first[0].radius, Vec2::new(0.05, 0.05));
        // Moved 1 m right at 10 m: Δx = 1 / (10 tan 0.5), L = 5 · Δx · 10.
        s.ring[0].position.x = 1.0;
        let second = s.sprites(&[0], vp, true)[0];
        let l = 5.0 / 0.5f32.tan();
        assert!((second.radius.x - (0.05 + 0.1 * l)).abs() < 1e-4 && second.angle.abs() < 1e-6, "{second:?}");
        // Behind the camera: skipped, and the next draw caches again.
        s.ring[0].position.z = 1.0;
        assert!(s.sprites(&[0], vp, true).is_empty() && s.ring[0].fresh);
        // Split-screen: squares of the full size.
        s.ring[0].position.z = -10.0;
        assert_eq!(s.sprites(&[0], vp, false)[0].radius, Vec2::splat(0.1));
    }

    /// FUN_001D5410: spread along one step of the velocity, dropped between the update and the draw.
    #[test]
    fn scatter_spreads_along_one_step_until_the_update() {
        let (mut s, mut rng) = (Sparks::default(), GameRand::new(3));
        let step = 1.0 / 60.0;
        s.scatter(&mut rng, 2.0, 1.0, 0.25, 4, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, [0.8, 0.8, 1.0, 1.0], [0.8, 0.5, 0.5, 0.0], step);
        assert_eq!(s.next, 4);
        assert!((s.ring[2].position.y - (1.0 + 5.0 * 0.5 * step)).abs() < 1e-6);
        assert_eq!(s.ring[3].velocity, Vec3::new(0.0, 5.0, 0.0));
        assert_eq!((s.ring[0].colour_a, s.ring[0].colour_b), (0xFFFF_CCCC, 0x007F_7FCC));
        let list = s.update(&mut rng, step, step);
        s.scatter(&mut rng, 2.0, 1.0, 0.25, 4, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, [1.0; 4], [1.0; 4], step);
        assert_eq!(s.next, 4, "after the update, before the draw: nothing");
        s.sprites(&list, Mat4::IDENTITY, false);
        s.scatter(&mut rng, 2.0, 1.0, 0.25, 4, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, [1.0; 4], [1.0; 4], step);
        assert_eq!(s.next, 8);
    }

    #[test]
    fn blends_lerp_bytes_and_scale_the_alpha() {
        assert_eq!(blend(0.0, 0x80FF_0010, 0, None), 0x80FF_0010);
        assert_eq!(blend(1.0, 0, 0x7F40_2010, None), 0x7F40_2010);
        assert_eq!(blend(0.5, 0x0000_0000, 0x0000_0080, None), 0x0000_0040);
        assert_eq!(blend(0.0, 0x8000_0000, 0, Some(0.5)), 0x4000_0000);
    }
}

//! Impact sparks (docs/formats/particles.md "Sparks"): the `fx_spark` ring of 512 records DAT_00694E58, emitted by
//! FUN_001D4ED0 and stepped by FUN_001D5878. The draw (FUN_001D5B08: streaked sprites) waits for a particle
//! renderer (R-18); this module is the simulation and the colour blends.
#![allow(dead_code)]

use glam::Vec3;

/// The ring size (the slot wraps at 0x200).
pub const RING: usize = 512;
/// DAT_0069CE58..60 (set at 0x1D637C / 0x1D6444).
pub const GRAVITY: Vec3 = Vec3::new(0.0, -9.8, 0.0);

#[derive(Clone, Copy, Debug, Default)]
pub struct Spark {
    /// +0x00 bit 0: alive (the draw also keeps bit 1 / clears for its cache).
    pub active: bool,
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

/// The game's LCG (DAT_006D5558): × 0x343FD + 0x269EC3, a value from bits 16..30 / 32768 in [0, 1).
#[derive(Clone, Copy, Debug)]
pub struct Lcg(pub u32);

impl Lcg {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        ((self.0 >> 16) & 0x7FFF) as f32 * 3.0517578e-05
    }
}

#[derive(Clone, Debug)]
pub struct Sparks {
    pub ring: Vec<Spark>,
    /// DAT_006146A8: the next slot.
    pub next: usize,
}

impl Default for Sparks {
    fn default() -> Self {
        Sparks { ring: vec![Spark { age: 1.0, life: 1.0, ..Default::default() }; RING], next: 0 }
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
    pub fn emit(&mut self, rng: &mut Lcg, life: f32, floor: f32, size: f32, count: usize, from: Vec3, to: Vec3, velocity: Vec3, spread: Vec3, a: [f32; 4], b: [f32; 4], step: f32) {
        for k in 0..count {
            let f = k as f32 / count as f32;
            let r = [rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5];
            self.ring[self.next] = Spark {
                active: true,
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

    /// FUN_001D5878: every record ages; the living fall, damp 3 %, move and bounce on their floor. Returns the
    /// draw list (indices). `dt` is DAT_00618E20 (the bounce's 30 · dt), `step` as for [`Self::emit`].
    pub fn update(&mut self, rng: &mut Lcg, dt: f32, step: f32) -> Vec<usize> {
        let mut list = Vec::new();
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
                    let r = rng.next() * 0.4 + 0.4;
                    let k = r * 30.0 * dt;
                    s.velocity = Vec3::new(s.velocity.x * k, -s.velocity.y * r * 30.0 * dt, s.velocity.z * k);
                }
            }
        }
        list
    }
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
        let (mut s, mut rng) = (Sparks::default(), Lcg(1));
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
    fn blends_lerp_bytes_and_scale_the_alpha() {
        assert_eq!(blend(0.0, 0x80FF_0010, 0, None), 0x80FF_0010);
        assert_eq!(blend(1.0, 0, 0x7F40_2010, None), 0x7F40_2010);
        assert_eq!(blend(0.5, 0x0000_0000, 0x0000_0080, None), 0x0000_0040);
        assert_eq!(blend(0.0, 0x8000_0000, 0, Some(0.5)), 0x4000_0000);
    }
}

//! Body chunks (docs/formats/particles.md "Body chunks"): the manager DAT_0061458C (FUN_001BF740) holds three ring
//! buffers of 127 small spinning `model/chunk<k>` pieces thrown by impacts (FUN_001BF9F8), stepped by gravity
//! (FUN_001C0020) and drawn by VU program 2 as rigid meshes at constant colour.

use glam::{Mat4, Vec3, Vec4};

use crate::sound::GameRand;

/// Records per buffer (FUN_001BFC30 wraps the write index at 127).
pub const RING: usize = 127;
/// Buffers, one per model (`model/chunk0..2`).
pub const BUFFERS: usize = 3;
/// Where a spent chunk is parked (FUN_001C0020 writes (0, −1000, 0)).
const PARKED: Vec3 = Vec3::new(0.0, -1000.0, 0.0);
/// The draw colour FUN_0052F5A8(0x80404040) uploads to VU mem 42: rgb 0x40, alpha 0x80; with the GS's modulate
/// (/ 0x80) the texture × 0.5.
pub const COLOR: [f32; 4] = [0.5, 0.5, 0.5, 1.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chunk {
    /// Orientation quaternion (x, y, z, w) (record +0x10 of the 0x20 block).
    pub orientation: Vec4,
    /// Position (+0x20 of the 0x20 block).
    pub position: Vec3,
    /// Velocity (+0x1000 of the 0x40 block).
    pub velocity: Vec3,
    /// The per-update spin quaternion (+0x1010).
    pub spin: Vec4,
    /// +0x1020: the sum of the emitter's two float arguments; no reader found.
    pub extra: f32,
    /// Seconds left (+0x1024).
    pub life: f32,
}

impl Default for Chunk {
    /// FUN_001BFB00: orientation and spin (1, 0, 0, 0), everything else 0.
    fn default() -> Chunk {
        Chunk { orientation: Vec4::X, position: Vec3::ZERO, velocity: Vec3::ZERO, spin: Vec4::X, extra: 0.0, life: 0.0 }
    }
}

#[derive(Clone, Debug)]
pub struct Buffer {
    pub chunks: [Chunk; RING],
    /// Next record to write (+0x2FB0).
    pub next: usize,
    /// Chunks alive after the last update (+0x2FB4); the draw is skipped at 0.
    pub live: usize,
}

impl Default for Buffer {
    fn default() -> Buffer {
        Buffer { chunks: [Chunk::default(); RING], next: 0, live: 0 }
    }
}

/// The Hamilton product a·b (FUN_001C0020's VU0 VOPMULA / VMADDA / VOPMSUB sequence): vector a×b + a·b.w + b·a.w,
/// scalar a.w·b.w − a·b.
fn qmul(a: Vec4, b: Vec4) -> Vec4 {
    let (av, bv) = (a.truncate(), b.truncate());
    (av.cross(bv) + av * b.w + bv * a.w).extend(a.w * b.w - av.dot(bv))
}

impl Buffer {
    /// FUN_001BFC30: `count` chunks at `position`, each with a random spin axis in the positive octant (three draws,
    /// normalised; spin = (0.14 · axis, 0.99), also the start orientation) and `velocity` + `spread` · (2r − 1) per
    /// axis (three more draws, x y z).
    pub fn emit(&mut self, life: f32, extra: f32, position: Vec3, velocity: Vec3, spread: Vec3, count: usize, rand: &mut GameRand) {
        let unit = |rand: &mut GameRand| rand.next() as f32 * 3.0517578e-05;
        for _ in 0..count {
            let r = Vec3::new(unit(rand), unit(rand), unit(rand));
            // VRSQRT of |r|²; all three zero (1 in 2^45) is left as zero here.
            let axis = r.normalize_or_zero();
            let spin = (axis * 0.14).extend(0.99);
            let mut v = velocity;
            for i in 0..3 {
                v[i] += spread[i] * (unit(rand) - 0.5) * 2.0;
            }
            self.chunks[self.next] = Chunk { orientation: spin, position, velocity: v, spin, extra, life };
            self.next += 1;
            if RING <= self.next {
                self.next = 0;
            }
        }
    }

    /// FUN_001C0020 (vt+8): life −= dt; spent chunks are parked at (0, −1000, 0); the others fall (−9.8 m/s² on the
    /// velocity first), move by velocity · dt and turn by their spin (orientation · spin, once per call).
    pub fn update(&mut self, dt: f32) {
        self.live = 0;
        for c in &mut self.chunks {
            c.life -= dt;
            if c.life <= 0.0 {
                c.position = PARKED;
                continue;
            }
            c.velocity.y += dt * -9.8;
            c.position += c.velocity * dt;
            c.orientation = qmul(c.orientation, c.spin);
            self.live += 1;
        }
    }

    /// FUN_001BFC00 (the reset): every life 0.
    pub fn reset(&mut self) {
        for c in &mut self.chunks {
            c.life = 0.0;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Chunks {
    pub buffers: [Buffer; BUFFERS],
    /// Real time not yet stepped: the game's one 1/60 step a (60 Hz) frame becomes one step per 1/60 s here.
    carry: f32,
}

impl Chunks {
    /// FUN_001BF9F8: `count` split evenly (integer division) over the buffers whose bit is set in `mask`.
    #[allow(clippy::too_many_arguments)]
    pub fn emit(&mut self, life: f32, extra: f32, position: Vec3, velocity: Vec3, spread: Vec3, count: usize, mask: u32, rand: &mut GameRand) {
        let n = (mask & 7).count_ones() as usize;
        if n == 0 {
            return;
        }
        for (i, b) in self.buffers.iter_mut().enumerate() {
            if mask >> i & 1 != 0 {
                b.emit(life, extra, position, velocity, spread, count / n, rand);
            }
        }
    }

    /// FUN_001BF8B0: each buffer's update with the constant 1/60 (DAT_00618E20), once a frame after the vehicles'
    /// update (0x1A390C); here once per 1/60 s of `dt`.
    pub fn update(&mut self, dt: f32) {
        const STEP: f32 = 1.0 / 60.0;
        self.carry += dt;
        while STEP <= self.carry {
            self.carry -= STEP;
            for b in &mut self.buffers {
                b.update(STEP);
            }
        }
    }

    /// FUN_001BF920.
    pub fn reset(&mut self) {
        self.carry = 0.0;
        for b in &mut self.buffers {
            b.reset();
        }
    }

    /// A traffic car's hit past 10000 N·s (FUN_00227FC8 at 0x2282D8): 25 chunks over all three buffers (8 each) at
    /// the contacts' mean point (FUN_004A3168), at the car's graph velocity (heading +0xE0 × speed +0xEC, FUN_0022AAE0)
    /// plus 9 m/s up, spread ±7 m/s per axis, for 1.5 s.
    pub fn traffic_hit(&mut self, point: Vec3, car_velocity: Vec3, rand: &mut GameRand) {
        self.emit(1.5, 2.0, point, car_velocity + Vec3::new(0.0, 9.0, 0.0), Vec3::splat(7.0), 25, 7, rand);
    }
}

/// VU program 2's placement of a chunk: model axis i goes to row i of the quaternion's matrix (1 − 2(y² + z²),
/// 2(xy − wz), 2(xz + wy)) …, i.e. world = Rᵀ · v + position, with the quaternion used as stored (not normalised).
pub fn transform(c: &Chunk) -> Mat4 {
    let (x, y, z, w) = (c.orientation.x, c.orientation.y, c.orientation.z, c.orientation.w);
    let r0 = Vec3::new(1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y));
    let r1 = Vec3::new(2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x));
    let r2 = Vec3::new(2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y));
    Mat4::from_cols(r0.extend(0.0), r1.extend(0.0), r2.extend(0.0), c.position.extend(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_splits_and_wraps() {
        let mut c = Chunks::default();
        let mut rand = GameRand::new(1);
        c.traffic_hit(Vec3::new(1.0, 2.0, 3.0), Vec3::X, &mut rand);
        for b in &c.buffers {
            assert_eq!(b.next, 8);
            let ch = b.chunks[0];
            assert_eq!(ch.position, Vec3::new(1.0, 2.0, 3.0));
            assert_eq!(ch.life, 1.5);
            assert_eq!(ch.spin.w, 0.99);
            assert!((ch.spin.truncate().length() - 0.14).abs() < 1e-5);
            assert!(ch.spin.x >= 0.0 && ch.spin.y >= 0.0 && ch.spin.z >= 0.0);
            assert!((ch.velocity - Vec3::new(1.0, 9.0, 0.0)).abs().max_element() <= 7.0);
        }
        let mut b = Buffer::default();
        b.emit(1.0, 0.0, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 130, &mut rand);
        assert_eq!(b.next, 3);
        // Only buffer 1: all ten there.
        let mut c = Chunks::default();
        c.emit(1.0, 0.0, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 10, 2, &mut rand);
        assert_eq!([c.buffers[0].next, c.buffers[1].next, c.buffers[2].next], [0, 10, 0]);
    }

    #[test]
    fn update_falls_spins_and_parks() {
        let mut b = Buffer::default();
        let mut rand = GameRand::new(7);
        b.emit(0.05, 0.0, Vec3::ZERO, Vec3::new(0.0, 9.0, 0.0), Vec3::ZERO, 1, &mut rand);
        let dt = 1.0 / 60.0;
        b.update(dt);
        assert_eq!(b.live, 1);
        let c = b.chunks[0];
        let vy = 9.0 - 9.8 * dt;
        assert!((c.velocity.y - vy).abs() < 1e-6);
        assert!((c.position.y - vy * dt).abs() < 1e-6);
        assert_eq!(c.orientation, qmul(c.spin, c.spin));
        b.update(dt);
        b.update(dt);
        assert_eq!(b.live, 0);
        assert_eq!(b.chunks[0].position, PARKED);
        // Never-used records are parked too (life 0 → −dt).
        assert_eq!(b.chunks[5].position, PARKED);
    }

    #[test]
    fn transform_is_the_transposed_rotation() {
        // A quarter turn about +y: q = (0, sin 45°, 0, cos 45°). The standard matrix maps x to −z; VU program 2 uses
        // its transpose, mapping model x to +z.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let c = Chunk { orientation: Vec4::new(0.0, s, 0.0, s), position: Vec3::new(1.0, 2.0, 3.0), ..Chunk::default() };
        let m = transform(&c);
        let p = m.transform_point3(Vec3::X);
        assert!((p - Vec3::new(1.0, 2.0, 4.0)).length() < 1e-5, "{p}");
    }
}

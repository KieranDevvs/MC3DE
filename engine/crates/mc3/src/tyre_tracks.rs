//! Tyre tracks (skid trails; particles.md "Tyre tracks"): one ring of point pairs per wheel (FUN_0050C628 /
//! FUN_00452780), fed per physics tick by the owner update (FUN_002C34B0 → FUN_004528A0 / FUN_004528E0), drawn after
//! the scene loop by FUN_00453440 / FUN_00452F10 with `tire_track`, normal blend and no depth write.

use crate::carsim::wheel::Wheel;
use glam::Vec3;
use mc3_render::DynTri;

/// FUN_0050C628 passes 32 points per wheel.
pub const RING: usize = 32;
/// DAT_006193DC: the most pairs one trail draws.
pub const MAX_DRAW: usize = 0x400;
/// FUN_004526A8: DAT_00715528[0] = DAT_006F4864, [1] = `tire_track`; the feed passes 0 (off) or 1.
pub const TEXTURE: &str = "tire_track";

/// One 0x20-byte point: the pair (left = p − 1.2 w · s, right = p + 1.2 w · s), its texture (+0x18) and v (+0x1C;
/// 0 marks a run's first pair).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    pub left: Vec3,
    pub right: Vec3,
    pub texture: u32,
    pub v: f32,
}

/// The 0x54-byte trail record.
#[derive(Clone, Debug)]
pub struct Track {
    /// +0 ring mask, +4 head, +8 tail.
    mask: usize,
    head: usize,
    tail: usize,
    /// +0x0C 1.2 · width, +0x10 1 / width (FUN_004528A0).
    half: f32,
    inv: f32,
    /// +0x14 the ring.
    pub points: Vec<Pair>,
    /// +0x18 the run's texture (0: no run).
    texture: u32,
    /// +0x1C the last position, +0x28 the run's direction, +0x34 / +0x40 the pending pair.
    last: Vec3,
    dir: Vec3,
    pending: (Vec3, Vec3),
    /// +0x4C pairs pushed in the run, +0x50 a run starts, +0x51 its pending pair is set.
    count: i32,
    fresh: bool,
    restart: bool,
}

impl Track {
    /// FUN_00452780(width, trail, _, n).
    pub fn new(width: f32, n: usize) -> Track {
        let blank = Pair { left: Vec3::new(-1.0, 0.0, 0.0), right: Vec3::new(1.0, 0.0, 0.0), texture: 0, v: 0.0 };
        let mut t = Track {
            mask: n - 1,
            head: 0,
            tail: 0,
            half: 0.0,
            inv: 0.0,
            points: vec![blank; n],
            texture: 0,
            last: Vec3::ZERO,
            dir: Vec3::ZERO,
            pending: (Vec3::ZERO, Vec3::ZERO),
            count: 0,
            fresh: false,
            restart: false,
        };
        t.set_width(width);
        t.reset();
        t
    }

    /// FUN_004528A0.
    pub fn set_width(&mut self, width: f32) {
        self.half = width * 1.2;
        self.inv = 1.0 / width;
    }

    /// FUN_004528C8.
    pub fn reset(&mut self) {
        self.fresh = false;
        self.tail = 0;
        self.head = 0;
        self.texture = 0;
    }

    /// The pairs held (head − tail in the ring).
    pub fn len(&self) -> usize {
        (self.head + self.mask + 1 - self.tail) & self.mask
    }

    pub fn is_empty(&self) -> bool {
        self.head == self.tail
    }

    /// The pair `back` places behind the head (0 the newest).
    #[cfg(test)]
    pub fn newest(&self, back: usize) -> &Pair {
        &self.points[(self.head + self.mask - back) & self.mask]
    }

    /// The ring push: a full ring drops its oldest pair, and the next too when that one starts a run.
    fn advance(&mut self) -> usize {
        let next = (self.head + 1) & self.mask;
        if next == self.tail {
            let t = (next + 1) & self.mask;
            self.tail = t;
            let t2 = (t + 1) & self.mask;
            if self.points[t2].v == 0.0 {
                self.tail = t2;
            }
        }
        let slot = self.head;
        self.head = next;
        slot
    }

    /// FUN_004528E0(trail, p, n, texture).
    pub fn update(&mut self, p: Vec3, n: Vec3, texture: u32) {
        if texture == 0 {
            self.texture = 0;
            self.fresh = false;
            self.restart = false;
            return;
        }
        if self.texture == 0 && !self.fresh {
            self.restart = false;
            self.fresh = true;
            self.last = p;
            self.count = 0;
            return;
        }
        let d = p - self.last;
        let l2 = d.length_squared();
        let len = if 0.0 < l2 { l2.sqrt() } else { 0.0 };
        if len < 0.33 {
            return;
        }
        let dir = d * (1.0 / len);
        let s = dir.cross(n);
        let (left, right) = (p - self.half * s, p + self.half * s);
        let v = len * self.inv;
        if self.fresh {
            self.dir = dir;
            if !self.restart {
                self.pending = (self.last - self.half * s, self.last + self.half * s);
            }
            let slot = self.advance();
            self.points[slot] = Pair { left: self.pending.0, right: self.pending.1, texture, v: 0.0 };
            self.texture = texture;
            self.fresh = false;
            let slot = self.advance();
            self.points[slot] = Pair { left, right, texture, v };
            self.count = 2;
            self.last = p;
            return;
        }
        // Within 0.99 of the run's direction (set only when the run starts) and 2 m with the same texture: the head
        // pair moves (the last position stays).
        if 0.99 <= dir.dot(self.dir) && len <= 2.0 && self.texture == texture {
            let i = (self.head + self.mask) & self.mask;
            let t = self.points[i].texture;
            self.points[i] = Pair { left, right, texture: t, v };
            return;
        }
        let slot = self.advance();
        self.points[slot] = Pair { left, right, texture, v };
        self.last = p;
        self.count += 1;
        if 0x22 < self.count {
            self.restart = true;
            self.fresh = true;
            self.pending = (left, right);
            self.count = 0;
        }
    }

    /// FUN_00452F10: strips (split at pairs with v = 0) of the newest min(len, 0x400) pairs, newest first, alpha
    /// (1 − f²) · 128 with f stepping 1 / (n − 1) over the whole trail; the colour word's RGB is 0xFF.
    pub fn triangles(&self, out: &mut Vec<DynTri>) {
        if self.is_empty() {
            return;
        }
        let n = self.len().min(MAX_DRAW);
        if n == 0 {
            return;
        }
        let step = 1.0 / (n as i32 - 1) as f32;
        let mut f = 0.0f32;
        let mut run = 0usize;
        let mut oldest = 0usize;
        let emit = |oldest: usize, run: usize, f: &mut f32, out: &mut Vec<DynTri>| {
            let mut strip: Vec<(Vec3, [f32; 2], f32)> = Vec::with_capacity(run * 2);
            for k in 0..run {
                let a = (((1.0 - *f * *f) * 128.0) as i32).min(0x80) as f32 / 128.0;
                *f = (*f + step).min(1.0);
                let pt = &self.points[(oldest + run - 1 - k) & self.mask];
                strip.push((pt.left, [0.0, pt.v], a));
                strip.push((pt.right, [1.0, pt.v], a));
            }
            let c = 255.0 / 128.0;
            for w in 0..strip.len().saturating_sub(2) {
                let (p, q, r) = (strip[w], strip[w + 1], strip[w + 2]);
                out.push(DynTri { corners: [p.0, q.0, r.0], uv: [p.1, q.1, r.1], colors: [[c, c, c, p.2], [c, c, c, q.2], [c, c, c, r.2]] });
            }
        };
        for i in 0..n {
            oldest = (self.head + self.mask - i) & self.mask;
            run += 1;
            if self.points[oldest].v == 0.0 && 1 < run {
                emit(oldest, run, &mut f, out);
                run = 0;
            }
        }
        if 1 < run {
            emit(oldest, run, &mut f, out);
        }
    }
}

/// Whether the wheel's surface record (+0x138) lays tracks (FUN_002C34B0): not a surface with depth (+0x40), not the
/// splash particles (+0x44 = 6), not the `prop` material (owner +0x58 = FUN_003A9600("prop")).
pub fn surface_tracks(depth: f32, ptx_index: i16, name: &str) -> bool {
    depth == 0.0 && ptx_index != 6 && !name.eq_ignore_ascii_case("prop")
}

/// One car's tracks (car +0x3C, one per wheel).
#[derive(Clone, Debug)]
pub struct CarTracks {
    pub tracks: Vec<Track>,
}

impl CarTracks {
    /// FUN_0050C628: per wheel, its +0x110 (the half width) and 32 points.
    pub fn new(wheels: &[Wheel]) -> CarTracks {
        CarTracks { tracks: wheels.iter().map(|w| Track::new(w.half_width, RING)).collect() }
    }

    pub fn reset(&mut self) {
        for t in &mut self.tracks {
            t.reset();
        }
    }

    /// FUN_002C34B0 per wheel (the owner update, each physics tick).
    pub fn feed(&mut self, wheels: &[Wheel]) {
        let bike = wheels.len() == 2;
        for (t, w) in self.tracks.iter_mut().zip(wheels) {
            let mut on = 0.51 < w.skid && w.surface_tracks;
            if bike {
                if 0.9 <= w.skid {
                    t.set_width(w.half_width * 0.33);
                } else {
                    t.set_width(w.half_width);
                    on = false;
                }
            } else {
                t.set_width(w.half_width);
            }
            t.update(w.centre + Vec3::new(0.0, 0.1, 0.0), w.normal, on as u32);
        }
    }

    pub fn triangles(&self, out: &mut Vec<DynTri>) {
        for t in &self.tracks {
            t.triangles(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Vec3 = Vec3::Y;

    #[test]
    fn a_run_starts_with_its_pending_pair_and_extends_in_place() {
        let mut t = Track::new(0.1, RING);
        t.update(Vec3::ZERO, UP, 1);
        assert!(t.is_empty(), "the first call only records the position");
        t.update(Vec3::new(0.0, 0.0, 0.2), UP, 1);
        assert!(t.is_empty(), "moves under 0.33 m are ignored");
        t.update(Vec3::new(0.0, 0.0, 1.0), UP, 1);
        assert_eq!(t.len(), 2);
        assert_eq!(t.newest(1).v, 0.0);
        // s = d × n = z × y = −x, so the left point is p + 1.2 w · x.
        assert!((t.newest(1).left - Vec3::new(0.12, 0.0, 0.0)).length() < 1e-6);
        assert!((t.newest(0).v - 10.0).abs() < 1e-4);
        // Straight on within 2 m: the head pair moves (from the run's start, the last position is kept).
        t.update(Vec3::new(0.0, 0.0, 2.5), UP, 1);
        assert_eq!(t.len(), 2);
        assert!((t.newest(0).v - 15.0).abs() < 1e-4);
        // A turn pushes a pair.
        t.update(Vec3::new(1.0, 0.0, 2.0), UP, 1);
        assert_eq!(t.len(), 3);
        // Off ends the run; the next on only records the position.
        t.update(Vec3::new(5.0, 0.0, 5.0), UP, 0);
        t.update(Vec3::new(6.0, 0.0, 6.0), UP, 1);
        assert_eq!(t.len(), 3);
    }

    #[test]
    fn a_full_ring_drops_its_oldest_pairs() {
        let mut t = Track::new(0.1, RING);
        t.update(Vec3::ZERO, UP, 1);
        // Zig-zag so every step pushes (direction changes), 3 m per step.
        for i in 1..100 {
            t.update(Vec3::new(if i % 2 == 0 { 0.0 } else { 1.0 }, 0.0, i as f32 * 3.0), UP, 1);
            assert!(t.len() <= RING - 1);
        }
        assert!(RING - 3 <= t.len());
    }

    #[test]
    fn strips_split_at_run_starts_and_fade_newest_first() {
        let mut t = Track::new(0.1, RING);
        t.update(Vec3::ZERO, UP, 1);
        t.update(Vec3::new(0.0, 0.0, 1.0), UP, 1);
        t.update(Vec3::new(1.0, 0.0, 1.0), UP, 1);
        let mut out = Vec::new();
        t.triangles(&mut out);
        // One strip of 3 pairs: 6 vertices, 4 triangles; the newest pair opaque, the oldest at f = 1 (alpha 0).
        assert_eq!(out.len(), 4);
        assert_eq!(out[0].colors[0][3], 1.0);
        assert_eq!(out[3].colors[2][3], 0.0);
    }

    #[test]
    fn only_plain_surfaces_take_tracks() {
        assert!(surface_tracks(0.0, -1, "asphalt"));
        assert!(!surface_tracks(0.05, -1, "dirt"));
        assert!(!surface_tracks(0.0, 6, "water"));
        assert!(!surface_tracks(0.0, -1, "Prop"));
    }
}

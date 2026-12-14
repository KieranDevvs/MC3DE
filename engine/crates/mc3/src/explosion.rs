//! The explosion pool and its blasts (docs/formats/damage.md "Blasts"): FUN_001C2430's explosion objects (the gas
//! pumps' flag bit 1, Roar's shockwave, Pulse) and the blast spheres FUN_002BF9F0 starts for them, which push the
//! cars' hulls with force contacts (FUN_004A07C0) and reach their damage as a type-11 blow.
//!
//! Flag 2's sparks and body chunks (FUN_001C1938) are [`Explosion::throws`]. Not ported here: the objects' draws
//! (FUN_001C2700: the fireball FUN_001C2278 and its growth FUN_001C1F58, the light's flare FUN_001C1190, flag 8's
//! FUN_001C0698), the light itself (FUN_001C1830's ramp is [`Explosion::light`], unused until R-13 takes point
//! lights) and the shared sound emitter DAT_006145F4.

use glam::{Mat3, Vec3};

/// A blast sphere (the 12-slot pool DAT_006160A8, instance type 11, bound type 0x0E).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// The bound's centre (+0x50).
    pub centre: Vec3,
    /// +0x5C: S.
    pub strength: f32,
    /// +0x68: the distance floor m.
    pub floor: f32,
    /// +0x38: the radius, growing from r₀.
    pub radius: f32,
    /// +0x60: r₁.
    pub max_radius: f32,
    /// +0x64: the growth rate (m/s).
    pub rate: f32,
    /// +0x6C.
    pub growing: bool,
    /// +0x74: the time left.
    pub left: f32,
    /// +0x78: the strength's per-frame factor.
    pub factor: f32,
    /// +0xFC: the blast deals damage (FUN_001C2430 passes 1).
    pub harmful: bool,
}

impl Blast {
    /// FUN_002BF9F0(S, m, r₀, r₁, rate, …, centre, harmful): a non-positive m / r₀ / r₁ / rate takes the default 1 / 1
    /// / 20 / 160; the time left is (r₁ − r₀) / rate.
    pub fn new(strength: f32, m: f32, r0: f32, r1: f32, rate: f32, centre: Vec3, harmful: bool) -> Blast {
        let pick = |v: f32, d: f32| if 0.0 < v { v } else { d };
        let (r0, r1, rate) = (pick(r0, 1.0), pick(r1, 20.0), pick(rate, 160.0));
        Blast {
            centre,
            strength,
            floor: pick(m, 1.0),
            radius: r0,
            max_radius: r1,
            rate,
            growing: true,
            left: (r1 - r0) / rate,
            factor: 1.0,
            harmful,
        }
    }

    /// FUN_0049F990 once a frame: the time left drops by `dt` and S ·= the factor; false (the blast leaves the world,
    /// FUN_004E9718) once the time is below 0 or S is 0, else while growing the radius rises by rate · dt up to r₁.
    pub fn update(&mut self, dt: f32) -> bool {
        self.left -= dt;
        self.strength *= self.factor;
        if self.left < 0.0 || self.strength == 0.0 {
            return false;
        }
        if self.growing {
            self.radius += self.rate * dt;
            if self.max_radius < self.radius {
                self.radius = self.max_radius;
                self.growing = false;
            }
        }
        true
    }
}

/// One polygon of a type-3 bound in its own frame: the vertices (3, or 4), the stored normal and area word.
pub struct Polygon<'a> {
    pub vertices: &'a [Vec3],
    pub normal: Vec3,
    pub area: f32,
}

/// FUN_002390A8's nearest feature of a polygon to a sphere (centre `c`, radius `r`) whose centre is within `r` of
/// the polygon's plane: `(kind, P, depth)` with kind 2 the face, 1 an edge, 0 a vertex, P the nearest point and depth
/// r − |c − P| (r − h on the face); None (3) when it is farther than `r`.
pub fn nearest_feature(r: f32, c: Vec3, v: &[Vec3], n: Vec3) -> Option<(u8, Vec3, f32)> {
    let h = n.dot(c - v[0]);
    if r < h.abs() {
        return None;
    }
    let count = v.len();
    let mut flags = [0i8; 8];
    let mut inside = true;
    for i in 0..count {
        let (a, b) = (v[i], v[(i + 1) % count]);
        let e = b - a;
        let to_a = c - a;
        if 0.0 <= n.cross(e).dot(to_a) {
            flags[i] = 1;
            continue;
        }
        inside = false;
        if e.dot(to_a) < 0.0 {
            flags[i] = -1;
        } else if 0.0 < e.dot(c - b) {
            flags[i] = -2;
        } else if 0.0 < n.dot(to_a) {
            // The edge's region: the squared distance to the line from the three lengths.
            let (la, lb, le) = (to_a.length_squared(), (c - b).length_squared(), e.length_squared());
            let d2 = (((la + lb) * 2.0 - le) - (la - lb) * (la - lb) / le) * 0.25;
            let dist = if 0.0 < d2 {
                if r * r < d2 {
                    return None;
                }
                d2.sqrt()
            } else {
                0.0
            };
            let along = (la - d2) / le;
            let p = a + if 0.0 < along { e * along.sqrt() } else { Vec3::ZERO };
            return Some((1, p, r - dist));
        }
    }
    if inside {
        return Some((2, c - n * h, r - h));
    }
    // The vertex between an edge passed at its end (−2) and the next one before its start (−1).
    let i = (0..count).find(|&i| {
        let (f, g) = (flags[i], flags[(i + 1) % count]);
        !((f != -2 && g != -1) || f == g)
    })?;
    let p = v[(i + 1) % count];
    let d2 = (c - p).length_squared();
    if r * r < d2 {
        return None;
    }
    let dist = if 1e-6 < d2 { d2.sqrt() } else { 0.0 };
    Some((0, p, r - dist))
}

/// FUN_004A07C0 in the default mode (+0x8C = 0, no direction +0x88): the blast's force contacts on a type-3 bound
/// at `position` with rotation `rotation` (its local axes as columns). For each polygon with the local centre at a
/// height 0 < h < r over its plane and a nearest feature: with D = |c − P|, q = h / D when h < D, else 1; over the
/// polygon's vertices g = 1 / |c − v|², w = 1 − h² g; F = q · A · S · Σ w min(g, 1 / m²) / Σ w along the world
/// normal, at Σ w (P + e) / Σ w in world space, e = v − P (halved on a face) shortened to length h. Returns (point,
/// force on the blast); the bound's body takes the opposite (FUN_004DDE20).
pub fn hull_forces(blast: &Blast, position: Vec3, rotation: Mat3, polygons: &[Polygon]) -> Vec<(Vec3, Vec3)> {
    let c = rotation.transpose() * (blast.centre - position);
    let r = blast.radius;
    let inv_m2 = 1.0 / (blast.floor * blast.floor);
    let mut out = Vec::new();
    for poly in polygons {
        if poly.vertices.len() < 3 {
            continue;
        }
        let n = poly.normal;
        let h = n.dot(c - poly.vertices[0]);
        if !(0.0 < h && h < r) {
            continue;
        }
        let Some((kind, p, depth)) = nearest_feature(r, c, poly.vertices, n) else { continue };
        let d = r - depth;
        let q = if h < d { h / d } else { 1.0 };
        let (mut sum_w, mut sum_wg, mut at) = (0.0, 0.0, Vec3::ZERO);
        for &v in poly.vertices {
            let g = 1.0 / (c - v).length_squared();
            let w = 1.0 - h * h * g;
            sum_wg += w * g.min(inv_m2);
            let mut e = v - p;
            if kind == 2 {
                e *= 0.5;
            }
            let l2 = e.length_squared();
            if h * h < l2 {
                e *= (h * h / l2).sqrt();
            }
            sum_w += w;
            at += (e + p) * w;
        }
        if sum_w <= 0.0 {
            continue;
        }
        let f = q * poly.area * sum_wg / sum_w * blast.strength;
        out.push((rotation * (at / sum_w) + position, rotation * n * f));
    }
    out
}

/// An object of the explosion pool DAT_006145C8 (0x60 bytes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Explosion {
    /// +0x38: the scale.
    pub scale: f32,
    /// +0x34: the rate.
    pub rate: f32,
    /// +0x3C: the parts (1 fireball, 2 sparks and chunks, 4 light, 8 the empty one).
    pub flags: u32,
    /// The matrix's origin (+0x24..).
    pub origin: Vec3,
    /// +0x44: the clock.
    pub t: f32,
}

/// +0x40, set by FUN_001C2880: the life unit; the object is freed past 4 of them.
pub const LIFE: f32 = 5.0;

impl Explosion {
    /// FUN_001C27B8's clock: +0x44 += dt · rate; false (freed, +0x48 = 0) past +0x40 · 4.
    pub fn update(&mut self, dt: f32) -> bool {
        self.t += dt * self.rate;
        self.t <= LIFE * 4.0
    }

    /// FUN_001C1938 (flag 2), after the clock: while +0x44 is below 0.5, the point (the origin raised by 3 · +0x44)
    /// and the scale (+0x38) for two throws, each sparks FUN_001D5410(2 + rand, floor −1000, size scale, int(dt ·
    /// 1500), the point, velocity, spread, white → clear white) then 64 body chunks FUN_001BF9F8(3, 0, …, mask 7): first
    /// with velocity (0, 20, 0) and spread (30, 20, 30), then with both × the scale. See [`THROW_VELOCITY`].
    pub fn throws(&self) -> Option<(Vec3, f32)> {
        (self.flags & 2 != 0 && self.t < 0.5).then(|| (self.origin + Vec3::Y * (self.t * 3.0), self.scale))
    }

    /// FUN_001C1830 (flag 4): with u = t / +0x40 the intensity rises as u / 0.15, then falls by (u − 0.15) / 1.05 to 0
    /// at u = 1.2; the radius is 50 · intensity · scale. Returns (intensity, radius). Unused until the point lights
    /// (R-13) take it.
    #[allow(dead_code)]
    pub fn light(&self) -> (f32, f32) {
        let u = self.t / LIFE;
        let i = if u < 0.15 {
            u / 0.15
        } else if u < 1.2 {
            1.0 - (u - 0.15) / 1.050_000_1
        } else {
            0.0
        };
        (i, i * 50.0 * self.scale)
    }
}

/// FUN_001C1938's first throw's velocity and spread.
pub const THROW_VELOCITY: (Vec3, Vec3) = (Vec3::new(0.0, 20.0, 0.0), Vec3::new(30.0, 20.0, 30.0));

/// The two pools.
#[derive(Default)]
pub struct Explosions {
    /// DAT_006145C8: 8 objects.
    pub objects: [Option<Explosion>; 8],
    /// DAT_006160A8: 12 blasts.
    pub blasts: [Option<Blast>; 12],
}

impl Explosions {
    /// FUN_001C2430(scale, rate, strength, matrix, flags, …): the first free object (none: nothing); with strength > 0
    /// first a blast at the origin lowered 5 m with the defaults (FUN_002BF9F0(strength, −1, −1, −1, −1), harmful).
    pub fn start(&mut self, scale: f32, rate: f32, strength: f32, origin: Vec3, flags: u32) -> bool {
        let Some(slot) = self.objects.iter().position(|o| o.is_none()) else { return false };
        if 0.0 < strength {
            self.start_blast(Blast::new(strength, -1.0, -1.0, -1.0, -1.0, origin - Vec3::Y * 5.0, true));
        }
        self.objects[slot] = Some(Explosion { scale, rate, flags, origin, t: 0.0 });
        true
    }

    /// FUN_002BF9F0's slot: the first free one of 12 (none: no blast).
    pub fn start_blast(&mut self, blast: Blast) -> bool {
        let Some(slot) = self.blasts.iter_mut().find(|b| b.is_none()) else { return false };
        *slot = Some(blast);
        true
    }

    /// Once a frame: the blasts (FUN_002BF8F0, 0x1A38F4).
    pub fn update_blasts(&mut self, dt: f32) {
        for b in &mut self.blasts {
            if b.as_mut().is_some_and(|x| !x.update(dt)) {
                *b = None;
            }
        }
    }

    /// Once a frame: the objects (FUN_001C2CB0, 0x1A3914), returning the live objects' throws ([`Explosion::throws`]).
    pub fn update_objects(&mut self, dt: f32) -> Vec<(Vec3, f32)> {
        let mut out = Vec::new();
        for o in &mut self.objects {
            let Some(x) = o.as_mut() else { continue };
            if x.update(dt) {
                out.extend(x.throws());
            } else {
                *o = None;
            }
        }
        out
    }

    #[cfg(test)]
    fn update(&mut self, dt: f32) {
        self.update_blasts(dt);
        self.update_objects(dt);
    }

    /// FUN_001C2AF8: every object freed (the blasts run out on their own).
    pub fn clear(&mut self) {
        self.objects = [None; 8];
    }

    pub fn live_blasts(&self) -> impl Iterator<Item = &Blast> {
        self.blasts.iter().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gas_pump_blast_grows_for_its_life_and_leaves() {
        let mut e = Explosions::default();
        assert!(e.start(0.2, 4.0, 30000.0, Vec3::new(1.0, 2.0, 3.0), 7));
        let b = e.blasts[0].unwrap();
        assert_eq!(b.centre, Vec3::new(1.0, -3.0, 3.0));
        assert_eq!((b.floor, b.radius, b.max_radius, b.rate), (1.0, 1.0, 20.0, 160.0));
        assert!((b.left - 0.11875).abs() < 1e-6);
        e.update(0.05);
        assert!((e.blasts[0].unwrap().radius - 9.0).abs() < 1e-4);
        e.update(0.05);
        e.update(0.05);
        assert!(e.blasts[0].is_none());
        // The object lives 20 / rate = 5 s.
        for _ in 0..96 {
            e.update(0.05);
        }
        assert!(e.objects[0].is_some());
        e.update(0.05);
        e.update(0.05);
        assert!(e.objects[0].is_none());
    }

    #[test]
    fn pulse_keeps_its_own_radii() {
        let b = Blast::new(150000.0, 0.0, 40.0, 50.0, 80.0, Vec3::ZERO, true);
        assert_eq!((b.floor, b.radius, b.max_radius), (1.0, 40.0, 50.0));
        assert!((b.left - 0.125).abs() < 1e-6);
    }

    #[test]
    fn nearest_feature_finds_the_face_edge_and_vertex() {
        let sq = [Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0)];
        let n = Vec3::Y;
        let (k, p, d) = nearest_feature(2.0, Vec3::new(0.5, 1.0, 0.5), &sq, n).unwrap();
        assert_eq!((k, p), (2, Vec3::new(0.5, 0.0, 0.5)));
        assert!((d - 1.0).abs() < 1e-6);
        let (k, p, _) = nearest_feature(2.0, Vec3::new(0.5, 1.0, -0.5), &sq, n).unwrap();
        assert_eq!(k, 1);
        assert!((p - Vec3::new(0.5, 0.0, 0.0)).length() < 1e-5);
        let (k, p, _) = nearest_feature(2.0, Vec3::new(-0.5, 1.0, -0.5), &sq, n).unwrap();
        assert_eq!((k, p), (0, Vec3::ZERO));
        assert!(nearest_feature(1.2, Vec3::new(-1.0, 1.0, -1.0), &sq, n).is_none());
    }

    #[test]
    fn a_blast_pushes_the_face_away_along_its_normal() {
        let sq = [Vec3::new(-1.0, 0.0, -1.0), Vec3::new(-1.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 1.0), Vec3::new(1.0, 0.0, -1.0)];
        let poly = Polygon { vertices: &sq, normal: Vec3::Y, area: 4.0 };
        let mut b = Blast::new(1000.0, 1.0, 5.0, 20.0, 160.0, Vec3::new(0.0, 2.0, 0.0), true);
        let f = hull_forces(&b, Vec3::ZERO, Mat3::IDENTITY, std::slice::from_ref(&poly));
        assert_eq!(f.len(), 1);
        let (at, force) = f[0];
        assert!(at.length() < 1e-5);
        // h = 2 = D: q = 1; each corner g = 1 / 6, w = 1 − 4 / 6; F = 4 · 1000 · g = 666.67 along +y on the blast.
        assert!((force - Vec3::Y * (4.0 * 1000.0 / 6.0)).length() < 1e-2);
        // Below the plane, or out of reach, nothing.
        b.centre.y = -2.0;
        assert!(hull_forces(&b, Vec3::ZERO, Mat3::IDENTITY, std::slice::from_ref(&poly)).is_empty());
    }

    #[test]
    fn flag_2_throws_for_the_first_half_unit() {
        let mut e = Explosions::default();
        e.start(0.2, 4.0, 0.0, Vec3::ZERO, 7);
        assert!(e.blasts.iter().all(|b| b.is_none()));
        let t = e.update_objects(0.1);
        assert_eq!(t.len(), 1);
        assert!((t[0].0.y - 1.2).abs() < 1e-5 && t[0].1 == 0.2);
        assert!(e.update_objects(0.1).is_empty());
    }

    #[test]
    fn the_light_ramps_up_then_fades() {
        let mut e = Explosion { scale: 0.2, rate: 4.0, flags: 7, origin: Vec3::ZERO, t: 0.375 };
        assert!((e.light().0 - 0.5).abs() < 1e-6);
        e.t = 0.75;
        assert!((e.light().0 - 1.0).abs() < 1e-5);
        assert!((e.light().1 - 10.0).abs() < 1e-4);
        e.t = 6.0;
        assert_eq!(e.light().0, 0.0);
    }
}

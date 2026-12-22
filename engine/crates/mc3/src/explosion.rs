//! The explosion pool and its blasts (docs/formats/damage.md "Blasts"): FUN_001C2430's explosion objects (the gas
//! pumps' flag bit 1, Roar's shockwave, Pulse) and the blast spheres FUN_002BF9F0 starts for them, which push the
//! cars' hulls with force contacts (FUN_004A07C0) and reach their damage as a type-11 blow.
//!
//! Flag 2's sparks and body chunks (FUN_001C1938) are [`Explosion::throws`]; the draws FUN_001C2700 are the fireball
//! (flag 1, FUN_001C1F58 / FUN_001C2278: [`Explosion::fireball`]) and the light's flare (flag 4, FUN_001C1830 /
//! FUN_001C1190: [`Explosion::flare`]). The flag-4 "light" is only that flare: FUN_001C1830 feeds no light list.

use glam::{Mat3, Mat4, Vec2, Vec3};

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

/// FUN_004A07C0 in mode 1 (+0x8C, set by FUN_002BF9F0 at 0x2BFB90 for every blast of the pool; no direction +0x88):
/// the blast's force contacts on a type-3 bound at `position` with rotation `rotation` (its local axes as columns).
/// For each polygon with the local centre at a height 0 < h < r over its plane and a nearest feature within r: with p
/// the mean of its vertices, F = max(0, S · A · n · unit(c − p)) along the world normal, at p in world space
/// (0x4A0F5C..0x4A11B0). Returns (point, force on the blast); the bound's body takes the opposite (FUN_004DDE20).
pub fn hull_forces(blast: &Blast, position: Vec3, rotation: Mat3, polygons: &[Polygon]) -> Vec<(Vec3, Vec3)> {
    hull_contacts(blast, position, rotation, polygons).into_iter().map(|(at, f, _)| (at, f)).collect()
}

/// [`hull_forces`] with each contact's blast side point (+0x20), FUN_002390A8's c − r · unit(c − P): in the bound's own
/// frame, as FUN_004A07C0 leaves it.
fn hull_contacts(blast: &Blast, position: Vec3, rotation: Mat3, polygons: &[Polygon]) -> Vec<(Vec3, Vec3, Vec3)> {
    let c = rotation.transpose() * (blast.centre - position);
    let r = blast.radius;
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
        let Some((_, p, _)) = nearest_feature(r, c, poly.vertices, n) else { continue };
        let mean = poly.vertices.iter().sum::<Vec3>() / poly.vertices.len() as f32;
        let f = (blast.strength * poly.area * (c - mean).normalize_or_zero().dot(n)).max(0.0);
        out.push((rotation * mean + position, rotation * n * f, c - (c - p).normalize_or(n) * r));
    }
    out
}

/// One view's live objects in draw order (FUN_001C2D10), each with the words flag 8's smoke finds at its unwritten
/// sp+0x104..0x10C (damage.md "The smoke's stale translation"): after an object with flag 4 the flare's up axis
/// (FUN_001C1190 sp+0x1D4..0x1DC = its billboard's up.y, up.z and w = 0), else 0. Read live in both cases.
pub fn stale_translation(objects: &[Option<Explosion>], up: Vec3) -> impl Iterator<Item = (&Explosion, Vec3)> {
    let mut stale = Vec3::ZERO;
    objects.iter().flatten().map(move |o| {
        // The object's own flare (flag 4) is drawn before its smoke (flag 8), FUN_001C2700.
        if o.flags & 4 != 0 {
            stale = Vec3::new(up.y, up.z, 0.0);
        }
        (o, stale)
    })
}

/// A blast pair as the contact callbacks see it.
#[derive(Clone, Copy, Debug)]
pub struct BlastHit {
    /// Σ −F · dt over the pair's force contacts, the car's side (FUN_004A3B30).
    pub impulse: Vec3,
    /// The contacts' summed normals (+0x38), normalised; the first one when the sum is under 0.001.
    pub normal: Vec3,
    /// The first contact's point on the car (+0x2C), world space.
    pub point: Vec3,
    /// The blast's centre (+0x34) and +0xFC.
    pub centre: Vec3,
    pub harmful: bool,
}

/// The impulse FUN_002D2CC8 hands to the damage response for a harmful blast (0x2D3DA8..0x2D3EEC): the pair's own
/// only gives the direction; its length is 3.2 · MaxDamage · `scale` (the damage object's vt+0x1C) · clamp(1 − d / 20,
/// 0, 1), d the distance from the car's origin to the blast's centre.
pub fn damage_impulse(impulse: Vec3, distance: f32, max_damage: f32, scale: f32) -> Vec3 {
    impulse.normalize_or_zero() * ((1.0 - distance / 20.0).clamp(0.0, 1.0) * 3.2 * max_damage * scale)
}

/// A bound a blast's sphere meets, by the other's type (FUN_0046C8D0), in world space.
/// Types 2 (through FUN_004A0798) and 3 are [`hull_forces`].
pub enum Target {
    /// Type 0 (FUN_004A00A8): its centre (the matrix origin, FUN_0046BCD0) and radius (+0x38). No exported prop or
    /// traffic bound is a sphere yet.
    #[allow(dead_code)]
    Sphere { centre: Vec3, radius: f32 },
    /// Type 1 (FUN_004A0368): the matrix origin (+0x24), its y row (+0x0C), the radius +0x4C and length +0x50.
    Capsule { origin: Vec3, axis: Vec3, radius: f32, length: f32 },
}

/// The sphere's contact with d = c − the other's centre (FUN_004A00A8, mode 1): none when |d|² is 0; D² = max(|d|²,
/// r_o², m²), n = d / D at c − r · n. F = S · π · (r_o² − (D² − r_o² − r²)² / 4D²) for r < D, the area of the circle the
/// two spheres meet in, else S · π · r_o² · (1 − r_o² / D²); never below 0.
fn sphere_contact(blast: &Blast, d: Vec3, r_o: f32) -> Option<(Vec3, Vec3)> {
    let d2 = d.length_squared();
    if d2 <= 0.0 {
        return None;
    }
    let (r2, o2) = (blast.radius * blast.radius, r_o * r_o);
    let big = d2.max(o2).max(blast.floor * blast.floor);
    let n = d / big.sqrt();
    let area = if r2 < big { o2 - (big - o2 - r2).powi(2) / (4.0 * big) } else { o2 * (1.0 - o2 / big) };
    let f = (blast.strength * std::f32::consts::PI * area).max(0.0);
    Some((blast.centre - n * blast.radius, n * f))
}

/// The blast's force contacts on `target` in mode 1: (point, force on the blast); the other
/// body takes the opposite (FUN_004DDE20). The sphere has no overlap test of its own; the capsule takes each end
/// p₀ / p₁ = origin ∓ y · length / 2 with 0 < |c − p|² < (r + r_o)² as a sphere's contact (index 0 / 1).
pub fn forces(blast: &Blast, target: &Target) -> Vec<(Vec3, Vec3)> {
    match *target {
        Target::Sphere { centre, radius } => sphere_contact(blast, blast.centre - centre, radius).into_iter().collect(),
        Target::Capsule { origin, axis, radius, length } => {
            let reach = (blast.radius + radius) * (blast.radius + radius);
            [origin - axis * (length * 0.5), origin + axis * (length * 0.5)]
                .into_iter()
                .filter_map(|p| {
                    let d = blast.centre - p;
                    let d2 = d.length_squared();
                    (0.0 < d2 && d2 < reach).then(|| sphere_contact(blast, d, radius)).flatten()
                })
                .collect()
        }
    }
}

/// FUN_003A8380: a polygon's normal unit((v₂ − v₁) × (v₀ − v₁)) and area |(v₂ − v₁) × (v₀ − v₁)| / 2, plus
/// |(v₀ − v₃) × (v₂ − v₃)| / 2 for a quad (the area word before its low byte takes the material).
pub fn polygon_plane(v: &[Vec3]) -> (Vec3, f32) {
    let c = (v[2] - v[1]).cross(v[0] - v[1]);
    let mut area = c.length() * 0.5;
    if v.len() == 4 {
        area += (v[0] - v[3]).cross(v[2] - v[3]).length() * 0.5;
    }
    (c.normalize_or_zero(), area)
}

/// The corner table DAT_006D9138 (filled at start-up by 0x475174).
pub const BOX_CORNERS: [[f32; 3]; 8] = [
    [0.5, 0.5, 0.5],
    [-0.5, 0.5, 0.5],
    [-0.5, -0.5, 0.5],
    [0.5, -0.5, 0.5],
    [0.5, 0.5, -0.5],
    [-0.5, 0.5, -0.5],
    [-0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5],
];

/// The box's quads, the constant index table 0x667840.
pub const BOX_QUADS: [[usize; 4]; 6] = [[4, 0, 3, 7], [2, 1, 5, 6], [1, 0, 4, 5], [7, 3, 2, 6], [3, 0, 1, 2], [5, 4, 7, 6]];

/// A box bound's inline polygon layout (FUN_0046DB00): vertex i = corner i × size + centroid, the six quads with
/// FUN_003A8380's outward normal and area word, its low byte the material byte 0 (0x46D784).
#[derive(Clone, Debug, PartialEq)]
pub struct BoxQuads {
    pub quads: [[Vec3; 4]; 6],
    pub normals: [Vec3; 6],
    pub areas: [f32; 6],
}

impl BoxQuads {
    /// The layout of a box of `size` about `centroid`.
    pub fn new(size: Vec3, centroid: Vec3) -> BoxQuads {
        let v = BOX_CORNERS.map(|c| Vec3::from(c) * size + centroid);
        let quads = BOX_QUADS.map(|q| q.map(|i| v[i]));
        let planes = quads.map(|q| polygon_plane(&q));
        BoxQuads { quads, normals: planes.map(|p| p.0), areas: planes.map(|p| f32::from_bits(p.1.to_bits() & !0xFF)) }
    }
}

/// A bound part as a blast meets it, in its own frame: a capsule along y, or polygons (vertices, normal, area word).
#[derive(Clone, Debug)]
pub enum Part {
    Capsule { radius: f32, length: f32 },
    Polygons(Vec<(Vec<Vec3>, Vec3, f32)>),
}

impl Part {
    /// A box of `size` about `centroid`: its inline quads ([`BoxQuads`]).
    pub fn boxed(size: Vec3, centroid: Vec3) -> Part {
        let b = BoxQuads::new(size, centroid);
        Part::Polygons((0..6).map(|i| (b.quads[i].to_vec(), b.normals[i], b.areas[i])).collect())
    }

    /// A polygon bound's polygons by vertex indices, each with its stored normal and area word or, without one,
    /// FUN_003A8380's with the material byte `material` in the area word's low byte.
    pub fn polygons<'a>(vertices: &[Vec3], polygons: impl Iterator<Item = (&'a [u32], Option<(Vec3, f32)>, Option<u8>)>) -> Part {
        Part::Polygons(
            polygons
                .filter_map(|(idx, stored, material)| {
                    let v: Vec<Vec3> = idx.iter().filter_map(|&i| vertices.get(i as usize).copied()).collect();
                    if v.len() < 3 {
                        return None;
                    }
                    let (n, a) = stored.unwrap_or_else(|| {
                        let (n, a) = polygon_plane(&v);
                        (n, material.map_or(a, |m| f32::from_bits(a.to_bits() & !0xFF | m as u32)))
                    });
                    Some((v, n, a))
                })
                .collect(),
        )
    }

    /// The blast's force contacts (point, force on the blast) on this part placed at `m` (no scale).
    pub fn forces(&self, blast: &Blast, m: Mat4) -> Vec<(Vec3, Vec3)> {
        self.contacts(blast, m).into_iter().map(|(at, f, _)| (at, f)).collect()
    }

    /// [`Self::forces`] with the contacts' +0x20: a capsule's is the same point, a polygon's is in the part's frame.
    pub fn contacts(&self, blast: &Blast, m: Mat4) -> Vec<(Vec3, Vec3, Vec3)> {
        match self {
            Part::Capsule { radius, length } => {
                let t = Target::Capsule { origin: m.w_axis.truncate(), axis: m.y_axis.truncate(), radius: *radius, length: *length };
                forces(blast, &t).into_iter().map(|(at, f)| (at, f, at)).collect()
            }
            Part::Polygons(list) => {
                let polys: Vec<Polygon> = list.iter().map(|(v, n, a)| Polygon { vertices: v, normal: *n, area: *a }).collect();
                hull_contacts(blast, m.w_axis.truncate(), Mat3::from_mat4(m), &polys)
            }
        }
    }
}

/// A sprite's centre, size and GS colour bytes.
pub type Sprite = (Vec3, f32, [u8; 4]);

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
    /// The matrix's rows +0x00..+0x20 as columns (the local axes in the world).
    pub rotation: Mat3,
    /// +0x44: the clock.
    pub t: f32,
    /// +0x30: the owner (a racer index, 0 the player), whose body's velocity carries flag 8's smoke.
    pub owner: Option<usize>,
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
    /// at u = 1.2; the flare's half-size (+0x14) is 50 · intensity · scale. Returns (intensity, half-size).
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

impl Explosion {
    /// The world point of a point in the object's frame (FUN_0023E2B8 with the object's matrix).
    fn world(&self, p: Vec3) -> Vec3 {
        self.rotation * p + self.origin
    }

    /// The fireball's growth +0x9CC (FUN_001C1F58): with u = t / +0x40, below 1 the Hermite shape 2 · (3u² − 2u³) +
    /// DAT_006145BC (6) · (u³ − 2u² + u) + DAT_006145C0 (1) · (u³ − u²), past it 2 + (u − 1); × 5.
    pub fn growth(&self) -> f32 {
        let u = self.t / LIFE;
        let (f8, f9) = if u <= 1.0 {
            let (u2, u3) = (u * u, u * u * u);
            let h = u3 * -2.0 + u2 * 3.0;
            (h + h, FIREBALL_A * ((u3 - (u2 + u2)) + u) + FIREBALL_B * (u3 - u2))
        } else {
            (2.0, FIREBALL_B * (u - 1.0))
        };
        (f9 + f8) * 5.0
    }

    /// Flag 1's fireball (FUN_001C1F58's update, FUN_001C2278's draw), one sprite per puff: the world centre, the
    /// sprite size w (+0x30C = +0x9CC · scale; VU1 program 21 draws a view-aligned square of half-size w) and
    /// the packed colour (ramp RGB, alpha (a + 1) >> 1). Each puff's disc point (x, y, 0) is turned about z by
    /// −0.75 · t, moved 1 along x and turned about y by its angle; the colour index is (y + 1) / 2 + 1 − (2t + its
    /// offset) / +0x40 clamped to 0..1, with y the previous puff's turned y (the first takes DAT_006BBC20's 0: the
    /// update reuses its stack vector); the alpha a is 127, past u = 1 fading as (1 − (u − 1)) · 127 to 0 at u = 2. The
    /// draw's matrix scales the points by +0x9CC, raises them by 3 · t · +0x9C4 (2), scales all by the object's scale
    /// and puts them under the object's matrix.
    pub fn fireball(&self, puffs: &[Puff], ramp: &[u8]) -> Vec<(Vec3, f32, [u8; 4])> {
        let size = self.growth();
        let u = self.t / LIFE;
        let a = if u < 1.0 {
            127
        } else {
            let f = u - 1.0;
            let f = if 1.0 < f { 0.0 } else { 1.0 - f };
            (f * 127.0) as i32 & 0xFF
        };
        let alpha = ((a + 1) >> 1) as u8;
        let mut prev_y = 0.0;
        let mut out = Vec::with_capacity(puffs.len());
        for p in puffs {
            let c = ((prev_y + 1.0) * 0.5 + (1.0 - (self.t + self.t + p.offset) / LIFE)).min(1.0).max(0.0);
            let k = (c * 255.0) as usize * 4;
            let rgb = ramp.get(k..k + 3).map_or([255; 3], |b| [b[0], b[1], b[2]]);
            let (s, cs) = (-self.t * 0.75).sin_cos();
            let (x, y) = (p.disc.x * cs - p.disc.y * s, p.disc.x * s + p.disc.y * cs);
            let x = x + 1.0;
            let (s, cs) = p.turn.sin_cos();
            let local = Vec3::new(x * cs, y, -x * s);
            prev_y = y;
            let at = self.world((local * size + Vec3::Y * (self.t * 3.0 * 2.0)) * self.scale);
            out.push((at, size * self.scale, [rgb[0], rgb[1], rgb[2], alpha]));
        }
        out
    }

    /// Flag 4's flare (FUN_001C1190 with FUN_001C1830's values): the world point (0, 6t · scale, 0) in the object's
    /// frame, the half-size and the colour 0x3F7F7F with alpha (int(intensity · 255) + 1) >> 1. The draw is a strip of
    /// `fx_hlight_glow` along the camera's rows (right r, up u): P + r − u, P + r + u, P − r − u, P − r + u with UVs
    /// (0, 0), (0, 1), (1, 0), (1, 1), additive (FUN_0052ECB8(2, 0x80)).
    pub fn flare(&self) -> (Vec3, f32, [u8; 4]) {
        let (i, half) = self.light();
        let at = self.world(Vec3::Y * (self.t * 3.0 * 2.0 * self.scale));
        (at, half, [0x7F, 0x7F, 0x3F, ((((i * 255.0) as i32 & 0xFF) + 1) >> 1) as u8])
    }

    /// Flag 8's ring (FUN_001C0698, Roar's shockwave; damage.md "Explosion draws"): while u / +0x40 < 1 (u the clock
    /// +0x44), the `fx_shockwave_roar_2` torus under rows x = unit(z × up) · 30u, y = up · (4 + 10u), z = unit(up × x) ·
    /// 30u (z the sub-object's start z row, up (0, 1, 0)) at the origin + (0, 0.5, 0), and the GS base colour's alpha
    /// byte (((int)((1 − u / +0x40) · 0.25 · 255) & 0xFF) + 1) >> 1 (colour 0xFFFFFF).
    pub fn shockwave_ring(&self) -> Option<(Mat4, u8)> {
        let f = self.t / LIFE;
        if self.flags & 8 == 0 || 1.0 <= f {
            return None;
        }
        let z = self.rotation.col(2);
        let x = z.cross(Vec3::Y).normalize_or_zero();
        let zz = Vec3::Y.cross(x).normalize_or_zero();
        let (w, h) = (self.t * 30.0, self.t * 10.0 + 4.0);
        let m = Mat4::from_cols((x * w).extend(0.0), (Vec3::Y * h).extend(0.0), (zz * w).extend(0.0), (self.origin + Vec3::Y * 0.5).extend(1.0));
        Some((m, (((((1.0 - f) * 0.25 * 255.0) as i32 & 0xFF) + 1) >> 1) as u8))
    }

    /// Flag 8's smoke (FUN_001C0698) while u < 2: int(30u · 2π · 0.25 · 0.1) spawns of the `roarPtx` emitter a draw
    /// (none from u = 2 or without flag 8).
    pub fn shockwave_smoke_count(&self) -> usize {
        if self.flags & 8 == 0 || 2.0 <= self.t {
            return 0;
        }
        (self.t * 30.0 * std::f32::consts::TAU * 0.25 * 0.1).max(0.0) as usize
    }

    /// One spawn of flag 8's smoke (FUN_001C0698's loop, 0x1C0B70..): (−z) turned by a = (2r − 1) · π/4 about the y
    /// row (FUN_0023F578), × 30u, + the origin: the front quarter of a ring of radius 30u. `rand` is this spawn's
    /// `rand()` on the shared seed DAT_006D5558, drawn before the emitter's own spawn (vt+0x18) draws, so the caller
    /// interleaves them per spawn as the loop does. The turn's translation words sp+0x104..0x10C are never written
    /// (FUN_0023F578 fills the 3 × 3 only) but added, × 30u: `stale`, [`stale_translation`].
    pub fn shockwave_smoke_at(&self, rand: u32, stale: Vec3) -> Vec3 {
        let r = (rand & 0x7FFF) as f32 * (1.0 / 32768.0);
        let a = (r + r - 1.0) * std::f32::consts::FRAC_PI_4;
        let (y, z) = (self.rotation.col(1), self.rotation.col(2));
        let axis = y.normalize_or_zero();
        let turned = if axis == Vec3::ZERO { -z } else { Mat3::from_axis_angle(axis, a) * -z };
        (turned + stale) * (self.t * 30.0) + self.origin
    }
}

/// Which draws spawn flag 8's smoke (FUN_001C0698 runs in the view draw FUN_005116C0 → FUN_001C2D10, 0x511CE0, which
/// FUN_001A2998 calls at 0x1A2AF4 every frame with the player list DAT_0061B1E0, paused or not; only the front end,
/// DAT_00619958 +4 = 7, skips it at 0x511CD8). The port spawns an updated frame's in its tick, right after the
/// objects' update (the game's draw follows that frame's update); a draw with no tick since the last (the pause,
/// a held replay, the editor's pause) spawns its own, with the clock unchanged, as the game's paused draws do.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmokeDraws {
    ticked: bool,
}

impl SmokeDraws {
    /// A tick spawned the frame's smoke.
    pub fn ticked(&mut self) {
        self.ticked = true;
    }

    /// The frame's draw: true when it spawns the smoke itself (no tick since the last draw).
    pub fn draw(&mut self) -> bool {
        !std::mem::take(&mut self.ticked)
    }
}

/// DAT_006145BC / DAT_006145C0: the fireball growth's Hermite tangents (read only).
const FIREBALL_A: f32 = 6.0;
const FIREBALL_B: f32 = 1.0;

/// A fireball puff (FUN_001C1C78, 64 per fireball +0x9C0): the disc point +0 (FUN_001C6C50 of the base-2 and base-3
/// Halton values), the angle +8 (2π × the base-5 value) and the colour offset +0x880 (rand · 0.25).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puff {
    pub disc: Vec2,
    pub turn: f32,
    pub offset: f32,
}

/// FUN_001C6788 / FUN_001C6840: an incremental Halton sequence of base b started at index 1 (value 1 / b).
struct Halton {
    x: f32,
    step: f32,
}

impl Halton {
    fn new(base: u32) -> Halton {
        let step = 1.0 / base as f32;
        Halton { x: step, step }
    }

    fn next(&mut self) -> f32 {
        let mut r = 0.9999999 - self.x;
        if r <= 0.0 {
            r = 0.1;
        }
        if self.step < r {
            self.x += self.step;
        } else {
            let mut h = self.step;
            let mut hh = h * self.step;
            while r <= hh {
                h = hh;
                hh = h * self.step;
            }
            self.x += (h + hh) - 1.0;
        }
        self.x
    }
}

/// FUN_001C1C78's 64 puffs (the explosion pool's set-up FUN_001C2B28, at the race load): Halton generators of bases 2,
/// 3 and 5, per puff (u, v, w) from them, then a `rand()` draw for the colour offset; the disc point is √v · (cos 2πu,
/// sin 2πu) (FUN_001C6C50).
pub fn puffs(rand: &mut impl FnMut() -> u32) -> Vec<Puff> {
    let (mut g2, mut g3, mut g5) = (Halton::new(2), Halton::new(3), Halton::new(5));
    (0..64)
        .map(|_| {
            let (u, v, w) = (g2.next(), g3.next(), g5.next());
            let offset = rand() as f32 * 3.0517578e-05 * 0.25;
            let r = if 0.0 < v { v.sqrt() } else { 0.0 };
            let a = u * std::f32::consts::TAU;
            Puff { disc: Vec2::new(r * a.cos(), r * a.sin()), turn: w * std::f32::consts::PI + w * std::f32::consts::PI, offset }
        })
        .collect()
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
    /// Each object's fireball puffs (+0x4C, built once by FUN_001C2B28; empty: no fireball drawn).
    pub puffs: Vec<Vec<Puff>>,
}

impl Explosions {
    /// FUN_001C2430(scale, rate, strength, matrix, flags, …): the first free object (none: nothing); with strength > 0
    /// first a blast at the origin lowered 5 m with the defaults (FUN_002BF9F0(strength, −1, −1, −1, −1), harmful).
    /// Returns false when no object was free; otherwise the shared voice DAT_006145F4 was moved to the origin and
    /// played (the caller plays it).
    pub fn start(&mut self, scale: f32, rate: f32, strength: f32, rotation: Mat3, origin: Vec3, flags: u32) -> bool {
        self.start_owned(scale, rate, strength, rotation, origin, flags, None).is_some()
    }

    /// [`Self::start`] with the owner (+0x30), returning the object's slot (FUN_001C2430's return).
    #[allow(clippy::too_many_arguments)]
    pub fn start_owned(&mut self, scale: f32, rate: f32, strength: f32, rotation: Mat3, origin: Vec3, flags: u32, owner: Option<usize>) -> Option<usize> {
        let slot = self.objects.iter().position(|o| o.is_none())?;
        if 0.0 < strength {
            self.start_blast(Blast::new(strength, -1.0, -1.0, -1.0, -1.0, origin - Vec3::Y * 5.0, true));
        }
        self.objects[slot] = Some(Explosion { scale, rate, flags, origin, rotation, t: 0.0, owner });
        Some(slot)
    }

    /// FUN_001C2B28's eight objects' fireballs, in pool order, each with its 64 `rand()` draws.
    pub fn build_puffs(&mut self, rand: &mut impl FnMut() -> u32) {
        self.puffs = (0..8).map(|_| puffs(rand)).collect();
    }

    /// Pool object `k`'s draws (FUN_001C2D10 → FUN_001C2700): the fireball's sprites (flag 1) and the flare (flag 4).
    pub fn draws(&self, k: usize, ramp: &[u8]) -> (Vec<Sprite>, Option<Sprite>) {
        let Some(o) = self.objects[k] else { return Default::default() };
        let fire = if o.flags & 1 != 0 { o.fireball(self.puffs.get(k).map_or(&[][..], |p| &p[..]), ramp) } else { Vec::new() };
        (fire, (o.flags & 4 != 0).then(|| o.flare()))
    }

    /// FUN_002BF9F0's slot: the first free one of 12 (none: no blast).
    pub fn start_blast(&mut self, blast: Blast) -> bool {
        self.start_blast_slot(blast).is_some()
    }

    /// [`Self::start_blast`], returning the pool slot.
    pub fn start_blast_slot(&mut self, blast: Blast) -> Option<usize> {
        let slot = self.blasts.iter().position(|b| b.is_none())?;
        self.blasts[slot] = Some(blast);
        Some(slot)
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

    /// The live blasts but the one in slot `own`.
    pub fn live_blasts_but(&self, own: Option<usize>) -> impl Iterator<Item = &Blast> {
        self.blasts.iter().enumerate().filter(move |&(k, _)| Some(k) != own).filter_map(|(_, b)| b.as_ref())
    }

    pub fn live_blasts(&self) -> impl Iterator<Item = &Blast> {
        self.blasts.iter().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_has_outward_quads_of_its_face_areas() {
        let b = BoxQuads::new(Vec3::new(2.0, 4.0, 6.0), Vec3::new(1.0, 0.0, 0.0));
        let out = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
        let area = [24.0, 24.0, 12.0, 12.0, 8.0, 8.0];
        for i in 0..6 {
            assert!((b.normals[i] - out[i]).length() < 1e-6, "quad {i}: {:?}", b.normals[i]);
            assert!((b.areas[i] - area[i]).abs() < 1e-4, "quad {i}: {}", b.areas[i]);
            assert_eq!(b.areas[i].to_bits() & 0xFF, 0);
        }
        // A blast 2 m off the +x face (at x = 2) pushes it along −x on the blast's side only.
        let mut blast = Blast::new(1000.0, -1.0, -1.0, -1.0, -1.0, Vec3::new(4.0, 0.0, 0.0), true);
        blast.radius = 3.0;
        let polys: Vec<Polygon> = (0..6).map(|i| Polygon { vertices: &b.quads[i], normal: b.normals[i], area: b.areas[i] }).collect();
        let f = hull_forces(&blast, Vec3::ZERO, Mat3::IDENTITY, &polys);
        assert_eq!(f.len(), 1);
        assert!(0.0 < f[0].1.x && f[0].1.y.abs() < 1e-3 && f[0].1.z.abs() < 1e-3);
    }

    #[test]
    fn the_sphere_and_capsule_forces_take_the_spheres_meeting_circle() {
        use std::f32::consts::PI;
        let blast = Blast::new(1000.0, 2.0, 10.0, -1.0, -1.0, Vec3::new(10.0, 0.0, 0.0), true);
        // A unit sphere 10 m away, r = D = 10: F = S · π · (1 − 1 / 100) along +x, at c − r · n.
        let f = forces(&blast, &Target::Sphere { centre: Vec3::ZERO, radius: 1.0 });
        assert!((f[0].1 - Vec3::X * (1000.0 * PI * 0.99)).length() < 1e-2);
        assert!(f[0].0.length() < 1e-5);
        // Not reached far enough: r = 9.5, D² = 100: 1 − (100 − 1 − 90.25)² / 400; not reached at all: 0.
        let grown = |radius: f32| Blast { radius, ..blast };
        let f = forces(&grown(9.5), &Target::Sphere { centre: Vec3::ZERO, radius: 1.0 });
        assert!((f[0].1.x - 1000.0 * PI * (1.0 - 8.75f32.powi(2) / 400.0)).abs() < 1e-1);
        assert_eq!(forces(&grown(5.0), &Target::Sphere { centre: Vec3::ZERO, radius: 1.0 })[0].1, Vec3::ZERO);
        // Within the floor m = 2: D² = 4, n shorter than unit.
        let f = forces(&blast, &Target::Sphere { centre: Vec3::new(9.0, 0.0, 0.0), radius: 1.0 });
        assert!((f[0].1 - Vec3::X * 0.5 * (1000.0 * PI * 0.75)).length() < 1e-2);
        // A capsule: only the end within r + r_o has a contact.
        let f = forces(&grown(5.0), &Target::Capsule { origin: Vec3::new(10.0, -5.0, 0.0), axis: Vec3::Y, radius: 1.0, length: 6.0 });
        assert_eq!(f.len(), 1);
        assert!((f[0].1 - Vec3::Y * (1000.0 * PI * 0.75)).length() < 1e-2);
    }

    #[test]
    fn a_blast_damages_by_distance() {
        let j = Vec3::new(0.0, 5.0, 0.0);
        assert!((damage_impulse(j, 5.0, 1000.0, 1.0) - Vec3::Y * 2400.0).length() < 1e-2);
        assert_eq!(damage_impulse(j, 25.0, 1000.0, 1.0), Vec3::ZERO);
        assert_eq!(damage_impulse(Vec3::ZERO, 5.0, 1000.0, 1.0), Vec3::ZERO);
    }

    #[test]
    fn a_gas_pump_blast_grows_for_its_life_and_leaves() {
        let mut e = Explosions::default();
        assert!(e.start(0.2, 4.0, 30000.0, Mat3::IDENTITY, Vec3::new(1.0, 2.0, 3.0), 7));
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
    fn a_pulse_spares_its_own_car() {
        let mut e = Explosions::default();
        let slot = e.start_blast_slot(Blast::new(150000.0, 0.0, 40.0, 50.0, 80.0, Vec3::ZERO, false));
        e.start_blast(Blast::new(1.0, 0.0, 0.0, 0.0, 0.0, Vec3::ONE, true));
        assert_eq!(e.live_blasts_but(slot).map(|b| b.strength).collect::<Vec<_>>(), [1.0]);
        assert_eq!(e.live_blasts_but(None).count(), 2);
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
        // Over the middle: F = S · A along +y on the blast, whatever the height.
        assert!((force - Vec3::Y * 4000.0).length() < 1e-2);
        // 2 m aside: the cosine to the face's middle.
        b.centre.x = 2.0;
        let (at, force) = hull_forces(&b, Vec3::ZERO, Mat3::IDENTITY, std::slice::from_ref(&poly))[0];
        assert!(at.length() < 1e-5 && (force.y - 4000.0 * 0.5f32.sqrt()).abs() < 1e-1);
        b.centre.x = 0.0;
        // Below the plane, or out of reach, nothing.
        b.centre.y = -2.0;
        assert!(hull_forces(&b, Vec3::ZERO, Mat3::IDENTITY, std::slice::from_ref(&poly)).is_empty());
    }

    #[test]
    fn flag_2_throws_for_the_first_half_unit() {
        let mut e = Explosions::default();
        e.start(0.2, 4.0, 0.0, Mat3::IDENTITY, Vec3::ZERO, 7);
        assert!(e.blasts.iter().all(|b| b.is_none()));
        let t = e.update_objects(0.1);
        assert_eq!(t.len(), 1);
        assert!((t[0].0.y - 1.2).abs() < 1e-5 && t[0].1 == 0.2);
        assert!(e.update_objects(0.1).is_empty());
    }

    #[test]
    fn the_light_ramps_up_then_fades() {
        let mut e = Explosion { scale: 0.2, rate: 4.0, flags: 7, origin: Vec3::ZERO, rotation: Mat3::IDENTITY, t: 0.375, owner: None };
        assert!((e.light().0 - 0.5).abs() < 1e-6);
        e.t = 0.75;
        assert!((e.light().0 - 1.0).abs() < 1e-5);
        assert!((e.light().1 - 10.0).abs() < 1e-4);
        e.t = 6.0;
        assert_eq!(e.light().0, 0.0);
    }

    #[test]
    fn halton_runs_in_its_base() {
        let mut h = Halton::new(2);
        let v: Vec<f32> = (0..4).map(|_| h.next()).collect();
        assert!((v[0] - 0.25).abs() < 1e-6 && (v[1] - 0.75).abs() < 1e-6 && (v[2] - 0.125).abs() < 1e-6 && (v[3] - 0.625).abs() < 1e-6, "{v:?}");
        let mut h = Halton::new(3);
        assert!((h.next() - 2.0 / 3.0).abs() < 1e-6 && (h.next() - 1.0 / 9.0).abs() < 1e-6);
    }

    #[test]
    fn the_fireball_grows_then_fades() {
        let mut e = Explosion { scale: 0.2, rate: 4.0, flags: 7, origin: Vec3::ZERO, rotation: Mat3::IDENTITY, t: 0.0, owner: None };
        assert_eq!(e.growth(), 0.0);
        e.t = 5.0;
        assert!((e.growth() - 10.0).abs() < 1e-5);
        e.t = 10.0;
        assert!((e.growth() - 15.0).abs() < 1e-5);
        let mut seed = 1u32;
        let puffs = puffs(&mut || {
            seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
            (seed >> 16) & 0x7FFF
        });
        assert_eq!(puffs.len(), 64);
        assert!(puffs.iter().all(|p| p.disc.length() <= 1.0 && (0.0..0.25).contains(&p.offset)));
        let ramp: Vec<u8> = (0..256u32).flat_map(|i| [i as u8, 0, 0, 0]).collect();
        e.t = 5.0;
        let f = e.fireball(&puffs, &ramp);
        assert_eq!(f.len(), 64);
        assert!(f.iter().all(|s| s.1 == 2.0 && s.2[3] == 64));
        // Every puff lies within the ring of radius 2 (around x = 1) scaled by 10 · 0.2, raised by 6t · 0.2 = 6.
        assert!(f.iter().all(|s| (s.0 - Vec3::Y * 6.0).length() <= 4.0 + 1e-4));
        e.t = 7.5;
        assert!(e.fireball(&puffs, &ramp).iter().all(|s| s.2[3] == 32));
        let (at, half, c) = e.flare();
        assert_eq!(at, Vec3::Y * 9.0);
        assert_eq!((half, c[3]), (e.light().1, ((((e.light().0 * 255.0) as i32 & 0xFF) + 1) >> 1) as u8));
    }

    /// Roar's shockwave (FUN_001C2430(0.4, 3, 0, …, 8)): the ring grows 30 m wide and 10 m taller per clock unit and
    /// fades from alpha 32 to 0 at u = 5; the smoke spawns int(30u · π/20) points 30u ahead, within ±45°.
    #[test]
    fn roar_shockwave_ring_and_smoke() {
        let o = Explosion { scale: 0.4, rate: 3.0, flags: 8, origin: Vec3::new(1.0, 2.0, 3.0), rotation: Mat3::IDENTITY, t: 1.0, owner: None };
        let (m, a) = o.shockwave_ring().unwrap();
        assert_eq!(a, 26);
        // x = z × up: with z forward-back (0, 0, 1) the basis is mirrored (x = −x̂), as the exe builds it.
        assert!((m.x_axis.truncate() - Vec3::new(-30.0, 0.0, 0.0)).length() < 1e-4, "{m:?}");
        assert!((m.y_axis.truncate() - Vec3::new(0.0, 14.0, 0.0)).length() < 1e-4);
        assert!((m.z_axis.truncate() - Vec3::new(0.0, 0.0, 30.0)).length() < 1e-4);
        assert_eq!(m.w_axis.truncate(), Vec3::new(1.0, 2.5, 3.0));
        assert_eq!(Explosion { t: 0.0, ..o }.shockwave_ring().unwrap().1, 32);
        assert!(Explosion { t: 5.0, ..o }.shockwave_ring().is_none());
        assert!(Explosion { flags: 7, ..o }.shockwave_ring().is_none());
        assert_eq!(o.shockwave_smoke_count(), 4);
        for k in 1..=4u32 {
            let d = o.shockwave_smoke_at(k * 8000, Vec3::ZERO) - o.origin;
            assert!((d.length() - 30.0).abs() < 1e-3 && d.y.abs() < 1e-4 && -d.z >= d.x.abs() - 1e-3, "{d:?}");
        }
        // r = 0 and r → 1 are the quarter's edges, ±45° off −z; r = 0.5 is straight ahead.
        let edge = o.shockwave_smoke_at(0, Vec3::ZERO) - o.origin;
        assert!((edge - Vec3::new(30.0, 0.0, -30.0) * std::f32::consts::FRAC_1_SQRT_2).length() < 1e-3, "{edge:?}");
        assert!((o.shockwave_smoke_at(0x4000, Vec3::ZERO) - o.origin - Vec3::new(0.0, 0.0, -30.0)).length() < 1e-3);
        // Only the low 15 bits are the draw (the exe's & 0x7FFF).
        assert_eq!(o.shockwave_smoke_at(0x4000, Vec3::ZERO), o.shockwave_smoke_at(0x1_C000, Vec3::ZERO));
        // A flare drawn before it (a gas pump's, flags 7) leaves its up axis: up.y on x, up.z on y, × 30u. One after not.
        let up = Vec3::new(-0.01, 0.95, 0.3);
        let flare = Explosion { flags: 7, ..o };
        let stale = |list: &[Option<Explosion>]| stale_translation(list, up).find(|(e, _)| e.flags == 8).unwrap().1;
        assert_eq!(stale(&[Some(flare), None, Some(o)]), Vec3::new(0.95, 0.3, 0.0));
        assert_eq!(stale(&[Some(o), Some(flare)]), Vec3::ZERO);
        let d = o.shockwave_smoke_at(0x4000, Vec3::new(0.95, 0.3, 0.0)) - o.origin;
        assert!((d - Vec3::new(28.5, 9.0, -30.0)).length() < 1e-3, "{d:?}");
        assert_eq!(Explosion { t: 2.0, ..o }.shockwave_smoke_count(), 0);
        assert_eq!(Explosion { flags: 7, ..o }.shockwave_smoke_count(), 0);
        assert_eq!(Explosion { t: 1.99, ..o }.shockwave_smoke_count(), 9);
    }

    /// The smoke's draws (GU-160): an updated frame spawns in its tick, a draw with no tick since (paused) spawns its
    /// own, and a run of ticks before one draw (the headless shots) adds nothing at the draw.
    #[test]
    fn roar_smoke_paused_draws() {
        let mut d = SmokeDraws::default();
        assert!(d.draw());
        assert!(d.draw());
        d.ticked();
        assert!(!d.draw());
        assert!(d.draw());
        d.ticked();
        d.ticked();
        assert!(!d.draw());
    }

}

//! Physical traffic cars (V-07, traffic.md "Physical traffic cars"): a traffic car is a static level object until a
//! contact pair's summed impulse passes its pool's `ImpulseLimit` (√ pool +0x290, the instance's vt+0x78
//! FUN_004DF520 as the props'); it then takes a pooled physics vehicle (FUN_00229C78 → FUN_00217BC8): a rigid body
//! with the model archetype's mass, inertia and gravity, held up by one ray-cast spring per wheel (FUN_002188B0 /
//! FUN_0022DD90) and put to sleep by the props' sleep object. The traffic tick (FUN_00226FD8) poses the car from the
//! body and, once the body sleeps upright, returns the car to the road graph (FUN_00229FC8).

use crate::props::{Sleep, SleepAction};
use crate::vehicle::World;
use glam::{Mat3, Mat4, Quat, Vec3};
use mc3_assets::bnd::{Bound, Shape};
use mc3_assets::traffic::PoolPhysics;
use rapier3d::prelude::*;
use std::collections::HashMap;

/// A wheel object (0x14 bytes, FUN_0022DD70): +0x08 the compression, +0x0C the tyre stretch, +0x10 the skid flag.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    pub compression: f32,
    pub stretch: f32,
    pub skid: bool,
}

/// A wheel ray's hit (FUN_002188B0's batch results at 0x6B7548: point, normal).
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub point: Vec3,
    pub normal: Vec3,
}

/// The car's matrix rows (car +0x40 right, +0x4C up, +0x58 back) and position (+0x64, the model origin).
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub right: Vec3,
    pub up: Vec3,
    pub back: Vec3,
    pub origin: Vec3,
}

impl Frame {
    pub fn of(rotation: Quat, origin: Vec3) -> Frame {
        let m = Mat3::from_quat(rotation);
        Frame { right: m.x_axis, up: m.y_axis, back: m.z_axis, origin }
    }
}

/// The body's accumulators the wheels add to: force (+0x90), torque (+0x9C) and push (+0xC0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Accum {
    pub force: Vec3,
    pub torque: Vec3,
    pub push: Vec3,
}

impl Accum {
    /// FUN_0057A778: a force at a point, with its moment about the centre of mass.
    fn at(&mut self, f: Vec3, point: Vec3, com: Vec3) {
        self.force += f;
        self.torque += (point - com).cross(f);
    }

    /// Body vt+0x34 FUN_0057B428 → FUN_002450F0: adds `d` to the push unless the push already covers it along `d`,
    /// else the uncovered fraction.
    fn push(&mut self, d: Vec3) {
        let along = self.push.dot(d);
        if along <= 0.0 {
            self.push += d;
        } else {
            let dd = d.length_squared();
            if along < dd {
                self.push += d * (1.0 - along / dd);
            }
        }
    }
}

/// FUN_00224BA8 (no trailer): the static load per wheel, W / n.
fn static_load(p: &PoolPhysics) -> f32 {
    p.weight / p.wheels.len().max(1) as f32
}

/// FUN_00224230: trailer +0xC4, the trailer's share of the archetype's mass (0x3ECCCCCD).
pub const TRAILER_SHARE: f32 = 0.4;

/// FUN_003A77A0 (the archetype's inertia setter FUN_004D92D8): each component below a twentieth of the largest
/// (FUN_0041D788: the first largest) is raised to it.
pub fn clamp_inertia(i: Vec3) -> Vec3 {
    let a = i.to_array();
    let m = if a[0] < a[1] {
        if a[1] < a[2] { 2 } else { 1 }
    } else if a[0] < a[2] {
        2
    } else {
        0
    };
    let mut out = a;
    for (k, v) in out.iter_mut().enumerate() {
        if k != m && *v * 20.0 < a[m] {
            *v = a[m] / 20.0;
        }
    }
    Vec3::from(out)
}

/// FUN_003A7B90: a box's inertia about its centre, m / 12 · (y² + z², x² + z², x² + y²).
fn box_inertia(m: f32, s: Vec3) -> Vec3 {
    m / 12.0 * Vec3::new(s.y * s.y + s.z * s.z, s.x * s.x + s.z * s.z, s.x * s.x + s.y * s.y)
}

/// An 18-wheeler's two vehicles (pool category 6: FUN_00224230 gives the car a trailer, +0xF8; FUN_00229C78 then
/// takes two pooled vehicles). The cab (FUN_00217F00): the archetype copy +0xC8 takes the composite's child 0 (the
/// composite's slot cleared, FUN_00475D70(composite, 0, 0)), its CG (child 0's centroid x, pool +0x29C, its centroid z),
/// the gravity factor and the mass M · (1 − share), whose inertia the box gives (vt+0x3C FUN_005E4DA0 → bound vt+0x60
/// FUN_0046DFD8 → FUN_003A7B90 on the box's extent, clamped by FUN_003A77A0); its wheels are those below
/// (n − 2) / 2 + 2, the others flagged (wheel +0x11). The trailer (FUN_00218380): the archetype +0x108 takes the rest
/// of the composite, every child's matrix reset to DAT_006BBB70 (the identity, set at 0x2428AC), its centroid child
/// 1's (vt+0x20), its CG (that centroid's x, +0x29C, its z) and the mass M · share, whose inertia the composite gives
/// (FUN_004763E0 → FUN_00476478 with density m / volume: each box's own plus its mass · the parallel-axis terms of its
/// CG and matrix offset from the composite's CG, then clamped); it keeps the wheels from (n − 2) / 2 + 2.
#[derive(Clone, Debug)]
pub struct TrailerSplit {
    pub first: usize,
    pub cab: Bound,
    pub trailer: Bound,
    pub cab_mass: f32,
    pub cab_inertia: Vec3,
    pub cab_cg: Vec3,
    pub trailer_mass: f32,
    pub trailer_inertia: Vec3,
    pub trailer_cg: Vec3,
    /// The hitch's pivot +0x90 in trailer model space: the trailer wheels' mean model position (FUN_00229C78).
    pub pivot: Vec3,
}

/// The split of a category-6 pool's composite of boxes ([`TrailerSplit`]); None for any other bound.
pub fn trailer_split(p: &PoolPhysics, bound: &Bound) -> Option<TrailerSplit> {
    let Shape::Composite { children } = &bound.shape else { return None };
    let size = |b: &Bound| match b.shape {
        Shape::Box { size } => Some(size),
        _ => None,
    };
    if children.len() < 2 || children.iter().any(|(c, _)| size(c).is_none()) {
        return None;
    }
    let n = p.wheels.len() as i32;
    let first = ((n - 2) / 2 + 2).max(0) as usize;
    let cab = children[0].0.clone();
    let cab_cg = Vec3::new(cab.centroid.x, p.cg_height, cab.centroid.z);
    let cab_mass = p.mass * (1.0 - TRAILER_SHARE);
    let cab_inertia = clamp_inertia(box_inertia(cab_mass, size(&cab)?));
    let identity = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO];
    let rest: Vec<(Bound, [Vec3; 4])> = children[1..].iter().map(|(c, _)| (c.clone(), identity)).collect();
    let centroid = rest[0].0.centroid;
    let trailer_cg = Vec3::new(centroid.x, p.cg_height, centroid.z);
    let trailer_mass = p.mass * TRAILER_SHARE;
    let volume: f32 = rest.iter().filter_map(|(c, _)| size(c)).map(|s| s.x * s.y * s.z).sum();
    let mut trailer_inertia = Vec3::ZERO;
    if 0.0 < volume {
        for (c, m) in &rest {
            let s = size(c)?;
            let mi = trailer_mass / volume * (s.x * s.y * s.z);
            let d = c.cg.unwrap_or(c.centroid) + m[3] - trailer_cg;
            let d2 = d * d;
            trailer_inertia += box_inertia(mi, s) + mi * Vec3::new(d2.y + d2.z, d2.x + d2.z, d2.x + d2.y);
        }
    }
    let trailer_inertia = clamp_inertia(trailer_inertia);
    let wheels = &p.wheels[first.min(p.wheels.len())..];
    let pivot = if wheels.is_empty() { Vec3::ZERO } else { wheels.iter().map(|w| Vec3::from(*w)).sum::<Vec3>() / wheels.len() as f32 };
    let trailer = Bound { shape: Shape::Composite { children: rest }, centroid, cg: Some(trailer_cg), materials: bound.materials.clone() };
    let cab = Bound { cg: Some(cab_cg), materials: bound.materials.clone(), ..cab };
    Some(TrailerSplit { first, cab, trailer, cab_mass, cab_inertia, cab_cg, trailer_mass, trailer_inertia, trailer_cg, pivot })
}

/// FUN_00224BA8 with a trailer: a cab wheel g · m_cab · 9.8 / ((n − 2) / 2 + 2), a cab wheel behind the front pair
/// plus g · m_trailer · 4.9 / ((n − 2) / 2), a trailer wheel g · m_trailer · 4.9 / (n − ((n − 2) / 2 + 2)) (g each
/// archetype's gravity factor, the pool's).
pub fn hitched_load(p: &PoolPhysics, s: &TrailerSplit, front: bool, trailer: bool) -> f32 {
    let n = p.wheels.len() as i32;
    let k = (n - 2) / 2;
    if trailer {
        return p.gravity * 0.5 * s.trailer_mass * 9.8 / (n - (k + 2)) as f32;
    }
    let cab = p.gravity * s.cab_mass * 9.8 / (k + 2) as f32;
    if front { cab } else { cab + p.gravity * 0.5 * s.trailer_mass * 9.8 / k as f32 }
}

/// One side of the hitch as the joint step reads it (the body at +0x00..+0xCC): inverse mass +0x04, inverse inertia
/// +0x14, the matrix rows +0x60 (columns here), the centre of mass +0x84, velocity +0x40, spin +0x4C, and the pending
/// force and torque the next integration takes (+0x90 + 60 · +0xA8, +0x9C + 60 · +0xB4: FUN_0057BF70 / FUN_0057BFE8).
#[derive(Clone, Copy, Debug)]
pub struct HitchBody {
    pub inv_mass: f32,
    pub inv_inertia: Vec3,
    pub rot: Mat3,
    pub com: Vec3,
    pub linvel: Vec3,
    pub angvel: Vec3,
    pub force: Vec3,
    pub torque: Vec3,
}

impl HitchBody {
    /// FUN_0057B530 → FUN_003A7828: the world inverse inertia, rowsᵀ · diag · rows.
    fn inv_world(&self) -> Mat3 {
        self.rot * Mat3::from_diagonal(self.inv_inertia) * self.rot.transpose()
    }

    /// +0x34, the angular momentum.
    fn momentum(&self) -> Vec3 {
        let i = self.inv_inertia.to_array().map(|v| if v != 0.0 { 1.0 / v } else { 0.0 });
        self.rot * Mat3::from_diagonal(Vec3::from(i)) * self.rot.transpose() * self.angvel
    }

    /// Body vt+0x3C FUN_0057B5A0: the point's inverse mass matrix, 1/m · I + Σ invI_i (e_i × r)(e_i × r)ᵀ.
    fn point_mass(&self, p: Vec3) -> Mat3 {
        let r = p - self.com;
        let mut k = Mat3::from_diagonal(Vec3::splat(self.inv_mass));
        for i in 0..3 {
            let c = self.rot.col(i).cross(r);
            k += Mat3::from_cols(c * c.x, c * c.y, c * c.z) * self.inv_inertia[i];
        }
        k
    }

    /// Body vt+0x40 FUN_0057B868.
    fn point_velocity(&self, p: Vec3) -> Vec3 {
        self.linvel + self.angvel.cross(p - self.com)
    }

    /// The acceleration of the point `com + r` the pending force and torque give (FUN_002646B8's two blocks):
    /// F / m + ω × (ω × r) + α × r, α = I⁻¹ (τ − ω × L).
    fn accel(&self, r: Vec3) -> Vec3 {
        let alpha = self.inv_world() * (self.torque - self.angvel.cross(self.momentum()));
        self.force * self.inv_mass + self.angvel.cross(self.angvel.cross(r)) + alpha.cross(r)
    }
}

/// What the joint step adds to each body (A the cab, B the trailer): forces (+0x90), torques (+0x9C), impulses at the
/// centre of mass (+0xA8) and angular impulses (+0xB4); and B's push (+0xC0) and turn (+0xCC).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HitchOut {
    pub force: [Vec3; 2],
    pub torque: [Vec3; 2],
    pub impulse: [Vec3; 2],
    pub angular: [Vec3; 2],
    pub push: Vec3,
    pub turn: Vec3,
}

/// DAT_00615B6C / DAT_00615B70: the bend and twist limits (rad); DAT_00615B7C..B90 the gains' scales; DAT_00615B94
/// the anchors' slack (m); DAT_00615B98 / B9C the bend and twist dead zones. DAT_00615B68 (the break impulse) and
/// DAT_00615B74 / B78 (the limit impulses' extra share) are 0, and no code writes any of them.
const BEND: f32 = 1.396;
const TWIST: f32 = 0.5235;
const SCALE: f32 = 0.1;
const SLACK: f32 = 0.075;
const DEAD: f32 = 0.05;
/// DAT_00618E20 / DAT_00618E28.
const HITCH_DT: f32 = 1.0 / 60.0;
const HITCH_RATE: f32 = 60.0;

/// The trailer's hitch (trailer +0x00, vtable 0x625450; the joint FUN_0057C7D0 base): A the cab's body, B the
/// trailer's, each anchor at the other's model origin (−CG in each body), the shared point +0x20.
#[derive(Clone, Debug, PartialEq)]
pub struct Hitch {
    /// +0x20: the joint's point.
    pub point: Vec3,
    /// +0x08 / +0x14: the anchors in each body (about its centre of mass).
    anchor: [Vec3; 2],
    /// +0x90: B's pivot for the position fix.
    pivot: Vec3,
    /// +0x9C..+0xB0: the bend gains (12.732395, 2√12.732395, 10) · the linear share and the twist gains · the
    /// angular share.
    gains: [f32; 6],
}

impl Hitch {
    /// FUN_002642C8: bit 0 (broken) cleared, bit 1 (limits) set by FUN_002645F8 (DAT_00615B7C ≠ 0), FUN_0057C890 (the
    /// bodies, the anchors, +0x2C = A's anchor in the world, then FUN_0057C9A8: +0x20 = +0x2C), then the gains: with
    /// la = |anchor A| and lb = |anchor B| (a length² ≤ 1e-6 counts 1 with no mass term), f = la · lb / (la / m_A +
    /// lb / m_B) (1 when the sum ≤ 1e-6), h = 1 / (A's + B's inverse inertia z) (1 when ≤ 1e-6); DAT_006BDA80 =
    /// 2 · √12.732395 is set at 0x266B20.
    pub fn new(a: &HitchBody, b: &HitchBody, anchor_a: Vec3, anchor_b: Vec3, pivot: Vec3) -> Hitch {
        let side = |v: Vec3, inv_mass: f32| {
            let l2 = v.length_squared();
            if 1e-6 < l2 { (l2.sqrt(), l2.sqrt() * inv_mass) } else { (1.0, 0.0) }
        };
        let (la, ma) = side(anchor_a, a.inv_mass);
        let (lb, mb) = side(anchor_b, b.inv_mass);
        let f = if 1e-6 < ma + mb { la * lb / (ma + mb) } else { 1.0 };
        let h = a.inv_inertia.z + b.inv_inertia.z;
        let h = if 1e-6 < h { 1.0 / h } else { 1.0 };
        let k = 2.0 * 12.732395f32.sqrt();
        Hitch { point: a.rot * anchor_a + a.com, anchor: [anchor_a, anchor_b], pivot, gains: [f * 12.732395, f * k, f * 10.0, h * 12.732395, h * k, h * 10.0] }
    }

    /// FUN_002655B8: the bend and twist springs. Returns the torque on B (A takes its negative) and (bend angle θ, its
    /// rate, the twist φ, its rate, the bend axis n).
    fn limits(&self, a: &HitchBody, b: &HitchBody) -> (Vec3, [f32; 4], Vec3) {
        let (a0, a1, a2) = (a.rot.col(0), a.rot.col(1), a.rot.col(2));
        let (b0, b1, b2) = (b.rot.col(0), b.rot.col(1), b.rot.col(2));
        let v = Vec3::new(a0.dot(b2), a1.dot(b2), a2.dot(b2));
        let mut tau = Vec3::ZERO;
        let mut n = a1;
        let mut u = Vec3::Y;
        let (mut theta, mut theta_dot, mut phi_dot) = (0.0, 0.0, 0.0);
        if v.z.abs() < DEAD.cos() {
            theta = if v.z <= -1.0 {
                std::f32::consts::PI
            } else if 1.0 <= v.z {
                0.0
            } else {
                v.z.acos()
            };
            if 1e-5 < theta {
                let l2 = v.x * v.x + v.y * v.y;
                let k = if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
                u = Vec3::new(v.y * k, -v.x * k, 0.0);
                n = a0 * u.x + a1 * u.y;
            }
            let dw = b.angvel - a.angvel;
            theta_dot = -dw.dot(n);
            phi_dot = -dw.dot(b2);
            let perp = dw + b2 * phi_dot;
            let m = if 1e-12 < perp.length_squared() { perp / perp.length() } else { Vec3::ZERO };
            tau = n * (SCALE * self.gains[0] * theta) - m * (SCALE * self.gains[2]) - perp * (SCALE * self.gains[1]);
        }
        let p = Vec3::new(b0.dot(n), b1.dot(n), b2.dot(n));
        let w = v.cross(u);
        let phi = atan2(w.dot(p), u.dot(p));
        if DEAD < phi.abs() {
            let sg = if 1e-5 < phi_dot {
                1.0
            } else if phi_dot < -1e-5 {
                -1.0
            } else {
                0.0
            };
            tau += b2 * (SCALE * self.gains[3] * phi + SCALE * self.gains[5] * sg + SCALE * self.gains[4] * phi_dot);
        }
        (tau, [theta, theta_dot, phi, phi_dot], n)
    }

    /// FUN_002646B8, once a frame from the traffic tick (FUN_00226FD8) while the trailer has its vehicle: the limits'
    /// torques; the impulse λ that holds the point's relative acceleration (plus 20 · its relative velocity) at 0
    /// through the summed point masses (FUN_00240B20 leaves a singular sum uninverted); past a limit the limit
    /// impulses (FUN_00265CE8); λ · dt on A and −λ · dt on B at the point; then, past the slack, B pushed and turned
    /// (FUN_0057B150) so that its anchor comes within the slack of A's, and the point midway.
    pub fn step(&mut self, a: &HitchBody, b: &HitchBody) -> HitchOut {
        let mut out = HitchOut::default();
        let mut a = *a;
        let mut b = *b;
        let p = self.point;
        let (ra, rb) = (p - a.com, p - b.com);
        let (tau, [theta, theta_dot, phi, phi_dot], n) = self.limits(&a, &b);
        a.torque -= tau;
        b.torque += tau;
        out.torque = [-tau, tau];
        let mut d = b.accel(rb) - a.accel(ra);
        d += (b.point_velocity(p) - a.point_velocity(p)) * (HITCH_RATE * 0.33333334);
        let k = a.point_mass(p) + b.point_mass(p);
        let kinv = invert(k);
        let lambda = kinv.transpose() * d;
        let mut jb = 0.0;
        let mut active = false;
        if BEND <= theta {
            jb = theta_dot + (theta - BEND) * 3.0;
            if jb <= 0.0 {
                jb = 0.0;
            } else {
                active = true;
            }
        }
        let mut jt = 0.0;
        if TWIST < phi {
            jt = phi_dot + (phi - TWIST) * 3.0;
            if 0.0 < jt {
                active = true;
            } else {
                jt = 0.0;
            }
        } else if phi < -TWIST {
            jt = phi_dot + (phi + TWIST) * 3.0;
            if 0.0 <= jt {
                jt = 0.0;
            } else {
                active = true;
            }
        }
        if active {
            let (j, f) = limit_impulse(jb, jt, n, b.rot.col(2), lambda, kinv, &a, &b, ra, rb);
            out.angular[0] -= j;
            out.angular[1] += j;
            out.force[0] += f;
            out.force[1] -= f;
        }
        let jl = lambda * HITCH_DT;
        out.impulse[0] += jl;
        out.angular[0] += ra.cross(jl);
        out.impulse[1] -= jl;
        out.angular[1] -= rb.cross(jl);
        let pa = a.rot * self.anchor[0] + a.com;
        let mut pb = b.rot * self.anchor[1] + b.com;
        let mut dd = pa - pb;
        let l2 = dd.length_squared();
        if (SLACK + 1e-6) * (SLACK + 1e-6) < l2 {
            let l = l2.sqrt();
            dd *= (l - SLACK) / l;
            let q = b.rot * self.pivot + b.com;
            let (push, turn) = fix_push(b.com, dd, pb, q);
            out.push = push;
            out.turn = turn;
            pb += dd;
        }
        self.point = (pa + pb) * 0.5;
        out
    }
}

/// FUN_0041D650: atan2(y, x) with 0 when both are within 1e-12 of 0.
fn atan2(y: f32, x: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    if 1e-12 < x {
        if 1e-12 < y.abs() { (y / x).atan() } else { 0.0 }
    } else if x < -1e-12 {
        if 1e-12 < y {
            PI - (-y / x).atan()
        } else if y < -1e-12 {
            (y / x).atan() - PI
        } else {
            PI
        }
    } else if 1e-12 < y {
        FRAC_PI_2
    } else if y < -1e-12 {
        -FRAC_PI_2
    } else {
        0.0
    }
}

/// FUN_00240B20: the inverse, or the matrix itself when |det| ≤ its largest entry · 3.6e-7 (the caller keeps its
/// copy).
fn invert(m: Mat3) -> Mat3 {
    let largest = m.to_cols_array().iter().fold(0.0f32, |a, v| a.max(v.abs()));
    if m.determinant().abs() <= largest * 3.6e-7 { m } else { m.inverse() }
}

/// FUN_00265CE8: the limit impulses. With P_X's rows I_X's rows × r_X, S = P_A + P_B and E = S K⁻¹ S + I_A + I_B;
/// h_A = τ_A · dt + r_A × λdt, h_B = τ_B · dt − r_B × λdt, Δ = I_A h_A − I_B h_B. The bend target jb (when ≠ 0) grows by
/// Δ · n when that is positive, the twist target jt by Δ · t (t = B's z row) when of its sign; each gives the
/// angular impulse axis · target / (axisᵀ E axis) (the quotient kept as the denominator when that is within 1e-12 of
/// 0; DAT_00615B74 / B78 add 0). Returns J (B takes +J, A −J) and the force (S J · 60) K⁻¹ (A +, B −).
#[allow(clippy::too_many_arguments)]
fn limit_impulse(mut jb: f32, mut jt: f32, n: Vec3, t: Vec3, lambda: Vec3, kinv: Mat3, a: &HitchBody, b: &HitchBody, ra: Vec3, rb: Vec3) -> (Vec3, Vec3) {
    let (ia, ib) = (a.inv_world(), b.inv_world());
    // Row i of P is I's row i × r; as columns of the transpose.
    let rows = |m: Mat3, r: Vec3| Mat3::from_cols(m.row(0).cross(r), m.row(1).cross(r), m.row(2).cross(r)).transpose();
    let s = rows(ia, ra) + rows(ib, rb);
    let e = s * kinv * s + ia + ib;
    let ldt = lambda * HITCH_DT;
    let ha = a.torque * HITCH_DT + ra.cross(ldt);
    let hb = b.torque * HITCH_DT - rb.cross(ldt);
    let delta = ia.transpose() * ha - ib.transpose() * hb;
    let quotient = |target: f32, axis: Vec3| {
        let e = axis.dot(e * axis);
        if 1e-12 < e.abs() { target / e } else { e }
    };
    let mut j = Vec3::ZERO;
    if 1e-6 < jb.abs() {
        let d = delta.dot(n);
        if 0.0 < d {
            jb += d;
        }
        j = n * quotient(jb, n);
    }
    if 1e-6 < jt.abs() {
        let d = delta.dot(t);
        if jt.is_sign_negative() == d.is_sign_negative() {
            jt += d;
        }
        j += t * quotient(jt, t);
    }
    let w = s.transpose() * j * HITCH_RATE;
    (j, kinv.transpose() * w)
}

/// FUN_0057B150(B, d, p, q): move B's point `p` by `d` turning about the pivot `q`: with a = p − q and b = a + d (each
/// past 1e-6 squared), c = a × b / (|a| |b|); past 1e-6 squared the turn is c · asin |c| / |c| (into +0xCC through
/// FUN_002450F0) and the push d − turn × (p − B's centre of mass); otherwise the push is d alone.
fn fix_push(com: Vec3, d: Vec3, p: Vec3, q: Vec3) -> (Vec3, Vec3) {
    let a = p - q;
    let a2 = a.length_squared();
    if 1e-6 < a2 {
        let b = a + d;
        let b2 = b.length_squared();
        if 1e-6 < b2 {
            let c = a.cross(b) * (1.0 / (a2 * b2).sqrt());
            let s2 = c.length_squared();
            if 1e-6 < s2 {
                let s = s2.sqrt();
                let turn = c * (s.min(1.0).asin() / s);
                return (d - turn.cross(p - com), turn);
            }
        }
    }
    (d, Vec3::ZERO)
}

/// The wheel's base point (FUN_002188B0): the model wheel position's x / z on the car's axes (its y is ignored).
pub fn wheel_point(frame: &Frame, wheel: [f32; 3]) -> Vec3 {
    frame.right * wheel[0] + frame.back * wheel[2] + frame.origin
}

/// The tyre smoke's points and system velocities (`TrafficBodies::tyre_smoke`): the first four wheels with the skid
/// flag, at the model wheel position (all three axes) through the car's frame, 0.3 × the body's velocity there.
pub fn tyre_smoke(frame: &Frame, com: Vec3, linvel: Vec3, angvel: Vec3, wheels: &[Wheel], positions: &[[f32; 3]]) -> Vec<(Vec3, Vec3)> {
    wheels
        .iter()
        .zip(positions)
        .take(4)
        .filter(|(w, _)| w.skid)
        .map(|(_, p)| {
            let at = frame.right * p[0] + frame.up * p[1] + frame.back * p[2] + frame.origin;
            (at, (linvel + angvel.cross(at - com)) * 0.3)
        })
        .collect()
}

/// The wheel ray (FUN_002188B0): from p + up · 0.5 to p − up · (travel + 0.05).
pub fn wheel_ray(frame: &Frame, p: Vec3, travel: f32) -> (Vec3, Vec3) {
    (p + frame.up * 0.5, p - frame.up * (travel + 0.05))
}

/// The inputs of one wheel's update besides the wheel itself.
pub struct WheelInput<'a> {
    pub phys: &'a PoolPhysics,
    pub frame: Frame,
    /// The body's centre of mass, velocity and spin.
    pub com: Vec3,
    pub linvel: Vec3,
    pub angvel: Vec3,
    /// The wheel's base point and ray hit.
    pub point: Vec3,
    pub hit: Option<Hit>,
    /// A front wheel (i < 2), rolling along the steer index +0x150's direction; a rear one along the car at +0xEC.
    pub front: bool,
    pub steer: u16,
    pub speed: f32,
    pub dt: f32,
    /// With a trailer (car +0xF8): the static load ([`hitched_load`]) and the pool's wheel 0 height (+0x370), the
    /// spring's force then going in at the hit lifted by up · that height (FUN_0057A778).
    pub hitched: Option<(f32, f32)>,
}

/// FUN_0022DD90: one wheel's spring, damper and tyre forces into `acc`.
pub fn wheel(w: &mut Wheel, i: &WheelInput, acc: &mut Accum) {
    let (p, f) = (i.phys, &i.frame);
    let travel = p.travel;
    let Some(hit) = i.hit else {
        if 0.0 < w.compression {
            w.compression -= f.up.y * i.dt;
        }
        w.skid = false;
        w.compression = w.compression.clamp(-travel, travel);
        return;
    };
    // The body's velocity at the hit (vt+0x40 FUN_0057B868), less the wheel's rolling.
    let mut v = i.linvel + i.angvel.cross(hit.point - i.com);
    if i.front {
        let (s, c) = (f32::from(i.steer & 0x7F) * (std::f32::consts::PI / 64.0)).sin_cos();
        let roll = f.right * s + f.back * c;
        v -= roll * v.dot(roll);
    } else {
        v += f.back * i.speed;
    }
    let n = hit.normal;
    let u = v.cross(n).cross(n);
    // The spring and damper along the normal, plus the static load on y.
    let x0 = w.compression;
    let x = f.up.dot(hit.point - i.point);
    w.compression = x;
    let xdot = if x0 == 0.0 { 0.0 } else { (x - x0) / i.dt };
    let mut force = n * (f.up.dot(n) * (p.spring * x + p.damper * xdot));
    match i.hitched {
        None => {
            force.y += static_load(p);
            // Linear at the centre of mass; the moment about the car's origin lifted by up.y · +0x2A0.
            acc.force += force;
            let lever = hit.point - f.origin + f.up * (f.up.y * p.sim_height);
            acc.torque += lever.cross(force);
        }
        Some((load, lift)) => {
            force.y += load;
            acc.at(force, hit.point + f.up * lift, i.com);
        }
    }
    if travel < x {
        acc.push(n * (x - travel));
    }
    // The tyre: a spring on the stretch |u| · dt, held at grip · stretch past the stretch limit.
    let s0 = w.stretch;
    let mut s = u.length() * i.dt;
    w.skid = false;
    if p.stretch < s {
        s = p.grip * p.stretch;
        w.skid = true;
    } else if s < -p.stretch {
        s = -p.grip * p.stretch;
        w.skid = true;
    }
    w.stretch = s;
    let mag = f.up.y * (s * p.tire_spring - (s - s0) / i.dt * p.tire_damper);
    let dir = u.try_normalize().unwrap_or(Vec3::ZERO);
    acc.at(dir * mag, hit.point, i.com);
    w.compression = w.compression.clamp(-travel, travel);
}

/// The manager's slot 0 (`Surface::default_surface`).
const DEFAULT_MATERIAL: (f32, f32) = (1.0, 0.1);

/// DAT_00619ED4: an archetype's type flags as constructed (FUN_004D8A70).
const DEFAULT_TYPE: u32 = 1;

/// A `type: geometry` bound's collider. The reader (GEOMETRY → FUN_00478790) builds the type-3 polygon bound
/// (vtable 0x633010), whose tests walk its polygons one by one (vt+0x6C FUN_00491AD0, vt+0x68 FUN_00492230), so its
/// surface is the polygon set. When the polygons close (every edge shared by two) and every vertex lies on or behind
/// every polygon's plane, they bound a convex solid and its hull is the same surface. Otherwise the polygons
/// themselves, fan-split into triangles in a compound, as Rapier collides no moving trimesh with the city's: concave
/// sets (the flatbed and snowplow by up to 0.53 m, 1,980 race prop pieces), open shells (the train and tram boxes
/// without a bottom) and flat ones (the single-quad garage doors). `polygons` are vertex-index lists. Also the
/// props' type-3 shapes (GU-82).
pub fn geometry(vertices: &[Vec3], polygons: &[&[u32]]) -> Option<ColliderBuilder> {
    let corners = |p: &[u32]| p.iter().map(|&i| vertices[i as usize]).collect::<Vec<_>>();
    // Newell normals; the reader drops polygons whose normal is not unit (|n|² < 0.9), i.e. the degenerate ones.
    let planes: Vec<(Vec3, Vec3)> = polygons
        .iter()
        .filter_map(|p| {
            let c = corners(p);
            let n = (0..c.len()).fold(Vec3::ZERO, |n, i| n + c[i].cross(c[(i + 1) % c.len()]));
            n.try_normalize().map(|n| (n, c[0]))
        })
        .collect();
    let convex = planes.iter().all(|&(n, o)| {
        let side = vertices.iter().map(|v| n.dot(*v - o));
        let (lo, hi) = side.fold((0.0f32, 0.0f32), |(lo, hi), d| (lo.min(d), hi.max(d)));
        lo > -1e-3 || hi < 1e-3
    });
    // Closed: every edge used by exactly two polygons (a flat set or an open shell is not).
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for p in polygons {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let closed = !edges.is_empty() && edges.values().all(|&n| n == 2);
    if let Some(hull) = (convex && closed).then(|| ColliderBuilder::convex_hull(vertices)).flatten() {
        return Some(hull);
    }
    let mut parts = Vec::new();
    for p in polygons {
        let c = corners(p);
        for k in 1..c.len().saturating_sub(1) {
            if (c[k] - c[0]).cross(c[k + 1] - c[0]).length_squared() > 1e-12 {
                parts.push((Pose::IDENTITY, SharedShape::triangle(c[0], c[k], c[k + 1])));
            }
        }
    }
    (!parts.is_empty()).then(|| ColliderBuilder::compound(parts))
}

/// The bound's type byte (+4), for the contact pair's order (`World::other_is_first`).
pub fn bound_type(bound: &Bound) -> u8 {
    match bound.shape {
        Shape::Hotdog { .. } => 1,
        Shape::Box { .. } => 2,
        Shape::Geometry { .. } => 3,
        Shape::Composite { .. } => 16,
    }
}

/// The traffic bound's colliders (bnd.rs): boxes as cuboids about their centroid, capsules along y, geometry as its
/// polygons (`geometry`), composites as their children placed by their matrices.
pub fn colliders(bound: &Bound) -> Vec<ColliderBuilder> {
    fn walk(b: &Bound, at: Pose, out: &mut Vec<ColliderBuilder>) {
        let shape = match &b.shape {
            Shape::Box { size } => Some(ColliderBuilder::cuboid(size.x * 0.5, size.y * 0.5, size.z * 0.5).position(at * Pose::from_parts(b.centroid, Quat::IDENTITY))),
            Shape::Hotdog { length, radius } => Some(ColliderBuilder::capsule_y(length * 0.5, *radius).position(at * Pose::from_parts(b.centroid, Quat::IDENTITY))),
            Shape::Geometry { vertices, polygons } => {
                let polygons: Vec<&[u32]> = polygons.iter().map(|p| p.vertices.as_slice()).collect();
                geometry(vertices, &polygons).map(|c| c.position(at))
            }
            Shape::Composite { children } => {
                for (child, m) in children {
                    let rot = Quat::from_mat3(&Mat3::from_cols(m[0], m[1], m[2]).transpose()).normalize();
                    walk(child, at * Pose::from_parts(m[3], rot), out);
                }
                None
            }
        };
        out.extend(shape);
    }
    let mut out = Vec::new();
    walk(bound, Pose::IDENTITY, &mut out);
    out
}

/// FUN_004DC6F0 / FUN_004DD178(pair, 1): whether two traffic cars' bounds touch, each placed at (rotation, origin).
pub fn bounds_touch(a: &Bound, pa: (Quat, Vec3), b: &Bound, pb: (Quat, Vec3)) -> bool {
    fn parts(bound: &Bound, (r, t): (Quat, Vec3)) -> Vec<(Pose, SharedShape)> {
        let at = Pose::from_parts(t, r);
        let mut out = Vec::new();
        for c in colliders(bound) {
            let c = c.build();
            let pose = at * *c.position();
            match c.shape().as_compound() {
                Some(k) => out.extend(k.shapes().iter().map(|(p, s)| (pose * *p, s.clone()))),
                None => out.push((pose, c.shared_shape().clone())),
            }
        }
        out
    }
    let (a, b) = (parts(a, pa), parts(b, pb));
    a.iter().any(|(p, s)| b.iter().any(|(q, t)| rapier3d::parry::query::intersection_test(p, s.as_ref(), q, t.as_ref()).is_ok_and(|r| r.intersecting)))
}

/// One traffic car's body.
struct Body {
    handle: RigidBodyHandle,
    /// The car's spawn stamp, so a reused slot gets a new body.
    stamp: u64,
    pool: usize,
    /// Physical (the pooled vehicle, +0x148 set) with its wheels and sleep object, else a moving static object.
    physical: Option<(Vec<Wheel>, Sleep)>,
    /// While frozen or asleep: the pose it is held at after each step.
    held: Option<Pose>,
    /// Vehicle +0x2B0 (0 at FUN_00217BC8).
    time: f32,
    /// A static 18-wheeler's trailer colliders on the car's body, each with its pose in the trailer: the composite's
    /// children from 1, which FUN_00227C50 places at trailer × car⁻¹.
    parts: Vec<(ColliderHandle, Pose)>,
    /// The physical trailer (FUN_00218380's vehicle, trailer +0xC0) and its hitch (trailer +0x00).
    trailer: Option<Trailer>,
    /// While physical, the vehicles' active records in the shared level (`props::Records`): the cab's, then the
    /// trailer's.
    records: Vec<u32>,
}

/// The trailer's vehicle: its body, wheels (those from (n − 2) / 2 + 2), sleep object, held pose and +0x2B0.
struct Trailer {
    handle: RigidBodyHandle,
    wheels: Vec<Wheel>,
    sleep: Sleep,
    held: Option<Pose>,
    time: f32,
    hitch: Hitch,
}

/// A traffic car as the bodies see it (`CityTraffic::bodies`).
pub struct CarPose {
    pub slot: usize,
    pub stamp: u64,
    pub pool: usize,
    pub matrix: Mat4,
    pub velocity: Vec3,
    pub physical: bool,
    pub steer: u16,
    pub speed: f32,
    /// +0x15B, Roar's flag ([`roar_velocity`]).
    pub roar: bool,
    /// An 18-wheeler's trailer matrix (trailer +0x160).
    pub trailer: Option<Mat4>,
}

/// FUN_00217A88, the velocity a vehicle set-up FUN_00217BC8 gives the body: the car's (`v`), and with Roar's +0x15B
/// set: below 4.47 m/s (|v|² < 19.980898) the matrix's z row × −4.47 with speed +0xEC = 11.175 (FUN_00229418), else
/// below 22.35 m/s (|v|² < 499.52252) the same velocity with speed |v| + 11.175. Returns the velocity and the new
/// speed, if any.
pub fn roar_velocity(v: Vec3, z_row: Vec3) -> (Vec3, Option<f32>) {
    let s = v.length_squared();
    if s < 19.980898 {
        (z_row * -4.47, Some(11.175))
    } else if s < 499.52252 {
        (v, Some(s.sqrt() + 11.175))
    } else {
        (v, None)
    }
}

/// One contact pair of a traffic car, as FUN_001D4628 reads it ([`TrafficBodies::spark_pairs`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SparkPair {
    pub slot: usize,
    pub points: Vec<Vec3>,
    pub normal: Vec3,
    pub v_self: Vec3,
    pub v_other_point: Vec3,
    pub v_other: Vec3,
    pub has_other: bool,
    pub up_y: f32,
}

/// FUN_001D4628(−100000, pair, …) from the traffic contact callback FUN_00227FC8 (0x2286EC, every pair but the
/// trailer's hitch, which the port lacks): nothing when the first contact point is over 300 m from the eye
/// (DAT_70000640); the roof sparks with the car's up row y below 0.3; the scrape sparks when the graph velocity
/// (FUN_0022AAE0, less the other body's velocity when there is one) scrapes along the normal
/// ([`crate::sparks::scraping`]). Constants [`crate::sparks::TRAFFIC_CONTACT`].
pub fn contact_sparks(p: &SparkPair, graph_velocity: Vec3, eye: Vec3, rng: &mut crate::sound::GameRand) -> Vec<crate::sparks::Scatter> {
    let Some(&first) = p.points.first() else { return Vec::new() };
    if 300.0 < eye.distance(first) {
        return Vec::new();
    }
    let rule = crate::sparks::TRAFFIC_CONTACT;
    let dt = crate::carsim::wheel::DT;
    let mut out = Vec::new();
    if p.up_y < 0.3 {
        out.extend(rule.roof(&p.points, p.v_self, dt));
    }
    let rel = if p.has_other { graph_velocity - p.v_other } else { graph_velocity };
    if crate::sparks::scraping(rel, p.normal) {
        out.extend(rule.scrape(&p.points, p.v_self, p.v_other_point, dt, rng));
    }
    out
}

/// What a physical car's tick reports back to the traffic (FUN_00226FD8).
pub struct Report {
    pub slot: usize,
    pub rotation: Quat,
    pub origin: Vec3,
    pub velocity: Vec3,
    /// The body's sleep state is 2 (asleep); `still` when it is 0 or 2 (frozen or asleep).
    pub asleep: bool,
    pub still: bool,
    /// Vehicle +0x2B0: seconds its wheels have run (FUN_002188B0 adds dt each awake step).
    pub time: f32,
    /// The trailer's body pose (its instance matrix, trailer +0x160) while it has its vehicle.
    pub trailer: Option<(Quat, Vec3)>,
}

/// The traffic cars' bodies, per pool its physics constants and colliders.
/// The manager's pool of physics vehicles (FUN_00218F68 / FUN_002193A0: 16).
pub const VEHICLES: usize = 16;

pub struct TrafficBodies {
    /// Per pool: the friction and elasticity its cars have now.
    materials: Vec<(f32, f32)>,
    pools: Vec<Option<(PoolPhysics, Bound)>>,
    /// Per pool, an 18-wheeler's cab and trailer (pool category 6).
    splits: Vec<Option<TrailerSplit>>,
    /// By slot, in slot order: the removals, the contact and report lists and so Rapier's handles and solver order
    /// follow the slots, not a hash order, which a replay must meet again (X-22).
    bodies: std::collections::BTreeMap<usize, Body>,
    /// Forces and torques added between steps (Roar's push, FUN_0057AFB0 / FUN_0057B018..): the body's accumulators,
    /// taken by the next step's integration.
    pending: HashMap<usize, (Vec3, Vec3)>,
    /// The blasts' force and torque on frozen trailers, by slot, for their next sleep test (as `pending` for the cars).
    trailer_push: HashMap<usize, (Vec3, Vec3)>,
    /// Per pool, pool +0x294 = 6 (the 18-wheelers).
    towing: Vec<bool>,
    /// Per pool, its bound's parts as a blast meets them, in the car frame ([`blast_parts`]); with a split, the cab's
    /// and the trailer's.
    blast_parts: Vec<Vec<(Mat4, crate::explosion::Part)>>,
    split_parts: Vec<Option<(Vec<(Mat4, crate::explosion::Part)>, Vec<(Mat4, crate::explosion::Part)>)>>,
    /// The blasts' force and torque on each body for this step (`blast`), taken back after it (`unblast`).
    blasted: Vec<(RigidBodyHandle, Vec3, Vec3)>,
    /// The step's blast pairs of the cars' own objects (not a trailer's) for the contact callback: the slot, the
    /// summed impulse (an 18-wheeler's scaled) and the contacts' mean point (FUN_004A3168).
    blast_pairs: Vec<(usize, f32, Vec3)>,
    /// The level the props share (GU-118), whose free list and iteration array the vehicles' records take part in.
    level: Option<crate::props::Level>,
}

/// A traffic bound's parts as a blast's sphere meets them (`explosion::Part`), each with its matrix in the bound's
/// frame, walked as [`colliders`]: a box's inline quads about its centroid, a hotdog's capsule at its centroid and a
/// polygon bound's polygons with FUN_003A8380's normal and area word (its material byte the polygon's).
pub fn blast_parts(bound: &Bound) -> Vec<(Mat4, crate::explosion::Part)> {
    use crate::explosion::Part;
    fn walk(b: &Bound, at: Mat4, out: &mut Vec<(Mat4, Part)>) {
        match &b.shape {
            Shape::Box { size } => out.push((at, Part::boxed(*size, b.centroid))),
            Shape::Hotdog { length, radius } => out.push((at * Mat4::from_translation(b.centroid), Part::Capsule { radius: *radius, length: *length })),
            Shape::Geometry { vertices, polygons } => {
                out.push((at, Part::polygons(vertices, polygons.iter().map(|p| (p.vertices.as_slice(), None, Some(p.material as u8))))));
            }
            Shape::Composite { children } => {
                for (child, m) in children {
                    let rot = Mat3::from_cols(m[0], m[1], m[2]).transpose();
                    walk(child, at * Mat4::from_mat3_translation(rot, m[3]), out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(bound, Mat4::IDENTITY, &mut out);
    out
}

/// A static car's groups; `type_flags` its pool archetype's, which the cameras' mask 0x300 reads.
fn kinematic_groups(type_flags: u32) -> InteractionGroups {
    seen_by_cameras(crate::props::inactive_groups(), type_flags)
}

fn seen_by_cameras(mut g: InteractionGroups, type_flags: u32) -> InteractionGroups {
    if type_flags & 0x300 != 0 {
        g.memberships |= crate::vehicle::GROUP_CAMERA;
    }
    g
}

/// Adds `bound`'s colliders to `handle`, each at `at` × its own pose; returns them with their own poses.
fn insert_colliders(world: &mut World, handle: RigidBodyHandle, bound: &Bound, (friction, elasticity): (f32, f32), at: Pose, groups: InteractionGroups, hooks: bool) -> Vec<(ColliderHandle, Pose)> {
    let mut out = Vec::new();
    for col in colliders(bound) {
        let own = *col.build().position();
        let mut col = col
            .position(at * own)
            .density(0.0)
            .friction(friction)
            .restitution(elasticity)
            .friction_combine_rule(CoefficientCombineRule::Multiply)
            .restitution_combine_rule(CoefficientCombineRule::Multiply)
            .collision_groups(groups);
        // The contact hooks flatten the normals between two traffic cars (FUN_00227E78) and drop the hitch's pair
        // (FUN_00227FC8 zeroes its contact count).
        if hooks {
            col = col.active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS);
        }
        out.push((world.physics.insert_collider(col, Some(handle)), own));
    }
    out
}

/// A body as the joint step reads it, with the pending force and torque. The game's body holds the last solve's
/// contact impulses `j` (linear, angular) apart until it integrates them (+0xA8 / +0xB4), and the joint reads them as
/// force, 60 J (FUN_0057BF70 / FUN_0057BFE8). Rapier has them in the velocity of an `awake` body already, so they are
/// taken out of it there; a held body's velocity is 0.
fn hitch_body(body: &RigidBody, mass: f32, inertia: Vec3, force: Vec3, torque: Vec3, j: (Vec3, Vec3), awake: bool) -> HitchBody {
    let inv = |v: f32| if v != 0.0 { 1.0 / v } else { 0.0 };
    let mut b = HitchBody {
        inv_mass: inv(mass),
        inv_inertia: Vec3::new(inv(inertia.x), inv(inertia.y), inv(inertia.z)),
        rot: Mat3::from_quat(*body.rotation()),
        com: body.center_of_mass(),
        linvel: body.linvel(),
        angvel: body.angvel(),
        force: force + j.0 * 60.0,
        torque: torque + j.1 * 60.0,
    };
    if awake {
        b.linvel -= j.0 * b.inv_mass;
        b.angvel -= b.inv_world() * j.1;
    }
    b
}

/// The trailer matrix's place on the car's body (FUN_00227C50: trailer × car⁻¹).
fn trailer_on_car(car: Pose, trailer: Pose) -> Pose {
    car.inverse() * trailer
}

fn pose_of(m: Mat4) -> Pose {
    let (_, r, t) = m.to_scale_rotation_translation();
    Pose::from_parts(t, r)
}

/// One vehicle's step state: what its wheels and the hitch add before Rapier integrates it.
#[derive(Default)]
struct Step {
    acc: Accum,
    impulse: Vec3,
    angular: Vec3,
    turn: Vec3,
}

impl TrafficBodies {
    /// `towing`: per pool, pool +0x294 = 6 (FUN_00224230 gives its cars a trailer).
    pub fn new(pools: Vec<Option<(PoolPhysics, Bound)>>, towing: &[bool]) -> TrafficBodies {
        let splits: Vec<Option<TrailerSplit>> = pools.iter().enumerate().map(|(k, p)| p.as_ref().filter(|_| towing.get(k).copied().unwrap_or(false)).and_then(|(p, b)| trailer_split(p, b))).collect();
        let parts = pools.iter().map(|p| p.as_ref().map(|(_, b)| blast_parts(b)).unwrap_or_default()).collect();
        let split_parts = splits.iter().map(|s| s.as_ref().map(|s| (blast_parts(&s.cab), blast_parts(&s.trailer)))).collect();
        let materials = pools.iter().map(|p| p.as_ref().map_or((0.0, 0.0), |(p, _)| if p.material.is_some() { DEFAULT_MATERIAL } else { p.collide })).collect();
        TrafficBodies { materials, pools, splits, bodies: std::collections::BTreeMap::new(), pending: HashMap::new(), trailer_push: HashMap::new(), towing: towing.to_vec(), blast_parts: parts, split_parts, blasted: Vec::new(), blast_pairs: Vec::new(), level: None }
    }

    /// Each pool's contact material for the coming step: the packed ones share theirs with the racers, whose cars
    /// change it (`matslots`).
    pub fn set_materials(&mut self, world: &mut World, of: impl Fn(&PoolPhysics) -> (f32, f32)) {
        let new: Vec<(f32, f32)> = self.pools.iter().map(|p| p.as_ref().map_or((0.0, 0.0), |(p, _)| of(p))).collect();
        if new == self.materials {
            return;
        }
        for b in self.bodies.values().filter(|b| new[b.pool] != self.materials[b.pool]) {
            for h in std::iter::once(b.handle).chain(b.trailer.as_ref().map(|t| t.handle)) {
                crate::vehicle::set_material(world, h, new[b.pool]);
            }
        }
        self.materials = new;
    }

    /// The level the props share, for the vehicles' active records.
    pub fn set_level(&mut self, level: crate::props::Level) {
        self.level = Some(level);
    }

    /// FUN_00223DA0 for the car in `slot` (`PartEvent::Left`, from the traffic's update before the next step): a
    /// physical car's vehicles go back to the pool (FUN_00229FC8), their records freed at once (the cab's vt+0x54, the
    /// trailer's vt+0x20). The body itself goes with the car (`pre_step`).
    pub fn left(&mut self, slot: usize) {
        let Some(b) = self.bodies.get_mut(&slot) else { return };
        if let Some(level) = &self.level {
            let mut level = level.lock().unwrap();
            for r in b.records.drain(..) {
                level.leave(r);
            }
        }
    }

    pub fn remove_all(&mut self, world: &mut World) {
        for (_, b) in std::mem::take(&mut self.bodies) {
            world.physics.remove_body(b.handle);
            if let Some(t) = b.trailer {
                world.physics.remove_body(t.handle);
            }
        }
    }

    /// Before a step: a body for every car (removed with the car), the static ones moved to the car's pose (their
    /// velocity is the car's, the instance's vt+0x20 FUN_0022A1F0), a static 18-wheeler's trailer children at its
    /// trailer matrix; the physical ones' wheels (FUN_002188B0, after the previous step's solve), an 18-wheeler's
    /// hitch (FUN_002646B8 from the traffic tick FUN_00226FD8) and the sleep objects (FUN_004E9820, which sees those
    /// forces and the contact impulses).
    pub fn pre_step(&mut self, world: &mut World, cars: &[CarPose]) {
        let live: HashMap<usize, &CarPose> = cars.iter().map(|c| (c.slot, c)).collect();
        let gone: Vec<usize> = self.bodies.iter().filter(|(k, b)| live.get(k).is_none_or(|c| c.stamp != b.stamp)).map(|(&k, _)| k).collect();
        for k in gone {
            self.left(k);
            if let Some(b) = self.bodies.remove(&k) {
                world.physics.remove_body(b.handle);
                if let Some(t) = b.trailer {
                    world.physics.remove_body(t.handle);
                }
            }
        }
        let dt = world.physics.integration_parameters.dt;
        for c in cars {
            let Some(Some((phys, bound))) = self.pools.get(c.pool) else { continue };
            let material = self.materials[c.pool];
            let split = self.splits.get(c.pool).and_then(|s| s.as_ref());
            let (_, r, t) = c.matrix.to_scale_rotation_translation();
            if !self.bodies.contains_key(&c.slot) {
                let body = RigidBodyBuilder::kinematic_position_based()
                    .can_sleep(false)
                    .pose(Pose::from_parts(t, r))
                    .gravity_scale(phys.gravity)
                    .additional_mass_properties(MassProperties::new(Vec3::new(0.0, phys.cg_height, 0.0), phys.mass, Vec3::from(phys.inertia)));
                let handle = world.physics.insert_body(body);
                world.bound_types.insert(handle, bound_type(bound));
                let mut parts = Vec::new();
                match split {
                    Some(s) => {
                        insert_colliders(world, handle, &s.cab, material, Pose::IDENTITY, kinematic_groups(phys.type_flags), true);
                        let at = c.trailer.map_or(Pose::IDENTITY, |m| trailer_on_car(Pose::from_parts(t, r), pose_of(m)));
                        parts = insert_colliders(world, handle, &s.trailer, material, at, kinematic_groups(phys.type_flags), true);
                    }
                    None => {
                        insert_colliders(world, handle, bound, material, Pose::IDENTITY, kinematic_groups(phys.type_flags), true);
                    }
                }
                self.bodies.insert(c.slot, Body { handle, stamp: c.stamp, pool: c.pool, physical: None, held: None, time: 0.0, parts, trailer: None, records: Vec::new() });
            }
            let b = self.bodies.get_mut(&c.slot).expect("inserted");
            let handle = b.handle;
            if b.physical.is_none() {
                if let Some(body) = world.physics.bodies.get_mut(handle) {
                    body.set_next_kinematic_position(Pose::from_parts(t, r));
                }
                // FUN_00227C50 each frame of the driving step (FUN_00227938): the trailer's children follow its matrix.
                if let Some(m) = c.trailer {
                    let at = trailer_on_car(Pose::from_parts(t, r), pose_of(m));
                    for &(h, own) in &b.parts {
                        if let Some(col) = world.physics.colliders.get_mut(h) {
                            col.set_position_wrt_parent(at * own);
                        }
                    }
                }
                continue;
            }
            let (mass, inertia) = match split {
                Some(s) => (s.cab_mass, s.cab_inertia),
                None => (phys.mass, Vec3::from(phys.inertia)),
            };
            let Some(body) = world.physics.bodies.get(handle) else { continue };
            let (rot, origin, com, linvel, angvel) = (*body.rotation(), body.translation(), body.center_of_mass(), body.linvel(), body.angvel());
            let pose = Sleep::pose(body);
            let (j, jw) = crate::props::contact_impulse(world, body, com);
            let trailer = b.trailer.as_ref().and_then(|tr| world.physics.bodies.get(tr.handle).map(|tb| (tb, tr.handle)));
            let trailer_state = trailer.map(|(tb, h)| {
                let com = tb.center_of_mass();
                let (j, jw) = crate::props::contact_impulse(world, tb, com);
                (h, *tb.rotation(), tb.translation(), com, tb.linvel(), tb.angvel(), Sleep::pose(tb), j, jw)
            });
            let n = phys.wheels.len();
            let first = split.map_or(n, |s| s.first.min(n));
            let lift = phys.wheels.first().map_or(0.0, |w| w[1]);
            let cast = |world: &World, frame: &Frame, k: usize| {
                let point = wheel_point(frame, phys.wheels[k]);
                let (from, to) = wheel_ray(frame, point, phys.travel);
                let len = (to - from).length();
                let dir = (to - from) / len;
                // The probe skips the car's object alone (FUN_002188B0's argument 8, car +0x30), not its trailer's.
                let hit = crate::vehicle::wheel_probe(world, handle, true, false, from, dir, len).map(|(_, t, normal)| Hit { point: from + dir * t, normal });
                (point, hit)
            };
            let gravity = world.physics.gravity * phys.gravity;
            let Some((wheels, sleep)) = &mut b.physical else { continue };
            // The cab's (or the lone car's) wheels: with a trailer they run lying over too (FUN_002188B0).
            let mut cab = Step::default();
            let frame = Frame::of(rot, origin);
            if sleep.state == 1 && (0.0 < frame.up.y || split.is_some()) {
                for k in 0..first {
                    let (point, hit) = cast(world, &frame, k);
                    let hitched = split.map(|s| (hitched_load(phys, s, k < 2, false), lift));
                    let input = WheelInput { phys, frame, com, linvel, angvel, point, hit, front: k < 2, steer: c.steer, speed: c.speed, dt, hitched };
                    wheel(&mut wheels[k], &input, &mut cab.acc);
                }
            }
            let pending = self.pending.remove(&c.slot).unwrap_or_default();
            // The trailer's wheels, on its own matrix (trailer +0x160), then the hitch.
            let mut trl = Step::default();
            if let (Some(s), Some(tr), Some((_, trot, torigin, tcom, tlin, tang, _, tj, tjw))) = (split, &mut b.trailer, trailer_state.as_ref()) {
                let tframe = Frame::of(*trot, *torigin);
                if tr.sleep.state == 1 {
                    for k in first..n {
                        let (point, hit) = cast(world, &tframe, k);
                        let input = WheelInput { phys, frame: tframe, com: *tcom, linvel: *tlin, angvel: *tang, point, hit, front: k < 2, steer: c.steer, speed: c.speed, dt, hitched: Some((hitched_load(phys, s, false, true), lift)) };
                        wheel(&mut tr.wheels[k], &input, &mut trl.acc);
                    }
                    tr.time += dt;
                }
                let (Some(cb), Some(tb)) = (world.physics.bodies.get(handle), world.physics.bodies.get(tr.handle)) else { continue };
                let awake = |state: u8, f: Vec3, m: f32| if state == 1 { f + gravity * m } else { Vec3::ZERO };
                let ha = hitch_body(cb, s.cab_mass, s.cab_inertia, awake(sleep.state, cab.acc.force + pending.0, s.cab_mass), if sleep.state == 1 { cab.acc.torque + pending.1 } else { Vec3::ZERO }, (j, jw), sleep.state == 1);
                let hb = hitch_body(tb, s.trailer_mass, s.trailer_inertia, awake(tr.sleep.state, trl.acc.force, s.trailer_mass), if tr.sleep.state == 1 { trl.acc.torque } else { Vec3::ZERO }, (*tj, *tjw), tr.sleep.state == 1);
                let out = tr.hitch.step(&ha, &hb);
                cab.acc.force += out.force[0];
                cab.acc.torque += out.torque[0];
                cab.impulse = out.impulse[0];
                cab.angular = out.angular[0];
                trl.acc.force += out.force[1];
                trl.acc.torque += out.torque[1];
                trl.impulse = out.impulse[1];
                trl.angular = out.angular[1];
                trl.acc.push(out.push);
                trl.turn = out.turn;
            }
            // The cab.
            if sleep.state != 1 {
                // Frozen or asleep: no wheels (FUN_004F24E8 skips a record whose sleep object is not awake), no
                // integration; the impulses and a force from outside (Roar's push) can wake it (FUN_0057C060). A quiet
                // step clears them (FUN_00578BB0).
                let jj = j + cab.impulse;
                let dv = (jj + pending.0 * dt) / mass;
                let action = sleep.update(Vec3::ZERO, Vec3::ZERO, dv, jj / mass, Vec3::ZERO, pose);
                apply_sleep(world, handle, &mut b.held, action, phys.gravity, inertia, rot, dv, jw + cab.angular + pending.1 * dt);
            } else {
                b.time += dt;
                // The sleep test with this step's forces (the wheels, the hitch and gravity), the contact and hitch
                // impulses and the wheels' push (+0xC0; +0xD8 is 0 there, FUN_005792E0 clears it after each
                // integration).
                let dv = ((cab.acc.force + pending.0 + gravity * mass) * dt + j + cab.impulse) / mass;
                let action = sleep.update(linvel, angvel, dv, (j + cab.impulse) / mass, cab.acc.push, pose);
                apply_step(world, handle, &cab, pending);
                apply_sleep(world, handle, &mut b.held, action, phys.gravity, inertia, rot, dv, jw + cab.angular);
            }
            if let (Some(s), Some(tr), Some((th, trot, _, _, tlin, tang, tpose, tj, tjw))) = (split, &mut b.trailer, trailer_state) {
                let m = s.trailer_mass;
                if tr.sleep.state != 1 {
                    let (f, t) = self.trailer_push.remove(&c.slot).unwrap_or_default();
                    let (jj, tjw) = (tj + trl.impulse + f * dt, tjw + t * dt);
                    let action = tr.sleep.update(Vec3::ZERO, Vec3::ZERO, jj / m, jj / m, Vec3::ZERO, tpose);
                    apply_sleep(world, th, &mut tr.held, action, phys.gravity, s.trailer_inertia, trot, jj / m, tjw + trl.angular);
                } else {
                    let dv = ((trl.acc.force + gravity * m) * dt + tj + trl.impulse) / m;
                    let action = tr.sleep.update(tlin, tang, dv, (tj + trl.impulse) / m, trl.acc.push, tpose);
                    apply_step(world, th, &trl, (Vec3::ZERO, Vec3::ZERO));
                    apply_sleep(world, th, &mut tr.held, action, phys.gravity, s.trailer_inertia, trot, dv, tjw + trl.angular);
                }
            }
        }
        self.pending.clear();
        self.trailer_push.clear();
    }

    /// The wheels' pushes on the static cars they stand on, before the step (`Props::wheel_push`); returns the slots
    /// made physical.
    pub fn wheel_push(&mut self, world: &mut World, pushes: &[crate::vehicle::WheelPush], cars: &[CarPose]) -> Vec<usize> {
        let mut out = Vec::new();
        for p in pushes {
            let Some(c) = cars.iter().find(|c| !c.physical && self.handle(c.slot) == Some(p.body)) else { continue };
            let Some(b) = self.bodies.get(&c.slot).filter(|b| b.physical.is_none()) else { continue };
            let Some(Some((phys, _))) = self.pools.get(b.pool) else { continue };
            let Some(rest) = p.past(phys.impulse_sq.max(0.0).sqrt()) else { continue };
            if self.go_physical(world, c, c.velocity) {
                out.push(c.slot);
                if let Some(b) = world.physics.bodies.get_mut(p.body) {
                    b.apply_impulse_at_point(rest, p.at, true);
                }
            }
        }
        out
    }

    /// The blasts against the traffic, before the step (F-17, damage.md "The other pair tests"): each live blast's
    /// force contacts on each car's bound parts, a static 18-wheeler's trailer at its trailer matrix. A static car
    /// whose pair's summed impulse Σ F · `dt` (FUN_004A2D60) passes √ pool +0x290 (FUN_004DF520, unscaled) becomes
    /// physical as by a contact ([`Self::activate`]); returns those slots. Then every physical body takes −F at
    /// each contact point (FUN_004DDE20), an awake one for this step, a frozen one for its next sleep test, an 18-wheeler's cab × 0.45 (its contact callback FUN_00227FC8
    /// scales the contacts against a type-11 object before), its trailer × 0.25 (FUN_0021E450), taken back by [`Self::unblast`] after it.
    pub fn blast(&mut self, world: &mut World, blasts: &crate::explosion::Explosions, dt: f32, cars: &[CarPose]) -> Vec<usize> {
        self.blasted.clear();
        self.blast_pairs.clear();
        let mut out = Vec::new();
        if blasts.live_blasts().next().is_none() {
            return out;
        }
        for c in cars.iter().filter(|c| !c.physical) {
            let Some(b) = self.bodies.get(&c.slot).filter(|b| b.physical.is_none() && b.stamp == c.stamp) else { continue };
            let Some(Some((phys, _))) = self.pools.get(b.pool) else { continue };
            let limit = phys.impulse_sq.max(0.0).sqrt();
            let objs = self.blast_objects(world, c);
            let hit = blasts.live_blasts().any(|blast| {
                objs.iter().any(|(_, _, parts)| {
                    let j = parts.iter().flat_map(|(m, p)| p.forces(blast, *m)).map(|(_, f)| f).sum::<Vec3>() * dt;
                    limit < j.length()
                })
            });
            if hit {
                log::debug!("traffic car {} physical: a blast past {limit:.0} N·s", c.slot);
                if self.go_physical(world, c, c.velocity) {
                    out.push(c.slot);
                }
            }
        }
        let (mut done, mut pairs, mut resting) = (Vec::new(), Vec::new(), Vec::new());
        for c in cars {
            let Some(b) = self.bodies.get(&c.slot).filter(|b| b.physical.is_some() && b.stamp == c.stamp) else { continue };
            let towing = self.towing.get(b.pool).copied().unwrap_or(false);
            let awake = |h: RigidBodyHandle| {
                if h == b.handle {
                    b.held.is_none()
                } else {
                    b.trailer.as_ref().is_some_and(|t| t.held.is_none())
                }
            };
            for (h, towed, parts) in self.blast_objects(world, c) {
                let awake = awake(h);
                let scale = if towed { 0.25 } else if towing { 0.45 } else { 1.0 };
                let Some(body) = world.physics.bodies.get_mut(h) else { continue };
                let com = body.center_of_mass();
                let (mut force, mut torque) = (Vec3::ZERO, Vec3::ZERO);
                for blast in blasts.live_blasts() {
                    let (mut sum, mut mean, mut n) = (Vec3::ZERO, Vec3::ZERO, 0.0);
                    for (at, f, own) in parts.iter().flat_map(|(m, p)| p.contacts(blast, *m)) {
                        sum -= f * scale;
                        torque += (at - com).cross(-f * scale);
                        mean += at + own;
                        n += 2.0;
                    }
                    force += sum;
                    if !towed && 0.0 < n {
                        pairs.push((c.slot, sum.length() * dt, mean / n));
                    }
                }
                if force != Vec3::ZERO && !awake {
                    // The next sleep test reads it (FUN_0057C060).
                    resting.push((c.slot, towed, force, torque));
                } else if force != Vec3::ZERO {
                    body.add_force(force, true);
                    body.add_torque(torque, true);
                    done.push((h, force, torque));
                }
            }
        }
        for (slot, towed, force, torque) in resting {
            let e = if towed { &mut self.trailer_push } else { &mut self.pending }.entry(slot).or_default();
            e.0 += force;
            e.1 += torque;
        }
        self.blasted = done;
        self.blast_pairs = pairs;
        out
    }

    /// A car's objects as a blast meets them: its body's (an 18-wheeler's cab, and while static its trailer
    /// at the trailer matrix) and a physical trailer's with `true`, each with its parts at their world matrices.
    #[allow(clippy::type_complexity)]
    fn blast_objects<'a>(&'a self, world: &World, c: &CarPose) -> Vec<(RigidBodyHandle, bool, Vec<(Mat4, &'a crate::explosion::Part)>)> {
        fn place(m: Mat4, parts: &[(Mat4, crate::explosion::Part)]) -> Vec<(Mat4, &crate::explosion::Part)> {
            parts.iter().map(|(l, p)| (m * *l, p)).collect()
        }
        let pose = |h: RigidBodyHandle| world.physics.bodies.get(h).map(|b| Mat4::from_rotation_translation(*b.rotation(), b.translation()));
        let Some(b) = self.bodies.get(&c.slot).filter(|b| b.stamp == c.stamp) else { return Vec::new() };
        let Some(at) = pose(b.handle) else { return Vec::new() };
        match self.split_parts.get(b.pool).and_then(|s| s.as_ref()) {
            None => vec![(b.handle, false, place(at, self.blast_parts.get(b.pool).map_or(&[][..], |v| &v[..])))],
            Some((cab, trailer)) => match b.trailer.as_ref().and_then(|t| pose(t.handle).map(|m| (t.handle, m))) {
                Some((th, tm)) => vec![(b.handle, false, place(at, cab)), (th, true, place(tm, trailer))],
                None => {
                    let mut all = place(at, cab);
                    let tm = c.trailer.map_or(at, |m| {
                        let (_, r, t) = m.to_scale_rotation_translation();
                        Mat4::from_rotation_translation(r, t)
                    });
                    all.extend(place(tm, trailer));
                    vec![(b.handle, false, all)]
                }
            },
        }
    }

    /// After the step(s): the blasts' forces of [`Self::blast`] taken off the bodies again.
    pub fn unblast(&mut self, world: &mut World) {
        for (h, f, t) in self.blasted.drain(..) {
            if let Some(body) = world.physics.bodies.get_mut(h) {
                body.add_force(-f, false);
                body.add_torque(-t, false);
            }
        }
    }

    /// Adds a force and a torque to the body of the car in `slot` for its next step; a frozen or asleep one is woken by
    /// it when it would move the car (the sleep test FUN_004F27F0 counts the force).
    pub fn push(&mut self, slot: usize, force: Vec3, torque: Vec3) {
        let e = self.pending.entry(slot).or_default();
        e.0 += force;
        e.1 += torque;
    }

    /// The body of a car, by slot (`CarPose::slot`): an 18-wheeler's cab.
    pub fn handle(&self, slot: usize) -> Option<RigidBodyHandle> {
        self.bodies.get(&slot).map(|b| b.handle)
    }

    /// An 18-wheeler's two bodies while its trailer has its vehicle (the hitch's A and B, FUN_002C4720's pair).
    pub fn hitch(&self, slot: usize) -> Option<(RigidBodyHandle, RigidBodyHandle)> {
        let b = self.bodies.get(&slot)?;
        b.trailer.as_ref().map(|t| (b.handle, t.handle))
    }

    /// Every hitch's pair of bodies (the contact hooks drop their contacts).
    pub fn hitches(&self) -> Vec<(RigidBodyHandle, RigidBodyHandle)> {
        self.bodies.values().filter_map(|b| b.trailer.as_ref().map(|t| (b.handle, t.handle))).collect()
    }

    /// Every car's body and every trailer's (the contact hooks' type-6 / type-7 side).
    pub fn handles(&self) -> Vec<RigidBodyHandle> {
        self.bodies.values().flat_map(|b| std::iter::once(b.handle).chain(b.trailer.as_ref().map(|t| t.handle))).collect()
    }

    /// The physical cars (the level's active list) whose archetype's `TypeFlags` meet `mask`: a hitched 18-wheeler's
    /// pair carries the default 1 ([`Self::handles_typed`]).
    pub fn active_typed(&self, mask: u32) -> Vec<RigidBodyHandle> {
        let plain = self.bodies.values().filter(|b| b.physical.is_some() && b.trailer.is_none() && self.pools.get(b.pool).and_then(|p| p.as_ref()).is_some_and(|(p, _)| p.type_flags & mask != 0)).map(|b| b.handle);
        let hitched = self.bodies.values().filter(|b| b.physical.is_some() && DEFAULT_TYPE & mask != 0).filter_map(|b| b.trailer.as_ref().map(|t| [b.handle, t.handle])).flatten();
        plain.chain(hitched).collect()
    }

    /// The bodies whose archetype's `TypeFlags` meet `mask` (the level probes' type mask, FUN_004E8408): a car's is its
    /// pool's packed one, but a physical 18-wheeler's cab and trailer take the trailer object's own two (+0xC8 and
    /// +0x108, FUN_00217F00 / FUN_00218380 → FUN_004DEF50), built by FUN_004D8F48 with the default flags
    /// (FUN_004D8A70: DAT_00619ED4 = 1) and never typed after.
    pub fn handles_typed(&self, mask: u32) -> Vec<RigidBodyHandle> {
        let plain = self.bodies.values().filter(|b| b.trailer.is_none() && self.pools.get(b.pool).and_then(|p| p.as_ref()).is_some_and(|(p, _)| p.type_flags & mask != 0)).map(|b| b.handle);
        let hitched = self.bodies.values().filter(|_| DEFAULT_TYPE & mask != 0).filter_map(|b| b.trailer.as_ref().map(|t| [b.handle, t.handle])).flatten();
        plain.chain(hitched).collect()
    }

    /// The slot of a body (a car's, or its trailer's: FUN_002C4720 reaches the trailer through object +0x40), and
    /// whether it is physical (an active level object, FUN_002C4720's both-records test).
    pub fn slot_of(&self, h: RigidBodyHandle) -> Option<(usize, bool)> {
        self.bodies.iter().find(|(_, b)| b.handle == h || b.trailer.as_ref().is_some_and(|t| t.handle == h)).map(|(&s, b)| (s, b.physical.is_some()))
    }

    /// A physical car's wheel compressions (wheel +0x08), by body slot; None for a static or missing body. An
    /// 18-wheeler's are the cab's and the trailer's vehicle's summed (FUN_0022AEC8; each wheel runs on one of them).
    pub fn compressions(&self, slot: usize) -> Option<Vec<f32>> {
        let b = self.bodies.get(&slot)?;
        let mut out: Vec<f32> = b.physical.as_ref()?.0.iter().map(|w| w.compression).collect();
        if let Some(t) = &b.trailer {
            for (o, w) in out.iter_mut().zip(&t.wheels) {
                *o += w.compression;
            }
        }
        Some(out)
    }

    /// After the step(s): frozen and sleeping cars back at their held poses and at rest.
    pub fn hold(&self, world: &mut World) {
        let held = self.bodies.values().flat_map(|b| std::iter::once((b.handle, b.held)).chain(b.trailer.as_ref().map(|t| (t.handle, t.held))));
        for (h, pose) in held {
            let Some(pose) = pose else { continue };
            if let Some(body) = world.physics.bodies.get_mut(h) {
                body.set_position(pose, false);
                body.set_linvel(Vec3::ZERO, false);
                body.set_angvel(Vec3::ZERO, false);
            }
        }
    }

    /// FUN_00229C78: the car takes its vehicle (FUN_00217BC8, or with a trailer FUN_00217F00 for the cab and
    /// FUN_00218380 for the trailer, whose body starts at the trailer matrix with the cab's velocity, then the hitch
    /// FUN_002642C8 with the anchors at −CG and the pivot at the trailer wheels' mean + anchor B).
    ///
    /// The vehicles come from the manager's pool +0x128 (FUN_0021C160 → FUN_00219110): 16 of 0x2D0 bytes (FUN_00218F68,
    /// and the packed pool's fixup FUN_002193A0), so with none free the car stays static (FUN_00229C78 returns 0), and
    /// an 18-wheeler needing a second for its trailer with none left gives the first back (FUN_0021C180) and stays.
    fn go_physical(&mut self, world: &mut World, c: &CarPose, velocity: Vec3) -> bool {
        let in_use: usize = self.bodies.values().filter(|b| b.physical.is_some()).map(|b| 1 + b.trailer.is_some() as usize).sum();
        let Some(b) = self.bodies.get_mut(&c.slot).filter(|b| b.physical.is_none() && b.stamp == c.stamp) else { return false };
        let Some(Some((phys, _))) = self.pools.get(b.pool) else { return false };
        let split = self.splits.get(b.pool).and_then(|s| s.as_ref());
        if VEHICLES < in_use + 1 + split.is_some() as usize {
            return false;
        }
        let Some(body) = world.physics.bodies.get(b.handle) else { return false };
        b.physical = Some((vec![Wheel::default(); phys.wheels.len()], Sleep::new(Sleep::pose(body))));
        b.time = 0.0;
        // The vehicles' records (level vt+0xD0(…, vehicle, 1) → vt+0x104 with +0x12 = 1): the cab's (FUN_00217BC8 /
        // FUN_00217F00), then the trailer's (FUN_00218380), in list B when the level steps.
        if let Some(level) = &self.level {
            let mut level = level.lock().unwrap();
            b.records = std::iter::once(()).chain(split.map(|_| ())).map(|_| level.enter_kept()).collect();
        }
        let handle = b.handle;
        let car_pose = *body.position();
        if split.is_some() {
            for (h, _) in std::mem::take(&mut b.parts) {
                world.physics.remove_collider(h);
            }
        }
        if let Some(body) = world.physics.bodies.get_mut(handle) {
            body.set_body_type(RigidBodyType::Dynamic, true);
            if let Some(s) = split {
                body.set_additional_mass_properties(MassProperties::new(s.cab_cg, s.cab_mass, s.cab_inertia), true);
            }
            body.set_linvel(velocity, true);
            body.set_angvel(Vec3::ZERO, true);
        }
        // A physical cab has the trailer object's archetype (the default type), else the pool's.
        let ty = if split.is_some() { DEFAULT_TYPE } else { phys.type_flags };
        crate::props::set_groups(world, handle, seen_by_cameras(crate::props::awake_groups(), ty));
        if let Some(s) = split {
            let at = c.trailer.map_or(car_pose, pose_of);
            let tb = RigidBodyBuilder::dynamic()
                .can_sleep(false)
                .pose(at)
                .gravity_scale(phys.gravity)
                .additional_mass_properties(MassProperties::new(s.trailer_cg, s.trailer_mass, s.trailer_inertia))
                .linvel(velocity);
            let th = world.physics.insert_body(tb);
            world.bound_types.insert(th, bound_type(&s.trailer));
            world.bound_types.insert(handle, bound_type(&s.cab));
            insert_colliders(world, th, &s.trailer, self.materials[b.pool], Pose::IDENTITY, crate::props::awake_groups(), true);
            let (Some(cb), Some(tb)) = (world.physics.bodies.get(handle), world.physics.bodies.get(th)) else { return true };
            let ha = hitch_body(cb, s.cab_mass, s.cab_inertia, Vec3::ZERO, Vec3::ZERO, Default::default(), false);
            let hb = hitch_body(tb, s.trailer_mass, s.trailer_inertia, Vec3::ZERO, Vec3::ZERO, Default::default(), false);
            let hitch = Hitch::new(&ha, &hb, -s.cab_cg, -s.trailer_cg, s.pivot - s.trailer_cg);
            let sleep = Sleep::new(Sleep::pose(tb));
            b.trailer = Some(Trailer { handle: th, wheels: vec![Wheel::default(); phys.wheels.len()], sleep, held: None, time: 0.0, hitch });
        }
        true
    }

    /// After a step: every static car whose summed contact impulse with one other body passes √ pool +0x290 becomes
    /// physical (FUN_00229988 → FUN_00229C78; FUN_00229988 clears +0x15B first, so FUN_00217A88 gives the body the
    /// car's velocity; the caller clears the car's flag, `CityTraffic::clear_roar`).
    /// Returns the slots that did, so the caller solves the step again.
    pub fn activate(&mut self, world: &mut World, cars: &[CarPose]) -> Vec<usize> {
        let mut out = Vec::new();
        for c in cars.iter().filter(|c| !c.physical) {
            let Some(b) = self.bodies.get(&c.slot).filter(|b| b.physical.is_none() && b.stamp == c.stamp) else { continue };
            let Some(Some((phys, _))) = self.pools.get(b.pool) else { continue };
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let limit = phys.impulse_sq.max(0.0).sqrt();
            let Some(j) = crate::props::pair_impulses(world, body).iter().map(|(_, j)| j.length()).find(|&j| limit < j) else { continue };
            log::debug!("traffic car {} physical: pair impulse {j:.0} > {limit:.0} N·s", c.slot);
            if self.go_physical(world, c, c.velocity) {
                out.push(c.slot);
            }
        }
        out
    }

    /// The contact callback's input (the instance's vt+0x54 FUN_00227FC8, per contact pair after the solve): each
    /// car's summed impulse with each other body (FUN_004A3B30), whether that body is `player`, the contact point,
    /// and the other body's slot when it is a traffic car. The pair with the car's own trailer is dropped (its
    /// contact count zeroed).
    pub fn contacts(&self, world: &World, player: Option<RigidBodyHandle>) -> Vec<(usize, f32, bool, Vec3, Option<usize>)> {
        let mut out = Vec::new();
        for (&slot, b) in &self.bodies {
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let own = b.trailer.as_ref().map(|t| t.handle);
            for (other, j, point) in crate::props::pair_contacts(world, body) {
                if other.is_some() && other == own {
                    continue;
                }
                // The other body's traffic slot, for the type-6 test (FUN_00227FC8's knock; a trailer is type 7).
                let car = other.and_then(|h| self.bodies.iter().find(|(_, o)| o.handle == h).map(|(&s, _)| s));
                out.push((slot, j.length(), other.is_some() && other == player, point, car));
            }
        }
        out
    }

    /// The blasts' pairs of the step as [`Self::contacts`] gives the others. The mean point takes the contacts' +0x20
    /// as the game does, for a polygon in the bound's own frame, so it lies about halfway to the city's origin. The
    /// callback's sparks are at those +0x20 points, by the origin, and are not run.
    pub fn take_blast_pairs(&mut self) -> Vec<(usize, f32, bool, Vec3, Option<usize>)> {
        std::mem::take(&mut self.blast_pairs).into_iter().map(|(slot, j, at)| (slot, j, false, at, None)).collect()
    }

    /// FUN_001D4628's input for every contact pair of every car (after the solve, as [`Self::contacts`]): the slot, the
    /// contact points on the car's side (contact +0x20, world), the contacts' normal (summed, normalised, pointing from
    /// the car to the other), the car body's velocity at the first point (its vt+0x40) and the other body's there,
    /// the other body's velocity (its entity +0x40; 0 without one) and the car matrix's up row y (+0x50).
    pub fn spark_pairs(&self, world: &World) -> Vec<SparkPair> {
        let mut out = Vec::new();
        for (&slot, b) in &self.bodies {
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let own = b.trailer.as_ref().map(|t| t.handle);
            let up_y = (*body.rotation() * Vec3::Y).y;
            for &col in body.colliders() {
                for pair in world.physics.narrow_phase.contact_pairs_with(col) {
                    if !pair.has_any_active_contact() {
                        continue;
                    }
                    let first = pair.collider1 == col;
                    let other = if first { pair.collider2 } else { pair.collider1 };
                    let (Some(co), Some(oc)) = (world.physics.colliders.get(col), world.physics.colliders.get(other)) else { continue };
                    let other_body = oc.parent();
                    if other_body.is_some() && other_body == own {
                        continue;
                    }
                    let lead = world.other_is_first(b.handle, oc);
                    let mut points = Vec::new();
                    for m in pair.manifolds() {
                        for p in &m.points {
                            points.push(match (lead, first) {
                                (false, true) => co.position().transform_point(p.local_p1),
                                (false, false) => co.position().transform_point(p.local_p2),
                                (true, true) => oc.position().transform_point(p.local_p2),
                                (true, false) => oc.position().transform_point(p.local_p1),
                            });
                        }
                    }
                    if points.is_empty() {
                        continue;
                    }
                    out.push(SparkPair {
                        slot,
                        normal: crate::sparks::pair_normal(pair, first != lead),
                        v_self: world.point_velocity_before(b.handle, points[0]),
                        v_other_point: other_body.map_or(Vec3::ZERO, |h| world.point_velocity_before(h, points[0])),
                        v_other: other_body.map_or(Vec3::ZERO, |h| world.linvel_before(h)),
                        has_other: other_body.is_some(),
                        up_y,
                        points,
                    });
                }
            }
        }
        out
    }

    /// Makes the car in `slot` physical whatever the impulse (FUN_0021DC08 → FUN_00229C78: an Agro strike, Roar's push,
    /// a braking car's touch); false when it has no body or is physical already. The body takes FUN_00217A88's
    /// velocity (Roar's rule with +0x15B set).
    pub fn force(&mut self, world: &mut World, car: &CarPose) -> bool {
        let velocity = if car.roar { roar_velocity(car.velocity, car.matrix.z_axis.truncate()).0 } else { car.velocity };
        self.go_physical(world, car, velocity)
    }

    /// After the step(s): the physical cars' poses, velocities and sleep states for the traffic tick.
    pub fn reports(&self, world: &World) -> Vec<Report> {
        self.bodies
            .iter()
            .filter_map(|(&slot, b)| {
                let (_, sleep) = b.physical.as_ref()?;
                let body = world.physics.bodies.get(b.handle)?;
                let trailer = b.trailer.as_ref().and_then(|t| world.physics.bodies.get(t.handle)).map(|t| (*t.rotation(), t.translation()));
                Some(Report { slot, rotation: *body.rotation(), origin: body.translation(), velocity: body.linvel(), asleep: sleep.state == 2, still: sleep.state != 1, time: b.time, trailer })
            })
            .collect()
    }

    /// FUN_00215B70's input for the car in `slot`: None unless physical, else the body's speed when a wheel's skid flag
    /// is set (wheel +0x10, the first found), 0 otherwise.
    pub fn skid_speed(&self, world: &World, slot: usize) -> Option<f32> {
        let b = self.bodies.get(&slot)?;
        let (wheels, _) = b.physical.as_ref()?;
        let body = world.physics.bodies.get(b.handle)?;
        Some(if wheels.iter().any(|w| w.skid) { body.linvel().length() } else { 0.0 })
    }

    /// The tyre smoke's emitter settings (FUN_00226FD8 at 0x227580..0x2276B4) for the car in `slot`: for each of the
    /// first four wheels whose skid flag (+0x10) is set, the model wheel position (+0x36C + 0xC·i) through the car's
    /// matrix (+0x40.., the body's pose) and 0.3 × the body's velocity at that point (FUN_004DB650).
    pub fn tyre_smoke(&self, world: &World, slot: usize) -> Vec<(Vec3, Vec3)> {
        let Some(b) = self.bodies.get(&slot) else { return Vec::new() };
        let (Some((wheels, _)), Some(Some((phys, _))), Some(body)) = (&b.physical, self.pools.get(b.pool), world.physics.bodies.get(b.handle)) else {
            return Vec::new();
        };
        let frame = Frame::of(*body.rotation(), body.translation());
        tyre_smoke(&frame, body.center_of_mass(), body.linvel(), body.angvel(), wheels, &phys.wheels)
    }

    /// FUN_00229FC8's release: the vehicle back to the pool, the car a static object again at its pose. With a
    /// trailer (FUN_00218310 / FUN_002187D8 / FUN_002644F8): its body goes, its children back into the car's
    /// composite at trailer × car⁻¹ (FUN_00227C50).
    ///
    /// The records: FUN_00217E90's vt+0x54 frees the cab's (the tick runs in the traffic's update, after the world step,
    /// so outside it), FUN_002187D8's vt+0x20 removes the trailer's object; FUN_00229FC8's own vt+0x54 on the car then
    /// finds it inactive. Here the tick runs before the step's end, so the frees wait for it (`leave_after_step`).
    pub fn release(&mut self, world: &mut World, slot: usize) {
        let Some(b) = self.bodies.get_mut(&slot) else { return };
        b.physical = None;
        b.held = None;
        if let Some(level) = &self.level {
            let mut level = level.lock().unwrap();
            for r in b.records.drain(..) {
                level.leave_after_step(r);
            }
        }
        let handle = b.handle;
        if let Some(t) = b.trailer.take() {
            let trailer = world.physics.bodies.get(t.handle).map(|tb| *tb.position());
            world.physics.remove_body(t.handle);
            let car = world.physics.bodies.get(handle).map(|cb| *cb.position());
            if let (Some(Some((phys, _))), Some(Some(s)), Some(car), Some(trailer)) = (self.pools.get(b.pool), self.splits.get(b.pool), car, trailer) {
                b.parts = insert_colliders(world, handle, &s.trailer, self.materials[b.pool], trailer_on_car(car, trailer), kinematic_groups(phys.type_flags), true);
                if let Some(body) = world.physics.bodies.get_mut(handle) {
                    body.set_additional_mass_properties(MassProperties::new(Vec3::new(0.0, phys.cg_height, 0.0), phys.mass, Vec3::from(phys.inertia)), false);
                }
            }
        }
        if let Some(body) = world.physics.bodies.get_mut(handle) {
            body.set_body_type(RigidBodyType::KinematicPositionBased, true);
            body.set_linvel(Vec3::ZERO, false);
            body.set_angvel(Vec3::ZERO, false);
            body.reset_forces(false);
            body.reset_torques(false);
        }
        let ty = self.pools.get(b.pool).and_then(|p| p.as_ref()).map_or(DEFAULT_TYPE, |(p, _)| p.type_flags);
        crate::props::set_groups(world, handle, kinematic_groups(ty));
    }
}

/// A physical vehicle's step into Rapier: the accumulated force and torque (plus `pending`), the hitch's impulses,
/// and the integration's push (+0xC0, FUN_00579870 → FUN_0057C610: a position shift, not a velocity) and turn
/// (+0xCC, about the centre of mass).
fn apply_step(world: &mut World, h: RigidBodyHandle, s: &Step, pending: (Vec3, Vec3)) {
    let Some(body) = world.physics.bodies.get_mut(h) else { return };
    body.reset_forces(false);
    body.reset_torques(false);
    body.add_force(s.acc.force + pending.0, true);
    body.add_torque(s.acc.torque + pending.1, true);
    if s.impulse != Vec3::ZERO || s.angular != Vec3::ZERO {
        body.apply_impulse(s.impulse, true);
        body.apply_torque_impulse(s.angular, true);
    }
    if s.acc.push != Vec3::ZERO || s.turn != Vec3::ZERO {
        let com = body.center_of_mass();
        let q = Quat::from_scaled_axis(s.turn);
        let origin = q * (body.translation() - com) + com + s.acc.push;
        let rot = (q * *body.rotation()).normalize();
        body.set_position(Pose::from_parts(origin, rot), true);
    }
}

/// The sleep object's transitions on a physical car's body (as the props' `pre_step`): frozen or asleep stops it and
/// holds it in place (gravity off); a wake integrates it again from rest with the impulses (momentum `dv` · mass,
/// angular momentum `jw` through the archetype's body-frame inertia).
#[allow(clippy::too_many_arguments)]
fn apply_sleep(world: &mut World, h: RigidBodyHandle, held: &mut Option<Pose>, action: SleepAction, gravity: f32, inertia: Vec3, rot: Quat, dv: Vec3, jw: Vec3) {
    let Some(body) = world.physics.bodies.get_mut(h) else { return };
    match action {
        SleepAction::None => {}
        SleepAction::Freeze | SleepAction::Deactivate => {
            body.set_linvel(Vec3::ZERO, false);
            body.set_angvel(Vec3::ZERO, false);
            body.set_gravity_scale(0.0, false);
            body.reset_forces(false);
            body.reset_torques(false);
            *held = Some(*body.position());
        }
        SleepAction::Wake => {
            let inertia = inertia.max(Vec3::splat(1e-6));
            body.set_gravity_scale(gravity, false);
            body.set_linvel(dv, true);
            body.set_angvel(rot * ((rot.inverse() * jw) / inertia), true);
            *held = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hitch sees an awake body before its last contacts, with their impulses as force; the sum is the same.
    #[test]
    fn the_hitch_reads_the_contacts_as_force() {
        let mut world = crate::vehicle::World::flat();
        let h = world.physics.insert_body(RigidBodyBuilder::dynamic().linvel(Vec3::X * 3.0).angvel(Vec3::Y * 2.0));
        let body = &world.physics.bodies[h];
        let j = (Vec3::X * 10.0, Vec3::Y * 4.0);
        let b = hitch_body(body, 10.0, Vec3::splat(4.0), Vec3::ZERO, Vec3::ZERO, j, true);
        assert!((b.linvel - Vec3::X * 2.0).length() < 1e-5 && (b.angvel - Vec3::Y).length() < 1e-5);
        assert!((b.linvel + b.force * b.inv_mass / 60.0 - body.linvel()).length() < 1e-5);
        let b = hitch_body(body, 10.0, Vec3::splat(4.0), Vec3::ZERO, Vec3::ZERO, j, false);
        assert_eq!((b.linvel, b.force), (Vec3::X * 3.0, Vec3::X * 600.0));
    }

    /// FUN_001D4628: out of range beyond 300 m; roof sparks only on a car lying over; scrape sparks from the graph
    /// velocity against the other body's.
    #[test]
    fn roars_velocity_rule() {
        // Below 4.47 m/s: −4.47 × the z row (forward × 4.47) at speed 11.175; below 22.35 m/s the velocity with speed
        // |v| + 11.175; faster, unchanged.
        let z = Vec3::new(0.0, 0.0, 1.0);
        assert_eq!(roar_velocity(Vec3::new(0.0, 0.0, -2.0), z), (Vec3::new(0.0, 0.0, -4.47), Some(11.175)));
        let (v, s) = roar_velocity(Vec3::new(10.0, 0.0, 0.0), z);
        assert_eq!((v, s), (Vec3::new(10.0, 0.0, 0.0), Some(21.175)));
        assert_eq!(roar_velocity(Vec3::new(30.0, 0.0, 0.0), z), (Vec3::new(30.0, 0.0, 0.0), None));
    }

    #[test]
    fn traffic_contact_sparks() {
        let pair = SparkPair {
            slot: 0,
            points: vec![Vec3::new(0.0, 0.5, 0.0)],
            normal: Vec3::X,
            v_self: Vec3::new(0.0, 0.0, 10.0),
            v_other_point: Vec3::ZERO,
            v_other: Vec3::ZERO,
            has_other: false,
            up_y: 1.0,
        };
        let mut rng = crate::sound::GameRand::new(9);
        let along = Vec3::new(0.0, 0.0, 10.0);
        let s = contact_sparks(&pair, along, Vec3::ZERO, &mut rng);
        assert_eq!(s.len(), 1, "upright: only the scrape");
        assert_eq!(s[0].count, 6);
        assert!(contact_sparks(&pair, along, Vec3::new(400.0, 0.0, 0.0), &mut rng).is_empty());
        assert!(contact_sparks(&pair, Vec3::new(10.0, 0.0, 0.0), Vec3::ZERO, &mut rng).is_empty(), "head on");
        // Another body moving with the car: no relative speed, no scrape.
        let with = SparkPair { has_other: true, v_other: along, ..pair.clone() };
        assert!(contact_sparks(&with, along, Vec3::ZERO, &mut rng).is_empty());
        // Lying over: the roof sparks too.
        let over = SparkPair { up_y: 0.2, ..pair };
        let s = contact_sparks(&over, along, Vec3::ZERO, &mut rng);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].count, s[0].velocity), (10, Vec3::new(0.0, 3.0, 10.0)));
    }

    fn civic() -> PoolPhysics {
        let load: f32 = 17583.236 / 4.0;
        let spring = load / 0.1;
        let tire_spring = 2.0 * load / 0.15;
        PoolPhysics {
            grip: 0.5,
            travel: 0.1,
            stretch: 0.15,
            weight: 17583.236,
            spring,
            damper: 2.0 * 0.05 * (spring * load).sqrt(),
            tire_spring,
            tire_damper: 2.0 * 0.05 * (tire_spring * load).sqrt(),
            impulse_sq: 4.0e6,
            cg_height: 0.787,
            sim_height: 0.2187,
            wheels: vec![[-0.726, 0.307, -1.362], [0.726, 0.307, -1.362], [-0.73, 0.307, 1.368], [0.73, 0.307, 1.368]],
            mass: 897.104,
            inertia: [1501.2, 1624.7, 1195.7],
            gravity: 2.0,
            type_flags: 0x1280,
            material: Some(29),
            collide: (0.25, 0.4),
        }
    }

    /// va_18wheeler_sh: the `.vehicle` tune, `tune/phys/va_18wheeler_sh_bound.phys`, the `.skel`'s wheel bones and
    /// the composite bound's three boxes.
    fn rig() -> (PoolPhysics, Bound) {
        let wheels = vec![
            [-0.959715, 0.547077, -5.244539],
            [0.960005, 0.55452, -5.244539],
            [-0.872169, 0.549016, -0.494732],
            [0.874341, 0.549016, -0.494732],
            [-0.872169, 0.549016, 0.673671],
            [0.874341, 0.549016, 0.67367],
            [-0.927134, 0.553408, 9.057745],
            [0.928386, 0.553408, 9.057745],
            [-0.927134, 0.553408, 10.34111],
            [0.928386, 0.553408, 10.34111],
        ];
        let (mass, gravity) = (10000.0f32, 2.0f32);
        let weight = mass * gravity * 9.8;
        let load = weight / 10.0;
        let spring = load / 0.1;
        let tire_spring = 2.0 * load / 0.15;
        let p = PoolPhysics {
            grip: 0.5,
            travel: 0.1,
            stretch: 0.15,
            weight,
            spring,
            damper: 2.0 * 0.05 * (spring * load).sqrt(),
            tire_spring,
            tire_damper: 2.0 * 0.05 * (tire_spring * load).sqrt(),
            impulse_sq: 2000.0 * 2000.0,
            cg_height: 0.0,
            sim_height: 0.0,
            wheels,
            mass,
            inertia: [418014.375, 360064.66, 97503.94],
            gravity,
            type_flags: 1,
            material: None,
            collide: (0.25, 0.4),
        };
        let child = |size: Vec3, centroid: Vec3| (Bound { shape: Shape::Box { size }, centroid, cg: None, materials: Vec::new() }, [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO]);
        let bound = Bound {
            shape: Shape::Composite {
                children: vec![
                    child(Vec3::new(2.306, 3.435, 8.771), Vec3::new(0.0, 2.002, -1.861)),
                    child(Vec3::new(2.46, 2.288, 13.196), Vec3::new(0.0, 2.692, 5.848)),
                    child(Vec3::new(2.46, 1.263, 4.091), Vec3::new(0.0, 0.916, 10.401)),
                ],
            },
            centroid: Vec3::ZERO,
            cg: None,
            materials: Vec::new(),
        };
        (p, bound)
    }

    /// FUN_003A77A0 raises the components below a twentieth of the largest.
    #[test]
    fn inertia_clamps_to_a_twentieth_of_the_largest() {
        assert_eq!(clamp_inertia(Vec3::new(100.0, 2.0, 50.0)), Vec3::new(100.0, 5.0, 50.0));
        assert_eq!(clamp_inertia(Vec3::new(1.0, 1.0, 1.0)), Vec3::ONE);
        assert_eq!(clamp_inertia(Vec3::ZERO), Vec3::ZERO);
    }

    /// FUN_00217F00 / FUN_00218380 on the 18-wheeler: 6 cab wheels, 6000 kg on child 0's box, 4000 kg on the rest
    /// with the parallel-axis terms, the CGs at the centroids' x / z and +0x29C (0), the pivot at the trailer wheels'
    /// mean; the static loads add up to the whole weight.
    #[test]
    fn an_18_wheeler_splits_into_cab_and_trailer() {
        let (p, bound) = rig();
        let s = trailer_split(&p, &bound).unwrap();
        assert_eq!(s.first, 6);
        assert_eq!((s.cab_mass, s.trailer_mass), (6000.0, 4000.0));
        assert_eq!(s.cab_cg, Vec3::new(0.0, 0.0, -1.861));
        assert_eq!(s.trailer_cg, Vec3::new(0.0, 0.0, 5.848));
        let i = box_inertia(6000.0, Vec3::new(2.306, 3.435, 8.771));
        assert!((s.cab_inertia - i).length() < 1e-2, "{:?}", s.cab_inertia);
        // By hand: the two boxes share 4000 kg by volume, each about its own centre plus m · d² from the CG.
        let (v1, v2) = (2.46 * 2.288 * 13.196f32, 2.46 * 1.263 * 4.091f32);
        let (m1, m2) = (4000.0 * v1 / (v1 + v2), 4000.0 * v2 / (v1 + v2));
        let d1 = Vec3::new(0.0, 2.692, 0.0);
        let d2 = Vec3::new(0.0, 0.916, 10.401 - 5.848);
        let pa = |m: f32, d: Vec3| m * Vec3::new(d.y * d.y + d.z * d.z, d.x * d.x + d.z * d.z, d.x * d.x + d.y * d.y);
        let want = box_inertia(m1, Vec3::new(2.46, 2.288, 13.196)) + pa(m1, d1) + box_inertia(m2, Vec3::new(2.46, 1.263, 4.091)) + pa(m2, d2);
        assert!((s.trailer_inertia - clamp_inertia(want)).length() < 1.0, "{:?} {:?}", s.trailer_inertia, want);
        assert!((s.pivot - Vec3::new(0.000626, 0.553408, 9.699428)).length() < 1e-4, "{:?}", s.pivot);
        let total: f32 = (0..10).map(|k| hitched_load(&p, &s, k < 2, 6 <= k)).sum();
        assert!((total - p.weight).abs() < 1.0, "{total} vs {}", p.weight);
        assert!((hitched_load(&p, &s, true, false) - 19600.0).abs() < 0.1);
        assert!((hitched_load(&p, &s, false, false) - 29400.0).abs() < 0.1);
        assert!((hitched_load(&p, &s, false, true) - 9800.0).abs() < 0.1);
        // Not a composite: no split.
        assert!(trailer_split(&p, &bound_box()).is_none());
    }

    fn bound_box() -> Bound {
        mc3_assets::bnd::parse("version: 1.10\ntype: box\nsize: 2 1 4\ncentroid: 0 0.5 0\nmaterials: 1\ntype: BASE\nmtl default {\n\telasticity: 0.1\n\tfriction: 0.5\n}\n").unwrap()
    }

    fn still(mass: f32, inertia: Vec3, com: Vec3) -> HitchBody {
        HitchBody { inv_mass: 1.0 / mass, inv_inertia: Vec3::ONE / inertia, rot: Mat3::IDENTITY, com, linvel: Vec3::ZERO, angvel: Vec3::ZERO, force: Vec3::ZERO, torque: Vec3::ZERO }
    }

    /// FUN_002642C8's gains and FUN_002646B8: at rest in line nothing acts; a pull on the trailer alone is met by an
    /// equal and opposite impulse on the cab at the point; an anchor gap past the slack pushes the trailer back.
    #[test]
    fn the_hitch_holds_the_trailer_at_the_cab() {
        let (p, bound) = rig();
        let s = trailer_split(&p, &bound).unwrap();
        let a = still(s.cab_mass, s.cab_inertia, s.cab_cg);
        let b = still(s.trailer_mass, s.trailer_inertia, s.trailer_cg);
        let mut h = Hitch::new(&a, &b, -s.cab_cg, -s.trailer_cg, s.pivot - s.trailer_cg);
        assert_eq!(h.point, Vec3::ZERO);
        // f = la · lb / (la / m_A + lb / m_B).
        let (la, lb) = (1.861f32, 5.848f32);
        let f = la * lb / (la / 6000.0 + lb / 4000.0);
        assert!((h.gains[0] - f * 12.732395).abs() < 1.0);
        let out = h.step(&a, &b);
        assert_eq!(out, HitchOut::default());
        // Gravity on both: the same acceleration, no impulse.
        let ga = HitchBody { force: Vec3::new(0.0, -9.8 * 6000.0, 0.0), ..a };
        let gb = HitchBody { force: Vec3::new(0.0, -9.8 * 4000.0, 0.0), ..b };
        let out = h.step(&ga, &gb);
        assert!(out.impulse[0].length() < 1e-2 && out.impulse[1].length() < 1e-2, "{out:?}");
        // The trailer pulled back: the cab is pulled after it, the trailer held.
        let pulled = HitchBody { force: Vec3::new(0.0, 0.0, 40000.0), ..b };
        let out = h.step(&a, &pulled);
        assert!(0.0 < out.impulse[0].z && out.impulse[1].z < 0.0, "{out:?}");
        assert!((out.impulse[0] + out.impulse[1]).length() < 1e-3);
        // The trailer 0.5 m behind: pushed 0.425 m forward (the slack is 0.075), the point midway.
        let behind = HitchBody { com: b.com + Vec3::new(0.0, 0.0, 0.5), ..b };
        let out = h.step(&a, &behind);
        let moved = out.push + out.turn.cross(Vec3::new(0.0, 0.0, 0.5) - behind.com);
        assert!((moved - Vec3::new(0.0, 0.0, -0.425)).length() < 1e-3, "{out:?}");
        assert!((h.point - Vec3::new(0.0, 0.0, 0.0375)).length() < 1e-4, "{:?}", h.point);
    }

    /// FUN_002655B8: a trailer folded past the bend limit, or twisted past the twist limit, is sprung back.
    #[test]
    fn the_hitch_limits_bend_and_twist() {
        let (p, bound) = rig();
        let s = trailer_split(&p, &bound).unwrap();
        let a = still(s.cab_mass, s.cab_inertia, s.cab_cg);
        let b = still(s.trailer_mass, s.trailer_inertia, s.trailer_cg);
        let h = Hitch::new(&a, &b, -s.cab_cg, -s.trailer_cg, s.pivot - s.trailer_cg);
        // Turned 0.3 rad about y: a bend torque about y on B back towards the cab, its negative on A.
        let turned = HitchBody { rot: Mat3::from_rotation_y(0.3), ..b };
        let (tau, [theta, ..], _) = h.limits(&a, &turned);
        assert!((theta - 0.3).abs() < 1e-4);
        assert!(tau.y < 0.0, "{tau:?}");
        // Rolled 0.2 rad about z: the twist spring along B's z row.
        let rolled = HitchBody { rot: Mat3::from_rotation_z(0.2), ..b };
        let (tau, [theta, _, phi, _], _) = h.limits(&a, &rolled);
        assert_eq!(theta, 0.0);
        // φ comes out −0.2 (atan2 of w · p with w = v × u); B takes +τ, back about −z.
        assert!((phi + 0.2).abs() < 1e-4 && tau.z < 0.0, "{tau:?} {phi}");
    }

    /// A strong blast beside a static 18-wheeler makes it physical; its cab takes 0.45 of the cab parts' force.
    #[test]
    fn a_blast_makes_an_18_wheeler_physical_and_pushes_its_cab_at_045_and_its_trailer_at_025() {
        let (p, bound) = rig();
        let s = trailer_split(&p, &bound).unwrap();
        let mut world = World::flat();
        let mut bodies = TrafficBodies::new(vec![Some((p, bound))], &[true]);
        let at = Vec3::new(0.0, 0.05, 0.0);
        let car = CarPose {
            slot: 0,
            stamp: 1,
            pool: 0,
            matrix: Mat4::from_translation(at),
            velocity: Vec3::ZERO,
            physical: false,
            steer: 0,
            speed: 0.0,
            roar: false,
            trailer: Some(Mat4::from_translation(at)),
        };
        bodies.pre_step(&mut world, std::slice::from_ref(&car));
        let mut blasts = crate::explosion::Explosions::default();
        let mut b = crate::explosion::Blast::new(1.0e7, -1.0, -1.0, -1.0, -1.0, Vec3::new(4.0, 1.0, 0.0), true);
        b.radius = 20.0;
        blasts.start_blast(b);
        assert_eq!(bodies.blast(&mut world, &blasts, 1.0 / 60.0, std::slice::from_ref(&car)), vec![0]);
        // Its pair goes to the contact callback once.
        let pairs = bodies.take_blast_pairs();
        assert!(pairs.len() == 1 && pairs[0].0 == 0 && 0.0 < pairs[0].1 && !pairs[0].2);
        assert!(bodies.take_blast_pairs().is_empty());
        let (cab, towed) = bodies.hitch(0).unwrap();
        let pull: Vec3 = blast_parts(&s.trailer).iter().flat_map(|(m, part)| part.forces(&b, Mat4::from_translation(at) * *m)).map(|(_, f)| -f * 0.25).sum();
        let f = world.physics.bodies[towed].user_force();
        assert!(1.0 < pull.length() && (f - pull).length() < pull.length() * 1e-4, "{f:?} {pull:?}");
        let expected: Vec3 = blast_parts(&s.cab).iter().flat_map(|(m, part)| part.forces(&b, Mat4::from_translation(at) * *m)).map(|(_, f)| -f * 0.45).sum();
        let f = world.physics.bodies[cab].user_force();
        assert!(1.0 < expected.length() && (f - expected).length() < expected.length() * 1e-4, "{f:?} {expected:?}");
        bodies.unblast(&mut world);
        assert!(world.physics.bodies[cab].user_force().length() < 1e-2 * expected.length());
    }

    /// Roar's push on a frozen car: too weak to move it, it is cleared; past the sleep test's limit it wakes the car.
    #[test]
    fn a_push_wakes_a_frozen_car() {
        let mut world = crate::vehicle::World::flat();
        let mut bodies = TrafficBodies::new(vec![Some((civic(), bound_box()))], &[false]);
        let car = CarPose {
            slot: 0,
            stamp: 1,
            pool: 0,
            matrix: Mat4::from_translation(Vec3::new(0.0, 0.05, 0.0)),
            velocity: Vec3::ZERO,
            physical: false,
            steer: 0x8000,
            speed: 0.0,
            roar: false,
            trailer: None,
        };
        bodies.pre_step(&mut world, std::slice::from_ref(&car));
        assert!(bodies.force(&mut world, &car));
        let physical = CarPose { physical: true, ..car };
        let h = bodies.handle(0).unwrap();
        let mut step = |bodies: &mut TrafficBodies| {
            bodies.pre_step(&mut world, std::slice::from_ref(&physical));
            world.physics.step();
            bodies.hold(&mut world);
            world.physics.bodies[h].linvel().x
        };
        for _ in 0..900 {
            if bodies.bodies[&0].held.is_some() {
                break;
            }
            step(&mut bodies);
        }
        assert!(bodies.bodies[&0].held.is_some(), "the car froze");
        bodies.push(0, Vec3::X * 100.0, Vec3::ZERO);
        assert_eq!(step(&mut bodies), 0.0);
        assert!(bodies.bodies[&0].held.is_some());
        bodies.push(0, Vec3::X * 1e5, Vec3::ZERO);
        assert!(0.5 < step(&mut bodies));
        assert!(bodies.bodies[&0].held.is_none());
    }

    /// The vehicles' records come from the props' level (cab, then trailer, list B in the step), the frees wait for
    /// the step's end, and the 16-vehicle pool runs out: a 17th car stays static, an 18-wheeler needs two.
    #[test]
    fn physical_cars_take_level_records_and_the_vehicle_pool_runs_out() {
        let (p, bound) = rig();
        let mut world = World::flat();
        let mut bodies = TrafficBodies::new(vec![Some((p.clone(), bound.clone())), Some((p, bound))], &[false, true]);
        let level = crate::props::new_level();
        bodies.set_level(level.clone());
        let car = |slot: usize, pool: usize| CarPose {
            slot,
            stamp: 1,
            pool,
            matrix: Mat4::from_translation(Vec3::new(slot as f32 * 10.0, 0.05, 0.0)),
            velocity: Vec3::ZERO,
            physical: false,
            steer: 0,
            speed: 0.0,
            roar: false,
            trailer: (pool == 1).then(|| Mat4::from_translation(Vec3::new(slot as f32 * 10.0, 0.05, 0.0))),
        };
        let cars: Vec<CarPose> = (0..15).map(|k| car(k, 0)).chain([car(15, 1), car(16, 0)]).collect();
        bodies.pre_step(&mut world, &cars);
        level.lock().unwrap().start_step();
        for c in &cars[..14] {
            assert!(bodies.force(&mut world, c));
        }
        assert_eq!(bodies.bodies[&0].records, [0]);
        // Two vehicles left: the 18-wheeler takes both (its cab's record, then its trailer's).
        assert!(bodies.force(&mut world, &cars[15]));
        assert_eq!(bodies.bodies[&15].records, [14, 15]);
        // None left: the next car stays static and takes no record.
        assert!(!bodies.force(&mut world, &cars[16]));
        assert!(bodies.bodies[&16].records.is_empty());
        // Back on the graph (the traffic's tick): freed at the step's end, the trailer's last, so on top.
        bodies.release(&mut world, 15);
        assert!(level.lock().unwrap().deactivate(0) == false, "a vehicle's record is never deferred in the step");
        level.lock().unwrap().step_end(|_, _| {});
        assert_eq!(level.lock().unwrap().enter(false), 15);
        // A plain car fits again, an 18-wheeler in the freed pair.
        assert!(bodies.force(&mut world, &cars[16]));
        assert_eq!(bodies.bodies[&16].records, [14]);
    }

    /// A forced 18-wheeler on flat ground: two bodies, the hitch keeps the anchors within the slack and both sit on
    /// their wheels; the release puts the trailer back on the car's body.
    #[test]
    fn a_physical_18_wheeler_stays_hitched() {
        let (mut p, bound) = rig();
        p.type_flags = 0x1280;
        let mut world = World::flat();
        let mut bodies = TrafficBodies::new(vec![Some((p, bound))], &[true]);
        let car = CarPose {
            slot: 0,
            stamp: 1,
            pool: 0,
            matrix: Mat4::from_translation(Vec3::new(0.0, 0.05, 0.0)),
            velocity: Vec3::new(0.0, 0.0, -8.0),
            physical: false,
            steer: 0,
            speed: 8.0,
            roar: false,
            trailer: Some(Mat4::from_translation(Vec3::new(0.0, 0.05, 0.0))),
        };
        bodies.pre_step(&mut world, std::slice::from_ref(&car));
        assert_eq!(bodies.handles().len(), 1);
        assert_eq!(bodies.handles_typed(0x1000), bodies.handles());
        assert!(bodies.force(&mut world, &car));
        let (cab, trailer) = bodies.hitch(0).unwrap();
        // Physical, both halves take archetypes of the default type (1): a 0x1000 probe passes them.
        assert!(bodies.handles_typed(0x1000).is_empty());
        assert_eq!(bodies.handles_typed(1), vec![cab, trailer]);
        assert_eq!(bodies.slot_of(trailer), Some((0, true)));
        let physical = CarPose { physical: true, ..car };
        for _ in 0..120 {
            bodies.pre_step(&mut world, std::slice::from_ref(&physical));
            let hooks = crate::props::ContactHooks { traffic: bodies.handles(), hitches: bodies.hitches(), ..Default::default() };
            world.physics.step_with_events(&hooks, &());
            bodies.hold(&mut world);
        }
        let (c, t) = (&world.physics.bodies[cab], &world.physics.bodies[trailer]);
        let gap = c.translation() - t.translation();
        assert!(gap.length() < 0.2, "anchors {gap:?}");
        assert!((-0.3..0.3).contains(&c.translation().y) && (-0.3..0.3).contains(&t.translation().y), "{:?} {:?}", c.translation(), t.translation());
        assert!(0.95 < (*t.rotation() * Vec3::Y).y);
        let r = bodies.reports(&world);
        assert!(r[0].trailer.is_some());
        bodies.release(&mut world, 0);
        assert!(bodies.hitch(0).is_none());
        assert_eq!(bodies.handles_typed(0x1000), vec![cab]);
        assert_eq!(world.physics.bodies[cab].colliders().len(), 3);
        assert!(world.physics.bodies.get(trailer).is_none());
    }

    fn level() -> Frame {
        Frame { right: Vec3::X, up: Vec3::Y, back: Vec3::Z, origin: Vec3::ZERO }
    }

    fn input<'a>(p: &'a PoolPhysics, k: usize, hit_y: Option<f32>) -> WheelInput<'a> {
        let frame = level();
        let point = wheel_point(&frame, p.wheels[k]);
        WheelInput {
            phys: p,
            frame,
            com: Vec3::new(0.0, p.cg_height, 0.0),
            linvel: Vec3::ZERO,
            angvel: Vec3::ZERO,
            point,
            hit: hit_y.map(|y| Hit { point: Vec3::new(point.x, y, point.z), normal: Vec3::Y }),
            front: k < 2,
            steer: 0,
            speed: 0.0,
            dt: 1.0 / 60.0,
            hitched: None,
        }
    }

    /// At rest on flat ground with the wheels' base points on it, each wheel carries W / n: the four hold the body's
    /// weight (mass · gravity · 9.8) with no net torque about the origin's vertical.
    #[test]
    fn the_wheels_carry_the_static_weight() {
        let p = civic();
        let mut acc = Accum::default();
        for k in 0..4 {
            let mut w = Wheel::default();
            wheel(&mut w, &input(&p, k, Some(0.0)), &mut acc);
            assert_eq!(w, Wheel::default());
        }
        assert!((acc.force.y - p.mass * p.gravity * 9.8).abs() < 1.0, "{:?}", acc.force);
        assert!(acc.force.x.abs() < 1e-3 && acc.force.z.abs() < 1e-3);
        assert!(acc.torque.y.abs() < 1e-2, "{:?}", acc.torque);
    }

    /// Compressed by h, a wheel adds k · h; past the travel it also pushes the body out; the compression is held at
    /// ±travel.
    #[test]
    fn compression_springs_and_pushes() {
        let p = civic();
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        wheel(&mut w, &input(&p, 0, Some(0.05)), &mut acc);
        assert!((acc.force.y - (p.spring * 0.05 + p.weight / 4.0)).abs() < 1e-2);
        assert_eq!(acc.push, Vec3::ZERO);
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        wheel(&mut w, &input(&p, 0, Some(0.3)), &mut acc);
        assert!((acc.push.y - 0.2).abs() < 1e-5);
        assert_eq!(w.compression, p.travel);
        // A second push of the same depth is already covered.
        acc.push(Vec3::new(0.0, 0.2, 0.0));
        assert!((acc.push.y - 0.2).abs() < 1e-5);
    }

    /// A sideways slide stretches the tyre, which pulls against it; past `TireStretch` it holds at grip · stretch and
    /// skids. Without a hit the compression relaxes at up.y per second.
    #[test]
    fn the_tyre_resists_sliding() {
        let p = civic();
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        let mut i = input(&p, 2, Some(0.0));
        i.linvel = Vec3::new(3.0, 0.0, 0.0);
        wheel(&mut w, &i, &mut acc);
        assert!((w.stretch - 3.0 / 60.0).abs() < 1e-5 && !w.skid);
        // On the first step the damper term (−(s − s0) / dt · c_t) outweighs the spring; held at the same stretch the
        // spring pulls against the slide.
        let mut acc = Accum::default();
        wheel(&mut w, &i, &mut acc);
        assert!(acc.force.x < 0.0, "{:?}", acc.force);
        let mut w = Wheel::default();
        i.linvel = Vec3::new(30.0, 0.0, 0.0);
        wheel(&mut w, &i, &mut acc);
        assert!(w.skid && (w.stretch - p.grip * p.stretch).abs() < 1e-6);
        // A rear wheel rolling at the car's speed has no slip.
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        i.linvel = Vec3::new(0.0, 0.0, -10.0);
        i.speed = 10.0;
        wheel(&mut w, &i, &mut acc);
        assert_eq!(w.stretch, 0.0);
        let mut w = Wheel { compression: 0.05, ..Wheel::default() };
        wheel(&mut w, &input(&p, 0, None), &mut Accum::default());
        assert!((w.compression - (0.05 - 1.0 / 60.0)).abs() < 1e-6);
    }

    /// 0x227580..0x2276B4: only skidding wheels among the first four smoke, at the full wheel position, with 0.3 ×
    /// the point velocity.
    #[test]
    fn skidding_wheels_smoke_at_their_positions() {
        let p = civic();
        let mut wheels = vec![Wheel::default(); 4];
        wheels[1].skid = true;
        wheels[3].skid = true;
        let frame = Frame { origin: Vec3::new(10.0, 0.0, 0.0), ..level() };
        let pts = tyre_smoke(&frame, Vec3::new(10.0, 0.787, 0.0), Vec3::new(0.0, 0.0, -10.0), Vec3::new(0.0, 1.0, 0.0), &wheels, &p.wheels);
        assert_eq!(pts.len(), 2);
        assert!((pts[0].0 - Vec3::new(10.726, 0.307, -1.362)).length() < 1e-5);
        // ω × r = (0, 1, 0) × (0.726, −0.48, −1.362) = (−1.362, 0, −0.726).
        assert!((pts[0].1 - Vec3::new(-1.362, 0.0, -10.726) * 0.3).length() < 1e-4, "{:?}", pts[0].1);
    }

    #[test]
    fn geometry_is_its_hull_only_when_convex() {
        let poly = |v: &'static [u32]| v;
        let v = vec![Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 2.0), Vec3::new(0.0, 0.0, 2.0), Vec3::new(1.0, 1.0, 1.0), Vec3::new(1.0, -1.0, 1.0)];
        // A pyramid: the floor quad and four sides, closed, every vertex behind every plane.
        let pyramid = [poly(&[0, 1, 2, 3]), poly(&[0, 4, 1]), poly(&[1, 4, 2]), poly(&[2, 4, 3]), poly(&[3, 4, 0])];
        let c = geometry(&v[..5], &pyramid).unwrap().build();
        assert!(c.shape().as_convex_polyhedron().is_some());
        // The floor with a spike above and one below: vertices on both sides of the floor's plane.
        let spikes = [poly(&[0, 1, 2, 3]), poly(&[0, 4, 1]), poly(&[0, 1, 5])];
        let c = geometry(&v, &spikes).unwrap().build();
        assert_eq!(c.shape().as_compound().unwrap().shapes().len(), 4);
        // A single flat quad: its two triangles, not a zero-thickness hull.
        let c = geometry(&v[..4], &[poly(&[0, 1, 2, 3])]).unwrap().build();
        assert_eq!(c.shape().as_compound().unwrap().shapes().len(), 2);
        // The pyramid without its floor: an open shell, its four triangles.
        let c = geometry(&v[..5], &pyramid[1..]).unwrap().build();
        assert_eq!(c.shape().as_compound().unwrap().shapes().len(), 4);
    }

    #[test]
    fn a_box_bound_is_a_cuboid_about_its_centroid() {
        let b = mc3_assets::bnd::parse("version: 1.10\ntype: box\nsize: 2 1 4\ncentroid: 0 0.5 0.1\nmaterials: 1\ntype: BASE\nmtl default {\n\telasticity: 0.1\n\tfriction: 0.5\n}\n").unwrap();
        let c = colliders(&b);
        assert_eq!(c.len(), 1);
        let col = c[0].build();
        assert_eq!(col.position().translation, Vec3::new(0.0, 0.5, 0.1));
        let aabb = col.compute_aabb();
        assert!((aabb.maxs - Vec3::new(1.0, 1.0, 2.1)).length() < 1e-5, "{aabb:?}");
    }

    #[test]
    fn two_cars_bounds_touch_only_when_they_overlap() {
        let b = mc3_assets::bnd::parse("version: 1.10\ntype: box\nsize: 2 1 4\ncentroid: 0 0.5 0\nmaterials: 1\ntype: BASE\nmtl default {\n\telasticity: 0.1\n\tfriction: 0.5\n}\n").unwrap();
        let at = |z: f32| (Quat::IDENTITY, Vec3::new(0.0, 0.0, z));
        // Nose to tail: 4 m long boxes 3.9 m apart overlap, 4.1 m apart do not.
        assert!(bounds_touch(&b, at(0.0), &b, at(3.9)));
        assert!(!bounds_touch(&b, at(0.0), &b, at(4.1)));
        // Turned a quarter round, the second is 2 m long along z: 2.9 m apart overlap.
        let turned = (Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), Vec3::new(0.0, 0.0, 2.9));
        assert!(bounds_touch(&b, at(0.0), &b, turned));
    }
}

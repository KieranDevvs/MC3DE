//! The opponents' obstacle avoidance (opponent-ai.md "Obstacle avoidance"): the collection FUN_00406028, the sweep
//! test FUN_004FE270, the box corners FUN_004FE670, the segment test FUN_004076D8 and the goal choice FUN_00404FE8
//! with its scoring FUN_00405888.
//!
//! A towing traffic car (an 18-wheeler, +0xF8) crossing the sweep is split into a cab and a trailer box by
//! FUN_00407258 (`truck_split`).

use glam::Vec3;

/// A grid object as the AI sees it (traffic.md "Other grid objects"): vt+0x0C's position and z row, vt+0x10's
/// velocity, vt+0x14's (radius, half width, half length) and vt+0x20's type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub pos: Vec3,
    pub z_row: Vec3,
    pub vel: Vec3,
    pub half_width: f32,
    pub half_length: f32,
    pub radius: f32,
    pub kind: u8,
    /// A towing traffic car's trailer box centre (FUN_00407258): the trailer matrix (+0xF8 → +0x160) × the midpoint of
    /// the model's wheels 8 and 9 (pool +0x3CC / +0x3D8, `whl_l4` / `whl_r4`) with z + 0.1.
    pub trailer: Option<Vec3>,
}

/// FUN_00407258(racer, obj, s): a traffic car (type 2) with a trailer whose z row is within 0.4 of square to the
/// sweep (|z.x · s.x + z.z · s.z| ≤ 0.4) becomes two grid records (the racer's +0x3B0 / +0x410, vtable 0x630EA0: matrix
/// +0x10, velocity +0x48, half width / length +0x40 / +0x44, radius √(w² + l²) (FUN_005C7CA8), type 7): the cab at the
/// car's matrix moved −2.3 along its z row, half length 3.95; the trailer at the trailer box centre with the car's
/// rows, half length 2.6; both with the car's velocity and half width.
pub fn truck_split(ob: &Obstacle, s: Vec3) -> Option<[Obstacle; 2]> {
    let centre = ob.trailer.filter(|_| ob.kind == 2)?;
    if 0.4 < (ob.z_row.x * s.x + ob.z_row.z * s.z).abs() {
        return None;
    }
    let part = |pos: Vec3, half_length: f32| Obstacle { pos, half_length, radius: (ob.half_width * ob.half_width + half_length * half_length).sqrt(), kind: 7, trailer: None, ..*ob };
    Some([part(ob.pos - ob.z_row * 2.3, 3.95), part(centre, 2.6)])
}

/// The racer's view for one avoidance pass.
pub struct Racer<'a> {
    /// The car matrix's position and z row (the car's rear direction).
    pub pos: Vec3,
    pub z_row: Vec3,
    /// +0xDC (velocity) and +0xEC (the smoothed heading).
    pub vel: Vec3,
    pub heading: Vec3,
    /// +0x90 / +0x94: half the bound's width and length.
    pub half_width: f32,
    pub half_length: f32,
    /// The path's goal (path +0xA8).
    pub goal: Vec3,
    /// +0x104 / +0x194: the last curve's 12 points and unit directions (FUN_00418870).
    pub pts: &'a [Vec3; 12],
    pub dirs: &'a [Vec3; 12],
    /// The navigator's flag (spline +0xF8): the curve-offset test replaces the sweep hit for obstacles.
    pub nav_flag: bool,
    /// The navigator's corridor and current cell, for the wall distance (corridor vt+0x18).
    pub corridor: Option<(&'a [crate::corridor::Cell], usize)>,
}

/// Racer +0xEC (FUN_00403450): the car's −z row with y = 0 (not normalised), turned about y by −steer · π/4
/// (FUN_00244F20: x' = z sin a + x cos a, z' = z cos a − x sin a, steer = car +0x6C), then moved 1 % toward the
/// velocity +0xDC, y = 0.
pub fn racer_heading(z_row: Vec3, steer: f32, vel: Vec3) -> Vec3 {
    let (x, z) = (-z_row.x, -z_row.z);
    let a = -steer * std::f32::consts::PI * 0.25;
    let (sn, cs) = a.sin_cos();
    let h = Vec3::new(z * sn + x * cs, 0.0, z * cs - x * sn);
    let h = h + (vel - h) * 0.01;
    Vec3::new(h.x, 0.0, h.z)
}

/// FUN_004FE270(L, w, obj, P, s, v): (hit, the time t when it was written).
pub fn sweep(l: f32, w: f32, ob: &Obstacle, p: Vec3, s: Vec3, v: Vec3) -> (bool, Option<f32>) {
    let c = s.dot(ob.z_row).abs().clamp(0.0, 1.0);
    let k = if 0.0 < 1.0 - c * c { (1.0 - c * c).sqrt() } else { 0.0 };
    let (hw, hl) = (ob.half_width, ob.half_length);
    let e = c * hl + k * hw;
    let d = ob.pos - p;
    let dist = d.length();
    if dist <= 0.0 {
        return (false, None);
    }
    let u = (v.dot(d) - ob.vel.dot(d)) / dist;
    if u <= 0.0 {
        return (false, None);
    }
    let t = ((dist - 2.5) / u).clamp(0.0, 1.0);
    let (dx, dy, dz) = (d.x + t * ob.vel.x, d.y + t * ob.vel.y, d.z + t * ob.vel.z);
    if 5.0 < dy.abs() || dx * s.x + dz * s.z < 1.0 - e {
        return (false, Some(t));
    }
    let reach = e + l;
    if reach * reach < dx * dx + dz * dz {
        return (false, Some(t));
    }
    ((dz * s.x - dx * s.z).abs() <= w + c * hw + k * hl, Some(t))
}

/// FUN_004FE670(t, w, obj, s): the box corners at time t grown by w: (−n side near, far, +n side near, far).
pub fn corners(t: f32, w: f32, ob: &Obstacle, s: Vec3) -> [Vec3; 4] {
    let c = s.dot(ob.z_row).abs().clamp(0.0, 1.0);
    let k = if 0.0 < 1.0 - c * c { (1.0 - c * c).sqrt() } else { 0.0 };
    let along = c * ob.half_length + k * ob.half_width;
    let side = w + c * ob.half_width + k * ob.half_length;
    let a = s * along;
    let b = Vec3::new(-s.z, 0.0, s.x) * side;
    let base = ob.pos + ob.vel * t;
    [base - a - b, base + a - b, base - a + b, base + a + b]
}

/// FUN_00404B48: the nearest curve point (3-D).
pub fn nearest(pts: &[Vec3; 12], p: Vec3) -> usize {
    let mut best = (f32::MAX, 0);
    for (i, q) in pts.iter().enumerate() {
        let d = (p - *q).length_squared();
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1
}

/// FUN_00404E78: the signed distance of `p` from the curve: the x / z distance to points 0..9, the distance to the
/// lines through points 10 / 11 along their directions (FUN_0023A590); positive when `p` is on the side where
/// (p − point) × dir (x / z) ≤ 0.
pub fn curve_offset(pts: &[Vec3; 12], dirs: &[Vec3; 12], p: Vec3) -> f32 {
    let (mut best, mut left) = (f32::MAX, false);
    for i in 0..11 {
        let (q, d) = (pts[i], dirs[i]);
        let dist2 = if i < 10 {
            (p.x - q.x).powi(2) + (p.z - q.z).powi(2)
        } else {
            let l2 = d.length_squared();
            let t = if l2 == 0.0 { 0.0 } else { -(q - p).dot(d) / l2 };
            (q + d * t - p).length_squared()
        };
        if dist2 < best {
            left = p.x * d.z - p.z * d.x <= q.x * d.z - q.z * d.x;
            best = dist2;
        }
    }
    let r = if 0.0 < best { best.sqrt() } else { 0.0 };
    if left { r } else { -r }
}

/// FUN_004076D8(w, A, B, skip): the first obstacle (but `skip`) that the segment A → B sweeps into, with the racer's
/// velocity.
pub fn blocker(w: f32, obstacles: &[(Obstacle, f32)], a: Vec3, b: Vec3, vel: Vec3, skip: Option<usize>) -> Option<usize> {
    let d = b - a;
    let l = d.length();
    if l < 1e-6 {
        return None;
    }
    let s = d / l;
    obstacles.iter().enumerate().find(|(j, (ob, _))| Some(*j) != skip && sweep(l, w, ob, a, s, vel).0).map(|(j, _)| j)
}

/// FUN_00406028 after the grid query: the obstacles (with their times) from the candidates `nearby` (the 3 × 3 grid
/// cells' objects other than the racer itself). `times` is the racer's slot array +0x288 (one per sorted candidate,
/// written by FUN_004FE270 only when its sweep reaches the time, so a slot keeps its last value across frames; the
/// racer constructor FUN_00402420 leaves it as the heap had it, 0 here).
pub fn collect(r: &Racer, nearby: &[Obstacle], times: &mut [f32; 24]) -> Vec<(Obstacle, f32)> {
    let speed = r.vel.length();
    let sweep_v = r.dirs[0] * ((speed + 1.0) * 2.0);
    let len = sweep_v.length();
    if len < 1.0 {
        return Vec::new();
    }
    let l = len.clamp(20.0, 80.0);
    let s = sweep_v / len;
    let front = r.pos - r.z_row * r.half_length;
    let mut cands: Vec<Obstacle> = nearby.iter().filter(|ob| ob.kind != 4 && sweep(l, 10.0, ob, front, s, r.vel).0).take(24).copied().collect();
    merge(&mut cands, r.z_row);
    // FUN_00430DA0 with FUN_00405F20: nearest the car first; at most 10.
    if 2 <= cands.len() {
        cands.sort_by(|a, b| (a.pos - r.pos).length_squared().total_cmp(&(b.pos - r.pos).length_squared()));
        cands.truncate(10);
    }
    let mut out = Vec::new();
    let mut split = false;
    for (i, ob) in cands.into_iter().enumerate() {
        if 8 < out.len() {
            break;
        }
        if (r.goal - ob.pos).length_squared() < 16.0 {
            continue;
        }
        let rel = r.vel - ob.vel;
        if rel.dot(r.vel) < -0.1 || 2.0 * rel.length() < (front - ob.pos).length() {
            continue;
        }
        let (hit, t) = sweep(l, r.half_width + 0.4, &ob, front, s, r.vel);
        if let Some(t) = t {
            times[i] = t;
        }
        let t = times[i];
        let keep = if r.nav_flag {
            curve_offset(r.pts, r.dirs, ob.pos + ob.vel * t).abs() <= ob.radius + 1.0
        } else {
            hit
        };
        if keep {
            // FUN_00407258, once a pass (racer +0x3AC, cleared at the loop's start): both records with this slot's time.
            match truck_split(&ob, s).filter(|_| !split) {
                Some(parts) => {
                    split = true;
                    out.extend(parts.map(|p| (p, t)));
                }
                None => out.push((ob, t)),
            }
        }
    }
    out
}

/// FUN_00406760(1, a, b): the centres (x / z) closer than 2 · a's vt+0x18 radius + 2 (the game reads a's radius
/// twice) and the boxes grown by 1 overlapping (FUN_0023D898).
fn touches(a: &Obstacle, b: &Obstacle) -> bool {
    let reach = 2.0 * a.radius + 2.0;
    (a.pos.x - b.pos.x).powi(2) + (a.pos.z - b.pos.z).powi(2) < reach * reach
        && crate::traffic::boxes_overlap(a.pos, a.z_row, a.half_length + 1.0, a.half_width + 1.0, b.pos, b.z_row, b.half_length + 1.0, b.half_width + 1.0)
}

/// FUN_00406968(t, box, obj, init, f): grow the box (type 7, vtable 0x630EA0: half width +0x40, half length +0x44,
/// radius √(hw² + hl²), velocity 0) in the frame (f, s = (−f.z, f.x)) to hold `obj` at time t; `init` resets it to
/// `obj`'s position with zero size. The new centre has y = 0 (FUN_00244770 of the x / z centre).
fn grow(bx: &mut Obstacle, ob: &Obstacle, t: f32, init: bool, f: (f32, f32)) {
    let p = (ob.pos.x + t * ob.vel.x, ob.pos.z + t * ob.vel.z);
    if init {
        *bx = Obstacle { pos: ob.pos, z_row: Vec3::new(f.0, 0.0, f.1), vel: Vec3::ZERO, half_width: 0.0, half_length: 0.0, radius: 0.0, kind: 7, trailer: None };
    }
    let s = (-f.1, f.0);
    let dot = |a: (f32, f32), b: (f32, f32)| a.0 * b.0 + a.1 * b.1;
    let zc = (ob.z_row.x, ob.z_row.z);
    // The x row in the plane (|·| only): perpendicular to the z row.
    let xc = (ob.z_row.z, -ob.z_row.x);
    let (hw, hl) = (ob.half_width, ob.half_length);
    let (zs, zf) = (dot(zc, s).abs(), dot(zc, f).abs());
    let (xs, xf) = (dot(xc, s).abs() * hw, dot(xc, f).abs() * hw);
    let c = (bx.pos.x, bx.pos.z);
    let d = (p.0 - c.0, p.1 - c.1);
    let (af, as_) = (dot(d, f), dot(d, s));
    let max_f = bx.half_length.max(af + zf * hl + xf);
    let min_f = (-bx.half_length).min(af - zf * hl - xf);
    let max_s = bx.half_width.max(as_ + zs * hl + xs);
    let min_s = (-bx.half_width).min(as_ - zs * hl - xs);
    let (mf, ms) = ((min_f + max_f) * 0.5, (min_s + max_s) * 0.5);
    bx.pos = Vec3::new(c.0 + f.0 * mf + s.0 * ms, 0.0, c.1 + f.1 * mf + s.1 * ms);
    bx.half_width = (max_s - min_s) * 0.5;
    bx.half_length = (max_f - min_f) * 0.5;
    bx.radius = (bx.half_width * bx.half_width + bx.half_length * bx.half_length).sqrt();
}

/// FUN_00406E78: label touching candidates in groups; each group becomes the one box 0x6D5290 (so with several
/// groups every group's slot holds the last group's box), its other members are removed (the last moved into each
/// hole). The candidates' times (+0x288) are not written this frame: 0 here.
fn merge(cands: &mut Vec<Obstacle>, z_row: Vec3) {
    let n = cands.len();
    let mut labels = vec![-1i32; n];
    let mut next = 0;
    for i in 0..n {
        for j in i + 1..n {
            if touches(&cands[i], &cands[j]) {
                match (labels[i], labels[j]) {
                    (-1, -1) => {
                        labels[i] = next;
                        labels[j] = next;
                        next += 1;
                    }
                    (-1, lj) => labels[i] = lj,
                    (li, -1) => labels[j] = li,
                    (li, lj) => labels.iter_mut().filter(|l| **l == lj).for_each(|l| *l = li),
                }
            }
        }
    }
    if next == 0 {
        return;
    }
    let (fx, fz) = (-z_row.x, -z_row.z);
    let l2 = fx * fx + fz * fz;
    let f = if l2 < 1e-12 { (1.0, 0.0) } else { (fx / l2.sqrt(), fz / l2.sqrt()) };
    let mut bx = cands[0];
    let mut slots: Vec<Option<bool>> = vec![Some(false); n];
    for i in 0..n {
        let lab = labels[i];
        if lab == -1 {
            continue;
        }
        grow(&mut bx, &cands[i], 0.0, true, f);
        slots[i] = Some(true);
        labels[i] = -1;
        for j in i + 1..n {
            if labels[j] == lab {
                grow(&mut bx, &cands[j], 0.0, false, f);
                slots[j] = None;
                labels[j] = -1;
            }
        }
    }
    let mut kept: Vec<Option<Obstacle>> = cands.iter().zip(&slots).map(|(c, s)| match s {
        Some(false) => Some(*c),
        Some(true) => Some(bx),
        None => None,
    }).collect();
    let mut k = 0;
    while k < kept.len() {
        if kept[k].is_none() {
            kept.swap_remove(k);
        } else {
            k += 1;
        }
    }
    *cands = kept.into_iter().flatten().collect();
}

/// FUN_00404BD8 (`right` false) / FUN_00404D28: a side's near point is unusable (replaced by its far point).
fn bad_near(car: Vec3, near: Vec3, far: Vec3, right: bool) -> bool {
    if (car - near).length_squared() < 1.0 {
        return true;
    }
    let u = (far - car).normalize_or_zero();
    let a = near - car;
    let cross = u.z * a.x - u.x * a.z;
    let side_bad = if right { -0.1 < cross } else { cross < 0.1 };
    side_bad || u.dot(a) < 0.0
}

struct Scorer<'a> {
    r: &'a Racer<'a>,
    obs: &'a [(Obstacle, f32)],
    /// The corner tables 0x6D50A8 / 0x6D5120 / 0x6D5198 / 0x6D5210 per obstacle.
    sides: Vec<[Vec3; 4]>,
    /// 0x6D5488: the clear-segment cache per (from obstacle, to obstacle).
    cache: [[u8; 10]; 10],
    depth: i32,
    best: f32,
    first: Vec3,
    chosen: Option<Vec3>,
}

impl Scorer<'_> {
    /// FUN_00405888(cost, from, dir, i, p, q, left).
    #[allow(clippy::too_many_arguments)]
    fn score(&mut self, mut cost: f32, from: Vec3, dir: Vec3, i: usize, p: Vec3, q: Vec3, left: bool) {
        let rel = p - from;
        if dir.x * rel.x + dir.z * rel.z < 0.0 {
            return;
        }
        let d = if rel.length_squared() < 0.001 { dir } else { rel.normalize() };
        cost += (dir.z * d.x - dir.x * d.z).abs();
        if self.best != f32::MAX && self.best < cost {
            return;
        }
        let w = self.r.half_width;
        let blocked = blocker(w, self.obs, q, self.r.goal, self.r.vel, None).is_some();
        if blocked && self.depth <= 3 && i + 1 < self.obs.len() {
            self.depth += 1;
            for j in i + 1..self.obs.len() {
                if d.dot(self.obs[j].0.pos - from) <= 0.0 {
                    continue;
                }
                let [a, b, c, e] = self.sides[j];
                let (done, ok_a, ok_c) = if left { (1, 2, 4) } else { (0x10, 0x20, 0x40) };
                if self.cache[i][j] & done == 0 {
                    let wn = w + 0.4;
                    if blocker(wn, self.obs, q, a, self.r.vel, None).is_none() {
                        self.cache[i][j] |= ok_a;
                    }
                    if blocker(wn, self.obs, q, c, self.r.vel, None).is_none() {
                        self.cache[i][j] |= ok_c;
                    }
                    self.cache[i][j] |= done;
                }
                if self.cache[i][j] & ok_a != 0 {
                    self.score(cost, q, d, j, a, b, true);
                }
                if self.cache[i][j] & ok_c != 0 {
                    self.score(cost, q, d, j, c, e, false);
                }
            }
            self.depth -= 1;
            return;
        }
        let g = self.r.goal - q;
        if 0.001 <= g.length_squared() {
            let g = g.normalize();
            cost += (d.z * g.x - d.x * g.z).abs() + if blocked { 1.0 } else { 0.0 };
        }
        if cost < self.best {
            self.best = cost;
            self.chosen = Some(self.first);
        }
    }
}

/// FUN_00404FE8: a goal round the obstacles: the chosen point and its direction (the curve direction at its
/// nearest curve point), or None to keep the goal.
pub fn choose(r: &Racer, obs: &[(Obstacle, f32)]) -> Option<(Vec3, Vec3)> {
    if obs.is_empty() {
        return None;
    }
    let car = r.pos;
    let w = r.half_width + 0.3;
    let sides: Vec<[Vec3; 4]> = obs
        .iter()
        .map(|(ob, t)| {
            let [mut a, mut b, mut c, mut d] = corners(*t, w, ob, r.dirs[nearest(r.pts, ob.pos)]);
            if bad_near(car, a, b, false) {
                if (car - b).length_squared() < 3.0 {
                    b = car + r.heading * 3.0;
                }
                a = b;
            }
            if bad_near(car, c, d, true) {
                if (car - d).length_squared() < 3.0 {
                    d = car + r.heading * 3.0;
                }
                c = d;
            }
            [a, b, c, d]
        })
        .collect();
    let mut sc = Scorer { r, obs, sides, cache: [[0; 10]; 10], depth: 0, best: f32::MAX, first: Vec3::ZERO, chosen: None };
    let wn = r.half_width + 0.4;
    let d0 = r.dirs[0];
    for i in 0..obs.len() {
        for side in 0..2 {
            let [a, b, c, d] = sc.sides[i];
            let (mut p, mut q) = if side == 0 { (a, b) } else { (c, d) };
            // The penalties: the corridor's wall distance (vt+0x18, FUN_005AB230) below 2 (DAT_00618B8C) · 0.5
            // (DAT_00618B88), and the curve offset beyond 1 (DAT_00618B94) · 0.5 (DAT_00618B90).
            let mut pen = 0.0;
            if let (true, Some((cells, cur))) = (r.nav_flag, r.corridor) {
                let wall = crate::spline::corridor_wall_distance(cells, cur, (p.x, p.z));
                if wall < 2.0 {
                    pen += (2.0 - wall) * 0.5;
                }
            }
            if r.nav_flag {
                let off = curve_offset(r.pts, r.dirs, p).abs();
                if 1.0 < off {
                    pen += (off - 1.0) * 0.5;
                }
            }
            let rel = p - car;
            if !(0.0 < d0.x * rel.x + d0.z * rel.z && 9.0 < (car - q).length_squared()) {
                continue;
            }
            let ni = nearest(r.pts, p);
            let e = p - r.pts[ni];
            let mut cross = r.dirs[ni].z * e.x - r.dirs[ni].x * e.z;
            if 0 < side {
                cross = -cross;
            }
            let mut replaced = false;
            if cross < 0.0 && blocker(wn, obs, car, r.pts[ni], r.vel, Some(i)).is_none() {
                replaced = true;
                p = r.pts[ni];
                q = p;
            }
            if replaced || blocker(wn, obs, car, p, r.vel, Some(i)).is_none() {
                sc.first = p;
                sc.score(pen, car, r.heading, i, p, q, side == 0);
            }
        }
    }
    sc.chosen.map(|g| (g, r.dirs[nearest(r.pts, g)]))
}

/// FUN_004FEB48 (from 0x1BDB48): the grid box is the union of the city root's +0x250 / +0x25C box and its bounds
/// +0x238 / +0x244 (which hold it: Atlanta (−1210, −870.5)..(610, 946.1) inside (−1320, −1360)..(1200, 1080)), grown by
/// 20 m along its x / z diagonal; the minimum corner (x, z) from the bounds [min x, y, z, max x, y, z].
pub fn grid_origin(b: [f32; 6]) -> (f32, f32) {
    let (dx, dz) = (b[3] - b[0], b[5] - b[2]);
    let l = (dx * dx + dz * dz).sqrt();
    let k = if 0.0 < l { 20.0 / l } else { 0.0 };
    (b[0] - dx * k, b[2] - dz * k)
}

/// FUN_004FF5B0 on the 20 m grid (FUN_004FEE50) with origin `origin` (x / z): is `other` in the 3 × 3 cells the
/// racer at `at` looks at with heading `h` (the window shifted one cell toward a heading component beyond ±0.5)?
pub fn in_window(origin: (f32, f32), at: Vec3, h: Vec3, other: Vec3) -> bool {
    let cell = |p: Vec3| (((p.x - origin.0) / 20.0) as i32, ((p.z - origin.1) / 20.0) as i32);
    let (cx, cz) = cell(at);
    let start = |c: i32, d: f32| if d < -0.5 { c - 2 } else if 0.5 < d { c } else { c - 1 };
    let (x0, z0) = (start(cx, h.x), start(cz, h.z));
    let (ox, oz) = cell(other);
    (x0..=x0 + 2).contains(&ox) && (z0..=z0 + 2).contains(&oz)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(pos: Vec3, vel: Vec3) -> Obstacle {
        Obstacle { pos, z_row: Vec3::Z, vel, half_width: 0.9, half_length: 2.1, radius: 2.3, kind: 0, trailer: None }
    }

    #[test]
    fn a_truck_across_the_sweep_splits_into_cab_and_trailer() {
        let truck = Obstacle { kind: 2, half_width: 1.2, trailer: Some(Vec3::new(0.0, 0.5, 10.4)), z_row: Vec3::Z, ..car(Vec3::new(0.0, 0.0, 0.0), Vec3::ZERO) };
        // Sweep along x: square to the truck's z row.
        let [cab, trailer] = truck_split(&truck, Vec3::X).unwrap();
        assert_eq!((cab.pos, cab.half_length, cab.kind), (Vec3::new(0.0, 0.0, -2.3), 3.95, 7));
        assert_eq!((trailer.pos, trailer.half_length, trailer.z_row), (Vec3::new(0.0, 0.5, 10.4), 2.6, Vec3::Z));
        assert!((trailer.radius - (1.2f32 * 1.2 + 2.6 * 2.6).sqrt()).abs() < 1e-6);
        // Along the sweep, or without a trailer, or not traffic: whole.
        assert!(truck_split(&truck, Vec3::Z).is_none());
        assert!(truck_split(&Obstacle { trailer: None, ..truck }, Vec3::X).is_none());
        assert!(truck_split(&Obstacle { kind: 1, ..truck }, Vec3::X).is_none());
    }

    #[test]
    fn sweep_hits_a_car_ahead_and_misses_one_aside() {
        let s = Vec3::new(0.0, 0.0, -1.0);
        let v = s * 20.0;
        let (hit, t) = sweep(40.0, 1.3, &car(Vec3::new(0.0, 0.0, -20.0), Vec3::ZERO), Vec3::ZERO, s, v);
        assert!(hit);
        assert!((t.unwrap() - 0.875).abs() < 1e-5, "{t:?}");
        assert!(!sweep(40.0, 1.3, &car(Vec3::new(6.0, 0.0, -20.0), Vec3::ZERO), Vec3::ZERO, s, v).0);
        // Moving away faster: no closing speed.
        assert_eq!(sweep(40.0, 1.3, &car(Vec3::new(0.0, 0.0, -20.0), v * 2.0), Vec3::ZERO, s, v), (false, None));
    }

    #[test]
    fn corners_grow_the_box_across_the_sweep() {
        let [a, b, c, d] = corners(0.0, 1.0, &car(Vec3::new(0.0, 0.0, -20.0), Vec3::ZERO), Vec3::new(0.0, 0.0, -1.0));
        // Along s (−z) the half length 2.1; across n = (1, 0, 0) the half width 0.9 + 1.
        assert!((a - Vec3::new(-1.9, 0.0, -17.9)).length() < 1e-5, "{a}");
        assert!((b - Vec3::new(-1.9, 0.0, -22.1)).length() < 1e-5, "{b}");
        assert!((c - Vec3::new(1.9, 0.0, -17.9)).length() < 1e-5, "{c}");
        assert!((d - Vec3::new(1.9, 0.0, -22.1)).length() < 1e-5, "{d}");
    }

    #[test]
    fn goal_moves_round_a_car_in_the_way() {
        let pts: [Vec3; 12] = std::array::from_fn(|i| Vec3::new(0.0, 0.5, -(i as f32) * 5.0));
        let dirs = [Vec3::new(0.0, 0.0, -1.0); 12];
        let r = Racer {
            pos: Vec3::ZERO,
            z_row: Vec3::Z,
            vel: Vec3::new(0.0, 0.0, -20.0),
            heading: Vec3::new(0.0, 0.0, -1.0),
            half_width: 0.9,
            half_length: 2.1,
            goal: Vec3::new(0.0, 0.0, -60.0),
            pts: &pts,
            dirs: &dirs,
            nav_flag: true,
            corridor: None,
        };
        let obs = collect(&r, &[car(Vec3::new(0.0, 0.0, -25.0), Vec3::ZERO)], &mut [0.0; 24]);
        assert_eq!(obs.len(), 1);
        let (g, dir) = choose(&r, &obs).expect("a way round");
        // A corner beside the car, about 2.1 m to one side (0.9 + 0.3 + 0.9), on the near end.
        assert!((g.x.abs() - 2.1).abs() < 1e-4 && (g.z - -22.9).abs() < 0.2, "{g}");
        assert_eq!(dir, Vec3::new(0.0, 0.0, -1.0));
        // Nothing near: the goal stays.
        assert!(collect(&r, &[car(Vec3::new(30.0, 0.0, -25.0), Vec3::ZERO)], &mut [0.0; 24]).is_empty());
    }

    #[test]
    fn heading_turns_with_the_steer_and_leans_to_the_velocity() {
        // Facing −z, no steer, at rest: (0, 0, −0.99).
        let h = racer_heading(Vec3::Z, 0.0, Vec3::ZERO);
        assert!((h - Vec3::new(0.0, 0.0, -0.99)).length() < 1e-6, "{h}");
        // Full steer turns it by a = −π/4: x' = z sin a = (−1)(−0.7071), z' = z cos a, both × 0.99.
        let h = racer_heading(Vec3::Z, 1.0, Vec3::ZERO);
        assert!((h.x - 0.70004).abs() < 1e-4 && (h.z + 0.70004).abs() < 1e-4, "{h}");
        let h = racer_heading(Vec3::Z, 0.0, Vec3::new(10.0, 3.0, 0.0));
        assert!((h - Vec3::new(0.1, 0.0, -0.99)).length() < 1e-6, "{h}");
    }

    #[test]
    fn touching_cars_merge_into_one_box() {
        let a = car(Vec3::new(0.0, 0.0, -20.0), Vec3::ZERO);
        let b = car(Vec3::new(2.0, 0.0, -20.0), Vec3::ZERO);
        let far = car(Vec3::new(30.0, 0.0, -20.0), Vec3::ZERO);
        let mut c = vec![a, b, far];
        merge(&mut c, Vec3::Z);
        assert_eq!(c.len(), 2);
        let bx = c[0];
        assert_eq!(bx.kind, 7);
        // Facing −z: across (s = (1, 0)) from −0.9 to 2.9, along 2.1 each way; centre x 1.0, y 0.
        assert!((bx.half_width - 1.9).abs() < 1e-5 && (bx.half_length - 2.1).abs() < 1e-5, "{bx:?}");
        assert!((bx.pos - Vec3::new(1.0, 0.0, -20.0)).length() < 1e-5, "{bx:?}");
        assert_eq!(c[1], far);
    }

    #[test]
    fn grid_origin_grows_the_bounds_along_the_diagonal() {
        let (x, z) = grid_origin([-1320.0, -278.6, -1360.0, 1200.0, 279.0, 1080.0]);
        // Diagonal (2520, 2440), length 3507.6: 20 m back along it.
        assert!((x - (-1320.0 - 20.0 * 2520.0 / 3507.62)).abs() < 1e-2 && (z - (-1360.0 - 20.0 * 2440.0 / 3507.62)).abs() < 1e-2, "{x} {z}");
    }

    #[test]
    fn grid_window_follows_the_heading() {
        let o = (0.0, 0.0);
        let at = Vec3::new(50.0, 0.0, 50.0);
        assert!(in_window(o, at, Vec3::new(0.0, 0.0, 1.0), Vec3::new(30.0, 0.0, 70.0)));
        assert!(!in_window(o, at, Vec3::new(0.0, 0.0, -1.0), Vec3::new(50.0, 0.0, 70.0)));
        assert!(in_window(o, at, Vec3::new(1.0, 0.0, 0.0), Vec3::new(95.0, 0.0, 50.0)));
    }
}

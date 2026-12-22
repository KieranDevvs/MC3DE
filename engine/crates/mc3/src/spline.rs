//! The AI navigator's spline (vtable 0x630F48 over 0x636710, FUN_005B3EB0; opponent-ai.md "Corridor and spline
//! classes"): each frame its plan (vt+0x18, FUN_005B55F8) picks a signed turning radius through the corridor and
//! vt+0x28 (FUN_0040A0C0) turns it into the goal on that circle. Port in progress (GU-54): the radius cap, the arc
//! goal and the strategy choice (FUN_005B5DC0) are here; the corridor tests that fill the candidates are not yet,
//! so nothing calls this module outside its tests.
#![allow(dead_code)]

/// FUN_0040A270: the smallest turning radius at a speed (spline +0x40): 16 m, or 8 m below 26.8224 m/s (60 mph),
/// or 5.333 m below 17.8816 m/s (40 mph); a radius keeps its sign and is pushed out to at least that.
pub fn capped_radius(radius: f32, speed: f32) -> f32 {
    let limit = if speed < 17.8816 {
        5.333_333_5
    } else if speed < 26.8224 {
        8.0
    } else {
        16.0
    };
    if 0.0 < radius {
        radius.max(limit)
    } else {
        radius.min(-limit)
    }
}

/// FUN_0040A0C0 → FUN_005B23F0: the goal on the circle of signed radius r through the car (x / z `pos`, unit
/// direction `dir`), the centre to the side (−dir.z, dir.x) · sign(r), after an arc of min(π·|r|, 18): the point
/// pos + |r|·sin θ·dir − |r|·(cos θ − 1)·n and the tangent there sin θ·n + cos θ·dir, θ = the arc / |r| (at most a
/// half turn). Returns (goal, tangent).
pub fn arc_goal(radius: f32, pos: (f32, f32), dir: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let r = radius.abs();
    let arc = (radius * std::f32::consts::PI).abs().min(18.0);
    let theta = arc / r;
    // The side: the point pos + r·(−dir.z, dir.x) (signed), normalised from pos.
    let (sx, sz) = (-dir.1 * radius, dir.0 * radius);
    let l = (sx * sx + sz * sz).sqrt();
    let n = if 0.0 < l { (sx / l, sz / l) } else { (0.0, 0.0) };
    let (s, c) = theta.sin_cos();
    let goal = (pos.0 + r * s * dir.0 - r * (c - 1.0) * n.0, pos.1 + r * s * dir.1 - r * (c - 1.0) * n.1);
    let tangent = (s * n.0 + c * dir.0, s * n.1 + c * dir.1);
    (goal, tangent)
}

/// The plan's candidate radii (spline +0x5F / +0x60 … +0xCC / +0xD0: a found flag and a signed radius each), as
/// FUN_005B5538 clears them and the corridor tests fill them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Candidates {
    /// +0x5F / +0x60.
    pub a: Option<f32>,
    /// +0x7C / +0x80.
    pub b: Option<f32>,
    /// +0x9C / +0xA0.
    pub c: Option<f32>,
    /// +0xB0 / +0xB4.
    pub d: Option<f32>,
    /// +0xC4 / +0xC8.
    pub e: Option<f32>,
    /// +0xCC / +0xD0.
    pub f: Option<f32>,
}

/// The radius FUN_005B5DC0 hands to vt+0x28: the radius and whether it is capped by speed (FUN_0040A270).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Radius { radius: f32, capped: bool },
    /// FUN_005B4D50 (with +0x9C, +0x7C and +0x5F).
    Both,
    /// FUN_005B50B0 (with +0x7C and +0x5F, not +0x9C).
    Second,
    /// FUN_005B53D0's wall test, then the +0x9C / +0xB0 fallback.
    Wall,
    /// No goal this frame.
    None,
}

/// The straight-on radius FUN_005B5DC0 uses when FUN_005B4CF0 finds nothing (10000 m).
pub const STRAIGHT: f32 = 10000.0;

/// FUN_005B5DC0: the strategy by the candidates' flags.
pub fn choose(k: &Candidates) -> Choice {
    let capped = |radius| Choice::Radius { radius, capped: true };
    let (a, b, c, d) = (k.a.is_some(), k.b.is_some(), k.c.is_some(), k.d.is_some());
    if c && b && a {
        return Choice::Both;
    }
    if b && a {
        return Choice::Second;
    }
    if c && a {
        // FUN_005B5320.
        return capped(k.c.unwrap());
    }
    if d && a {
        // FUN_005B5358: e when |e| ≤ |d|, else d.
        let d = k.d.unwrap();
        return capped(match k.e {
            Some(e) if e.abs() <= d.abs() => e,
            _ => d,
        });
    }
    if c && b {
        // FUN_005B52A0: b (+0x80) when c's (+0xA0) curvature |1 / r| is the smaller, else c.
        let (rc, rb) = (k.c.unwrap(), k.b.unwrap());
        return capped(if (1.0 / rc).abs() < (1.0 / rb).abs() { rb } else { rc });
    }
    if a {
        // FUN_005B4CF0: f, else e, else straight on.
        return capped(k.f.or(k.e).unwrap_or(STRAIGHT));
    }
    if b {
        return Choice::None;
    }
    Choice::Wall
}

/// The fallback after FUN_005B53D0 found no wall: +0xA0 (with +0x9C), else +0xB4 (with +0xB0), else nothing.
pub fn wall_fallback(k: &Candidates) -> Choice {
    match (k.c, k.d) {
        (Some(r), _) | (None, Some(r)) => Choice::Radius { radius: r, capped: true },
        _ => Choice::None,
    }
}

/// FUN_005B53D0's turn away from a wall (corridor vt+0x68 / vt+0x64 at 22.4 m): ±9.142857 m, not capped, its side by
/// the sign the corridor returns.
pub fn wall_turn(negative: bool) -> Choice {
    Choice::Radius { radius: if negative { -9.142_857 } else { 9.142_857 }, capped: false }
}

type V2 = (f32, f32);

/// FUN_0023D720: where the segments a0→a1 and b0→b1 cross, as the parameters (t on a, s on b). `oriented` rejects a
/// cross product (a × b) below 1e−5 (only one turning order); otherwise |cross| < 1e−5 is parallel.
pub fn seg_intersect(a0: V2, a1: V2, b0: V2, b1: V2, oriented: bool) -> Option<(f32, f32)> {
    let (ax, az) = (a1.0 - a0.0, a1.1 - a0.1);
    let (bx, bz) = (b1.0 - b0.0, b1.1 - b0.1);
    let cross = ax * bz - bx * az;
    if (oriented && cross < 1e-5) || cross.abs() < 1e-5 {
        return None;
    }
    if bx.abs() < 1e-5 {
        if 1e-5 <= ax.abs() {
            let t = (b0.0 - a0.0) / ax;
            return Some((t, (az * t + a0.1 - b0.1) / bz));
        }
    } else {
        if 1e-5 <= bz.abs() {
            let t = (bz * (b0.0 - a0.0) + bx * (a0.1 - b0.1)) / cross;
            return Some((t, (ax * t + a0.0 - b0.0) / bx));
        }
        if 1e-5 <= az.abs() {
            let t = (b0.1 - a0.1) / az;
            return Some((t, (ax * t + a0.0 - b0.0) / bx));
        }
    }
    None
}

/// FUN_0023D688: the segments cross within both (0 ≤ t, s ≤ 1).
pub fn seg_hit(a0: V2, a1: V2, b0: V2, b1: V2, oriented: bool) -> bool {
    seg_intersect(a0, a1, b0, b1, oriented).is_some_and(|(t, s)| (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s))
}

/// A circle fitted against a wall: its centre, signed radius (positive: the centre on the left, (−dir.z, dir.x))
/// and the point where it meets the wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub centre: V2,
    pub radius: f32,
    pub touch: V2,
}

/// FUN_005B1778: the circle tangent to the heading `dir` at `pos` and to the wall line a→b, when the car heads into
/// the wall (dir · n < −0.05, n the wall's normal toward the car): with p the heading's perpendicular turned along
/// the wall (p · u ≥ 0, u the wall direction) and h = (pos − a) · n (|h| ≥ 1e−6), radius h / (1 − p · n), centre
/// pos + radius · p, the radius negated when p was flipped; the touch point pos + |r| · p − |r| · n.
pub fn tangent_circle(pos: V2, dir: V2, a: V2, b: V2) -> Option<Fit> {
    let (ux, uz) = (b.0 - a.0, b.1 - a.1);
    let l2 = ux * ux + uz * uz;
    let k = if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
    let (ux, uz) = (ux * k, uz * k);
    let mut n = (-uz, ux);
    if n.0 * (pos.0 - a.0) + n.1 * (pos.1 - a.1) < 0.0 {
        n = (uz, -ux);
    }
    if -0.05 <= dir.0 * n.0 + dir.1 * n.1 {
        return None;
    }
    let mut p = (-dir.1, dir.0);
    let flipped = p.0 * ux + p.1 * uz < 0.0;
    if flipped {
        p = (dir.1, -dir.0);
    }
    let h = (pos.0 - a.0) * n.0 + (pos.1 - a.1) * n.1;
    if h.abs() < 1e-6 {
        return None;
    }
    let r = h / (1.0 - (p.0 * n.0 + p.1 * n.1));
    let centre = (pos.0 + r * p.0, pos.1 + r * p.1);
    let radius = if flipped { -r } else { r };
    let m = radius.abs();
    let touch = (pos.0 + m * p.0 - m * n.0, pos.1 + m * p.1 - m * n.1);
    Some(Fit { centre, radius, touch })
}

/// FUN_005B2BE0: the circle through `q` tangent to the heading `dir` at `pos` (with `ahead`, only when q lies ahead):
/// radius |q − pos|² / (2 · ((q − pos) · (−dir.z, dir.x))), centre pos + radius · (−dir.z, dir.x).
pub fn circle_through(q: V2, pos: V2, dir: V2, ahead: bool) -> Option<(V2, f32)> {
    let (vx, vz) = (q.0 - pos.0, q.1 - pos.1);
    if ahead && vx * dir.0 + vz * dir.1 < 0.0 {
        return None;
    }
    let den = -dir.1 * vx + dir.0 * vz;
    if den == 0.0 {
        return None;
    }
    let r = (vx * vx + vz * vz) / (den + den);
    Some(((pos.0 + r * -dir.1, pos.1 + r * dir.0), r))
}

/// FUN_005B19D0(…, a, b, pos, dir, side, require_hit): the circle that keeps the car off the wall a–b. The car's
/// ray pos → pos + 500·dir must cross the wall segment (b → a with `side` clear, a → b with it set; oriented) when
/// `require_hit` (the wall tests pass 1). The circle tangent to the wall (FUN_005B1778) is the answer, except that
/// the circle through b (FUN_005B2BE0, ahead only) replaces it when b lies on the other side of the wall normal
/// (−(b − a).z, (b − a).x) from the car than that circle's radial at b; a circle through b turning to the `side`
/// (radius > 0 equal to `side`) fails the fit. Without a hit (and not required) the circle through a may replace
/// it likewise.
pub fn wall_fit(a: V2, b: V2, pos: V2, dir: V2, side: bool, require_hit: bool) -> Option<Fit> {
    wall_fit_written(a, b, pos, dir, side, require_hit).0
}

/// `wall_fit` and the radius it leaves in its output: the tangent circle's radius stays written even when the
/// circle through b then fails the fit (the caller reads that slot regardless, FUN_005ACCE8).
pub fn wall_fit_written(a: V2, b: V2, pos: V2, dir: V2, side: bool, require_hit: bool) -> (Option<Fit>, Option<f32>) {
    let (fit, left) = wall_fit_left(a, b, pos, dir, side, require_hit);
    (fit, left.map(|f| f.radius))
}

/// `wall_fit` and everything it leaves in its outputs (centre, radius, touch): the tangent circle's stay written
/// even when the circle through b then fails the fit.
pub fn wall_fit_left(a: V2, b: V2, pos: V2, dir: V2, side: bool, require_hit: bool) -> (Option<Fit>, Option<Fit>) {
    let far = (pos.0 + dir.0 * 500.0, pos.1 + dir.1 * 500.0);
    let hit = if side { seg_hit(a, b, pos, far, true) } else { seg_hit(b, a, pos, far, true) };
    if !hit && require_hit {
        return (None, None);
    }
    let Some(mut fit) = tangent_circle(pos, dir, a, b) else { return (None, None) };
    let w = (-(b.1 - a.1), b.0 - a.0);
    let sign_differs = |q: V2, c: V2, r: f32| {
        let mut radial = (-(q.1 - c.1), q.0 - c.0);
        if r < 0.0 {
            radial = (-radial.0, -radial.1);
        }
        let d = (pos.0 - q.0, pos.1 - q.1);
        ((w.0 * radial.0 + w.1 * radial.1) < 0.0) != ((w.0 * d.0 + w.1 * d.1) < 0.0)
    };
    if let Some((c, r)) = circle_through(b, pos, dir, true) {
        if side == (0.0 < r) {
            return (None, Some(fit));
        }
        if sign_differs(b, c, fit.radius) {
            fit = Fit { centre: c, radius: r, touch: b };
        }
    }
    if !hit {
        if let Some((c, r)) = circle_through(a, pos, dir, true) {
            if !sign_differs(a, c, fit.radius) {
                fit = Fit { centre: c, radius: r, touch: a };
            }
        }
    }
    (Some(fit), Some(fit))
}

/// FUN_0023A340 → FUN_0023A3A8: the distance from `q` to the line through `a` along `d` (x / z).
pub fn line_distance(a: V2, d: V2, q: V2) -> f32 {
    let (rx, rz) = (a.0 - q.0, a.1 - q.1);
    let l2 = d.0 * d.0 + d.1 * d.1;
    if l2 <= 0.0 {
        return 0.0;
    }
    ((rx * d.1 - rz * d.0).abs()) / l2.sqrt()
}

/// The curvature scale the plan passes to the wall bounds: 1/150 (0x3BDA740E).
pub const WALL_K: f32 = 0.006_666_667;

/// The wall bounds (corridor vt+0x54, FUN_005ACCE8) for the car at `pos` heading `dir` (unit, x / z): the radii for
/// the slots +0xCC / +0xD0 (`f`) and +0xC4 / +0xC8 (`e`). Nothing with fewer than two cells left or when the car is
/// not heading along the current leg (−b · dir ≤ 0.7). P / Q are the cells' edges, P the first edge pair unless
/// `first_inside` (+0x389); each wall runs from the current cell's edge extended back by one cell (2·P0 − P1) to the
/// next cell's, both taken 10 % in from the edge. Three curvature terms, each scaled by k:
/// - the walls: the circle fits (`wall_fit`, the Q side with side = !flipped, then the P side with side = flipped;
///   the later fit's radius wins), the radius held to at least 1/k, as 1.25 / r;
/// - centring, when the car is more than half the current cell's width from its midpoint: with t the car's share
///   of the way across (its distance to the Q wall over the sum), u = max(1 − min(t, 1 − t) / ⅓, 0) above 0.1:
///   0.5·u·k, toward the middle (−1 for the Q half, +1 for the P half, negated when flipped);
/// - heading: c = clamp((1 − (b · dir)²) / 0.1, −1, 1), negated by the side n · dir < 0 against `flipped`, above
///   0.01 in size: c·k.
///
/// The summed curvature is clamped to ±k and the radius 1/sum goes to `e` when positive (`f` when flipped), to `f`
/// when negative (`e` when flipped).
pub fn wall_bounds(cells: &[crate::corridor::Cell], current: usize, frame: &crate::corridor::Frame, pos: V2, dir: V2, k: f32) -> (Option<f32>, Option<f32>) {
    if cells.len().saturating_sub(current) < 2 {
        return (None, None);
    }
    let pick = |c: &crate::corridor::Cell, first: bool| -> V2 {
        let v = if first { c.left } else { c.right };
        (v[0], v[1])
    };
    let side = frame.first_inside;
    let (c0, c1) = (&cells[current], &cells[current + 1]);
    let (p0, q0, p1, q1) = (pick(c0, !side), pick(c0, side), pick(c1, !side), pick(c1, side));
    let ep = (2.0 * p0.0 - p1.0, 2.0 * p0.1 - p1.1);
    let eq = (2.0 * q0.0 - q1.0, 2.0 * q0.1 - q1.1);
    let b = (frame.back_dir[0], frame.back_dir[1]);
    let along = -(b.0 * dir.0 + b.1 * dir.1);
    let mut heading = 1.0 - along * along;
    let toward = frame.side[0] * dir.0 + frame.side[1] * dir.1 < 0.0;
    if toward != frame.flipped {
        heading = -heading;
    }
    if along <= 0.7 {
        return (None, None);
    }
    let lerp = |a: V2, c: V2, t: f32| (a.0 + (c.0 - a.0) * t, a.1 + (c.1 - a.1) * t);
    let (wp_a, wp_b) = (lerp(ep, eq, 0.1), lerp(p1, q1, 0.1));
    let (wq_a, wq_b) = (lerp(eq, ep, 0.1), lerp(q1, p1, 0.1));
    // Both fits write the same radius slot (fStack_A0, starting at 0): the later write stands.
    let (fit_q, wq) = wall_fit_written(wq_a, wq_b, pos, dir, !frame.flipped, true);
    let (fit_p, wp) = wall_fit_written(wp_a, wp_b, pos, dir, frame.flipped, true);
    let walls = fit_q.is_some() || fit_p.is_some();
    let mut wall_r = wp.or(wq).unwrap_or(0.0);
    if walls && k < (1.0 / wall_r).abs() {
        wall_r = if 0.0 < wall_r { 1.0 / k } else if wall_r < 0.0 { -1.0 / k } else { 0.0 };
    }
    // Centring.
    let dq = line_distance(eq, (q1.0 - eq.0, q1.1 - eq.1), pos);
    let dp = line_distance(ep, (p1.0 - ep.0, p1.1 - ep.1), pos);
    let width = ((p0.0 - q0.0).powi(2) + (p0.1 - q0.1).powi(2)).sqrt();
    let mid = ((q1.0 + p1.0) * 0.5 + frame.back[0], (q1.1 + p1.1) * 0.5 + frame.back[1]);
    let off = (pos.0 - mid.0).powi(2) + (pos.1 - mid.1).powi(2);
    let mut centring = None;
    if (width * 0.5).powi(2) < off {
        let t = dq / (dp + dq);
        let u = (1.0 - (if 0.5 < t { 1.0 - t } else { t }) / 0.333_333_34).max(0.0);
        if 0.1 < u {
            let mut s = if frame.flipped { 1.0 } else { -1.0 };
            if 0.5 <= t {
                s = -s;
            }
            centring = Some(s / (u * k));
        }
    }
    let c = (heading / 0.1).clamp(-1.0, 1.0);
    let heads = 0.01 < c.abs();
    if !(heads || centring.is_some() || walls) {
        return (None, None);
    }
    let mut sum = 0.0;
    if heads {
        sum += c * k;
    }
    if let Some(r) = centring {
        sum += 0.5 / r;
    }
    if walls {
        sum += 1.25 / wall_r;
    }
    let r = 1.0 / sum.clamp(-k, k);
    match (0.0 < r, r < 0.0, frame.flipped) {
        (true, _, false) | (_, true, true) => (None, Some(r)),
        (true, _, true) | (_, true, false) => (Some(r), None),
        _ => (None, None),
    }
}

/// FUN_0041D170(b, c, eps): the roots of x² + b·x + c = 0. With D = b²/4 − c: two roots (−b/2 ∓ √D) when
/// D > eps·c, none when D < −eps·c, else the one root −b/2.
pub fn quadratic(b: f32, c: f32, eps: f32) -> (usize, f32, f32) {
    let d = b * 0.25 * b - c;
    if eps * c < d {
        let r = if 0.0 < d { d.sqrt() } else { 0.0 };
        return (2, b * -0.5 - r, b * -0.5 + r);
    }
    if d < -(eps * c) {
        return (0, 0.0, 0.0);
    }
    (1, b * -0.5, 0.0)
}

/// FUN_005B36F0(…, a, u, b, v): two equal circles of radius t, centred at a + t·u and b + t·v, touching: |b + t·v
/// − (a + t·u)| = 2t. With the cross c = (−u.z, u.x)·v, the dot g = u·v − 1, q = c² + g² − 4 (|q| ≥ 1e−6) and w =
/// b − a in u's frame (w1 = (−u.z, u.x)·w, w2 = u·w): t² + 2(w1·c + w2·g)/q·t + |w|²/q = 0 (eps 0.001); the smaller
/// positive root. Returns the first centre, t and the touching point ((first centre + b + t·v) / 2); with no
/// positive root, nothing (the game still reports success, leaving its outputs unset).
pub fn twin_circles(a: V2, u: V2, b: V2, v: V2) -> Option<(V2, f32, V2)> {
    let c = -u.1 * v.0 + u.0 * v.1;
    let g = (u.0 * v.0 + u.1 * v.1) - 1.0;
    let q = (c * c + g * g) - 4.0;
    let w1 = (b.0 * -u.1 + b.1 * u.0) - (a.0 * -u.1 + a.1 * u.0);
    let w2 = (b.0 * u.0 + b.1 * u.1) - (a.0 * u.0 + a.1 * u.1);
    if q.abs() < 1e-6 {
        return None;
    }
    let k = w1 * c + w2 * g;
    let (n, r0, r1) = quadratic((k + k) / q, (w1 * w1 + w2 * w2) / q, 0.001);
    let t = if 1 <= n && 0.0 < r0 {
        r0
    } else if 2 <= n && 0.0 < r1 {
        r1
    } else {
        return None;
    };
    let p = (a.0 + t * u.0, a.1 + t * u.1);
    let m = ((p.0 + b.0 + t * v.0) * 0.5, (p.1 + b.1 + t * v.1) * 0.5);
    Some((p, t, m))
}

/// FUN_0023A788: the clamped parameter of `q` projected on the segment a → a + d.
pub fn seg_param(a: V2, d: V2, q: V2) -> f32 {
    let t = -((a.0 - q.0) * d.0 + (a.1 - q.1) * d.1);
    if t <= 0.0 {
        return 0.0;
    }
    let l2 = d.0 * d.0 + d.1 * d.1;
    if t < l2 {
        t / l2
    } else {
        1.0
    }
}

/// FUN_0023A508 (→ FUN_00239DE8 / FUN_00239EA8): the distance from `q` to the segment a → a + d.
pub fn seg_distance(a: V2, d: V2, q: V2) -> f32 {
    let r = (q.0 - a.0, q.1 - a.1);
    let along = r.0 * d.0 + r.1 * d.1;
    let l2 = d.0 * d.0 + d.1 * d.1;
    let c = if along <= 1e-6 {
        a
    } else if 1e-6 < l2 - along {
        let k = along / l2;
        (a.0 + d.0 * k, a.1 + d.1 * k)
    } else {
        (a.0 + d.0, a.1 + d.1)
    };
    ((c.0 - q.0).powi(2) + (c.1 - q.1).powi(2)).sqrt()
}

/// FUN_005B25B0(r, tol, centre, a, b): the segment a–b reaches the circle (centre, |r|): within `tol` outside it,
/// and not wholly inside it (its farther end at least |r| − tol from the centre).
pub fn circle_meets_segment(r: f32, tol: f32, centre: V2, a: V2, b: V2) -> bool {
    let d = seg_distance(a, (b.0 - a.0, b.1 - a.1), centre);
    if tol <= d - r.abs() {
        return false;
    }
    let da = ((centre.0 - a.0).powi(2) + (centre.1 - a.1).powi(2)).sqrt();
    let db = ((centre.0 - b.0).powi(2) + (centre.1 - b.1).powi(2)).sqrt();
    r.abs() - tol <= da.max(db)
}

/// FUN_005B16C0: `p` lies to the left of a → b ((b − a) × (p − a) > 0 in x / z).
pub fn left_of(a: V2, b: V2, p: V2) -> bool {
    0.0 < (p.1 - a.1) * (b.0 - a.0) + (p.0 - a.0) * -(b.1 - a.1)
}

/// FUN_005B1ED0(…, a, b, pos, dir, flag): a circle against the wall *segment* a–b. Candidates: the circle tangent to
/// the heading and the wall line (FUN_005B1778) with t its touch point's parameter along a → b, and the circles
/// through a and through b tangent to the heading (FUN_005B2BE0, behind allowed). With w = (−(b − a).z, (b − a).x)
/// (negated by `flag`) and each end circle's tangent there ((−(q − c).z, (q − c).x), negated for a negative radius):
/// a's counts when w · tangent > 0, b's is rejected when w · tangent > 0. When the car lies on the `flag` side's
/// other side of the wall (`flag` ≠ left of a → b): with no tangent circle, b's; t ≤ 0, a's; t ≤ 1, the tangent
/// circle; t > 1, b's. Otherwise: a's when only it counts, b's when only it counts, and with both the one with the
/// larger curvature in the `flag` direction (b's when (1/r_b)·s ≤ (1/r_a)·s, s = 1 with `flag`, else −1). Returns
/// the circle and where it meets the wall.
pub fn segment_fit(a: V2, b: V2, pos: V2, dir: V2, flag: bool) -> Option<Fit> {
    let mut w = (-(b.1 - a.1), b.0 - a.0);
    if flag {
        w = (-w.0, -w.1);
    }
    let tangent = tangent_circle(pos, dir, a, b);
    let t = tangent.map_or(0.0, |f| {
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        ((f.touch.0 * dx + f.touch.1 * dz) - (a.0 * dx + a.1 * dz)) / (dx * dx + dz * dz)
    });
    let end = |q: V2| {
        circle_through(q, pos, dir, false).map(|(c, r)| {
            let mut g = (-(q.1 - c.1), q.0 - c.0);
            if r < 0.0 {
                g = (-g.0, -g.1);
            }
            (Fit { centre: c, radius: r, touch: q }, 0.0 < w.0 * g.0 + w.1 * g.1)
        })
    };
    let (fa, fb) = (end(a), end(b));
    let a_ok = fa.filter(|x| x.1).map(|x| x.0);
    let b_ok = fb.filter(|x| !x.1).map(|x| x.0);
    if flag != left_of(a, b, pos) {
        return match tangent {
            None => b_ok,
            Some(_) if t <= 0.0 => a_ok,
            Some(f) if t <= 1.0 => Some(f),
            Some(_) => b_ok,
        };
    }
    match (a_ok, b_ok) {
        (Some(fa), Some(fb)) => {
            let s = if flag { 1.0 } else { -1.0 };
            if (1.0 / fb.radius) * s <= (1.0 / fa.radius) * s {
                Some(fb)
            } else {
                Some(fa)
            }
        }
        (Some(fa), None) => Some(fa),
        (None, b) => b,
    }
}

/// FUN_005AA640(&centre, &curvature, &touch, a, b, pos, dir, flag): the segment fit, kept when its curvature 1/r
/// beats `best` in the `flag` direction (smaller with `flag`, larger without); returns the new best.
pub fn better_segment_fit(best: f32, a: V2, b: V2, pos: V2, dir: V2, flag: bool) -> Option<(Fit, f32)> {
    let fit = segment_fit(a, b, pos, dir, flag)?;
    let s = if flag { -1.0 } else { 1.0 };
    let k = 1.0 / fit.radius;
    (best * s < k * s).then_some((fit, k))
}

/// FUN_0058F8B0: the angle between u and v (0 when either is zero or their cosine exceeds 0.9999999, π below −1).
pub fn angle_between(u: V2, v: V2) -> f32 {
    let m = (u.0 * u.0 + u.1 * u.1) * (v.0 * v.0 + v.1 * v.1);
    let m = if 0.0 < m { m.sqrt() } else { 0.0 };
    if m == 0.0 {
        return 0.0;
    }
    let c = (u.0 * v.0 + u.1 * v.1) / m;
    if 0.999_999_9 < c {
        0.0
    } else if c < -1.0 {
        std::f32::consts::PI
    } else {
        c.acos()
    }
}

/// FUN_005A9830: that angle, negative when u.z·v.x − u.x·v.z > 0.
pub fn angle_signed(u: V2, v: V2) -> f32 {
    let a = angle_between(u, v).abs();
    if 0.0 < u.1 * v.0 - u.0 * v.1 {
        -a
    } else {
        a
    }
}

/// FUN_005A98A8: v turned by −angle: (v.z·s + v.x·c, v.z·c − v.x·s), s / c the sine / cosine of −angle.
pub fn rotate(angle: f32, v: V2) -> V2 {
    let (s, c) = (-angle).sin_cos();
    (v.1 * s + v.0 * c, v.1 * c - v.0 * s)
}

/// FUN_0023D2F0: `p` inside the triangle a, b, c (x / z barycentric: u, v ≥ 0, u + v ≤ 1).
pub fn in_triangle(p: V2, a: V2, b: V2, c: V2) -> bool {
    let den = (b.1 - a.1) * (c.0 - a.0) - (b.0 - a.0) * (c.1 - a.1);
    if den == 0.0 {
        return false;
    }
    let k = 1.0 / den;
    let u = ((p.1 - a.1) * (c.0 - a.0) - (p.0 - a.0) * (c.1 - a.1)) * k;
    let v = ((p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)) * k;
    0.0 <= u && 0.0 <= v && u + v <= 1.0
}

fn first(c: &crate::corridor::Cell) -> V2 {
    (c.left[0], c.left[1])
}

fn second(c: &crate::corridor::Cell) -> V2 {
    (c.right[0], c.right[1])
}

/// FUN_005A8E78: `p` inside cell i's quad, as the triangles (first i, first i+1, second i) and (first i+1, second
/// i, second i+1).
pub fn in_cell(cells: &[crate::corridor::Cell], i: usize, p: V2) -> bool {
    let (c0, c1) = (&cells[i], &cells[i + 1]);
    in_triangle(p, first(c0), first(c1), second(c0)) || in_triangle(p, first(c1), second(c0), second(c1))
}

/// FUN_005A9938 → FUN_005A9A20: the ray o + t·d against the segment p → q (FUN_0023D688, not oriented, with the ray
/// stretched by L = (|p − o|² + |q − p|²) / |d|² + 1 so it reaches); the hit point o + t·d.
pub fn ray_segment(o: V2, d: V2, p: V2, q: V2) -> Option<V2> {
    let e = (q.0 - p.0, q.1 - p.1);
    let l = ((p.0 - o.0).powi(2) + (p.1 - o.1).powi(2) + e.0 * e.0 + e.1 * e.1) / (d.0 * d.0 + d.1 * d.1) + 1.0;
    let far = (o.0 + l * d.0, o.1 + l * d.1);
    let (t, s) = seg_intersect(o, far, p, q, false)?;
    if !((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s)) {
        return None;
    }
    let t = t * l;
    Some((o.0 + t * d.0, o.1 + t * d.1))
}

/// FUN_005A9AD0: the ray against the `side` edge (second with it set, else first) from cell i back toward cell 1,
/// the first hit.
pub fn ray_back_along(cells: &[crate::corridor::Cell], o: V2, d: V2, use_second: bool, mut i: usize) -> Option<V2> {
    let edge = |k: usize| if use_second { second(&cells[k]) } else { first(&cells[k]) };
    while 1 <= i {
        if let Some(h) = ray_segment(o, d, edge(i), edge(i - 1)) {
            return Some(h);
        }
        i -= 1;
    }
    None
}

/// The corner FUN_005A9C28 finds: the point the line of sight bends at, its kind (1 / 3 on the first edges, 2 / 4
/// on the second, 3 / 4 when that edge's last point; 5 when the bend could not be placed on the edge), the index of
/// the edge point before it and its side (0 first, 1 second).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub point: V2,
    pub kind: u8,
    pub index: i32,
    pub side: u8,
}

/// FUN_005A9C28 (with FUN_005A91D8 / FUN_005A93F8): the funnel from `p` through the corridor. From the cell holding
/// p (the next when p is 99 % along it; it must be at least two from the end), the reference direction is the
/// direction to the next cell's midpoint turned halfway toward the angles of its two edge points. The first-edge
/// points raise the left bound and the second-edge points lower the right bound (their angles from the reference),
/// each side stepping in turn by distance; when a new bound crosses the other side's, the corner is where the
/// crossing ray meets that side's edge.
pub fn funnel(cells: &[crate::corridor::Cell], p: V2) -> (Option<Corner>, Option<(i32, u8, u8)>) {
    let n = cells.len();
    if n < 2 {
        return (None, None);
    }
    let Some(mut i0) = (0..n - 1).find(|&i| in_cell(cells, i, p)) else { return (None, None) };
    let (m0, m1) = (cells[i0].mid(), cells[i0 + 1].mid());
    let md = (m1[0] - m0[0], m1[1] - m0[1]);
    if 0.99 <= seg_param((m0[0], m0[1]), md, p) {
        i0 += 1;
    }
    if n < 2 || i0 + 2 >= n {
        return (None, None);
    }
    let v = |q: V2| (q.0 - p.0, q.1 - p.1);
    let d2 = |q: V2| (p.0 - q.0).powi(2) + (p.1 - q.1).powi(2);
    let c1 = &cells[i0 + 1];
    let m = c1.mid();
    let to_mid = (m[0] - p.0, m[1] - p.1);
    let half = (angle_signed(to_mid, v(first(c1))) + angle_signed(to_mid, v(second(c1)))) * 0.5;
    let r = rotate(half, to_mid);
    let l = (r.0 * r.0 + r.1 * r.1).sqrt();
    let dir0 = if 0.0 < l { (r.0 / l, r.1 / l) } else { (0.0, 0.0) };
    let last = n - 1;
    let (mut il, mut ir) = (i0, i0);
    let (mut left, mut right) = (-std::f32::consts::PI, std::f32::consts::PI);
    let (mut dl, mut dr) = (0.0f32, 0.0f32);
    let (mut lidx, mut ridx) = (-1i32, -1i32);
    let (mut end_l, mut end_r) = (false, false);
    let mut first_step = true;
    if il >= last {
        return (None, None);
    }
    loop {
        let (mut prev_l, mut prev_r) = (-1i32, -1i32);
        let (mut old_r, mut old_l) = (0.0f32, 0.0f32);
        let (mut adv_l, mut adv_r) = (first_step, first_step);
        first_step = false;
        if ir == last {
            adv_l = true;
        } else if il == last {
            adv_r = true;
        } else if ir < il || (dr < dl && il == ir) {
            adv_r = true;
            if dl < d2(second(&cells[ir + 1])) {
                adv_l = true;
            }
        } else {
            adv_l = true;
            if dr < d2(first(&cells[il + 1])) {
                adv_r = true;
            }
        }
        let (mut new_l, mut new_r) = (false, false);
        if adv_l {
            il += 1;
            let q = first(&cells[il]);
            dl = d2(q);
            let a = angle_signed(dir0, v(q));
            if left < a {
                new_l = true;
                prev_l = lidx;
                if il == last {
                    end_l = true;
                }
                old_l = left;
                left = a;
                lidx = il as i32;
            }
        }
        if adv_r {
            ir += 1;
            let q = second(&cells[ir]);
            dr = d2(q);
            let a = angle_signed(dir0, v(q));
            if a < right {
                new_r = true;
                prev_r = ridx;
                if ir == last {
                    end_r = true;
                }
                old_r = right;
                right = a;
                ridx = ir as i32;
            }
        }
        let corner = |point: V2, kind: u8, index: i32, side: u8| Some(Corner { point, kind, index, side });
        let found = if new_l && new_r {
            if right <= old_l {
                let d = rotate(old_l, dir0);
                match ray_segment(p, d, second(&cells[ir - 1]), second(&cells[ir])) {
                    None => corner(second(&cells[ir]), 5, prev_l, 0),
                    Some(h) => corner(h, if end_l { 3 } else { 1 }, prev_l, 0),
                }
            } else if old_r <= left {
                let d = rotate(old_r, dir0);
                match ray_segment(p, d, first(&cells[il - 1]), first(&cells[il])) {
                    None => corner(first(&cells[il]), 5, prev_r, 1),
                    Some(h) => corner(h, if end_r { 4 } else { 2 }, prev_r, 1),
                }
            } else if right <= left {
                let h1 = ray_back_along(cells, p, rotate(right, dir0), false, il);
                let h2 = ray_back_along(cells, p, rotate(left, dir0), true, ir);
                match (h1, h2) {
                    (Some(h1), Some(h2)) => {
                        if d2(second(&cells[ir])) <= d2(h1) {
                            corner(h1, if end_r { 4 } else { 2 }, ridx, 1)
                        } else {
                            corner(h2, if end_l { 3 } else { 1 }, lidx, 0)
                        }
                    }
                    _ => return (None, Some((ridx, 5, 1))),
                }
            } else {
                None
            }
        } else if new_l {
            if right <= left {
                let d = rotate(right, dir0);
                match ray_segment(p, d, first(&cells[il - 1]), first(&cells[il])) {
                    None => corner(second(&cells[ir]), 5, ridx, 1),
                    Some(h) => corner(h, if end_r { 4 } else { 2 }, ridx, 1),
                }
            } else {
                None
            }
        } else if new_r && right <= left {
            let d = rotate(left, dir0);
            match ray_segment(p, d, second(&cells[ir - 1]), second(&cells[ir])) {
                None => corner(first(&cells[il]), 5, lidx, 0),
                Some(h) => corner(h, if end_l { 3 } else { 1 }, lidx, 0),
            }
        } else {
            None
        };
        if let Some(c) = found {
            return (Some(c), None);
        }
        if !(ir < last || il < last) {
            return (None, None);
        }
    }
}

/// The point beyond a corner (FUN_005AFE98's output): `point` 100 m out from the corner's edge point across the
/// lane, `radius` 100, and the edge point and its side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beyond {
    pub point: V2,
    pub radius: f32,
    pub edge: V2,
    pub side: u8,
}

/// FUN_005B0068(corridor, &point, &r, side, i): with cell i + 1 present, the point 100 m from cell i's `side` edge
/// point (second with `side`, else first) away from its other edge point, and r = 100. (The function also works
/// out the crossing of the edges around i (FUN_005B3590) and two edge circles (FUN_005B2CB8 / FUN_005AFA78) but
/// overwrites its outputs with these values unconditionally.)
pub fn beyond_edge(cells: &[crate::corridor::Cell], side: u8, i: usize) -> Option<(V2, f32)> {
    if cells.len() <= i + 1 {
        return None;
    }
    let (this, other) = if side != 0 { (second(&cells[i]), first(&cells[i])) } else { (first(&cells[i]), second(&cells[i])) };
    let (dx, dz) = (this.0 - other.0, this.1 - other.1);
    let l2 = dx * dx + dz * dz;
    let d = if l2 < 1e-12 { (1.0, 0.0) } else { (dx / l2.sqrt(), dz / l2.sqrt()) };
    Some(((this.0 + d.0 * 100.0, this.1 + d.1 * 100.0), 100.0))
}

/// FUN_005AFE98 (corridor vt+0x78, with `snap` the point taken to its midline cross point first): the funnel from
/// the point, then FUN_005B0068 on its corner.
pub fn beyond_corner(corridor: &crate::corridor::Corridor, p: V2, snap: bool) -> Option<Beyond> {
    let q = if snap {
        let c = corridor.centre_at([p.0, p.1])?;
        (c[0], c[1])
    } else {
        p
    };
    let (corner, _) = funnel(&corridor.cells, q);
    let corner = corner?;
    let i = usize::try_from(corner.index).ok()?;
    let (point, radius) = beyond_edge(&corridor.cells, corner.side, i)?;
    let edge = if corner.side != 0 { second(&corridor.cells[i]) } else { first(&corridor.cells[i]) };
    Some(Beyond { point, radius, edge, side: corner.side })
}

/// FUN_005AEA98 (corridor vt+0x88) with FUN_00408FE0's cell: the second spline's start beyond the next corner.
/// From vt+0x78 (FUN_005AFE98, snapped) the corner's edge point and side; cell i = the segment nearest that point
/// (FUN_005A9260), + 1 when the point is past half way along it (FUN_005A93F8 > 0.5); none unless 0 < i < count − 1.
/// With E(k) cell k's edge point on that side (second with the side flag, else first), d1 = unit(E(i − 1) − E(i)) (back
/// along the edge, 0x5AEB94 / 0x5AEBEC) and d2 = unit(E(i + 1) − E(i)) (each (1, 0) below 1e−12), the direction is
/// unit(d2 − d1) (likewise), forward along the edge halfway between its two segments; the point is the
/// edge point moved min(0.1 · w, 0.5) toward cell i's other edge point, w the cell's width. Returns (point,
/// direction, i); FUN_00408FE0 takes the cell the same way (FUN_005A9260 + 1 past half way) from the point.
pub fn second_start(corridor: &crate::corridor::Corridor, p: V2) -> Option<(V2, V2, usize)> {
    let b = beyond_corner(corridor, p, true)?;
    let cells = &corridor.cells;
    let past = |q: V2| -> Option<usize> {
        let i = corridor.nearest_segment([q.0, q.1])?;
        Some(if 0.5 < corridor.along(i, [q.0, q.1]) { i + 1 } else { i })
    };
    let i = past(b.edge)?;
    if i == 0 || cells.len() - 1 <= i {
        return None;
    }
    let side = b.side != 0;
    let e = |k: usize| if side { second(&cells[k]) } else { first(&cells[k]) };
    let unit = |v: V2| {
        let l2 = v.0 * v.0 + v.1 * v.1;
        if l2 < 1e-12 { (1.0, 0.0) } else { (v.0 / l2.sqrt(), v.1 / l2.sqrt()) }
    };
    let (e0, e1, e2) = (e(i - 1), e(i), e(i + 1));
    let d1 = unit((e0.0 - e1.0, e0.1 - e1.1));
    let d2 = unit((e2.0 - e1.0, e2.1 - e1.1));
    let dir = unit((d2.0 - d1.0, d2.1 - d1.1));
    let other = if side { first(&cells[i]) } else { second(&cells[i]) };
    let v = (other.0 - e1.0, other.1 - e1.1);
    let l2 = v.0 * v.0 + v.1 * v.1;
    let w = if 0.0 < l2 { l2.sqrt() } else { 0.0 };
    let u = unit(v);
    let k = (0.1 * w).min(0.5);
    let point = (b.edge.0 + k * u.0, b.edge.1 + k * u.1);
    let cell = past(point)?;
    Some((point, dir, cell))
}

/// Corridor vt+0x90 (FUN_005B0DC0), FUN_0040A3D8's goal when the plan gives none: with M1 = cell current + 1's
/// middle, b = mid(current) − M1 and w = that cell's width, the car's point projected onto the cross segment
/// M1 ± k·unit(b.z, −b.x), k = max(w/2 · 0.70710677 − 1.5, 0) (FUN_005B12C0 → FUN_00239DE8 / FUN_00239EA8, clamped
/// to the segment); the direction is 0.45 · unit(mid(current + 2) − M1) ((1, 0) below 1e−12), or 0.45 · −unit(b)
/// with fewer than three cells from the current one. (The function also turns a normal toward the cell's edge
/// vector by +0x389 but never uses it.) None without cell current + 1.
pub fn fallback_goal(corridor: &crate::corridor::Corridor, current: usize, p: V2) -> Option<(V2, V2)> {
    let cells = &corridor.cells;
    if cells.len() <= current + 1 {
        return None;
    }
    let mid = |k: usize| {
        let m = cells[k].mid();
        (m[0], m[1])
    };
    let unit = |v: V2| {
        let l2 = v.0 * v.0 + v.1 * v.1;
        if l2 < 1e-12 { (1.0, 0.0) } else { (v.0 / l2.sqrt(), v.1 / l2.sqrt()) }
    };
    let m1 = mid(current + 1);
    let m0 = mid(current);
    let b = (m0.0 - m1.0, m0.1 - m1.1);
    let (f, s) = (first(&cells[current + 1]), second(&cells[current + 1]));
    let w2 = (f.0 - s.0).powi(2) + (f.1 - s.1).powi(2);
    let w = if 0.0 < w2 { w2.sqrt() } else { 0.0 };
    let k = (w * 0.5 * 0.70710677 - 1.5).max(0.0);
    let lb2 = b.1 * b.1 + b.0 * b.0;
    let inv = if 0.0 < lb2 { 1.0 / lb2.sqrt() } else { 0.0 };
    let u = (b.1 * inv, -b.0 * inv);
    // FUN_00239EA8: the closest point to p on a → a + d.
    let a = (m1.0 - k * u.0, m1.1 - k * u.1);
    let d = (2.0 * k * u.0, 2.0 * k * u.1);
    let r = (a.0 - p.0, a.1 - p.1);
    let num = -(d.0 * r.0 + d.1 * r.1);
    let rest = (d.0 * d.0 + d.1 * d.1) - num;
    let q = if num <= 1e-6 {
        r
    } else if 1e-6 < rest {
        let t = num / (num + rest);
        (r.0 + d.0 * t, r.1 + d.1 * t)
    } else {
        (r.0 + d.0, r.1 + d.1)
    };
    let point = (q.0 + p.0, q.1 + p.1);
    let dir = if cells.len() - current < 3 {
        let ub = unit(b);
        (-ub.0, -ub.1)
    } else {
        let m2 = mid(current + 2);
        unit((m2.0 - m1.0, m2.1 - m1.1))
    };
    Some((point, (dir.0 * 0.45, dir.1 * 0.45)))
}

/// FUN_005AFD10: the funnel from the car's midline cross point, then vt+0x78 (FUN_005AFE98) from that funnel's
/// corner point (unsnapped): the second corner beyond.
pub fn beyond_next_corner(corridor: &crate::corridor::Corridor, p: V2) -> Option<Beyond> {
    let c = corridor.centre_at([p.0, p.1])?;
    let (corner, _) = funnel(&corridor.cells, (c[0], c[1]));
    beyond_corner(corridor, corner?.point, false)
}

/// The corridor's turn state from vt+0x0C (FUN_005AEF20 → FUN_005A9B88): +0x385 set each call; +0x386 once the
/// funnel from the car gave a corner (kind 1..4); +0x388 = +0x387 xor whether that corner is on the turn's side
/// (kinds 1 / 3 when +0x387, else 2 / 4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurnState {
    pub seen: bool,
    pub turn: bool,
    /// The spline's +0xE8 (x / z): the cross point's edge, written by FUN_005AA570 only when it finds one, so it
    /// keeps the last found value; zeroed (FUN_005B3F18) by the spline's construction and its reset vt+0x0C, which
    /// the nav reset FUN_00408F28 runs on each new waypoint list (FUN_00408FE0) and on re-arming (FUN_003FA048) —
    /// the lifetime of this state.
    pub cross_edge: V2,
}

impl TurnState {
    pub fn update(&mut self, cells: &[crate::corridor::Cell], frame: &crate::corridor::Frame, pos: V2) {
        let kind = match funnel(cells, pos) {
            (Some(c), _) => c.kind,
            (None, Some((_, k, _))) => k,
            _ => 0,
        };
        let mut hit = false;
        if kind != 0 && kind != 5 {
            self.seen = true;
            hit = if frame.flipped { kind == 1 || kind == 3 } else { kind == 2 || kind == 4 };
        }
        self.turn = frame.flipped != hit;
    }
}

/// FUN_005B36F0 as the target-arc test sees it: none only for the degenerate case (|q| < 1e−6); without a positive
/// root the outputs stay as the caller set them (zeros).
fn twin_circles_or_zero(a: V2, u: V2, b: V2, v: V2) -> Option<(V2, f32, V2)> {
    let c = -u.1 * v.0 + u.0 * v.1;
    let g = (u.0 * v.0 + u.1 * v.1) - 1.0;
    if ((c * c + g * g) - 4.0).abs() < 1e-6 {
        return None;
    }
    Some(twin_circles(a, u, b, v).unwrap_or(((0.0, 0.0), 0.0, (0.0, 0.0))))
}

/// One candidate arc of the target-arc test: its circle's centre, signed radius and the point it touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub centre: V2,
    pub radius: f32,
    pub touch: V2,
}

/// The target-arc test's results: `b` → +0x7C (+0x84 / +0x80 / +0x90), `a` → +0x5F (+0x64 / +0x60 / +0x70), `d` →
/// +0xB0 (+0xB8 / +0xB4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TargetArcs {
    pub b: Option<Arc>,
    pub a: Option<Arc>,
    pub d: Option<Arc>,
}

/// Corridor vt+0x70 (FUN_005AF020): the arcs through the coming bend. Nothing until the turn state has been seen
/// (+0x386). With t = +0x388, the inner side flips +0x389 when +0x387 ≠ t:
/// 1. From the corner beyond the next (FUN_005AFD10) on the inner side's opposite: the twin circles (FUN_005B36F0)
///    from the car along its side normal ((−dir.z, dir.x) with t, else (dir.z, −dir.x)) to that edge point along
///    the direction toward the point beyond; kept when the touching point lies ahead: arc 1 (curvature ±1/t').
/// 2. Walking the cells from the current one: arc 1 takes any tighter segment fit (FUN_005AA640, flag !t) on the
///    outer edges; when it changed (or once after step 1) arc 2 takes the tighter fits (flag t) on the inner edges
///    from the last start up to where arc 1 touches (the last segment cut there, FUN_005A9500); the walk stops when
///    arc 1's circle no longer meets the next cell's cross edge (FUN_005B25B0, 0.05).
///
/// Arc 1 is `b`; arc 2 is `a`, and also `d` when its curvature's sign is against the turn (t ? + : −).
pub fn target_arcs(corridor: &crate::corridor::Corridor, current: usize, frame: &crate::corridor::Frame, state: &TurnState, pos: V2, dir: V2) -> TargetArcs {
    let cells = &corridor.cells;
    let mut out = TargetArcs::default();
    if !state.seen {
        return out;
    }
    let t = state.turn;
    let inner = if frame.flipped != t { !frame.first_inside } else { frame.first_inside };
    let sign = if t { 1.0 } else { -1.0 };
    let outer_second = !inner;
    let edge = |k: usize, use_second: bool| if use_second { second(&cells[k]) } else { first(&cells[k]) };
    let mut k1 = (if t { -1.0 } else { 1.0 }) * f32::MAX;
    let mut k2 = sign * f32::MAX;
    let (mut c1, mut tp1) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let (mut c2, mut tp2) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let (mut found1, mut once, mut fresh, mut found2, mut stop) = (false, false, false, false, false);
    let mut start = current;
    if let Some(bc) = beyond_next_corner(corridor, pos) {
        if (bc.side != 0) != inner {
            let n = if t { (-dir.1, dir.0) } else { (dir.1, -dir.0) };
            let (ex, ez) = (bc.point.0 - bc.edge.0, bc.point.1 - bc.edge.1);
            let l2 = ex * ex + ez * ez;
            let e = if l2 < 1e-12 { (1.0, 0.0) } else { (ex / l2.sqrt(), ez / l2.sqrt()) };
            if let Some((centre, r, mid)) = twin_circles_or_zero(pos, n, bc.edge, e) {
                if 0.0 <= (mid.0 * dir.0 + mid.1 * dir.1) - (pos.0 * dir.0 + pos.1 * dir.1) {
                    found1 = true;
                    once = true;
                    fresh = true;
                    c1 = centre;
                    k1 = sign / r;
                    tp1 = mid;
                }
            }
        }
    }
    let n = cells.len();
    let mut i = current;
    while i + 1 < n {
        let next = i + 1;
        let fit = better_segment_fit(k1, edge(i, outer_second), edge(next, outer_second), pos, dir, !t);
        let mut cut_from = start;
        if fit.is_some() || once {
            once = false;
            found1 = true;
            let mut at = i;
            if let Some((f, k)) = fit {
                c1 = f.centre;
                k1 = k;
                tp1 = f.touch;
            } else if let Some(s) = corridor.nearest_segment([tp1.0, tp1.1]) {
                at = s;
            }
            if fresh && fit.is_some() {
                found2 = false;
                start = current;
                k2 = sign * f32::MAX;
                fresh = false;
                c2 = (0.0, 0.0);
                tp2 = (0.0, 0.0);
            }
            if at + 1 < n {
                let a0 = edge(at, inner);
                let a1 = edge(at + 1, inner);
                let tcut = seg_param(a0, (a1.0 - a0.0, a1.1 - a0.1), tp1);
                let mut k = start;
                while k <= at {
                    let p0 = edge(k, inner);
                    let mut p1 = edge(k + 1, inner);
                    if k == at {
                        p1 = (p0.0 + (p1.0 - p0.0) * tcut, p0.1 + (p1.1 - p0.1) * tcut);
                    }
                    if let Some((f, kk)) = better_segment_fit(k2, p0, p1, pos, dir, t) {
                        c2 = f.centre;
                        k2 = kk;
                        tp2 = f.touch;
                        found2 = true;
                    }
                    k += 1;
                }
            }
            cut_from = at;
        }
        start = cut_from;
        if found1 && !circle_meets_segment(1.0 / k1, 0.05, c1, edge(next, outer_second), edge(next, inner)) {
            stop = true;
        }
        if n - 1 <= next || stop {
            break;
        }
        i = next;
    }
    if found1 {
        out.b = Some(Arc { centre: c1, radius: 1.0 / k1, touch: tp1 });
    }
    if found2 {
        let arc = Arc { centre: c2, radius: 1.0 / k2, touch: tp2 };
        out.a = Some(arc);
        if (k2 < 0.0) != (sign < 0.0) {
            out.d = Some(arc);
        }
    }
    out
}

/// FUN_005B2580(x, a, b, y0, y1): y0 + (y1 − y0)·clamp((x − a) / (b − a), 0, 1).
pub fn lerp_clamped(x: f32, a: f32, b: f32, y0: f32, y1: f32) -> f32 {
    let t = ((x - a) / (b - a)).min(1.0).max(0.0);
    y0 + (y1 - y0) * t
}

/// FUN_005B13D0: `c` and `d` on the same side of the line a–b (the signs of both cross products equal; 0 counts as
/// positive).
pub fn same_side(a: V2, b: V2, c: V2, d: V2) -> bool {
    let s = |q: V2| -(b.1 - a.1) * (q.0 - a.0) + (b.0 - a.0) * (q.1 - a.1);
    (s(c) < 0.0) == (s(d) < 0.0)
}

/// FUN_005B14B8(p, A, B, C, D) for the cell with left points A / B and right points C / D: when `p` lies between
/// the cross lines A–C and B–D, the distance to the nearer wall (FUN_005B1618, `line_distance`), negative when `p` is
/// outside that wall (not on the side of the other wall's start point).
pub fn cell_wall_distance(p: V2, a: V2, b: V2, c: V2, d: V2) -> Option<f32> {
    if !(same_side(a, c, p, b) && same_side(b, d, p, a)) {
        return None;
    }
    let dl = line_distance(a, (b.0 - a.0, b.1 - a.1), p);
    let dr = line_distance(c, (d.0 - c.0, d.1 - c.1), p);
    let (dist, inside) = if dl < dr { (dl, same_side(a, b, p, c)) } else { (dr, same_side(c, d, p, a)) };
    Some(if inside { dist } else { -dist })
}

/// Corridor vt+0x18 (FUN_005AB230): with two or more cells from the current one, the wall distance of `p` in the
/// current cell, else (three or more) in the next; 0 when `p` is in neither.
pub fn corridor_wall_distance(cells: &[crate::corridor::Cell], current: usize, p: V2) -> f32 {
    let v = |q: [f32; 2]| (q[0], q[1]);
    let left = cells.len().saturating_sub(current);
    for k in 0..2 {
        if left <= k + 1 {
            break;
        }
        let (c0, c1) = (&cells[current + k], &cells[current + k + 1]);
        if let Some(d) = cell_wall_distance(p, v(c0.left), v(c1.left), v(c0.right), v(c1.right)) {
            return d;
        }
    }
    0.0
}

/// Corridor vt+0x20 (FUN_005AB8F8): `p` and the next cell's midpoint lie on opposite sides of the line a–b.
pub fn beyond_line(cells: &[crate::corridor::Cell], current: usize, a: V2, b: V2, p: V2) -> bool {
    let m = cells[current + 1].mid();
    !same_side(a, b, p, (m[0], m[1]))
}

/// Corridor vt+0x1C (FUN_005AB530): the unit direction back into the corridor for `p` past the current cell's left or
/// right wall line (the left wins), None past neither.
pub fn corridor_inward(cells: &[crate::corridor::Cell], current: usize, p: V2) -> Option<V2> {
    if cells.len() <= current + 1 {
        return None;
    }
    let v = |q: [f32; 2]| (q[0], q[1]);
    let (c0, c1) = (&cells[current], &cells[current + 1]);
    let (a, b) = if beyond_line(cells, current, v(c0.left), v(c1.left), p) {
        (v(c0.left), v(c1.left))
    } else if beyond_line(cells, current, v(c0.right), v(c1.right), p) {
        (v(c0.right), v(c1.right))
    } else {
        return None;
    };
    let n = (b.1 - a.1, a.0 - b.0);
    let l = (n.0 * n.0 + n.1 * n.1).sqrt();
    let k = if 0.0 < l { 1.0 / l } else { 0.0 };
    let n = (n.0 * k, n.1 * k);
    // Turned toward the middle of the next cell's edge.
    let m = c1.mid();
    Some(if n.0 * m[0] + n.1 * m[1] < n.0 * p.0 + n.1 * p.1 { (-n.0, -n.1) } else { n })
}

/// FUN_003FB6F8 (path vt+0x4C): the acceleration back into the corridor on a chasing car at `p` with velocity `vel`
/// and the wall distance `wall` (path +0x30), over a frame of `dt`. Above 5 m/s (DAT_00618AFC, the 3-D speed) and up
/// to 4 m (DAT_00618B04) outside the wall, moving outward at more than 2 m/s.
pub fn wall_push(cells: &[crate::corridor::Cell], current: usize, p: V2, vel: glam::Vec3, wall: f32, dt: f32) -> Option<glam::Vec3> {
    let out = -wall;
    if vel.length() <= 5.0 || out <= 0.0 || 4.0 < out {
        return None;
    }
    let n = corridor_inward(cells, current, p)?;
    let excess = -(vel.x * n.0 + vel.z * n.1) - 2.0;
    if excess <= 0.0 {
        return None;
    }
    // 1 g at the wall to 12 g (DAT_00618B08) at 4 m, at most three quarters of the excess in one frame.
    let a = lerp_clamped(out, 0.0, 4.0, 9.8, 12.0 * 9.8).min(excess * 0.75 / dt);
    Some(glam::Vec3::new(n.0 * a, 0.0, n.1 * a))
}

/// Corridor vt+0x58 (FUN_005AD5F8(d, c, speed)): r = min(speed, 100)·42/100 + 8; with c > 0.2, 5000; with 0 < c,
/// r / (0.21 − c) / 5. Divided by clamp(d / 3, 0.1, 1) for d ≥ 0, else by lerp(0.1, 0.01) over d / 0.65 from 0 to
/// −1; at most 5000.
pub fn wall_radius(d: f32, c: f32, speed: f32) -> f32 {
    let mut r = speed.min(100.0) * 42.0 / 100.0 + 8.0;
    if 0.2 < c {
        r = 5000.0;
    } else if 0.0 < c {
        r = r / (0.21 - c) / 5.0;
    }
    let f = if 0.0 <= d { (d / 3.0).min(1.0).max(0.1) } else { lerp_clamped(d / 0.65, 0.0, -1.0, 0.1, 0.01) };
    (r / f).min(5000.0)
}

/// Corridor vt+0x50 (FUN_005AC8F0(speed, corridor, &r, &near_first, &near_second, pos, dir)): which wall the car is
/// close to and a radius away from it. The walls (P the first edge pair unless +0x389) run from the next cell's edge
/// point back through the current one, doubled (2·current − next); d_q / d_p are the car's distances to their lines
/// (FUN_0023A340), and the car is past a wall when it and the next cell's midpoint lie on opposite sides (vt+0x20).
/// Past neither: the wall within 0.65 (Q first) counts with its distance negated; past both or one: that one (Q's
/// distance wins). The radius vt+0x58(d, c, speed), c = (+0x398) n · dir (negated for the P wall), signed by the
/// turn side (−1, +1 with +0x387; negated for the Q wall): none when c > 0.17; when the car heads along the leg
/// (−b · dir > 0, b = +0x3B0) and c ≥ −0.7071 the sign flips.
pub fn wall_distance_radius(cells: &[crate::corridor::Cell], current: usize, frame: &crate::corridor::Frame, pos: V2, dir: V2, speed: f32) -> (Option<f32>, bool, bool) {
    let side = frame.first_inside;
    let (c0, c1) = (&cells[current], &cells[current + 1]);
    let pick = |c: &crate::corridor::Cell, use_second: bool| if use_second { second(c) } else { first(c) };
    // pfVar7 / pfVar9: the side-flagged edges (second when +0x389), pfVar6 / pfVar8 the others.
    let (p_cur, q_cur) = (pick(c0, side), pick(c0, !side));
    let (p_next, q_next) = (pick(c1, side), pick(c1, !side));
    let p_back = (2.0 * p_cur.0 - p_next.0, 2.0 * p_cur.1 - p_next.1);
    let q_back = (2.0 * q_cur.0 - q_next.0, 2.0 * q_cur.1 - q_next.1);
    let mut dq = line_distance(q_next, (q_back.0 - q_next.0, q_back.1 - q_next.1), pos);
    let mut dp = line_distance(p_next, (p_back.0 - p_next.0, p_back.1 - p_next.1), pos);
    let mut past_p = beyond_line(cells, current, p_back, p_next, pos);
    let mut past_q = beyond_line(cells, current, q_back, q_next, pos);
    if !past_p && !past_q {
        if dq < 0.65 {
            past_q = true;
            dq = -dq;
        } else if dp < 0.65 {
            past_p = true;
            dp = -dp;
        } else {
            return (None, false, false);
        }
    }
    let mut d = 0.0;
    if past_p {
        d = dp;
    }
    if past_q {
        d = dq;
    }
    let mut s = if frame.flipped { 1.0 } else { -1.0 };
    if past_p {
        s = -s;
    }
    let mut c = frame.side[0] * dir.0 + frame.side[1] * dir.1;
    if !past_q {
        c = -c;
    }
    let along = -(dir.0 * frame.back_dir[0] + dir.1 * frame.back_dir[1]);
    let r = wall_radius(d, c, speed);
    if 0.17 < c {
        return (Some(r), false, false);
    }
    let r = if along <= 0.0 { if c < -0.707_106_77 { r * s } else { -r * s } } else { r * s };
    (Some(r), past_p, past_q)
}

/// A circle from the side tests: its centre and signed radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SideFit {
    pub centre: V2,
    pub radius: f32,
}

/// Corridor vt+0x4C (FUN_005AC1A0(speed, corridor, &a, …, &b, …, pos, dir, extend)): the circles that keep the car
/// off each wall of the current leg, with at least three cells left. S is the +0x389-flagged edge (second when set),
/// O the other; S0 / S1 / S2 and O0 / O1 / O2 the current and next two cells' points, the walls running from 2·X0 − X1
/// to X1.
/// 1. vt+0x50 (the wall-distance radius r and which walls the car is near or past); with either, the point pos +
///    r·(−dir.z, dir.x).
/// 2. b: the wall fit (FUN_005B19D0, hit required, side = !+0x387) on the O wall; failing that, past O: r and that
///    point. a: likewise on the S wall (side = +0x387), past S.
/// 3. With `extend` and not past O: a tighter segment fit (FUN_005AA640) on O1 → O2 for b, flag = (O0–O1 has pos
///    and S1 on the same side) xor +0x389, starting from b's curvature or ∓max (−1 · −s_b · max). Not past S: the
///    same on S1 → S2 for a (flag = same side of S0–S1 for pos and O1, xor !+0x389).
/// 4. a is dropped when its sign differs from s_a = (+0x389 ? −1 : 1), b when its differs from s_b = −s_a; with both
///    left, the one with the smaller |radius| is kept (b dropped when |a| < |b|, else a).
pub fn side_fits(cells: &[crate::corridor::Cell], current: usize, frame: &crate::corridor::Frame, pos: V2, dir: V2, speed: f32, extend: bool) -> (Option<SideFit>, Option<SideFit>) {
    if cells.len().saturating_sub(current) <= 2 {
        return (None, None);
    }
    let flag = frame.first_inside;
    let pick = |k: usize, s_edge: bool| if s_edge == flag { second(&cells[k]) } else { first(&cells[k]) };
    // pick(k, true): the S edge (second when +0x389), pick(k, false): O.
    let (s0, s1, s2) = (pick(current, true), pick(current + 1, true), pick(current + 2, true));
    let (o0, o1, o2) = (pick(current, false), pick(current + 1, false), pick(current + 2, false));
    let es = (2.0 * s0.0 - s1.0, 2.0 * s0.1 - s1.1);
    let eo = (2.0 * o0.0 - o1.0, 2.0 * o0.1 - o1.1);
    let (r50, past_s, past_o) = wall_distance_radius(cells, current, frame, pos, dir, speed);
    let near = r50.filter(|_| past_s || past_o).map(|r| (r, (pos.0 + r * -dir.1, pos.1 + r * dir.0)));
    let mut b = wall_fit(eo, o1, pos, dir, !frame.flipped, true).map(|f| SideFit { centre: f.centre, radius: f.radius });
    if b.is_none() && past_o {
        b = near.map(|(r, c)| SideFit { centre: c, radius: r });
    }
    let mut a = wall_fit(es, s1, pos, dir, frame.flipped, true).map(|f| SideFit { centre: f.centre, radius: f.radius });
    if a.is_none() && past_s {
        a = near.map(|(r, c)| SideFit { centre: c, radius: r });
    }
    let sa = if flag { -1.0 } else { 1.0 };
    let sb = -sa;
    if !past_o && extend {
        let f = same_side(o0, o1, pos, s1) != flag;
        let start = b.map_or(-sb * f32::MAX, |x| 1.0 / x.radius);
        if let Some((fit, k)) = better_segment_fit(start, o1, o2, pos, dir, f) {
            b = Some(SideFit { centre: fit.centre, radius: 1.0 / k });
        }
    }
    if !past_s {
        let f = same_side(s0, s1, pos, o1) == flag;
        let start = a.map_or(-sa * f32::MAX, |x| 1.0 / x.radius);
        if let Some((fit, k)) = better_segment_fit(start, s1, s2, pos, dir, f) {
            a = Some(SideFit { centre: fit.centre, radius: 1.0 / k });
        }
    }
    if a.is_some_and(|x| (x.radius < 0.0) != (sa < 0.0)) {
        a = None;
    }
    if b.is_some_and(|x| (x.radius < 0.0) != (sb < 0.0)) {
        b = None;
    }
    if let (Some(x), Some(y)) = (a, b) {
        if x.radius.abs() < y.radius.abs() {
            b = None;
        } else {
            a = None;
        }
    }
    (a, b)
}

/// Corridor vt+0x60 (FUN_005AF8A0(corridor, &radius, &centre, pos, dir, through, point)), S the +0x389-flagged edge:
/// - without `through`: the circle through the next cell's S point tangent to the heading (FUN_005B2BE0, ahead
///   only);
/// - with it: from cell i = max(the segment nearest `point` (FUN_005A9260), current) and t = `point`'s position along
///   it (FUN_005A93F8), the S edge points of cells current..=i (at most 12, FUN_005ADF28) and one more toward cell
///   i + 1's at t; the tightest segment fit along that line (FUN_005AA7F8 → FUN_005AA640, flag +0x387, from
///   ∓max: −1 · (+0x387 ? −1 : 1) · max).
///
/// Returns the circle (centre, signed radius) when found (the plan's +0x5F, +0x60 and +0x64).
pub fn next_edge_arc(corridor: &crate::corridor::Corridor, current: usize, frame: &crate::corridor::Frame, pos: V2, dir: V2, through: Option<V2>) -> Option<SideFit> {
    let cells = &corridor.cells;
    let s_edge = |k: usize| if frame.first_inside { second(&cells[k]) } else { first(&cells[k]) };
    let Some(point) = through else {
        if cells.len() <= current + 1 {
            return None;
        }
        return circle_through(s_edge(current + 1), pos, dir, true).map(|(c, r)| SideFit { centre: c, radius: r });
    };
    let i = corridor.nearest_segment([point.0, point.1]).map_or(current, |k| k.max(current));
    let t = corridor.along(i, [point.0, point.1]);
    let mut pts: Vec<V2> = (current..=i).take(12).map(s_edge).collect();
    if pts.len() < 12 && i + 1 < cells.len() {
        if let Some(&prev) = pts.last() {
            let q = s_edge(i + 1);
            pts.push((prev.0 + (q.0 - prev.0) * t, prev.1 + (q.1 - prev.1) * t));
        }
    }
    let s = if frame.flipped { -1.0 } else { 1.0 };
    let mut best = -s * f32::MAX;
    let mut found = None;
    for w in pts.windows(2) {
        if let Some((fit, k)) = better_segment_fit(best, w[0], w[1], pos, dir, frame.flipped) {
            best = k;
            found = Some(fit.centre);
        }
    }
    found.map(|c| SideFit { centre: c, radius: 1.0 / best })
}

/// Corridor vt+0x5C (FUN_005AD728(corridor, &radius, &centre, &touch, pos, dir)), O the edge without the +0x389
/// flag, S the flagged one, A = O(current + 1): the circle around the coming bend on the O side.
/// 1. When pos lies on the turn's side of A → O(current + 2) (left of it xor !+0x387): the wall fit (FUN_005B19D0, hit
///    required, side !+0x387) on the wall from 3·A − 2·O2 to O2; its outputs stay even when it fails.
/// 2. Then for the next legs j = 1 .. min(cells left − 2, 5) − 1 (Q = O(current + j + 1), P = O(current + j + 2)):
///    - pos on the other side of Q → P (left xor +0x387 false): only for j = 1, with the turn after not the same way
///      (+0x390 clear) and |+0x394| < 0.7, the wall fit on 3·A − 2·S2 → S2 replaces the radius and centre;
///    - otherwise the wall fit on Q → 3·P − 2·Q: taken when nothing was found yet; else, when tighter than the
///      found one, blended in by w = clamp((150 − |A − Q|) / 100, 0, 1) (the curvature and the touch point); the
///      centre becomes pos + radius · (−dir.z, dir.x).
///
/// Returns the found flag (the plan's +0x7C) and the circle (+0x80 / +0x84 / +0x90).
pub fn bend_circle(cells: &[crate::corridor::Cell], current: usize, frame: &crate::corridor::Frame, pos: V2, dir: V2) -> (bool, Arc) {
    let o_edge = |k: usize| if frame.first_inside { first(&cells[k]) } else { second(&cells[k]) };
    let s_edge = |k: usize| if frame.first_inside { second(&cells[k]) } else { first(&cells[k]) };
    let mut arc = Arc { centre: (0.0, 0.0), radius: 0.0, touch: (0.0, 0.0) };
    if cells.len() <= current + 2 {
        return (false, arc);
    }
    let a = o_edge(current + 1);
    let (s2, o2) = (s_edge(current + 2), o_edge(current + 2));
    let three = |p: V2, q: V2| (3.0 * p.0 - 2.0 * q.0, 3.0 * p.1 - 2.0 * q.1);
    let mut found = false;
    if left_of(a, o2, pos) == frame.flipped {
        let (fit, left) = wall_fit_left(three(a, o2), o2, pos, dir, !frame.flipped, true);
        found = fit.is_some();
        if let Some(f) = left {
            arc = Arc { centre: f.centre, radius: f.radius, touch: f.touch };
        }
    }
    let legs = (cells.len() - current).saturating_sub(2).min(5);
    if legs < 2 {
        return (found, arc);
    }
    let nl = {
        let (x, z) = (-dir.1, dir.0);
        let l = (x * x + z * z).sqrt();
        if 0.0 < l { (x / l, z / l) } else { (0.0, 0.0) }
    };
    for j in 1..legs {
        let (q, p) = (o_edge(current + j + 1), o_edge(current + j + 2));
        let turn_side = left_of(q, p, pos) == frame.flipped;
        if !turn_side {
            if j == 1 && !frame.next_same && frame.next_cos.abs() < 0.7 {
                if let Some(f) = wall_fit(three(a, s2), s2, pos, dir, !frame.flipped, true) {
                    arc.radius = f.radius;
                    arc.centre = f.centre;
                }
            }
            continue;
        }
        let Some(f) = wall_fit(q, three(p, q), pos, dir, !frame.flipped, true) else { continue };
        if !found {
            arc.radius = f.radius;
            arc.touch = f.touch;
        } else {
            if arc.radius.abs() <= f.radius.abs() {
                continue;
            }
            let d = ((a.0 - q.0).powi(2) + (a.1 - q.1).powi(2)).sqrt();
            let w = ((150.0 - d) / 100.0).min(1.0).max(0.0);
            let k = 1.0 / arc.radius;
            arc.radius = 1.0 / (k + (1.0 / f.radius - k) * w);
            arc.touch = (arc.touch.0 + (f.touch.0 - arc.touch.0) * w, arc.touch.1 + (f.touch.1 - arc.touch.1) * w);
        }
        found = true;
        arc.centre = (pos.0 + arc.radius * nl.0, pos.1 + arc.radius * nl.1);
    }
    (found, arc)
}

/// The corridor seen from the car, for the strategies (the corridor's vt+0x28 .. vt+0x48 at its current cell).
pub struct NavView<'a> {
    pub corridor: &'a crate::corridor::Corridor,
    pub current: usize,
    pub frame: &'a crate::corridor::Frame,
    /// +0x388 (`TurnState::turn`).
    pub turn: bool,
    pub pos: V2,
    pub dir: V2,
    /// Spline +0x40.
    pub speed: f32,
    /// Spline +0x5D (FUN_002C31D8).
    pub two_wheel: bool,
}

impl NavView<'_> {
    fn s_edge(&self, k: usize) -> V2 {
        let c = &self.corridor.cells[k];
        if self.frame.first_inside { second(c) } else { first(c) }
    }
    fn o_edge(&self, k: usize) -> V2 {
        let c = &self.corridor.cells[k];
        if self.frame.first_inside { first(c) } else { second(c) }
    }
    /// vt+0x44: the turn sign, 1 with +0x388, else −1.
    pub fn turn_sign(&self) -> f32 {
        if self.turn { 1.0 } else { -1.0 }
    }
    /// vt+0x48: +0x388 ≠ +0x387.
    pub fn turn_against(&self) -> bool {
        self.turn != self.frame.flipped
    }
    /// vt+0x28 (FUN_005ABB08): the distance to the O wall line (O(current + 1) along O(current) − O(current + 1)).
    pub fn o_wall_distance(&self) -> f32 {
        let (a, b) = (self.o_edge(self.current), self.o_edge(self.current + 1));
        line_distance(b, (a.0 - b.0, a.1 - b.1), self.pos)
    }
    /// vt+0x2C (FUN_005ABBF8): the same for the S wall.
    pub fn s_wall_distance(&self) -> f32 {
        let (a, b) = (self.s_edge(self.current), self.s_edge(self.current + 1));
        line_distance(b, (a.0 - b.0, a.1 - b.1), self.pos)
    }
    /// vt+0x28 / vt+0x2C at another point `p`.
    fn wall_distance_at(&self, s_wall: bool, p: V2) -> f32 {
        let edge = |k| if s_wall { self.s_edge(k) } else { self.o_edge(k) };
        let (a, b) = (edge(self.current), edge(self.current + 1));
        line_distance(b, (a.0 - b.0, a.1 - b.1), p)
    }

    /// The side push (FUN_005B3D50 → corridor vt+0x7C FUN_005B0900(radius, k, 7.0, 10.0, …, push)): the goal on the
    /// arc of `radius` (FUN_005B23F0) moves along the push projected on its normal n = (−t.z, t.x) (t the tangent),
    /// unit u, length L. Inside the current cell (FUN_005A8E78), the wall distance w (vt+0x28 at the goal when it
    /// grows along u, else vt+0x2C) limits it: with a = 7, when w ≤ a + L, L becomes (w > a: w − a, the rest from
    /// f = 1; else f = w / a) d + (f − expf(logf(f) − L / a)) · a. Outside, only on cell 0 behind its start line
    /// (FUN_005A9088), it moves 0.7 · L. The new radius is the circle through the moved point tangent to the heading,
    /// ahead only (FUN_005B2BE0). None when the push has no normal part or no circle results.
    pub fn side_push(&self, radius: f32, push: V2) -> Option<f32> {
        let cells = &self.corridor.cells;
        if cells.len() < self.current + 2 {
            return None;
        }
        let (goal, t) = arc_goal(radius, self.pos, self.dir);
        let n = (-t.1, t.0);
        let a = n.0 * push.0 + n.1 * push.1;
        let v = (a * n.0, a * n.1);
        let l = (v.0 * v.0 + v.1 * v.1).sqrt();
        if l <= 1e-6 {
            return None;
        }
        let u = (v.0 / l, v.1 / l);
        let moved = if in_cell(cells, self.current, goal) {
            let w_o = self.wall_distance_at(false, goal);
            let w_s = self.wall_distance_at(true, goal);
            let w_shift = self.wall_distance_at(false, (goal.0 + u.0 * 0.01, goal.1 + u.1 * 0.01));
            let w = if w_o < w_shift { w_o } else { w_s };
            const A: f32 = 7.0;
            let mut len = l;
            if w <= A + len {
                let (d, f) = if A < w {
                    len -= w - A;
                    (w - A, 1.0)
                } else {
                    (0.0, w / A)
                };
                len = d + (f - (f.ln() - len / A).exp()) * A;
            }
            len
        } else {
            let first = |c: &crate::corridor::Cell| (c.left[0], c.left[1]);
            let second = |c: &crate::corridor::Cell| (c.right[0], c.right[1]);
            if self.current != 0 || same_side(first(&cells[0]), second(&cells[0]), first(&cells[1]), goal) {
                return None;
            }
            0.7 * l
        };
        let p = (goal.0 + u.0 * moved, goal.1 + u.1 * moved);
        circle_through(p, self.pos, self.dir, true).map(|(_, r)| r)
    }
    /// The S / O wall's normal pointing away from the given wall toward the other, · dir.
    fn away(&self, from_s: bool) -> f32 {
        let edge = |k| if from_s { self.s_edge(k) } else { self.o_edge(k) };
        let other = if from_s { self.o_edge(self.current) } else { self.s_edge(self.current) };
        let (a, b) = (edge(self.current), edge(self.current + 1));
        let (ux, uz) = (a.0 - b.0, a.1 - b.1);
        let l2 = ux * ux + uz * uz;
        let u = if l2 < 1e-12 { (1.0, 0.0) } else { (ux / l2.sqrt(), uz / l2.sqrt()) };
        let mut n = (-u.1, u.0);
        if n.0 * other.0 + n.1 * other.1 < n.0 * a.0 + n.1 * a.1 {
            n = (u.1, -u.0);
        }
        n.0 * self.dir.0 + n.1 * self.dir.1
    }
    /// vt+0x30 (FUN_005ABEB0): the heading away from the S wall.
    pub fn away_from_s(&self) -> f32 {
        self.away(true)
    }
    /// vt+0x34 (FUN_005ABCE8): the heading away from the O wall.
    pub fn away_from_o(&self) -> f32 {
        self.away(false)
    }
    /// vt+0x38 (FUN_005AC078): the distance to S(current + 1).
    pub fn to_next_s(&self) -> f32 {
        let q = self.s_edge(self.current + 1);
        ((self.pos.0 - q.0).powi(2) + (self.pos.1 - q.1).powi(2)).sqrt()
    }
    /// vt+0x3C (FUN_005AC128): half the next cell's width.
    pub fn next_half_width(&self) -> f32 {
        let c = &self.corridor.cells[self.current + 1];
        ((c.left[0] - c.right[0]).powi(2) + (c.left[1] - c.right[1]).powi(2)).sqrt() * 0.5
    }
}

/// The plan's candidate slots and what the strategies read with them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slots {
    /// +0x5F / +0x60, +0x7C / +0x80 (with its centre +0x84), +0x9C / +0xA0, +0xB0 / +0xB4, +0xC4 / +0xC8, +0xCC / +0xD0.
    pub a: Option<f32>,
    pub b: Option<f32>,
    pub b_centre: V2,
    pub c: Option<f32>,
    pub d: Option<f32>,
    pub e: Option<f32>,
    pub f: Option<f32>,
    /// +0x5E: the target arcs were found this frame.
    pub arcs: bool,
    /// +0xD4: the beyond-corner point from the car (FUN_005AA570 → vt+0x78, unsnapped): +0xDC and its edge +0xE8.
    pub cross: Option<Beyond>,
    /// +0xE8 as read by the blend: the cross edge, kept from the last frame that found it (`TurnState::cross_edge`).
    pub cross_edge: V2,
}

fn capped(radius: f32) -> Choice {
    Choice::Radius { radius, capped: true }
}

/// FUN_005B4540: the b circle blended toward a heading radius. R starts at b's radius, or — when the cross point is
/// known — at the twin circles (FUN_005B36F0) from the car (along the radial from b's centre) to the cross edge
/// point (along the cross direction) when tighter than b, held to |b| / 2.7 at most, signed against the turn.
/// h = −R · (2.4 two-wheeled, else 1.2) · ((clamp(vt+0x38, 100, 300) − 100) / 200 + 1); when the heading away from
/// the turn's wall (vt+0x30 with vt+0x48, else vt+0x34) is below 0.175, h ·= g / q, g = lerp(1.5 → 3) as it falls
/// from 0 to −0.1 or lerp(1.5 → 1) as it rises to 0.05, q = clamp(that wall's distance (vt+0x2C / vt+0x28) /
/// min(vt+0x3C / 3, 10), 0.1, 1). The curvature 1/R + (1/h − 1/R)·f, f = min(lerp(|cross edge − b centre| − |b|
/// over 0 .. 1.5), m), m = (a/b − 1) / 0.5 for a and b of one sign (else 1), negated with the arcs when b turns
/// against the turn sign, at most 1; held to a's curvature (≥ with the turn negative, ≤ positive); with c, blended
/// toward c by clamp((|c/r| − 1) / 0.5, 0, 1); d replaces it when tighter (by the turn's side); e too when f > 0.9.
pub fn blend(v: &NavView, k: &Slots) -> Choice {
    let (Some(ra), Some(rb)) = (k.a, k.b) else { return Choice::None };
    let t = if k.arcs { v.turn_sign() } else { rb };
    let neg = t <= 0.0;
    let against = v.turn_against();
    let mut r = rb;
    if let Some(cr) = k.cross {
        let (dx, dz) = (cr.point.0 - cr.edge.0, cr.point.1 - cr.edge.1);
        let l2 = dx * dx + dz * dz;
        let u = if l2 < 1e-12 { (1.0, 0.0) } else { (dx / l2.sqrt(), dz / l2.sqrt()) };
        let (vx, vz) = (v.pos.0 - k.b_centre.0, v.pos.1 - k.b_centre.1);
        let l2 = vx * vx + vz * vz;
        let w = if l2 < 1e-12 { (1.0, 0.0) } else { (vx / l2.sqrt(), vz / l2.sqrt()) };
        if let Some((_, tw, _)) = twin_circles_or_zero(v.pos, w, cr.edge, u) {
            if tw.abs() < rb.abs() {
                let ratio = rb.abs() / tw.abs();
                let s = if 0.0 < tw { 1.0 } else if tw < 0.0 { -1.0 } else { 0.0 };
                let t2 = s * rb.abs() / ratio.min(2.7);
                r = if neg { -t2 } else { t2 };
            }
        }
    }
    let kf = if v.two_wheel { 2.4 } else { 1.2 };
    let d38 = v.to_next_s().min(300.0);
    let mut h = -r * kf * ((d38.max(100.0) - 100.0) / 200.0 + 1.0);
    let c = if against { v.away_from_s() } else { v.away_from_o() };
    if c < 0.175 {
        let w = (v.next_half_width() / 3.0).min(10.0);
        let dw = if against { v.s_wall_distance() } else { v.o_wall_distance() };
        let q = (dw / w).min(1.0).max(0.1);
        let g = if c < 0.0 { lerp_clamped(c, 0.0, -0.1, 1.5, 3.0) } else { lerp_clamped(c, 0.0, 0.05, 1.5, 1.0) };
        h = h * g / q;
    }
    let mut m = 1.0;
    if (ra < 0.0) == (rb < 0.0) {
        m = (ra / rb - 1.0) / 0.5;
    }
    if k.arcs && (rb < 0.0) != (v.turn_sign() < 0.0) {
        m = -m;
    }
    let m = m.min(1.0);
    let dist = ((k.cross_edge.0 - k.b_centre.0).powi(2) + (k.cross_edge.1 - k.b_centre.1).powi(2)).sqrt();
    let f = lerp_clamped(dist - rb.abs(), 0.0, 1.5, 0.0, 1.0).min(m);
    let mut curv = 1.0 / r + (1.0 / h - 1.0 / r) * f;
    curv = if neg { curv.max(1.0 / ra) } else { curv.min(1.0 / ra) };
    let mut out = 1.0 / curv;
    if let Some(rc) = k.c {
        let kc = 1.0 / rc;
        let z = ((rc / out).abs() - 1.0) / 0.5;
        let z = z.min(1.0).max(0.0);
        out = 1.0 / (kc + (curv - kc) * z);
    }
    let mut curv2 = 1.0 / out;
    if let Some(rd) = k.d {
        if (neg && curv2 < 1.0 / rd) || (!neg && 1.0 / rd < curv2) {
            curv2 = 1.0 / rd;
            out = rd;
        }
    }
    if let Some(re) = k.e {
        if 0.9 < f {
            let ke = 1.0 / re;
            if (neg && curv2 < ke) || (!neg && ke < curv2) {
                out = re;
            }
        }
    }
    capped(out)
}

/// FUN_005B54C8 with f: c unless f has c's sign and a smaller |radius|.
fn c_or_f(rc: f32, rf: Option<f32>) -> Choice {
    match rf {
        Some(f) if (f < 0.0) == (rc < 0.0) && f.abs() < rc.abs() => capped(f),
        _ => capped(rc),
    }
}

/// `x` when f is set and |f| ≤ |x|, else x (FUN_005B4D50's labels 0x5B4EB8 / 0x5B4F30).
fn f_if_tighter(x: f32, rf: Option<f32>) -> Choice {
    match rf {
        Some(f) if f.abs() <= x.abs() => capped(f),
        _ => capped(x),
    }
}

/// FUN_005B4D50 (a, b and c found): by the order of the curvatures ka, kb, kc — the turn negative (kb ≤ 0, or the
/// turn sign with the arcs) or positive — c, or the tighter of f and c, of f and b, the blend, c-or-f (FUN_005B54C8;
/// the corridor's vt+0x40 is 0.5 ≤ 0.866), or none.
pub fn both(v: &NavView, k: &Slots) -> Choice {
    let (Some(ra), Some(rb), Some(rc)) = (k.a, k.b, k.c) else { return Choice::None };
    let (ka, kb, kc) = (1.0 / ra, 1.0 / rb, 1.0 / rc);
    let neg = if k.arcs { v.turn_sign() <= 0.0 } else { kb <= 0.0 };
    let between = |lo: f32, x: f32, hi: f32| lo <= x && x <= hi;
    if neg {
        if between(kc, kb, ka) || between(kc, ka, kb) {
            return capped(rc);
        }
        if between(ka, kc, kb) {
            return f_if_tighter(rc, k.f);
        }
        if between(ka, kb, kc) {
            return f_if_tighter(rb, k.f);
        }
        if between(kb, ka, kc) {
            return blend(v, k);
        }
        if kc < kb || ka < kc {
            return Choice::None;
        }
        c_or_f(rc, k.f)
    } else {
        if between(ka, kb, kc) || between(kb, ka, kc) {
            return capped(rc);
        }
        if between(kb, kc, ka) {
            return f_if_tighter(rc, k.f);
        }
        if between(kc, kb, ka) {
            return f_if_tighter(rb, k.f);
        }
        if between(kc, ka, kb) {
            return blend(v, k);
        }
        if kb < kc || kc < ka {
            return Choice::None;
        }
        c_or_f(rc, k.f)
    }
}

/// FUN_005B50B0 (a and b found, not c): the blend when b is tighter than a in the turn's direction; otherwise b
/// (or d when d turns the other way or tighter than b) unless f is set and tighter than b, then f.
pub fn second_choice(v: &NavView, k: &Slots) -> Choice {
    let (Some(ra), Some(rb)) = (k.a, k.b) else { return Choice::None };
    let kb = 1.0 / rb;
    let use_b = k.f.is_none_or(|f| rb.abs() < f.abs());
    let prefer_d = k.d.is_some_and(|d| (rb < 0.0) != (d < 0.0) || d.abs() < rb.abs());
    let neg = if k.arcs { v.turn_sign() <= 0.0 } else { kb <= 0.0 };
    let blended = if neg { kb < 1.0 / ra } else { 1.0 / ra < kb };
    if blended {
        blend(v, k)
    } else if use_b {
        capped(if prefer_d { k.d.unwrap() } else { rb })
    } else {
        capped(k.f.unwrap())
    }
}

/// FUN_005B1468(r, c, p, n): the circle (c, r)'s extremes along the wall normal n from p: (n·(c − p) + r,
/// n·(c − p) − r).
fn extremes(r: f32, c: V2, p: V2, n: V2) -> (f32, f32) {
    let d = n.0 * (c.0 - p.0) + n.1 * (c.1 - p.1);
    (d + r, d - r)
}

/// Corridor vt+0x68 (FUN_005AE738) then vt+0x64 (FUN_005AE150(22.4, …)): when the car faces backwards along the
/// leg (b · dir > 0), whether the turn-around circle goes right (negative): of the circles of radius 22.4 to either
/// side (pos ∓ 22.4·unit(−dir.z, dir.x)), the one whose extremes clear the S and O walls (normals turned against /
/// along +0x398) by more (FUN_005B1468), by the side the car heads (dir · n ≤ 0) and the leg (unit normal · b).
pub fn wall_side_sign(v: &NavView) -> Option<bool> {
    let f = v.frame;
    let (bx, bz) = (f.back_dir[0], f.back_dir[1]);
    if bx * v.dir.0 + bz * v.dir.1 <= 0.0 {
        return None;
    }
    let r = 22.4f32;
    let (s0, s1) = (v.s_edge(v.current), v.s_edge(v.current + 1));
    let (o0, o1) = (v.o_edge(v.current), v.o_edge(v.current + 1));
    let nl = {
        let (x, z) = (-v.dir.1, v.dir.0);
        let l = (x * x + z * z).sqrt();
        if 0.0 < l { (x / l, z / l) } else { (0.0, 0.0) }
    };
    let cm = (v.pos.0 - r * nl.0, v.pos.1 - r * nl.1);
    let cp = (v.pos.0 + r * nl.0, v.pos.1 + r * nl.1);
    let unit = |x: f32, z: f32| {
        let l2 = x * x + z * z;
        let k = if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
        (x * k, z * k)
    };
    let mut ws = unit(-(s1.1 - s0.1), s1.0 - s0.0);
    if 0.0 < ws.0 * f.side[0] + ws.1 * f.side[1] {
        ws = (-ws.0, -ws.1);
    }
    let (s_m_hi, s_m_lo) = extremes(r, cm, s0, ws);
    let (s_p_hi, s_p_lo) = extremes(r, cp, s0, ws);
    let mut wo = unit(-(o1.1 - o0.1), o1.0 - o0.0);
    if wo.0 * f.side[0] + wo.1 * f.side[1] < 0.0 {
        wo = (-wo.0, -wo.1);
    }
    let (o_m_hi, o_m_lo) = extremes(r, cm, o0, wo);
    let (o_p_hi, o_p_lo) = extremes(r, cp, o0, wo);
    let toward = v.dir.0 * f.side[0] + v.dir.1 * f.side[1] <= 0.0;
    let (plus, minus);
    if 0.0 <= nl.0 * bx + nl.1 * bz {
        plus = s_p_lo.min(s_p_hi).min(o_p_hi).min(o_p_lo);
        minus = if toward { o_m_hi.min(o_m_lo) } else { s_m_hi.min(s_m_lo) };
    } else {
        let (mut x8c, x90) = (s_m_lo, s_m_hi);
        if toward {
            plus = o_p_hi.min(o_p_lo);
            let pick = if x8c <= x90 { o_m_hi < x8c } else { x8c = x90; o_m_hi < x90 };
            if pick {
                x8c = o_m_hi;
            }
        } else {
            plus = s_p_hi.min(s_p_lo);
            let pick = if x90 < x8c { x8c = x90; o_m_hi < x90 } else { o_m_hi < x8c };
            if pick {
                x8c = o_m_hi;
            }
        }
        minus = x8c.min(o_m_lo);
    }
    Some(plus < minus)
}

/// The plan's goal: the chosen signed radius (after the speed cap when asked), the goal on its arc and the tangent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub radius: f32,
    pub point: V2,
    pub tangent: V2,
}

/// The spline's plan (vt+0x18, FUN_005B55F8) for one frame: the turn state (vt+0x0C), then with three or more cells
/// left (vt+0x8C) the candidates — the cross point (FUN_005AA570), the wall bounds (vt+0x54: e, f), the target arcs
/// (vt+0x70: a, b, d and +0x5E). With the arcs, a whose touching point is within 1.5 m of the car is dropped; with a
/// and b both found, c is the side fit (vt+0x4C without extending) that turns with the turn sign (a's, else b's).
/// Otherwise (no arcs, a or b missing) +0x5E clears and the second set fills the slots: the side fits extended (d, c),
/// the bend circle (vt+0x5C: b) and the next-edge arc through b's touching point (vt+0x60: a). Then the strategy
/// (FUN_005B5DC0) and the goal (vt+0x28, FUN_0040A0C0). The look-ahead distances (+0x1C / +0x20) are not ported.
pub fn plan(v: &NavView, state: &mut TurnState) -> Option<Goal> {
    let cells = &v.corridor.cells;
    if cells.len() < v.current + 2 {
        return None;
    }
    state.update(cells, v.frame, v.pos);
    // The queries by the turn side read the corridor's +0x388 this update has just written.
    let v = &NavView { turn: state.turn, ..*v };
    if cells.len() - v.current < 3 {
        return None;
    }
    let cross = beyond_corner(v.corridor, v.pos, false);
    if let Some(cr) = cross {
        state.cross_edge = cr.edge;
    }
    let mut k = Slots { cross, cross_edge: state.cross_edge, ..Default::default() };
    let (f, e) = wall_bounds(cells, v.current, v.frame, v.pos, v.dir, WALL_K);
    k.f = f;
    k.e = e;
    let arcs = target_arcs(v.corridor, v.current, v.frame, state, v.pos, v.dir);
    let mut use_arcs = state.seen;
    if use_arcs {
        let a = arcs.a.filter(|a| 2.25 <= (a.touch.0 - v.pos.0).powi(2) + (a.touch.1 - v.pos.1).powi(2));
        match (a, arcs.b) {
            (Some(a), Some(b)) => {
                k.arcs = true;
                k.a = Some(a.radius);
                k.b = Some(b.radius);
                k.b_centre = b.centre;
                k.d = arcs.d.map(|d| d.radius);
                let (sa, sb) = side_fits(cells, v.current, v.frame, v.pos, v.dir, v.speed, false);
                let ts = v.turn_sign();
                k.c = match (sa, sb) {
                    (Some(x), _) if (x.radius < 0.0) == (ts < 0.0) => Some(x.radius),
                    (_, Some(y)) if (y.radius < 0.0) == (ts < 0.0) => Some(y.radius),
                    _ => None,
                };
            }
            _ => use_arcs = false,
        }
    }
    if !use_arcs {
        k.arcs = false;
        let (sa, sb) = side_fits(cells, v.current, v.frame, v.pos, v.dir, v.speed, true);
        k.d = sa.map(|x| x.radius);
        k.c = sb.map(|x| x.radius);
        let (found, bc) = bend_circle(cells, v.current, v.frame, v.pos, v.dir);
        k.b = found.then_some(bc.radius);
        k.b_centre = bc.centre;
        k.a = next_edge_arc(v.corridor, v.current, v.frame, v.pos, v.dir, found.then_some(bc.touch)).map(|x| x.radius);
    }
    let cand = Candidates { a: k.a, b: k.b, c: k.c, d: k.d, e: k.e, f: k.f };
    let choice = match choose(&cand) {
        Choice::Both => both(v, &k),
        Choice::Second => second_choice(v, &k),
        Choice::Wall => match wall_side_sign(v) {
            Some(neg) => wall_turn(neg),
            None => wall_fallback(&cand),
        },
        c => c,
    };
    let Choice::Radius { radius, capped } = choice else { return None };
    let radius = if capped { capped_radius(radius, v.speed) } else { radius };
    let (point, tangent) = arc_goal(radius, v.pos, v.dir);
    Some(Goal { radius, point, tangent })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_push_bends_the_arc_away() {
        use crate::corridor::{Cell, Corridor};
        // A straight corridor 20 wide along +z; the car at the centre heading +z with a straight plan.
        let cells: Vec<Cell> = (0..4).map(|k| Cell { left: [-10.0, k as f32 * 20.0], right: [10.0, k as f32 * 20.0] }).collect();
        let corridor = Corridor { cells, ..Default::default() };
        let frame = crate::corridor::Frame::at(&corridor.cells, 0);
        let v = NavView { corridor: &corridor, current: 0, frame: &frame, turn: false, pos: (0.0, 1.0), dir: (0.0, 1.0), speed: 20.0, two_wheel: false };
        // A push toward −x: the goal (18 m ahead on a wide arc) moves to −x, so the new radius bends that way.
        let r = v.side_push(10000.0, (-1.0, 0.0)).expect("a radius");
        let (g, _) = arc_goal(r, v.pos, v.dir);
        assert!(g.0 < -0.1, "{r} {g:?}");
        // A push along the heading has (almost) no normal part: the arc stays nearly straight.
        assert!(v.side_push(10000.0, (0.0, 1.0)).is_none_or(|r| 5000.0 < r.abs()));
    }

    #[test]
    fn second_start_beyond_the_corner() {
        use crate::corridor::{Cell, Corridor};
        // North along +z (x −5..5, the first edge at +x) from z = −80 to 40, a diagonal cell across the turn, then
        // east along +x (z 55..65): the inside corner is the first edge's (5, 55).
        let mut cells: Vec<Cell> = (0..7).map(|k| Cell { left: [5.0, k as f32 * 20.0 - 80.0], right: [-5.0, k as f32 * 20.0 - 80.0] }).collect();
        cells.push(Cell { left: [5.0, 55.0], right: [-5.0, 65.0] });
        cells.extend((1..5).map(|k| Cell { left: [5.0 + k as f32 * 20.0, 55.0], right: [5.0 + k as f32 * 20.0, 65.0] }));
        let corridor = Corridor { cells, ..Default::default() };
        let b = beyond_corner(&corridor, (0.0, -79.0), true).expect("a corner");
        assert_eq!((b.edge, b.side), ((5.0, 55.0), 0));
        let (p, d, c) = second_start(&corridor, (0.0, -79.0)).expect("a start");
        // The edge point moved 0.5 toward the cell's other edge point; the direction is halfway round the corner.
        assert!((((p.0 - 5.0).powi(2) + (p.1 - 55.0).powi(2)).sqrt() - 0.5).abs() < 1e-4, "{p:?}");
        assert!((d.0 * d.0 + d.1 * d.1 - 1.0).abs() < 1e-4 && 0.3 < d.0 && 0.3 < d.1, "{d:?}");
        assert!(0 < c && c < corridor.cells.len() - 1);
    }

    #[test]
    fn fallback_goal_on_the_next_cross_line() {
        use crate::corridor::{Cell, Corridor};
        // Cells 10 wide along +z every 20 m: the next cross line is z = 20, x within ±(5 · 0.7071 − 1.5).
        let cells: Vec<Cell> = (0..4).map(|k| Cell { left: [5.0, k as f32 * 20.0], right: [-5.0, k as f32 * 20.0] }).collect();
        let corridor = Corridor { cells, ..Default::default() };
        let (p, d) = fallback_goal(&corridor, 0, (1.0, 3.0)).expect("a goal");
        assert!((p.0 - 1.0).abs() < 1e-4 && (p.1 - 20.0).abs() < 1e-4, "{p:?}");
        assert!((d.0).abs() < 1e-6 && (d.1 - 0.45).abs() < 1e-6, "{d:?}");
        let k = 5.0 * 0.70710677 - 1.5;
        let (p, _) = fallback_goal(&corridor, 0, (4.5, 3.0)).unwrap();
        assert!((p.0.abs() - k).abs() < 1e-4, "{p:?}");
        // Two cells from the current: forward, −unit(b).
        let (_, d) = fallback_goal(&corridor, 2, (0.0, 41.0)).unwrap();
        assert!((d.1 - 0.45).abs() < 1e-6, "{d:?}");
        assert!(fallback_goal(&corridor, 3, (0.0, 61.0)).is_none());
    }

    #[test]
    fn push_off_the_wall() {
        use crate::corridor::Cell;
        let cell = |z: f32| Cell { left: [-5.0, z], right: [5.0, z] };
        let cells = [cell(0.0), cell(20.0), cell(40.0)];
        assert_eq!(corridor_inward(&cells, 0, (0.0, 10.0)), None);
        assert_eq!(corridor_inward(&cells, 0, (7.0, 10.0)), Some((-1.0, 0.0)));
        assert_eq!(corridor_inward(&cells, 0, (-7.0, 10.0)), Some((1.0, 0.0)));
        // 2 m outside, 10 m/s outward: halfway from 1 g to 12 g, 63.7 m/s².
        let v = glam::Vec3::new(10.0, 0.0, 10.0);
        let wall = corridor_wall_distance(&cells, 0, (7.0, 10.0));
        let a = wall_push(&cells, 0, (7.0, 10.0), v, wall, 1.0 / 60.0).unwrap();
        assert!((a.x + 6.5 * 9.8).abs() < 1e-3 && a.z == 0.0, "{a:?}");
        // Barely over the 2 m/s: three quarters of the excess.
        let a = wall_push(&cells, 0, (7.0, 10.0), glam::Vec3::new(2.4, 0.0, 10.0), wall, 1.0 / 60.0).unwrap();
        assert!((a.x + 0.4 * 0.75 * 60.0).abs() < 1e-3, "{a:?}");
        // Inside, going back in, slow or too far out: nothing.
        assert!(wall_push(&cells, 0, (3.0, 10.0), v, 2.0, 1.0 / 60.0).is_none());
        assert!(wall_push(&cells, 0, (7.0, 10.0), -v, wall, 1.0 / 60.0).is_none());
        assert!(wall_push(&cells, 0, (7.0, 10.0), v * 0.3, wall, 1.0 / 60.0).is_none());
        assert!(wall_push(&cells, 0, (9.5, 10.0), v, -4.5, 1.0 / 60.0).is_none());
    }

    #[test]
    fn wall_distance_inside_a_cell() {
        use crate::corridor::Cell;
        // A straight cell 10 wide along +z: left wall x = −5, right wall x = 5.
        let cells = [Cell { left: [-5.0, 0.0], right: [5.0, 0.0] }, Cell { left: [-5.0, 20.0], right: [5.0, 20.0] }];
        assert!((corridor_wall_distance(&cells, 0, (3.0, 10.0)) - 2.0).abs() < 1e-5);
        assert!((corridor_wall_distance(&cells, 0, (-4.0, 10.0)) - 1.0).abs() < 1e-5);
        // Beyond the cell's ends: 0.
        assert_eq!(corridor_wall_distance(&cells, 0, (0.0, 30.0)), 0.0);
        // Outside a wall (but between the cross lines): negative.
        assert!((corridor_wall_distance(&cells, 0, (7.0, 10.0)) + 2.0).abs() < 1e-5);
    }

    #[test]
    fn segments_cross_like_fun_0023d720() {
        // a: (0, −1) → (0, 1); b: (−1, 0) → (1, 0): cross at the middles.
        assert_eq!(seg_intersect((0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0), false), Some((0.5, 0.5)));
        // a × b = 0·0 − 2·2 < 0: rejected when oriented.
        assert_eq!(seg_intersect((0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0), true), None);
        assert!(seg_hit((0.0, 1.0), (0.0, -1.0), (-1.0, 0.0), (1.0, 0.0), true));
    }

    #[test]
    fn tangent_circle_touches_wall_and_heading() {
        // Car at the origin heading +x at an angle into the wall z = 10 (from (−50, 10) to (50, 10)).
        let d = (0.6f32, 0.8f32);
        let f = tangent_circle((0.0, 0.0), d, (-50.0, 10.0), (50.0, 10.0)).unwrap();
        // The centre is at |r| from the car (tangent to the heading) and |r| from the wall line.
        let r = f.radius.abs();
        assert!(((f.centre.0.powi(2) + f.centre.1.powi(2)).sqrt() - r).abs() < 1e-3);
        assert!(((10.0 - f.centre.1).abs() - r).abs() < 1e-3);
        assert!((f.touch.1 - 10.0).abs() < 1e-3);
        // Heading away from the wall: none.
        assert!(tangent_circle((0.0, 0.0), (0.0, -1.0), (-50.0, 10.0), (50.0, 10.0)).is_none());
    }

    #[test]
    fn circle_through_point_is_tangent_at_the_car() {
        let ((cx, cz), r) = circle_through((10.0, 10.0), (0.0, 0.0), (1.0, 0.0), true).unwrap();
        assert_eq!(r, 10.0);
        assert_eq!((cx, cz), (0.0, 10.0));
        assert!(circle_through((-10.0, 10.0), (0.0, 0.0), (1.0, 0.0), true).is_none());
    }

    #[test]
    fn wall_bounds_steer_into_a_bend() {
        use crate::corridor::{Cell, Frame};
        // A 10 m wide lane along +x for 20 m, then turning to +z; the car on the midline near the start heading +x.
        let c = |x: f32, z: f32, along_x: bool| if along_x { Cell { left: [x, z - 5.0], right: [x, z + 5.0] } } else { Cell { left: [x + 5.0, z], right: [x - 5.0, z] } };
        let cells = [c(0.0, 0.0, true), c(20.0, 0.0, true), c(20.0, 20.0, false), c(20.0, 40.0, false)];
        let f = Frame::at(&cells, 0);
        // Heading straight along the leg on the midline: no term applies.
        assert_eq!(wall_bounds(&cells, 0, &f, (1.0, 0.0), (1.0, 0.0), WALL_K), (None, None));
        // Angled toward the outside (−z): the heading term asks for a turn, its radius at least 150 m.
        let d = (0.8f32, -0.6f32);
        let (rf, re) = wall_bounds(&cells, 0, &f, (1.0, 0.0), d, WALL_K);
        let r = rf.or(re).expect("a bound");
        assert!(150.0 - 1e-2 <= r.abs());
        // The car's heading not along the leg: nothing.
        assert_eq!(wall_bounds(&cells, 0, &f, (1.0, 0.0), (0.0, 1.0), WALL_K), (None, None));
    }

    #[test]
    fn small_geometry_helpers() {
        assert_eq!(quadratic(-3.0, 2.0, 0.001), (2, 1.0, 2.0));
        assert_eq!(quadratic(2.0, 1.0, 0.001).0, 1);
        assert_eq!(quadratic(0.0, 1.0, 0.001).0, 0);
        assert_eq!(seg_param((0.0, 0.0), (10.0, 0.0), (5.0, 3.0)), 0.5);
        assert_eq!(seg_param((0.0, 0.0), (10.0, 0.0), (-5.0, 3.0)), 0.0);
        assert_eq!(seg_distance((0.0, 0.0), (10.0, 0.0), (5.0, 3.0)), 3.0);
        assert_eq!(seg_distance((0.0, 0.0), (10.0, 0.0), (13.0, 4.0)), 5.0);
        // A circle of radius 5 at the origin: a segment through it meets it; one inside does not.
        assert!(circle_meets_segment(5.0, 0.05, (0.0, 0.0), (-10.0, 1.0), (10.0, 1.0)));
        assert!(!circle_meets_segment(5.0, 0.05, (0.0, 0.0), (-1.0, 0.0), (1.0, 0.0)));
        assert!(!circle_meets_segment(5.0, 0.05, (0.0, 0.0), (-10.0, 9.0), (10.0, 9.0)));
        // Twin circles: a at the origin heading +z, b at (10, 0) heading −z: t = 2.5, centres 5 apart (|w| = 10,
        // u·v = −1: q = 0 + 4 − 4 → degenerate).
        assert!(twin_circles((0.0, 0.0), (0.0, 1.0), (10.0, 0.0), (0.0, -1.0)).is_none());
        // Perpendicular: a heading +x, b at (10, 10) heading +z; the centres are 2t apart.
        let (p, t, _) = twin_circles((0.0, 0.0), (1.0, 0.0), (10.0, 10.0), (0.0, 1.0)).unwrap();
        let q = (10.0, 10.0 + t);
        assert!((((q.0 - p.0) as f32).hypot(q.1 - p.1) - 2.0 * t).abs() < 1e-3);
    }

    #[test]
    fn segment_fit_uses_the_tangent_inside_the_segment() {
        let d = (0.6f32, 0.8f32);
        // The wall z = 10 from x −50 to 50, the car below it at the origin: right of a → b ((−50,10) → (50,10)).
        let (a, b) = ((-50.0, 10.0), (50.0, 10.0));
        assert!(!left_of(a, b, (0.0, 0.0)));
        let t = tangent_circle((0.0, 0.0), d, a, b).unwrap();
        // flag = true differs from left_of = false: the tangent circle (its touch within the segment).
        let f = segment_fit(a, b, (0.0, 0.0), d, true).unwrap();
        assert_eq!(f, t);
        // Kept only when it beats the best curvature: with `flag` a smaller curvature wins.
        assert!(better_segment_fit(f32::MAX, a, b, (0.0, 0.0), d, true).is_some());
        assert!(better_segment_fit(-f32::MAX, a, b, (0.0, 0.0), d, true).is_none());
    }

    #[test]
    fn angles_and_rotation() {
        assert!((angle_between((1.0, 0.0), (0.0, 1.0)) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        // u.z·v.x − u.x·v.z = 0·0 − 1·1 < 0: positive.
        assert!(0.0 < angle_signed((1.0, 0.0), (0.0, 1.0)));
        assert!(angle_signed((1.0, 0.0), (0.0, -1.0)) < 0.0);
        // Turning u by its signed angle to v gives v.
        let (u, v) = ((1.0f32, 0.0f32), (0.6f32, 0.8f32));
        let r = rotate(angle_signed(u, v), u);
        assert!((r.0 - v.0).abs() < 1e-5 && (r.1 - v.1).abs() < 1e-5);
        assert!(in_triangle((0.2, 0.2), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0)));
        assert!(!in_triangle((0.8, 0.8), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0)));
    }

    #[test]
    fn funnel_finds_the_inside_corner() {
        use crate::corridor::Cell;
        // Straight 10 m wide along +x: no corner.
        let straight: Vec<Cell> = (0..6).map(|i| Cell { left: [i as f32 * 20.0, -5.0], right: [i as f32 * 20.0, 5.0] }).collect();
        assert_eq!(funnel(&straight, (5.0, 0.0)).0, None);
        // Along +x to x = 40, then up +z: the sight line along the inside (second-edge) bound meets the outer (first)
        // edge between first(2) = (40, −5) and first(3) = (45, 20): kind 2, side 1, the edge point before it 2.
        let mut bend: Vec<Cell> = (0..3).map(|i| Cell { left: [i as f32 * 20.0, -5.0], right: [i as f32 * 20.0, 5.0] }).collect();
        bend.extend((1..4).map(|k| Cell { left: [45.0, k as f32 * 20.0], right: [35.0, k as f32 * 20.0] }));
        let (c, _) = funnel(&bend, (5.0, 0.0));
        let c = c.expect("a corner");
        assert_eq!((c.kind, c.side, c.index), (2, 1, 2));
        let t = (c.point.0 - 40.0) / 5.0;
        assert!((0.0..=1.0).contains(&t) && (c.point.1 - (-5.0 + 25.0 * t)).abs() < 1e-3, "{c:?}");
    }

    #[test]
    fn target_arcs_through_a_bend() {
        use crate::corridor::{Cell, Corridor, Frame};
        let mut cells: Vec<Cell> = (0..3).map(|i| Cell { left: [i as f32 * 20.0, -5.0], right: [i as f32 * 20.0, 5.0] }).collect();
        cells.extend((1..5).map(|k| Cell { left: [45.0, k as f32 * 20.0], right: [35.0, k as f32 * 20.0] }));
        let corridor = Corridor { cells: cells.clone(), ..Default::default() };
        let frame = Frame::at(&cells, 0);
        let mut state = TurnState::default();
        state.update(&cells, &frame, (5.0, 0.0));
        assert!(state.seen);
        // Unseen state: nothing.
        assert_eq!(target_arcs(&corridor, 0, &frame, &TurnState::default(), (5.0, 0.0), (1.0, 0.0)), TargetArcs::default());
        let arcs = target_arcs(&corridor, 0, &frame, &state, (5.0, 0.0), (1.0, 0.0));
        let b = arcs.b.expect("an arc through the bend");
        assert!(b.radius.is_finite() && b.radius != 0.0, "{arcs:?}");
    }

    #[test]
    fn wall_radius_follows_fun_005ad5f8() {
        assert_eq!(lerp_clamped(-0.5, 0.0, -1.0, 0.1, 0.01), 0.055);
        // Speed 50: 50·0.42 + 8 = 29; c ≤ 0 keeps it; d = 3 → ÷1.
        assert!((wall_radius(3.0, -0.5, 50.0) - 29.0).abs() < 1e-4);
        // d = 0.15 → ÷0.1 (the floor).
        assert!((wall_radius(0.15, -0.5, 50.0) - 290.0).abs() < 1e-3);
        // c > 0.2: 5000 (the cap).
        assert_eq!(wall_radius(3.0, 0.3, 50.0), 5000.0);
        // 0 < c: 29 / (0.21 − 0.1) / 5.
        assert!((wall_radius(3.0, 0.1, 50.0) - 29.0 / 0.11 / 5.0).abs() < 1e-3);
    }

    #[test]
    fn side_fits_keep_at_most_one_circle() {
        use crate::corridor::{Cell, Frame};
        let mut cells: Vec<Cell> = (0..3).map(|i| Cell { left: [i as f32 * 20.0, -5.0], right: [i as f32 * 20.0, 5.0] }).collect();
        cells.extend((1..4).map(|k| Cell { left: [45.0, k as f32 * 20.0], right: [35.0, k as f32 * 20.0] }));
        let frame = Frame::at(&cells, 0);
        // Heading at the +z wall from near it: some circle, never both.
        let (a, b) = side_fits(&cells, 0, &frame, (5.0, 4.0), (0.8, 0.6), 20.0, true);
        assert!(!(a.is_some() && b.is_some()));
        // Too few cells left: nothing.
        assert_eq!(side_fits(&cells, 4, &frame, (5.0, 0.0), (1.0, 0.0), 20.0, true), (None, None));
    }

    #[test]
    fn bend_circle_and_next_edge_arc_run_on_a_bend() {
        use crate::corridor::{Cell, Corridor, Frame};
        let mut cells: Vec<Cell> = (0..3).map(|i| Cell { left: [i as f32 * 20.0, -5.0], right: [i as f32 * 20.0, 5.0] }).collect();
        cells.extend((1..6).map(|k| Cell { left: [45.0, k as f32 * 20.0], right: [35.0, k as f32 * 20.0] }));
        let corridor = Corridor { cells: cells.clone(), ..Default::default() };
        let frame = Frame::at(&cells, 0);
        let (found, arc) = bend_circle(&cells, 0, &frame, (5.0, 0.0), (1.0, 0.0));
        if found {
            assert!(arc.radius.is_finite() && arc.radius != 0.0, "{arc:?}");
        }
        // Without a touch point: the circle through the next cell's S point (ahead of the car).
        let r = next_edge_arc(&corridor, 0, &frame, (5.0, 0.0), (1.0, 0.0), None);
        assert!(r.is_some());
        // With one: the tightest fit along the S edge up to it.
        let _ = next_edge_arc(&corridor, 0, &frame, (5.0, 0.0), (1.0, 0.0), Some((40.0, 20.0)));
        // Too few cells: nothing.
        assert!(!bend_circle(&cells, 6, &frame, (5.0, 0.0), (1.0, 0.0)).0);
    }

    #[test]
    fn strategies_pick_by_curvature_order() {
        use crate::corridor::{Cell, Corridor, Frame};
        let mut cells: Vec<Cell> = (0..3).map(|i| Cell { left: [i as f32 * 20.0, -5.0], right: [i as f32 * 20.0, 5.0] }).collect();
        cells.extend((1..4).map(|k| Cell { left: [45.0, k as f32 * 20.0], right: [35.0, k as f32 * 20.0] }));
        let corridor = Corridor { cells: cells.clone(), ..Default::default() };
        let frame = Frame::at(&cells, 0);
        let v = NavView { corridor: &corridor, current: 0, frame: &frame, turn: false, pos: (5.0, 0.0), dir: (1.0, 0.0), speed: 20.0, two_wheel: false };
        // Positive turn (kb > 0), ka ≤ kb ≤ kc: c.
        let k = Slots { a: Some(100.0), b: Some(50.0), c: Some(20.0), ..Default::default() };
        assert_eq!(both(&v, &k), Choice::Radius { radius: 20.0, capped: true });
        // kb ≤ kc ≤ ka: the tighter of f and c.
        let k = Slots { a: Some(10.0), b: Some(100.0), c: Some(20.0), f: Some(15.0), ..Default::default() };
        assert_eq!(both(&v, &k), Choice::Radius { radius: 15.0, capped: true });
        // second_choice: b not tighter than a: b, or f when tighter.
        let k = Slots { a: Some(10.0), b: Some(30.0), f: Some(20.0), ..Default::default() };
        assert_eq!(second_choice(&v, &k), Choice::Radius { radius: 20.0, capped: true });
        // b tighter than a: the blend gives some radius.
        let k = Slots { a: Some(100.0), b: Some(30.0), ..Default::default() };
        assert!(matches!(second_choice(&v, &k), Choice::Radius { .. }));
    }

    #[test]
    fn plan_gives_a_goal_ahead_on_a_bend() {
        use crate::corridor::{Cell, Corridor, Frame};
        let mut cells: Vec<Cell> = (0..3).map(|i| Cell { left: [i as f32 * 20.0, -5.0], right: [i as f32 * 20.0, 5.0] }).collect();
        cells.extend((1..6).map(|k| Cell { left: [45.0, k as f32 * 20.0], right: [35.0, k as f32 * 20.0] }));
        let corridor = Corridor { cells: cells.clone(), ..Default::default() };
        let frame = Frame::at(&cells, 0);
        let mut state = TurnState::default();
        let v = NavView { corridor: &corridor, current: 0, frame: &frame, turn: false, pos: (5.0, 0.0), dir: (1.0, 0.0), speed: 20.0, two_wheel: false };
        let g = plan(&v, &mut state).expect("a goal");
        // The goal lies ahead of the car within the arc's 18 m and inside the lane (40 m out it may swing wide first).
        let ahead = g.point.0 - 5.0;
        assert!(0.0 < ahead && ahead <= 18.5 && g.point.1.abs() < 5.0, "{g:?}");
    }

    #[test]
    fn radius_cap_follows_fun_0040a270() {
        assert_eq!(capped_radius(3.0, 10.0), 5.333_333_5);
        assert_eq!(capped_radius(-3.0, 20.0), -8.0);
        assert_eq!(capped_radius(30.0, 30.0), 30.0);
        assert_eq!(capped_radius(-10.0, 30.0), -16.0);
    }

    #[test]
    fn arc_goal_turns_toward_the_radius_side() {
        // Heading +x, radius +10: the centre is at (0, 10) (side (−0, 1)); the arc min(10π, 18) = 18 → θ = 1.8.
        let (g, t) = arc_goal(10.0, (0.0, 0.0), (1.0, 0.0));
        assert!((g.0 - 10.0 * 1.8f32.sin()).abs() < 1e-4);
        assert!((g.1 - 10.0 * (1.0 - 1.8f32.cos())).abs() < 1e-4);
        assert!((t.0 - 1.8f32.cos()).abs() < 1e-4 && (t.1 - 1.8f32.sin()).abs() < 1e-4);
        // A long radius goes almost straight 18 m.
        let (g, _) = arc_goal(STRAIGHT, (0.0, 0.0), (0.0, -1.0));
        assert!(g.0.abs() < 0.1 && (g.1 + 18.0).abs() < 1e-3);
    }

    #[test]
    fn choice_follows_fun_005b5dc0() {
        let k = Candidates { a: Some(1.0), b: Some(2.0), c: Some(3.0), ..Default::default() };
        assert_eq!(choose(&k), Choice::Both);
        let k = Candidates { a: Some(1.0), d: Some(-20.0), e: Some(12.0), ..Default::default() };
        assert_eq!(choose(&k), Choice::Radius { radius: 12.0, capped: true });
        // FUN_005B52A0 keeps +0xA0 unless its curvature is the smaller.
        let k = Candidates { b: Some(30.0), c: Some(-10.0), ..Default::default() };
        assert_eq!(choose(&k), Choice::Radius { radius: -10.0, capped: true });
        let k = Candidates { b: Some(12.0), c: Some(-40.0), ..Default::default() };
        assert_eq!(choose(&k), Choice::Radius { radius: 12.0, capped: true });
        let k = Candidates { a: Some(1.0), ..Default::default() };
        assert_eq!(choose(&k), Choice::Radius { radius: STRAIGHT, capped: true });
        assert_eq!(choose(&Candidates::default()), Choice::Wall);
    }

    #[test]
    fn the_plan_reads_the_turn_side_it_has_just_found() {
        use crate::corridor::{Cell, Corridor, Frame};
        // North along +z, then east along +x round the inside corner (5, 55): the plan's choice between the two target
        // arcs goes by the turn side (+0x388), which the plan itself writes first, so the caller's copy changes nothing.
        let mut cells: Vec<Cell> = (0..5).map(|k| Cell { left: [5.0, k as f32 * 20.0 - 40.0], right: [-5.0, k as f32 * 20.0 - 40.0] }).collect();
        cells.push(Cell { left: [5.0, 55.0], right: [-5.0, 65.0] });
        cells.extend((1..4).map(|k| Cell { left: [5.0 + k as f32 * 20.0, 55.0], right: [5.0 + k as f32 * 20.0, 65.0] }));
        let corridor = Corridor { cells, ..Default::default() };
        let frame = Frame::at(&corridor.cells, 2);
        let run = |turn: bool| {
            let v = NavView { corridor: &corridor, current: 2, frame: &frame, turn, pos: (-2.0, 10.0), dir: (0.0, 1.0), speed: 0.0, two_wheel: false };
            let mut st = TurnState::default();
            (plan(&v, &mut st).map(|g| g.radius), st)
        };
        let ((a, st), (b, _)) = (run(false), run(true));
        assert!(st.seen && a.is_some(), "{a:?} {st:?}");
        assert_eq!(a, b);
    }
}

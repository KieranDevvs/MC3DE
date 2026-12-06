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
    let far = (pos.0 + dir.0 * 500.0, pos.1 + dir.1 * 500.0);
    let hit = if side { seg_hit(a, b, pos, far, true) } else { seg_hit(b, a, pos, far, true) };
    if !hit && require_hit {
        return None;
    }
    let mut fit = tangent_circle(pos, dir, a, b)?;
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
            return None;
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
    Some(fit)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

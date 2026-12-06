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

#[cfg(test)]
mod tests {
    use super::*;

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

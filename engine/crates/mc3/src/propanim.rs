//! The props' animation objects (city.md "Prop animation"): the class vt+0x48 object of classes 15 / 16 / 19 / 20 /
//! 23 / 24 that FUN_0038FA30 steps each time the prop's vt+0x44 runs. FUN_00392190 (App_UpdateWorld) runs vt+0x44 for
//! the class lists 15..28 itself (`PropGlows::animate`): a prop whose type has a state-0 track only within
//! min(type +0x9C + radius, 300) m of the first player's car (a quarter of that with two players).
//!
//! FUN_0038FA30: time +0x34 += dt · rate +0x30; past 1 it wraps with the loop flag +0x4A, else stays at 1 (+0x49 set,
//! the voice stopped). The track FUN_00394C68 at time + offset +0x38 (wrapped once, or clamped to 1) gives XYZ Euler
//! angles and a translation; the rotation FUN_00240040, re-orthonormalised (FUN_002416B0), times the base frame's rows
//! (FUN_0023E810), and the base origin plus the translation through the base rows, are the prop's new matrix (vt+0x54,
//! which also moves its lights, FUN_0038EF00).

use glam::Vec3;
use mc3_assets::prop::{Anim, Track};

/// The running part of an animation object: the time +0x34 and the output key +0x3C (FUN_0038FCF0 starts it at key
/// 0 with the time 0, the level entry's +0x49 being set by FUN_0038F9A8).
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub time: f32,
    pub out: [f32; 7],
}

impl State {
    pub fn new(anim: &Anim) -> State {
        State { time: 0.0, out: anim.track.keys.first().copied().unwrap_or_default() }
    }
}

/// FUN_00394C68: the key at `t` (0..1 of the last key's time). A one-key track, t ≤ 0 and (with the loop flag) t ≥ 1
/// give key 0; t ≥ 1 without it the last key; otherwise both triples are interpolated in the segment holding t · the last
/// key's time (key 0's segment unless that is past key 1, then the segment ending at the first key not before it).
pub fn eval(track: &Track, t: f32) -> [f32; 7] {
    let keys = &track.keys;
    let Some(&first) = keys.first() else { return [0.0; 7] };
    if keys.len() == 1 || t <= 0.0 {
        return first;
    }
    if 1.0 <= t {
        return if track.looped { first } else { keys[keys.len() - 1] };
    }
    let t = keys[keys.len() - 1][0] * t;
    let mut seg = 0;
    if 1 < keys.len() && keys[1][0] < t {
        for (i, k) in keys.iter().enumerate().skip(2) {
            if t <= k[0] {
                seg = i - 1;
                break;
            }
        }
    }
    let (a, b) = (keys[seg], keys[seg + 1]);
    let f = (t - a[0]) / (b[0] - a[0]);
    let mut out = a;
    for j in 1..7 {
        out[j] = a[j] + (b[j] - a[j]) * f;
    }
    out
}

/// FUN_0041C688's argument reduction: an angle outside ±3.15 is taken as its 16-bit binary angle.
fn reduce(a: f32) -> f32 {
    if (-3.15..=3.15).contains(&a) { a } else { ((a * 10430.378) as i32 & 0xFFFF) as f32 * 9.58738e-5 }
}

/// FUN_00240040: the rotation rows of XYZ Euler angles.
fn euler(a: [f32; 3]) -> [Vec3; 3] {
    let (sx, cx) = reduce(a[0]).sin_cos();
    let (sy, cy) = reduce(a[1]).sin_cos();
    let (sz, cz) = reduce(a[2]).sin_cos();
    [
        Vec3::new(cy * cz, cy * sz, -sy),
        Vec3::new(sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy),
        Vec3::new(cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy),
    ]
}

/// FUN_002416B0: x = y × z, then y = z × x, each row normalised (a zero row stays zero).
fn orthonormalise([_, y, z]: [Vec3; 3]) -> [Vec3; 3] {
    let n = |v: Vec3| {
        let l = v.length_squared();
        if 0.0 < l { v / l.sqrt() } else { Vec3::ZERO }
    };
    let x = n(y.cross(z));
    [x, n(z.cross(x)), n(z)]
}

/// FUN_0038FA30 for one frame of `dt` seconds: the prop's new rows.
pub fn step(anim: &Anim, state: &mut State, dt: f32) -> [Vec3; 4] {
    let track = &anim.track;
    state.time += dt * track.rate;
    let mut t = state.time + anim.offset;
    if 1.0 < state.time {
        state.time = if track.looped { state.time - 1.0 } else { 1.0 };
    }
    if 1.0 < t {
        t = if track.looped { t - 1.0 } else { 1.0 };
    }
    state.out = eval(track, t);
    let o = state.out;
    let [bx, by, bz, bo] = anim.base;
    let through = |v: Vec3| bx * v.x + by * v.y + bz * v.z;
    let r = orthonormalise(euler([o[1], o[2], o[3]]));
    [through(r[0]), through(r[1]), through(r[2]), bo + through(Vec3::new(o[4], o[5], o[6]))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn crane() -> Anim {
        // Atlanta's a_prop_crane_01x: 0 → −π/2 → 0 about y over 20 s of key time, rate 0.1, looped.
        let keys = vec![[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], [10.0, 0.0, -1.571, 0.0, 0.0, 0.0, 0.0], [20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]];
        Anim { base: [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(5.0, 1.0, 2.0)], offset: 0.0, track: Arc::new(Track { rate: 0.1, looped: true, keys }) }
    }

    #[test]
    fn eval_interpolates_by_key_time() {
        let a = crane();
        assert_eq!(eval(&a.track, 0.0)[2], 0.0);
        assert!((eval(&a.track, 0.25)[2] + 0.7855).abs() < 1e-4);
        assert!((eval(&a.track, 0.5)[2] + 1.571).abs() < 1e-4);
        assert!((eval(&a.track, 0.75)[2] + 0.7855).abs() < 1e-4);
        // Past the end: key 0 when looped, else the last key.
        assert_eq!(eval(&a.track, 1.0), a.track.keys[0]);
        let held = Track { looped: false, ..(*a.track).clone() };
        assert_eq!(eval(&held, 1.5), held.keys[2]);
    }

    #[test]
    fn step_turns_the_base_and_wraps() {
        let a = crane();
        let mut s = State::new(&a);
        // 5 s at rate 0.1: t = 0.5, the −π/2 key: x row → (0, 0, 1) (FUN_00240040: −sin y in x's z).
        let rows = step(&a, &mut s, 5.0);
        assert!((s.time - 0.5).abs() < 1e-6);
        assert!(rows[0].distance(Vec3::new(0.0, 0.0, 1.0)) < 1e-3, "{rows:?}");
        assert_eq!(rows[3], Vec3::new(5.0, 1.0, 2.0));
        // Another 6 s: 1.1 wraps to 0.1.
        step(&a, &mut s, 6.0);
        assert!((s.time - 0.1).abs() < 1e-5);
    }

    #[test]
    fn unlooped_time_stops_at_one() {
        let mut a = crane();
        a.track = Arc::new(Track { looped: false, ..(*a.track).clone() });
        a.offset = 0.5;
        let mut s = State::new(&a);
        step(&a, &mut s, 30.0);
        assert_eq!(s.time, 1.0);
        assert_eq!(s.out, a.track.keys[2]);
    }
}

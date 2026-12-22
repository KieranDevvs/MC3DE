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
use std::sync::Arc;

/// The running part of an animation object: the rate +0x30, the time +0x34, the output key +0x3C, the track +0x40,
/// the stopped flag +0x49 and the loop flag +0x4A; and the sound name its voice (+0x44) was last given.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub rate: f32,
    pub time: f32,
    pub out: [f32; 7],
    pub track: Option<Arc<Track>>,
    pub stopped: bool,
    pub looped: bool,
    pub voice: Option<String>,
}

/// What an animation object asks of its voice (+0x44: FUN_0044B0C8 made by FUN_0038F7F8, near 50 / far 200
/// (FUN_0044BC80), volume and pitch 1, flag 8, group 5 `Impacts` (DAT_00619318 +0x24)).
#[derive(Clone, Debug, PartialEq)]
pub enum Voice {
    /// vt+0x20 when it is playing (+0x6C ≠ 1).
    Stop(String),
    /// FUN_0038FCF0 / FUN_0038FE18: stopped if playing, given the name (vt+0x28), moved to the base origin
    /// (FUN_0044BD40 at +0x24) and played (vt+0x10).
    Play(String, Vec3),
    /// FUN_0038FA30's FUN_0044BD40 while it plays: moved to the new origin.
    Move(String, Vec3),
    /// FUN_0038FA30 at an unlooped track's end for a crossing gate (+0x48 clear): stopped when its `.td` flag
    /// (FUN_0044AA28) is clear.
    StopUnflagged(String),
}

impl State {
    /// The level entry: FUN_0038F7F8 (stopped, no loop, rate 0.1, time 0, no track), then FUN_0038D588 →
    /// FUN_0038D6B8(prop, 0) → FUN_0038F9A8(anim, 0) (stopped: the same) and FUN_0038D730(prop, 0, 0).
    pub fn new(anim: &Anim, voices: &mut Vec<Voice>) -> State {
        let mut s = State { rate: 0.1, time: 0.0, out: [0.0; 7], track: None, stopped: true, looped: false, voice: None };
        s.set(anim, 0, voices);
        s
    }

    fn stop_voice(&self, voices: &mut Vec<Voice>) {
        if let Some(v) = &self.voice {
            voices.push(Voice::Stop(v.clone()));
        }
    }

    fn play(&mut self, name: Option<&String>, at: Vec3, voices: &mut Vec<Voice>) {
        self.stop_voice(voices);
        if let Some(n) = name {
            self.voice = Some(n.clone());
            voices.push(Voice::Play(n.clone(), at));
        }
    }

    /// FUN_0038D730(prop, state, 0)'s animation part: the state's track (FUN_0038FCF0: rate = the track's +0x00,
    /// loop = its +0x05; stopped, the time 0 and the output key 0, the stopped flag cleared; running, the time where
    /// the current output key lies on the new track, FUN_00394E68) with its sound, else the sound alone
    /// (FUN_0038FE18), else neither (FUN_0038FEC8: no loop, the voice stopped).
    pub fn set(&mut self, anim: &Anim, state: usize, voices: &mut Vec<Voice>) {
        let at = anim.base[3];
        let sound = anim.sounds.get(state).and_then(|s| s.as_ref());
        match anim.tracks.get(state).and_then(|t| t.clone()) {
            Some(track) => {
                self.rate = track.rate;
                self.looped = track.looped;
                if self.stopped {
                    self.time = 0.0;
                    self.out = track.keys.first().copied().unwrap_or_default();
                    self.stopped = false;
                } else {
                    self.time = time_of(&track, &self.out);
                }
                self.track = Some(track);
                self.play(sound, at, voices);
            }
            None if sound.is_some() => self.play(sound, at, voices),
            None => {
                self.looped = false;
                self.stop_voice(voices);
            }
        }
    }

    /// FUN_0038D730(prop, state, 1)'s animation part: FUN_0038D6B8(prop, 0) → FUN_0038F9A8(anim, 0) (running: no loop
    /// and the voice stopped, FUN_0038FEC8; stopped: no loop, rate 0.1, time 0, no track), then states 0 and `state`.
    pub fn reset_to(&mut self, anim: &Anim, state: usize, voices: &mut Vec<Voice>) {
        self.looped = false;
        if self.stopped {
            self.rate = 0.1;
            self.time = 0.0;
            self.track = None;
        } else {
            self.stop_voice(voices);
        }
        self.set(anim, 0, voices);
        self.set(anim, state, voices);
    }
}

/// An animation voice request as a prop sound event: the voice of prop `k` (keyed by the prop, slot
/// [`crate::props::ANIM_SLOT`], or [`crate::props::ANIM_END_SLOT`] for the gate's end stop) with the voice's
/// settings: volume 1, near 50, far 200, the default exponent 2 (DAT_00619348).
pub fn sound_event(k: usize, v: Voice) -> crate::props::SoundEvent {
    let (name, position, restart, stop, slot) = match v {
        Voice::Stop(n) => (n, Vec3::ZERO, false, true, crate::props::ANIM_SLOT),
        Voice::Play(n, at) => (n, at, true, false, crate::props::ANIM_SLOT),
        Voice::Move(n, at) => (n, at, false, false, crate::props::ANIM_SLOT),
        Voice::StopUnflagged(n) => (n, Vec3::ZERO, false, true, crate::props::ANIM_END_SLOT),
    };
    let def = crate::props::SoundDef { slot, name, volume: 1.0, threshold: 0.0, near: 50.0, far: 200.0, exponent: 2.0 };
    crate::props::SoundEvent { ty: k, def, position, restart, stop, tone: None }
}

/// FUN_00394E68(track, key): the time (0..1) at which the track passes `key`: the first segment i whose
/// FUN_00394B70 parameter f is strictly between 0 and 1 gives t_i / T + (t_(i+1) / T − t_i / T) · f (T the last key's
/// time); with none, the last segment's f (0 or 1), 0 for a one-key track. FUN_00394B70 projects the key onto the
/// segment (FUN_0023A6B8 → FUN_0023A788: d · (key − k_i) / d · d with d = k_(i+1) − k_i, clamped to 0..1) by the
/// translations, or by the Euler angles when the key's translation is zero.
pub fn time_of(track: &Track, key: &[f32; 7]) -> f32 {
    let keys = &track.keys;
    let euler = key[4] == 0.0 && key[5] == 0.0 && key[6] == 0.0;
    let r = if euler { 1..4 } else { 4..7 };
    let mut f = 0.0;
    for i in 0..keys.len().saturating_sub(1) {
        let (a, b) = (&keys[i], &keys[i + 1]);
        let d = Vec3::from_slice(&b[r.clone()]) - Vec3::from_slice(&a[r.clone()]);
        let w = Vec3::from_slice(&key[r.clone()]) - Vec3::from_slice(&a[r.clone()]);
        let p = d.dot(w);
        let dd = d.dot(d);
        f = if p <= 0.0 { 0.0 } else if dd <= p { 1.0 } else { p / dd };
        if f != 0.0 && f != 1.0 {
            let total = keys[keys.len() - 1][0];
            let t0 = a[0] / total;
            return t0 + (b[0] / total - t0) * f;
        }
    }
    f
}

/// FUN_0038D730's light part: the type's record for `state` (FUN_00397140; state 5 takes 2's) turns its lights on
/// (FUN_00259B60: flags +0x22 | 5) when the index is below the type's light count; with `reset` FUN_0038D6B8's
/// FUN_0038EB58 first turns every light off (& !5) and state 0's record on.
pub fn set_lights(states: &[(i32, Vec<u8>)], flags: &mut [u8], state: i32, reset: bool) {
    let on = |state: i32, flags: &mut [u8]| {
        if let Some((_, lights)) = states.iter().find(|(s, _)| *s == state) {
            for &j in lights {
                if let Some(f) = flags.get_mut(j as usize) {
                    *f |= 5;
                }
            }
        }
    };
    if reset {
        flags.iter_mut().for_each(|f| *f &= !5);
        on(0, flags);
    }
    on(if state == 5 { 2 } else { state }, flags);
}

/// FUN_00507EC0's state for a signal's props from its light bits: 4 (green) → 4, 2 (amber) → 3, 1 (red) → 2,
/// 8 (red while another approach is amber) → 5, none → no call.
pub fn signal_prop_state(bits: u8) -> Option<usize> {
    if bits & 4 != 0 {
        Some(4)
    } else if bits & 2 != 0 {
        Some(3)
    } else if bits & 1 != 0 {
        Some(2)
    } else if bits & 8 != 0 {
        Some(5)
    } else {
        None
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

/// FUN_0038FA30 for one frame of `dt` seconds: the prop's new rows, None without a track (+0x40). Past 1 an unlooped
/// time stops at 1 (+0x49 set) and the voice is stopped (a crossing gate's flagged sound plays on); the voice follows
/// the new origin.
pub fn step(anim: &Anim, state: &mut State, dt: f32, voices: &mut Vec<Voice>) -> Option<[Vec3; 4]> {
    let track = state.track.clone()?;
    state.time += dt * state.rate;
    let mut t = state.time + anim.offset;
    if 1.0 < state.time {
        if state.looped {
            state.time -= 1.0;
        } else {
            state.time = 1.0;
            state.stopped = true;
            if let Some(v) = &state.voice {
                voices.push(if anim.keep_flagged { Voice::StopUnflagged(v.clone()) } else { Voice::Stop(v.clone()) });
            }
        }
    }
    if 1.0 < t {
        t = if state.looped { t - 1.0 } else { 1.0 };
    }
    state.out = eval(&track, t);
    let o = state.out;
    let [bx, by, bz, bo] = anim.base;
    let through = |v: Vec3| bx * v.x + by * v.y + bz * v.z;
    let r = orthonormalise(euler([o[1], o[2], o[3]]));
    let origin = bo + through(Vec3::new(o[4], o[5], o[6]));
    if let Some(v) = &state.voice {
        voices.push(Voice::Move(v.clone(), origin));
    }
    Some([through(r[0]), through(r[1]), through(r[2]), origin])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anim(tracks: [Option<Track>; 6]) -> Anim {
        Anim { base: [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(5.0, 1.0, 2.0)], offset: 0.0, tracks: tracks.map(|t| t.map(Arc::new)), sounds: Default::default(), keep_flagged: false }
    }

    fn crane() -> Anim {
        // Atlanta's a_prop_crane_01x: 0 → −π/2 → 0 about y over 20 s of key time, rate 0.1, looped.
        let keys = vec![[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], [10.0, 0.0, -1.571, 0.0, 0.0, 0.0, 0.0], [20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]];
        anim([Some(Track { rate: 0.1, looped: true, keys }), None, None, None, None, None])
    }

    /// Detroit's d_prop_trainxing_gate_01x: state 2 lowers the arm (0 → 1.309 about z, rate 0.5), state 4 raises it
    /// (rate 0.7); no state-0 track.
    fn gate() -> Anim {
        let down = Track { rate: 0.5, looped: false, keys: vec![[0.0; 7], [140.0, 0.0, 0.0, 1.309, 0.0, 0.0, 0.0]] };
        let up = Track { rate: 0.7, looped: false, keys: vec![[0.0, 0.0, 0.0, 1.309, 0.0, 0.0, 0.0], [140.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]] };
        let mut a = anim([None, None, Some(down), None, Some(up), None]);
        a.sounds[2] = Some("PROP_D:TRAINXING_GATE_01X_RED".into());
        a.keep_flagged = true;
        a
    }

    #[test]
    fn eval_interpolates_by_key_time() {
        let a = crane();
        let t = a.tracks[0].as_ref().unwrap();
        assert_eq!(eval(t, 0.0)[2], 0.0);
        assert!((eval(t, 0.25)[2] + 0.7855).abs() < 1e-4);
        assert!((eval(t, 0.5)[2] + 1.571).abs() < 1e-4);
        assert!((eval(t, 0.75)[2] + 0.7855).abs() < 1e-4);
        // Past the end: key 0 when looped, else the last key.
        assert_eq!(eval(t, 1.0), t.keys[0]);
        let held = Track { looped: false, ..(**t).clone() };
        assert_eq!(eval(&held, 1.5), held.keys[2]);
    }

    #[test]
    fn step_turns_the_base_and_wraps() {
        let a = crane();
        let mut v = Vec::new();
        let mut s = State::new(&a, &mut v);
        // 5 s at rate 0.1: t = 0.5, the −π/2 key: x row → (0, 0, 1) (FUN_00240040: −sin y in x's z).
        let rows = step(&a, &mut s, 5.0, &mut v).unwrap();
        assert!((s.time - 0.5).abs() < 1e-6);
        assert!(rows[0].distance(Vec3::new(0.0, 0.0, 1.0)) < 1e-3, "{rows:?}");
        assert_eq!(rows[3], Vec3::new(5.0, 1.0, 2.0));
        // Another 6 s: 1.1 wraps to 0.1.
        step(&a, &mut s, 6.0, &mut v);
        assert!((s.time - 0.1).abs() < 1e-5);
    }

    #[test]
    fn unlooped_time_stops_at_one() {
        let mut a = crane();
        let t = a.tracks[0].as_ref().unwrap();
        a.tracks[0] = Some(Arc::new(Track { looped: false, ..(**t).clone() }));
        a.offset = 0.5;
        let mut v = Vec::new();
        let mut s = State::new(&a, &mut v);
        step(&a, &mut s, 30.0, &mut v);
        assert_eq!(s.time, 1.0);
        assert!(s.stopped);
        assert_eq!(s.out, a.tracks[0].as_ref().unwrap().keys[2]);
    }

    #[test]
    fn a_state_without_a_track_leaves_the_prop() {
        let a = gate();
        let mut v = Vec::new();
        let mut s = State::new(&a, &mut v);
        assert!(s.track.is_none() && s.stopped && v.is_empty());
        assert!(step(&a, &mut s, 1.0, &mut v).is_none());
    }

    #[test]
    fn a_new_state_continues_from_the_current_key() {
        let a = gate();
        let mut v = Vec::new();
        let mut s = State::new(&a, &mut v);
        // Red: from stopped, the lowering track from its key 0, the RED voice played at the base origin.
        s.reset_to(&a, 2, &mut v);
        assert_eq!((s.time, s.rate, s.stopped), (0.0, 0.5, false));
        assert_eq!(v, vec![Voice::Play("PROP_D:TRAINXING_GATE_01X_RED".into(), Vec3::new(5.0, 1.0, 2.0))]);
        // Half way down (1 s at 0.5), green: the raising track picks up at the same angle (its time 0.5), voice
        // stopped (FUN_0038FEC8 from the reset, again from state 0's, and FUN_0038FCF0's) and nothing new played.
        step(&a, &mut s, 1.0, &mut v);
        assert!((s.out[3] - 0.6545).abs() < 1e-4);
        v.clear();
        s.reset_to(&a, 4, &mut v);
        assert!((s.time - 0.5).abs() < 1e-5, "{}", s.time);
        assert_eq!(s.rate, 0.7);
        assert_eq!(v, vec![Voice::Stop("PROP_D:TRAINXING_GATE_01X_RED".into()); 3]);
        // At the end the gate stops; its voice only when the sound is unflagged.
        v.clear();
        step(&a, &mut s, 2.0, &mut v);
        assert!(s.stopped);
        assert_eq!(v[0], Voice::StopUnflagged("PROP_D:TRAINXING_GATE_01X_RED".into()));
    }

    #[test]
    fn time_of_projects_onto_the_segments() {
        let t = Track { rate: 1.0, looped: false, keys: vec![[0.0; 7], [10.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0], [30.0, 0.0, 0.0, 0.0, 2.0, 4.0, 0.0]] };
        // On the first segment by translation: (1, 0, 0) is half of (2, 0, 0): 0 + (1/3) · 0.5.
        assert!((time_of(&t, &[0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0]) - 1.0 / 6.0).abs() < 1e-6);
        // The second: (2, 1, 0) is a quarter of the way: 1/3 + (2/3) · 0.25.
        assert!((time_of(&t, &[0.0, 0.0, 0.0, 0.0, 2.0, 1.0, 0.0]) - 0.5).abs() < 1e-6);
        // Past the end: the last segment's 1; a one-key track 0.
        assert_eq!(time_of(&t, &[0.0, 0.0, 0.0, 0.0, 2.0, 9.0, 0.0]), 1.0);
        assert_eq!(time_of(&Track { rate: 1.0, looped: false, keys: vec![[0.0; 7]] }, &[0.0; 7]), 0.0);
    }

    #[test]
    fn signal_lights_follow_the_records() {
        // d_prop_trafltsngl_01x: 0 → light 0, 2 → 1, 3 → 2, 4 → 3.
        let rec = vec![(0, vec![0]), (2, vec![1]), (3, vec![2]), (4, vec![3])];
        let mut f = [5, 2, 0, 0];
        set_lights(&rec, &mut f, 4, true);
        assert_eq!(f, [5, 2, 0, 5]);
        set_lights(&rec, &mut f, 5, true);
        assert_eq!(f, [5, 7, 0, 0]);
        assert_eq!([4u8, 2, 1, 8, 0x10].map(signal_prop_state), [Some(4), Some(3), Some(2), Some(5), None]);
    }
}

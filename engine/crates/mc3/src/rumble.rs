//! Pad vibration (I-04): the game's per-player vibration object (veh +0x14; base class vtable 0x634E68, the car class
//! 0x635FE0 built by FUN_005A0CC8 from the player controller setup FUN_0050C4C0) and its effect table. controls.md §6.1.
//!
//! The object drives the two DualShock motors through the pad's act-direct bytes (pad +0x22 / +0x23, FUN_00238818:
//! motor 0 = int(clamp01(v)), i.e. on only at 1.0; motor 1 = int(clamp01(v) · 255)), sent by the pad update
//! FUN_00238318 (scePadSetActDirect FUN_00544488) while the pad's vibration flag (+0x2C, FUN_00237FB8) is set.
//!
//! - Effects (FUN_005A0F28, jump table 0x676860): eleven per-frame sequences for each motor with a priority per frame
//!   (`EFFECTS`, values from 0x6231D8..0x623460). `play` (vt+0x24, FUN_005A0D90) refuses an effect already
//!   playing, and effect 5 while 0, 1 or 2 plays; otherwise it adds the sequence to each motor's first free slot of 8
//!   (FUN_00560898).
//! - Update (vt+0x2C, FUN_005A10F0 then the base FUN_00560B60): the car triggers below, then for each motor (the pad's
//!   actuator count, 2 for a DualShock): once more than `period` (1/30 s, set by the constructor through FUN_00560808;
//!   the base default is 0.1 s, the cap 3 s) has passed since the motor was last set, a motor with no effect playing
//!   is set to 0 if it is above 0; otherwise every playing sequence advances one frame (FUN_00560A40) and the motor
//!   takes the value of the highest priority, the largest value among equals, if it differs from the current one.
//! - Car triggers (FUN_005A10F0, `CarSense`): any wheel's skid (+0x168) above 0.9 plays 0; a wheel on its bump stop
//!   (+0x172), or else a suspension velocity (+0x158) above 2, plays 5; above 10 m/s (car +0xB0) the surfaces under
//!   the wheels in contact (+0x171) play 8, 9, 10 for `effect:` 0, 1, 2 (surface +0x30; snow, the gravel / grass /
//!   dirt group, wood); the engine below 0.75 of its idle speed (+0x10 → +0x08 < +0x48 · 0.75) plays 5, and the
//!   car in fluid (car +0x0C → +0x0C bit 0, FUN_00263588) plays 8.
//! - Events from other code (the pad branch of each force-feedback call): an impact above the damage threshold
//!   (FUN_002D41E8) 1, a contact scrape in the car's contact callback (FUN_002D2CC8) 2, the nitro (FUN_002DA940), the
//!   slipstream turbo (FUN_002E12EC), a death surface (FUN_001BB508) and FUN_002C4BE4 3, the wreck (FUN_002D49D8) and
//!   the traffic push of Roar (FUN_0021C8E8) 7. Effects 4 and 6 have no caller.
//! - The object is on while the per-player option `CM_Feedback` (options +0x280[p], DAT_006E0618; reset to 1 by
//!   FUN_004BC790) is set (the controller's vt+0x0C each frame, FUN_0050CE60). Once the player's racer record is
//!   finished (race +0x98 + slot · 0xA4, byte +0, set by FUN_003F4D10) both `play` and the update reset it: all
//!   sequences dropped and both motors set to 0 (FUN_00560988 with 1).

/// One effect: per-frame values for motor 0 (small, on / off) and motor 1 (large, 0..255), and per-frame priorities.
pub struct Effect {
    pub small: &'static [f32],
    pub large: &'static [f32],
    pub priority: &'static [i32],
}

const P1: [i32; 11] = [1; 11];
const P2: [i32; 15] = [2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 0, 0, 0, 0];

/// FUN_005A0F28's table: counts at 0x6231D8, priorities 0x623208 (1) / 0x623238 (2; effects 1 and 3, whose 15-frame
/// sequence reads four zero words past the eleven 2s).
pub const EFFECTS: [Effect; 11] = [
    Effect { small: &[0.0; 4], large: &[0.25, 0.3, 0.35, 0.25], priority: &P1 },
    Effect { small: &[0.0, 0.0, 1.0, 0.0, 0.0], large: &[1.0, 0.8, 0.0, 0.0, 0.0], priority: &P2 },
    Effect { small: &[0.0; 2], large: &[0.4, 0.2], priority: &P1 },
    Effect {
        small: &[0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        large: &[1.0, 1.0, 0.9, 0.0, 0.0, 1.0, 1.0, 1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3],
        priority: &P2,
    },
    Effect { small: &[0.0], large: &[0.75], priority: &P1 },
    Effect { small: &[0.0], large: &[0.5], priority: &P1 },
    Effect { small: &[0.0; 2], large: &[0.6, 0.3], priority: &P1 },
    Effect {
        small: &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        large: &[0.8, 1.0, 0.8, 0.0, 0.0, 0.0, 0.0, 0.8, 1.0, 0.8],
        priority: &P1,
    },
    Effect { small: &[0.0; 5], large: &[0.2; 5], priority: &P1 },
    Effect { small: &[0.0; 5], large: &[0.5, 0.0, 0.0, 0.2, 0.0], priority: &P1 },
    Effect { small: &[0.0; 5], large: &[1.0, 0.0, 0.0, 0.0, 0.0], priority: &P1 },
];

/// Event effects (see the module notes).
pub const IMPACT: usize = 1;
pub const SCRAPE: usize = 2;
pub const BOOST: usize = 3;
/// FUN_001BB508's fluid entry (the death surface) plays the same effect 3 (its vt+0x24 call at the end, offline and
/// for a local car without a force-feedback wheel).
pub const FLUID: usize = 3;
pub const WRECK: usize = 7;

/// Re-evaluation period: the car class constructor sets 1/30 s (0x3D088889) through FUN_00560808.
pub const PERIOD: f64 = 1.0 / 30.0;

#[derive(Clone, Copy, Default)]
struct Slot {
    effect: Option<usize>,
    index: usize,
}

/// The car state FUN_005A10F0 reads.
#[derive(Clone, Default)]
pub struct CarSense {
    /// Per wheel: skid (+0x168), suspension velocity (+0x158), bump stop (+0x172), contact (+0x171), surface
    /// `effect:` (+0x138 → +0x30; −1 without a surface).
    pub wheels: Vec<WheelSense>,
    /// Car speed (+0xB0), m/s.
    pub speed: f32,
    /// Engine speed and idle speed (engine +0x08 / +0x48), rad/s.
    pub engine_omega: f32,
    pub engine_idle: f32,
    pub in_fluid: bool,
}

#[derive(Clone, Copy, Default)]
pub struct WheelSense {
    pub skid: f32,
    pub susp_vel: f32,
    pub bump_stop: bool,
    pub contact: bool,
    pub surface_effect: i16,
}

pub struct Rumble {
    /// vt+0x0C / +0x10: the option (+0x08).
    pub enabled: bool,
    /// Per motor: the value last set (+0x20) and when (+0x18, seconds).
    current: [f32; 2],
    last_set: [f64; 2],
    slots: [[Slot; 8]; 2],
    /// The effect ids in play (+0x134; −1 / None free).
    ids: [Option<usize>; 8],
}

impl Default for Rumble {
    fn default() -> Self {
        Rumble { enabled: true, current: [0.0; 2], last_set: [0.0; 2], slots: [[Slot::default(); 8]; 2], ids: [None; 8] }
    }
}

impl Rumble {
    /// The motor bytes the pad sends (FUN_00238818): motor 0 is 0 or 1, motor 1 0..255; both 0 while off.
    pub fn motors(&self) -> [u8; 2] {
        if !self.enabled {
            return [0, 0];
        }
        let c = |v: f32| v.clamp(0.0, 1.0);
        [c(self.current[0]) as u8, (c(self.current[1]) * 255.0) as u8]
    }

    fn active(&self, m: usize) -> usize {
        self.slots[m].iter().filter(|s| s.effect.is_some()).count()
    }

    /// FUN_00560988(this, 1): drops every sequence and sets both motors to 0.
    pub fn reset(&mut self, now: f64) {
        self.slots = [[Slot::default(); 8]; 2];
        self.ids = [None; 8];
        for m in 0..2 {
            self.set(m, 0.0, now);
        }
    }

    fn set(&mut self, m: usize, v: f32, now: f64) {
        self.current[m] = v;
        self.last_set[m] = now;
    }

    /// vt+0x24 (FUN_005A0D90): starts effect `id` unless it (or, for 5, effect 0, 1 or 2) is already playing.
    /// `finished`: the player's racer record is finished (the object resets instead). Returns whether it started.
    pub fn play(&mut self, id: usize, finished: bool, now: f64) -> bool {
        if !self.enabled || id >= EFFECTS.len() {
            return false;
        }
        if finished {
            self.reset(now);
            return false;
        }
        // Slots whose motor-0 sequence has ended are free (their id becomes −1); the first free one takes the id.
        let mut free = None;
        for i in 0..8 {
            if self.slots[0][i].effect.is_none() {
                self.ids[i] = None;
                free.get_or_insert(i);
            }
            if self.ids[i] == Some(id) || (id == 5 && self.ids[i].is_some_and(|p| p < 3)) {
                return false;
            }
        }
        let Some(i) = free else { return false };
        self.ids[i] = Some(id);
        // FUN_00560898 per motor: the first slot without a sequence.
        let mut ok = true;
        for m in 0..2 {
            match self.slots[m].iter_mut().find(|s| s.effect.is_none()) {
                Some(s) => *s = Slot { effect: Some(id), index: 0 },
                None => ok = false,
            }
        }
        ok
    }

    /// FUN_00560A40: advances every sequence of motor `m` one frame and returns the value to set.
    fn step(&mut self, m: usize) -> f32 {
        let (mut best, mut prio) = (0.0f32, -1i32);
        for s in self.slots[m].iter_mut() {
            let Some(id) = s.effect else { continue };
            let e = &EFFECTS[id];
            let values = if m == 0 { e.small } else { e.large };
            let i = s.index;
            s.index += 1;
            if i < values.len() {
                let (v, p) = (values[i], e.priority[i]);
                if prio < p || (p == prio && best < v) {
                    best = v;
                    prio = p;
                }
            }
            if s.index == values.len() {
                *s = Slot::default();
            }
        }
        best
    }

    /// vt+0x2C (FUN_005A10F0, then the base update FUN_00560B60) once per game frame at time `now` (seconds).
    pub fn update(&mut self, car: Option<&CarSense>, finished: bool, now: f64) {
        if self.enabled {
            if finished {
                self.reset(now);
                return;
            }
            if let Some(c) = car {
                self.car_triggers(c, now);
            }
        }
        for m in 0..2 {
            if now - self.last_set[m] <= PERIOD {
                continue;
            }
            if self.active(m) < 1 {
                if 0.0 < self.current[m] {
                    self.set(m, 0.0, now);
                }
            } else {
                let v = self.step(m);
                if self.current[m] != v {
                    self.set(m, v, now);
                }
            }
        }
    }

    fn car_triggers(&mut self, c: &CarSense, now: f64) {
        if c.wheels.iter().any(|w| 0.9 < w.skid) {
            self.play(0, false, now);
        }
        // The first wheel on its bump stop ends the scan with 99; otherwise the largest suspension velocity.
        let bump = match c.wheels.iter().position(|w| w.bump_stop) {
            Some(_) => 99.0,
            None => c.wheels.iter().fold(0.0f32, |a, w| a.max(w.susp_vel)),
        };
        if 2.0 < bump {
            self.play(5, false, now);
        }
        if 10.0 < c.speed {
            let on = |k: i16| c.wheels.iter().any(|w| w.contact && w.surface_effect == k);
            for (k, id) in [(0, 8), (1, 9), (2, 10)] {
                if on(k) {
                    self.play(id, false, now);
                }
            }
        }
        if c.engine_omega < c.engine_idle * 0.75 {
            self.play(5, false, now);
        }
        if c.in_fluid {
            self.play(8, false, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(r: &mut Rumble, frames: usize, t: &mut f64, dt: f64) -> Vec<[u8; 2]> {
        (0..frames)
            .map(|_| {
                *t += dt;
                r.update(None, false, *t);
                r.motors()
            })
            .collect()
    }

    #[test]
    fn an_impact_plays_its_sequence_at_the_period() {
        let mut r = Rumble::default();
        let mut t = 1.0;
        assert!(r.play(IMPACT, false, t));
        assert!(!r.play(IMPACT, false, t), "already playing");
        // At 30 fps a step happens each frame once the period has passed (the set time moves only on a change).
        let out = run(&mut r, 8, &mut t, 1.0 / 25.0);
        assert_eq!(out[0], [0, 255]);
        assert_eq!(out[1], [0, 204]);
        assert_eq!(out[2], [1, 0]);
        assert_eq!(out[3], [0, 0]);
        assert_eq!(*out.last().unwrap(), [0, 0]);
        assert!(r.play(IMPACT, false, t), "free again once over");
    }

    #[test]
    fn priority_beats_value_and_ties_take_the_larger() {
        let mut r = Rumble::default();
        let t = 1.0;
        r.play(0, false, t); // 0.25 at priority 1
        r.play(IMPACT, false, t); // 1.0 at priority 2
        r.play(2, false, t); // 0.4 at priority 1
        assert_eq!(r.step(1), 1.0);
        let mut r = Rumble::default();
        r.play(0, false, t);
        r.play(2, false, t);
        assert_eq!(r.step(1), 0.4);
        assert!(!r.play(5, false, t), "5 waits while 0..2 play");
    }

    #[test]
    fn surfaces_and_skids_trigger_and_finish_resets() {
        let mut r = Rumble::default();
        let wheel = WheelSense { skid: 0.0, susp_vel: 0.0, bump_stop: false, contact: true, surface_effect: 1 };
        let car = CarSense { wheels: vec![wheel; 4], speed: 20.0, engine_omega: 100.0, engine_idle: 80.0, in_fluid: false };
        r.update(Some(&car), false, 1.0);
        assert_eq!(r.ids.iter().flatten().copied().collect::<Vec<_>>(), vec![9]);
        assert_eq!(r.motors(), [0, 127]);
        r.update(Some(&car), true, 1.1);
        assert_eq!(r.motors(), [0, 0]);
        assert!(r.ids.iter().all(|i| i.is_none()));
        r.enabled = false;
        assert!(!r.play(IMPACT, false, 2.0));
    }
}

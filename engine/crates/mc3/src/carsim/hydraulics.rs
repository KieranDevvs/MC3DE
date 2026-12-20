//! The hydraulics (car +0x18C, vehicle-setup.md §2.7.1 "Hydraulics"): a 0x60-byte object (FUN_002D8BA8) built for the
//! player by FUN_002DCE28, usable when the carcfg's `HydraulicsState1` is set (FUN_002E3C08). The HYDRAULICS press
//! toggles it (FUN_0050CDB0 / FUN_0050E3F8); per car update FUN_002D9800 moves each wheel's suspension offset, and the
//! owner update ends with FUN_002D9B78 writing them into the wheels (FUN_002683D0). While on, the re-apply uses
//! FUN_002D9A00's suspension (`CarSim::hydraulics_reapply`).
//!
//! Slots 0..3 are the wheels +0xD8 (front left), +0xE0 (front right), +0xDC (rear left), +0xE4 (rear right), i.e.
//! the port's wheel order. The demo modes +0x14 = 1..5 (FUN_002D8C60; patterns FUN_002D8C80..FUN_002D91C8) are set by
//! an AI driver's pre-race wiggle (FUN_00417218, [`Hydraulics::ai_wiggle`]) and by the garage / movie code.

use serde::Deserialize;

/// The hydraulics tune (car-sim tune +0x8C, 11 floats; defaults FUN_002D9D58, blended FUN_002D9DB0).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct HydTune {
    /// +0x00: how long a tapped wheel stays latched up (s; the timers +0x48..).
    #[serde(rename = "H00")]
    pub hold: f32,
    /// +0x04 / +0x08: the front wheels' up offset and down depth; +0x0C / +0x10 the rear's.
    #[serde(rename = "H04")]
    pub front_up: f32,
    #[serde(rename = "H08")]
    pub front_down: f32,
    #[serde(rename = "H0C")]
    pub rear_up: f32,
    #[serde(rename = "H10")]
    pub rear_down: f32,
    /// +0x14 rise and +0x18 drop speed (m/s).
    #[serde(rename = "H14")]
    pub rise: f32,
    #[serde(rename = "H18")]
    pub drop: f32,
    /// +0x1C: SuspensionExtent while on (TravelExtent 0.8×); +0x20: SuspensionDampFactor (DampCoef 0.1×).
    #[serde(rename = "H1C")]
    pub extent: f32,
    #[serde(rename = "H20")]
    pub damp: f32,
    /// +0x24: CenterOfMass z while on; +0x28: CenterOfMass y factor.
    #[serde(rename = "H24")]
    pub com_z: f32,
    #[serde(rename = "H28")]
    pub com_y: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hydraulics {
    /// +0x0C: usable (carcfg `HydraulicsState1`).
    pub usable: bool,
    /// +0x10: on.
    pub on: bool,
    /// +0x14: the demo mode (0 none; 1..5 the patterns of FUN_002D9800).
    pub mode: u32,
    /// +0x18..+0x24: the wheel buttons (1 pressed, 2 released, else 0).
    pub buttons: [i32; 4],
    /// +0x28..+0x34: per-wheel direction (1 up, −1 down, 0 back to the base offset).
    pub dir: [i32; 4],
    /// +0x38..+0x44: the wheels' offsets.
    pub offset: [f32; 4],
    /// +0x48..+0x54: latch timers.
    pub timer: [f32; 4],
    /// +0x58..+0x5B: still moving.
    pub moving: [bool; 4],
    /// +0x5C..+0x5F: latched up.
    pub latch: [bool; 4],
}

impl Hydraulics {
    /// FUN_002D8BF8 (the car reset): off (+0x10; +0x14 too), and every wheel's button, direction, offset, latch timer,
    /// moving and latch flag cleared.
    pub fn reset(&mut self) {
        self.on = false;
        self.mode = 0;
        self.buttons = [0; 4];
        self.dir = [0; 4];
        self.offset = [0.0; 4];
        self.timer = [0.0; 4];
        self.moving = [false; 4];
        self.latch = [false; 4];
    }

    /// FUN_0050E3F8's switch: a change of the HYDRAULICS flag turns it on (FUN_002D9C88: everything cleared, the
    /// offsets from the wheels' current +0x118, then FUN_002D95D8: every wheel up and moving) or off (FUN_002D9C50 →
    /// FUN_002D9618: every wheel back to its base, moving). Returns true when the suspension must be re-applied
    /// (the config bit 0x80 both set).
    pub fn switch(&mut self, on: bool, wheel_offsets: [f32; 4]) -> bool {
        if !self.usable || on == self.on {
            return false;
        }
        self.on = on;
        if on {
            self.raise(wheel_offsets);
        } else {
            self.lower();
        }
        true
    }

    /// FUN_002D9C88 (without the +0x10 flag, which its callers set): the buttons, directions, offsets, timers, moving
    /// and latch flags cleared, the offsets taken from the wheels, then FUN_002D95D8: every wheel up and moving. Its
    /// re-apply bit 0x80 is the caller's.
    pub fn raise(&mut self, wheel_offsets: [f32; 4]) {
        self.buttons = [0; 4];
        self.timer = [0.0; 4];
        self.latch = [false; 4];
        self.offset = wheel_offsets;
        self.dir = [1; 4];
        self.moving = [true; 4];
    }

    /// FUN_002D9C50 → FUN_002D9618: every wheel back to its base and moving (re-apply bit 0x80 the caller's).
    pub fn lower(&mut self) {
        self.dir = [0; 4];
        self.moving = [true; 4];
    }

    /// FUN_002D8C60: the demo mode, and every wheel marked moving.
    pub fn set_mode(&mut self, mode: u32) {
        self.mode = mode;
        self.moving = [true; 4];
    }

    /// FUN_00417218, at the start of every AI driver update (FUN_00417300) for a car with usable hydraulics: the
    /// driver's +0x11D (the pre-race wiggle, path +0x15D through FUN_004032A8; −1 none) −1 → mode 0 and FUN_002D9C50;
    /// otherwise FUN_002D9C88 when nothing is moving, then mode 2 for a wiggle of 0 / 1, else 1. The flag +0x10 stays
    /// as it is. Returns true when the suspension is to be re-applied (bit 0x80).
    pub fn ai_wiggle(&mut self, wiggle: i8, wheel_offsets: [f32; 4]) -> bool {
        if !self.usable {
            return false;
        }
        if wiggle == -1 {
            self.set_mode(0);
            self.lower();
            return true;
        }
        let raised = !self.moving.iter().any(|&m| m);
        if raised {
            self.raise(wheel_offsets);
        }
        self.set_mode(if (0..=1).contains(&wiggle) { 2 } else { 1 });
        raised
    }

    /// Whether FUN_002D9B78 writes the offsets into the wheels this step (on, a demo mode, or a wheel still moving).
    pub fn active(&self) -> bool {
        self.usable && (self.on || self.mode != 0 || self.moving.iter().any(|&m| m))
    }

    /// The demo patterns (FUN_002D9800's switch on +0x14), from the wheels' contact flags (+0x171, FL, FR, RL, RR) and
    /// the wheel count (+0x18).
    fn pattern(&mut self, tune: &HydTune, ground: [bool; 4], wheels: usize) {
        // A wheel bounces: 0 → down; down at its limit (and `go`) → up; up at its limit → down. Slots 0 / 1 take the
        // front limits (+0x04 / +0x08), 2 / 3 the rear (+0x0C / +0x10).
        let bounce = |h: &mut Hydraulics, k: usize, go: bool| {
            let (up, down) = if k < 2 { (tune.front_up, tune.front_down) } else { (tune.rear_up, tune.rear_down) };
            match h.dir[k] {
                0 => h.dir[k] = -1,
                -1 if h.offset[k] <= -down && go => h.dir[k] = 1,
                1 if up <= h.offset[k] => h.dir[k] = -1,
                _ => {}
            }
        };
        match self.mode {
            // FUN_002D8C80: front left and rear right up, the others down.
            1 => self.dir = [1, -1, -1, 1],
            // FUN_002D8CA0: the fronts bounce on the front left wheel's contact, the rears stay up.
            2 => {
                for k in 0..2 {
                    bounce(self, k, ground[0]);
                }
                self.dir[2] = 1;
                self.dir[3] = 1;
            }
            // FUN_002D8DF0: every wheel bounces once all are on the ground (FUN_0025F918 = the wheel count).
            3 => {
                let all = ground.iter().take(wheels).filter(|&&g| g).count() == wheels;
                // (The loop runs over the wheel count +0x18; the object has four slots.)
                for k in 0..wheels.min(4) {
                    bounce(self, k, all);
                }
            }
            // FUN_002D8F58: the front pair on both front contacts, the rear pair on both rear ones.
            4 => {
                for k in 0..4 {
                    let go = if k < 2 { ground[0] && ground[1] } else { ground[2] && ground[3] };
                    bounce(self, k, go);
                }
            }
            // FUN_002D91C8: the left pair (front left, rear left) on both left contacts, then the right pair.
            5 => {
                for k in [0, 2, 1, 3] {
                    let go = if k % 2 == 0 { ground[0] && ground[2] } else { ground[1] && ground[3] };
                    bounce(self, k, go);
                }
            }
            _ => {}
        }
    }

    /// FUN_002D9650: the wheel buttons and latches (only while on or a wheel is moving), then every timer −= dt.
    fn buttons_step(&mut self, tune: &HydTune, dt: f32) {
        if !self.on && !self.moving.iter().any(|&m| m) {
            return;
        }
        for k in 0..4 {
            match self.dir[k] {
                0 => {
                    if !self.moving[k] {
                        self.dir[k] = -1;
                        self.moving[k] = true;
                    }
                }
                -1 => {
                    if !self.moving[k] && self.buttons[k] == 1 {
                        self.dir[k] = 1;
                        self.latch[k] = true;
                        self.moving[k] = true;
                        self.timer[k] = tune.hold;
                    }
                }
                1 => {
                    if !self.moving[k] {
                        if !self.latch[k] {
                            self.dir[k] = -1;
                            self.moving[k] = true;
                        } else if self.buttons[k] == 1 {
                            self.dir[k] = -1;
                            self.moving[k] = true;
                        } else if 0.0 < self.timer[k] && self.buttons[k] == 2 {
                            self.latch[k] = false;
                        }
                    } else if 0.0 < self.timer[k] && self.buttons[k] == 2 {
                        self.latch[k] = false;
                    }
                }
                _ => {}
            }
        }
        for t in &mut self.timer {
            *t -= dt;
        }
    }

    /// FUN_002D9800 per car update: the demo mode's pattern, FUN_002D9650 when on or moving, then each wheel's
    /// FUN_002D9428 toward its target; `base` = the front / rear wheel tunes' SuspensionOffset (+0x48), `ground` the
    /// wheels' contact flags.
    pub fn update(&mut self, tune: &HydTune, base: [f32; 2], ground: &[bool], dt: f32) {
        if !self.usable {
            return;
        }
        let mut g = [false; 4];
        for (d, &s) in g.iter_mut().zip(ground) {
            *d = s;
        }
        self.pattern(tune, g, ground.len());
        if self.on || self.moving.iter().any(|&m| m) {
            self.buttons_step(tune, dt);
        }
        self.moving = [false; 4];
        for k in 0..4 {
            let front = k < 2;
            let (up, down) = if front { (tune.front_up, -tune.front_down) } else { (tune.rear_up, -tune.rear_down) };
            self.moving[k] = step(&mut self.offset[k], self.dir[k], up, down, base[if front { 0 } else { 1 }], tune, dt);
        }
    }
}

/// FUN_002D9428(up, down, base, …, &offset, dir): dir 0 eases to `base` (rise speed below it, drop speed above),
/// −1 drops to `down`, 1 rises to `up`; true while the offset changed.
fn step(offset: &mut f32, dir: i32, up: f32, down: f32, base: f32, tune: &HydTune, dt: f32) -> bool {
    let o = *offset;
    match dir {
        0 => {
            if o < base {
                *offset = (o + tune.rise * dt).min(base);
            } else if base < o {
                *offset = (o - tune.drop * dt).max(base);
            } else {
                return false;
            }
            true
        }
        -1 => {
            if down < o {
                *offset = (o - tune.drop * dt).max(down);
                true
            } else {
                false
            }
        }
        1 => {
            if o < up {
                *offset = (o + tune.rise * dt).min(up);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tune() -> HydTune {
        // vp_belair_57 stock.
        HydTune { hold: 0.5, front_up: 0.25, front_down: 0.1, rear_up: 0.25, rear_down: 0.1, rise: 3.0, drop: 4.0, extent: 0.1, damp: 0.5, com_z: 0.5, com_y: 0.5 }
    }

    #[test]
    fn car_reset_clears_everything() {
        let t = tune();
        let mut h = Hydraulics { usable: true, ..Default::default() };
        h.switch(true, [0.0; 4]);
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        assert!(h.active());
        // FUN_002D8BF8: off, nothing moving or latched, so it no longer writes the wheels.
        h.reset();
        assert!(!h.on && !h.active() && h.latch == [false; 4] && h.offset == [0.0; 4]);
    }

    #[test]
    fn on_rises_then_drops_and_off_returns() {
        let t = tune();
        let mut h = Hydraulics { usable: true, ..Default::default() };
        assert!(h.switch(true, [0.0; 4]));
        // Up to +0.25 first (every wheel starts up and moving, 3 m/s: 5 steps)...
        for _ in 0..6 {
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        }
        assert_eq!(h.offset, [0.25; 4]);
        // ... then, not latched, straight down to −0.1 and settled.
        for _ in 0..60 {
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        }
        assert_eq!((h.offset, h.dir, h.moving), ([-0.1; 4], [-1; 4], [false; 4]));
        // A tap (press, then release within the hold time) hops the front left up and straight back down.
        h.buttons[0] = 1;
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        h.buttons[0] = 2;
        let mut peak = f32::MIN;
        for _ in 0..40 {
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
            h.buttons[0] = 0;
            peak = peak.max(h.offset[0]);
        }
        assert_eq!((peak, h.offset[0], h.offset[1]), (0.25, -0.1, -0.1));
        // A press with no release in time stays up (latched) until the next press.
        h.buttons[0] = 1;
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        h.buttons[0] = 0;
        for _ in 0..60 {
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        }
        assert_eq!(h.offset[0], 0.25);
        h.buttons[0] = 1;
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        h.buttons[0] = 0;
        for _ in 0..30 {
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        }
        assert_eq!(h.offset[0], -0.1);
        // Off: back to the base and then idle.
        assert!(h.switch(false, [0.0; 4]));
        for _ in 0..60 {
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        }
        assert_eq!(h.offset, [0.0; 4]);
        assert!(!h.active());
    }

    #[test]
    fn ai_wiggle_runs_the_demo_patterns() {
        let t = tune();
        let mut h = Hydraulics { usable: true, ..Default::default() };
        // No wiggle: mode 0, every wheel back to the base (moving), off stays off.
        assert!(h.ai_wiggle(-1, [0.0; 4]));
        assert_eq!((h.mode, h.dir, h.on), (0, [0; 4], false));
        h.offset = [0.2; 4];
        for _ in 0..60 {
            h.ai_wiggle(-1, [0.0; 4]);
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        }
        // Every frame marks the wheels moving, so they ease to the base and stay there.
        assert_eq!((h.offset, h.dir), ([0.0; 4], [0; 4]));
        // Wiggle 2 → mode 1: the diagonal, raised first once nothing is moving.
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        assert!(h.ai_wiggle(2, [0.0; 4]));
        assert_eq!((h.mode, h.dir), (1, [1; 4]));
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        assert_eq!(h.dir, [1, -1, -1, 1]);
        // Wiggle 0 → mode 2 (already moving: not raised again): the fronts bounce, the rears go up.
        assert!(!h.ai_wiggle(0, [0.0; 4]));
        assert_eq!(h.mode, 2);
        let mut fronts_up = false;
        for _ in 0..120 {
            h.ai_wiggle(0, [0.0; 4]);
            h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
            fronts_up |= h.offset[0] == 0.25;
        }
        assert!(fronts_up);
        assert_eq!((h.offset[2], h.offset[3]), (0.25, 0.25));
        assert!(h.active());
    }

    #[test]
    fn demo_patterns_wait_for_contact() {
        let t = tune();
        let mut h = Hydraulics { usable: true, dir: [-1; 4], offset: [-0.1; 4], ..Default::default() };
        h.set_mode(4);
        // Front pair on the ground, rear pair in the air: only the fronts go up.
        h.update(&t, [0.0, 0.0], &[true, true, false, true], 1.0 / 60.0);
        assert_eq!(h.dir, [1, 1, -1, -1]);
        let mut h = Hydraulics { usable: true, dir: [-1; 4], offset: [-0.1; 4], ..Default::default() };
        h.set_mode(5);
        h.update(&t, [0.0, 0.0], &[true, false, true, true], 1.0 / 60.0);
        assert_eq!(h.dir, [1, -1, 1, -1]);
        let mut h = Hydraulics { usable: true, dir: [-1; 4], offset: [-0.1; 4], ..Default::default() };
        h.set_mode(3);
        h.update(&t, [0.0, 0.0], &[true, true, true, false], 1.0 / 60.0);
        assert_eq!(h.dir, [-1; 4]);
        h.update(&t, [0.0, 0.0], &[true; 4], 1.0 / 60.0);
        assert_eq!(h.dir, [1; 4]);
    }
}

//! The air suspension (car +0x188, vehicle-setup.md §2.7.1 "Air suspension"): a 0x34-byte object (FUN_002CECD8,
//! vtable 0x627760) built for the player by FUN_002DCDD4 with the car-sim tune +0x88, usable with the carcfg's
//! `HydraulicsState0` (FUN_002E3C08 sets +0x0C). Parked (car +0x158 > 1 s below 2.235 m/s) it switches on
//! (FUN_002CF420 → FUN_002CF2B0), moving off it switches off (FUN_002CF280); its update FUN_002CEF38 runs the pattern
//! and moves each wheel's offset (FUN_002CED80), and the owner update writes the offsets into the wheels
//! (FUN_002CF200) whenever it is usable and the hydraulics are not active.
//!
//! The pattern +0x0E comes from DAT_006E08F6 (a .bss byte with no writer found by an offset scan, so 0, GU-65):
//! pattern 0 raises every wheel, then (nothing moving) lowers them all. Slots 0..3 are the wheels +0xD8, +0xE0,
//! +0xDC, +0xE4 (front left, front right, rear left, rear right).

use serde::Deserialize;

/// The air suspension tune (car-sim tune +0x88, 6 floats; blended FUN_002CF488). Every pack: limits 0, speeds 0.1.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AirTune {
    /// +0x00 / +0x04: the front wheels' up offset and down depth; +0x08 / +0x0C the rear's.
    #[serde(rename = "R00")]
    pub front_up: f32,
    #[serde(rename = "R04")]
    pub front_down: f32,
    #[serde(rename = "R08")]
    pub rear_up: f32,
    #[serde(rename = "R0C")]
    pub rear_down: f32,
    /// +0x10 lowering and +0x14 raising speed (m/s).
    #[serde(rename = "R10")]
    pub lower: f32,
    #[serde(rename = "R14")]
    pub raise: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirRide {
    /// +0x0C: usable (carcfg `HydraulicsState0`).
    pub usable: bool,
    /// +0x0D: on (parked).
    pub on: bool,
    /// +0x0E: the pattern (DAT_006E08F6).
    pub pattern: u8,
    /// +0x10..+0x1C: per-wheel direction (−1 raise, 1 lower, 0 back to the base offset).
    pub dir: [i32; 4],
    /// +0x20..+0x2C: the wheels' offsets.
    pub offset: [f32; 4],
    /// +0x30..+0x33: still moving.
    pub moving: [bool; 4],
}

impl AirRide {
    /// FUN_002CF2B0: on, every wheel raising and moving, the pattern from DAT_006E08F6, the offsets from the wheels.
    pub fn switch_on(&mut self, wheel_offsets: [f32; 4]) {
        *self = AirRide { usable: self.usable, on: true, pattern: 0, dir: [-1; 4], offset: wheel_offsets, moving: [true; 4] };
    }

    /// FUN_002CF280: off, every wheel back to its base, moving.
    pub fn switch_off(&mut self) {
        self.on = false;
        self.dir = [0; 4];
        self.moving = [true; 4];
    }

    /// FUN_002CF360's checks (car +0x14C bit 5, never set, aside): usable, off, settled, and free driving.
    pub fn can_switch_on(&self, free: bool) -> bool {
        self.usable && !self.on && !self.moving.iter().any(|&m| m) && free
    }

    /// FUN_002CEF38: while on or a wheel moves, the pattern (0: once nothing moves, every wheel lowers); then every
    /// wheel's FUN_002CED80 toward its target; `base` = the front / rear wheel tunes' SuspensionOffset.
    pub fn update(&mut self, tune: &AirTune, base: [f32; 2], dt: f32) {
        if (self.on || self.moving.iter().any(|&m| m)) && self.pattern == 0 && !self.moving.iter().any(|&m| m) {
            self.dir = [1; 4];
        }
        for k in 0..4 {
            let front = k < 2;
            let (up, down) = if front { (tune.front_up, -tune.front_down) } else { (tune.rear_up, -tune.rear_down) };
            self.moving[k] = step(&mut self.offset[k], self.dir[k], up, down, base[if front { 0 } else { 1 }], tune, dt);
        }
    }
}

/// FUN_002CED80(up, down, base, …, &offset, dir): 0 eases to `base` (the raising speed below it, the lowering speed
/// above), −1 raises to `up`, 1 lowers to `down`; true while the offset changed.
fn step(offset: &mut f32, dir: i32, up: f32, down: f32, base: f32, tune: &AirTune, dt: f32) -> bool {
    let o = *offset;
    match dir {
        0 => {
            if o < base {
                *offset = (o + tune.raise * dt).min(base);
            } else if base < o {
                *offset = (o - tune.lower * dt).max(base);
            } else {
                return false;
            }
            true
        }
        -1 if o < up => {
            *offset = (o + tune.raise * dt).min(up);
            true
        }
        1 if down < o => {
            *offset = (o - tune.lower * dt).max(down);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parked_levels_to_the_limits_then_back() {
        // The shipped tune: limits 0, 0.1 m/s; a car lowered by 0.05 at the front.
        let t = AirTune { front_up: 0.0, front_down: 0.0, rear_up: 0.0, rear_down: 0.0, lower: 0.1, raise: 0.1 };
        let mut a = AirRide { usable: true, offset: [-0.05, -0.05, 0.0, 0.0], ..Default::default() };
        assert!(a.can_switch_on(true));
        a.switch_on(a.offset);
        for _ in 0..60 {
            a.update(&t, [-0.05, 0.0], 1.0 / 60.0);
        }
        // Raised to the up limit 0, then lowered to the down limit −0 = 0: level and settled.
        assert_eq!((a.offset, a.dir, a.moving), ([0.0; 4], [1; 4], [false; 4]));
        a.switch_off();
        for _ in 0..60 {
            a.update(&t, [-0.05, 0.0], 1.0 / 60.0);
        }
        assert!((a.offset[0] + 0.05).abs() < 1e-6 && a.offset[2] == 0.0 && !a.moving.iter().any(|&m| m));
    }
}

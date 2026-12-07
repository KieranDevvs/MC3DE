//! An AI racer's recovery monitor (GU-54; opponent-ai.md "Recovery"): the object at racer +0x74 that
//! FUN_00403450 updates each frame (FUN_0040F3E8) before the path frame. Held for 1.5 s, a car flipped and slow, or
//! pushing forward / backward without moving, enters a recovery mode (+0x08) that replaces the path frame for up to
//! 2 s (FUN_00403FE0, the target speed 0); four recoveries within 60 m (the 15 s test never fails, below) make the
//! racer give up (+0x5C), which FUN_00403118 turns into a reset in place and a timed burnout launch.

use glam::{Mat3, Quat, Vec3};

/// The car as FUN_0040F428 reads it (the vehicle at *monitor: +0x68 → +0x10 matrix, +0x44 previous position).
#[derive(Clone, Copy, Debug)]
pub struct CarState {
    /// The matrix's y row's y (+0x10).
    pub up_y: f32,
    /// The x / z speed from the position change ((+0x24 − +0x44) · DAT_00618E28).
    pub flat_speed: f32,
    /// The same velocity (3-D) dotted with the z row (+0x18; forward is −z).
    pub along_z: f32,
    /// Car +0x6C steer, +0x70 throttle, +0x78 handbrake (the last frame's AI outputs).
    pub steer: f32,
    pub throttle: f32,
    pub handbrake: f32,
    /// The gearbox's gear (+0x14 → +0x14): 0 reverse, 1 neutral, 2.. forward.
    pub gear: i32,
}

/// The monitor (0x60 bytes; reset FUN_0040F398).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    /// +0x04 the candidate mode, +0x08 the mode (0 none, 1 stuck in a forward gear, 2 stuck in reverse, 3 / 4
    /// flipped with the steer ≥ 0 / < 0), +0x0C the mode's time, +0x10 the candidate's time.
    pub candidate: i32,
    pub mode: i32,
    pub mode_time: f32,
    pub candidate_time: f32,
    /// +0x14 the recoveries logged (at most 4), +0x18 this mode logged, +0x1C.. their race clocks and +0x2C.. their
    /// positions (newest first).
    pub count: i32,
    pub logged: bool,
    pub times: [f32; 4],
    pub positions: [Vec3; 4],
    /// +0x5C: given up.
    pub gave_up: bool,
}

/// 3 mph, DAT values in FUN_0040F428.
const SLOW: f32 = 1.34112;
/// cos 75°: the y row's y below this counts as flipped.
const FLIPPED: f32 = 0.25882;

impl Monitor {
    /// FUN_0040F3E8 for one frame: the mode's timer (FUN_0040F6E0); once no mode runs, the candidate (FUN_0040F428 /
    /// FUN_0040F660) and the give-up log (FUN_0040F798). `clock` is the race clock (DAT_00619DB8 +0x0C), `pos` the car's
    /// matrix position.
    pub fn update(&mut self, car: &CarState, clock: f32, pos: Vec3, dt: f32) {
        if !self.expire(car, dt) {
            return;
        }
        self.debounce(Self::candidate_of(car), dt);
        self.track(clock, pos);
    }

    /// FUN_0040F6E0: a running mode ends after 2 s (1 / 2) or once the car is upright again (3 / 4: the y row's y at
    /// least 0.5); returns whether no mode runs.
    fn expire(&mut self, car: &CarState, dt: f32) -> bool {
        if self.mode != 0 {
            self.mode_time += dt;
            let (v, limit) = if matches!(self.mode, 3 | 4) { (car.up_y, 0.5) } else { (self.mode_time, 2.0) };
            if v < limit {
                return false;
            }
            self.candidate_time = 0.0;
            self.logged = false;
            self.mode = 0;
            self.candidate = 0;
        }
        true
    }

    /// FUN_0040F428: flipped (y row's y < cos 75°) below 3 mph x / z: 3, or 4 with the steer negative; else throttle
    /// above 0.1 in a forward gear, less than 3 mph forward and the handbrake below 0.95: 1; throttle above 0.1 in
    /// reverse, less than 3 mph backward: 2; else 0.
    pub fn candidate_of(car: &CarState) -> i32 {
        if car.up_y < FLIPPED && car.flat_speed < SLOW {
            return if car.steer < 0.0 { 4 } else { 3 };
        }
        if 0.1 < car.throttle && 1 < car.gear && -SLOW < car.along_z && car.handbrake < 0.95 {
            1
        } else if 0.1 < car.throttle && car.gear < 1 && car.along_z < SLOW {
            2
        } else {
            0
        }
    }

    /// FUN_0040F660: 0 clears the timer and the mode; a candidate held (and not already the mode) for more than
    /// 1.5 s becomes the mode, its timer restarted.
    fn debounce(&mut self, c: i32, dt: f32) {
        if c == 0 {
            self.candidate_time = 0.0;
            self.mode = 0;
            return;
        }
        if self.candidate == c && c != self.mode {
            self.candidate_time += dt;
        } else {
            self.candidate = c;
            self.candidate_time = 0.0;
        }
        if 1.5 < self.candidate_time && self.mode != self.candidate {
            self.mode = self.candidate;
            self.mode_time = 0.0;
            self.candidate_time = 0.0;
        }
    }

    /// FUN_0040F798: unless given up, a new mode after the race's first 3 s is logged once (FUN_0040F818), then
    /// FUN_0040F970 decides the give-up.
    fn track(&mut self, clock: f32, pos: Vec3) {
        if self.gave_up {
            return;
        }
        if self.mode != 0 && !self.logged && 3.0 < clock {
            self.log(clock, pos);
        }
        if self.give_up_test(clock, pos) {
            self.gave_up = true;
        }
    }

    /// FUN_0040F818: shift the log, put this one first, count up to 4. From the second on, the count restarts at 1
    /// when the previous one is more than 60 m away (3-D) — or when the previous clock minus this one exceeds 15 s,
    /// which never holds (0x40F8D4 subtracts in that order).
    fn log(&mut self, clock: f32, pos: Vec3) {
        self.times.copy_within(0..3, 1);
        self.positions.copy_within(0..3, 1);
        self.times[0] = clock;
        self.positions[0] = pos;
        self.logged = true;
        self.count = (self.count + 1).min(4);
        if 1 < self.count && (15.0 < self.times[1] - self.times[0] || 60.0 < (self.positions[1] - self.positions[0]).length()) {
            self.count = 1;
        }
    }

    /// FUN_0040F970: with no mode running and a log, the log is dropped once 15 s have passed since the last one or
    /// the car is more than 60 m (3-D) from it (false either way); otherwise true with more than three logged.
    fn give_up_test(&mut self, clock: f32, pos: Vec3) -> bool {
        if self.mode == 0 && 0 < self.count {
            if 15.0 < clock - self.times[0] || 60.0 < (pos - self.positions[0]).length() {
                self.count = 0;
            }
            return false;
        }
        3 < self.count
    }

    /// FUN_0040F760 (FUN_00403450 runs it for race paths, types 2 / 3): a give-up is taken once, resetting the monitor
    /// (FUN_0040F398).
    pub fn take_give_up(&mut self) -> bool {
        if self.gave_up {
            *self = Monitor::default();
            true
        } else {
            false
        }
    }
}

/// FUN_00403FE0 modes 3 / 4: the car's matrix rebuilt upright, keeping its heading: x = unit(z.z, 0, −z.x), y = (0, 1,
/// 0), z = x × y = (−x.z, 0, x.x), the position raised 0.3 m (the velocity is left alone).
pub fn upright(z_row: Vec3) -> Quat {
    let x = Vec3::new(z_row.z, 0.0, -z_row.x);
    let l2 = x.length_squared();
    let x = if 0.0 < l2 { x / l2.sqrt() } else { x };
    let z = Vec3::new(-x.z, 0.0, x.x);
    Quat::from_mat3(&Mat3::from_cols(x, Vec3::Y, z))
}

/// FUN_004044A0 (mode 1 with |steer| ≥ 0.05): the matrix turned about the world y axis (DAT_006BBC40, FUN_0023F088 →
/// FUN_0023F7B8) by −k·dt, k = steer·|steer|·1.5, negated in reverse; in a forward gear the gearbox drops to first
/// (FUN_002674F0(gearbox, 2)). Returns the angle and whether to select first.
pub fn yaw_nudge(steer: f32, gear: i32, dt: f32) -> (f32, bool) {
    let mut k = steer * steer.abs() * 1.5;
    if gear == 0 {
        k = -k;
    }
    (-k * dt, 2 <= gear)
}

/// Corridor vt+0x24 (FUN_005AB9D0): the point of the current cell's midline leg (from the next cell's midpoint m1 to
/// the current one's m0) nearest `p` (FUN_00239DE8 / FUN_00239EA8: m1 before it, m0 past it), in the ground plane.
pub fn nearest_on_leg(m0: (f32, f32), m1: (f32, f32), p: (f32, f32)) -> (f32, f32) {
    let v = (m1.0 - p.0, m1.1 - p.1);
    let d = (m0.0 - m1.0, m0.1 - m1.1);
    let t = -(v.0 * d.0 + v.1 * d.1);
    let o = if t <= 1e-6 {
        v
    } else {
        let s = (d.0 * d.0 + d.1 * d.1) - t;
        if 1e-6 < s {
            let f = t / (t + s);
            (v.0 + d.0 * f, v.1 + d.1 * f)
        } else {
            (v.0 + d.0, v.1 + d.1)
        }
    };
    (o.0 + p.0, o.1 + p.1)
}

/// FUN_003FCF28: the timed launch's steer +0x138 from the road direction r (path +0xD4, x / z) and the car's z row z
/// (FUN_003FC4D8, x / z): |1 + r·z| (1 − cos of the angle to forward −z) · 10, signed by z.z·r.x − z.x·r.z (0 when 0).
pub fn launch_steer(road: Vec3, z_row: Vec3) -> f32 {
    let mag = (1.0 - (road.x * -z_row.x + road.z * -z_row.z)).abs();
    let c = z_row.z * road.x - z_row.x * road.z;
    let sign = if 0.0 < c { 1.0 } else if c < 0.0 { -1.0 } else { 0.0 };
    mag * sign * 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn stuck() -> CarState {
        CarState { up_y: 1.0, flat_speed: 0.0, along_z: 0.0, steer: 0.0, throttle: 1.0, handbrake: 0.0, gear: 2 }
    }

    #[test]
    fn a_held_candidate_becomes_the_mode_after_one_and_a_half_seconds() {
        let mut m = Monitor::default();
        let car = stuck();
        for _ in 0..90 {
            m.update(&car, 10.0, Vec3::ZERO, DT);
        }
        assert_eq!(m.mode, 0);
        m.update(&car, 10.0, Vec3::ZERO, DT);
        m.update(&car, 10.0, Vec3::ZERO, DT);
        assert_eq!(m.mode, 1);
        assert_eq!(m.count, 1);
        // Modes 1 / 2 run 2 s (120 f32 sixtieths sum just under 2.0, so the 121st frame ends it).
        for _ in 0..119 {
            m.update(&car, 10.0, Vec3::ZERO, DT);
        }
        assert_eq!(m.mode, 1);
        m.update(&car, 10.0, Vec3::ZERO, DT);
        m.update(&car, 10.0, Vec3::ZERO, DT);
        assert_eq!(m.mode, 0);
    }

    #[test]
    fn candidates() {
        let mut c = stuck();
        assert_eq!(Monitor::candidate_of(&c), 1);
        c.along_z = -2.0; // moving forward
        assert_eq!(Monitor::candidate_of(&c), 0);
        c.gear = 0;
        c.along_z = 0.0;
        assert_eq!(Monitor::candidate_of(&c), 2);
        c.up_y = 0.1;
        c.steer = -0.2;
        assert_eq!(Monitor::candidate_of(&c), 4);
        c.flat_speed = 2.0;
        assert_eq!(Monitor::candidate_of(&c), 2);
    }

    #[test]
    fn four_recoveries_in_one_place_give_up() {
        let mut m = Monitor::default();
        let car = stuck();
        let mut t = 10.0;
        for _ in 0..4 {
            while m.mode == 0 {
                m.update(&car, t, Vec3::ZERO, DT);
                t += DT;
            }
            while m.mode != 0 {
                m.update(&car, t, Vec3::ZERO, DT);
                t += DT;
            }
        }
        assert!(m.take_give_up());
        assert_eq!(m, Monitor::default());
    }

    #[test]
    fn a_flipped_car_is_righted_on_its_heading() {
        let q = upright(Vec3::new(0.6, 0.8, 0.0));
        assert!((q * Vec3::Y - Vec3::Y).length() < 1e-5);
        assert!((q * Vec3::Z - Vec3::X).length() < 1e-5);
    }

    #[test]
    fn the_leg_point_is_clamped_to_its_ends() {
        assert_eq!(nearest_on_leg((10.0, 0.0), (0.0, 0.0), (5.0, 3.0)), (5.0, 0.0));
        assert_eq!(nearest_on_leg((10.0, 0.0), (0.0, 0.0), (-5.0, 3.0)), (0.0, 0.0));
        assert_eq!(nearest_on_leg((10.0, 0.0), (0.0, 0.0), (15.0, 3.0)), (10.0, 0.0));
    }

    #[test]
    fn the_launch_steers_toward_the_road() {
        // Facing −z (z row +z), the road along +x: a quarter turn, magnitude 10.
        let s = launch_steer(Vec3::X, Vec3::Z);
        assert!((s.abs() - 10.0).abs() < 1e-5);
        assert_eq!(launch_steer(-Vec3::Z, Vec3::Z), 0.0);
    }
}

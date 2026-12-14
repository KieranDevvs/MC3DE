//! Engine (SLES_537.17 FUN_00262xxx; docs/formats/vehicle-physics.md "Engine").

use super::drivetrain::Axle;
use super::transmission::Transmission;
use super::tune::EngineTune;

/// rpm → rad/s (0.10471976) and back (9.549296).
pub const RPM_TO_RAD: f32 = 0.104_719_76;
pub const RAD_TO_RPM: f32 = 9.549_296;
/// Golden-ratio torque-curve factors (+0x58 / +0x5C).
const PHI: f32 = 1.618_034;
const PHI_INV: f32 = 0.618_034;

#[derive(Clone, Debug)]
pub struct Engine {
    pub tune: EngineTune,
    /// +0x08 crankshaft speed (rad/s).
    pub omega: f32,
    /// +0x0C power (hp), +0x10 torque, +0x14 torque at OptRPM.
    pub power: f32,
    pub torque: f32,
    pub torque_opt: f32,
    /// +0x18 throttle (from the car's throttle input), +0x1C boost timer, +0x20 power scale.
    pub throttle: f32,
    pub boost_timer: f32,
    pub boost_blocked: bool,
    pub scale: f32,
    /// +0x28 vibration angle.
    pub vibration: f32,
    /// +0x2C shifting, +0x2E running, +0x30 shift timer.
    pub shifting: bool,
    pub running: bool,
    pub shift_timer: f32,
    /// +0x40 / +0x44 / +0x48 ωmax / ωopt / ωidle; +0x4C clutch-engage ramp; +0x50 / +0x54 curve constants.
    pub omega_max: f32,
    pub omega_opt: f32,
    pub omega_idle: f32,
    pub omega_engage: f32,
    k_high: f32,
    k_low: f32,
}

impl Engine {
    /// Construction (FUN_002625A8), reset (FUN_00262740) and setup (FUN_00262688).
    pub fn new(tune: EngineTune) -> Engine {
        let mut e = Engine {
            tune,
            omega: 0.0,
            power: 0.0,
            torque: 0.0,
            torque_opt: 0.0,
            throttle: 0.0,
            boost_timer: 0.0,
            boost_blocked: false,
            scale: 1.0,
            vibration: 0.0,
            shifting: true,
            running: true,
            shift_timer: 0.0,
            omega_max: 0.0,
            omega_opt: 0.0,
            omega_idle: 0.0,
            omega_engage: 0.0,
            k_high: 0.0,
            k_low: 0.0,
        };
        e.setup();
        e.reset();
        e
    }

    /// FUN_00262688: derived constants and the torque at OptRPM. With a transmission attached (always, for cars) the
    /// game evaluates it with the boost timer set to BoostDuration, i.e. at MaxHP + BoostHP.
    pub fn setup(&mut self) {
        let t = &self.tune;
        self.omega_idle = t.idle_rpm * RPM_TO_RAD;
        self.omega_opt = t.opt_rpm * RPM_TO_RAD;
        self.omega_max = t.max_rpm * RPM_TO_RAD;
        self.k_low = 746.0 / (self.omega_opt * self.omega_opt * self.omega_opt);
        let d = self.omega_max - self.omega_opt;
        self.k_high = 1.0 / (d * d);
        let saved = self.boost_timer;
        self.boost_timer = self.tune.boost_duration;
        self.torque_opt = self.curve(self.omega_opt);
        self.boost_timer = saved;
    }

    /// FUN_00262740.
    pub fn reset(&mut self) {
        self.running = true;
        self.omega = self.omega_idle;
        self.scale = 1.0;
        self.power = 0.0;
        self.torque = 0.0;
        self.shifting = true;
        self.shift_timer = 0.0;
        self.throttle = 0.0;
        self.boost_timer = 0.0;
        self.vibration = 0.0;
        self.omega_engage = self.tune.engage_rpm * RPM_TO_RAD;
        self.boost_blocked = false;
    }

    /// FUN_002628A8: MaxHP, plus BoostHP·(timer/BoostDuration) while boosting.
    pub fn horsepower(&self) -> f32 {
        if 0.0 < self.boost_timer && !self.boost_blocked {
            self.tune.max_horse_power + self.tune.boost_hp * (self.boost_timer / self.tune.boost_duration)
        } else {
            self.tune.max_horse_power
        }
    }

    /// FUN_00262910: full-throttle torque at ω.
    pub fn curve(&self, omega: f32) -> f32 {
        let hp = self.horsepower();
        let base = self.scale * hp * self.k_low * (PHI * self.omega_opt - omega) * (PHI_INV * self.omega_opt + omega);
        if omega <= self.omega_opt {
            base
        } else if self.omega_max < omega {
            0.0
        } else {
            (base * (self.omega_max - omega) * ((omega + self.omega_max) - (self.omega_opt + self.omega_opt)) * self.k_high).max(0.0)
        }
    }

    /// FUN_00262A10: engine braking toward idle.
    pub fn braking(&self) -> f32 {
        let d = self.omega_idle - self.omega;
        let sign = if 0.0 < d { 1.0 } else if d < 0.0 { -1.0 } else { 0.0 };
        sign * ((self.scale * self.horsepower() * 746.0) / self.omega_opt) * (self.omega / self.omega_opt)
    }

    /// Torque mix for the current throttle (the torque part of FUN_00262AF0).
    pub fn update_torque(&mut self) {
        self.torque = self.throttle * self.curve(self.omega) + (1.0 - self.throttle) * self.braking();
    }

    /// Free revving with the clutch out (FUN_00262AF0): ω += T/AngInertia·dt, clamped to [0, ωmax].
    pub fn free_rev(&mut self, dt: f32) {
        if self.running {
            self.omega = (self.omega + self.torque / self.tune.ang_inertia * dt).min(self.omega_max).max(0.0);
        } else {
            self.omega = 0.0;
            self.torque = 0.0;
        }
        self.omega_engage = self.tune.engage_rpm * RPM_TO_RAD;
    }

    /// End of FUN_00262AF0: power, the vibration angle, then the boost countdown. Returns the vibration drive f =
    /// AngInertia · T / T_opt (0 when T_opt ≤ 0), which the reaction torque also scales by.
    pub fn finish(&mut self, dt: f32) -> f32 {
        self.power = self.torque * self.omega * 0.001_340_482_6;
        let f = self.vibrate(dt, &mut crate::engine_sound::Lcg::default());
        if 0.0 < self.boost_timer {
            self.boost_timer -= dt;
            if self.boost_timer <= 0.0 {
                self.boost_timer = 0.0;
                self.boost_blocked = false;
            }
        }
        f
    }

    /// The vibration angle +0x28 (0x262EA0..0x262FE4; the car update's blower kit FUN_002FA328 and exhaust tips
    /// FUN_002FC628 read it): f = AngInertia · T / T_opt when T_opt > 0, else 0; the angle moves towards 0.05 · f by
    /// 0.5 · dt (stopping there), and while running adds a draw r of the shared seed DAT_006D5550 as
    /// r · 2⁻¹⁵ · 0.034906585 − 0.0174533 (±1°). Returns f.
    pub fn vibrate(&mut self, dt: f32, rand: &mut crate::engine_sound::Lcg) -> f32 {
        let f = if 0.0 < self.torque_opt { self.tune.ang_inertia * (self.torque / self.torque_opt) } else { 0.0 };
        let target = f * 0.05;
        let a = self.vibration;
        if a < target {
            self.vibration = (a + dt * 0.5).min(target);
        } else if target < a {
            self.vibration = (a - dt * 0.5).max(target);
        }
        if self.running {
            self.vibration += rand.next() as f32 * 3.0517578e-05 * 0.034_906_585 + -0.017_453_3;
        }
        f
    }

    /// FUN_00262AF0, the engine's per-frame update, with the transmission and the driven axle.
    /// Returns the body roll acceleration for FUN_0057B080 (0x26302C: −AngInertia · f, f the vibration drive of
    /// [`Engine::finish`] (the delay slot 0x263040 multiplies it in), in neutral or with the trans +0x20 flag set,
    /// when ω > 1.25·ωidle; otherwise 0).
    pub fn step(&mut self, trans: &mut Transmission, axle: &mut Axle, dt: f32) -> f32 {
        // Shift handling.
        let request = trans.shift_request;
        if request != 0 && !self.shifting && self.running {
            self.shift_timer = if request < 1 { self.tune.gcl * 0.25 } else { self.tune.gcl };
            self.shifting = true;
        }
        if self.shifting {
            if 0.0 < self.shift_timer {
                self.shift_timer -= dt;
                self.throttle = self.tune.gear_change_throttle;
                if self.shift_timer < 0.0 {
                    self.shift_timer = 0.0;
                }
            }
            if self.shift_timer == 0.0 {
                self.shifting = false;
                trans.request(0);
            } else if 0 < trans.shift_request && 2 < trans.gear {
                // An upshift ends early once the engine has dropped to the new gear's speed.
                if self.omega < (-axle.omega * trans.ratio()).abs() {
                    self.shifting = false;
                    self.shift_timer = 0.0;
                    trans.request(0);
                }
            }
        }
        self.update_torque();

        // Clutch.
        let ratio = trans.ratio();
        let mut engage = false;
        let mut disengage = false;
        if ratio == 0.0 || !self.running || trans.block_up_flag() {
            disengage = true;
        } else {
            let mut check = true;
            if (axle.omega * ratio).abs() < self.omega_idle * 0.75 {
                let v = match trans.gear {
                    2 | 0 => Some(self.throttle),
                    _ => None,
                };
                if let Some(v) = v {
                    if v < 0.1 {
                        disengage = true;
                        check = false;
                    }
                }
            }
            if check && !trans.block_up_flag() && !((axle.omega * ratio).abs() <= self.omega_idle * 1.25 && self.throttle <= 0.0) && !axle.engaged {
                engage = true;
            }
        }
        if disengage {
            axle.engaged = false;
        } else if engage {
            axle.engaged = true;
        }

        if !axle.engaged || trans.block_up_flag() {
            self.free_rev(dt);
        } else {
            // While engaged the clutch-engage speed decays to 0 at EngageRPM per second.
            let rate = self.tune.engage_rpm * RPM_TO_RAD * dt;
            if self.omega_engage < 0.0 {
                self.omega_engage = (self.omega_engage + rate).min(0.0);
            } else if 0.0 < self.omega_engage {
                self.omega_engage = (self.omega_engage - rate).max(0.0);
            }
        }
        let f = self.finish(dt);
        if (trans.gear == 1 || trans.block_up_flag()) && self.omega_idle * 1.25 < self.omega {
            -self.tune.ang_inertia * f
        } else {
            0.0
        }
    }

    pub fn rpm(&self) -> f32 {
        self.omega * RAD_TO_RPM
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn tune_350z() -> EngineTune {
        EngineTune {
            ang_inertia: 0.8,
            max_horse_power: 695.0,
            idle_rpm: 1000.0,
            opt_rpm: 6000.0,
            max_rpm: 6800.0,
            engage_rpm: 1000.0,
            gcl: 0.37,
            gear_change_throttle: 0.1,
            boost_duration: 1.3,
            boost_hp: 170.0,
        }
    }

    #[test]
    fn vibration_follows_0x262ea0() {
        let mut e = Engine::new(tune_350z());
        e.torque = e.torque_opt * 0.5;
        // Stopped engine: no jitter; the angle steps 0.5 · dt towards 0.05 · AngInertia · T / T_opt = 0.02.
        e.running = false;
        let mut r = crate::engine_sound::Lcg::new(1);
        let f = e.vibrate(1.0 / 60.0, &mut r);
        assert!((f - 0.4).abs() < 1e-6);
        assert!((e.vibration - 0.5 / 60.0).abs() < 1e-7);
        e.vibrate(1.0, &mut r);
        assert!((e.vibration - 0.02).abs() < 1e-7, "clamped at the target");
        // Running: plus r · 2⁻¹⁵ · 0.034906585 − 0.0174533 from the LCG (seed 1 → 0x0029E2C0 → r = 0x29).
        e.running = true;
        let mut r = crate::engine_sound::Lcg::new(1);
        e.vibrate(1.0, &mut r);
        let jitter = 0x29 as f32 * 3.0517578e-05 * 0.034_906_585 - 0.017_453_3;
        assert!((e.vibration - (0.02 + jitter)).abs() < 1e-7);
        // No T_opt: no drive.
        e.torque_opt = 0.0;
        assert_eq!(e.vibrate(0.0, &mut crate::engine_sound::Lcg::new(1)), 0.0);
    }

    #[test]
    fn torque_at_opt_is_power_over_speed() {
        let e = Engine::new(tune_350z());
        let w = 6000.0 * RPM_TO_RAD;
        // (φ − 1)(φ⁻¹ + 1) = 1, so the curve gives HP·746/ωopt at OptRPM.
        let expected = 695.0 * 746.0 / w;
        assert!((e.curve(w) - expected).abs() / expected < 1e-3, "{} vs {expected}", e.curve(w));
        // Setup evaluates it with full boost.
        assert!((e.torque_opt - (695.0 + 170.0) * 746.0 / w).abs() / expected < 1e-3);
    }

    #[test]
    fn torque_falls_to_zero_at_max_rpm() {
        let e = Engine::new(tune_350z());
        assert!(e.curve(6800.0 * RPM_TO_RAD).abs() < 1e-3);
        assert_eq!(e.curve(7000.0 * RPM_TO_RAD), 0.0);
        assert!(e.curve(6400.0 * RPM_TO_RAD) < e.curve(6000.0 * RPM_TO_RAD));
    }

    #[test]
    fn boost_adds_horsepower_proportionally() {
        let mut e = Engine::new(tune_350z());
        e.boost_timer = 0.65;
        assert!((e.horsepower() - (695.0 + 170.0 * 0.5)).abs() < 1e-3);
    }
}

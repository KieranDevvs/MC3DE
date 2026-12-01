//! Transmission (SLES_537.17 FUN_00266xxx / FUN_00267xxx; docs/formats/vehicle-physics.md "Transmission").
//! Gears: 0 reverse, 1 neutral, 2.. forward.

use super::engine::{Engine, RAD_TO_RPM};
use super::tune::TransTune;

/// mph → wheel rev/min factor numerator (26.822397 = 0.44704 m/s per mph · 60).
const MPH_TO_M_PER_MIN: f32 = 26.822_397;
const TAU: f32 = 6.283_185_5;

#[derive(Clone, Debug)]
pub struct Transmission {
    pub tune: TransTune,
    /// +0x10 automatic, +0x14 gear, +0x18 shift request (+1 / −1 / 0), +0x1C time since the last shift.
    pub automatic: bool,
    pub gear: i32,
    pub shift_request: i32,
    pub timer: f32,
    /// +0x20 / +0x21 upshift block / auto block.
    pub block_up: bool,
    pub block_auto: bool,
    /// +0x24 ratios, +0x48 upshift RPM, +0x6C downshift RPM on throttle, +0x90 off throttle.
    pub ratios: Vec<f32>,
    pub up: Vec<f32>,
    pub down_throttle: Vec<f32>,
    pub down_coast: Vec<f32>,
}

impl Transmission {
    /// FUN_00266BA8 / FUN_00266CB0, then FUN_00266CD8 with the engine and the drive-wheel radius.
    pub fn new(tune: TransTune, engine: &Engine, wheel_radius: Option<f32>) -> Transmission {
        let n = tune.manual_num_gears.max(3) as usize;
        let mut t = Transmission {
            tune,
            automatic: true,
            gear: 2,
            shift_request: 1,
            timer: 0.0,
            block_up: false,
            block_auto: false,
            ratios: vec![0.0; n],
            up: vec![0.0; n],
            down_throttle: vec![0.0; n],
            down_coast: vec![0.0; n],
        };
        t.compute(engine, wheel_radius);
        t
    }

    /// FUN_002670A8: engine OptRPM / wheel RPM at `mph`.
    pub fn ratio_for(mph: f32, engine: &Engine, wheel_radius: Option<f32>) -> f32 {
        let mut wheel_rpm = mph * MPH_TO_M_PER_MIN / TAU;
        if let Some(r) = wheel_radius.filter(|r| 0.0 < *r) {
            wheel_rpm /= r;
        }
        engine.omega_opt * RAD_TO_RPM / wheel_rpm
    }

    /// FUN_00266CD8: ratios and shift points.
    pub fn compute(&mut self, engine: &Engine, wheel_radius: Option<f32>) {
        let n = self.ratios.len();
        let mut r = vec![0.0f32; n];
        r[0] = -Self::ratio_for(self.tune.reverse, engine, wheel_radius);
        r[1] = 0.0;
        r[2] = Self::ratio_for(self.tune.low, engine, wheel_radius);
        let high = Self::ratio_for(self.tune.high, engine, wheel_radius);
        r[n - 1] = high;
        if 2 < n - 2 {
            let m = (n - 3) as f32;
            let q = (high / r[2]).powf(1.0 / m);
            for k in 1..(n - 3) {
                let kf = k as f32;
                let e = kf - (self.tune.gear_bias * kf * (kf - m)) / m;
                r[2 + k] = q.powf(e) * r[2];
            }
        }
        let opt_rpm = engine.omega_opt * RAD_TO_RPM;
        let max_rpm = engine.omega_max * RAD_TO_RPM;
        let mut up = vec![0.0f32; n];
        let mut dt = vec![0.0f32; n];
        let mut dc = vec![0.0f32; n];
        for i in 2..(n - 1) {
            let g = r[i + 1] / r[i];
            let mut lo = opt_rpm;
            let mut hi = max_rpm;
            if g * opt_rpm < hi {
                hi = opt_rpm / g;
            }
            // Bisection for equal power: ω·T(ω) vs gω·T(gω), RPM ↔ ω via 2π/60.
            if 1.0 < hi - lo {
                let mut mid = hi + lo;
                loop {
                    mid *= 0.5;
                    let w = mid * TAU / 60.0;
                    let wg = g * w;
                    if w * engine.curve(w) < wg * engine.curve(wg) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                    if hi - lo <= 1.0 {
                        break;
                    }
                    mid = hi + lo;
                }
            }
            let rpm = (hi + lo) * 0.5;
            up[i] = (1.0 - self.tune.upshift_bias) * rpm;
            dt[i + 1] = g * (1.0 - self.tune.downshift_bias_min) * rpm;
            dc[i + 1] = g * (1.0 - self.tune.downshift_bias_max) * rpm;
        }
        up[n - 1] = max_rpm;
        dt[2] = 0.0;
        dc[2] = 0.0;
        self.ratios = r;
        self.up = up;
        self.down_throttle = dt;
        self.down_coast = dc;
    }

    pub fn count(&self) -> i32 {
        self.ratios.len() as i32
    }

    pub fn ratio(&self) -> f32 {
        self.ratios[self.gear as usize]
    }

    /// FUN_002674F0.
    pub fn set_gear(&mut self, gear: i32) -> i32 {
        if gear != self.gear && (!self.automatic || gear < self.count()) {
            self.timer = 0.0;
            if self.gear < gear {
                self.request(1);
            } else if gear < self.gear {
                self.request(-1);
            }
            self.gear = gear;
        }
        self.gear
    }

    /// FUN_002674D8.
    pub fn request(&mut self, dir: i32) {
        self.shift_request = dir;
        if dir != 0 {
            self.timer = 0.0;
        }
    }

    /// FUN_00267128 (shift up).
    pub fn shift_up(&mut self) -> i32 {
        if !self.automatic {
            if self.gear < self.count() - 1 {
                self.set_gear(self.gear + 1);
            }
        } else if self.gear < 2 {
            self.set_gear(self.gear + 1);
        }
        self.gear
    }

    /// FUN_002671A8 (shift down).
    pub fn shift_down(&mut self) -> i32 {
        if !self.automatic {
            if 3 <= self.gear {
                self.set_gear(self.gear - 1);
            }
        } else if self.gear < 2 {
            if 1 <= self.gear {
                self.set_gear(0);
            }
        } else {
            self.set_gear(1);
        }
        self.gear
    }

    /// FUN_00267230. `slips` / `contacts`: per-wheel skid value (+0x168) and contact (+0x171).
    pub fn auto_shift(&mut self, engine: &Engine, slips: &[f32], contacts: &[bool], dt: f32) {
        if self.automatic && 1 < self.gear && !self.block_auto && self.tune.gear_change_time < self.timer && self.shift_request == 0 {
            let gripping = slips.iter().any(|s| *s < 0.9);
            let grounded = contacts.iter().any(|c| *c);
            let rpm = engine.rpm();
            let mut shifted = false;
            if self.gear < self.count() - 1 && self.up[self.gear as usize] < rpm && grounded && gripping && !self.block_up {
                self.set_gear(self.gear + 1);
                shifted = true;
            }
            if !shifted && 2 < self.gear {
                let mut left = self.tune.max_downshifts - 1;
                while 0 <= left {
                    let threshold = if engine.throttle == 0.0 { self.down_coast[self.gear as usize] } else { self.down_throttle[self.gear as usize] };
                    if threshold <= engine.rpm() || !grounded {
                        break;
                    }
                    self.set_gear(self.gear - 1);
                    left -= 1;
                    if self.gear < 3 {
                        break;
                    }
                }
            }
        }
        self.timer += dt;
    }
}

#[cfg(test)]
mod tests {
    use super::super::engine::Engine;
    use super::super::tune::{EngineTune, TransTune};
    use super::*;

    fn engine() -> Engine {
        Engine::new(EngineTune {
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
        })
    }

    fn trans() -> TransTune {
        TransTune {
            manual_num_gears: 8,
            reverse: 45.0,
            low: 40.0,
            high: 170.0,
            upshift_bias: 0.04,
            downshift_bias_min: 0.14,
            downshift_bias_max: 0.15,
            max_downshifts: 4,
            gear_bias: 0.75,
            gear_change_time: 0.8,
        }
    }

    #[test]
    fn ratios_follow_design_speeds_and_bias() {
        let e = engine();
        let t = Transmission::new(trans(), &e, Some(0.33));
        // First gear: OptRPM at 40 mph with a 0.33 m wheel.
        let wheel_rpm = 40.0 * MPH_TO_M_PER_MIN / TAU / 0.33;
        assert!((t.ratios[2] - 6000.0 / wheel_rpm).abs() < 0.01 * t.ratios[2]);
        assert!(t.ratios[0] < 0.0 && t.ratios[1] == 0.0);
        // Ratios fall monotonically through the forward gears.
        for i in 2..7 {
            assert!(t.ratios[i + 1] < t.ratios[i]);
        }
        // Top gear keeps OptRPM at 170 mph.
        assert!((t.ratios[7] - Transmission::ratio_for(170.0, &e, Some(0.33))).abs() < 1e-4);
    }

    #[test]
    fn shift_points_sit_between_opt_and_max() {
        let e = engine();
        let t = Transmission::new(trans(), &e, Some(0.33));
        for i in 2..7 {
            assert!(t.up[i] > 5000.0 && t.up[i] <= 6800.0, "up[{i}] = {}", t.up[i]);
            assert!(t.down_throttle[i + 1] < t.up[i]);
        }
        assert_eq!(t.up[7], 6800.0);
    }

    #[test]
    fn manual_shifts_stay_between_first_and_top() {
        let e = engine();
        let mut t = Transmission::new(trans(), &e, Some(0.33));
        t.automatic = false;
        t.set_gear(2);
        for _ in 0..20 {
            t.shift_up();
        }
        assert_eq!(t.gear, t.count() - 1);
        for _ in 0..20 {
            t.shift_down();
        }
        // FUN_002671A8 manual: only from gear 3 up, so never below first (2).
        assert_eq!(t.gear, 2);
        // Automatic: down from first goes to neutral, then reverse; up from reverse to neutral, then first.
        t.automatic = true;
        assert_eq!((t.shift_down(), t.shift_down(), t.shift_up(), t.shift_up()), (1, 0, 1, 2));
    }
}

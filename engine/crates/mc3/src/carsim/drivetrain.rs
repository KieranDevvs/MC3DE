//! Drivetrain / Freetrain axle solver (SLES_537.17 FUN_00261BA0; docs/formats/vehicle-physics.md "Drivetrain").

use super::engine::Engine;
use super::transmission::Transmission;
use super::tune::DrivetrainTune;
use super::wheel::{DT, Linear, Wheel};

/// Limited-slip constants: DAT_00615B5C (split at standstill), DAT_00615B60 (split at speed), DAT_00615B64 (speed).
const LSD_SLOW: f32 = 1.25;
const LSD_FAST: f32 = 1.03;
const LSD_SPEED: f32 = 50.0;

#[derive(Clone, Debug)]
pub struct Axle {
    pub tune: DrivetrainTune,
    /// Wheel indices into the car's wheel list (in pair order: left/right per axle).
    pub wheels: Vec<usize>,
    /// +0x0C clutch engaged (engine coupled), +0x30 ω, +0x34 differential split.
    pub engaged: bool,
    pub driven: bool,
    pub omega: f32,
    pub split: f32,
}

impl Axle {
    pub fn new(tune: DrivetrainTune, wheels: Vec<usize>, driven: bool) -> Axle {
        Axle { tune, wheels, engaged: false, driven, omega: 0.0, split: 1.0 }
    }

    /// FUN_00261B38.
    pub fn reset(&mut self) {
        self.omega = 0.0;
        self.split = 1.0;
    }

    /// FUN_00261BA0. `engine` is passed when this axle is the driven one (the clutch state decides coupling).
    pub fn solve(&mut self, wheels: &mut [Wheel], mut engine: Option<&mut Engine>, trans: Option<&Transmission>) {
        let n = self.wheels.len();
        if n == 0 {
            self.reset();
            return;
        }
        // 1. Brake torque.
        let coef = if self.omega == 0.0 { self.tune.brake_static_coef } else { self.tune.brake_dynamic_coef };
        let mut brake = 50.0;
        for &i in &self.wheels {
            brake += coef * wheels[i].brake;
        }
        // 2. Drive torque.
        let coupled = self.engaged && self.driven;
        let mut drive = 0.0;
        if let (Some(e), Some(t)) = (engine.as_deref(), trans) {
            if coupled && !t.block_up_flag() {
                drive = e.torque * t.ratio();
            }
        }
        for &i in &self.wheels {
            drive -= wheels[i].reaction;
        }
        // 3. Locking.
        let mut locked = false;
        let total;
        if self.omega == 0.0 {
            total = if 0.0 <= drive { (drive - brake).max(0.0) } else { (drive + brake).min(0.0) };
            if total == 0.0 {
                locked = true;
            }
        } else {
            let b = if 0.0 < self.omega { brake } else { brake * -1.0 };
            locked = drive.abs() <= b.abs();
            total = b + drive;
        }
        // 4. Inertia.
        let inertia = match (engine.as_deref(), trans) {
            (Some(e), Some(t)) if coupled && t.ratio() != 0.0 => e.tune.ang_inertia * t.ratio() * t.ratio() + 0.02,
            _ => 25.0,
        };
        // 5. Linearise.
        let mut lin: Vec<Linear> = self.wheels.iter().map(|&i| wheels[i].linearise(total)).collect();
        let mut n_torque = -total;
        // 6. Limited slip.
        let old = self.split;
        let mut inv = 1.0 / old;
        if 1.0 < LSD_SLOW {
            if n < 2 || (self.omega < 0.001 && -0.001 < self.omega) {
                inv = 1.0;
                self.split = 1.0;
            } else {
                let w = self.omega.abs();
                let lim = if LSD_SPEED <= w { LSD_FAST } else { ((LSD_SPEED - w) * LSD_SLOW + w * LSD_FAST) * (1.0 / LSD_SPEED) };
                let (mut sumk, mut dsum) = (0.0, 0.0);
                let mut i = 0;
                while i < n - 1 {
                    sumk += lin[i].k + lin[i + 1].k;
                    dsum += wheels[self.wheels[i]].reaction - wheels[self.wheels[i + 1]].reaction;
                    i += 2;
                }
                // As in the disassembly (0x261F9C): divided by ω·(Σk + I). Ghidra shows a reused variable here.
                let mut s = old + dsum / (self.omega * (sumk + self.tune.ang_inertia));
                let mut clamped = lim;
                if s <= lim {
                    clamped = s;
                    if s < 1.0 / lim {
                        clamped = 1.0 / lim;
                    }
                }
                s = (old * 9.0 + clamped) * 0.1;
                self.split = s;
                inv = 1.0 / s;
                n_torque -= (old - s) * self.omega * sumk;
                let mut i = 0;
                while i < n - 1 {
                    lin[i].k *= s;
                    lin[i].k_after *= s;
                    lin[i].omega_sat *= inv;
                    lin[i + 1].k *= inv;
                    lin[i + 1].k_after *= inv;
                    lin[i + 1].omega_sat *= s;
                    i += 2;
                }
            }
        }
        // 7. Implicit step with saturating wheels.
        let mut k_sum = self.tune.ang_inertia + lin.iter().map(|l| l.k).sum::<f32>();
        let mut current = self.omega;
        let mut next = 0.0;
        for _ in 0..=n {
            next = (n_torque / (inertia + k_sum * DT)) * DT + current;
            let (j, sat) = if total < 0.0 {
                let (j, sat) = lin.iter().enumerate().map(|(j, l)| (j, l.omega_sat)).fold((usize::MAX, 1e9), |a, b| if b.1 < a.1 { b } else { a });
                if next <= sat {
                    break;
                }
                if j == usize::MAX {
                    break;
                }
                lin[j].omega_sat = 1e11;
                (j, sat)
            } else {
                let (j, sat) = lin.iter().enumerate().map(|(j, l)| (j, l.omega_sat)).fold((usize::MAX, -1e10), |a, b| if a.1 < b.1 { b } else { a });
                if sat <= next {
                    break;
                }
                if j == usize::MAX {
                    break;
                }
                lin[j].omega_sat = -1e11;
                (j, sat)
            };
            n_torque -= (sat - current) * k_sum;
            k_sum = k_sum - lin[j].k + lin[j].k_after;
            current = sat;
        }
        // 8. A locked axle whose speed would change sign stops.
        if locked && ((next < 0.0 && 0.0 < self.omega) || (self.omega < 0.0 && 0.0 < next)) {
            next = 0.0;
        }
        self.omega = next;
        // 9. Engine coupling.
        if let (Some(e), Some(t)) = (engine.as_deref_mut(), trans) {
            if coupled && t.ratio() != 0.0 {
                let ratio = t.ratio();
                let half_idle = e.omega_idle * 0.5;
                let mut target = -self.omega * ratio;
                if target < half_idle {
                    self.omega = -half_idle / ratio;
                    target = half_idle;
                } else if e.omega_max < target {
                    self.omega = -e.omega_max / ratio;
                    target = e.omega_max;
                }
                let floor = e.omega_idle + (e.omega_engage - e.omega_idle) * e.throttle;
                if target < floor {
                    target = floor;
                }
                let rate = e.torque_opt / e.tune.ang_inertia * DT;
                if e.omega < target {
                    e.omega = (e.omega + rate).min(target);
                } else if target < e.omega {
                    e.omega = (e.omega - rate).max(target);
                }
            }
        }
        // 10. Wheel spin.
        let mut i = 0;
        while i + 1 < n {
            wheels[self.wheels[i]].spin = self.omega * self.split;
            wheels[self.wheels[i + 1]].spin = self.omega * inv;
            i += 2;
        }
        if n % 2 == 1 {
            wheels[self.wheels[n - 1]].spin = self.omega;
        }
    }
}

impl Transmission {
    /// The +0x20 flag the drivetrain and clutch test ("upshift block" in the transmission notes).
    pub fn block_up_flag(&self) -> bool {
        self.block_up
    }
}

#[cfg(test)]
mod tests {
    use super::super::engine::{Engine, tests::tune_350z};
    use super::super::transmission::Transmission;
    use super::super::tune::{DrivetrainTune, TransTune};
    use super::super::wheel::{Wheel, tests::tune};
    use super::*;
    use glam::Vec3;

    #[test]
    fn full_throttle_in_first_spins_the_driven_axle_up() {
        let mut engine = Engine::new(tune_350z());
        let mut trans = Transmission::new(
            TransTune { manual_num_gears: 8, reverse: 45.0, low: 40.0, high: 170.0, upshift_bias: 0.04, downshift_bias_min: 0.14, downshift_bias_max: 0.15, max_downshifts: 4, gear_bias: 0.75, gear_change_time: 0.8 },
            &engine,
            Some(0.3),
        );
        let mut wheels: Vec<Wheel> = (0..2).map(|i| Wheel::new(tune(), false, Vec3::new(if i == 0 { -0.8 } else { 0.8 }, 0.0, 1.3))).collect();
        for w in &mut wheels {
            w.set_preload(3500.0, 19.6);
            w.suspend(0.0, 1.0, true);
            w.contact = true;
            w.set_contact(Vec3::Y, Vec3::X, Vec3::ZERO);
        }
        let mut axle = Axle::new(DrivetrainTune { ang_inertia: 1.0, brake_dynamic_coef: 1.0, brake_static_coef: 1.0 }, vec![0, 1], true);
        engine.throttle = 1.0;
        for _ in 0..30 {
            engine.throttle = 1.0;
            engine.step(&mut trans, &mut axle, DT);
            axle.solve(&mut wheels, Some(&mut engine), Some(&trans));
            for w in &mut wheels {
                let _ = w.tyre_force();
            }
        }
        assert!(axle.engaged, "clutch engages under throttle");
        assert!(axle.omega < 0.0, "forward spin is negative (engine speed = -axle speed x ratio): {}", axle.omega);
        assert!(engine.omega >= engine.omega_idle * 0.5);
        assert_eq!(wheels[0].spin, axle.omega * axle.split);
    }
}

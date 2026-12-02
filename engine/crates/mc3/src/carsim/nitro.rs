//! The nitro (`vehZone`, car +0x180; abilities.md "Run-time object"): charges from the car-sim tune's +0x80 sub-tune
//! (reset FUN_002DA428), the NITRO action's activation (FUN_002DA558 can-fire, FUN_002DA940), the per-frame update
//! FUN_002DA5C0 (the push along the car and the camera FOV value) and its end (FUN_002DA8B8 / FUN_002DA900).
//!
//! Not ported: the speech / sound events and the exhaust flames (owner +8 → +0x214, FUN_002ED7D0 / 7F0 / 800), the
//! race checkpoints' top-up FUN_002DA470 and the unlimited-nitro flag DAT_0061624E.

use super::tune::NitroTune;
use glam::Vec3;

#[derive(Clone, Debug)]
pub struct Nitro {
    pub tune: NitroTune,
    /// +0x0E: the most charges held so far; +0x10: the cap (constructor FUN_002DA3B8: 100).
    pub max_held: i32,
    pub cap: i32,
    /// +0x12.
    pub charges: i32,
    /// +0x14: the FOV value at rest (0, never written); +0x18: the camera FOV add.
    pub fov_rest: f32,
    pub fov: f32,
    /// +0x1C: the burn left (1 → 0); +0x20: firing.
    pub timer: f32,
    pub active: bool,
}

impl Nitro {
    pub fn new(tune: NitroTune) -> Nitro {
        let mut n = Nitro { tune, max_held: 0, cap: 100, charges: 0, fov_rest: 0.0, fov: 0.0, timer: 0.0, active: false };
        n.reset();
        n
    }

    /// FUN_002DA428 (the car reset FUN_002DC090, the race setup 0x3E7B40): charges = min(cap, NitrosMax).
    pub fn reset(&mut self) {
        let c = self.cap.min(self.tune.nitros_max);
        self.max_held = self.max_held.max(c);
        self.charges = c;
        self.fov = 0.0;
        self.timer = 0.0;
        self.active = false;
    }

    /// FUN_002DA558: a charge left, not stuck (FUN_002DA4C8) and not firing.
    pub fn can_fire(&self, stuck: bool) -> bool {
        0 < self.charges && !stuck && !self.active
    }

    /// FUN_002DA940(obj, 1): firing, burn 1, one charge spent.
    pub fn fire(&mut self) {
        self.active = true;
        self.timer = 1.0;
        self.charges -= 1;
    }

    /// FUN_002DA900: stop firing.
    fn stop(&mut self) {
        self.active = false;
        self.timer = 0.0;
    }

    /// FUN_002DA5C0 once a frame (`dt` = DAT_00618E20). Returns the force for the body (FUN_0057AFB0): while firing,
    /// −burn^NitroBoostExp · NitroBoostAmount · mass (car +0x70) · (wheels down / wheel count) · gear sign
    /// (FUN_0025FA00: forward 1, neutral 0, reverse −1) along the car's z row; the burn falls by dt / NitroBoostTime
    /// and firing ends at 0 or when the car is stuck. The camera value moves to NitroFOV at NitroFOV / +0x14 per
    /// second while firing and back to rest at NitroFOV / +0x18 per second otherwise.
    pub fn update(&mut self, dt: f32, z_row: Vec3, mass: f32, ground_ratio: f32, gear_sign: f32, stuck: bool) -> Vec3 {
        let t = self.tune.clone();
        let approach = |v: f32, target: f32, rate: f32| {
            if v < target {
                (v + rate * dt).min(target)
            } else if target < v {
                (v - rate * dt).max(target)
            } else {
                v
            }
        };
        if !self.active {
            if self.fov != self.fov_rest && 0.0 < t.n18 {
                self.fov = approach(self.fov, self.fov_rest, t.nitro_fov / t.n18);
            }
            return Vec3::ZERO;
        }
        self.timer -= dt / t.nitro_boost_time;
        if self.timer <= 0.0 || stuck {
            self.stop();
        }
        let push = -self.timer.max(0.0).powf(t.nitro_boost_exp) * t.nitro_boost_amount;
        let force = z_row * (push * mass * ground_ratio * gear_sign);
        if 0.0 < t.n14 {
            self.fov = approach(self.fov, t.nitro_fov, t.nitro_fov / t.n14);
        }
        force
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn z350() -> NitroTune {
        NitroTune { nitros_max: 1, nitro_boost_exp: 2.0, nitro_boost_amount: 50.0, nitro_boost_time: 2.5, nitro_fov: 30.0, n14: 1.0, n18: 2.0 }
    }

    #[test]
    fn nitro_burns_one_charge() {
        let mut n = Nitro::new(z350());
        assert_eq!(n.charges, 1);
        assert!(n.can_fire(false));
        n.fire();
        assert!(!n.can_fire(false));
        // First frame: burn 1 − (1/60)/2.5, pushing forward (−z) at burn² · 50 · mass in a forward gear.
        let f = n.update(1.0 / 60.0, Vec3::Z, 1420.0, 1.0, 1.0, false);
        let b = 1.0 - 1.0 / 150.0;
        assert!((f.z + b * b * 50.0 * 1420.0).abs() < 1.0, "{f}");
        // The FOV add rises at 30 per second.
        assert!((n.fov - 0.5).abs() < 1e-4);
        for _ in 0..200 {
            n.update(1.0 / 60.0, Vec3::Z, 1420.0, 1.0, 1.0, false);
        }
        assert!(!n.active);
        assert_eq!(n.charges, 0);
        // After the burn the FOV falls back at 15 per second.
        assert!(n.fov < 30.0);
        n.reset();
        assert_eq!((n.charges, n.fov), (1, 0.0));
    }
}

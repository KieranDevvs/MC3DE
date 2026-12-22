//! The nitro (`vehZone`, car +0x180; abilities.md "Run-time object"): charges from the car-sim tune's +0x80 sub-tune
//! (reset FUN_002DA428), the NITRO action's activation (FUN_002DA558 can-fire, FUN_002DA940), the per-frame update
//! FUN_002DA5C0 (the push along the car and the camera FOV value) and its end (FUN_002DA8B8 / FUN_002DA900).
//!
//! The exhaust flames (owner +8 → +0x214, the effect object; particles.md "Car exhaust effect") are driven by the calls
//! the nitro makes on it, kept in [`Nitro::fx`] for the effect to take ([`crate::exhaust::ExhaustFx::apply`]).
//!
//! The sounds, the statistics and the unlimited-nitro flag DAT_0061624E are the owner's (`vehicle.rs`, `sound.rs`).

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
    /// The exhaust effect calls since the effect last took them: the last value written to its +0x92 (FUN_002ED7D0
    /// sets it, FUN_002ED800 clears it) and whether +0x91 was set (FUN_002ED7D0 / FUN_002ED7F0, the puff).
    pub fx: NitroFx,
}

/// The nitro's writes to the exhaust effect (owner +8 → +0x214), applied in the effect's next frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NitroFx {
    pub firing: Option<bool>,
    pub edge: bool,
}

impl Nitro {
    pub fn new(tune: NitroTune) -> Nitro {
        let mut n = Nitro { tune, max_held: 0, cap: 100, charges: 0, fov_rest: 0.0, fov: 0.0, timer: 0.0, active: false, fx: NitroFx::default() };
        n.reset();
        n
    }

    /// FUN_002DA428 (the car reset FUN_002DC090, the race setup 0x3E7B40): charges = min(cap, NitrosMax), the
    /// FOV value, the burn and the firing flag cleared. It does not touch the exhaust effect, so a flame left on
    /// (+0x92) burns on until something clears it (FUN_002ED800, or the effect's reset FUN_002ED0B8).
    pub fn reset(&mut self) {
        let c = self.cap.min(self.tune.nitros_max);
        self.max_held = self.max_held.max(c);
        self.charges = c;
        self.fov = 0.0;
        self.timer = 0.0;
        self.active = false;
    }

    /// FUN_002DA470, on a lap (the players' FUN_003F3608, all but the last; the AI's FUN_003F3878, every one) and on an
    /// AI racer's give-up reset (FUN_00403118): the charges raised to min(cap, NitrosMax), never lowered; a burn goes on.
    pub fn top_up(&mut self) {
        self.charges = self.charges.max(self.cap.min(self.tune.nitros_max));
    }

    /// FUN_002DA558: a charge left, not stuck (FUN_002DA4C8) and not firing.
    pub fn can_fire(&self, stuck: bool) -> bool {
        0 < self.charges && !stuck && !self.active
    }

    /// FUN_002DA940(obj, 1): firing, burn 1, one charge spent; with the second argument set (every in-race caller:
    /// FUN_002DABC0 at 0x2DABDC) and the owner's render object +0x9C set, FUN_002ED7D0 on the effect: +0x92 = 1
    /// and +0x91 = 1 (the start's puff). (The garage's call at 0x337EC4 passes 0 and leaves the effect alone.)
    pub fn fire(&mut self) {
        self.active = true;
        self.timer = 1.0;
        self.charges -= 1;
        self.fx.firing = Some(true);
        self.fx.edge = true;
    }

    /// FUN_002DA900: stop firing (+0x20 / +0x1C cleared) and FUN_002ED800 on the effect (+0x92 = 0, no puff). The
    /// vehicle update FUN_002DDBD8 calls it every frame the car is not in free driving (0x2DE054).
    pub fn halt(&mut self) {
        self.active = false;
        self.timer = 0.0;
        self.fx.firing = Some(false);
    }

    /// FUN_002DA8B8, the burn's end: [`Self::halt`], then FUN_002ED7F0 on the effect (+0x91 = 1, the end's puff).
    fn stop(&mut self) {
        self.halt();
        self.fx.edge = true;
    }

    /// The effect's share: the calls since the last take.
    pub fn take_fx(&mut self) -> NitroFx {
        std::mem::take(&mut self.fx)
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
    fn a_lap_tops_the_charges_up() {
        let mut n = Nitro::new(NitroTune { nitros_max: 3, ..z350() });
        n.fire();
        n.top_up();
        assert_eq!((n.charges, n.active), (3, true));
        // More than the maximum (a pickup's) stays.
        n.charges = 5;
        n.top_up();
        assert_eq!(n.charges, 5);
        // The AI's session cap holds.
        (n.cap, n.charges) = (1, 0);
        n.top_up();
        assert_eq!(n.charges, 1);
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

    /// FUN_002DA940 / FUN_002DA8B8 / FUN_002DA900 / FUN_002DA428 and the effect's +0x92 / +0x91.
    #[test]
    fn nitro_drives_the_exhaust_flags() {
        let mut n = Nitro::new(z350());
        n.fire();
        assert_eq!(n.take_fx(), NitroFx { firing: Some(true), edge: true });
        assert_eq!(n.take_fx(), NitroFx::default());
        // The burn's end clears +0x92 and sets +0x91 (FUN_002ED800, FUN_002ED7F0).
        for _ in 0..200 {
            n.update(1.0 / 60.0, Vec3::Z, 1420.0, 1.0, 1.0, false);
        }
        assert_eq!(n.take_fx(), NitroFx { firing: Some(false), edge: true });
        // FUN_002DA900 alone: +0x92 cleared, no puff.
        n.reset();
        n.fire();
        n.take_fx();
        n.halt();
        assert!(!n.active);
        assert_eq!(n.take_fx(), NitroFx { firing: Some(false), edge: false });
        // The reset leaves the effect alone.
        n.fire();
        n.take_fx();
        n.reset();
        assert!(!n.active);
        assert_eq!(n.take_fx(), NitroFx::default());
    }
}

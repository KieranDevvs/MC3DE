//! The Zone handling blend (owner +0x48; V-09 / X-10, abilities.md "Zone handling").
//!
//! The player set-up FUN_0050BDF8 builds a 12-byte object at owner +0x48 (constructor 0x2E1A30, reset FUN_002E1A88,
//! update FUN_002E1A98 empty): +0 the owner, +4 "active" (ability state 3) and +8 the ability's active blend
//! (component +0x28), both written by the ability update FUN_00510500 (0x510598..0x5105C4) every frame. The owner
//! update FUN_002C35F8 (0x2C4140..) then, offline (DAT_00619D5C +0x10 < 0) and while the player's ability is Zone
//! (component +0x30 = 0) in state 3, runs FUN_002E1AE8(blend, pack root +0x44, owner): the car's live tunes move a
//! fraction `blend` of the way to the pack's Zone handling block (tag 0x7A1C78, fields registered by FUN_002E1D60), and
//! the car config's re-apply bit (+4 |= 0x80) is set; once Zone is no longer active that bit re-blends the tunes from
//! the pack (FUN_002E2290 / FUN_002E2300 / FUN_002E01F8 / FUN_002E3C08), which `Car::zone_handling_step` restores
//! from the loaded tune.

use super::arcade::ArcadeTune;
use super::car::CarSim;
use glam::Vec3;
use serde::Deserialize;

/// The pack's Zone handling block (pack root +0x44, tag 0x7A1C78; FUN_002E1D60's keywords at 0x649953..).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ZoneHandlingTune {
    /// +0x0C (copied, not blended).
    pub center_of_mass: [f32; 3],
    /// +0x18 → the car tune's +0x94 (`W94`, the steering factor at speed).
    #[serde(rename = "SSSValue")]
    pub sss_value: f32,
    /// +0x1C / +0x20 → both wheel tunes' StaticFric / SlidingFric.
    pub static_fric: f32,
    pub sliding_fric: f32,
    /// +0x24 / +0x28 → the front wheel tune's OptimumSlipPercent / SteeringLimit.
    pub opt_slip_percent: f32,
    pub steering_limit: f32,
    /// +0x2C..+0x3C → the arcade tune's TurnBias (when > 0), TurnFactor, Turn, TurnLimit, TurnDamp.
    pub turn_bias: f32,
    pub turn_factor: f32,
    pub turn_torque: f32,
    pub turn_limit: f32,
    pub turn_damp: f32,
    /// +0x40..+0x50 → LeanFactor, Lean, LeanLimit, LeanDamp, LeanRate (each only when > 0).
    pub lean_factor: f32,
    pub lean_torque: f32,
    pub lean_limit: f32,
    pub lean_damp: f32,
    pub lean_rate: f32,
}

/// Owner +0x48.
#[derive(Clone, Debug, Default)]
pub struct ZoneHandling {
    /// +4: the ability is in state 3 (written by FUN_00510500; nothing else reads it).
    pub active: bool,
    /// +8: the ability's active blend.
    pub blend: f32,
    /// The car config's re-apply bit (+4 & 0x80) as this object leaves it.
    pub reapply: bool,
}

impl ZoneHandling {
    /// FUN_002E1A88 (the owner reset FUN_002C2FF0 at 0x2C3158 and both recoveries, 0x2C3C34 / 0x2C3D2C).
    pub fn reset(&mut self) {
        self.blend = 0.0;
        self.active = false;
    }
}

fn toward(a: &mut f32, b: f32, t: f32) {
    *a += (b - *a) * t;
}

/// FUN_002E1AE8(t, tune, owner): the live tunes a fraction `t` of the way to `z` (per update, so a held blend closes
/// in geometrically).
pub fn apply(z: &ZoneHandlingTune, t: f32, sim: &mut CarSim, arcade: Option<&mut ArcadeTune>) {
    sim.tune.center_of_mass = z.center_of_mass;
    toward(&mut sim.tune.w94, z.sss_value, t);
    let (f, r) = (&mut sim.tune.wheel_front, &mut sim.tune.wheel_back);
    toward(&mut f.static_fric, z.static_fric, t);
    toward(&mut f.sliding_fric, z.sliding_fric, t);
    toward(&mut r.static_fric, z.static_fric, t);
    toward(&mut r.sliding_fric, z.sliding_fric, t);
    toward(&mut f.optimum_slip_percent, z.opt_slip_percent, t);
    toward(&mut f.steering_limit, z.steering_limit, t);
    // The wheels point at the tunes (+0x54 / +0x58); the port's wheels hold copies.
    let (front, back) = (sim.tune.wheel_front.clone(), sim.tune.wheel_back.clone());
    for w in &mut sim.wheels {
        let t = if w.front { &front } else { &back };
        w.tune.static_fric = t.static_fric;
        w.tune.sliding_fric = t.sliding_fric;
        w.tune.optimum_slip_percent = t.optimum_slip_percent;
        w.tune.steering_limit = t.steering_limit;
    }
    if let Some(a) = arcade {
        if 0.0 < z.turn_bias {
            toward(&mut a.turn_bias, z.turn_bias, t);
        }
        toward(&mut a.turn_factor, z.turn_factor, t);
        toward(&mut a.turn, z.turn_torque, t);
        toward(&mut a.turn_limit, z.turn_limit, t);
        toward(&mut a.turn_damp, z.turn_damp, t);
        for (v, k) in [
            (&mut a.lean_factor, z.lean_factor),
            (&mut a.lean, z.lean_torque),
            (&mut a.lean_limit, z.lean_limit),
            (&mut a.lean_damp, z.lean_damp),
            (&mut a.lean_rate, z.lean_rate),
        ] {
            if 0.0 < k {
                toward(v, k, t);
            }
        }
    }
    // FUN_002DDB98(car, (car +0x5C x, tune y, tune z)): the centre of mass only, no new static loads.
    sim.cog = Vec3::new(sim.cog.x, z.center_of_mass[1], z.center_of_mass[2]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blend_moves_each_field_by_the_fraction() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio/vehicles/vp_350z_04.physics.json");
        let Ok(p) = super::super::tune::CarPhysics::load(&path) else { return };
        let z = p.zone_handling.clone().expect("the 350Z's pack has its Zone handling block");
        let mut sim = CarSim::new(p.stock.clone(), &[(true, Vec3::new(-0.8, 0.3, -1.3)), (true, Vec3::new(0.8, 0.3, -1.3)), (false, Vec3::new(-0.8, 0.3, 1.3)), (false, Vec3::new(0.8, 0.3, 1.3))]);
        let mut a = p.stock.arcade.clone().unwrap_or_default();
        let (w94, fric, turn, lean, x) = (sim.tune.w94, sim.tune.wheel_back.static_fric, a.turn, a.lean, sim.cog.x);
        apply(&z, 0.5, &mut sim, Some(&mut a));
        assert_eq!(sim.tune.w94, w94 + (z.sss_value - w94) * 0.5);
        assert_eq!(sim.tune.wheel_back.static_fric, fric + (z.static_fric - fric) * 0.5);
        assert!(sim.wheels.iter().all(|w| w.tune.static_fric == if w.front { sim.tune.wheel_front.static_fric } else { sim.tune.wheel_back.static_fric }));
        assert_eq!(a.turn, turn + (z.turn_torque - turn) * 0.5);
        assert_eq!(a.lean, if 0.0 < z.lean_torque { lean + (z.lean_torque - lean) * 0.5 } else { lean });
        assert_eq!(sim.cog, Vec3::new(x, z.center_of_mass[1], z.center_of_mass[2]));
    }

    #[test]
    fn a_contact_lowers_the_centre_of_mass_and_the_frame_brings_it_back() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio/vehicles/vp_350z_04.physics.json");
        let Ok(p) = super::super::tune::CarPhysics::load(&path) else { return };
        let mut sim = CarSim::new(p.stock.clone(), &[(true, Vec3::new(-0.8, 0.3, -1.3)), (false, Vec3::new(0.8, 0.3, 1.3))]);
        let y = sim.tune.center_of_mass[1];
        // FUN_002DCF20: 5·y a second down, to 0.001 and no further.
        sim.ease_com_height(0.001, 5.0);
        assert!((sim.cog.y - y * (1.0 - 5.0 / 60.0)).abs() < 1e-6);
        for _ in 0..20 {
            sim.ease_com_height(0.001, 5.0);
        }
        assert_eq!(sim.cog.y, 0.001);
        // FUN_002DF0C8: 2·y a second back, so half a second.
        for _ in 0..28 {
            sim.wrapper_kinematics(true, 1.0, Vec3::ZERO);
        }
        assert!(sim.cog.y < y);
        for _ in 0..4 {
            sim.wrapper_kinematics(true, 1.0, Vec3::ZERO);
        }
        assert_eq!(sim.cog.y, y);
        sim.ease_com_height(0.001, 5.0);
        sim.car_reset();
        assert_eq!(sim.cog.y, y);
    }
}

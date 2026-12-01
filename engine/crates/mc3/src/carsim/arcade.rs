//! The vehCarSim arcade layer (FUN_002D53E0; docs/formats/vehicle-arcade.md).
//!
//! Ported: branch F (turn assist: simple and yaw-rate servo; Spin180 / Reverse180) and the pivot-torque helper
//! FUN_0059D0E8. Not ported yet (GU-17): A (burnout yaw, brake-drift; needs the burnout amount car +0x150),
//! C (drift thrust; needs car +0x148), D (lean; needs the stunt input struct), E (wheelie; its enabling flag
//! depends on an untraced field), G (burnout wobble), H (air control; needs the stunt button and the car's
//! vtable +0x38 value).

use super::car::CarSim;
use glam::{Mat3, Quat, Vec3};
use rapier3d::prelude::*;
use serde::Deserialize;

/// Arcade tune (FUN_002D85A0 fields used by the ported branches).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ArcadeTune {
    pub turn: f32,
    pub drift: f32,
    pub spin180: f32,
    pub reverse180: f32,
    pub turn_factor: f32,
    pub turn_limit: f32,
    pub turn_damp: f32,
    pub turn_bias: f32,
}

/// Feature flags (vehCarSim +0x14): base init FUN_0059CEE8 sets 0x70001; the player-car path (0x50C32C) adds
/// 0x80000 and keeps 0x10000.
pub const FLAG_SPIN180: u32 = 0x10000;
pub const PLAYER_FLAGS: u32 = 0x70001 | 0x80000;

#[derive(Clone, Debug)]
pub struct Arcade {
    pub tune: ArcadeTune,
    pub flags: u32,
    /// V +0x20 yaw-rate offset (0 after reset), V +0x24 previous turn error.
    pub yaw_offset: f32,
    pub prev_error: f32,
}

impl Arcade {
    pub fn new(tune: ArcadeTune) -> Arcade {
        Arcade { tune, flags: PLAYER_FLAGS, yaw_offset: 0.0, prev_error: 0.0 }
    }

    pub fn reset(&mut self) {
        self.yaw_offset = 0.0;
        self.prev_error = 0.0;
    }

    /// Branch F of FUN_002D53E0, then FUN_0059D0E8 (always called).
    pub fn turn(&mut self, sim: &CarSim, body: &mut RigidBody) {
        let t = &self.tune;
        if t.turn <= 0.0 || sim.wheels.len() < 4 {
            return;
        }
        let rot: Quat = *body.rotation();
        let pos: Vec3 = body.translation();
        let com_world = rot * Vec3::from(sim.tune.center_of_mass) + pos;
        let lin: Vec3 = body.linvel();
        let ang: Vec3 = body.angvel();
        let mass = sim.tune.mass;
        let inertia = sim.mass_properties().principal_inertia();
        // fwd = −(v · model z row): forward speed (cars face −z).
        let fwd = -lin.dot(rot * Vec3::Z);
        let n = sim.wheels.iter().filter(|w| w.on_ground).count() as f32;
        let ratio = n / sim.wheels.len() as f32;
        // W0 = front-left (+0xD8), W1 / W3 = the rear pair (+0xDC / +0xE4).
        let (w0, w1, w3) = (&sim.wheels[0], &sim.wheels[2], &sim.wheels[3]);
        let pivot = (w1.centre + w3.centre) * 0.5;
        let r = pivot - com_world;
        let nn = ((w1.normal + w3.normal) * 0.5).normalize_or_zero();
        let steer = sim.inputs.steer; // car +0x6C
        let (brake, handbrake, throttle) = (sim.inputs.brake, sim.inputs.handbrake, sim.inputs.throttle);
        let burnout = 0.0; // car +0x150, not ported (GU-17)
        let spin_flag = self.flags & FLAG_SPIN180 != 0;
        let mut tau = Vec3::ZERO;
        if spin_flag && 0.0 < brake && 0.0 < handbrake && burnout == 0.0 {
            let mut m = steer;
            if fwd.abs() < 25.0 {
                m *= fwd.abs() * 0.04;
            }
            m = m * ratio * t.spin180 * inertia.y;
            self.prev_error = 0.0;
            tau = nn * -m;
        } else if spin_flag && 0.0 < handbrake && (burnout == 0.0 || throttle == 0.0) {
            if sim.trans.gear == 0 && fwd < -5.0 {
                let mut m = -steer;
                if fwd.abs() < 10.0 {
                    m *= fwd.abs() * 0.1;
                }
                tau = nn * -(m * ratio * t.reverse180 * inertia.y);
            }
            self.prev_error = 0.0;
        } else if t.turn_factor <= 0.0 {
            let sign = if 0.0 < fwd { 1.0 } else if fwd < 0.0 { -1.0 } else { 0.0 };
            let mut m = steer * sign;
            if fwd.abs() <= 0.0 {
                m = 0.0;
            } else if fwd.abs() < 5.0 {
                m *= fwd.abs() * 0.2;
            }
            m = m * ratio * w0.grip * t.turn * mass;
            tau = nn * -m;
        } else {
            let wn = ang.dot(nn);
            // d = car tune +0x54 → WheelFront data: SteeringLimit (+0x24), OptimumSlipPercent (+0x64).
            let d = &sim.tune.wheel_front;
            let d_ang = steer * (1.0 - d.optimum_slip_percent) * d.steering_limit;
            let wheelbase = w1.mount.z - w0.mount.z;
            let mut e = (t.turn_factor * ((-t.turn_bias * fwd * d_ang) / wheelbase) + (1.0 - t.turn_factor) * wn + self.yaw_offset) - wn;
            let de = if self.prev_error != 0.0 { (e - self.prev_error) * 60.0 } else { 0.0 };
            self.prev_error = e;
            let mut k = t.turn;
            if 0.0 < t.turn_limit {
                e = e.clamp(-t.turn_limit, t.turn_limit);
                k = t.turn / t.turn_limit;
            }
            let sq = if 0.0 < k { k.sqrt() } else { 0.0 };
            let mut m = k * e + 2.0 * t.turn_damp * sq * de;
            if fwd.abs() < 10.0 {
                m *= fwd.abs() * 0.1;
            }
            m *= ratio * w0.grip * mass;
            tau = nn * m;
        }
        pivot_torque(sim, body, tau, r, rot, inertia);
    }
}

/// FUN_0059D0E8: torque τ scaled per world axis by car +0x44, plus mass·(r × I⁻¹τs) so the body turns about
/// COM + r. car +0x44 = the InertiaBox inertia over a Size box's inertia, per axis (setup step 6).
pub fn pivot_torque(sim: &CarSim, body: &mut RigidBody, tau: Vec3, r: Vec3, rot: Quat, inertia: Vec3) {
    let box_inertia = |d: [f32; 3]| Vec3::new(d[1] * d[1] + d[2] * d[2], d[0] * d[0] + d[2] * d[2], d[0] * d[0] + d[1] * d[1]);
    let scale = box_inertia(sim.tune.inertia_box) / box_inertia(sim.tune.size);
    let ts = tau * scale;
    body.add_torque(ts, true);
    let rm = Mat3::from_quat(rot);
    let inv_world = rm * Mat3::from_diagonal(Vec3::ONE / inertia) * rm.transpose();
    let alpha = inv_world * ts;
    body.add_force(r.cross(alpha) * sim.tune.mass, true);
}

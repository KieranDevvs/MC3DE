//! The vehCarSim arcade layer (FUN_002D53E0; docs/formats/vehicle-arcade.md).
//!
//! Ported: A2 brake-drift yaw, A3 yaw seed, C drift thrust, F turn assist (simple and yaw-rate servo;
//! Spin180 / Reverse180) and the pivot-torque helper FUN_0059D0E8.
//!
//! car +0x150 (burnout) is the start-line burnout: FUN_002DDBD8 only ramps it in the pre-race burnout mode
//! (car +0x15C bit 0) and zeroes it otherwise, so it is 0 in free driving and the burnout-only branches (A1, G, and
//! E's wheelie, which needs burnout > 0) do nothing there. car +0x148 = −(driven axle ω)·(its first wheel's radius)
//! (FUN_002DDBD8). Not ported yet (GU-17): D (lean; needs the stunt input struct), H (air control; needs the stunt
//! button and the car's vtable +0x38 value), and the pre-race burnout mode.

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
    pub drift_thrust: f32,
    pub drift_decay: f32,
}

/// Feature flags (vehCarSim +0x14): base init FUN_0059CEE8 sets 0x70001; the player-car path (0x50C32C) adds
/// 0x80000 and keeps 0x10000.
pub const FLAG_SPIN180: u32 = 0x10000;
pub const FLAG_DRIFT: u32 = 0x20000;
pub const PLAYER_FLAGS: u32 = 0x70001 | 0x80000;

#[derive(Clone, Debug)]
pub struct Arcade {
    pub tune: ArcadeTune,
    pub flags: u32,
    /// V +0x20 yaw-rate offset (0 after reset), V +0x24 previous turn error, V +0x1C drift-thrust envelope,
    /// V +0x38 burnout yaw target (seeded with −ω.y while not burning out).
    pub yaw_offset: f32,
    pub prev_error: f32,
    pub envelope: f32,
    pub burnout_yaw: f32,
}

impl Arcade {
    pub fn new(tune: ArcadeTune) -> Arcade {
        let mut a = Arcade { tune, flags: PLAYER_FLAGS, yaw_offset: 0.0, prev_error: 0.0, envelope: 0.0, burnout_yaw: 0.0 };
        a.reset();
        a
    }

    /// FUN_002D5360 (the parts these branches use): the drift envelope starts at 1.0 when DriftDecay is 0.
    pub fn reset(&mut self) {
        self.yaw_offset = 0.0;
        self.prev_error = 0.0;
        self.envelope = if self.tune.drift_decay == 0.0 { 1.0 } else { 0.0 };
        self.burnout_yaw = 0.0;
    }

    /// Branches A2 / A3 (flag 0x20000) and C (drift thrust) of FUN_002D53E0, with burnout = 0.
    pub fn drift(&mut self, sim: &mut CarSim, body: &mut RigidBody) {
        if self.flags & FLAG_DRIFT == 0 || sim.wheels.len() < 4 {
            return;
        }
        let t = self.tune.clone();
        let rot: Quat = *body.rotation();
        let pos: Vec3 = body.translation();
        let com_world = rot * Vec3::from(sim.tune.center_of_mass) + pos;
        let lin: Vec3 = body.linvel();
        let mass = sim.tune.mass;
        let inertia = sim.mass_properties().principal_inertia();
        let fwd = -lin.dot(rot * Vec3::Z);
        let n = sim.wheels.iter().filter(|w| w.on_ground).count() as f32;
        let ratio = n / sim.wheels.len() as f32;
        let (brake, handbrake, throttle, steer) = (sim.inputs.brake, sim.inputs.handbrake, sim.inputs.throttle, sim.inputs.steer);
        // A2 brake-drift yaw (BurnoutTurn > 0 && handbrake > 0 && burnout > 0 is A1; with burnout 0 we land here).
        if 0.0 < t.drift && 0.0 < handbrake && brake == 0.0 && 10.0 < fwd {
            let sp = if fwd < 25.0 { fwd * fwd * 0.04 } else { fwd };
            let (w1, w3) = (&sim.wheels[2], &sim.wheels[3]);
            let nn = ((w1.normal + w3.normal) * 0.5).normalize_or_zero();
            let p = (w1.centre + w3.centre) * 0.5;
            // in +0x18 is the controller steer; the car's steer input stands in for it (GU-17).
            let tau = nn * -(sp * handbrake * steer * ratio * t.drift * mass);
            pivot_torque(sim, body, tau, p - com_world, rot, inertia);
        }
        // A3: burnout = 0 → seed the burnout yaw target with −ω.y.
        self.burnout_yaw = -body.angvel().y;
        // C: drift thrust (DriftThrust > 0 && burnout == 0).
        if 0.0 < t.drift_thrust {
            let bk = handbrake.max(0.0);
            if self.envelope < bk {
                self.envelope = bk;
            } else if bk < self.envelope {
                self.envelope = (self.envelope - t.drift_decay * super::wheel::DT).max(bk);
            }
            if 0.0 < self.envelope {
                let vhat = lin.normalize_or_zero();
                let c = vhat.dot(rot * Vec3::X).abs().clamp(0.0, 1.0);
                let k = if c <= 0.0 { 0.0 } else if 1.0 <= c { 1.0 } else { (c * std::f32::consts::FRAC_PI_2).sin() };
                let first = sim.driven.wheels[0];
                let car148 = -sim.driven.omega * sim.wheels[first].radius;
                let grip = sim.wheels[first].grip;
                let mut m = self.envelope * t.drift_thrust * car148 * ratio * k * throttle * grip;
                if sim.trans.gear == sim.trans.count() - 1 {
                    m *= 0.5;
                }
                body.add_force(rot * Vec3::Z * -m * mass, true);
            }
            for w in &mut sim.wheels {
                w.reaction *= 1.0 - bk * 0.5;
            }
        }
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

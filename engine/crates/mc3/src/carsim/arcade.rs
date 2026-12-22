//! The vehCarSim arcade layer (FUN_002D53E0; docs/formats/vehicle-arcade.md).
//!
//! Ported: A1 burnout yaw, A2 brake-drift yaw, A3 yaw seed, B airtime, C drift thrust, D lean, F turn assist (simple
//! and yaw-rate servo; Spin180 / Reverse180), G burnout wobble, H air control and the pivot-torque helper FUN_0059D0E8.
//!
//! car +0x150 (burnout, `Arcade::burnout`) is ramped by FUN_002DDBD8 on the start line (car +0x15C bit 0) and by a
//! held burnout in free driving (throttle with the handbrake at low speed), and falls after the release while the
//! launch pushes the car (`Car::burnout_step`); the other modes zero it. E (wheelie, flag 0x100000) is set by the
//! player's and the AI's arcade set-up (FUN_0050C280 / FUN_00416BB8) for a car without a wheelie bar (car object
//! +0x11A8, the carcfg's `WheelieBarIdx`, below 1) and lifts the nose while a burnout runs out with the handbrake
//! released (`Arcade::wheelie`). car +0x148 = −(driven axle ω)·(its first wheel's radius) (FUN_002DDBD8).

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
    pub lean: f32,
    pub lean_angle: f32,
    pub lean_rate: f32,
    pub lean_limit: f32,
    pub lean_damp: f32,
    pub lean_impulse_up: f32,
    pub lean_impulse_dn: f32,
    pub lean_speed_min: f32,
    pub lean_steer_limit: f32,
    #[serde(rename = "LeanCOG")]
    pub lean_cog: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll_torque: f32,
    pub roll_limit: f32,
    pub roll_damp: f32,
    pub burnout_rate: f32,
    pub burnout_limit: f32,
    pub burnout_turn: f32,
    pub burnout_turn_rev: f32,
    pub burnout_lean: f32,
    pub burnout_grip: f32,
    pub wobble_frequency: f32,
    pub wobble_amplitude: f32,
    /// E: `Wheelie` +0x2C (spring), `WheelieAngle` +0x74, `WheelieLimit` +0x7C, `WheelieDamp` +0x80.
    pub wheelie: f32,
    pub wheelie_angle: f32,
    pub wheelie_limit: f32,
    pub wheelie_damp: f32,
    /// Read by the bike object only (FUN_00309070): LeanFactor +0x44, LeanAngleMax +0x4C, NosieAngle +0x70,
    /// WheelieRate +0x78, WheelieBoostAcc +0x94, WheelieBoostDuration +0x98, ReverseAcc +0xBC, ReverseLimit +0xC0.
    pub lean_factor: f32,
    pub lean_angle_max: f32,
    pub nosie_angle: f32,
    pub wheelie_rate: f32,
    pub wheelie_boost_acc: f32,
    pub wheelie_boost_duration: f32,
    pub reverse_acc: f32,
    pub reverse_limit: f32,
}

/// FUN_003A6100(t, x0, v0, x1, v1): the kinematic acceleration solve (vehicle-arcade.md).
pub fn accel_solve(t: f32, x0: f32, v0: f32, x1: f32, v1: f32) -> f32 {
    if t <= 1e-6 {
        return 0.0;
    }
    let d = x1 - x0;
    let h = t * 0.5;
    if v0 + v1 != 0.0 {
        let q = 2.0 * d / (v0 + v1);
        if 0.0 < q && q < t {
            return (v1 * v1 - v0 * v0) / (2.0 * d);
        }
    }
    2.0 * (d - v0 * h) / (h * h)
}

/// FUN_0025FA00: the drive direction from the transmission gear (≥ 2 → +1, 1 → 0, 0 → −1).
pub(super) fn drive_dir(gear: i32) -> f32 {
    if 2 <= gear {
        1.0
    } else if gear == 1 {
        0.0
    } else {
        -1.0
    }
}

/// Controller values the arcade layer reads (vehCarSim +0x18 → input struct): +0x24 stick X, +0x28 flags
/// (0x1 stunt held = WEIGHT_XFER, 0x80 lean trigger).
#[derive(Clone, Copy, Debug, Default)]
pub struct ArcadeInputs {
    pub flags: u32,
    pub stick_x: f32,
    /// +0x20 stick Y (air pitch).
    pub stick_y: f32,
}

/// Feature flags (vehCarSim +0x14): base init FUN_0059CEE8 sets 0x70001; the player-car path (0x50C32C) adds
/// 0x80000 and keeps 0x10000.
pub const FLAG_SPIN180: u32 = 0x10000;
pub const FLAG_DRIFT: u32 = 0x20000;
pub const FLAG_LEAN: u32 = 0x80000;
pub const FLAG_WHEELIE: u32 = 0x100000;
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
    /// V +0x12 lean state (0, ±1, ±99), V +0x48 cooldown frames, V +0x28 lean target roll, V +0x2C previous lean
    /// error, V +0x44 airtime.
    pub lean_state: i32,
    /// The two-wheel lean's torque ran this step (0x2D6A.., the statistic gm2W's test).
    pub leaning: bool,
    pub cooldown: i32,
    pub lean_target: f32,
    pub lean_prev: f32,
    pub airtime: f32,
    /// V +0x40 air-control previous roll angle.
    pub air_roll: f32,
    /// V +0x34 the wheelie's previous error (asin of the forward row's y while inactive).
    pub wheelie_prev: f32,
    /// car +0x150 burnout amount (0..1, FUN_002DDBD8: the start line and the held burnout); V +0x3C wobble phase.
    pub burnout: f32,
    pub wobble_phase: f32,
    pub inputs: ArcadeInputs,
    /// A two-wheeler's arcade object (FUN_00308F60) in place of the vehCarSim fields above ([`Arcade::new_bike`]).
    pub bike: Option<super::bike::BikeState>,
}

impl Arcade {
    /// The bike object's set-up (FUN_00308F60 / FUN_00308FC8 → FUN_0059CEE8, then 0x50C2E8): the base flags 0x70001
    /// with 0x180000, and its reset.
    pub fn new_bike(tune: ArcadeTune) -> Arcade {
        let mut a = Arcade::new(tune);
        a.flags = 0x70001 | super::bike::BIKE_FLAGS;
        a.bike = Some(Default::default());
        a.reset();
        a
    }

    /// V +0x12 (the lean) or, on a bike, V +0x10 (a wheelie or stoppie) is set: the controller is busy
    /// (FUN_002DF0C8's aero test, FUN_002DDBD8's centre-of-mass reset).
    pub fn busy(&self) -> bool {
        self.lean_state != 0 || self.bike.as_ref().is_some_and(|b| b.stunt != 0)
    }

    pub fn new(tune: ArcadeTune) -> Arcade {
        let mut a = Arcade {
            tune,
            flags: PLAYER_FLAGS,
            yaw_offset: 0.0,
            prev_error: 0.0,
            envelope: 0.0,
            burnout_yaw: 0.0,
            lean_state: 0,
            leaning: false,
            cooldown: 0,
            lean_target: 0.0,
            lean_prev: 0.0,
            airtime: 0.0,
            air_roll: 0.0,
            wheelie_prev: 0.0,
            burnout: 0.0,
            wobble_phase: 0.0,
            inputs: ArcadeInputs::default(),
            bike: None,
        };
        a.reset();
        a
    }

    /// FUN_002D5360 (the parts these branches use): the drift envelope starts at 1.0 when DriftDecay is 0.
    pub fn reset(&mut self) {
        // The bike object's vt+0x10 is FUN_00308FE8 instead (V +0x12 cleared there too).
        if let Some(b) = &mut self.bike {
            b.reset(&self.tune);
            self.lean_state = 0;
            return;
        }
        self.yaw_offset = 0.0;
        self.prev_error = 0.0;
        self.envelope = if self.tune.drift_decay == 0.0 { 1.0 } else { 0.0 };
        self.burnout_yaw = 0.0;
        self.lean_state = 0;
        self.cooldown = 0;
        self.lean_target = 0.0;
        self.lean_prev = 0.0;
        self.airtime = 0.0;
    }

    /// The wheelie bit from the car object's +0x11A8 (`WheelieBarIdx`): set below 1 (no wheelie bar), else cleared
    /// (FUN_0050C280 0x50C32C.., FUN_00416BB8).
    pub fn set_wheelie_bar(&mut self, bar: i32) {
        // The bike set-up sets 0x100000 whatever the carcfg holds.
        if self.bike.is_some() {
            return;
        }
        if bar < 1 {
            self.flags |= FLAG_WHEELIE;
        } else {
            self.flags &= !FLAG_WHEELIE;
        }
    }

    /// FUN_00416BB8, the AI car's arcade set-up: as the player's, but Spin180 / Reverse180 (0x10000) cleared.
    pub fn ai_flags(&mut self) {
        self.flags &= !FLAG_SPIN180;
    }

    /// Branch E, the wheelie (vehicle-arcade.md §2.7, flag 0x100000): active while the burnout (car +0x150) is above
    /// 0 with the handbrake released; the nose is pitched about the rear axle toward the throttle's WheelieAngle,
    /// less on a slope and more with speed and the forward pull, by a spring-damper on the forward row's y.
    pub fn wheelie(&mut self, sim: &CarSim, body: &mut RigidBody) {
        // (The vehCarSim arcade object is built for four-wheelers only; bikes take FUN_00308F60's.)
        if self.flags & FLAG_WHEELIE == 0 || sim.wheels.len() != 4 {
            return;
        }
        let rot: Quat = *body.rotation();
        let r = Mat3::from_quat(rot);
        let (r1, r2y) = (r.col(1), r.col(2).y);
        if !(0.0 < self.burnout && sim.inputs.handbrake == 0.0) {
            self.wheelie_prev = r2y.clamp(-1.0, 1.0).asin();
            return;
        }
        let t = &self.tune;
        // The rear pair: W1 (+0xDC) and W3 (+0xE4), the port's wheels 2 and 3.
        let (w1, w3) = (&sim.wheels[2], &sim.wheels[3]);
        let (a, sl) = match (w1.on_ground, Some(w3).filter(|w| w.on_ground)) {
            (true, Some(w3)) => ((w3.centre - w1.centre).normalize_or_zero(), (w3.long_axis.y + w1.long_axis.y) * 0.5),
            (true, None) => (w1.lat_axis, w1.long_axis.y),
            (false, Some(w3)) => (w3.lat_axis, w3.long_axis.y),
            (false, None) => (Vec3::ZERO, 0.0),
        };
        let nrm = a.cross(r1);
        let g = -super::car::GRAVITY * sim.tune.bound_gravity;
        let th = sim.inputs.throttle * t.wheelie_angle;
        let t1 = -th * (sim.speed * sim.speed).atan2(-g);
        let mass = sim.tune.mass;
        let acc = sim.force_so_far(body) / mass;
        let an = acc.dot(nrm);
        let t2 = if an < 0.0 { an.atan2(-g) * th } else { 0.0 };
        let mut e = (r2y - sl) - (t1 * 0.75 + t2 * 0.25).sin();
        let de = (e - self.wheelie_prev) * 60.0;
        self.wheelie_prev = e;
        let mut k = t.wheelie;
        if 0.0 < t.wheelie_limit {
            e = e.clamp(-t.wheelie_limit, t.wheelie_limit);
            k = t.wheelie / t.wheelie_limit;
        }
        let sq = if 0.0 < k { k.sqrt() } else { 0.0 };
        let mag = (k * e + 2.0 * t.wheelie_damp * sq * de) * mass;
        let p = (w1.centre + w3.centre) * 0.5;
        let inertia = sim.mass_properties().principal_inertia();
        pivot_torque(sim, body, a * mag, p - sim.body_pos(body), rot, inertia);
    }

    /// Branch B: airtime (V +0x44) and landing cooldown.
    pub fn airtime(&mut self, sim: &CarSim) {
        let n = sim.wheels.iter().filter(|w| w.on_ground).count();
        if n == 0 {
            self.airtime += super::wheel::DT;
        } else if 0.0 < self.airtime {
            self.airtime = 0.0;
            self.cooldown = 30;
        }
    }

    /// Branch H, air control (vehicle-arcade.md §2.10), gate `(car+0x14C & 1) == 0 && (V+0x14 & 0x40000)`. Active
    /// with the stunt button held once the car has been airborne for more than 0.1 s (the wrapper's vtable +0x38 is
    /// car +0x154, the airtime; `q` = obj4 +0x5E is 0 for the player car (0x50BCF0), so the threshold is 0.1·DAT_00618E50 = 0.1), with
    /// no lean in progress: yaw from stick X, pitch from stick Y, and the roll levelled by a PD controller. An AI car
    /// (`ai`, +0x5E) starts at once and its levelling is five times as strong.
    pub fn air_control(&mut self, sim: &CarSim, body: &mut RigidBody, ai: bool) {
        if self.flags & 0x40000 == 0 {
            return;
        }
        let t = &self.tune;
        let rot: Quat = *body.rotation();
        let r = Mat3::from_quat(rot);
        let roll_now = r.col(0).y.clamp(-1.0, 1.0).asin();
        let inp = self.inputs;
        // V+0x10 is never written by the ported code (0).
        if inp.flags & 1 != 0 && (if ai { 0.0 } else { 0.1 }) < sim.airtime && self.lean_state == 0 && (0.0 < t.yaw || 0.0 < t.pitch || 0.0 < t.roll_torque) {
            let inertia = sim.mass_properties().principal_inertia();
            // FUN_0057B0E8: yaw about R1 (×Iy); FUN_0057B018: pitch about R0 (×Ix).
            body.add_torque(r.col(1) * (-t.yaw * inp.stick_x * inertia.y), true);
            body.add_torque(r.col(0) * (t.pitch * inp.stick_y * inertia.x), true);
            let d = (roll_now - self.air_roll) * 60.0;
            self.air_roll = roll_now;
            let (mut roll, mut k) = (roll_now, t.roll_torque);
            if 0.0 < t.roll_limit {
                roll = roll.clamp(-t.roll_limit, t.roll_limit);
                k = t.roll_torque / t.roll_limit;
            }
            let sq = if 0.0 < k { k.sqrt() } else { 0.0 };
            let tq = (k * roll + 2.0 * t.roll_damp * sq * d) * if ai { 5.0 } else { 1.0 };
            // FUN_0057B080: roll about R2 (×Iz).
            body.add_torque(r.col(2) * (-tq * inertia.z), true);
        } else {
            self.air_roll = roll_now;
        }
    }

    /// Branch D: two-wheel lean (flag 0x80000, four wheels). `com` is the sim's COM (model space); returns the new
    /// model-space COM when the lean moves it.
    pub fn lean(&mut self, sim: &mut CarSim, body: &mut RigidBody) -> Option<Vec3> {
        self.leaning = false;
        if self.flags & FLAG_LEAN == 0 || sim.wheels.len() != 4 {
            return None;
        }
        let t = self.tune.clone();
        let rot: Quat = *body.rotation();
        // b.pos (body +0x84): the rigid body sits at the model origin + R·cg_offset (CarSim::cg_offset); every
        // FUN_0059D0E8 call passes r = P − b.pos (carsim2.c, e.g. pfVar2[0x21..0x23]).
        let com_world = sim.body_pos(body);
        let mass = sim.tune.mass;
        let r_axes = Mat3::from_quat(rot);
        let (r0, r2) = (r_axes.col(0), r_axes.col(2));
        let up_y = r_axes.col(1).y;
        let n = sim.wheels.iter().filter(|w| w.on_ground).count();
        let speed = sim.speed;
        let inp = self.inputs;
        let mut new_com = None;
        let base_com = sim.cog - Vec3::X * sim.com_lean_shift;
        // Start.
        if self.cooldown == 0 && n != 0 && 0.8 < up_y && inp.flags & 0x80 != 0 && self.lean_state == 0 {
            if t.lean_speed_min < speed {
                self.lean_state = if inp.stick_x < 0.0 { -1 } else if 0.0 < inp.stick_x { 1 } else { 0 };
                if self.lean_state != 0 {
                    let side = self.lean_state as f32;
                    let shift = side * t.lean_cog * sim.tune.size[0] * 0.5;
                    sim.com_lean_shift = shift;
                    new_com = Some(base_com + Vec3::X * shift);
                    body.apply_torque_impulse(r2 * (-side * t.lean_impulse_up * mass * (1.0 / 30.0)), true);
                    // The game overwrites the front wheels' SteeringLimit and does not restore it here.
                    for w in sim.wheels.iter_mut().filter(|w| w.front) {
                        w.tune.steering_limit = t.lean_steer_limit;
                    }
                    self.cooldown = 30;
                }
                self.lean_prev = 0.0;
            } else {
                self.lean_prev = 0.0;
            }
            self.lean_target = r0.y.clamp(-1.0, 1.0).asin();
        }
        if 0 < self.cooldown {
            self.cooldown -= 1;
        }
        if self.lean_state == 0 {
            return new_com;
        }
        let side = self.lean_state.signum() as f32;
        let mut end = false;
        // End A: the stunt button released, or a ±99 state.
        if !(inp.flags & 1 != 0 && self.lean_state.abs() != 99) {
            if n != 0 {
                body.apply_torque_impulse(r2 * (side * t.lean_impulse_dn * mass / 30.0), true);
            }
            end = true;
        } else if speed < t.lean_speed_min
            || (self.cooldown == 0 && (body.rotation() * glam::Vec3::Y).y < 0.0)
            || (self.cooldown == 0 && n == 0 && 1.0 < self.airtime)
        {
            // End B. car +0x68 is the collider (+0 inst, +0xC body, +0x10 → its 4 × 3 matrix, FUN_004DB030), so
            // *(*(car+0x68)+0x10)+0x10 < 0 is the matrix's up row y: the car is upside down.
            if n != 0 {
                let inertia = sim.mass_properties().principal_inertia();
                body.add_torque(r2 * (side * t.lean_impulse_dn * inertia.z), true);
            }
            end = true;
        }
        if end {
            self.lean_state = 0;
            self.cooldown = 10;
            sim.com_lean_shift = 0.0;
            self.lean_prev = 0.0;
            self.lean_target = 0.0;
            return Some(base_com);
        }
        if 0.0 < t.lean {
            self.leaning = true;
            let (a, b, wa, wb) = if self.lean_state < 0 { (2, 0, &sim.wheels[2], &sim.wheels[0]) } else { (3, 1, &sim.wheels[3], &sim.wheels[1]) };
            let _ = (a, b);
            let nsum = wa.normal + wb.normal;
            let p = (wa.centre + wb.centre) * 0.5;
            let wheelbase = sim.wheels[2].mount.z - sim.wheels[0].mount.z;
            let ax = (wa.centre - wb.centre) / wheelbase;
            let tgt = -(self.lean_state as f32) * t.lean_angle;
            let step = t.lean_rate * super::wheel::DT;
            self.lean_target = if self.lean_target < tgt { (self.lean_target + step).min(tgt) } else { (self.lean_target - step).max(tgt) };
            let mut e = r0.y.clamp(-1.0, 1.0).asin() - self.lean_target;
            let de = if self.lean_prev != 0.0 { (e - self.lean_prev) * 60.0 } else { 0.0 };
            self.lean_prev = e;
            let mut k = t.lean;
            if 0.0 < t.lean_limit {
                e = e.clamp(-t.lean_limit, t.lean_limit);
                k = t.lean / t.lean_limit;
            }
            let sq = if 0.0 < k { k.sqrt() } else { 0.0 };
            let mag = -(k * e + 2.0 * t.lean_damp * sq * de) * mass;
            let inertia = sim.mass_properties().principal_inertia();
            pivot_torque(sim, body, ax * mag, p - com_world, rot, inertia);
            if nsum.y < 0.9 {
                self.lean_state = if self.lean_state < 0 { -99 } else { 99 };
            }
        }
        new_com
    }

    /// Branches A1 / A2 / A3 (flag 0x20000) and C (drift thrust) of FUN_002D53E0.
    pub fn drift(&mut self, sim: &mut CarSim, body: &mut RigidBody) {
        if self.flags & FLAG_DRIFT == 0 || sim.wheels.len() < 4 {
            return;
        }
        let t = self.tune.clone();
        let rot: Quat = *body.rotation();
        // b.pos (body +0x84): the rigid body sits at the model origin + R·cg_offset (CarSim::cg_offset); every
        // FUN_0059D0E8 call passes r = P − b.pos (carsim2.c, e.g. pfVar2[0x21..0x23]).
        let com_world = sim.body_pos(body);
        let lin: Vec3 = body.linvel();
        let mass = sim.tune.mass;
        let inertia = sim.mass_properties().principal_inertia();
        let fwd = -lin.dot(rot * Vec3::Z);
        let n = sim.wheels.iter().filter(|w| w.on_ground).count() as f32;
        let ratio = n / sim.wheels.len() as f32;
        let (brake, handbrake, throttle, steer) = (sim.inputs.brake, sim.inputs.handbrake, sim.inputs.throttle, sim.inputs.steer);
        let burnout = self.burnout;
        let all_down = n as usize == sim.wheels.len();
        let a1_gate = 0.0 < t.burnout_turn && 0.0 < handbrake && 0.0 < burnout;
        if a1_gate && all_down {
            self.burnout_yaw_step(sim, body, &t, rot, com_world, mass, inertia, steer);
        }
        // A2 brake-drift yaw: taken when A1's first tests fail (BurnoutTurn ≤ 0, handbrake ≤ 0 or burnout ≤ 0).
        if !a1_gate && 0.0 < t.drift && 0.0 < handbrake && brake == 0.0 && 10.0 < fwd {
            let sp = if fwd < 25.0 { fwd * fwd * 0.04 } else { fwd };
            let (w1, w3) = (&sim.wheels[2], &sim.wheels[3]);
            let nn = ((w1.normal + w3.normal) * 0.5).normalize_or_zero();
            let p = (w1.centre + w3.centre) * 0.5;
            // in +0x18 is the controller's final steer C+0x18, which the controller also writes to car +0x6C
            // (controls.md step 16), so the car steer is the same value.
            let tau = nn * -(sp * handbrake * steer * ratio * t.drift * mass);
            pivot_torque(sim, body, tau, p - com_world, rot, inertia);
        }
        // A3: burnout = 0 → seed the burnout yaw target with −ω.y.
        if burnout == 0.0 {
            self.burnout_yaw = -body.angvel().y;
        }
        // C: drift thrust (DriftThrust > 0 && burnout == 0).
        if 0.0 < t.drift_thrust && burnout == 0.0 {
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

    /// A1 (vehicle-arcade.md §2.1): yaw about the contact normal pivoting at the driven-side wheel, the optional roll
    /// (FUN_0057B080) and the lateral grip force at the COM (FUN_003A6100 → FUN_0057A728).
    #[allow(clippy::too_many_arguments)]
    fn burnout_yaw_step(&mut self, sim: &mut CarSim, body: &mut RigidBody, t: &ArcadeTune, rot: Quat, com_world: Vec3, mass: f32, inertia: Vec3, steer: f32) {
        let e = &sim.engine;
        let ratio = if 0.0 < e.omega_opt { e.omega / e.omega_opt } else { 0.0 };
        let mut s = self.burnout * ratio.max(0.0).powf(0.5) * steer;
        let dir = drive_dir(sim.trans.gear);
        let turn_k = if dir < 0.0 { t.burnout_turn_rev } else { t.burnout_turn };
        let grip = sim.wheels[sim.driven.wheels[0]].grip;
        // cfg +0x50 DrivetrainType 1 or 3 → the rear pair (game W1 / W3 = wheels 2 / 3), else the front pair
        // (W0 / W2 = wheels 0 / 1) with s doubled; the sign picks the opposite side on each pair.
        let rear = matches!(sim.tune.drivetrain_type, 1 | 3);
        let (lo, hi) = if rear { (3usize, 2usize) } else { (0usize, 1usize) };
        if !rear {
            s += s;
        }
        let (wl, wh) = (&sim.wheels[lo], &sim.wheels[hi]);
        let nsum = wl.normal + wh.normal;
        let (p, a, vlat) = if 0.0 < s {
            (wh.centre, wh.lat_axis, wh.v_lat)
        } else if s < 0.0 {
            (wl.centre, wl.lat_axis, wl.v_lat)
        } else {
            ((wl.centre + wh.centre) * 0.5, (wl.lat_axis + wh.lat_axis) * 0.5, (wl.v_lat + wh.v_lat) * 0.5)
        };
        sim.wheels[lo].skid = 0.0;
        sim.wheels[hi].skid = 0.0;
        let nh = nsum * 0.5;
        let r = p - com_world;
        let wn = -body.angvel().dot(nh);
        let target = dir * t.burnout_limit * s;
        let sg = |x: f32| if 0.0 < x { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 };
        if sg(target) != sg(self.burnout_yaw) {
            self.burnout_yaw = 0.0;
        }
        let step = t.burnout_rate * super::wheel::DT;
        self.burnout_yaw = if self.burnout_yaw < target { (self.burnout_yaw + step).min(target) } else { (self.burnout_yaw - step).max(target) };
        let tau = nh * -((self.burnout_yaw - wn) * turn_k * grip * mass);
        pivot_torque(sim, body, tau, r, rot, inertia);
        if t.burnout_lean != 0.0 {
            body.add_torque(rot * Vec3::Z * (s * t.burnout_lean * inertia.z), true);
        }
        let acc = accel_solve(1.0 - t.burnout_grip, vlat * super::wheel::DT, vlat, 0.0, 0.0);
        body.add_force(a * (acc * self.burnout * mass), true);
    }

    /// Branch G of FUN_002D53E0 (vehicle-arcade.md §2.9): the burnout wobble, a square-wave lateral force at the rear
    /// axle midpoint (FUN_0059CF50), only while burnout > 0.
    pub fn wobble(&mut self, sim: &CarSim, body: &mut RigidBody) {
        let t = &self.tune;
        if self.burnout <= 0.0 || t.wobble_amplitude == 0.0 || sim.wheels.len() < 4 {
            return;
        }
        let freq = t.wobble_frequency;
        self.wobble_phase += super::wheel::DT;
        self.wobble_phase = if freq == 0.0 { 0.0 } else { self.wobble_phase - (self.wobble_phase / freq).trunc() * freq };
        let dir = drive_dir(sim.trans.gear);
        if sim.inputs.handbrake != 0.0 || dir < 1.0 {
            return;
        }
        let rot: Quat = *body.rotation();
        let fwd = -body.linvel().dot(rot * Vec3::Z);
        let amp = if self.wobble_phase <= freq * 0.5 { t.wobble_amplitude } else { -t.wobble_amplitude };
        let mut w = amp * sim.inputs.throttle * (1.0 - sim.inputs.steer.abs()) * self.burnout.powf(0.35);
        if fwd < 10.0 {
            w *= fwd * 0.1;
        }
        // The wrapper's vtable +0x38 is the airtime car +0x154; the stunt flag is in +0x28 bit 0.
        if sim.airtime <= 0.0 && self.inputs.flags & 1 == 0 {
            let (w1, w3) = (&sim.wheels[2], &sim.wheels[3]);
            let lat = match (w1.on_ground, w3.on_ground) {
                (true, true) => (w1.lat_axis + w3.lat_axis) * 0.5,
                (true, false) => w1.lat_axis,
                (false, true) => w3.lat_axis,
                _ => Vec3::ZERO,
            };
            let f = lat * (w * sim.tune.mass);
            let p = (w1.centre + w3.centre) * 0.5;
            body.add_force(f, true);
            body.add_torque((p - sim.cog_world(body)).cross(f), true);
        }
    }

    /// Branch F of FUN_002D53E0, then FUN_0059D0E8 (always called).
    pub fn turn(&mut self, sim: &CarSim, body: &mut RigidBody) {
        let t = &self.tune;
        if t.turn <= 0.0 || sim.wheels.len() < 4 {
            return;
        }
        let rot: Quat = *body.rotation();
        // b.pos (body +0x84): the rigid body sits at the model origin + R·cg_offset (CarSim::cg_offset); every
        // FUN_0059D0E8 call passes r = P − b.pos (carsim2.c, e.g. pfVar2[0x21..0x23]).
        let com_world = sim.body_pos(body);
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
        let burnout = self.burnout; // car +0x150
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

#[cfg(test)]
mod burnout_tests {
    use super::*;

    #[test]
    fn accel_solve_matches_the_traced_steps() {
        assert_eq!(accel_solve(0.0, 0.0, 1.0, 0.0, 0.0), 0.0);
        // A1's call: t = 1 − BurnoutGrip, x0 = vlat·dt, v0 = vlat, x1 = v1 = 0 → 2(−vlat·dt − vlat·h)/h².
        let (vlat, dt, t) = (2.0f32, 1.0 / 60.0, 0.5f32);
        let h = t * 0.5;
        let expect = 2.0 * (-vlat * dt - vlat * h) / (h * h);
        assert!((accel_solve(t, vlat * dt, vlat, 0.0, 0.0) - expect).abs() < 1e-5);
    }

    #[test]
    fn drive_dir_follows_the_gear() {
        assert_eq!(drive_dir(0), -1.0);
        assert_eq!(drive_dir(1), 0.0);
        assert_eq!(drive_dir(5), 1.0);
    }
}

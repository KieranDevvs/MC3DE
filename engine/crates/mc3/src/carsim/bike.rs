//! The two-wheelers' arcade object (FUN_00308F60, vtable 0x628100: reset FUN_00308FE8, update FUN_00309070), built
//! by the player's and the AI's arcade set-up (FUN_0050C280 / FUN_00416BB8) in place of the cars' vehCarSim arcade
//! when the vehicle is a bike (flags |= 0x180000; the AI also clears 0x10000). docs/formats/vehicle-arcade.md "Bike
//! arcade object".
//!
//! What keeps a bike upright is its branch D: a spring-damper on the body's roll (asin of the x row's y) toward a
//! lean target that follows the steering (the front wheel's steer angle and the speed) and the lateral acceleration,
//! applied as a torque about the line through the two tyre contacts (FUN_0059D0E8).

use super::arcade::{Arcade, ArcadeTune, accel_solve, drive_dir, pivot_torque};
use super::car::CarSim;
use glam::{Mat3, Quat, Vec3};
use rapier3d::prelude::*;

/// The bike object's own fields (V = the 0x4C-byte object; +0x04 tune, +0x08 car, +0x0C the driven drivetrain
/// (car +0x24 → +0, FUN_0059CED0), +0x14 flags and +0x18 the input are [`Arcade`]'s).
#[derive(Clone, Debug, Default)]
pub struct BikeState {
    /// +0x10: 0 none, 1 wheelie, 99 wheelie ending, −1 stoppie, −99 stoppie ending.
    pub stunt: i32,
    /// +0x1C the drift-thrust envelope.
    pub envelope: f32,
    /// +0x20 the brake wobble's phase (−1 idle).
    pub wobble: f32,
    /// +0x24 the ramped lean target, +0x28 the yaw-rate offset (read only), +0x2C the previous turn error,
    /// +0x30 the previous lean error, +0x34 the filtered lateral acceleration, +0x38 the previous air roll error.
    pub lean_target: f32,
    pub yaw_offset: f32,
    pub turn_prev: f32,
    pub lean_prev: f32,
    pub lat_acc: f32,
    pub air_prev: f32,
    /// +0x3C the wheelie / stoppie boost time left, +0x40 the ramped wheelie target, +0x44 the previous stunt error.
    pub boost: f32,
    pub wheelie_target: f32,
    pub stunt_prev: f32,
    /// +0x48 the burnout spin's ramped yaw rate.
    pub spin: f32,
    /// The distance this frame on one wheel (speed · dt while +0x10 > 0), for the player's statistics gmWL / nmWL
    /// (FUN_004BEFD0 mode 0, 0x64B811 / 0x64B816); taken by the caller.
    pub wheelie_dist: f32,
}

/// Feature flags the bike set-up adds (0x80000 lean, 0x100000 wheelie / stoppie).
pub const BIKE_FLAGS: u32 = 0x180000;

/// FUN_0041CAD0: asin with ±π/2 past ±1.
fn asin(x: f32) -> f32 {
    x.clamp(-1.0, 1.0).asin()
}

fn sign(x: f32) -> f32 {
    if 0.0 < x {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Moves `x` toward `t` by at most `step` (the ramps of FUN_00309070).
fn ramp(x: f32, t: f32, step: f32) -> f32 {
    if x < t {
        (x + step).min(t)
    } else if t < x {
        (x - step).max(t)
    } else {
        x
    }
}

/// The spring-damper the branches share: k = `spring` (÷ `limit` with the error clamped to ±`limit` when `limit` > 0),
/// k·e + 2·`damp`·√k·de.
fn pd(spring: f32, limit: f32, damp: f32, mut e: f32, de: f32) -> f32 {
    let mut k = spring;
    if 0.0 < limit {
        e = e.clamp(-limit, limit);
        k = spring / limit;
    }
    let sq = if 0.0 < k { k.sqrt() } else { 0.0 };
    k * e + 2.0 * damp * sq * de
}

/// FUN_0059CF50: a force at a world point, its moment about the body position + R·CenterOfMass.
fn force_at(sim: &CarSim, body: &mut RigidBody, f: Vec3, p: Vec3) {
    let c = sim.cog_world(body);
    body.add_force(f, true);
    body.add_torque((p - c).cross(f), true);
}

/// FUN_0057A778: a force at a world point, its moment about the body position (+0x84).
fn force_at_body(sim: &CarSim, body: &mut RigidBody, f: Vec3, p: Vec3) {
    let c = sim.body_pos(body);
    body.add_force(f, true);
    body.add_torque((p - c).cross(f), true);
}

impl BikeState {
    /// FUN_00308FE8: the stunt state, the timers and the errors 0, the wobble idle (−1) and the drift envelope =
    /// DriftThrust when DriftDecay is 0, else 0.
    pub fn reset(&mut self, t: &ArcadeTune) {
        *self = BikeState { wobble: -1.0, envelope: if t.drift_decay == 0.0 { t.drift_thrust } else { 0.0 }, ..Default::default() };
    }
}

impl Arcade {
    /// FUN_00309070, the bike object's update (owner +0x28 vt+0x14, last in FUN_002C3338). `ai`: owner +0x5E (an AI
    /// car: no statistics; the air control's 1 / DAT_00618E50 scale is 1 at the normal time scale either way).
    /// `iac_locked`: car +0x14C bit 0 (the `IAC` lock), which skips the air control.
    pub fn bike_update(&mut self, sim: &mut CarSim, body: &mut RigidBody, ai: bool, iac_locked: bool) {
        let Some(mut b) = self.bike.take() else { return };
        self.bike_step(&mut b, sim, body, ai, iac_locked);
        self.bike = Some(b);
    }

    fn bike_step(&mut self, b: &mut BikeState, sim: &mut CarSim, body: &mut RigidBody, ai: bool, iac_locked: bool) {
        b.wheelie_dist = 0.0;
        // car +0x15C bit 1 / bit 3 (the wreck and wipeout modes) return at once: the caller skips the update then.
        if sim.wheels.len() != 2 {
            return;
        }
        let dt = super::wheel::DT;
        let hz = super::wheel::HZ;
        let t = self.tune.clone();
        let (handbrake, brake, throttle) = (sim.inputs.handbrake, sim.inputs.brake, sim.inputs.throttle);
        // g = −9.8 · the archetype's gravity scale (BoundGravity).
        let g = -super::car::GRAVITY * sim.tune.bound_gravity;
        let rot: Quat = *body.rotation();
        let m = Mat3::from_quat(rot);
        let (r0, r1, r2) = (m.col(0), m.col(1), m.col(2));
        let lin: Vec3 = body.linvel();
        let mass = sim.tune.mass;
        let inertia = sim.mass_properties().principal_inertia();
        let bpos = sim.body_pos(body);
        // fwd = −(v · the phInst's z row).
        let fwd = -lin.dot(r2);
        let n = sim.wheels.iter().filter(|w| w.on_ground).count();
        let nn = sim.wheels.len();
        let inp = self.inputs;
        let (steer_in, stick_x, stick_y, flags) = (sim.inputs.steer, inp.stick_x, inp.stick_y, inp.flags);
        // V +0x0C +0x30: the driven drivetrain's ω (negative rolling forward).
        let omega = sim.driven.omega;
        // The wheel list car +0x1C: [0] the front (car +0xD8), [1] the rear (+0xDC).
        let wheelbase = sim.wheels[1].mount.z - sim.wheels[0].mount.z;

        // Turn (Turn > 0, a wheel down): the cars' yaw-rate servo (vehicle-arcade.md §2.8) about the rear contact.
        if 0.0 < t.turn && n != 0 {
            let rear = &sim.wheels[1];
            let nrm = if rear.on_ground { rear.normal } else { Vec3::Y };
            let p = rear.centre;
            let mut f = fwd;
            if fwd < 0.0 && omega <= 0.0 {
                f = -fwd;
            }
            let d = &sim.tune.wheel_front;
            let ang = steer_in * (1.0 - d.optimum_slip_percent) * d.steering_limit;
            let wn = body.angvel().dot(nrm);
            let target = (-t.turn_bias * f * (ang + stick_x.abs() * 0.5 * ang)) / wheelbase;
            let e = (t.turn_factor * target + (1.0 - t.turn_factor) * wn + b.yaw_offset) - wn;
            let de = (e - b.turn_prev) * hz;
            let mut ec = e;
            if 0.0 < t.turn_limit {
                ec = e.clamp(-t.turn_limit, t.turn_limit);
            }
            let mut mag = pd(t.turn, t.turn_limit, t.turn_damp, e, de);
            if f.abs() < 5.0 {
                mag *= f.abs() * 0.2;
            }
            let tau = nrm * (mag * sim.wheels[0].grip * mass);
            pivot_torque(sim, body, tau, p - bpos, rot, inertia);
            b.turn_prev = ec;
        }

        // Flag 0x20000: the brake drift, or the burnout spin on the front wheel.
        if self.flags & super::arcade::FLAG_DRIFT != 0 {
            let dir = drive_dir(sim.trans.gear);
            let burnout = self.burnout;
            if t.burnout_turn <= 0.0 || handbrake <= 0.0 || burnout <= 0.0 || throttle <= 0.1 || dir < 1.0 {
                if 0.0 < t.drift && 0.0 < handbrake && brake == 0.0 && 10.0 < fwd {
                    let sp = if fwd < 25.0 { fwd * fwd * 0.04 } else { fwd };
                    let rear = &sim.wheels[1];
                    let tau = rear.normal * -(sp * handbrake * steer_in * (n as f32 / nn as f32) * t.drift * mass);
                    let p = rear.centre;
                    pivot_torque(sim, body, tau, p - bpos, rot, inertia);
                }
            } else if n == nn {
                let e = &sim.engine;
                let s = (if 0.0 < e.omega_opt { e.omega / e.omega_opt } else { 0.0 }).max(0.0).powf(0.5) * steer_in;
                let front = &sim.wheels[0];
                let nrm = front.normal;
                if sign(r0.dot(nrm)) != sign(steer_in) {
                    let p = front.centre;
                    let wn = -body.angvel().dot(nrm);
                    let tgt = t.burnout_limit * s;
                    if sign(tgt) != sign(b.spin) {
                        b.spin = 0.0;
                    }
                    b.spin = ramp(b.spin, tgt, t.burnout_rate * dt);
                    let tau = nrm * -((b.spin - wn) * t.burnout_turn * mass);
                    pivot_torque(sim, body, tau, p - bpos, rot, inertia);
                }
                // FUN_003A6100 → FUN_0057A728: the front tyre's sideways and (below 5 m/s) rolling speed taken out
                // over 1 − BurnoutGrip.
                let front = &sim.wheels[0];
                let (vl, vg, lat, long) = (front.v_lat, front.v_long, front.lat_axis, front.long_axis);
                let a = accel_solve(1.0 - t.burnout_grip, vl * dt, vl, 0.0, 0.0);
                body.add_force(lat * (a * mass), true);
                if vg.abs() < 5.0 {
                    let a = accel_solve(1.0 - t.burnout_grip, vg * dt, vg, 0.0, 0.0);
                    body.add_force(long * (-a * mass), true);
                }
            }
            if burnout == 0.0 {
                b.spin = -body.angvel().y;
            }
        }

        // The front tyre's skid +0x168 is cleared every frame.
        sim.wheels[0].skid = 0.0;
        // Flag 0x10000: Spin180 / Reverse180 on the brakes, and the brake wobble.
        if self.flags & super::arcade::FLAG_SPIN180 != 0 {
            let braking = 0.0 < brake || 0.0 < handbrake;
            if braking && (0.0 < t.spin180 || 0.0 < t.reverse180 || 0.0 < t.wobble_amplitude) {
                let front = &sim.wheels[0];
                let (nrm, p) = (front.normal, front.centre);
                // −ω < 0: the driven wheels turning backwards.
                let k = if -omega < 0.0 { -t.reverse180 } else { t.spin180 };
                if 0.0 < brake && 0.0 < handbrake && k != 0.0 {
                    // n / N as an integer division (0x309E48): 1 only with both wheels down.
                    let all = (n / nn) as f32;
                    let tau = nrm * -(lin.dot(r0).abs() * brake * steer_in * all * k * mass);
                    pivot_torque(sim, body, tau, p - bpos, rot, inertia);
                }
                if t.wobble_amplitude != 0.0 {
                    if b.wobble < 0.0 {
                        if 44.7 < fwd {
                            b.wobble = 0.0;
                        }
                    } else if fwd < 15.645 {
                        b.wobble = -1.0;
                    }
                    if 0.0 <= b.wobble {
                        b.wobble += dt;
                        let freq = t.wobble_frequency;
                        b.wobble = if freq == 0.0 { 0.0 } else { b.wobble - (b.wobble / freq).trunc() * freq };
                        let mut a = if b.wobble <= freq * 0.5 { t.wobble_amplitude } else { -t.wobble_amplitude };
                        if brake == 0.0 {
                            if handbrake != 0.0 {
                                a *= handbrake;
                            }
                        } else {
                            a *= brake;
                        }
                        a *= 1.0 - steer_in.abs();
                        if fwd < 10.0 {
                            a *= fwd * 0.1;
                        }
                        let rear = &sim.wheels[1];
                        if rear.on_ground && flags & 1 == 0 {
                            let (f, p) = (rear.lat_axis * (a * mass), rear.centre);
                            force_at(sim, body, f, p);
                        }
                    }
                }
            } else if 0.0 <= b.wobble {
                b.wobble = -1.0;
            }
        }

        // Flag 0x20000 again: the drift thrust along the body z and the axle reactions eased by the handbrake.
        if self.flags & super::arcade::FLAG_DRIFT != 0 && 0.0 < t.drift_thrust {
            let bk = handbrake.max(0.0);
            if b.envelope < bk {
                b.envelope = bk;
            } else if bk < b.envelope {
                b.envelope = (b.envelope - t.drift_decay * dt).max(bk);
            }
            if 0.0 < b.envelope {
                let c = lin.normalize_or_zero().dot(r0).abs().clamp(0.0, 1.0);
                let k = if c <= 0.0 { 0.0 } else if 1.0 <= c { 1.0 } else { (c * std::f32::consts::FRAC_PI_2).sin() };
                let first = sim.driven.wheels[0];
                let car148 = -sim.driven.omega * sim.wheels[first].radius;
                let a = -(b.envelope * t.drift_thrust * car148 * (n as f32 / nn as f32) * k * throttle);
                // FUN_0057AFB0: an acceleration along R2.
                body.add_force(r2 * (a * mass), true);
            }
            for w in &mut sim.wheels {
                w.reaction *= 1.0 - bk * 0.5;
            }
        }

        // Flag 0x80000, Lean > 0, a wheel down: the balance. The roll (asin R0.y) is held at a target that eases toward
        // LeanFactor · the steering lean + (1 − LeanFactor) · the lateral-acceleration lean, by a torque about the
        // contact line.
        if self.flags & super::arcade::FLAG_LEAN != 0 && 0.0 < t.lean && n != 0 {
            let (w0, w1) = (&sim.wheels[0], &sim.wheels[1]);
            let (p, ax, nrm) = if n == 2 {
                ((w1.centre + w0.centre) * 0.5, (w1.centre - w0.centre) * (1.0 / wheelbase), (w1.normal + w0.normal) * 0.5)
            } else {
                let w = if w1.on_ground { w1 } else { w0 };
                (w.centre, w.long_axis, w.normal)
            };
            if -0.7 < r1.y {
                let mut amax = if flags & 1 != 0 { t.lean_angle_max } else { t.lean_angle };
                if b.stunt != 0 {
                    amax *= 0.6;
                }
                let lat = ax.cross(nrm);
                let mut spd = sim.speed;
                if 0.0 < handbrake && 0.0 < self.burnout && 0.0 < drive_dir(sim.trans.gear) {
                    amax = 0.5;
                    let e = &sim.engine;
                    spd = t.burnout_lean * if 0.0 < e.omega_opt { e.omega / e.omega_opt } else { 0.0 };
                }
                let opt = sim.tune.wheel_front.optimum_slip_percent;
                let turn = amax * ((spd * spd * steer_in.abs() * w0.steer * (1.0 - opt)) / wheelbase).atan2(-g);
                // FUN_0057BF70(0): this frame's force so far, ÷ mass; filtered at 0.1 (DAT_0061C31C = 2 while driving;
                // 0.05 in the garage's step mode 1).
                let acc = Vec3::from(body.user_force()) / mass;
                b.lat_acc = 0.9 * b.lat_acc + 0.1 * acc.dot(lat);
                let accel = b.lat_acc.atan2(-g);
                let mut lf = t.lean_factor;
                if 0.0 < self.burnout {
                    lf += (1.0 - lf) * self.burnout;
                }
                let target = (1.0 - lf) * amax * accel + lf * turn;
                let mut rate = t.lean_rate;
                if flags & 1 != 0 && b.stunt == 0 {
                    rate *= 1.15;
                }
                if (b.lean_target < 0.0 && 0.0 <= target) || (0.0 < b.lean_target && target <= 0.0) {
                    rate *= 1.4;
                }
                b.lean_target = ramp(b.lean_target, target, rate * dt);
                let e = asin(r0.y) - b.lean_target;
                let de = (e - b.lean_prev) * hz;
                b.lean_prev = e;
                let mag = -(pd(t.lean, t.lean_limit, t.lean_damp, e, de) * sim.aero_scale) * mass;
                pivot_torque(sim, body, ax * mag, p - bpos, rot, inertia);
            }
        }

        // Flag 0x100000: the wheelie (WheelieAngle > 0) and the stoppie (NosieAngle > 0).
        if self.flags & super::arcade::FLAG_WHEELIE != 0 {
            if 0.0 < t.wheelie_angle {
                self.bike_wheelie(b, sim, body, ai);
            }
            if 0.0 < t.nosie_angle {
                self.bike_stoppie(b, sim, body);
            }
        }

        // Air control (car +0x14C bit 0 clear, flag 0x40000): with the stunt button held in the air and no stunt, yaw
        // from stick X, pitch from stick Y and the roll held at LeanAngle · the lean the sideways speed asks for.
        if !iac_locked
            && self.flags & 0x40000 != 0 && flags & 1 != 0 && 0.0 < sim.airtime && self.lean_state == 0 && b.stunt == 0 && (0.0 < t.yaw || 0.0 < t.pitch || 0.0 < t.roll_torque) {
            let h = Vec3::new(r0.x, 0.0, r0.z).normalize_or_zero();
            let f = lin.dot(h);
            let roll_tgt = t.lean_angle * ((f * f.abs()) / wheelbase).atan2(-g);
            if 0.1 < sim.airtime {
                // FUN_0057B0E8 / FUN_0057B018: yaw about R1 (× Iy), pitch about R0 (× Ix).
                body.add_torque(r1 * (-t.yaw * stick_x * inertia.y), true);
                body.add_torque(r0 * (t.pitch * stick_y * inertia.x), true);
                let roll = asin(r0.y) - roll_tgt;
                let d = roll - b.air_prev;
                b.air_prev = roll;
                let mut k = t.roll_torque;
                let mut e = roll;
                if 0.0 < t.roll_limit {
                    e = e.clamp(-t.roll_limit, t.roll_limit);
                    k = t.roll_torque / t.roll_limit;
                }
                let sq = if 0.0 < k { k.sqrt() } else { 0.0 };
                // FUN_0057B080: about R2 (× Iz).
                body.add_torque(r2 * (-(k * e + 2.0 * t.roll_damp * sq * d * hz) * inertia.z), true);
            } else {
                b.air_prev = asin(r0.y) - roll_tgt;
            }
        }

        // Reverse: in reverse gear with throttle, no handbrake, under 0.25 s in the air and the rear tyre down, a push
        // along the rear tyre's long axis holding the reverse speed at the transmission's Reverse (mph).
        if sim.trans.gear == 0 && 0.0 < throttle && handbrake == 0.0 && sim.airtime < 0.25 && sim.wheels[1].on_ground {
            let v = -sim.tune.trans.reverse * 0.447 - fwd;
            let v = v.clamp(-t.reverse_limit, t.reverse_limit);
            let rear = &sim.wheels[1];
            // car +0x34 holds no trailer on a bike: the collider's vt+0x20 (FUN_004DC380) at the rear tyre centre.
            let f = rear.long_axis * (-v * t.reverse_acc * mass);
            let p = rear.centre;
            force_at_body(sim, body, f, p);
        }
    }

    /// Branch E1 of FUN_00309070: the wheelie (V +0x10 = 1, ending 99).
    fn bike_wheelie(&mut self, b: &mut BikeState, sim: &mut CarSim, body: &mut RigidBody, ai: bool) {
        let t = self.tune.clone();
        let dt = super::wheel::DT;
        let hz = super::wheel::HZ;
        let rot: Quat = *body.rotation();
        let r = Mat3::from_quat(rot);
        let (r1y, r2y) = (r.col(1).y, r.col(2).y);
        let (flags, stick_y) = (self.inputs.flags, self.inputs.stick_y);
        let i = sim.inputs;
        let mass = sim.tune.mass;
        let inertia = sim.mass_properties().principal_inertia();
        // Start: stunt held, the driven wheels rolling forward (ω < 0), over 5 m/s, the rear tyre down, throttle over
        // 0.1 without the brake and stick Y above 0.5.
        if b.stunt == 0 && flags & 1 != 0 && sim.driven.omega < 0.0 && 5.0 < sim.speed && sim.wheels[1].on_ground && 0.1 < i.throttle && i.brake == 0.0 && 0.5 < stick_y {
            b.stunt = 1;
            b.boost = t.wheelie_boost_duration;
            b.stunt_prev = 0.0;
            b.wheelie_target = asin(r2y);
        }
        if b.stunt == 1 {
            let air = sim.airtime;
            if (air < 0.25 && flags & 1 == 0) || i.throttle == 0.0 || 0.9 < i.brake || r1y < -0.7 || sim.speed < 4.47 || stick_y < -0.5 {
                b.boost = 0.0;
                b.stunt = 99;
            } else if sim.wheels[0].on_ground && b.boost <= 0.0 {
                b.boost = 0.0;
                b.stunt = 99;
            }
        }
        if b.stunt == 99 && (sim.wheels[0].on_ground || 0.25 < sim.airtime) {
            b.stunt = 0;
            b.boost = 0.0;
        }
        if b.stunt < 1 {
            return;
        }
        if !ai {
            b.wheelie_dist = sim.speed * dt;
        }
        let rear = &sim.wheels[1];
        let ax = rear.lat_axis;
        let mut u = (stick_y + 1.0) * 0.5 * i.throttle;
        if flags & 1 == 0 {
            u *= 0.0;
        }
        let u = u.clamp(0.0, 1.0);
        let u = if 0.0 < u { if u < 1.0 { (u * std::f32::consts::PI * 0.5).sin() } else { 1.0 } } else { 0.0 };
        let mut u = u + u - 1.0;
        if b.stunt == 99 {
            u = -1.0;
        }
        if u < 0.0 {
            u *= 0.15;
        }
        let mut tgt = -u * t.wheelie_angle;
        let pitch = asin(r2y);
        if pitch < -1.30875 {
            tgt = -2.094;
        }
        b.wheelie_target = ramp(b.wheelie_target, tgt, t.wheelie_rate * dt);
        let e = asin(r2y) - b.wheelie_target;
        let de = if b.stunt_prev != 0.0 { (e - b.stunt_prev) * hz } else { 0.0 };
        b.stunt_prev = e;
        let mag = pd(t.wheelie, t.wheelie_limit, t.wheelie_damp, e, de) * mass;
        let p = rear.centre;
        let bpos = sim.body_pos(body);
        pivot_torque(sim, body, ax * mag, p - bpos, rot, inertia);
        if 0.0 < b.boost {
            // The boost below top gear with the rear tyre down, fading to 0 at the transmission's High (mph).
            if sim.wheels[1].on_ground && sim.trans.gear < sim.trans.count() - 1 {
                let rear = &sim.wheels[1];
                let k = -t.wheelie_boost_acc * mass * (1.0 - (sim.speed * 2.237) / sim.tune.trans.high);
                let (f, p) = (rear.long_axis * k, rear.centre);
                force_at(sim, body, f, p);
            }
            b.boost = (b.boost - dt).max(0.0);
        }
    }

    /// Branch E2 of FUN_00309070: the stoppie (V +0x10 = −1, ending −99).
    fn bike_stoppie(&mut self, b: &mut BikeState, sim: &mut CarSim, body: &mut RigidBody) {
        let t = self.tune.clone();
        let dt = super::wheel::DT;
        let hz = super::wheel::HZ;
        let rot: Quat = *body.rotation();
        let r = Mat3::from_quat(rot);
        let (r1y, r2y) = (r.col(1).y, r.col(2).y);
        let (flags, stick_x, stick_y) = (self.inputs.flags, self.inputs.stick_x, self.inputs.stick_y);
        let i = sim.inputs;
        let mass = sim.tune.mass;
        let inertia = sim.mass_properties().principal_inertia();
        // Start: stunt held, the front tyre down, braking with the throttle under 0.1, stick Y under 0.1 and stick X
        // within ±0.5.
        if b.stunt == 0 && flags & 1 != 0 && sim.wheels[0].on_ground && 0.0 < i.brake && i.throttle < 0.1 && stick_y < 0.1 && stick_x.abs() < 0.5 {
            b.stunt = -1;
            b.boost = t.wheelie_boost_duration;
            b.stunt_prev = 0.0;
        }
        if b.stunt == -1 {
            let air = sim.airtime;
            if (air < 0.25 && flags & 1 == 0) || r1y < -0.7 || sim.speed < 4.47 {
                b.boost = 0.0;
                b.stunt = -99;
            } else if sim.wheels[1].on_ground && (0.9 < stick_y || b.boost <= 0.0) {
                b.boost = 0.0;
                b.stunt = -99;
            }
        }
        if b.stunt == -99 && (sim.wheels[1].on_ground || 0.25 < sim.airtime) {
            b.stunt = 0;
            b.boost = 0.0;
        }
        if 0 <= b.stunt {
            return;
        }
        let front = &sim.wheels[0];
        let ax = front.lat_axis;
        let u = (1.0 - stick_y) * 0.5;
        // FUN_0041C790 = cos.
        let c = if 0.0 < u { if u < 1.0 { (u * std::f32::consts::PI * 0.5).cos() } else { 0.0 } } else { 1.0 };
        let mut tgt = i.brake * (1.0 - c);
        if sim.speed < 10.0 {
            tgt *= sim.speed * 0.1;
        }
        tgt *= t.nosie_angle;
        if 1.30875 < asin(r2y) {
            tgt = 2.094;
        }
        let e = asin(r2y) - tgt;
        let de = if b.stunt_prev != 0.0 { (e - b.stunt_prev) * hz } else { 0.0 };
        b.stunt_prev = e;
        let mag = pd(t.wheelie, t.wheelie_limit, t.wheelie_damp, e, de) * mass;
        let p = front.centre;
        let bpos = sim.body_pos(body);
        pivot_torque(sim, body, ax * mag, p - bpos, rot, inertia);
        if 0.0 < b.boost {
            b.boost = (b.boost - dt).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_seeds_the_wobble_and_envelope() {
        let t = ArcadeTune { drift_thrust: 2.0, ..Default::default() };
        let mut b = BikeState { stunt: 1, spin: 3.0, ..Default::default() };
        b.reset(&t);
        assert_eq!((b.stunt, b.spin, b.wobble, b.envelope), (0, 0.0, -1.0, 2.0));
        let t = ArcadeTune { drift_thrust: 2.0, drift_decay: 1.0, ..Default::default() };
        b.reset(&t);
        assert_eq!(b.envelope, 0.0);
    }

    #[test]
    fn pd_clamps_and_rescales() {
        // Lean 20, LeanLimit 0.23: k = 20 / 0.23, the error clamped.
        let v = pd(20.0, 0.23, 0.21, 1.0, 0.0);
        assert!((v - 20.0).abs() < 1e-3);
        let v = pd(4.0, 0.0, 0.5, 0.1, 2.0);
        assert!((v - (0.4 + 2.0 * 0.5 * 2.0 * 2.0)).abs() < 1e-5);
    }
}

//! The assembled car simulation: the game's input step, ground probes, suspension, drivetrain, tyres, engine,
//! transmission and aero, driving a Rapier rigid body (Rapier only integrates the body and resolves its collisions
//! with the city). See docs/formats/vehicle-physics.md.
//!
//! Interim choices (checklist "Known guesses to replace", GU-16): the per-frame order of the components (the game's
//! dispatcher is not traced); the chassis collider = a box of the tune's Size; the probe-normal factor c = n·up; reverse selection
//! (brake at a standstill selects reverse, throttle selects first) because the controller code is not traced.

use super::drivetrain::Axle;
use super::engine::Engine;
use super::transmission::Transmission;
use super::tune::CarTune;
use super::wheel::{DT, Wheel};
use glam::{Mat3, Quat, Vec3};
use rapier3d::prelude::*;

/// World gravity magnitude used by the game's static-load maths (FUN_0025EE00: 9.8 · BoundGravity · mass).
pub const GRAVITY: f32 = 9.8;

/// Driver inputs in the game's units: steer −1..1 (car +0x6C), throttle 0..1 (+0x70), brake 0..1 (+0x74),
/// handbrake (+0x78).
#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    pub steer: f32,
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
}

pub struct CarSim {
    pub tune: CarTune,
    pub wheels: Vec<Wheel>,
    pub engine: Engine,
    pub trans: Transmission,
    pub driven: Axle,
    pub free: Option<Axle>,
    /// car +0xCC hold-brake ramp.
    hold: f32,
    /// car +0xB0 speed.
    pub speed: f32,
    pub inputs: Inputs,
    /// Centre of mass in model space: the body reference point (ModelOffset car +0x50, with z replaced by the
    /// front/rear axle midpoint, FUN_0025EE00 step 1 under DAT_00615BA3 which the wrapper sets) plus the tune's
    /// CenterOfMass (body space, FUN_0059CF50: world COM = R·CoM + position).
    pub com: Vec3,
    /// Lateral COM shift currently applied by the arcade lean (FUN_002DDB98), included in `com`.
    pub com_lean_shift: f32,
}

impl CarSim {
    /// FUN_0025EE00 setup. `mounts`: (front, model-space hub position) for each wheel, in the order the model gives.
    pub fn new(tune: CarTune, mounts: &[(bool, Vec3)]) -> CarSim {
        // Wheel order as in the game: whl0/whl1 front (car +0xD8 / +0xE0), whl2/whl3 rear (+0xDC / +0xE4), each
        // pair ordered left (x < 0) then right.
        let mut front: Vec<Vec3> = mounts.iter().filter(|m| m.0).map(|m| m.1).collect();
        let mut rear: Vec<Vec3> = mounts.iter().filter(|m| !m.0).map(|m| m.1).collect();
        front.sort_by(|a, b| a.x.total_cmp(&b.x));
        rear.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut wheels: Vec<Wheel> = front.iter().map(|&m| Wheel::new(tune.wheel_front.clone(), true, m)).collect();
        wheels.extend(rear.iter().map(|&m| Wheel::new(tune.wheel_back.clone(), false, m)));
        let nf = front.len();
        let front_idx: Vec<usize> = (0..nf).collect();
        let rear_idx: Vec<usize> = (nf..wheels.len()).collect();

        // Static loads and spring constants (FUN_00267B90 → FUN_00267C90 / FUN_00267D60).
        let gravity = GRAVITY * tune.bound_gravity;
        let weight = gravity * tune.mass;
        let mo = Vec3::from(tune.model_offset);
        let (zf, zr) = (front.first().map(|m| m.z), rear.first().map(|m| m.z));
        let origin_z = match (zf, zr) {
            (Some(f), Some(r)) => (f + r) * 0.5,
            _ => mo.z,
        };
        let com = Vec3::new(mo.x, mo.y, origin_z) + Vec3::from(tune.center_of_mass);
        for w in &mut wheels {
            let p = w.static_load(weight, com).max(1.0);
            w.set_preload(p, gravity);
        }

        let engine = Engine::new(tune.engine.clone());
        let trans = Transmission::new(tune.trans.clone(), &engine, wheels.first().map(|w| w.radius));
        // Drivetrain wiring by DrivetrainType (vehicle-setup.md §4.1): 0 rear drive, 1 front drive, 2-3 all wheels.
        let (driven_idx, free_idx) = match tune.drivetrain_type {
            0 => (rear_idx, Some(front_idx)),
            1 => (front_idx, Some(rear_idx)),
            _ => ((0..wheels.len()).collect(), None),
        };
        let driven = Axle::new(tune.drivetrain.clone(), driven_idx, true);
        let free = free_idx.map(|i| Axle::new(tune.freetrain.clone(), i, false));
        CarSim { tune, wheels, engine, trans, driven, free, hold: 0.0, speed: 0.0, inputs: Inputs::default(), com, com_lean_shift: 0.0 }
    }

    /// Rapier mass properties: mass, the centre of mass, and the box inertia of InertiaBox (FUN_00579280 →
    /// FUN_003A7B90: m·(y²+z²)/12, m·(x²+z²)/12, m·(x²+y²)/12, verified in the disassembly).
    pub fn mass_properties(&self) -> MassProperties {
        let m = self.tune.mass;
        let [x, y, z] = self.tune.inertia_box;
        let inertia = Vec3::new(m / 12.0 * (y * y + z * z), m / 12.0 * (x * x + z * z), m / 12.0 * (x * x + y * y));
        MassProperties::new(self.com, m, inertia)
    }

    /// FUN_002DD710: the wrapper's speed-dependent steering factor (car tune +0x94 / +0x98 / +0x9C).
    fn steer_factor(&self, v: f32, w94: f32, w98: f32, w9c: f32) -> f32 {
        if 0.0 < w9c && w98 <= v {
            if v < w9c {
                let u = (v - w98) / (w9c - w98);
                let s = if 0.0 < u { if u < 1.0 { (u * std::f32::consts::FRAC_PI_2).sin() } else { 1.0 } } else { 0.0 };
                (w94 - 1.0) * s + 1.0
            } else {
                w94
            }
        } else {
            1.0
        }
    }

    /// Probe rays (origin, direction, length) for the current body pose: from SuspensionLimit + 0.5 above each
    /// mount down to TravelExtent + 1.414·radius below it (FUN_00268248 / FUN_00268260).
    pub fn probes(&self, body: &RigidBody) -> Vec<(Vec3, Vec3, f32)> {
        let rot: Quat = *body.rotation();
        let pos: Vec3 = body.translation();
        let up = rot * Vec3::Y;
        self.wheels.iter().map(|w| (rot * w.mount + pos + up * w.top(), -up, w.top() + w.bottom())).collect()
    }

    /// One frame. `hits`: per wheel, the probe hit (distance, normal) from [`CarSim::probes`].
    pub fn step(&mut self, body: &mut RigidBody, hits: &[Option<(f32, Vec3)>]) {
        let steer_tune = (self.tune.w94, self.tune.w98, self.tune.w9c);
        let rot: Quat = *body.rotation();
        let pos: Vec3 = body.translation();
        let lin: Vec3 = body.linvel();
        let ang: Vec3 = body.angvel();
        let com_world = rot * self.com + pos;
        let up = rot * Vec3::Y;
        let fwd = rot * -Vec3::Z;
        self.speed = lin.length();

        // Input step (wrapper path for the player car, FUN_002DDBD8 / core 0x25FA68).
        let inp = self.inputs;
        let factor = self.steer_factor(lin.dot(fwd).abs(), steer_tune.0, steer_tune.1, steer_tune.2);
        let s = inp.steer * factor;
        for w in &mut self.wheels {
            let steer = if w.front { s } else { -s };
            let a = -steer * w.tune.steering_limit;
            let sgnx = if 0.0 < w.mount.x { 1.0 } else if w.mount.x < 0.0 { -1.0 } else { 0.0 };
            w.brake = inp.brake * w.brake_max + inp.handbrake * w.handbrake_max;
            w.steer = a * (1.0 - sgnx * w.tune.steering_offset * a);
        }
        self.trans.block_up = false;
        // Hold brake (wrapper: throttle ≤ 0.05 and speed < 4.47 m/s).
        if inp.throttle <= 0.05 {
            if self.speed < 4.47 {
                if self.hold == 0.0 {
                    self.hold = 0.25;
                }
                self.hold = (self.hold + 0.05).min(1.0);
            }
        } else {
            self.hold = 0.0;
        }
        if 0.0 < self.hold {
            for w in &mut self.wheels {
                w.brake = self.hold * w.preload * w.radius * w.tune.static_fric;
            }
            self.trans.block_up = true;
        }
        self.engine.throttle = inp.throttle;
        if 0.0 < self.engine.boost_timer && (0.0 < inp.brake || 0.0 < inp.handbrake || inp.throttle <= 0.0) {
            self.engine.boost_timer = 0.0;
            self.trans.block_up = false;
        }

        // Ground probes and suspension (FUN_0025FEB8 + FUN_00269148 first half).
        for (w, &hit) in self.wheels.iter_mut().zip(hits) {
            let mount_world = rot * w.mount + pos;
            let top = w.top();
            let len = top + w.bottom();
            let origin = mount_world + up * top;
            w.contact = hit.is_some();
            match hit {
                Some((dist, normal)) => {
                    let t = dist / len;
                    let point = origin - up * dist;
                    w.centre = point;
                    let steer_rot = rot * Quat::from_rotation_y(w.steer);
                    let (axle, wheel_z) = (steer_rot * Vec3::X, steer_rot * Vec3::Z);
                    let r = point - com_world;
                    let v = lin + ang.cross(r);
                    w.set_contact(normal, axle, v);
                    // FUN_00269148 (DAT_00615BA4 = 1): c = min(longitudinal axis · wheel z, lateral axis · wheel x);
                    // w = contact normal · body up.
                    let c = w.long_axis.dot(wheel_z).min(w.lat_axis.dot(axle));
                    let wn = normal.dot(up);
                    let travel = w.travel_for(t, c).min(w.tune.travel_limit).max(-w.tune.travel_extent);
                    w.suspend(travel, wn, true);
                }
                None => {
                    w.suspend(0.0, 1.0, false);
                    w.centre = mount_world - up * w.radius;
                }
            }
        }

        // Engine (clutch, shift), drivetrains, tyres, automatic gearbox.
        self.engine.step(&mut self.trans, &mut self.driven, DT);
        self.driven.solve(&mut self.wheels, Some(&mut self.engine), Some(&self.trans));
        if let Some(free) = &mut self.free {
            free.solve(&mut self.wheels, None, None);
        }
        body.reset_forces(true);
        body.reset_torques(true);
        for w in &mut self.wheels {
            let f = w.tyre_force();
            if f != Vec3::ZERO {
                body.add_force_at_point(f, w.centre, true);
            }
            w.angle = (w.angle + w.spin * DT) % std::f32::consts::TAU;
        }
        let slips: Vec<f32> = self.wheels.iter().map(|w| w.skid).collect();
        let contacts: Vec<bool> = self.wheels.iter().map(|w| w.on_ground).collect();
        self.trans.auto_shift(&self.engine, &slips, &contacts, DT);

        // Aero (FUN_0026B480).
        self.aero(body, rot, lin, ang);
        if std::env::var_os("MC3_SIMDBG").is_some() {
            let w = &self.wheels;
            eprintln!(
                "rpm {:.0} gear {} req {} shifting {} st {:.2} clutch {} axle {:.2} thr {:.2} T {:.0} hold {:.2} | loads {:?} | flong {:?} | spin {:?} | vlong {:?} | contact {:?}",
                self.engine.rpm(), self.trans.gear, self.trans.shift_request, self.engine.shifting, self.engine.shift_timer, self.driven.engaged, self.driven.omega, self.engine.throttle, self.engine.torque, self.hold,
                w.iter().map(|w| w.load as i32).collect::<Vec<_>>(),
                w.iter().map(|w| w.f_long as i32).collect::<Vec<_>>(),
                w.iter().map(|w| (w.spin * 10.0).round() / 10.0).collect::<Vec<_>>(),
                w.iter().map(|w| (w.v_long * 10.0).round() / 10.0).collect::<Vec<_>>(),
                w.iter().map(|w| w.contact).collect::<Vec<_>>(),
            );
        }
    }

    fn aero(&self, body: &mut RigidBody, rot: Quat, lin: Vec3, ang: Vec3) {
        let a = &self.tune.aero;
        let m = self.tune.mass;
        let inertia = self.mass_properties().principal_inertia();
        let axes = Mat3::from_quat(rot);
        let mut torque = Vec3::ZERO;
        for i in 0..3 {
            let axis = axes.col(i);
            let w = ang.dot(axis);
            if 0.1 < w.abs() {
                let sign = if w < 0.0 { 1.0 } else { -1.0 };
                let mut t = sign * a.ang_c_damp[i] - w * a.ang_vel_damp[i] - w.abs() * w * a.ang_vel2_damp[i];
                if w.abs() < t.abs() * DT {
                    t = -w * super::wheel::HZ;
                }
                if w.abs() < 1.0 {
                    t *= w.abs();
                }
                torque += axis * (t * inertia[i]);
            }
        }
        body.add_torque(torque, true);
        let v = self.speed;
        if 15.0 < v {
            let n = self.wheels.len().max(1) as f32;
            let stops = self.wheels.iter().filter(|w| w.bump_stop).count() as f32;
            let scale = if stops == 0.0 { self.wheels.iter().filter(|w| w.on_ground).count() as f32 / n } else { 1.0 - stops / n };
            let up = rot * Vec3::Y;
            body.add_force(up * (-a.down * 0.001 * v * v * m * scale), true);
        }
        if 10.0 < v {
            body.add_force(lin * (-a.drag * 0.001 * v * m), true);
        }
    }

    pub fn reset(&mut self) {
        self.engine.reset();
        self.driven.reset();
        if let Some(f) = &mut self.free {
            f.reset();
        }
        self.hold = 0.0;
        if 1 < self.trans.gear {
            self.trans.set_gear(2);
        }
    }
}

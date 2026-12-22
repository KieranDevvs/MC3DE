//! The assembled car simulation: the game's input step, ground probes, suspension, drivetrain, tyres, engine,
//! transmission and aero, driving a Rapier rigid body (Rapier only integrates the body and resolves its collisions
//! with the city). See docs/formats/vehicle-physics.md.
//!
//! The frame follows the game's dispatcher FUN_002C3338; the body's velocity step is the game's (implicit suspension
//! damping), and Rapier only moves the body and resolves its collisions. Interim choices (checklist "Known guesses
//! to replace", GU-16): the chassis collider is a box (V-01: Rapier's contacts, not the game's bound); the axle anti-roll runs
//! after the tyres; gravity is added to the body force before the step (GU-06).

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

/// A level object under a wheel (wheel +0x48).
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    /// Its velocity at the contact point: an active body's (FUN_004DB650 → vt+0x40), a driving traffic car's heading ·
    /// speed (vt+0x20, FUN_0022A1F0), else 0.
    pub velocity: Vec3,
    pub mass: f32,
    /// Level state 1 / 5.
    pub active: bool,
}

pub struct CarSim {
    pub tune: CarTune,
    pub wheels: Vec<Wheel>,
    /// The tyre tracks (car +0x3C, one per wheel; FUN_0050C628), fed by the owner update (`Vehicle`).
    pub tracks: crate::tyre_tracks::CarTracks,
    pub engine: Engine,
    pub trans: Transmission,
    pub driven: Axle,
    pub free: Option<Axle>,
    /// car +0xCC hold-brake ramp.
    hold: f32,
    /// The axle midpoint z the static loads are taken about (FUN_0025EE00 under DAT_00615BA3).
    mid_z: f32,
    /// Car +0xB8: the drivetrain type in use (the tune's DrivetrainType; a burnout switches 2 / 3 to 0 / 1).
    pub drive_type: i32,
    /// Whether the previous frame's burnout state +0x14E was 1 or 2 (held), for the boost refill.
    pub burnout_held: bool,
    /// Set by the burnout hold (FUN_002DDBD8, car +0x14E 1 / 2) for this step: the free axle's wheels brake at 2.0
    /// (FUN_0026AC98(2.0, wheel)) and the driven axle's not at all, after the hold brake.
    pub burnout_brakes: bool,
    /// car +0xB0 speed.
    pub speed: f32,
    pub inputs: Inputs,
    /// car +0x5C CenterOfMass: the point (body space, from the body origin) that force moments are taken about
    /// (FUN_00269E48 tyre forces and FUN_0059CF50: arm = point − (position + R·CoM)). The rigid body itself
    /// rotates about its position, which is the instance/model origin (FUN_00268D60 uses the instance matrix and
    /// body +0x60 interchangeably), with the InertiaBox inertia; gravity acts there. The arcade lean moves its x.
    pub cog: Vec3,
    /// Lateral CoM shift currently applied by the arcade lean (FUN_002DDB98), included in `cog`.
    pub com_lean_shift: f32,
    /// The re-apply's inputs (FUN_002E2290 → FUN_002E01F8 → FUN_002E3C08): the wheel tunes with the carcfg settings,
    /// the blended CenterOfMass and the carcfg's centre-of-mass drop.
    pub base_wheels: (super::tune::WheelTune, super::tune::WheelTune),
    pub base_com: [f32; 3],
    pub com_drop: f32,
    /// Rigid-body accumulators for the suspension damper (body +0xF0 / +0xFC impulse, +0x110 / +0x140 / +0x170
    /// matrices, +0x1A0 flag), filled by the tyre-force step and consumed by [`CarSim::integrate`].
    pub damper: Damper,
    /// The physics surface list and, per wheel, the surface of this frame's probe hit (set by the caller).
    pub surfaces: super::surface::Surfaces,
    pub wheel_surfaces: Vec<Option<usize>>,
    /// Per wheel, the level object its probe met (`Ground`; None on the city), set before [`CarSim::step`].
    pub grounds: Vec<Option<Ground>>,
    /// The game's shared LCG (DAT_006D5550), used by the surface bump.
    pub rand: crate::engine_sound::Lcg,
    /// car +0x154: time airborne (the wrapper's vtable +0x38 returns it; −1 on the landing frame).
    /// The bound's CG offset in model space: (ModelOffset x, y, axle-midpoint z); the rigid body's position.
    pub cg_offset: Vec3,
    /// The fluid object (car +0x0C); its in-fluid flag is `Car::in_fluid`.
    pub buoyancy: super::buoyancy::Buoyancy,
    pub airtime: f32,
    /// car +0x170..+0x178: the take-off point, the phInst's position (owner +0x18 → +0x34..+0x3C) stored on every
    /// frame on the ground that is not a landing (FUN_002DF0C8, 0x2DF500..0x2DF520); zeroed by the car reset.
    pub takeoff: Vec3,
    /// A landing after more than 0.5 s in the air (FUN_002DF0C8's player-only statistics, taken by the caller):
    /// (airtime, the x-z distance from the take-off point, 0 when that point is (0, 0, 0)).
    pub landing: Option<(f32, f32)>,
    /// car +0x158: time at ≤ 10 m/s (+0xB0) with all four inputs (+0x6C..+0x78) zero (FUN_002DF0C8).
    pub idle_time: f32,
    /// aero (car +8) +0x04: the aero scale (1.0 at reset, FUN_0026B418).
    pub aero_scale: f32,
    /// A two-wheeler's rider is tucked (FUN_0030C028: the stunt button held with the stick Y below −0.5; only the
    /// player's set-up gives the aero its controller, 0x50BB14).
    pub tuck: bool,
    /// The aero object's +0x28: drag added by the battle races' handicap / heavy flag (FUN_002DAEC8, 0x2DB114).
    pub extra_drag: f32,
    /// The tune's values before the carcfg multipliers +0xD3 / +0xD4 / +0xD5 (built at 100): front and rear
    /// (StaticFric, SlidingFric), then Aero (AngCDamp[1], AngVel2Damp[1]) ([`CarSim::set_grip`]).
    pub grip_base: [[f32; 2]; 3],
}

/// The rigid body's implicit-damping accumulators (FUN_0057AA18). Matrices are in world space.
#[derive(Clone, Debug, Default)]
pub struct Damper {
    /// +0x1A0: set when any wheel added a damper this frame (selects the implicit step FUN_00579E10).
    pub active: bool,
    /// +0xF0 linear impulse, +0xFC its moment r × J.
    pub imp_lin: Vec3,
    pub imp_ang: Vec3,
    /// +0x110 Σ K, +0x140 Σ [r]×·K, +0x170 Σ −[r]×·K·[r]× (K = n⊗n·stiffness·SuspensionDampFactor).
    pub k: Mat3,
    pub d: Mat3,
    pub e: Mat3,
}

impl Damper {
    /// FUN_0057AA18(body, J, point, K, r).
    pub fn add(&mut self, j: Vec3, k: Mat3, r: Vec3) {
        self.active = true;
        self.imp_lin += j;
        self.imp_ang += r.cross(j);
        self.k += k;
        // [r]× with rows (0, −rz, ry), (rz, 0, −rx), (−ry, rx, 0); glam matrices are column-major.
        let rx = Mat3::from_cols(Vec3::new(0.0, r.z, -r.y), Vec3::new(-r.z, 0.0, r.x), Vec3::new(r.y, -r.x, 0.0));
        let rk = rx * k;
        self.d += rk;
        // FUN_00241478 replaces each row a by r × a, i.e. M·[r]×ᵀ = −M·[r]×.
        self.e += rk * rx.transpose();
    }
}

/// FUN_002DF0C8's bound material: friction (BoundFriction − 1)·g + 1 and elasticity (BoundElasticity − 0.25)·g + 0.25
/// with g = max(up y, 0); the elasticity is WD4 (tune +0xD4) while airtime > 0.25 or the aero scale > 1.
pub fn bound_material(friction: f32, elasticity: f32, wd4: f32, airtime: f32, aero_scale: f32, up_y: f32) -> (f32, f32) {
    let g = up_y.max(0.0);
    let e = if 0.25 < airtime || 1.0 < aero_scale { wd4 } else { (elasticity - 0.25) * g + 0.25 };
    ((friction - 1.0) * g + 1.0, e)
}

#[cfg(test)]
mod bound_material_tests {
    use super::bound_material;

    #[test]
    fn upright_uses_the_tune_and_upside_down_the_defaults() {
        let (f, e) = bound_material(0.3, 0.1, 0.5, 0.0, 1.0, 1.0);
        assert!((f - 0.3).abs() < 1e-6 && (e - 0.1).abs() < 1e-6);
        assert_eq!(bound_material(0.3, 0.1, 0.5, 0.0, 1.0, -0.7), (1.0, 0.25));
        let (f, e) = bound_material(0.3, 0.1, 0.5, 0.0, 1.0, 0.5);
        assert!((f - 0.65).abs() < 1e-6 && (e - 0.175).abs() < 1e-6);
        // Airborne for over 0.25 s, or a raised aero scale: WD4 elasticity, friction still blended.
        assert_eq!(bound_material(0.3, 0.1, 0.5, 0.3, 1.0, 1.0), (0.3, 0.5));
        assert_eq!(bound_material(0.3, 0.1, 0.5, 0.0, 1.5, 1.0), (0.3, 0.5));
    }
}

/// FUN_0026C190's roll acceleration for one axle (FUN_0057B080 argument). Setup FUN_0026BE60: +0x58 = TorqueCoef,
/// +0x5C = 2·DampCoef·√TorqueCoef (0 when TorqueCoef ≤ 0). Data defaults FUN_0026C488: 2.5 / 0.25.
#[allow(dead_code)]
pub fn axle_roll(l: &Wheel, r: &Wheel, tune: &super::tune::AxleTune) -> f32 {
    let k = tune.torque_coef;
    if k == 0.0 {
        return 0.0;
    }
    let c = if 0.0 < k { 2.0 * tune.damp_coef * k.sqrt() } else { 0.0 };
    // FUN_00268418: travel clamped to [−TravelExtent, TravelLimit] minus the suspension offset +0x118, less the
    // tyre squash min(0.2r, 0.05·r·load/preload) when positive.
    let h = |w: &Wheel| {
        let squash = (w.radius * 0.05 * w.load / w.preload).min(w.radius * 0.2).max(0.0);
        w.travel.min(w.tune.travel_limit).max(-w.tune.travel_extent) - w.offset - squash
    };
    let d = h(l) - h(r);
    // Applied only towards the wheel that is up and in contact (+0x171).
    if !((0.01 < d && l.on_ground) || (d < -0.01 && r.on_ground)) {
        return 0.0;
    }
    -((d / (l.tune.suspension_extent + l.tune.suspension_limit)) * k + (l.susp_vel - r.susp_vel) * c)
}

/// Rigid-body angular speed limit (body +0x24 = 0x41490FDB, set by the constructor at 0x5789DC).
pub const MAX_ANGULAR_SPEED: f32 = 12.566371;

impl CarSim {
    /// Car +0xCC: the hold-brake ramp (read by the rider's burnout request).
    pub fn hold(&self) -> f32 {
        self.hold
    }

    /// FUN_0025EE00 setup. `mounts`: (front, model-space hub position) for each wheel, in the order the model gives.
    pub fn new(mut tune: CarTune, mounts: &[(bool, Vec3)]) -> CarSim {
        // Wheel order as in the game: whl0/whl1 front (car +0xD8 / +0xE0), whl2/whl3 rear (+0xDC / +0xE4), each
        // pair ordered left (x < 0) then right.
        let mut front: Vec<Vec3> = mounts.iter().filter(|m| m.0).map(|m| m.1).collect();
        let mut rear: Vec<Vec3> = mounts.iter().filter(|m| !m.0).map(|m| m.1).collect();
        front.sort_by(|a, b| a.x.total_cmp(&b.x));
        rear.sort_by(|a, b| a.x.total_cmp(&b.x));
        // The carcfg wheel settings (FUN_002E01F8 / FUN_002E3C08); the model's wheel diameters are 2 × the height of
        // the front-left and rear-left wheel bones (FUN_002CA730; M+0x3824 / M+0x3828 record +0x14).
        let base_com = tune.center_of_mass;
        let com_drop = match tune.carcfg_wheels.clone() {
            Some(s) => {
                let model_d = [front.first().map_or(-0.3, |m| 2.0 * m.y), rear.first().map_or(-0.3, |m| 2.0 * m.y)];
                // FUN_002E2300 (a per-part tuned car) rebuilds the air suspension's depths before FUN_002E01F8 writes
                // the ride heights.
                if let (true, Some(g), Some(air)) = (tune.upgraded, tune.geometry.clone(), tune.air_ride.as_mut()) {
                    let d = super::upgrade::air_depths(&g, s.diameters(model_d), [tune.wheel_front.suspension_offset, tune.wheel_back.suspension_offset]);
                    (air.front_down, air.rear_down) = (d[0], d[1]);
                }
                let (d, p) = s.apply(&mut tune, model_d);
                // FUN_002DFB60 / FUN_002DFCD8: the bound hull's bottom (cars; the port has no bikes).
                let (wd8, wdc) = (tune.wd8, tune.wdc);
                if let Some(b) = tune.bound.as_mut() {
                    super::carcfg::adjust_hull(&mut b.vertices, wd8, wdc, p);
                }
                d
            }
            None => 0.0,
        };
        let base_wheels = (tune.wheel_front.clone(), tune.wheel_back.clone());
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
        let cog = Vec3::from(tune.center_of_mass);
        // The bound's CG offset (bound.vt+0x28 = FUN_0046BCA8 stores car +0x50 at bound +0x2C and sets byte +7): the
        // collider then places the instance at body +0x84 − R·offset (FUN_004DAE98), so the rigid body (its pivot,
        // velocity point and gravity point) is ModelOffset above the model origin, with z = the axle midpoint
        // (FUN_0025EE00 step 1 under DAT_00615BA3).
        // It is Rapier's centre of mass; the tyre and damper moments are taken about it + R·CenterOfMass.
        let cg_offset = Vec3::new(mo.x, mo.y, origin_z);
        for w in &mut wheels {
            w.setup_pivot();
            let p = w.static_load(weight, cog, origin_z).max(1.0);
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
        let surfaces = tune.surfaces.clone();
        let drive_type = tune.drivetrain_type;
        let grip_base = [
            [tune.wheel_front.static_fric, tune.wheel_front.sliding_fric],
            [tune.wheel_back.static_fric, tune.wheel_back.sliding_fric],
            [tune.aero.ang_c_damp[1], tune.aero.ang_vel2_damp[1]],
        ];
        let tracks = crate::tyre_tracks::CarTracks::new(&wheels);
        CarSim { grip_base, tune, tracks, wheels, engine, trans, driven, free, hold: 0.0, mid_z: origin_z, drive_type, burnout_held: false, burnout_brakes: false, speed: 0.0, inputs: Inputs::default(), cog, com_lean_shift: 0.0, base_wheels, base_com, com_drop, damper: Damper::default(), surfaces, wheel_surfaces: Vec::new(), grounds: Vec::new(), rand: Default::default(), airtime: 0.0, takeoff: Vec3::ZERO, landing: None, idle_time: 0.0, aero_scale: 1.0, tuck: false, extra_drag: 0.0, cg_offset, buoyancy: Default::default() }
    }

    /// Rapier mass properties: mass, the centre of mass, and the box inertia of InertiaBox (FUN_00579280 →
    /// FUN_003A7B90: m·(y²+z²)/12, m·(x²+z²)/12, m·(x²+y²)/12, verified in the disassembly).
    pub fn mass_properties(&self) -> MassProperties {
        let m = self.tune.mass;
        let [x, y, z] = self.tune.inertia_box;
        let inertia = Vec3::new(m / 12.0 * (y * y + z * z), m / 12.0 * (x * x + z * z), m / 12.0 * (x * x + y * y));
        MassProperties::new(self.cg_offset, m, inertia)
    }

    /// The arcade moment reference (FUN_0059CF50): body +0x84 + R·CenterOfMass. (The tyres use the instance position
    /// + R·CenterOfMass instead, FUN_00269E48.)
    pub fn cog_world(&self, body: &RigidBody) -> Vec3 {
        *body.rotation() * (self.cg_offset + self.cog) + body.translation()
    }

    /// The rigid body's position (body +0x84) for a Rapier body whose frame is the model origin.
    pub fn body_pos(&self, body: &RigidBody) -> Vec3 {
        body.translation() + *body.rotation() * self.cg_offset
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
    /// steered hub (FUN_00268D60's +0x34) down to TravelExtent + 1.414·radius below it (FUN_00268248 / FUN_00268260).
    pub fn probes(&self, body: &RigidBody) -> Vec<(Vec3, Vec3, f32)> {
        let rot: Quat = *body.rotation();
        let pos: Vec3 = body.translation();
        let up = rot * Vec3::Y;
        self.wheels.iter().map(|w| (rot * w.steered_hub() + pos + up * w.top(), -up, w.top() + w.bottom())).collect()
    }

    /// A two-wheeler's extra probes (vehicle-setup.md §2.8: FUN_002678A8 gives each wheel n = 2, FUN_00268A68 lays
    /// them out in the wheel plane): for i = 0, 1, z = r·(0.75 − i/2) and h = r − √(r² − z²), the segments
    /// (0, top, ±z) → (0, h − bottom, ±z) in the steered wheel frame (DAT_00615BBC = 0 keeps the start at top).
    /// Returns (wheel, origin, direction, length, h); a hit at d stands for the main probe's d + h (the +0x40 remap
    /// t·(1 − h/L) + h/L with L the main probe's length), and replaces the main contact when nearer (FUN_0025FEB8).
    pub fn extra_probes(&self, body: &RigidBody) -> Vec<(usize, Vec3, Vec3, f32, f32)> {
        if self.wheels.len() != 2 {
            return Vec::new();
        }
        let rot: Quat = *body.rotation();
        let pos: Vec3 = body.translation();
        let up = rot * Vec3::Y;
        let n = 2;
        let mut out = Vec::new();
        for (k, w) in self.wheels.iter().enumerate() {
            let r = w.radius;
            let frame = rot * Quat::from_rotation_y(w.steer);
            let hub = rot * w.steered_hub() + pos;
            let (top, bottom) = (w.top(), w.bottom());
            for i in 0..n {
                let z = r * (0.75 - i as f32 / n as f32);
                let h = r - (r * r - z * z).max(0.0).sqrt();
                for s in [1.0, -1.0] {
                    let origin = hub + frame * Vec3::new(0.0, top, s * z);
                    out.push((k, origin, -up, top - h + bottom, h));
                }
            }
        }
        out
    }

    /// The wrapper's vtable +0x10 (FUN_002DF0C8), first in the frame. Ported: the airtime (car +0x154) and the aero
    /// scale. `arcade_blocks`: the arcade controller is absent or busy (V+0x12 lean or V+0x10 nonzero).
    /// `up_y` is owner +0x18 +0x20: the phInst matrix (+0x10, rows of 12 bytes; FUN_004DB030 copies it) row 1 y,
    /// i.e. the body's up vector y. Returns the bound material's (friction, elasticity) for this frame (written to
    /// owner +0x4C → +0x10 by FUN_003A3240 / FUN_003A3248). `pos`: the phInst's position (owner +0x18 → +0x34), for the take-off
    /// point and the jump statistics' distance.
    pub fn wrapper_kinematics(&mut self, arcade_blocks: bool, up_y: f32, pos: Vec3) -> (f32, f32) {
        // Bound material: blended from the tune's toward (1, 0.25) as the car tips over; elasticity is WD4 while
        // airborne for over 0.25 s (vtable +0x38 = the airtime before this frame's update) or the aero scale is > 1.
        let (friction, elasticity) =
            bound_material(self.tune.bound_friction, self.tune.bound_elasticity, self.tune.wd4, self.airtime, self.aero_scale, up_y);
        // 0x2DF1D0..0x2DF25C: the centre of mass's height back towards the tune's.
        self.ease_com_height(self.tune.center_of_mass[1], 2.0);
        // Airtime: counts while no wheel touches (+0x171 from the last tyre step, FUN_0025F918).
        let n = self.wheels.iter().filter(|w| w.on_ground).count();
        if n == 0 {
            self.airtime += DT;
        } else if 0.0 < self.airtime {
            // The landing: past 0.5 s the statistics (for the player, owner +0x5E clear; the caller's test).
            if 0.5 < self.airtime {
                let t = self.takeoff;
                let d = if t == Vec3::ZERO { 0.0 } else { ((t.x - pos.x) * (t.x - pos.x) + (t.z - pos.z) * (t.z - pos.z)).sqrt() };
                self.landing = Some((self.airtime, d));
            }
            if 0.25 < self.airtime {
                self.aero_scale = self.tune.wcc;
            }
            self.airtime = -1.0;
        } else {
            self.airtime = 0.0;
            self.takeoff = pos;
        }
        // car +0x158: the time parked (≤ 10 m/s, steer / throttle / brake / handbrake all 0).
        let i = &self.inputs;
        if self.speed <= 10.0 && i.steer == 0.0 && i.throttle == 0.0 && i.brake == 0.0 && i.handbrake == 0.0 {
            self.idle_time += DT;
        } else {
            self.idle_time = 0.0;
        }
        // vtable +0x38 == −1 (the landing frame): the transmission's time since the last shift is cleared.
        if self.airtime == -1.0 {
            self.trans.timer = 0.0;
        }
        // Aero scale: WD0 while the car has been airborne for over 0.25 s (and the arcade is idle), otherwise it
        // returns to 1 at 2 per second; also while upside down (owner +0x18 +0x20 = up y < 0). The fluid case (car
        // +0xC, FUN_00263588) is taken as inactive (no fluid volumes in free roam).
        if !arcade_blocks && (0.25 < self.airtime || up_y < 0.0) {
            self.aero_scale = self.tune.wd0;
        } else if self.aero_scale < 1.0 {
            self.aero_scale = (self.aero_scale + DT + DT).min(1.0);
        } else if 1.0 < self.aero_scale {
            self.aero_scale = (self.aero_scale - (DT + DT)).max(1.0);
        }
        (friction, elasticity)
    }

    /// Frame part 1, the car's own slots in the dispatcher FUN_002C3338: +0x10 kinematics (speed, FUN_00561070)
    /// and +0x14 the input step (wrapper FUN_002DDBD8 / core 0x25FA68). The wrapper's arcade update runs next.
    pub fn step_inputs(&mut self, body: &RigidBody) {
        let steer_tune = (self.tune.w94, self.tune.w98, self.tune.w9c);
        let rot: Quat = *body.rotation();
        let lin: Vec3 = body.linvel();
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
        // The wrapper's shift / boost step (0x2DE1DC..0x2DE284; the core input step 0x25FA68 is replaced by the
        // wrapper's for the vehCarSim cars): a pending shift request clears the boost (FUN_00262AE0) and blocks
        // upshifts (trans +0x20); neutral, or reverse on a two-wheeler, blocks them too; otherwise a block that ends
        // refills the boost to BoostDuration (FUN_00262AB8(0)). The boost is refilled as well while the throttle is 0
        // or a burnout is held (+0x14E 1 / 2).
        if self.trans.shift_request != 0 {
            self.engine.boost_timer = 0.0;
            self.trans.block_up = true;
        } else if self.trans.gear == 1 || (self.wheels.len() == 2 && self.trans.gear == 0) {
            self.trans.block_up = true;
        } else {
            if self.trans.block_up {
                self.engine.boost_timer = self.engine.tune.boost_duration;
            }
            self.trans.block_up = false;
        }
        if inp.throttle == 0.0 || self.burnout_held {
            self.engine.boost_timer = self.engine.tune.boost_duration;
        }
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
        if self.burnout_brakes {
            for &i in &self.driven.wheels {
                self.wheels[i].brake = 0.0;
            }
            if let Some(f) = &self.free {
                for &i in &f.wheels {
                    let w = &mut self.wheels[i];
                    w.brake = 2.0 * w.preload * w.radius * w.tune.static_fric;
                }
            }
        }
        self.engine.throttle = inp.throttle;
        self.damper = Damper::default();
    }

    /// Frame part 2, the rest of FUN_002C3338 in order: engine (+0x14), transmission (automatic gearbox), aero
    /// (+0x18), wheel placement (FUN_00268D60) and the ground probe (car +0x20), the driven then the free drivetrain
    /// (each runs FUN_00269148 per wheel: contact, surface, suspension, linearisation), then each wheel's tyre
    /// forces (FUN_00269E48). `hits`: per wheel, the probe hit (distance, normal) from [`CarSim::probes`].
    /// Forces accumulate on `body` until [`CarSim::integrate`].
    pub fn step(&mut self, body: &mut RigidBody, hits: &[Option<(f32, Vec3)>]) {
        let rot: Quat = *body.rotation();
        let pos: Vec3 = body.translation();
        let lin: Vec3 = body.linvel();
        let ang: Vec3 = body.angvel();
        // The tyre / damper moment reference (FUN_00269E48): the instance position (owner +0x18 → +0x34, the model
        // origin = body +0x84 − R·ModelOffset) + R·CenterOfMass. The force itself goes to the body (FUN_0057A8A0) and
        // the moment to its torque accumulator (FUN_0057AC30, a plain sum).
        let cog_world = rot * self.cog + pos;
        let up = rot * Vec3::Y;

        // Engine, with its reaction torque (FUN_00262AF0).
        let reaction = self.engine.step(&mut self.trans, &mut self.driven, DT);
        if reaction != 0.0 {
            // FUN_0057B080: roll acceleration about the body z axis, scaled by its inertia.
            let iz = self.mass_properties().principal_inertia().z;
            body.add_torque(rot * Vec3::Z * (reaction * iz), true);
        }
        // Transmission (FUN_00267230): reads the wheels' skid and contact from the previous frame's tyre forces.
        let slips: Vec<f32> = self.wheels.iter().map(|w| w.skid).collect();
        let contacts: Vec<bool> = self.wheels.iter().map(|w| w.on_ground).collect();
        self.trans.auto_shift(&self.engine, &slips, &contacts, DT);
        // Aero (FUN_0026B480).
        self.aero(body, rot, lin, ang);

        // Ground probes and suspension (FUN_0025FEB8 + FUN_00269148 first half).
        let surfaces = &self.surfaces;
        let wheel_surfaces = &self.wheel_surfaces;
        let rand = &mut self.rand;
        let grounds = &self.grounds;
        let mass = self.tune.mass;
        for (i, (w, &hit)) in self.wheels.iter_mut().zip(hits).enumerate() {
            // +0x34 after FUN_00268D60: the hub turned about the steering pivot +0x108.
            let mount_world = rot * w.steered_hub() + pos;
            let top = w.top();
            let len = top + w.bottom();
            let origin = mount_world + up * top;
            w.contact = hit.is_some();
            let ground = grounds.get(i).copied().flatten().filter(|_| hit.is_some());
            w.ground = ground.map(|g| (if 0.0 < g.mass { g.mass / (mass + g.mass) } else { 0.0 }, g.active));
            match hit {
                Some((dist, normal)) => {
                    let t = dist / len;
                    let point = origin - up * dist;
                    let steer_rot = rot * Quat::from_rotation_y(w.steer);
                    let (axle, wheel_z) = (steer_rot * Vec3::X, steer_rot * Vec3::Z);
                    // Point velocity about the body position (FUN_0057B868: v + ω × (p − body +0x84)).
                    let r = point - (pos + rot * self.cg_offset);
                    // Less the ground object's velocity there (0x269444..0x2694CC).
                    let v = lin + ang.cross(r) - ground.map_or(Vec3::ZERO, |g| g.velocity);
                    w.set_contact(normal, axle, v);
                    // Wheel slot +0x18 (FUN_002687B0), called by FUN_00269148 after the contact velocities and before
                    // the suspension: the hit polygon's surface (FUN_004DEFE8), or the default surface.
                    w.update_surface(Some(surfaces.wheel_surface(wheel_surfaces.get(i).copied().flatten())), rand);
                    w.scale_grip();
                    // FUN_00269148 (DAT_00615BA4 = 1): c = min(longitudinal axis · wheel z, lateral axis · wheel x);
                    // w = contact normal · body up.
                    let c = w.long_axis.dot(wheel_z).min(w.lat_axis.dot(axle));
                    let wn = normal.dot(up);
                    let travel = w.travel_for(t, c).min(w.tune.travel_limit).max(-w.tune.travel_extent);
                    w.suspend(travel, wn, true);
                    // Wheel centre +0xE4 (FUN_00269148 tail, DAT_00615BA4 = 1): mount + n·(travel − r − squash),
                    // squash = min(0.2r, 0.05·r·load/preload) when positive, travel clamped to
                    // [−TravelExtent, TravelLimit]. This is where the tyre force is applied.
                    let tr = w.travel.min(w.tune.travel_limit).max(-w.tune.travel_extent);
                    let squash = (w.radius * 0.05 * w.load / w.preload).min(w.radius * 0.2).max(0.0);
                    w.centre = mount_world + normal * (tr - w.radius - squash);
                }
                None => {
                    // Out of contact FUN_00269148 skips the surface update (the wheel keeps its last values).
                    w.suspend(0.0, 1.0, false);
                    w.centre = mount_world - up * w.radius;
                }
            }
        }

        // Drivetrains, then tyres.
        self.driven.solve(&mut self.wheels, Some(&mut self.engine), Some(&self.trans));
        if let Some(free) = &mut self.free {
            free.solve(&mut self.wheels, None, None);
        }
        for w in &mut self.wheels {
            // FUN_00269E48 step 1: the suspension damper, integrated implicitly by the body step.
            let dfac = w.tune.suspension_damp_factor;
            if w.contact && 0.0 < w.stiff && 0.0 < dfac && 0.5 < w.v_normal.abs() {
                let n = w.normal;
                let k = Mat3::from_cols(n * n.x, n * n.y, n * n.z) * (w.stiff * dfac);
                let j = if w.travel < w.tune.suspension_limit { n * (dfac * w.susp_vel * DT * w.k) } else { Vec3::ZERO };
                self.damper.add(j, k, w.centre - cog_world);
            }
            let f = w.tyre_force();
            if f != Vec3::ZERO {
                // FUN_0057A8A0 / FUN_0057AC30: the force, and its moment about position + R·CoM.
                body.add_force(f, true);
                body.add_torque((w.centre - cog_world).cross(f), true);
            }
            w.angle = (w.angle + w.spin * DT) % std::f32::consts::TAU;
        }
        // Axles: FUN_0026C190 (`axle_roll`) is never called in the game (its only reference is the axle vtable slot
        // 0x62550C +0x14, GU-16), so the step applies no anti-roll; with it every car's garage launch, straight line and a
        // hard turn came out the same (2026-12-06).
        if std::env::var_os("MC3_SIMDBG").is_some() {
            let w = &self.wheels;
            eprintln!(
                "rpm {:.0} gear {} req {} shifting {} st {:.2} clutch {} axle {:.2} thr {:.2} T {:.0} hold {:.2} | loads {:?} | flong {:?} | spin {:?} | vlong {:?} | flat {:?} | vlat {:?} | travel {:?} | contact {:?} | surf {:?}",
                self.engine.rpm(), self.trans.gear, self.trans.shift_request, self.engine.shifting, self.engine.shift_timer, self.driven.engaged, self.driven.omega, self.engine.throttle, self.engine.torque, self.hold,
                w.iter().map(|w| w.load as i32).collect::<Vec<_>>(),
                w.iter().map(|w| w.f_long as i32).collect::<Vec<_>>(),
                w.iter().map(|w| (w.spin * 10.0).round() / 10.0).collect::<Vec<_>>(),
                w.iter().map(|w| (w.v_long * 10.0).round() / 10.0).collect::<Vec<_>>(),
                w.iter().map(|w| w.f_lat as i32).collect::<Vec<_>>(),
                w.iter().map(|w| (w.v_lat * 10.0).round() / 10.0).collect::<Vec<_>>(),
                w.iter().map(|w| (w.travel * 100.0).round() / 100.0).collect::<Vec<_>>(),
                w.iter().map(|w| w.contact).collect::<Vec<_>>(),
                self.wheel_surfaces.iter().map(|s| s.map(|i| self.surfaces.list[i].name.as_str())).collect::<Vec<_>>(),
            );
        }
    }

    /// The wrapper's aero coefficients (drag +0x14, downforce +0x18). FUN_0030BF88 divides the tune's `Drag`,
    /// `DragSlipstream` and `Down` by the square of the transmission's `High` in m/s; FUN_0030C028 picks the tucked
    /// drag, takes none after 0.25 s in the air and adds +0x28.
    pub fn aero_coefs(&self) -> (f32, f32) {
        let a = &self.tune.aero;
        let top = self.tune.trans.high * 0.44704;
        let k = 1.0 / (top * top);
        let drag = if 0.25 < self.airtime {
            0.0
        } else if self.tuck {
            a.drag_slipstream.unwrap_or(a.drag) * k
        } else {
            a.drag * k
        };
        (drag + self.extra_drag, a.down * k)
    }

    fn aero(&self, body: &mut RigidBody, rot: Quat, lin: Vec3, ang: Vec3) {
        let (drag, down) = self.aero_coefs();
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
                if self.aero_scale != 1.0 {
                    t *= self.aero_scale;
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
            let scale = if self.aero_scale < 1.0 { scale * self.aero_scale } else { scale };
            body.add_force(up * (-down * v * v * m * scale), true);
        }
        if 10.0 < v {
            body.add_force(lin * (-drag * v * m), true);
        }
    }

    /// The fluid object's step (FUN_0030C6B8): the force and torque join the body's before [`CarSim::integrate`].
    pub fn fluid_step(&mut self, body: &mut RigidBody, in_fluid: bool) {
        let (Some(t), Some(b)) = (&self.tune.fluid, &self.tune.bound) else { return };
        if b.vertices.is_empty() {
            return;
        }
        let (min, max) = b.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(*v)), hi.max(Vec3::from(*v))));
        let (pos, rot): (Vec3, Quat) = (body.translation(), *body.rotation());
        let at = super::buoyancy::Floating {
            mass: self.tune.mass,
            pos,
            rot,
            centre: body.center_of_mass(),
            lin: body.linvel(),
            ang: body.angvel(),
            com: pos + rot * self.cog,
            min,
            max,
        };
        if let Some((force, torque)) = self.buoyancy.step(t, in_fluid, &at, DT) {
            body.add_force(force, true);
            body.add_torque(torque, true);
        }
    }

    /// The gravity force m · 9.8 · BoundGravity (FUN_004DB7C8).
    fn gravity(&self) -> Vec3 {
        Vec3::new(0.0, -GRAVITY * self.tune.bound_gravity * self.tune.mass, 0.0)
    }

    /// FUN_0057BF70(0): the body's force +0x90 as the car's update meets it. The collider's step FUN_004DADB8 integrates,
    /// clears the force and adds the gravity again, so it is in there before the car's own forces; the port keeps it
    /// for [`Self::integrate`].
    pub fn force_so_far(&self, body: &RigidBody) -> Vec3 {
        Vec3::from(body.user_force()) + self.gravity()
    }

    /// The body's velocity step (FUN_00579870 with FUN_00579CA0 folding the damper impulse into the force): it
    /// replaces Rapier's force integration, so the chassis has gravity scale 0 and the gravity force
    /// (m·9.8·BoundGravity) is added here. Rapier then integrates the position and resolves collisions.
    pub fn integrate(&mut self, body: &mut RigidBody) {
        let m = self.tune.mass;
        let inv_m = 1.0 / m;
        let rot: Quat = *body.rotation();
        let rm = Mat3::from_quat(rot);
        let i_body = Mat3::from_diagonal(self.mass_properties().principal_inertia().into());
        let i_world = rm * i_body * rm.transpose();
        let force = self.force_so_far(body) + self.damper.imp_lin;
        let torque = Vec3::from(body.user_torque()) + self.damper.imp_ang;
        let mut v: Vec3 = body.linvel();
        let mut w: Vec3 = body.angvel();
        if self.damper.active {
            // FUN_00579E10: A = (I + (dt/m)·ΣK)⁻¹; S = I_w + dt·E − (dt²/m)·D·A·Dᵀ; S·Δω = D·A·(−dt/m·p) + dt·τ,
            // with p = dt·F (F including the damper impulse, FUN_00579CA0).
            let dt = DT;
            let a = (self.damper.k * (dt * inv_m) + Mat3::IDENTITY).inverse();
            let d = self.damper.d;
            let s = (d * a * d.transpose()) * (-dt * dt * inv_m) + self.damper.e * dt + i_world;
            let p = force * dt;
            let rhs = d * (a.transpose() * (p * (-dt * inv_m))) + torque * dt;
            let dw = s.inverse() * rhs;
            // As in the disassembly (0x57A1E0..): Δv = A⁻¹·(p + Dᵀ·dt·Δω)/m (the coupling enters with +).
            let dv = a.transpose() * ((p + d.transpose() * (dw * dt)) * inv_m);
            v += dv;
            w += dw;
        } else {
            v += force * (DT * inv_m);
            w += i_world.inverse() * (torque * DT);
        }
        // Max linear speed 500 and max angular speed 4π (body constructor 0x5789CC: +0x20 / +0x24).
        if 500.0 < v.length() {
            v = v.normalize() * 500.0;
        }
        if MAX_ANGULAR_SPEED < w.length() {
            w = w.normalize() * MAX_ANGULAR_SPEED;
        }
        body.reset_forces(true);
        body.reset_torques(true);
        body.set_linvel(v, true);
        body.set_angvel(w, true);
    }

    /// FUN_0025EBF8(car, t) → FUN_0025EC18: car +0xB8 = t and the drivetrains rewired: type 0 drives the rear wheels
    /// (the front ones free), 1 the front (the rear free), 2 / 3 all of them. The axles keep their ω.
    pub fn set_drivetrain(&mut self, t: i32) {
        self.drive_type = t;
        let front: Vec<usize> = (0..self.wheels.len()).filter(|&i| self.wheels[i].front).collect();
        let rear: Vec<usize> = (0..self.wheels.len()).filter(|&i| !self.wheels[i].front).collect();
        let (driven, free) = match t {
            0 => (rear, Some(front)),
            1 => (front, Some(rear)),
            _ => ((0..self.wheels.len()).collect(), None),
        };
        self.driven.wheels = driven;
        self.free = free.map(|w| match self.free.take() {
            Some(mut a) => {
                a.wheels = w;
                a
            }
            None => Axle::new(self.tune.freetrain.clone(), w, false),
        });
    }

    /// The centre of mass's height eased towards `target` by `rate` · y per second (y the tune's CenterOfMass y),
    /// FUN_002DDB98 only: the frame's return to the tune's (FUN_002DF0C8, 2), the handbrake's (FUN_002DDBD8, 5) and a
    /// contact's drop to 0.001 (FUN_002DCF20, 5).
    pub fn ease_com_height(&mut self, target: f32, rate: f32) {
        let step = self.tune.center_of_mass[1] * rate * DT;
        let y = self.cog.y;
        self.cog.y = if y < target { (y + step).min(target) } else if target < y { (y - step).max(target) } else { y };
    }

    /// FUN_002DDB98 then each wheel's vt+0x0C (FUN_00267B90: the static load FUN_00267C90 from the new centre of mass and
    /// FUN_00267D60): the burnout's centre-of-mass moves (FUN_002DDBD8).
    pub fn set_com_and_loads(&mut self, com: Vec3) {
        self.cog = com;
        let gravity = GRAVITY * self.tune.bound_gravity;
        let weight = gravity * self.tune.mass;
        let (cog, mid) = (self.cog, self.mid_z);
        for w in &mut self.wheels {
            w.setup_pivot();
            let p = w.static_load(weight, cog, mid).max(1.0);
            w.set_preload(p, gravity);
        }
    }

    /// The wheel tunes' SuspensionDampCoef (front, rear), as the Bouncy powerup writes them (FUN_002F5BD0): the tune
    /// data only; the dampers (+0x1B0) keep theirs until the springs are rebuilt (FUN_00267D60, [`Self::set_com_and_loads`]).
    pub fn set_damp_coefs(&mut self, front: f32, rear: f32) {
        self.tune.wheel_front.suspension_damp_coef = front;
        self.tune.wheel_back.suspension_damp_coef = rear;
        for w in &mut self.wheels {
            w.tune.suspension_damp_coef = if w.front { front } else { rear };
        }
    }

    /// The re-apply after a hydraulics switch (the config bit 0x80, FUN_002C35F8 0x2C41F0..): the blended wheel
    /// tunes and centre of mass again (FUN_002E2290 / FUN_002E01F8), with the hydraulics on FUN_002D9A00 (front and
    /// rear: TravelExtent 0.8 · tune +0x1C, SuspensionExtent +0x1C, SuspensionDampCoef 0.1 · +0x20,
    /// SuspensionDampFactor +0x20; CenterOfMass y × +0x28, z = +0x24), then FUN_002E3C08 (the wheels' offset, radius
    /// and width from the tunes, the centre-of-mass drop) and the setup (car vt+0x64: static loads).
    pub fn hydraulics_reapply(&mut self, on: bool) {
        let (mut f, mut r) = self.base_wheels.clone();
        let mut com = self.base_com;
        if let (true, Some(h)) = (on, self.tune.hydraulics.clone()) {
            for w in [&mut f, &mut r] {
                w.travel_extent = h.extent * 0.8;
                w.suspension_extent = h.extent;
                w.suspension_damp_coef = h.damp * 0.1;
                w.suspension_damp_factor = h.damp;
            }
            com[1] *= h.com_y;
            com[2] = h.com_z;
        }
        com[1] = super::carcfg::drop_com(com[1], self.com_drop);
        for w in &mut self.wheels {
            let t = if w.front { &f } else { &r };
            w.tune = t.clone();
            w.radius = t.radius;
            w.half_width = t.half_width;
            w.set_offset(t.suspension_offset);
        }
        self.tune.wheel_front = f;
        self.tune.wheel_back = r;
        self.tune.center_of_mass = com;
        self.set_com_and_loads(Vec3::from(com) + Vec3::X * self.com_lean_shift);
        // The set-up's fluid slot +0x0C (FUN_00263570, from 0x25EEAC).
        if let Some(t) = &self.tune.fluid {
            self.buoyancy.setup(t);
        }
    }

    /// The carcfg multipliers' re-apply (MenuIGTune sets the config bit 0x80; FUN_002C35F8 then runs FUN_002E2300
    /// again): both wheels' StaticFric / SlidingFric × +0xD4 (front) / +0xD3 (rear) / 100 and Aero AngCDamp[1] /
    /// AngVel2Damp[1] × +0xD5 / 100, from the unscaled tune. `grip` is (+0xD3, +0xD4, +0xD5).
    pub fn set_grip(&mut self, grip: [i8; 3]) {
        let k = |g: i8| g as f32 / 100.0;
        let [f, r, a] = self.grip_base;
        for (t, base, g) in [(&mut self.base_wheels.0, f, grip[1]), (&mut self.base_wheels.1, r, grip[0])] {
            t.static_fric = base[0] * k(g);
            t.sliding_fric = base[1] * k(g);
        }
        self.tune.wheel_front.static_fric = self.base_wheels.0.static_fric;
        self.tune.wheel_front.sliding_fric = self.base_wheels.0.sliding_fric;
        self.tune.wheel_back.static_fric = self.base_wheels.1.static_fric;
        self.tune.wheel_back.sliding_fric = self.base_wheels.1.sliding_fric;
        for w in &mut self.wheels {
            let t = if w.front { &self.base_wheels.0 } else { &self.base_wheels.1 };
            w.tune.static_fric = t.static_fric;
            w.tune.sliding_fric = t.sliding_fric;
        }
        self.tune.aero.ang_c_damp[1] = a[0] * k(grip[2]);
        self.tune.aero.ang_vel2_damp[1] = a[1] * k(grip[2]);
    }

    /// The parts of the car reset FUN_002DC140 the port models: the airtime (+0x154) and take-off point (+0x170) 0, the centre of mass back to the
    /// tune's (FUN_002DDB98(car, tune +0x18), dropping the arcade lean shift) and the aero scale (car +8 → +4) 1.
    pub fn car_reset(&mut self) {
        self.airtime = 0.0;
        // +0x170..+0x178, the take-off point.
        self.takeoff = Vec3::ZERO;
        // +0x158, the time parked.
        self.idle_time = 0.0;
        self.cog = Vec3::from(self.tune.center_of_mass);
        self.com_lean_shift = 0.0;
        self.aero_scale = 1.0;
    }

    pub fn reset(&mut self) {
        // The owner reset clears every track (FUN_004528C8 at 0x2C30F0).
        self.tracks.reset();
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

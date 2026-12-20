//! Wheel: suspension (FUN_00268440), static constants (FUN_00267D60), drivetrain linearisation (FUN_00269148) and
//! bristle tyre forces (FUN_00269E48). See docs/formats/vehicle-physics.md "Wheel".
//!
//! Vectors are in world space unless named `*_body`. The wheel is fed a ground contact by the car each frame.

use super::tune::WheelTune;
use glam::{Mat3, Vec3};

/// DAT_00618E20 / DAT_00618E28.
pub const DT: f32 = 1.0 / 60.0;
pub const HZ: f32 = 60.0;
/// DAT_00615BA8 (radius factor of the travel bottom), DAT_00615BAC (top margin), DAT_00615BB4 (steep-normal
/// threshold), DAT_00615BC4 (bristle relaxation).
pub const BOTTOM_RADIUS_FACTOR: f32 = 1.414;
pub const TOP_MARGIN: f32 = 0.5;
pub const STEEP: f32 = 0.17;
/// DAT_00615BB8: the bump shaping power.
pub const BUMP_POWER: f32 = 0.25;
pub const RELAX: f32 = 0.1;

/// Linearisation handed to the drivetrain solver: stiffness inside the band, saturation spin, stiffness past it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Linear {
    pub k: f32,
    pub omega_sat: f32,
    pub k_after: f32,
}

#[derive(Clone, Debug)]
pub struct Wheel {
    pub tune: WheelTune,
    pub front: bool,
    /// +0xF0 static mount (body space), +0x10C radius, +0x110 lateral threshold, +0x118 suspension offset.
    pub mount: Vec3,
    pub radius: f32,
    pub half_width: f32,
    pub offset: f32,
    /// +0x14C steer angle, +0x140 brake torque, +0x144 / +0x148 brake / handbrake torque at full input.
    pub steer: f32,
    pub brake: f32,
    pub brake_max: f32,
    pub handbrake_max: f32,
    /// +0x114 preload, +0x1A8 k, +0x1AC k2, +0x1B0 c, +0x198/+0x19C lateral and +0x1A0/+0x1A4 longitudinal tyre
    /// stiffness/damping, +0x1B4 1/OptimumSlip².
    pub preload: f32,
    pub k: f32,
    pub k2: f32,
    pub c: f32,
    pub k_lat: f32,
    pub c_lat: f32,
    pub k_long: f32,
    pub c_long: f32,
    pub inv_opt2: f32,
    /// +0x150 travel, +0x154 load, +0x158 suspension velocity, +0x15C effective stiffness, +0x11C bump,
    /// +0x124 grip, +0x120 surface drag factor, +0x128 sink.
    pub travel: f32,
    pub load: f32,
    pub susp_vel: f32,
    pub stiff: f32,
    pub bump: f32,
    pub grip: f32,
    /// +0x16C: the grip scale k (1.0 from the constructor 0x2679E8; written every frame by the car's FUN_002DF958,
    /// vehicle-physics.md "Grip scale"), applied to the surface's grip after each surface update ([`Self::scale_grip`]).
    pub grip_scale: f32,
    pub surface: f32,
    pub sink: f32,
    /// The surface's tyre-sound id (+0x32) and effect byte (+0x50), read by the tyre sounds (FUN_00570B88).
    pub sound_id: i32,
    pub sound_fx: u8,
    /// The surface's `effect:` (+0x138 → +0x30; −1 without a surface), read by the pad vibration (rumble.rs).
    pub surface_effect: i16,
    /// Whether the surface record (+0x138) lays tyre tracks (`tyre_tracks::surface_tracks`; kept out of contact).
    pub surface_tracks: bool,
    /// The surface's `ptxindex` / `ptxthreshold` (+0x44.. of the material), for the wheel particles (FUN_001F6128).
    pub ptx_index: [i16; 2],
    pub ptx_threshold: [f32; 2],
    /// +0x12C bump amplitude, +0x130 wavelength, +0x134 bump phase.
    pub bump_amplitude: f32,
    pub bump_wavelength: f32,
    pub bump_phase: f32,
    /// Contact (+0xA0 / +0x171) and frame: +0xC0 lateral axis, +0xCC normal, +0xD8 longitudinal axis, +0xE4 centre.
    pub contact: bool,
    pub on_ground: bool,
    pub bump_stop: bool,
    pub lat_axis: Vec3,
    pub normal: Vec3,
    pub long_axis: Vec3,
    pub centre: Vec3,
    /// +0xA4 v_lat, +0xA8 v_long (negative rolling forward), +0xAC v_normal, +0xB0 v_slip.
    pub v_lat: f32,
    pub v_long: f32,
    pub v_normal: f32,
    pub v_slip: f32,
    /// Bristles +0x174 / +0x178, forces +0x17C / +0x180, axle reaction +0x184, spin +0x188, slips +0x18C / +0x190,
    /// skid +0x168, spin angle +0x13C.
    pub d_lat: f32,
    pub d_long: f32,
    pub f_lat: f32,
    pub f_long: f32,
    pub reaction: f32,
    /// The level object under the wheel (+0x48 with a level index, +8 not 0xFFFF): its share m₂ / (m₁ + m₂) of the
    /// tyre force and whether it is an active one (FUN_004F2218). None on the city.
    pub ground: Option<(f32, bool)>,
    /// The force FUN_004F1E88 gives that object at the contact point this step: −(tyre force) · share.
    pub push: Vec3,
    pub spin: f32,
    pub s_lat: f32,
    pub s_long: f32,
    pub skid: f32,
    pub angle: f32,
    /// +0x108: the steering pivot's lateral offset, set by the setup FUN_00267B90 ([`Self::setup_pivot`]).
    pub pivot: f32,
}

impl Wheel {
    pub fn new(tune: WheelTune, front: bool, mount: Vec3) -> Wheel {
        Wheel {
            radius: tune.radius,
            half_width: tune.half_width,
            offset: tune.suspension_offset,
            inv_opt2: 1.0 / (tune.optimum_slip_percent * tune.optimum_slip_percent),
            tune,
            front,
            mount,
            steer: 0.0,
            brake: 0.0,
            brake_max: 0.0,
            handbrake_max: 0.0,
            preload: 0.0,
            k: 0.0,
            k2: 0.0,
            c: 0.0,
            k_lat: 0.0,
            c_lat: 0.0,
            k_long: 0.0,
            c_long: 0.0,
            travel: 0.0,
            load: 0.0,
            susp_vel: 0.0,
            stiff: 0.0,
            bump: 0.0,
            grip: 1.0,
            grip_scale: 1.0,
            surface: 0.0,
            sink: 0.0,
            bump_amplitude: 0.0,
            bump_wavelength: 1.0,
            sound_id: -1,
            sound_fx: 0,
            surface_effect: -1,
            surface_tracks: false,
            ptx_index: [-1, -1],
            ptx_threshold: [0.25, 0.5],
            bump_phase: 0.0,
            contact: false,
            on_ground: false,
            bump_stop: false,
            lat_axis: Vec3::X,
            normal: Vec3::Y,
            long_axis: Vec3::Z,
            centre: Vec3::ZERO,
            v_lat: 0.0,
            v_long: 0.0,
            v_normal: 0.0,
            v_slip: 0.0,
            d_lat: 0.0,
            d_long: 0.0,
            f_lat: 0.0,
            f_long: 0.0,
            reaction: 0.0,
            ground: None,
            push: Vec3::ZERO,
            spin: 0.0,
            s_lat: 0.0,
            s_long: 0.0,
            skid: 0.0,
            angle: 0.0,
            pivot: 0.0,
        }
    }

    /// The hub in body space (FUN_00268D60: the static mount +0xF0.. with y lowered by the offset +0x118).
    pub fn hub(&self) -> Vec3 {
        self.mount - Vec3::Y * self.offset
    }

    /// FUN_00267B90 (0x267BA0..0x267C08): +0x108 = sign(x)·0.5·(+0x110) when the lateral threshold +0x110 (the tyre
    /// width with a carcfg) is below |mount x|, else 0 (the constructor 0x2679E0 zeroes it).
    pub fn setup_pivot(&mut self) {
        let x = self.mount.x;
        self.pivot = if self.half_width < x.abs() {
            let s = if 0.0 < x { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 };
            s * 0.5 * self.half_width
        } else {
            0.0
        };
    }

    /// FUN_00268D60's wheel frame in body space, before the body matrix: the steering turn M (SteeringLimit +0x24 = 0:
    /// identity; else FUN_0023F7B8(+0x14C) about y, the constructor's steering axis +0xFC being (0, 1, 0) so the
    /// general FUN_0023F578 branch never runs) and T = the hub ([`Self::hub`]) with the pivot: T.x −= +0x108,
    /// T += +0x108 · M.row0.
    pub fn placement(&self) -> (Mat3, Vec3) {
        if self.tune.steering_limit == 0.0 {
            return (Mat3::IDENTITY, self.hub());
        }
        let m = Mat3::from_rotation_y(self.steer);
        (m, self.hub() + (m.x_axis - Vec3::X) * self.pivot)
    }

    /// The probe origin and the force point's base, +0x34 after FUN_00268D60, in body space (the hub turned about
    /// the steering pivot).
    pub fn steered_hub(&self) -> Vec3 {
        self.placement().1
    }

    /// FUN_00269E48 step 8 (0x26A8F8..0x26A980): camber +0x164 = sign(mount x)·travel·CamberLimit when CamberLimit is
    /// above −1 and not 0; otherwise it is never written and keeps the reset's 0 (0x267ABC).
    pub fn camber(&self) -> f32 {
        let cl = self.tune.camber_limit;
        if -1.0 < cl && cl != 0.0 {
            let x = self.mount.x;
            let s = if 0.0 < x { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 };
            s * self.travel * cl
        } else {
            0.0
        }
    }

    /// FUN_00268418: the travel clamped to [−TravelExtent, TravelLimit], less the suspension offset +0x118.
    pub fn height(&self) -> f32 {
        self.travel.min(self.tune.travel_limit).max(-self.tune.travel_extent) - self.offset
    }

    /// The wheel's visual frame +0x10..+0x3C in body space at the end of the frame: [`Self::placement`], then
    /// FUN_00269E48's tail (0x26AA6C..): the position moves −0.1 · clamp(+0x174, ±TireDispLimitLat) (FUN_0026ACC0)
    /// along row 0 and (travel − the squash min(0.2r, 0.05·r·load/preload) when positive) along row 1. The axle
    /// FUN_0026C190, which would turn it by the camber, is never called (GU-16).
    pub fn frame(&self) -> (Mat3, Vec3) {
        let (m, mut t) = self.placement();
        let lat = self.d_lat.min(self.tune.tire_disp_limit_lat).max(-self.tune.tire_disp_limit_lat) * -0.1;
        t += m.x_axis * lat;
        let squash = (self.radius * 0.05 * self.load / self.preload).min(self.radius * 0.2);
        let squash = if 0.0 < squash { squash } else { 0.0 };
        t += m.y_axis * (self.travel - squash);
        (m, t)
    }

    /// FUN_002683D0: a new suspension offset (+0x118), the travel (+0x150) moved by the change.
    pub fn set_offset(&mut self, offset: f32) {
        self.travel += offset - self.offset;
        self.offset = offset;
    }

    /// FUN_00267C90: static load from the car weight W and the body-space centre of mass.
    /// FUN_00267C90(W, wheel, CoM): z is the mount z minus car +0x58 (the axle midpoint, DAT_00615BA3).
    pub fn static_load(&self, weight: f32, com: Vec3, mid_z: f32) -> f32 {
        let z = self.mount.z - mid_z;
        let x = self.mount.x;
        let mut p = weight * (z + com.z).abs() / (z.abs() + z.abs());
        if self.half_width < x.abs() {
            p *= (x + com.x).abs() / (x.abs() + x.abs());
        }
        p
    }

    /// FUN_00267D60(p): spring, damper, tyre and brake constants. `wheel_mass_g` = 9.8·BoundGravity.
    pub fn set_preload(&mut self, p: f32, gravity: f32) {
        let t = &self.tune;
        self.preload = p;
        let (l, e, f, d) = (t.suspension_limit, t.suspension_extent, t.suspension_factor, t.suspension_damp_coef);
        let inv = 1.0 / (e * (l + e));
        self.k = (f * e + l) * p * inv;
        if 1e-6 < self.k.abs() {
            self.k2 = ((f - 1.0) * p * inv) / self.k;
            self.c = (d + d) * (self.k * p).max(0.0).sqrt();
        } else {
            self.c = 0.0;
            self.k2 = (f - 1.0) / (f * e + l);
        }
        let m = p / gravity;
        self.k_long = (p + p) / t.tire_disp_limit_long;
        self.c_long = (t.tire_damp_coef_long + t.tire_damp_coef_long) * (m * self.k_long).max(0.0).sqrt();
        self.k_lat = (p + p) / t.tire_disp_limit_lat;
        self.c_lat = (t.tire_damp_coef_lat + t.tire_damp_coef_lat) * (m * self.k_lat).max(0.0).sqrt();
        self.brake_max = t.brake_coef * p * self.radius * t.static_fric;
        self.handbrake_max = t.handbrake_coef * p * self.radius * t.static_fric;
    }

    /// FUN_00268248 / FUN_00268260: travel top and bottom used for the probe and travel.
    pub fn top(&self) -> f32 {
        self.tune.suspension_limit + TOP_MARGIN
    }
    pub fn bottom(&self) -> f32 {
        self.tune.travel_extent + BOTTOM_RADIUS_FACTOR * self.radius
    }

    /// FUN_00268338(t, c): travel for a probe hit at fraction `t` (0 = top, 1 = bottom) with normal factor `c`:
    /// min(r/c, 1.414r) + top − ((top + bottom)·t + sink).
    pub fn travel_for(&self, t: f32, c: f32) -> f32 {
        let reach = (self.radius / c).min(BOTTOM_RADIUS_FACTOR * self.radius);
        (reach + self.top()) - ((self.top() + self.bottom()) * t + self.sink)
    }

    /// FUN_00268440(travel, w, wheel, in_contact).
    pub fn suspend(&mut self, travel: f32, w: f32, in_contact: bool) {
        let prev = self.travel;
        self.bump_stop = false;
        let t = &self.tune;
        let mut free = true;
        if !in_contact {
            self.travel = -t.travel_extent;
        } else {
            self.travel = travel;
            if travel < -t.travel_extent {
                self.travel = -t.travel_extent;
            } else {
                free = false;
            }
        }
        let x = self.travel + self.bump * w;
        self.susp_vel = (self.travel - prev) * HZ;
        self.load = self.preload + self.k * x * (self.k2 * x + 1.0) + self.c * self.susp_vel;
        if self.load < 0.0 {
            self.load = 0.0;
            let kdt = self.k * DT;
            self.stiff = 0.0;
            self.travel = (self.c * prev - t.travel_extent * kdt) / (kdt + self.c);
            self.susp_vel = (self.travel - prev) * HZ;
            return;
        }
        let mut clamped = false;
        let pre_clamp = self.travel;
        if t.suspension_limit < self.travel {
            // DAT_00615BA2 / BA1 are 0 in the shipped data: no extra stop impulse or body push.
            free = true;
            clamped = true;
            self.bump_stop = true;
        } else if self.travel < -t.travel_extent {
            self.travel = -t.travel_extent;
            clamped = true;
            free = true;
        }
        if clamped {
            if t.suspension_limit < self.travel {
                self.travel = t.suspension_limit;
            }
            self.susp_vel = (self.travel - prev) * HZ;
            // As coded: the spring term multiplies the pre-clamp travel by the clamped one.
            self.load = self.preload + self.k * pre_clamp * (self.k2 * self.travel + 1.0) + self.c * self.susp_vel;
        }
        self.stiff = if free { 0.0 } else { self.c + (self.k * DT) / w };
        // DAT_00615BA0: 1 in the data (cleared at runtime by the wrapper); with it set, cap the load.
        // The wrapper clears it, so the cap is not applied here.
    }

    /// Contact frame and velocities (first half of FUN_00269148). `axle` is the wheel's steered x axis (world),
    /// `velocity` the body velocity at the contact point minus the ground's.
    /// FUN_002687B0: copy the contact surface (+0x138) into the wheel and advance its bump. `None` = no surface.
    /// `rand` is the game's shared LCG (DAT_006D5550).
    pub fn update_surface(&mut self, surface: Option<&super::surface::Surface>, rand: &mut crate::engine_sound::Lcg) {
        self.surface_effect = surface.map_or(-1, |s| s.effect);
        self.surface_tracks = surface.is_some_and(|s| crate::tyre_tracks::surface_tracks(s.depth, s.ptx_index[0], &s.name));
        let Some(sf) = surface else {
            self.bump = 0.0;
            self.bump_wavelength = 1.0;
            self.surface = 0.0;
            self.grip = 1.0;
            self.sink = 0.0;
            self.bump_amplitude = 0.0;
            return;
        };
        let mut v = (self.v_lat * self.v_lat + self.v_long * self.v_long).sqrt();
        if 1.0 < v && BUMP_POWER != 1.0 {
            v = v.powf(1.0 / BUMP_POWER);
        }
        if 0.0 < sf.height {
            let mut phase = self.bump_phase + v * DT * (rand.next01() + 0.618);
            // phase − (int)(phase / width)·width: the PS2 FPU rounds toward zero, so the remainder never goes below 0;
            // the exact remainder keeps that (round-to-nearest can round the quotient up and leave −ulp, whose 0.25th
            // power is NaN).
            phase = if sf.width == 0.0 { 0.0 } else { phase % sf.width };
            self.bump_phase = phase;
            let u = (phase / sf.width).powf(BUMP_POWER);
            self.bump = ((u * 21.99115).sin() + (u * std::f32::consts::TAU).sin()) * 0.5 * sf.height;
        } else {
            self.bump_phase = 0.0;
            self.bump = 0.0;
        }
        if v < 5.0 {
            self.bump *= v * 0.2;
        }
        self.surface = sf.drag;
        self.sound_id = sf.sound;
        self.sound_fx = sf.sndfx as u8;
        self.ptx_index = sf.ptx_index;
        self.ptx_threshold = sf.ptx_threshold;
        self.grip = sf.friction;
        self.sink = sf.depth;
        self.bump_amplitude = sf.height;
        self.bump_wavelength = sf.width;
        // With no lateral surface drag on the tyre, a draggy surface keeps full grip.
        if self.tune.surface_drag_coef_lat == 0.0 && 0.0 < sf.drag {
            self.grip = 1.0;
        }
    }

    pub fn set_contact(&mut self, normal: Vec3, axle: Vec3, velocity: Vec3) {
        self.normal = normal;
        self.long_axis = axle.cross(normal).normalize_or_zero();
        self.lat_axis = normal.cross(self.long_axis);
        self.v_lat = self.lat_axis.dot(velocity);
        self.v_long = -self.long_axis.dot(velocity);
        self.v_normal = self.normal.dot(velocity);
        self.v_slip = self.v_long + self.radius * self.spin;
    }

    /// FUN_00269148 after the surface update (0x2695CC..0x269618): a positive grip g becomes g + (1 − k)(1 − g) when
    /// the scale k (+0x16C) is below 1, else g / k.
    pub fn scale_grip(&mut self) {
        let (g, k) = (self.grip, self.grip_scale);
        if 0.0 < g {
            self.grip = if k < 1.0 { (1.0 - k) * (1.0 - g) + g } else { g * (1.0 / k) };
        }
    }

    /// Grip at this frame (FUN_00269148): zero on steep ground, scaled by StaticFric.
    pub fn grip_now(&self) -> f32 {
        let g = if self.normal.y.abs() < STEEP { 0.0 } else { self.grip };
        g * 1.0 * self.tune.static_fric
    }

    /// Linearisation for the drivetrain (end of FUN_00269148). `torque_sign` = the axle's net torque.
    pub fn linearise(&self, torque_sign: f32) -> Linear {
        if !self.contact || self.load == 0.0 {
            let sign = if 0.0 < torque_sign { -1.0 } else if torque_sign < 0.0 { 1.0 } else { -0.0 };
            return Linear { k: 0.0, omega_sat: sign * 1e10, k_after: 0.0 };
        }
        let r = self.radius;
        let g = self.grip_now();
        let mut kk = r * r * (self.k_long + self.c_long * HZ);
        let mut stiff = true;
        if 1e-7 <= self.v_long.abs() {
            let limited = (((r * r) / self.v_long.abs()) * g) / self.tune.optimum_slip_percent * self.load;
            if limited < kk {
                stiff = false;
                kk = limited;
            }
        }
        let sat: f32;
        let mut after = kk;
        let spin = self.spin;
        if stiff {
            let f = (self.load * g * HZ) / (self.k_long * r);
            if torque_sign < 0.0 {
                if spin < -f {
                    sat = -f;
                } else if spin < f {
                    sat = f;
                    after = 0.0;
                } else {
                    sat = 1e8;
                }
            } else if spin <= f {
                if -f < spin {
                    sat = -f;
                    after = 0.0;
                } else {
                    sat = -1e9;
                }
            } else {
                sat = f;
            }
        } else {
            let o = self.tune.optimum_slip_percent;
            let f = -self.v_long / r;
            let s = self.s_long.clamp(-o, o);
            let lo = (1.0 - o) * f;
            let hi = (o + 1.0) * f;
            let mid = (1.0 - s) * f;
            let (a, b) = if hi < lo { (f.min(mid), f.max(mid)) } else { (f.max(mid), f.min(mid)) };
            let w = self.spin;
            if torque_sign < 0.0 {
                if 0.0 < self.v_long {
                    if w < a {
                        sat = a;
                    } else if w < lo {
                        sat = lo;
                        after = 0.0;
                    } else {
                        sat = 1e11;
                    }
                } else if b <= w {
                    if w < hi {
                        sat = hi;
                        after = 0.0;
                    } else {
                        sat = 1e11;
                    }
                } else {
                    sat = b;
                }
            } else if 0.0 < self.v_long {
                if b < w {
                    sat = b;
                } else if hi < w {
                    sat = hi;
                    after = 0.0;
                } else {
                    sat = -1e11;
                }
            } else if a < w {
                sat = a;
            } else if w <= lo {
                sat = -1e11;
            } else {
                sat = lo;
                after = 0.0;
            }
        }
        let k = if after == 0.0 { kk } else { 0.0 };
        Linear { k, omega_sat: sat, k_after: after }
    }

    /// FUN_00267EF0: grip at slip `s`, and the skid value.
    fn friction(&self, s: f32) -> (f32, f32) {
        let o = self.tune.optimum_slip_percent;
        let mut s = s.abs();
        if self.tune.sliding_fric == 0.0 && o < s {
            s = o;
        }
        let sliding = self.grip * self.tune.sliding_fric;
        let mut mu = self.grip * self.tune.static_fric * self.inv_opt2 * s * ((o + o) - s);
        let skid;
        if s <= o {
            skid = (s * 0.5) / o;
        } else {
            skid = ((s - o) * 0.5) / (1.0 - o) + 0.5;
            if mu <= sliding {
                mu = sliding;
            }
        }
        (mu, skid)
    }

    /// FUN_00269DD0: one bristle step. Returns (rate, sticking).
    fn bristle(limit: f32, step: f32, relax: f32, d: &mut f32) -> (f32, bool) {
        if 0.0 <= step {
            if limit < *d + step {
                *d = (*d - relax).max(limit);
                return (0.0, false);
            }
        } else if *d + step < limit {
            *d = (*d + relax).min(limit);
            return (0.0, false);
        }
        *d += step;
        (step, true)
    }

    /// FUN_00269E48: tyre forces. Returns the world force to apply at `self.centre` (includes the normal load).
    pub fn tyre_force(&mut self) -> Vec3 {
        self.push = Vec3::ZERO;
        if !self.contact {
            self.on_ground = false;
            self.skid = 0.0;
            self.d_lat = 0.0;
            self.d_long = 0.0;
            self.f_lat = 0.0;
            self.f_long = 0.0;
            self.reaction = 0.0;
            return Vec3::ZERO;
        }
        self.on_ground = true;
        let spin_speed = self.radius * self.spin;
        // |v_long| and |v_lat| for the drag terms.
        let a_lat = self.v_long.abs();
        let a_long = self.v_lat.abs();
        self.v_slip = self.v_long + spin_speed;
        self.s_lat = slip(self.v_lat, self.v_long);
        self.s_long = slip(self.v_slip, self.v_long);
        let o = self.tune.optimum_slip_percent;
        let sign = |v: f32| if 0.0 < v { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 };
        let lim_long = (self.load * sign(self.v_slip)) / self.k_long;
        let lim_lat = (self.load * sign(self.v_lat)) / self.k_lat;
        let full = self.grip * self.tune.static_fric;
        let step_lat = self.v_lat * DT;
        let step_long = self.v_slip * DT;

        // A direction past the optimum slip whose bristle step still fits keeps full grip (no skid).
        let fits = |limit: f32, d: f32, step: f32| if 0.0 < step { d < limit && step <= limit - d } else { limit < d && limit - d <= step };
        let (mut mu_long, mut skid_long, mut ff_long) = (full, 0.0, full * lim_long);
        if !(o < self.s_long.abs() && fits(full * lim_long, self.d_long, step_long)) {
            let (m, s) = self.friction(self.s_long);
            mu_long = m;
            skid_long = s;
            ff_long = m * lim_long;
        }
        let (mut mu_lat, mut skid_lat, mut ff_lat) = (full, 0.0, full * lim_lat);
        if !(o < self.s_lat.abs() && fits(full * lim_lat, self.d_lat, step_lat)) {
            let (m, s) = self.friction(self.s_lat);
            mu_lat = m;
            skid_lat = s;
            ff_lat = m * lim_lat;
        }
        // Once the larger slip reaches the optimum, both directions take the grip of the larger-slip direction.
        let mut mu = full;
        let larger = self.s_lat.abs().max(self.s_long.abs());
        if o <= larger {
            mu = if self.s_lat.abs() <= self.s_long.abs() { mu_long } else { mu_lat };
            if mu < mu_lat {
                ff_lat = mu * lim_lat;
            }
            if mu < mu_long {
                ff_long = mu * lim_long;
            }
        }        let relax = RELAX * spin_speed.abs() * DT;
        let (rate_long, stick_long) = Self::bristle(ff_long, step_long, relax, &mut self.d_long);
        let (rate_lat, stick_lat) = Self::bristle(ff_lat, step_lat, relax, &mut self.d_lat);
        self.f_lat = -self.k_lat * self.d_lat - self.c_lat * rate_lat * HZ;
        self.f_long = -self.k_long * self.d_long - self.c_long * rate_long * HZ;
        let fmax = self.load * mu;
        let f2 = self.f_long * self.f_long + self.f_lat * self.f_lat;
        if fmax * fmax < f2 {
            if (stick_long || self.s_long.abs() <= o) && (stick_lat || self.s_lat.abs() <= o) {
                let k = (fmax * fmax / f2).max(0.0).sqrt();
                self.f_lat *= k;
                self.f_long *= k;
            } else {
                let v2 = self.v_lat * self.v_lat + self.v_slip * self.v_slip;
                let k = (fmax * fmax / v2).max(0.0).sqrt();
                self.f_long = self.v_slip * -k;
                self.f_lat = self.v_lat * -k;
            }
        }
        self.skid = match (stick_long, stick_lat) {
            (false, false) => skid_lat.max(skid_long),
            (false, true) => skid_long,
            (true, false) => skid_lat,
            (true, true) => 0.0,
        };
        self.reaction = self.f_long * self.radius;
        // Surface drag (q = +0x120, 0 with no surface). DAT_00615BA0 is cleared at runtime, so the load is capped.
        let load = self.load.min(self.tune.suspension_clamp * self.preload);
        let q = self.surface;
        let drag_long = -q * self.tune.surface_drag_coef_long * a_lat * self.v_long * load;
        let lat = self.f_lat + -q * self.tune.surface_drag_coef_lat * a_long * self.v_lat * load;
        let long = -self.f_long - (drag_long + self.sink * drag_long);
        let mut tyre = self.lat_axis * lat + self.long_axis * long;
        // 0x26A6E4..0x26A770: a level object takes the force back at the contact point, scaled by its share of the two
        // masses (FUN_004F2218); when that object is active the wheel keeps the scaled force too. The load is added after.
        if let Some((share, active)) = self.ground {
            self.push = -tyre * share;
            if active {
                tyre *= share;
            }
        }
        tyre + self.normal * self.load
    }
}

/// FUN_00267FC0: a/|b| clamped to ±1; 0 when a = 0.
fn slip(a: f32, b: f32) -> f32 {
    if a == 0.0 {
        0.0
    } else if a.abs() < b.abs() {
        a / b.abs()
    } else if 0.0 < a {
        1.0
    } else {
        -1.0
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tune::WheelTune;
    use super::*;

    pub fn tune() -> WheelTune {
        WheelTune {
            radius: 0.3,
            half_width: 0.1,
            tire_disp_limit_lat: 0.15,
            tire_disp_limit_long: 0.075,
            tire_damp_coef_lat: 0.25,
            tire_damp_coef_long: 0.4,
            surface_drag_coef_lat: 0.05,
            surface_drag_coef_long: 0.0,
            steering_limit: 0.5,
            camber_limit: 0.0,
            wobble_limit: 0.0,
            axle_limit: 0.0,
            brake_coef: 0.3,
            handbrake_coef: 0.0,
            steering_offset: 0.15,
            travel_limit: 0.5,
            travel_extent: 0.18,
            suspension_offset: 0.0,
            suspension_limit: 0.24,
            suspension_extent: 0.23,
            suspension_clamp: 3.0,
            suspension_factor: 1.223,
            suspension_damp_coef: 0.11,
            suspension_damp_factor: 1.0,
            optimum_slip_percent: 0.48,
            static_fric: 2.21,
            sliding_fric: 1.94,
        }
    }

    /// FUN_004F2218 at 0x26A6E4: the object under the wheel takes −F · m₂ / (m₁ + m₂) of the tyre force (not of the
    /// load), and an active one leaves the wheel that share of it.
    #[test]
    fn the_ground_object_takes_the_tyre_force_back() {
        let force = |ground| {
            let mut w = Wheel::new(tune(), true, Vec3::new(-0.77, 0.32, -1.3));
            w.set_preload(4000.0, 1.0);
            w.contact = true;
            w.load = 4000.0;
            w.grip = 1.0;
            w.ground = ground;
            w.set_contact(Vec3::Y, Vec3::X, Vec3::new(2.0, 0.0, -10.0));
            let f = w.tyre_force();
            (f - w.normal * w.load, w.push)
        };
        let (full, none) = force(None);
        assert!(100.0 < full.length() && none == Vec3::ZERO, "{full}");
        let (kept, push) = force(Some((0.25, true)));
        assert!((kept - full * 0.25).length() < 0.1 && (push + full * 0.25).length() < 0.1);
        let (kept, push) = force(Some((0.25, false)));
        assert!((kept - full).length() < 0.1 && (push + full * 0.25).length() < 0.1);
    }

    #[test]
    fn pivot_and_steered_frame_follow_fun_00268d60() {
        let mut w = Wheel::new(tune(), true, Vec3::new(-0.77, 0.32, -1.3));
        w.setup_pivot();
        assert!((w.pivot - (-0.05)).abs() < 1e-6);
        let mut inner = Wheel::new(tune(), true, Vec3::new(0.05, 0.32, -1.3));
        inner.setup_pivot();
        assert_eq!(inner.pivot, 0.0);
        // Unsteered, the pivot cancels; steered, the hub swings about a point 0.05 m inboard.
        assert!(w.steered_hub().abs_diff_eq(w.hub(), 1e-6));
        w.steer = 0.5;
        let (m, t) = w.placement();
        assert!(m.x_axis.abs_diff_eq(Vec3::new(0.5f32.cos(), 0.0, -0.5f32.sin()), 1e-6));
        assert!(t.abs_diff_eq(w.hub() + (m.x_axis - Vec3::X) * -0.05, 1e-6));
        // SteeringLimit 0 keeps the identity whatever +0x14C holds.
        let mut rear = Wheel::new(WheelTune { steering_limit: 0.0, ..tune() }, false, Vec3::new(-0.77, 0.32, 1.3));
        rear.setup_pivot();
        rear.steer = 0.3;
        assert_eq!(rear.placement(), (Mat3::IDENTITY, rear.hub()));
    }

    #[test]
    fn camber_and_visual_offsets_follow_fun_00269e48() {
        let mut w = Wheel::new(WheelTune { camber_limit: 0.2, ..tune() }, true, Vec3::new(0.77, 0.32, -1.3));
        w.travel = 0.1;
        assert!((w.camber() - 0.02).abs() < 1e-7);
        w.mount.x = -0.77;
        assert!((w.camber() + 0.02).abs() < 1e-7);
        w.tune.camber_limit = -1.0;
        assert_eq!(w.camber(), 0.0);
        // The frame: −0.1·clamp(d_lat) along row 0 and travel − squash along row 1.
        w.set_preload(3000.0, 9.8);
        w.load = 3000.0;
        w.d_lat = 0.4;
        let (_, t) = w.frame();
        let squash = 0.3 * 0.05;
        assert!(t.abs_diff_eq(w.steered_hub() + Vec3::X * (-0.1 * 0.15) + Vec3::Y * (0.1 - squash), 1e-6));
    }

    #[test]
    fn spring_constants_follow_fun_00267d60() {
        let mut w = Wheel::new(tune(), true, Vec3::new(0.8, 0.0, -1.3));
        let p = 3500.0;
        w.set_preload(p, 9.8 * 2.0);
        let (l, e, f) = (0.24f32, 0.23f32, 1.223f32);
        assert!((w.k - (f * e + l) * p / (e * (l + e))).abs() < 1e-2);
        assert!((w.c - 2.0 * 0.11 * (w.k * p).sqrt()).abs() < 1e-2);
        assert!((w.k_long - 2.0 * p / 0.075).abs() < 1e-1);
        assert!((w.brake_max - 0.3 * p * 0.3 * 2.21).abs() < 1e-2);
    }

    #[test]
    fn rest_travel_gives_preload() {
        let mut w = Wheel::new(tune(), true, Vec3::ZERO);
        w.set_preload(3500.0, 19.6);
        w.suspend(0.0, 1.0, true);
        w.suspend(0.0, 1.0, true);
        assert!((w.load - 3500.0).abs() < 1e-3);
        assert!(!w.bump_stop);
    }

    #[test]
    fn rolling_without_slip_makes_no_tyre_force() {
        let mut w = Wheel::new(tune(), true, Vec3::ZERO);
        w.set_preload(3500.0, 19.6);
        w.suspend(0.0, 1.0, true);
        w.contact = true;
        // Rolling at 10 m/s along the longitudinal axis with matching spin: v_long = -10, spin = 10 / r.
        w.set_contact(Vec3::Y, Vec3::X, Vec3::X.cross(Vec3::Y) * 10.0);
        w.spin = -w.v_long / w.radius;
        let f = w.tyre_force();
        assert!(w.f_lat.abs() < 1e-3 && w.f_long.abs() < 1e-3, "{} {}", w.f_lat, w.f_long);
        assert!((f - Vec3::Y * w.load).length() < 1e-2);
    }

    #[test]
    fn grip_peaks_at_optimum_slip() {
        let w = Wheel::new(tune(), true, Vec3::ZERO);
        let (peak, skid) = w.friction(0.48);
        assert!((peak - 2.21).abs() < 1e-4);
        assert!((skid - 0.5).abs() < 1e-6);
        assert!(w.friction(0.9).0 < peak);
        assert!(w.friction(1.0).0 >= 1.94 - 1e-4);
    }

    #[test]
    fn grip_scale_divides_or_raises() {
        let mut w = Wheel::new(tune(), true, Vec3::ZERO);
        w.grip = 0.8;
        w.grip_scale = 10.0;
        w.scale_grip();
        assert!((w.grip - 0.08).abs() < 1e-6);
        w.grip = 0.8;
        w.grip_scale = 0.5;
        w.scale_grip();
        assert!((w.grip - 0.9).abs() < 1e-6);
        w.grip = 0.0;
        w.scale_grip();
        assert_eq!(w.grip, 0.0);
    }
}

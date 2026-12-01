//! Cameras: free fly camera and the game's chase camera (`tune/camera/<car>_chase<n>.camtrackcs`).

use glam::{Mat4, Vec3, Vec4};
use mc3_assets::tune::Tune;

/// Right-handed view matrix looking along `dir`.
pub fn look_to_rh(eye: Vec3, dir: Vec3, up: Vec3) -> Mat4 {
    let f = dir.normalize();
    let s = f.cross(up).normalize();
    let u = s.cross(f);
    Mat4::from_cols(
        Vec4::new(s.x, u.x, -f.x, 0.0),
        Vec4::new(s.y, u.y, -f.y, 0.0),
        Vec4::new(s.z, u.z, -f.z, 0.0),
        Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

/// Right-handed perspective projection with a 0..1 depth range (wgpu/D3D/Vulkan convention).
/// Camera near plane: the root camera constructor FUN_0031EC58 sets +0x8C = 0.5 (with FOV 65 and far 600); the
/// projection FUN_0031EE38 → FUN_005311F0 passes it as the near distance. The far plane stays large here (GU-07).
pub const NEAR: f32 = 0.5;

pub fn perspective_rh(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let h = 1.0 / (fov_y * 0.5).tan();
    let r = far / (near - far);
    Mat4::from_cols(
        Vec4::new(h / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, h, 0.0, 0.0),
        Vec4::new(0.0, 0.0, r, -1.0),
        Vec4::new(0.0, 0.0, r * near, 0.0),
    )
}

#[derive(Clone, Copy, Debug)]
pub struct FlyCamera {
    pub position: Vec3,
    pub yaw: f32,   // radians, 0 = looking down -Z
    pub pitch: f32, // radians, positive = up
}

impl FlyCamera {
    pub fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), -self.yaw.cos() * self.pitch.cos())
    }

    /// (projection, view, eye position)
    pub fn matrices(&self, aspect: f32) -> (Mat4, Mat4, Vec3) {
        (perspective_rh(60f32.to_radians(), aspect, 0.5, 20000.0), look_to_rh(self.position, self.forward(), Vec3::Y), self.position)
    }
}

/// Chase camera tune (`camTrackCS`, docs/formats/camera.md): the fields the traced free-driving path uses.
#[derive(Clone, Debug)]
pub struct ChaseTune {
    pub blend_time: f32,   // BlendTime +0x80 (base default 1.2): a switch to this camera blends over it (K-01)
    pub blend_goal: f32,   // BlendGoal +0x84 (1.0)
    pub approach_on: bool, // ApproachOn +0xAC
    pub app_app_on: bool,  // AppAppOn +0xB0
    pub app_rot: f32,      // AppRot +0xB4
    pub app_x_rot: f32,    // AppXRot +0xB8 (pitch rate; 0 = AppRot)
    pub app_app: f32,      // AppApp +0xC4 (rate smoothing)
    pub app_rot_min: f32,  // AppRotMin +0xC8
    pub app_pos_min: f32,  // AppPosMin +0xCC
    pub track_to: Vec3,    // TrackTo +0xA0
    pub look_at: f32,      // LookAt +0xE0
    pub offset: Vec3,      // Offset +0x164
    pub collide_type: i32, // CollideType +0x170 (1: pull the rendered camera in front of geometry)
    pub collide_min_dist: f32, // CollideMinDist +0x17C
    pub collide_fudge: f32, // CollideFudge +0x174 (camTrack constructor FUN_005917F8: 0.1)
    pub min_app_xz: f32,   // MinAppXZPos +0x18C
    pub max_app_xz: f32,   // MaxAppXZPos +0x190
    pub min_app_y: f32,    // MinAppYPos +0x194
    pub max_app_y: f32,    // MaxAppYPos +0x198
    pub min_speed: f32,    // MinSpeed +0x19C
    pub max_speed: f32,    // MaxSpeed +0x1A0
    pub app_inc: f32,      // AppInc +0x1A4
    pub app_dec: f32,      // AppDec +0x1A8
    pub vert_offset: f32,  // VertOffset +0x1B0
    pub hill_min: f32,     // HillMin +0x1C4
    pub hill_max: f32,     // HillMax +0x1C8
    pub hill_lerp: f32,    // HillLerp +0x1CC
    pub speed_min: f32,    // SSSpeedMin +0x270
    pub speed_max: f32,    // SSSpeedMax +0x274
    pub fov_min: f32,      // SSFovMin +0x278
    pub fov_max: f32,      // SSFovMax +0x27C
    pub dist_scale: f32,   // SSDistScale +0x280
    pub dist_min: f32,     // SSDistMin +0x284 (near distance)
    pub dist_max: f32,     // SSDistMax +0x288 (far distance)
    pub filter: f32,       // SSFilter +0x28C
}

impl ChaseTune {
    pub fn from_tune(t: &Tune) -> Self {
        ChaseTune {
            blend_time: t.f32("BlendTime", 1.2),
            blend_goal: t.f32("BlendGoal", 1.0),
            approach_on: t.f32("ApproachOn", 1.0) != 0.0,
            app_app_on: t.f32("AppAppOn", 1.0) != 0.0,
            app_rot: t.f32("AppRot", 60.0),
            app_x_rot: t.f32("AppXRot", 8.0),
            app_app: t.f32("AppApp", 0.7),
            app_rot_min: t.f32("AppRotMin", 0.01),
            app_pos_min: t.f32("AppPosMin", 0.25),
            track_to: t.vec3("TrackTo", Vec3::new(0.0, 1.51, 0.0)),
            look_at: t.f32("LookAt", 1.0),
            offset: t.vec3("Offset", Vec3::new(0.0, 0.0, 4.7)),
            collide_type: t.f32("CollideType", 1.0) as i32,
            collide_fudge: t.f32("CollideFudge", 0.1),
            collide_min_dist: t.f32("CollideMinDist", 0.0),
            min_app_xz: t.f32("MinAppXZPos", 2.4),
            max_app_xz: t.f32("MaxAppXZPos", 7.0),
            min_app_y: t.f32("MinAppYPos", 5.0),
            max_app_y: t.f32("MaxAppYPos", 5.0),
            min_speed: t.f32("MinSpeed", 1.0),
            max_speed: t.f32("MaxSpeed", 20.0),
            app_inc: t.f32("AppInc", 3.0),
            app_dec: t.f32("AppDec", 8.0),
            vert_offset: t.f32("VertOffset", 0.0),
            hill_min: t.f32("HillMin", 0.3),
            hill_max: t.f32("HillMax", 2.0),
            hill_lerp: t.f32("HillLerp", 0.25),
            speed_min: t.f32("SSSpeedMin", 15.0),
            speed_max: t.f32("SSSpeedMax", 55.0),
            fov_min: t.f32("SSFovMin", 40.0),
            fov_max: t.f32("SSFovMax", 60.0),
            dist_scale: t.f32("SSDistScale", 0.8),
            dist_min: t.f32("SSDistMin", 3.78),
            dist_max: t.f32("SSDistMax", 5.65),
            filter: t.f32("SSFilter", 0.1),
        }
    }
}

impl Default for ChaseTune {
    fn default() -> Self {
        Self::from_tune(&Tune::default())
    }
}

/// What the chase camera reads from the car each frame.
#[derive(Clone, Debug, Default)]
pub struct CameraInput {
    /// Model → world transform of the car (the body origin is the model origin).
    pub pose: Mat4,
    /// car +0xB0: speed (|velocity|, m/s).
    pub speed: f32,
    /// The transmission is in reverse (trans +0x14 == 0).
    pub reverse: bool,
    /// car +0x54: ModelOffset.y.
    pub model_offset_y: f32,
    /// aero (car +8) +0x04: the aero scale.
    pub aero_scale: f32,
    /// Per wheel in contact: its contact frame's longitudinal axis y (+0xDC), the slope along the car.
    pub wheel_slopes: Vec<f32>,
    /// Body velocity (body +0x40) and the car's vtable +0x38 (the player wrapper's airtime, car +0x154).
    pub velocity: Vec3,
    pub airtime: f32,
}

/// FUN_005A2370: move `cur` toward `target` by |error|·rate (quadratic inside `min`), with AppApp smoothing of
/// the step (`vel`) when AppAppOn.
fn approach(target: f32, min: f32, rate: f32, app_app: Option<f32>, cur: &mut f32, vel: &mut f32) {
    let err = (target - *cur).abs();
    let mut s = if min != 0.0 && err <= min { err * err / min } else { err };
    if let Some(a) = app_app {
        *vel += (s - *vel) * a;
        if *vel < 0.0 && 0.0 < s {
            *vel = 0.0;
        }
        s = *vel;
    }
    if *cur < target {
        *cur = (*cur + s * rate).min(target);
    } else if target < *cur {
        *cur = (*cur - s * rate).max(target);
    }
}

/// FUN_0023FB18 with order "zxy" on a look direction: (pitch = asin(−z.y), yaw = atan2(z.x, z.z)) of the camera's
/// z axis (the camera looks down −z). Roll is 0 for every matrix this camera builds.
fn angles(z: Vec3) -> (f32, f32) {
    ((-z.y).clamp(-1.0, 1.0).asin(), z.x.atan2(z.z))
}

fn unwrap_near(reference: f32, a: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, TAU};
    if FRAC_PI_2 < reference && a < -FRAC_PI_2 {
        a + TAU
    } else if reference < -FRAC_PI_2 && FRAC_PI_2 < a {
        a - TAU
    } else {
        a
    }
}

/// The game's chase camera (camTrackCS over the base tracker FUN_00591C30), for free driving. ReverseOn and
/// MinMaxOn are 0 in every shipped tune, so those stages never run. Not ported: the jolt (needs the impact trigger),
/// fluid and zone/powerup modifiers (GU-07).
pub struct ChaseCamera {
    pub tune: ChaseTune,
    pub position: Vec3,
    pub target: Vec3,
    pub fov: f32,
    /// +0x290 smoothed speed, +0x208 hill pitch, +0xC0 / +0xBC approach rates.
    speed: f32,
    hill: f32,
    rate_xz: f32,
    rate_y: f32,
    /// Camera angles (pitch, yaw) and the approach states (+0x12C..+0x134 position, +0x120..+0x128 angles).
    pitch: f32,
    yaw: f32,
    pos_vel: Vec3,
    ang_vel: (f32, f32),
    fresh: bool,
    /// The rendered position (+0x64, the +0x40 matrix): the tracked one pulled in by collisions (FUN_00593620).
    pub render_position: Vec3,
    /// +0x23C collision distance and +0x238 "has collided" state.
    collide_dist: f32,
    collided: bool,
    /// The display aspect the projection uses (set by the renderer each frame; 4:3 until then).
    pub aspect: f32,
}

/// A sphere sweep for the camera collision: (origin, motion, radius) → fraction of the motion at the first hit.
pub type CameraCast<'a> = &'a dyn Fn(Vec3, Vec3, f32) -> Option<f32>;

impl ChaseCamera {
    pub fn new(tune: ChaseTune, _heading: f32) -> Self {
        ChaseCamera {
            fov: tune.fov_min,
            tune,
            position: Vec3::ZERO,
            target: Vec3::ZERO,
            speed: 0.0,
            hill: 0.0,
            // Base constructor FUN_00591200: +0xBC = +0xC0 = 30.
            rate_xz: 30.0,
            rate_y: 30.0,
            pitch: 0.0,
            yaw: 0.0,
            pos_vel: Vec3::ZERO,
            ang_vel: (0.0, 0.0),
            fresh: true,
            aspect: 4.0 / 3.0,
            render_position: Vec3::ZERO,
            collide_dist: 0.0,
            collided: false,
        }
    }

    /// FUN_00593620, CollideType 1: sweep a sphere from the look-at to the camera and keep the rendered camera in
    /// front of the first hit, easing the distance in at 0.3 per frame (or at MinAppXZPos/s outward).
    /// The sweep radius is the near-plane extent, viewport +0x13C·|(+0x144, +0x148)| = NEAR·|(t·aspect, t)| with
    /// t = tan(fov/2), plus CollideFudge (+0x174).
    pub fn collide(&mut self, cast: Option<CameraCast>, dt: f32) {
        self.render_position = self.position;
        let Some(cast) = cast else { return };
        if self.tune.collide_type != 1 && self.tune.collide_type != 3 {
            return;
        }
        let delta = self.position - self.target;
        let len = delta.length();
        if len <= 0.0 {
            return;
        }
        let dir = delta / len;
        if self.collide_dist == 0.0 {
            self.collide_dist = len;
        }
        let ty = (self.fov.to_radians() * 0.5).tan();
        let radius = NEAR * (ty * ty + (ty * self.aspect).powi(2)).sqrt() + self.tune.collide_fudge;
        let rate = self.tune.min_app_xz;
        let toward = |cur: f32, want: f32| -> f32 {
            if rate <= 0.0 || want <= cur {
                cur + (want - cur) * 0.3
            } else {
                (cur + rate * dt).min(want)
            }
        };
        match cast(self.target, delta, radius) {
            Some(frac) => {
                self.collided = true;
                let mut d = frac.clamp(0.0, 1.0) * len;
                if 0.0 < self.tune.collide_min_dist && d < self.tune.collide_min_dist {
                    d = self.tune.collide_min_dist;
                }
                self.collide_dist = toward(self.collide_dist, d);
            }
            None if !self.collided => self.collide_dist = len,
            None => {
                self.collide_dist = if rate <= 0.0 {
                    self.collide_dist + (len - self.collide_dist) * 0.3
                } else if self.collide_dist < len {
                    (self.collide_dist + rate * dt).min(len)
                } else {
                    (self.collide_dist - rate * dt).max(len)
                };
                if (self.collide_dist - len).abs() <= 0.0001 {
                    self.collided = false;
                }
            }
        }
        self.render_position = self.target + dir * self.collide_dist;
    }

    pub fn update(&mut self, car: &CameraInput, dt: f32) {
        let t = self.tune.clone();
        // Sense of speed (FUN_0051C7D0).
        let v = if car.reverse { 0.0 } else { car.speed };
        if self.fresh {
            self.speed = v;
        }
        self.speed = t.filter * v + (1.0 - t.filter) * self.speed;
        let mut k = 0.0;
        if t.speed_min < t.speed_max {
            let u = if self.speed <= t.speed_min { 0.0 } else if t.speed_max <= self.speed { 1.0 } else { (self.speed - t.speed_min) / (t.speed_max - t.speed_min) };
            let c = if u <= 0.0 { 1.0 } else if u < 1.0 { (u * std::f32::consts::PI).cos() } else { -1.0 };
            k = (1.0 - c) * 0.5;
        }
        let d = (t.dist_scale - 1.0) * k + 1.0;
        // FOV offset +0x154 = 0 and distance scale +0x158 = 1 (base reset 0x591048; no other writers).
        self.fov = t.fov_min + (t.fov_max - t.fov_min) * k;
        let (far, near) = (t.dist_max * d, t.dist_min * d);

        // Hill pitch (FUN_00592158).
        if 0.0 < t.hill_lerp && t.hill_min < t.hill_max {
            let mut g = if car.wheel_slopes.is_empty() { 0.0 } else { car.wheel_slopes.iter().sum::<f32>() / car.wheel_slopes.len() as f32 };
            if t.offset.z < 0.0 {
                g = -g;
            }
            let l = t.hill_lerp;
            self.hill = if g < 0.0 {
                (1.0 - l) * self.hill - l * (t.hill_min * g).min(0.9).asin()
            } else {
                (1.0 - l) * self.hill + l * (t.hill_max * g).min(0.9).asin()
            };
        }

        // Goal (FUN_00592320): look-at and position behind the car.
        let m = car.pose;
        let up = Vec3::Y;
        let look = m.transform_point3(Vec3::new(t.track_to.x, car.model_offset_y, t.track_to.z))
            + up * (t.track_to.y - car.model_offset_y + t.vert_offset);
        // After more than 0.5 s airborne at over 10 m/s the camera lines up with the velocity instead.
        let f = if 0.5 < car.airtime && 10.0 < car.speed {
            (-car.velocity).normalize_or_zero()
        } else {
            m.transform_vector3(Vec3::Z).normalize_or_zero()
        };
        let r = up.cross(f).normalize_or_zero();
        let mut goal = look + r * t.offset.x + up * t.offset.y - up.cross(r) * t.offset.z;
        // The goal is turned about the look-at by −(hill pitch) about up × the goal matrix's z axis (FUN_0023F510,
        // right-handed). The other pitch terms (+0x1DC → +0x18 and +0x1B4) are 0 (+0x1B4 is only ever zeroed, by
        // FUN_005917F8 and the reset at 0x591C18).
        if self.hill != 0.0 {
            let axis = up.cross((goal - look).normalize_or_zero()).normalize_or_zero();
            if axis != Vec3::ZERO {
                goal = look + glam::Quat::from_axis_angle(axis, -self.hill) * (goal - look);
            }
        }
        if goal.y < look.y {
            goal.y = look.y;
        }
        self.target = look;
        let goal_dir = (look - goal).normalize_or_zero();
        let (goal_pitch, goal_yaw) = angles(-goal_dir);

        if self.fresh {
            self.position = goal;
            (self.pitch, self.yaw) = (goal_pitch, goal_yaw);
            self.fresh = false;
        }

        // Approach rates (FUN_00593168, AppAppOn).
        if t.app_app_on {
            let u = if t.max_speed == t.min_speed {
                0.0
            } else if car.speed <= t.min_speed {
                0.0
            } else if t.max_speed <= car.speed {
                1.0
            } else {
                (car.speed - t.min_speed) / (t.max_speed - t.min_speed)
            };
            let mut want = if 0.0 < t.min_app_xz { t.max_app_xz + (t.min_app_xz - t.max_app_xz) * u } else { t.max_app_xz };
            if car.aero_scale < 1.0 {
                want *= car.aero_scale;
            }
            if want < self.rate_xz {
                self.rate_xz = (self.rate_xz - t.app_dec * dt).max(want);
            } else if self.rate_xz < want {
                self.rate_xz = (self.rate_xz + t.app_inc * dt).min(want);
            }
            self.rate_y = t.min_app_y + (t.max_app_y - t.min_app_y) * u;
        }

        // Smoothing (FUN_005A1840).
        if !t.approach_on {
            self.position = goal;
            (self.pitch, self.yaw) = (goal_pitch, goal_yaw);
            return;
        }
        let aa = t.app_app_on.then_some(t.app_app);
        approach(goal.x, t.app_pos_min, dt * self.rate_xz, aa, &mut self.position.x, &mut self.pos_vel.x);
        approach(goal.y, t.app_pos_min, dt * self.rate_y, aa, &mut self.position.y, &mut self.pos_vel.y);
        approach(goal.z, t.app_pos_min, dt * self.rate_xz, aa, &mut self.position.z, &mut self.pos_vel.z);
        // FUN_005A2088: keep the distance to the look-at within [near, far].
        if 0.0 < far && near <= far {
            let off = self.position - look;
            if off != Vec3::ZERO {
                if far * far < off.length_squared() {
                    self.position = look + off.normalize() * far;
                }
                let off = self.position - look;
                if off.length_squared() < near * near {
                    self.position = look + off.normalize_or_zero() * near;
                }
            }
        }
        // Angles: the goal angles blend toward looking from the current position at the look-at (LookAt), then
        // pitch approaches at AppXRot (AppRot when 0) and yaw at AppRot.
        let mut gp = unwrap_near(self.pitch, goal_pitch);
        let mut gy = unwrap_near(self.yaw, goal_yaw);
        if 0.001 < t.look_at {
            let (lp, ly) = angles(-(look - self.position).normalize_or_zero());
            let (lp, ly) = (unwrap_near(self.pitch, lp), unwrap_near(self.yaw, ly));
            gp = (1.0 - t.look_at) * gp + t.look_at * lp;
            gy = (1.0 - t.look_at) * gy + t.look_at * ly;
        }
        let x_rate = if t.app_x_rot == 0.0 { t.app_rot } else { t.app_x_rot };
        approach(gp, t.app_rot_min, dt * x_rate, aa, &mut self.pitch, &mut self.ang_vel.0);
        approach(gy, t.app_rot_min, dt * t.app_rot, aa, &mut self.yaw, &mut self.ang_vel.1);
        self.yaw = (self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    }

    /// The camera's view direction (−z of the pitch/yaw frame).
    pub fn forward(&self) -> Vec3 {
        let z = Vec3::new(self.yaw.sin() * self.pitch.cos(), -self.pitch.sin(), self.yaw.cos() * self.pitch.cos());
        -z
    }

    /// (projection, view, eye position)
    pub fn matrices(&self, aspect: f32) -> (Mat4, Mat4, Vec3) {
        self.matrices_at(aspect, self.render_position, self.forward())
    }

    /// The camera matrices at an explicit position and direction (render interpolation).
    pub fn matrices_at(&self, aspect: f32, position: Vec3, forward: Vec3) -> (Mat4, Mat4, Vec3) {
        (perspective_rh(self.fov.to_radians(), aspect, NEAR, 20000.0), look_to_rh(position, forward, Vec3::Y), position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approach_moves_by_error_times_rate_and_never_overshoots() {
        let (mut cur, mut vel) = (0.0, 0.0);
        approach(10.0, 0.0, 0.1, None, &mut cur, &mut vel);
        assert!((cur - 1.0).abs() < 1e-6, "{cur}");
        // Inside the min band the step is quadratic: err²/min.
        let (mut cur, mut vel) = (0.0, 0.0);
        approach(0.1, 0.25, 1.0, None, &mut cur, &mut vel);
        assert!((cur - 0.04).abs() < 1e-6, "{cur}");
        let (mut cur, mut vel) = (0.0, 0.0);
        approach(1.0, 0.0, 5.0, None, &mut cur, &mut vel);
        assert_eq!(cur, 1.0);
    }

    #[test]
    fn camera_settles_behind_the_car_within_the_ss_distances() {
        let tune = ChaseTune::default();
        let mut cam = ChaseCamera::new(tune.clone(), 0.0);
        let input = CameraInput { pose: Mat4::IDENTITY, speed: 0.0, aero_scale: 1.0, model_offset_y: 0.605, ..Default::default() };
        for _ in 0..120 {
            cam.update(&input, 1.0 / 60.0);
        }
        // The car faces −Z, so the camera sits on +Z behind it, no farther than SSDistMax from the look-at.
        assert!(0.0 < cam.position.z, "{:?}", cam.position);
        assert!((cam.position - cam.target).length() <= tune.dist_max + 1e-3);
        assert_eq!(cam.fov, tune.fov_min);
        assert!(cam.forward().z < 0.0);
    }

    #[test]
    fn collision_pulls_the_rendered_camera_in_and_eases_back_out() {
        let mut cam = ChaseCamera::new(ChaseTune::default(), 0.0);
        let input = CameraInput { pose: Mat4::IDENTITY, aero_scale: 1.0, model_offset_y: 0.605, ..Default::default() };
        cam.update(&input, 1.0 / 60.0);
        let full = (cam.position - cam.target).length();
        // A wall halfway: the rendered distance eases toward half at 0.3 per frame.
        let wall = |_o: Vec3, _m: Vec3, _r: f32| Some(0.5);
        cam.collide(Some(&wall), 1.0 / 60.0);
        let d1 = (cam.render_position - cam.target).length();
        assert!((d1 - (full - 0.3 * (full - 0.5 * full))).abs() < 1e-3, "{d1}");
        for _ in 0..60 {
            cam.collide(Some(&wall), 1.0 / 60.0);
        }
        assert!(((cam.render_position - cam.target).length() - 0.5 * full).abs() < 1e-3);
        // Clear: it moves back out at MinAppXZPos (2.4 m/s).
        let clear = |_o: Vec3, _m: Vec3, _r: f32| None;
        cam.collide(Some(&clear), 1.0 / 60.0);
        let d2 = (cam.render_position - cam.target).length();
        assert!((d2 - (0.5 * full + 2.4 / 60.0)).abs() < 1e-3, "{d2}");
    }
}

/// The camera transition blend (FUN_0031F508; camera.md "Camera switching"): with `t` the elapsed fraction, eased by
/// the manager's mode, the two views' Euler angles (`zxy`; yaw and pitch for these roll-free cameras) are lerped with
/// ±π wrapping, the two cameras' tracked points (+0x70 → +0x24; here each chase camera's look-at target) are lerped
/// into the pivot, each camera's distance to its own point is lerped, and the camera sits at
/// pivot + back axis · distance (FUN_002412B8). Views are (position, forward, target). Returns (position, forward).
pub fn blend_views(from: (Vec3, Vec3, Vec3), to: (Vec3, Vec3, Vec3), t: f32, mode: u8) -> (Vec3, Vec3) {
    let t = t.clamp(0.0, 1.0);
    let e = match mode {
        1 => 1.0 - (t * std::f32::consts::FRAC_PI_2).cos(),
        2 => (t * std::f32::consts::FRAC_PI_2).sin(),
        3 => (1.0 - (t * std::f32::consts::PI).cos()) * 0.5,
        _ => t,
    };
    let angles = |f: Vec3| {
        let f = f.try_normalize().unwrap_or(-Vec3::Z);
        // Back axis b = −f; yaw about +y and pitch of the back axis.
        ((-f.x).atan2(-f.z), (-f.y).clamp(-1.0, 1.0).asin())
    };
    let (ya, pa) = angles(from.1);
    let (mut yb, pb) = angles(to.1);
    if std::f32::consts::PI < yb - ya {
        yb -= std::f32::consts::TAU;
    } else if yb - ya < -std::f32::consts::PI {
        yb += std::f32::consts::TAU;
    }
    let (yaw, pitch) = (ya + (yb - ya) * e, pa + (pb - pa) * e);
    let back = Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos());
    let pivot = from.2.lerp(to.2, e);
    let d = from.0.distance(from.2) + (to.0.distance(to.2) - from.0.distance(from.2)) * e;
    (pivot + back * d, -back)
}

#[cfg(test)]
mod blend_tests {
    use super::*;

    #[test]
    fn blend_ends_at_the_new_view_direction_and_distance() {
        let pivot = Vec3::new(10.0, 0.0, 5.0);
        let from = (pivot + Vec3::new(0.0, 2.0, 6.0), Vec3::new(0.0, -2.0, -6.0).normalize(), pivot);
        let to = (pivot + Vec3::new(3.0, 1.0, 4.0), Vec3::new(-3.0, -1.0, -4.0).normalize(), pivot);
        let (p, f) = blend_views(from, to, 1.0, 3);
        assert!((f - to.1).length() < 1e-4, "{f:?}");
        assert!((p - to.0).length() < 1e-4);
        let (p0, f0) = blend_views(from, to, 0.0, 3);
        assert!((f0 - from.1).length() < 1e-4 && (p0 - from.0).length() < 1e-4);
        // Mode 3 is symmetric: halfway in time is halfway in the eased fraction.
        let (_, fh) = blend_views(from, to, 0.5, 3);
        assert!(fh.dot(from.1) > 0.9 && fh.dot(to.1) > 0.9);
    }
}

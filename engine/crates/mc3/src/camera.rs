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

/// Chase camera parameters from a `camTrackCS` tune (the fields used so far; the rest are listed in the file).
#[derive(Clone, Debug)]
pub struct ChaseTune {
    pub track_to: Vec3,     // TrackTo: look-at point in car space (1.51 m up for the 350Z)
    pub app_rot: f32,       // AppRot: yaw approach rate (deg/s scale)
    pub app_x_rot: f32,     // AppXRot: downward pitch (degrees)
    pub speed_min: f32,     // SSSpeedMin / SSSpeedMax: sense-of-speed range (m/s)
    pub speed_max: f32,
    pub fov_min: f32,       // SSFovMin / SSFovMax (degrees)
    pub fov_max: f32,
    pub dist_min: f32,      // SSDistMin / SSDistMax (m behind the look-at point)
    pub dist_max: f32,
    pub filter: f32,        // SSFilter: smoothing of the speed factor
}

impl ChaseTune {
    pub fn from_tune(t: &Tune) -> Self {
        ChaseTune {
            track_to: t.vec3("TrackTo", Vec3::new(0.0, 1.5, 0.0)),
            app_rot: t.f32("AppRot", 60.0),
            app_x_rot: t.f32("AppXRot", 8.0),
            speed_min: t.f32("SSSpeedMin", 15.0),
            speed_max: t.f32("SSSpeedMax", 55.0),
            fov_min: t.f32("SSFovMin", 40.0),
            fov_max: t.f32("SSFovMax", 60.0),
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

/// Follows a car: yaw eases toward the car's heading, distance and FOV widen with speed (sense of speed).
pub struct ChaseCamera {
    pub tune: ChaseTune,
    yaw: f32,
    speed_factor: f32,
    pub position: Vec3,
    pub target: Vec3,
    pub fov: f32,
}

impl ChaseCamera {
    pub fn new(tune: ChaseTune, heading: f32) -> Self {
        ChaseCamera { tune, yaw: heading, speed_factor: 0.0, position: Vec3::ZERO, target: Vec3::ZERO, fov: 50.0 }
    }

    pub fn update(&mut self, car: Mat4, heading: f32, speed: f32, dt: f32) {
        let t = &self.tune;
        // Yaw approach: exponential, rate from AppRot (larger = snappier).
        let mut delta = heading - self.yaw;
        while delta > std::f32::consts::PI {
            delta -= std::f32::consts::TAU;
        }
        while delta < -std::f32::consts::PI {
            delta += std::f32::consts::TAU;
        }
        self.yaw += delta * (1.0 - (-t.app_rot * 0.1 * dt).exp());

        let raw = ((speed.abs() - t.speed_min) / (t.speed_max - t.speed_min)).clamp(0.0, 1.0);
        self.speed_factor += (raw - self.speed_factor) * (1.0 - (-dt / t.filter.max(0.01)).exp());
        let distance = t.dist_min + (t.dist_max - t.dist_min) * self.speed_factor;
        self.fov = t.fov_min + (t.fov_max - t.fov_min) * self.speed_factor;

        let pitch = t.app_x_rot.to_radians();
        self.target = car.transform_point3(t.track_to);
        let back = Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos()); // behind the car (car faces +Z)
        self.position = self.target + back * distance * pitch.cos() + Vec3::Y * distance * pitch.sin() + Vec3::Y * 0.6;
    }

    /// (projection, view, eye position)
    pub fn matrices(&self, aspect: f32) -> (Mat4, Mat4, Vec3) {
        (perspective_rh(self.fov.to_radians(), aspect, 0.2, 20000.0), look_to_rh(self.position, self.target - self.position, Vec3::Y), self.position)
    }
}

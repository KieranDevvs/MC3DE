//! Cameras: free fly camera, the game's chase camera (`tune/camera/<car>_chase<n>.camtrackcs`) and its POV camera
//! (`tune/camera/<car>_pov.campovcs`).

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
/// The player cameras pass their own near / far (+0x8C / +0x90) to it: the root constructor FUN_0031EC58 sets 0.5 /
/// 600, the tracker constructors FUN_005917F8 (chase) and FUN_00591200 (POV base) 1.0 / 1600, then the tune files.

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
    /// The vertical FOV in degrees (60 for the free camera; the garage's `CameraFOV`, used as the chase camera's +0x88).
    pub fov: f32,
}

impl FlyCamera {
    /// A camera at `eye` looking at `target`.
    pub fn looking(eye: Vec3, target: Vec3, fov: f32) -> FlyCamera {
        let d = (target - eye).normalize_or_zero();
        FlyCamera { position: eye, yaw: (-d.x).atan2(-d.z), pitch: d.y.clamp(-1.0, 1.0).asin(), fov }
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), -self.yaw.cos() * self.pitch.cos())
    }

    /// (projection, view, eye position)
    pub fn matrices(&self, aspect: f32) -> (Mat4, Mat4, Vec3) {
        (perspective_rh(self.fov.to_radians(), aspect, 0.5, 20000.0), look_to_rh(self.position, self.forward(), Vec3::Y), self.position)
    }
}

/// Chase camera tune (`camTrackCS`, docs/formats/camera.md): the fields the traced free-driving path uses.
#[derive(Clone, Debug)]
pub struct ChaseTune {
    pub blend_time: f32,   // BlendTime +0x80 (base default 1.2): a switch to this camera blends over it (K-01)
    pub blend_goal: f32,   // BlendGoal +0x84 (1.0)
    pub camera_near: f32,  // CameraNear +0x8C (the post-load FUN_00591B30: 0.5; the POV's forces 0.1)
    pub camera_far: f32,   // CameraFar +0x90 (FUN_005917F8 / FUN_00591200: 1600)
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
    pub collide_height: f32, // CollideHeight +0x178 (FUN_005917F8: 0.5; the goal probe's radius)
    pub rev_app_xz: f32,   // RevAppXZPos +0x188 (camTrack constructor FUN_005917F8: 20; the XZ rate in reverse gear)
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
    /// Fields missing from a file keep the camTrackCS constructor's values (FUN_0051C580 over FUN_005917F8 and
    /// FUN_00590F40), e.g. the `_reverse` tunes carry no SS* fields.
    pub fn from_tune(t: &Tune) -> Self {
        ChaseTune {
            blend_time: t.f32("BlendTime", 0.33),
            blend_goal: t.f32("BlendGoal", 1.0),
            // The post-load FUN_00591B30 sets 0.5 whatever the file says.
            camera_near: 0.5,
            camera_far: t.f32("CameraFar", 1600.0),
            approach_on: t.f32("ApproachOn", 1.0) != 0.0,
            app_app_on: t.f32("AppAppOn", 1.0) != 0.0,
            app_rot: t.f32("AppRot", 60.0),
            app_x_rot: t.f32("AppXRot", 8.0),
            app_app: t.f32("AppApp", 0.7),
            app_rot_min: t.f32("AppRotMin", 0.01),
            app_pos_min: t.f32("AppPosMin", 0.25),
            track_to: t.vec3("TrackTo", Vec3::new(0.0, 1.5, 0.5)),
            look_at: t.f32("LookAt", 1.0),
            offset: t.vec3("Offset", Vec3::new(0.0, 0.2, 6.0)),
            collide_type: t.f32("CollideType", 1.0) as i32,
            collide_fudge: t.f32("CollideFudge", 0.1),
            collide_height: t.f32("CollideHeight", 0.5),
            collide_min_dist: t.f32("CollideMinDist", 0.5),
            rev_app_xz: t.f32("RevAppXZPos", 20.0),
            min_app_xz: t.f32("MinAppXZPos", 2.4),
            max_app_xz: t.f32("MaxAppXZPos", 7.0),
            min_app_y: t.f32("MinAppYPos", 5.0),
            max_app_y: t.f32("MaxAppYPos", 5.0),
            min_speed: t.f32("MinSpeed", 1.0),
            max_speed: t.f32("MaxSpeed", 20.0),
            app_inc: t.f32("AppInc", 3.0),
            app_dec: t.f32("AppDec", 8.0),
            vert_offset: t.f32("VertOffset", 0.0),
            hill_min: t.f32("HillMin", -0.8),
            hill_max: t.f32("HillMax", 1.25),
            hill_lerp: t.f32("HillLerp", 0.15),
            speed_min: t.f32("SSSpeedMin", 15.0),
            speed_max: t.f32("SSSpeedMax", 55.0),
            fov_min: t.f32("SSFovMin", 40.0),
            fov_max: t.f32("SSFovMax", 60.0),
            dist_scale: t.f32("SSDistScale", 0.7),
            dist_min: t.f32("SSDistMin", 5.0),
            dist_max: t.f32("SSDistMax", 7.0),
            filter: t.f32("SSFilter", 0.1),
        }
    }
}

impl Default for ChaseTune {
    fn default() -> Self {
        Self::from_tune(&Tune::default())
    }
}

/// POV camera tune (`camPovCS`, docs/formats/camera.md): FUN_0051B178 registers SSFov / PitchFactor / PitchRate,
/// FUN_005916D0 the base POV fields. BlendTime / BlendGoal / TrackTo come through the shared ChaseTune fields.
#[derive(Clone, Debug)]
pub struct PovTune {
    pub ss_fov: f32,          // SSFov +0x1B8 (0 → the camera FOV +0x88, FUN_0051AF28)
    pub pitch_factor: f32,    // PitchFactor +0x1B0
    pub pitch_rate: f32,      // PitchRate +0x1B4 (rad/s; ≤ 0 snaps)
    pub offset: Vec3,         // Offset +0x164 (car space)
    pub reverse_offset: Vec3, // ReverseOffset +0x170 (look-back, +0x144 == −1)
    pub pitch: f32,           // Pitch +0x190 (initial)
    pub collide_radius: f32,  // CollideRadius +0x198
}

impl PovTune {
    pub fn from_tune(t: &Tune) -> Self {
        let fov = t.f32("CameraFOV", 65.0);
        let ss = t.f32("SSFov", 0.0);
        PovTune {
            ss_fov: if ss == 0.0 { fov } else { ss },
            pitch_factor: t.f32("PitchFactor", 0.0),
            pitch_rate: t.f32("PitchRate", 0.0),
            offset: t.vec3("Offset", Vec3::ZERO),
            reverse_offset: t.vec3("ReverseOffset", Vec3::ZERO),
            pitch: t.f32("Pitch", 0.0),
            collide_radius: t.f32("CollideRadius", 0.0),
        }
    }
}

/// The POV camera's near plane: its post-load FUN_005917E0 sets +0x8C = 0.1 (overriding CameraNear).
pub const POV_NEAR: f32 = 0.1;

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
    /// Static mount z (+0xF8) of the first and last wheel: FUN_0051AF28 keeps the POV Offset.z between them.
    pub wheel_z: Option<(f32, f32)>,
    /// Arcade controller (owner +0x28) +0x10 ≠ 0. Nothing in the ported code sets it (vehicle-arcade.md §3), so the
    /// POV pitch target is 0 in free driving.
    pub arcade_hold: bool,
    /// The nitro's camera value (car +0x180 → +0x18), added to the FOV (FUN_0051C7D0; FUN_0051AF28 for the POV).
    pub nitro_fov: f32,
    /// The slipstream turbo's camera values (car +0x184 → +0x14 FOV add, +0x18 chase distance scale; FUN_0051C7D0).
    pub slip_fov: f32,
    pub slip_dist: f32,
    /// The player's hill camera term (`vehicle::hill_term`): the chase camera's +0x1B0 (replacing the tune's
    /// VertOffset) and +0x1B4 (added to the goal pitch), written by the player update each frame; None keeps the
    /// tune's VertOffset and no added pitch (a camera on a car no local player drives).
    pub hill: Option<(f32, f32)>,
    /// The fluid surface's height while the car is in it (car +0x0C → +0x10).
    pub fluid: Option<f32>,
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
/// MinMaxOn are 0 in every shipped tune, so those stages never run. The jolt is inert in play (its timer is never started, camera.md).
#[derive(Clone)]
pub struct ChaseCamera {
    pub tune: ChaseTune,
    pub position: Vec3,
    pub target: Vec3,
    pub fov: f32,
    /// +0x154: the FOV offset; the player's camera update (0x516584) copies the special ability's +0x20 into the POV
    /// camera (index 0) each frame, which its update FUN_0051AFD8 adds to the FOV. The chase cameras' is 0 (base
    /// reset 0x591048).
    pub fov_offset: f32,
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
    /// Roll (Euler index 2, approaching the goal's 0 at AppRot) and its approach state; only camera effects move it.
    roll: f32,
    roll_vel: f32,
    /// The rendered view (forward, up): the +0x40 matrix after a collision hit (+0x7C), else +0x10.
    view: Option<(Vec3, Vec3)>,
    /// +0x7C: the collision pulled the rendered camera in this step.
    hit: bool,
    fresh: bool,
    /// The rendered position (+0x64, the +0x40 matrix): the tracked one pulled in by collisions (FUN_00593620).
    pub render_position: Vec3,
    /// +0x23C collision distance and +0x238 "has collided" state.
    collide_dist: f32,
    collided: bool,
    /// The display aspect the projection uses (set by the renderer each frame; 4:3 until then).
    pub aspect: f32,
    /// A POV camera (camPovCS) instead of a chase camera, with its pitch +0x190 and view frame (forward, up).
    pub pov: Option<PovTune>,
    pov_pitch: f32,
    pov_frame: (Vec3, Vec3),
    /// POV +0x144 == −1: looking back (LOOKBACK, FUN_00515900).
    pub look_back: bool,
    /// POV +0x18C: the look-back view's pan ([`ChaseCamera::pan`]), 0 while it looks forward.
    pub pov_yaw: f32,
    /// +0x1DC → +0x14: an extra yaw of the goal about the look-at (FUN_00592320, with ReverseOn 0 it is used as set);
    /// LOOKBACK gives the reverse camera a random one while airborne.
    pub manual_yaw: f32,
    /// +0x1DC → +0x18 and +0x1C: the pause camera's own pitch (added to the hill pitch) and zoom
    /// ([`ChaseCamera::free_look`]).
    pub manual_pitch: f32,
    pub manual_zoom: f32,
    /// +0x238 bits 2 / 4 / 8 / 0x10 and 0x20 ([`side_bits`], [`SIDE_NEAR`]): the way an obstacle blocks a camera of
    /// CollideType 3.
    pub sides: u32,
    /// +0xD8: the far follow distance this step (SSDistMax · d), which FUN_005157A8 passes to the cinematic set-up.
    pub far: f32,
    /// The player's cinematic camera (player +0x4C) rather than one of slots 9..14.
    pub cinematic: bool,
    /// The player's wipeout camera (player +0x40, slot 16; `wipeout.rs`): it tracks the car body's matrix.
    pub wipeout: bool,
    /// A plain base tracker (vtable 0x635A18, update FUN_00591C30) rather than camTrackCS: no sense-of-speed slot
    /// FUN_0051C7D0, so the FOV +0x88 (`fov_min`) and the far / near distances +0xD8 / +0xDC (`dist_max` /
    /// `dist_min`) stay as set and the nitro / slipstream terms are not added.
    pub plain: bool,
    /// ReverseOn (+0x144) = −1: FUN_00591E68 sets +0x22C = 1 every update (turned round), so FUN_00592158 negates
    /// the slope, FUN_00592320 negates TrackTo.x / z, sets the yaw +0x1DC → +0x14 = π and takes the hill pitch
    /// negated (+0x18 + h + (−2h)·|π|/π).
    pub turned: bool,
    /// Which of the player's camera objects this is (its state is kept between switches, [`CameraState`]).
    pub slot: Option<u8>,
    /// +0x1B0 / +0x1B4: the hill camera's look-at lift and goal pitch, as the player update last wrote them (only to
    /// the camera of slot 9 + index, not in the wreck / wipeout modes); an activation zeroes them.
    pub hill_add: (f32, f32),
    /// The time warp DAT_00618E50 of this step: a game step of 1/60 s is 1/60 / warp of real time (DAT_00618E54).
    pub warp: f32,
    /// +0x98 (IgnoreTimeWarp): FUN_0031EF80 gives the smoothing the real time instead of the game step. Set on the
    /// wipeout camera (0x514E64).
    pub unwarped: bool,
    /// The 60 Hz frames of this step (the game updates its cameras once a frame, so 1 / warp times per slowed step of
    /// the port), and the part of one carried to the next step.
    frames: u32,
    owed: f32,
}

/// [`ChaseCamera::slot`] of the cameras that are not slot 9 + index (0 the POV, 1..4 chase1..4).
pub const SLOT_REVERSE: u8 = 5;
pub const SLOT_CINEMATIC: u8 = 6;
pub const SLOT_WIPEOUT: u8 = 7;
pub const SLOT_PAUSE: u8 = 8;
pub const SLOT_ABILITY: u8 = 9;

/// What a tracker object keeps while another camera is the view: its activation (FUN_00591B50) leaves the approach
/// rates +0xC0 / +0xBC, the approach states +0x120..+0x134, the hill pitch +0x208 and the goal yaw +0x1DC → +0x14.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraState {
    hill: f32,
    rates: (f32, f32),
    pos_vel: Vec3,
    ang_vel: (f32, f32),
    roll_vel: f32,
    yaw: f32,
}

/// The level tests a camera makes (`World::camera_sphere` / `camera_sweep`); the last argument takes the static
/// objects alone.
pub struct CameraProbe<'a> {
    /// (centre, radius) → (normal, depth).
    pub sphere: &'a dyn Fn(Vec3, f32, bool) -> Option<(Vec3, f32)>,
    /// (origin, motion, radius) → (the fraction at the first hit, its normal).
    pub sweep: &'a dyn Fn(Vec3, Vec3, f32, bool) -> Option<(f32, Vec3)>,
    /// CollideType 3's four further sweeps (type masks 0x800, 0x1000, 0xC, 0x10): (origin, motion, radius) → the
    /// normal of each one's first hit.
    pub sides: &'a dyn Fn(Vec3, Vec3, f32) -> [Option<Vec3>; 4],
}

/// [`ChaseCamera::sides`]: the hit is nearer than CollideMinDist.
pub const SIDE_NEAR: u32 = 0x20;

/// FUN_00593620's side bits of a hit normal `n` met along `dir` (look-at to camera): with a = up × dir and b = dir × a,
/// 8 / 0x10 for n·a below / above ±0.001 and 4 / 2 for n·b.
fn side_bits(n: Vec3, dir: Vec3) -> u32 {
    let a = Vec3::Y.cross(dir);
    let b = dir.cross(a);
    let pick = |v: f32, low: u32, high: u32| if v < -0.001 { low } else if 0.001 < v { high } else { 0 };
    pick(n.dot(a), 8, 0x10) | pick(n.dot(b), 4, 2)
}

impl ChaseCamera {
    pub fn new(tune: ChaseTune, _heading: f32) -> Self {
        // The post-load FUN_00591B30 (camTrackCS's FUN_0051C710 calls it) copies MaxAppXZPos / MaxAppYPos into the
        // approach rates.
        let (rate_xz, rate_y) = (tune.max_app_xz, tune.max_app_y);
        ChaseCamera {
            fov: tune.fov_min,
            fov_offset: 0.0,
            tune,
            position: Vec3::ZERO,
            target: Vec3::ZERO,
            speed: 0.0,
            hill: 0.0,
            rate_xz,
            rate_y,
            pitch: 0.0,
            yaw: 0.0,
            pos_vel: Vec3::ZERO,
            ang_vel: (0.0, 0.0),
            roll: 0.0,
            roll_vel: 0.0,
            view: None,
            hit: false,
            fresh: true,
            aspect: 4.0 / 3.0,
            render_position: Vec3::ZERO,
            collide_dist: 0.0,
            collided: false,
            pov: None,
            pov_pitch: 0.0,
            pov_frame: (-Vec3::Z, Vec3::Y),
            look_back: false,
            pov_yaw: 0.0,
            manual_yaw: 0.0,
            manual_pitch: 0.0,
            manual_zoom: 0.0,
            sides: 0,
            far: 0.0,
            cinematic: false,
            wipeout: false,
            plain: false,
            turned: false,
            slot: None,
            hill_add: (0.0, 0.0),
            warp: 1.0,
            unwarped: false,
            frames: 1,
            owed: 0.0,
        }
    }

    /// A plain base tracker (`plain`) whose approach rates +0xC0 / +0xBC start at `rates` (the post-load FUN_00591B30
    /// copies MaxAppXZPos / MaxAppYPos into them).
    pub fn plain(tune: ChaseTune, rates: (f32, f32)) -> Self {
        let mut c = ChaseCamera::new(tune, 0.0);
        c.plain = true;
        c.unwarped = true;
        (c.rate_xz, c.rate_y) = rates;
        c
    }

    /// The plain base tracker of FUN_005917F8 on a `.camtrackcs` file: no sense-of-speed slot, so `CameraFOV` and
    /// `MinDist` / `MaxDist` stay as set, and `CollideMinDist` is 0 when the file leaves it out.
    fn tracker(t: &Tune, slot: u8) -> Self {
        let mut tune = ChaseTune::from_tune(t);
        let fov = t.f32("CameraFOV", 60.0);
        (tune.fov_min, tune.fov_max, tune.dist_scale) = (fov, fov, 1.0);
        (tune.dist_min, tune.dist_max) = (t.f32("MinDist", 1.0), t.f32("MaxDist", 10.0));
        tune.collide_min_dist = t.f32("CollideMinDist", 0.0);
        let rates = (tune.max_app_xz, tune.max_app_y);
        let mut c = ChaseCamera::plain(tune, rates);
        c.fov = fov;
        c.unwarped = t.f32("IgnoreTimeWarp", 0.0) != 0.0;
        c.slot = Some(slot);
        c
    }

    /// The reverse camera (player +0x38, slot 14, built at 0x514DAC) on `<car>_reverse.camtrackcs`.
    pub fn reverse(t: &Tune) -> Self {
        ChaseCamera::tracker(t, SLOT_REVERSE)
    }

    /// The special ability's camera (player +0x3C, slot 15, built at 0x514FB0; camera.md "Ability camera") on
    /// `tune/camera/{zone,agro,roar}.camtrackcs` (0x514998). `agro`: its collision mask +0x264 is 0 (0x5149D4), so
    /// nothing pulls it in.
    pub fn ability(t: &Tune, agro: bool) -> Self {
        let mut c = ChaseCamera::tracker(t, SLOT_ABILITY);
        if agro {
            c.tune.collide_type = 0;
        }
        c
    }

    /// Drops the collision state (+0x7C, +0x238, +0x23C), as 0x516838 does to the ability's camera out of view.
    pub fn clear_collision(&mut self) {
        self.hit = false;
        self.collided = false;
        self.collide_dist = 0.0;
    }

    /// Activation on a cut (FUN_0031F2A8 → vt+0x2C; base FUN_00591B50): +0xD4 = 1 so the next update copies the goal
    /// (a snap), the collision state +0x238 / +0x23C is cleared and (camTrackCS FUN_0051C770) the smoothed speed is
    /// seeded with the car's.
    pub fn activate(&mut self) {
        self.fresh = true;
        self.collided = false;
        self.collide_dist = 0.0;
        self.hill_add = (0.0, 0.0);
        self.owed = 0.0;
        // The POV's activation 0x51AFD0.
        self.pov_pitch = 0.0;
    }

    /// The pause camera (player +0x60; 0x514F48 and FUN_00514668, camera.md "Pause camera") on the class's tune.
    pub fn pause(mut tune: ChaseTune) -> Self {
        tune.blend_time = 0.8;
        tune.approach_on = false;
        (tune.fov_min, tune.fov_max) = (40.0, 50.0);
        (tune.speed_min, tune.speed_max) = (0.0, 0.0);
        (tune.collide_fudge, tune.collide_height) = (1.0, 1.0);
        tune.collide_type = 3;
        let mut c = ChaseCamera::new(tune, 0.0);
        c.unwarped = true;
        c.slot = Some(SLOT_PAUSE);
        c
    }

    /// The look-back pans of FUN_00515C80 over the real frame time `dt`, with CAM_PAN left / right / up / down held:
    /// the reverse camera's yaw by ∓2·dt and pitch by ±1.25·dt within 0..0.4π, or the POV's look-back yaw the other way
    /// round (zeroed while it looks forward, 0x516848).
    pub fn pan(&mut self, [left, right, up, down]: [bool; 4], dt: f32) {
        let pick = |a: bool, b: bool| if a { 1.0 } else if b { -1.0 } else { 0.0 };
        let (x, y) = (pick(left, right), pick(up, down));
        if self.pov.is_some() {
            self.pov_yaw = if self.look_back { self.pov_yaw + x * 2.0 * dt } else { 0.0 };
        } else if self.slot == Some(SLOT_REVERSE) {
            self.manual_yaw -= x * 2.0 * dt;
            self.manual_pitch = (self.manual_pitch + y * 1.25 * dt).clamp(0.0, 0.4 * std::f32::consts::PI);
        }
    }

    /// FUN_00516C18 with the menu hidden: the right stick (`x`, `y` after its dead zone, y up) turns the goal and `z`
    /// (L1 − R1) zooms, over the real frame time `dt`.
    pub fn free_look(&mut self, x: f32, y: f32, z: f32, dt: f32) {
        let near = self.sides & SIDE_NEAR != 0;
        let blocked = |v: f32, below: u32, above: u32| near && ((v < 0.0 && self.sides & below != 0) || (0.0 < v && self.sides & above != 0));
        let (stop_y, stop_x) = (blocked(y, 4, 2), blocked(x, 8, 0x10));
        if !stop_y {
            self.manual_pitch = (self.manual_pitch + y * dt * 1.25).clamp(-std::f32::consts::FRAC_PI_4, 0.4 * std::f32::consts::PI);
        }
        if !stop_x {
            self.manual_yaw += x * dt * 2.0;
        }
        if !self.collided {
            let most = self.tune.fov_max - self.tune.fov_min;
            self.manual_zoom = (self.manual_zoom + z * dt * 10.0).clamp(-most, most);
            self.fov_offset = self.manual_zoom;
        }
    }

    /// The state the object keeps while another camera is the view.
    pub fn state(&self) -> CameraState {
        CameraState { hill: self.hill, rates: (self.rate_xz, self.rate_y), pos_vel: self.pos_vel, ang_vel: self.ang_vel, roll_vel: self.roll_vel, yaw: self.manual_yaw }
    }

    /// Takes a kept state up again. The cinematic and reverse cameras' yaw is set by their own switches.
    pub fn resume(&mut self, s: &CameraState) {
        self.hill = s.hill;
        (self.rate_xz, self.rate_y) = s.rates;
        self.pos_vel = s.pos_vel;
        self.ang_vel = s.ang_vel;
        self.roll_vel = s.roll_vel;
        if self.slot == Some(SLOT_WIPEOUT) {
            self.manual_yaw = s.yaw;
        }
    }

    /// A POV camera: `tune` from the same `.campovcs` file supplies BlendTime / BlendGoal / TrackTo.
    pub fn pov(tune: ChaseTune, pov: PovTune) -> Self {
        let mut c = ChaseCamera::new(tune, 0.0);
        c.fov = pov.ss_fov;
        c.pov_pitch = pov.pitch;
        c.pov = Some(pov);
        c
    }

    /// The POV update (FUN_0051AFD8 → FUN_005913C8 → FUN_00591408), with ApproachOn 0 (all 94 shipped tunes), so
    /// FUN_005A1780 copies the goal:
    /// - pitch target: with the arcade hold flag, s = asin(mean contacted-wheel slope +0xDC) clamped to ±30°, the
    ///   car pitch p = asin(car z.y) and target = p + (s − p)·PitchFactor; otherwise 0. +0x190 approaches it at
    ///   PitchRate rad/s (stopping at the target, or set directly when PitchRate ≤ 0);
    /// - FOV +0x88 = SSFov (+ the slipstream turbo term car +0x184 → +0x14, + the nitro's car +0x180 →
    ///   +0x18) + +0x154 (the special ability's FOV offset, `fov_offset`);
    /// - goal = car matrix with the position at car · Offset (Offset.z kept between the first and last wheel mount
    ///   z, FUN_0051AF28), its rows turned (FUN_0023F088, right-handed, rotation part only) by the pitch about the
    ///   car x axis; the yaw terms +0x18C / +0x194 are 0 without LOOKBACK;
    /// - look-at +0xE4 = car · TrackTo.
    fn update_pov(&mut self, p: &PovTune, car: &CameraInput, dt: f32) {
        let m = car.pose;
        let target = if car.arcade_hold {
            let n = car.wheel_slopes.len();
            let s = if n == 0 { 0.0 } else { car.wheel_slopes.iter().sum::<f32>() / n as f32 };
            let s = s.clamp(-1.0, 1.0).asin().min(0.5235988).max(-0.5235988);
            let pitch = m.transform_vector3(Vec3::Z).normalize_or_zero().y.clamp(-1.0, 1.0).asin();
            pitch + (s - pitch) * p.pitch_factor
        } else {
            0.0
        };
        if 0.0 < p.pitch_rate {
            let step = p.pitch_rate * dt;
            if self.pov_pitch < target {
                self.pov_pitch = (self.pov_pitch + step).min(target);
            } else if target < self.pov_pitch {
                self.pov_pitch = (self.pov_pitch - step).max(target);
            }
        } else {
            self.pov_pitch = target;
        }
        self.fov = p.ss_fov + car.slip_fov + car.nitro_fov + self.fov_offset;
        // Looking back (+0x144 == −1): ReverseOffset, the pitch negated and the yaw π − +0x18C (+0x18C).
        let mut offset = if self.look_back { p.reverse_offset } else { p.offset };
        if let Some((front, back)) = car.wheel_z {
            if !self.look_back {
                offset.z = offset.z.max(front).min(back);
            }
        }
        let (x, y, z) = (m.transform_vector3(Vec3::X), m.transform_vector3(Vec3::Y), m.transform_vector3(Vec3::Z));
        let pitch = if self.look_back { -self.pov_pitch } else { self.pov_pitch };
        let rot = glam::Quat::from_axis_angle(x.normalize_or_zero(), pitch);
        let (y, mut z) = (rot * y, rot * z);
        if self.look_back {
            z = glam::Quat::from_axis_angle(y.normalize_or_zero(), std::f32::consts::PI - self.pov_yaw) * z;
        }
        self.position = m.transform_point3(offset);
        self.target = m.transform_point3(self.tune.track_to);
        self.pov_frame = ((-z).normalize_or_zero(), y.normalize_or_zero());
        self.render_position = self.position;
        self.fresh = false;
    }

    /// FUN_00591408's tail: a sphere of CollideRadius at the camera (collision vt+0x68, all masks, the car's own
    /// instance skipped); on a hit the camera moves out by depth along the normal, its y taken as |n.y|.
    /// `contact(centre, radius)` → (normal toward the centre, depth). Chase cameras do nothing here.
    pub fn push_out(&mut self, contact: &dyn Fn(Vec3, f32) -> Option<(Vec3, f32)>) {
        let Some(p) = &self.pov else { return };
        if p.collide_radius <= 0.0 {
            return;
        }
        if let Some((n, depth)) = contact(self.position, p.collide_radius) {
            self.position += Vec3::new(n.x, n.y.abs(), n.z) * depth;
            self.render_position = self.position;
        }
    }

    /// FUN_00593620, CollideType 1: sweep a sphere from the look-at to the camera and keep the rendered camera in
    /// front of the first hit, easing the distance in at 0.3 per frame (or at MinAppXZPos/s outward).
    /// The sweep radius is the near-plane extent, viewport +0x13C·|(+0x144, +0x148)| = near·|(t·aspect, t)| with
    /// t = tan(fov/2), plus CollideFudge (+0x174).
    pub fn collide(&mut self, probe: Option<&CameraProbe>, dt: f32) {
        self.render_position = self.position;
        self.hit = false;
        if self.pov.is_some() {
            return;
        }
        let f = self.frame();
        self.view = Some((-f.z, f.y));
        let Some(probe) = probe else { return };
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
        let radius = self.tune.camera_near * (ty * ty + (ty * self.aspect).powi(2)).sqrt() + self.tune.collide_fudge;
        let rate = self.tune.min_app_xz;
        let toward = |cur: f32, want: f32| -> f32 {
            if rate <= 0.0 || want <= cur {
                (0..self.frames).fold(cur, |c, _| c + (want - c) * 0.3)
            } else {
                (cur + rate * dt).min(want)
            }
        };
        // A sphere at the look-at whose hit faces the camera's direction stops it there; else the swept sphere's hit,
        // when it faces.
        let facing = |n: Vec3| n.dot(dir) < -1e-5;
        let hit = match (probe.sphere)(self.target, radius, false) {
            Some((n, _)) if facing(n) => Some((0.0, n)),
            _ => (probe.sweep)(self.target, delta, radius, false).filter(|h| facing(h.1)),
        };
        match hit {
            Some((frac, n)) => {
                self.sides &= !SIDE_NEAR;
                if self.tune.collide_type == 3 {
                    // The main hit sets its own two pairs anew (a level hit leaves 2 / 4 as they were).
                    let b = side_bits(n, dir);
                    self.sides &= if b & 6 != 0 { 0 } else { 6 };
                    self.sides |= b;
                    for n in (probe.sides)(self.target, delta, radius - 0.1).into_iter().flatten().filter(|n| facing(*n)) {
                        self.sides |= side_bits(n, dir);
                    }
                    if frac * len < self.tune.collide_min_dist {
                        self.sides |= SIDE_NEAR;
                    }
                }
                self.collided = true;
                self.hit = true;
                let mut d = frac.clamp(0.0, 1.0) * len;
                if 0.0 < self.tune.collide_min_dist && d < self.tune.collide_min_dist {
                    d = self.tune.collide_min_dist;
                }
                self.collide_dist = toward(self.collide_dist, d);
            }
            None if !self.collided => {
                self.collide_dist = len;
                self.sides = 0;
            }
            None => {
                self.sides &= !SIDE_NEAR;
                self.collide_dist = if rate <= 0.0 {
                    (0..self.frames).fold(self.collide_dist, |c, _| c + (len - c) * 0.3)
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

    /// [`ChaseCamera::update_with`] without a level.
    #[cfg(test)]
    pub fn update(&mut self, car: &CameraInput, dt: f32) {
        self.update_with(car, None, dt);
    }

    pub fn update_with(&mut self, car: &CameraInput, probe: Option<&CameraProbe>, dt: f32) {
        if let Some(p) = self.pov.clone() {
            self.update_pov(&p, car, dt);
            return;
        }
        self.view = None;
        self.frames = 1;
        if self.warp < 1.0 && !self.fresh {
            self.owed += 1.0 / self.warp.max(0.01);
            self.frames = self.owed as u32;
            self.owed -= self.frames as f32;
        }
        let t = self.tune.clone();
        // Sense of speed (FUN_0051C7D0).
        let v = if car.reverse { 0.0 } else { car.speed };
        if self.fresh {
            self.speed = v;
        }
        for _ in 0..self.frames {
            self.speed = t.filter * v + (1.0 - t.filter) * self.speed;
        }
        let mut k = 0.0;
        if !self.plain && t.speed_min < t.speed_max {
            let u = if self.speed <= t.speed_min { 0.0 } else if t.speed_max <= self.speed { 1.0 } else { (self.speed - t.speed_min) / (t.speed_max - t.speed_min) };
            let c = if u <= 0.0 { 1.0 } else if u < 1.0 { (u * std::f32::consts::PI).cos() } else { -1.0 };
            k = (1.0 - c) * 0.5;
        }
        let d = ((t.dist_scale - 1.0) * k + 1.0) * if car.slip_dist == 0.0 { 1.0 } else { car.slip_dist };
        // The FOV offset +0x154 is the pause camera's zoom, 0 for the rest; the distance scale +0x158 = 1 (base reset
        // 0x591048; no other writers).
        self.fov = t.fov_min + (t.fov_max - t.fov_min) * k + car.slip_fov + car.nitro_fov + self.fov_offset;
        let (mut far, mut near) = (t.dist_max * d, t.dist_min * d);
        if self.plain {
            (self.fov, far, near) = (t.fov_min, t.dist_max, t.dist_min);
        }
        self.far = far;

        // Hill pitch (FUN_00592158).
        if 0.0 < t.hill_lerp && t.hill_min < t.hill_max {
            let mut g = if car.wheel_slopes.is_empty() { 0.0 } else { car.wheel_slopes.iter().sum::<f32>() / car.wheel_slopes.len() as f32 };
            if self.turned || t.offset.z < 0.0 {
                g = -g;
            }
            let l = t.hill_lerp;
            let a = if g < 0.0 { -(t.hill_min * g).min(0.9).asin() } else { (t.hill_max * g).min(0.9).asin() };
            for _ in 0..self.frames {
                self.hill = (1.0 - l) * self.hill + l * a;
            }
        }

        // Goal (FUN_00592320): look-at and position behind the car.
        let m = car.pose;
        let up = Vec3::Y;
        let side = if self.turned { -1.0 } else { 1.0 };
        let mut look = m.transform_point3(Vec3::new(t.track_to.x * side, car.model_offset_y, t.track_to.z * side))
            + up * (t.track_to.y - car.model_offset_y + car.hill.map_or(t.vert_offset, |h| h.0));
        // In fluid the look-at stays CollideHeight above the surface once it is below it.
        if let Some(level) = car.fluid.filter(|l| look.y < *l) {
            look.y = level + t.collide_height;
        }
        // After more than 0.5 s airborne at over 10 m/s the camera lines up with the velocity instead.
        let f = if 0.5 < car.airtime && 10.0 < car.speed {
            (-car.velocity).normalize_or_zero()
        } else {
            m.transform_vector3(Vec3::Z).normalize_or_zero()
        };
        let r = up.cross(f).normalize_or_zero();
        let by = look;
        let mut goal = look + r * t.offset.x + up * t.offset.y - up.cross(r) * t.offset.z;
        // The goal is turned about the look-at by −(hill pitch + +0x1B4) about up × the goal matrix's z axis
        // (FUN_0023F510, right-handed); +0x1B4 is the hill camera's pitch (the player update), the other term
        // (+0x1DC → +0x18) the pause camera's.
        let pitch = self.hill * side + car.hill.map_or(0.0, |h| h.1) + self.manual_pitch;
        if pitch != 0.0 {
            let axis = up.cross((goal - look).normalize_or_zero()).normalize_or_zero();
            if axis != Vec3::ZERO {
                goal = look + glam::Quat::from_axis_angle(axis, -pitch) * (goal - look);
            }
        }
        // Then by the yaw +0x1DC → +0x14 about up (FUN_0023F510 with DAT_006BBC40 = (0, 1, 0)); π when turned.
        if self.turned {
            self.manual_yaw = std::f32::consts::PI;
        }
        if self.manual_yaw != 0.0 {
            goal = look + glam::Quat::from_rotation_y(self.manual_yaw) * (goal - look);
        }
        // The goal probe (0x592BE0..0x593150), with no goal yaw: a sphere of CollideHeight at the look-at, else swept to
        // the goal, against the static objects turns the goal about the look-at: by half the lift angle of the hit's
        // push over the distance, and about up by twice its sideways angle, at most ±45°.
        let mut turned_by_probe = false;
        if let Some(p) = probe
            && 0.0 < t.collide_height
            && self.manual_yaw == 0.0
            && self.manual_pitch == 0.0
        {
            let dist = goal.distance(by);
            let hit = match (p.sphere)(by, t.collide_height, true) {
                // The sphere case takes the radius for both lengths.
                Some((n, _)) => Some((n, t.collide_height, t.collide_height)),
                None => (p.sweep)(by, goal - by, t.collide_height, true).map(|(f, n)| (n, (1.0 - f) * dist, dist)),
            };
            if let Some((n, push, reach)) = hit {
                let axis = up.cross((goal - by).normalize_or_zero());
                goal = by + goal_probe_turn(n, push, reach, axis) * (goal - by);
                turned_by_probe = true;
            }
        }
        self.target = look;
        let goal_dir = (look - goal).normalize_or_zero();
        let (goal_pitch, goal_yaw) = angles(-goal_dir);
        if turned_by_probe && goal.y < look.y {
            goal.y = look.y;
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
            // The no-follow / snap flags +0x1EC / +0x1F0 (MinAppXZPos) are never set with the shipped tunes: +0x1EC
            // needs speed² > 2.25e6 or TrackBreak ≠ 0 (0 in all of them), and +0x1F0 is only set together with it
            // (0x592874..0x5928A8).
            let mut want = if 0.0 < t.min_app_xz { t.max_app_xz + (t.min_app_xz - t.max_app_xz) * u } else { t.max_app_xz };
            // A goal yaw (+0x1DC → +0x14) ≠ 0 takes MaxAppXZPos.
            if self.manual_yaw != 0.0 {
                want = t.max_app_xz;
            }
            if car.aero_scale < 1.0 {
                want *= car.aero_scale;
            }
            // ReverseOn 0 (+0x144; the port's turned camera is ReverseOn −1) in reverse gear (trans +0x14 == 0):
            // RevAppXZPos +0x188, over the aero scale.
            if !self.turned && car.reverse {
                want = t.rev_app_xz;
            }
            if want < self.rate_xz {
                self.rate_xz = (self.rate_xz - t.app_dec * dt).max(want);
            } else if self.rate_xz < want {
                self.rate_xz = (self.rate_xz + t.app_inc * dt).min(want);
            }
            self.rate_y = t.min_app_y + (t.max_app_y - t.min_app_y) * u;
        }

        // FUN_005A1780: the goal is copied on an activation's first update (+0xD4) and with ApproachOn 0, the approach
        // states and the distance limits left alone.
        if !t.approach_on || std::mem::take(&mut self.fresh) {
            self.fresh = false;
            self.position = goal;
            (self.pitch, self.yaw, self.roll) = (goal_pitch, goal_yaw, 0.0);
            return;
        }
        // Once a frame, with the real frame time when +0x98 is set, else the game step's share.
        let dt = if self.unwarped { dt } else { dt / self.frames as f32 };
        for _ in 0..self.frames {
            self.smooth(&t, look, goal, (goal_pitch, goal_yaw), (near, far), dt);
        }
    }

    /// FUN_005A1840: the position, the distance limits and the angles, over `dt`.
    fn smooth(&mut self, t: &ChaseTune, look: Vec3, goal: Vec3, (goal_pitch, goal_yaw): (f32, f32), (near, far): (f32, f32), dt: f32) {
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
        // Roll (index 2) approaches the goal's 0 at AppRot as well (it is only ever non-zero after camera effects).
        approach(0.0, t.app_rot_min, dt * t.app_rot, aa, &mut self.roll, &mut self.roll_vel);
        self.yaw = (self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    }

    /// The tracked matrix (+0x10) as rows x, y, z (back) and position. Chase: from pitch, yaw and roll with the
    /// FUN_002410D8 basis (x = normalise(z.z, 0, −z.x), y = z × x) turned by the roll about z.
    pub fn frame(&self) -> crate::camfx::Frame {
        if self.pov.is_some() {
            let (f, up) = self.pov_frame;
            let z = -f;
            return crate::camfx::Frame { x: up.cross(z), y: up, z, pos: self.position };
        }
        let z = Vec3::new(self.yaw.sin() * self.pitch.cos(), -self.pitch.sin(), self.yaw.cos() * self.pitch.cos());
        let x0 = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
        let y0 = z.cross(x0);
        let (s, c) = self.roll.sin_cos();
        crate::camfx::Frame { x: x0 * c + y0 * s, y: y0 * c - x0 * s, z, pos: self.position }
    }

    /// Camera effects on the tracked matrix after the camera's step (FUN_00518DD8 at 0x5168FC). The change stays in
    /// the camera's state (the next step smooths from it). The view shows it unless the collision pulled the
    /// camera in this step (+0x7C: the +0x40 matrix, computed before the effects, is the rendered one).
    pub fn apply_fx(&mut self, fx: &mut crate::camfx::CamFx, car: Vec3, rand: &mut crate::sound::GameRand) {
        let mut f = self.frame();
        fx.apply(&mut f, car, rand);
        self.position = f.pos;
        if self.pov.is_some() {
            self.pov_frame = ((-f.z).normalize_or_zero(), f.y.normalize_or_zero());
        } else {
            self.pitch = (-f.z.y).clamp(-1.0, 1.0).asin();
            self.yaw = f.z.x.atan2(f.z.z);
            self.roll = f.x.y.atan2(f.y.y);
        }
        if !self.hit {
            self.render_position = self.position;
            self.view = Some((-f.z, f.y));
        }
    }

    /// The rendered up vector.
    pub fn up(&self) -> Vec3 {
        if self.pov.is_some() {
            return self.pov_frame.1;
        }
        self.view.map(|v| v.1).unwrap_or_else(|| self.frame().y)
    }

    /// The camera's view direction (−z of the pitch/yaw frame).
    pub fn forward(&self) -> Vec3 {
        if self.pov.is_some() {
            return self.pov_frame.0;
        }
        if let Some((f, _)) = self.view {
            return f;
        }
        let z = Vec3::new(self.yaw.sin() * self.pitch.cos(), -self.pitch.sin(), self.yaw.cos() * self.pitch.cos());
        -z
    }

    /// (projection, view, eye position)
    pub fn matrices(&self, aspect: f32) -> (Mat4, Mat4, Vec3) {
        self.matrices_at(aspect, self.render_position, self.forward())
    }

    /// The camera matrices at an explicit position and direction (render interpolation).
    pub fn matrices_at(&self, aspect: f32, position: Vec3, forward: Vec3) -> (Mat4, Mat4, Vec3) {
        self.matrices_with_up(aspect, position, forward, self.up())
    }

    /// The camera's FOV (degrees), near and far (+0x88..+0x90) as the projection uses them.
    pub fn lens(&self) -> (f32, f32, f32) {
        let near = if self.pov.is_some() { POV_NEAR } else { self.tune.camera_near };
        (self.fov, near, self.tune.camera_far * crate::settings::draw_distance())
    }

    /// The camera matrices of the transition from `old` to this camera at the elapsed fraction `t` (mode 3), for the
    /// blended view (position, forward, up): FUN_0031F508 (0x31F794..0x31F7E0) lerps the FOV, near and far
    /// (+0x88..+0x90) by the eased fraction and gives them to the projection (FUN_005311F0).
    pub fn matrices_blended(&self, old: &ChaseCamera, t: f32, aspect: f32, view: (Vec3, Vec3, Vec3)) -> (Mat4, Mat4, Vec3) {
        let e = (1.0 - (t.clamp(0.0, 1.0) * std::f32::consts::PI).cos()) * 0.5;
        let (a, b) = (old.lens(), self.lens());
        let at = |a: f32, b: f32| a + (b - a) * e;
        (perspective_rh(at(a.0, b.0).to_radians(), aspect, at(a.1, b.1), at(a.2, b.2)), look_to_rh(view.0, view.1, view.2), view.0)
    }

    /// The camera matrices for an explicit view frame (the transition camera).
    pub fn matrices_with_up(&self, aspect: f32, position: Vec3, forward: Vec3, up: Vec3) -> (Mat4, Mat4, Vec3) {
        // The camera's near / far (+0x8C / +0x90) go to the projection (FUN_0031EE38 → FUN_005311F0).
        let near = if self.pov.is_some() { POV_NEAR } else { self.tune.camera_near };
        // Settings `draw_distance` scales the far plane (PC-03; 1 = the tune's value).
        (perspective_rh(self.fov.to_radians(), aspect, near, self.tune.camera_far * crate::settings::draw_distance()), look_to_rh(position, forward, up), position)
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
    fn the_xz_approach_rate_takes_rev_app_xz_in_reverse_and_max_with_a_goal_yaw() {
        let tune = ChaseTune { app_inc: 1.0e6, app_dec: 1.0e6, ..ChaseTune::default() };
        assert_eq!(tune.rev_app_xz, 20.0);
        let mut cam = ChaseCamera::new(tune.clone(), 0.0);
        let fwd = CameraInput { pose: Mat4::IDENTITY, aero_scale: 1.0, model_offset_y: 0.605, ..Default::default() };
        cam.update(&fwd, 1.0 / 60.0);
        assert_eq!(cam.rate_xz, tune.max_app_xz); // speed 0: u = 0
        let back = CameraInput { reverse: true, ..fwd.clone() };
        cam.update(&back, 1.0 / 60.0);
        assert_eq!(cam.rate_xz, 20.0);
        // ReverseOn −1 (turned) keeps the yaw rule: MaxAppXZPos.
        cam.turned = true;
        cam.update(&back, 1.0 / 60.0);
        assert_eq!(cam.rate_xz, tune.max_app_xz);
    }

    #[test]
    fn a_sunk_car_keeps_the_look_at_above_the_surface() {
        let t = ChaseTune::default();
        let look = |fluid| {
            let mut cam = ChaseCamera::new(t.clone(), 0.0);
            cam.update(&CameraInput { pose: Mat4::IDENTITY, aero_scale: 1.0, model_offset_y: 0.605, fluid, ..Default::default() }, 1.0 / 60.0);
            cam.target.y
        };
        let dry = look(None);
        assert_eq!(look(Some(dry - 0.5)), dry);
        assert!((look(Some(dry + 2.0)) - (dry + 2.0 + t.collide_height)).abs() < 1e-4);
    }

    #[test]
    fn collision_pulls_the_rendered_camera_in_and_eases_back_out() {
        let mut cam = ChaseCamera::new(ChaseTune::default(), 0.0);
        let input = CameraInput { pose: Mat4::IDENTITY, aero_scale: 1.0, model_offset_y: 0.605, ..Default::default() };
        cam.update(&input, 1.0 / 60.0);
        let full = (cam.position - cam.target).length();
        // A wall halfway: the rendered distance eases toward half at 0.3 per frame.
        let wall = |_o: Vec3, m: Vec3, _r: f32, _s: bool| Some((0.5, -m.normalize()));
        cam.collide(Some(&CameraProbe { sphere: &|_, _, _| None, sweep: &wall, sides: &|_, _, _| [None; 4] }), 1.0 / 60.0);
        let d1 = (cam.render_position - cam.target).length();
        assert!((d1 - (full - 0.3 * (full - 0.5 * full))).abs() < 1e-3, "{d1}");
        for _ in 0..60 {
            cam.collide(Some(&CameraProbe { sphere: &|_, _, _| None, sweep: &wall, sides: &|_, _, _| [None; 4] }), 1.0 / 60.0);
        }
        assert!(((cam.render_position - cam.target).length() - 0.5 * full).abs() < 1e-3);
        // Clear: it moves back out at MinAppXZPos (2.4 m/s).
        let clear = |_o: Vec3, _m: Vec3, _r: f32, _s: bool| None;
        cam.collide(Some(&CameraProbe { sphere: &|_, _, _| None, sweep: &clear, sides: &|_, _, _| [None; 4] }), 1.0 / 60.0);
        let d2 = (cam.render_position - cam.target).length();
        assert!((d2 - (0.5 * full + 2.4 / 60.0)).abs() < 1e-3, "{d2}");
    }
}

/// The goal probe's turn (FUN_00592320's end) for a hit of normal `n` and push `push` at reach `reach`: about up by twice
/// atan(push · n along `axis` / reach), kept to ±45°, after −½ · atan(push · n.y / reach) about `axis` (up × the view's
/// back).
fn goal_probe_turn(n: Vec3, push: f32, reach: f32, axis: Vec3) -> glam::Quat {
    use std::f32::consts::FRAC_PI_4;
    let lift = (push * n.y).atan2(reach) * 0.5;
    let yaw = ((push * n.dot(axis)).atan2(reach) * 2.0).clamp(-FRAC_PI_4, FRAC_PI_4);
    let about = axis.try_normalize().map_or(glam::Quat::IDENTITY, |a| glam::Quat::from_axis_angle(a, -lift));
    glam::Quat::from_rotation_y(yaw) * about
}

/// A camera transition: the old camera, the time left and the total time.
pub type Blend = Option<(ChaseCamera, f32, f32)>;

/// FUN_0031F0D8(time, manager, `next`, mode 3): blends from `view` to `next` over `time`, or cuts with none. While a
/// transition runs it only sets the manager's time (+0x14, the fraction's denominator) and tells the transition
/// (FUN_00320050): `next` is kept as the pending camera, which the end of the transition cuts to; but when the pending
/// camera is the one being left, the transition turns round (FUN_00320278), and when it is the target nothing changes.
/// Returns whether `next` became the view.
pub fn switch(view: &mut ChaseCamera, blend: &mut Blend, pending: &mut Option<ChaseCamera>, next: ChaseCamera, time: f32) -> bool {
    if time <= 0.0 {
        *view = next;
        *blend = None;
        *pending = None;
        return true;
    }
    let Some((old, left, total)) = blend else {
        *blend = Some((std::mem::replace(view, next), time, time));
        *pending = None;
        return true;
    };
    // +0xAC, the eased fraction of the last update.
    let t = (1.0 - *left / *total * old.tune.blend_goal).clamp(0.0, 1.0);
    let eased = (1.0 - (t * std::f32::consts::PI).cos()) * 0.5;
    *total = time;
    match pending.as_ref().map(|p| p.slot) {
        Some(p) if p == view.slot => {}
        Some(p) if p == old.slot => {
            std::mem::swap(view, old);
            *left = time * eased;
            *pending = None;
        }
        _ => *pending = Some(next),
    }
    false
}

/// The camera transition blend (FUN_0031F508; camera.md "Camera switching"): with `t` the elapsed fraction, eased by
/// the manager's mode, the two views' Euler angles (`zxy`; yaw and pitch for these roll-free cameras) are lerped with
/// ±π wrapping. Each camera's distance d to its tracked point (+0x70 → +0x24, the target matrix position: the car)
/// gives its pivot, the point d along its view ray (position − back axis · d); the pivots and distances are lerped
/// and the camera sits at pivot + back axis · distance (FUN_002412B8), so t = 0 and 1 give the two cameras exactly.
/// Views are (position, forward, tracked point). Returns (position, forward).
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
    let (da, db) = (from.0.distance(from.2), to.0.distance(to.2));
    let pivot_a = from.0 + from.1.try_normalize().unwrap_or(-Vec3::Z) * da;
    let pivot_b = to.0 + to.1.try_normalize().unwrap_or(-Vec3::Z) * db;
    let pivot = pivot_a.lerp(pivot_b, e);
    let d = da + (db - da) * e;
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
        // Cameras that look above the tracked point (as the chase cameras do) still start and end exactly.
        let car = pivot - Vec3::new(0.0, 1.5, 0.0);
        let (from, to) = ((from.0, from.1, car), (to.0, to.1, car));
        assert!((blend_views(from, to, 0.0, 3).0 - from.0).length() < 1e-4);
        assert!((blend_views(from, to, 1.0, 3).0 - to.0).length() < 1e-4);
    }

    #[test]
    fn pov_sits_at_the_offset_looking_down_the_car_and_is_pushed_up_out_of_geometry() {
        let t = Tune::parse("camPovCS {
  SSFov 50
  PitchRate 0.2
  Offset 0 1 -0.4
  CollideRadius 1
}
");
        let mut cam = ChaseCamera::pov(ChaseTune::from_tune(&t), PovTune::from_tune(&t));
        // A car at (10, 0, 5) turned 90° left: its forward (−z) is world −x, so Offset.z −0.4 is 0.4 m ahead.
        let pose = Mat4::from_rotation_translation(glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), Vec3::new(10.0, 0.0, 5.0));
        let car = CameraInput { pose, wheel_z: Some((-1.3, 1.3)), ..Default::default() };
        cam.update(&car, 1.0 / 60.0);
        assert!((cam.position - Vec3::new(9.6, 1.0, 5.0)).length() < 1e-4, "{:?}", cam.position);
        assert!((cam.forward() - Vec3::NEG_X).length() < 1e-4);
        assert_eq!(cam.fov, 50.0);
        // Offset.z is kept between the wheel mounts.
        let car2 = CameraInput { wheel_z: Some((-0.2, 1.3)), ..car.clone() };
        cam.update(&car2, 1.0 / 60.0);
        assert!((cam.position.x - 9.8).abs() < 1e-4);
        // Push-out: the normal's y is taken as |y|.
        cam.push_out(&|_, r| { assert_eq!(r, 1.0); Some((Vec3::new(0.0, -1.0, 0.0), 0.25)) });
        assert!((cam.position.y - 1.25).abs() < 1e-4);
        // The pitch target is 0 without the arcade hold, so a pitched car keeps the camera on the car's axes.
        let nose_down = Mat4::from_rotation_x(-0.2);
        cam.update(&CameraInput { pose: nose_down, ..Default::default() }, 1.0 / 60.0);
        assert!((cam.forward() - nose_down.transform_vector3(Vec3::NEG_Z)).length() < 1e-4);
    }

    #[test]
    fn pov_looking_back_uses_the_reverse_offset_and_faces_backwards() {
        let t = Tune::parse("camPovCS {
  Offset 0 1 -0.4
  ReverseOffset 0 1.01 0.75
}
");
        let mut cam = ChaseCamera::pov(ChaseTune::from_tune(&t), PovTune::from_tune(&t));
        cam.look_back = true;
        cam.update(&CameraInput { pose: Mat4::IDENTITY, wheel_z: Some((-1.3, 0.5)), ..Default::default() }, 1.0 / 60.0);
        // The wheel clamp applies to Offset only.
        assert!((cam.position - Vec3::new(0.0, 1.01, 0.75)).length() < 1e-4);
        assert!((cam.forward() - Vec3::Z).length() < 1e-4);
    }

    #[test]
    fn chase_tune_defaults_are_the_camtrackcs_constructor_values() {
        let t = ChaseTune::from_tune(&Tune::default());
        assert_eq!((t.blend_time, t.dist_scale, t.dist_min, t.dist_max), (0.33, 0.7, 5.0, 7.0));
        assert_eq!(t.offset, Vec3::new(0.0, 0.2, 6.0));
    }

    #[test]
    fn manual_yaw_turns_the_goal_about_the_look_at() {
        let t = Tune::parse("camTrackCS {
  ApproachOn 0
  HillLerp 0
  TrackTo 0 1.5 0
  Offset 0 0 6
}
");
        let car = CameraInput { pose: Mat4::IDENTITY, ..Default::default() };
        let mut cam = ChaseCamera::new(ChaseTune::from_tune(&t), 0.0);
        cam.update(&car, 1.0 / 60.0);
        let rel = cam.position - cam.target;
        cam.manual_yaw = std::f32::consts::FRAC_PI_2;
        cam.update(&car, 1.0 / 60.0);
        let turned = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * rel;
        assert!((cam.position - cam.target - turned).length() < 1e-3, "{:?} vs {:?}", cam.position - cam.target, turned);
    }

    #[test]
    fn plain_tracker_keeps_its_fov_and_distances_and_turned_faces_the_front() {
        let car = |speed| CameraInput { pose: Mat4::IDENTITY, speed, nitro_fov: 5.0, ..Default::default() };
        let mut cam = ChaseCamera::plain(crate::wipeout::tune(), crate::wipeout::START_RATES);
        cam.update(&car(0.0), 1.0 / 60.0);
        // No sense of speed: FOV 40 with no nitro term, at any speed.
        assert_eq!(cam.fov, 40.0);
        cam.update(&car(60.0), 1.0 / 60.0);
        assert_eq!((cam.fov, cam.far), (40.0, 8.0));
        // Snapped to the goal behind the car (+z) as it is, then within the far distance 8 of the look-at (0, 0.65, 0).
        let mut cam = ChaseCamera::plain(crate::wipeout::tune(), crate::wipeout::START_RATES);
        cam.update(&car(0.0), 1.0 / 60.0);
        assert!((cam.position - Vec3::new(0.0, 3.65, 7.5)).length() < 1e-4, "{:?}", cam.position);
        cam.update(&car(0.0), 1.0 / 60.0);
        assert!(0.0 < cam.position.z && (cam.position - Vec3::new(0.0, 0.65, 0.0)).length() <= 8.0 + 1e-4, "{:?}", cam.position);
        // ReverseOn −1: the goal turned by π about the look-at, in front of the car (−z).
        let mut cam = ChaseCamera::plain(crate::wipeout::tune(), crate::wipeout::START_RATES);
        cam.turned = true;
        cam.update(&car(0.0), 1.0 / 60.0);
        assert!(cam.position.z < 0.0, "{:?}", cam.position);
        assert_eq!(cam.manual_yaw, std::f32::consts::PI);
    }
}

#[cfg(test)]
mod switch_tests {
    use super::*;

    fn cam(slot: u8) -> ChaseCamera {
        let mut c = ChaseCamera::new(ChaseTune::default(), 0.0);
        c.slot = Some(slot);
        c
    }

    /// FUN_0031F0D8 / FUN_00320050: a switch during a transition waits for its end; asked for the camera being left
    /// twice, the transition turns round.
    #[test]
    fn a_switch_during_a_transition_is_pending() {
        let (mut view, mut blend, mut pending) = (cam(1), None, None);
        assert!(switch(&mut view, &mut blend, &mut pending, cam(2), 1.2));
        assert_eq!((view.slot, blend.as_ref().map(|b| (b.0.slot, b.1, b.2))), (Some(2), Some((Some(1), 1.2, 1.2))));
        blend.as_mut().unwrap().1 = 0.3;
        // The manager's time is the new switch's, the time left stays.
        assert!(!switch(&mut view, &mut blend, &mut pending, cam(SLOT_WIPEOUT), 0.5));
        assert_eq!((view.slot, pending.as_ref().unwrap().slot), (Some(2), Some(SLOT_WIPEOUT)));
        assert_eq!(blend.as_ref().map(|b| (b.1, b.2)), Some((0.3, 0.5)));
        // Back to the camera being left: pending first, then turned round with the eased fraction's time.
        blend.as_mut().unwrap().1 = 0.25;
        switch(&mut view, &mut blend, &mut pending, cam(1), 1.0);
        assert_eq!(pending.as_ref().unwrap().slot, Some(1));
        blend.as_mut().unwrap().1 = 0.25;
        switch(&mut view, &mut blend, &mut pending, cam(1), 1.0);
        let (old, left, total) = blend.as_ref().unwrap();
        assert_eq!((view.slot, old.slot, *total), (Some(1), Some(2), 1.0));
        assert!((left - 0.8535534).abs() < 1e-5 && pending.is_none(), "{left}");
        // No time: a cut.
        assert!(switch(&mut view, &mut blend, &mut pending, cam(3), 0.0));
        assert!(view.slot == Some(3) && blend.is_none());
    }

    /// The post-load's rates, and what a tracker keeps over a switch: the wipeout camera's yaw too.
    #[test]
    fn a_tracker_keeps_its_state() {
        let t = ChaseTune { max_app_xz: 7.0, max_app_y: 5.0, ..ChaseTune::default() };
        let mut a = ChaseCamera::new(t.clone(), 0.0);
        assert_eq!((a.rate_xz, a.rate_y), (7.0, 5.0));
        (a.rate_xz, a.hill, a.manual_yaw, a.hill_add) = (3.0, 0.1, std::f32::consts::PI, (0.2, 0.3));
        let mut b = ChaseCamera::new(t.clone(), 0.0);
        b.resume(&a.state());
        assert_eq!((b.rate_xz, b.hill, b.manual_yaw, b.hill_add), (3.0, 0.1, 0.0, (0.0, 0.0)));
        b.slot = Some(SLOT_WIPEOUT);
        b.resume(&a.state());
        assert_eq!(b.manual_yaw, std::f32::consts::PI);
    }

    /// The goal probe: half the lift angle about the view's side axis, twice the sideways angle about up, ±45°.
    #[test]
    fn the_pause_camera_turns_zooms_and_stops_at_an_obstacle() {
        let mut cam = ChaseCamera::pause(ChaseTune { offset: Vec3::new(0.0, 1.0, 5.8), track_to: Vec3::new(0.0, 0.6, 0.0), collide_min_dist: 4.0, min_app_xz: 2.4, hill_lerp: 0.0, ..ChaseTune::default() });
        cam.activate();
        let car = CameraInput { aero_scale: 1.0, ..Default::default() };
        cam.update(&car, 1.0 / 60.0);
        let start = cam.position;
        for _ in 0..30 {
            cam.free_look(1.0, 1.0, 1.0, 1.0 / 60.0);
        }
        assert!((cam.manual_yaw - 1.0).abs() < 1e-4 && (cam.manual_pitch - 0.625).abs() < 1e-4);
        cam.update(&car, 1.0 / 60.0);
        assert!((cam.fov - 45.0).abs() < 1e-3, "{}", cam.fov);
        // It stays at its distance from the look-at.
        assert!((cam.position.distance(cam.target) - start.distance(cam.target)).abs() < 1e-3);
        for _ in 0..600 {
            cam.free_look(0.0, 1.0, 1.0, 1.0 / 60.0);
        }
        assert!((cam.manual_pitch - 0.4 * std::f32::consts::PI).abs() < 1e-5 && cam.manual_zoom == 10.0);
        // A near hit blocks the way its normal faces away from, and the zoom.
        let dir = (cam.position - cam.target).normalize();
        let side = Vec3::Y.cross(dir).normalize();
        let n = (-dir - side * 0.5).normalize();
        let wall = move |_: Vec3, _: Vec3, _: f32, _: bool| Some((0.1, n));
        cam.collide(Some(&CameraProbe { sphere: &|_, _, _| None, sweep: &wall, sides: &|_, _, _| [None; 4] }), 1.0 / 60.0);
        assert_eq!(cam.sides & (8 | 0x10 | SIDE_NEAR), 8 | SIDE_NEAR);
        let yaw = cam.manual_yaw;
        cam.free_look(-1.0, 0.0, -1.0, 1.0 / 60.0);
        assert!(cam.manual_yaw == yaw && cam.manual_zoom == 10.0);
        cam.free_look(1.0, 0.0, 0.0, 1.0 / 60.0);
        assert!(yaw < cam.manual_yaw);
    }

    #[test]
    fn the_reverse_and_ability_cameras_are_plain_trackers() {
        let t = Tune::parse("camTrackCS {\n  CameraFOV 50.0\n  MaxDist 8.0\n  MinDist 7.0\n  ApproachOn 0\n}\n");
        let input = CameraInput { speed: 60.0, ..Default::default() };
        for (mut cam, slot, collide) in [(ChaseCamera::reverse(&t), SLOT_REVERSE, 1), (ChaseCamera::ability(&t, true), SLOT_ABILITY, 0)] {
            // At any speed the file's FOV and distances: no sense-of-speed slot.
            cam.update_with(&input, None, 1.0 / 60.0);
            assert_eq!((cam.fov, cam.far, cam.slot), (50.0, 8.0, Some(slot)));
            assert_eq!((cam.tune.collide_type, cam.tune.collide_min_dist), (collide, 0.0));
        }
    }

    #[test]
    fn a_transition_eases_the_lens() {
        let lens = |fov: f32, far: f32| {
            let mut c = ChaseCamera::new(ChaseTune { camera_far: far, ..Default::default() }, 0.0);
            c.fov = fov;
            c
        };
        let (old, new) = (lens(40.0, 1600.0), lens(50.0, 1600.0));
        let fov = |t: f32| {
            let (proj, ..) = new.matrices_blended(&old, t, 4.0 / 3.0, (Vec3::ZERO, -Vec3::Z, Vec3::Y));
            (2.0 * (1.0 / proj.y_axis.y).atan()).to_degrees()
        };
        // A quarter of the way the cosine ease is at 0.1464.
        for (t, want) in [(0.0, 40.0), (0.25, 41.464), (0.5, 45.0), (1.0, 50.0)] {
            assert!((fov(t) - want).abs() < 1e-2, "{t}: {}", fov(t));
        }
    }

    #[test]
    fn the_look_back_views_pan() {
        let mut rev = ChaseCamera::new(ChaseTune::default(), 0.0);
        rev.slot = Some(SLOT_REVERSE);
        rev.pan([true, true, true, false], 0.1);
        assert!((rev.manual_yaw + 0.2).abs() < 1e-6 && (rev.manual_pitch - 0.125).abs() < 1e-6);
        rev.pan([false, true, false, true], 1.0);
        assert!((rev.manual_yaw - 1.8).abs() < 1e-6 && rev.manual_pitch == 0.0);
        let mut pov = ChaseCamera::pov(ChaseTune::default(), PovTune::from_tune(&Tune::default()));
        pov.look_back = true;
        pov.pan([true, false, true, false], 0.1);
        assert!((pov.pov_yaw - 0.2).abs() < 1e-6 && pov.manual_pitch == 0.0);
        pov.look_back = false;
        pov.pan([true, false, false, false], 0.1);
        assert_eq!(pov.pov_yaw, 0.0);
    }

    #[test]
    fn the_goal_probe_turns_the_goal() {
        // The camera 5 m behind the look-at (+z), the side axis up × back = +x.
        let back = Vec3::Z * 5.0;
        let q = goal_probe_turn(Vec3::Y, 0.5, 0.5, Vec3::X);
        let up = q * back;
        assert!((up - 5.0 * Vec3::new(0.0, (45f32.to_radians() * 0.5).sin(), (45f32.to_radians() * 0.5).cos())).length() < 1e-4, "{up:?}");
        let side = goal_probe_turn(Vec3::X, 0.1, 1.0, Vec3::X) * back;
        let a = 2.0 * 0.1f32.atan();
        assert!((side - 5.0 * Vec3::new(a.sin(), 0.0, a.cos())).length() < 1e-4, "{side:?}");
        let far = goal_probe_turn(-Vec3::X, 2.0, 1.0, Vec3::X) * back;
        assert!((far.x + 5.0 * 45f32.to_radians().sin()).abs() < 1e-4, "{far:?}");
    }

    /// IgnoreTimeWarp: in slow motion the smoothing takes the real time, so one slowed step at warp 1/4 is four.
    #[test]
    fn an_unwarped_camera_smooths_in_real_time() {
        let run = |unwarped: bool, warp: f32| {
            let mut c = ChaseCamera::new(ChaseTune { app_inc: 0.0, app_dec: 0.0, collide_height: 0.0, dist_min: 0.0, dist_max: 100.0, ..ChaseTune::default() }, 0.0);
            c.unwarped = unwarped;
            let at = |x: f32| CameraInput { pose: Mat4::from_translation(Vec3::X * x), ..Default::default() };
            c.update(&at(0.0), 1.0 / 60.0);
            c.warp = warp;
            c.update(&at(3.0), 1.0 / 60.0);
            c.position.x
        };
        assert_eq!(run(true, 1.0), run(false, 1.0));
        // Four frames a quarter of a step long against four whole ones.
        let (slow, real) = (run(false, 0.25), run(true, 0.25));
        assert!(0.0 < slow && slow * 3.0 < real && real <= 3.0, "{slow} {real}");
    }
}

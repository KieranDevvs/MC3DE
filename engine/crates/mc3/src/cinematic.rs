//! The player's cinematic camera (player +0x4C, docs/formats/camera.md "Cinematic camera"): a camTrackCS subclass
//! (constructor FUN_00520C10, vtable 0x634D08) loaded from `tune/camera/<car>_cinematic.camtrackcs`, with 13 view
//! records (FUN_005216A8 / FUN_00520A20) whose fields the set-up FUN_005213A8 copies over the camera, and the
//! triggers FUN_00517808 (the end of the player's look-back handler FUN_00515C80).

use crate::camera::ChaseTune;
use glam::Vec3;
use mc3_assets::tune::Tune;

/// The view names (FUN_005216A8's strings 0x66FCC4..; note AirRide's record is registered before Hydraulics').
pub const VIEW_NAMES: [&str; 13] =
    ["Tuck", "Wheelie", "Nosie", "Side", "Burnout", "Air", "Turn", "Reverse", "Hydraulics", "AirRide", "Finish", "Results", "Over"];

pub const TUCK: i32 = 0;
pub const WHEELIE: i32 = 1;
pub const NOSIE: i32 = 2;
pub const SIDE: i32 = 3;
pub const BURNOUT: i32 = 4;
pub const AIR: i32 = 5;
pub const TURN: i32 = 6;
pub const REVERSE: i32 = 7;
pub const HYDRAULICS: i32 = 8;
pub const AIR_RIDE: i32 = 9;
pub const FINISH: i32 = 10;
pub const RESULTS: i32 = 11;
pub const OVER: i32 = 12;

/// One 0x50-byte view record (+0x2A4 + 0x50·k; defaults FUN_00520920, fields FUN_00520A20). +0x00 (−1) and
/// +0x04 `BlendTime` have no reader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewRecord {
    pub blend_time: f32,  // +0x04 BlendTime (no reader)
    pub track_to: Vec3,   // +0x08 TrackTo → camera +0xA0
    pub offset: Vec3,     // +0x14 Offset → +0x164
    pub app_x_rot: f32,   // +0x20 AppXRot → +0xB8
    pub rev_app_xz: f32,  // +0x24 RevAppXZPos → +0x188 (the XZ approach rate in reverse gear)
    pub min_app_xz: f32,  // +0x28 MinAppXZPos → +0x18C
    pub max_app_xz: f32,  // +0x2C MaxAppXZPos → +0x190
    pub min_app_y: f32,   // +0x30 MinAppYPos → +0x194
    pub max_app_y: f32,   // +0x34 MaxAppYPos → +0x198
    pub min_fov: f32,     // +0x38 MinFOV → +0x278
    pub max_fov: f32,     // +0x3C MaxFOV → +0x27C
    pub dist_scale: f32,  // +0x40 DistScale → +0x280
    pub dist_min: f32,    // +0x44 DistMin → +0x284
    pub dist_max: f32,    // +0x48 DistMax → +0x288
}

impl Default for ViewRecord {
    /// FUN_00520920.
    fn default() -> Self {
        ViewRecord {
            blend_time: 0.7,
            track_to: Vec3::new(0.0, 1.0, 0.5),
            offset: Vec3::new(0.0, 0.0, 2.0),
            app_x_rot: 10.0,
            rev_app_xz: 10.0,
            min_app_xz: 4.0,
            max_app_xz: 9.0,
            min_app_y: 10.0,
            max_app_y: 10.0,
            min_fov: 40.0,
            max_fov: 60.0,
            dist_scale: 0.8,
            dist_min: 2.0,
            dist_max: 5.0,
        }
    }
}

impl ViewRecord {
    /// View k as FUN_00520C10 leaves it (the record defaults with its per-view overrides). Several views set
    /// DistMin / DistMax to |Offset| ∓ 1.
    pub fn constructed(k: usize) -> ViewRecord {
        let d = ViewRecord::default();
        let around = |r: ViewRecord| {
            let l = r.offset.length();
            ViewRecord { dist_min: l - 1.0, dist_max: l + 1.0, ..r }
        };
        let zero_xz = |r: ViewRecord| ViewRecord { rev_app_xz: 0.0, min_app_xz: 0.0, max_app_xz: 0.0, ..r };
        let v = |t: [f32; 3], o: [f32; 3]| ViewRecord { track_to: Vec3::from(t), offset: Vec3::from(o), ..d };
        match k {
            0 => ViewRecord { dist_min: 0.5, dist_max: 0.7, ..v([0.0, 1.1, 0.0], [0.0, 0.1, 0.5]) },
            1 => ViewRecord { dist_min: 1.2, dist_max: 1.3, ..v([0.0, 1.2, 0.0], [0.0, 0.16, 0.5]) },
            2 => ViewRecord { min_app_xz: 6.0, max_app_xz: 8.0, dist_min: 6.0, dist_max: 7.0, ..v([0.0, 1.0, 0.0], [2.0, 1.0, -6.0]) },
            3 => ViewRecord { dist_min: 4.0, dist_max: 9.0, ..v([0.0, 1.0, 0.0], [0.0, 3.0, 7.3]) },
            4 => zero_xz(around(v([0.0, 1.0, 0.0], [2.5, 1.5, 8.15]))),
            5 => ViewRecord { dist_min: 6.0, dist_max: 8.0, ..v([0.0, 1.0, 0.0], [3.0, 5.0, 5.0]) },
            // TrackTo.x is DAT_0066FC8C = −0.0.
            6 => ViewRecord { dist_min: 0.8, dist_max: 1.0, ..v([-0.0, 1.0, 0.0], [-0.27, 0.2, 0.9]) },
            7 => zero_xz(around(v([0.0, 1.0, 0.0], [0.0, 2.5, 8.0]))),
            8 => ViewRecord { min_app_y: 1.0, max_app_y: 10.0, dist_min: 6.0, dist_max: 8.0, ..v([0.0, 1.0, 0.0], [0.0, 1.5, 7.0]) },
            9 => ViewRecord { app_x_rot: 0.01, min_app_y: 0.0, max_app_y: 5.0, dist_min: 4.0, dist_max: 6.0, ..v([0.0, 1.1, 0.5], [3.5, -0.5, 5.0]) },
            10 => ViewRecord { blend_time: 0.2, ..zero_xz(around(v([0.0, 1.0, 0.0], [0.0, 2.5, 8.0]))) },
            11 => ViewRecord { blend_time: 0.0, ..zero_xz(around(v([0.0, 1.2, 0.0], [0.0, 0.4, 5.0]))) },
            12 => ViewRecord { blend_time: 0.0, ..around(v([0.0, 1.5, 0.0], [0.0, 1.0, 6.0])) },
            _ => d,
        }
    }

    /// FUN_00520A20: the view's block `<name> { ... }` in the tune; fields it lacks keep `base`.
    pub fn from_tune(t: &Tune, name: &str, base: ViewRecord) -> ViewRecord {
        let f = |k: &str, v: f32| t.f32(&format!("{name}.{k}"), v);
        ViewRecord {
            blend_time: f("BlendTime", base.blend_time),
            track_to: t.vec3(&format!("{name}.TrackTo"), base.track_to),
            offset: t.vec3(&format!("{name}.Offset"), base.offset),
            app_x_rot: f("AppXRot", base.app_x_rot),
            rev_app_xz: f("RevAppXZPos", base.rev_app_xz),
            min_app_xz: f("MinAppXZPos", base.min_app_xz),
            max_app_xz: f("MaxAppXZPos", base.max_app_xz),
            min_app_y: f("MinAppYPos", base.min_app_y),
            max_app_y: f("MaxAppYPos", base.max_app_y),
            min_fov: f("MinFOV", base.min_fov),
            max_fov: f("MaxFOV", base.max_fov),
            dist_scale: f("DistScale", base.dist_scale),
            dist_min: f("DistMin", base.dist_min),
            dist_max: f("DistMax", base.dist_max),
        }
    }
}

/// The car values FUN_005213A8 reads while setting a view up.
#[derive(Clone, Copy, Debug, Default)]
pub struct SetupInput {
    /// (car +0x68 → +0xC) body angular velocity · (0, 1, 0): the yaw rate.
    pub yaw_rate: f32,
    /// car +0x6C: the steer input (the game's sign).
    pub steer: f32,
    /// car +0xD4 (the free drivetrain) with wheels (+0x14 > 0): its first wheel's static mount z (+0x18 → +0xF8).
    pub free_wheel_z: Option<f32>,
}

/// The cinematic camera's own state: its tune (camera fields as the set-up leaves them), the 13 view records, the
/// enable bytes +0x6B4.. and the current view +0x2A0 (−1 none), plus the yaw +0x1DC → +0x14 the race-end views set.
#[derive(Clone, Debug)]
pub struct Cinematic {
    pub tune: ChaseTune,
    pub views: [ViewRecord; 13],
    pub enabled: [bool; 13],
    pub view: i32,
    pub yaw: f32,
    /// The camera's last back axis (its +0x10 matrix's z row) while it was the view, for Results' relative yaw.
    pub last_z: Option<Vec3>,
}

impl Cinematic {
    /// FUN_00514668 loads `<car>_cinematic.camtrackcs` into the object FUN_00520C10 built (15 cars ship one). With no
    /// file, FUN_00590FD0 → FUN_0055F3D8 reads nothing (FUN_0055F9F8 fails to open it) and still runs the post-load
    /// vt+0x18 (FUN_0051C710, which only fills SSDistMin / Max when 0), so the constructor's values stand.
    pub fn from_tune(t: Option<&Tune>) -> Cinematic {
        let empty = Tune::default();
        let t = t.unwrap_or(&empty);
        let views = std::array::from_fn(|k| ViewRecord::from_tune(t, VIEW_NAMES[k], ViewRecord::constructed(k)));
        Cinematic { tune: cinematic_tune(t), views, enabled: [true; 13], view: -1, yaw: 0.0, last_z: None }
    }

    /// FUN_00521330 (activation): FUN_0051C770 and every enable byte set.
    pub fn activate(&mut self) {
        self.enabled = [true; 13];
    }

    /// FUN_005213A8(scale, cam, k): false when k is the current view or (k ≥ 0) its enable byte is clear; k = −1 ends
    /// the view. Otherwise the record is copied over the camera (TrackTo, Offset, AppXRot, the approach rates, FOV,
    /// DistScale and the distances) with MinSpeed / MaxSpeed 2 / 10 for Hydraulics, else 10 / 25. The side s is the
    /// yaw rate, −steer for Side and Over, +steer for Burnout and AirRide, and s > 0 mirrors TrackTo.x and Offset.x;
    /// Tuck, Wheelie and Turn scale Offset and DistMin / Max by `scale`; Burnout takes TrackTo.z from the free
    /// drivetrain's first wheel. The caller snaps the camera (+0xD4 = 1).
    pub fn set_view(&mut self, scale: f32, k: i32, car: &SetupInput) -> bool {
        if k == self.view || (0 <= k && !self.enabled.get(k as usize).copied().unwrap_or(false)) {
            return false;
        }
        if k < 0 {
            self.view = k;
            return true;
        }
        let r = self.views[k as usize];
        let (mut track_to, mut offset, mut dist_min, mut dist_max) = (r.track_to, r.offset, r.dist_min, r.dist_max);
        let mut side = car.yaw_rate;
        match k {
            TUCK | WHEELIE | TURN => {
                dist_max *= scale;
                dist_min *= scale;
                offset *= scale;
            }
            SIDE | OVER => side = -car.steer,
            BURNOUT | AIR_RIDE => side = car.steer,
            _ => {}
        }
        let t = &mut self.tune;
        (t.min_speed, t.max_speed) = if k == HYDRAULICS { (2.0, 10.0) } else { (10.0, 25.0) };
        if k == BURNOUT {
            if let Some(z) = car.free_wheel_z {
                track_to.z = z;
            }
        }
        if 0.0 < side {
            track_to.x = -track_to.x;
            offset.x = -offset.x;
        }
        t.track_to = track_to;
        t.offset = offset;
        t.dist_min = dist_min;
        t.dist_max = dist_max;
        t.app_x_rot = r.app_x_rot;
        t.rev_app_xz = r.rev_app_xz;
        t.min_app_xz = r.min_app_xz;
        t.max_app_xz = r.max_app_xz;
        t.min_app_y = r.min_app_y;
        t.max_app_y = r.max_app_y;
        t.fov_min = r.min_fov;
        t.fov_max = r.max_fov;
        t.dist_scale = r.dist_scale;
        self.view = k;
        true
    }
}

/// The cinematic camera's tune: the file's fields over FUN_00520C10's constructor values (BlendTime 0.7, MinAppXZPos
/// 3.5, MaxAppXZPos 9.5, MinSpeed 10, MaxSpeed 25, SSFov 40 / 60, SSDistScale 0.8, SSDistMin / Max 2 / 5), the rest
/// camTrackCS's (FUN_0051C580).
pub fn cinematic_tune(t: &Tune) -> ChaseTune {
    let mut c = ChaseTune::from_tune(t);
    let or = |key: &str, field: &mut f32, v: f32| {
        if t.get(key).is_none() {
            *field = v;
        }
    };
    or("BlendTime", &mut c.blend_time, 0.7);
    or("MinAppXZPos", &mut c.min_app_xz, 3.5);
    or("MaxAppXZPos", &mut c.max_app_xz, 9.5);
    or("MinSpeed", &mut c.min_speed, 10.0);
    or("MaxSpeed", &mut c.max_speed, 25.0);
    or("SSFovMin", &mut c.fov_min, 40.0);
    or("SSFovMax", &mut c.fov_max, 60.0);
    or("SSDistScale", &mut c.dist_scale, 0.8);
    or("SSDistMin", &mut c.dist_min, 2.0);
    or("SSDistMax", &mut c.dist_max, 5.0);
    c
}

/// What FUN_00517808 reads from the player's controller and car (player +0 → +0x14: the vehicle owner, whose +0 is
/// the player controller C, +4 the car, +0x28 the arcade controller V).
#[derive(Clone, Copy, Debug, Default)]
pub struct TriggerInput {
    /// FUN_002C31D8: the owner's pack type (+0x4C → +8 → +0x3814) is 2, a two-wheeler. Bikes do not load in the port
    /// (F-19), so this is false and the bike views (Tuck, Nosie, Turn, Reverse) never start.
    pub bike: bool,
    /// car +0xB0: speed.
    pub speed: f32,
    /// aero (car +8) +0x14 == +0x20 (bikes only; fields unresolved).
    pub tuck: bool,
    /// C +0x10 brake, C +0x14 handbrake, C +0x20 / +0x24 stick y / x.
    pub brake: f32,
    pub handbrake: f32,
    pub stick_y: f32,
    pub stick_x: f32,
    /// V +0x10 (s16) and V +0x12 (s16, the lean state).
    pub v10: i32,
    pub lean: i32,
    /// The wheels car +0xD8 (W0) and +0xDC (W1) in contact (+0x171).
    pub w0_down: bool,
    pub w1_down: bool,
    /// car +0x150: the burnout amount.
    pub burnout: f32,
    /// car +0x18C (the hydraulics) → +0x10 on; car +0x188 (the air suspension) → (+0x0C usable, +0x0D on).
    pub hydraulics: Option<bool>,
    pub air_ride: Option<(bool, bool)>,
    /// Press edges of actions 22 / 23 (CAM_PAN_LEFT / RIGHT) and 11 (CAM_UP); CAM_UP held (FUN_0050B2A0).
    pub pan_press: bool,
    pub cam_up_press: bool,
    pub cam_up_held: bool,
    /// car vt+0x38: the airtime.
    pub airtime: f32,
    /// Air's start probes clear: the radius-2 sphere at the car matrix position and the segment from its centre
    /// (position + up/2) to centre + 2·(v − (0, 2.5, 0)) (collision vt+0x68 / vt+0x60).
    pub air_clear: bool,
    /// Air's end probe: the segment from the centre to centre + v − (0, 1, 0) hits.
    pub air_end_hit: bool,
    /// The transmission's gear (car +0x14 → +0x14) is 0 (reverse); car +0x78 the handbrake input.
    pub reverse_gear: bool,
    pub car_handbrake: f32,
}

/// FUN_00517808's racing triggers, in its order: the first view whose condition holds (the start may still be refused
/// by its enable byte or by being the current view).
pub fn race_trigger(i: &TriggerInput) -> Option<i32> {
    let fast = 10.0 < i.speed;
    if i.bike && i.tuck && i.brake == 0.0 && fast {
        return Some(TUCK);
    }
    if 0 < i.v10 && !i.w0_down && fast {
        return Some(WHEELIE);
    }
    if i.bike && i.v10 < 0 && !i.w1_down && fast {
        return Some(NOSIE);
    }
    if 0.0 < i.handbrake && 0.5 < i.burnout {
        return Some(BURNOUT);
    }
    if i.hydraulics == Some(true) && i.pan_press {
        return Some(HYDRAULICS);
    }
    if i.air_ride.is_some_and(|(usable, on)| usable && on) {
        return Some(AIR_RIDE);
    }
    if !i.bike && i.lean != 0 {
        return Some(SIDE);
    }
    if i.bike && 0.75 < i.stick_x.abs() && fast {
        return Some(TURN);
    }
    if 0.1 < i.airtime {
        return i.air_clear.then_some(AIR);
    }
    (i.bike && i.reverse_gear && i.car_handbrake != 0.0 && fast).then_some(REVERSE)
}

/// FUN_00517808's end checks for the current view: (end it with FUN_005157A8(…, 0, −1), clear AirRide's enable
/// byte). Views −1 and 10..12 never end here.
pub fn view_end(view: i32, i: &TriggerInput) -> (bool, bool) {
    let end = match view {
        TUCK => !i.tuck || 0.0 < i.brake,
        WHEELIE => i.v10 <= 0,
        NOSIE => 0 <= i.v10 && i.w1_down,
        SIDE => i.lean == 0,
        BURNOUT => i.handbrake == 0.0 || i.burnout <= 0.5,
        AIR => i.air_end_hit && (0.5 < i.airtime || i.airtime <= 0.0),
        TURN => !(0.75 <= i.stick_x.abs() && i.stick_y.abs() <= 0.75 && i.burnout <= 0.5 && !i.tuck),
        REVERSE => i.car_handbrake < 0.01,
        HYDRAULICS => !(i.hydraulics == Some(true) && !i.cam_up_press),
        AIR_RIDE => {
            let off = !i.air_ride.is_some_and(|(_, on)| on);
            return (off || i.cam_up_held, i.cam_up_held);
        }
        _ => false,
    };
    (end, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KWZ: &str = "type: a
camTrackCS {
  BlendTime 0.699996
  TrackTo 0 1 0
  Offset -2.5 1.5 6
  MinAppXZPos 0
  SSDistMin 5.670831
  Burnout {
    BlendTime 0.699997
    TrackTo 0 1 0
    Offset 2.5 1.5 6
    DistMin 5.670831
    DistMax 7.670831
    MinAppXZPos 0
    MaxAppXZPos 0
  }
  Side {
    TrackTo 0.25 1 0
    Offset 0 3 7.3
  }
}
";

    #[test]
    fn missing_file_takes_the_constructor_values() {
        let c = Cinematic::from_tune(None);
        assert_eq!(c.view, -1);
        assert_eq!((c.tune.blend_time, c.tune.min_app_xz, c.tune.max_app_xz), (0.7, 3.5, 9.5));
        assert_eq!((c.tune.min_speed, c.tune.max_speed, c.tune.dist_scale, c.tune.dist_min, c.tune.dist_max), (10.0, 25.0, 0.8, 2.0, 5.0));
        // camTrackCS's values for the rest.
        assert_eq!(c.tune.offset, Vec3::new(0.0, 0.2, 6.0));
        // Views: FUN_00520920's defaults with FUN_00520C10's overrides.
        assert_eq!(c.views[3].offset, Vec3::new(0.0, 3.0, 7.3));
        let l = Vec3::new(2.5, 1.5, 8.15).length();
        assert!((c.views[4].dist_min - (l - 1.0)).abs() < 1e-5 && (c.views[4].dist_max - (l + 1.0)).abs() < 1e-5);
        assert_eq!((c.views[4].rev_app_xz, c.views[4].min_app_xz, c.views[4].max_app_xz), (0.0, 0.0, 0.0));
        assert_eq!((c.views[9].app_x_rot, c.views[9].min_app_y, c.views[9].max_app_y), (0.01, 0.0, 5.0));
        assert_eq!((c.views[12].min_app_xz, c.views[12].blend_time), (4.0, 0.0));
        assert_eq!(c.views[8].track_to, Vec3::new(0.0, 1.0, 0.0));
    }

    #[test]
    fn record_copy_mirrors_and_speed_band() {
        let t = Tune::parse(KWZ);
        let mut c = Cinematic::from_tune(Some(&t));
        assert_eq!(c.tune.offset, Vec3::new(-2.5, 1.5, 6.0));
        // The file's view block replaces the constructed record's fields; ones it lacks keep the constructor's.
        assert_eq!(c.views[3].track_to, Vec3::new(0.25, 1.0, 0.0));
        assert_eq!((c.views[3].dist_min, c.views[3].dist_max), (4.0, 9.0));
        // Burnout with the car steering right (car +0x6C > 0): mirrored; the free axle's wheel sets TrackTo.z.
        let car = SetupInput { yaw_rate: -1.0, steer: 0.5, free_wheel_z: Some(-1.3) };
        assert!(c.set_view(3.0, BURNOUT, &car));
        assert_eq!(c.view, BURNOUT);
        assert_eq!(c.tune.offset, Vec3::new(-2.5, 1.5, 6.0));
        assert_eq!(c.tune.track_to, Vec3::new(-0.0, 1.0, -1.3));
        assert_eq!((c.tune.dist_min, c.tune.dist_max), (5.670831, 7.670831));
        assert_eq!((c.tune.min_app_xz, c.tune.max_app_xz, c.tune.min_speed, c.tune.max_speed), (0.0, 0.0, 10.0, 25.0));
        // The same view again is refused; −1 ends it.
        assert!(!c.set_view(1.0, BURNOUT, &car));
        assert!(c.set_view(1.0, -1, &car));
        assert_eq!(c.view, -1);
        // Side mirrors by −steer: steering left (−0.5) mirrors, right does not; the yaw rate is not used.
        assert!(c.set_view(1.0, SIDE, &SetupInput { yaw_rate: 5.0, steer: 0.5, free_wheel_z: None }));
        assert_eq!(c.tune.track_to.x, 0.25);
        c.view = -1;
        assert!(c.set_view(1.0, SIDE, &SetupInput { yaw_rate: -5.0, steer: -0.5, free_wheel_z: None }));
        assert_eq!(c.tune.track_to.x, -0.25);
        // Air mirrors by the yaw rate; Hydraulics takes MinSpeed / MaxSpeed 2 / 10.
        assert!(c.set_view(1.0, AIR, &SetupInput { yaw_rate: 0.1, ..Default::default() }));
        assert_eq!(c.tune.offset, Vec3::new(-3.0, 5.0, 5.0));
        assert!(c.set_view(1.0, HYDRAULICS, &SetupInput::default()));
        assert_eq!((c.tune.min_speed, c.tune.max_speed, c.tune.min_app_y), (2.0, 10.0, 1.0));
        // A cleared enable byte refuses the view.
        c.enabled[AIR_RIDE as usize] = false;
        assert!(!c.set_view(1.0, AIR_RIDE, &SetupInput::default()));
        c.activate();
        assert!(c.set_view(1.0, AIR_RIDE, &SetupInput::default()));
    }

    #[test]
    fn tuck_wheelie_and_turn_scale_offset_and_distances() {
        let mut c = Cinematic::from_tune(None);
        assert!(c.set_view(2.0, WHEELIE, &SetupInput::default()));
        assert_eq!(c.tune.offset, Vec3::new(0.0, 0.32, 1.0));
        assert_eq!((c.tune.dist_min, c.tune.dist_max), (2.4, 2.6));
        // TrackTo is not scaled.
        assert_eq!(c.tune.track_to, Vec3::new(0.0, 1.2, 0.0));
        assert!(c.set_view(2.0, SIDE, &SetupInput::default()));
        assert_eq!(c.tune.offset, Vec3::new(0.0, 3.0, 7.3));
    }

    #[test]
    fn triggers_in_order_and_their_ends() {
        let base = TriggerInput { speed: 20.0, w0_down: true, w1_down: true, ..Default::default() };
        assert_eq!(race_trigger(&base), None);
        // Burnout: handbrake and car +0x150 > 0.5; it ends when either drops.
        let burn = TriggerInput { handbrake: 1.0, burnout: 0.6, ..base };
        assert_eq!(race_trigger(&burn), Some(BURNOUT));
        assert_eq!(view_end(BURNOUT, &burn), (false, false));
        assert_eq!(view_end(BURNOUT, &TriggerInput { burnout: 0.5, ..burn }), (true, false));
        assert_eq!(view_end(BURNOUT, &TriggerInput { handbrake: 0.0, ..burn }), (true, false));
        // Burnout comes before AirRide and Side.
        let all = TriggerInput { air_ride: Some((true, true)), lean: 1, ..burn };
        assert_eq!(race_trigger(&all), Some(BURNOUT));
        assert_eq!(race_trigger(&TriggerInput { handbrake: 0.0, ..all }), Some(AIR_RIDE));
        assert_eq!(race_trigger(&TriggerInput { handbrake: 0.0, air_ride: Some((false, true)), ..all }), Some(SIDE));
        // AirRide ends when it is off, or with CAM_UP held, which also clears its enable byte.
        let ride = TriggerInput { air_ride: Some((true, true)), ..base };
        assert_eq!(view_end(AIR_RIDE, &ride), (false, false));
        assert_eq!(view_end(AIR_RIDE, &TriggerInput { air_ride: Some((true, false)), ..ride }), (true, false));
        assert_eq!(view_end(AIR_RIDE, &TriggerInput { cam_up_held: true, ..ride }), (true, true));
        // Hydraulics: on and a CAM_PAN press; CAM_UP ends it.
        let hyd = TriggerInput { hydraulics: Some(true), pan_press: true, ..base };
        assert_eq!(race_trigger(&hyd), Some(HYDRAULICS));
        assert_eq!(view_end(HYDRAULICS, &TriggerInput { pan_press: false, ..hyd }), (false, false));
        assert_eq!(view_end(HYDRAULICS, &TriggerInput { cam_up_press: true, ..hyd }), (true, false));
        // Air: airborne past 0.1 s with clear probes; with blocked probes nothing starts (no fall-through).
        let air = TriggerInput { airtime: 0.2, air_clear: true, ..base };
        assert_eq!(race_trigger(&air), Some(AIR));
        assert_eq!(race_trigger(&TriggerInput { air_clear: false, ..air }), None);
        assert_eq!(view_end(AIR, &air), (false, false));
        assert_eq!(view_end(AIR, &TriggerInput { air_end_hit: true, ..air }), (false, false));
        assert_eq!(view_end(AIR, &TriggerInput { air_end_hit: true, airtime: 0.6, ..air }), (true, false));
        assert_eq!(view_end(AIR, &TriggerInput { air_end_hit: true, airtime: 0.0, ..air }), (true, false));
        // The bike views need the two-wheeler test.
        let tuck = TriggerInput { tuck: true, ..base };
        assert_eq!(race_trigger(&tuck), None);
        assert_eq!(race_trigger(&TriggerInput { bike: true, ..tuck }), Some(TUCK));
        // The race-end views never end here.
        assert_eq!(view_end(FINISH, &base), (false, false));
        assert_eq!(view_end(OVER, &base), (false, false));
    }
}

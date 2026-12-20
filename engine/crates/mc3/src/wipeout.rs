//! The player's wipeout camera (player +0x40, camera slot 16; docs/formats/camera.md "Wipeout camera"): a plain base
//! tracker (FUN_005917F8, vtable 0x635A18, update FUN_00591C30) built by the player set-up at 0x514E3C and switched to
//! by the look-back handler FUN_00515C80 (0x515CA0..0x515E78) while the car is wrecked or wiped out.

use crate::camera::ChaseTune;
use glam::Vec3;

/// The blend time of a switch to the camera that does not cut (FUN_0031F0D8(0.5, …, mode 3) at 0x515E24).
pub const BLEND_TIME: f32 = 0.5;

/// The camera's tune. `<class>_wipeout` (FUN_00514668 with the vehicle class name: culture, suv, performance, luxury,
/// muscle, chopper, sportbike, dirtbike) ships for no class, so the values are:
/// - FUN_005917F8's: BlendTime 1.2, BlendGoal 1, CameraFar 1600, ApproachOn = AppAppOn = 1, AppRot 60, AppXRot 10,
///   AppApp 0.7, AppRotMin 0.01, AppPosMin 0.25, LookAt 1, CollideType 1, CollideFudge 0.1, AppInc 5, AppDec 10,
///   VertOffset 0, HillMin −0.8, HillMax 1.25, HillLerp 0.1;
/// - the set-up's (0x514E48..0x514F10): FOV +0x88 40, TrackTo (0, 0.65, 0), Offset (0, 3, 7.5), far / near +0xD8 /
///   +0xDC 8 / 7, MinAppXZPos 0, MinSpeed 5, MaxSpeed 10, JoltAmplitude 0.6, JoltDuration 0.5 ([`JOLT`]);
/// - the post-load FUN_00591B30's CameraNear +0x8C 0.5;
/// - FUN_00514668's, after the load: +0x188 1, MaxAppXZPos 1, MinAppYPos 1, MaxAppYPos 2, CollideHeight 0.2,
///   CollideMinDist 0.5.
///
/// With MinAppXZPos 0 the XZ approach rate's target is MaxAppXZPos; the yaw rule (+0x1DC → +0x14 ≠ 0: MaxAppXZPos)
/// and the reverse-gear rule (ReverseOn 0: +0x188) of FUN_00593168 give the same 1.0, so neither is modelled.
pub fn tune() -> ChaseTune {
    ChaseTune {
        blend_time: 1.2,
        blend_goal: 1.0,
        camera_near: 0.5,
        camera_far: 1600.0,
        approach_on: true,
        app_app_on: true,
        app_rot: 60.0,
        app_x_rot: 10.0,
        app_app: 0.7,
        app_rot_min: 0.01,
        app_pos_min: 0.25,
        track_to: Vec3::new(0.0, 0.65, 0.0),
        look_at: 1.0,
        offset: Vec3::new(0.0, 3.0, 7.5),
        collide_type: 1,
        collide_min_dist: 0.5,
        collide_fudge: 0.1,
        collide_height: 0.2,
        rev_app_xz: 1.0,
        min_app_xz: 0.0,
        max_app_xz: 1.0,
        min_app_y: 1.0,
        max_app_y: 2.0,
        min_speed: 5.0,
        max_speed: 10.0,
        app_inc: 5.0,
        app_dec: 10.0,
        vert_offset: 0.0,
        hill_min: -0.8,
        hill_max: 1.25,
        hill_lerp: 0.1,
        // No sense-of-speed slot (`ChaseCamera::plain`): the FOV and the far / near distances as set.
        speed_min: 0.0,
        speed_max: 0.0,
        fov_min: 40.0,
        fov_max: 40.0,
        dist_scale: 1.0,
        dist_min: 7.0,
        dist_max: 8.0,
        filter: 0.0,
    }
}

/// The approach rates +0xC0 / +0xBC the post-load FUN_00591B30 seeds from MaxAppXZPos / MaxAppYPos before FUN_00514668
/// overrides them (the set-up's 5 and FUN_005917F8's 5).
pub const START_RATES: (f32, f32) = (5.0, 5.0);

/// (JoltDuration +0x14C, JoltAmplitude +0x148): the shake FUN_005145E8 → FUN_005194C8 starts on the player's camFX
/// when the switch comes with the car damaged out.
pub const JOLT: (f32, f32) = (0.5, 0.6);

/// What the switch at 0x515CA0 reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    /// Car +0x15C & 0xA: the wreck (bit 2) or wipeout (bit 8) mode.
    pub mode: bool,
    /// FUN_0031F308(manager, +0x40): 1 when the camera is the manager's current one, −1 inside a transition from or to
    /// it, else 0.
    pub current: i32,
    /// The camera index (player +0x48; 0 = POV).
    pub index: usize,
    /// Owner +0x10 +0x46: the damage object's damaged-out state (an explosion, FUN_002D49D8).
    pub exploded: bool,
}

/// What FUN_00515C80 does with the wipeout camera this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    None,
    /// Switch to it (activated, ReverseOn +0x144 = 0): a cut (FUN_0031F088, car model +0x13C = 1) or a mode-3 blend over
    /// `BLEND_TIME`. With the car damaged out also the explosion slow motion FUN_0051C190(player +0x2C8) (offline, one
    /// local player), ReverseOn = −1 (`turned`) and the shake [`JOLT`].
    Start { cut: bool, exploded: bool },
    /// The modes are clear and it is the current camera (manager +0x30 == +0x40): the camera of slot 9 + index is
    /// activated and cut to, car model +0x13C = (index ≠ 0), and FUN_0051C208(player +0x284) eases the look-back
    /// slow motion out.
    End,
}

/// FUN_00515C80's first part: with the wreck / wipeout mode set, a switch unless the camera is current or in a
/// transition (the pause check DAT_00619958 +4 = 3 is moot: the port does not tick while paused); with the modes
/// clear, the end when it is the current camera.
pub fn action(s: &State) -> Action {
    if s.mode {
        if s.current != 0 {
            return Action::None;
        }
        return Action::Start { cut: s.index == 0 || s.exploded, exploded: s.exploded };
    }
    if s.current == 1 {
        return Action::End;
    }
    Action::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_the_wreck_or_wipeout_unless_already_current() {
        let s = State { mode: true, current: 0, index: 2, exploded: false };
        assert_eq!(action(&s), Action::Start { cut: false, exploded: false });
        assert_eq!(action(&State { current: 1, ..s }), Action::None);
        assert_eq!(action(&State { current: -1, ..s }), Action::None);
        assert_eq!(action(&State { mode: false, ..s }), Action::None);
    }

    #[test]
    fn cuts_from_the_pov_or_when_damaged_out_else_blends() {
        let s = State { mode: true, current: 0, index: 0, exploded: false };
        assert_eq!(action(&s), Action::Start { cut: true, exploded: false });
        assert_eq!(action(&State { index: 3, exploded: true, ..s }), Action::Start { cut: true, exploded: true });
        assert_eq!(action(&State { index: 3, ..s }), Action::Start { cut: false, exploded: false });
    }

    #[test]
    fn ends_when_the_modes_clear_while_it_is_the_view() {
        let s = State { mode: false, current: 1, index: 2, exploded: false };
        assert_eq!(action(&s), Action::End);
        // Inside a transition (manager +0x30 is the transition camera) it waits.
        assert_eq!(action(&State { current: -1, ..s }), Action::None);
        assert_eq!(action(&State { current: 0, ..s }), Action::None);
    }

    #[test]
    fn tune_is_the_constructor_and_set_up_values() {
        let t = tune();
        assert_eq!((t.fov_min, t.dist_min, t.dist_max, t.camera_near), (40.0, 7.0, 8.0, 0.5));
        assert_eq!((t.track_to, t.offset), (Vec3::new(0.0, 0.65, 0.0), Vec3::new(0.0, 3.0, 7.5)));
        assert_eq!((t.min_app_xz, t.max_app_xz, t.min_app_y, t.max_app_y), (0.0, 1.0, 1.0, 2.0));
        assert_eq!((t.min_speed, t.max_speed, t.collide_min_dist), (5.0, 10.0, 0.5));
    }
}

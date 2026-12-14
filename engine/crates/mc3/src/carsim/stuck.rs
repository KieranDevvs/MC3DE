//! The player's stuck watch (owner +0x24, damage.md "Stuck watch"): the 0x38-byte object of class 0x628210 (base
//! FUN_0059EF10, vtable 0x635F68) that the player set-up 0x50C218 builds for every local player's car (the AI set-up
//! builds none) with the pack's `vehStuck` tune (root +0x14, FUN_0030DF40 → FUN_0059EFA0). The vehicle manager adds it
//! to its list +0x54 (0x59B734) and steps it once a frame after the arcade controllers' list +0x5C and before the
//! list +0x6C (FUN_0059BE80 → vt+0x10 FUN_0030DFE8).
//!
//! The contact callback FUN_002D2CC8 starts it (vt+0x18 FUN_0030DFB0, 0x2D2DC4) on any contact with an instance
//! that is not active in the level (index 0xFFFF, or a level state other than 1 / 5: the city, static and inactive
//! objects) while the damage is below MaxDamage: the body position (+0x84) is latched once and the state goes to 1.
//! In state 1 the watch times how long the car stays near that point:
//! - within `PosThresh` for `TimeThresh` with the throttle on in a gear other than neutral (FUN_0059F030) and a wheel
//!   on the ground (FUN_0025F918): state 2, the turn: each frame the car is turned about the world up through its
//!   body point by −(controller steer +0x18 · `Turn`) · dt (negated in reverse), until it leaves `MoveThresh`, lets
//!   go of the throttle, shifts to neutral or pulls the handbrake;
//! - within `PosThresh` for `TimeFlipThresh` with the body's up y below 0.5, with `Translation` or `Rotation` set
//!   and the retrigger time run out: state 4, the drop: the car is set upright with its heading, pushed out of the
//!   traffic and static geometry around it (FUN_0030E788), raised by `Translation`, put at rest and in first gear,
//!   and the watch reset with the retrigger time `StuckMinDropRetriggerTime` (not in the wipeout, car +0x15C bit 3);
//! - else, once both times have passed, or as soon as the car leaves `MoveThresh` (outside state 2), back to 0.
//!
//! The wreck and wipeout recoveries (0x2C37D0 / 0x2C3CE4) and the owner reset FUN_0059AE78 reset it (vt+0x14
//! FUN_0030DF78: time and state 0, the retrigger time 0). State 3 is the base class's (FUN_0059F068) and is never
//! entered by this class.

use glam::Vec3;
use serde::Deserialize;

/// The `vehStuck` tune (pack root +0x14, registration FUN_0030EB30 over the base FUN_0059F848).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase", default)]
pub struct StuckTune {
    /// +0x0C: the time near the latched point before the turn.
    pub time_thresh: f32,
    /// +0x10: the radius around the latched point for the turn and the drop (squared into the watch's +0x1C).
    pub pos_thresh: f32,
    /// +0x14: the radius beyond which the watch lets go (squared into +0x20).
    pub move_thresh: f32,
    /// +0x18: the turn's rate per unit of steer (radians per second).
    pub turn: f32,
    /// +0x1C / +0x20: with both 0 the drop is off; +0x20 is also the drop's lift (metres).
    pub rotation: f32,
    pub translation: f32,
    /// +0x24: the time near the latched point before the drop.
    pub time_flip_thresh: f32,
    /// +0x28: the time after a drop before the next.
    pub stuck_min_drop_retrigger_time: f32,
}

/// What the car looks like to FUN_0030DFE8 this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct StuckInput {
    /// The body position (+0x84; the rigid body's centre of mass).
    pub pos: Vec3,
    /// The body matrix's up row y (+0x70).
    pub up_y: f32,
    /// Car +0x15C bit 3 (mode 8, the wipeout).
    pub wipeout: bool,
    /// The gearbox's gear (car +0x14 → +0x14): 0 reverse, 1 neutral, 2.. forward.
    pub gear: i32,
    /// Car +0x70 throttle, +0x78 handbrake.
    pub throttle: f32,
    pub handbrake: f32,
    /// FUN_0025F918: a wheel on the ground (+0x171).
    pub wheel_contact: bool,
    /// The controller's steer (driver +0x18, the game's sign: + right).
    pub steer: f32,
}

/// What the step asks of the car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StuckAction {
    None,
    /// State 2: turn the body about the world up through its body point by this angle (right-handed, radians).
    Turn(f32),
    /// State 4: the drop (FUN_0030DFE8 0x30E250..0x30E460).
    Drop,
}

/// The watch (0x38 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stuck {
    pub tune: StuckTune,
    /// +0x0C: the time in state 1.
    pub timer: f32,
    /// +0x10..+0x18: the latched body position.
    pub latched: Vec3,
    /// +0x1C / +0x20: PosThresh² and MoveThresh² (FUN_0059EFD0).
    pos_sq: f32,
    move_sq: f32,
    /// +0x2C: 0 idle, 1 watching, 2 turning, 4 dropping.
    pub state: i32,
    /// +0x34: the retrigger time left.
    pub retrigger: f32,
}

impl Stuck {
    /// FUN_0030DF08 / FUN_0030DF40 → FUN_0059EFA0 → FUN_0059EFD0: the squared radii from the tune; the rest 0.
    pub fn new(tune: StuckTune) -> Stuck {
        Stuck { pos_sq: tune.pos_thresh * tune.pos_thresh, move_sq: tune.move_thresh * tune.move_thresh, tune, ..Default::default() }
    }

    /// vt+0x18 FUN_0030DFB0: in state 0, latch the body position and go to state 1.
    pub fn start(&mut self, pos: Vec3) {
        if self.state == 0 {
            self.latched = pos;
            self.state = 1;
        }
    }

    /// vt+0x14 FUN_0030DF78: FUN_0059EF90 (time and state 0), then the retrigger time 0.
    pub fn reset(&mut self) {
        self.timer = 0.0;
        self.state = 0;
        self.retrigger = 0.0;
    }

    /// vt+0x10 FUN_0030DFE8 with the game step `dt` (DAT_00618E20). A `Drop` resets the watch and sets the retrigger
    /// time here; the caller moves the car.
    pub fn step(&mut self, i: &StuckInput, dt: f32) -> StuckAction {
        let t = &self.tune;
        if 0.0 < self.retrigger {
            self.retrigger -= dt;
        }
        let d2 = self.latched.distance_squared(i.pos);
        // FUN_0059F030: a gear other than neutral and the throttle on.
        let driving = i.gear != 1 && 0.0 < i.throttle;
        if self.move_sq < d2 && self.state != 2 {
            self.timer = 0.0;
            self.state = 0;
            return StuckAction::None;
        }
        match self.state {
            1 => {
                self.timer += dt;
                if d2 <= self.pos_sq && t.time_thresh <= self.timer && driving && i.wheel_contact {
                    self.state = 2;
                    return StuckAction::None;
                }
                if d2 <= self.pos_sq
                    && t.time_flip_thresh <= self.timer
                    && i.up_y < 0.5
                    && (t.translation != 0.0 || t.rotation != 0.0)
                    && self.retrigger <= 0.0
                {
                    self.state = 4;
                    return StuckAction::None;
                }
                if d2 <= self.move_sq && (self.timer < t.time_flip_thresh || self.timer < t.time_thresh) {
                    return StuckAction::None;
                }
                self.timer = 0.0;
                self.state = 0;
                StuckAction::None
            }
            4 if !i.wipeout => {
                self.reset();
                self.retrigger = self.tune.stuck_min_drop_retrigger_time;
                StuckAction::Drop
            }
            2 => {
                if self.move_sq < d2 || !driving || 0.0 < i.handbrake {
                    self.reset();
                    return StuckAction::None;
                }
                let f = i.steer * t.turn;
                let f = if i.gear == 0 { -f } else { f };
                StuckAction::Turn(-f * dt)
            }
            _ => StuckAction::None,
        }
    }
}

/// FUN_0030E788's push for one probe hit: the normal (pointing out of the geometry) is flattened to the horizontal
/// when it points down (to (1, 0, 0) when its horizontal part is too short, |xz|² ≤ 1e-5), and the point moves by the
/// depth along it.
pub fn push_out(p: Vec3, normal: Vec3, depth: f32) -> Vec3 {
    let mut n = normal;
    if n.y < 0.0 {
        let l = n.x * n.x + n.z * n.z;
        n = if 1e-5 < l { Vec3::new(n.x, 0.0, n.z) / l.sqrt() } else { Vec3::X };
    }
    p + n * depth
}

/// The drop's frame (0x30E2D0..0x30E3E4): x = unit(up × z) from the body's z row, y = up, z = x × up; a z row along
/// up leaves x = 0 (FUN_0030DFE8 skips the normalisation then).
pub fn upright_axes(z_row: Vec3) -> (Vec3, Vec3, Vec3) {
    let x = Vec3::new(z_row.z, 0.0, -z_row.x);
    let l = x.length_squared();
    let x = if 0.0 < l { x / l.sqrt() } else { Vec3::ZERO };
    (x, Vec3::Y, x.cross(Vec3::Y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 350Z's `vehStuck` (vp_350z_04.pck root +0x94).
    fn tune() -> StuckTune {
        StuckTune {
            time_thresh: 0.3,
            pos_thresh: 3.5,
            move_thresh: 5.0,
            turn: 1.05,
            rotation: 0.0,
            translation: 0.3,
            time_flip_thresh: 0.3,
            stuck_min_drop_retrigger_time: 5.0,
        }
    }

    const DT: f32 = 1.0 / 60.0;

    fn run(s: &mut Stuck, i: &StuckInput, frames: usize) -> Vec<StuckAction> {
        (0..frames).map(|_| s.step(i, DT)).collect()
    }

    #[test]
    fn a_flipped_car_against_the_city_is_dropped_upright_once() {
        let mut s = Stuck::new(tune());
        let i = StuckInput { up_y: -0.9, gear: 2, ..Default::default() };
        // Idle until a static contact starts it.
        assert!(run(&mut s, &i, 30).iter().all(|a| *a == StuckAction::None));
        s.start(Vec3::ZERO);
        let acts = run(&mut s, &i, 20);
        let first = acts.iter().position(|a| *a == StuckAction::Drop).expect("dropped");
        // About 18 frames reach 0.3 s (state 4), the next drops.
        assert!((17..=19).contains(&first));
        assert_eq!(s.state, 0);
        assert!(4.9 < s.retrigger);
        // Started again at once: no second drop inside the retrigger time.
        s.start(Vec3::ZERO);
        assert!(run(&mut s, &i, 60).iter().all(|a| *a != StuckAction::Drop));
    }

    #[test]
    fn no_drop_in_the_wipeout_or_without_a_lift() {
        let mut s = Stuck::new(tune());
        let i = StuckInput { up_y: -0.9, wipeout: true, ..Default::default() };
        s.start(Vec3::ZERO);
        assert!(run(&mut s, &i, 40).iter().all(|a| *a == StuckAction::None));
        assert_eq!(s.state, 4);
        let mut s = Stuck::new(StuckTune { translation: 0.0, ..tune() });
        s.start(Vec3::ZERO);
        assert!(run(&mut s, &StuckInput { up_y: -0.9, ..i }, 40).iter().all(|a| *a == StuckAction::None));
        // Both times passed without a trigger: back to 0.
        assert_eq!(s.state, 0);
    }

    #[test]
    fn pushing_into_a_wall_turns_with_the_steer() {
        let mut s = Stuck::new(tune());
        let i = StuckInput { up_y: 1.0, gear: 2, throttle: 1.0, wheel_contact: true, steer: 0.5, ..Default::default() };
        s.start(Vec3::ZERO);
        let acts = run(&mut s, &i, 20);
        assert_eq!(s.state, 2);
        // Right steer turns clockwise from above (a negative angle about +y).
        let a = -(0.5 * 1.05) * DT;
        assert_eq!(acts[19], StuckAction::Turn(a));
        // In reverse the other way.
        assert_eq!(s.step(&StuckInput { gear: 0, ..i }, DT), StuckAction::Turn(-a));
        // Off the throttle: reset.
        assert_eq!(s.step(&StuckInput { throttle: 0.0, ..i }, DT), StuckAction::None);
        assert_eq!(s.state, 0);
    }

    #[test]
    fn leaving_the_move_radius_lets_go() {
        let mut s = Stuck::new(tune());
        let i = StuckInput { up_y: 1.0, gear: 2, ..Default::default() };
        s.start(Vec3::ZERO);
        s.step(&i, DT);
        assert_eq!(s.state, 1);
        s.step(&StuckInput { pos: Vec3::new(5.1, 0.0, 0.0), ..i }, DT);
        assert_eq!((s.state, s.timer), (0, 0.0));
    }

    #[test]
    fn push_out_flattens_downward_normals() {
        assert_eq!(push_out(Vec3::ZERO, Vec3::Y, 0.5), Vec3::new(0.0, 0.5, 0.0));
        let p = push_out(Vec3::ZERO, Vec3::new(0.6, -0.8, 0.0), 2.0);
        assert!((p - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-6);
        assert_eq!(push_out(Vec3::ZERO, -Vec3::Y, 1.0), Vec3::X);
    }

    #[test]
    fn upright_axes_keep_the_heading() {
        let (x, y, z) = upright_axes(Vec3::new(0.0, 0.6, 0.8));
        assert!((x - Vec3::X).length() < 1e-6 && y == Vec3::Y && (z - Vec3::Z).length() < 1e-6);
    }
}

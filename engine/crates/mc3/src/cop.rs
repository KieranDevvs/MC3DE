//! AI cops in races (GU-63, opponent-ai.md "Cop path", "Cop watch", "Cop pursuit states"): the watch sweep
//! (FUN_00412538 → FUN_0040FC70 / FUN_0040FE70), the offence test (FUN_004010D8 with FUN_00502438) and the pursuit
//! state transitions (FUN_00411570). The behaviours the states select (5 chase, 6 engage, 3 / 4 cruise) are traced
//! but not driven yet, so the engine does not wire this module in.
#![allow(dead_code)]

use glam::{Mat3, Vec3};
use mc3_assets::roadgraph::RoadGraph;

/// DAT_00618BC4: the sweep rate (rad/s).
pub const SWEEP_RATE: f32 = 2.0;
/// DAT_00618BC8 / DAT_00618BD0 / DAT_00618BCC: the watch radii in states 0 / 1, 2 / 3 and 4..6.
pub const WATCH_IDLE: f32 = 50.0;
pub const WATCH_ALERT: f32 = 70.0;
pub const WATCH_PURSUIT: f32 = 20.0;
/// DAT_00618B5C / DAT_00618B60: the offence speeds (mph).
pub const SPEEDING_MPH: f32 = 60.0;
pub const RECKLESS_MPH: f32 = 100.0;
const MPH: f32 = 0.44704;

/// DAT_00618BD4..BF8: the pursuit distances and factors.
pub const PURSUIT_RANGE: f32 = 300.0;
pub const ENGAGE_RANGE: f32 = 30.0;
pub const STOPPED_SPEED: f32 = 1.0;
pub const LOSE_RANGE: f32 = 1000.0;
pub const LOSE_TIME: f32 = 20.0;
pub const REMOVE_RANGE: f32 = 500.0;
pub const PUSH_NEAR: f32 = 1.3;
pub const PUSH_FAR: f32 = 2.0;
pub const PUSH_SLIP: f32 = 0.075;
pub const ENGAGE_CONE_DEG: f32 = 30.0;

/// FUN_00502438: the distance from `p` to an edge taken as the straight segment between its vertices — before the
/// start or past the end the x-z distance to that vertex, otherwise the signed x-z cross product of p − start with
/// (end − start) / the edge's stored length.
pub fn edge_distance(graph: &RoadGraph, edge: u16, p: Vec3) -> f32 {
    let e = &graph.edges[edge as usize];
    let a = graph.vertices[e.from as usize].position;
    let b = graph.vertices[e.to as usize].position;
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    if dx * (p.x - a.x) + dz * (p.z - a.z) < 0.0 {
        ((p.x - a.x).powi(2) + (p.z - a.z).powi(2)).sqrt()
    } else if dx * (p.x - b.x) + dz * (p.z - b.z) <= 0.0 {
        let inv = 1.0 / e.length();
        dz * inv * (p.x - a.x) - dx * inv * (p.z - a.z)
    } else {
        ((p.x - b.x).powi(2) + (p.z - b.z).powi(2)).sqrt()
    }
}

/// FUN_004010D8: a car's offence level for the cops (0 none). `z_row` is the car matrix's z row (the car's back);
/// `racer` the AI racer flag (byte +4). Above 100 mph 3 (4 for a racer); above 60 mph 1 (2); otherwise by the road
/// kind of the nearest edge (FUN_00501BD8, road byte +1): kinds 0 / 4 offend (1 / 2) when within 10 of the edge line
/// (signed) with the z row along the sum of the edge's two vertex tangents (driving against it), kind 3 when within
/// 10; no edge → 0.
pub fn offence(graph: &RoadGraph, pos: Vec3, velocity: Vec3, z_row: Vec3, racer: bool) -> u8 {
    let Some(edge) = graph.nearest_edge(pos) else { return 0 };
    let speed = velocity.length();
    let level = |minor: bool| match (minor, racer) {
        (true, false) => 1,
        (true, true) => 2,
        (false, false) => 3,
        (false, true) => 4,
    };
    if RECKLESS_MPH * MPH < speed {
        return level(false);
    }
    if SPEEDING_MPH * MPH < speed {
        return level(true);
    }
    let e = &graph.edges[edge as usize];
    let kind = graph.roads.get(e.road as usize).map_or(255, |r| r.kind);
    let offends = match kind {
        0 | 4 => {
            edge_distance(graph, edge, pos) < 10.0 && {
                let t = graph.vertices[e.from as usize].tangent + graph.vertices[e.to as usize].tangent;
                0.0 < z_row.x * t.x + z_row.z * t.z
            }
        }
        3 => edge_distance(graph, edge, pos) < 10.0,
        _ => false,
    };
    if offends { level(true) } else { 0 }
}

/// The watch record +0x224 (FUN_0040FC70): sweep and sight radii, angle, frame count and the sight point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watch {
    pub sweep: f32,
    pub sight: f32,
    pub angle: f32,
    pub frames: u32,
    pub point: Vec3,
}

impl Watch {
    /// FUN_00412538's radii and centre for the cop's state, then FUN_0040FC70: the angle advances by 2·dt (wrapped
    /// at 2π) and the sight point is (r sin a, 0, −r |cos a|) in the cop's frame (every 128th frame (0, 0, r)) about
    /// the centre: the cop minus 25 m along its z row in states 0..3; in 4..6 the target, or the cop minus 20 m along
    /// z when the target is 45 m or more away; in 7 the target with both radii 0. `rot` is the cop's rotation (its
    /// columns the matrix rows x, y, z). Returns false in states the watch skips (8, 9).
    pub fn update(&mut self, state: u8, cop: Vec3, rot: Mat3, target: Option<Vec3>, dt: f32) -> bool {
        let z = rot.z_axis;
        let centre = match state {
            0 | 1 => {
                (self.sweep, self.sight) = (WATCH_IDLE, WATCH_IDLE);
                cop - z * (WATCH_IDLE * 0.5)
            }
            2 | 3 => {
                (self.sweep, self.sight) = (WATCH_ALERT, WATCH_ALERT);
                cop - z * (WATCH_IDLE * 0.5)
            }
            4..=6 => {
                (self.sweep, self.sight) = (0.0, WATCH_PURSUIT);
                match target {
                    Some(t) if xz(t - cop) < WATCH_PURSUIT * 2.0 + 5.0 => t,
                    _ => cop - z * WATCH_PURSUIT,
                }
            }
            7 => {
                (self.sweep, self.sight) = (0.0, 0.0);
                target.unwrap_or(cop)
            }
            _ => return false,
        };
        self.angle += SWEEP_RATE * dt;
        if std::f32::consts::TAU < self.angle {
            self.angle -= std::f32::consts::TAU;
        }
        self.frames = self.frames.wrapping_add(1);
        let local = if self.frames & 0x7F == 0 { Vec3::new(0.0, 0.0, self.sweep) } else { Vec3::new(self.sweep * self.angle.sin(), 0.0, -self.sweep * self.angle.cos().abs()) };
        self.point = rot * local + centre;
        true
    }

    /// FUN_0040FE70: a car is seen when it lies within the sight radius of the sight point in x / z.
    pub fn sees(&self, p: Vec3) -> bool {
        xz(p - self.point) < self.sight
    }
}

fn xz(v: Vec3) -> f32 {
    (v.x * v.x + v.z * v.z).sqrt()
}

/// What FUN_00411570 decides for one frame with a target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pursuit {
    /// Stay in the state.
    Hold,
    /// A new state and behaviour (5 chase, 6 engage) with its flags.
    Switch { state: u8, behaviour: u8, flags: u32 },
    /// FUN_00411520: give up (no target, state 2, behaviour 3).
    GiveUp,
}

/// FUN_00411570's transitions for a cop with a target at xz distance `d`: `busy` = the target is not in free
/// driving (car +0x15C neither 0 nor bit 8), `stealth` = its powerup is Stealth, `timer` = +0x220. States 0..3 start the
/// chase (6 within 225 m, else 4; behaviour 5); 4 gives up beyond 1000 m or after 20 s, moves to 6 within 150 m; 5
/// gives up beyond 300 m after 10 s, to 6 within 225 m; 6 gives up beyond 300 m (engaging in 7 is decided by the
/// caller with `engage_ready`, the 30 m / 30° test, with behaviour 6's flags). States 7 and the push are the caller's.
pub fn transition(state: u8, d: f32, busy: bool, stealth: bool, timer: f32, engage_ready: Option<u32>) -> Pursuit {
    match state {
        0..=3 => {
            if busy {
                Pursuit::Hold
            } else {
                Pursuit::Switch { state: if PURSUIT_RANGE * 0.75 < d { 4 } else { 6 }, behaviour: 5, flags: 0 }
            }
        }
        4 => {
            if busy || stealth || LOSE_RANGE < d || LOSE_TIME < timer {
                Pursuit::GiveUp
            } else if d < PURSUIT_RANGE * 0.5 {
                Pursuit::Switch { state: 6, behaviour: 5, flags: 0 }
            } else {
                Pursuit::Hold
            }
        }
        5 => {
            if busy || stealth || (PURSUIT_RANGE < d && 10.0 < timer) {
                Pursuit::GiveUp
            } else if d < PURSUIT_RANGE * 0.75 {
                Pursuit::Switch { state: 6, behaviour: 5, flags: 0 }
            } else {
                Pursuit::Hold
            }
        }
        6 => {
            if busy || stealth || PURSUIT_RANGE < d {
                Pursuit::GiveUp
            } else if let Some(flags) = engage_ready {
                Pursuit::Switch { state: 7, behaviour: 6, flags }
            } else {
                Pursuit::Hold
            }
        }
        _ => Pursuit::Hold,
    }
}

/// State 6's engage test: within 30 m, or the target within 30° of the cop's heading (x / z of the cop's forward
/// against the unit direction to the target).
pub fn engage_ready(d: f32, forward: Vec3, to_target: Vec3) -> bool {
    if d <= ENGAGE_RANGE {
        return true;
    }
    let f = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
    let u = to_target.normalize_or_zero();
    (ENGAGE_CONE_DEG / 180.0).cos() <= f.x * u.x + f.z * u.z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watch_sweeps_ahead_of_the_cop() {
        let mut w = Watch::default();
        // A cop at the origin facing −z (its z row +z).
        assert!(w.update(1, Vec3::ZERO, Mat3::IDENTITY, None, 0.0));
        assert_eq!((w.sweep, w.sight), (50.0, 50.0));
        // Angle 0: the sight point 50 m ahead of the centre, which is 25 m ahead of the cop.
        assert!((w.point - Vec3::new(0.0, 0.0, -75.0)).length() < 1e-4);
        assert!(w.sees(Vec3::new(0.0, 0.0, -100.0)));
        assert!(!w.sees(Vec3::new(0.0, 0.0, 30.0)));
        assert!(!w.update(8, Vec3::ZERO, Mat3::IDENTITY, None, 0.1));
    }

    #[test]
    fn pursuit_transitions() {
        assert_eq!(transition(1, 100.0, false, false, 0.0, None), Pursuit::Switch { state: 6, behaviour: 5, flags: 0 });
        assert_eq!(transition(1, 400.0, false, false, 0.0, None), Pursuit::Switch { state: 4, behaviour: 5, flags: 0 });
        assert_eq!(transition(4, 1200.0, false, false, 0.0, None), Pursuit::GiveUp);
        assert_eq!(transition(4, 100.0, false, false, 0.0, None), Pursuit::Switch { state: 6, behaviour: 5, flags: 0 });
        assert_eq!(transition(6, 50.0, false, true, 0.0, None), Pursuit::GiveUp);
        assert_eq!(transition(6, 20.0, false, false, 0.0, Some(0x21)), Pursuit::Switch { state: 7, behaviour: 6, flags: 0x21 });
        assert!(engage_ready(10.0, Vec3::X, Vec3::Z));
        assert!(engage_ready(100.0, Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.1, 0.0, -1.0)));
        assert!(!engage_ready(100.0, Vec3::new(0.0, 0.0, -1.0), Vec3::X));
    }
}

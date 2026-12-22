//! AI cops in races (GU-63, opponent-ai.md "Cop path", "Cop watch", "Cop pursuit states"): the watch sweep
//! (FUN_00412538 → FUN_0040FC70 / FUN_0040FE70), the offence test (FUN_004010D8 with FUN_00502438) and the pursuit
//! state transitions (FUN_00411570) and the behaviours the states select (0 stop, 3 cruise, 5 chase, 6 engage), run
//! per frame by `CopAi::step`.
#![allow(dead_code)]

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use crate::ai_route::{AiRoute, RouteWalk, linking_roads};
use glam::{Mat3, Vec3};
use mc3_assets::race::{CopKeys, Route, RouteNode};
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

/// The watch record +0x224 (FUN_0040FC70): sweep and sight radii, angle rate, angle, frame count and the sight point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watch {
    pub sweep: f32,
    pub sight: f32,
    /// +8: the angle's rate (rad/s): 2 from FUN_0040FBC8 (`SWEEP_RATE`); a hookman's vt+0xC FUN_003FDCE8 sets 3.
    pub rate: f32,
    pub angle: f32,
    pub frames: u32,
    pub point: Vec3,
}

impl Default for Watch {
    fn default() -> Self {
        Watch { sweep: 0.0, sight: 0.0, rate: SWEEP_RATE, angle: 0.0, frames: 0, point: Vec3::ZERO }
    }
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
        self.sweep_about(rot, centre, dt);
        true
    }

    /// FUN_0040FC70 alone: the angle advances by rate·dt (wrapped at 2π) and the sight point is (r sin a, 0, −r |cos a|)
    /// in the frame `rot` (every 128th frame (0, 0, r)) about `centre`.
    pub fn sweep_about(&mut self, rot: Mat3, centre: Vec3, dt: f32) {
        self.angle += self.rate * dt;
        if std::f32::consts::TAU < self.angle {
            self.angle -= std::f32::consts::TAU;
        }
        self.frames = self.frames.wrapping_add(1);
        let local = if self.frames & 0x7F == 0 { Vec3::new(0.0, 0.0, self.sweep) } else { Vec3::new(self.sweep * self.angle.sin(), 0.0, -self.sweep * self.angle.cos().abs()) };
        self.point = rot * local + centre;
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
/// caller with `engage_ready`, with behaviour 6's flags). State 7 is `state7`.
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

/// State 6's engage test: within 30 m, or the x-z dot of the cop's unit velocity (FUN_003FC4B8, normalised in 3-D) and
/// the unit 3-D direction to the target at least FUN_0041C790(30 / 180) — a cosine taking radians (range reduction by
/// π, the 1/6!, 1/8!, 1/10! series), so cos(0.1667 rad) = 0.986, a cone of about 9.5°, not 30°.
pub fn engage_ready(d: f32, velocity: Vec3, to_target: Vec3) -> bool {
    if d <= ENGAGE_RANGE {
        return true;
    }
    let f = velocity.normalize_or_zero();
    let u = to_target.normalize_or_zero();
    (ENGAGE_CONE_DEG / 180.0).cos() <= f.x * u.x + f.z * u.z
}

/// What state 7 of FUN_00411570 does in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Engaged {
    /// Stay in state 7.
    Hold,
    /// Within 30 m of a target below 1 m/s: state 7 again with behaviour 6, flags 0x24.
    Box,
    /// FUN_0057C108: the cop body's linear velocity (+0x40) is set to this, its momentum (+0x28) to it × the mass.
    Velocity(Vec3),
    /// Back to state 6 with behaviour 5.
    Chase,
    /// FUN_00411520.
    GiveUp,
}

/// State 7 of FUN_00411570. `d` = the x-z distance to the target, `to_target` its 3-D offset, `target_speed` its
/// |vt+0x10|, `vt20` its vt+0x20, `steer` the cop's steering input car +0x6C, `cop_vel` FUN_003FC4B8. Stealth gives up;
/// busy gives up unless `first_engager` (FUN_004014A0 = 0), fewer than two players and the target is not player 0's
/// (FUN_0051A050(…, 0) ≠ +0x218), which holds. Within 30 m: `Box` below 1 m/s, else hold. Beyond: with vt+0x20 = 0
/// and the target inside the engage cone (`engage_ready`'s 0.986), hold when |steer| > 0.075, else the velocity of
/// size target_speed · (1.3 + 0.7 · clamp((d − 30) / 30, 0, 1)) along the normalised sum of the unit velocity and
/// the unit direction (3-D); otherwise `Chase`.
#[allow(clippy::too_many_arguments)]
pub fn state7(d: f32, to_target: Vec3, target_speed: f32, vt20: bool, cop_vel: Vec3, steer: f32, stealth: bool, busy: bool, first_engager: bool, players: usize, target_is_player0: bool) -> Engaged {
    if stealth {
        return Engaged::GiveUp;
    }
    if busy {
        return if first_engager && players < 2 && !target_is_player0 { Engaged::Hold } else { Engaged::GiveUp };
    }
    if d <= ENGAGE_RANGE {
        return if target_speed < STOPPED_SPEED { Engaged::Box } else { Engaged::Hold };
    }
    if !vt20 {
        let f = cop_vel.normalize_or_zero();
        let u = to_target.normalize_or_zero();
        if (ENGAGE_CONE_DEG / 180.0).cos() <= f.x * u.x + f.z * u.z {
            if PUSH_SLIP < steer.abs() {
                return Engaged::Hold;
            }
            let k = ((d - ENGAGE_RANGE) / ENGAGE_RANGE).min(1.0).max(0.0);
            let size = target_speed * PUSH_NEAR + (target_speed * PUSH_FAR - target_speed * PUSH_NEAR) * k;
            return Engaged::Velocity(((f + u) * 0.5).normalize_or_zero() * size);
        }
    }
    Engaged::Chase
}

/// State 6's flags on entering state 7 (FUN_00411570 at 0x411D80..0x411E50): `draw` is the simulation LCG's
/// `(seed >> 16) & 0x7FFF`, taken only with two or more tactics (`tactics` = bytes +0x1C6..+0x1C9: alongside, block,
/// nudge, ram), `engagers` = FUN_004014A0, `racer` = the target's vt+0x20 is 1 (an AI racer; 0 is a player). The
/// draw modulo the tactic count picks the n-th set byte (the scan ends after the fourth byte when fewer are set). Base
/// 0x20 (0x40 when `engagers` is 0) plus bit 7 = the parity of `engagers`; an AI racer target or the first byte (alongside)
/// → 0x100, the second (block) → 0x10, the third (nudge) → 4, the fourth (ram) → 1 without bit 7.
pub fn engage_flags(tactics: [bool; 4], draw: Option<u32>, engagers: usize, racer: bool) -> u32 {
    let count = tactics.iter().filter(|&&t| t).count() as i32;
    let mut n = if 1 < count { (draw.unwrap_or(0) & 0x7FFF) as i32 % count } else { 0 };
    let mut scanned = 0;
    if -1 < n {
        loop {
            scanned += 1;
            if tactics[scanned - 1] {
                n -= 1;
            }
            if 4 <= scanned || n < 0 {
                break;
            }
        }
    }
    let pick = scanned as i32 - 1;
    let base = if engagers == 0 { 0x40 } else { 0x20 };
    let parity = ((engagers & 1) as u32) << 7;
    if racer || pick == 0 {
        base | 0x100 | parity
    } else if pick == 1 {
        base | 0x10 | parity
    } else if pick == 2 {
        base | 4 | parity
    } else {
        base | 1
    }
}

/// A listed cop (0x7141E8) as the pursuit helpers see it: its state +0x1C0, target +0x218 and whether its behaviour
/// is still running (vt+0x34).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopView {
    pub state: u8,
    pub target: Option<TargetId>,
    pub running: bool,
}

/// FUN_004014A0(target, cop): the cops listed before `index` in state 7 on `target` with their car free
/// (`running`: car vt+0x34, car +0x15C == 0).
pub fn engagers_before(cops: &[CopView], index: usize, target: TargetId) -> usize {
    cops[..index.min(cops.len())].iter().filter(|c| c.state == 7 && c.target == Some(target) && c.running).count()
}

/// FUN_00400F98(target): fewer than DAT_00618B54 = 3 cops in states 4, 6 or 7 on `target` with their behaviour running
/// (FUN_00400FC0).
pub fn room_for_cop(cops: &[CopView], target: TargetId) -> bool {
    cops.iter().filter(|c| matches!(c.state, 4 | 6 | 7) && c.target == Some(target) && c.running).count() < COPS_PER_TARGET
}

/// DAT_00618B54.
pub const COPS_PER_TARGET: usize = 3;
/// DAT_00618BE0: how far a cop may be from the target to be called as backup (x-z, m).
pub const BACKUP_RANGE: f32 = 1000.0;

/// The wanted table (0x6D4F50, count DAT_00618B58): up to 16 (car, level) pairs.
#[derive(Clone, Debug, Default)]
pub struct Wanted(pub Vec<(TargetId, u8)>);

impl Wanted {
    /// FUN_004013B8: a car already listed keeps the higher level; a new one is added while fewer than 16 are listed.
    pub fn record(&mut self, id: TargetId, level: u8) {
        if let Some(e) = self.0.iter_mut().find(|e| e.0 == id) {
            e.1 = e.1.max(level);
        } else if self.0.len() < 16 {
            self.0.push((id, level));
        }
    }

    /// FUN_00401458: the car's record level.
    pub fn level(&self, id: TargetId) -> Option<u8> {
        self.0.iter().find(|e| e.0 == id).map(|e| e.1)
    }
}

/// FUN_00400E80 (after the player-target event 0x27): the listed cops other than `caller`, in order, not in state 1
/// and within 1000 m (x-z) of the target (FUN_00412400) are offered the record (FUN_00412BC0, `CopAi::take_backup`)
/// until 3 (DAT_00618B54) cops are on it, the caller counted; returns the cops to offer it to, in order — the caller
/// stops as soon as `take_backup` has said yes often enough.
pub fn backup_candidates(caller: usize, cops: &[(usize, u8, Vec3)], target: Vec3) -> Vec<usize> {
    cops.iter()
        .filter(|(i, state, pos)| *i != caller && *state != 1 && ((pos.x - target.x).powi(2) + (pos.z - target.z).powi(2)).sqrt() < BACKUP_RANGE)
        .map(|(i, ..)| *i)
        .collect()
}

/// A behaviour's goal (vt+0x18): the point, the direction to pass it in, the speed factor and the speed floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub point: Vec3,
    pub dir: Vec3,
    pub speed: f32,
    pub floor: f32,
}

/// The target as the behaviours read it: position (vt+0x0C +0x24), velocity (vt+0x10) and its matrix z row.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub pos: Vec3,
    pub vel: Vec3,
    pub z_row: Vec3,
}

impl Target {
    /// The heading both behaviours use: the velocity normalised, or −z below 1 m/s; and the speed.
    fn heading(&self) -> (Vec3, f32) {
        let v = self.vel.length();
        if v < 1.0 { (-self.z_row, v) } else { (self.vel / v, v) }
    }
}

/// FUN_0040BD20 (behaviour 5, the chase) without its route branch: u = the unit 3-D direction from the cop to the
/// target, d = the x-z distance, h / v the target's heading and speed. Lead (+0x159, set by the reset): with
/// h · u (x / z) > cos 15° and d < clamp(v² / 21.45792, 1, 80), the goal is the target led along h by
/// −(h·u)·d·v / (v + speed / 4) (the last factor only when that sum exceeds 0.1, else the sum itself), plus 5 % of d
/// sideways (x += h.z·0.05·d, z −= h.x·0.05·d), the speed factor |goal − cop| / 80 and the direction h. Within 80 m
/// otherwise the target itself, direction u, factor 1. Beyond 80 m None: the planner's route drives (or its stored
/// goal / road fallback).
pub fn chase_goal(cop: Vec3, cop_speed: f32, target: &Target) -> Option<Goal> {
    let (h, v) = target.heading();
    let to = target.pos - cop;
    let u = to.normalize_or_zero();
    let d = (to.x * to.x + to.z * to.z).sqrt();
    let dot = h.x * u.x + h.z * u.z;
    let limit = (v * v / 21.45792).min(80.0).max(1.0);
    if 0.965926 < dot && d < limit {
        let sum = v + cop_speed * 0.25;
        let f = if 0.1 < sum { v / sum } else { sum };
        let k = -dot * d * f;
        let mut point = target.pos + h * k;
        point.x += h.z * d * 0.05;
        point.z -= h.x * d * 0.05;
        return Some(Goal { point, dir: h, speed: (point - cop).length() / 80.0, floor: 0.0 });
    }
    if 80.0 < d {
        return None;
    }
    Some(Goal { point: target.pos, dir: u, speed: 1.0, floor: 0.0 })
}

/// FUN_0040BD20 beyond 80 m (after the waypoint mode gave nothing). `remembered` is +0x15C..+0x170 (a point and a
/// direction; all zero = none), `window` the behaviour's first two window waypoints when it holds two or more (+0x14,
/// +0x18 / +0x3C), `z_row` the cop's z row (FUN_003FC4D8, matrix +0x28), u the unit 3-D direction to the target.
/// - Remembered: that goal, speed factor max(0.5, dir · z row in x-z); cleared once the cop is within 4 m (3-D) of it.
/// - Else with a window: its first point and the unit direction to the second (FUN_00244770 mode 1: y = 0); the speed
///   factor is not written, so it keeps the caller's 0 (FUN_003FA988).
/// - Else the edge under the cop (FUN_005051A0, unbounded, height tolerance 3): FUN_00506718 plans from the road
///   nearest the cop to the road nearest the target (FUN_00505750, unbounded, the default tolerance) through
///   FUN_00506458 (`plan_route_fixed`, 20). With fewer than two roads: the edge's midpoint, direction u. Else when the
///   edge's unit direction (3-D) is within 45° (x-z dot > 0.707107) of the x-z direction between the first two roads'
///   centres (road +0x08): the edge's end vertex and that direction; else its start vertex and the unit direction from
///   the end back to it. Speed factor max(0.5, dir · z row); the goal is remembered.
/// - Else (no edge): the target, direction u, factor 1.
pub fn chase_fallback(g: &RoadGraph, cop: Vec3, z_row: Vec3, target: Vec3, remembered: &mut Option<(Vec3, Vec3)>, window: Option<(Vec3, Vec3)>) -> Goal {
    let u = (target - cop).normalize_or_zero();
    let factor = |dir: Vec3| (dir.x * z_row.x + dir.z * z_row.z).max(0.5);
    if let Some((point, dir)) = *remembered {
        if (point - cop).length_squared() < 16.0 {
            *remembered = None;
        }
        return Goal { point, dir, speed: factor(dir), floor: 0.0 };
    }
    if let Some((a, b)) = window {
        let a = Vec3::new(a.x, 0.0, a.z);
        let b = Vec3::new(b.x, 0.0, b.z);
        return Goal { point: a, dir: (b - a).normalize_or_zero(), speed: 0.0, floor: 0.0 };
    }
    let Some(e) = g.nearest_edge_in_cell(cop, f32::MAX, ROAD_HEIGHT_TOLERANCE) else {
        return Goal { point: target, dir: u, speed: 1.0, floor: 0.0 };
    };
    let edge = &g.edges[e as usize];
    let (a, b) = (g.vertices[edge.from as usize].position, g.vertices[edge.to as usize].position);
    let along = (b - a).normalize_or_zero();
    let roads = match (g.nearest_road(cop, f32::MAX, false, DEFAULT_ROAD_TOLERANCE), g.nearest_road(target, f32::MAX, false, DEFAULT_ROAD_TOLERANCE)) {
        (Some(s), Some(t)) => g.plan_route_fixed(s, t, None, 20),
        _ => Vec::new(),
    };
    let (point, dir) = if roads.len() < 2 {
        ((a + b) * 0.5, u)
    } else {
        let (c0, c1) = (g.roads[roads[0] as usize].centre, g.roads[roads[1] as usize].centre);
        let d = Vec3::new(c1[0] - c0[0], 0.0, c1[1] - c0[1]).normalize_or_zero();
        if 0.707107 < along.x * d.x + along.z * d.z { (b, along) } else { (a, (a - b).normalize_or_zero()) }
    };
    *remembered = Some((point, dir));
    Goal { point, dir, speed: factor(dir), floor: 0.0 }
}

/// Behaviour 5's path frame with its lead on and its done test off (the constructor's +0x159 = +0x15A = 1):
/// FUN_0040BA58's waypoints once a route is planned, else the goal FUN_0040BD20.
pub fn chase_drive(planner: &mut ChasePlanner, remembered: &mut Option<(Vec3, Vec3)>, g: Option<&RoadGraph>, me: &CopCar, t: &Target) -> CopDrive {
    let z_row = me.rot.z_axis;
    // FUN_0040BA58: waypoints only beyond 1 + 79 · clamp((v · 2.2369 − 10) / 90, 0, 1) m.
    let k = ((me.speed * 2.2369 - 10.0) / 90.0).clamp(0.0, 1.0);
    let to = t.pos - me.pos;
    let d = (to.x * to.x + to.z * to.z).sqrt();
    let routed = match g {
        Some(g) if 1.0 + 79.0 * k < d => {
            // FUN_0040B960: a new route clears the remembered goal.
            if planner.replan(g, me.pos, z_row, t.pos) {
                *remembered = None;
            }
            // The window only with both roads found (+0x188 / +0x18A) and the behaviour not done (+4).
            planner.start.is_some() && planner.end.is_some() && planner.route.as_ref().is_some_and(|r| !r.done)
        }
        _ => false,
    };
    match (routed, chase_goal(me.pos, me.speed, t), g) {
        (true, ..) => CopDrive::Route,
        (false, Some(goal), _) => CopDrive::Goal(goal),
        (false, None, Some(g)) => {
            let window = planner.route.as_ref().map(|r| &r.window.waypoints).filter(|w| 2 <= w.len()).map(|w| (Vec3::new(w[0].x, 0.0, w[0].z), Vec3::new(w[1].x, 0.0, w[1].z)));
            CopDrive::Goal(chase_fallback(g, me.pos, z_row, t.pos, remembered, window))
        }
        (false, None, None) => CopDrive::Goal(Goal { point: t.pos, dir: (t.pos - me.pos).normalize_or_zero(), speed: 1.0, floor: 0.0 }),
    }
}

/// FUN_0040A508 (behaviour 6's enter): the lead +0x14, a random 5..15 m with flag 0x10 (the simulation LCG draw
/// `rand01` in [0, 1)), else 1.
pub fn engage_lead(flags: u32, rand01: f32) -> f32 {
    if flags & 0x10 != 0 { rand01 * 10.0 + 5.0 } else { 1.0 }
}

/// FUN_0040A5B0 (behaviour 6, engage) for the tactics that do not need behaviour 1's race goal (a cop path has none,
/// so flags 8 / 2 give no goal; their side-swipe tests are `alongside`). h / v = the target's heading and speed,
/// u = the direction to it over its x-z distance d, z = the cop's z row (FUN_003FC4D8), so −h · z is h along the cop's
/// forward.
/// - 0x114: g = target + h·lead/2; k = h · forward, or h · z when the target is on the left (h.z·u.x − h.x·u.z > 0);
///   coming toward the cop (h · u < 0): flag 4 stops (speed 0), 0x100 stops with g moved 2k to the side
///   (x += 2 h.z k, z −= 2 h.x k), else speed 0.1 with the target's speed as the floor; going away: g moved 2k to the
///   side, speed 1. Then g += h·50, or h·lead/2 with 0x10; direction h.
/// - 1: the target's position one second ahead (+ its velocity), direction its −z, speed 1 unless h · u < −0.1.
/// - otherwise, when h · forward < −0.1: the chase lead (g = target + h·(h·z)·d·v / (v + speed/4), 5 % of d
///   sideways), speed min(1, |g − cop| / 5), direction h; else none.
pub fn engage_goal(cop: Vec3, cop_speed: f32, cop_z_row: Vec3, target: &Target, flags: u32, lead: f32) -> Option<Goal> {
    let (h, v) = target.heading();
    let to = target.pos - cop;
    let d = (to.x * to.x + to.z * to.z).sqrt();
    if d <= 0.0 {
        return None;
    }
    let u = to / d;
    let hz = h.x * cop_z_row.x + h.z * cop_z_row.z;
    let hf = -hz;
    let hu = h.x * u.x + h.z * u.z;
    if flags & 0x114 != 0 {
        let mut g = target.pos + h * (lead * 0.5);
        let k = if 0.0 < h.z * u.x - h.x * u.z { hz } else { hf };
        let (mut speed, mut floor) = (0.0, 0.0);
        let side = |g: &mut Vec3| {
            g.x += 2.0 * h.z * k;
            g.z -= 2.0 * h.x * k;
        };
        if hu < 0.0 {
            if flags & 4 != 0 {
            } else if flags & 0x100 != 0 {
                side(&mut g);
            } else {
                speed = 0.1;
                floor = v;
            }
        } else {
            side(&mut g);
            speed = 1.0;
        }
        g += if flags & 0x10 == 0 { h * 50.0 } else { h * (lead * 0.5) };
        return Some(Goal { point: g, dir: h, speed, floor });
    }
    if flags & (8 | 2) != 0 {
        return None;
    }
    if flags & 1 != 0 {
        return Some(Goal { point: target.pos + target.vel, dir: (-target.z_row).normalize_or_zero(), speed: if -0.1 <= hu { 1.0 } else { 0.0 }, floor: 0.0 });
    }
    if hf < -0.1 {
        let sum = v + cop_speed * 0.25;
        let f = if 0.1 < sum { v / sum } else { sum };
        let mut g = target.pos + h * (hz * d * f);
        g.z -= h.x * d * 0.05;
        g.x += h.z * d * 0.05;
        let r = (g - cop).length();
        return Some(Goal { point: g, dir: h, speed: if r < 5.0 { r * 0.2 } else { 1.0 }, floor: 0.0 });
    }
    None
}

/// FUN_00415438 (`wide` false) / FUN_00414FC8 (true, called with its random gate skipped): the cop is alongside the
/// target for a side-swipe — the target at 17.88 m/s or more, |cos| of the two velocities ≥ 0.935 (and above 0.77 /
/// 0.8 when the cop moves toward the target's far side), the speed ratio target / cop in 0.95 (0.7) .. 1.3, and the
/// target ahead of the cop along its velocity by 0.5 .. 4 m (−3 .. 0.5 m) and to the side by 0.5 .. 3 m (0.5 .. 5 m).
pub fn alongside(cop: Vec3, cop_vel: Vec3, target: Vec3, target_vel: Vec3, wide: bool) -> bool {
    let (cv, tv) = (cop_vel.length(), target_vel.length());
    if cv == 0.0 || tv < 17.88 {
        return false;
    }
    let cos = (cop_vel.dot(target_vel) / cv / tv).abs();
    let (mut px, mut pz) = (-target_vel.z, target_vel.x);
    if px * cop.x + pz * cop.z - (px * target.x + pz * target.z) < 0.0 {
        px = -px;
        pz = -pz;
    }
    let toward = if px * cop_vel.x + pz * cop_vel.z < 0.0 { if wide { 0.8 } else { 0.77 } } else { 0.935 };
    if cos < toward || cos < 0.935 {
        return false;
    }
    let ratio = tv / cv;
    if 1.3 < ratio || ratio < if wide { 0.7 } else { 0.95 } {
        return false;
    }
    let n = (cop_vel.x * cop_vel.x + cop_vel.z * cop_vel.z).sqrt();
    let inv = if 0.0 < n { 1.0 / n } else { 0.0 };
    let (dx, dz) = (target.x - cop.x, target.z - cop.z);
    let along = dx * cop_vel.x * inv + dz * cop_vel.z * inv;
    let side = (dx * cop_vel.z * inv - dz * cop_vel.x * inv).abs();
    if wide { -3.0 < along && along < 0.5 && 0.5 < side && side < 5.0 } else { 0.5 < along && along < 4.0 && 0.5 < side && side < 3.0 }
}

/// DAT_0061B17C as the AI callers set it around their road lookups.
pub const ROAD_HEIGHT_TOLERANCE: f32 = 3.0;

/// The chase's route planner (behaviour 5 +0x154, FUN_0040E830): the start / end roads +0x188 / +0x18A, the planned
/// intersections +0x18C (20) and the route driven along them (+0x15C, walked by the race-route machinery).
#[derive(Clone, Debug, Default)]
pub struct ChasePlanner {
    pub start: Option<u16>,
    pub end: Option<u16>,
    pub plan: Vec<u16>,
    pub route: Option<AiRoute>,
}

impl ChasePlanner {
    /// FUN_0040EA88 (the behaviour's enter): no roads, no plan.
    pub fn reset(&mut self) {
        *self = ChasePlanner::default();
    }

    /// FUN_0040EAC0: a start road fits the current plan when there is none, when it is one of the planned
    /// intersections, or a road linking two consecutive ones (FUN_00506D00); a plan of one intersection fits nothing.
    fn on_plan(&self, graph: &RoadGraph, road: u16) -> bool {
        if self.plan.is_empty() {
            return true;
        }
        for pair in self.plan.windows(2).take(19) {
            if pair[0] == road || pair[1] == road || linking_roads(graph, pair[0], pair[1]).contains(&road) {
                return true;
            }
        }
        false
    }

    /// FUN_0040B960's replan: FUN_0040EBD8 takes the start road within 8 m of the cop (railways skipped) and, when it
    /// leaves the plan, forgets the end road; then the end road nearest the target. Only when the end road changed
    /// FUN_0040ED98 plans (FUN_00506800 with the heading: the cop's position and −z row, 20 intersections; it always
    /// reports a plan) and
    /// FUN_00408410 builds the route — node i = intersection i with speed scale and speed 1, linked to node i + 1, one
    /// lap — whose walk (FUN_00407D80) starts at node 0, kept even for one intersection (FUN_0040ED98 has no length
    /// test). Returns true when a new route was made.
    pub fn replan(&mut self, graph: &RoadGraph, cop: Vec3, z_row: Vec3, target: Vec3) -> bool {
        self.start = graph.nearest_road(cop, 8.0, false, ROAD_HEIGHT_TOLERANCE);
        let Some(start) = self.start else {
            self.end = None;
            return false;
        };
        if !self.on_plan(graph, start) {
            self.end = None;
        }
        let end = graph.nearest_road(target, f32::MAX, false, ROAD_HEIGHT_TOLERANCE);
        if end == self.end {
            return false;
        }
        self.end = end;
        let Some(end) = end else { return false };
        self.plan = graph.plan_route_fixed(start, end, Some((cop, -z_row)), 20);
        // FUN_0040ED98 keeps the route whatever its length: a plan of one intersection is a route of one node.
        // FUN_0040B960 then fills the window with FUN_004191B0's first-plan test (`chase_fill`).
        let mut route = AiRoute::planned(chase_route(&self.plan), 1, Vec::new(), graph);
        route.chase_fill(graph, cop);
        log::debug!("chase plan from ({:.0}, {:.0}) to ({:.0}, {:.0}): {:?}, window {}", cop.x, cop.z, target.x, target.z, self.plan.iter().map(|r| graph.roads[*r as usize].centre.map(|v| v as i32)).collect::<Vec<_>>(), route.window.waypoints.len());
        self.route = Some(route);
        true
    }
}

/// FUN_00408410's route over planned intersections (no shortcuts: the planner's +0x1B4 is never set). Two empty
/// nodes follow so the walk's start node (`Route::start`, node `count`) has no edges and FUN_00407D80 starts at 0.
pub fn chase_route(plan: &[u16]) -> Route {
    let n = plan.len().min(20);
    let mut nodes: Vec<RouteNode> = plan[..n]
        .iter()
        .enumerate()
        .map(|(i, &road)| RouteNode { road, scale: 1.0, speed: 1.0, edges: if i + 1 < n { vec![(1.0, -1, (i + 1) as u16)] } else { Vec::new() }, ..Default::default() })
        .collect();
    nodes.push(RouteNode::default());
    nodes.push(RouteNode::default());
    Route { redo_start_cut: false, laps: 1, nodes }
}

/// DAT_00618B9C: the gap kept behind a car ahead in the lane (m).
pub const CRUISE_GAP: f32 = 5.0;
/// DAT_00618BA0: the look-ahead along the lane (m).
pub const CRUISE_LOOK: f32 = 7.5;
/// DAT_00618BA8 / DAT_00618BAC (mph).
pub const CRUISE_MPH: (f32, f32) = (30.0, 45.0);
/// DAT_0061B17C's static value, which FUN_0040DCE0 does not override.
const DEFAULT_ROAD_TOLERANCE: f32 = 10.0;

/// FUN_0040CFE8 (behaviour 3's enter): the lane under the car (FUN_00501BD8), or among its road's edges without the
/// run-time flag 2 the one whose start vertex is nearest (squared distance below 999999).
pub fn cruise_lane_nearest(g: &RoadGraph, pos: Vec3) -> Option<u16> {
    let e = g.nearest_edge(pos)?;
    let road = &g.roads[g.edges[e as usize].road as usize];
    let mut best = (e, 999999.0f32);
    for &r in &road.edges {
        let edge = &g.edges[r as usize];
        if edge.flags & 2 == 0 {
            let d = (pos - g.vertices[edge.from as usize].position).length_squared();
            if d < best.1 {
                best = (r, d);
            }
        }
    }
    Some(best.0)
}

/// FUN_00504D48 (FUN_005063E8, FUN_00506320): how many route intersections lie between an edge's road and the road
/// nearest `p` (FUN_00505750, unbounded, no railways, the default height tolerance): the best plan's length below 20,
/// 0 with no plan; f32::MAX when p is outside the routing grid's x / z bounds or no road is found.
pub fn route_hops(g: &RoadGraph, edge: u16, p: Vec3) -> f32 {
    let r = &g.routing;
    if !(r.min.x <= p.x && p.x < r.max.x) || p.z < r.min.z || !(p.z < r.max.z) {
        return f32::MAX;
    }
    let Some(road) = g.nearest_road(p, f32::MAX, false, DEFAULT_ROAD_TOLERANCE) else { return f32::MAX };
    match g.plan_route(g.edges[edge as usize].road, road, None, 20) {
        Some(path) if path.len() < 20 => path.len() as f32,
        _ => 0.0,
    }
}

/// FUN_0040DCE0 (behaviour 4's enter): among the edges leaving the end vertices of the road under the car (edges
/// without flag 2), the one with the fewest route hops (`route_hops`, below 999999) to `toward`, the route's next
/// point (path vt+0x28); none when no edge qualifies (the game stores 0xFFFF).
pub fn cruise_lane_toward(g: &RoadGraph, pos: Vec3, toward: Vec3) -> Option<u16> {
    let e = g.nearest_edge(pos)?;
    let road = &g.roads[g.edges[e as usize].road as usize];
    let mut best: (Option<u16>, f32) = (None, 999999.0);
    for &r in &road.edges {
        let edge = &g.edges[r as usize];
        if edge.flags & 2 != 0 {
            continue;
        }
        let v = &g.vertices[edge.to as usize];
        for k in 0..v.edge_count as u16 {
            let next = v.first_edge + k;
            let d = route_hops(g, next, toward);
            if d < best.1 {
                best = (Some(next), d);
            }
        }
    }
    best.0
}

/// A car near the cop (path +0x224 / +0x228): its matrix z row and position (vt+0x0C +0x18 / +0x24), its extents
/// (vt+0x14, the first two components) and velocity (vt+0x10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbour {
    pub pos: Vec3,
    pub z_row: Vec3,
    pub extents: (f32, f32),
    pub vel: Vec3,
}

/// The cruise goal: a point and direction on the lane and a speed in m/s. FUN_0040D140 writes it to its fifth argument,
/// which FUN_003FA988 stores as the speed floor +0xE8, and 0 to its fourth, the scale +0xE4 — so the driver's target
/// is the floor itself (FUN_00403450: a scale ≤ 0 takes the floor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CruiseGoal {
    pub point: Vec3,
    pub dir: Vec3,
    pub speed: f32,
}

/// FUN_0040D140 (behaviours 3 / 4's goal; the caller first checks the behaviour is still running, vt+0x34). `width`
/// / `length` are the cop path's +0x90 / +0x94, `z_row` the cop's matrix z row.
/// - Point: the lane's end vertex. Beyond 7.5 m the point 7.5 m toward it, projected onto the lane's curve (nearest
///   parameter FUN_005021D8, point FUN_00501EB8, direction FUN_005020E0 normalised), u the unit direction to that
///   point; else the vertex and its tangent (pulled back by length + 2 m on a stop vertex, flag bit 0), u the unit
///   direction to the vertex (0 within 1 mm).
/// - Speed: max(min(edge +4 · 0.1 + 1.34112, 30 mph), 45 mph) — so always 45 mph; on a stop vertex nearer than 60 m:
///   0 within 15 m, else half of min(45, edge +4 · 0.1) mph.
/// - A car ahead (x-z dot with u > 0) within 25 m (x-z) and inside the lane (|cross| < width + 1 + c·e0 + (1 − c)·e1,
///   c = |u · its z row| in x-z), the nearest such, replaces the goal: the point its e1 + length + 5 m back along u,
///   projected onto the lane, at its speed (0 when its z row points against the cop's).
pub fn cruise_goal(g: &RoadGraph, lane: u16, pos: Vec3, z_row: Vec3, width: f32, length: f32, cars: &[Neighbour]) -> CruiseGoal {
    let edge = &g.edges[lane as usize];
    let node = &g.vertices[edge.to as usize];
    let stop = node.flags & 1 != 0;
    let project = |q: Vec3| {
        let t = g.nearest_t(lane, q);
        (g.edge_point(lane, t), g.edge_direction(lane, t).normalize_or_zero())
    };
    let to = node.position - pos;
    let dist = to.length();
    let (point, dir, u);
    if CRUISE_LOOK < dist {
        let (p, d) = project(pos + to * (CRUISE_LOOK / dist));
        (point, dir) = (p, d);
        u = (p - pos).normalize_or_zero();
    } else {
        u = if 0.001 < dist { to / dist } else { Vec3::ZERO };
        dir = node.tangent;
        point = if stop { node.position - dir * (length + 2.0) } else { node.position };
    }
    let s = g.edge_speed(lane) as f32;
    let mph = 0.44704;
    let mut speed = if !stop || 60.0 <= dist {
        (s * 0.1 + 1.34112).min(CRUISE_MPH.0 * mph).max(CRUISE_MPH.1 * mph)
    } else if dist < CRUISE_LOOK * 2.0 {
        0.0
    } else {
        CRUISE_MPH.1.min(s * 0.1) * 0.5 * mph
    };
    let mut goal = CruiseGoal { point, dir, speed };
    let lane_half = width + 1.0;
    let mut nearest = ((CRUISE_GAP + 20.0) * (CRUISE_GAP + 20.0), None);
    for c in cars {
        let d = c.pos - pos;
        let d2 = d.x * d.x + d.z * d.z;
        if d2 < nearest.0 && 0.0 < d.x * u.x + d.z * u.z {
            let k = (u.x * c.z_row.x + u.z * c.z_row.z).abs();
            if (d.z * u.x - d.x * u.z).abs() < lane_half + k * c.extents.0 + (1.0 - k) * c.extents.1 {
                nearest = (d2, Some(c));
            }
        }
    }
    if let (_, Some(c)) = nearest {
        let (p, d) = project(c.pos - u * (c.extents.1 + length + CRUISE_GAP));
        speed = if c.z_row.dot(z_row) < 0.0 { 0.0 } else { c.vel.length() };
        goal = CruiseGoal { point: p, dir: d, speed };
    }
    goal
}

/// FUN_0040DAE8 (behaviour 3's vt+0x34, running): false without a lane; true until the cop is within 10 m
/// (DAT_00618BA4, x-z) of the lane's end vertex. There: a vertex with no edges out ends the lane (none, false); a
/// stop vertex (flag bit 0) waits (true) until within 4 m and at most 13.4112 m/s; then the next lane is
/// `first + (count · (draw & 0xFF)) >> 8` with `draw` the simulation LCG's `seed >> 16` (true).
pub fn cruise_advance(g: &RoadGraph, lane: &mut Option<u16>, pos: Vec3, speed: f32, draw: &mut dyn FnMut() -> u32) -> bool {
    let Some(l) = *lane else { return false };
    let v = &g.vertices[g.edges[l as usize].to as usize];
    let d2 = (v.position.x - pos.x).powi(2) + (v.position.z - pos.z).powi(2);
    if CRUISE_TURN * CRUISE_TURN < d2 {
        return true;
    }
    if v.edge_count == 0 {
        *lane = None;
        return false;
    }
    if v.flags & 1 != 0 && (16.0 < d2 || 13.4112 < speed) {
        return true;
    }
    let r = draw() & 0xFF;
    *lane = Some(v.first_edge.wrapping_add(((v.edge_count as u32 * r) >> 8) as u16));
    true
}

/// FUN_004124D0 (path vt+0x28) → FUN_0040DEA8 in state 3: the centre of the route walk's current node's intersection
/// (road +0x08 / +0x0C, y 0; FUN_00408AA0 → FUN_00408A00); None (the zero point) in other states or without a node.
pub fn route_point(g: &RoadGraph, state: u8, walk: Option<&RouteWalk>) -> Option<Vec3> {
    if state != 3 {
        return None;
    }
    let walk = walk?;
    let node = walk.route.nodes.get(walk.current()?)?;
    let c = g.roads.get(node.road as usize)?.centre;
    Some(Vec3::new(c[0], 0.0, c[1]))
}

/// FUN_0040DF10 (behaviour 4's vt+0x34, running): false without a lane; true until the cop is within 10 m (x-z) of
/// the lane's end vertex. There: no edges out ends the lane (false); a stop vertex (flag bit 0) still ahead along the
/// racer's heading +0xEC (x-z dot > 0) waits (true); else with the route point (`route_point`) FUN_00504BE8 picks
/// the next lane — none when the point is outside the routing bounds, the single edge out, or the edge out with the
/// fewest route hops (`route_hops`, below FLT_MAX); none ends the lane (false).
pub fn cruise4_advance(g: &RoadGraph, lane: &mut Option<u16>, pos: Vec3, heading: Vec3, point: Option<Vec3>) -> bool {
    let Some(l) = *lane else { return false };
    let v = &g.vertices[g.edges[l as usize].to as usize];
    let (dx, dz) = (v.position.x - pos.x, v.position.z - pos.z);
    if CRUISE_TURN * CRUISE_TURN < dx * dx + dz * dz {
        return true;
    }
    if v.edge_count == 0 {
        *lane = None;
        return false;
    }
    if v.flags & 1 != 0 && 0.0 < dx * heading.x + dz * heading.z {
        return true;
    }
    let next = point.and_then(|p| {
        let r = &g.routing;
        if p.x < r.min.x || r.max.x <= p.x || p.z < r.min.z || r.max.z <= p.z {
            return None;
        }
        if v.edge_count == 1 {
            return Some(v.first_edge);
        }
        let mut best = (None, f32::MAX);
        for k in 0..v.edge_count as u16 {
            let d = route_hops(g, v.first_edge + k, p);
            if d < best.1 {
                best = (Some(v.first_edge + k), d);
            }
        }
        best.0
    });
    *lane = next;
    next.is_some()
}

/// DAT_00618BA4: the turn radius of the cruise (m).
pub const CRUISE_TURN: f32 = 10.0;

/// Who a cop chases (+0x218): the player (vt+0x20 = 0) or an AI racer (vt+0x20 = 1) by opponent index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetId {
    Player,
    Racer(usize),
}

/// A car the cop can watch or chase, as FUN_00411570 / FUN_00412538 read it.
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub id: TargetId,
    pub pos: Vec3,
    pub vel: Vec3,
    pub z_row: Vec3,
    /// Not in free driving (car +0x15C neither 0 nor bit 8).
    pub busy: bool,
    /// Its powerup is Stealth (4).
    pub stealth: bool,
    /// A local player's car (FUN_00412538's first loop, +0x1DC = 1); the AI racers are its second.
    pub local: bool,
    /// The watch may take it (a player's vt+0x34; a racer's record +0x84 ≠ 3).
    pub live: bool,
}

impl Candidate {
    /// Whether the watch looks at the car (FUN_00412538): a local player under Stealth is passed over, an AI racer is not.
    fn watched(&self) -> bool {
        self.live && !(self.local && self.stealth)
    }
}

/// The cop itself this frame.
#[derive(Clone, Copy, Debug)]
pub struct CopCar {
    pub pos: Vec3,
    pub rot: Mat3,
    pub vel: Vec3,
    /// FUN_003FC4C8.
    pub speed: f32,
    /// Car +0x6C.
    pub steer: f32,
    /// Path +0x90 / +0x94.
    pub width: f32,
    pub length: f32,
}

/// What the cop's behaviour asks of the driver this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CopDrive {
    /// FUN_003FB670 (or behaviour 0): the goal is the car itself at speed 0.
    Stop,
    /// vt+0x18's goal with the speed scale (+0xE4) and floor (+0xE8).
    Goal(Goal),
    /// vt+0x1C's waypoints: the chase planner's route (`CopAi::planner.route`).
    Route,
}

/// The speech event ids the cops raise (FUN_001A4C18's cases; audio.md "Speech triggers").
pub const SPEECH_DETAIN: u8 = 0x25;
pub const SPEECH_WARNING: u8 = 0x26;
pub const SPEECH_REQUEST_BACKUP: u8 = 0x27;
pub const SPEECH_RESPONDING: u8 = 0x28;
pub const SPEECH_ENTERING_PURSUIT: u8 = 0x29;
pub const SPEECH_LOSES_PLAYER: u8 = 0x2A;

/// DAT_00618BE8: a cop with no target in state 2 resets once every player is this far (x-z, m).
pub const RESET_RANGE: f32 = 500.0;
/// FUN_00412CA0's 300 m (90000 squared): how far the player must be and where the new spot starts.
pub const RELOCATE_RANGE: f32 = 300.0;

/// FUN_00412CA0's search: the roads from the player toward `destination` (FUN_00506BE8 with the player's forward −z),
/// from the second on; for each that is not an intersection (kind 1 / 5), its edges in order: the first whose start
/// vertex lies within 300 m of the player and its end vertex beyond (3-D) and outside every `CopImmune` circle
/// (FUN_00401A38, x-z) gives the spot: the end vertex, with the car's z row the unit vector from it back to the start
/// vertex.
pub fn relocation_spot(g: &RoadGraph, player: Vec3, player_z_row: Vec3, destination: Vec3, immune: &[(Vec3, f32)]) -> Option<(Vec3, Vec3)> {
    let roads = g.route_roads(player, -player_z_row, destination, 20)?;
    let r2 = RELOCATE_RANGE * RELOCATE_RANGE;
    for &road in roads.iter().skip(1).take(19) {
        if g.is_intersection(road) {
            continue;
        }
        for &e in &g.roads[road as usize].edges {
            let edge = &g.edges[e as usize];
            let (a, b) = (g.vertices[edge.from as usize].position, g.vertices[edge.to as usize].position);
            let clear = immune.iter().all(|(c, r)| r * r <= (c.x - b.x).powi(2) + (c.z - b.z).powi(2));
            if (a - player).length_squared() < r2 && r2 < (b - player).length_squared() && clear {
                return Some((b, (a - b).normalize_or_zero()));
            }
        }
    }
    None
}

/// What the world offers a cop for FUN_00412CA0 / the reset: each player's position and z row, the race's vt+0xF0
/// point for player 0 (None when the race gives none) and the `CopImmune` circles.
#[derive(Clone, Copy, Debug)]
pub struct CopWorld<'a> {
    pub players: &'a [(Vec3, Vec3)],
    pub destination: Option<Vec3>,
    pub immune: &'a [(Vec3, f32)],
}

/// One step's requests from `CopAi::step`.
#[derive(Clone, Debug, PartialEq)]
pub struct CopStep {
    pub drive: CopDrive,
    /// State 7: the body velocity FUN_0057C108 sets.
    pub velocity: Option<Vec3>,
    /// FUN_00412B78: the target's wanted record for `backup_targets`.
    pub backup: Option<(TargetId, u8)>,
    /// FUN_00412CA0: place the car here (position, z row) with zero velocity (FUN_003FC5B0).
    pub place: Option<(Vec3, Vec3)>,
    /// Speech events raised this step (FUN_001A4660, all with the heli flag 0; `sound::speech_event`).
    pub speech: Vec<u8>,
}

/// A cop path (FUN_00411000) with its pursuit state (+0x1C0), behaviour (+0x174 / +0x178), target (+0x218), timer
/// (+0x220), watch (+0x224), the chase planner, the cruise lane and the engage lead.
#[derive(Clone, Debug)]
pub struct CopAi {
    pub keys: CopKeys,
    pub state: u8,
    pub behaviour: u8,
    pub flags: u32,
    pub target: Option<TargetId>,
    /// +0x21C: the target's offence level, copied with +0x218 (0 without a target); a new target must beat it.
    pub level: u8,
    pub timer: f32,
    pub watch: Watch,
    pub planner: ChasePlanner,
    pub lane: Option<u16>,
    pub lead: f32,
    /// Behaviour 5's remembered goal +0x15C..+0x170 (point, direction).
    pub chase_goal: Option<(Vec3, Vec3)>,
    /// Racer +0x72: the `.rac` record +1 (set unless `DisabledAtStart` is 1).
    pub enabled: bool,
    /// The path's route walk +0x10 (the record's `Route`, +0x1D0; FUN_00407D80 resets it).
    pub walk: Option<RouteWalk>,
    route: Option<(Route, i32)>,
    /// A behaviour whose enter waits for the first step (it needs the road graph and the car).
    pending: Option<u8>,
    /// The `.rac` record's +9 is clear (`NonCompetitorAI` given): FUN_00402170 resets such cops.
    pub non_competitor: bool,
}

impl CopAi {
    /// FUN_004111B0(…, 1) from the race start's racer reset FUN_00402038 → FUN_00402F08: an enabled cop (racer
    /// +0x72) starts in state 3 with behaviour 4 (entered on the first step), else state 1 with behaviour 0; no
    /// target; the route walk reset (FUN_00407D80). The start hold (+0x14 = the `PreRacePath`, state 9) never applies:
    /// no shipped race has one.
    pub fn new(keys: CopKeys) -> CopAi {
        CopAi::with_route(keys, false, None)
    }

    pub fn with_route(keys: CopKeys, enabled: bool, route: Option<(Route, i32)>) -> CopAi {
        let walk = route.clone().map(|(r, laps)| RouteWalk::new(r, laps));
        let (state, pending) = if enabled { (3, Some(4)) } else { (1, None) };
        CopAi { keys, state, behaviour: 0, flags: 0, target: None, level: 0, timer: 0.0, watch: Watch::default(), planner: ChasePlanner::default(), lane: None, lead: 1.0, chase_goal: None, enabled, walk, route, pending, non_competitor: false }
    }

    /// FUN_003FC380: a switch only when the behaviour changes; the new one's enter runs (5: the planner reset
    /// FUN_0040EA88; 6: the lead FUN_0040A508; 3: the lane FUN_0040CFE8).
    fn select(&mut self, behaviour: u8, flags: u32, g: Option<&RoadGraph>, pos: Vec3, rand01: &mut dyn FnMut() -> f32) {
        if self.behaviour == behaviour {
            return;
        }
        self.behaviour = behaviour;
        self.flags = flags;
        match behaviour {
            3 => self.lane = g.and_then(|g| cruise_lane_nearest(g, pos)),
            // FUN_0040DCE0: the walk moves on (FUN_00408AE0, a draw), then the lane toward its point (path vt+0x28;
            // the zero point without one).
            4 => {
                if let Some(w) = &mut self.walk {
                    w.advance(rand01());
                }
                let point = g.and_then(|g| route_point(g, self.state, self.walk.as_ref())).unwrap_or(Vec3::ZERO);
                self.lane = g.and_then(|g| cruise_lane_toward(g, pos, point));
            }
            5 => {
                self.planner.reset();
                self.chase_goal = None;
            }
            6 => self.lead = engage_lead(flags, if flags & 0x10 != 0 { rand01() } else { 0.0 }),
            _ => {}
        }
    }

    pub fn non_competitor(mut self, yes: bool) -> CopAi {
        self.non_competitor = yes;
        self
    }

    /// FUN_004111B0(…, 0), from FUN_00402170 (the pre-race camera start and the race outro FUN_003DF7B0) on cops
    /// whose record +9 is clear: state 1 with behaviour 0, no target, the route walk reset (FUN_00407D80); racer
    /// +0x72 (`enabled`) is kept.
    pub fn reset_idle(&mut self) {
        let mut fresh = CopAi::with_route(self.keys, false, self.route.clone());
        fresh.enabled = self.enabled;
        fresh.non_competitor = self.non_competitor;
        *self = fresh;
    }

    /// Race trigger kind 16's prepare FUN_004113E0: state 0, behaviour 0 (a forced switch, FUN_003FC3D8; behaviour 0
    /// has no enter), the route walk pointer +0x10 back to the route +0x1D0 (the walk itself is not reset).
    pub fn trigger_park(&mut self) {
        self.state = 0;
        self.behaviour = 0;
        self.flags = 0;
        self.pending = None;
    }

    /// Race trigger kind 16's fire on a cop: FUN_00411458 (every mode but 3; the shipped events use 4 and −1):
    /// state 3 and behaviour 4 forced (FUN_003FC3D8, its enter FUN_0040DCE0 on the next step), +0x10 = +0x1D0.
    /// Mode 3 (FUN_00411498: state 8 with behaviour 1 and the walk reset, or without a route state 6 with behaviour
    /// 5) does not occur in the shipped races and is taken as FUN_00411458 here.
    pub fn trigger_patrol(&mut self) {
        self.state = 3;
        self.behaviour = u8::MAX;
        self.pending = Some(4);
    }

    /// FUN_00411520: no target or level, state 2, the watch reset (FUN_0040FC30), behaviour 3 (a forced switch,
    /// FUN_003FC3D8).
    fn give_up(&mut self, g: Option<&RoadGraph>, pos: Vec3, rand01: &mut dyn FnMut() -> f32) {
        self.target = None;
        self.level = 0;
        self.state = 2;
        self.watch = Watch::default();
        self.behaviour = u8::MAX;
        self.select(3, 0, g, pos, rand01);
    }

    /// FUN_00412BC0(cop, record), the backup handed to this cop: true when it already chases the record's car, or
    /// takes it (+0x218 / +0x21C = the record) when its level is below the record's, it is not in state 7 and its
    /// car is live (`live`: its vt+0x34, car +0x15C == 0).
    pub fn take_backup(&mut self, record: (TargetId, u8), live: bool) -> bool {
        if self.target == Some(record.0) {
            return true;
        }
        if record.1 <= self.level || self.state == 7 || !live {
            return false;
        }
        (self.target, self.level) = (Some(record.0), record.1);
        true
    }

    /// One frame of the cop path's vt+0x44 (FUN_00411570, the watch FUN_00412538 first) and the behaviour's goal
    /// (FUN_003FA988 step 3). `draw` is the simulation LCG (`(seed >> 16) & 0x7FFF`), `rand01` the same as a fraction,
    /// `cars` every player and AI racer, `neighbours` the cars near the cop (the cruise's lane check), `players` the
    /// player count. Returns the drive request and, in state 7, the body velocity FUN_0057C108 sets.
    /// `wanted` is the shared wanted table (0x6D4F50), `cops` every listed cop (0x7141E8 order) with this one at
    /// `index`. The third result is a backup request (FUN_00412B78: the target's wanted record) for the caller to hand
    /// out with `backup_targets`.
    /// `world` feeds state 2's relocation (FUN_00412CA0, with `RespawnCop`) and its reset.
    #[allow(clippy::too_many_arguments)]
    /// Behaviours 3 / 4 (the cruise and the patrol): their goal for this frame, or the stop.
    fn cruise_drive(&mut self, g: Option<&RoadGraph>, me: &CopCar, neighbours: &[Neighbour], draw: &mut dyn FnMut() -> u32) -> CopDrive {
        let z_row = me.rot.z_axis;
        let Some(g) = g else { return CopDrive::Stop };
        let advanced = if self.behaviour == 4 {
            let heading = crate::avoid::racer_heading(z_row, me.steer, me.vel);
            let point = route_point(g, self.state, self.walk.as_ref());
            cruise4_advance(g, &mut self.lane, me.pos, heading, point)
        } else {
            cruise_advance(g, &mut self.lane, me.pos, me.speed, draw)
        };
        if !advanced {
            return CopDrive::Stop;
        }
        let c = cruise_goal(g, self.lane.unwrap(), me.pos, z_row, me.width, me.length, neighbours);
        CopDrive::Goal(Goal { point: c.point, dir: c.dir, speed: 0.0, floor: c.speed })
    }

    /// The held cop's frame in states 3 / 8 (cop path vt+0x18 FUN_004112F8 → FUN_003FA988): the current behaviour's
    /// goal only — the pursuit step vt+0x44 (FUN_00411570) belongs to the racer update FUN_00403450, which a held
    /// racer skips. Behaviours other than 3 / 4 have no goal without a target here (the stop, FUN_003FB670).
    pub fn held_step(&mut self, g: Option<&RoadGraph>, me: &CopCar, neighbours: &[Neighbour], draw: &mut dyn FnMut() -> u32, rand01: &mut dyn FnMut() -> f32) -> CopDrive {
        if let Some(b) = self.pending.take() {
            self.behaviour = u8::MAX;
            self.select(b, 0, g, me.pos, rand01);
        }
        match self.behaviour {
            3 | 4 => self.cruise_drive(g, me, neighbours, draw),
            _ => CopDrive::Stop,
        }
    }

    pub fn step(
        &mut self,
        g: Option<&RoadGraph>,
        me: &CopCar,
        cars: &[Candidate],
        neighbours: &[Neighbour],
        players: usize,
        dt: f32,
        draw: &mut dyn FnMut() -> u32,
        rand01: &mut dyn FnMut() -> f32,
        wanted: &mut Wanted,
        cops: &[CopView],
        index: usize,
        world: &CopWorld,
    ) -> CopStep {
        if let Some(b) = self.pending.take() {
            self.behaviour = u8::MAX;
            self.select(b, 0, g, me.pos, rand01);
        }
        let target = self.target.and_then(|t| cars.iter().find(|c| c.id == t).copied());
        if self.target.is_some() && target.is_none() {
            self.give_up(g, me.pos, rand01);
        }
        // FUN_00412538: the sweep and up to 8 candidates seen (the players, then unless `AttackPlayersOnly` the AI
        // racers); without a target each in turn becomes it when its offence beats +0x21C (recorded in the wanted
        // table, FUN_004013B8), or when its wanted record's level does (at its current offence); +0x220 counts up with
        // a target, else 0.
        if self.watch.update(self.state, me.pos, me.rot, target.map(|t| t.pos), dt) {
            if self.target.is_none() {
                let seen = cars
                    .iter()
                    // Only the players' loop leaves out a car in Stealth.
                    .filter(|c| c.watched() && self.watch.sees(c.pos))
                    .filter(|c| !self.keys.players_only || c.local)
                    .take(8);
                for c in seen {
                    let level = g.map_or(0, |g| offence(g, c.pos, c.vel, c.z_row, c.id != TargetId::Player));
                    if self.level < level {
                        (self.target, self.level) = (Some(c.id), level);
                        wanted.record(c.id, level);
                    } else if wanted.level(c.id).is_some_and(|l| self.level < l) {
                        (self.target, self.level) = (Some(c.id), level);
                    }
                }
                self.timer = 0.0;
            } else {
                self.timer += dt;
            }
        }
        let target = self.target.and_then(|t| cars.iter().find(|c| c.id == t).copied());
        let mut backup = None;
        let mut place = None;
        let mut speech = Vec::new();
        // FUN_00411570 without a target: only state 2 acts. With `RespawnCop`, FUN_00412CA0 (player 0: one player,
        // no draw) moves the cop 300 m up the player's road toward the race's point when the player is 300 m away or
        // more (3-D) and the race gives a point; it sets +0x218 to the player and then gives up (FUN_00411520), +0x220
        // = 0. Otherwise, with every player 500 m away (x-z), the racer reset FUN_00402F08 → FUN_004111B0 puts it back
        // in state 1 where it stands.
        if target.is_none() && self.state == 2 {
            let relocated = match (self.keys.respawn, g, world.players.first(), world.destination) {
                (true, Some(g), Some(&(p, z)), Some(dest)) if RELOCATE_RANGE * RELOCATE_RANGE <= (p - me.pos).length_squared() => relocation_spot(g, p, z, dest, world.immune),
                _ => None,
            };
            if let Some(spot) = relocated {
                self.give_up(g, spot.0, rand01);
                self.timer = 0.0;
                place = Some(spot);
            } else if world.players.iter().all(|(p, _)| RESET_RANGE <= ((p.x - me.pos.x).powi(2) + (p.z - me.pos.z).powi(2)).sqrt()) {
                *self = CopAi::with_route(self.keys, self.enabled, self.route.take());
            }
        }
        let mut velocity = None;
        if let Some(t) = target {
            let to = t.pos - me.pos;
            let d = (to.x * to.x + to.z * to.z).sqrt();
            if self.state == 7 {
                let first = engagers_before(cops, index, t.id) == 0;
                let p0 = t.id == TargetId::Player;
                match state7(d, to, t.vel.length(), t.id != TargetId::Player, me.vel, me.steer, t.stealth, t.busy, first, players, p0) {
                    Engaged::Hold => {}
                    Engaged::Box => {
                        self.behaviour = u8::MAX;
                        self.select(6, 0x24, g, me.pos, rand01);
                    }
                    Engaged::Velocity(v) => velocity = Some(v),
                    Engaged::Chase => {
                        self.state = 6;
                        self.select(5, 0, g, me.pos, rand01);
                    }
                    Engaged::GiveUp => self.give_up(g, me.pos, rand01),
                }
            } else {
                let ready = (self.state == 6 && engage_ready(d, me.vel, to)).then(|| {
                    let n = self.keys.tactics.iter().filter(|&&t| t).count();
                    let r = if 1 < n { Some(draw()) } else { None };
                    engage_flags(self.keys.tactics, r, engagers_before(cops, index, t.id), t.id != TargetId::Player)
                });
                match transition(self.state, d, t.busy, t.stealth, self.timer, ready) {
                    Pursuit::Hold => {}
                    Pursuit::Switch { state, behaviour, flags } => {
                        if self.state <= 3 {
                            self.timer = 0.0;
                        }
                        // State 6 → 7 against a player: events 0x29 (`entering_pursuit`) and 0x2C (no handler).
                        if self.state == 6 && state == 7 && t.id == TargetId::Player {
                            speech.push(SPEECH_ENTERING_PURSUIT);
                        }
                        self.state = state;
                        self.select(behaviour, flags, g, me.pos, rand01);
                    }
                    Pursuit::GiveUp => {
                        // State 6 losing a player beyond 300 m: event 0x2A (`loses_player`) first.
                        if self.state == 6 && !t.busy && !t.stealth && PURSUIT_RANGE < d && t.id == TargetId::Player {
                            speech.push(SPEECH_LOSES_PLAYER);
                        }
                        self.give_up(g, me.pos, rand01)
                    }
                }
                // State 6: after 5 s with room for another cop (FUN_00400F98), FUN_00412B78 asks for backup when the
                // target has a wanted record, and +0x220 = 0.
                if self.state == 6 && 5.0 < self.timer && room_for_cop(cops, t.id) {
                    backup = wanted.level(t.id).map(|l| (t.id, l));
                    self.timer = 0.0;
                }
            }
        }
        let target = self.target.and_then(|t| cars.iter().find(|c| c.id == t).copied());
        let z_row = me.rot.z_axis;
        let drive = match (self.behaviour, target) {
            (3 | 4, _) => self.cruise_drive(g, me, neighbours, draw),
            (5, Some(t)) => {
                let tgt = Target { pos: t.pos, vel: t.vel, z_row: t.z_row };
                chase_drive(&mut self.planner, &mut self.chase_goal, g, me, &tgt)
            }
            (6, Some(t)) => {
                let tgt = Target { pos: t.pos, vel: t.vel, z_row: t.z_row };
                // FUN_0040A5B0 with flags 0x60, within √200 m (x-z): below 10 m/s no goal (the cop stops) and, against
                // a player, event 0x25 (`detain`); faster, event 0x26 (`warning`) for a player, then the goal.
                let (dx, dz) = (t.pos.x - me.pos.x, t.pos.z - me.pos.z);
                let (_, v) = tgt.heading();
                let near = self.flags & 0x60 != 0 && dx * dx + dz * dz < 200.0;
                if near && t.id == TargetId::Player {
                    speech.push(if v < 10.0 { SPEECH_DETAIN } else { SPEECH_WARNING });
                }
                if near && v < 10.0 {
                    CopDrive::Stop
                } else {
                    engage_goal(me.pos, me.speed, z_row, &tgt, self.flags, self.lead).map_or(CopDrive::Stop, CopDrive::Goal)
                }
            }
            _ => CopDrive::Stop,
        };
        CopStep { drive, velocity, backup, place, speech }
    }

    /// FUN_00412310: the siren and lights in states 6 and 7.
    pub fn siren(&self) -> bool {
        matches!(self.state, 6 | 7)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outro_idles_an_enabled_cop() {
        let mut ai = CopAi::with_route(CopKeys::default(), true, None).non_competitor(true);
        assert_eq!((ai.state, ai.pending), (3, Some(4)));
        ai.target = Some(TargetId::Player);
        ai.reset_idle();
        assert_eq!((ai.state, ai.behaviour, ai.pending, ai.target), (1, 0, None, None));
        assert!(ai.enabled && ai.non_competitor);
    }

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

    #[test]
    fn chase_goals() {
        // A target 50 m ahead along −z, driving away at 20 m/s: within the lead limit (18.6 m)? No, d = 50 > 18.6:
        // aim at it directly.
        let t = Target { pos: Vec3::new(0.0, 0.0, -50.0), vel: Vec3::new(0.0, 0.0, -20.0), z_row: Vec3::Z };
        assert_eq!(chase_goal(Vec3::ZERO, 20.0, &t), Some(Goal { point: t.pos, dir: Vec3::new(0.0, 0.0, -1.0), speed: 1.0, floor: 0.0 }));
        // Close behind at speed: led back along its heading by −d·v / (v + 5) and offset sideways.
        let t = Target { pos: Vec3::new(0.0, 0.0, -10.0), vel: Vec3::new(0.0, 0.0, -20.0), z_row: Vec3::Z };
        let g = chase_goal(Vec3::ZERO, 20.0, &t).unwrap();
        assert!((g.point - Vec3::new(-0.5, 0.0, -2.0)).length() < 1e-4, "{:?}", g.point);
        assert_eq!(g.dir, Vec3::new(0.0, 0.0, -1.0));
        // Far: the route.
        let t = Target { pos: Vec3::new(0.0, 0.0, -200.0), vel: Vec3::ZERO, z_row: Vec3::Z };
        assert_eq!(chase_goal(Vec3::ZERO, 20.0, &t), None);
    }

    #[test]
    fn engaged_cop() {
        let v = Vec3::new(0.0, 0.0, -20.0);
        // 45 m behind a 20 m/s target dead ahead: the velocity is set along the cop's heading, 20 · 1.65.
        match state7(45.0, Vec3::new(0.0, 0.0, -45.0), 20.0, false, v, 0.0, false, false, true, 1, true) {
            Engaged::Velocity(w) => assert!((w - Vec3::new(0.0, 0.0, -33.0)).length() < 1e-4),
            e => panic!("{e:?}"),
        }
        assert_eq!(state7(45.0, Vec3::new(0.0, 0.0, -45.0), 20.0, false, v, 0.1, false, false, true, 1, true), Engaged::Hold);
        // 20° off the velocity is outside the 0.986 cone.
        let off = Vec3::new(45.0 * 20f32.to_radians().sin(), 0.0, -45.0 * 20f32.to_radians().cos());
        assert_eq!(state7(45.0, off, 20.0, false, v, 0.0, false, false, true, 1, true), Engaged::Chase);
        assert_eq!(state7(10.0, off, 0.5, false, v, 0.0, false, false, true, 1, true), Engaged::Box);
        assert_eq!(state7(10.0, off, 0.5, false, v, 0.0, false, true, true, 1, false), Engaged::Hold);
        let t = Some(TargetId::Player);
        let cops = [CopView { state: 7, target: t, running: true }, CopView { state: 6, target: t, running: true }, CopView { state: 4, target: t, running: false }];
        assert_eq!((engagers_before(&cops, 1, TargetId::Player), engagers_before(&cops, 0, TargetId::Player)), (1, 0));
        assert!(room_for_cop(&cops, TargetId::Player));
        // The wanted table keeps the higher level; backup goes to cops below the record's level, not in state 7.
        let mut w = Wanted::default();
        w.record(TargetId::Player, 1);
        w.record(TargetId::Player, 3);
        w.record(TargetId::Player, 2);
        assert_eq!(w.level(TargetId::Player), Some(3));
        let mut other = CopAi::new(CopKeys::default());
        other.state = 2;
        assert!(!other.take_backup((TargetId::Player, 3), false));
        assert!(other.take_backup((TargetId::Player, 3), true) && other.level == 3);
        other.state = 7;
        assert!(!other.take_backup((TargetId::Racer(1), 4), true));
        assert_eq!(backup_candidates(0, &[(0, 6, Vec3::ZERO), (1, 1, Vec3::ZERO), (2, 2, Vec3::new(500.0, 0.0, 0.0)), (3, 3, Vec3::new(2000.0, 0.0, 0.0))], Vec3::ZERO), vec![2]);
    }

    /// FUN_00412538: Stealth hides a local player's car from the watch, not an AI racer's.
    #[test]
    fn stealth_hides_players_only_from_the_watch() {
        let car = |local, stealth, live| Candidate { id: TargetId::Player, pos: Vec3::ZERO, vel: Vec3::ZERO, z_row: Vec3::Z, busy: false, stealth, local, live };
        assert!(car(true, false, true).watched());
        assert!(!car(true, true, true).watched());
        assert!(car(false, true, true).watched());
        assert!(!car(false, false, false).watched());
    }

    #[test]
    fn cop_spots_and_chases_a_speeder() {
        let mut cop = CopAi::new(CopKeys { tactics: [true; 4], ..Default::default() });
        let me = CopCar { pos: Vec3::ZERO, rot: Mat3::IDENTITY, vel: Vec3::ZERO, speed: 0.0, steer: 0.0, width: 1.0, length: 2.5 };
        // No graph: the offence test sees no road, so nobody offends and the cop stays parked.
        let player = Candidate { id: TargetId::Player, pos: Vec3::new(0.0, 0.0, -25.0), vel: Vec3::new(0.0, 0.0, -50.0), z_row: Vec3::Z, busy: false, stealth: false, local: true, live: true };
        let (mut seed, mut r01) = (1u32, || 0.5f32);
        let mut wanted = Wanted::default();
        let players = [(Vec3::new(0.0, 0.0, -25.0), Vec3::Z)];
        let world = CopWorld { players: &players, destination: None, immune: &[] };
        let mut draw = || { seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3); (seed >> 16) & 0x7FFF };
        let CopStep { drive: d, velocity: v, .. } = cop.step(None, &me, &[player], &[], 1, 1.0 / 60.0, &mut draw, &mut r01, &mut wanted, &[], 0, &world);
        assert_eq!((d, v, cop.state, cop.target), (CopDrive::Stop, None, 1, None));
        // Given a target 25 m away it starts the chase in state 6 with behaviour 5's direct goal (the lead branch).
        cop.target = Some(TargetId::Player);
        let CopStep { drive: d, .. } = cop.step(None, &me, &[player], &[], 1, 1.0 / 60.0, &mut draw, &mut r01, &mut wanted, &[], 0, &world);
        assert_eq!((cop.state, cop.behaviour), (6, 5));
        let tgt = Target { pos: player.pos, vel: player.vel, z_row: player.z_row };
        assert_eq!(d, CopDrive::Goal(chase_goal(me.pos, 0.0, &tgt).unwrap()));
        // Within 30 m state 6 engages (state 7, behaviour 6); the siren is on.
        let s = cop.step(None, &me, &[player], &[], 1, 1.0 / 60.0, &mut draw, &mut r01, &mut wanted, &[], 0, &world);
        assert_eq!((cop.state, cop.behaviour, cop.siren()), (7, 6, true));
        assert_eq!(s.speech, vec![SPEECH_ENTERING_PURSUIT]);
        // Stealth gives up: state 2, cruising (behaviour 3; no graph, so it stops).
        let hidden = Candidate { stealth: true, ..player };
        cop.step(None, &me, &[hidden], &[], 1, 1.0 / 60.0, &mut draw, &mut r01, &mut wanted, &[], 0, &world);
        assert_eq!((cop.state, cop.behaviour, cop.target), (2, 3, None));
        // With no target in state 2 and the player 500 m away, the cop resets to its watch state 1.
        let far = [(Vec3::new(0.0, 0.0, -600.0), Vec3::Z)];
        let away = CopWorld { players: &far, destination: None, immune: &[] };
        cop.step(None, &me, &[hidden], &[], 1, 1.0 / 60.0, &mut draw, &mut r01, &mut wanted, &[], 0, &away);
        assert_eq!((cop.state, cop.behaviour), (1, 0));
    }

    #[test]
    fn engage_flag_pick() {
        let all = [true; 4];
        // Draw 2 of 4: the third tactic (nudge); the first engager gets 0x40.
        assert_eq!(engage_flags(all, Some(2), 0, false), 0x44);
        assert_eq!(engage_flags(all, Some(3), 1, false), 0x21);
        assert_eq!(engage_flags(all, Some(0), 1, false), 0x1A0);
        assert_eq!(engage_flags(all, Some(1), 0, true), 0x140);
        // One tactic (block) and no draw; none at all ends on the fourth byte (ram).
        assert_eq!(engage_flags([false, true, false, false], None, 0, false), 0x50);
        assert_eq!(engage_flags([false; 4], None, 0, false), 0x41);
    }

    #[test]
    fn engage_tactics() {
        // The cop at the origin facing −z (z row +z); the target 10 m ahead, driving away along −z at 20 m/s.
        let t = Target { pos: Vec3::new(0.0, 0.0, -10.0), vel: Vec3::new(0.0, 0.0, -20.0), z_row: Vec3::Z };
        // Follow: one second ahead.
        let g = engage_goal(Vec3::ZERO, 20.0, Vec3::Z, &t, 1, 1.0).unwrap();
        assert_eq!((g.point, g.speed), (Vec3::new(0.0, 0.0, -30.0), 1.0));
        // 0x100: moving away, aimed 50 m past the target, full speed.
        let g = engage_goal(Vec3::ZERO, 20.0, Vec3::Z, &t, 0x120, 1.0).unwrap();
        assert_eq!((g.point.z, g.speed), (-60.5, 1.0));
        // Cut-offs need the race goal: none.
        assert_eq!(engage_goal(Vec3::ZERO, 20.0, Vec3::Z, &t, 0x28, 1.0), None);
        assert_eq!(engage_lead(0x10, 0.5), 10.0);
        // Alongside: target 1 m ahead, 2 m to the side, same speed and heading.
        let (v, tv) = (Vec3::new(0.0, 0.0, -20.0), Vec3::new(0.0, 0.0, -20.0));
        assert!(alongside(Vec3::ZERO, v, Vec3::new(2.0, 0.0, -1.0), tv, false));
        assert!(!alongside(Vec3::ZERO, v, Vec3::new(2.0, 0.0, -10.0), tv, false));
        assert!(!alongside(Vec3::ZERO, v * 0.5, Vec3::new(2.0, 0.0, -1.0), v * 0.5, false));
    }

    #[test]
    fn relocation_on_atlanta() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(path) else { return };
        // From the blitz race's cop corner toward points 1 km off in eight directions: every spot found lies on the
        // 300 m ring's far side, outside an immune circle placed on it.
        let player = Vec3::new(-291.0, 7.0, 639.0);
        let mut found = 0;
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let fwd = Vec3::new(a.sin(), 0.0, a.cos());
            let dest = player + fwd * 1000.0;
            if let Some((spot, z)) = relocation_spot(&g, player, -fwd, dest, &[]) {
                found += 1;
                let d = (spot - player).length();
                assert!(RELOCATE_RANGE < d && d < 1000.0, "{spot:?} {d}");
                assert!((z.length() - 1.0).abs() < 1e-4);
                assert_ne!(relocation_spot(&g, player, -fwd, dest, &[(spot, 5.0)]).map(|o| o.0), Some(spot));
            }
        }
        assert!(0 < found);
    }

    #[test]
    fn chase_fallback_on_atlanta() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(path) else { return };
        // The blitz cop's spot, the target 400 m back up the road: a vertex of the edge under the cop, remembered.
        let cop = Vec3::new(-380.4, 7.15, 547.4);
        let target = Vec3::new(-100.0, 7.0, 830.0);
        let mut mem = None;
        let goal = chase_fallback(&g, cop, Vec3::Z, target, &mut mem, None);
        let e = g.nearest_edge_in_cell(cop, f32::MAX, ROAD_HEIGHT_TOLERANCE).unwrap();
        let (a, b) = (g.vertices[g.edges[e as usize].from as usize].position, g.vertices[g.edges[e as usize].to as usize].position);
        assert!(goal.point == a || goal.point == b || goal.point == (a + b) * 0.5, "{goal:?}");
        assert!(0.5 <= goal.speed && mem.is_some());
        // Remembered: the same goal again, cleared once within 4 m.
        assert_eq!(chase_fallback(&g, cop, Vec3::Z, target, &mut mem, None).point, goal.point);
        chase_fallback(&g, goal.point, Vec3::Z, target, &mut mem, None);
        assert!(mem.is_none());
        // Two window points: the first at y 0, speed 0.
        let w = chase_fallback(&g, cop, Vec3::Z, target, &mut None, Some((Vec3::new(1.0, 5.0, 2.0), Vec3::new(1.0, 5.0, 12.0))));
        assert_eq!((w.point, w.dir, w.speed), (Vec3::new(1.0, 0.0, 2.0), Vec3::Z, 0.0));
    }

    #[test]
    fn enabled_cop_patrols_on_atlanta() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(path) else { return };
        // An enabled cop with an empty route: state 3, behaviour 4 entered on the first step, a lane toward the zero
        // point, driven as a cruise goal.
        let mut cop = CopAi::with_route(CopKeys::default(), true, Some((Route::default(), 1)));
        assert_eq!((cop.state, cop.behaviour), (3, 0));
        let pos = Vec3::new(-380.4, 7.15, 547.4);
        let me = CopCar { pos, rot: Mat3::IDENTITY, vel: Vec3::ZERO, speed: 0.0, steer: 0.0, width: 1.0, length: 2.5 };
        let players = [(Vec3::new(2000.0, 0.0, 2000.0), Vec3::Z)];
        let world = CopWorld { players: &players, destination: None, immune: &[] };
        let (mut seed, mut r01) = (1u32, || 0.5f32);
        let mut draw = || { seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3); (seed >> 16) & 0x7FFF };
        let step = cop.step(Some(&g), &me, &[], &[], 1, 1.0 / 60.0, &mut draw, &mut r01, &mut Wanted::default(), &[], 0, &world);
        assert_eq!((cop.state, cop.behaviour), (3, 4));
        assert!(cop.lane.is_some() && matches!(step.drive, CopDrive::Goal(_)), "{step:?}");
        // At the lane's end the empty route gives no point: the lane ends.
        let end = g.vertices[g.edges[cop.lane.unwrap() as usize].to as usize].position;
        assert!(!cruise4_advance(&g, &mut cop.lane, end, Vec3::Z, None) && cop.lane.is_none());
    }

    #[test]
    fn cruise_on_atlanta() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(path) else { return };
        // A long edge without a stop at its end: from its start the goal lies 7.5 m along it at 45 mph.
        let lane = (0..g.edges.len() as u16).find(|&e| 50.0 < g.edges[e as usize].length() && g.vertices[g.edges[e as usize].to as usize].flags & 1 == 0).unwrap();
        let start = g.vertices[g.edges[lane as usize].from as usize].position;
        let goal = cruise_goal(&g, lane, start, Vec3::Z, 1.0, 2.5, &[]);
        assert!(((goal.point - start).length() - 7.5).abs() < 1.0, "{:?}", goal);
        assert!((goal.speed - 45.0 * 0.44704).abs() < 1e-4);
        // A car 10 m ahead in the lane facing the same way at 5 m/s: the goal drops behind it at its speed.
        let ahead = g.edge_point(lane, g.nearest_t(lane, start + (goal.point - start).normalize() * 10.0));
        let car = Neighbour { pos: ahead, z_row: Vec3::Z, extents: (1.0, 2.0), vel: Vec3::new(5.0, 0.0, 0.0) };
        let goal = cruise_goal(&g, lane, start, Vec3::Z, 1.0, 2.5, &[car]);
        assert!((goal.speed - 5.0).abs() < 1e-4 && (goal.point - start).length() < 10.0, "{:?}", goal);
        // The lane pick: the start's own road edge, and a route-hop pick toward a far point.
        assert!(cruise_lane_nearest(&g, start).is_some());
        let far = g.vertices[g.edges[g.edges.len() / 2].from as usize].position;
        assert!(cruise_lane_toward(&g, start, far).is_some());
    }

    #[test]
    fn a_chase_route_on_atlanta() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(path) else { return };
        let r = chase_route(&[3, 7, 9]);
        assert_eq!((r.nodes.len(), r.start(), r.nodes[0].edges.clone(), r.nodes[2].edges.len()), (5, 3, vec![(1.0, -1, 1)], 0));
        // Two intersections' centres a few hundred metres apart: a plan and a drivable route between them.
        let n = g.routing.intersections;
        let centre = |i: usize| Vec3::new(g.roads[i].centre[0], g.vertices[g.edges[g.roads[i].edges[0] as usize].from as usize].position.y, g.roads[i].centre[1]);
        let (a, b) = (0..n).flat_map(|i| (0..n).map(move |j| (i, j))).find(|&(i, j)| {
            let d = (centre(i) - centre(j)).length();
            !g.roads[i].edges.is_empty() && !g.roads[j].edges.is_empty() && 300.0 < d && d < 500.0
        }).unwrap();
        let mut p = ChasePlanner::default();
        let made = p.replan(&g, centre(a), Vec3::Z, centre(b));
        assert!(made, "{:?} {:?}", p.start, p.end);
        assert!(2 <= p.plan.len());
        let route = p.route.as_mut().unwrap();
        // FUN_004191B0's first-plan test keeps the window: the cop stands on the plan's first intersection.
        assert!(!route.done && !route.window.waypoints.is_empty());
        assert!(route.update(&g, centre(a), 0.0, &mut || 0.5).is_some());
        assert!(!route.path_list().is_empty());
        // The same target again: no replan.
        assert!(!p.replan(&g, centre(a), Vec3::Z, centre(b)));
        // A plan of one intersection: its one waypoint is dropped (the test never ends), so the window is empty and
        // the behaviour done, and FUN_0040BA58 leaves the drive to FUN_0040BD20.
        let mut q = ChasePlanner::default();
        if q.replan(&g, centre(b), Vec3::Z, centre(b)) && q.plan.len() == 1 {
            let r = q.route.as_ref().unwrap();
            assert!(r.done && r.window.waypoints.is_empty());
        }
    }

    /// The rival's drive to the Freeway Haul start, San Diego: the plans the game made on PCSX2 (2026-12-22, its own
    /// hookman driver FUN_003FDB60 put on an opponent at these places; opponent-ai.md "A race to the start that stops").
    #[test]
    fn a_race_to_the_start_plans_as_the_game() {
        let path = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/sd/sd_city.aib"));
        if !path.on_disk() {
            return;
        }
        let g = RoadGraph::load(path).unwrap();
        let target = Vec3::new(-2.3, 0.0, -901.3);
        for (x, z, z_row, start, plan) in [
            (-270.0, -836.48, Vec3::Z, 144, vec![144, 36]),
            (-270.0, -838.63, Vec3::NEG_Z, 155, vec![36, 144]),
            (-268.87, -837.5, Vec3::X, 155, vec![36, 144]),
            (-271.13, -837.5, Vec3::NEG_X, 144, vec![144, 36]),
            (-303.0, -856.1, Vec3::NEG_Z, 149, vec![146, 144, 36]),
        ] {
            let mut p = ChasePlanner::default();
            assert!(p.replan(&g, Vec3::new(x, 0.0, z), z_row, target));
            assert_eq!((p.start, p.end, &p.plan), (Some(start), Some(155), &plan), "at {x} {z}");
            assert!(!p.route.unwrap().window.waypoints.is_empty());
        }
    }
}

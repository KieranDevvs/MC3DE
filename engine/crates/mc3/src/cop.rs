//! AI cops in races (GU-63, opponent-ai.md "Cop path", "Cop watch", "Cop pursuit states"): the watch sweep
//! (FUN_00412538 → FUN_0040FC70 / FUN_0040FE70), the offence test (FUN_004010D8 with FUN_00502438) and the pursuit
//! state transitions (FUN_00411570). The behaviours the states select (5 chase, 6 engage, 3 / 4 cruise) are traced
//! but not driven yet, so the engine does not wire this module in.
#![allow(dead_code)]

use crate::ai_route::{AiRoute, linking_roads};
use glam::{Mat3, Vec3};
use mc3_assets::race::{Route, RouteNode};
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

/// State 6's engage test: within 30 m, or the target within 30° of the cop's velocity (FUN_003FC4B8, normalised in
/// 3-D, compared in x / z with the unit 3-D direction to the target).
pub fn engage_ready(d: f32, velocity: Vec3, to_target: Vec3) -> bool {
    if d <= ENGAGE_RANGE {
        return true;
    }
    let f = velocity.normalize_or_zero();
    let u = to_target.normalize_or_zero();
    (ENGAGE_CONE_DEG / 180.0).cos() <= f.x * u.x + f.z * u.z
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
    /// FUN_0040ED98 plans (FUN_00506800 with the heading: the cop's position and −z row, 20 intersections) and
    /// FUN_00408410 builds the route — node i = intersection i with speed scale and speed 1, linked to node i + 1, one
    /// lap — whose walk (FUN_00407D80) starts at node 0. Returns true when a new route was made.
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
        let Some(plan) = graph.plan_route(start, end, Some((cop, -z_row)), 20) else {
            self.start = None;
            self.end = None;
            return false;
        };
        self.plan = plan;
        self.route = AiRoute::new(chase_route(&self.plan), 1, Vec::new(), graph);
        self.route.is_some()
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
    fn a_chase_route_on_atlanta() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(path) else { return };
        let r = chase_route(&[3, 7, 9]);
        assert_eq!((r.nodes.len(), r.start(), r.nodes[0].edges.clone(), r.nodes[2].edges.len()), (5, 3, vec![(1.0, -1, 1)], 0));
        // Two intersections' centres a few hundred metres apart: a plan and a drivable route between them.
        let n = g.routing.intersections;
        let centre = |i: usize| Vec3::new(g.roads[i].unknown_08[0], g.vertices[g.edges[g.roads[i].edges[0] as usize].from as usize].position.y, g.roads[i].unknown_08[1]);
        let (a, b) = (0..n).flat_map(|i| (0..n).map(move |j| (i, j))).find(|&(i, j)| {
            let d = (centre(i) - centre(j)).length();
            !g.roads[i].edges.is_empty() && !g.roads[j].edges.is_empty() && 300.0 < d && d < 500.0
        }).unwrap();
        let mut p = ChasePlanner::default();
        let made = p.replan(&g, centre(a), Vec3::Z, centre(b));
        assert!(made, "{:?} {:?}", p.start, p.end);
        assert!(2 <= p.plan.len());
        let route = p.route.as_mut().unwrap();
        assert!(route.update(&g, centre(a), 0.0, &mut || 0.5).is_some());
        assert!(!route.path_list().is_empty());
        // The same target again: no replan.
        assert!(!p.replan(&g, centre(a), Vec3::Z, centre(b)));
    }
}

//! An opponent's race route (AI-03, opponent-ai.md "Behaviours and route following"): the `.rac` `Route` walk
//! (FUN_00407D80 reset, FUN_00408AE0 next), the route planner that turns intersections, connecting roads and
//! shortcuts into segments of waypoints three route steps ahead (FUN_0040F040 → FUN_0041A258 → FUN_0041B3F0,
//! appended by FUN_0041A9C8; the slots +0x140 shifted by FUN_0041A768), and the
//! race-route behaviour's rolling window of seven waypoints (FUN_004198F0 / FUN_00419C30 / FUN_00419368).
//!
//! The navigator's corridor and spline (FUN_00408FE0, `corridor.rs` / `spline.rs`) turn the window into the racer's goal.

use glam::Vec3;
use mc3_assets::race::{Route, Shortcut};
use mc3_assets::roadgraph::RoadGraph;
use std::collections::{HashSet, VecDeque};

/// A waypoint record (0x24 bytes; FUN_0040F318 reset, FUN_0040F258 / FUN_0040F210 set).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Waypoint {
    /// +0x00 / +0x04: x, z.
    pub x: f32,
    pub z: f32,
    /// +0x08 / +0x0C: the direction: (1, 0) from FUN_0040F258, and for an intersection its ellipse's axis, road +0x10 /
    /// +0x14 (FUN_0040F210).
    pub dir: [f32; 2],
    /// +0x10: the reach radius; +0x14: the half width.
    pub radius: f32,
    pub half_width: f32,
    /// +0x18 / +0x1C: the route node's speed scale and speed.
    pub scale: f32,
    pub speed: f32,
    /// +0x20: stop flag (ends the reach scan); +0x21: kind (0 intersections, 1 roads, 2 shortcuts).
    pub stop: bool,
    pub kind: u8,
}

impl Waypoint {
    fn at(x: f32, z: f32, radius: f32, scale: f32, speed: f32, stop: bool, kind: u8) -> Waypoint {
        Waypoint { x, z, dir: [1.0, 0.0], radius, half_width: radius, scale, speed, stop, kind }
    }

    pub fn position(&self, y: f32) -> Vec3 {
        Vec3::new(self.x, y, self.z)
    }
}

/// The route walk (the 0x30-byte route object: +0x0C the current node, +0x16 the laps left).
#[derive(Clone, Debug)]
pub struct RouteWalk {
    pub route: Route,
    current: Option<usize>,
    laps_left: i32,
    /// Route +0x08: the lap shortcut (FUN_004086A0) the walk takes on a lap change, −1 none.
    pub lap_flag: i16,
    /// Route +0x18: the last ten nodes walked from (newest first, −1 none; FUN_00407E20 clears, FUN_00407E58 pushes).
    history: [i16; 10],
}

impl RouteWalk {
    /// FUN_00407D80: the start node when it has edges, else node 0; laps left = laps − 1.
    pub fn new(route: Route, laps: i32) -> RouteWalk {
        let n = route.start();
        let current = if route.nodes.len() < 3 {
            None
        } else if route.nodes[n].edges.is_empty() {
            Some(0)
        } else {
            Some(n)
        };
        RouteWalk { route, current, laps_left: laps - 1, lap_flag: -1, history: [-1; 10] }
    }

    /// FUN_004089D0: no walk, or a current node without edges with no laps left.
    pub fn ended(&self) -> bool {
        match self.current {
            None => true,
            Some(k) => self.route.nodes.get(k).is_none_or(|n| n.edges.is_empty()) && self.laps_left == 0,
        }
    }

    /// The current node (FUN_00408A00: none past the end).
    pub fn current(&self) -> Option<usize> {
        self.current.filter(|&k| k < self.route.start())
    }

    /// FUN_00408AE0: moves to the next node by a weighted edge choice (r ∈ [0, 1) from the shared LCG; DAT_00618B98
    /// = −1 so the random draw is used). A node without edges, or whose only edge goes to the end while laps remain,
    /// starts the next lap from the start node's target (or node 0, choosing again from it when it is the same
    /// intersection). Returns the taken edge's flag (a shortcut index, −1 none).
    pub fn advance(&mut self, r: f32) -> Option<i16> {
        let cur = self.current?;
        // FUN_00407E58: the node walked from (none past the end) goes first in the history.
        if let Some(k) = self.current() {
            self.history.copy_within(0..9, 1);
            self.history[0] = k as i16;
        }
        let n = self.route.start();
        let mut node = cur;
        let edges = &self.route.nodes[node].edges;
        let to_end_only = edges.len() == 1 && edges[0].2 as usize == n + 1;
        let no_laps = self.laps_left < 1;
        let mut flag = None;
        if edges.is_empty() || (to_end_only && !no_laps) {
            if no_laps {
                self.current = None;
                return None;
            }
            let start = &self.route.nodes[n].edges;
            let again;
            if start.len() == 1 {
                self.current = Some(start[0].2 as usize);
                again = false;
            } else {
                self.current = Some(0);
                again = self.route.nodes[0].road == self.route.nodes[cur].road;
            }
            self.laps_left -= 1;
            if 0 <= self.lap_flag {
                flag = Some(self.lap_flag);
            }
            if !again {
                return flag;
            }
            node = 0;
        }
        let edges = &self.route.nodes[node].edges;
        let mut r = r;
        for (i, &(w, f, to)) in edges.iter().enumerate() {
            r -= w;
            if r <= 0.0 || i + 1 == edges.len() {
                self.current = Some(to as usize);
                flag = Some(f);
                break;
            }
        }
        flag
    }
}

impl RouteWalk {
    /// FUN_00407EA8: back to the history's node whose intersection's centre (road +0x08, FUN_005017E8) is nearest
    /// `p` (x / z), when there is one.
    pub fn nearest_recent(&mut self, graph: &RoadGraph, p: Vec3) {
        let mut best = (f32::MAX, None);
        for &k in self.history.iter().filter(|&&k| 0 <= k) {
            let Some(c) = self.route.nodes.get(k as usize).and_then(|n| graph.roads.get(n.road as usize)).map(|r| r.centre) else { continue };
            let d2 = (p.x - c[0]).powi(2) + (p.z - c[1]).powi(2);
            if d2 < best.0 {
                best = (d2, Some(k as usize));
            }
        }
        if let (_, Some(k)) = best {
            self.current = Some(k);
        }
    }
}

/// A planner segment (0x2C bytes at planner + i · 0x2C): its waypoints (a range of the ring +0x154, +0x00 start,
/// +0x02 count) and cursor (+0x03, None = −1); `junction` marks a road segment (+0x05 = 1) whose road is an
/// intersection (kind 1 / 5) or missing, which FUN_0041A6C8 shifts the steps on entering.
#[derive(Clone, Debug, Default)]
pub struct Segment {
    pub waypoints: Vec<Waypoint>,
    cursor: Option<usize>,
    junction: bool,
    /// A road segment without a road (FUN_00419E98: the walk on a node without an intersection, the start node).
    roadless: bool,
}

/// The route planner: its segments, the current one (+0x134, None = −1), the planned steps (+0x13C) with each one's
/// intersection segment (the slots +0x140, three), and the last intersection and waypoint it emitted.
#[derive(Clone, Debug, Default)]
pub struct Planner {
    pub segments: VecDeque<Segment>,
    current: Option<usize>,
    slots: Vec<usize>,
    last: Option<u16>,
    last_wp: Option<Waypoint>,
}

impl Planner {
    /// FUN_0041A9C8: append, skipping one within 8 m of the last; one more than 1000 m away gets a midpoint first
    /// (radius the smaller, the last one's scale / speed, the new one's kind).
    /// Into the last segment (the ring of 200 never fills with three steps planned).
    fn push(&mut self, w: Waypoint) {
        let Some(seg) = self.segments.back_mut() else { return };
        if let Some(p) = self.last_wp {
            let d2 = (p.x - w.x).powi(2) + (p.z - w.z).powi(2);
            if d2 < 64.0 {
                return;
            }
            if 1e6 < d2 {
                let m = Waypoint::at((p.x + w.x) * 0.5, (p.z + w.z) * 0.5, p.radius.min(w.radius), p.scale, p.speed, false, w.kind);
                seg.waypoints.push(m);
            }
        }
        seg.waypoints.push(w);
        self.last_wp = Some(w);
    }

    /// The planned steps (+0x13C); FUN_0041A698 plans more while it is below three (slot +0x148 = −1).
    pub fn steps(&self) -> usize {
        self.slots.len()
    }

    /// All the waypoints from the current one on.
    #[cfg(test)]
    pub fn queued(&self) -> Vec<Waypoint> {
        let Some(c) = self.current else { return Vec::new() };
        self.segments.iter().skip(c).enumerate().flat_map(|(i, s)| s.waypoints.iter().skip(if i == 0 { s.cursor.unwrap_or(0) } else { 0 }).copied()).collect()
    }

    /// FUN_0041A8E0: the current segment's waypoint at its cursor.
    pub fn take(&self) -> Option<Waypoint> {
        let s = self.segments.get(self.current?)?;
        s.waypoints.get(s.cursor?).copied()
    }

    /// FUN_0041A948: step the cursor, moving through the segments (FUN_00419F78 / FUN_0041A6C8); false at the end.
    pub fn advance(&mut self) -> bool {
        loop {
            let Some(c) = self.current else { return false };
            if Self::next_waypoint(&mut self.segments[c]) {
                return true;
            }
            self.next_segment();
        }
    }

    /// FUN_00419F78: the cursor to 0 from −1 when there are waypoints, else up one while not at the last.
    fn next_waypoint(s: &mut Segment) -> bool {
        match s.cursor {
            None if !s.waypoints.is_empty() => s.cursor = Some(0),
            Some(k) if k + 1 < s.waypoints.len() => s.cursor = Some(k + 1),
            _ => return false,
        }
        true
    }

    /// FUN_0041A6C8: on to the next segment (−1 past the last); entering a junction shifts the steps (FUN_0041A768).
    fn next_segment(&mut self) {
        let Some(c) = self.current else { return };
        if c + 1 < self.segments.len() {
            self.current = Some(c + 1);
            if self.segments[c + 1].junction {
                self.shift();
            }
        } else {
            self.current = None;
        }
    }

    /// FUN_0041A768: drop the segments before the second step's intersection and move the slots down.
    fn shift(&mut self) {
        let Some(&k) = self.slots.get(1) else { return };
        self.segments.drain(..k);
        self.current = self.current.map(|c| c - k);
        self.slots.remove(0);
        for s in &mut self.slots {
            *s -= k;
        }
    }

    /// One route step to intersection `to` with its route node's `stop` flag (FUN_0041A258 / FUN_0041B3F0): a shortcut's nodes after the first
    /// (FUN_0041B648, kind 2), or the road linking the last intersection to this one (FUN_00506D00's first match)
    /// walked lane by lane (FUN_0041B760), then the intersection itself (FUN_0041B5A8: its centre +0x08, axis
    /// +0x10, radius +0x18 and half width +0x1C; the city's `.override` shapes).
    /// Each part is a segment; the intersection's is the step's slot. The first step's waypoint gets the cursor
    /// (FUN_00419F78 on segment 0).
    pub fn step(&mut self, graph: &RoadGraph, (to, stop): (u16, bool), shortcut: Option<&Shortcut>, scale: f32, speed: f32) {
        if let Some(sc) = shortcut {
            self.shortcut(sc);
        } else if let Some(from) = self.last {
            if let Some(road) = linking_road(graph, from, to) {
                self.segments.push_back(Segment::default());
                for w in lane_waypoints(graph, from, road, to, scale, speed) {
                    self.push(w);
                }
            }
        }
        let road = graph.roads.get(to as usize);
        self.segments.push_back(Segment { junction: road.is_none_or(|r| r.kind == 1 || r.kind == 5), ..Default::default() });
        if let Some(r) = road {
            self.push(Waypoint { dir: r.axis, half_width: r.half_width, ..Waypoint::at(r.centre[0], r.centre[1], r.radius, scale, speed, stop, 0) });
        }
        self.slots.push(self.segments.len() - 1);
        if self.slots.len() == 1 {
            self.current = Some(self.segments.len() - 1);
            let s = self.segments.back_mut().expect("pushed");
            Self::next_waypoint(s);
        }
        self.last = Some(to);
        self.skip_roadless_start();
    }

    /// A shortcut's segment (FUN_00419EC8; FUN_0041B648 emits its nodes after the first, kind 2).
    fn shortcut(&mut self, sc: &Shortcut) {
        self.segments.push_back(Segment::default());
        for n in sc.nodes.iter().skip(1) {
            self.push(Waypoint::at(n.x, n.z, n.width, n.scale, 0.0, n.flag, 2));
        }
    }

    /// FUN_0041A258 for a node without an intersection (FUN_00408AA0 null, the walk on the start or the end node): the
    /// taken edge's shortcut first (the run to the finish on most circuits), then an empty roadless segment
    /// (FUN_00419E98) as the step's slot.
    pub fn step_roadless(&mut self, shortcut: Option<&Shortcut>) {
        if let Some(sc) = shortcut {
            self.shortcut(sc);
        }
        self.segments.push_back(Segment { junction: true, roadless: true, ..Default::default() });
        self.slots.push(self.segments.len() - 1);
        if self.slots.len() == 1 {
            self.current = Some(self.segments.len() - 1);
        }
        self.skip_roadless_start();
    }

    /// FUN_0041A258's end at two planned steps: a roadless segment 0 moves the current segment on (FUN_0041A6C8)
    /// and starts its cursor (FUN_00419F78), once more when that finds no waypoint.
    fn skip_roadless_start(&mut self) {
        if self.slots.len() != 2 || !self.segments.front().is_some_and(|s| s.roadless) {
            return;
        }
        for _ in 0..2 {
            self.next_segment();
            let Some(c) = self.current else { return };
            if Self::next_waypoint(&mut self.segments[c]) {
                return;
            }
        }
    }
}

/// FUN_00506D00: the roads linked to `a` whose own links include `b` (up to eight); the planner's vt+0x14 (0x5C8268)
/// takes the first.
pub fn linking_road(graph: &RoadGraph, a: u16, b: u16) -> Option<u16> {
    linking_roads(graph, a, b).first().copied()
}

/// FUN_00506D00's whole list (at most eight).
pub fn linking_roads(graph: &RoadGraph, a: u16, b: u16) -> Vec<u16> {
    let Some(ra) = graph.roads.get(a as usize) else { return Vec::new() };
    ra.links.iter().copied().filter(|&l| graph.roads.get(l as usize).is_some_and(|r| r.links.contains(&b))).take(8).collect()
}

/// FUN_0041B0D0: the vertices shared by an edge of road `a` and an edge of road `b` (vertex 0 excluded, at most 12).
fn junction(graph: &RoadGraph, a: u16, b: u16) -> Vec<u16> {
    let mut out = Vec::new();
    let (Some(ra), Some(rb)) = (graph.roads.get(a as usize), graph.roads.get(b as usize)) else { return out };
    for &ea in &ra.edges {
        let ea = graph.edges[ea as usize];
        for &eb in &rb.edges {
            if out.len() == 12 {
                return out;
            }
            let eb = graph.edges[eb as usize];
            let v = if ea.from == eb.from || ea.from == eb.to {
                ea.from
            } else if ea.to == eb.from || ea.to == eb.to {
                ea.to
            } else {
                continue;
            };
            if 0 < v && !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

/// FUN_0041B248: depth-first along outgoing edges through the road's vertices (flag 4) until a vertex of `goal`;
/// the path's vertex count − 1, or None.
fn lane(graph: &RoadGraph, v: u16, marked: &HashSet<u16>, goal: &[u16], out: &mut Vec<u16>, depth: usize) -> Option<usize> {
    out.push(v);
    let vx = graph.vertices[v as usize];
    for k in 0..vx.edge_count as u16 {
        let e = graph.edges[(vx.first_edge + k) as usize];
        let w = if e.from == v { e.to } else { e.from };
        if !marked.contains(&w) {
            continue;
        }
        if goal.contains(&w) {
            out.push(w);
            return Some(1);
        }
        if depth < 2 {
            return None;
        }
        let mark = out.len();
        if let Some(n) = lane(graph, w, marked, goal, out, depth - 1) {
            return Some(n + 1);
        }
        out.truncate(mark);
    }
    None
}

/// FUN_0041B760 for a road (kind 0 / 4) between intersections `a` and `b`: the lanes from each entry vertex to the
/// exit set and from each exit vertex back (reversed), at most 32 deep; for each step of the shortest lanes the
/// average of their vertices, radius max(5, spread / 2 + 5) where spread is the x / z extent of those vertices.
pub fn lane_waypoints(graph: &RoadGraph, a: u16, road: u16, b: u16, scale: f32, speed: f32) -> Vec<Waypoint> {
    let Some(r) = graph.roads.get(road as usize) else { return Vec::new() };
    if r.kind != 0 && r.kind != 4 {
        return Vec::new();
    }
    let entry = junction(graph, a, road);
    let exit = junction(graph, road, b);
    let marked: HashSet<u16> = r.edges.iter().flat_map(|&e| [graph.edges[e as usize].from, graph.edges[e as usize].to]).collect();
    let mut lanes: Vec<Vec<u16>> = Vec::new();
    for &v in &entry {
        let mut p = Vec::new();
        if lane(graph, v, &marked, &exit, &mut p, 32).is_some() {
            lanes.push(p);
        }
    }
    for &v in &exit {
        let mut p = Vec::new();
        if lane(graph, v, &marked, &entry, &mut p, 32).is_some() {
            p.reverse();
            lanes.push(p);
        }
    }
    let Some(min) = lanes.iter().map(|l| l.len() - 1).min() else { return Vec::new() };
    let mut out = Vec::new();
    for i in 0..min {
        let pts: Vec<Vec3> = lanes.iter().filter(|l| l.len() - 1 == min).map(|l| graph.vertices[l[i] as usize].position).collect();
        if pts.is_empty() {
            continue;
        }
        let n = pts.len() as f32;
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        let (mut sx, mut sz) = (0.0, 0.0);
        for p in &pts {
            sx += p.x;
            sz += p.z;
            lo = [lo[0].min(p.x), lo[1].min(p.z)];
            hi = [hi[0].max(p.x), hi[1].max(p.z)];
        }
        let spread = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2)).sqrt();
        out.push(Waypoint::at(sx / n, sz / n, (spread * 0.5 + 5.0).max(5.0), scale, speed, false, 1));
    }
    out
}

/// The race-route behaviour's window (+0x18, up to seven waypoints, count +0x14).
#[derive(Clone, Debug, Default)]
pub struct Window {
    pub waypoints: VecDeque<Waypoint>,
    /// +0x118 (with +0x114): the last waypoint the window dropped, which FUN_0040CB68 puts first in the path's list.
    pub last_passed: Option<Waypoint>,
    /// +0x144 (with +0x140): the intersection passed before the last one, kept for the next.
    behind: Option<(f32, f32)>,
    /// The car's reset point (car +0x80, FUN_005611D8; the angles +0x8C 0, FUN_005611F8) as this update moved it (x, z;
    /// y 0): [`Window::update`]. The caller takes it.
    pub reset_at: Option<(f32, f32)>,
}

impl Window {

    /// FUN_004198F0: drop the reached waypoints from the front. The first counts as reached within its radius of the
    /// car (measured to the segment from it to the second unless it has the stop flag); otherwise the first later one
    /// within its own radius (the scan ends at a stop flag) is reached with all before it. Returns whether any went.
    pub fn update(&mut self, car: Vec3) -> bool {
        let n = self.waypoints.len();
        if n == 0 {
            return false;
        }
        let w0 = self.waypoints[0];
        let d2 = if !w0.stop && 1 < n {
            let w1 = self.waypoints[1];
            segment_d2((w0.x, w0.z), (w1.x, w1.z), (car.x, car.z))
        } else {
            (car.x - w0.x).powi(2) + (car.z - w0.z).powi(2)
        };
        let mut drop = if d2 < w0.radius * w0.radius { 1 } else { 0 };
        if drop == 0 && !w0.stop {
            for (k, w) in self.waypoints.iter().enumerate().skip(1) {
                if (car.x - w.x).powi(2) + (car.z - w.z).powi(2) < w.radius * w.radius {
                    drop = k + 1;
                    break;
                }
                if w.stop {
                    break;
                }
            }
        }
        for i in 0..drop.min(n) {
            // 0x419B50..0x419BC4, before the last drop, when the last passed waypoint is an intersection (+0x21 = 0,
            // 0x419B5C): the car's reset point moves to the intersection stored before it.
            if i + 1 == drop
                && let Some(w) = self.last_passed
                && w.kind == 0
            {
                self.reset_at = self.behind.or(self.reset_at);
                self.behind = Some((w.x, w.z));
            }
            self.last_passed = self.waypoints.pop_front();
        }
        0 < drop
    }
}

/// FUN_0023A648: the squared distance from `p` to the segment a–b (x / z).
fn segment_d2(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dz * dz;
    let t = if 0.0 < l2 { (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (cx, cz) = (a.0 + dx * t, a.1 + dz * t);
    (p.0 - cx).powi(2) + (p.1 - cz).powi(2)
}

/// An opponent's route state: the walk, the planner and the window.
#[derive(Clone, Debug)]
pub struct AiRoute {
    pub walk: RouteWalk,
    pub planner: Planner,
    pub window: Window,
    shortcuts: Vec<Shortcut>,
    /// +0x13C: the race clock when the window last advanced (−1 before the first, FUN_004190F8); +0x15C: the time
    /// allowed to reach the next waypoint (FUN_0040E1B8); +0x160: the respawn count.
    pub last_advance: f32,
    pub timeout: f32,
    pub respawns: u32,
    /// +4: done, set by an update (FUN_004198F0) that leaves the window empty; the behaviour's vt+0x30 reads it.
    pub done: bool,
}

/// Where a racer respawns (FUN_004193F0): a position (x, z) and the direction to face (x, z; zero = keep the
/// identity orientation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Respawn {
    pub x: f32,
    pub z: f32,
    pub dir: [f32; 2],
}

impl AiRoute {
    pub fn new(route: Route, laps: i32, shortcuts: Vec<Shortcut>, graph: &RoadGraph) -> Option<AiRoute> {
        if RouteWalk::new(route.clone(), laps).ended() {
            return None;
        }
        Some(AiRoute::planned(route, laps, shortcuts, graph))
    }

    /// The route as FUN_0040ED98 makes it for a chase (FUN_00408410, FUN_00407D80, then FUN_004191B0's first plan):
    /// kept even when its walk has ended at once (a plan of one intersection: node 0 without edges, no laps left),
    /// its window then holding that node's waypoints only.
    pub fn planned(route: Route, laps: i32, shortcuts: Vec<Shortcut>, graph: &RoadGraph) -> AiRoute {
        let mut walk = RouteWalk::new(route, laps);
        // FUN_004086A0 → FUN_003DB6B0: the lap shortcut, the two shortcuts' nodes joined.
        let mut shortcuts = shortcuts;
        if let Some((a, b, src, dst)) = walk.route.lap_cut(laps)
            && let Some(first) = shortcuts.get(a as usize)
        {
            let mut nodes = first.nodes.clone();
            if 0 <= b {
                nodes.extend(shortcuts.get(b as usize).map(|s| s.nodes.clone()).unwrap_or_default());
            }
            shortcuts.push(Shortcut { source: src as i32, destination: dst as i32, nodes });
            walk.lap_flag = (shortcuts.len() - 1) as i16;
        }
        let mut r = AiRoute { walk, planner: Planner::default(), window: Window::default(), shortcuts, last_advance: -1.0, timeout: -1.0, respawns: 0, done: false };
        // FUN_00408AE0's draws are the shared LCG's (DAT_006D5550), the first plan's too.
        r.plan(graph, true, &mut || crate::engine_sound::Lcg::default().next01());
        r
    }

    /// FUN_004191B0(…, 1, 1), which FUN_0040B960 runs after FUN_0040ED98's new chase plan (its one caller with the
    /// third argument set; FUN_004190F8 has emptied the window and the planner's vt+0x0C FUN_0040EEF8 reset it and
    /// planned the first node, as `planned` does). The window fills (FUN_00419368 until it takes none); while the
    /// first-plan test holds, each take that leaves two or more waypoints drops the first (FUN_00419C30) when the car
    /// (x / z, FUN_003FC4A0) is farther than max(r0 + 4, r1 + 4) from the segment between the first two (FUN_0023A648),
    /// and the first take that is not ends the test. When the test never ended, every waypoint left is dropped as
    /// well, so a one-waypoint window (a one-node route) ends empty. FUN_0040BA58 then runs the path's vt+0x34
    /// FUN_0040E1B8, whose window update FUN_004198F0 sets +4 (done) on an empty window, before it reads +4: `done`
    /// is set here for that. (FUN_00419C30 also stamps +0x13C with the race clock; a chase route has no respawn test
    /// in the port, so `last_advance` stays unset.)
    pub fn chase_fill(&mut self, graph: &RoadGraph, car: Vec3) {
        let mut testing = true;
        let mut rand = || crate::engine_sound::Lcg::default().next01();
        while self.window.waypoints.len() < 7 {
            let Some(w) = self.planner.take() else { break };
            self.window.waypoints.push_back(w);
            self.plan(graph, false, &mut rand);
            self.planner.advance();
            if testing && 1 < self.window.waypoints.len() {
                let (w0, w1) = (self.window.waypoints[0], self.window.waypoints[1]);
                let r = (w0.radius + 4.0).max(w1.radius + 4.0);
                if r * r < segment_d2((w0.x, w0.z), (w1.x, w1.z), (car.x, car.z)) {
                    self.window.last_passed = self.window.waypoints.pop_front();
                } else {
                    testing = false;
                }
            }
        }
        if testing {
            while let Some(w) = self.window.waypoints.pop_front() {
                self.window.last_passed = Some(w);
            }
        }
        self.done = self.window.waypoints.is_empty();
    }

    /// FUN_0040F040 (planner vt+0x20): with `first`, emit the current node; then, while fewer than three steps are
    /// planned (FUN_0041A698) and the walk has more (FUN_004089D0: not a node without edges on the last lap), walk on
    /// (FUN_00408AE0) and emit the new node with the taken edge's shortcut.
    fn plan(&mut self, graph: &RoadGraph, first: bool, rand: &mut dyn FnMut() -> f32) {
        if first {
            match self.walk.current() {
                Some(k) => {
                    let node = &self.walk.route.nodes[k];
                    let (at, scale, speed) = ((node.road, node.flag), node.scale, node.speed);
                    self.planner.step(graph, at, None, scale, speed);
                }
                None => self.planner.step_roadless(None),
            }
        }
        while self.planner.steps() < 3 && !self.walk.ended() {
            let flag = self.walk.advance(rand());
            let sc = flag.filter(|&f| 0 <= f).and_then(|f| self.shortcuts.get(f as usize)).cloned();
            let Some(k) = self.walk.current() else {
                self.planner.step_roadless(sc.as_ref());
                continue;
            };
            let node = &self.walk.route.nodes[k];
            let (at, scale, speed) = ((node.road, node.flag), node.scale, node.speed);
            self.planner.step(graph, at, sc.as_ref(), scale, speed);
        }
    }

    /// FUN_00419368, repeated up to seven: the planner's current waypoint into the window, then the planner's vt+0x10
    /// (FUN_0040EF70): plan (vt+0x20 without `first`) and step its cursor (FUN_0041A948).
    fn fill(&mut self, graph: &RoadGraph, rand: &mut dyn FnMut() -> f32) {
        while self.window.waypoints.len() < 7 {
            let Some(w) = self.planner.take() else { break };
            self.window.waypoints.push_back(w);
            self.plan(graph, false, rand);
            self.planner.advance();
        }
    }

    /// The path's waypoint list (FUN_0040CB68): the last passed waypoint, then up to six of the window's.
    pub fn path_list(&self) -> Vec<Waypoint> {
        self.window.last_passed.iter().copied().chain(self.window.waypoints.iter().take(6).copied()).collect()
    }

    /// One frame: drop reached waypoints, refill the window and the ring. Returns the window's first two waypoints.
    pub fn update(&mut self, graph: &RoadGraph, car: Vec3, clock: f32, rand: &mut dyn FnMut() -> f32) -> Option<(Waypoint, Option<Waypoint>)> {
        let advanced = self.window.update(car);
        if advanced {
            // FUN_00419C30 stamps +0x13C with the race clock.
            self.last_advance = clock;
        }
        self.fill(graph, rand);
        if advanced {
            log::debug!("route: advanced at t {clock:.2}, car {:.0?}, window {:?}", car, self.window.waypoints.iter().take(3).map(|w| (w.x.round(), w.z.round(), w.radius.round())).collect::<Vec<_>>());
        }
        if self.window.waypoints.is_empty() {
            self.done = true;
        }
        // FUN_0040E1B8: on an advance (or while unset) the timeout = clamp(0.09 · the distance to the first waypoint,
        // 8, 35) s (DAT_00618BB4), or 100000 with no waypoint.
        if advanced || self.timeout < 0.0 {
            self.timeout = match self.window.waypoints.front() {
                Some(w) => (0.09 * ((w.x - car.x).powi(2) + (w.z - car.z).powi(2)).sqrt()).clamp(8.0, 35.0),
                None => 100000.0,
            };
        }
        let w0 = *self.window.waypoints.front()?;
        Some((w0, self.window.waypoints.get(1).copied()))
    }
}

impl AiRoute {
    /// The race path's vt+0x20 FUN_00414A88 → FUN_0040CA58 (the racer giving up, FUN_00403118): the walk goes back to
    /// the nearest recently walked node (FUN_0040EFA8 → FUN_00407EA8), the planner is cleared (FUN_0041A178) and plans
    /// afresh from it (vt+0x20 FUN_0040F040 with the node itself), and the window restarts (FUN_004191B0(…, 0, 0):
    /// FUN_004190F8 empties it, +0x13C = −1, then FUN_00419368 fills it).
    pub fn restart(&mut self, graph: &RoadGraph, p: Vec3, rand: &mut dyn FnMut() -> f32) {
        self.walk.nearest_recent(graph, p);
        self.planner = Planner::default();
        self.plan(graph, true, rand);
        self.window = Window::default();
        self.last_advance = -1.0;
        self.fill(graph, rand);
    }

    /// FUN_0040E2B8: after an advance, once more than the timeout has passed without another and with two or more
    /// waypoints in the window, the racer respawns unless a player is within 150 m (DAT_00618BC0 = 150²) of it or of
    /// the second waypoint. The respawn (path vt+0x40 → the behaviour's vt+0x20, FUN_004193F0) goes to the second
    /// waypoint facing the third (the first with one waypoint; the second facing from the first with two).
    pub fn respawn_check(&mut self, car: Vec3, players: &[Vec3], clock: f32) -> Option<Respawn> {
        if self.last_advance < 0.0 || clock - self.last_advance <= self.timeout || self.window.waypoints.len() < 2 {
            return None;
        }
        let w = &self.window.waypoints;
        let near = |x: f32, z: f32| players.iter().any(|p| (p.x - x).powi(2) + (p.z - z).powi(2) < 22500.0);
        if near(car.x, car.z) || near(w[1].x, w[1].z) {
            return None;
        }
        self.respawns += 1;
        self.last_advance = clock;
        self.respawn_point()
    }

    /// FUN_004193F0's placement (path vt+0x40 → the behaviour's vt+0x20): the first waypoint with one in the window,
    /// the second facing away from the first with two, the second facing the third with more; none when empty.
    pub fn respawn_point(&self) -> Option<Respawn> {
        let w = &self.window.waypoints;
        match w.len() {
            0 => None,
            1 => Some(Respawn { x: w[0].x, z: w[0].z, dir: [0.0, 0.0] }),
            2 => Some(Respawn { x: w[1].x, z: w[1].z, dir: [w[1].x - w[0].x, w[1].z - w[0].z] }),
            _ => Some(Respawn { x: w[1].x, z: w[1].z, dir: [w[2].x - w[1].x, w[2].z - w[1].z] }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::race::{RouteNode, ShortcutNode};

    fn node(road: u16, edges: Vec<(f32, i16, u16)>) -> RouteNode {
        RouteNode { road, scale: 1.0, speed: 1.0, edges, ..Default::default() }
    }

    /// FUN_004198F0: nothing on the first two advances, then the intersection before the last one passed; the roads'
    /// and shortcuts' waypoints (kinds 1 and 2) leave it alone.
    #[test]
    fn the_reset_point_follows_two_intersections_behind() {
        let at = |(x, kind): (f32, u8)| Waypoint { x, kind, radius: 5.0, stop: true, ..Waypoint::default() };
        let list = [(0.0, 0), (100.0, 2), (200.0, 0), (300.0, 1), (400.0, 0), (500.0, 0)];
        let mut w = Window { waypoints: list.map(at).into(), ..Default::default() };
        let mut seen = Vec::new();
        for (x, _) in list {
            assert!(w.update(Vec3::X * x));
            seen.push(w.reset_at.take().map(|p| p.0));
        }
        assert_eq!(seen, [None, None, None, Some(0.0), None, Some(200.0)]);
    }

    #[test]
    fn walk_loops_laps() {
        // Nodes 0 (A), 1 (A again), 2 (B); edges 0 → 2 → 1; start / end nodes 3 / 4 unused.
        let route = Route { laps: 2, nodes: vec![node(10, vec![(1.0, -1, 2)]), node(10, vec![]), node(20, vec![(1.0, 7, 1)]), node(0, vec![]), node(0, vec![])], ..Default::default() };
        let mut w = RouteWalk::new(route, 2);
        assert_eq!(w.current(), Some(0));
        assert_eq!(w.advance(0.5), Some(-1));
        assert_eq!(w.current(), Some(2));
        assert_eq!(w.advance(0.5), Some(7));
        assert_eq!(w.current(), Some(1));
        // Node 1 has no edges: the next lap restarts at node 0 (the same intersection), choosing on from it.
        w.advance(0.5);
        assert_eq!(w.current(), Some(2));
        w.advance(0.5);
        w.advance(0.5);
        assert_eq!(w.current(), None, "laps done");
    }

    #[test]
    fn lap_change_takes_the_lap_shortcut() {
        // Nodes 0 (A) → 1 (B) → end; with the start's edge to 0 the cut is B's end edge then the start edge.
        let with_start = Route { laps: 2, redo_start_cut: true, nodes: vec![node(10, vec![(1.0, 3, 1)]), node(20, vec![(1.0, 4, 3)]), node(0, vec![(1.0, 2, 0)]), node(0, vec![])] };
        assert_eq!(with_start.lap_cut(2), Some((4, 2, 20, 10)));
        assert_eq!(with_start.lap_cut(1), None);
        // Without a start edge: B's end edge alone; a new lap restarts at node 0 without choosing again (B is not
        // A), so the walk reports the lap shortcut.
        let route = Route { laps: 2, redo_start_cut: true, nodes: vec![node(10, vec![(1.0, 3, 1)]), node(20, vec![(1.0, 4, 3)]), node(0, vec![]), node(0, vec![])] };
        assert_eq!(route.lap_cut(2), Some((4, -1, 20, 10)));
        let mut w = RouteWalk::new(route, 2);
        w.lap_flag = 9;
        assert_eq!(w.current(), Some(0));
        assert_eq!(w.advance(0.5), Some(3));
        assert_eq!(w.advance(0.5), Some(9));
        assert_eq!(w.current(), Some(0));
    }

    #[test]
    fn the_last_edges_shortcut_leads_to_the_finish() {
        // One intersection, its edge to the end carrying shortcut 0 (`atl_circuit_easy_uptown_race01`'s layout).
        let route = Route { laps: 1, redo_start_cut: true, nodes: vec![node(0, vec![(1.0, 0, 2)]), node(0, vec![]), node(0, vec![])] };
        let nodes = (0..4).map(|i| ShortcutNode { x: 100.0 * i as f32, z: 50.0, width: 7.0, ..Default::default() }).collect();
        let r = AiRoute::planned(route, 1, vec![Shortcut { source: 0, destination: -1, nodes }], &RoadGraph::default());
        let end: Vec<f32> = r.planner.segments.iter().flat_map(|s| &s.waypoints).filter(|w| w.kind == 2).map(|w| w.x).collect();
        assert_eq!(end, [100.0, 200.0, 300.0]);
    }

    #[test]
    fn stalled_racer_respawns_out_of_sight() {
        let mut r = AiRoute {
            walk: RouteWalk::new(Route::default(), 1),
            planner: Planner::default(),
            window: Window::default(),
            shortcuts: Vec::new(),
            last_advance: 10.0,
            timeout: 8.0,
            respawns: 0,
            done: false,
        };
        for i in 0..3 {
            r.window.waypoints.push_back(Waypoint::at(i as f32 * 50.0, 0.0, 6.0, 1.0, 1.0, false, 1));
        }
        let car = Vec3::new(-20.0, 0.0, 0.0);
        assert!(r.respawn_check(car, &[], 17.0).is_none(), "within the timeout");
        assert!(r.respawn_check(car, &[Vec3::new(40.0, 0.0, 0.0)], 19.0).is_none(), "a player can see it");
        let s = r.respawn_check(car, &[Vec3::new(400.0, 0.0, 0.0)], 19.0).unwrap();
        assert_eq!((s.x, s.dir), (50.0, [50.0, 0.0]));
        assert_eq!(r.respawns, 1);
    }

    #[test]
    fn window_drops_reached() {
        let mut win = Window::default();
        for i in 0..4 {
            win.waypoints.push_back(Waypoint::at(i as f32 * 20.0, 0.0, 6.0, 1.0, 1.0, false, 1));
        }
        assert!(!win.update(Vec3::new(-30.0, 0.0, 10.0)));
        assert!(win.update(Vec3::new(41.0, 0.0, 1.0)));
        assert_eq!(win.waypoints.len(), 1);
    }

    #[test]
    fn bucktown_route_follows_roads() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let Ok(graph) = RoadGraph::load(root.join("city/atlanta/atlanta_city.aib")) else { return };
        let Ok(text) = mc3_assets::overlay::read_to_string(root.join("tune/race/atlanta/circuit/easy/atl_circuit_easy_bucktown_race01.rac")) else { return };
        let race = mc3_assets::race::parse(&text).unwrap();
        assert_eq!(race.shortcuts.len(), 7);
        let o = &race.opponents[0];
        assert_eq!(o.route.nodes.len(), 12);
        let mut r = AiRoute::new(o.route.clone(), 3, race.shortcuts.clone(), &graph).expect("route");
        let (w0, _) = r.update(&graph, Vec3::ZERO, 0.0, &mut || 0.5).unwrap();
        assert!(w0.radius > 0.0);
        // Consecutive waypoints stay within a sane step (the 1000 m midpoint rule bounds them).
        let all: Vec<Waypoint> = r.window.waypoints.iter().chain(r.planner.queued().iter()).copied().collect();
        eprintln!("bucktown: {} waypoints, first {:?}", all.len(), all.first());
        assert!(all.len() > 10, "{}", all.len());
        for p in all.windows(2) {
            let d = ((p[0].x - p[1].x).powi(2) + (p[0].z - p[1].z).powi(2)).sqrt();
            assert!(d < 1001.0, "{d}");
        }
        // Driving onto each window waypoint in turn: the planner stays within three steps and keeps the window full
        // through the laps.
        assert!(r.planner.steps() <= 3);
        let mut taken = 0;
        for _ in 0..300 {
            let Some(w) = r.window.waypoints.front().copied() else { break };
            r.update(&graph, Vec3::new(w.x, 0.0, w.z), 0.0, &mut || 0.5);
            assert!(r.planner.steps() <= 3, "{}", r.planner.steps());
            taken += 1;
        }
        eprintln!("bucktown: {taken} waypoints driven");
        assert!(taken > 100, "{taken}");
    }
}

//! The city road graph, `city/<city>/<city>_city.aib` (see docs/formats/roadgraph.md).
//!
//! A `TSV1` chunk file read by FUN_00503790 into the graph object DAT_0061B170: vertices (0x1C bytes in memory),
//! directed edges (0x14) that are cubic Hermite curves between two vertices, roads (0x34) that group edges, traffic
//! signals (0x24) and their controllers (0x38), and the AI routing block (a road grid and an intersection next-hop
//! table). Chunks not decoded here are kept as raw bytes.

use anyhow::{Context, Result, bail, ensure};
use glam::Vec3;
use std::path::Path;

/// Graph vertex (chunk 0x4101, 28 bytes each).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphVertex {
    /// +0x00
    pub position: Vec3,
    /// +0x0C, the curve tangent direction at this vertex (unit length; scaled by the edge length).
    pub tangent: Vec3,
    /// +0x18 index of the first edge leaving this vertex.
    pub first_edge: u16,
    /// +0x1A number of edges leaving this vertex (0 = dead end).
    pub edge_count: u8,
    /// +0x1B
    pub flags: u8,
}

/// Directed graph edge (chunk 0x4109, 20 bytes each: nine u16 then a u8 and one pad byte).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphEdge {
    /// +0x00 start vertex
    pub from: u16,
    /// +0x02 end vertex
    pub to: u16,
    /// +0x04 the speed in 0.1 m/s (traffic, the cop cruise), +0x06 (0 everywhere)
    pub unknown_04: [u16; 2],
    /// +0x08 curve length in decimetres (signed; metres = value * 0.1)
    pub length_dm: i16,
    /// +0x0A (40 everywhere), +0x0C the left adjacent lane, +0x0E the right adjacent lane (0xFFFF = none)
    pub unknown_0a: [u16; 3],
    /// +0x10 road this edge belongs to
    pub road: u16,
    /// +0x12
    pub flags: u8,
}

impl GraphEdge {
    pub fn length(&self) -> f32 {
        self.length_dm as f32 * 0.1
    }

    /// The adjacent lane on the left (+0x0C): an edge about 5 m away running the same way.
    pub fn left_lane(&self) -> Option<u16> {
        (self.unknown_0a[1] != 0xFFFF).then_some(self.unknown_0a[1])
    }

    /// The adjacent lane on the right (+0x0E).
    pub fn right_lane(&self) -> Option<u16> {
        (self.unknown_0a[2] != 0xFFFF).then_some(self.unknown_0a[2])
    }
}

/// Road (chunk 0x4103 version 1 or 0x4107 version 2; both read the same fields, FUN_005042F8).
#[derive(Clone, Debug, PartialEq)]
pub struct Road {
    pub name: String,
    /// +0x01 road kind: 3 = railway (FUN_00232CF8 builds train tracks from these).
    pub kind: u8,
    /// +0x08 the road's centre (x, z): it matches the centroid of the road's edge starts; the route planner
    /// (FUN_00505B48) measures directions to it.
    pub centre: [f32; 2],
    /// +0x10 / +0x14: the axis of the intersection's ellipse (x, z): (1, 0) from the constructor FUN_00504090, else the
    /// city's `.override` (`RoadGraph::apply_overrides`).
    pub axis: [f32; 2],
    /// +0x18: the ellipse's half length along the axis.
    pub radius: f32,
    /// +0x1C: its half width across it (the file's radius copied, or the `.override`'s).
    pub half_width: f32,
    /// +0x2C edge indices, count at +0x04 (a byte).
    pub edges: Vec<u16>,
    /// +0x30 linked road indices, count at +0x03 (a byte).
    pub links: Vec<u16>,
}

/// Signal light state (signal +0x0C, set by FUN_00507EC0, which keeps bits 0x10 / 0x20): an entry vertex is held
/// (FUN_00502658) while the state has any of bits 0x0B.
pub mod signal_state {
    pub const RED: u8 = 1;
    pub const AMBER: u8 = 2;
    pub const GREEN: u8 = 4;
    /// Red while another approach of the controller shows amber (FUN_005073F8).
    pub const RED_HOLD: u8 = 8;
}

/// A random-race checkpoint (DAT_006C2D20 entry: u16 edge, u8 position along it × 1/255; the marker bytes a = 25 and
/// c = 150 are constant for random races, race.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaceCheckpoint {
    pub edge: u16,
    pub position: u8,
}

/// A traffic signal (0x24 bytes in memory; FUN_00508058).
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    /// +0x00
    pub position: Vec3,
    /// The intersection road it belongs to: in the file after the (empty) name, read and dropped by the loader.
    pub road: u16,
    /// +0x10 (count +0x0D): the vertices the signal holds, the starts of the intersection edges from its approach.
    pub vertices: Vec<u16>,
    /// +0x18 (count +0x1C, version 4): a second vertex list, empty in every shipped file.
    pub extra: Vec<u16>,
    /// +0x0C initial state (4 = green in every shipped file).
    pub state: u8,
    /// +0x20 (count +0x1D, version ≥ 3): the light props it spawns (FUN_00392620: name, position), e.g.
    /// `a_prop_trafltsngl_01x` / `a_prop_trafltdbl_01x`.
    pub lights: Vec<(String, Vec3)>,
}

/// A signal controller (0x38 bytes in memory; FUN_00506F28, run by FUN_005073F8): its signals take turns at green.
#[derive(Clone, Debug, PartialEq)]
pub struct SignalController {
    /// +0x04 (count +0x00): indices into [`RoadGraph::signals`], one per approach.
    pub signals: Vec<u16>,
    /// +0x14 green time and +0x18 amber time in seconds (copied to +0x1C / +0x20; 10 / 2.5 in most).
    pub green: f32,
    pub amber: f32,
}

/// The AI routing block (graph +0x58): a grid of the roads near each 2-D cell, and a next-hop table between the
/// intersections, which are the first `intersections` roads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Routing {
    /// Chunk 0x4205 (or 0x4200): bounds, centre, cell size (50 m), grid size.
    pub min: Vec3,
    pub max: Vec3,
    pub centre: Vec3,
    pub cell_size: i32,
    pub width: u16,
    pub height: u16,
    /// Chunk 0x4203: per cell the first index into `cell_roads` and the count.
    pub cell_first: Vec<u16>,
    pub cell_count: Vec<u8>,
    pub cell_roads: Vec<u16>,
    /// Chunk 0x4202: the number of intersections n (roads 0..n are the intersection roads).
    pub intersections: usize,
    /// Chunk 0x4204: n × n u16, [from · n + to] = the next intersection on the way (to itself on the diagonal).
    pub next_hop: Vec<u16>,
}

impl Routing {
    /// The grid cell of a point (FUN_00504A70): x and z from the minimum corner, row-major in x; None outside.
    pub fn cell(&self, p: Vec3) -> Option<usize> {
        if self.cell_size <= 0 {
            return None;
        }
        let s = self.cell_size as f32;
        let (x, z) = (((p.x - self.min.x) / s).floor(), ((p.z - self.min.z) / s).floor());
        if x < 0.0 || z < 0.0 || x >= self.width as f32 || z >= self.height as f32 {
            return None;
        }
        Some(self.width as usize * z as usize + x as usize)
    }

    /// The roads listed for the cell containing `p` (FUN_00504B38).
    pub fn roads_near(&self, p: Vec3) -> &[u16] {
        match self.cell(p) {
            Some(c) if c < self.cell_first.len() => {
                let first = self.cell_first[c] as usize;
                let n = self.cell_count[c] as usize;
                self.cell_roads.get(first..first + n).unwrap_or(&[])
            }
            _ => &[],
        }
    }

    /// The next intersection from `from` towards `to`.
    pub fn next(&self, from: u16, to: u16) -> Option<u16> {
        let n = self.intersections;
        let (f, t) = (from as usize, to as usize);
        (f < n && t < n).then(|| self.next_hop[f * n + t])
    }

    /// The intersections from `from` to `to`, following the next-hop table.
    pub fn route(&self, from: u16, to: u16) -> Option<Vec<u16>> {
        let mut path = vec![from];
        let mut k = from;
        while k != to {
            k = self.next(k, to)?;
            path.push(k);
            if path.len() > self.intersections + 1 {
                return None;
            }
        }
        Some(path)
    }
}


/// FUN_005027E8(a, b, p, both ends): the distance from `p` to the segment a → b with t = (p − a) · d / |d|² (0 for
/// a zero segment, FUN_0023A720): before a / past b the x-z distance to that end, between them the x-z distance to
/// the line (the 3-D unit direction's x / z); each only when p's height is within `tol` of the segment's there (at
/// the ends strictly), else f32::MAX (DAT_0066DEE4).
pub fn segment_distance(a: Vec3, b: Vec3, p: Vec3, tol: f32) -> f32 {
    let d = b - a;
    let dd = d.length_squared();
    let t = if dd == 0.0 { 0.0 } else { (p - a).dot(d) / dd };
    let xz = |v: Vec3| (v.x * v.x + v.z * v.z).sqrt();
    if t < 0.0 {
        if (p.y - a.y).abs() < tol { xz(p - a) } else { f32::MAX }
    } else if 1.0 < t {
        if (p.y - b.y).abs() < tol { xz(p - b) } else { f32::MAX }
    } else if (p.y - (a.y + d.y * t)).abs() <= tol {
        let inv = if 0.0 < dd { 1.0 / dd.sqrt() } else { 0.0 };
        (d.z * inv * (p.x - a.x) - d.x * inv * (p.z - a.z)).abs()
    } else {
        f32::MAX
    }
}

#[derive(Clone, Debug, Default)]
pub struct RoadGraph {
    pub name: String,
    /// Chunk 0x4108's u32 after the name (graph +0x24; the constructor FUN_005015B0 sets 1). Bit 0 is set in Atlanta,
    /// Detroit and San Diego and clear in Tokyo (left-hand traffic): the physical traffic car's steer sign
    /// (traffic.md "Physical tick").
    pub flags: u32,
    /// Chunk 0x410C: min and max corners.
    pub bounds: (Vec3, Vec3),
    pub vertices: Vec<GraphVertex>,
    pub edges: Vec<GraphEdge>,
    pub roads: Vec<Road>,
    /// Traffic signals (chunks 0x410A / 0x410B / 0x410D, array +0x44).
    pub signals: Vec<Signal>,
    /// Signal controllers (chunk 0x4105, array +0x4C).
    pub controllers: Vec<SignalController>,
    /// The routing block (chunk 0x4106 and the 0x42xx chunks after it, object +0x58).
    pub routing: Routing,
    /// Chunks not decoded here: (tag, payload).
    pub other: Vec<(u16, Vec<u8>)>,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn i16_at(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn vec3_at(b: &[u8], o: usize) -> Vec3 {
    Vec3::new(f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8))
}

impl RoadGraph {
    /// True for an intersection road (kind 1 or 5): the roads the routing table connects.
    pub fn is_intersection(&self, road: u16) -> bool {
        self.roads.get(road as usize).is_some_and(|r| r.kind == 1 || r.kind == 5)
    }

    /// The GPS / AI route between two roads (FUN_00505B48), as a list of intersections, at most `max_len` long.
    /// An end that is an intersection is used as it is; any other end is replaced by each of its linked
    /// intersections (road +0x30) that are themselves intersections, and every start / end pair is tried
    /// (FUN_005059A8: follow the next-hop table; a pair with no route is skipped; a path reaching `max_len` stops
    /// there). The lowest score (the length and the bias below) under `max_len` wins, the first found on a tie. With `heading` = (position, direction), a start
    /// intersection replacing a non-intersection start counts 2 fewer when it lies ahead of the position (the x/z
    /// direction to its centre has a dot product above 0.707107 with the direction) and 2 more otherwise.
    pub fn plan_route(&self, from: u16, to: u16, heading: Option<(Vec3, Vec3)>, max_len: usize) -> Option<Vec<u16>> {
        let ends = |road: u16| -> Vec<u16> {
            if self.is_intersection(road) {
                vec![road]
            } else {
                self.roads.get(road as usize).map_or(Vec::new(), |r| r.links.iter().copied().filter(|&l| self.is_intersection(l)).collect())
            }
        };
        let starts = ends(from);
        let goals = ends(to);
        let biased = !self.is_intersection(from);
        let mut best: Option<(i64, Vec<u16>)> = None;
        for &s in &starts {
            let bias = match heading {
                Some((pos, dir)) if biased => {
                    let c = self.roads[s as usize].centre;
                    let (dx, dz) = (c[0] - pos.x, c[1] - pos.z);
                    let len = (dx * dx + dz * dz).sqrt();
                    let inv = if len > 0.0 { 1.0 / len } else { 0.0 };
                    if dir.x * dx * inv + dir.z * dz * inv > 0.707107 { -2 } else { 2 }
                }
                _ => 0,
            };
            for &g in &goals {
                let Some(path) = self.routing_path(s, g, max_len) else { continue };
                let score = path.len() as i64 + bias;
                if score < best.as_ref().map_or(max_len as i64, |(b, _)| *b) {
                    best = Some((score, path));
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// FUN_005051A0(radius, routing, p): the edge nearest `p` among the roads of the one routing cell holding it (x /
    /// z index (int)(p − min) / (int)cell, truncated; none outside the grid), measured as straight segments
    /// (FUN_005027E8, height tolerance `tol`); a strictly smaller distance than the best so far (starting at
    /// `radius`) wins.
    pub fn nearest_edge_in_cell(&self, p: Vec3, radius: f32, tol: f32) -> Option<u16> {
        let r = &self.routing;
        if r.cell_size == 0 {
            return None;
        }
        let x = (p.x - r.min.x) as i32 / r.cell_size;
        let z = (p.z - r.min.z) as i32 / r.cell_size;
        if x < 0 || r.width as i32 <= x || z < 0 || r.height as i32 <= z {
            return None;
        }
        let cell = (z * r.width as i32 + x) as usize;
        let (first, count) = (*r.cell_first.get(cell)? as usize, *r.cell_count.get(cell)? as usize);
        let mut best = (None, radius);
        for &road in r.cell_roads.iter().skip(first).take(count) {
            for &e in &self.roads.get(road as usize)?.edges {
                let edge = &self.edges[e as usize];
                let d = segment_distance(self.vertices[edge.from as usize].position, self.vertices[edge.to as usize].position, p, tol);
                if d < best.1 {
                    best = (Some(e), d);
                }
            }
        }
        best.0
    }

    /// FUN_00506458 (no heading) / FUN_00506800 (with the position and direction): the plan of FUN_00505B48, then two
    /// fix-ups. When the plan does not begin at the start road, the start road's first link that is neither of the
    /// plan's first two roads goes in front (the plan keeps at most n − 1 after it). When the plan's end intersection
    /// is not the end road and the list is not full, the end road's first link that is neither that intersection nor
    /// the list's second-to-last road (its only road for a list of one) is appended. So the list runs one intersection
    /// past both ends of a trip within one road.
    pub fn plan_route_fixed(&self, start: u16, end: u16, heading: Option<(Vec3, Vec3)>, n: usize) -> Vec<u16> {
        let mut path = self.plan_route(start, end, heading, n).unwrap_or_default();
        let last = path.last().copied();
        if path.first() != Some(&start) {
            let links = self.roads.get(start as usize).map_or(&[][..], |r| &r.links[..]);
            if let Some(&l) = links.iter().find(|&&l| path.first() != Some(&l) && path.get(1) != Some(&l)) {
                path.insert(0, l);
                path.truncate(n);
            }
        }
        if last != Some(end) && path.len() < n {
            let before = if path.len() <= 2 { path.first().copied() } else { path.get(path.len() - 2).copied() };
            let links = self.roads.get(end as usize).map_or(&[][..], |r| &r.links[..]);
            if let Some(&l) = links.iter().find(|&&l| Some(l) != last && Some(l) != before) {
                path.push(l);
            }
        }
        path
    }

    /// FUN_005060A8(graph, start, end, intersections, out, n): the full road list along a plan — the start road
    /// (unless it is the plan's first), then each planned road followed, for an intersection with a next one, by the
    /// road linking them: the intersection's first link being the next adds nothing, else its links are scanned in
    /// order for one whose own links include the next (added), stopping at a link that is the next itself (nothing
    /// added); no link at all, or the scan running out, fails (None). The end road follows the plan when it differs from
    /// its last road. At most n − 1 roads.
    pub fn expand_route(&self, start: u16, end: u16, plan: &[u16], n: usize) -> Option<Vec<u16>> {
        let limit = n.saturating_sub(1);
        let mut out = Vec::new();
        if plan.first() != Some(&start) {
            out.push(start);
        }
        if limit <= out.len() || plan.is_empty() {
            return Some(out);
        }
        for (i, &road) in plan.iter().enumerate() {
            out.push(road);
            if let (true, Some(&next)) = (self.is_intersection(road), plan.get(i + 1)) {
                let links = &self.roads[road as usize].links;
                if links.is_empty() {
                    return None;
                }
                if links[0] != next {
                    let mut j = 0;
                    let mut found = false;
                    loop {
                        let via = links[j];
                        let joins = self.roads.get(via as usize).is_some_and(|r| r.links.contains(&next));
                        j += 1;
                        if joins {
                            out.push(via);
                            found = true;
                            break;
                        }
                        if links.len() <= j {
                            break;
                        }
                        if links[j] == next {
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        return None;
                    }
                }
            }
            if limit <= out.len() {
                return Some(out);
            }
        }
        if out.len() < limit && plan.last() != Some(&end) {
            out.push(end);
        }
        Some(out)
    }

    /// FUN_00506BE8(routing, from, heading, to, out, 20): the roads nearest `from` and `to` (FUN_00505750, unbounded,
    /// no railways, the default height tolerance 10), the plan between them with the heading (FUN_00505B48, 20) and
    /// its full road list (`expand_route`); None when a road is missing, there is no plan or the list fails.
    pub fn route_roads(&self, from: Vec3, heading: Vec3, to: Vec3, n: usize) -> Option<Vec<u16>> {
        let a = self.nearest_road(from, f32::MAX, false, 10.0)?;
        let b = self.nearest_road(to, f32::MAX, false, 10.0)?;
        // FUN_00505B48's best starts at n, so a plan must be shorter.
        let plan = self.plan_route(a, b, Some((from, heading)), n)?;
        self.expand_route(a, b, &plan, n)
    }

    /// The random-race checkpoint generator (FUN_003167B0) for `count` checkpoints. `rand` is the game's rand()
    /// (shared seed DAT_006D5558: `(seed >> 16) & 0x7FFF` after an MSVC LCG step). With `start` = None the first
    /// checkpoint is a random edge (`rand % edges`) at a random position (`rand % 256`), re-drawn while its road is the
    /// railway (kind 3) with no links; otherwise it is the given (edge, position). Each later checkpoint walks
    /// `rand % (hi − lo + 1) + lo` road hops (lo, hi = 2, 4, or 4, 8 with `long_hops`) from the previous checkpoint's
    /// edge (with `loop_race`, race type 4: from the first checkpoint's edge and twice the hops): per hop a random link
    /// of the current road (`rand % links`, scanning on cyclically past the current, previous and second previous
    /// roads); a found link that is not the railway becomes the current road and a random one of its edges
    /// (`rand % edges`) the checkpoint edge; then a random position. The road history carries across checkpoints.
    pub fn random_race(&self, count: usize, start: Option<(u16, u8)>, long_hops: bool, loop_race: bool, rand: &mut dyn FnMut() -> u32) -> Vec<RaceCheckpoint> {
        let mut cps = Vec::with_capacity(count);
        if count == 0 || self.edges.is_empty() {
            return cps;
        }
        let road_of = |e: u16| self.edges[e as usize].road;
        let (mut cur, mut prev, mut prev2): (i32, i32, i32) = (-1, -1, -1);
        let first = match start {
            Some((edge, position)) => RaceCheckpoint { edge, position },
            None => loop {
                let edge = (rand() % self.edges.len() as u32) as u16;
                let position = (rand() % 256) as u8;
                let road = road_of(edge);
                cur = road as i32;
                let r = &self.roads[road as usize];
                if !(r.kind == 3 && r.links.is_empty()) {
                    break RaceCheckpoint { edge, position };
                }
            },
        };
        cps.push(first);
        let (lo, hi) = if long_hops { (4, 8) } else { (2, 4) };
        for i in 1..count {
            let mut hops = (rand() % (hi - lo + 1)) + lo;
            let mut edge = if loop_race {
                hops *= 2;
                cps[0].edge
            } else {
                cps[i - 1].edge
            };
            let mut road = road_of(edge) as usize;
            for _ in 0..hops {
                let links = &self.roads[road].links;
                if links.is_empty() {
                    continue;
                }
                let mut k = (rand() % links.len() as u32) as usize;
                let mut found = None;
                for _ in 0..links.len() {
                    let l = links[k] as i32;
                    if l != cur && l != prev && l != prev2 {
                        found = Some(links[k]);
                        break;
                    }
                    k = (k + 1) % links.len();
                }
                if let Some(next) = found {
                    let next_road = &self.roads[next as usize];
                    if next_road.kind != 3 && !next_road.edges.is_empty() {
                        edge = next_road.edges[(rand() % next_road.edges.len() as u32) as usize];
                        prev2 = prev;
                        prev = cur;
                        cur = next as i32;
                        road = next as usize;
                    }
                }
            }
            cps.push(RaceCheckpoint { edge, position: (rand() % 256) as u8 });
        }
        cps
    }

    /// FUN_005059A8: the intersections from `start` towards `end` by the next-hop table, stopping at `end` or at
    /// `max_len` entries; None when the table has no hop (0xFFFF).
    fn routing_path(&self, start: u16, end: u16, max_len: usize) -> Option<Vec<u16>> {
        let mut path = vec![start];
        let mut k = start;
        while path.len() < max_len && k != end {
            k = self.routing.next(k, end)?;
            if k == 0xFFFF {
                return None;
            }
            path.push(k);
        }
        Some(path)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<RoadGraph> {
        let path = path.as_ref();
        let data = crate::overlay::read(path).with_context(|| format!("reading {}", path.display()))?;
        let mut g = RoadGraph::parse(&data).with_context(|| format!("parsing {}", path.display()))?;
        // `<assets>/city/<city>/<city>_city.aib` → `<assets>/tune/race/<city>.override`, read with the graph (0x5032CC).
        let city = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.strip_suffix("_city"));
        if let (Some(city), Some(assets)) = (city, path.ancestors().nth(3)) {
            if let Ok(b) = crate::overlay::read(assets.join("tune/race").join(format!("{city}.override"))) {
                g.apply_overrides(&String::from_utf8_lossy(&b));
            }
        }
        Ok(g)
    }

    /// The `.override` file (FUN_005032F0): `NumIntersectionRoad n`, then `IntersectionRoad { … }` with n entries
    /// (FUN_00503440), each `Ellipse id x y z dx dy dz a b` or `id x y z r` (a circle, axis (1, 0)). The id is not used:
    /// an entry goes to the road whose centre is nearest within that road's own radius as it then stands
    /// (FUN_00503598), whose centre, axis (made a unit vector) and radii it replaces (FUN_00504430).
    pub fn apply_overrides(&mut self, text: &str) {
        let mut words = text.split_whitespace();
        let count = words.by_ref().skip_while(|w| *w != "NumIntersectionRoad").nth(1).and_then(|w| w.parse::<usize>().ok()).unwrap_or(0);
        let mut words = words.skip_while(|w| *w != "{").skip(1).peekable();
        for _ in 0..count {
            let ellipse = words.next_if_eq(&"Ellipse").is_some();
            let v: Vec<f32> = words.by_ref().take(if ellipse { 9 } else { 5 }).map_while(|w| w.parse().ok()).collect();
            let (x, z, axis, radius, half_width) = match (ellipse, v[..].len()) {
                (true, 9) => (v[1], v[3], [v[4], v[6]], v[7], v[8]),
                (false, 5) => (v[1], v[3], [1.0, 0.0], v[4], v[4]),
                _ => return,
            };
            let mut best = (f32::MAX, None);
            for (i, r) in self.roads.iter().enumerate() {
                let d = ((r.centre[0] - x).powi(2) + (r.centre[1] - z).powi(2)).sqrt();
                if d < r.radius && d < best.0 {
                    best = (d, Some(i));
                }
            }
            if let Some(i) = best.1 {
                let l = (axis[0] * axis[0] + axis[1] * axis[1]).sqrt();
                let k = if 0.0 < l { 1.0 / l } else { 0.0 };
                let r = &mut self.roads[i];
                (r.centre, r.axis, r.radius, r.half_width) = ([x, z], [axis[0] * k, axis[1] * k], radius, half_width);
            }
        }
    }

    pub fn parse(data: &[u8]) -> Result<RoadGraph> {
        ensure!(data.len() >= 4 && &data[..4] == b"TSV1", "not a TSV1 file");
        let mut g = RoadGraph { flags: 1, ..RoadGraph::default() };
        let mut counts: Option<[i16; 5]> = None;
        let mut p = 4;
        // Chunks: u16 tag, u32 payload size, payload (FUN_005B86F8).
        while p + 6 <= data.len() {
            let tag = u16_at(data, p);
            let size = u32::from_le_bytes(data[p + 2..p + 6].try_into().unwrap()) as usize;
            let b = data.get(p + 6..p + 6 + size).context("chunk past end of file")?;
            p += 6 + size;
            match tag {
                0x4100 => {
                    ensure!(b.len() >= 10, "short count chunk");
                    // vertices (+0x30), edges (+0x38), roads (+0x28), 0x24-byte records (+0x40), 0x38-byte records (+0x48)
                    counts = Some(std::array::from_fn(|i| i16_at(b, i * 2)));
                }
                0x4101 => {
                    let n = counts.context("vertices before counts")?[0].max(0) as usize;
                    ensure!(b.len() >= n * 28, "short vertex chunk");
                    g.vertices = (0..n)
                        .map(|i| {
                            let o = i * 28;
                            GraphVertex {
                                position: vec3_at(b, o),
                                tangent: vec3_at(b, o + 12),
                                first_edge: u16_at(b, o + 24),
                                edge_count: b[o + 26],
                                flags: b[o + 27],
                            }
                        })
                        .collect();
                }
                0x4109 => {
                    let n = counts.context("edges before counts")?[1].max(0) as usize;
                    ensure!(b.len() >= n * 20, "short edge chunk");
                    g.edges = (0..n)
                        .map(|i| {
                            let o = i * 20;
                            GraphEdge {
                                from: u16_at(b, o),
                                to: u16_at(b, o + 2),
                                unknown_04: [u16_at(b, o + 4), u16_at(b, o + 6)],
                                length_dm: i16_at(b, o + 8),
                                unknown_0a: [u16_at(b, o + 10), u16_at(b, o + 12), u16_at(b, o + 14)],
                                road: u16_at(b, o + 16),
                                flags: b[o + 18],
                            }
                        })
                        .collect();
                }
                0x4103 | 0x4107 => g.roads.push(parse_road(b)?),
                0x4108 => {
                    let end = b.iter().take(32).position(|&c| c == 0).unwrap_or(b.len().min(32));
                    g.name = String::from_utf8_lossy(&b[..end]).into_owned();
                    // FUN_00503790 case 0x4108 (0x503AE4): 32 bytes to +0x04, then 4 to +0x24.
                    if b.len() >= 36 {
                        g.flags = u32::from_le_bytes([b[32], b[33], b[34], b[35]]);
                    }
                }
                0x410C => {
                    ensure!(b.len() >= 24, "short bounds chunk");
                    g.bounds = (vec3_at(b, 0), vec3_at(b, 12));
                }
                // FUN_00508058 with version 2 / 3 / 4 (the dispatch at 0x503D80..).
                0x410A => g.signals.push(parse_signal(b, 2)?),
                0x410B => g.signals.push(parse_signal(b, 3)?),
                0x410D => g.signals.push(parse_signal(b, 4)?),
                0x4105 => g.controllers.push(parse_controller(b)?),
                // An empty chunk: FUN_00504E40 then reads the 0x4200..0x4205 chunks that follow into object +0x58.
                0x4106 => {}
                0x4200 | 0x4205 => {
                    ensure!(b.len() >= 44, "short routing grid header");
                    let r = &mut g.routing;
                    r.min = vec3_at(b, 0);
                    r.max = vec3_at(b, 12);
                    r.centre = vec3_at(b, 24);
                    r.cell_size = i32::from_le_bytes(b[36..40].try_into().unwrap());
                    r.width = u16_at(b, 40);
                    r.height = u16_at(b, 42);
                }
                0x4203 => {
                    // FUN_00504DC8: u32 cells, u16 first index per cell (+0x2C), u8 count per cell (+0x34); then
                    // u32 list length (+0x3C) and the u16 road list (+0x40).
                    let n = u32::from_le_bytes(b.get(0..4).context("short grid chunk")?.try_into().unwrap()) as usize;
                    ensure!(b.len() >= 8 + 3 * n, "short grid chunk");
                    let r = &mut g.routing;
                    r.cell_first = (0..n).map(|i| u16_at(b, 4 + 2 * i)).collect();
                    r.cell_count = b[4 + 2 * n..4 + 3 * n].to_vec();
                    let o = 4 + 3 * n;
                    let m = u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
                    ensure!(b.len() >= o + 4 + 2 * m, "short grid list");
                    r.cell_roads = (0..m).map(|i| u16_at(b, o + 4 + 2 * i)).collect();
                }
                0x4202 => {
                    ensure!(b.len() >= 4, "short routing count");
                    g.routing.intersections = u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize;
                }
                0x4204 => {
                    let n = g.routing.intersections;
                    ensure!(b.len() >= 2 * n * n, "short next-hop table");
                    g.routing.next_hop = (0..n * n).map(|i| u16_at(b, 2 * i)).collect();
                }
                _ => g.other.push((tag, b.to_vec())),
            }
        }
        if let Some(c) = counts {
            ensure!(g.roads.len() == c[2].max(0) as usize, "{} roads, header says {}", g.roads.len(), c[2]);
        }
        for e in &g.edges {
            if e.from as usize >= g.vertices.len() || e.to as usize >= g.vertices.len() || e.road as usize >= g.roads.len() {
                bail!("edge {e:?} out of range");
            }
        }
        Ok(g)
    }

    /// The edge nearest to `p` (FUN_00501BD8): over the edges of the roads listed for p's routing cell (at most 32
    /// roads, FUN_00504B38), each edge taken as the straight segment between its vertices: before the start or past
    /// the end, the squared 3-D distance to that vertex; otherwise the squared x-z cross product of p − start with
    /// (end − start) / the edge's stored length (+0x08 × 0.1). The smallest wins (first on ties). None without
    /// candidates.
    pub fn nearest_edge(&self, p: Vec3) -> Option<u16> {
        let mut best = f32::MAX;
        let mut found = None;
        for &road in self.routing.roads_near(p).iter().take(32) {
            let Some(r) = self.roads.get(road as usize) else { continue };
            for &edge in &r.edges {
                let e = &self.edges[edge as usize];
                let a = self.vertices[e.from as usize].position;
                let b = self.vertices[e.to as usize].position;
                let d = b - a;
                let d2 = if d.x * (p.x - a.x) + d.z * (p.z - a.z) < 0.0 {
                    (p - a).length_squared()
                } else if d.x * (p.x - b.x) + d.z * (p.z - b.z) > 0.0 {
                    (p - b).length_squared()
                } else {
                    let inv = 1.0 / e.length();
                    let c = d.z * inv * (p.x - a.x) - d.x * inv * (p.z - a.z);
                    c * c
                };
                if d2 < best {
                    best = d2;
                    found = Some(edge);
                }
            }
        }
        found
    }

    /// FUN_00501880, [`Self::nearest_edge`] in 3-D: the end tests take y in their dot products (the middle case is
    /// the same x-z cross product), and an edge only wins when p.y lies within 3.1 of its vertices' y range
    /// (min − 3.1 ..= max + 3.1). The race editor's close-view snap (FUN_003179B0).
    pub fn nearest_edge_3d(&self, p: Vec3) -> Option<u16> {
        let mut best = f32::MAX;
        let mut found = None;
        for &road in self.routing.roads_near(p).iter().take(32) {
            let Some(r) = self.roads.get(road as usize) else { continue };
            for &edge in &r.edges {
                let e = &self.edges[edge as usize];
                let a = self.vertices[e.from as usize].position;
                let b = self.vertices[e.to as usize].position;
                let d = b - a;
                let d2 = if d.dot(p - a) < 0.0 {
                    (p - a).length_squared()
                } else if 0.0 < d.dot(p - b) {
                    (p - b).length_squared()
                } else {
                    let inv = 1.0 / e.length();
                    let c = d.z * inv * (p.x - a.x) - d.x * inv * (p.z - a.z);
                    c * c
                };
                if d2 < best && a.y.min(b.y) - 3.1 <= p.y && p.y <= a.y.max(b.y) + 3.1 {
                    best = d2;
                    found = Some(edge);
                }
            }
        }
        found
    }

    /// FUN_00505750(radius, routing, p, include rail): the road with an edge nearest to `p`, searched over the routing
    /// grid in square rings around the cell (x, z) = ((p − min + cell / 2) / cell) (the corner nearest p): ring k
    /// covers the 2k × 2k cells from (−k, −k); after ring k it stops when the best distance is within k · cell, or
    /// after ring 4. Each cell's roads (FUN_005055A0; the current best road and, unless `include_rail`, railways
    /// (kind 3) skipped) offer every edge as the straight segment between its vertices (FUN_005027E8 with `tol` the
    /// global DAT_0061B17C); a strictly smaller distance wins. None when nothing is nearer than `radius`.
    pub fn nearest_road(&self, p: Vec3, radius: f32, include_rail: bool, tol: f32) -> Option<u16> {
        let r = &self.routing;
        if r.cell_size == 0 || radius <= 0.0 {
            return None;
        }
        let s = r.cell_size;
        let w = r.width as i32;
        let total = w * r.height as i32;
        let cx = ((p.x - r.min.x) + (s >> 1) as f32) as i32 / s;
        let cz = ((p.z - r.min.z) + (s >> 1) as f32) as i32 / s;
        let centre = w * cz + cx;
        let mut best = radius;
        let mut road: Option<u16> = None;
        let cell = |c: i32, best: &mut f32, road: &mut Option<u16>| {
            if c < 0 || c >= total || c as usize >= r.cell_first.len() {
                return;
            }
            let first = r.cell_first[c as usize] as usize;
            for &rd in r.cell_roads.iter().skip(first).take(r.cell_count[c as usize] as usize) {
                if Some(rd) == *road {
                    continue;
                }
                let Some(rr) = self.roads.get(rd as usize) else { continue };
                if !include_rail && rr.kind == 3 {
                    continue;
                }
                for &e in &rr.edges {
                    let e = &self.edges[e as usize];
                    let d = segment_distance(self.vertices[e.from as usize].position, self.vertices[e.to as usize].position, p, tol);
                    if d < *best {
                        *best = d;
                        *road = Some(rd);
                    }
                }
            }
        };
        let mut ring = 1;
        loop {
            let start = centre - ring - ring * w;
            for row in -ring..ring {
                let idx = start + (row + ring) * w;
                if row == -ring || row == ring - 1 {
                    for k in 0..2 * ring {
                        cell(idx + k, &mut best, &mut road);
                    }
                } else {
                    cell(idx, &mut best, &mut road);
                    cell(idx + 2 * ring - 1, &mut best, &mut road);
                }
            }
            if 4 < ring + 1 || best <= (ring * s) as f32 {
                return road;
            }
            ring += 1;
        }
    }

    /// The first edge leaving a vertex, None at a dead end (FUN_00501840).
    pub fn first_edge_from(&self, vertex: u16) -> Option<u16> {
        let v = &self.vertices[vertex as usize];
        (v.edge_count != 0).then_some(v.first_edge)
    }

    /// The cubic coefficients (a, b) of an edge, p(t) = ((a t + b) t + c) t + d with c = tangent0 * length and
    /// d = position0 (FUN_00502A38): a Hermite curve between the two vertices.
    pub fn edge_coefficients(&self, edge: u16) -> (Vec3, Vec3) {
        let e = &self.edges[edge as usize];
        let v0 = &self.vertices[e.from as usize];
        let v1 = &self.vertices[e.to as usize];
        let len = e.length();
        let t0 = v0.tangent * len;
        let t1 = v1.tangent * len;
        let a = (v0.position + v0.position - (v1.position + v1.position)) + t0 + t1;
        let b = (v0.position * -3.0 + v1.position * 3.0 - (t0 + t0)) - t1;
        (a, b)
    }

    /// Point on an edge's curve at parameter t (FUN_00234008).
    pub fn edge_point(&self, edge: u16, t: f32) -> Vec3 {
        let (a, b) = self.edge_coefficients(edge);
        let e = &self.edges[edge as usize];
        let v0 = &self.vertices[e.from as usize];
        let c = v0.tangent * e.length();
        t * (t * (t * a + b) + c) + v0.position
    }

    /// The x-z tangent of an edge's curve at parameter t (FUN_005020E0): dp/dt = (3a t + 2b) t + c with y = 0, not
    /// normalised.
    pub fn edge_direction(&self, edge: u16, t: f32) -> Vec3 {
        let (a, b) = self.edge_coefficients(edge);
        let e = &self.edges[edge as usize];
        let c = self.vertices[e.from as usize].tangent * e.length();
        let d = t * 3.0 * (t * a + (b + b) / 3.0) + c;
        Vec3::new(d.x, 0.0, d.z)
    }

    /// The edge's speed value (+0x04, signed): the cop cruise (FUN_0040D140) reads it as `value · 0.1 + 1.34112` m/s.
    pub fn edge_speed(&self, edge: u16) -> i16 {
        self.edges[edge as usize].unknown_04[0] as i16
    }

    /// Curve parameter of the point on an edge nearest to `p` (FUN_005021D8): a sweep in steps of 10 m worth of t,
    /// then three refinements, each with 0.4 times the step over twice the step either side of the best so far.
    pub fn nearest_t(&self, edge: u16, p: Vec3) -> f32 {
        let (a, b) = self.edge_coefficients(edge);
        let e = &self.edges[edge as usize];
        let v0 = &self.vertices[e.from as usize];
        let len = e.length();
        let c = v0.tangent * len;
        let mut step = 10.0 / len;
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        let mut best_t = 0.0f32;
        for _ in 0..4 {
            let mut best = f32::MAX;
            let mut t = lo;
            while t <= hi {
                let d = (t * (t * (t * a + b) + c) + v0.position) - p;
                let d2 = d.length_squared();
                if d2 < best {
                    best = d2;
                    best_t = t;
                }
                t += step;
            }
            step *= 0.4;
            lo = (best_t - (step + step)).max(0.0);
            hi = (best_t + step + step).min(1.0);
        }
        best_t
    }
}

/// A signal record (FUN_00508058, version 2-4): position, an s16-length name (empty in the shipped files), the
/// intersection road (u16, dropped), u8 count + u16 vertices; version 4: u8 count + u16 extra vertices; u8 state;
/// version ≥ 3 (and with the prop manager present): s16 count (its low byte used) of {s16 length, name, vec3}.
fn parse_signal(b: &[u8], version: u32) -> Result<Signal> {
    let mut p = 0;
    let take = |p: &mut usize, n: usize| -> Result<&[u8]> {
        let s = b.get(*p..*p + n).context("signal record past end of chunk")?;
        *p += n;
        Ok(s)
    };
    let position = vec3_at(take(&mut p, 12)?, 0);
    let len = i16_at(take(&mut p, 2)?, 0).max(0) as usize;
    take(&mut p, len)?;
    let road = u16_at(take(&mut p, 2)?, 0);
    let list = |p: &mut usize| -> Result<Vec<u16>> {
        let n = take(p, 1)?[0] as usize;
        let l = take(p, 2 * n)?;
        Ok((0..n).map(|i| u16_at(l, 2 * i)).collect())
    };
    let vertices = list(&mut p)?;
    let extra = if version >= 4 { list(&mut p)? } else { Vec::new() };
    let state = take(&mut p, 1)?[0];
    let mut lights = Vec::new();
    if version >= 3 && p < b.len() {
        let n = take(&mut p, 2)?[0] as usize;
        for _ in 0..n {
            let len = i16_at(take(&mut p, 2)?, 0).max(0) as usize;
            let name = String::from_utf8_lossy(take(&mut p, len)?).into_owned();
            lights.push((name, vec3_at(take(&mut p, 12)?, 0)));
        }
    }
    Ok(Signal { position, road, vertices, extra, state, lights })
}

/// A controller record (FUN_00506F28): s16 count, that many u16 signal indices, f32 green, f32 amber.
fn parse_controller(b: &[u8]) -> Result<SignalController> {
    let n = i16_at(b.get(0..2).context("short controller")?, 0).max(0) as usize;
    ensure!(b.len() >= 2 + 2 * n + 8, "short controller");
    let signals = (0..n).map(|i| u16_at(b, 2 + 2 * i)).collect();
    Ok(SignalController { signals, green: f32_at(b, 2 + 2 * n), amber: f32_at(b, 6 + 2 * n) })
}


fn parse_road(b: &[u8]) -> Result<Road> {
    let mut p = 0;
    let take = |p: &mut usize, n: usize| -> Result<&[u8]> {
        let s = b.get(*p..*p + n).context("road record past end of chunk")?;
        *p += n;
        Ok(s)
    };
    // Name: an s16 length, then length + 1 bytes (with the terminating zero).
    let len = i16_at(take(&mut p, 2)?, 0).max(0) as usize;
    let raw = take(&mut p, len + 1)?;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    let name = String::from_utf8_lossy(&raw[..end]).into_owned();
    let kind = take(&mut p, 1)?[0];
    let f = take(&mut p, 8)?;
    let centre = [f32_at(f, 0), f32_at(f, 4)];
    let radius = f32_at(take(&mut p, 4)?, 0);
    // Counts are read as s16 and stored as bytes.
    let n = (i16_at(take(&mut p, 2)?, 0) as u16 & 0xFF) as usize;
    let e = take(&mut p, n * 2)?;
    let edges = (0..n).map(|i| u16_at(e, i * 2)).collect();
    let n = (i16_at(take(&mut p, 2)?, 0) as u16 & 0xFF) as usize;
    let l = take(&mut p, n * 2)?;
    let links = (0..n).map(|i| u16_at(l, i * 2)).collect();
    Ok(Road { name, kind, centre, axis: [1.0, 0.0], radius, half_width: radius, edges, links })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny graph: two vertices 10 m apart joined by one 10 m straight edge in road 0.
    pub(crate) fn sample() -> Vec<u8> {
        let mut d = b"TSV1".to_vec();
        let mut chunk = |tag: u16, payload: &[u8]| {
            d.extend_from_slice(&tag.to_le_bytes());
            d.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            d.extend_from_slice(payload);
        };
        let mut counts = Vec::new();
        for c in [2i16, 1, 1, 0, 0] {
            counts.extend_from_slice(&c.to_le_bytes());
        }
        chunk(0x4100, &counts);
        let mut verts = Vec::new();
        for (x, first, n) in [(0.0f32, 0u16, 1u8), (10.0, 0, 0)] {
            for f in [x, 0.0, 0.0, 1.0, 0.0, 0.0] {
                verts.extend_from_slice(&f.to_le_bytes());
            }
            verts.extend_from_slice(&first.to_le_bytes());
            verts.push(n);
            verts.push(0);
        }
        chunk(0x4101, &verts);
        let mut edges = Vec::new();
        for v in [0u16, 1, 0, 0, 100, 0, 0, 0, 0] {
            edges.extend_from_slice(&v.to_le_bytes());
        }
        edges.extend_from_slice(&[0, 0]);
        chunk(0x4109, &edges);
        let mut road = Vec::new();
        road.extend_from_slice(&3i16.to_le_bytes());
        road.extend_from_slice(b"rr\0\0");
        road.push(3);
        road.extend_from_slice(&[0; 12]);
        road.extend_from_slice(&1i16.to_le_bytes());
        road.extend_from_slice(&0u16.to_le_bytes());
        road.extend_from_slice(&0i16.to_le_bytes());
        chunk(0x4107, &road);
        d
    }

    #[test]
    fn overrides_shape_the_nearest_road() {
        let mut g = RoadGraph::parse(&sample()).unwrap();
        let mut b = g.roads[0].clone();
        (b.centre, b.radius, b.half_width) = ([30.0, 0.0], 12.0, 12.0);
        g.roads.push(b);
        let a = g.roads[0].clone();
        // An ellipse 5 m from the second road (its axis made a unit vector), then one out of every road's radius.
        g.apply_overrides("NumIntersectionRoad 2\n IntersectionRoad\n{\n Ellipse 7 25 1 0  0 0 2  9 4\n Ellipse 8 90 0 0  1 0 0  9 4\n}\n");
        let r = &g.roads[1];
        assert_eq!((r.centre, r.axis, r.radius, r.half_width), ([25.0, 0.0], [0.0, 1.0], 9.0, 4.0));
        assert_eq!(g.roads[0], a);
        // A circle; the match uses the radius the first entry left.
        g.apply_overrides("NumIntersectionRoad 2 IntersectionRoad { 7 20 1 0 3  7 26 0 0 5 }");
        let r = &g.roads[1];
        assert_eq!((r.centre, r.axis, r.radius, r.half_width), ([20.0, 0.0], [1.0, 0.0], 3.0, 3.0));
    }

    /// Exported data only: San Diego's road 85 as the running game holds it (PCSX2).
    #[test]
    fn san_diego_intersections_have_their_ellipses() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city/sd/sd_city.aib");
        let Ok(g) = RoadGraph::load(&path) else { return };
        let r = &g.roads[85];
        assert!((r.radius - 18.51).abs() < 0.01 && (r.half_width - 11.57).abs() < 0.01 && (r.axis[0] + 0.51).abs() < 0.01, "{r:?}");
        if let Ok(p) = std::env::var("MC3_ROAD_DUMP") {
            let t: String = g.roads.iter().map(|r| format!("{} {} {} {} {} {}\n", r.centre[0], r.centre[1], r.axis[0], r.axis[1], r.radius, r.half_width)).collect();
            crate::fs::write(p, t).unwrap();
        }
    }

    #[test]
    fn parses_chunks_and_evaluates_curves() {
        let g = RoadGraph::parse(&sample()).unwrap();
        assert_eq!(g.vertices.len(), 2);
        assert_eq!(g.edges[0].length(), 10.0);
        assert_eq!(g.roads[0].kind, 3);
        assert_eq!(g.roads[0].edges, vec![0]);
        // A straight edge with unit tangents along x is linear in t.
        assert!((g.edge_point(0, 0.5) - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-4);
        assert!((g.nearest_t(0, Vec3::new(3.0, 1.0, 0.0)) - 0.3).abs() < 0.01);
        assert_eq!(g.first_edge_from(0), Some(0));
        assert_eq!(g.first_edge_from(1), None);
    }

    /// Against the extracted data when present (`out/assets`, git-ignored): every city's signals, controllers and
    /// routing block decode; every controller's signals belong to one intersection; every signal's vertices start
    /// edges of that intersection; and the next-hop table routes every pair of intersections.
    #[test]
    fn signals_and_routing_decode_in_every_city() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city");
        for (city, signals, controllers, n) in [("atlanta", 345, 101, 154), ("detroit", 354, 113, 185), ("sd", 256, 81, 148), ("tokyo", 361, 112, 277)] {
            let path = root.join(city).join(format!("{city}_city.aib"));
            let Ok(g) = RoadGraph::load(&path) else { return };
            assert_eq!((g.signals.len(), g.controllers.len(), g.routing.intersections), (signals, controllers, n), "{city}");
            assert_eq!(g.flags, u32::from(city != "tokyo"), "{city}");
            assert!(g.other.iter().all(|(t, _)| *t != 0x410D && *t != 0x4105), "{city}");
            for c in &g.controllers {
                let road = g.signals[c.signals[0] as usize].road;
                assert!((road as usize) < n, "{city}: signal road {road} is not an intersection");
                for &s in &c.signals {
                    let s = &g.signals[s as usize];
                    assert_eq!(s.road, road, "{city}");
                    for &v in &s.vertices {
                        assert!(g.roads[road as usize].edges.iter().any(|&e| g.edges[e as usize].from == v), "{city}: vertex {v}");
                    }
                }
            }
            let r = &g.routing;
            assert_eq!(r.cell_first.len(), r.width as usize * r.height as usize);
            assert_eq!(r.cell_size, 50);
            for from in 0..n as u16 {
                for to in (0..n as u16).step_by(7) {
                    assert!(r.route(from, to).is_some(), "{city}: no route {from} → {to}");
                }
            }
            // Lanes: the left neighbour lies to the left of the edge (x right, y up, z towards the viewer) in most links.
            let (mut left, mut total) = (0, 0);
            for e in &g.edges {
                if let Some(l) = e.left_lane() {
                    let (a, b) = (g.vertices[e.from as usize].position, g.vertices[e.to as usize].position);
                    let o = &g.edges[l as usize];
                    let m = (g.vertices[o.from as usize].position + g.vertices[o.to as usize].position) * 0.5 - (a + b) * 0.5;
                    let d = b - a;
                    total += 1;
                    if d.x * m.z - d.z * m.x < 0.0 {
                        left += 1;
                    }
                }
            }
            assert!(left * 10 > total * 9, "{city}: {left} of {total} left lanes on the left");
            // Every road listed near a cell exists.
            assert!(r.cell_roads.iter().all(|&x| (x as usize) < g.roads.len()));
            let near = r.roads_near(g.signals[0].position);
            assert!(near.contains(&g.signals[0].road), "{city}: {near:?}");
        }
    }

    /// The planner routes between ordinary roads through their linked intersections, ending at an intersection
    /// linked to the destination road.
    #[test]
    fn plans_routes_between_roads() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(&path) else { return };
        let n = g.routing.intersections as u16;
        let (from, to) = (n, n + 120);
        assert!(!g.is_intersection(from) && !g.is_intersection(to));
        let route = g.plan_route(from, to, None, 64).expect("a route");
        assert!(g.roads[from as usize].links.contains(&route[0]));
        assert!(g.roads[to as usize].links.contains(route.last().unwrap()));
        for w in route.windows(2) {
            assert_eq!(g.routing.next(w[0], *route.last().unwrap()), Some(w[1]));
        }
        // Between two intersections the route is the table's chain.
        assert_eq!(g.plan_route(0, 5, None, 64), g.routing.route(0, 5));
    }

    /// Random races are deterministic for a given rand sequence, their checkpoints follow linked roads, and no
    /// checkpoint lies on the railway.
    #[test]
    fn random_races_walk_linked_roads() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city/detroit/detroit_city.aib");
        let Ok(g) = RoadGraph::load(&path) else { return };
        let mut seed = 1u32;
        let mut rand = move || {
            seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
            (seed >> 16) & 0x7FFF
        };
        let race = g.random_race(8, None, false, false, &mut rand);
        assert_eq!(race.len(), 8);
        let mut seed2 = 1u32;
        let mut rand2 = move || {
            seed2 = seed2.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
            (seed2 >> 16) & 0x7FFF
        };
        assert_eq!(g.random_race(8, None, false, false, &mut rand2), race);
        for cp in &race[1..] {
            assert_ne!(g.roads[g.edges[cp.edge as usize].road as usize].kind, 3);
        }
        // Consecutive checkpoints differ (each walks at least two hops unless every link is blocked).
        assert!(race.windows(2).any(|w| w[0].edge != w[1].edge));
    }

    /// The nearest-edge search finds, for the midpoint of an edge, an edge whose curve passes within a few metres.
    #[test]
    fn nearest_edge_finds_edges_at_their_midpoints() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(&path) else { return };
        let mut found = 0;
        for edge in (0..g.edges.len() as u16).step_by(97) {
            let p = g.edge_point(edge, 0.5);
            let Some(n) = g.nearest_edge(p) else { continue };
            let q = g.edge_point(n, g.nearest_t(n, p));
            assert!(q.distance(p) < 10.0, "edge {edge}: nearest {n} is {} m away", q.distance(p));
            found += 1;
        }
        assert!(found > 20);
    }
}

#[cfg(test)]
mod nearest_road_tests {
    use super::*;

    #[test]
    fn segment_distance_ends_and_middle() {
        let (a, b) = (Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(segment_distance(a, b, Vec3::new(5.0, 1.0, 2.0), 3.0), 2.0);
        assert_eq!(segment_distance(a, b, Vec3::new(-3.0, 0.0, 4.0), 3.0), 5.0);
        assert_eq!(segment_distance(a, b, Vec3::new(5.0, 5.0, 2.0), 3.0), f32::MAX);
    }

    #[test]
    fn nearest_road_on_a_city_graph() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta_city.aib");
        let Ok(g) = RoadGraph::load(path) else { return };
        // A point on an edge's midpoint finds that edge's road (or another at the same distance).
        let e = &g.edges[g.roads.iter().find(|r| r.kind != 3 && !r.edges.is_empty()).unwrap().edges[0] as usize];
        let m = (g.vertices[e.from as usize].position + g.vertices[e.to as usize].position) * 0.5;
        let r = g.nearest_road(m, 8.0, false, 3.0).expect("a road");
        let d = g.roads[r as usize].edges.iter().map(|&k| {
            let k = &g.edges[k as usize];
            segment_distance(g.vertices[k.from as usize].position, g.vertices[k.to as usize].position, m, 3.0)
        }).fold(f32::MAX, f32::min);
        assert!(d < 1e-3, "{d}");
        assert_eq!(g.nearest_road(m, 0.0, false, 3.0), None);
    }
}

//! Pedestrians (F-21; docs/formats/peds.md "Walk mesh" and "Spawning"): the spawner FUN_00469700 inline at the peds
//! pack's root +0x24, run once per 60 Hz game step by the ped manager's update FUN_0045E880, and each instance's
//! animation clock (the controller +0xD8, FUN_004634F8). Walking along the mesh (the steering that sets the velocity
//! +0x120, FUN_00460AF8 → FUN_00468140) is X-11's and not ported: walkers keep their spawn point (GU-118).

use glam::Vec3;
use mc3_assets::peds::PedPack;

/// FUN_00500F18: a view zone's three circles in the view's frame: circle 0 at (0, 0), circles 1 and 2 at
/// (0, −56.25); radii 60, 150 and 206.25.
pub const RADII: [f32; 3] = [60.0, 150.0, 206.25];
pub const AHEAD: f32 = 56.25;
/// FUN_0045E3B0's cap on the spawned limit; FUN_0045E548 asks 1000 with one view, 10 with more.
pub const LIMIT_CAP: u32 = 50;
/// The animation slots the spawner starts (FUN_00462C30 by index): 0 = `walk`, 4 = `idle` (rows 0 and 4 of the
/// group's `.cal`).
pub const WALK: usize = 0;
pub const IDLE: usize = 4;
/// A pedestrian's grid radius (vtable 0x632C80 vt+0x18 → DAT_00667384).
pub const PED_RADIUS: f32 = 0.5;

/// One view's circles in the world (FUN_00501080 with the car instance's matrix, FUN_0051B808): x' = x·m0 + z·m6 + m9,
/// z' = x·m2 + z·m8 + m11, so circles 1 and 2 sit 56.25 m along −z (the car's forward) from the position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub centres: [(f32, f32); 3],
}

impl Zone {
    pub fn new(position: Vec3, z_row: Vec3) -> Zone {
        let ahead = (position.x - AHEAD * z_row.x, position.z - AHEAD * z_row.z);
        Zone { centres: [(position.x, position.z), ahead, ahead] }
    }

    fn d2(&self, i: usize, p: (f32, f32)) -> f32 {
        let c = self.centres[i];
        (c.0 - p.0) * (c.0 - p.0) + (c.1 - p.1) * (c.1 - p.1)
    }

    /// vt+0x1C FUN_00501260: the point inside circle `i`.
    fn inside(&self, i: usize, p: (f32, f32)) -> bool {
        self.d2(i, p) <= RADII[i] * RADII[i]
    }

    /// vt+0x20 FUN_005012B8: the point outside circle `i`.
    fn outside(&self, i: usize, p: (f32, f32)) -> bool {
        RADII[i] * RADII[i] < self.d2(i, p)
    }

    /// vt+0x10 FUN_00501160: a circle of radius `r` at `p` touches circle 1 (not FUN_00501200's "entirely outside").
    fn touches(&self, r: f32, p: (f32, f32)) -> bool {
        (RADII[1] + r) * (RADII[1] + r) >= self.d2(1, p)
    }

    /// vt+0x24 FUN_00501310: inside circle 1 and outside circle 0.
    fn accepts(&self, p: (f32, f32)) -> bool {
        self.inside(1, p) && self.outside(0, p)
    }
}

/// FUN_004608C8: the draw's LOD +0xBC from the squared x / z distance to the camera (scratchpad 0x70000610 +0x30 /
/// +0x38) against DAT_006D9110 / 6D910C / 6D9108, set statically at 0x461F78 to 6400, 196 and 196: 3 beyond 80 m, 2
/// beyond 14 m, else 0 (1 is never chosen, its threshold equalling 2's). FUN_00460350 draws nothing past LOD 2.
pub fn lod(camera: Vec3, position: Vec3) -> u32 {
    const LOD_D2: [f32; 3] = [196.0, 196.0, 6400.0];
    let d2 = (camera.x - position.x) * (camera.x - position.x) + (camera.z - position.z) * (camera.z - position.z);
    LOD_D2.iter().rev().position(|&t| t < d2).map_or(0, |k| 3 - k as u32)
}

/// A spawned pedestrian (a 0x1A0-byte instance).
#[derive(Clone, Debug, PartialEq)]
pub struct Ped {
    /// +0x114; the matrix +0xF0 is the identity at spawn (FUN_0045F990).
    pub position: Vec3,
    /// The body type (FUN_00469EB8's round robin) and its look (+0x199, the type's counter).
    pub kind: usize,
    pub look: u8,
    /// The animation slot index (`WALK` / `IDLE`) and the controller's frame +0x0C.
    pub slot: usize,
    pub frame: f32,
    /// The controller's rate +0x10 = the size scale +0x15C (FUN_004633C8): 1, or 1.1..1.45 with chance 0.4.
    pub scale: f32,
    /// The home / current polygon ((+0xD4) +0x18 / +0x1A).
    pub polygon: u16,
}

/// The spawner's range cursor over the candidates (spawner +0x18: FUN_00590E38 / EA8 / EE0 / F10).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Range {
    total: i32,
    step: i32,
    start: i32,
    end: i32,
}

impl Range {
    fn reset(&mut self) {
        self.start = 0;
        self.end = if self.total <= self.step { self.total - 1 } else { self.step };
    }
    fn set_total(&mut self, total: i32) {
        self.total = total;
        if total <= self.start {
            self.reset();
        }
    }
    fn window(&mut self) {
        self.end = self.start + self.step;
        if self.total <= self.end {
            self.end = self.total - 1;
        }
    }
    fn advance(&mut self) {
        let end = self.end + self.step;
        self.start = self.end + 1;
        self.end = if self.total <= end { self.total - 1 } else { end };
    }
}

pub struct Peds {
    pub pack: PedPack,
    /// The zone walk (zone object +0x04 / +0x06) and the candidate polygons (+0x0C).
    cursor: usize,
    walk_end: usize,
    candidates: Vec<u16>,
    range: Range,
    /// Spawner +0x28 / +0x34 / +0x2C / +0x30.
    type_rr: usize,
    counters: Vec<u8>,
    spawned: u32,
    pub limit: u32,
    pub peds: Vec<Ped>,
}

impl Peds {
    /// The setup: FUN_00469658 (counts 0, the zone walk and the range reset) and FUN_0045E548's limit for `views`.
    pub fn new(pack: PedPack, views: usize) -> Peds {
        let limit = if views < 2 { 1000 } else { 10 }.min(LIMIT_CAP);
        let mut range = Range { total: 0, step: pack.candidate_step as i32, ..Default::default() };
        range.reset();
        Peds {
            cursor: 0,
            walk_end: pack.polygons.len(),
            candidates: Vec::new(),
            range,
            type_rr: 0,
            counters: pack.look_counters.clone(),
            spawned: 0,
            limit,
            peds: Vec::new(),
            pack,
        }
    }

    /// FUN_005A0A68: the polygon's bounding-box centre (x, z) and half the box's diagonal.
    fn circle(&self, polygon: usize) -> ((f32, f32), f32) {
        let p = &self.pack.polygons[polygon];
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for &v in &p.vertices {
            let v = self.pack.vertices[v as usize];
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let c = (lo + hi) * 0.5;
        ((c.x, c.z), (hi - lo).length() * 0.5)
    }

    /// FUN_005A0710: vertex 0, then for each further vertex a lerp towards it by rand / 32768.
    fn point(&self, polygon: usize, rand: &mut impl FnMut() -> u32) -> Vec3 {
        let p = &self.pack.polygons[polygon];
        let mut at = self.pack.vertices[p.vertices[0] as usize];
        for &v in &p.vertices[1..] {
            let t = rand() as f32 * 3.0517578e-05;
            at += (self.pack.vertices[v as usize] - at) * t;
        }
        at
    }

    /// FUN_00469D60's grid test: no member of the point's own 20 m cell (FUN_004FEE28 / FUN_004FEF10) within its
    /// radius (vt+0x18) + 2.0 (DAT_00667380) + 2.0 of the point, in 3-D.
    fn clear(&self, at: Vec3, grid: (f32, f32), objects: &[(Vec3, f32)]) -> bool {
        let cell = |p: Vec3| (((p.x - grid.0) / 20.0) as i32, ((p.z - grid.1) / 20.0) as i32);
        let c = cell(at);
        objects.iter().copied().chain(self.peds.iter().map(|q| (q.position, PED_RADIUS))).all(|(p, r)| cell(p) != c || r + 4.0 < p.distance(at))
    }

    /// One update (FUN_00469700): the zone walk, despawns, spawns, and the walk's restart; then each instance's clock.
    /// `rand` is the shared seed DAT_006D5550's `(seed >> 16) & 0x7FFF`; `frames` the slots' frame counts and loop
    /// flags by group and index. `grid` is the object grid's origin (`avoid::grid_origin`) and `objects` its other
    /// members' positions and vt+0x18 radii (the cars' bound radius, the traffic cars' +0x270, the train segments'
    /// half length); the pedestrians add themselves (0.5, DAT_00667384).
    pub fn update(&mut self, zones: &[Zone], grid: (f32, f32), objects: &[(Vec3, f32)], rand: &mut impl FnMut() -> u32, frames: &impl Fn(usize, usize) -> Option<(usize, bool)>) {
        if self.pack.pool == 0 {
            return;
        }
        // FUN_00500930: up to `zone_step` polygons, while the candidate list has room.
        if self.cursor < self.walk_end && self.pack.zone_step > 0 {
            let mut tested = 0;
            loop {
                if (self.candidates.len() as u32) < self.pack.candidate_capacity {
                    let (c, r) = self.circle(self.cursor);
                    tested += 1;
                    if zones.iter().any(|z| z.touches(r, c)) {
                        self.candidates.push(self.cursor as u16);
                    }
                }
                self.cursor += 1;
                if self.walk_end <= self.cursor || self.pack.zone_step <= tested {
                    break;
                }
            }
        }
        // FUN_00469A90: outside circle 2 of every view.
        let before = self.peds.len();
        self.peds.retain(|p| !zones.iter().all(|z| z.outside(2, (p.position.x, p.position.z))));
        self.spawned = self.spawned.saturating_sub((before - self.peds.len()) as u32);
        // FUN_00469750.
        if !self.candidates.is_empty() && (self.peds.len() as u32) < self.pack.active_capacity {
            self.range.set_total(self.candidates.len() as i32);
            self.range.window();
            let mut cursor = self.range.start;
            while cursor <= self.range.end && (self.peds.len() as u32) < self.pack.pool {
                let polygon = self.candidates[cursor as usize] as usize;
                let p = &self.pack.polygons[polygon];
                if self.spawned < self.limit && p.enabled != 0 && !(1..=3).contains(&p.kind) && p.count < p.cap {
                    // FUN_00469CB0: four tries at a point the view zones accept and clear of the objects in its grid
                    // cell (FUN_00469D60).
                    let at = (0..4).map(|_| self.point(polygon, rand)).find(|at| zones.iter().any(|z| z.accepts((at.x, at.z))) && self.clear(*at, grid, objects));
                    if let Some(position) = at {
                        // FUN_00469EB8: the next type and its look counter (wrapping after 15).
                        self.type_rr += 1;
                        if self.pack.types.len() <= self.type_rr {
                            self.type_rr = 0;
                        }
                        let k = self.type_rr;
                        if let Some(c) = self.counters.get_mut(k) {
                            *c = c.wrapping_add(1);
                            if 15 < *c {
                                *c = 0;
                            }
                        }
                        let slot = if rand() % 101 < 41 { IDLE } else { WALK };
                        // FUN_0045F538: the size scale.
                        let scale = if rand() as f32 * 3.0517578e-05 <= 0.4 { rand() as f32 * 3.0517578e-05 * 0.35000002 + 1.1 } else { 1.0 };
                        self.peds.push(Ped { position, kind: k, look: self.counters.get(k).copied().unwrap_or(0), slot, frame: 0.0, scale, polygon: polygon as u16 });
                        self.spawned += 1;
                    }
                }
                cursor += 1;
            }
            if cursor <= self.range.end {
                self.range.advance();
            } else {
                self.range.start = cursor;
            }
        }
        // FUN_00469A30: the walk and the window both done → start over.
        if self.walk_end <= self.cursor && self.range.total <= self.range.start {
            self.cursor = 0;
            self.walk_end = self.pack.polygons.len();
            self.candidates.clear();
            self.range.reset();
        }
        // FUN_004634F8: frame += rate; past the end, a looping slot restarts at the rate, else holds the last frame.
        for p in &mut self.peds {
            let group = self.pack.types.get(p.kind).map_or(0, |t| usize::from(t.group.starts_with('f')));
            let Some((n, looping)) = frames(group, p.slot) else { continue };
            let next = p.frame + p.scale;
            p.frame = if (n as f32) <= next { if looping { p.scale } else { n as f32 - 1.0 } } else { next };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::peds::Polygon;

    fn pack() -> PedPack {
        // A 4 × 4 grid of 10 m squares from x = 100.
        let mut vertices = Vec::new();
        for z in 0..5 {
            for x in 0..5 {
                vertices.push(Vec3::new(100.0 + 10.0 * x as f32, 0.0, 10.0 * z as f32));
            }
        }
        let mut polygons = Vec::new();
        for z in 0..4u16 {
            for x in 0..4u16 {
                let v = z * 5 + x;
                polygons.push(Polygon { vertices: vec![v, v + 1, v + 6, v + 5], kind: 0, enabled: 1, count: 0, cap: 1 });
            }
        }
        PedPack {
            vertices,
            polygons,
            types: ["m1", "m2", "f1", "f2"].iter().map(|n| mc3_assets::peds::BodyType { name: n.to_string(), group: if n.starts_with('f') { "fped01" } else { "mped01" }.into() }).collect(),
            limit: 50,
            pool: 50,
            active_capacity: 50,
            zone_step: 10,
            candidate_capacity: 100,
            candidate_step: 20,
            look_counters: vec![13, 7, 0, 8],
        }
    }

    #[test]
    fn lod_by_camera_distance() {
        assert_eq!(lod(Vec3::ZERO, Vec3::new(10.0, 50.0, 0.0)), 0);
        assert_eq!(lod(Vec3::ZERO, Vec3::new(14.5, 0.0, 0.0)), 2);
        assert_eq!(lod(Vec3::ZERO, Vec3::new(60.0, 0.0, 60.0)), 3);
    }

    #[test]
    fn spawn_points_keep_clear_of_grid_objects_in_their_cell() {
        let peds = Peds::new(pack(), 1);
        let at = Vec3::new(105.0, 0.0, 105.0);
        // Radius 1 + 4 m: 4.9 m away in the same cell blocks, 5.1 m away does not, nor 1 m away across a cell edge.
        assert!(!peds.clear(at, (0.0, 0.0), &[(Vec3::new(105.0, 0.0, 109.9), 1.0)]));
        assert!(peds.clear(at, (0.0, 0.0), &[(Vec3::new(105.0, 0.0, 110.1), 1.0)]));
        assert!(peds.clear(Vec3::new(105.0, 0.0, 100.5), (0.0, 0.0), &[(Vec3::new(105.0, 0.0, 99.5), 1.0)]));
        // The distance is 3-D: 4.9 m straight up blocks too.
        assert!(!peds.clear(at, (0.0, 0.0), &[(Vec3::new(105.0, 4.9, 105.0), 1.0)]));
    }

    #[test]
    fn zone_circles_follow_the_view() {
        // Facing −z (z row +z): circles 1 / 2 56.25 m along −z.
        let z = Zone::new(Vec3::new(10.0, 0.0, 20.0), Vec3::Z);
        assert_eq!(z.centres, [(10.0, 20.0), (10.0, -36.25), (10.0, -36.25)]);
        assert!(z.accepts((10.0, -100.0)) && !z.accepts((10.0, 0.0)) && !z.accepts((10.0, -300.0)));
        assert!(z.outside(2, (10.0, 200.0)) && !z.outside(2, (10.0, 150.0)));
    }

    #[test]
    fn spawns_in_the_ring_and_despawns_far_away() {
        let mut peds = Peds::new(pack(), 1);
        let mut lcg = crate::engine_sound::Lcg::new(1);
        let mut rand = || lcg.next();
        let frames = |_: usize, slot: usize| Some(if slot == IDLE { (65, true) } else { (49, true) });
        // The view at the origin facing +x (z row −x): circles 1 / 2 at (56.25, 0), so the grid 100..140 m out lies in the ring.
        let zones = [Zone::new(Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0))];
        for _ in 0..4 {
            peds.update(&zones, (0.0, 0.0), &[], &mut rand, &frames);
        }
        assert!(!peds.peds.is_empty(), "nobody spawned");
        assert!(peds.peds.iter().all(|p| zones[0].accepts((p.position.x, p.position.z))));
        // The type round robin starts at type 1, and each type's look is its counter + 1.
        assert_eq!((peds.peds[0].kind, peds.peds[0].look), (1, 8));
        assert!(peds.peds.iter().all(|p| p.slot == WALK || p.slot == IDLE));
        // The spawner never raises a polygon's count, so each pass may spawn there again, up to the limit (GU-118).
        assert!(peds.peds.len() as u32 <= peds.limit);
        // Clocks advance by the scale.
        let before: Vec<f32> = peds.peds.iter().map(|p| p.frame).collect();
        peds.update(&zones, (0.0, 0.0), &[], &mut rand, &frames);
        assert!(peds.peds.iter().zip(&before).all(|(p, b)| (p.frame - b - p.scale).abs() < 1e-4 || p.frame == p.scale));
        // A view 1 km away: everyone is beyond circle 2 and despawns.
        peds.update(&[Zone::new(Vec3::new(5000.0, 0.0, 0.0), Vec3::Z)], (0.0, 0.0), &[], &mut rand, &frames);
        assert!(peds.peds.is_empty());
    }
}

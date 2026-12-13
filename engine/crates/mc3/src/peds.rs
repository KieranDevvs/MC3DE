//! Pedestrians (F-21; docs/formats/peds.md "Walk mesh" and "Spawning"): the spawner FUN_00469700 inline at the peds
//! pack's root +0x24, run once per 60 Hz game step by the ped manager's update FUN_0045E880, and each instance's
//! animation clock (the controller +0xD8, FUN_004634F8), and the default walk along the mesh (X-11, peds.md "Walking"):
//! the walker FUN_00468140 moving the instance by its clip's root motion towards a target that the walk-mesh steering
//! FUN_00466B10 picks on a portal edge of the next polygon.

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
/// The walker's arrival radius² (walker +0x4C: 0.35 at FUN_00467780 and again at each arrival, FUN_00469350).
pub const ARRIVE2: f32 = 0.35;
/// The facing's approach rate (FUN_002447F8's first argument, 0x3FC90FDB = π/2 per second per component).
pub const TURN_RATE: f32 = std::f32::consts::FRAC_PI_2;
/// FUN_0045FB80's stop chance on a kind 2 polygon: rand % 101 ≤ DAT_006194A4 (15, never written).
pub const STOP_CHANCE: u32 = 15;
/// FUN_00464E78: the obstacle table's 20 records and its query radius² (DAT_006D9100 = 900, set with the LOD thresholds at 0x461F78: 30 m).
pub const TABLE_LEN: usize = 20;
pub const TABLE_D2: f32 = 900.0;

/// FUN_00469198(walker, ped, p, size): the point `p` lies in the walker's path when its distance t along the facing is
/// 0..6 and its distance from the path is below 1.1 · the ped's radius (vt+0x18, 0.5) + `size`; returns the lateral
/// vector from the path to `p`.
fn in_path(position: Vec3, facing: Vec3, p: Vec3, size: f32) -> Option<Vec3> {
    let d = p - position;
    let t = d.dot(facing);
    if !(0.0..=6.0).contains(&t) {
        return None;
    }
    let lateral = d - facing * t;
    let l2 = lateral.length_squared();
    let l = if 0.0 < l2 { l2.sqrt() } else { 0.0 };
    (l < PED_RADIUS * 1.1 + size).then_some(lateral)
}

/// FUN_0023CA40(x, z, vertices, n): the crossings of the polygon's edges on the +z ray from (x, z), odd = inside.
fn inside(x: f32, z: f32, vertices: &[Vec3]) -> bool {
    let n = vertices.len();
    let mut count = 0u32;
    for i in 0..n {
        let (a, b) = (vertices[i], vertices[(i + 1) % n]);
        if !(x <= a.x || x <= b.x) || (x < a.x && x < b.x) {
            continue;
        }
        if (z <= a.z || z <= b.z) && a.x != b.x {
            if a.z <= z || b.z <= z {
                if z < a.z + (b.z - a.z) * (x - a.x) / (b.x - a.x) {
                    count += 1;
                }
            } else {
                count += 1;
            }
        }
    }
    count & 1 == 1
}

/// FUN_002410D8(m, −facing): the instance's rows from its facing: z = the facing normalised, x = (z.z, 0, −z.x)
/// normalised (−z.y on x when z is vertical), y = z × x.
pub fn rows(facing: Vec3) -> [Vec3; 3] {
    let z = facing.normalize_or_zero();
    let x = if z.x == 0.0 && z.z == 0.0 { Vec3::new(-z.y, 0.0, 0.0) } else { Vec3::new(z.z, 0.0, -z.x).normalize_or_zero() };
    [x, z.cross(x), z]
}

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

/// FUN_005A0710: vertex 0, then for each further vertex a lerp towards it by rand / 32768.
fn point(pack: &PedPack, polygon: usize, rand: &mut impl FnMut() -> u32) -> Vec3 {
    let p = &pack.polygons[polygon];
    let mut at = pack.vertices[p.vertices[0] as usize];
    for &v in &p.vertices[1..] {
        let t = rand() as f32 * 3.0517578e-05;
        at += (pack.vertices[v as usize] - at) * t;
    }
    at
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
    /// The walk-mesh behaviour's current and next polygons ((+0xD4) +0x18 / +0x1A; both the home polygon at spawn,
    /// FUN_0045F708).
    pub polygon: u16,
    pub next: u16,
    /// The walker's (+0xD0) target point (+0x14..) and the instance's facing +0x120 (the matrix's z row).
    pub target: Vec3,
    pub facing: Vec3,
    pub arrive2: f32,
    /// The clip controller's rate +0x10, the rate a queued clip starts at (+0x18) and the queued slot (+0x08).
    pub rate: f32,
    pub next_rate: f32,
    pub pending: Option<usize>,
    /// The idle timer object (+0xE0): mode 0 (`idle`) counts `timer` down to the walk; mode 1 does nothing.
    pub idle: bool,
    pub timer: f32,
    /// +0x144: the last move's step (the root delta in the world, per 60 Hz update), read by other walkers' avoidance
    /// through vtable 0x632C80 vt+0x10.
    pub velocity: Vec3,
    /// The walker's temporary target (+0x2C, flagged by +0x44 bit 1): a detour point from the avoidance (FUN_00467AE8),
    /// walked to before the main `target` again.
    pub detour: Option<Vec3>,
}

/// FUN_0045FD20(ped, slot, queue): the rates (the walk without `queue` at the scale, a queued walk starting at the
/// scale, else 1) and the slot: already playing → the queue cleared unless `queue`; else queued behind the playing
/// clip (`queue`, FUN_00463420) or made current now from frame 0 (FUN_004633B0).
fn switch(p: &mut Ped, slot: usize, queue: bool) {
    (p.rate, p.next_rate) = match (slot, queue) {
        (WALK, false) => (p.scale, 1.0),
        (WALK, true) => (1.0, p.scale),
        _ => (1.0, 1.0),
    };
    if p.slot == slot {
        if !queue {
            p.pending = None;
        }
    } else if queue {
        p.pending = Some(slot);
    } else {
        p.slot = slot;
        p.frame = 0.0;
        p.pending = None;
    }
}

/// FUN_00463DF0: a new idle time, 10 + 5 · rand / 32768 seconds.
fn idle_time(rand: &mut impl FnMut() -> u32) -> f32 {
    rand() as f32 * 3.0517578e-05 * 5.0 + 10.0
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
    /// The polygons' pedestrian counts (the 3-byte records' first byte; zeroed by the reset FUN_0045E7C8).
    pub counts: Vec<u8>,
    /// The obstacle table (root +0xDC → 20 records, FUN_00464E78) as indices into `update`'s `props`, and the count of
    /// walkers that ran the avoidance in the last update (DAT_006194A8), which gates the table's refill.
    pub table: Vec<usize>,
    avoiders: u32,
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
            counts: vec![0; pack.polygons.len()],
            table: Vec::new(),
            avoiders: 0,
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
        point(&self.pack, polygon, rand)
    }

    /// The walk-mesh behaviour's vt+0x14 FUN_00466A18 → FUN_00467388: the current polygon's count down, not below 0.
    fn leave(counts: &mut [u8], ped: &Ped) {
        if let Some(c) = counts.get_mut(ped.polygon as usize) {
            *c = c.saturating_sub(1);
        }
    }

    /// The walk-mesh behaviour's vt+0x10 FUN_00466B10(behaviour, first): move on to the next polygon and pick the
    /// walker's next target on one of its portal edges (`first` at the walker's start, FUN_00467850, skips leaving).
    fn steer(pack: &PedPack, counts: &mut [u8], ped: &mut Ped, first: bool, rand: &mut impl FnMut() -> u32) {
        if ped.next == u16::MAX {
            return;
        }
        if !first {
            Self::leave(counts, ped);
        }
        let Some(poly) = pack.polygons.get(ped.next as usize) else { return };
        // FUN_0045FB80: on a disabled or kind 2 polygon a walker may stop (the rand is drawn; the switch to idle,
        // FUN_0045FD20(ped, 4, 1), is GU-118); a disabled one ends the steering here.
        if (poly.enabled == 0 || poly.kind == 2) && rand() % 101 <= STOP_CHANCE {
            // FUN_0045FD20(ped, 4, 1): all rates 1, the idle clip queued behind a playing other clip (FUN_00463420);
            // FUN_004638A0(+0xE0, 0): idle mode with a new time.
            ped.rate = 1.0;
            ped.next_rate = 1.0;
            if ped.slot != IDLE {
                ped.pending = Some(IDLE);
            }
            ped.idle = true;
            ped.timer = idle_time(rand);
        }
        if poly.enabled == 0 {
            return;
        }
        let old = ped.polygon;
        ped.polygon = ped.next;
        // FUN_005A0C78: kinds 3 and 4 are closed to walkers.
        let open = |e: u16| -> Option<[u16; 3]> {
            let edge = *pack.edges.get(e as usize)?;
            let q = pack.polygons.get(edge[2] as usize)?;
            (edge[2] != old && !(3..=4).contains(&q.kind) && q.enabled != 0).then_some(edge)
        };
        let chosen = if poly.edges.is_empty() {
            None
        } else {
            let r = rand() as usize % poly.edges.len();
            open(poly.edges[r]).or_else(|| poly.edges.iter().find_map(|&e| open(e)))
        };
        match chosen {
            Some(edge) => {
                ped.next = edge[2];
                let t = rand() as f32 * 3.0517578e-05 * 0.79999995 + 0.1;
                let (a, b) = (pack.vertices[edge[0] as usize], pack.vertices[edge[1] as usize]);
                ped.target = a + (b - a) * t;
            }
            None => ped.target = point(pack, ped.polygon as usize, rand),
        }
        // FUN_00467348: the (new) current polygon's count up.
        if let Some(c) = counts.get_mut(ped.polygon as usize) {
            *c = c.saturating_add(1);
        }
    }

    /// FUN_00469D60's grid test: no member of the point's own 20 m cell (FUN_004FEE28 / FUN_004FEF10) within its
    /// radius (vt+0x18) + 2.0 (DAT_00667380) + 2.0 of the point, in 3-D.
    fn clear(&self, at: Vec3, grid: (f32, f32), objects: &[(Vec3, f32, Vec3)]) -> bool {
        let cell = |p: Vec3| (((p.x - grid.0) / 20.0) as i32, ((p.z - grid.1) / 20.0) as i32);
        let c = cell(at);
        objects.iter().map(|o| (o.0, o.1)).chain(self.peds.iter().map(|q| (q.position, PED_RADIUS))).all(|(p, r)| cell(p) != c || r + 4.0 < p.distance(at))
    }

    /// FUN_00469350, the walker's arrival: from a temporary target FUN_00467D20 goes back to the main one (the facing
    /// kept, +0x44 bit 0x40, so it turns back at the walk's rate); else the behaviour's vt+0x10 steers on.
    fn arrive(pack: &PedPack, counts: &mut [u8], p: &mut Ped, rand: &mut impl FnMut() -> u32) {
        if p.detour.take().is_none() {
            p.arrive2 = ARRIVE2;
            Self::steer(pack, counts, p, false, rand);
        }
    }

    /// FUN_004684C8(walker, distance, clearance, lateral, blocker): a detour point 2 m along the facing turned about y
    /// by π/8 · clamp(1 − distance / clearance, 0, 1) away from the blocker's side (FUN_0023F7B8: rows (cos a, 0,
    /// −sin a), (0, 1, 0), (sin a, 0, cos a)); it must lie in the behaviour's current polygon (FUN_00466A68). While
    /// the current target is farther than √arrive2 from the blocker it becomes the temporary target (FUN_00467AE8:
    /// the facing snaps to it); else the walker arrives. True when a detour was set.
    #[allow(clippy::too_many_arguments)]
    fn detour(pack: &PedPack, counts: &mut [u8], p: &mut Ped, distance: f32, clearance: f32, lateral: Vec3, blocker: Vec3, rand: &mut impl FnMut() -> u32) -> bool {
        let k = (1.0 - distance / clearance).min(1.0).max(0.0);
        let f = p.facing;
        let a = if 0.0 <= f.z * lateral.x - f.x * lateral.z { -k * std::f32::consts::FRAC_PI_8 } else { k * std::f32::consts::FRAC_PI_8 };
        let (sin, cos) = a.sin_cos();
        let turned = Vec3::new(f.x * cos + f.z * sin, f.y, -f.x * sin + f.z * cos);
        let point = p.position + turned * 2.0;
        let Some(poly) = pack.polygons.get(p.polygon as usize) else { return false };
        let vertices: Vec<Vec3> = poly.vertices.iter().map(|&v| pack.vertices[v as usize]).collect();
        if !inside(point.x, point.z, &vertices) {
            return false;
        }
        if p.arrive2 < (p.detour.unwrap_or(p.target) - blocker).length_squared() {
            p.detour = Some(point);
            p.facing = (point - p.position).normalize_or_zero();
            true
        } else {
            Self::arrive(pack, counts, p, rand);
            false
        }
    }

    /// FUN_004683F0, the walker's avoidance. FUN_00468ED0: of the grid members less than 3 m above the walker (`peds`
    /// but walker `i` at 0.5, and `objects`), the smallest gap distance² − (0.5 + radius)² below FLT_MAX whose point is
    /// in the path (FUN_00469198 with the member's radius). FUN_00468D60: of the table's props, the smallest gap
    /// distance² − size² below 36 in the path (with the size). FUN_00468808 then takes the nearer surface (distance −
    /// size or radius): a prop is detoured around (clearance max(2 · size, 6)); a member moving faster than 0.01 that is
    /// ahead (velocity · facing ≥ 0) within 0.75 m makes the walker idle and then walk on, a moving one otherwise is let
    /// be, and a still one is detoured around (clearance max(2 · radius, 6)). A failed detour or a blocker within 0.75 m
    /// idles the walker (FUN_0045FD20(ped, 4, 0)). Which moving members are let be depends on the instances' addresses
    /// (member ≤ own + 4 skips the facing test): a pedestrian updated earlier counts as lower, the cars, traffic and
    /// trains as higher (GU-118).
    #[allow(clippy::too_many_arguments)]
    fn avoid(pack: &PedPack, counts: &mut [u8], p: &mut Ped, i: usize, peds: &[Ped], objects: &[(Vec3, f32, Vec3)], props: &[(Vec3, f32)], rand: &mut impl FnMut() -> u32) {
        let (own, facing) = (p.position, p.facing);
        let mut member: Option<(Vec3, f32, Vec3, Vec3, bool)> = None;
        let mut min = f32::MAX;
        let others = peds.iter().enumerate().filter(|&(j, _)| j != i).map(|(j, q)| (q.position, PED_RADIUS, q.velocity, j < i));
        for (at, r, v, lower) in others.chain(objects.iter().map(|&(at, r, v)| (at, r, v, false))) {
            let d = at - own;
            if d.y < 3.0 {
                let gap = d.length_squared() - (PED_RADIUS + r) * (PED_RADIUS + r);
                if gap < min
                    && let Some(l) = in_path(own, facing, at, r)
                {
                    min = gap;
                    member = Some((at, r, v, l, lower));
                }
            }
        }
        let mut prop: Option<(Vec3, f32, Vec3)> = None;
        let mut min = 36.0;
        for &(at, size) in props {
            let gap = (own - at).length_squared() - size * size;
            if gap < min
                && let Some(l) = in_path(own, facing, at, size)
            {
                min = gap;
                prop = Some((at, size, l));
            }
        }
        if member.is_none() && prop.is_none() {
            return;
        }
        let prop_d = prop.map_or(10000.0, |(at, size, _)| own.distance(at) - size);
        let member_d = member.map_or(10000.0, |(at, r, ..)| own.distance(at) - r);
        let (ok, distance) = match (prop, member) {
            (Some((at, size, l)), _) if prop_d < member_d => {
                let d = own.distance(at);
                if d <= 0.001 {
                    return;
                }
                (Self::detour(pack, counts, p, d, (size * 2.0).max(6.0), l, at, rand), d)
            }
            (_, Some((at, r, v, l, lower))) => {
                let d = own.distance(at);
                if d <= 0.001 {
                    return;
                }
                let ahead = v.dot(facing);
                if (lower || 0.0 < ahead) && 0.01 < v.length() {
                    if 0.0 <= ahead && d <= 0.75 {
                        switch(p, IDLE, false);
                        switch(p, WALK, true);
                    }
                    return;
                }
                (Self::detour(pack, counts, p, d, (r * 2.0).max(6.0), l, at, rand), d)
            }
            _ => return,
        };
        if !ok || distance < 0.75 {
            switch(p, IDLE, false);
        }
    }

    /// One update (FUN_00469700): the zone walk, despawns, spawns, and the walk's restart; then each instance's clock.
    /// `rand` is the shared seed DAT_006D5550's `(seed >> 16) & 0x7FFF`; `frames` the slots' frame counts and loop
    /// flags by group and index. `grid` is the object grid's origin (`avoid::grid_origin`) and `objects` its other
    /// members' positions and vt+0x18 radii (the cars' bound radius, the traffic cars' +0x270, the train segments'
    /// half length); the pedestrians add themselves (0.5, DAT_00667384).
    /// `root` is a Transformed slot's root position (channels 0..2) at a frame (None for other slots: no root motion).
    /// The objects carry their vt+0x10 velocity too (the bodies' +0x40; trains 1.2 · speed along −z). `camera` sets
    /// the LOD the avoidance needs (< 2: within 14 m), `player` is player 0's car (FUN_0051A050 → FUN_0051B808) and
    /// `props` the level's prop objects by stable index (`Props::ped_obstacles`), for the obstacle table.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, dt: f32, zones: &[Zone], grid: (f32, f32), objects: &[(Vec3, f32, Vec3)], camera: Vec3, player: Option<Vec3>, props: &[Option<(Vec3, f32)>], rand: &mut impl FnMut() -> u32, frames: &impl Fn(usize, usize) -> Option<(usize, bool)>, root: &impl Fn(usize, usize, usize) -> Option<Vec3>) {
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
        // FUN_0045F720 on the way out: the behaviour's vt+0x14 leaves the current polygon (FUN_00467388).
        let counts = &mut self.counts;
        self.peds.retain(|p| {
            let keep = !zones.iter().all(|z| z.outside(2, (p.position.x, p.position.z)));
            if !keep {
                Self::leave(counts, p);
            }
            keep
        });
        self.spawned = self.spawned.saturating_sub((before - self.peds.len()) as u32);
        // FUN_00469750.
        if !self.candidates.is_empty() && (self.peds.len() as u32) < self.pack.active_capacity {
            self.range.set_total(self.candidates.len() as i32);
            self.range.window();
            let mut cursor = self.range.start;
            while cursor <= self.range.end && (self.peds.len() as u32) < self.pack.pool {
                let polygon = self.candidates[cursor as usize] as usize;
                let p = &self.pack.polygons[polygon];
                if self.spawned < self.limit && p.enabled != 0 && !(1..=3).contains(&p.kind) && self.counts[polygon] < p.cap {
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
                        // FUN_0045F990 / FUN_0045F708: at the point, facing nothing, home polygon both current and next.
                        let mut ped = Ped { position, kind: k, look: self.counters.get(k).copied().unwrap_or(0), slot, frame: 0.0, scale: 1.0, polygon: polygon as u16, next: polygon as u16, target: position, facing: Vec3::ZERO, arrive2: ARRIVE2, rate: 1.0, next_rate: 1.0, pending: None, idle: false, timer: 0.0, velocity: Vec3::ZERO, detour: None };
                        // FUN_0045F538 → the walker's start FUN_00467850: target = the position, the first steering,
                        // then the facing towards the target.
                        Self::steer(&self.pack, &mut self.counts, &mut ped, true, rand);
                        ped.facing = (ped.target - ped.position).normalize_or_zero();
                        // FUN_0045F538: the size scale (the clock's rate).
                        ped.scale = if rand() as f32 * 3.0517578e-05 <= 0.4 { rand() as f32 * 3.0517578e-05 * 0.35000002 + 1.1 } else { 1.0 };
                        // FUN_004633C8(scale, 1) then FUN_004633B0: the slot at the scale; an idle start (the walk-mesh
                        // instances' +0xC0 = 0) sets the idle timer going (FUN_004638A0(+0xE0, 0)).
                        ped.rate = ped.scale;
                        if slot == IDLE {
                            ped.idle = true;
                            ped.timer = idle_time(rand);
                        }
                        self.peds.push(ped);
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
        // FUN_00465060: with walkers avoiding in the last update (DAT_006194A8 > 0; DAT_006194AD is 1) FUN_00464E78
        // clears the table and fills it with the first 20 props within 30 m of player 0 (the level query's order; here
        // the props' index order, GU-118); then FUN_0045FA40 zeroes the count. Without such walkers the table stays.
        if 0 < self.avoiders {
            self.table.clear();
            if let Some(at) = player {
                self.table.extend(props.iter().enumerate().filter_map(|(k, o)| o.filter(|o| o.0.distance_squared(at) < TABLE_D2).map(|_| k)).take(TABLE_LEN));
            }
        }
        self.avoiders = 0;
        let table: Vec<(Vec3, f32)> = self.table.iter().filter_map(|&k| props.get(k).copied().flatten()).collect();
        // Each instance (FUN_00460988 → FUN_00460AF8) in the default reaction state 5 (FUN_00461760) with the
        // walk-mesh behaviour (vtable 0x632D28) and no walker flags.
        for i in 0..self.peds.len() {
            let mut p = self.peds[i].clone();
            // FUN_004607E8 before the move: the LOD the avoidance's gate reads.
            let near = lod(camera, p.position) < 2;
            let group = self.pack.types.get(p.kind).map_or(0, |t| usize::from(t.group.starts_with('f')));
            // FUN_00460F20 → FUN_004638C8: in idle mode the timer runs down; at 0 a new time is drawn and the walk starts
            // (FUN_0045FD20(ped, 0, 0): the rate back to the scale, the walk clip from frame 0 unless already playing,
            // the queue cleared), and the mode becomes 1.
            if p.idle {
                p.timer -= dt;
                if p.timer <= 0.0 {
                    p.timer = idle_time(rand);
                    p.rate = p.scale;
                    p.next_rate = 1.0;
                    if p.slot != WALK {
                        p.slot = WALK;
                        p.frame = 0.0;
                    }
                    p.pending = None;
                    p.idle = false;
                }
            }
            // FUN_004634F8: frame += rate; past the end, a looping slot restarts at the rate, else holds the last frame.
            // The root delta (Transformed slots) is the root at int(new) − at int(old), or − at 0 after a wrap.
            let mut delta = Vec3::ZERO;
            if let Some((n, looping)) = frames(group, p.slot) {
                let old = p.frame;
                let next = old + p.rate;
                let wrapped = (n as f32) <= next;
                p.frame = if wrapped { if looping { p.rate } else { n as f32 - 1.0 } } else { next };
                if wrapped && p.pending.is_some() {
                    // A queued clip: no root delta this frame, and FUN_00463780 makes it current at the queued rate.
                    p.slot = p.pending.take().unwrap_or(p.slot);
                    p.rate = p.next_rate;
                } else if 1 < n || !wrapped {
                    let from = if wrapped { 0 } else { old as usize };
                    if let (Some(a), Some(b)) = (root(group, p.slot, p.frame as usize), root(group, p.slot, from)) {
                        delta = a - b;
                    }
                }
            }
            // The delta in the instance's frame (FUN_002410D8(m, −facing)): x along the x row, z along the z row.
            let [xr, _, zr] = rows(p.facing);
            let step = xr * delta.x + zr * delta.z;
            p.velocity = step;
            // The avoidance runs at LOD < 2 in reaction state 5 with a step over 1 mm (DAT_006194AC and +0x19A are 1),
            // counted in DAT_006194A8.
            let avoiding = near && 0.001 < step.length();
            if avoiding {
                self.avoiders += 1;
            }
            // FUN_00468140: at the current target (within √arrive2) take its height and arrive (FUN_00469350); else
            // avoid, then move by the step.
            let current = p.detour.unwrap_or(p.target);
            if (current - p.position).length_squared() <= p.arrive2 {
                p.position.y = current.y;
                Self::arrive(&self.pack, &mut self.counts, &mut p, rand);
            } else {
                if avoiding {
                    Self::avoid(&self.pack, &mut self.counts, &mut p, i, &self.peds, objects, &table, rand);
                }
                p.position += step;
            }
            // Moving towards the main target (+0x44 bit 1 clear): the facing approaches its direction (FUN_002447F8, π/2
            // per second per component).
            if step != Vec3::ZERO && p.detour.is_none() {
                let want = (p.target - p.position).normalize_or_zero();
                for k in 0..3 {
                    let (f, w) = (p.facing[k], want[k]);
                    p.facing[k] = if f < w { (f + TURN_RATE * dt).min(w) } else if w < f { (f - TURN_RATE * dt).max(w) } else { f };
                }
            }
            self.peds[i] = p;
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
                polygons.push(Polygon { vertices: vec![v, v + 1, v + 6, v + 5], edges: Vec::new(), kind: 0, enabled: 1, count: 0, cap: 1 });
            }
        }
        // Portal edges between neighbours, one record per side (the polygon across).
        let mut edges = Vec::new();
        for z in 0..4u16 {
            for x in 0..4u16 {
                let (i, v) = (z * 4 + x, z * 5 + x);
                for (ok, a, b, across) in [(x < 3, v + 1, v + 6, i + 1), (0 < x, v, v + 5, i.wrapping_sub(1)), (z < 3, v + 5, v + 6, i + 4), (0 < z, v, v + 1, i.wrapping_sub(4))] {
                    if ok {
                        polygons[i as usize].edges.push(edges.len() as u16);
                        edges.push([a, b, across]);
                    }
                }
            }
        }
        PedPack {
            vertices,
            polygons,
            edges,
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
    fn walkers_cross_portals_towards_their_targets() {
        let mut peds = Peds::new(pack(), 1);
        let mut lcg = crate::engine_sound::Lcg::new(7);
        let mut rand = || lcg.next();
        let frames = |_: usize, slot: usize| Some(if slot == IDLE { (65, true) } else { (49, true) });
        // A walk clip moving 0.05 m along its z per frame (the root at frame f is (0, 0, 0.05 f)).
        let root = |_: usize, slot: usize, f: usize| (slot == WALK).then(|| Vec3::new(0.0, 0.0, 0.05 * f as f32));
        let zones = [Zone::new(Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0))];
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &root);
        assert!(!peds.peds.is_empty());
        // Each spawn steered once: its target lies on a portal edge of its home polygon (10..90 % along it), its
        // next polygon is across that edge, and its home polygon counts it.
        for p in &peds.peds {
            let home = &peds.pack.polygons[p.polygon as usize];
            assert!(home.edges.iter().any(|&e| peds.pack.edges[e as usize][2] == p.next), "next is a neighbour");
            assert!((p.facing.length() - 1.0).abs() < 1e-4);
        }
        let total: u32 = peds.counts.iter().map(|&c| c as u32).sum();
        assert_eq!(total as usize, peds.peds.len());
        // Walkers move towards their targets; idlers (no root motion) stay put.
        let walker = peds.peds.iter().position(|p| p.slot == WALK).expect("a walker");
        let (start, target) = (peds.peds[walker].position, peds.peds[walker].target);
        for _ in 0..30 {
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &root);
        }
        let p = &peds.peds[walker];
        assert!(p.position.distance(start) > 0.5, "the walker moved");
        assert!(p.position.distance(target) < start.distance(target) || p.target != target, "towards its target");
        assert!(peds.peds.iter().filter(|p| p.slot == IDLE).all(|p| p.facing.length() > 0.0));
    }

    #[test]
    fn idlers_walk_when_their_timer_runs_out_and_queued_clips_wait_for_the_wrap() {
        let mut peds = Peds::new(pack(), 1);
        let mut lcg = crate::engine_sound::Lcg::new(3);
        let mut rand = || lcg.next();
        let frames = |_: usize, slot: usize| Some(if slot == IDLE { (65, true) } else { (49, true) });
        let zones = [Zone::new(Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0))];
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &|_, _, _| None);
        let i = peds.peds.iter().position(|p| p.slot == IDLE).expect("an idler");
        assert!(peds.peds[i].idle && (10.0..=15.0).contains(&peds.peds[i].timer));
        peds.peds[i].timer = 0.01;
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &|_, _, _| None);
        let p = &peds.peds[i];
        assert!(p.slot == WALK && !p.idle && p.rate == p.scale && (10.0..=15.0).contains(&p.timer));
        // A queued idle plays only once the walk wraps, then at its queued rate.
        let p = &mut peds.peds[i];
        p.pending = Some(IDLE);
        p.rate = 1.0;
        p.next_rate = 1.0;
        p.frame = 47.5;
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &|_, _, _| None);
        assert_eq!((peds.peds[i].slot, peds.peds[i].pending), (WALK, Some(IDLE)));
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &|_, _, _| None);
        assert_eq!((peds.peds[i].slot, peds.peds[i].pending, peds.peds[i].rate), (IDLE, None, 1.0));
    }

    fn walker(position: Vec3, target: Vec3) -> Ped {
        Ped { position, kind: 0, look: 0, slot: WALK, frame: 3.0, scale: 1.2, polygon: 0, next: 1, target, facing: (target - position).normalize(), arrive2: ARRIVE2, rate: 1.2, next_rate: 1.0, pending: None, idle: false, timer: 0.0, velocity: Vec3::ZERO, detour: None }
    }

    #[test]
    fn path_test_and_point_in_polygon() {
        let (at, f) = (Vec3::ZERO, Vec3::X);
        assert_eq!(in_path(at, f, Vec3::new(3.0, 0.0, 1.0), 0.5), Some(Vec3::new(0.0, 0.0, 1.0)));
        assert_eq!(in_path(at, f, Vec3::new(3.0, 0.0, 1.1), 0.5), None);
        assert_eq!(in_path(at, f, Vec3::new(-0.1, 0.0, 0.0), 0.5), None);
        assert_eq!(in_path(at, f, Vec3::new(6.1, 0.0, 0.0), 0.5), None);
        let square = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 10.0), Vec3::new(0.0, 0.0, 10.0)];
        assert!(inside(5.0, 5.0, &square) && inside(0.5, 9.5, &square));
        assert!(!inside(-1.0, 5.0, &square) && !inside(5.0, 11.0, &square) && !inside(5.0, -0.5, &square));
    }

    #[test]
    fn walkers_detour_round_props_and_stop_behind_walkers() {
        let pack = pack();
        let mut counts = vec![0u8; pack.polygons.len()];
        let mut seed = 1u32;
        let mut rand = || {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            (seed >> 16) & 0x7FFF
        };
        // A prop 2 m dead ahead (size 1): a detour 2 m along the facing turned by π/8 · (1 − 2 / 6), the facing snapped.
        let mut p = walker(Vec3::new(102.0, 0.0, 5.0), Vec3::new(108.0, 0.0, 5.0));
        let one = [p.clone()];
        Peds::avoid(&pack, &mut counts, &mut p, 0, &one, &[], &[(Vec3::new(104.0, 0.0, 5.0), 1.0)], &mut rand);
        let a = -std::f32::consts::FRAC_PI_8 * (2.0 / 3.0);
        let want = Vec3::new(102.0, 0.0, 5.0) + Vec3::new(a.cos(), 0.0, -a.sin()) * 2.0;
        let d = p.detour.expect("a detour");
        assert!(d.distance(want) < 1e-4, "{d} vs {want}");
        assert!(p.facing.distance((want - p.position).normalize()) < 1e-4 && p.slot == WALK);
        // Reaching it goes back to the main target without steering on.
        Peds::arrive(&pack, &mut counts, &mut p, &mut rand);
        assert_eq!((p.detour, p.target, p.next), (None, Vec3::new(108.0, 0.0, 5.0), 1));
        // A detour leaving the polygon fails: the walker idles.
        let mut p = walker(Vec3::new(109.0, 0.0, 9.5), Vec3::new(115.0, 0.0, 9.5));
        p.facing = Vec3::new(1.0, 0.0, 1.0).normalize();
        Peds::avoid(&pack, &mut counts, &mut p, 0, &[], &[], &[(Vec3::new(110.0, 0.0, 10.5), 0.2)], &mut rand);
        assert_eq!((p.detour, p.slot, p.pending, p.rate), (None, IDLE, None, 1.0));
        // A walker 0.6 m ahead moving the same way (updated earlier): idle now, the walk queued at the scale.
        let mut p = walker(Vec3::new(102.0, 0.0, 5.0), Vec3::new(108.0, 0.0, 5.0));
        let mut ahead = walker(Vec3::new(102.6, 0.0, 5.0), Vec3::new(108.0, 0.0, 5.0));
        ahead.velocity = Vec3::new(0.04, 0.0, 0.0);
        let both = [ahead.clone(), p.clone()];
        Peds::avoid(&pack, &mut counts, &mut p, 1, &both, &[], &[], &mut rand);
        assert_eq!((p.detour, p.slot, p.pending, p.rate, p.next_rate), (None, IDLE, Some(WALK), 1.0, 1.2));
        // A standing one is detoured round.
        let mut p = walker(Vec3::new(102.0, 0.0, 5.0), Vec3::new(108.0, 0.0, 5.0));
        ahead.velocity = Vec3::ZERO;
        ahead.position = Vec3::new(104.0, 0.0, 5.0);
        let both = [ahead, p.clone()];
        Peds::avoid(&pack, &mut counts, &mut p, 1, &both, &[], &[], &mut rand);
        assert!(p.detour.is_some() && p.slot == WALK);
    }

    #[test]
    fn rows_face_along_the_facing() {
        let [x, y, z] = rows(Vec3::new(0.0, 0.0, 2.0));
        assert_eq!((x, y, z), (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)));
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
        assert!(!peds.clear(at, (0.0, 0.0), &[(Vec3::new(105.0, 0.0, 109.9), 1.0, Vec3::ZERO)]));
        assert!(peds.clear(at, (0.0, 0.0), &[(Vec3::new(105.0, 0.0, 110.1), 1.0, Vec3::ZERO)]));
        assert!(peds.clear(Vec3::new(105.0, 0.0, 100.5), (0.0, 0.0), &[(Vec3::new(105.0, 0.0, 99.5), 1.0, Vec3::ZERO)]));
        // The distance is 3-D: 4.9 m straight up blocks too.
        assert!(!peds.clear(at, (0.0, 0.0), &[(Vec3::new(105.0, 4.9, 105.0), 1.0, Vec3::ZERO)]));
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
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &|_, _, _| None);
        }
        assert!(!peds.peds.is_empty(), "nobody spawned");
        assert!(peds.peds.iter().all(|p| zones[0].accepts((p.position.x, p.position.z))));
        // The type round robin starts at type 1, and each type's look is its counter + 1.
        assert_eq!((peds.peds[0].kind, peds.peds[0].look), (1, 8));
        assert!(peds.peds.iter().all(|p| p.slot == WALK || p.slot == IDLE));
        // The spawner never raises a polygon's count, so each pass may spawn there again, up to the limit (GU-118).
        assert!(peds.peds.len() as u32 <= peds.limit);
        // Clocks advance by the rate (the scale).
        let before: Vec<f32> = peds.peds.iter().map(|p| p.frame).collect();
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &|_, _, _| None);
        assert!(peds.peds.iter().zip(&before).all(|(p, b)| (p.frame - b - p.scale).abs() < 1e-4 || p.frame == p.scale));
        // A view 1 km away: everyone is beyond circle 2 and despawns.
        peds.update(1.0 / 60.0, &[Zone::new(Vec3::new(5000.0, 0.0, 0.0), Vec3::Z)], (0.0, 0.0), &[], Vec3::splat(1.0e6), None, &[], &mut rand, &frames, &|_, _, _| None);
        assert!(peds.peds.is_empty());
    }
}

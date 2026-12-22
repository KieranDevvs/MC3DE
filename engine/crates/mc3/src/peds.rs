//! Pedestrians (F-21; docs/formats/peds.md "Walk mesh" and "Spawning"): the spawner FUN_00469700 inline at the peds
//! pack's root +0x24, run once per 60 Hz game step by the ped manager's update FUN_0045E880, and each instance's
//! animation clock (the controller +0xD8, FUN_004634F8), and the default walk along the mesh (X-11, peds.md "Walking"):
//! the walker FUN_00468140 moving the instance by its clip's root motion towards a target that the walk-mesh steering
//! FUN_00466B10 picks on a portal edge of the next polygon.

use glam::Vec3;
use mc3_assets::peds::PedPack;

use crate::lightrig::Rig;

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

/// A level prop object for the obstacle table (`Props::ped_obstacles`): its identity (the object the table points
/// to), its position +0x34, the avoidance's size and its place in the level query's order: its cell (z, x;
/// `props::level_cell`), its list (the active list A or the inactive one) and the count of its last link at that
/// list's head (newest first). One out of the level (`listed` false: broken, disabled or handed back) is not found by
/// a refill, but a table that took it before still reads it where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableProp {
    pub id: u64,
    pub at: Vec3,
    pub size: f32,
    pub cell: (i32, i32),
    pub listed: bool,
    pub active: bool,
    pub link: u64,
}

/// FUN_00464E78's refill: the indices of the first `TABLE_LEN` props within 30 m of `at` in the level query's order.
/// The sphere query (vt+0xC8 FUN_004E68E8 with the radius +0x78 = 30, no margin; vt+0xCC FUN_004E6A40) walks the
/// grid cells of the box `at` ± 30, z (+0x10A) outer and x (+0x108) inner, and FUN_004E6608 runs each cell's lists for
/// the mask 0x0E: the active list A (bit 1), the inactive list (bit 2), the state-3 table (bit 3, empty in play) and
/// the active list B (bit 1, empty outside the step), each newest first.
pub fn table_order(props: &[TableProp], at: Vec3) -> Vec<u64> {
    let r = TABLE_D2.sqrt();
    let (z0, x0) = crate::props::level_cell(at - Vec3::new(r, 0.0, r));
    let (z1, x1) = crate::props::level_cell(at + Vec3::new(r, 0.0, r));
    let mut found: Vec<(usize, &TableProp)> = props
        .iter()
        .enumerate()
        .filter(|(_, o)| o.listed && (z0..=z1).contains(&o.cell.0) && (x0..=x1).contains(&o.cell.1))
        .collect();
    found.sort_by_key(|&(k, o)| (o.cell, !o.active, std::cmp::Reverse(o.link), k));
    found.into_iter().filter(|(_, o)| o.at.distance_squared(at) < TABLE_D2).map(|(_, o)| o.id).take(TABLE_LEN).collect()
}
/// The animation slots' indices by `.cal` row (the packs' 16-byte slots, FUN_00462C30 matches the index): rows 0..14
/// are 0..14, then 16, 17, 15, 20, 21, 18, 19, 22.
pub const SLOT_INDEX: [usize; 23] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 15, 20, 21, 18, 19, 22];
/// The reaction state object's empty slot (FUN_00461B28 skips it).
pub const NONE: usize = 0x18;
/// FUN_004644A0's calm-down range (DAT_00619808 = 8.5 m).
pub const CALM: f32 = 8.5;
/// FUN_00467A80's arrival at a reaction's walk target on x / z (DAT_006194C4).
pub const REACH: f32 = 0.55;
/// FUN_00461808's reach to a closed edge, squared (DAT_006D9114 = 196, set at 0x461F78).
pub const EDGE_D2: f32 = 196.0;

/// A threat record (0x3C bytes, FUN_00464040 → FUN_0046A088): one per player car; at a speed (+0xB0) of 0.5 or less
/// its velocity is zero (a stopped car: kind 4 for the pedestrians within 8 m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    /// The car instance's position (+0x0C → +0x24).
    pub position: Vec3,
    /// +0x14: the body velocity's x / z unit direction (y 0) and +0x04 its x / z speed.
    pub dir: Vec3,
    pub speed: f32,
    /// +0x08: 1 − min(|dir · the instance's z row|, 1).
    pub slide: f32,
    /// +0x00: π/8 (DAT_00619840) clamped to 0.349..π.
    pub cone: f32,
    /// +0x10: 1 when the steer (+0x6C) > 0.2 at +0xB0 ≥ 11, 2 when < −0.2, else 0.
    pub turn: u8,
    /// +0x3A two-wheeler (FUN_002C31D8), +0x3B (player +0x11C = 0 and +0x118 = 3: the Zone ability
    /// active, which keeps the ranges at their 50 mph values), +0x38 (sim +4 →
    /// the transmission +0x14 → its gear +0x14 = 0: reversing; written whatever the speed) and +0x39 (the racer's +0x00, its finished flag: race +0x5BC list).
    pub two_wheeler: bool,
    pub zone: bool,
    pub flip: bool,
    pub stop: bool,
    /// The car's +0xB0 · 2.2369 ≥ 80 (DAT_00619498), which FUN_004607E8 reads.
    pub fast: bool,
}

impl Threat {
    /// FUN_00464040 / FUN_0046A088 for a player car (the flags +0x3A / +0x3B and the turn only above 0.5).
    pub fn new(position: Vec3, velocity: Vec3, z_row: Vec3, speed: f32, steer: f32, two_wheeler: bool, zone: bool, reverse: bool, finished: bool) -> Threat {
        let moving = 0.5 < speed;
        let velocity = if moving { velocity } else { Vec3::ZERO };
        let (steer, two_wheeler, zone) = if moving { (steer, two_wheeler, zone) } else { (0.0, false, false) };
        let flat = Vec3::new(velocity.x, 0.0, velocity.z);
        let dir = flat.normalize_or_zero();
        let turn = if 11.0 <= speed && 0.2 < steer { 1 } else if 11.0 <= speed && steer < -0.2 { 2 } else { 0 };
        let cone = std::f32::consts::FRAC_PI_8.clamp(0.349, std::f32::consts::PI);
        Threat { position, dir, speed: flat.length(), slide: 1.0 - dir.dot(z_row).abs().min(1.0), cone, turn, two_wheeler, zone, flip: reverse, stop: finished, fast: 80.0 <= speed * 2.2369 }
    }

    /// FUN_0046A1A0(threat, ped): the reaction kind (0 run, 1 run, 2 dive, 3 alert, 4 a stopped car), the escape, the
    /// direction to the car (+0x18) and the side (+0x28); `inside` is FUN_0045F938's ped-in-its-polygon test.
    pub fn assess(&self, ped: Vec3, inside: bool) -> Option<Stimulus> {
        let off = Vec3::new(ped.x - self.position.x, 0.0, ped.z - self.position.z);
        // The widths: w (DAT_00619864 / 68) splits kinds 0 and 1, w2 (DAT_0061986C / 70) the path test.
        let (w, w2) = if self.two_wheeler { (0.2, 0.5) } else { (0.6, 1.2) };
        let k = if self.zone { 0.0 } else { ((self.speed * 2.2369 - 50.0) / 80.0).clamp(0.0, 1.0) };
        let (big, r1, r2) = (25.0 + 45.0 * k, 10.0 + 60.0 * k, 7.0 + 5.0 * k);
        let d = off.length();
        if big < d {
            return None;
        }
        let side = 0.0 <= off.z * self.dir.x - off.x * self.dir.z;
        let toward = -off;
        if self.speed < 0.001 {
            return (d < 8.0 && inside).then_some(Stimulus { kind: 4, escape: toward, toward, side });
        }
        let along = off.dot(self.dir);
        if along < 0.0 {
            return None;
        }
        let lateral = off - self.dir * along;
        let lat = lateral.length();
        let escape = if lat < 0.001 {
            // FUN_00244950: the direction turned ∓π/2 by the side.
            let a = if side { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
            Vec3::new(self.dir.z * a.sin() + self.dir.x * a.cos(), 0.0, self.dir.z * a.cos() - self.dir.x * a.sin())
        } else {
            lateral
        };
        let (kind, mut escape) = if w2 + (3.5 * w2 - w2) * self.slide <= lat || big <= d {
            if self.cone <= (along / d).clamp(-1.0, 1.0).acos() || big <= d {
                return None;
            }
            if r2 <= d { (3, toward) } else { (2, escape) }
        } else if r1 <= d {
            (3, toward)
        } else if lat < w + (3.5 * w - w) * self.slide {
            (0, escape)
        } else {
            (1, escape)
        };
        // Kind 3 and a +0x39 threat return; a turning one flips the escape (turn 1: side ≠ +0x38, turn 2: side = +0x38).
        if kind != 3 && !self.stop && ((self.turn == 1 && side != self.flip) || (self.turn == 2 && side == self.flip)) {
            escape = -escape;
        }
        Some(Stimulus { kind, escape, toward, side })
    }
}

/// FUN_0046A1A0's output as the perception passes it on (the stimulus +0x08 escape, +0x14 the direction to the car,
/// +0x24 the kind, +0x28 the side).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stimulus {
    pub kind: u8,
    pub escape: Vec3,
    pub toward: Vec3,
    pub side: bool,
}

/// What the reactions read outside the pack: the threats, the level's swept probe (FUN_0045EF30: the hit point from →
/// to, None when clear), the ground probe (FUN_0045F0A0) and a slot's clip record (its +10 lateral flag and its +4
/// length).
pub struct Senses<'a> {
    pub threats: &'a [Threat],
    pub ray: &'a dyn Fn(Vec3, Vec3) -> Option<Vec3>,
    pub ground: &'a dyn Fn(Vec3, Vec3) -> Option<Vec3>,
    pub clip: &'a dyn Fn(usize, usize) -> (bool, f32),
}

#[cfg(test)]
impl Senses<'static> {
    pub fn none() -> Senses<'static> {
        Senses { threats: &[], ray: &|_, _| None, ground: &|_, _| None, clip: &|_, _| (false, 0.0) }
    }
}

/// The perception (the timer object ped +0xE0: +0x04 mode, +0x10 the last pick) and the reaction state object
/// (ped +0x168: the state +0x0C, the four slots, the done flag +0x10) with the walker bits the reactions set.
#[derive(Clone, Debug, PartialEq)]
pub struct React {
    /// 1 nothing, 2 alerted, 3 evaluating, 4 waiting to calm down (FUN_004638C8).
    pub alert: u8,
    pub pick: u8,
    /// 0 walking to the point, 1..3 playing slots, 4 ending, 5 none (FUN_00461A98).
    pub state: u8,
    /// +0x17C: the kind of the reaction started last (5 before any).
    pub kind: u8,
    pub slots: [usize; 4],
    pub done: bool,
    /// +0x154 bit 1: the walker skipped (a stopped car's reaction).
    pub frozen: bool,
    /// FUN_004679E8's return point (+0x38, +0x44 bit 5).
    pub back: Option<Vec3>,
    /// Counted in DAT_006194A0 (a fence reaction).
    pub fence: bool,
    /// +0x18D: the ground ray (FUN_0045F0A0) on, set by a dive.
    pub ground: bool,
    /// +0x191: set on entering a kind 1 polygon (FUN_00466B10), cleared by the avoidance's stop (0x468CD0) and a
    /// kind 4 reset; +0x192: an alert played as the fast walk, which then skips the walk switch at the end.
    pub crossing: bool,
    pub hurry: bool,
}

impl Default for React {
    fn default() -> React {
        // FUN_00463888(timer, 1): the last pick +0x10 = −1 (none of 0..3).
        React { alert: 1, pick: u8::MAX, state: 5, kind: 5, slots: [NONE; 4], done: true, frozen: false, back: None, fence: false, ground: false, crossing: false, hurry: false }
    }
}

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

    /// Both loops of FUN_00469A90 keep a released instance inside any player's outer circle.
    pub fn retains(zones: &[Zone], position: Vec3) -> bool {
        zones.iter().any(|zone| !zone.outside(2, (position.x, position.z)))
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
/// The pose's sine table DAT_007085A8 (FUN_005B7528 at startup: entry i = sin(i · π · 1/256) for i < 641, so 512
/// entries a turn and 128 ahead for the cosine).
fn sine_table() -> &'static [f32; 641] {
    static T: std::sync::OnceLock<[f32; 641]> = std::sync::OnceLock::new();
    T.get_or_init(|| std::array::from_fn(|i| (i as f32 * std::f32::consts::PI * (1.0 / 256.0)).sin()))
}

/// A stored angle's sine and cosine (FUN_005B6E90): the table at the angle's top 9 bits (its s16 read as 65536ths of
/// a turn), linearly towards the next entry by the low 7 bits / 128.
fn sin_cos(a: i16) -> (f32, f32) {
    let t = sine_table();
    let u = a as u16 as usize;
    let (i, f) = (u >> 7, (u & 0x7F) as f32 * 0.0078125);
    (t[i] + (t[i + 1] - t[i]) * f, t[i + 0x80] + (t[i + 0x81] - t[i + 0x80]) * f)
}

/// A bone's local rotation from its stored x, y, z angles (FUN_005B6E90, the pedestrians' pose; not the ANI1 order of
/// FUN_00240040): rows (cy·cz, sz, −cz·sy), (sx·sy − cx·sz·cy, cx·cz, cx·sz·sy + sx·cy),
/// (sx·sz·cy + cx·sy, −sx·cz, cx·cy − sx·sz·sy), as columns here (the engine's column vectors, `skin::euler`'s way).
pub fn bone_rotation(x: i16, y: i16, z: i16) -> glam::Mat3 {
    let (sx, cx) = sin_cos(x);
    let (sy, cy) = sin_cos(y);
    let (sz, cz) = sin_cos(z);
    glam::Mat3::from_cols(
        Vec3::new(cz * cy, sz, -cz * sy),
        Vec3::new(-cx * sz * cy + sx * sy, cx * cz, cx * sz * sy + sx * cy),
        Vec3::new(sx * sz * cy + cx * sy, -sx * cz, -sx * sz * sy + cx * cy),
    )
}

/// The root position's scale (FUN_005B6E90's 0.0015259255; FUN_005B7388 computes 50 / 32767).
pub const ROOT_SCALE: f32 = 50.0 / 32767.0;

/// FUN_004607E8: the walker's activity level +0xB8 from the nearest local player's car (FUN_00464608: x / z distance²,
/// the first of equals): 2 beyond 30 m (DAT_006D9100 900) or when that car does 80 mph (DAT_00619498; its +0xB0 ·
/// 2.2369) or more, 1 beyond 14 m (DAT_006D9104 196), else 0; with that car's position. No camera is read, so a replay's walkers repeat.
pub fn activity(threats: &[Threat], position: Vec3) -> (u32, Option<Vec3>) {
    let d2 = |t: &Threat| (t.position.x - position.x).powi(2) + (t.position.z - position.z).powi(2);
    let Some(t) = threats.iter().min_by(|a, b| d2(a).total_cmp(&d2(b))) else { return (2, None) };
    let level = match d2(t) {
        d if 900.0 < d || t.fast => 2,
        d if 196.0 < d => 1,
        _ => 0,
    };
    (level, Some(t.position))
}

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
    /// The pool instance (root +0x60's first array, 0x1A0 bytes each): its index orders the instances' addresses.
    pub instance: usize,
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
    pub react: React,
    /// +0x19A: the last update's slice flag (FUN_00464A48 → FUN_00460988), read by the avoidance and the draw.
    pub slice: bool,
    /// +0x154 bit 3: set by the start FUN_0045F538 (0x45F6EC), cleared by the draw FUN_00460350 once it refreshes the
    /// rig (0x460630); nothing else sets it.
    pub relight: bool,
    pub head: HeadTurn,
    /// The instance's light rig (+0x30..+0xB0), refreshed by FUN_0045FC40 only as `Ped::light` says.
    pub rig: Rig,
}

/// FUN_00460350's rig point: the instance matrix's translation less the clip's root offset (FUN_00463460: a
/// Transformed clip's root x, 0, z at int(frame), else 0) as a row vector through the matrix's rows, so
/// p − (x · row 0 + z · row 2). A cutscene-driven instance (+0x154 bit 6, FUN_0045F918) takes the translation.
pub fn rig_point(position: Vec3, rows: [Vec3; 3], offset: Vec3) -> Vec3 {
    position - (rows[0] * offset.x + rows[2] * offset.z)
}

/// FUN_00460350 (0x4605F8..0x460630): the drawn instance's rig is recomputed (FUN_0045FC40) when its update slice
/// flag +0x19A is set and its LOD is not 2, or when +0x154 bit 3 is set; otherwise it keeps the last one.
pub fn rig_due(slice: bool, lod: u32, relight: bool) -> bool {
    (slice && lod != 2) || relight
}

/// The walker's look object (+0xDC, FUN_00465310 clears it) and the time since its last draw (+0x150).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeadTurn {
    /// +0x0C: the car it watches, set by FUN_004607E8 each update (None: the clip's pose stays).
    pub target: Option<Vec3>,
    /// +0x10: the look direction, which eases towards the car's from zero.
    pub direction: Vec3,
    pub time: f32,
}

impl HeadTurn {
    /// The look bone: the model's +0x3C → u16 +0x38 (`head`).
    pub const BONE: &'static str = "head";

    /// FUN_00465458 on the bone's world matrix after the pose: the direction to the target, or the bone's own z row
    /// when its yaw from that row lies in 90..270° (FUN_00465340 / FUN_004653F0), approached at DAT_00619844 = π per
    /// second on each component (FUN_002447F8); the bone's rotation becomes FUN_002410D8's of that direction and its
    /// place stays. FUN_00460350 then clears the time (0x4607C4).
    pub fn turn(&mut self, bone: glam::Mat4) -> glam::Mat4 {
        let dt = std::mem::take(&mut self.time);
        let Some(target) = self.target else { return bone };
        let (at, z) = (bone.w_axis.truncate(), bone.z_axis.truncate());
        let mut want = (target - at).normalize_or_zero();
        let yaw = (want.x.atan2(want.z) - z.x.atan2(z.z)).abs();
        if !(yaw < std::f32::consts::FRAC_PI_2 || 4.712_389 < yaw) {
            want = z;
        }
        let step = std::f32::consts::PI * dt;
        for k in 0..3 {
            let (d, w) = (self.direction[k], want[k]);
            self.direction[k] = if d < w { (d + step).min(w) } else { (d - step).max(w) };
        }
        let [x, y, z] = rows(self.direction);
        glam::Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), at.extend(1.0))
    }
}

impl Ped {
    /// The draw's rig for a pedestrian that reaches the rig step (LOD ≤ 2, its sphere (x, y + 1, z) radius 2 in the
    /// frustum, FUN_00531C20, and not occluded, FUN_0039E8E0): `compute(lod)` (FUN_0045FC40 at the rig point, n =
    /// 3 − LOD) when `rig_due`, bit 3 then cleared; else the kept rig.
    pub fn light(&mut self, lod: u32, compute: impl FnOnce(u32) -> Rig) -> Rig {
        if rig_due(self.slice, lod, self.relight) {
            self.rig = compute(lod);
            self.relight = false;
        }
        self.rig
    }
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

/// FUN_00461B28: enter a state, skipping empty slots in 0..3, and play its slot (FUN_00461BC0 = FUN_0045FD20(ped,
/// slot, 0)); 4 and 5 play nothing.
fn enter(p: &mut Ped, mut state: u8) {
    while state <= 3 && p.react.slots[state as usize] == NONE {
        state += 1;
    }
    p.react.state = state;
    if state <= 3 {
        switch(p, p.react.slots[state as usize], false);
    }
}

/// FUN_00461A30(sm, a, b, c), only in state 5: the done flag cleared, the slots (2, a, b, c), then state 1.
fn play(p: &mut Ped, a: usize, b: usize, c: usize) -> bool {
    if p.react.state != 5 {
        return false;
    }
    p.react.done = false;
    p.react.slots = [2, a, b, c];
    enter(p, 1);
    true
}

/// FUN_004619A0(sm, point, a, b, c), only in state 5: FUN_0045FE68 makes the point the walker's temporary target
/// (FUN_00467AE8: FUN_004679E8 saves the return point once, the facing snaps to it), the slots (2, a, b, c), then
/// state 0 (the run to the point).
fn walk_to(p: &mut Ped, point: Vec3, a: usize, b: usize, c: usize) -> bool {
    if p.react.state != 5 {
        return false;
    }
    if p.react.back.is_none() {
        p.react.back = Some(p.position);
    }
    p.detour = Some(point);
    p.facing = (point - p.position).normalize_or_zero();
    p.react.done = false;
    p.react.slots = [2, a, b, c];
    enter(p, 0);
    true
}

/// FUN_00467A28(walker, v, save): the walker's direction and the facing set to it; with `save` FUN_004679E8 first
/// keeps the return point (once).
fn face(p: &mut Ped, v: Vec3, save: bool) {
    if save && p.react.back.is_none() {
        p.react.back = Some(p.position);
    }
    let v = v.normalize_or_zero();
    if v != Vec3::ZERO {
        p.facing = v;
    }
}

/// FUN_00239DE8: the point of the segment a → a + ab nearest p.
fn nearest_on(a: Vec3, ab: Vec3, p: Vec3) -> Vec3 {
    a + ab * ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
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
    /// FUN_00464A48's per-entry test: entry `i` is in the window (start ≤ i ≤ end; the start moves past it).
    fn take(&mut self, i: usize) -> bool {
        if self.end < self.start || (i as i32) < self.start {
            return false;
        }
        self.start += 1;
        true
    }
    /// FUN_00464A48's end: the window moves on (FUN_00590EA8) until the start passes the total, then starts again
    /// (FUN_00590E38).
    fn next(&mut self) {
        if self.start < self.total {
            self.advance();
        } else {
            self.reset();
        }
    }
}

/// What a pool instance keeps from its last life (FUN_0045F538's start and FUN_0045F720's leave touch none of it;
/// only the reset FUN_0045F350 does): the timer object +0xE0 (idle mode, perception, time, last pick), the reaction
/// object +0x168 (state, kind, slots, done), +0x154 bit 1, +0x18D, +0x191, +0x192 and the clip controller's queue
/// +0x08.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub idle: bool,
    pub timer: f32,
    pub react: React,
    pub pending: Option<usize>,
}

impl Instance {
    /// FUN_0045F350's: FUN_00463888(timer, 1) and FUN_004638A0(timer, 1) (walk mode, a new time: one draw),
    /// FUN_00461760 on the reaction object, +0x191 / +0x192 / +0x154 cleared, the clip controller FUN_004634E8.
    fn reset(rand: &mut impl FnMut() -> u32) -> Instance {
        Instance { idle: false, timer: idle_time(rand), react: React::default(), pending: None }
    }

    /// The parts a respawn keeps, with the return point's flag (walker +0x44 bit 5; the start FUN_00467850 rewrites
    /// the point +0x38 with the new position but not the flag) and the fence state +0xC4 (3 in a fence reaction, 8
    /// otherwise; written only by the reset 0x45F514, the refusal 0x4602A0 and the reaction's end 0x461180).
    fn keep(p: &Ped) -> Instance {
        let r = &p.react;
        let react = React { alert: r.alert, pick: r.pick, state: r.state, kind: r.kind, slots: r.slots, done: r.done, frozen: r.frozen, back: r.back, fence: r.fence, ground: r.ground, crossing: r.crossing, hurry: r.hurry };
        Instance { idle: p.idle, timer: p.timer, react, pending: p.pending }
    }
}

pub struct Peds {
    pub pack: PedPack,
    /// The pool's instances and its free list (+0x10, a stack: FUN_00465AF8 takes the last, FUN_00465BE8 appends).
    pub pool: Vec<Instance>,
    pub free: Vec<usize>,
    /// The zone walk (zone object +0x04 / +0x06) and the candidate polygons (+0x0C).
    cursor: usize,
    walk_end: usize,
    candidates: Vec<u16>,
    range: Range,
    /// The active list's update window (root +0x98 +0x04 list's range): which list entries get +0x19A each update.
    slices: Range,
    /// Spawner +0x28 / +0x34 / +0x2C / +0x30.
    type_rr: usize,
    counters: Vec<u8>,
    spawned: u32,
    pub limit: u32,
    pub peds: Vec<Ped>,
    /// The polygons' pedestrian counts (the 3-byte records' first byte; zeroed by the reset FUN_0045E7C8).
    pub counts: Vec<u8>,
    /// The obstacle table (root +0xDC → 20 records, FUN_00464E78) as the props' identities (`TableProp::id`: it keeps
    /// the object pointers until its next refill), and the count of walkers that ran the avoidance in the last update
    /// (DAT_006194A8), which gates the table's refill.
    pub table: Vec<u64>,
    avoiders: u32,
    /// DAT_006194A0: the pedestrians in a fence reaction.
    pub fences: u32,
    /// The dives' speech events this update (audio event 0x24), each the pedestrian's female flag.
    pub speech: Vec<bool>,
}

impl Peds {
    /// The setup: FUN_00469658 (counts 0, the zone walk and the range reset) and FUN_0045E548's limit for `views`.
    pub fn new(pack: PedPack, views: usize) -> Peds {
        let limit = if views < 2 { 1000 } else { 10 }.min(LIMIT_CAP);
        let mut range = Range { total: 0, step: pack.candidate_step as i32, ..Default::default() };
        range.reset();
        // FUN_00464D18 → FUN_004648C0: the active list emptied and its window reset, the stored total kept.
        let mut slices = Range { total: pack.slice_total as i32, step: pack.slice_step as i32, ..Default::default() };
        slices.reset();
        let n = pack.pool as usize;
        Peds {
            pool: vec![Instance { idle: false, timer: 0.0, react: React::default(), pending: None }; n],
            free: (0..n).collect(),
            cursor: 0,
            walk_end: pack.polygons.len(),
            candidates: Vec::new(),
            range,
            slices,
            type_rr: 0,
            counters: pack.look_counters.clone(),
            spawned: 0,
            limit,
            peds: Vec::new(),
            counts: vec![0; pack.polygons.len()],
            table: Vec::new(),
            fences: 0,
            speech: Vec::new(),
            avoiders: 0,
            pack,
        }
    }

    /// FUN_0045E7C8, the race-end reset (with root +0xFC / +0xFD set, 1 in every pack): the spawner FUN_00469658 (the
    /// type round robin +0x28 and the spawned count +0x2C zeroed; the zone walk FUN_005007E0 back to polygon 0 of all,
    /// the candidates emptied; the candidate range FUN_00590E60(…, 0, 20): total 0, step 20), every pooled instance
    /// reset (FUN_0045F350(inst, 0), which clears +0x154, so FUN_0045F918 says not live and FUN_00465868 puts each
    /// back on the free list), DAT_006194A8 = 0, the active list emptied with its window set to total 50 / step 10
    /// (FUN_00464D18 → FUN_00464770 with DAT_006672B4 / DAT_006672BC), the obstacle table emptied, and the polygons'
    /// counts zeroed. The look counters (spawner +0x34) and DAT_006194A0 (`fences`) are not touched. FUN_0045EC18's
    /// re-placing does nothing with the shipped packs: the placed instances (root +0x68, count +0x6C) are 0 and root
    /// +0x7C is −1 in every city, so neither loop runs (and FUN_0045EB20's list +0xC0 stays empty).
    /// FUN_00465868: every instance of the pool reset in order (FUN_0045F350(inst, 0), one draw each) and pushed back
    /// on the free list, so the first taken is the last instance. Run by the reset and by the session start
    /// (FUN_001A3AA8 → FUN_0045E7C8, 0x1A3BDC).
    pub fn reset_pool(&mut self, rand: &mut impl FnMut() -> u32) {
        self.pool = (0..self.pool.len()).map(|_| Instance::reset(rand)).collect();
        self.free = (0..self.pool.len()).collect();
    }

    pub fn reset(&mut self, rand: &mut impl FnMut() -> u32) {
        self.reset_pool(rand);
        self.type_rr = 0;
        self.spawned = 0;
        self.cursor = 0;
        self.walk_end = self.pack.polygons.len();
        self.candidates.clear();
        self.range = Range { total: 0, step: 20, ..Default::default() };
        self.range.reset();
        self.peds.clear();
        self.avoiders = 0;
        self.slices = Range { total: 50, step: 10, ..Default::default() };
        self.slices.reset();
        self.table.clear();
        self.counts.iter_mut().for_each(|c| *c = 0);
        // The 3-byte records become { 0, cap, 0xFF }: the cap keeps its value, the maximum is gone.
        self.pack.polygons.iter_mut().for_each(|p| p.max = -1);
    }

    /// FUN_0045E180(density): each polygon's cap from its weight (+0x24) × the density, clamped to 0..127, and its
    /// maximum (the third byte): with no maximum (negative) (int)(x + 0.75); else the maximum when it is below x, else
    /// (int)(x + 0.75); a result below 0 as a byte stores 0. The race's parse runs it with race +0x670 or the
    /// session's pedestrian level (vt+0xC4 FUN_003D8678, `traffic::race_ped_density`).
    pub fn apply_density(&mut self, density: f32) {
        for p in &mut self.pack.polygons {
            let x = (p.weight * density).clamp(0.0, 127.0);
            let v = if 0 <= p.max && (p.max as f32) < x { p.max as i32 } else { (x + 0.75) as i32 };
            p.cap = (v as i8).max(0) as u8;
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
        // FUN_00466B10: a kind 1 polygon sets +0x191.
        if poly.kind == 1 {
            ped.react.crossing = true;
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
    /// trains as higher: the pool's instances lie in `<city>_peds.pck`'s image, loaded in the city's world state
    /// (FUN_001BDB10 at 0x1BDC24) before `<city>_traffic.pck` (0x1BDDF4 / 0x1BDE14: the traffic cars and the trains in
    /// its image) and the race's racers (GU-118; an inference from that order, seen in the San Diego save state's
    /// object grid).
    #[allow(clippy::too_many_arguments)]
    fn avoid(pack: &PedPack, counts: &mut [u8], p: &mut Ped, i: usize, peds: &[Ped], objects: &[(Vec3, f32, Vec3)], props: &[(Vec3, f32)], rand: &mut impl FnMut() -> u32) {
        let (own, facing) = (p.position, p.facing);
        let mut member: Option<(Vec3, f32, Vec3, Vec3, bool)> = None;
        let mut min = f32::MAX;
        // The member's grid entry (instance + 4) ≤ the walker's + 4: an instance earlier in the pool array.
        let others = peds.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, q)| (q.position, PED_RADIUS, q.velocity, q.instance < p.instance));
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
            // 0x468CD0: also +0x191 and +0x154 bit 1 cleared.
            switch(p, IDLE, false);
            p.react.crossing = false;
            p.react.frozen = false;
        }
    }

    /// One update (FUN_00469700): the zone walk, despawns, spawns, and the walk's restart; then each instance's clock.
    /// `rand` is the shared seed DAT_006D5550's `(seed >> 16) & 0x7FFF`; `frames` the slots' frame counts and loop
    /// flags by group and index. `grid` is the object grid's origin (`avoid::grid_origin`) and `objects` its other
    /// members' positions and vt+0x18 radii (the cars' bound radius, the traffic cars' +0x270, the train segments'
    /// half length); the pedestrians add themselves (0.5, DAT_00667384).
    /// `root` is a Transformed slot's root position (channels 0..2) at a frame (None for other slots: no root motion).
    /// The objects carry their vt+0x10 velocity too (the bodies' +0x40; trains 1.2 · speed along −z). `player` is player 0's car (FUN_0051A050 → FUN_0051B808) and
    /// `props` the level's prop objects by stable index with their place in the level query's order
    /// (`Props::ped_obstacles`), for the obstacle table.
    /// FUN_00466A68 / FUN_0045F938: the ped's (x, z) inside its current polygon.
    fn on_polygon(pack: &PedPack, p: &Ped) -> bool {
        pack.polygons.get(p.polygon as usize).is_some_and(|q| inside(p.position.x, p.position.z, &q.vertices.iter().filter_map(|&v| pack.vertices.get(v as usize).copied()).collect::<Vec<_>>()))
    }

    /// FUN_00467138: of the current polygon's portal edges whose polygon across is closed (FUN_00467328 =
    /// FUN_005A0C68: kind 3 or 4), the one nearest the ped (FUN_0023A648, below DAT_006675D0 = FLT_MAX): its kind and
    /// its ends.
    fn closed_edge(pack: &PedPack, p: &Ped) -> Option<(u8, Vec3, Vec3)> {
        let poly = pack.polygons.get(p.polygon as usize)?;
        let mut best: Option<(f32, (u8, Vec3, Vec3))> = None;
        for &e in &poly.edges {
            let Some(edge) = pack.edges.get(e as usize) else { continue };
            let Some(q) = pack.polygons.get(edge[2] as usize) else { continue };
            if !(3..=4).contains(&q.kind) {
                continue;
            }
            let (Some(&a), Some(&b)) = (pack.vertices.get(edge[0] as usize), pack.vertices.get(edge[1] as usize)) else { continue };
            let d2 = nearest_on(a, b - a, p.position).distance_squared(p.position);
            if best.is_none_or(|(d, _)| d2 < d) {
                best = Some((d2, (q.kind, a, b)));
            }
        }
        best.map(|b| b.1)
    }

    /// FUN_004601E8(ped, escape, kind, a, b): a fence (kind 3: not when rand % 101 < 31 or more than 3 already are,
    /// else counted in DAT_006194A0; slots 8 / 9 / 10) or an alcove (kind 4: the walker's arrive² = DAT_0061949C = 0;
    /// slots 5 / 6 / 7), through FUN_00461808: the edge's point nearest the ped (b for a degenerate edge) must lie ahead
    /// along the escape and within 14 m, then FUN_004619A0 runs there.
    fn take_edge(&mut self, p: &mut Ped, escape: Vec3, kind: u8, a: Vec3, b: Vec3, rand: &mut impl FnMut() -> u32) -> bool {
        let (s1, s2, s3) = if kind == 3 {
            if rand() % 101 < 31 || 3 < self.fences {
                return false;
            }
            self.fences += 1;
            p.react.fence = true;
            (8, 9, 10)
        } else {
            p.arrive2 = 0.0;
            (5, 6, 7)
        };
        let ab = b - a;
        let point = if 0.001 < ab.length_squared() { nearest_on(a, ab, p.position) } else { b };
        let v = point - p.position;
        if escape.dot(v) <= 0.0 || EDGE_D2 < v.length_squared() {
            return false;
        }
        walk_to(p, point, s1, s2, s3)
    }

    /// FUN_004610B0 for a fired stimulus in state 5: FUN_00461260 (kinds 0..2), FUN_004615A0 (3) or FUN_00461630 (4).
    fn respond(&mut self, p: &mut Ped, s: Stimulus, clip: usize, group: usize, senses: &Senses, rand: &mut impl FnMut() -> u32) {
        match s.kind {
            // FUN_00461630: the walker skipped (+0x154 bit 1), the facing to the escape, the clip then idle until the
            // threat is gone, then the walk once.
            4 => {
                p.react.frozen = true;
                face(p, s.escape, false);
                play(p, clip, IDLE, WALK);
            }
            // FUN_004615A0: on a crossing (+0x191) while heading for the main target (the walker's +0x44 bit 0, cleared
            // by a temporary target, FUN_00467AE8's mask −2) the fast walk three times (+0x192); else the facing (no
            // return point), the clip, the walk.
            3 => {
                if p.react.crossing && p.detour.is_none() {
                    p.react.hurry = true;
                    play(p, 1, 1, 1);
                } else {
                    face(p, s.escape, false);
                    play(p, clip, NONE, WALK);
                }
            }
            _ => {
                if p.slot == clip {
                    return;
                }
                // FUN_001A4660(event 0x24, player, 0, type +0x48 == 1): the dive's speech line (`GameAudio::ped_speech`).
                self.speech.push(self.pack.types.get(p.kind).is_some_and(|t| t.female));
                if let Some((kind, a, b)) = Self::closed_edge(&self.pack, p) {
                    if self.take_edge(p, s.escape, kind, a, b, rand) {
                        return;
                    }
                }
                // FUN_0045FED0: the probe from 1.5 m up along the escape for the clip's +4 length + 5 m, then (when
                // clear) the reverse; a hit on either → FUN_00460118 walks to that hit (at the ped's height) and plays
                // the pancake (11, 12, 12).
                let (lateral, length) = (senses.clip)(group, clip);
                let from = p.position + Vec3::Y * 1.5;
                let e = s.escape.normalize_or_zero() * (length + 5.0);
                if let Some(hit) = (senses.ray)(from, from + e).or_else(|| (senses.ray)(from, from - e)) {
                    walk_to(p, Vec3::new(hit.x, p.position.y, hit.z), 11, 12, 12);
                    return;
                }
                let escape = s.escape;
                // A lateral clip (+10) faces the car and, off the side flag, plays the next slot; else the escape.
                let mut clip = clip;
                if lateral {
                    face(p, s.toward, true);
                    if !s.side {
                        clip += 1;
                    }
                } else {
                    face(p, escape, true);
                }
                p.react.ground = true;
                play(p, clip, NONE, 2);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, dt: f32, zones: &[Zone], grid: (f32, f32), objects: &[(Vec3, f32, Vec3)], player: Option<Vec3>, props: &[TableProp], senses: &Senses, rand: &mut impl FnMut() -> u32, frames: &impl Fn(usize, usize) -> Option<(usize, bool)>, root: &impl Fn(usize, usize, usize) -> Option<Vec3>) {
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
        // The active list's removal FUN_004649D0: the last entry takes the freed place (and is tested next), then the
        // window's total becomes the count (FUN_00590EE0) and its end is recomputed (FUN_00590F10).
        let mut i = 0;
        while i < self.peds.len() {
            let p = &self.peds[i];
            if !Zone::retains(zones, p.position) {
                let p = self.peds.swap_remove(i);
                Self::leave(&mut self.counts, &p);
                // FUN_00465BE8: back on the free list, keeping its state.
                if let Some(slot) = self.pool.get_mut(p.instance) {
                    *slot = Instance::keep(&p);
                }
                self.free.push(p.instance);
                self.slices.set_total(self.peds.len() as i32);
                self.slices.window();
            } else {
                i += 1;
            }
        }
        self.spawned = self.spawned.saturating_sub((before - self.peds.len()) as u32);
        // FUN_00469750.
        if !self.candidates.is_empty() && (self.peds.len() as u32) < self.pack.active_capacity {
            self.range.set_total(self.candidates.len() as i32);
            self.range.window();
            let mut cursor = self.range.start;
            while cursor <= self.range.end && !self.free.is_empty() {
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
                        // FUN_00465AF8: the free list's last instance, with what it kept.
                        let Some(instance) = self.free.pop() else { break };
                        let mut kept = self.pool[instance].clone();
                        let slot = if rand() % 101 < 41 { IDLE } else { WALK };
                        // FUN_0045F990 / FUN_0045F708: at the point, facing nothing, home polygon both current and next.

                        kept.react.back = kept.react.back.map(|_| position);
                        let mut ped = Ped { instance, position, kind: k, look: self.counters.get(k).copied().unwrap_or(0), slot, frame: 0.0, scale: 1.0, polygon: polygon as u16, next: polygon as u16, target: position, facing: Vec3::ZERO, arrive2: ARRIVE2, rate: 1.0, next_rate: 1.0, pending: kept.pending, idle: kept.idle, timer: kept.timer, velocity: Vec3::ZERO, detour: None, react: kept.react, head: HeadTurn::default(), slice: false, relight: true, rig: Rig::RESET };
                        // The instance's old rig (+0x30) and +0x19A stay with it, but bit 3 (FUN_0045F538) refreshes the
                        // rig at its first drawn frame, before the upload, and this update's slice pass writes +0x19A.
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
        // clears the table and fills it with the first 20 props within 30 m of player 0 in the level query's order
        // (`table_order`); then FUN_0045FA40 zeroes the count. Without such walkers the table stays.
        if 0 < self.avoiders {
            self.table.clear();
            if let Some(at) = player {
                self.table = table_order(props, at);
            }
        }
        self.avoiders = 0;
        // Each record read through its object (its position now, even out of the level); a break part through its pool
        // entry (`props::part_entry_id`: a recycled entry reads its new part). An entry a reset freed has no part here:
        // the game's FUN_00468D60 would read the bound pointer at address 0x0C through the cleared archetype and fault
        // on the EE (`Props::ped_obstacles`); the port leaves the record out (PC-only).
        let table: Vec<(Vec3, f32)> = self.table.iter().filter_map(|&id| props.iter().find(|o| o.id == id)).map(|o| (o.at, o.size)).collect();
        // FUN_00464040 → FUN_00464298 per threat: the pedestrians in a 3 × 3 block of grid cells (20 m) whose
        // FUN_0046A1A0 passes are alerted (FUN_00463DD0: mode 2 unless 3). A moving car's block leans along its
        // direction (FUN_004FF5B0: per axis c − 2..c below −0.5, c..c + 2 above 0.5, else c − 1..c + 1); a stopped
        // one's is centred (FUN_004FEF40).
        let cell = |v: Vec3| (((v.x - grid.0) / 20.0).floor() as i32, ((v.z - grid.1) / 20.0).floor() as i32);
        let span = |c: i32, d: f32, moving: bool| if moving && d < -0.5 { (c - 2, c) } else if moving && 0.5 < d { (c, c + 2) } else { (c - 1, c + 1) };
        for t in senses.threats {
            let c = cell(t.position);
            let moving = 0.0 < t.speed;
            let (xs, zs) = (span(c.0, t.dir.x, moving), span(c.1, t.dir.z, moving));
            for k in 0..self.peds.len() {
                let q = cell(self.peds[k].position);
                if (xs.0..=xs.1).contains(&q.0) && (zs.0..=zs.1).contains(&q.1) && self.peds[k].react.alert != 3 && t.assess(self.peds[k].position, Self::on_polygon(&self.pack, &self.peds[k])).is_some() {
                    self.peds[k].react.alert = 2;
                }
            }
        }
        // Each instance (FUN_00460988 → FUN_00460AF8) in the default reaction state 5 (FUN_00461760) with the
        // walk-mesh behaviour (vtable 0x632D28) and no walker flags.
        for i in 0..self.peds.len() {
            let mut p = self.peds[i].clone();
            // FUN_00464A48: the entries in the window get +0x19A (the window's start advancing per entry).
            let slice = self.slices.take(i);
            p.slice = slice;
            // FUN_004607E8 before the move: +0xB8, which the avoidance and the ground probe read (not the draw's LOD).
            let (level, car) = activity(senses.threats, p.position);
            // Its end (0x460884..0x4608A8): alert (kind 3) or beside a stopped car (4) at level 0, it watches the car.
            p.head.target = car.filter(|_| level == 0 && p.react.state != 5 && 3 <= p.react.kind);
            p.head.time += dt;
            let group = self.pack.types.get(p.kind).map_or(0, |t| usize::from(t.group.starts_with('f')));
            // FUN_004638C8's perception: 2 → 3; 3 assesses the nearest threat (FUN_00464540 → FUN_0046A1A0; none → 4)
            // into a stimulus with a clip by its kind (DAT_00619810..3C, one seed draw each; kind 4 picks one of four,
            // not the last, and runs the time down); 4 waits until no threat is within 8.5 m (FUN_004644A0), then the
            // stimulus is cleared and the mode returns to 1 with a new time.
            let mut stimulus = None;
            let mut cleared = false;
            let mut timed_out = false;
            if p.react.alert == 2 {
                p.react.alert = 3;
            }
            if p.react.alert == 3 {
                let here = p.position;
                let nearest = senses.threats.iter().min_by(|a, b| a.position.distance_squared(here).total_cmp(&b.position.distance_squared(here)));
                match nearest.and_then(|t| t.assess(here, Self::on_polygon(&self.pack, &p))) {
                    None => p.react.alert = 4,
                    Some(st) => {
                        let r = rand();
                        let clip = match st.kind {
                            0 | 1 => 13,
                            2 => [16, 14][(r % 2) as usize],
                            3 => 22,
                            _ => {
                                let mut k = r % 4;
                                if k == u32::from(p.react.pick) {
                                    k = (k + 1) % 4;
                                }
                                p.react.pick = k as u8;
                                p.timer -= dt;
                                if p.timer <= 0.0 {
                                    timed_out = true;
                                    p.timer = idle_time(rand);
                                }
                                [20, 21, 18, 19][k as usize]
                            }
                        };
                        stimulus = Some((st, clip));
                    }
                }
            } else if p.react.alert == 4 && !senses.threats.iter().any(|t| t.position.distance(p.position) < CALM) {
                cleared = true;
                p.timer = idle_time(rand);
                p.react.alert = 1;
            }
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
                } else if stimulus.is_some() {
                    p.timer = idle_time(rand);
                    p.idle = false;
                }
            }
            // FUN_00460F20: a timed-out stimulus of the running kind, or one more urgent (lower kind) than a running
            // kind 3 / 4 reaction, resets the reaction (FUN_00461760; a kind 4 one also ends the walker skip) without the
            // handler. Else FUN_004610B0: a stimulus in state 5 starts the reaction (+0x17C = its kind); a cleared one
            // sets the done flag (FUN_00461CA0) and leaves the fence count; a cleared kind 4 ends the walker skip.
            let current = p.react.kind;
            let interrupt = stimulus.is_some_and(|(st, _)| (timed_out && st.kind == current) || !(current <= st.kind || p.react.state == 5 || current < 3));
            if interrupt {
                if current == 4 {
                    p.react.frozen = false;
                    p.react.crossing = false;
                }
                p.react.hurry = false;
                // FUN_00461760: +0x174 = +0x17C = 5.
                p.react.state = 5;
                p.react.kind = 5;
                p.react.slots = [NONE; 4];
                p.react.done = true;
            } else {
                if let Some((st, clip)) = stimulus {
                    if p.react.state == 5 {
                        p.react.kind = st.kind;
                        self.respond(&mut p, st, clip, group, senses, rand);
                    }
                }
                if cleared {
                    p.react.done = true;
                    if p.react.fence {
                        p.react.fence = false;
                        self.fences = self.fences.saturating_sub(1);
                    }
                    if p.react.kind == 4 {
                        p.react.frozen = false;
                    }
                }
            }
            let old = p.position;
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
            // The avoidance runs at +0xB8 < 2 in reaction state 5 with a step over 1 mm, DAT_006194AC (1) and the update
            // slice +0x19A set, counted in DAT_006194A8.
            let avoiding = level < 2 && p.react.state == 5 && 0.001 < step.length() && slice;
            if avoiding {
                self.avoiders += 1;
            }
            // FUN_00468140: at the current target (within √arrive2) take its height and arrive (FUN_00469350); else
            // avoid, then move by the step.
            // A stopped car's reaction skips the walker (+0x154 bit 1).
            let current = p.detour.unwrap_or(p.target);
            if p.react.frozen {
            } else if (current - p.position).length_squared() <= p.arrive2 {
                p.position.y = current.y;
                Self::arrive(&self.pack, &mut self.counts, &mut p, rand);
            } else {
                if avoiding {
                    Self::avoid(&self.pack, &mut self.counts, &mut p, i, &self.peds, objects, &table, rand);
                }
                p.position += step;
            }
            // FUN_00468140: with no reaction (+0x174 and +0x17C both 5), moving towards the main target (+0x44 bit 1
            // clear), the facing approaches the target's direction (FUN_002447F8, π/2 per second per component).
            if !p.react.frozen && step != Vec3::ZERO && p.detour.is_none() && p.react.state == 5 && p.react.kind == 5 {
                let want = (p.target - p.position).normalize_or_zero();
                for k in 0..3 {
                    let (f, w) = (p.facing[k], want[k]);
                    p.facing[k] = if f < w { (f + TURN_RATE * dt).min(w) } else if w < f { (f - TURN_RATE * dt).max(w) } else { f };
                }
            }
            // FUN_0045F0A0 for a dived ped at +0xB8 0 in its update slice (0x460E68..0x460E84): the ground probe from 1 m above the old position to 1 m below the new
            // one sets the height (GU-118: through the level ray).
            if p.react.ground && level == 0 && slice {
                if let Some(hit) = (senses.ground)(old + Vec3::Y, p.position - Vec3::Y) {
                    p.position.y = hit.y;
                }
            }
            // FUN_00461A98: 0 → 1 at the walk target (FUN_00467A80, 0.55 m on x / z) or once off it; 1 → 2 and 3 → 4
            // when the clip is finished (FUN_004637B0: count ≤ frame + rate); 2 → 3 on the done flag; 4 → 5: the walk
            // (FUN_00461698) and the walker resumes (FUN_00467F20: arrive² 0.35, back to the return point if saved,
            // the facing snapped to the target).
            let finished = frames(group, p.slot).is_some_and(|(n, _)| n as f32 <= p.frame + p.rate);
            match p.react.state {
                0 if p.detour.is_none_or(|d| Vec3::new(d.x - p.position.x, 0.0, d.z - p.position.z).length() < REACH) => enter(&mut p, 1),
                1 if finished => enter(&mut p, 2),
                2 if p.react.done => enter(&mut p, 3),
                3 if finished => enter(&mut p, 4),
                4 => {
                    // FUN_00461D10 (FUN_00461A98's state 4): +0x17C = 5, +0x25 cleared, state 5, then FUN_00461698.
                    p.react.state = 5;
                    p.react.kind = 5;
                    if !std::mem::take(&mut p.react.hurry) {
                        switch(&mut p, WALK, false);
                    }
                    p.arrive2 = ARRIVE2;
                    p.detour = p.react.back.take();
                    p.facing = (p.detour.unwrap_or(p.target) - p.position).normalize_or_zero();
                }
                _ => {}
            }
            self.peds[i] = p;
        }
        // The window moves on (FUN_00590EA8) until it passes the total, then starts again (FUN_00590E38).
        self.slices.next();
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
                polygons.push(Polygon { vertices: vec![v, v + 1, v + 6, v + 5], edges: Vec::new(), kind: 0, enabled: 1, count: 0, cap: 1, weight: 72.0, max: -1 });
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
            groups: Vec::new(),
            vertices,
            polygons,
            edges,
            types: ["m1", "m2", "f1", "f2"].iter().map(|n| mc3_assets::peds::BodyType { name: n.to_string(), group: if n.starts_with('f') { "fped01" } else { "mped01" }.into(), female: n.starts_with('f') }).collect(),
            limit: 50,
            pool: 50,
            active_capacity: 50,
            zone_step: 10,
            candidate_capacity: 100,
            candidate_step: 20,
            look_counters: vec![13, 7, 0, 8],
            slice_total: 50,
            slice_step: 10,
        }
    }

    #[test]
    fn the_density_sets_each_polygons_cap() {
        let mut peds = Peds::new(pack(), 1);
        // Weight 72: 72 · 0.01389 = 1.0 → 1; at 0.006945 → 0.5 → 1; at 0 → 0; at 0.0278 → 2.
        peds.apply_density(0.01389);
        assert_eq!(peds.pack.polygons[0].cap, 1);
        peds.apply_density(0.006945);
        assert_eq!(peds.pack.polygons[0].cap, 1);
        peds.apply_density(0.0);
        assert_eq!(peds.pack.polygons[0].cap, 0);
        peds.apply_density(0.0278);
        assert_eq!(peds.pack.polygons[0].cap, 2);
        // A maximum below the scaled weight caps it; the reset removes the maximum.
        peds.pack.polygons[0].max = 1;
        peds.apply_density(0.0278);
        assert_eq!(peds.pack.polygons[0].cap, 1);
        peds.reset(&mut || 0);
        assert_eq!(peds.pack.polygons[0].max, -1);
        peds.apply_density(0.0278);
        assert_eq!(peds.pack.polygons[0].cap, 2);
        // Clamped at 127.
        peds.apply_density(10.0);
        assert_eq!(peds.pack.polygons[0].cap, 127);
    }

    #[test]
    fn threats_sort_pedestrians_into_reaction_kinds() {
        // A car at the origin heading +z at 20 m/s (45 mph: k = 0, so R 25, r1 10, r2 7), not sliding.
        let t = Threat::new(Vec3::ZERO, Vec3::new(0.0, 0.0, 20.0), Vec3::Z, 20.0, 0.0, false, false, false, false);
        let k = |x: f32, z: f32| t.assess(Vec3::new(x, 0.0, z), true).map(|s| (s.kind, s.escape));
        assert_eq!(k(0.3, 5.0), Some((0, Vec3::new(0.3, 0.0, 0.0))));
        assert_eq!(k(1.0, 5.0).map(|s| s.0), Some(1));
        assert_eq!(k(0.3, 15.0), Some((3, Vec3::new(-0.3, 0.0, -15.0))));
        assert_eq!(k(1.5, 6.0), Some((2, Vec3::new(1.5, 0.0, 0.0))));
        assert_eq!(k(3.0, 5.0), None);
        assert_eq!(k(0.0, -5.0), None);
        assert_eq!(k(0.0, 30.0), None);
        // A car at 0.5 m/s or less is a stopped one: kind 4 within 8 m for a ped on its polygon.
        let stopped = Threat::new(Vec3::ZERO, Vec3::new(0.0, 0.0, 0.4), Vec3::Z, 0.4, 0.0, false, false, false, false);
        assert_eq!(stopped.assess(Vec3::new(3.0, 0.0, 3.0), true).map(|s| s.kind), Some(4));
        assert_eq!(stopped.assess(Vec3::new(3.0, 0.0, 3.0), false), None);
        assert_eq!(stopped.assess(Vec3::new(9.0, 0.0, 0.0), true), None);
        // Turning (steer > 0.2 at 11 m/s or more) flips the escape on the side the record's +0x38 does not match.
        let left = Threat::new(Vec3::ZERO, Vec3::new(0.0, 0.0, 20.0), Vec3::Z, 20.0, 0.5, false, false, false, false);
        assert_eq!(left.assess(Vec3::new(0.3, 0.0, 5.0), true).map(|s| s.escape), Some(Vec3::new(0.3, 0.0, 0.0)));
        assert_eq!(left.assess(Vec3::new(-0.3, 0.0, 5.0), true).map(|s| s.escape), Some(Vec3::new(0.3, 0.0, 0.0)));
    }

    #[test]
    fn a_threatened_walker_runs_its_reaction_then_walks_on() {
        let mut peds = Peds::new(pack(), 1);
        peds.limit = 0;
        peds.peds.push(walker(Vec3::new(105.0, 0.0, 5.0), Vec3::new(105.0, 0.0, 9.0)));
        let zones = [Zone::new(Vec3::new(105.0, 0.0, 5.0), Vec3::Z)];
        let mut seed = 7u32;
        let mut rand = || {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            (seed >> 16) & 0x7FFF
        };
        let frames = |_: usize, _: usize| Some((10usize, true));
        let threats = [Threat::new(Vec3::new(105.0, 0.0, -3.0), Vec3::new(0.0, 0.0, 20.0), Vec3::Z, 20.0, 0.0, false, false, false, false)];
        let senses = Senses { threats: &threats, ray: &|_, _| None, ground: &|_, _| None, clip: &|_, _| (false, 0.0) };
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &senses, &mut rand, &frames, &|_, _, _| None);
        // Head on within r1: kind 0, the avoidRun slot (13) facing the escape (on the line: the direction turned π/2).
        let p = &peds.peds[0];
        assert_eq!((p.react.alert, p.react.state, p.slot, p.react.slots), (3, 1, 13, [2, 13, NONE, 2]));
        assert!(p.facing.z.abs() < 1.0e-5 && (p.facing.x.abs() - 1.0).abs() < 1.0e-5);
        // The car gone: the clip, then the run once (state 3), then the walk again.
        let mut states = Vec::new();
        for _ in 0..30 {
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
            states.push(peds.peds[0].react.state);
        }
        let p = &peds.peds[0];
        assert_eq!((p.react.alert, p.react.state, p.slot, p.react.done), (1, 5, WALK, true));
        assert!(states.contains(&3) && states.contains(&4));
    }

    #[test]
    fn pool_instances_are_taken_last_first_and_keep_their_state() {
        let mut peds = Peds::new(pack(), 1);
        let mut lcg = crate::engine_sound::Lcg::new(5);
        let mut rand = || lcg.next();
        peds.reset_pool(&mut rand);
        let n = peds.pool.len();
        assert!(peds.pool.iter().all(|i| !i.idle && (10.0..=15.0).contains(&i.timer) && i.react.pick == u8::MAX));
        let frames = |_: usize, _: usize| Some((49usize, true));
        let zones = [Zone::new(Vec3::new(120.0, 0.0, 100.0), Vec3::Z)];
        for _ in 0..5 {
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        }
        assert!(!peds.peds.is_empty());
        // FUN_00465AF8 pops the stack: the first spawned is the last instance.
        assert_eq!(peds.peds[0].instance, n - 1);
        assert_eq!(peds.free.len() + peds.peds.len(), n);
        let first = peds.peds[0].instance;
        for p in &mut peds.peds {
            p.light(2, |_| Rig { ambient: Vec3::ONE, ..Rig::RESET });
            assert!(!p.relight);
        }
        let used: Vec<_> = peds.peds.iter().map(|p| p.instance).collect();
        peds.peds[0].react.pick = 2;
        peds.peds[0].pending = Some(IDLE);
        peds.peds[0].react.back = Some(Vec3::ONE);
        // Every view far away: all freed (FUN_00469A90), each instance keeping its state.
        let far = [Zone::new(Vec3::splat(1.0e5), Vec3::Z)];
        peds.update(1.0 / 60.0, &far, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        assert!(peds.peds.is_empty() && peds.free.len() == n);
        assert_eq!((peds.pool[first].react.pick, peds.pool[first].pending), (2, Some(IDLE)));
        // The return point's flag stays; the walker start puts the point at the new position.
        assert!(peds.pool[first].react.back.is_some());
        // Reuse without resetting the session. LOD 2 ignores slices, so
        // only the new start's bit 3 can replace the old lighting.
        for _ in 0..60 {
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
            if let Some(p) = peds.peds.iter_mut().find(|p| used.contains(&p.instance)) {
                assert!(p.relight);
                assert_eq!(p.light(2, |_| Rig::RESET).ambient, Rig::RESET.ambient);
                assert_eq!(p.light(2, |_| unreachable!()).ambient, Rig::RESET.ambient);
                return;
            }
        }
        panic!("no slot reused");
    }

    #[test]
    fn the_race_end_reset_frees_every_pedestrian_and_restarts_the_spawner() {
        let mut peds = Peds::new(pack(), 1);
        let mut lcg = crate::engine_sound::Lcg::new(5);
        let mut rand = || lcg.next();
        let frames = |_: usize, _: usize| Some((49usize, true));
        let zones = [Zone::new(Vec3::new(120.0, 0.0, 100.0), Vec3::Z)];
        for _ in 0..20 {
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        }
        assert!(!peds.peds.is_empty() && peds.counts.iter().any(|&c| c != 0));
        let counters = peds.counters.clone();
        peds.reset(&mut rand);
        assert_eq!(peds.free, (0..peds.pool.len()).collect::<Vec<_>>());
        assert!(peds.peds.is_empty() && peds.candidates.is_empty() && peds.table.is_empty());
        assert!(peds.counts.iter().all(|&c| c == 0));
        assert_eq!((peds.cursor, peds.walk_end, peds.spawned, peds.type_rr), (0, 16, 0, 0));
        assert_eq!(peds.range, Range { total: 0, step: 20, start: 0, end: -1 });
        assert_eq!(peds.slices, Range { total: 50, step: 10, start: 0, end: 10 });
        // The look counters carry on.
        assert_eq!(peds.counters, counters);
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
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &root);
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
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &root);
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
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        let i = peds.peds.iter().position(|p| p.slot == IDLE).expect("an idler");
        assert!(peds.peds[i].idle && (10.0..=15.0).contains(&peds.peds[i].timer));
        peds.peds[i].timer = 0.01;
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        let p = &peds.peds[i];
        assert!(p.slot == WALK && !p.idle && p.rate == p.scale && (10.0..=15.0).contains(&p.timer));
        // A queued idle plays only once the walk wraps, then at its queued rate.
        let p = &mut peds.peds[i];
        p.pending = Some(IDLE);
        p.rate = 1.0;
        p.next_rate = 1.0;
        p.frame = 47.5;
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        assert_eq!((peds.peds[i].slot, peds.peds[i].pending), (WALK, Some(IDLE)));
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        assert_eq!((peds.peds[i].slot, peds.peds[i].pending, peds.peds[i].rate), (IDLE, None, 1.0));
    }

    fn walker(position: Vec3, target: Vec3) -> Ped {
        Ped { instance: 0, position, kind: 0, look: 0, slot: WALK, frame: 3.0, scale: 1.2, polygon: 0, next: 1, target, facing: (target - position).normalize(), arrive2: ARRIVE2, rate: 1.2, next_rate: 1.0, pending: None, idle: false, timer: 0.0, velocity: Vec3::ZERO, detour: None, react: React::default(), head: HeadTurn::default(), slice: false, relight: false, rig: Rig::RESET }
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
    fn the_table_takes_the_query_order_within_its_cells_and_range() {
        let mut next = 0;
        let mut prop = |x: f32, z: f32, active: bool, link: u64| {
            next += 1;
            TableProp { id: next - 1, at: Vec3::new(x, 0.0, z), size: 1.0, cell: crate::props::level_cell(Vec3::new(x, 0.0, z)), listed: true, active, link }
        };
        let props = [
            prop(60.0, 10.0, false, 1), // cell (0, 1)
            prop(45.0, 10.0, false, 2), // cell (0, 0), inactive, older
            prop(40.0, 10.0, false, 3), // cell (0, 0), inactive, newer
            prop(30.0, 10.0, true, 1),  // cell (0, 0), active
            prop(45.0, -10.0, false, 9), // cell (−1, 0): the row before
            TableProp { listed: false, ..prop(44.0, 10.0, false, 10) }, // out of the level
            prop(45.0, 45.0, false, 4), // 36 m away: in the box, out of range
            prop(80.0, 10.0, true, 5),  // 35 m away
        ];
        assert_eq!(table_order(&props, Vec3::new(45.0, 0.0, 10.0)), [4, 3, 2, 1, 0]);
        // At most 20, the first in order.
        let many: Vec<_> = (0..30).map(|k| prop(10.0, 10.0, false, k)).collect();
        assert_eq!(table_order(&many, Vec3::new(10.0, 0.0, 10.0)), (18..38).rev().collect::<Vec<u64>>());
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
    fn activity_by_the_nearest_players_car() {
        let car = |x: f32, speed: f32| Threat::new(Vec3::new(x, 0.0, 0.0), Vec3::new(0.0, 0.0, speed), Vec3::Z, speed, 0.0, false, false, false, false);
        let at = |x: f32| Vec3::new(x, 30.0, 0.0);
        let slow = [car(0.0, 5.0)];
        assert_eq!([13.9, 14.1, 29.9, 30.1].map(|x| activity(&slow, at(x)).0), [0, 1, 1, 2]);
        // 80 mph = 35.76 m/s; only the nearest car counts.
        assert_eq!((activity(&[car(0.0, 35.7)], at(5.0)).0, activity(&[car(0.0, 35.8)], at(5.0)).0), (0, 2));
        assert_eq!(activity(&[car(0.0, 5.0), car(20.0, 40.0)], at(5.0)), (0, Some(Vec3::ZERO)));
        assert_eq!(activity(&[], at(0.0)), (2, None));
    }

    #[test]
    fn a_scared_head_turns_to_the_car() {
        let bone = glam::Mat4::from_translation(Vec3::new(0.0, 1.7, 0.0));
        // No car: the clip's pose, and the time is taken.
        let mut h = HeadTurn { target: None, direction: Vec3::ZERO, time: 0.5 };
        assert_eq!((h.turn(bone), h.time), (bone, 0.0));
        // 45° to the side at the head's height: there after 0.3 s (π / s per component), its place kept.
        let mut h = HeadTurn { target: Some(Vec3::new(5.0, 1.7, 5.0)), direction: Vec3::ZERO, time: 0.3 };
        let m = h.turn(bone);
        assert!((m.z_axis.truncate() - Vec3::new(1.0, 0.0, 1.0).normalize()).length() < 1e-5);
        assert_eq!(m.w_axis, bone.w_axis);
        // Live (PCSX2, San Diego CTF, walker 34): two 1/60 s frames from zero towards a car at −x, −y, +z.
        let mut l = HeadTurn { target: Some(Vec3::new(-878.3, 0.0, 59.4)), direction: Vec3::ZERO, time: 1.0 / 60.0 };
        let head = glam::Mat4::from_translation(Vec3::new(-874.3, 1.7, 46.9));
        assert!((l.turn(head).z_axis.truncate() - Vec3::new(-0.577, -0.577, 0.577)).length() < 1e-2);
        l.time = 1.0 / 60.0;
        l.turn(head);
        assert!((l.direction - Vec3::new(-0.105, -0.105, 0.105)).length() < 1e-2);
        // Behind: the head goes back to the clip's own direction.
        h.target = Some(Vec3::new(1.0, 1.7, -5.0));
        h.time = 1.0;
        assert!((h.turn(bone).z_axis.truncate() - Vec3::Z).length() < 1e-5);
    }

    #[test]
    fn lod_by_camera_distance() {
        assert_eq!(lod(Vec3::ZERO, Vec3::new(10.0, 50.0, 0.0)), 0);
        assert_eq!(lod(Vec3::ZERO, Vec3::new(14.5, 0.0, 0.0)), 2);
        assert_eq!(lod(Vec3::ZERO, Vec3::new(60.0, 0.0, 60.0)), 3);
    }

    #[test]
    fn the_rig_point_takes_off_the_turned_root_offset() {
        // Facing +x: row 0 = (0, 0, −1), row 2 = (1, 0, 0); the offset (x 0.5, z 2) turns to 0.5 · row 0 + 2 · row 2.
        let rows = rows(Vec3::X);
        let p = rig_point(Vec3::new(10.0, 1.0, 20.0), rows, Vec3::new(0.5, 0.0, 2.0));
        assert!((p - Vec3::new(8.0, 1.0, 20.5)).length() < 1e-6, "{p}");
        // No offset (a clip without Transformed, or a cutscene-driven instance): the translation.
        assert_eq!(rig_point(Vec3::new(10.0, 1.0, 20.0), rows, Vec3::ZERO), Vec3::new(10.0, 1.0, 20.0));
    }

    #[test]
    fn the_rig_refreshes_on_the_slice_short_of_lod_2_or_on_bit_3() {
        assert!(rig_due(true, 0, false));
        assert!(!rig_due(true, 2, false));
        assert!(!rig_due(false, 0, false));
        assert!(rig_due(false, 2, true));
        let lit = |l: u32| Rig { ambient: Vec3::splat(l as f32 + 0.5), ..Rig::RESET };
        let mut p = walker(Vec3::ZERO, Vec3::X);
        // Just spawned (bit 3) at LOD 2: refreshed once with n = 1, bit 3 cleared.
        p.relight = true;
        assert_eq!(p.light(2, lit).ambient, Vec3::splat(2.5));
        assert!(!p.relight);
        // Beyond 14 m on its slice: kept.
        p.slice = true;
        assert_eq!(p.light(2, |_| unreachable!()).ambient, Vec3::splat(2.5));
        // Within 14 m off its slice: kept; on it: refreshed.
        p.slice = false;
        assert_eq!(p.light(0, |_| unreachable!()).ambient, Vec3::splat(2.5));
        p.slice = true;
        assert_eq!(p.light(0, lit).ambient, Vec3::splat(0.5));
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
            peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        }
        assert!(!peds.peds.is_empty(), "nobody spawned");
        assert!(peds.peds.iter().all(|p| zones[0].accepts((p.position.x, p.position.z))));
        // The type round robin starts at type 1, and each type's look is its counter + 1.
        assert_eq!((peds.peds[0].kind, peds.peds[0].look), (1, 8));
        assert!(peds.peds.iter().all(|p| p.slot == WALK || p.slot == IDLE));
        // FUN_0045F538 sets +0x154 bit 3, so the first draw refreshes the rig.
        assert!(peds.peds.iter().all(|p| p.relight));
        // The spawner never raises a polygon's count, so each pass may spawn there again, up to the limit (GU-118).
        assert!(peds.peds.len() as u32 <= peds.limit);
        // Clocks advance by the rate (the scale).
        let before: Vec<f32> = peds.peds.iter().map(|p| p.frame).collect();
        peds.update(1.0 / 60.0, &zones, (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        assert!(peds.peds.iter().zip(&before).all(|(p, b)| (p.frame - b - p.scale).abs() < 1e-4 || p.frame == p.scale));
        // A view 1 km away: everyone is beyond circle 2 and despawns.
        peds.update(1.0 / 60.0, &[Zone::new(Vec3::new(5000.0, 0.0, 0.0), Vec3::Z)], (0.0, 0.0), &[], None, &[], &Senses::none(), &mut rand, &frames, &|_, _, _| None);
        assert!(peds.peds.is_empty());
    }

    #[test]
    fn the_update_window_gives_each_list_entry_one_update_in_five() {
        // 50 entries, step 10 (every pack): windows 0..10, 11..20, 21..30, 31..40, 41..49, then 0..10 again.
        let mut r = Range { total: 50, step: 10, ..Default::default() };
        r.reset();
        let mut seen = Vec::new();
        for _ in 0..6 {
            seen.push((0..50).filter(|&i| r.take(i)).collect::<Vec<_>>());
            r.next();
        }
        let span = |a: usize, b: usize| (a..=b).collect::<Vec<_>>();
        assert_eq!(seen, vec![span(0, 10), span(11, 20), span(21, 30), span(31, 40), span(41, 49), span(0, 10)]);
        // A removal leaves 7 entries: the total follows the count (FUN_00590EE0 resets a start past it).
        r.set_total(7);
        r.window();
        assert_eq!((0..7).filter(|&i| r.take(i)).count(), 7);
    }

    #[test]
    fn bone_rotation_is_x_then_z_then_y() {
        // FUN_005B6E90's rows are Rx · Rz · Ry (row vectors); the table's interpolation stays within 1e-4 of exact.
        let a = |r: f32| (r / std::f32::consts::PI * 32768.0) as i16;
        let (x, y, z) = (0.3f32, -0.5f32, 0.7f32);
        let m = bone_rotation(a(x), a(y), a(z));
        let rx = glam::Mat3::from_cols(Vec3::X, Vec3::new(0.0, x.cos(), x.sin()), Vec3::new(0.0, -x.sin(), x.cos()));
        let ry = glam::Mat3::from_cols(Vec3::new(y.cos(), 0.0, -y.sin()), Vec3::Y, Vec3::new(y.sin(), 0.0, y.cos()));
        let rz = glam::Mat3::from_cols(Vec3::new(z.cos(), z.sin(), 0.0), Vec3::new(-z.sin(), z.cos(), 0.0), Vec3::Z);
        // Row-vector rows as the engine's columns: the transpose of the row-vector product.
        let want = (rx.transpose() * rz.transpose() * ry.transpose()).transpose();
        assert!(m.abs_diff_eq(want, 1e-3), "{m} vs {want}");
        assert_eq!(sin_cos(0), (0.0, 1.0));
    }
}

//! Ambient traffic (AI-02; docs/formats/traffic.md): pools per density row, the area-weighted spawner, the signal
//! cycle that holds the stop vertices, and the per-car driving (cruise, braking, edge advance).

use mc3_assets::fs::OnDisk as _;
use crate::engine_sound::Lcg;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use mc3_assets::roadgraph::RoadGraph;
use mc3_assets::traffic::{Density, VehicleTune};
use std::path::Path;

/// The game's frame step (the traffic code runs once per 60 Hz frame).
const STEP: f32 = 1.0 / 60.0;
/// Driving constants copied by the traffic init (0x22DB30) from 0x6157EC..0x61580C (traffic.md "Driving constants").
const GAP_MARGIN: f32 = 3.0; // DAT_006B9EB0
const STOP_MARGIN: f32 = 1.0; // DAT_006B9EB4
const STOP_SPEED: f32 = 0.22352; // DAT_006B9EBC (0.5 mph)
const MAX_SPEED: f32 = 44.704; // DAT_006B9EC0 (100 mph)
const ACCEL: f32 = 2.68224; // DAT_006B9EC4 (6 mph/s)
const BRAKE_THRESHOLD: f32 = -1.78816; // DAT_006B9EC8 (−4 mph/s)
const MAX_DECEL: f32 = -35.7632; // DAT_006B9ECC (−80 mph/s)
const STOP_RANGE: f32 = 20.0; // 0x6157F8
const CORRIDOR_MARGIN: f32 = 0.2; // DAT_006B9EB8
/// DAT_006B9ED0 = DAT_006B7BC8 = −0.5 · 44.704 / −35.7632: seconds of look-ahead (FUN_00226730, at least 5 m).
const LOOK_TIME: f32 = 0.625;
/// Manager +0xA8: the share of cars the lane-change decision visits per frame; +0x198: seconds of speed added to the
/// lane-change landing distance.
const LANE_SHARE: f32 = 0.1;
const LANE_SPEED_TIME: f32 = 0.333;
/// The packed manager's fields (`<city>_traffic.pck`, identical in all four cities).
const SPAWN_STEP_M: f32 = 10.0; // +0x60
const ACTIVE_LIMIT_ONE_PLAYER: usize = 1000; // +0x68
const SPAWN_ATTEMPTS: usize = 2; // +0x9C
/// +0x64: the first pass's attempts (equal to +0xA0 = 25, which turns the view test off for it).
const INITIAL_ATTEMPTS: usize = 25;
/// +0xB0: the spawner's walk takes the listed roads from its cursor to cursor + 3 per call (FUN_0021B6C8).
const WALK_WINDOW: usize = 3;
/// The graph +0x5C object's +0x30: roads tested per incremental scan call (FUN_005000D8).
const SCAN_BUDGET: usize = 14;
/// FUN_00504150: the free capacity (road +0x28 − +0x24) a road needs to be listed (or the accumulator rule).
const LIST_FREE: f32 = 2.75;
/// DAT_0061B17C's static value (the road lookups' height tolerance).
const ROAD_TOLERANCE: f32 = 10.0;
/// +0x1A0: at most this many positions are tried along an edge (FUN_0021BC88).
const MAX_POSITIONS: usize = 10;
/// View circle 0 (FUN_00500E50 default): spawn samples must lie outside it.
const VIEW_NEAR: f32 = 175.0;
const CLEARANCE: f32 = 50.0; // +0xA4
/// +0x158..+0x164: squared x-z distances to the nearest view bounding update levels 0..4 (50, 100, 200, 225 m).
const LEVEL_BANDS: [f32; 4] = [2500.0, 10000.0, 40000.0, 50625.0];
/// Road +0x20 (FUN_005041F0): cars per metre of edge.
const ROAD_DENSITY: f32 = 0.08;

/// The race load FUN_003E9FF0 sets DAT_0061B174 = 4 (5 in a network session) through FUN_0021DD58 → FUN_00502C40
/// before the race parse; FUN_00502BB8 then lowers every road above 4 / 100 to it (FUN_00504210: when the road's
/// +0x20 exceeds it by more than 0.001).
pub const RACE_CAP: f32 = 0.04;

/// FUN_004B9820: a density level's cars per metre (0 none, 1 low, 2 medium, 3 high, 4 default = low).
pub fn traffic_level(level: i32) -> f32 {
    f32::from_bits(match level {
        0 => 0,
        2 => 0x3CA3_D70A,
        3 => 0x3D23_D70A,
        _ => 0x3C23_D70A,
    })
}

/// FUN_004B98A0: the level of a density (record +0x04): 4 below 0, then 0 / 1 / 2 / 3 from 0.009999 / 0.019999 /
/// 0.039999.
pub fn level_of(density: f32) -> i32 {
    match density {
        d if d < 0.0 => 4,
        d if d < 0.009999 => 0,
        d if d < 0.019999 => 1,
        d if d < 0.039999 => 2,
        _ => 3,
    }
}

/// FUN_004B9918: a pedestrian density level's value (0 none, 1 low 0.006945, 2 medium 0.010415, 3 / 4 high 0.01389).
pub fn ped_level(level: i32) -> f32 {
    f32::from_bits(match level {
        0 => 0,
        1 => 0x3BE3_92E2,
        2 => 0x3C2A_A3AD,
        _ => 0x3C63_92E2,
    })
}

/// The race's own densities (FUN_003D49D0): race +0x66C traffic and +0x670 pedestrians. Without `RaceDensity` the
/// constructor FUN_003D1EB0's 0.666 and FUN_004B9918(3); with it FUN_004B97E0(a) (a / 100 for 0 <= a < 100, else 1)
/// and 0 when b is 0, else FUN_004B9918(4).
pub fn race_density(raw: Option<[f32; 2]>) -> (f32, f32) {
    match raw {
        None => (f32::from_bits(0x3F2A_7EFA), ped_level(3)),
        Some([a, b]) => (if (0.0..100.0).contains(&a) { a / 100.0 } else { 1.0 }, if b == 0.0 { 0.0 } else { ped_level(4) }),
    }
}

/// Every road's +0x20 after a race's parse: the reset vt+0xC8, then the density apply vt+0xC4 (FUN_003D8678: race
/// +0x66C, or FUN_004B9820 of the session's traffic option +0x0C when it is not 4 and the race type is neither
/// autocross 21 nor frenzy 18), capped by FUN_00502BB8 at `RACE_CAP`.
pub fn race_road_density(raw: Option<[f32; 2]>, traffic_option: i32, race_type: usize) -> f32 {
    let d = if traffic_option != 4 && race_type != 21 && race_type != 18 { traffic_level(traffic_option) } else { race_density(raw).0 };
    if d - RACE_CAP > 0.001 { RACE_CAP } else { d }
}

/// A race's own road lists with the session's traffic option (+0x0C).
#[derive(Clone, Debug, Default)]
pub struct RaceRoads {
    /// `AmbientRoads`: road number and its percentage.
    pub ambient: Vec<(u16, f32)>,
    /// `ClosedRoads`: road numbers.
    pub closed: Vec<u16>,
    pub traffic_option: i32,
}

/// FUN_003D87D0: a listed road's +0x20: FUN_004B97E0 of its value (a / 100 for 0 <= a < 100, else 1), times the
/// traffic option's factor (DAT_006601E0: 0, 0.5, 1, 1.5) and capped at the option's level (FUN_004B9820); option 4
/// (the race's own) takes the value as it is, option 0 leaves the road alone.
fn ambient_road_density(value: f32, traffic_option: i32) -> Option<f32> {
    let d = if (0.0..100.0).contains(&value) { value / 100.0 } else { 1.0 };
    let factor = match traffic_option {
        0 => return None,
        1 => 0.5,
        2 => 1.0,
        3 => 1.5,
        _ => return Some(d),
    };
    Some((d * factor).min(traffic_level(traffic_option)))
}

/// FUN_005044C0: flag 2 on every edge of a closed road. (The race's unload FUN_003D8608 → FUN_00504528 takes it off the
/// edges without 0x20; the port loads the graph again with each race.)
pub fn close_road(graph: &mut RoadGraph, road: u16) {
    let Some(r) = graph.roads.get(road as usize) else { return };
    for &e in &r.edges {
        graph.edges[e as usize].flags |= 2;
    }
}

/// The pedestrians' density the race's parse applies (vt+0xC4 FUN_003D8678 → FUN_0045E180): race +0x670, or
/// FUN_004B9918 of the session's pedestrian option +0x10 when that is not 4 and the race is not autocross (21).
pub fn race_ped_density(raw: Option<[f32; 2]>, ped_option: i32, race_type: usize) -> f32 {
    if ped_option != 4 && race_type != 21 { ped_level(ped_option) } else { race_density(raw).1 }
}

/// FUN_004B9998: the level of a pedestrian density (record +0x08): 4 below 0, 0 at 0, then 1 below 0.010415, 2 below
/// 0.01389, else 3.
pub fn ped_level_of(density: f32) -> i32 {
    match density {
        d if d < 0.0 => 4,
        d if d == 0.0 => 0,
        d if d < f32::from_bits(0x3C2A_A3AD) => 1,
        d if d < f32::from_bits(0x3C63_92E2) => 2,
        _ => 3,
    }
}

/// View-region circles (FUN_00500E50 defaults: 175 / 275 / 350 m): circle 0 around the view, circles 1 / 2 around the
/// point 1.5 s of travel ahead. Roads whose bounding circle overlaps circle 1 are listed for spawning (the graph's
/// incremental scan, `scan_roads`; the first pass lists those overlapping circle 0), cars outside circle 2 of every
/// view are removed (FUN_0022EA50).
const SPAWN_RADIUS: f32 = 275.0;
pub const DESPAWN_RADIUS: f32 = 350.0;
/// Circles 1 and 2 sit 1.5 (0x61B16C) × region +8 ahead of the view (FUN_00500EA8 / FUN_00501080). The player's update
/// (0x512274..0x5122C0) sets view `player +116` from the player car's matrix (FUN_0051B808) with +8 = the car's speed
/// (vehicle +0xB0, m/s), or 50 without a vehicle (as the update at 0x317EA4).
const VIEW_AHEAD_TIME: f32 = 1.5;
const VIEW_DEFAULT_SPEED: f32 = 50.0;

/// A view's circles' centre (circles 1 / 2, FUN_00501080): `ahead` = VIEW_AHEAD_TIME × the car's speed along its
/// forward (x, z).
pub fn view_centre(position: Vec3, forward: Vec3, speed: Option<f32>) -> Vec3 {
    let ahead = Vec3::new(forward.x, 0.0, forward.z).try_normalize().unwrap_or(Vec3::ZERO);
    position + ahead * VIEW_AHEAD_TIME * speed.unwrap_or(VIEW_DEFAULT_SPEED)
}

/// A traffic view (the graph +0x5C object's view regions): FUN_00519900 sets their count to the local player count
/// (FUN_00502CC0 with FUN_004B7138) and each local player's update sets view `player +116` (its index, 0x511308) from
/// its car's matrix and speed (None without a vehicle: +8 = 50, and FUN_00500618 leaves its highway flag clear).
#[derive(Clone, Copy, Debug)]
pub struct TrafficView {
    pub position: Vec3,
    pub forward: Vec3,
    pub speed: Option<f32>,
}

/// A view region as the traffic uses it: circle 0's centre (the view's position), circles 1 / 2's centre and the
/// highway flag (+4 + i).
#[derive(Clone, Copy, Debug, Default)]
struct Region {
    position: Vec3,
    centre: Vec3,
    car: bool,
    highway: bool,
}

fn d2_xz(a: Vec3, b: Vec3) -> f32 {
    (a.x - b.x).powi(2) + (a.z - b.z).powi(2)
}

/// The player car as a grid object (type 0, vt+0x14 = 0x51B8A8): its position, forward (+0x18), half width and half
/// length (bound AABB max x / z) and bounding radius (bound +0x38); radius 1 without a vehicle.
#[derive(Clone, Copy, Debug)]
pub struct PlayerObstacle {
    pub position: Vec3,
    pub forward: Vec3,
    pub half_width: f32,
    pub half_length: f32,
    pub radius: f32,
}

pub struct TrafficModel {
    pub name: String,
    /// Pool +0x294 (FUN_0021F728): 1 bus, 2 taxi, 3 truck, 4 ambulance, 5 fire, 6 18-wheeler, else 0.
    pub category: u32,
    /// The window panes of `tune/traffic/<name>.mcambientwindow` (the model's tune +0x2F0, FUN_00220F90; none
    /// without a file, the constructor's count).
    pub windows: Vec<mc3_assets::traffic::AmbientWindowQuad>,
    /// The same file's chunks (tune +0x10 → pool +0x300, 0x50 each; count +0x38 → +0x328): each one's local matrix
    /// (FUN_00221248) and its model `_mdlidx` (+0x48), the car's loose parts (`traffic_parts`).
    pub chunks: Vec<(Mat4, usize)>,
    /// The packed pool's `m_forceChunkColor` (+0x304): the parts draw in `m_chunkColor` (`bit_colours`).
    chunk_forced: bool,
    /// The contact's body-bit colour per body-colour index (FUN_00227FC8): the packed pool's `m_chunkColor` when its
    /// `m_forceChunkColor` is set, else `BodyColorTune`[i] with alpha 1; None without a packed pool.
    pub bit_colours: Option<[Vec4; 8]>,
    /// The packed pool's `BodyColorTune` (+0x1FC) and `DrawDistance` (+0x1F8).
    paint: Option<[Vec3; 8]>,
    draw_distance: f32,
    pub scene: mc3_assets::Scene,
    base: Vec<Mat4>,
    pub id: Option<mc3_render::ModelId>,
    /// The pool's sizes from its bound's box (FUN_0021F988, traffic.md "Pool sizes"): +0x260 = −min z (front
    /// overhang), +0x270 = √(half length² + half width²) (the radius), +0x298 = −z of the `whl_l0` bone.
    front: f32,
    pub radius: f32,
    axle: f32,
    /// +0x264 / +0x268.
    half_width: f32,
    half_length: f32,
    /// `SpeedCoeff` (pool +0x8C) from the packed manager (`<city>_traffic.pck`), else the `.vehicle` tune.
    speed_coeff: f32,
    /// Pool size (density column 1) and the first slot of the pool.
    size: usize,
    first_slot: usize,
    /// The model's instances once (the scene holds one copy per car).
    template: Vec<mc3_assets::Instance>,
    /// Per template instance: a wheel the render poses (FUN_0022AEC8), Some(true) for the steered front one.
    wheels: Vec<Option<bool>>,
    /// Per template instance: on a `whl_lK` / `whl_rK` bone (K = 0..4), which the far node mask +0x2C8 leaves out
    /// (`far_hidden_nodes`).
    far_hidden: Vec<bool>,
    /// Pool +0x278: wheel phase steps per metre.
    wheel_phase: f32,
    /// Per template instance: on the `drop_shadow` bonetag's bone (FUN_0021F98C keeps its index at +0x360), the
    /// node FUN_0022AEC8's pass 0x10 lays on the ground (`CityTraffic::drop_shadows`).
    pub shadows: Vec<bool>,
    /// Per template instance: on the `trailer` bonetag's bone or one under it (model +0x364), which the draw poses
    /// at the trailer matrix (`instance_transforms`).
    trailer_nodes: Vec<bool>,
    /// The scripted cars drawn with this model (indices into `CityTraffic::scripted`), after the pool's slots.
    scripted: Vec<usize>,
    /// The packed pool's physics constants and the bound (`vehicle/<va>/bound/*.bnd`), for the physical car (V-07);
    /// None without a packed pool or a readable bound.
    pub physics: Option<(mc3_assets::traffic::PoolPhysics, mc3_assets::bnd::Bound)>,
    /// The pool's voices (traffic.md "Traffic sounds"): the packed pool's, or for a run-time pool its tune's.
    pub sounds: Option<mc3_assets::traffic::PoolSounds>,
    /// Its cars take the shared siren (FUN_00223810): `glow_coplight` tags counted at +0x680, which only a pool built at
    /// run time has set, and a name without `va_flat` / `va_life`.
    siren: bool,
}

/// A race's controlled ambient (race.md "Controlled ambients"): a car of the manager's second array (FUN_00219A38),
/// ticked by the same scheduler with its own cursors (FUN_0021C240's second call: manager +0x94 / +0x98), with its
/// 0x30-byte slot (state +0x08, the path cursor +0x0C, the done flag +0x24, the start value +0x28).
#[derive(Clone, Debug)]
struct Scripted {
    car: Car,
    /// The record (its node lists and flags; FUN_00226AA8 may rewrite +0x7E / +0x88).
    rec: mc3_assets::race::ControlledAmbient,
    /// `Wrecked`: the slot reset disabled the car (FUN_0022A838: speed 0, +0x157 = 127), so its stopped update
    /// FUN_00226EE0 runs the hazards (FUN_00226BD0) and it never drives.
    wrecked: bool,
    /// `Parked` (record +0x82): FUN_0022AEC8 skips its tail lights.
    parked: bool,
    /// The curve point +0xD4 (the car is drawn at point − heading · pool +0x298), +0x100 = 1 / |tangent|, the curve
    /// parameter +0xFC and the cubic +0x110.. (FUN_0022A590).
    point: Vec3,
    rate: f32,
    t: f32,
    curve: Option<LaneChange>,
    /// +0xB8: on its path (FUN_00226AA8 sets it; the path's end clears it). +0xBE: stopped (speed 0 in the drive).
    driving: bool,
    stopped: bool,
    /// +0xD0 = 1: a path car (the state 6 → 7 hand-over clears it).
    path_car: bool,
    /// The slot: state +0x08, the cursor +0x0C (+0x04 current, +0x08 next, +0x0C going back), +0x24, +0x28.
    state: u8,
    cur: i32,
    next: i32,
    back: bool,
    done: bool,
    value: f32,
    /// After the hand-over (FUN_002243A8): +0x108 set, the car drives the road graph as the pool cars do; `refused`
    /// is +0x15A (FUN_0022A828: no next edge, speed 0).
    road: bool,
    refused: bool,
}

impl Scripted {
    /// FUN_0022E770: a `StartToEndPath` cursor past the last node.
    fn path_done(&self) -> bool {
        self.rec.motion_path == mc3_assets::race::MotionPath::StartToEnd && self.cur >= self.rec.nodes.len() as i32
    }

    /// FUN_0022E7C0 → FUN_003D0FA8: the record's +0x88 when +0x7E is set, else node `cur`'s value.
    fn node_value(&self) -> f32 {
        if self.rec.flag_7e { self.rec.f88 } else { self.rec.nodes.get(self.cur.max(0) as usize).map_or(0.0, |n| n.value) }
    }

    fn node(&self) -> (Vec3, Vec3) {
        self.rec.nodes.get(self.cur.max(0) as usize).map_or((self.point, self.car.heading), |n| (n.position, n.direction))
    }

    /// FUN_0022E620: the cursor's step. `StartToEndPath` moves on one node; `LoopPath` takes the next and wraps it
    /// after the last; `ToAndFroPath` turns at either end.
    fn advance(&mut self) {
        let last = self.rec.nodes.len() as i32 - 1;
        match self.rec.motion_path {
            mc3_assets::race::MotionPath::StartToEnd => self.cur += 1,
            mc3_assets::race::MotionPath::Loop => {
                let n = self.next;
                self.cur = n;
                self.next = if last <= n { 0 } else { n + 1 };
            }
            mc3_assets::race::MotionPath::ToAndFro => {
                let n = self.next;
                self.cur = n;
                if n >= last {
                    (self.next, self.back, self.cur) = (last, true, last);
                } else if n == 0 {
                    (self.next, self.back) = (0, false);
                }
                self.next += if self.back { -1 } else { 1 };
            }
        }
    }

    /// FUN_00230330: the slot's state change.
    fn set_state(&mut self, state: u8) {
        self.state = state;
        match state {
            1 => {
                if self.rec.wait_for_start {
                    self.state = 2;
                } else {
                    self.set_state(3);
                }
            }
            3 => self.set_state(if self.rec.nodes.len() < 2 { 6 } else { 4 }),
            6 => {
                if self.rec.stays_still() {
                    self.set_state(9);
                } else {
                    self.path_car = false;
                    self.set_state(7);
                }
            }
            _ => {}
        }
    }

    /// FUN_00230440 → FUN_00223F08: the car at the record's point and direction (+0xD4, +0xE0), speed DAT_006B9EBC × 4,
    /// +0x100 = 1 / |heading|, then state 1; `Wrecked` disables it (FUN_0022A838: speed 0). Its last step
    /// (0x224170..0x2241BC) draws the body colour index +0x178 = rand % 8 from the traffic LCG DAT_006D5550.
    fn place(&mut self, axle: f32, rand: &mut Lcg) {
        let heading = self.rec.direction.try_normalize().unwrap_or(Vec3::Z);
        self.point = self.rec.position;
        self.car.heading = heading;
        self.car.position = self.point - heading * axle;
        // FUN_00224418's end: the trailer at the car's matrix.
        if let Some(t) = &mut self.car.trailer {
            *t = basis(heading, self.car.position);
        }
        self.car.speed = STOP_SPEED * 4.0;
        // 0x224050 / 0x224058: +0xBA and +0x15B.
        self.car.side = 0;
        self.car.roar = false;
        if !self.car.active {
            self.car.added = list_stamp();
        }
        self.car.active = true;
        self.rate = 1.0;
        self.stopped = false;
        self.set_state(1);
        if self.wrecked {
            self.car.speed = 0.0;
        }
        self.car.colour = (rand.next() % 8) as u8;
    }

    /// FUN_00226AA8(value): the cursor reset (current 0, next 1), +0xFC = 0, the cubic from the point along the
    /// heading to the point + heading with node 0's direction as its end tangent; +0xB8 = 1; a record with +0x8C ≠ 0
    /// gets +0x7E = 1 and +0x88 = value · +0x8C; speed = the node value; +0x100 × DAT_00618E28 / 30 (60 / 30).
    fn start(&mut self, value: f32) {
        (self.cur, self.next, self.back, self.t) = (0, 1, false, 0.0);
        let (_, d1) = self.node();
        self.curve = Some(LaneChange::hermite(self.point, self.car.heading, self.point + self.car.heading, d1));
        self.driving = true;
        if self.rec.f8c != 0.0 {
            self.rec.flag_7e = true;
            self.rec.f88 = value * self.rec.f8c;
        }
        self.car.speed = self.node_value();
        self.rate *= 60.0 / 30.0;
    }

    /// FUN_00230610 (slot vt+0x0C, every slot each manager update, FUN_0021C3B0): outside state 2, the path's end
    /// (first time) → state 6; state 7 → 8, returning true for the hand-over to a road within 10 m
    /// (`CityTraffic::hand_over`); state 4 → the path start with the slot's value and state 5.
    fn step(&mut self) -> bool {
        if self.state == 2 {
            return false;
        }
        let mut handover = false;
        if self.path_done() && !self.done {
            self.done = true;
            self.set_state(6);
            log::debug!("{}: path ended at {:.1?} (slot state {})", self.rec.vehicle, self.point, self.state);
        }
        if self.state == 7 {
            self.state = 8;
            handover = true;
        }
        if self.state == 4 {
            self.start(self.value);
            self.done = false;
            self.set_state(5);
            log::debug!("{}: path started at {:.1?}, {:.1} m/s", self.rec.vehicle, self.point, self.car.speed);
        }
        handover
    }

    /// FUN_002258F0: off its path the speed is 0; on it, unless braking (+0x159) or past the end, towards the node
    /// value × FUN_00223D40 (1 for a path car, +0xD0 = 1): +6 mph/s below target − 1 mph (≤ 100 mph), −4 mph/s above
    /// (≥ 0).
    fn cruise(&mut self, dt: f32, braking: bool) {
        if !self.driving {
            self.car.speed = 0.0;
        } else if !braking && !self.path_done() {
            let target = self.node_value();
            let c = &mut self.car;
            if c.speed < target - 0.44704 {
                c.speed = (c.speed + ACCEL * dt).min(MAX_SPEED);
            } else if c.speed > target {
                c.speed = (c.speed + BRAKE_THRESHOLD * dt).max(0.0);
            }
        }
    }

    /// FUN_002261F0: on its path, s = speed · dt and +0xFC += s · +0x100; at 1 the cursor steps (at the path's end
    /// +0xB8 = 0) and a new cubic runs from the point and heading to the node's point and direction. Below s = 1 the
    /// point moves along the cubic and the heading trails (as FUN_00225C98: k = min(s · old +0x100 · (unit tangent ·
    /// heading), 2 · pool +0x298 − 1) − 2 · +0x298, heading = normalise(point − (old point + heading · k))); from
    /// s = 1 the heading is the unit tangent. Speed 0 sets +0xBE.
    fn drive(&mut self, dt: f32, axle: f32) {
        if !self.driving {
            return;
        }
        if self.car.speed == 0.0 {
            self.stopped = true;
            return;
        }
        let s = self.car.speed * dt;
        self.t += s * self.rate;
        if 1.0 <= self.t {
            self.t = 0.0;
            self.advance();
            if self.path_done() {
                self.driving = false;
                return;
            }
            let (p1, d1) = self.node();
            self.curve = Some(LaneChange::hermite(self.point, self.car.heading, p1, d1));
        }
        let Some(curve) = self.curve else { return };
        let (old_point, old_heading, old_rate) = (self.point, self.car.heading, self.rate);
        self.point = curve.point(self.t);
        let tangent = curve.tangent(self.t);
        let len = tangent.length();
        self.rate = if 0.0 < len { 1.0 / len } else { 0.0 };
        let unit = tangent * self.rate;
        let heading = if s < 1.0 {
            let l = 2.0 * axle;
            let k = (s * old_rate * unit.dot(old_heading)).min(l - 1.0) - l;
            (self.point - (old_point + old_heading * k)).try_normalize()
        } else {
            unit.try_normalize()
        };
        self.car.heading = heading.unwrap_or(old_heading);
        self.car.steer = steer_index(self.car.heading, if s < 1.0 { unit } else { old_heading });
        self.car.position = self.point - self.car.heading * axle;
        self.stopped = false;
    }
}
/// The order cars join the traffic renderer's list (FUN_0024AFE0 adds at the head; only relative order matters).
fn list_stamp() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Debug, Default)]
struct Car {
    active: bool,
    /// When the car joined the traffic renderer's list (`list_stamp`): FUN_0024A1F8(car +0x10, 1) adds it at the head
    /// (FUN_0024AFE0) when it starts (FUN_00224748, the scripted cars at 0x231F38), unless it is already there.
    added: u64,
    pool: usize,
    edge: u16,
    next: Option<u16>,
    /// Curve parameter on the edge (+0xFC).
    t: f32,
    /// Speed, m/s (+0xEC).
    speed: f32,
    /// +0xC8: drawn once per slot (sim LCG / 32768).
    offset: f32,
    position: Vec3,
    heading: Vec3,
    /// +0xBD update level (FUN_0021B1E8) and +0xCC the clock of the last update.
    level: u8,
    last: f32,
    /// A lane change in progress (+0x158 = 2 / 3).
    lane: Option<LaneChange>,
    /// The lamps' state (traffic.md "Lamps", FUN_00226650): +0x154 frames braking in a row (≤ 8), +0x152 bits (0 the
    /// indicator blink, 1 / 2 left / right, 3 braking for 8 frames), +0x153 the blink counter, +0x17A the headlight tint.
    brake_frames: u8,
    signal: u8,
    blink: u8,
    tint: u8,
    /// +0xB4 set: a race's controlled ambient (its slot), which may take edges with flag 0x2 (FUN_00224D70).
    scripted: bool,
    /// +0x14C the wheel phase and +0x150 the wheel steer index (128 steps a turn, DAT_006B7790).
    phase: u16,
    steer: u16,
    /// Set at each start: a new car in the slot (the physics bodies key on it).
    stamp: u64,
    /// Physical (+0x148, a pooled vehicle: `traffic_body`), with the body's rotation; the position is its origin.
    body: Option<Quat>,
    /// While physical: its sleep object (vehicle +0x260) is awake (state 1), as the last physical tick reported.
    awake: bool,
    /// +0x15A (FUN_0022A828): no edge to go on; it stands, speed 0, until it is removed.
    stuck: bool,
    /// +0x157, the damage bits (FUN_00227FC8 / FUN_00229310): 1 a light touch, 4 / 2 / 8 / 0x10 / 0x20 / 0x40 / 0x7F
    /// by impulse band, 0x80 an Agro strike; 0x10 is added from 0x10 up (FUN_00228730). From 0x7F the car is
    /// wrecked: it no longer drives or rejoins the graph.
    damage: u8,
    /// +0x156, the window-glass level (0xFF when the damage first reaches 0x10, FUN_00228730; −25 a tick in FUN_00229018,
    /// whose emitter is DAT_00615834).
    glass: u8,
    /// +0x178: the body colour index (the start's random byte % 8; `BodyColorTune`).
    pub colour: u8,
    /// The object light rig +0x1A0: the body bits' colour scale and the loose parts' lighting. The draw FUN_0022AEC8
    /// refreshes it only for a car it draws, or one with a thrown part it draws (`set_rig`); a car start keeps the
    /// slot's last one, and until the first draw it is the reset rig (None: `Rig::RESET`, FUN_002A69E0).
    rig: Option<crate::lightrig::Rig>,
    /// The drop shadow's ground probe (FUN_0022AEC8 pass 0x10, car +0x17B..+0x19C).
    shadow: ShadowProbe,
    /// +0x155, the burst level (0xFF on an Agro strike, FUN_00229310 bits 0x80; −7 a tick in FUN_00228758). Like
    /// +0x156 it is cleared only by the constructor and the manager reset (FUN_002235C0), not by a car start.
    burst: u8,
    /// +0x168..+0x174: its loose parts' records (`traffic_parts`; −1 none), given by FUN_00228E00.
    parts: [Option<u8>; 4],
    /// +0xF8 → +0x160: an 18-wheeler's trailer matrix (FUN_00224230 gives a pool category 6 car its trailer). The
    /// placement FUN_00224418 sets it to the car's matrix, the driving step's FUN_00227938 drags it behind the car
    /// (`follow_trailer`), and while the trailer has its vehicle it is the trailer body's pose.
    trailer: Option<Mat4>,
    /// +0x15B: set by Roar's traffic push (0x21CBAC) on a car without a vehicle, read by the vehicle set-up's velocity
    /// FUN_00217A88 (`traffic_body::roar_velocity`); cleared by a car start / placement / the manager reset, by the
    /// impulse activation FUN_00229988, for the braking car of FUN_002297B8 and by FUN_00224D70 when a stuck car (+0x15A)
    /// finds an edge.
    roar: bool,
    /// +0xBA: Roar's side (FUN_0021C7A0: −1 or 1; 0 unset), cleared with +0x15B at a car start / placement / reset.
    side: i8,
}

/// A traffic car as the renderer's pass 4 sees it (`CityTraffic::reflection_cars`).
#[derive(Clone, Copy, Debug)]
pub struct ReflectionCar {
    pub pool: usize,
    pub matrix: Mat4,
    pub signal: u8,
    pub parked: bool,
    /// The tail lights' matrix: the car's, or a towing car's trailer matrix (+0xF8 → +0x160).
    pub tail: Mat4,
    pub position: Vec3,
    pub radius: f32,
    pub draw: f32,
    pub ground_y: f32,
}

/// A loose part to draw (`CityTraffic::part_draws`): the model (0..2, `agro_chunk<k>`), its world matrix, the
/// instance colour (PS2 units), and the gate's sphere and draw distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartDraw {
    pub model: usize,
    pub matrix: Mat4,
    pub colour: Vec4,
    /// The car's light rig +0x1A0 (uploaded through DAT_00615D08 before its first part).
    pub rig: crate::lightrig::Rig,
    pub centre: Vec3,
    pub radius: f32,
    pub distance: f32,
    /// The car's place in the traffic renderer's list (`list_stamp`, latest started first; GU-125).
    pub added: u64,
}

/// GU-125: the car whose pre-body materials see the traffic begin's basecolor 0x00FFFFFF, mem 42 alpha 0
/// (`Material::pre_body`): the first car in the renderer's list (FUN_0024A668, latest started first) whose view byte
/// is clear, i.e. that FUN_0022AEC8 draws. `drawn`: (list stamp, model, car in `instance_cars` order) of the cars
/// drawn; `parts`: the list stamps of the cars a loose part is drawn for. A loose part's draw writes basecolor
/// 0x80FFFFFF (0x22C568), even for a culled car's thrown part, so a part of a car before that one in the list leaves
/// no window; the car's own parts draw after its body. The window also ends at the car's first `ambient_body` or
/// `emissive_headlight`, which the exporter's `preBody` marking accounts for (models.md "Material render states").
pub fn pre_body_car(drawn: &[(u64, usize, usize)], parts: &[u64]) -> Option<(usize, usize)> {
    let &(stamp, model, car) = drawn.iter().max_by_key(|d| d.0)?;
    (!parts.iter().any(|&p| p > stamp)).then_some((model, car))
}

/// A chunk burst a struck car throws in its physical tick (FUN_00228758 → FUN_001BF9F8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub position: Vec3,
    pub velocity: Vec3,
    pub count: usize,
}

/// One window's glass spray (FUN_00229018 → FUN_001F49A8): the window's world rotation rows and centre, its width /
/// height (the rotated PositionVar), the world velocity and the particle count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassBurst {
    pub rows: [Vec3; 3],
    pub position: Vec3,
    pub size: Vec2,
    pub velocity: Vec3,
    pub count: usize,
}

/// FUN_0022A590's transition: a cubic from the car's point to the new edge's point at `target_t`
/// (p(s) = ((a s + b) s + c) s + p0), its chord length L (+0x140) and the landing parameter (+0x104).
#[derive(Clone, Copy, Debug)]
struct LaneChange {
    p0: Vec3,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    len: f32,
    target_t: f32,
    /// Progress along the transition (+0xFC while changing).
    s: f32,
    /// +0x158 = 2 / 3: a lane change (its indicator lit; the landing ends it), rather than an attach transition
    /// (FUN_0022A338, +0x158 left as it was); `left` for 2 (left) rather than 3 (right).
    changing: bool,
    left: bool,
    /// +0x100 = 0 (FUN_0022A338's attach): the next step moves 0 m and keeps the heading, then takes the tangent's rate.
    hold: bool,
}

impl LaneChange {
    /// FUN_0022A590: start tangent = heading × 0.5 L, or (when heading · new tangent < −0.7071) the new tangent rotated
    /// by 2.356 rad about y × 0.707 L; end tangent = the new tangent × L.
    fn new(p0: Vec3, heading: Vec3, p1: Vec3, tangent1: Vec3) -> LaneChange {
        LaneChange::hermite(p0, heading, p1, tangent1.try_normalize().unwrap_or(heading))
    }

    /// FUN_0022A590 as written: the end direction `t1` is used as given (a race path node's direction).
    fn hermite(p0: Vec3, heading: Vec3, p1: Vec3, t1: Vec3) -> LaneChange {
        let len = p0.distance(p1);
        let t0 = if heading.dot(t1) < -0.7071 {
            let (sn, cs) = 2.356_194_5_f32.sin_cos();
            Vec3::new(t1.x * cs + t1.z * sn, t1.y, -t1.x * sn + t1.z * cs) * (0.707 * len)
        } else {
            heading * (0.5 * len)
        };
        let t1 = t1 * len;
        let a = (p0 + p0 - (p1 + p1)) + t0 + t1;
        let b = (p0 * -3.0 + p1 * 3.0 - (t0 + t0)) - t1;
        LaneChange { p0, a, b, c: t0, len, target_t: 0.0, s: 0.0, changing: false, left: false, hold: false }
    }

    fn point(&self, s: f32) -> Vec3 {
        ((self.a * s + self.b) * s + self.c) * s + self.p0
    }

    fn tangent(&self, s: f32) -> Vec3 {
        (self.a * (3.0 * s) + self.b * 2.0) * s + self.c
    }
}

/// A signal controller's run-time state (0x38 in memory; FUN_005071B0 reset, FUN_005073F8 update).
#[derive(Clone, Debug)]
struct Controller {
    timer: f32,
    /// +0x10: true when the stage that ends next is green.
    green_ends: bool,
    /// +0x08: the current approach (single mode).
    current: usize,
    /// +0x26: below 1 one approach at a time (−1 unless 2..4 signals, FUN_00507000 / FUN_00507A18; 0 after a race's
    /// forced approach, FUN_00506FE8), else 1 / 2 (which group is green).
    mode: i8,
    /// +0x14 / +0x18: the run-time green and amber times (the reset copies +0x1C / +0x20); green −1 holds the
    /// controller (FUN_005073F8 returns).
    green: f32,
    amber: f32,
}

impl Controller {
    /// FUN_005071B0 without the signal writes: +0x10 = 1, timer −1000, the times copied, current 0, mode 1 for
    /// 2..4 signals else −1.
    fn reset(ctl: &mc3_assets::roadgraph::SignalController) -> Controller {
        Controller { timer: -1000.0, green_ends: true, current: 0, mode: if (2..=4).contains(&ctl.signals.len()) { 1 } else { -1 }, green: ctl.green, amber: ctl.amber }
    }
}

pub struct CityTraffic {
    /// The loose parts' records (0x6B9EE0, `traffic_parts`).
    pub parts: crate::traffic_parts::PartRing,
    /// The chunk bursts of this tick (`take_bursts`).
    bursts: Vec<Burst>,
    glass: Vec<GlassBurst>,
    /// Each road's +0x20 (cars per metre; FUN_005041F0 → FUN_00504288 recomputes its capacity +0x28): 0.08 at load,
    /// set by a race's density apply (`set_road_density`), then its road lists (`apply_race_roads`).
    road_density: Vec<f32>,
    /// The views' radii (FUN_00500E88): near (circle 0), spawn (1) and despawn (2).
    pub radii: [f32; 3],
    pub graph: RoadGraph,
    pub models: Vec<TrafficModel>,
    density: Density,
    /// Each road's area index (road byte +0x00: the name's first two `_` parts in the city's area list, else 0).
    road_area: Vec<usize>,
    cars: Vec<Car>,
    /// Edge +0x06 at run time: the cars on each edge.
    /// Edge +0x06 at run time: the length of the cars on each edge in decimetres (FUN_00223A90 adds 2 · pool +0x268
    /// × 10, FUN_002239F0 subtracts it, not below 0), and road +0x24: the length of the cars on each road in metres.
    edge_occupied: Vec<i16>,
    road_occupied: Vec<f32>,
    signal_state: Vec<u8>,
    /// Every FUN_00507EC0 call since the last `take_signal_sets`, in order: (signal, light bits), for its props.
    signal_sets: Vec<(usize, u8)>,
    /// The signals of every controller reset by a signal event since the last `take_signal_resets` (FUN_00507D58:
    /// each one's props' vt+0x50).
    signal_resets: Vec<usize>,
    /// Per controller, the drawbridges FUN_00507A48 keeps at +0x30 / +0x34 (their spheres, set each frame by the
    /// caller from the props, `PropGlows::bridges`) for the hold FUN_00507AF8.
    pub bridges: Vec<Vec<(Vec3, f32)>>,
    controllers: Vec<Controller>,
    held: Vec<bool>,
    rand: Lcg,
    accumulator: f32,
    clock: f32,
    /// The round-robin cursors of FUN_0022EBA0 for level 2 and levels 3–4 (manager +0x8C / +0x90).
    cursors: [usize; 2],
    /// Manager +100: spawn attempts for the next pass (25 for the first, then +0x9C).
    attempts: usize,
    /// The player car this frame (an obstacle and a spawn blocker), and the other non-traffic grid objects (train
    /// carriages, type 5).
    player: Option<PlayerObstacle>,
    others: Vec<PlayerObstacle>,
    /// The graph's +0x5C road list (+0x18, list 0), the incremental scan's road cursor (+0x28), the graph update's
    /// frame counter (graph +0x60), the views (`regions`, each with its flag +0x04 + i: its player is on a road of kind 4 / 5) and FUN_00504150's
    /// accumulator DAT_0061B190.
    spawn_list: Vec<u16>,
    scan_cursor: usize,
    graph_frame: u32,
    regions: Vec<Region>,
    list_accum: f32,
    /// The spawner's walk over the list (manager +0xAC cursor, +0xB4 pass count).
    walk_cursor: usize,
    walk_pass: u32,
    /// FUN_0021D268's cursor (manager +0xAC) and the lane-change count (+0x110).
    lane_cursor: usize,
    /// The scripted list's FUN_0021D268 cursor.
    scripted_lane_cursor: usize,
    lane_changes: usize,
    city: String,
    /// The race's controlled ambients and the scheduler's cursors for them.
    scripted: Vec<Scripted>,
    /// This tick's touched obstacle cars to make physical (`take_touched`).
    touched: Vec<usize>,
    scripted_cursors: [usize; 2],
    /// Each race record's scripted car (None when its model did not load).
    ambient_slots: Vec<Option<usize>>,
}

impl TrafficModel {
    /// `<data>/<va>.glb` with its bound (`vehicle/<va>/bound/*.bnd`), skeleton and `.vehicle` tune, sized as the pool
    /// set-up FUN_0021F988 does; no instances yet. None when the model was not exported.
    /// `runtime`: a race's controlled ambients build a pool for a model without a packed one (FUN_0021A510 →
    /// FUN_0021E7D0 / FUN_0021F810 / FUN_0021F988 / FUN_00222498), with its physics; the density's own rows only ever
    /// have the packed pools (the manager's set-up vt+0x10 never runs).
    fn load(assets: &Path, data: &Path, name: &str, packed: &[mc3_assets::traffic::PackedPool], runtime: bool) -> anyhow::Result<Option<TrafficModel>> {
        use anyhow::Context;
        let glb = data.join(format!("{name}.glb"));
        let Ok(mut scene) = mc3_assets::Scene::load(&glb) else {
            log::warn!("traffic: no model {}", glb.display());
            return Ok(None);
        };
        // The cars draw in the traffic renderer's pass 0x20: each material's states over the begin's (R-08).
        for i in &mut scene.instances {
            if i.pass == mc3_assets::Pass::Default {
                if let Some(p) = mc3_assets::gs::RenderState::TRAFFIC.with(&i.states).pass() {
                    i.pass = p;
                }
            }
        }
        // The bound file is named by the model's `.type` (`bound.bnd`, `root_bound_bound.bnd`, …): the folder's
        // first `.bnd`.
        let dir = assets.join("vehicle").join(name).join("bound");
        let bnd = mc3_assets::fs::read_dir(&dir)
            .with_context(|| format!("reading {}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "bnd"))
            .with_context(|| format!("no .bnd in {}", dir.display()))?;
        let text = mc3_assets::overlay::read_to_string(&bnd).with_context(|| format!("reading {}", bnd.display()))?;
        let (lo, hi) = mc3_assets::train::bound_box(&text).context("bound without vertices")?;
        // The wheels of a pool built at run time (FUN_0021F988): the `whl_l%d` / `whl_r%d` bone tags.
        let packed_pool = packed.iter().find(|p| p.name.eq_ignore_ascii_case(name));
        let skel = assets.join("vehicle").join(name).join(format!("{name}.skel"));
        let type_text = mc3_assets::overlay::read_to_string(assets.join("vehicle").join(name).join(format!("{name}.type"))).unwrap_or_default();
        let skel_text = mc3_assets::overlay::read_to_string(&skel).unwrap_or_default();
        let tag_wheels = tag_wheels(&type_text, &skel_text);
        // +0x298: the packed pool's (the run-time value, every pool has one); without the pack, −z of the first wheel
        // (+0x374) as FUN_0021F988 sets it (0 when the model has no wheel tags).
        let axle = match packed_pool {
            Some(p) => p.axle,
            None => tag_wheels.first().map_or(0.0, |w| -w[2]),
        };
        // The packed pool's SpeedCoeff (+0x8C, the value the game runs with; Tokyo's va_bus_t has no .vehicle file
        // but its pool holds 1.0), else the tune file's.
        let tune_path = assets.join("tune").join("traffic").join(format!("{name}.vehicle"));
        let tune = mc3_assets::overlay::read(&tune_path).ok().and_then(|t| VehicleTune::parse(&String::from_utf8_lossy(&t)).ok());
        let speed_coeff = packed_pool.map(|p| p.speed_coeff).or_else(|| tune.as_ref().map(|t| t.speed_coeff));
        let Some(speed_coeff) = speed_coeff else { anyhow::bail!("{name}: no packed pool and no tune") };
        let base: Vec<Mat4> = scene.instances.iter().map(|i| i.transform).collect();
        let template = std::mem::take(&mut scene.instances);
        let wheels = wheel_roles(&type_text, template.iter().map(|i| i.name.as_str()));
        let far_hidden = far_hidden_nodes(&type_text, template.iter().map(|i| i.name.as_str()));
        let shadows = drop_shadow_nodes(&type_text, template.iter().map(|i| i.name.as_str()));
        let trailer_nodes = trailer_nodes(&type_text, &skel_text, template.iter().map(|i| i.name.as_str()));
        // +0x278 from the pack, else as FUN_0021F988 computes it: 128 / (2π · the first wheel's height) when non-zero.
        let wheel_phase = packed_pool.map(|p| p.wheel_phase).unwrap_or_else(|| tag_wheels.first().filter(|w| w[1] != 0.0).map_or(0.0, |w| 128.0 / (w[1] * std::f32::consts::TAU)));
        // +0x294: the packed pool's, else FUN_0021F728 from the name.
        let category = packed_pool.map_or_else(|| mc3_assets::traffic::pool_category(name), |p| p.category);
        let (half_length, half_width) = ((hi.z - lo.z) * 0.5, (hi.x - lo.x) * 0.5);
        let mut radius = (half_length * half_length + half_width * half_width).sqrt();
        // FUN_0021F988 for an 18-wheeler pool built with cars (category 6, count > 0): +0x270 × 1.5 (and +0x25C × 2.5).
        if runtime && packed_pool.is_none() && category == 6 {
            radius *= 1.5;
        }
        let physics = match (packed_pool, mc3_assets::bnd::parse(&text)) {
            (Some(p), Ok(b)) => Some((p.physics.clone(), b)),
            (_, Err(e)) => {
                log::warn!("traffic: {name}'s bound: {e:#}");
                None
            }
            (None, Ok(b)) if runtime => match (&tune, pool_archetype(assets, name, &b)) {
                (Some(t), Some((mass, inertia, gravity, flags))) => Some((mc3_assets::traffic::pool_physics(t, tag_wheels.clone(), mass, inertia, gravity, b.centroid.y, flags), b)),
                _ => {
                    log::warn!("traffic: {name}: no tune or archetype for a run-time pool");
                    None
                }
            },
            _ => None,
        };
        let window_set = mc3_assets::overlay::read(assets.join("tune").join("traffic").join(format!("{name}.mcambientwindow")))
            .ok()
            .and_then(|t| mc3_assets::traffic::AmbientWindows::parse(&String::from_utf8_lossy(&t)).ok());
        let chunks = window_set
            .as_ref()
            .map(|w| w.chunks.iter().map(|c| (crate::traffic_parts::chunk_matrix(c.pos, c.rot), c.model_index.clamp(0, 3) as usize)).collect())
            .unwrap_or_default();
        let windows = window_set.map(|w| w.windows).unwrap_or_default();
        let bit_colours = packed_pool.map(|p| {
            std::array::from_fn(|i| if p.force_chunk_colour { Vec4::from_array(p.chunk_colour) } else { p.body_colours[i].extend(1.0) })
        });
        let run_time = runtime && packed_pool.is_none();
        let sounds = packed_pool.map(|p| p.sounds.clone()).or_else(|| tune.as_ref().filter(|_| run_time).map(|t| t.pool_sounds()));
        let siren = run_time && takes_siren(name, &type_text);
        let (paint, draw_distance) = packed_pool.map_or((None, 0.0), |p| (Some(p.body_colours), p.draw_distance));
        Ok(Some(TrafficModel { category, windows, chunks, chunk_forced: packed_pool.is_some_and(|p| p.force_chunk_colour), bit_colours, paint, draw_distance, name: name.to_owned(), scene, base, template, wheels, far_hidden, wheel_phase, shadows, trailer_nodes, id: None, front: -lo.z, radius, axle, half_width, half_length, speed_coeff, size: 0, first_slot: 0, scripted: Vec::new(), physics, sounds, siren }))
    }
}

impl CityTraffic {
    /// Loads `<assets>/city/<city>/<city>_city.aib`, `<assets>/tune/traffic/<city>/<city>_<time>.density`, each
    /// pooled vehicle's `<data>/<va>.glb`, bound and `.vehicle` tune. None when the city has no density file.
    pub fn load(assets: &Path, data: &Path, city: &str, time: &str) -> anyhow::Result<Option<CityTraffic>> {
        Self::load_with(assets, data, city, time, Lcg::default())
    }

    /// [`CityTraffic::load`] with the stream every traffic draw takes: the game's is the shared seed DAT_006D5550
    /// (`Lcg::default()`), whose first draws here are the slots' +0xC8 (FUN_002234A8). Tests pass a private seed, as
    /// the shared one is stepped by the tests running on other threads.
    pub fn load_with(assets: &Path, data: &Path, city: &str, time: &str, mut rand: Lcg) -> anyhow::Result<Option<CityTraffic>> {
        let density_path = assets.join("tune").join("traffic").join(city).join(format!("{city}_{time}.density"));
        if !density_path.on_disk() {
            return Ok(None);
        }
        let density = Density::parse(&String::from_utf8_lossy(&mc3_assets::overlay::read(&density_path)?))?;
        let graph = RoadGraph::load(assets.join("city").join(city).join(format!("{city}_city.aib")))?;
        let road_area = graph
            .roads
            .iter()
            .map(|r| {
                let prefix: String = r.name.splitn(3, '_').take(2).collect::<Vec<_>>().join("_");
                density.areas.iter().position(|a| a.eq_ignore_ascii_case(&prefix)).unwrap_or(0)
            })
            .collect();
        let packed = mc3_assets::overlay::read(assets.join("resources").join("city").join(format!("{city}_traffic.pck")))
            .ok()
            .and_then(|b| mc3_assets::traffic::packed_pools(&b).ok())
            .unwrap_or_default();
        let mut models = Vec::new();
        let mut cars = Vec::new();
        for row in density.vehicles.iter().filter(|v| v.pool_size > 0) {
            let Some(mut m) = TrafficModel::load(assets, data, &row.name, &packed, false)? else { continue };
            let size = row.pool_size as usize;
            m.scene.instances = (0..size).flat_map(|_| m.template.iter().cloned()).collect();
            m.size = size;
            m.first_slot = cars.len();
            let pool = models.len();
            // The slot constructor (FUN_002234A8) draws +0xC8 once per slot.
            let trailer = (m.category == 6).then_some(Mat4::IDENTITY);
            cars.extend((0..size).map(|_| Car { pool, offset: rand.next01(), trailer, ..Default::default() }));
            models.push(m);
        }
        let edge_occupied = vec![0; graph.edges.len()];
        let road_occupied = vec![0.0; graph.roads.len()];
        let signal_state = graph.signals.iter().map(|s| s.state).collect();
        // FUN_005071B0's FUN_00507D58 → FUN_00507EC0(signal, 4) for every controller's signals at the reset.
        let signal_sets = graph.controllers.iter().flat_map(|c| c.signals.iter().map(|&s| (s as usize, mc3_assets::roadgraph::signal_state::GREEN))).collect();
        let controllers = graph
            .controllers
            .iter()
            .map(Controller::reset)
            .collect();
        let held = vec![false; graph.vertices.len()];
        log::info!("{city}: traffic {} pools, {} cars", models.len(), cars.len());
        Ok(Some(CityTraffic { parts: Default::default(), bursts: Vec::new(), glass: Vec::new(), road_density: vec![ROAD_DENSITY; graph.roads.len()], radii: [VIEW_NEAR, SPAWN_RADIUS, DESPAWN_RADIUS], graph, models, density, road_area, cars, edge_occupied, road_occupied, signal_state, signal_sets, signal_resets: Vec::new(), bridges: Vec::new(), controllers, held, rand, accumulator: 0.0, clock: 0.0, cursors: [0, 0], lane_cursor: 0, scripted_lane_cursor: 0, lane_changes: 0, attempts: INITIAL_ATTEMPTS, player: None, others: Vec::new(), spawn_list: Vec::new(), scan_cursor: 0, graph_frame: 0, regions: Vec::new(), list_accum: 0.0, walk_cursor: 0, walk_pass: 0, scripted: Vec::new(), scripted_cursors: [0, 0], ambient_slots: Vec::new(), touched: Vec::new(), city: city.to_owned() }))
    }

    /// Runs the traffic at the game's frame rate around `focus` (the player car or camera); `player` is the player
    /// car's position, an obstacle for spawning.
    /// `speed` is the player car's speed (m/s), None without a car.
    /// `others` are the non-traffic grid objects besides the player car (train carriages, opponent racers).
    pub fn tick(&mut self, dt: f32, views: &[TrafficView], player: Option<PlayerObstacle>, others: Vec<PlayerObstacle>) {
        self.others = others;
        // Each view's own position (circle 0, FUN_0021B1E8's distances) and its circles 1 / 2's centre ahead.
        self.regions = views.iter().map(|v| Region { position: v.position, centre: view_centre(v.position, v.forward, v.speed), car: v.speed.is_some(), highway: false }).collect();
        self.accumulator = (self.accumulator + dt).min(0.25);
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            self.clock += STEP;
            self.player = player;
            self.update_signals(STEP);
            // FUN_00502CD0 (the graph update, after the signals): the counter +0x60 counts up and on even counts the
            // +0x5C object's vt+0x10 (FUN_005000B0 → vt+0x18) scans more roads.
            self.graph_frame = self.graph_frame.wrapping_add(1);
            if self.graph_frame & 1 == 0 {
                self.scan_roads();
            }
            self.spawn(player);
            self.lane_decisions();
            self.update_cars();
            self.update_scripted();
        }
    }

    /// Adds a race's controlled ambients (FUN_0021A678 at the race start): every record's car is placed by its slot
    /// reset (FUN_00230440 → FUN_00223F08: the record's point and direction, the car at point − direction · pool
    /// +0x298, FUN_00224418). A car stands there until its slot starts it on its path (+0xB8 = 0: its first tick,
    /// FUN_00226C80 → FUN_002258F0, zeroes its speed and FUN_002261F0 does not move it); the start (slot states
    /// 2 → 3 → 4 → 5 on a race trigger or at once) drives it along its path, then onto the road graph
    /// (`hand_over`). Call before the models are uploaded: each car adds one copy of its model's instances.
    pub fn add_scripted(&mut self, assets: &Path, data: &Path, ambients: &[mc3_assets::race::ControlledAmbient]) -> anyhow::Result<()> {
        let packed = mc3_assets::overlay::read(assets.join("resources").join("city").join(format!("{}_traffic.pck", self.city)))
            .ok()
            .and_then(|b| mc3_assets::traffic::packed_pools(&b).ok())
            .unwrap_or_default();
        // The registration draws come first (the game takes them at the race parse, FUN_0021B1C8), then the car
        // array's growth draws at the race start (FUN_0021A678 → FUN_00219A38).
        let registered: Vec<_> = ambients
            .iter()
            .map(|a| {
                let mut a = a.clone();
                a.vehicle = registered_vehicle(&self.density, &a.vehicle, a.register, &mut self.rand);
                a
            })
            .collect();
        // FUN_00219A38: when the array is full it is rebuilt 8 larger, every new slot from FUN_002234A8 (one draw each
        // for +0xC8) and the old slots copied over theirs (FUN_005BA658 copies +0xC8).
        let mut offsets: Vec<f32> = Vec::new();
        for (added, a) in registered.iter().enumerate() {
            if added == offsets.len() {
                let mut grown: Vec<f32> = (0..offsets.len() + 8).map(|_| self.rand.next01()).collect();
                grown[..added].copy_from_slice(&offsets);
                offsets = grown;
            }
            let offset = offsets[added];
            self.ambient_slots.push(None);
            let pool = match self.models.iter().position(|m| m.name.eq_ignore_ascii_case(&a.vehicle)) {
                Some(p) => p,
                None => {
                    let Some(mut m) = TrafficModel::load(assets, data, &a.vehicle, &packed, true)? else { continue };
                    m.first_slot = self.cars.len();
                    self.models.push(m);
                    self.models.len() - 1
                }
            };
            let m = &mut self.models[pool];
            let stamp = list_stamp();
            let trailer = (m.category == 6).then_some(Mat4::IDENTITY);
            let car = Car { active: true, added: stamp, stamp, pool, offset, scripted: true, trailer, ..Default::default() };
            m.scripted.push(self.scripted.len());
            let copy = m.template.clone();
            m.scene.instances.extend(copy);
            let axle = m.axle;
            *self.ambient_slots.last_mut().unwrap() = Some(self.scripted.len());
            // FUN_002306D8: slot state 0, +0xD0 = 1, +0xB8 = 0, then the reset FUN_00230440.
            let mut sc = Scripted {
                car,
                rec: a.clone(),
                wrecked: a.wrecked,
                parked: a.parked,
                point: a.position,
                rate: 1.0,
                t: 0.0,
                curve: None,
                driving: false,
                stopped: false,
                path_car: true,
                state: 0,
                cur: 0,
                next: 1,
                back: false,
                done: false,
                value: 0.0,
                road: false,
                refused: false,
            };
            sc.place(axle, &mut self.rand);
            self.scripted.push(sc);
        }
        if !ambients.is_empty() {
            log::info!("race: {} controlled ambients placed", self.scripted.len());
        }
        Ok(())
    }

    /// A trigger event's action on record `index` (kind 10, race.md "Triggers"): `Remove` takes a car in the world
    /// out (FUN_00223DA0: +0xB9 = 0), `Place` is the slot reset (FUN_00230440: placed again, state 1), `Start` is
    /// FUN_002304C8: the value goes to the slot's +0x28 and a slot in state 2 goes to 3; reaching 4 it starts the path
    /// (FUN_00226AA8) and state 5.
    pub fn ambient_action(&mut self, action: crate::triggers::Action) {
        use crate::triggers::Action;
        let slot = |i: usize| self.ambient_slots.get(i).copied().flatten();
        match action {
            Action::Remove(i) => {
                if let Some(k) = slot(i) {
                    self.scripted[k].car.active = false;
                    {
                    let slot = self.pool_slots() + k;
                    self.parts.release(slot, &mut self.scripted[k].car.parts);
                }
                }
            }
            Action::Place(i) => {
                if let Some(k) = slot(i) {
                    // FUN_00223F08 starts with FUN_00223DA0 (the car out of the world, its parts released).
                    {
                    let slot = self.pool_slots() + k;
                    self.parts.release(slot, &mut self.scripted[k].car.parts);
                }
                    let axle = self.models[self.scripted[k].car.pool].axle;
                    self.scripted[k].place(axle, &mut self.rand);
                }
            }
            Action::Start(i, by, value) => {
                if let Some(k) = slot(i) {
                    let s = &mut self.scripted[k];
                    s.value = value;
                    if s.state == 2 {
                        s.set_state(3);
                        if s.state == 4 {
                            s.start(value);
                            s.done = false;
                            s.set_state(5);
                        }
                        log::info!("race: controlled ambient {i} started by {by:?} at {value:.1} m/s (slot state {})", s.state);
                    }
                }
            }
            Action::Signal { controller, approach, time, mode } => self.force_signal(controller, approach, time, mode),
            Action::Other { .. } | Action::Racer { .. } | Action::RacerPrepare(_) | Action::Train { .. } | Action::PropState { .. } | Action::Garage { .. } => {}
        }
    }

    /// Kind 22's fire FUN_005A6FE8 on controller `k`: with event mode 0 and a group controller (+0x26 ≠ −1)
    /// FUN_00507328, else (mode 0 single, or mode 1) FUN_005072A0; other modes do nothing. Both reset the controller
    /// (FUN_005071B0: every signal green, FUN_00507D58) and set the timer to `time`, a negative time also setting the
    /// green time to −1 (held). FUN_005072A0: current = `approach` (an index), mode 0 when not −1 (FUN_00506FE8),
    /// the signal at that index green and the others red (FUN_00507950, comparing signal numbers). FUN_00507328: the
    /// position of signal number `approach` in the list (the count when absent) picks the group, mode 1 for
    /// positions 0..1 else 2, set as FUN_00507790 (the group update's green / red).
    pub fn force_signal(&mut self, k: usize, approach: i32, time: f32, mode: i32) {
        use mc3_assets::roadgraph::signal_state::{GREEN, RED};
        let Some(ctl) = self.graph.controllers.get(k) else { return };
        let group = self.controllers[k].mode != -1;
        if mode != 0 && mode != 1 {
            return;
        }
        let mut c = Controller::reset(ctl);
        let n = ctl.signals.len();
        let sig: Vec<usize> = ctl.signals.iter().map(|&s| s as usize).collect();
        for &s in &sig {
            self.signal_state[s] = GREEN;
            self.signal_sets.push((s, GREEN));
            self.signal_resets.push(s);
        }
        if mode == 0 && group {
            let pos = sig.iter().position(|&s| s as i32 == approach).unwrap_or(n);
            c.mode = if 1 < pos { 2 } else { 1 };
            let in_first = |i: usize| if n == 2 { i == 0 } else { i < 2 };
            for (i, &s) in sig.iter().enumerate() {
                self.signal_state[s] = if in_first(i) == (c.mode == 1) { GREEN } else { RED };
                self.signal_sets.push((s, self.signal_state[s]));
            }
        } else {
            c.current = approach.max(0) as usize;
            if c.mode != -1 {
                c.mode = 0;
            }
            let chosen = sig.get(c.current).copied();
            for &s in &sig {
                self.signal_state[s] = if Some(s) == chosen { GREEN } else { RED };
                self.signal_sets.push((s, self.signal_state[s]));
            }
        }
        if time < 0.0 {
            c.green = -1.0;
        }
        c.timer = time;
        log::debug!("race: signal controller {k} forced to {approach} for {time:.1} s (mode {mode}, controller mode {})", c.mode);
        self.controllers[k] = c;
    }

    /// The race records' cars in the world (for the logs and tests).
    pub fn ambients_present(&self) -> usize {
        self.scripted.iter().filter(|s| s.car.active).count()
    }

    /// Each manager update: every slot's step (FUN_0021C3B0 → slot vt+0x0C FUN_00230610), then FUN_0022EBA0 over the
    /// scripted array: level 0–1 cars every frame, level 2 and levels 3–4 in round-robin groups of at most n and n / 2
    /// cars.
    fn update_scripted(&mut self) {
        let n = self.scripted.len();
        if n == 0 {
            return;
        }
        for k in 0..n {
            if self.scripted[k].step() {
                self.hand_over(k);
            }
        }
        self.scripted_lane_decisions();
        let mut order: Vec<usize> = (0..n).filter(|&k| self.scripted[k].car.active && self.scripted[k].car.level < 2).collect();
        for (g, wanted, limit) in [(0usize, 2u8..=2u8, n), (1usize, 3u8..=4u8, n / 2)] {
            let (mut done, mut visited) = (0, 0);
            let mut k = self.scripted_cursors[g] % n;
            let mut last = k;
            while visited < n && done < limit {
                if self.scripted[k].car.active && wanted.contains(&self.scripted[k].car.level) {
                    order.push(k);
                    done += 1;
                    last = k;
                }
                k = (k + 1) % n;
                visited += 1;
            }
            self.scripted_cursors[g] = (last + 1) % n;
        }
        for k in order {
            self.tick_scripted(k);
        }
    }

    /// FUN_00230610's state 7 → 8: FUN_002305A0 looks for the edge nearest the car within 10 m in its routing cell
    /// (FUN_005053A0, the same search as FUN_005051A0) and FUN_002243A8 puts the car on it: +0x108 = the edge,
    /// +0xF0 / +0xF4 = 0, then FUN_0022A338: the car's length off the edge (FUN_002239F0, on the new edge already,
    /// clamped at 0) and, unless disabled, the next edge (FUN_00224D70 with +0xB4 set; none → FUN_0022A828: speed 0,
    /// +0x15A = 1), else its length onto the edge (FUN_00223A90), the cubic FUN_0022A590 from the point / heading to
    /// the edge's end vertex and its tangent (vertex +0x0C), speed = edge +0x04 × 0.1, +0x100 = 0, +0xFC = 0. The
    /// cubic runs as the pool cars' lane transition landing at t = 1 of the edge; +0x100 = 0 holds the car for its
    /// first update (FUN_00225C98 moves it 0 m, keeps the heading and stores the tangent's rate; `LaneChange::hold`).
    fn hand_over(&mut self, k: usize) {
        if !self.scripted[k].car.active {
            return;
        }
        let pos = self.scripted[k].car.position;
        let Some(edge) = self.graph.nearest_edge_in_cell(pos, 10.0, ROAD_TOLERANCE) else {
            log::debug!("{}: no road within 10 m of {:.1?}", self.scripted[k].rec.vehicle, pos);
            return;
        };
        let len = 2.0 * self.models[self.scripted[k].car.pool].half_length;
        let e = edge as usize;
        let off = self.edge_occupied[e].wrapping_add((-len * 10.0) as i16);
        self.edge_occupied[e] = off.max(0);
        let road = self.graph.edges[e].road as usize;
        self.road_occupied[road] -= len;
        self.scripted[k].road = true;
        self.scripted[k].car.edge = edge;
        if self.scripted[k].wrecked {
            return;
        }
        let Some(next) = self.next_edge(edge, true) else {
            let s = &mut self.scripted[k];
            s.car.speed = 0.0;
            s.refused = true;
            log::debug!("{}: road edge {edge} has no next edge", s.rec.vehicle);
            return;
        };
        self.edge_occupied[e] = self.edge_occupied[e].wrapping_add((len * 10.0) as i16);
        self.road_occupied[road] += len;
        let v = &self.graph.vertices[self.graph.edges[e].to as usize];
        let speed = self.graph.edges[e].unknown_04[0] as i16 as f32 * 0.1;
        let s = &mut self.scripted[k];
        let mut lc = LaneChange::hermite(s.point, s.car.heading, v.position, v.tangent);
        lc.target_t = 1.0;
        lc.hold = true;
        s.car.lane = Some(lc);
        s.car.next = Some(next);
        s.car.t = 1.0;
        s.car.speed = speed;
        if s.refused {
            s.car.roar = false;
        }
        s.refused = false;
        log::debug!("{}: handed over to edge {edge} at {:.1?}, {:.1} m/s", s.rec.vehicle, pos, speed);
    }

    /// A scripted car's tick (FUN_0022E8F0) for a path car (+0xD0 = 1). Below 0.1 m/s FUN_00226EE0 marks it stopped
    /// (+0xBE = 1, cleared again while it is on its path, +0xB8) and, below level 4, keeps +0x152 bit 0 (FUN_00227E70
    /// is empty, so no brake lights) and runs a wrecked car's hazards (FUN_00226BD0: bits 1 and 2 set, bit 0 toggling
    /// each time the blink counter +0x153, advanced by (int)(dt · 750), wraps). From 0.1 m/s, or when not stopped,
    /// FUN_00226C80 runs at any level: +0x152 &= 1, then a wrecked car (+0x157 = 127) its hazards, any other the
    /// obstacle braking (FUN_00225450 / FUN_00225648 / FUN_00225750, +0x159), the path speed FUN_002258F0 and the path
    /// drive FUN_002261F0. A car past its path (+0xD0 = 0, state 8) on a road (+0x108, not refused) drives it as a pool car
    /// does (`drive`: FUN_00226C80's road branch, FUN_00225A08 / FUN_00225C98, and FUN_0022EA50's removal outside
    /// circle 2); with no road, or refused (+0x15A), FUN_00226C28 holds it (+0x152 &= 1, speed 0, stopped) and
    /// FUN_0022EA50 takes it out once it is outside every view's circle 2 (circle 1 when refused). Then the level is
    /// re-measured (FUN_00224358).
    fn tick_scripted(&mut self, k: usize) {
        let clock = self.clock;
        let dt = (clock - self.scripted[k].car.last).max(STEP);
        self.scripted[k].car.last = clock;
        // FUN_0022E8F0: a car with a vehicle (+0x148) runs only its physical tick (`physical_tick`, from the physics
        // step), then FUN_0022EA50's removal (never for a path car, +0xD0 = 1) and the level.
        if self.scripted[k].car.body.is_some() {
            let s = &self.scripted[k];
            let r = if s.refused { self.radii[1] } else { self.radii[2] };
            if !s.path_car && self.outside_every(s.car.position, r) {
                self.scripted[k].car.active = false;
                {
                    let slot = self.pool_slots() + k;
                    self.parts.release(slot, &mut self.scripted[k].car.parts);
                }
            }
            let level = self.level_at(self.scripted[k].car.position);
            self.scripted[k].car.level = level;
            return;
        }
        let hazards = |s: &mut Scripted| {
            s.car.signal |= 6;
            let b = s.car.blink as i32 + (dt * 750.0) as i32;
            s.car.blink = b as u8;
            if 0xFF < b {
                s.car.signal ^= 1;
            }
        };
        let s = &mut self.scripted[k];
        if s.path_car {
            if s.car.speed < 0.1 {
                s.stopped = !s.driving;
                if s.stopped && s.car.level < 4 {
                    s.car.signal &= 1;
                    if s.wrecked {
                        hazards(s);
                    }
                }
            }
            if 0.1 <= s.car.speed || !s.stopped {
                s.car.signal &= 1;
                if s.wrecked {
                    hazards(s);
                } else {
                    let (pool, pos, heading, v) = (s.car.pool, s.car.position, s.car.heading, s.car.speed);
                    // FUN_00226730 for a path car (+0xD0 = 1, slot +0xB4): towards the cursor's node (FUN_0022E700)
                    // while the path is not done (FUN_0022E770), else along the heading (+0xE0); normalised in 3-D
                    // by FUN_00225450.
                    let heading = heading.try_normalize().unwrap_or(Vec3::Z);
                    let target = if s.path_done() { None } else { s.rec.nodes.get(s.cur.max(0) as usize).map(|n| n.position) };
                    let dir = target.and_then(|t| (t - pos).try_normalize()).unwrap_or(heading);
                    let mut touched = std::mem::take(&mut self.touched);
                    let before = touched.len();
                    let brake = self.obstacle_brake(pos, dir, v, pool, (true, k), &mut touched);
                    // FUN_002297B8 clears the braking car's +0x15B before it activates the obstacle (0x2298F8).
                    if before < touched.len() {
                        self.scripted[k].car.roar = false;
                    }
                    self.touched = touched;
                    let axle = self.models[pool].axle;
                    let per_metre = self.models[pool].wheel_phase;
                    let s = &mut self.scripted[k];
                    if let Some(a) = brake {
                        s.car.speed += a * dt;
                        if s.car.speed < STOP_SPEED {
                            s.car.speed = 0.0;
                        }
                    }
                    s.car.phase = wheel_phase(s.car.phase, s.car.speed, dt, per_metre);
                    s.cruise(dt, brake.is_some());
                    s.drive(dt, axle);
                    // FUN_00226C80's pose (FUN_002276F0) and FUN_00227938.
                    follow_trailer(&mut s.car, axle);
                }
            }
        } else if s.road && !s.refused && !s.wrecked {
            // The pool cars' tick on this car: it borrows a slot past the pool cars while it drives.
            let mut car = s.car.clone();
            car.last = clock - dt;
            s.car.active = false;
            self.cars.push(car);
            let i = self.cars.len() - 1;
            self.cars[i].last = clock;
            self.drive(i, dt);
            let car = self.cars.pop().unwrap();
            let s = &mut self.scripted[k];
            if !car.active {
                log::debug!("{}: left the traffic area at {:.1?}", s.rec.vehicle, car.position);
            }
            s.point = car.position + car.heading * self.models[car.pool].axle;
            s.car = car;
        } else {
            s.car.signal &= 1;
            if s.wrecked {
                hazards(s);
            } else {
                s.car.speed = 0.0;
                s.stopped = true;
            }
            let p = s.car.position;
            let r = if s.refused { self.radii[1] } else { self.radii[2] };
            if self.outside_every(p, r) {
                let slot = self.pool_slots() + k;
                let s = &mut self.scripted[k];
                s.car.active = false;
                self.parts.release(slot, &mut s.car.parts);
                log::debug!("{}: taken out at {:.1?}", s.rec.vehicle, p);
            }
        }
        let level = self.level_at(self.scripted[k].car.position);
        self.scripted[k].car.level = level;
    }

    /// FUN_00224358 → FUN_0021B1E8: the band of the minimum squared x-z distance to the views' positions.
    fn level_at(&self, p: Vec3) -> u8 {
        let d2 = self.regions.iter().map(|v| d2_xz(p, v.position)).fold(f32::INFINITY, f32::min);
        LEVEL_BANDS.iter().take_while(|&&b| b <= d2).count() as u8
    }

    /// FUN_0022EA50: outside circle 2 (radius `r`; circle 1 for a refused car) of every view.
    fn outside_every(&self, p: Vec3, r: f32) -> bool {
        self.regions.iter().all(|v| d2_xz(p, v.centre) > r * r)
    }

    /// The region's vt+0x20 for circle 0 over every view: the point is outside all of them.
    fn outside_near(&self, p: Vec3) -> bool {
        self.regions.iter().all(|v| d2_xz(p, v.position) > self.radii[0] * self.radii[0])
    }

    /// FUN_0022EBA0: cars of level 0–1 tick every frame; level 2 and levels 3–4 tick in two round-robin groups of at
    /// most the pool total (+0x84) and half of it (+0x88) cars per frame (FUN_0021C4A0 sets both from +0x12C), each
    /// with its own elapsed time; then the level is re-measured (FUN_00224358). A group visits at most every car once
    /// from its cursor (+0x8C / +0x90), and the cursor moves to one past the last car it ticked (or stays when none).
    fn update_cars(&mut self) {
        let n = self.cars.len();
        if n == 0 {
            return;
        }
        let limits = [n, n / 2];
        let tick = |me: &mut Self, i: usize| {
            let dt = (me.clock - me.cars[i].last).max(STEP);
            me.cars[i].last = me.clock;
            me.drive(i, dt);
            if me.cars[i].active {
                me.cars[i].level = me.level_at(me.cars[i].position);
            }
        };
        for i in 0..n {
            if self.cars[i].active && self.cars[i].level < 2 {
                tick(self, i);
            }
        }
        for (g, wanted) in [(0usize, 2u8..=2u8), (1usize, 3u8..=4u8)] {
            let (mut done, mut visited) = (0, 0);
            let mut k = self.cursors[g] % n;
            let mut last = k;
            while visited < n && done < limits[g] {
                if self.cars[k].active && wanted.contains(&self.cars[k].level) {
                    tick(self, k);
                    done += 1;
                    last = k;
                }
                k = (k + 1) % n;
                visited += 1;
            }
            self.cursors[g] = (last + 1) % n;
        }
    }

    /// FUN_0021D268 on manager +0xA8 (0.1) of the cars per frame: blocked 40 m ahead (or a merge), cars try the left
    /// lane, then the right (FUN_0021D678).
    fn lane_decisions(&mut self) {
        let n = self.cars.len();
        if n == 0 {
            return;
        }
        let share = ((LANE_SHARE * n as f32) as usize).max(1);
        for _ in 0..share {
            self.lane_cursor = (self.lane_cursor + 1) % n;
            self.lane_decision(self.lane_cursor);
        }
    }

    /// FUN_0021C240's second call runs FUN_0021D268 over the race's scripted cars (the +0x20 list, its own cursor):
    /// only those on a road edge (+0x108) qualify, i.e. the cars handed over to the traffic. Each borrows a slot past
    /// the pool cars, as in its road tick.
    fn scripted_lane_decisions(&mut self) {
        let n = self.scripted.len();
        if n == 0 {
            return;
        }
        let share = ((LANE_SHARE * n as f32) as usize).max(1);
        for _ in 0..share {
            self.scripted_lane_cursor = (self.scripted_lane_cursor + 1) % n;
            let k = self.scripted_lane_cursor;
            let s = &mut self.scripted[k];
            if !s.road || s.refused || s.wrecked || !s.car.active {
                continue;
            }
            let car = s.car.clone();
            let changing = car.lane.is_some_and(|l| l.changing);
            s.car.active = false;
            self.cars.push(car);
            let i = self.cars.len() - 1;
            self.lane_decision(i);
            let car = self.cars.pop().unwrap();
            if !changing && car.lane.is_some_and(|l| l.changing) {
                log::debug!("{}: changes lane at {:.1?}", self.scripted[k].rec.vehicle, car.position);
            }
            self.scripted[k].car = car;
        }
    }

    /// FUN_0021D268 on car `i`.
    fn lane_decision(&mut self, i: usize) {
        let c = &self.cars[i];
        // The gate is the car's edge (+0x108, which neither the activation FUN_00229C78 nor a stuck or wrecked return
        // clears), its level (+0xBD < 3) and no lane change under way (+0x158 = 0): physical, stuck and wrecked cars
        // decide too (their drive does not run, so a change they start only shows on their indicators).
        if !c.active || c.level >= 3 || c.lane.is_some_and(|l| l.changing) {
            return;
        }
        let e = &self.graph.edges[c.edge as usize];
        if e.flags & 0x10 != 0 || (e.left_lane().is_none() && e.right_lane().is_none()) {
            return;
        }
        let road = &self.graph.roads[e.road as usize];
        let merge = (road.kind == 4 || road.kind == 5) && e.right_lane().is_none() && e.left_lane().is_some();
        let (here, t, inv) = self.curve_state(i);
        let probe = here + c.heading * 40.0;
        let blocker = self.blocker(i, 80.0 * 80.0, probe, c.edge, c.next);
        if !merge && blocker.is_none() {
            return;
        }
        let extra = 30.0 + 20.0 * self.rand.next01() + self.models[c.pool].speed_coeff * c.speed * LANE_SPEED_TIME;
        let target = t + extra * inv;
        if target >= 1.0 {
            return;
        }
        if let Some(b) = blocker
            && c.speed * c.speed - self.cars[b].speed * self.cars[b].speed < 100.0
        {
            return;
        }
        let (left, right) = (e.left_lane(), e.right_lane());
        for (angle, lane) in [(std::f32::consts::FRAC_PI_2, left), (-std::f32::consts::FRAC_PI_2, right)] {
            if self.cars[i].lane.is_some_and(|l| l.changing) {
                break;
            }
            if let Some(lane) = lane {
                self.try_lane(i, angle, lane, target);
            }
        }
    }

    /// The car's curve point +0xD4, parameter +0xFC and +0x100 (1 / |tangent|): on its edge, or on an attach curve
    /// (FUN_0022A338, +0x158 = 0: the curve's point and parameter, +0x100 = 0 until its first step).
    fn curve_state(&self, i: usize) -> (Vec3, f32, f32) {
        let c = &self.cars[i];
        match c.lane {
            Some(l) => (l.point(l.s), l.s, if l.hold { 0.0 } else { 1.0 / l.tangent(l.s).length().max(1e-3) }),
            None => (self.graph.edge_point(c.edge, c.t), c.t, 1.0 / self.tangent(c.edge, c.t).length().max(1e-3)),
        }
    }

    /// FUN_0021D678: the point one lane width (edge +0x0A × 0.1) to the side must be free within (6 · radius)² of
    /// traffic sharing the edges of FUN_00501BD8's nearest edge to that point (and the first edge from its end vertex);
    /// then FUN_0022A428 moves the car onto the lane link with a transition.
    fn try_lane(&mut self, i: usize, angle: f32, lane: u16, target: f32) {
        let c = &self.cars[i];
        let width = self.graph.edges[c.edge as usize].unknown_0a[0] as i16 as f32 * 0.1;
        let (sn, cs) = angle.sin_cos();
        let h = c.heading;
        let side = Vec3::new(h.x * cs + h.z * sn, 0.0, -h.x * sn + h.z * cs);
        let (here, _, _) = self.curve_state(i);
        let probe = here + side * width;
        let r = 6.0 * self.models[c.pool].radius;
        let Some(near) = self.graph.nearest_edge(probe) else { return };
        let near_next = self.graph.first_edge_from(self.graph.edges[near as usize].to);
        if self.blocker(i, r * r, probe, near, near_next).is_some() {
            return;
        }
        // FUN_0022A428: no next edge for the lane removes the car.
        let lane_next = self.next_edge(lane, self.cars[i].scripted);
        if lane_next.is_none() {
            return;
        }
        let p1 = self.graph.edge_point(lane, target);
        let mut change = LaneChange::new(here, h, p1, self.tangent(lane, target));
        change.target_t = target;
        change.left = 0.0 < angle;
        change.changing = true;
        let old = self.cars[i].edge;
        self.detach(i, old);
        self.attach(i, lane);
        let c = &mut self.cars[i];
        c.edge = lane;
        c.next = lane_next;
        c.lane = Some(change);
        self.lane_changes += 1;
    }

    /// The edge chain FUN_0021D878 compares: the edge, the next one and further single-exit successors (5 entries).
    fn chain(&self, edge: u16, next: Option<u16>) -> [Option<u16>; 5] {
        let mut out = [Some(edge), next, None, None, None];
        for k in 2..5 {
            out[k] = out[k - 1].and_then(|e| {
                let v = &self.graph.vertices[self.graph.edges[e as usize].to as usize];
                (v.edge_count == 1).then_some(v.first_edge)
            });
        }
        out
    }

    /// FUN_0021D878: a traffic car (other than `me`) within √r2 of `point` whose edge chain shares an edge with the
    /// chain of (edge, next).
    fn blocker(&self, me: usize, r2: f32, point: Vec3, edge: u16, next: Option<u16>) -> Option<usize> {
        let target = self.chain(edge, next);
        self.cars.iter().enumerate().find_map(|(j, c)| {
            if j == me || !c.active || c.position.distance_squared(point) >= r2 {
                return None;
            }
            let theirs = self.chain(c.edge, c.next);
            theirs.iter().flatten().any(|e| target.contains(&Some(*e))).then_some(j)
        })
    }

    /// FUN_005073F8 per controller, then the held vertices (FUN_00502658: a signal's vertices while its state has a
    /// bit of 0x0B).
    fn update_signals(&mut self, dt: f32) {
        use mc3_assets::roadgraph::signal_state::{AMBER, GREEN, RED, RED_HOLD};
        // FUN_00507AF8's objects: those of the grid DAT_0061B164 (the pool and scripted traffic cars, the player car,
        // the other grid objects), by their matrix origin in x / z.
        let objects: Vec<Vec3> = self
            .cars
            .iter()
            .chain(self.scripted.iter().map(|s| &s.car))
            .filter(|c| c.active)
            .map(|c| c.position)
            .chain(self.player.iter().chain(&self.others).map(|p| p.position))
            .collect();
        for (i, (c, ctl)) in self.controllers.iter_mut().zip(&self.graph.controllers).enumerate() {
            c.timer -= dt;
            if c.timer > 0.0 || c.green == -1.0 || ctl.signals.is_empty() {
                continue;
            }
            // The hold FUN_00507AF8: an object within a drawbridge's radius of its sphere centre (x / z).
            if self.bridges.get(i).into_iter().flatten().any(|&(at, r)| objects.iter().any(|o| (o.x - at.x).powi(2) + (o.z - at.z).powi(2) < r * r)) {
                continue;
            }
            let sig = |k: usize| ctl.signals[k] as usize;
            let n = ctl.signals.len();
            if c.mode < 1 {
                if c.green_ends {
                    for k in 0..n {
                        self.signal_state[sig(k)] = if k == c.current { AMBER } else { RED_HOLD };
                        self.signal_sets.push((sig(k), self.signal_state[sig(k)]));
                    }
                    c.timer = c.amber;
                } else {
                    c.current = (c.current + 1) % n;
                    for k in 0..n {
                        self.signal_state[sig(k)] = if k == c.current { GREEN } else { RED };
                        self.signal_sets.push((sig(k), self.signal_state[sig(k)]));
                    }
                    c.timer = c.green;
                }
            } else {
                // Groups: signals 0 and 1 against the rest (2 signals: 0 against 1); mode 1 = the first group green.
                let in_first = |k: usize| if n == 2 { k == 0 } else { k < 2 };
                let first_green = c.mode == 1;
                if c.green_ends {
                    for k in 0..n {
                        self.signal_state[sig(k)] = if in_first(k) == first_green { AMBER } else { RED_HOLD };
                        self.signal_sets.push((sig(k), self.signal_state[sig(k)]));
                    }
                    c.timer = c.amber;
                } else {
                    c.mode = if first_green { 2 } else { 1 };
                    for k in 0..n {
                        self.signal_state[sig(k)] = if in_first(k) == !first_green { GREEN } else { RED };
                        self.signal_sets.push((sig(k), self.signal_state[sig(k)]));
                    }
                    c.timer = c.green;
                }
            }
            c.green_ends = !c.green_ends;
        }
        self.held.iter_mut().for_each(|h| *h = false);
        for (s, state) in self.graph.signals.iter().zip(&self.signal_state) {
            if state & (RED | AMBER | RED_HOLD) != 0 {
                for &v in &s.vertices {
                    if let Some(h) = self.held.get_mut(v as usize) {
                        *h = true;
                    }
                }
            }
        }
    }

    fn active_count(&self) -> usize {
        self.cars.iter().filter(|c| c.active).count()
    }

    /// The density apply (race vt+0xC4 FUN_003D8678): every road's +0x20, the race's own roads included.
    pub fn set_road_density(&mut self, density: f32) {
        self.road_density.fill(density);
    }

    /// The race's road lists (FUN_003D49D0: `AmbientRoads` FUN_003D87D0, then `ClosedRoads` FUN_003D89A0) over the
    /// densities of the race's density apply.
    pub fn apply_race_roads(&mut self, roads: &RaceRoads) {
        for &(road, value) in &roads.ambient {
            if let (Some(d), Some(slot)) = (ambient_road_density(value, roads.traffic_option), self.road_density.get_mut(road as usize)) {
                *slot = d;
            }
        }
        for &road in &roads.closed {
            close_road(&mut self.graph, road);
            if let Some(slot) = self.road_density.get_mut(road as usize) {
                *slot = 0.0;
            }
        }
    }

    /// A road's bounding circle (road +0x08 centre x / z, radius +0x18) overlaps the view circle of radius `r` at `c`:
    /// not (r + R)² < d² (the region's vt+0x18, FUN_00501200).
    fn road_overlaps(&self, road: usize, c: Vec3, r: f32) -> bool {
        let rd = &self.graph.roads[road];
        let (dx, dz) = (c.x - rd.centre[0], c.z - rd.centre[1]);
        (r + rd.radius).powi(2) >= dx * dx + dz * dz
    }

    /// The list filter FUN_00500070 for the graph's object (+0 = 0): road kinds 0, 4 and 5.
    fn listable(&self, road: usize) -> bool {
        matches!(self.graph.roads[road].kind, 0 | 4 | 5)
    }

    /// FUN_00504150: a road is listed when its free capacity (+0x28 − +0x24) is at least 2.75; an empty road (+0x24 = 0)
    /// adds its capacity to DAT_0061B190 and is listed each time that reaches 2.75 (which takes 2.75 off).
    fn has_room(&mut self, road: usize) -> bool {
        let capacity: f32 = self.graph.roads[road].edges.iter().map(|&e| self.graph.edges[e as usize].length()).sum::<f32>() * self.road_density[road];
        let used = self.road_occupied[road];
        if LIST_FREE <= capacity - used {
            return true;
        }
        if used == 0.0 {
            self.list_accum += capacity;
            if LIST_FREE <= self.list_accum {
                self.list_accum -= LIST_FREE;
                return true;
            }
        }
        false
    }

    /// FUN_004FFF60: the scan starts again (+0x28 = 0, +0x2C + 1) with the list emptied (FUN_00500430).
    fn restart_scan(&mut self) {
        self.scan_cursor = 0;
        self.spawn_list.clear();
    }

    /// The +0x5C object's vt+0xC, FUN_005004E0 (the first pass): the list is emptied, then every road of kind 0 / 4 / 5
    /// whose bounding circle overlaps view circle 0 (175 m around the view) is listed, in road order.
    fn rebuild_list(&mut self) {
        self.spawn_list.clear();
        for road in 0..self.graph.roads.len() {
            if self.listable(road) && self.regions.iter().any(|v| self.road_overlaps(road, v.position, self.radii[0])) {
                self.spawn_list.push(road as u16);
            }
        }
    }

    /// The +0x5C object's vt+0x18, FUN_005000D8, every other graph update. vt+0x14 (FUN_00500618) first sets the
    /// view's flag: the player car's nearest road (FUN_00505750 over the routing grid, radius FLT_MAX DAT_0066DE88) is
    /// of kind 4 / 5. Then, restarting the scan when it has passed the last road, up to 14 roads from the cursor
    /// are tested (vt+0x1C, FUN_00500218): a road of kind 0 / 4 / 5 is tested against the view only when its kind
    /// matches the flag (4 / 5 with the flag, the others without), and is listed when its bounding circle overlaps
    /// circle 1 (275 m around the point ahead, the region's vt+8 → vt+0x10) and it has room (FUN_00504150).
    fn scan_roads(&mut self) {
        let n = self.graph.roads.len();
        let r = &self.graph.routing;
        let grid = r.width as usize * r.height as usize > 0;
        for i in 0..self.regions.len() {
            let v = self.regions[i];
            self.regions[i].highway = grid && v.car && self.graph.nearest_road(v.position, f32::MAX, false, ROAD_TOLERANCE).is_some_and(|k| matches!(self.graph.roads[k as usize].kind, 4 | 5));
        }
        if self.scan_cursor >= n {
            self.restart_scan();
        }
        let mut tested = 0;
        while self.scan_cursor < n && tested < SCAN_BUDGET {
            let road = self.scan_cursor;
            if self.listable(road) {
                // FUN_00500218: tested against each view whose flag matches the road's kind; listed when it overlaps
                // circle 1 of one of them and has room.
                let highway = matches!(self.graph.roads[road].kind, 4 | 5);
                let views = self.regions.iter().filter(|v| v.highway == highway);
                if views.clone().next().is_some() {
                    tested += 1;
                    let hit = views.into_iter().any(|v| self.road_overlaps(road, v.centre, self.radii[1]));
                    if hit && self.has_room(road) {
                        self.spawn_list.push(road as u16);
                    }
                }
            }
            self.scan_cursor += 1;
        }
    }

    /// FUN_0021C4A0 / FUN_0021B6C8: while the active cars are under the limit, the spawner walks the graph's road list
    /// from its cursor (manager +0xAC), at most to cursor + 3 (+0xB0), until it has placed the pass's count of cars
    /// (+100): each road gets an area-weighted pool (FUN_0021AFE0) and a placement (FUN_0021B980). The first pass
    /// (+100 = +0xA0 = 25) rebuilds the list first and places without the view test. Once the graph's scan has
    /// passed every road (FUN_004FFF40) the walk starts over (FUN_00219710; its pass count +0xB4 is then > 0) and so
    /// does the scan (FUN_004FFF60).
    fn spawn(&mut self, player: Option<PlayerObstacle>) {
        let budget = self.attempts;
        let first = budget == INITIAL_ATTEMPTS;
        self.attempts = SPAWN_ATTEMPTS;
        if self.active_count() >= ACTIVE_LIMIT_ONE_PLAYER || self.models.is_empty() {
            return;
        }
        if first {
            self.rebuild_list();
        }
        if self.spawn_list.is_empty() {
            return;
        }
        let end = self.spawn_list.len().min(self.walk_cursor + WALK_WINDOW + 1);
        let mut i = self.walk_cursor;
        let mut placed = 0;
        while i < end && placed < budget {
            let road = self.spawn_list[i];
            if let Some(pool) = self.pick_pool(self.road_area[road as usize])
                && self.place_on_road(pool, road, player, !first)
            {
                placed += 1;
            }
            i += 1;
        }
        self.walk_cursor = self.walk_cursor.max(i);
        if self.scan_cursor >= self.graph.roads.len() {
            if self.spawn_list.len() == self.walk_cursor {
                self.walk_cursor = 0;
                self.walk_pass += 1;
            }
            if self.walk_pass > 0 {
                self.walk_cursor = 0;
                self.walk_pass = 1;
                self.restart_scan();
            }
        }
    }

    /// FUN_0021B070 then FUN_0021AFE0's fallback.
    fn pick_pool(&self, area: usize) -> Option<usize> {
        let active = self.active_count();
        let in_use = |p: usize| (0..self.models[p].size).filter(|&i| self.cars[self.models[p].first_slot + i].active).count();
        let mut best: Option<(f32, usize)> = None;
        for (p, m) in self.models.iter().enumerate() {
            let w = self.density.vehicles.iter().find(|v| v.name == m.name).and_then(|v| v.weights.get(area)).copied().unwrap_or(0.0);
            if w <= 0.0 || m.size == 0 {
                continue;
            }
            let share = if active > 0 { in_use(p) as f32 / active as f32 } else { 0.0 };
            let score = w - share;
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, p));
            }
        }
        if let Some((_, p)) = best
            && in_use(p) < self.models[p].size
        {
            return Some(p);
        }
        (0..self.models.len()).filter(|&p| in_use(p) < self.models[p].size).max_by_key(|&p| self.models[p].size - in_use(p))
    }

    /// FUN_0021B980 / FUN_0021BC88 / FUN_0021B308 / FUN_0021C6B0.
    fn place_on_road(&mut self, pool: usize, road: u16, player: Option<PlayerObstacle>, view_test: bool) -> bool {
        let r = &self.graph.roads[road as usize];
        let n = r.edges.len();
        if n == 0 {
            return false;
        }
        // FUN_0021B980: a road whose capacity (+0x28 = the sum of its edge lengths × +0x20, FUN_00504288) minus its
        // occupied length (+0x24) is under one car length (2 · pool +0x268) takes no car.
        let capacity: f32 = r.edges.iter().map(|&e| self.graph.edges[e as usize].length()).sum::<f32>() * self.road_density[road as usize];
        if capacity - self.road_occupied[road as usize] < 2.0 * self.models[pool].half_length {
            return false;
        }
        let first = self.rand.next() as usize % (n + 1);
        for k in 0..n {
            let edge = r.edges[(first + k) % n];
            let e = &self.graph.edges[edge as usize];
            if e.flags & 2 != 0 {
                continue;
            }
            if (r.kind == 4 || r.kind == 5) && e.right_lane().is_none() && e.left_lane().is_some() {
                continue;
            }
            // FUN_0021B980: edge +0x06 × 0.1 < length × road +0x20.
            if self.edge_occupied[edge as usize] as f32 * 0.1 >= e.length() * self.road_density[road as usize] {
                continue;
            }
            // FUN_0021BC88: with the view test, each of the edge's points at t = 0, 1 and 0.5 that lies outside circle 0
            // of every view (175 m around it) is counted once per view whose circle 2 (350 m around its point ahead)
            // holds it; a view whose circle 2 misses the t = 0 (t = 1) point moves the range's start (end) to 0.5; no
            // counted point skips the edge. All 3 × views counted, on an edge without flag 0x10, the positions skip the
            // view test; otherwise each position must lie outside every circle 0 and inside some circle 2 (the game
            // runs the clearance FUN_0021B308 once per such view, the same test each time).
            let (mut lo, mut hi) = (0.1f32, 0.9f32);
            let mut whole = !view_test;
            if view_test {
                let mut count = 0;
                for (k, st) in [0.0f32, 1.0, 0.5].into_iter().enumerate() {
                    let q = self.graph.edge_point(edge, st);
                    if !self.outside_near(q) {
                        continue;
                    }
                    for v in &self.regions {
                        if d2_xz(q, v.centre) > self.radii[2] * self.radii[2] {
                            match k {
                                0 => lo = 0.5,
                                1 => hi = 0.5,
                                _ => {}
                            }
                        } else {
                            count += 1;
                        }
                    }
                }
                if count == 0 {
                    continue;
                }
                whole = count == 3 * self.regions.len() && e.flags & 0x10 == 0;
            }
            let tries = ((e.length() / SPAWN_STEP_M) + 1.0) as usize;
            let tries = tries.min(MAX_POSITIONS);
            let step = (hi - lo) / tries.max(1) as f32;
            let mut t = self.rand.next01().max(lo);
            for _ in 0..tries {
                t += step;
                if t > hi {
                    t = lo;
                }
                let p = self.graph.edge_point(edge, t);
                if !whole && !(self.outside_near(p) && self.regions.iter().any(|v| d2_xz(p, v.centre) <= self.radii[2] * self.radii[2])) {
                    continue;
                }
                let blocked = self.spawn_blocked(pool, edge, t, p, player);
                if blocked {
                    continue;
                }
                // FUN_0021C6B0's random byte (0x21BBBC: rand % 256 on DAT_006D5550), the start's +0x178 source.
                let byte = (self.rand.next() % 256) as u8;
                return self.start(pool, edge, t, byte);
            }
        }
        false
    }

    /// FUN_0021B308: the spawn point at t on the edge is rejected when, with the threshold pool +0x270 + the object's
    /// radius + manager +0xA4 (50): traffic on the same edge lies less than the threshold ahead along the edge or
    /// anywhere behind ((their t − t) / their +0x100, metres); traffic whose next edge is this one, or any other object,
    /// lies within the threshold in a straight line (the player car with its bound radius); other traffic overlaps the
    /// box FUN_0023D898 tests.
    fn spawn_blocked(&self, pool: usize, edge: u16, t: f32, p: Vec3, player: Option<PlayerObstacle>) -> bool {
        let m = &self.models[pool];
        if player.iter().chain(self.others.iter()).any(|q| p.distance(q.position) < m.radius + q.radius + CLEARANCE) {
            return true;
        }
        let dir = self.tangent(edge, t);
        let dir = Vec3::new(dir.x, 0.0, dir.z).try_normalize().unwrap_or(Vec3::Z);
        self.cars.iter().any(|c| {
            if !c.active {
                return false;
            }
            let om = &self.models[c.pool];
            let threshold = m.radius + om.radius + CLEARANCE;
            if c.edge == edge {
                let inv = 1.0 / self.tangent(c.edge, c.t).length().max(1e-3);
                (c.t - t) / inv < threshold
            } else if c.next == Some(edge) {
                c.position.distance(p) < threshold
            } else {
                boxes_overlap(p, dir, (m.half_length + CLEARANCE) * 0.5, m.half_width * 0.5, c.position, c.heading, om.half_length * 0.5, om.half_width * 0.5)
            }
        })
    }

    /// FUN_00224748: a free car of the pool onto the edge at t; refused when the edge has no next edge.
    fn start(&mut self, pool: usize, edge: u16, t: f32, byte: u8) -> bool {
        let m = &self.models[pool];
        let Some(slot) = (m.first_slot..m.first_slot + m.size).find(|&i| !self.cars[i].active) else { return false };
        let Some(next) = self.next_edge(edge, false) else { return false };
        // +0x17A: tint 0 with probability 0.6, else 1 + rand % 3 (both from the shared rand DAT_006D5558).
        let mut rand = crate::sound::GameRand::shared();
        let tint = if (rand.next() as f32) * 3.0517578e-05 < 0.6 { 0 } else { (rand.next() % 3) as u8 + 1 };
        let c = &mut self.cars[slot];
        c.active = true;
        c.added = list_stamp();
        c.stamp = list_stamp();
        c.body = None;
        c.stuck = false;
        c.damage = 0;
        c.tint = tint;
        // 0x22489C / 0x2248A4: +0xBA and +0x15B.
        c.side = 0;
        c.roar = false;
        // +0x178: the byte % 8, one of the pool's eight `BodyColorTune` colours.
        c.colour = byte % 8;
        c.brake_frames = 0;
        c.signal = 0;
        c.edge = edge;
        c.next = Some(next);
        c.t = t;
        c.speed = STOP_SPEED * 4.0;
        c.last = self.clock;
        c.level = 0;
        c.lane = None;
        self.attach(slot, edge);
        self.pose(slot);
        true
    }

    /// FUN_00224D70 (traffic.md "Next edge"): none when the car's edge carries flag 0x20 (or 0x2 for a pool car,
    /// `scripted` = car +0xB4 unset); a single outgoing edge of the end vertex is taken as is; else the usable one
    /// (no flag 0x20, no 0x2 unless scripted) with the most free capacity. When none is usable the shared seed
    /// DAT_006D5550 steps once and the first edge without 0x20 (and without 0x2 unless scripted) is taken, else the
    /// last one tried.
    fn next_edge(&mut self, edge: u16, scripted: bool) -> Option<u16> {
        let refused = |k: u16| {
            let f = self.graph.edges[k as usize].flags;
            f & 0x20 != 0 || (!scripted && f & 0x02 != 0)
        };
        if refused(edge) {
            return None;
        }
        let e = &self.graph.edges[edge as usize];
        let v = &self.graph.vertices[e.to as usize];
        let range = v.first_edge..v.first_edge + v.edge_count as u16;
        match v.edge_count {
            0 => return None,
            1 => return Some(v.first_edge),
            _ => {}
        }
        let free = |k: u16| {
            let e = &self.graph.edges[k as usize];
            e.length() * self.road_density[e.road as usize] - self.edge_occupied[k as usize] as f32 * 0.1
        };
        let mut best: Option<(u16, f32)> = None;
        for k in range.clone().filter(|&k| !refused(k)) {
            let f = free(k);
            if best.is_none_or(|(_, b)| b < f) {
                best = Some((k, f));
            }
        }
        if let Some((k, _)) = best {
            return Some(k);
        }
        self.rand.next01();
        range.clone().find(|&k| !refused(k)).or(range.last())
    }

    fn tangent(&self, edge: u16, t: f32) -> Vec3 {
        let (a, b) = self.graph.edge_coefficients(edge);
        let e = &self.graph.edges[edge as usize];
        let c = self.graph.vertices[e.from as usize].tangent * e.length();
        t * (3.0 * t * a + 2.0 * b) + c
    }

    /// FUN_00224418: forward = −tangent; position = the curve point − tangent × pool +0x298.
    fn pose(&mut self, i: usize) {
        let (edge, t, pool) = (self.cars[i].edge, self.cars[i].t, self.cars[i].pool);
        let dir = self.tangent(edge, t).try_normalize().unwrap_or(Vec3::Z);
        let p = self.graph.edge_point(edge, t);
        let axle = self.models[pool].axle;
        let c = &mut self.cars[i];
        c.heading = dir;
        c.position = p - dir * axle;
        // The trailer at the car's matrix.
        if let Some(t) = &mut c.trailer {
            *t = basis(dir, c.position);
        }
    }

    /// FUN_00223A90: the car's length onto the edge (+0x06, decimetres) and its road (+0x24, FUN_00504250).
    fn attach(&mut self, i: usize, edge: u16) {
        let len = 2.0 * self.models[self.cars[i].pool].half_length;
        let e = edge as usize;
        self.edge_occupied[e] = self.edge_occupied[e].wrapping_add((len * 10.0) as i16);
        self.road_occupied[self.graph.edges[e].road as usize] += len;
    }

    /// FUN_002239F0: the car's length off the edge (clamped at 0) and its road (FUN_00504260).
    fn detach(&mut self, i: usize, edge: u16) {
        let len = 2.0 * self.models[self.cars[i].pool].half_length;
        let e = edge as usize;
        let v = self.edge_occupied[e].wrapping_add((-len * 10.0) as i16);
        self.edge_occupied[e] = v.max(0);
        let road = self.graph.edges[e].road as usize;
        self.road_occupied[road] -= len;
    }

    /// FUN_0021DC60 (the race outro FUN_003DF7B0): every car in use (+0x108, +0xD0 = 1 or +0xF8) is despawned
    /// (FUN_0021DB68; a physical car's body leaves with the next `pre_step`), the active count +0x80 = 0 (recounted
    /// each frame) and the spawner walk +0xAC reset (FUN_00219658: cursor and pass 0, the window 3; FUN_002195D8
    /// re-picks the areas' pools, which `pick_pool` does at each placement). The scan and its list are kept.
    pub fn clear(&mut self) {
        for i in 0..self.cars.len() {
            if self.cars[i].active {
                self.remove(i);
            }
        }
        self.walk_cursor = 0;
        self.walk_pass = 0;
    }

    fn remove(&mut self, i: usize) {
        let e = self.cars[i].edge as usize;
        self.detach(i, e as u16);
        self.cars[i].active = false;
        // FUN_00223DA0's first loop: the car's parts' records deactivated, the slots cleared.
        self.parts.release(i, &mut self.cars[i].parts);
    }

    /// FUN_00226C80: braking behind the car ahead (FUN_00225750), cruise / stop lines (FUN_00225A08), advance
    /// (FUN_00225C98) and pose.
    fn drive(&mut self, i: usize, dt: f32) {
        // FUN_0022EA50: outside circle 2 (circle 1 when +0x15A) of every view.
        let radius = if self.cars[i].stuck { self.radii[1] } else { self.radii[2] };
        if self.outside_every(self.cars[i].position, radius) {
            self.remove(i);
            return;
        }
        // FUN_0022E8F0: a physical car runs only its physical tick (`physical_tick`, from the physics step); one
        // that cannot drive (+0x15A) stands.
        if self.cars[i].body.is_some() {
            return;
        }
        if self.cars[i].stuck || WRECKED <= self.cars[i].damage {
            // FUN_00226C28: +0x152 &= 1, speed 0.
            let c = &mut self.cars[i];
            c.signal &= 1;
            c.speed = 0.0;
            return;
        }
        let (pool, pos, v) = (self.cars[i].pool, self.cars[i].position, self.cars[i].speed);
        let dir = self.look_direction(i);
        let mut braking = false;
        let mut touched = std::mem::take(&mut self.touched);
        let before = touched.len();
        let brake = self.obstacle_brake(pos, dir, v, pool, (false, i), &mut touched);
        if before < touched.len() {
            self.cars[i].roar = false;
        }
        self.touched = touched;
        if let Some(a) = brake {
            braking = true;
            let c = &mut self.cars[i];
            c.speed += a * dt;
            if c.speed < STOP_SPEED {
                c.speed = 0.0;
            }
        }
        let per_metre = self.models[pool].wheel_phase;
        let c = &mut self.cars[i];
        c.phase = wheel_phase(c.phase, c.speed, dt, per_metre);
        if !braking {
            self.cruise(i, dt);
        }
        self.advance(i, dt);
        self.lamp_state(i, braking, dt);
        // The pose FUN_002276F0 and FUN_00227938 (0x226E88), for a car the advance kept.
        if self.cars.get(i).is_some_and(|c| c.active) {
            let axle = self.models[self.cars[i].pool].axle;
            follow_trailer(&mut self.cars[i], axle);
        }
    }

    /// FUN_00225450 / FUN_00225648 / FUN_00225750 for a car at `pos` looking along `dir` at speed `v`: the
    /// deceleration when it brakes behind an obstacle (+0x159 = 1), else None. `me` is the car itself (scripted, index).
    fn obstacle_brake(&self, pos: Vec3, dir: Vec3, v: f32, pool: usize, me: (bool, usize), touched: &mut Vec<usize>) -> Option<f32> {
        let radius = self.models[pool].radius;
        // FUN_00225450: corridor half-width w = pool +0x264 + 0.2, range L = 3 + pool +0x260 + v² / (2 · 35.7632) + 5
        // (at most 40 m); the direction is towards FUN_00226730's look-ahead point, normalised in 3-D.
        // FUN_00225648 / FUN_002251B0: the nearest object within 5 m in height whose forward distance f along the
        // direction is below L and whose lateral offset is below w + its oriented half extents across the direction;
        // the braking distance is f.
        let m = &self.models[pool];
        let w = m.half_width + CORRIDOR_MARGIN;
        let range = (GAP_MARGIN + m.front + v * v * -0.5 / MAX_DECEL + 5.0).min(40.0);
        let mut best = range * range;
        let mut obstacle: Option<(f32, f32, Option<usize>)> = None;
        // The player car (type 0) is tested like any other object.
        for q in self.player.iter().chain(self.others.iter()) {
            if (q.position.y - pos.y).abs() >= 5.0 {
                continue;
            }
            let (dx, dz) = (q.position.x - pos.x, q.position.z - pos.z);
            let f = dx * dir.x + dz * dir.z;
            let fw = Vec3::new(q.forward.x, 0.0, q.forward.z).try_normalize().unwrap_or(Vec3::Z);
            let lateral = (dir.x * fw.x + dir.z * fw.z).abs() * q.half_width + (dir.z * fw.x - dir.x * fw.z).abs() * q.half_length;
            if f > 0.0 && f * f < best && (dz * dir.x - dx * dir.z).abs() < w + lateral {
                best = f * f;
                obstacle = Some((best, q.radius, None));
            }
        }
        // The other traffic cars, pooled and scripted (both are type-2 grid objects).
        let pooled = self.cars.iter().enumerate().filter(|&(j, c)| c.active && (me.0 || j != me.1));
        let scripted = self.scripted.iter().enumerate().filter(|&(j, s)| s.car.active && (!me.0 || j != me.1));
        let n = self.pool_slots();
        for (slot, c) in pooled.map(|(j, c)| (Some(j), c)).chain(scripted.map(|(k, s)| (Some(n + k), &s.car))) {
            if (c.position.y - pos.y).abs() >= 5.0 {
                continue;
            }
            let (dx, dz) = (c.position.x - pos.x, c.position.z - pos.z);
            let f = dx * dir.x + dz * dir.z;
            if f <= 0.0 || f * f >= best {
                continue;
            }
            let om = &self.models[c.pool];
            let side = Vec3::new(-c.heading.z, 0.0, c.heading.x);
            let along = (dir.x * side.x + dir.z * side.z).abs() * om.half_length;
            let across = (dir.z * side.x - dir.x * side.z).abs() * om.half_width;
            if (dz * dir.x - dx * dir.z).abs() < w + along + across {
                best = f * f;
                obstacle = Some((best, om.radius, slot));
            }
        }
        let (d2, r, slot) = obstacle?;
        // FUN_00225750: a near car (level ≤ 1) within (pool +0x270 + r)² of a traffic-car obstacle first runs
        // FUN_002297B8; when it reports the pair touching, the braking is skipped (+0x159 stays clear).
        let me_car = if me.0 { &self.scripted[me.1].car } else { &self.cars[me.1] };
        if me_car.level <= 1
            && d2 < (radius + r) * (radius + r)
            && let Some(j) = slot
            && let Some(touch) = self.traffic_touch(me_car, j)
        {
            if let Some(j) = touch {
                touched.push(j);
            }
            return None;
        }
        if v <= 0.0 {
            return None;
        }
        let g = d2.sqrt() - radius - r - GAP_MARGIN;
        let a = if g > 1.0 { -0.5 * v * v / g } else { MAX_DECEL };
        (a < BRAKE_THRESHOLD).then_some(a.max(MAX_DECEL))
    }

    /// FUN_002297B8(car, obstacle pool car `j`): None when it declines (the braking goes on): an obstacle physical
    /// and awake (vehicle +0x260 state 1), either car without a bound, or the bounds not touching (the pair object
    /// 0x6B7C20, FUN_004DC6F0 / FUN_004DD178's narrow phase). Touching: Some(Some(j)) when the obstacle is to be made
    /// physical (FUN_00229C78; the cars' +0x30 vt+0x90, 0x4DFD68, is 0.0 for both, so the obstacle is the one), or
    /// Some(None) when it is physical already (frozen or asleep); the pair then goes to the physics world's contacts
    /// (DAT_0070E518 +0x30 vt+0x1C), which the engine's solver finds itself between the two bodies.
    fn traffic_touch(&self, me: &Car, j: usize) -> Option<Option<usize>> {
        let o = self.car_at(j)?;
        if o.body.is_some() && o.awake {
            return None;
        }
        let a = &self.models[me.pool].physics.as_ref()?.1;
        let b = &self.models[o.pool].physics.as_ref()?.1;
        let pose = |m: Mat4| {
            let (_, r, t) = m.to_scale_rotation_translation();
            (r, t)
        };
        let pa = pose(basis(me.heading, me.position));
        let pb = pose(match o.body {
            Some(r) => Mat4::from_rotation_translation(r, o.position),
            None => basis(o.heading, o.position),
        });
        crate::traffic_body::bounds_touch(a, pa, b, pb).then_some(o.body.is_none().then_some(j))
    }

    /// FUN_00226650(car, braking): +0x154 counts the frames braking in a row up to 8 (0 when not braking) and bit 3 of
    /// +0x152 is set at 8; bits 1 / 2 follow the lane change (+0x158 = 2 / 3); while changing lanes the blink counter
    /// +0x153 adds DAT_006157C8 = (int)(dt · 750) (FUN_0021C4A0) and bit 0 toggles each time it wraps (FUN_0021DBC8).
    fn lamp_state(&mut self, i: usize, braking: bool, dt: f32) {
        let c = &mut self.cars[i];
        c.brake_frames = if braking { (c.brake_frames + 1).min(8) } else { 0 };
        let side = c.lane.filter(|l| l.changing).map(|l| if l.left { 2u8 } else { 4 });
        c.signal = (c.signal & 1) | if c.brake_frames == 8 { 8 } else { 0 } | side.unwrap_or(0);
        if side.is_some() {
            let n = c.blink as i32 + (dt * 750.0) as i32;
            c.blink = n as u8;
            if 0xFF < n {
                c.signal ^= 1;
            }
        }
    }

    /// The active cars' lamps: (model, world matrix, +0x152 bits, +0x17A tint, the tail lights' matrix: the car's or a
    /// towing car's trailer matrix +0xF8 → +0x160, None when they are not drawn) in the traffic
    /// renderer's list order, the latest started first (the glow queue's order, glow.md); the pooled and scripted cars (a `Parked` record's car has no tail lights: FUN_0022AEC8's car +0xB4 → +4 → +0x82
    /// test; tint 0 from the slot constructor FUN_002234A8).
    pub fn lamp_cars(&self) -> Vec<(usize, Mat4, u8, u8, Option<Mat4>)> {
        let pooled = self.cars.iter().filter(|c| c.active).map(|c| {
            let m = match c.body {
                Some(r) => Mat4::from_rotation_translation(r, c.position),
                None => basis(c.heading, c.position),
            };
            (c.pool, m, c.signal, c.tint, Some(c.trailer.unwrap_or(m)), c.added)
        });
        let scripted = self.scripted.iter().filter(|s| s.car.active).map(|s| {
            let m = match s.car.body {
                Some(r) => Mat4::from_rotation_translation(r, s.car.position),
                None => basis(s.car.heading, s.car.position),
            };
            (s.car.pool, m, s.car.signal, s.car.tint, (!s.parked).then(|| s.car.trailer.unwrap_or(m)), s.car.added)
        });
        let mut cars: Vec<_> = pooled.chain(scripted).collect();
        cars.sort_by_key(|&(_, _, _, _, _, added)| std::cmp::Reverse(added));
        cars.into_iter().map(|(p, m, s, t, l, _)| (p, m, s, t, l)).collect()
    }

    /// The cars the traffic renderer's pass 4 sees (FUN_0022AEC8), in its list order (`lamp_cars`): (model, world
    /// matrix, +0x152 bits, parked (the +0xB4 → +4 → +0x82 skip), position +0x64, the pool's radius +0x270, the draw
    /// distance FUN_00229C00 (as `instance_cars`), the reflections' road height). Pass 4 draws only for a car pass 1
    /// drew in this view (byte +0x15C + view clear: the caller's depth, frustum and occluder test). The road height
    /// is the lowest of the model wheels' points (+0x36C + 0xC·i, i < +0x334: x / z on the car's matrix, y 0), from
    /// 100000; a physical car (+0x148) uses only wheels whose compression (`compressions(body slot)`, wheel +0x08) is
    /// at least 0.5 from the pool's `SuspensionTravel` (+0x7C). A pool without a packed pool has no wheels here.
    pub fn reflection_cars(&self, eye: Vec3, base: f32, compressions: &dyn Fn(usize) -> Option<Vec<f32>>) -> Vec<ReflectionCar> {
        let n = self.pool_slots();
        let all = self.cars.iter().enumerate().map(|(slot, c)| (slot, c, true, base)).chain(self.scripted.iter().enumerate().map(|(k, s)| {
            let m = &self.models[s.car.pool];
            let d = if s.rec.stays_still() {
                base
            } else {
                let n = (eye - s.point).try_normalize().unwrap_or(Vec3::ZERO);
                base + m.draw_distance + ((1.0 - n.dot(s.car.heading).abs()) * (m.draw_distance + base)).min(255.0) as u8 as f32
            };
            (n + k, &s.car, !s.parked, d)
        }));
        let mut out: Vec<(u64, ReflectionCar)> = all
            .filter(|(_, c, _, _)| c.active)
            .map(|(slot, c, tail, draw)| {
                let m = &self.models[c.pool];
                let matrix = match c.body {
                    Some(r) => Mat4::from_rotation_translation(r, c.position),
                    None => basis(c.heading, c.position),
                };
                let comp = if c.body.is_some() { compressions(slot) } else { None };
                let mut ground = 100000.0f32;
                if let Some((phys, _)) = &m.physics {
                    for (i, w) in phys.wheels.iter().enumerate() {
                        if c.body.is_some() && (comp.as_ref().and_then(|v| v.get(i)).copied().unwrap_or(0.0) - phys.travel).abs() < 0.5 {
                            continue;
                        }
                        ground = ground.min(matrix.transform_point3(Vec3::new(w[0], 0.0, w[2])).y);
                    }
                }
                let r = ReflectionCar { pool: c.pool, matrix, tail: c.trailer.unwrap_or(matrix), signal: c.signal, parked: !tail, position: c.position, radius: m.radius, draw, ground_y: ground };
                (c.added, r)
            })
            .collect();
        out.sort_by_key(|&(added, _)| std::cmp::Reverse(added));
        out.into_iter().map(|(_, r)| r).collect()
    }

    /// FUN_00226730: the look-ahead point s = max(5, 0.625 v) ahead. Within the edge it is the curve point plus s along
    /// the heading; past the edge's end it is the next edge's curve point at the carried-over parameter (clamped to 1).
    /// On edges with flag 0x10 the point is on the car's copy of the edge curve (FUN_0022A848 / FUN_0022A8D0 evaluate
    /// the cubic FUN_00224FC8 copies from the edge) at t'.
    /// FUN_00225450 normalises the point − the car's position (+0xD4) in 3-D.
    fn look_direction(&self, i: usize) -> Vec3 {
        let c = &self.cars[i];
        let heading = c.heading.try_normalize().unwrap_or(Vec3::Z);
        let s = (LOOK_TIME * c.speed).max(5.0);
        let t = c.t + s / self.tangent(c.edge, c.t).length().max(1e-3);
        if t <= 1.0 {
            if self.graph.edges[c.edge as usize].flags & 0x10 == 0 {
                return heading;
            }
            let point = self.graph.edge_point(c.edge, t);
            return (point - c.position).try_normalize().unwrap_or(heading);
        }
        let Some(next) = c.next else { return heading };
        let len = self.graph.edges[c.edge as usize].length();
        let next_len = self.graph.edges[next as usize].length().max(1e-3);
        let point = self.graph.edge_point(next, ((t - 1.0) * len / next_len).min(1.0));
        (point - c.position).try_normalize().unwrap_or(heading)
    }

    fn cruise(&mut self, i: usize, dt: f32) {
        let c = &self.cars[i];
        let e = &self.graph.edges[c.edge as usize];
        let road = &self.graph.roads[e.road as usize];
        let front = self.models[c.pool].front;
        if road.kind != 1 && road.kind != 5 {
            let stop = if self.held[e.to as usize] {
                Some(e.to)
            } else {
                c.next.filter(|&n| self.graph.edges[n as usize].road == e.road && self.held[self.graph.edges[n as usize].to as usize]).map(|n| self.graph.edges[n as usize].to)
            };
            if let Some(v) = stop {
                let vp = self.graph.vertices[v as usize].position;
                let d = Vec3::new(vp.x - c.position.x, 0.0, vp.z - c.position.z).length();
                let gap = d - front - STOP_MARGIN;
                if gap > 0.0 && gap < STOP_RANGE {
                    let a = -0.5 * c.speed * c.speed / gap;
                    if a >= MAX_DECEL {
                        let c = &mut self.cars[i];
                        c.speed += a * dt;
                        if c.speed < STOP_SPEED {
                            c.speed = 0.0;
                        }
                        return;
                    }
                }
            }
        }
        // FUN_00223C80 × FUN_00223D40: the edge speeds lerped by t, ± 5 m/s per car, × SpeedCoeff.
        let speed_of = |k: u16| self.graph.edges[k as usize].unknown_04[0] as i16 as f32 * 0.1;
        let base = match c.next {
            Some(n) => (1.0 - c.t) * speed_of(c.edge) + c.t * speed_of(n),
            None => speed_of(c.edge),
        };
        let target = (base + c.offset * 10.0 - 5.0) * self.models[c.pool].speed_coeff;
        let c = &mut self.cars[i];
        if c.speed < target - 0.44704 {
            c.speed = (c.speed + ACCEL * dt).min(MAX_SPEED);
        } else if c.speed > target {
            c.speed = (c.speed + BRAKE_THRESHOLD * dt).max(0.0);
        }
    }

    fn advance(&mut self, i: usize, dt: f32) {
        if self.cars[i].speed == 0.0 {
            return;
        }
        // FUN_00225C98 during a lane change: along the transition; at its end the car lands on the lane at +0x104 plus
        // the remainder scaled by L / the lane's length.
        if let Some(mut lc) = self.cars[i].lane {
            let dist = self.cars[i].speed * dt;
            let (old_point, old_heading) = (lc.point(lc.s), self.cars[i].heading);
            let old_inv = if std::mem::take(&mut lc.hold) { 0.0 } else { 1.0 / lc.tangent(lc.s).length().max(1e-3) };
            lc.s += dist * old_inv;
            let pool = self.cars[i].pool;
            let axle = self.models[pool].axle;
            if lc.s >= 1.0 {
                let len = self.graph.edges[self.cars[i].edge as usize].length().max(1e-3);
                let c = &mut self.cars[i];
                c.t = (lc.target_t + (lc.s - 1.0) * lc.len / len).min(1.0);
                c.lane = None;
                self.pose(i);
            } else {
                // The same trailing heading as on an edge (FUN_00225C98 runs the transition's cubic +0x110 like
                // an edge's).
                let p = lc.point(lc.s);
                let unit = lc.tangent(lc.s).try_normalize().unwrap_or(old_heading);
                let l = 2.0 * axle;
                let k = (dist * old_inv * unit.dot(old_heading)).min(l - 1.0) - l;
                let dir = (p - (old_point + old_heading * k)).try_normalize().unwrap_or(unit);
                let c = &mut self.cars[i];
                c.lane = Some(lc);
                c.heading = dir;
                c.steer = steer_index(dir, unit);
                c.position = p - dir * axle;
            }
            return;
        }
        let (edge, t) = (self.cars[i].edge, self.cars[i].t);
        let dist = self.cars[i].speed * dt;
        // The previous curve point (+0xD4), heading (+0xE0) and +0x100 = 1 / |tangent| for the trailing heading.
        let old_point = self.graph.edge_point(edge, t);
        let old_heading = self.cars[i].heading;
        let old_inv = 1.0 / self.tangent(edge, t).length().max(1e-3);
        let mut nt = t + dist / self.tangent(edge, t).length().max(1e-3);
        if nt >= 1.0 {
            let Some(next) = self.cars[i].next else {
                self.remove(i);
                return;
            };
            // The remainder carries onto the next edge as (t − 1) · +0x140 / its length, +0x140 being the edge's
            // length (FUN_00224FC8).
            let rest = (nt - 1.0) * self.graph.edges[edge as usize].length();
            self.detach(i, edge);
            self.attach(i, next);
            nt = rest / self.graph.edges[next as usize].length().max(1e-3);
            let after = self.next_edge(next, self.cars[i].scripted);
            let c = &mut self.cars[i];
            c.edge = next;
            c.next = after;
            if after.is_none() {
                self.remove(i);
                return;
            }
        }
        self.cars[i].t = nt.min(1.0);
        // FUN_00225C98: the heading follows a trailing point: with Δ = dist · old +0x100 · (new unit tangent · old
        // heading) and L = 2 · pool +0x298 (once when towing, +0xF8), k = min(Δ, L − 1) − L and the heading is
        // normalise(new point − (old point + old heading · k)); the position is the point − heading · +0x298.
        let (edge, t, pool) = (self.cars[i].edge, self.cars[i].t, self.cars[i].pool);
        let point = self.graph.edge_point(edge, t);
        let tangent = self.tangent(edge, t);
        let unit = tangent.try_normalize().unwrap_or(old_heading);
        let axle = self.models[pool].axle;
        let l = 2.0 * axle;
        let k = (dist * old_inv * unit.dot(old_heading)).min(l - 1.0) - l;
        let heading = (point - (old_point + old_heading * k)).try_normalize().unwrap_or(unit);
        let c = &mut self.cars[i];
        c.heading = heading;
        c.steer = steer_index(heading, unit);
        c.position = point - heading * axle;
    }

    /// Instance transforms per model (inactive slots collapse to zero).
    /// The active cars as grid objects (type 2: traffic car vt+0x14 = 0x5BB238, radius +0x270 with half width +0x264
    /// and half length +0x268): the obstacle and its velocity (vt+0x10 FUN_0022AB50: heading +0xE0 × speed +0xEC; a car with a physics body
    /// +0x148 returns the body's).
    pub fn grid_objects(&self) -> Vec<(PlayerObstacle, Vec3)> {
        self.cars
            .iter()
            .filter(|c| c.active)
            .chain(self.scripted.iter().map(|s| &s.car).filter(|c| c.active))
            .map(|c| {
                let m = &self.models[c.pool];
                let ob = PlayerObstacle { position: c.position, forward: c.heading, half_width: m.half_width, half_length: m.half_length, radius: m.radius };
                (ob, c.heading * c.speed)
            })
            .collect()
    }

    /// [`Self::grid_objects`]' trailer box centres (FUN_00407258): for a towing car the trailer matrix (+0xF8 →
    /// +0x160) × the midpoint of the model wheels 8 / 9 (pool +0x3CC / +0x3D8) with z + 0.1; None otherwise.
    pub fn grid_trailers(&self) -> Vec<Option<Vec3>> {
        self.cars
            .iter()
            .filter(|c| c.active)
            .chain(self.scripted.iter().map(|s| &s.car).filter(|c| c.active))
            .map(|c| {
                let t = c.trailer?;
                let w = &self.models[c.pool].physics.as_ref()?.0.wheels;
                let (a, b) = (w.get(8)?, w.get(9)?);
                Some(t.transform_point3(Vec3::new((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5 + 0.1)))
            })
            .collect()
    }

    /// The signal writes (FUN_00507EC0: signal, light bits) since the last call, in order.
    pub fn take_signal_sets(&mut self) -> Vec<(usize, u8)> {
        std::mem::take(&mut self.signal_sets)
    }

    /// The signals whose props are handed back to the level (FUN_00507D58) since the last call.
    pub fn take_signal_resets(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.signal_resets)
    }

    /// The active cars' slots (stable while a car lives, as the game's object pointers) and positions.
    pub fn car_positions(&self) -> Vec<(usize, Vec3)> {
        self.cars.iter().enumerate().filter(|(_, c)| c.active).map(|(i, c)| (i, c.position)).collect()
    }

    /// The traffic draw's per-car gate and paint (FUN_0022AEC8 pass 1), for `model`'s cars in `instance_transforms`'
    /// order: (active, position +0x64, the pool's radius +0x270, the draw distance FUN_00229C00 for a camera at `eye`,
    /// the GS base colour FUN_003B8BD8 makes of `BodyColorTune`[+0x178] (R, G, B as (int)(c · 255) / 128, the PS2 unit
    /// 0x80 = 1) or None without a packed pool). FUN_00229C00 = `base` (DAT_006B7BC4) for a pool car or a scripted
    /// one that stays still (FUN_00230268); else `base` + `DrawDistance` + the byte +0xBB + view, which FUN_00229420
    /// sets just before: min(255, (1 − |n · heading +0xE0|) · (`DrawDistance` + `base`)), n the unit vector from the
    /// road point +0xD4 to the camera.
    pub fn instance_cars(&self, model: usize, eye: Vec3, base: f32) -> Vec<(bool, Vec3, f32, f32, Option<Vec3>)> {
        let m = &self.models[model];
        let paint = |c: &Car| m.paint.map(|p| (p[c.colour as usize % 8] * 255.0).floor() / 128.0);
        let pooled = (m.first_slot..m.first_slot + m.size).map(|i| &self.cars[i]).map(|c| (c.active, c.position, m.radius, base, paint(c)));
        let scripted = m.scripted.iter().map(|&k| &self.scripted[k]).map(|s| {
            let d = if s.rec.stays_still() {
                base
            } else {
                let n = (eye - s.point).try_normalize().unwrap_or(Vec3::ZERO);
                let byte = ((1.0 - n.dot(s.car.heading).abs()) * (m.draw_distance + base)).min(255.0) as u8 as f32;
                base + m.draw_distance + byte
            };
            (s.car.active, s.car.position, m.radius, d, paint(&s.car))
        });
        pooled.chain(scripted).collect()
    }

    /// The object light rig +0x1A0 of each of `model`'s cars, in `instance_cars` order: what the draw FUN_0022AEC8
    /// uploads through DAT_00615D08 before the car's model draw (0x22B7E8, refreshed by `set_rig` for a car it draws),
    /// which lights its program-15 passes (GU-125). None until the car's first rig.
    pub fn instance_rigs(&self, model: usize) -> Vec<Option<crate::lightrig::Rig>> {
        let m = &self.models[model];
        let pooled = (m.first_slot..m.first_slot + m.size).map(|i| self.cars[i].rig);
        pooled.chain(m.scripted.iter().map(|&k| self.scripted[k].car.rig)).collect()
    }

    /// The cars of `model` in `instance_cars` order, as FUN_0022AEC8 lists them for the sense of speed: (the list stamp,
    /// the position +0x64, the velocity FUN_0022AAE0).
    pub fn blur_cars(&self, model: usize) -> Vec<(u64, Vec3, Vec3)> {
        let m = &self.models[model];
        let pooled = self.cars[m.first_slot..m.first_slot + m.size].iter();
        pooled.chain(m.scripted.iter().map(|&k| &self.scripted[k].car)).map(|c| (c.added, c.position, c.heading * c.speed)).collect()
    }

    /// The nodes each car of `model` draws (its instances per car in `instance_transforms`).
    pub fn nodes_per_car(&self, model: usize) -> usize {
        self.models[model].base.len()
    }

    /// Per node of a car of `model`: the drop-shadow node (`TrafficModel::shadows`).
    pub fn shadow_nodes(&self, model: usize) -> &[bool] {
        &self.models[model].shadows
    }

    /// FUN_0022AEC8's pass 0x10 for the cars of `model`, in `instance_cars` order: a car pass 1 drew in this view
    /// (`drawn`, byte +0x15C + view clear) whose view depth +0x160 (|z| in `view`) is at most 60 m (DAT_006157D8;
    /// the switch DAT_00615821 is 1 and nothing writes it) probes the ground (`ShadowProbe::update`; `cast(from,
    /// to)`) and, while the probe hit, draws its drop-shadow node at
    /// `drop_shadow_matrix` (the model's vt+0x20 with the node mask +0x2B0, sweep 0). None: no shadow this frame.
    pub fn drop_shadows(&mut self, model: usize, view: &Mat4, drawn: &[bool], cast: &mut dyn FnMut(Vec3, Vec3) -> Option<(f32, Vec3)>) -> Vec<Option<Mat4>> {
        let n = self.pool_slots();
        let m = &self.models[model];
        let (axle, slots) = (m.axle, (m.first_slot..m.first_slot + m.size).chain(m.scripted.iter().map(|&k| n + k)).collect::<Vec<_>>());
        slots
            .into_iter()
            .enumerate()
            .map(|(k, slot)| {
                let (c, curve) = if slot < n {
                    (&mut self.cars[slot], None)
                } else {
                    let s = &mut self.scripted[slot - n];
                    (&mut s.car, Some(s.point))
                };
                if !c.active || !drawn.get(k).copied().unwrap_or(false) || view.transform_point3(c.position).z.abs() > 60.0 {
                    return None;
                }
                let matrix = match c.body {
                    Some(r) => Mat4::from_rotation_translation(r, c.position),
                    None => basis(c.heading, c.position),
                };
                // +0xD4: the curve point (a scripted car's own, a pooled car's position + heading · pool +0x298); a
                // physical car's is its position.
                let point = if c.body.is_some() { c.position } else { curve.unwrap_or(c.position + c.heading * axle) };
                let (position, physical) = (c.position, c.body.is_some());
                let (normal, y) = c.shadow.update(point, position, physical, |from, to| cast(from, to))?;
                Some(drop_shadow_matrix(matrix, normal, y))
            })
            .collect()
    }

    /// The cars' instance transforms (inactive slots collapse to zero), posed as FUN_0022AEC8's draw does when the
    /// car's view depth (+0x160, |z| in `view`) is below 75 m (DAT_006157D4): the body leans by l = speed ·
    /// sin(+0x150) clamped to ±3, i = (int)(1.25 l) & 0x7F, rows (C, −S, 0), (S, C, 0), (0, 0, 1) with S = 0.4 sin i
    /// and C = 1 − 0.4 (1 − cos i), before the car matrix; each wheel of the first half of the left (`whl_lK`, +0x338)
    /// and right (`whl_rK`, +0x34C) lists turns about x by the phase +0x14C (rows (1, 0, 0), (0, c, −s), (0, s, c)),
    /// the first of each list also about y by +0x150 (rows (c, 0, −s), (0, 1, 0), (s, 0, c); FUN_0023E810 multiplies
    /// it after the spin), before its bone. Farther cars keep the rest pose and draw with the node mask +0x2C8
    /// (0x22C484: the car matrix alone as the pose), which FUN_0021F988 builds without the `whl_lK` / `whl_rK` bones
    /// and the shadow, so their wheel nodes collapse to zero (`far_hidden_nodes`; every packed pool's +0x2C8 agrees).
    pub fn instance_transforms(&self, model: usize, view: &Mat4) -> Vec<Mat4> {
        let m = &self.models[model];
        let rows = |r0: Vec3, r1: Vec3, r2: Vec3| Mat4::from_cols(r0.extend(0.0), r1.extend(0.0), r2.extend(0.0), Vec4::W);
        (m.first_slot..m.first_slot + m.size)
            .map(|i| &self.cars[i])
            .chain(m.scripted.iter().map(|&k| &self.scripted[k].car))
            .flat_map(|c| {
                // FUN_0022AEC8: a car with a trailer is always posed as a near one (iStack_84).
                let near = c.active && (view.transform_point3(c.position).z.abs() < 75.0 || c.trailer.is_some());
                let mut world = match (c.active, c.body) {
                    (false, _) => Mat4::ZERO,
                    (true, Some(r)) => Mat4::from_rotation_translation(r, c.position),
                    (true, None) => basis(c.heading, c.position),
                };
                // The trailer bone's local matrix trailer × car⁻¹ (before the lean, which goes on the root).
                let towing = c.trailer.filter(|_| c.active).map(|t| world.inverse() * t);
                let (mut spin, mut steer) = (Mat4::IDENTITY, Mat4::IDENTITY);
                if near {
                    let lean = (c.speed * sin_cos(c.steer).0).clamp(-3.0, 3.0);
                    let (sn, cs) = sin_cos(((lean * 1.25) as i32 as u16) & 0x7F);
                    let (s, k) = (sn * 0.4, 1.0 - (1.0 - cs) * 0.4);
                    world = world * rows(Vec3::new(k, -s, 0.0), Vec3::new(s, k, 0.0), Vec3::Z);
                    let (sn, cs) = sin_cos(c.phase);
                    spin = rows(Vec3::X, Vec3::new(0.0, cs, -sn), Vec3::new(0.0, sn, cs));
                    let (sn, cs) = sin_cos(c.steer);
                    steer = rows(Vec3::new(cs, 0.0, -sn), Vec3::Y, Vec3::new(sn, 0.0, cs));
                }
                m.base.iter().zip(&m.wheels).zip(&m.trailer_nodes).zip(&m.far_hidden).map(move |(((b, w), &on_trailer), &far_hidden)| {
                    let world = match towing {
                        Some(t) if on_trailer => world * t,
                        _ => world,
                    };
                    posed_node(c.active, near, *w, far_hidden, world * *b, steer * spin, spin)
                })
            })
            .collect()
    }

    /// The pool cars as the physics bodies see them (`traffic_body`): the model matrix (the body's while physical),
    /// the velocity heading · speed (the instance's vt+0x20 FUN_0022A1F0), the steer index and speed.
    pub fn body_cars(&self) -> Vec<crate::traffic_body::CarPose> {
        self.cars
            .iter()
            .enumerate()
            .filter(|(_, c)| c.active && self.models[c.pool].physics.is_some())
            .map(|(slot, c)| crate::traffic_body::CarPose {
                slot,
                stamp: c.stamp,
                pool: c.pool,
                matrix: match c.body {
                    Some(r) => Mat4::from_rotation_translation(r, c.position),
                    None => basis(c.heading, c.position),
                },
                velocity: c.heading * c.speed,
                physical: c.body.is_some(),
                steer: c.steer,
                speed: c.speed,
                roar: c.roar,
                trailer: c.trailer,
            })
            .chain(self.scripted.iter().enumerate().filter(|(_, s)| s.car.active && self.models[s.car.pool].physics.is_some()).map(|(k, s)| {
                let c = &s.car;
                crate::traffic_body::CarPose {
                    slot: self.pool_slots() + k,
                    stamp: c.stamp,
                    pool: c.pool,
                    matrix: match c.body {
                        Some(r) => Mat4::from_rotation_translation(r, c.position),
                        None => basis(c.heading, c.position),
                    },
                    velocity: c.heading * c.speed,
                    physical: c.body.is_some(),
                    steer: c.steer,
                    speed: c.speed,
                    roar: c.roar,
                    trailer: c.trailer,
                }
            }))
            .collect()
    }

    /// Each pool's physics constants and bound, for `traffic_body::TrafficBodies`.
    pub fn body_pools(&self) -> Vec<Option<(mc3_assets::traffic::PoolPhysics, mc3_assets::bnd::Bound)>> {
        self.models.iter().map(|m| m.physics.clone()).collect()
    }

    /// Per pool: `CollideFriction` / `CollideElasticity`.
    pub fn body_pools_collide(&self) -> Vec<(f32, f32)> {
        self.models.iter().map(|m| m.physics.as_ref().map_or((0.0, 0.0), |(p, _)| p.collide)).collect()
    }

    /// The pools a race built at run time, in the order FUN_0021A510 makes them: by density row.
    pub fn runtime_pools(&self) -> Vec<usize> {
        let row = |m: &TrafficModel| self.density.vehicles.iter().position(|v| v.name.eq_ignore_ascii_case(&m.name)).unwrap_or(usize::MAX);
        let mut pools: Vec<usize> = (0..self.models.len()).filter(|&k| self.models[k].paint.is_none()).collect();
        pools.sort_by_key(|&k| row(&self.models[k]));
        pools
    }

    /// Per pool: its cars tow a trailer (pool +0x294 = 6, FUN_00224230).
    pub fn body_towing(&self) -> Vec<bool> {
        self.models.iter().map(|m| m.category == 6).collect()
    }

    /// The car in a body slot: the pool cars by slot, then the race's scripted cars (`cars.len() + k`, as
    /// `sound_cars` keys them).
    /// The pool's slot count (each model's `size`), which the body slots of the scripted cars follow; `cars.len()`
    /// grows by one while a handed-over scripted car borrows a slot.
    fn pool_slots(&self) -> usize {
        self.models.iter().map(|m| m.size).sum()
    }

    fn car_at(&self, slot: usize) -> Option<&Car> {
        let n = self.pool_slots();
        if slot < n { self.cars.get(slot) } else { self.scripted.get(slot - n).map(|s| &s.car) }
    }

    fn car_at_mut(&mut self, slot: usize) -> Option<&mut Car> {
        let n = self.pool_slots();
        if slot < n { self.cars.get_mut(slot) } else { self.scripted.get_mut(slot - n).map(|s| &mut s.car) }
    }

    /// FUN_00229C78 took a vehicle for the car in `slot`: it is physical from now on. Its set-up FUN_00217BC8 reads
    /// the velocity through FUN_00217A88, which with +0x15B set also sets the speed (`traffic_body::roar_velocity`).
    pub fn set_physical(&mut self, slot: usize, rotation: Quat) {
        if let Some(c) = self.car_at_mut(slot).filter(|c| c.active) {
            if c.roar
                && let Some(speed) = crate::traffic_body::roar_velocity(c.heading * c.speed, -c.heading).1
            {
                c.speed = speed;
            }
            c.body = Some(rotation);
            c.awake = true;
        }
    }

    /// FUN_00229988 (the impulse activation) clears +0x15B before FUN_00229C78.
    pub fn clear_roar(&mut self, slot: usize) {
        if let Some(c) = self.car_at_mut(slot) {
            c.roar = false;
        }
    }

    /// Roar's side +0xBA of the car in `slot` (0 unset).
    pub fn roar_side_of(&self, slot: usize) -> Option<i8> {
        self.car_at(slot).filter(|c| c.active).map(|c| c.side)
    }

    /// The pool category +0x294 of the car in `slot`, its speed +0xEC and whether it has a vehicle (+0x148).
    pub fn roar_view(&self, slot: usize) -> Option<(u32, f32, bool)> {
        let c = self.car_at(slot).filter(|c| c.active)?;
        Some((self.models[c.pool].category, c.speed, c.body.is_some()))
    }

    /// Roar's push on a car without a vehicle (FUN_0021C8E8 at 0x21CBAC): +0x15B = 1 and FUN_0021C7A0(player
    /// position, −z row of the car's matrix): offset = player − car position, dir = −z turned by FUN_00244F20(−π/2)
    /// (x' = z · sin θ + x · cos θ, z' = z · cos θ − x · sin θ), t = 1 when the road graph's flags (DAT_0061B170 +0x24)
    /// have bit 0, else −1; +0xBA = −1 when t < offset · dir, else 1. The caller then runs FUN_0021DC08.
    pub fn roar_side(&mut self, slot: usize, player: Vec3) {
        let t = if self.graph.flags & 1 != 0 { 1.0 } else { -1.0 };
        let Some(c) = self.car_at_mut(slot).filter(|c| c.active && c.body.is_none()) else { return };
        c.roar = true;
        let v = c.heading;
        let (sin, cos) = (-std::f32::consts::FRAC_PI_2).sin_cos();
        let dir = Vec3::new(v.z * sin + v.x * cos, v.y, v.z * cos - v.x * sin);
        c.side = if t < (player - c.position).dot(dir) { -1 } else { 1 };
    }

    /// The pool cars that a braking car's FUN_002297B8 found touching it this tick and that FUN_00229C78 is to make
    /// physical (the caller's `TrafficBodies::force`, then `set_physical`).
    pub fn take_touched(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.touched)
    }

    /// FUN_00226FD8, a physical car's tick, with its body's pose and velocity and how long it has run its wheels
    /// (vehicle +0x2B0). Returns true when the car went back to the graph (FUN_00229FC8): the caller releases the
    /// body.
    pub fn physical_tick(&mut self, r: &crate::traffic_body::Report, dt: f32) -> bool {
        if !self.car_at(r.slot).is_some_and(|c| c.active && c.body.is_some()) {
            return false;
        }
        let up_y = (r.rotation * Vec3::Y).y;
        // The trailer's instance matrix follows its body (trailer +0x160).
        if let (Some(c), Some((q, o))) = (self.car_at_mut(r.slot), r.trailer)
            && let Some(t) = &mut c.trailer
        {
            *t = Mat4::from_rotation_translation(q, o);
        }
        // The lamps: a car mid lane change keeps its indicator (+0x158 2 / 3: bits 1 / 2), the blink counter +0x153
        // toggles bit 0 when it wraps (FUN_0021DBC8), and a frozen or asleep car upright that cannot drive (+0x15A,
        // or +0x157 ≥ 0x7F) shows its hazards (|= 6).
        {
            let c = self.car_at_mut(r.slot).unwrap();
            if let Some(l) = c.lane.filter(|l| l.changing) {
                c.signal |= if l.left { 2 } else { 4 };
            }
            let n = c.blink as i32 + (dt * 750.0) as i32;
            c.blink = n as u8;
            if 0xFF < n {
                c.signal ^= 1;
            }
            if r.still && 0.7 < up_y && (c.stuck || WRECKED <= c.damage) {
                c.signal |= 6;
            }
        }
        // Asleep and upright: back to the graph.
        if r.asleep && 0.7 < up_y {
            let n = self.pool_slots();
            if r.slot < n {
                self.return_to_graph(r.slot, r.rotation, r.origin);
            } else {
                self.return_scripted(r.slot - n, r.rotation, r.origin);
            }
            return true;
        }
        let n = self.pool_slots();
        let c = if r.slot < n { &mut self.cars[r.slot] } else { &mut self.scripted[r.slot - n].car };
        c.body = Some(r.rotation);
        c.awake = !r.still;
        c.position = r.origin;
        // After 0.75 s of wheels: flag 0x8 (no wheel phase) and speed 0 (FUN_002293F8 / FUN_00229418).
        if 0.75 < r.time {
            c.speed = 0.0;
        }
        // The speed follows the body's at ±10 m/s² (0 below 1 m/s), while it is not 0.
        if c.speed != 0.0 {
            let v = r.velocity.length();
            if v < 1.0 {
                c.speed = 0.0;
            } else if c.speed < v {
                c.speed = (c.speed + dt * 10.0).min(v);
            } else if v < c.speed {
                c.speed = (c.speed - dt * 10.0).max(v);
            }
        }
        let per_metre = self.models[c.pool].wheel_phase;
        if c.speed == 0.0 || 0.75 < r.time {
            c.phase = 0;
        } else {
            c.phase = c.phase.wrapping_add((c.speed * dt * per_metre) as i32 as u16) & 0x7F;
            if up_y < 0.0 {
                c.speed = (c.speed - dt * 0.3).max(0.0);
            }
        }
        // The steer index from the time physical: t · 0.5235 to 0.75 s, then back at 0.43625 rad/s; with +0xBA clear
        // (no Roar side), negated when the graph's +0x24 (chunk 0x4108) has bit 0 set (Atlanta, Detroit, San Diego;
        // Tokyo's is clear), plus 0.75 · the turn from the heading the car had (+0xE0) to the body's −z; within ±π/4.
        // With Roar's side +0xBA set the base is −base · side and nothing more (0x227434..0x227468: the delay slot's
        // negation runs on both paths).
        let t = r.time;
        let base = if t <= 0.75 { t * 0.5235 } else { 0.5235 - (t - 0.75) * 0.43625 };
        let z = r.rotation * Vec3::Z;
        let angle = if c.side != 0 {
            -base * f32::from(c.side)
        } else {
            let base = if self.graph.flags & 1 != 0 { -base } else { base };
            base + (c.heading.z * z.x - c.heading.x * z.z) * 0.75
        };
        let angle = angle.clamp(-std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_4);
        c.steer = ((angle * 20.371832) as i32 as u16) & 0x7F;
        // +0x156 → FUN_00229018: each window of the model's `.mcambientwindow` sprays glass (emitter DAT_00615834,
        // `ambientWindowGlass`) through FUN_001F49A8 with the window's world matrix (window × car, FUN_0023E2B8):
        // clamp(int(w · h · DAT_00615858 (46) · DAT_0061585C (0.4) · +0x156 / 255), 1, 50) particles, PositionVar
        // (w, h, 0) and the ptx Velocity set so that it is the graph velocity + 1 up in the world; then the level
        // falls by int(DAT_00618E20 · 50 · 30) = 25.
        if c.glass != 0 {
            let k = 46.0f32 * 0.4 * (f32::from(c.glass) / 255.0);
            for w in &self.models[c.pool].windows {
                let local = crate::camfx::euler_rows(w.rot);
                self.glass.push(GlassBurst {
                    rows: local.map(|row| r.rotation * row),
                    position: r.origin + r.rotation * w.pos,
                    size: Vec2::new(w.width, w.height),
                    velocity: c.heading * c.speed + Vec3::Y,
                    count: ((w.width * w.height * k) as i32).clamp(1, 50) as usize,
                });
            }
            c.glass = c.glass.saturating_sub(25);
        }
        // +0x155 → FUN_00228758: int(+0x155 / 255 · 25 · DAT_00618E20 · 30) chunks (mask 7, life 1.5) from the
        // matrix position + up × 0.75 at the graph velocity (FUN_0022AAE0) × 1.5 + 6 up, spread (8, 6, 8), and as
        // many sparks (FUN_001D4ED0, emitted by the caller from the same burst); then −int(DAT_00618E20 · 15 · 30) = 7.
        if c.burst != 0 {
            let count = (f32::from(c.burst) / 255.0 * 25.0 * (1.0 / 60.0 * 30.0)) as i32;
            let up = r.rotation * Vec3::Y;
            self.bursts.push(Burst {
                position: r.origin + up * 0.75,
                velocity: c.heading * c.speed * 1.5 + Vec3::new(0.0, 6.0, 0.0),
                count: count.max(0) as usize,
            });
            c.burst = c.burst.saturating_sub(7);
        }
        false
    }

    /// FUN_00229FC8: the car leaves its vehicle at the body's pose, speed 0, heading −z, its curve point the origin +
    /// heading · pool +0x298. Moved more than 6.5 m since the last tick, or turned round (new heading · old < −0.45):
    /// it cannot drive (+0x15A, FUN_0022A828). Else FUN_0022A278: the edge nearest the point in its routing cell
    /// (FUN_005053A0 = FUN_005051A0, radius DAT_00615824 = 6, height tolerance 1), joined by FUN_0022A338 as a
    /// handed-over scripted car is (`hand_over`): off the old edge, onto the new one with a transition to its end
    /// vertex at the edge's speed; no edge, or no next edge, and it cannot drive.
    /// FUN_00229FC8 for a race's scripted car. One handed over to the road (+0xD0 = 0) returns as a pool car does
    /// (`return_to_graph`, in a borrowed slot past the pool cars as its road tick borrows one). A path car (+0xD0 = 1)
    /// takes the same pose (speed 0, heading −z, the curve point the origin + heading · pool +0x298); moved more than
    /// 6.5 m from its old curve point, or turned round, it is refused (FUN_0022A828: +0xEC = 0, +0x15A = 1), which its
    /// path drive ignores (FUN_0022E8F0 drives a +0xD0 = 1 car either way) until the hand-over decides afresh; it does
    /// not run FUN_0022A278.
    fn return_scripted(&mut self, k: usize, rotation: Quat, origin: Vec3) {
        let axle = self.models[self.scripted[k].car.pool].axle;
        if self.scripted[k].road {
            let mut car = self.scripted[k].car.clone();
            self.scripted[k].car.active = false;
            car.active = true;
            self.cars.push(car);
            let i = self.cars.len() - 1;
            self.return_to_graph(i, rotation, origin);
            let car = self.cars.pop().unwrap();
            let s = &mut self.scripted[k];
            s.refused |= car.stuck;
            s.point = car.position + car.heading * axle;
            s.car = car;
            return;
        }
        let s = &mut self.scripted[k];
        let old = s.car.heading;
        let heading = -(rotation * Vec3::Z);
        let moved = (origin - s.point).length_squared();
        s.car.body = None;
        s.car.speed = 0.0;
        s.car.heading = heading;
        s.car.position = origin;
        s.point = origin + heading * axle;
        if 42.25 < moved || 0.45 < (rotation * Vec3::Z).dot(old) {
            s.refused = true;
        }
    }

    fn return_to_graph(&mut self, slot: usize, rotation: Quat, origin: Vec3) {
        let pool = self.cars[slot].pool;
        let axle = self.models[pool].axle;
        let old = self.cars[slot].heading;
        // A lane change it started while physical (+0x158 = 2 / 3, with its landing +0x104): the return keeps it.
        let pending = self.cars[slot].lane.filter(|l| l.changing);
        let moved = origin.distance_squared(self.cars[slot].position);
        let heading = -(rotation * Vec3::Z);
        let point = origin + heading * axle;
        {
            let c = &mut self.cars[slot];
            c.body = None;
            c.speed = 0.0;
            c.heading = heading;
            c.position = origin;
            c.lane = pending;
        }
        if 42.25 < moved {
            self.cars[slot].stuck = true;
        }
        if 0.45 < (rotation * Vec3::Z).dot(old) {
            self.cars[slot].stuck = true;
            return;
        }
        // FUN_0022A278 does nothing more for a wrecked car (+0x157 ≥ 0x7F): it stands where it stopped.
        if WRECKED <= self.cars[slot].damage {
            return;
        }
        let Some(edge) = self.graph.nearest_edge_in_cell(point, 6.0, 1.0) else {
            self.cars[slot].stuck = true;
            return;
        };
        let old_edge = self.cars[slot].edge;
        self.detach(slot, old_edge);
        self.cars[slot].edge = edge;
        let Some(next) = self.next_edge(edge, false) else {
            // FUN_0022A338 leaves the car on the new edge without attaching it (its removal detaches it once more,
            // the edge's count clamped at 0, as the game's).
            self.cars[slot].stuck = true;
            return;
        };
        self.attach(slot, edge);
        let e = edge as usize;
        let v = &self.graph.vertices[self.graph.edges[e].to as usize];
        // The edge's speed for an undamaged car, else 0 (FUN_0022A338).
        let speed = if self.cars[slot].damage == 0 { self.graph.edges[e].unknown_04[0] as i16 as f32 * 0.1 } else { 0.0 };
        let mut lc = LaneChange::hermite(point, heading, v.position, v.tangent);
        lc.target_t = 1.0;
        lc.hold = true;
        // With a change pending, the advance's end of this curve is the change's landing (FUN_00225C98 with +0x158 =
        // 2 / 3): onto the new edge at the change's +0x104 plus the remainder, not on to the next edge.
        if let Some(p) = pending {
            lc.changing = true;
            lc.left = p.left;
            lc.target_t = p.target_t;
        }
        let c = &mut self.cars[slot];
        c.lane = Some(lc);
        c.next = Some(next);
        c.t = 1.0;
        c.speed = speed;
        if c.stuck {
            c.roar = false;
        }
        c.stuck = false;
        log::debug!("traffic car {slot} back on edge {edge} at {:.1} m/s", speed);
    }

    /// The contact callback FUN_00227FC8 for a pair of the car in `slot` with summed impulse `j` (N·s); `agro` when
    /// the other body is a player in Agro's active state (player +0x11C = 1, +0x118 = 3), which also makes a static
    /// car physical first (the caller, FUN_0021DC08). A strike needs the damage byte not negative (`strikable`).
    /// `knocked` when the other body is a traffic car whose damage byte is negative (an Agro-struck car, `struck`).
    /// Only a physical car (or a struck one) takes damage: past 1000 N·s (or struck) the band's bits (FUN_00229310),
    /// else bit 0. Past 3000 N·s the first of the car's parts still on comes off (FUN_00228B90, the slots in order),
    /// and a knocked car not yet struck and without parts gets them (FUN_00228E00), as does a struck one (FUN_00229310
    /// with bits 0x80). Elsewhere (`traffic_body.rs`): the 18-wheeler's scaling against type-11 objects; the impact voice, the
    /// chunks and the glass are the caller's. Returns true when the hit reached the impact voice and the damage bands
    /// (past 1000 N·s or struck), which bind the car to a sound slot (FUN_00216AD8 / FUN_00216BE0).
    pub fn contact(&mut self, slot: usize, j: f32, agro: bool, knocked: bool) -> bool {
        let Some(c) = self.car_at(slot).filter(|c| c.active) else { return false };
        let agro = agro && c.damage < 0x80;
        if c.body.is_none() && !agro {
            return false;
        }
        if 1000.0 < j || agro {
            if 3000.0 < j {
                let c = self.car_at(slot).expect("active");
                let car = match c.body {
                    Some(r) => Mat4::from_rotation_translation(r, c.position),
                    None => basis(c.heading, c.position),
                };
                let (parts, chunks) = (c.parts, self.models[c.pool].chunks.iter().map(|c| c.0).collect::<Vec<_>>());
                for rec in parts.into_iter().flatten() {
                    let rec = rec as usize;
                    let local = chunks.get(self.parts.records[rec].chunk).copied().unwrap_or(Mat4::IDENTITY);
                    if self.parts.detach(rec, slot, local, car) {
                        break;
                    }
                }
                let c = self.car_at(slot).expect("active");
                if knocked && c.damage < 0x80 && c.parts[0].is_none() {
                    self.attach_parts(slot);
                }
            }
            let c = self.car_at_mut(slot).expect("active");
            let bits = damage_band(j, agro);
            let before = c.damage;
            c.damage = damage_bits(c.damage, bits);
            // FUN_00228730: the first time bit 0x10 is set, the smoke starts.
            if before & 0x10 == 0 && c.damage & 0x10 != 0 {
                c.glass = 0xFF;
            }
            // An Agro strike (bits exactly 0x80): the parts are given (FUN_00228E00) and the burst starts.
            if bits == 0x80 {
                c.burst = 0xFF;
                self.attach_parts(slot);
            }
            true
        } else {
            self.car_at_mut(slot).expect("active").damage |= 1;
            false
        }
    }

    /// FUN_00228E00 for the car in `slot`: a ring record per chunk of its model.
    fn attach_parts(&mut self, slot: usize) {
        let n = self.pool_slots();
        let (car, parts) = if slot < n { (&mut self.cars[slot], &mut self.parts) } else { (&mut self.scripted[slot - n].car, &mut self.parts) };
        let chunks: Vec<Mat4> = self.models[car.pool].chunks.iter().map(|c| c.0).collect();
        parts.attach(slot, &mut car.parts, &chunks);
    }

    /// Whether the car in `slot` has a vehicle (+0x148, physical).
    pub fn is_physical(&self, slot: usize) -> bool {
        self.car_at(slot).is_some_and(|c| c.active && c.body.is_some())
    }

    /// Whether the car in `slot` was struck by Agro (its damage byte +0x157 negative): another car touching it is
    /// knocked (FUN_00227FC8's type-6 test).
    pub fn struck(&self, slot: usize) -> bool {
        self.car_at(slot).is_some_and(|c| c.active && c.damage >= 0x80)
    }

    /// The loose parts FUN_0022AEC8 draws after each car's body (0x22C4B0..): per chunk i of an active car with a
    /// record, the record's matrix (× the car matrix +0x40 while attached), the chunk's model (`MODELS`
    /// [`_mdlidx`]) and the GS base colour: `BodyColorTune`[+0x178] × 0.8 × 255 (bytes) with alpha 0x80, or the
    /// forced `m_chunkColor` × 255 with alpha ((a · 255) + 1) >> 1, in PS2 units (/ 128). The gate: an attached part
    /// is drawn with its car (its record's view byte is the car's), a thrown one by its own sphere (the matrix's
    /// position, radius 2) against the car's draw distance FUN_00229C00 (`instance_cars`' for a camera at `eye`).
    pub fn part_draws(&self, eye: Vec3, base: f32) -> Vec<PartDraw> {
        let mut out = Vec::new();
        for (mi, m) in self.models.iter().enumerate() {
            if m.chunks.is_empty() {
                continue;
            }
            let gates = self.instance_cars(mi, eye, base);
            let cars = (m.first_slot..m.first_slot + m.size).map(|i| &self.cars[i]).chain(m.scripted.iter().map(|&k| &self.scripted[k].car));
            for (c, (active, p, r, d, _)) in cars.zip(gates) {
                if !active {
                    continue;
                }
                let car = match c.body {
                    Some(q) => Mat4::from_rotation_translation(q, c.position),
                    None => basis(c.heading, c.position),
                };
                let colour = match &m.bit_colours {
                    Some(b) if m.chunk_forced => {
                        let f = b[0];
                        let byte = |x: f32| ((x * 255.0) as i32 & 0xFF) as f32;
                        Vec4::new(byte(f.x), byte(f.y), byte(f.z), ((byte(f.w) as i32 + 1) >> 1) as f32) / 128.0
                    }
                    _ => {
                        let body = m.paint.map(|p| p[c.colour as usize % 8]).unwrap_or(Vec3::ONE);
                        let byte = |x: f32| ((x * 0.8 * 255.0) as i32 & 0xFF) as f32 / 128.0;
                        Vec4::new(byte(body.x), byte(body.y), byte(body.z), 1.0)
                    }
                };
                let rig = c.rig.unwrap_or(crate::lightrig::Rig::RESET);
                for (i, chunk) in m.chunks.iter().enumerate() {
                    let Some(rec) = c.parts.get(i).copied().flatten() else { continue };
                    let rec = self.parts.records[rec as usize];
                    let (matrix, centre, radius) = if rec.detached { (rec.matrix, rec.matrix.w_axis.truncate(), 2.0) } else { (car * rec.matrix, p, r) };
                    out.push(PartDraw { model: crate::traffic_parts::MODELS[chunk.1.min(3)], matrix, colour, rig, centre, radius, distance: d, added: c.added });
                }
            }
        }
        out
    }

    /// Whether an Agro player's contact strikes the car in `slot`: FUN_00227FC8 sets the strike flag only while the
    /// damage byte +0x157 is not negative (an earlier strike leaves it at 0x90).
    pub fn strikable(&self, slot: usize) -> bool {
        self.car_at(slot).is_some_and(|c| c.active && c.damage < 0x80)
    }

    /// Whether the car in `slot` is undamaged (+0x157 == 0): FUN_00227FC8 counts the statistic `gHTR` for a local
    /// player's contact with such a car (0x228110).
    pub fn untouched(&self, slot: usize) -> bool {
        self.car_at(slot).is_some_and(|c| c.active && c.damage == 0)
    }

    /// The bursts the struck cars threw this tick (FUN_00228758), for the body chunks.
    pub fn take_bursts(&mut self) -> Vec<Burst> {
        std::mem::take(&mut self.bursts)
    }

    /// A car's contact body-bit colour (FUN_00227FC8): the body or forced chunk colour, each channel × the car's
    /// clamp01(0.75 · (its rig's three colours) + the ambient).
    pub fn bit_colour(&self, slot: usize) -> Option<Vec4> {
        let c = self.car_at(slot)?;
        let colour = self.models[c.pool].bit_colours.map(|b| b[c.colour as usize % 8])?;
        let rig = c.rig.unwrap_or(crate::lightrig::Rig::RESET);
        let scale = ((rig.colors[0] + rig.colors[1] + rig.colors[2]) * 0.75 + rig.ambient).clamp(Vec3::ZERO, Vec3::ONE);
        Some((colour.truncate() * scale).extend(colour.w))
    }

    /// The cars the draw FUN_0022AEC8 culls for the rig (the gate at 0x22B778..0x22B7D0: the car's own view byte, or
    /// any of its four records'): (slot, the draw distance FUN_00229C00, the spheres of which one must show: the
    /// position +0x64 with the pool's radius +0x270, then each thrown part's, radius 2; an attached part's byte is
    /// the car's).
    pub fn rig_cars(&self, eye: Vec3, base: f32) -> Vec<(usize, f32, Vec<(Vec3, f32)>)> {
        let n = self.pool_slots();
        let mut out = Vec::new();
        for (mi, m) in self.models.iter().enumerate() {
            let slots = (m.first_slot..m.first_slot + m.size).chain(m.scripted.iter().map(|&k| n + k));
            for (slot, (active, p, r, d, _)) in slots.zip(self.instance_cars(mi, eye, base)) {
                let Some(c) = self.car_at(slot).filter(|_| active) else { continue };
                let thrown = c.parts.iter().flatten().map(|&k| &self.parts.records[k as usize]).filter(|r| r.detached);
                out.push((slot, d, std::iter::once((p, r)).chain(thrown.map(|r| (r.matrix.w_axis.truncate(), 2.0))).collect()));
            }
        }
        out
    }

    /// The draw's rig refresh (0x22B7E8) for a car it drew.
    pub fn set_rig(&mut self, slot: usize, rig: crate::lightrig::Rig) {
        let n = self.pool_slots();
        let car = if slot < n { self.cars.get_mut(slot) } else { self.scripted.get_mut(slot - n).map(|s| &mut s.car) };
        if let Some(c) = car {
            c.rig = Some(rig);
        }
    }

    /// The window-glass sprays queued by the physical ticks (FUN_00229018).
    pub fn take_glass(&mut self) -> Vec<GlassBurst> {
        std::mem::take(&mut self.glass)
    }

    /// FUN_0022AAE0 for the car in `slot`: heading +0xE0 × speed +0xEC.
    pub fn graph_velocity(&self, slot: usize) -> Option<Vec3> {
        self.car_at(slot).map(|c| c.heading * c.speed)
    }

    /// The velocity a hit's body chunks start from (FUN_0022AAE0: heading +0xE0 × speed +0xEC), for a car the contact
    /// callback handles (active, and physical or struck by Agro); None otherwise.
    pub fn hit_velocity(&self, slot: usize, agro: bool) -> Option<Vec3> {
        let c = self.car_at(slot).filter(|c| c.active)?;
        (c.body.is_some() || agro).then(|| c.heading * c.speed)
    }

    /// The cars as the traffic sound slots see them (`traffic_sound`): the pool's cars by slot (inactive ones too: a
    /// slot keeps the car object), then the scripted cars. `skid` is left for the caller (the bodies).
    pub fn sound_cars(&self) -> Vec<crate::traffic_sound::CarIn> {
        let n = self.cars.len();
        let one = |key: usize, c: &Car, wrecked: bool, parked: bool| {
            let m = self.models.get(c.pool);
            let z = match c.body {
                Some(r) => r * Vec3::Z,
                None => basis(c.heading, c.position).z_axis.truncate(),
            };
            crate::traffic_sound::CarIn {
                key,
                pool: c.pool,
                active: c.active,
                position: c.position,
                z_row: z,
                speed: c.speed,
                velocity: c.heading * c.speed,
                half_width: m.map_or(0.0, |m| m.half_width),
                half_length: m.map_or(0.0, |m| m.half_length),
                wrecked: wrecked || WRECKED <= c.damage,
                stuck: c.stuck,
                parked,
                siren: false,
                skid: None,
            }
        };
        let pooled = self.cars.iter().enumerate().map(|(i, c)| one(i, c, false, false));
        let scripted = self.scripted.iter().enumerate().map(|(i, s)| crate::traffic_sound::CarIn {
            siren: !s.parked && self.models.get(s.car.pool).is_some_and(|m| m.siren),
            ..one(n + i, &s.car, s.wrecked, s.parked)
        });
        pooled.chain(scripted).collect()
    }

    /// Each pool's voices, for `traffic_sound`.
    pub fn sound_pools(&self) -> Vec<Option<mc3_assets::traffic::PoolSounds>> {
        self.models.iter().map(|m| m.sounds.clone()).collect()
    }

    pub fn active_cars(&self) -> usize {
        self.active_count()
    }
}

/// The posed wheels of a traffic model (FUN_0021F988): the `.type` file's `bonetag` block names the bones `whl_lK` /
/// `whl_rK` (K = 0..4, left list +0x338 and right list +0x34C in K order; +0x334 counts both), and its `lodgroup`
/// lines (`high n mesh bone …`) bind each mesh to a bone. The draw (FUN_0022AEC8) poses the first +0x334 / 2 entries
/// of each list, the first of each steered. Per instance name (the mesh file at the end of the path): Some(steered)
/// for a posed wheel.
fn wheel_roles<'a>(type_text: &str, names: impl Iterator<Item = &'a str>) -> Vec<Option<bool>> {
    let (mesh_bone, tags) = type_bindings(type_text);
    let list = |side: char| -> Vec<i64> {
        (0..5).filter_map(|k| tags.iter().find(|(t, _)| *t == format!("whl_{side}{k}")).map(|&(_, b)| b)).collect()
    };
    let (left, right) = (list('l'), list('r'));
    let half = (left.len() + right.len()) / 2;
    names
        .map(|n| {
            let file = n.rsplit('/').next().unwrap_or(n).to_ascii_lowercase();
            let bone = mesh_bone.iter().find(|(m, _)| *m == file)?.1;
            [&left, &right].iter().find_map(|l| l.iter().take(half).position(|&b| b == bone)).map(|i| i == 0)
        })
        .collect()
}

/// A `.type` file's mesh → bone bindings (`lodgroup` lines `high n mesh bone …`, mesh names lower-cased) and its
/// `bonetag` block (tag → bone).
/// FUN_00223810's test of a run-time pool: police lights (FUN_0021F988's `glow_coplight0..3`), but not the flatbed's nor
/// the lifeguard truck's.
fn takes_siren(name: &str, type_text: &str) -> bool {
    let tags = type_bindings(type_text).1;
    (0..4).any(|k| tags.iter().any(|(t, _)| *t == format!("glow_coplight{k}"))) && !name.contains("va_flat") && !name.contains("va_life")
}

fn type_bindings(type_text: &str) -> (Vec<(String, i64)>, Vec<(String, i64)>) {
    let mut mesh_bone: Vec<(String, i64)> = Vec::new();
    let mut tags: Vec<(String, i64)> = Vec::new();
    let mut in_tags = false;
    for line in type_text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.first().copied() {
            Some("bonetag") => in_tags = true,
            Some("}") => in_tags = false,
            Some("high" | "med" | "low" | "vlow") => {
                if let Some(n) = w.get(1).and_then(|n| n.parse::<usize>().ok()) {
                    for k in 0..n {
                        if let (Some(m), Some(b)) = (w.get(2 + 2 * k), w.get(3 + 2 * k).and_then(|b| b.parse().ok())) {
                            mesh_bone.push((m.to_ascii_lowercase(), b));
                        }
                    }
                }
            }
            Some(t) if in_tags => {
                if let Some(b) = w.get(1).and_then(|b| b.parse().ok()) {
                    tags.push((t.to_owned(), b));
                }
            }
            _ => {}
        }
    }
    (mesh_bone, tags)
}

/// FUN_0021B1C8 (from the record parse FUN_003D06B8) → FUN_00230C60 on the density list (manager +0x38, rows of
/// 0x68: +0x00 the pool size, +0x04 the name; +0x18 / +0x1C the rows before the `Large` / `Small` markers,
/// FUN_00231688): with neither integer set the row named exactly so (FUN_002309E0, strcmp); with the first a row
/// drawn from [Large, Small) (FUN_00230B10; Small < 0 → the row count), with the second from [Small, count)
/// (FUN_00230BC0), with both from [Large, count) (FUN_00230A70), each draw one step of the shared seed
/// DAT_006D5550 ((x >> 16) & 0x7FFF) % the range's size; the chosen row's name replaces the record's (strcpy).
/// No row (or an empty range, a division trap in the game) keeps the name.
fn registered_vehicle(d: &Density, name: &str, register: [bool; 2], rand: &mut Lcg) -> String {
    let n = d.vehicles.len() as i64;
    let (large, small) = (d.large_start as i64, d.small_start as i64);
    let mut draw = |lo: i64, hi: i64| (hi > lo).then(|| rand.next() as i64 % (hi - lo) + lo);
    let row = match register {
        [false, false] => d.vehicles.iter().position(|v| v.name == name).map(|i| i as i64),
        [true, false] => draw(large, small),
        [false, true] => draw(small, n),
        [true, true] => draw(large, n),
    };
    row.filter(|&r| (0..n).contains(&r)).map_or_else(|| name.to_owned(), |r| d.vehicles[r as usize].name.clone())
}

/// A bone's model-space position in a `.skel` file, for the bone numbered `index` (`bone<index> <name> {`, the
/// numbering the `.type` file's `bonetag` and `lodgroup` lines use): the sum of the `offset` lines of the bone and its
/// parents (the traffic skeletons' eulers are 0 along these chains).
fn bone_subtree(text: &str, index: i64) -> Vec<i64> {
    let head = format!("bone{index}");
    let mut stack: Vec<bool> = Vec::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(h) = l.strip_suffix('{') {
            let h = h.split_whitespace().next().unwrap_or("");
            let inside = h == head || stack.last().copied().unwrap_or(false);
            if inside && let Some(n) = h.strip_prefix("bone").and_then(|n| n.parse().ok()) {
                out.push(n);
            }
            stack.push(inside);
        } else if l == "}" {
            stack.pop();
        }
    }
    out
}

/// The instances bound to the `trailer` bonetag's bone or a bone under it in the `.skel` (FUN_0022AEC8 sets that
/// bone's local matrix to trailer × car⁻¹, so its subtree follows the trailer).
fn trailer_nodes<'a>(type_text: &str, skel_text: &str, names: impl Iterator<Item = &'a str>) -> Vec<bool> {
    let (mesh_bone, tags) = type_bindings(type_text);
    let bones = tags.iter().find(|(t, _)| t == "trailer").map(|&(_, b)| bone_subtree(skel_text, b)).unwrap_or_default();
    names
        .map(|n| {
            let file = n.rsplit('/').next().unwrap_or(n).to_ascii_lowercase();
            mesh_bone.iter().find(|(m, _)| *m == file).is_some_and(|(_, b)| bones.contains(b))
        })
        .collect()
}

fn bone_offset_at(text: &str, index: i64) -> Option<Vec3> {
    let head = format!("bone{index}");
    bone_offset_where(text, |h, _| h == head)
}

fn bone_offset_where(text: &str, found: impl Fn(&str, &str) -> bool) -> Option<Vec3> {
    let mut stack: Vec<(String, String, Vec3)> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(head) = l.strip_suffix('{') {
            let mut w = head.split_whitespace();
            let (h, bone) = (w.next().unwrap_or("").to_owned(), w.next().unwrap_or("").to_owned());
            stack.push((h, bone, Vec3::ZERO));
        } else if l == "}" {
            stack.pop();
        } else if let Some(rest) = l.strip_prefix("offset") {
            let v: Vec<f32> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if let (Some(top), [x, y, z, ..]) = (stack.last_mut(), v.as_slice()) {
                top.2 = Vec3::new(*x, *y, *z);
            }
            if stack.last().is_some_and(|(h, b, _)| found(h, b)) {
                return Some(stack.iter().map(|(_, _, o)| *o).sum());
            }
        }
    }
    None
}

/// FUN_0021F988's wheels (pool +0x334 / +0x36C..): the bone tags `whl_l%d` / `whl_r%d` (0x6401F8 / 0x640200, K =
/// 0..4, looked up by FUN_0021F888 in the `.type` file's `bonetag` block) give the left list (+0x338) and the right
/// list (+0x34C); their bones' positions go to +0x36C + 0x18·k (left) and +0x378 + 0x18·k (right), so the wheels run
/// L0, R0, L1, R1, … The bone matrix's translation is the bone's offset from its parent; every traffic skeleton's
/// wheel parents sit at the origin, so it is the chain's sum here.
fn tag_wheels(type_text: &str, skel_text: &str) -> Vec<[f32; 3]> {
    let (_, tags) = type_bindings(type_text);
    let at = |name: String| tags.iter().find(|(t, _)| *t == name).and_then(|&(_, b)| bone_offset_at(skel_text, b));
    let mut out = Vec::new();
    for k in 0..5 {
        for side in ['l', 'r'] {
            if let Some(o) = at(format!("whl_{side}{k}")) {
                out.push(o.to_array());
            }
        }
    }
    out
}

/// FUN_004DA038(DAT_00619EE0, …, the model's bound, `<name>_BOUND`, 1, 1) for a run-time pool: the archetype file
/// `tune/phys/<name>_bound.phys` when there is one (FUN_004D8748), else kind 1 from the bound (FUN_004DA3B0): a box's
/// mass x · y · z · 0.15 · 1000 (FUN_003A7B70) and inertia m / 12 · (y² + z², x² + z², x² + y²) (FUN_003A7B90). The
/// gravity factor is the constructor's DAT_00619EE4 (2) unless the file gives one. Every traffic model without a file
/// has a box bound; other shapes without a file are not traced (None).
/// With the archetype's `TypeFlags` (default 1, DAT_00619ED4, which the archetype constructor FUN_004D8A70 copies to +0x10).
fn pool_archetype(assets: &Path, name: &str, bound: &mc3_assets::bnd::Bound) -> Option<(f32, [f32; 3], f32, u32)> {
    let file = assets.join("tune").join("phys").join(format!("{}_bound.phys", name.to_ascii_lowercase()));
    if let Ok(text) = mc3_assets::overlay::read_to_string(&file) {
        let a = mc3_assets::phys::parse(&text).ok()?;
        let mc3_assets::phys::Mass::Given(mass) = a.mass else { return None };
        let inertia = a.inertia.resolve(mass)?;
        return Some((mass, inertia.to_array(), a.gravity_factor.unwrap_or(crate::traffic_parts::GRAVITY), a.type_flags.unwrap_or(1)));
    }
    match bound.shape {
        mc3_assets::bnd::Shape::Box { size } => {
            let mass = size.x * size.y * size.z * crate::traffic_parts::DENSITY * 1000.0;
            let i = mass / 12.0 * Vec3::new(size.y * size.y + size.z * size.z, size.x * size.x + size.z * size.z, size.x * size.x + size.y * size.y);
            Some((mass, i.to_array(), crate::traffic_parts::GRAVITY, 1))
        }
        _ => None,
    }
}

/// FUN_0023D898: do two x-z rectangles overlap? Each is (centre, forward, half extent along forward, half extent
/// across); the game tests corners of each inside the other and the edges against each other, which equals a
/// separating-axis test. It halves the sizes it is given, so the callers' half extents become quarter sizes.
#[allow(clippy::too_many_arguments)]
pub fn boxes_overlap(pa: Vec3, fa: Vec3, la: f32, wa: f32, pb: Vec3, fb: Vec3, lb: f32, wb: f32) -> bool {
    let fa = glam::Vec2::new(fa.x, fa.z).try_normalize().unwrap_or(glam::Vec2::Y);
    let fb = glam::Vec2::new(fb.x, fb.z).try_normalize().unwrap_or(glam::Vec2::Y);
    let (sa, sb) = (fa.perp(), fb.perp());
    let d = glam::Vec2::new(pb.x - pa.x, pb.z - pa.z);
    let axes = [fa, sa, fb, sb];
    axes.iter().all(|&ax| {
        let ra = la * fa.dot(ax).abs() + wa * sa.dot(ax).abs();
        let rb = lb * fb.dot(ax).abs() + wb * sb.dot(ax).abs();
        d.dot(ax).abs() <= ra + rb
    })
}

/// FUN_002410D8 (as the trains): z axis = −`dir`, x horizontal, y = z × x.
/// +0x157 from which a traffic car is wrecked (FUN_0022E8F0 / FUN_0022A278 / FUN_0022A338 test < 0x7F).
const WRECKED: u8 = 0x7F;

/// FUN_00227FC8's damage band for a pair impulse past 1000 N·s.
fn damage_band(j: f32, agro: bool) -> u8 {
    if agro {
        0x80
    } else if 40000.0 < j {
        0x7F
    } else if 30000.0 < j {
        0x40
    } else if 20000.0 < j {
        0x20
    } else if 10000.0 < j {
        0x10
    } else if 5000.0 < j {
        8
    } else if 3000.0 < j {
        2
    } else {
        4
    }
}

/// FUN_00229310: the bits or-ed in, held at 0x80 when the sum passes it, and 0x10 added from 0x10 up (FUN_00228730).
fn damage_bits(old: u8, bits: u8) -> u8 {
    let mut d = old | bits;
    if 0x80 < d {
        d = 0x80;
    }
    if 0x10 <= d {
        d |= 0x10;
    }
    d
}

/// DAT_006B7790 (FUN_002233A0): 128 (sin, cos) pairs of i · π / 64.
fn sin_cos(i: u16) -> (f32, f32) {
    (f32::from(i & 0x7F) * (std::f32::consts::PI / 64.0)).sin_cos()
}

/// The wheel steer index +0x150 (FUN_00225C98 / FUN_002261F0): the y of new heading × unit tangent (or old heading),
/// clamped to ±π/4, × 20.371832 (128 / 2π), truncated, & 0x7F.
fn steer_index(heading: Vec3, toward: Vec3) -> u16 {
    let a = (heading.z * toward.x - heading.x * toward.z).clamp(-std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_4);
    ((a * 20.371832) as i32 as u16) & 0x7F
}

/// FUN_00226C80's wheel phase +0x14C: 0 at rest, else + (int)(speed · dt · pool +0x278), & 0x7F (flag 0x8 of +0x152,
/// which also zeroes it, is always clear there: the step starts with +0x152 &= 1).
fn wheel_phase(phase: u16, speed: f32, dt: f32, per_metre: f32) -> u16 {
    if speed == 0.0 { 0 } else { phase.wrapping_add((speed * dt * per_metre) as i32 as u16) & 0x7F }
}

/// A traffic car's drop-shadow probe, kept from draw to draw (FUN_0022AEC8 pass 0x10): the curve point it last cast
/// from (+0x180..+0x188), the hit flag (+0x17B), the recast flag (+0x17C), the ground normal (+0x18C..+0x194) and the
/// ground height (+0x19C). The constructor and the manager reset (FUN_00223810) set +0x17C = 1 and +0x17B = 0; a car
/// start keeps the slot's probe.
#[derive(Clone, Copy, Debug)]
struct ShadowProbe {
    last: Vec3,
    hit: bool,
    force: bool,
    normal: Vec3,
    y: f32,
}

impl Default for ShadowProbe {
    fn default() -> ShadowProbe {
        ShadowProbe { last: Vec3::ZERO, hit: false, force: true, normal: Vec3::ZERO, y: 0.0 }
    }
}

impl ShadowProbe {
    /// FUN_0022AEC8 pass 0x10's probe: `point` is the curve point +0xD4, `origin` the matrix translation +0x64.
    /// A point more than 0.01 off the last cast's height sets the recast flag; the probe casts again when the point
    /// moved more than √5.1 m, the flag is set or the car is physical (+0x148), down the collision world
    /// (DAT_00619EEC vt+0x18 → +0x60) from origin + 0.25 to origin − 3 (`cast(from, to)` → the hit's height and
    /// normal). A miss sets the flag, a hit clears it and keeps the height and normal. Returns the kept (normal,
    /// height) while the last cast hit.
    fn update(&mut self, point: Vec3, origin: Vec3, physical: bool, cast: impl FnOnce(Vec3, Vec3) -> Option<(f32, Vec3)>) -> Option<(Vec3, f32)> {
        if (self.last.y - point.y).abs() > 0.01 {
            self.force = true;
        }
        if (point - self.last).length_squared() > 5.1 || self.force || physical {
            let hit = cast(origin + Vec3::new(0.0, 0.25, 0.0), origin - Vec3::new(0.0, 3.0, 0.0));
            self.hit = hit.is_some();
            match hit {
                None => self.force = true,
                Some((y, normal)) => {
                    (self.y, self.normal, self.force) = (y, normal, false);
                }
            }
            self.last = point;
        }
        self.hit.then_some((self.normal, self.y))
    }
}

/// The drop-shadow node's world matrix (FUN_0022AEC8 pass 0x10): rows x = n × the car matrix's z row (+0x58), the
/// ground normal n, z = x × n, at (+0x64, the ground height + 0.05, +0x6C). It goes into the pose as its local matrix
/// (× the inverse car matrix, FUN_00240B20 / FUN_0023E2B8), so the node draws at this matrix whatever the body's lean.
pub fn drop_shadow_matrix(car: Mat4, normal: Vec3, ground_y: f32) -> Mat4 {
    let x = normal.cross(car.z_axis.truncate());
    let z = x.cross(normal);
    Mat4::from_cols(x.extend(0.0), normal.extend(0.0), z.extend(0.0), Vec4::new(car.w_axis.x, ground_y + 0.05, car.w_axis.z, 1.0))
}

/// One node's instance transform in `CityTraffic::instance_transforms`: `rest` = the car's world × the node's base,
/// `steered` / `spun` the wheel turns after it. An inactive slot, or a far car's wheel node (the mask +0x2C8), is zero.
fn posed_node(active: bool, near: bool, wheel: Option<bool>, far_hidden: bool, rest: Mat4, steered: Mat4, spun: Mat4) -> Mat4 {
    match (active, near, wheel) {
        (false, ..) => Mat4::ZERO,
        (true, false, _) if far_hidden => Mat4::ZERO,
        (true, true, Some(true)) => rest * steered,
        (true, true, Some(false)) => rest * spun,
        _ => rest,
    }
}

/// The instances the far node mask leaves out. The pool constructor FUN_0021E7D0 sets the 28 bits of the masks +0x2B8
/// (near), +0x2C0 and +0x2C8 (far) and clears +0x2B0; the set-up FUN_0021F988 clears in +0x2C8 the bone of every
/// `whl_l%d` / `whl_r%d` tag (0x6401F8 / 0x640200, K = 0..4) it finds and moves the `drop_shadow` bone out of +0x2B8 /
/// +0x2C8 into +0x2B0. FUN_002A7EF8 skips a sub-mesh whose bone bit (sub-mesh +6) is clear. The draw FUN_0022AEC8 passes
/// +0x2C8 for a car at view depth 75 m or more without a trailer, so it draws no wheels. The packed pools of all four
/// `<city>_traffic.pck` files hold the same masks (`va_deliverytruck_a`: +0x2B0 0x4, +0x2B8 0xFFFFFFB, +0x2C8
/// 0xFFFFF0B). The shadow node is not listed here: pass 0x10 places it (`drop_shadows`).
fn far_hidden_nodes<'a>(type_text: &str, names: impl Iterator<Item = &'a str>) -> Vec<bool> {
    let (mesh_bone, tags) = type_bindings(type_text);
    let wheel_bones: Vec<i64> = ["l", "r"].iter().flat_map(|s| (0..5).map(move |k| format!("whl_{s}{k}"))).filter_map(|t| tags.iter().find(|(n, _)| *n == t).map(|&(_, b)| b)).collect();
    names
        .map(|n| {
            let file = n.rsplit('/').next().unwrap_or(n).to_ascii_lowercase();
            mesh_bone.iter().find(|(m, _)| *m == file).is_some_and(|(_, b)| wheel_bones.contains(b))
        })
        .collect()
}

/// The instances on the `drop_shadow` bonetag's bone (the traffic model set-up FUN_0021F98C stores its index at model
/// +0x360; the `.type` file's `lodgroup` lines bind each mesh to a bone, e.g. `shadow_L.mesh 2` and `drop_shadow 2`).
fn drop_shadow_nodes<'a>(type_text: &str, names: impl Iterator<Item = &'a str>) -> Vec<bool> {
    let (mesh_bone, tags) = type_bindings(type_text);
    let bone = tags.iter().find(|(t, _)| t == "drop_shadow").map(|&(_, b)| b);
    names
        .map(|n| {
            let file = n.rsplit('/').next().unwrap_or(n).to_ascii_lowercase();
            bone.is_some() && mesh_bone.iter().find(|(m, _)| *m == file).map(|&(_, b)| b) == bone
        })
        .collect()
}

/// FUN_00227938: the trailer dragged behind the car. With a = 2 · pool +0x298, d = car position − (trailer position +
/// a · trailer z row): z = −d / |d|, x = d̂ × the car's up row (normalised when its length² is in (0, 1), (1, 0, 0) at
/// 0), y = z × x, the position the car's; then FUN_00227C50 (the bound's children at trailer × car⁻¹, `traffic_body`).
fn follow_trailer(c: &mut Car, axle: f32) {
    let car = match c.body {
        Some(r) => Mat4::from_rotation_translation(r, c.position),
        None => basis(c.heading, c.position),
    };
    let Some(t) = &mut c.trailer else { return };
    let a = 2.0 * axle;
    let at = car.w_axis.truncate();
    let d = at - (t.w_axis.truncate() + t.z_axis.truncate() * a);
    let l2 = d.length_squared();
    let d = d * if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
    let z = -d;
    let mut x = d.cross(car.y_axis.truncate());
    let l2 = x.length_squared();
    if l2 <= 0.0 {
        x = Vec3::X;
    } else if l2 < 1.0 {
        x /= l2.sqrt();
    }
    let y = z.cross(x);
    *t = Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), at.extend(1.0));
}

fn basis(dir: Vec3, origin: Vec3) -> Mat4 {
    let z = (-dir).try_normalize().unwrap_or(Vec3::Z);
    let x = Vec3::new(z.z, 0.0, -z.x).try_normalize().unwrap_or(Vec3::X);
    let y = z.cross(x);
    Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), Vec4::new(origin.x, origin.y, origin.z, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pre_body_window_is_the_first_drawn_car_unless_a_part_drew_before_it() {
        // GU-125: latest started first; a loose part of a car before it in the list closes the window.
        let drawn = [(3, 0, 1), (7, 2, 0), (5, 1, 4)];
        assert_eq!(super::pre_body_car(&drawn, &[]), Some((2, 0)));
        // Its own parts (and those of cars after it) draw after its body.
        assert_eq!(super::pre_body_car(&drawn, &[7, 5, 3]), Some((2, 0)));
        // A thrown part of a culled car started later (before it in the list).
        assert_eq!(super::pre_body_car(&drawn, &[9]), None);
        assert_eq!(super::pre_body_car(&[], &[]), None);
    }

    #[test]
    fn race_densities() {
        assert_eq!((traffic_level(0), traffic_level(1), traffic_level(4)), (0.0, 0.01, 0.01));
        assert_eq!((traffic_level(2), traffic_level(3)), (0.02, 0.04));
        assert_eq!((ped_level(0), ped_level(1), ped_level(2), ped_level(3), ped_level(4)), (0.0, 0.006945, 0.010415, 0.01389, 0.01389));
        assert_eq!(race_density(Some([2.0, 0.0])), (0.02, 0.0));
        assert_eq!(race_density(Some([100.0, 3.0])), (1.0, ped_level(4)));
        assert!((race_density(None).0 - 0.666).abs() < 1e-6);
        // The race's own 25 % is capped at 4 %; 2 % stays; the menu's option replaces it except in frenzy / autocross.
        assert_eq!(race_road_density(Some([25.0, 25.0]), 4, 4), RACE_CAP);
        assert_eq!(race_road_density(Some([2.0, 2.0]), 4, 4), 0.02);
        assert_eq!(race_road_density(Some([2.0, 2.0]), 0, 4), 0.0);
        assert_eq!(race_road_density(Some([2.0, 2.0]), 3, 18), 0.02);
        // The pedestrians: the race's +0x670 (0 for `RaceDensity a 0`), or the session's level except in autocross.
        assert_eq!(race_ped_density(Some([25.0, 0.0]), 4, 7), 0.0);
        assert_eq!(race_ped_density(Some([25.0, 25.0]), 4, 7), ped_level(4));
        assert_eq!(race_ped_density(None, 4, 7), ped_level(3));
        assert_eq!(race_ped_density(Some([25.0, 25.0]), 1, 7), ped_level(1));
        assert_eq!(race_ped_density(Some([25.0, 0.0]), 3, 21), 0.0);
        // FUN_004B9998: the record's density as a level.
        assert_eq!([-1.0, 0.0, 0.01, 0.010415, 0.0138, 0.01389, 0.2].map(ped_level_of), [4, 0, 1, 2, 2, 3, 3]);
        assert_eq!(race_road_density(None, 2, 21), RACE_CAP);
        assert_eq!((level_of(-1.0), level_of(0.0), level_of(0.01), level_of(0.02), level_of(0.25)), (4, 0, 1, 2, 3));
    }

    #[test]
    fn a_listed_roads_density_follows_the_traffic_option() {
        assert_eq!(ambient_road_density(2.0, 4), Some(0.02));
        assert_eq!(ambient_road_density(150.0, 4), Some(1.0));
        assert_eq!(ambient_road_density(2.0, 0), None);
        assert_eq!(ambient_road_density(1.0, 1), Some(0.005));
        assert_eq!(ambient_road_density(1.0, 3), Some(0.015));
        assert_eq!(ambient_road_density(25.0, 2), Some(traffic_level(2)));
    }

    fn scripted(nodes: &[(Vec3, Vec3, f32)], wait: bool, motion: mc3_assets::race::MotionPath) -> Scripted {
        use mc3_assets::race::{AmbientPathNode, ControlledAmbient};
        let rec = ControlledAmbient {
            position: nodes[0].0,
            direction: nodes[0].1,
            vehicle: "va_test".into(),
            wait_for_start: wait,
            motion_path: motion,
            nodes: nodes.iter().map(|&(position, direction, value)| AmbientPathNode { position, direction, value, height_offset: None }).collect(),
            ..Default::default()
        };
        let mut s = Scripted { car: Car::default(), rec, wrecked: false, parked: false, point: Vec3::ZERO, rate: 1.0, t: 0.0, curve: None, driving: false, stopped: false, path_car: true, state: 0, cur: 0, next: 1, back: false, done: false, value: 0.0, road: false, refused: false };
        s.place(2.0, &mut Lcg::new(0));
        s
    }

    #[test]
    fn a_scripted_car_drives_its_path_and_stops_at_the_end() {
        use mc3_assets::race::MotionPath;
        let z = Vec3::new(0.0, 0.0, -1.0);
        let nodes = [(Vec3::ZERO, z, 10.0), (Vec3::new(0.0, 0.0, -20.0), z, 10.0), (Vec3::new(0.0, 0.0, -40.0), z, 10.0)];
        // Two or more nodes and no wait: states 1 → 3 → 4, and the slot step starts the path (state 5).
        let mut s = scripted(&nodes, false, MotionPath::StartToEnd);
        assert_eq!(s.state, 4);
        s.step();
        assert!(s.state == 5 && s.driving && s.car.speed == 10.0 && s.rate == 2.0);
        let mut steps = 0;
        while s.driving && steps < 2000 {
            s.cruise(STEP, false);
            s.drive(STEP, 2.0);
            s.step();
            steps += 1;
        }
        // Past the last node's segment the path ends (+0xB8 = 0) on the line, heading along it; the record does not
        // stay still, so the slot goes 6 → 7 → 8 (the road hand-over, `hand_over`).
        assert!(!s.driving && steps < 2000, "{steps}");
        assert!(s.point.x.abs() < 1e-3 && (s.point.z + 40.0).abs() < 0.5, "{:?}", s.point);
        assert!(s.car.heading.dot(z) > 0.999 && s.state == 8 && !s.path_car);
        s.cruise(STEP, false);
        assert_eq!(s.car.speed, 0.0);
    }

    #[test]
    fn a_scripted_car_has_a_body_and_comes_back_from_physical() {
        use mc3_assets::race::MotionPath;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let Ok(Some(mut t)) = CityTraffic::load_with(&root.join("assets"), &root.join("engine"), "atlanta", "midnight", Lcg::new(1)) else { panic!("no atlanta traffic") };
        // A private seed (as split_screen_traffic_lives_around_every_view).
        let Some(pool) = t.models.iter().position(|m| m.physics.is_some()) else { panic!("no physical pool") };
        let z = Vec3::new(0.0, 0.0, -1.0);
        let nodes = [(Vec3::ZERO, z, 10.0), (Vec3::new(0.0, 0.0, -20.0), z, 10.0)];
        let mut s = scripted(&nodes, false, MotionPath::StartToEnd);
        s.car.pool = pool;
        s.car.active = true;
        s.car.stamp = list_stamp();
        t.scripted.push(s);
        let k = t.scripted.len() - 1;
        let slot = t.pool_slots() + k;
        // Its body slot follows the pool's, as the sound slots key it.
        assert!(t.body_cars().iter().any(|c| c.slot == slot && !c.physical));
        t.set_physical(slot, Quat::IDENTITY);
        assert!(t.scripted[k].car.body.is_some() && t.strikable(slot));
        // Asleep and upright 10 m from its curve point: back off the vehicle, speed 0, refused (moved > 6.5 m).
        let origin = t.scripted[k].point + Vec3::new(10.0, 0.0, 0.0);
        let r = crate::traffic_body::Report { slot, rotation: Quat::IDENTITY, origin, velocity: Vec3::ZERO, asleep: true, still: true, time: 0.0, trailer: None };
        assert!(t.physical_tick(&r, STEP));
        let s = &t.scripted[k];
        assert!(s.car.body.is_none() && s.refused && s.car.speed == 0.0 && s.car.position == origin);
        assert!((s.car.heading - z).length() < 1e-6);
    }

    #[test]
    fn a_waiting_record_holds_in_state_2_and_one_node_goes_to_the_road() {
        use mc3_assets::race::MotionPath;
        let z = Vec3::new(0.0, 0.0, -1.0);
        let two = [(Vec3::ZERO, z, 5.0), (Vec3::new(0.0, 0.0, -20.0), z, 5.0)];
        let mut s = scripted(&two, true, MotionPath::StartToEnd);
        s.step();
        assert_eq!((s.state, s.driving), (2, false));
        let one = [(Vec3::ZERO, z, 5.0)];
        assert_eq!(scripted(&one, false, MotionPath::StartToEnd).state, 7);
    }

    #[test]
    fn registration_flags_pick_from_the_density_marker_ranges() {
        let d = Density::parse("City	atlanta
Time	Midnight
Pool_Size	a
va_cop_a	0	0
va_taxi_a	1	1
Large
va_citybus_a	3	1
va_tow_a	1	1
Small
va_civic_sh	20	3
va_tacoma_sh	5	1
va_odessey_sh	5	1").unwrap();
        let mut r = Lcg::new(7);
        assert_eq!(registered_vehicle(&d, "va_taxi_a", [false, false], &mut r), "va_taxi_a");
        assert_eq!(registered_vehicle(&d, "va_unknown", [false, false], &mut r), "va_unknown");
        let mut expect = Lcg::new(7);
        for (flags, lo, hi) in [([true, false], 2, 4), ([false, true], 4, 7), ([true, true], 2, 7)] {
            let row = expect.next() as usize % (hi - lo) + lo;
            assert_eq!(registered_vehicle(&d, "va_civic_sh", flags, &mut r), d.vehicles[row].name);
        }
    }

    #[test]
    fn wheel_roles_follow_the_bonetags_and_the_lod_bindings() {
        let ty = "lodgroup {\n\tmesh {\n\t\thigh 6 whl0_H.mesh 3 whl1_H.mesh 4 whl2_H.mesh 5 whl3_H.mesh 6 shadow_L.mesh 7 body_H.mesh 0 9999.0\n\t}\n}\nbonetag {\n\twhl_l0\t3\n\twhl_r0\t4\n\twhl_l1\t5\n\twhl_r1\t6\n\tdrop_shadow\t7\n}\n";
        let names = ["vehicle/x/whl0_H.mesh", "vehicle/x/whl1_H.mesh", "vehicle/x/whl2_H.mesh", "vehicle/x/whl3_H.mesh", "vehicle/x/shadow_L.mesh", "vehicle/x/body_H.mesh"];
        assert_eq!(wheel_roles(ty, names.into_iter()), vec![Some(true), Some(true), Some(false), Some(false), None, None]);
        assert_eq!(steer_index(Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, -1.0)), 0);
        // heading.z · toward.x − heading.x · toward.z: (−1)(−0.1) = 0.1 → 2; the other way −0.1 → −2 & 0x7F = 126.
        assert_eq!(steer_index(Vec3::new(0.0, 0.0, -1.0), Vec3::new(-0.1, 0.0, -1.0)), 2);
        assert_eq!(steer_index(Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.1, 0.0, -1.0)), 126);
        assert_eq!(wheel_phase(120, 10.0, 0.05, 20.0), 2);
        assert_eq!(wheel_phase(120, 0.0, 0.05, 20.0), 0);
    }

    #[test]
    fn drop_shadow_node_follows_the_bonetag() {
        let ty = "lodgroup {\n\tmesh {\n\t\thigh 3 shadow_L.mesh 2 whl0_H.mesh 4 body_H.mesh 0 9999.0\n\t}\n}\nbonetag {\n\twhl_l0\t4\n\tdrop_shadow\t2\n}\n";
        let names = ["vehicle/x/shadow_L.mesh", "vehicle/x/whl0_H.mesh", "vehicle/x/body_H.mesh"];
        assert_eq!(drop_shadow_nodes(ty, names.into_iter()), vec![true, false, false]);
        // No `drop_shadow` tag: no shadow node.
        assert_eq!(drop_shadow_nodes("lodgroup {\n\thigh 1 shadow_L.mesh 2 9999.0\n}\n", ["x/shadow_L.mesh"].into_iter()), vec![false]);
    }

    #[test]
    fn far_mask_leaves_out_every_tagged_wheel_bone() {
        // As va_cementtruck_sh: the tags run whl_l0..whl_r2, the meshes are named after other wheels; all six bones
        // and only they are cleared from +0x2C8 (the shadow is pass 0x10's, the body on bone 0 stays).
        let ty = "lodgroup {\n\tmesh {\n\t\thigh 8 whl_l0_H.mesh 2 whl_r0_H.mesh 3 whl_l3_H.mesh 4 whl_r3_H.mesh 5 whl_l4_H.mesh 6 whl_r4_H.mesh 7 shadow_L.mesh 8 body.mesh 0 10.0\n\t}\n}\nbonetag {\n\twhl_l0\t2\n\twhl_r0\t3\n\twhl_l1\t4\n\twhl_r1\t5\n\twhl_l2\t6\n\twhl_r2\t7\n\tdrop_shadow\t8\n\tglow_headlight0\t10\n}\n";
        let names = ["x/whl_l0_H.mesh", "x/whl_r0_H.mesh", "x/whl_l3_H.mesh", "x/whl_r3_H.mesh", "x/whl_l4_H.mesh", "x/whl_r4_H.mesh", "x/shadow_L.mesh", "x/body.mesh"];
        assert_eq!(far_hidden_nodes(ty, names.into_iter()), vec![true, true, true, true, true, true, false, false]);
        // Only the first half is posed near (+0x334 / 2 per list), but the mask takes every tag found.
        assert_eq!(wheel_roles(ty, names.into_iter()).iter().filter(|w| w.is_some()).count(), 6);
    }

    #[test]
    fn far_cars_draw_without_wheels() {
        let rest = Mat4::from_translation(Vec3::new(-0.8, 0.3, -81.4));
        let spin = Mat4::from_rotation_x(0.5);
        let steer = Mat4::from_rotation_y(0.2) * spin;
        // Near: the steered and the spun wheel turn after the rest pose.
        assert_eq!(posed_node(true, true, Some(true), true, rest, steer, spin), rest * steer);
        assert_eq!(posed_node(true, true, Some(false), true, rest, steer, spin), rest * spin);
        // Far: a wheel node (posed or not) is left out by +0x2C8; the body keeps the rest pose.
        assert_eq!(posed_node(true, false, Some(true), true, rest, steer, spin), Mat4::ZERO);
        assert_eq!(posed_node(true, false, None, true, rest, steer, spin), Mat4::ZERO);
        assert_eq!(posed_node(true, false, None, false, rest, steer, spin), rest);
        // A near unposed wheel (the second half of a list) keeps its rest pose; an inactive slot is zero.
        assert_eq!(posed_node(true, true, None, true, rest, steer, spin), rest);
        assert_eq!(posed_node(false, true, None, false, rest, steer, spin), Mat4::ZERO);
    }

    #[test]
    fn drop_shadow_lies_on_the_ground_frame() {
        // A car facing −z (z row +z) leaned 0.1 rad about z, over a slope: x = n × z row, z = x × n, at (x, y + 0.05, z).
        let car = Mat4::from_rotation_translation(Quat::from_rotation_z(0.1), Vec3::new(3.0, 7.0, -2.0));
        let n = Vec3::new(0.0, 0.8, 0.6);
        let m = drop_shadow_matrix(car, n, 5.0);
        let zr = car.z_axis.truncate();
        assert!((m.x_axis.truncate() - n.cross(zr)).length() < 1e-6);
        assert!((m.y_axis.truncate() - n).length() < 1e-6);
        assert!((m.z_axis.truncate() - n.cross(zr).cross(n)).length() < 1e-6);
        assert_eq!(m.w_axis, Vec4::new(3.0, 5.05, -2.0, 1.0));
    }

    #[test]
    fn shadow_probe_casts_again_only_when_fun_0022aec8_does() {
        let mut p = ShadowProbe::default();
        let mut casts = 0;
        let mut hit = |y: f32| {
            casts += 1;
            Some((y, Vec3::Y))
        };
        let o = Vec3::new(10.0, 1.0, 0.0);
        // The reset's +0x17C = 1 casts once, from origin + 0.25 down to origin − 3.
        let mut seen = (Vec3::ZERO, Vec3::ZERO);
        assert_eq!(p.update(o, o, false, |f, t| { seen = (f, t); hit(0.5) }), Some((Vec3::Y, 0.5)));
        assert_eq!(seen, (Vec3::new(10.0, 1.25, 0.0), Vec3::new(10.0, -2.0, 0.0)));
        // Within √5.1 m and level: the kept hit.
        assert_eq!(p.update(o + Vec3::new(2.0, 0.0, 0.0), o, false, |_, _| hit(9.0)), Some((Vec3::Y, 0.5)));
        // A height change over 0.01 or a physical car casts again.
        assert_eq!(p.update(o + Vec3::new(0.0, 0.02, 0.0), o, false, |_, _| hit(0.6)), Some((Vec3::Y, 0.6)));
        assert_eq!(p.update(o + Vec3::new(0.0, 0.02, 0.0), o, true, |_, _| hit(0.7)), Some((Vec3::Y, 0.7)));
        // Farther than √5.1: cast; a miss hides the shadow and forces the next cast.
        assert_eq!(p.update(o + Vec3::new(3.0, 0.02, 0.0), o, false, |_, _| None), None);
        assert_eq!(p.update(o + Vec3::new(3.0, 0.02, 0.0), o, false, |_, _| hit(0.8)), Some((Vec3::Y, 0.8)));
        assert_eq!(casts, 4);
    }

    #[test]
    fn path_cursors_follow_fun_0022e620() {
        use mc3_assets::race::MotionPath;
        let z = Vec3::new(0.0, 0.0, -1.0);
        let nodes: Vec<_> = (0..3).map(|i| (Vec3::new(0.0, 0.0, -10.0 * i as f32), z, 1.0)).collect();
        let walk = |m| {
            let mut s = scripted(&nodes, false, m);
            (s.cur, s.next) = (0, 1);
            (0..6).map(|_| { s.advance(); s.cur }).collect::<Vec<_>>()
        };
        assert_eq!(walk(MotionPath::StartToEnd), vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(walk(MotionPath::Loop), vec![1, 2, 0, 1, 2, 0]);
        assert_eq!(walk(MotionPath::ToAndFro), vec![1, 2, 1, 0, 1, 2]);
    }

    /// Atlanta midnight: traffic spawns around a road position and keeps to the road graph.
    #[test]
    fn damage_follows_the_impulse_bands() {
        assert_eq!(damage_band(2000.0, false), 4);
        assert_eq!(damage_band(4000.0, false), 2);
        assert_eq!(damage_band(45000.0, false), 0x7F);
        assert_eq!(damage_band(10.0, true), 0x80);
        assert_eq!(damage_bits(1, 4), 5);
        assert_eq!(damage_bits(4, 0x20), 0x34);
        // 0x7F | 0x80 passes 0x80: held there (and 0x10 added).
        assert_eq!(damage_bits(0x7F, 0x80), 0x90);
        assert!(WRECKED <= damage_bits(0, 0x7F));
    }

    #[test]
    fn boxes_overlap_like_separating_axes() {
        let z = Vec3::Z;
        assert!(boxes_overlap(Vec3::ZERO, z, 2.0, 1.0, Vec3::new(0.0, 0.0, 3.5), z, 2.0, 1.0));
        assert!(!boxes_overlap(Vec3::ZERO, z, 2.0, 1.0, Vec3::new(0.0, 0.0, 4.5), z, 2.0, 1.0));
        assert!(!boxes_overlap(Vec3::ZERO, z, 2.0, 1.0, Vec3::new(2.5, 0.0, 0.0), z, 2.0, 1.0));
        // A box turned 90° reaches 2 m across.
        assert!(boxes_overlap(Vec3::ZERO, z, 2.0, 1.0, Vec3::new(2.5, 0.0, 0.0), Vec3::X, 2.0, 1.0));
    }

    #[test]
    fn a_model_without_a_packed_pool_gets_a_run_time_pool() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let (assets, data) = (root.join("assets"), root.join("engine"));
        let Ok(Some(cop)) = TrafficModel::load(&assets, &data, "va_cop_a", &[], true) else { return };
        // The archetype file's mass and inertia, the constructor's gravity 2, the wheel tags' bones (L0, R0, L1, R1).
        let (p, _) = cop.physics.as_ref().unwrap();
        assert_eq!((cop.category, p.wheels.len(), p.gravity, p.mass.round()), (0, 4, 2.0, 2004.0));
        assert_eq!(p.wheels[0], [-0.751142, 0.356518, -1.57331]);
        // The far node mask +0x2C8 leaves out the four wheel instances (bones 3..6), not the shell, light bar or shadow.
        let hidden: Vec<&str> = cop.template.iter().zip(&cop.far_hidden).filter(|(_, h)| **h).map(|(i, _)| i.name.rsplit('/').next().unwrap()).collect();
        assert_eq!(hidden.len(), 4, "{hidden:?}");
        assert!(hidden.iter().all(|n| n.to_ascii_lowercase().starts_with("whl")), "{hidden:?}");
        assert!((cop.axle - 1.57331).abs() < 1e-5 && (p.weight - 2004.053833 * 2.0 * 9.8).abs() < 0.1);
        // A density row never builds one (the manager's set-up does not run).
        assert!(TrafficModel::load(&assets, &data, "va_cop_a", &[], false).unwrap().unwrap().physics.is_none());
        // No archetype file: the box bound's mass (x · y · z · 0.15 · 1000) and inertia; `firetruck` is a truck (3).
        let fire = TrafficModel::load(&assets, &data, "va_firetruck_sh", &[], true).unwrap().unwrap();
        let (p, _) = fire.physics.as_ref().unwrap();
        let size = Vec3::new(2.954977512, 2.769178152, 9.466676235);
        assert_eq!(fire.category, 3);
        assert!((p.mass - size.x * size.y * size.z * 150.0).abs() < 0.5, "{}", p.mass);
        assert!((p.inertia[1] - p.mass / 12.0 * (size.x * size.x + size.z * size.z)).abs() < 1.0);
        // The 18-wheeler: ten wheels and the radius × 1.5 of a pool built with cars.
        let truck = TrafficModel::load(&assets, &data, "va_18wheeler_sh", &[], true).unwrap().unwrap();
        let plain = TrafficModel::load(&assets, &data, "va_18wheeler_sh", &[], false).unwrap().unwrap();
        assert_eq!((truck.category, truck.physics.as_ref().unwrap().0.wheels.len()), (6, 10));
        assert!((truck.radius - plain.radius * 1.5).abs() < 1e-4);
        // Its trailer: the `trailer` bone's subtree is drawn at the trailer matrix, the bound splits into the cab and
        // the trailer (FUN_00217F00 / FUN_00218380), and wheels 8 / 9 (pool +0x3CC / +0x3D8) are the rear axle.
        assert!(truck.trailer_nodes.iter().any(|&t| t) && !truck.trailer_nodes.iter().all(|&t| t));
        let (p, bound) = truck.physics.as_ref().unwrap();
        let split = crate::traffic_body::trailer_split(p, bound).unwrap();
        assert_eq!((split.first, split.cab_mass, split.trailer_mass), (6, p.mass * 0.6, p.mass * 0.4));
        assert!(p.wheels[8][2] > 10.0 && p.wheels[8][0] < 0.0 && p.wheels[9][0] > 0.0, "{:?}", &p.wheels[8..]);
    }

    #[test]
    fn skeleton_bone_offsets_sum_down_the_chain() {
        let skel = "NumBones 3\nbone0 vroot {\n\toffset 0 1 0\n\tbone1 wheels {\n\t\toffset 0 0 0\n\t\tbone2 whl_l0 {\n\t\t\toffset -0.9 0.5 -5.2\n\t\t}\n\t}\n}\n";
        assert_eq!(bone_offset_at(skel, 2), Some(Vec3::new(-0.9, 1.5, -5.2)));
        assert_eq!(bone_offset_at(skel, 3), None);
        // The wheels come from the `whl_l%d` / `whl_r%d` bone tags, left then right per K.
        let ty = "bonetag {\n\twhl_r0\t1\n\twhl_l0\t2\n}\n";
        assert_eq!(tag_wheels(ty, skel), vec![[-0.9, 1.5, -5.2], [0.0, 1.0, 0.0]]);
    }

    #[test]
    fn an_agro_strike_starts_the_burst_once_and_the_glass() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let Ok(Some(mut t)) = CityTraffic::load_with(&root.join("assets"), &root.join("engine"), "atlanta", "midnight", Lcg::new(1)) else { return };
        // A private seed (as split_screen_traffic_lives_around_every_view).
        let c = &mut t.cars[0];
        c.active = true;
        c.body = Some(Quat::IDENTITY);
        c.pool = 0;
        assert!(t.strikable(0));
        assert!(t.contact(0, 0.0, true, false));
        // 0x80 | 0x10 (FUN_00228730): no longer strikable; burst and glass at 0xFF.
        assert_eq!((t.cars[0].damage, t.cars[0].burst, t.cars[0].glass), (0x90, 0xFF, 0xFF));
        assert!(!t.strikable(0));
        // A later contact with the Agro player is an ordinary hit: no new burst.
        t.cars[0].burst = 3;
        t.contact(0, 500.0, true, false);
        assert_eq!(t.cars[0].burst, 3);
        t.cars[0].burst = 0xFF;
        t.cars[0].speed = 0.0;
        t.models[0].windows = vec![mc3_assets::traffic::AmbientWindowQuad { pos: Vec3::new(0.0, 1.0, 0.0), width: 0.5, height: 0.4, rot: Vec3::ZERO }];
        let r = crate::traffic_body::Report { slot: 0, rotation: Quat::IDENTITY, origin: Vec3::new(1.0, 2.0, 3.0), velocity: Vec3::ZERO, asleep: false, still: false, time: 0.0, trailer: None };
        assert!(!t.physical_tick(&r, STEP));
        let b = t.take_bursts();
        assert_eq!(b, vec![Burst { position: Vec3::new(1.0, 2.75, 3.0), velocity: Vec3::new(0.0, 6.0, 0.0), count: 12 }]);
        assert_eq!((t.cars[0].burst, t.cars[0].glass), (0xF8, 0xE6));
        // One spray per window: int(0.5 · 0.4 · 46 · 0.4 · 255 / 255) = 3 particles at the window's world centre,
        // moving at the graph velocity + 1 up.
        let g = t.take_glass();
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].position, g[0].size, g[0].velocity, g[0].count), (Vec3::new(1.0, 3.0, 3.0), Vec2::new(0.5, 0.4), Vec3::Y, 3));
        assert!(g[0].rows[0].abs_diff_eq(Vec3::X, 1e-6) && g[0].rows[2].abs_diff_eq(Vec3::Z, 1e-6));
    }

    #[test]
    fn parts_come_with_a_strike_or_a_knock_and_fall_off_past_3000() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let Ok(Some(mut t)) = CityTraffic::load_with(&root.join("assets"), &root.join("engine"), "atlanta", "midnight", Lcg::new(1)) else { panic!("no atlanta traffic") };
        let local = crate::traffic_parts::chunk_matrix(Vec3::new(0.0, 1.0, -2.0), Vec3::ZERO);
        t.models[0].chunks = vec![(local, 1), (Mat4::IDENTITY, 0)];
        for i in [0, 1] {
            let c = &mut t.cars[i];
            c.active = true;
            c.body = Some(Quat::IDENTITY);
            c.pool = 0;
            c.position = Vec3::new(10.0 * i as f32, 0.0, 0.0);
        }
        // An ordinary hard hit on a car without parts: nothing to throw, and not knocked.
        t.contact(0, 5000.0, false, false);
        assert_eq!(t.cars[0].parts, [None; 4]);
        // An Agro strike gives car 0 its parts (FUN_00229310 → FUN_00228E00): records 0 and 1, attached.
        t.contact(0, 0.0, true, false);
        assert_eq!(t.cars[0].parts, [Some(0), Some(1), None, None]);
        assert!(t.struck(0));
        // Car 1 knocked by the struck car past 3000 N·s gets records 2, 3; at 3000 or below it does not.
        t.contact(1, 3000.0, false, true);
        assert_eq!(t.cars[1].parts, [None; 4]);
        t.contact(1, 3500.0, false, true);
        assert_eq!(t.cars[1].parts, [Some(2), Some(3), None, None]);
        t.parts.take_events();
        // Past 3000 N·s the first part still on comes off, at local × car; the next hit takes the second.
        t.contact(1, 3500.0, false, false);
        assert!(t.parts.records[2].detached && !t.parts.records[3].detached);
        assert_eq!(t.parts.records[2].matrix.w_axis.truncate(), Vec3::new(10.0, 1.0, -2.0));
        assert_eq!(t.parts.take_events(), vec![crate::traffic_parts::PartEvent::Detach { record: 2, slot: 1 }]);
        t.contact(1, 3500.0, false, false);
        assert!(t.parts.records[3].detached);
        // Drawn: car 0's two attached parts at local × car, car 1's thrown ones at their own matrices.
        let d = t.part_draws(Vec3::ZERO, 200.0);
        assert_eq!(d.len(), 4);
        assert_eq!((d[0].model, d[0].matrix.w_axis.truncate(), d[0].radius), (1, Vec3::new(0.0, 1.0, -2.0), t.models[0].radius));
        assert_eq!((d[2].centre, d[2].radius), (Vec3::new(10.0, 1.0, -2.0), 2.0));
        // Leaving the world releases the slots (FUN_00223DA0).
        t.remove(1);
        assert_eq!(t.cars[1].parts, [None; 4]);
    }

    #[test]
    fn a_forced_signal_holds_its_group_green() {
        use mc3_assets::roadgraph::signal_state::{GREEN, RED};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let Ok(Some(mut t)) = CityTraffic::load_with(&root.join("assets"), &root.join("engine"), "atlanta", "midnight", Lcg::new(1)) else { panic!("no atlanta traffic") };
        // A private seed (as split_screen_traffic_lives_around_every_view).
        // A group controller (2..4 signals) forced to its third signal (position 2 → mode 2) and held (time −1).
        let k = t.graph.controllers.iter().position(|c| c.signals.len() == 4).expect("a 4-signal controller");
        let sig = t.graph.controllers[k].signals.clone();
        t.force_signal(k, sig[2] as i32, -1.0, 0);
        let states = |t: &CityTraffic| sig.iter().map(|&s| t.signal_state[s as usize]).collect::<Vec<_>>();
        assert_eq!(states(&t), vec![RED, RED, GREEN, GREEN]);
        assert_eq!(t.take_signal_resets(), sig.iter().map(|&s| s as usize).collect::<Vec<_>>(), "FUN_00507D58 on each signal");
        assert!(t.take_signal_resets().is_empty());
        for _ in 0..600 {
            t.update_signals(STEP);
        }
        assert_eq!(states(&t), vec![RED, RED, GREEN, GREEN], "held");
        // Mode 1 (single): the index's signal green, held; a number that is no index leaves every signal red.
        t.force_signal(k, 1, 5.0, 1);
        assert_eq!(states(&t), vec![RED, GREEN, RED, RED]);
        assert_eq!(t.controllers[k].mode, 0);
        t.force_signal(k, 250, -1.0, 1);
        assert_eq!(states(&t), vec![RED; 4]);
    }

    #[test]
    fn split_screen_traffic_lives_around_every_view() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let Ok(Some(mut t)) = CityTraffic::load_with(&root.join("assets"), &root.join("engine"), "atlanta", "midnight", Lcg::new(1)) else { return };
        // A private seed for every draw, the load's included (the slots' +0xC8 speed offsets): the default `Lcg`
        // steps the process-wide DAT_006D5550, which the tests running on other threads step too, so a run depended
        // on their timing. The removal (FUN_0022EA50) is checked at the start of a car's tick, before it moves, so a
        // car may stand past circle 2 by its last step until its next tick; with seed 1 none does at the end.
        let points: Vec<Vec3> = t.graph.roads.iter().filter(|r| r.kind == 0 && !r.edges.is_empty()).map(|r| t.graph.edge_point(r.edges[0], 0.5)).collect();
        let a = points[0];
        let Some(&b) = points.iter().find(|p| d2_xz(**p, a) > 1000.0 * 1000.0) else { return };
        let views = [TrafficView { position: a, forward: Vec3::ZERO, speed: None }, TrafficView { position: b, forward: Vec3::ZERO, speed: None }];
        for _ in 0..3600 {
            t.tick(STEP, &views, None, Vec::new());
        }
        let near = |v: Vec3| t.cars.iter().filter(|c| c.active && d2_xz(c.position, v) <= DESPAWN_RADIUS * DESPAWN_RADIUS).count();
        assert!(near(a) > 0 && near(b) > 0, "cars near the views: {} / {}", near(a), near(b));
        // Every active car is inside circle 2 of one view, and its level is the band of the nearer view.
        for c in t.cars.iter().filter(|c| c.active) {
            assert!(!t.outside_every(c.position, DESPAWN_RADIUS));
        }
    }

    #[test]
    fn atlanta_traffic_spawns_and_drives() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let loaded = CityTraffic::load_with(&root.join("assets"), &root.join("engine"), "atlanta", "midnight", Lcg::new(1));
        if let Err(e) = &loaded {
            panic!("{e:#}");
        }
        let Ok(Some(mut t)) = loaded else { return };
        // A private seed (as split_screen_traffic_lives_around_every_view).
        assert!(!t.models.is_empty());
        let focus = t.graph.edge_point(t.graph.roads.iter().find(|r| r.kind == 0 && !r.edges.is_empty()).unwrap().edges[0], 0.5);
        for _ in 0..3600 {
            t.tick(STEP, &[TrafficView { position: focus, forward: Vec3::ZERO, speed: None }], None, Vec::new());
        }
        eprintln!("lane changes {}", t.lane_changes);
        eprintln!("active {} of {}", t.active_cars(), t.cars.len());
        for c in t.cars.iter().filter(|c| c.active).take(5) {
            eprintln!("  edge {} t {:.2} v {:.1} at {:?} focus {:?}", c.edge, c.t, c.speed, c.position, focus);
        }
        assert!(t.active_cars() > 0, "no traffic spawned");
        for c in t.cars.iter().filter(|c| c.active) {
            assert!(c.t >= 0.0 && c.t <= 1.0);
            assert!(c.speed >= 0.0 && c.speed <= MAX_SPEED);
            assert!(c.position.is_finite());
        }
        let moving = t.cars.iter().filter(|c| c.active && c.speed > 1.0).count();
        assert!(moving > 0, "traffic does not move");
        // A car that started a lane change while physical keeps it through the return (FUN_0022A338 leaves +0x158):
        // the attach curve lands at the change's +0x104 with the indicator lit; one without a change shows none.
        let mut checked = 0;
        for slot in 0..t.cars.len() {
            let c = &t.cars[slot];
            if !c.active || c.lane.is_some() || WRECKED <= c.damage {
                continue;
            }
            let (_, r, p) = basis(c.heading, c.position).to_scale_rotation_translation();
            for pending in [false, true] {
                let c = &mut t.cars[slot];
                let (edge, tt, heading, position, next) = (c.edge, c.t, c.heading, c.position, c.next);
                c.body = Some(r);
                c.lane = pending.then(|| {
                    let mut l = LaneChange::new(p, heading, p + heading, heading);
                    l.changing = true;
                    l.left = true;
                    l.target_t = 0.3;
                    l
                });
                t.return_to_graph(slot, r, p);
                let c = &t.cars[slot];
                if c.stuck {
                    break;
                }
                let l = c.lane.unwrap();
                assert_eq!((l.changing, l.target_t), if pending { (true, 0.3) } else { (false, 1.0) });
                // The lane decision reads the attach curve's start: its point, parameter 0 and +0x100 = 0.
                let (here, ct, inv) = t.curve_state(slot);
                assert!(here.distance(l.point(0.0)) < 1e-4 && ct == 0.0 && inv == 0.0);
                checked += 1;
                // Back as it was for the next round.
                let c = &mut t.cars[slot];
                (c.edge, c.t, c.heading, c.position, c.next, c.lane) = (edge, tt, heading, position, next, None);
            }
            if 4 <= checked {
                break;
            }
        }
        assert!(0 < checked);
    }
}

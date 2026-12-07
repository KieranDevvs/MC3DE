//! Ambient traffic (AI-02; docs/formats/traffic.md): pools per density row, the area-weighted spawner, the signal
//! cycle that holds the stop vertices, and the per-car driving (cruise, braking, edge advance). Interim values that
//! the executable does not give yet are listed under GU-38 in docs/port-checklist.md.

use crate::engine_sound::Lcg;
use glam::{Mat4, Vec3, Vec4};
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

/// View-region circles (FUN_00500E50 defaults: 175 / 275 / 350 m): circle 0 around the view, circles 1 / 2 around the
/// point 1.5 s of travel ahead. Roads whose bounding circle overlaps circle 1 are listed for spawning (the graph's
/// incremental scan, `scan_roads`; the first pass lists those overlapping circle 0), cars outside circle 2 of every
/// view are removed (FUN_0022EA50).
const SPAWN_RADIUS: f32 = 275.0;
const DESPAWN_RADIUS: f32 = 350.0;
/// Circles 1 and 2 sit 1.5 (0x61B16C) × region +8 ahead of the view (FUN_00500EA8 / FUN_00501080). The player's update
/// (0x512274..0x5122C0) sets view `player +116` from the player car's matrix (FUN_0051B808) with +8 = the car's speed
/// (vehicle +0xB0, m/s), or 50 without a vehicle (as the update at 0x317EA4).
const VIEW_AHEAD_TIME: f32 = 1.5;
const VIEW_DEFAULT_SPEED: f32 = 50.0;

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
    /// The scripted cars drawn with this model (indices into `CityTraffic::scripted`), after the pool's slots.
    scripted: Vec<usize>,
}

/// A race's controlled ambient (race.md "Controlled ambients"), standing at its slot reset's pose: a car of the
/// manager's second array (FUN_00219A38), ticked by the same scheduler with its own cursors (FUN_0021C240's second
/// call: manager +0x94 / +0x98).
#[derive(Clone, Debug)]
struct Scripted {
    car: Car,
    /// `Wrecked`: the slot reset disabled the car (FUN_0022A838: speed 0, +0x157 = 127), so its stopped update
    /// FUN_00226EE0 runs the hazards (FUN_00226BD0).
    wrecked: bool,
    /// `Parked` (record +0x82): FUN_0022AEC8 skips its tail lights.
    parked: bool,
    /// The slot reset's pose (FUN_00230440 → FUN_00223F08), for a trigger's re-arm.
    home: Vec3,
    /// Started by a trigger (FUN_002304C8; the path drive that would follow is not ported, GU-72).
    started: bool,
}

#[derive(Clone, Debug, Default)]
struct Car {
    active: bool,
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
    /// +0x158 = 2 (left) rather than 3 (right).
    left: bool,
}

impl LaneChange {
    /// FUN_0022A590: start tangent = heading × 0.5 L, or (when heading · new tangent < −0.7071) the new tangent rotated
    /// by 2.356 rad about y × 0.707 L; end tangent = the new tangent × L.
    fn new(p0: Vec3, heading: Vec3, p1: Vec3, tangent1: Vec3) -> LaneChange {
        let len = p0.distance(p1);
        let t1 = tangent1.try_normalize().unwrap_or(heading);
        let t0 = if heading.dot(t1) < -0.7071 {
            let (sn, cs) = 2.356_194_5_f32.sin_cos();
            Vec3::new(t1.x * cs + t1.z * sn, t1.y, -t1.x * sn + t1.z * cs) * (0.707 * len)
        } else {
            heading * (0.5 * len)
        };
        let t1 = t1 * len;
        let a = (p0 + p0 - (p1 + p1)) + t0 + t1;
        let b = (p0 * -3.0 + p1 * 3.0 - (t0 + t0)) - t1;
        LaneChange { p0, a, b, c: t0, len, target_t: 0.0, s: 0.0, left: false }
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
    /// +0x26: −1 one approach at a time (1 or 5 signals), else 1 / 2 (which group is green).
    mode: i8,
}

pub struct CityTraffic {
    /// Every road's +0x20 (cars per metre; FUN_005041F0 → FUN_00504288 recomputes its capacity +0x28): 0.08 at load,
    /// set by a race's density apply (race vt+0xC4 FUN_003D8678: race +0x66C, e.g. frenzy's 0.015 + 0.01 per lap).
    pub road_density: f32,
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
    /// frame counter (graph +0x60), the view's flag (+0x04: the player is on a road of kind 4 / 5) and FUN_00504150's
    /// accumulator DAT_0061B190.
    spawn_list: Vec<u16>,
    scan_cursor: usize,
    graph_frame: u32,
    on_highway: bool,
    list_accum: f32,
    /// The spawner's walk over the list (manager +0xAC cursor, +0xB4 pass count).
    walk_cursor: usize,
    walk_pass: u32,
    /// FUN_0021D268's cursor (manager +0xAC) and the lane-change count (+0x110).
    lane_cursor: usize,
    lane_changes: usize,
    city: String,
    /// The race's controlled ambients and the scheduler's cursors for them.
    scripted: Vec<Scripted>,
    scripted_cursors: [usize; 2],
    /// Each race record's scripted car (None when its model did not load).
    ambient_slots: Vec<Option<usize>>,
}

impl TrafficModel {
    /// `<data>/<va>.glb` with its bound (`vehicle/<va>/bound/*.bnd`), skeleton and `.vehicle` tune, sized as the pool
    /// set-up FUN_0021F988 does; no instances yet. None when the model was not exported.
    fn load(assets: &Path, data: &Path, name: &str, packed: &[mc3_assets::traffic::PackedPool]) -> anyhow::Result<Option<TrafficModel>> {
        use anyhow::Context;
        let glb = data.join(format!("{name}.glb"));
        let Ok(mut scene) = mc3_assets::Scene::load(&glb) else {
            log::warn!("traffic: no model {}", glb.display());
            return Ok(None);
        };
        // The bound file is named by the model's `.type` (`bound.bnd`, `root_bound_bound.bnd`, …): the folder's
        // first `.bnd`.
        let dir = assets.join("vehicle").join(name).join("bound");
        let bnd = std::fs::read_dir(&dir)
            .with_context(|| format!("reading {}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "bnd"))
            .with_context(|| format!("no .bnd in {}", dir.display()))?;
        let text = mc3_assets::overlay::read_to_string(&bnd).with_context(|| format!("reading {}", bnd.display()))?;
        let (lo, hi) = mc3_assets::train::bound_box(&text).context("bound without vertices")?;
        // +0x298: the packed pool's (the run-time value, every pool has one); without the pack, −z of the skeleton's
        // `whl_l0` as the set-up FUN_0021F888 computes it (0 when the model has no such bone; only the 18-wheelers
        // and the cement truck have one, GU-38).
        let skel = assets.join("vehicle").join(name).join(format!("{name}.skel"));
        let packed_pool = packed.iter().find(|p| p.name.eq_ignore_ascii_case(name));
        let axle = match packed_pool {
            Some(p) => p.axle,
            None => mc3_assets::overlay::read_to_string(&skel).ok().and_then(|t| bone_offset(&t, "whl_l0")).map_or(0.0, |o| -o.z),
        };
        // The packed pool's SpeedCoeff (+0x8C, the value the game runs with; Tokyo's va_bus_t has no .vehicle file
        // but its pool holds 1.0), else the tune file's.
        let tune = assets.join("tune").join("traffic").join(format!("{name}.vehicle"));
        let speed_coeff = packed_pool.map(|p| p.speed_coeff).or_else(|| {
            mc3_assets::overlay::read(&tune).ok().and_then(|t| VehicleTune::parse(&String::from_utf8_lossy(&t)).ok()).map(|t| t.speed_coeff)
        });
        let Some(speed_coeff) = speed_coeff else { anyhow::bail!("{name}: no packed pool and no tune") };
        let base: Vec<Mat4> = scene.instances.iter().map(|i| i.transform).collect();
        let template = std::mem::take(&mut scene.instances);
        let (half_length, half_width) = ((hi.z - lo.z) * 0.5, (hi.x - lo.x) * 0.5);
        let radius = (half_length * half_length + half_width * half_width).sqrt();
        Ok(Some(TrafficModel { name: name.to_owned(), scene, base, template, id: None, front: -lo.z, radius, axle, half_width, half_length, speed_coeff, size: 0, first_slot: 0, scripted: Vec::new() }))
    }
}

impl CityTraffic {
    /// Loads `<assets>/city/<city>/<city>_city.aib`, `<assets>/tune/traffic/<city>/<city>_<time>.density`, each
    /// pooled vehicle's `<data>/<va>.glb`, bound and `.vehicle` tune. None when the city has no density file.
    pub fn load(assets: &Path, data: &Path, city: &str, time: &str) -> anyhow::Result<Option<CityTraffic>> {
        let density_path = assets.join("tune").join("traffic").join(city).join(format!("{city}_{time}.density"));
        if !density_path.exists() {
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
        let mut rand = Lcg::default();
        let mut models = Vec::new();
        let mut cars = Vec::new();
        for row in density.vehicles.iter().filter(|v| v.pool_size > 0) {
            let Some(mut m) = TrafficModel::load(assets, data, &row.name, &packed)? else { continue };
            let size = row.pool_size as usize;
            m.scene.instances = (0..size).flat_map(|_| m.template.iter().cloned()).collect();
            m.size = size;
            m.first_slot = cars.len();
            let pool = models.len();
            // The slot constructor (FUN_002234A8) draws +0xC8 once per slot.
            cars.extend((0..size).map(|_| Car { pool, offset: rand.next01(), ..Default::default() }));
            models.push(m);
        }
        let edge_occupied = vec![0; graph.edges.len()];
        let road_occupied = vec![0.0; graph.roads.len()];
        let signal_state = graph.signals.iter().map(|s| s.state).collect();
        let controllers = graph
            .controllers
            .iter()
            .map(|c| Controller { timer: -1000.0, green_ends: true, current: 0, mode: if matches!(c.signals.len(), 1 | 5) { -1 } else { 1 } })
            .collect();
        let held = vec![false; graph.vertices.len()];
        log::info!("{city}: traffic {} pools, {} cars", models.len(), cars.len());
        Ok(Some(CityTraffic { road_density: ROAD_DENSITY, graph, models, density, road_area, cars, edge_occupied, road_occupied, signal_state, controllers, held, rand, accumulator: 0.0, clock: 0.0, cursors: [0, 0], lane_cursor: 0, lane_changes: 0, attempts: INITIAL_ATTEMPTS, player: None, others: Vec::new(), spawn_list: Vec::new(), scan_cursor: 0, graph_frame: 0, on_highway: false, list_accum: 0.0, walk_cursor: 0, walk_pass: 0, scripted: Vec::new(), scripted_cursors: [0, 0], ambient_slots: Vec::new(), city: city.to_owned() }))
    }

    /// Runs the traffic at the game's frame rate around `focus` (the player car or camera); `player` is the player
    /// car's position, an obstacle for spawning.
    /// `speed` is the player car's speed (m/s), None without a car.
    /// `others` are the non-traffic grid objects besides the player car (train carriages, opponent racers).
    pub fn tick(&mut self, dt: f32, focus: Vec3, forward: Vec3, player: Option<PlayerObstacle>, speed: Option<f32>, others: Vec<PlayerObstacle>) {
        self.others = others;
        let ahead = Vec3::new(forward.x, 0.0, forward.z).try_normalize().unwrap_or(Vec3::ZERO);
        let ahead = ahead * VIEW_AHEAD_TIME * speed.unwrap_or(VIEW_DEFAULT_SPEED);
        // The view's own position (FUN_0021B1E8's distances) and its circles' centre 75 m ahead.
        let view = focus;
        let focus = focus + ahead;
        self.accumulator = (self.accumulator + dt).min(0.25);
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            self.clock += STEP;
            self.update_signals(STEP);
            self.player = player;
            // FUN_00502CD0 (the graph update, after the signals): the counter +0x60 counts up and on even counts the
            // +0x5C object's vt+0x10 (FUN_005000B0 → vt+0x18) scans more roads.
            self.graph_frame = self.graph_frame.wrapping_add(1);
            if self.graph_frame & 1 == 0 {
                self.scan_roads(focus);
            }
            self.spawn(view, focus, player);
            self.lane_decisions();
            self.update_cars(view, focus);
            self.update_scripted(view);
        }
    }

    /// Adds a race's controlled ambients (FUN_0021A678 at the race start): every record's car is placed by its slot
    /// reset (FUN_00230440 → FUN_00223F08: the record's point and direction, the car at point − direction · pool
    /// +0x298, FUN_00224418). A car stands there until its slot starts it on its path (+0xB8 = 0: its first tick,
    /// FUN_00226C80 → FUN_002258F0, zeroes its speed and FUN_002261F0 does not move it); the start (slot states
    /// 2 → 3 → 4 → 5 on a race trigger or at once) and the path / road driving are not ported (GU-72), so every
    /// car stands. Call before the models are uploaded: each car adds one copy of its model's instances.
    pub fn add_scripted(&mut self, assets: &Path, data: &Path, ambients: &[mc3_assets::race::ControlledAmbient]) -> anyhow::Result<()> {
        let packed = mc3_assets::overlay::read(assets.join("resources").join("city").join(format!("{}_traffic.pck", self.city)))
            .ok()
            .and_then(|b| mc3_assets::traffic::packed_pools(&b).ok())
            .unwrap_or_default();
        for a in ambients {
            self.ambient_slots.push(None);
            let pool = match self.models.iter().position(|m| m.name.eq_ignore_ascii_case(&a.vehicle)) {
                Some(p) => p,
                None => {
                    let Some(mut m) = TrafficModel::load(assets, data, &a.vehicle, &packed)? else { continue };
                    m.first_slot = self.cars.len();
                    self.models.push(m);
                    self.models.len() - 1
                }
            };
            let m = &mut self.models[pool];
            let heading = a.direction.try_normalize().unwrap_or(Vec3::Z);
            let car = Car { active: true, pool, position: a.position - heading * m.axle, heading, ..Default::default() };
            m.scripted.push(self.scripted.len());
            let copy = m.template.clone();
            m.scene.instances.extend(copy);
            *self.ambient_slots.last_mut().unwrap() = Some(self.scripted.len());
            self.scripted.push(Scripted { home: car.position, car, wrecked: a.wrecked, parked: a.parked, started: false });
        }
        if !ambients.is_empty() {
            log::info!("race: {} controlled ambients placed", self.scripted.len());
        }
        Ok(())
    }

    /// A trigger event's action on record `index` (kind 10, race.md "Triggers"): `Remove` takes a car in the world
    /// out (FUN_00223DA0: +0xB9 = 0), `Place` puts it back at its slot reset's pose (FUN_00230440; the wrecked hazards
    /// come back with the tick), `Start` marks it started (FUN_002304C8: slot states 2 → 3 → 4 → 5 and the path start
    /// FUN_00226AA8, whose driving is not ported, GU-72).
    pub fn ambient_action(&mut self, action: crate::triggers::Action) {
        use crate::triggers::Action;
        let slot = |i: usize| self.ambient_slots.get(i).copied().flatten();
        match action {
            Action::Remove(i) => {
                if let Some(k) = slot(i) {
                    self.scripted[k].car.active = false;
                }
            }
            Action::Place(i) => {
                if let Some(k) = slot(i) {
                    let s = &mut self.scripted[k];
                    (s.car.position, s.car.active, s.car.speed) = (s.home, true, 0.0);
                }
            }
            Action::Start(i, by) => {
                if let Some(k) = slot(i) {
                    let s = &mut self.scripted[k];
                    if !s.started {
                        log::info!("race: controlled ambient {i} started by {by:?} (its path drive is not ported)");
                    }
                    s.started = true;
                }
            }
            Action::Other { .. } => {}
        }
    }

    /// The race records' cars in the world (for the logs and tests).
    pub fn ambients_present(&self) -> usize {
        self.scripted.iter().filter(|s| s.car.active).count()
    }

    /// FUN_0022EBA0 over the scripted array: level 0–1 cars every frame, level 2 and levels 3–4 in round-robin groups
    /// of at most n and n / 2 cars. A standing car's tick (FUN_0022E8F0 → FUN_00226EE0, speed below 0.1; the first
    /// tick's FUN_00226C80 does the same) acts only while its level is below 4: +0x152 keeps bit 0 (FUN_00227E70 is
    /// empty, so no brake lights) and, when wrecked, bits 1 and 2 are set and bit 0 toggles each time the blink
    /// counter +0x153, advanced by (int)(dt · 750), wraps (FUN_00226BD0); then the level is re-measured
    /// (FUN_00224358).
    fn update_scripted(&mut self, view: Vec3) {
        let n = self.scripted.len();
        if n == 0 {
            return;
        }
        let clock = self.clock;
        let tick = |s: &mut Scripted| {
            let dt = (clock - s.car.last).max(STEP);
            s.car.last = clock;
            if s.car.level < 4 {
                s.car.signal &= 1;
            }
            if s.wrecked && s.car.level < 4 {
                s.car.signal |= 6;
                let k = s.car.blink as i32 + (dt * 750.0) as i32;
                s.car.blink = k as u8;
                if 0xFF < k {
                    s.car.signal ^= 1;
                }
            }
            let p = s.car.position;
            let d2 = (p.x - view.x).powi(2) + (p.z - view.z).powi(2);
            s.car.level = LEVEL_BANDS.iter().take_while(|&&b| b <= d2).count() as u8;
        };
        for s in self.scripted.iter_mut().filter(|s| s.car.active && s.car.level < 2) {
            tick(s);
        }
        for (g, wanted, limit) in [(0usize, 2u8..=2u8, n), (1usize, 3u8..=4u8, n / 2)] {
            let (mut done, mut visited) = (0, 0);
            let mut k = self.scripted_cursors[g] % n;
            let mut last = k;
            while visited < n && done < limit {
                if self.scripted[k].car.active && wanted.contains(&self.scripted[k].car.level) {
                    tick(&mut self.scripted[k]);
                    done += 1;
                    last = k;
                }
                k = (k + 1) % n;
                visited += 1;
            }
            self.scripted_cursors[g] = (last + 1) % n;
        }
    }

    /// FUN_0022EBA0: cars of level 0–1 tick every frame; level 2 and levels 3–4 tick in two round-robin groups of at
    /// most the pool total (+0x84) and half of it (+0x88) cars per frame (FUN_0021C4A0 sets both from +0x12C), each
    /// with its own elapsed time; then the level is re-measured (FUN_00224358). A group visits at most every car once
    /// from its cursor (+0x8C / +0x90), and the cursor moves to one past the last car it ticked (or stays when none).
    fn update_cars(&mut self, view: Vec3, centre: Vec3) {
        let n = self.cars.len();
        if n == 0 {
            return;
        }
        let limits = [n, n / 2];
        let tick = |me: &mut Self, i: usize| {
            let dt = (me.clock - me.cars[i].last).max(STEP);
            me.cars[i].last = me.clock;
            me.drive(i, dt, centre);
            if me.cars[i].active {
                let p = me.cars[i].position;
                let d2 = (p.x - view.x).powi(2) + (p.z - view.z).powi(2);
                me.cars[i].level = LEVEL_BANDS.iter().take_while(|&&b| b <= d2).count() as u8;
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
            let i = self.lane_cursor;
            let c = &self.cars[i];
            if !c.active || c.level >= 3 || c.lane.is_some() {
                continue;
            }
            let e = &self.graph.edges[c.edge as usize];
            if e.flags & 0x10 != 0 || (e.left_lane().is_none() && e.right_lane().is_none()) {
                continue;
            }
            let road = &self.graph.roads[e.road as usize];
            let merge = (road.kind == 4 || road.kind == 5) && e.right_lane().is_none() && e.left_lane().is_some();
            let here = self.graph.edge_point(c.edge, c.t);
            let probe = here + c.heading * 40.0;
            let blocker = self.blocker(i, 80.0 * 80.0, probe, c.edge, c.next);
            if !merge && blocker.is_none() {
                continue;
            }
            let extra = 30.0 + 20.0 * self.rand.next01() + self.models[c.pool].speed_coeff * c.speed * LANE_SPEED_TIME;
            let target = c.t + extra / self.tangent(c.edge, c.t).length().max(1e-3);
            if target >= 1.0 {
                continue;
            }
            if let Some(b) = blocker
                && c.speed * c.speed - self.cars[b].speed * self.cars[b].speed < 100.0
            {
                continue;
            }
            let (left, right) = (e.left_lane(), e.right_lane());
            for (angle, lane) in [(std::f32::consts::FRAC_PI_2, left), (-std::f32::consts::FRAC_PI_2, right)] {
                if self.cars[i].lane.is_some() {
                    break;
                }
                if let Some(lane) = lane {
                    self.try_lane(i, angle, lane, target);
                }
            }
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
        let here = self.graph.edge_point(c.edge, c.t);
        let probe = here + side * width;
        let r = 6.0 * self.models[c.pool].radius;
        let Some(near) = self.graph.nearest_edge(probe) else { return };
        let near_next = self.graph.first_edge_from(self.graph.edges[near as usize].to);
        if self.blocker(i, r * r, probe, near, near_next).is_some() {
            return;
        }
        // FUN_0022A428: no next edge for the lane removes the car.
        let lane_next = self.next_edge(lane);
        if lane_next.is_none() {
            return;
        }
        let p1 = self.graph.edge_point(lane, target);
        let mut change = LaneChange::new(here, h, p1, self.tangent(lane, target));
        change.target_t = target;
        change.left = 0.0 < angle;
        let old = c.edge as usize;
        self.detach(i, old as u16);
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
        for (c, ctl) in self.controllers.iter_mut().zip(&self.graph.controllers) {
            c.timer -= dt;
            if c.timer > 0.0 || ctl.green < 0.0 || ctl.signals.is_empty() {
                continue;
            }
            let sig = |k: usize| ctl.signals[k] as usize;
            let n = ctl.signals.len();
            if c.mode < 0 {
                if c.green_ends {
                    for k in 0..n {
                        self.signal_state[sig(k)] = if k == c.current { AMBER } else { RED_HOLD };
                    }
                    c.timer = ctl.amber;
                } else {
                    c.current = (c.current + 1) % n;
                    for k in 0..n {
                        self.signal_state[sig(k)] = if k == c.current { GREEN } else { RED };
                    }
                    c.timer = ctl.green;
                }
            } else {
                // Groups: signals 0 and 1 against the rest (2 signals: 0 against 1); mode 1 = the first group green.
                let in_first = |k: usize| if n == 2 { k == 0 } else { k < 2 };
                let first_green = c.mode == 1;
                if c.green_ends {
                    for k in 0..n {
                        self.signal_state[sig(k)] = if in_first(k) == first_green { AMBER } else { RED_HOLD };
                    }
                    c.timer = ctl.amber;
                } else {
                    c.mode = if first_green { 2 } else { 1 };
                    for k in 0..n {
                        self.signal_state[sig(k)] = if in_first(k) == !first_green { GREEN } else { RED };
                    }
                    c.timer = ctl.green;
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

    /// A road's bounding circle (road +0x08 centre x / z, radius +0x18) overlaps the view circle of radius `r` at `c`:
    /// not (r + R)² < d² (the region's vt+0x18, FUN_00501200).
    fn road_overlaps(&self, road: usize, c: Vec3, r: f32) -> bool {
        let rd = &self.graph.roads[road];
        let (dx, dz) = (c.x - rd.unknown_08[0], c.z - rd.unknown_08[1]);
        (r + rd.unknown_18).powi(2) >= dx * dx + dz * dz
    }

    /// The list filter FUN_00500070 for the graph's object (+0 = 0): road kinds 0, 4 and 5.
    fn listable(&self, road: usize) -> bool {
        matches!(self.graph.roads[road].kind, 0 | 4 | 5)
    }

    /// FUN_00504150: a road is listed when its free capacity (+0x28 − +0x24) is at least 2.75; an empty road (+0x24 = 0)
    /// adds its capacity to DAT_0061B190 and is listed each time that reaches 2.75 (which takes 2.75 off).
    fn has_room(&mut self, road: usize) -> bool {
        let capacity: f32 = self.graph.roads[road].edges.iter().map(|&e| self.graph.edges[e as usize].length()).sum::<f32>() * self.road_density;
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
    fn rebuild_list(&mut self, view: Vec3) {
        self.spawn_list.clear();
        for road in 0..self.graph.roads.len() {
            if self.listable(road) && self.road_overlaps(road, view, VIEW_NEAR) {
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
    fn scan_roads(&mut self, focus: Vec3) {
        let n = self.graph.roads.len();
        let r = &self.graph.routing;
        self.on_highway = r.width as usize * r.height as usize > 0
            && self.player.and_then(|p| self.graph.nearest_road(p.position, f32::MAX, false, ROAD_TOLERANCE)).is_some_and(|k| matches!(self.graph.roads[k as usize].kind, 4 | 5));
        if self.scan_cursor >= n {
            self.restart_scan();
        }
        let mut tested = 0;
        while self.scan_cursor < n && tested < SCAN_BUDGET {
            let road = self.scan_cursor;
            if self.listable(road) {
                let highway = matches!(self.graph.roads[road].kind, 4 | 5);
                if highway == self.on_highway {
                    tested += 1;
                    if self.road_overlaps(road, focus, SPAWN_RADIUS) && self.has_room(road) {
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
    fn spawn(&mut self, view: Vec3, _focus: Vec3, player: Option<PlayerObstacle>) {
        let budget = self.attempts;
        let first = budget == INITIAL_ATTEMPTS;
        self.attempts = SPAWN_ATTEMPTS;
        if self.active_count() >= ACTIVE_LIMIT_ONE_PLAYER || self.models.is_empty() {
            return;
        }
        if first {
            self.rebuild_list(view);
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
                && self.place_on_road(pool, road, view, _focus, player, !first)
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
    fn place_on_road(&mut self, pool: usize, road: u16, view: Vec3, focus: Vec3, player: Option<PlayerObstacle>, view_test: bool) -> bool {
        let r = &self.graph.roads[road as usize];
        let n = r.edges.len();
        if n == 0 {
            return false;
        }
        // FUN_0021B980: a road whose capacity (+0x28 = the sum of its edge lengths × +0x20, FUN_00504288) minus its
        // occupied length (+0x24) is under one car length (2 · pool +0x268) takes no car.
        let capacity: f32 = r.edges.iter().map(|&e| self.graph.edges[e as usize].length()).sum::<f32>() * self.road_density;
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
            if self.edge_occupied[edge as usize] as f32 * 0.1 >= e.length() * self.road_density {
                continue;
            }
            // FUN_0021BC88: with the view test, the edge's points at t = 0, 1 and 0.5 must lie outside view circle 0
            // (175 m around the view) and inside circle 2 (350 m around the point 75 m ahead); an end inside circle 0's
            // limit but outside circle 2 narrows the range to its other half; no such point skips the edge.
            let (mut lo, mut hi) = (0.1f32, 0.9f32);
            if view_test {
                let mut count = 0;
                for (k, st) in [0.0f32, 1.0, 0.5].into_iter().enumerate() {
                    let q = self.graph.edge_point(edge, st);
                    let near = (q.x - view.x).powi(2) + (q.z - view.z).powi(2);
                    if near <= VIEW_NEAR * VIEW_NEAR {
                        continue;
                    }
                    let far = (q.x - focus.x).powi(2) + (q.z - focus.z).powi(2);
                    if far > DESPAWN_RADIUS * DESPAWN_RADIUS {
                        match k {
                            0 => lo = 0.5,
                            1 => hi = 0.5,
                            _ => {}
                        }
                    } else {
                        count += 1;
                    }
                }
                if count == 0 {
                    continue;
                }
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
                let blocked = self.spawn_blocked(pool, edge, t, p, player);
                if blocked {
                    continue;
                }
                return self.start(pool, edge, t);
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
    fn start(&mut self, pool: usize, edge: u16, t: f32) -> bool {
        let m = &self.models[pool];
        let Some(slot) = (m.first_slot..m.first_slot + m.size).find(|&i| !self.cars[i].active) else { return false };
        let Some(next) = self.next_edge(edge) else { return false };
        // +0x17A: tint 0 with probability 0.6, else 1 + rand % 3 (both from the shared rand DAT_006D5558).
        let mut rand = crate::sound::GameRand::shared();
        let tint = if (rand.next() as f32) * 3.0517578e-05 < 0.6 { 0 } else { (rand.next() % 3) as u8 + 1 };
        let c = &mut self.cars[slot];
        c.active = true;
        c.tint = tint;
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

    /// FUN_00224D70: the outgoing edge of the end vertex with the most free capacity.
    fn next_edge(&self, edge: u16) -> Option<u16> {
        let e = &self.graph.edges[edge as usize];
        let v = &self.graph.vertices[e.to as usize];
        let range = v.first_edge..v.first_edge + v.edge_count as u16;
        if v.edge_count == 1 {
            return Some(v.first_edge);
        }
        let usable = |k: u16| self.graph.edges[k as usize].flags & 0x22 == 0;
        range
            .clone()
            .filter(|&k| usable(k))
            .max_by(|&a, &b| {
                let free = |k: u16| self.graph.edges[k as usize].length() * self.road_density - self.edge_occupied[k as usize] as f32 * 0.1;
                free(a).total_cmp(&free(b))
            })
            .or_else(|| range.clone().find(|&k| self.graph.edges[k as usize].flags & 0x20 == 0))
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

    fn remove(&mut self, i: usize) {
        let e = self.cars[i].edge as usize;
        self.detach(i, e as u16);
        self.cars[i].active = false;
    }

    /// FUN_00226C80: braking behind the car ahead (FUN_00225750), cruise / stop lines (FUN_00225A08), advance
    /// (FUN_00225C98) and pose.
    fn drive(&mut self, i: usize, dt: f32, focus: Vec3) {
        if self.cars[i].position.distance(focus) > DESPAWN_RADIUS {
            self.remove(i);
            return;
        }
        let pool = self.cars[i].pool;
        let radius = self.models[pool].radius;
        let mut braking = false;
        // FUN_00225450: corridor half-width w = pool +0x264 + 0.2, range L = 3 + pool +0x260 + v² / (2 · 35.7632) + 5
        // (at most 40 m); the direction is towards FUN_00226730's look-ahead point (GU-38: the car's heading here).
        // FUN_00225648 / FUN_002251B0: the nearest object within 5 m in height whose forward distance f along the
        // direction is below L and whose lateral offset is below w + its oriented half extents across the direction;
        // the braking distance is f.
        let pos = self.cars[i].position;
        let dir = self.look_direction(i);
        let v = self.cars[i].speed;
        let m = &self.models[pool];
        let w = m.half_width + CORRIDOR_MARGIN;
        let range = (GAP_MARGIN + m.front + v * v * -0.5 / MAX_DECEL + 5.0).min(40.0);
        let mut best = range * range;
        let mut obstacle: Option<(f32, f32)> = None;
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
                obstacle = Some((best, q.radius));
            }
        }
        for (j, c) in self.cars.iter().enumerate() {
            if j == i || !c.active || (c.position.y - pos.y).abs() >= 5.0 {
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
                obstacle = Some((best, om.radius));
            }
        }
        if let Some((d2, r)) = obstacle {
            let v = self.cars[i].speed;
            if v > 0.0 {
                let g = d2.sqrt() - radius - r - GAP_MARGIN;
                let mut a = if g > 1.0 { -0.5 * v * v / g } else { MAX_DECEL };
                if a < BRAKE_THRESHOLD {
                    a = a.max(MAX_DECEL);
                    braking = true;
                    let c = &mut self.cars[i];
                    c.speed += a * dt;
                    if c.speed < STOP_SPEED {
                        c.speed = 0.0;
                    }
                }
            }
        }
        if !braking {
            self.cruise(i, dt);
        }
        self.advance(i, dt);
        self.lamp_state(i, braking, dt);
    }

    /// FUN_00226650(car, braking): +0x154 counts the frames braking in a row up to 8 (0 when not braking) and bit 3 of
    /// +0x152 is set at 8; bits 1 / 2 follow the lane change (+0x158 = 2 / 3); while changing lanes the blink counter
    /// +0x153 adds DAT_006157C8 = (int)(dt · 750) (FUN_0021C4A0) and bit 0 toggles each time it wraps (FUN_0021DBC8).
    fn lamp_state(&mut self, i: usize, braking: bool, dt: f32) {
        let c = &mut self.cars[i];
        c.brake_frames = if braking { (c.brake_frames + 1).min(8) } else { 0 };
        let side = c.lane.map(|l| if l.left { 2u8 } else { 4 });
        c.signal = (c.signal & 1) | if c.brake_frames == 8 { 8 } else { 0 } | side.unwrap_or(0);
        if side.is_some() {
            let n = c.blink as i32 + (dt * 750.0) as i32;
            c.blink = n as u8;
            if 0xFF < n {
                c.signal ^= 1;
            }
        }
    }

    /// The active cars' lamps: (model, world matrix, +0x152 bits, +0x17A tint, tail lights drawn): the pooled cars,
    /// then the scripted ones (a `Parked` record's car has no tail lights: FUN_0022AEC8's car +0xB4 → +4 → +0x82
    /// test; tint 0 from the slot constructor FUN_002234A8).
    pub fn lamp_cars(&self) -> Vec<(usize, Mat4, u8, u8, bool)> {
        let pooled = self.cars.iter().filter(|c| c.active).map(|c| (c.pool, basis(c.heading, c.position), c.signal, c.tint, true));
        let scripted = self.scripted.iter().filter(|s| s.car.active).map(|s| (s.car.pool, basis(s.car.heading, s.car.position), s.car.signal, s.car.tint, !s.parked));
        pooled.chain(scripted).collect()
    }

    /// FUN_00226730: the look-ahead point s = max(5, 0.625 v) ahead. Within the edge it is the curve point plus s along
    /// the heading; past the edge's end it is the next edge's curve point at the carried-over parameter (clamped to 1).
    /// On edges with flag 0x10 the point is on the car's copy of the edge curve (FUN_0022A848 / FUN_0022A8D0 evaluate
    /// the cubic FUN_00224FC8 copies from the edge) at t'.
    fn look_direction(&self, i: usize) -> Vec3 {
        let c = &self.cars[i];
        let heading = Vec3::new(c.heading.x, 0.0, c.heading.z).try_normalize().unwrap_or(Vec3::Z);
        let s = (LOOK_TIME * c.speed).max(5.0);
        let t = c.t + s / self.tangent(c.edge, c.t).length().max(1e-3);
        if t <= 1.0 {
            if self.graph.edges[c.edge as usize].flags & 0x10 == 0 {
                return heading;
            }
            let here = self.graph.edge_point(c.edge, c.t);
            let point = self.graph.edge_point(c.edge, t);
            return Vec3::new(point.x - here.x, 0.0, point.z - here.z).try_normalize().unwrap_or(heading);
        }
        let Some(next) = c.next else { return heading };
        let len = self.graph.edges[c.edge as usize].length();
        let next_len = self.graph.edges[next as usize].length().max(1e-3);
        let point = self.graph.edge_point(next, ((t - 1.0) * len / next_len).min(1.0));
        let here = self.graph.edge_point(c.edge, c.t);
        Vec3::new(point.x - here.x, 0.0, point.z - here.z).try_normalize().unwrap_or(heading)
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
            lc.s += dist / lc.tangent(lc.s).length().max(1e-3);
            let pool = self.cars[i].pool;
            let axle = self.models[pool].axle;
            if lc.s >= 1.0 {
                let len = self.graph.edges[self.cars[i].edge as usize].length().max(1e-3);
                let c = &mut self.cars[i];
                c.t = (lc.target_t + (lc.s - 1.0) * lc.len / len).min(1.0);
                c.lane = None;
                self.pose(i);
            } else {
                let p = lc.point(lc.s);
                let dir = lc.tangent(lc.s).try_normalize().unwrap_or(self.cars[i].heading);
                let c = &mut self.cars[i];
                c.lane = Some(lc);
                c.heading = dir;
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
            let after = self.next_edge(next);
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

    /// The active cars' slots (stable while a car lives, as the game's object pointers) and positions.
    pub fn car_positions(&self) -> Vec<(usize, Vec3)> {
        self.cars.iter().enumerate().filter(|(_, c)| c.active).map(|(i, c)| (i, c.position)).collect()
    }

    pub fn instance_transforms(&self, model: usize) -> Vec<Mat4> {
        let m = &self.models[model];
        (m.first_slot..m.first_slot + m.size)
            .map(|i| &self.cars[i])
            .chain(m.scripted.iter().map(|&k| &self.scripted[k].car))
            .flat_map(|c| {
                let world = if c.active { basis(c.heading, c.position) } else { Mat4::ZERO };
                m.base.iter().map(move |b| if c.active { world * *b } else { Mat4::ZERO })
            })
            .collect()
    }

    pub fn active_cars(&self) -> usize {
        self.active_count()
    }
}

/// A bone's model-space position in a `.skel` file: the sum of the `offset` lines of the bone and its parents (the
/// traffic skeletons' eulers are 0 along these chains).
fn bone_offset(text: &str, name: &str) -> Option<Vec3> {
    let mut stack: Vec<(String, Vec3)> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(head) = l.strip_suffix('{') {
            let bone = head.split_whitespace().nth(1).unwrap_or("").to_owned();
            stack.push((bone, Vec3::ZERO));
        } else if l == "}" {
            stack.pop();
        } else if let Some(rest) = l.strip_prefix("offset") {
            let v: Vec<f32> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if let (Some(top), [x, y, z, ..]) = (stack.last_mut(), v.as_slice()) {
                top.1 = Vec3::new(*x, *y, *z);
            }
            if stack.last().is_some_and(|(b, _)| b == name) {
                return Some(stack.iter().map(|(_, o)| *o).sum());
            }
        }
    }
    None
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
fn basis(dir: Vec3, origin: Vec3) -> Mat4 {
    let z = (-dir).try_normalize().unwrap_or(Vec3::Z);
    let x = Vec3::new(z.z, 0.0, -z.x).try_normalize().unwrap_or(Vec3::X);
    let y = z.cross(x);
    Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), Vec4::new(origin.x, origin.y, origin.z, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Atlanta midnight: traffic spawns around a road position and keeps to the road graph.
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
    fn skeleton_bone_offsets_sum_down_the_chain() {
        let skel = "NumBones 3\nbone0 vroot {\n\toffset 0 1 0\n\tbone1 wheels {\n\t\toffset 0 0 0\n\t\tbone2 whl_l0 {\n\t\t\toffset -0.9 0.5 -5.2\n\t\t}\n\t}\n}\n";
        assert_eq!(bone_offset(skel, "whl_l0"), Some(Vec3::new(-0.9, 1.5, -5.2)));
        assert_eq!(bone_offset(skel, "whl_0"), None);
    }

    #[test]
    fn atlanta_traffic_spawns_and_drives() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let loaded = CityTraffic::load(&root.join("assets"), &root.join("engine"), "atlanta", "midnight");
        if let Err(e) = &loaded {
            panic!("{e:#}");
        }
        let Ok(Some(mut t)) = loaded else { return };
        assert!(!t.models.is_empty());
        let focus = t.graph.edge_point(t.graph.roads.iter().find(|r| r.kind == 0 && !r.edges.is_empty()).unwrap().edges[0], 0.5);
        for _ in 0..3600 {
            t.tick(STEP, focus, Vec3::ZERO, None, None, Vec::new());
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
    }
}

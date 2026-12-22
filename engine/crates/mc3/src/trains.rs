//! Trains (F-43): tracks built from the road graph's railway roads, and trains that run along them, brake to a
//! stop at the end of the line, wait, and run back. See docs/formats/trains.md for the addresses.

use mc3_assets::fs::OnDisk as _;
use glam::{Mat4, Vec3, Vec4};
use mc3_assets::roadgraph::RoadGraph;
use mc3_assets::train::TrainDef;

/// Gap between consecutive cars, metres (DAT_006157A4; car spacing = 2 × half-length + this, FUN_00213BD0).
pub const CAR_GAP: f32 = 0.73;
/// Fixed step the train update uses whatever the frame time (DAT_00618E20, FUN_00233568).
pub const STEP: f32 = 1.0 / 60.0;
/// Stop margin: braking aims to stop this far from the end of the line, and the train counts as stopped within
/// twice this (DAT_00615864).
const STOP_MARGIN: f32 = 1.5;
/// Below this speed the train does not move (FUN_00233568).
const MIN_MOVE_SPEED: f32 = 0.05;
/// Vertical tolerance when matching a position to a track edge (DAT_0061B17C).
const HEIGHT_TOLERANCE: f32 = 10.0;
/// The segment sound's pitch: 0.5 + speed / 70 (DAT_006157AC, DAT_006157B0; FUN_00214840).
const PITCH_BASE: f32 = 0.5;
const PITCH_SPEED: f32 = 70.0;

/// A segment's 3-D voice as built at the load (FUN_00214680 `Audio` → segment +0x2C, FUN_00214710 `HornAudio` →
/// +0x30; trains.md "Sounds"): the `.train` sound name (kept at +0x34 / +0x38, prefixed with the city's sound bank
/// at each placement, FUN_00213900) and the radii, 20 / 110 m by default (FUN_0044BC80), then the file's inner
/// (FUN_002147A0 / FUN_002147F0: with the current outer) and outer (FUN_002147C8 / FUN_00214818: with the current
/// inner).
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentSound {
    pub name: String,
    pub near: f32,
    pub far: f32,
}

impl SegmentSound {
    fn new(name: &str, inner: Option<f32>, outer: Option<f32>) -> SegmentSound {
        let mut s = SegmentSound { name: name.to_owned(), near: 0.0, far: 0.0 };
        s.radii(20.0, 110.0);
        if let Some(r) = inner {
            s.radii(r, s.far);
        }
        if let Some(r) = outer {
            s.radii(s.near, r);
        }
        s
    }

    /// FUN_0044BC80: an outer below the inner becomes 8 × the inner (the inner unchanged); otherwise the inner is at
    /// least 0.25.
    fn radii(&mut self, near: f32, far: f32) {
        if far < near {
            self.far = near * 8.0;
        } else {
            self.near = near.max(0.25);
            self.far = far;
        }
    }
}

/// A train segment's voice this frame (`CityTrains::voices`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrainVoice {
    /// (train, car, horn): the horn is segment +0x30, the other `Audio` +0x2C.
    pub key: (usize, usize, bool),
    /// `<bank>:<name>` (FUN_00213900, `%s:%s` at 0x63FF6E with FUN_00208448's bank).
    pub name: String,
    pub near: f32,
    pub far: f32,
    /// Voice +0x28: the `Audio` voice's from the train's speed, the horn's the voice default 1.
    pub pitch: f32,
    /// The segment instance's position (+0x34), where FUN_00213C08 puts the voice each frame.
    pub position: Vec3,
}

/// A track: a chain of road-graph edges (FUN_0022F700). Point i's previous and next points are i - 1 and i + 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub edges: Vec<u16>,
}

/// Builds the train tracks (FUN_00232CF8): for each railway road (kind 3) with fewer than two linked roads, every
/// edge that starts a run (FUN_00232C58) starts a track, which follows each end vertex's first outgoing edge
/// until a dead end or back to the start.
pub fn build_tracks(g: &RoadGraph) -> Vec<Track> {
    let next = |e: u16| g.first_edge_from(g.edges[e as usize].to);
    // FUN_00503FD0: the vertex has outgoing edges and is not the end of any edge of its first outgoing edge's road.
    let starts_run = |v: u16| {
        let Some(first) = g.first_edge_from(v) else { return false };
        let road = &g.roads[g.edges[first as usize].road as usize];
        !road.edges.iter().any(|&e| g.edges[e as usize].to == v)
    };
    // FUN_00232BF8: following the track from `e` reaches an edge of road `target`.
    let reaches = |start: u16, target: u16| {
        let mut e = start;
        loop {
            if g.edges[e as usize].road == target {
                return true;
            }
            match next(e) {
                Some(n) if n != start => e = n,
                _ => return false,
            }
        }
    };
    let mut starts = Vec::new();
    for road in &g.roads {
        if road.kind != 3 || road.links.len() >= 2 {
            continue;
        }
        for &e in &road.edges {
            let edge = &g.edges[e as usize];
            let own = &g.roads[edge.road as usize];
            if starts_run(edge.from) && (own.links.len() != 1 || reaches(e, own.links[0])) {
                starts.push(e);
            }
        }
    }
    starts
        .into_iter()
        .map(|s| {
            let mut edges = vec![s];
            let mut e = next(s);
            while let Some(n) = e {
                if n == s {
                    break;
                }
                edges.push(n);
                e = next(n);
            }
            Track { edges }
        })
        .collect()
}

/// Distance from `p` to the segment a-b as the track search measures it (FUN_005027E8 with both ends clamped):
/// beyond an end, the horizontal distance to that end; along the segment, the horizontal distance to the line
/// (with the direction normalised in 3D). Points more than 10 m above or below count as infinitely far.
fn segment_distance(a: Vec3, b: Vec3, p: Vec3) -> f32 {
    let d = b - a;
    let dd = d.length_squared();
    let t = if dd == 0.0 { 0.0 } else { -((a - p).dot(d)) / dd };
    let flat = |q: Vec3| ((q.x - p.x).powi(2) + (q.z - p.z).powi(2)).sqrt();
    if t < 0.0 {
        if (p.y - a.y).abs() < HEIGHT_TOLERANCE {
            return flat(a);
        }
    } else if t > 1.0 {
        if (p.y - b.y).abs() < HEIGHT_TOLERANCE {
            return flat(b);
        }
    } else if (p.y - (a.y + d.y * t)).abs() <= HEIGHT_TOLERANCE {
        let inv = if dd > 0.0 { 1.0 / dd.sqrt() } else { 0.0 };
        return (d.z * inv * (p.x - a.x) - d.x * inv * (p.z - a.z)).abs();
    }
    f32::MAX
}

/// FUN_0022F8F0: the track point whose edge's straight segment is nearest `p` (ties go to the later point; none
/// near gives the last) and that edge's to − from.
pub fn nearest_point(g: &RoadGraph, track: &Track, p: Vec3) -> (usize, Vec3) {
    let mut best = f32::MAX;
    let (mut point, mut dir) = (track.edges.len() - 1, Vec3::X);
    for (i, &e) in track.edges.iter().enumerate() {
        let edge = &g.edges[e as usize];
        let (a, b) = (g.vertices[edge.from as usize].position, g.vertices[edge.to as usize].position);
        let d = segment_distance(a, b, p);
        if d <= best {
            (best, point, dir) = (d, i, b - a);
        }
    }
    (point, dir)
}

/// A position along a track (0x24 bytes in the game: t, dt/dmetre, the curve's a and b, the track point).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub point: usize,
    pub t: f32,
    rate: f32,
}

/// Result of [`Cursor::advance`] (FUN_00234118).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advance {
    /// Ran off the end of the track; clamped there.
    End,
    /// Stayed on the same edge.
    Same,
    /// Moved onto the neighbouring edge.
    Moved,
    /// Moved onto the last edge in that direction.
    MovedToLast,
}

impl Cursor {
    /// FUN_00233F68: t per metre is 1 / edge length.
    fn new(g: &RoadGraph, track: &Track, point: usize, t: f32) -> Cursor {
        Cursor { point, t, rate: 1.0 / g.edges[track.edges[point] as usize].length() }
    }

    /// Moves `dist` metres along the track (negative = backwards), treating t as proportional to distance.
    pub fn advance(&mut self, g: &RoadGraph, track: &Track, dist: f32) -> Advance {
        let rate = self.rate;
        let t = self.t + dist * rate;
        self.t = t;
        if t > 1.0 {
            if self.point + 1 >= track.edges.len() {
                self.t = 1.0;
                return Advance::End;
            }
            self.point += 1;
            self.rate = 1.0 / g.edges[track.edges[self.point] as usize].length();
            self.t = ((t - 1.0) / rate) * self.rate;
            if self.point + 1 >= track.edges.len() { Advance::MovedToLast } else { Advance::Moved }
        } else if t < 0.0 {
            if self.point == 0 {
                self.t = 0.0;
                return Advance::End;
            }
            self.point -= 1;
            self.rate = 1.0 / g.edges[track.edges[self.point] as usize].length();
            self.t = (t / rate) * self.rate + 1.0;
            if self.point == 0 { Advance::MovedToLast } else { Advance::Moved }
        } else {
            Advance::Same
        }
    }

    pub fn position(&self, g: &RoadGraph, track: &Track) -> Vec3 {
        g.edge_point(track.edges[self.point], self.t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Stopped at the end of the line, waiting (0).
    Waiting,
    /// Accelerating / cruising (1).
    Running,
    /// Braking for the end of the line (2).
    Braking,
}

/// One car of a train.
#[derive(Clone, Debug)]
pub struct Car {
    /// Index into the caller's list of train models.
    pub model: usize,
    /// Half the model's bound length (z), FUN_0022FC50 / FUN_00213538.
    pub half_length: f32,
    pub reverse_draw: bool,
    pub position: Vec3,
    /// Pose of the car's origin (the front of the model, which extends along -z).
    pub matrix: Mat4,
    /// The pose before the last 60 Hz step, for render interpolation (E-04); None until the first step.
    pub prev_matrix: Option<Mat4>,
    /// Segment +0x2C (`Audio`) and +0x30 (`HornAudio`).
    pub sounds: [Option<SegmentSound>; 2],
}

impl Car {
    /// The draw matrix at `alpha` between the previous and current step (position lerped, rotation slerped);
    /// ReverseDraw cars are turned 180° about y and moved back by their bound's full length (FUN_00213F88).
    pub fn draw_matrix(&self, alpha: f32) -> Mat4 {
        let pose = match self.prev_matrix {
            Some(prev) if alpha < 1.0 => {
                let (_, r0, t0) = prev.to_scale_rotation_translation();
                let (_, r1, t1) = self.matrix.to_scale_rotation_translation();
                Mat4::from_rotation_translation(r0.slerp(r1, alpha), t0.lerp(t1, alpha))
            }
            _ => self.matrix,
        };
        if self.reverse_draw {
            pose * Mat4::from_translation(Vec3::new(0.0, 0.0, -2.0 * self.half_length)) * Mat4::from_rotation_y(std::f32::consts::PI)
        } else {
            pose
        }
    }
}

/// A train and its track follower (0x64-byte follower, FUN_00233218 defaults).
#[derive(Clone, Debug)]
pub struct Train {
    pub track: usize,
    pub cars: Vec<Car>,
    /// +0x08
    pub speed: f32,
    /// +0x0C, the `.train` Speed.
    pub max_speed: f32,
    /// +0x10, 3 m/s².
    pub accel_rate: f32,
    /// +0x14
    pub accel: f32,
    /// +0x18
    pub state: State,
    /// +0x1C: moving towards the end of the track (true) or its start.
    pub forward: bool,
    /// +0x20, the end of the line it is braking for.
    pub target: Vec3,
    /// +0x2C, 100 m.
    pub brake_distance: f32,
    /// +0x30, time the wait ends.
    pub wait_until: f32,
    /// +0x34, 4 s.
    pub wait_time: f32,
    cursors: Vec<Cursor>,
    tail: Cursor,
    /// The `Audio` voices' pitch (+0x28; 1 until the first move): each move (FUN_002335D0, also the placement's
    /// zero-length one) first sets it to 0.5 + speed / 70 on every segment (FUN_00233A70 → FUN_00214840).
    pub pitch: f32,
}

impl Train {
    /// Places a train (FUN_00231D98 → FUN_00233BB0): the first car at the track point nearest `def.position`,
    /// the others behind it towards the end of the track. `half_lengths[m]` is model m's half-length.
    pub fn new(g: &RoadGraph, tracks: &[Track], def: &TrainDef, models: &[String], half_lengths: &[f32], now: f32) -> Option<Train> {
        tracks.get(def.track)?;
        let cars = def
            .segments
            .iter()
            .map(|s| {
                let model = models.iter().position(|m| m.eq_ignore_ascii_case(&s.model))?;
                let sounds = [
                    s.audio.as_deref().map(|n| SegmentSound::new(n, s.audio_inner_radius, s.audio_outer_radius)),
                    s.horn_audio.as_deref().map(|n| SegmentSound::new(n, s.horn_inner_radius, s.horn_outer_radius)),
                ];
                Some(Car { model, half_length: half_lengths[model], reverse_draw: s.reverse_draw, position: Vec3::ZERO, matrix: Mat4::IDENTITY, prev_matrix: None, sounds })
            })
            .collect::<Option<Vec<_>>>()?;
        let mut train = Train {
            track: def.track,
            cars,
            speed: 0.0,
            max_speed: def.speed,
            accel_rate: 3.0,
            accel: 3.0,
            state: State::Running,
            forward: true,
            target: Vec3::ZERO,
            brake_distance: 100.0,
            wait_until: 0.0,
            wait_time: 4.0,
            cursors: Vec::new(),
            tail: Cursor { point: 0, t: 0.0, rate: 1.0 },
            pitch: 1.0,
        };
        train.place(g, tracks, def.position, true, now);
        Some(train)
    }

    /// FUN_00233BB0: speed 0, no wait, direction `forward` (+0x1C), the acceleration back to its rate, running; the
    /// first car at the track point nearest `position` and the others behind it towards the end of the track (for
    /// either direction), then a zero-length move (FUN_002335D0).
    pub fn place(&mut self, g: &RoadGraph, tracks: &[Track], position: Vec3, forward: bool, now: f32) {
        let track = &tracks[self.track];
        self.speed = 0.0;
        self.wait_until = 0.0;
        self.forward = forward;
        self.accel = self.accel_rate;
        self.set_state(State::Running, now);
        let (mut point, _) = nearest_point(g, track, position);
        let mut t = g.nearest_t(track.edges[point], position);
        let mut dist = 0.0;
        self.cursors.clear();
        for car in &mut self.cars {
            let mut c = Cursor::new(g, track, point, t);
            c.advance(g, track, dist);
            dist = car.half_length * 2.0 + CAR_GAP;
            point = c.point;
            t = c.t;
            self.cursors.push(c);
            // A placement is a jump: no previous pose to blend from.
            car.prev_matrix = None;
        }
        let mut tail = Cursor::new(g, track, point, t);
        tail.advance(g, track, dist - CAR_GAP);
        self.tail = tail;
        self.move_by(g, tracks, 0.0, now);
    }

    /// FUN_00233CE0
    fn set_state(&mut self, state: State, now: f32) {
        if self.state == state {
            return;
        }
        self.state = state;
        match state {
            State::Running => {
                self.speed = 0.0;
                self.accel = self.accel_rate;
            }
            State::Waiting => {
                self.accel = 0.0;
                self.speed = 0.0;
                self.wait_until = self.wait_time + now;
            }
            State::Braking => {}
        }
    }

    fn lead(&self) -> usize {
        if self.forward { self.cars.len() - 1 } else { 0 }
    }

    /// Per-frame update (FUN_002333C0); `now` is the game clock in seconds.
    pub fn update(&mut self, g: &RoadGraph, tracks: &[Track], now: f32) {
        let track = &tracks[self.track];
        if self.state == State::Braking {
            let d = self.cars[self.lead()].position.distance(self.target);
            if d < self.brake_distance {
                self.accel = -(self.speed * self.speed) / ((d - STOP_MARGIN) + (d - STOP_MARGIN));
            }
            if d < STOP_MARGIN + STOP_MARGIN {
                self.set_state(State::Waiting, now);
            }
        }
        if self.state == State::Waiting {
            if self.wait_until < now {
                let p = self.cursors[self.lead()].point;
                let more = if self.forward { p + 1 < track.edges.len() } else { p > 0 };
                if !more {
                    self.forward = !self.forward;
                }
                self.set_state(State::Running, now);
            }
        } else {
            // FUN_00233568 / FUN_00233D40
            self.speed = (self.speed + self.accel * STEP).clamp(0.0, self.max_speed);
            if self.speed >= MIN_MOVE_SPEED {
                self.move_by(g, tracks, STEP, now);
            }
        }
    }

    /// FUN_002335D0 / FUN_00233640: moves every car `speed × dt` metres and updates the poses; stops the train
    /// (waiting) when a car runs off the end of the track.
    fn move_by(&mut self, g: &RoadGraph, tracks: &[Track], dt: f32, now: f32) {
        // FUN_00233A70: the segments' sound pitch from the speed, before the move.
        self.pitch = PITCH_BASE + self.speed / PITCH_SPEED;
        let track = &tracks[self.track];
        let mut step = self.speed * dt;
        if !self.forward {
            step = -step;
        }
        let mut ok = true;
        for i in 0..self.cursors.len() {
            let r = self.cursors[i].advance(g, track, step);
            if r == Advance::End {
                ok = false;
            } else if self.state != State::Braking {
                let p = self.cursors[i].point;
                let more = if self.forward { p + 1 < track.edges.len() } else { p > 0 };
                if !more || r == Advance::MovedToLast {
                    let edge = &g.edges[track.edges[p] as usize];
                    let v = if self.forward { edge.to } else { edge.from };
                    self.target = g.vertices[v as usize].position;
                    self.set_state(State::Braking, now);
                }
            }
        }
        self.tail.advance(g, track, step);
        if !ok {
            self.speed = 0.0;
            self.set_state(State::Waiting, now);
            return;
        }
        // FUN_002337B8 / FUN_00233858
        for (car, c) in self.cars.iter_mut().zip(&self.cursors) {
            car.position = c.position(g, track);
        }
        let tail = self.tail.position(g, track);
        for i in 0..self.cars.len() {
            let behind = self.cars.get(i + 1).map(|c| c.position).unwrap_or(tail);
            let car = &mut self.cars[i];
            car.matrix = basis_from_direction(behind - car.position, car.position);
        }
    }

    /// Draw matrices of the cars: ReverseDraw cars are turned 180° about y and moved back by their bound's full
    /// length so they cover the same stretch of track (FUN_00213F88).
    pub fn draw_matrices(&self) -> impl Iterator<Item = (usize, Mat4)> + '_ {
        self.draw_matrices_at(1.0)
    }

    /// The draw matrices blended between the previous and current step by `alpha` (0..1; position lerped, rotation
    /// slerped).
    pub fn draw_matrices_at(&self, alpha: f32) -> impl Iterator<Item = (usize, Mat4)> + '_ {
        self.cars.iter().map(move |car| (car.model, car.draw_matrix(alpha)))
    }
}

/// A train type's model, with its instances repeated once per car that uses it.
pub struct TrainModel {
    pub scene: mc3_assets::Scene,
    /// The model's own instance transforms (one car's worth).
    base: Vec<Mat4>,
    pub id: Option<mc3_render::ModelId>,
}

/// A city's trains: road graph, tracks, trains and their models.
pub struct CityTrains {
    pub graph: RoadGraph,
    pub tracks: Vec<Track>,
    pub trains: Vec<Train>,
    pub models: Vec<TrainModel>,
    /// Each train type's half width / half length (type +0xF4 / +0xF0: half the bound box's x / z extents).
    pub half_extents: Vec<(f32, f32)>,
    /// Game clock (DAT_0070E524) as far as the trains are concerned.
    pub clock: f32,
    accumulator: f32,
}

impl CityTrains {
    /// Loads `<assets>/city/<city>/<city>_city.aib`, `<tune>/city/<city>.train(type)`, each train type's
    /// `<data>/<name>.glb` and `<assets>/vehicle/<name>/bound/bound.bnd`. None when the city has no trains.
    pub fn load(assets: &std::path::Path, data: &std::path::Path, city: &str) -> anyhow::Result<Option<CityTrains>> {
        use anyhow::Context;
        let tune = assets.join("tune").join("city");
        let (train_path, type_path) = (tune.join(format!("{city}.train")), tune.join(format!("{city}.traintype")));
        if !train_path.on_disk() || !type_path.on_disk() {
            return Ok(None);
        }
        let graph = RoadGraph::load(assets.join("city").join(city).join(format!("{city}_city.aib")))?;
        let tracks = build_tracks(&graph);
        let names = mc3_assets::train::parse_train_types(&mc3_assets::overlay::read_to_string(&type_path)?)?;
        let defs = mc3_assets::train::load_trains(&train_path)?;
        let mut half_lengths = Vec::new();
        let mut half_extents = Vec::new();
        let mut scenes = Vec::new();
        for name in &names {
            let bnd = assets.join("vehicle").join(name).join("bound").join("bound.bnd");
            let text = mc3_assets::overlay::read_to_string(&bnd).with_context(|| format!("reading {}", bnd.display()))?;
            let (lo, hi) = mc3_assets::train::bound_box(&text).context("bound without vertices")?;
            half_lengths.push((hi.z - lo.z) * 0.5);
            half_extents.push(((hi.x - lo.x) * 0.5, (hi.z - lo.z) * 0.5));
            scenes.push(mc3_assets::Scene::load(data.join(format!("{name}.glb")))?);
        }
        let trains: Vec<Train> = defs
            .iter()
            .filter_map(|d| {
                let t = Train::new(&graph, &tracks, d, &names, &half_lengths, 0.0);
                if t.is_none() {
                    log::warn!("{city}: train on track {} not placed ({} tracks)", d.track, tracks.len());
                }
                t
            })
            .collect();
        let models = names
            .iter()
            .zip(scenes)
            .enumerate()
            .map(|(m, (_, mut scene))| {
                let base: Vec<Mat4> = scene.instances.iter().map(|i| i.transform).collect();
                let mut one = std::mem::take(&mut scene.instances);
                // train.shadert's base and diffuse passes for the body (Detroit `body.mesh`, Tokyo / SD `main.mesh`);
                // the interior, ads, people and shadow materials draw with their templates' states over the
                // defaults (slot 6; mc3_assets::gs, R-08), opaque where those have no engine pass.
                for i in &mut one {
                    let body = i.name.ends_with("/body.mesh") || i.name.ends_with("/main.mesh");
                    i.pass = if body {
                        mc3_assets::Pass::Train
                    } else if i.pass == mc3_assets::Pass::Default {
                        mc3_assets::gs::RenderState::TRAINS.with(&i.states).pass().unwrap_or(mc3_assets::Pass::Opaque)
                    } else {
                        i.pass
                    };
                }
                let cars = trains.iter().flat_map(|t| &t.cars).filter(|c| c.model == m).count();
                scene.instances = (0..cars).flat_map(|_| one.iter().cloned()).collect();
                TrainModel { scene, base, id: None }
            })
            .collect();
        log::info!("{city}: {} tracks, {} trains", tracks.len(), trains.len());
        for t in &trains {
            let world = t.draw_matrices().next().map(|(_, m)| m.w_axis.truncate()).unwrap_or_default();
            log::info!("  train on track {}: {} cars, first at {:.1} ({:.0}, {:.0}, {:.0})", t.track, t.cars.len(), t.cars[0].position, world.x, world.y, world.z);
        }
        Ok(Some(CityTrains { graph, tracks, trains, models, half_extents, clock: 0.0, accumulator: 0.0 }))
    }

    /// The race's `ControlledTrain` records claim the trains (FUN_003EEA08 at the race parse): record k takes the first
    /// train not yet claimed (FUN_0022F4B8, train +0x2C; cleared by the traffic reset FUN_00231948), so the k-th
    /// train, and runs towards the end of its track when the record's direction agrees with the nearest track edge
    /// (FUN_0022F458 → FUN_0022F8F0, dot ≥ 0). None (index −1) past the city's trains.
    pub fn claim(&self, records: &[mc3_assets::race::ControlledTrain]) -> Vec<Option<(usize, bool)>> {
        records
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let train = self.trains.get(k)?;
                let (_, dir) = nearest_point(&self.graph, &self.tracks[train.track], r.position);
                Some((k, 0.0 <= r.direction.dot(dir)))
            })
            .collect()
    }

    /// FUN_00231E48 (race trigger kind 12, through FUN_0022F410): train `k`'s top speed (+0x24, follower +0x0C) is
    /// `speed`, it is placed again at `position` running in direction `forward` (FUN_00231D98 → FUN_00233BB0; its
    /// segments re-registered, FUN_002138C8), and its speed and top speed are both `speed` (follower +0x08 / +0x0C).
    pub fn force(&mut self, k: usize, position: Vec3, forward: bool, speed: f32) {
        let Some(t) = self.trains.get_mut(k) else { return };
        t.max_speed = speed;
        t.place(&self.graph, &self.tracks, position, forward, self.clock);
        (t.speed, t.max_speed) = (speed, speed);
    }

    /// The segments' voices (FUN_00213C08 each frame: each voice at its segment's position and played (vt+0x10)
    /// whenever it is not playing, +0x6C = 1), their names prefixed with `bank` (FUN_00208448 at the placement).
    pub fn voices(&self, bank: &str) -> Vec<TrainVoice> {
        let mut out = Vec::new();
        for (i, t) in self.trains.iter().enumerate() {
            for (j, c) in t.cars.iter().enumerate() {
                for (k, s) in c.sounds.iter().enumerate() {
                    let Some(s) = s else { continue };
                    let horn = k == 1;
                    out.push(TrainVoice {
                        key: (i, j, horn),
                        name: format!("{bank}:{}", s.name),
                        near: s.near,
                        far: s.far,
                        pitch: if horn { 1.0 } else { t.pitch },
                        position: c.position,
                    });
                }
            }
        }
        out
    }

    /// Runs the per-frame train update at the game's 60 Hz frame rate.
    pub fn tick(&mut self, dt: f32) {
        self.accumulator = (self.accumulator + dt).min(0.25);
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            self.clock += STEP;
            for t in &mut self.trains {
                let before: Vec<Mat4> = t.cars.iter().map(|c| c.matrix).collect();
                t.update(&self.graph, &self.tracks, self.clock);
                for (c, m) in t.cars.iter_mut().zip(before) {
                    // A car's first placement has no previous pose to blend from.
                    c.prev_matrix = Some(if c.prev_matrix.is_some() { m } else { c.matrix });
                }
            }
        }
    }

    /// The train carriages as traffic obstacles (grid type 5, traffic.md "Other grid objects"): position and forward
    /// from the car's draw matrix (GU-38: the grid object's own matrix is not checked against it), half width / half
    /// length from the type (+0xF4 / +0xF0) and radius = segment +0x3C, the half length.
    pub fn obstacles(&self) -> Vec<crate::traffic::PlayerObstacle> {
        self.trains
            .iter()
            .flat_map(|t| t.draw_matrices())
            .filter_map(|(m, mat)| {
                let (half_width, half_length) = *self.half_extents.get(m)?;
                Some(crate::traffic::PlayerObstacle {
                    position: mat.w_axis.truncate(),
                    forward: -mat.z_axis.truncate(),
                    half_width,
                    half_length,
                    radius: half_length,
                })
            })
            .collect()
    }

    /// `obstacles` with each carriage's velocity (segment vt+0x10 0x5BA490 → FUN_002148B0: the collision instance's
    /// +0x80, set each frame by FUN_00233AD8 → FUN_00214888 to −(the instance's z row) · 1.2 (DAT_00615860) · speed,
    /// negated when the follower runs backwards (+0x1C clear)).
    pub fn grid_objects(&self) -> Vec<(crate::traffic::PlayerObstacle, Vec3)> {
        let vels: Vec<Vec3> = self
            .trains
            .iter()
            .flat_map(|t| {
                let k = 1.2 * t.speed * if t.forward { -1.0 } else { 1.0 };
                t.cars.iter().map(move |c| c.matrix.z_axis.truncate() * k)
            })
            .collect();
        let mut out = Vec::new();
        let mut v = vels.into_iter();
        for t in &self.trains {
            for (m, mat) in t.draw_matrices() {
                let vel = v.next().unwrap_or(Vec3::ZERO);
                if let Some(&(half_width, half_length)) = self.half_extents.get(m) {
                    out.push((crate::traffic::PlayerObstacle { position: mat.w_axis.truncate(), forward: -mat.z_axis.truncate(), half_width, half_length, radius: half_length }, vel));
                }
            }
        }
        out
    }

    /// The train cars as FUN_00213DD0 draws them, the latest added to the renderer's list first (FUN_0024AFE0 adds at
    /// the head): (model, draw matrix, radius +0x3C, half length +0xF0, velocity +0x80).
    pub fn blur_cars(&self) -> Vec<(usize, Mat4, f32, f32, Vec3)> {
        let alpha = (self.accumulator / STEP).clamp(0.0, 1.0);
        let vels = self.grid_objects().into_iter().map(|(_, v)| v);
        let cars = self.trains.iter().flat_map(|t| t.draw_matrices_at(alpha)).filter(|(m, _)| *m < self.half_extents.len());
        let mut out: Vec<_> = cars.zip(vels).map(|((m, mat), v)| (m, mat, self.half_extents[m].1, self.half_extents[m].1, v)).collect();
        out.reverse();
        out
    }

    /// One car's node transforms for train type `model` at `car`.
    pub fn car_nodes(&self, model: usize, car: Mat4) -> Vec<Mat4> {
        self.models[model].base.iter().map(|b| car * *b).collect()
    }

    /// Instance transforms per model (indexed like `models[m].scene.instances`).
    pub fn instance_transforms(&self, model: usize) -> Vec<Mat4> {
        let base = &self.models[model].base;
        self.car_matrices(model).into_iter().flat_map(|car| base.iter().map(move |b| car * *b)).collect()
    }

    /// The draw matrices of the cars of train type `model`, in `instance_transforms`' order (each car's
    /// `nodes_per_car` instances follow one another).
    pub fn car_matrices(&self, model: usize) -> Vec<Mat4> {
        // Render interpolation (E-04): the fraction of the next 60 Hz step already elapsed.
        let alpha = (self.accumulator / STEP).clamp(0.0, 1.0);
        self.trains.iter().flat_map(|t| t.draw_matrices_at(alpha)).filter(|(m, _)| *m == model).map(|(_, car)| car).collect()
    }

    /// How many model instances (nodes) one car of train type `model` draws.
    pub fn nodes_per_car(&self, model: usize) -> usize {
        self.models[model].base.len()
    }
}

/// FUN_002410D8: an orientation whose z axis is -`dir` (normalised), x axis horizontal, y = z × x, at `origin`.
fn basis_from_direction(dir: Vec3, origin: Vec3) -> Mat4 {
    let z = (-dir).try_normalize().unwrap_or(Vec3::ZERO);
    let (x, y) = if z.x == 0.0 && z.z == 0.0 {
        let x = Vec3::new(-z.y, 0.0, 0.0);
        (x, Vec3::new(0.0, 0.0, z.x * 0.0 - z.y * x.x))
    } else {
        let x = Vec3::new(z.z, 0.0, -z.x).try_normalize().unwrap_or(Vec3::X);
        (x, z.cross(x))
    };
    Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), Vec4::new(origin.x, origin.y, origin.z, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::roadgraph::{GraphEdge, GraphVertex, Road};
    use mc3_assets::train::TrainSegment;

    #[test]
    fn draw_matrices_interpolate_between_steps() {
        let car = Car {
            model: 0,
            half_length: 5.0,
            reverse_draw: false,
            position: Vec3::ZERO,
            matrix: Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            prev_matrix: Some(Mat4::IDENTITY),
            sounds: [None, None],
        };
        assert!((car.draw_matrix(0.25).w_axis.x - 2.5).abs() < 1e-5);
        assert!((car.draw_matrix(1.0).w_axis.x - 10.0).abs() < 1e-5);
    }

    /// A straight 300 m railway along +x made of three 100 m edges.
    fn line() -> RoadGraph {
        let vertices = (0..4)
            .map(|i| GraphVertex { position: Vec3::new(i as f32 * 100.0, 0.0, 0.0), tangent: Vec3::X, first_edge: i, edge_count: (i < 3) as u8, flags: 0 })
            .collect();
        let edges = (0..3)
            .map(|i| GraphEdge { from: i, to: i + 1, unknown_04: [0; 2], length_dm: 1000, unknown_0a: [0; 3], road: 0, flags: 0 })
            .collect();
        let roads = vec![Road { name: "rr".into(), kind: 3, centre: [0.0; 2], axis: [1.0, 0.0], radius: 0.0, half_width: 0.0, edges: vec![0, 1, 2], links: vec![] }];
        RoadGraph { vertices, edges, roads, ..Default::default() }
    }

    fn def(x: f32) -> TrainDef {
        let seg = |rev| TrainSegment {
            model: "va_train".into(),
            audio: None,
            audio_inner_radius: None,
            audio_outer_radius: None,
            horn_audio: None,
            horn_inner_radius: None,
            horn_outer_radius: None,
            reverse_draw: rev,
        };
        TrainDef { track: 0, segments: vec![seg(true), seg(false)], position: Vec3::new(x, 0.0, 0.0), speed: 30.0 }
    }

    #[test]
    fn segment_sounds_take_the_files_radii_and_the_speed_pitch() {
        let g = line();
        let tracks = build_tracks(&g);
        let mut d = def(50.0);
        d.segments[0].audio = Some("TRAIN".into());
        (d.segments[0].audio_inner_radius, d.segments[0].audio_outer_radius) = (Some(20.0), Some(110.0));
        d.segments[1].horn_audio = Some("TRAIN_HORN".into());
        // An outer below the inner: 8 × the inner, the inner kept (FUN_0044BC80).
        (d.segments[1].horn_inner_radius, d.segments[1].horn_outer_radius) = (Some(30.0), Some(5.0));
        let train = Train::new(&g, &tracks, &d, &["va_train".into()], &[6.5], 0.0).unwrap();
        let mut city = CityTrains { graph: g, tracks, trains: vec![train], models: Vec::new(), half_extents: Vec::new(), clock: 0.0, accumulator: 0.0 };
        let v = city.voices("Ambient_d");
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].key, v[0].name.as_str(), v[0].near, v[0].far), ((0, 0, false), "Ambient_d:TRAIN", 20.0, 110.0));
        assert_eq!((v[1].key, v[1].name.as_str(), v[1].near, v[1].far), ((0, 1, true), "Ambient_d:TRAIN_HORN", 30.0, 240.0));
        // The placement's zero-length move at speed 0: 0.5; the horn keeps the voice default.
        assert_eq!((v[0].pitch, v[1].pitch), (0.5, 1.0));
        assert_eq!(v[1].position, city.trains[0].cars[1].position);
        // One second of running: the move sets the pitch from the speed before it (3 m/s² · 1 s).
        for _ in 0..60 {
            city.tick(STEP);
        }
        let p = city.voices("Ambient_d")[0].pitch;
        assert!((p - (0.5 + 3.0 / 70.0)).abs() < 1e-4, "{p}");
    }

    #[test]
    fn a_controlled_train_is_placed_again_and_runs_its_way() {
        let g = line();
        let tracks = build_tracks(&g);
        let train = Train::new(&g, &tracks, &def(50.0), &["va_train".into()], &[6.5], 0.0).unwrap();
        let mut city = CityTrains { graph: g, tracks, trains: vec![train], models: Vec::new(), half_extents: Vec::new(), clock: 0.0, accumulator: 0.0 };
        // A record facing -x against the +x track runs backwards; a second record has no train.
        let rec = |x: f32, dx: f32| mc3_assets::race::ControlledTrain { position: Vec3::new(x, 0.0, 0.0), direction: Vec3::new(dx, 0.0, 0.0), speed: 25.0 };
        assert_eq!(city.claim(&[rec(200.0, -1.0), rec(10.0, 1.0)]), vec![Some((0, false)), None]);
        // Prepared: placed and stopped (speed and top speed 0).
        city.force(0, Vec3::new(200.0, 0.0, 0.0), false, 0.0);
        let t = &city.trains[0];
        assert!((t.cars[0].position.x - 200.0).abs() < 0.2 && t.cars[1].position.x > 200.0 && !t.forward);
        city.tick(1.0);
        assert!((city.trains[0].cars[0].position.x - 200.0).abs() < 0.2);
        // Fired: at once at the record's speed, towards -x.
        city.force(0, Vec3::new(200.0, 0.0, 0.0), false, 25.0);
        assert_eq!((city.trains[0].speed, city.trains[0].max_speed), (25.0, 25.0));
        // 0.2 s at 25 m/s (tick catches up at most 0.25 s a call).
        city.tick(0.2);
        assert!((city.trains[0].cars[0].position.x - 195.0).abs() < 0.5, "{}", city.trains[0].cars[0].position.x);
    }

    #[test]
    fn builds_one_track_from_the_open_end() {
        let tracks = build_tracks(&line());
        assert_eq!(tracks, vec![Track { edges: vec![0, 1, 2] }]);
    }

    #[test]
    fn cars_are_spaced_by_their_length_and_face_back_along_the_track() {
        let g = line();
        let tracks = build_tracks(&g);
        let t = Train::new(&g, &tracks, &def(50.0), &["va_train".into()], &[6.5], 0.0).unwrap();
        assert!((t.cars[0].position.x - 50.0).abs() < 0.2);
        assert!((t.cars[1].position.x - t.cars[0].position.x - 13.73).abs() < 1e-3);
        // z axis points from the car behind towards this one: -x here.
        assert!((t.cars[0].matrix.z_axis.truncate() - Vec3::NEG_X).length() < 1e-5);
        assert!((t.cars[0].matrix.x_axis.truncate() - Vec3::Z).length() < 1e-5);
        // The reversed car still spans the same stretch: its model's front (z = 0) lands where the rear was.
        let (_, m) = t.draw_matrices().next().unwrap();
        assert!((m.transform_point3(Vec3::ZERO) - t.cars[0].matrix.transform_point3(Vec3::new(0.0, 0.0, -13.0))).length() < 1e-3);
    }

    #[test]
    fn runs_to_the_end_brakes_waits_and_reverses() {
        let g = line();
        let tracks = build_tracks(&g);
        let mut t = Train::new(&g, &tracks, &def(50.0), &["va_train".into()], &[6.5], 0.0).unwrap();
        let mut now = 0.0;
        let mut saw_braking = false;
        let mut stop_time = None;
        for _ in 0..60 * 120 {
            now += STEP;
            t.update(&g, &tracks, now);
            assert!(t.speed <= 30.0);
            saw_braking |= t.state == State::Braking;
            if t.state == State::Waiting && stop_time.is_none() {
                stop_time = Some(now);
                // Stopped short of the end of the line.
                assert!(t.cars[1].position.x < 300.0 && t.cars[1].position.x > 290.0, "{}", t.cars[1].position.x);
            }
            if !t.forward {
                break;
            }
        }
        assert!(saw_braking);
        let stop = stop_time.expect("train never stopped");
        assert!(!t.forward, "train did not turn round");
        assert!(now - stop >= 4.0 && now - stop < 4.0 + 2.0 * STEP);
    }
}

//! The race trigger manager (race +0x5C, vtable 0x636288; race.md "Triggers").
//!
//! A race's `NumTriggers` triggers (Line / Circle shapes, tested against the racers each frame) and `NumTimerTriggers`
//! triggers (fired at the race reset) each hold a list of events. The reset (FUN_005A5960) prepares every trigger:
//! FUN_005A3DB8 rolls its `Randomness` and picks the events it will run (`MinTriggered` / `MaxTriggered`), disarming
//! every event and re-arming the chosen ones. Firing (FUN_005A3D18) starts each chosen event's timer and the active
//! list's update (FUN_005A5C78 → FUN_005A3C10) runs an event once its time has come. The events' effects are handed
//! to the caller as [`Action`]s; kind 10 drives the race's controlled ambients (FUN_005A6A98 / FUN_005A6B00 /
//! FUN_005A68C0).

use glam::{Vec2, Vec3};
use mc3_assets::race::{Trigger, TriggerEvent, TriggerShape};

/// Who fired a trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Racer {
    /// The reset's timer triggers (FUN_005A6040 passes 0).
    Reset,
    Player(usize),
    Opponent(usize),
}

/// What an event asks of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// Kind 10 arm (vt+0x14 FUN_005A6A98): the slot's reset FUN_00230440 places its car again.
    Place(usize),
    /// Kind 10 disarm (vt+0x18 FUN_005A6B00 → FUN_00230498): a car in the world (+0xB9) is taken out (FUN_00223DA0).
    Remove(usize),
    /// Kind 10 fire (FUN_005A68C0 → FUN_002304C8): the slot is started, when the session's +0x0C and +0x10B are set,
    /// with the fire's float (kept by the event at +0x1C and by the slot at +0x28): the triggering car's speed
    /// (vehicle +0x14 → +4 → +0xB0, the Line / Circle tests' $f12), 0 for the reset's timer triggers.
    Start(usize, Racer, f32),
    /// Kind 22's fire (FUN_005A6FE8; skipped in a network session): signal controller `controller` (event +0x14,
    /// FUN_00501818) is forced to approach `approach` ((int) of the second float, +0x18) for `time` (the third float,
    /// +0x1C; negative holds it); `mode` is the event's +0x00 (`CityTraffic::force_signal`).
    Signal { controller: usize, approach: i32, time: f32, mode: i32 },
    /// Kind 16's prepare (vt+0x28 FUN_005A6D98, for a chosen event): a cop racer (path type 1) is parked, state 0 with
    /// behaviour 0 (FUN_004113E0). The index is the AI racer (DAT_00618B68), 999 when absent.
    RacerPrepare(usize),
    /// Kind 16's fire (FUN_005A6C58) on AI racer `racer` with the event's mode (+0x00): a cop path (type 1) patrols
    /// (mode 3: FUN_00411498, else FUN_00411458: state 3, behaviour 4); a race path (types 2 / 3) with mode 4 asks for
    /// the nitro (FUN_003FB8C0 → FUN_003FD9D8(path, 2): +0x132 = 2), with another mode forces behaviour 1.
    Racer { racer: usize, mode: i32 },
    /// Kind 12 on the race's `ControlledTrain` record `record` (race +0x728; FUN_005A70F0 fire / FUN_005A71D0
    /// prepare, through FUN_0022F410 → FUN_00231E48): the record's claimed train is placed at the record's position,
    /// with the record's speed when fired and speed 0 when prepared.
    Train { record: usize, fire: bool },
    /// Another kind's fire (race.md lists them; no shipped race has one).
    Other { kind: i32, index: i32 },
    /// A garage door's event (vtable 0x636148, made by FUN_003EFF68): FUN_0038D730(prop, state, 0) on the library
    /// prop `prop`, 4 to open (fire FUN_005A3168), 2 to close (prepare FUN_005A3350).
    PropState { prop: usize, state: usize },
    /// A garage's line (FUN_003F0178, vtable 0x630518) crossed: its fire FUN_003F0328 enters the garage (`city` the
    /// session's) or travels to `city` (`App::garage_line`).
    Garage { city: usize },
}

/// What made a trigger: a race file's, or one of FUN_003D2CF0's per garage door.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Race,
    /// FUN_003EFF68 (vtable 0x630578): a 20 m circle at the door, its test FUN_003F0108, one event for the door.
    Door { prop: usize },
    /// FUN_003F0178: a line across the door, `city` at +0x54.
    Travel { city: usize },
}

#[derive(Clone, Debug)]
struct Event {
    def: TriggerEvent,
    /// +0x08: the time to fire (kinds 10, 12, 22, 41, 48) or the countdown (kinds 11, 16, 53).
    at: f32,
    /// +0x0C: 1 once fired.
    done: bool,
    /// A door event's +0x1C: set by its prepare, cleared by its fire (the door opens once per entry).
    pending: bool,
}

#[derive(Clone, Debug)]
struct Slot {
    def: Trigger,
    events: Vec<Event>,
    /// +0x0C: 0 off (the randomness roll failed), 1 armed, 2 fired, 3 finished.
    state: u8,
    /// +0x28: the chosen events (indices into `events`).
    chosen: Vec<usize>,
    /// The racer and the value of the last fire (each chosen kind-10 event's +0x1C).
    by: Racer,
    value: f32,
    /// +0x10: once its events are done the trigger is armed again (vt+0x3C FUN_005E9130) instead of finished.
    repeat: bool,
    role: Role,
}

/// The game's `rand()`-style draw on the shared simulation seed DAT_006D5550 ((x >> 16) & 0x7FFF).
pub trait Draw {
    fn draw(&mut self) -> u32;
}

impl Draw for crate::engine_sound::Lcg {
    fn draw(&mut self) -> u32 {
        self.next()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Triggers {
    /// +0x08 and +0x10: the positional and the timer triggers.
    positional: Vec<Slot>,
    timer: Vec<Slot>,
    /// +0x18: the fired triggers being run, (timer list, index).
    active: Vec<(bool, usize)>,
    /// FUN_003F0108's condition for the door circles: one local player (FUN_004B7138) and the session's race type
    /// (+0x18) 0 or 1.
    pub doors_live: bool,
    /// The door props' positions (vt+0x0C) for the door events' tick, by prop index (`set_door_positions`).
    door_at: std::collections::HashMap<usize, Vec3>,
}

/// DAT_006619C8: the `CruiseStartData` a garage line to another city writes (FUN_003F0328; x, y, z, then a fourth
/// value, by destination 0..2).
pub const CITY_CRUISE_STARTS: [[f32; 4]; 3] = [[112.3, 0.1, 422.3, 51.0], [-778.1, 0.1, -184.8, 184.0], [-1284.3, 0.1, -320.4, 313.6]];

/// FUN_003D2CF0's garage doors (0x3D3460..): for each library prop whose type name holds `anim_garagedoor`, in class
/// order, the destination: the session's city when it is 3 or more, else the nearest (x / z, the first of equals) of
/// the city's three garage points DAT_0065FB50 (x, z per destination city; indices as `career::CITIES`).
pub const GARAGE_POINTS: [[[f32; 2]; 3]; 3] = [
    [[379.6, -86.2], [92.1, 405.8], [92.1, 417.6]],
    [[-785.599, -162.6], [310.19, 146.7], [-773.394, -163.7]],
    [[-1263.2, -329.4], [-1278.3, -329.4], [-153.8, -80.7]],
];

pub fn garage_destination(city: usize, at: Vec3) -> usize {
    let Some(points) = GARAGE_POINTS.get(city) else { return city };
    let mut best = (city, 1e10f32);
    for (k, p) in points.iter().enumerate() {
        let d = (p[0] - at.x).powi(2) + (p[1] - at.z).powi(2);
        if d < best.1 {
            best = (k, d);
        }
    }
    best.0
}

/// A garage door FUN_003D2CF0 sets up (when it qualifies): the library prop, its position (vt+0x0C), its matrix's x
/// row (vt+0x24) and radius (vt+0x14) for the line, and the destination city.
#[derive(Clone, Copy, Debug)]
pub struct GarageDoor {
    pub prop: usize,
    pub at: Vec3,
    pub x_row: Vec3,
    pub radius: f32,
    pub city: usize,
}

impl Triggers {
    pub fn new(positional: &[Trigger], timer: &[Trigger]) -> Triggers {
        let slot = |t: &Trigger| Slot {
            events: t.events.iter().map(|e| Event { def: e.clone(), at: e.delay, done: true, pending: false }).collect(),
            def: t.clone(),
            state: 1,
            chosen: Vec::new(),
            by: Racer::Reset,
            value: 0.0,
            repeat: false,
            role: Role::Race,
        };
        Triggers { positional: positional.iter().map(slot).collect(), timer: timer.iter().map(slot).collect(), active: Vec::new(), doors_live: false, door_at: Default::default() }
    }

    /// FUN_003D2CF0 → FUN_005A5A10 (race +0x5C, the positional list) for a garage door: first FUN_003F0178's line
    /// from the door's position − its x row × its radius to + (player-triggered, opponent 0, repeating, no events),
    /// then FUN_003EFF68's 20 m circle at the door (the same, with the door event; its delay 0).
    pub fn add_garage_door(&mut self, d: GarageDoor) {
        let base = Trigger { shape: TriggerShape::Timer(0.0), player: true, opponent: 0, reset_prop: -1, randomness: 1.0, min: -1, max: -1, events: Vec::new(), laps_active: Vec::new() };
        let slot = |def: Trigger, role: Role| Slot {
            events: def.events.iter().map(|e| Event { def: e.clone(), at: e.delay, done: true, pending: false }).collect(),
            def,
            state: 1,
            chosen: Vec::new(),
            by: Racer::Reset,
            value: 0.0,
            repeat: true,
            role,
        };
        let line = Trigger { shape: TriggerShape::Line { a: d.at - d.x_row * d.radius, b: d.at + d.x_row * d.radius, one_way: false }, ..base.clone() };
        self.positional.push(slot(line, Role::Travel { city: d.city }));
        let event = TriggerEvent { kind: DOOR_KIND, index: d.prop as i32, mode: 0, delay: 0.0, f2: 0.0, f3: 0.0 };
        let circle = Trigger { shape: TriggerShape::Circle { centre: d.at, radius: 20.0 }, events: vec![event], ..base };
        self.positional.push(slot(circle, Role::Door { prop: d.prop }));
        self.door_at.insert(d.prop, d.at);
    }

    /// The door props' current positions (vt+0x0C), for the door events' 20 m test.
    pub fn set_door_positions(&mut self, at: impl Fn(usize) -> Vec3) {
        for (k, p) in self.door_at.iter_mut() {
            *p = at(*k);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.positional.is_empty() && self.timer.is_empty()
    }

    fn slot(&mut self, (timer, k): (bool, usize)) -> &mut Slot {
        if timer { &mut self.timer[k] } else { &mut self.positional[k] }
    }

    /// FUN_005A5960 (race vt+0x9C at the race reset): every trigger is prepared (vt+0x30 FUN_005A4368), the active
    /// list emptied, and every timer trigger not active fired with the clock not added (FUN_005A6040).
    pub fn reset(&mut self, rand: &mut impl Draw, out: &mut Vec<Action>) {
        for s in self.positional.iter_mut().chain(self.timer.iter_mut()) {
            prepare(s, rand, out);
        }
        self.active.clear();
        for k in 0..self.timer.len() {
            if !self.active.contains(&(true, k)) {
                fire(&mut self.timer[k], 0.0, false, Racer::Reset, 0.0, out);
                self.active.push((true, k));
            }
        }
    }

    /// FUN_005A6348 (the race's lap handler FUN_003F3878, for each racer's lap and its finish, with the laps left
    /// after it): every positional trigger's vt+0x1C (FUN_005A4480 → FUN_005A44D0) prepares it again (vt+0x30) when
    /// its opponent (+0x14) is `racer`, its `ResetProp` is −2 or `laps_left` + 1, and it re-arms (FUN_005A4570).
    pub fn lap(&mut self, racer: i32, laps_left: i32, rand: &mut impl Draw, out: &mut Vec<Action>) {
        for s in &mut self.positional {
            let prop = s.def.reset_prop;
            if s.def.opponent == racer && prop != -1 && (prop == -2 || prop == laps_left + 1) && rearms(s) {
                prepare(s, rand, out);
            }
        }
    }

    /// FUN_005A63F8 (the give-up reset FUN_00403118, with the car's racer number +0x5D): every positional trigger
    /// whose opponent is `racer` and that re-arms (FUN_005A4520, no `ResetProp` test) is prepared again; returns how
    /// many were.
    pub fn give_up(&mut self, racer: i32, rand: &mut impl Draw, out: &mut Vec<Action>) -> usize {
        let mut n = 0;
        for s in &mut self.positional {
            if s.def.opponent == racer && rearms(s) {
                prepare(s, rand, out);
                n += 1;
            }
        }
        n
    }

    /// FUN_005A5BD0 (from the race update FUN_003DD188, every frame): each local player's car (FUN_005A5E68: armed
    /// triggers with `PlayerTriggered`), then each opponent (FUN_005A5D80: armed triggers whose opponent is −1 or
    /// this one) is tested against the shapes, a hit firing the trigger with the clock added and adding it to the
    /// active list; then the active list runs (FUN_005A5C78). `players` / `opponents` are each car's position
    /// before the frame's physics (car +0x68 → +0x44), now (+0x18 → +0x34) and its speed (m/s, the fire's value).
    pub fn update(&mut self, now: f32, players: &[(Vec3, Vec3, f32)], opponents: &[(Vec3, Vec3, f32)], out: &mut Vec<Action>) {
        let live = self.doors_live;
        let test = |s: &Slot, before: Vec3, after: Vec3| (live || !matches!(s.role, Role::Door { .. })) && hit(&s.def.shape, before, after);
        for (i, &(before, after, speed)) in players.iter().enumerate() {
            for k in 0..self.positional.len() {
                let s = &mut self.positional[k];
                if s.def.player && s.state == 1 && test(s, before, after) {
                    fire(s, now, true, Racer::Player(i), speed, out);
                    self.active.push((false, k));
                }
            }
        }
        for (i, &(before, after, speed)) in opponents.iter().enumerate() {
            for k in 0..self.positional.len() {
                let s = &mut self.positional[k];
                if s.state == 1 && (s.def.opponent == -1 || s.def.opponent == i as i32) && test(s, before, after) {
                    fire(s, now, true, Racer::Opponent(i), speed, out);
                    self.active.push((false, k));
                }
            }
        }
        let player = players.first().map(|p| p.1);
        // FUN_005A5C78: vt+0x24 (FUN_005A3C10) on each, keeping those still in state 2.
        let mut i = 0;
        while i < self.active.len() {
            let key = self.active[i];
            let door_at = match self.slot(key).role {
                Role::Door { prop } => self.door_at.get(&prop).copied(),
                _ => None,
            };
            let s = self.slot(key);
            run(s, now, player, door_at, out);
            if s.state == 2 {
                i += 1;
            } else {
                // The last entry takes the removed one's place.
                self.active.swap_remove(i);
            }
        }
    }
}

/// FUN_005A3DB8 then the chosen events' vt+0x28 (FUN_005A4368).
/// FUN_005A4570: every chosen event's type (vt+0x2C: kind 10 → 0, 22 → 2, 16 → 3, 12 → 6) is 3 and its mode
/// (+0x00) is 4, i.e. only kind-16 nitro requests (true with none chosen).
fn rearms(s: &Slot) -> bool {
    s.chosen.iter().all(|&k| s.events[k].def.kind == 16 && s.events[k].def.mode == 4)
}

fn prepare(s: &mut Slot, rand: &mut impl Draw, out: &mut Vec<Action>) {
    let n = s.events.len();
    let disarm_all = |s: &Slot, out: &mut Vec<Action>| {
        for e in &s.events {
            if e.def.kind == 10 {
                out.push(Action::Remove(e.def.index as usize));
            }
        }
    };
    let r = rand.draw() as f32 * (1.0 / 32768.0);
    if s.def.randomness <= r {
        disarm_all(s, out);
        s.state = 0;
        return;
    }
    s.state = 1;
    disarm_all(s, out);
    let (min, max) = (&mut s.def.min, &mut s.def.max);
    s.chosen = if *min < 0 && *max < 0 {
        (0..n).collect()
    } else {
        if *min < 0 || n as i32 <= *min {
            *min = 0;
        }
        if *max < 0 || n as i32 <= *max {
            *max = (n as i32 - 1).max(0);
        }
        let count = ((rand.draw() as i32) % (*max - *min + 1) + *min) as usize;
        if count == n {
            (0..n).collect()
        } else {
            let mut chosen = Vec::with_capacity(count);
            let mut idx: Option<usize> = None;
            while chosen.len() < count {
                let next = match idx {
                    None => rand.draw() as usize % n,
                    Some(i) => (i + rand.draw() as usize % (n - 1) + 1) % n,
                };
                idx = Some(next);
                if !chosen.contains(&next) {
                    chosen.push(next);
                }
            }
            chosen
        }
    };
    for &k in &s.chosen {
        let e = &s.events[k];
        if e.def.kind == 10 {
            out.push(Action::Place(e.def.index as usize));
        }
        if e.def.kind == 12 && 0 <= e.def.index {
            out.push(Action::Train { record: e.def.index as usize, fire: false });
        }
        if e.def.kind == 16 && 0 <= e.def.index {
            out.push(Action::RacerPrepare(e.def.index as usize));
        }
    }
    // vt+0x28 with the state (1 here): each event's +0x20 (done) and +0x08 = +0x04 (FUN_005A5080); a door event's
    // FUN_005A3350 also closes its door and sets +0x1C.
    for &k in &s.chosen {
        let e = &mut s.events[k];
        if e.def.kind == DOOR_KIND {
            close_door(e, out);
        }
        e.done = true;
        e.at = e.def.delay;
    }
}

/// The door event's kind in the port (vtable 0x636148; no file event has it).
const DOOR_KIND: i32 = -0x636148;

/// FUN_005A3350: FUN_0038D730(prop, 2, 0), +0x1C = 1, done (vt+0x20 FUN_005E91B0), +0x08 = +0x04.
fn close_door(e: &mut Event, out: &mut Vec<Action>) {
    out.push(Action::PropState { prop: e.def.index as usize, state: 2 });
    e.pending = true;
    e.done = true;
    e.at = e.def.delay;
}

/// FUN_005A3D18: an armed trigger goes to state 2 and each chosen event's vt+0x24 (FUN_005A5030; kind 10's
/// FUN_005A6A60 also keeps the racer) clears its done flag and sets +0x08 = delay (+ the clock when `add_now`).
fn fire(s: &mut Slot, now: f32, add_now: bool, by: Racer, value: f32, out: &mut Vec<Action>) {
    if s.state != 1 {
        return;
    }
    // FUN_003F0328: the base fire, then the garage's entry or the city change.
    if let Role::Travel { city } = s.role {
        out.push(Action::Garage { city });
    }
    s.state = 2;
    for &k in &s.chosen {
        let e = &mut s.events[k];
        e.done = false;
        e.at = e.def.delay + if add_now { now } else { 0.0 };
    }
    (s.by, s.value) = (by, value);
}

/// FUN_005A3C10: in state 2 each chosen event not yet done ticks with the clock (FUN_005A6948 and kin: fire once
/// +0x08 < clock; kinds 11 / 16 / 53, FUN_005A3430 / FUN_005A6D40 / FUN_005A6F30: +0x08 −= clock and fire at ≤ 0);
/// when all are done the trigger goes to state 3 (vt+0x38; +0x10, the repeat flag that would re-arm it instead,
/// is only ever cleared).
fn run(s: &mut Slot, now: f32, player: Option<Vec3>, door_at: Option<Vec3>, out: &mut Vec<Action>) {
    let mut all = true;
    if s.state == 2 {
        for &k in &s.chosen {
            let e = &mut s.events[k];
            if !e.done && e.def.kind == DOOR_KIND {
                // FUN_005A31E0: 10 s past its time the door closes unless the first player's car (FUN_00514528(0)) is
                // within 20 m of it (none: closes); before that, with +0x1C, it opens once its time is due.
                let d = e.at - now;
                if d <= -10.0 {
                    let near = matches!((player, door_at), (Some(p), Some(at)) if p.distance(at) <= 20.0);
                    if !near {
                        close_door(e, out);
                    }
                } else if e.pending && d <= 0.0 {
                    out.push(Action::PropState { prop: e.def.index as usize, state: 4 });
                    e.pending = false;
                }
            } else if !e.done {
                let due = match e.def.kind {
                    11 | 16 | 53 => {
                        e.at -= now;
                        e.at <= 0.0
                    }
                    _ => e.at < now,
                };
                if due {
                    e.done = true;
                    out.push(match e.def.kind {
                        10 => Action::Start(e.def.index as usize, s.by, s.value),
                        12 if 0 <= e.def.index => Action::Train { record: e.def.index as usize, fire: true },
                        16 if 0 <= e.def.index => Action::Racer { racer: e.def.index as usize, mode: e.def.mode },
                        22 => Action::Signal { controller: e.def.index as usize, approach: e.def.f2 as i32, time: e.def.f3, mode: e.def.mode },
                        kind => Action::Other { kind, index: e.def.index },
                    });
                }
            }
            all &= e.done;
        }
    }
    if all {
        s.state = if s.repeat { 1 } else { 3 };
    }
}

/// The shape tests: `Line` FUN_005A5188 (the step's (x, z) segment crosses the line's, FUN_0023D688), `Circle`
/// FUN_005A6600 (inside the radius now and outside it before); a `Timer` trigger's test (FUN_005A67D8) is always true.
fn hit(shape: &TriggerShape, before: Vec3, after: Vec3) -> bool {
    match *shape {
        TriggerShape::Line { a, b, one_way } => crosses(before.xz(), after.xz(), a.xz(), b.xz(), one_way),
        TriggerShape::Circle { centre, radius } => centre.distance(after) < radius && radius < centre.distance(before),
        TriggerShape::Timer(_) => true,
    }
}

trait Xz {
    fn xz(self) -> Vec2;
}

impl Xz for Vec3 {
    fn xz(self) -> Vec2 {
        Vec2::new(self.x, self.z)
    }
}

/// FUN_0023D688 → FUN_0023D720: the parameters t (along p0 → p1) and s (along q0 → q1) of the 2D intersection, both
/// in [0, 1]. The cross product d1 × d2 below 1e-5 (one-way) or within ±1e-5 is a miss.
pub fn crosses(p0: Vec2, p1: Vec2, q0: Vec2, q1: Vec2, one_way: bool) -> bool {
    let (d1, d2) = (p1 - p0, q1 - q0);
    let cross = d1.x * d2.y - d2.x * d1.y;
    if (one_way && cross < 1e-5) || cross.abs() < 1e-5 {
        return false;
    }
    let (t, s) = if d2.x.abs() < 1e-5 {
        if d1.x.abs() < 1e-5 {
            return false;
        }
        let t = (q0.x - p0.x) / d1.x;
        (t, (d1.y * t + p0.y - q0.y) / d2.y)
    } else if 1e-5 <= d2.y.abs() {
        let t = (d2.y * (q0.x - p0.x) + d2.x * (p0.y - q0.y)) / cross;
        (t, (d1.x * t + p0.x - q0.x) / d2.x)
    } else if 1e-5 <= d1.y.abs() {
        let t = (q0.y - p0.y) / d1.y;
        (t, (d1.x * t + p0.x - q0.x) / d2.x)
    } else {
        return false;
    };
    (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Seq(Vec<u32>);

    impl Draw for Seq {
        fn draw(&mut self) -> u32 {
            self.0.remove(0)
        }
    }

    fn ev(kind: i32, index: i32, delay: f32) -> TriggerEvent {
        TriggerEvent { kind, index, mode: -1, delay, f2: -111.0, f3: -222.0 }
    }

    fn trig(shape: TriggerShape, randomness: f32, min: i32, max: i32, events: Vec<TriggerEvent>) -> Trigger {
        Trigger { shape, player: true, opponent: -2, reset_prop: -1, randomness, min, max, events, laps_active: Vec::new() }
    }

    #[test]
    fn line_crossing_follows_fun_0023d720() {
        let (a, b) = (Vec2::new(0.0, -5.0), Vec2::new(0.0, 5.0));
        assert!(crosses(Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0), a, b, false));
        assert!(crosses(Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), a, b, false));
        // One way: d1 × d2 must be at least 1e-5 (here −x → +x across a +z line gives 2·10 > 0).
        assert!(crosses(Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0), a, b, true));
        assert!(!crosses(Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), a, b, true));
        // Short of the line, past its end, and parallel.
        assert!(!crosses(Vec2::new(-2.0, 0.0), Vec2::new(-1.0, 0.0), a, b, false));
        assert!(!crosses(Vec2::new(-1.0, 6.0), Vec2::new(1.0, 6.0), a, b, false));
        assert!(!crosses(Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), a, b, false));
    }

    #[test]
    fn the_reset_rolls_randomness_and_fires_the_timer_triggers() {
        let timer = vec![
            trig(TriggerShape::Timer(0.0), 0.5, -1, -1, vec![ev(10, 0, -3.0)]),
            trig(TriggerShape::Timer(0.0), 0.5, -1, -1, vec![ev(10, 1, -3.0)]),
        ];
        let mut t = Triggers::new(&[], &timer);
        let mut out = Vec::new();
        // 0.25 < 0.5 passes, 0.75 fails: record 0 is removed and placed, record 1 only removed.
        t.reset(&mut Seq(vec![8192, 24576]), &mut out);
        assert_eq!(out, vec![Action::Remove(0), Action::Place(0), Action::Remove(1)]);
        out.clear();
        // The fired timer trigger's event waits for the clock to pass its delay (no clock added).
        t.update(-3.5, &[], &[], &mut out);
        assert!(out.is_empty());
        t.update(-2.9, &[], &[], &mut out);
        assert_eq!(out, vec![Action::Start(0, Racer::Reset, 0.0)]);
        // Both leave the active list in state 3 (FUN_005A3C10 calls vt+0x38 for the unrolled one at once).
        assert!(t.active.is_empty() && t.timer[0].state == 3 && t.timer[1].state == 3);
    }

    #[test]
    fn min_and_max_pick_distinct_events() {
        let events = (0..4).map(|i| ev(10, i, 0.0)).collect();
        let mut t = Triggers::new(&[trig(TriggerShape::Circle { centre: Vec3::ZERO, radius: 8.0 }, 1.0, 1, 2, events)], &[]);
        let mut out = Vec::new();
        // Roll 0 (passes), count 1 + 5 % 2 = 2, first 6 % 4 = 2, then (2 + 7 % 3 + 1) % 4 = 0.
        t.reset(&mut Seq(vec![0, 5, 6, 7]), &mut out);
        assert_eq!(t.positional[0].chosen, vec![2, 0]);
        assert_eq!(&out[4..], &[Action::Place(2), Action::Place(0)]);
        // Driving into the circle fires it with the clock added: the events run on the next update past it.
        out.clear();
        t.update(10.0, &[(Vec3::new(9.0, 0.0, 0.0), Vec3::new(7.0, 0.0, 0.0), 12.0)], &[], &mut out);
        assert_eq!(out, vec![]);
        t.update(10.1, &[(Vec3::new(7.0, 0.0, 0.0), Vec3::new(6.0, 0.0, 0.0), 11.0)], &[], &mut out);
        assert_eq!(out, vec![Action::Start(2, Racer::Player(0), 12.0), Action::Start(0, Racer::Player(0), 12.0)]);
    }

    #[test]
    fn a_lap_prepares_its_racers_nitro_triggers_again() {
        let nitro = |racer: i32, prop: i32, kind: i32| {
            let mut e = ev(kind, racer, 0.0);
            e.mode = 4;
            let mut t = trig(TriggerShape::Circle { centre: Vec3::ZERO, radius: 8.0 }, 1.0, -1, -1, vec![e]);
            (t.player, t.opponent, t.reset_prop) = (false, racer, prop);
            t
        };
        let mut t = Triggers::new(&[nitro(0, -2, 16), nitro(1, -2, 16), nitro(0, 2, 16), nitro(0, -2, 10)], &[]);
        let mut out = Vec::new();
        t.reset(&mut Seq(vec![0; 4]), &mut out);
        // Opponent 0 drives through the circle: its three triggers fire and run.
        t.update(1.0, &[], &[(Vec3::new(9.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 20.0)], &mut out);
        t.update(1.1, &[], &[], &mut out);
        assert!(t.positional.iter().map(|s| s.state).eq([3, 1, 3, 3]));
        // Its lap with 2 laps left: trigger 0 (any lap) re-arms, trigger 2 waits for 1 lap left, the kind-10 one never.
        out.clear();
        t.lap(0, 2, &mut Seq(vec![0]), &mut out);
        assert!(t.positional.iter().map(|s| s.state).eq([1, 1, 3, 3]));
        t.lap(0, 1, &mut Seq(vec![0, 0]), &mut out);
        assert!(t.positional.iter().map(|s| s.state).eq([1, 1, 1, 3]));
        // The give-up reset ignores ResetProp.
        assert_eq!(t.give_up(0, &mut Seq(vec![0, 0]), &mut out), 2);
    }

    #[test]
    fn kinds_12_and_16_prepare_and_fire() {
        let mut nitro = ev(16, 1, -3.0);
        nitro.mode = 4;
        let timer = vec![trig(TriggerShape::Timer(0.0), 1.0, -1, -1, vec![nitro, ev(16, -1, -3.0)]), trig(TriggerShape::Timer(0.0), 1.0, -1, -1, vec![ev(12, 0, -3.0)])];
        let mut t = Triggers::new(&[], &timer);
        let mut out = Vec::new();
        // The prepare names the racer (an index of −1 has none); the fire carries the event's mode.
        t.reset(&mut Seq(vec![0, 0]), &mut out);
        assert_eq!(out, vec![Action::RacerPrepare(1), Action::Train { record: 0, fire: false }]);
        out.clear();
        t.update(-2.9, &[], &[], &mut out);
        assert_eq!(out, vec![Action::Racer { racer: 1, mode: 4 }, Action::Other { kind: 16, index: -1 }, Action::Train { record: 0, fire: true }]);
    }

    #[test]
    fn a_garage_door_opens_and_closes_behind_the_player() {
        let mut t = Triggers::new(&[], &[]);
        // San Diego's own door (prop 7, at its garage point 0).
        let at = Vec3::new(379.85, 0.15, -86.69);
        assert_eq!(garage_destination(0, at), 0);
        assert_eq!(garage_destination(0, Vec3::new(91.92, 0.15, 417.67)), 2);
        assert_eq!(garage_destination(3, at), 3);
        t.add_garage_door(GarageDoor { prop: 7, at, x_row: Vec3::X, radius: 4.0, city: 0 });
        t.doors_live = true;
        let mut out = Vec::new();
        // The reset rolls both (one draw each) and closes the door.
        t.reset(&mut Seq(vec![0, 0]), &mut out);
        assert_eq!(out, vec![Action::PropState { prop: 7, state: 2 }]);
        out.clear();
        // Driving into the 20 m circle opens it at once.
        let outside = at + Vec3::new(0.0, 0.0, 25.0);
        let inside = at + Vec3::new(0.0, 0.0, 15.0);
        t.update(5.0, &[(outside, inside, 10.0)], &[], &mut out);
        assert_eq!(out, vec![Action::PropState { prop: 7, state: 4 }]);
        out.clear();
        // 10 s on, still near: it stays open; once the car is away it closes and the circle is armed again.
        t.update(15.5, &[(inside, inside, 0.0)], &[], &mut out);
        assert!(out.is_empty());
        let away = at + Vec3::new(0.0, 0.0, 30.0);
        t.update(16.0, &[(inside, away, 0.0)], &[], &mut out);
        assert_eq!(out, vec![Action::PropState { prop: 7, state: 2 }]);
        assert!(t.active.is_empty() && t.positional[1].state == 1);
        // Crossing the line fires the garage and re-arms.
        out.clear();
        t.update(17.0, &[(at + Vec3::new(0.0, 0.0, 1.0), at - Vec3::new(0.0, 0.0, 1.0), 5.0)], &[], &mut out);
        assert!(out.contains(&Action::Garage { city: 0 }));
        // Without FUN_003F0108's condition the circle never fires.
        t.doors_live = false;
        out.clear();
        t.update(30.0, &[(outside, inside, 10.0)], &[], &mut out);
        assert!(!out.contains(&Action::PropState { prop: 7, state: 4 }));
    }
}

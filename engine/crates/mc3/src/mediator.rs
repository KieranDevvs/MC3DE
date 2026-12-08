//! The career's race mediator (X-13; progress.md "Race mediator"): flow +0x18 (FUN_004CCAC0, vtable 0x634130, tune
//! `tune.racesetup`) with its AI setup +0x70 (FUN_004D57A8, vtable 0x6342D0, tune `vehilcesetup.progress`) and that
//! setup's vehicle selector +0x10 (FUN_004D7C30, vtable 0x634358). Before a career race runs, the mediator decides
//! from the record's flow (main, side quest, filler, Tokyo) and career order whether cops and a race starter take
//! part, how many opponents race, which cars they drive (a weighted pick among the AI-unlocked cars, bounded by a
//! memory budget) and with which presets and upgrade levels; FUN_004CD2B0 then copies the record into the race
//! set-up block DAT_00619B14.
//!
//! Random draws: the mediator's and the setup's use the knowledge base's `Seed` (+0xAE4); the vehicle selector's
//! weighted pick uses the selectors' global DAT_006D5558 ([`crate::flow::Flow::sel_seed`]).

use crate::career::{reward, Kind, RaceRec, Tables, Unlocker, VehicleRec};
use crate::flow::{self, draw, interp, lcg, Triple};
use crate::kb::{Kb, OpenRace};
use mc3_assets::tune::Tune;

/// The autocross race type (21) and the one without cops (18, `frenzy`).
const AUTOCROSS: i32 = 21;
const FRENZY: i32 = 18;

/// A flow's set-up basis (FUN_004CDD48 defaults; FUN_004CDD90 reads `<flow>_Start_…` / `<flow>_End_…`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    /// +0x00 `ProbabilityOfCops`, +0x04 `ProbabilityOfRaceStarter`, +0x08 `EmphasizeVehicleTypeVariety`.
    pub cops: f32,
    pub starter: f32,
    pub variety: f32,
    /// +0x0C / +0x0D `MinVehicleTypes` / `MaxVehicleTypes`.
    pub types: (u8, u8),
    /// +0x10 `EmphasizeHighOpponentNumber`.
    pub high: f32,
    /// +0x14 / +0x15 `MinOpponentNumber` / `MaxOpponentNumber`.
    pub opponents: (u8, u8),
}

impl Default for Basis {
    fn default() -> Basis {
        Basis { cops: 0.1, starter: 0.1, variety: 0.5, types: (1, 8), high: 0.5, opponents: (1, 8) }
    }
}

impl Basis {
    fn load(t: &Tune, prefix: &str) -> Basis {
        let d = Basis::default();
        let f = |k: &str, v: f32| t.f32(&format!("{prefix}_{k}"), v);
        let b = |k: &str, v: u8| t.i32(&format!("{prefix}_{k}"), v as i32) as u8;
        Basis {
            cops: f("ProbabilityOfCops", d.cops),
            starter: f("ProbabilityOfRaceStarter", d.starter),
            variety: f("EmphasizeVehicleTypeVariety", d.variety),
            types: (b("MinVehicleTypes", 1), b("MaxVehicleTypes", 8)),
            high: f("EmphasizeHighOpponentNumber", d.high),
            opponents: (b("MinOpponentNumber", 1), b("MaxOpponentNumber", 8)),
        }
    }

    /// FUN_004CD510: the floats lerped by `f`, the byte pairs by the career's integer interpolation.
    pub fn lerp(&self, end: &Basis, f: f32) -> Basis {
        let l = |a: f32, b: f32| a + (b - a) * f;
        let i = |a: u8, b: u8| interp(a as i32, b as i32, f) as u8;
        Basis {
            cops: l(self.cops, end.cops),
            starter: l(self.starter, end.starter),
            variety: l(self.variety, end.variety),
            types: (i(self.types.0, end.types.0), i(self.types.1, end.types.1)),
            high: l(self.high, end.high),
            opponents: (i(self.opponents.0, end.opponents.0), i(self.opponents.1, end.opponents.1)),
        }
    }
}

/// A flow's record (FUN_004CDF68, 0x34 bytes at mediator +0x84 + flow × 0x34).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlowBasis {
    /// +0x00 `CopsAndRaceStarter` (0): both may take part in one race.
    pub both: bool,
    pub start: Basis,
    pub end: Basis,
}

/// The flows of the records (table 0x619E18).
pub const FLOWS: [&str; 4] = ["MainFlow", "SideQuests", "FillerRaces", "TokyoRaces"];

/// `tune.racesetup` (FUN_004CDBD0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SetupTune {
    pub flows: [FlowBasis; 4],
    /// `COLimitFor_<n>_AINitros` +0x154.. (0).
    pub nitros: [i32; 4],
}

impl SetupTune {
    pub fn load(t: &Tune) -> SetupTune {
        let mut s = SetupTune::default();
        for (i, f) in FLOWS.iter().enumerate() {
            s.flows[i] = FlowBasis {
                both: t.bool(&format!("{f}_CopsAndRaceStarter"), false),
                start: Basis::load(t, &format!("{f}_Start")),
                end: Basis::load(t, &format!("{f}_End")),
            };
        }
        for (n, v) in s.nitros.iter_mut().enumerate() {
            *v = t.i32(&format!("COLimitFor_{}_AINitros", n + 1), 0);
        }
        s
    }
}

/// FUN_004D6938: a car's memory cost: a second car of a type already in the race costs less; bikes and cops
/// differ.
pub fn memory(dup: bool, bike: bool, cop: bool) -> i32 {
    match (dup, bike) {
        (true, true) if !cop => 0x3E800,
        (true, _) => 0x32000,
        (false, true) => 0x89800,
        (false, false) => 0x7D000,
    }
}

/// FUN_004D6F28: a uniform draw x shaped towards 1 by the emphasis p.
pub fn shape(x: f32, p: f32) -> f32 {
    let a = if x <= 1.0 - p || p == 0.0 { 0.0 } else { (x - (1.0 - p)) / p };
    let b = if x <= 1.0 - p && p != 1.0 { x / (1.0 - p) } else { 1.0 };
    a + (b - a) * (x + p) * 0.5
}

/// FUN_004D69F0: how many different cars fit the budget when `n` cars race (each new type a new bike's cost, each
/// repeat a repeated bike's).
pub fn types_in_budget(budget: i32, n: i32) -> i32 {
    let (a, b) = (memory(false, true, false), memory(true, true, false));
    if a * n < budget { budget / a } else { (budget - n * b) / (a - b) }
}

/// The vehicle selector's attributes (the table at 0x66D448; all weights (1, 1, 1), DAT_006F3250 by FUN_004D8600).
pub const VEHICLE_ATTRIBUTES: usize = 10;

/// The vehicle selector (FUN_004D7C30, 0x58 bytes; keep 7 (+0x14), its candidates the vehicle table).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleSelect {
    pub weights: [Triple; VEHICLE_ATTRIBUTES],
    /// +0x20 the city (5 none), +0x24 the race (−1), +0x28 the hookman (−1).
    pub city: i32,
    pub race: i32,
    pub hookman: i32,
    /// +0x2C/+0x30 the cars already chosen, +0x34/+0x38 the classes to prefer, +0x3C/+0x40 the classes required.
    pub chosen: Vec<i32>,
    pub prefer: Vec<i32>,
    pub require: Vec<i32>,
    /// +0x44 the career order (0xFF none).
    pub order: u8,
    /// +0x48..+0x50 the race's vehicle demand (acceleration, top speed, handling).
    pub demand: [f32; 3],
    /// +0x54 the player's skill ratio (1).
    pub skill: f32,
}

impl Default for VehicleSelect {
    fn default() -> VehicleSelect {
        let mut s = VehicleSelect {
            weights: [[1.0; 3]; VEHICLE_ATTRIBUTES],
            city: 5,
            race: -1,
            hookman: -1,
            chosen: Vec::new(),
            prefer: Vec::new(),
            require: Vec::new(),
            order: 0xFF,
            demand: [0.0; 3],
            skill: 1.0,
        };
        s.reset();
        s
    }
}

impl VehicleSelect {
    /// FUN_004D7E10 (with FUN_004D7FC8).
    pub fn reset(&mut self) {
        self.city = 5;
        self.race = -1;
        self.hookman = -1;
        self.order = 0xFF;
        self.chosen.clear();
        self.prefer.clear();
        self.require.clear();
        self.demand = [0.0; 3];
        self.skill = 1.0;
    }

    /// FUN_004D7E80: the race (its vehicle demand; none for city 5).
    pub fn set_race(&mut self, t: &Tables, city: i32, race: i32) {
        self.city = city;
        self.race = race;
        self.demand = match t.recs.get(city as usize).and_then(|l| l.get(race as usize)) {
            Some(r) if city != 5 => [r.demand(0), r.demand(1), r.demand(2)],
            _ => [0.0; 3],
        };
    }

    /// The vehicle attributes (FUN_004D8230, 80A8, 8288, 7FD8, 8110, 81A0, 82D8, 8388, 8438, 84E8).
    pub fn attribute(&self, t: &Tables, u: &Unlocker, kb: &Kb, i: usize, car: usize) -> Triple {
        let v = t.vehicle_recs.get(car).cloned().unwrap_or_default();
        let yes = |b: bool| if b { 1.0 } else { 0.0 };
        let class = v.class;
        let (s, e) = (v.co_start as i32, v.co_end as i32);
        let co = self.order as i32;
        match i {
            0 => [yes(u.is_unlocked(&kb.p, Kind::Builtin(reward::VAI), car as i32, true)), 0.0, 1.0],
            1 => [yes(!self.chosen.contains(&(car as i32))), 0.0, yes(!self.chosen.is_empty())],
            2 => [yes(!v.cop()), 0.0, 1.0],
            3 => {
                if self.order == 0xFF {
                    return [1.0, 0.0, 0.0];
                }
                let d = if co < s {
                    if co <= e { (s - co) * 2 } else { co - e }
                } else if e < co {
                    co - e
                } else {
                    return [1.0, 0.0, 1.0];
                };
                let f = 1.0 - d as f32 / 10.0;
                [if 1e-5 < f { f } else { 1e-5 }, 0.0, 1.0]
            }
            4 => [1.0, yes(self.prefer.contains(&class)), yes(!self.prefer.is_empty())],
            5 => [yes(self.require.contains(&class)), 0.0, yes(!self.require.is_empty())],
            6..=8 => {
                let k = i - 6;
                let x = v.co_fraction(self.order, true);
                let (a, b) = (v.performance(false, k), v.performance(true, k));
                [1.0, a + (b - a) * x, self.demand[k]]
            }
            _ => {
                if self.order == 0xFF {
                    return [1.0, 0.0, 0.0];
                }
                let mut f = if s < co {
                    if co < e { ((co - s) as f32 + 1.0) / ((e - s) as f32 + 1.0) } else { 1.0 }
                } else {
                    0.0
                };
                let mut k = self.skill;
                if k < 1.0 {
                    k = 1.0 / k;
                    f = 1.0 - f;
                }
                let w = (k - 1.0) * 3.0;
                [1.0, f * 2.5, if 1.0 < w { 1.0 } else { w }]
            }
        }
    }

    /// vt+0x2C (FUN_005E3718 with min evaluation 0 and the setup's `MinRatioToBestEval`): a car by weighted draw
    /// from DAT_006D5558, None without a candidate.
    pub fn pick(&self, t: &Tables, u: &Unlocker, kb: &Kb, seed: &mut i32, ratio: f32) -> Option<usize> {
        let count = t.vehicle_recs.len();
        if count == 0 {
            return None;
        }
        flow::select(&self.weights, 7, seed, 0.0, ratio, 0usize, |c| {
            *c += 1;
            *c < count
        }, |i, c| self.attribute(t, u, kb, i, c))
    }
}

/// The AI setup (FUN_004D57A8, mediator +0x70; reset FUN_004D6890).
#[derive(Clone, Debug, PartialEq)]
pub struct AiSetup {
    /// `MinRatioToBestEval` +0x14 (0.5 before the tune; the shipped 0.85).
    pub min_ratio: f32,
    /// +0x18: a side-quest race (the selector's skill ratio is not set).
    pub side_quest: bool,
    /// +0x1C the vehicle-type variety emphasis, +0x20 the high-opponent-count emphasis.
    pub variety: f32,
    pub high: f32,
    /// +0x24 / +0x28 the opponent count range, +0x2C / +0x30 the vehicle-type range.
    pub opponents: (i32, i32),
    pub types: (i32, i32),
    /// +0x34 a forced opponent count (−1 none), +0x38 the opponents already set, +0x3C those of them not to shuffle,
    /// +0x40 the first slot given a random preset.
    pub forced: i32,
    pub preset: i32,
    pub fixed: i32,
    pub config_from: i32,
    /// +0x44: an autocross race counts its opponents like any other (else it takes any number without a budget).
    pub autocross_budget: bool,
    pub select: VehicleSelect,
}

impl AiSetup {
    pub fn new(tune: Option<&Tune>) -> AiSetup {
        let mut s = AiSetup {
            min_ratio: tune.map_or(0.5, |t| t.f32("MinRatioToBestEval", 0.5)),
            side_quest: false,
            variety: 0.5,
            high: 0.5,
            opponents: (1, 8),
            types: (1, 8),
            forced: -1,
            preset: 0,
            fixed: 0,
            config_from: 0,
            autocross_budget: false,
            select: VehicleSelect::default(),
        };
        s.reset();
        s
    }

    /// FUN_004D6890.
    pub fn reset(&mut self) {
        self.high = 0.5;
        self.types = (1, 8);
        self.forced = -1;
        self.autocross_budget = false;
        self.side_quest = false;
        self.variety = 0.5;
        self.opponents = (1, 8);
        self.preset = 0;
        self.fixed = 0;
        self.config_from = 0;
    }
}

/// What the opponent pick reads besides the record.
pub struct Env<'a> {
    pub t: &'a Tables,
    pub u: &'a Unlocker,
    pub kb: &'a mut Kb,
    /// DAT_006D5558, the selectors' seed.
    pub sel_seed: &'a mut i32,
    /// DAT_00619B10 +0x4C: the local players.
    pub players: i32,
    /// FUN_004D7F50's ratio: the order's difficulty over the career difficulty (FUN_004C2258 / FUN_004C2368).
    pub skill: f32,
}

impl Env<'_> {
    fn rec<'b>(&'b self, o: &OpenRace) -> Option<&'b RaceRec> {
        if o.r.race < 0 {
            return None;
        }
        self.t.recs.get(o.r.city as usize).and_then(|l| l.get(o.r.race as usize))
    }

    fn race_type(&self, o: &OpenRace) -> Option<i32> {
        self.rec(o).map(|r| r.race_type)
    }

    fn vehicle(&self, car: i32) -> VehicleRec {
        self.t.vehicle_recs.get(car as usize).cloned().unwrap_or_default()
    }

    fn hook_car(&self, o: &OpenRace) -> Option<(i32, String)> {
        if o.r.hookman == -1 {
            return None;
        }
        let h = self.t.hook_recs.get(o.r.city as usize)?.get(o.r.hookman as usize)?;
        (0 <= h.vehicle as i8).then(|| (h.vehicle as i8 as i32, h.config.clone()))
    }
}

/// FUN_004D6D50: the different cars of the first `n` opponents, in order.
pub fn distinct_cars(o: &OpenRace, n: usize) -> Vec<i32> {
    let mut v = Vec::new();
    for op in o.opponents.iter().take(n.min(8)) {
        let c = op[0] as i32;
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v
}

/// The race mediator (flow +0x18).
#[derive(Clone, Debug, PartialEq)]
pub struct Mediator {
    pub tune: SetupTune,
    pub setup: AiSetup,
    /// +0x74 the career order to set the race up for (−1: the record's, else the profile's).
    pub order: i32,
    /// +0x78 cops and +0x7C the race starter: 0 by chance, 1 never, 2 always.
    pub cops: i32,
    pub starter: i32,
    /// +0x80: an arcade race (the starter's memory is always kept free).
    pub arcade: bool,
}

/// The race set-up block's racer slots (DAT_00619B14 +0x274 + i × 0x2C).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    /// +0x274 the car (FUN_004BE7F0), +0x279 the config name (FUN_004BE888), +0x29C the upgrade level
    /// (FUN_004BE850); the flag +0x278 (FUN_004BE8E8) is set with them.
    pub car: i32,
    pub config: String,
    pub upgrade: i8,
}

/// The fields of the race set-up block DAT_00619B14 a career race entry (FUN_004C03B0) and FUN_004CD2B0 write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceSetup {
    /// +0x00 the city and the race (FUN_004BE370), +0x04 / +0x08 the time and weather (the cruise conditions'),
    /// +0x18 the race type.
    pub city: i32,
    pub race: i32,
    pub time: u32,
    pub weather: u32,
    pub race_type: i32,
    /// +0x0C and +0x10: 0 for autocross, else 4 (read by the race session, G-04).
    pub f0c: i32,
    pub slots: Vec<Option<Slot>>,
    /// +0x45: 0 no cops, 1 one, 2 several.
    pub cops: u8,
    /// +0x3D4: the racer slots in use (bit per slot).
    pub mask: u32,
    /// +0x40: the racers (the opponents for autocross or a race without a record, else 100).
    pub racers: i32,
    /// +0x20: a race starter.
    pub starter: bool,
    /// +0x44: the AI nitro level by the record's career order (FUN_004CDB58).
    pub nitros: u8,
}

impl Mediator {
    /// FUN_004CCAC0 with the tunes (`tune.racesetup`, `vehilcesetup.progress`).
    pub fn new(tune: Option<&Tune>, vehicle_tune: Option<&Tune>) -> Mediator {
        let mut m = Mediator {
            tune: tune.map_or_else(SetupTune::default, SetupTune::load),
            setup: AiSetup::new(vehicle_tune),
            order: -1,
            cops: 0,
            starter: 0,
            arcade: false,
        };
        m.reset();
        m
    }

    /// FUN_004CCC00.
    pub fn reset(&mut self) {
        self.order = -1;
        self.cops = 0;
        self.starter = 0;
        self.arcade = false;
        self.setup.reset();
    }

    /// FUN_004CD810: the record's flow: 3 Tokyo, 2 a filler, 1 a side quest, 0 the main flow.
    pub fn flow(o: &OpenRace) -> usize {
        if o.r.city == 3 {
            3
        } else if o.is_filler() {
            2
        } else if 0 <= o.r.side_quest {
            1
        } else {
            0
        }
    }

    /// FUN_004CFDF8: the difficulty key a race mediator's presets use in career: 1 a side quest, 2 a race without a
    /// task or hookman, else 0.
    pub fn career_key(o: &OpenRace) -> i32 {
        if 0 <= o.r.side_quest {
            1
        } else if o.task_type == 0 && o.r.hookman == -1 {
            2
        } else {
            0
        }
    }

    /// FUN_004CDB58: the AI nitro level for a career order (0..3 by the first three limits; 100 from the fourth).
    pub fn nitros(&self, co: i32) -> u8 {
        if self.tune.nitros[3] <= co {
            return 100;
        }
        let mut n = 0;
        for (i, &l) in self.tune.nitros[..3].iter().enumerate() {
            if l <= co && n <= i + 1 {
                n = i + 1;
            }
        }
        n as u8
    }

    /// FUN_004D6BD0: the memory the first `n` opponents take (none for an autocross race without a budget).
    fn opponents_cost(&self, e: &Env, o: &OpenRace, n: usize, budgeted: bool) -> i32 {
        if !budgeted && e.race_type(o) == Some(AUTOCROSS) {
            return 0;
        }
        let mut sum = 0;
        for i in 0..n.min(8) {
            let car = o.opponents[i][0] as i32;
            let dup = o.opponents[..i].iter().any(|p| p[0] as i32 == car);
            let v = e.vehicle(car);
            sum += memory(dup, v.bike(), v.cop());
        }
        sum
    }

    /// FUN_004CD958: the memory of the race's non-competitors (and with cops on, its cops).
    fn extras_cost(&self, e: &Env, rec: &RaceRec, cops: bool) -> i32 {
        let n = (rec.total - rec.opponents).max(0) as usize;
        let mut sum = 0;
        for i in 0..n {
            let (car, cop) = rec.car(i);
            let dup = (0..i).any(|j| {
                let (c, cp) = rec.car(j);
                c == car && (cops || !cp)
            });
            if cops || !cop {
                let v = e.vehicle(car);
                sum += memory(dup, v.bike(), v.cop());
            }
        }
        sum
    }

    /// FUN_004CD870: the memory left for opponents once the first `n` are in.
    pub fn budget(&self, e: &Env, o: &OpenRace, n: usize) -> i32 {
        let mut b = 0x2D5000;
        if o.flags & 0x08 != 0 || self.arcade {
            b -= 0x32000;
        }
        b -= e.players * 0x96000;
        b -= self.opponents_cost(e, o, n, self.setup.autocross_budget);
        if let Some(rec) = e.rec(o) {
            b -= self.extras_cost(e, rec, o.flags & 0x10 != 0);
        }
        b
    }

    /// FUN_004D6A88: how many opponents the memory allows past the first `k` (99 for autocross without a budget).
    fn opponents_in_budget(&self, e: &Env, o: &OpenRace, k: usize, budget: i32) -> i32 {
        let budgeted = self.setup.autocross_budget;
        if !budgeted && e.race_type(o) == Some(AUTOCROSS) {
            return 99;
        }
        let used = self.opponents_cost(e, o, k, budgeted);
        let bike = o.opponents[..k.min(8)].iter().any(|p| e.vehicle(p[0] as i32).bike());
        k as i32 + (budget - used) / memory(true, bike, false)
    }

    /// FUN_004D6100: a hookman's race starts with the hookman's car (its config kept by name).
    fn hookman_car(&self, e: &mut Env, o: &mut OpenRace) -> i32 {
        let Some((car, config)) = e.hook_car(o) else { return 0 };
        o.opponents[0][0] = car as i8;
        o.opponents[0][1] = match e.kb.free_config_slot() {
            Some(s) => {
                e.kb.car_configs[s] = config.chars().take(0x22).collect();
                -(s as i8 + 2)
            }
            None => -1,
        };
        1
    }

    /// FUN_004D61C8: pick cars until `want` different ones race; (the opponents now set, the hookman's car).
    fn pick(&mut self, e: &mut Env, o: &mut OpenRace, preset: i32, order: u8, want: i32) -> (i32, i32) {
        let (mut added, mut hook) = (0, 0);
        let mut first = preset;
        if preset == 0 {
            first = self.hookman_car(e, o);
            hook += first;
            added += first;
        }
        let mut chosen = distinct_cars(o, first as usize);
        let have = chosen.len() as i32;
        let more = want - have;
        let sel = &mut self.setup.select;
        sel.reset();
        sel.order = order;
        if 0 <= o.r.race {
            sel.set_race(e.t, o.r.city as i32, o.r.race as i32);
        }
        if !self.setup.side_quest {
            sel.skill = e.skill;
        }
        let side_quest = 0 <= o.r.side_quest;
        let bike = |e: &Env, c: i32| e.vehicle(c).bike();
        if side_quest {
            sel.require = vec![o.r.side_quest as i32];
        } else {
            let tokyo_open = o.r.city == 3
                && !e.t.generic("TokyoRacesComplete").is_some_and(|id| e.u.is_unlocked(&e.kb.p, Kind::Builtin(reward::GENERIC), id, false));
            if !o.is_filler() || tokyo_open {
                // Without a car among the opponents yet, a car (not a bike) is required.
                if chosen.iter().any(|&c| !bike(e, c)) {
                    sel.require.clear();
                } else {
                    let mut classes = Vec::new();
                    for v in &e.t.vehicle_recs {
                        if !v.bike() && !classes.contains(&v.class) && classes.len() < 11 {
                            classes.push(v.class);
                        }
                    }
                    sel.require = classes;
                }
            }
        }
        if o.r.hookman != -1 {
            sel.city = o.r.city as i32;
            sel.hookman = o.r.hookman as i32;
        }
        let mut prefer: Vec<i32> = Vec::new();
        for &c in &chosen {
            let cl = e.vehicle(c).class;
            if !prefer.contains(&cl) && prefer.len() < 11 {
                prefer.push(cl);
            }
        }
        let mut slot = first as usize;
        while (chosen.len() as i32) < have + more {
            sel.chosen = chosen.clone();
            sel.prefer = prefer.clone();
            // With no candidate the game keeps its stack's last value; the port takes car 0.
            let car = sel.pick(e.t, e.u, e.kb, e.sel_seed, self.setup.min_ratio).unwrap_or(0) as i32;
            chosen.push(car);
            if slot < 8 {
                o.opponents[slot][0] = car as i8;
            }
            let cl = e.vehicle(car).class;
            if !prefer.contains(&cl) && prefer.len() < 11 {
                prefer.push(cl);
            }
            if !bike(e, car) && !side_quest {
                sel.require.clear();
            }
            slot += 1;
        }
        sel.reset();
        added += more;
        (added, hook)
    }

    /// FUN_004D5E38 (with FUN_004D6DD8 and FUN_004D5FF0): the remaining slots repeat the chosen cars that suit the
    /// order (AI-unlocked, the order within 10 of the car's AI range), then the unfixed slots are shuffled.
    fn fill(&self, e: &mut Env, o: &mut OpenRace, n: i32, order: u8, filled: i32, fixed: i32) {
        let distinct = distinct_cars(o, filled.max(0) as usize);
        let co = order as i32;
        let mut cands: Vec<i32> = distinct
            .iter()
            .copied()
            .filter(|&c| {
                let v = e.vehicle(c);
                e.u.is_unlocked(&e.kb.p, Kind::Builtin(reward::VAI), c, true) && v.co_start as i32 - 10 <= co && co <= v.co_end as i32 + 10
            })
            .collect();
        if cands.is_empty() && filled < n {
            cands = distinct.iter().take(1).copied().collect();
        }
        let mut i = filled;
        while i < n && !cands.is_empty() {
            let r = lcg(&mut e.kb.seed) as usize % cands.len();
            if (i as usize) < 8 {
                o.opponents[i as usize][0] = cands[r] as i8;
            }
            i += 1;
        }
        for i in fixed..filled {
            if n - fixed == 0 {
                break;
            }
            let j = lcg(&mut e.kb.seed) % (n - fixed) + fixed;
            if i != j && (i as usize) < 8 && (j as usize) < 8 {
                o.opponents.swap(i as usize, j as usize);
            }
        }
    }

    /// FUN_004D67C0: each opponent's upgrade level, its car's place in its AI career-order range in percent.
    pub fn upgrades(t: &Tables, o: &mut OpenRace, order: u8) {
        for i in 0..(o.num_opponents as usize).min(8) {
            let x = t.vehicle_recs.get(o.opponents[i][0] as usize).cloned().unwrap_or_default().co_fraction(order, true);
            o.opponents[i][2] = (x * 100.0) as i32 as i8;
        }
    }

    /// FUN_004D6600: from slot `from` on, an opponent without a preset gets a random one of 10 its car's earlier
    /// slots do not use.
    fn presets(e: &mut Env, o: &mut OpenRace, from: i32) {
        let n = o.num_opponents as usize;
        for slot in from.max(0) as usize..n.min(8) {
            if o.opponents[slot][1] != -1 {
                continue;
            }
            let car = o.opponents[slot][0];
            let used = |j: usize| 0 <= o.opponents[j][1] && o.opponents[j][0] == car;
            let k = (0..slot).filter(|&j| used(j)).count() as i32;
            let mut r = lcg(&mut e.kb.seed) % (10 - k);
            for _ in 0..k {
                for j in 0..slot {
                    if used(j) && o.opponents[j][1] as i32 == r {
                        r += 1;
                    }
                }
            }
            o.opponents[slot][1] = r as i8;
        }
    }

    /// FUN_004D5898: the opponent count and cars for a budget at a career order; false when no car fits.
    pub fn opponents(&mut self, e: &mut Env, o: &mut OpenRace, budget: i32, order: u8) -> bool {
        let mut ok = true;
        let s = &self.setup;
        let rt = e.race_type(o);
        let (mut types, limit);
        if rt == Some(AUTOCROSS) {
            limit = 99;
            let hi = s.opponents.1;
            let lo = hi.min(4);
            types = lcg(&mut e.kb.seed) % (hi - lo + 1) + lo;
        } else {
            let f = shape(draw(&mut e.kb.seed), s.variety);
            limit = e.rec(o).map_or(8, |r| r.opponents as i32);
            types = interp(s.types.0, s.types.1, f);
            if let Some((car, _)) = e.hook_car(o) && e.vehicle(car).bike() && types < 2 {
                types = 2;
            }
        }
        types = types.min(limit).min(s.opponents.1);
        let forced = s.forced;
        let mut distinct;
        if !s.autocross_budget && rt == Some(AUTOCROSS) {
            distinct = if (0..100).contains(&forced) { forced } else { 99 };
        } else if forced == 0 {
            types = 0;
            distinct = 0;
        } else {
            if forced < 0 {
                distinct = types_in_budget(budget, s.opponents.0);
            } else {
                types = types.min(forced);
                distinct = types_in_budget(budget, forced).min(forced);
            }
            if distinct < 1 {
                ok = false;
            }
        }
        if 0 < s.preset {
            types = types.max(distinct_cars(o, s.preset as usize).len() as i32);
        }
        distinct = distinct.min(types);
        if distinct == 0 {
            o.num_opponents = 0;
            return ok;
        }
        let (preset, fixed, from, high, range) = (s.preset, s.fixed, s.config_from, s.high, s.opponents);
        let mut n = forced;
        let (mut added, mut hook) = (0, 0);
        if forced < 0 || forced != preset {
            // FUN_004D61C8 returns the count of different cars it was asked for.
            (added, hook) = self.pick(e, o, preset, order, distinct);
            if forced < 0 {
                let f = shape(draw(&mut e.kb.seed), high);
                n = interp(range.0, range.1, f).max(distinct).min(limit);
                n = n.min(self.opponents_in_budget(e, o, (preset + added).max(0) as usize, budget));
            }
        }
        o.num_opponents = n as u8;
        if 0 < n {
            self.fill(e, o, n, order, preset + added, fixed + hook);
            o.opponent_configs_set = true;
            Self::upgrades(e.t, o, order);
            Self::presets(e, o, from);
        }
        ok
    }

    /// FUN_004CCC58 "Setup basis": the record's flow basis lerped by the career order (Tokyo: by the Tokyo
    /// percentage), cops (+0x24 bit 0x10) and a race starter (bit 0x08) decided, the opponents picked (again without
    /// cops when none fit).
    pub fn setup_basis(&mut self, e: &mut Env, o: &mut OpenRace) {
        let flow = Self::flow(o);
        let order = if self.order < 0 {
            if o.career_order == 0xFF { e.kb.p.career_order } else { o.career_order }
        } else {
            self.order as u8
        };
        let fb = self.tune.flows[flow];
        let f = if flow == 3 { e.kb.tokyo_percent() as f32 / 100.0 } else { order as i32 as f32 / 200.0 };
        let b = fb.start.lerp(&fb.end, f);
        let rec = e.rec(o).cloned();
        let forced = self.setup.forced;
        o.flags &= 0xE7;
        let has_cops = rec.as_ref().is_some_and(|r| 0 < r.cop_count());
        let rt = rec.as_ref().map_or(-1, |r| r.race_type);
        let mut cops = if self.cops == 1 || !has_cops || rt == AUTOCROSS || rt == FRENZY { 1 } else { self.cops };
        let with = |o: &mut OpenRace, bit: u8, on: bool| if on { o.flags |= bit } else { o.flags &= !bit };
        with(o, 0x10, cops == 2);
        let mask = rec.as_ref().map_or(0, |r| r.cutscene_mask);
        let mut starter = if self.starter == 1 || mask == 0 {
            1
        } else if forced < 0 {
            self.starter
        } else if !rec.as_ref().is_some_and(|r| r.has_cutscene(forced + e.players)) {
            1
        } else {
            self.starter
        };
        with(o, 0x08, starter == 2);
        if cops == 0 {
            cops = if fb.both || self.starter != 2 || starter == 1 {
                if draw(&mut e.kb.seed) < b.cops { 2 } else { 1 }
            } else {
                1
            };
        }
        with(o, 0x10, cops == 2);
        let s = &mut self.setup;
        s.variety = b.variety;
        s.high = b.high;
        s.opponents = (b.opponents.0 as i32, b.opponents.1 as i32);
        s.types = (b.types.0 as i32, b.types.1 as i32);
        let budget = self.budget(e, o, 0);
        if !self.opponents(e, o, budget, order) {
            cops = 1;
            o.flags &= 0xEF;
            let budget = self.budget(e, o, 0);
            self.opponents(e, o, budget, order);
        }
        let left = self.budget(e, o, o.num_opponents as usize);
        if starter == 0 {
            starter = 1;
            if !fb.both && cops != 1 {
                o.flags &= 0xF7;
                return;
            }
            let n = o.num_opponents as i32 + e.players;
            if rec.as_ref().is_some_and(|r| r.has_cutscene(n)) && 0 <= left - 0x32000 && draw(&mut e.kb.seed) < b.starter {
                starter = 2;
            }
        }
        with(o, 0x08, starter == 2);
    }

    /// FUN_004CD2B0: the record into the race set-up block (`weather` its +8: in rain at most five opponents).
    pub fn slots(&self, t: &Tables, kb: &Kb, o: &OpenRace, weather: u32) -> RaceSetup {
        let mut n = o.num_opponents as usize;
        if weather == 2 {
            n = n.min(5);
        }
        let mut out = RaceSetup { slots: vec![None; n], mask: u32::MAX, ..Default::default() };
        for i in 0..n.min(8) {
            if 0 <= o.opponents[i][0] {
                out.slots[i] = Some(Slot {
                    car: o.opponents[i][0] as i32,
                    config: kb.opponent_config_name(o, i, &t.vehicles),
                    upgrade: o.opponents[i][2],
                });
            }
        }
        let rec = (0 <= o.r.race).then(|| t.recs.get(o.r.city as usize).and_then(|l| l.get(o.r.race as usize))).flatten();
        out.racers = n as i32;
        if let Some(r) = rec {
            for k in n..(r.opponents.max(0) as usize) {
                out.mask &= !(1u32 << (k & 31));
            }
            let cops = r.cop_count();
            if 0 < cops {
                let on = o.flags & 0x10 != 0;
                for k in 0..cops {
                    let bit = 1u32 << (r.cop_slot(k) as u32 & 31);
                    if on { out.mask |= bit } else { out.mask &= !bit }
                }
                out.cops = if on { if 1 < cops { 2 } else { 1 } } else { 0 };
            }
            if r.race_type != AUTOCROSS {
                out.racers = 100;
            }
        }
        out.starter = o.flags & 0x08 != 0;
        out.nitros = self.nitros(o.career_order as i32);
        out
    }

    /// FUN_0033E850 → FUN_004CD108 for an arcade race (any type but roam and tag): a descriptor for the city race
    /// (FUN_004C9BE8 / FUN_004C9980) at the player car's career order + 15 (FUN_004C3330, at most 200), the set-up's
    /// slot cars as its first `preset` opponents (FUN_004C9E48; MenuCustom's opponent car fills all `count` of them
    /// through FUN_004BE808, else none), the mediator reset (FUN_004CCC00) with that order (+0x74), no starter
    /// (+0x7C 1), cops never for a user race (+0x78 1), the AI set-up forced to `count` opponents (FUN_004D6910) with
    /// `preset` set (FUN_004D6918) and the side-quest flag (FUN_004D68D8, no skill ratio); then "Setup basis" and the
    /// set-up block (FUN_004CD2B0).
    #[allow(clippy::too_many_arguments)]
    pub fn arcade_setup(&mut self, e: &mut Env, city: i32, race: i32, count: i32, opponent_car: i32, car_order: i32, user_race: bool, weather: u32) -> (OpenRace, RaceSetup) {
        let order = (car_order + 15).min(200);
        let mut o = OpenRace::new(city as i8, race as i16);
        o.career_order = order as u8;
        let preset = if 0 <= opponent_car { count.clamp(0, 8) } else { 0 };
        for slot in o.opponents.iter_mut().take(preset as usize) {
            slot[0] = opponent_car as i8;
        }
        self.reset();
        self.order = order;
        self.starter = 1;
        self.arcade = false;
        self.setup.forced = count;
        self.setup.preset = preset;
        self.setup.fixed = 0;
        self.setup.side_quest = true;
        if user_race {
            self.cops = 1;
        }
        self.setup_basis(e, &mut o);
        let s = self.slots(e.t, e.kb, &o, weather);
        (o, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_costs_follow_the_table() {
        assert_eq!(memory(false, false, false), 0x7D000);
        assert_eq!(memory(true, false, false), 0x32000);
        assert_eq!(memory(false, true, false), 0x89800);
        assert_eq!(memory(true, true, false), 0x3E800);
        assert_eq!(memory(false, true, true), 0x89800);
        assert_eq!(memory(true, true, true), 0x32000);
        assert_eq!(memory(false, false, true), 0x7D000);
        // Budget for distinct types: 8 cars in 0x2D5000 − 0x96000.
        let b = 0x2D5000 - 0x96000;
        assert_eq!(types_in_budget(b, 8), (b - 8 * 0x3E800) / (0x89800 - 0x3E800));
        assert_eq!(types_in_budget(b, 1), b / 0x89800);
    }

    #[test]
    fn shape_spans_the_unit_range() {
        assert_eq!(shape(0.0, 0.5), 0.0 + (0.0 - 0.0) * 0.25);
        assert_eq!(shape(1.0, 0.5), 1.0);
        // No emphasis: x(x)/2.
        assert_eq!(shape(0.5, 0.0), 0.5 * 0.5 * 0.5);
    }

    #[test]
    fn nitro_levels_by_order() {
        let mut m = Mediator::new(None, None);
        m.tune.nitros = [0, 65, 100, 140];
        assert_eq!([m.nitros(0), m.nitros(64), m.nitros(65), m.nitros(139), m.nitros(140)], [1, 1, 2, 3, 100]);
    }

    #[test]
    fn career_keys() {
        let mut o = OpenRace::new(0, 3);
        assert_eq!(Mediator::career_key(&o), 2);
        o.r.hookman = 1;
        assert_eq!(Mediator::career_key(&o), 0);
        o.r.side_quest = 2;
        assert_eq!(Mediator::career_key(&o), 1);
    }
}

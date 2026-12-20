//! The career's task manager and task classes (X-13; progress.md "Task manager"): the registry FUN_004D18D0 (career
//! knowledge base +0x10, vtable 0x634258) with its running list +0x5C, retired list +0x68, flow-control index +0x74
//! and the two reward-state buffers +0x54 / +0x58 the scheduler FUN_004D2F38 compares; the task base FUN_004D16A8
//! (vtable 0x634208) and the classes `CareerStart`, `CruiseInGivenCity`, `Movie` and its six subclasses,
//! `GoToGarage` and the `Tournament` / `TokyoTournament` hookup of `tasks::Tournament`; and the part of the career
//! root DAT_00619E00 the tasks drive (`Root`).
//!
//! The virtual slots: +0x0C wants flow control, +0x10 flow control set, +0x14 start, +0x18 end, +0x2C step, +0x30
//! event, +0x34 race selected, +0x38 movie done, +0x3C retired state, +0x40 / +0x44 load / save, +0x48 the script
//! body. A task leaves flow control through FUN_004D1708 (the manager's FUN_004D3408) and retires itself through
//! FUN_004D16D0 (FUN_004D3050); here a slot returns those requests and the manager applies them, release first, as
//! every class calls them.

use crate::career::{Rewards, Tables, Unlocker};
use crate::kb::{Found, Kb, OpenRace};
use crate::tasks::{Entry, Seen, Tournament, TournamentDef, Words, AUTOCROSS_TUTORIAL, TOURNAMENT_TUTORIAL};

/// What the root asks of the systems outside the career logic: the remainders of its state entries and the setups
/// the tasks ask the race mediator for.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// FUN_004C0270 past its state part: the cruise in a city (the race-setup block DAT_00619B14, the flow's
    /// generation when the career order is the first, the rewards walk).
    Cruise(i32),
    /// FUN_004C03B0 past its state part: the race by uid (the mediator's setup, FUN_004CD2B0's slots).
    Race(u16),
    /// FUN_004BE918: the movie by name.
    Movie(String),
    /// DAT_00619B14 +0x40: the racer count of the next race (CareerStart's `NumOpponents`, a tournament's opponents).
    Racers(i32),
    /// The race mediator DAT_00619E00 +0x10 → +0x18's setup of a task's races (FUN_004AB118's / FUN_004A90C8's tail:
    /// the first race set up, its opponents copied to the others (FUN_004ACDA8), then FUN_004ACF18 sets up each
    /// race): the uids, the opponents, CareerStart's defined racers, and a tournament's vehicle class (11 any; None
    /// for CareerStart).
    SetupRaces { uids: Vec<u16>, opponents: i32, racers: i32, tour: Option<i32> },
    /// FUN_004C14E8: the cruise conditions' advance trigger.
    ConditionsTrigger,
}

/// The career root DAT_00619E00's flow state (FUN_004BF5A0).
#[derive(Clone, Debug)]
pub struct Root {
    /// +0x2C: 0 none, 1 the city menu, 3 cruise, 4 race, 5 movie, 6 a tournament's start, 7 the garage.
    pub state: i32,
    /// +0x30 the city (5 none), +0x34 the race uid, +0x36 the movie name (0x20 bytes).
    pub city: i32,
    pub uid: u16,
    pub movie: String,
    /// +0x20: the career changed (a task retired, a race done), +0x24 the state left for a front end, +0x28 the
    /// last event (−1).
    pub changed: bool,
    pub left_state: i32,
    pub last_event: i32,
    /// +0x56 / +0x57: holds the state's request back (a task drives it).
    pub menu_hold: bool,
    pub hold: bool,
    pub effects: Vec<Effect>,
}

/// DAT_0066C5C8, the city a cruise starts in with no current city (read only; 0 in the executable).
pub const DEFAULT_CITY: i32 = 0;

impl Default for Root {
    fn default() -> Root {
        Root { state: 0, city: 5, uid: 0, movie: String::new(), changed: false, left_state: 0, last_event: -1, menu_hold: false, hold: false, effects: Vec::new() }
    }
}

impl Root {
    /// FUN_004C0940: a new city clears the uid.
    pub fn set_city(&mut self, city: i32) {
        if self.city != city {
            self.uid = 0;
        }
        self.city = city;
    }

    /// FUN_004C0960: the uid, and the city its record is in (5 for none; an unknown uid crashes the game).
    pub fn set_uid(&mut self, kb: &Kb, uid: u16) {
        self.uid = uid;
        self.city = if uid == 0 { 5 } else { kb.find(uid).map_or(5, |f| kb.rec(f).r.city as i32) };
    }

    /// FUN_004C08D8: no state, city or uid, no movie.
    pub fn clear(&mut self) {
        self.state = 0;
        self.set_city(5);
        self.uid = 0;
        self.movie.clear();
    }

    /// FUN_004C0898: cleared (FUN_004C08D8) and the holds released (FUN_004C08C8).
    pub fn reset(&mut self) {
        self.clear();
        self.hold = false;
        self.menu_hold = false;
    }

    fn leave_race(kb: &mut Kb, city: Option<i32>) {
        kb.set_current_index(None);
        if let Some(c) = city {
            kb.set_city(c);
        }
        kb.selected = -1;
    }

    /// FUN_004C0200: the city menu.
    pub fn city_menu(&mut self, kb: &mut Kb, city: i32) {
        self.state = 1;
        self.set_city(city);
        self.uid = 0;
        Self::leave_race(kb, Some(city));
    }

    /// FUN_004C0270's state part: cruising a city.
    pub fn cruise(&mut self, kb: &mut Kb, city: i32) {
        self.state = 3;
        self.set_city(city);
        self.uid = 0;
        Self::leave_race(kb, Some(city));
        self.effects.push(Effect::Cruise(city));
    }

    /// FUN_004C03B0's state part: the race by uid, made current and selected (an open race; another uid crashes the
    /// game).
    pub fn race(&mut self, kb: &mut Kb, uid: u16) {
        let i = kb.find_open(uid);
        self.state = 4;
        self.set_uid(kb, uid);
        kb.set_current(uid);
        kb.selected = i.map_or(-1, |i| i as i32);
        self.effects.push(Effect::Race(uid));
    }

    /// FUN_004C0540: the movie by name.
    pub fn movie(&mut self, kb: &mut Kb, name: &str) {
        self.state = 5;
        self.movie = name.chars().take(0x1F).collect();
        Self::leave_race(kb, None);
        self.effects.push(Effect::Movie(name.to_string()));
    }

    /// FUN_004C05C8: the garage.
    pub fn garage(&mut self) {
        self.state = 7;
    }

    /// FUN_004C0830: the update's start with no state: reset, then cruise the current city (`DEFAULT_CITY` with
    /// none).
    pub fn start(&mut self, kb: &Kb) {
        self.reset();
        self.state = 3;
        self.set_city(if kb.city == 5 { DEFAULT_CITY } else { kb.city });
        self.uid = 0;
    }
}

/// The player's car as the movie tasks test it (DAT_00619B14 +0x120, none outside a car).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    /// FUN_004AE568(car, 0, 6) / (car, 5, 1): the car's nitrous / hydraulics ability values are set.
    pub nitrous: bool,
    pub hydraulics: bool,
    /// The vehicle type record (DAT_006E0170 + 0x1C · type): +4 set (FUN_004B21E0 false), and a motorcycle class
    /// (+8 in 5, 6, 7, 10; FUN_004B2188).
    pub rec4: bool,
    pub motorcycle: bool,
}

/// What the career reads of the game beyond itself.
#[derive(Clone, Copy, Debug)]
pub struct World {
    pub car: Option<Car>,
    /// The player's vehicle type (−1 none) and its performance setting, which FUN_004C3438 keys the fillers by.
    pub vehicle: i32,
    pub perf: i8,
    /// DAT_006E08FC: the cars in the player's garage (up to 30 slots of 0x104 bytes at DAT_006E0900).
    pub owned_cars: u8,
}

impl Default for World {
    fn default() -> World {
        World { car: None, vehicle: -1, perf: 0, owned_cars: 0 }
    }
}

/// The data a task works on.
pub struct Ctx<'a> {
    pub root: &'a mut Root,
    pub kb: &'a mut Kb,
    pub t: &'a Tables,
    pub u: &'a Unlocker,
    pub rewards: &'a Rewards,
    pub world: World,
}

/// A saved field (the save writer's FUN_005D07C0 / FUN_005D1C50 / FUN_005D7610 families).
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Int(i32),
    Bool(bool),
    Str(String),
    /// FUN_005D8A00 / FUN_005D8918.
    Float(f32),
    /// A fixed block (FUN_005D8E20's 3-byte opponent config, FUN_005D7720's 0x14-byte cruise start data).
    Bytes(Vec<u8>),
}

/// A task's or the manager's saved fields, in write order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    pub items: Vec<(String, Field)>,
    pos: usize,
    /// A binary career stream the fields are read from as they are asked for (`from_stream`).
    src: Option<crate::careerstream::Reader>,
}

impl Fields {
    /// The fields of a career block's binary stream (`careerstream`), decoded as the loaders read them.
    pub fn from_stream(bytes: &[u8]) -> anyhow::Result<Fields> {
        Ok(Fields { src: Some(crate::careerstream::Reader::new(bytes)?), ..Default::default() })
    }

    /// Whether a stream's every byte was read (true without a stream).
    pub fn stream_done(&self) -> bool {
        self.src.as_ref().is_none_or(|r| r.done())
    }

    pub fn put(&mut self, key: &str, v: Field) {
        self.items.push((key.to_string(), v));
    }

    fn next(&mut self, key: &str) -> Option<Field> {
        if self.pos == self.items.len()
            && let Some(r) = &mut self.src
        {
            let v = r.next(key)?;
            self.items.push((key.to_string(), v));
        }
        let (k, v) = self.items.get(self.pos)?;
        if !k.eq_ignore_ascii_case(key) {
            return None;
        }
        self.pos += 1;
        Some(v.clone())
    }

    pub fn int(&mut self, key: &str) -> i32 {
        match self.next(key) {
            Some(Field::Int(v)) => v,
            _ => 0,
        }
    }

    pub fn bool(&mut self, key: &str) -> bool {
        matches!(self.next(key), Some(Field::Bool(true)))
    }

    pub fn str(&mut self, key: &str) -> String {
        match self.next(key) {
            Some(Field::Str(v)) => v,
            _ => String::new(),
        }
    }

    pub fn float(&mut self, key: &str) -> f32 {
        match self.next(key) {
            Some(Field::Float(v)) => v,
            _ => 0.0,
        }
    }

    pub fn bytes(&mut self, key: &str) -> Vec<u8> {
        match self.next(key) {
            Some(Field::Bytes(v)) => v,
            _ => Vec::new(),
        }
    }

    pub fn rewind(&mut self) {
        self.pos = 0;
    }
}

/// A `MovieRaceSequence` (FUN_004AC9A0: 8-byte entries, the name, +4 a movie, +6 the race record's uid).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sequence {
    pub entries: Vec<Entry>,
    pub uids: Vec<u16>,
}

impl Sequence {
    fn parse(w: &mut Words) -> Sequence {
        let entries = crate::tasks::sequence(w);
        Sequence { uids: vec![0; entries.len()], entries }
    }

    /// FUN_004ACB48(seq, 0).
    pub fn races(&self) -> usize {
        self.entries.iter().filter(|e| !e.movie).count()
    }

    /// FUN_004ACBD8(seq, 0, n): the entry of the n-th race, −1 for none.
    pub fn race_entry(&self, n: i32) -> i32 {
        if n < 0 {
            return -1;
        }
        self.entries.iter().enumerate().filter(|(_, e)| !e.movie).nth(n as usize).map_or(-1, |(i, _)| i as i32)
    }

    fn race_uids(&self) -> Vec<u16> {
        self.entries.iter().zip(&self.uids).filter(|(e, _)| !e.movie).map(|(_, &u)| u).collect()
    }

    /// FUN_004ACC88: each race put aside as a new record (purpose 4) with the task's (type, instance), its uid
    /// kept; false at a name no city has.
    fn put_aside(&mut self, kb: &mut Kb, t: &Tables, task: Option<(u16, u32)>) -> bool {
        for i in 0..self.entries.len() {
            if self.entries[i].movie {
                continue;
            }
            let Some((city, race)) = t.race(&self.entries[i].name) else { return false };
            let k = kb.add_put_aside(city as i8, race as i16);
            kb.put_aside[k].purpose = 4;
            self.uids[i] = kb.put_aside[k].o.r.uid;
            if let Some((ty, inst)) = task {
                kb.put_aside[k].o.task_type = ty;
                kb.put_aside[k].o.task = inst;
            }
        }
        true
    }

    /// FUN_004ACFE8: each race record's career order.
    fn set_orders(&self, kb: &mut Kb, order: u8) {
        for uid in self.race_uids() {
            if let Some(f) = kb.find(uid) {
                kb.rec_mut(f).career_order = order;
            }
        }
    }
}

/// FUN_004ACDA8: a sequence's first race's opponents copied to its other races (named configs taken again).
pub fn copy_opponents(kb: &mut Kb, t: &Tables, uids: &[u16], from: Found) {
    {
        let src: OpenRace = *kb.rec(from);
        for &uid in uids {
            let Some(f) = kb.find(uid) else { continue };
            if f == from {
                continue;
            }
            kb.rec_mut(f).num_opponents = src.num_opponents;
            for i in 0..src.num_opponents as usize {
                kb.rec_mut(f).opponents[i] = src.opponents[i];
                if src.opponents[i][1] < 0 {
                    let name = kb.opponent_config_name(&src, i, &t.vehicles);
                    kb.set_config_name(f, i, &name);
                }
            }
            kb.rec_mut(f).opponent_configs_set = src.opponent_configs_set;
        }
    }
}

impl Sequence {

    /// FUN_004AD140: the race uids, in race order.
    fn load(&mut self, f: &mut Fields) {
        let n = f.int("NumRaces");
        for k in 0..n {
            let e = self.race_entry(k);
            let uid = f.int("UniqueId") as u16;
            if 0 <= e {
                self.uids[e as usize] = uid;
            }
        }
    }

    /// FUN_004AD1F0.
    fn save(&self, f: &mut Fields) {
        let uids = self.race_uids();
        f.put("NumRaces", Field::Int(uids.len() as i32));
        for u in uids {
            f.put("UniqueId", Field::Int(u as i32));
        }
    }

    /// FUN_004C8270 → FUN_004C7F50 or FUN_004C7CD8 (FUN_004AB480 / FUN_004A8F90): the entry's race reopened when put
    /// aside; its open index.
    fn open_race(&self, kb: &mut Kb, e: usize) -> Option<usize> {
        let uid = self.uids[e];
        match kb.find_put_aside(uid) {
            Some(k) => Some(kb.reopen(k)),
            None => kb.find_open(uid),
        }
    }
}

/// A `Racers` entry (FUN_004AD368, 12 bytes): the string-table name, the vehicle type, the car config.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Racer {
    pub name: String,
    pub vehicle: i32,
    pub config: String,
}

/// `CareerStart` (FUN_004AB088, 0x28 bytes, vtable 0x633A10).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CareerStart {
    /// +0x10 `NumOpponents`, +0x14 the sequence, +0x1C `PosInMovieRaceSequence`, +0x20 `Racers`.
    pub opponents: i32,
    pub seq: Sequence,
    pub pos: i32,
    pub racers: Vec<Racer>,
}

impl CareerStart {
    /// FUN_004AB828.
    fn parse(text: &str, t: &Tables) -> CareerStart {
        let mut c = CareerStart::default();
        let mut w = Words::new(text);
        w.word();
        w.word();
        w.word(); // MovieRaceSequence
        w.word(); // {
        c.seq = Sequence::parse(&mut w);
        w.word(); // }
        if w.is("NumOpponents") {
            c.opponents = w.keyed_int();
        }
        if !c.seq.entries.is_empty() && w.optional("Racers") {
            w.word(); // {
            let n = w.keyed_int().max(0);
            for _ in 0..n {
                w.word(); // Racer
                w.word(); // {
                let mut r = Racer { vehicle: 0, ..Default::default() };
                if w.optional("Name") {
                    r.name = w.word().to_string();
                }
                if w.optional("VehicleType") {
                    r.vehicle = t.vehicle(w.word()) as i8 as i32;
                }
                if w.optional("CarConfig") {
                    r.config = w.word().to_string();
                }
                w.word(); // }
                c.racers.push(r);
            }
        }
        c
    }

    /// FUN_004AB698.
    fn done(&self) -> bool {
        let last = self.seq.race_entry(self.seq.races() as i32 - 1);
        last < self.pos
    }

    /// FUN_004AB118 (+0x14).
    fn start(&mut self, c: &mut Ctx, task: (u16, u32), first: bool) {
        if !first {
            return;
        }
        self.seq.put_aside(c.kb, c.t, Some(task));
        rewards_walk(c.rewards, c.u, c.kb);
        if self.opponents <= 0 {
            return;
        }
        let e = self.seq.race_entry(0);
        let Some(f) = (0 <= e).then(|| c.kb.find(self.seq.uids[e as usize])).flatten() else { return };
        c.kb.rec_mut(f).num_opponents = self.opponents as u8;
        self.seq.set_orders(c.kb, c.kb.p.career_order);
        for (i, r) in self.racers.iter().enumerate().take(8) {
            c.kb.rec_mut(f).opponents[i][0] = r.vehicle as i8;
            c.kb.set_config_name(f, i, &r.config);
        }
        // The mediator's part (the first race set up or its upgrades, the copy, each race set up) is the root's.
        let racers = self.racers.len() as i32;
        c.root.effects.push(Effect::SetupRaces { uids: self.seq.race_uids(), opponents: self.opponents, racers, tour: None });
    }

    /// FUN_004AB480 (+0x2C).
    fn step(&mut self, c: &mut Ctx, has_flow: bool, out: &mut Out) {
        if !has_flow {
            return;
        }
        if c.kb.city == 3 {
            out.release = true;
            return;
        }
        match c.root.state {
            3..=5 => {
                let Some(e) = self.seq.entries.get(self.pos as usize) else { return };
                if e.movie {
                    let name = e.name.clone();
                    c.root.movie(c.kb, &name);
                } else if let Some(i) = self.seq.open_race(c.kb, self.pos as usize) {
                    let uid = c.kb.open[i].r.uid;
                    c.root.race(c.kb, uid);
                    c.kb.open[i].career_order = c.kb.p.career_order;
                    c.root.effects.push(Effect::Racers(self.opponents));
                }
            }
            7 => c.root.garage(),
            1 => {
                let city = c.kb.city;
                c.root.city_menu(c.kb, city);
            }
            _ => {}
        }
    }

    /// FUN_004AB788: the next entry, or the sequence over (cruise the city, a race announced, released and retired).
    fn advance(&mut self, c: &mut Ctx, out: &mut Out) {
        self.pos += 1;
        if self.pos < self.seq.entries.len() as i32 {
            c.root.hold = true;
            return;
        }
        c.root.set_city(c.kb.city);
        c.root.state = 3;
        c.kb.announce_race = true;
        c.root.hold = false;
        out.release = true;
        out.retire = true;
    }
}

/// The `Movie` family's subclass (vtables 0x633CE0, 0x633C90, 0x633C40, 0x633BF0, 0x633BA0, 0x633B50, 0x633B00).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovieKind {
    Plain,
    Nitrous,
    Hydraulics,
    Motorcycle,
    FirstUnordered,
    FirstOrdered,
    InNewCity,
}

/// `Movie` (FUN_004ABC50, 0x30 bytes; `MovieInNewCity` 0x34).
#[derive(Clone, Debug, PartialEq)]
pub struct Movie {
    pub kind: MovieKind,
    /// +0x10 the sequence, +0x18 the position, +0x1C `AnnounceTutorial`, +0x1D `PlayBeforeGarage`, +0x20 `Mode`
    /// (0 Tokyo, 1 career, 2 any).
    pub seq: Sequence,
    pub pos: i32,
    pub announce: bool,
    pub before_garage: bool,
    pub mode: i32,
    /// +0x24 / +0x28 / +0x2C: the root's state, city (5) and uid when the movie took over.
    pub saved_state: i32,
    pub saved_city: i32,
    pub saved_uid: u16,
    /// `MovieInNewCity` +0x30 (5).
    pub city: i32,
}

impl Movie {
    fn new(kind: MovieKind) -> Movie {
        Movie { kind, seq: Sequence::default(), pos: 0, announce: false, before_garage: false, mode: 2, saved_state: 0, saved_city: 5, saved_uid: 0, city: 5 }
    }

    /// FUN_004AC058 (`MovieInNewCity` FUN_004AC870 adds `City`).
    fn parse(&mut self, text: &str, t: &Tables) {
        let mut w = Words::new(text);
        w.word();
        w.word();
        w.word(); // MovieRaceSequence
        w.word(); // {
        self.seq = Sequence::parse(&mut w);
        w.word(); // }
        self.announce |= w.optional("AnnounceTutorial");
        self.before_garage |= w.optional("PlayBeforeGarage");
        if w.optional("Mode") {
            if w.optional("Tokyo") {
                self.mode = 0;
            } else if w.optional("Career") {
                self.mode = 1;
            }
        } else {
            self.mode = 2;
        }
        if self.kind == MovieKind::InNewCity {
            w.word(); // City
            self.city = t.city(w.word()).map_or(5, |c| c as i32);
        }
    }

    fn mode_matches(&self, kb: &Kb) -> bool {
        self.mode == 2 || self.mode == (kb.city != 3) as i32
    }

    /// FUN_004ABCB0.
    fn base_wants(&self, c: &Ctx) -> bool {
        let ok = match c.root.state {
            5 => false,
            7 => self.before_garage && 0 < self.seq.entries.len(),
            _ => 0 < self.seq.entries.len(),
        };
        ok && self.mode_matches(c.kb)
    }

    /// The current race's type (FUN_004C7D80 on the root's uid → the record's race).
    fn race_type(c: &Ctx) -> Option<i32> {
        if c.root.state != 4 || c.root.uid == 0 {
            return None;
        }
        let r = c.kb.rec(c.kb.find(c.root.uid)?).r;
        c.t.recs.get(r.city as usize)?.get(r.race as usize).map(|x| x.race_type)
    }

    /// +0x0C.
    fn wants(&self, c: &Ctx) -> bool {
        let n = !self.seq.entries.is_empty();
        match self.kind {
            MovieKind::Plain => self.base_wants(c),
            // FUN_004AC200.
            MovieKind::Nitrous => c.world.car.is_some_and(|car| car.nitrous || (car.rec4 && !car.motorcycle)) && n,
            // FUN_004AC348.
            MovieKind::Hydraulics => c.world.car.is_some_and(|car| car.hydraulics) && n,
            // FUN_004AC440.
            MovieKind::Motorcycle => c.world.car.is_some_and(|car| car.motorcycle) && n,
            // FUN_004AC548 (FUN_004B9F08: race types 4..6).
            MovieKind::FirstUnordered => self.base_wants(c) && Self::race_type(c).is_some_and(|t| (4..=6).contains(&t)),
            // FUN_004AC688 (FUN_004B9ED0 in Tokyo).
            MovieKind::FirstOrdered => self.base_wants(c) && (c.kb.city != 3 || Self::race_type(c).is_some_and(|t| matches!(t, 7 | 8 | 9 | 19 | 21 | 22))),
            // FUN_004AC7F0.
            MovieKind::InNewCity => c.root.city == self.city,
        }
    }

    /// FUN_004ABD58 (+0x10).
    fn take(&mut self, root: &mut Root) {
        root.hold = true;
        self.saved_state = root.state;
        if root.state == 3 {
            self.saved_city = root.city;
        }
        if root.state == 4 {
            self.saved_uid = root.uid;
        }
    }

    /// FUN_004ABE40 (`MovieInNewCity` FUN_004AC828 first makes its city current).
    fn step(&mut self, c: &mut Ctx, has_flow: bool, out: &mut Out) {
        if !has_flow {
            return;
        }
        if self.kind == MovieKind::InNewCity {
            c.kb.set_city(self.city);
        }
        if self.mode_matches(c.kb) {
            // FUN_004ABEF8 (an entry that is not a movie hangs the game).
            if let Some(e) = self.seq.entries.get(self.pos as usize).filter(|e| e.movie) {
                let name = e.name.clone();
                c.root.movie(c.kb, &name);
            }
        } else {
            out.release = true;
        }
    }

    /// FUN_004ABEC0 → FUN_004ABF60: the next entry; past the last the root's saved state back (another state hangs
    /// the game), a tutorial announced, released and retired.
    fn movie_done(&mut self, c: &mut Ctx, out: &mut Out) {
        self.pos += 1;
        if self.pos < self.seq.entries.len() as i32 {
            return;
        }
        match self.saved_state {
            4 => c.root.set_uid(c.kb, self.saved_uid),
            3 => c.root.set_city(self.saved_city),
            7 => {}
            _ => return,
        }
        c.root.state = self.saved_state;
        if self.announce {
            c.kb.announce_race = true;
        }
        out.release = true;
        out.retire = true;
    }
}

/// A tournament task (FUN_004A7008, 0x1D4 bytes, vtable 0x6338E8): the series state and its races' uids.
#[derive(Clone, Debug)]
pub struct TournamentTask {
    pub t: Tournament,
    /// The sequence's race uids (+0x10 entries' +6).
    pub uids: Vec<u16>,
    /// +0xF4 `HasBeenAnnounced`, +0xE5 the start armed (a cruise update without the flash inside the marker).
    pub announced: bool,
    pub armed: bool,
    /// +0x18: the cruise's start marker (FUN_004A7400: the first race's start beacon, `.loc` record +0x14..+0x1C),
    /// None when not made (FUN_004A7A70 frees it at the deactivation).
    pub marker: Option<[f32; 3]>,
    /// The marker's part state for the local player (+0x74 / +0x94): 2 (fading in) at its making, stepped by
    /// FUN_003CA058 in the cruise update.
    pub part: crate::markers::Part,
    /// +0x86: the city of the first race (FUN_004B9548), −1 before an activation found it.
    pub city: i32,
}

/// What a tournament's cruise update (FUN_004A7B60's cruise branch) asks of the game.
#[derive(Clone, Debug, PartialEq)]
pub enum TourEvent {
    /// The announcement (FUN_003E6BF8, splash 28, and audio event 0x35): `TournamentAnnouncement` with the
    /// `NameLong` text, after `<city>_colon` and a line break when `city` is not the session's city. The map prompt
    /// holds `city` (+0x108) and the `NameShort` text (+0x10C, from the definition's +0x20), which the map's
    /// opening selects (FUN_0026F5C8).
    Announce { name_long: String, name_short: String, city: i32 },
    /// The series started at the marker (FUN_003E7EA8 with `Prepare_For_Tournament`).
    Start,
}

/// The cruise frame a tournament's update reads (FUN_004A7B60).
#[derive(Clone, Copy, Debug)]
pub struct CruiseTick {
    /// FUN_003E97A0 (`Hookmen::busy`).
    pub busy: bool,
    /// The player's car +0x13E (HEADLIGHTS held) and its position (FUN_0051B808 +0x24).
    pub flashing: bool,
    pub car: [f32; 3],
    /// The cruise's `RaceActivationRadius` (race +0x1394).
    pub radius: f32,
    /// The session's city (DAT_00619B10 +0).
    pub session_city: i32,
    /// The game step (DAT_00618E20) the markers' parts step by (FUN_003C9D80).
    pub dt: f32,
}

/// A tournament's start label (FUN_004A84D0's cruise branch).
#[derive(Clone, Debug, PartialEq)]
pub struct TourLabel {
    pub marker: [f32; 3],
    /// `NameLong` +0x24, `Prize` +0x34, `Reward` +0x3C (string-table keys).
    pub name_long: String,
    pub prize: f32,
    pub reward: Option<String>,
}

/// What a tournament's activation in its race (FUN_004A7400 with flow control) asks of the race.
#[derive(Clone, Debug, PartialEq)]
pub struct TourRace {
    /// The racers past the players are named (racer +0x58 vt+0x14) with the opponents' `Name` texts, in order
    /// (string-table keys).
    pub names: Vec<String>,
    /// Race state +0x32 = FUN_004A97B0(0): at the series' last race (or past it), so the rewards screen follows
    /// race state 9.
    pub rewards: bool,
}

/// What the standings step (FUN_004A7B60, +0xF0 = 2) does once past the series' last race (+0xF5).
#[derive(Clone, Debug, PartialEq)]
pub enum SeriesEnd {
    /// Lost (FUN_004A9710 clear): the pause object's +0x21C and race flag +6 cleared.
    Lost,
    /// Won: the race flags' label (+0): `ContinueTokyoChallenge` in Tokyo (knowledge base +0x50 = 3) or
    /// `ContinueCareer` when there is no `EndingMovieIfWon` and the sequence is done (+0x10 count ≤ +0xE0; flag +6
    /// cleared), else `Continue` (flags +0x0B / +0x0C cleared); then flags +7 / +4 cleared, the pause object's
    /// +0x21C set, `kTOU`, the percentages, the flow's generation and the career changed.
    Won(&'static str),
}

impl TournamentTask {
    fn new(def: TournamentDef) -> TournamentTask {
        let n = def.sequence.len();
        TournamentTask { t: Tournament::new(def), uids: vec![0; n], announced: false, armed: false, marker: None, part: crate::markers::Part { state: 2, timer: 0.0 }, city: -1 }
    }

    /// FUN_004A7A70 (+0x20, the deactivation at the game state's teardown): the marker and the label style freed.
    fn deactivate(&mut self) {
        self.marker = None;
    }

    /// FUN_004A7400's cruise branch (+0x1C, the activation at a game state's build, without flow control, in the
    /// cruise, race +0x10 = 1): the first race (FUN_004ACC48) found in a city's list (FUN_004B9548) keeps its city
    /// +0x86; in the knowledge base's city (+0x50) with the player's car matching `PerformanceGroup` /
    /// `VehicleClass` (vehicle record +4 / +8; 4 / 11 any) the marker is made at the race's start (FUN_003C9670:
    /// height +0x30 = 300, +0x34 = race +0x1398, look +0x68 = 11, +0x74 = 2) with its label style (FUN_003EEB58) and
    /// the start disarmed (+0xE5). Not yet announced, the speech's narrator name +0xE4 becomes `AudioAnnounce`
    /// (FUN_001A4578 → FUN_001B88B0, also when absent): returned as Some. The map record +0x78 (name, description,
    /// image, start, city, rewards) is the career map's (U-04).
    fn activate_cruise(&mut self, t: &Tables, kb: &Kb, car: Option<(i32, i32)>) -> Option<Option<String>> {
        let e = self.seq().race_entry(0);
        let (city, race) = t.race(&self.t.def.sequence.get(usize::try_from(e).ok()?)?.name)?;
        if kb.city == city as i32 {
            let (g, c) = car.unwrap_or((-1, -1));
            let fits = (self.t.def.group == crate::tasks::ANY_GROUP || g == self.t.def.group) && (self.t.def.class == crate::tasks::ANY_CLASS || c == self.t.def.class);
            if fits && let Some(r) = t.recs.get(city).and_then(|l| l.get(race)) {
                self.marker = Some(r.start);
                self.part = crate::markers::Part { state: 2, timer: 0.0 };
                self.armed = false;
            }
        }
        self.city = city as i32;
        (!self.announced).then(|| self.t.def.audio.clone())
    }

    /// FUN_004A7B60's cruise branch (+0x24): outside the knowledge base's city a tournament across the Tokyo
    /// boundary (either city 3) does nothing. With FUN_003E97A0 clear the map record is added (FUN_0028A570, U-04)
    /// and a tournament not yet announced is (`TourEvent::Announce`; +0x108 / +0x10C the city and `NameShort` for the
    /// map's callback FUN_0027AAF0, U-04). Then with a marker and FUN_003E97A0 clear: the marker steps (FUN_003CA058)
    /// and while the headlights are held a hit (FUN_003DC4A0(300, radius): horizontal
    /// distance ≤ radius + 0.9, −1 < dy < 300) starts the series when armed and not started (`enter_marker`); any
    /// other update arms it.
    fn cruise_update(&mut self, c: &mut Ctx, tick: &CruiseTick, out: &mut Vec<TourEvent>) {
        if c.kb.city != self.city && (c.kb.city == 3 || self.city == 3) {
            return;
        }
        if !tick.busy && !self.announced {
            out.push(TourEvent::Announce { name_long: self.t.def.name_long.clone(), name_short: self.t.def.name_short.clone(), city: self.city });
            self.announced = true;
        }
        let Some(m) = self.marker else { return };
        if tick.busy {
            return;
        }
        self.part.update(tick.dt);
        if tick.flashing {
            let cp = crate::race::Checkpoint { position: glam::Vec3::from_array(m), height: 300.0, radius: tick.radius, range: 0.0 };
            if crate::race::hit(&cp, glam::Vec3::from_array(tick.car), false, false).0 {
                if !self.t.started && self.armed {
                    self.enter_marker(c);
                    out.push(TourEvent::Start);
                }
                return;
            }
        }
        self.armed = true;
    }

    fn seen(kb: &Kb) -> Seen {
        Seen { tournament: kb.tournament_tutorial, autocross: kb.autox_tutorial }
    }

    fn seq(&self) -> Sequence {
        Sequence { entries: self.t.def.sequence.clone(), uids: self.uids.clone() }
    }

    /// FUN_004A9020: the entry's open race put aside again (purpose 4).
    fn put_back(&self, kb: &mut Kb, e: i64) {
        if e < 0 || self.t.def.sequence.get(e as usize).is_none_or(|x| x.movie) {
            return;
        }
        if let Some(i) = kb.find_open(self.uids[e as usize]) {
            let k = kb.put_aside_open(i);
            kb.put_aside[k].purpose = 4;
        }
    }

    /// FUN_004A8D30: every race put back (FUN_004A9348), the series reset and not started.
    fn restart(&mut self, kb: &mut Kb) {
        for e in 0..self.uids.len() {
            if self.uids[e] != 0 {
                self.put_back(kb, e as i64);
            }
        }
        self.t.restart(Self::seen(kb));
    }

    /// FUN_004A8DF8: lost or quit: cruise the city, released, restarted.
    fn end_lost(&mut self, c: &mut Ctx, out: &mut Out) {
        c.root.set_city(c.kb.city);
        c.root.state = 3;
        c.root.hold = false;
        out.release = true;
        self.restart(c.kb);
    }

    /// FUN_004A8CC0: won: cruise the city, every race run as lost (FUN_004A9270 → FUN_004C8498), released, retired.
    fn end_won(&mut self, c: &mut Ctx, out: &mut Out) {
        c.root.set_city(c.kb.city);
        c.root.state = 3;
        c.root.hold = false;
        for (e, x) in self.t.def.sequence.iter().enumerate() {
            if x.movie {
                continue;
            }
            let i = match c.kb.find_put_aside(self.uids[e]) {
                Some(k) => Some(c.kb.reopen(k)),
                None => c.kb.find_open(self.uids[e]),
            };
            if let Some(i) = i {
                c.kb.finish(i, false, true);
            }
        }
        out.release = true;
        out.retire = true;
    }

    /// FUN_004A7380 (+0x14).
    fn start(&mut self, c: &mut Ctx, task: (u16, u32), first: bool) {
        if !first {
            return;
        }
        let mut s = self.seq();
        s.put_aside(c.kb, c.t, Some(task));
        self.uids = s.uids;
        // FUN_004A9870: no prize money for the series' races.
        for (e, x) in self.t.def.sequence.iter().enumerate() {
            if !x.movie && let Some(f) = c.kb.find(self.uids[e]) {
                c.kb.rec_mut(f).prize = 0.0;
            }
        }
    }

    /// FUN_004A87E8 (+0x2C). The race just run has been scored by the results screen (FUN_004A7B60 → FUN_004A9570,
    /// `Tournament::score_rest`), so the step's repeat of it adds nothing.
    fn step(&mut self, c: &mut Ctx, out: &mut Out) {
        if !self.t.active {
            if self.t.started {
                self.restart(c.kb);
            }
            return;
        }
        if !self.t.started {
            out.release = true;
            self.restart(c.kb);
            return;
        }
        let prev = self.t.index as i64 - 1;
        if 0 <= prev && !self.t.def.sequence[prev as usize].movie {
            self.put_back(c.kb, prev);
        }
        if let Some(e) = self.t.def.sequence.get(self.t.index) {
            if e.movie {
                let name = e.name.clone();
                c.root.movie(c.kb, &name);
            } else if let Some(i) = self.seq().open_race(c.kb, self.t.index) {
                let uid = c.kb.open[i].r.uid;
                c.root.race(c.kb, uid);
                c.root.effects.push(Effect::Racers(self.t.def.opponents.len() as i32));
            }
            return;
        }
        let ending = if self.t.won() { self.t.def.if_won.clone() } else { self.t.def.if_lost.clone() };
        match ending {
            Some(m) => c.root.movie(c.kb, &m),
            None if self.t.won() => self.end_won(c, out),
            None => self.end_lost(c, out),
        }
    }

    /// FUN_004A8948 (+0x30).
    fn event(&mut self, c: &mut Ctx, e: i32, out: &mut Out) {
        if !self.t.active {
            return;
        }
        let seen = Self::seen(c.kb);
        match e {
            0 | 1 => {
                self.t.index += 1;
                self.t.skip_tutorials(seen);
                if e == 1 {
                    c.root.effects.push(Effect::ConditionsTrigger);
                }
            }
            3 => {
                let i = self.t.index as i64 - self.t.scored as i64;
                self.put_back(c.kb, i);
                self.t.reset_series();
                // FUN_004AD098: the step started again.
                match self.t.def.sequence.get(self.t.index) {
                    Some(x) if !x.movie => {
                        c.root.state = 4;
                        c.root.set_uid(c.kb, self.uids[self.t.index]);
                    }
                    Some(x) => {
                        c.root.state = 5;
                        c.root.movie = x.name.clone();
                    }
                    None => {}
                }
            }
            4 => self.end_lost(c, out),
            5 => {
                c.root.hold = false;
                out.release = true;
                if self.t.won() {
                    out.retire = true;
                } else {
                    self.restart(c.kb);
                }
            }
            6 => {
                c.root.hold = false;
                out.release = true;
                self.restart(c.kb);
            }
            _ => {}
        }
    }

    /// FUN_004A8AC0 (+0x38).
    fn movie_done(&mut self, c: &mut Ctx, out: &mut Out) {
        if !self.t.active {
            return;
        }
        if self.t.def.sequence.len() <= self.t.index {
            if self.t.won() { self.end_won(c, out) } else { self.end_lost(c, out) }
            return;
        }
        match self.t.def.sequence[self.t.index].name.as_str() {
            TOURNAMENT_TUTORIAL => c.kb.tournament_tutorial = true,
            AUTOCROSS_TUTORIAL => c.kb.autox_tutorial = true,
            _ => {}
        }
        self.t.index += 1;
        self.t.skip_tutorials(Self::seen(c.kb));
    }

    /// FUN_004A7B60's start (+0x24 in cruise): the flash inside the armed start marker starts the series (+0xE4;
    /// FUN_004A90C8's race setup, the seen tutorials skipped, the root's state 6, announced).
    pub fn enter_marker(&mut self, c: &mut Ctx) {
        if self.t.started || !self.armed {
            return;
        }
        self.t.started = true;
        let s = self.seq();
        let e = s.race_entry(0);
        if 0 <= e && let Some(f) = c.kb.find(self.uids[e as usize]) {
            if c.kb.rec(f).career_order == 0xFF {
                // Tokyo's races play at the player's car's filler key (FUN_004C3330).
                let order = if c.kb.rec(f).r.city == 3 {
                    crate::flow::filler_key(c.t, c.kb, c.world.vehicle, c.world.perf)
                } else {
                    c.kb.p.career_order
                };
                s.set_orders(c.kb, order);
                let (opponents, class) = (self.t.def.opponents.len() as i32, self.t.def.class);
                c.root.effects.push(Effect::SetupRaces { uids: s.race_uids(), opponents, racers: 0, tour: Some(class) });
            }
        }
        self.t.skip_tutorials(Self::seen(c.kb));
        c.root.state = 6;
        self.announced = true;
    }
}

/// A task object.
#[derive(Clone, Debug)]
pub enum Task {
    CareerStart(CareerStart),
    /// `CruiseInGivenCity` (0x14 bytes, vtable 0x633A60): +0x10 `City`.
    Cruise(i32),
    Movie(Movie),
    /// `GoToGarage` (0x14 bytes, vtable 0x633AB0): +0x10 `GarageRequested`; retired once the player owns a car.
    GoToGarage(bool),
    Tournament(Box<TournamentTask>),
}

/// A running task (the list +0x5C's 12-byte entries: type, instance name, object).
#[derive(Clone, Debug)]
pub struct Running {
    pub ty: u16,
    pub inst: usize,
    /// +0x0C `HasFlowCtrl`.
    pub has_flow: bool,
    pub task: Task,
}

/// A slot's requests of the manager.
#[derive(Clone, Copy, Debug, Default)]
struct Out {
    release: bool,
    retire: bool,
}

/// The task manager.
#[derive(Clone, Debug, Default)]
pub struct TaskMgr {
    /// The registry's types (`career::TASK_TYPES`, ids from 1) and the `tasks.progress` instances.
    pub types: Vec<String>,
    pub instances: Vec<(u16, String)>,
    /// The scripts by instance index (`tune/progress/taskdata/<type>.<instance>`, None when absent).
    pub scripts: Vec<Option<String>>,
    pub running: Vec<Running>,
    /// +0x68: (type, instance).
    pub retired: Vec<(u16, usize)>,
    /// +0x74.
    pub flow: Option<usize>,
    /// The unlocker's task rewards (type, instance) and their states this and last update (+0x54 / +0x58).
    pub keys: Vec<(u16, i32)>,
    pub states: Vec<bool>,
    pub last: Vec<bool>,
}

impl TaskMgr {
    pub fn new(t: &Tables, u: &Unlocker, taskdata: &std::path::Path) -> TaskMgr {
        let scripts = t
            .tasks
            .iter()
            .map(|(ty, inst)| {
                let name = format!("{}.{}", t.task_types[*ty as usize - 1], inst).to_ascii_lowercase();
                mc3_assets::overlay::read(taskdata.join(name)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
            })
            .collect();
        let keys = u.task_keys();
        TaskMgr { types: t.task_types.clone(), instances: t.tasks.clone(), scripts, states: vec![false; keys.len()], last: vec![false; keys.len()], keys, ..Default::default() }
    }

    /// FUN_004D3A10: a type id by name.
    pub fn type_id(&self, name: &str) -> Option<u16> {
        self.types.iter().position(|t| t.eq_ignore_ascii_case(name)).map(|i| i as u16 + 1)
    }

    /// FUN_004D3D98: an instance by name.
    pub fn instance(&self, ty: u16, name: &str) -> Option<usize> {
        self.instances.iter().position(|(t, n)| *t == ty && n.eq_ignore_ascii_case(name))
    }

    pub fn is_retired(&self, ty: u16, inst: usize) -> bool {
        self.retired.contains(&(ty, inst))
    }

    pub fn running_index(&self, ty: u16, inst: usize) -> Option<usize> {
        self.running.iter().position(|r| r.ty == ty && r.inst == inst)
    }

    /// The factory and constructor (FUN_004A6E68's factories; the classes that read their script in the constructor,
    /// FUN_004D17C0, read it here, the others at the start).
    fn create(&self, ty: u16, inst: usize, t: &Tables) -> Task {
        let text = self.scripts[inst].as_deref().unwrap_or("");
        let movie = |k| Task::Movie(Movie::new(k));
        match self.types[ty as usize - 1].as_str() {
            "CareerStart" => Task::CareerStart(CareerStart::parse(text, t)),
            "CruiseInGivenCity" => {
                let mut w = Words::new(text);
                w.word();
                w.word();
                w.word(); // City
                Task::Cruise(t.city(w.word()).map_or(5, |c| c as i32))
            }
            "Tournament" | "TokyoTournament" => Task::Tournament(Box::new(TournamentTask::new(TournamentDef::parse(text)))),
            "Movie" => movie(MovieKind::Plain),
            "MovieNitrous" => movie(MovieKind::Nitrous),
            "MovieHydraulics" => movie(MovieKind::Hydraulics),
            "MovieMotorcycle" => movie(MovieKind::Motorcycle),
            "MovieFirstUnordered" => movie(MovieKind::FirstUnordered),
            "MovieFirstOrdered" => movie(MovieKind::FirstOrdered),
            "MovieInNewCity" => movie(MovieKind::InNewCity),
            _ => Task::GoToGarage(false),
        }
    }

    /// FUN_004D2E58: created, pushed, started (+0x14).
    fn launch(&mut self, ty: u16, inst: usize, first: bool, c: &mut Ctx) -> usize {
        let task = self.create(ty, inst, c.t);
        self.running.push(Running { ty, inst, has_flow: false, task });
        let k = self.running.len() - 1;
        let id = (ty, inst as u32);
        match &mut self.running[k].task {
            Task::CareerStart(s) => s.start(c, id, first),
            Task::Movie(m) => m.parse(self.scripts[inst].as_deref().unwrap_or(""), c.t),
            Task::Tournament(s) => s.start(c, id, first),
            _ => {}
        }
        k
    }

    /// +0x0C.
    fn wants(&self, k: usize, c: &Ctx) -> bool {
        match &self.running[k].task {
            Task::CareerStart(s) => c.kb.city != 3 && !s.seq.entries.is_empty(),
            Task::Cruise(_) | Task::GoToGarage(_) => true,
            Task::Movie(m) => m.wants(c),
            Task::Tournament(s) => s.t.started,
        }
    }

    /// +0x10.
    fn set_flow(&mut self, k: usize, on: bool, root: &mut Root) {
        let r = &mut self.running[k];
        r.has_flow = on;
        match &mut r.task {
            Task::CareerStart(_) if on => root.hold = true,
            Task::Movie(m) if on => m.take(root),
            Task::Tournament(s) => s.t.active = on,
            _ => {}
        }
    }

    /// +0x3C.
    fn done(&self, k: usize) -> bool {
        match &self.running[k].task {
            Task::CareerStart(s) => s.done(),
            Task::GoToGarage(r) => *r,
            Task::Tournament(s) => s.t.won(),
            _ => false,
        }
    }

    /// FUN_004D3C38: a task condition holds when the instance is retired or running and reports itself retired.
    pub fn condition(&self, ty: u16, inst: usize) -> bool {
        self.is_retired(ty, inst) || self.running_index(ty, inst).is_some_and(|k| self.done(k))
    }

    /// FUN_004D3E08: retired instances of a type plus running ones reporting themselves retired.
    pub fn retired_count(&self, ty: u16) -> usize {
        self.retired.iter().filter(|r| r.0 == ty).count() + (0..self.running.len()).filter(|&k| self.running[k].ty == ty && self.done(k)).count()
    }

    /// The unlocker's view of the task conditions (`Profile::retired_tasks`, instance indices).
    pub fn sync(&self, kb: &mut Kb) {
        kb.p.retired_tasks = (0..self.instances.len()).filter(|&i| self.condition(self.instances[i].0, i)).map(|i| i as u16).collect();
    }

    /// FUN_004D3408.
    fn release(&mut self, root: &mut Root) {
        if let Some(k) = self.flow.take() {
            self.set_flow(k, false, root);
        }
    }

    /// FUN_004D3050: ended (+0x18), moved to the retired list, the flow index kept on its task; the career changed.
    fn retire(&mut self, k: usize, root: &mut Root) {
        let r = self.running.remove(k);
        self.retired.push((r.ty, r.inst));
        if let Some(f) = self.flow {
            if k < f {
                self.flow = Some(f - 1);
            } else if k == f {
                self.flow = None;
            }
        }
        root.changed = true;
    }

    fn apply(&mut self, k: usize, out: Out, c: &mut Ctx) {
        if out.release {
            self.release(c.root);
        }
        if out.retire {
            self.retire(k, c.root);
        }
        self.sync(c.kb);
    }

    /// FUN_004D2F38: the task rewards whose state turned on since the last update start their task unless it is
    /// retired or running.
    pub fn schedule(&mut self, c: &mut Ctx) {
        self.sync(c.kb);
        std::mem::swap(&mut self.states, &mut self.last);
        for (i, &(ty, id)) in self.keys.iter().enumerate() {
            self.states[i] = c.u.is_unlocked(&c.kb.p, crate::career::Kind::Task(ty), id, true);
        }
        for i in 0..self.keys.len() {
            let (ty, id) = self.keys[i];
            if self.states[i] == self.last[i] || !self.states[i] {
                continue;
            }
            let inst = id as usize;
            if (ty as usize) < 1 || self.types.len() < ty as usize || self.instances.len() <= inst {
                continue;
            }
            if !self.is_retired(ty, inst) && self.running_index(ty, inst).is_none() {
                self.launch(ty, inst, true, c);
            }
        }
        self.sync(c.kb);
    }

    /// FUN_004D3338: with no task in control, the first running one that wants it takes it.
    pub fn take_flow(&mut self, c: &mut Ctx) {
        if self.flow.is_some() {
            return;
        }
        for k in 0..self.running.len() {
            if self.wants(k, c) {
                self.flow = Some(k);
                self.set_flow(k, true, c.root);
                break;
            }
        }
    }

    /// +0x2C on one task.
    fn step_one(&mut self, k: usize, c: &mut Ctx) {
        let mut out = Out::default();
        let has_flow = self.running[k].has_flow;
        match &mut self.running[k].task {
            Task::CareerStart(s) => s.step(c, has_flow, &mut out),
            // FUN_004AB9A8.
            Task::Cruise(city) => {
                let city = *city;
                c.root.cruise(c.kb, city);
                out.release = true;
                out.retire = true;
            }
            Task::Movie(m) => m.step(c, has_flow, &mut out),
            // FUN_004ABB10.
            Task::GoToGarage(requested) => {
                if has_flow {
                    if c.world.owned_cars != 0 && *requested {
                        out.release = true;
                        out.retire = true;
                    } else {
                        c.root.garage();
                        *requested = true;
                    }
                }
            }
            Task::Tournament(s) => s.step(c, &mut out),
        }
        self.apply(k, out, c);
    }

    /// FUN_004D35B8: the controlling task steps; then, unless it gave control up, every task without control.
    /// Tasks are visited by index as the game's iterator does (a task retiring in the loop makes it skip the next).
    pub fn step(&mut self, c: &mut Ctx) {
        if let Some(f) = self.flow {
            self.step_one(f, c);
            if self.flow.is_none() {
                return;
            }
        }
        let mut k = 0;
        while k < self.running.len() {
            if !self.running[k].has_flow {
                self.step_one(k, c);
            }
            k += 1;
        }
    }

    /// The fan-outs FUN_004D3660 / FUN_004D3808: the controlling task first, then the others.
    fn fan_out(&mut self, c: &mut Ctx, mut f: impl FnMut(&mut Running, &mut Ctx, &mut Out)) {
        let first = self.flow.map(|k| (self.running[k].ty, self.running[k].inst));
        if let Some(k) = self.flow {
            let mut out = Out::default();
            f(&mut self.running[k], c, &mut out);
            self.apply(k, out, c);
        }
        let mut k = 0;
        while k < self.running.len() {
            if Some((self.running[k].ty, self.running[k].inst)) != first {
                let mut out = Out::default();
                f(&mut self.running[k], c, &mut out);
                self.apply(k, out, c);
            }
            k += 1;
        }
    }

    /// FUN_004D3660: the root's event (+0x30).
    pub fn event(&mut self, c: &mut Ctx, e: i32) {
        self.fan_out(c, |r, c, out| match &mut r.task {
            // FUN_004AB620.
            Task::CareerStart(s) if r.has_flow && e == 0 => s.advance(c, out),
            // FUN_004ABAD0.
            Task::GoToGarage(requested) if r.has_flow && e == 5 => {
                out.release = true;
                *requested = false;
            }
            Task::Tournament(s) => s.event(c, e, out),
            _ => {}
        });
    }

    /// FUN_004D3808: the movie done (+0x38).
    pub fn movie_done(&mut self, c: &mut Ctx) {
        self.fan_out(c, |r, c, out| match &mut r.task {
            // FUN_004AB660.
            Task::CareerStart(s) if r.has_flow => s.advance(c, out),
            Task::Movie(m) if r.has_flow => m.movie_done(c, out),
            Task::Tournament(s) => s.movie_done(c, out),
            _ => {}
        });
    }

    /// FUN_004D3458 (the game state's build in career, DAT_00619B00 = 2, at 0x1AA15C; vt+0x1C on every running task)
    /// in the cruise: each tournament without flow control deactivated first (the previous state's FUN_004D34B0) and
    /// activated (`TournamentTask::activate_cruise`; `car` the player's vehicle record's group and class). Returns
    /// the narrator name the last activation set (FUN_001B88B0), which the speech set-up FUN_001B9778 → FUN_001B88B8
    /// that follows (0x1AA268) loads as the pool `narrator/<name>`.
    pub fn activate_cruise(&mut self, t: &Tables, kb: &Kb, car: Option<(i32, i32)>) -> Option<Option<String>> {
        let mut narrator = None;
        for r in &mut self.running {
            if let Task::Tournament(s) = &mut r.task {
                s.deactivate();
                if !r.has_flow && let Some(n) = s.activate_cruise(t, kb, car) {
                    narrator = Some(n);
                }
            }
        }
        narrator
    }

    /// FUN_004A84D0's cruise branch: each tournament's start marker (look 11, `tournamentcp`) and its part while
    /// FUN_003E97A0 is clear (`busy`), drawn by FUN_003CB6E8 as the race's markers.
    pub fn cruise_markers(&self, busy: bool) -> Vec<([f32; 3], crate::markers::Part)> {
        if busy {
            return Vec::new();
        }
        self.running
            .iter()
            .filter_map(|r| match &r.task {
                Task::Tournament(s) => s.marker.map(|m| (m, s.part)),
                _ => None,
            })
            .collect()
    }

    /// The running tournament tasks (each makes at most one cruise marker).
    pub fn tournament_count(&self) -> usize {
        self.running.iter().filter(|r| matches!(r.task, Task::Tournament(_))).count()
    }

    /// FUN_004D3508 (the race's update FUN_003DE5C8 in career; vt+0x24 on every running task in order) in the
    /// cruise: the tournaments' cruise branch.
    pub fn cruise_update(&mut self, c: &mut Ctx, tick: &CruiseTick) -> Vec<TourEvent> {
        let mut out = Vec::new();
        for r in &mut self.running {
            if let Task::Tournament(s) = &mut r.task {
                s.cruise_update(c, tick, &mut out);
            }
        }
        out
    }

    /// Map previews cannot activate the other city's cruise or consume its announcements.
    pub fn map_tournaments(&self, t: &Tables, city: usize) -> Vec<([f32; 3], &crate::tasks::TournamentDef)> {
        self.running.iter().filter_map(|r| {
            let Task::Tournament(s) = &r.task else { return None };
            if r.has_flow { return None; }
            let def = &s.t.def;
            let first = def.sequence.iter().find(|e| !e.movie)?;
            let (c, race) = t.race(&first.name)?;
            if c != city { return None; }
            let marker = t.recs.get(c)?.get(race)?.start;
            Some((marker, def))
        }).collect()
    }

    /// FUN_004D3560 (the race's vt+0x48 FUN_003DEA60 in career; vt+0x28 on every running task) in the cruise: a
    /// label per tournament marker while FUN_003E97A0 is clear (`busy`; FUN_004A84D0 also draws the marker,
    /// FUN_003CB6E8, `cruise_markers`).
    pub fn cruise_labels(&self, busy: bool) -> Vec<TourLabel> {
        if busy {
            return Vec::new();
        }
        self.running
            .iter()
            .filter_map(|r| match &r.task {
                Task::Tournament(s) => s.marker.map(|marker| TourLabel { marker, name_long: s.t.def.name_long.clone(), prize: s.t.def.prize, reward: s.t.def.reward.clone() }),
                _ => None,
            })
            .collect()
    }

    /// The tournament in flow control (+0x74; its +0x0C set), whose race branches FUN_004A7400 / FUN_004A7B60 /
    /// FUN_004A84D0 run in its races.
    pub fn flow_tournament(&mut self) -> Option<&mut TournamentTask> {
        let k = self.flow?;
        match &mut self.running.get_mut(k)?.task {
            Task::Tournament(s) if s.t.active => Some(s),
            _ => None,
        }
    }

    /// FUN_004D2460: retired and running cleared, the reward states zeroed.
    pub fn reset(&mut self) {
        self.retired.clear();
        self.running.clear();
        self.flow = None;
        self.states.iter_mut().for_each(|s| *s = false);
        self.last.iter_mut().for_each(|s| *s = false);
    }

    /// FUN_004BFB88's task part (the root's update): no state starts a cruise; outside the city menu and a
    /// tournament's start the scheduler runs and control is taken; the state's request is made again unless held;
    /// the tasks step, and a change of control runs the update again.
    pub fn update(&mut self, c: &mut Ctx) {
        if c.root.state == 0 {
            c.root.start(c.kb);
        }
        c.root.last_event = -1;
        let s = c.root.state;
        if s != 1 && s != 6 {
            self.schedule(c);
            self.take_flow(c);
        }
        match c.root.state {
            1 if !c.root.hold => {
                let city = c.root.city;
                c.root.city_menu(c.kb, city);
            }
            3 if !c.root.hold => {
                let city = c.root.city;
                c.root.cruise(c.kb, city);
            }
            4 if !c.root.hold => {
                let uid = c.root.uid;
                c.root.race(c.kb, uid);
            }
            5 if !c.root.hold => {
                let m = c.root.movie.clone();
                c.root.movie(c.kb, &m);
            }
            6 => self.take_flow(c),
            7 if !c.root.hold => c.root.garage(),
            _ => {}
        }
        let before = self.flow.is_none();
        self.step(c);
        if before != self.flow.is_none() {
            self.update(c);
        }
    }

    /// FUN_004D2870.
    pub fn save(&self) -> Fields {
        let mut f = Fields::default();
        let name = |ty: u16| self.types[ty as usize - 1].clone();
        match self.flow {
            Some(k) => {
                f.put("FlowCtrlType", Field::Str(name(self.running[k].ty)));
                f.put("FlowCtrlName", Field::Str(self.instances[self.running[k].inst].1.clone()));
            }
            None => {
                f.put("FlowCtrlType", Field::Str(String::new()));
                f.put("FlowCtrlName", Field::Str(String::new()));
            }
        }
        f.put("NumRetiredTasks", Field::Int(self.retired.len() as i32));
        for &(ty, inst) in &self.retired {
            f.put("Type", Field::Str(name(ty)));
            f.put("Name", Field::Str(self.instances[inst].1.clone()));
        }
        f.put("NumRunningTasks", Field::Int(self.running.len() as i32));
        for r in &self.running {
            f.put("Type", Field::Str(name(r.ty)));
            f.put("Name", Field::Str(self.instances[r.inst].1.clone()));
            f.put("HasFlowCtrl", Field::Bool(r.has_flow));
            match &r.task {
                // FUN_004AB738.
                Task::CareerStart(s) => {
                    f.put("PosInMovieRaceSequence", Field::Int(s.pos));
                    s.seq.save(&mut f);
                }
                Task::GoToGarage(g) => f.put("GarageRequested", Field::Bool(*g)),
                // FUN_004A8C50.
                Task::Tournament(s) => {
                    s.seq().save(&mut f);
                    f.put("HasBeenAnnounced", Field::Bool(s.announced));
                    f.put("AlreadyWon", Field::Bool(s.t.won()));
                }
                _ => {}
            }
        }
        f
    }

    /// FUN_004D2528 (after FUN_004D2410 rebuilt the reward states, both zero): retired and running tasks; a saved
    /// task in control takes it back; `fixups` adds what old saves lack (CareerStart retired → the ordered tutorial
    /// retired; the career intro retired → the customization tutorial retired).
    pub fn load(&mut self, f: &mut Fields, c: &mut Ctx, fixups: bool) {
        self.reset();
        let flow_type = f.str("FlowCtrlType");
        let flow_name = f.str("FlowCtrlName");
        for _ in 0..f.int("NumRetiredTasks") {
            let ty = f.str("Type");
            let name = f.str("Name");
            if let Some(ty) = self.type_id(&ty) && let Some(inst) = self.instance(ty, &name) {
                self.retired.push((ty, inst));
            }
        }
        for _ in 0..f.int("NumRunningTasks") {
            let tyn = f.str("Type");
            let name = f.str("Name");
            let Some(ty) = self.type_id(&tyn) else { continue };
            let Some(inst) = self.instance(ty, &name) else { continue };
            let k = self.launch(ty, inst, false, c);
            if name.eq_ignore_ascii_case(&flow_name) && tyn.eq_ignore_ascii_case(&flow_type) {
                self.flow = Some(k);
            }
            let has = f.bool("HasFlowCtrl");
            let r = &mut self.running[k];
            r.has_flow = has;
            let mut out = Out::default();
            match &mut r.task {
                // FUN_004AB6E8.
                Task::CareerStart(s) => {
                    s.pos = f.int("PosInMovieRaceSequence");
                    s.seq.load(f);
                }
                // FUN_004ABDE8: a saved movie gives control up.
                Task::Movie(_) => out.release = has,
                Task::GoToGarage(g) => *g = f.bool("GarageRequested"),
                // FUN_004A8BD8.
                Task::Tournament(s) => {
                    let mut q = s.seq();
                    q.load(f);
                    s.uids = q.uids;
                    s.announced = f.bool("HasBeenAnnounced");
                    s.restart(c.kb);
                    out.retire = f.bool("AlreadyWon");
                }
                _ => {}
            }
            self.apply(k, out, c);
        }
        if fixups {
            let pairs = [("CareerStart", "CareerStart", "MovieFirstOrdered", "OrderedTutorial"), ("Movie", "CareerIntro", "Movie", "CustomizationTutorial")];
            for (ty, name, ty2, name2) in pairs {
                let (Some(t1), Some(t2)) = (self.type_id(ty), self.type_id(ty2)) else { continue };
                let (Some(i1), Some(i2)) = (self.instance(t1, name), self.instance(t2, name2)) else { continue };
                if self.is_retired(t1, i1) {
                    self.retired.push((t2, i2));
                }
            }
        }
        self.sync(c.kb);
    }
}

/// FUN_004CE620 / FUN_004CE6F8: every offered race (open, then put aside) without a prize gets one: the base prize
/// (one-shot by flag bit 2), reduced for a filler race by its career order and relative difficulty.
pub fn rewards_walk(rw: &Rewards, u: &Unlocker, kb: &mut Kb) {
    let n = kb.open.len() + kb.put_aside.len();
    for k in 0..n {
        let o = *kb.offered_mut(k);
        if 0.0 <= o.prize {
            continue;
        }
        let order = (o.career_order != 0xFF).then_some(o.career_order);
        let prize = rw.race_prize(u, &kb.p, o.flags >> 2 & 1 != 0, o.is_filler(), order, o.relative_difficulty, &mut kb.seed);
        kb.offered_mut(k).prize = prize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Option<(std::path::PathBuf, Tables, Unlocker, Rewards)> {
        let tune = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        let (t, u) = crate::career::load(&tune).ok()?;
        let kbt = mc3_assets::tune::Tune::load(tune.join("progress/tune.rewards")).ok()?;
        let defs = mc3_assets::overlay::read_to_string(&tune.join("progress/definitions.rewards")).ok()?;
        let rw = Rewards::load(&kbt, &defs).ok()?;
        Some((tune, t, u, rw))
    }

    #[test]
    fn a_fresh_career_starts_with_career_start_and_retires_it_after_its_race() {
        let Some((tune, t, u, rw)) = data() else { return };
        let mut mgr = TaskMgr::new(&t, &u, &tune.join("progress/taskdata"));
        let mut kb = Kb::new(&t, 0, 34, 777);
        let mut root = Root::default();
        let cs = mgr.type_id("CareerStart").unwrap();
        let csi = mgr.instance(cs, "CareerStart").unwrap();
        // The intro and customization movies play, the garage is asked for until the player owns a car, the front
        // end then picks the city, the ordered-races tutorial plays, and CareerStart takes over.
        let mut world = World::default();
        let mut seen = Vec::new();
        for _ in 0..12 {
            let mut c = Ctx { root: &mut root, kb: &mut kb, t: &t, u: &u, rewards: &rw, world };
            mgr.update(&mut c);
            if mgr.running_index(cs, csi).is_some() {
                break;
            }
            match c.root.state {
                5 => {
                    seen.push(c.root.movie.clone());
                    mgr.movie_done(&mut c);
                }
                7 if world.owned_cars == 0 => world.owned_cars = 1,
                7 => c.root.cruise(c.kb, 0),
                _ => {}
            }
        }
        assert_eq!(seen, ["Story/Sgameint", "Tutorial/Tcustom", "Tutorial/Tordchek"]);
        let k = mgr.running_index(cs, csi).expect("CareerStart runs");
        assert_eq!(mgr.flow, Some(k), "CareerStart has control: {:?}", mgr.running.iter().map(|r| &mgr.instances[r.inst].1).collect::<Vec<_>>());
        let Task::CareerStart(s) = &mgr.running[k].task else { unreachable!() };
        assert_eq!((s.opponents, s.racers.len(), s.seq.races()), (3, 3, 1));
        let uid = s.seq.uids[0];
        assert_eq!(root.state, 4, "the first race is run");
        assert_eq!(root.uid, uid);
        let o = kb.open[kb.find_open(uid).unwrap()];
        // The opponents are the career's to set up (the mediator, `Effect::SetupRaces`).
        assert_eq!((o.task_type, o.task, o.opponent_configs_set), (cs, csi as u32, false));
        assert!(root.effects.iter().any(|e| matches!(e, Effect::SetupRaces { uids, opponents: 3, tour: None, .. } if uids == &vec![uid])));
        assert!(0.0 <= o.prize);
        assert!(root.effects.contains(&Effect::Race(uid)) && root.effects.contains(&Effect::Racers(3)));
        // The race done (event 0): CareerStart retires and the city is cruised.
        {
            let mut c = Ctx { root: &mut root, kb: &mut kb, t: &t, u: &u, rewards: &rw, world: World::default() };
            mgr.event(&mut c, 0);
        }
        assert!(mgr.is_retired(cs, csi) && mgr.flow.is_none());
        assert!(kb.p.retired_tasks.contains(&(csi as u16)));
        assert_eq!((root.state, root.hold, kb.announce_race), (3, false, true));
        // Saved and loaded, the lists come back.
        let mut f = mgr.save();
        let mut m2 = TaskMgr::new(&t, &u, &tune.join("progress/taskdata"));
        let mut c = Ctx { root: &mut root, kb: &mut kb, t: &t, u: &u, rewards: &rw, world: World::default() };
        m2.load(&mut f, &mut c, true);
        assert_eq!(m2.retired[..mgr.retired.len()], mgr.retired[..]);
        let ord = m2.type_id("MovieFirstOrdered").unwrap();
        assert!(m2.is_retired(ord, m2.instance(ord, "OrderedTutorial").unwrap()), "the old-save fixup");
        assert_eq!(m2.running.len(), mgr.running.len());
    }

    #[test]
    fn movies_and_the_garage_follow_their_flags() {
        let Some((tune, t, u, rw)) = data() else { return };
        let mut mgr = TaskMgr::new(&t, &u, &tune.join("progress/taskdata"));
        let mut kb = Kb::new(&t, 0, 34, 1);
        let mut root = Root { state: 3, city: 0, ..Default::default() };
        let mv = mgr.type_id("Movie").unwrap();
        let intro = mgr.instance(mv, "CareerIntro").unwrap();
        let mut c = Ctx { root: &mut root, kb: &mut kb, t: &t, u: &u, rewards: &rw, world: World::default() };
        let k = mgr.launch(mv, intro, true, &mut c);
        let Task::Movie(m) = &mgr.running[k].task else { unreachable!() };
        assert_eq!((m.mode, m.before_garage, m.seq.entries.len()), (1, true, 1));
        mgr.take_flow(&mut c);
        assert_eq!(mgr.flow, Some(k));
        mgr.step(&mut c);
        assert_eq!((c.root.state, c.root.movie.as_str()), (5, "Story/Sgameint"));
        mgr.movie_done(&mut c);
        assert!(mgr.is_retired(mv, intro));
        assert_eq!((c.root.state, c.root.city), (3, 0), "the cruise is back");
        // GoToGarage asks for the garage, then retires once it has been shown.
        let g = mgr.type_id("GoToGarage").unwrap();
        let gi = mgr.instance(g, "GarageAtCareerStart").unwrap();
        let k = mgr.launch(g, gi, true, &mut c);
        mgr.take_flow(&mut c);
        mgr.step(&mut c);
        assert_eq!(c.root.state, 7);
        assert!(mgr.condition(g, gi), "a requested garage reads as retired");
        c.world.owned_cars = 1;
        mgr.step(&mut c);
        assert!(mgr.is_retired(g, gi) && mgr.running_index(g, gi).is_none());
        let _ = k;
    }

    #[test]
    fn a_tournament_is_announced_and_started_at_its_cruise_marker() {
        let Some((tune, t, u, rw)) = data() else { return };
        let mut mgr = TaskMgr::new(&t, &u, &tune.join("progress/taskdata"));
        let mut kb = Kb::new(&t, 0, 34, 5);
        kb.set_city(0);
        let mut root = Root { state: 3, city: 0, ..Default::default() };
        let ty = mgr.type_id("Tournament").unwrap();
        let inst = mgr.instance(ty, "SDAutoX").unwrap();
        let mut c = Ctx { root: &mut root, kb: &mut kb, t: &t, u: &u, rewards: &rw, world: World::default() };
        let k = mgr.launch(ty, inst, true, &mut c);
        // The activation: the first race's start in San Diego, any car; the narrator name to load.
        assert_eq!(mgr.activate_cruise(&t, c.kb, Some((0, 0))), Some(Some("unlock_tournament_SDAutoX".into())));
        let (city, race) = t.race("autox\\easy\\sd_autox_easy_downtown_race01").unwrap();
        let start = t.recs[city][race].start;
        let Task::Tournament(s) = &mgr.running[k].task else { unreachable!() };
        assert_eq!((s.marker, s.city, s.armed), (Some(start), 0, false));
        assert_eq!(mgr.cruise_labels(false).len(), 1);
        assert!(mgr.cruise_labels(true).is_empty());
        // The marker starts fading in (2) and is drawn only while FUN_003E97A0 is clear.
        assert_eq!(mgr.cruise_markers(false), vec![(start, crate::markers::Part { state: 2, timer: 0.0 })]);
        assert!(mgr.cruise_markers(true).is_empty());
        assert_eq!(mgr.tournament_count(), 1);
        // Flashing inside at the first update neither starts nor arms it; the announcement is made once.
        let at = |dx: f32| [start[0] + dx, start[1] + 0.5, start[2]];
        let mut tick = CruiseTick { busy: false, flashing: true, car: at(0.0), radius: 8.0, session_city: 0, dt: 0.0 };
        let ev = mgr.cruise_update(&mut c, &tick);
        assert!(matches!(&ev[..], [TourEvent::Announce { name_long, city: 0, .. }] if name_long == "TM_SDAutoX_Tournament_Name_Long"), "{ev:?}");
        let Task::Tournament(s) = &mgr.running[k].task else { unreachable!() };
        assert!(s.announced && !s.armed && !s.t.started);
        // A busy update does not step the part; a clear one does (FUN_003CA058: 4/s fading in).
        tick.busy = true;
        tick.dt = 0.1;
        mgr.cruise_update(&mut c, &tick);
        assert_eq!(mgr.cruise_markers(false)[0].1.timer, 0.0);
        tick.busy = false;
        tick.flashing = false;
        mgr.cruise_update(&mut c, &tick);
        assert!((mgr.cruise_markers(false)[0].1.timer - 0.4).abs() < 1e-6);
        tick.flashing = true;
        tick.dt = 0.0;
        let Task::Tournament(s) = &mgr.running[k].task else { unreachable!() };
        assert!(s.armed);
        // Away from it the start arms; back inside with the flash the series starts (state 6, its races set up).
        tick.car = at(9.0);
        assert!(mgr.cruise_update(&mut c, &tick).is_empty());
        tick.car = at(8.5);
        assert_eq!(mgr.cruise_update(&mut c, &tick), vec![TourEvent::Start]);
        let Task::Tournament(s) = &mgr.running[k].task else { unreachable!() };
        assert!(s.t.started);
        assert_eq!(c.root.state, 6);
        assert!(c.root.effects.iter().any(|e| matches!(e, Effect::SetupRaces { opponents: 7, tour: Some(crate::tasks::ANY_CLASS), .. })));
        assert!(mgr.cruise_update(&mut c, &tick).is_empty(), "started once");
        // Announced, a new activation sets no narrator name; in Detroit no marker is made.
        c.kb.set_city(2);
        assert_eq!(mgr.activate_cruise(&t, c.kb, None), None);
        let Task::Tournament(s) = &mgr.running[k].task else { unreachable!() };
        assert_eq!(s.marker, None);
    }

    #[test]
    fn a_tournament_race_scores_its_racers_and_the_last_standings_end_the_series() {
        let tune = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        let Ok(mut car) = crate::career_root::Career::load(&tune, 777) else { return };
        let ty = car.tasks.type_id("Tournament").unwrap();
        let inst = car.tasks.instance(ty, "SDDub").unwrap();
        let k = {
            let mut c = Ctx { root: &mut car.root, kb: &mut car.kb, t: &car.t, u: &car.u, rewards: &car.rewards, world: World::default() };
            let k = car.tasks.launch(ty, inst, true, &mut c);
            car.tasks.flow = Some(k);
            car.tasks.set_flow(k, true, c.root);
            k
        };
        let Task::Tournament(s) = &mut car.tasks.running[k].task else { unreachable!() };
        s.t.started = true;
        let n = s.t.def.opponents.len();
        let last = s.t.def.race_count() - 1;
        let first_race = s.t.def.race_index(0).unwrap();
        s.t.index = first_race;
        // The activation: every opponent named, the rewards screen only at the last race, the root held.
        let tr = car.tournament_race(n).unwrap();
        assert_eq!((tr.names.len(), tr.rewards, car.root.menu_hold, car.root.hold), (n, last == 0, true, true));
        let r = |finished: bool, place: i32| crate::tasks::Racer { finished, place, time: 60.0, name: String::new() };
        // The player finishes second; an opponent first; the rest unfinished.
        let mut opps: Vec<_> = (0..n).map(|i| r(i == 0, i as i32 + if i == 0 { 1 } else { 2 })).collect();
        car.tournament_score(&r(true, 2), &opps);
        car.tournament_score(&r(true, 2), &opps);
        let Some(s) = car.tasks.flow_tournament() else { unreachable!() };
        let (p1, p2) = (s.t.def.points[0], s.t.def.points[1]);
        assert_eq!((s.t.points, s.t.opponents[0].0), (p2, p1), "scored once");
        // Past the race (the state-6 report's event 0), the standings score the rest; not the last race: no end.
        s.t.index += 1;
        let text = |id: &str| id.to_string();
        assert_eq!(car.tournament_standings(&r(true, 2), &opps, &text), Some(None));
        // The last race: the player wins it and the series; the prize is paid once and the series ends won.
        let Some(s) = car.tasks.flow_tournament() else { unreachable!() };
        s.t.index = s.t.def.race_index(last).unwrap();
        s.t.points = 1000;
        assert!(car.tournament_race(n).unwrap().rewards);
        opps[0].place = 2;
        let money = car.kb.money;
        let Some(Some(SeriesEnd::Won(label))) = ({
            car.tasks.flow_tournament().unwrap().t.index += 1;
            car.tournament_standings(&r(true, 1), &opps, &text)
        }) else { panic!("won") };
        assert_eq!(label, "Continue", "an ending movie follows");
        assert!(car.kb.money > money && car.race_rank == 1 && car.race_title == "TM_SDDub_Tournament_Name");
        assert_eq!(car.tournament_standings(&r(true, 1), &opps, &text), Some(None), "once");
        assert_eq!(car.kb.money - money, car.race_prize);
    }

    #[test]
    fn a_tournament_marker_needs_the_group_and_tokyo_stays_apart() {
        let Some((tune, t, u, rw)) = data() else { return };
        let mut mgr = TaskMgr::new(&t, &u, &tune.join("progress/taskdata"));
        let mut kb = Kb::new(&t, 0, 34, 5);
        kb.set_city(3);
        let mut root = Root { state: 3, city: 3, ..Default::default() };
        let ty = mgr.type_id("TokyoTournament").unwrap();
        let inst = mgr.instance(ty, "TKAClass1").unwrap();
        let mut c = Ctx { root: &mut root, kb: &mut kb, t: &t, u: &u, rewards: &rw, world: World::default() };
        let k = mgr.launch(ty, inst, true, &mut c);
        // `PerformanceGroup A`: a group B car makes no marker, a group A car does.
        mgr.activate_cruise(&t, c.kb, Some((1, 0)));
        assert!(matches!(&mgr.running[k].task, Task::Tournament(s) if s.marker.is_none() && s.city == 3));
        mgr.activate_cruise(&t, c.kb, Some((0, 0)));
        assert!(matches!(&mgr.running[k].task, Task::Tournament(s) if s.marker.is_some()));
        // Cruising San Diego, the Tokyo tournament neither announces nor starts.
        c.kb.set_city(0);
        let tick = CruiseTick { busy: false, flashing: false, car: [0.0; 3], radius: 8.0, session_city: 0, dt: 0.0 };
        assert!(mgr.cruise_update(&mut c, &tick).is_empty());
        assert!(matches!(&mgr.running[k].task, Task::Tournament(s) if !s.announced && !s.armed));
    }
}

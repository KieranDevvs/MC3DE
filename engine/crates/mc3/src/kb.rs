//! The career knowledge base (X-13; progress.md "Knowledge base"): career +0x0C, FUN_004C5B78 (0xC98 bytes,
//! vtable 0x633FE0). It holds the race records the career offers and has run, the hookman progress, the career order,
//! counters, money, the statistics table and the collectables. The save / load serializers are FUN_004C7318 /
//! FUN_004C6A08 (savegame.md); the reset is FUN_004C6538.
//!
//! The condition-facing part (career order, hookman lists and flags, filler wins, logos, the open / put-aside
//! (city, race) pairs and the long-term infos) lives in [`career::Profile`], which the unlocker reads; [`Kb`] keeps
//! it in step with its records.

use crate::career::{self, Kind, Profile, Tables, Unlocker};
use crate::stats::{Mode, Stats, Value};
use crate::taskmgr::{Field, Fields};

/// The city "none" the record constructors and resets use (city records 0..4, 5 = none).
pub const NO_CITY: i8 = 5;

/// A race record's base (FUN_004C98D8, 0x1C bytes; vtable at +0x18). Save names in the field docs (FUN_004C99A0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    /// `UniqueId` +0x00 (FUN_004C8EB8 when the record is added; 0 = none).
    pub uid: u16,
    /// `RaceIdx` +0x02: the race in the city's `.loc` list.
    pub race: i16,
    /// `City` +0x04.
    pub city: i8,
    /// `HookmanIdx` +0x05 (−1 none).
    pub hookman: i8,
    /// `SideQuestIdx` +0x06 (−1 none).
    pub side_quest: i8,
    /// `IsDifficultySetupAdjusted` +0x07.
    pub adjusted: bool,
    /// `TargetRetryScore` +0x08 (2.0), `RetryScore` +0x0C (0), `Difficulty` +0x10 (−1), `DefaultDifficulty` +0x14 (−1).
    pub target_retry_score: f32,
    pub retry_score: f32,
    pub difficulty: f32,
    pub default_difficulty: f32,
}

impl Record {
    /// FUN_004C98D8(record, city, race).
    pub fn new(city: i8, race: i16) -> Record {
        Record {
            uid: 0,
            race,
            city,
            hookman: -1,
            side_quest: -1,
            adjusted: false,
            target_retry_score: 2.0,
            retry_score: 0.0,
            difficulty: -1.0,
            default_difficulty: -1.0,
        }
    }
}

/// An opponent's (vehicle, config, third byte) of an open race (+0x34, 8 × 3 bytes, 0xFF = unset). The config byte is
/// the config number − 1 (named `<vehicle>_<n + 1>`), or −(slot + 2) for a name kept in the knowledge base's car
/// config names (FUN_004CA0B8 / FUN_004CA0C8).
pub type Opponent = [i8; 3];

/// An open race (FUN_004C9BE8, 0x4C bytes, vtable 0x634060).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenRace {
    pub r: Record,
    /// `CruiseRaceName` +0x1C (−1): an index into the city's cruise race names.
    pub cruise_name: i16,
    /// `TaskType` +0x1E and the task +0x20 (FUN_004C9D90; FUN_004C9DF0 takes the type from the registry by the
    /// task's +0x04 and the task's +0x08 word). 0 / 0 = no task.
    pub task_type: u16,
    pub task: u32,
    /// `Flags` +0x24 (bits 1 / 2 / 4).
    pub flags: u8,
    /// `CareerOrder` +0x25 (0xFF).
    pub career_order: u8,
    /// `NumOpponents` +0x26, `OpponentConfigsSet` +0x27.
    pub num_opponents: u8,
    pub opponent_configs_set: bool,
    /// `PrizeMoney` +0x28 (−1).
    pub prize: f32,
    /// `RelativeDifficulty` +0x2C (1).
    pub relative_difficulty: f32,
    /// `LastValidDifficulty` +0x30 (−1): the difficulty vt+0x10 reads (vt+0x0C sets it and the base's +0x10).
    pub last_valid_difficulty: f32,
    pub opponents: [Opponent; 8],
}

impl OpenRace {
    /// FUN_004C9BE8(record, city, race).
    pub fn new(city: i8, race: i16) -> OpenRace {
        OpenRace {
            r: Record::new(city, race),
            cruise_name: -1,
            task_type: 0,
            task: 0,
            flags: 0,
            career_order: 0xFF,
            num_opponents: 0,
            opponent_configs_set: false,
            prize: -1.0,
            relative_difficulty: 1.0,
            last_valid_difficulty: -1.0,
            opponents: [[-1; 3]; 8],
        }
    }

    /// vt+0x10.
    pub fn difficulty(&self) -> f32 {
        self.last_valid_difficulty
    }

    /// vt+0x0C.
    pub fn set_difficulty(&mut self, d: f32) {
        self.last_valid_difficulty = d;
        self.r.difficulty = d;
    }

    /// vt+0x14: a difficulty has been set.
    pub fn has_difficulty(&self) -> bool {
        0.0 <= self.last_valid_difficulty
    }

    /// FUN_004C9D40: a filler race (no side quest, no hookman, no task).
    pub fn is_filler(&self) -> bool {
        self.r.side_quest < 0 && self.r.hookman == -1 && self.task_type == 0
    }
}

/// A put-aside race (FUN_004CA570, 0x50 bytes, vtable 0x634038): an open race with `PurposeType` +0x4C (1),
/// `ReactivationPriority` +0x4D (0) and `MinWonRaces` +0x4E (0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PutAside {
    pub o: OpenRace,
    pub purpose: u8,
    pub priority: u8,
    pub min_won: u8,
}

impl PutAside {
    /// FUN_004CA570 / FUN_004CA508 (from an open race: its fields copied, the three bytes at their defaults).
    pub fn new(o: OpenRace) -> PutAside {
        PutAside { o, purpose: 1, priority: 0, min_won: 0 }
    }
}

/// A run race (FUN_004CA750, 0x20 bytes, vtable 0x634010): the base copied from the open or put-aside record and
/// `WasItWon` +0x1C. vt+0x10 is the base's `Difficulty`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Historic {
    pub r: Record,
    pub won: bool,
}

impl Default for Historic {
    fn default() -> Historic {
        Historic { r: Record::new(NO_CITY, -1), won: false }
    }
}

/// A fixed ring as the knowledge base keeps them: `tail` the last written slot, `head` the slot before the oldest,
/// `count` the entries (FUN_004C84D8's pushes; FUN_004C8358 reads entry i at (head + i + 1) % N).
#[derive(Clone, Debug, PartialEq)]
pub struct Ring<T, const N: usize> {
    pub buf: [T; N],
    pub tail: usize,
    pub head: usize,
    pub count: usize,
}

impl<T: Copy + Default, const N: usize> Default for Ring<T, N> {
    fn default() -> Self {
        Ring { buf: [T::default(); N], tail: 0, head: 0, count: 0 }
    }
}

impl<T: Copy + Default, const N: usize> Ring<T, N> {
    /// A full ring drops its oldest entry first.
    pub fn push(&mut self, v: T) {
        if self.count == N {
            self.count = N - 1;
            self.head = (self.head + 1) % N;
        }
        self.tail = (self.tail + 1) % N;
        self.buf[self.tail] = v;
        self.count += 1;
    }

    /// Entry i, the oldest first.
    pub fn get(&self, i: usize) -> &T {
        &self.buf[(self.head + i + 1) % N]
    }

    /// FUN_004C8388 / FUN_004C8400: how many entries ago (0 = the newest) the first match from the newest was.
    pub fn ago(&self, f: impl Fn(&T) -> bool) -> Option<usize> {
        (0..self.count).find(|&k| f(self.get(self.count - 1 - k)))
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        (0..self.count).map(|i| self.get(i))
    }
}

/// A previous race (FUN_004C9718: `RaceIdx` +0, `City` +2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Previous {
    pub race: i16,
    pub city: i8,
}

/// Which list a record found by uid is in (FUN_004C7D80).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Open(usize),
    PutAside(usize),
}

/// FUN_004C92A8's counts over a range of the career-order table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OrderCounts {
    /// Not offered, not run, `RACE_C` unlocked.
    pub unlocked: i32,
    pub open: i32,
    pub put_aside: i32,
    /// In the previous-race ring (Tokyo's for city 3).
    pub previous: i32,
    /// Not offered, not run, `RACE_C` locked.
    pub locked: i32,
}

/// The knowledge base.
#[derive(Clone, Debug)]
pub struct Kb {
    pub p: Profile,
    /// `CurrentCareerCity` +0x50, `CurrentStrictlyCareerCity` +0x54 (the last city < 3).
    pub city: i32,
    pub strict_city: i32,
    /// The current race's uid +0x58 (0 none).
    pub current: u16,
    /// `CruiseStartData` +0x20..+0x33 (FUN_004C9808: 0, 0, 0, 0, 5; written by the free-roam start, G-04).
    pub cruise_start: [i32; 5],
    /// The race start block +0x34 (FUN_004C9850 / FUN_004C7A40): city +0x34 (5), race uid +0x38, hookman +0x3C (−1),
    /// a name +0x40 (13 bytes; FUN_004C7AA0 writes one with the city from DAT_00619B10).
    pub start_city: i32,
    pub start_uid: u16,
    pub start_hookman: i32,
    pub start_name: String,
    pub open: Vec<OpenRace>,
    pub put_aside: Vec<PutAside>,
    /// The run races +0x55C (ring of 30; tail +0x91C, head +0x920, count +0x924).
    pub history: Ring<Historic, 30>,
    /// The previous races outside Tokyo +0x928 (30; +0x9A0 / +0x9A4 / +0x9A8) and in Tokyo +0x9AC (40; +0xA4C..).
    pub previous: Ring<Previous, 30>,
    pub previous_tokyo: Ring<Previous, 40>,
    /// The selected open race's index +0xA84 (−1 none; FUN_004C7E00, set by the root's state entries).
    pub selected: i32,
    /// `NumberOfWonRaces` +0xA70, `NumberOfSkippedRaces` +0xA72.
    pub won: u16,
    pub skipped: u16,
    /// The career-order window +0xABC (3 at the reset; FUN_004C3D80).
    pub order_window: u8,
    /// `Money` +0xAC0 and `MoneyAtCareerStart` +0xAC4 (`tune.knowledgebase`).
    pub money: i32,
    pub start_money: i32,
    /// The statistics table +0xAC8.
    pub stats: Stats,
    /// `Seed` +0xAE4 (the MSVC LCG the career draws from; the reset sets DAT_0070E524 · 1000, a clock).
    pub seed: i32,
    /// `UniqueRaceIdCounter` +0xAE8.
    pub uid_counter: u16,
    /// `CarConfig` names +0xAEA (12 × 0x23 bytes; empty = free).
    pub car_configs: [String; 12],
    /// `AnnounceRace` +0xC8E, `AutoXTutorialPlayed` +0xC8F, `TournamentTutorialPlayed` +0xC90.
    pub announce_race: bool,
    pub autox_tutorial: bool,
    pub tournament_tutorial: bool,
    /// The career-order table +0x14 (FUN_004C8EE0: (order, city, race), sorted by order) and +0x1C, the last index
    /// whose order is at most 200.
    pub orders: Vec<(u8, u8, u8)>,
    pub last_order: i32,
}

impl Kb {
    /// The constructor's table (FUN_004C8EE0) and the reset (FUN_004C6538), with `tune.knowledgebase`'s
    /// `MoneyAtCareerStart` and `NumTokyoRaces`.
    pub fn new(t: &Tables, start_money: i32, tokyo_races: i32, seed: i32) -> Kb {
        let orders = t.career_orders();
        let last_order = last_order_index(&orders);
        let mut kb = Kb {
            p: Profile::new(t),
            city: 0,
            strict_city: 0,
            current: 0,
            cruise_start: [0, 0, 0, 0, 5],
            start_city: 5,
            start_uid: 0,
            start_hookman: -1,
            start_name: String::new(),
            open: Vec::new(),
            put_aside: Vec::new(),
            history: Ring::default(),
            previous: Ring::default(),
            previous_tokyo: Ring::default(),
            selected: -1,
            won: 0,
            skipped: 0,
            order_window: 3,
            money: start_money,
            start_money,
            stats: Stats::new(),
            seed,
            uid_counter: 0,
            car_configs: Default::default(),
            announce_race: false,
            autox_tutorial: false,
            tournament_tutorial: false,
            orders,
            last_order,
        };
        kb.p.tokyo_races = tokyo_races;
        kb.reset(t, seed);
        kb
    }

    /// FUN_004C6538. The unlocker's reset (FUN_004D4130) and the task manager's (FUN_004D2460) are their owners'.
    pub fn reset(&mut self, t: &Tables, seed: i32) {
        self.city = 0;
        self.strict_city = 0;
        self.current = 0;
        self.selected = -1;
        self.open.clear();
        self.put_aside.clear();
        self.history = Ring::default();
        self.previous = Ring::default();
        self.previous_tokyo = Ring::default();
        self.p.hookman_progress.clear();
        // FUN_004C8E30: the beaten flags of the first four cities' hookmen.
        for c in 0..4 {
            let n = t.hookmen.get(c).map_or(0, Vec::len).min(10);
            self.p.hookmen_beaten[c][..n].fill(false);
        }
        self.order_window = 3;
        self.p.career_order = self.first_order();
        self.won = 0;
        self.skipped = 0;
        self.autox_tutorial = false;
        self.tournament_tutorial = false;
        self.uid_counter = 0;
        self.p.filler_wins = [0; 4];
        self.announce_race = false;
        self.money = self.start_money;
        for c in &mut self.car_configs {
            c.clear();
        }
        self.stats.records.clear();
        self.p.logos = [0; 4];
        self.cruise_start = [0, 0, 0, 0, 5];
        self.start_city = 5;
        self.start_uid = 0;
        self.start_hookman = -1;
        self.start_name.clear();
        self.seed = seed;
        self.sync();
        self.stats.record("kHOK", Mode::SetOnce, Value::Int(0));
        self.stats.record("gCOL", Mode::SetOnce, Value::Int(0));
        for c in 0..3 {
            self.stats.record_id("cCOL", c, Mode::SetOnce, Value::Int(0));
        }
    }

    /// The unlocker's view of the record lists.
    fn sync(&mut self) {
        self.p.open_races = self.open.iter().map(|o| (o.r.city as u8, o.r.race)).collect();
        self.p.put_aside_races = self.put_aside.iter().map(|o| (o.o.r.city as u8, o.o.r.race)).collect();
    }

    /// FUN_004C7958: a new city clears the current race; the strict city follows below 3.
    pub fn set_city(&mut self, city: i32) {
        if city != self.city {
            self.current = 0;
            self.city = city;
        }
        if city != self.strict_city && city < 3 {
            self.strict_city = city;
        }
    }

    /// FUN_004C7988: the current race by uid (its city made current first). An unknown uid is a crash in the game.
    pub fn set_current(&mut self, uid: u16) {
        if uid != 0 {
            if let Some(i) = self.find_open(uid) {
                self.set_city(self.open[i].r.city as i32);
            }
        }
        self.current = uid;
    }

    /// FUN_004C79E0: the current race by open index (None clears it).
    pub fn set_current_index(&mut self, i: Option<usize>) {
        match i {
            None => self.current = 0,
            Some(i) => {
                self.set_city(self.open[i].r.city as i32);
                self.current = self.open[i].r.uid;
            }
        }
    }

    /// FUN_004C7D28: the current race's open index.
    pub fn current_index(&self) -> Option<usize> {
        if self.current == 0 { None } else { self.find_open(self.current) }
    }

    /// FUN_004C7A40: the race start block from an open race (None: city 5, uid 0, hookman −1); the name cleared.
    pub fn set_start(&mut self, i: Option<usize>) {
        match i {
            None => {
                self.start_hookman = -1;
                self.start_city = 5;
                self.start_uid = 0;
            }
            Some(i) => {
                let r = self.open[i].r;
                self.start_city = r.city as i32;
                self.start_uid = r.uid;
                self.start_hookman = r.hookman as i32;
            }
        }
        self.start_name.clear();
    }

    /// FUN_004C7AA0: a named start in the session's city.
    pub fn set_start_named(&mut self, name: &str, session_city: i32) {
        self.set_start(None);
        self.start_name = name.chars().take(12).collect();
        self.start_city = session_city;
    }

    /// FUN_004C8EB8: the next unique race id (0 skipped).
    pub fn next_uid(&mut self) -> u16 {
        self.uid_counter = self.uid_counter.wrapping_add(1);
        if self.uid_counter == 0 {
            self.uid_counter = 1;
        }
        self.uid_counter
    }

    fn long_term(&mut self, city: i8, race: i16) -> &mut u16 {
        &mut self.p.long_term[(city as i32 * 0xA0 + race as i32) as usize]
    }

    /// FUN_004C8988.
    pub fn long_term_count(&self, city: usize, race: usize) -> u16 {
        self.p.long_term[city * 0xA0 + race]
    }

    /// FUN_004C7B08: a new open race (its long-term count up, a new uid); its index.
    pub fn add_open(&mut self, city: i8, race: i16) -> usize {
        *self.long_term(city, race) += 1;
        let mut o = OpenRace::new(city, race);
        o.r.uid = self.next_uid();
        self.open.push(o);
        self.sync();
        self.open.len() - 1
    }

    /// FUN_004C8080: a new put-aside race.
    pub fn add_put_aside(&mut self, city: i8, race: i16) -> usize {
        *self.long_term(city, race) += 1;
        let mut o = PutAside::new(OpenRace::new(city, race));
        o.o.r.uid = self.next_uid();
        self.put_aside.push(o);
        self.sync();
        self.put_aside.len() - 1
    }

    /// FUN_004C7E08: an open race put aside (moved, its opponents kept); the put-aside index.
    pub fn put_aside_open(&mut self, i: usize) -> usize {
        let o = self.open.remove(i);
        self.put_aside.push(PutAside::new(o));
        self.sync();
        self.put_aside.len() - 1
    }

    /// FUN_004C7F50: a put-aside race reopened; the open index.
    pub fn reopen(&mut self, i: usize) -> usize {
        let o = self.put_aside.remove(i);
        self.open.push(o.o);
        self.sync();
        self.open.len() - 1
    }

    /// FUN_004C7CD8 / FUN_004C8270: by uid.
    pub fn find_open(&self, uid: u16) -> Option<usize> {
        self.open.iter().position(|o| o.r.uid == uid)
    }

    pub fn find_put_aside(&self, uid: u16) -> Option<usize> {
        self.put_aside.iter().position(|o| o.o.r.uid == uid)
    }

    /// FUN_004C7D80.
    pub fn find(&self, uid: u16) -> Option<Found> {
        self.find_open(uid).map(Found::Open).or_else(|| self.find_put_aside(uid).map(Found::PutAside))
    }

    /// FUN_004C7CF8 / FUN_004C8290: the record a lookup found.
    pub fn rec(&self, f: Found) -> &OpenRace {
        match f {
            Found::Open(i) => &self.open[i],
            Found::PutAside(i) => &self.put_aside[i].o,
        }
    }

    pub fn rec_mut(&mut self, f: Found) -> &mut OpenRace {
        match f {
            Found::Open(i) => &mut self.open[i],
            Found::PutAside(i) => &mut self.put_aside[i].o,
        }
    }

    /// FUN_004C9E90 on any record: the opponent's config kept by name (`set_opponent_config_name`).
    pub fn set_config_name(&mut self, f: Found, slot: usize, name: &str) {
        let b = match self.free_config_slot() {
            Some(s) => {
                self.car_configs[s] = name.chars().take(0x22).collect();
                -(s as i8 + 2)
            }
            None => -1,
        };
        self.rec_mut(f).opponents[slot][1] = b;
    }

    /// FUN_004C7BE8: open races in a city.
    pub fn open_in_city(&self, city: i8) -> usize {
        self.open.iter().filter(|o| o.r.city == city).count()
    }

    /// FUN_004C7C88 / FUN_004C7CB0 (FUN_005D7740 / FUN_005D77A0): open records of a (city, race).
    pub fn open_count(&self, city: i8, race: i16) -> usize {
        self.open.iter().filter(|o| o.r.city == city && o.r.race == race).count()
    }

    /// FUN_004C8220 / FUN_004C8248.
    pub fn put_aside_count(&self, city: i8, race: i16) -> usize {
        self.put_aside.iter().filter(|o| o.o.r.city == city && o.o.r.race == race).count()
    }

    /// FUN_004C8160: put-aside races in a city (5 = all) with a purpose type (+0x4C, FUN_004CA648; None = any).
    pub fn put_aside_in(&self, city: i8, purpose: Option<u8>) -> usize {
        self.put_aside.iter().filter(|o| purpose.is_none_or(|p| o.purpose == p) && (city == NO_CITY || o.o.r.city == city)).count()
    }

    /// FUN_004C82C0: the history index of a uid.
    pub fn find_history(&self, uid: u16) -> Option<usize> {
        (0..self.history.count).find(|&i| self.history.get(i).r.uid == uid)
    }

    /// FUN_004C8328: the last run race's uid (0 none).
    pub fn last_run(&self) -> u16 {
        if self.history.count == 0 { 0 } else { self.history.get(self.history.count - 1).r.uid }
    }

    /// FUN_004C8388 / FUN_004C8400: how many races ago a (city, race) ran (the career ring / Tokyo's).
    pub fn previous_ago(&self, city: i8, race: i16) -> Option<usize> {
        self.previous.ago(|p| p.city == city && p.race == race)
    }

    pub fn previous_tokyo_ago(&self, city: i8, race: i16) -> Option<usize> {
        self.previous_tokyo.ago(|p| p.city == city && p.race == race)
    }

    /// FUN_004C84D8: a race run (from the open list, or put-aside): pushed to the history and the previous-race
    /// ring (Tokyo's for city 3), removed (FUN_004C8800), and the won / skipped count up. The history index.
    /// FUN_004C8478 / FUN_004C8498 are (won, open) / (lost, open).
    pub fn finish(&mut self, i: usize, won: bool, open: bool) -> usize {
        let r = if open { self.open[i].r } else { self.put_aside[i].o.r };
        self.history.push(Historic { r, won });
        let p = Previous { race: r.race, city: r.city };
        if r.city == 3 {
            self.previous_tokyo.push(p);
        } else {
            self.previous.push(p);
        }
        self.remove(i, open);
        if won {
            self.won = self.won.wrapping_add(1);
        } else {
            self.skipped = self.skipped.wrapping_add(1);
        }
        self.history.count - 1
    }

    /// FUN_004C8760: a race dropped (its long-term count down). FUN_004C84B8 drops a put-aside race.
    pub fn drop_race(&mut self, i: usize, open: bool) {
        let r = if open { self.open[i].r } else { self.put_aside[i].o.r };
        self.remove(i, open);
        *self.long_term(r.city, r.race) -= 1;
    }

    /// FUN_004C8800: a record removed, its opponents' car config names freed (FUN_004CA008); the selection cleared
    /// when it was this open index.
    pub fn remove(&mut self, i: usize, open: bool) {
        if open {
            if self.selected == i as i32 {
                self.selected = -1;
            }
            let o = self.open.remove(i);
            self.free_opponents(&o);
        } else {
            let o = self.put_aside.remove(i);
            self.free_opponents(&o.o);
        }
        self.sync();
    }

    /// FUN_004CA008's freeing part: an opponent with a vehicle and a named config (byte < −1) frees its name slot.
    fn free_opponents(&mut self, o: &OpenRace) {
        for op in &o.opponents {
            if 0 <= op[0] && op[1] < -1 {
                self.car_configs[(-2 - op[1] as i32) as usize].clear();
            }
        }
    }

    /// FUN_004CA008: an open race's opponents cleared (names freed) and `OpponentConfigsSet` 0.
    pub fn clear_opponents(&mut self, i: usize) {
        let o = self.open[i];
        self.free_opponents(&o);
        for op in &mut self.open[i].opponents {
            if 0 <= op[0] {
                *op = [-1; 3];
            }
        }
        self.open[i].opponent_configs_set = false;
    }

    /// The offered records as the career walks them: the open list, then the put-aside list (index k − open count).
    pub fn offered(&self) -> impl Iterator<Item = &OpenRace> {
        self.open.iter().chain(self.put_aside.iter().map(|p| &p.o))
    }

    /// The k-th offered record.
    pub fn offered_mut(&mut self, k: usize) -> &mut OpenRace {
        let n = self.open.len();
        if k < n { &mut self.open[k] } else { &mut self.put_aside[k - n].o }
    }

    /// FUN_004CA008 on the k-th offered record.
    pub fn clear_offered_opponents(&mut self, k: usize) {
        let o = *self.offered_mut(k);
        self.free_opponents(&o);
        let o = self.offered_mut(k);
        for op in &mut o.opponents {
            if 0 <= op[0] {
                *op = [-1; 3];
            }
        }
        o.opponent_configs_set = false;
    }

    /// FUN_004C9618: the first free car config name slot.
    pub fn free_config_slot(&self) -> Option<usize> {
        self.car_configs.iter().position(String::is_empty)
    }

    /// FUN_004C9E90: an opponent's config by name: kept in the first free slot, the byte −(slot + 2). With no slot
    /// free the game writes the name before the array (slot −1) and the byte −1.
    pub fn set_opponent_config_name(&mut self, i: usize, slot: usize, name: &str) {
        match self.free_config_slot() {
            Some(s) => {
                self.car_configs[s] = name.chars().take(0x22).collect();
                self.open[i].opponents[slot][1] = -(s as i8 + 2);
            }
            None => self.open[i].opponents[slot][1] = -1,
        }
    }

    /// FUN_004C9F30: an opponent's config name, `<vehicle>_<n + 1>` or the kept name.
    pub fn opponent_config_name(&self, o: &OpenRace, slot: usize, vehicles: &[String]) -> String {
        let [v, c, _] = o.opponents[slot];
        if c < 0 {
            self.car_configs.get((-2 - c as i32) as usize).cloned().unwrap_or_default()
        } else {
            format!("{}_{}", vehicles.get(v as usize).map_or("", String::as_str), c as i32 + 1)
        }
    }

    /// FUN_004C89F0: a hookman taken on (FUN_004D7B28: city, hookman, races 0); its index.
    pub fn add_hookman(&mut self, city: i32, hookman: i16) -> usize {
        self.p.hookman_progress.push((city, hookman, 0));
        self.p.hookman_progress.len() - 1
    }

    /// FUN_004C8A78 → FUN_004C8AC0.
    pub fn find_hookman(&self, city: i32, hookman: i16) -> Option<usize> {
        self.p.hookman_progress.iter().position(|h| h.0 == city && h.1 == hookman)
    }

    /// FUN_004C8BC8 / FUN_004C8CA0: the open / put-aside race of an open hookman.
    pub fn hookman_open_race(&self, h: usize) -> Option<usize> {
        let (c, hk, _) = self.p.hookman_progress[h];
        self.open.iter().position(|o| o.r.city as i32 == c && o.r.hookman as i32 == hk as i32)
    }

    pub fn hookman_put_aside_race(&self, h: usize) -> Option<usize> {
        let (c, hk, _) = self.p.hookman_progress[h];
        self.put_aside.iter().position(|o| o.o.r.city as i32 == c && o.o.r.hookman as i32 == hk as i32)
    }

    /// FUN_004C8B18: a hookman beaten (`kHOK` counted, the flag set, the entry removed).
    pub fn beat_hookman(&mut self, h: usize) {
        let (c, hk, _) = self.p.hookman_progress[h];
        self.stats.count("kHOK");
        self.p.hookmen_beaten[c as usize][hk as usize] = true;
        self.remove_hookman(h);
    }

    /// FUN_004C8D90.
    pub fn remove_hookman(&mut self, h: usize) {
        self.p.hookman_progress.remove(h);
    }

    /// FUN_004C9238: the table's first (lowest) order.
    pub fn first_order(&self) -> u8 {
        self.orders.first().map_or(0, |e| e.0)
    }

    /// FUN_004C9248: the order at +0x1C.
    pub fn last_valid_order(&self) -> u8 {
        self.orders.get(self.last_order.max(0) as usize).map_or(0, |e| e.0)
    }

    /// FUN_004C9128 over the first n entries: the index range of the entries with order in [lo, hi] (lower bound of
    /// lo; upper bound of hi), None when none.
    pub fn order_range(&self, n: usize, lo: u8, hi: u8) -> Option<(usize, usize)> {
        let t = &self.orders[..n.min(self.orders.len())];
        let first = t.partition_point(|e| e.0 < lo);
        if first >= t.len() || t[first].0 > hi {
            return None;
        }
        let end = first + t[first..].partition_point(|e| e.0 <= hi);
        Some((first, end - 1))
    }

    /// FUN_004C92A8: the counts over table entries first..=last.
    pub fn order_counts(&self, u: &Unlocker, first: usize, last: usize) -> OrderCounts {
        let mut n = OrderCounts::default();
        for &(_, c, r) in self.orders.iter().take(last + 1).skip(first) {
            let (c, r) = (c as i8, r as i16);
            if self.open_count(c, r) != 0 {
                n.open += 1;
            } else if self.put_aside_count(c, r) != 0 {
                n.put_aside += 1;
            } else if c == 3 && self.previous_tokyo_ago(3, r).is_some() || c != 3 && self.previous_ago(c, r).is_some() {
                n.previous += 1;
            } else if u.is_unlocked(&self.p, Kind::Builtin(career::reward::RACE_C), ((c as i32) << 16) + r as i32, true) {
                n.unlocked += 1;
            } else {
                n.locked += 1;
            }
        }
        n
    }

    /// FUN_004C8EB0.
    pub fn set_order(&mut self, o: u8) {
        self.p.career_order = o;
    }

    /// FUN_004C89A8 / FUN_004C89B8.
    pub fn filler_won(&self, city: usize) -> i32 {
        self.p.filler_wins[city]
    }

    pub fn set_filler_won(&mut self, city: usize, n: i32) {
        self.p.filler_wins[city] = n;
    }

    /// FUN_004C9468: a logo collected (bit `bit` of word `city`): the first time, `cCOL`(city) and `gCOL` keep the
    /// larger of their value and the new counts.
    pub fn collect(&mut self, city: usize, bit: u32) {
        let m = 1u32 << (bit & 31);
        if self.p.logos[city] & m != 0 {
            return;
        }
        self.p.logos[city] |= m;
        let n = self.p.logos[city].count_ones() as i32;
        self.stats.record_id("cCOL", city as u16, Mode::Max, Value::Int(n));
        let all = self.p.logo_count();
        self.stats.record("gCOL", Mode::Max, Value::Int(all));
    }

    /// FUN_004C9648.
    pub fn tokyo_percent(&self) -> i32 {
        career::tokyo_progress(&self.p)
    }
}

/// The task registry names a record's task saves as (`TaskTypeName`, `TaskName`).
pub trait TaskNames {
    fn names(&self, ty: u16, inst: u32) -> (String, String);
    fn ids(&self, ty: &str, name: &str) -> (u16, u32);
}

impl TaskNames for crate::taskmgr::TaskMgr {
    fn names(&self, ty: u16, inst: u32) -> (String, String) {
        if ty == 0 {
            return (String::new(), String::new());
        }
        let t = self.types.get(ty as usize - 1).cloned().unwrap_or_default();
        (t, self.instances.get(inst as usize).map(|i| i.1.clone()).unwrap_or_default())
    }

    /// FUN_004D3A10 / FUN_004D3D98 (an unknown task hangs the game; here it is no task).
    fn ids(&self, ty: &str, name: &str) -> (u16, u32) {
        if ty.is_empty() {
            return (0, 0);
        }
        let Some(t) = self.type_id(ty) else { return (0, 0) };
        if name.is_empty() {
            return (t, 0);
        }
        self.instance(t, name).map_or((0, 0), |i| (t, i as u32))
    }
}

fn mode_bits(m: Mode) -> i32 {
    match m {
        Mode::Add => 0,
        Mode::Min => 1,
        Mode::Max => 2,
        Mode::Set => 3,
        Mode::SetOnce => 4,
    }
}

fn mode_of(a: i32) -> Mode {
    match a & 7 {
        1 => Mode::Min,
        2 => Mode::Max,
        3 => Mode::Set,
        4 => Mode::SetOnce,
        _ => Mode::Add,
    }
}

impl Record {
    /// FUN_004C9A98.
    fn save(&self, f: &mut Fields) {
        f.put("UniqueId", Field::Int(self.uid as i32));
        f.put("City", Field::Int(self.city as i32));
        f.put("RaceIdx", Field::Int(self.race as i32));
        f.put("HookmanIdx", Field::Int(self.hookman as i32));
        f.put("SideQuestIdx", Field::Int(self.side_quest as i32));
        f.put("TargetRetryScore", Field::Float(self.target_retry_score));
        f.put("RetryScore", Field::Float(self.retry_score));
        f.put("Difficulty", Field::Float(self.difficulty));
        f.put("DefaultDifficulty", Field::Float(self.default_difficulty));
        f.put("IsDifficultySetupAdjusted", Field::Bool(self.adjusted));
    }

    /// FUN_004C99A0.
    fn load(&mut self, f: &mut Fields) {
        self.uid = f.int("UniqueId") as u16;
        self.city = f.int("City") as i8;
        self.race = f.int("RaceIdx") as i16;
        self.hookman = f.int("HookmanIdx") as i8;
        self.side_quest = f.int("SideQuestIdx") as i8;
        self.target_retry_score = f.float("TargetRetryScore");
        self.retry_score = f.float("RetryScore");
        self.difficulty = f.float("Difficulty");
        self.default_difficulty = f.float("DefaultDifficulty");
        self.adjusted = f.bool("IsDifficultySetupAdjusted");
    }
}

impl OpenRace {
    /// FUN_004CA2E0: the cruise race by its name in the city's race list, the task by its registry names, 8 configs.
    fn save(&self, f: &mut Fields, t: &Tables, tasks: &dyn TaskNames) {
        self.r.save(f);
        // A linkage race ≥ 128 is kept sign-extended (FUN_004C9E40); the game's writer then reads before the name
        // array (undefined). The port writes the race's name and the loader sign-extends it again.
        let cruise = if self.cruise_name == -1 {
            String::new()
        } else {
            t.races.get(self.r.city as usize).and_then(|l| l.get(self.cruise_name as u8 as usize)).cloned().unwrap_or_default()
        };
        f.put("CruiseRaceName", Field::Str(cruise));
        let (ty, name) = tasks.names(self.task_type, self.task);
        f.put("TaskTypeName", Field::Str(ty));
        f.put("TaskName", Field::Str(name));
        f.put("Flags", Field::Int(self.flags as i32));
        f.put("CareerOrder", Field::Int(self.career_order as i32));
        f.put("NumOpponents", Field::Int(self.num_opponents as i32));
        f.put("OpponentConfigsSet", Field::Bool(self.opponent_configs_set));
        f.put("PrizeMoney", Field::Float(self.prize));
        f.put("RelativeDifficulty", Field::Float(self.relative_difficulty));
        f.put("LastValidDifficulty", Field::Float(self.last_valid_difficulty));
        f.put("NumOpponentConfigs", Field::Int(8));
        for o in &self.opponents {
            f.put("OpponentConfig", Field::Bytes(o.iter().map(|&b| b as u8).collect()));
        }
    }

    /// FUN_004CA0D8 (the cruise name looked up in the city's list, FUN_004B7AD0).
    fn load(&mut self, f: &mut Fields, t: &Tables, tasks: &dyn TaskNames) {
        self.r.load(f);
        let cruise = f.str("CruiseRaceName");
        self.cruise_name = if cruise.is_empty() {
            -1
        } else {
            t.races.get(self.r.city as usize).and_then(|l| l.iter().position(|r| r.eq_ignore_ascii_case(&cruise))).map_or(-1, |i| i as u8 as i8 as i16)
        };
        let ty = f.str("TaskTypeName");
        let name = f.str("TaskName");
        (self.task_type, self.task) = tasks.ids(&ty, &name);
        self.flags = f.int("Flags") as u8;
        self.career_order = f.int("CareerOrder") as u8;
        self.num_opponents = f.int("NumOpponents") as u8;
        self.opponent_configs_set = f.bool("OpponentConfigsSet");
        self.prize = f.float("PrizeMoney");
        self.relative_difficulty = f.float("RelativeDifficulty");
        self.last_valid_difficulty = f.float("LastValidDifficulty");
        let n = f.int("NumOpponentConfigs");
        for i in 0..n.max(0) as usize {
            let b = f.bytes("OpponentConfig");
            if let Some(o) = self.opponents.get_mut(i) {
                for (k, v) in o.iter_mut().enumerate() {
                    *v = b.get(k).copied().unwrap_or(0xFF) as i8;
                }
            }
        }
    }
}

impl PutAside {
    /// FUN_004CA6E0 / FUN_004CA670.
    fn save(&self, f: &mut Fields, t: &Tables, tasks: &dyn TaskNames) {
        self.o.save(f, t, tasks);
        f.put("PurposeType", Field::Int(self.purpose as i32));
        f.put("ReactivationPriority", Field::Int(self.priority as i32));
        f.put("MinWonRaces", Field::Int(self.min_won as i32));
    }

    fn load(&mut self, f: &mut Fields, t: &Tables, tasks: &dyn TaskNames) {
        self.o.load(f, t, tasks);
        self.purpose = f.int("PurposeType") as u8;
        self.priority = f.int("ReactivationPriority") as u8;
        self.min_won = f.int("MinWonRaces") as u8;
    }
}

impl Previous {
    /// FUN_004C9788 / FUN_004C9730.
    fn save(&self, f: &mut Fields) {
        f.put("City", Field::Int(self.city as i32));
        f.put("RaceIdx", Field::Int(self.race as i32));
    }

    fn load(f: &mut Fields) -> Previous {
        let city = f.int("City") as i8;
        Previous { race: f.int("RaceIdx") as i16, city }
    }
}

impl Kb {
    /// FUN_004C7318 (without the task manager's FUN_004D2870, which the career appends). `play_hours` is the play time
    /// since the last save (DAT_00614438 / 3600), first added to `ghTP`.
    pub fn save(&mut self, f: &mut Fields, t: &Tables, tasks: &dyn TaskNames, play_hours: f32) {
        f.put("CurrentCareerCity", Field::Int(self.city));
        f.put("CurrentStrictlyCareerCity", Field::Int(self.strict_city));
        f.put("NumOpenRaces", Field::Int(self.open.len() as i32));
        for o in &self.open {
            o.save(f, t, tasks);
        }
        f.put("NumPutAsideRaces", Field::Int(self.put_aside.len() as i32));
        for o in &self.put_aside {
            o.save(f, t, tasks);
        }
        f.put("NumHistoricRaces", Field::Int(self.history.count as i32));
        for h in self.history.iter() {
            h.r.save(f);
            f.put("WasItWon", Field::Bool(h.won));
        }
        f.put("NumPreviousRacesCareer", Field::Int(self.previous.count as i32));
        for p in self.previous.iter() {
            p.save(f);
        }
        f.put("NumPreviousRacesTokyo", Field::Int(self.previous_tokyo.count as i32));
        for p in self.previous_tokyo.iter() {
            p.save(f);
        }
        f.put("NumLongTermRaceInfos", Field::Int(0x280));
        for &v in &self.p.long_term[..0x280] {
            f.put("", Field::Int(v as i32));
        }
        f.put("NumOpenHookmen", Field::Int(self.p.hookman_progress.len() as i32));
        for &(c, h, n) in &self.p.hookman_progress {
            f.put("City", Field::Int(c));
            f.put("HookmanIdx", Field::Int(h as i32));
            f.put("NumRacesCompleted", Field::Int(n as i32));
        }
        f.put("NumLongTermHookmanInfos", Field::Int(0x28));
        for i in 0..0x28 {
            f.put("Beaten", Field::Bool(self.p.hookmen_beaten[i / 10][i % 10]));
        }
        f.put("CurrentCareerOrder", Field::Int(self.p.career_order as i32));
        f.put("NumberOfWonRaces", Field::Int(self.won as i32));
        f.put("NumberOfSkippedRaces", Field::Int(self.skipped as i32));
        for &n in &self.p.filler_wins {
            f.put("NumFillerRacesWon", Field::Int(n));
        }
        f.put("Seed", Field::Int(self.seed));
        f.put("UniqueRaceIdCounter", Field::Int(self.uid_counter as i32));
        f.put("Money", Field::Int(self.money));
        f.put("AnnounceRace", Field::Bool(self.announce_race));
        f.put("NumberOfTournamentsBeaten", Field::Int(0));
        f.put("AutoXTutorialPlayed", Field::Bool(self.autox_tutorial));
        f.put("TournamentTutorialPlayed", Field::Bool(self.tournament_tutorial));
        self.stats.record("ghTP", Mode::Add, Value::Float(play_hours));
        let n = self.stats.records.len().min(0x1FA);
        f.put("NumStats", Field::Int(n as i32));
        for &(k, v, m) in &self.stats.records[..n] {
            // FUN_004BF350: `eId`, `sId`, the type (0 float, 1 int), the mode, the value's bits.
            f.put("eId", Field::Int((k >> 16) as u32 as i32));
            f.put("sId", Field::Int((k & 0xFFFF) as i32));
            let (ty, bits) = match v {
                Value::Float(x) => (0, x.to_bits() as i32),
                Value::Int(x) => (1, x),
            };
            f.put("t", Field::Int(ty));
            f.put("a", Field::Int(mode_bits(m)));
            f.put("v", Field::Int(bits));
        }
        for &w in &self.p.logos {
            f.put("Collects", Field::Int(w as i32));
        }
        f.put("NumCarConfigNames", Field::Int(12));
        for c in &self.car_configs {
            f.put("CarConfig", Field::Str(c.clone()));
        }
        f.put("CruiseStartData", Field::Bytes(self.cruise_start.iter().flat_map(|v| v.to_le_bytes()).collect()));
    }

    /// FUN_004C6A08 after the reset (without the task manager's FUN_004D2528). `old` is the import of an older save
    /// (DAT_006144F4): no strict city (the career city instead), the run races also make the previous races, no
    /// previous-race lists or filler wins, and a 0x2C-byte cruise start block of which the first 0x14 bytes count.
    pub fn load(&mut self, f: &mut Fields, t: &Tables, tasks: &dyn TaskNames, old: bool) {
        self.city = f.int("CurrentCareerCity");
        self.strict_city = if old { self.city } else { f.int("CurrentStrictlyCareerCity") };
        for _ in 0..f.int("NumOpenRaces") {
            let mut o = OpenRace::new(NO_CITY, -1);
            o.load(f, t, tasks);
            self.open.push(o);
        }
        for _ in 0..f.int("NumPutAsideRaces") {
            let mut o = PutAside::new(OpenRace::new(NO_CITY, -1));
            o.load(f, t, tasks);
            self.put_aside.push(o);
        }
        for _ in 0..f.int("NumHistoricRaces") {
            let mut h = Historic::default();
            h.r.load(f);
            h.won = f.bool("WasItWon");
            self.history.push(h);
            if old {
                self.previous.push(Previous { race: h.r.race, city: h.r.city });
            }
        }
        if !old {
            for _ in 0..f.int("NumPreviousRacesCareer") {
                self.previous.push(Previous::load(f));
            }
            for _ in 0..f.int("NumPreviousRacesTokyo") {
                self.previous_tokyo.push(Previous::load(f));
            }
        }
        // The game reads as many as the count says; past the array it would overrun.
        let n = f.int("NumLongTermRaceInfos").max(0) as usize;
        for i in 0..n {
            let v = f.int("") as u16;
            if let Some(e) = self.p.long_term.get_mut(i) {
                *e = v;
            }
        }
        for _ in 0..f.int("NumOpenHookmen") {
            let c = f.int("City");
            let h = f.int("HookmanIdx") as i16;
            let n = f.int("NumRacesCompleted") as i8;
            self.p.hookman_progress.push((c, h, n));
        }
        let n = f.int("NumLongTermHookmanInfos").max(0) as usize;
        for i in 0..n {
            let b = f.bool("Beaten");
            if i < 60 {
                self.p.hookmen_beaten[i / 10][i % 10] = b;
            }
        }
        self.p.career_order = f.int("CurrentCareerOrder") as u8;
        self.won = f.int("NumberOfWonRaces") as u16;
        self.skipped = f.int("NumberOfSkippedRaces") as u16;
        if !old {
            for c in 0..4 {
                self.p.filler_wins[c] = f.int("NumFillerRacesWon");
            }
        }
        self.seed = f.int("Seed");
        self.uid_counter = f.int("UniqueRaceIdCounter") as u16;
        self.money = f.int("Money");
        self.announce_race = f.bool("AnnounceRace");
        f.int("NumberOfTournamentsBeaten");
        self.autox_tutorial = f.bool("AutoXTutorialPlayed");
        self.tournament_tutorial = f.bool("TournamentTutorialPlayed");
        // The table is cleared and the saved records appended in order (the first 0x200 kept).
        self.stats.records.clear();
        for i in 0..f.int("NumStats").max(0) {
            let eid = f.int("eId") as u32 as u64;
            let sid = f.int("sId") as u16 as u64;
            let ty = f.int("t") & 7;
            let m = mode_of(f.int("a"));
            let bits = f.int("v");
            let v = if ty == 0 { Value::Float(f32::from_bits(bits as u32)) } else { Value::Int(bits) };
            if i < 0x200 {
                self.stats.records.push((eid << 16 | sid, v, m));
            }
        }
        for w in 0..4 {
            self.p.logos[w] = f.int("Collects") as u32;
        }
        for i in 0..f.int("NumCarConfigNames").max(0) as usize {
            let name = f.str("CarConfig");
            // FUN_004C95C8.
            if let Some(c) = self.car_configs.get_mut(i) {
                *c = name.chars().take(0x22).collect();
            }
        }
        let b = f.bytes("CruiseStartData");
        for (k, v) in self.cruise_start.iter_mut().enumerate() {
            if let Some(w) = b.get(k * 4..k * 4 + 4) {
                *v = i32::from_le_bytes([w[0], w[1], w[2], w[3]]);
            }
        }
        self.sync();
    }
}

/// FUN_004C8EE0's +0x1C: the last index whose order is at most 200 (the walk stops at 0).
fn last_order_index(orders: &[(u8, u8, u8)]) -> i32 {
    let mut i = orders.len() as i32 - 1;
    if 0 < i && 200 < orders[i as usize].0 {
        i -= 1;
        while 0 < i && 200 < orders[i as usize].0 {
            i -= 1;
        }
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> Tables {
        Tables {
            races: vec![vec!["a".into(), "b".into(), "c".into()], vec!["d".into()], vec![], vec!["t".into()], vec![], vec![]],
            race_order: vec![vec![3, 1, 0xFF], vec![2], vec![], vec![1], vec![], vec![]],
            hookmen: vec![vec!["H".into()], vec![], vec![], vec![], vec![], vec![]],
            ..Default::default()
        }
    }

    #[test]
    fn records_move_between_lists_and_into_the_history() {
        let t = tables();
        let mut kb = Kb::new(&t, 22000, 34, 9);
        assert_eq!((kb.p.career_order, kb.money, kb.last_order), (1, 22000, 3));
        let a = kb.add_open(0, 1);
        let b = kb.add_open(3, 0);
        assert_eq!((kb.open[a].r.uid, kb.open[b].r.uid, kb.long_term_count(0, 1)), (1, 2, 1));
        assert_eq!(kb.p.open_races, vec![(0, 1), (3, 0)]);
        kb.set_current(2);
        assert_eq!((kb.city, kb.strict_city, kb.current_index()), (3, 0, Some(1)));
        let p = kb.put_aside_open(a);
        assert_eq!((kb.put_aside[p].purpose, kb.find(1), kb.p.open_races.len()), (1, Some(Found::PutAside(0)), 1));
        let o = kb.reopen(p);
        assert_eq!(kb.find(1), Some(Found::Open(o)));
        kb.selected = 0;
        assert_eq!(kb.finish(0, true, true), 0);
        assert_eq!((kb.selected, kb.won, kb.previous_tokyo_ago(3, 0), kb.previous_ago(3, 0)), (-1, 1, Some(0), None));
        assert_eq!((kb.last_run(), kb.find_history(2), kb.long_term_count(3, 0)), (2, Some(0), 1), "a run race keeps its long-term count");
        kb.drop_race(0, true);
        assert_eq!((kb.long_term_count(0, 1), kb.open.len()), (0, 0));
    }

    #[test]
    fn rings_drop_the_oldest() {
        let mut r: Ring<Previous, 30> = Ring::default();
        for i in 0..35 {
            r.push(Previous { race: i, city: 0 });
        }
        assert_eq!((r.count, r.get(0).race, r.get(29).race), (30, 5, 34));
        assert_eq!((r.ago(|p| p.race == 34), r.ago(|p| p.race == 5), r.ago(|p| p.race == 4)), (Some(0), Some(29), None));
    }

    #[test]
    fn order_ranges_and_counts() {
        let t = tables();
        let (_, u) = (0, Unlocker::default());
        let mut kb = Kb::new(&t, 0, 34, 0);
        // Sorted: (1, 0, 1), (1, 3, 0), (2, 1, 0), (3, 0, 0), (0xFF, 0, 2).
        assert_eq!(kb.orders.iter().map(|e| e.0).collect::<Vec<_>>(), vec![1, 1, 2, 3, 0xFF]);
        assert_eq!((kb.order_range(5, 1, 2), kb.order_range(5, 4, 9), kb.order_range(5, 2, 0xFF)), (Some((0, 2)), None, Some((2, 4))));
        kb.add_open(0, 1);
        kb.add_put_aside(1, 0);
        let o = kb.add_open(3, 0);
        kb.finish(o, false, true);
        let n = kb.order_counts(&u, 0, 4);
        assert_eq!(n, OrderCounts { unlocked: 2, open: 1, put_aside: 1, previous: 1, locked: 0 });
        assert_eq!(kb.skipped, 1);
    }

    #[test]
    fn hookmen_logos_and_names() {
        let t = tables();
        let mut kb = Kb::new(&t, 0, 34, 0);
        let h = kb.add_hookman(0, 0);
        let o = kb.add_open(0, 2);
        kb.open[o].r.hookman = 0;
        assert_eq!((kb.find_hookman(0, 0), kb.hookman_open_race(h), kb.hookman_put_aside_race(h)), (Some(0), Some(0), None));
        kb.beat_hookman(h);
        assert!(kb.p.hookmen_beaten[0][0] && kb.p.hookman_progress.is_empty());
        assert_eq!(kb.stats.get("kHOK"), Some(Value::Int(1)));
        kb.collect(1, 3);
        kb.collect(1, 3);
        kb.collect(0, 0);
        assert_eq!((kb.stats.get_id("cCOL", 1), kb.stats.get("gCOL"), kb.p.logo_count()), (Some(Value::Int(1)), Some(Value::Int(2)), 2));
        kb.open[o].opponents[0] = [1, 0, -1];
        kb.set_opponent_config_name(o, 1, "custom");
        kb.open[o].opponents[1][0] = 0;
        let vehicles = vec!["vp_a".to_string(), "vp_b".to_string()];
        let r = kb.open[o];
        assert_eq!((kb.opponent_config_name(&r, 0, &vehicles), kb.opponent_config_name(&r, 1, &vehicles)), ("vp_b_1".into(), "custom".into()));
        kb.clear_opponents(o);
        assert_eq!((kb.free_config_slot(), kb.open[o].opponents[1]), (Some(0), [-1; 3]));
        assert_eq!(kb.next_uid(), 2);
        kb.uid_counter = u16::MAX;
        assert_eq!(kb.next_uid(), 1);
    }
}

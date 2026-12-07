//! The career's unlocking (X-13; progress.md "`unlockingrules.csv`"): the unlocker that `IsUnlocked`
//! (FUN_004D7500) asks, the name tables its id converters look names up in, and the profile state its condition
//! tests read (the knowledge base, career +0x0C).

use mc3_assets::unlock::Row;
use std::collections::HashSet;

/// Reward types (the name table 0x619E70, converter FUN_004D49D0).
#[allow(dead_code)]
pub mod reward {
    pub const NAMES: [&str; 22] = [
        "GENERIC", "VP", "VP_ARCADE", "VAI", "H", "C", "RACE_C", "MONEY", "SQ", "PERF", "VISUAL", "ZONEAGROROAR", "NITRO", "SST", "BO",
        "2WD", "IAC", "AI_NITRO", "AI_SST", "AI_BO", "RAINY_C", "CLOUDY_C",
    ];
    pub const GENERIC: u32 = 0;
    pub const VP: u32 = 1;
    pub const VAI: u32 = 3;
    pub const H: u32 = 4;
    pub const C: u32 = 5;
    pub const RACE_C: u32 = 6;
    pub const MONEY: u32 = 7;
    pub const SQ: u32 = 8;
    pub const NITRO: u32 = 12;
    pub const SST: u32 = 13;
    pub const BO: u32 = 14;
    pub const TWO_WD: u32 = 15;
    pub const IAC: u32 = 16;
    pub const AI_SST: u32 = 18;
    pub const AI_BO: u32 = 19;
    pub const RAINY_C: u32 = 20;
    pub const CLOUDY_C: u32 = 21;
}

/// Condition types (the name table 0x619E38, converter FUN_004D4CB0).
pub mod condition {
    pub const NAMES: [&str; 13] = ["GENERIC", "R", "H", "C", "IR", "VP", "VAI", "CO_MIN", "CPC_MIN", "SQ", "LOGO", "FILLER", "TCPC_MIN"];
}

/// The city records' names (DAT_00619D4C, 0x4C each; set by 0x4B7628..: the sixth record has none).
pub const CITIES: [&str; 5] = ["sd", "atlanta", "detroit", "tokyo", "nocity"];
/// The performance / visual upgrade groups (0x619A70).
pub const GROUPS: [&str; 4] = ["a", "b", "c", "d"];
/// The race number an `H` id carries when it names none (FUN_004D52E0(city, hookman, 99)).
pub const NO_RACE: i32 = 99;
/// FUN_004D5618's answer for a name that is not registered.
const UNKNOWN_GENERIC: i64 = 999_999_999;

/// A reward or condition type: one of the built-in numbers, or a task type (the task registry's id; tasks are
/// unlocked or tested by their type and instance names, FUN_004D3A10 / FUN_004D3A30).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Builtin(u32),
    Task(u16),
}

/// The names the converters resolve.
#[derive(Clone, Debug, Default)]
pub struct Tables {
    /// Per city record (6): its `.loc` race names (+0x18), their career orders (+0x11 of each record, 0xFF when the
    /// `CareerOrder` block names none) and its hookman names (+0x2C).
    pub races: Vec<Vec<String>>,
    pub race_order: Vec<Vec<u8>>,
    pub hookmen: Vec<Vec<String>>,
    /// The vehicle table DAT_006E0170 (`vehicle.lst` order).
    pub vehicles: Vec<String>,
    /// `definitions.rewards` `MoneyRewards` set names (FUN_004CEC20, case-sensitive).
    pub money_sets: Vec<String>,
    /// The generic rule names in registration order (FUN_004D4158; the id is the order): the
    /// `IndividualRewards` items' `UnlockingId`s as `definitions.rewards` is read (the career's constructor,
    /// FUN_004BF538 → FUN_004CE000 → 0x4CFA30, runs first at 0x1A1448), then `TokyoRacesComplete` (FUN_004D4138 at
    /// 0x1A1464), before the rules are read (0x1A146C). Compared case-sensitively (FUN_00432EC8).
    pub generic: Vec<String>,
    /// The task registry: the task types (classes) and the `tasks.progress` instances whose type it knows, in file
    /// order (FUN_004D2B10: instance ids count up from 0 at +0x52).
    pub task_types: Vec<String>,
    pub tasks: Vec<(u16, String)>,
}

/// The task classes the registry knows, in the order FUN_004A6E68 registers them (names at 0x667FD4..0x668086).
pub const TASK_TYPES: [&str; 12] = [
    "CareerStart", "CruiseInGivenCity", "Tournament", "TokyoTournament", "Movie", "MovieNitrous", "MovieHydraulics", "MovieMotorcycle",
    "MovieFirstUnordered", "MovieFirstOrdered", "MovieInNewCity", "GoToGarage",
];

impl Tables {
    /// FUN_004B9320 (stricmp over the five named records; an unknown name hangs the game, so None here).
    pub fn city(&self, name: &str) -> Option<usize> {
        CITIES.iter().position(|c| c.eq_ignore_ascii_case(name))
    }

    /// FUN_004B96A0 → FUN_004B9720: the first city whose hookman list has the name.
    pub fn hookman(&self, name: &str) -> Option<(usize, usize)> {
        self.hookmen.iter().enumerate().find_map(|(c, l)| l.iter().position(|h| h.eq_ignore_ascii_case(name)).map(|h| (c, h)))
    }

    /// FUN_004B9548 → FUN_004B7AD0: the first city whose race list has the name.
    pub fn race(&self, name: &str) -> Option<(usize, usize)> {
        self.races.iter().enumerate().find_map(|(c, l)| l.iter().position(|r| r.eq_ignore_ascii_case(name)).map(|r| (c, r)))
    }

    /// FUN_004B2A90: the vehicle index, −1 when unknown.
    pub fn vehicle(&self, name: &str) -> i32 {
        self.vehicles.iter().position(|v| v.eq_ignore_ascii_case(name)).map_or(-1, |i| i as i32)
    }

    /// FUN_004B29B0: the vehicle class (0x619A40), −1 when unknown.
    pub fn class(name: &str) -> i32 {
        crate::hud::VEHICLE_CLASSES.iter().position(|c| c.eq_ignore_ascii_case(name)).map_or(-1, |i| i as i32)
    }

    /// FUN_004B2A20: the upgrade group, −1 when unknown.
    pub fn group(name: &str) -> i32 {
        GROUPS.iter().position(|c| c.eq_ignore_ascii_case(name)).map_or(-1, |i| i as i32)
    }

    /// FUN_004D5618.
    fn generic_id(&self, name: &str) -> i64 {
        self.generic.iter().position(|g| g == name).map_or(UNKNOWN_GENERIC, |i| i as i64)
    }

    /// The registered id of a generic rule name, for the game code's queries.
    #[allow(dead_code)]
    pub fn generic(&self, name: &str) -> Option<i32> {
        self.generic.iter().position(|g| g == name).map(|i| i as i32)
    }

    /// FUN_004D3A10: the task type's id (0 = unknown; ids count from 1).
    fn task_type(&self, name: &str) -> u16 {
        self.task_types.iter().position(|t| t.eq_ignore_ascii_case(name)).map_or(0, |i| i as u16 + 1)
    }

    /// FUN_004D3A30: the task instance's id (`tasks.progress` order; strcmp).
    fn task(&self, name: &str) -> Option<u16> {
        self.tasks.iter().position(|(_, n)| n == name).map(|i| i as u16)
    }

    /// The career-order list FUN_004C8EE0 builds at the knowledge base's +0x14: (order, city, race) for every race of
    /// the first four cities, sorted by order (comparator 0x4C9108, the order byte alone).
    pub fn career_orders(&self) -> Vec<(u8, u8, u8)> {
        let mut v: Vec<(u8, u8, u8)> = (0..4.min(self.race_order.len()))
            .flat_map(|c| self.race_order[c].iter().enumerate().map(move |(r, &o)| (o, c as u8, r as u8)))
            .collect();
        v.sort_by_key(|e| e.0);
        v
    }
}

/// `atoi` (FUN_004318C8): leading blanks, an optional sign, digits; 0 when none.
fn atoi(s: &str) -> i32 {
    let t = s.trim_start();
    let (neg, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let n = t.bytes().take_while(u8::is_ascii_digit).fold(0i32, |n, d| n.wrapping_mul(10).wrapping_add((d - b'0') as i32));
    if neg { -n } else { n }
}

/// The id's first two words (`sprintf("%s")` into 100 bytes, then `strtok` with " \t\n" twice).
fn two_words(s: &str) -> (Option<&str>, Option<&str>) {
    let mut w = s.split([' ', '\t', '\n']).filter(|w| !w.is_empty());
    (w.next(), w.next())
}

/// One rule: a reward and the conditions that must all hold (FUN_004D7608).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub kind: Kind,
    pub id: i32,
    pub conditions: Vec<(Kind, i32)>,
}

/// The game state the condition tests read.
#[derive(Clone, Debug, Default)]
pub struct Profile {
    /// Career order, knowledge base +0xABD.
    pub career_order: u8,
    /// Hookmen beaten, +0xA94 + city · 10 + hookman.
    pub hookmen_beaten: [[bool; 10]; 6],
    /// The hookman progress list +0xA88 (16-byte entries: city +0x00, hookman +0x04, races beaten +0x0C); the reset
    /// empties it and FUN_004C8AC0 finds an entry by (city, hookman).
    pub hookman_progress: Vec<(i32, i16, i8)>,
    /// Filler races beaten per city, +0xA74 + 4 · city.
    pub filler_wins: [i32; 4],
    /// R* logos collected, the bit set +0xAD4 (4 × u32).
    pub logos: [u32; 4],
    /// The career percentage DAT_00619E00 +0x58 and the Tokyo one +0x5C.
    pub career_percent: f32,
    pub tokyo_percent: f32,
    /// Side-quest races beaten (DAT_00619E00 +0x10 → +0x20, bytes +0x36 + class · 7 + 2 · i, i = 0..2; FUN_004D1160
    /// sums them).
    pub side_quest_wins: [[u8; 3]; 7],
    /// Retired task instances (registry ids), FUN_004D3C38.
    pub retired_tasks: HashSet<u16>,
    /// DAT_00619B1E: the `VP` condition passes without its rules (FUN_004D4548).
    pub all_vehicles: bool,
}

impl Profile {
    /// The reset FUN_004C6538's part the unlocker reads: the hookman lists and flags of the first four cities
    /// cleared (FUN_004C8E30), the career order the lowest of the career-order list (FUN_004C9268 → FUN_004C9238:
    /// its first entry, FUN_004C8EB0), filler wins and logos 0.
    pub fn new(tables: &Tables) -> Profile {
        Profile { career_order: tables.career_orders().first().map_or(0, |e| e.0), ..Default::default() }
    }

    /// FUN_004C9550(kb, −1): the logos collected over all four words.
    pub fn logo_count(&self) -> i32 {
        self.logos.iter().map(|w| w.count_ones() as i32).sum()
    }
}

/// The unlocker (career +0x14 → …; vtable with the converters vt+0x10 / vt+0x14, the condition test vt+0x18 and the
/// row test vt+0x20): its rules sorted by (type, id).
#[derive(Clone, Debug, Default)]
pub struct Unlocker {
    pub rules: Vec<Rule>,
}

impl Unlocker {
    /// FUN_004D7158 over the CSV rows: a row whose reward does not convert is dropped; its conditions all convert
    /// (to (GENERIC, 0) when they cannot). Then the rows are sorted by (type, id) (FUN_005E4150 / FUN_005E4538, not
    /// stable; the order within one reward only changes which row the OR tries first).
    pub fn load(rows: &[Row], t: &Tables) -> Unlocker {
        let mut rules: Vec<Rule> = rows
            .iter()
            .filter_map(|r| {
                let (kind, id) = convert_reward(t, &r.reward_type, &r.reward_id)?;
                let conditions = r.conditions.iter().map(|(ty, id)| convert_condition(t, ty, id)).collect();
                Some(Rule { kind, id, conditions })
            })
            .collect();
        rules.sort_by_key(|r| (r.kind, r.id));
        Unlocker { rules }
    }

    /// FUN_004D7500(type, id, default): no rows → `default`; else the rows in order until one holds.
    pub fn is_unlocked(&self, p: &Profile, kind: Kind, id: i32, default: bool) -> bool {
        let start = self.rules.partition_point(|r| (r.kind, r.id) < (kind, id));
        let rows = self.rules[start..].iter().take_while(|r| (r.kind, r.id) == (kind, id));
        let mut any = None;
        for r in rows {
            let ok = r.conditions.iter().all(|&(k, i)| self.condition(p, k, i));
            any = Some(ok);
            if ok {
                break;
            }
        }
        any.unwrap_or(default)
    }

    /// A built-in reward with id 0 (the abilities, the weather): `IsUnlocked(type, 0, 1)`.
    pub fn reward(&self, p: &Profile, kind: u32) -> bool {
        self.is_unlocked(p, Kind::Builtin(kind), 0, true)
    }

    /// FUN_004D50A8.
    fn condition(&self, p: &Profile, kind: Kind, id: i32) -> bool {
        let Kind::Builtin(k) = kind else {
            return p.retired_tasks.contains(&(id as u16));
        };
        match k {
            0 => self.is_unlocked(p, Kind::Builtin(reward::GENERIC), id, true),
            1 | 4 => true,
            2 => {
                let (city, hm, race) = (((id as u32) >> 24) as i32, (((id as u32) >> 8) & 0xFFFF) as i16, id & 0xFF);
                if p.hookmen_beaten.get(city as usize).and_then(|c| c.get(hm as usize)).copied().unwrap_or(false) {
                    return true;
                }
                if race == NO_RACE {
                    return false;
                }
                match p.hookman_progress.iter().find(|e| e.0 == city && e.1 == hm) {
                    Some(e) => race <= e.2 as i32,
                    None => false,
                }
            }
            3 => self.is_unlocked(p, Kind::Builtin(reward::C), id, true),
            5 => p.all_vehicles || self.is_unlocked(p, Kind::Builtin(reward::VP), id, true),
            6 => self.is_unlocked(p, Kind::Builtin(reward::VAI), id, true),
            7 => id <= p.career_order as i32,
            8 => id <= p.career_percent as i32,
            9 => {
                let (class, count) = (((id as u32) >> 16) as i32, id & 0xFFFF);
                if count < 1 {
                    return self.is_unlocked(p, Kind::Builtin(reward::SQ), class, true);
                }
                let won: i32 = p.side_quest_wins.get(class as usize).map_or(0, |w| w.iter().map(|&b| b as i32).sum());
                count <= won
            }
            10 => id <= p.logo_count(),
            11 => {
                let (city, n) = (((id as u32) >> 16) as usize, id & 0xFFFF);
                n <= p.filler_wins.get(city).copied().unwrap_or(0)
            }
            12 => id <= p.tokyo_percent as i32,
            _ => p.retired_tasks.contains(&(id as u16)),
        }
    }
}

/// FUN_002DF9A0 for a player's car (vehicle +0x5E clear): bit 3 `NITRO` set in race types 18 (frenzy) and 21
/// (autocross), else from reward 12; bits 2 / 1 / 0 from rewards 14 / 15 / 16; bit 4 from 13 (FUN_002DFAE0). A set
/// bit locks the ability (`vehicle::locks`). DAT_00619B20, which would unlock all, is never written.
pub fn player_locks(u: &Unlocker, p: &Profile, race_type: Option<usize>) -> u16 {
    use crate::vehicle::locks;
    let lock = |k: u32, bit: u16| if u.reward(p, k) { 0 } else { bit };
    let nitro = if matches!(race_type, Some(18 | 21)) { locks::NITRO } else { lock(reward::NITRO, locks::NITRO) };
    nitro | lock(reward::BO, locks::BO) | lock(reward::TWO_WD, locks::TWO_WD) | lock(reward::IAC, locks::IAC) | lock(reward::SST, locks::SST)
}

/// FUN_002DF9A0 for an AI car (vehicle +0x5E set): bits 0, 1 and 3 clear; bit 2 `BO` set only in game mode 2
/// (DAT_00619B00) with reward 19 `AI_BO` locked; bit 4 from reward 18 `AI_SST` (FUN_002DFAE0).
pub fn ai_locks(u: &Unlocker, p: &Profile, game_mode: i32) -> u16 {
    use crate::vehicle::locks;
    let bo = if game_mode == 2 && !u.reward(p, reward::AI_BO) { locks::BO } else { 0 };
    bo | if u.reward(p, reward::AI_SST) { 0 } else { locks::SST }
}

/// FUN_004D49D0 (jump table 0x66D2B0): None drops the row.
fn convert_reward(t: &Tables, ty: &str, id: &str) -> Option<(Kind, i32)> {
    let Some(k) = reward::NAMES.iter().position(|n| n.eq_ignore_ascii_case(ty)) else {
        // A task: its type and instance (an unknown instance of a known type hangs the game).
        let ty = t.task_type(ty);
        return (ty != 0).then(|| t.task(id).map(|i| (Kind::Task(ty), i as i32))).flatten();
    };
    let v = match k as u32 {
        0 => match t.generic_id(id) {
            UNKNOWN_GENERIC => return None,
            g => g as i32,
        },
        1..=3 => t.vehicle(id),
        4 => {
            let (c, h) = t.hookman(id)?;
            ((c as i32) << 24) + ((h as i32) << 8) + NO_RACE
        }
        5 => t.city(id)? as i32,
        6 => {
            let (c, r) = t.race(id)?;
            ((c as i32) << 16) + r as i32
        }
        7 => t.money_sets.iter().position(|s| s == id).map_or(-1, |i| i as i32),
        8 | 11 => match Tables::class(id) {
            c if c < 0 => return None,
            c => c,
        },
        9 | 10 => match two_words(id) {
            (Some(g), Some(l)) if 0 <= Tables::group(g) => (Tables::group(g) << 16) + atoi(l),
            _ => NO_RACE,
        },
        _ => 0,
    };
    Some((Kind::Builtin(k as u32), v))
}

/// FUN_004D4CB0 (jump table 0x66D310): a condition that does not convert becomes (GENERIC, 0).
fn convert_condition(t: &Tables, ty: &str, id: &str) -> (Kind, i32) {
    let none = (Kind::Builtin(0), 0);
    let Some(k) = condition::NAMES.iter().position(|n| n.eq_ignore_ascii_case(ty)) else {
        let ty = t.task_type(ty);
        if ty == 0 {
            return none;
        }
        return t.task(id).map_or(none, |i| (Kind::Task(ty), i as i32));
    };
    let kind = Kind::Builtin(k as u32);
    let v = match k {
        0 => match t.generic_id(id) {
            UNKNOWN_GENERIC => 0,
            g => g as i32,
        },
        1 | 4 => match t.race(id) {
            Some((c, r)) => ((c as i32) << 16) + r as i32,
            None => return (kind, 0),
        },
        2 => match two_words(id) {
            (None, _) => return (kind, 0),
            (Some(name), n) => match t.hookman(name) {
                Some((c, h)) => ((c as i32) << 24) + ((h as i32) << 8) + n.map_or(NO_RACE, atoi),
                None => 0,
            },
        },
        3 => t.city(id).map_or(0, |c| c as i32),
        5 | 6 => t.vehicle(id),
        9 => match two_words(id) {
            (Some(c), n) if 0 <= Tables::class(c) => (Tables::class(c) << 16) + n.map_or(0, atoi),
            _ => 0,
        },
        11 => match two_words(id) {
            (Some(c), n) => ((t.city(c).unwrap_or(0) as i32) << 16) + n.map_or(0, atoi),
            (None, _) => 0,
        },
        _ => atoi(id),
    };
    (kind, v)
}

/// `definitions.rewards` (FUN_004CF338): the `MoneyRewards` set names in order and the `IndividualRewards`
/// `UnlockingId`s in order (each registered as a generic rule, FUN_004D4158).
pub fn parse_reward_names(text: &str) -> anyhow::Result<(Vec<String>, Vec<String>)> {
    let tree = mc3_assets::race::parse_tree(text)?;
    let mut sets = Vec::new();
    let mut ids = Vec::new();
    for b in &tree {
        if b.key.eq_ignore_ascii_case("MoneyRewards") {
            sets.extend(b.children.iter().filter(|n| n.key.eq_ignore_ascii_case("Set")).filter_map(|n| n.args.first().cloned()));
        } else if b.key.eq_ignore_ascii_case("IndividualRewards") {
            for item in b.children.iter().filter(|n| n.key.eq_ignore_ascii_case("Item")) {
                if let Some(id) = item.child("UnlockingId").and_then(|n| n.args.first()) {
                    ids.push(id.clone());
                }
            }
        }
    }
    Ok((sets, ids))
}

/// `tasks.progress` (FUN_004D2B10): the `Tasks` block's (type, instance) pairs whose type the registry knows.
pub fn parse_tasks(text: &str, types: &[String]) -> Vec<(u16, String)> {
    let mut words = text
        .lines()
        .map(|l| l.split(';').next().unwrap_or(""))
        .flat_map(str::split_whitespace)
        .skip_while(|w| !w.eq_ignore_ascii_case("Tasks"))
        .skip(2);
    let mut out = Vec::new();
    while let Some(ty) = words.next() {
        if ty == "}" {
            break;
        }
        let Some(inst) = words.next() else { break };
        if let Some(i) = types.iter().position(|t| t.eq_ignore_ascii_case(ty)) {
            out.push((i as u16 + 1, inst.to_string()));
        }
    }
    out
}

/// The career data the unlocker needs, read from the tune folder: the four `.loc` files (cities 0..3), the vehicle
/// list, `definitions.rewards`, `tasks.progress` and `unlockingrules.csv`.
pub fn load(tune_dir: &std::path::Path) -> anyhow::Result<(Tables, Unlocker)> {
    let read = |p: std::path::PathBuf| mc3_assets::overlay::read_to_string(&p).map_err(|e| anyhow::anyhow!("{}: {e}", p.display()));
    let mut t = Tables { races: vec![Vec::new(); 6], race_order: vec![Vec::new(); 6], hookmen: vec![Vec::new(); 6], ..Default::default() };
    let mut orders = Vec::new();
    for city in &CITIES[..4] {
        let dir = tune_dir.join("race");
        let loc = read(dir.join(format!("{city}.loc")))?;
        let locinf = read(dir.join(format!("{city}.locinf")))?;
        let (name, races) = mc3_assets::race::parse_loc(&loc, &locinf)?;
        let c = t.city(&name).ok_or_else(|| anyhow::anyhow!("{city}.loc: unknown city {name}"))?;
        t.race_order[c] = vec![0xFF; races.len()];
        t.races[c] = races.into_iter().map(|r| r.name).collect();
        let career = mc3_assets::race::parse_loc_career(&loc)?;
        t.hookmen[c] = career.hookmen.into_iter().map(|h| h.name).collect();
        orders.push(career.career_order);
    }
    // FUN_004B8DB0 resolves each name over the city records (all four `.loc` files name only their own races).
    for (order, name) in orders.into_iter().flatten() {
        if let Some((c, r)) = t.race(&name) {
            t.race_order[c][r] = order as u8;
        }
    }
    t.vehicles = crate::hud::vehicle_names(&read(tune_dir.join("vehicle").join("vehicle.lst"))?);
    let (sets, ids) = parse_reward_names(&read(tune_dir.join("progress").join("definitions.rewards"))?)?;
    t.money_sets = sets;
    t.generic = ids;
    t.generic.push("TokyoRacesComplete".into());
    t.task_types = TASK_TYPES.iter().map(|s| s.to_string()).collect();
    t.tasks = parse_tasks(&read(tune_dir.join("progress").join("tasks.progress"))?, &t.task_types);
    let csv = mc3_assets::overlay::read(tune_dir.join("progress").join("unlockingrules.csv"))?;
    let rules = Unlocker::load(&mc3_assets::unlock::parse(&mc3_assets::unlock::decode(&csv)), &t);
    Ok((t, rules))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> Tables {
        Tables {
            races: vec![vec!["a".into(), "b".into()], vec!["c".into()], vec![], vec![], vec![], vec![]],
            race_order: vec![vec![3, 1], vec![0xFF], vec![], vec![], vec![], vec![]],
            hookmen: vec![vec!["Culture_1".into()], vec!["Muscle_2".into(), "SUV_1".into()], vec![], vec![], vec![], vec![]],
            vehicles: vec!["vp_eclipse_04".into(), "vp_350z_04".into()],
            money_sets: vec!["CareerStart".into()],
            generic: vec!["vp_is300_04".into(), "TokyoRacesComplete".into()],
            task_types: TASK_TYPES.iter().map(|s| s.to_string()).collect(),
            tasks: vec![(1, "CareerStart".into()), (3, "SDAutoX".into())],
        }
    }

    fn row(r: (&str, &str), c: &[(&str, &str)]) -> Row {
        Row { reward_type: r.0.into(), reward_id: r.1.into(), conditions: c.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }
    }

    #[test]
    fn rows_are_alternatives_and_conditions_all_hold() {
        let t = tables();
        let u = Unlocker::load(
            &[
                row(("VP", "vp_350z_04"), &[("CO_MIN", "50")]),
                row(("VP", "vp_350z_04"), &[("H", "SUV_1"), ("CO_MIN", "2")]),
                row(("NITRO", "0"), &[("CO_MIN", "1")]),
            ],
            &t,
        );
        let mut p = Profile::new(&t);
        assert_eq!(p.career_order, 1);
        assert!(u.reward(&p, reward::NITRO));
        assert!(u.reward(&p, reward::SST), "no rows: the default");
        assert!(!u.is_unlocked(&p, Kind::Builtin(reward::VP), 1, true));
        p.hookmen_beaten[1][1] = true;
        p.career_order = 2;
        assert!(u.is_unlocked(&p, Kind::Builtin(reward::VP), 1, true));
        p.career_order = 0;
        assert!(!u.reward(&p, reward::NITRO));
    }

    #[test]
    fn hookman_progress_counts_races_beaten() {
        let t = tables();
        let u = Unlocker::load(&[row(("GENERIC", "vp_is300_04"), &[("H", "Muscle_2 2")])], &t);
        let mut p = Profile::new(&t);
        assert!(!u.is_unlocked(&p, Kind::Builtin(0), 0, true), "not in the progress list");
        p.hookman_progress.push((1, 0, 1));
        assert!(!u.is_unlocked(&p, Kind::Builtin(0), 0, true));
        p.hookman_progress[0].2 = 2;
        assert!(u.is_unlocked(&p, Kind::Builtin(0), 0, true));
    }

    #[test]
    fn converters_pack_ids_and_drop_unknown_rewards() {
        let t = tables();
        assert_eq!(convert_reward(&t, "H", "suv_1"), Some((Kind::Builtin(4), (1 << 24) + (1 << 8) + 99)));
        assert_eq!(convert_reward(&t, "RACE_C", "B"), Some((Kind::Builtin(6), 1)));
        assert_eq!(convert_reward(&t, "PERF", "b 2"), Some((Kind::Builtin(9), (1 << 16) + 2)));
        assert_eq!(convert_reward(&t, "PERF", "x 2"), Some((Kind::Builtin(9), 99)));
        assert_eq!(convert_reward(&t, "GENERIC", "nope"), None);
        assert_eq!(convert_reward(&t, "SQ", "boat"), None);
        assert_eq!(convert_reward(&t, "Tournament", "SDAutoX"), Some((Kind::Task(3), 1)));
        assert_eq!(convert_condition(&t, "SQ", "muscle 3"), (Kind::Builtin(9), (4 << 16) + 3));
        assert_eq!(convert_condition(&t, "FILLER", "Tokyo 6"), (Kind::Builtin(11), (3 << 16) + 6));
        assert_eq!(convert_condition(&t, "Nope", "x"), (Kind::Builtin(0), 0));
        assert_eq!(convert_condition(&t, "GENERIC", "TokyoRacesComplete"), (Kind::Builtin(0), 1));
    }

    #[test]
    fn task_conditions_test_retirement() {
        let t = tables();
        let u = Unlocker::load(&[row(("C", "atlanta"), &[("Tournament", "SDAutoX")])], &t);
        let mut p = Profile::new(&t);
        assert!(!u.is_unlocked(&p, Kind::Builtin(reward::C), 1, true));
        p.retired_tasks.insert(1);
        assert!(u.is_unlocked(&p, Kind::Builtin(reward::C), 1, true));
    }

    #[test]
    fn shipped_rules_unlock_the_abilities_on_a_fresh_profile() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        if !root.join("progress/unlockingrules.csv").exists() {
            return;
        }
        let (t, u) = load(&root).unwrap();
        let p = Profile::new(&t);
        assert_eq!(p.career_order, 1, "the lowest .loc CareerOrder");
        assert_eq!(t.vehicles.len(), 94);
        assert_eq!(t.generic.len(), 139);
        // 483 rows: none dropped (every reward converts), and every condition converts to a real id.
        assert_eq!(u.rules.len(), 483);
        for r in [reward::NITRO, reward::SST, reward::BO, reward::TWO_WD, reward::IAC, reward::AI_SST, reward::AI_BO] {
            assert!(u.reward(&p, r), "{}", reward::NAMES[r as usize]);
        }
        let ai_nitro = u.rules.iter().find(|r| r.kind == Kind::Builtin(17)).unwrap();
        assert_eq!(ai_nitro.conditions, vec![(Kind::Task(1), 0)], "AI_NITRO waits for CareerStart");
        assert!(!u.reward(&p, 17));
        assert_eq!((player_locks(&u, &p, None), player_locks(&u, &p, Some(18)), ai_locks(&u, &p, 2)), (0, crate::vehicle::locks::NITRO, 0));
        // Every name the rows use resolves (no row leans on a converter's fallback).
        let csv = mc3_assets::unlock::decode(&std::fs::read(root.join("progress/unlockingrules.csv")).unwrap());
        for row in mc3_assets::unlock::parse(&csv) {
            for (ty, id) in std::iter::once((&row.reward_type, &row.reward_id)).chain(row.conditions.iter().map(|(a, b)| (a, b))) {
                let name = two_words(id).0.unwrap_or("");
                let ok = match ty.to_ascii_uppercase().as_str() {
                    "H" => t.hookman(name).is_some(),
                    "R" | "IR" | "RACE_C" => t.race(id).is_some(),
                    "C" => t.city(id).is_some(),
                    "VP" | "VAI" | "VP_ARCADE" => 0 <= t.vehicle(id),
                    "FILLER" => t.city(name).is_some(),
                    "SQ" | "ZONEAGROROAR" => 0 <= Tables::class(name),
                    "PERF" | "VISUAL" => 0 <= Tables::group(name),
                    "MONEY" => t.money_sets.iter().any(|s| s == id),
                    _ => true,
                };
                assert!(ok, "{ty} {id}");
            }
        }
    }
}

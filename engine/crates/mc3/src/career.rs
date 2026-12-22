//! The career's unlocking (X-13; progress.md "`unlockingrules.csv`"): the unlocker that `IsUnlocked`
//! (FUN_004D7500) asks, the name tables its id converters look names up in, and the profile state its condition
//! tests read (the knowledge base, career +0x0C).

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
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
    pub const VP_ARCADE: u32 = 2;
    pub const VAI: u32 = 3;
    pub const H: u32 = 4;
    pub const C: u32 = 5;
    pub const RACE_C: u32 = 6;
    pub const MONEY: u32 = 7;
    pub const SQ: u32 = 8;
    pub const PERF: u32 = 9;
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
    /// Per city record: the race records' career fields (+0x20, 0x30 bytes each), the hookman records (+0x34, 12
    /// bytes each), the `RaceLinkage` slots (+0x3C, 3 bytes each) and the sorted (race, slot) pairs (+0x44).
    pub recs: Vec<Vec<RaceRec>>,
    pub hook_recs: Vec<Vec<HookRec>>,
    pub linkage: Vec<Vec<[u8; 3]>>,
    pub linkage_index: Vec<Vec<(u8, u8)>>,
    /// The vehicle table's career fields, in `vehicle.lst` order.
    pub vehicle_recs: Vec<VehicleRec>,
}

/// The heap's fill for new allocations (FUN_003AFDF0 → FUN_0042E6A0 with the word DAT_00618D38 = 0xCDCDCDCD): the
/// bytes a race record keeps where nothing writes them (read live in PCSX2: every race without `VehicleDemand` has
/// CD CD CD).
pub const FILL: u8 = 0xCD;

/// A city race record's fields the career reads (FUN_004B9A08 / FUN_004B7BE8 / FUN_004B8148; locations.md).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceRec {
    /// +0x00: the race type (`race::RACE_TYPES` index; −1 unknown).
    pub race_type: i32,
    /// +0x0E the total cars: `OpponentCount` + the written non-competitor and cop counts.
    pub total: i8,
    /// +0x0F `OpponentCount`.
    pub opponents: i8,
    /// +0x10 the laps.
    pub laps: u8,
    /// +0x14 `StartBeaconPosition`.
    pub start: [f32; 3],
    /// +0x20 `DifficultyModifier`.
    pub difficulty_modifier: f32,
    /// +0x24..+0x26 `VehicleDemand` (value × 255, truncated; FUN_004B9CE8..). The constructor leaves them, so races
    /// without the key keep the allocator's debug fill [`FILL`] (GU-84).
    pub demand: [u8; 3],
    /// +0x27 `CutSceneBitMask`.
    pub cutscene_mask: u8,
    /// +0x28: the non-competitors' then the cops' cars (FUN_004B9B00: car index, bit 7 a cop; 0xFF none).
    pub cars: [u8; 4],
    /// +0x2C `Purpose`: Hookman 3 bits at 0, SideQuest 3 bits at 3, Filler 2 bits at 6 (FUN_005D2ED8); 0xFF from the
    /// constructor (all 1).
    pub purpose: u8,
}

impl RaceRec {
    /// FUN_004B9B58 / FUN_004B9B68: the i-th extra car and whether it is a cop.
    pub fn car(&self, i: usize) -> (i32, bool) {
        let b = self.cars.get(i).copied().unwrap_or(0xFF);
        ((b & 0x7F) as i32, b & 0x80 != 0)
    }

    /// FUN_004B9B88: the cops among the four bytes.
    pub fn cop_count(&self) -> i32 {
        self.cars.iter().filter(|&&b| b != 0xFF && b & 0x80 != 0).count() as i32
    }

    /// FUN_004B9C10: the racer index of the k-th cop (the opponents first, then the extra cars).
    pub fn cop_slot(&self, k: i32) -> i32 {
        let (mut i, mut n) = (0, 0);
        if 0 < k + 1 {
            loop {
                if self.cars[i] != 0xFF && self.cars[i] & 0x80 != 0 {
                    n += 1;
                }
                i += 1;
                if 4 <= i || k + 1 <= n {
                    break;
                }
            }
        }
        self.opponents as i32 + i as i32 - 1
    }

    /// FUN_004B9AE8: bit n − 1 of the cut-scene mask.
    pub fn has_cutscene(&self, n: i32) -> bool {
        (self.cutscene_mask as u32 >> ((n - 1) as u32 & 31)) & 1 != 0
    }

    /// FUN_004B9D08 / D48 / D88.
    pub fn demand(&self, i: usize) -> f32 {
        self.demand[i] as f32 / 255.0
    }

    /// FUN_004B9DA8 / DF8 / E48 → FUN_005D2EA0: the purpose weights (0 hookman, 1 side quest, 2 filler).
    pub fn purpose(&self, i: usize) -> f32 {
        let (bits, shift) = [(3, 0), (3, 3), (2, 6)][i];
        let max = (1u32 << bits) - 1;
        ((self.purpose as u32 >> shift) & max) as f32 / max as f32
    }
}

/// FUN_005D2ED8: a weight stored in a bit field.
pub fn pack_bits(byte: u8, v: f32, bits: u32, shift: u32) -> u8 {
    let max = ((1u32 << bits) - 1) & 0xFF;
    let q = ((v * max as f32 + 0.5) as i32 as u32) & 0xFF;
    (byte & !((max << shift) as u8)) | ((q << shift) as u8)
}

/// A hookman record (FUN_004BB3D8 / FUN_004BB420): +0x00 races to beat (3), +0x01.. the forced race of each race
/// slot (−1), +0x05 the car (−1), +0x08 the car config name.
#[derive(Clone, Debug, PartialEq)]
pub struct HookRec {
    pub num_races: i8,
    pub forced: [u8; 4],
    pub vehicle: i32,
    pub config: String,
}

impl HookRec {
    /// FUN_004BB588: the forced race of race slot i (−1 none).
    pub fn forced(&self, i: i32) -> i32 {
        match self.forced.get(i as usize) {
            Some(&r) if r != 0xFF => r as i32,
            _ => -1,
        }
    }
}

/// A `vehicle.lst` record's career fields (FUN_004B22C8): `AiCORangeStart` +0x10 (s16, 0), `AiCORangeEnd` +0x0F
/// (u8, 0xFF), `UIOrder` +0x12 (s16, −1), `PerformanceBase` +0x15 and `PerformanceFull` +0x18 (acceleration, top speed, handling; value × 255).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleRec {
    /// `Class` +0x08 (the 0x619A40 index, FUN_004B1430; −1 unknown).
    pub class: i32,
    /// `Group` +0x04: A–D as 0..3 (FUN_004B21E0..FUN_004B2210 test it); missing or unknown 0.
    pub group: i32,
    pub co_start: i16,
    pub co_end: u8,
    /// `UIOrder` +0x12 (−1 when absent): the car's place in the showroom order (FUN_004B1D88).
    pub ui_order: i16,
    pub base: [u8; 3],
    pub full: [u8; 3],
}

impl VehicleRec {
    /// FUN_004B1FB0: where an order lies in the car's AI range (clamped to 0..1 when asked).
    pub fn co_fraction(&self, co: u8, clamp: bool) -> f32 {
        let (s, e) = (self.co_start as i32, self.co_end as i32);
        if clamp {
            if co as i32 <= s {
                return 0.0;
            }
            if e <= co as i32 {
                return 1.0;
            }
        }
        (co as i32 - s) as f32 / (e - s) as f32 + 0.0
    }

    /// FUN_004B2188: a motorcycle (chopper, sportbike, dirtbike, copbike).
    pub fn bike(&self) -> bool {
        matches!(self.class, 5 | 6 | 7 | 10)
    }

    /// FUN_004B2178: a cop car or cop bike.
    pub fn cop(&self) -> bool {
        matches!(self.class, 9 | 10)
    }

    /// FUN_004B2228 / 2260 / 2298: a performance value of the base (false) or full (true) set.
    pub fn performance(&self, full: bool, i: usize) -> f32 {
        (if full { self.full } else { self.base })[i] as f32 / 255.0
    }
}

/// `vehicle.lst`'s `Vehicle` blocks' career fields, in order.
pub fn vehicle_recs(text: &str) -> Vec<VehicleRec> {
    let mut out: Vec<VehicleRec> = Vec::new();
    let (mut in_vehicle, mut block) = (false, None::<bool>);
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("");
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("Vehicle"), None) => {
                in_vehicle = true;
                out.push(VehicleRec { class: -1, co_end: 0xFF, ui_order: -1, ..Default::default() });
            }
            (Some("Manufacturer"), None) => in_vehicle = false,
            (Some("PerformanceBase"), None) if in_vehicle => block = Some(false),
            (Some("PerformanceFull"), None) if in_vehicle => block = Some(true),
            (Some("}"), None) => block = None,
            (Some(k), Some(v)) if in_vehicle => {
                let Some(r) = out.last_mut() else { continue };
                match (k, block) {
                    ("Class", None) => r.class = Tables::class(v),
                    ("Group", None) => r.group = Tables::group(v).max(0),
                    ("AiCORangeStart", _) => r.co_start = atoi(v) as i16,
                    ("UIOrder", None) => r.ui_order = atoi(v) as i16,
                    ("AiCORangeEnd", _) => r.co_end = atoi(v) as u8,
                    ("Acceleration" | "TopSpeed" | "Handling", Some(full)) => {
                        let i = ["Acceleration", "TopSpeed", "Handling"].iter().position(|x| *x == k).unwrap_or(0);
                        let q = (v.parse::<f32>().unwrap_or(0.0) * 255.0) as i32 as u8;
                        if full { r.full[i] = q } else { r.base[i] = q }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

/// The task classes the registry knows, in the order FUN_004A6E68 registers them (names at 0x667FD4..0x668086).
pub const TASK_TYPES: [&str; 12] = [
    "CareerStart", "CruiseInGivenCity", "Tournament", "TokyoTournament", "Movie", "MovieNitrous", "MovieHydraulics", "MovieMotorcycle",
    "MovieFirstUnordered", "MovieFirstOrdered", "MovieInNewCity", "GoToGarage",
];

impl Tables {
    /// FUN_004B7A98: the city's first `.loc` race of type 0 (roam), its name (city record +0x18); None without one
    /// (the game would index −1).
    pub fn cruise_race(&self, city: usize) -> Option<&str> {
        let i = self.recs.get(city)?.iter().position(|r| r.race_type == 0)?;
        self.races.get(city)?.get(i).map(String::as_str)
    }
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

    /// FUN_004D3A10 then FUN_004D3C38 as MenuCareer asks it: an unknown task type counts as retired; else the
    /// instance (by name) must be retired.
    pub fn task_retired(&self, p: &Profile, type_name: &str, name: &str) -> bool {
        self.task_type(type_name) == 0 || self.task(name).is_some_and(|i| p.retired_tasks.contains(&i))
    }

    /// FUN_004D3A30: the task instance's id (`tasks.progress` order; strcmp).
    fn task(&self, name: &str) -> Option<u16> {
        self.tasks.iter().position(|(_, n)| n == name).map(|i| i as u16)
    }

    /// FUN_004B8928: a race's `RaceLinkage` slot (hookman cruise, follow, other), by lower bound on the sorted pairs.
    /// Bytes, 0xFF = none (the open record's cruise race takes a byte sign-extended, FUN_004C9E40).
    pub fn linkage_of(&self, city: usize, race: usize) -> Option<[u8; 3]> {
        let pairs = self.linkage_index.get(city)?;
        let i = pairs.partition_point(|p| (p.0 as usize) < race);
        let p = pairs.get(i).filter(|p| p.0 as usize == race)?;
        self.linkage[city].get(p.1 as usize).copied()
    }

    /// FUN_004C5270: the city's lowest career order, at most 200.
    pub fn min_order(&self, city: usize) -> u8 {
        self.race_order.get(city).map_or(200, |l| l.iter().fold(200u8, |m, &o| m.min(o)))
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
pub fn atoi(s: &str) -> i32 {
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
    /// The open races (+0xA58, 0x4C-byte records) and put-aside races (+0xA64, 0x50 bytes): their (city +0x04, race
    /// +0x02).
    pub open_races: Vec<(u8, i16)>,
    pub put_aside_races: Vec<(u8, i16)>,
    /// The long-term race infos (+0x5A, 0x280 u16: city · 0xA0 + race).
    pub long_term: Vec<u16>,
    /// `NumTokyoRaces` (+0xC94; `tune.knowledgebase`, 34).
    pub tokyo_races: i32,
}

impl Profile {
    /// The reset FUN_004C6538's part the unlocker reads: the hookman lists and flags of the first four cities
    /// cleared (FUN_004C8E30), the career order the lowest of the career-order list (FUN_004C9268 → FUN_004C9238:
    /// its first entry, FUN_004C8EB0), filler wins and logos 0.
    pub fn new(tables: &Tables) -> Profile {
        Profile { career_order: tables.career_orders().first().map_or(0, |e| e.0), long_term: vec![0; 0x280], tokyo_races: 34, ..Default::default() }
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

    /// FUN_004D76A8's keys of one kind: the ids with an unlocking rule, ascending.
    pub fn keys_of(&self, kind: Kind) -> Vec<i32> {
        let mut k: Vec<i32> = self.rules.iter().filter(|r| r.kind == kind).map(|r| r.id).collect();
        k.sort_unstable();
        k.dedup();
        k
    }

    /// The task manager's reward-state keys (FUN_004D76A8 over the rules: the unique (type, id) pairs, sorted; only
    /// the task rewards can start a task, FUN_004D38F8).
    pub fn task_keys(&self) -> Vec<(u16, i32)> {
        let mut k: Vec<(u16, i32)> = self.rules.iter().filter_map(|r| if let Kind::Task(t) = r.kind { Some((t, r.id)) } else { None }).collect();
        k.dedup();
        k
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

/// The MSVC `rand` step on a seed the game keeps itself (× 0x343FD + 0x269EC3), and the draw r =
/// ((seed >> 16) & 0x7FFF) / 32768 (× 3.0517578e-05, f32).
pub fn draw(seed: &mut i32) -> f32 {
    *seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
    ((*seed >> 16) & 0x7FFF) as f32 * 3.051_757_8e-5
}

/// Times of day in `tune.conditions` order (0 dawn, 1 midnight, 2 dusk) and weathers (0 clear, 1 cloudy, 2 rainy).
pub const TIMES: [&str; 3] = ["dawn", "midnight", "dusk"];
pub const WEATHERS: [&str; 3] = ["clear", "cloudy", "rainy"];

/// One time of day's record (0x18 bytes at +0x0C + t · 0x18; FUN_004C17A8's fields).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TodDef {
    pub min: f32,
    pub max: f32,
    pub next: u8,
    /// Clear, cloudy, rainy (the clear value is read but not used).
    pub probability: [f32; 3],
}

/// The cruise conditions (`conditions`, vtable 0x633E30, `tune/progress/tune.conditions`; progress.md
/// "`tune.conditions`") with their saved state.
#[derive(Clone, Debug, PartialEq)]
pub struct Conditions {
    pub defs: [TodDef; 3],
    /// `TimeOfDay` +0x54, `Weather` +0x58, `TODTimeSpend` +0x5C, `TODTimeAllocated` +0x5D, `AdvanceTriggered` +0x5E.
    pub time: u32,
    pub weather: u32,
    pub spent: u8,
    pub allocated: u8,
    pub advance: bool,
}

impl Conditions {
    /// The tune's fields (defaults min 1, max 2, next 1, each probability 0.1) and the reset FUN_004C13A8: midnight,
    /// clear, 3 events allocated, none spent, no advance.
    pub fn new(tune: Option<&mc3_assets::tune::Tune>) -> Conditions {
        let def = |t: &str| {
            let f = |k: String, d: f32| tune.map_or(d, |tu| tu.f32(&k, d));
            TodDef {
                min: f(format!("TODDef_MinDuration_{t}"), 1.0),
                max: f(format!("TODDef_MaxDuration_{t}"), 2.0),
                next: tune.map_or(1, |tu| tu.i32(&format!("TODDef_NextTOD_{t}"), 1) as u8),
                probability: WEATHERS.map(|w| f(format!("TODDef_{t}_{w}_Probability"), 0.1)),
            }
        };
        Conditions { defs: TIMES.map(def), time: 1, weather: 0, spent: 0, allocated: 3, advance: false }
    }

    /// FUN_004C1458.
    pub fn save(&self, f: &mut crate::taskmgr::Fields) {
        use crate::taskmgr::Field;
        f.put("TimeOfDay", Field::Int(self.time as i32));
        f.put("Weather", Field::Int(self.weather as i32));
        f.put("TODTimeSpend", Field::Int(self.spent as i32));
        f.put("TODTimeAllocated", Field::Int(self.allocated as i32));
        f.put("AdvanceTriggered", Field::Bool(self.advance));
    }

    /// FUN_004C13C8.
    pub fn load(&mut self, f: &mut crate::taskmgr::Fields) {
        self.time = f.int("TimeOfDay") as u32;
        self.weather = f.int("Weather") as u32;
        self.spent = f.int("TODTimeSpend") as u8;
        self.allocated = f.int("TODTimeAllocated") as u8;
        self.advance = f.bool("AdvanceTriggered");
    }

    /// FUN_004C14E8: the career event handler's event 1 asks for an advance.
    pub fn trigger(&mut self) {
        self.advance = true;
    }

    /// FUN_004C14F8, when cruise starts in a city (FUN_004C0270): a pending advance spends one event of the time of
    /// day; when the allocation is used up the next time of day comes with a new allocation (r · (max − min) + min,
    /// truncated to a byte, drawn again while 0). Then the weather: r against the cumulative (1 − cloudy − rainy,
    /// cloudy, rainy); rainy becomes clear unless `RAINY_C` is unlocked and the weather was not already rainy, and
    /// cloudy stays only with `CLOUDY_C` unlocked. `seed` is the knowledge base's +0xAE4.
    pub fn apply(&mut self, u: &Unlocker, p: &Profile, seed: &mut i32) {
        if !self.advance {
            return;
        }
        self.spent = self.spent.wrapping_add(1);
        if self.allocated <= self.spent {
            loop {
                self.time = self.defs[self.time as usize].next as u32;
                let d = self.defs[self.time as usize];
                let r = draw(seed);
                self.allocated = (r * (d.max - d.min) + d.min) as u32 as u8;
                if self.allocated != 0 {
                    break;
                }
            }
            self.spent = 0;
        }
        let pr = self.defs[self.time as usize].probability;
        let rest = pr[1] + pr[2];
        let r = draw(seed);
        let (mut i, mut sum) = (0, 0.0f32);
        while i < 3 {
            sum += if i == 0 { 1.0 - rest } else { pr[i] };
            i += 1;
            if r < sum {
                break;
            }
        }
        let mut w = i as u32 - 1;
        if w == 2 && (!u.reward(p, reward::RAINY_C) || self.weather == 2) {
            w = 0;
        }
        self.weather = if w == 1 { u.reward(p, reward::CLOUDY_C) as u32 } else { w };
        self.advance = false;
    }
}

/// The prize money (`rewards`, `tune/progress/tune.rewards` FUN_004CFBF8, with `definitions.rewards`' money sets
/// and rounding, FUN_004CF338; progress.md "Prize money").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rewards {
    /// `MoneyRewards` sets (+0x0C, 16 bytes each): rows (career order, low, high) sorted by order.
    pub sets: Vec<(String, Vec<(u8, f32, f32)>)>,
    /// `Rounding` (+0x18): (dollar amount, round to multiple of), ascending.
    pub rounding: Vec<(f32, f32)>,
    /// `DefaultRangeModifier` +0x40 and `OneShotRangeModifier` +0x48 (x moves the low end, y the high end, by the
    /// range).
    pub default_range: [f32; 2],
    pub one_shot_range: [f32; 2],
    /// `ReductionPer100COLower` +0x160, `ReductionForHalvedDifficulty` +0x164, `ReductionCapForLowerDifficulty` +0x168.
    pub reduction_co: f32,
    pub reduction_difficulty: f32,
    pub reduction_cap: f32,
    /// `MoneyMultiplierForRank_2` .. `_8` (+0x50..).
    pub rank_multiplier: [f32; 7],
    /// `IndividualRewards` (FUN_004CF848), in file order.
    pub items: Vec<RewardItem>,
}

/// An `IndividualRewards` item (FUN_004CF848): `StringTableId` +0x0C, `UnlockingId` +0x10 (a generic reward,
/// FUN_004D4158), `SubType` +0x14 (0 none, 1 `vehicle`, 2 `vehicleparts`, 3 `vehiclepaint`, 4
/// `vehicleperformance`) and for a vehicle `CashValue` +0x18 and `ConfigFile` +0x1C.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RewardItem {
    pub name: String,
    pub string_id: String,
    pub unlock: String,
    pub subtype: u8,
    pub cash: i32,
    pub config: String,
}

/// The `SubType` names in their order (1..4).
pub const REWARD_SUBTYPES: [&str; 4] = ["vehicle", "vehicleparts", "vehiclepaint", "vehicleperformance"];

impl Rewards {
    /// The two files' values (a missing tune key reads 0: the shipped file sets every one).
    pub fn load(tune: &mc3_assets::tune::Tune, definitions: &str) -> anyhow::Result<Rewards> {
        let tree = mc3_assets::race::parse_tree(definitions)?;
        let mut r = Rewards::default();
        for b in &tree {
            if b.key.eq_ignore_ascii_case("MoneyRewards") {
                for set in b.children.iter().filter(|n| n.key.eq_ignore_ascii_case("Set")) {
                    let mut rows: Vec<(u8, f32, f32)> = set
                        .children
                        .iter()
                        .filter_map(|n| Some((n.key.parse::<u32>().ok()? as u8, n.args.first()?.parse().ok()?, n.args.get(1)?.parse().ok()?)))
                        .collect();
                    rows.sort_by_key(|e| e.0);
                    r.sets.push((set.args.first().cloned().unwrap_or_default(), rows));
                }
            } else if b.key.eq_ignore_ascii_case("IndividualRewards") {
                for item in b.children.iter().filter(|n| n.key.eq_ignore_ascii_case("Item")) {
                    let arg = |n: Option<&mc3_assets::race::Node>| n.and_then(|n| n.args.first()).cloned().unwrap_or_default();
                    let sub = item.child("SubType");
                    let subtype = sub.and_then(|n| n.args.first()).and_then(|k| REWARD_SUBTYPES.iter().position(|t| t.eq_ignore_ascii_case(k))).map_or(0, |i| i as u8 + 1);
                    // The vehicle's keys sit in the `SubType vehicle { … }` block.
                    let key = |k: &str| sub.and_then(|n| n.child(k)).or_else(|| item.child(k));
                    r.items.push(RewardItem {
                        name: item.args.first().cloned().unwrap_or_default(),
                        string_id: arg(item.child("StringTableId")),
                        unlock: arg(item.child("UnlockingId")),
                        subtype,
                        cash: if subtype == 1 { arg(key("CashValue")).parse().unwrap_or(0) } else { 0 },
                        config: if subtype == 1 { arg(key("ConfigFile")) } else { String::new() },
                    });
                }
            } else if b.key.eq_ignore_ascii_case("Rounding") {
                r.rounding = b.children.iter().filter_map(|n| Some((n.key.parse().ok()?, n.args.first()?.parse().ok()?))).collect();
                r.rounding.sort_by(|a, b| a.0.total_cmp(&b.0));
            }
        }
        let v2 = |k: &str| tune.get(k).map_or([0.0; 2], |v| [0, 1].map(|i| v.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0)));
        r.default_range = v2("DefaultRangeModifier");
        r.one_shot_range = v2("OneShotRangeModifier");
        r.reduction_co = tune.f32("ReductionPer100COLower", 0.0);
        r.reduction_difficulty = tune.f32("ReductionForHalvedDifficulty", 0.0);
        r.reduction_cap = tune.f32("ReductionCapForLowerDifficulty", 0.0);
        for (i, m) in r.rank_multiplier.iter_mut().enumerate() {
            *m = tune.f32(&format!("MoneyMultiplierForRank_{}", i + 2), 0.0);
        }
        Ok(r)
    }

    /// FUN_004CE970: to the nearest multiple of the step of the `Rounding` range the amount falls in (lower_bound
    /// on the amount: an exact range start takes that range's step, past the last the last step, below the first
    /// the first), ties up.
    pub fn round(&self, v: f32) -> f32 {
        if self.rounding.is_empty() {
            return v;
        }
        let i = self.rounding.partition_point(|e| e.0 < v);
        let step = if i == self.rounding.len() {
            self.rounding[i - 1].1
        } else if v < self.rounding[i].0 {
            if i == 0 { self.rounding[i].1 } else { self.rounding[i - 1].1 }
        } else {
            self.rounding[i].1
        };
        let down = step * (v / step) as i32 as f32;
        if (down + step) - v <= v - down { down + step } else { down }
    }

    /// FUN_004CEA50: a set's (low, high) at career order `co`, interpolated between the rows around it (the first
    /// row below the first order, the last above the last).
    fn range(rows: &[(u8, f32, f32)], co: u8) -> (f32, f32) {
        if rows.is_empty() {
            return (0.0, 0.0);
        }
        let i = rows.partition_point(|e| e.0 < co);
        if i == rows.len() {
            let l = rows[i - 1];
            return (l.1, l.2);
        }
        if i == 0 {
            return (rows[0].1, rows[0].2);
        }
        let (a, b) = (rows[i - 1], rows[i]);
        let t = (co as i32 - a.0 as i32) as f32 / (b.0 as i32 - a.0 as i32) as f32;
        (a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
    }

    /// FUN_004CE7C8: the base prize: the last money set whose `MONEY` reward is unlocked (FUN_004CEBB0; none →
    /// 100000), its range at the career order widened by the default or one-shot modifier (low + range · x, high +
    /// range · y, the low end the smaller), a draw within it (the knowledge base's seed), rounded.
    pub fn base(&self, u: &Unlocker, p: &Profile, one_shot: bool, seed: &mut i32) -> f32 {
        let Some(set) = (0..self.sets.len()).rev().find(|&i| u.is_unlocked(p, Kind::Builtin(reward::MONEY), i as i32, true)) else {
            return 100_000.0;
        };
        let (lo, hi) = Self::range(&self.sets[set].1, p.career_order);
        let m = if one_shot { self.one_shot_range } else { self.default_range };
        let d = hi - lo;
        let (lo, hi) = (lo + d * m[0], hi + d * m[1]);
        let lo = lo.min(hi);
        let r = draw(seed);
        self.round(r * (hi - lo) + lo)
    }

    /// FUN_004CE6F8's prize for an offered race whose prize is not set yet: the base prize, and for a race that is
    /// neither a hookman's nor a side quest's with its +0x1E counter 0 (FUN_004C9D40) reduced by the career orders
    /// (FUN_004CF2C0: 1 − (1 − `ReductionPer100COLower`) · (profile order − race order) / 200) and the difficulty
    /// (FUN_004CF2F8: max(1 − (1 − `ReductionForHalvedDifficulty`) · (1 − difficulty) / 0.1, the cap)), rounded.
    #[allow(clippy::too_many_arguments)]
    pub fn race_prize(&self, u: &Unlocker, p: &Profile, one_shot: bool, reduced: bool, race_order: Option<u8>, difficulty: f32, seed: &mut i32) -> f32 {
        let base = self.base(u, p, one_shot, seed);
        if !reduced {
            return base;
        }
        let order = race_order.unwrap_or(p.career_order);
        let co = 1.0 - (1.0 - self.reduction_co) * (p.career_order as i32 - order as i32) as f32 / 200.0;
        let diff = (1.0 - (1.0 - self.reduction_difficulty) * (1.0 - difficulty) / f32::from_bits(0x3DCC_CCD0)).max(self.reduction_cap);
        self.round(base * co * diff)
    }

    /// FUN_004CE920: the prize for finishing `rank` of `last`: all of it for the winner, nothing for the last, else
    /// × `MoneyMultiplierForRank_<rank>`, rounded.
    pub fn for_rank(&self, prize: f32, rank: i32, last: i32) -> f32 {
        if rank == 1 {
            prize
        } else if rank == last {
            0.0
        } else {
            self.round(prize * self.rank_multiplier.get((rank - 2) as usize).copied().unwrap_or(0.0))
        }
    }
}

/// FUN_004C9648: the Tokyo percentage, min(filler races won in Tokyo, `NumTokyoRaces`) · 100 / `NumTokyoRaces`.
pub fn tokyo_progress(p: &Profile) -> i32 {
    let n = p.tokyo_races;
    if n == 0 {
        return 0;
    }
    p.filler_wins[3].min(n) * 100 / n
}

/// FUN_004D42E8(city): the city's `C` rule alone (no cheat; default on).
pub fn city_rule(u: &Unlocker, p: &Profile, city: usize) -> bool {
    u.is_unlocked(p, Kind::Builtin(reward::C), city as i32, true)
}

/// FUN_004D4638 → FUN_004D45C8: whether a car (vehicle index; unknown −1 passes) may be picked: DAT_00619B1E, its
/// `VP` rules (FUN_004D4548, default on) or its `VP_ARCADE` rules (default off).
pub fn vehicle_unlocked(u: &Unlocker, p: &Profile, vehicle: i32) -> bool {
    p.all_vehicles || u.is_unlocked(p, Kind::Builtin(reward::VP), vehicle, true) || u.is_unlocked(p, Kind::Builtin(reward::VP_ARCADE), vehicle, false)
}

/// FUN_004B1D88: the showroom order DAT_006E0178 (position → vehicle index). A car with a `UIOrder` takes that
/// position (two cars on one position hang the game: the later is skipped here); the rest fill the free positions
/// in `vehicle.lst` order, each from where the last left off.
pub fn showroom_order(ui_orders: &[i16]) -> Vec<usize> {
    let n = ui_orders.len();
    let mut order: Vec<Option<usize>> = vec![None; n];
    for (i, &o) in ui_orders.iter().enumerate() {
        if 0 <= o && (o as usize) < n && order[o as usize].is_none() {
            order[o as usize] = Some(i);
        }
    }
    let mut pos = 0;
    for (i, &o) in ui_orders.iter().enumerate() {
        if o < 0 {
            while pos < n && order[pos].is_some() {
                pos += 1;
            }
            if pos < n {
                order[pos] = Some(i);
            }
        }
    }
    order.into_iter().flatten().collect()
}

/// FUN_004D42A8(city): whether a city is unlocked (the `roadtrip` cheat DAT_00619B1D passes all; else `C` for
/// the city).
pub fn city_unlocked(u: &Unlocker, p: &Profile, city: usize, roadtrip: bool) -> bool {
    roadtrip || u.is_unlocked(p, Kind::Builtin(reward::C), city as i32, true)
}

/// FUN_004D43B0(city, race): whether a race of the city lists is available. The `roadtrip` cheat (DAT_00619B1C)
/// passes all; else the city must be unlocked (FUN_004D42A8: DAT_00619B1D, or `C`). With the race record's career
/// order o (+0x11): in Tokyo o < 2 passes, otherwise `RACE_C` must be unlocked (FUN_004D4378) and then o = 0xFF or
/// a Tokyo percentage over 99 passes; elsewhere o < 10 passes, otherwise `RACE_C` unlocked and then o = 0xFF, the
/// profile's order ≥ 200 or ≥ o + 40 pass. Failing those, the race's open plus put-aside records must be fewer than
/// its long-term info (+0x5A).
pub fn race_available(u: &Unlocker, p: &Profile, t: &Tables, city: usize, race: usize, roadtrip: bool) -> bool {
    if roadtrip {
        return true;
    }
    if !u.is_unlocked(p, Kind::Builtin(reward::C), city as i32, true) {
        return false;
    }
    let o = t.race_order.get(city).and_then(|l| l.get(race)).copied().unwrap_or(0xFF) as i32;
    let first = if city == 3 { 2 } else { 10 };
    if o < first {
        return true;
    }
    if !u.is_unlocked(p, Kind::Builtin(reward::RACE_C), ((city as i32) << 16) + race as i32, true) {
        return false;
    }
    if o == 0xFF {
        return true;
    }
    let co = p.career_order as i32;
    if city == 3 && 99 < tokyo_progress(p) || city != 3 && (199 < co || o + 40 <= co) {
        return true;
    }
    let here = |l: &[(u8, i16)]| l.iter().filter(|e| e.0 as usize == city && e.1 as usize == race).count() as i32;
    let limit = p.long_term.get(city * 0xA0 + race).copied().unwrap_or(0) as i32;
    here(&p.open_races) + here(&p.put_aside_races) < limit
}

/// A `.loc` race's record fields.
fn race_rec(r: &mc3_assets::race::LocRace, vehicles: &[String]) -> RaceRec {
    let mut cars = [0xFFu8; 4];
    let mut n = 0;
    for (names, cop) in [(&r.non_competitors.1, 0u8), (&r.cops.1, 0x80)] {
        for name in names {
            // Unknown names are skipped; a fifth car hangs the game (FUN_004B9B00 loops), dropped here.
            if let Some(i) = vehicles.iter().position(|v| v.eq_ignore_ascii_case(name)) && n < 4 {
                cars[n] = i as u8 | cop;
                n += 1;
            }
        }
    }
    let mut purpose = 0xFF;
    for (i, (bits, shift)) in [(3, 0), (3, 3), (2, 6)].into_iter().enumerate() {
        purpose = pack_bits(purpose, r.purpose[i], bits, shift);
    }
    RaceRec {
        race_type: crate::race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).map_or(-1, |i| i as i32),
        total: (r.opponents + r.non_competitors.0 + r.cops.0) as i8,
        opponents: r.opponents as i8,
        laps: r.laps as u8,
        start: r.start,
        difficulty_modifier: r.difficulty_modifier,
        demand: r.vehicle_demand.map_or([FILL; 3], |d| d.map(|v| (v * 255.0) as i32 as u8)),
        cutscene_mask: r.cutscene_mask,
        cars,
        purpose,
    }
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
    let mut t = Tables {
        races: vec![Vec::new(); 6],
        race_order: vec![Vec::new(); 6],
        hookmen: vec![Vec::new(); 6],
        recs: vec![Vec::new(); 6],
        hook_recs: vec![Vec::new(); 6],
        linkage: vec![Vec::new(); 6],
        linkage_index: vec![Vec::new(); 6],
        ..Default::default()
    };
    let mut orders = Vec::new();
    let mut loaded = Vec::new();
    for city in &CITIES[..4] {
        let dir = tune_dir.join("race");
        let loc = read(dir.join(format!("{city}.loc")))?;
        let locinf = read(dir.join(format!("{city}.locinf")))?;
        let (name, races) = mc3_assets::race::parse_loc(&loc, &locinf)?;
        let c = t.city(&name).ok_or_else(|| anyhow::anyhow!("{city}.loc: unknown city {name}"))?;
        let career = mc3_assets::race::parse_loc_career(&loc)?;
        loaded.push((c, races, career));
    }
    t.vehicles = crate::hud::vehicle_names(&read(tune_dir.join("vehicle").join("vehicle.lst"))?);
    t.vehicle_recs = vehicle_recs(&read(tune_dir.join("vehicle").join("vehicle.lst"))?);
    for (c, races, career) in loaded {
        t.race_order[c] = vec![0xFF; races.len()];
        t.races[c] = races.iter().map(|r| r.name.clone()).collect();
        t.recs[c] = races.iter().map(|r| race_rec(r, &t.vehicles)).collect();
        let find = |name: &str| t.races[c].iter().position(|r| r.eq_ignore_ascii_case(name));
        t.hook_recs[c] = career
            .hookmen
            .iter()
            .map(|h| {
                let mut forced = [0xFFu8; 4];
                for (i, name) in &h.forced {
                    if let (Some(slot), Some(r)) = (forced.get_mut(*i), find(name)) {
                        *slot = r as u8;
                    }
                }
                HookRec {
                    num_races: h.num_races as i8,
                    forced,
                    vehicle: h.vehicle.as_deref().map_or(-1, |v| t.vehicle(v) as i8 as i32),
                    config: h.config.clone().unwrap_or_default(),
                }
            })
            .collect();
        // FUN_004B8520: each found name in the slot of its race type (2 hookman cruise, 3 follow, else the third).
        for names in &career.linkage {
            let mut slot = [0xFFu8; 3];
            for r in names.iter().filter_map(|n| find(n)) {
                let i = match t.recs[c][r].race_type {
                    2 => 0,
                    3 => 1,
                    _ => 2,
                };
                slot[i] = r as u8;
            }
            t.linkage[c].push(slot);
        }
        let mut pairs: Vec<(u8, u8)> = t.linkage[c]
            .iter()
            .enumerate()
            .flat_map(|(i, s)| s.iter().filter(|&&r| r != 0xFF).map(move |&r| (r, i as u8)))
            .collect();
        pairs.sort_by_key(|p| p.0);
        t.linkage_index[c] = pairs;
        t.hookmen[c] = career.hookmen.into_iter().map(|h| h.name).collect();
        orders.push(career.career_order);
    }
    // FUN_004B8DB0 resolves each name over the city records (all four `.loc` files name only their own races).
    for (order, name) in orders.into_iter().flatten() {
        if let Some((c, r)) = t.race(&name) {
            t.race_order[c][r] = order as u8;
        }
    }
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
            ..Default::default()
        }
    }

    fn row(r: (&str, &str), c: &[(&str, &str)]) -> Row {
        Row { reward_type: r.0.into(), reward_id: r.1.into(), conditions: c.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }
    }

    #[test]
    fn the_cruise_race_is_the_first_roam_race() {
        let mut t = tables();
        let rec = |race_type| RaceRec { race_type, ..Default::default() };
        t.recs = vec![vec![rec(4), rec(0)], vec![rec(4)], vec![], vec![], vec![], vec![]];
        assert_eq!(t.cruise_race(0), Some("b"));
        assert_eq!(t.cruise_race(1), None);
        assert_eq!(t.cruise_race(9), None);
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
        assert_eq!(showroom_order(&[-1, 0, -1, 2, -1]), [1, 0, 3, 2, 4]);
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
        if !root.join("progress/unlockingrules.csv").on_disk() {
            return;
        }
        let (t, u) = load(&root).unwrap();
        let p = Profile::new(&t);
        assert_eq!(p.career_order, 1, "the lowest .loc CareerOrder");
        assert_eq!(t.vehicles.len(), 94);
        assert_eq!(t.generic.len(), 139);
        // 483 rows: none dropped (every reward converts), and every condition converts to a real id.
        assert_eq!(u.rules.len(), 483);
        // The city records: no race is in two linkages (the pair sort's order between equal races never matters),
        // the hookman counts, and the vehicle table lines up with the names.
        for c in 0..4 {
            assert!(t.linkage_index[c].windows(2).all(|w| w[0].0 < w[1].0), "city {c}");
            assert_eq!(t.recs[c].len(), t.races[c].len());
            assert!(t.recs[c].iter().all(|r| 0 <= r.race_type));
        }
        assert_eq!(t.vehicle_recs.len(), t.vehicles.len());
        let ecl = &t.vehicle_recs[t.vehicle("vp_eclipse_04") as usize];
        assert_eq!((ecl.co_start, ecl.co_end, ecl.base[1], ecl.full[0]), (1, 94, (0.593f32 * 255.0) as u8, (0.362f32 * 255.0) as u8));
        let (c, h) = t.hookman("Culture_2_part_1").unwrap();
        assert_eq!((c, t.hook_recs[c][h].num_races), (1, 3), "numRace misspelt: the constructor's 3");
        let (c, r) = t.race(r"ordered\hard\sd_ordered_hard_curbdogs_race02").unwrap();
        let slot = t.linkage_of(c, r).unwrap();
        assert!(slot[0] != 0xFF && slot[1] != 0xFF && slot[2] == r as u8, "{slot:?}");
        assert_eq!((t.recs[c][slot[0] as usize].race_type, t.recs[c][slot[1] as usize].race_type), (2, 3));
        for r in [reward::NITRO, reward::SST, reward::BO, reward::TWO_WD, reward::IAC, reward::AI_SST, reward::AI_BO] {
            assert!(u.reward(&p, r), "{}", reward::NAMES[r as usize]);
        }
        let ai_nitro = u.rules.iter().find(|r| r.kind == Kind::Builtin(17)).unwrap();
        assert_eq!(ai_nitro.conditions, vec![(Kind::Task(1), 0)], "AI_NITRO waits for CareerStart");
        assert!(!u.reward(&p, 17));
        assert_eq!((player_locks(&u, &p, None), player_locks(&u, &p, Some(18)), ai_locks(&u, &p, 2)), (0, crate::vehicle::locks::NITRO, 0));
        let tune = mc3_assets::tune::Tune::load(root.join("progress/tune.rewards")).unwrap();
        let r = Rewards::load(&tune, &mc3_assets::overlay::read_to_string(root.join("progress/definitions.rewards")).unwrap()).unwrap();
        assert_eq!((r.sets.len(), r.rounding.len(), r.rank_multiplier[0], r.one_shot_range), (5, 10, 0.299996, [0.500973, 0.0]));
        // 138 items: 89 without a subtype, 29 vehicles, 14 parts, 2 paint, 4 performance; every unlocking id is a
        // registered generic reward.
        let count = |s: u8| r.items.iter().filter(|i| i.subtype == s).count();
        assert_eq!((r.items.len(), count(0), count(1), count(2), count(3), count(4)), (138, 89, 29, 14, 2, 4));
        let is300 = &r.items[0];
        assert_eq!((is300.name.as_str(), is300.string_id.as_str(), is300.unlock.as_str(), is300.cash, is300.config.as_str()), ("vp_is300_04", "vp_is300_04_reward", "vp_is300_04", 29980, "vp_is300_04"));
        assert!(r.items.iter().all(|i| t.generic.contains(&i.unlock)));
        // A fresh profile earns from the first set (`CareerStart` has no rows: unlocked) at order 1: 500..750.
        let mut seed = 7;
        let prize = r.base(&u, &p, false, &mut seed);
        assert!((500.0..=750.0).contains(&prize) && prize % 10.0 == 0.0, "{prize}");
        // Every name the rows use resolves (no row leans on a converter's fallback).
        let csv = mc3_assets::unlock::decode(&mc3_assets::fs::read(root.join("progress/unlockingrules.csv")).unwrap());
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

    #[test]
    fn an_advance_spends_the_allocation_and_rolls_the_weather() {
        let t = tables();
        let u = Unlocker::load(&[row(("RAINY_C", "0"), &[("CO_MIN", "5")])], &t);
        let p = Profile::new(&t);
        let mut c = Conditions::new(None);
        c.defs[1] = TodDef { min: 4.75, max: 7.375, next: 0, probability: [0.1, 0.0, 1.0] };
        let mut seed = 1;
        c.apply(&u, &p, &mut seed);
        assert_eq!((c.spent, seed), (0, 1), "nothing without a trigger");
        c.trigger();
        c.apply(&u, &p, &mut seed);
        // Rainy is drawn (clear 0, cloudy 0, rainy 1) but RAINY_C is locked at career order 1.
        assert_eq!((c.time, c.spent, c.weather, c.advance), (1, 1, 0, false));
        c.spent = 2;
        c.trigger();
        let mut s2 = seed;
        c.apply(&u, &p, &mut seed);
        // The allocation is used: dawn (next of midnight) with min 1, max 2 → 1 event.
        let r = draw(&mut s2);
        assert_eq!((c.time, c.spent, c.allocated), (0, 0, (r * 1.0 + 1.0) as u8));
    }

    #[test]
    fn prizes_round_to_their_range_step_and_scale_by_rank() {
        let r = Rewards {
            rounding: vec![(0.0, 10.0), (80.0, 20.0), (200.0, 50.0), (2600.0, 200.0)],
            rank_multiplier: [0.3, 0.125, 0.0, 0.0, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        assert_eq!((r.round(74.0), r.round(75.0), r.round(80.0), r.round(90.0), r.round(3000.0)), (70.0, 80.0, 80.0, 100.0, 3000.0));
        assert_eq!((r.for_rank(1000.0, 1, 6), r.for_rank(1000.0, 2, 6), r.for_rank(1000.0, 6, 6)), (1000.0, 300.0, 0.0));
        assert_eq!(Rewards::range(&[(1, 500.0, 750.0), (35, 1000.0, 1500.0)], 18), (750.0, 1125.0));
        assert_eq!(Rewards::range(&[(1, 500.0, 750.0), (35, 1000.0, 1500.0)], 99), (1000.0, 1500.0));
    }

    #[test]
    fn races_open_by_career_order_or_their_rules() {
        let mut t = tables();
        t.races[0] = vec!["a".into(), "b".into(), "c".into()];
        t.race_order[0] = vec![3, 30, 0xFF];
        let u = Unlocker::load(&[row(("RACE_C", "b"), &[("CO_MIN", "20")]), row(("C", "atlanta"), &[("CO_MIN", "50")])], &t);
        let mut p = Profile::new(&t);
        assert!(race_available(&u, &p, &t, 0, 0, false), "order below 10");
        assert!(!race_available(&u, &p, &t, 0, 1, false), "RACE_C locked");
        assert!(race_available(&u, &p, &t, 0, 2, false), "no career order");
        assert!(!race_available(&u, &p, &t, 1, 0, false) && race_available(&u, &p, &t, 1, 0, true), "Atlanta locked but for the cheat");
        p.career_order = 20;
        assert!(!race_available(&u, &p, &t, 0, 1, false), "no long-term info");
        p.long_term[1] = 1;
        assert!(race_available(&u, &p, &t, 0, 1, false));
        p.open_races.push((0, 1));
        assert!(!race_available(&u, &p, &t, 0, 1, false), "already open");
        p.career_order = 70;
        assert!(race_available(&u, &p, &t, 0, 1, false), "40 orders past it");
    }
}

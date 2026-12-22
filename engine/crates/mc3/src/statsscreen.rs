//! MenuStatsDisplay (front-end screen 0x39, FUN_00360860 on MenuSimple, vtable 0x62A958; frontend.md "Stats
//! screen"): the statistics table (`stats::Stats`, the career's +0xAC8) shown by category, race and vehicle.
//!
//! A query (FUN_001E6B78 with a filter object, vtable 0x623870 → FUN_001A8808) copies the table's records whose
//! key text (FUN_004BEDA8: `%c%c%c%c_%d`, the four characters and the `sId`) starts with the filter's letter and,
//! unless the filter's id is −1, whose `sId` matches; the race query (vtable 0x623860 → FUN_001A8880) also filters
//! the race's city and type by the record's `sId` (race index in bits 0..11, city in bits 12..15, FUN_001A8598).

use crate::stats::{Stats, Value};

/// The categories (FUN_00360DE0's letters, in bit order) and their menu labels (FUN_003611D0).
pub const CATEGORIES: [(u8, &str); 5] = [(b'g', "ST_Game"), (b'k', "ST_Career"), (b'c', "ST_Cities"), (b'r', "ST_Races"), (b'v', "ST_Vehicles")];
/// The race category (FUN_00361038's case 3 opens the race filter).
pub const RACES: usize = 3;
pub const VEHICLES: usize = 4;
/// The race types the filter steps through (FUN_00362548 / FUN_003625A8: mod 0x17).
pub const RACE_TYPES: i32 = 23;
/// Type 7 (`ordered`) is split into sprint (laps ≤ 1) and circuit (laps > 1, FUN_00362918).
pub const ORDERED: i32 = 7;
/// The cities the filter steps through (FUN_00362340: mod 4).
pub const CITIES: usize = 4;
/// The race list's two keys and their format overrides (FUN_00361820: 0x657B34 `r:TI` / `rASP`, the override bytes
/// 0x657B3C 0 and `}`); the vehicle list's (FUN_00361BA8: 0x657B4C `vWIN` / `vDST`).
pub const RACE_KEYS: [(&str, u8); 2] = [("r:TI", 0), ("rASP", b'}')];
pub const VEHICLE_KEYS: [(&str, u8); 2] = [("vWIN", 0), ("vDST", b'}')];

/// A record's key: the four characters and the `sId`.
pub fn key_parts(k: u64) -> ([u8; 4], u16) {
    let e = (k >> 16) as u32;
    (e.to_be_bytes(), k as u16)
}

/// FUN_004BEDA8: `%c%c%c%c_%d` (the `sId` signed).
pub fn key_text(k: u64) -> String {
    let (c, sid) = key_parts(k);
    format!("{}{}{}{}_{}", c[0] as char, c[1] as char, c[2] as char, c[3] as char, sid as i16)
}

/// FUN_001E6B78 with FUN_001A8808's filter: the records of `letter` (and `sid` unless None), in table order.
pub fn query(stats: &Stats, letter: u8, sid: Option<u16>) -> Vec<(u64, Value)> {
    stats.records.iter().filter(|r| key_parts(r.0).0[0] == letter && sid.is_none_or(|s| r.0 as u16 == s)).map(|r| (r.0, r.1)).collect()
}

/// FUN_00360DE0: which categories have records (the career menu shows `StatsDisplay` when any has, FUN_003499C8).
pub fn categories(stats: &Stats) -> [bool; 5] {
    CATEGORIES.map(|(l, _)| !query(stats, l, None).is_empty())
}

/// FUN_001A8598: a race `sId`'s (race, city).
pub fn race_of(sid: u16) -> (usize, usize) {
    ((sid & 0xFFF) as usize, (sid >> 12) as usize)
}

/// What the formats depend on: the language (DAT_00619AF8, 0 English) and the PAL byte DAT_0061C4A4 (set on this
/// disc).
#[derive(Clone, Copy, Debug)]
pub struct Units {
    pub metric: bool,
    pub pal: bool,
}

/// FUN_003629E0: the value as a float, never below 0.
fn float(v: Value) -> f32 {
    match v {
        Value::Float(f) => f,
        Value::Int(i) => i as f32,
    }
    .max(0.0)
}

/// FUN_00362970: the value as an integer, never below 0.
fn int(v: Value) -> i32 {
    match v {
        Value::Float(f) => f as i32,
        Value::Int(i) => i,
    }
    .max(0)
}

/// FUN_00362B70: a record's value text, chosen by the key's second character (or `over` when not 0): `:` a time
/// `%d:%02d:%02d` (minutes, seconds, hundredths, FUN_00362A78), `%` `%d%%`, `m` feet `%.1fft` (× 3.281) or, in
/// another language or on the PAL disc, `%.1fm`; `k` `%.1fmls` or (another language) `%.1fkm` (× 1.609344); `v`
/// `%.1fmph` or `%.1fk/h`; `}` `%.1f` (× 1.609344 in another language); `s` `%.2fs`; `h` hours `%d:%02d`; `$` the
/// money (FUN_003240B0); anything else the value by its type, `%d` or `%.1f`, nothing when negative.
pub fn format(k: u64, v: Value, over: u8, u: Units) -> String {
    use crate::flash::fixed;
    let (c, _) = key_parts(k);
    let kind = if over != 0 { over } else { c[1] };
    let f = float(v);
    match kind {
        b':' => {
            if f < 0.0 {
                return "invalid".into();
            }
            let mins = (f / 60.0) as i32;
            let secs = ((f - (f / 60.0) as i32 as f32 * 60.0) as i32).clamp(0, 59);
            let hund = (((f - f.floor()) * 100.0) as i32).clamp(0, 99);
            format!("{mins}:{secs:02}:{hund:02}")
        }
        b'%' => format!("{}%", int(v)),
        b'm' if u.metric || u.pal => fixed(f, 1) + "m",
        b'm' => fixed(f * 3.281, 1) + "ft",
        b'k' if u.metric => fixed(f * 1.609344, 1) + "km",
        b'k' => fixed(f, 1) + "mls",
        b'v' if u.metric => fixed(f * 1.609344, 1) + "k/h",
        b'v' => fixed(f, 1) + "mph",
        b'}' => fixed(if u.metric { f * 1.609344 } else { f }, 1),
        b's' => fixed(f, 2) + "s",
        b'h' => {
            let m = (f * 60.0) as i32;
            format!("{}:{:02}", m / 60, m % 60)
        }
        b'$' => crate::loadscreen::money(int(v)),
        _ => match v {
            Value::Int(i) if i < 0 => String::new(),
            Value::Int(i) => i.to_string(),
            Value::Float(x) if x < 0.0 => String::new(),
            Value::Float(x) => fixed(x, 1),
        },
    }
}

/// One list row: its id, the label (a string id) and the texts of columns 2 and 4 (`-` until a key fills them).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: u16,
    pub label: String,
    pub cols: [String; 2],
}

/// FUN_00361650 (the general, career and city lists): one row per record, last record first, labelled `ST_<key>`
/// with the value in column 2; none gives the row `ST_NoStatsHereYet`.
pub fn general_rows(records: &[(u64, Value)], u: Units) -> Vec<Row> {
    let mut v: Vec<Row> = records.iter().enumerate().rev().map(|(i, &(k, val))| Row { id: i as u16, label: format!("ST_{}", key_text(k)), cols: [format(k, val, 0, u), String::new()] }).collect();
    if v.is_empty() {
        v.push(Row { id: 0, label: "ST_NoStatsHereYet".into(), cols: [String::new(), String::new()] });
    }
    v
}

/// FUN_00361820 / FUN_00361BA8: one row per `sId` (made at its first record, walking the records from the last),
/// labelled by `name`, its columns 2 and 4 `-` until the record of `keys[0]` / `keys[1]` fills them.
pub fn keyed_rows(records: &[(u64, Value)], keys: [(&str, u8); 2], name: impl Fn(u16) -> String, u: Units) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for &(k, val) in records.iter().rev() {
        let sid = k as u16;
        let i = match rows.iter().position(|r| r.id == sid) {
            Some(i) => i,
            None => {
                rows.push(Row { id: sid, label: name(sid), cols: ["-".into(), "-".into()] });
                rows.len() - 1
            }
        };
        if let Some(c) = keys.iter().position(|(n, _)| crate::stats::key(n) == (k >> 16) as u32) {
            rows[i].cols[c] = format(k, val, keys[c].1, u);
        }
    }
    rows
}

/// The race filter (FUN_00362618 on activation): per city the race types with `r` records (a 23-bit set, +0x140..)
/// and whether it has circuit races (+0x150..), and the selection (city +0x12C, type +0x130, circuit +0x134).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceFilter {
    pub types: [[bool; RACE_TYPES as usize]; CITIES],
    pub circuits: [bool; CITIES],
    pub city: usize,
    pub race_type: i32,
    pub circuit: bool,
}

impl RaceFilter {
    /// FUN_00362618: every `r` record's race marks its city's type (an `ordered` race of more than one lap marks the
    /// city's circuit flag instead, FUN_00362918); the selection is the first city with a mark, its first type
    /// (0..22) or, with none, its circuits (type 7, circuit).
    pub fn new(records: &[(u64, Value)], race: impl Fn(usize, usize) -> Option<(i32, u8)>) -> RaceFilter {
        let mut f = RaceFilter::default();
        for &(k, _) in records {
            let (r, city) = race_of(k as u16);
            let Some((ty, laps)) = race(city, r) else { continue };
            if city >= CITIES || !(0..RACE_TYPES).contains(&ty) {
                continue;
            }
            if ty == ORDERED && laps > 1 {
                f.circuits[city] = true;
            } else {
                f.types[city][ty as usize] = true;
            }
        }
        'pick: for c in 0..CITIES {
            for t in 0..RACE_TYPES {
                if f.types[c][t as usize] {
                    (f.city, f.race_type, f.circuit) = (c, t, false);
                    break 'pick;
                }
            }
            if f.circuits[c] {
                (f.city, f.race_type, f.circuit) = (c, ORDERED, true);
                break;
            }
        }
        f
    }

    /// FUN_003628C8.
    pub fn has(&self, city: usize, ty: i32, circuit: bool) -> bool {
        if circuit {
            self.circuits[city]
        } else {
            self.types[city][ty as usize]
        }
    }

    /// FUN_00362548 (`dir` > 0) / FUN_003625A8: the next / previous type, `ordered` visited as sprint then circuit.
    fn step_type(ty: &mut i32, circuit: &mut bool, dir: i32) {
        if dir > 0 {
            if *ty == ORDERED && !*circuit {
                *circuit = true;
                return;
            }
            *circuit = false;
            *ty = (*ty + 1).rem_euclid(RACE_TYPES);
        } else {
            if *ty == ORDERED && *circuit {
                *circuit = false;
                return;
            }
            *ty = (*ty - 1).rem_euclid(RACE_TYPES);
            if *ty == ORDERED {
                *circuit = true;
            }
        }
    }

    /// FUN_00362468: steps the type until the city has it; false when it came back to where it started.
    fn find_type(&mut self, dir: i32, city: usize) -> bool {
        let start = (self.race_type, self.circuit);
        loop {
            Self::step_type(&mut self.race_type, &mut self.circuit, dir);
            if (self.race_type, self.circuit) == start {
                return false;
            }
            if self.has(city, self.race_type, self.circuit) {
                return true;
            }
        }
    }

    /// FUN_00362428: the race type line's left / right.
    pub fn step_race_type(&mut self, dir: i32) {
        let city = self.city;
        self.find_type(dir, city);
    }

    /// FUN_00362340: the city line's left / right: the next city that has the type, or else another of its types.
    pub fn step_city(&mut self, dir: i32) {
        if !(0..CITIES).any(|c| self.types[c].iter().any(|&t| t) || self.circuits[c]) {
            return;
        }
        let ty = self.race_type;
        loop {
            self.city = (self.city as i32 + dir).rem_euclid(CITIES as i32) as usize;
            if self.has(self.city, self.race_type, self.circuit) {
                return;
            }
            let city = self.city;
            if self.find_type(dir, city) {
                return;
            }
            self.race_type = ty;
        }
    }

    /// FUN_001A8880 with FUN_00361158's set-up (letter `r`, city and type on): whether a race record matches.
    pub fn matches(&self, k: u64, race: impl Fn(usize, usize) -> Option<(i32, u8)>) -> bool {
        let (r, city) = race_of(k as u16);
        let Some((ty, laps)) = race(city, r) else { return false };
        if self.race_type == ORDERED {
            return ty == ORDERED && (laps > 1) == self.circuit && city == self.city;
        }
        city == self.city && ty == self.race_type
    }
}

/// FUN_0033EBD0: a race type's name (`ordered` by the line's 1 sprint / 2 circuit); None for the types without one.
pub fn race_type_name(ty: i32, circuit: bool) -> Option<&'static str> {
    Some(match ty {
        0 | 1 => "HS_short_Cruise",
        4 => "HM_Unordered",
        7 if circuit => "HM_Circuit",
        7 => "HM_Ordered",
        8 => "HM_Blitz_Local",
        9 => "HM_Blitz",
        10 | 15 => "CM_Battle_Mode_Capture_The_Flag",
        13 => "CM_Battle_Mode_Tag",
        16 => "HM_Lose_the_Cops",
        17 => "HM_Destroy",
        18 => "CM_Battle_Mode_Frenzy",
        19 => "HM_Last_Man_Out",
        20 => "CM_Battle_Mode_Paint",
        21 => "HM_Autocross",
        22 => "HM_Ordered_Track",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::Mode;

    const EN: Units = Units { metric: false, pal: true };

    fn k(name: &str, sid: u16) -> u64 {
        (crate::stats::key(name) as u64) << 16 | sid as u64
    }

    #[test]
    fn categories_by_letter() {
        let mut s = Stats::new();
        assert_eq!(categories(&s), [false; 5]);
        s.count("gHTR");
        s.record("kWIN", Mode::SetOnce, Value::Int(0));
        assert_eq!(categories(&s), [true, true, false, false, false]);
        assert_eq!(key_text(s.records[0].0), "gHTR_0");
    }

    #[test]
    fn value_formats() {
        let m = Units { metric: true, pal: true };
        assert_eq!(format(k("r:TI", 0), Value::Float(83.25), 0, EN), "1:23:25");
        assert_eq!(format(k("ghTP", 0), Value::Float(1.5), 0, EN), "1:30");
        assert_eq!(format(k("gkDS", 0), Value::Float(10.0), 0, EN), "10.0mls");
        assert_eq!(format(k("gkDS", 0), Value::Float(10.0), 0, m), "16.0km"); // 16.09: cut, not rounded
        assert_eq!(format(k("gvTS", 0), Value::Float(100.0), 0, EN), "100.0mph");
        assert_eq!(format(k("gmJD", 0), Value::Float(10.0), 0, EN), "10.0m");
        assert_eq!(format(k("gmJD", 0), Value::Float(10.0), 0, Units { metric: false, pal: false }), "32.8ft");
        assert_eq!(format(k("gsAT", 0), Value::Float(1.5), 0, EN), "1.50s");
        assert_eq!(format(k("k$CE", 0), Value::Int(1234), 0, EN), "$1,234");
        assert_eq!(format(k("k%AG", 0), Value::Float(42.7), 0, EN), "42%");
        assert_eq!(format(k("gWIN", 0), Value::Int(3), 0, EN), "3");
        assert_eq!(format(k("rASP", 0), Value::Float(50.0), b'}', m), "80.4"); // 80.47
    }

    #[test]
    fn rows_last_record_first() {
        let recs = vec![(k("gHTR", 0), Value::Int(2)), (k("gWIN", 0), Value::Int(1))];
        let r = general_rows(&recs, EN);
        assert_eq!(r[0].label, "ST_gWIN_0");
        assert_eq!(r[1].cols[0], "2");
        assert_eq!(general_rows(&[], EN)[0].label, "ST_NoStatsHereYet");
        let recs = vec![(k("r:TI", 5), Value::Float(61.0)), (k("rASP", 5), Value::Float(40.0)), (k("rASP", 9), Value::Float(30.0))];
        let r = keyed_rows(&recs, RACE_KEYS, |s| format!("race{s}"), EN);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], Row { id: 9, label: "race9".into(), cols: ["-".into(), "30.0".into()] });
        assert_eq!(r[1].cols, ["1:01:00".to_string(), "40.0".to_string()]);
    }

    #[test]
    fn race_filter_steps() {
        // City 1 race 0 is a circuit, race 1 frenzy (18); city 2 race 0 a sprint.
        let race = |c: usize, r: usize| match (c, r) {
            (1, 0) => Some((7, 3)),
            (1, 1) => Some((18, 1)),
            (2, 0) => Some((7, 1)),
            _ => None,
        };
        let recs = vec![(k("r:TI", 1 << 12), Value::Float(1.0)), (k("r:TI", 1 << 12 | 1), Value::Float(1.0)), (k("r:TI", 2 << 12), Value::Float(1.0))];
        let mut f = RaceFilter::new(&recs, race);
        assert_eq!((f.city, f.race_type, f.circuit), (1, 18, false));
        f.step_race_type(1);
        assert_eq!((f.race_type, f.circuit), (7, true));
        assert!(f.matches(recs[0].0, race));
        assert!(!f.matches(recs[2].0, race));
        // City 2 has no circuits: its sprint is found stepping forward from circuit.
        f.step_city(1);
        assert_eq!((f.city, f.race_type, f.circuit), (2, 7, false));
        f.step_city(1);
        assert_eq!(f.city, 1);
        assert_eq!(race_type_name(7, true), Some("HM_Circuit"));
    }
}

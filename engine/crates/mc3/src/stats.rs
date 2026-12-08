//! The game statistics (X-13; damage.md "statistics"): the recorder DAT_00619DF8 (vtable 0x623880) and its table,
//! the knowledge base's sorted list +0xAC8 (16-byte records, at most 0x200).
//!
//! A record (FUN_004BEBD8 → FUN_004BECC0) is a four-character key packed big-endian into a u32 (`eId`), a u16
//! (`sId`: 0 from FUN_004BEFD0 / FUN_004BF040, given to FUN_004BEEF0), the value type (bits 0..2 of +8: 0 float, from FUN_004BEFD0; 1 int, from
//! FUN_004BF040), the combine mode (bits 3..5) and the value +0x0C.

/// A recorded value: FUN_004BEFD0 makes floats, FUN_004BF040 ints (type 1); type 2 (unsigned) compares unsigned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Float(f32),
    Int(i32),
}

/// How a record combines with the stored one (bits 3..5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 0: added (FUN_004BF228; float adds as float, else as int).
    Add,
    /// 1: the smaller kept.
    Min,
    /// 2: the larger kept.
    Max,
    /// 3: replaced.
    Set,
    /// 4: stored only when the key is missing.
    SetOnce,
}

impl Mode {
    /// The mode's number (bits 3..5).
    pub fn index(self) -> u8 {
        match self {
            Mode::Add => 0,
            Mode::Min => 1,
            Mode::Max => 2,
            Mode::Set => 3,
            Mode::SetOnce => 4,
        }
    }

    pub fn from_index(i: u8) -> Mode {
        match i {
            1 => Mode::Min,
            2 => Mode::Max,
            3 => Mode::Set,
            4 => Mode::SetOnce,
            _ => Mode::Add,
        }
    }
}

/// A table key's four characters (as text) and `sId`.
pub fn name_of(k: u64) -> (String, u16) {
    let b = ((k >> 16) as u32).to_be_bytes();
    (b.iter().map(|&c| c as char).collect(), k as u16)
}

/// FUN_004BECC0's key: the four characters, the first in the high byte.
pub fn key(name: &str) -> u32 {
    let b = name.as_bytes();
    let c = |i: usize| b.get(i).copied().unwrap_or(0) as i8 as i32 as u32;
    c(0) << 24 | c(1) << 16 | c(2) << 8 | c(3)
}

/// The statistics table: (key, value, mode) sorted by key, the key being (`eId` << 16) | `sId` (the comparator
/// FUN_004BEC70 orders by `eId`, then `sId`).
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub records: Vec<(u64, Value, Mode)>,
    /// The session: network play (FUN_004B7218 or DAT_00619B00 = 3) and the game mode DAT_00619B00. The port's is
    /// offline single-player (mode 1).
    pub networked: bool,
    pub game_mode: i32,
}

/// The table's capacity (FUN_001A7EA8 inserts while there are fewer than 0x200 records).
pub const CAPACITY: usize = 0x200;

impl Stats {
    pub fn new() -> Stats {
        Stats { records: Vec::new(), networked: false, game_mode: 1 }
    }

    #[allow(dead_code)]
    pub fn get(&self, name: &str) -> Option<Value> {
        self.get_id(name, 0)
    }

    /// The record of (`eId`, `sId`).
    #[allow(dead_code)]
    pub fn get_id(&self, name: &str, sid: u16) -> Option<Value> {
        let k = (key(name) as u64) << 16 | sid as u64;
        self.records.binary_search_by_key(&k, |r| r.0).ok().map(|i| self.records[i].1)
    }

    /// FUN_001A8190 (vt+0x24). The key's first letter filters: `n` keys only in network play or game mode 3 (with a
    /// two-player session also needing two racers, not modelled offline); `g` keys outside game modes 3..5 (inside
    /// them only for FUN_004BEC38's key 0x6387BF, not modelled); `o` keys only in network play. Then by mode: 4 stores
    /// only a missing key; 1 / 2 replace when the new value is smaller / larger, or the key is missing; 0 adds to the
    /// stored value (a missing key is first inserted with value 0, FUN_004BF280); 3 replaces. A full table drops a new
    /// key.
    pub fn record(&mut self, name: &str, mode: Mode, value: Value) {
        self.record_id(name, 0, mode, value);
    }

    /// FUN_001A8190 for a record made by FUN_004BEEF0 (an `sId`).
    pub fn record_id(&mut self, name: &str, sid: u16, mode: Mode, value: Value) {
        let keep = match name.as_bytes().first() {
            Some(b'n') => self.networked || self.game_mode == 3,
            Some(b'g') => !(3..=5).contains(&self.game_mode),
            Some(b'o') => self.networked,
            _ => true,
        };
        if !keep {
            return;
        }
        let k = (key(name) as u64) << 16 | sid as u64;
        let found = self.records.binary_search_by_key(&k, |r| r.0);
        if mode == Mode::SetOnce && found.is_ok() {
            return;
        }
        let i = match found {
            Ok(i) => i,
            Err(i) => {
                if CAPACITY <= self.records.len() {
                    return;
                }
                let zero = match value {
                    Value::Float(_) => Value::Float(0.0),
                    Value::Int(_) => Value::Int(0),
                };
                self.records.insert(i, (k, zero, mode));
                i
            }
        };
        let missing = found.is_err();
        let r = &mut self.records[i];
        match mode {
            Mode::Add => {
                r.1 = match (r.1, value) {
                    (Value::Float(a), Value::Float(b)) => Value::Float(a + f32::from_bits(b.to_bits())),
                    (Value::Float(a), Value::Int(b)) => Value::Float(a + f32::from_bits(b as u32)),
                    (Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_add(b)),
                    (Value::Int(a), Value::Float(b)) => Value::Int(a.wrapping_add(b.to_bits() as i32)),
                };
                r.2 = mode;
            }
            Mode::Min | Mode::Max => {
                let less = |a: Value, b: Value| match (a, b) {
                    (Value::Float(a), Value::Float(b)) => a < b,
                    (Value::Int(a), Value::Int(b)) => a < b,
                    _ => false,
                };
                let replace = missing || if mode == Mode::Min { less(value, r.1) } else { less(r.1, value) };
                if replace {
                    *r = (k, value, mode);
                }
            }
            Mode::Set | Mode::SetOnce => *r = (k, value, mode),
        }
    }

    /// FUN_004BF040(record, key, Add, 1): one more of a counted event.
    pub fn count(&mut self, name: &str) {
        self.record(name, Mode::Add, Value::Int(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_extremes_combine_by_mode() {
        let mut s = Stats::new();
        s.count("gAGH");
        s.count("gAGH");
        s.count("nAGH");
        assert_eq!((s.get("gAGH"), s.get("nAGH")), (Some(Value::Int(2)), None), "n keys only in network play");
        s.record("gTOP", Mode::Max, Value::Float(30.0));
        s.record("gTOP", Mode::Max, Value::Float(20.0));
        s.record("gLOW", Mode::Min, Value::Float(30.0));
        s.record("gLOW", Mode::Min, Value::Float(20.0));
        s.record("gONE", Mode::SetOnce, Value::Int(5));
        s.record("gONE", Mode::SetOnce, Value::Int(6));
        assert_eq!((s.get("gTOP"), s.get("gLOW"), s.get("gONE")), (Some(Value::Float(30.0)), Some(Value::Float(20.0)), Some(Value::Int(5))));
        assert_eq!(key("gAGH"), 0x6741_4748);
        assert!(s.records.windows(2).all(|w| w[0].0 < w[1].0));
        s.record_id("cCOL", 1, Mode::Max, Value::Int(3));
        s.record_id("cCOL", 0, Mode::Max, Value::Int(2));
        assert_eq!((s.get_id("cCOL", 0), s.get_id("cCOL", 1), s.get("cCOL")), (Some(Value::Int(2)), Some(Value::Int(3)), Some(Value::Int(2))));
    }
}

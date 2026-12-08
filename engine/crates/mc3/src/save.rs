//! The engine's save files (S-01, docs/formats/pc-save.md): one JSON file per profile in the per-user folder's
//! `saves` (beside `settings.json`), versioned. A save holds what the PS2's career file (savegame.md: the options
//! structure + the `XJ97` career stream) keeps that the engine runs so far: the profile name (options +0x2E8), the
//! garage's car slots (options +0x568, 30 × 0x104 configuration records, with their count DAT_006E08FC and the
//! current slot DAT_006E08FD), the money (career +0xAC0, `Money`) and, once the career runs in the engine, its
//! stream as the typed fields `CareerRoot::save` writes (FUN_004BFB10's order).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::garage::{Garage, Slot};
use crate::taskmgr::{Field, Fields};

/// The format version; a file with a newer one is refused.
pub const VERSION: u32 = 1;

/// One garage slot: the car (`vehicle.lst` name, the record's +0xDF) and its profile name (+0xF5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSlot {
    pub car: String,
    pub name: String,
}

/// A statistics record (`stats::Stats`, the career's table +0xAC8): the key's four characters, its `sId`, the value
/// and the combine mode (0..4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedStat {
    pub key: String,
    pub sid: u16,
    pub value: SavedField,
    pub mode: u8,
}

/// A career field as stored (the stream's typed values).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", content = "v")]
pub enum SavedField {
    Int(i32),
    Bool(bool),
    Str(String),
    Float(f32),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Save {
    pub version: u32,
    pub profile: String,
    pub garage: Vec<SavedSlot>,
    pub current: u8,
    pub money: i32,
    /// The career stream (label, value) in write order; empty until the career runs in the engine.
    #[serde(default)]
    pub career: Vec<(String, SavedField)>,
    /// The save game select's slot text (FUN_00575F88: `%s ( %d%%-%s )` with the card entry's +0x38 percentage and
    /// +0x34 city 0..3). FUN_001AFC88 fills them from the save file's bytes 0x12928 (the career's overall percentage
    /// +0x60 as an integer) and 0x12929 (the career's `CurrentCareerCity`, career +0x0C → +0x50): 0 / 0 for a new
    /// career (FUN_004C3C60 zeroes the percentages; the city starts at 0).
    #[serde(default)]
    pub percent: i32,
    #[serde(default)]
    pub city: u32,
    /// The nickname (options +0x4F4, DAT_006E088C, at most 20 characters): a new save's is its name (FUN_0037EBC8 /
    /// FUN_005771D0 copy the typed name to both); MenuNickname changes it. A save written before the field keeps the
    /// profile name.
    #[serde(default)]
    pub nickname: Option<String>,
    /// The statistics table (the PS2 writes it in the career stream, FUN_004C7318; kept on its own until the career
    /// runs in the engine).
    #[serde(default)]
    pub stats: Vec<SavedStat>,
}

/// A profile found in the saves folder (the save game select's card entries, FUN_001AFC68).
#[derive(Clone, Debug)]
pub struct Listed {
    pub path: PathBuf,
    pub save: Save,
    pub modified: Option<std::time::SystemTime>,
}

impl Save {
    pub fn new(profile: &str) -> Save {
        Save { version: VERSION, profile: profile.to_string(), garage: Vec::new(), current: 0, money: 0, career: Vec::new(), percent: 0, city: 0, nickname: Some(profile.to_string()), stats: Vec::new() }
    }

    /// The statistics table as the engine holds it.
    pub fn stats(&self) -> crate::stats::Stats {
        let mut s = crate::stats::Stats::new();
        for r in &self.stats {
            let value = match r.value {
                SavedField::Int(i) => crate::stats::Value::Int(i),
                SavedField::Float(f) => crate::stats::Value::Float(f),
                _ => continue,
            };
            let k = (crate::stats::key(&r.key) as u64) << 16 | r.sid as u64;
            if let Err(i) = s.records.binary_search_by_key(&k, |x| x.0) {
                s.records.insert(i, (k, value, crate::stats::Mode::from_index(r.mode)));
            }
        }
        s
    }

    pub fn set_stats(&mut self, s: &crate::stats::Stats) {
        self.stats = s
            .records
            .iter()
            .map(|&(k, v, m)| {
                let (key, sid) = crate::stats::name_of(k);
                let value = match v {
                    crate::stats::Value::Int(i) => SavedField::Int(i),
                    crate::stats::Value::Float(f) => SavedField::Float(f),
                };
                SavedStat { key, sid, value, mode: m.index() }
            })
            .collect();
    }

    pub fn nickname(&self) -> &str {
        self.nickname.as_deref().unwrap_or(&self.profile)
    }

    /// The per-user saves folder: `saves` beside the settings file (`MC3_SAVES` overrides it).
    pub fn dir() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("MC3_SAVES") {
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
        Some(crate::settings::Settings::path()?.parent()?.join("saves"))
    }

    /// The file of a profile: its name with characters a file name cannot hold replaced by `_`.
    pub fn file(dir: &Path, profile: &str) -> PathBuf {
        let safe: String = profile.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
        dir.join(format!("{safe}.json"))
    }

    pub fn parse(text: &str) -> Result<Save> {
        let s: Save = serde_json::from_str(text).context("save file")?;
        if s.version > VERSION {
            bail!("save version {} is newer than this engine's {VERSION}", s.version);
        }
        Ok(s)
    }

    /// The profiles in `dir` (`*.json` that parse), in file-name order; unreadable files are skipped with a warning.
    pub fn list(dir: &Path) -> Vec<Listed> {
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut paths: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        paths.sort();
        paths
            .into_iter()
            .filter_map(|path| match Save::load(&path) {
                Ok(save) => {
                    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                    Some(Listed { path, save, modified })
                }
                Err(e) => {
                    log::warn!("save {}: {e:#}", path.display());
                    None
                }
            })
            .collect()
    }

    pub fn load(path: &Path) -> Result<Save> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Save::parse(&text)
    }

    /// Written to a temporary file and renamed over the old one, so a failed write keeps the previous save.
    pub fn store(&self, path: &Path) -> Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// The garage as the engine models it (`garage::Garage`), the slot count capped at 30 (FUN_0032EE98's limit).
    pub fn garage(&self) -> Garage {
        let slots: Vec<Slot> = self.garage.iter().take(crate::garage::GARAGE_SLOTS).map(|s| Slot { car: s.car.clone(), name: s.name.clone() }).collect();
        let current = if slots.is_empty() { 0 } else { self.current.min(slots.len() as u8 - 1) };
        Garage { slots, current }
    }

    /// For the garage screens that change the slots (C-02 dealership / rename / delete, not wired yet).
    #[allow(dead_code)]
    pub fn set_garage(&mut self, g: &Garage) {
        self.garage = g.slots.iter().map(|s| SavedSlot { car: s.car.clone(), name: s.name.clone() }).collect();
        self.current = g.current;
    }

    /// The two slot bytes as the PS2's save writer stores them (FUN_004BC1B8's buffer +0x12928 / +0x12929): the
    /// overall percentage truncated to an integer and the city, each kept to a byte.
    #[allow(dead_code)]
    pub fn set_slot(&mut self, overall_percent: f32, city: u32) {
        self.percent = (overall_percent as i32) as u8 as i32;
        self.city = city as u8 as u32;
    }

    /// For the career once it runs in the engine.
    #[allow(dead_code)]
    pub fn set_career(&mut self, f: &Fields) {
        self.career = f
            .items
            .iter()
            .map(|(k, v)| {
                let v = match v {
                    Field::Int(i) => SavedField::Int(*i),
                    Field::Bool(b) => SavedField::Bool(*b),
                    Field::Str(s) => SavedField::Str(s.clone()),
                    Field::Float(x) => SavedField::Float(*x),
                    Field::Bytes(b) => SavedField::Bytes(b.clone()),
                };
                (k.clone(), v)
            })
            .collect();
    }

    /// The career stream for `CareerRoot::load_save`; None when the save has none.
    #[allow(dead_code)]
    pub fn career(&self) -> Option<Fields> {
        if self.career.is_empty() {
            return None;
        }
        let mut f = Fields::default();
        for (k, v) in &self.career {
            f.put(
                k,
                match v {
                    SavedField::Int(i) => Field::Int(*i),
                    SavedField::Bool(b) => Field::Bool(*b),
                    SavedField::Str(s) => Field::Str(s.clone()),
                    SavedField::Float(x) => Field::Float(*x),
                    SavedField::Bytes(b) => Field::Bytes(b.clone()),
                },
            );
        }
        Some(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Save::new("Kid");
        s.money = 1500;
        s.set_garage(&Garage { slots: vec![Slot { car: "vp_350z_04".into(), name: "Mine".into() }, Slot { car: "vp_srt4_04".into(), name: "Two".into() }], current: 1 });
        let mut f = Fields::default();
        f.put("Money", Field::Int(1500));
        f.put("CarConfig", Field::Str("x".into()));
        s.set_career(&f);
        let text = serde_json::to_string(&s).unwrap();
        let back = Save::parse(&text).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.garage().current, 1);
        assert_eq!(back.career().unwrap().items, f.items);
        let newer = text.replace("\"version\":1", "\"version\":2");
        assert!(Save::parse(&newer).is_err());
        assert_eq!(Save::file(Path::new("d"), "a/b:c"), Path::new("d").join("a_b_c.json"));
    }

    #[test]
    fn stats_round_trip() {
        use crate::stats::{Mode, Stats, Value};
        let mut st = Stats::new();
        st.count("gHTR");
        st.record_id("r:TI", 4096, Mode::Min, Value::Float(61.5));
        st.record("k$CE", Mode::Set, Value::Int(900));
        let mut s = Save::new("P");
        s.set_stats(&st);
        let back = Save::parse(&serde_json::to_string(&s).unwrap()).unwrap().stats();
        assert_eq!(back.records, st.records);
        assert_eq!(s.nickname(), "P");
    }

    #[test]
    fn slot_bytes() {
        let mut s = Save::new("P");
        s.set_slot(37.9, 2);
        assert_eq!((s.percent, s.city), (37, 2));
        s.set_slot(100.0, 3);
        assert_eq!((s.percent, s.city), (100, 3));
    }

    #[test]
    fn store_and_load() {
        let dir = std::env::temp_dir().join(format!("mc3save{}", std::process::id()));
        let path = Save::file(&dir, "P1");
        let s = Save::new("P1");
        s.store(&path).unwrap();
        assert_eq!(Save::load(&path).unwrap(), s);
        let _ = std::fs::remove_dir_all(dir);
    }
}

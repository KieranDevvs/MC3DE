//! The engine's save files (S-01, docs/formats/pc-save.md): one JSON file per profile in the per-user folder's
//! `saves` (beside `settings.json`), versioned. A save holds what the PS2's career file (savegame.md: the options
//! structure + the `XJ97` career stream) keeps that the engine runs so far: the profile name (options +0x2E8), the
//! garage's car slots (options +0x568, 30 × 0x104 configuration records, with their count DAT_006E08FC and the
//! current slot DAT_006E08FD), the money (career +0xAC0, `Money`) and, once the career runs in the engine, its
//! stream as the typed fields `CareerRoot::save` writes (FUN_004BFB10's order).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::garage::{CarRecord, Garage, Performance, Slot};
use crate::taskmgr::{Field, Fields};

/// The format version; a file with a newer one is refused.
pub const VERSION: u32 = 1;

/// One garage slot: the car (`vehicle.lst` name, the record's +0xDF) and its profile name (+0xF5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSlot {
    #[serde(default, skip_serializing_if = "crate::garage::Body::empty")]
    pub body: crate::garage::Body,
    pub car: String,
    pub name: String,
    /// The `.carcfg` the slot's configuration record came from (a reward car's config); absent for the stock one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performance: Option<Performance>,
}

/// The profile's record of a vehicle (options +0x845C + vehicle · 0x1BC, FUN_004AEC58), by `vehicle.lst` name: the
/// money spent on it (+4) and the performance parts bought (bit set 0x23 at +0x16F).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCar {
    pub car: String,
    pub spent: i32,
    #[serde(default)]
    pub perf_owned: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub visual_owned: Vec<(u16, u8)>,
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
    /// The car records with anything in them (the PS2 keeps one per vehicle-list entry; an absent car's is zero).
    #[serde(default)]
    pub cars: Vec<SavedCar>,
    /// The race editor's 75 user races (the PS2's `file01` beside the career file, race.md "User races"); absent
    /// until the editor saves one, which stands for `file01`'s defaults (FUN_00315D00).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_races: Option<Vec<crate::userraces::UserRace>>,
    /// The profile's options; a save written before the field leaves the ones in use alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<crate::profile_options::ProfileOptions>,
}

/// A profile found in the saves folder (the save game select's card entries, FUN_001AFC68).
#[derive(Clone, Debug)]
pub struct Listed {
    pub path: PathBuf,
    pub save: Save,
    pub modified: Option<mc3_assets::time::SystemTime>,
}

impl Save {
    pub fn new(profile: &str) -> Save {
        Save { version: VERSION, profile: profile.to_string(), garage: Vec::new(), current: 0, money: 0, career: Vec::new(), percent: 0, city: 0, nickname: Some(profile.to_string()), stats: Vec::new(), cars: Vec::new(), user_races: None, options: None }
    }

    /// The profile of a session without a save (`IO_ContinueNoSave`): it has no name and is never written.
    pub fn unsaved(nickname: &str) -> Save {
        Save { nickname: Some(nickname.to_string()), ..Save::new("") }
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

    /// Only write back to the active copy. Duplicate cars can share both model and source preset.
    pub fn active_slot_mut(&mut self, index: usize, model: &str, config: Option<&str>) -> Option<&mut SavedSlot> {
        let last = self.garage.len().min(crate::garage::GARAGE_SLOTS).checked_sub(1)?;
        if index != (self.current as usize).min(last) {
            return None;
        }
        let slot = self.garage.get_mut(index)?;
        (slot.car.eq_ignore_ascii_case(model) && slot.config.as_deref() == config).then_some(slot)
    }

    pub fn parse(text: &str) -> Result<Save> {
        let mut s: Save = serde_json::from_str(text).context("save file")?;
        if s.version > VERSION {
            bail!("save version {} is newer than this engine's {VERSION}", s.version);
        }
        s.validate_performance()?;
        // Older native saves updated the career stream at race end but left
        // the summary at the last garage balance. Match the career loader.
        if let Some((_, SavedField::Int(money))) = s.career.iter().find(|(key, _)| key == "Money") {
            s.money = *money;
        }
        Ok(s)
    }

    fn validate_performance(&self) -> Result<()> {
        // vehMods has four percentage columns before its weights. Air suspension
        // and hydraulics (13, 14) do not index those columns.
        for (i, slot) in self.garage.iter().enumerate() {
            if slot.performance.is_some_and(|p| p.parts[..13].iter().any(|&level| level > 3)) {
                bail!("garage slot {i}: performance level outside 0..=3");
            }
        }
        Ok(())
    }

    /// The profiles in `dir` (`*.json` that parse), in file-name order; unreadable files are skipped with a warning.
    pub fn list(dir: &Path) -> Vec<Listed> {
        let Ok(rd) = mc3_assets::fs::read_dir(dir) else { return Vec::new() };
        let mut paths: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        paths.sort();
        paths
            .into_iter()
            .filter_map(|path| match Save::load(&path) {
                Ok(save) => {
                    let modified = mc3_assets::fs::metadata(&path).and_then(|m| m.modified()).ok();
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
        let text = mc3_assets::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Save::parse(&text)
    }

    /// Written to a temporary file and renamed over the old one, so a failed write keeps the previous save.
    pub fn store(&self, path: &Path) -> Result<()> {
        self.validate_performance()?;
        if let Some(d) = path.parent() {
            mc3_assets::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("json.tmp");
        mc3_assets::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        mc3_assets::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// The garage as the engine models it (`garage::Garage`), the slot count capped at 30 (FUN_0032EE98's limit).
    /// The user races: the saved 75, or the defaults (FUN_00315D00) when absent or not 75.
    pub fn user_races(&self) -> crate::userraces::UserRaces {
        match &self.user_races {
            Some(v) if v.len() == crate::userraces::COUNT => crate::userraces::UserRaces(v.clone()),
            _ => crate::userraces::UserRaces::default(),
        }
    }

    pub fn set_user_races(&mut self, u: &crate::userraces::UserRaces) {
        self.user_races = Some(u.0.clone());
    }

    pub fn garage(&self) -> Garage {
        let slots: Vec<Slot> = self.garage.iter().take(crate::garage::GARAGE_SLOTS).map(|s| Slot { car: s.car.clone(), name: s.name.clone(), config: s.config.clone(), body: s.body, performance: s.performance }).collect();
        let current = if slots.is_empty() { 0 } else { self.current.min(slots.len() as u8 - 1) };
        Garage { slots, current }
    }

    /// MenuCareer FUN_00349320 uses FUN_00348018 with only owned versions.
    pub fn step_career_car(&mut self, dir: i32) -> Option<String> {
        if !matches!(dir, -1 | 1) { return None; }
        let slots = self.garage();
        let models: Vec<_> = slots.slots.iter().map(|s| s.car.clone()).collect();
        let list = crate::frontend::CarLists { garage: &models, order: &[], unlocked: &|_| false };
        let current = crate::frontend::CarChoice::Garage(slots.current as usize);
        let crate::frontend::CarChoice::Garage(i) = list.step(current, dir)? else { return None };
        self.current = i as u8;
        Some(slots.slots[i].name.clone())
    }

    /// The garage written back (the career's reward cars, `App::race_rewards`; the C-02 screens are not wired yet).
    pub fn set_garage(&mut self, g: &Garage) {
        self.garage = g.slots.iter().map(|s| SavedSlot { car: s.car.clone(), name: s.name.clone(), config: s.config.clone(), body: s.body, performance: s.performance }).collect();
        self.current = g.current;
    }

    /// Include every version, even when an older PC save only has per-slot masks.
    pub fn export_record(&self, car: &str) -> CarRecord {
        let mut record = self.car_record(car);
        for slot in self.garage.iter().filter(|s| s.car.eq_ignore_ascii_case(car)) {
            record.merge_body(&slot.body);
        }
        record
    }

    pub fn import_record(&mut self, car: &str, record: &CarRecord) {
        for slot in self.garage.iter_mut().filter(|s| s.car.eq_ignore_ascii_case(car)) {
            record.restore_body(&mut slot.body);
        }
        self.set_car_record(car, record);
    }

    /// The profile's record of `car` (zero when it has none).
    pub fn car_record(&self, car: &str) -> CarRecord {
        self.cars.iter().find(|c| c.car.eq_ignore_ascii_case(car)).map(|c| CarRecord { spent: c.spent, perf_owned: c.perf_owned, visual_owned: c.visual_owned.clone() }).unwrap_or_default()
    }

    /// The record of `car` written back (a zero record is dropped).
    pub fn set_car_record(&mut self, car: &str, r: &CarRecord) {
        self.cars.retain(|c| !c.car.eq_ignore_ascii_case(car));
        if *r != CarRecord::default() {
            self.cars.push(SavedCar { car: car.to_string(), spent: r.spent, perf_owned: r.perf_owned, visual_owned: r.visual_owned.clone() });
        }
    }

    /// The two slot bytes as the PS2's save writer stores them (FUN_004BC1B8's buffer +0x12928 / +0x12929): the
    /// overall percentage truncated to an integer and the city, each kept to a byte.
    pub fn set_slot(&mut self, overall_percent: f32, city: u32) {
        self.percent = (overall_percent as i32) as u8 as i32;
        self.city = city as u8 as u32;
    }

    /// The career's stream (`Career::save`, FUN_004BFB10).
    pub fn set_career(&mut self, f: &Fields) {
        if let Some((_, Field::Int(money))) = f.items.iter().find(|(key, _)| key == "Money") {
            self.money = *money;
        }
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
    fn unsaved_profile_keeps_the_nickname_only() {
        let s = Save::unsaved("Kit");
        assert_eq!((s.profile.as_str(), s.nickname(), s.garage.len()), ("", "Kit", 0));
        assert!(s.career().is_none());
    }

    #[test]
    fn round_trip() {
        let mut s = Save::new("Kid");
        s.money = 1500;
        s.set_garage(&Garage { slots: vec![Slot { car: "vp_350z_04".into(), name: "Mine".into(), config: None, body: Default::default(), performance: None }, Slot { car: "vp_srt4_04".into(), name: "Two".into(), config: Some("vp_srt4_04_5".into()), body: Default::default(), performance: None }], current: 1 });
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
    fn race_money_updates_summary_and_repairs_old_profiles_on_read() {
        let mut save = Save::new("Test");
        save.money = 6000;
        let read = |s: &Save| Save::parse(&serde_json::to_string(s).unwrap()).unwrap();
        assert_eq!(read(&save).money, 6000);
        let mut fields = Fields::default();
        fields.put("Money", Field::Int(6500));
        save.set_career(&fields);
        assert_eq!(save.money, 6500);
        save.money = 6000;
        assert_eq!(read(&save).money, 6500);
    }

    #[test]
    fn career_car_wraps_owned_versions_and_skips_blanks() {
        let mut s = Save::new("Test");
        assert_eq!(s.step_career_car(1), None);
        for (car, name) in [("vp_a", "Stock"), ("blank", ""), ("vp_a", "Custom")] {
            s.garage.push(SavedSlot { car: car.into(), name: name.into(), ..Default::default() });
        }
        assert_eq!(s.step_career_car(1).as_deref(), Some("Custom"));
        assert_eq!(s.current, 2);
        assert_eq!(s.step_career_car(1).as_deref(), Some("Stock"));
        assert_eq!(s.step_career_car(-1).as_deref(), Some("Custom"));
    }

    #[test]
    fn writeback_targets_only_the_active_copy() {
        let mut s = Save::new("Slot");
        assert!(s.active_slot_mut(0, "vp_a", None).is_none());
        let p = Performance { parts: [0; 15], changed_bits: 15, rating: 50 };
        s.garage = vec![SavedSlot { car: "vp_a".into(), performance: Some(p), ..Default::default() }; 2];
        s.current = 1;
        assert!(s.active_slot_mut(0, "vp_a", None).is_none());
        assert!(s.active_slot_mut(1, "vp_b", None).is_none());
        assert!(s.active_slot_mut(1, "vp_a", Some("other")).is_none());
        s.active_slot_mut(1, "VP_A", None).unwrap().performance.as_mut().unwrap().changed_bits = 0;
        assert_eq!(s.garage[0].performance, Some(p));
        assert_eq!(s.garage[1].performance, Some(Performance { changed_bits: 0, ..p }));
    }

    #[test]
    fn body_choices_survive_version_copy_and_save() {
        let mut s = Save::new("Test");
        s.garage.push(SavedSlot { car: "vp_a".into(), name: "One".into(), ..Default::default() });
        let mut g = s.garage();
        g.slots[0].body.selected[0] = Some(10);
        g.slots[0].body.owned[0] = 1 << 10;
        g.duplicate(&g.slots[0].clone(), "Two");
        g.slots[1].body.selected[0] = Some(0);
        s.set_garage(&g);
        let copy = Save::parse(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(copy.garage(), g);
        assert_eq!(copy.garage[1].body.owned[0], 1 << 10);
        assert_eq!(copy.garage[0].body.value("FrontBumperIdx", None), 10);
        assert_eq!(copy.garage[1].body.value("FrontBumperIdx", None), 0);
    }

    #[test]
    fn performance_is_per_slot_even_for_duplicate_models() {
        let mut s = Save::new("Kid");
        let mut parts = [0; 15];
        parts[0] = 1;
        parts[12] = 3;
        let original = Performance { parts, changed_bits: 1, rating: 42 };
        let shown = Slot { car: "vp_350z_04".into(), name: "First".into(), config: None, body: Default::default(), performance: Some(original) };
        let mut g = Garage { slots: vec![shown.clone()], current: 0 };
        let second = g.duplicate(&shown, "Second");
        assert_eq!(g.slots[second].performance, Some(original));
        parts[0] = 2;
        g.slots[second].performance = Some(Performance { parts, changed_bits: 3, rating: 47 });
        s.set_garage(&g);
        let back = Save::parse(&serde_json::to_string(&s).unwrap()).unwrap().garage();
        assert_eq!(back.slots, g.slots);
        assert_eq!(back.current, 1);
        assert_eq!(back.slots[0].performance, Some(original));
        s.garage[1].performance.as_mut().unwrap().parts[12] = 4;
        assert!(Save::parse(&serde_json::to_string(&s).unwrap()).is_err());
    }

    #[test]
    fn car_records_and_slot_configs_round_trip() {
        let mut s = Save::new("Kid");
        let mut g = s.garage();
        let mut rec = s.car_record("vp_350z_04");
        let mut money = 0;
        assert!(g.add("vp_350z_04", Some("Zed"), 12_000, &mut rec, &mut money));
        g.slots[0].config = Some("vp_350z_04_reward".into());
        s.set_garage(&g);
        s.set_car_record("vp_350z_04", &rec);
        let back = Save::parse(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.car_record("VP_350Z_04"), CarRecord { spent: 12_000, ..Default::default() }, "a reward car's spent money is its value");
        assert_eq!(back.garage().slots[0].config.as_deref(), Some("vp_350z_04_reward"));
        assert_eq!(back.car_record("vp_srt4_04"), CarRecord::default());
        // A save from before the fields loads with none.
        let old = r#"{"version":1,"profile":"Old","garage":[{"car":"vp_350z_04","name":"Zed"}],"current":0,"money":5}"#;
        let o = Save::parse(old).unwrap();
        assert!(o.cars.is_empty() && o.garage().slots[0].config.is_none());
        assert_eq!(o.garage().slots[0].performance, None);
        assert!(!serde_json::to_string(&o).unwrap().contains("performance"));
        let mut s = back;
        s.set_car_record("vp_350z_04", &CarRecord::default());
        assert!(s.cars.is_empty(), "a zero record is not kept");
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
    fn user_races_round_trip() {
        let mut s = Save::new("P");
        assert_eq!(s.user_races(), crate::userraces::UserRaces::default());
        assert!(!serde_json::to_string(&s).unwrap().contains("user_races"));
        let mut u = crate::userraces::UserRaces::default();
        u.0[7].checkpoints = vec![crate::userraces::Checkpoint { edge: 513, pos: 128, width: 25, height: 150 }; 3];
        u.0[7].laps = 3;
        s.set_user_races(&u);
        let back = Save::parse(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.user_races(), u);
    }

    #[test]
    fn options_are_optional() {
        let mut s = Save::new("P");
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("options"));
        assert_eq!(Save::parse(&text).unwrap().options, None);
        s.options = Some(crate::profile_options::ProfileOptions::reset("it", Vec::new()));
        assert_eq!(Save::parse(&serde_json::to_string(&s).unwrap()).unwrap(), s);
    }

    #[test]
    fn store_and_load() {
        let dir = std::env::temp_dir().join(format!("mc3save{}", std::process::id()));
        let path = Save::file(&dir, "P1");
        let s = Save::new("P1");
        s.store(&path).unwrap();
        assert_eq!(Save::load(&path).unwrap(), s);
        let _ = mc3_assets::fs::remove_dir_all(dir);
    }
}

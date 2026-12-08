//! The career block's binary stream (X-21, savegame.md "The career block format"): the `XJ97` stream FUN_004BFA38
//! writes into the career file at 0x1292C (25,000 bytes) and FUN_004BF990 reads back. The fields are untagged (the
//! career save uses stream flags 0: no names, no length prefixes, FUN_00590BD0), so the stream is the sequence of the
//! career writers' values, each with its writer's size and alignment:
//!
//! - 4-byte values (FUN_005D1B88 and its copies FUN_005D7520 / 0x5D3188 / 0x5DE238 / 0x5D38A8 / 0x5D3998, the
//!   floats FUN_005D8938) align the position to 4 first; the 20-byte cruise start data (FUN_005D7638) too;
//! - 2-byte values (FUN_005D2208 / FUN_005D8710) align to 2; the 3-byte opponent config (FUN_005D8D48) too;
//! - bytes (FUN_005D3378 / 0x5D3C20 / 0x5D08D8 / 0x5D8C70) are packed;
//! - strings (FUN_00590D60) are copied with their terminator, unaligned.
//!
//! The alignment is of the absolute address; the block starts 4-aligned in the file buffer (0x1292C), so it is the
//! stream position's. The 12-byte header (FUN_005909A0): `XJ97`, version 1, the flag byte (0), a u16 (0) and a u32
//! that FUN_005909F0 patches to the bytes written, header included.
//!
//! The engine's career writers (`CareerRoot::save` and the objects it calls) give the same sequence as labelled
//! [`Field`]s; [`encode`] writes them with the sizes below and [`Reader`] decodes a stream lazily, as the loaders ask
//! for each label (`Fields::from_stream`).

use crate::taskmgr::{Field, Fields};
use anyhow::{bail, Result};

/// The stream's fixed header: magic, version.
const MAGIC: &[u8; 4] = b"XJ97";
/// The career block's size in the file (FUN_004BFA38's limit).
#[allow(dead_code)] // the PS2 file writer (X-21) and the card import (S-02) are not wired yet
pub const BLOCK: usize = 25_000;

/// How a field is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    U8,
    U16,
    U32,
    F32,
    Str,
    /// A fixed block: its length and alignment.
    Raw(usize, usize),
}

/// The value type the engine's loaders expect for a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Int,
    Bool,
    Float,
    Str,
    Bytes,
}

/// Where a label is: the hookman entries (FUN_004D7A80 / FUN_004D7BE8, written between `NumOpenHookmen` and
/// `NumLongTermHookmanInfos`) store `City` as a u32 (FUN_005D75E8) and `HookmanIdx` as a u16 (FUN_005D87D8), where
/// the race records (FUN_004C9A98, FUN_004C9788) store them as bytes (FUN_005D3CD0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Context {
    hookmen: bool,
}

impl Context {
    fn see(&mut self, label: &str) {
        match label {
            "NumOpenHookmen" => self.hookmen = true,
            "NumLongTermHookmanInfos" => self.hookmen = false,
            _ => {}
        }
    }
}

/// A label's writer (traced from every call of the typed writers, savegame.md).
fn kind(label: &str, cx: Context) -> Option<(Kind, Shape)> {
    use Kind::*;
    use Shape::*;
    Some(match label {
        "City" if cx.hookmen => (U32, Int),
        "HookmanIdx" if cx.hookmen => (U16, Int),
        // FUN_004C7318, FUN_004D0D00, FUN_004C29B0, FUN_004C1458, FUN_004D2870, FUN_004AD1F0, FUN_004AB738,
        // FUN_004BF350 / FUN_004BED50, FUN_004CA2E0.
        "CurrentCareerCity" | "CurrentStrictlyCareerCity" | "NumOpenRaces" | "NumPutAsideRaces" | "NumHistoricRaces"
        | "NumPreviousRacesCareer" | "NumPreviousRacesTokyo" | "NumLongTermRaceInfos" | "NumOpenHookmen" | "NumLongTermHookmanInfos"
        | "NumFillerRacesWon" | "Seed" | "Money" | "NumberOfTournamentsBeaten" | "NumStats" | "eId" | "v" | "Collects" | "NumCarConfigNames"
        | "NumRetiredTasks" | "NumRunningTasks" | "NumCities" | "NumCarClasses" | "LastPlayerVehicle" | "TimeOfDay" | "Weather"
        | "NumOpponentConfigs" | "NumRaces" | "PosInMovieRaceSequence" => (U32, Int),
        "" | "NumberOfWonRaces" | "NumberOfSkippedRaces" | "UniqueRaceIdCounter" | "sId" | "UniqueId" | "RaceIdx" => (U16, Int),
        "CurrentCareerOrder" | "t" | "a" | "NumRacesBeaten" | "NumRacesOpen" | "COLastRace" | "LastPlayerPerformanceModValue" | "TODTimeSpend"
        | "TODTimeAllocated" | "City" | "HookmanIdx" | "SideQuestIdx" | "Flags" | "CareerOrder" | "NumOpponents" | "PurposeType"
        | "ReactivationPriority" | "MinWonRaces" | "NumRacesCompleted" => (U8, Int),
        "Beaten" | "AnnounceRace" | "AutoXTutorialPlayed" | "TournamentTutorialPlayed" | "AdvanceTriggered" | "IsDifficultySetupAdjusted"
        | "OpponentConfigsSet" | "WasItWon" | "HasBeenAnnounced" | "AlreadyWon" | "GarageRequested" | "HasFlowCtrl" => (U8, Bool),
        "TargetRetryScore" | "RetryScore" | "Difficulty" | "DefaultDifficulty" | "PrizeMoney" | "RelativeDifficulty" | "LastValidDifficulty" => {
            (F32, Float)
        }
        "CarConfig" | "CruiseRaceName" | "TaskTypeName" | "TaskName" | "FlowCtrlType" | "FlowCtrlName" | "Type" | "Name" => (Kind::Str, Shape::Str),
        "CruiseStartData" => (Raw(0x14, 4), Bytes),
        "OpponentConfig" => (Raw(3, 2), Bytes),
        _ => return None,
    })
}

fn align(n: usize, a: usize) -> usize {
    n.div_ceil(a) * a
}

/// The fields as the career block's stream (FUN_004BFA38): header, then each field by its writer.
#[allow(dead_code)] // the PS2 file writer (X-21) is not wired yet
pub fn encode(f: &Fields) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(4096);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&[1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    let mut cx = Context::default();
    for (label, v) in &f.items {
        let Some((k, _)) = kind(label, cx) else { bail!("career stream: no writer for {label:?}") };
        let pad = |out: &mut Vec<u8>, a: usize| out.resize(align(out.len(), a), 0);
        let int = || match v {
            Field::Int(i) => Ok(*i as u32),
            Field::Bool(b) => Ok(*b as u32),
            _ => bail!("career stream: {label:?} is {v:?}, not an integer"),
        };
        match k {
            Kind::U8 => out.push(int()? as u8),
            Kind::U16 => {
                pad(&mut out, 2);
                out.extend_from_slice(&(int()? as u16).to_le_bytes());
            }
            Kind::U32 => {
                pad(&mut out, 4);
                out.extend_from_slice(&int()?.to_le_bytes());
            }
            Kind::F32 => {
                let Field::Float(x) = v else { bail!("career stream: {label:?} is {v:?}, not a float") };
                pad(&mut out, 4);
                out.extend_from_slice(&x.to_le_bytes());
            }
            Kind::Str => {
                let Field::Str(s) = v else { bail!("career stream: {label:?} is {v:?}, not a string") };
                out.extend(s.bytes().filter(|&b| b != 0));
                out.push(0);
            }
            Kind::Raw(n, a) => {
                let Field::Bytes(b) = v else { bail!("career stream: {label:?} is {v:?}, not bytes") };
                pad(&mut out, a);
                let mut b = b.clone();
                b.resize(n, 0);
                out.extend_from_slice(&b);
            }
        }
        cx.see(label);
    }
    let n = out.len() as u32;
    out[8..12].copy_from_slice(&n.to_le_bytes());
    if out.len() > BLOCK {
        bail!("career stream: {} bytes, over the block's {BLOCK}", out.len());
    }
    Ok(out)
}

/// A career stream read as the loaders ask for its fields (FUN_004BF990's readers mirror the writers).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reader {
    data: Vec<u8>,
    pos: usize,
    cx: Context,
}

impl Reader {
    /// Checks the header and keeps the bytes it covers.
    pub fn new(data: &[u8]) -> Result<Reader> {
        if data.len() < 12 || &data[..4] != MAGIC {
            bail!("career stream: no XJ97 header");
        }
        if data[4] != 1 {
            bail!("career stream: version {}", data[4]);
        }
        let n = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
        if n < 12 || n > data.len() {
            bail!("career stream: length {n} of {} bytes", data.len());
        }
        Ok(Reader { data: data[..n].to_vec(), pos: 12, cx: Context::default() })
    }

    fn take(&mut self, n: usize, a: usize) -> Option<&[u8]> {
        let at = align(self.pos, a);
        let s = self.data.get(at..at + n)?;
        self.pos = at + n;
        Some(s)
    }

    /// The next field, read as `label`'s writer wrote it; None at the end or for a label with no writer.
    pub fn next(&mut self, label: &str) -> Option<Field> {
        let (k, shape) = kind(label, self.cx)?;
        let v = match k {
            Kind::U8 => self.take(1, 1)?[0] as u32,
            Kind::U16 => u16::from_le_bytes(self.take(2, 2)?.try_into().ok()?) as u32,
            Kind::U32 | Kind::F32 => u32::from_le_bytes(self.take(4, 4)?.try_into().ok()?),
            Kind::Str => {
                let rest = self.data.get(self.pos..)?;
                let end = rest.iter().position(|&b| b == 0)?;
                let s: String = rest[..end].iter().map(|&b| b as char).collect();
                self.pos += end + 1;
                self.cx.see(label);
                return Some(Field::Str(s));
            }
            Kind::Raw(n, a) => {
                let b = self.take(n, a)?.to_vec();
                self.cx.see(label);
                return Some(Field::Bytes(b));
            }
        };
        self.cx.see(label);
        Some(match shape {
            Shape::Bool => Field::Bool(v != 0),
            Shape::Float => Field::Float(f32::from_bits(v)),
            _ => Field::Int(v as i32),
        })
    }

    /// Whether every byte the header counts was read.
    pub fn done(&self) -> bool {
        self.pos == self.data.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_alignment_follow_the_writers() {
        let mut f = Fields::default();
        f.put("CurrentCareerCity", Field::Int(2));
        f.put("Beaten", Field::Bool(true));
        f.put("NumberOfWonRaces", Field::Int(7));
        f.put("CarConfig", Field::Str("vp_a".into()));
        f.put("Money", Field::Int(5000));
        f.put("OpponentConfig", Field::Bytes(vec![1, 2, 3]));
        f.put("RetryScore", Field::Float(1.5));
        let b = encode(&f).unwrap();
        // 12 header; u32 @12; u8 @16; u16 @18; "vp_a\0" @20..25; u32 @28; 3 bytes @32; f32 @36.
        assert_eq!(&b[..8], b"XJ97\x01\x00\x00\x00");
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), 40);
        assert_eq!(b[12..16], 2u32.to_le_bytes());
        assert_eq!(b[16], 1);
        assert_eq!(b[18..20], 7u16.to_le_bytes());
        assert_eq!(&b[20..25], b"vp_a\0");
        assert_eq!(b[28..32], 5000u32.to_le_bytes());
        assert_eq!(b[32..35], [1, 2, 3]);
        assert_eq!(b[36..40], 1.5f32.to_le_bytes());
        let mut r = Reader::new(&b).unwrap();
        for (k, v) in &f.items {
            assert_eq!(r.next(k).as_ref(), Some(v), "{k}");
        }
        assert!(r.done());
    }

    #[test]
    fn hookmen_store_city_and_index_wider() {
        let mut f = Fields::default();
        f.put("City", Field::Int(1));
        f.put("HookmanIdx", Field::Int(3));
        f.put("NumOpenHookmen", Field::Int(1));
        f.put("City", Field::Int(1));
        f.put("HookmanIdx", Field::Int(3));
        f.put("NumLongTermHookmanInfos", Field::Int(0));
        f.put("City", Field::Int(1));
        let b = encode(&f).unwrap();
        // u8 @12, u8 @13; u32 @16; u32 @20, u16 @24; u32 @28; u8 @32.
        assert_eq!(b.len(), 33);
        assert_eq!(b[20..24], 1u32.to_le_bytes());
        assert_eq!(b[24..26], 3u16.to_le_bytes());
    }
}

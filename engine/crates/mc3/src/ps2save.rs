//! The PS2 memory card's career file (`/<dir>/<dir>`, savegame.md "The career file layout"): what SaveCareerData's
//! state 0x68 (FUN_001B0140, 0x1B035C..0x1B03B8) builds in the manager's buffer at +0x10 and writes whole.
#![allow(dead_code, reason = "the card writer has no options structure to fill yet (X-21)")]

use anyhow::{bail, Result};

/// The file: 0x18AD4 = 101,076 bytes.
pub const FILE_SIZE: usize = 0x18AD4;
/// The options structure 0x6E0398 copied at +4 (FUN_004BC1B8).
pub const OPTIONS_SIZE: usize = 0x12924;
const PERCENT: usize = 0x12928;
const CITY: usize = 0x12929;
const CAREER: usize = 0x1292C;

/// FUN_001B1980: 0x12C4D | ((Σ of the first four city records' +0x14, the `.loc` race counts) mod 256) << 18. The mod
/// is the signed `n − (n / 256) · 256` of the code; the counts are never negative.
pub fn stamp(race_counts: [usize; 4]) -> u32 {
    let n = race_counts.iter().sum::<usize>() as i32;
    0x12C4D | ((n % 256) as u32) << 18
}

/// The file around an options structure and an encoded career stream (`careerstream::encode`, at most 25,000
/// bytes): the stamp, the options, the overall percentage (career +0x60 truncated to an int, its low byte), the
/// current career city (knowledge base +0x50, its low byte) and the stream. Bytes the game does not write (+0x1292A /
/// +0x1292B and the career block past the stream keep the buffer's earlier contents) are zero here.
pub fn career_file(stamp: u32, options: &[u8], percent: f32, city: i32, stream: &[u8]) -> Result<Vec<u8>> {
    if options.len() != OPTIONS_SIZE {
        bail!("options are {} bytes, expected {OPTIONS_SIZE:#x}", options.len());
    }
    if stream.len() > crate::careerstream::BLOCK {
        bail!("career stream is {} bytes, the block holds {}", stream.len(), crate::careerstream::BLOCK);
    }
    let mut f = vec![0u8; FILE_SIZE];
    f[..4].copy_from_slice(&stamp.to_le_bytes());
    f[4..4 + OPTIONS_SIZE].copy_from_slice(options);
    f[PERCENT] = percent as i32 as u8; // cvt.w.s truncates toward zero
    f[CITY] = city as u8;
    f[CAREER..CAREER + stream.len()].copy_from_slice(stream);
    Ok(f)
}

/// What the options reset reads from the running game.
pub struct OptionsEnv<'a> {
    /// The vehicle list DAT_006E0170 (`vehicle.lst` order, `vp_` names).
    pub vehicles: &'a [String],
    /// `tune/vehicle/customdata/<vp>.carcfg`, when it exists.
    pub carcfg: &'a dyn Fn(&str) -> Option<mc3_assets::tune::Tune>,
    /// The first `.maps` list entry's map (DAT_00619D58 entry 0), copied to both players.
    pub map: crate::controlmap::Bindings,
    /// A string-table text (`HK_*` taunts), None without a table (the taunts are then `"0"`..`"9"`).
    pub text: &'a dyn Fn(&str) -> Option<String>,
    /// DAT_00619AF4, DAT_00619AF8 (the language, also options +0x560 when DAT_0061C4A4) and DAT_0061C4A4.
    pub af4: i32,
    pub language: i32,
    pub c4a4: bool,
    /// The shared `rand` seed DAT_006D5558 (each configuration draws eight for its plate).
    pub seed: i32,
}

/// The taunts at +0x363 (ten 0x28-byte strings).
const TAUNTS: [&str; 10] = [
    "HK_Race_Again",
    "HK_I_Host_Next",
    "HK_Nice_Race",
    "HK_I_Win",
    "HK_Try_To_Keep_Up",
    "HK_Lets_Do_SD",
    "HK_Lets_Do_Detroit",
    "HK_Lets_Do_Atlanta",
    "HK_Lets_Use_Powerups",
    "HK_Know_Any_Cheats",
];

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// FUN_004BB5F8(options, 1), the new profile at boot (0x1A0F6C) on a zeroed structure: FUN_004BC790 (the option
/// values), FUN_004BD148 (the garage), FUN_004BD0A8 (the control maps). savegame.md "The options reset".
pub fn default_options(env: &OptionsEnv) -> Vec<u8> {
    let mut o = vec![0u8; OPTIONS_SIZE];
    // FUN_004BD0A8: both players take the first map.
    for p in 0..2 {
        for (i, &(dvc, key)) in env.map.iter().enumerate() {
            put_u32(&mut o, p * 0x140 + i * 8, dvc as u32);
            put_u32(&mut o, p * 0x140 + i * 8 + 4, key as u32);
        }
    }
    // FUN_004BC790: nine words per player at +0x280 + 4p, stride 8.
    let last = (env.af4 != 0 && env.language != 0 && env.af4 != 1) as u32;
    for p in 0..2 {
        for (k, v) in [1, 1, 1, 2, 1, 2, 0, 1, last].into_iter().enumerate() {
            put_u32(&mut o, 0x280 + 4 * p + 8 * k, v);
        }
    }
    put_u32(&mut o, 0x2C8, 0);
    o[0x2CC..0x2D0].copy_from_slice(&1.049f32.to_le_bytes());
    let lang = if env.c4a4 { env.language } else { 0 };
    o[0x2D2..0x2D4].copy_from_slice(&((env.c4a4 && env.language != 0) as u16).to_le_bytes());
    put_u32(&mut o, 0x560, lang as u32);
    // FUN_004BD288 rounds each volume to a tenth: 0.8, 1, 1, 0.6.
    for (k, v) in [8.0f32, 10.0, 10.0, 6.0].into_iter().enumerate() {
        o[0x2D4 + 4 * k..0x2D8 + 4 * k].copy_from_slice(&(v * 0.1f32).to_le_bytes());
    }
    for (i, id) in TAUNTS.iter().enumerate() {
        let s = match (env.text)(id) {
            // The wide text keeps each character's low byte.
            Some(t) => t.chars().map(|c| (c as u32 & 0xFF) as u8).collect::<Vec<u8>>(),
            None => i.to_string().into_bytes(),
        };
        let n = s.len().min(0x27);
        o[0x363 + i * 0x28..0x363 + i * 0x28 + n].copy_from_slice(&s[..n]);
    }
    // FUN_004BD148: per vehicle a default configuration; the first 30 are the garage slots (`blank`), then the
    // vehicle's own (TypeName and profile name the vehicle, its `.carcfg` read on top); its record +4 = 0.
    let mut seed = env.seed;
    for (i, v) in env.vehicles.iter().enumerate().take(69) {
        let mut c = crate::carconfig::default_config(&mut seed);
        if i < 30 {
            crate::carconfig::set_names(&mut c, "blank", "blank");
            o[0x568 + i * 0x104..0x568 + (i + 1) * 0x104].copy_from_slice(&c);
        }
        crate::carconfig::set_names(&mut c, v, "blank");
        if let Some(t) = (env.carcfg)(v) {
            crate::carconfig::apply_carcfg(&mut c, &t);
        }
        let ty = read_str(&c[0xDF..0xF5]);
        crate::carconfig::set_names(&mut c, &ty, v);
        o[0x23E0 + i * 0x104..0x23E0 + (i + 1) * 0x104].copy_from_slice(&c);
    }
    o
}

fn read_str(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned()
}

/// The loader's check (FUN_001B07C0): the stamp must equal the current one; then the parts back.
pub fn read_career_file(f: &[u8], stamp: u32) -> Result<(&[u8], &[u8])> {
    if f.len() != FILE_SIZE {
        bail!("career file is {} bytes, expected {FILE_SIZE}", f.len());
    }
    let got = u32::from_le_bytes(f[..4].try_into().unwrap());
    if got != stamp {
        bail!("save stamp {got:#x} does not match the city data's {stamp:#x} (error −10)");
    }
    Ok((&f[4..4 + OPTIONS_SIZE], &f[CAREER..CAREER + crate::careerstream::BLOCK]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_places_its_parts() {
        let s = stamp([100, 120, 90, 50]);
        assert_eq!(s, 0x12C4D | (360 % 256) << 18);
        let opts = vec![7u8; OPTIONS_SIZE];
        let f = career_file(s, &opts, 42.9, 2, b"XJ97").unwrap();
        assert_eq!(f.len(), 101_076);
        assert_eq!(&f[..4], &s.to_le_bytes());
        assert_eq!(f[4], 7);
        assert_eq!(f[0x12927], 7);
        assert_eq!((f[0x12928], f[0x12929]), (42, 2));
        assert_eq!(&f[0x1292C..0x12930], b"XJ97");
        let (o, c) = read_career_file(&f, s).unwrap();
        assert_eq!(o, &opts[..]);
        assert_eq!(&c[..4], b"XJ97");
        assert!(read_career_file(&f, s ^ 1 << 18).is_err());
    }

    #[test]
    fn a_new_profile() {
        let vehicles: Vec<String> = (0..69).map(|i| format!("vp_car_{i}")).collect();
        let cfg = |v: &str| (v == "vp_car_40").then(|| mc3_assets::tune::Tune::parse("type: a
CarCfg {
 RimMdlIdx 7
}
"));
        let text = |id: &str| (id == "HK_I_Win").then(|| "I win!".to_owned());
        let mut map = [(0, 0); 40];
        map[2] = (6, 0x40);
        let env = OptionsEnv { vehicles: &vehicles, carcfg: &cfg, map, text: &text, af4: 0, language: 0, c4a4: false, seed: 1 };
        let o = default_options(&env);
        assert_eq!(&o[16..24], &[6, 0, 0, 0, 0x40, 0, 0, 0]);
        assert_eq!(&o[0x140 + 16..0x140 + 24], &[6, 0, 0, 0, 0x40, 0, 0, 0]);
        assert_eq!(&o[0x288..0x28C], &1u32.to_le_bytes());
        assert_eq!(&o[0x298..0x29C], &2u32.to_le_bytes());
        assert_eq!(f32::from_le_bytes(o[0x2D4..0x2D8].try_into().unwrap()), 0.8);
        assert_eq!(&o[0x363..0x365], b"0 ");
        assert_eq!(&o[0x363 + 3 * 0x28..0x363 + 3 * 0x28 + 7], b"I win! ");
        assert_eq!(&o[0x568 + 0xDF..0x568 + 0xE5], b"blank ");
        let r = 0x23E0 + 40 * 0x104;
        assert_eq!(&o[r + 0xDF..r + 0xEA], b"vp_car_40  ");
        assert_eq!(&o[r + 0xF5..r + 0xFF], b"vp_car_40 ");
        assert_eq!(o[r + 0x1C], 7);
        assert!(o[0x845C..].iter().all(|&b| b == 0));
    }
}

//! The PS2 memory card's career file (`/<dir>/<dir>`, savegame.md "The career file layout"): what SaveCareerData's
//! state 0x68 (FUN_001B0140, 0x1B035C..0x1B03B8) builds in the manager's buffer at +0x10 and writes whole.
#![allow(dead_code, reason = "the card writer has no options structure to fill yet (X-21)")]

use anyhow::{bail, Result};
use crate::garage::Performance;

/// The file: 0x18AD4 = 101,076 bytes.
pub const FILE_SIZE: usize = 0x18AD4;
/// The options structure 0x6E0398 copied at +4 (FUN_004BC1B8).
pub const OPTIONS_SIZE: usize = 0x12924;
const PERCENT: usize = 0x12928;
const CITY: usize = 0x12929;
const CAREER: usize = 0x1292C;
/// The vehicle-list entries the configurations (+0x23E0) and car records (+0x845C) have room for.
pub const VEHICLES: usize = 94;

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

/// The reset's ten strings: each text's characters cut to their low byte, at most 0x27 of them; the index without one.
pub fn taunts(text: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    TAUNTS
        .iter()
        .enumerate()
        .map(|(i, id)| text(id).map_or_else(|| i.to_string(), |t| t.chars().take(0x27).map(|c| c as u32 as u8 as char).collect()))
        .collect()
}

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
    for (i, s) in taunts(env.text).iter().enumerate() {
        for (k, c) in s.chars().enumerate() {
            o[0x363 + i * 0x28 + k] = c as u8;
        }
    }
    // FUN_004BD148: per vehicle a default configuration; the first 30 are the garage slots (`blank`), then the
    // vehicle's own (TypeName and profile name the vehicle, its `.carcfg` read on top); its record +4 = 0.
    let mut seed = env.seed;
    for (i, v) in env.vehicles.iter().enumerate().take(VEHICLES) {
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

/// The profile name (options +0x2E8, 8 characters and a terminator) and the nickname (+0x4F4, a wide string of up to
/// 20 characters).
pub fn put_profile(o: &mut [u8], profile: &str, nickname: &str) {
    o[0x2E8..0x2F1].fill(0);
    for (i, c) in profile.bytes().take(8).enumerate() {
        o[0x2E8 + i] = c;
    }
    o[0x4F4..0x51E].fill(0);
    for (i, c) in nickname.encode_utf16().take(20).enumerate() {
        o[0x4F4 + 2 * i..0x4F6 + 2 * i].copy_from_slice(&c.to_le_bytes());
    }
}

/// The garage slots (+0x568, count +0x564, current +0x565): a stock car's slot is its vehicle's configuration (+0x23E0,
/// as the dealership copies the shown one), a reward's a new configuration with its `.carcfg` read on top (FUN_0032EE98);
/// each has +0xDE = 1 (the only slot writers, the purchase FUN_00333D28 / FUN_00334E80 and the reward, set it) and takes
/// the slot's name (FUN_004AF750). `slots`: (vehicle index, the reward's carcfg, name, installed performance).
pub fn put_garage(o: &mut [u8], slots: &[(Option<usize>, Option<mc3_assets::tune::Tune>, String, Option<Performance>)], current: u8, seed: &mut i32) {
    let n = slots.len().min(30);
    for (k, (vehicle, cfg, name, performance)) in slots.iter().take(30).enumerate() {
        let mut c = match (cfg, vehicle) {
            (Some(t), _) => {
                let mut c = crate::carconfig::default_config(seed);
                crate::carconfig::apply_carcfg(&mut c, t);
                c
            }
            (None, Some(i)) => o[0x23E0 + i * 0x104..0x23E0 + (i + 1) * 0x104].try_into().unwrap(),
            (None, None) => crate::carconfig::default_config(seed),
        };
        // FUN_004AE470, FUN_00327B28 and FUN_004ADD60: installed levels, the whole change
        // word (including non-performance bits) and signed rating belong to this copy of the car.
        // A legacy PC slot without an override keeps its stock or reward configuration.
        if let Some(perf) = performance {
            c[0x52..0x61].copy_from_slice(&perf.parts);
            c[0xD8..0xDC].copy_from_slice(&perf.changed_bits.to_le_bytes());
            c[0xDC] = perf.rating as u8;
        }
        c[0xDE] = 1;
        let ty = read_str(&c[0xDF..0xF5]);
        crate::carconfig::set_names(&mut c, &ty, name);
        o[0x568 + k * 0x104..0x568 + (k + 1) * 0x104].copy_from_slice(&c);
    }
    o[0x564] = n as u8;
    o[0x565] = current;
}

/// A vehicle's car record (+0x845C + vehicle · 0x1BC).
pub fn put_car_record(o: &mut [u8], vehicle: usize, r: &crate::garage::CarRecord) {
    if vehicle < VEHICLES {
        o[0x845C + vehicle * 0x1BC..0x845C + (vehicle + 1) * 0x1BC].copy_from_slice(&r.to_bytes());
    }
}

/// What an options structure says of the profile: (profile, nickname, garage slots (TypeName, profile name, installed performance), current
/// slot, car records by vehicle index).
pub struct ProfileParts {
    pub profile: String,
    pub nickname: String,
    pub slots: Vec<(String, String, Performance)>,
    pub current: u8,
    pub cars: Vec<(usize, crate::garage::CarRecord)>,
}

/// The inverse of `put_profile` / `put_garage` / `put_car_record`.
pub fn read_profile(o: &[u8]) -> ProfileParts {
    let nick: Vec<u16> = (0..20).map(|i| u16::from_le_bytes([o[0x4F4 + 2 * i], o[0x4F5 + 2 * i]])).take_while(|&c| c != 0).collect();
    let n = (o[0x564] as usize).min(30);
    let slots = (0..n)
        .map(|k| {
            let c = &o[0x568 + k * 0x104..0x568 + (k + 1) * 0x104];
            let perf = Performance {
                parts: c[0x52..0x61].try_into().unwrap(),
                changed_bits: u32::from_le_bytes(c[0xD8..0xDC].try_into().unwrap()),
                rating: c[0xDC] as i8,
            };
            (read_str(&c[0xDF..0xF5]), read_str(&c[0xF5..0x102]), perf)
        })
        .collect();
    let cars = (0..VEHICLES)
        .filter_map(|i| {
            let b: &[u8; crate::garage::RECORD_SIZE] = o[0x845C + i * 0x1BC..0x845C + (i + 1) * 0x1BC].try_into().unwrap();
            let r = crate::garage::CarRecord::from_bytes(b);
            (r != crate::garage::CarRecord::default()).then_some((i, r))
        })
        .collect();
    ProfileParts { profile: read_str(&o[0x2E8..0x2F1]), nickname: String::from_utf16_lossy(&nick), slots, current: o[0x565], cars }
}

fn read_str(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned()
}

/// FUN_00237C28: printable ASCII widened to full-width Shift-JIS (big-endian pairs): digits 0x824F + c − '0', capitals
/// 0x8260 + c − 'A', small letters 0x8281 + c − 'a', the rest from the table 0x615A60. Other bytes are an error in the
/// game (FUN_0042F9E8); they are dropped here.
fn widen(s: &[u8]) -> Vec<u8> {
    const PUNCT: [u16; 33] = [
        0x8140, 0x8149, 0x8168, 0x8194, 0x8190, 0x8193, 0x8195, 0x8166, 0x8169, 0x816A, 0x8196, 0x817B, 0x8143, 0x817C, 0x8144,
        0x815E, 0x8146, 0x8147, 0x8171, 0x8181, 0x8172, 0x8148, 0x8197, 0x816D, 0x818F, 0x816E, 0x814F, 0x8151, 0x8165, 0x816F,
        0x8162, 0x8170, 0x8150,
    ];
    let mut out = Vec::new();
    for &c in s {
        let w = match c {
            0x20..=0x2F => PUNCT[(c - 0x20) as usize],
            b'0'..=b'9' => 0x824F + (c - b'0') as u16,
            0x3A..=0x40 => PUNCT[(c - 0x2A) as usize],
            b'A'..=b'Z' => 0x8260 + (c - b'A') as u16,
            0x5B..=0x60 => PUNCT[(c - 0x44) as usize],
            b'a'..=b'z' => 0x8281 + (c - b'a') as u16,
            0x7B..=0x7E => PUNCT[(c - 0x5E) as usize],
            _ => continue,
        };
        out.extend_from_slice(&w.to_be_bytes());
    }
    out
}

/// `icon.sys` (964 bytes) as the save writes it (psx2icon.md): the template of FUN_002356C0 / FUN_001AE1C8 with the
/// title `MC3 Remix %d%%\n%s`
/// (FUN_001B1400: the overall percentage as an int and the profile name, in 0x22 bytes)
/// split at the line break and widened (FUN_00235E80), and the three icons `iconview.ico`.
pub fn icon_sys(percent: f32, profile: &str) -> Vec<u8> {
    let mut b = vec![0u8; 0x3C4];
    b[..4].copy_from_slice(b"PS2D");
    let f = |bits: u32| f32::from_bits(bits);
    let put = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut b, 0x0C, (f(0x3F666666) * 128.0) as i32 as u32);
    let corners = [(0x3E20A0B2, 0x3E38B8AE), (0x3E949492, 0x3EAAAA9F), (0x3DB0B0F2, 0x3DC8C8AC), (0x3E20A0B2, 0x3E38B8AE)];
    for (k, (g, bl)) in corners.into_iter().enumerate() {
        put(&mut b, 0x10 + 16 * k + 4, (f(g) * 255.0) as i32 as u32);
        put(&mut b, 0x10 + 16 * k + 8, (f(bl) * 255.0) as i32 as u32);
    }
    let dirs = [[0xBF266666, 0x3EB33333, 0x3F2B851F], [0x3EB33333, 0x3F1C28F6, 0x3F35C28F], [0x3DCCCCCD, 0x3DCCCCCD, 0x3F7AE148]];
    for (k, d) in dirs.iter().enumerate() {
        for (j, &v) in d.iter().enumerate() {
            put(&mut b, 0x50 + 16 * k + 4 * j, v);
        }
    }
    for j in 0..3 {
        put(&mut b, 0x80 + 32 + 4 * j, 0x3ECCCCCD);
        put(&mut b, 0xB0 + 4 * j, 0x3DCCCCCD);
    }
    let mut title = format!("MC3 Remix {}%\n{}", percent as i32, profile).into_bytes();
    title.truncate(0x21);
    let (first, second) = match title.iter().position(|&c| c == b'\n') {
        Some(i) => (title[..i].to_vec(), Some(title[i + 1..].to_vec())),
        None => (title.clone(), None),
    };
    let w = widen(&first);
    let w = &w[..w.len().min(0x44)];
    b[0xC0..0xC0 + w.len()].copy_from_slice(w);
    let brk = match second {
        Some(s) => {
            let brk = 2 * first.len();
            let w2 = widen(&s);
            let n = w2.len().min(0x44 - brk.min(0x44));
            b[0xC0 + brk..0xC0 + brk + n].copy_from_slice(&w2[..n]);
            brk
        }
        None => 0x20,
    };
    b[6..8].copy_from_slice(&(brk as u16).to_le_bytes());
    for k in 0..3 {
        let n = b"iconview.ico";
        b[0x104 + 0x40 * k..0x104 + 0x40 * k + n.len()].copy_from_slice(n);
    }
    b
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
    fn profile_parts_round_trip() {
        let vehicles: Vec<String> = (0..94).map(|i| format!("vp_car_{i}")).collect();
        let no_cfg = |_: &str| None;
        let no_text = |_: &str| None;
        let env = OptionsEnv { vehicles: &vehicles, carcfg: &no_cfg, map: [(0, 0); 40], text: &no_text, af4: 2, language: 0, c4a4: false, seed: 1 };
        let mut o = default_options(&env);
        put_profile(&mut o, "KID", "Kiddo");
        let mut seed = 1;
        put_garage(&mut o, &[(Some(3), None, "Mine".into(), None), (Some(7), None, "Two".into(), None)], 1, &mut seed);
        let r = crate::garage::CarRecord { spent: 500, perf_owned: 6, ..Default::default() };
        put_car_record(&mut o, 7, &r);
        assert!((0..2).all(|k| o[0x568 + k * 0x104 + 0xDE] == 1));
        let p = read_profile(&o);
        assert_eq!((p.profile.as_str(), p.nickname.as_str(), p.current), ("KID", "Kiddo", 1));
        assert_eq!(p.slots.iter().map(|(car, name, _)| (car.as_str(), name.as_str())).collect::<Vec<_>>(), [("vp_car_3", "Mine"), ("vp_car_7", "Two")]);
        assert_eq!(p.cars, vec![(7, r)]);
    }

    #[test]
    fn installed_levels_belong_to_slots_even_for_the_same_vehicle() {
        let mut o = vec![0; OPTIONS_SIZE];
        let base = &mut o[0x23E0..0x23E0 + 0x104];
        base.fill(0xAB);
        base[0x52..0x61].fill(1);
        crate::carconfig::set_names(base.try_into().unwrap(), "vp_test", "Stock");
        let perf = Performance { parts: [3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1], changed_bits: 0x8020_4001, rating: -1 };
        let mut seed = 1;
        put_garage(&mut o, &[(Some(0), None, "One".into(), None), (Some(0), None, "Two".into(), Some(perf))], 1, &mut seed);
        let c = &o[0x568 + 0x104..0x568 + 2 * 0x104];
        assert_eq!(&c[0x52..0x61], &perf.parts);
        assert_eq!(&c[0xD8..0xDD], &[1, 0x40, 0x20, 0x80, 0xFF]);
        assert_eq!((c[0x51], c[0x61], c[0xD7], c[0xDD], c[0xDE]), (0xAB, 0xAB, 0xAB, 0xAB, 1));
        let p = read_profile(&o);
        assert_eq!(p.slots[0].0, p.slots[1].0);
        assert_eq!(p.slots[0].2.parts, [1; 15]);
        assert_eq!(p.slots[0].2.changed_bits, 0xABAB_ABAB);
        assert_eq!(p.slots[1].2, perf);
        assert_eq!(o[0x23E0 + 0x52], 1);
    }

    #[test]
    fn icon_sys_title() {
        let b = icon_sys(42.7, "TESTER");
        assert_eq!(b.len(), 964);
        assert_eq!(&b[..4], b"PS2D");
        assert_eq!(u16::from_le_bytes([b[6], b[7]]), 2 * "MC3 Remix 42%".len() as u16);
        assert_eq!(&b[0xC0..0xC4], &[0x82, 0x6C, 0x82, 0x62]);
        assert_eq!(&b[0xC0 + 26..0xC0 + 28], &[0x82, 0x73]);
        assert_eq!(&b[0x104..0x110], b"iconview.ico");
        assert_eq!(u32::from_le_bytes(b[0x0C..0x10].try_into().unwrap()), 115);
    }

    #[test]
    fn a_new_profile() {
        let vehicles: Vec<String> = (0..94).map(|i| format!("vp_car_{i}")).collect();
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
        assert_eq!(&o[0x363..0x365], b"0\0");
        assert_eq!(&o[0x363 + 3 * 0x28..0x363 + 3 * 0x28 + 7], b"I win!\0");
        assert_eq!(&o[0x568 + 0xDF..0x568 + 0xE5], b"blank\0");
        let r = 0x23E0 + 40 * 0x104;
        assert_eq!(&o[r + 0xDF..r + 0xEA], b"vp_car_40\0\0");
        assert_eq!(&o[r + 0xF5..r + 0xFF], b"vp_car_40\0");
        assert_eq!(o[r + 0x1C], 7);
        assert!(o[0x845C..].iter().all(|&b| b == 0));
    }
}

// FUN_004AF280 config fields. The PS2 ownership lists are separate from mesh indices.
const BODY_FIELDS: [usize; 4] = [0x20, 0x21, 0x22, 0x24];

const STYLE_FIELDS: [usize; 2] = [0x25, 0x2c];
// Body::COMPONENT_KEYS order, matching carconfig::FIELDS.
const CUSTOM_FIELDS: [usize; 6] = [0xbb, 0xc1, 0xc7, 0xcd, 0xc4, 0xd0];
const COLOR_FIELDS: [usize; 6] = [0xa6, 0xa8, 0xaa, 0xa4, 0xa9, 0xab];
// Body::CHROME_KEYS order: (index, wheel).
const CHROME_FIELDS: [(usize, usize); 2] = [(0xa5, 0xb8), (0xa7, 0xbe)];

pub fn put_body(options: &mut [u8], slot: usize, body: crate::garage::Body) {
    let start = 0x568 + slot * crate::carconfig::SIZE;
    let cfg = &mut options[start..start + crate::carconfig::SIZE];
    if let Some(fit) = body.fitment {
        for (out, bits) in cfg[8..16].chunks_exact_mut(4).zip(fit.camber_bits) {
            out.copy_from_slice(&bits.to_le_bytes());
        }
        cfg[0x10..0x1a].copy_from_slice(&fit.dimensions);
        cfg[0x1c..0x20].copy_from_slice(&fit.models);
        for ((_, offset), value) in crate::garage::Fitment::ACCESSORIES.into_iter().zip(fit.accessories) {
            cfg[offset] = value;
        }
    }
    for (field, value) in BODY_FIELDS.into_iter().zip(body.selected).chain(STYLE_FIELDS.into_iter().zip(body.style)) {
        if let Some(index) = value.filter(|i| *i < 24) {
            cfg[field] = index;
        }
    }
    if let Some(rate) = body.neon_flash_rate { cfg[0x9f] = rate; }
    if let Some(grip) = body.grip { cfg[0xd3..=0xd5].copy_from_slice(&grip.map(|g| g as u8)); }
    for (i, (field, value)) in COLOR_FIELDS.into_iter().zip(body.colors).enumerate() {
        if let Some(index) = value {
            cfg[field] = index;
            if let (255, Some(values)) = (index, body.custom_colors[i]) {
                let base = CUSTOM_FIELDS[i];
                cfg[base..base + 3].copy_from_slice(&values);
            }
        }
    }
    for (i, (field, base)) in CHROME_FIELDS.into_iter().enumerate() {
        if let Some(index) = body.chrome[i] {
            cfg[field] = index;
            if let (255, Some(values)) = (index, body.custom_chrome[i]) {
                cfg[base..base + 3].copy_from_slice(&values);
            }
        }
    }
    if let Some(finish) = body.decal_finish {
        cfg[0xa0] = finish.chrome.into();
        let (index, start) = if finish.chrome { (0xa1, 0xb2) } else { (0xa2, 0xb5) };
        cfg[index] = finish.index;
        if let (255, Some(bytes)) = (finish.index, finish.custom) {
            cfg[start..start + 3].copy_from_slice(&bytes);
        }
    }
    if let Some(tint) = body.window_tint {
        cfg[0xa3] = tint;
        if let (255, Some(custom)) = (tint, body.custom_tint) {
            cfg[0xca..=0xcc].copy_from_slice(&custom);
        }
    }
    if let Some(logos) = body.logos {
        for (pair, logo) in cfg[0x74..0x90].chunks_exact_mut(2).zip(logos) {
            pair.copy_from_slice(&logo.to_le_bytes());
        }
    }
    if let Some(text) = body.lettering {
        cfg[0x61..0x63].copy_from_slice(&text.on);
        cfg[0x63..0x73].copy_from_slice(text.letters.as_flattened());
        cfg[0x92] = text.font;
    }
    if let Some(letters) = body.plate_letters {
        cfg[0x32..=0x38].copy_from_slice(&letters);
    }
    if let Some(bg) = body.plate {
        cfg[0x3a] = bg;
    }
    if let Some([group, preset]) = body.paint.filter(|pair| pair[1] < 128) {
        cfg[0x3b..=0x3c].copy_from_slice(&[group, preset]);
    } else if let Some(bytes) = body.custom_paint {
        cfg[0x3b..=0x51].copy_from_slice(&bytes);
        cfg[0x3c] = 255;
    }
    if let Some(index) = body.vinyl.and_then(|v| i16::try_from(v).ok()) {
        cfg[0x90..0x92].copy_from_slice(&index.to_le_bytes());
        cfg[0x9c] = u8::from(body.vinyl_colors.is_none());
        if let Some(channels) = body.vinyl_colors {
            for (i, [palette, x, y, alpha]) in channels.into_iter().enumerate() {
                cfg[0x9d + i] = palette;
                let at = 0xac + i * 3;
                cfg[at..at + 3].copy_from_slice(&[x, y, alpha]);
            }
        }
    }
}

pub fn read_body(options: &[u8], slot: usize) -> crate::garage::Body {
    let start = 0x568 + slot * crate::carconfig::SIZE;
    let cfg = &options[start..start + crate::carconfig::SIZE];
    let mesh = |field: usize| (cfg[field] < 24).then_some(cfg[field]);
    let vinyl = i16::from_le_bytes([cfg[0x90], cfg[0x91]]);
    crate::garage::Body {
        fitment: Some(crate::garage::Fitment::read(cfg)),
        selected: BODY_FIELDS.map(mesh),
        style: STYLE_FIELDS.map(mesh),
        custom_colors: std::array::from_fn(|i| {
            let base = CUSTOM_FIELDS[i];
            (cfg[COLOR_FIELDS[i]] == 255).then(|| cfg[base..base + 3].try_into().unwrap())
        }),
        neon_flash_rate: Some(cfg[0x9f]),
        grip: Some([cfg[0xd3], cfg[0xd4], cfg[0xd5]].map(|g| g as i8)),
        colors: COLOR_FIELDS.map(|field| Some(cfg[field])),
        chrome: CHROME_FIELDS.map(|(field, _)| Some(cfg[field])),
        custom_chrome: CHROME_FIELDS.map(|(field, base)| (cfg[field] == 255).then(|| cfg[base..base + 3].try_into().unwrap())),
        decal_finish: Some({
            let chrome = cfg[0xa0] != 0;
            let (index, start) = if chrome { (cfg[0xa1], 0xb2) } else { (cfg[0xa2], 0xb5) };
            crate::garage::DecalFinish {
                chrome, index, custom: (index == 255).then(|| cfg[start..start + 3].try_into().unwrap()),
            }
        }),
        window_tint: Some(cfg[0xa3]),
        custom_tint: (cfg[0xa3] == 255).then(|| cfg[0xca..=0xcc].try_into().unwrap()),
        plate: Some(cfg[0x3a]),
        plate_letters: Some(cfg[0x32..=0x38].try_into().unwrap()),
        logos: Some(std::array::from_fn(|i| i16::from_le_bytes([cfg[0x74 + i*2], cfg[0x75 + i*2]]))),
        lettering: Some(crate::garage::Lettering {
            on: [cfg[0x61], cfg[0x62]],
            letters: [0x63, 0x6b].map(|at| cfg[at..at + 8].try_into().unwrap()),
            font: cfg[0x92],
        }),
        paint: (cfg[0x3c] < 128).then_some([cfg[0x3b], cfg[0x3c]]),
        custom_paint: (cfg[0x3c] == 255).then(|| cfg[0x3b..=0x51].try_into().unwrap()),
        vinyl_colors: (vinyl > 0 && cfg[0x9c] == 0).then(|| [
            [cfg[0x9d], cfg[0xac], cfg[0xad], cfg[0xae]],
            [cfg[0x9e], cfg[0xaf], cfg[0xb0], cfg[0xb1]],
        ]),
        vinyl: u16::try_from(vinyl).ok(),
        ..Default::default()
    }
}

#[test]
fn slot_fitment_round_trip_and_player_overrides() {
    let mut options = vec![0; OPTIONS_SIZE];
    let cfg = &mut options[0x568..0x66c];
    cfg[8..12].copy_from_slice(&(-2.5f32).to_le_bytes());
    cfg[0x10..0x1a].copy_from_slice(&[0, 1, 2, 1, 1, 2, 18, 20, 255, 3]);
    cfg[0x1c..0x20].copy_from_slice(&[15, 1, 2, 3]);
    cfg[0x21] = 7;
    cfg[0x28] = 1;
    cfg[0x30..0x32].copy_from_slice(&[1, 3]);
    let body = read_body(&options, 0);
    let mut tune = mc3_assets::tune::Tune::default();
    tune.set_i32("RearBumperIdx", 0);
    body.apply_parts(&mut tune);
    assert_eq!(tune.i32("RearBumperIdx", 0), 7);
    assert_eq!(tune.i32("ExhaustSide", 0), 3);
    assert_eq!(tune.i32("WheelieBarIdx", 0), 1);
    let settings = crate::carsim::carcfg::WheelSettings::from_carcfg(&tune);
    assert_eq!(settings.profile, [-1, 3]);
    assert_eq!(settings.camber[0], -2.5);
    assert!(settings.rim[1] > settings.rim[0]);
    let mut out = vec![0x55; OPTIONS_SIZE];
    put_body(&mut out, 0, body);
    let saved = &out[0x568..0x66c];
    assert_eq!(&saved[8..0x1a], &options[0x570..0x582]);
    assert_eq!(&saved[0x1a..0x1c], &[0x55; 2]);
    assert_eq!(read_body(&out, 0).fitment, body.fitment);
}

#[test]
fn component_wheels_preserve_adjacent_fields() {
    let mut options = vec![0xfe; OPTIONS_SIZE];
    let body = crate::garage::Body {
        colors: [Some(255); 6],
        custom_colors: std::array::from_fn(|i| Some([10 + i as u8, 61, 80])),
        chrome: [Some(255), Some(3)],
        custom_chrome: [Some([20, 62, 81]), None],
        grip: Some([95, 100, 40]),
        ..Default::default()
    };
    put_body(&mut options, 0, body);
    assert_eq!(read_body(&options, 0).grip, body.grip);
    let cfg = &options[0x568..];
    assert_eq!([cfg[0xbb], cfg[0xc1], cfg[0xc7], cfg[0xcd], cfg[0xc4], cfg[0xd0]], [10,11,12,13,14,15]);
    assert_eq!(([cfg[0xa5], cfg[0xa7]], &cfg[0xb7..=0xbb]), ([255, 3], &[254, 20, 62, 81, 10][..]));
    assert_eq!([cfg[0xbe], cfg[0xca]], [254; 2]);
    assert_eq!(cfg[0xd3..=0xd6], [95, 100, 40, 254]);
    assert_eq!(read_body(&options, 0).custom_colors, body.custom_colors);
    assert_eq!((read_body(&options, 0).chrome, read_body(&options, 0).custom_chrome), (body.chrome, body.custom_chrome));
}

#[test]
fn body_fields_round_trip_and_preserve_neighbours() {
    let mut options = vec![0xfe; OPTIONS_SIZE];
    let body = crate::garage::Body {
        selected: [Some(8), Some(14), Some(12), Some(6)],
        style: [Some(2), Some(0)],
        colors: [1, 2, 3, 4, 5, 6].map(Some),
        chrome: [Some(7), Some(8)],
        neon_flash_rate: Some(3),
        grip: Some([100, 95, 60]),
        plate: Some(7),
        plate_letters: Some(*b"TEST123"),
        logos: Some(std::array::from_fn(|i| i as i16)),
        lettering: Some(crate::garage::Lettering { on: [0, 1], letters: [[36; 8], [1, 2, 3, 4, 5, 6, 7, 8]], font: 12 }),
        decal_finish: Some(crate::garage::DecalFinish { chrome: false, index: 255, custom: Some([20, 45, 83]) }),
        window_tint: Some(255),
        custom_tint: Some([23, 150, 70]),
        vinyl: Some(300),
        paint: Some([1, 4]),
        ..Default::default()
    };
    put_body(&mut options, 1, body);
    let restored = read_body(&options, 1);
    assert_eq!(restored, crate::garage::Body { fitment: restored.fitment, ..body });
    let start = 0x568 + 0x104;
    let cfg = &options[start..start + 0x104];
    assert_eq!(&cfg[0x20..=0x26], &[8, 14, 12, 254, 6, 2, 254]);
    assert_eq!(&cfg[0xa0..=0xa2], &[0, 254, 255]);
    assert_eq!(&cfg[0xa4..=0xab], &[4, 7, 1, 8, 2, 5, 3, 6]);
    assert_eq!(&cfg[0x32..=0x39], b"TEST123\xfe");
    assert_eq!(&cfg[0x90..=0x93], &[44, 1, 12, 254]);
    assert_eq!(&cfg[0x60..=0x73], &[254, 0, 1, 36, 36, 36, 36, 36, 36, 36, 36, 1, 2, 3, 4, 5, 6, 7, 8, 254]);
    assert_eq!(cfg[0x9c], 1);
    assert!(options[..start].iter().chain(&options[start + 0x104..]).all(|v| *v == 254));
}

#[test]
fn body_inheritance_preserves_preset_and_rejects_out_of_range_indices() {
    let mut options = vec![255; OPTIONS_SIZE];
    let before = options.clone();
    let body = crate::garage::Body {
        style: [Some(24), None],
        vinyl: Some(32768),
        paint: Some([2, 255]),
        ..Default::default()
    };
    put_body(&mut options, 0, body);
    assert_eq!(options, before);
    let loaded = read_body(&options, 0);
    assert_eq!(loaded.style, [None; 2]);
    assert_eq!(loaded.paint, None);
    assert_eq!(loaded.vinyl, None);
}

#[test]
fn imported_custom_finishes_reach_the_renderers() {
    let mut options = vec![0; OPTIONS_SIZE];
    let mut paint = std::array::from_fn(|i| i as u8);
    paint[0] = 2; // Gradient paint
    paint[1] = 255;
    paint[22] = 5;
    let body = crate::garage::Body {
        custom_paint: Some(paint),
        vinyl: Some(300),
        vinyl_colors: Some([[255, 5, 6, 7], [4, 8, 9, 10]]),
        ..Default::default()
    };
    put_body(&mut options, 0, body);
    let saved = serde_json::to_string(&read_body(&options, 0)).unwrap();
    let loaded: crate::garage::Body = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.custom_paint, Some(paint));
    let mut cfg = mc3_assets::tune::Tune::parse("CarCfg {\n}\n");
    loaded.apply_custom_paint(&mut cfg);
    let job = mc3_assets::paint::PaintJob::from_carcfg(&cfg, &[]).unwrap();
    assert_eq!(job.gradients.len(), 5);
    assert_eq!(job.gradients[4].0, 21);
    let design = loaded.vinyl_choice(None).unwrap();
    assert!(!design.use_default_colors);
    assert_eq!(design.a, (-1, 5, 6, 7));
    assert_eq!(design.b, (4, 8, 9, 10));
    assert!(loaded.vinyl_choice(Some(9)).unwrap().use_default_colors);
}

#[test]
fn visual_purchases_survive_json_and_performance_changes() {
    let mut options = vec![0; OPTIONS_SIZE];
    let at = 0x845c + 2 * 0x1bc;
    for i in (8..0x16f).chain(0x175..0x1ba) {
        options[at + i] = (i as u8) | 1;
    }
    let record = crate::garage::CarRecord::from_bytes(options[at..at + 0x1bc].try_into().unwrap());
    let mut save = crate::save::Save::new("Test");
    save.set_car_record("test_car", &record);
    let mut loaded: crate::save::Save = serde_json::from_str(&serde_json::to_string(&save).unwrap()).unwrap();
    let mut r = loaded.car_record("TEST_CAR");
    r.perf_owned = 1;
    r.spent = 42;
    r.visual_owned.extend([(4, 255), (0x16f, 255), (0x1ba, 255), (65535, 255)]);
    loaded.set_car_record("test_car", &r);
    put_car_record(&mut options, 2, &loaded.car_record("test_car"));
    let mut expected = record.to_bytes();
    expected[4] = 42;
    expected[0x16f] = 1;
    assert_eq!(&options[at..at + 0x1bc], &expected);
    assert_eq!(expected[0x18e], 0x8f);
    assert_eq!(expected[0x25], 0x25);
}

#[test]
fn ownership_unions_versions_and_keeps_slots_separate_from_other_cars() {
    let mut save = crate::save::Save::new("Test");
    for car in ["car", "CAR", "other"] {
        save.garage.push(crate::save::SavedSlot { car: car.into(), ..Default::default() });
    }
    for (kind, bit) in [0, 8, 16, 23, 7, 15].into_iter().enumerate() {
        save.garage[kind % 2].body.remember(kind, 1 << bit);
    }
    let bytes = save.export_record("car").to_bytes();
    assert_eq!([bytes[0x18e], bytes[0x192], bytes[0x196], bytes[0x19f], bytes[0x197], bytes[0x1a1]], [1, 1, 1, 128, 128, 128]);
    assert_eq!(bytes[0x19a], 0); // Blower has its own list.
    save.import_record("car", &crate::garage::CarRecord::from_bytes(&bytes));
    assert_eq!(save.garage[0].body, save.garage[1].body);
    assert_eq!(save.garage[0].body.style_owned, [128, 32768]);
    assert!(save.garage[2].body.empty());
}

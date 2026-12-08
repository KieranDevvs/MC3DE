//! The car configuration as the profile stores it (0x104 bytes: options +0x568 garage slots, +0x23E0 the per-vehicle
//! defaults; car-definition.md "`.carcfg` fields" and "The stored configuration").
#![allow(dead_code, reason = "the PS2 options writer (X-21) is the only user")]

use mc3_assets::tune::Tune;

pub const SIZE: usize = 0x104;

#[derive(Clone, Copy)]
enum Kind {
    Str,
    Bool,
    U8,
    S16,
    F32,
    Logos,
}

/// FUN_004AFF60's registrations in order (names with the spaces the registry drops removed).
const FIELDS: &[(&str, usize, Kind)] = &[
    ("TypeName", 0xdf, Kind::Str),
    ("ProfileName1", 0xf5, Kind::U8),
    ("ProfileName2", 0xf6, Kind::U8),
    ("ProfileName3", 0xf7, Kind::U8),
    ("ProfileName4", 0xf8, Kind::U8),
    ("ProfileName5", 0xf9, Kind::U8),
    ("ProfileName6", 0xfa, Kind::U8),
    ("ProfileName7", 0xfb, Kind::U8),
    ("ProfileName8", 0xfc, Kind::U8),
    ("ProfileName9", 0xfd, Kind::U8),
    ("ProfileName10", 0xfe, Kind::U8),
    ("ProfileName11", 0xff, Kind::U8),
    ("ProfileName12", 0x100, Kind::U8),
    ("ProfileName13", 0x101, Kind::U8),
    ("Camber0", 0x8, Kind::F32),
    ("Camber1", 0xc, Kind::F32),
    ("TireOffset0", 0x10, Kind::U8),
    ("TireOffset1", 0x11, Kind::U8),
    ("RideHeight0", 0x12, Kind::U8),
    ("RideHeight1", 0x13, Kind::U8),
    ("TireWidth0", 0x14, Kind::U8),
    ("TireWidth1", 0x15, Kind::U8),
    ("RimSize0", 0x16, Kind::U8),
    ("RimSize1", 0x17, Kind::U8),
    ("TireProfile0", 0x18, Kind::U8),
    ("TireProfile1", 0x19, Kind::U8),
    ("RimMdlIdx", 0x1c, Kind::U8),
    ("TireMdlIdx", 0x1d, Kind::U8),
    ("BikeTireMdlIdx", 0x1e, Kind::U8),
    ("BrakeMdlIdx", 0x1f, Kind::U8),
    ("FrontBumperIdx", 0x20, Kind::U8),
    ("RearBumperIdx", 0x21, Kind::U8),
    ("SideSkirtIdx", 0x22, Kind::U8),
    ("BodyIdx", 0x23, Kind::U8),
    ("SpoilerIdx", 0x24, Kind::U8),
    ("HoodIdx", 0x25, Kind::U8),
    ("CarbonFiberHood", 0x26, Kind::U8),
    ("BlowerIdx", 0x27, Kind::U8),
    ("WheelieBarIdx", 0x28, Kind::U8),
    ("OneShotKitIdx", 0x29, Kind::U8),
    ("BrushGuardIdx", 0x2a, Kind::U8),
    ("FrontGrillIdx", 0x2b, Kind::U8),
    ("TaillightGeomIdx", 0x2c, Kind::U8),
    ("RiderIdx", 0x2d, Kind::U8),
    ("TaillightMaterialIdx", 0x2e, Kind::U8),
    ("ExhaustRear", 0x2f, Kind::U8),
    ("ExhaustSide", 0x31, Kind::U8),
    ("UseSideExhaust", 0x30, Kind::U8),
    ("LicenseBG", 0x3a, Kind::U8),
    ("letter1", 0x32, Kind::U8),
    ("letter2", 0x33, Kind::U8),
    ("letter3", 0x34, Kind::U8),
    ("letter4", 0x35, Kind::U8),
    ("letter5", 0x36, Kind::U8),
    ("letter6", 0x37, Kind::U8),
    ("letter7", 0x38, Kind::U8),
    ("PaintType", 0x3b, Kind::U8),
    ("PaintPreset", 0x3c, Kind::U8),
    ("PaintColorX0", 0x3d, Kind::U8),
    ("PaintColorY0", 0x3e, Kind::U8),
    ("PaintColorA0", 0x3f, Kind::U8),
    ("ColorShift0", 0x4c, Kind::U8),
    ("PaintColorX1", 0x40, Kind::U8),
    ("PaintColorY1", 0x41, Kind::U8),
    ("PaintColorA1", 0x42, Kind::U8),
    ("ColorShift1", 0x4d, Kind::U8),
    ("PaintColorX2", 0x43, Kind::U8),
    ("PaintColorY2", 0x44, Kind::U8),
    ("PaintColorA2", 0x45, Kind::U8),
    ("ColorShift2", 0x4e, Kind::U8),
    ("PaintColorX3", 0x46, Kind::U8),
    ("PaintColorY3", 0x47, Kind::U8),
    ("PaintColorA3", 0x48, Kind::U8),
    ("ColorShift3", 0x4f, Kind::U8),
    ("PaintColorX4", 0x49, Kind::U8),
    ("PaintColorY4", 0x4a, Kind::U8),
    ("PaintColorA4", 0x4b, Kind::U8),
    ("ColorShift4", 0x50, Kind::U8),
    ("NumGradients", 0x51, Kind::U8),
    ("UseDefaultVinylColor", 0x9c, Kind::U8),
    ("VinylColorA", 0x9d, Kind::U8),
    ("VinylColorB", 0x9e, Kind::U8),
    ("VinylColorAX", 0xac, Kind::U8),
    ("VinylColorAY", 0xad, Kind::U8),
    ("VinylColorAAlpha", 0xae, Kind::U8),
    ("VinylColorBX", 0xaf, Kind::U8),
    ("VinylColorBY", 0xb0, Kind::U8),
    ("VinylColorBAlpha", 0xb1, Kind::U8),
    ("NeonFlashRate", 0x9f, Kind::U8),
    ("UseChromeDecals", 0xa0, Kind::U8),
    ("ChromeDecalColorIdx", 0xa1, Kind::U8),
    ("DecalColorIdx", 0xa2, Kind::U8),
    ("WindowTintIdx", 0xa3, Kind::U8),
    ("NeonIdx", 0xa4, Kind::U8),
    ("ChromeColor", 0xa5, Kind::U8),
    ("RimChromecolor", 0xa6, Kind::U8),
    ("ExhaustChromeColor", 0xa7, Kind::U8),
    ("RimInsertColor", 0xa8, Kind::U8),
    ("NitrousColor", 0xa9, Kind::U8),
    ("CaliperColor", 0xaa, Kind::U8),
    ("HudColor", 0xab, Kind::U8),
    ("ChromeDecalCustomX", 0xb2, Kind::U8),
    ("ChromeDecalCustomY", 0xb3, Kind::U8),
    ("ChromeDecalCustomA", 0xb4, Kind::U8),
    ("NormalDecalCustomX", 0xb5, Kind::U8),
    ("NormalDecalCustomY", 0xb6, Kind::U8),
    ("NormalDecalCustomA", 0xb7, Kind::U8),
    ("ChromeCustomX", 0xb8, Kind::U8),
    ("ChromeCustomY", 0xb9, Kind::U8),
    ("ChromeCustomA", 0xba, Kind::U8),
    ("RimCustomX", 0xbb, Kind::U8),
    ("RimCustomY", 0xbc, Kind::U8),
    ("RimCustomA", 0xbd, Kind::U8),
    ("ExhaustCustomX", 0xbe, Kind::U8),
    ("ExhaustCustomY", 0xbf, Kind::U8),
    ("ExhaustCustomA", 0xc0, Kind::U8),
    ("RimInsertCustomX", 0xc1, Kind::U8),
    ("RimInsertCustomY", 0xc2, Kind::U8),
    ("RimInsertCustomA", 0xc3, Kind::U8),
    ("NitrousCustomX", 0xc4, Kind::U8),
    ("NitrousCustomY", 0xc5, Kind::U8),
    ("NitrousCustomA", 0xc6, Kind::U8),
    ("CaliperCustomX", 0xc7, Kind::U8),
    ("CaliperCustomY", 0xc8, Kind::U8),
    ("CaliperCustomA", 0xc9, Kind::U8),
    ("WindowTintCustomX", 0xca, Kind::U8),
    ("WindowTintCustomY", 0xcb, Kind::U8),
    ("WindowTintCustomA", 0xcc, Kind::U8),
    ("NeonCustomX", 0xcd, Kind::U8),
    ("NeonCustomY", 0xce, Kind::U8),
    ("NeonCustomA", 0xcf, Kind::U8),
    ("HudCustomX", 0xd0, Kind::U8),
    ("HudCustomY", 0xd1, Kind::U8),
    ("HudCustomA", 0xd2, Kind::U8),
    ("EngineState0", 0x52, Kind::U8),
    ("EngineState1", 0x53, Kind::U8),
    ("EngineState2", 0x54, Kind::U8),
    ("EngineState3", 0x55, Kind::U8),
    ("EngineState4", 0x56, Kind::U8),
    ("EngineState5", 0x57, Kind::U8),
    ("EngineState6", 0x58, Kind::U8),
    ("TransState0", 0x59, Kind::U8),
    ("TransState1", 0x5a, Kind::U8),
    ("SuspensionState0", 0x5b, Kind::U8),
    ("SuspensionState1", 0x5c, Kind::U8),
    ("BrakeState0", 0x5d, Kind::U8),
    ("TireState0", 0x5e, Kind::U8),
    ("HydraulicsState0", 0x5f, Kind::U8),
    ("HydraulicsState1", 0x60, Kind::U8),
    ("Vinyl", 0x90, Kind::S16),
    ("UseCustomLogosFront", 0x61, Kind::Bool),
    ("UseCustomLogosRear", 0x62, Kind::Bool),
    ("CustomFrontMsg1", 0x63, Kind::U8),
    ("CustomFrontMsg2", 0x64, Kind::U8),
    ("CustomFrontMsg3", 0x65, Kind::U8),
    ("CustomFrontMsg4", 0x66, Kind::U8),
    ("CustomFrontMsg5", 0x67, Kind::U8),
    ("CustomFrontMsg6", 0x68, Kind::U8),
    ("CustomFrontMsg7", 0x69, Kind::U8),
    ("CustomFrontMsg8", 0x6a, Kind::U8),
    ("CustomRearMsg1", 0x6b, Kind::U8),
    ("CustomRearMsg2", 0x6c, Kind::U8),
    ("CustomRearMsg3", 0x6d, Kind::U8),
    ("CustomRearMsg4", 0x6e, Kind::U8),
    ("CustomRearMsg5", 0x6f, Kind::U8),
    ("CustomRearMsg6", 0x70, Kind::U8),
    ("CustomRearMsg7", 0x71, Kind::U8),
    ("CustomRearMsg8", 0x72, Kind::U8),
    ("CustomWindowFontFront", 0x92, Kind::U8),
    ("CustomWindowFontRear", 0x92, Kind::U8),
    ("Logos", 0x74, Kind::Logos),
];

/// The shared `rand` (DAT_006D5558): seed × 0x343FD + 0x269EC3, the draw (seed >> 16) & 0x7FFF.
fn rand(seed: &mut i32) -> u32 {
    *seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
    ((*seed >> 16) & 0x7FFF) as u32
}

/// The plate characters (0x6689E5).
const PLATE: &[u8; 42] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ *@&+ 0123456789";

fn put_str(b: &mut [u8; SIZE], at: usize, cap: usize, s: &str) {
    b[at..at + cap].fill(0);
    let s = s.as_bytes();
    let n = s.len().min(cap - 1);
    b[at..at + n].copy_from_slice(&s[..n]);
}

/// The constructor FUN_004ADBC0 (with FUN_004AD620 / 6B8 / 688 / 6E8 / 720 / 8D8 / ADA88 / AD910 / ADC38), as the
/// stored copy FUN_004ADD90 keeps it: +0 (the object's vtable, not copied) 0, +4 0x3FFF. The plate is seven random
/// characters, four letters then three digits, drawing once more before the first.
pub fn default_config(seed: &mut i32) -> [u8; SIZE] {
    let mut b = [0u8; SIZE];
    b[4..8].copy_from_slice(&0x3FFFu32.to_le_bytes());
    // FUN_004AD620 (+8): cambers −2.5 / −1, rim sizes 16, tyre profiles 0xFF (the best fit).
    b[8..12].copy_from_slice(&(-2.5f32).to_le_bytes());
    b[12..16].copy_from_slice(&(-1.0f32).to_le_bytes());
    b[0x16] = 0x10;
    b[0x17] = 0x10;
    b[0x18] = 0xFF;
    b[0x19] = 0xFF;
    // FUN_004AD6E8 (+0x2F): UseSideExhaust 1.
    b[0x30] = 1;
    // FUN_004AD720 (+0x32): the plate, LicenseBG 5.
    rand(seed);
    for i in 0..7 {
        let r = rand(seed);
        b[0x32 + i] = PLATE[if i < 4 { r % 26 } else { r % 10 | 0x20 } as usize];
    }
    b[0x3A] = 5;
    // FUN_004AD8D8 (+0x3B): NumGradients 3.
    b[0x51] = 3;
    // FUN_004AD910 (+0x9C, 0x37 bytes).
    let colours: [(usize, u8); 9] = [(0, 1), (2, 2), (5, 1), (6, 1), (0xD, 1), (0xF, 0xFF), (0x12, 0x50), (0x13, 0x80), (0x14, 0x80)];
    for (k, v) in colours {
        b[0x9C + k] = v;
    }
    b[0x9C + 0x15] = 0x50;
    for t in 0..8 {
        let o = 0x9C + 0x16 + 3 * t;
        b[o] = 0x80;
        b[o + 1] = 0x80;
        b[o + 2] = 0x50;
    }
    b[0x9C + 0x2E..0x9C + 0x37].copy_from_slice(&[10, 0xFF, 0x32, 0x80, 0x80, 100, 0x5B, 0x2E, 0x53]);
    // FUN_004ADC38: names `blank`, +0xD3..+0xD5 100, +0xDC / +0xDD 0xFF.
    put_str(&mut b, 0xDF, 0x16, "blank");
    put_str(&mut b, 0xF5, 13, "blank");
    b[0xD3] = 100;
    b[0xD4] = 100;
    b[0xD5] = 100;
    b[0xDC] = 0xFF;
    b[0xDD] = 0xFF;
    b
}

/// FUN_004AFEC0: a `.carcfg` read onto a configuration (each registered field present in the file; integers keep
/// their low bits), then +4 = 0x3FFF.
pub fn apply_carcfg(b: &mut [u8; SIZE], cfg: &Tune) {
    for &(name, at, kind) in FIELDS {
        let Some(v) = cfg.get(name) else { continue };
        let int = |i: usize| v.get(i).and_then(|s| s.parse::<i64>().ok());
        match kind {
            Kind::Str => {
                if let Some(s) = v.first() {
                    put_str(b, at, 0x16, s);
                }
            }
            Kind::Bool => {
                if let Some(n) = int(0) {
                    b[at] = (n != 0) as u8;
                }
            }
            Kind::U8 => {
                if let Some(n) = int(0) {
                    b[at] = n as u8;
                }
            }
            Kind::S16 => {
                if let Some(n) = int(0) {
                    b[at..at + 2].copy_from_slice(&(n as i16).to_le_bytes());
                }
            }
            Kind::F32 => {
                if let Some(x) = v.first().and_then(|s| s.parse::<f32>().ok()) {
                    b[at..at + 4].copy_from_slice(&x.to_le_bytes());
                }
            }
            Kind::Logos => {
                for i in 0..14 {
                    if let Some(n) = int(i) {
                        b[at + 2 * i..at + 2 * i + 2].copy_from_slice(&(n as i16).to_le_bytes());
                    }
                }
            }
        }
    }
    b[4..8].copy_from_slice(&0x3FFFu32.to_le_bytes());
}

/// FUN_004AF780 (TypeName, "%s" in 0x16 bytes) and FUN_004AF750 (the profile name, 12 characters and a terminator).
pub fn set_names(b: &mut [u8; SIZE], type_name: &str, profile: &str) {
    put_str(b, 0xDF, 0x16, type_name);
    put_str(b, 0xF5, 13, profile);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_a_carcfg() {
        let mut seed = 1;
        let b = default_config(&mut seed);
        assert_eq!(&b[0xDF..0xE5], b"blank ");
        assert!(b[0x32..0x36].iter().all(u8::is_ascii_uppercase));
        assert!(b[0x36..0x39].iter().all(u8::is_ascii_digit));
        assert_eq!(&b[0xCA..0xD3], &[10, 0xFF, 0x32, 0x80, 0x80, 100, 0x5B, 0x2E, 0x53]);
        let mut c = b;
        let t = Tune::parse("type: a
CarCfg {
 TypeName vp_skully_01
 Camber0 -3.0
 TireProfile0 -1
 UseCustomLogosFront 5
 Vinyl 300
 Logos 1 2 3 0 0 0 0 0 0 0 0 0 0 -2
 CustomWindowFontFront 1
 CustomWindowFontRear 2
}
");
        apply_carcfg(&mut c, &t);
        assert_eq!(&c[0xDF..0xEC], b"vp_skully_01 ");
        assert_eq!(f32::from_le_bytes(c[8..12].try_into().unwrap()), -3.0);
        assert_eq!(c[0x18], 0xFF);
        assert_eq!(c[0x61], 1);
        assert_eq!(&c[0x90..0x92], &300i16.to_le_bytes());
        assert_eq!(&c[0x74..0x78], &[1, 0, 2, 0]);
        assert_eq!(&c[0x8E..0x90], &(-2i16).to_le_bytes());
        assert_eq!(c[0x92], 2, "the rear font overwrites the front");
    }
}

//! The race's difficulty preset (AI-03, opponent-ai.md "Difficulty presets"): the race's mediator (race vt+0xF8,
//! created at the race set-up FUN_003D3220 → race +0x12B0 outside network play) is applied at the race start
//! (FUN_003DEAB8 → mediator vt+0x30). The checkpoint mediator (FUN_003F6CA8, `checkpoint`, of the checkpoint race
//! classes) looks a `definitions.rubberbanding` preset up (FUN_003F6018 → FUN_004CFE50) and writes it over every AI
//! racer's rubber band and the race's lead offset tables (+0x744 / +0x764).

use mc3_assets::rubberbanding::{Preset, RubberBanding};

/// The flow and key the race's mediator looks its preset up with, by race type (`race::RACE_TYPES` index), outside
/// career (DAT_00619B00 ≠ 2). The checkpoint classes (types 4..9, 16, 17, 18, 22: vtables 0x630770 / 0x630B20 /
/// 0x630C68 / 0x62FEA0 / 0x6309D8, vt+0xF8 = FUN_003F33A8) take flow 2 (`FillerRaces`) with FUN_003F68A0's key.
/// find_hook (type 1, FUN_003E5F78 → `hookmen`, flow 3 keyed by the profile's career order +0xABD) has no shipped
/// race; autocross's mediator (FUN_003F70A8) applies nothing (vt+0x30 FUN_003F7138 returns), and the other classes
/// make the base tune object (FUN_003D3640), whose vt+0x30 does nothing either.
pub fn checkpoint_flow(race_type: usize) -> Option<usize> {
    matches!(race_type, 4..=9 | 16 | 17 | 18 | 22).then_some(2)
}

/// FUN_004C3330 (FUN_003F68A0 outside career): the key from the player's car config (session +0x120): its vehicle-list
/// entry's `AiCORangeStart` (+0x10, s16, default 0) and `AiCORangeEnd` (+0x0F, u8, default 0xFF), blended by the
/// config's upgrade +0xDC (s8; the config reset stores −1 at 0x4ADCB8, taken as 0) / 100: with start < end
/// min(floor(start + (end − start + 1)·u), end), else max(ceil(start + (end − start − 1)·u), end); never below 0.
pub fn arcade_key(start: i32, end: i32, upgrade: i32) -> i32 {
    let u = upgrade.max(0) as f32 / 100.0;
    let k = if start < end {
        ((start as f32 + (end - start + 1) as f32 * u).floor() as i32).min(end)
    } else {
        ((start as f32 + (end - start - 1) as f32 * u).ceil() as i32).max(end)
    };
    k.max(0)
}

/// FUN_003F6308: the preset's throttle values (`ThrottleLimit`, `MinThrottle`, `BehindMaxThrottle`) × 2 × the mediator's
/// +0x3C, clamped to 0..1. +0x3C is 0.5 from the constructor (FUN_003F5F50) and is rewritten only by the career's
/// dynamic difficulty (FUN_003F68F8, from mediator vt+0x34 in career), so outside career this is a clamp.
pub fn scale_throttles(mut p: Preset, scale: f32) -> Preset {
    let f = |x: f32| (x * scale * 2.0).clamp(0.0, 1.0);
    p.throttle_limit = f(p.throttle_limit);
    p.min_throttle = f(p.min_throttle);
    p.behind_max_throttle = f(p.behind_max_throttle);
    p
}

/// The mediator +0x3C outside career (FUN_003F5F50).
pub const MEDIATOR_SCALE: f32 = 0.5;

/// The preset the race start applies, if any.
pub fn race_preset(table: &RubberBanding, race_type: usize, key: i32) -> Option<Preset> {
    let flow = checkpoint_flow(race_type)?;
    table.lookup(flow, key).map(|p| scale_throttles(p, MEDIATOR_SCALE))
}

/// `tune/vehicle/vehicle.lst` `Vehicle { Name … AiCORangeStart … AiCORangeEnd … }` (FUN_004B22C8) → vehicle name
/// (lower case) → (start, end), with the defaults 0 / 0xFF.
pub fn vehicle_co_ranges(text: &str) -> std::collections::HashMap<String, (i32, i32)> {
    let mut out = std::collections::HashMap::new();
    let mut name: Option<String> = None;
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("");
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("Vehicle"), None) => name = None,
            (Some("Manufacturer"), None) => name = None,
            (Some("Name"), Some(n)) => {
                let n = n.to_ascii_lowercase();
                out.insert(n.clone(), (0, 0xFF));
                name = Some(n);
            }
            (Some(k @ ("AiCORangeStart" | "AiCORangeEnd")), Some(v)) => {
                if let (Some(n), Ok(v)) = (&name, v.parse::<i32>()) {
                    let e = out.entry(n.clone()).or_insert((0, 0xFF));
                    if k == "AiCORangeStart" {
                        // Stored as an s16.
                        e.0 = v as i16 as i32;
                    } else {
                        // Stored as a u8.
                        e.1 = v as u8 as i32;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_the_range_start_on_a_stock_config() {
        assert_eq!(arcade_key(14, 110, -1), 14);
        assert_eq!(arcade_key(-10, 77, -1), 0);
        assert_eq!(arcade_key(0, 255, 0), 0);
        // Fully upgraded: one past the end, held at it.
        assert_eq!(arcade_key(14, 110, 100), 110);
        assert_eq!(arcade_key(14, 110, 50), 62);
        // A falling range rounds up and holds at the end.
        assert_eq!(arcade_key(100, 50, 100), 50);
    }

    #[test]
    fn only_the_checkpoint_classes_apply_a_preset() {
        for t in [4, 5, 6, 7, 8, 9, 16, 17, 18, 22] {
            assert_eq!(checkpoint_flow(t), Some(2));
        }
        for t in [0, 1, 2, 3, 10, 11, 13, 15, 20, 21] {
            assert_eq!(checkpoint_flow(t), None);
        }
    }

    #[test]
    fn throttles_are_clamped_by_the_mediator_scale() {
        let p = Preset { throttle_limit: 1.2, min_throttle: 0.6, behind_max_throttle: -0.5, ..Preset::default() };
        let q = scale_throttles(p, MEDIATOR_SCALE);
        assert_eq!((q.throttle_limit, q.min_throttle, q.behind_max_throttle), (1.0, 0.6, 0.0));
    }

    #[test]
    fn co_ranges_read_with_defaults() {
        let r = vehicle_co_ranges("Vehicle\n{\n\tName vp_a\n\tAiCORangeStart -10\t\n\tAiCORangeEnd 77\n}\nVehicle\n{\n\tName VP_B\n}\n");
        assert_eq!(r["vp_a"], (-10, 77));
        assert_eq!(r["vp_b"], (0, 255));
    }
}

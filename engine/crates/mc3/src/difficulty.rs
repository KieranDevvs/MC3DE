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

/// The mediator tune (`tune/progress/<class>.mediator`, `mediator { … }`; loader FUN_003F69F8, defaults from the
/// constructor FUN_003F5F50): the fields the career's fail-safe fade (FUN_003F6418) reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediatorTune {
    /// +0x24 / +0x28 / +0x2C `LowestAheadMultiplier` (0.9) / `LowestBehindMultiplier` (0.85) /
    /// `LowestMaxThrottleMultiplier` (0.95).
    pub lowest_ahead: f32,
    pub lowest_behind: f32,
    pub lowest_max_throttle: f32,
    /// +0x30 / +0x34 / +0x38 `FailSafeFadeInStart` (2) / `FailSafeFadeInDuration` (2) / `FailSafeFadeInStartLowerCap` (3).
    pub fade_start: f32,
    pub fade_duration: f32,
    pub fade_lower_cap: f32,
    /// +0x48 `MinDistanceAheadForNoPenalty` (the checkpoint class's, FUN_003F7058; 250 from its constructor).
    pub min_distance_ahead: f32,
}

impl Default for MediatorTune {
    fn default() -> MediatorTune {
        MediatorTune { lowest_ahead: 0.9, lowest_behind: 0.85, lowest_max_throttle: 0.95, fade_start: 2.0, fade_duration: 2.0, fade_lower_cap: 3.0, min_distance_ahead: 250.0 }
    }
}

impl MediatorTune {
    pub fn parse(text: &str) -> MediatorTune {
        let mut m = MediatorTune::default();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            let (Some(k), Some(v)) = (w.next(), w.next().and_then(|v| v.parse::<f32>().ok())) else { continue };
            match k {
                "LowestAheadMultiplier" => m.lowest_ahead = v,
                "LowestBehindMultiplier" => m.lowest_behind = v,
                "LowestMaxThrottleMultiplier" => m.lowest_max_throttle = v,
                "FailSafeFadeInStart" => m.fade_start = v,
                "FailSafeFadeInDuration" => m.fade_duration = v,
                "FailSafeFadeInStartLowerCap" => m.fade_lower_cap = v,
                "MinDistanceAheadForNoPenalty" => m.min_distance_ahead = v,
                _ => {}
            }
        }
        m
    }
}

/// The race's mediator class (race vt+0xF8, opponent-ai.md "The mediator"), which is also the career's score object
/// (root +0x1C, FUN_004C01F8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mediator {
    /// FUN_003D3640: the bare tune object (vtable 0x6340B0).
    Default,
    /// find_hook (type 1): `hookmen` (vtable 0x630948).
    Hookmen,
    /// The checkpoint classes (types 4..9, 16, 17, 18, 22): `checkpoint` (vtable 0x630900).
    Checkpoint,
    /// autocross (type 21): `autocross` (vtable 0x6308B8).
    Autocross,
}

impl Mediator {
    pub fn of(race_type: usize) -> Mediator {
        match race_type {
            1 => Mediator::Hookmen,
            4..=9 | 16..=18 | 22 => Mediator::Checkpoint,
            21 => Mediator::Autocross,
            _ => Mediator::Default,
        }
    }

    /// The score object's vt+0x38 after the career's first event after a race set its +0x0C to the result `e`
    /// (FUN_004BFD60 → FUN_004CA9B8; FUN_004C24D8 adds it to the race's `RetryScore`).
    /// - The base FUN_004CA940 (also autocross): 1 → 1, 3 → 0.8, else 0.
    /// - Hookmen FUN_005C7AA0: DAT_0066C9A8 = 0.
    /// - Checkpoint FUN_003F6DE0: the place factor f = 0.6 / 0.8 / 0.9 for the player's place (racer +0x10) 1 / 2 / 3
    ///   unless it equals the racer count (DAT_0070E584 +0x28), else 1. e 1 → f (× DAT_0066C9AC = 1); e 0 with
    ///   +0x48 > 0 → 0.6 · (1 − clamp(the smallest |path +0x1C| over the AI racers (FUN_003F6FD8, from 1e8) / +0x48,
    ///   0, 1)); e 3 → f · clamp((race clock (race state +0x0C) + 5) / 25, 0, 1) · 0.9 when the clock is ≥ 0, else 0;
    ///   others 0.
    pub fn score(self, e: i32, m: &MediatorTune, place: i32, racers: i32, nearest_lead: f32, clock: f32) -> f32 {
        match self {
            Mediator::Default | Mediator::Autocross => match e {
                1 => 1.0,
                3 => 0.8,
                _ => 0.0,
            },
            Mediator::Hookmen => 0.0,
            Mediator::Checkpoint => {
                let f = if place == racers {
                    1.0
                } else {
                    match place {
                        1 => 0.6,
                        2 => 0.8,
                        3 => 0.9,
                        _ => 1.0,
                    }
                };
                match e {
                    1 => f,
                    0 if 0.0 < m.min_distance_ahead => 0.6 * (1.0 - (nearest_lead.min(1e8) / m.min_distance_ahead).clamp(0.0, 1.0)),
                    3 if 0.0 <= clock => f * ((clock + 5.0) / 25.0).clamp(0.0, 1.0) * 0.9,
                    _ => 0.0,
                }
            }
        }
    }
}

/// FUN_004CFDF8: the flow a career race's preset is looked up in: a side quest's (`SideQuestIdx` +0x06 set) 1;
/// else a task's race (`TaskType` +0x1E) or a hookman's (`HookmanIdx` +0x05) 0 (`MainFlow`), the rest 2
/// (`FillerRaces`).
pub fn career_flow(side_quest: i8, task_type: u16, hookman: i8) -> usize {
    if 0 <= side_quest {
        1
    } else if task_type != 0 || hookman != -1 {
        0
    } else {
        2
    }
}

/// FUN_003F6418 (career, after FUN_003F6308): with a current career race, its `RetryScore` (+0x0C) against the
/// fade window from max(`TargetRetryScore` (+0x08) × `FailSafeFadeInStart`, `FailSafeFadeInStartLowerCap`) over
/// `TargetRetryScore` × `FailSafeFadeInDuration` gives t in 0..1; `MinThrottle`, `BehindMaxThrottle` and
/// `ThrottleLimit` go toward × `LowestAheadMultiplier`, `LowestBehindMultiplier` and `LowestMaxThrottleMultiplier` by t.
pub fn fail_safe_fade(mut p: Preset, m: &MediatorTune, retry: f32, target: f32) -> Preset {
    let lo = (target * m.fade_start).max(m.fade_lower_cap);
    let t = ((retry - lo) / ((lo + target * m.fade_duration) - lo)).min(1.0);
    let t = if 0.0 < t { t } else { 0.0 };
    let f = |x: f32, k: f32| x + (x * k - x) * t;
    p.min_throttle = f(p.min_throttle, m.lowest_ahead);
    p.behind_max_throttle = f(p.behind_max_throttle, m.lowest_behind);
    p.throttle_limit = f(p.throttle_limit, m.lowest_max_throttle);
    p
}

/// A career race's checkpoint preset (FUN_003F6D40 → FUN_003F6018 in career): the race record's `CareerOrder` (+0x25)
/// as the key in its flow (`career_flow`), the throttle scale (mediator +0x3C from FUN_003F68F8, `scale`; 0.5 without
/// AI racers) and the fail-safe fade.
#[allow(clippy::too_many_arguments)]
pub fn career_preset(table: &RubberBanding, race_type: usize, key: i32, flow: usize, m: &MediatorTune, retry: f32, target: f32, scale: Option<f32>) -> Option<Preset> {
    checkpoint_flow(race_type)?;
    table.lookup(flow, key).map(|p| fail_safe_fade(scale_throttles(p, scale.unwrap_or(MEDIATOR_SCALE)), m, retry, target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mediator_scores() {
        let m = MediatorTune::default();
        assert_eq!(Mediator::of(7), Mediator::Checkpoint);
        assert_eq!(Mediator::of(0).score(3, &m, 1, 4, 0.0, 10.0), 0.8);
        assert_eq!(Mediator::of(21).score(1, &m, 2, 4, 0.0, 0.0), 1.0);
        assert_eq!(Mediator::of(1).score(1, &m, 2, 4, 0.0, 0.0), 0.0);
        let c = Mediator::Checkpoint;
        // Lost in second of four; last place counts 1.
        assert_eq!(c.score(1, &m, 2, 4, 0.0, 0.0), 0.8);
        assert_eq!(c.score(1, &m, 4, 4, 0.0, 0.0), 1.0);
        // Won with the nearest AI 125 m off: half the penalty; no AI near (FLT_MAX) none.
        assert!((c.score(0, &m, 1, 4, 125.0, 0.0) - 0.3).abs() < 1e-6);
        assert_eq!(c.score(0, &m, 1, 4, f32::MAX, 0.0), 0.0);
        // Restarted 20 s in, in third.
        assert!((c.score(3, &m, 3, 4, 0.0, 20.0) - 0.9 * 0.9).abs() < 1e-6);
        assert_eq!(c.score(3, &m, 3, 4, 0.0, -1.0), 0.0);
    }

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

    #[test]
    fn career_flows_and_the_fail_safe_fade() {
        assert_eq!((career_flow(2, 0, -1), career_flow(-1, 5, -1), career_flow(-1, 0, 3), career_flow(-1, 0, -1)), (1, 0, 0, 2));
        let m = MediatorTune::parse("mediator {
  LowestAheadMultiplier 0.81
  LowestBehindMultiplier 0.75
  LowestMaxThrottleMultiplier 0.87
  FailSafeFadeInStart 2.0
  FailSafeFadeInDuration 4.0
  FailSafeFadeInStartLowerCap 2.5
}");
        let p = Preset { throttle_limit: 1.0, min_throttle: 0.6, behind_max_throttle: 0.8, ..Default::default() };
        // Target 2: the fade runs from 4 over 8 retries; none yet, then half way, then past the end.
        assert_eq!(fail_safe_fade(p, &m, 0.0, 2.0), p);
        let h = fail_safe_fade(p, &m, 8.0, 2.0);
        assert!((h.min_throttle - 0.6 * (1.0 - 0.19 * 0.5)).abs() < 1e-6 && (h.throttle_limit - (1.0 - 0.13 * 0.5)).abs() < 1e-6);
        let e = fail_safe_fade(p, &m, 40.0, 2.0);
        assert!((e.behind_max_throttle - 0.6).abs() < 1e-6);
    }
}

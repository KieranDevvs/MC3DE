//! The career's dynamic difficulty (X-13; progress.md "Dynamic difficulty"): `dynamicdifficulty.progress`
//! (FUN_004C25B8, knowledge-base object session +0x1C) estimates the player's skill from the recent races' retries,
//! and a race mediator's vt+0x34 (FUN_003F6C10 for `hookmen`, FUN_003F6D60 for `checkpoint`) turns the ratio of
//! that difficulty to the career order's into the AI cars' upgrade levels (FUN_003F6628) and the rubber-band scale
//! +0x3C (FUN_003F68F8).

use mc3_assets::tune::Tune;

/// `dynamicdifficulty.progress` (offsets in the object FUN_004C25B8 fills; +0x0C is the knowledge base).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DynTune {
    pub highest: f32,
    pub lowest: f32,
    pub target_retries_start: f32,
    pub target_retries_end: f32,
    pub at_zero_retries: f32,
    pub at_twice_retries: f32,
    pub retry_cap: f32,
    pub fade_start: i32,
    pub fade_end: i32,
    pub at_career_start: f32,
    /// Career (+0x38..+0x40) and Tokyo (+0x44..+0x4C): the applicability at the start and its fade-in counts.
    pub career: (f32, i32, i32),
    pub tokyo: (f32, i32, i32),
}

impl DynTune {
    /// A key the file leaves out reads 0 (the shipped file sets every one).
    pub fn load(t: &Tune) -> DynTune {
        DynTune {
            highest: t.f32("HighestCareerDifficulty", 0.0),
            lowest: t.f32("LowestCareerDifficulty", 0.0),
            target_retries_start: t.f32("TargetRetriesAtCareerStart", 0.0),
            target_retries_end: t.f32("TargetRetriesAtCareerEnd", 0.0),
            at_zero_retries: t.f32("SkillMultiplierAtZeroRetries", 0.0),
            at_twice_retries: t.f32("SkillMultiplierAtTwiceTheRetries", 0.0),
            retry_cap: t.f32("SkillMultiplierRetryCap", 0.0),
            fade_start: t.i32("SkillFadeInStart", 0),
            fade_end: t.i32("SkillFadeInEnd", 0),
            at_career_start: t.f32("SkillMultiplierAtCareerStart", 0.0),
            career: (t.f32("CareerMaxSkillApplicabilityAtStart", 0.0), t.i32("CareerSkillFadeInStart", 0), t.i32("CareerSkillFadeInEnd", 0)),
            tokyo: (t.f32("TokyoMaxSkillApplicabilityAtStart", 0.0), t.i32("TokyoSkillFadeInStart", 0), t.i32("TokyoSkillFadeInEnd", 0)),
        }
    }

    /// FUN_004C2258: the difficulty for career order `co`, linear from `LowestCareerDifficulty` at the first career
    /// order to `HighestCareerDifficulty` at the last (the knowledge base's order table +0x14: its first byte and
    /// the byte at entry +0x1C × 3).
    pub fn for_order(&self, co: i32, first: i32, last: i32) -> f32 {
        (self.highest - self.lowest) * ((co - first) as f32 / (last - first) as f32) + self.lowest
    }

    /// FUN_004C1F20's retry factor: retries r capped at `SkillMultiplierRetryCap` × the target t; below t it rises
    /// toward `SkillMultiplierAtZeroRetries` at none, above it falls by `SkillMultiplierAtTwiceTheRetries` per t
    /// more, not below 0.
    pub fn retry_factor(&self, retries: f32, target: f32) -> f32 {
        let r = retries.min(self.retry_cap * target);
        if r < target {
            (self.at_zero_retries - 1.0) * (1.0 - r / target) + 1.0
        } else {
            (1.0 - (1.0 - self.at_twice_retries) * ((r - target) / target)).max(0.0)
        }
    }

    /// FUN_004C2078: the fade-in by the races in the history (FUN_004C2540), 0 up to `SkillFadeInStart`, 1 from
    /// `SkillFadeInEnd`.
    pub fn history_fade(&self, played: i32) -> f32 {
        ramp(played, self.fade_start, self.fade_end)
    }

    /// FUN_004C20F0(flow): the skill's applicability, from the start value m to 1 over the fade-in counts: flow 0
    /// (career) by the knowledge base's +0x9A8, 1 (Tokyo) by +0xA54; flow 2 is 1.
    pub fn applicability(&self, flow: i32, count: i32) -> f32 {
        if flow == 2 {
            return 1.0;
        }
        let (m, s, e) = if flow == 0 { self.career } else { self.tokyo };
        m + (1.0 - m) * ramp(count, s, e)
    }
}

/// 0 at or below `s`, 1 at or above `e`, linear between.
fn ramp(v: i32, s: i32, e: i32) -> f32 {
    if v <= s {
        0.0
    } else if v < e {
        (v - s) as f32 / (e - s) as f32
    } else {
        1.0
    }
}

/// A race record as the estimate reads it (the knowledge base's open races +0xA58, 0x4C bytes, and its history ring
/// +0x55C, 30 × 0x20 from +0x920 + 1, count +0x924).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceStat {
    /// +0x18's vt+0x10: the race's evaluation.
    pub eval: f32,
    /// +0x0C retries, +0x08 the target retries (FUN_004C9998).
    pub retries: f32,
    pub target: f32,
    /// FUN_004C9D40's test (+6 bit 7 set, +5 = 0xFF, +0x1E clear): the eval is scaled by the pace below.
    pub paced: bool,
    /// +0x14 over the city race record's +0x20 (`DAT_00619D4C[+4] +0x20 [+2]` +0x20).
    pub pace: f32,
    /// +0x1E set (left out of the open-race pass).
    pub aside: bool,
}

/// FUN_004C1F20: the race's skill: eval × the retry factor; a paced race with pace / (difficulty of the profile's
/// order × 0.85) below 1 has its eval divided by that.
pub fn race_skill(t: &DynTune, r: &RaceStat, paced: bool, order_difficulty: f32) -> f32 {
    let mut eval = r.eval;
    if paced {
        let p = r.pace / (order_difficulty * 0.85);
        if p < 1.0 {
            eval /= p;
        }
    }
    eval * t.retry_factor(r.retries, r.target)
}

/// FUN_004C2438: the history weight of the i-th of n entries (oldest first), (1 − cos(π (i + 1) / n)) / 2.
pub fn history_weight(i: usize, n: usize) -> f32 {
    let f = (i + 1) as f32 / n as f32;
    let c = if !(0.0 < f) {
        1.0
    } else if f < 1.0 {
        (f * std::f32::consts::PI).cos()
    } else {
        -1.0
    };
    (1.0 - c) * 0.5
}

/// FUN_004C1BF8: the skill estimate, −1 without a history. The weighted mean e of the history's skills (entries
/// with +0x1C set; paced by +6 bit 7 and +5 = 0xFF), then the open races at or past their target retries whose
/// skill is at most e and that are not aside are averaged in unweighted; the smaller of the two.
pub fn skill_estimate(t: &DynTune, history: &[RaceStat], open: &[RaceStat], order_difficulty: f32) -> f32 {
    let n = history.len();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for (i, h) in history.iter().enumerate() {
        let w = history_weight(i, n);
        a += race_skill(t, h, h.paced, order_difficulty) * w;
        b += w;
    }
    if !(0.0 < b) {
        return -1.0;
    }
    let e = a / b;
    let (mut c, mut d) = (0.0f32, 0.0f32);
    for r in open.iter().filter(|r| r.target <= r.retries) {
        let s = race_skill(t, r, r.paced && !r.aside, order_difficulty);
        if s <= e && !r.aside {
            c += s;
            d += 1.0;
        }
    }
    if d <= 0.0 { e } else { e.min((a + c) / (b + d)) }
}

/// FUN_004C2368(flow): the career difficulty: `SkillMultiplierAtCareerStart` × the order's difficulty, blended
/// toward the estimate by min(history fade, applicability) (FUN_004C2198).
pub fn career_difficulty(t: &DynTune, order_difficulty: f32, estimate: f32, played: i32, flow: i32, count: i32) -> f32 {
    let base = t.at_career_start * order_difficulty;
    if estimate == -1.0 {
        return base;
    }
    let a = t.history_fade(played).min(t.applicability(flow, count));
    estimate * a + base * (1.0 - a)
}

/// A mediator tune's dynamic-difficulty fields (`*.mediator`, FUN_003F69F8).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mediator {
    /// +0x10 `SpeedToDifficultyFudgeFactor`, +0x14 / +0x18 `RubberBandingDifficultyIncreaseMapping` /
    /// `…DecreaseMapping`, +0x1C / +0x20 `LowestAllowedRubberBanding` / `HighestAllowedRubberBanding`.
    pub fudge: f32,
    pub increase: f32,
    pub decrease: f32,
    pub lowest: f32,
    pub highest: f32,
}

impl Mediator {
    pub fn load(t: &Tune) -> Mediator {
        Mediator {
            fudge: t.f32("SpeedToDifficultyFudgeFactor", 0.0),
            increase: t.f32("RubberBandingDifficultyIncreaseMapping", 0.0),
            decrease: t.f32("RubberBandingDifficultyDecreaseMapping", 0.0),
            lowest: t.f32("LowestAllowedRubberBanding", 0.0),
            highest: t.f32("HighestAllowedRubberBanding", 0.0),
        }
    }

    /// FUN_003F68F8: with AI racers, the rubber-band scale +0x3C = ((x − 1) k + 1) / 2 clamped to the allowed range
    /// (k the increase mapping for x ≥ 1, else the decrease one); returns the ratio it realises, (2s − 1) / k + 1,
    /// or 1 (and +0x3C left at 0.5) without AI.
    pub fn rubber_scale(&self, x: f32, ai: usize) -> (f32, Option<f32>) {
        if ai == 0 {
            return (1.0, None);
        }
        let k = if 1.0 <= x { self.increase } else { self.decrease };
        let s = (((x - 1.0) * k + 1.0) * 0.5).min(self.highest).max(self.lowest);
        ((s + s - 1.0) * (1.0 / k) + 1.0, Some(s))
    }

    /// FUN_003F6628: per AI car (its upgrade range r = fudge × (top speed of the full upgrade − of none, the
    /// configs +0x38 / +0x34 → +0x60 +0x0C) / 150, and u0 its base upgrade FUN_004B1FB0(the vehicle entry, the
    /// mediator's key) = (key − `AiCORangeStart`) / (`AiCORangeEnd` − start)), the upgrade level lvl =
    /// clamp(round((ratio − 1) · 100 / r) + ⌊u0 · 100⌋, 0, 100) stored with the car's config (FUN_004ADD20), and its
    /// realised share (lvl − ⌊u0 · 100⌋) · r / 100 (0 when r ≤ 0, level unchanged). Returns the levels and 1 + the
    /// shares' mean.
    pub fn ai_upgrades(&self, ratio: f32, cars: &[(f32, f32)]) -> (Vec<Option<i32>>, f32) {
        if cars.is_empty() {
            return (Vec::new(), 1.0);
        }
        let mut sum = 0.0;
        let mut levels = Vec::new();
        for &(speed_range, u0) in cars {
            let r = self.fudge * (speed_range / 150.0);
            if 0.0 < r {
                let d = (ratio - 1.0) * 100.0 / r;
                let d = if 0.0 <= d { d + 0.5 } else { d - 0.5 };
                let base = (u0 * 100.0) as i32;
                let lvl = (d as i32 + base).clamp(0, 100);
                sum += (lvl - base) as f32 * r / 100.0;
                levels.push(Some(lvl));
            } else {
                levels.push(None);
            }
        }
        (levels, sum / cars.len() as f32 + 1.0)
    }

    /// FUN_003F65B8: the upgrades realise f, the rubber band the rest x = ratio − f + 1, which realises g; returns
    /// the levels, the scale and the realised ratio f − 1 + g.
    pub fn apply(&self, ratio: f32, cars: &[(f32, f32)]) -> (Vec<Option<i32>>, Option<f32>, f32) {
        let (levels, f) = self.ai_upgrades(ratio, cars);
        let x = ratio - f + 1.0;
        let (g, s) = self.rubber_scale(x, cars.len());
        (levels, s, ratio - ((x - g) + 1.0) + 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Option<(DynTune, Mediator)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/progress");
        let d = Tune::parse(&mc3_assets::fs::read_to_string(dir.join("dynamicdifficulty.progress")).ok()?);
        let m = Tune::parse(&mc3_assets::fs::read_to_string(dir.join("checkpoint.mediator")).ok()?);
        Some((DynTune::load(&d), Mediator::load(&m)))
    }

    #[test]
    fn retries_scale_the_skill_and_the_history_weights_the_recent() {
        let Some((t, _)) = shipped() else { return };
        assert_eq!((t.lowest, t.highest, t.fade_end, t.tokyo.2), (10.0, 20.0, 7, 5));
        assert_eq!(t.for_order(1, 1, 201), 10.0);
        assert!((t.retry_factor(0.0, 1.0) - 1.35).abs() < 1e-6);
        assert_eq!(t.retry_factor(1.0, 1.0), 1.0);
        assert!((t.retry_factor(2.0, 1.0) - 0.85).abs() < 1e-6);
        assert!((t.retry_factor(9.0, 1.0) - 0.7).abs() < 1e-6, "capped at 3 × the target");
        assert_eq!(history_weight(3, 4), 1.0);
        assert!(history_weight(0, 4) < history_weight(1, 4));
        let r = |eval| RaceStat { eval, retries: 1.0, target: 1.0, paced: false, pace: 0.0, aside: false };
        assert_eq!(skill_estimate(&t, &[], &[], 10.0), -1.0);
        let e = skill_estimate(&t, &[r(10.0), r(12.0)], &[r(8.0)], 10.0);
        let (w0, w1) = (history_weight(0, 2), history_weight(1, 2));
        assert!((e - (10.0 * w0 + 12.0 * w1 + 8.0) / (w0 + w1 + 1.0)).abs() < 1e-5);
        assert!((career_difficulty(&t, 10.0, 12.0, 0, 0, 0) - 8.8).abs() < 1e-5, "no history fade yet");
        assert!((career_difficulty(&t, 10.0, 12.0, 7, 0, 6) - 12.0).abs() < 1e-5);
    }

    #[test]
    fn the_ratio_goes_to_upgrades_then_to_the_rubber_band() {
        let Some((_, m)) = shipped() else { return };
        let (levels, s, done) = m.apply(1.1, &[(50.0, 0.5), (0.0, 0.0)]);
        // r = 1.8 × 50 / 150 = 0.6; d = 10 / 0.6 + 0.5 → 17; level 67, share 0.102.
        assert_eq!(levels, vec![Some(67), None]);
        let f = 1.0 + 0.17 * 0.6 / 2.0;
        let x = 1.1 - f + 1.0;
        let sc = (((x - 1.0) * m.increase + 1.0) * 0.5).clamp(m.lowest, m.highest);
        assert!((s.unwrap() - sc).abs() < 1e-5);
        assert!((done - (f - 1.0 + (2.0 * sc - 1.0) / m.increase + 1.0)).abs() < 1e-5);
        assert_eq!(m.rubber_scale(1.0, 0), (1.0, None));
    }
}

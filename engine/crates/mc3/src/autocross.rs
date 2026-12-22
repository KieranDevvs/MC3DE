//! Autocross races (type 21, race class vtable 0x630628, constructor FUN_003F1B28 on the checkpoint base FUN_003F3100;
//! race.md "Autocross"): a time trial against six generated "slot" racers. The race's `.autox` table gives, per car,
//! two sets of split times (one per checkpoint); the target time is the best slot's last split. The player's splits
//! are recorded as checkpoints are passed, each with its delta against the best splits (the lap counter's flash), and
//! the finish counts the best lap: won when no slot beat it.

use crate::engine_sound::Lcg;

/// FUN_0034B3A8: a single-player session's slot count for race type 0x15 (session +0x40; FUN_003F2B88 caps it at 8).
pub const SLOTS: usize = 6;
/// Each car's split sets hold up to 20 times (0x50 bytes).
pub const MAX_SPLITS: usize = 20;
/// FUN_003F1CC0: every set starts at 120.0 for the race's checkpoints; a short level-100 line pads with 180.0.
const PRESET: f32 = 120.0;
const PAD: f32 = 180.0;
/// FUN_003F20F0: the splits and best splits before the target is drawn (599.0); FUN_003F1B28 / FUN_003F2D28: the
/// target's start value 999.0.
const NO_TIME: f32 = 599.0;
const NO_TARGET: f32 = 999.0;

/// One car's two split sets (world +0x12F0 + car · 0xA0: level 0 at +0x00, level 100 at +0x50).
pub type AutoxRow = [[f32; MAX_SPLITS]; 2];

/// FUN_003F1CC0: `tune/race/<race>.autox`, one line per car: `<car> <level> <count> <times…>`. `cars` is the vehicle
/// table in `vehicle.lst` order (DAT_006E0170, FUN_004B2A90); `n` the race's checkpoint count (+0x24). Unknown cars
/// are skipped; level 0 fills the first set, any other level the second. A level-100 line with fewer than `count`
/// values whose first set's entry `count − 1` is not 120 gets the first set copied over the second; the entries
/// still missing are then 180 (the first set from the first missing index, the second from the one before it, as
/// the loop's offset is one entry lower there; never index 0).
pub fn parse_autox(text: &str, cars: &[String], n: usize) -> Vec<AutoxRow> {
    let n = n.min(MAX_SPLITS);
    let mut rows = vec![[[0.0f32; MAX_SPLITS]; 2]; cars.len()];
    for row in &mut rows {
        for set in row.iter_mut() {
            set[..n].fill(PRESET);
        }
    }
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(level), Some(count)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let car = cars.iter().position(|c| c.eq_ignore_ascii_case(name));
        let level: i32 = level.parse().unwrap_or(0);
        let count = (count.parse::<i32>().unwrap_or(0).max(0) as usize).min(MAX_SPLITS);
        let set = usize::from(level != 0);
        let mut got = 0;
        for v in parts.take(count) {
            if let Some(c) = car {
                rows[c][set][got] = v.parse().unwrap_or(0.0);
            }
            got += 1;
        }
        let Some(c) = car else { continue };
        if got != count && level == 100 && 0 < count && rows[c][0][count - 1] != PRESET {
            rows[c][1] = rows[c][0];
        }
        for k in got..count {
            if k != 0 {
                if set == 0 {
                    rows[c][0][k] = PAD;
                } else {
                    rows[c][1][k - 1] = PAD;
                }
            }
        }
    }
    rows
}

/// FUN_0035CB18: two times show the same `m:ss:hh` (whole minutes, seconds % 60 and hundredths % 100 equal).
pub fn same_shown(a: f32, b: f32) -> bool {
    (a / 60.0) as i32 == (b / 60.0) as i32 && a as i32 % 60 == b as i32 % 60 && (a * 100.0) as i32 % 100 == (b * 100.0) as i32 % 100
}

/// A slot racer (race +0x12F8 + j · 0x5C): its car (+0x58, a name only) and its splits.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub car: usize,
    pub splits: Vec<f32>,
}

/// The autocross class's state: the slots and best splits shared by the race, the split table and delta of player 1
/// (`splits`, `delta`) and of the other local players (`others`, M-01).
#[derive(Clone, Debug)]
pub struct Autocross {
    /// Race +0x24: the checkpoint count, one split each.
    pub n: usize,
    pub slots: Vec<Slot>,
    /// +0x12E0 the target time (the best slot's last split), +0x12E8 its slot, +0x12FC the best splits.
    pub target: f32,
    pub target_slot: Option<usize>,
    pub best_splits: Vec<f32>,
    /// +0x12E4: the personal best (the profile value under `r:TI` + the race id; 0 without one).
    pub personal_best: f32,
    /// +0x134C: the player's splits this lap (−1 = not yet).
    pub splits: Vec<f32>,
    /// Racer +0x60: the last split's delta against the best split.
    pub delta: f32,
    /// Players 2..'s split tables (race +0x134C + racer · 0x50) and deltas (their racer +0x60): FUN_003F26C8 writes
    /// every local player's. `swap_local` trades one with player 1's for a call.
    pub others: Vec<(Vec<f32>, f32)>,
    /// Each slot's car table name (FUN_003F2B88; its record's name through the string table), for the results.
    pub names: Vec<String>,
}

/// FUN_003F26C8: equal displayed times favour the earlier racer in the list.
pub fn time_place(times: &[f32], j: usize) -> i32 {
    1 + (0..times.len()).filter(|&i| {
        if same_shown(times[j], times[i]) { i < j } else { times[i] < times[j] }
    }).count() as i32
}

impl Autocross {
    /// FUN_003F2B88 (from the loader FUN_003F1CC0): the slots, min(session +0x40, 8) of them (`cars`: the session
    /// slots' cars, FUN_004BE838); a slot whose session car is −1 (every slot of an arcade session, FUN_0034B510) gets
    /// rand() % the car count on the simulation stream.
    pub fn new(n: usize, cars: &[i32], car_count: usize, rand: &mut Lcg) -> Autocross {
        let n = n.min(MAX_SPLITS);
        let slots = cars.iter().take(8).map(|&c| Slot { car: if c < 0 { rand.next() as usize % car_count.max(1) } else { c as usize }, splits: vec![0.0; n] }).collect();
        Autocross { n, slots, target: NO_TARGET, target_slot: None, best_splits: vec![NO_TIME; n], personal_best: 0.0, splits: vec![NO_TIME; n], delta: 0.0, others: Vec::new(), names: Vec::new() }
    }

    /// FUN_003F20F0 (race vt+0xEC, at load) → FUN_003F2D28: the slots' times and the target. Each slot's times come
    /// from the session slot's car (FUN_004BE838, `session[j].0`); when that is −1 (every arcade slot) FUN_004AF820
    /// resolves the session's own car `car` (the player's). Skill p = the session slot's byte +0x29C (FUN_004BE870,
    /// `session[j].1`) when its flag +0x278 is set (FUN_004BE900: a career slot, FUN_004CD2B0), else rand() % 101;
    /// r = (rand() & 0x7FFF) / 32768;
    /// split k = (lo_k + (hi_k − lo_k) · p · 0.01 + (k / n) · (r − 0.5)) · s, s = 1.1 in rain (session +8 = 2, the
    /// weather) else 1.05. The smallest last split is the target, its splits the best splits; then each other slot
    /// (in order, with the earlier ones already scaled) is scaled by 1 + 0.01 · the slots with a smaller last split.
    pub fn set_target(&mut self, rows: &[AutoxRow], car: Option<usize>, session: &[(i32, Option<i8>)], rainy: bool, rand: &mut Lcg) {
        let n = self.n;
        let s = if rainy { 1.1 } else { 1.05 };
        self.target = NO_TARGET;
        self.target_slot = None;
        let empty = [[PRESET; MAX_SPLITS]; 2];
        for j in 0..self.slots.len() {
            let (c, skill) = session.get(j).copied().unwrap_or((-1, None));
            let c = if c < 0 { car } else { Some(c as usize) };
            let row = c.and_then(|c| rows.get(c)).unwrap_or(&empty);
            let p = match skill {
                Some(u) => f32::from(u),
                None => (rand.next() % 101) as f32,
            };
            let r = rand.next() as f32 * 3.051_757_8e-5;
            for k in 0..n {
                let (lo, hi) = (row[0][k], row[1][k]);
                self.slots[j].splits[k] = (lo + (hi - lo) * p * 0.01 + (k as f32 / n as f32) * (r - 0.5)) * s;
            }
            if let Some(&last) = self.slots[j].splits.last() {
                if last < self.target {
                    self.target = last;
                    self.target_slot = Some(j);
                    self.best_splits = self.slots[j].splits.clone();
                }
            }
        }
        if n == 0 {
            return;
        }
        for i in 0..self.slots.len() {
            if Some(i) == self.target_slot {
                continue;
            }
            let mine = self.slots[i].splits[n - 1];
            let faster = self.slots.iter().filter(|o| o.splits[n - 1] < mine).count();
            for t in &mut self.slots[i].splits {
                *t *= faster as f32 * 0.01 + 1.0;
            }
        }
    }

    /// The autocross mediator's career vt+0x34 FUN_003F7140 (vtable 0x6308B8) → FUN_003F71E0(ratio, mediator): the
    /// step the slots allow toward the record's difficulty ratio (record +0x10 / +0x14). `steps` holds, per slot j
    /// (j < the racer list's count vt+0x60 − 1: the slots, one local player), the slot car's range
    /// s_j = FUN_003F69B0 = (`AiCORangeEnd` u8 +0x0F − `AiCORangeStart` s16 +0x10) / 100 · 0.4 (the vehicle table
    /// DAT_006E0170 at slot +0x58) and the session slot's byte p_j +0x29C (FUN_004BE870, without the flag test). For
    /// each s_j > 0: q = (ratio − 1) · 100 / s_j ± 0.5 (+ when q ≥ 0), v = clamp(trunc(q) + p_j, 0, 100) (`pminw` /
    /// `pmaxw`), w = (v − p_j) · s_j / 100; the result is 1 + the largest w (above 0), 1 with no slot. FUN_003F2B58
    /// stores v at slot +0x54, which nothing reads (2026-12-14).
    pub fn career_step(ratio: f32, steps: &[(f32, i8)]) -> f32 {
        if steps.is_empty() {
            return 1.0;
        }
        let x = ratio - 1.0;
        let mut best = 0.0f32;
        for &(s, p) in steps {
            if 0.0 < s {
                let mut q = x * 100.0 / s;
                q = if 0.0 <= q { q + 0.5 } else { q - 0.5 };
                let p = i32::from(p);
                let v = (q as i32).wrapping_add(p).clamp(0, 100);
                let w = (v - p) as f32 * s / 100.0;
                if best < w {
                    best = w;
                }
            }
        }
        best + 1.0
    }

    /// FUN_003F7140: a car's range s = FUN_003F69B0 (vehicle-list `AiCORangeStart` / `AiCORangeEnd`).
    pub fn slot_range(start: i32, end: i32) -> f32 {
        (end - start) as f32 / 100.0 * 0.4
    }

    /// FUN_003F7140: the record's difficulty, once (+0x07): +0x14 · ((r − ((r − f) + 1)) + 1), r = +0x10 / +0x14,
    /// f = `career_step(r, …)`, through the record's vt+0x0C.
    pub fn career_difficulty(difficulty: f32, default: f32, steps: &[(f32, i8)]) -> f32 {
        let r = difficulty / default;
        let f = Self::career_step(r, steps);
        default * ((r - ((r - f) + 1.0)) + 1.0)
    }

    /// FUN_003F23A8 (race vt+0x30). The saved time belongs to this city and race only.
    pub fn reset(&mut self, stats: &crate::stats::Stats, race_id: i32, single_player: bool) {
        self.personal_best = match u16::try_from(race_id).ok().and_then(|id| stats.get_id("r:TI", id)) {
            Some(crate::stats::Value::Float(t)) if single_player && t.is_finite() && t > 0.0 => t,
            _ => 0.0,
        };
        self.delta = 0.0;
        self.splits.iter_mut().for_each(|t| *t = -1.0);
        for (splits, delta) in &mut self.others {
            splits.iter_mut().for_each(|t| *t = -1.0);
            *delta = 0.0;
        }
    }

    /// Local player `i + 2`'s split table and delta in place of player 1's (call again to trade them back): the
    /// record / lap / place steps then run for that player.
    pub fn swap_local(&mut self, i: usize) {
        while self.others.len() <= i {
            // As the race reset FUN_003F23A8 leaves a table: every split unset.
            self.others.push((vec![-1.0; self.n], 0.0));
        }
        let (splits, delta) = &mut self.others[i];
        std::mem::swap(&mut self.splits, splits);
        std::mem::swap(&mut self.delta, delta);
    }

    /// FUN_003F26C8 (race vt+0x3C, every unpaused frame before the race update): with k = the passed count − 1 below
    /// 20 and split k not yet set, split k = the last pass time − the lap start and the delta = it − best split k.
    pub fn record_split(&mut self, passed: usize, last_pass: f32, lap_start: f32) {
        let Some(k) = passed.checked_sub(1).filter(|&k| k < MAX_SPLITS && k < self.n) else { return };
        if self.splits[k] < 0.0 {
            self.splits[k] = last_pass - lap_start;
            self.delta = self.splits[k] - self.best_splits[k];
        }
    }

    /// FUN_003F24C0's career case (DAT_00619B00 = 2, 0x3F25F8): with split 0 set, the time (the best splits' last) at
    /// which a lap ends the race.
    pub fn career_target(&self) -> Option<f32> {
        (0 < self.n && 0.0 < self.splits[0]).then(|| self.best_splits[self.n - 1])
    }

    /// FUN_003F24C0 (race vt+0x138) after the base lap's best lap: with split 0 set, a best lap at or below the best
    /// splits' last (or showing the same) makes this lap's splits the best splits, the last one the best lap (outside
    /// session mode 2); the splits are cleared and, for one local player, a best lap below the personal best
    /// replaces it.
    pub fn lap(&mut self, best_lap: f32, career: bool) {
        let n = self.n;
        if n == 0 || self.splits[0] <= 0.0 {
            return;
        }
        let best = self.best_splits[n - 1];
        if !career && (best_lap <= best || same_shown(best_lap, best)) {
            self.best_splits.copy_from_slice(&self.splits);
            self.best_splits[n - 1] = best_lap;
        }
        self.splits.iter_mut().for_each(|t| *t = -1.0);
        if best_lap < self.personal_best {
            self.personal_best = best_lap;
        }
    }

    /// FUN_003F29D0 (race vt+0x140, the finish): place 1 + the slots whose last split is below the best lap (not
    /// counting one that shows the same time); won at place 1. The racer's finish time becomes its best lap.
    pub fn place(&self, best_lap: f32) -> i32 {
        let n = self.n;
        1 + self.slots.iter().filter(|s| n > 0 && s.splits[n - 1] < best_lap && !same_shown(best_lap, s.splits[n - 1])).count() as i32
    }

    /// The slots' records in the racer list +0x15D0 (after the local players): finished (FUN_003F29D0 marks them
    /// at the player's finish) with the finish time +0x0C = the slot's last split (FUN_003F20F0).
    pub fn slot_times(&self) -> Vec<f32> {
        self.slots.iter().map(|s| if self.n > 0 { s.splits[self.n - 1] } else { 0.0 }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autox_lines_fill_both_sets_and_pad() {
        let cars = vec!["vp_a".to_string(), "vp_b".to_string()];
        let rows = parse_autox("vp_a 0 2 11.5 23.0\nvp_a 100 2 9.5 22.0\nvp_x 0 2 1 2\nvp_b 0 3 4.0\n", &cars, 3);
        assert_eq!(&rows[0][0][..3], &[11.5, 23.0, 120.0]);
        assert_eq!(&rows[0][1][..3], &[9.5, 22.0, 120.0]);
        // A short level-0 line: the missing entries 180 (index 0 never).
        assert_eq!(&rows[1][0][..3], &[4.0, 180.0, 180.0]);
        // A short level-100 line after a level-0 line with entry count − 1 set: the first set is copied over the
        // second (replacing the 5 just read), then padded one entry lower (entries 0 and 1, not 2).
        let rows = parse_autox("vp_a 0 3 1 2 3\nvp_a 100 3 5\n", &cars, 3);
        assert_eq!(&rows[0][1][..3], &[180.0, 180.0, 3.0]);
    }

    #[test]
    fn target_is_the_best_slot_and_others_slow_down() {
        let cars: Vec<String> = (0..94).map(|i| format!("vp_{i}")).collect();
        let mut rows = vec![[[120.0; MAX_SPLITS]; 2]; 94];
        rows[13][0][..2].copy_from_slice(&[11.0, 23.0]);
        rows[13][1][..2].copy_from_slice(&[10.0, 22.0]);
        let mut rand = Lcg::new(1);
        let mut a = Autocross::new(2, &[-1; SLOTS], cars.len(), &mut rand);
        assert_eq!(a.slots.len(), SLOTS);
        a.set_target(&rows, Some(13), &[], false, &mut rand);
        let t = a.target_slot.unwrap();
        assert_eq!(a.target, a.slots[t].splits[1]);
        assert_eq!(a.best_splits, a.slots[t].splits);
        // Every slot lies between the fast and slow sets × 1.05 (the jitter is ±0.25 at the last split), and only
        // the target slot keeps its unscaled times.
        for (j, s) in a.slots.iter().enumerate() {
            assert!(s.splits[1] >= 22.0 * 1.05 - 0.3 && s.splits[1] <= 23.0 * 1.05 * 1.06 + 0.3, "{s:?}");
            assert!(j == t || a.target < s.splits[1]);
        }
    }

    #[test]
    fn career_slots_use_their_cars_and_skills() {
        let mut rows = vec![[[120.0; MAX_SPLITS]; 2]; 3];
        rows[1][0][..2].copy_from_slice(&[10.0, 20.0]);
        rows[1][1][..2].copy_from_slice(&[8.0, 16.0]);
        let mut rand = Lcg::new(1);
        let mut a = Autocross::new(2, &[1], 3, &mut rand);
        // Slot 0: car 1 at skill 50 (no rand for p), so 18 + (r − 0.5) / 2 before × 1.05.
        a.set_target(&rows, Some(2), &[(1, Some(50))], false, &mut rand);
        let t = a.slots[0].splits[1] / 1.05;
        assert!((17.75..=18.25).contains(&t), "{t}");
    }

    #[test]
    fn career_step_by_slot_ranges() {
        // No slot, or a ratio of 1: no step.
        assert_eq!(Autocross::career_step(1.3, &[]), 1.0);
        assert_eq!(Autocross::career_step(1.0, &[(0.4, 20)]), 1.0);
        // s = 0.4 (range 100): q = 0.1 · 100 / 0.4 + 0.5 = 25.5 → 25; v = 45; w = 25 · 0.4 / 100 = 0.1.
        assert!((Autocross::career_step(1.1, &[(0.4, 20)]) - 1.1).abs() < 1e-6);
        // Capped at 100: p = 90 only allows 10 → w = 0.04; the best slot counts (s = 0.2: 50 → w = 0.1).
        assert!((Autocross::career_step(1.1, &[(0.4, 90)]) - 1.04).abs() < 1e-6);
        assert!((Autocross::career_step(1.1, &[(0.4, 90), (0.2, 0)]) - 1.1).abs() < 1e-6);
        // Below 1 the steps are negative and the largest w stays 0.
        assert_eq!(Autocross::career_step(0.8, &[(0.4, 50)]), 1.0);
        assert!((Autocross::slot_range(0, 255) - 1.02).abs() < 1e-6);
        assert!((Autocross::career_difficulty(0.55, 0.5, &[(0.4, 20)]) - 0.55).abs() < 1e-6);
    }

    #[test]
    fn timed_slots_keep_their_places_on_displayed_ties() {
        let mut a = Autocross::new(1, &[0, 0, 0], 1, &mut crate::engine_sound::Lcg::default());
        let times = [40.005, 39.0, 40.001, 45.0];
        for (slot, time) in a.slots.iter_mut().zip(&times[1..]) {
            slot.splits[0] = *time;
        }
        assert_eq!(a.place(times[0]), 2);
        assert_eq!(a.place(50.0), 4);
        assert_eq!((0..4).map(|i| time_place(&times, i)).collect::<Vec<_>>(), [2, 1, 3, 4]);
    }

    #[test]
    fn records_survive_restart_and_profile_reload() {
        use crate::{racestats, save::Save, stats::Stats};
        let mut a = Autocross::new(3, &[0], 1, &mut crate::engine_sound::Lcg::default());
        let mut stats = Stats::new();
        let id = racestats::race_id(Some(0), Some(63), 21, 3, 3);
        let mut save = Save::new("Test");
        for (finished, lap, expected) in [(false, 29.0, 0.0), (true, 42.0, 42.0), (true, 50.0, 42.0), (true, 38.5, 38.5)] {
            let slot = racestats::Slot {
                won: false, finished, time: 130.0, best_lap: lap, best_lap_distance: 1.0, place: 2, vehicle: None,
            };
            racestats::record(&mut stats, 1, true, 21, id, &slot, &Default::default());
            a.reset(&stats, id, true);
            assert_eq!(a.personal_best, expected);
            save.set_stats(&stats);
            let loaded: Save = serde_json::from_slice(&serde_json::to_vec(&save).unwrap()).unwrap();
            stats = loaded.stats();
            a.reset(&stats, id, true);
            assert_eq!(a.personal_best, expected);
        }
        for (other, single) in [(id + 1, true), (id | 4096, true), (-1, true), (id, false)] {
            a.reset(&stats, other, single);
            assert_eq!(a.personal_best, 0.0);
        }
        a.reset(&stats, id, true);
        a.record_split(1, 12.0, 0.0);
        a.lap(37.0, false);
        assert_eq!(a.personal_best, 37.0);
        a.reset(&Save::new("Other").stats(), id, true);
        assert_eq!(a.personal_best, 0.0);
    }

    #[test]
    fn splits_deltas_laps_and_place() {
        let mut a = Autocross { n: 2, slots: vec![Slot { car: 0, splits: vec![10.0, 20.0] }, Slot { car: 1, splits: vec![11.0, 22.0] }], target: 20.0, target_slot: Some(0), best_splits: vec![10.0, 20.0], personal_best: 0.0, splits: vec![-1.0; 2], delta: 0.0, others: Vec::new(), names: Vec::new() };
        a.record_split(0, 0.0, 0.0);
        assert_eq!(a.splits, vec![-1.0, -1.0]);
        a.record_split(1, 109.5, 100.0);
        assert_eq!((a.splits[0], a.delta), (9.5, -0.5));
        // Only the first record of a split counts.
        a.record_split(1, 111.0, 100.0);
        assert_eq!(a.splits[0], 9.5);
        // A lap of 19 s beats the best splits: they become this lap's, the last the lap time; the splits clear.
        // In the career they stay the target instead, and with split 0 set they are what a lap has to beat.
        assert_eq!(a.career_target(), Some(20.0));
        let mut c = a.clone();
        c.lap(19.0, true);
        assert_eq!((c.best_splits.clone(), c.career_target()), (vec![10.0, 20.0], None));
        a.lap(19.0, false);
        assert_eq!(a.best_splits, vec![9.5, 19.0]);
        assert_eq!(a.splits, vec![-1.0, -1.0]);
        // Place: slots with a last split below the best lap (a same-shown time does not count).
        assert_eq!(a.place(19.0), 1);
        assert_eq!(a.place(21.0), 2);
        assert_eq!(a.place(20.004), 1);
        assert_eq!(a.place(30.0), 3);
        assert_eq!(a.slot_times(), vec![20.0, 22.0]);
        assert!(same_shown(61.234, 61.239) && !same_shown(61.23, 61.25));
    }

    #[test]
    fn each_local_player_keeps_its_own_splits() {
        let mut a = Autocross { n: 2, slots: Vec::new(), target: 20.0, target_slot: None, best_splits: vec![10.0, 20.0], personal_best: 0.0, splits: vec![-1.0; 2], delta: 0.0, others: Vec::new(), names: Vec::new() };
        a.record_split(1, 9.0, 0.0);
        a.swap_local(0);
        assert_eq!((a.splits.clone(), a.delta), (vec![-1.0, -1.0], 0.0));
        a.record_split(1, 11.0, 0.0);
        a.swap_local(0);
        assert_eq!((a.splits[0], a.delta), (9.0, -1.0));
        assert_eq!((a.others[0].0[0], a.others[0].1), (11.0, 1.0));
        // Player 2's lap beats the best splits: they are the race's, shared by both.
        a.swap_local(0);
        a.record_split(2, 18.0, 0.0);
        a.lap(18.0, false);
        a.swap_local(0);
        assert_eq!(a.best_splits, vec![11.0, 18.0]);
        assert_eq!(a.splits[0], 9.0);
    }
}

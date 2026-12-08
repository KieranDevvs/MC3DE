//! The career flow (X-13; progress.md "Career flow"): the `flow` object (FUN_004C38B0, career +0x10) that keeps the
//! knowledge base stocked with races. It advances the career order (CO) and its window, takes on hookmen, gives
//! each open hookman a race, keeps the side-quest and filler races topped up per city and reopens delayed races.
//! Races are chosen by the weighted-attribute selectors (FUN_005D4398 over FUN_004CA9E0 "raceselect" and
//! FUN_004C5718 "hookmenselect").
//!
//! Two random streams: the flow's own draws use the knowledge base's `Seed` (+0xAE4); the selectors draw from the
//! global DAT_006D5558, which each selector's constructor sets to the knowledge base's seed at boot
//! ([`Flow::sel_seed`]).

use crate::career::{self, reward, Kind, Tables, Unlocker};
use crate::kb::Kb;
use crate::stats::{Mode, Value};
use crate::taskmgr::{Field, Fields};
use mc3_assets::tune::Tune;

/// An attribute's weights (a, b, c) and an attribute's result (r0, r1, r2).
pub type Triple = [f32; 3];

/// The MSVC `rand` step's 15 bits.
pub(crate) fn lcg(seed: &mut i32) -> i32 {
    *seed = seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
    (*seed >> 16) & 0x7FFF
}

/// The draw r = bits × 3.0517578e-05 (f32).
pub(crate) fn draw(seed: &mut i32) -> f32 {
    lcg(seed) as f32 * 3.051_757_8e-5
}

/// The interpolation the career uses between two integers (FUN_004C4778, FUN_004C5020, FUN_004D11B0): towards a
/// larger `hi` floor(lo + (hi − lo + 1) f) capped at `hi`, towards a smaller one ceil(lo + (hi − lo − 1) f) floored
/// at `hi` (FUN_0041CD58 floor, FUN_0041CDB8 ceil).
pub fn interp(lo: i32, hi: i32, f: f32) -> i32 {
    if lo < hi {
        let v = (lo as f32 + (hi - (lo - 1)) as f32 * f).floor() as i32;
        if v < hi { v } else { hi }
    } else {
        let v = (lo as f32 + (hi - (lo + 1)) as f32 * f).ceil() as i32;
        if hi < v { v } else { hi }
    }
}

/// FUN_005D3D00: a candidate's evaluation. An attribute with c = 0 is skipped; one with a = 0, or whose result has
/// r0 = 0 and r2 ≠ 0, fails the candidate (0). Else with w = r2·c: Π(r0·a·w + 1 − w) · (1 + Σ r1·b·w) / Σ w.
pub fn evaluate(weights: &[Triple], mut attr: impl FnMut(usize) -> Triple) -> f32 {
    let mut res = vec![[0.0f32; 3]; weights.len()];
    for (i, w) in weights.iter().enumerate() {
        if w[2] == 0.0 {
            continue;
        }
        if w[0] == 0.0 {
            return 0.0;
        }
        let r = attr(i);
        res[i] = r;
        if r[0] == 0.0 && r[2] != 0.0 {
            return 0.0;
        }
    }
    let (mut sum, mut num, mut prod) = (0.0f32, 1.0f32, 1.0f32);
    for (r, w) in res.iter().zip(weights) {
        let k = r[2] * w[2];
        sum += k;
        num += r[1] * w[1] * k;
        prod *= (r[0] * w[0] * k + 1.0) - k;
    }
    prod * (num / sum)
}

/// FUN_005D3F10: the index of the smallest kept evaluation (the first; with ties, a draw picks among them).
fn argmin<C>(buf: &[(f32, C)], seed: &mut i32) -> usize {
    let (mut m, mut ties) = (0, 1);
    for j in 1..buf.len() {
        if buf[j].0 < buf[m].0 {
            m = j;
            ties = 1;
        } else if buf[j].0 == buf[m].0 {
            ties += 1;
        }
    }
    if 1 < ties {
        let pick = lcg(seed) % ties;
        let mut n = -1;
        for (j, e) in buf.iter().enumerate() {
            if e.0 == buf[m].0 {
                n += 1;
                if n == pick {
                    return j;
                }
            }
        }
    }
    m
}

/// FUN_005D4398 (FUN_005D4C70 is the same over another candidate type): walk the candidates (vt+0x30 first, its
/// result unused, then vt+0x34 until it fails); keep the best `keep` (+0x14) evaluations at least `min_eval`
/// (FUN_005D4048: a full buffer replaces its smallest by a larger one; an equal one only when a draw is below
/// (float)(1 / keep), integer division); drop those below the best × `ratio` (FUN_005D42B8); pick one with
/// probability proportional to its evaluation.
pub fn select<C: Copy>(
    weights: &[Triple],
    keep: usize,
    seed: &mut i32,
    min_eval: f32,
    ratio: f32,
    first: C,
    mut next: impl FnMut(&mut C) -> bool,
    mut attr: impl FnMut(usize, C) -> Triple,
) -> Option<C> {
    let mut buf: Vec<(f32, C)> = Vec::with_capacity(keep);
    let mut min = 0;
    let mut c = first;
    loop {
        let e = evaluate(weights, |i| attr(i, c));
        if min_eval <= e {
            if buf.len() < keep {
                buf.push((e, c));
                if buf.len() == keep {
                    min = argmin(&buf, seed);
                }
            } else if buf[min].0 < e
                || buf[min].0 == e && !((1 / keep as i32) as f32 <= draw(seed))
            {
                buf[min] = (e, c);
                min = argmin(&buf, seed);
            }
        }
        if !next(&mut c) {
            break;
        }
    }
    if buf.is_empty() {
        return None;
    }
    let mut best = 0;
    for j in 1..buf.len() {
        if buf[best].0 < buf[j].0 {
            best = j;
        }
    }
    let cut = buf[best].0 * ratio;
    buf.retain(|e| !(e.0 < cut));
    let total = buf.iter().fold(0.0f32, |s, e| s + e.0);
    let r = draw(seed) * (total - 0.0) + 0.0;
    let mut i = 0;
    let mut acc = 0.0f32;
    if 0.0 <= r {
        loop {
            acc += buf[i].0;
            i += 1;
            if buf.len() <= i || r < acc {
                break;
            }
        }
    }
    Some(buf[i.max(1) - 1].1)
}

/// Race selector attributes (the table at 0x66C9E8).
pub const RACE_ATTRIBUTES: usize = 25;

/// FUN_004CC800's defaults (DAT_006F3110): a = b = 1, c = 1 for attributes 0, 1, 2, 4, 5, 6, 9 and 11.
pub fn race_defaults() -> [Triple; RACE_ATTRIBUTES] {
    let mut w = [[1.0, 1.0, 0.0]; RACE_ATTRIBUTES];
    for i in [0, 1, 2, 4, 5, 6, 9, 11] {
        w[i][2] = 1.0;
    }
    w
}

/// The race selector (FUN_004CA9E0, 0x34 bytes, vtable 0x6340F0, tune `raceselect.progress`).
#[derive(Clone, Debug, PartialEq)]
pub struct RaceSelector {
    pub weights: [Triple; RACE_ATTRIBUTES],
    /// +0x20 `MinimalDistanceBetweenRaceStartPositions` (60).
    pub min_distance: f32,
    /// +0x24 the city filter (5 any), +0x28 the hookman (−1), +0x2C the hookman's car (−1), +0x30 the side-quest
    /// class (−1).
    pub city: i32,
    pub hookman: i32,
    pub vehicle: i32,
    pub class: i32,
}

impl RaceSelector {
    pub fn new(tune: Option<&Tune>) -> RaceSelector {
        RaceSelector {
            weights: race_defaults(),
            min_distance: tune.map_or(60.0, |t| t.f32("MinimalDistanceBetweenRaceStartPositions", 60.0)),
            city: 5,
            hookman: -1,
            vehicle: -1,
            class: -1,
        }
    }

    /// FUN_004CB130.
    pub fn reset_filters(&mut self) {
        self.class = -1;
        self.city = 5;
        self.hookman = -1;
        self.vehicle = -1;
    }

    /// FUN_004CB158: city, hookman and the hookman's car (its record's +5 when not negative).
    pub fn set_hookman(&mut self, t: &Tables, city: i32, hookman: i32) {
        self.city = city;
        self.hookman = hookman;
        self.vehicle = -1;
        if hookman != -1 {
            if let Some(h) = t.hook_recs.get(city as usize).and_then(|l| l.get(hookman as usize)) {
                if 0 <= h.vehicle as i8 {
                    self.vehicle = h.vehicle as i8 as i32;
                }
            }
        }
    }

    fn set(&mut self, i: usize, w: Triple) {
        self.weights[i] = w;
    }

    /// FUN_004CAC20: the hookman-race preset (mode bit 1 cruise and follow, bit 2 cruise and race to start).
    pub fn preset_hookman(&mut self, mode: u32) {
        self.weights = race_defaults();
        for i in [8, 19, 20, 21] {
            self.set(i, [1.0, 1.0, 1.0]);
        }
        self.set(11, [1.0, 1.0, 0.0]);
        self.set(22, [1.0, 1.0, 1.0]);
        if mode & 2 != 0 {
            self.set(14, [1.0, 3.0, 1.0]);
            self.set(17, [1.0, 1.0, 1.0]);
        }
        if mode & 1 != 0 {
            self.set(15, [1.0, 3.0, 1.0]);
            self.set(17, [1.0, 3.0, 1.0]);
        }
    }

    /// FUN_004CADF8: the filler preset.
    pub fn preset_filler(&mut self) {
        self.weights = race_defaults();
        self.set(9, [1.0, 1.0, 0.0]);
        for i in [10, 16, 24] {
            self.set(i, [1.0, 1.0, 1.0]);
        }
    }

    /// FUN_004CAEC8: the side-quest preset.
    pub fn preset_side_quest(&mut self) {
        self.preset_filler();
        self.set(24, [1.0, 1.0, 0.0]);
        self.set(8, [1.0, 1.0, 1.0]);
        self.set(1, [1.0, 1.0, 0.0]);
        self.set(2, [1.0, 1.0, 0.0]);
        self.set(3, [1.0, 1.0, 1.0]);
        self.set(6, [0.0, 0.0, 0.0]);
        self.set(7, [0.0, 0.0, 0.0]);
        self.set(23, [1.0, 1.0, 1.0]);
    }

    /// FUN_004CB028: the cruise-race preset.
    pub fn preset_cruise(&mut self) {
        self.weights = race_defaults();
        for i in 0..RACE_ATTRIBUTES {
            self.set(i, [1.0, 1.0, 0.0]);
        }
        for i in [0, 12, 18, 13] {
            self.set(i, [1.0, 1.0, 1.0]);
        }
    }

    /// vt+0x2C over the cities' races: (city, race).
    pub fn select(&self, t: &Tables, u: &Unlocker, kb: &Kb, seed: &mut i32, min_eval: f32, ratio: f32) -> Option<(usize, usize)> {
        let count = |c: usize| t.races.get(c).map_or(0, Vec::len);
        select(
            &self.weights,
            5,
            seed,
            min_eval,
            ratio,
            (0usize, 0usize),
            |c| {
                // FUN_004CAB28.
                c.1 += 1;
                if c.1 < count(c.0) {
                    return true;
                }
                c.1 = 0;
                loop {
                    c.0 += 1;
                    if 4 <= c.0 || count(c.0) != 0 {
                        break;
                    }
                }
                c.0 < 4
            },
            |i, (c, r)| self.attribute(t, u, kb, i, c, r),
        )
    }

    /// The race attributes (FUN_004CAA70 over the table at 0x66C9E8).
    pub fn attribute(&self, t: &Tables, u: &Unlocker, kb: &Kb, i: usize, city: usize, race: usize) -> Triple {
        let rec = &t.recs[city][race];
        let order = t.race_order[city][race];
        let co = kb.p.career_order;
        let window = kb.order_window;
        let (ci, ri) = (city as i8, race as i16);
        let yes = |b: bool| if b { 1.0 } else { 0.0 };
        match i {
            // FUN_004CBA00.
            0 => {
                if self.city == 5 {
                    [1.0, 0.0, 0.0]
                } else {
                    [yes(self.city == city as i32), 0.0, 1.0]
                }
            }
            1 => [yes(kb.open_count(ci, ri) == 0), 0.0, 1.0],
            2 => [yes(kb.put_aside_count(ci, ri) == 0), 0.0, 1.0],
            3 => [self.recency(kb, ci, ri), 0.0, 1.0],
            // FUN_004CBA48.
            4 => [yes(order < 201), 0.0, 1.0],
            // FUN_004CB4D0 → FUN_004D4378.
            5 => [yes(u.is_unlocked(&kb.p, Kind::Builtin(reward::RACE_C), ((city as i32) << 16) + race as i32, true)), 0.0, 1.0],
            // FUN_004CB528.
            6 => [
                match kb.previous_ago(ci, ri) {
                    Some(a) if a <= 29 => 0.02,
                    _ => 1.0,
                },
                0.0,
                1.0,
            ],
            // FUN_004CB590.
            7 => [
                match kb.previous_tokyo_ago(ci, ri) {
                    None => 1.0,
                    Some(a) => {
                        let f = (a as i32 - 15) as f32 * 0.04;
                        let f = if f < 1.0 { f } else { 1.0 };
                        if 0.01 < f { f } else { 0.01 }
                    }
                },
                0.0,
                1.0,
            ],
            // FUN_004CC028.
            8 => [yes(0 < rec.opponents), 0.0, 1.0],
            // FUN_004CB620.
            9 => {
                let w = window as i32;
                let d = (co as i32 - order as i32).abs();
                if d < w {
                    [1.0, 0.0, 1.0]
                } else {
                    let k = if order < co { 2.9 } else { 1.5 };
                    let f = 1.0 - (d - w) as f32 / (w as f32 * k);
                    [if 0.05 < f { f } else { 0.05 }, 0.0, 1.0]
                }
            }
            // FUN_004CB6E8.
            10 => {
                if co < 200 {
                    let d = co as i32 - order as i32;
                    if d < 0 {
                        let k = if 0 <= self.class { 4.0 } else { 1.6 };
                        let f = 1.0 - (-d) as f32 / (window as f32 * k);
                        [if 0.01 < f { f } else { 0.01 }, 1.0, 1.0]
                    } else {
                        let c = co as f32;
                        [1.0, 1.0 - d as f32 / (c + c), 1.0]
                    }
                } else {
                    [1.0, 1.0, 1.0]
                }
            }
            11 => [self.start_distance(t, kb, city, rec.start), 0.0, 1.0],
            // FUN_004CBAA0.
            12 => [yes(rec.race_type == 2), 0.0, 1.0],
            // FUN_004CBB00.
            13 => [1.0, yes(t.linkage_of(city, race).is_none()), 1.0],
            // FUN_004CBB68.
            14 => [
                1.0,
                match t.linkage_of(city, race) {
                    None => 0.0,
                    Some(l) if l[0] == 0xFF => 0.0,
                    Some(l) if l[1] == 0xFF => 1.5,
                    Some(_) => 1.0,
                },
                1.0,
            ],
            // FUN_004CBC00.
            15 => [1.0, yes(t.linkage_of(city, race).is_some_and(|l| l[0] != 0xFF && l[1] != 0xFF)), 1.0],
            // FUN_004CBC88.
            16 => {
                let mut r1 = 1.0;
                if kb.long_term_count(city, race) == 0
                    && co < 200
                    && (co <= order || ((co as i32 - order as i32) as f32) < window as f32 * 3.0)
                    && t.linkage_of(city, race).is_some_and(|l| l[0] != 0xFF)
                {
                    r1 = 0.0;
                }
                [1.0, r1, 1.0]
            }
            // FUN_004CBD90: the follow-up slot is already some offered race's cruise race in this city.
            17 => match t.linkage_of(city, race) {
                Some(l) if l[0] != 0xFF => {
                    // `lbu` (0x4CBE38): unsigned.
                    let slot = l[0] as i32;
                    [yes(!self.is_cruise_of_offered(kb, slot, ci)), 0.0, 1.0]
                }
                _ => [1.0, 0.0, 0.0],
            },
            // FUN_004CBEF8 (the race index against the record's cruise name +0x1C, FUN_004CC768).
            18 => [yes(!self.is_cruise_of_offered(kb, race as i32, ci)), 0.0, 1.0],
            // FUN_004CC080 / FUN_004CC1B0 / FUN_004CC2D8.
            19..=21 => {
                let Some(v) = (0 <= self.vehicle).then(|| t.vehicle_recs.get(self.vehicle as usize)).flatten() else {
                    return [0.0, 0.0, 0.0];
                };
                let k = i - 19;
                let f = v.co_fraction(co, true);
                let (b, e) = (v.performance(false, k), v.performance(true, k));
                let d = ((b + (e - b) * f) - rec.demand(k)).abs();
                let g = 1.0 - d * [1.8, 3.0, 2.5][k];
                [1.0, if 0.0 <= g { g } else { 0.0 }, 1.0]
            }
            // FUN_004CC400 / FUN_004CC468 / FUN_004CC4F8.
            22..=24 => {
                let mut r = purpose_result(rec.purpose(i - 22));
                if i != 22 {
                    self.long_term_boost(t, kb, city, race, &mut r);
                }
                r
            }
            _ => [0.0, 0.0, 0.0],
        }
    }

    /// FUN_004CC768 over the offered records: one in `city` whose cruise race is `race`.
    fn is_cruise_of_offered(&self, kb: &Kb, race: i32, city: i8) -> bool {
        kb.offered().any(|o| o.r.city == city && o.cruise_name as i32 == race)
    }

    /// FUN_004CB270: how recently the race ran or is offered.
    fn recency(&self, kb: &Kb, city: i8, race: i16) -> f32 {
        let mut free = true;
        let mut sum = 0.0f32;
        let n = kb.history.count;
        for i in (0..n).rev() {
            let h = kb.history.get(i).r;
            if h.race == race && h.city == city {
                let ago = n - i;
                if 0 <= h.side_quest && h.side_quest as i32 == self.class {
                    sum += 1.0;
                    if ago < 8 {
                        free = false;
                    }
                } else if ago < 8 {
                    sum += 1.0;
                } else {
                    sum += 0.5;
                }
            }
            if !free {
                break;
            }
        }
        if free {
            for o in kb.offered() {
                if o.r.race == race && o.r.city == city {
                    sum += 1.0;
                    if o.r.side_quest < 0 || o.r.side_quest as i32 == self.class {
                        free = false;
                        break;
                    }
                }
            }
        }
        if !free {
            return 0.0;
        }
        let f = 1.0 - sum * 0.3;
        if 0.01 < f { f } else { 0.01 }
    }

    /// FUN_004CB7E0: 0.01 when an offered race of the city (side quests filtered: any without a class; with the
    /// selector's class 1 those of class 1; with class 0 those of another class) starts within the minimal distance.
    fn start_distance(&self, t: &Tables, kb: &Kb, city: usize, start: [f32; 3]) -> f32 {
        let m = self.min_distance;
        for o in kb.offered() {
            if o.r.city as i32 != city as i32 {
                continue;
            }
            let sq = o.r.side_quest as i32;
            let near = if self.class < 0 || sq < 0 {
                true
            } else if self.class == sq {
                self.class == 1
            } else {
                self.class == 0
            };
            if near {
                let s = t.recs[o.r.city as usize][o.r.race as usize].start;
                let (dz, dx) = (s[2] - start[2], s[0] - start[0]);
                if dx * dx + dz * dz < m * m {
                    return 0.01;
                }
            }
        }
        1.0
    }

    /// FUN_004CC5E8: a side-quest or filler purpose below 1 counts as (1, 0.8) for a race the career has offered
    /// before, or one far behind the CO; past CO 200, as (1, 1).
    fn long_term_boost(&self, t: &Tables, kb: &Kb, city: usize, race: usize, r: &mut Triple) {
        if !(r[0] < 1.0 || r[1] < 1.0) {
            return;
        }
        let rec = &t.recs[city][race];
        if rec.purpose(1) == 0.0 && rec.purpose(2) == 1.0 {
            return;
        }
        let co = kb.p.career_order;
        if co < 200 {
            let order = t.race_order[city][race];
            let hit = 1 <= kb.long_term_count(city, race)
                || order <= co && (kb.order_window as f32 * 3.0) < (co as i32 - order as i32) as f32;
            if hit {
                r[0] = 1.0;
                r[1] = 0.8;
            }
        } else {
            *r = [1.0, 1.0, r[2]];
        }
    }
}

/// FUN_004CC588: a purpose weight p as (p = 0 ? 0 : min(0.3 p + 0.7, 1), p, 1).
fn purpose_result(p: f32) -> Triple {
    let r0 = if p == 0.0 {
        0.0
    } else {
        let f = p * 0.3 + 0.7;
        if 1.0 < f { 1.0 } else { f }
    };
    [r0, p, 1.0]
}

/// The hookman selector (FUN_004C5718, vtable 0x633FA0, tune `hookmenselect`): four attributes, all (1, 1, 1)
/// (DAT_006F30D0, FUN_004C5AC0), over (city, hookman).
#[derive(Clone, Debug, PartialEq)]
pub struct HookmanSelector {
    pub weights: [Triple; 4],
    /// +0x20 the city filter (5 any).
    pub city: i32,
}

impl Default for HookmanSelector {
    fn default() -> HookmanSelector {
        HookmanSelector { weights: [[1.0; 3]; 4], city: 5 }
    }
}

impl HookmanSelector {
    pub fn select(&self, t: &Tables, u: &Unlocker, kb: &Kb, seed: &mut i32, min_eval: f32, ratio: f32) -> Option<(usize, usize)> {
        let count = |c: usize| t.hookmen.get(c).map_or(0, Vec::len);
        select(
            &self.weights,
            5,
            seed,
            min_eval,
            ratio,
            (0usize, 0usize),
            |c| {
                // FUN_004C5850.
                c.1 += 1;
                if c.1 < count(c.0) {
                    return true;
                }
                c.1 = 0;
                c.0 += 1;
                c.0 < 4 && 0 < count(c.0)
            },
            |i, (c, h)| self.attribute(u, kb, i, c, h),
        )
    }

    /// FUN_004C5798 over the table at 0x66C558.
    pub fn attribute(&self, u: &Unlocker, kb: &Kb, i: usize, city: usize, h: usize) -> Triple {
        let yes = |b: bool| if b { 1.0 } else { 0.0 };
        match i {
            // FUN_004C5A58.
            0 => {
                if self.city == 5 {
                    [1.0, 1.0, 0.0]
                } else {
                    [yes(self.city == city as i32), 1.0, 1.0]
                }
            }
            // FUN_004C5A00 / FUN_004C5950.
            1 => [yes(!kb.p.hookmen_beaten[city][h]), 1.0, 1.0],
            2 => [yes(kb.find_hookman(city as i32, h as i16).is_none()), 1.0, 1.0],
            // FUN_004C59A8 → FUN_004D4338: IsUnlocked(H, (city << 24) + (hookman << 8) + 99, 0).
            3 => [yes(u.is_unlocked(&kb.p, Kind::Builtin(reward::H), ((city as i32) << 24) + ((h as i32) << 8) + career::NO_RACE, false)), 1.0, 1.0],
            _ => [0.0, 0.0, 0.0],
        }
    }
}

/// `tune.fillerraces` (FUN_004C2838, flow +0x24).
#[derive(Clone, Debug, PartialEq)]
pub struct Filler {
    /// +0x18 `OneShotProbability` (0.1).
    pub one_shot: f32,
    /// +0x1C / +0x4C: (`MinRaces`, `MinPercentage`, `RelativeDifficulty`) of `Easy`, `RatherEasy`, `Normal`, `Hard`
    /// (0, 0.1, 1), then the `Tokyo_` set.
    pub levels: [[(i32, f32, f32); 4]; 2],
    /// +0x7C `LastPlayerVehicle` (−1), +0x80 `LastPlayerPerformanceModValue` (0xFF).
    pub last_vehicle: i32,
    pub last_perf: i8,
}

/// FUN_004C3870's counts: (total, side quest or task, fillers, per difficulty level); FUN_004C3040 fills one for
/// all cities but Tokyo and one per city.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FillerCounts {
    pub total: i32,
    pub special: i32,
    pub fillers: i32,
    pub levels: [i32; 4],
}

pub const LEVELS: [&str; 4] = ["Easy", "RatherEasy", "Normal", "Hard"];

impl Filler {
    pub fn new(tune: Option<&Tune>) -> Filler {
        let level = |p: &str, n: &str| {
            tune.map_or((0, 0.1, 1.0), |t| {
                (
                    t.i32(&format!("{p}{n}_MinRaces"), 0),
                    t.f32(&format!("{p}{n}_MinPercentage"), 0.1),
                    t.f32(&format!("{p}{n}_RelativeDifficulty"), 1.0),
                )
            })
        };
        Filler {
            one_shot: tune.map_or(0.1, |t| t.f32("OneShotProbability", 0.1)),
            levels: [LEVELS.map(|n| level("", n)), LEVELS.map(|n| level("Tokyo_", n))],
            last_vehicle: -1,
            last_perf: -1,
        }
    }

    /// FUN_004C2948.
    pub fn reset(&mut self) {
        self.last_perf = -1;
        self.last_vehicle = -1;
    }

    /// FUN_004C2FC0: the level whose relative difficulty is nearest the record's (ties to the later).
    pub fn level_of(&self, city: i8, relative: f32) -> usize {
        let l = &self.levels[(city == 3) as usize];
        let (mut best, mut d) = (0, 999_999.9f32);
        for (i, lv) in l.iter().enumerate() {
            let e = (relative - lv.2).abs();
            if e <= d {
                best = i;
                d = e;
            }
        }
        best
    }

    /// FUN_004C2F30: the first level short of its minimum count or share.
    fn short_level(&self, c: &FillerCounts, tokyo: bool) -> Option<usize> {
        let l = &self.levels[tokyo as usize];
        (0..4).find(|&i| c.levels[i] < l[i].0 || (c.levels[i] + 1) as f32 / (c.fillers + 1) as f32 <= l[i].1)
    }

    /// FUN_004C3040 / FUN_004C3150: the counts over the open races and the put-aside races of purpose 2.
    /// [0] all cities but Tokyo, [1 + city] per city.
    pub fn counts(&self, kb: &Kb) -> [FillerCounts; 5] {
        let mut n = [FillerCounts::default(); 5];
        let recs = kb.open.iter().chain(kb.put_aside.iter().filter(|p| p.purpose == 2).map(|p| &p.o));
        for o in recs {
            let c = o.r.city;
            let main = c != 3;
            let s = 1 + c as usize;
            n[s].total += 1;
            if main {
                n[0].total += 1;
            }
            if o.r.side_quest < 0 && o.task_type == 0 {
                if !o.is_filler() {
                    continue;
                }
                let d = self.level_of(c, o.relative_difficulty);
                n[s].fillers += 1;
                n[s].levels[d] += 1;
                if main {
                    n[0].fillers += 1;
                    n[0].levels[d] += 1;
                }
                continue;
            }
            n[s].special += 1;
            if main {
                n[0].special += 1;
            }
        }
        n
    }
}

/// `tune.sidequests` (FUN_004D09C0, flow +0x20) and its progress.
#[derive(Clone, Debug, PartialEq)]
pub struct SideQuests {
    /// +0x0C (city × 0xE + class × 2): `RacesTotal_<city>_<class>`, `RacesAtATime_<city>_<class>`.
    pub total: [[u8; 7]; 3],
    pub at_a_time: [[u8; 7]; 3],
    /// +0x37 (class × 7 + city × 2) `NumRacesOpen` (the beaten counts +0x36 are `Profile::side_quest_wins`), +0x3C +
    /// class × 7 `COLastRace`.
    pub open: [[u8; 3]; 7],
    pub last_co: [u8; 7],
    /// +0x67 + class × 2 `COAtBegin_<class>`, `COAtEnd_<class>`.
    pub co_begin: [u8; 7],
    pub co_end: [u8; 7],
}

impl SideQuests {
    pub fn new(tune: Option<&Tune>) -> SideQuests {
        let mut s = SideQuests { total: [[0; 7]; 3], at_a_time: [[0; 7]; 3], open: [[0; 3]; 7], last_co: [0; 7], co_begin: [0; 7], co_end: [0; 7] };
        if let Some(t) = tune {
            let classes = &crate::hud::VEHICLE_CLASSES[..7];
            for (c, city) in career::CITIES[..3].iter().enumerate() {
                for (k, class) in classes.iter().enumerate() {
                    s.total[c][k] = t.i32(&format!("RacesTotal_{city}_{class}"), 0) as u8;
                    s.at_a_time[c][k] = t.i32(&format!("RacesAtATime_{city}_{class}"), 0) as u8;
                }
            }
            for (k, class) in classes.iter().enumerate() {
                s.co_begin[k] = t.i32(&format!("COAtBegin_{class}"), 0) as u8;
                s.co_end[k] = t.i32(&format!("COAtEnd_{class}"), 0) as u8;
            }
        }
        s
    }

    /// FUN_004D0AF8: the progress cleared, `k%SQ`(class) set once to 0.
    pub fn reset(&mut self, kb: &mut Kb) {
        for k in 0..7 {
            kb.p.side_quest_wins[k] = [0; 3];
            self.open[k] = [0; 3];
            self.last_co[k] = 0;
            kb.stats.record_id("k%SQ", k as u16, Mode::SetOnce, Value::Int(0));
        }
    }

    /// FUN_004D1120 / FUN_004D1160.
    pub fn class_total(&self, class: usize) -> i32 {
        (0..3).map(|c| self.total[c][class] as i32).sum()
    }

    pub fn class_beaten(&self, kb: &Kb, class: usize) -> i32 {
        kb.p.side_quest_wins[class].iter().map(|&b| b as i32).sum()
    }

    /// FUN_004D1010: a side-quest race won: beaten up, open down, `COLastRace` its CO, `k%SQ` the class's share.
    pub fn won(&mut self, kb: &mut Kb, city: usize, class: usize, career_order: u8) {
        kb.p.side_quest_wins[class][city] = kb.p.side_quest_wins[class][city].wrapping_add(1);
        self.open[class][city] = self.open[class][city].wrapping_sub(1);
        self.last_co[class] = career_order;
        let share = self.class_beaten(kb, class) as f32 / self.class_total(class) as f32 * 100.0;
        kb.stats.record_id("k%SQ", class as u16, Mode::Max, Value::Int(share as u32 as i32));
    }

    /// FUN_004D11B0: the career order a side-quest race of the class plays at.
    pub fn career_order(&self, kb: &Kb, class: usize) -> u8 {
        let total = self.class_total(class);
        let beaten = self.class_beaten(kb, class);
        let v = if total < 2 || beaten == 0 {
            self.co_begin[class] as i32
        } else {
            let f = 1.0 / (total - beaten) as f32;
            let (lo, hi) = (self.last_co[class] as i32, self.co_end[class] as i32);
            let v = if lo < hi {
                (lo as f32 + (hi - (lo - 1)) as f32 * f).floor() as i32 & 0xFF
            } else {
                (lo as f32 + (hi - (lo + 1)) as f32 * f).ceil() as i32 & 0xFF
            };
            if lo < hi && v < hi || hi <= lo && hi < v { v } else { hi }
        };
        v.min(200).max(kb.p.career_order as i32) as u8
    }

    /// FUN_004D12F8: the class's offered races lose their setup (opponents, adjusted flag, prize, difficulty).
    pub fn invalidate(kb: &mut Kb, class: i8) {
        let n = kb.offered().count();
        for k in 0..n {
            let o = *kb.offered_mut(k);
            if 0 <= o.r.side_quest && o.r.side_quest == class {
                kb.clear_offered_opponents(k);
                let o = kb.offered_mut(k);
                o.r.adjusted = false;
                o.prize = -1.0;
                o.r.difficulty = -1.0;
            }
        }
    }
}

/// `flow.progress` (FUN_004C38B0).
#[derive(Clone, Debug, PartialEq)]
pub struct FlowTune {
    /// +0x2C `MinRatioToBestEval` (0.5), +0x30 `HookmanThreshold` (0.8), +0x34 `MaxNumberOfDelayedRaces` (3),
    /// +0x38 `RaceDelayedProbability` (0.3), +0x3C `DelayPriorityBoostForCurrentCity` (10), +0x40
    /// `CruiseAndFollowProbability` (0.1), +0x44 `CruiseAndRaceToStartProbability` (0.1).
    pub min_ratio: f32,
    pub hookman_threshold: f32,
    pub max_delayed: i32,
    pub delayed_probability: f32,
    pub delay_boost: i32,
    pub cruise_and_follow: f32,
    pub cruise_and_race_to_start: f32,
    /// +0x78 `CareerOrderStopperWindowFactor` (6), +0x7C `TargetNumberForRacesInCOWindow` (10).
    pub window_factor: f32,
    pub target_in_window: i32,
    /// +0x80 `HookmenDoneTarget_<city>` (1; the file sets the first three).
    pub hookmen_done_target: [f32; 4],
    /// +0x48 per city (FUN_004C4D20 / FUN_004C4E38): `<city>.progress` `RacesAvailable { co races … }`, sorted by co.
    pub races_available: [Vec<(u8, u8)>; 4],
}

impl Default for FlowTune {
    fn default() -> FlowTune {
        FlowTune {
            min_ratio: 0.5,
            hookman_threshold: 0.8,
            max_delayed: 3,
            delayed_probability: 0.3,
            delay_boost: 10,
            cruise_and_follow: 0.1,
            cruise_and_race_to_start: 0.1,
            window_factor: 6.0,
            target_in_window: 10,
            hookmen_done_target: [1.0; 4],
            races_available: Default::default(),
        }
    }
}

impl FlowTune {
    pub fn load(t: &Tune) -> FlowTune {
        let d = FlowTune::default();
        let mut f = FlowTune {
            min_ratio: t.f32("MinRatioToBestEval", d.min_ratio),
            hookman_threshold: t.f32("HookmanThreshold", d.hookman_threshold),
            max_delayed: t.i32("MaxNumberOfDelayedRaces", d.max_delayed),
            delayed_probability: t.f32("RaceDelayedProbability", d.delayed_probability),
            delay_boost: t.i32("DelayPriorityBoostForCurrentCity", d.delay_boost),
            cruise_and_follow: t.f32("CruiseAndFollowProbability", d.cruise_and_follow),
            cruise_and_race_to_start: t.f32("CruiseAndRaceToStartProbability", d.cruise_and_race_to_start),
            window_factor: t.f32("CareerOrderStopperWindowFactor", d.window_factor),
            target_in_window: t.i32("TargetNumberForRacesInCOWindow", d.target_in_window),
            ..d
        };
        for (i, c) in career::CITIES[..4].iter().enumerate() {
            f.hookmen_done_target[i] = t.f32(&format!("HookmenDoneTarget_{c}"), 1.0);
        }
        f
    }
}

/// FUN_004C4E38: a `<city>.progress` file's `RacesAvailable` pairs (each value read as an int, kept as a byte),
/// sorted by the first.
pub fn parse_races_available(text: &str) -> Vec<(u8, u8)> {
    let mut v = Vec::new();
    let Some(i) = text.find("RacesAvailable") else {
        return v;
    };
    let rest = &text[i + "RacesAvailable".len()..];
    let Some(open) = rest.find('{') else {
        return v;
    };
    let body = &rest[open + 1..];
    let body = &body[..body.find('}').unwrap_or(body.len())];
    let nums: Vec<i32> = body.split_whitespace().map(career::atoi).collect();
    for p in nums.chunks(2) {
        if let [a, b] = p {
            v.push((*a as u8, *b as u8));
        }
    }
    v.sort_by_key(|e| e.0);
    v
}

/// The flow (career +0x10).
#[derive(Clone, Debug)]
pub struct Flow {
    pub tune: FlowTune,
    pub races: RaceSelector,
    pub hookmen: HookmanSelector,
    pub side_quests: SideQuests,
    pub filler: Filler,
    /// DAT_006D5558: the selectors' seed.
    pub sel_seed: i32,
}

/// The tune files the flow reads (`tune/progress/`).
#[derive(Clone, Copy, Default)]
pub struct FlowTunes<'a> {
    pub flow: Option<&'a Tune>,
    pub raceselect: Option<&'a Tune>,
    pub filler: Option<&'a Tune>,
    pub side_quests: Option<&'a Tune>,
    pub progress: [Option<&'a str>; 4],
}

impl Flow {
    /// FUN_004C38B0 (with FUN_004CA9E0, FUN_004C5718, FUN_004D09C0, FUN_004C2838, FUN_004C4D20 and the reset).
    pub fn new(tunes: FlowTunes, kb: &mut Kb) -> Flow {
        let mut tune = tunes.flow.map_or_else(FlowTune::default, FlowTune::load);
        for (c, p) in tunes.progress.iter().enumerate() {
            if let Some(p) = p {
                tune.races_available[c] = parse_races_available(p);
            }
        }
        let mut f = Flow {
            tune,
            races: RaceSelector::new(tunes.raceselect),
            hookmen: HookmanSelector::default(),
            side_quests: SideQuests::new(tunes.side_quests),
            filler: Filler::new(tunes.filler),
            sel_seed: kb.seed,
        };
        f.reset(kb);
        f
    }

    /// The shipped tunes from a tune directory (missing files leave the defaults).
    pub fn load(tune_dir: &std::path::Path, kb: &mut Kb) -> Flow {
        let dir = tune_dir.join("progress");
        let read = |n: &str| mc3_assets::overlay::read_to_string(&dir.join(n)).ok();
        let tune = |n: &str| read(n).map(|s| Tune::parse(&s));
        let (flow, rs, fill, sq) = (tune("flow.progress"), tune("raceselect.progress"), tune("tune.fillerraces"), tune("tune.sidequests"));
        let progress: Vec<Option<String>> = career::CITIES[..4].iter().map(|c| read(&format!("{c}.progress"))).collect();
        let tunes = FlowTunes {
            flow: flow.as_ref(),
            raceselect: rs.as_ref(),
            filler: fill.as_ref(),
            side_quests: sq.as_ref(),
            progress: [0, 1, 2, 3].map(|i| progress[i].as_deref()),
        };
        Flow::new(tunes, kb)
    }

    /// FUN_004C3C60 (the conditions' reset FUN_004C13A8 is [`career::Conditions`]').
    pub fn reset(&mut self, kb: &mut Kb) {
        self.side_quests.reset(kb);
        self.filler.reset();
    }

    /// FUN_004C3CF8: the side quests (FUN_004D0D00: 3 cities, 7 classes, per class and city the races beaten and
    /// open, per class the last CO), the fillers' player car (FUN_004C29B0); the conditions (FUN_004C1458) are the
    /// career's.
    pub fn save(&self, f: &mut Fields, kb: &Kb) {
        f.put("NumCities", Field::Int(3));
        f.put("NumCarClasses", Field::Int(7));
        for k in 0..7 {
            for c in 0..3 {
                f.put("NumRacesBeaten", Field::Int(kb.p.side_quest_wins[k][c] as i32));
                f.put("NumRacesOpen", Field::Int(self.side_quests.open[k][c] as i32));
            }
            f.put("COLastRace", Field::Int(self.side_quests.last_co[k] as i32));
        }
        f.put("LastPlayerVehicle", Field::Int(self.filler.last_vehicle));
        f.put("LastPlayerPerformanceModValue", Field::Int(self.filler.last_perf as i32));
    }

    /// FUN_004C3C98's FUN_004D0BF0 (the counts read and ignored) and FUN_004C2958.
    pub fn load_save(&mut self, f: &mut Fields, kb: &mut Kb) {
        f.int("NumCities");
        f.int("NumCarClasses");
        for k in 0..7 {
            for c in 0..3 {
                kb.p.side_quest_wins[k][c] = f.int("NumRacesBeaten") as u8;
                self.side_quests.open[k][c] = f.int("NumRacesOpen") as u8;
            }
            self.side_quests.last_co[k] = f.int("COLastRace") as u8;
        }
        self.filler.last_vehicle = f.int("LastPlayerVehicle");
        self.filler.last_perf = f.int("LastPlayerPerformanceModValue") as i8;
    }

    /// FUN_004C3D48: drop stale put-asides, move the CO, then stock the cities. The root runs the rewards walk
    /// (FUN_004CE620) after.
    pub fn generate(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb) {
        self.drop_stale(kb);
        self.update_order(u, kb, t);
        self.stock(t, u, kb);
    }

    /// FUN_004C4FD0: the gate below the CO, the first locked hookman or task rule needing a CO in
    /// [co − window · factor, co].
    pub fn gate(&self, u: &Unlocker, kb: &Kb, co: i32) -> i32 {
        let lo = (co - (kb.order_window as f32 * self.tune.window_factor) as i32).max(0);
        order_gate(u, kb, lo, co)
    }

    /// FUN_004C3D80: grow or shrink the CO window towards the target count of races, or advance the CO.
    pub fn advance_order(&mut self, u: &Unlocker, kb: &mut Kb, gated: bool, adjusting: i32) {
        let co = kb.p.career_order;
        let w = kb.order_window;
        let hi = (co as u32 + w as u32).min(200);
        let lo = (co as i32 - w as i32).max(0);
        let mut advance = false;
        let mut adjust = false;
        let mut n = 0;
        if (kb.last_valid_order() as i32).min(200) <= co as i32 {
            return;
        }
        match kb.order_range(kb.orders.len(), lo as u8, hi as u8) {
            Some((first, last)) => {
                n = (last - first + 1) as i32;
                let c = kb.order_counts(u, first, last);
                let target = self.tune.target_in_window as f32;
                if n < (target - target * 0.25) as i32 || ((target + target * 0.25) as i32) < n && adjusting != 1 {
                    adjust = true;
                } else if !(0 < n
                    && (3 < c.unlocked
                        || 30.0 <= (c.unlocked as f32 / n as f32) * 100.0 && (c.previous as f32 / n as f32) * 100.0 <= 80.0))
                {
                    advance = true;
                }
            }
            None => advance = true,
        }
        if adjust {
            let nw = if n < self.tune.target_in_window { w as i32 + 1 } else { w as i32 - 1 };
            let nw = nw.max(0).min(200);
            if w as i32 == nw {
                advance = true;
            } else {
                kb.order_window = nw as u8;
                self.advance_order(u, kb, gated, if (w as i32) < nw { 1 } else { 2 });
            }
        }
        if advance {
            let mut go = true;
            if gated {
                let g = self.gate(u, kb, co as i32);
                if 0 <= g {
                    go = (co as i32) < g;
                }
            }
            if go {
                kb.set_order(co + 1);
                self.advance_order(u, kb, gated, 0);
            }
        }
    }

    /// FUN_004C4038: outside Tokyo the CO moves to the hookman progress estimate, within 7 of it and not past
    /// the gate.
    fn update_order(&mut self, u: &Unlocker, kb: &mut Kb, t: &Tables) {
        if kb.city == 3 {
            return;
        }
        let co = kb.p.career_order as i32;
        let g = self.gate(u, kb, co);
        let est = self.hookman_estimate(t, u, kb);
        let mut hi = (co + 7).min(200);
        if 0 <= g {
            if co < g {
                if g <= hi {
                    hi = g;
                }
            } else {
                hi = co;
            }
        }
        let v = est.min(hi).max(co);
        if v != co {
            kb.set_order(v as u8);
        }
    }

    /// FUN_004C5020: the CO the hookmen beaten so far suggest, between the highest unlocked city's lowest order and
    /// the lowest locked city's (FUN_004C5198 over cities 0..2).
    pub fn hookman_estimate(&self, t: &Tables, u: &Unlocker, kb: &Kb) -> i32 {
        let (mut lo, mut hi, mut city) = (0i32, 200i32, 0usize);
        for c in 0..3 {
            let m = t.min_order(c) as i32;
            if !u.is_unlocked(&kb.p, Kind::Builtin(reward::C), c as i32, true) {
                if m < hi {
                    hi = m;
                }
            } else if lo <= m {
                lo = m;
                city = c;
            }
        }
        let (mut total, mut done) = (0i32, 0i32);
        for (h, rec) in t.hook_recs[city].iter().enumerate().take(t.hookmen[city].len()) {
            total += rec.num_races as i32;
            done += if kb.p.hookmen_beaten[city][h] {
                rec.num_races as i32
            } else {
                kb.find_hookman(city as i32, h as i16).map_or(0, |e| kb.p.hookman_progress[e].2 as u8 as i32)
            };
        }
        let f = done as f32 / (total as f32 * self.tune.hookmen_done_target[city]);
        let f = if 1.0 < f { 1.0 } else { f };
        interp(lo, hi, f)
    }

    /// FUN_004C40E0.
    fn stock(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb) {
        self.hookman_races(t, u, kb);
        for city in 0..4 {
            if u.is_unlocked(&kb.p, Kind::Builtin(reward::C), city, true) {
                self.new_hookmen(t, u, kb, city);
                self.side_quest_races(t, u, kb, city);
                self.filler_races(t, u, kb, city);
            }
        }
        let city = kb.city as i8;
        self.reopen_delayed(kb, city);
    }

    /// FUN_004C4178: an open race for every open hookman with none.
    fn hookman_races(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb) {
        let mut i = 0;
        while i < kb.p.hookman_progress.len() {
            if kb.hookman_open_race(i).is_none() && kb.hookman_put_aside_race(i).is_none() {
                self.hookman_race(t, u, kb, i, true);
            }
            i += 1;
        }
    }

    /// FUN_004C4240 / FUN_004C4318: take on every hookman the selector offers in the city; each one's first race
    /// is put aside (purpose 2, priority 10).
    fn new_hookmen(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb, city: i32) {
        loop {
            self.hookmen.city = 5;
            self.hookmen.city = city;
            let Some((c, h)) = self.hookmen.select(t, u, kb, &mut self.sel_seed, self.tune.hookman_threshold, self.tune.min_ratio) else {
                return;
            };
            let e = kb.add_hookman(c as i32, h as i16);
            if let Some(j) = self.hookman_race(t, u, kb, e, false) {
                kb.put_aside[j].purpose = 2;
                kb.put_aside[j].priority = 10;
            }
        }
    }

    /// FUN_004C43B8: select a race with the selector as set up (the CO moved first outside Tokyo) and add it.
    fn select_race(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb, open: bool, gated: bool) -> Option<usize> {
        if kb.city != 3 {
            self.advance_order(u, kb, gated, 0);
        }
        let (c, r) = self.races.select(t, u, kb, &mut self.sel_seed, 1e-6, self.tune.min_ratio)?;
        Some(add_race(kb, open, c as i8, r as i16))
    }

    /// FUN_004C4488: a race for hookman entry `e` (its forced race for this slot, or a selected one), with a
    /// cruise race (from its linkage when the draws ask for one, else selected).
    fn hookman_race(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb, e: usize, open: bool) -> Option<usize> {
        let (city, h, done) = kb.p.hookman_progress[e];
        let forced = t.hook_recs[city as usize][h as usize].forced(done as i32);
        let mode = if draw(&mut kb.seed) <= self.tune.cruise_and_follow {
            1
        } else if draw(&mut kb.seed) <= self.tune.cruise_and_race_to_start {
            2
        } else {
            0
        };
        let i = if forced == -1 {
            self.races.preset_hookman(mode);
            self.races.reset_filters();
            self.races.set_hookman(t, city, h as i32);
            self.select_race(t, u, kb, open, false)?
        } else {
            add_race(kb, open, city as i8, forced as i16)
        };
        let k = if open { i } else { kb.open.len() + i };
        let race = {
            let o = kb.offered_mut(k);
            o.r.hookman = h as i8;
            o.r.race
        };
        if mode != 0 {
            if let Some(l) = t.linkage_of(city as usize, race as u16 as usize) {
                if l[0] != 0xFF {
                    let o = kb.offered_mut(k);
                    o.flags |= if mode & 1 != 0 && l[1] != 0xFF { 1 } else { 2 };
                    // FUN_004C9E40 takes the linkage byte zero-extended (`lbu` at 0x4C46B4 / 0x4C46D0).
                    o.cruise_name = l[0] as i16;
                }
            }
        }
        if kb.offered_mut(k).cruise_name == -1 {
            self.races.preset_cruise();
            self.races.reset_filters();
            self.races.city = city;
            if let Some((_, r)) = self.races.select(t, u, kb, &mut self.sel_seed, 1e-4, 0.5) {
                let o = kb.offered_mut(k);
                o.flags |= 2;
                o.cruise_name = r as i16;
            }
        }
        Some(i)
    }

    /// FUN_004C48E8: drop put-aside races of purpose 3 once enough races are won, and delayed (purpose 2) races
    /// with no hookman and no task.
    fn drop_stale(&mut self, kb: &mut Kb) {
        'again: loop {
            for i in 0..kb.put_aside.len() {
                let p = kb.put_aside[i];
                let stale = match p.purpose {
                    3 => p.min_won as u16 <= kb.won,
                    2 => p.o.r.hookman == -1 && p.o.task == 0,
                    _ => false,
                };
                if stale {
                    kb.drop_race(i, false);
                    continue 'again;
                }
            }
            return;
        }
    }

    /// FUN_004C4C18: the put-aside race of a purpose with the lowest priority (+ `boost` in `city`; ties to the
    /// later).
    fn next_delayed(kb: &Kb, purpose: u8, city: i8, boost: i32) -> Option<usize> {
        let mut best = None;
        let mut low = i32::MAX;
        for (i, p) in kb.put_aside.iter().enumerate() {
            if p.purpose == purpose {
                let v = p.priority as i32 + if p.o.r.city == city { boost } else { 0 };
                if v <= low {
                    low = v;
                    best = Some(i);
                }
            }
        }
        best
    }

    /// FUN_004C4A48: reopen delayed races: one in the city when it has no open race, then until the delayed
    /// count is down to the draws that kept them back.
    fn reopen_delayed(&mut self, kb: &mut Kb, city: i8) {
        let mut n = kb.put_aside_in(5, Some(2)) as i32;
        let mut k = 0;
        for _ in 0..self.tune.max_delayed {
            if draw(&mut kb.seed) <= self.tune.delayed_probability {
                k += 1;
            }
        }
        if kb.open_in_city(city) == 0 {
            let Some(j) = Self::next_delayed(kb, 2, city, -100_000) else {
                return;
            };
            if kb.put_aside[j].o.r.city != city {
                return;
            }
            n -= 1;
            kb.put_aside[j].o.flags &= !4;
            kb.reopen(j);
        }
        while k < n {
            let Some(j) = Self::next_delayed(kb, 2, city, self.tune.delay_boost) else {
                return;
            };
            n -= 1;
            kb.put_aside[j].o.flags &= !4;
            kb.reopen(j);
        }
    }

    /// FUN_004C4778: the races a city wants open at CO (Tokyo: its progress × 2), from `RacesAvailable`.
    pub fn races_wanted(&self, city: usize, x: u8) -> i32 {
        let t = &self.tune.races_available[city];
        if t.is_empty() {
            return 10;
        }
        let i = t.partition_point(|e| e.0 < x);
        if i == t.len() {
            return t[t.len() - 1].1 as i32;
        }
        if i == 0 {
            return t[0].1 as i32;
        }
        let (p, c) = (t[i - 1], t[i]);
        let f = (x as i32 - p.0 as i32) as f32 / (c.0 as i32 - p.0 as i32) as f32;
        interp(p.1 as i32, c.1 as i32, f)
    }

    /// FUN_004D0E30: side-quest races up to each unlocked class's total and its at-a-time count.
    fn side_quest_races(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb, city: i32) {
        if city == 3 || !u.is_unlocked(&kb.p, Kind::Builtin(reward::C), city, true) {
            return;
        }
        let c = city as usize;
        for class in 0..7 {
            if !u.is_unlocked(&kb.p, Kind::Builtin(reward::SQ), class as i32, true) {
                continue;
            }
            while (kb.p.side_quest_wins[class][c] as u32 + self.side_quests.open[class][c] as u32) < self.side_quests.total[c][class] as u32
                && self.side_quests.open[class][c] < self.side_quests.at_a_time[c][class]
            {
                // FUN_004D0F68.
                self.races.preset_side_quest();
                self.races.reset_filters();
                self.races.city = city;
                self.races.class = class as i32;
                if let Some(i) = self.select_race(t, u, kb, true, true) {
                    kb.open[i].r.side_quest = class as i8;
                }
                self.side_quests.open[class][c] += 1;
            }
        }
    }

    /// FUN_004C2A08: filler races up to the city's wanted count; in the current city one may be a one-shot race,
    /// put aside (purpose 2, flag 4, priority 1).
    fn filler_races(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb, city: i32) {
        let mut counts = self.filler.counts(kb);
        let s = 1 + city as usize;
        let mut have = counts[s].total - counts[s].special;
        let x = if city == 3 { (kb.p.tokyo_percent + kb.p.tokyo_percent) as u32 } else { kb.p.career_order as u32 };
        let mut one_shot_done = false;
        loop {
            if self.races_wanted(city as usize, x as u8) <= have {
                return;
            }
            let mut one_shot = false;
            let open = if !one_shot_done {
                if kb.city == city {
                    one_shot = draw(&mut kb.seed) < self.filler.one_shot;
                    !one_shot
                } else {
                    true
                }
            } else {
                true
            };
            let Some(i) = self.filler_race(t, u, kb, city, open, &mut counts) else {
                return;
            };
            if !open {
                let p = &mut kb.put_aside[i];
                p.purpose = 2;
                if one_shot {
                    one_shot_done = true;
                    p.o.flags |= 4;
                    p.priority = 1;
                } else {
                    p.priority = 5;
                }
            }
            have += 1;
        }
    }

    /// FUN_004C2C60: a filler race in the city, given the relative difficulty of the first level short of its
    /// share (the city's, then the overall; else a random level).
    fn filler_race(&mut self, t: &Tables, u: &Unlocker, kb: &mut Kb, city: i32, open: bool, counts: &mut [FillerCounts; 5]) -> Option<usize> {
        self.races.preset_filler();
        self.races.reset_filters();
        self.races.city = city;
        if city == 3 {
            self.races.set(9, [0.0; 3]);
            self.races.set(10, [0.0; 3]);
            self.races.set(6, [0.0; 3]);
            self.races.set(7, [1.0; 3]);
        }
        let i = self.select_race(t, u, kb, open, true)?;
        let k = if open { i } else { kb.open.len() + i };
        let rc = kb.offered_mut(k).r.city;
        // FUN_004C2E38.
        let tokyo = rc == 3;
        let d = match self.filler.short_level(&counts[1 + rc as usize], tokyo) {
            Some(d) => d,
            None => match (!tokyo).then(|| self.filler.short_level(&counts[0], false)).flatten() {
                Some(d) => d,
                None => (lcg(&mut kb.seed) % 4) as usize,
            },
        };
        let rel = self.filler.levels[tokyo as usize][d].2;
        kb.offered_mut(k).relative_difficulty = rel;
        // FUN_004C3278.
        let d = self.filler.level_of(rc, rel);
        let c = &mut counts[1 + rc as usize];
        c.total += 1;
        c.fillers += 1;
        c.levels[d] += 1;
        if !tokyo {
            counts[0].fillers += 1;
            counts[0].total += 1;
            counts[0].levels[d] += 1;
        }
        Some(i)
    }

    /// FUN_004C3438: when the player's car or its performance setting changed, every offered filler race takes
    /// the new CO key (FUN_004C3330) and loses its setup; the root's dirty flag (+0x20) is returned.
    pub fn refresh_fillers(&mut self, t: &Tables, kb: &mut Kb, vehicle: i32, perf: i8) -> bool {
        let changed = vehicle != self.filler.last_vehicle || perf != self.filler.last_perf;
        let key = filler_key(t, kb, vehicle, perf);
        let n = kb.offered().count();
        for k in 0..n {
            let o = *kb.offered_mut(k);
            if !o.is_filler() {
                continue;
            }
            if changed || vehicle < 0 || o.career_order == 0xFF || key != o.career_order {
                kb.offered_mut(k).career_order = key;
                kb.offered_mut(k).prize = -1.0;
                kb.clear_offered_opponents(k);
            }
            let o = kb.offered_mut(k);
            o.r.adjusted = false;
            o.r.difficulty = -1.0;
        }
        if changed {
            self.filler.last_perf = perf;
            self.filler.last_vehicle = vehicle;
        }
        changed
    }
}

/// FUN_004C3330: a filler's CO key, the arcade key of the player's car at its performance setting, or the CO with
/// no car.
pub fn filler_key(t: &Tables, kb: &Kb, vehicle: i32, perf: i8) -> u8 {
    match (0 <= vehicle).then(|| t.vehicle_recs.get(vehicle as usize)).flatten() {
        None => kb.p.career_order,
        Some(v) => crate::difficulty::arcade_key(v.co_start as i32, v.co_end as i32, perf as i32) as u8,
    }
}

/// FUN_004C4448: a race added open or put aside; its index in that list.
fn add_race(kb: &mut Kb, open: bool, city: i8, race: i16) -> usize {
    if open { kb.add_open(city, race) } else { kb.add_put_aside(city, race) }
}

/// FUN_004D5510 over the unlocker's CO list (FUN_004D5378: (CO_MIN value, rule) for every rule's type-7
/// condition, sorted by value): the first value in [lo, hi] whose rule is a hookman (type 4) or task reward and is
/// still locked; −1 when none.
pub fn order_gate(u: &Unlocker, kb: &Kb, lo: i32, hi: i32) -> i32 {
    let mut list: Vec<(u16, usize)> = Vec::new();
    for (i, r) in u.rules.iter().enumerate() {
        for &(k, id) in &r.conditions {
            if k == Kind::Builtin(7) {
                list.push((id as u16, i));
            }
        }
    }
    list.sort_by_key(|e| e.0);
    let start = list.partition_point(|e| (e.0 as i32) < (lo as u16 as i32));
    for &(v, i) in &list[start..] {
        if hi < v as i32 {
            break;
        }
        let r = &u.rules[i];
        if matches!(r.kind, Kind::Builtin(reward::H) | Kind::Task(_)) && !u.is_unlocked(&kb.p, r.kind, r.id, true) {
            return v as i32;
        }
    }
    -1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_matches_the_formula() {
        // Two attributes weighted (1,1,1): results (1, 0.5, 1) and (0.5, 1, 1): Π = 1 · 0.5, num = 1 + 0.5 + 1, Σw = 2.
        let w = [[1.0, 1.0, 1.0], [1.0, 1.0, 1.0]];
        let r = [[1.0, 0.5, 1.0], [0.5, 1.0, 1.0]];
        assert_eq!(evaluate(&w, |i| r[i]), 0.5 * (2.5 / 2.0));
        // r0 = 0 with r2 set fails; c = 0 skips the attribute; a = 0 fails.
        assert_eq!(evaluate(&w, |i| [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0]][i]), 0.0);
        assert_eq!(evaluate(&[[1.0, 1.0, 0.0], [1.0, 1.0, 1.0]], |i| [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0]][i]), 2.0);
        assert_eq!(evaluate(&[[0.0, 1.0, 1.0]], |_| [1.0, 1.0, 1.0]), 0.0);
    }

    #[test]
    fn select_keeps_the_best_and_prunes() {
        // Candidates 0..9 evaluated as their value: the best five (5..9) are kept, those below 9 · 0.8 dropped.
        let w = [[1.0, 1.0, 1.0]];
        for s in 0..50 {
            let mut seed = s;
            let c = select(&w, 5, &mut seed, 0.0, 0.8, 0u32, |c| {
                *c += 1;
                *c < 10
            }, |_, c| [1.0, c as f32 - 1.0, 1.0])
            .unwrap();
            assert!(c == 8 || c == 9, "{c}");
        }
        // Nothing reaches the minimum.
        let mut seed = 1;
        assert_eq!(select(&w, 5, &mut seed, 100.0, 0.5, 0u32, |c| { *c += 1; *c < 3 }, |_, c| [1.0, c as f32, 1.0]), None);
    }

    #[test]
    fn interpolation_and_races_wanted() {
        assert_eq!(interp(0, 10, 0.0), 0);
        assert_eq!(interp(0, 10, 0.5), 5);
        assert_eq!(interp(0, 10, 1.0), 10);
        assert_eq!(interp(10, 0, 0.5), 5);
        assert_eq!(interp(10, 0, 1.0), 0);
        let mut f = Flow {
            tune: FlowTune::default(),
            races: RaceSelector::new(None),
            hookmen: HookmanSelector::default(),
            side_quests: SideQuests::new(None),
            filler: Filler::new(None),
            sel_seed: 0,
        };
        assert_eq!(f.races_wanted(0, 50), 10);
        f.tune.races_available[0] = parse_races_available("RacesAvailable\n{\n\t1\t0\n\t2\t0\n\t4\t5\n\t15\t7\n\t80\t7\n\t100\t5\n\t199\t5\n\t200\t8\n}");
        assert_eq!(f.races_wanted(0, 0), 0);
        assert_eq!(f.races_wanted(0, 4), 5);
        assert_eq!(f.races_wanted(0, 3), 3); // floor(0 + 6 · 0.5)
        assert_eq!(f.races_wanted(0, 90), 6); // ceil(7 − 3 · 0.5)
        assert_eq!(f.races_wanted(0, 250), 8);
    }

    #[test]
    fn shipped_flow_stocks_the_first_city() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        let Ok((t, u)) = career::load(&dir) else {
            return;
        };
        let mut kb = Kb::new(&t, 22000, 34, 12345);
        let mut f = Flow::load(&dir, &mut kb);
        assert_eq!((f.tune.min_ratio, f.tune.target_in_window, f.races.min_distance), (0.75, 12, 80.0));
        assert_eq!(f.filler.levels[1][3], (1, 0.2, 1.12));
        assert_eq!((f.side_quests.total[0][2], f.side_quests.at_a_time[0][2], f.side_quests.co_end[6]), (7, 4, 200));
        assert_eq!(f.tune.races_available[3][0], (0, 5));
        f.generate(&t, &u, &mut kb);
        if std::env::var("MC3_FLOW_DUMP").is_ok() {
            eprintln!("co {} window {} hookmen {:?}", kb.p.career_order, kb.order_window, kb.p.hookman_progress);
            for o in kb.offered() {
                eprintln!("{:>2} {:<40} hm {:>2} sq {:>2} order {:>3} cruise {:>4} flags {} rel {}", o.r.city, t.races[o.r.city as usize][o.r.race as usize], o.r.hookman, o.r.side_quest, t.race_order[o.r.city as usize][o.r.race as usize], o.cruise_name, o.flags, o.relative_difficulty);
            }
            for p in &kb.put_aside {
                eprintln!("aside purpose {} priority {}", p.purpose, p.priority);
            }
        }
        // Every offered race is in an unlocked city; outside side quests (whose preset drops the open / put-aside
        // attributes) no race is offered twice; every open hookman has a race.
        assert!(!kb.open.is_empty());
        let mut seen = std::collections::HashSet::new();
        for o in kb.offered() {
            assert!(u.is_unlocked(&kb.p, Kind::Builtin(reward::C), o.r.city as i32, true));
            if o.r.side_quest < 0 {
                assert!(seen.insert((o.r.city, o.r.race)), "{:?}", (o.r.city, o.r.race));
            }
        }
        for (e, &(c, h, _)) in kb.p.hookman_progress.iter().enumerate() {
            let has = kb.hookman_open_race(e).or(kb.hookman_put_aside_race(e));
            assert!(has.is_some(), "hookman {c}/{h} without a race");
        }
        // With the CareerStart task retired, San Diego's three starting hookmen are taken on, each with a
        // put-aside race (purpose 2, priority 10) and a cruise race.
        let start = t.tasks.iter().position(|e| e.1 == "CareerStart").unwrap() as u16;
        let mut kb3 = Kb::new(&t, 22000, 34, 777);
        kb3.p.retired_tasks.insert(start);
        let mut f3 = Flow::load(&dir, &mut kb3);
        f3.generate(&t, &u, &mut kb3);
        let mut names: Vec<&str> = kb3.p.hookman_progress.iter().map(|h| t.hookmen[h.0 as usize][h.1 as usize].as_str()).collect();
        names.sort();
        assert_eq!(names, ["Culture_1_part_1", "Luxury_1_part_1", "Muscle_1_part_1"]);
        // San Diego had no open race, so one of them was reopened (FUN_004C4A48).
        let mut reopened = 0;
        for e in 0..3 {
            match kb3.hookman_put_aside_race(e) {
                Some(j) => {
                    let p = &kb3.put_aside[j];
                    assert_eq!((p.purpose, p.priority, p.o.r.city), (2, 10, 0));
                    assert_ne!(p.o.cruise_name, -1);
                }
                None => {
                    let o = &kb3.open[kb3.hookman_open_race(e).unwrap()];
                    assert_ne!(o.cruise_name, -1);
                    reopened += 1;
                }
            }
        }
        assert_eq!(reopened, 1);
        if std::env::var("MC3_FLOW_DUMP").is_ok() {
            eprintln!("co {} window {} hookmen {:?}", kb3.p.career_order, kb3.order_window, kb3.p.hookman_progress);
            for o in kb3.offered() {
                eprintln!("{:>2} {:<40} hm {:>2} sq {:>2} order {:>3} cruise {:>4} flags {} rel {}", o.r.city, t.races[o.r.city as usize][o.r.race as usize], o.r.hookman, o.r.side_quest, t.race_order[o.r.city as usize][o.r.race as usize], o.cruise_name, o.flags, o.relative_difficulty);
            }
        }
        // The same seed stocks the same races.
        let mut kb2 = Kb::new(&t, 22000, 34, 12345);
        let mut f2 = Flow::load(&dir, &mut kb2);
        f2.generate(&t, &u, &mut kb2);
        assert_eq!(kb.open, kb2.open);
        assert_eq!(kb.put_aside, kb2.put_aside);
    }
}

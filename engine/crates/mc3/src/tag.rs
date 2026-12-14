//! Tag races (type 13, race class 0x62FB90, constructor FUN_003CE208; race.md "Tag"): every racer first drives to the
//! race's one checkpoint, the meeting point (FUN_003CE908); the last to arrive (or, once 60 s have gone or all but one
//! have arrived, a random racer still on the way) becomes "it" (race +0x12C4, FUN_003CEC18). Every 3 s each other
//! racer scores by its distance to the it car (10 within 30 m, 5 within 75 m, 3 within 120 m) and the it car by the
//! others' average distance band (FUN_003CF5B8); the first score to reach the limit ends the race (FUN_003CE868 /
//! FUN_003CFBA0). The it car hands "it" on by touching another racer (FUN_002DBAC0 → race vt+0xAC FUN_003CF440 →
//! FUN_003CF538) once its 3 s cooldown (holder +0x34) is out.

use glam::Vec3;

/// FUN_0033EB28 (the arcade and career set-ups): session +0x2C = 500 for tag; the constructor and the set-up
/// FUN_003CE390 copy it to the limit +0x12D0 (`RaceSpecificParams` `GoalScore`, FUN_003D0258, would replace it; no
/// shipped tag race has one). MenuCustomRaceType's `RO_Point_Limit` changes it; 0 (`GP_None`) never ends the race.
pub const LIMIT: i32 = 500;
/// Race +0x12DC (FUN_003CE390: 60.0): the meeting phase's length; the HUD clock counts it down.
pub const MEET_TIME: f32 = 60.0;
/// Race +0x12E0 (the constructor: 3.0): the scoring period; the timer +0x12E4 starts at 0.
pub const TICK: f32 = 3.0;
/// Race +0x12E8..+0x12F4 (the constructor: 30, 75, 120 and DAT_0065F6C8 = FLT_MAX): the distance bands
/// (FUN_003CFAA8: the first band whose square exceeds the squared 3-D distance to the it car).
pub const BANDS: [f32; 4] = [30.0, 75.0, 120.0, f32::MAX];
/// Race +0x12F8..+0x1304 (10, 5, 3, 0): a chaser's points per period by its band (FUN_003CF698).
pub const CHASER_POINTS: [i32; 4] = [10, 5, 3, 0];
/// FUN_003CF940: the it car's value of each other racer's band (0, 0, 1, 3; the code's constants 0.0, 0.0, 1.0,
/// 3.0), averaged over the other racers; the it car scores the average rounded (`(int)(v + 0.5)`).
pub const IT_VALUES: [f32; 4] = [0.0, 0.0, 1.0, 3.0];
/// FUN_002DBD58 / FUN_002DBD70: the new it car's holder +0x31 = 1 and its cooldown +0x34 = 3 s (counted down by the
/// holder update FUN_002DAEC8 while above 0).
pub const COOLDOWN: f32 = 3.0;
/// The local map's border (FUN_00286D78, tag): the it car's rate above this uses the colour +0x1320, else above 0
/// the colour +0x1330.
pub const BORDER_RATE: f32 = 2.0;
/// Race +0x1310..+0x133C (the constructor): the local map border's colours by band (0.8, 0.1, 0.1), (0.1, 0.1, 0.8)
/// and (0.1, 0.8, 0.1); their alphas (0.4, 0.33, 0.25) are replaced by the border colour's (FUN_00286D78), and the
/// fourth set (0.8, 0.8, 0.8, 0) is never read.
pub const BORDER_COLORS: [[f32; 3]; 3] = [[0.8, 0.1, 0.1], [0.1, 0.1, 0.8], [0.1, 0.8, 0.1]];

/// What a racer is for the tag rules (the vehicle list DAT_0070E584: the player, then the opponents).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TagRacer {
    /// The car's matrix position (FUN_0051B808 +0x24).
    pub pos: Vec3,
    /// The holder's applied powerup is Stealth (FUN_002DB4A0 = 4).
    pub stealth: bool,
    /// … or Shield (6).
    pub shield: bool,
}

/// What one update asks of the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TagStep {
    /// FUN_003CEC18 made this racer it (the splash FUN_003CED40 follows).
    pub picked: Option<usize>,
    /// The racers that arrived at the meeting point this update (their markers fade, FUN_003CEFD8).
    pub arrived: Vec<usize>,
    /// The scores changed (a scoring period ran).
    pub scored: bool,
    /// FUN_003CFBA0: the race is over (every car's finish mode, racer +0 = 1, race state 6).
    pub over: bool,
}

/// One tag race's state.
#[derive(Clone, Debug)]
pub struct Tag {
    /// +0x12C4: the it racer (−1 none).
    pub it: Option<usize>,
    /// +0x12C0: the race is over.
    pub over: bool,
    /// +0x12C8: the racers that reached the meeting point; +0x12CC the racers present (offline every vehicle).
    pub arrivals: usize,
    pub present: usize,
    /// +0x12D0: the score limit (0: none).
    pub limit: i32,
    /// +0x12D4: each racer's arrival time (DAT_0065F6CC = FLT_MAX until it arrives; all FLT_MAX again once one is it).
    pub arrival: Vec<f32>,
    /// +0x12E4: the scoring timer.
    pub timer: f32,
    /// Each racer's score (racer +0x40, the race's list +0x5BC).
    pub scores: Vec<i32>,
    /// Each racer's holder +0x34: the it car's hand-on cooldown.
    pub cooldown: Vec<f32>,
    /// +0x12C1 (session +0x24 ≠ 0, FUN_003CF348), each vehicle's team (vehicle +0x30) and the teams' scores
    /// (+0x5C4 + 0x30·team).
    pub teams_on: bool,
    pub team: Vec<i32>,
    pub team_scores: [i32; 3],
}

impl Tag {
    /// FUN_003CE208 / FUN_003CE390 for `racers` vehicles (offline every one is present): no it, every racer's score
    /// 0, arrival time FLT_MAX and checkpoint +0x30 = 0; the timer 0, no arrivals, the limit from the session.
    pub fn new(racers: usize, limit: i32) -> Tag {
        Tag {
            it: None,
            over: false,
            arrivals: 0,
            present: racers,
            limit,
            arrival: vec![f32::MAX; racers],
            timer: 0.0,
            scores: vec![0; racers],
            cooldown: vec![0.0; racers],
            teams_on: false,
            team: vec![0; racers],
            team_scores: [0; 3],
        }
    }

    /// FUN_003CF348's +0x12C1 = session +0x24 ≠ 0, with the vehicles' teams.
    pub fn with_teams(mut self, team: Vec<i32>, on: bool) -> Tag {
        self.team = team;
        self.teams_on = on;
        self
    }

    /// Whether racer `i` still has the meeting point ahead (FUN_003CE720's per-player test: no it and no arrival
    /// time): its marker is shown (FUN_003CEF10: racer +0x48 bit 0 cleared, +0x30 = 0) or hidden (FUN_003CEFD8: bit
    /// 0 set, +0x30 = −1).
    pub fn open(&self, i: usize) -> bool {
        self.it.is_none() && self.arrival.get(i).is_some_and(|&t| t == f32::MAX)
    }

    /// FUN_003CFAA8: racer `i`'s distance band to the it car (3 without one).
    pub fn band(&self, i: usize, racers: &[TagRacer]) -> usize {
        let (Some(it), Some(me)) = (self.it.and_then(|k| racers.get(k)), racers.get(i)) else { return 3 };
        let d2 = (me.pos - it.pos).length_squared();
        BANDS.iter().position(|&b| d2 < b * b).unwrap_or(3)
    }

    /// FUN_003CF940: the it car's rate, the mean of [`IT_VALUES`] over the other racers' bands (0 without others).
    pub fn it_rate(&self, racers: &[TagRacer]) -> f32 {
        let mut sum = 0.0;
        let mut n = 0;
        for i in 0..racers.len() {
            if Some(i) != self.it {
                sum += IT_VALUES[self.band(i, racers)];
                n += 1;
            }
        }
        if n == 0 { sum } else { sum / n as f32 }
    }

    /// Race vt+0xB8 (FUN_003CF858): racer `i`'s score += `n`, kept at 0 or above and at most the limit when there
    /// is one; with +0x12C1 its team's score (FUN_003DD0F0) += `n` − (limit − the racer's sum) when the limit cut
    /// the racer's (the game adds the overshoot again; a cut at 0 is not counted), kept within 0 and the limit.
    pub fn add(&mut self, i: usize, n: i32) {
        let Some(s) = self.scores.get_mut(i) else { return };
        let v = *s + n;
        let (v, cut) = if v < 0 {
            (0, 0)
        } else if 0 < self.limit && self.limit < v {
            (self.limit, self.limit - v)
        } else {
            (v, 0)
        };
        *s = v;
        if self.teams_on {
            let t = self.team.get(i).copied().unwrap_or(0).clamp(0, 2) as usize;
            let w = self.team_scores[t] + n - cut;
            self.team_scores[t] = if w < 0 { 0 } else if 0 < self.limit && self.limit < w { self.limit } else { w };
        }
    }

    /// FUN_003CE868: a limit above 0 that some racer's score (with +0x12C1: team 1's +0x5F4 or team 2's +0x624) has
    /// reached.
    pub fn limit_reached(&self) -> bool {
        if self.limit <= 0 {
            return false;
        }
        if self.teams_on {
            return self.limit <= self.team_scores[1] || self.limit <= self.team_scores[2];
        }
        self.scores.iter().any(|&s| self.limit <= s)
    }

    /// FUN_003CFCF0's team branch (+0x12C1): team 1 when its score reached the limit, else team 2 when its did, else 0
    /// (`TIE`); each local player's +0x5D = its team (player +0x30) is that team, splash 9 `TIE` / 9 `hud_you_win` /
    /// 10 `hud_you_lose`. None without teams.
    pub fn team_winner(&self) -> Option<i32> {
        self.teams_on.then(|| {
            if self.limit <= self.team_scores[1] {
                1
            } else if self.limit <= self.team_scores[2] {
                2
            } else {
                0
            }
        })
    }

    /// Race vt+0xB4 (FUN_003CEC18) on racer `i`: it becomes it, its holder +0x31 is set with the 3 s cooldown
    /// (FUN_002DBD58), every arrival time goes back to FLT_MAX (DAT_0065F6DC) and every racer's holder +0x38 = 1.
    fn make_it(&mut self, i: usize) {
        self.it = Some(i);
        if let Some(c) = self.cooldown.get_mut(i) {
            *c = COOLDOWN;
        }
        self.arrival.fill(f32::MAX);
    }

    /// FUN_003CF0B8 offline: when every present racer has arrived the latest arrival (FUN_003CF210: the largest time
    /// above 0 and below FLT_MAX, else the last racer), else a random one still on the way (FUN_003CF120: from
    /// `rand % count` onwards, wrapping, the first without an arrival time, else the last racer looked at).
    fn pick(&self, rand: &mut dyn FnMut() -> u32) -> usize {
        let n = self.arrival.len();
        if self.arrivals == self.present {
            let mut best = (0.0, None);
            for (i, &t) in self.arrival.iter().enumerate() {
                if best.0 < t && t < f32::MAX {
                    best = (t, Some(i));
                }
            }
            return best.1.unwrap_or(n.saturating_sub(1));
        }
        let start = rand() as usize % n.max(1);
        let mut last = start;
        for k in 0..n {
            let i = (start + k) % n;
            last = i;
            if self.arrival[i] == f32::MAX {
                return i;
            }
        }
        last
    }

    /// Race vt+0x40 (FUN_003CE720) after the base update, one race update at race clock `clock` with the game step
    /// `dt`. `at_meeting(i)` is the checkpoint test of racer `i`'s car against checkpoint 0 (FUN_003DC3A8 → FUN_003DC4A0;
    /// the only checkpoint of every shipped tag race, so the test's wide flag never applies). `rand` draws from the
    /// simulation seed DAT_006D5550 (`(x >> 16) & 0x7FFF`).
    pub fn update(&mut self, clock: f32, dt: f32, racers: &[TagRacer], at_meeting: &dyn Fn(usize) -> bool, rand: &mut dyn FnMut() -> u32) -> TagStep {
        let mut step = TagStep::default();
        if self.over {
            return step;
        }
        match self.it {
            None => {
                // FUN_003CE908: each racer not yet arrived that reaches the meeting point arrives now.
                let in_time = clock <= MEET_TIME;
                for i in 0..self.arrival.len().min(racers.len()) {
                    if self.arrival[i] == f32::MAX && at_meeting(i) {
                        self.arrivals += 1;
                        self.arrival[i] = clock;
                        step.arrived.push(i);
                    }
                }
                // All but one arrived, or the meeting time is over: pick the it racer.
                if !(self.arrivals + 1 < self.present && in_time) && !self.arrival.is_empty() {
                    let i = self.pick(rand);
                    self.make_it(i);
                    step.picked = Some(i);
                }
            }
            Some(it) => {
                // FUN_003CF5B8: the scoring period.
                self.timer -= dt;
                if self.timer <= 0.0 {
                    self.timer += TICK;
                    for i in 0..racers.len().min(self.scores.len()) {
                        if i != it {
                            let p = CHASER_POINTS[self.band(i, racers)];
                            if p != 0 {
                                self.add(i, p);
                            }
                        }
                    }
                    let rate = self.it_rate(racers);
                    if rate != 0.0 {
                        self.add(it, (rate + 0.5) as i32);
                    }
                    step.scored = true;
                }
                // FUN_003CE868 (or a timed race's time out: tag sets no time, `RaceStartTime` 0 in every shipped race).
                if self.limit_reached() {
                    self.over = true;
                    step.over = true;
                }
            }
        }
        step
    }

    /// The holder update FUN_002DAEC8's countdown of +0x34 while above 0, per racer (game step `dt`).
    pub fn cool(&mut self, dt: f32) {
        for c in &mut self.cooldown {
            if 0.0 < *c {
                *c -= dt;
            }
        }
    }

    /// A contact of racer `a`'s car with racer `b`'s (the contact callback FUN_002D2CC8 → FUN_002DBAC0 on `a`'s holder,
    /// while `a`'s damage is below MaxDamage): when `a` is it (+0x31), its cooldown is out and neither car is in
    /// Stealth or Shield (FUN_002DBAC0 for `a`, race vt+0xAC FUN_003CF440 for `b`), race vt+0xB0 (FUN_003CF538) hands
    /// "it" to `b` with its 3 s cooldown. Returns whether it moved.
    pub fn contact(&mut self, a: usize, b: usize, racers: &[TagRacer]) -> bool {
        if self.it != Some(a) || a == b || 0.0 < self.cooldown.get(a).copied().unwrap_or(0.0) {
            return false;
        }
        let (Some(ra), Some(rb)) = (racers.get(a), racers.get(b)) else { return false };
        if ra.stealth || ra.shield || rb.stealth || rb.shield {
            return false;
        }
        self.it = Some(b);
        if let Some(c) = self.cooldown.get_mut(b) {
            *c = COOLDOWN;
        }
        true
    }

    /// Race vt+0xF0 (FUN_003CFFF0) for player `p` (racer index), offline: nothing with one racer; the it player gets
    /// the nearest other racer not in Stealth (squared 3-D distance below FLT_MAX), or nothing; without an it the
    /// meeting point (checkpoint 0's +0x110); else the it car unless it is in Stealth.
    pub fn point(&self, p: usize, racers: &[TagRacer], meeting: Option<Vec3>) -> Option<Vec3> {
        if racers.len() < 2 {
            return None;
        }
        match self.it {
            Some(it) if it == p => {
                let me = racers.get(p)?.pos;
                let mut best = (f32::MAX, None);
                for (i, r) in racers.iter().enumerate() {
                    if i != it && !r.stealth {
                        let d2 = (me - r.pos).length_squared();
                        if d2 < best.0 {
                            best = (d2, Some(r.pos));
                        }
                    }
                }
                best.1
            }
            Some(it) => racers.get(it).filter(|r| !r.stealth).map(|r| r.pos),
            None => meeting,
        }
    }

    /// Race vt+0x8C (FUN_003CFCF0) at race state 6, without teams: the first racer with the highest score wins
    /// (racer 0 when every score is 0); each local player's +0x5D = it is that racer, and its splash is 9 with
    /// `hud_you_win` or 10 with `hud_you_lose`.
    pub fn winner(&self) -> usize {
        let mut best = (0, 0);
        for (i, &s) in self.scores.iter().enumerate() {
            if best.0 < s {
                best = (s, i);
            }
        }
        best.1
    }

    /// The local map's border colour for player `p` (FUN_00286D78 for type 13): with an it racer, the it player's by
    /// its rate (above 2 the colour +0x1320, above 0 +0x1330), another player's by its band (0..2: +0x1310 +
    /// 0x10·band); the alpha stays RegularBorderColor's (+0x6C). None: RegularBorderColor (+0x60) as it is.
    pub fn border_tint(&self, p: usize, racers: &[TagRacer]) -> Option<[f32; 3]> {
        let it = self.it?;
        let k = if it == p {
            let rate = self.it_rate(racers);
            if BORDER_RATE < rate {
                1
            } else if 0.0 < rate {
                2
            } else {
                return None;
            }
        } else {
            match self.band(p, racers) {
                b @ 0..=2 => b,
                _ => return None,
            }
        };
        Some(BORDER_COLORS[k])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> TagRacer {
        TagRacer { pos: Vec3::new(x, 0.0, 0.0), stealth: false, shield: false }
    }

    #[test]
    fn the_last_to_arrive_is_it() {
        let mut t = Tag::new(3, LIMIT);
        let racers = [at(0.0), at(1.0), at(2.0)];
        let mut rand = || 0;
        // Racer 1 arrives at 5 s: one of three, no pick (two still on the way).
        let s = t.update(5.0, 1.0 / 60.0, &racers, &|i| i == 1, &mut rand);
        assert_eq!((s.arrived.clone(), s.picked), (vec![1], None));
        // Racer 0 arrives at 7 s: all but one, so the pick is random among those on the way (only racer 2).
        let s = t.update(7.0, 1.0 / 60.0, &racers, &|i| i == 0, &mut rand);
        assert_eq!(s.picked, Some(2));
        assert_eq!(t.it, Some(2));
        assert!(t.arrival.iter().all(|&a| a == f32::MAX));
        assert_eq!(t.cooldown[2], COOLDOWN);
    }

    #[test]
    fn all_arrived_picks_the_latest() {
        let mut t = Tag::new(2, LIMIT);
        let racers = [at(0.0), at(1.0)];
        let mut rand = || 0;
        // With two racers one arrival is all but one: the pick runs at once, the arrivals being 1 of 2.
        let s = t.update(4.0, 0.0, &racers, &|_| true, &mut rand);
        // Both arrived in the same update: everyone arrived, the latest (equal times: the first found) is it.
        assert_eq!(s.picked, Some(0));
    }

    #[test]
    fn the_meeting_time_runs_out() {
        let mut t = Tag::new(3, LIMIT);
        let racers = [at(0.0), at(1.0), at(2.0)];
        let mut rand = || 4;
        assert_eq!(t.update(60.0, 0.0, &racers, &|_| false, &mut rand).picked, None);
        // Past 60 s: 4 % 3 = 1, the first racer from there without an arrival.
        assert_eq!(t.update(60.1, 0.0, &racers, &|_| false, &mut rand).picked, Some(1));
    }

    #[test]
    fn scoring_by_bands() {
        let mut t = Tag::new(4, LIMIT);
        t.it = Some(0);
        let racers = [at(0.0), at(20.0), at(50.0), at(500.0)];
        let mut rand = || 0;
        let s = t.update(10.0, 1.0 / 60.0, &racers, &|_| false, &mut rand);
        assert!(s.scored);
        // Chasers 10, 5, 0 (band 3); it: (0 + 0 + 3) / 3 = 1.0 → 1.
        assert_eq!(t.scores, vec![1, 10, 5, 0]);
        assert!((t.timer - (TICK - 1.0 / 60.0)).abs() < 1e-6);
        // No period until the timer runs out again.
        assert!(!t.update(10.1, 1.0, &racers, &|_| false, &mut rand).scored);
    }

    #[test]
    fn the_limit_ends_the_race() {
        let mut t = Tag::new(2, 20);
        t.it = Some(1);
        let racers = [at(0.0), at(1.0)];
        let mut rand = || 0;
        t.update(0.0, 0.0, &racers, &|_| false, &mut rand);
        assert_eq!(t.scores[0], 10);
        t.timer = 0.0;
        let s = t.update(3.0, 0.0, &racers, &|_| false, &mut rand);
        assert!(s.over && t.over);
        assert_eq!(t.scores[0], 20);
        assert_eq!(t.winner(), 0);
        // Over: nothing more.
        assert_eq!(t.update(9.0, 9.0, &racers, &|_| false, &mut rand), TagStep::default());
    }

    #[test]
    fn the_score_is_kept_in_range() {
        let mut t = Tag::new(1, 100);
        t.add(0, -5);
        assert_eq!(t.scores[0], 0);
        t.add(0, 250);
        assert_eq!(t.scores[0], 100);
        t.limit = 0;
        t.add(0, 250);
        assert_eq!(t.scores[0], 350);
    }

    #[test]
    fn contact_hands_it_on_after_the_cooldown() {
        let mut t = Tag::new(3, LIMIT);
        t.make_it(0);
        let mut racers = [at(0.0), at(1.0), at(2.0)];
        assert!(!t.contact(0, 1, &racers));
        t.cool(COOLDOWN);
        assert!(!t.contact(1, 2, &racers));
        racers[1].shield = true;
        assert!(!t.contact(0, 1, &racers));
        racers[1].shield = false;
        assert!(t.contact(0, 1, &racers));
        assert_eq!((t.it, t.cooldown[1]), (Some(1), COOLDOWN));
    }

    #[test]
    fn points_for_the_arrow() {
        let mut t = Tag::new(3, LIMIT);
        let mut racers = [at(0.0), at(10.0), at(-5.0)];
        let meet = Some(Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(t.point(0, &racers, meet), meet);
        assert_eq!(t.point(0, &racers[..1], meet), None);
        t.it = Some(0);
        assert_eq!(t.point(0, &racers, meet), Some(Vec3::new(-5.0, 0.0, 0.0)));
        racers[2].stealth = true;
        assert_eq!(t.point(0, &racers, meet), Some(Vec3::new(10.0, 0.0, 0.0)));
        assert_eq!(t.point(1, &racers, meet), Some(Vec3::ZERO));
        racers[0].stealth = true;
        assert_eq!(t.point(1, &racers, meet), None);
    }

    #[test]
    fn border_colours() {
        let mut t = Tag::new(3, LIMIT);
        let racers = [at(0.0), at(80.0), at(500.0)];
        assert_eq!(t.border_tint(0, &racers), None);
        t.it = Some(0);
        // The it player: (band 2 → 1, band 3 → 3) / 2 = 2.0, not above 2: the colour +0x1330.
        assert_eq!(t.border_tint(0, &racers), Some([0.1, 0.8, 0.1]));
        assert_eq!(t.border_tint(1, &racers), Some([0.1, 0.8, 0.1]));
        assert_eq!(t.border_tint(2, &racers), None);
    }

    #[test]
    fn team_scores_and_result() {
        let mut t = Tag::new(3, 10).with_teams(vec![2, 1, 2], true);
        t.add(0, 8);
        t.add(2, 5);
        // Racer 2's 5 counts in full, team 2's 13 is held at the limit.
        assert_eq!((t.scores[2], t.team_scores[2]), (5, 10));
        assert!(t.limit_reached());
        assert_eq!(t.team_winner(), Some(2));
        // Racer 0 at the limit: its next 4 are cut, and so are the team's.
        t.add(0, 4);
        assert_eq!((t.scores[0], t.team_scores[2]), (10, 10));
        // A loss below 0 for a racer still comes off its team in full.
        t.add(1, -3);
        assert_eq!((t.scores[1], t.team_scores[1]), (0, 0));
    }
}

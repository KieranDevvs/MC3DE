//! Paint races (type 20, race class 0x630268, constructor FUN_003EB138; race.md "Paint"): two teams paint the race's
//! checkpoints by driving through them (the AI racers with the wide test, FUN_003EB948; the local players with the
//! plain one, FUN_003EBB30). A painted checkpoint takes its painter's team and look (7 `redcp` for team 1, 8 `bluecp`
//! for team 2) and blinks for 3 s, during which nobody repaints it (FUN_003EBF58). The first team holding the
//! session's percentage of the checkpoints wins (FUN_003EC140); the 10-minute clock's end stops the race too. The
//! result (vt+0x8C FUN_003EC670) compares the team scores. One machine (DAT_00619D5C +0x10 < 0) only.

use glam::Vec3;

/// FUN_0033EB28 (the arcade set-up for type 20): session +0x2C = 60, the paint percentage (MenuCustomRaceType's
/// `RO_Paint_Percentage`: 0, 60, 80, 100).
pub const LIMIT: i32 = 60;
/// FUN_0033EB28: session +0x24 = 2 (`RO_Team_Mode_Balanced`); MenuCustomRaceType offline steps it over 1 / 2 for paint.
pub const TEAMS: i32 = 2;
/// The constructor's +0x12D0 = 3.0: a painted checkpoint's blink (record +8, FUN_003EBF18) and the repaint window.
pub const BLINK: f32 = 3.0;
/// FUN_003EBDB8: the checkpoint looks (marker +0x68 → the style DAT_007141B0[look], race.md "Checkpoint looks") by
/// the record's team: 7 `redcp` (team 1), 8 `bluecp` (team 2), else 9 `greencp` (the race's start look).
pub const LOOK_RED: usize = 7;
pub const LOOK_BLUE: usize = 8;
pub const LOOK_NONE: usize = 9;

/// A checkpoint's record (0x18 bytes at race +0x12C0; FUN_003EB558 / FUN_003EB1A0 reset each to these values).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    /// +0x00: the team (0 unpainted).
    pub team: i32,
    /// +0x04: the race-state timer (DAT_00619DB8 +8) of the last paint, −1 before.
    pub time: f32,
    /// +0x08: the blink left (FUN_003EB7A8 counts it down).
    pub timer: f32,
    /// +0x10: the painter (a local player's index, or the local player count + an AI racer's), −1 none.
    pub racer: i32,
    /// +0x0C..+0x0E: per team, an AI racer is on its way to it (FUN_003EB538); a paint clears all three.
    pub claims: [bool; 3],
}

impl Default for Record {
    fn default() -> Record {
        Record { team: 0, time: -1.0, timer: 0.0, racer: -1, claims: [false; 3] }
    }
}

/// A racer as the paint rules see it: its team (a player's +0x30, an AI racer's list entry +0x40) and its car's
/// matrix position (FUN_0051B808 → +0x34).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintRacer {
    pub team: i32,
    pub pos: Vec3,
}

/// What one update did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaintStep {
    /// (checkpoint, painter, look) for each paint, in order; a local player's also posts event 0x15 (FUN_003EC0A8).
    pub painted: Vec<(usize, i32, usize)>,
    /// The checkpoints whose blink ended (FUN_003EB7A8: marker +0xF1 = 1, +0xF0 = 0).
    pub shown: Vec<usize>,
    /// FUN_003EC140 ended the race (FUN_003EC460 / FUN_003EC500) with this winning team (0 none).
    pub over: Option<i32>,
}

/// FUN_00519E88(n): the two teams' shares of n players, (team 1, team 2); the odd one goes to team 2 when n & 2 is
/// clear, else to team 1.
fn split(n: i32) -> (i32, i32) {
    let odd = n & 1;
    ((n + odd * ((n & 2) >> 1)) / 2, (n + odd * ((!n & 2) >> 1)) / 2)
}

/// FUN_00519B78 (from the player list's constructor FUN_00519900, player +0x30): the local players' teams from their
/// session records' wishes (+0x114 + i·0x2C +0x20: 2 → team 2, 1 → team 1, else none) and the team mode +0x24.
/// Mode 0 puts every player in team 0; 1 puts them all on the side the wishes favour (team 2 on a tie); 3 fills each
/// side up to its share; others (2) take the shares (FUN_00519E88), swapped toward the side the wishes favour. Then
/// each player moves: a team-1 wish while team 1 is over its share goes to team 2; a team-2 wish while team 2 is over
/// goes to team 1; no wish takes team 2 while it is under its share, else team 1 while that is.
pub fn player_teams(mode: i32, wishes: &[i32]) -> Vec<i32> {
    let n = wishes.len() as i32;
    let mut teams: Vec<i32> = wishes.iter().map(|w| if *w == 2 || *w == 1 { *w } else { 0 }).collect();
    let mut on1 = wishes.iter().filter(|w| **w == 1).count() as i32;
    let mut on2 = wishes.iter().filter(|w| **w == 2).count() as i32;
    let free = n - on1 - on2;
    let (mut want1, mut want2) = (0, 0);
    match mode {
        1 => {
            if on2 < on1 {
                want1 = n;
            } else {
                want2 = n;
            }
        }
        0 => return vec![0; wishes.len()],
        3 => {
            let (a, b) = split(n);
            let (mut r1, mut r2) = ((a - on1).max(0), (b - on2).max(0));
            want1 = on1;
            want2 = on2;
            for _ in 0..free {
                if r2 < r1 {
                    r1 -= 1;
                    want1 += 1;
                } else {
                    r2 -= 1;
                    want2 += 1;
                }
            }
        }
        _ => {
            (want1, want2) = split(n);
            let swap = if on2 < on1 { want1 < want2 } else if on1 < on2 { want2 < want1 } else { false };
            if swap {
                std::mem::swap(&mut want1, &mut want2);
            }
        }
    }
    for t in &mut teams {
        match *t {
            1 => {
                if want1 < on1 {
                    on1 -= 1;
                    on2 += 1;
                    *t = 2;
                }
            }
            0 => {
                if on2 < want2 {
                    on2 += 1;
                    *t = 2;
                } else if on1 < want1 {
                    on1 += 1;
                    *t = 1;
                }
            }
            2 => {
                if want2 < on2 {
                    on2 -= 1;
                    on1 += 1;
                    *t = 1;
                }
            }
            _ => {}
        }
    }
    teams
}

/// FUN_00401D70 (the AI racer list DAT_00618B68, entry +0x40): AI racer `i` of `count` behind `locals` local players.
/// Mode 1: team 2 while i + locals is below half of locals + count, else 1; mode 0: 1; otherwise 1 for an odd
/// i + locals, else 2. (A racer built from the race's cop records, which a cop car's record takes while they last,
/// keeps the constructor's 0; no shipped paint race has one.)
pub fn ai_team(mode: i32, i: usize, locals: usize, count: usize) -> i32 {
    let at = (i + locals) as i32;
    match mode {
        1 => {
            if at < (locals + count) as i32 / 2 {
                2
            } else {
                1
            }
        }
        0 => 1,
        _ => {
            if at & 1 != 0 {
                1
            } else {
                2
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub records: Vec<Record>,
    /// +0x12CC: the records a team needs (the checkpoint count · session +0x2C / 100).
    pub need: i32,
    /// +0x12C8: a paint happened this update.
    pub painted: bool,
    /// +0x12C9: the race is over (the update stops).
    pub over: bool,
    /// +0x12D4: the network end delay (−1; one machine never sets it).
    pub end_at: f32,
    /// Session +0x34 (`RO_NeutralMode_*`, 0 from FUN_0033EB28 and unreachable in the menu): repainting a painted
    /// checkpoint clears it instead.
    pub neutral: bool,
    /// The racers' teams: the local players (0..locals), then the AI racers.
    pub teams: Vec<i32>,
    pub locals: usize,
    /// FUN_003EC2D8 → FUN_003DD0C0: each racer's score +0x40 (the records it painted), by the same index as `teams`.
    pub scores: Vec<i32>,
    /// FUN_003DD0F0: the teams' scores race +0x5C4 + 0x30·team (team 0 counts the unpainted records).
    pub team_scores: [i32; 3],
}

impl Paint {
    /// The set-up FUN_003EB1A0 on `checkpoints` records (sized by vt+0xEC FUN_003EB558 to the checkpoint count).
    pub fn new(checkpoints: usize, limit: i32, neutral: bool, teams: Vec<i32>, locals: usize) -> Paint {
        let n = teams.len();
        let mut p = Paint {
            records: vec![Record::default(); checkpoints],
            need: checkpoints as i32 * limit / 100,
            painted: false,
            over: false,
            end_at: -1.0,
            neutral,
            teams,
            locals,
            scores: vec![0; n],
            team_scores: [0; 3],
        };
        p.team_scores[0] = checkpoints as i32;
        p
    }

    /// FUN_003EBF58: may team `team` paint record `k` at race-state time `time`? While the record is past its paint
    /// time, only when its blink is over and it is another team's; at or before it, only within the window
    /// (+0x12D0) before. Either way not in the second before the end delay +0x12D4.
    pub fn gate(&self, time: f32, k: usize, team: i32) -> bool {
        let r = &self.records[k];
        let open = if time <= r.time { r.time - BLINK < time } else { r.timer <= 0.0001 && r.team != team };
        if !open {
            return false;
        }
        let f = self.end_at;
        if time <= f { time < f - 1.0 } else { true }
    }

    /// FUN_003EBDB8 (with FUN_003EBF18's blink: record +8 = +0x12D0, marker +0xF0 = 1, +0xF8 = 0): racer `racer` of
    /// team `team` paints record `k`; returns the look for the checkpoint's marker.
    pub fn paint(&mut self, time: f32, k: usize, racer: i32, team: i32) -> usize {
        let neutral = self.neutral;
        let r = &mut self.records[k];
        r.timer = BLINK;
        // FUN_003EBDB8's end: no AI racer is on its way to it any more.
        r.claims = [false; 3];
        let team = if r.team == 0 || !neutral {
            r.team = team;
            r.racer = racer;
            team
        } else {
            r.team = 0;
            r.racer = -1;
            0
        };
        r.time = time;
        self.recount();
        self.painted = true;
        match team {
            1 => LOOK_RED,
            2 => LOOK_BLUE,
            _ => LOOK_NONE,
        }
    }

    /// FUN_003EC2D8: the racers' and teams' scores from the records.
    fn recount(&mut self) {
        let mut teams = [0i32; 3];
        let mut racers = vec![0i32; self.scores.len()];
        for r in &self.records {
            if let Some(t) = teams.get_mut(r.team as usize) {
                *t += 1;
            }
            if let Some(s) = usize::try_from(r.racer).ok().and_then(|i| racers.get_mut(i)) {
                *s += 1;
            }
        }
        self.scores = racers;
        self.team_scores = teams;
    }

    /// The class update FUN_003EB760 (after the base update FUN_003DD108), unless over: FUN_003EB7A8's blink timers
    /// (`dt`), then FUN_003EB8A0: the AI racers (FUN_003EB948, the wide test) and the local players (FUN_003EBB30), each
    /// against every record of another team; `hit(k, pos, wide)` is FUN_003DC3A8. `time` is the race-state timer
    /// (DAT_00619DB8 +8); `timed_out` is a timed race with player 0's time (+8) out. After a paint or with the time out,
    /// FUN_003EC140.
    pub fn update(&mut self, time: f32, dt: f32, players: &[PaintRacer], ai: &[PaintRacer], hit: &dyn Fn(usize, Vec3, bool) -> bool, timed_out: bool) -> PaintStep {
        let mut step = PaintStep::default();
        if self.over {
            return step;
        }
        for (k, r) in self.records.iter_mut().enumerate() {
            let before = r.timer;
            if 0.0 < before {
                r.timer = (before - dt).max(0.0);
            }
            if 0.0001 < before && r.timer <= 0.0001 {
                step.shown.push(k);
            }
        }
        for (i, a) in ai.iter().enumerate() {
            for k in 0..self.records.len() {
                if a.team != self.records[k].team && hit(k, a.pos, true) && self.gate(time, k, a.team) {
                    let racer = (self.locals + i) as i32;
                    let look = self.paint(time, k, racer, a.team);
                    step.painted.push((k, racer, look));
                }
            }
        }
        for (i, p) in players.iter().enumerate() {
            for k in 0..self.records.len() {
                if p.team != self.records[k].team && hit(k, p.pos, false) && self.gate(time, k, p.team) {
                    let look = self.paint(time, k, i as i32, p.team);
                    step.painted.push((k, i as i32, look));
                }
            }
        }
        if self.painted || 0.0 < self.end_at || timed_out {
            step.over = self.check(timed_out);
            self.painted = false;
        }
        step
    }

    /// FUN_003EC140 (one machine): the team with the most records (team 1 on a tie; none when no record is painted)
    /// wins once it holds `need` (above 0) of them, or at the time-out; then FUN_003EC460 and the end FUN_003EC500
    /// (every car's finish mode, every racer finished, every marker shown and steady, +0x12C9, race state 6). Else
    /// the end delay goes back to −1.
    fn check(&mut self, timed_out: bool) -> Option<i32> {
        let mut counts = [0i32; 3];
        for r in &self.records {
            if let Some(t) = counts.get_mut(r.team as usize) {
                *t += 1;
            }
        }
        let (mut winner, mut best) = (0, 0);
        for (t, &c) in counts.iter().enumerate().skip(1) {
            if best < c {
                best = c;
                winner = t;
            }
        }
        if (winner != 0 || timed_out) && (timed_out || (0 < self.need && self.need <= counts[winner])) {
            self.over = true;
            return Some(winner as i32);
        }
        self.end_at = -1.0;
        None
    }

    /// vt+0x8C FUN_003EC670: team 1's score +0x5F4 against team 2's +0x624: the higher wins, 0 on a tie.
    pub fn winner(&self) -> i32 {
        match self.team_scores[1].cmp(&self.team_scores[2]) {
            std::cmp::Ordering::Greater => 1,
            std::cmp::Ordering::Less => 2,
            std::cmp::Ordering::Equal => 0,
        }
    }

    /// vt+0xF0 FUN_003EC7F0 (the HUD arrow, the cops' relocation): for a player of team `team` at `pos`, the nearest
    /// checkpoint (squared 3-D distance, strictly below FLT_MAX) whose record is not of its team; none without one.
    pub fn point(&self, team: i32, pos: Vec3, checkpoints: &[Vec3]) -> Option<Vec3> {
        let mut best = (f32::MAX, None);
        for (r, c) in self.records.iter().zip(checkpoints) {
            if r.team == team {
                continue;
            }
            let d = pos.distance_squared(*c);
            if d < best.0 {
                best = (d, Some(*c));
            }
        }
        best.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_and_teams() {
        assert_eq!(split(1), (0, 1));
        assert_eq!(split(2), (1, 1));
        assert_eq!(split(3), (2, 1));
        // One player with no wish: team 2 in modes 1 and 2; with seven AI racers mode 2 alternates from team 1.
        assert_eq!(player_teams(2, &[0]), vec![2]);
        assert_eq!(player_teams(1, &[0]), vec![2]);
        assert_eq!(player_teams(1, &[1]), vec![1]);
        assert_eq!(player_teams(2, &[1]), vec![1]);
        assert_eq!(player_teams(2, &[0, 0]), vec![2, 1]);
        assert_eq!(player_teams(0, &[2, 1]), vec![0, 0]);
        assert_eq!((0..7).map(|i| ai_team(2, i, 1, 7)).collect::<Vec<_>>(), vec![1, 2, 1, 2, 1, 2, 1]);
        assert_eq!((0..3).map(|i| ai_team(1, i, 1, 3)).collect::<Vec<_>>(), vec![2, 1, 1]);
        assert_eq!(ai_team(0, 3, 1, 7), 1);
    }

    fn racer(team: i32, x: f32) -> PaintRacer {
        PaintRacer { team, pos: Vec3::new(x, 0.0, 0.0) }
    }

    #[test]
    fn paint_blink_and_win() {
        // Five checkpoints at x = 0, 100, ..; 60 % → 3 records.
        let cps: Vec<Vec3> = (0..5).map(|k| Vec3::new(k as f32 * 100.0, 0.0, 0.0)).collect();
        let hit = |k: usize, p: Vec3, _wide: bool| cps[k].distance(p) < 10.0;
        let mut p = Paint::new(5, LIMIT, false, vec![2, 1], 1);
        assert_eq!(p.need, 3);
        let s = p.update(1.0, 0.1, &[racer(2, 0.0)], &[racer(1, 100.0)], &hit, false);
        assert_eq!(s.painted, vec![(1, 1, LOOK_RED), (0, 0, LOOK_BLUE)]);
        assert_eq!((p.team_scores, p.scores.clone()), ([3, 1, 1], vec![1, 1]));
        // The AI racer on checkpoint 0 cannot repaint it while it blinks; after 3 s it can.
        let s = p.update(2.0, 1.0, &[], &[racer(1, 0.0)], &hit, false);
        assert!(s.painted.is_empty());
        let s = p.update(5.0, 2.5, &[], &[racer(1, 0.0)], &hit, false);
        assert_eq!(s.shown, vec![0, 1]);
        assert_eq!(s.painted, vec![(0, 1, LOOK_RED)]);
        assert_eq!(p.team_scores, [3, 2, 0]);
        let s = p.update(6.0, 0.1, &[], &[racer(1, 200.0)], &hit, false);
        assert_eq!((s.over, p.over), (Some(1), true));
        assert_eq!(p.winner(), 1);
        assert_eq!(p.point(2, Vec3::new(390.0, 0.0, 0.0), &cps), Some(cps[4]));
    }

    #[test]
    fn the_time_out_ends_it() {
        let mut p = Paint::new(5, LIMIT, false, vec![2], 1);
        let s = p.update(1.0, 0.1, &[racer(2, 1000.0)], &[], &|_, _, _| false, true);
        assert_eq!(s.over, Some(0));
        assert_eq!(p.winner(), 0);
    }

    #[test]
    fn neutral_clears() {
        let mut p = Paint::new(2, LIMIT, true, vec![2, 1], 1);
        assert_eq!(p.paint(1.0, 0, 0, 2), LOOK_BLUE);
        assert_eq!(p.paint(5.0, 0, 1, 1), LOOK_NONE);
        assert_eq!((p.records[0].team, p.records[0].racer), (0, -1));
    }
}

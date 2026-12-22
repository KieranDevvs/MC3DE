//! Race progress (X-12, race.md "Checkpoint passing"): checkpoint hits, laps and the finish for the player.
//!
//! Each frame the race's update FUN_003F4AC0 runs the unordered test FUN_003F4310 for race types 4..6
//! (FUN_004B9F08) or the ordered test FUN_003F4180 for 7, 8, 9, 17, 18, 19, 21, 22 (FUN_004B9ED0, or 17 / 18);
//! other types test no checkpoints here. A hit (FUN_003DC4A0) calls the pass handler FUN_003F3DC8, and the last
//! checkpoint of a lap calls the lap handler (vtable +0x138, base FUN_003F3608).

use glam::Vec3;
use mc3_assets::race::Race;

/// Race type names in index order (race.md "Race types").
pub const RACE_TYPES: [&str; 23] = [
    "roam", "find_hook", "hookman_cruise", "follow", "cp_unordered", "cp_unordered_time_local", "cp_unordered_time_global",
    "cp_ordered", "cp_ordered_time_local", "cp_ordered_time_global", "capture_the_flag", "trial", "survival", "tag", "keepaway",
    "bomb_tag", "lose_the_cops", "destroy", "frenzy", "last_man_out", "paint", "autocross", "ordered_track",
];

/// A checkpoint's test values: position (+0x110), height c (+0x11C), radius b (+0x124) and a (+0x120), the range an AI
/// racer's chase of it ends in (FUN_00414430).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Checkpoint {
    pub position: Vec3,
    pub height: f32,
    pub radius: f32,
    pub range: f32,
}

/// FUN_003DC4A0(height, radius, …, checkpoint, car, wide, last, out): with d² the horizontal distance² (x, z)
/// (written to `out`), a hit is d² ≤ (radius + 0.9 + extra)² and −1 < car.y − checkpoint.y < height; extra = 4.5
/// when `wide` is set and the checkpoint is not the last (the race update passes `wide` = 0).
pub fn hit(cp: &Checkpoint, car: Vec3, wide: bool, last: bool) -> (bool, f32) {
    let d2 = (cp.position.x - car.x).powi(2) + (cp.position.z - car.z).powi(2);
    let extra = if wide && !last { 4.5 } else { 0.0 };
    let r = cp.radius + 0.9 + extra;
    let dy = car.y - cp.position.y;
    (d2 <= r * r && dy < cp.height && dy > -1.0, d2)
}

/// The race state's clock (DAT_00619DB8: state +4, timer +8, clock +0xC; update FUN_003ECB40, state enter
/// FUN_003ED980). 0 at "go", negative before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceClock {
    /// 2 pre-race, 3 countdown, 4 racing (the states the clock passes through here).
    pub state: u8,
    pub timer: f32,
    pub time: f32,
    /// +0x18: the pre-race length, +0x1C: the countdown length.
    pub pre_race: f32,
    pub countdown: f32,
    /// The session's race type (DAT_00619B10 +0x18), for the post-finish branches.
    pub race_type: usize,
    /// +0x10: this frame's step (FUN_003ECB40: dt, 0 while paused), which the HUD timer's flash adds.
    pub step: f32,
    /// +0x30: state 8 holds (its clock and timer count) until the tournament's results menu moves it to 9.
    pub hold: bool,
    /// +0x31: state 7's enter goes straight to 8 (no results screen; set by a tournament's race).
    pub skip_results: bool,
    /// State 2 waits on: the intro cutscene still plays (FUN_003DF5A8).
    pub scene_plays: bool,
    /// State 7's timer just ran out: race vt+0x100 runs again, which fills the results list anew (FUN_0035D208).
    pub results_due: bool,
}

impl RaceClock {
    /// State 2 enter (FUN_003EDB50): pre-race = max(`BeforeCountDownLength` (default 0.5), the pre-race camera's
    /// length (vtable +0xD8 FUN_003DF158: its animation's frames / 30, FUN_003F1A38), the intro cutscene's length
    /// (FUN_003DF628: its camera animation's frames / 30, FUN_00312000)), timer 0, clock = −(pre-race + countdown).
    pub fn new(race: &Race, camera_length: f32, cutscene_length: f32) -> RaceClock {
        let countdown = race.countdown.unwrap_or(3.0);
        let pre_race = race.before_countdown.unwrap_or(0.5).max(camera_length).max(cutscene_length);
        RaceClock { state: 2, timer: 0.0, time: -(pre_race + countdown), pre_race, countdown, step: 0.0, hold: false, skip_results: false, scene_plays: false, results_due: false, race_type: RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&race.race_type)).unwrap_or(0) }
    }

    /// FUN_003F4D10 with every local player finished: state 6 (the finish wait; its update counts timer / clock and
    /// moves on to the results after 3.1 s, FUN_003ECB40, `RaceClock::update`).
    pub fn finish(&mut self) {
        self.state = 6;
        self.timer = 0.0;
    }

    /// The pre-race skip's part here (FUN_003ED2A8): the timer goes to the pre-race's end.
    pub fn skip_pre_race(&mut self) {
        if self.state == 2 {
            self.timer = self.pre_race;
        }
    }

    /// One update with the step dt; true on the frame the race starts.
    pub fn update(&mut self, dt: f32) -> bool {
        self.step = dt;
        match self.state {
            // FUN_003ED320: timer += dt, clock = min(clock + dt, −countdown); timer ≥ pre-race → state 3.
            2 => {
                self.timer += dt;
                self.time = (self.time + dt).min(-self.countdown);
                if self.timer >= self.pre_race && !self.scene_plays {
                    // FUN_003EDD08: timer 0, clock = −countdown. With `AudioDelayCountdown` (+0x25) a countdown below
                    // the start speech's length less 1.2 s would give −(length − 1.2), but that length (audio event
                    // 0x0B → FUN_001BA140) is always 0, so the clock is −countdown for every race.
                    self.state = 3;
                    self.timer = 0.0;
                    self.time = -self.countdown;
                }
                false
            }
            // FUN_003ED650: clock += dt; crossing 0 → state 4.
            3 => {
                let before = self.time;
                self.timer += dt;
                self.time += dt;
                if before <= 0.0 && self.time > 0.0 {
                    self.state = 4;
                    self.timer = 0.0;
                    return true;
                }
                false
            }
            // State 6 (FUN_003ECB40 case 6): timer and clock += dt; at 3.1 s the race goes to state 10 when the session's
            // race type is below 3 (FUN_003ECB18), else to 7 (FUN_003EE598: the cars' input off and finish mode, then
            // race vtable +0x100). State 7: after 3.1 s only race types 1, 3 and 16 move on to 8 by themselves; the
            // others wait for the results screen's Accept, and the list is filled anew each time (`results_due`).
            6 => {
                self.time += dt;
                self.timer += dt;
                if 3.1 <= self.timer {
                    self.state = if self.race_type < 3 { 10 } else { 7 };
                    self.timer = 0.0;
                }
                false
            }
            7 => {
                self.time += dt;
                self.timer += dt;
                if 3.1 <= self.timer {
                    self.timer = 0.0;
                    if matches!(self.race_type, 1 | 3 | 16) {
                        self.state = 8;
                    } else {
                        self.results_due = true;
                    }
                }
                false
            }
            // State 8: on to 9 unless +0x30 holds it (a tournament's race), when clock and timer count. State 9's enter
            // (FUN_003EE668) is the caller's (`App::race_state_9`); its update counts timer and clock (FUN_003ED608).
            8 if self.hold => {
                self.time += dt;
                self.timer += dt;
                false
            }
            8 => {
                self.state = 9;
                self.timer = 0.0;
                false
            }
            9 => {
                self.time += dt;
                self.timer += dt;
                false
            }
            // State 4: clock += dt (FUN_003ECB40 case 4).
            _ => {
                self.time += dt;
                false
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A checkpoint was passed (index).
    Checkpoint(usize),
    /// A lap ended (its time); laps remain.
    Lap(f32),
    /// The last lap ended at this race time.
    Finished(f32),
    /// The racer's time ran out (FUN_003DE548): finished, not winning.
    TimeOut,
    /// A time bonus of `d` whole seconds (> 0) for a racer still racing (FUN_003F4B40's splash 8: `%i` for local
    /// timed races, `+%i` for global ones).
    TimeBonus { seconds: i32, global: bool },
}

/// A racer's ranking values (FUN_003DBD20): +0 finished, +1 (out of the race; its writer is not traced, GU-60),
/// +2 timed out, +0x0C finish time, +0x14 laps remaining, +0x38 distance remaining.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RankEntry {
    pub finished: bool,
    pub out: bool,
    pub timed_out: bool,
    pub finish_time: f32,
    pub laps_left: i32,
    pub remaining: f32,
}

impl RankEntry {
    pub fn of(p: &RaceProgress) -> RankEntry {
        RankEntry { finished: p.racer.finished.is_some(), out: false, timed_out: p.racer.timed_out, finish_time: p.racer.finished.unwrap_or(0.0), laps_left: p.racer.laps_left, remaining: p.remaining }
    }
}

/// A racer's record as the results screen (MenuResults, front-end screen 3) reads it: +0 finished, +1 out (busted),
/// +2 timed out, +0x0C the finish time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResultEntry {
    pub finished: bool,
    pub out: bool,
    pub timed_out: bool,
    pub time: f32,
}

/// FUN_0035CB18: two times are the same when their shown minutes, seconds and hundredths are.
pub fn same_shown_time(a: f32, b: f32) -> bool {
    (a / 60.0) as i32 == (b / 60.0) as i32 && a as i32 % 60 == b as i32 % 60 && (a * 100.0) as i32 % 100 == (b * 100.0) as i32 % 100
}

/// The results screen's order (FUN_0035D530 / FUN_0035D270, offline): every finished racer, in the racer list's
/// order, goes in before the first listed entry with a larger key that does not show the same time, else at the
/// end; the key is the finish time, 1e6 − it for a timed-out racer.
pub fn results_order(e: &[ResultEntry]) -> Vec<usize> {
    let key = |r: &ResultEntry| if r.timed_out { 1e6 - r.time } else { r.time };
    let mut order: Vec<usize> = Vec::new();
    for (i, r) in e.iter().enumerate().filter(|(_, r)| r.finished) {
        let k = key(r);
        let at = order.iter().position(|&j| !same_shown_time(k, key(&e[j])) && k < key(&e[j]));
        order.insert(at.unwrap_or(order.len()), i);
    }
    order
}

/// A results row's second column (FUN_0035D850): `hud_busted` for a racer out; a finished racer's time as
/// `%i:%02i:%02i` (minutes capped at 99:59:99), or with a time ≤ 1 or timed out `hud_eliminated` in Last Man Out
/// (session +0x46), else `hud_time_up`; `hud_incomplete` otherwise. Err is a string id, Ok the shown text.
pub fn result_value(r: &ResultEntry, last_man_out: bool) -> Result<String, &'static str> {
    if r.out {
        return Err("hud_busted");
    }
    if !r.finished {
        return Err("hud_incomplete");
    }
    let t = r.time;
    if t <= 1.0 || r.timed_out {
        return Err(if last_man_out { "hud_eliminated" } else { "hud_time_up" });
    }
    let (mut m, mut s, mut h) = ((t / 60.0) as i32, t as i32 % 60, (t * 100.0) as i32 % 100);
    if m > 99 {
        (m, s, h) = (99, 59, 99);
    }
    Ok(format!("{m}:{s:02}:{h:02}"))
}

/// FUN_001A4DC8's place of a racer: its time is the finish time, or 999999 when unfinished (or out, +1); the place
/// is the number of racers, itself included, whose time is not above its own.
pub fn finish_place(me: Option<f32>, others: &[Option<f32>]) -> usize {
    let t = |f: Option<f32>| f.unwrap_or(999999.0);
    let mine = t(me);
    1 + others.iter().filter(|&&o| t(o) <= mine).count()
}

/// FUN_003DBD20, the live place (racer +0x10) for the race types that are not team / score races (FUN_004B9F28:
/// 10..15, 18, 20 compare the score +0x40 instead, `rank_by_score`): every racer starts at 1 and for each pair (a
/// listed before b) the one behind gets +1. Behind: a racer out (+1) before anything else; then a timed-out racer
/// (two timed-out racers: b is behind when its time ≤ a's); then two finished racers by finish time (a behind only
/// when b's is smaller); then more laps remaining; then, with equal laps, the unfinished one; then the larger
/// distance remaining (a behind only when its distance is larger).
pub fn rank(r: &[RankEntry]) -> Vec<i32> {
    let mut place = vec![1; r.len()];
    for i in 0..r.len() {
        for j in i + 1..r.len() {
            let (a, b) = (&r[i], &r[j]);
            let a_behind = if a.out {
                true
            } else if b.out {
                false
            } else if a.timed_out {
                !(b.timed_out && b.finish_time <= a.finish_time)
            } else if b.timed_out {
                false
            } else if a.finished && b.finished {
                b.finish_time < a.finish_time
            } else if b.laps_left < a.laps_left {
                true
            } else if a.laps_left < b.laps_left {
                false
            } else if a.finished != b.finished {
                !a.finished
            } else {
                b.remaining < a.remaining
            };
            place[if a_behind { i } else { j }] += 1;
        }
    }
    place
}

/// FUN_003DBD20 for the team / score types (FUN_004B9F28): every racer starts at 1 and for each pair the one with the
/// strictly smaller score (racer +0x40) gets +1; equal scores change nothing.
pub fn rank_by_score(scores: &[i32]) -> Vec<i32> {
    let mut place = vec![1; scores.len()];
    for i in 0..scores.len() {
        for j in i + 1..scores.len() {
            if scores[i] < scores[j] {
                place[i] += 1;
            } else if scores[j] < scores[i] {
                place[j] += 1;
            }
        }
    }
    place
}

/// FUN_003F3DC8: a passed checkpoint that does not complete a lap plays HUD_WAYPOINT, but not in race types 21 and 22
/// (race +0x12D0).
pub fn checkpoint_sounds(events: &[Event], race_type: usize) -> bool {
    !matches!(race_type, 21 | 22)
        && events.iter().any(|e| matches!(e, Event::Checkpoint(_)))
        && !events.iter().any(|e| matches!(e, Event::Lap(_) | Event::Finished(_)))
}

/// FUN_004B9F28: the team / score race types, which rank by score.
pub fn ranks_by_score(race_type: usize) -> bool {
    matches!(race_type, 10..=15 | 18 | 20)
}

/// The race types whose AI racers get a lead from FUN_003DC158 (path +0x1C / +0x20, the rubber band): the checkpoint
/// classes' (FUN_003F32C0, reached from the vt+0x3C of 0x630770, 0x630B20, 0x630C68, 0x62FEA0, 0x6309D8 and 0x630628:
/// 4..9, 16..19, 21, 22) that are not FUN_004B9F28's. Elsewhere the path reset's zeros stay (FUN_003FA048).
pub fn has_leads(race_type: usize) -> bool {
    4 <= race_type && !ranks_by_score(race_type)
}

/// The player's racer record (race +0x98, 0xA4 bytes; FUN_003D1508 / FUN_003D1590 / FUN_003D15B0).
#[derive(Clone, Debug, PartialEq)]
pub struct Racer {
    /// +0x30: the checkpoint shown / tested next (None = 0xFFFF).
    pub next: Option<usize>,
    /// +0x34: horizontal distance² to it.
    pub next_d2: f32,
    /// +0x44: checkpoints passed this lap; +0x48: their bits.
    pub passed: usize,
    bits: u64,
    /// +0x14: laps remaining.
    pub laps_left: i32,
    /// +0x18 lap start, +0x20 last lap, +0x24 best lap (−1 = none), +0x2C last pass time.
    pub lap_start: f32,
    pub last_lap: f32,
    pub best_lap: f32,
    pub last_pass: f32,
    /// The player's trip meter distance (car +0x2C → +0x14, miles), set by the caller each frame: the lap handler
    /// reads it through FUN_00514528(slot).
    pub trip: f32,
    /// +0x1C: the trip distance at the lap start; +0x28: the best lap's distance (−1 = none; the autocross `rASP`).
    pub lap_start_trip: f32,
    pub best_lap_trip: f32,
    /// +0x0C: the finish time.
    pub finished: Option<f32>,
    /// +8: the time left in timed races (from `RaceStartTime`, FUN_003D1590).
    pub time_left: f32,
    /// +2: the time ran out.
    pub timed_out: bool,
    /// +4: set to 1 by every time bonus (0x3F4004) and cleared for each local player at the start of every race
    /// update (FUN_003F4AC0 → FUN_003DD108), so it is 1 for the frame of the bonus; counted here so a once-per-draw
    /// reader sees each one across the engine's physics sub-steps.
    pub bonuses: u32,
    /// +3 clear: eliminated (Last Man Out, FUN_003F8BA0; set by the racer init FUN_003D1508).
    pub eliminated: bool,
}

pub struct RaceProgress {
    pub race_type: usize,
    /// Race +0x690: the race runs the time left (FUN_003F3100: local or global types; frenzy's set-up FUN_003F7640:
    /// `RaceStartTime` > 0).
    pub timed: bool,
    /// Race +0x664: the laps.
    pub laps: i32,
    pub checkpoints: Vec<Checkpoint>,
    /// Each checkpoint's time value `d` (+0x00) and `RespawnAllowed` (+0x131, default 1).
    pub bonuses: Vec<f32>,
    pub respawn_allowed: Vec<bool>,
    /// Each checkpoint's `Type Different` (+0x130).
    pub different: Vec<bool>,
    pub racer: Racer,
    /// The AI opponents' tests pass the wide flag (race.md: e = 4.5 for non-last checkpoints); the player's do not.
    pub wide: bool,
    /// An AI racer's +0x100: its route respawns (FUN_004033A0 counts each change of the route's +0x160) since the last
    /// checkpoint it hit. Each lets it miss one more checkpoint.
    pub skips: usize,
    /// Its +0xFC: every respawn so far. An unordered race lets it take the finish with that many checkpoints missed.
    pub respawns: usize,
    /// FUN_003F5870's record fields: +0x3C the distance from the next checkpoint to the finish, +0x38 the distance
    /// remaining (+0x3C + √(+0x34)), and the next checkpoint they were computed for (−1 forces a recompute).
    pub to_finish: f32,
    pub remaining: f32,
    remaining_for: Option<Option<usize>>,
    /// Racer +0x5D when the race class sets it itself (frenzy's FUN_003F83C8); None for the base rule.
    pub won: Option<bool>,
    /// A career autocross's target (FUN_003F24C0, set each frame by `autocross::Autocross::career_target`): a lap that
    /// leaves the best lap at or below it, or showing the same time, is the last.
    pub last_lap_at: Option<f32>,
}

impl RaceProgress {
    /// The race +0x664 laps: `NumOfLaps`, default 1 (FUN_003D49D0; a non-zero front-end override DAT_00619D84 is put in
    /// `race.laps` at load, `--laps`). The racer starts with laps remaining = laps (FUN_003D1590) and next unset (FUN_003D1508).
    pub fn new(race: &Race) -> RaceProgress {
        let race_type = RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&race.race_type)).unwrap_or(0);
        let checkpoints = race
            .checkpoints
            .iter()
            .map(|c| Checkpoint { position: Vec3::new(c[0], c[1], c[2]), height: c[5], radius: c[4], range: c[3] })
            .collect();
        // Frenzy's set-up FUN_003F7640: laps 0x7FFFFFFF (endless) unless its +0x13EE (3 laps), which nothing sets.
        let laps = if race_type == 18 { i32::MAX } else { race.laps.unwrap_or(1) };
        let timed = if race_type == 18 { 0.0 < race.start_time } else { matches!(race_type, 5 | 6 | 8 | 9 | 17) };
        RaceProgress {
            race_type,
            timed,
            laps,
            checkpoints,
            bonuses: race.checkpoints.iter().map(|c| c[6]).collect(),
            respawn_allowed: race.checkpoint_respawn.clone(),
            different: race.checkpoint_different.clone(),
            racer: Racer {
                next: None,
                next_d2: 0.0,
                passed: 0,
                bits: 0,
                laps_left: laps,
                lap_start: 0.0,
                last_lap: -1.0,
                best_lap: -1.0,
                last_pass: 0.0,
                trip: 0.0,
                lap_start_trip: 0.0,
                best_lap_trip: -1.0,
                finished: None,
                time_left: race.start_time,
                timed_out: false,
                bonuses: 0,
                eliminated: false,
            },
            wide: false,
            skips: 0,
            respawns: 0,
            to_finish: 0.0,
            remaining: -1.0,
            remaining_for: None,
            won: None,
            last_lap_at: None,
        }
    }

    /// The racer's passed-checkpoint bits (+0x48).
    pub fn passed_bits(&self) -> u64 {
        self.racer.bits
    }

    /// Tag's per-player marker calls on checkpoint 0 (the meeting point): FUN_003CEF10 (`open`, when racer +0x48 bit 0
    /// is set: the bit cleared, +0x44 − 1, +0x30 = 0) and FUN_003CEFD8 (not `open`, when the bit is clear: the bit
    /// set, +0x44 + 1, +0x30 = −1). Returns whether anything changed.
    pub fn set_meeting(&mut self, open: bool) -> bool {
        let set = self.racer.bits & 1 != 0;
        if open == !set {
            return false;
        }
        if open {
            self.racer.bits &= !1;
            self.racer.passed = self.racer.passed.saturating_sub(1);
            self.racer.next = Some(0);
        } else {
            self.racer.bits |= 1;
            self.racer.passed += 1;
            self.racer.next = None;
        }
        true
    }

    pub fn ordered(&self) -> bool {
        matches!(self.race_type, 7 | 8 | 9 | 17 | 18 | 19 | 21 | 22)
    }

    pub fn unordered(&self) -> bool {
        (4..=6).contains(&self.race_type)
    }

    /// FUN_003F33D0: "local" timed races (5, 8): a checkpoint sets the time left to its `d`.
    pub fn time_local(&self) -> bool {
        matches!(self.race_type, 5 | 8)
    }

    /// Race vtable +0x134 FUN_003F33F8: "global" timed races (6, 9, 17), and frenzy's FUN_003F78A8 (1): a checkpoint
    /// adds its `d`.
    pub fn time_global(&self) -> bool {
        matches!(self.race_type, 6 | 9 | 17 | 18)
    }

    /// The base won test FUN_003F3440 (race vtable +0x140 of the checkpoint classes 0x630770, destroy 0x62FEA0 and
    /// lose-the-cops 0x630C68), run by the lap handler FUN_003F3608 as the racer finishes. Per racer slot (+0x98,
    /// 0xA4 each): +3 (set to 1 by the racer init FUN_003D1508 and not written again) must be set; +0x5D already
    /// set wins; +1 (out of the race) loses; a timed race (FUN_003F33D0 / vt+0x134) needs time left +8 ≠ 0; no
    /// other local player (DAT_0061B1E0 +0x28) may have won; and on one machine (FUN_004B7218 = 0) race +0x12C4
    /// must be 0: the opponents' lap handler FUN_003F3878 counts each opponent that finishes there. Lose-the-cops
    /// (type 16) returns +0x5D as it stands. One player: won when no opponent finished first.
    pub fn base_won(&self, opponents_finished: usize) -> bool {
        if self.racer.eliminated {
            return false;
        }
        if (self.time_local() || self.time_global()) && self.racer.time_left == 0.0 {
            return false;
        }
        opponents_finished == 0
    }

    /// FUN_003F8BA0's racer record: +3 = 0, finished (+0 = 1) and timed out (+2 = 1) at the race clock (+0x0C).
    pub fn eliminate(&mut self, time: f32) {
        self.racer.eliminated = true;
        self.racer.timed_out = true;
        self.racer.finished = Some(time);
        self.won = Some(false);
    }

    /// A race class's own finish (frenzy's FUN_003F7FC0 → vt+0x6C FUN_003F8118): finished at `time`, `won` its
    /// won flag (+0x5D), not timed out.
    pub fn finish_now(&mut self, time: f32, won: bool) -> Event {
        self.racer.finished = Some(time);
        self.won = Some(won);
        Event::Finished(time)
    }

    /// FUN_003DE380, after the race update each frame while the race state is 4 or 5 and the race is timed (race
    /// +0x690, FUN_003F3100: local or global): time left −= dt; at 0 an unfinished racer times out (race vtable
    /// +0x12C FUN_003DE548: +2 = 1, not winning, time 0, finished through vtable +0x6C), a finished one keeps 0. The
    /// event 0xD at every 5 s boundary (the countdown voice) does nothing: FUN_001A4C18 has no case for it.
    /// FUN_003F5870 (race vtable slot, per racer): the distance left to the finish. Recomputed when the next
    /// checkpoint changed or the value is negative: ordered races sum the checkpoint legs from the next one to the
    /// last (FUN_003F5AA8, x / z); unordered races FUN_003F5B58 (`unordered_tour`); others 0; plus
    /// max(laps left − 1, 0) · the lap length (race +0x12CC, `lap_length`). A finished racer with a next checkpoint
    /// reads 0. Then remaining = that + √(distance² to the next).
    /// FUN_003F5B58, the unordered races' distance: the checkpoints not passed (bits +0x48; the second set +0x50 is
    /// written only in network play, FUN_003F3CD0) among 0..=n−2 (0..=n−1 when the next is the last). None → 0; one,
    /// when it is the last → 0. From the next checkpoint (taken out of the list) a greedy tour: n−1 times the nearest
    /// remaining one by x / z distance² (strictly below, from FLT_MAX), summing the x / z leg lengths; then, unless
    /// the next is the last, the leg from the tour's last point to the last checkpoint.
    pub fn unordered_tour(&self) -> f32 {
        match self.racer.next {
            Some(next) => tour(&self.checkpoints, next, self.racer.bits),
            None => 0.0,
        }
    }

    /// The lap length (race +0x12CC), set by the checkpoint class's set-up FUN_003F3220 (which every class built on
    /// it calls) for a fresh racer at checkpoint 0 (FUN_003D1690 / FUN_003D1720, next = 0): FUN_004B9ED0's types
    /// (7, 8, 9, 19, 21, 22) the ordered leg sum FUN_003F5AA8 from checkpoint 0 to the last; FUN_004B9F08's (4..6) the
    /// unordered tour FUN_003F5B58 with nothing passed; others 0.
    pub fn lap_length(&self) -> f32 {
        let c = &self.checkpoints;
        let leg = |a: Vec3, b: Vec3| ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt();
        if matches!(self.race_type, 7 | 8 | 9 | 19 | 21 | 22) {
            c.windows(2).map(|w| leg(w[0].position, w[1].position)).sum()
        } else if self.unordered() && !c.is_empty() {
            tour(c, 0, 0)
        } else {
            0.0
        }
    }

    pub fn update_remaining(&mut self, lap_length: f32) -> f32 {
        if self.racer.finished.is_some() && self.racer.next.is_some() {
            self.to_finish = 0.0;
            self.remaining = 0.0;
            return 0.0;
        }
        if self.remaining_for != Some(self.racer.next) || self.remaining < 0.0 {
            let base = if self.unordered() {
                self.unordered_tour()
            } else if self.ordered() {
                let n = self.checkpoints.len();
                let from = self.racer.next.unwrap_or(n);
                (from..n.saturating_sub(1))
                    .map(|k| {
                        let (a, b) = (self.checkpoints[k].position, self.checkpoints[k + 1].position);
                        ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt()
                    })
                    .sum()
            } else {
                0.0
            };
            self.to_finish = base + (self.racer.laps_left - 1).max(0) as f32 * lap_length;
            self.remaining_for = Some(self.racer.next);
        }
        self.remaining = self.to_finish + self.racer.next_d2.max(0.0).sqrt();
        self.remaining
    }

    pub fn tick_time(&mut self, state: u8, dt: f32, time: f32) -> Option<Event> {
        if !self.timed || !(state == 4 || state == 5) {
            return None;
        }
        let r = &mut self.racer;
        r.time_left -= dt;
        if r.finished.is_some() {
            r.time_left = 0.0;
            return None;
        }
        if r.time_left <= 0.0 {
            r.timed_out = true;
            r.time_left = 0.0;
            r.finished = Some(time);
            return Some(Event::TimeOut);
        }
        None
    }

    /// FUN_003F4AC0's checkpoint part for the player's car position (the matrix position, FUN_0051B808) at race time
    /// `time` (DAT_00619DB8 +0xC).
    pub fn update(&mut self, time: f32, car: Vec3) -> Vec<Event> {
        let mut events = Vec::new();
        let n = self.checkpoints.len();
        if self.racer.finished.is_some() {
            return events;
        }
        if self.ordered() {
            if self.wide {
                self.opponent_ordered(time, car, &mut events);
            } else if let Some(k) = self.racer.next.filter(|&k| k < 64 && n > 0) {
                // FUN_003F4180: the next checkpoint (< 64) when not yet passed and hit.
                if self.racer.bits & (1 << k) == 0 && hit(&self.checkpoints[k], car, self.wide, k == n - 1).0 {
                    self.pass(time, k, &mut events);
                }
            }
            // FUN_003F49A0: next = passed count (unset once all are passed).
            if self.racer.finished.is_none() {
                if self.racer.passed < n {
                    let c = &self.checkpoints[self.racer.passed];
                    self.racer.next = Some(self.racer.passed);
                    self.racer.next_d2 = (c.position.x - car.x).powi(2) + (c.position.z - car.z).powi(2);
                } else {
                    self.racer.next = None;
                    self.racer.next_d2 = 0.0;
                }
            }
        } else if self.unordered() && self.wide && n > 0 {
            self.opponent_unordered(time, car, &mut events);
        } else if self.unordered() && n > 0 {
            // FUN_003F4310: all but the last until n − 1 are passed, then only the last; the nearest untested one
            // becomes `next` (FUN_003F4A38).
            let (lo, mut hi) = if self.racer.passed == n - 1 { (n - 1, n - 1) } else { (0, n - 2) };
            let (mut best, mut nearest) = (f32::MAX, None);
            let mut k = lo;
            while k <= hi {
                if self.racer.bits & (1 << k) == 0 {
                    let (h, d2) = hit(&self.checkpoints[k], car, self.wide, k == n - 1);
                    if h {
                        self.pass(time, k, &mut events);
                        if self.racer.finished.is_some() {
                            return events;
                        }
                        if self.racer.passed == n - 1 && hi + 2 == n {
                            hi += 1;
                        }
                    } else if d2 < best {
                        best = d2;
                        nearest = Some(k);
                    }
                }
                k += 1;
            }
            self.racer.next = nearest;
            self.racer.next_d2 = nearest.map_or(0.0, |k| {
                let c = &self.checkpoints[k];
                (c.position.x - car.x).powi(2) + (c.position.z - car.z).powi(2)
            });
        }
        events
    }

    /// FUN_003F4590's loop over the checkpoints: an AI racer hits any one not passed yet that is at most `skips` past
    /// its next (FUN_003F39A0 ≤ +0x100 + 1); those between count as passed too (FUN_003F3A40), and `skips` is used up.
    fn opponent_ordered(&mut self, time: f32, car: Vec3, events: &mut Vec<Event>) {
        let n = self.checkpoints.len();
        for k in 0..n {
            let next = self.racer.passed;
            if self.racer.bits & (1 << k) != 0 || k < next || self.skips < k - next || !hit(&self.checkpoints[k], car, true, k == n - 1).0 {
                continue;
            }
            for j in next..=k {
                self.pass(time, j, events);
            }
            self.skips = 0;
            if self.racer.finished.is_some() {
                return;
            }
        }
    }

    /// FUN_003F47D8 for an AI racer: every checkpoint not passed yet, the last one only when at most `respawns` others
    /// are missing (FUN_003F3B28), which then count as passed too (FUN_003F3B70).
    fn opponent_unordered(&mut self, time: f32, car: Vec3, events: &mut Vec<Event>) {
        let n = self.checkpoints.len();
        let open = n - self.racer.passed <= self.respawns + 1;
        let (mut best, mut nearest) = (f32::MAX, None);
        for k in 0..if open { n } else { n - 1 } {
            if self.racer.bits & (1 << k) != 0 {
                continue;
            }
            let (h, d2) = hit(&self.checkpoints[k], car, true, k == n - 1);
            if h {
                for j in if k == n - 1 { 0 } else { k }..=k {
                    self.pass(time, j, events);
                }
                if self.racer.finished.is_some() {
                    return;
                }
            } else if d2 < best {
                (best, nearest) = (d2, Some(k));
            }
        }
        self.racer.next = nearest;
        self.racer.next_d2 = nearest.map_or(0.0, |_| best);
    }

    /// FUN_003F3DC8: mark the checkpoint, count it, and end the lap when all are passed.
    fn pass(&mut self, time: f32, k: usize, events: &mut Vec<Event>) {
        if self.racer.bits & (1 << k) != 0 {
            return;
        }
        self.racer.last_pass = time;
        self.racer.bits |= 1 << k;
        self.racer.passed += 1;
        events.push(Event::Checkpoint(k));
        if self.racer.passed == self.checkpoints.len() {
            self.lap(time, events);
        }
        // The time bonus (FUN_003F3DC8 → FUN_003F4B40), for a racer that has not finished.
        if self.racer.finished.is_none() {
            let d = self.bonuses.get(k).copied().unwrap_or(0.0);
            if self.time_local() {
                self.racer.time_left = d;
                self.racer.bonuses += 1;
            } else if self.time_global() {
                self.racer.time_left += d;
                self.racer.bonuses += 1;
            }
            if (self.time_local() || self.time_global()) && 0 < d as i32 {
                events.push(Event::TimeBonus { seconds: d as i32, global: self.time_global() });
            }
        }
    }

    /// FUN_003F3608 (the base lap handler): lap time = time − lap start, laps remaining − 1, best lap kept; with laps
    /// left the lap progress resets (FUN_003D15B0: next 0, counts and bits cleared), otherwise the racer finishes
    /// (+0x0C = time). A new best lap also keeps its trip distance (+0x28 = trip − +0x1C), and +0x1C takes the trip.
    fn lap(&mut self, time: f32, events: &mut Vec<Event>) {
        let r = &mut self.racer;
        if r.laps_left < 1 {
            return;
        }
        let lap = time - r.lap_start;
        r.last_lap = lap;
        let best = if r.best_lap < 0.0 { lap } else { lap.min(r.best_lap) };
        if self.last_lap_at.is_some_and(|t| best <= t || crate::autocross::same_shown(best, t)) {
            self.laps -= r.laps_left - 1;
            r.laps_left = 1;
        }
        r.laps_left -= 1;
        r.lap_start = time;
        if lap < r.best_lap || r.best_lap < 0.0 {
            r.best_lap = lap;
            r.best_lap_trip = r.trip - r.lap_start_trip;
        }
        r.lap_start_trip = r.trip;
        if r.laps_left != 0 {
            r.next = Some(0);
            r.passed = 0;
            r.bits = 0;
            events.push(Event::Lap(lap));
        } else {
            r.finished = Some(time);
            events.push(Event::Finished(time));
        }
    }
}

/// FUN_003F5B58's tour from checkpoint `next` with the passed `bits` (see `RaceProgress::unordered_tour`).
fn tour(checkpoints: &[Checkpoint], next: usize, bits: u64) -> f32 {
    let count = checkpoints.len();
    if count == 0 {
        return 0.0;
    }
    let last = count - 1;
    let next_is_last = next == last;
    let upto = if next_is_last { last as isize } else { last as isize - 1 };
    let mut list: Vec<usize> = (0..=upto.max(-1)).filter_map(|k| usize::try_from(k).ok()).filter(|&k| bits & (1 << k) == 0).collect();
    let n = list.len();
    if n == 0 || (n == 1 && next_is_last) {
        return 0.0;
    }
    let at = |k: usize| checkpoints[k].position;
    let mut path = vec![at(next)];
    if let Some(i) = list.iter().position(|&k| k == next) {
        list.swap_remove(i);
    }
    for _ in 0..n - 1 {
        let from = *path.last().expect("path starts with the next checkpoint");
        let mut best = f32::MAX;
        let mut pick = None;
        for (i, &k) in list.iter().enumerate() {
            let p = at(k);
            let d = (from.x - p.x).powi(2) + (from.z - p.z).powi(2);
            if d < best {
                best = d;
                pick = Some(i);
            }
        }
        let Some(i) = pick else { break };
        path.push(at(list.swap_remove(i)));
    }
    let leg = |a: Vec3, b: Vec3| ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt();
    let mut total: f32 = path.windows(2).map(|w| leg(w[0], w[1])).sum();
    if !next_is_last {
        total += leg(path[n - 1], at(last));
    }
    total
}


/// FUN_004CD2B0's session opponent mask (+0x3D4) for `(count, opponent_count)`: all ones with the bits from the
/// descriptor's count up to the race record's `OpponentCount` cleared; the `.rac` parser FUN_003D6E88 keeps an
/// `Opponent` block only when its bit is set. None (no arcade set-up) keeps every block.
pub fn opponent_mask(opponents: Option<(i32, i32)>) -> u32 {
    let Some((count, total)) = opponents else { return u32::MAX };
    (count.max(0)..total.min(32)).fold(u32::MAX, |m, i| m & !(1 << i))
}

/// FUN_00578818, the game's name hash: each character (A..Z lowered, `\` read as `/`, as a signed byte) is added and
/// the sum multiplied by 0x401 then xored with itself >> 6; a leading `"` makes the hash stop at the next one.
/// Finally h · 9, xored with itself >> 11, times 0x8001.
pub fn name_hash(s: &str) -> i32 {
    let b = s.as_bytes();
    let quoted = b.first() == Some(&b'"');
    let mut h: u32 = 0;
    for &c in b.iter().skip(quoted as usize).take_while(|&&c| !(quoted && c == b'"')) {
        let c = if c.is_ascii_uppercase() { c + 0x20 } else if c == b'\\' { b'/' } else { c };
        h = h.wrapping_add(c as i8 as i32 as u32).wrapping_mul(0x401);
        h ^= h >> 6;
    }
    let t = h.wrapping_add(h << 3);
    (t ^ (t >> 11)).wrapping_mul(0x8001) as i32
}

/// FUN_003DD2D0 (offline, after the race's racers are set up): an AI racer without a name takes the string
/// `Opponent_%02d` (in Tokyo, session +0 = 3: `OpponentTokyo_%02d` below 30, else `Opponent_%02d` of k − 30) for k =
/// `seed` % 61 (C remainder) and, while an earlier racer (the local players, then the opponents before it) has
/// that text, k = (k + 1) % 61. `seed`: the car's index in the vehicle table (FUN_004AF820 → FUN_004B2A90, −1 when
/// absent), or the hash of the set-up slot's name (FUN_004BE8D0) when it has one.
/// A local player's racer name (FUN_003D1388, at GO before the opponents are named): the first player of a
/// one-player session with a profile (DAT_006E0680 set) takes the nickname (DAT_006E088C), every other one `Player`
/// formatted `%s %d` with its number (index + 1).
pub fn local_player_name(strings: &crate::strings::Strings, index: usize, players: usize, nickname: Option<&str>) -> String {
    match nickname {
        Some(n) if index == 0 && players == 1 => n.to_owned(),
        _ => format!("{} {}", strings.get("Player"), index + 1),
    }
}

pub fn opponent_name(strings: &crate::strings::Strings, seed: i32, tokyo: bool, taken: &[String]) -> String {
    let mut k = seed % 61;
    loop {
        let key = if tokyo && k < 30 {
            format!("OpponentTokyo_{k:02}")
        } else if tokyo {
            format!("Opponent_{:02}", k - 30)
        } else {
            format!("Opponent_{k:02}")
        };
        let text = strings.get(&key);
        if !taken.iter().any(|t| t == text) {
            return text.to_owned();
        }
        k = (k + 1) % 61;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checkpoint_sounds_unless_it_ends_a_lap() {
        let passed = [Event::Checkpoint(3)];
        assert!(checkpoint_sounds(&passed, 4));
        assert!(!checkpoint_sounds(&passed, 21) && !checkpoint_sounds(&passed, 22));
        assert!(!checkpoint_sounds(&[Event::Checkpoint(0), Event::Lap(60.0)], 4));
        assert!(!checkpoint_sounds(&[Event::Checkpoint(0), Event::Finished(60.0)], 4));
        assert!(!checkpoint_sounds(&[Event::TimeOut], 4));
    }

    #[test]
    fn name_hash_matches_the_game() {
        assert_eq!(name_hash(""), 0);
        assert_eq!(name_hash("ABC"), name_hash("abc"));
        assert_eq!(name_hash("a\\b"), name_hash("a/b"));
        assert_eq!(name_hash("\"ab\"cd"), name_hash("ab"));
        let mut h: u32 = (b'a' as u32).wrapping_mul(1025);
        h ^= h >> 6;
        let t = h.wrapping_mul(9);
        assert_eq!(name_hash("a"), (t ^ (t >> 11)).wrapping_mul(32769) as i32);
    }

    #[test]
    fn opponent_names_skip_the_taken_ones() {
        let s = crate::strings::Strings::default();
        // Without tables the key is the text: 63 % 61 = 2, then 3 when 2 is taken; a negative seed stays negative.
        assert_eq!(opponent_name(&s, 63, false, &[]), "Opponent_02");
        assert_eq!(opponent_name(&s, 2, false, &["Opponent_02".into()]), "Opponent_03");
        assert_eq!(opponent_name(&s, -1, false, &[]), "Opponent_-1");
        assert_eq!(opponent_name(&s, 31, true, &[]), "Opponent_01");
        assert_eq!(opponent_name(&s, 29, true, &[]), "OpponentTokyo_29");
    }

    #[test]
    fn results_list_order_and_values() {
        let f = |time: f32| ResultEntry { finished: true, time, ..Default::default() };
        let e = [f(90.5), ResultEntry::default(), f(80.0), f(90.504), ResultEntry { timed_out: true, ..f(30.0) }];
        // 90.504 shows as 90.50, the same as the first: it goes after it; the timed-out racer's key is 1e6 − 30.
        assert_eq!(results_order(&e), vec![2, 0, 3, 4]);
        assert_eq!(result_value(&e[0], false), Ok("1:30:50".into()));
        assert_eq!(result_value(&e[1], false), Err("hud_incomplete"));
        assert_eq!(result_value(&e[4], false), Err("hud_time_up"));
        assert_eq!(result_value(&e[4], true), Err("hud_eliminated"));
        assert_eq!(result_value(&f(0.5), false), Err("hud_time_up"));
        assert_eq!(result_value(&f(7000.0), false), Ok("99:59:99".into()));
        assert_eq!(result_value(&ResultEntry { out: true, ..f(50.0) }, false), Err("hud_busted"));
    }

    #[test]
    fn local_player_names() {
        let s = crate::strings::Strings::default();
        assert_eq!(local_player_name(&s, 0, 1, Some("KD")), "KD");
        assert_eq!(local_player_name(&s, 0, 1, None), "Player 1");
        assert_eq!(local_player_name(&s, 0, 2, Some("KD")), "Player 1");
        assert_eq!(local_player_name(&s, 1, 2, Some("KD")), "Player 2");
    }

    #[test]
    fn arcade_opponent_mask() {
        assert_eq!(opponent_mask(None), u32::MAX);
        // Two of five: blocks 2..5 cleared, later blocks (the record's non-competitors and cops) kept.
        assert_eq!(opponent_mask(Some((2, 5))) & 0xFF, 0b1110_0011);
        assert_eq!(opponent_mask(Some((5, 5))), u32::MAX);
        assert_eq!(opponent_mask(Some((0, 3))) & 0xF, 0b1000);
    }

    fn race(kind: &str, laps: i32, cps: &[[f32; 3]]) -> Race {
        Race {
            race_type: kind.into(),
            laps: Some(laps),
            checkpoints: cps.iter().map(|p| [p[0], p[1], p[2], 7.0, 10.0, 500.0, 0.0]).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn unordered_distance_is_a_greedy_tour_to_the_last() {
        // Checkpoints 0..2 unordered, 3 the last; next = 1 at (10, 0).
        let mut p = RaceProgress::new(&race("cp_unordered", 1, &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [30.0, 0.0, 0.0], [30.0, 0.0, 40.0]]));
        p.racer.next = Some(1);
        // From 1: nearest 0 (10), then 2 (30), then to the last (40).
        assert_eq!(p.unordered_tour(), 80.0);
        p.racer.bits = 0b001;
        // 0 passed: 1 → 2 (20), then 40.
        assert_eq!(p.unordered_tour(), 60.0);
        p.racer.bits = 0b111;
        p.racer.next = Some(3);
        assert_eq!(p.unordered_tour(), 0.0);
    }

    #[test]
    fn score_races_rank_by_strictly_larger_score() {
        assert_eq!(rank_by_score(&[5, 0, 0]), [1, 2, 2]);
        assert_eq!(rank_by_score(&[0, 0, 3]), [2, 2, 1]);
    }

    #[test]
    fn base_won_needs_no_opponent_finished_and_time_left() {
        let mut p = RaceProgress::new(&race("cp_unordered", 1, &[[100.0, 0.0, 0.0]]));
        p.race_type = 4;
        assert!(p.base_won(0));
        assert!(!p.base_won(1));
        p.race_type = 5;
        p.racer.time_left = 0.0;
        assert!(!p.base_won(0));
        p.racer.time_left = 3.0;
        assert!(p.base_won(0));
    }

    #[test]
    fn timed_races_add_bonuses_and_time_out() {
        let mut r = race("cp_ordered_time_global", 1, &[[100.0, 0.0, 0.0], [0.0, 0.0, 100.0]]);
        r.start_time = 10.0;
        r.checkpoints[0][6] = 5.0;
        let mut p = RaceProgress::new(&r);
        assert!(p.time_global());
        p.update(0.0, Vec3::ZERO);
        p.update(1.0, Vec3::new(100.0, 0.0, 0.0));
        assert_eq!(p.racer.time_left, 15.0);
        // Not counted down before "go" (state 3).
        assert_eq!(p.tick_time(3, 1.0, 1.0), None);
        let mut out = None;
        for k in 0..20 {
            out = out.or(p.tick_time(4, 1.0, k as f32));
        }
        assert_eq!(out, Some(Event::TimeOut));
        assert!(p.racer.timed_out && p.racer.finished.is_some());
        let mut l = race("cp_ordered_time_local", 1, &[[100.0, 0.0, 0.0], [0.0, 0.0, 100.0]]);
        l.start_time = 10.0;
        l.checkpoints[0][6] = 4.0;
        let mut p = RaceProgress::new(&l);
        p.update(0.0, Vec3::ZERO);
        p.update(1.0, Vec3::new(100.0, 0.0, 0.0));
        assert_eq!(p.racer.time_left, 4.0);
    }

    #[test]
    fn clock_runs_pre_race_countdown_then_race() {
        // A load without a race name keeps the lengths of the race before (`empty_roam`).
        let kept = RaceClock::new(&crate::empty_roam((0.5, 0.8, true)), 0.0, 0.0);
        assert_eq!((kept.race_type, kept.pre_race, kept.countdown, kept.time), (0, 0.5, 0.8, -1.3));
        let r = Race { before_countdown: Some(0.5), countdown: Some(3.0), ..Default::default() };
        let mut c = RaceClock::new(&r, 0.0, 0.0);
        assert_eq!(c.time, -3.5);
        let mut go = None;
        for f in 1..=400 {
            if c.update(1.0 / 60.0) {
                go = Some(f);
            }
        }
        // 0.5 s pre-race (30 frames), then 3 s of countdown from −3: go on the 181st countdown frame.
        assert_eq!(go, Some(30 + 181));
        assert_eq!(c.state, 4);
        // A longer intro cutscene stretches the pre-race.
        assert_eq!(RaceClock::new(&r, 0.0, 15.5).pre_race, 15.5);
        assert_eq!(RaceClock::new(&r, 1.0, 0.0).pre_race, 1.0);
    }

    #[test]
    fn follow_races_run_on_from_the_finish_to_state_9() {
        let mut c = RaceClock::new(&Race { race_type: "follow".into(), ..Default::default() }, 0.0, 0.0);
        c.finish();
        let mut seen = Vec::new();
        for _ in 0..500 {
            c.update(1.0 / 60.0);
            if seen.last() != Some(&c.state) {
                seen.push(c.state);
            }
        }
        // 6 for 3.1 s, 7 for 3.1 s, then 8 → 9 at once (the caller's enter moves 9 on to 10).
        assert_eq!(seen, vec![6, 7, 8, 9]);
    }

    #[test]
    fn the_results_list_is_due_again_every_3_1_seconds() {
        let mut c = RaceClock::new(&Race { race_type: "ordered".into(), ..Default::default() }, 0.0, 0.0);
        c.race_type = 4;
        c.state = 7;
        let mut due = 0;
        for _ in 0..600 {
            c.update(1.0 / 60.0);
            due += std::mem::take(&mut c.results_due) as i32;
        }
        assert_eq!((c.state, due), (7, 3));
    }

    #[test]
    fn a_held_state_8_waits_with_its_clock_running() {
        let mut c = RaceClock::new(&Race { race_type: "follow".into(), ..Default::default() }, 0.0, 0.0);
        c.state = 8;
        c.hold = true;
        let t = c.time;
        for _ in 0..60 {
            c.update(1.0 / 60.0);
        }
        assert_eq!(c.state, 8);
        assert!((c.time - t - 1.0).abs() < 1e-3 && (c.timer - 1.0).abs() < 1e-3);
        c.hold = false;
        c.update(1.0 / 60.0);
        assert_eq!(c.state, 9);
    }

    #[test]
    fn hit_uses_radius_plus_0_9_and_the_height_band() {
        let cp = Checkpoint { position: Vec3::ZERO, height: 5.0, radius: 10.0, range: 7.5 };
        assert!(hit(&cp, Vec3::new(10.9, 0.0, 0.0), false, false).0);
        assert!(!hit(&cp, Vec3::new(10.91, 0.0, 0.0), false, false).0);
        assert!(hit(&cp, Vec3::new(15.0, 0.0, 0.0), true, false).0);
        assert!(!hit(&cp, Vec3::new(15.0, 0.0, 0.0), true, true).0);
        assert!(!hit(&cp, Vec3::new(0.0, -1.0, 0.0), false, false).0);
        assert!(!hit(&cp, Vec3::new(0.0, 5.0, 0.0), false, false).0);
    }

    #[test]
    fn rank_orders_by_laps_then_distance() {
        let e = |laps_left, remaining| RankEntry { laps_left, remaining, ..Default::default() };
        // Fewer laps left leads; equal laps by distance remaining.
        assert_eq!(rank(&[e(2, 100.0), e(1, 900.0), e(2, 50.0)]), vec![3, 1, 2]);
        // A finished racer is ahead of an unfinished one on the same laps; two finished by time.
        let f = |t| RankEntry { finished: true, finish_time: t, ..Default::default() };
        assert_eq!(finish_place(Some(10.0), &[Some(11.0), None]), 1);
        assert_eq!(finish_place(Some(10.0), &[Some(10.0)]), 2);
        assert_eq!(finish_place(None, &[]), 1);
        assert_eq!(finish_place(None, &[None]), 2);
        assert_eq!(rank(&[e(0, 10.0), f(70.0), f(60.0)]), vec![3, 2, 1]);
        // A timed-out racer is behind everyone not timed out.
        let t = RankEntry { timed_out: true, laps_left: 0, ..Default::default() };
        assert_eq!(rank(&[t, e(3, 999.0)]), vec![2, 1]);
    }

    #[test]
    fn ordered_race_counts_laps() {
        let mut p = RaceProgress::new(&race("cp_ordered", 2, &[[100.0, 0.0, 0.0], [0.0, 0.0, 100.0]]));
        assert!(p.ordered());
        let a = Vec3::new(100.0, 0.0, 0.0);
        let b = Vec3::new(0.0, 0.0, 100.0);
        // The first update only sets `next` (0xFFFF before).
        assert!(p.update(0.0, a).is_empty());
        assert_eq!(p.update(1.0, a), vec![Event::Checkpoint(0)]);
        // Out of order: checkpoint 1 only once 0 is passed.
        assert_eq!(p.update(2.0, b), vec![Event::Checkpoint(1), Event::Lap(2.0)]);
        assert_eq!(p.racer.laps_left, 1);
        p.update(3.0, a);
        assert_eq!(p.update(5.0, b), vec![Event::Checkpoint(1), Event::Finished(5.0)]);
        assert_eq!(p.racer.best_lap, 2.0);
        assert_eq!(p.racer.last_lap, 3.0);
    }

    #[test]
    fn a_career_autocross_lap_under_the_target_is_the_last() {
        let (a, b) = (Vec3::new(100.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 100.0));
        let run = |target| {
            let mut p = RaceProgress::new(&race("cp_ordered", 3, &[[100.0, 0.0, 0.0], [0.0, 0.0, 100.0]]));
            p.last_lap_at = target;
            p.update(0.0, a);
            p.update(1.0, a);
            (p.update(2.0, b).pop(), p.racer.laps_left)
        };
        assert_eq!(run(None), (Some(Event::Lap(2.0)), 2));
        assert_eq!(run(Some(1.5)), (Some(Event::Lap(2.0)), 2));
        assert_eq!(run(Some(2.5)), (Some(Event::Finished(2.0)), 0));
        // The same shown time will do.
        assert_eq!(run(Some(1.999)).1, if crate::autocross::same_shown(2.0, 1.999) { 0 } else { 2 });
    }

    #[test]
    fn unordered_race_takes_any_order_but_the_last_last() {
        let mut p = RaceProgress::new(&race("cp_unordered", 1, &[[100.0, 0.0, 0.0], [0.0, 0.0, 100.0], [-100.0, 0.0, 0.0]]));
        // The last checkpoint is not tested before the others.
        assert!(p.update(0.0, Vec3::new(-100.0, 0.0, 0.0)).is_empty());
        assert_eq!(p.update(1.0, Vec3::new(0.0, 0.0, 100.0)), vec![Event::Checkpoint(1)]);
        assert_eq!(p.racer.next, Some(0));
        assert_eq!(p.update(2.0, Vec3::new(100.0, 0.0, 0.0)), vec![Event::Checkpoint(0)]);
        assert_eq!(p.update(3.0, Vec3::new(-100.0, 0.0, 0.0)), vec![Event::Checkpoint(2), Event::Finished(3.0)]);
    }
}

/// The pre-race camera player (race +0x730; class vtable 0x6305E0 on a root camera: FOV +0x88 = 40, near 0.5,
/// far 600). FUN_003F0ED0 starts it (state 1, time 0); FUN_003F17A8 samples and advances it each frame until the
/// time passes frames − 1 (FUN_003F07D0), then it is done (state 2).
pub struct PreRaceCamera {
    anim: mc3_assets::anim1::Anim,
    frames: Vec<Vec<f32>>,
    /// +0x160: rotation from the `PosDir` heading, position (FUN_003F1950).
    placement: ([Vec3; 3], Vec3),
    transform: bool,
    /// Entry +4: the time in frames.
    pub time: f32,
}

/// Camera FOV (+0x88, FUN_003F08C8) and the root camera's near / far (FUN_0031EC58).
pub const PRE_RACE_FOV: f32 = 40.0;

impl PreRaceCamera {
    /// FUN_003F0C90 / FUN_003F1950: the animation (quantized at load), and the placement: identity turned about
    /// world y by atan2(−dx, −dz) (FUN_0023F0F8), at `position`.
    pub fn new(anim: mc3_assets::anim1::Anim, position: Vec3, direction: Vec3, transform: bool) -> PreRaceCamera {
        let q = glam::Quat::from_rotation_y((-direction.x).atan2(-direction.z));
        let frames = anim.quantized_frames();
        PreRaceCamera { anim, frames, placement: ([q * Vec3::X, q * Vec3::Y, q * Vec3::Z], position), transform, time: 0.0 }
    }

    pub fn length(&self) -> f32 {
        self.anim.frames.len() as f32 / 30.0
    }

    pub fn done(&self) -> bool {
        (self.frames.len() as f32 - 1.0) < self.time
    }

    /// The skip FUN_003DEF98 → FUN_003F0F38: the time goes to the last frame (FUN_003F07B0: frames − 1) and one update
    /// poses it, which ends the camera.
    pub fn skip(&mut self, dt: f32) -> Option<(Vec3, [Vec3; 3])> {
        self.time = self.time.max(self.frames.len() as f32 - 1.0);
        self.update(dt)
    }

    fn pose(&self, k: usize) -> (Vec3, glam::Quat) {
        let v = &self.frames[k.min(self.frames.len() - 1)];
        let r = crate::camfx::euler_rows(Vec3::new(v[3], v[4], v[5]));
        (Vec3::new(v[0], v[1], v[2]), glam::Quat::from_mat3(&glam::Mat3::from_cols(r[0], r[1], r[2])))
    }

    /// FUN_003F17A8 / FUN_003F1000: at time t, frame trunc(t) (FUN_003F13D0: the position filter's weights are
    /// (0, 1, 0), FUN_003F05F8, so the middle frame alone); when frame trunc(t) + 1 exists and is within 1 m and 20°
    /// (2·acos|q0·q1| < 0.349) of it, position lerp and rotation slerp by the fraction. The matrix (rows, position)
    /// is multiplied by the placement when the entry has `Transform`; then t += dt·30 (FUN_003F0888). Returns the
    /// view (position, rows) or None once done.
    pub fn update(&mut self, dt: f32) -> Option<(Vec3, [Vec3; 3])> {
        if self.done() || self.frames.is_empty() {
            return None;
        }
        let t = self.time;
        let i = t as usize;
        let frac = t - i as f32;
        let (p0, q0) = self.pose(i);
        let (mut p, mut q) = (p0, q0);
        if ((t + 1.0) as usize) < self.frames.len() && (t + 1.0) < self.frames.len() as f32 {
            let (p1, q1) = self.pose(i + 1);
            let d = p0.distance(p1);
            let dot = q0.dot(q1);
            let angle = if -1.0 < dot && dot < 1.0 { dot.abs().acos() * 2.0 } else { 0.0 };
            if d < 1.0 && angle < 0.349_065_84 {
                p = p0 + (p1 - p0) * frac;
                let q1 = if q0.dot(q1) < 0.0 { -q1 } else { q1 };
                q = q0.slerp(q1, frac);
            }
        }
        let m = glam::Mat3::from_quat(q);
        let mut rows = [m.x_axis, m.y_axis, m.z_axis];
        let mut pos = p;
        if self.transform {
            let (pr, pt) = self.placement;
            let mul = |r: Vec3| r.x * pr[0] + r.y * pr[1] + r.z * pr[2];
            rows = rows.map(mul);
            pos = mul(pos) + pt;
        }
        self.time += dt * 30.0;
        Some((pos, rows))
    }
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    #[test]
    fn pre_race_camera_plays_its_frames_then_stops() {
        let anim = mc3_assets::anim1::Anim {
            flags: 0,
            header: [0.0; 3],
            values_per_frame: 10,
            frames: (0..30).map(|k| vec![k as f32 * 0.1, 1.0, 0.0, 0.0, 0.0, 0.0, 35.0, 1.4, 0.0, 0.0]).collect(),
        };
        let mut cam = PreRaceCamera::new(anim, Vec3::new(10.0, 0.0, 0.0), -Vec3::Z, true);
        assert_eq!(cam.length(), 1.0);
        let (p, rows) = cam.update(1.0 / 60.0).unwrap();
        assert!((p - Vec3::new(10.0, 1.0, 0.0)).length() < 1e-3, "{p:?}");
        assert!((rows[2] - Vec3::Z).length() < 1e-5);
        // Half a frame later the position is interpolated.
        let (p, _) = cam.update(1.0 / 60.0).unwrap();
        assert!((p.x - 10.05).abs() < 1e-3, "{p:?}");
        let mut n = 2;
        while cam.update(1.0 / 60.0).is_some() {
            n += 1;
        }
        assert_eq!(n, 59);
    }

    /// The skip (FUN_003ED2A8): the camera poses its last frame and is done, the clock goes on to the countdown, but
    /// not while an intro cutscene still plays.
    #[test]
    fn the_pre_race_skip_ends_the_camera_and_state_2() {
        let anim = mc3_assets::anim1::Anim {
            flags: 0,
            header: [0.0; 3],
            values_per_frame: 10,
            frames: (0..30).map(|k| vec![k as f32 * 0.1, 1.0, 0.0, 0.0, 0.0, 0.0, 35.0, 1.4, 0.0, 0.0]).collect(),
        };
        let mut cam = PreRaceCamera::new(anim, Vec3::ZERO, -Vec3::Z, true);
        let (p, _) = cam.skip(1.0 / 60.0).unwrap();
        assert!((p.x - 2.9).abs() < 1e-3 && cam.done(), "{p:?}");
        assert!(cam.skip(1.0 / 60.0).is_none());
        let mut clock = RaceClock::new(&Race::default(), 10.0, 0.0);
        clock.update(1.0 / 60.0);
        clock.skip_pre_race();
        clock.scene_plays = true;
        clock.update(1.0 / 60.0);
        assert_eq!(clock.state, 2);
        clock.scene_plays = false;
        clock.update(1.0 / 60.0);
        assert_eq!((clock.state, clock.time), (3, -clock.countdown));
    }

    /// The cruise, the flag races and frenzy have no lead: their racers drive at the throttle limit.
    /// Four checkpoints 100 m apart: a respawn lets an AI racer miss one, and it counts; the player has no such luck.
    #[test]
    fn a_respawned_opponent_may_miss_a_checkpoint() {
        let race = |t: &str| Race { race_type: t.into(), checkpoints: (0..4).map(|k| [100.0 * k as f32, 0.0, 0.0, 5.0, 5.0, 10.0, 0.0]).collect(), ..Default::default() };
        for t in ["cp_ordered", "cp_unordered"] {
            let mut p = RaceProgress::new(&race(t));
            p.wide = true;
            let at = |k: usize| Vec3::X * 100.0 * k as f32;
            p.update(1.0, at(0));
            p.update(2.0, at(3));
            assert_eq!((p.racer.passed, p.racer.finished), (1, None), "{t}");
            p.update(3.0, at(1));
            (p.skips, p.respawns) = (1, 1);
            p.update(4.0, at(3));
            assert_eq!(p.racer.finished, Some(4.0), "{t}");
        }
    }

    #[test]
    fn only_the_checkpoint_races_have_leads() {
        let without: Vec<usize> = (0..=22).filter(|&t| !has_leads(t)).collect();
        assert_eq!(without, [0, 1, 2, 3, 10, 11, 12, 13, 14, 15, 18, 20]);
    }
}

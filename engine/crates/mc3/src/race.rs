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

/// A checkpoint's test values: position (+0x110), height c (+0x11C) and radius b (+0x124).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Checkpoint {
    pub position: Vec3,
    pub height: f32,
    pub radius: f32,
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
}

impl RaceClock {
    /// State 2 enter (FUN_003EDB50): pre-race = max(`BeforeCountDownLength` (default 0.5), the pre-race camera's
    /// length (vtable +0xD8 FUN_003DF158: its animation's frames / 30, FUN_003F1A38), the intro cutscene's length
    /// (FUN_003DF628: its camera animation's frames / 30, FUN_00312000)), timer 0, clock = −(pre-race + countdown).
    pub fn new(race: &Race, camera_length: f32, cutscene_length: f32) -> RaceClock {
        let countdown = race.countdown.unwrap_or(3.0);
        let pre_race = race.before_countdown.unwrap_or(0.5).max(camera_length).max(cutscene_length);
        RaceClock { state: 2, timer: 0.0, time: -(pre_race + countdown), pre_race, countdown }
    }

    /// One update with the step dt; true on the frame the race starts.
    pub fn update(&mut self, dt: f32) -> bool {
        match self.state {
            // FUN_003ED320: timer += dt, clock = min(clock + dt, −countdown); timer ≥ pre-race → state 3.
            2 => {
                self.timer += dt;
                self.time = (self.time + dt).min(-self.countdown);
                if self.timer >= self.pre_race {
                    // FUN_003EDD08: timer 0, clock = −countdown (without `AudioDelayCountdown`).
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
    /// +0x0C: the finish time.
    pub finished: Option<f32>,
}

pub struct RaceProgress {
    pub race_type: usize,
    pub checkpoints: Vec<Checkpoint>,
    pub racer: Racer,
}

impl RaceProgress {
    /// The race +0x664 laps: `NumOfLaps`, default 1 (FUN_003D49D0; a non-zero front-end override DAT_00619D84 is not
    /// modelled). The racer starts with laps remaining = laps (FUN_003D1590) and next unset (FUN_003D1508).
    pub fn new(race: &Race) -> RaceProgress {
        let race_type = RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&race.race_type)).unwrap_or(0);
        let checkpoints = race
            .checkpoints
            .iter()
            .map(|c| Checkpoint { position: Vec3::new(c[0], c[1], c[2]), height: c[5], radius: c[4] })
            .collect();
        let laps = race.laps.unwrap_or(1);
        RaceProgress {
            race_type,
            checkpoints,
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
                finished: None,
            },
        }
    }

    pub fn ordered(&self) -> bool {
        matches!(self.race_type, 7 | 8 | 9 | 17 | 18 | 19 | 21 | 22)
    }

    pub fn unordered(&self) -> bool {
        (4..=6).contains(&self.race_type)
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
            // FUN_003F4180: the next checkpoint (< 64) when not yet passed and hit.
            if let Some(k) = self.racer.next.filter(|&k| k < 64 && n > 0) {
                if self.racer.bits & (1 << k) == 0 && hit(&self.checkpoints[k], car, false, k == n - 1).0 {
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
        } else if self.unordered() && n > 0 {
            // FUN_003F4310: all but the last until n − 1 are passed, then only the last; the nearest untested one
            // becomes `next` (FUN_003F4A38).
            let (lo, mut hi) = if self.racer.passed == n - 1 { (n - 1, n - 1) } else { (0, n - 2) };
            let (mut best, mut nearest) = (f32::MAX, None);
            let mut k = lo;
            while k <= hi {
                if self.racer.bits & (1 << k) == 0 {
                    let (h, d2) = hit(&self.checkpoints[k], car, false, k == n - 1);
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
    }

    /// FUN_003F3608 (the base lap handler): lap time = time − lap start, laps remaining − 1, best lap kept; with laps
    /// left the lap progress resets (FUN_003D15B0: next 0, counts and bits cleared), otherwise the racer finishes
    /// (+0x0C = time).
    fn lap(&mut self, time: f32, events: &mut Vec<Event>) {
        let r = &mut self.racer;
        if r.laps_left < 1 {
            return;
        }
        let lap = time - r.lap_start;
        r.last_lap = lap;
        r.laps_left -= 1;
        r.lap_start = time;
        if lap < r.best_lap || r.best_lap < 0.0 {
            r.best_lap = lap;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn race(kind: &str, laps: i32, cps: &[[f32; 3]]) -> Race {
        Race {
            race_type: kind.into(),
            laps: Some(laps),
            checkpoints: cps.iter().map(|p| [p[0], p[1], p[2], 7.0, 10.0, 500.0, 0.0]).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn clock_runs_pre_race_countdown_then_race() {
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
    fn hit_uses_radius_plus_0_9_and_the_height_band() {
        let cp = Checkpoint { position: Vec3::ZERO, height: 5.0, radius: 10.0 };
        assert!(hit(&cp, Vec3::new(10.9, 0.0, 0.0), false, false).0);
        assert!(!hit(&cp, Vec3::new(10.91, 0.0, 0.0), false, false).0);
        assert!(hit(&cp, Vec3::new(15.0, 0.0, 0.0), true, false).0);
        assert!(!hit(&cp, Vec3::new(15.0, 0.0, 0.0), true, true).0);
        assert!(!hit(&cp, Vec3::new(0.0, -1.0, 0.0), false, false).0);
        assert!(!hit(&cp, Vec3::new(0.0, 5.0, 0.0), false, false).0);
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

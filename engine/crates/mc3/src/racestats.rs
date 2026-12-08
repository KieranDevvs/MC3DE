//! The race-end statistics (FUN_003DDC70, race.md "Race-end statistics") and the player's trip meter (car +0x2C,
//! class 0x635F88: created for a player's car by FUN_0050C910, ticked by the car update FUN_002C35F8 →
//! FUN_0059F9E0, flushed into the statistics by FUN_00514358).

use crate::stats::{Mode, Stats, Value};

/// m/s → mph as the trip meter converts (× 2.237).
const MPH: f32 = 2.237;

/// The trip meter's fields the port reads. Not ported: +0x10 (FUN_002628F8 of car +0x10), the 0–60 / 0–120 timers
/// +0x18 / +0x1C (with thresholds +0x28 = 60, +0x2C = 120 and flags +8 bits 0 / 1) and +0x20 (a timer while car
/// +0x74 > 0, flag bit 2): nothing the port has reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trip {
    /// +0x0C: the speed in mph.
    pub speed: f32,
    /// +0x14: the distance in miles.
    pub distance: f32,
    /// +0x24: the top speed in mph.
    pub top: f32,
}

impl Trip {
    /// FUN_0059F9E0: the speed is the body's velocity length × 2.237; the distance adds speed · dt / 3600; the top
    /// speed keeps the largest.
    pub fn tick(&mut self, velocity: f32, dt: f32) {
        self.speed = velocity * MPH;
        self.distance += self.speed * dt * 0.000_277_777_78;
        if self.top < self.speed {
            self.top = self.speed;
        }
    }

    /// FUN_00514358 (a local player whose car +0x5E is clear): the distance goes to `ckDS` (sId the session's city,
    /// DAT_00619B10 +0), `vDST` (sId the car's vehicle index, car +0x4C → +4), `gkDS` and `nkDS` (Add); a top speed
    /// over 10 to `gvTS` (Max); the play time since the last flush (DAT_00614438, seconds) to `ghTP` in hours, then
    /// cleared; then the meter is cleared (FUN_0059F9B8: +0x08..+0x24).
    pub fn flush(&mut self, stats: &mut Stats, city: u16, vehicle: Option<u16>, play_time: &mut f32) {
        let d = Value::Float(self.distance);
        stats.record_id("ckDS", city, Mode::Add, d);
        // The port's free car paths may name a car outside `vehicle.lst`: no `vDST` for those.
        if let Some(v) = vehicle {
            stats.record_id("vDST", v, Mode::Add, d);
        }
        stats.record("gkDS", Mode::Add, d);
        stats.record("nkDS", Mode::Add, d);
        if 10.0 < self.top {
            stats.record("gvTS", Mode::Max, Value::Float(self.top));
        }
        stats.record("ghTP", Mode::Add, Value::Float(*play_time / 3600.0));
        *play_time = 0.0;
        *self = Trip::default();
    }
}

/// FUN_004B9ED0: the race types whose laps the race id checks (7, 8, 9, 19, 21, 22).
fn checks_laps(race_type: usize) -> bool {
    matches!(race_type, 7..=9 | 19 | 21 | 22)
}

/// FUN_004B9E98: the race types with time records (4..=9, 19, 21, 22).
fn keeps_times(race_type: usize) -> bool {
    matches!(race_type, 4..=9 | 19 | 21 | 22)
}

/// The race id (race +0x12B4, set at 0x3D5614): the race's index in its city's `.loc` list (FUN_004BE668, −1 in a
/// race-editor session, session +0x48) for a city below 4; −1 when the type checks laps (FUN_004B9ED0) and the
/// `.loc` entry's laps (+0x10) differ from the race's (+0x664); else (city << 12) | index (FUN_001A8588).
pub fn race_id(city: Option<usize>, index: Option<usize>, race_type: usize, loc_laps: i32, laps: i32) -> i32 {
    match (city, index) {
        (Some(c), Some(i)) if c < 4 => {
            if checks_laps(race_type) && loc_laps != laps {
                -1
            } else {
                (c as i32) << 12 | i as i32
            }
        }
        _ => -1,
    }
}

/// A local player's slot at the race end.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// Racer +0x5D: won.
    pub won: bool,
    /// Racer +0x00: finished.
    pub finished: bool,
    /// Racer +0x0C: the finish time; +0x24 the best lap (autocross).
    pub time: f32,
    pub best_lap: f32,
    /// Racer +0x28: the best lap's trip distance (autocross).
    pub best_lap_distance: f32,
    /// Racer +0x10: the place.
    pub place: i32,
    /// The car's vehicle index (car +0x4C → +4).
    pub vehicle: Option<u16>,
}

/// FUN_003DDC70's records for result `e` (0 won, 1 lost, 3 restarted), offline (FUN_004B7218 = 0: the `nFIN` /
/// `n2ND` / `n3RD` / `nWIN` and `o:TI` records are network-only; `n` keys are filtered offline anyway). `trip` is the
/// slot's trip meter before its flush (the `rASP` distance outside autocross).
///
/// In career (DAT_00619B00 = 2) outside race type 1: e 0 counts `kWIN`; e 1 `k2ND` / `k3RD` by the player's place,
/// then `kTRS`; e 3 `kTRS` (Int, Add, sId 0). Then per slot: a won slot outside type 1 and the editor counts `vWIN`
/// (sId the vehicle) and `gWIN`; a finished slot with a race id ≥ 0 of a type with times (FUN_004B9E98) records
/// `r:TI` (Min, sId the race id) = the time (autocross 21: the best lap +0x24, else +0x0C) and, when the distance
/// (autocross: the best lap's +0x28, else the trip meter's) exceeds 0.01, `rASP` (Max) = distance · 3600 / time.
pub fn record(stats: &mut Stats, e: i32, career: bool, race_type: usize, race_id: i32, slot: &Slot, trip: &Trip) {
    let type1 = race_type == 1;
    if career && !type1 {
        let mut count = |k: &str| stats.record_id(k, 0, Mode::Add, Value::Int(1));
        match e {
            0 => count("kWIN"),
            1 => {
                match slot.place {
                    2 => count("k2ND"),
                    3 => count("k3RD"),
                    _ => {}
                }
                count("kTRS");
            }
            3 => count("kTRS"),
            _ => {}
        }
    }
    if slot.won && !type1 {
        if let Some(v) = slot.vehicle {
            stats.record_id("vWIN", v, Mode::Add, Value::Int(1));
        }
        stats.record_id("gWIN", 0, Mode::Add, Value::Int(1));
    }
    if 0 <= race_id && keeps_times(race_type) && slot.finished {
        let sid = race_id as u16;
        let (time, distance) = if race_type == 21 { (slot.best_lap, slot.best_lap_distance) } else { (slot.time, trip.distance) };
        stats.record_id("r:TI", sid, Mode::Min, Value::Float(time));
        if 0.01 < distance {
            stats.record_id("rASP", sid, Mode::Max, Value::Float(distance * 3600.0 / time));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trip_meter_counts_miles_and_flushes() {
        let mut t = Trip::default();
        // 26.8224 m/s = 60 mph (× 2.237 ≈ 60.0) for a minute: a mile.
        for _ in 0..60 {
            t.tick(60.0 / MPH, 1.0);
        }
        assert!((t.distance - 1.0).abs() < 1e-4);
        assert!((t.top - 60.0).abs() < 1e-4);
        let mut s = Stats::default();
        let mut play = 1800.0;
        t.flush(&mut s, 2, Some(7), &mut play);
        assert_eq!(play, 0.0);
        assert_eq!(t, Trip::default());
        let f = |s: &Stats, k: &str| match s.get(k) {
            Some(Value::Float(v)) => v,
            other => panic!("{k}: {other:?}"),
        };
        assert!((f(&s, "gkDS") - 1.0).abs() < 1e-4);
        assert!((f(&s, "gvTS") - 60.0).abs() < 1e-4);
        assert_eq!(f(&s, "ghTP"), 0.5);
    }

    #[test]
    fn race_ids() {
        assert_eq!(race_id(Some(1), Some(5), 4, 1, 3), 1 << 12 | 5);
        // A circuit type with changed laps keeps no records.
        assert_eq!(race_id(Some(1), Some(5), 7, 3, 2), -1);
        assert_eq!(race_id(Some(1), Some(5), 7, 3, 3), 1 << 12 | 5);
        assert_eq!(race_id(Some(4), Some(0), 4, 1, 1), -1);
        assert_eq!(race_id(Some(0), None, 4, 1, 1), -1);
    }

    #[test]
    fn the_race_end_records() {
        let slot = Slot { won: true, finished: true, time: 90.0, best_lap: 30.0, best_lap_distance: 0.5, place: 1, vehicle: Some(3) };
        let trip = Trip { speed: 0.0, distance: 1.5, top: 0.0 };
        let mut s = Stats::default();
        record(&mut s, 0, true, 4, 0x1005, &slot, &trip);
        assert_eq!(s.get("kWIN"), Some(Value::Int(1)));
        assert_eq!(s.get("gWIN"), Some(Value::Int(1)));
        assert_eq!(s.get_id("vWIN", 3), Some(Value::Int(1)));
        assert_eq!(s.get_id("r:TI", 0x1005), Some(Value::Float(90.0)));
        assert_eq!(s.get_id("rASP", 0x1005), Some(Value::Float(60.0)));
        // A lost career race in second; autocross takes the best lap.
        let lost = Slot { won: false, place: 2, ..slot };
        let mut s = Stats::default();
        record(&mut s, 1, true, 21, 0x1005, &lost, &trip);
        assert_eq!(s.get("k2ND"), Some(Value::Int(1)));
        assert_eq!(s.get("kTRS"), Some(Value::Int(1)));
        assert_eq!(s.get("gWIN"), None);
        assert_eq!(s.get_id("r:TI", 0x1005), Some(Value::Float(30.0)));
        assert_eq!(s.get_id("rASP", 0x1005), Some(Value::Float(60.0)));
        // Outside career no k records; type 1 no wins.
        let mut s = Stats::default();
        record(&mut s, 0, false, 1, -1, &slot, &trip);
        assert_eq!(s.get("kWIN"), None);
        assert_eq!(s.get("gWIN"), None);
    }
}

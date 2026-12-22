//! The career cruise's race offers (race type 1 `find_hook`, class 0x630120, constructor FUN_003E5398 named
//! `careercruise`; race.md "Career cruise"): every open race of the session's city gets one of the race's 16
//! checkpoints at its `.loc` start beacon, and flashing the headlights inside one picks the race.

use glam::Vec3;

use crate::career::Tables;
use crate::kb::{Kb, OpenRace, PutAside};
use crate::race::{Checkpoint, hit};

/// The checkpoints FUN_003E5620 allocates for the class (race +0x24 = 16, +0x28 the 0x140-byte records).
pub const MARKERS: usize = 16;

/// The checkpoint height FUN_003E6DE0 gives every marker (+0x11C = 300).
const HEIGHT: f32 = 300.0;

/// `tune/race/careercruise.race`'s `race` block (FUN_003E9A18) as far as the port reads it; the defaults are the
/// constructor's (FUN_003E5398).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    /// `RaceActivationRadius` +0x1394 (8): the markers' radius +0x124 (FUN_003E6DE0).
    pub activation_radius: f32,
    /// `BeaconGlowRadius` +0x1398 (8): the markers' disc radius (marker +0x34, record +0x44; FUN_003E6DE0).
    pub beacon_radius: f32,
    /// `Min/MaxDelayForFirstRaceActivation` +0x12E0 / +0x12E4 (8, 12), `Min/MaxDelayForRaceActivation` +0x12E8 /
    /// +0x12EC (15, 45), `Min/MaxDelayForOneShotRace` +0x12F0 / +0x12F4 (180, 240).
    pub first: (f32, f32),
    pub delay: (f32, f32),
    pub one_shot: (f32, f32),
    /// `MinDelayForRaceActivationAfterOneShotRace` +0x12F8 (3): the next activation waits at least this past a
    /// running one-shot race's time left.
    pub after_one_shot: f32,
    /// `MinDelayForRaceActivationAfterFollow` +0x12FC (3): a lost follow (FUN_003E7B08) puts the next activation at
    /// least this far ahead.
    pub after_follow: f32,
    /// `OneShotMinSecondsPerKilometerCareerStart` / `…CareerComplete` +0x1300 / +0x1304 (35, 25): the one-shot race's
    /// time per km at the first and the last career order.
    pub per_km: (f32, f32),
    /// `OneShotRoundUpTime` s32 +0x1308 (5), `OneShotMinTime` +0x130C (10), `OneShotPutAsideDuration` s32 +0x1310 (3).
    pub round_up: i32,
    pub min_time: f32,
    pub put_aside_duration: i32,
}

impl Default for Tune {
    /// FUN_003E5398's stores at 0x3E5438..0x3E547C.
    fn default() -> Tune {
        Tune {
            activation_radius: 8.0,
            beacon_radius: 8.0,
            first: (8.0, 12.0),
            delay: (15.0, 45.0),
            one_shot: (180.0, 240.0),
            after_one_shot: 3.0,
            after_follow: 3.0,
            per_km: (35.0, 25.0),
            round_up: 5,
            min_time: 10.0,
            put_aside_duration: 3,
        }
    }
}

impl Tune {
    pub fn load(t: &mc3_assets::tune::Tune) -> Tune {
        let d = Tune::default();
        let pair = |k: &str, (lo, hi): (f32, f32)| (t.f32(&format!("MinDelayFor{k}"), lo), t.f32(&format!("MaxDelayFor{k}"), hi));
        Tune {
            activation_radius: t.f32("RaceActivationRadius", d.activation_radius),
            beacon_radius: t.f32("BeaconGlowRadius", d.beacon_radius),
            first: pair("FirstRaceActivation", d.first),
            delay: pair("RaceActivation", d.delay),
            one_shot: pair("OneShotRace", d.one_shot),
            after_one_shot: t.f32("MinDelayForRaceActivationAfterOneShotRace", d.after_one_shot),
            after_follow: t.f32("MinDelayForRaceActivationAfterFollow", d.after_follow),
            per_km: (
                t.f32("OneShotMinSecondsPerKilometerCareerStart", d.per_km.0),
                t.f32("OneShotMinSecondsPerKilometerCareerComplete", d.per_km.1),
            ),
            round_up: t.f32("OneShotRoundUpTime", d.round_up as f32) as i32,
            min_time: t.f32("OneShotMinTime", d.min_time),
            put_aside_duration: t.f32("OneShotPutAsideDuration", d.put_aside_duration as f32) as i32,
        }
    }
}

/// FUN_003E6848(race, 2): the put-aside race (+0xA64, 0x50 bytes) of purpose type 2 (+0x4C, the races the cruise
/// activates: hookman races priority 10, filler races 5, one-shot races 1; `flow`) with the highest reactivation
/// priority (+0x4D; the last of equals), from Tokyo in a Tokyo session and from the other cities elsewhere.
pub fn candidate(put_aside: &[PutAside], city: i8) -> Option<usize> {
    let mut top = i32::MIN;
    let mut best = None;
    for (i, p) in put_aside.iter().enumerate() {
        if p.purpose == 2 && top <= p.priority as i32 && (city == 3) == (p.o.r.city == 3) {
            top = p.priority as i32;
            best = Some(i);
        }
    }
    best
}

/// An open race's one-shot flag (+0x24 bit 2).
pub fn one_shot(o: &OpenRace) -> bool {
    o.flags & 4 != 0
}

/// A shown race offer: the open race's uid (record +0x00) and its marker position (the city's race record +0x14);
/// `raced` marks the race of the hookman car raced to its start (+0x12CC), whose marker takes no flash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    pub uid: u16,
    pub start: Vec3,
    pub raced: bool,
}

/// FUN_003E5B48's marker loop over the knowledge base's open races (+0xA58, FUN_004C7CF8): a race of the session's
/// city `city` (record +0x04) that FUN_003E8848 gives no hookman car (`HookmanIdx` +0x05 −1, or no loaded car,
/// `carried` = the cars' +0x134C, has it) is shown when it is no side quest of another vehicle class (`SideQuestIdx`
/// +0x06 < 0, or equal to the class of the player's car, DAT_006E0170 + vehicle · 0x1C + 8) and no hookman car is
/// followed or raced (`active`: race +0x12C8 / +0x12CC ≥ 0); a race a car carries is shown only when that car is the
/// one raced (`raced`, +0x12CC). The marker (FUN_003E62F0) sits at the start beacon of the race's `.loc` record
/// (DAT_00619D4C + city · 0x4C, +0x20 records of 0x30 bytes, +0x14). More races than markers are not shown (the
/// original writes past its 16 records; the knowledge base's limits keep it lower).
pub fn offers(open: &[OpenRace], city: i8, class: i32, start: impl Fn(usize) -> Option<[f32; 3]>, carried: impl Iterator<Item = i8> + Clone, active: bool, raced: Option<usize>) -> Vec<Offer> {
    open.iter()
        .filter(|o| o.r.city == city)
        .filter_map(|o| {
            let car = if o.r.hookman == -1 { None } else { carried.clone().position(|h| h == o.r.hookman) };
            let shown = match car {
                None => (o.r.side_quest < 0 || o.r.side_quest as i32 == class) && !active,
                Some(m) => raced == Some(m),
            };
            shown.then(|| start(o.r.race as usize).filter(|p| p.iter().all(|v| v.is_finite())).map(|s| Offer { uid: o.r.uid, start: Vec3::from_array(s), raced: car.is_some() })).flatten()
        })
        .take(MARKERS)
        .collect()
}

/// The class's per-race state the pick reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cruise {
    pub tune: Tune,
    /// +0x12C0: set on the first update in which no marker holds the player flashing (so a flash at the load does
    /// not pick at once).
    pub armed: bool,
    /// Race +0x0D: the race was picked (no further picks).
    pub picked: bool,
    /// +0x12D8: the game time of the next activation; +0x12DC: no race was left to activate.
    pub next: f32,
    pub exhausted: bool,
    /// The set-up's first schedule (FUN_003E6D08 → FUN_003E6628(race, 1)) is made at the first update here.
    pub scheduled: bool,
    /// The port's log: the offer count last logged.
    pub shown: Option<usize>,
    /// +0x1314: the running one-shot race's uid (0 none); +0x690: the race counts down (the base class's timed
    /// flag, FUN_003DE380); +0xA0 (player 0's racer +8): its time left.
    pub one_shot: u16,
    /// The one-shot race that has just started, for the map's destination (`track_nav_target`); 0 none.
    pub new_target: u16,
    /// +0x13BC: the map name of the last hookman's race announced.
    pub announced: String,
    pub timed: bool,
    pub time_left: f32,
}

/// FUN_003E61E0: a one-shot race's time to its start from the car's position `car` (FUN_0051B808 +0x24) to the start
/// beacon `start`: the seconds per km interpolated by the career order (knowledge base +0xABD) between the first and
/// the last orders of the career-order table (FUN_004C9238 / FUN_004C9248: +0x14's first entry and the one at +0x1C)
/// times the distance |dx| + |dy| (the first two components, as the original takes them) / 1000, in whole steps of
/// `OneShotRoundUpTime` plus one more step, at least `OneShotMinTime`.
pub fn time_limit(t: &Tune, car: Vec3, start: Vec3, order: u8, first: u8, last: u8) -> f32 {
    let f = (order as i32 - first as i32) as f32 / (last as i32 - first as i32) as f32;
    let per_km = t.per_km.0 + (t.per_km.1 - t.per_km.0) * f;
    let d = (car.x - start.x).abs() + (car.y - start.y).abs();
    let steps = (per_km * d / 1000.0 / t.round_up as f32) as i32;
    t.min_time.max(steps.wrapping_mul(t.round_up).wrapping_add(t.round_up) as f32)
}

impl Cruise {
    pub fn new(tune: Tune) -> Cruise {
        Cruise { tune, armed: false, picked: false, next: 0.0, exhausted: false, scheduled: false, shown: None, one_shot: 0, new_target: 0, timed: false, time_left: 0.0, announced: String::new() }
    }

    /// FUN_003E6628(race, first): the next activation at `now` + a draw from the knowledge base's seed (+0xAE4, the
    /// MSVC step) in the delay range: the one-shot range when the next candidate is a one-shot race of the session's
    /// city, else the first range at the set-up and the activation range after one. While a one-shot race runs
    /// (+0x1314) it is at least now + its time left + `MinDelayForRaceActivationAfterOneShotRace`.
    pub fn schedule(&mut self, kb: &mut Kb, city: i8, now: f32, first: bool) {
        let one = candidate(&kb.put_aside, city).is_some_and(|i| one_shot(&kb.put_aside[i].o) && kb.put_aside[i].o.r.city == city);
        let (lo, hi) = if one { self.tune.one_shot } else if first { self.tune.first } else { self.tune.delay };
        kb.seed = kb.seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        let r = ((kb.seed >> 16) & 0x7FFF) as f32 * 3.051_757_8e-5;
        self.next = now + lo + r * (hi - lo);
        if self.one_shot != 0 {
            self.next = self.next.max(now + self.time_left + self.tune.after_one_shot);
        }
    }

    /// FUN_003E67B0 (with no one-shot race running, +0x1314; the caller skips it while FUN_003E97A0 holds,
    /// `hookman::Hookmen::busy`) then FUN_004C7F50: once `now` passes the next activation the candidate is
    /// reopened (its open index); with none left the activations stop (+0x12DC).
    pub fn activate(&mut self, kb: &mut Kb, city: i8, now: f32) -> Option<usize> {
        if self.exhausted || self.one_shot != 0 || self.next >= now {
            return None;
        }
        let Some(i) = candidate(&kb.put_aside, city) else {
            self.exhausted = true;
            return None;
        };
        Some(kb.reopen(i))
    }

    /// FUN_003E5FA0 for the reopened one-shot race `i`: it runs (+0x690 = 1, +0x1314 = its uid); when the race has
    /// no point to go to yet (vt+0xF0 FUN_003E8050 = 0: no hookman chased or followed, no map waypoint DAT_00615C1C,
    /// no named start +0x40) and is in the session's city, the time left is `time_limit` from the car `car` to its
    /// start beacon `start` and the race start block is set to it (FUN_004C7A40): true, the race is announced. Else
    /// it is put aside again (FUN_003E6160): false.
    pub fn start_one_shot(&mut self, kb: &mut Kb, i: usize, city: i8, target: bool, car: Vec3, start: Vec3) -> bool {
        self.timed = true;
        self.one_shot = kb.open[i].r.uid;
        if target || kb.open[i].r.city != city {
            self.put_back(kb);
            return false;
        }
        let last = kb.orders.get(kb.last_order.max(0) as usize).map_or(0, |o| o.0);
        let first = kb.orders.first().map_or(0, |o| o.0);
        self.time_left = time_limit(&self.tune, car, start, kb.p.career_order, first, last);
        kb.set_start(Some(i));
        self.new_target = self.one_shot;
        true
    }

    /// FUN_003E6160: the running one-shot race put aside again (FUN_004C7CD8 → FUN_004C7E08) with purpose 3
    /// (FUN_004CA640) and `MinWonRaces` (FUN_004CA660, a byte) = `NumberOfWonRaces` + `OneShotPutAsideDuration`;
    /// +0x1314 and +0x690 cleared.
    fn put_back(&mut self, kb: &mut Kb) {
        if let Some(i) = kb.find_open(self.one_shot) {
            let j = kb.put_aside_open(i);
            kb.put_aside[j].purpose = 3;
            kb.put_aside[j].min_won = (kb.won as i32).wrapping_add(self.tune.put_aside_duration) as u8;
        }
        self.one_shot = 0;
        self.timed = false;
    }

    /// FUN_003E60D0(made, quiet): unless the race was made (picked) it is put aside again (FUN_003E6160), and unless
    /// quiet `CC_one_shot_race_missed` is shown (splash 28; true here); +0x690 and +0x1314 cleared.
    pub fn end_one_shot(&mut self, kb: &mut Kb, made: bool, quiet: bool) -> bool {
        if !made {
            self.put_back(kb);
        }
        self.timed = false;
        self.one_shot = 0;
        !made && !quiet
    }

    /// FUN_003DE380 for the cruise's player (race states 4 / 5, which the port's cruise is in until a pick): while
    /// timed the time left drops by the step; at or below 0 race vt+0x12C (FUN_003E99C8) ends the one-shot race
    /// missed (FUN_003E60D0(0, 0)) and zeroes the time: true, the miss message is due. (Event 0xD, the countdown
    /// voice at each multiple of 5, is not posted, as in the races' `tick_time`.)
    pub fn tick(&mut self, kb: &mut Kb, dt: f32) -> bool {
        if !self.timed {
            return false;
        }
        self.time_left -= dt;
        if self.time_left > 0.0 {
            return false;
        }
        let missed = self.end_one_shot(kb, false, false);
        self.time_left = 0.0;
        missed
    }

    /// One update (vt+0x3C) for the player's car at `car` with the headlights held (`flashing`, the car's +0x13E
    /// that FUN_002F7608 writes): FUN_003DC418 tests each shown marker in order only while flashing (FUN_003DC4A0:
    /// horizontal distance ≤ radius + 0.9, −1 < dy < 300); the first hit picks its race when armed. Returns the
    /// picked uid.
    pub fn update(&mut self, offers: &[Offer], car: Vec3, flashing: bool) -> Option<u16> {
        let mut inside = false;
        let mut picked = None;
        for (i, o) in offers.iter().enumerate() {
            if self.picked || picked.is_some() || !flashing || o.raced {
                continue;
            }
            let cp = Checkpoint { position: o.start, height: HEIGHT, radius: self.tune.activation_radius, range: 0.0 };
            if hit(&cp, car, false, i == MARKERS - 1).0 {
                inside = true;
                if self.armed {
                    picked = Some(o.uid);
                    self.picked = true;
                }
            }
        }
        if !inside {
            self.armed = true;
        }
        picked
    }
}

/// FUN_003DC3A8: the player's car `car` inside the raced hookman car's marker (the hit test without the flash).
pub fn entered(c: &Cruise, offers: &[Offer], car: Vec3) -> Option<u16> {
    let (i, o) = offers.iter().enumerate().find(|(_, o)| o.raced)?;
    let cp = Checkpoint { position: o.start, height: HEIGHT, radius: c.tune.activation_radius, range: 0.0 };
    hit(&cp, car, false, i == MARKERS - 1).0.then_some(o.uid)
}

/// FUN_003E62F0's look for an offered race (marker +0x78, its style +0x74 = DAT_007141B0[look]): 7 (`redcp`) for a
/// hookman's race (+0x05 ≠ −1), 10 (`sideracecp`) for a side quest (+0x06 ≥ 0), else 13 (`tokyoracecp`) for a race
/// in Tokyo (+0x04 = 3) while `TokyoRacesComplete` (FUN_004C89C8, `tokyo_done`) is not unlocked, else 12
/// (`fillercp`).
pub fn look(r: &crate::kb::Record, tokyo_done: bool) -> usize {
    if r.hookman != -1 {
        7
    } else if 0 <= r.side_quest {
        10
    } else if r.city == 3 && !tokyo_done {
        13
    } else {
        12
    }
}

/// One of the class's 16 checkpoint markers (FUN_003E5620; race.md "The offers' markers"): its position (marker
/// +0x24..+0x2C, the start beacon FUN_003E62F0 last put it at; 0 from the constructor FUN_003C9670), its look, the
/// local player's hidden bit (player block +0x48, set for every record by the set-up FUN_003E6DE0) and the race's
/// uid slot (+0x1370 + 2k). The part state (constructor 3, kept by FUN_003C9C98 / FUN_003E6DE0) is the game's
/// `markers::Part` beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub position: Vec3,
    pub look: usize,
    pub hidden: bool,
    pub uid: u16,
}

impl Default for Mark {
    fn default() -> Mark {
        Mark { position: Vec3::ZERO, look: 0, hidden: true, uid: 0 }
    }
}

/// FUN_003E5B48's marker pass over the shown offers `(start beacon, look, uid)` in order: the k-th is put at its start
/// with its look and uid (FUN_003E62F0) and shown (FUN_003E64A8: a hidden one unhidden and fading in, state 2, timer
/// 0); every remaining marker is hidden (FUN_003E6560: a shown one hidden and fading out, state 1 unless 3, timer 0)
/// and its uid cleared. Then vt+0x124 (FUN_003DFF78) steps every part (FUN_003CA058 → FUN_003C9D80), here the
/// caller's `Part::update`.
pub fn place_marks(marks: &mut [Mark], parts: &mut [crate::markers::Part], shown: &[(Vec3, usize, u16)]) {
    for (k, (m, p)) in marks.iter_mut().zip(parts.iter_mut()).enumerate() {
        match shown.get(k) {
            Some(&(position, look, uid)) => {
                *m = Mark { position, look, uid, ..*m };
                if m.hidden {
                    m.hidden = false;
                    *p = crate::markers::Part { state: 2, timer: 0.0 };
                }
            }
            None => {
                if !m.hidden {
                    m.hidden = true;
                    if p.state != 3 {
                        *p = crate::markers::Part { state: 1, timer: 0.0 };
                    }
                }
                m.uid = 0;
            }
        }
    }
}

/// At most this many hookman cars load (FUN_003E83C8 tests vt+0x64, the car count +0x18, below 3).
pub const MAX_HOOKMAN_CARS: usize = 3;

/// A hookman car the cruise loads (race.md "Career cruise: the hookman cars").
#[derive(Clone, Debug, PartialEq)]
pub struct HookmanCar {
    /// The race's uid and `HookmanIdx` (the triple at +0x1348).
    pub uid: u16,
    pub hookman: i8,
    /// The `.rac` names of its hookman cruise race (the city's race names, +0x18, by `CruiseRaceName` +0x1C,
    /// FUN_004C9E38) and, with flag bit 0, of its follow race (the race's linkage byte +1).
    pub cruise: String,
    pub follow: Option<String>,
    /// FUN_003E8718: the hookman record's vehicle (+5, ≥ 0) and `CarConfig` name, and the upgrade
    /// FUN_004B1FB0(vehicle, the career order, 1) · 100 (a byte, FUN_004ADD20) / 100.
    pub vehicle: Option<String>,
    pub config: Option<String>,
    pub upgrade: f32,
    /// FUN_003E8A64: the driver's mode +0x1E4 — 0 follow (flag bit 0), 1 race to the start (bit 1, with the race's
    /// start beacon as the point), else 2.
    pub mode: u8,
    pub start: Option<Vec3>,
}

/// FUN_003E81F8's candidates in order: every open race, then every put-aside race of purpose 2, of the session's city
/// `city` with a cruise race name (FUN_003E83C8). The loader keeps the first `MAX_HOOKMAN_CARS` whose races load.
pub fn hookman_cars(t: &Tables, kb: &Kb, city: i8) -> Vec<HookmanCar> {
    let order = kb.p.career_order;
    let names = t.races.get(city.max(0) as usize);
    let open = kb.open.iter();
    let aside = kb.put_aside.iter().filter(|p| p.purpose == 2).map(|p| &p.o);
    open.chain(aside)
        .filter(|o| o.r.city == city && o.cruise_name != -1)
        .filter_map(|o| {
            let names = names?;
            let cruise = names.get(o.cruise_name as u16 as usize)?.clone();
            let follow = (o.flags & 1 != 0)
                .then(|| t.linkage_of(city as usize, o.r.race as u16 as usize))
                .flatten()
                .and_then(|l| names.get(l[1] as usize).cloned());
            let hook = t.hook_recs.get(city as usize).and_then(|l| l.get(o.r.hookman as u8 as usize));
            let vehicle = hook.map(|h| h.vehicle as i8).filter(|&v| 0 <= v).map(|v| v as usize);
            let upgrade = vehicle.and_then(|v| t.vehicle_recs.get(v)).map_or(0.0, |r| (r.co_fraction(order, true) * 100.0) as i32 as i8 as f32 / 100.0);
            let mode = if o.flags & 1 != 0 { 0 } else if o.flags & 2 != 0 { 1 } else { 2 };
            let start = (mode == 1).then(|| t.recs.get(city as usize).and_then(|l| l.get(o.r.race as u16 as usize)).map(|r| Vec3::from_array(r.start))).flatten();
            Some(HookmanCar {
                uid: o.r.uid,
                hookman: o.r.hookman,
                cruise,
                follow,
                vehicle: vehicle.and_then(|v| t.vehicles.get(v).cloned()),
                config: hook.map(|h| h.config.clone()).filter(|c| !c.is_empty()),
                upgrade,
                mode,
                start,
            })
        })
        .collect()
}

/// The knowledge base's `CruiseStartData` city +0x30 that marks no saved start (FUN_004C9808; `nocity`).
pub const NO_START_CITY: i32 = 5;

/// The player reset FUN_00513758 in the career with session race type 1 (the cruise): when the knowledge base's
/// `CruiseStartData` city (+0x30) is not 5 and is the set-up's city (*DAT_00619B14, FUN_004C0270's city), the car
/// starts at (+0x20, +0x24, +0x28) with yaw +0x2C (degrees). `data` is the block as stored (f32 bits, then the city).
pub fn start_from(data: &[i32; 5], city: i32) -> Option<(Vec3, f32)> {
    (data[4] != NO_START_CITY && data[4] == city).then(|| (Vec3::new(f32::from_bits(data[0] as u32), f32::from_bits(data[1] as u32), f32::from_bits(data[2] as u32)), f32::from_bits(data[3] as u32)))
}

/// FUN_00513EF0: the yaw in degrees the crumb keeps for the car's local z axis (matrix row 2, x +0x18 / z +0x20):
/// acos of the normalised z (FUN_0041CB50) · 57.295776, 0 at ≥ 1 and 180 at ≤ −1, mirrored to 360 − a when x < 0.
pub fn crumb_yaw(z: Vec3) -> f32 {
    let l = z.x * z.x + z.z * z.z;
    let k = if 0.0 < l { 1.0 / l.sqrt() } else { 0.0 };
    let c = z.z * k;
    let mut a = if 1.0 <= c {
        0.0
    } else if c <= -1.0 {
        180.0
    } else {
        c.acos() * 57.295_776
    };
    if z.x * k < 0.0 {
        a = 360.0 - a;
    }
    a
}

/// FUN_00514080 (from the player update FUN_00511FC0 in the career, DAT_00619B00 = 2, while the car is in free
/// driving, car vt+0x34, with every wheel on the ground, FUN_0025F918 = car +0x18): `last` is the controller's
/// +0x40..+0x4C (the car's position and yaw as the previous frame left them). When it is more than 10 m from the
/// crumb +0xA0..+0xA8 (0 after the reset) the crumb moves there (+0xB0 = 1); the crumb it replaces, if +0xB0 was
/// already set, is returned for the knowledge base's `CruiseStartData` (+0x20..+0x2C, with the session's city
/// *DAT_00619B10 at +0x30 through FUN_004C7A38).
pub fn crumb_step(crumb: &mut Option<(Vec3, f32)>, last: (Vec3, f32)) -> Option<(Vec3, f32)> {
    let at = crumb.map_or(Vec3::ZERO, |c| c.0);
    let d = at - last.0;
    let l = d.length_squared();
    let dist = if 0.0 < l { l.sqrt() } else { 0.0 };
    if dist <= 10.0 {
        return None;
    }
    crumb.replace(last)
}

/// The block FUN_00514080 writes: the crumb's position and yaw as f32 bits and the city.
pub fn start_data(crumb: (Vec3, f32), city: i32) -> [i32; 5] {
    [crumb.0.x.to_bits() as i32, crumb.0.y.to_bits() as i32, crumb.0.z.to_bits() as i32, crumb.1.to_bits() as i32, city]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cruise_start_crumbs_and_gate() {
        // The reset's block (5) and another city never start the car there.
        assert_eq!(start_from(&[0, 0, 0, 0, 5], 5), None);
        let d = start_data((Vec3::new(1.0, 2.0, 3.0), 90.0), 1);
        assert_eq!(start_from(&d, 0), None);
        assert_eq!(start_from(&d, 1), Some((Vec3::new(1.0, 2.0, 3.0), 90.0)));
        // The yaw: +z is 0, +x 90, −z 180, −x 270.
        assert_eq!(crumb_yaw(Vec3::Z), 0.0);
        assert!((crumb_yaw(Vec3::X) - 90.0).abs() < 1e-3);
        assert_eq!(crumb_yaw(-Vec3::Z), 180.0);
        assert!((crumb_yaw(-Vec3::X) - 270.0).abs() < 1e-3);
        // The first move past 10 m from the reset's zero crumb only sets it; later ones hand the old crumb over.
        let mut c = None;
        assert_eq!(crumb_step(&mut c, (Vec3::new(5.0, 0.0, 5.0), 0.0)), None);
        assert_eq!(c, None);
        assert_eq!(crumb_step(&mut c, (Vec3::new(100.0, 0.0, 0.0), 10.0)), None);
        assert_eq!(c, Some((Vec3::new(100.0, 0.0, 0.0), 10.0)));
        assert_eq!(crumb_step(&mut c, (Vec3::new(109.0, 0.0, 0.0), 20.0)), None);
        assert_eq!(crumb_step(&mut c, (Vec3::new(111.0, 0.0, 0.0), 30.0)), Some((Vec3::new(100.0, 0.0, 0.0), 10.0)));
        assert_eq!(c, Some((Vec3::new(111.0, 0.0, 0.0), 30.0)));
    }

    fn race(uid: u16, city: i8, race: i16) -> OpenRace {
        let mut o = OpenRace::new(city, race);
        o.r.uid = uid;
        o
    }

    #[test]
    fn offers_are_the_citys_open_races_without_hookmen_or_other_side_quests() {
        let mut list = vec![race(1, 0, 0), race(2, 1, 1), race(3, 0, 1), race(4, 0, 2), race(5, 0, 0)];
        list[2].r.hookman = 3;
        list[3].r.side_quest = 4;
        let starts = [[1.0, 0.0, 2.0], [3.0, 0.0, 4.0], [5.0, 0.0, 6.0]];
        let uids = |class, active, raced| offers(&list, 0, class, |i| starts.get(i).copied(), [3].into_iter(), active, raced).iter().map(|o| o.uid).collect::<Vec<_>>();
        assert_eq!(uids(0, false, None), vec![1, 5]);
        assert_eq!(uids(4, false, None), vec![1, 4, 5]);
        assert_eq!(offers(&list, 0, 4, |i| starts.get(i).copied(), [3].into_iter(), false, None)[1].start, Vec3::new(5.0, 0.0, 6.0));
        // A hookman race without a loaded car is offered; with one only while that car is raced, alone.
        assert_eq!(offers(&list, 0, 0, |i| starts.get(i).copied(), std::iter::empty(), false, None).iter().map(|o| o.uid).collect::<Vec<_>>(), vec![1, 3, 5]);
        assert_eq!(uids(0, true, None), Vec::<u16>::new());
        assert_eq!(uids(0, true, Some(0)), vec![3]);
        let raced = offers(&list, 0, 0, |i| starts.get(i).copied(), [3].into_iter(), true, Some(0));
        assert!(raced[0].raced);
        let c = Cruise::new(Tune { activation_radius: 8.0, ..Tune::default() });
        assert_eq!(entered(&c, &raced, Vec3::new(3.0, 0.5, 4.0)), Some(3));
        assert_eq!(entered(&c, &raced, Vec3::new(30.0, 0.5, 4.0)), None);
    }

    #[test]
    fn beacon_and_flash_use_the_same_filtered_uid() {
        let list = [race(4, 0, 2), race(5, 0, 1), race(6, 0, 0)];
        let starts = [[12., 0., 8.], [f32::NAN; 3]];
        let shown = offers(&list, 0, 0, |i| starts.get(i).copied(), std::iter::empty(), false, None);
        assert_eq!(shown.len(), 1);
        let o = shown[0];
        assert_eq!(o.uid, 6);
        let mut marks = [Mark::default()];
        let mut parts = [crate::markers::Part { state: 3, timer: 0. }];
        place_marks(&mut marks, &mut parts, &[(o.start, look(&list[2].r, false), o.uid)]);
        let mut cruise = Cruise::new(Tune { activation_radius: 8., ..Tune::default() });
        assert_eq!(cruise.update(&shown, Vec3::ZERO, false), None);
        assert_eq!(cruise.update(&shown, marks[0].position, true), Some(marks[0].uid));
        assert_eq!(cruise.update(&shown, marks[0].position, true), None);
    }

    #[test]
    fn the_offers_markers_fade_in_and_out_by_slot() {
        use crate::markers::Part;
        // The looks: hookman 7, side quest 10, Tokyo 13 until `TokyoRacesComplete`, else 12.
        let mut r = race(1, 3, 0).r;
        assert_eq!(look(&r, false), 13);
        assert_eq!(look(&r, true), 12);
        r.side_quest = 2;
        assert_eq!(look(&r, false), 10);
        r.hookman = 1;
        assert_eq!(look(&r, false), 7);
        // The constructor's markers are hidden (state 3); two offers fade in at their starts.
        let mut marks = [Mark::default(); MARKERS];
        let mut parts = [Part { state: 3, timer: 0.0 }; MARKERS];
        let a = (Vec3::new(1.0, 0.0, 2.0), 12, 5);
        let b = (Vec3::new(3.0, 0.0, 4.0), 7, 6);
        place_marks(&mut marks, &mut parts, &[a, b]);
        assert_eq!((marks[0].position, marks[0].look, marks[0].uid, marks[0].hidden), (a.0, 12, 5, false));
        assert_eq!(parts[0], Part { state: 2, timer: 0.0 });
        assert_eq!(parts[2], Part { state: 3, timer: 0.0 });
        assert!(marks[2].hidden);
        // Shown again: no restart; the first gone, the second moves into slot 0 and slot 1 fades out.
        parts[0].update(0.1);
        place_marks(&mut marks, &mut parts, &[a, b]);
        assert_eq!(parts[0].state, 2);
        assert!(0.0 < parts[0].timer);
        place_marks(&mut marks, &mut parts, &[b]);
        assert_eq!((marks[0].position, marks[0].look, marks[0].uid), (b.0, 7, 6));
        assert_eq!(parts[1], Part { state: 1, timer: 0.0 });
        assert_eq!((marks[1].hidden, marks[1].uid), (true, 0));
        // A hidden marker's state 3 stays.
        parts[1] = Part { state: 3, timer: 0.0 };
        place_marks(&mut marks, &mut parts, &[b]);
        assert_eq!(parts[1].state, 3);
    }

    fn aside(city: i8, race: i16, purpose: u8, priority: u8) -> PutAside {
        let mut p = PutAside::new(OpenRace::new(city, race));
        p.purpose = purpose;
        p.priority = priority;
        p
    }

    #[test]
    fn the_candidate_is_the_last_highest_priority_purpose_2_race_on_the_sessions_side_of_tokyo() {
        let list = [aside(0, 0, 2, 5), aside(1, 1, 2, 10), aside(3, 2, 2, 10), aside(2, 3, 2, 10), aside(0, 4, 1, 20)];
        assert_eq!(candidate(&list, 0), Some(3));
        assert_eq!(candidate(&list, 3), Some(2));
        assert_eq!(candidate(&list[..1], 3), None);
    }

    #[test]
    fn activations_follow_the_drawn_delays_until_none_is_left() {
        let t = crate::career::Tables::default();
        let mut kb = Kb::new(&t, 0, 34, 0);
        kb.put_aside = vec![aside(0, 7, 2, 5)];
        let mut c = Cruise::new(Tune::default());
        kb.seed = 0;
        c.schedule(&mut kb, 0, 100.0, true);
        // Seed 0 → 0x269EC3: draw 0x26 / 32768 of the first range 8..12.
        assert_eq!(kb.seed, 0x269EC3);
        assert!((c.next - (108.0 + 38.0 * 3.051_757_8e-5 * 4.0)).abs() < 1e-4);
        assert_eq!(c.activate(&mut kb, 0, 108.0), None);
        assert_eq!(c.activate(&mut kb, 0, 109.0), Some(kb.open.len() - 1));
        assert_eq!((kb.open.last().unwrap().r.race, kb.put_aside.len()), (7, 0));
        c.next = 0.0;
        assert_eq!(c.activate(&mut kb, 0, 110.0), None);
        assert!(c.exhausted);
    }

    #[test]
    fn a_flash_inside_a_marker_picks_once_armed() {
        let offers = [Offer { uid: 7, start: Vec3::ZERO, raced: false }];
        let mut c = Cruise::new(Tune { activation_radius: 35.0, ..Tune::default() });
        let inside = Vec3::new(35.5, 0.0, 0.0);
        // Flashing inside at the first update: not armed yet.
        assert_eq!(c.update(&offers, inside, true), None);
        assert!(!c.armed);
        // Inside without flashing arms it; the next flash picks.
        assert_eq!(c.update(&offers, inside, false), None);
        assert!(c.armed);
        assert_eq!(c.update(&offers, Vec3::new(36.0, 0.0, 0.0), true), None);
        assert_eq!(c.update(&offers, inside, true), Some(7));
        assert_eq!(c.update(&offers, inside, true), None);
    }

    #[test]
    fn one_shot_time_limits_round_up_by_the_career_order() {
        let t = Tune { per_km: (80.0, 45.0), round_up: 5, min_time: 15.0, ..Tune::default() };
        // Order at the start: 80 s/km over |dx| + |dy| = 1000 + 250 m → 100 s → 20 steps → 105 s.
        assert_eq!(time_limit(&t, Vec3::new(1000.0, 250.0, 9999.0), Vec3::ZERO, 10, 10, 200), 105.0);
        // At the last order 45 s/km: 56.25 s → 11 steps → 60 s.
        assert_eq!(time_limit(&t, Vec3::new(-1000.0, -250.0, 0.0), Vec3::ZERO, 200, 10, 200), 60.0);
        // Close by: one step, raised to the minimum.
        assert_eq!(time_limit(&t, Vec3::new(10.0, 0.0, 0.0), Vec3::ZERO, 10, 10, 200), 15.0);
    }

    /// FUN_003E5FA0: with a destination chosen on the map, or in another city, the race goes back.
    #[test]
    fn a_one_shot_race_waits_for_a_free_map() {
        for (chosen, city) in [(true, 0), (false, 1)] {
            let mut kb = Kb::new(&crate::career::Tables::default(), 0, 34, 0);
            let mut one = aside(0, 7, 2, 1);
            one.o.flags |= 4;
            one.o.r.uid = 0x21;
            kb.put_aside = vec![one];
            let mut c = Cruise::new(Tune::default());
            c.next = 0.0;
            let i = c.activate(&mut kb, 0, 1.0).unwrap();
            assert!(!c.start_one_shot(&mut kb, i, city, chosen, Vec3::X, Vec3::ZERO));
            assert_eq!((c.one_shot, c.new_target, c.timed, kb.open.len(), kb.put_aside.len(), kb.start_uid), (0, 0, false, 0, 1, 0));
        }
    }

    #[test]
    fn a_one_shot_race_runs_until_picked_or_missed() {
        let t = crate::career::Tables::default();
        let mut kb = Kb::new(&t, 0, 34, 0);
        kb.won = 4;
        let mut one = aside(0, 7, 2, 1);
        one.o.flags |= 4;
        one.o.r.uid = 0x21;
        kb.put_aside = vec![one];
        let mut c = Cruise::new(Tune::default());
        c.next = 0.0;
        let i = c.activate(&mut kb, 0, 1.0).unwrap();
        assert!(one_shot(&kb.open[i]));
        assert!(c.start_one_shot(&mut kb, i, 0, false, Vec3::new(3000.0, 0.0, 0.0), Vec3::ZERO));
        assert_eq!((c.one_shot, c.new_target, c.timed, kb.start_uid), (0x21, 0x21, true, 0x21));
        assert!(c.time_left >= 10.0);
        // Nothing activates while it runs; the next activation waits past its time.
        assert_eq!(c.activate(&mut kb, 0, 1000.0), None);
        let left = c.time_left;
        c.schedule(&mut kb, 0, 50.0, false);
        assert!(c.next >= 50.0 + left + 3.0);
        // Missed: put aside with purpose 3 until 4 + 3 races are won.
        assert!(!c.tick(&mut kb, left - 0.5));
        assert!(c.tick(&mut kb, 1.0));
        assert_eq!((c.one_shot, c.timed, c.time_left), (0, false, 0.0));
        assert_eq!((kb.open.len(), kb.put_aside[0].purpose, kb.put_aside[0].min_won), (0, 3, 7));
        // Another city's one-shot race is put aside at once.
        kb.put_aside[0].purpose = 2;
        kb.put_aside[0].o.r.city = 1;
        let i = c.activate(&mut kb, 0, 2000.0).unwrap();
        assert!(!c.start_one_shot(&mut kb, i, 0, false, Vec3::ZERO, Vec3::ZERO));
        assert_eq!((c.one_shot, kb.put_aside.len(), kb.put_aside[0].purpose), (0, 1, 3));
        // Picked: made, it stays open.
        kb.put_aside[0].purpose = 2;
        kb.put_aside[0].o.r.city = 0;
        let i = c.activate(&mut kb, 0, 3000.0).unwrap();
        assert!(c.start_one_shot(&mut kb, i, 0, false, Vec3::ZERO, Vec3::ZERO));
        assert!(!c.end_one_shot(&mut kb, true, false));
        assert_eq!((kb.open.len(), c.timed), (1, false));
    }

    #[test]
    fn hookman_cars_are_the_citys_open_then_put_aside_races_with_a_cruise_name() {
        use crate::career::{HookRec, RaceRec, VehicleRec};
        let mut t = crate::career::Tables::default();
        t.races = vec![(0..6).map(|i| format!("r{i}")).collect()];
        t.vehicles = vec!["vp_a".into()];
        t.vehicle_recs = vec![VehicleRec { co_start: 0, co_end: 100, ..Default::default() }];
        t.hook_recs = vec![vec![HookRec { num_races: 3, forced: [0xFF; 4], vehicle: 0, config: "cfg".into() }]];
        let rec = |start| RaceRec { race_type: 0, total: 2, opponents: 1, laps: 1, start, difficulty_modifier: 0.0, demand: [0; 3], cutscene_mask: 0, cars: [0xFF; 4], purpose: 0xFF };
        t.recs = vec![vec![rec([0.0; 3]), rec([1.0, 2.0, 3.0])]];
        t.linkage = vec![vec![[0, 5, 0]]];
        t.linkage_index = vec![vec![(0, 0)]];
        let mut kb = Kb::new(&t, 0, 34, 0);
        kb.p.career_order = 50;
        kb.open.clear();
        kb.put_aside.clear();
        let mut follow = race(1, 0, 0);
        follow.cruise_name = 3;
        follow.flags = 1;
        follow.r.hookman = 0;
        let mut other_city = race(2, 1, 0);
        other_city.cruise_name = 3;
        let no_name = race(3, 0, 0);
        kb.open = vec![follow, other_city, no_name];
        let mut to_start = aside(0, 1, 2, 1);
        to_start.o.r.uid = 4;
        to_start.o.cruise_name = 4;
        to_start.o.flags = 2;
        let mut purpose_3 = aside(0, 1, 3, 1);
        purpose_3.o.cruise_name = 4;
        kb.put_aside = vec![purpose_3, to_start];
        let cars = hookman_cars(&t, &kb, 0);
        assert_eq!(cars.iter().map(|c| c.uid).collect::<Vec<_>>(), vec![1, 4]);
        assert_eq!((cars[0].cruise.as_str(), cars[0].follow.as_deref(), cars[0].mode, cars[0].start), ("r3", Some("r5"), 0, None));
        assert_eq!((cars[0].vehicle.as_deref(), cars[0].config.as_deref(), cars[0].upgrade), (Some("vp_a"), Some("cfg"), 0.5));
        assert_eq!((cars[1].cruise.as_str(), cars[1].follow.as_deref(), cars[1].mode, cars[1].start), ("r4", None, 1, Some(Vec3::new(1.0, 2.0, 3.0))));
    }
}

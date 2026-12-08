//! The career cruise's race offers (race type 1 `find_hook`, class 0x630120, constructor FUN_003E5398 named
//! `careercruise`; race.md "Career cruise"): every open race of the session's city gets one of the race's 16
//! checkpoints at its `.loc` start beacon, and flashing the headlights inside one picks the race.

use glam::Vec3;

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
    /// `Min/MaxDelayForFirstRaceActivation` +0x12E0 / +0x12E4 (8, 12), `Min/MaxDelayForRaceActivation` +0x12E8 /
    /// +0x12EC (15, 45), `Min/MaxDelayForOneShotRace` +0x12F0 / +0x12F4 (180, 240).
    pub first: (f32, f32),
    pub delay: (f32, f32),
    pub one_shot: (f32, f32),
}

impl Default for Tune {
    fn default() -> Tune {
        Tune { activation_radius: 8.0, first: (8.0, 12.0), delay: (15.0, 45.0), one_shot: (180.0, 240.0) }
    }
}

impl Tune {
    pub fn load(t: &mc3_assets::tune::Tune) -> Tune {
        let d = Tune::default();
        let pair = |k: &str, (lo, hi): (f32, f32)| (t.f32(&format!("MinDelayFor{k}"), lo), t.f32(&format!("MaxDelayFor{k}"), hi));
        Tune {
            activation_radius: t.f32("RaceActivationRadius", d.activation_radius),
            first: pair("FirstRaceActivation", d.first),
            delay: pair("RaceActivation", d.delay),
            one_shot: pair("OneShotRace", d.one_shot),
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

/// A shown race offer: the open race's uid (record +0x00) and its marker position (the city's race record +0x14).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    pub uid: u16,
    pub start: Vec3,
}

/// FUN_003E5B48's marker loop over the knowledge base's open races (+0xA58, FUN_004C7CF8) with no hookman chased
/// (race +0x12C8 / +0x12CC = −1): a race of the session's city `city` (record +0x04) is shown when FUN_003E8848
/// finds no hookman car for it and it is no side quest of another vehicle class (`SideQuestIdx` +0x06 < 0, or equal to the class of the
/// player's car, DAT_006E0170 + vehicle · 0x1C + 8). The marker (FUN_003E62F0) sits at the start beacon of the
/// race's `.loc` record (DAT_00619D4C + city · 0x4C, +0x20 records of 0x30 bytes, +0x14). More races than markers are
/// not shown (the original writes past its 16 records; the knowledge base's limits keep it lower). FUN_003E8848 is −1
/// for a race whose `HookmanIdx` +0x05 is −1 and also for a hookman race none of the race's hookman cars (+0x134C)
/// carries; the port spawns no hookman cars, and keeps hookman races off the markers as the original does with its
/// cars present (the conservative choice; their chase is open, G-04).
pub fn offers(open: &[OpenRace], city: i8, class: i32, starts: &[[f32; 3]]) -> Vec<Offer> {
    open.iter()
        .filter(|o| o.r.city == city && o.r.hookman == -1 && (o.r.side_quest < 0 || o.r.side_quest as i32 == class))
        .filter_map(|o| starts.get(o.r.race as usize).map(|s| Offer { uid: o.r.uid, start: Vec3::from_array(*s) }))
        .take(MARKERS)
        .collect()
}

/// The class's per-race state the pick reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
}

impl Cruise {
    pub fn new(tune: Tune) -> Cruise {
        Cruise { tune, armed: false, picked: false, next: 0.0, exhausted: false, scheduled: false, shown: None }
    }

    /// FUN_003E6628(race, first): the next activation at `now` + a draw from the knowledge base's seed (+0xAE4, the
    /// MSVC step) in the delay range: the one-shot range when the next candidate is a one-shot race of the session's
    /// city, else the first range at the set-up and the activation range after one. (A running one-shot race,
    /// +0x1314, would hold it past its end: not ported.)
    pub fn schedule(&mut self, kb: &mut Kb, city: i8, now: f32, first: bool) {
        let one = candidate(&kb.put_aside, city).is_some_and(|i| one_shot(&kb.put_aside[i].o) && kb.put_aside[i].o.r.city == city);
        let (lo, hi) = if one { self.tune.one_shot } else if first { self.tune.first } else { self.tune.delay };
        kb.seed = kb.seed.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        let r = ((kb.seed >> 16) & 0x7FFF) as f32 * 3.051_757_8e-5;
        self.next = now + lo + r * (hi - lo);
    }

    /// FUN_003E67B0 (with no one-shot race running, +0x1314, and FUN_003E97A0 clear: no hookman chased and no hookman
    /// car, which the port does not spawn) then FUN_004C7F50: once `now` passes the next activation the candidate is
    /// reopened (its open index); with none left the activations stop (+0x12DC). A one-shot candidate is not
    /// activated here (its timed run to the start, FUN_003E5FA0, is not ported): the schedule is drawn again.
    pub fn activate(&mut self, kb: &mut Kb, city: i8, now: f32) -> Option<usize> {
        if self.exhausted || self.next >= now {
            return None;
        }
        let Some(i) = candidate(&kb.put_aside, city) else {
            self.exhausted = true;
            return None;
        };
        if one_shot(&kb.put_aside[i].o) {
            self.schedule(kb, city, now, false);
            return None;
        }
        Some(kb.reopen(i))
    }

    /// One update (vt+0x3C) for the player's car at `car` with the headlights held (`flashing`, the car's +0x13E
    /// that FUN_002F7608 writes): FUN_003DC418 tests each shown marker in order only while flashing (FUN_003DC4A0:
    /// horizontal distance ≤ radius + 0.9, −1 < dy < 300); the first hit picks its race when armed. Returns the
    /// picked uid.
    pub fn update(&mut self, offers: &[Offer], car: Vec3, flashing: bool) -> Option<u16> {
        let mut inside = false;
        let mut picked = None;
        for (i, o) in offers.iter().enumerate() {
            if self.picked || picked.is_some() || !flashing {
                continue;
            }
            let cp = Checkpoint { position: o.start, height: HEIGHT, radius: self.tune.activation_radius };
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let uids = |class| offers(&list, 0, class, &starts).iter().map(|o| o.uid).collect::<Vec<_>>();
        assert_eq!(uids(0), vec![1, 5]);
        assert_eq!(uids(4), vec![1, 4, 5]);
        assert_eq!(offers(&list, 0, 4, &starts)[1].start, Vec3::new(5.0, 0.0, 6.0));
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
        let offers = [Offer { uid: 7, start: Vec3::ZERO }];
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
}

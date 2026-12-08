//! The career cruise's race offers (race type 1 `find_hook`, class 0x630120, constructor FUN_003E5398 named
//! `careercruise`; race.md "Career cruise"): every open race of the session's city gets one of the race's 16
//! checkpoints at its `.loc` start beacon, and flashing the headlights inside one picks the race.

use glam::Vec3;

use crate::kb::OpenRace;
use crate::race::{Checkpoint, hit};

/// The checkpoints FUN_003E5620 allocates for the class (race +0x24 = 16, +0x28 the 0x140-byte records).
pub const MARKERS: usize = 16;

/// The checkpoint height FUN_003E6DE0 gives every marker (+0x11C = 300).
const HEIGHT: f32 = 300.0;

/// `tune/race/careercruise.race`'s `race` block (FUN_003E9A18) as far as the port reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    /// `RaceActivationRadius` +0x1394 (the constructor's 8): the markers' radius +0x124 (FUN_003E6DE0).
    pub activation_radius: f32,
}

impl Default for Tune {
    fn default() -> Tune {
        Tune { activation_radius: 8.0 }
    }
}

impl Tune {
    pub fn load(t: &mc3_assets::tune::Tune) -> Tune {
        Tune { activation_radius: t.f32("RaceActivationRadius", Tune::default().activation_radius) }
    }
}

/// A shown race offer: the open race's uid (record +0x00) and its marker position (the city's race record +0x14).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    pub uid: u16,
    pub start: Vec3,
}

/// FUN_003E5B48's marker loop over the knowledge base's open races (+0xA58, FUN_004C7CF8) with no hookman chased
/// (race +0x12C8 / +0x12CC = −1): a race of the session's city `city` (record +0x04) is shown when FUN_003E8848
/// finds no hookman car for it (its `HookmanIdx` +0x05 is −1, or no hookman car of the race has it: the port spawns
/// none) and it is no side quest of another vehicle class (`SideQuestIdx` +0x06 < 0, or equal to the class of the
/// player's car, DAT_006E0170 + vehicle · 0x1C + 8). The marker (FUN_003E62F0) sits at the start beacon of the
/// race's `.loc` record (DAT_00619D4C + city · 0x4C, +0x20 records of 0x30 bytes, +0x14). More races than markers are
/// not shown (the original writes past its 16 records; the knowledge base's limits keep it lower).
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
    /// The port's log: the offer count last logged.
    pub shown: Option<usize>,
}

impl Cruise {
    pub fn new(tune: Tune) -> Cruise {
        Cruise { tune, armed: false, picked: false, shown: None }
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

    #[test]
    fn a_flash_inside_a_marker_picks_once_armed() {
        let offers = [Offer { uid: 7, start: Vec3::ZERO }];
        let mut c = Cruise::new(Tune { activation_radius: 35.0 });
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

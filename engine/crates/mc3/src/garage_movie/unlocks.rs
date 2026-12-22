//! How many rows of a visual parts list the career has opened (FUN_00329B20, used by FUN_0032A098). The status arrays
//! stored in the movies are samples: the game overwrites them when a list is entered.
use super::*;

/// FUN_00324D38: the rule prefix of a vehicle class (0x619A40 index).
fn class_name(class: i32) -> &'static str {
    match class {
        0 => "Culture",
        1 => "SUV_Truck",
        2 => "High_End_Culture",
        3 => "Luxury_Sedan",
        4 => "Classic_Muscle",
        5 => "Chopper",
        6 => "Sport_Bike",
        7..=10 => "Specialty",
        _ => "",
    }
}

const CHOPPER: i32 = 5;

/// The share of a list that is open. `open` answers for a named GENERIC rule (FUN_004D4260).
pub(super) struct Unlocks<F: Fn(&str) -> bool> {
    class: i32,
    bike: bool,
    open: F,
}

impl<F: Fn(&str) -> bool> Unlocks<F> {
    /// Body parts: all rows once `<class><part>` is won, else 0.8 of them.
    pub(super) fn part(&self, part: &str) -> f32 {
        if part.is_empty() { 1.0 } else { Self::most((self.open)(&format!("{}{part}", class_name(self.class)))) }
    }

    pub(super) fn named(&self, rule: &str) -> bool {
        (self.open)(rule)
    }

    pub(super) fn plates(&self) -> f32 {
        Self::most((self.open)("RockstarPlates"))
    }

    fn most(open: bool) -> f32 {
        if open { 1.0 } else { 0.8 }
    }

    /// Cars open a vinyl group as a whole (`<group>_Vinyls`). A bike's one list is always open.
    pub(super) fn vinyls(&self, group: &str) -> f32 {
        if self.bike || (self.open)(&format!("{group}_Vinyls")) { 1.0 } else { 0.0 }
    }

    /// A group of the Rider menu (FUN_00329870).
    pub(super) fn rider_group(&self, group: &str) -> bool {
        (self.open)(&format!("Rider_{group}"))
    }

    /// The outfits of a rider group: the second share needs either rule, the whole list both.
    pub(super) fn rider_skins(&self) -> f32 {
        let won = ["Rider_Skins1", "Rider_Skins2"].iter().filter(|r| (self.open)(r)).count();
        [0.35, 0.7, 1.0][won]
    }

    /// Rims open by the number of rules won. None won also gives the whole list: no test covers it.
    pub(super) fn rims(&self) -> f32 {
        let (prefix, shares): (_, &[f32]) = match (self.bike, self.class) {
            (false, _) => ("Rims", &[0.32, 0.42, 0.51, 0.57, 0.67, 0.72, 0.78, 0.91, 1.0]),
            (true, CHOPPER) => ("ChopperRims", &[0.33, 0.67, 1.0]),
            (true, _) => ("SportBikeRims", &[0.53, 1.0]),
        };
        let won = (0..shares.len()).filter(|i| (self.open)(&format!("{prefix}{i}"))).count();
        won.checked_sub(1).map_or(1.0, |i| shares[i])
    }
}

/// The rows below this one are open.
pub(super) fn open_rows(len: usize, share: f32) -> usize {
    (len as f32 * share) as usize
}

impl App {
    /// The shown car's unlocks. Without a career everything is open.
    pub(super) fn visual_unlocks(&self) -> Unlocks<impl Fn(&str) -> bool + '_> {
        let record = self.career.as_ref().and_then(|c| c.t.vehicle_recs.get(self.game.vehicle_id? as usize));
        Unlocks {
            class: record.map_or(-1, |r| r.class),
            bike: self.game.car.as_ref().is_some_and(|c| c.wheel_count() == 2),
            // An unregistered name is open; a registered one needs its rule.
            open: |name: &str| self.career.as_ref().is_none_or(|c| c.t.generic(name).is_none_or(|id|
                c.u.is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::GENERIC), id, false))),
        }
    }
}

#[test]
fn shares_follow_the_rules_won() {
    let of = |class, bike, won: &'static [&'static str]| Unlocks { class, bike, open: move |n: &str| won.contains(&n) };
    let muscle = of(4, false, &["Classic_Musclehood", "Rims0", "Rims1", "Flames_Vinyls"]);
    assert_eq!((muscle.part("hood"), muscle.part("skirt"), muscle.part("")), (1.0, 0.8, 1.0));
    assert_eq!((muscle.rims(), muscle.vinyls("Flames"), muscle.vinyls("Wild")), (0.42, 1.0, 0.0));
    assert_eq!(muscle.plates(), 0.8);
    assert_eq!(of(4, false, &[]).rims(), 1.0);
    assert_eq!(of(5, true, &["ChopperRims0", "ChopperRims1"]).rims(), 0.67);
    assert_eq!(of(6, true, &["SportBikeRims0"]).rims(), 0.53);
    let rider = of(6, true, &["Rider_Mary", "Rider_Skins1"]);
    assert_eq!((rider.rider_group("Mary"), rider.rider_group("CJ")), (true, false));
    assert_eq!([open_rows(3, of(6, true, &[]).rider_skins()), open_rows(3, rider.rider_skins())], [1, 2]);
    // The Bel Air's fifteen hoods: three stay shut.
    assert_eq!([open_rows(15, 0.8), open_rows(15, 1.0), open_rows(11, 0.8)], [12, 15, 8]);
}

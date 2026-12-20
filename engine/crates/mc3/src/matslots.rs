//! The physics material manager's slots past the listed materials (DAT_00618880, traffic.md "Contact material").
//!
//! The manager belongs to the loaded city (FUN_002C2988 from FUN_001A8E70). A race's load adds, each into the first
//! free slot (FUN_003A4010): the run-time traffic pools' own materials (FUN_0021F988), one per AI car type
//! (FUN_002E4288 loads a shared type once), one per local player's car. The packed traffic pools never add theirs: their
//! boxes keep the packer's id, 29 + the pool's place, and so meet whatever stands in that slot. A race's unload nulls
//! its slots (FUN_003A40D0) without lowering the count.

/// A material's friction and elasticity (+0x28 / +0x2C).
pub type Values = (f32, f32);

/// The first slot after `default` and the 28 others of `physicslist.txt`, and the first packed pool's id.
pub const FIRST: u32 = 29;

/// Whose material a slot holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Owner {
    /// A run-time pool (its index in the traffic's models).
    Pool(usize),
    /// A car type's shared material, or a local player's own: the index in [`Slots::cars`].
    Car(usize),
}

#[derive(Clone, Debug, Default)]
pub struct Slots {
    owners: Vec<Owner>,
    /// The manager's count less [`FIRST`]: the most slots used since the city was loaded.
    count: usize,
    /// The car materials' present values (FUN_002DF0C8 writes them each step), and which racers have each: None is the
    /// first player, Some(k) the k-th opponent.
    cars: Vec<(Values, Vec<Option<usize>>)>,
}

impl Slots {
    /// A race's slots. `kept`: the count left by the city's earlier loads. `pools`: the run-time pools in density row
    /// order. `ai`: each AI car's index, type and values, in racer order. `players`: the local players'.
    pub fn race(kept: usize, pools: &[usize], ai: &[(usize, &str, Values)], players: &[(Option<usize>, Values)]) -> Slots {
        let mut s = Slots { owners: pools.iter().map(|&p| Owner::Pool(p)).collect(), count: kept, cars: Vec::new() };
        let mut types: Vec<&str> = Vec::new();
        for &(k, vp, v) in ai {
            match types.iter().position(|t| t.eq_ignore_ascii_case(vp)) {
                Some(i) => s.cars[i].1.push(Some(k)),
                None => {
                    types.push(vp);
                    s.cars.push((v, vec![Some(k)]));
                }
            }
        }
        s.cars.extend(players.iter().map(|&(k, v)| (v, vec![k])));
        s.owners.extend((0..s.cars.len()).map(Owner::Car));
        s.count = s.count.max(s.owners.len());
        s
    }

    /// The count to keep while the city stays loaded.
    pub fn count(&self) -> usize {
        self.count
    }

    /// FUN_002DF0C8 wrote these racers' materials this step, in this order: the last car of a type has the say.
    pub fn write(&mut self, written: impl IntoIterator<Item = (Option<usize>, Values)>) {
        for (k, v) in written {
            if let Some(c) = self.cars.iter_mut().find(|c| c.1.contains(&k)) {
                c.0 = v;
            }
        }
    }

    /// The racers that share a material, with its values.
    pub fn shared(&self) -> impl Iterator<Item = (usize, Values)> + '_ {
        self.cars.iter().filter(|c| c.1.len() > 1).flat_map(|c| c.1.iter().flatten().map(move |&k| (k, c.0)))
    }

    /// The material a packed pool's id finds (FUN_003A3FD8): the slot's; nothing in a slot left empty, which the contact
    /// takes as friction and elasticity 0 (FUN_004DD248); slot 0 `default` past the count. `pool`: a run-time pool's
    /// values.
    pub fn packed(&self, id: u32, pool: impl Fn(usize) -> Values) -> Values {
        let default = crate::carsim::surface::Surface::default_surface();
        let Some(i) = id.checked_sub(FIRST).map(|i| i as usize) else { return (default.friction, default.elasticity) };
        match self.owners.get(i) {
            Some(&Owner::Pool(p)) => pool(p),
            Some(&Owner::Car(c)) => self.cars[c].0,
            None if i < self.count => (0.0, 0.0),
            None => (default.friction, default.elasticity),
        }
    }
}

impl std::fmt::Display for Slots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pools = self.owners.len() - self.cars.len();
        write!(f, "{pools} traffic pools, {} cars, {} empty", self.cars.len(), self.count - self.owners.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POOL: fn(usize) -> Values = |p| (0.25 + p as f32, 0.4);

    /// Run-time pools, then one slot per AI type, then each player's car; slot 0 past the end.
    #[test]
    fn slots_fill_in_load_order() {
        let ai = [(0, "vp_a", (0.1, 0.0)), (1, "vp_b", (0.2, 0.0)), (2, "VP_A", (0.1, 0.0))];
        let s = Slots::race(0, &[5], &ai, &[(None, (0.3, 0.0)), (Some(3), (0.4, 0.0))]);
        let got: Vec<f32> = (29..35).map(|id| s.packed(id, POOL).0).collect();
        assert_eq!(got, [5.25, 0.1, 0.2, 0.3, 0.4, 1.0]);
        assert_eq!(s.packed(34, POOL), (1.0, 0.1));
        assert_eq!(s.count(), 5);
    }

    /// A smaller race in the same city leaves null slots, which have no friction.
    #[test]
    fn freed_slots_are_empty() {
        let s = Slots::race(3, &[], &[], &[(None, (0.3, 0.1))]);
        assert_eq!([29, 30, 31, 32].map(|id| s.packed(id, POOL)), [(0.3, 0.1), (0.0, 0.0), (0.0, 0.0), (1.0, 0.1)]);
        assert_eq!(s.count(), 3);
    }

    /// The last car of a type to run its update sets the type's material.
    #[test]
    fn a_shared_type_takes_its_last_car() {
        let ai = [(0, "vp_a", (0.1, 0.0)), (1, "vp_b", (0.2, 0.0)), (2, "vp_a", (0.1, 0.0))];
        let mut s = Slots::race(0, &[], &ai, &[(None, (0.3, 0.0))]);
        s.write([(None, (0.5, 0.0)), (Some(0), (0.6, 0.0)), (Some(2), (0.7, 0.1))]);
        assert_eq!(s.shared().collect::<Vec<_>>(), [(0, (0.7, 0.1)), (2, (0.7, 0.1))]);
        assert_eq!([29, 30, 31].map(|id| s.packed(id, POOL).0), [0.7, 0.2, 0.5]);
    }
}

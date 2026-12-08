//! The race's pickup records at run time (G-10; abilities.md "Pickup records"): the manager at race +0x80 built at
//! the race load (FUN_00550F00: the `.rac` records, FUN_005525C0, then the grid and the type mask FUN_00550FA0),
//! reset at the race start (FUN_003DEAB8 → race vt+0xA4 FUN_003DCFF0 → FUN_00550E90) and updated by the race update
//! (FUN_003DD188 → FUN_00551188): each local player's car, then each opponent's from the last, picks up at most one
//! record (FUN_005512B0 / FUN_00551680 → FUN_00551500), then every record's timer runs (FUN_00551240 → vt+0x0C
//! FUN_00551F58).
//!
//! Not ported: the records the race builds along its checkpoints when it has none of its own (FUN_00550F58 →
//! FUN_005527A0, from FUN_003EB558 / FUN_003F3308), the drawn pickups (vt+0x28 FUN_00552258), the network path
//! (DAT_00619D5C +0x10 ≥ 0), `ResetOnLap` and the held powerup's effects and use (G-10).

use crate::propglow::Grid;
use glam::Vec3;
use mc3_assets::race::PowerUp;

/// +0x0C with no type: the empty draw (FUN_00552188) and the empty holder (vehicle +0x44 → +0x3C).
pub const NONE: u32 = 0x10;
/// +0x3E: the type count the draw goes round.
const TYPES: u32 = 15;
/// Bits FUN_00550FA0 always clears: `Decoy` (12), `Guns` (13), `Missile` (14).
const ALWAYS_OFF: [u32; 3] = [12, 13, 14];

#[derive(Clone, Debug, PartialEq)]
pub struct Pickup {
    /// +0x1C, +0x28, +0x30 (the second radius squared).
    pub position: Vec3,
    pub height: f32,
    pub reach2: f32,
    /// +0x08 and the timer's interval +0x18 (FUN_00552230).
    pub interval: f32,
    /// +0x38: the types it can hand out.
    pub bits: u32,
    /// +0x0C: the type it hands out next.
    pub kind: u32,
    /// +0x10: 0 waiting, 1 available, 2 (reset by the update to 0), 3 gone.
    pub state: u32,
    /// +0x14: the clock time the wait ends.
    pub timer: f32,
    /// +0x44: the next record in its grid cell.
    next: Option<usize>,
}

impl Pickup {
    /// FUN_00552188: from `r` mod 15, the first type whose bit is set going round, else [`NONE`].
    fn draw(&mut self, r: u32) {
        let start = r % TYPES;
        self.kind = (start..start + TYPES).map(|i| i % TYPES).find(|&t| self.bits & 1 << t != 0).unwrap_or(NONE);
    }

    /// FUN_005520F8 (after a pickup): the timer restarts (FUN_00551C88: clock + interval) and the record waits, or
    /// is gone for good with a negative `SpawnInterval`.
    fn taken(&mut self, now: f32) {
        self.timer = self.interval + now;
        self.state = if self.interval < 0.0 { 3 } else { 0 };
    }

    /// FUN_00551FF8 (state vt+0x10): the car's position now (vehicle +0x18 → +0x34..) is within [y − 1, y + height]
    /// of the record's and inside the radius in (x, z), and it was not inside before the step (car +0x68 → +0x44).
    pub fn reached(&self, before: Vec3, now: Vec3) -> bool {
        if !(self.position.y <= now.y + 1.0 && now.y <= self.position.y + self.height) {
            return false;
        }
        let d2 = |p: Vec3| (self.position.x - p.x).powi(2) + (self.position.z - p.z).powi(2);
        d2(now) < self.reach2 && self.reach2 < d2(before)
    }
}

/// A racer's side of the pickup: its nitro (car +0x180: charges +0x12 and their cap +0x0E) and its holder's type
/// (vehicle +0x44 → +0x3C).
pub struct Racer<'a> {
    pub before: Vec3,
    pub now: Vec3,
    pub nitro: Option<(&'a mut i32, i32)>,
    pub held: &'a mut u32,
}

/// What a pickup handed out, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub racer: usize,
    pub record: usize,
    pub kind: u32,
}

pub struct Pickups {
    pub list: Vec<Pickup>,
    /// +0x0C: one list per 2 × 2 block of 40 m cells (+0x10 = (cells + 3) >> 2 of them, +0x14 = (columns + 1) >> 1
    /// a row).
    heads: Vec<Option<usize>>,
    width: i32,
    grid: Grid,
}

impl Pickups {
    /// FUN_00550F00 (from the race load FUN_003D49D0): the `.rac` records, a `Powerup` one kept only with the
    /// session's power-ups option (FUN_00552DF0); then FUN_00550FA0(manager, swap, nitro) files each record at the
    /// head of its block's list and clears the types the session does not allow: `+1 Nitro` (0) unless `nitro`,
    /// `SwapPosition` (3) unless `swap`, and always 12..14. Every record starts in state 1 with no type
    /// (FUN_00551D88 → FUN_00551D50 before the bits are read) until the race start's [`Pickups::reset`].
    pub fn new(records: &[PowerUp], powerups_on: bool, grid: Grid, swap: bool, nitro: bool) -> Pickups {
        let mut list: Vec<Pickup> = records
            .iter()
            .filter(|p| p.kind != 0 || powerups_on)
            .map(|p| Pickup {
                position: p.position,
                height: p.height,
                reach2: p.radius2 * p.radius2,
                interval: p.spawn_interval,
                bits: u32::from(p.types),
                kind: NONE,
                state: 1,
                timer: 0.0,
                next: None,
            })
            .collect();
        let width = (grid.width + 1) >> 1;
        let mut heads = vec![None; ((grid.width * grid.rows + 3) >> 2).max(0) as usize];
        for (i, p) in list.iter_mut().enumerate() {
            let (col, row) = cell(&grid, p.position);
            let b = (col >> 1) + (row >> 1) * width;
            if let Some(h) = usize::try_from(b).ok().and_then(|b| heads.get_mut(b)) {
                p.next = *h;
                *h = Some(i);
            }
            let off = ALWAYS_OFF.into_iter().chain((!nitro).then_some(0)).chain((!swap).then_some(3));
            for t in off {
                p.bits &= !(1 << t);
            }
        }
        Pickups { list, heads, width, grid }
    }

    /// FUN_00550E90: record i draws its type from i (FUN_00551D50 → FUN_00552188), becomes available and starts its
    /// timer.
    pub fn reset(&mut self, now: f32) {
        for (i, p) in self.list.iter_mut().enumerate() {
            p.draw(i as u32);
            p.state = 1;
            p.timer = p.interval + now;
        }
    }

    /// FUN_00551188 offline: each racer in turn (`racers`: the local players, then the opponents from the last)
    /// takes at most one record, then each record's state update runs. `rand` is the shared seed DAT_006D5550's
    /// step.
    pub fn update(&mut self, now: f32, racers: &mut [Racer], rand: &mut dyn FnMut() -> u32) -> Vec<Taken> {
        let mut out = Vec::new();
        for (k, r) in racers.iter_mut().enumerate() {
            if let Some(t) = self.pick(now, r, rand) {
                out.push(Taken { racer: k, ..t });
            }
        }
        // FUN_00551240 → vt+0x0C FUN_00551F58: a waiting record whose timer is up (FUN_00551C60: timer ≤ clock) is
        // available again; state 2 restarts its timer and waits.
        for p in &mut self.list {
            match p.state {
                0 if p.timer <= now => p.state = 1,
                2 => {
                    p.timer = p.interval + now;
                    p.state = 0;
                }
                _ => {}
            }
        }
        out
    }

    /// FUN_005512B0 / FUN_00551680 for one car: nothing when its nitro is full (charges ≥ cap) while the holder has
    /// a type; otherwise the records of the 2 × 2 blocks around the block holding (x + 40, z + 40) — rows then
    /// columns, each list from its head — with the holder full only `+1 Nitro` ones (+0x0C = 0), with the nitro full
    /// only others, until one is taken (FUN_00551500). The records the race builds itself have +5 (the skip for a
    /// player record's +0x44) set; the `.rac` ones never.
    fn pick(&mut self, now: f32, r: &mut Racer, rand: &mut dyn FnMut() -> u32) -> Option<Taken> {
        let full = r.nitro.as_ref().is_some_and(|(c, cap)| *cap <= **c);
        let empty = *r.held == NONE;
        if full && !empty {
            return None;
        }
        let (col, row) = cell(&self.grid, r.now + Vec3::new(40.0, 0.0, 40.0));
        let (col, row) = (col >> 1, row >> 1);
        for z in row - 1..=row {
            for x in col - 1..=col {
                let b = z * self.width + x;
                let mut at = usize::try_from(b).ok().and_then(|b| self.heads.get(b).copied().flatten());
                while let Some(i) = at {
                    at = self.list[i].next;
                    let p = &self.list[i];
                    if (!empty && p.kind != 0) || (full && p.kind == 0) {
                        continue;
                    }
                    if p.state == 1 && p.reached(r.before, r.now) {
                        // FUN_00551500 → FUN_005518C8: the seed steps once; the record restarts, the holder gets its
                        // type (FUN_002DB538) and the next type is drawn.
                        let draw = rand();
                        let p = &mut self.list[i];
                        let kind = p.kind;
                        p.taken(now);
                        give(r, kind);
                        p.draw(draw);
                        return Some(Taken { racer: 0, record: i, kind });
                    }
                }
            }
        }
        None
    }
}

/// FUN_00257C10: the 40 m cell of a position, less the grid's origin.
fn cell(grid: &Grid, p: Vec3) -> (i32, i32) {
    ((p.x / 40.0).floor() as i32 - grid.origin.0, (p.z / 40.0).floor() as i32 - grid.origin.1)
}

/// FUN_002DB538(holder, type, not forced): `+1 Nitro` (0) adds a charge below the cap; another type goes to an
/// empty holder (its powerup's start, vt+0x10 of the list DAT_00618ADC +0x0C, and FUN_002DBE58 are G-10).
fn give(r: &mut Racer, kind: u32) {
    if kind == 0 {
        if let Some((c, cap)) = &mut r.nitro {
            if **c < *cap {
                **c += 1;
            }
        }
    } else if *r.held == NONE && kind != NONE {
        *r.held = kind;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Grid {
        Grid { width: 64, rows: 62, origin: (-33, -34) }
    }

    fn record(x: f32, z: f32, types: u16, interval: f32) -> PowerUp {
        PowerUp { position: Vec3::new(x, 0.0, z), height: 3.0, types, spawn_interval: interval, ..PowerUp::default() }
    }

    #[test]
    fn mask_and_reset_draw() {
        let recs = [record(0.0, 0.0, 0x7FFF, 5.0), record(10.0, 0.0, 0b1001, 5.0), record(20.0, 0.0, 1, 5.0)];
        assert!(Pickups::new(&recs, false, grid(), true, true).list.is_empty(), "Powerup records need the option");
        let mut p = Pickups::new(&recs, true, grid(), false, false);
        assert_eq!(p.list[0].bits, 0x7FFF & !(1 << 12 | 1 << 13 | 1 << 14 | 1 | 1 << 3));
        assert!(p.list.iter().all(|r| r.kind == NONE && r.state == 1));
        p.reset(2.0);
        // Record i draws from i: record 0 from 0 finds bit 1, record 1 has no bit left, record 2 none.
        assert_eq!([p.list[0].kind, p.list[1].kind, p.list[2].kind], [1, NONE, NONE]);
        assert_eq!(p.list[0].timer, 7.0);
    }

    #[test]
    fn pickup_gives_a_charge_and_respawns() {
        let recs = [record(100.0, 50.0, 1, 4.0)];
        let mut p = Pickups::new(&recs, true, grid(), false, true);
        p.reset(0.0);
        assert_eq!(p.list[0].kind, 0);
        let (mut charges, mut held) = (1, NONE);
        let draws = std::cell::Cell::new(0);
        let mut rand = || {
            draws.set(draws.get() + 1);
            7
        };
        // Already inside before the step: no pickup.
        let mut r = [Racer { before: Vec3::new(100.5, 0.0, 50.0), now: Vec3::new(100.0, 0.0, 50.0), nitro: Some((&mut charges, 3)), held: &mut held }];
        assert!(p.update(1.0, &mut r, &mut rand).is_empty());
        r[0].before = Vec3::new(105.0, 0.0, 50.0);
        let t = p.update(1.0, &mut r, &mut rand);
        assert_eq!(t, vec![Taken { racer: 0, record: 0, kind: 0 }]);
        drop(r);
        assert_eq!((charges, held, draws.get()), (2, NONE, 1));
        assert_eq!((p.list[0].state, p.list[0].timer, p.list[0].kind), (0, 5.0, 0));
        let mut r: [Racer; 0] = [];
        p.update(4.9, &mut r, &mut rand);
        assert_eq!(p.list[0].state, 0);
        p.update(5.0, &mut r, &mut rand);
        assert_eq!(p.list[0].state, 1);
    }

    #[test]
    fn full_nitro_and_held_powerup_skip() {
        let recs = [record(0.0, 0.0, 1, -1.0), record(1.0, 0.0, 1 << 6, -1.0)];
        let mut p = Pickups::new(&recs, true, grid(), false, true);
        p.reset(0.0);
        assert_eq!([p.list[0].kind, p.list[1].kind], [0, 6]);
        let (mut charges, mut held) = (3, NONE);
        let mut rand = || 0;
        // Full nitro, empty holder: the nitro record is skipped and the shield (6) is held; with no interval both
        // records are gone once taken.
        let mut r = [Racer { before: Vec3::new(0.5, 0.0, 10.0), now: Vec3::new(0.5, 0.0, 0.0), nitro: Some((&mut charges, 3)), held: &mut held }];
        let t = p.update(0.0, &mut r, &mut rand);
        assert_eq!(t, vec![Taken { racer: 0, record: 1, kind: 6 }]);
        drop(r);
        assert_eq!((charges, held, p.list[1].state), (3, 6, 3));
        // Full and holding: nothing is tested.
        let mut r = [Racer { before: Vec3::new(0.0, 0.0, 10.0), now: Vec3::ZERO, nitro: Some((&mut charges, 3)), held: &mut held }];
        assert!(p.update(0.0, &mut r, &mut rand).is_empty());
    }

    #[test]
    fn height_window() {
        let p = Pickup { position: Vec3::new(0.0, 10.0, 0.0), height: 2.0, reach2: 4.0, interval: 0.0, bits: 1, kind: 0, state: 1, timer: 0.0, next: None };
        let before = Vec3::new(5.0, 10.0, 0.0);
        assert!(p.reached(before, Vec3::new(0.0, 9.0, 0.0)));
        assert!(!p.reached(before, Vec3::new(0.0, 8.9, 0.0)));
        assert!(p.reached(before, Vec3::new(0.0, 12.0, 0.0)));
        assert!(!p.reached(before, Vec3::new(0.0, 12.1, 0.0)));
    }
}

//! Frenzy races (type 18, race class 0x6309D8; race.md "Frenzy"): the player's car is held at full throttle (input
//! overrides car +0x16C = 9) and fires a forced nitro every 15 s (FUN_003F8510); passing traffic cars scores (the pass
//! counter FUN_003F7A48 → race vt+0xB8 FUN_003DD030 into the racer's score +0x40); the race ends when the score reaches
//! the session's target (FUN_003F7FC0 / FUN_003F83C8) or the time runs out (the timed race's FUN_003DE548); each lap
//! raises the traffic density (FUN_003F7F30 → race vt+0xC4 FUN_003D8678).

use glam::Vec3;

/// FUN_0033EB28 (the arcade and career race set-ups, 0x33E40C / 0x34C720): session +0x2C = 100 for a frenzy race; the
/// frenzy set-up FUN_003F7640 copies it to the target +0x13E4 (0 when byte +0x13EE is set). MenuCustomRaceType's
/// `RO_Point_Limit` changes it (0, 100, 250, 500, 750, 1000); 0 (`GP_None`) leaves only the time (FUN_003F7FC0).
pub const TARGET: i32 = 100;
/// Race +0x12E0: the forced-nitro timer's restart value (FUN_003F74A0, 15.0).
pub const NITRO_PERIOD: f32 = 15.0;
/// FUN_003F7A48: a passed car is remembered this long (s), in one of 40 slots.
pub const PASS_MEMORY: f32 = 2.0;
pub const PASS_SLOTS: usize = 40;
/// FUN_003F7640: race +0x66C (the traffic density, per metre of road) at the start; FUN_003F7F30 adds 0.01 per lap
/// up to 1.
pub const START_DENSITY: f32 = 0.015;
pub const LAP_DENSITY: f32 = 0.01;
/// FUN_003F7640 → FUN_0021DD58(traffic, 10) → FUN_00502C40: DAT_0061B174 = 10 (30 by default), and FUN_00502BB8 (run
/// by every density apply too) lowers each road's +0x20 above DAT_0061B174 / 100 to it (FUN_00504210): the cap 0.1.
pub const DENSITY_CAP: f32 = 0.1;
/// FUN_003F7640: car +0x16C = 9 for every player (bit 1: brake 0, bit 8: throttle 1; FUN_002F5C90 too).
pub const INPUT_OVERRIDE: u32 = 9;

/// One frenzy race's state for the (single, local) player: the per-player record +0x12E4 (the net pass count +0xC,
/// the nitro timer +0x10), the pass memory +0x13F0 / +0x1530, the score (racer +0x40), the target +0x13E4 and the
/// density +0x66C.
#[derive(Clone, Debug)]
pub struct Frenzy {
    pub count: i32,
    pub score: i32,
    pub timer: f32,
    pub target: i32,
    pub density: f32,
    memory: [(usize, f32); PASS_SLOTS],
    /// +0x13EC: the warning is armed (set once the timer is 1 s or more, the sound stopped); +0x13ED: it is due.
    armed: bool,
    due: bool,
}

/// What one update asks of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrenzyStep {
    /// FUN_003F8510: hold the throttle (+0x16C = 9) and fire a forced nitro.
    pub nitro: bool,
    /// FUN_003F7FC0: the score reached the target; the racer finishes, winning (FUN_003F83C8 with one player).
    pub won: bool,
    /// The warning sound +0x13E8 (HUD table entry 34, `kAudSfx_NitroAlert` HUD_NITRO_ALERT): Some(false) its vt+0x20
    /// (stop) as a cycle starts, Some(true) its vt+0x10 (play) at the end of the race update once due.
    pub alert: Option<bool>,
}

impl Default for Frenzy {
    fn default() -> Self {
        Self::new()
    }
}

impl Frenzy {
    /// FUN_003F74A0 / FUN_003F7640: counts and memory cleared, the timer 0 (so the first forced nitro fires on the
    /// first update after "go"), the target from the session, the start density.
    pub fn new() -> Frenzy {
        Frenzy { count: 0, score: 0, timer: 0.0, target: TARGET, density: START_DENSITY, memory: [(usize::MAX, 0.0); PASS_SLOTS], armed: false, due: false }
    }

    /// FUN_003F7F30 on a lap that is not the finish: +0x66C += 0.01, at most 1 (then vt+0xC4 applies it to the roads).
    pub fn lap(&mut self) {
        self.density = (self.density + LAP_DENSITY).min(1.0);
    }

    /// The roads' +0x20 after the density apply and FUN_00502BB8's cap.
    pub fn road_density(&self) -> f32 {
        self.density.min(DENSITY_CAP)
    }

    /// FUN_003F7A48 for an unfinished player, one race update of `dt`. `now` / `before` are the car's position (its
    /// matrix, FUN_0051B808) and its physics instance's (car +0x68 → +0x44, a step behind), `z_row` the car's z row
    /// (its back), `traffic` the traffic cars (grid type 2) in the car's grid window (FUN_004FF1D8) as (slot, position).
    /// The pass memories count down; a car behind `now` (z · (p − now) > 0) that was ahead of `before`
    /// (z · (p − before) < 0) and is not remembered is a pass (+1, remembered 2 s in slot 0 when free, else the first
    /// free one); a remembered car ahead of `now` that was behind `before` is taken back (−1, forgotten). The net goes to
    /// the count and, through vt+0xB8, to the score (not below 0). Then the target test, and the 15 s timer: at 0 the
    /// forced nitro and the restart.
    pub fn update(&mut self, dt: f32, now: Vec3, before: Vec3, z_row: Vec3, traffic: &[(usize, Vec3)], time_left: f32) -> FrenzyStep {
        for m in &mut self.memory {
            m.1 -= dt;
        }
        let (mut gained, mut lost) = (0i32, 0i32);
        for &(id, p) in traffic {
            let ahead_now = z_row.dot(p - now);
            let ahead_before = z_row.dot(p - before);
            let remembered = self.memory.iter().position(|m| m.0 == id && 0.0 < m.1);
            match remembered {
                Some(i) if ahead_now < 0.0 && 0.0 < ahead_before => {
                    lost += 1;
                    self.memory[i].1 = 0.0;
                }
                None if 0.0 < ahead_now && ahead_before < 0.0 => {
                    gained += 1;
                    if let Some(slot) = if self.memory[0].1 <= 0.0 { Some(0) } else { (1..PASS_SLOTS).find(|&i| self.memory[i].1 <= 0.0) } {
                        self.memory[slot] = (id, PASS_MEMORY);
                    }
                }
                _ => {}
            }
        }
        let net = gained - lost;
        self.count += net;
        // FUN_003DD030: racer +0x40 += net, kept at 0 or above.
        self.score = (self.score + net).max(0);
        let mut step = FrenzyStep::default();
        // FUN_003F7FC0 (time left > 0): the target reached finishes the racer; FUN_003F83C8 with one player: won.
        if 0.0 < time_left && self.target != 0 && self.target <= self.score {
            step.won = true;
            return step;
        }
        // The timer: at 0 the forced nitro and 15 s again; below 1 s an armed warning becomes due; at 1 s or more an
        // unarmed one is armed with its sound stopped.
        self.timer -= dt;
        if self.timer <= 0.0 {
            step.nitro = true;
            self.timer = NITRO_PERIOD;
        } else if self.timer < 1.0 {
            if self.armed {
                self.armed = false;
                self.due = true;
            }
        } else if !self.armed {
            step.alert = Some(false);
            self.armed = true;
        }
        // FUN_003F78D0 after the players: a due warning plays.
        if self.due {
            self.due = false;
            step.alert = Some(true);
        }
        step
    }
}

/// FUN_004FF1D8: the object grid's cells around `at`'s cell (20 m cells from `origin`, x / z): one cell further when the
/// z row's component is at least −0.1, one back when it is at most 0.1 (so the cells behind the car, or both sides when
/// the component is near 0). Whether `other` lies in them.
pub fn in_window(origin: (f32, f32), at: Vec3, z_row: Vec3, other: Vec3) -> bool {
    let cell = |p: Vec3| (((p.x - origin.0) / 20.0) as i32, ((p.z - origin.1) / 20.0) as i32);
    let (cx, cz) = cell(at);
    let (ox, oz) = cell(other);
    let x0 = cx - i32::from(z_row.x <= 0.1);
    let x1 = cx + i32::from(-0.1 <= z_row.x);
    let z0 = cz - i32::from(z_row.z <= 0.1);
    let z1 = cz + i32::from(-0.1 <= z_row.z);
    x0.max(0) <= ox && ox <= x1 && z0.max(0) <= oz && oz <= z1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_count_once_and_can_be_taken_back() {
        let mut f = Frenzy::new();
        // The car drives along −z (z row +z); a traffic car at z = −5 is ahead of the car at the origin.
        let z = Vec3::Z;
        let car = Vec3::new(0.0, 0.0, -5.0);
        // The car moves from z = −4 to −6: the traffic car goes from ahead to behind — a pass.
        let s = f.update(0.1, Vec3::new(0.0, 0.0, -6.0), Vec3::new(0.0, 0.0, -4.0), z, &[(7, car)], 10.0);
        assert_eq!((f.count, f.score), (1, 1));
        // The first update fires the forced nitro (timer 0) and restarts the timer.
        assert!(s.nitro && f.timer == NITRO_PERIOD);
        // Passing it again while remembered does not count.
        f.update(0.1, Vec3::new(0.0, 0.0, -6.0), Vec3::new(0.0, 0.0, -4.0), z, &[(7, car)], 10.0);
        assert_eq!(f.count, 1);
        // Falling back behind it within 2 s takes the pass back.
        f.update(0.1, Vec3::new(0.0, 0.0, -4.0), Vec3::new(0.0, 0.0, -6.0), z, &[(7, car)], 10.0);
        assert_eq!((f.count, f.score), (0, 0));
        // The score never goes below 0.
        f.memory[0] = (9, 2.0);
        f.update(0.1, Vec3::new(0.0, 0.0, -4.0), Vec3::new(0.0, 0.0, -6.0), z, &[(9, car)], 10.0);
        assert_eq!((f.count, f.score), (-1, 0));
    }

    #[test]
    fn the_warning_plays_a_second_before_each_nitro() {
        let mut f = Frenzy::new();
        let (z, p) = (Vec3::Z, Vec3::ZERO);
        // First update: the nitro (timer 0) and 15 s; the next arms the warning (stop).
        assert!(f.update(0.1, p, p, z, &[], 10.0).nitro);
        assert_eq!(f.update(0.1, p, p, z, &[], 10.0).alert, Some(false));
        let mut played = None;
        for k in 0..200 {
            if f.update(0.1, p, p, z, &[], 10.0).alert == Some(true) {
                played = Some(k);
                break;
            }
        }
        // 14.9 s left after the arming step: it plays once the timer passes below 1 s (about 139 steps later).
        assert!(played.is_some_and(|k| (137..=140).contains(&k)), "{played:?}");
    }

    #[test]
    fn target_wins_and_laps_raise_the_density() {
        let mut f = Frenzy::new();
        f.score = TARGET - 1;
        let s = f.update(0.1, Vec3::new(0.0, 0.0, -6.0), Vec3::new(0.0, 0.0, -4.0), Vec3::Z, &[(1, Vec3::new(0.0, 0.0, -5.0))], 3.0);
        assert!(s.won);
        for _ in 0..200 {
            f.lap();
        }
        assert_eq!((f.density, f.road_density()), (1.0, DENSITY_CAP));
        // The window: behind the car (z row +z → cells at or after its own in z).
        assert!(in_window((0.0, 0.0), Vec3::new(50.0, 0.0, 50.0), Vec3::Z, Vec3::new(50.0, 0.0, 65.0)));
        assert!(!in_window((0.0, 0.0), Vec3::new(50.0, 0.0, 50.0), Vec3::Z, Vec3::new(50.0, 0.0, 35.0)));
    }
}

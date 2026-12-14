//! Capture the flag, trial and bomb tag (race types 10 / 11 / 15, class 0x62FFE8; G-02; race.md "Capture the
//! flag, trial and bomb tag"): one machine, over the vehicle list (DAT_0070E584: the local players, then the competing
//! AI racers), in the session's flag mode (+0x28) and team mode (+0x24).

use glam::{Mat4, Vec3};
use mc3_assets::race::PowerUp;

/// FUN_003E0C90: the pickup / delivery radius +0x1374 (x / z).
pub const RADIUS: f32 = 15.0;
/// FUN_003E0C90: the height window +0x1378 above the flag or base.
pub const HEIGHT: f32 = 300.0;
/// FUN_003E1758 / FUN_003E3258: the ground timer +0x12E0 before a flag left on the ground moves to a new spawn.
pub const GROUND_TIME: f32 = 360.0;
/// FUN_003E3258: the re-pick block +0x12EC of the racer that dropped or delivered the flag.
pub const BLOCK_TIME: f32 = 2.0;
/// FUN_002DBD58 / FUN_002DBD70: the holder cooldown +0x34 on taking the flag.
pub const COOLDOWN: f32 = 3.0;
/// The constructor's +0x1388: the next spawn's flags farther than 250 m (squared, x / z) from the chosen racer.
pub const FAR2: f32 = 62500.0;
/// FUN_003E23C8: a Stealth car within √2 m (squared 3-D distance) of the carried flag takes it.
pub const STEAL2: f32 = 2.0;
/// FUN_0033EB28: the session limit +0x2C (3 for this class) and time +0x30 (10 minutes, FUN_003E0C90 × 60).
pub const LIMIT: i32 = 3;
/// FUN_003E0C90's draw size +0x1370: the columns' inner disc radius (the outer is 1.5 times it).
pub const DRAW_SIZE: f32 = 6.0;
/// The columns FUN_003E4918 draws at most: two flags (while on the ground) and two bases.
pub const FLAG_COLUMNS: usize = 2;
pub const COLUMNS: usize = 4;
/// FUN_003CA320's styles (DAT_007141B0): a flag `ctfpickupcp` (5); base 0 `ctfdropoffcp` (6), base 1 `redcp` (7),
/// base 2 `bluecp` (8) (`activecp`, 1, when DAT_00619B00 is 4).
pub const FLAG_STYLE: usize = 5;
pub const BASE_STYLE: usize = 6;

/// The messages FUN_003E3EE8 queues (its third argument): the table 0x6607E0's texts and 0x660818's splashes.
pub const PICKUP: u8 = 0;
pub const RETURN: u8 = 1;
pub const DROP: u8 = 2;
pub const SWAP: u8 = 3;
pub const BOMB_RETURN: u8 = 5;
pub const TEXTS_YOU: [&str; 7] = ["flag_you_pickup", "flag_you_return", "flag_you_drop", "flag_you_swap", "flag_you_pickup", "flag_you_return", "detonator_you_destroyed"];
pub const TEXTS_OTHER: [&str; 7] =
    ["flag_other_pickup", "flag_other_return", "flag_other_drop", "flag_other_swap", "flag_other_pickup", "flag_other_return", "detonator_other_destroyed"];
/// 0x660818: the splash for the racer concerned; 0x660834: 20 for every other player.
pub const SPLASH_YOU: [u8; 7] = [19, 18, 20, 19, 19, 18, 18];
pub const SPLASH_OTHER: u8 = 20;

/// A spawn table entry (0x48 bytes at +0x1390): the flag points +0x00 / +0x0C / +0x18 and the base points +0x24 /
/// +0x30 / +0x3C. A `Flag` writes +0x00, +0x18, +0x24 and +0x3C (`flag`, `far`), a following `FlagReturn` +0x0C,
/// +0x24 and +0x30 (`base`); flag mode 1 rewrites +0x3C (`pair_entries`). (Every shipped race pairs its records; the
/// port takes +0x0C / +0x30 of an entry no `FlagReturn` reaches as its flag, as +0x24.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub flag: Vec3,
    pub base: Vec3,
    pub far: Vec3,
}

impl Entry {
    /// FUN_003E1758: flag k's point, entry + 0x0C · k.
    pub fn flag_point(&self, k: usize) -> Vec3 {
        if k == 1 { self.base } else { self.flag }
    }

    /// FUN_003E1758: base k's point, entry +0x24 + 0x0C · k.
    pub fn base_point(&self, k: usize) -> Vec3 {
        if k == 2 { self.far } else { self.base }
    }
}

/// One of the three flag slots (k = 0 with one flag, 1 and 2 with two).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flag {
    /// +0x1304 + 0x0C·k the flag, +0x1340[k] its spawn point.
    pub pos: Vec3,
    pub home: Vec3,
    /// +0x12D0[k] on the ground, +0x12E0[k] its timer.
    pub on_ground: bool,
    pub ground_timer: f32,
    /// +0x12F8[k] / +0x12EC[k]: the racer that may not pick it up, and for how long.
    pub blocked: Option<usize>,
    pub block_timer: f32,
    /// +0x1328[k] the carrier (its holder +0x31), +0x1334[k] its team (0 without teams), +0x12D4[k] the carry time.
    pub carrier: Option<usize>,
    pub carrier_team: i32,
    pub carry_time: f32,
}

impl Default for Flag {
    fn default() -> Self {
        Flag { pos: Vec3::ZERO, home: Vec3::ZERO, on_ground: true, ground_timer: GROUND_TIME, blocked: None, block_timer: 0.0, carrier: None, carrier_team: 0, carry_time: 0.0 }
    }
}

/// The vehicle list's racer as the rules see it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CtfRacer {
    pub pos: Vec3,
    /// Car +0x15C bit 1 (the wreck).
    pub wrecked: bool,
    /// FUN_002DB480: the holder's shot type (+0x78), `powerups::NONE` without one.
    pub shot: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ctf {
    pub entries: Vec<Entry>,
    /// +0x1384 the current entry, +0x1380 the racer the next spawn is measured from.
    pub spawn: usize,
    pub rotor: usize,
    pub flags: [Flag; 3],
    /// +0x134C / +0x1358 / +0x1364.
    pub bases: [Vec3; 3],
    /// Session +0x28 (0 classic, 1 split, 2 basewar) and the counts it gives: flags +0x1394, bases +0x1398.
    pub mode: i32,
    pub flag_count: usize,
    pub base_count: usize,
    /// +0x139E: the bases were placed (flag modes 1 / 2 place them once).
    pub first: bool,
    /// +0x12C0: session +0x24 ≠ 0 (teams); each vehicle's team (vehicle +0x30: FUN_00519B78 / FUN_00401D70).
    pub teams_on: bool,
    pub team: Vec<i32>,
    /// The holders' cooldowns +0x34 (FUN_002DAEC8 counts them down).
    pub cooldown: Vec<f32>,
    /// The racers' scores +0x40 and the teams' +0x5C4 + 0x30·team (vt+0xB8 FUN_003DD030), the limit +0x13A0.
    pub scores: Vec<i32>,
    pub team_scores: [i32; 3],
    pub limit: i32,
    /// +0x12C1.
    pub over: bool,
    /// Type 15 (+0x139C clear): no steal, the bomb's messages.
    pub bomb: bool,
    /// +0x12C8 / +0x12CC: per vehicle the older and the newer copy of its matrix (vt+0xEC: both the car's matrix at
    /// the load).
    pub saved: Vec<(Mat4, Mat4)>,
}

/// What one update did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CtfStep {
    /// FUN_003E3EE8's messages: (racer, message, flag slot).
    pub messages: Vec<(usize, u8, usize)>,
    /// FUN_003E3000 ran.
    pub over: bool,
    /// The per-vehicle steps ran (FUN_003E2930 and FUN_003E2B60): not when a ground timer moved the flags, which
    /// ends the update.
    pub vehicles: bool,
}

/// vt+0xEC FUN_003E0EF0: the spawn table from the race's pickup records in file order. A `Flag` adds an entry; a
/// `FlagReturn` sets the base of the entries from the last `Flag` on (from entry 0 when no `FlagReturn` follows the
/// last `Flag`). `skip_disabled`: DAT_00618B68's count is set (a `DisableInAIGame` record is left out).
pub fn spawn_table(records: &[PowerUp], skip_disabled: bool) -> Vec<Entry> {
    let used = |r: &&PowerUp| !(skip_disabled && r.disable_in_ai);
    let mut trailing = 0;
    for r in records.iter().filter(used) {
        match r.kind {
            1 => trailing = 0,
            2 => trailing += 1,
            _ => {}
        }
    }
    let mut out: Vec<Entry> = Vec::new();
    let mut from = 0;
    for r in records.iter().filter(used) {
        match r.kind {
            1 => {
                if trailing != 0 {
                    from = out.len();
                }
                out.push(Entry { flag: r.position, base: r.position, far: r.position });
            }
            2 => {
                for e in out.iter_mut().skip(from) {
                    e.base = r.position;
                }
            }
            _ => {}
        }
    }
    out
}

/// Flag mode 1 (vt+0xEC after the table, 0x3E1324): each entry's +0x3C in turn becomes the +0x3C of FUN_003E18F8's
/// pick: among the other entries whose +0x3C lies at least 150 m (x / z) from this entry's +0x30, the one whose
/// +0x3C distance to this entry's +0x3C is closest to this entry's +0x3C-to-+0x30 distance (entry 0 without one).
/// In place, so later entries see the earlier ones' new points.
pub fn pair_entries(e: &mut [Entry]) {
    for i in 0..e.len() {
        let me = e[i];
        let d0 = flat2(me.far, me.base).sqrt();
        let mut best = 1e6;
        let mut pick = 0;
        for (j, o) in e.iter().enumerate() {
            if j == i {
                continue;
            }
            let dj = flat2(me.far, o.far).sqrt();
            if 150.0 <= flat2(o.far, me.base).sqrt() && (dj - d0).abs() < best {
                best = (dj - d0).abs();
                pick = j;
            }
        }
        e[i].far = e[pick].far;
    }
}

/// FUN_003E3EE8's team splash (25 for a racer of team 1, else 26) for message `m` about flag `k` in flag mode `mode`;
/// none for drops (2) and the detonator (6).
pub fn team_text(team: i32, m: u8, mode: i32, k: usize) -> Option<(u8, &'static str)> {
    if m == DROP || m == 6 {
        return None;
    }
    let taken = matches!(m, PICKUP | 4 | SWAP);
    Some(if team == 1 {
        (25, match (taken, mode == 2, k == 2) {
            (true, true, true) => "red_team_has_blue_flag",
            (true, true, false) => "red_team_recovered_flag",
            (true, false, _) => "red_team_has_flag",
            (false, true, false) => "red_team_returned_red_flag",
            (false, _, _) => "HUD_for_red_team",
        })
    } else {
        (26, match (taken, mode == 2, k == 1) {
            (true, true, true) => "blue_team_has_red_flag",
            (true, true, false) => "blue_team_recovered_flag",
            (true, false, _) => "blue_team_has_flag",
            (false, true, false) => "blue_team_returned_blue_flag",
            (false, _, _) => "HUD_for_blue_team",
        })
    })
}

fn flat2(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    d.x * d.x + d.z * d.z
}

/// FUN_003E1E00 / FUN_003E1D28: within [`RADIUS`] (x / z) of `at` and above `at.y − 0.5`, below `at.y + HEIGHT`.
fn within(p: Vec3, at: Vec3) -> bool {
    flat2(p, at).sqrt() < RADIUS && at.y - 0.5 < p.y && p.y < at.y + HEIGHT
}

impl Ctf {
    /// The constructor (flag mode `mode`: 1 → one flag, two bases; 2 → two and two; else one and one), vt+0xEC (flag
    /// mode 1 pairs the entries) and the set-up FUN_003E0C90: the flags at entry 0 (FUN_003E1758(race, 0)). `team`:
    /// each vehicle's team; `teams_on`: session +0x24 ≠ 0.
    pub fn new(mut entries: Vec<Entry>, racers: usize, limit: i32, bomb: bool, mode: i32, team: Vec<i32>, teams_on: bool) -> Ctf {
        if mode == 1 {
            pair_entries(&mut entries);
        }
        let (flag_count, base_count) = match mode {
            1 => (1, 2),
            2 => (2, 2),
            _ => (1, 1),
        };
        let mut c = Ctf {
            entries,
            spawn: 0,
            rotor: 0,
            flags: [Flag::default(); 3],
            bases: [Vec3::ZERO; 3],
            mode,
            flag_count,
            base_count,
            first: false,
            teams_on,
            team,
            cooldown: vec![0.0; racers],
            scores: vec![0; racers],
            team_scores: [0; 3],
            limit,
            over: false,
            bomb,
            saved: Vec::new(),
        };
        c.place(0);
        // The set-up FUN_003E0C90 clears +0x139E again, so the start's first spawn places the bases.
        c.first = false;
        c
    }

    /// The flag slots in play: 0 with one flag, else 1 and 2.
    pub fn slots(&self) -> &'static [usize] {
        if self.flag_count < 2 { &[0] } else { &[1, 2] }
    }

    /// The bases in play: 0 with one base, else 1 and 2.
    pub fn base_slots(&self) -> &'static [usize] {
        match self.base_count {
            0 => &[],
            1 => &[0],
            _ => &[1, 2],
        }
    }

    /// Vehicle +0x30.
    pub fn team(&self, i: usize) -> i32 {
        self.team.get(i).copied().unwrap_or(0)
    }

    /// The flag racer `i` carries (its holder +0x31), if any.
    pub fn carried(&self, i: usize) -> Option<usize> {
        (0..3).find(|k| self.flags[*k].carrier == Some(i))
    }

    /// FUN_003E1758(race, s): every flag slot back on the ground at entry `s` (in flag mode 2, once the bases are
    /// placed, only the slots without a carrier), then the bases from that entry (flag modes 1 / 2 only the first
    /// time, +0x139E).
    fn place(&mut self, s: usize) {
        self.spawn = s;
        let Some(e) = self.entries.get(s).copied() else { return };
        for k in 0..3 {
            if self.mode == 2 && self.first && self.flags[k].carrier.is_some() {
                continue;
            }
            let home = e.flag_point(k);
            self.flags[k] = Flag { pos: home, home, ..Flag::default() };
        }
        if self.mode == 0 || !self.first {
            self.first = true;
            self.bases = [e.base_point(0), e.base_point(1), e.base_point(2)];
        }
    }

    /// FUN_003E1AB0: the next entry (flag mode 2 once placed: the current one). The racer index moves on to the next
    /// racer; the entries other than the current one whose flag is farther than 250 m (x / z) from that racer are
    /// counted; one of them by the draw, else the farthest.
    fn next_spawn(&mut self, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32) -> usize {
        if self.mode == 2 && self.first {
            return self.spawn;
        }
        let n = racers.len().max(1);
        let start = self.rotor;
        let mut r = self.rotor;
        loop {
            r += 1;
            self.rotor = r;
            if r == start {
                break;
            }
            if n <= r {
                self.rotor = 0;
            }
            if self.rotor < racers.len() {
                break;
            }
            r = self.rotor;
        }
        let car = racers.get(self.rotor).map_or(Vec3::ZERO, |c| c.pos);
        let mut far = 0;
        let mut best = 0;
        let mut max = 0.0;
        for (i, e) in self.entries.iter().enumerate() {
            if i == self.spawn {
                continue;
            }
            let d = flat2(e.flag, car);
            if FAR2 < d {
                far += 1;
            }
            if max < d {
                best = i;
                max = d;
            }
        }
        if far == 0 {
            return best;
        }
        let mut k = rand() % far;
        for (i, e) in self.entries.iter().enumerate() {
            if i != self.spawn && FAR2 < flat2(e.flag, car) {
                if k == 0 {
                    return i;
                }
                k -= 1;
            }
        }
        self.spawn
    }

    /// FUN_003E1688 (one machine): FUN_003E1758(race, FUN_003E1AB0).
    fn respawn(&mut self, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32) {
        let s = self.next_spawn(racers, rand);
        self.place(s);
    }

    /// vt+0x34 FUN_003E0E48 at the race start: FUN_003E1688 for flags 2, 1 and 0.
    pub fn start(&mut self, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32) {
        for _ in 0..3 {
            self.respawn(racers, rand);
        }
    }

    /// FUN_002DAEC8: the holders' cooldowns.
    pub fn cool(&mut self, dt: f32) {
        for c in &mut self.cooldown {
            if 0.0 < *c {
                *c -= dt;
            }
        }
    }

    /// vt+0xB8 FUN_003DD030: racer `i`'s score += n (not below 0), and with teams its team's by the part that
    /// stayed (not below 0).
    fn score(&mut self, i: usize, n: i32) {
        let Some(s) = self.scores.get_mut(i) else { return };
        let raw = *s + n;
        let under = raw.min(0);
        *s = raw.max(0);
        if self.teams_on {
            let t = self.team(i).clamp(0, 2) as usize;
            self.team_scores[t] = (self.team_scores[t] + n - under).max(0);
        }
    }

    /// vt+0xB4 FUN_003E3120 (one machine): racer `i` takes flag `k` (nothing once over).
    fn take(&mut self, i: usize, k: usize, step: &mut CtfStep) {
        if self.over {
            return;
        }
        if let Some(c) = self.cooldown.get_mut(i) {
            *c = COOLDOWN;
        }
        let team = if self.teams_on { self.team(i) } else { 0 };
        let f = &mut self.flags[k];
        f.on_ground = false;
        f.blocked = None;
        f.carrier = Some(i);
        f.carrier_team = team;
        step.messages.push((i, PICKUP, k));
    }

    /// FUN_003E3258: flag `k` dropped (back to its spawn point) or delivered (another team's or the one flag: a
    /// point, maybe the end, then a new spawn; with two flags the team's own flag goes back to its spawn point).
    fn release(&mut self, i: usize, k: usize, delivered: bool, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32, step: &mut CtfStep) {
        let team = self.team(i);
        let other = self.flag_count < 2 || team != k as i32;
        if delivered && other {
            self.score(i, 1);
        }
        let f = &mut self.flags[k];
        if !delivered {
            f.ground_timer = GROUND_TIME;
            f.carry_time = 0.0;
        }
        if !delivered || !other {
            f.on_ground = true;
            f.pos = f.home;
        }
        f.carrier = None;
        f.carrier_team = 0;
        f.blocked = Some(i);
        f.block_timer = BLOCK_TIME;
        if delivered && other && self.limit != 0 {
            let s = if self.teams_on { self.team_scores[team.clamp(0, 2) as usize] } else { self.scores.get(i).copied().unwrap_or(0) };
            if self.limit <= s {
                self.end(step);
            }
        }
        if other && !self.over {
            step.messages.push((i, if !delivered { DROP } else if self.bomb { BOMB_RETURN } else { RETURN }, k));
        }
        if delivered && other {
            self.respawn(racers, rand);
        }
    }

    /// vt+0xAC FUN_003E3808 → vt+0xB0 FUN_003E3970 (one machine): `b` (carrying nothing) takes the flag `a` carries;
    /// the carry time stays for the same racer or (with teams) team, else restarts.
    pub fn steal(&mut self, a: usize, b: usize, step: &mut CtfStep) -> bool {
        let Some(k) = self.carried(a) else { return false };
        if self.bomb || self.carried(b).is_some() {
            return false;
        }
        if let Some(c) = self.cooldown.get_mut(b) {
            *c = COOLDOWN;
        }
        let same = a == b || (self.teams_on && self.team(a) == self.team(b));
        let team = if self.teams_on { self.team(b) } else { 0 };
        let f = &mut self.flags[k];
        if !same {
            f.carry_time = 0.0;
        }
        f.carrier = Some(b);
        f.carrier_team = team;
        step.messages.push((b, SWAP, k));
        true
    }

    /// FUN_002DBAC0 from the contact handler: the carrier `a` touched `b` with its cooldown out and its applied
    /// powerup neither Stealth nor Shield (`a_free`).
    pub fn contact(&mut self, a: usize, b: usize, a_free: bool, step: &mut CtfStep) -> bool {
        a_free && self.cooldown.get(a).is_some_and(|c| *c <= 0.0) && self.steal(a, b, step)
    }

    /// FUN_003E3000 (one machine).
    fn end(&mut self, step: &mut CtfStep) {
        self.over = true;
        step.over = true;
    }

    /// FUN_003E22D8 for flag `k`: on the ground its timer runs down and below 0 the flags move to a new spawn (true:
    /// the update ends); else the re-pick block counts down, freeing the blocked racer at or below 0.
    fn ground(&mut self, k: usize, dt: f32, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32) -> bool {
        let f = &mut self.flags[k];
        if f.on_ground {
            f.ground_timer -= dt;
            if f.ground_timer < 0.0 {
                self.respawn(racers, rand);
                return true;
            }
        }
        if 0.0 < f.block_timer {
            f.block_timer -= dt;
        } else {
            f.blocked = None;
        }
        false
    }

    /// FUN_003E26F8 → FUN_003E1E00: racer `i` (carrying nothing) takes flag `k` on the ground when it is not blocked
    /// for it and is within reach; with two flags not its own team's flag while that is within √2 m (3-D) of its base.
    fn pickup(&mut self, i: usize, k: usize, r: &CtfRacer, step: &mut CtfStep) {
        let f = &self.flags[k];
        if !f.on_ground || self.carried(i).is_some() {
            return;
        }
        if 1 < self.flag_count && self.team(i) == k as i32 && (self.bases[k] - f.pos).length_squared() < 2.0 {
            return;
        }
        if f.blocked != Some(i) && within(r.pos, f.pos) {
            self.take(i, k, step);
        }
    }

    /// FUN_003E23C8: racer `i` carrying flag `k` moves it; a wreck drops it; at the base (k, or with two bases the
    /// carrier's team's) it is delivered; else (not bomb tag, the carrier's shot neither Stealth nor Shield) the
    /// first other racer in Stealth within √2 m takes it while the carrier's cooldown is out.
    fn carry(&mut self, i: usize, k: usize, dt: f32, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32, step: &mut CtfStep) {
        if self.flags[k].carrier != Some(i) {
            return;
        }
        let r = racers[i];
        let b = if 1 < self.base_count { self.team(i).clamp(0, 2) as usize } else { k };
        self.flags[k].pos = r.pos;
        self.flags[k].carry_time += dt;
        if r.wrecked {
            self.release(i, k, false, racers, rand, step);
        } else if within(self.flags[k].pos, self.bases[b]) {
            self.release(i, k, true, racers, rand, step);
        } else if !self.bomb && r.shot != crate::powerups::STEALTH && r.shot != crate::powerups::SHIELD {
            let pos = self.flags[k].pos;
            let free = self.cooldown.get(i).is_none_or(|c| *c <= 0.0);
            let thief = racers.iter().enumerate().find(|(j, o)| *j != i && o.shot == crate::powerups::STEALTH && (pos - o.pos).length_squared() < STEAL2 && free);
            if let Some((j, _)) = thief {
                self.steal(i, j, step);
            }
        }
    }

    /// vt+0x40 FUN_003E2E58. `timed_out`: a timed race's player-0 racer time is out.
    pub fn update(&mut self, dt: f32, racers: &[CtfRacer], timed_out: bool, rand: &mut dyn FnMut() -> u32) -> CtfStep {
        let mut step = CtfStep::default();
        if self.over {
            return step;
        }
        // FUN_003E22D8 for flag 0, or 2 then 1.
        if 0 < self.base_count {
            let order: &[usize] = if self.flag_count < 2 { &[0] } else { &[2, 1] };
            for &k in order {
                if self.ground(k, dt, racers, rand) {
                    return step;
                }
            }
        }
        step.vehicles = true;
        // FUN_003E2930: per vehicle the pickup FUN_003E26F8 and the carry FUN_003E23C8 (two flags: 2 then 1 for each).
        for (i, r) in racers.iter().enumerate() {
            if self.flag_count < 2 {
                self.pickup(i, 0, r, &mut step);
                self.carry(i, 0, dt, racers, rand, &mut step);
            } else {
                self.pickup(i, 2, r, &mut step);
                self.pickup(i, 1, r, &mut step);
                self.carry(i, 2, dt, racers, rand, &mut step);
                self.carry(i, 1, dt, racers, rand, &mut step);
            }
        }
        if timed_out {
            self.end(&mut step);
        }
        step
    }

    /// vt+0xEC's matrix copies (+0x12C8 / +0x12CC = the car's matrix), one per vehicle.
    pub fn save_poses(&mut self, poses: &[Mat4]) {
        self.saved = poses.iter().map(|m| (*m, *m)).collect();
    }

    /// FUN_003E2B60's bomb part for vehicle `i`: in bomb tag (+0x139C clear), when the damage object's static impact
    /// scale (+0x10) is above 0, the carrier gets the damage mode 1 (FUN_002D2860: impacts × 4.8 / × 10) and the
    /// others lose it (FUN_002D2888). Returns the mode to set, if any.
    pub fn bomb_mode(&self, i: usize, static_scale: f32) -> Option<bool> {
        (self.bomb && 0.0 < static_scale).then_some(self.carried(i).is_some())
    }

    /// FUN_003E2B60's respawn part for vehicle `i` with its matrix `pose`, `settled` = the car in free driving
    /// (vt+0x34) with every wheel on the ground (FUN_0025F918 = the wheel count +0x18): once the car is more than 10 m
    /// (3-D) from the newer copy, the older copy takes the newer one and becomes the car's respawn point
    /// (FUN_005611D8 with its position, the angles (0, its "zxy" yaw, 0)), and the newer copy takes `pose`.
    pub fn track(&mut self, i: usize, pose: Mat4, settled: bool) -> Option<(Vec3, f32)> {
        let (old, new) = self.saved.get_mut(i)?;
        if !settled || (new.w_axis - pose.w_axis).truncate().length_squared() <= 100.0 {
            return None;
        }
        *old = *new;
        *new = pose;
        let z = old.z_axis.truncate();
        Some((old.w_axis.truncate(), z.x.atan2(z.z)))
    }

    /// vt+0xF0 FUN_003E43D0 for racer `p` (`stealth`: a racer's applied powerup is Stealth, FUN_002DB4A0 = 4). Carrying:
    /// no base → none, one → base 0, else its team's base. Not carrying, without teams or with one flag: flag 0; else
    /// the other team's flag (team 2 → flag 1, else flag 2) while its own flag is home or carried by its own team,
    /// else its own flag (none while its carrier is in Stealth).
    pub fn point(&self, p: usize, stealth: &dyn Fn(usize) -> bool) -> Option<Vec3> {
        let team = if self.teams_on { self.team(p) } else { 0 };
        let t = team.clamp(0, 2) as usize;
        if self.carried(p).is_some() {
            return match self.base_count {
                0 => None,
                1 => Some(self.bases[0]),
                _ => Some(self.bases[t]),
            };
        }
        if !self.teams_on || self.flag_count < 2 {
            return Some(self.flags[0].pos);
        }
        match self.flags[t].carrier {
            Some(c) if self.team(c) != team => (!stealth(c)).then_some(self.flags[t].pos),
            _ => Some(if team == 2 { self.flags[1].pos } else { self.flags[2].pos }),
        }
    }

    /// vt+0x8C FUN_003E3C10 → FUN_003E3A90: the racers with the highest score (racer +0x5D for the local players).
    pub fn winners(&self) -> Vec<usize> {
        let best = self.scores.iter().copied().max().unwrap_or(0);
        (0..self.scores.len()).filter(|i| self.scores[*i] == best).collect()
    }

    /// FUN_003E3C10's team branch (+0x12C0): team 1 wins with the higher +0x5F4, team 2 with the higher +0x624, else
    /// 0 (`TIE`). None without teams.
    pub fn team_result(&self) -> Option<i32> {
        self.teams_on.then(|| match self.team_scores[1].cmp(&self.team_scores[2]) {
            std::cmp::Ordering::Greater => 1,
            std::cmp::Ordering::Less => 2,
            std::cmp::Ordering::Equal => 0,
        })
    }
}

/// FUN_003CA320's ground discs at `pos` (the model matrix: identity rows, no ground probe), local y 0.1: a 33-vertex
/// fan (centre `m_innerDiscColor1`, rim of radius `size` `m_innerDiscColor2`), then a 64-vertex strip from `size`
/// (`m_outerDiscColor1`) out to 1.5·`size` (`m_outerDiscColor2`); every colour its own alpha, written as PS2 halves.
/// Drawn additively (FUN_0052ECB8(2, 0x80)) with the checkpoint markers' circle table.
pub fn column_discs(style: &crate::markers::Style, pos: Vec3, size: f32) -> Vec<mc3_render::DynTri> {
    use crate::markers::gs_half;
    let lift = Vec3::new(0.0, 0.1, 0.0);
    let c0 = gs_half(style.inner_disc1, style.inner_disc1.w);
    let rim = gs_half(style.inner_disc2, style.inner_disc2.w);
    let o1 = gs_half(style.outer_disc1, style.outer_disc1.w);
    let o2 = gs_half(style.outer_disc2, style.outer_disc2.w);
    let table = crate::markers::circle();
    let uv = [[0.0; 2]; 3];
    let mut out = Vec::with_capacity(31 * 3);
    for w in table.windows(2) {
        let (a, b) = (pos + lift + w[0] * size, pos + lift + w[1] * size);
        out.push(mc3_render::DynTri { corners: [pos + lift, a, b], uv, colors: [c0, rim, rim] });
        let (a2, b2) = (pos + lift + w[0] * size * 1.5, pos + lift + w[1] * size * 1.5);
        out.push(mc3_render::DynTri { corners: [a, a2, b], uv, colors: [o1, o2, o1] });
        out.push(mc3_render::DynTri { corners: [b, a2, b2], uv, colors: [o1, o2, o2] });
    }
    out
}

/// FUN_003CA320's spinning `ctf_flag` over a flag column: the identity scaled by `m_iconScale` (+0x94), at the flag
/// raised by `m_iconHeight` (+0x98), turned about its y row by −2t (FUN_0023F2D0, t the game clock).
pub fn column_flag(style: &crate::markers::Style, pos: Vec3, t: f32) -> Mat4 {
    let q = glam::Quat::from_axis_angle(Vec3::Y, -2.0 * t);
    let s = style.icon_scale;
    Mat4::from_cols((q * Vec3::X * s).extend(0.0), (q * Vec3::Y * s).extend(0.0), (q * Vec3::Z * s).extend(0.0), (pos + Vec3::Y * style.icon_height).extend(1.0))
}

/// FUN_003E4A90: the bar 3 m over a carrier's car at `pos`, facing the camera (its rows `right` / `up`, the camera
/// matrix 0x70000610 / 0x70000620): two 4-vertex strips (GS colours 0x8000007F red, then 0x80007F00 green), 2 m wide
/// (±`right`) and 0.2 m high (±0.1·`up`); the green from the left edge over 2·(1 − damage / MaxDamage), none when the
/// damage is past MaxDamage. `damage`: the damage object's +0x24 over its tune's MaxDamage.
pub fn carrier_bar(pos: Vec3, right: Vec3, up: Vec3, damage: f32) -> Vec<mc3_render::DynTri> {
    let p = pos + Vec3::Y * 3.0;
    let u = up * 0.1;
    let w = if 1.0 < damage { Vec3::ZERO } else { right * (2.0 * (1.0 - damage)) };
    let red = [127.0 / 128.0, 0.0, 0.0, 1.0];
    let green = [0.0, 127.0 / 128.0, 0.0, 1.0];
    let uv = [[0.0; 2]; 3];
    let strip = |v: [Vec3; 4], c: [f32; 4]| [mc3_render::DynTri { corners: [v[0], v[1], v[2]], uv, colors: [c; 3] }, mc3_render::DynTri { corners: [v[1], v[3], v[2]], uv, colors: [c; 3] }];
    let mut out = Vec::with_capacity(4);
    out.extend(strip([p - right + u, p + right + u, p - right - u, p + right - u], red));
    out.extend(strip([p - right + u, p - right + w + u, p - right - u, p - right + w - u], green));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(kind: u8, x: f32) -> PowerUp {
        PowerUp { position: Vec3::new(x, 0.0, 0.0), kind, ..Default::default() }
    }

    fn racer(x: f32) -> CtfRacer {
        CtfRacer { pos: Vec3::new(x, 0.0, 0.0), wrecked: false, shot: crate::pickups::NONE }
    }

    #[test]
    fn flag_return_pairs() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 10.0), rec(1, 20.0), rec(2, 30.0), rec(0, 99.0)], false);
        assert_eq!(t.iter().map(|e| (e.flag.x, e.base.x)).collect::<Vec<_>>(), vec![(0.0, 10.0), (20.0, 30.0)]);
        // No FlagReturn after the last Flag: every return writes from entry 0.
        let t = spawn_table(&[rec(1, 0.0), rec(2, 10.0), rec(1, 20.0)], false);
        assert_eq!(t.iter().map(|e| (e.flag.x, e.base.x)).collect::<Vec<_>>(), vec![(0.0, 10.0), (20.0, 20.0)]);
    }

    #[test]
    fn the_next_spawn_is_far_from_the_next_racer() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 1.0), rec(1, 100.0), rec(2, 1.0), rec(1, 400.0), rec(2, 1.0), rec(1, 900.0), rec(2, 1.0)], false);
        let mut c = Ctf::new(t, 2, LIMIT, false, 0, vec![0; 2], false);
        let racers = [racer(0.0), racer(0.0)];
        // Racer 1 at 0: entries 2 and 3 are beyond 250 m; the draw 1 takes the second.
        c.respawn(&racers, &mut || 1);
        assert_eq!((c.rotor, c.spawn, c.flags[0].pos.x), (1, 3, 900.0));
        // None beyond: the farthest other entry.
        let t = spawn_table(&[rec(1, 0.0), rec(2, 1.0), rec(1, 100.0), rec(2, 1.0), rec(1, 200.0), rec(2, 1.0)], false);
        let mut c = Ctf::new(t, 2, LIMIT, false, 0, vec![0; 2], false);
        c.respawn(&[racer(100.0), racer(100.0)], &mut || 0);
        assert_eq!((c.rotor, c.spawn), (1, 2));
    }

    #[test]
    fn pick_up_carry_and_deliver() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0), rec(1, 1000.0), rec(2, 1100.0)], false);
        let mut c = Ctf::new(t, 2, 2, false, 0, vec![0; 2], false);
        let mut rand = || 0;
        let s = c.update(0.1, &[racer(20.0), racer(14.0)], false, &mut rand);
        assert_eq!((c.flags[0].carrier, s.messages.clone()), (Some(1), vec![(1, PICKUP, 0)]));
        assert_eq!((c.flags[0].pos.x, c.cooldown[1]), (14.0, COOLDOWN));
        let s = c.update(0.1, &[racer(20.0), racer(90.0)], false, &mut rand);
        assert_eq!(s.messages, vec![(1, RETURN, 0)]);
        assert_eq!((c.scores[1], c.spawn, c.flags[0].carrier, c.flags[0].on_ground), (1, 1, None, true));
    }

    #[test]
    fn a_wreck_drops_it_home() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0)], false);
        let mut c = Ctf::new(t, 1, LIMIT, false, 0, vec![0; 1], false);
        let mut rand = || 0;
        c.update(0.1, &[racer(5.0)], false, &mut rand);
        let mut r = racer(40.0);
        r.wrecked = true;
        let s = c.update(0.1, &[r], false, &mut rand);
        assert_eq!(s.messages, vec![(0, DROP, 0)]);
        let f = c.flags[0];
        assert_eq!((f.pos.x, f.blocked, f.block_timer, f.ground_timer), (0.0, Some(0), BLOCK_TIME, GROUND_TIME));
        // The block keeps racer 0 off it for 2 s.
        let s = c.update(1.0, &[racer(0.0)], false, &mut rand);
        assert!(s.messages.is_empty());
    }

    #[test]
    fn the_limit_ends_the_race() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 10.0)], false);
        let mut c = Ctf::new(t, 1, 1, false, 0, vec![0; 1], false);
        let s = c.update(0.1, &[racer(0.0)], false, &mut || 0);
        assert!(s.over && c.over);
        assert_eq!(s.messages, vec![(0, PICKUP, 0)]);
        assert_eq!(c.winners(), vec![0]);
    }

    #[test]
    fn the_ground_timer_moves_the_flag() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 10.0), rec(1, 500.0), rec(2, 10.0)], false);
        let mut c = Ctf::new(t, 1, LIMIT, false, 0, vec![0; 1], false);
        c.update(GROUND_TIME + 1.0, &[racer(2000.0)], false, &mut || 0);
        assert_eq!(c.spawn, 1);
    }

    #[test]
    fn respawn_copies_trail_by_ten_metres() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0)], false);
        let mut c = Ctf::new(t, 1, LIMIT, true, 0, vec![0; 1], false);
        let at = |x: f32| Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
        c.save_poses(&[at(0.0)]);
        assert_eq!(c.track(0, at(10.0), true), None);
        assert_eq!(c.track(0, at(11.0), false), None);
        // Past 10 m: the respawn point is the older copy (the load's), the copies move on.
        assert_eq!(c.track(0, at(11.0), true), Some((Vec3::ZERO, 0.0)));
        assert_eq!(c.track(0, at(22.0), true), Some((Vec3::new(11.0, 0.0, 0.0), 0.0)));
        // Bomb tag: the carrier's damage mode 1, cleared on the others; nothing with a zero impact scale.
        c.flags[0].carrier = Some(0);
        assert_eq!((c.bomb_mode(0, 1.0), c.bomb_mode(1, 1.0), c.bomb_mode(0, 0.0)), (Some(true), Some(false), None));
        c.bomb = false;
        assert_eq!(c.bomb_mode(0, 1.0), None);
    }

    #[test]
    fn column_and_bar_geometry() {
        let st = crate::markers::Style::default();
        let d = column_discs(&st, Vec3::new(1.0, 2.0, 3.0), DRAW_SIZE);
        assert_eq!(d.len(), 93);
        assert!((d[0].corners[1] - Vec3::new(1.0 + DRAW_SIZE, 2.1, 3.0)).length() < 1e-5);
        assert!((d[1].corners[1] - Vec3::new(1.0 + DRAW_SIZE * 1.5, 2.1, 3.0)).length() < 1e-5);
        let m = column_flag(&st, Vec3::ZERO, 0.0);
        assert_eq!((m.x_axis.x, m.w_axis.y), (st.icon_scale, st.icon_height));
        let b = carrier_bar(Vec3::ZERO, Vec3::X, Vec3::Y, 0.25);
        // Half damage left of 1: the green runs from x −1 to 0.5.
        assert!((b[2].corners[1] - Vec3::new(0.5, 3.1, 0.0)).length() < 1e-5);
        let b = carrier_bar(Vec3::ZERO, Vec3::X, Vec3::Y, 1.5);
        assert_eq!(b[2].corners[1], b[2].corners[0]);
    }

    #[test]
    fn bump_steal() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0)], false);
        let mut c = Ctf::new(t, 2, LIMIT, false, 0, vec![0; 2], false);
        let mut step = CtfStep::default();
        c.update(0.1, &[racer(0.0), racer(50.0)], false, &mut || 0);
        assert!(!c.contact(0, 1, true, &mut step));
        c.cool(COOLDOWN);
        assert!(c.contact(0, 1, true, &mut step));
        assert_eq!((c.flags[0].carrier, step.messages), (Some(1), vec![(1, SWAP, 0)]));
    }

    #[test]
    fn split_pairs_the_far_base() {
        // Entry 0: flag 0, return 100 (its +0x30); entry 1: flag 400, return 300; entry 2: flag 120 (within 150 m of
        // entry 0's return, so not a pick for it).
        let mut t = spawn_table(&[rec(1, 0.0), rec(2, 100.0), rec(1, 400.0), rec(2, 300.0), rec(1, 120.0), rec(2, 500.0)], false);
        pair_entries(&mut t);
        // Entry 0 takes entry 1's flag (the only one ≥ 150 m from 100); entry 1 (flag 400, return 300) then sees
        // entry 0's new 400 only 100 m from its return, so it takes entry 2's 120 (180 m from 300).
        assert_eq!((t[0].far.x, t[1].far.x), (400.0, 120.0));
    }

    #[test]
    fn basewar_teams_capture_the_other_flag() {
        // Mode 2: flag 1 at the return (100), flag 2 at the flag (0); base 1 at 100, base 2 at 0.
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0)], false);
        let mut c = Ctf::new(t, 2, 2, false, 2, vec![1, 2], true);
        assert_eq!((c.slots(), c.base_slots()), (&[1usize, 2][..], &[1usize, 2][..]));
        assert_eq!((c.flags[1].pos.x, c.flags[2].pos.x, c.bases[1].x, c.bases[2].x), (100.0, 0.0, 100.0, 0.0));
        let mut rand = || 0;
        // Racer 0 (team 1) at its own flag 1 (at its base): no pickup; racer 1 (team 2) at flag 1 takes it.
        let s = c.update(0.1, &[racer(100.0), racer(100.0)], false, &mut rand);
        assert_eq!(s.messages, vec![(1, PICKUP, 1)]);
        assert_eq!((c.flags[1].carrier, c.flags[1].carrier_team), (Some(1), 2));
        assert_eq!(team_text(2, PICKUP, 2, 1), Some((26, "blue_team_has_red_flag")));
        // Its point: base 2. Racer 0's: its own flag, carried by the other team.
        assert_eq!(c.point(1, &|_| false), Some(c.bases[2]));
        // Racer 1 brings it to base 2 (x 0): a point for it and team 2; flag 2 is not taken by its own team there.
        let s = c.update(0.1, &[racer(300.0), racer(5.0)], false, &mut rand);
        assert_eq!(s.messages, vec![(1, RETURN, 1)]);
        assert_eq!((c.scores[1], c.team_scores[2]), (1, 1));
        assert_eq!(c.team_result(), Some(2));
        // Mode 2 after the first placing: the same entry, flag 1 back at 100.
        assert_eq!((c.spawn, c.flags[1].pos.x, c.flags[1].on_ground), (0, 100.0, true));
    }
}

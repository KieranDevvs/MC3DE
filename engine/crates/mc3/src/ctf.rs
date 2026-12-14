//! Capture the flag, trial and bomb tag (race types 10 / 11 / 15, class 0x62FFE8; G-02; race.md "Capture the
//! flag, trial and bomb tag"): one machine, without teams, in flag mode 0 (the race set-up's default: one flag, one
//! base), over the vehicle list (DAT_0070E584: the local players, then the competing AI racers).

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
/// The columns FUN_003E4918 draws in flag mode 0: the flag (while on the ground) and the base.
pub const FLAG_COLUMNS: usize = 1;
pub const COLUMNS: usize = 2;
/// FUN_003CA320's styles (DAT_007141B0): a flag `ctfpickupcp` (5); base 0 `ctfdropoffcp` (6), base 1 `redcp` (7),
/// base 2 `bluecp` (8) (`activecp`, 1, when DAT_00619B00 is 4).
pub const FLAG_STYLE: usize = 5;
pub const BASE_STYLE: usize = 6;
pub const TIME: f32 = 600.0;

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

/// A spawn table entry (0x48 bytes at +0x1390): in flag mode 0 the flag (+0x00) and its base (+0x24, the
/// `FlagReturn`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub flag: Vec3,
    pub base: Vec3,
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
    /// +0x1304 the flag, +0x1340 its spawn point, +0x134C the base.
    pub flag: Vec3,
    pub home: Vec3,
    pub base: Vec3,
    /// +0x12D0 on the ground, +0x12E0 its timer.
    pub on_ground: bool,
    pub ground_timer: f32,
    /// +0x12F8 / +0x12EC: the racer that may not pick the flag up, and for how long.
    pub blocked: Option<usize>,
    pub block_timer: f32,
    /// +0x1328 the carrier (its holder +0x31), +0x12D4 the carry time.
    pub carrier: Option<usize>,
    pub carry_time: f32,
    /// The holders' cooldowns +0x34 (FUN_002DAEC8 counts them down).
    pub cooldown: Vec<f32>,
    /// The racers' scores +0x40 (vt+0xB8, the base FUN_003DD030), the limit +0x13A0.
    pub scores: Vec<i32>,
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
    /// FUN_003E3EE8's messages: (racer, message).
    pub messages: Vec<(usize, u8)>,
    /// FUN_003E3000 ran.
    pub over: bool,
    /// The per-vehicle steps ran (FUN_003E2930 and FUN_003E2B60): not when the ground timer moved the flag, which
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
                out.push(Entry { flag: r.position, base: r.position });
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

fn flat2(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    d.x * d.x + d.z * d.z
}

/// FUN_003E1E00 / FUN_003E1D28: within [`RADIUS`] (x / z) of `at` and above `at.y − 0.5`, below `at.y + HEIGHT`.
fn within(p: Vec3, at: Vec3) -> bool {
    flat2(p, at).sqrt() < RADIUS && at.y - 0.5 < p.y && p.y < at.y + HEIGHT
}

impl Ctf {
    /// The constructor, vt+0xEC and the set-up FUN_003E0C90: the flag at entry 0 (FUN_003E1758(race, 0)).
    pub fn new(entries: Vec<Entry>, racers: usize, limit: i32, bomb: bool) -> Ctf {
        let mut c = Ctf {
            entries,
            spawn: 0,
            rotor: 0,
            flag: Vec3::ZERO,
            home: Vec3::ZERO,
            base: Vec3::ZERO,
            on_ground: true,
            ground_timer: GROUND_TIME,
            blocked: None,
            block_timer: 0.0,
            carrier: None,
            carry_time: 0.0,
            cooldown: vec![0.0; racers],
            scores: vec![0; racers],
            limit,
            over: false,
            bomb,
            saved: Vec::new(),
        };
        c.place(0);
        c
    }

    /// FUN_003E1758(race, s): the flag back on the ground at entry `s`, its base that entry's.
    fn place(&mut self, s: usize) {
        self.spawn = s;
        self.ground_timer = GROUND_TIME;
        self.block_timer = 0.0;
        self.blocked = None;
        self.carry_time = 0.0;
        self.carrier = None;
        self.on_ground = true;
        if let Some(e) = self.entries.get(s) {
            self.home = e.flag;
            self.flag = e.flag;
            self.base = e.base;
        }
    }

    /// FUN_003E1AB0: the next entry. The racer index moves on to the next racer; the entries other than the current
    /// one whose flag is farther than 250 m (x / z) from that racer are counted; one of them by the draw, else the
    /// farthest.
    fn next_spawn(&mut self, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32) -> usize {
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

    /// vt+0xB4 FUN_003E3120 (one machine): racer `i` takes the flag.
    fn take(&mut self, i: usize, step: &mut CtfStep) {
        if let Some(c) = self.cooldown.get_mut(i) {
            *c = COOLDOWN;
        }
        self.on_ground = false;
        self.blocked = None;
        self.carrier = Some(i);
        step.messages.push((i, PICKUP));
    }

    /// FUN_003E3258: dropped (back to its spawn point) or delivered (a point, maybe the end, then a new spawn).
    fn release(&mut self, i: usize, delivered: bool, racers: &[CtfRacer], rand: &mut dyn FnMut() -> u32, step: &mut CtfStep) {
        if delivered {
            if let Some(s) = self.scores.get_mut(i) {
                *s += 1;
            }
        } else {
            self.ground_timer = GROUND_TIME;
            self.carry_time = 0.0;
            self.on_ground = true;
            self.flag = self.home;
        }
        self.carrier = None;
        self.blocked = Some(i);
        self.block_timer = BLOCK_TIME;
        if delivered && self.limit != 0 && self.limit <= self.scores.get(i).copied().unwrap_or(0) {
            self.end(step);
        }
        if !self.over {
            step.messages.push((i, if !delivered { DROP } else if self.bomb { BOMB_RETURN } else { RETURN }));
        }
        if delivered {
            self.respawn(racers, rand);
        }
    }

    /// vt+0xAC FUN_003E3808 → vt+0xB0 FUN_003E3970 (one machine): `b` takes the flag `a` carries.
    pub fn steal(&mut self, a: usize, b: usize, step: &mut CtfStep) -> bool {
        if self.bomb || self.carrier != Some(a) || self.carrier == Some(b) {
            return false;
        }
        if let Some(c) = self.cooldown.get_mut(b) {
            *c = COOLDOWN;
        }
        if a != b {
            self.carry_time = 0.0;
        }
        self.carrier = Some(b);
        step.messages.push((b, SWAP));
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

    /// vt+0x40 FUN_003E2E58. `timed_out`: a timed race's player-0 racer time is out.
    pub fn update(&mut self, dt: f32, racers: &[CtfRacer], timed_out: bool, rand: &mut dyn FnMut() -> u32) -> CtfStep {
        let mut step = CtfStep::default();
        if self.over {
            return step;
        }
        // FUN_003E22D8 (flag 0).
        if self.on_ground {
            self.ground_timer -= dt;
            if self.ground_timer < 0.0 {
                self.respawn(racers, rand);
                return step;
            }
        }
        if 0.0 < self.block_timer {
            self.block_timer -= dt;
        } else {
            self.blocked = None;
        }
        step.vehicles = true;
        // FUN_003E2930: each vehicle's pickup FUN_003E26F8, then its carry FUN_003E23C8.
        for (i, r) in racers.iter().enumerate() {
            if self.on_ground && self.carrier != Some(i) && self.blocked != Some(i) && within(r.pos, self.flag) {
                self.take(i, &mut step);
            }
            if self.carrier == Some(i) {
                self.flag = r.pos;
                self.carry_time += dt;
                if r.wrecked {
                    self.release(i, false, racers, rand, &mut step);
                } else if within(self.flag, self.base) {
                    self.release(i, true, racers, rand, &mut step);
                } else if !self.bomb && r.shot != crate::powerups::STEALTH && r.shot != crate::powerups::SHIELD {
                    let thief = racers.iter().enumerate().find(|(j, o)| {
                        *j != i && o.shot == crate::powerups::STEALTH && (self.flag - o.pos).length_squared() < STEAL2 && self.cooldown.get(i).is_none_or(|c| *c <= 0.0)
                    });
                    if let Some((j, _)) = thief {
                        self.steal(i, j, &mut step);
                    }
                }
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
        (self.bomb && 0.0 < static_scale).then_some(self.carrier == Some(i))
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

    /// vt+0xF0 FUN_003E43D0 for racer `p`: carrying, the base; else the flag.
    pub fn point(&self, p: usize) -> Vec3 {
        if self.carrier == Some(p) { self.base } else { self.flag }
    }

    /// vt+0x8C FUN_003E3C10 → FUN_003E3A90: the racers with the highest score.
    pub fn winners(&self) -> Vec<usize> {
        let best = self.scores.iter().copied().max().unwrap_or(0);
        (0..self.scores.len()).filter(|i| self.scores[*i] == best).collect()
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
        let mut c = Ctf::new(t, 2, LIMIT, false);
        let racers = [racer(0.0), racer(0.0)];
        // Racer 1 at 0: entries 2 and 3 are beyond 250 m; the draw 1 takes the second.
        c.respawn(&racers, &mut || 1);
        assert_eq!((c.rotor, c.spawn, c.flag.x), (1, 3, 900.0));
        // None beyond: the farthest other entry.
        let t = spawn_table(&[rec(1, 0.0), rec(2, 1.0), rec(1, 100.0), rec(2, 1.0), rec(1, 200.0), rec(2, 1.0)], false);
        let mut c = Ctf::new(t, 2, LIMIT, false);
        c.respawn(&[racer(100.0), racer(100.0)], &mut || 0);
        assert_eq!((c.rotor, c.spawn), (1, 2));
    }

    #[test]
    fn pick_up_carry_and_deliver() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0), rec(1, 1000.0), rec(2, 1100.0)], false);
        let mut c = Ctf::new(t, 2, 2, false);
        let mut rand = || 0;
        let s = c.update(0.1, &[racer(20.0), racer(14.0)], false, &mut rand);
        assert_eq!((c.carrier, s.messages.clone()), (Some(1), vec![(1, PICKUP)]));
        assert_eq!((c.flag.x, c.cooldown[1]), (14.0, COOLDOWN));
        let s = c.update(0.1, &[racer(20.0), racer(90.0)], false, &mut rand);
        assert_eq!(s.messages, vec![(1, RETURN)]);
        assert_eq!((c.scores[1], c.spawn, c.carrier, c.on_ground), (1, 1, None, true));
    }

    #[test]
    fn a_wreck_drops_it_home() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0)], false);
        let mut c = Ctf::new(t, 1, LIMIT, false);
        let mut rand = || 0;
        c.update(0.1, &[racer(5.0)], false, &mut rand);
        let mut r = racer(40.0);
        r.wrecked = true;
        let s = c.update(0.1, &[r], false, &mut rand);
        assert_eq!(s.messages, vec![(0, DROP)]);
        assert_eq!((c.flag.x, c.blocked, c.block_timer, c.ground_timer), (0.0, Some(0), BLOCK_TIME, GROUND_TIME));
        // The block keeps racer 0 off it for 2 s.
        let s = c.update(1.0, &[racer(0.0)], false, &mut rand);
        assert!(s.messages.is_empty());
    }

    #[test]
    fn the_limit_ends_the_race() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 10.0)], false);
        let mut c = Ctf::new(t, 1, 1, false);
        let s = c.update(0.1, &[racer(0.0)], false, &mut || 0);
        assert!(s.over && c.over);
        assert_eq!(s.messages, vec![(0, PICKUP)]);
        assert_eq!(c.winners(), vec![0]);
    }

    #[test]
    fn the_ground_timer_moves_the_flag() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 10.0), rec(1, 500.0), rec(2, 10.0)], false);
        let mut c = Ctf::new(t, 1, LIMIT, false);
        c.update(GROUND_TIME + 1.0, &[racer(2000.0)], false, &mut || 0);
        assert_eq!(c.spawn, 1);
    }

    #[test]
    fn respawn_copies_trail_by_ten_metres() {
        let t = spawn_table(&[rec(1, 0.0), rec(2, 100.0)], false);
        let mut c = Ctf::new(t, 1, LIMIT, true);
        let at = |x: f32| Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
        c.save_poses(&[at(0.0)]);
        assert_eq!(c.track(0, at(10.0), true), None);
        assert_eq!(c.track(0, at(11.0), false), None);
        // Past 10 m: the respawn point is the older copy (the load's), the copies move on.
        assert_eq!(c.track(0, at(11.0), true), Some((Vec3::ZERO, 0.0)));
        assert_eq!(c.track(0, at(22.0), true), Some((Vec3::new(11.0, 0.0, 0.0), 0.0)));
        // Bomb tag: the carrier's damage mode 1, cleared on the others; nothing with a zero impact scale.
        c.carrier = Some(0);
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
        let mut c = Ctf::new(t, 2, LIMIT, false);
        let mut step = CtfStep::default();
        c.update(0.1, &[racer(0.0), racer(50.0)], false, &mut || 0);
        assert!(!c.contact(0, 1, true, &mut step));
        c.cool(COOLDOWN);
        assert!(c.contact(0, 1, true, &mut step));
        assert_eq!((c.carrier, step.messages), (Some(1), vec![(1, SWAP)]));
    }
}

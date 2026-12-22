//! The race's pickup records at run time (G-10; abilities.md "Pickup records"): the manager at race +0x80 built at
//! the race load (FUN_00550F00: the `.rac` records, FUN_005525C0, then the grid and the type mask FUN_00550FA0),
//! reset at the race start (FUN_003DEAB8 → race vt+0xA4 FUN_003DCFF0 → FUN_00550E90) and updated by the race update
//! (FUN_003DD188 → FUN_00551188): each local player's car, then each opponent's from the last, picks up at most one
//! record (FUN_005512B0 / FUN_00551680 → FUN_00551500), then every record's timer runs (FUN_00551240 → vt+0x0C
//! FUN_00551F58).
//!
//! A race with the option on and no records of its own builds them along its checkpoints ([`Pickups::along`]).
//!
//! Not ported: the drawn pickups (vt+0x28 FUN_00552258), the network path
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
    /// +0x05: built at the last checkpoint (FUN_005527A0); skipped by a racer on its last lap with a checkpoint
    /// passed.
    pub last: bool,
    /// +0x40 / +0x41: the draw's one ground probe (FUN_00552258).
    pub grounded: Option<bool>,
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
    /// Its racer record's laps remaining (+0x14) < 2 with the low byte of its passed count (+0x44) set: the records
    /// marked `last` are skipped.
    pub skip_last: bool,
}

/// What a pickup handed out. `notice`: the holder took it (FUN_002DB538 called FUN_002DBE58, the notice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub racer: usize,
    pub record: usize,
    pub kind: u32,
    pub notice: bool,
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
        let list: Vec<Pickup> = records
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
                last: false,
                grounded: None,
                next: None,
            })
            .collect();
        Pickups::filed(list, grid, swap, nitro)
    }

    /// FUN_00550F58 → FUN_005527A0 (the load set-up slot +0xEC of the checkpoint classes, FUN_003F3308, and paint's,
    /// FUN_003EB558, with the option on and no records, race +0x88 = 0): per checkpoint (`checkpoints`: x y z a b c d
    /// and its `Arrow` value +0x128) n records, n = clamp(⌊w / 3⌋, 1, 5) with w = b − 3, less 3 more when w ≥ 3; an
    /// even n of an ordered race (FUN_004B9ED0: types 7, 8, 9, 19, 21, 22) loses one when `Arrow` < 9.5. An ordered
    /// race spreads them across the way to the next checkpoint (the last one's: from the previous), unit (dx, dz) in
    /// the plane, record k at the checkpoint + (dz, −dx) · 6 · OFFSETS[n][k]; an unordered one at the checkpoint +
    /// 6 · PATTERN[n][k]. Each is kept only where the world probe from 2 m above to 2 m below it hits (the world's
    /// ray query, mask 0xF), at the hit point: radius 3.5, second radius 4, height c, `SpawnInterval` 2, every type
    /// but 3, 8, 12..14, `last` on the last checkpoint's. Then FUN_00550FA0(manager, 0, nitro).
    pub fn along(checkpoints: &[([f32; 7], f32)], ordered: bool, grid: Grid, nitro: bool, probe: &dyn Fn(Vec3) -> Option<Vec3>) -> Pickups {
        // 0x6737E0 (5 per count) and 0x673848 (5 (x, z) pairs per count).
        const OFFSETS: [[f32; 5]; 5] = [[0.0; 5], [0.5, -0.5, 0.0, 0.0, 0.0], [0.0, 1.0, -1.0, 0.0, 0.0], [0.5, -0.5, 1.5, -1.5, 0.0], [0.0, 1.0, -1.0, 2.0, -2.0]];
        const S: f32 = 0.707;
        const PATTERN: [[(f32, f32); 5]; 5] = [
            [(0.0, 0.0); 5],
            [(0.5, -0.5), (-0.5, 0.5), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)],
            [(1.0, 0.0), (S, S), (-S, S), (0.0, 0.0), (0.0, 0.0)],
            [(1.1, 1.1), (1.1, -1.1), (-1.1, -1.1), (-1.1, 1.1), (0.0, 0.0)],
            [(1.4, 1.4), (1.4, -1.4), (-1.4, -1.4), (-1.4, 1.4), (0.0, 0.0)],
        ];
        let bits = [0, 1, 2, 4, 5, 6, 7, 9, 10, 11].iter().fold(0u32, |b, t| b | 1 << t);
        let mut list = Vec::new();
        let n_cp = checkpoints.len();
        for (i, (c, arrow)) in checkpoints.iter().enumerate() {
            let at = Vec3::new(c[0], c[1], c[2]);
            let mut w = c[4] - 3.0;
            if 3.0 <= w {
                w -= 3.0;
            }
            let mut n = ((w / 3.0) as i32).clamp(1, 5);
            if n % 2 == 0 && ordered && *arrow < 9.5 {
                n -= 1;
            }
            let (mut dx, mut dz) = (0.0, 0.0);
            if ordered {
                let other = if i + 1 == n_cp { i.wrapping_sub(1) } else { i + 1 };
                // With one checkpoint the game reads the record before the array; the port keeps the zero direction.
                if let Some((o, _)) = checkpoints.get(other) {
                    (dx, dz) = (o[0] - c[0], o[2] - c[2]);
                    let l2 = dz * dz + dx * dx + 0.0;
                    let inv = if 0.0 < l2 { 1.0 / l2.sqrt() } else { 0.0 };
                    (dx, dz) = (dx * inv, dz * inv);
                }
            }
            for k in 0..n as usize {
                let mut p = at;
                if ordered {
                    let off = OFFSETS[n as usize - 1][k];
                    p.x += dz * off * 6.0;
                    p.z -= dx * off * 6.0;
                } else {
                    let (ox, oz) = PATTERN[n as usize - 1][k];
                    p.x += ox * 6.0;
                    p.z += oz * 6.0;
                }
                let Some(hit) = probe(p) else { continue };
                list.push(Pickup {
                    position: hit,
                    height: c[5],
                    reach2: 16.0,
                    interval: 2.0,
                    bits,
                    kind: NONE,
                    state: 1,
                    timer: 0.0,
                    last: i + 1 == n_cp,
                    grounded: None,
                    next: None,
                });
            }
        }
        Pickups::filed(list, grid, false, nitro)
    }

    /// FUN_00550FA0: the grid lists and the type mask.
    fn filed(mut list: Vec<Pickup>, grid: Grid, swap: bool, nitro: bool) -> Pickups {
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
                    if (!empty && p.kind != 0) || (r.skip_last && p.last) || (full && p.kind == 0) {
                        continue;
                    }
                    if p.state == 1 && p.reached(r.before, r.now) {
                        // FUN_00551500 → FUN_005518C8: the seed steps once; the record restarts, the holder gets its
                        // type (FUN_002DB538) and the next type is drawn.
                        let draw = rand();
                        let p = &mut self.list[i];
                        let kind = p.kind;
                        p.taken(now);
                        let notice = give(r, kind);
                        p.draw(draw);
                        return Some(Taken { racer: 0, record: i, kind, notice });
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
/// empty holder (its powerup's vt+0x10 is the empty FUN_005BE428 for every type). True when the notice
/// FUN_002DBE58 runs: a charge added, or a type taken (a car without nitro, car +0x180 = 0, takes the record with
/// no notice).
fn give(r: &mut Racer, kind: u32) -> bool {
    if kind == 0 {
        if let Some((c, cap)) = &mut r.nitro {
            if **c < *cap {
                **c += 1;
                return true;
            }
        }
        false
    } else if *r.held == NONE && kind != NONE {
        *r.held = kind;
        true
    } else {
        false
    }
}

/// The powerup objects' string ids (DAT_00618ADC +0x0C, built by FUN_003CDEA0; each constructor hands its name to
/// the base FUN_002F1060, which keeps the string-table entry FUN_002BE4C0(0x6BE860, name) at +0xC4): the notice's
/// text, types 0..12 (13 and 14 have no object).
pub const NAMES: [&str; 13] = ["+1 Nitro", "Ice", "Reverse Steering", "Swap Position", "Stealth", "Disruptor", "Shield", "Quad Damage", "Bouncy", "Go", "Stop", "Pulse", "Decoy"];

/// The `weapons.mcpowerupmgr` block of each type (0x622F28; FUN_003CE178 loads block i into object i with
/// FUN_002F2BB8).
pub const BLOCKS: [&str; 15] = ["Nitro", "Ice", "ReverseSteer", "SwapPosition", "StealthMode", "Disrupter", "Shield", "Quad", "Bouncy", "Go", "Stop", "Teleport", "Decoy", "Guns", "Missile"];

/// The icon names of the 15 types (0x622F70): `hud_pu_<icon>`.
pub const ICONS: [&str; 15] = ["Nitro", "Ice", "left", "Swap", "StealthMode", "Disrupter", "Shield", "Quad", "Bouncy", "Go", "Stop", "impulse", "Decoy", "machineGun", "Missle"];

/// One type's draw tune (`tune/powerup/powerup_<name>.mcpowerup`, the 0xC0-byte object: defaults FUN_00553218, keys
/// FUN_00553388). `m_rotRate` and the lightning colours are not used by the pickup draw.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawTune {
    pub sphere_scale: f32,
    pub glow_scale: f32,
    pub icon_scale: f32,
    pub powerup_scale: f32,
    pub ground_glow_scale: f32,
    pub powerup_width: f32,
    pub sphere_height: f32,
    pub glow_height: f32,
    pub icon_height: f32,
    pub glow_color: glam::Vec4,
    pub sphere_color: glam::Vec4,
    pub icon_color: glam::Vec4,
    pub powerup_color: glam::Vec4,
    pub ground_glow1: glam::Vec4,
    pub ground_glow2: glam::Vec4,
    /// +0xA0 / +0xB0 `m_lightningColor1` / `2`: the shot draw's bolt colours (FUN_002F1868 / FUN_002F1360).
    pub lightning1: glam::Vec4,
    pub lightning2: glam::Vec4,
}

impl Default for DrawTune {
    fn default() -> DrawTune {
        DrawTune {
            sphere_scale: 1.0,
            glow_scale: 1.0,
            icon_scale: 1.0,
            powerup_scale: 0.75,
            ground_glow_scale: 1.0,
            powerup_width: 1.0,
            sphere_height: 2.0,
            glow_height: 2.0,
            icon_height: 2.0,
            glow_color: glam::Vec4::ONE,
            sphere_color: glam::Vec4::ONE,
            icon_color: glam::Vec4::ONE,
            powerup_color: glam::Vec4::ONE,
            ground_glow1: glam::Vec4::new(0.0, 1.0, 1.0, 0.24),
            ground_glow2: glam::Vec4::new(0.0, 1.0, 1.0, 0.0),
            // FUN_00553218 (0x553304..0x553350).
            lightning1: glam::Vec4::new(0.85, 0.85, 0.95, 1.0),
            lightning2: glam::Vec4::new(0.25, 0.25, 0.95, 0.0),
        }
    }
}

impl DrawTune {
    pub fn from_tune(t: &mc3_assets::tune::Tune) -> DrawTune {
        let d = DrawTune::default();
        let c = |k: &str, v: glam::Vec4| match t.get(k) {
            Some([x, y, z, w, ..]) => glam::Vec4::new(x.parse().unwrap_or(v.x), y.parse().unwrap_or(v.y), z.parse().unwrap_or(v.z), w.parse().unwrap_or(v.w)),
            _ => v,
        };
        DrawTune {
            sphere_scale: t.f32("m_sphereScale", d.sphere_scale),
            glow_scale: t.f32("m_glowScale", d.glow_scale),
            icon_scale: t.f32("m_iconScale", d.icon_scale),
            powerup_scale: t.f32("m_powerupScale", d.powerup_scale),
            ground_glow_scale: t.f32("m_groundGlowScale", d.ground_glow_scale),
            powerup_width: t.f32("m_powerupWidth", d.powerup_width),
            sphere_height: t.f32("m_sphereHeight", d.sphere_height),
            glow_height: t.f32("m_glowHeight", d.glow_height),
            icon_height: t.f32("m_iconHeight", d.icon_height),
            glow_color: c("m_glowColor", d.glow_color),
            sphere_color: c("m_sphereColor", d.sphere_color),
            icon_color: c("m_iconColor", d.icon_color),
            powerup_color: c("m_powerupColor", d.powerup_color),
            ground_glow1: c("m_groundGlowColor1", d.ground_glow1),
            ground_glow2: c("m_groundGlowColor2", d.ground_glow2),
            lightning1: c("m_lightningColor1", d.lightning1),
            lightning2: c("m_lightningColor2", d.lightning2),
        }
    }
}

/// One pickup's draw (FUN_00553A20): the glow (`hud_pu_bkgrnd_glow`), the icon quad (`hud_pu_<icon>`), the bubble
/// (`hud_pu_bubble`), the untextured ground fan, and the `hud_powerup` model's matrix and tint.
pub struct Draw {
    pub glow: Vec<mc3_render::DynTri>,
    pub icon: Vec<mc3_render::DynTri>,
    pub bubble: Vec<mc3_render::DynTri>,
    pub fan: Vec<mc3_render::DynTri>,
    pub model: glam::Mat4,
    pub tint: [f32; 4],
}

/// FUN_00553A20's fade: clamp(2 · (1 − d / 250), 0, 1).
pub fn fade(d: f32) -> f32 {
    (2.0 * (1.0 - d / 250.0)).clamp(0.0, 1.0)
}

/// A camera-facing quad (FUN_00554990 / FUN_00554450): corners c ∓ R ∓ U with R / U the view's right and up rows ×
/// `size`, uv (0, 0), (0, 1), (1, 0), (1, 1) as a strip.
fn billboard(c: Vec3, right: Vec3, up: Vec3, size: f32, col: [f32; 4]) -> Vec<mc3_render::DynTri> {
    let (r, u) = (right * size, up * size);
    let v = [(c - r - u, [0.0, 0.0]), (c - r + u, [0.0, 1.0]), (c + r - u, [1.0, 0.0]), (c + r + u, [1.0, 1.0])];
    strip(&v, col)
}

fn strip(v: &[(Vec3, [f32; 2]); 4], col: [f32; 4]) -> Vec<mc3_render::DynTri> {
    vec![
        mc3_render::DynTri { corners: [v[0].0, v[1].0, v[2].0], uv: [v[0].1, v[1].1, v[2].1], colors: [col; 3] },
        mc3_render::DynTri { corners: [v[1].0, v[2].0, v[3].0], uv: [v[1].1, v[2].1, v[3].1], colors: [col; 3] },
    ]
}

/// FUN_00553A20(`lift`, `scale`, identity at `pos`, type, `grounded`) seen from `camera` (view rows `right`, `up`). Colours on
/// the PS2 scale (GS halves, `markers::gs_half`), alpha × the fade.
///
/// `lift` is added to every height but the fan's and `scale` multiplies every size, but not the icon's `m_powerupWidth`
/// in front of the model (a pickup on the road: 0 and 1).
#[allow(clippy::too_many_arguments)]
pub fn draw(t: &DrawTune, pos: Vec3, lift: f32, scale: f32, grounded: bool, camera: Vec3, right: Vec3, up: Vec3) -> Draw {
    use crate::markers::{circle, gs_half, look_rows, mem42};
    let a = fade(pos.distance(camera));
    let half = |c: glam::Vec4| gs_half(c, c.w * a);
    let glow = billboard(pos + Vec3::Y * (t.glow_height + lift), right, up, t.glow_scale * scale, half(t.glow_color));
    // FUN_00553D70: rows facing the camera (FUN_002410D8 with camera − position) at + y `m_iconHeight`.
    let at = pos + Vec3::Y * (t.icon_height + lift);
    let [x, y, z] = look_rows(camera - at);
    let s = t.icon_scale * scale;
    let model = glam::Mat4::from_cols((x * s).extend(0.0), (y * s).extend(0.0), (z * s).extend(0.0), at.extend(1.0));
    // The model's colour FUN_0052F5A8: `m_iconColor` rgb with alpha = the fade.
    let tint = mem42(glam::Vec4::new(t.icon_color.x, t.icon_color.y, t.icon_color.z, a), 1.0);
    // The icon: the rows × `m_powerupScale`, moved `m_powerupWidth` along −z (towards the camera), the quad ±1.
    let c = at - z * t.powerup_width;
    let (xs, ys) = (x * t.powerup_scale * scale, y * t.powerup_scale * scale);
    let v = [(c - xs - ys, [1.0, 0.0]), (c - xs + ys, [1.0, 1.0]), (c + xs - ys, [0.0, 0.0]), (c + xs + ys, [0.0, 1.0])];
    let icon = strip(&v, half(t.powerup_color));
    let bubble = billboard(pos + Vec3::Y * (t.sphere_height + lift), right, up, t.sphere_scale * scale, half(t.sphere_color));
    // FUN_00554F18 (grounded): a fan from (0, 0.1, 0) to the 32-point ring × `m_groundGlowScale` at y 0.1.
    let mut fan = Vec::new();
    if grounded {
        let (c0, c1) = (half(t.ground_glow1), half(t.ground_glow2));
        let lift = pos + Vec3::Y * 0.1;
        let ring = circle();
        for w in ring.windows(2) {
            fan.push(mc3_render::DynTri { corners: [lift, lift + w[0] * t.ground_glow_scale, lift + w[1] * t.ground_glow_scale], uv: [[0.0; 2]; 3], colors: [c0, c1, c1] });
        }
    }
    Draw { glow, icon, bubble, fan, model, tint }
}

impl Pickups {
    /// FUN_00551970 for one view: the available records with a type below 15 in the blocks within ±`range` (2, or 4
    /// with one local player and the city manager's +0x1C → +0x34 clear) of the block of the camera + (40, 0, 40),
    /// skipping the `last` ones for a racer on its last lap; the list index 0 is never walked (index > 0). Each
    /// record's ground probe (FUN_00552258: once, 1.3 × `Height` down) is cached.
    pub fn visible(&mut self, camera: Vec3, range: i32, skip_last: bool, probe: &dyn Fn(Vec3, f32) -> bool) -> Vec<(usize, bool)> {
        let (col, row) = cell(&self.grid, camera + Vec3::new(40.0, 0.0, 40.0));
        let (col, row) = (col >> 1, row >> 1);
        let mut out = Vec::new();
        for z in row - range..=row + range {
            for x in col - range..=col + range {
                let b = z * self.width + x;
                if b <= 0 {
                    continue;
                }
                let mut at = usize::try_from(b).ok().and_then(|b| self.heads.get(b).copied().flatten());
                while let Some(i) = at {
                    at = self.list[i].next;
                    let p = &mut self.list[i];
                    if p.state != 1 || (skip_last && p.last) || TYPES <= p.kind {
                        continue;
                    }
                    let grounded = *p.grounded.get_or_insert_with(|| probe(p.position, 1.3 * p.height));
                    out.push((i, grounded));
                }
            }
        }
        out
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
        let mut r = [Racer { before: Vec3::new(100.5, 0.0, 50.0), now: Vec3::new(100.0, 0.0, 50.0), nitro: Some((&mut charges, 3)), held: &mut held, skip_last: false }];
        assert!(p.update(1.0, &mut r, &mut rand).is_empty());
        r[0].before = Vec3::new(105.0, 0.0, 50.0);
        let t = p.update(1.0, &mut r, &mut rand);
        assert_eq!(t, vec![Taken { racer: 0, record: 0, kind: 0, notice: true }]);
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
        let mut r = [Racer { before: Vec3::new(0.5, 0.0, 10.0), now: Vec3::new(0.5, 0.0, 0.0), nitro: Some((&mut charges, 3)), held: &mut held, skip_last: false }];
        let t = p.update(0.0, &mut r, &mut rand);
        assert_eq!(t, vec![Taken { racer: 0, record: 1, kind: 6, notice: true }]);
        drop(r);
        assert_eq!((charges, held, p.list[1].state), (3, 6, 3));
        // Full and holding: nothing is tested.
        let mut r = [Racer { before: Vec3::new(0.0, 0.0, 10.0), now: Vec3::ZERO, nitro: Some((&mut charges, 3)), held: &mut held, skip_last: false }];
        assert!(p.update(0.0, &mut r, &mut rand).is_empty());
    }

    #[test]
    fn height_window() {
        let p = Pickup { position: Vec3::new(0.0, 10.0, 0.0), height: 2.0, reach2: 4.0, interval: 0.0, bits: 1, kind: 0, state: 1, timer: 0.0, last: false, grounded: None, next: None };
        let before = Vec3::new(5.0, 10.0, 0.0);
        assert!(p.reached(before, Vec3::new(0.0, 9.0, 0.0)));
        assert!(!p.reached(before, Vec3::new(0.0, 8.9, 0.0)));
        assert!(p.reached(before, Vec3::new(0.0, 12.0, 0.0)));
        assert!(!p.reached(before, Vec3::new(0.0, 12.1, 0.0)));
    }

    #[test]
    fn along_the_checkpoints() {
        // Ordered: b = 15.45 → w = 12.45 − 3 → n = 3 across the way to the next checkpoint (+z), so along x.
        let cps = [([0.0, 0.0, 0.0, 7.0, 15.45, 500.0, 0.0], 10.0), ([0.0, 0.0, 50.0, 7.0, 9.0, 500.0, 0.0], 4.0)];
        let p = Pickups::along(&cps, true, grid(), true, &|q| (q.x != 6.0).then_some(q + Vec3::Y));
        // Checkpoint 0: offsets 0, 1, −1 → x 0, 6 (no ground), −6; checkpoint 1: b 9 → w 6 → 3 → n 1, from the
        // previous one (−z) so x stays 0.
        let xs: Vec<(f32, bool)> = p.list.iter().map(|r| (r.position.x, r.last)).collect();
        assert_eq!(xs, vec![(0.0, false), (-6.0, false), (0.0, true)]);
        assert!(p.list.iter().all(|r| r.reach2 == 16.0 && r.height == 500.0 && r.interval == 2.0 && r.position.y == 1.0));
        assert_eq!(p.list[0].bits, 0b1110_1111_0111 & !(1 << 0) | 1);
        // An even count of an ordered race loses one under `Arrow` 9.5; an unordered one keeps it.
        let cps = [([0.0, 0.0, 0.0, 0.0, 13.0, 1.0, 0.0], 4.0), ([0.0, 0.0, 9.0, 0.0, 3.0, 1.0, 0.0], 4.0)];
        assert_eq!(Pickups::along(&cps, true, grid(), true, &|q| Some(q)).list.len(), 1 + 1);
        assert_eq!(Pickups::along(&cps, false, grid(), true, &|q| Some(q)).list.len(), 2 + 1);
    }

    #[test]
    fn draw_fades_and_fans() {
        assert_eq!(fade(0.0), 1.0);
        assert_eq!(fade(125.0), 1.0);
        assert_eq!(fade(187.5), 0.5);
        assert_eq!(fade(300.0), 0.0);
        let t = DrawTune::default();
        let (r, u) = (Vec3::X, Vec3::Y);
        let d = draw(&t, Vec3::ZERO, 0.0, 1.0, true, Vec3::new(0.0, 2.0, 10.0), r, u);
        assert_eq!((d.glow.len(), d.icon.len(), d.bubble.len(), d.fan.len()), (2, 2, 2, 31));
        assert!(draw(&t, Vec3::ZERO, 0.0, 1.0, false, Vec3::new(0.0, 2.0, 10.0), r, u).fan.is_empty());
    }
}

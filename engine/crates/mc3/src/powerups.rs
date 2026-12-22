//! The held powerups (G-10; abilities.md "Powerup holder"): each vehicle's holder (vehicle +0x44, FUN_002DBF10's
//! sibling block) fires its held type (FUN_002DB6A0 → FUN_002DB190), self-applied or as a homing shot that searches a
//! box ahead (FUN_002F11F0 → FUN_002DB758) and hits the first car it holds for 0.25 s (FUN_002F1288 → FUN_002DBCF8 →
//! FUN_002DB6E0); the applied effect runs `ActiveTime` seconds (FUN_002DAEC8) and ends (FUN_002DB3F8). The per-type
//! objects are DAT_00618ADC +0x0C (FUN_003CDEA0), tuned from `powerup/weapons.mcpowerupmgr` (FUN_003CE178 →
//! FUN_002F2BB8). The effects themselves are applied by the caller from [`Fx`].

use glam::{Mat4, Vec3};
use mc3_assets::tune::Tune;

use crate::pickups::{BLOCKS, NONE};

/// Type 4, Stealth: a car in it is never a shot's target and is immune to hits (FUN_002DB8F8, FUN_002DB6E0).
pub const STEALTH: u32 = 4;
/// Type 1, Ice: the wheels' grip / 10 and the cube drawn round the car (FUN_002F2E80).
pub const ICE: u32 = 1;
/// Type 6, Shield: a hit on it is turned back (FUN_002DB6E0 → FUN_002F3B38, `ShieldFx::deflect`).
pub const SHIELD: u32 = 6;
/// Type 11, Pulse (vtable 0x627C00): its per-frame slot vt+0x28 FUN_002F5ED0 moves its blast and explosion with the car.
pub const PULSE: u32 = 11;

/// A powerup object's tuned fields (FUN_002F2BB8; defaults from the base FUN_002F1060 and the constructors).
#[derive(Clone, Debug, PartialEq)]
pub struct PowerupTune {
    /// +0x08 `ActiveTime` (10).
    pub active_time: f32,
    /// +0x04 `ActivateOnBump` (0).
    pub activate_on_bump: bool,
    /// +0x0C `Shootable` (0; the Ice, Reverse Steering, Disruptor, Quad Damage, Bouncy, Go and Stop constructors set 1).
    pub shootable: bool,
    /// +0x10 `ShootTime` (5): how long a shot seeks.
    pub shoot_time: f32,
    /// +0x14 `ShootRange` (20): how far ahead a shot finds a target.
    pub shoot_range: f32,
    /// +0x18: the search box's half size across and up (1, set by FUN_002F1060 and no key).
    pub shoot_box: f32,
    /// +0x1C `DrawIcon` (1).
    pub draw_icon: bool,
    /// +0x1D.. `SoundEffects`: `PlayerStart`, `PlayerFiring`, `PlayerEnd`, `TargetHit`, `TargetEnd` (32 bytes each).
    pub sounds: [String; 5],
}

impl PowerupTune {
    fn base(kind: usize) -> PowerupTune {
        PowerupTune {
            active_time: 10.0,
            activate_on_bump: false,
            shootable: matches!(kind, 1 | 2 | 5 | 7 | 8 | 9 | 10),
            shoot_time: 5.0,
            shoot_range: 20.0,
            shoot_box: 1.0,
            draw_icon: true,
            sounds: Default::default(),
        }
    }

    /// Block `name` of a `mcPowerUpMgr` tune over the constructor's defaults for `kind`.
    pub fn from_tune(t: &Tune, kind: usize, name: &str) -> PowerupTune {
        let d = Self::base(kind);
        let key = |k: &str| format!("{name}.{k}");
        let sound = |k: &str| {
            t.get(&key(&format!("SoundEffects.{k}"))).and_then(|v| v.first()).map(|s| s.trim_matches('"').to_owned()).unwrap_or_default()
        };
        PowerupTune {
            active_time: t.f32(&key("ActiveTime"), d.active_time),
            activate_on_bump: t.bool(&key("ActivateOnBump"), d.activate_on_bump),
            shootable: t.bool(&key("Shootable"), d.shootable),
            shoot_time: t.f32(&key("ShootTime"), d.shoot_time),
            shoot_range: t.f32(&key("ShootRange"), d.shoot_range),
            shoot_box: d.shoot_box,
            draw_icon: t.bool(&key("DrawIcon"), d.draw_icon),
            sounds: ["PlayerStart", "PlayerFiring", "PlayerEnd", "TargetHit", "TargetEnd"].map(sound),
        }
    }

    /// The 15 types' tunes from `weapons.mcpowerupmgr` (blocks 0x622F28); constructor defaults without it.
    pub fn load_all(t: Option<&Tune>) -> Vec<PowerupTune> {
        BLOCKS.iter().enumerate().map(|(k, b)| t.map_or_else(|| Self::base(k), |t| Self::from_tune(t, k, b))).collect()
    }
}

/// Indices into [`PowerupTune::sounds`].
pub const PLAYER_START: usize = 0;
pub const PLAYER_FIRING: usize = 1;
pub const PLAYER_END: usize = 2;
pub const TARGET_HIT: usize = 3;
pub const TARGET_END: usize = 4;

/// A shot seeking a target (holder +0x78 the object, +0x7C seeking, +0x14 the time left, +0x30 backwards, +0x28 the
/// target, +0x2C the time held on it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub kind: u32,
    pub timer: f32,
    pub backward: bool,
    pub target: Option<usize>,
    pub held: f32,
}

/// An applied effect (holder +0x80 the object, +0x10 the time left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Active {
    pub kind: u32,
    pub timer: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Holder {
    pub shot: Option<Shot>,
    pub active: Option<Active>,
    /// +0x40: the car's position at the last update.
    pub position: Vec3,
    /// +0x64 / +0x74: the last effect's type and the time its icon still shows (1 s from its end).
    pub ended: Option<Active>,
    /// +0x68: where the last effect ended, the world's origin before one has.
    pub end_point: Vec3,
}

impl Holder {
    /// FUN_002DB4A0: the applied type, [`NONE`] without one.
    pub fn active_kind(&self) -> u32 {
        self.active.map_or(NONE, |a| a.kind)
    }

    /// FUN_002DB480: the shot's type (+0x78 → +0), [`NONE`] without one.
    pub fn shot_kind(&self) -> u32 {
        self.shot.map_or(NONE, |s| s.kind)
    }
}

/// What the holders ask of the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Fx {
    /// A sound on car `car`'s powerup voice (vehAudio +0x48 = voice 0 through FUN_002D1AE0, +0x4C = voice 1 through
    /// FUN_002D1B50, which stops voice 0 first).
    Sound { car: usize, voice: u8, name: String },
    /// The type's vt+0x14 on car `car` (the effect starts).
    Start { car: usize, kind: u32 },
    /// The type's vt+0x18 on car `car` (the effect ends).
    End { car: usize, kind: u32 },
    /// The type's vt+0x28 on car `car` while its effect runs (only Pulse's, FUN_002F5ED0, does anything ported).
    Tick { car: usize, kind: u32 },
    /// A hit on a car in Shield: FUN_002F3B38 (`ShieldFx::deflect`).
    Deflect { car: usize, from: usize, kind: u32 },
}

fn sound(out: &mut Vec<Fx>, car: usize, voice: u8, name: &str) {
    if !name.is_empty() {
        out.push(Fx::Sound { car, voice, name: name.to_owned() });
    }
}

/// FUN_002DB4C0: a held type, no shot and no effect, and the car in free driving (vt+0x34).
pub fn can_fire(held: u32, h: &Holder, free: bool) -> bool {
    held != NONE && h.shot.is_none() && h.active.is_none() && free
}

/// FUN_002DB6A0 → FUN_002DB190 (the controller's flag 0x10, `backward` its 0x20 = LOOKBACK): a type that is not
/// `Shootable` applies to the car itself (FUN_002DB250 → FUN_002DB2D0, offline); a shootable one starts a seeking
/// shot for `ShootTime` (vt+0x1C is FUN_005BE440 = 1 for every type). Either way `PlayerFiring` plays on voice 0
/// and the holder is emptied.
pub fn fire(car: usize, held: &mut u32, h: &mut Holder, backward: bool, free: bool, tunes: &[PowerupTune], out: &mut Vec<Fx>) -> bool {
    if !can_fire(*held, h, free) {
        return false;
    }
    let kind = *held;
    if let Some(t) = tunes.get(kind as usize) {
        if t.shootable {
            h.shot = Some(Shot { kind, timer: t.shoot_time, backward, target: None, held: 0.0 });
        } else {
            apply(car, kind, h, tunes, out);
        }
        sound(out, car, 0, &t.sounds[PLAYER_FIRING]);
    }
    *held = NONE;
    true
}

/// FUN_002DB2D0: the type's vt+0x14 (1 for every type), then the effect runs `ActiveTime` and `TargetHit` plays on
/// voice 0.
pub fn apply(car: usize, kind: u32, h: &mut Holder, tunes: &[PowerupTune], out: &mut Vec<Fx>) {
    let Some(t) = tunes.get(kind as usize) else { return };
    out.push(Fx::Start { car, kind });
    h.active = Some(Active { kind, timer: t.active_time });
    sound(out, car, 0, &t.sounds[TARGET_HIT]);
}

/// FUN_002DB350 for a seeking shot: `PlayerEnd` on voice 1 and the shot gone (vt+0x20 is empty for every type).
fn end_shot(car: usize, h: &mut Holder, tunes: &[PowerupTune], out: &mut Vec<Fx>) {
    if let Some(s) = h.shot.take() {
        if let Some(t) = tunes.get(s.kind as usize) {
            sound(out, car, 1, &t.sounds[PLAYER_END]);
        }
    }
}

/// FUN_002DB3F8: the type's vt+0x18, `TargetEnd` on voice 1, the effect gone.
pub fn end_active(car: usize, h: &mut Holder, tunes: &[PowerupTune], out: &mut Vec<Fx>) {
    if let Some(a) = h.active.take() {
        out.push(Fx::End { car, kind: a.kind });
        (h.ended, h.end_point) = (Some(Active { kind: a.kind, timer: 1.0 }), h.position);
        if let Some(t) = tunes.get(a.kind as usize) {
            sound(out, car, 1, &t.sounds[TARGET_END]);
        }
    }
}

/// FUN_002DADE8 (the wreck recovery, a Last Man Out elimination): the effect ends (FUN_002DB3F8), the shot ends
/// (FUN_002DB350), the holder is emptied.
pub fn reset(car: usize, held: &mut u32, h: &mut Holder, tunes: &[PowerupTune], out: &mut Vec<Fx>) {
    h.end_point = Vec3::ZERO;
    end_active(car, h, tunes, out);
    end_shot(car, h, tunes, out);
    (h.ended, h.position) = (None, Vec3::ZERO);
    *held = NONE;
}

/// How the car draw FUN_002FD818 draws a car (GU-103).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloakDraw {
    /// As usual.
    Normal,
    /// The viewer's own cloaked car: the body, wheels included, through `distort.shadert` over the view copy (the
    /// override DAT_00615D80 = vehicle +0x386C around FUN_00304278, whose wheel models FUN_003B23C8 → vt+0x20 →
    /// FUN_002A7EF8 → FUN_002A98C8 take it too), its rider through `rider_stealth.shadert`; no drop shadow or neon
    /// strips (pass 0x400's +0x281 test at 0x2FDB2C); its lamps still drawn.
    Distort,
    /// Another car in Stealth: not drawn (no body, rider, lamps, shadow or neon); only pass 4's light and neon
    /// reflections on the road remain.
    Hidden,
}

/// FUN_002FD818's draw flag (0x2FD8C4..0x2FD92C): `viewer` is the car the view belongs to (owner +0x5E clear and +0x5D
/// the player DAT_0061B1E0 +4). The flag starts set unless it is the viewer's car in the POV view (+0x13C = 0); car
/// +0x281 (`cloaked`) then clears it for every car but the viewer's, and passes 0x100 (body and rider, 0x2FDC40 /
/// 0x2FEF5C) and 0x400 (shadow, neon, FUN_0030FE30's lamps) test it. The POV case is the caller's.
pub fn cloak_draw(viewer: bool, cloaked: bool) -> CloakDraw {
    match (cloaked, viewer) {
        (false, _) => CloakDraw::Normal,
        (true, true) => CloakDraw::Distort,
        (true, false) => CloakDraw::Hidden,
    }
}

/// FUN_002DB8F8: target `p` in the shooter's frame `m`; inside the box (|x|, |y| ≤ `size`) the distance ahead (−z),
/// else 1e6; a target in Stealth is never in it.
fn ahead(size: f32, m: &Mat4, p: Vec3, stealth: bool) -> f32 {
    if stealth {
        return 1e6;
    }
    let l = m.inverse().transform_point3(p);
    if l.x.abs() <= size && l.y.abs() <= size { -l.z } else { 1e6 }
}

/// FUN_002DB758: the nearest other car ahead (behind for a backwards shot) closer than `range` (the players, then
/// the AI racers).
fn search(shooter: usize, s: &Shot, t: &PowerupTune, poses: &[Mat4], stealth: &[bool]) -> Option<usize> {
    let mut best = t.shoot_range;
    let mut found = None;
    for (i, m) in poses.iter().enumerate() {
        if i == shooter {
            continue;
        }
        let mut d = ahead(t.shoot_box, &poses[shooter], m.w_axis.truncate(), stealth.get(i).copied().unwrap_or(false));
        if s.backward {
            d = -d;
        }
        if d < best && 0.0 < d {
            best = d;
            found = Some(i);
        }
    }
    found
}

/// FUN_002DBCF8 → FUN_002DB6E0: the shooter's shot ends; a target in Shield deflects it, one in Stealth ignores it,
/// any other loses its effect and takes the type.
fn hit(shooter: usize, target: usize, kind: u32, holders: &mut [Holder], tunes: &[PowerupTune], out: &mut Vec<Fx>) {
    end_shot(shooter, &mut holders[shooter], tunes, out);
    let h = &mut holders[target];
    match h.active_kind() {
        SHIELD => out.push(Fx::Deflect { car: target, from: shooter, kind }),
        STEALTH => {}
        _ => {
            end_active(target, h, tunes, out);
            apply(target, kind, h, tunes, out);
        }
    }
}

/// FUN_002DAEC8 for every car in turn (`dt` the game step DAT_00618E20): a shot counts down and ends, or seeks
/// (vt+0x24 = FUN_002F11F0: without a target it searches; with one, 0.25 s later it hits); an effect counts down,
/// running its per-frame slot (vt+0x28, `Fx` not needed for the ported types), and ends at 0.
pub fn update(dt: f32, holders: &mut [Holder], poses: &[Mat4], tunes: &[PowerupTune], out: &mut Vec<Fx>) {
    for car in 0..holders.len().min(poses.len()) {
        if let Some(mut s) = holders[car].shot {
            s.timer -= dt;
            holders[car].shot = Some(s);
            if s.timer <= 0.0 {
                end_shot(car, &mut holders[car], tunes, out);
            } else if let Some(t) = tunes.get(s.kind as usize) {
                match s.target {
                    None => {
                        let stealth: Vec<bool> = holders.iter().map(|h| h.active_kind() == STEALTH).collect();
                        if let Some(target) = search(car, &s, t, poses, &stealth) {
                            holders[car].shot = Some(Shot { target: Some(target), held: 0.0, ..s });
                        }
                    }
                    Some(target) => {
                        let held = s.held + dt;
                        holders[car].shot = Some(Shot { held, ..s });
                        if 0.25 < held {
                            hit(car, target, s.kind, holders, tunes, out);
                        }
                    }
                }
            }
        }
        if let Some(mut a) = holders[car].active {
            a.timer -= dt;
            holders[car].active = Some(a);
            if a.timer <= 0.0 {
                end_active(car, &mut holders[car], tunes, out);
            } else if a.kind == PULSE || a.kind == SHIELD {
                out.push(Fx::Tick { car, kind: a.kind });
            }
        }
        // (+0x4C, which would let +0x40 trail the car, is set only for a type used the moment it is picked up: none.)
        let h = &mut holders[car];
        h.position = poses[car].w_axis.truncate();
        h.ended = h.ended.map(|e| Active { timer: e.timer - dt, ..e }).filter(|e| 0.0 < e.timer);
    }
}

/// What an AI racer's powerup use reads of itself: the car's position (matrix +0x34) and z row (+0x28), the racer's
/// velocity (+0xDC), the goal record's road direction (path +0xD4 = goal +0x2C) and the driver's brake (+0x10).
#[derive(Clone, Copy, Debug, Default)]
pub struct AiView {
    pub pos: Vec3,
    pub z_row: Vec3,
    pub vel: Vec3,
    pub road: Vec3,
    pub brake: f32,
}

/// FUN_003FD2F8: `other` against the racer at `pos` moving along `dir` (x / z only): 0 unless it is within 10 m along
/// and 4 m across; then −1 ahead (along ≥ 0), 1 behind.
pub fn side(pos: Vec3, dir: Vec3, other: Vec3) -> i32 {
    let l = dir.x * dir.x + dir.z * dir.z;
    let k = if 0.0 < l { 1.0 / l.sqrt() } else { 0.0 };
    let (dx, dz) = (other.x - pos.x, other.z - pos.z);
    let along = dx * dir.x * k + dz * dir.z * k;
    if 10.0 <= along.abs() || 4.0 <= (dx * dir.z * k - dz * dir.x * k).abs() {
        return 0;
    }
    if 0.0 <= along { -1 } else { 1 }
}

/// FUN_003FD3F0 (from FUN_003FD6C0, for one car near an AI racer): with the holder able to fire (FUN_002DB4C0's
/// test without the car's state) and the stuck timer (path +0x164) at least 0.75 s, the chance by `side`: 0 for a car
/// not alongside or a type that is not `Shootable`; 2.5 % for one ahead (0 below 1.5 s); 5 % behind. Then by type: Ice
/// / Reverse Steering (1 / 2) none while the car runs along the road (−(z row · road) > 0.98), except Ice at 5 % with
/// the brake at least 0.98; Stealth / Shield / Pulse (4 / 6 / 11) 5 %; Go (9) only behind. A draw of the shared LCG
/// below the chance returns the side (−1: action 7, fire; 1: action 8, fire backwards), else 0.
pub fn ai_roll(held: u32, h: &Holder, timer: f32, me: &AiView, other: Vec3, tunes: &[PowerupTune], rand: &mut dyn FnMut() -> f32) -> i32 {
    if !can_fire(held, h, true) || timer < 0.75 {
        return 0;
    }
    let shootable = tunes.get(held as usize).is_some_and(|t| t.shootable);
    let r = side(me.pos, me.vel, other);
    let mut chance = if r == 0 || !shootable || (r < 0 && timer < 1.5) {
        0.0
    } else if r < 0 {
        0.025
    } else {
        0.05
    };
    match held {
        1 | 2 => {
            if 0.98 < -me.z_row.dot(me.road) {
                chance = if held == 1 && 0.98 <= me.brake { 0.05 } else { 0.0 };
            }
        }
        4 | 6 | 11 => chance = 0.05,
        9 if r < 1 => chance = 0.0,
        _ => {}
    }
    if 0.0 < chance && rand() < chance { r } else { 0 }
}

/// FUN_003FD2A0 → FUN_003FD130 (each racer step, after the cars): while the holder can fire, the stuck timer runs;
/// from 0.75 s it fires (action 7) past 30 s, or on a 5 % draw for a type that is neither `Shootable` nor Stealth /
/// Shield.
pub fn ai_stuck(held: u32, h: &Holder, timer: &mut f32, dt: f32, tunes: &[PowerupTune], rand: &mut dyn FnMut() -> f32) -> bool {
    if !can_fire(held, h, true) {
        return false;
    }
    *timer += dt;
    if *timer < 0.75 {
        return false;
    }
    if 30.0 < *timer {
        return true;
    }
    let shootable = tunes.get(held as usize).is_some_and(|t| t.shootable);
    let chance = if shootable || held == STEALTH || held == SHIELD { 0.0 } else { 0.05 };
    0.0 < chance && rand() < chance
}

/// The Disruptor's screen overlay (abilities.md "The Disruptor's overlay"): the object DAT_00614610 (FUN_001C6D28)
/// drawn by the player draw while the player's Disruptor runs (player object +0x80, FUN_00511DC0 at 0x511EC0 →
/// FUN_001C70A8 → FUN_001C70E0): three `fx_disrupter_plasma` quads ahead of the camera with scrolling UVs. The view
/// copy and the sphere drawn after them with one local player are `sphere`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisruptorOverlay {
    /// The player object's +0x80 (FUN_002F3950 / FUN_002F3988).
    pub on: bool,
    /// +0x78.. / +0x84..: each layer's U / V offset, kept to its fraction.
    pub offsets: [[f32; 2]; 3],
    /// DAT_00614614: the sphere's turn, += dt as it is drawn and kept to [0, 2π).
    pub turn: f32,
}

/// One overlay quad: corners in the strip order (−1, −1), (−1, 1), (1, −1), (1, 1), their UVs, and the GS colour
/// (PS2 scale, 1.0 = 0x80).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayQuad {
    pub corners: [Vec3; 4],
    pub uv: [[f32; 2]; 4],
    pub color: [f32; 4],
}

impl DisruptorOverlay {
    /// +0x10: the quads' distance along the camera's z row (−3.237: ahead of it).
    pub const DISTANCE: f32 = -3.237;
    /// +0x1C / +0x20: the quads' x / y scales.
    pub const SCALE: [f32; 2] = [1.653, 1.26];
    /// +0x24: the view-angle factor.
    pub const FOV_FACTOR: f32 = 1.9;
    /// +0x30..: the layers' colours.
    pub const COLORS: [[f32; 4]; 3] = [[0.681, 0.0, 0.0, 1.0], [0.534, 0.342, 0.0, 1.0], [0.0, 0.527, 0.237, 1.0]];
    /// +0x60.. / +0x6C..: the layers' U / V rates (DAT_0063C868..).
    pub const RATES: [[f32; 2]; 3] = [[0.08, 0.15], [0.14, 0.2], [0.4, 0.159]];
    /// +0x90.. / +0x93..: whether a layer's U / V offset goes through sin(2π ·).
    pub const SINE: [[bool; 2]; 3] = [[false, false], [true, false], [false, true]];

    /// +0x14 / +0x18: the sphere's x / y scales.
    pub const SPHERE_SCALE: [f32; 2] = [2.33, 2.33];
    /// +0xC: the sphere's VU1 word 0x33.
    pub const SPHERE_NORMAL_SCALE: f32 = -0.011;

    /// FUN_001C70E0's sphere with one local player (the Shield's model DAT_00622FDC): rows x · 2.33 f, y · 2.33 f and
    /// z at the quads' centre, turned about its y (FUN_0023F2D0) by the turn, which advances by `dt` first. Word 0x35 =
    /// (1, 0, 0, 1) (the third pass's Fresnel term 0), colour 0x80FFFFFF.
    pub fn sphere(&mut self, camera: Mat4, fov: f32, dt: f32) -> Mat4 {
        let (x, y, z, pos) = (camera.x_axis, camera.y_axis, camera.z_axis, camera.w_axis.truncate());
        let centre = pos + z.truncate() * Self::DISTANCE;
        let f = (Self::FOV_FACTOR - 1.0) * ((fov - 40.0) / 30.0) + 1.0;
        let tau = std::f32::consts::TAU;
        self.turn += dt;
        self.turn -= (self.turn / tau).trunc() * tau;
        Mat4::from_cols(x * (Self::SPHERE_SCALE[0] * f), y * (Self::SPHERE_SCALE[1] * f), z, centre.extend(1.0)) * Mat4::from_rotation_y(self.turn)
    }

    /// FUN_001C70E0's quads: `camera` the camera's world matrix (rows x / y / z and its position), `fov` the view's
    /// angle in degrees (DAT_0070E50C +0x19C), `dt` the frame time (DAT_00618E20). One local player and a frame
    /// width other than 720, so the x row is not widened. The offsets advance as the quads are built.
    pub fn quads(&mut self, camera: Mat4, fov: f32, dt: f32) -> [OverlayQuad; 3] {
        let (x, y, z, pos) = (camera.x_axis.truncate(), camera.y_axis.truncate(), camera.z_axis.truncate(), camera.w_axis.truncate());
        let centre = pos + z * Self::DISTANCE;
        let f = (Self::FOV_FACTOR - 1.0) * ((fov - 40.0) / 30.0) + 1.0;
        let (sx, sy) = (x * (Self::SCALE[0] * f), y * (Self::SCALE[1] * f));
        let corners = [centre - sx - sy, centre - sx + sy, centre + sx - sy, centre + sx + sy];
        std::array::from_fn(|i| {
            let mut st = [0.0; 2];
            for k in 0..2 {
                let o = &mut self.offsets[i][k];
                *o += Self::RATES[i][k] * dt * 0.25;
                *o -= o.trunc();
                st[k] = if Self::SINE[i][k] { (*o * 2.0 * std::f32::consts::PI).sin() } else { *o };
            }
            let [s, t] = st;
            let c = Self::COLORS[i];
            // RGB · 255 with the low bit cleared and halved; alpha ((int)(a · 255) & 0xFF) + 1 >> 1.
            let rgb = |v: f32| (((v * 255.0) as i32 & 0xFE) >> 1) as f32 / 128.0;
            let a = ((((c[3] * 255.0) as i32 & 0xFF) + 1) >> 1) as f32 / 128.0;
            OverlayQuad { corners, uv: [[s, t], [s, t + 1.0], [s + 1.0, t], [s + 1.0, t + 1.0]], color: [rgb(c[0]), rgb(c[1]), rgb(c[2]), a] }
        })
    }
}

/// The shot draw's globals (FUN_002F1868 / FUN_002F1360): the seeking bolts' seed DAT_006162E4 and its counter
/// DAT_006162E8 (+ DAT_006162EC = 1 a draw), their end offsets DAT_006162F0 / F4 (0.3245, 0.2342 in the image), the
/// locked bolts' seed DAT_006162D8 and counter DAT_006162DC (+ DAT_006162E0 = 1).
#[derive(Clone, Debug, PartialEq)]
pub struct ShotDraw {
    pub seek_seed: i32,
    pub seek_counter: f32,
    pub seek_ends: [f32; 2],
    pub lock_seed: i32,
    pub lock_counter: f32,
}

/// The arcs round a car under an effect (FUN_002F1F18, shared by every holder): two bolts through the car's matrix
/// between points drawn anew each time, the front DAT_006162F8 running from 0 to 2 at 4 a second, the seeds DAT_00616300
/// (2355, 8674 in the image) and the bends DAT_006BEAA8, which change when the front starts again.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectArcs {
    pub phase: f32,
    pub seeds: [i32; 2],
    pub bends: [Vec3; 2],
}

impl Default for EffectArcs {
    fn default() -> Self {
        EffectArcs { phase: 0.0, seeds: [0x933, 0x21E2], bends: [Vec3::ZERO; 2] }
    }
}

impl EffectArcs {
    /// One holder's draw: from `m_lightningColor1` to `m_lightningColor2`, width 1, depth 5, two branches with jittered
    /// ends, jitter (1, 1, 1). Unless paused the front moves and both seeds step.
    pub fn draw(&mut self, car: Mat4, c1: glam::Vec4, c2: glam::Vec4, paused: bool, dt: f32, rand: &mut impl FnMut() -> f32) -> [crate::bolt::BoltArgs; 2] {
        let mut point = || Vec3::new(rand() * 2.0 - 1.0, rand(), rand() * 2.0 - 1.0).normalize_or_zero();
        let out = [0, 1].map(|i| crate::bolt::BoltArgs {
            front: self.phase,
            width: 1.0,
            a: point(),
            b: point(),
            matrix: car,
            near: c1,
            far: c2,
            depth: 5,
            seed: self.seeds[i],
            branches: 2,
            bend: self.bends[i],
            jitter: Vec3::ONE,
            jitter_ends: true,
            flag: false,
        });
        if !paused {
            self.phase += dt * 4.0;
            self.seeds = self.seeds.map(|s| s.wrapping_add(1));
        }
        if 2.0 < self.phase {
            self.phase = 0.0;
            self.bends = [0, 1].map(|_| ((point() + point()) * Vec3::new(1.5, 1.0, 2.5)).normalize_or_zero() * 1.5);
        }
        out
    }
}

/// Whether a type's effect draw (vt+0x30) is FUN_002F1F18: not Ice's cube or the Shield's bubble.
pub fn plain_effect(kind: u32) -> bool {
    kind != ICE && kind != SHIELD
}

/// The type's vt+0x0C, which lets its arcs draw: 0 for Stealth and Pulse.
pub fn has_arcs(kind: u32) -> bool {
    plain_effect(kind) && kind != STEALTH && kind != PULSE
}

/// The small icons of a holder (FUN_002DBD90, for the types with `DrawIcon`): (type, scale) of the running effect
/// (FUN_002F1F18: 0.25) and of the one that ended (FUN_002F29F8: 0.25 × the time left), both at `end_point` − 0.5 on y.
/// The game hands both that point, so a running effect's icon stands where the car's previous one ended.
pub fn icons(h: &Holder, tunes: &[PowerupTune]) -> impl Iterator<Item = (u32, f32)> {
    let active = h.active.filter(|a| plain_effect(a.kind)).map(|a| (a.kind, 0.25));
    let ended = h.ended.map(|e| (e.kind, e.timer * 0.25));
    let shown: Vec<_> = active.into_iter().chain(ended).filter(|&(k, _)| tunes.get(k as usize).is_some_and(|t| t.draw_icon)).collect();
    shown.into_iter()
}

impl Default for ShotDraw {
    fn default() -> Self {
        ShotDraw { seek_seed: 0, seek_counter: 0.0, seek_ends: [0.3245, 0.234_187_9], lock_seed: 0, lock_counter: 0.0 }
    }
}

impl ShotDraw {
    /// FUN_002F1868 without a target (holder +0x28 null): two bolts through the shooter instance's matrix from (0,
    /// 0.5, 0) to (2 e0 + 5, 0, −range) and (−2 e1 − 5, 0, −range) (+range for a backward shot), front 0.5, depth 5,
    /// three branches, bends (∓7, 0, 0) added to the first branch's end (flag 1), jitter (1, 0.5, 1); the colours
    /// `m_lightningColor1` with its alpha halved → `m_lightningColor2`; seeds the seed and × 10000. Unless paused
    /// (DAT_00619958 +9) the seed takes the counter, the counter steps and the ends take two shared draws.
    pub fn seeking(&mut self, shooter: Mat4, range: f32, backward: bool, c1: glam::Vec4, c2: glam::Vec4, paused: bool, rand: &mut impl FnMut() -> f32) -> [crate::bolt::BoltArgs; 2] {
        let z = if backward { range } else { -range };
        let bolt = |b: Vec3, bend: f32, seed: i32| crate::bolt::BoltArgs {
            front: 0.5,
            width: 1.0,
            a: Vec3::new(0.0, 0.5, 0.0),
            b,
            matrix: shooter,
            near: glam::Vec4::new(c1.x, c1.y, c1.z, c1.w * 0.5),
            far: c2,
            depth: 5,
            seed,
            branches: 3,
            bend: Vec3::new(bend, 0.0, 0.0),
            jitter: Vec3::new(1.0, 0.5, 1.0),
            jitter_ends: false,
            flag: true,
        };
        let out = [
            bolt(Vec3::new(self.seek_ends[0] * 2.0 + 5.0, 0.0, z), -7.0, self.seek_seed),
            bolt(Vec3::new(-self.seek_ends[1] * 2.0 - 5.0, 0.0, z), 7.0, self.seek_seed.wrapping_mul(10000)),
        ];
        if !paused {
            self.seek_seed = self.seek_counter as i32;
            self.seek_counter += 1.0;
            self.seek_ends = [rand(), rand()];
        }
        out
    }

    /// FUN_002F1868 with a target → FUN_002F1360(held, type, the shooter's matrix with its position moved 1 m along −z
    /// and up 0.5, the target's position + its y row × 0.5, …): two bolts (identity matrix) from that position to the
    /// target point, front held × 5, depth 5, three branches, bends ±3 · (−d.z, 0, d.x) (d the unit direction from the
    /// target point to the start) at the first midpoint, jitter (1, 1, 1), the colours `m_lightningColor1` →
    /// `m_lightningColor2`, seeds the seed and × 10000; unless paused the seed takes the counter and the counter steps.
    /// Returns the bolts, the target point and the front.
    pub fn locked(&mut self, held: f32, shooter: Mat4, target: Mat4, c1: glam::Vec4, c2: glam::Vec4, paused: bool) -> ([crate::bolt::BoltArgs; 2], Vec3, f32) {
        let start = shooter.w_axis.truncate() - shooter.z_axis.truncate() + Vec3::new(0.0, 0.5, 0.0);
        let end = target.transform_point3(Vec3::new(0.0, 0.5, 0.0));
        let n = (start - end).length_squared();
        let d = if 0.0 < n { (start - end) / n.sqrt() } else { Vec3::ZERO };
        let side = Vec3::new(-d.z, 0.0, d.x);
        let front = held * 5.0;
        let bolt = |bend: Vec3, seed: i32| crate::bolt::BoltArgs {
            front,
            width: 1.0,
            a: start,
            b: end,
            matrix: Mat4::IDENTITY,
            near: c1,
            far: c2,
            depth: 5,
            seed,
            branches: 3,
            bend,
            jitter: Vec3::ONE,
            jitter_ends: false,
            flag: false,
        };
        let out = [bolt(side * 3.0, self.lock_seed), bolt(side * -3.0, self.lock_seed.wrapping_mul(10000))];
        if !paused {
            self.lock_seed = self.lock_counter as i32;
            self.lock_counter += 1.0;
        }
        (out, end, front)
    }

    /// FUN_002F1360's sparks (0x2F17EC) unless the target is in Shield: int((1 − front) · 50 · 30 · dt) at the target
    /// point, moving at the target's velocity + 7 on y, spread (7, 5, 7), life 1, floor −10000, size 0.25.
    pub fn spark_count(front: f32, dt: f32) -> i32 {
        ((1.0 - front) * 50.0 * 30.0 * dt) as i32
    }
}

/// One of the Shield's eight ring records (+0xCC.., 0x18 bytes): the direction in the car's frame, the age +0xD8, the
/// length +0xDC and the deflection byte +0xE0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShieldRing {
    pub dir: Vec3,
    pub age: f32,
    pub length: f32,
    pub deflect: bool,
}

/// The Shield's type object (FUN_002F39D8, 0x1C4 bytes; abilities.md "Shield's draw"): one per type, so every car in
/// Shield shares its glow and rings.
#[derive(Clone, Debug, PartialEq)]
pub struct ShieldFx {
    pub rings: [ShieldRing; 8],
    /// +0x18C: the next ring record.
    pub next: usize,
    /// +0x190: the glow.
    pub glow: f32,
    /// +0x194: the clock at the last hit's ring.
    pub last_ring: f32,
}

impl Default for ShieldFx {
    /// FUN_002F39D8: every ring (0, 0, 1), age 100, length 1, not a deflection; the glow 0.1.
    fn default() -> Self {
        let ring = ShieldRing { dir: Vec3::Z, age: 100.0, length: 1.0, deflect: false };
        ShieldFx { rings: [ring; 8], next: 0, glow: 0.1, last_ring: 0.0 }
    }
}

/// The bubble's draw parameters (FUN_002F4788): its matrix, VU1 word 0x33 (the distortion's normal scale), word
/// 0x35 and the GS colour DAT_70000080 (rgb byte / 255, alpha byte / 128).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShieldBubble {
    pub matrix: Mat4,
    pub normal_scale: f32,
    pub second: [f32; 4],
    pub color: [f32; 4],
}

impl ShieldFx {
    /// +0x198: word 0x33 per unit of glow.
    pub const NORMAL_SCALE: f32 = -0.033;
    /// +0x19C: the glow's decay rate.
    pub const DECAY: f32 = 1.8;
    /// +0x1A0 / +0x1A4: word 0x35's z at glow 1 / 0 (the Fresnel term's max).
    pub const FRESNEL: [f32; 2] = [0.313, 0.113];
    /// +0x1A8 / +0x1AC: word 0x35's x at the pulse's top / bottom.
    pub const PULSE: [f32; 2] = [1.0, 0.0];
    /// +0x1B0: the pulse's rate (sin(t · 3)).
    pub const PULSE_RATE: f32 = 3.0;
    /// +0x1B8..+0x1C0: the bubble's scales along the car's x / y / z rows, × |the bound's AABB max z|.
    pub const SCALE: [f32; 3] = [0.8, 0.7, 1.358];

    /// FUN_002F5A68 (the start): the glow to 1.
    pub fn start(&mut self) {
        self.glow = 1.0;
    }

    /// FUN_002F3E80 (vt+0x28, per frame for a car in Shield): `impact` the car's damage object +0x34 (the last raw
    /// contact impact) and `contact` its +0x38.. (the contact point in the car's frame); `clock` DAT_0070E524. The
    /// glow takes min(impact / 10000, 1); a hit above 0.1 records a ring (the next record, when it is free) at most
    /// every 0.25 s; the glow decays by glow · 1.8 · dt above 0.1 and is kept to [0.1, 1]; each ring ages by dt.
    /// Returns whether the hit was ≥ 0.9 (the sparks FUN_001D5410 at the contact point).
    pub fn tick(&mut self, dt: f32, clock: f32, impact: f32, contact: Vec3) -> bool {
        let k = (impact / 10000.0).min(1.0);
        self.glow += k;
        if 0.1 < k && 0.0 < impact && self.last_ring + 0.25 < clock {
            let r = &mut self.rings[self.next];
            if r.length < r.age {
                let n = contact.length_squared();
                *r = ShieldRing { dir: if 0.0 < n { contact / n.sqrt() } else { Vec3::ZERO }, age: 0.0, length: k, deflect: false };
                self.next = (self.next + 1) % 8;
                self.last_ring = clock;
            }
        }
        if 0.1 < self.glow {
            self.glow -= self.glow * Self::DECAY * dt;
        }
        self.glow = self.glow.min(1.0);
        if self.glow <= 0.1 {
            self.glow = 0.1;
        }
        for r in &mut self.rings {
            r.age += dt;
        }
        0.9 <= k
    }

    /// FUN_002F3B38 (FUN_002DB6E0 on a hit while in Shield): the next ring record (whatever it holds) gets the
    /// direction from the car to the shooter's car position (the shooter instance's +0x34; FUN_002DBCF8 passes it),
    /// normalised, + 0.5 on y, normalised again and turned into the car's frame by the inverse of its rotation
    /// (FUN_00240E80); age 0, length 2.5, a deflection; the clock kept and the glow + 2.
    pub fn deflect(&mut self, shooter: Vec3, car: Mat4, clock: f32) {
        let norm = |v: Vec3| {
            let n = v.length_squared();
            if 0.0 < n { v / n.sqrt() } else { v * 0.0 }
        };
        let d = norm(norm(shooter - car.w_axis.truncate()) + Vec3::new(0.0, 0.5, 0.0));
        let dir = glam::Mat3::from_mat4(car).inverse() * d;
        self.rings[self.next] = ShieldRing { dir, age: 0.0, length: 2.5, deflect: true };
        self.next = (self.next + 1) % 8;
        self.last_ring = clock;
        self.glow += 2.0;
    }

    /// FUN_002F4788's L: the car instance's rows × |max z| · (0.8, 0.7, 1.358), its translation zeroed (0x2F4A68..70),
    /// which the rings take as it is.
    pub fn local(instance: Mat4, max_z: f32) -> Mat4 {
        let s = Self::SCALE.map(|k| (max_z * k).abs());
        Mat4::from_cols(instance.x_axis * s[0], instance.y_axis * s[1], instance.z_axis * s[2], glam::Vec4::W)
    }

    /// FUN_002F50B8's hit ring (deflection byte clear) with age fraction `f`: the bolt from the ring direction to a
    /// random unit `to` (three shared draws 2r − 1, r, 2r − 1, normalised) through L itself (no translation), seeded
    /// by a fourth draw.
    pub fn hit_bolt(dir: Vec3, to: Vec3, l: Mat4, f: f32, seed: i32) -> crate::bolt::BoltArgs {
        crate::bolt::BoltArgs {
            front: f,
            width: 1.0,
            a: dir,
            b: to,
            matrix: l,
            near: glam::Vec4::new(0.25, 0.25, 1.0, 1.0),
            far: glam::Vec4::new(0.25, 0.25, 1.0, 0.0),
            depth: 4,
            seed,
            branches: 2,
            bend: Vec3::new(0.0, 2.0, 0.0),
            jitter: Vec3::ONE,
            jitter_ends: false,
            flag: false,
        }
    }

    /// FUN_002F50B8's deflection ring: the sparks (count int(15 k²), k = clamp(1 − f − 0.5, 0, 1), from d · L, which
    /// has no translation, at unit(d) · (6 + 3r) through the car's rows × (1 − f), + 2 on y before and after the
    /// scale, + the body velocity × 0.8), then the bolt from 1.6 d to `to` (6r − 3, r, 6r − 3 normalised) through the
    /// instance matrix, depth 5, three branches, the bend added to the first branch's end, the branch ends jittered.
    pub fn deflect_sparks(dir: Vec3, l: Mat4, instance: Mat4, f: f32, speed_r: f32, body_velocity: Vec3) -> (usize, Vec3, Vec3) {
        let k = (1.0 - f - 0.5).clamp(0.0, 1.0);
        let n = dir.length_squared();
        let unit = if 0.0 < n { dir / n.sqrt() } else { Vec3::ZERO };
        let v = instance.transform_vector3(unit * (speed_r * 3.0 + 6.0));
        let g = 1.0 - f;
        let velocity = Vec3::new(v.x * g, (v.y + 2.0) * g + 2.0, v.z * g) + body_velocity * 0.8;
        ((k * k * 15.0) as usize, l.transform_point3(dir), velocity)
    }

    pub fn deflect_bolt(dir: Vec3, to: Vec3, instance: Mat4, f: f32, seed: i32) -> crate::bolt::BoltArgs {
        crate::bolt::BoltArgs { a: dir * 1.6, matrix: instance, depth: 5, branches: 3, jitter_ends: true, flag: true, ..Self::hit_bolt(dir, to, instance, f, seed) }
    }

    /// FUN_002F4788's bubble for a car: `instance` the car instance's matrix (owner +0x18 +0x10), `place` its bound
    /// centroid through that matrix (FUN_0046BD48), `max_z` the bound's AABB max z (FUN_0025D950 +0x1C), `clock`
    /// DAT_0070E524. The matrix rotY(t) × L at the place, L the car's rows × |max z| · (0.8, 0.7, 1.358) (turning
    /// about the car's y at 1 rad/s); g the glow clamped to [0, 1]; word 0x33 = −0.033 · glow; word 0x35 =
    /// (0.5 sin 3t + 0.5, 0, 0.113 + 0.2 g, 1). The draw writes (0.25 + 0.35 g, 0.25 + 0.35 g, 1) with alpha
    /// ((int)(g · 255) + 1) >> 1 into state 8 (DAT_70000080, 0x2F4EF8), but the material draw `distort`'s
    /// FUN_003C39C0 → FUN_003C3A60(.., 0) sets it to 0x80FFFFFF before the template's states and the flush, and
    /// `distort.shadert` sets no basecolor: the colour drawn is 0x80FFFFFF.
    pub fn bubble(&self, instance: Mat4, place: Vec3, max_z: f32, clock: f32) -> ShieldBubble {
        let l = Self::local(instance, max_z);
        let matrix = Mat4::from_translation(place) * l * Mat4::from_rotation_y(clock);
        let g = self.glow.clamp(0.0, 1.0);
        let pulse = Self::PULSE[1] + (Self::PULSE[0] - Self::PULSE[1]) * ((clock * Self::PULSE_RATE).sin() * 0.5 + 0.5);
        let second = [pulse, 0.0, Self::FRESNEL[1] + (Self::FRESNEL[0] - Self::FRESNEL[1]) * g, 1.0];
        ShieldBubble { matrix, normal_scale: Self::NORMAL_SCALE * self.glow, second, color: [1.0; 4] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_viewers_cloaked_car_is_drawn() {
        assert_eq!(cloak_draw(true, false), CloakDraw::Normal);
        assert_eq!(cloak_draw(false, false), CloakDraw::Normal);
        assert_eq!(cloak_draw(true, true), CloakDraw::Distort);
        assert_eq!(cloak_draw(false, true), CloakDraw::Hidden);
    }

    /// FUN_0023F2D0 turns the x and z rows: x' = x cos a − z sin a, z' = x sin a + z cos a.
    #[test]
    fn shot_draw_seeds() {
        let mut d = ShotDraw::default();
        let mut r = || 0.5;
        let b = d.seeking(Mat4::IDENTITY, 20.0, false, glam::Vec4::ONE, glam::Vec4::ZERO, false, &mut r);
        assert_eq!(b[0].b, Vec3::new(0.3245 * 2.0 + 5.0, 0.0, -20.0));
        assert_eq!((b[0].seed, b[1].seed, b[0].near.w), (0, 0, 0.5));
        assert_eq!((d.seek_seed, d.seek_counter, d.seek_ends), (0, 1.0, [0.5, 0.5]));
        let b = d.seeking(Mat4::IDENTITY, 20.0, true, glam::Vec4::ONE, glam::Vec4::ZERO, false, &mut r);
        assert_eq!((b[1].b, b[1].seed), (Vec3::new(-6.0, 0.0, 20.0), 0));
        assert_eq!(d.seek_seed, 1);
        let (b, end, front) = d.locked(0.1, Mat4::IDENTITY, Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)), glam::Vec4::ONE, glam::Vec4::ZERO, false);
        assert_eq!((end, b[0].a, front), (Vec3::new(10.0, 0.5, 0.0), Vec3::new(0.0, 0.5, -1.0), 0.5));
        assert_eq!(ShotDraw::spark_count(front, 1.0 / 30.0), 25);
    }

    #[test]
    fn an_effect_draws_arcs_and_leaves_its_icon() {
        let mut arcs = EffectArcs::default();
        let mut r = || 1.0;
        let b = arcs.draw(Mat4::IDENTITY, glam::Vec4::ONE, glam::Vec4::ZERO, false, 0.3, &mut r);
        assert_eq!((b[0].front, b[0].seed, b[1].seed, b[1].bend), (0.0, 2355, 8674, Vec3::ZERO));
        assert!((b[0].a - Vec3::ONE.normalize()).length() < 1e-6);
        // 0.3 s more passes 2: the front starts again with new bends, 1.5 long.
        let b = arcs.draw(Mat4::IDENTITY, glam::Vec4::ONE, glam::Vec4::ZERO, false, 0.3, &mut r);
        assert_eq!((b[0].front, b[0].seed, arcs.phase), (1.2, 2356, 0.0));
        assert!((arcs.bends[0] - Vec3::new(1.5, 1.0, 2.5).normalize() * 1.5).length() < 1e-5);
        // Paused: nothing moves on.
        let before = arcs.clone();
        arcs.draw(Mat4::IDENTITY, glam::Vec4::ONE, glam::Vec4::ZERO, true, 0.3, &mut r);
        assert_eq!(arcs, before);

        // Quad for a moment while the car moves: its icon waits at the origin, then shrinks for a second where it ended.
        const QUAD: u32 = 7;
        let mut tunes: Vec<PowerupTune> = (0..15).map(PowerupTune::base).collect();
        tunes[QUAD as usize].active_time = 0.15;
        let mut h = [Holder::default()];
        let mut out = Vec::new();
        apply(0, QUAD, &mut h[0], &tunes, &mut out);
        let at = |x: f32| [Mat4::from_translation(Vec3::X * x)];
        update(0.1, &mut h, &at(1.0), &tunes, &mut out);
        assert_eq!((icons(&h[0], &tunes).collect::<Vec<_>>(), h[0].end_point), (vec![(QUAD, 0.25)], Vec3::ZERO));
        update(0.1, &mut h, &at(2.0), &tunes, &mut out);
        // It ended before this update's position was taken, and its second already runs.
        assert_eq!(h[0].end_point, Vec3::X);
        let left: Vec<_> = icons(&h[0], &tunes).collect();
        assert!(left.len() == 1 && (left[0].1 - 0.225).abs() < 1e-6);
        update(0.95, &mut h, &at(3.0), &tunes, &mut out);
        assert_eq!(icons(&h[0], &tunes).count(), 0);
        // A type without `DrawIcon` shows none, and only plain types have arcs.
        tunes[QUAD as usize].draw_icon = false;
        h[0].active = Some(Active { kind: QUAD, timer: 1.0 });
        assert_eq!(icons(&h[0], &tunes).count(), 0);
        assert!(has_arcs(QUAD) && ![ICE, SHIELD, STEALTH, PULSE].into_iter().any(has_arcs));
    }

    #[test]
    fn disruptor_sphere() {
        let mut d = DisruptorOverlay::default();
        let m = d.sphere(Mat4::IDENTITY, 40.0, 0.5);
        assert_eq!(d.turn, 0.5);
        let (s, c) = 0.5f32.sin_cos();
        // x = (2.33, 0, 0), z = (0, 0, 1) (unscaled) before the turn.
        assert!((m.x_axis.truncate() - Vec3::new(2.33 * c, 0.0, -s)).length() < 1e-5);
        assert!((m.z_axis.truncate() - Vec3::new(2.33 * s, 0.0, c)).length() < 1e-5);
        assert_eq!(m.w_axis, glam::Vec4::new(0.0, 0.0, -3.237, 1.0));
        d.sphere(Mat4::IDENTITY, 40.0, 6.0);
        assert!((d.turn - (6.5 - std::f32::consts::TAU)).abs() < 1e-5);
    }

    #[test]
    fn shield_glow_and_bubble() {
        let mut f = ShieldFx::default();
        f.start();
        // A 5000 hit: +0.5 then the decay (1.5 − 1.5 · 1.8 / 60 = 1.455), kept to 1; a ring with length 0.5.
        assert!(!f.tick(1.0 / 60.0, 1.0, 5000.0, Vec3::new(0.0, 0.0, 2.0)));
        assert_eq!(f.glow, 1.0);
        assert_eq!(f.rings[0], ShieldRing { dir: Vec3::Z, age: 1.0 / 60.0, length: 0.5, deflect: false });
        assert_eq!((f.next, f.last_ring), (1, 1.0));
        // Within 0.25 s no other ring; a 9000 hit asks for the sparks.
        assert!(f.tick(1.0 / 60.0, 1.1, 9000.0, Vec3::X));
        assert_eq!(f.next, 1);
        // Without hits the glow falls to its floor 0.1.
        for _ in 0..600 {
            f.tick(1.0 / 60.0, 2.0, 0.0, Vec3::ZERO);
        }
        assert_eq!(f.glow, 0.1);
        let b = f.bubble(Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0)), Vec3::new(1.0, 0.665, 0.06), -2.0, 0.0);
        assert!((b.matrix.x_axis.x - 1.6).abs() < 1e-6 && (b.matrix.y_axis.y - 1.4).abs() < 1e-6 && (b.matrix.z_axis.z - 2.716).abs() < 1e-6);
        assert_eq!(b.matrix.w_axis, glam::Vec4::new(1.0, 0.665, 0.06, 1.0));
        assert!((b.normal_scale + 0.0033).abs() < 1e-6);
        // g 0.1: word 0x35 (0.5, 0, 0.133, 1); the colour the draw writes (bytes 72, 72, 255, 13) is replaced by
        // FUN_003C3A60's 0x80FFFFFF.
        assert!((b.second[0] - 0.5).abs() < 1e-6 && (b.second[2] - 0.133).abs() < 1e-6);
        assert_eq!(b.color, [1.0; 4]);
        // A deflection: the shooter straight ahead (−z) of a car turned half round: (0, 0.5, −1) normalised, in the
        // car's frame (0, 0.447, 0.894); length 2.5; the glow + 2.
        let car = Mat4::from_rotation_translation(glam::Quat::from_rotation_y(std::f32::consts::PI), Vec3::new(5.0, 0.0, 5.0));
        f.deflect(Vec3::new(5.0, 0.0, -5.0), car, 3.0);
        let r = f.rings[1];
        assert!((r.dir - Vec3::new(0.0, 0.5, 1.0).normalize()).length() < 1e-5, "{:?}", r.dir);
        assert_eq!((r.age, r.length, r.deflect, f.next, f.last_ring), (0.0, 2.5, true, 2, 3.0));
        assert!((f.glow - 2.1).abs() < 1e-6);
        // Its sparks at k = 0.5 (f 0): int(15 · 0.25) = 3, from d · L (no translation), at unit(d) · 6 turned, + 2 on y
        // twice, + 0.8 v.
        let l = ShieldFx::local(car, 2.0);
        assert_eq!(l.w_axis, glam::Vec4::W);
        let (n, from, v) = ShieldFx::deflect_sparks(r.dir, l, car, 0.0, 0.0, Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(n, 3);
        assert!((from - l.transform_vector3(r.dir)).length() < 1e-6);
        let turned = car.transform_vector3(r.dir * 6.0);
        assert!((v - Vec3::new(turned.x + 8.0, turned.y + 4.0, turned.z)).length() < 1e-4);
    }

    fn tunes() -> Vec<PowerupTune> {
        let t = Tune::parse(
            "type: a\nmcPowerUpMgr {\n  Ice {\n    ActiveTime 5.0\n    Shootable 1\n    ShootTime 5.0\n    ShootRange 20.0\n    SoundEffects {\n      PlayerFiring Powerups:PWRUP_DEPLY_STRT\n      PlayerEnd Powerups:PWRUP_DEPLY_END\n      TargetHit Powerups:PWRUP_FREEZE\n      TargetEnd Powerups:PWRUP_END\n    }\n  }\n  Shield {\n    ActiveTime 5.0\n    Shootable 0\n    SoundEffects {\n      PlayerFiring Powerups:PWRUP_SHIELD\n      PlayerEnd Powerups:PWRUP_DEPLY_END\n      TargetHit \"\"\n    }\n  }\n}\n",
        );
        PowerupTune::load_all(Some(&t))
    }

    fn at(z: f32) -> Mat4 {
        Mat4::from_translation(Vec3::new(0.0, 0.0, z))
    }

    #[test]
    fn self_applied_type_runs_its_time() {
        let t = tunes();
        let (mut held, mut h, mut out) = (SHIELD, Holder::default(), Vec::new());
        assert!(fire(0, &mut held, &mut h, false, true, &t, &mut out));
        assert_eq!(held, NONE);
        assert_eq!(out, vec![Fx::Start { car: 0, kind: SHIELD }, Fx::Sound { car: 0, voice: 0, name: "Powerups:PWRUP_SHIELD".into() }]);
        assert!(!can_fire(1, &h, true));
        out.clear();
        let mut hs = [h];
        update(4.9, &mut hs, &[at(0.0)], &t, &mut out);
        // The Shield's per-frame slot (FUN_002F3E80).
        assert_eq!(out, vec![Fx::Tick { car: 0, kind: SHIELD }]);
        out.clear();
        update(0.2, &mut hs, &[at(0.0)], &t, &mut out);
        assert_eq!(out[0], Fx::End { car: 0, kind: SHIELD });
        assert!(hs[0].active.is_none());
    }

    /// Pulse's per-frame slot runs while its effect does, after the countdown, and not on the frame it ends.
    #[test]
    fn pulse_ticks_while_active() {
        let t = tunes();
        let mut hs = [Holder { active: Some(Active { kind: PULSE, timer: 0.15 }), ..Default::default() }];
        let mut out = Vec::new();
        update(0.1, &mut hs, &[at(0.0)], &t, &mut out);
        assert_eq!(out, vec![Fx::Tick { car: 0, kind: PULSE }]);
        out.clear();
        update(0.1, &mut hs, &[at(0.0)], &t, &mut out);
        assert_eq!(out, vec![Fx::End { car: 0, kind: PULSE }]);
    }

    #[test]
    fn shot_finds_the_car_ahead_and_hits_after_a_quarter_second() {
        let t = tunes();
        let mut hs = [Holder::default(), Holder::default(), Holder::default()];
        let mut held = 1;
        let mut out = Vec::new();
        assert!(fire(0, &mut held, &mut hs[0], false, true, &t, &mut out));
        assert!(hs[0].shot.is_some());
        // Car 1 15 m ahead (−z), car 2 30 m ahead (out of range), both on the line.
        let poses = [at(0.0), at(-15.0), at(-30.0)];
        out.clear();
        update(0.1, &mut hs, &poses, &t, &mut out);
        assert_eq!(hs[0].shot.unwrap().target, Some(1));
        update(0.2, &mut hs, &poses, &t, &mut out);
        assert!(out.is_empty());
        update(0.1, &mut hs, &poses, &t, &mut out);
        assert!(out.contains(&Fx::Start { car: 1, kind: 1 }));
        assert!(hs[0].shot.is_none());
        assert_eq!(hs[1].active_kind(), 1);
    }

    #[test]
    fn stealth_and_the_box_keep_a_car_out() {
        let t = tunes();
        let s = Shot { kind: 1, timer: 5.0, backward: false, target: None, held: 0.0 };
        let poses = [at(0.0), Mat4::from_translation(Vec3::new(1.5, 0.0, -10.0)), at(-10.0)];
        assert_eq!(search(0, &s, &t[1], &poses, &[false, false, true]), None);
        assert_eq!(search(0, &s, &t[1], &poses, &[false, false, false]), Some(2));
        let back = Shot { backward: true, ..s };
        assert_eq!(search(0, &back, &t[1], &poses, &[false; 3]), None);
    }

    #[test]
    fn ai_rolls_by_side_and_type() {
        let t = tunes();
        let h = Holder::default();
        // Moving along +z: a car 5 m ahead is −1, 5 m behind 1, 5 m across 0.
        let me = AiView { vel: Vec3::Z, z_row: Vec3::X, road: Vec3::Z, ..Default::default() };
        assert_eq!(side(me.pos, me.vel, Vec3::new(0.0, 0.0, 5.0)), -1);
        assert_eq!(side(me.pos, me.vel, Vec3::new(0.0, 0.0, -5.0)), 1);
        assert_eq!(side(me.pos, me.vel, Vec3::new(5.0, 0.0, 0.0)), 0);
        let mut draws = 0;
        let mut low = || {
            draws += 1;
            0.01
        };
        // Ice (shootable) ahead: nothing before 1.5 s (no draw), then fires forward.
        assert_eq!(ai_roll(1, &h, 1.0, &me, Vec3::new(0.0, 0.0, 5.0), &t, &mut low), 0);
        assert_eq!(ai_roll(1, &h, 1.5, &me, Vec3::new(0.0, 0.0, 5.0), &t, &mut low), -1);
        // Below 0.75 s nothing; Shield (not shootable) 5 % whatever the side, but only a side fires.
        assert_eq!(ai_roll(1, &h, 0.5, &me, Vec3::new(0.0, 0.0, -5.0), &t, &mut low), 0);
        assert_eq!(ai_roll(SHIELD, &h, 1.0, &me, Vec3::new(0.0, 0.0, -5.0), &t, &mut low), 1);
        assert_eq!(ai_roll(SHIELD, &h, 1.0, &me, Vec3::new(20.0, 0.0, 0.0), &t, &mut low), 0);
        assert_eq!(draws, 3);
        // Ice along the road: only while braking.
        let along = AiView { z_row: -Vec3::Z, ..me };
        assert_eq!(ai_roll(1, &h, 2.0, &along, Vec3::new(0.0, 0.0, -5.0), &t, &mut || 0.01), 0);
        assert_eq!(ai_roll(1, &h, 2.0, &AiView { brake: 1.0, ..along }, Vec3::new(0.0, 0.0, -5.0), &t, &mut || 0.01), 1);
    }

    #[test]
    fn ai_stuck_timer() {
        let t = tunes();
        let h = Holder::default();
        let mut timer = 0.0;
        assert!(!ai_stuck(SHIELD, &h, &mut timer, 0.5, &t, &mut || 0.0));
        assert!(!ai_stuck(SHIELD, &h, &mut timer, 0.5, &t, &mut || 0.0));
        assert_eq!(timer, 1.0);
        timer = 30.5;
        assert!(ai_stuck(1, &h, &mut timer, 0.0, &t, &mut || 0.0));
        assert!(!ai_stuck(NONE, &h, &mut timer, 1.0, &t, &mut || 0.0));
        assert_eq!(timer, 30.5);
    }

    #[test]
    fn disruptor_overlay_quads() {
        let mut o = DisruptorOverlay::default();
        // A camera at (0, 2, 0) looking down −z with a 40° view: the quads sit 3.237 m ahead, 1.653 × 1.26 half-size.
        let q = o.quads(Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)), 40.0, 1.0);
        assert!((q[0].corners[0] - Vec3::new(-1.653, 2.0 - 1.26, -3.237)).length() < 1e-5);
        assert!((q[0].corners[3] - Vec3::new(1.653, 2.0 + 1.26, -3.237)).length() < 1e-5);
        // Layer 0 scrolls (0.08, 0.15) · 0.25 a second; layer 1's U and layer 2's V go through the sine.
        assert!((q[0].uv[0][0] - 0.02).abs() < 1e-6 && (q[0].uv[0][1] - 0.0375).abs() < 1e-6);
        assert!((q[1].uv[0][0] - (0.035f32 * std::f32::consts::TAU).sin()).abs() < 1e-6);
        assert!((q[2].uv[3][1] - ((0.03975f32 * std::f32::consts::TAU).sin() + 1.0)).abs() < 1e-6);
        // (0.681, 0, 0, 1): 173 & 0xFE = 172 >> 1 = 86; alpha 256 >> 1 = 128.
        assert_eq!(q[0].color, [86.0 / 128.0, 0.0, 0.0, 1.0]);
        // A 70° view widens them by 1.9.
        let q = o.quads(Mat4::IDENTITY, 70.0, 0.0);
        assert!((q[0].corners[3].x - 1.653 * 1.9).abs() < 1e-5);
    }
}

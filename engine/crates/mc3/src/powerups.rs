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
/// Type 6, Shield: a hit on it is turned back (FUN_002DB6E0 → FUN_002F3B38, not ported).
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
    /// A hit on a car in Shield: FUN_002F3B38 (not ported).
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
fn apply(car: usize, kind: u32, h: &mut Holder, tunes: &[PowerupTune], out: &mut Vec<Fx>) {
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
        if let Some(t) = tunes.get(a.kind as usize) {
            sound(out, car, 1, &t.sounds[TARGET_END]);
        }
    }
}

/// FUN_002DADE8 (the wreck recovery, a Last Man Out elimination): the effect ends (FUN_002DB3F8), the shot ends
/// (FUN_002DB350), the holder is emptied.
pub fn reset(car: usize, held: &mut u32, h: &mut Holder, tunes: &[PowerupTune], out: &mut Vec<Fx>) {
    end_active(car, h, tunes, out);
    end_shot(car, h, tunes, out);
    *held = NONE;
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
            } else if a.kind == PULSE {
                out.push(Fx::Tick { car, kind: a.kind });
            }
        }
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
/// copy and the sphere drawn after them with one local player are the Shield's bubble draw (not ported).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisruptorOverlay {
    /// The player object's +0x80 (FUN_002F3950 / FUN_002F3988).
    pub on: bool,
    /// +0x78.. / +0x84..: each layer's U / V offset, kept to its fraction.
    pub offsets: [[f32; 2]; 3],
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
    pub const COLORS: [[f32; 4]; 3] = [[0.681, 0.0, 0.0, 1.0], [0.534, 0.342, 0.0, 1.0], [0.527, 0.237, 0.0, 1.0]];
    /// +0x60.. / +0x6C..: the layers' U / V rates (DAT_0063C868..).
    pub const RATES: [[f32; 2]; 3] = [[0.08, 0.15], [0.14, 0.2], [0.4, 0.159]];
    /// +0x90.. / +0x93..: whether a layer's U / V offset goes through sin(2π ·).
    pub const SINE: [[bool; 2]; 3] = [[false, false], [true, false], [false, true]];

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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(out.is_empty());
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

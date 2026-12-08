//! The racers' world icons (FUN_002FF480, race.md "World icons"): `fx_opponent_icon` over each racer's car, drawn by
//! the race's slot +0x11C (FUN_003DB3E8 for the checkpoint, roam, destroy, cops, frenzy, autocross and Last Man Out
//! classes) before the checkpoint markers (FUN_003DB608).

use mc3_assets::tune::Tune;
use glam::{Mat4, Quat, Vec3, Vec4};

/// `mcIconGlobal` (`tune/vehicle/globaliconparams.mciconglobal`, FUN_002F0ED8): `m_iconColor<i>` +0xB0 + 0x10·i.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub colors: [Vec4; 5],
}

impl Default for Params {
    /// The constructor's values (0x2F0CB8): every icon colour (0.15, 0.95, 0.9, 1).
    fn default() -> Params {
        Params { colors: [Vec4::new(0.15, 0.95, 0.9, 1.0); 5] }
    }
}

impl Params {
    pub fn from_tune(t: &Tune) -> Params {
        let mut p = Params::default();
        for (i, c) in p.colors.iter_mut().enumerate() {
            if let Some(w) = t.get(&format!("m_iconColor{i}")).filter(|w| w.len() >= 4) {
                let f: Vec<f32> = w.iter().map(|x| x.parse().unwrap_or(0.0)).collect();
                *c = Vec4::new(f[0], f[1], f[2], f[3]);
            }
        }
        p
    }
}

/// Car +0x288 / +0x28C: the icon's lift above the bound and its scale. The car constructor's FUN_002F0BE8 sets both
/// (and +0x290) to 1, and no code writes them again: the only loads are FUN_002FF480's.
pub const CAR_LIFT: f32 = 1.0;
pub const CAR_SCALE: f32 = 1.0;

/// The type-1 icon's distance fade (alpha): in over 25..100 m, out over 200..300 m.
pub fn fade(d: f32) -> f32 {
    if d < 100.0 {
        ((d - 25.0) / 75.0).clamp(0.0, 1.0)
    } else if 200.0 < d {
        1.0 - ((d - 200.0) / 100.0).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// The icon's size: FUN_001C7F08(d, tan(fov / 2), 300, 0.03, 0.02) = d·k·(0.03 − 0.01·clamp(d / 600, 0, 1)), plus
/// 0.25, times car +0x28C (type 1; the other types use 0.015 / 0.01 and 0.9).
pub fn scale(d: f32, tan_half: f32) -> f32 {
    let t = (d / 600.0).clamp(0.0, 1.0);
    (d * tan_half * (0.03 + (0.02 - 0.03) * t) + 0.25) * CAR_SCALE
}

/// The icon's matrix: the identity turned about its y row by −t (FUN_0023F088, the game clock), scaled, at the car's
/// position lifted by car +0x288 + the bound's AABB max y (FUN_0025D950 +0x18) + 0.125.
pub fn matrix(car: Vec3, bound_top: f32, t: f32, s: f32) -> Mat4 {
    let q = Quat::from_axis_angle(Vec3::Y, -t);
    let pos = car + Vec3::Y * (CAR_LIFT + bound_top + 0.125);
    Mat4::from_cols((q * Vec3::X * s).extend(0.0), (q * Vec3::Y * s).extend(0.0), (q * Vec3::Z * s).extend(0.0), pos.extend(1.0))
}

/// The colour index FUN_003DB3E8 passes for an AI racer: 2 when its path +0x18 is set (a career race's hookman,
/// not ported), else 1 for team 1 (racer +0x40, which FUN_00401D70 sets to 1 for every racer when the session's
/// team mode +0x24 is 0) and 0 for the others (the race's cop records keep the constructor's 0).
pub fn racer_color(cop: bool) -> usize {
    if cop { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_ranges() {
        assert_eq!(fade(10.0), 0.0);
        assert!((fade(62.5) - 0.5).abs() < 1e-6);
        assert_eq!(fade(150.0), 1.0);
        assert!((fade(250.0) - 0.5).abs() < 1e-6);
        assert_eq!(fade(400.0), 0.0);
    }

    #[test]
    fn scale_and_lift() {
        // At 300 m with k = 1: 300 · (0.03 − 0.005) + 0.25.
        assert!((scale(300.0, 1.0) - 7.75).abs() < 1e-4);
        assert!((scale(0.0, 1.0) - 0.25).abs() < 1e-6);
        let m = matrix(Vec3::new(1.0, 2.0, 3.0), 1.304, 0.0, 2.0);
        assert!((m.w_axis.y - (2.0 + 1.0 + 1.304 + 0.125)).abs() < 1e-5);
        assert!((m.x_axis.x - 2.0).abs() < 1e-6);
    }
}

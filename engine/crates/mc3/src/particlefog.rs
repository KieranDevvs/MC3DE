//! Particle fog (F-35; docs/formats/weather.md "Particle fog"): per frame, cull the volumes (FUN_001D3E98) and
//! give each particle its alpha from its view depth (FUN_001D3B50), nearest first, for the sprite draw
//! (FUN_001D3FC8).

use glam::{Mat4, Vec3};
use mc3_assets::fogpack::{FogPack, FogVolume};

/// One sprite to draw: centre, radius (`m_particleSize`) and the GS colour bytes (alpha 0..127, PS2 scale): the
/// particle's packed colour with VU1 program 21's halving of the RGB (`muli.xyz vf28, vf28` with I = 0.5, then
/// `ftoi0`, vu1.md "Program 21"), the alpha as the update leaves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogSprite {
    pub position: Vec3,
    pub radius: f32,
    pub rgba: [u8; 4],
}

/// FUN_001D3B50's alpha for a particle at view depth `d` (`max` = the pack's max distance), or None when it is
/// not drawn (nearer than `m_fogNear`, beyond `max`, or below 0.006).
pub fn particle_alpha(v: &FogVolume, max: f32, d: f32) -> Option<f32> {
    let (near, far) = (v.near, v.far);
    let fade_start = (max - 50.0).max(far);
    let a = if near < d && d < far {
        v.alpha * (d - near) * (1.0 / (far - near))
    } else {
        if d <= near || max <= d {
            return None;
        }
        if fade_start < d && d < max { v.alpha * (1.0 - (d - fade_start) * (1.0 / (max - fade_start))) } else { v.alpha }
    };
    (a >= 0.006).then_some(a)
}

/// Program 21's colour (MSCAL 0x0C through FUN_0052D098, vu1.md): the RGB × 0.5 truncated, the alpha as given.
pub fn sprite_color(rgba: [u8; 4], alpha: u8) -> [u8; 4] {
    let half = |v: u8| (v as f32 * 0.5) as u8;
    [half(rgba[0]), half(rgba[1]), half(rgba[2]), alpha]
}

/// The sprites of every visible volume, grouped by volume (normal / additive), each list nearest first.
/// `view` maps world to view space (depth = |z|); `visible(min, max)` is the box frustum test (FUN_0039C400).
/// `occluded(centre, radius)` is the occluder test FUN_0039E8E0: a volume is skipped when its sphere (centre +0x64,
/// the larger of its radii) is occluded, a particle with alpha ≥ 0.006 when its sphere (radius `m_particleSize` +0x14) is.
pub fn sprites(pack: &FogPack, camera: Vec3, view: &Mat4, visible: impl Fn(Vec3, Vec3) -> bool, occluded: impl Fn(Vec3, f32) -> bool) -> Vec<(bool, Vec<FogSprite>)> {
    let mut out = Vec::new();
    for v in &pack.volumes {
        let horizontal = Vec3::new(camera.x - v.centre.x, 0.0, camera.z - v.centre.z).length();
        let reach = (horizontal - v.radii[0].max(v.radii[1])).max(0.0);
        if !v.enabled || pack.max_distance < reach || !visible(v.box_min, v.box_max) || occluded(v.centre, v.radii[0].max(v.radii[1])) {
            continue;
        }
        let mut list: Vec<(f32, FogSprite)> = v
            .particles
            .iter()
            .filter_map(|p| {
                let d = view.transform_point3(p.position).z.abs();
                let a = particle_alpha(v, pack.max_distance, d)?;
                if occluded(p.position, v.particle_size) {
                    return None;
                }
                let rgba = sprite_color(p.rgba, (a * 127.0) as i32 as u8);
                Some((d, FogSprite { position: p.position, radius: v.particle_size, rgba }))
            })
            .collect();
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.push((v.additive, list.into_iter().map(|(_, s)| s).collect()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::fogpack::FogParticle;

    fn volume() -> FogVolume {
        FogVolume {
            alpha: 0.5,
            particle_size: 20.0,
            additive: false,
            lit_fog: false,
            tint: Vec3::ONE,
            emissive: 0.0,
            near: 15.0,
            far: 75.0,
            centre: Vec3::ZERO,
            box_min: Vec3::splat(-100.0),
            box_max: Vec3::splat(100.0),
            radii: [100.0, 100.0],
            enabled: true,
            texture: 0,
            particles: vec![
                FogParticle { position: Vec3::new(0.0, 0.0, -45.0), rgba: [10, 20, 30, 0x80] },
                FogParticle { position: Vec3::new(0.0, 0.0, -100.0), rgba: [1, 2, 3, 0x80] },
                FogParticle { position: Vec3::new(0.0, 0.0, -5.0), rgba: [1, 2, 3, 0x80] },
            ],
        }
    }

    #[test]
    fn alpha_ramps_in_holds_and_fades_out() {
        let v = volume();
        assert_eq!(particle_alpha(&v, 500.0, 10.0), None);
        assert!((particle_alpha(&v, 500.0, 45.0).unwrap() - 0.25).abs() < 1e-6);
        assert_eq!(particle_alpha(&v, 500.0, 200.0), Some(0.5));
        assert!((particle_alpha(&v, 500.0, 475.0).unwrap() - 0.25).abs() < 1e-6);
        assert_eq!(particle_alpha(&v, 500.0, 500.0), None);
    }

    #[test]
    fn program_21_halves_rgb_and_truncates() {
        assert_eq!(sprite_color([255, 128, 1, 0x80], 63), [127, 64, 0, 63]);
    }

    #[test]
    fn sprites_are_sorted_nearest_first() {
        let pack = FogPack { max_distance: 500.0, texture_count: 1, volumes: vec![volume()] };
        let s = sprites(&pack, Vec3::ZERO, &Mat4::IDENTITY, |_, _| true, |_, _| false);
        assert_eq!(s.len(), 1);
        let list = &s[0].1;
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].position.z, -45.0);
        // Program 21 halves the RGB: (10, 20, 30) → (5, 10, 15).
        assert_eq!(list[0].rgba, [5, 10, 15, 31]);
        assert_eq!(list[1].rgba[3], 63);
    }
}

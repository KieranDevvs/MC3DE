//! The player cars' and bikes' drop shadow (R-17, GU-131; shadows.md "Car drop shadow"): the car pack's
//! `neonglow.mesh` quad with `vp_shadow`, black, laid on the car's ground frame.

use glam::{Mat3, Vec3};
use mc3_render::DynTri;

/// The shadow colour's GS alpha (0x80 = 1). FUN_002FC880 (0x2FCE64..0x2FCEE8) hands FUN_002F7B20 (0, 0, 0, 1 − `hit`),
/// the alpha × 0.75 outside the garage (DAT_00619B00 ≠ 5); `hit` is the ground probe's fraction (car +0x110). FUN_003B8F90
/// makes it a basecolor alpha, ((int)(a · 255) + 1) >> 1, and program 1's unlit branch multiplies that by the quad's 255
/// colour bytes · 0.0039215 and truncates (one less than the basecolor for any alpha above 0).
pub fn alpha(hit: f32, garage: bool) -> f32 {
    let a = (1.0 - hit) * if garage { 1.0 } else { 0.75 };
    let basecolor = (((a * 255.0) as i32 & 0xFF) + 1) >> 1;
    (basecolor as f32 * 255.0 * 0.003_921_5).floor() / 128.0
}

/// Adds the quad on the ground frame (`neon::ground_frame`: rows, position, hit fraction).
pub fn triangles(quad: &[[[f32; 5]; 3]], (rows, pos, hit): (Mat3, Vec3, f32), garage: bool, out: &mut Vec<DynTri>) {
    let color = [0.0, 0.0, 0.0, alpha(hit, garage)];
    out.extend(quad.iter().map(|t| DynTri {
        corners: t.map(|c| rows * Vec3::new(c[0], c[1], c[2]) + pos),
        uv: t.map(|c| [c[3], c[4]]),
        colors: [color; 3],
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The basecolor alphas read from the PS2 game's draw lists (PCSX2): 108 in the garage with the car 0.0282 m over
    /// the floor, 82 on the road with the car 0.0168 m over it (gu128 state).
    #[test]
    fn alpha_matches_the_live_draws() {
        assert_eq!(alpha((0.5 + 0.1782 - 0.15) / 3.5, true), 107.0 / 128.0);
        assert_eq!(alpha((0.5 + 0.0168) / 3.5, false), 81.0 / 128.0);
        assert_eq!(alpha(1.0, false), 0.0);
    }

    #[test]
    fn the_quad_lies_on_the_ground_frame() {
        let quad = [[[1.0, 0.0, 2.0, 0.25, 0.75], [0.0; 5], [0.0; 5]]];
        let mut out = Vec::new();
        let rows = Mat3::from_rotation_y(std::f32::consts::FRAC_PI_2);
        triangles(&quad, (rows, Vec3::new(10.0, 5.0, 0.0), 0.0), true, &mut out);
        assert!((out[0].corners[0] - Vec3::new(12.0, 5.0, -1.0)).length() < 1e-5, "{:?}", out[0].corners[0]);
        assert_eq!(out[0].uv[0], [0.25, 0.75]);
        assert_eq!(out[0].colors[2], [0.0, 0.0, 0.0, 127.0 / 128.0]);
    }
}

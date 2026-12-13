//! The VU programs' `lighting dir` colour (vu1.md "Lighting", "Program 1"), as scene.wgsl computes it per vertex. The
//! rig's three directions (mem 24..26, model space / 128) and colours / ambient (mem 28..31) give
//! S = Σ_k max(0, −d_k · n) · c_k + ambient, clamped ≤ 1 (`miniw`), and the colour multiplies it by mem 42.
use glam::Vec3;

/// The rig sum before the clamp: ambient + Σ_k max(0, −d_k · n) · c_k (`maxx` 0 per light, then `maddw` the ambient).
pub fn rig_sum(directions: [Vec3; 3], colors: [Vec3; 3], ambient: Vec3, n: Vec3) -> Vec3 {
    (0..3).fold(ambient, |s, k| s + (-directions[k].dot(n)).max(0.0) * colors[k])
}

/// The colour of the named programs 6–17 (vu1.md "Lighting") in PS2 units (1 = 0x80): min(S, 1) × mem 42, `scale` =
/// mem 42 / 128 = basecolor / 128 (`texcombine modulate2x`) or / 255 (otherwise).
pub fn rig_colour(sum: Vec3, scale: Vec3) -> Vec3 {
    sum.min(Vec3::ONE) * scale
}

/// VU program 1's lit branch (the base renderer, batch entry 0x137 → 0x25C..0x2AE with mem 34.x bit value 2 and bit
/// value 1 clear; vu1.md "Program 1"): min(S, 1) × (the +128 colour bytes · 1/255) × mem 42, `ftoi0`. `vcol` is the
/// vertex colour as exported (bytes / 128), so the factor is vcol × 128 / 255: a white (255) vertex leaves the named
/// programs' colour. scene.wgsl (flags bit 15) does the same.
pub fn builtin_lit(sum: Vec3, vcol: Vec3, scale: Vec3) -> Vec3 {
    rig_colour(sum, scale) * vcol * (128.0 / 255.0)
}

/// VU program 1's skinned entry (MSCAL 8, 0x9E..0x136: the riders' and pedestrians' meshes; vu1.md "Program 1"):
/// the normal through the first bone's rotation only, min(S, 1) × (1, 1, 1, 1) × mem 42 whatever mem 34.x holds (the
/// entry does not test the lighting bit) and no vertex colour (+128 holds the weights and bone indices).
pub fn skinned_lit(sum: Vec3, scale: Vec3) -> Vec3 {
    rig_colour(sum, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rig_sum_skips_back_facing_lights() {
        let d = [Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::X];
        let c = [Vec3::splat(0.5), Vec3::splat(0.25), Vec3::new(0.1, 0.2, 0.3)];
        // An up normal faces light 0 (direction down towards it), not light 1; light 2 is side-on.
        let s = rig_sum(d, c, Vec3::splat(0.2), Vec3::Y);
        assert!((s - Vec3::splat(0.7)).length() < 1e-6);
    }

    #[test]
    fn builtin_lit_takes_the_vertex_colour_over_255() {
        // A white (255) vertex: the named programs' colour; wheel_floating_poly's modulate2x basecolor 255 → 255 / 128.
        let scale = Vec3::splat(255.0 / 128.0);
        let white = Vec3::splat(255.0 / 128.0);
        let lit = builtin_lit(Vec3::new(0.5, 1.5, 1.0), white, scale);
        assert!((lit - rig_colour(Vec3::new(0.5, 1.5, 1.0), scale)).length() < 1e-6);
        assert!((lit - Vec3::new(0.5, 1.0, 1.0) * scale).length() < 1e-6);
        // A half-grey vertex (128) under `texcombine modulate` (basecolor 255 → mem 42 = 128): 128 / 255 of the rig.
        let half = builtin_lit(Vec3::ONE, Vec3::ONE, Vec3::ONE);
        assert!((half - Vec3::splat(128.0 / 255.0)).length() < 1e-6);
    }

    #[test]
    fn skinned_lit_has_no_vertex_colour() {
        assert_eq!(skinned_lit(Vec3::splat(2.0), Vec3::splat(128.0 / 255.0)), Vec3::splat(128.0 / 255.0));
    }
}

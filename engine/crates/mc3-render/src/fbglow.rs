//! The frame-buffer glow (glow.md "Pass chain", R-15): `tune/hdr/<variant>_hdrparam0.mcfbglowparams` drives a chain
//! of GS sprites that FUN_001CD4E8 runs over the finished frame of a one-player view (the view draw FUN_005116C0 calls
//! it at 0x511C18 only while the session's local player count +0x50 is 1), after the scene loop and the race's marker
//! draw and before the glow lists (FUN_00252520), the sun and the HUD:
//!
//! 1. the frame (512 × 448) into the top-left 256 × 256 of +8 (packet 0x68BD40, FUN_001C88E0: u = 2x, v = 1.75y),
//!    vertex colour 0x80FFFFFF halved: texel × 0x7F >> 7, alpha kept;
//! 2. that into the 128 × 128 +0x1C (packet 0x68BAC0: u = 2x, v = 2y), again × 0x7F >> 7, with `ALPHA_1` 0x88
//!    (Cs·As >> 7) when `m_useFbAlpha`, else 0x0A (Cs);
//! 3. an untextured sprite of colour int(`m_minLevels`.rgb · 255) with 0x81: B = max(B − m, 0);
//! 4. one with 0x7F00000069: B = min(B + (B · 127 >> 7), 255);
//! 5. +0x20 cleared to black (the 8 × 8 white texture DAT_006F4864 × colour 0x80000000), then the horizontal blur
//!    (packet 0x690080, FUN_001C8318) into it and the vertical one (0x68CE00, FUN_001C8608) back into +0x1C: per kept
//!    tap a sprite shifted by int(x · 16) / 16 texels, colour c = int(w · `m_horizAlpha` · 255) & 0xFF halved by
//!    FUN_001C8000, the first a copy (0xA8) and the rest added (0x68), each clamped at 255;
//! 6. the composite (packet 0x68BFC0, FUN_001C81E8): +0x1C's texels (3, 3)..(128, 128) stretched over the frame's
//!    (0, 0)..(509, 445) with colour 0x80FFFFFF not halved (texel × 255 >> 7), added (mode 7, Cs + Cd).
//!
//! The work textures are made by FUN_0052C008 with the default flags +0x8C = 0x70001, which FUN_0052BDD0 turns into
//! CLAMP 5 (clamp both ways) and TEX1 0x120 (bilinear). GS sprites sample at the pixel's integer coordinate and bilinear
//! takes the texels around (u − ½, v − ½), which is a GPU's texel-centre convention at the normalised (u, v) / size.

use bytemuck::{Pod, Zeroable};

/// Most taps a `.mcfbglowparams` keeps (`m_blurRadius` is 19 or 20 in every shipped file).
pub const MAX_TAPS: usize = 32;
/// The first copy's target size (+8's top-left 256 × 256).
pub const COPY_SIZE: u32 = 256;
/// The blur buffers' size (glow object +0xD8 = 0x80, set by the constructor FUN_001C8AB8).
pub const WORK_SIZE: u32 = 128;
/// The PS2 frame (DAT_0070E510 × DAT_0070E514) the chain's packets are built for.
pub const PS2_FRAME: (f32, f32) = (512.0, 448.0);

/// The fields of an `mcFbGlowParams` (registration FUN_001CDD50) the chain reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// `m_minLevels` (+0x10).
    pub min_levels: [f32; 4],
    /// `m_useFbAlpha` (+0x30).
    pub use_fb_alpha: bool,
    /// `m_horizAlpha` (+0x34): both blur packets' tap colours (nothing reads `m_vertAlpha` +0x38).
    pub horiz_alpha: f32,
    /// `m_blurRadius` (+0x44).
    pub blur_radius: i32,
    /// (`radius_scaleN`, `ampN`) for N < `m_numGaussians` (+0x48).
    pub gaussians: Vec<(f32, f32)>,
}

/// The glow as the renderer draws it: everything the chain needs, already in GS integers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FbGlow {
    pub use_fb_alpha: bool,
    /// The threshold sprite's colour bytes.
    pub min_levels: [u8; 3],
    /// Per kept tap: the offset in 1 / 16 texels (int(x · 16), truncated) and the sprite colour byte c.
    pub taps: [(i32, u8); MAX_TAPS],
    pub tap_count: usize,
}

/// FUN_001CDF00: with h = (R − 1) / 2, tap i in 0..R sits at x = i − h with weight Σ amp_g · exp(−rs_g · x² / h²); taps
/// with weight above 0.01 are kept as (x, w), in order.
pub fn kernel(radius: i32, gaussians: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let h = (radius as f32 - 1.0) * 0.5;
    let h2 = h * h;
    (0..radius.max(0))
        .filter_map(|i| {
            let x = i as f32 - h;
            let q = x * x / h2;
            let w: f32 = gaussians.iter().map(|&(rs, amp)| 1.0 / (q * rs).exp() * amp).sum();
            (w > 0.01).then_some((x, w))
        })
        .collect()
}

impl FbGlow {
    /// The chain's values from the tune: the taps' offsets int(x · 16) and colours int(w · `m_horizAlpha` · 255) &
    /// 0xFF (FUN_001C8318 at 0x1C8430..0x1C8498, cvt.w.s truncating), the threshold colour int(c · 255).
    pub fn from_params(p: &Params) -> FbGlow {
        let mut taps = [(0, 0); MAX_TAPS];
        let kept = kernel(p.blur_radius, &p.gaussians);
        let tap_count = kept.len().min(MAX_TAPS);
        for (t, &(x, w)) in taps.iter_mut().zip(&kept) {
            *t = ((x * 16.0) as i32, ((w * p.horiz_alpha * 255.0) as i32 & 0xFF) as u8);
        }
        let byte = |c: f32| ((c * 255.0) as i32 & 0xFF) as u8;
        FbGlow { use_fb_alpha: p.use_fb_alpha, min_levels: [byte(p.min_levels[0]), byte(p.min_levels[1]), byte(p.min_levels[2])], taps, tap_count }
    }
}

/// GS modulate: (texel × vertex colour) >> 7.
pub fn modulate(texel: u32, color: u32) -> u32 {
    (texel * color) >> 7
}

/// Steps 1 and 2 for one channel of a frame texel: two copies with the halved colour 0x7F, then Cs·As >> 7 when the
/// frame's alpha is used (`alpha`: the frame alpha byte, 0x80 = 1).
pub fn source(texel: u32, alpha: u32, use_fb_alpha: bool) -> u32 {
    let c = modulate(modulate(texel, 0x7F), 0x7F);
    if use_fb_alpha { (c * alpha) >> 7 } else { c }
}

/// Steps 3 and 4: (Cd − Cs)·0x80 >> 7 clamped at 0, then Cd·0x7F >> 7 + Cd clamped at 255.
pub fn threshold(b: u32, min_level: u32) -> u32 {
    let b = b.saturating_sub(min_level);
    (b + ((b * 127) >> 7)).min(255)
}

/// One tap's contribution: the texel × (c >> 1) >> 7 (FUN_001C8000 halves the colour's RGB).
pub fn tap(texel: u32, c: u8) -> u32 {
    modulate(texel, (c >> 1) as u32)
}

/// One step of the GS's bilinear (fbglow.wgsl / sun.wgsl `gs_lerp`): a + ((b − a) · f >> 4) with a 4-bit fraction f,
/// floored. Matched against PCSX2's software renderer (GU-128, glow.md "GS rounding"): the chain's copy, blur and
/// composite reproduce the PS2's work buffer and frame exactly with this and not with a rounded float blend.
pub fn gs_lerp(a: i32, b: i32, f: i32) -> i32 {
    a + (((b - a) * f) >> 4)
}

/// A GS bilinear sample (TEX1 0x120) of `texel(x, y)` (the caller clamps or wraps) at the sprite coordinate (u, v)
/// in 1 / 16 texels: the texels around (u − 8, v − 8) / 16, along u for both rows, then along v.
pub fn gs_bilinear(texel: impl Fn(i32, i32) -> i32, u: i32, v: i32) -> i32 {
    let (gu, gv) = (u - 8, v - 8);
    let (x, y, fx, fy) = (gu >> 4, gv >> 4, gu & 15, gv & 15);
    let top = gs_lerp(texel(x, y), texel(x + 1, y), fx);
    let bottom = gs_lerp(texel(x, y + 1), texel(x + 1, y + 1), fx);
    gs_lerp(top, bottom, fy)
}

/// Whether a blur tap at offset `off` (texels) covers destination row / column `p` (fbglow.wgsl `fb_tap_covers`): the
/// horizontal packet (FUN_001C8318) trims each sprite to the 128 buffer on both sides (x from max(off, 0) to
/// 128 + min(off, 0)); the vertical one (FUN_001C8608) trims only the start, so a tap with off < 0 covers every row
/// with its V running from −off to 128 − off, past the buffer into the clamp (CLAMP 5: the last row).
pub fn tap_covers(p: f32, off: f32, horizontal: bool) -> bool {
    p >= off && (p < 128.0 + off || (!horizontal && off < 0.0))
}

/// The composite's addition: texel × 0xFF >> 7 added to the frame, clamped.
pub fn composite(frame: u32, texel: u32) -> u32 {
    (frame + modulate(texel, 0xFF)).min(255)
}

/// Phase 4's alpha sprite (FUN_00561F18, glow.md "Phase 4"): colour mask 8 and the destination alpha test DATE / DATM
/// 1 (TEST 0xC000, DAT_00615E28[2]), so a frame alpha with bit 7 set becomes the reflection target's texel × 0x80 >> 7
/// (RGBAQ 0x80808080) and any other is kept.
pub fn phase4_alpha(frame: u8, target: u8) -> u8 {
    if frame & 0x80 != 0 {
        modulate(target as u32, 0x80) as u8
    } else {
        frame
    }
}

/// Phase 4's colour sprite (FUN_00561F18's first FUN_002AE670, glow.md "Phase 4"): the target texel under RGBAQ
/// 0x80808080 (modulate: the texel) with colour mask 7 and `ALPHA_1` 0x58, (Cs − 0)·Ad >> 7 + Cd clamped, Ad the frame
/// alpha byte before the alpha sprite rewrites it (`frame_alpha`, 0x80 = 1). Its alpha test (state 6 GREATER, AREF
/// state 0x40 → 0x20) fails with AFAIL 3 (RGB only), so every pixel takes the colour.
pub fn phase4_color(frame: u8, frame_alpha: u8, target: u8) -> u8 {
    (frame as u32 + ((modulate(target as u32, 0x80) * frame_alpha as u32) >> 7)).min(255) as u8
}

/// The horizontal scale of phase 4's camera against the view's: the library's target bind (texture dictionary vt+0x18,
/// FUN_002B9DF8) sets the screen size to the target's 256 × 256 (FUN_0052A7E8) and resets the copied camera's viewport
/// to it (FUN_00530EB8 → FUN_00530F30(0, 1, camera, 0, 0, 256, 256)), whose aspect +0x134 = DAT_0061C318 · 256 / 256
/// then rebuilds the perspective (FUN_005311F0 with the camera's FOV +0x19C and aspect +0x1A0 = 0, the main cameras'
/// FUN_0031EE38 value): DAT_0061C318 = display aspect · 448 / 512 (FUN_00527DE0), so against the view's
/// DAT_0061C318 · 512 / 448 the target's x is 512 / 448 wider in clip space at the same vertical FOV.
pub const PHASE4_X_SCALE: f32 = PS2_FRAME.0 / PS2_FRAME.1;

/// Phase 4's camera: the view's projection × view with clip x scaled by [`PHASE4_X_SCALE`].
pub fn phase4_camera(view_proj: glam::Mat4) -> glam::Mat4 {
    glam::Mat4::from_scale(glam::Vec3::new(PHASE4_X_SCALE, 1.0, 1.0)) * view_proj
}

/// The reflection sky's camera (FUN_0025C1E8 with its mirror flag): the sky hat at the camera with the y row of its
/// matrix (and the offset, 0 in every file) negated, so `sky_view_proj` × diag(1, −1, 1).
pub fn reflection_sky(sky_view_proj: glam::Mat4) -> glam::Mat4 {
    sky_view_proj * glam::Mat4::from_scale(glam::Vec3::new(1.0, -1.0, 1.0))
}

/// The uniform the glow shader reads.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GlowUniform {
    /// The scene target's size.
    pub scene: [f32; 4],
    /// x: 1 with `m_useFbAlpha`, y: the tap count.
    pub params: [u32; 4],
    /// The threshold bytes.
    pub min_levels: [f32; 4],
    /// Per tap: the offset in texels (int(x · 16) / 16) and the colour byte.
    pub taps: [[f32; 4]; MAX_TAPS],
}

impl GlowUniform {
    pub fn new(g: &FbGlow, scene: (u32, u32)) -> GlowUniform {
        let mut taps = [[0.0; 4]; MAX_TAPS];
        for (t, &(off, c)) in taps.iter_mut().zip(&g.taps[..g.tap_count]) {
            *t = [off as f32 / 16.0, c as f32, 0.0, 0.0];
        }
        GlowUniform {
            scene: [scene.0 as f32, scene.1 as f32, 0.0, 0.0],
            params: [g.use_fb_alpha as u32, g.tap_count as u32, 0, 0],
            min_levels: [g.min_levels[0] as f32, g.min_levels[1] as f32, g.min_levels[2] as f32, 0.0],
            taps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase4_replaces_only_alpha_with_bit_7() {
        // A city wall (texel 0x80 × vertex 0x80) takes the target's alpha; the sky (0x17) and a decal (0) keep theirs.
        assert_eq!(phase4_alpha(0x80, 0x0C), 0x0C);
        assert_eq!(phase4_alpha(0x80, 0), 0);
        assert_eq!(phase4_alpha(0xFF, 0x30), 0x30);
        assert_eq!(phase4_alpha(0x17, 0x30), 0x17);
        assert_eq!(phase4_alpha(0x7F, 0x30), 0x7F);
        assert_eq!(phase4_alpha(0, 0x30), 0);
    }

    #[test]
    fn phase4_colour_adds_the_target_by_the_frame_alpha() {
        // A wall (alpha 0x80) takes the whole texel, the road's grain (30) 30 / 128 of it, the clear (0) none.
        assert_eq!(phase4_color(0x40, 0x80, 0x30), 0x70);
        assert_eq!(phase4_color(0x40, 30, 0x30), 0x40 + 11);
        assert_eq!(phase4_color(0x40, 0, 0xFF), 0x40);
        assert_eq!(phase4_color(0xF0, 0x80, 0x30), 0xFF);
    }

    #[test]
    fn phase4_camera_widens_x_by_512_over_448() {
        // A point at the edge of the view (ndc x 0.875) reaches the target's edge.
        let proj = glam::Mat4::perspective_rh(1.0, 4.0 / 3.0, 0.25, 1000.0);
        let p = proj * glam::Vec4::new(0.0, 0.0, -10.0, 1.0);
        let edge = glam::Vec4::new(0.875 * p.w, 0.3 * p.w, p.z, p.w);
        let q = glam::Mat4::from_scale(glam::Vec3::new(PHASE4_X_SCALE, 1.0, 1.0)) * edge;
        assert!((q.x / q.w - 1.0).abs() < 1e-6 && (q.y / q.w - 0.3).abs() < 1e-6);
        let m = phase4_camera(proj);
        assert!((m.x_axis.x - proj.x_axis.x * 8.0 / 7.0).abs() < 1e-6 && m.y_axis.y == proj.y_axis.y);
    }

    #[test]
    fn reflection_sky_mirrors_the_dome_below_the_camera() {
        // Looking along −z, a dome point 40 up lands above the centre in the main sky and below it mirrored.
        let proj = glam::Mat4::perspective_rh(1.0, 1.0, 0.25, 1000.0);
        let p = glam::Vec4::new(0.0, 40.0, -100.0, 1.0);
        let up = proj * p;
        let down = reflection_sky(proj) * p;
        assert!(up.y / up.w > 0.0);
        assert!((down.y / down.w + up.y / up.w).abs() < 1e-6);
        assert!((down.x - up.x).abs() < 1e-6 && (down.w - up.w).abs() < 1e-6);
    }

    fn atlanta_midnight_clear() -> Params {
        // tune/hdr/atlanta_midnight_clear_hdrparam0.mcfbglowparams.
        Params { min_levels: [0.465780, 0.465780, 0.465780, 0.0], use_fb_alpha: true, horiz_alpha: 0.1, blur_radius: 20, gaussians: vec![(0.179999, 0.239998), (4.5, 0.409998)] }
    }

    #[test]
    fn kernel_spans_the_radius_with_half_integer_offsets() {
        let k = kernel(20, &[(0.18, 0.24), (4.5, 0.41)]);
        // h = 9.5: x = −9.5 .. 9.5; at the ends q = 1: 0.24 e^−0.18 + 0.41 e^−4.5 = 0.2050, kept.
        assert_eq!(k.len(), 20);
        assert_eq!(k[0].0, -9.5);
        assert_eq!(k[19].0, 9.5);
        assert!((k[0].1 - (0.24 * (-0.18f32).exp() + 0.41 * (-4.5f32).exp())).abs() < 1e-6);
        // Symmetric, largest at the centre pair (x = ±0.5).
        assert!((k[9].1 - k[10].1).abs() < 1e-6 && k[9].1 > k[0].1);
        // Weights at or below 0.01 are dropped: one narrow gaussian keeps only the middle taps.
        let narrow = kernel(20, &[(50.0, 1.0)]);
        assert!(narrow.len() < 20 && narrow.iter().all(|&(_, w)| w > 0.01));
        // An odd radius has a tap at 0.
        assert_eq!(kernel(19, &[(0.18, 0.24)])[9].0, 0.0);
    }

    #[test]
    fn taps_are_sixteenths_and_colour_bytes() {
        let g = FbGlow::from_params(&atlanta_midnight_clear());
        assert_eq!(g.tap_count, 20);
        // x = −9.5 → int(−152.0) = −152; x = 0.5 → 8.
        assert_eq!(g.taps[0].0, -152);
        assert_eq!(g.taps[10].0, 8);
        // Centre weight 0.24·e^(−0.18·0.25/90.25) + 0.41·e^(−4.5·0.25/90.25) = 0.64478; × 0.1 × 255 → 16.
        assert_eq!(g.taps[10].1, 16);
        // m_minLevels 0.46578 · 255 = 118.77 → 118.
        assert_eq!(g.min_levels, [118, 118, 118]);
        assert!(g.use_fb_alpha);
    }

    #[test]
    fn source_copies_halve_and_weight_by_the_frame_alpha() {
        // 255 → 253 → 251 through the two 0x7F copies.
        assert_eq!(source(255, 0x80, false), 251);
        assert_eq!(source(255, 0x80, true), 251);
        // Frame alpha 0x40 halves it; alpha 0 removes it.
        assert_eq!(source(255, 0x40, true), 125);
        assert_eq!(source(255, 0, true), 0);
        assert_eq!(source(255, 0, false), 251);
    }

    #[test]
    fn threshold_subtracts_then_nearly_doubles() {
        assert_eq!(threshold(100, 118), 0);
        // 200 − 118 = 82; 82 + (82·127 >> 7) = 82 + 81 = 163.
        assert_eq!(threshold(200, 118), 163);
        assert_eq!(threshold(255, 0), 255, "clamped");
    }

    #[test]
    fn taps_and_composite_modulate_as_the_gs() {
        // c = 16 → 8: 255 · 8 >> 7 = 15.
        assert_eq!(tap(255, 16), 15);
        assert_eq!(tap(255, 1), 0, "an odd colour's low bit is lost");
        // texel 100 → 100·255 >> 7 = 199 added.
        assert_eq!(composite(10, 100), 209);
        assert_eq!(composite(200, 100), 255);
    }

    #[test]
    fn gs_bilinear_floors_each_4_bit_step() {
        // Halfway between 0 and 255 is 127 (a rounded blend gives 128); a downward step floors below the midpoint.
        assert_eq!(gs_lerp(0, 255, 8), 127);
        assert_eq!(gs_lerp(255, 0, 8), 127);
        assert_eq!(gs_lerp(0, 3, 5), 0, "15 >> 4");
        assert_eq!(gs_lerp(3, 0, 5), 2, "3 + (−15 >> 4)");
        // A 2 × 2 checker at its centre: both rows 127, then 127 (the float blend reads 127.5 → 128).
        let checker = |x: i32, y: i32| if (x.clamp(0, 1) + y.clamp(0, 1)) % 2 == 0 { 0 } else { 255 };
        assert_eq!(gs_bilinear(checker, 16, 16), 127);
        // On a texel centre (u = 8 + 16 · i) the sample is the texel; at the pixel's integer u it is the mean of two.
        let ramp = |x: i32, _y: i32| x.clamp(0, 7) * 10;
        assert_eq!(gs_bilinear(ramp, 8 + 16 * 3, 8), 30);
        assert_eq!(gs_bilinear(ramp, 16 * 3, 8), 25);
        // Three quarters of the way (f = 12): 20 + (10 · 12 >> 4) = 27.
        assert_eq!(gs_bilinear(ramp, 8 + 16 * 2 + 12, 8), 27);
    }

    #[test]
    fn vertical_taps_above_the_centre_run_into_the_clamp() {
        // x = −9 (FUN_001C8318 / FUN_001C8608 with int(x · 16) = −144): horizontally pixels 0..118, vertically all 128.
        assert!(tap_covers(118.0, -9.0, true) && !tap_covers(119.0, -9.0, true));
        assert!(tap_covers(127.0, -9.0, false));
        // x = +9: from 9 in both directions, to the end.
        assert!(!tap_covers(8.0, 9.0, true) && tap_covers(9.0, 9.0, true) && tap_covers(127.0, 9.0, false));
        assert!(!tap_covers(8.0, 9.0, false));
        // Half-texel taps (R = 20): x = 0.5 starts at pixel 1, x = −9.5 ends at 118 across.
        assert!(!tap_covers(0.0, 0.5, true) && tap_covers(1.0, 0.5, true));
        assert!(tap_covers(118.0, -9.5, true) && !tap_covers(119.0, -9.5, true));
    }

    #[test]
    fn uniform_carries_texel_offsets() {
        let g = FbGlow::from_params(&atlanta_midnight_clear());
        let u = GlowUniform::new(&g, (512, 448));
        assert_eq!(u.taps[0][0], -9.5);
        assert_eq!(u.taps[10], [0.5, 16.0, 0.0, 0.0]);
        assert_eq!(u.params[..2], [1, 20]);
        assert_eq!(u.scene[..2], [512.0, 448.0]);
    }
}

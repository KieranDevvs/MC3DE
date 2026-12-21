//! The VU programs' `lighting dir` colour (vu1.md "Lighting", "Program 1"), as scene.wgsl computes it per vertex. The
//! rig's three directions (mem 24..26, model space / 128) and colours / ambient (mem 28..31) give
//! S = Σ_k max(0, −d_k · n) · c_k + ambient, clamped ≤ 1 (`miniw`), and the colour multiplies it by mem 42.
use glam::{Vec3, Vec4};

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

/// VU program 1's byte factor I (`loi` 0x3B807FED at 0x25D, vu1.md "Program 1"): a hair under 1 / 255, so a 255
/// byte gives 0.99998 and `ftoi0` drops the last step (64 → 63, 128 → 127).
pub const VU_BYTE: f32 = f32::from_bits(0x3B80_7FED);

/// A `.mesh` Cpv channel as the mesh compiler FUN_002AB0C0 packs it (FUN_002A9F20): ⌊min(c · 255 + 0.5, 255)⌋.
pub fn cpv_byte(c: f32) -> u8 {
    (c * 255.0 + 0.5).min(255.0) as u8
}

/// Mem 42 as the state replay FUN_002AD1D8 builds it (vu1.md "Lighting"; 0x2AD948..0x2AD9EC): the stored basecolor
/// (rgb, alpha (a + 1) >> 1) when the instance colour (state 0x0E) is the neutral 0x80FFFFFF, the instance colour when
/// the stored basecolor is 0x80FFFFFF, else their product (rgb · rgb >> 8, alpha · alpha >> 7); rgb × 1 for `texcombine
/// modulate2x` (state 0x2D = 2) else × 128 / 255.
pub fn mem42(basecolor: [u8; 4], instance: [u8; 4], modulate2x: bool) -> Vec4 {
    let k = if modulate2x { 1.0 } else { 128.0 / 255.0 };
    let stored = [basecolor[0] as u32, basecolor[1] as u32, basecolor[2] as u32, (basecolor[3] as u32 + 1) >> 1];
    let inst = instance.map(|b| b as u32);
    const NEUTRAL: [u32; 4] = [0xFF, 0xFF, 0xFF, 0x80];
    let m = if inst == NEUTRAL {
        stored
    } else if stored == NEUTRAL {
        inst
    } else {
        [(stored[0] * inst[0]) >> 8, (stored[1] * inst[1]) >> 8, (stored[2] * inst[2]) >> 8, (stored[3] * inst[3]) >> 7]
    };
    Vec4::new(m[0] as f32 * k, m[1] as f32 * k, m[2] as f32 * k, m[3] as f32)
}

/// VU program 1's lit branch in bytes (0x25C..0x2AE): ftoi0(min(S, 1) × (+128 byte · I) × mem 42), S.w = 1 (the rig's
/// ambient quad carries w = 1, mem 31).
pub fn builtin_lit_bytes(sum: Vec3, vertex: [u8; 4], mem42: Vec4) -> [u32; 4] {
    let s = sum.min(Vec3::ONE).extend(1.0);
    let v = Vec4::from_array(vertex.map(|b| b as f32 * VU_BYTE));
    (s * v * mem42).to_array().map(|x| x.max(0.0) as u32)
}

/// VU program 15's colour (`cpv_distort_vtx_dc`, 0xCB..0xF7, vu1.md program 15; GU-125): ftoi0(min(S, 1) × (1, 1, 1,
/// 1) × mem 42) with S.w = 1 (mem 28..30.w = 0, mem 31.w = 1), so no vertex colour (the +128 quad is the bone
/// weights) and the alpha is mem 42.w alone (scene.wgsl flags bit 2).
pub fn program15_bytes(sum: Vec3, mem42: Vec4) -> [u32; 4] {
    (sum.min(Vec3::ONE).extend(1.0) * mem42).to_array().map(|x| x.max(0.0) as u32)
}

/// The GS's MODULATE (TFX 0): (T · C) >> 7 per channel, clamped to 255 (texel alpha 0x80 = 1).
pub fn gs_modulate(texel: [u32; 4], colour: [u32; 4]) -> [u32; 4] {
    std::array::from_fn(|i| ((texel[i] * colour[i]) >> 7).min(255))
}

/// Program 7's texgen colour (`noise_cn_pointlight_dc`, 0x160..0x1B4, vu1.md "Program 7's texgen"): (1, 1, 1, F) ×
/// mem 42 whatever the `lighting` state, F = min(max((n_c.w + 1) · mem 53.w, mem 53.y), mem 53.z) (`addz.w`,
/// `mulw.w`, `maxy.w`, `miniz.w`); no rig.
pub fn texgen7_colour(n_c_w: f32, mem53: Vec4, mem42: Vec4) -> Vec4 {
    let f = ((n_c_w + 1.0) * mem53.w).max(mem53.y).min(mem53.z);
    Vec4::new(1.0, 1.0, 1.0, f) * mem42
}

/// One `train.shadert` texel as the segment draw FUN_00213DD0 leaves it (scene.wgsl `fs_train`): pass 3 (the diffuse,
/// basecolor 255, `lighting dir`) where its alpha passes AREF 2, the opaque Cs; else pass 1 (the white `none` texture,
/// basecolor 22 / 127) with its blend alpha. Returns (rgb bytes, alpha of 0x80, pass 3 drawn). `sum` is the car's own
/// rig sum, `cpv` the mesh's vertex colour, `texel` the diffuse (alpha 0x80 = 1). Pass 2, laid over pass 1 by
/// `train_reflection_alpha`, is folded in by scene.wgsl.
pub fn train_body(sum: Vec3, cpv: Vec4, texel: [u8; 4]) -> ([u32; 3], u32, bool) {
    const NEUTRAL: [u8; 4] = [0xFF, 0xFF, 0xFF, 0x80];
    let v = cpv.to_array().map(cpv_byte);
    let t = texel.map(|b| b as u32);
    let c3 = gs_modulate(t, builtin_lit_bytes(sum, v, mem42([255, 255, 255, 255], NEUTRAL, false)));
    if c3[3] > 2 {
        return ([c3[0], c3[1], c3[2]], 128, true);
    }
    let c1 = gs_modulate([255, 255, 255, 128], builtin_lit_bytes(sum, v, mem42([22, 22, 22, 127], NEUTRAL, false)));
    ([c1[0], c1[1], c1[2]], c1[3], false)
}

/// The train class's mem 53 (FUN_003B6558 → FUN_003B5FF0: 0x3ECCCCCD, 0.5, 1, 1.5).
pub const TRAIN_MEM53: [f32; 4] = [0.4, 0.5, 1.0, 1.5];

/// `train.shadert` pass 2's blend alpha (of 0x80) for an environment-map texel alpha `env_a` (0x80 = 1): program 7's
/// texgen colour (1, 1, 1, F) × mem 42 (basecolor 255 / 127 under `modulate`: (128, 128, 128, 64)), `ftoi0`, then the
/// GS's (T · C) >> 7: env_a × ⌊64 · F⌋ / 128 with F = clamp((n_c.w + 1) · 1.5, 0.5, 1) (`texgen7_colour`).
pub fn train_reflection_alpha(n_c_w: f32, env_a: f32) -> f32 {
    let c = texgen7_colour(n_c_w, Vec4::from_array(TRAIN_MEM53), mem42([255, 255, 255, 127], [0xFF, 0xFF, 0xFF, 0x80], false));
    env_a * c.w.floor() / 128.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_renderer_car_templates_drop_ftoi0s_step() {
        // GU-127: scene.wgsl flags bit 15 (`wheel_inner`, `wheel_floating_poly`, `single_pass_wheel`) in the VU's
        // integers. A white (255) vertex under a saturated rig and basecolor 255 under `modulate` (mem 42 = 128):
        // ftoi0(255 · I · 128) = 127, so a white full texel gives (255 · 127) >> 7 = 253 with alpha 127 of 0x80.
        let m = mem42([255, 255, 255, 255], [0xFF, 0xFF, 0xFF, 0x80], false);
        let c = builtin_lit_bytes(Vec3::ONE, [255; 4], m);
        assert_eq!(c, [127; 4]);
        assert_eq!(gs_modulate([255, 255, 255, 128], c), [253, 253, 253, 127]);
        // Products that are not whole PS2 units floor as before: half the rig gives ⌊63.998⌋ = 63.
        assert_eq!(builtin_lit_bytes(Vec3::splat(0.5), [255; 4], m)[0], 63);
    }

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

    #[test]
    fn mem42_halves_rgb_unless_modulate2x_and_halves_the_stored_alpha() {
        let neutral = [0xFF, 0xFF, 0xFF, 0x80];
        // train.shadert pass 1 under the neutral instance colour: the stored basecolor 22, × 128 / 255; alpha (127 + 1)
        // >> 1 = 64.
        let m = mem42([22, 22, 22, 127], neutral, false);
        assert!((m.x - 22.0 * 128.0 / 255.0).abs() < 1e-5 && m.w == 64.0);
        // basecolor 255 under modulate2x: 255; alpha (255 + 1) >> 1 = 128.
        assert_eq!(mem42([255, 255, 255, 255], neutral, true), Vec4::new(255.0, 255.0, 255.0, 128.0));
        // A non-neutral instance colour multiplies (rgb >> 8, alpha >> 7); over basecolor 0x80FFFFFF it is taken as is.
        assert_eq!(mem42([22, 22, 22, 127], [0x80, 0x40, 0xFF, 0x40], true), Vec4::new(11.0, 5.0, 21.0, 32.0));
        assert_eq!(mem42([255, 255, 255, 255], [0x80, 0x40, 0xFF, 0x40], true), Vec4::new(128.0, 64.0, 255.0, 64.0));
    }

    #[test]
    fn program_1_byte_factor_drops_the_last_step() {
        assert!(VU_BYTE < 1.0 / 255.0);
        // A white vertex under alpha 64: 63, which fails `alpharef 127` (AREF 63, GREATER).
        let m = mem42([22, 22, 22, 127], [0xFF, 0xFF, 0xFF, 0x80], false);
        assert_eq!(builtin_lit_bytes(Vec3::ONE, [255; 4], m)[3], 63);
        // Lit to the clamp under basecolor 255 (modulate): 127.
        let m = mem42([255; 4], [0xFF, 0xFF, 0xFF, 0x80], false);
        assert_eq!(builtin_lit_bytes(Vec3::splat(3.0), [255; 4], m), [127, 127, 127, 127]);
        // A dark rig scales it: 0.5 → 63.
        assert_eq!(builtin_lit_bytes(Vec3::splat(0.5), [255; 4], m)[0], 63);
    }

    #[test]
    fn program_15_takes_no_vertex_colour() {
        // GU-125: the traffic's `ambient_emissive_brakelight` after the first car's body: basecolor 0x80FFFFFF over
        // the neutral instance colour, `modulate`: mem 42 = 128 each, so a saturated rig gives the texel itself with
        // its own alpha, whatever the shell's vertex alpha (0 or 1 / 255 in the data).
        let neutral = [0xFF, 0xFF, 0xFF, 0x80];
        let brake = Vec4::new(128.0, 128.0, 128.0, 128.0);
        assert_eq!(program15_bytes(Vec3::splat(2.0), brake), [128; 4]);
        assert_eq!(gs_modulate([200, 100, 50, 96], program15_bytes(Vec3::splat(2.0), brake)), [200, 100, 50, 96]);
        // A dark rig scales the colour, not the alpha.
        assert_eq!(program15_bytes(Vec3::new(0.5, 0.25, 0.0), brake), [64, 32, 0, 128]);
        // The first car's window: basecolor 0x00FFFFFF, mem 42.w = 0, As = 0 (depth only under the normal blend).
        assert_eq!(program15_bytes(Vec3::ONE, mem42([255, 255, 255, 0], neutral, false))[3], 0);
        // `ambient_body`: the paint byte × 128 / 255 and the fade's alpha byte; `lit_textured_damage_noHDR`
        // (basecolor 255 255 255 0): alpha 0, and 255 × 128 / 255 is 128 in f32.
        let body = mem42([200, 100, 50, 0], neutral, false);
        assert_eq!(program15_bytes(Vec3::ONE, body), [100, 50, 25, 0]);
        assert_eq!(program15_bytes(Vec3::ONE, mem42([255, 255, 255, 0], neutral, false)), [128, 128, 128, 0]);
    }

    #[test]
    fn cpv_bytes_round_and_clamp() {
        assert_eq!(cpv_byte(1.0), 255);
        assert_eq!(cpv_byte(0.6), 153);
        assert_eq!(cpv_byte(0.5), 128);
        assert_eq!(cpv_byte(2.0), 255);
    }

    #[test]
    fn program_7_texgen_colour_is_the_fresnel_term_without_the_rig() {
        // masked_chrome's class mem 53 (0.8, 1, 1, 1): F = 1, so the colour is mem 42.
        let m = Vec4::new(128.0, 64.0, 32.0, 64.0);
        assert_eq!(texgen7_colour(-0.4, Vec4::new(0.8, 1.0, 1.0, 1.0), m), m);
        // carpaint_novinyl's defaults (0, 0.2, 0.9, 0.99): clamped to [0.2, 0.9].
        let p = Vec4::new(0.0, 0.2, 0.9, 0.99);
        assert_eq!(texgen7_colour(-1.0, p, m).w, 0.2 * 64.0);
        assert_eq!(texgen7_colour(1.0, p, m).w, 0.9 * 64.0);
        assert!((texgen7_colour(-0.5, p, m).w - 0.495 * 64.0).abs() < 1e-4);
    }

    #[test]
    fn train_reflection_alpha_follows_the_class_fresnel() {
        // Facing (n_c.w = −1): F = 0.5 → 32; edge-on (n_c.w = 0): 1.5 → clamped 1 → 64; between: 0.75 → 48.
        assert_eq!(train_reflection_alpha(-1.0, 1.0), 32.0 / 128.0);
        assert_eq!(train_reflection_alpha(0.0, 1.0), 64.0 / 128.0);
        assert_eq!(train_reflection_alpha(-0.5, 1.0), 48.0 / 128.0);
        // The map's own alpha scales it.
        assert_eq!(train_reflection_alpha(0.0, 0.5), 32.0 / 128.0);
    }

    #[test]
    fn train_body_takes_the_diffuse_where_it_passes_else_the_lit_base() {
        // Pass 3, a full-alpha texel lit to the clamp: T · 127 >> 7.
        let (c, a, p3) = train_body(Vec3::ONE, Vec4::ONE, [200, 100, 50, 128]);
        assert!(p3 && a == 128);
        assert_eq!(c, [198, 99, 49]);
        // Half lit with a 0.6 grey vertex (153): ftoi0(0.5 · 0.59999 · 127.498) = 38 → T · 38 >> 7.
        let (c, _, _) = train_body(Vec3::splat(0.5), Vec4::new(0.6, 0.6, 0.6, 1.0), [200, 100, 50, 128]);
        assert_eq!(c, [59, 29, 14]);
        // A window texel (alpha 2 of 0x80): pass 1, white × ftoi0(min(S, 1) · 0.99998 · 11.04) = 11 → 11 · 255 >> 7 = 21,
        // alpha 63.
        let (c, a, p3) = train_body(Vec3::splat(2.0), Vec4::ONE, [255, 255, 255, 2]);
        assert!(!p3);
        assert_eq!((c, a), ([21, 21, 21], 63));
        // Unlit (S = 0): black at the same alpha.
        assert_eq!(train_body(Vec3::ZERO, Vec4::ONE, [0, 0, 0, 0]), ([0, 0, 0], 63, false));
    }
}

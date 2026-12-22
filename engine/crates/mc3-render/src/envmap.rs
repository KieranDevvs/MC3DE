//! The car environment map `__envmap__` (vu1.md "The environment map"): the environment-map manager (DAT_00615B40
//! +0x1D0, FUN_00561378 / FUN_00561540) keeps a 256 × 256 32-bit render target that carpaint's third pass (and the
//! other car shaders binding `__envmap__`) samples. Each view's pass 8 rebuilds it: FUN_00562730 clears it, and after
//! the pass FUN_00562F68 draws, from a 100° (garage) / 140° camera at the view's car looking back at the main camera
//! (FUN_00562530), the intensity into the alpha, the sky hat's second mesh, and the static backdrop scrolled by the
//! camera heading.

use glam::{Mat4, Vec3, Vec4};

/// The target's size (FUN_00561540: +0x20 / +0x24).
pub const SIZE: u32 = 256;
/// `__specular__`'s side (FUN_003B5214: DAT_0061894C / DAT_00618950 = 0x40).
pub const SPECULAR_SIZE: u32 = 64;

/// FUN_00561540: the camera's FOV +0x40, 100° in the garage (DAT_00619B00 = 5), else 140°.
pub const FOV_GARAGE: f32 = 100.0;
pub const FOV: f32 = 140.0;
/// FUN_00562530 → FUN_005311F0(+0x40, 1, 0.25, 1000): aspect 1, near 0.25, far 1000.
pub const NEAR: f32 = 0.25;
pub const FAR: f32 = 1000.0;

/// FUN_00561540: the intensity +0xB8, 0.374 (0x3EBF7CEE) in the garage or at midnight (DAT_00619B10 +4 = 1), else
/// 0.15 (0x3E19999A).
pub const INTENSITY_BRIGHT: f32 = f32::from_bits(0x3EBF_7CEE);
pub const INTENSITY: f32 = f32::from_bits(0x3E19_999A);

/// The subject when the view has no car (the view draw at 0x511A38: (10000, −10000, 0)).
pub const NO_SUBJECT: Vec3 = Vec3::new(10000.0, -10000.0, 0.0);

/// The map as one view draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvMap {
    /// The environment camera's projection × view without translation: the sky hat is drawn at the camera
    /// (FUN_0025C1E8 places it at the matrix position + the skyhat `offset`, 0 in every variant).
    pub sky_view_proj: Mat4,
    /// The camera's whole projection × view, for the city objects (FUN_00563C58). The renderer draws both matrices
    /// through [`gs_depth`] into the 16-bit target.
    pub view_proj: Mat4,
    /// The camera's position and z row (FUN_002410D8's, the view depth's axis).
    pub eye: Vec3,
    pub forward: Vec3,
    /// The backdrop's horizontal offset as a fraction of its width (FUN_00562F68: u0 / width, in [0, 1)).
    pub scroll: f32,
    /// The alpha written over the whole target before the sky (+0xB8, the alpha sprite's colour).
    pub intensity: f32,
}

/// FUN_002410D8(out, dir): the rows of a frame looking along `dir`: z = −dir normalised, x = (z.z, 0, −z.x)
/// normalised, y = z × x; when z is vertical, x = (−z.y, 0, 0) and y = (0, 0, z.y²) (its degenerate branch).
pub fn look_rows(dir: Vec3) -> [Vec3; 3] {
    let len2 = dir.length_squared();
    let z = if len2 > 0.0 { -dir / len2.sqrt() } else { Vec3::ZERO };
    if z.x == 0.0 && z.z == 0.0 {
        return [Vec3::new(-z.y, 0.0, 0.0), Vec3::new(0.0, 0.0, z.x * 0.0 - z.y * -z.y), z];
    }
    let (a, c) = (z.z, -z.x);
    let l2 = a * a + c * c;
    let s = if l2 > 0.0 { 1.0 / l2.sqrt() } else { 0.0 };
    let x = Vec3::new(a * s, 0.0, c * s);
    let y = Vec3::new(z.y * x.z - z.z * x.y, z.z * x.x - z.x * x.z, z.x * x.y - z.y * x.x);
    [x, y, z]
}

/// FUN_00562530: the environment camera's rows and position. The camera sits 1 m above the subject (manager +0x48:
/// the view's car position, or [`NO_SUBJECT`]) and its z row points away from the main camera position (the saved
/// view +0x74..+0x7C), so it looks back at the camera; the x and y rows are then negated (a half turn about z).
pub fn camera(subject: Vec3, eye: Vec3) -> ([Vec3; 3], Vec3) {
    let pos = subject + Vec3::Y;
    let [x, y, z] = look_rows(eye - pos);
    ([-x, -y, z], pos)
}

/// The view matrix of a camera with world rows `rows` at `pos` (camera space x = row 0 · (p − pos), …; it looks
/// along −z as the GL-style projection FUN_005311F0 expects).
pub fn view(rows: [Vec3; 3], pos: Vec3) -> Mat4 {
    let [x, y, z] = rows;
    Mat4::from_cols(
        Vec4::new(x.x, y.x, z.x, 0.0),
        Vec4::new(x.y, y.y, z.y, 0.0),
        Vec4::new(x.z, y.z, z.z, 0.0),
        Vec4::new(-x.dot(pos), -y.dot(pos), -z.dot(pos), 1.0),
    )
}

/// FUN_005311F0 as the engine builds its projections: right-handed, depth 0..1, `fov_y` the full angle.
pub fn projection(fov_y: f32, near: f32, far: f32) -> Mat4 {
    let h = 1.0 / (fov_y * 0.5).tan();
    let r = far / (near - far);
    Mat4::from_cols(Vec4::new(h, 0.0, 0.0, 0.0), Vec4::new(0.0, h, 0.0, 0.0), Vec4::new(0.0, 0.0, r, -1.0), Vec4::new(0.0, 0.0, r * near, 0.0))
}

/// FUN_00562F68's backdrop offset: atan2(right.x, right.z) of the main camera's x row (camera +0x00 / +0x08,
/// FUN_0041CC00), × width / 2π, wrapped into [0, width) (+ width when negative); returned / width.
pub fn scroll(camera_right: Vec3) -> f32 {
    let a = camera_right.x.atan2(camera_right.z) * f32::from_bits(0x3E22_F983);
    if a < 0.0 { a + 1.0 } else { a }
}

/// The map for a view: `subject` the view's car (None: [`NO_SUBJECT`]), `eye` / `camera_right` the main camera's
/// position and x row.
pub fn env_map(subject: Option<Vec3>, eye: Vec3, camera_right: Vec3, garage: bool, midnight: bool) -> EnvMap {
    let (rows, pos) = camera(subject.unwrap_or(NO_SUBJECT), eye);
    let fov = if garage { FOV_GARAGE } else { FOV };
    let p = projection(fov.to_radians(), NEAR, FAR);
    EnvMap { sky_view_proj: p * view(rows, Vec3::ZERO), view_proj: p * view(rows, pos), eye: pos, forward: rows[2], scroll: scroll(camera_right), intensity: if garage || midnight { INTENSITY_BRIGHT } else { INTENSITY } }
}

/// `car_window`'s pass-2 vertex alpha (VU program 10, vu1.md "specular2_dc"): the loop stores F = clamp((n_c.w + 1) ·
/// mem 53.w, mem 53.y, mem 53.z) at +44.w with mem 53 = (EnvScale, Min / 2, Max / 2, Scale) (FUN_003B7AE8), and the
/// pass sends ftoi0(F · mem 52.w), mem 52.w = 255: in PS2 units (1 = 0x80). `params` unhalved, as exported.
/// scene.wgsl's `vs_main` computes the same.
pub fn window_alpha(n_c_w: f32, params: [f32; 4]) -> f32 {
    (255.0 * ((n_c_w + 1.0) * params[3]).clamp(0.5 * params[1], 0.5 * params[2])).floor() / 128.0
}

/// Carbon fibre's pass-3 vertex alpha (VU program 12, vu1.md "carbon_fiber_dc"): F = clamp((n_c.w + 1) · mem 53.w,
/// mem 53.y, mem 53.z) with the class's mem 53 = (0.8, 0.1, 0.8, 1) (FUN_003B86D8), sent as ftoi0(F · mem 42.w),
/// mem 42.w = 0x80: in PS2 units ⌊128 · F⌋ / 128. scene.wgsl's `vs_main` computes the same.
pub fn carbon_alpha(n_c_w: f32) -> f32 {
    (128.0 * ((n_c_w + 1.0) * CARBON_MEM53[3]).clamp(CARBON_MEM53[1], CARBON_MEM53[2])).floor() / 128.0
}

/// Carbon fibre's mem 53 (FUN_003B86D8: 0x3F4CCCCD, 0x3DCCCCCD, 0x3F4CCCCD, 1): the pass-3 texgen scale and the
/// Fresnel clamp's min, max and scale.
pub const CARBON_MEM53: [f32; 4] = [0.8, 0.1, 0.8, 1.0];

/// Carbon fibre's pass 2 colour (program 12 0x416..0x419: (1, 1, 1, 1) × I = 90 (x, y), 50 (z), 255 (w), `ftoi0`).
pub const CARBON_SPECULAR_RGB: [f32; 3] = [90.0, 90.0, 50.0];

/// Carbon fibre's three passes over the frame, per channel (GS colour clamp after each): pass 1 writes `c1` and its
/// alpha `a1` (ALPHA 0x0A, `colorwrite rgba`), pass 2 adds the specular texel × (90, 90, 50) / 128 by that frame alpha
/// (ALPHA 0x58: Cs · Ad + Cd), pass 3 lays the map's texel × 127 / 128 over it by `a3` (ALPHA 0x44).
pub fn carbon_passes(c1: Vec3, a1: f32, specular: Vec3, env: Vec3, a3: f32) -> Vec3 {
    let ad = a1.min(255.0 / 128.0);
    let c = (c1.clamp(Vec3::ZERO, Vec3::ONE) + specular * Vec3::from(CARBON_SPECULAR_RGB) / 128.0 * ad).min(Vec3::ONE);
    c + (env * (127.0 / 128.0) - c) * a3.clamp(0.0, 1.0)
}

/// `masked_chrome`'s two passes as one fragment (vu1.md "`masked_chrome`"): pass 1 writes only the frame alpha Ad =
/// texture %0's alpha (`colorwrite a`, vertex alpha 0x80); pass 2 draws the map's texel × `rig` × the chrome colour
/// (`texcombine modulate`, basecolor = colour × 255) and ALPHA 0x54 lays it over the frame by Ad: returns (pass 2's
/// colour, Ad), which a normal blend over the frame turns into (Cs − Cd)·Ad + Cd. `rig` is 1 for masked_chrome itself
/// (program 7's texgen colour has no rig, `lighting::texgen7_colour`) and the lifted rig for the rims'
/// `more_chrome_wheel` (program 17). scene.wgsl does the same.
pub fn masked_pass(env: Vec3, rig: Vec3, colour: Vec3, texel_alpha: f32) -> (Vec3, f32) {
    (env * rig.min(Vec3::ONE) * colour, texel_alpha.clamp(0.0, 1.0))
}

/// The rims' `tex_overlay_chrome_wheel_hi_lod` as one fragment (R-13): pass 1 the opaque chrome (program 17, `ps2blend
/// 0 0 As Cs`), pass 2 the texel × the rim colour scale `rim` (byte / 128, as the chrome's) × 128 / 255 (program 1's
/// unlit branch, mem 42 = basecolor × 128 / 255 under `modulate`, × the white +128 bytes · I) laid over it by the texel
/// alpha (`blendset normal`, `colorwrite rgb`). scene.wgsl flags bit 18 does the same.
pub fn overlay_pass(chrome: Vec3, texel: Vec4, rim: Vec3) -> Vec3 {
    let c = chrome.clamp(Vec3::ZERO, Vec3::ONE);
    c + (texel.truncate() * rim * (128.0 / 255.0) - c) * texel.w.clamp(0.0, 1.0)
}

/// `sprocket`'s pass 1 (the base renderer's lit branch, `decal`, basecolor 0x80FFFFFF so mem 42.w = 128): the vertex
/// alpha factor ftoi0(byte · I · 128) of 0x80 the GS multiplies the texel alpha by (GU-127): 127 for a 255 byte.
pub fn sprocket_alpha_byte(byte: u8) -> f32 {
    (byte as f32 * crate::lighting::VU_BYTE * 128.0).floor()
}

/// The frame alpha `sprocket`'s pass 1 leaves for its pass 2 (`ps2blend Cs Cd Ad Cd`): (At · C) >> 7 of 0x80, At the
/// texel alpha (0x80 = 1), C = [`sprocket_alpha_byte`]. scene.wgsl flags bit 14 with `mask_alpha` does the same.
pub fn sprocket_alpha(texel_a: u32, c: f32) -> f32 {
    ((texel_a * c as u32) >> 7) as f32 / 128.0
}

/// The frame alpha a masked template's last pass leaves (GU-128): its `colorwrite rgba` pass passes every texel
/// (`alphafunc always` or GEQUAL AREF 0), so the frame keeps As = (At · Av) >> 7, At the map texel's alpha and Av the
/// program's alpha lane. Programs 6 (0x17E..0x18A, 0x19D..0x1AA) and 17 (0xFC..0x10B) take it from the rig sum's w,
/// Σ max(n · L_k, 0) · mem 28+k.w + mem 31.w = 1 (FUN_002AE2F8 uploads (colour, 0) ×3 and (ambient, 1)), `miniw` 1, ×
/// mem 42.w, `ftoi0`; program 7's texgen colour is (1, 1, 1, F) × mem 42 with F = 1 for masked_chrome. So Av = mem 42.w:
/// 0x80 for every class but `bike_brake_rotor` (basecolor alpha 0x80: FUN_003BDC50 / FUN_003BE4D0, FUN_003BA780,
/// FUN_003B9848 ((255 + 1) >> 1), FUN_003BA408, car_decal_chrome's FUN_003BB020). Both in 0x80 = 1 units.
pub fn masked_frame_alpha(map_alpha: f32, mem42_w: f32) -> f32 {
    let at = (map_alpha * 128.0).round() as u32;
    let av = (mem42_w * 128.0).floor() as u32;
    ((at * av) >> 7) as f32 / 128.0
}

/// The frame alpha carpaint's last pass leaves (GU-126; vu1.md "`carpaint_3pass_dc`"): the class's list is `colorwrite
/// rgba`, `alphafunc always` (`gs::CARPAINT_STATES`), so pass 3 (the map) writes As = (At · Av) >> 7 with At the map
/// texel's alpha and Av = ftoi0(F · mem 792.z · mem 42.w), F = clamp((n_c.w + 1) · FresnelScale, FresnelMin,
/// FresnelMax) from `params` (EnvScale, FresnelMin, FresnelMax, FresnelScale), mem 792.z = 1 (FUN_002FD2E8) and mem
/// 42.w = 0x80 (FUN_003B68D8's basecolor 0x80FFFFFF). In 0x80 = 1 units; scene.wgsl kind 5 computes the same.
pub fn paint_frame_alpha(map_alpha: f32, n_c_w: f32, params: [f32; 4]) -> f32 {
    let at = (map_alpha * 128.0).round() as u32;
    let av = (128.0 * ((n_c_w + 1.0) * params[3]).max(params[1]).min(params[2])).floor() as u32;
    ((at * av) >> 7) as f32 / 128.0
}

/// The frame alpha `default_shiny(_rim)` (`no_alpha` false) and `_no_alpha` leave (GU-128): pass 2 is `colorwrite
/// rgba`, `alphafunc always`, its alpha the map's × ftoi0(F · mem 42.w) with F = clamp(n_c.w + 1, 0.2, 0.8) (mem 53 =
/// [`SHINY_MEM53`]) and mem 42.w = 64 (basecolor alpha 127 → (127 + 1) >> 1) or 128 (255).
pub fn shiny_frame_alpha(map_alpha: f32, n_c_w: f32, no_alpha: bool) -> f32 {
    let w = if no_alpha { 128.0 } else { 64.0 };
    let f = ((n_c_w + 1.0) * SHINY_MEM53[3]).clamp(SHINY_MEM53[1], SHINY_MEM53[2]);
    (map_alpha * (w * f).floor() / 128.0).clamp(0.0, 1.0)
}

/// `default_shiny_rim(_no_alpha)`'s class mem 53 (FUN_003BB2D8 uploads DAT_00618960, which nothing writes): the texgen
/// scale and the Fresnel clamp's min, max and scale.
pub const SHINY_MEM53: [f32; 4] = [0.8, 0.2, 0.8, 1.0];

/// Their pass-2 texgen as scene.wgsl takes it: (mem 53.x, the template's matrix scale, slide, 0).
pub const SHINY_TEXGEN: [f32; 4] = [SHINY_MEM53[0], 0.5, 0.5, 0.0];

/// `default_shiny_rim_no_alpha`'s pass-2 vertex alpha: program 11's texgen colour (1, 1, 1, F) × mem 42.w = 0x80
/// (`lighting::texgen7_colour`), `ftoi0`: ⌊128 · F⌋ / 128 with F = clamp((n_c.w + 1) · 1, 0.2, 0.8).
pub fn shiny_alpha(n_c_w: f32) -> f32 {
    (128.0 * ((n_c_w + 1.0) * SHINY_MEM53[3]).clamp(SHINY_MEM53[1], SHINY_MEM53[2])).floor() / 128.0
}

/// `default_shiny_rim`'s pass 2 folded into pass 1's normal blend: the map × ftoi0((64 · 128 / 255)) = 32 / 128
/// (basecolor 64 under `modulate`) added by the frame alpha pass 1 wrote (`ps2blend Cs 0 Ad Cd`, Ad = pass 1's As), so
/// the fragment is c1 + env × 32 / 128 under pass 1's alpha.
pub fn shiny_add(c1: Vec3, env: Vec3) -> Vec3 {
    c1.clamp(Vec3::ZERO, Vec3::ONE) + env * (32.0 / 128.0)
}

/// `default_shiny(_rim)` as the GS draws it (GU-127): pass 1 normal-blended over `cd` (its As `a1` left in the frame,
/// `colorwrite rgba`, AFAIL FB_ONLY), then pass 2's map × 32 / 128 added by that Ad, the sum clamped once (COLCLAMP).
pub fn shiny_add_gs(c1: Vec3, a1: f32, env: Vec3, cd: Vec3) -> Vec3 {
    (c1.clamp(Vec3::ZERO, Vec3::ONE) * a1 + cd * (1.0 - a1) + env * (32.0 / 128.0) * a1).min(Vec3::ONE)
}

/// The port's fragment for it (scene.wgsl `gequal_out`, drawn One / OneMinusSrcAlpha): (c₁ + map term) · a₁, clamped
/// by the target. Blended, min(min(X, 1) + Cd(1 − a₁), 1) = min(X + Cd(1 − a₁), 1): [`shiny_add_gs`] exactly.
pub fn shiny_add_premultiplied(c1: Vec3, a1: f32, env: Vec3) -> Vec3 {
    (shiny_add(c1, env) * a1).min(Vec3::ONE)
}

/// `default_shiny_rim_no_alpha`'s pass 2: the map (basecolor 255 under `modulate`: × 1) laid over pass 1 by its
/// alpha × `shiny_alpha` (`ps2blend Cs Cd As Cd`).
pub fn shiny_blend(c1: Vec3, env: Vec4, n_c_w: f32) -> Vec3 {
    let c = c1.clamp(Vec3::ZERO, Vec3::ONE);
    c + (env.truncate() - c) * (env.w * shiny_alpha(n_c_w)).clamp(0.0, 1.0)
}

/// `carpaint_novinyl`'s mem 53 (FUN_003B6FF0 → FUN_003B5FF0: the registry's CarPaintEnvScale, FresnelMin, FresnelMax,
/// FresnelScale, whose defaults FUN_003B6EA8 registers and no car pack sets): the texgen scale and the Fresnel clamp.
pub const PAINT_MEM53: [f32; 4] = [0.0, 0.2, 0.9, 0.99];

/// `carpaint_novinyl`'s pass 2 (GU-12): program 7's texgen colour (1, 1, 1, F) × mem 42 = (255, 255, 255, 128)
/// (basecolor 255 under `modulate2x`, `lighting::mem42`), `ftoi0`, then the GS's (T · C) >> 7: the map's texel × 255 /
/// 128 (clamped) with alpha texel alpha × ⌊128 · F⌋ / 128, laid over pass 1 by that alpha (`blendset normal`).
/// scene.wgsl flags bit 23 does the same.
pub fn paint_fresnel(c1: Vec3, env: Vec4, n_c_w: f32) -> Vec3 {
    let f = ((n_c_w + 1.0) * PAINT_MEM53[3]).max(PAINT_MEM53[1]).min(PAINT_MEM53[2]);
    let c = c1.clamp(Vec3::ZERO, Vec3::ONE);
    let e = (env.truncate() * (255.0 / 128.0)).min(Vec3::ONE);
    c + (e - c) * (env.w * (128.0 * f).floor() / 128.0).clamp(0.0, 1.0)
}

/// The emissive lights' program 10 pass-2 vertex alpha (GU-172; their setups upload mem 53 = DAT_00618960 =
/// (0.8, 0.2, 0.8, 1) and mem 52 = (127, 127, 127, 255)): ftoi0(F · 255) of 0x80, F = clamp(n_c.w + 1, 0.2, 0.8).
/// scene.wgsl flags bit 25 computes the same.
pub fn emissive_alpha(n_c_w: f32) -> f32 {
    (255.0 * (n_c_w + 1.0).clamp(0.2, 0.8)).floor() / 128.0
}

/// `colored_glass`'s pass-2 alpha factor (GU-172; mem 53 = DAT_00618970 = (0.9, 0.123, 1, 1.5), mem 42.w = 128):
/// ⌊128 · clamp((n_c.w + 1) · 1.5, 0.123, 1)⌋ / 128. scene.wgsl flags bit 26 computes the same.
pub fn glass_alpha(n_c_w: f32) -> f32 {
    (128.0 * ((n_c_w + 1.0) * 1.5).clamp(0.123, 1.0)).floor() / 128.0
}

/// `rubber`'s class mem 53 (FUN_003B81B0 writes (0, 0.8, 1, 1) itself): the texgen scale and the Fresnel clamp.
pub const RUBBER_MEM53: [f32; 4] = [0.0, 0.8, 1.0, 1.0];

/// Its pass-2 texgen as scene.wgsl takes it: (mem 53.x, the template's matrix scale, slide, 0).
pub const RUBBER_TEXGEN: [f32; 4] = [RUBBER_MEM53[0], 0.5, 0.5, 0.0];

/// `rubber`'s pass 2 (GU-172): program 7's texgen colour (1, 1, 1, F) × mem 42 (basecolor 127 127 127 255 under
/// `modulate`: (127 · 128 / 255, …, 128)), `ftoi0` → (63, 63, 63, ⌊128 · F⌋), then the GS's (T · C) >> 7, laid over
/// pass 1 by its alpha (`blendset normal`). scene.wgsl flags bit 24 does the same.
pub fn rubber_pass(c1: Vec3, map: Vec4, n_c_w: f32) -> Vec3 {
    let f = ((n_c_w + 1.0) * RUBBER_MEM53[3]).max(RUBBER_MEM53[1]).min(RUBBER_MEM53[2]);
    let c = c1.clamp(Vec3::ZERO, Vec3::ONE);
    c + (map.truncate() * (63.0 / 128.0) - c) * (map.w * (128.0 * f).floor() / 128.0).clamp(0.0, 1.0)
}

/// The tyres' pass-2 texgen (class draw FUN_003BF000, mem 53.x = DAT_00618964 = 0.1): (mem 53.x, the setup's matrix
/// scale, slide, 0); the scale is redone each frame at lod 0.5 (FUN_003B5F50).
pub const TYRE_TEXGEN: [f32; 4] = [0.1, 0.5, 0.5, 0.0];

/// The tyres' pass 2: `__specular__` × mem 52 (127 / 128, no rig) added by the frame alpha pass 1 left, the texel's
/// (ALPHA 0x58, Cs · Ad + Cd). scene.wgsl flags bit 30 does the same.
pub fn tyre_pass(c1: Vec3, map: Vec3, texel_a: f32) -> Vec3 {
    (c1.clamp(Vec3::ZERO, Vec3::ONE) + map * (127.0 / 128.0) * texel_a.min(255.0 / 128.0)).min(Vec3::ONE)
}

/// One of the map's glows (vu1.md "The environment map", Glows): an entry of mcGlow's list +0x2CC as FUN_002514F0
/// wrote it, in FUN_005641E8's orthographic frame (camera +0x3C: −1..1 with its x and y projection rows negated,
/// view matrix the identity DAT_006BBB70).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// +0x120C0 / +0x120C4: the centre's x and y in the orthographic frame (z 0).
    pub centre: [f32; 2],
    /// +0x120CC: the sprite's half-size in the same units.
    pub size: f32,
    /// The GS colour on the PS2 scale (0x80 = 1): the record's byte colour as program 21 sends it.
    pub color: [f32; 4],
}

/// FUN_00254130 / FUN_0052CD60(1, …): the 1 × 1 tile of FUN_0052C8E0(table, 1), inset by 0.05 of a tile: (u0, v0,
/// u1, v1).
pub const GLOW_TILE: [f32; 4] = [0.05, 0.05, 0.95, 0.95];

/// The glows as program 21 (MSCAL 0x0C) draws them into the map, in the map's NDC (x right, y up, as its other draws):
/// the centre M · (x, y, 0, 1) with M = mem 4..7 = the projection × the identity view × diag(0.25, 0.25, 1, 1)
/// (FUN_0052E1C0, the camera's +0x198 = 0.25, constructor 0x530E74), so clip = (−x, −y) / 4 with w = 1, and the
/// viewport mem 8 = (+0x50, +0x64) × +0x194 = (128, −128) × 4 (FUN_00530F30, 0x530E6C): NDC (−x, −y). The corners are
/// the corner-table quad at rotation 0 (FUN_0052CA90 → FUN_0052C998), but not this camera's (−1, −1): the display list
/// refers to the table by address, and its slot holds the map's perspective camera's (p, p), p = cot(FOV / 2), by the
/// time it is drawn (vu1.md "The environment map", Glows: measured in the garage's and the races' maps, 0.8391 and
/// 0.364). A = (−0.25, −0.25) · p · size, B = (0.25, −0.25) · p · size, C = −B, D = −A in clip, so ± p · size in NDC,
/// with the UVs (u0, v0) at A, (u1, v0) at B, (u0, v1) at C and (u1, v1) at D (0x4B..0x77): the texture's top row at
/// the bottom. Each corner's z is 0 (the depth test is ALWAYS, no z write).
pub fn glow_triangles(glows: &[Glow], garage: bool) -> Vec<crate::DynTri> {
    let p = projection(if garage { FOV_GARAGE } else { FOV }.to_radians(), NEAR, FAR).y_axis.y;
    let [u0, v0, u1, v1] = GLOW_TILE;
    let mut out = Vec::with_capacity(glows.len() * 2);
    for g in glows {
        let (cx, cy, s) = (-g.centre[0], -g.centre[1], g.size * p);
        // Top left (C), top right (D), bottom left (A), bottom right (B).
        let p = [Vec3::new(cx - s, cy + s, 0.0), Vec3::new(cx + s, cy + s, 0.0), Vec3::new(cx - s, cy - s, 0.0), Vec3::new(cx + s, cy - s, 0.0)];
        let uv = [[u0, v1], [u1, v1], [u0, v0], [u1, v0]];
        out.push(crate::DynTri { corners: [p[0], p[1], p[2]], uv: [uv[0], uv[1], uv[2]], colors: [g.color; 3] });
        out.push(crate::DynTri { corners: [p[2], p[1], p[3]], uv: [uv[2], uv[1], uv[3]], colors: [g.color; 3] });
    }
    out
}

/// FUN_005641E8's alpha test (FUN_0052EEC0(6), FUN_0052EEE0(0x20), FUN_0052F000(3) → TEST: ATST GREATER, AREF 0x20,
/// AFAIL RGB_ONLY): a glow pixel writes its As into the map's alpha only above 0x20; its colour is added either way.
pub const GLOW_ALPHA_REF: f32 = 32.0 / 128.0;

/// The mem 40.x the car draw FUN_002FD818 uploads before the parts draw FUN_00304278 (0x2FEBEC; kept in DAT_0061632C,
/// which carpaint's setup FUN_003B68D8 re-uploads): `level` the draw's distance level, `vinyl` the car's +0x304
/// object +0x1221 (the player setups' vinyl texture), `cop` FUN_002C31A0 (vehicle class 9 / 10), `network`
/// FUN_004B7218 (session +0x108). Neither a cop nor a vinyl: 2 at level 0, else 0. Otherwise 3 at level 0, below
/// level 2 in a network game or below level 3 for a cop, else 0.
pub fn car_mem40(level: u8, vinyl: bool, cop: bool, network: bool) -> u32 {
    if !cop && !vinyl {
        return if level == 0 { 2 } else { 0 };
    }
    if level == 0 || (network && level < 2) || (cop && level < 3) { 3 } else { 0 }
}

/// FUN_002FD818's distance level for mem 40 (0x2FEC00..0x2FEC40): d = the distance from the view's camera position
/// (FUN_0039D698) to the car's +0xC4 position; 0 while d ≤ `dist[0]`, else the first i in 1..3 with d ≤ `dist[i]`
/// (3 past them), `dist` the lodgroup's distances as the draw rewrites them this frame.
pub fn mem40_level(dist: [f32; 3], d: f32) -> u8 {
    if d <= dist[0] {
        return 0;
    }
    let mut level = 1;
    while level < 3 && dist[level] < d {
        level += 1;
    }
    level as u8
}

/// Carbon fibre's mem 40.x (program 12 reads it, its class uploads none): the last upload before its draw in the car's
/// pass 0x100. In FUN_00304278 the car's value `car` (FUN_002FD818, and carpaint's setup) is replaced by 3 at every
/// tyre (`tire.shadert`'s setup FUN_003BEAF0 and draw FUN_003BF000 upload (3, 0, 0, 0)); the wheels draw before the
/// body sweeps, so a carbon material draws with `car` only when a carpaint material drew after the last tyre.
pub fn carbon_mem40(car: u32, carpaint_since_tyre: bool) -> u32 {
    if carpaint_since_tyre { car } else { 3 }
}

/// Whether program 10 (`specular2_dc`) kicks its pass 2 for mem 40.x `x` (0x39A: bit 0; with x & 3 = 0 the batch ends
/// after pass 1, and pass 3 is never kicked). The emissive lights' setups (FUN_003C2200 / FUN_003C15F0 / FUN_003C0980 /
/// FUN_003C0FA0) upload no mem 40 and draw in bucket 0 of pass 0x100, so their x is carbon fibre's
/// ([`carbon_mem40`]): pass 2 for 3 (the player's car at level 0, or after a tyre), not for 2 or 0.
pub fn specular2_pass2(x: u32) -> bool {
    x & 1 != 0
}

/// Two normal-blended draws ((Cs − Cd)·As + Cd), the second over the first, as one normal-blended fragment: the
/// colour and alpha that give c2·a2 + (c1·a1 + Cd·(1 − a1))·(1 − a2) for any Cd (scene.wgsl folds `car_window`'s
/// passes this way).
pub fn fold_normal(c1: Vec3, a1: f32, c2: Vec3, a2: f32) -> (Vec3, f32) {
    let a = 1.0 - (1.0 - a1) * (1.0 - a2);
    if a <= 0.0 {
        return (c1, 0.0);
    }
    ((c1 * a1 * (1.0 - a2) + c2 * a2) / a, a)
}

/// The map's depth target: 16-bit like the game's `EnvMap Depth` (FUN_00561540 makes it with 0x10 bits per pixel;
/// read from the PS2's GS memory it is PSMZ16S, 0x39C0 in the rival_icons save). Every draw into the map tests it
/// with GEQUAL (the city objects and garage props with z write, the sky hat's second mesh without), so surfaces that
/// fall in the same 16-bit Z step tie as on the PS2.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;

/// The largest GS Z of the 16-bit buffer: DAT_0070E5C0 = 65535 (FUN_00527C38 for a 16-bit display), the viewport's
/// +0x78 / +0x88 = ∓65535 / 2 (FUN_00530F30), so mem 8.z / 9.z = ∓2047.97 and `ftoi4` gives Z = ⌊65535 · (1 −
/// depth)⌋ for the engine's 0..1 depth (read for both of the map's cameras in the rival_icons save). The GS Z of an
/// engine depth is [`gs_z`] and the stored `Depth16Unorm` value [`unorm16`], shared with the frame's buffer (`zbuf`).
pub use crate::zbuf::{gs_z, unorm16, Z_MAX as GS_Z_MAX};

/// Half a 16-bit Z step, added to every depth drawn into the map ([`gs_depth`]).
pub const DEPTH_HALF_STEP: f32 = 0.5 / 65535.0;

/// `p` moved half a pixel right and down on the 256-pixel map (GU-126): the GS samples a primitive at whole pixel
/// coordinates, the GPU at their centres.
pub fn gs_pixel(p: Mat4) -> Mat4 {
    let step = 1.0 / SIZE as f32;
    let mut cols = p.to_cols_array_2d();
    for c in &mut cols {
        c[0] += step * c[3];
        c[1] -= step * c[3];
    }
    Mat4::from_cols_array_2d(&cols)
}

/// `p` with half a Z step added to its depth (clip z += [`DEPTH_HALF_STEP`] · clip w). A `Depth16Unorm` target stores
/// round(65535 · depth); with the step that is ⌈65535 · depth⌉ = 65535 − ⌊65535 · (1 − depth)⌋, so two surfaces compare
/// (LessEqual on the stored value) exactly as their GS Zs do under GEQUAL. Everything drawn into the map lies within
/// about 150 m (the city objects within 100 m, the sky hat's radius about 101 m), far from the far plane the step
/// moves to 1000 · (1 − 2e-6) m. (The frame's buffer takes the half step the other way, `zbuf::frame_depth`, as its
/// far plane matters there.)
pub fn gs_depth(p: Mat4) -> Mat4 {
    let mut cols = p.to_cols_array_2d();
    for c in &mut cols {
        c[2] += DEPTH_HALF_STEP * c[3];
    }
    Mat4::from_cols_array_2d(&cols)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_is_sampled_at_whole_pixels() {
        // A point on the GPU's sample of pixel (127, 127) moves to the next pixel's edge: half a pixel each way.
        let at = |m: Mat4| m * glam::Vec4::new(0.0, 0.0, 0.5, 2.0);
        let (a, b) = (at(Mat4::IDENTITY), at(gs_pixel(Mat4::IDENTITY)));
        let pixel = |v: glam::Vec4| ((v.x / v.w + 1.0) * 128.0, (1.0 - v.y / v.w) * 128.0);
        assert_eq!(pixel(a), (128.0, 128.0));
        assert_eq!(pixel(b), (128.5, 128.5));
        assert_eq!(a.z, b.z);
    }

    #[test]
    fn glows_land_half_turned_at_the_map_cameras_scale() {
        let g = Glow { centre: [0.25, 0.1], size: 0.1, color: [0.5, 0.5, 0.5, 0.75] };
        let t = glow_triangles(&[g], true);
        assert_eq!(t.len(), 2);
        // The centre (0.25, 0.1) lands at NDC (−0.25, −0.1); the corners ± 0.1 · cot 50°.
        let all: Vec<Vec3> = t.iter().flat_map(|t| t.corners).collect();
        let (min, max) = all.iter().fold((Vec3::splat(9.0), Vec3::splat(-9.0)), |(a, b), &p| (a.min(p), b.max(p)));
        assert!((min - Vec3::new(-0.25 - 0.08391, -0.1 - 0.08391, 0.0)).abs().max_element() < 1e-6);
        assert!((max - Vec3::new(-0.25 + 0.08391, -0.1 + 0.08391, 0.0)).abs().max_element() < 1e-6);
        // The bottom row takes v0.
        assert_eq!(t[0].uv, [[0.05, 0.95], [0.95, 0.95], [0.05, 0.05]]);
        assert_eq!(t[1].uv[2], [0.95, 0.05]);
        // A race's 140° map: rainy save, size 0.0787 (10.07 px) drawn 7 px wide.
        let t = glow_triangles(&[Glow { size: 0.0787, ..g }], false);
        assert!(((t[0].corners[1].x - t[0].corners[0].x) * 128.0 - 7.33).abs() < 0.01);
        assert_eq!(t[0].colors[0], g.color);
    }

    #[test]
    fn mem40_follows_the_car_draw() {
        // A racer: 2 at level 0, then 0.
        assert_eq!(car_mem40(0, false, false, false), 2);
        assert_eq!(car_mem40(1, false, false, false), 0);
        // The player (vinyl): 3 at level 0 only offline, below 2 in a network game.
        assert_eq!(car_mem40(0, true, false, false), 3);
        assert_eq!(car_mem40(1, true, false, false), 0);
        assert_eq!(car_mem40(1, true, false, true), 3);
        assert_eq!(car_mem40(2, true, false, true), 0);
        // A cop: 3 below level 3.
        assert_eq!(car_mem40(2, false, true, false), 3);
        assert_eq!(car_mem40(3, false, true, false), 0);
        // The level: within dist[0] 0, then the first distance at least d.
        let d = [30.0, 100.0, 220.0];
        assert_eq!(mem40_level(d, 30.0), 0);
        assert_eq!(mem40_level(d, 31.0), 1);
        assert_eq!(mem40_level(d, 100.0), 1);
        assert_eq!(mem40_level(d, 150.0), 2);
        assert_eq!(mem40_level(d, 500.0), 3);
        // Carbon fibre after a tyre with no carpaint since: 3.
        assert_eq!(carbon_mem40(0, false), 3);
        assert_eq!(carbon_mem40(2, true), 2);
    }

    #[test]
    fn emissive_lights_lay_the_map_only_with_mem40_bit_0() {
        // An opponent without a vinyl at level 0 uploads 2: pass 1 only, unless a tyre drew last (3).
        assert!(!specular2_pass2(carbon_mem40(car_mem40(0, false, false, false), true)));
        assert!(specular2_pass2(carbon_mem40(car_mem40(0, false, false, false), false)));
        // The player's car (vinyl) at level 0 uploads 3; any car past level 0 uploads 0.
        assert!(specular2_pass2(carbon_mem40(car_mem40(0, true, false, false), true)));
        assert!(!specular2_pass2(carbon_mem40(car_mem40(1, true, false, false), true)));
        assert!(!specular2_pass2(0) && !specular2_pass2(2) && specular2_pass2(3));
    }

    #[test]
    fn window_alpha_is_the_halved_fresnel_clamp_in_bytes() {
        // The class defaults (0.2, 0.2, 0.9, 0.99): F in [0.1, 0.45], 25 .. 114 of 0x80.
        let p = [0.2, 0.2, 0.9, 0.99];
        assert_eq!(window_alpha(-1.0, p), 25.0 / 128.0);
        assert_eq!(window_alpha(1.0, p), 114.0 / 128.0);
        // Between: (0.2 + 1) · 0.99 = 1.188 → clamped to 0.45; (−0.7 + 1) · 0.99 = 0.297 → 75.
        assert_eq!(window_alpha(0.2, p), 114.0 / 128.0);
        assert_eq!(window_alpha(-0.7, p), 75.0 / 128.0);
    }

    #[test]
    fn carbon_alpha_clamps_to_its_class_constants() {
        assert_eq!(carbon_alpha(-1.0), 12.0 / 128.0); // 0.1 · 128 = 12.8
        assert_eq!(carbon_alpha(1.0), 102.0 / 128.0); // 0.8 · 128 = 102.4
        assert_eq!(carbon_alpha(-0.5), 64.0 / 128.0);
    }

    #[test]
    fn carbon_passes_add_specular_by_the_frame_alpha_then_blend_the_map() {
        let c1 = Vec3::new(0.1, 0.1, 0.1);
        // No frame alpha, no Fresnel: pass 1 alone.
        assert_eq!(carbon_passes(c1, 0.0, Vec3::ONE, Vec3::ONE, 0.0), c1);
        // Full alpha: + (90, 90, 50) / 128 of a white specular texel.
        let c = carbon_passes(c1, 1.0, Vec3::ONE, Vec3::ZERO, 0.0);
        assert!((c - Vec3::new(0.1 + 90.0 / 128.0, 0.1 + 90.0 / 128.0, 0.1 + 50.0 / 128.0)).length() < 1e-6);
        // The map over it at a3, clamped first.
        let c = carbon_passes(Vec3::splat(2.0), 0.0, Vec3::ZERO, Vec3::ZERO, 0.5);
        assert!((c - Vec3::splat(0.5)).length() < 1e-6);
    }

    #[test]
    fn masked_chrome_lays_the_lit_map_by_the_mask_alpha() {
        let (c, a) = masked_pass(Vec3::new(0.5, 0.6, 0.8), Vec3::splat(1.5), Vec3::new(1.0, 0.65, 0.0), 0.25);
        assert!((c - Vec3::new(0.5, 0.39, 0.0)).length() < 1e-6);
        assert_eq!(a, 0.25);
        // Over a frame colour: (Cs − Cd)·Ad + Cd.
        let cd = Vec3::splat(0.2);
        assert!(((c - cd) * a + cd - Vec3::new(0.275, 0.2475, 0.15)).length() < 1e-6);
        assert_eq!(masked_pass(Vec3::ONE, Vec3::ONE, Vec3::ONE, 0.0).1, 0.0);
    }

    #[test]
    fn overlay_lays_the_rim_texture_over_the_chrome() {
        let rim = Vec3::new(255.0 / 128.0, 128.0 / 128.0, 0.0);
        // Opaque texel: the texture × the rim byte / 255.
        let c = overlay_pass(Vec3::splat(0.3), Vec4::new(0.5, 0.5, 0.5, 1.0), rim);
        assert!((c - Vec3::new(0.5, 0.5 * 128.0 / 255.0, 0.0)).length() < 1e-6);
        // Transparent texel: the chrome alone, clamped.
        assert_eq!(overlay_pass(Vec3::splat(1.5), Vec4::ZERO, rim), Vec3::ONE);
        // Half: the normal blend.
        let c = overlay_pass(Vec3::ZERO, Vec4::new(1.0, 1.0, 1.0, 0.5), Vec3::splat(255.0 / 128.0));
        assert!((c - Vec3::splat(0.5)).length() < 1e-6);
    }

    #[test]
    fn sprocket_pass_1_alpha_drops_ftoi0s_step() {
        // A white (255) vertex: 255 · I · 128 = 127.997 → 127, so a full texel (0x80) leaves 127 of 128.
        assert_eq!(sprocket_alpha_byte(255), 127.0);
        assert_eq!(sprocket_alpha(128, sprocket_alpha_byte(255)), 127.0 / 128.0);
        // Partial texels floor: (64 · 127) >> 7 = 63; zero stays zero.
        assert_eq!(sprocket_alpha(64, 127.0), 63.0 / 128.0);
        assert_eq!(sprocket_alpha(0, 127.0), 0.0);
        // A 0x80 vertex byte would halve it: 128 · I · 128 = 64.25 → 64.
        assert_eq!(sprocket_alpha_byte(128), 64.0);
    }

    #[test]
    fn carpaint_leaves_the_maps_alpha_by_its_fresnel() {
        // The gu128_onoff save (the player's vp_jetta_03, mem 53 = (0.44, 0.275, 1.0, 0.675)): where the body faces the
        // view F = FresnelMin, ⌊128 · 0.275⌋ = 35, and the map's backdrop alpha 48 gives (48 · 35) >> 7 = 13, the
        // lower body's frame alpha; over the map's road (alpha 18 / 26 / 33) 4 / 7 / 9, the trunk's bands.
        let jetta = [0.44, 0.275, 1.0, 0.675];
        assert_eq!(paint_frame_alpha(48.0 / 128.0, -1.0, jetta), 13.0 / 128.0);
        assert_eq!(paint_frame_alpha(18.0 / 128.0, -1.0, jetta), 4.0 / 128.0);
        assert_eq!(paint_frame_alpha(26.0 / 128.0, -1.0, jetta), 7.0 / 128.0);
        assert_eq!(paint_frame_alpha(33.0 / 128.0, -1.0, jetta), 9.0 / 128.0);
        // Turned away, F grows to FresnelMax: the map's alpha whole.
        assert_eq!(paint_frame_alpha(48.0 / 128.0, 1.0, jetta), 48.0 / 128.0);
        assert_eq!(paint_frame_alpha(1.0, 0.0, [0.0, 0.2, 0.9, 0.99]), 115.0 / 128.0);
    }

    #[test]
    fn masked_and_shiny_last_passes_leave_the_maps_alpha() {
        // mem 42.w = 0x80: the map texel's alpha unchanged, whatever pass 1 wrote.
        assert_eq!(masked_frame_alpha(48.0 / 128.0, 1.0), 48.0 / 128.0);
        assert_eq!(masked_frame_alpha(1.0, 1.0), 1.0);
        // A halved mem 42.w halves it, floored: (49 · 64) >> 7 = 24.
        assert_eq!(masked_frame_alpha(49.0 / 128.0, 0.5), 24.0 / 128.0);
        // default_shiny(_rim): ⌊64 · F⌋ of 128 with F clamped to 0.2..0.8; `_no_alpha` ⌊128 · F⌋.
        assert_eq!(shiny_frame_alpha(1.0, 0.0, false), 51.0 / 128.0);
        assert_eq!(shiny_frame_alpha(1.0, -1.0, false), 12.0 / 128.0);
        assert_eq!(shiny_frame_alpha(1.0, 0.0, true), 102.0 / 128.0);
        assert_eq!(shiny_frame_alpha(0.5, -0.5, true), 0.5 * 64.0 / 128.0);
    }

    #[test]
    fn shiny_rims_add_or_blend_the_map() {
        // F = clamp(n_c.w + 1, 0.2, 0.8): ⌊25.6⌋ = 25 and ⌊102.4⌋ = 102 of 0x80.
        assert_eq!(shiny_alpha(-1.0), 25.0 / 128.0);
        assert_eq!(shiny_alpha(1.0), 102.0 / 128.0);
        assert_eq!(shiny_alpha(-0.5), 64.0 / 128.0);
        // The pass-2 colour: mem 42 = 64 · 128 / 255 = 32.1 → 32 (`lighting::mem42`, `ftoi0`).
        let m42 = crate::lighting::mem42([64, 64, 64, 127], [255, 255, 255, 0x80], false);
        assert_eq!(m42.x as u32, 32);
        assert_eq!(m42.w, 64.0);
        let c = shiny_add(Vec3::splat(0.25), Vec3::new(1.0, 0.5, 0.0));
        assert!((c - Vec3::new(0.5, 0.375, 0.25)).length() < 1e-6);
        // Folded into pass 1's blend by A1: c1·A1 + Cd(1 − A1) + env · 32 / 128 · Ad, Ad = A1.
        let (c1, a1, env, cd) = (Vec3::splat(0.2), 0.75, Vec3::splat(0.8), Vec3::splat(0.1));
        let two = c1 * a1 + cd * (1.0 - a1) + env * 0.25 * a1;
        assert!((shiny_add(c1, env) * a1 + cd * (1.0 - a1) - two).length() < 1e-6);
        // GU-127: where c1 + the map term passes 1 under a1 < 1 the single-clamped fold drops light the GS keeps; the
        // premultiplied fragment matches the GS's sum.
        let (c1, a1, env, cd) = (Vec3::splat(0.9), 0.5, Vec3::ONE, Vec3::splat(0.6));
        assert!((shiny_add_gs(c1, a1, env, cd) - Vec3::splat(0.875)).length() < 1e-6);
        let folded = shiny_add(c1, env).min(Vec3::ONE) * a1 + cd * (1.0 - a1);
        assert!((folded - Vec3::splat(0.8)).length() < 1e-6);
        let blend = |x: Vec3| (x.min(Vec3::ONE) + cd * (1.0 - a1)).min(Vec3::ONE);
        for (c1, a1) in [(0.9, 0.5), (0.2, 0.75), (1.0, 1.0), (0.7, 0.1), (1.0, 0.0)] {
            let (c1, env) = (Vec3::splat(c1), Vec3::new(1.0, 0.4, 0.0));
            let got = (shiny_add_premultiplied(c1, a1, env).min(Vec3::ONE) + cd * (1.0 - a1)).min(Vec3::ONE);
            assert!((got - shiny_add_gs(c1, a1, env, cd)).length() < 1e-6, "{c1} {a1}");
        }
        assert!((blend(shiny_add_premultiplied(Vec3::ONE, 1.0, Vec3::ONE)) - Vec3::ONE).length() < 1e-6);
        // `_no_alpha`: basecolor 255 under modulate (× 128 / 255 → 128 = 1), blended by texel alpha × F.
        let c = shiny_blend(Vec3::ZERO, Vec4::new(1.0, 1.0, 1.0, 1.0), -0.5);
        assert!((c - Vec3::splat(0.5)).length() < 1e-6);
        assert_eq!(shiny_blend(Vec3::splat(0.4), Vec4::new(1.0, 0.0, 0.0, 0.0), 1.0), Vec3::splat(0.4));
    }

    #[test]
    fn glass_takes_the_map_by_its_fresnel_alpha() {
        assert_eq!(glass_alpha(-1.0), 15.0 / 128.0);
        assert_eq!(glass_alpha(0.0), 1.0);
    }

    #[test]
    fn emissive_lights_take_the_map_by_their_fresnel_alpha() {
        assert_eq!(emissive_alpha(-1.0), 51.0 / 128.0);
        assert_eq!(emissive_alpha(0.5), 204.0 / 128.0);
        // An off headlight (pass 1 alpha 0): the map alone, by its alpha.
        let (c, a) = fold_normal(Vec3::ONE, 0.0, Vec3::splat(0.5), 0.25);
        assert!((c - Vec3::splat(0.5)).length() < 1e-6 && (a - 0.25).abs() < 1e-6);
    }

    #[test]
    fn a_tyre_adds_the_highlight_by_its_texel_alpha() {
        assert_eq!(tyre_pass(Vec3::splat(0.25), Vec3::ONE, 0.0), Vec3::splat(0.25));
        assert!((tyre_pass(Vec3::splat(0.25), Vec3::splat(0.5), 0.5) - Vec3::splat(0.25 + 0.25 * 127.0 / 128.0)).length() < 1e-6);
        assert_eq!(tyre_pass(Vec3::ONE, Vec3::ONE, 1.0), Vec3::ONE);
    }

    #[test]
    fn rubber_lays_the_map_by_its_fresnel_alpha() {
        // Facing the view (n_c.w = −1): F = 0.8 → ⌊102.4⌋ / 128 = 102 / 128.
        let c = rubber_pass(Vec3::ZERO, Vec4::new(1.0, 1.0, 1.0, 1.0), -1.0);
        assert!((c - Vec3::splat(63.0 / 128.0 * 102.0 / 128.0)).length() < 1e-6);
        // Edge on: F = 1, the map × 63 / 128 alone.
        assert!((rubber_pass(Vec3::ONE, Vec4::new(1.0, 1.0, 1.0, 1.0), 0.0) - Vec3::splat(63.0 / 128.0)).length() < 1e-6);
    }

    #[test]
    fn novinyl_paint_takes_the_map_by_its_fresnel_alpha() {
        // Facing the view (n_c.w = −1): F = FresnelMin 0.2 → ⌊25.6⌋ / 128 = 25 / 128.
        let c = paint_fresnel(Vec3::ZERO, Vec4::new(0.25, 0.25, 0.25, 1.0), -1.0);
        assert!((c - Vec3::splat(0.25 * 255.0 / 128.0 * 25.0 / 128.0)).length() < 1e-6);
        // Edge on (n_c.w = 0): F = 0.99 clamped to FresnelMax 0.9 → 115 / 128; the map × 255 / 128 clamps at 1.
        let c = paint_fresnel(Vec3::ZERO, Vec4::new(1.0, 1.0, 1.0, 1.0), 0.0);
        assert!((c - Vec3::splat(115.0 / 128.0)).length() < 1e-6);
        // No map alpha: pass 1 alone.
        assert_eq!(paint_fresnel(Vec3::splat(0.4), Vec4::new(1.0, 1.0, 1.0, 0.0), 0.0), Vec3::splat(0.4));
    }

    #[test]
    fn folded_passes_match_two_blends() {
        let (c1, a1, c2, a2) = (Vec3::new(0.2, 0.4, 0.6), 0.5, Vec3::new(0.9, 0.1, 0.3), 0.3);
        let (c, a) = fold_normal(c1, a1, c2, a2);
        for cd in [Vec3::ZERO, Vec3::ONE, Vec3::new(0.3, 0.7, 0.1)] {
            let two = c2 * a2 + (c1 * a1 + cd * (1.0 - a1)) * (1.0 - a2);
            let one = c * a + cd * (1.0 - a);
            assert!((two - one).length() < 1e-6, "{two} {one}");
        }
        assert_eq!(fold_normal(c1, 0.0, c2, 0.0).1, 0.0);
    }

    #[test]
    fn the_map_depth_compares_as_the_ps2s_16_bit_z() {
        // The GS Z of the map's camera: 65535 at the near plane, about 146 at the sky hat's rim (101 m).
        let r = FAR as f64 / (NEAR as f64 - FAR as f64);
        let depth = |d: f64| (r * NEAR as f64 - r * d) / d;
        assert_eq!(gs_z(depth(NEAR as f64)), 65535);
        assert_eq!(gs_z(depth(101.0)), 145);
        assert_eq!(gs_z(1.0), 0);
        // Through the half step, the stored Depth16Unorm value is 65535 − the GS Z at every distance up to 150 m
        // (skipping the few whose 65535 · depth lies within f32 rounding of a step boundary).
        let q = gs_depth(projection(FOV.to_radians(), NEAR, FAR));
        let mut checked = 0;
        for i in 0..40000 {
            let d = 0.26 + i as f64 * 0.00375;
            let x = GS_Z_MAX * (1.0 - depth(d));
            if (x - x.round()).abs() < 0.05 {
                continue;
            }
            let c = q * Vec4::new(0.0, 0.0, -d as f32, 1.0);
            assert_eq!(65535 - unorm16(c.z / c.w), gs_z(depth(d)), "{d}");
            checked += 1;
        }
        assert!(checked > 30000, "{checked}");
        // Two surfaces in one Z step tie (GEQUAL passes), as on the PS2: 100 m and 100.2 m share Z 147.
        let s = |d: f64| unorm16({ let c = q * Vec4::new(0.0, 0.0, -d as f32, 1.0); c.z / c.w });
        assert_eq!(gs_z(depth(100.0)), gs_z(depth(100.2)));
        assert_eq!(s(100.0), s(100.2));
        assert!(s(90.0) < s(100.0));
    }

    #[test]
    fn look_rows_are_a_right_handed_frame_looking_along_dir() {
        let [x, y, z] = look_rows(Vec3::new(3.0, -1.0, 4.0));
        let d = Vec3::new(3.0, -1.0, 4.0).normalize();
        assert!((z + d).length() < 1e-6);
        assert!(x.y == 0.0 && (x.length() - 1.0).abs() < 1e-6);
        assert!((x.cross(y) - z).length() < 1e-5, "{x} {y} {z}");
        // Straight down: the degenerate branch (x = (−z.y, 0, 0), y = (0, 0, z.y²)).
        assert_eq!(look_rows(Vec3::new(0.0, -2.0, 0.0)), [Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), Vec3::Y]);
    }

    #[test]
    fn the_camera_sits_above_the_car_looking_at_the_eye_turned_half_round() {
        let car = Vec3::new(10.0, 0.0, 5.0);
        let eye = Vec3::new(10.0, 1.0, 15.0);
        let (rows, pos) = camera(car, eye);
        assert_eq!(pos, Vec3::new(10.0, 1.0, 5.0));
        // Looking along −z (towards the eye, +Z in the world): z = −Z.
        assert!((rows[2] - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-6);
        // The half turn: x and y negated from the plain look-at (x = (z.z, 0, −z.x) = (−1, 0, 0) → (1, 0, 0)).
        assert!((rows[0] - Vec3::X).length() < 1e-6 && (rows[1] + Vec3::Y).length() < 1e-6, "{rows:?}");
        // The eye projects to the centre of the map.
        let v = projection(FOV.to_radians(), NEAR, FAR) * view(rows, pos);
        let c = v * eye.extend(1.0);
        assert!((c.x / c.w).abs() < 1e-6 && (c.y / c.w).abs() < 1e-6 && c.w > 0.0);
        // A point above the line of sight lands in the lower half (the half turn flips the image).
        let up = v * (eye + Vec3::Y * 3.0).extend(1.0);
        assert!(up.y / up.w < 0.0);
    }

    #[test]
    fn scroll_follows_the_camera_heading() {
        assert_eq!(scroll(Vec3::Z), 0.0);
        assert!((scroll(Vec3::X) - 0.25).abs() < 1e-6);
        assert!((scroll(-Vec3::X) - 0.75).abs() < 1e-6);
        assert!((scroll(-Vec3::Z) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn intensity_and_fov_by_place_and_time() {
        assert!((INTENSITY_BRIGHT - 0.374).abs() < 1e-6 && (INTENSITY - 0.15).abs() < 1e-6);
        let m = |g, n| env_map(None, Vec3::ZERO, Vec3::X, g, n).intensity;
        assert_eq!((m(true, false), m(false, true), m(false, false)), (INTENSITY_BRIGHT, INTENSITY_BRIGHT, INTENSITY));
        // The garage camera's 100° against 140°: a narrower view scales clip x up.
        let p = |g| env_map(None, Vec3::new(0.0, 0.0, 10.0), Vec3::X, g, false).sky_view_proj.col(0).x.abs();
        assert!(p(true) > p(false));
    }
}

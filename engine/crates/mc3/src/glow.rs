//! The glow-object system (glow.md "Glow record", R-15): a glow record is faced (FUN_002541B0), queued with its
//! distance-scaled sizes (FUN_00251AA8) and drawn by the manager's passes (FUN_00252520) with the frame's
//! `glowCondition` blend. Ported for the checkpoint markers' glow (FUN_00255458 from FUN_003CB6E8): the soft glow
//! (pass 1, `fx_hlight_glow`), the star (pass 2, `fx_starpattern`) and the far sprite (pass 5); the prop lights
//! (`propglow`) add the fixed-size star (pass 3, `fx_glowstar`) and the cone (pass 4, `fx_glowcone`).
//!
//! Interim (GU-48): the point-sprite batches (passes 1 and 5, FUN_0052D098 / FUN_0052CD60) are drawn as camera-facing
//! quads of ± the size in world units, as the tyre particles (GU-53); the star axes are turned about the view axis
//! with right → up for a positive angle (FUN_0023F8B8's sign not checked); the entry's size scale +0x368 (record
//! +0x98) is not applied (its reader is not traced).

use glam::{Vec3, Vec4};
use mc3_assets::tune::Tune;
use mc3_render::DynTri;

/// A `glowCondition` tune (vtable 0x625160; FUN_0024CA78 defaults: multipliers 1, scales 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Condition {
    pub soft_scale: f32,
    pub soft_mul: Vec4,
    pub star_scale: f32,
    pub star_mul: Vec4,
    pub cone_scale: f32,
    pub cone_mul: Vec4,
}

impl Default for Condition {
    fn default() -> Condition {
        Condition { soft_scale: 1.0, soft_mul: Vec4::ONE, star_scale: 1.0, star_mul: Vec4::ONE, cone_scale: 1.0, cone_mul: Vec4::ONE }
    }
}

impl Condition {
    pub fn from_tune(t: &Tune) -> Condition {
        let d = Condition::default();
        let v4 = |k: &str, dv: Vec4| match t.get(k) {
            Some(w) if w.len() >= 4 => {
                let f: Vec<f32> = w.iter().map(|x| x.parse().unwrap_or(0.0)).collect();
                Vec4::new(f[0], f[1], f[2], f[3])
            }
            _ => dv,
        };
        Condition {
            soft_scale: t.f32("softGlowScale", d.soft_scale),
            soft_mul: v4("softGlowMultiply", d.soft_mul),
            star_scale: t.f32("starScale", d.star_scale),
            star_mul: v4("starMultiply", d.star_mul),
            cone_scale: t.f32("coneScale", d.cone_scale),
            cone_mul: v4("coneMultiply", d.cone_mul),
        }
    }

    fn lerp(a: &Condition, b: &Condition, t: f32) -> Condition {
        let f = |x: f32, y: f32| x + (y - x) * t;
        Condition {
            soft_scale: f(a.soft_scale, b.soft_scale),
            soft_mul: a.soft_mul + (b.soft_mul - a.soft_mul) * t,
            star_scale: f(a.star_scale, b.star_scale),
            star_mul: a.star_mul + (b.star_mul - a.star_mul) * t,
            cone_scale: f(a.cone_scale, b.cone_scale),
            cone_mul: a.cone_mul + (b.cone_mul - a.cone_mul) * t,
        }
    }

    /// FUN_00250870: A = lerp(midnight, foggy, `sm_currentFoggyVal`), B = lerp(midnight, bright,
    /// `sm_currentBrightVal`), the frame's block = (A + B) / 2 per field (FUN_00250938).
    pub fn frame(midnight: &Condition, foggy: &Condition, bright: &Condition, foggy_val: f32, bright_val: f32) -> Condition {
        let a = Condition::lerp(midnight, foggy, foggy_val);
        let b = Condition::lerp(midnight, bright, bright_val);
        Condition::lerp(&a, &b, 0.5)
    }
}

/// A glow record (FUN_00250770; glow.md "Glow record").
#[derive(Clone, Copy, Debug, Default)]
pub struct Record {
    /// +0x00 / +0x10 / +0x20 / +0x30.
    pub colors: [Vec4; 4],
    /// +0x64.
    pub position: Vec3,
    /// +0x70 (star size) and +0x74 (soft-glow size).
    pub star_size: f32,
    pub soft_size: f32,
    /// +0x8C / +0x90: the star's and the soft glow's y raise.
    pub star_raise: f32,
    pub soft_raise: f32,
    /// +0x7C / +0x94: the cone's size and y raise.
    pub cone_size: f32,
    pub cone_raise: f32,
    /// +0x9C.
    pub intensity: f32,
    /// +0xA0: the distance to the glow manager's eye.
    pub distance: f32,
    /// +0xA6: fixed sizes.
    pub fixed: bool,
    /// +0xA7: 1 star, 2 soft glow, 8 cone.
    pub flags: u8,
    /// +0xA8 (0.02).
    pub second: f32,
    /// +0x58..+0x60: the z row the directional facing tests (+0xA4).
    pub z_row: Vec3,
    pub directional: bool,
}

/// One queued glow (an 0xB0-byte entry at mcGlow +0x2D0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub colors: [Vec4; 4],
    pub position: Vec3,
    /// +0x340 / +0x378: the star's two half sizes; +0x344 the soft glow's.
    pub star: f32,
    pub star2: f32,
    pub soft: f32,
    pub star_raise: f32,
    pub soft_raise: f32,
    /// +0x34C / +0x364: the cone's size and y raise.
    pub cone: f32,
    pub cone_raise: f32,
    pub intensity: f32,
    pub fixed: bool,
    pub flags: u8,
}

/// A far sprite (pass 5 list): position, size, colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Far {
    pub position: Vec3,
    pub size: f32,
    pub color: Vec4,
}

/// FUN_002541B0(manager, record): with u the unit direction from the record to the eye, a directional record
/// (+0xA4) faces f = max(0, −(u · z row) − `cut`) / (1 − `cut`) (`cut` = mcGlow +0x2B0, `sm_fov`, which some callers
/// override around the call); at f ≤ 0 the intensity becomes 0 and nothing else changes. Otherwise (f = 1 for a
/// non-directional record) the intensity is min(1, f), the size scale +0x98 (not read by the ported passes) is
/// (+0xA5 ? max(0.25, f) : 1) × max(1, 0.025 · distance), and the position moves 0.5 m towards the eye.
pub fn face(r: &mut Record, eye: Vec3, cut: f32) {
    let u = (eye - r.position).normalize_or_zero();
    let f = if r.directional {
        let f = (-u.dot(r.z_row) - cut).max(0.0) / (1.0 - cut);
        if f <= 0.0 {
            r.intensity = 0.0;
            return;
        }
        f
    } else {
        1.0
    };
    r.intensity = f.min(1.0);
    r.position += u * 0.5;
}

/// FUN_00251AA8 with queue flag 0x80 for a record without flag 0x10 (glow.md): `range` = DAT_00615B14 (300),
/// `k` = mcGlow +0x2B4 = tan(fov / 2). Returns the far sprite (range/2 < d < 500) and the entry (d ≤ range and
/// d ≤ 300).
pub fn queue(r: &Record, range: f32, k: f32) -> (Option<Far>, Option<Entry>) {
    if r.intensity < 0.001 {
        return (None, None);
    }
    let d = r.distance;
    let half = range * 0.5;
    let mut far = None;
    if half < d && d < 500.0 {
        let a = if range <= d { r.colors[0].w } else { r.colors[0].w * ((d - half) / half) };
        let a = if r.directional { a * r.intensity } else { a };
        let size = 0.01 * d * k * (1.0 - (d / 500.0).clamp(0.0, 1.0));
        far = Some(Far { position: r.position + Vec3::Y * r.star_raise, size, color: r.colors[0].truncate().extend(a) });
        if range < d {
            return (far, None);
        }
    }
    if 300.0 < d {
        return (far, None);
    }
    let (star, star2) = if r.fixed {
        (r.star_size, r.second)
    } else {
        let t = (d / 100.0).clamp(0.0, 1.0);
        let dk = d * k;
        (r.star_size * 0.25 * dk * (1.0 - 0.75 * t), r.second + dk * (0.05 - 0.034 * t))
    };
    let fade = 1.0 - (d / range).clamp(0.0, 1.0);
    let mut colors = r.colors;
    for c in colors.iter_mut().take(3) {
        c.w *= fade;
    }
    let e = Entry {
        colors,
        position: r.position,
        star,
        star2,
        soft: r.soft_size,
        star_raise: r.star_raise,
        soft_raise: r.soft_raise,
        cone: r.cone_size,
        cone_raise: r.cone_raise,
        intensity: r.intensity,
        fixed: r.fixed,
        flags: r.flags,
    };
    (far, Some(e))
}

/// FUN_00251AA8's caps around `queue`: nothing is queued once this view's entry count (mcGlow +0x4C[view]) reached
/// 350 / the buffer count (mcGlow +0x1FC = the local player count, session +0x50; +0x200 is the view's buffer), and a
/// far sprite only while the view's far count (+0x5C[view]) is below 500. Returns whether an entry was queued (the
/// function's 1).
///
/// With `env` the queue flags are 0xC0: after the intensity and entry-cap tests and before the 0x80 queue,
/// FUN_00251AA8 runs FUN_002514F0 for flag 0x40 ([`EnvGlows::push`], the car environment map's list).
pub fn push_env(r: &Record, range: f32, k: f32, players: usize, entries: &mut Vec<Entry>, far: &mut Vec<Far>, env: Option<&mut EnvGlows>) -> bool {
    if r.intensity < 0.001 || 350 / players.max(1) <= entries.len() {
        return false;
    }
    if let Some(env) = env {
        env.push(r);
    }
    let (f, e) = queue(r, range, k);
    if far.len() < 500 {
        far.extend(f);
    }
    let queued = e.is_some();
    entries.extend(e);
    queued
}

/// FUN_002514F0's constants: the range D (DAT_00615B28), the frame's x / y scales (DAT_00615B1C / DAT_00615B20) and
/// the near size (DAT_00615B24; 0.05 far, an immediate).
pub const ENV_RANGE: f32 = 75.0;
pub const ENV_SCALE: [f32; 2] = [2.0, 1.5];
pub const ENV_NEAR_SIZE: f32 = 0.1;
pub const ENV_FAR_SIZE: f32 = 0.05;
/// mcGlow +0x2CC's capacity (FUN_002514F0 queues while the count is below 0x80).
pub const ENV_MAX: usize = 128;

/// mcGlow's environment-map glow list (+0x2CC; centres +0x120C0, colours +0x11EC0): filled by FUN_002514F0 as records
/// are queued with flag 0x40, drawn and emptied by FUN_005641E8 → FUN_00254130 in the next pass 8.
#[derive(Clone, Debug, Default)]
pub struct EnvGlows {
    /// The map's centre C: the environment manager's +0x48 (the view's car position, or `envmap::NO_SUBJECT`).
    pub centre: Vec3,
    /// mcGlow +0xD4: the view's camera position.
    pub eye: Vec3,
    pub list: Vec<mc3_render::envmap::Glow>,
}

impl EnvGlows {
    /// FUN_002514F0's caps (the record's distance below [`ENV_RANGE`], fewer than 128 queued, record flag 0x20
    /// clear), then [`env_glow`].
    pub fn push(&mut self, r: &Record) {
        if ENV_RANGE <= r.distance || ENV_MAX <= self.list.len() || r.flags & 0x20 != 0 {
            return;
        }
        self.list.extend(env_glow(r, self.centre, self.eye));
    }
}

/// FUN_002514F0's entry for record `r` (its +0xA0 distance below [`ENV_RANGE`]), centre C, camera `eye`: f =
/// clamp(distance / 75, 0, 1); the colour is record colour 1 (+0x10..+0x1C) packed as bytes c · 255 (`& 0xFF`) with
/// alpha ((a · (1 − f) · 255) & 0xFF + 1) >> 1; with u = normalise(glow − C), w = normalise(eye − C) and the half
/// vector h = normalise(u + w), M = FUN_002410D8(C − eye) (`envmap::look_rows`) and t = h in M's frame (FUN_00240E80
/// of M without translation, length L): centre x = −t.x / L · (1 − |h · M.x|) · 2, y = t.y / L · (1 − |h · M.z|) · 1.5,
/// size 0.1 + (0.05 − 0.1) · f. None where a length is below 0.001 (the function returns early).
/// The colour is given as program 21 (FUN_0052CD60, MSCAL 0x0C) sends it: RGB halved (0x51 `loi 0.5`, 0x52
/// `muli.xyz`, `ftoi0` truncating), the alpha byte as it is, on the PS2 scale (0x80 = 1).
pub fn env_glow(r: &Record, centre: Vec3, eye: Vec3) -> Option<mc3_render::envmap::Glow> {
    let f = (r.distance / ENV_RANGE).clamp(0.0, 1.0);
    let c = r.colors[1];
    let byte = |v: f32| (v * 255.0) as i32 & 0xFF;
    let a = (((c.w * (1.0 - f) * 255.0) as i32 & 0xFF) + 1) >> 1;
    let color = [(byte(c.x) >> 1) as f32 / 128.0, (byte(c.y) >> 1) as f32 / 128.0, (byte(c.z) >> 1) as f32 / 128.0, a as f32 / 128.0];
    let unit = |v: Vec3| {
        let l = v.length();
        (0.001 <= l).then(|| v / l)
    };
    let u = unit(r.position - centre)?;
    let w = unit(eye - centre)?;
    let h = unit(u + w)?;
    let m = mc3_render::envmap::look_rows(centre - eye);
    let t = Vec3::new(h.dot(m[0]), h.dot(m[1]), h.dot(m[2]));
    let l = t.length();
    if l < 0.001 {
        return None;
    }
    let x = -(t.x / l) * (1.0 - h.dot(m[0]).abs()) * ENV_SCALE[0];
    let y = (t.y / l) * (1.0 - h.dot(m[2]).abs()) * ENV_SCALE[1];
    Some(mc3_render::envmap::Glow { centre: [x, y], size: ENV_NEAR_SIZE + (ENV_FAR_SIZE - ENV_NEAR_SIZE) * f, color })
}

/// The star axis angles DAT_00615B2C / DAT_00615B30 (static).
const STAR_ANGLES: [f32; 2] = [0.1, 0.648];

/// A program-21 point sprite (FUN_0052D098 / FUN_0052CD60 with tile set 1, rotation and tile 0): a view-aligned
/// square of half-size `s` world units (vu1.md "Program 21"). Its UVs are tile 0 of FUN_0052C8E0(0x6F5AE0, 1), the
/// inset (0.05, 0.05, 0.95, 0.95) (`envmap::GLOW_TILE`), placed as 0x4B..0x77 place them: (u0, v0) at corner A,
/// (u1, v0) at B, (u0, v1) at −B and (u1, v1) at −A. At rotation 0 the corner table (FUN_0052C998) gives A =
/// (−0.25 px, −0.25 py) and B = (0.25 px, −0.25 py) with px, py > 0, and the viewport's y scale is negative (mem 8.y =
/// −896, clip y up), so A is the bottom left on screen: the texture's v0 row is at the bottom (drawn upside down
/// against its image), u0 on the left.
fn quad(c: Vec3, right: Vec3, up: Vec3, s: f32, color: [f32; 4], out: &mut Vec<DynTri>) {
    let (dx, dy) = (right * s, up * s);
    let p = [c - dx + dy, c + dx + dy, c - dx - dy, c + dx - dy];
    let [u0, v0, u1, v1] = mc3_render::envmap::GLOW_TILE;
    let uv = [[u0, v1], [u1, v1], [u0, v0], [u1, v0]];
    out.push(DynTri { corners: [p[0], p[1], p[2]], uv: [uv[0], uv[1], uv[2]], colors: [color; 3] });
    out.push(DynTri { corners: [p[2], p[1], p[3]], uv: [uv[2], uv[1], uv[3]], colors: [color; 3] });
}

fn gs(c: Vec4) -> [f32; 4] {
    crate::markers::gs_half(c.truncate().extend(0.0), c.w.clamp(0.0, 1.0))
}

/// The point-sprite passes' GS colour (passes 1, 3 and 4 at 0x2529E0 / 0x25391C / 0x253C78, and the far sprites
/// FUN_00251AA8 queues at 0x251C80): the EE packs each RGB byte as c·255 masked to 8 bits and the alpha byte as
/// (a·255 + 1) / 2, and VU1 program 21 then halves the RGB (0x51 `loi 0.5`, 0x52 `muli.xyz vf28, vf28`, 0x6F `ftoi0`
/// truncating) and sends the alpha as it is, so on the PS2 scale (0x80 = 1.0) a white sprite modulates its texture by
/// 127/128, as every other program-21 user (`particlefog::sprite_color`, `env_glow`). The star fans (pass 2) halve
/// their RGB on the EE instead (`srl 1` at 0x253184, the immediate renderer).
fn gs_sprite(c: Vec4) -> [f32; 4] {
    let byte = |v: f32| (v * 255.0) as i32 & 0xFF;
    let a = ((((c.w.clamp(0.0, 1.0) * 255.0) as i32) & 0xFF) + 1) >> 1;
    [(byte(c.x) >> 1) as f32 / 128.0, (byte(c.y) >> 1) as f32 / 128.0, (byte(c.z) >> 1) as f32 / 128.0, a as f32 / 128.0]
}

/// Pass 1 (flag 2): the soft glow, `fx_hlight_glow`, at the position raised by +0x360, size +0x344 × `softGlowScale`,
/// colour 1 × `softGlowMultiply` × intensity.
pub fn soft(entries: &[Entry], far: &[Far], cond: &Condition, right: Vec3, up: Vec3) -> Vec<DynTri> {
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| e.flags & 2 != 0) {
        let c = e.colors[1] * cond.soft_mul * e.intensity;
        quad(e.position + Vec3::Y * e.soft_raise, right, up, e.soft * cond.soft_scale, gs_sprite(c), &mut out);
    }
    // Pass 5: the far sprites, same texture.
    for f in far {
        quad(f.position, right, up, f.size, gs_sprite(f.color), &mut out);
    }
    out
}

/// Pass 2 (flag 1, +0x376 clear): two fans (FUN_00530200(5, 6)) per glow, `fx_starpattern`: centre C (position
/// raised by +0x35C), then C − A, C + B, C + A, C − B, C − A with UVs (0, ½), (1, ½), (0, 1), (1, ½), (0, 0), (1, ½),
/// A = the turned right axis × +0x340 · `starScale`, B = the turned up axis × +0x378; the centre has colour 0 ×
/// `starMultiply` × intensity with its alpha, the rim the same RGB with alpha 0.
pub fn star(entries: &[Entry], cond: &Condition, right: Vec3, up: Vec3) -> Vec<DynTri> {
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| e.flags & 1 != 0 && !e.fixed) {
        let c = e.colors[0] * cond.star_mul * e.intensity;
        let (centre_c, rim_c) = (gs(c), gs(c.truncate().extend(0.0)));
        let centre = e.position + Vec3::Y * e.star_raise;
        for angle in STAR_ANGLES {
            let (s, co) = angle.sin_cos();
            let (r, u) = (right * co + up * s, up * co - right * s);
            let a = r * (e.star * cond.star_scale);
            let b = u * e.star2;
            let rim = [centre - a, centre + b, centre + a, centre - b, centre - a];
            let uv = [[1.0, 0.5], [0.0, 1.0], [1.0, 0.5], [0.0, 0.0], [1.0, 0.5]];
            for k in 0..4 {
                out.push(DynTri { corners: [centre, rim[k], rim[k + 1]], uv: [[0.0, 0.5], uv[k], uv[k + 1]], colors: [centre_c, rim_c, rim_c] });
            }
        }
    }
    out
}

/// Pass 3 (flag 1, +0x376 set): point sprites with `fx_glowstar`, at the position raised by +0x35C, size +0x340 ×
/// `starScale`, colour 0 × `starMultiply` × intensity.
pub fn glowstar(entries: &[Entry], cond: &Condition, right: Vec3, up: Vec3) -> Vec<DynTri> {
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| e.flags & 1 != 0 && e.fixed) {
        let c = e.colors[0] * cond.star_mul * e.intensity;
        // Program 21's half-size is w (its corner table's 0.25 cancels the camera's x4 guard band, vu1.md).
        quad(e.position + Vec3::Y * e.star_raise, right, up, e.star * cond.star_scale, gs_sprite(c), &mut out);
    }
    out
}

/// Pass 4 (flag 8): point sprites with `fx_glowcone`, size +0x34C × `coneScale`, colour 2 × `coneMultiply` ×
/// intensity. The pass first adds +0x364 to the entry's y and then raises the sprite by +0x364 again, so the cone
/// sits at y + 2 · +0x364.
pub fn cone(entries: &[Entry], cond: &Condition, right: Vec3, up: Vec3) -> Vec<DynTri> {
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| e.flags & 8 != 0) {
        let c = e.colors[2] * cond.cone_mul * e.intensity;
        quad(e.position + Vec3::Y * (2.0 * e.cone_raise), right, up, e.cone * cond.cone_scale, gs_sprite(c), &mut out);
    }
    out
}

/// `tune/hdr/<variant>_hdrparam<N>.mcfbglowparams` (name `"%s_%s_%s_hdrparam%d"`, FUN_001C9120 from 0x1BE1A4 with the
/// city, time and weather; its loop loads N = 0 only), as the frame-buffer glow's parameters. Every shipped file sets
/// every field the chain reads; one that lacks any is not drawn.
pub fn fb_glow_params(t: &Tune) -> Option<mc3_render::fbglow::Params> {
    let f = |k: &str| t.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<f32>().ok());
    let min: Vec<f32> = t.get("m_minLevels")?.iter().filter_map(|s| s.parse().ok()).collect();
    let n = f("m_numGaussians")? as usize;
    let gaussians: Vec<(f32, f32)> = (0..n.min(2)).map(|g| Some((f(&format!("radius_scale{g}"))?, f(&format!("amp{g}"))?))).collect::<Option<_>>()?;
    Some(mc3_render::fbglow::Params {
        min_levels: [*min.first()?, *min.get(1)?, *min.get(2)?, min.get(3).copied().unwrap_or(0.0)],
        use_fb_alpha: f("m_useFbAlpha")? != 0.0,
        horiz_alpha: f("m_horizAlpha")?,
        blur_radius: f("m_blurRadius")? as i32,
        gaussians,
    })
}

/// The sun's fields of `tune/effects/<variant>.mcglow` (glow.md "Sun"); every shipped file sets them all, and one that
/// lacks any draws no sun.
pub fn sun_params(t: &Tune) -> Option<mc3_render::sun::Params> {
    let f = |k: &str| t.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<f32>().ok());
    let v4 = |k: &str| -> Option<[f32; 4]> {
        let v: Vec<f32> = t.get(k)?.iter().filter_map(|s| s.parse().ok()).collect();
        Some([*v.first()?, *v.get(1)?, *v.get(2)?, *v.get(3)?])
    };
    Some(mc3_render::sun::Params {
        color1: v4("m_sunColor1")?,
        color2: v4("m_sunColor2")?,
        size1: f("m_sunSize1")?,
        size2: f("m_sunSize2")?,
        elevation: f("m_sunElevation")?,
        rot: f("m_sunRot")?,
        num_down_samples: f("m_numDownSamples")? as i32,
        dist_mod: f("sm_distMod")?,
    })
}

/// The sun's road reflection: FUN_0024FFB0's glow record (FUN_00250770, then colour 3 = `m_sunColor2`, the identity
/// axes, the position at the sun, +0x80 / +0x84 = 160 / 400, +0x88 = the camera's y − 2, intensity +0x9C = 1,
/// +0xA0 = 1, +0xA4..+0xA6 = 0, flags +0xA7 = 0x10) through FUN_00251AA8(mcGlow, record, 0x80, 1), whose flag-0x10 path
/// only adds an entry to the reflection list drawn by FUN_00253F48 (as `CarLights::reflections`: w = 160 ·
/// `m_reflectionWidthMod`, s = lerp(400 · `m_reflectionHeightMod`, w, |z row y|), centred s below +0x88, turned −π/2;
/// alpha = colour 3's without +0xA4's intensity). `road`: (`m_roadShiniess`, width mod, height mod), the first unused.
/// The list is drawn and emptied in pass 4 (FUN_00253F48 zeroes +0x64), before 0x511D48, so the game draws this
/// entry with the next frame's list.
pub fn sun_reflection(sun: Vec3, eye: Vec3, eye_z_y: f32, color2: Vec4, road: (f32, f32, f32)) -> crate::particles::Sprite {
    let y = eye.y - 2.0;
    let w = 160.0 * road.1;
    let h = 400.0 * road.2;
    let s = h + (w - h) * eye_z_y.abs();
    crate::particles::Sprite { position: Vec3::new(sun.x, y - s, sun.z), tile: 0, radius: glam::Vec2::new(s, w), angle: -std::f32::consts::FRAC_PI_2, color: color2 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rival_icons_lamp_star_matches_the_program_21_packet() {
        // GU-128: view 0 entry 24 in the rival_icons capture. The two colours
        // have different intensities and the fixed star ignores the distance scale.
        let e = Entry {
            colors: [Vec4::new(0.64, 0.70, 1.0, 0.8235), Vec4::new(1.0, 1.0, 1.0, 0.8235), Vec4::ZERO, Vec4::ZERO],
            position: Vec3::ZERO, star: 3.15, star2: 0.0, soft: 2.1, star_raise: 0.1,
            soft_raise: 0.0, cone: 5.0, cone_raise: -2.2, intensity: 1.0, fixed: true, flags: 0x0b,
        };
        let cond = Condition {
            star_mul: Vec4::new(1.0, 1.0, 1.0, 0.555), soft_mul: Vec4::new(1.0, 1.0, 1.0, 0.366),
            soft_scale: 1.125, ..Condition::default()
        };
        let star = glowstar(std::slice::from_ref(&e), &cond, Vec3::X, Vec3::Y);
        let halo = soft(&[e], &[], &cond, Vec3::X, Vec3::Y);
        assert_eq!(star[0].colors[0], [81.0, 89.0, 127.0, 58.0].map(|b| b / 128.0));
        assert_eq!(halo[0].colors[0], [127.0, 127.0, 127.0, 38.0].map(|b| b / 128.0));
        assert_eq!(star[0].corners[0].x, -3.15);
        assert_eq!(halo[0].corners[0].x, -2.1 * 1.125);
    }

    #[test]
    fn point_sprites_take_program_21s_halved_rgb_and_full_size() {
        // EE bytes 255 / 127 / 0, then program 21's `muli.xyz` by 0.5 truncated (0x51..0x6F); alpha (127 + 1) >> 1.
        assert_eq!(gs_sprite(Vec4::new(1.0, 0.5, 0.0, 0.5)), [127.0 / 128.0, 63.0 / 128.0, 0.0, 64.0 / 128.0]);
        assert_eq!(gs_sprite(Vec4::ONE), gs(Vec4::ONE));
        // Pass 3 (fixed flare): ± +0x340 × `starScale` world units about the raised centre, as pass 1.
        let e = Entry {
            colors: [Vec4::ONE; 4],
            position: Vec3::ZERO,
            star: 3.15,
            star2: 0.0,
            soft: 2.1,
            star_raise: 0.1,
            soft_raise: 0.0,
            cone: 0.0,
            cone_raise: 0.0,
            intensity: 1.0,
            fixed: true,
            flags: 1,
        };
        let cond = Condition { star_scale: 2.0, ..Condition::default() };
        let t = glowstar(&[e], &cond, Vec3::X, Vec3::Y);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].corners[0], Vec3::new(-6.3, 6.3 + 0.1, 0.0));
        assert_eq!(t[0].colors[0], gs_sprite(Vec4::ONE));
        // Top left (−B) takes (u0, v1) of the inset tile, bottom left (A) (u0, v0): v0 at the bottom.
        assert_eq!(t[0].uv[0], [0.05, 0.95]);
        assert_eq!(t[0].uv[2], [0.05, 0.05]);
        assert_eq!(t[0].corners[2], Vec3::new(-6.3, 0.1 - 6.3, 0.0));
    }

    #[test]
    fn sun_params_read_the_mcglow() {
        let t = Tune::parse("type: a\nmcGlow {\n  sm_distMod 0.399997 \n  m_sunColor1 0.160143\t0.148425\t0.144531\t0.058581 \n  m_sunColor2 1.000000\t1.000000\t1.000000\t0.468750 \n  m_sunSize1 52.000000 \n  m_sunSize2 110.000000 \n  m_sunElevation 0.308975 \n  m_sunRot 5.558937 \n  m_numDownSamples 4 \n}\n");
        let p = sun_params(&t).unwrap();
        assert_eq!(p.color1, [0.160143, 0.148425, 0.144531, 0.058581]);
        assert_eq!((p.size1, p.size2, p.num_down_samples), (52.0, 110.0, 4));
        assert_eq!((p.elevation, p.rot, p.dist_mod), (0.308975, 5.558937, 0.399997));
        assert!(p.drawn());
        let missing = Tune::parse("type: a\nmcGlow {\n  m_sunSize1 52.000000 \n}\n");
        assert!(sun_params(&missing).is_none());
    }

    #[test]
    fn sun_reflection_hangs_below_the_camera() {
        // Width mod 3.6, height mod 0.48: w = 576, h = 192; looking level (z row y 0): s = h.
        let s = sun_reflection(Vec3::new(500.0, 150.0, -200.0), Vec3::new(0.0, 3.0, 0.0), 0.0, Vec4::new(1.0, 1.0, 1.0, 0.46875), (0.6, 3.6, 0.48));
        assert_eq!(s.radius, glam::Vec2::new(192.0, 576.0));
        assert_eq!(s.position, Vec3::new(500.0, 1.0 - 192.0, -200.0));
        assert_eq!(s.angle, -std::f32::consts::FRAC_PI_2);
        // Looking straight down: s = w.
        assert_eq!(sun_reflection(Vec3::ZERO, Vec3::ZERO, -1.0, Vec4::ONE, (0.6, 3.6, 0.48)).radius.x, 576.0);
    }

    #[test]
    fn fb_glow_params_read_the_chain_fields() {
        let t = Tune::parse("type: a\nmcFbGlowParams {\n  m_minLevels 0.227495\t0.228441\t0.227496\t0.000000 \n  m_addSmooth 1 \n  m_blurRadius 19 \n  m_numGaussians 2 \n  radius_scale0 0.309993 \n  amp0 0.269992 \n  radius_scale1 4.500000 \n  amp1 0.530000 \n  m_baseAtten 1.000000 \n  m_horizAlpha 0.134992 \n  m_vertAlpha 0.200000 \n  m_useFbAlpha 1 \n}\n");
        let p = fb_glow_params(&t).unwrap();
        assert_eq!(p.blur_radius, 19);
        assert!(p.use_fb_alpha);
        assert_eq!(p.horiz_alpha, 0.134992, "m_horizAlpha, not m_vertAlpha");
        assert_eq!(p.gaussians, vec![(0.309993, 0.269992), (4.5, 0.53)]);
        assert_eq!(p.min_levels[1], 0.228441);
        // R = 19: h = 9, taps at −9..9.
        let g = mc3_render::fbglow::FbGlow::from_params(&p);
        assert_eq!((g.taps[0].0, g.taps[9].0), (-144, 0));
        assert_eq!(g.min_levels, [58, 58, 58]);
        assert!(fb_glow_params(&Tune::parse("type: a\nmcFbGlowParams {\n  m_blurRadius 19 \n}\n")).is_none());
    }

    use super::*;

    fn rec(d: f32) -> Record {
        Record {
            colors: [Vec4::ONE; 4],
            position: Vec3::ZERO,
            star_size: 0.5,
            soft_size: 0.5,
            star_raise: 0.0,
            soft_raise: 0.0,
            intensity: 1.0,
            distance: d,
            fixed: false,
            flags: 3,
            second: 0.02,
            ..Default::default()
        }
    }

    /// The lights flag +0x1C0: the garage's 0 fades fadeA out (every tail, side and head alpha carries it), 1 brings it
    /// back when the car drives out.
    #[test]
    fn the_lights_flag_drives_the_first_fade() {
        let mut l = CarLights { fade_a: 1.0, ..Default::default() };
        l.update(false, false, false, false, 1.0 / 60.0);
        assert!((l.fade_a - (1.0 - 10.5 / 60.0)).abs() < 1e-6);
        for _ in 0..120 {
            l.update(false, false, false, false, 1.0 / 60.0);
        }
        assert!(l.fade_a < 1e-6);
        l.update(true, false, false, false, 1.0 / 60.0);
        assert!((l.fade_a - 10.5 / 60.0).abs() < 1e-5);
    }

    #[test]
    fn env_glows_place_the_half_vector_and_fade_by_distance() {
        let mut r = rec(37.5);
        r.colors[1] = Vec4::new(1.0, 0.5, 0.0, 1.0);
        r.position = Vec3::new(10.0, 0.0, 0.0);
        let g = env_glow(&r, Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0)).unwrap();
        // h = (1, 0, 1) / √2; M looks along −z: x row (1, 0, 0), z row (0, 0, 1). x = −h.x (1 − h.x) · 2.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert!((g.centre[0] + s * (1.0 - s) * 2.0).abs() < 1e-5 && g.centre[1].abs() < 1e-6);
        assert!((g.size - 0.075).abs() < 1e-6);
        // Bytes 255, 127, 0 halved by program 21; alpha (127 + 1) >> 1 = 64 (f = 0.5).
        assert_eq!(g.color, [127.0 / 128.0, 63.0 / 128.0, 0.0, 64.0 / 128.0]);
        // A glow behind the eye along the line to the centre reflects at the middle.
        r.position = Vec3::new(0.0, 0.0, 20.0);
        let g = env_glow(&r, Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0)).unwrap();
        assert!(g.centre[0].abs() < 1e-6 && g.centre[1].abs() < 1e-6);
        // The list's caps: 75 m, record flag 0x20, 128 entries.
        let mut list = EnvGlows { centre: Vec3::ZERO, eye: Vec3::new(0.0, 0.0, 10.0), list: Vec::new() };
        list.push(&rec(75.0));
        let mut flagged = rec(10.0);
        flagged.flags |= 0x20;
        list.push(&flagged);
        assert!(list.list.is_empty());
        let mut near = rec(10.0);
        near.position = Vec3::new(5.0, 1.0, 0.0);
        for _ in 0..200 {
            list.push(&near);
        }
        assert_eq!(list.list.len(), ENV_MAX);
        // push_env queues it before the 0x80 entry, and not past the intensity test.
        let (mut e, mut f) = (Vec::new(), Vec::new());
        let mut list = EnvGlows { centre: Vec3::ZERO, eye: Vec3::new(0.0, 0.0, 10.0), list: Vec::new() };
        assert!(push_env(&near, 300.0, 1.0, 1, &mut e, &mut f, Some(&mut list)));
        near.intensity = 0.0;
        assert!(!push_env(&near, 300.0, 1.0, 1, &mut e, &mut f, Some(&mut list)));
        assert_eq!((list.list.len(), e.len()), (1, 1));
    }

    #[test]
    fn push_caps_entries_per_view_by_the_player_count() {
        let (mut e, mut f) = (Vec::new(), Vec::new());
        for _ in 0..400 {
            push_env(&rec(50.0), 300.0, 1.0, 2, &mut e, &mut f, None);
        }
        assert_eq!(e.len(), 175);
        // A full list drops the far sprite too (FUN_00251AA8 returns before it).
        assert!(!push_env(&rec(200.0), 300.0, 1.0, 2, &mut e, &mut f, None) && f.is_empty());
    }

    #[test]
    fn queue_scales_and_fades_by_distance() {
        let k = (0.5f32).tan();
        let (far, e) = queue(&rec(50.0), 300.0, k);
        assert!(far.is_none());
        let e = e.unwrap();
        // 0.5 · 0.25 · 50k · (1 − 0.75 · 0.5); 0.02 + 50k · (0.05 − 0.017).
        assert!((e.star - 0.5 * 0.25 * 50.0 * k * 0.625).abs() < 1e-5);
        assert!((e.star2 - (0.02 + 50.0 * k * 0.033)).abs() < 1e-5);
        assert!((e.colors[0].w - (1.0 - 50.0 / 300.0)).abs() < 1e-6 && e.colors[3].w == 1.0);
        // Past half the range a far sprite joins; past the range only it is left.
        let (far, e) = queue(&rec(200.0), 300.0, k);
        assert!(far.is_some() && e.is_some());
        let (far, e) = queue(&rec(350.0), 300.0, k);
        assert!(far.is_some() && e.is_none());
    }

    #[test]
    fn car_lights_pick_the_kit_tags() {
        let t = |n: &str, z: f32, at: [f32; 3]| (n.to_string(), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, z, at[0], at[1], at[2]]);
        let tags = vec![
            t("glow_side0", 1.0, [-0.7, 0.7, -1.6]),
            t("glow_swapbrakelight0_0", -1.0, [-0.6, 0.8, 1.9]),
            t("glow_swapbrakelight3_0", -1.0, [-0.6, 0.8, 1.9]),
            t("glow_frontfoglight3_0", 1.0, [0.0, 0.4, -2.0]),
        ];
        let l = CarLights::new(&tags, Kits::default());
        assert_eq!((l.fog.len(), l.brake.len(), l.side.len()), (0, 1, 1));
        let l3 = CarLights::new(&tags, Kits { front: 3, tail: 3, ..Kits::default() });
        assert_eq!((l3.fog.len(), l3.brake.len()), (1, 1));
        // Braking for a few frames lights the brake streak, seen from behind (eye at +z): it hangs below the road.
        let mut l = l;
        for _ in 0..30 {
            l.update(true, true, false, false, 1.0 / 60.0);
        }
        let v = RoadView { eye: Vec3::new(0.0, 2.0, 8.0), eye_z_y: 0.2, cut: 0.4, road: (0.6, 3.6, 0.48) };
        let s = l.reflections(glam::Mat4::IDENTITY, 0.0, Vec4::ONE, &v);
        let brake = s.iter().find(|x| (x.color.y - 0.1).abs() < 1e-6).expect("a brake streak");
        assert!(brake.position.y < 0.0 && (brake.angle + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        // The side light faces +z... its z row is +z, so from behind it faces away and is dropped.
        assert!(s.iter().all(|x| (x.color.x - 0.8).abs() > 1e-6));
    }

    #[test]
    fn road_reflections_follow_fun_00251aa8() {
        let v = RoadView { eye: Vec3::new(0.0, 2.0, 10.0), eye_z_y: 0.0, cut: 0.4, road: (0.5, 3.6, 0.48) };
        // A non-directional light 10 m ahead: the position moves 0.5 m towards the eye; alpha × shininess.
        let s = road_reflection(&v, 2.0, 10.0, 0.0, 0.0, Vec3::new(0.0, 2.0, 0.0), Vec3::Z, Vec4::new(1.0, 0.5, 0.2, 1.0), false).unwrap();
        assert!(s.position.distance(Vec3::new(0.0, -4.8, 0.5)) < 1e-5);
        assert!(s.radius.distance(glam::Vec2::new(4.8, 7.2)) < 1e-5);
        assert_eq!(s.color, Vec4::new(1.0, 0.5, 0.2, 0.5));
        // t = 1 (the traffic headlights): the full alpha whatever the shininess.
        assert_eq!(road_reflection(&v, 2.0, 10.0, 0.0, 1.0, Vec3::new(0.0, 2.0, 0.0), Vec3::Z, Vec4::ONE, false).unwrap().color.w, 1.0);
        // Directional (u the unit vector to the eye, +z): z row −z gives −(u·z) = 1, intensity 1; z row +z is turned
        // away (−1 below the cut) and adds nothing.
        let facing = road_reflection(&v, 2.0, 10.0, 0.0, 0.0, Vec3::new(0.0, 2.0, 0.0), Vec3::NEG_Z, Vec4::ONE, true).unwrap();
        assert_eq!(facing.color.w, 0.5);
        assert!(road_reflection(&v, 2.0, 10.0, 0.0, 0.0, Vec3::new(0.0, 2.0, 0.0), Vec3::Z, Vec4::ONE, true).is_none());
        // A ground above the eye adds nothing; the caps.
        assert!(road_reflection(&v, 2.0, 10.0, 2.5, 0.0, Vec3::ZERO, Vec3::Z, Vec4::ONE, false).is_none());
        let mut list = Vec::new();
        push_reflection(&mut list, true, Some(s));
        assert!(list.is_empty());
        for _ in 0..501 {
            push_reflection(&mut list, false, Some(s));
        }
        assert_eq!(list.len(), 500);
    }

    #[test]
    fn traffic_reflections_take_the_pass_four_groups() {
        let t = |n: &str, z: f32, at: [f32; 3]| (n.to_string(), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, z, at[0], at[1], at[2]]);
        // A light faces the eye when its z row points away from it (FUN_002541B0: −(u · z)).
        let tags = vec![t("glow_headlight0", 1.0, [-0.6, 0.7, -2.0]), t("glow_taillight0", -1.0, [-0.6, 0.8, 2.0]), t("glow_side0", 1.0, [-0.8, 0.7, -1.9])];
        let l = TrafficLamps::new(&tags);
        // Seen from ahead (−z) the headlight and the left indicator face the eye; the tail light faces away.
        let v = RoadView { eye: Vec3::new(0.0, 2.0, -20.0), eye_z_y: 0.0, cut: 0.4, road: (0.0, 3.6, 0.48) };
        let s = l.reflections(glam::Mat4::IDENTITY, glam::Mat4::IDENTITY, 0.1, 1 | 2, false, &v);
        assert_eq!(s.len(), 2);
        // The indicator: a1 1 → w 3.6, s = 10 · 0.48; alpha × shininess 0 → 0. The headlight: t 1 keeps alpha 1.
        assert_eq!((s[0].color.truncate(), s[0].color.w), (Vec3::new(0.8, 0.6, 0.1), 0.0));
        assert!((s[0].radius - glam::Vec2::new(4.8, 3.6)).length() < 1e-5);
        assert_eq!(s[1].color.truncate(), Vec3::new(1.0, 0.9, 0.6));
        assert!(0.99 < s[1].color.w, "alpha 1 × the facing intensity");
        // Parked: only the indicators. From behind, braking: the tail light with t 0.15 (alpha 0.15 at shininess 0).
        assert_eq!(l.reflections(glam::Mat4::IDENTITY, glam::Mat4::IDENTITY, 0.1, 1 | 2, true, &v).len(), 1);
        let back = RoadView { eye: Vec3::new(0.0, 2.0, 20.0), ..v };
        let s = l.reflections(glam::Mat4::IDENTITY, glam::Mat4::IDENTITY, 0.1, 8, false, &back);
        assert_eq!(s.len(), 1);
        assert!((0.148..0.15).contains(&s[0].color.w) && s[0].color.x == 0.6);
    }

    #[test]
    fn lamps_follow_the_emitters() {
        let t = |n: &str, z: f32, at: [f32; 3]| (n.to_string(), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, z, at[0], at[1], at[2]]);
        let tags = vec![t("glow_headlight0", 1.0, [-0.6, 0.7, -1.8]), t("glow_swapbrakelight0_0", -1.0, [-0.6, 0.8, 1.9]), t("glow_side0", 1.0, [-0.7, 0.7, -1.6]), t("glow_side0_r", 1.0, [-0.7, 0.7, -1.6])];
        let mut l = CarLights::new(&tags, Kits::default());
        assert_eq!((l.head.len(), l.brake.len(), l.side_kind.clone()), (1, 1, vec![1]));
        for _ in 0..60 {
            l.update(true, true, false, false, 1.0 / 60.0);
        }
        let lamp = LampTune {
            fov: 0.4, head_star: 1.3, head_glow: 1.18, head_color: Vec4::new(1.0, 1.0, 1.0, 0.7),
            tail_star: 0.46, tail_glow: 0.53, brake_star: 1.3, brake_glow: 0.7,
            tail_star_color: Vec4::new(1.0, 0.2, 0.2, 0.37), tail_glow_color: Vec4::new(1.0, 0.2, 0.2, 0.37),
            brake_star_color: Vec4::new(1.0, 0.3, 0.2, 0.6), brake_glow_color: Vec4::new(1.0, 0.2, 0.2, 0.9),
            opp_tail_star: 0.3, opp_tail_glow: 0.4, opp_brake_star: 1.1, opp_brake_glow: 0.7, opp_alpha: [0.92, 0.67, 0.9, 0.56],
            ..Default::default()
        };
        let recs = l.lamps(glam::Mat4::IDENTITY, headlight_color(true), &lamp, true);
        // Headlight: the xenon colour × m_headLightColor, alpha × fadeA; star 1.3, soft 1.18 · 0.85; flags 7 | 0x20.
        let (h, cut) = recs[0];
        assert!((h.colors[0].z - 1.0).abs() < 1e-6 && (h.colors[0].x - 0.84).abs() < 1e-6 && cut == 0.4);
        assert!((h.soft_size - 1.003).abs() < 1e-3 && h.flags == 0x27);
        // The brake lamp at full brake (b = 1): the brake star colour with alpha 0.6 × fadeA, sizes 1.3 / 0.7.
        let b = recs.iter().find(|(r, _)| r.position.z > 1.0 && r.star_size > 1.0).expect("the brake lamp").0;
        assert!((b.colors[0].y - 0.3).abs() < 1e-5 && (b.colors[0].w - 0.6 * l.fade_a).abs() < 1e-5 && b.flags == 0x23);
        // Faced from behind it shows; the headlight from behind is dropped.
        let mut b2 = b;
        face(&mut b2, Vec3::new(0.0, 1.0, 10.0), 0.4);
        assert!(0.9 < b2.intensity);
        let mut h2 = h;
        face(&mut h2, Vec3::new(0.0, 1.0, 10.0), 0.4);
        assert_eq!(h2.intensity, 0.0);
        // The red side light (`_r`) is glow-only (flags 2) at the facing cut −0.5.
        let (s, cut) = recs.iter().find(|(r, _)| r.flags & 0xF == 2).copied().unwrap();
        assert!((s.colors[1].y - 0.1).abs() < 1e-6 && cut == -0.5);
    }

    #[test]
    fn cop_lights_flash_and_spin() {
        let t = |n: &str, at: [f32; 3]| (n.to_string(), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, at[0], at[1], at[2]]);
        let tags = vec![t("glow_coplight0", [0.0, 1.5, 0.0]), t("glow_coplight0_b", [0.0, 1.5, 0.0]), t("glow_coplight1", [0.3, 1.5, 0.0]), t("glow_coplight1_w", [0.3, 1.5, 0.0]), t("glow_hibeam0", [-0.6, 0.7, -1.8]), t("glow_hibeam1", [0.6, 0.7, -1.8])];
        let mut l = CarLights::new(&tags, Kits::default());
        assert_eq!((l.cop.len(), l.hibeam_l.len(), l.hibeam_r.len()), (2, 1, 1));
        assert_eq!((l.cop[0].1, l.cop[1].1), (COP_COLORS[3], COP_COLORS[2]));
        // A car without cop groups cannot switch them on.
        let mut plain = CarLights::new(&tags[4..], Kits::default());
        plain.set_cop(true);
        assert!(!plain.cop_on);
        l.set_cop(true);
        // t = 0: the left flash is 1 − (1·0.5 + 0.5) = 0; at t = π (clock π/70) it is 1; the right is 9π behind.
        l.update_cop(0.0, 1.0 / 60.0);
        assert!(l.flash.0.abs() < 1e-6);
        l.update_cop(std::f32::consts::PI / 70.0, 1.0 / 60.0);
        assert!((l.flash.0 - 1.0).abs() < 1e-4 && l.flash.1 == 0.0, "{:?}", l.flash);
        assert!((l.spin - 2.0 * 15.0 / 60.0).abs() < 1e-6);
        let lamp = LampTune {
            fov: 0.4, head_star: 1.3, head_glow: 1.18, head_color: Vec4::ONE, tail_star: 0.0, tail_glow: 0.0, brake_star: 0.0, brake_glow: 0.0,
            tail_star_color: Vec4::ONE, tail_glow_color: Vec4::ONE, brake_star_color: Vec4::ONE, brake_glow_color: Vec4::ONE,
            opp_tail_star: 0.0, opp_tail_glow: 0.0, opp_brake_star: 0.0, opp_brake_glow: 0.0, opp_alpha: [1.0; 4],
            ..Default::default()
        };
        let recs = l.lamps(glam::Mat4::IDENTITY, Vec4::ONE, &lamp, false);
        // Beacons: flags 0x27, sizes 1, their colours, the z row turned by the spin about y.
        let beacons: Vec<_> = recs.iter().filter(|(r, _)| r.flags == 0x27).collect();
        assert_eq!(beacons.len(), 2);
        assert_eq!(beacons[0].0.colors[0], COP_COLORS[3]);
        assert!((beacons[0].0.z_row.x - l.spin.sin()).abs() < 1e-5);
        // The left high-beam half flashes (level 1); the right one is dark.
        assert_eq!(recs.iter().filter(|(r, _)| r.flags == 7 && r.position.z < -1.0).count(), 1);
    }

    #[test]
    fn traffic_lamps_follow_the_flags() {
        let t = |n: &str, at: [f32; 3], z: f32| (n.to_string(), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, z, at[0], at[1], at[2]]);
        let tags = vec![
            t("glow_headlight0", [-0.7, 1.1, -2.6], 1.0),
            t("glow_taillight0", [-1.0, 0.6, 3.5], -1.0),
            t("glow_side0", [-1.0, 0.6, 3.4], -1.0),
            t("glow_side1", [1.0, 0.6, 3.4], -1.0),
            t("glow_coplight0", [0.0, 2.0, 0.0], 1.0),
            t("glow_coplight0_r", [0.0, 2.0, 0.0], 1.0),
            t("glow_coplight1", [0.3, 2.0, 0.0], 1.0),
        ];
        let l = TrafficLamps::new(&tags);
        assert_eq!((l.head.len(), l.tail.len(), l.left.len(), l.right.len(), l.beacons.len()), (1, 1, 1, 1, 2));
        assert_eq!(l.beacons[0].2, Vec4::new(1.0, 0.1, 0.1, 1.0));
        assert_eq!(l.beacons[1].2, Vec4::new(0.3, 0.3, 1.0, 1.0));
        let lamp = LampTune {
            fov: 0.4, amb_head: (0.95, 0.8), amb_tail: (0.67, 0.55), amb_brake: (0.8, 0.9),
            amb_tail_glow: Vec4::new(1.0, 0.2, 0.2, 0.92), amb_tail_star: Vec4::new(1.0, 0.2, 0.2, 0.67),
            amb_brake_glow: Vec4::new(1.0, 0.2, 0.2, 0.77), amb_brake_star: Vec4::new(1.0, 0.3, 0.2, 0.56),
            ..Default::default()
        };
        // No flags: tail, head (tint 1) and the two beacons; no indicators.
        let r = l.lamps(glam::Mat4::IDENTITY, 0, 1, 0.0, &lamp, Some(glam::Mat4::IDENTITY));
        assert_eq!(r.len(), 4);
        let head = r.iter().find(|(x, _)| x.position.z < -2.0).unwrap();
        assert_eq!((head.0.colors[0], head.1), (Vec4::new(0.69, 0.69, 1.0, 1.0), 0.4));
        assert!((head.0.star_size - 0.95 * 0.75).abs() < 1e-6);
        // Braking (bit 3) swaps the tail for the brake values; the blink with bit 2 lights the right indicator.
        let r = l.lamps(glam::Mat4::IDENTITY, 8 | 1 | 4, 0, 0.0, &lamp, Some(glam::Mat4::IDENTITY));
        let tail = r.iter().find(|(x, _)| x.flags == 3 && x.position.z > 3.45).unwrap().0;
        assert_eq!((tail.colors[0], tail.star_size, tail.second), (lamp.amb_brake_star, 0.9, 0.02));
        let ind: Vec<_> = r.iter().filter(|(x, _)| (x.star_size - 0.35).abs() < 1e-6).collect();
        assert_eq!(ind.len(), 1);
        assert!(ind[0].0.position.x > 0.0);
        // The beacons turn by clock·15 plus their base k·π/2.
        let r = l.lamps(glam::Mat4::IDENTITY, 0, 0, 0.1, &lamp, Some(glam::Mat4::IDENTITY));
        let b1 = r.iter().filter(|(x, _)| x.colors[3] == Vec4::new(0.3, 0.3, 1.0, 1.0)).next().unwrap().0;
        assert!((b1.z_row.x - (std::f32::consts::FRAC_PI_2 + 1.5).sin()).abs() < 1e-5);
    }

    #[test]
    fn frame_condition_averages_the_two_blends() {
        let m = Condition::default();
        let f = Condition { soft_scale: 3.0, ..Condition::default() };
        let c = Condition::frame(&m, &f, &m, 0.5, 0.0);
        // A = 2, B = 1 → 1.5.
        assert!((c.soft_scale - 1.5).abs() < 1e-6);
    }
}

/// The car-light fields of the variant's `.mcglow` (mcGlow, glow.md "Sun and car-light glows").
#[derive(Clone, Copy, Debug, Default)]
pub struct LampTune {
    /// `sm_fov` +0x2B0: the directional facing cut.
    pub fov: f32,
    pub head_star: f32,
    pub head_glow: f32,
    pub head_color: Vec4,
    pub tail_star: f32,
    pub tail_glow: f32,
    pub brake_star: f32,
    pub brake_glow: f32,
    pub tail_star_color: Vec4,
    pub tail_glow_color: Vec4,
    pub brake_star_color: Vec4,
    pub brake_glow_color: Vec4,
    /// The `…Opponent` sizes (+0x168 / +0x16C / +0x178 / +0x17C) and alphas at +0x170 / +0x174 / +0x180 / +0x184.
    pub opp_tail_star: f32,
    pub opp_tail_glow: f32,
    pub opp_brake_star: f32,
    pub opp_brake_glow: f32,
    pub opp_alpha: [f32; 4],
    /// The traffic (`…Ambient`) values: head star / glow sizes +0x1D0 / +0x1D4, tail glow / star +0x1D8 / +0x1DC, brake
    /// glow / star +0x1E0 / +0x1E4, and the tail / brake glow and star colours +0x230 / +0x240 / +0x280 / +0x290.
    pub amb_head: (f32, f32),
    pub amb_tail: (f32, f32),
    pub amb_brake: (f32, f32),
    pub amb_tail_glow: Vec4,
    pub amb_tail_star: Vec4,
    pub amb_brake_glow: Vec4,
    pub amb_brake_star: Vec4,
}

impl LampTune {
    pub fn from_tune(t: &Tune) -> LampTune {
        let v = |n: &str| {
            let c: Vec<f32> = t.get(n).map(|v| v.iter().map(|x| x.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
            Vec4::new(c.first().copied().unwrap_or(1.0), c.get(1).copied().unwrap_or(1.0), c.get(2).copied().unwrap_or(1.0), c.get(3).copied().unwrap_or(1.0))
        };
        LampTune {
            fov: t.f32("sm_fov", 0.4),
            head_star: t.f32("m_headLightStarSize", 0.0),
            head_glow: t.f32("m_headLightGlowSize", 0.0),
            head_color: v("m_headLightColor"),
            tail_star: t.f32("m_tailLightStarSize", 0.0),
            tail_glow: t.f32("m_tailLightGlowSize", 0.0),
            brake_star: t.f32("m_brakeLightStarSize", 0.0),
            brake_glow: t.f32("m_brakeLightGlowSize", 0.0),
            tail_star_color: v("m_tailLightStarColor"),
            tail_glow_color: v("m_tailLightGlowColor"),
            brake_star_color: v("m_brakeLightStarColor"),
            brake_glow_color: v("m_brakeLightGlowColor"),
            opp_tail_star: t.f32("m_tailLightStarSizeOpponent", 0.0),
            opp_tail_glow: t.f32("m_tailLightGlowSizeOpponent", 0.0),
            opp_brake_star: t.f32("m_brakeLightStarSizeOpponent", 0.0),
            opp_brake_glow: t.f32("m_brakeLightGlowSizeOpponent", 0.0),
            // +0x170 `m_tailLightGlowAlphaOpponent`, +0x174 `…TailLightStarAlpha…`, +0x180 / +0x184 the brake pair.
            opp_alpha: [
                t.f32("m_tailLightGlowAlphaOpponent", 1.0),
                t.f32("m_tailLightStarAlphaOpponent", 1.0),
                t.f32("m_brakeLightGlowAlphaOpponent", 1.0),
                t.f32("m_brakeLightStarAlphaOpponent", 1.0),
            ],
            amb_head: (t.f32("m_headLightStarSizeAmbient", 0.0), t.f32("m_headLightGlowSizeAmbient", 0.0)),
            amb_tail: (t.f32("m_tailLightGlowSizeAmbient", 0.0), t.f32("m_tailLightStarSizeAmbient", 0.0)),
            amb_brake: (t.f32("m_brakeLightGlowSizeAmbient", 0.0), t.f32("m_brakeLightStarSizeAmbient", 0.0)),
            amb_tail_glow: v("m_tailLightGlowColorAmbient"),
            amb_tail_star: v("m_tailLightStarColorAmbient"),
            amb_brake_glow: v("m_brakeLightGlowColorAmbient"),
            amb_brake_star: v("m_brakeLightStarColorAmbient"),
        }
    }
}

/// The side-light colours DAT_006BEC10 (set by the lights constructor FUN_0030EBD8), by the light's byte: 0 amber, 1
/// (`_r`) red, 2 (`_w`) white.
const SIDE_COLORS: [Vec4; 3] = [Vec4::new(1.0, 1.0, 0.2, 1.0), Vec4::new(1.0, 0.1, 0.1, 1.0), Vec4::new(1.0, 1.0, 1.0, 1.0)];

/// The cop-light colours (DAT_006BEC40.., FUN_0030EF58) by the bone name's suffix: none (1, 1, 0.2), `_r` (1, 0.1,
/// 0.1), `_w` (0.7, 0.7, 1), `_b` (0.3, 0.3, 1).
const COP_COLORS: [Vec4; 4] = [Vec4::new(1.0, 1.0, 0.2, 1.0), Vec4::new(1.0, 0.1, 0.1, 1.0), Vec4::new(0.7, 0.7, 1.0, 1.0), Vec4::new(0.3, 0.3, 1.0, 1.0)];

/// The traffic headlight tints mcGlow +0x190 + 16 · index (the manager constructor FUN_0024CE10; the `.mcglow`
/// files' `m_ambientHeadlightColors_<n>` are not read).
const TRAFFIC_TINTS: [Vec4; 4] = [Vec4::new(1.0, 0.9, 0.85, 1.0), Vec4::new(0.69, 0.69, 1.0, 1.0), Vec4::new(0.55, 0.55, 0.42, 1.0), Vec4::ONE];

/// A traffic model's lamps (FUN_0021F98C, traffic.md "Lamps"): the tag frames of `glow_headlight0/1` (+0x3F0),
/// `glow_taillight0/1` (+0x450), the left indicators `glow_side0` / `glow_side2` (+0x4B0), the right ones `glow_side1`
/// / `glow_side3` (+0x510) and the beacons `glow_coplight0..3` (+0x580) with their base turn k·π/2 and colour.
#[derive(Clone, Debug, Default)]
pub struct TrafficLamps {
    pub head: Vec<[f32; 12]>,
    pub tail: Vec<[f32; 12]>,
    pub left: Vec<[f32; 12]>,
    pub right: Vec<[f32; 12]>,
    pub beacons: Vec<([f32; 12], f32, Vec4)>,
}

/// The rows of `m` turned about its own y by `angle` (FUN_0023F0F8).
fn turn_y(m: &[f32; 12], angle: f32) -> [f32; 12] {
    let (s, c) = angle.sin_cos();
    let (x, z) = (Vec3::new(m[0], m[1], m[2]), Vec3::new(m[6], m[7], m[8]));
    let (x2, z2) = (x * c - z * s, x * s + z * c);
    [x2.x, x2.y, x2.z, m[3], m[4], m[5], z2.x, z2.y, z2.z, m[9], m[10], m[11]]
}

impl TrafficLamps {
    pub fn new(tags: &[(String, [f32; 12])]) -> TrafficLamps {
        let find = |n: &str| tags.iter().find(|(t, _)| t == n).map(|(_, m)| *m);
        let pick = |names: &[&str]| names.iter().filter_map(|n| find(n)).collect::<Vec<_>>();
        let beacons = (0..4)
            .filter_map(|k| {
                let n = format!("glow_coplight{k}");
                let m = find(&n)?;
                // The bone name's suffix: `_r` (1, 0.1, 0.1), `_y` (1, 1, 0.2), else (0.3, 0.3, 1).
                let has = |s: &str| tags.iter().any(|(t, _)| *t == format!("{n}{s}"));
                let col = if has("_r") { Vec4::new(1.0, 0.1, 0.1, 1.0) } else if has("_y") { Vec4::new(1.0, 1.0, 0.2, 1.0) } else { Vec4::new(0.3, 0.3, 1.0, 1.0) };
                Some((m, k as f32 * std::f32::consts::FRAC_PI_2, col))
            })
            .collect();
        TrafficLamps {
            head: pick(&["glow_headlight0", "glow_headlight1"]),
            tail: pick(&["glow_taillight0", "glow_taillight1"]),
            left: pick(&["glow_side0", "glow_side2"]),
            right: pick(&["glow_side1", "glow_side3"]),
            beacons,
        }
    }

    /// FUN_0022AEC8's emitters for one car (mcGlow +0xAC = 1 within 500 m): `signal` = car +0x152, `tint` = +0x17A,
    /// `clock` = DAT_0070E524.
    /// - indicators (bit 0 with bit 1 / 2; FUN_002560A8): colour DAT_006B9D50 = (0.8, 0.6, 0.1, 1), sizes 0.35
    ///   (DAT_00615814), flags 7, the file's facing cut;
    /// - tail lights (FUN_00255868; brake lights FUN_00255A38 with bit 3): colour 0 the ambient star colour, colour 1
    ///   the glow colour, sizes the ambient star / glow sizes, +0xA8 0.01 / 0.02, flags 3, the file's cut;
    /// - headlights (FUN_00255640): the tint (+0x190 + 16·tint), sizes the ambient head sizes × 0.75, +0xA8 0.04, flags
    ///   7, cut 0.4;
    /// - beacons (FUN_00255458(1.0, …, 1, 3, …)): the light turned by clock · 15 about its y, sizes 1, flags 3.
    /// All directional. `tail` is the tail / brake lights' matrix: the car's, or a towing car's trailer matrix
    /// (+0xF8 → +0x160); None skips them (a parked controlled ambient).
    pub fn lamps(&self, car: glam::Mat4, signal: u8, tint: u8, clock: f32, lamp: &LampTune, tail: Option<glam::Mat4>) -> Vec<(Record, f32)> {
        let rec_at = |car: glam::Mat4, m: &[f32; 12], c0: Vec4, c1: Vec4, star: f32, soft: f32, second: f32, flags: u8| Record {
            colors: [c0, c1, Vec4::ONE, Vec4::ONE],
            position: car.transform_point3(Vec3::new(m[9], m[10], m[11])),
            star_size: star,
            soft_size: soft,
            intensity: 1.0,
            flags,
            second,
            z_row: car.transform_vector3(Vec3::new(m[6], m[7], m[8])).normalize_or_zero(),
            directional: true,
            ..Default::default()
        };
        let rec = |m: &[f32; 12], c0: Vec4, c1: Vec4, star: f32, soft: f32, second: f32, flags: u8| rec_at(car, m, c0, c1, star, soft, second, flags);
        let mut out = Vec::new();
        if signal & 1 != 0 {
            let amber = Vec4::new(0.8, 0.6, 0.1, 1.0);
            for (bit, lights) in [(2, &self.left), (4, &self.right)] {
                if signal & bit != 0 {
                    out.extend(lights.iter().map(|m| (rec(m, amber, amber, 0.35, 0.35, 0.02, 7), lamp.fov)));
                }
            }
        }
        let (glow, star, (gs, ss), second) = if signal & 8 != 0 {
            (lamp.amb_brake_glow, lamp.amb_brake_star, lamp.amb_brake, 0.02)
        } else {
            (lamp.amb_tail_glow, lamp.amb_tail_star, lamp.amb_tail, 0.01)
        };
        if let Some(at) = tail {
            out.extend(self.tail.iter().map(|m| (rec_at(at, m, star, glow, ss, gs, second, 3), lamp.fov)));
        }
        let c = TRAFFIC_TINTS[tint as usize % 4];
        out.extend(self.head.iter().map(|m| (rec(m, c, c, lamp.amb_head.0 * 0.75, lamp.amb_head.1 * 0.75, 0.04, 7), 0.4)));
        for (m, base, col) in &self.beacons {
            let mut r = rec(&turn_y(m, base + clock * 15.0), *col, *col, 1.0, 1.0, 0.02, 3);
            r.colors[3] = *col;
            out.push((r, lamp.fov));
        }
        out
    }
}

impl TrafficLamps {
    /// FUN_0022AEC8 pass 4 for one car: FUN_00255EE0(a1, 10, `ground_y`, t, …, the car matrix (car +0x40) × each of
    /// the group's two lights, colour, directional) (`road_reflection`), in this order: with +0x152 bit 0, the left
    /// (bit 1, +0x4B0) and right (bit 2, +0x510) indicators (1, t 0, DAT_006B9D50 = (0.8, 0.6, 0.1, 1)); then, unless
    /// `parked`, the tail lights +0x450 (0.5, t 0, DAT_006B9D30 = (0.4, 0, 0, 1); braking, bit 3: 1, t 0.15,
    /// DAT_006B9D40 = (0.6, 0, 0, 1)) and the headlights +0x3F0 (1, t 1, DAT_006B9D20 = (1, 0.9, 0.6, 1)). The
    /// colours are set at the traffic init (0x22DBB8..0x22DC58). A group the model lacks (+0x570 bit clear) adds
    /// nothing. The tail lights take `tail`: the car's matrix, or a towing car's trailer matrix (+0xF8 → +0x160).
    #[allow(clippy::too_many_arguments)]
    pub fn reflections(&self, car: glam::Mat4, tail: glam::Mat4, ground_y: f32, signal: u8, parked: bool, v: &RoadView) -> Vec<crate::particles::Sprite> {
        let group_at = |car: glam::Mat4, lights: &[[f32; 12]], a1: f32, t: f32, color: Vec4| -> Vec<crate::particles::Sprite> {
            lights
                .iter()
                .filter_map(|m| {
                    let pos = car.transform_point3(Vec3::new(m[9], m[10], m[11]));
                    let z = car.transform_vector3(Vec3::new(m[6], m[7], m[8]));
                    road_reflection(v, a1, 10.0, ground_y, t, pos, z, color, true)
                })
                .collect()
        };
        let group = |lights: &[[f32; 12]], a1: f32, t: f32, color: Vec4| group_at(car, lights, a1, t, color);
        let mut out = Vec::new();
        if signal & 1 != 0 {
            let amber = Vec4::new(0.8, 0.6, 0.1, 1.0);
            if signal & 2 != 0 {
                out.extend(group(&self.left, 1.0, 0.0, amber));
            }
            if signal & 4 != 0 {
                out.extend(group(&self.right, 1.0, 0.0, amber));
            }
        }
        if parked {
            return out;
        }
        if signal & 8 == 0 {
            out.extend(group_at(tail, &self.tail, 0.5, 0.0, Vec4::new(0.4, 0.0, 0.0, 1.0)));
        } else {
            out.extend(group_at(tail, &self.tail, 1.0, 0.15, Vec4::new(0.6, 0.0, 0.0, 1.0)));
        }
        out.extend(group(&self.head, 1.0, 1.0, Vec4::new(1.0, 0.9, 0.6, 1.0)));
        out
    }
}

/// The headlight colours the lights constructor sets: +0x10 (1, 0.9, 0.8, 1) and +0x20 (0.84, 0.84, 1, 1) with
/// `m_hasXenonHeadlights` (customisation +0x11ED; `default.mccarcustom`); FUN_0030FC08 copies one to +0xC0.
pub fn headlight_color(xenon: bool) -> Vec4 {
    if xenon { Vec4::new(0.84, 0.84, 1.0, 1.0) } else { Vec4::new(1.0, 0.9, 0.8, 1.0) }
}
/// The headlight lens colour DAT_006D4C60 (GU-172): the car update copies DAT_006D4C50 to it for a car with xenon
/// headlights, else DAT_006D4C40 (0x2FCCDC..0x2FCD08; both written by the static constructor at 0x3C3F78).
pub fn lens_color(xenon: bool) -> [f32; 4] {
    if xenon { [0.8, 0.8, 1.0, 1.0] } else { [1.0, 0.95, 0.8, 1.0] }
}


/// The car-light groups (glow.md "Car light flares", FUN_0030EF58's tag patterns), as car-space tag frames (x, y, z
/// rows and position), with the car draw object's fades.
#[derive(Clone, Debug, Default)]
pub struct CarLights {
    /// +0x90 `glow_headlight%d`, +0x140 `glow_hibeam%d`.
    pub head: Vec<[f32; 12]>,
    pub hibeam: Vec<[f32; 12]>,
    pub fog: Vec<[f32; 12]>,
    /// +0x280 tail, +0x2B0 brake, +0x2E0 `glow_thirdbrakelight`, +0x440 reverse.
    pub tail: Vec<[f32; 12]>,
    pub brake: Vec<[f32; 12]>,
    pub third: Vec<[f32; 12]>,
    pub reverse: Vec<[f32; 12]>,
    /// +0x1D0 with the per-light byte +0x88 (1 `_r`, 2 `_w`, else 0).
    pub side: Vec<[f32; 12]>,
    pub side_kind: Vec<u8>,
    /// The cop lights: +0x2F4 `glow_coplight%d` (spun about their y), +0x3A0 `glow_lflasher%d`, +0x3D0
    /// `glow_rflasher%d`, each with its colour by suffix (+0x320 / +0x3B0 / +0x3E0), and the high beams split by x into
    /// left +0x40 (x < −0.1) and right +0x44 (x > 0.1).
    pub cop: Vec<([f32; 12], Vec4)>,
    pub lflash: Vec<([f32; 12], Vec4)>,
    pub rflash: Vec<([f32; 12], Vec4)>,
    pub hibeam_l: Vec<[f32; 12]>,
    pub hibeam_r: Vec<[f32; 12]>,
    /// +0x34: the cop lights on (FUN_0030FBD0: only for a car with a cop group); +0x38 / +0x3C the flash levels;
    /// the beacons' spin angle (FUN_0023F0F8 by dt·15 per frame on their pose matrices).
    pub cop_on: bool,
    pub flash: (f32, f32),
    pub spin: f32,
    /// Car draw object +0x1C4 (towards the lights flag +0x1C0 = 1 at 10.5/s), +0x148 (the brake level), +0x14C (the
    /// reverse level) and +0x144 (the high-beam level).
    pub fade_a: f32,
    pub fade_b: f32,
    pub fade_rev: f32,
    pub fade_hi: f32,
    /// The entries whose tag bone the car update poses (`bind_bones`): (group, index, bone). The draw reads the pose's
    /// world matrices (car +0xD0 → +8), so a light on a pop-up headlight rises with it.
    pub posed: Vec<(u8, usize, u16)>,
}

/// The customisation kits the tag patterns use: car +0x1184 / +0x118C / +0x119C / +0x12BC, copied by FUN_002C6678 from
/// the part record bytes +0x20 / +0x21 / +0x2A / +0x2C (the `.carcfg` `FrontBumperIdx`, `RearBumperIdx`,
/// `BrushGuardIdx`, `TaillightGeomIdx`); the reset (0x2C5810) leaves them 0.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kits {
    pub front: i32,
    pub rear: i32,
    pub brush: i32,
    pub tail: i32,
}

impl CarLights {
    /// The levels the car update FUN_002FC880 writes into the shader registry each frame (0x2FCA44..0x2FCD08; GU-172).
    pub fn levels(&self, head_color: Vec4) -> mc3_assets::LightLevels {
        mc3_assets::LightLevels {
            head: self.fade_a.max(self.fade_hi),
            tail: self.fade_a,
            brake: self.fade_b,
            reverse: self.fade_rev,
            cop: self.cop_on as u8 as f32,
            flash: self.flash,
            colour: lens_color(head_color == headlight_color(true)),
        }
    }

    fn group(&mut self, g: u8) -> Option<&mut Vec<[f32; 12]>> {
        Some(match g {
            0 => &mut self.head,
            1 => &mut self.hibeam,
            2 => &mut self.fog,
            3 => &mut self.tail,
            4 => &mut self.brake,
            5 => &mut self.third,
            6 => &mut self.reverse,
            7 => &mut self.side,
            8 => &mut self.hibeam_l,
            9 => &mut self.hibeam_r,
            _ => return None,
        })
    }

    /// Binds every entry to its tag's bone (`Scene::exhaust_bones`) when a moving bone (`moving(bone)`, an ancestor
    /// posed by the car update) carries it; the entries are matched back to their tags by their rest frames.
    pub fn bind_bones(&mut self, tags: &[(String, [f32; 12])], bones: &std::collections::HashMap<String, usize>, moving: impl Fn(usize) -> bool) {
        self.posed.clear();
        let bone_of = |m: &[f32; 12]| tags.iter().filter(|(_, t)| t == m).find_map(|(n, _)| bones.get(n).copied().filter(|&b| moving(b)));
        for g in 0..10u8 {
            let frames = self.group(g).cloned().unwrap_or_default();
            for (k, m) in frames.iter().enumerate() {
                if let Some(b) = bone_of(m) {
                    self.posed.push((g, k, b as u16));
                }
            }
        }
        let colored: Vec<(u8, usize, u16)> = [(10u8, &self.cop), (11, &self.lflash), (12, &self.rflash)]
            .iter()
            .flat_map(|(g, list)| list.iter().enumerate().filter_map(move |(k, (m, _))| bone_of(m).map(|b| (*g, k, b as u16))).collect::<Vec<_>>())
            .collect();
        self.posed.extend(colored);
    }

    /// The bound entries' frames from the posed bones (car space).
    pub fn pose(&mut self, worlds: &[glam::Mat4]) {
        for (g, k, b) in self.posed.clone() {
            let Some(w) = worlds.get(b as usize) else { continue };
            let m = [w.x_axis.x, w.x_axis.y, w.x_axis.z, w.y_axis.x, w.y_axis.y, w.y_axis.z, w.z_axis.x, w.z_axis.y, w.z_axis.z, w.w_axis.x, w.w_axis.y, w.w_axis.z];
            let slot = match g {
                10 => self.cop.get_mut(k).map(|e| &mut e.0),
                11 => self.lflash.get_mut(k).map(|e| &mut e.0),
                12 => self.rflash.get_mut(k).map(|e| &mut e.0),
                _ => self.group(g).and_then(|v| v.get_mut(k)),
            };
            if let Some(e) = slot {
                *e = m;
            }
        }
    }

    /// FUN_0030EF58: each pattern tried for indices 0..n in order, a found tag appended to its group.
    pub fn new(tags: &[(String, [f32; 12])], k: Kits) -> CarLights {
        let find = |n: String| tags.iter().find(|(t, _)| *t == n).map(|(_, m)| *m);
        let mut fog = Vec::new();
        fog.extend((0..4).filter_map(|i| find(format!("glow_foglight{i}"))));
        fog.extend((0..4).filter_map(|i| find(format!("glow_frontfoglight{}_{i}", k.front))));
        fog.extend((0..4).filter_map(|i| find(format!("glow_brushguardfoglight{}_{i}", k.brush))));
        // The suffix of the tag's bone name (exported as a sibling key `<tag>_r` / `_w` / `_b`): 1 / 2 / 3, else 0.
        let suffix = |n: &str| {
            [("_r", 1u8), ("_w", 2), ("_b", 3)].iter().find(|(s, _)| tags.iter().any(|(t, _)| *t == format!("{n}{s}"))).map_or(0, |(_, k)| *k)
        };
        // The side lights' byte +0x88: 1 for `_r`, 2 for `_w`, else 0.
        let find_kind = |n: String| find(n.clone()).map(|m| (m, match suffix(&n) { 3 => 0, k => k }));
        let colored = |pattern: &dyn Fn(i32) -> String, n: i32| -> Vec<([f32; 12], Vec4)> {
            (0..n).filter_map(|i| { let t = pattern(i); find(t.clone()).map(|m| (m, COP_COLORS[suffix(&t) as usize])) }).collect()
        };
        let hibeam: Vec<[f32; 12]> = (0..4).filter_map(|i| find(format!("glow_hibeam{i}"))).collect();
        let mut sides = Vec::new();
        sides.extend((0..8).filter_map(|i| find_kind(format!("glow_side{i}"))));
        sides.extend((0..4).filter_map(|i| find_kind(format!("glow_frontside{}_{i}", k.front))));
        sides.extend((0..4).filter_map(|i| find_kind(format!("glow_rearside{}_{i}", k.rear))));
        let (side, side_kind) = sides.into_iter().unzip();
        let mut brake = Vec::new();
        brake.extend((0..4).filter_map(|i| find(format!("glow_brakelight{i}"))));
        brake.extend((0..4).filter_map(|i| find(format!("glow_swapbrakelight{}_{i}", k.tail))));
        let mut tail = Vec::new();
        tail.extend((0..4).filter_map(|i| find(format!("glow_taillight{i}"))));
        tail.extend((0..4).filter_map(|i| find(format!("glow_swaptaillight{}_{i}", k.tail))));
        let mut reverse = Vec::new();
        reverse.extend((0..4).filter_map(|i| find(format!("glow_reverse{i}"))));
        reverse.extend((0..4).filter_map(|i| find(format!("glow_swapreverse{}_{i}", k.tail))));
        CarLights {
            head: (0..8).filter_map(|i| find(format!("glow_headlight{i}"))).collect(),
            hibeam_l: hibeam.iter().filter(|m| m[9] < -0.1).copied().collect(),
            hibeam_r: hibeam.iter().filter(|m| 0.1 < m[9]).copied().collect(),
            hibeam,
            cop: colored(&|i| format!("glow_coplight{i}"), 8),
            lflash: colored(&|i| format!("glow_lflasher{i}"), 2),
            rflash: colored(&|i| format!("glow_rflasher{i}"), 2),
            fog,
            tail,
            brake,
            third: find("glow_thirdbrakelight".to_string()).into_iter().collect(),
            reverse,
            side,
            side_kind,
            ..Default::default()
        }
    }

    /// The glow records FUN_0030FE30 (the car draw, pass 4, before the reflections) emits, for a car without its cop
    /// lights on (+0x34 clear). `car`: the car's world matrix; `head_color`: lights +0xC0 ([`headlight_color`]);
    /// `local`: the local player's car (flag 0x20, and the player's sizes and alphas instead of the `…Opponent` ones).
    /// Groups, each only when its level is above 0.01:
    /// - headlights (FUN_002546B8, level fadeA) and high beams (the same emitter, colour +0x160 = white, level +0x144):
    ///   colours 0 and 1 = the light colour × `m_headLightColor` with alpha × the level, star `m_headLightStarSize`,
    ///   soft `m_headLightGlowSize` · 0.85, +0xA8 0.03;
    /// - fog lights (FUN_00254998, white × fadeA): star · 0.5, soft · 0.4, +0xA8 0.04;
    /// - tail (fadeA / 2, brake 0), brake (fadeA, fadeB) and third brake (0, fadeB) lights (FUN_00255068(a, b)):
    ///   colour 0 = lerp(`m_tailLightStarColor`, `m_brakeLightStarColor`, b), colour 1 = lerp(the glow colours, b), the
    ///   alphas lerped likewise (for other cars from the `…Opponent` alphas: colour 1 from +0x174 / +0x184, colour 0
    ///   from +0x170 / +0x180) × a, sizes lerped from the tail to the brake sizes; flags 2, 3 when colour 0's red is
    ///   above 0.004; the facing cut is `sm_fov`;
    /// - reverse lights (FUN_00254C80, the reverse level): grey 0.5 with alpha the level, sizes 0.35, flags 3;
    /// - side lights (FUN_00254E98, fadeA): the side colour by the light's byte with alpha × fadeA, sizes 0.25, flags
    ///   2, facing cut −0.5.
    /// The headlight-type emitters use the facing cut 0.4. All are directional (+0xA4) and use queue range 300.
    /// Returns (record, facing cut) pairs, unfaced.
    pub fn lamps(&self, car: glam::Mat4, head_color: Vec4, lamp: &LampTune, local: bool) -> Vec<(Record, f32)> {
        let mut out = Vec::new();
        let local_flag = if local { 0x20 } else { 0 };
        let rec = |m: &[f32; 12], c0: Vec4, c1: Vec4, star: f32, soft: f32, second: f32, flags: u8| {
            let pos = car.transform_point3(Vec3::new(m[9], m[10], m[11]));
            let z = car.transform_vector3(Vec3::new(m[6], m[7], m[8])).normalize_or_zero();
            Record {
                colors: [c0, c1, Vec4::ONE, Vec4::ONE],
                position: pos,
                star_size: star,
                soft_size: soft,
                intensity: 1.0,
                flags: flags | local_flag,
                second,
                z_row: z,
                directional: true,
                ..Default::default()
            }
        };
        let head = |c: Vec4, level: f32| (c * lamp.head_color).truncate().extend(c.w * level * lamp.head_color.w);
        if 0.01 < self.fade_a {
            let c = head(head_color, self.fade_a);
            for m in &self.head {
                out.push((rec(m, c, c, lamp.head_star, lamp.head_glow * 0.85, 0.03, 7), 0.4));
            }
        }
        if !self.cop_on {
            if 0.01 < self.fade_hi {
                let c = head(Vec4::ONE, self.fade_hi);
                for m in &self.hibeam {
                    out.push((rec(m, c, c, lamp.head_star, lamp.head_glow * 0.85, 0.03, 7), 0.4));
                }
            }
        } else {
            // The cop lights on: the high-beam halves in the headlight colour and the flashers in their own, each
            // side's alpha × its flash level (+0x38 left, +0x3C right), through the headlight emitter.
            for (beams, flashers, level) in [(&self.hibeam_l, &self.lflash, self.flash.0), (&self.hibeam_r, &self.rflash, self.flash.1)] {
                if level <= 0.01 {
                    continue;
                }
                let c = head(head_color, level);
                for m in beams {
                    out.push((rec(m, c, c, lamp.head_star, lamp.head_glow * 0.85, 0.03, 7), 0.4));
                }
                for (m, col) in flashers {
                    let c = head(*col, level);
                    out.push((rec(m, c, c, lamp.head_star, lamp.head_glow * 0.85, 0.03, 7), 0.4));
                }
            }
        }
        if 0.01 < self.fade_a {
            let c = head(Vec4::ONE, self.fade_a);
            for m in &self.fog {
                out.push((rec(m, c, c, lamp.head_star * 0.5, lamp.head_glow * 0.4, 0.04, 7), 0.4));
            }
        }
        let tail_brake = |a: f32, b: f32| {
            let lerp = |x: f32, y: f32| x + (y - x) * b;
            let lerp4 = |x: Vec4, y: Vec4| x + (y - x) * b;
            let star_rgb = lerp4(lamp.tail_star_color, lamp.brake_star_color);
            let glow_rgb = lerp4(lamp.tail_glow_color, lamp.brake_glow_color);
            let (glow_a, star_a) = if local {
                (lerp(lamp.tail_glow_color.w, lamp.brake_glow_color.w), lerp(lamp.tail_star_color.w, lamp.brake_star_color.w))
            } else {
                (lerp(lamp.opp_alpha[1], lamp.opp_alpha[3]), lerp(lamp.opp_alpha[0], lamp.opp_alpha[2]))
            };
            let (star, soft) = if local {
                (lerp(lamp.tail_star, lamp.brake_star), lerp(lamp.tail_glow, lamp.brake_glow))
            } else {
                (lerp(lamp.opp_tail_star, lamp.opp_brake_star), lerp(lamp.opp_tail_glow, lamp.opp_brake_glow))
            };
            let c0 = star_rgb.truncate().extend(star_a * a);
            let c1 = glow_rgb.truncate().extend(glow_a * a);
            let flags = if 0.004 < c0.x { 3 } else { 2 };
            (c0, c1, star, soft, flags)
        };
        for (lights, a, b, on) in [
            (&self.tail, self.fade_a * 0.5, 0.0, 0.01 < self.fade_a),
            (&self.brake, self.fade_a, self.fade_b, 0.01 < self.fade_a),
            (&self.third, 0.0, self.fade_b, 0.01 < self.fade_b),
        ] {
            if !on {
                continue;
            }
            let (c0, c1, star, soft, flags) = tail_brake(a, b);
            for m in lights {
                out.push((rec(m, c0, c1, star, soft, 0.02, flags), lamp.fov));
            }
        }
        if 0.01 < self.fade_rev {
            let c = Vec4::new(0.5, 0.5, 0.5, self.fade_rev);
            for m in &self.reverse {
                out.push((rec(m, c, c, 0.35, 0.35, 0.02, 3), lamp.fov));
            }
        }
        if 0.01 < self.fade_a {
            for (m, k) in self.side.iter().zip(&self.side_kind) {
                let c = SIDE_COLORS[*k as usize % 3];
                let c = c.truncate().extend(c.w * self.fade_a);
                out.push((rec(m, c, c, 0.25, 0.25, 0.02, 2), -0.5));
            }
        }
        // The beacons (FUN_00255458(1.0, 0, 0, 0, manager, bone, colour, 1, 0x27, 0xC0)): colours 0, 1 and 3 the light's,
        // sizes 1, directional, flags 0x27 (always with 0x20), the file's facing cut; spun about their y by `spin`.
        if self.cop_on {
            let (s, c) = self.spin.sin_cos();
            for (m, col) in &self.cop {
                let (x, z) = (Vec3::new(m[0], m[1], m[2]), Vec3::new(m[6], m[7], m[8]));
                let (x2, z2) = (x * c - z * s, x * s + z * c);
                let spun = [x2.x, x2.y, x2.z, m[3], m[4], m[5], z2.x, z2.y, z2.z, m[9], m[10], m[11]];
                let mut r = rec(&spun, *col, *col, 1.0, 1.0, 0.02, 7);
                r.colors[3] = *col;
                r.flags = 0x27;
                out.push((r, lamp.fov));
            }
        }
        out
    }

    /// FUN_0030FBD0(lights, on): +0x34 = `on` when the car has a cop group (+0x2F4, +0x3A0 or +0x3D0), else 0.
    pub fn set_cop(&mut self, on: bool) {
        self.cop_on = on && !(self.cop.is_empty() && self.lflash.is_empty() && self.rflash.is_empty());
    }

    /// FUN_0030FC08 (each frame, the car draw): with the cop lights on, t = clock·70 mod 18π, the left flash +0x38 =
    /// 1 − (cos t · 0.5 + 0.5) while t < 6π else 0, the right +0x3C the same at t + 9π; the beacons turn by dt·15
    /// (FUN_0023F0F8 on their pose matrices). Off: both levels 0. (+0x30, a light-bar counter stepped by dt·9 up to
    /// +0x400 + 1 for `glow_lightbar%d`, is read by no ported draw.) `clock`: DAT_0070E524.
    pub fn update_cop(&mut self, clock: f32, dt: f32) {
        if !self.cop_on {
            self.flash = (0.0, 0.0);
            return;
        }
        let period = 56.548668;
        let level = |t: f32| {
            let t = t - (t / period).trunc() * period;
            if t < 18.849537 { 1.0 - (t.cos() * 0.5 + 0.5) } else { 0.0 }
        };
        let t = clock * 70.0;
        let t = t - (t / period).trunc() * period;
        self.flash = (level(t), level(t + 28.274334));
        self.spin += dt * 15.0;
    }

    /// One frame: fadeA (+0x1C4) moves towards the lights flag +0x1C0 (`on`) by (flag − fadeA)·10.5·dt (0x2FCC8C). The
    /// flag is 1 from the constructor (0x2F66C8); the garage writes 0 every update while its shown car stands
    /// (0x3321BC) and 1 when the car drives out (FUN_00332090; customisation.md "Drive-out"). fadeB (FUN_002F82D8) rises by
    /// (1 − fadeB)·0.3 while braking (> 0.99 snaps to 1), else decays by fadeB·0.3 (< 0.01 snaps to 0).
    /// The reverse level +0x14C rises the same way while the transmission is in reverse (`reversing`, the vehicle's
    /// transmission +0x14 → gear +0x14 = 0, R) and the high-beam level +0x144 while HEADLIGHTS is held (+0x13E, FUN_002F7608).
    pub fn update(&mut self, on: bool, braking: bool, reversing: bool, hibeam: bool, dt: f32) {
        self.fade_a += (f32::from(u8::from(on)) - self.fade_a) * 10.5 * dt;
        let step = |f: &mut f32, on: bool| {
            if on {
                *f += (1.0 - *f) * 0.3;
                if 0.99 < *f {
                    *f = 1.0;
                }
            } else {
                *f -= *f * 0.3;
                if *f < 0.01 {
                    *f = 0.0;
                }
            }
        };
        step(&mut self.fade_b, braking);
        step(&mut self.fade_rev, reversing);
        step(&mut self.fade_hi, hibeam);
    }

    /// The car draw's pass 4 (FUN_002FD818 → FUN_00310BE8): the road reflections of four groups through
    /// FUN_00255CD8(a1, a2, car +0x108, 0, …, directional) (`road_reflection`), in this order: the headlights +0x90
    /// (lights +0xC0 = `head_color` with alpha × fadeA; 0.5 / 5), the fog lights +0x170 (white, alpha fadeA; 0.5 / 5),
    /// each when fadeA > 0.01; the brake lights +0x2B0 ((1, 0.1, 0.1), alpha (fadeA + fadeB) / 2, when that is above
    /// 0.01; 0.5 / 5); the side lights +0x1D0 ((0.8, 0.8, 0.2), alpha fadeA / 2, when fadeA > 0.01; 0.25 / 2.5).
    /// FUN_00255CD8 reads the first colour of its array for every light (all equal here). `car`: the car's world
    /// matrix (the pose matrices car +0xD0 → +8 are world matrices); `ground_y`: car +0x108, the ground frame's y
    /// (FUN_002F7F80: −10000 on a miss).
    pub fn reflections(&self, car: glam::Mat4, ground_y: f32, head_color: Vec4, v: &RoadView) -> Vec<crate::particles::Sprite> {
        let a = self.fade_a;
        let brake = (self.fade_a + self.fade_b) * 0.5;
        let groups: [(&Vec<[f32; 12]>, Vec4, bool, f32, f32); 4] = [
            (&self.head, head_color.truncate().extend(head_color.w * a), 0.01 < a, 0.5, 5.0),
            (&self.fog, Vec4::new(1.0, 1.0, 1.0, a), 0.01 < a, 0.5, 5.0),
            (&self.brake, Vec4::new(1.0, 0.1, 0.1, brake), 0.01 < brake, 0.5, 5.0),
            (&self.side, Vec4::new(0.8, 0.8, 0.2, a * 0.5), 0.01 < a, 0.25, 2.5),
        ];
        let mut out = Vec::new();
        for (lights, color, on, a1, a2) in groups {
            if !on {
                continue;
            }
            for m in lights {
                let pos = car.transform_point3(Vec3::new(m[9], m[10], m[11]));
                let z = car.transform_vector3(Vec3::new(m[6], m[7], m[8]));
                out.extend(road_reflection(v, a1, a2, ground_y, 0.0, pos, z, color, true));
            }
        }
        out
    }
}

/// What the road reflections read of the view and the city (FUN_00251AA8's flag-0x10 path): the glow manager's eye
/// (mcGlow +0xD4) and its z row's y (+0xCC), the facing cut mcGlow +0x2B0 (`sm_fov`), and the city manager's
/// (`m_roadShiniess` +0x148, `m_reflectionWidthMod` +0x160, `m_reflectionHeightMod` +0x164).
#[derive(Clone, Copy, Debug)]
pub struct RoadView {
    pub eye: Vec3,
    pub eye_z_y: f32,
    pub cut: f32,
    pub road: (f32, f32, f32),
}

/// FUN_00255CD8 / FUN_00255EE0 for one light, then FUN_002541B0 and FUN_00251AA8(mcGlow, record, 0x80, 1): the
/// record's colour 3 is `color` with alpha × (`m_roadShiniess` + (1 − `m_roadShiniess`) · `t`), +0x80 / +0x84 = `a1`
/// / `a2`, +0x88 = `ground_y`, z row `z_row`, intensity 1, +0xA4 = `directional`, +0xA5 = 1, flags 0x10. The facing
/// (`face`: a directional record turned away has intensity 0) moves the position 0.5 m towards the eye; a record
/// with intensity below 0.001 or whose +0x88 is above the eye's y adds nothing. The entry: x / z of the moved
/// position, y = +0x88 − s, half sizes (s, w) turned −π/2, w = `a1` · width mod, s = lerp(`a2` · height mod, w,
/// |z row y|), the colour's RGB and alpha × the intensity when directional. FUN_00251AA8's caps (its glow entries
/// full, 500 reflections a frame) are the caller's (`push_reflection`).
#[allow(clippy::too_many_arguments)]
pub fn road_reflection(v: &RoadView, a1: f32, a2: f32, ground_y: f32, t: f32, position: Vec3, z_row: Vec3, color: Vec4, directional: bool) -> Option<crate::particles::Sprite> {
    let mut r = Record { position, z_row, directional, intensity: 1.0, ..Default::default() };
    face(&mut r, v.eye, v.cut);
    if r.intensity < 0.001 || v.eye.y < ground_y {
        return None;
    }
    let alpha = color.w * (v.road.0 + (1.0 - v.road.0) * t) * if directional { r.intensity } else { 1.0 };
    let w = a1 * v.road.1;
    let h = a2 * v.road.2;
    let s = h + (w - h) * v.eye_z_y.abs();
    Some(crate::particles::Sprite {
        position: Vec3::new(r.position.x, ground_y - s, r.position.z),
        tile: 0,
        radius: glam::Vec2::new(s, w),
        angle: -std::f32::consts::FRAC_PI_2,
        color: color.truncate().extend(alpha),
    })
}

/// FUN_00251AA8's caps for a reflection: nothing when the view's glow entries are full (350 / buffers; `entries_full`,
/// tested before the reflection) or the frame's list (mcGlow +0x64) holds 500.
pub fn push_reflection(list: &mut Vec<crate::particles::Sprite>, entries_full: bool, s: Option<crate::particles::Sprite>) {
    if !entries_full && list.len() < 500 {
        list.extend(s);
    }
}

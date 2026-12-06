//! The glow-object system (glow.md "Glow record", R-15): a glow record is faced (FUN_002541B0), queued with its
//! distance-scaled sizes (FUN_00251AA8) and drawn by the manager's passes (FUN_00252520) with the frame's
//! `glowCondition` blend. Ported for the checkpoint markers' glow (FUN_00255458 from FUN_003CB6E8): the soft glow
//! (pass 1, `fx_hlight_glow`), the star (pass 2, `fx_starpattern`) and the far sprite (pass 5).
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

/// A glow record (FUN_00250770; glow.md "Glow record"), the fields the non-directional path reads.
#[derive(Clone, Copy, Debug)]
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

/// FUN_002541B0 for a non-directional record (+0xA4 clear): the position moves 0.5 m towards the eye; the intensity
/// and the distance stay.
pub fn face(r: &mut Record, eye: Vec3) {
    r.position += (eye - r.position).normalize_or_zero() * 0.5;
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
        intensity: r.intensity,
        fixed: r.fixed,
        flags: r.flags,
    };
    (far, Some(e))
}

/// The star axis angles DAT_00615B2C / DAT_00615B30 (static).
const STAR_ANGLES: [f32; 2] = [0.1, 0.648];

fn quad(c: Vec3, right: Vec3, up: Vec3, s: f32, color: [f32; 4], out: &mut Vec<DynTri>) {
    let (dx, dy) = (right * s, up * s);
    let p = [c - dx + dy, c + dx + dy, c - dx - dy, c + dx - dy];
    let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    out.push(DynTri { corners: [p[0], p[1], p[2]], uv: [uv[0], uv[1], uv[2]], colors: [color; 3] });
    out.push(DynTri { corners: [p[2], p[1], p[3]], uv: [uv[2], uv[1], uv[3]], colors: [color; 3] });
}

fn gs(c: Vec4) -> [f32; 4] {
    crate::markers::gs_half(c.truncate().extend(0.0), c.w.clamp(0.0, 1.0))
}

/// Pass 1 (flag 2): the soft glow, `fx_hlight_glow`, at the position raised by +0x360, size +0x344 × `softGlowScale`,
/// colour 1 × `softGlowMultiply` × intensity.
pub fn soft(entries: &[Entry], far: &[Far], cond: &Condition, right: Vec3, up: Vec3) -> Vec<DynTri> {
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| e.flags & 2 != 0) {
        let c = e.colors[1] * cond.soft_mul * e.intensity;
        quad(e.position + Vec3::Y * e.soft_raise, right, up, e.soft * cond.soft_scale, gs(c), &mut out);
    }
    // Pass 5: the far sprites, same texture.
    for f in far {
        quad(f.position, right, up, f.size, gs(f.color), &mut out);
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

#[cfg(test)]
mod tests {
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
        }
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
    fn frame_condition_averages_the_two_blends() {
        let m = Condition::default();
        let f = Condition { soft_scale: 3.0, ..Condition::default() };
        let c = Condition::frame(&m, &f, &m, 0.5, 0.0);
        // A = 2, B = 1 → 1.5.
        assert!((c.soft_scale - 1.5).abs() < 1e-6);
    }
}

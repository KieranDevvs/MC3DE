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
            l.update(true, 1.0 / 60.0);
        }
        let s = l.reflections(glam::Mat4::IDENTITY, 0.0, Vec3::new(0.0, 2.0, 8.0), 0.2, (0.6, 3.6, 0.48));
        let brake = s.iter().find(|x| (x.color.y - 0.1).abs() < 1e-6).expect("a brake streak");
        assert!(brake.position.y < 0.0 && (brake.angle + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        // The side light faces +z... its z row is +z, so from behind it faces away and is dropped.
        assert!(s.iter().all(|x| (x.color.x - 0.8).abs() > 1e-6));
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

/// The car-light groups FUN_00310BE8 draws (glow.md "Car light flares", FUN_0030EF58's tag patterns), as car-space
/// tag frames (x, y, z rows and position): the fog lights (white, fadeA), the brake lights (red, (fadeA + fadeB) / 2)
/// and the side lights ((0.8, 0.8, 0.2), fadeA / 2). The headlights (+0x90, colour lights +0xC0) are not drawn: that
/// colour's writer is not traced (GU-48 / R-15).
#[derive(Clone, Debug, Default)]
pub struct CarLights {
    pub fog: Vec<[f32; 12]>,
    pub brake: Vec<[f32; 12]>,
    pub side: Vec<[f32; 12]>,
    /// Car draw object +0x1C4 (towards the lights flag +0x1C0 = 1 at 10.5/s) and +0x148 (the brake level).
    pub fade_a: f32,
    pub fade_b: f32,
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
    /// FUN_0030EF58: each pattern tried for indices 0..n in order, a found tag appended to its group.
    pub fn new(tags: &[(String, [f32; 12])], k: Kits) -> CarLights {
        let find = |n: String| tags.iter().find(|(t, _)| *t == n).map(|(_, m)| *m);
        let mut fog = Vec::new();
        fog.extend((0..4).filter_map(|i| find(format!("glow_foglight{i}"))));
        fog.extend((0..4).filter_map(|i| find(format!("glow_frontfoglight{}_{i}", k.front))));
        fog.extend((0..4).filter_map(|i| find(format!("glow_brushguardfoglight{}_{i}", k.brush))));
        let mut side = Vec::new();
        side.extend((0..8).filter_map(|i| find(format!("glow_side{i}"))));
        side.extend((0..4).filter_map(|i| find(format!("glow_frontside{}_{i}", k.front))));
        side.extend((0..4).filter_map(|i| find(format!("glow_rearside{}_{i}", k.rear))));
        let mut brake = Vec::new();
        brake.extend((0..4).filter_map(|i| find(format!("glow_brakelight{i}"))));
        brake.extend((0..4).filter_map(|i| find(format!("glow_swapbrakelight{}_{i}", k.tail))));
        CarLights { fog, brake, side, fade_a: 0.0, fade_b: 0.0 }
    }

    /// One frame: fadeA moves towards 1 by (1 − fadeA)·10.5·dt (0x2FCC8C); fadeB (FUN_002F82D8) rises by
    /// (1 − fadeB)·0.3 while braking (≥ 0.99 snaps to 1), else decays by fadeB·0.3 (< 0.01 snaps to 0).
    pub fn update(&mut self, braking: bool, dt: f32) {
        self.fade_a += (1.0 - self.fade_a) * 10.5 * dt;
        if braking {
            self.fade_b += (1.0 - self.fade_b) * 0.3;
            if 0.99 <= self.fade_b {
                self.fade_b = 1.0;
            }
        } else {
            self.fade_b -= self.fade_b * 0.3;
            if self.fade_b < 0.01 {
                self.fade_b = 0.0;
            }
        }
    }

    /// The road reflections (FUN_00255CD8 → FUN_002541B0 → FUN_00251AA8 flag 0x10 → FUN_00253F48), as sprites for
    /// the drawer of VU program 4 (`exhaust::billboards`, texture `fxltglow_dry_weather`, additive). `car`: the
    /// car's world matrix; `ground_y`: car +0x108 (the ground frame's y); `eye` / `eye_z_y`: the camera position and
    /// its z row's y; `road`: (`m_roadShiniess`, `m_reflectionWidthMod`, `m_reflectionHeightMod`).
    pub fn reflections(&self, car: glam::Mat4, ground_y: f32, eye: Vec3, eye_z_y: f32, road: (f32, f32, f32)) -> Vec<crate::particles::Sprite> {
        let mut out = Vec::new();
        if eye.y < ground_y {
            return out;
        }
        let groups: [(&Vec<[f32; 12]>, Vec3, f32, f32, f32); 3] = [
            (&self.fog, Vec3::ONE, self.fade_a, 0.5, 5.0),
            (&self.brake, Vec3::new(1.0, 0.1, 0.1), (self.fade_a + self.fade_b) * 0.5, 0.5, 5.0),
            (&self.side, Vec3::new(0.8, 0.8, 0.2), self.fade_a * 0.5, 0.25, 2.5),
        ];
        for (lights, rgb, alpha, a1, a2) in groups {
            if alpha <= 0.01 {
                continue;
            }
            let w = a1 * road.1;
            let h = a2 * road.2;
            let s = h + (w - h) * eye_z_y.abs();
            for m in lights {
                let pos = car.transform_point3(Vec3::new(m[9], m[10], m[11]));
                let z = car.transform_vector3(Vec3::new(m[6], m[7], m[8])).normalize_or_zero();
                // FUN_002541B0 with +0xA4: facing = (−(unit(eye − pos)·z) − 0.4) / (1 − 0.4) (mcGlow +0x2B0 = 0.4).
                let facing = (-(eye - pos).normalize_or_zero().dot(z) - 0.4) / 0.6;
                if facing <= 0.0 {
                    continue;
                }
                let intensity = facing.min(1.0);
                let a = alpha * road.0 * intensity;
                out.push(crate::particles::Sprite {
                    position: Vec3::new(pos.x, ground_y - s, pos.z),
                    tile: 0,
                    radius: glam::Vec2::new(s, w),
                    angle: -std::f32::consts::FRAC_PI_2,
                    color: rgb.extend(a),
                });
            }
        }
        out
    }
}

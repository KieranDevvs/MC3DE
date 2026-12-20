//! The neon underglow (R-12, FUN_002FFD08; shadows.md "Neon"): four `fx_car_neon_glow` strips along the car's
//! sides and a `vp_shadow` quad under it, in the carcfg's neon colour.

use glam::{Mat3, Vec3, Vec4};
use mc3_assets::tune::Tune;
use mc3_render::DynTri;

/// The car's neon choice (written at 0x2C71E4 from the runtime customisation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neon {
    /// +0x1390..+0x139C.
    pub color: Vec4,
    /// +0x138C, the pulse rate.
    pub flash_rate: f32,
}

impl Neon {
    /// `NeonIdx` 0 → off; 255 (−1) → custom: the colour wheel at (`NeonCustomX`, `NeonCustomY`) with value 1 and
    /// alpha 1; otherwise entry `NeonIdx` of the `neoncolors` list (`decal.pck` root +0x90). `NeonFlashRate` is the
    /// pulse rate.
    pub fn from_carcfg(cfg: &Tune, list: &mc3_assets::vinyl::ColorList) -> Option<Neon> {
        let idx = cfg.f32("NeonIdx", 0.0) as i32;
        let flash_rate = cfg.f32("NeonFlashRate", 0.0);
        let color = match idx {
            0 => return None,
            255 | -1 => {
                let c = mc3_assets::vinyl::color_wheel(cfg.f32("NeonCustomX", 128.0), cfg.f32("NeonCustomY", 128.0), 1.0, false);
                Vec4::new(c[0], c[1], c[2], 1.0)
            }
            k => Vec4::from(list.colors.get(k as usize)?.0),
        };
        Some(Neon { color, flash_rate })
    }
}

/// A frame as the game keeps it: rows (x, y, z) and a position; points map as p·rows + pos.
#[derive(Clone, Copy, Debug)]
struct Frame {
    rows: [Vec3; 3],
    pos: Vec3,
}

impl Frame {
    fn point(&self, v: Vec3) -> Vec3 {
        self.rows[0] * v.x + self.rows[1] * v.y + self.rows[2] * v.z + self.pos
    }

    /// FUN_0023F2D0(a): z' = z·cos a + x·sin a, x' = x·cos a − z·sin a (about the local y axis; FUN_0041C478 gives
    /// (cos, sin)).
    fn turn(mut self, a: f32) -> Frame {
        let (s, c) = a.sin_cos();
        let (x, z) = (self.rows[0], self.rows[2]);
        self.rows[2] = z * c + x * s;
        self.rows[0] = x * c - z * s;
        self
    }
}

/// One frame's geometry: the side strips (`fx_car_neon_glow`) and the centre quad (`vp_shadow`).
pub struct Geometry {
    pub glow: Vec<DynTri>,
    pub centre: Vec<DynTri>,
}

fn gs(c: Vec3, a: f32) -> [f32; 4] {
    crate::markers::gs_half(c.extend(0.0), a)
}

/// The car draw object's ground frame (FUN_002F7F80, +0xE0 / +0x110): a ray from the car's position + 0.5 to − 3.0
/// (world probe DAT_00619EEC +0x18 vt+0x60). On a hit: up = the hit normal, x = up × the car's z row, z = x × up, at
/// the hit point + `lift` ([`ground_lift`]) in y, and p = the hit fraction along the ray; on a miss the frame is hidden
/// (y = −10000) and p = 1. Returns (rows, position, p).
pub fn ground_frame(car_rot: Mat3, hit: Option<(Vec3, Vec3, f32)>, lift: f32) -> Option<(Mat3, Vec3, f32)> {
    let (point, normal, t) = hit?;
    let x = normal.cross(car_rot.z_axis);
    let z = x.cross(normal);
    Some((Mat3::from_cols(x, normal, z), point + Vec3::new(0.0, lift, 0.0), t))
}

/// How far FUN_002F7F80 raises the ground frame: 0.05, but 0.0025 for a car (not a bike, FUN_002C31D8) in the garage
/// (DAT_00619B00 = 5).
pub fn ground_lift(garage: bool, bike: bool) -> f32 {
    if garage && !bike { 0.0025 } else { 0.05 }
}

/// FUN_002FFD08 mode 1's results: per side the frame as copied to +0xD0 + 0x30·k (turned and moved, before its x
/// row is scaled), the scaled frame and the side's fade; the centre frame; the colour +0x1D0 (RGB × the pulse) and the
/// alpha +0x1DC.
struct Layout {
    sides: [(Frame, Frame, f32); 4],
    centre: Frame,
    rgb: Vec3,
    alpha: f32,
}

/// FUN_002FFD08 mode 1 (see `geometry` for the inputs).
#[allow(clippy::too_many_arguments)]
fn layout(neon: &Neon, rot: Mat3, origin: Vec3, car_up: Vec3, p: f32, bmin: Vec3, bmax: Vec3, front: Vec3, rear: Vec3, time: f32) -> Layout {
    let rows = [rot.x_axis, rot.y_axis, rot.z_axis];
    let c = (bmin + bmax) * 0.5;
    let base = Frame { rows, pos: rows[0] * c.x + rows[2] * c.z + origin };
    let l = front.distance(rear);
    let (mx, mz) = (bmax.x, bmax.z);
    let fade = |side_y: f32| 1.0 - ((side_y - base.pos.y) * 0.5).clamp(0.0, 1.0);
    let scaled = |mut f: Frame, k: f32| {
        f.rows[0] *= k;
        f
    };
    // Sides 0 / 1: turned ±π/2, moved out along the new z by mx, x scaled by the wheelbase.
    let side = |a: f32| {
        let mut f = base.turn(a);
        f.pos += f.rows[2] * mx;
        (f, scaled(f, l), fade(f.pos.y))
    };
    // Side 2: moved along z by 0.9·mz, x scaled by 2·mx; side 3: z negated, moved by 0.95·mz.
    let mut f2 = base;
    f2.pos += f2.rows[2] * mz * 0.9;
    let mut f3 = base;
    f3.rows[2] = -f3.rows[2];
    f3.pos += f3.rows[2] * mz * 0.95;
    let sides = [side(std::f32::consts::FRAC_PI_2), side(-std::f32::consts::FRAC_PI_2), (f2, scaled(f2, mx * 2.0), fade(f2.pos.y)), (f3, scaled(f3, mx * 2.0), fade(f3.pos.y))];
    // The centre: x scaled by mx, z by mz.
    let mut centre = base;
    centre.rows[0] *= mx;
    centre.rows[2] *= mz;
    let pulse = if neon.flash_rate != 0.0 { (time * neon.flash_rate * std::f32::consts::PI * 2.0).sin() * 0.5 + 0.5 } else { 1.0 };
    let u = (rot.y_axis.dot(car_up) * 1.2).clamp(0.0, 1.0);
    Layout { sides, centre, rgb: neon.color.truncate() * pulse, alpha: ((1.0 - p) * 1.2 * u).clamp(0.0, 1.0) }
}

/// FUN_002FFD08 mode 1 then mode 0x10. `rot` / `origin`: the routine's matrix, the car draw object's ground frame
/// (`ground_frame`); `car_up`: the car body's up row; `p`: the frame's hit fraction (+0x110); `bmin` / `bmax`: the hull
/// bound's AABB (car-sim +0x08 / +0x14); `front` / `rear`: the left front and rear wheel hubs (+0xD8 / +0xDC → +0x34);
/// `time`: the game time. The draw alpha is clamp((1 − p)·1.2·clamp(1.2·(frame up · car up), 0, 1), 0, 1).
#[allow(clippy::too_many_arguments)]
pub fn geometry(neon: &Neon, rot: Mat3, origin: Vec3, car_up: Vec3, p: f32, bmin: Vec3, bmax: Vec3, front: Vec3, rear: Vec3, time: f32) -> Geometry {
    let lay = layout(neon, rot, origin, car_up, p, bmin, bmax, front, rear, time);
    let corners = [Vec3::new(-0.375, 0.0, -0.5), Vec3::new(0.375, 0.0, -0.5), Vec3::new(-0.5, 0.0, 0.25), Vec3::new(0.5, 0.0, 0.25)];
    let uv = [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]];
    let mut glow = Vec::new();
    for (_, f, k) in lay.sides {
        let col = gs(lay.rgb * k, lay.alpha);
        let p = corners.map(|v| f.point(v));
        glow.push(DynTri { corners: [p[0], p[1], p[2]], uv: [uv[0], uv[1], uv[2]], colors: [col; 3] });
        glow.push(DynTri { corners: [p[2], p[1], p[3]], uv: [uv[2], uv[1], uv[3]], colors: [col; 3] });
    }
    let strip = [(-1.0, -1.0, [0.0, 1.0]), (1.0, -1.0, [1.0, 1.0]), (-1.0, 0.0, [0.0, 0.0]), (1.0, 0.0, [1.0, 0.0]), (-1.0, 1.0, [0.0, 1.0]), (1.0, 1.0, [1.0, 1.0])];
    let col = gs(neon.color.truncate(), lay.alpha * 0.5);
    let pts: Vec<(Vec3, [f32; 2])> = strip.iter().map(|&(x, z, t)| (lay.centre.point(Vec3::new(x, 0.0, z)), t)).collect();
    let mut tris = Vec::new();
    for i in 0..4 {
        let (a, b, c) = if i % 2 == 0 { (pts[i], pts[i + 1], pts[i + 2]) } else { (pts[i + 1], pts[i], pts[i + 2]) };
        tris.push(DynTri { corners: [a.0, b.0, c.0], uv: [a.1, b.1, c.1], colors: [col; 3] });
    }
    Geometry { glow, centre: tris }
}

/// FUN_002FFD08 mode 4, run by the car draw's pass 4 after mode 1 (with the car's +0x304 → +5000 set, the neon on):
/// FUN_00255CD8(2, 8, car +0x108 (the ground frame's y, `origin.y`), 0, mcGlow, 4, +0xD0 (the four side frames as
/// mode 1 copied them, before their x rows are scaled), (colour +0x1D0's RGB × 0.75, alpha +0x1DC), 1): one
/// directional road reflection per side (`glow::road_reflection`), facing along the side's z row. The inputs are
/// `geometry`'s.
#[allow(clippy::too_many_arguments)]
pub fn reflections(neon: &Neon, rot: Mat3, origin: Vec3, car_up: Vec3, p: f32, bmin: Vec3, bmax: Vec3, front: Vec3, rear: Vec3, time: f32, v: &crate::glow::RoadView) -> Vec<crate::particles::Sprite> {
    let lay = layout(neon, rot, origin, car_up, p, bmin, bmax, front, rear, time);
    let color = (lay.rgb * 0.75).extend(lay.alpha);
    lay.sides.iter().filter_map(|(f, _, _)| crate::glow::road_reflection(v, 2.0, 8.0, origin.y, 0.0, f.pos, f.rows[2], color, true)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neon_choice_and_layout() {
        let list = mc3_assets::vinyl::ColorList { name: "neoncolors".into(), colors: vec![([0.0; 4], "none".into()), ([1.0, 0.0, 0.0, 1.0], "red".into())] };
        assert_eq!(Neon::from_carcfg(&Tune::parse("type: a\nc {\n NeonIdx 0\n}\n"), &list), None);
        let n = Neon::from_carcfg(&Tune::parse("type: a\nc {\n NeonIdx 1\n NeonFlashRate 0\n}\n"), &list).unwrap();
        assert_eq!(n.color, Vec4::new(1.0, 0.0, 0.0, 1.0));
        let g = geometry(&n, Mat3::IDENTITY, Vec3::ZERO, Vec3::Y, 0.0, Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 1.0, 2.0), Vec3::new(-1.0, 0.3, -1.4), Vec3::new(-1.0, 0.3, 1.4), 0.0);
        assert_eq!((g.glow.len(), g.centre.len()), (8, 4));
        // Side 0 (turned +π/2) sits on the +x side, 1 m out.
        let xs: Vec<f32> = g.glow[0].corners.iter().map(|p| p.x).collect();
        assert!(xs.iter().all(|&x| (0.4..1.6).contains(&x)), "{xs:?}");
    }

    #[test]
    fn neon_reflections_hang_from_the_four_unscaled_sides() {
        let list = mc3_assets::vinyl::ColorList { name: "neoncolors".into(), colors: vec![([0.0; 4], "none".into()), ([0.0, 0.4, 1.0, 1.0], "blue".into())] };
        let n = Neon::from_carcfg(&Tune::parse("type: a\nc {\n NeonIdx 1\n}\n"), &list).unwrap();
        // Ground frame at y 0.05 (hit fraction 0.25: alpha (0.75 · 1.2) = 0.9); the eye high above the car looking
        // straight down (z row y −1: s = w = 2 · 3.6), every side facing it no worse than sideways.
        let v = crate::glow::RoadView { eye: Vec3::new(0.0, 30.0, 0.0), eye_z_y: -1.0, cut: -1.0, road: (0.5, 3.6, 0.48) };
        let (bmin, bmax) = (Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 1.0, 2.0));
        let r = reflections(&n, Mat3::IDENTITY, Vec3::new(0.0, 0.05, 0.0), Vec3::Y, 0.25, bmin, bmax, Vec3::new(-1.0, 0.3, -1.4), Vec3::new(-1.0, 0.3, 1.4), 0.0, &v);
        assert_eq!(r.len(), 4);
        for s in &r {
            assert_eq!(s.radius, glam::Vec2::new(7.2, 7.2));
            assert!((s.position.y - (0.05 - 7.2)).abs() < 1e-5);
            assert!((s.color.truncate() - Vec3::new(0.0, 0.3, 0.75)).length() < 1e-6);
        }
        // Sides 0 / 1 sit 1 m out along ±x (their copies are not scaled by the wheelbase); side 2 0.9 · 2 m along z.
        let xs: Vec<f32> = r.iter().map(|s| s.position.x).collect();
        assert!((xs[0].abs() - 1.0).abs() < 0.05 && (xs[1].abs() - 1.0).abs() < 0.05 && xs[0] * xs[1] < 0.0, "{xs:?}");
        assert!((r[2].position.z.abs() - 1.8).abs() < 0.05);
    }
}

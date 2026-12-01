//! Road reflectors (F-44): studs along the reflector rails, drawn each frame near the camera with a brightness
//! that depends on how directly they face the camera (FUN_001DBD08 → FUN_001DB4A8). See
//! docs/formats/reflectors.md.

use glam::{Mat4, Vec3, Vec4};
use mc3_assets::reflector::Reflectors;

/// Manager defaults (constructor FUN_001DA940); no tune overrides them.
const WHITE: [f32; 4] = [0.42, 0.42, 0.42, 1.0]; // +0x40
const YELLOW: [f32; 4] = [0.42, 0.172, 0.053, 1.0]; // +0x50
const STUD_RANGE: f32 = 200.0; // +0x78
const BASE_SCALE: f32 = 0.14; // +0x84
const MAX_BRIGHTNESS: f32 = 4.0; // +0x90
const SCALE_NEAR: f32 = 0.016; // +0x94
const SCALE_FAR: f32 = 0.006; // +0x98
/// Rails whose squared centre distance minus squared half-length is beyond this are skipped.
const RAIL_RANGE_SQ: f32 = 40000.0;
/// One stud per this many metres of rail.
const SPACING: f32 = 20.0;
/// Bounding radius of a stud for the frustum test.
const STUD_RADIUS: f32 = 0.3;

pub struct ReflectorField {
    pub data: Reflectors,
    /// Studs drawn at most (one slot per stud in the city).
    pub capacity: usize,
}

/// Per-frame inputs.
pub struct View {
    pub camera: Vec3,
    pub view_proj: Mat4,
    /// tan(fov / 2) of the camera (manager +0x80).
    pub tan_half_fov: f32,
    /// The city variant's `mAmbientLight` (parFileIO +0xA0, read through the city manager DAT_00615B40 + 0xE0).
    pub ambient: Vec3,
}

/// Studs a rail carries: one per 20 m of its straight length.
fn stud_count(half_length: f32) -> usize {
    ((half_length + half_length) / SPACING) as usize
}

fn sphere_visible(planes: &[Vec4; 6], p: Vec3, r: f32) -> bool {
    planes.iter().all(|pl| pl.truncate().dot(p) + pl.w >= -r * pl.truncate().length())
}

fn frustum_planes(m: Mat4) -> [Vec4; 6] {
    let r = |i: usize| m.row(i);
    [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1), r(2), r(3) - r(2)]
}

impl ReflectorField {
    pub fn new(data: Reflectors) -> ReflectorField {
        let capacity = data.rails.iter().map(|r| stud_count(r.half_length)).sum();
        ReflectorField { data, capacity }
    }

    /// Stud transforms and colours (PS2 colour scale, 1 = neutral) for this frame; unused slots get a zero matrix.
    pub fn studs(&self, view: &View) -> (Vec<Mat4>, Vec<[f32; 4]>) {
        let mut mats = Vec::with_capacity(self.capacity);
        let mut cols = Vec::with_capacity(self.capacity);
        let planes = frustum_planes(view.view_proj);
        // +0x8C: the minimum brightness, 1.5 × the ambient light's mean, clamped to 0..1.
        let min_bright = ((view.ambient.x + view.ambient.y + view.ambient.z) * 0.33333 * 1.5).clamp(0.0, 1.0);
        let nodes = &self.data.nodes;
        for rail in &self.data.rails {
            let d = view.camera - rail.centre;
            if d.length_squared() - rail.half_length * rail.half_length >= RAIL_RANGE_SQ
                || !sphere_visible(&planes, rail.centre, rail.half_length)
            {
                continue;
            }
            let len = rail.half_length + rail.half_length;
            let (a, b) = (nodes[rail.start as usize], nodes[rail.end as usize]);
            let n = a.normal;
            let color = if rail.white { WHITE } else { YELLOW };
            // Hermite coefficients with the node normals × length as tangents (FUN_001DB370).
            let (t0, t1) = (a.normal * len, b.normal * len);
            let ca = (a.position + a.position - (b.position + b.position)) + t0 + t1;
            let cb = (a.position * -3.0 + b.position * 3.0 - (t0 + t0)) - t1;
            let count = stud_count(rail.half_length);
            for i in 0..count {
                let t = i as f32 / count as f32;
                let p = if rail.curved { t * (t * (t * ca + cb) + t0) + a.position } else { a.position + (b.position - a.position) * t };
                let dist = p.distance(view.camera);
                if dist >= STUD_RANGE || !sphere_visible(&planes, p, STUD_RADIUS) {
                    continue;
                }
                let to = (p - view.camera).try_normalize().unwrap_or(Vec3::ZERO);
                let facing = to.dot(n).max(0.0);
                let bright = min_bright + (MAX_BRIGHTNESS - min_bright) * facing;
                let fade = (dist / STUD_RANGE).clamp(0.0, 1.0);
                let far = (dist / (STUD_RANGE + STUD_RANGE)).clamp(0.0, 1.0);
                // Colour register bytes: rgb 0..255 (128 = 1), alpha 0..128.
                let byte = |c: f32| ((c * bright).clamp(0.0, 1.0) * 255.0) as i32 as f32 / 128.0;
                let alpha = ((((color[3] * (1.0 - fade)) * 255.0) as i32 + 1) >> 1) as f32 / 128.0;
                let scale = BASE_SCALE + dist * view.tan_half_fov * (SCALE_NEAR + (SCALE_FAR - SCALE_NEAR) * far);
                // Rows x = (n.z, 0, -n.x), y = up, z = n, all scaled (FUN_002408F8).
                let m = Mat4::from_cols(
                    (Vec3::new(n.z, 0.0, -n.x) * scale).extend(0.0),
                    (Vec3::Y * scale).extend(0.0),
                    (n * scale).extend(0.0),
                    p.extend(1.0),
                );
                mats.push(m);
                cols.push([byte(color[0]), byte(color[1]), byte(color[2]), alpha]);
            }
        }
        mats.resize(self.capacity, Mat4::ZERO);
        cols.resize(self.capacity, [0.0; 4]);
        (mats, cols)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> ReflectorField {
        let text = "Nodes 2 { Node 0 { Position 0 0 0 Normal 0 0 1 } Node 1 { Position 0 0 100 Normal 0 0 1 } }\nRails 1 { Rail 0 { PedRail 0 Color white NoTraffic 0 LaneWidth 4 SpeedLimit 0 Road r StartNode 0 EndNode 1 } }";
        ReflectorField::new(Reflectors::parse(text).unwrap())
    }

    #[test]
    fn places_one_stud_per_twenty_metres_and_fades_with_distance() {
        let f = field();
        assert_eq!(f.capacity, 5);
        let cam = Vec3::new(0.0, 1.0, -10.0);
        let view_proj = crate::camera::perspective_rh(60f32.to_radians(), 1.0, 0.5, 2000.0) * crate::camera::look_to_rh(cam, Vec3::Z, Vec3::Y);
        let (m, c) = f.studs(&View { camera: cam, view_proj, tan_half_fov: 30f32.to_radians().tan(), ambient: Vec3::splat(0.2) });
        assert_eq!(m.len(), 5);
        // Studs at z = 0, 20, 40, 60, 80, all ahead of the camera and within 200 m.
        assert!((m[1].w_axis.truncate() - Vec3::new(0.0, 0.0, 20.0)).length() < 1e-4);
        assert!(c[0][3] > c[4][3], "nearer studs are more opaque");
        // Facing the camera almost head-on: near full brightness (0.42 × ~4 clamps to 1 → 255/128).
        assert!((c[4][0] - 255.0 / 128.0).abs() < 1e-3);
    }
}

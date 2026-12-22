//! The player's headlight cone (glow.md "Headlight cone", GU-193): the car's pass 0x80 (FUN_002FD818) hands the cone on
//! the car's `headlight_cone` bone to the renderer FUN_001D8698, here `mc3_render::headlight`.

use glam::{Mat4, Vec3};
use mc3_assets::Scene;
use mc3_render::headlight::HeadlightCone;

/// The car's cone record (vehicle model object +0x3864; the same in all 94 packs, CarTests.cs).
const OFFSET: Vec3 = Vec3::new(0.0, 0.149996, 1.259996);
const Y_SCALE: f32 = 1.0;
const HI_BEAM_Y_SCALE: f32 = 1.007972;
const SHARPNESS: f32 = 0.909981;
const FALLOFF: f32 = 1.049986;
const AIM: f32 = -0.239991;
const HI_BEAM_AIM: f32 = 0.199984;
const INTENSITY: i32 = 11;
/// DAT_006146F4: the layers at priority 0.
const LAYERS: i32 = 8;
/// Car +0x298: above this many mph the cone has the four coarser layers of priority 1.
const FAST_MPH: f32 = 60.0;

/// What the car's draw knows of the cone.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    /// The `headlight_cone` bone in the world.
    pub bone: Mat4,
    /// Car +0x13C = 0: the POV view (or a shot on the car).
    pub inside: bool,
    /// The car's speed +0xB0 in m/s.
    pub speed: f32,
    /// HEADLIGHTS held (+0x148, FUN_002F7608).
    pub high_beam: bool,
    /// DAT_00614700: `m_hasXenonHeadlights`.
    pub xenon: bool,
}

/// `fx/fx_headlight_cone_car`: its two elliptical cones along −z, each triangle wound counter-clockwise from outside.
pub struct Cone {
    triangles: Vec<[Vec3; 3]>,
}

impl Cone {
    pub fn new(scene: &Scene) -> Cone {
        let mut triangles = Vec::new();
        for i in &scene.instances {
            for p in &scene.meshes[i.mesh].primitives {
                let v: Vec<Vec3> = p.vertices.iter().map(|v| i.transform.transform_point3(Vec3::from(v.position))).collect();
                // Each cone is convex: the mean of its vertices lies inside.
                let middle = v.iter().sum::<Vec3>() / v.len().max(1) as f32;
                triangles.extend(p.indices.chunks_exact(3).map(|t| outward([v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]], middle)));
            }
        }
        Cone { triangles }
    }

    /// FUN_002FD818's hand-over and FUN_001D8698's layers.
    pub fn draw(&self, i: &Inputs) -> HeadlightCone {
        let fast = !i.inside && FAST_MPH < i.speed * 2.2369;
        // Priority 0 or 1 (2 is never passed): the layer count, the falloff's stretch and the green all follow it.
        let (layers, stretch, intensity) = if fast { (LAYERS / 2, 1.0 + 2.0 * (FALLOFF - 1.0), INTENSITY as f32 * 1.7) } else { (LAYERS, FALLOFF, INTENSITY as f32) };
        let layers = layer_matrices(i, layers, stretch).into_iter().map(|m| self.triangles.iter().map(|t| t.map(|p| m.transform_point3(p))).collect()).collect();
        HeadlightCone {
            layers,
            intensity: intensity as u8,
            // DAT_0069E378 / DAT_0069E388.
            color: if i.xenon { [0.8, 0.8, 1.0] } else { [1.0, 0.9, 0.6] },
        }
    }
}

fn outward(t: [Vec3; 3], middle: Vec3) -> [Vec3; 3] {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    if n.dot(t[0] - middle) < 0.0 { [t[0], t[2], t[1]] } else { t }
}

/// The world matrix of each layer: the aim about x, the beam's scale, then per layer the narrowing across and the
/// stretch along the beam once more, on the bone moved by the record's offset (FUN_001D7888).
fn layer_matrices(i: &Inputs, layers: i32, stretch: f32) -> Vec<Mat4> {
    let mut base = i.bone;
    if i.inside {
        base.w_axis -= i.bone.z_axis * 1.5;
    }
    base.w_axis = base.transform_point3(OFFSET).extend(1.0);
    let (aim, scale) = if i.high_beam { (AIM + HI_BEAM_AIM, Vec3::new(2.0, Y_SCALE + HI_BEAM_Y_SCALE, 2.0)) } else { (AIM, Vec3::new(1.0, Y_SCALE, 1.0)) };
    let step = Vec3::new(SHARPNESS, SHARPNESS, stretch);
    let mut s = scale;
    (0..layers)
        .map(|_| {
            s *= step;
            base * Mat4::from_scale(s) * Mat4::from_rotation_x(aim)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> Inputs {
        Inputs { bone: Mat4::IDENTITY, inside: false, speed: 0.0, high_beam: false, xenon: false }
    }

    fn cone() -> Cone {
        // A four-sided cone along −z, wound both ways.
        let rim = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| Vec3::new(x, y, -4.0));
        let middle = Vec3::new(0.0, 0.0, -3.0);
        Cone { triangles: (0..4).map(|k| outward([Vec3::ZERO, rim[k], rim[(k + 1) % 4]], middle)).chain((0..4).map(|k| outward([Vec3::ZERO, rim[(k + 1) % 4], rim[k]], middle))).collect() }
    }

    #[test]
    fn faces_point_outward() {
        for t in cone().triangles {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            assert!(0.0 < n.dot((t[0] + t[1] + t[2]) / 3.0 - Vec3::new(0.0, 0.0, -3.0)), "{t:?}");
        }
    }

    #[test]
    fn layers_narrow_and_reach_further() {
        let m = layer_matrices(&inputs(), LAYERS, FALLOFF);
        assert_eq!(m.len(), 8);
        // Every layer starts at the record's offset; the beam points down (the aim −0.24) and ahead.
        for m in &m {
            assert!((m.w_axis.truncate() - OFFSET).length() < 1e-6);
        }
        let end = |m: &Mat4| m.transform_vector3(Vec3::NEG_Z);
        assert!(end(&m[0]).y < 0.0 && end(&m[0]).z < 0.0);
        assert!((end(&m[7]).z / end(&m[0]).z - FALLOFF.powi(7)).abs() < 1e-4);
        assert!((m[7].x_axis.x - SHARPNESS.powi(8)).abs() < 1e-6);
    }

    #[test]
    fn a_fast_car_halves_the_layers_but_not_in_the_pov_view() {
        let c = cone();
        let fast = Inputs { speed: 30.0, ..inputs() };
        let d = c.draw(&fast);
        assert_eq!((d.layers.len(), d.intensity), (4, 18));
        assert_eq!((c.draw(&inputs()).layers.len(), c.draw(&inputs()).intensity), (8, 11));
        // 60 mph is 26.82 m/s.
        assert_eq!(c.draw(&Inputs { speed: 26.8, ..inputs() }).layers.len(), 8);
        let pov = Inputs { inside: true, ..fast };
        assert_eq!(c.draw(&pov).layers.len(), 8);
        // The POV view's cone starts 1.5 further ahead.
        let at = layer_matrices(&pov, 8, FALLOFF)[0].w_axis.truncate();
        assert!((at - OFFSET - Vec3::new(0.0, 0.0, -1.5)).length() < 1e-6);
    }

    #[test]
    fn the_high_beam_is_twice_the_size_and_almost_level() {
        let m = layer_matrices(&Inputs { high_beam: true, ..inputs() }, 1, 1.0)[0];
        assert!((m.x_axis.x - 2.0 * SHARPNESS).abs() < 1e-6);
        let ahead = m.transform_vector3(Vec3::NEG_Z);
        assert!((ahead.z + 2.0 * (AIM + HI_BEAM_AIM).cos()).abs() < 1e-5 && ahead.y.abs() < 0.08);
    }
}

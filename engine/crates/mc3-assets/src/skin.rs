//! Skinned characters (riders, pedestrians, the race starters): the skeleton and per-vertex bone weights of a glTF
//! written by `RiderGltf` (`mc3de riders` / `mc3de peds`), posed from ANI1 / pack-clip channels and skinned on the
//! CPU.
//!
//! Posing follows FUN_00458C88's fast path for skeletons whose every bone has three rotations (anim.md, the C#
//! `PackClip.Pose`): channels 0..2 are the root position, then each bone's Euler angles in skeleton order; a bone's
//! local rotation is FUN_00240040's, its translation the bone offset (the root's: channels 0..2), and
//! model = parent · local (column vectors). The exported rest pose has zero rotations, so the inverse bind matrices
//! undo the offset chain alone.

#[cfg(test)]
use crate::fs::OnDisk as _;
use anyhow::{bail, Context, Result};
use glam::{Mat3, Mat4, Vec3};
use std::path::Path;

use crate::Vertex;

#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    /// Index of the parent joint, or -1 for the root.
    pub parent: i32,
    /// The bone offset from its parent (the root's: its rest position).
    pub offset: Vec3,
    pub inverse_bind: Mat4,
}

/// Four bone indices and weights per vertex, for each primitive of each mesh (indexed like `Scene::meshes`).
#[derive(Clone, Debug, Default)]
pub struct Skin {
    pub joints: Vec<Joint>,
    pub weights: Vec<Vec<Vec<([u16; 4], [f32; 4])>>>,
    /// Each joint's mirror partner (bone record +0x3C, −1 none; the root's `extras.mc3.mirror`, riders only).
    pub mirror: Vec<i32>,
}

impl Skin {
    /// Reads the file's first skin; joints must come before their children (as `RiderGltf` writes them).
    pub fn load(path: impl AsRef<Path>) -> Result<Skin> {
        let path = path.as_ref();
        let (doc, buffers, _) = crate::import_glb(path).with_context(|| format!("loading {}", path.display()))?;
        let skin = doc.skins().next().context("no skin")?;
        let nodes: Vec<usize> = skin.joints().map(|n| n.index()).collect();
        let mut parent_of = vec![-1i32; doc.nodes().count()];
        for n in doc.nodes() {
            for c in n.children() {
                parent_of[c.index()] = n.index() as i32;
            }
        }
        let inverse: Vec<Mat4> = skin
            .reader(|b| Some(&buffers[b.index()]))
            .read_inverse_bind_matrices()
            .map(|r| r.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_else(|| vec![Mat4::IDENTITY; nodes.len()]);
        let mut joints = Vec::with_capacity(nodes.len());
        for (i, node) in skin.joints().enumerate() {
            let p = parent_of[node.index()];
            let parent = if p < 0 { -1 } else { nodes.iter().position(|&n| n as i32 == p).map_or(-1, |j| j as i32) };
            if parent >= i as i32 {
                bail!("joint {i} comes before its parent {parent}");
            }
            let (t, _, _) = node.transform().decomposed();
            joints.push(Joint { name: node.name().unwrap_or_default().to_owned(), parent, offset: Vec3::from(t), inverse_bind: inverse[i] });
        }
        let weights = doc
            .meshes()
            .map(|mesh| {
                mesh.primitives()
                    .map(|prim| {
                        let r = prim.reader(|b| Some(&buffers[b.index()]));
                        match (r.read_joints(0), r.read_weights(0)) {
                            (Some(j), Some(w)) => j.into_u16().zip(w.into_f32()).collect(),
                            _ => Vec::new(),
                        }
                    })
                    .collect()
            })
            .collect();
        let mirror = doc
            .as_json()
            .extras
            .as_ref()
            .and_then(|e| serde_json::from_str::<serde_json::Value>(e.get()).ok())
            .and_then(|v| v["mc3"]["mirror"].as_array().map(|a| a.iter().map(|m| m.as_i64().unwrap_or(-1) as i32).collect()))
            .unwrap_or_default();
        Ok(Skin { joints, weights, mirror })
    }

    /// Model-space bone matrices for one frame of channels (3 root translations + 3 Euler angles per bone).
    pub fn pose(&self, channels: &[f32]) -> Result<Vec<Mat4>> {
        if channels.len() < 3 + 3 * self.joints.len() {
            bail!("{} channels for {} bones", channels.len(), self.joints.len());
        }
        let rots: Vec<Mat3> = (0..self.joints.len()).map(|i| euler(Vec3::new(channels[3 + 3 * i], channels[4 + 3 * i], channels[5 + 3 * i]))).collect();
        self.pose_rotations(Vec3::new(channels[0], channels[1], channels[2]), &rots)
    }

    /// `pose` from the root's position and each bone's local rotation already built (the pedestrians' FUN_005B6E90).
    pub fn pose_rotations(&self, root: Vec3, rots: &[Mat3]) -> Result<Vec<Mat4>> {
        if rots.len() < self.joints.len() {
            bail!("{} rotations for {} bones", rots.len(), self.joints.len());
        }
        let mut model: Vec<Mat4> = Vec::with_capacity(self.joints.len());
        for (i, j) in self.joints.iter().enumerate() {
            let rot = rots[i];
            let t = if i == 0 { root } else { j.offset };
            let local = Mat4::from_cols(rot.x_axis.extend(0.0), rot.y_axis.extend(0.0), rot.z_axis.extend(0.0), t.extend(1.0));
            model.push(if j.parent < 0 { local } else { model[j.parent as usize] * local });
        }
        Ok(model)
    }

    /// The rest pose's channels: the root at its offset, every rotation zero.
    pub fn rest_channels(&self) -> Vec<f32> {
        let mut c = vec![0.0; 3 + 3 * self.joints.len()];
        if let Some(root) = self.joints.first() {
            c[..3].copy_from_slice(&root.offset.to_array());
        }
        c
    }

    /// Linear-blend skinning of one primitive's vertices by a pose (positions and normals; the rest is copied).
    pub fn skin(&self, mesh: usize, primitive: usize, vertices: &[Vertex], pose: &[Mat4]) -> Vec<Vertex> {
        let w = &self.weights[mesh][primitive];
        let skinning: Vec<Mat4> = pose.iter().zip(&self.joints).map(|(m, j)| *m * j.inverse_bind).collect();
        vertices
            .iter()
            .zip(w)
            .map(|(v, (ji, wi))| {
                let mut m = Mat4::ZERO;
                for k in 0..4 {
                    if wi[k] != 0.0 {
                        m += skinning[ji[k] as usize] * wi[k];
                    }
                }
                let p = m.transform_point3(Vec3::from(v.position));
                let n = m.transform_vector3(Vec3::from(v.normal)).normalize_or_zero();
                Vertex { position: p.to_array(), normal: n.to_array(), ..*v }
            })
            .collect()
    }

    /// `skin`, with each vertex's colour rgb set to `light(n)` for the normal turned by its first bone alone (VU program
    /// 1's skinned entry, MSCAL 8: the normal goes through the bone of +86.w, the position through all three; vu1.md
    /// "Program 1"), normalised, in model space.
    pub fn skin_lit(&self, mesh: usize, primitive: usize, vertices: &[Vertex], pose: &[Mat4], light: impl Fn(Vec3) -> Vec3) -> Vec<Vertex> {
        let w = &self.weights[mesh][primitive];
        let skinning: Vec<Mat4> = pose.iter().zip(&self.joints).map(|(m, j)| *m * j.inverse_bind).collect();
        self.skin(mesh, primitive, vertices, pose)
            .into_iter()
            .zip(vertices.iter().zip(w))
            .map(|(mut out, (v, (ji, _)))| {
                let n = skinning.get(ji[0] as usize).map_or(Vec3::from(v.normal), |m| m.transform_vector3(Vec3::from(v.normal))).normalize_or_zero();
                let c = light(n);
                out.color = [c.x, c.y, c.z, out.color[3]];
                out
            })
            .collect()
    }
}

/// FUN_00240040's rotation from Euler angles e as a column-vector matrix: its rows (the row-vector form, `PackClip`'s
/// `EulerMatrix`) are this matrix's columns.
pub fn euler(e: Vec3) -> Mat3 {
    let (sx, cx) = e.x.sin_cos();
    let (sy, cy) = e.y.sin_cos();
    let (sz, cz) = e.z.sin_cos();
    Mat3::from_cols(
        Vec3::new(cy * cz, cy * sz, -sy),
        Vec3::new(sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy),
        Vec3::new(cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scene;

    fn out() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out")
    }

    #[test]
    fn skin_lit_turns_the_normal_by_the_first_bone_only() {
        // Two joints: joint 1 posed a quarter turn about z. A vertex weighted 0.25 / 0.75 to joints 0 / 1 keeps its
        // normal by joint 0 for the light (program 1's MSCAL 8 entry), whatever the blend does to the position.
        let joint = |parent| Joint { name: String::new(), parent, offset: Vec3::ZERO, inverse_bind: Mat4::IDENTITY };
        let skin = Skin { joints: vec![joint(-1), joint(0)], weights: vec![vec![vec![([0, 1, 0, 0], [0.25, 0.75, 0.0, 0.0])]]], mirror: Vec::new() };
        let pose = [Mat4::IDENTITY, Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)];
        let v = Vertex { position: [1.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0], color: [1.0, 1.0, 1.0, 0.5], uv0: [0.0; 2], uv1: [0.0; 2], dent: [0.0; 4] };
        let out = skin.skin_lit(0, 0, &[v], &pose, |n| n);
        assert_eq!(out[0].color, [1.0, 0.0, 0.0, 0.5]);
        assert_eq!(out[0].position, skin.skin(0, 0, &[v], &pose)[0].position);
    }

    #[test]
    fn euler_matches_the_row_form() {
        // A row vector times the row matrix equals the column matrix times the column vector.
        let e = Vec3::new(0.3, -0.7, 1.1);
        let m = euler(e);
        let p = Vec3::new(1.0, 2.0, 3.0);
        let rows = [m.x_axis, m.y_axis, m.z_axis];
        let row_form = rows[0] * p.x + rows[1] * p.y + rows[2] * p.z;
        assert!((m * p - row_form).length() < 1e-6);
        assert!((m.determinant() - 1.0).abs() < 1e-5);
    }

    /// The exported pedestrians: the rest channels skin every vertex back onto its bind position, and a walk frame
    /// (`tune/ped/sd/mped01.cal`'s `walk`, SDmped01_walk01) keeps the body a person's size.
    #[test]
    fn pedestrian_rest_pose_is_the_bind_pose_and_a_walk_frame_stays_whole() {
        let glb = out().join("engine/peds/sd_mped01_lod0.glb");
        let clip = out().join("assets/ped/anim/sdmped01_walk01.anim");
        if !glb.on_disk() || !clip.on_disk() {
            return;
        }
        let scene = Scene::load(&glb).unwrap();
        let skin = Skin::load(&glb).unwrap();
        assert_eq!(skin.joints.len(), 22);
        assert_eq!(skin.joints[0].parent, -1);
        assert_eq!(skin.joints[4].name, "head");
        let rest = skin.pose(&skin.rest_channels()).unwrap();
        let mut checked = 0;
        for (mi, mesh) in scene.meshes.iter().enumerate() {
            for (pi, prim) in mesh.primitives.iter().enumerate() {
                if skin.weights[mi][pi].is_empty() {
                    continue;
                }
                for (a, b) in prim.vertices.iter().zip(skin.skin(mi, pi, &prim.vertices, &rest)) {
                    assert!((Vec3::from(a.position) - Vec3::from(b.position)).length() < 1e-4);
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 611);

        let anim = crate::anim1::parse(&crate::fs::read(&clip).unwrap()).unwrap();
        assert_eq!(anim.values_per_frame, 69);
        let pose = skin.pose(&anim.frames[anim.frames.len() / 2]).unwrap();
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (mi, mesh) in scene.meshes.iter().enumerate() {
            for (pi, prim) in mesh.primitives.iter().enumerate() {
                if skin.weights[mi][pi].is_empty() {
                    continue;
                }
                for v in skin.skin(mi, pi, &prim.vertices, &pose) {
                    lo = lo.min(Vec3::from(v.position));
                    hi = hi.max(Vec3::from(v.position));
                }
            }
        }
        let y = |j: usize| pose[j].w_axis.y;
        // Upright: head (4) over the neck (3) and pelvis (15), the pelvis over the knees (17, 20) over the ankles (18, 21).
        assert!(y(4) > y(3) && y(3) > y(15), "head {} neck {} pelvis {}", y(4), y(3), y(15));
        assert!(y(15) > y(17) && y(17) > y(18) && y(15) > y(20) && y(20) > y(21));
        assert!(y(18).min(y(21)) < 0.25, "ankles {} {}", y(18), y(21));
        let size = hi - lo;
        assert!((1.5..2.1).contains(&size.y), "height {size}");
        assert!(size.x < 1.2 && size.z < 1.2, "size {size}");
    }
}

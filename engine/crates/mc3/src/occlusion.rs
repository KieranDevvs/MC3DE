//! The city occluders at run time (occlusion.md; mcOccluderSystem): each frame FUN_0039E818 offers the static
//! occluders in file order to FUN_0039DC38, which keeps at most 8 per view and builds each one's plane set; the test
//! FUN_0039E8E0(radius, view, centre) then says whether a sphere is hidden.
//!
//! FUN_0039EBC0's per-vertex clip flags come from VCLIP against two scratchpad matrices
//! (FUN_005318D0: the camera's near / far and side planes × the view; mask 0x555: the six "+" flags), i.e. the six
//! frustum planes; here those of the view-projection (a flag = the vertex outside that plane), as for GU-26.

use glam::{Mat4, Vec3, Vec4};
use mc3_assets::occlude::Occluders;

/// FUN_00245278(out, p, q, r): the plane through p, q, r with normal unit((q − p) × (r − p)) and d = n · p, as
/// (n, d); a point x is "inside" by s when n · x − d ≤ −s.
fn plane3(p: Vec3, q: Vec3, r: Vec3) -> Vec4 {
    let n = (q - p).cross(r - p).normalize_or_zero();
    n.extend(n.dot(p))
}

/// The six frustum planes of a view-projection (inward normals, n · x + w ≥ 0 inside).
pub fn frustum_planes(view_proj: Mat4) -> [Vec4; 6] {
    let r = [view_proj.row(0), view_proj.row(1), view_proj.row(2), view_proj.row(3)];
    let norm = |p: Vec4| p / p.truncate().length().max(1e-12);
    [norm(r[3] + r[0]), norm(r[3] - r[0]), norm(r[3] + r[1]), norm(r[3] - r[1]), norm(r[2]), norm(r[3] - r[2])]
}

/// A view's selected occluders: up to 8 plane sets of up to 16 planes (the culling context +0x8A0 count, 0x220-byte
/// sets at +0x8B0 with their count +0x9BC; the front-plane slot +0x9B0 is always left empty).
#[derive(Clone, Debug, Default)]
pub struct OccluderView {
    pub sets: Vec<Vec<Vec4>>,
}

impl OccluderView {
    /// FUN_0039E818 → FUN_0039DC38 per static occluder (geoms; the primitives and the dynamic dataset are not offered
    /// here): the camera's xz distance to the sphere centre must be at most (activate, or 40 when ≤ 1) × 2.49
    /// (DAT_00618584) + the radius; an occluder whose vertices all lie outside one frustum plane is skipped. Each face
    /// whose plane (through v1, v0, v2) faces the camera (n · (camera − v2) ≥ 0) adds that plane and toggles its edges
    /// in a mask, remembering for an edge left set whether the face runs it reversed (the load-time FUN_0039CF90 bit);
    /// each edge left set (a silhouette edge) whose two ends are not outside the same frustum plane adds the plane
    /// through the camera and its ends, (camera, b, a) or, reversed, (camera, a, b). A 17th plane rejects the
    /// occluder.
    pub fn build(occ: &Occluders, camera: Vec3, view_proj: Mat4) -> OccluderView {
        let frustum = frustum_planes(view_proj);
        let outside = |p: Vec3| frustum.iter().enumerate().fold(0u32, |m, (k, f)| if f.truncate().dot(p) + f.w < 0.0 { m | 1 << k } else { m });
        let mut sets = Vec::new();
        for g in &occ.geoms {
            if 8 <= sets.len() {
                break;
            }
            let a = g.activate as f32;
            let reach = if a <= 1.0 { 40.0 } else { a } * 2.49 + g.sphere.w;
            let (dx, dz) = (camera.x - g.sphere.x, camera.z - g.sphere.z);
            if reach * reach < dx * dx + dz * dz {
                continue;
            }
            let codes: Vec<u32> = g.vertices.iter().map(|&v| outside(v)).collect();
            if codes.iter().fold(0x3F, |m, c| m & c) != 0 {
                continue;
            }
            let mut planes = Vec::new();
            let (mut mask, mut reversed) = (0u32, 0u32);
            for f in &g.faces {
                let vert = |k: usize| g.vertices.get(*f.vertices.get(k)? as usize).copied();
                let (Some(v0), Some(v1), Some(v2)) = (vert(0), vert(1), vert(2)) else { continue };
                let p = plane3(v1, v0, v2);
                if p.truncate().dot(camera - v2) < 0.0 {
                    continue;
                }
                planes.push(p);
                let n = f.vertices.len();
                for (k, &e) in f.edges.iter().enumerate() {
                    let bit = 1u32 << (e as u32 & 31);
                    mask ^= bit;
                    if mask & bit != 0 {
                        // FUN_0039CF90: the stored edge (i, j) against the face's (v_k, v_k+1).
                        let (fa, fb) = (f.vertices[k % n.max(1)], f.vertices[(k + 1) % n.max(1)]);
                        let edge = g.edges.get(e as usize).copied().unwrap_or([0, 0]);
                        if edge == [fb, fa] {
                            reversed |= bit;
                        } else {
                            reversed &= !bit;
                        }
                    }
                }
            }
            let mut rejected = false;
            for (e, edge) in g.edges.iter().enumerate() {
                let bit = 1u32 << (e as u32 & 31);
                if mask & bit == 0 {
                    continue;
                }
                let (ia, ib) = (edge[0] as usize, edge[1] as usize);
                if codes.get(ia).zip(codes.get(ib)).is_none_or(|(x, y)| x & y != 0) {
                    continue;
                }
                if planes.len() == 16 {
                    rejected = true;
                    break;
                }
                let (va, vb) = (g.vertices[ia], g.vertices[ib]);
                planes.push(if reversed & bit != 0 { plane3(camera, va, vb) } else { plane3(camera, vb, va) });
            }
            if !rejected && !planes.is_empty() {
                sets.push(planes);
            }
        }
        OccluderView { sets }
    }

    /// FUN_0039B840(view, lo, hi, matrix, 1): the box `lo`..`hi` through `matrix` is culled when all eight corners lie
    /// outside one frustum plane (the clip flags against the scratchpad matrices, all of 0x555 left after the AND),
    /// or, for some set, every corner has n · x − d ≤ DAT_0065C8C4 (−0.0) for every plane.
    pub fn box_culled(&self, view_proj: Mat4, lo: Vec3, hi: Vec3, matrix: Mat4) -> bool {
        let corners: [Vec3; 8] = std::array::from_fn(|i| matrix.transform_point3(Vec3::new(if i & 1 != 0 { hi.x } else { lo.x }, if i & 2 != 0 { hi.y } else { lo.y }, if i & 4 != 0 { hi.z } else { lo.z })));
        let outside = frustum_planes(view_proj).iter().any(|p| corners.iter().all(|&x| p.truncate().dot(x) + p.w < 0.0));
        outside || self.sets.iter().any(|s| s.iter().all(|p| corners.iter().all(|&x| p.truncate().dot(x) - p.w <= 0.0)))
    }

    /// FUN_0039E8E0: hidden when, for some set, the sphere is at least its radius inside every plane.
    pub fn occluded(&self, centre: Vec3, radius: f32) -> bool {
        self.sets.iter().any(|s| s.iter().all(|p| p.truncate().dot(centre) - p.w <= -radius))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::occlude::{Face, Geom};

    /// A 10 m box at the origin (vertices 0..7, the faces wound clockwise seen from outside, as plane3(v1, v0, v2) wants), seen from z = 30 looking down −z.
    fn boxy() -> Occluders {
        let v: Vec<Vec3> = (0..8).map(|i| Vec3::new(if i & 1 != 0 { 5.0 } else { -5.0 }, if i & 2 != 0 { 5.0 } else { -5.0 }, if i & 4 != 0 { 5.0 } else { -5.0 })).collect();
        let quads: [[u8; 4]; 6] = [[6, 7, 5, 4], [3, 2, 0, 1], [2, 6, 4, 0], [7, 3, 1, 5], [3, 7, 6, 2], [4, 5, 1, 0]];
        let mut edges: Vec<[u8; 2]> = Vec::new();
        let mut faces = Vec::new();
        for q in quads {
            let mut fe = Vec::new();
            for k in 0..4 {
                let (a, b) = (q[k], q[(k + 1) % 4]);
                let idx = edges.iter().position(|e| *e == [a, b] || *e == [b, a]).unwrap_or_else(|| {
                    edges.push([a, b]);
                    edges.len() - 1
                });
                fe.push(idx as u8);
            }
            faces.push(Face { vertices: q.to_vec(), edges: fe, ignore: false });
        }
        Occluders { geoms: vec![Geom { activate: 40, sphere: Vec4::new(0.0, 0.0, 0.0, 8.7), vertices: v, edges, faces }], primitives: Vec::new() }
    }

    #[test]
    #[allow(deprecated)]
    fn a_box_hides_what_is_behind_it() {
        let occ = boxy();
        let eye = Vec3::new(0.0, 0.0, 30.0);
        let vp = glam::Mat4::perspective_rh(1.0, 1.0, 0.5, 1000.0) * glam::Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
        let view = OccluderView::build(&occ, eye, vp);
        assert_eq!(view.sets.len(), 1);
        // Directly behind the box: hidden; beside it or in front of it: not.
        assert!(view.occluded(Vec3::new(0.0, 0.0, -20.0), 1.0));
        assert!(!view.occluded(Vec3::new(20.0, 0.0, -20.0), 1.0));
        assert!(!view.occluded(Vec3::new(0.0, 0.0, 15.0), 1.0));
        // A sphere bigger than the shadow at that depth is not.
        assert!(!view.occluded(Vec3::new(0.0, 0.0, -20.0), 12.0));
        // Too far away to activate (more than 40 · 2.49 + 8.7 m in xz): no set.
        let far = Vec3::new(0.0, 0.0, 120.0);
        let vp = glam::Mat4::perspective_rh(1.0, 1.0, 0.5, 1000.0) * glam::Mat4::look_at_rh(far, Vec3::ZERO, Vec3::Y);
        assert!(OccluderView::build(&occ, far, vp).sets.is_empty());
    }

    /// FUN_0039B840: a box is culled behind the occluder or wholly outside one frustum plane, not when it pokes out.
    #[test]
    #[allow(deprecated)]
    fn a_box_is_culled_behind_the_occluder_or_off_screen() {
        let occ = boxy();
        let eye = Vec3::new(0.0, 0.0, 30.0);
        let vp = glam::Mat4::perspective_rh(1.0, 1.0, 0.5, 1000.0) * glam::Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
        let view = OccluderView::build(&occ, eye, vp);
        let (lo, hi) = (Vec3::new(-1.0, -0.5, -2.0), Vec3::new(1.0, 0.5, 2.0));
        let at = |p: Vec3| glam::Mat4::from_translation(p);
        assert!(view.box_culled(vp, lo, hi, at(Vec3::new(0.0, 0.0, -20.0))));
        assert!(!view.box_culled(vp, lo, hi, at(Vec3::new(0.0, 0.0, 15.0))));
        // Half out from behind the box's shadow: seen.
        assert!(!view.box_culled(vp, lo, hi, at(Vec3::new(8.0, 0.0, -10.0))));
        // Behind the camera: culled by the near plane.
        assert!(view.box_culled(vp, lo, hi, at(Vec3::new(0.0, 0.0, 40.0))));
        // Without occluders, only the frustum.
        assert!(!OccluderView::default().box_culled(vp, lo, hi, at(Vec3::new(0.0, 0.0, -20.0))));
    }
}

#[cfg(test)]
mod data_tests {
    use super::*;

    /// The city files wind faces so that plane3(v1, v0, v2) faces away from the occluder's own centre.
    #[test]
    fn city_faces_point_outwards() {
        let Ok(occ) = Occluders::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../out/assets/city/atlanta/atlanta.occlude")) else { return };
        let (mut out, mut inn) = (0, 0);
        for g in &occ.geoms {
            let c = g.vertices.iter().copied().sum::<Vec3>() / g.vertices.len().max(1) as f32;
            for f in &g.faces {
                let v = |k: usize| g.vertices[f.vertices[k] as usize];
                let p = plane3(v(1), v(0), v(2));
                if p.truncate().dot(c) - p.w < 0.0 { out += 1 } else { inn += 1 }
            }
        }
        // Face edge k joins the face's vertices k and k + 1 (either way round).
        let joined = occ.geoms.iter().all(|g| g.faces.iter().all(|f| f.edges.iter().enumerate().all(|(k, &e)| {
            let (a, b) = (f.vertices[k], f.vertices[(k + 1) % f.vertices.len()]);
            let s = g.edges[e as usize];
            s == [a, b] || s == [b, a]
        })));
        assert!(joined);
        assert!(inn * 20 < out);
    }
}

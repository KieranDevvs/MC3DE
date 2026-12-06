//! Placed city props with physics (city.md "Prop physics"): street furniture, lights, poles, trees and signs from
//! the variant's prop library, exported by `mc3de propphysics` / `mc3de world` as `<variant>_props_physics.json`.
//!
//! Each body is a Rapier dynamic body with the archetype's mass and angular inertia and its capsule / box / hull
//! shapes. Bodies start asleep, so they hold their placement until something hits them. The game's own activation
//! rules (when an inactive prop becomes active, break thresholds) are not reversed yet (GU-30); neither is the
//! surface of box bounds or the centre of mass (the bound's centroid offset +0x20 is used).

use crate::vehicle::World;
use anyhow::{Context, Result};
use glam::{Mat4, Quat, Vec3};
use mc3_assets::Scene;
use rapier3d::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Deserialize)]
struct File {
    archetypes: Vec<Archetype>,
    bodies: Vec<BodyDef>,
}

#[derive(Deserialize)]
struct Archetype {
    #[allow(dead_code)]
    name: String,
    mass: f32,
    /// Trees: the game re-deactivates them on contact (FUN_003889D0), so they never move.
    #[serde(default)]
    fixed: bool,
    /// Archetype +0x3C: the collider's gravity force is mass · scale · −9.8 (FUN_004DB7C8).
    #[serde(default = "one")]
    gravity: f32,
    inertia: [f32; 3],
    #[serde(default)]
    offset: [f32; 3],
    shapes: Vec<Shape>,
}

fn one() -> f32 {
    1.0
}

#[derive(Deserialize)]
struct Shape {
    #[serde(rename = "type")]
    kind: u32,
    matrix: [f32; 16],
    #[serde(default)]
    radius: f32,
    #[serde(default)]
    length: f32,
    #[serde(default)]
    vertices: Vec<[f32; 3]>,
    #[serde(default)]
    surface: Option<String>,
}

#[derive(Deserialize)]
struct BodyDef {
    archetype: usize,
    class: u32,
    index: u32,
    matrix: [f32; 16],
}

struct Body {
    handle: RigidBodyHandle,
    /// The placement's inverse, so a render instance follows the body as `pose · placement⁻¹ · instance`.
    placement_inv: Mat4,
    /// City scene instances drawn for this body.
    instances: Vec<usize>,
    moved: bool,
}

pub struct Props {
    bodies: Vec<Body>,
    /// The city scene's instance transforms as loaded.
    rest: Vec<Mat4>,
}

/// A tooling matrix (row vectors, row-major) as a glam matrix.
fn matrix(m: &[f32; 16]) -> Mat4 {
    Mat4::from_cols_array(m)
}

/// Rotation and translation of a placement (props carry no scale; any is dropped).
fn pose_of(m: Mat4) -> (Vec3, Quat) {
    let (_, r, t) = m.to_scale_rotation_translation();
    (t, r.normalize())
}

fn collider(shape: &Shape) -> Option<ColliderBuilder> {
    let local = matrix(&shape.matrix);
    let (t, r) = pose_of(local);
    let builder = match shape.kind {
        // Capsule along local Y: cylinder length plus a hemisphere of the radius at each end.
        1 => ColliderBuilder::capsule_y(shape.length * 0.5, shape.radius),
        // Box and convex hull bounds: their vertices' hull.
        2 | 3 => {
            let pts: Vec<Vec3> = shape.vertices.iter().map(|v| Vec3::from(*v)).collect();
            ColliderBuilder::convex_hull(&pts)?
        }
        _ => return None,
    };
    Some(builder.position(Pose::from_parts(t, r)))
}

impl Props {
    /// Loads `path` and adds its bodies to `world`, linking each to the city instances named
    /// `…#prop<class>.<index>@…` (the tooling's library render parts).
    pub fn load(path: &Path, world: &mut World, city: &Scene) -> Result<Props> {
        let file: File = serde_json::from_slice(&std::fs::read(path).with_context(|| path.display().to_string())?)
            .with_context(|| format!("parsing {}", path.display()))?;
        let mut by_key: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (i, inst) in city.instances.iter().enumerate() {
            let Some(rest) = inst.name.split("#prop").nth(1) else { continue };
            let key = rest.split('@').next().unwrap_or("");
            if let Some((c, n)) = key.split_once('.')
                && let (Ok(c), Ok(n)) = (c.parse(), n.parse())
            {
                by_key.entry((c, n)).or_default().push(i);
            }
        }
        let mut bodies = Vec::with_capacity(file.bodies.len());
        for b in &file.bodies {
            let Some(arch) = file.archetypes.get(b.archetype) else { continue };
            let placement = matrix(&b.matrix);
            let (t, r) = pose_of(placement);
            let inertia = Vec3::from(arch.inertia);
            let body = if arch.fixed { RigidBodyBuilder::fixed() } else { RigidBodyBuilder::dynamic() }
                .pose(Pose::from_parts(t, r))
                .gravity_scale(arch.gravity)
                .additional_mass_properties(MassProperties::new(Vec3::from(arch.offset), arch.mass, inertia))
                .sleeping(true);
            let handle = world.physics.insert_body(body);
            for shape in &arch.shapes {
                let Some(c) = collider(shape) else { continue };
                let surface = shape.surface.as_deref().map(|s| world.surface_index(s)).unwrap_or(0);
                // Inactive: collides only with cars until woken (see `update`).
                let c = c.density(0.0).friction(1.0).user_data(surface).collision_groups(crate::vehicle::groups(crate::vehicle::GROUP_PROP, crate::vehicle::GROUP_CAR));
                world.physics.insert_collider(c, Some(handle));
            }
            bodies.push(Body { handle, placement_inv: placement.inverse(), instances: by_key.remove(&(b.class, b.index)).unwrap_or_default(), moved: false });
        }
        log::info!("{}: {} prop bodies ({} drawn)", path.display(), bodies.len(), bodies.iter().filter(|b| !b.instances.is_empty()).count());
        Ok(Props { bodies, rest: city.instances.iter().map(|i| i.transform).collect() })
    }

    /// Removes the bodies (and their colliders) from `world`.
    pub fn remove(self, world: &mut World) {
        for b in self.bodies {
            world.physics.remove_body(b.handle);
        }
    }

    /// The city's instance transforms with every prop that has moved at its body's pose, or None while none has.
    /// A prop that was knocked over keeps its pose after it falls asleep again.
    pub fn update(&mut self, world: &mut World) -> Option<Vec<Mat4>> {
        let mut out: Option<Vec<Mat4>> = None;
        for b in &mut self.bodies {
            let body = &world.physics.bodies[b.handle];
            if !b.moved && !body.is_sleeping() {
                // First wake-up (the car hit it): from now on it collides with the world and other props too.
                b.moved = true;
                let colliders: Vec<ColliderHandle> = body.colliders().to_vec();
                for h in colliders {
                    if let Some(c) = world.physics.colliders.get_mut(h) {
                        c.set_collision_groups(crate::vehicle::groups(crate::vehicle::GROUP_PROP, Group::ALL));
                    }
                }
            }
            let body = &world.physics.bodies[b.handle];
            if !b.moved {
                continue;
            }
            let pose = Mat4::from_rotation_translation(*body.rotation(), body.translation());
            let list = out.get_or_insert_with(|| self.rest.clone());
            for &i in &b.instances {
                list[i] = pose * b.placement_inv * self.rest[i];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_and_hull_colliders() {
        let id = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 3.5, 0.0, 1.0];
        let cap = Shape { kind: 1, matrix: id, radius: 0.15, length: 7.0, vertices: vec![], surface: None };
        let c = collider(&cap).unwrap().build();
        let aabb = c.compute_aabb();
        assert!((aabb.maxs.y - 7.15).abs() < 1e-4 && (aabb.mins.y + 0.15).abs() < 1e-4);
        let hull = Shape { kind: 3, matrix: id, radius: 0.0, length: 0.0, vertices: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], surface: None };
        assert!(collider(&hull).is_some());
        assert!(collider(&Shape { kind: 9, ..hull }).is_none());
    }

    #[test]
    fn row_vector_matrices_keep_their_translation() {
        let m = matrix(&[0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 5.0, 2.0, -3.0, 1.0]);
        let (t, r) = pose_of(m);
        assert_eq!(t, Vec3::new(5.0, 2.0, -3.0));
        // Local +X maps to the first row, (0, 0, -1).
        assert!((r * Vec3::X - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);
    }

    #[test]
    fn a_sleeping_prop_wakes_when_hit_and_its_instance_follows() {
        let mut world = World::flat();
        let json = r#"{"archetypes":[{"name":"can","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],"offset":[0,0.5,0],
            "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.35,"length":0.3}]}],
            "bodies":[{"archetype":0,"class":9,"index":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]}"#;
        let path = std::env::temp_dir().join("mc3_props_test.json");
        std::fs::write(&path, json).unwrap();
        let city = Scene {
            meshes: vec![],
            materials: vec![],
            textures: vec![],
            instances: vec![mc3_assets::Instance {
                pass: Default::default(),
                mesh: 0,
                transform: Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)),
                name: "lib.pck#prop9.0@0x100".into(),
                lod: None,
            }],
            spawn_shift: None,
            city_bounds: None,
            lod_rule: None,
            driving_rumble: None,
            exhaust_rule: None,
            exhaust: vec![],
        };
        let mut props = Props::load(&path, &mut world, &city).unwrap();
        assert!(props.update(&mut world).is_none(), "untouched props keep their placement");
        // A 1,000 kg ball rolling into it at 10 m/s.
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        for _ in 0..30 {
            world.physics.step();
        }
        let moved = props.update(&mut world).expect("the hit prop moves");
        assert!(moved[0].w_axis.x > 10.5, "instance followed the body: {:?}", moved[0].w_axis);
        props.remove(&mut world);
    }
}

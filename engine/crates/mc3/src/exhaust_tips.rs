//! The rear exhaust tips (customisation.md "Rear exhaust tips"): model `ExhaustRear` of `exhaust.ppf`, drawn by
//! FUN_00304278 at the two outlet bones of the shown rear bumper (model object +0x2E94 + 8 * bumper; no bone, no tip)
//! while the car has no side exhaust (+0x11EC == 0). The second outlet's x row is negated: a mirrored tip.
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use mc3_assets::{Instance, Scene};

/// The part key of a tip's outlet pair; its value is `RearBumperIdx`, or none with a side exhaust (`select_parts`).
pub const OUTLET: &str = "ExhaustOutlet";

pub fn is_tip(name: &str) -> bool {
    name.starts_with("exhaust.ppf#")
}

/// The tip's library index.
fn index(name: &str) -> Option<u8> {
    name.strip_prefix("exhaust.ppf#")?.parse().ok()
}

/// Places the tips (their material states resolved as the car's are) at every outlet of the car. `only`: the car's `ExhaustRear`; None in the garage, which shows any.
pub fn mount(scene: &mut Scene, dir: &std::path::Path, only: Option<u8>) -> Result<()> {
    if scene.bone_rig.as_ref().is_none_or(|r| r.tips.is_empty()) {
        return Ok(());
    }
    let mut library = Scene::load(dir.join("exhausts/exhausts.glb")).context("rear exhaust tips (run the setup again)")?;
    library.resolve_material_states(mc3_assets::gs::RenderState::CARS);
    place(scene, library, only)
}

fn place(scene: &mut Scene, mut library: Scene, only: Option<u8>) -> Result<()> {
    let Some(rig) = &scene.bone_rig else { return Ok(()) };
    let skeleton = crate::car_bones::Skeleton::new(&scene.skeleton);
    let worlds = skeleton.worlds(&skeleton.rest);
    // Only the meshes drawn go into the car's scene.
    let meshes = std::mem::take(&mut library.meshes);
    let mut kept = Vec::new();
    let mut placed = Vec::new();
    for tip in std::mem::take(&mut library.instances) {
        let Some(n) = index(&tip.name).filter(|n| only.is_none_or(|o| o == *n)) else { continue };
        // FUN_00304278 draws the first outlet's tip with cull 2 (back) and the mirrored second with cull 1 (front);
        // the engine culls back faces only, so the second draws a copy wound the other way, which keeps the same faces.
        let mesh = kept.len();
        let source = meshes.get(tip.mesh).context("tip mesh")?;
        kept.push(source.clone());
        let mut flipped = source.clone();
        for p in &mut flipped.primitives {
            for t in p.indices.chunks_exact_mut(3) {
                t.swap(1, 2);
            }
        }
        kept.push(flipped);
        for &(bumper, outlet, bone, ..) in &rig.tips {
            let Some(world) = usize::try_from(bone).ok().and_then(|b| worlds.get(b)) else { continue };
            let mirror = if outlet == 1 { Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)) } else { Mat4::IDENTITY };
            placed.push(Instance {
                mesh: mesh + usize::from(outlet == 1),
                transform: *world * mirror * tip.transform,
                parts: vec![(OUTLET.into(), bumper), ("ExhaustRear".into(), n)],
                bone: Some(bone as u16),
                ..tip.clone()
            });
        }
    }
    anyhow::ensure!(!placed.is_empty(), "no exhaust tip {only:?}");
    (library.meshes, library.instances) = (kept, placed);
    scene.append(library);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine")
    }

    /// The 350Z's own tip (5, `ext_350z_04`) at both outlets of each of its rear bumpers, mirrored on the second.
    #[test]
    fn tips_stand_on_the_outlets() {
        let dir = root();
        if !dir.join("exhausts/exhausts.glb").file_on_disk() || !dir.join("vp_350z_04.glb").file_on_disk() {
            return;
        }
        let car = Scene::load(dir.join("vp_350z_04.glb")).unwrap();
        let mut one = car.clone();
        mount(&mut one, &dir, Some(5)).unwrap();
        let tips: Vec<_> = one.instances.iter().filter(|i| is_tip(&i.name)).collect();
        assert_eq!(tips.len(), car.bone_rig.as_ref().unwrap().tips.len());
        assert_eq!(one.meshes.len(), car.meshes.len() + 2);
        for t in &tips {
            let outlet = t.bone.unwrap() as usize;
            let name = one.exhaust_bones.iter().find(|(n, b)| **b == outlet && n.contains("_exhaust")).unwrap().0;
            let bumper = t.parts[0].1;
            assert!(name.starts_with(&format!("b{bumper}_")), "{name}");
            assert_eq!(t.transform.determinant() < 0.0, name.ends_with('1'));
            // The mirrored copy draws the reversed winding (cull 1 there, back culling here).
            let first = |m: usize| one.meshes[m].primitives[0].indices[..3].to_vec();
            let base = tips.iter().find(|u| u.transform.determinant() > 0.0).unwrap().mesh;
            if t.transform.determinant() < 0.0 {
                let (a, b) = (first(base), first(t.mesh));
                assert_eq!(b, vec![a[0], a[2], a[1]]);
            }
        }
        let mut all = car.clone();
        mount(&mut all, &dir, None).unwrap();
        assert_eq!(all.instances.len() - car.instances.len(), 64 * tips.len());
        assert!(mount(&mut car.clone(), &dir, Some(64)).is_err());
    }
}

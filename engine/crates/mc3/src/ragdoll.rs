//! The bike rider's crash ragdoll (V-09) as the game runs it: FUN_002EA4C0 starts it at the last frame of an eject
//! state, and the rider update's ragdoll branch (FUN_002E5BC0, ragdoll.md) carries it until the recovery drops it
//! (FUN_002EADE0 in the reset).
//!
//! The instance (FUN_00443E40) is an articulated collider (FUN_0057D6A8) whose root link is only ever freed by the
//! rider's contact handler FUN_002E9D98 (FUN_004440B8(1, 0)), and the owner callback FUN_002C5308 calls that handler
//! only while the bike has no car mode; every throw comes with one (wreck 2, wipeout 8) until the recovery resets
//! the rider. So with the root held (collider +499 = 0) the links follow the skeleton (FUN_00445188 / FUN_00444DC8,
//! the joint solvers' vt+0x34 drive), the collider's own contact entry FUN_0057E2B0 applies no impulse (+0x1F0 is
//! cleared at the start and +499 is 0) and the body is one rigid instance: mass 100 and the `rider_ragdoll.phys`
//! damping, its twelve `rider_ragdoll.bnd` capsules posed each frame from the playing fly / loop clip, its y row
//! eased upright. The articulated step FUN_004449B8 → FUN_0057D930 (gravity on the links, the joints' limits and
//! drives) is not reached and not ported.

use crate::props::Damping;
use crate::vehicle::{GROUP_CITY, GROUP_PROP, GROUP_STATIC_PROP, World, groups};
use anyhow::{Context, Result, bail};
use glam::{Mat3, Mat4, Quat, Vec3};
use mc3_assets::packclip::Clip;
use rapier3d::prelude::*;

/// The ragdoll's collision group (its archetype's type / include flags are not traced: GU-141).
pub const GROUP_RIDER: Group = Group::GROUP_9;

/// One bound of the composite (type +0x24, 0x40 bytes each) with its hotdog.
#[derive(Clone, Debug)]
struct Bound {
    /// +0x30 the anchor bone (the first of the bound's `bones:`).
    bone: usize,
    /// The record's 3 × 3 (FUN_00446570: FUN_0023ECA8(child, the anchor's rest world), translation cleared), as a
    /// column-vector rotation: anchor rest⁻¹ · the link's rest frame.
    rec: Mat3,
    /// The hotdog's centroid after the loader's move by (0, (length + radius) / 2, 0) (FUN_00446958, vt+0x20).
    centre: Vec3,
    /// Half the length between the cap centres, and the radius (hotdog +0x50 / +0x4C).
    half: f32,
    radius: f32,
}

/// The ragdoll type (FUN_002E5898 → FUN_00445780 / FUN_00446958 / FUN_00446570): `tune/rider/rider.rag` with
/// `rider_ragdoll.bnd` / `.phys`, its records made against the skeleton posed by `rider_stand` frame 0.
#[derive(Clone, Debug)]
pub struct Type {
    /// Each bone's parent and offset (the skeleton the rider's channels pose; FUN_00458C88's fast path).
    skel: Vec<(i32, Vec3)>,
    /// Type +0x60 the ics bone, +0x30 its matrix: rotation = the bone's rest world⁻¹ (FUN_0023EB30), translation the
    /// `icsOffset:` (+0x54).
    ics: usize,
    ics_rest: Mat3,
    ics_offset: Vec3,
    bounds: Vec<Bound>,
    /// `.phys` mass and damping.
    mass: f32,
    damping: Option<Damping>,
    /// The material FUN_002E5898 gives the composite (rider +0x124 through bound vt+0x38): friction 0.5
    /// (FUN_003A3240), elasticity 0.05 (FUN_003A3248), over the `.bnd`'s own `ragdoll` (0.4 / 0.05).
    friction: f32,
    elasticity: f32,
    /// The rider tune (rider +4, pack root +0x1C): +0x10 the launch's vertical scale, +0x20 its horizontal one.
    launch_y: f32,
    launch_xz: f32,
}

/// One `bound:` block of a `.rag`.
struct RagBound {
    link: i32,
    bones: Vec<String>,
    parent: i32,
    /// The joint's rest local rotation: a ball's `initOrient:` (a rotation vector, FUN_002438E0) or an elbow's
    /// `initAngle:` about x (FUN_00243988 / FUN_0023F8B8 with the axis (1, 0, 0)).
    init: Quat,
}

struct Rag {
    ics_bone: Option<String>,
    ics_offset: Vec3,
    bounds: Vec<RagBound>,
}

fn parse_rag(text: &str) -> Result<Rag> {
    let w: Vec<&str> = text.split_whitespace().collect();
    let f = |i: usize| -> Result<f32> { w.get(i).context("short .rag")?.parse::<f32>().with_context(|| format!(".rag value {:?}", w[i])) };
    let mut rag = Rag { ics_bone: None, ics_offset: Vec3::ZERO, bounds: Vec::new() };
    let mut i = 0;
    let mut kind = "";
    while i < w.len() {
        match w[i] {
            "icsBone:" => rag.ics_bone = w.get(i + 1).map(|s| s.to_string()),
            "icsOffset:" => rag.ics_offset = Vec3::new(f(i + 1)?, f(i + 2)?, f(i + 3)?),
            "bound:" => rag.bounds.push(RagBound { link: -1, bones: Vec::new(), parent: -1, init: Quat::IDENTITY }),
            "type:" => kind = w.get(i + 1).copied().unwrap_or(""),
            "link:" | "parent:" | "numBones:" | "bones:" | "initOrient:" | "initAngle:" if rag.bounds.is_empty() => {}
            "link:" => rag.bounds.last_mut().unwrap().link = f(i + 1)? as i32,
            "parent:" => rag.bounds.last_mut().unwrap().parent = f(i + 1)? as i32,
            "numBones:" => {
                let n = f(i + 1)? as usize;
                let at = w[i..].iter().position(|t| *t == "bones:").context(".rag bones")? + i;
                rag.bounds.last_mut().unwrap().bones = w.get(at + 1..at + 1 + n).context(".rag bone names")?.iter().map(|s| s.to_string()).collect();
            }
            "initOrient:" if kind == "ball" => rag.bounds.last_mut().unwrap().init = Quat::from_scaled_axis(Vec3::new(f(i + 1)?, f(i + 2)?, f(i + 3)?)),
            "initAngle:" if kind == "elbow" => rag.bounds.last_mut().unwrap().init = Quat::from_rotation_x(f(i + 1)?),
            _ => {}
        }
        i += 1;
    }
    Ok(rag)
}

impl Type {
    /// The type for a rider whose skeleton has `joints` (name, parent, offset), from the `.rag` / `.bnd` / `.phys`
    /// texts, the `rider_stand` frame-0 channels (posed with the root's position, FUN_00458C88(…, 1)) and the bike
    /// pack's rider tune.
    pub fn load(joints: &[(String, i32, Vec3)], rag: &str, bnd: &str, phys: &str, stand: &[f32], tune: Option<[f32; 15]>) -> Result<Type> {
        let rag = parse_rag(rag)?;
        let bnd = mc3_assets::bnd::parse(bnd)?;
        let phys = mc3_assets::phys::parse(phys)?;
        let mc3_assets::bnd::Shape::Composite { children } = &bnd.shape else { bail!("rider_ragdoll.bnd is not a composite") };
        if children.len() != rag.bounds.len() {
            bail!("{} bounds for {} .rag bounds", children.len(), rag.bounds.len());
        }
        let skel: Vec<(i32, Vec3)> = joints.iter().map(|(_, p, o)| (*p, *o)).collect();
        let bone = |name: &str| joints.iter().position(|(n, ..)| n == name).with_context(|| format!("no bone {name}"));
        let rest = pose(&skel, stand)?;
        let rot = |m: &Mat4| Mat3::from_mat4(*m);
        // The links' rest frames: each joint's rest local (vt+0x20: FUN_002406D8 of +0x4C, or the elbow's angle
        // about x) after its parent's (FUN_001E90C0); the loader stores it as the bound's composite matrix.
        let mut link_rest: Vec<Option<Quat>> = vec![None; rag.bounds.len()];
        for _ in 0..rag.bounds.len() {
            for (k, b) in rag.bounds.iter().enumerate() {
                if link_rest[k].is_some() {
                    continue;
                }
                let parent = rag.bounds.iter().position(|p| p.link == b.parent);
                match parent {
                    None => link_rest[k] = Some(b.init),
                    Some(p) => {
                        if let Some(q) = link_rest[p] {
                            link_rest[k] = Some(q * b.init);
                        }
                    }
                }
            }
        }
        let mut bounds = Vec::new();
        for (k, (b, (child, _))) in rag.bounds.iter().zip(children).enumerate() {
            let anchor = bone(b.bones.first().context(".rag bound without bones")?)?;
            let mc3_assets::bnd::Shape::Hotdog { length, radius } = child.shape else { bail!("bound {k} is not a hotdog") };
            let link = Mat3::from_quat(link_rest[k].context("unlinked .rag bound")?);
            bounds.push(Bound {
                bone: anchor,
                rec: rot(&rest[anchor]).transpose() * link,
                centre: child.centroid + Vec3::new(0.0, (length + radius) * 0.5, 0.0),
                half: length * 0.5,
                radius,
            });
        }
        let ics = bone(rag.ics_bone.as_deref().unwrap_or("root"))?;
        let mass = match phys.mass {
            mc3_assets::phys::Mass::Given(m) => m,
            _ => bail!("rider_ragdoll.phys gives no mass"),
        };
        Ok(Type {
            skel,
            ics,
            ics_rest: rot(&rest[ics]),
            ics_offset: rag.ics_offset,
            bounds,
            mass,
            damping: phys.damping.as_ref().map(Damping::from_phys),
            friction: 0.5,
            elasticity: 0.05,
            launch_y: tune.map_or(0.0, |t| t[3]),
            launch_xz: tune.map_or(0.0, |t| t[7]),
        })
    }

    /// The capsules' frames in the body for the channels (FUN_00445188: rec · the bone's world · holder⁻¹, with the
    /// skeleton's root re-parented to the holder at a zero offset, so the bone's model matrix with the root at 0).
    fn frames(&self, channels: &[f32]) -> Option<Vec<(Quat, Vec3)>> {
        let mut c = channels.to_vec();
        c[..3].fill(0.0);
        let model = pose(&self.skel, &c).ok()?;
        Some(self.bounds.iter().map(|b| frame(model[b.bone], b)).collect())
    }
}

/// A bound's capsule frame (rotation, centre) for its anchor's model matrix `m`.
fn frame(m: Mat4, b: &Bound) -> (Quat, Vec3) {
    let r = Mat3::from_mat4(m) * b.rec;
    (Quat::from_mat3(&r).normalize(), m.w_axis.truncate() + r * b.centre)
}

/// FUN_00458C88's fast path (`Skin::pose`): model = parent · local, the root at channels 0..2.
fn pose(skel: &[(i32, Vec3)], channels: &[f32]) -> Result<Vec<Mat4>> {
    if channels.len() < 3 + 3 * skel.len() {
        bail!("{} channels for {} bones", channels.len(), skel.len());
    }
    let mut model: Vec<Mat4> = Vec::with_capacity(skel.len());
    for (i, (parent, offset)) in skel.iter().enumerate() {
        let r = mc3_assets::skin::euler(Vec3::new(channels[3 + 3 * i], channels[4 + 3 * i], channels[5 + 3 * i]));
        let t = if i == 0 { Vec3::new(channels[0], channels[1], channels[2]) } else { *offset };
        let local = Mat4::from_cols(r.x_axis.extend(0.0), r.y_axis.extend(0.0), r.z_axis.extend(0.0), t.extend(1.0));
        model.push(if *parent < 0 { local } else { model[*parent as usize] * local });
    }
    Ok(model)
}

/// FUN_002EA4C0's launch, in the bike frame before the tune's scales: the playing (eject) clip's root travel from
/// frame 0 to its last frame (FUN_00457BE0 / FUN_00458FD8) × 30 / its steps (frames − 1, or frames with flag bit 0),
/// halved in step mode 1 (DAT_0061C31C, the garage's).
pub fn launch(clip: &Clip, garage: bool) -> Vec3 {
    let n = clip.channels.max(3);
    let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
    clip.sample_into(clip.frames.saturating_sub(1), &mut a);
    clip.sample_into(0, &mut b);
    let steps = if clip.flags & 1 == 0 { clip.frames as i32 - 1 } else { clip.frames as i32 };
    let mut k = 30.0 / steps as f32;
    if garage {
        k *= 0.5;
    }
    (Vec3::new(a[0], a[1], a[2]) - Vec3::new(b[0], b[1], b[2])) * k
}

/// A ragdoll instance (rider +0x11C): the physics body and its capsules; +0x1B8 the up the body is eased toward.
#[derive(Debug)]
pub struct Ragdoll {
    pub body: RigidBodyHandle,
    colliders: Vec<ColliderHandle>,
    up: Vec3,
}

impl Ragdoll {
    /// FUN_002EA4C0 from the rider's channels this frame on the bike's matrix `bike` (rows and position), with the
    /// clip's [`launch`] and the bike body's point velocity `point_velocity`.
    ///
    /// The holder (FUN_00444410 with its last argument set) = type +0x30 · the ics bone's world, re-orthonormalised
    /// (FUN_002416B0), less R · the composite's cg (0: `rider_ragdoll.bnd` gives none); the world probe before it
    /// (vt+0x68 from the ics point, result +0x10 direction, +0x20 distance) only fed rider +0x190, which this
    /// overwrites. FUN_002EA4C0 then orthonormalises the rows again (y, z = x × y, x = y × z; identity when one is
    /// zero). The velocity: the launch × (+0x20, +0x10, +0x20) turned into the bike frame, plus the bike's point
    /// velocity at the holder, y raised to at least 1, as an impulse × the mass (FUN_0057AC80). The up +0x1B8 =
    /// (0, 1, 0).
    pub fn start(world: &mut World, ty: &Type, channels: &[f32], bike: Mat4, launch: Vec3, point_velocity: impl Fn(Vec3) -> Vec3) -> Option<Ragdoll> {
        let model = pose(&ty.skel, channels).ok()?;
        let ics = bike * model[ty.ics];
        let ics_rot = Mat3::from_mat4(ics);
        let mut r = ics_rot * ty.ics_rest.transpose();
        let t = ics.w_axis.truncate() + ics_rot * ty.ics_offset;
        let (x, y, z) = (r.x_axis, r.y_axis, r.z_axis);
        r = if x != Vec3::ZERO && y != Vec3::ZERO && z != Vec3::ZERO {
            let y = y.normalize_or_zero();
            let z = x.cross(y).normalize_or_zero();
            Mat3::from_cols(y.cross(z), y, z)
        } else {
            Mat3::IDENTITY
        };
        let rot = Quat::from_mat3(&r).normalize();
        let bike_rows = Mat3::from_mat4(bike);
        let mut v = point_velocity(t) + bike_rows * (launch * Vec3::new(ty.launch_xz, ty.launch_y, ty.launch_xz));
        v.y = v.y.max(1.0);
        // The spin starts at 0 and nothing turns it: the impulse is linear, the held root's contact entry applies
        // none and the damping of a zero spin is zero, so only the upright step turns the body (rotations locked).
        let body = RigidBodyBuilder::dynamic()
            .can_sleep(false)
            .pose(Pose::from_parts(t, rot))
            .linvel(v)
            .lock_rotations()
            .additional_mass_properties(MassProperties::new(Vec3::ZERO, ty.mass, Vec3::ZERO));
        let body = world.physics.insert_body(body);
        let frames = ty.frames(channels)?;
        let colliders = ty
            .bounds
            .iter()
            .zip(frames)
            .map(|(b, (q, c))| {
                let collider = ColliderBuilder::capsule_y(b.half, b.radius)
                    .position(Pose::from_parts(c, q))
                    .density(0.0)
                    .friction(ty.friction)
                    .restitution(ty.elasticity)
                    .friction_combine_rule(CoefficientCombineRule::Multiply)
                    .restitution_combine_rule(CoefficientCombineRule::Multiply)
                    .collision_groups(groups(GROUP_RIDER, GROUP_CITY | GROUP_STATIC_PROP | GROUP_PROP));
                world.physics.insert_collider(collider, Some(body))
            })
            .collect();
        log::info!("rider: crash ragdoll at {t:.2}, velocity {v:.2}");
        Some(Ragdoll { body, colliders, up: Vec3::Y })
    }

    /// The ragdoll branch of FUN_002E5BC0 before the clip, with the root held: +0x1B8 approaches (0, 1, 0)
    /// (FUN_002447F8(1.0, dt), DAT_006BBC40) and the body's y row approaches +0x1B8 at 2.5 per second per component,
    /// then y is normalised, x = normalise(y × z) and z = normalise(x × y); the position is kept.
    pub fn upright(&mut self, world: &mut World, dt: f32) {
        approach(&mut self.up, Vec3::Y, 1.0 * dt);
        let Some(body) = world.physics.bodies.get_mut(self.body) else { return };
        let r = Mat3::from_quat(*body.rotation());
        let mut y = r.y_axis;
        approach(&mut y, self.up, 2.5 * dt);
        let y = y.normalize_or_zero();
        let x = y.cross(r.z_axis).normalize_or_zero();
        let z = x.cross(y).normalize_or_zero();
        let m = Mat3::from_cols(x, y, z);
        if m.determinant().abs() > 0.5 {
            body.set_rotation(Quat::from_mat3(&m).normalize(), true);
        }
    }

    /// FUN_00445188 / FUN_00444DC8 after the pose: the capsules follow the skeleton (the links' matrices from the
    /// bones, the composite's from the links).
    pub fn follow(&self, world: &mut World, ty: &Type, channels: &[f32]) {
        let Some(frames) = ty.frames(channels) else { return };
        for (&h, (q, c)) in self.colliders.iter().zip(frames) {
            if let Some(col) = world.physics.colliders.get_mut(h) {
                col.set_position_wrt_parent(Pose::from_parts(c, q));
            }
        }
    }

    /// FUN_004DB818's damping force for the coming step (`rider_ragdoll.phys`), as the props take it (the spin is 0,
    /// so its torque is too).
    pub fn pre_step(&self, world: &mut World, ty: &Type) {
        let dt = world.physics.integration_parameters.dt;
        let Some(d) = &ty.damping else { return };
        let Some(body) = world.physics.bodies.get_mut(self.body) else { return };
        let (f, _) = d.forces(ty.mass, Vec3::ZERO, *body.rotation(), body.linvel(), Vec3::ZERO, dt);
        body.reset_forces(false);
        body.add_force(f, true);
    }

    /// The rider's matrix (rider +0xC = the instance's (+4) +0x10): the body's.
    pub fn matrix(&self, world: &World) -> Option<Mat4> {
        let b = world.physics.bodies.get(self.body)?;
        Some(Mat4::from_rotation_translation(*b.rotation(), b.translation()))
    }

    /// FUN_002EADE0 (the reset's drop): the instance back to the pool, its body out of the world.
    pub fn drop_from(self, world: &mut World) {
        world.physics.remove_body(self.body);
    }
}

/// FUN_002447F8: each component of `v` moves toward `target` by `step`, never past it.
fn approach(v: &mut Vec3, target: Vec3, step: f32) {
    for k in 0..3 {
        let (a, b) = (v[k], target[k]);
        v[k] = if a < b { (a + step).min(b) } else if b < a { (a - step).max(b) } else { a };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tune() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/rider")
    }

    #[test]
    fn rider_rag_links_chain_from_the_root_and_hold_the_rest_rotations() {
        let Ok(text) = std::fs::read_to_string(tune().join("rider.rag")) else { return };
        let rag = parse_rag(&text).unwrap();
        assert_eq!(rag.ics_bone.as_deref(), Some("root"));
        assert_eq!(rag.bounds.len(), 12);
        assert_eq!(rag.bounds[0].bones, ["root", "spine_01", "pelvis"]);
        assert_eq!((rag.bounds[0].link, rag.bounds[0].parent), (0, -1));
        assert_eq!((rag.bounds[4].link, rag.bounds[4].parent), (4, 2));
        // hip_l: initOrient (0, 0, 2.7) turns its y about z past the horizontal.
        let y = rag.bounds[2].init * Vec3::Y;
        assert!((y - Vec3::new(-2.7f32.sin(), 2.7f32.cos(), 0.0)).length() < 1e-5);
        assert!((rag.bounds[4].init.to_axis_angle().1 - 0.26).abs() < 1e-5);
    }

    /// The type over rider 0's skeleton: at `rider_stand` the capsules lie about the ics frame (none further than a
    /// body's reach) with the `.phys` mass and a positive inertia.
    #[test]
    fn rider_type_builds_against_rider_stand() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let glb = root.join("engine/riders/rider_00.glb");
        let stand = root.join("assets/rider/shared_anim/rider_stand.anim");
        let (Ok(rag), Ok(bnd), Ok(phys)) = (
            std::fs::read_to_string(tune().join("rider.rag")),
            std::fs::read_to_string(tune().join("rider_ragdoll.bnd")),
            std::fs::read_to_string(tune().join("rider_ragdoll.phys")),
        ) else {
            return;
        };
        if !glb.exists() || !stand.exists() {
            return;
        }
        let skin = mc3_assets::skin::Skin::load(&glb).unwrap();
        let joints: Vec<(String, i32, Vec3)> = skin.joints.iter().map(|j| (j.name.clone(), j.parent, j.offset)).collect();
        let anim = mc3_assets::anim1::parse(&std::fs::read(&stand).unwrap()).unwrap();
        let ty = Type::load(&joints, &rag, &bnd, &phys, &anim.frames[0], Some([0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])).unwrap();
        assert_eq!(ty.bounds.len(), 12);
        assert_eq!((ty.mass, ty.launch_y, ty.launch_xz), (100.0, 0.5, 1.0));
        assert!((ty.friction, ty.elasticity) == (0.5, 0.05));
        let mut c = anim.frames[0].clone();
        c[..3].fill(0.0);
        let rest = pose(&ty.skel, &anim.frames[0]).unwrap();
        let base = rest[ty.ics] * Mat4::from_mat3(ty.ics_rest.transpose());
        let frames = ty.frames(&c).unwrap();
        for (b, (_, centre)) in ty.bounds.iter().zip(&frames) {
            let (_, at) = frame(base.inverse() * rest[b.bone], b);
            assert!(centre.length() < 1.5 && at.length() < 1.5, "{centre} {at}");
        }
    }

    /// Thrown off a bike standing at the origin with the Ducati's launch scales: the body rises, comes down on the
    /// ground plane, slides to a stop with the damping, and the upright step keeps its y row near the world's up.
    #[test]
    fn thrown_rider_lands_and_stays_upright() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let glb = root.join("engine/riders/rider_00.glb");
        let stand = root.join("assets/rider/shared_anim/rider_stand.anim");
        let (Ok(rag), Ok(bnd), Ok(phys), Ok(skin), Ok(anim)) = (
            std::fs::read_to_string(tune().join("rider.rag")),
            std::fs::read_to_string(tune().join("rider_ragdoll.bnd")),
            std::fs::read_to_string(tune().join("rider_ragdoll.phys")),
            mc3_assets::skin::Skin::load(&glb),
            std::fs::read(&stand),
        ) else {
            return;
        };
        let joints: Vec<(String, i32, Vec3)> = skin.joints.iter().map(|j| (j.name.clone(), j.parent, j.offset)).collect();
        let anim = mc3_assets::anim1::parse(&anim).unwrap();
        let tune = [0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let ty = Type::load(&joints, &rag, &bnd, &phys, &anim.frames[0], Some(tune)).unwrap();
        let mut world = World::flat();
        let mut c = anim.frames[0].clone();
        c[1] += 1.0;
        let bike = Mat4::from_rotation_y(0.3);
        let mut r = Ragdoll::start(&mut world, &ty, &c, bike, Vec3::new(0.0, 2.0, -6.0), |_| Vec3::new(0.0, 0.0, -10.0)).unwrap();
        let v0 = world.physics.bodies[r.body].linvel();
        assert!(v0.y >= 2.0 * 0.5 - 1e-4 && v0.length() > 10.0, "{v0}");
        let mut top: f32 = 0.0;
        c[..3].fill(0.0);
        for _ in 0..240 {
            r.upright(&mut world, 1.0 / 60.0);
            r.follow(&mut world, &ty, &c);
            r.pre_step(&mut world, &ty);
            world.physics.step();
            top = top.max(world.physics.bodies[r.body].translation().y);
        }
        let b = &world.physics.bodies[r.body];
        assert!(top > 1.0, "{top}");
        assert!(-0.5 < b.translation().y && b.translation().y < 1.5, "{}", b.translation());
        assert!(b.linvel().length() < 1.0, "{}", b.linvel());
        assert!((*b.rotation() * Vec3::Y).y > 0.9, "{} {} {}", *b.rotation() * Vec3::Y, b.angvel(), b.translation());
        let h = r.body;
        r.drop_from(&mut world);
        assert!(world.physics.bodies.get(h).is_none() && world.physics.colliders.len() == 1);
    }

    /// The Ducati's rider thrown over the tip-over path: the eject state's last frame asks for the ragdoll and
    /// switches to its fly state; with the instance the fly clip plays without the root's position and loops its
    /// `rider_loop` state at its last frame; the reset drops it.
    #[test]
    fn eject_starts_the_ragdoll_and_flies_into_the_loop() {
        use crate::rider::{Bike, Clips, Input, Rider};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let pack = root.join("assets/resources/vehicle/vp_ducati_999r_04/vp_ducati_999r_04_g.pck");
        let glb = root.join("engine/riders/rider_00.glb");
        let stand = root.join("assets/rider/shared_anim/rider_stand.anim");
        let (Ok(pack), Ok(rag), Ok(bnd), Ok(phys), Ok(skin), Ok(anim)) = (
            std::fs::read(&pack),
            std::fs::read_to_string(tune().join("rider.rag")),
            std::fs::read_to_string(tune().join("rider_ragdoll.bnd")),
            std::fs::read_to_string(tune().join("rider_ragdoll.phys")),
            mc3_assets::skin::Skin::load(&glb),
            std::fs::read(&stand),
        ) else {
            return;
        };
        let joints: Vec<(String, i32, Vec3)> = skin.joints.iter().map(|j| (j.name.clone(), j.parent, j.offset)).collect();
        let anim = mc3_assets::anim1::parse(&anim).unwrap();
        let tune = mc3_assets::packclip::read_rider_tune(&pack).unwrap();
        assert_eq!((tune[2], tune[3], tune[7]), (0.0, 0.5, 1.0));
        let ty = std::sync::Arc::new(Type::load(&joints, &rag, &bnd, &phys, &anim.frames[0], Some(tune)).unwrap());
        let mut rider = Rider::new(Clips::read(&pack).unwrap(), skin.mirror.clone());
        rider.ragdoll_type = Some(ty.clone());
        let bike = Bike { rows: Mat3::IDENTITY, ..Default::default() };
        let mut rand = crate::engine_sound::Lcg::default();
        rider.throw(Mat3::IDENTITY, None, &mut rand);
        assert_eq!(rider.state, 0xF);
        let mut world = World::flat();
        for _ in 0..10 {
            rider.update(&Input::default(), &bike, 1.0, 1.0 / 60.0, 1, false);
            if let Some(l) = rider.launch.take() {
                assert_eq!(rider.state, 0x17);
                rider.ragdoll = Ragdoll::start(&mut world, &ty, &rider.channels, Mat4::from_translation(Vec3::Y), l, |_| Vec3::ZERO);
                break;
            }
        }
        assert!(rider.ragdoll.is_some());
        rider.throw(Mat3::IDENTITY, None, &mut rand);
        assert_eq!(rider.state, 0x17);
        for _ in 0..200 {
            rider.update(&Input::default(), &bike, 1.0, 1.0 / 60.0, 1, false);
            assert_eq!(&rider.channels[..3], &[0.0; 3]);
            if rider.state == 0x26 {
                break;
            }
        }
        assert_eq!(rider.state, 0x26);
        rider.reset();
        assert!(rider.ragdoll.is_none() && rider.dropped.len() == 1);
    }

    #[test]
    fn approach_stops_at_the_target() {
        let mut v = Vec3::new(0.0, 0.5, -1.0);
        approach(&mut v, Vec3::Y, 0.4);
        assert_eq!(v, Vec3::new(0.0, 0.9, -0.6));
        approach(&mut v, Vec3::Y, 0.4);
        assert!((v - Vec3::new(0.0, 1.0, -0.2)).length() < 1e-6);
    }

    #[test]
    fn launch_is_the_root_travel_over_the_steps() {
        let clip = Clip {
            frames: 3,
            channels: 3,
            tracks: 3,
            map: vec![0, 1, 2],
            base: vec![0.0; 3],
            scale: vec![0.1; 3],
            data: vec![0, 0, 0, 1, 2, 3, 2, 4, 6],
            ..Default::default()
        };
        assert!((launch(&clip, false) - Vec3::new(0.2, 0.4, 0.6) * 15.0).length() < 1e-4);
        assert!((launch(&clip, true) - Vec3::new(0.2, 0.4, 0.6) * 7.5).length() < 1e-4);
        let held = Clip { flags: 1, ..clip };
        assert!((launch(&held, false) - Vec3::new(0.2, 0.4, 0.6) * 10.0).length() < 1e-4);
    }
}

//! Physical traffic cars (V-07, traffic.md "Physical traffic cars"): a traffic car is a static level object until a
//! contact pair's summed impulse passes its pool's `ImpulseLimit` (√ pool +0x290, the instance's vt+0x78
//! FUN_004DF520 as the props'); it then takes a pooled physics vehicle (FUN_00229C78 → FUN_00217BC8): a rigid body
//! with the model archetype's mass, inertia and gravity, held up by one ray-cast spring per wheel (FUN_002188B0 /
//! FUN_0022DD90) and put to sleep by the props' sleep object. The traffic tick (FUN_00226FD8) poses the car from the
//! body and, once the body sleeps upright, returns the car to the road graph (FUN_00229FC8).

use crate::props::{Sleep, SleepAction};
use crate::vehicle::World;
use glam::{Mat3, Mat4, Quat, Vec3};
use mc3_assets::bnd::{Bound, Shape};
use mc3_assets::traffic::PoolPhysics;
use rapier3d::prelude::*;
use std::collections::HashMap;

/// A wheel object (0x14 bytes, FUN_0022DD70): +0x08 the compression, +0x0C the tyre stretch, +0x10 the skid flag.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    pub compression: f32,
    pub stretch: f32,
    pub skid: bool,
}

/// A wheel ray's hit (FUN_002188B0's batch results at 0x6B7548: point, normal).
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub point: Vec3,
    pub normal: Vec3,
}

/// The car's matrix rows (car +0x40 right, +0x4C up, +0x58 back) and position (+0x64, the model origin).
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub right: Vec3,
    pub up: Vec3,
    pub back: Vec3,
    pub origin: Vec3,
}

impl Frame {
    pub fn of(rotation: Quat, origin: Vec3) -> Frame {
        let m = Mat3::from_quat(rotation);
        Frame { right: m.x_axis, up: m.y_axis, back: m.z_axis, origin }
    }
}

/// The body's accumulators the wheels add to: force (+0x90), torque (+0x9C) and push (+0xC0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Accum {
    pub force: Vec3,
    pub torque: Vec3,
    pub push: Vec3,
}

impl Accum {
    /// FUN_0057A778: a force at a point, with its moment about the centre of mass.
    fn at(&mut self, f: Vec3, point: Vec3, com: Vec3) {
        self.force += f;
        self.torque += (point - com).cross(f);
    }

    /// Body vt+0x34 FUN_0057B428 → FUN_002450F0: adds `d` to the push unless the push already covers it along `d`,
    /// else the uncovered fraction.
    fn push(&mut self, d: Vec3) {
        let along = self.push.dot(d);
        if along <= 0.0 {
            self.push += d;
        } else {
            let dd = d.length_squared();
            if along < dd {
                self.push += d * (1.0 - along / dd);
            }
        }
    }
}

/// FUN_00224BA8 (no trailer): the static load per wheel, W / n.
fn static_load(p: &PoolPhysics) -> f32 {
    p.weight / p.wheels.len().max(1) as f32
}

/// The wheel's base point (FUN_002188B0): the model wheel position's x / z on the car's axes (its y is ignored).
pub fn wheel_point(frame: &Frame, wheel: [f32; 3]) -> Vec3 {
    frame.right * wheel[0] + frame.back * wheel[2] + frame.origin
}

/// The tyre smoke's points and system velocities (`TrafficBodies::tyre_smoke`): the first four wheels with the skid
/// flag, at the model wheel position (all three axes) through the car's frame, 0.3 × the body's velocity there.
pub fn tyre_smoke(frame: &Frame, com: Vec3, linvel: Vec3, angvel: Vec3, wheels: &[Wheel], positions: &[[f32; 3]]) -> Vec<(Vec3, Vec3)> {
    wheels
        .iter()
        .zip(positions)
        .take(4)
        .filter(|(w, _)| w.skid)
        .map(|(_, p)| {
            let at = frame.right * p[0] + frame.up * p[1] + frame.back * p[2] + frame.origin;
            (at, (linvel + angvel.cross(at - com)) * 0.3)
        })
        .collect()
}

/// The wheel ray (FUN_002188B0): from p + up · 0.5 to p − up · (travel + 0.05).
pub fn wheel_ray(frame: &Frame, p: Vec3, travel: f32) -> (Vec3, Vec3) {
    (p + frame.up * 0.5, p - frame.up * (travel + 0.05))
}

/// The inputs of one wheel's update besides the wheel itself.
pub struct WheelInput<'a> {
    pub phys: &'a PoolPhysics,
    pub frame: Frame,
    /// The body's centre of mass, velocity and spin.
    pub com: Vec3,
    pub linvel: Vec3,
    pub angvel: Vec3,
    /// The wheel's base point and ray hit.
    pub point: Vec3,
    pub hit: Option<Hit>,
    /// A front wheel (i < 2), rolling along the steer index +0x150's direction; a rear one along the car at +0xEC.
    pub front: bool,
    pub steer: u16,
    pub speed: f32,
    pub dt: f32,
}

/// FUN_0022DD90 (no trailer): one wheel's spring, damper and tyre forces into `acc`.
pub fn wheel(w: &mut Wheel, i: &WheelInput, acc: &mut Accum) {
    let (p, f) = (i.phys, &i.frame);
    let travel = p.travel;
    let Some(hit) = i.hit else {
        if 0.0 < w.compression {
            w.compression -= f.up.y * i.dt;
        }
        w.skid = false;
        w.compression = w.compression.clamp(-travel, travel);
        return;
    };
    // The body's velocity at the hit (vt+0x40 FUN_0057B868), less the wheel's rolling.
    let mut v = i.linvel + i.angvel.cross(hit.point - i.com);
    if i.front {
        let (s, c) = (f32::from(i.steer & 0x7F) * (std::f32::consts::PI / 64.0)).sin_cos();
        let roll = f.right * s + f.back * c;
        v -= roll * v.dot(roll);
    } else {
        v += f.back * i.speed;
    }
    let n = hit.normal;
    let u = v.cross(n).cross(n);
    // The spring and damper along the normal, plus the static load on y.
    let x0 = w.compression;
    let x = f.up.dot(hit.point - i.point);
    w.compression = x;
    let xdot = if x0 == 0.0 { 0.0 } else { (x - x0) / i.dt };
    let mut force = n * (f.up.dot(n) * (p.spring * x + p.damper * xdot));
    force.y += static_load(p);
    // Linear at the centre of mass; the moment about the car's origin lifted by up.y · +0x2A0.
    acc.force += force;
    let lever = hit.point - f.origin + f.up * (f.up.y * p.sim_height);
    acc.torque += lever.cross(force);
    if travel < x {
        acc.push(n * (x - travel));
    }
    // The tyre: a spring on the stretch |u| · dt, held at grip · stretch past the stretch limit.
    let s0 = w.stretch;
    let mut s = u.length() * i.dt;
    w.skid = false;
    if p.stretch < s {
        s = p.grip * p.stretch;
        w.skid = true;
    } else if s < -p.stretch {
        s = -p.grip * p.stretch;
        w.skid = true;
    }
    w.stretch = s;
    let mag = f.up.y * (s * p.tire_spring - (s - s0) / i.dt * p.tire_damper);
    let dir = u.try_normalize().unwrap_or(Vec3::ZERO);
    acc.at(dir * mag, hit.point, i.com);
    w.compression = w.compression.clamp(-travel, travel);
}

/// A `type: geometry` bound's collider. The reader (GEOMETRY → FUN_00478790) builds the type-3 polygon bound
/// (vtable 0x633010), whose tests walk its polygons one by one (vt+0x6C FUN_00491AD0, vt+0x68 FUN_00492230), so its
/// surface is the polygon set. When the polygons close (every edge shared by two) and every vertex lies on or behind
/// every polygon's plane, they bound a convex solid and its hull is the same surface. Otherwise the polygons
/// themselves, fan-split into triangles in a compound, as Rapier collides no moving trimesh with the city's: concave
/// sets (the flatbed and snowplow by up to 0.53 m, 1,980 race prop pieces), open shells (the train and tram boxes
/// without a bottom) and flat ones (the single-quad garage doors). `polygons` are vertex-index lists. Also the
/// props' type-3 shapes (GU-82).
pub fn geometry(vertices: &[Vec3], polygons: &[&[u32]]) -> Option<ColliderBuilder> {
    let corners = |p: &[u32]| p.iter().map(|&i| vertices[i as usize]).collect::<Vec<_>>();
    // Newell normals; the reader drops polygons whose normal is not unit (|n|² < 0.9), i.e. the degenerate ones.
    let planes: Vec<(Vec3, Vec3)> = polygons
        .iter()
        .filter_map(|p| {
            let c = corners(p);
            let n = (0..c.len()).fold(Vec3::ZERO, |n, i| n + c[i].cross(c[(i + 1) % c.len()]));
            n.try_normalize().map(|n| (n, c[0]))
        })
        .collect();
    let convex = planes.iter().all(|&(n, o)| {
        let side = vertices.iter().map(|v| n.dot(*v - o));
        let (lo, hi) = side.fold((0.0f32, 0.0f32), |(lo, hi), d| (lo.min(d), hi.max(d)));
        lo > -1e-3 || hi < 1e-3
    });
    // Closed: every edge used by exactly two polygons (a flat set or an open shell is not).
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for p in polygons {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let closed = !edges.is_empty() && edges.values().all(|&n| n == 2);
    if let Some(hull) = (convex && closed).then(|| ColliderBuilder::convex_hull(vertices)).flatten() {
        return Some(hull);
    }
    let mut parts = Vec::new();
    for p in polygons {
        let c = corners(p);
        for k in 1..c.len().saturating_sub(1) {
            if (c[k] - c[0]).cross(c[k + 1] - c[0]).length_squared() > 1e-12 {
                parts.push((Pose::IDENTITY, SharedShape::triangle(c[0], c[k], c[k + 1])));
            }
        }
    }
    (!parts.is_empty()).then(|| ColliderBuilder::compound(parts))
}

/// The traffic bound's colliders (bnd.rs): boxes as cuboids about their centroid, capsules along y, geometry as its
/// polygons (`geometry`), composites as their children placed by their matrices.
pub fn colliders(bound: &Bound) -> Vec<ColliderBuilder> {
    fn walk(b: &Bound, at: Pose, out: &mut Vec<ColliderBuilder>) {
        let shape = match &b.shape {
            Shape::Box { size } => Some(ColliderBuilder::cuboid(size.x * 0.5, size.y * 0.5, size.z * 0.5).position(at * Pose::from_parts(b.centroid, Quat::IDENTITY))),
            Shape::Hotdog { length, radius } => Some(ColliderBuilder::capsule_y(length * 0.5, *radius).position(at * Pose::from_parts(b.centroid, Quat::IDENTITY))),
            Shape::Geometry { vertices, polygons } => {
                let polygons: Vec<&[u32]> = polygons.iter().map(|p| p.vertices.as_slice()).collect();
                geometry(vertices, &polygons).map(|c| c.position(at))
            }
            Shape::Composite { children } => {
                for (child, m) in children {
                    let rot = Quat::from_mat3(&Mat3::from_cols(m[0], m[1], m[2]).transpose()).normalize();
                    walk(child, at * Pose::from_parts(m[3], rot), out);
                }
                None
            }
        };
        out.extend(shape);
    }
    let mut out = Vec::new();
    walk(bound, Pose::IDENTITY, &mut out);
    out
}

/// FUN_004DC6F0 / FUN_004DD178(pair, 1): whether two traffic cars' bounds touch, each placed at (rotation, origin).
pub fn bounds_touch(a: &Bound, pa: (Quat, Vec3), b: &Bound, pb: (Quat, Vec3)) -> bool {
    fn parts(bound: &Bound, (r, t): (Quat, Vec3)) -> Vec<(Pose, SharedShape)> {
        let at = Pose::from_parts(t, r);
        let mut out = Vec::new();
        for c in colliders(bound) {
            let c = c.build();
            let pose = at * *c.position();
            match c.shape().as_compound() {
                Some(k) => out.extend(k.shapes().iter().map(|(p, s)| (pose * *p, s.clone()))),
                None => out.push((pose, c.shared_shape().clone())),
            }
        }
        out
    }
    let (a, b) = (parts(a, pa), parts(b, pb));
    a.iter().any(|(p, s)| b.iter().any(|(q, t)| rapier3d::parry::query::intersection_test(p, s.as_ref(), q, t.as_ref()).is_ok_and(|r| r.intersecting)))
}

/// One traffic car's body.
struct Body {
    handle: RigidBodyHandle,
    /// The car's spawn stamp, so a reused slot gets a new body.
    stamp: u64,
    pool: usize,
    /// Physical (the pooled vehicle, +0x148 set) with its wheels and sleep object, else a moving static object.
    physical: Option<(Vec<Wheel>, Sleep)>,
    /// While frozen or asleep: the pose it is held at after each step.
    held: Option<Pose>,
    /// Vehicle +0x2B0 (0 at FUN_00217BC8).
    time: f32,
}

/// A traffic car as the bodies see it (`CityTraffic::bodies`).
pub struct CarPose {
    pub slot: usize,
    pub stamp: u64,
    pub pool: usize,
    pub matrix: Mat4,
    pub velocity: Vec3,
    pub physical: bool,
    pub steer: u16,
    pub speed: f32,
    /// +0x15B, Roar's flag ([`roar_velocity`]).
    pub roar: bool,
}

/// FUN_00217A88, the velocity a vehicle set-up FUN_00217BC8 gives the body: the car's (`v`), and with Roar's +0x15B
/// set: below 4.47 m/s (|v|² < 19.980898) the matrix's z row × −4.47 with speed +0xEC = 11.175 (FUN_00229418), else
/// below 22.35 m/s (|v|² < 499.52252) the same velocity with speed |v| + 11.175. Returns the velocity and the new
/// speed, if any.
pub fn roar_velocity(v: Vec3, z_row: Vec3) -> (Vec3, Option<f32>) {
    let s = v.length_squared();
    if s < 19.980898 {
        (z_row * -4.47, Some(11.175))
    } else if s < 499.52252 {
        (v, Some(s.sqrt() + 11.175))
    } else {
        (v, None)
    }
}

/// One contact pair of a traffic car, as FUN_001D4628 reads it ([`TrafficBodies::spark_pairs`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SparkPair {
    pub slot: usize,
    pub points: Vec<Vec3>,
    pub normal: Vec3,
    pub v_self: Vec3,
    pub v_other_point: Vec3,
    pub v_other: Vec3,
    pub has_other: bool,
    pub up_y: f32,
}

/// FUN_001D4628(−100000, pair, …) from the traffic contact callback FUN_00227FC8 (0x2286EC, every pair but the
/// trailer's hitch, which the port lacks): nothing when the first contact point is over 300 m from the eye
/// (DAT_70000640); the roof sparks with the car's up row y below 0.3; the scrape sparks when the graph velocity
/// (FUN_0022AAE0, less the other body's velocity when there is one) scrapes along the normal
/// ([`crate::sparks::scraping`]). Constants [`crate::sparks::TRAFFIC_CONTACT`].
pub fn contact_sparks(p: &SparkPair, graph_velocity: Vec3, eye: Vec3, rng: &mut crate::sound::GameRand) -> Vec<crate::sparks::Scatter> {
    let Some(&first) = p.points.first() else { return Vec::new() };
    if 300.0 < eye.distance(first) {
        return Vec::new();
    }
    let rule = crate::sparks::TRAFFIC_CONTACT;
    let dt = crate::carsim::wheel::DT;
    let mut out = Vec::new();
    if p.up_y < 0.3 {
        out.extend(rule.roof(&p.points, p.v_self, dt));
    }
    let rel = if p.has_other { graph_velocity - p.v_other } else { graph_velocity };
    if crate::sparks::scraping(rel, p.normal) {
        out.extend(rule.scrape(&p.points, p.v_self, p.v_other_point, dt, rng));
    }
    out
}

/// What a physical car's tick reports back to the traffic (FUN_00226FD8).
pub struct Report {
    pub slot: usize,
    pub rotation: Quat,
    pub origin: Vec3,
    pub velocity: Vec3,
    /// The body's sleep state is 2 (asleep); `still` when it is 0 or 2 (frozen or asleep).
    pub asleep: bool,
    pub still: bool,
    /// Vehicle +0x2B0: seconds its wheels have run (FUN_002188B0 adds dt each awake step).
    pub time: f32,
}

/// The traffic cars' bodies, per pool its physics constants and colliders.
pub struct TrafficBodies {
    pools: Vec<Option<(PoolPhysics, Bound)>>,
    /// By slot, in slot order: the removals, the contact and report lists and so Rapier's handles and solver order
    /// follow the slots, not a hash order, which a replay must meet again (X-22).
    bodies: std::collections::BTreeMap<usize, Body>,
    /// Forces and torques added between steps (Roar's push, FUN_0057AFB0 / FUN_0057B018..): the body's accumulators,
    /// taken by the next step's integration.
    pending: HashMap<usize, (Vec3, Vec3)>,
}

fn kinematic_groups() -> InteractionGroups {
    crate::props::inactive_groups()
}

impl TrafficBodies {
    pub fn new(pools: Vec<Option<(PoolPhysics, Bound)>>) -> TrafficBodies {
        TrafficBodies { pools, bodies: std::collections::BTreeMap::new(), pending: HashMap::new() }
    }

    pub fn remove_all(&mut self, world: &mut World) {
        for (_, b) in std::mem::take(&mut self.bodies) {
            world.physics.remove_body(b.handle);
        }
    }

    /// Before a step: a body for every car (removed with the car), the static ones moved to the car's pose (their
    /// velocity is the car's, the instance's vt+0x20 FUN_0022A1F0); the physical ones' wheels (FUN_002188B0, after
    /// the previous step's solve) and sleep objects (FUN_004E9820, which sees those forces and the contact impulses).
    pub fn pre_step(&mut self, world: &mut World, cars: &[CarPose]) {
        let live: HashMap<usize, &CarPose> = cars.iter().map(|c| (c.slot, c)).collect();
        let gone: Vec<usize> = self.bodies.iter().filter(|(k, b)| live.get(k).is_none_or(|c| c.stamp != b.stamp)).map(|(&k, _)| k).collect();
        for k in gone {
            if let Some(b) = self.bodies.remove(&k) {
                world.physics.remove_body(b.handle);
            }
        }
        let dt = world.physics.integration_parameters.dt;
        for c in cars {
            let Some(Some((phys, bound))) = self.pools.get(c.pool) else { continue };
            let (_, r, t) = c.matrix.to_scale_rotation_translation();
            if !self.bodies.contains_key(&c.slot) {
                let body = RigidBodyBuilder::kinematic_position_based()
                    .can_sleep(false)
                    .pose(Pose::from_parts(t, r))
                    .gravity_scale(phys.gravity)
                    .additional_mass_properties(MassProperties::new(Vec3::new(0.0, phys.cg_height, 0.0), phys.mass, Vec3::from(phys.inertia)));
                let handle = world.physics.insert_body(body);
                let friction = bound.materials.first().and_then(|m| m.friction).unwrap_or(0.5);
                let elasticity = bound.materials.first().and_then(|m| m.elasticity).unwrap_or(0.0);
                for col in colliders(bound) {
                    let col = col
                        .density(0.0)
                        .friction(friction)
                        .restitution(elasticity)
                        .friction_combine_rule(CoefficientCombineRule::Multiply)
                        .restitution_combine_rule(CoefficientCombineRule::Multiply)
                        .collision_groups(kinematic_groups());
                    world.physics.insert_collider(col, Some(handle));
                }
                self.bodies.insert(c.slot, Body { handle, stamp: c.stamp, pool: c.pool, physical: None, held: None, time: 0.0 });
            }
            let b = self.bodies.get_mut(&c.slot).expect("inserted");
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let (rot, origin, com, linvel, angvel) = (*body.rotation(), body.translation(), body.center_of_mass(), body.linvel(), body.angvel());
            let pose = Sleep::pose(body);
            let (j, jw) = crate::props::contact_impulse(world, body, com);
            let handle = b.handle;
            let Some((wheels, sleep)) = &mut b.physical else {
                if let Some(body) = world.physics.bodies.get_mut(handle) {
                    body.set_next_kinematic_position(Pose::from_parts(t, r));
                }
                continue;
            };
            let mass = phys.mass.max(1e-6);
            if sleep.state != 1 {
                // Frozen or asleep: no wheels (FUN_004F24E8 skips a record whose sleep object is not awake), no
                // integration; the impulses alone can wake it.
                let action = sleep.update(Vec3::ZERO, Vec3::ZERO, j / mass, j / mass, Vec3::ZERO, pose);
                apply_sleep(world, handle, &mut b.held, action, phys, rot, j / mass, jw);
                continue;
            }
            // The wheels, from the body as the last step left it.
            let frame = Frame::of(rot, origin);
            let mut acc = Accum::default();
            if 0.0 < frame.up.y {
                let filter = QueryFilter::default().exclude_rigid_body(handle);
                for (k, w) in wheels.iter_mut().enumerate() {
                    let point = wheel_point(&frame, phys.wheels[k]);
                    let (from, to) = wheel_ray(&frame, point, phys.travel);
                    let len = (to - from).length();
                    let dir = (to - from) / len;
                    let hit = world.physics.cast_ray_and_get_normal(&Ray::new(from, dir), len, true, filter).map(|(_, h)| Hit { point: from + dir * h.time_of_impact, normal: h.normal });
                    let input = WheelInput { phys, frame, com, linvel, angvel, point, hit, front: k < 2, steer: c.steer, speed: c.speed, dt };
                    wheel(w, &input, &mut acc);
                }
            }
            b.time += dt;
            // The sleep test with this step's forces (the wheels and gravity), the contact impulses and the wheels'
            // push (+0xC0; +0xD8 is 0 there, FUN_005792E0 clears it after each integration).
            let gravity = world.physics.gravity * phys.gravity * phys.mass;
            let dv = ((acc.force + gravity) * dt + j) / mass;
            let action = sleep.update(linvel, angvel, dv, j / mass, acc.push, pose);
            if let Some(body) = world.physics.bodies.get_mut(handle) {
                body.reset_forces(false);
                body.reset_torques(false);
                body.add_force(acc.force, true);
                body.add_torque(acc.torque, true);
                if let Some((f, t)) = self.pending.remove(&c.slot) {
                    body.add_force(f, true);
                    body.add_torque(t, true);
                }
                // The integration (FUN_00579870 → FUN_0057C610) moves the body by the push and clears it: a position
                // shift, not a velocity.
                if acc.push != Vec3::ZERO {
                    let t = body.translation() + acc.push;
                    body.set_translation(t, true);
                }
            }
            apply_sleep(world, handle, &mut b.held, action, phys, rot, dv, jw);
        }
        self.pending.clear();
    }

    /// Adds a force and a torque to the body of the car in `slot` for its next awake step (GU-139: a push on a frozen
    /// or asleep body is dropped).
    pub fn push(&mut self, slot: usize, force: Vec3, torque: Vec3) {
        let e = self.pending.entry(slot).or_default();
        e.0 += force;
        e.1 += torque;
    }

    /// The body of a car, by slot (`CarPose::slot`).
    pub fn handle(&self, slot: usize) -> Option<RigidBodyHandle> {
        self.bodies.get(&slot).map(|b| b.handle)
    }

    /// Every car's body (the contact hooks' type-6 side).
    pub fn handles(&self) -> Vec<RigidBodyHandle> {
        self.bodies.values().map(|b| b.handle).collect()
    }

    /// The slot of a body, and whether it is physical (an active level object, FUN_002C4720's both-records test).
    pub fn slot_of(&self, h: RigidBodyHandle) -> Option<(usize, bool)> {
        self.bodies.iter().find(|(_, b)| b.handle == h).map(|(&s, b)| (s, b.physical.is_some()))
    }

    /// A physical car's wheel compressions (wheel +0x08), by body slot; None for a static or missing body.
    pub fn compressions(&self, slot: usize) -> Option<Vec<f32>> {
        self.bodies.get(&slot)?.physical.as_ref().map(|(w, _)| w.iter().map(|w| w.compression).collect())
    }

    /// After the step(s): frozen and sleeping cars back at their held poses and at rest.
    pub fn hold(&self, world: &mut World) {
        for b in self.bodies.values() {
            let Some(pose) = b.held else { continue };
            if let Some(body) = world.physics.bodies.get_mut(b.handle) {
                body.set_position(pose, false);
                body.set_linvel(Vec3::ZERO, false);
                body.set_angvel(Vec3::ZERO, false);
            }
        }
    }

    /// After a step: every static car whose summed contact impulse with one other body passes √ pool +0x290 becomes
    /// physical (FUN_00229988 → FUN_00229C78; FUN_00229988 clears +0x15B first, so FUN_00217A88 gives the body the
    /// car's velocity; the caller clears the car's flag, `CityTraffic::clear_roar`).
    /// Returns the slots that did, so the caller solves the step again.
    pub fn activate(&mut self, world: &mut World, cars: &[CarPose]) -> Vec<usize> {
        let mut out = Vec::new();
        for c in cars.iter().filter(|c| !c.physical) {
            let Some(b) = self.bodies.get_mut(&c.slot).filter(|b| b.physical.is_none() && b.stamp == c.stamp) else { continue };
            let Some(Some((phys, _))) = self.pools.get(b.pool) else { continue };
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let limit = phys.impulse_sq.max(0.0).sqrt();
            let Some(j) = crate::props::pair_impulses(world, body).iter().map(|(_, j)| j.length()).find(|&j| limit < j) else { continue };
            log::debug!("traffic car {} physical: pair impulse {j:.0} > {limit:.0} N·s", c.slot);
            b.physical = Some((vec![Wheel::default(); phys.wheels.len()], Sleep::new(Sleep::pose(body))));
            b.time = 0.0;
            let handle = b.handle;
            if let Some(body) = world.physics.bodies.get_mut(handle) {
                body.set_body_type(RigidBodyType::Dynamic, true);
                body.set_linvel(c.velocity, true);
                body.set_angvel(Vec3::ZERO, true);
            }
            crate::props::set_groups(world, handle, crate::props::awake_groups());
            out.push(c.slot);
        }
        out
    }

    /// The contact callback's input (the instance's vt+0x54 FUN_00227FC8, per contact pair after the solve): each
    /// car's summed impulse with each other body (FUN_004A3B30), whether that body is `player`, the contact point,
    /// and the other body's slot when it is a traffic car.
    pub fn contacts(&self, world: &World, player: Option<RigidBodyHandle>) -> Vec<(usize, f32, bool, Vec3, Option<usize>)> {
        let mut out = Vec::new();
        for (&slot, b) in &self.bodies {
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            for (other, j, point) in crate::props::pair_contacts(world, body) {
                // The other body's traffic slot, for the type-6 test (FUN_00227FC8's knock).
                let car = other.and_then(|h| self.bodies.iter().find(|(_, o)| o.handle == h).map(|(&s, _)| s));
                out.push((slot, j.length(), other.is_some() && other == player, point, car));
            }
        }
        out
    }

    /// FUN_001D4628's input for every contact pair of every car (after the solve, as [`Self::contacts`]): the slot, the
    /// contact points on the car's side (contact +0x20, world), the contacts' normal (summed, normalised, pointing from
    /// the car to the other), the car body's velocity at the first point (its vt+0x40) and the other body's there,
    /// the other body's velocity (its entity +0x40; 0 without one) and the car matrix's up row y (+0x50).
    pub fn spark_pairs(&self, world: &World) -> Vec<SparkPair> {
        let mut out = Vec::new();
        for (&slot, b) in &self.bodies {
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let up_y = (*body.rotation() * Vec3::Y).y;
            for &col in body.colliders() {
                for pair in world.physics.narrow_phase.contact_pairs_with(col) {
                    if !pair.has_any_active_contact() {
                        continue;
                    }
                    let first = pair.collider1 == col;
                    let other = if first { pair.collider2 } else { pair.collider1 };
                    let (Some(co), Some(oc)) = (world.physics.colliders.get(col), world.physics.colliders.get(other)) else { continue };
                    let mut points = Vec::new();
                    let mut normal = Vec3::ZERO;
                    for m in pair.manifolds() {
                        normal += if first { m.data.normal } else { -m.data.normal };
                        for p in &m.points {
                            points.push(co.position().transform_point(if first { p.local_p1 } else { p.local_p2 }));
                        }
                    }
                    if points.is_empty() {
                        continue;
                    }
                    let other_body = oc.parent();
                    out.push(SparkPair {
                        slot,
                        normal: normal.normalize_or_zero(),
                        v_self: world.point_velocity_before(b.handle, points[0]),
                        v_other_point: other_body.map_or(Vec3::ZERO, |h| world.point_velocity_before(h, points[0])),
                        v_other: other_body.map_or(Vec3::ZERO, |h| world.linvel_before(h)),
                        has_other: other_body.is_some(),
                        up_y,
                        points,
                    });
                }
            }
        }
        out
    }

    /// Makes the car in `slot` physical whatever the impulse (FUN_0021DC08 → FUN_00229C78: an Agro strike, Roar's push,
    /// a braking car's touch); false when it has no body or is physical already. The body takes FUN_00217A88's
    /// velocity (Roar's rule with +0x15B set).
    pub fn force(&mut self, world: &mut World, car: &CarPose) -> bool {
        let Some(b) = self.bodies.get_mut(&car.slot).filter(|b| b.physical.is_none() && b.stamp == car.stamp) else { return false };
        let Some(Some((phys, _))) = self.pools.get(b.pool) else { return false };
        let Some(body) = world.physics.bodies.get(b.handle) else { return false };
        b.physical = Some((vec![Wheel::default(); phys.wheels.len()], Sleep::new(Sleep::pose(body))));
        b.time = 0.0;
        let handle = b.handle;
        let velocity = if car.roar { roar_velocity(car.velocity, car.matrix.z_axis.truncate()).0 } else { car.velocity };
        if let Some(body) = world.physics.bodies.get_mut(handle) {
            body.set_body_type(RigidBodyType::Dynamic, true);
            body.set_linvel(velocity, true);
            body.set_angvel(Vec3::ZERO, true);
        }
        crate::props::set_groups(world, handle, crate::props::awake_groups());
        true
    }

    /// After the step(s): the physical cars' poses, velocities and sleep states for the traffic tick.
    pub fn reports(&self, world: &World) -> Vec<Report> {
        self.bodies
            .iter()
            .filter_map(|(&slot, b)| {
                let (_, sleep) = b.physical.as_ref()?;
                let body = world.physics.bodies.get(b.handle)?;
                Some(Report { slot, rotation: *body.rotation(), origin: body.translation(), velocity: body.linvel(), asleep: sleep.state == 2, still: sleep.state != 1, time: b.time })
            })
            .collect()
    }

    /// FUN_00215B70's input for the car in `slot`: None unless physical, else the body's speed when a wheel's skid flag
    /// is set (wheel +0x10, the first found), 0 otherwise.
    pub fn skid_speed(&self, world: &World, slot: usize) -> Option<f32> {
        let b = self.bodies.get(&slot)?;
        let (wheels, _) = b.physical.as_ref()?;
        let body = world.physics.bodies.get(b.handle)?;
        Some(if wheels.iter().any(|w| w.skid) { body.linvel().length() } else { 0.0 })
    }

    /// The tyre smoke's emitter settings (FUN_00226FD8 at 0x227580..0x2276B4) for the car in `slot`: for each of the
    /// first four wheels whose skid flag (+0x10) is set, the model wheel position (+0x36C + 0xC·i) through the car's
    /// matrix (+0x40.., the body's pose) and 0.3 × the body's velocity at that point (FUN_004DB650).
    pub fn tyre_smoke(&self, world: &World, slot: usize) -> Vec<(Vec3, Vec3)> {
        let Some(b) = self.bodies.get(&slot) else { return Vec::new() };
        let (Some((wheels, _)), Some(Some((phys, _))), Some(body)) = (&b.physical, self.pools.get(b.pool), world.physics.bodies.get(b.handle)) else {
            return Vec::new();
        };
        let frame = Frame::of(*body.rotation(), body.translation());
        tyre_smoke(&frame, body.center_of_mass(), body.linvel(), body.angvel(), wheels, &phys.wheels)
    }

    /// FUN_00229FC8's release: the vehicle back to the pool, the car a static object again at its pose.
    pub fn release(&mut self, world: &mut World, slot: usize) {
        let Some(b) = self.bodies.get_mut(&slot) else { return };
        b.physical = None;
        b.held = None;
        let handle = b.handle;
        if let Some(body) = world.physics.bodies.get_mut(handle) {
            body.set_body_type(RigidBodyType::KinematicPositionBased, true);
            body.set_linvel(Vec3::ZERO, false);
            body.set_angvel(Vec3::ZERO, false);
            body.reset_forces(false);
            body.reset_torques(false);
        }
        crate::props::set_groups(world, handle, kinematic_groups());
    }
}

/// The sleep object's transitions on a physical car's body (as the props' `pre_step`): frozen or asleep stops it and
/// holds it in place (gravity off); a wake integrates it again from rest with the impulses (momentum `dv` · mass,
/// angular momentum `jw` through the archetype's body-frame inertia).
#[allow(clippy::too_many_arguments)]
fn apply_sleep(world: &mut World, h: RigidBodyHandle, held: &mut Option<Pose>, action: SleepAction, phys: &PoolPhysics, rot: Quat, dv: Vec3, jw: Vec3) {
    let Some(body) = world.physics.bodies.get_mut(h) else { return };
    match action {
        SleepAction::None => {}
        SleepAction::Freeze | SleepAction::Deactivate => {
            body.set_linvel(Vec3::ZERO, false);
            body.set_angvel(Vec3::ZERO, false);
            body.set_gravity_scale(0.0, false);
            body.reset_forces(false);
            body.reset_torques(false);
            *held = Some(*body.position());
        }
        SleepAction::Wake => {
            let inertia = Vec3::from(phys.inertia).max(Vec3::splat(1e-6));
            body.set_gravity_scale(phys.gravity, false);
            body.set_linvel(dv, true);
            body.set_angvel(rot * ((rot.inverse() * jw) / inertia), true);
            *held = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FUN_001D4628: out of range beyond 300 m; roof sparks only on a car lying over; scrape sparks from the graph
    /// velocity against the other body's.
    #[test]
    fn roars_velocity_rule() {
        // Below 4.47 m/s: −4.47 × the z row (forward × 4.47) at speed 11.175; below 22.35 m/s the velocity with speed
        // |v| + 11.175; faster, unchanged.
        let z = Vec3::new(0.0, 0.0, 1.0);
        assert_eq!(roar_velocity(Vec3::new(0.0, 0.0, -2.0), z), (Vec3::new(0.0, 0.0, -4.47), Some(11.175)));
        let (v, s) = roar_velocity(Vec3::new(10.0, 0.0, 0.0), z);
        assert_eq!((v, s), (Vec3::new(10.0, 0.0, 0.0), Some(21.175)));
        assert_eq!(roar_velocity(Vec3::new(30.0, 0.0, 0.0), z), (Vec3::new(30.0, 0.0, 0.0), None));
    }

    #[test]
    fn traffic_contact_sparks() {
        let pair = SparkPair {
            slot: 0,
            points: vec![Vec3::new(0.0, 0.5, 0.0)],
            normal: Vec3::X,
            v_self: Vec3::new(0.0, 0.0, 10.0),
            v_other_point: Vec3::ZERO,
            v_other: Vec3::ZERO,
            has_other: false,
            up_y: 1.0,
        };
        let mut rng = crate::sound::GameRand::new(9);
        let along = Vec3::new(0.0, 0.0, 10.0);
        let s = contact_sparks(&pair, along, Vec3::ZERO, &mut rng);
        assert_eq!(s.len(), 1, "upright: only the scrape");
        assert_eq!(s[0].count, 6);
        assert!(contact_sparks(&pair, along, Vec3::new(400.0, 0.0, 0.0), &mut rng).is_empty());
        assert!(contact_sparks(&pair, Vec3::new(10.0, 0.0, 0.0), Vec3::ZERO, &mut rng).is_empty(), "head on");
        // Another body moving with the car: no relative speed, no scrape.
        let with = SparkPair { has_other: true, v_other: along, ..pair.clone() };
        assert!(contact_sparks(&with, along, Vec3::ZERO, &mut rng).is_empty());
        // Lying over: the roof sparks too.
        let over = SparkPair { up_y: 0.2, ..pair };
        let s = contact_sparks(&over, along, Vec3::ZERO, &mut rng);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].count, s[0].velocity), (10, Vec3::new(0.0, 3.0, 10.0)));
    }

    fn civic() -> PoolPhysics {
        let load: f32 = 17583.236 / 4.0;
        let spring = load / 0.1;
        let tire_spring = 2.0 * load / 0.15;
        PoolPhysics {
            grip: 0.5,
            travel: 0.1,
            stretch: 0.15,
            weight: 17583.236,
            spring,
            damper: 2.0 * 0.05 * (spring * load).sqrt(),
            tire_spring,
            tire_damper: 2.0 * 0.05 * (tire_spring * load).sqrt(),
            impulse_sq: 4.0e6,
            cg_height: 0.787,
            sim_height: 0.2187,
            wheels: vec![[-0.726, 0.307, -1.362], [0.726, 0.307, -1.362], [-0.73, 0.307, 1.368], [0.73, 0.307, 1.368]],
            mass: 897.104,
            inertia: [1501.2, 1624.7, 1195.7],
            gravity: 2.0,
        }
    }

    fn level() -> Frame {
        Frame { right: Vec3::X, up: Vec3::Y, back: Vec3::Z, origin: Vec3::ZERO }
    }

    fn input<'a>(p: &'a PoolPhysics, k: usize, hit_y: Option<f32>) -> WheelInput<'a> {
        let frame = level();
        let point = wheel_point(&frame, p.wheels[k]);
        WheelInput {
            phys: p,
            frame,
            com: Vec3::new(0.0, p.cg_height, 0.0),
            linvel: Vec3::ZERO,
            angvel: Vec3::ZERO,
            point,
            hit: hit_y.map(|y| Hit { point: Vec3::new(point.x, y, point.z), normal: Vec3::Y }),
            front: k < 2,
            steer: 0,
            speed: 0.0,
            dt: 1.0 / 60.0,
        }
    }

    /// At rest on flat ground with the wheels' base points on it, each wheel carries W / n: the four hold the body's
    /// weight (mass · gravity · 9.8) with no net torque about the origin's vertical.
    #[test]
    fn the_wheels_carry_the_static_weight() {
        let p = civic();
        let mut acc = Accum::default();
        for k in 0..4 {
            let mut w = Wheel::default();
            wheel(&mut w, &input(&p, k, Some(0.0)), &mut acc);
            assert_eq!(w, Wheel::default());
        }
        assert!((acc.force.y - p.mass * p.gravity * 9.8).abs() < 1.0, "{:?}", acc.force);
        assert!(acc.force.x.abs() < 1e-3 && acc.force.z.abs() < 1e-3);
        assert!(acc.torque.y.abs() < 1e-2, "{:?}", acc.torque);
    }

    /// Compressed by h, a wheel adds k · h; past the travel it also pushes the body out; the compression is held at
    /// ±travel.
    #[test]
    fn compression_springs_and_pushes() {
        let p = civic();
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        wheel(&mut w, &input(&p, 0, Some(0.05)), &mut acc);
        assert!((acc.force.y - (p.spring * 0.05 + p.weight / 4.0)).abs() < 1e-2);
        assert_eq!(acc.push, Vec3::ZERO);
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        wheel(&mut w, &input(&p, 0, Some(0.3)), &mut acc);
        assert!((acc.push.y - 0.2).abs() < 1e-5);
        assert_eq!(w.compression, p.travel);
        // A second push of the same depth is already covered.
        acc.push(Vec3::new(0.0, 0.2, 0.0));
        assert!((acc.push.y - 0.2).abs() < 1e-5);
    }

    /// A sideways slide stretches the tyre, which pulls against it; past `TireStretch` it holds at grip · stretch and
    /// skids. Without a hit the compression relaxes at up.y per second.
    #[test]
    fn the_tyre_resists_sliding() {
        let p = civic();
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        let mut i = input(&p, 2, Some(0.0));
        i.linvel = Vec3::new(3.0, 0.0, 0.0);
        wheel(&mut w, &i, &mut acc);
        assert!((w.stretch - 3.0 / 60.0).abs() < 1e-5 && !w.skid);
        // On the first step the damper term (−(s − s0) / dt · c_t) outweighs the spring; held at the same stretch the
        // spring pulls against the slide.
        let mut acc = Accum::default();
        wheel(&mut w, &i, &mut acc);
        assert!(acc.force.x < 0.0, "{:?}", acc.force);
        let mut w = Wheel::default();
        i.linvel = Vec3::new(30.0, 0.0, 0.0);
        wheel(&mut w, &i, &mut acc);
        assert!(w.skid && (w.stretch - p.grip * p.stretch).abs() < 1e-6);
        // A rear wheel rolling at the car's speed has no slip.
        let mut acc = Accum::default();
        let mut w = Wheel::default();
        i.linvel = Vec3::new(0.0, 0.0, -10.0);
        i.speed = 10.0;
        wheel(&mut w, &i, &mut acc);
        assert_eq!(w.stretch, 0.0);
        let mut w = Wheel { compression: 0.05, ..Wheel::default() };
        wheel(&mut w, &input(&p, 0, None), &mut Accum::default());
        assert!((w.compression - (0.05 - 1.0 / 60.0)).abs() < 1e-6);
    }

    /// 0x227580..0x2276B4: only skidding wheels among the first four smoke, at the full wheel position, with 0.3 ×
    /// the point velocity.
    #[test]
    fn skidding_wheels_smoke_at_their_positions() {
        let p = civic();
        let mut wheels = vec![Wheel::default(); 4];
        wheels[1].skid = true;
        wheels[3].skid = true;
        let frame = Frame { origin: Vec3::new(10.0, 0.0, 0.0), ..level() };
        let pts = tyre_smoke(&frame, Vec3::new(10.0, 0.787, 0.0), Vec3::new(0.0, 0.0, -10.0), Vec3::new(0.0, 1.0, 0.0), &wheels, &p.wheels);
        assert_eq!(pts.len(), 2);
        assert!((pts[0].0 - Vec3::new(10.726, 0.307, -1.362)).length() < 1e-5);
        // ω × r = (0, 1, 0) × (0.726, −0.48, −1.362) = (−1.362, 0, −0.726).
        assert!((pts[0].1 - Vec3::new(-1.362, 0.0, -10.726) * 0.3).length() < 1e-4, "{:?}", pts[0].1);
    }

    #[test]
    fn geometry_is_its_hull_only_when_convex() {
        let poly = |v: &'static [u32]| v;
        let v = vec![Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 2.0), Vec3::new(0.0, 0.0, 2.0), Vec3::new(1.0, 1.0, 1.0), Vec3::new(1.0, -1.0, 1.0)];
        // A pyramid: the floor quad and four sides, closed, every vertex behind every plane.
        let pyramid = [poly(&[0, 1, 2, 3]), poly(&[0, 4, 1]), poly(&[1, 4, 2]), poly(&[2, 4, 3]), poly(&[3, 4, 0])];
        let c = geometry(&v[..5], &pyramid).unwrap().build();
        assert!(c.shape().as_convex_polyhedron().is_some());
        // The floor with a spike above and one below: vertices on both sides of the floor's plane.
        let spikes = [poly(&[0, 1, 2, 3]), poly(&[0, 4, 1]), poly(&[0, 1, 5])];
        let c = geometry(&v, &spikes).unwrap().build();
        assert_eq!(c.shape().as_compound().unwrap().shapes().len(), 4);
        // A single flat quad: its two triangles, not a zero-thickness hull.
        let c = geometry(&v[..4], &[poly(&[0, 1, 2, 3])]).unwrap().build();
        assert_eq!(c.shape().as_compound().unwrap().shapes().len(), 2);
        // The pyramid without its floor: an open shell, its four triangles.
        let c = geometry(&v[..5], &pyramid[1..]).unwrap().build();
        assert_eq!(c.shape().as_compound().unwrap().shapes().len(), 4);
    }

    #[test]
    fn a_box_bound_is_a_cuboid_about_its_centroid() {
        let b = mc3_assets::bnd::parse("version: 1.10\ntype: box\nsize: 2 1 4\ncentroid: 0 0.5 0.1\nmaterials: 1\ntype: BASE\nmtl default {\n\telasticity: 0.1\n\tfriction: 0.5\n}\n").unwrap();
        let c = colliders(&b);
        assert_eq!(c.len(), 1);
        let col = c[0].build();
        assert_eq!(col.position().translation, Vec3::new(0.0, 0.5, 0.1));
        let aabb = col.compute_aabb();
        assert!((aabb.maxs - Vec3::new(1.0, 1.0, 2.1)).length() < 1e-5, "{aabb:?}");
    }

    #[test]
    fn two_cars_bounds_touch_only_when_they_overlap() {
        let b = mc3_assets::bnd::parse("version: 1.10\ntype: box\nsize: 2 1 4\ncentroid: 0 0.5 0\nmaterials: 1\ntype: BASE\nmtl default {\n\telasticity: 0.1\n\tfriction: 0.5\n}\n").unwrap();
        let at = |z: f32| (Quat::IDENTITY, Vec3::new(0.0, 0.0, z));
        // Nose to tail: 4 m long boxes 3.9 m apart overlap, 4.1 m apart do not.
        assert!(bounds_touch(&b, at(0.0), &b, at(3.9)));
        assert!(!bounds_touch(&b, at(0.0), &b, at(4.1)));
        // Turned a quarter round, the second is 2 m long along z: 2.9 m apart overlap.
        let turned = (Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), Vec3::new(0.0, 0.0, 2.9));
        assert!(bounds_touch(&b, at(0.0), &b, turned));
    }
}

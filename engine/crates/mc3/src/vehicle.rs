//! Physics world (city collision) and the player car.
//!
//! Handling: the game's own car simulation (carsim, ported from SLES_537.17) when the car's physics tune is
//! available (`vehicles/<vp>.physics.json`); otherwise the interim Rapier ray-cast vehicle. Rapier integrates the
//! body and resolves collisions with the city in both cases.

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use crate::carsim::car::{CarSim, Inputs};
use crate::carsim::tune::CarTune;
use anyhow::{Context, Result, bail};
use glam::{Mat4, Quat, Vec3};
use mc3_assets::Scene;
use rapier3d::control::{DynamicRayCastVehicleController, WheelTuning};
use rapier3d::prelude::*;

/// Driver inputs, already filtered (0..1 pedals, -1..1 steering; +1 = left).
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub handbrake: bool,
    /// The stunt/lean button (WEIGHT_XFER, controls.md §3 flag 0x1).
    pub stunt: bool,
    /// Controller axis 1 (up/down), −1 (up) .. 1, for air pitch.
    pub stick_y: f32,
    pub reset: bool,
    /// Manual mode (controller flag 0x4) and the SHIFT_UP / SHIFT_DOWN press edges (controls.md 2.4).
    pub manual: bool,
    /// The game's Steering Sensitivity option g (DAT_006E0660): −1..1, default 0 (controls.md 1.4).
    pub sensitivity: f32,
    pub shift_up: bool,
    pub shift_down: bool,
    /// The AI driver's outputs (FUN_00417300 writes car +0x6C..+0x78 directly, bypassing the player controller).
    pub ai: Option<crate::ai_driver::Output>,
    /// CAM_UP (action 11) press edge: the next camera (FUN_00517638).
    pub cam_up: bool,
    /// CAM_UP held (FUN_0050B2A0(…, 11)): ends the cinematic AirRide view (FUN_00517808).
    pub cam_up_held: bool,
    /// A CAM_PAN_LEFT / CAM_PAN_RIGHT (actions 22 / 23) press edge (FUN_0050B3A8): starts the cinematic Hydraulics
    /// view (FUN_00517808). The keyboard map binds neither; the PS2 pad maps do.
    pub cam_pan: bool,
    /// CAM_PAN_LEFT / RIGHT / UP / DOWN (actions 22..25) held: they turn the reverse, look-back and cinematic views
    /// (FUN_00515C80).
    pub cam_pans: [bool; 4],
    /// The controller's bit 0x400 (FUN_0050EB88): the pad's triangle or start newly pressed, past the map: the
    /// pre-race skip.
    pub skip: bool,
    /// LOOKBACK (action 10) held: the reverse camera / the POV looking back (FUN_00515900).
    pub lookback: bool,
    /// HORN (action 17) held: FUN_002D1A78 on the vehicle audio (controls.md §3, bit 0x40).
    pub horn: bool,
    /// HEADLIGHTS (action 16) held: FUN_002F7608 on the car draw object (+0x13E, the high beams; bit 0x2).
    pub headlights: bool,
    /// NITRO (action 8) held: fires the nitro when it can (controls.md §3, flag 0x8).
    pub nitro: bool,
    /// HYDRAULICS held (the press edge is taken by `Car::hydraulics_controls`).
    pub hydraulics: bool,
    /// WHEEL_FRONT_LEFT / FRONT_RIGHT / BACK_LEFT / BACK_RIGHT (actions 36..39) held.
    pub wheels: [bool; 4],
    /// MUSIC_UP / MUSIC_DOWN press edges (FUN_0050E3F8's caller 0x50E37C..: audio events 35 / 34).
    pub music_up: bool,
    pub music_down: bool,
    /// IN_ZONE pressed this frame (flag 0x800, 0x513BF0): toggles the special ability (FUN_00510D10).
    pub in_zone: bool,
}

/// Collision groups: the city (static world), the player car, and placed props. An inactive prop collides only with
/// cars, as the game's inactive prop instances do (they are not simulated until hit); once woken it collides with
/// everything (`props.rs`).
pub const GROUP_CITY: Group = Group::GROUP_1;
pub const GROUP_CAR: Group = Group::GROUP_2;
pub const GROUP_PROP: Group = Group::GROUP_3;
/// A Last Man Out racer once eliminated (FUN_003F8E98 → FUN_002F3860: its archetype's IncludeFlags (+0x14) and the
/// car's +0xBC become 0x800, the old ones kept). Pairs collide when each one's IncludeFlags meet the other's
/// TypeFlags (+0x10; FUN_004E5118, and the ray filter FUN_004E4ED0), so a ghost meets only objects typed 0x800: the
/// city's bounds (0x900, include all, in `<city>_bnd.pck`) and the static props (classes 5 / 6 / 19 / 20, typed
/// 0x810 / 0x910 by their vt+0xA4 FUN_003908F8). Cars (player 8, AI 4), traffic (0x281 / 0x1280 / the default 1),
/// movable props (0x402, 0x400) and other ghosts (a car's type is unchanged) pass through it.
pub const GROUP_GHOST: Group = Group::GROUP_7;
/// The static props (classes 5 / 6 / 19 / 20): typed 0x800 like the city.
pub const GROUP_STATIC_PROP: Group = Group::GROUP_8;
/// The objects besides the city a player camera's type mask 0x300 meets (base tracker +0x264, POV +0x19C; written by
/// the player set-up at 0x514B2C.. for every one): the static props longer than 1 m across the ground (0x910, the
/// 0x100 of FUN_003908F8) and the traffic cars (0x281 / 0x1280), but not a physical 18-wheeler (the default 1). Cars
/// (8 / 4), the small static props (0x810) and the movable ones (0x402 / 0x400) pass.
pub const GROUP_CAMERA: Group = Group::GROUP_10;

/// What a player camera's level tests meet: every object list (the constructors' 0xF in +0x268 / +0x1A0), or with
/// `fixed` the static one alone (the goal probe's & 0xF1), the car's own instance skipped.
fn camera_filter(skip: RigidBodyHandle, fixed: bool) -> QueryFilter<'static> {
    let seen = if fixed { GROUP_CITY | GROUP_STATIC_PROP } else { GROUP_CITY | GROUP_CAMERA };
    QueryFilter::default().exclude_rigid_body(skip).groups(groups(Group::ALL, seen))
}

/// FUN_002F3860's groups for an eliminated car.
pub fn ghost_groups() -> InteractionGroups {
    groups(GROUP_GHOST, GROUP_CITY | GROUP_STATIC_PROP)
}

pub fn groups(memberships: Group, filter: Group) -> InteractionGroups {
    InteractionGroups::new(memberships, filter, InteractionTestMode::And)
}

pub struct World {
    pub physics: PhysicsWorld,
    /// Surface names of the city colliders: a collider's `user_data` indexes this list (from the collision mesh
    /// names, `…#surface=<name>`, exported by `mc3de collision`).
    pub surface_names: Vec<String>,
    /// The awake dynamic bodies' velocities before the last step (linear, angular, centre of mass), taken by
    /// [`World::snapshot`]: the game's collision callback (FUN_004EACC0 → vt+0x4C) runs inside the step's contact
    /// resolution, before integration (FUN_004F24E8), so it sees these.
    pub before: std::collections::HashMap<RigidBodyHandle, (Vec3, Vec3, Vec3)>,
    /// The city colliders' bound: the export makes one mesh per (bound, surface), the game tests a bound's polygons
    /// together (FUN_0048B9C8).
    bounds: std::collections::HashMap<ColliderHandle, usize>,
    /// The bound type byte (+4) of the bodies that are not polygon geometry (3): 1 capsule, 2 box, 16 composite.
    pub bound_types: std::collections::HashMap<RigidBodyHandle, u8>,
    sweep: Sweep,
}

/// The level's broad phase (FUN_004E5118, level vt+0xAC, once a step): the active objects sorted by bounding sphere
/// centre − radius along one axis, every pair called with the lower object first. Overlaps on the axis whose spheres do
/// not meet count as that axis's misses (+0xFC); the axes (+0xF0 the sweep's, +0xF4, +0xF8) are then reordered by misses.
struct Sweep {
    axes: [usize; 3],
    misses: [i32; 3],
    /// Each active body's lower end on the axis the last sweep used.
    low: std::collections::HashMap<RigidBodyHandle, f32>,
}

impl Default for Sweep {
    /// 0x4E0FD8: x, y, z with no misses.
    fn default() -> Sweep {
        Sweep { axes: [0, 1, 2], misses: [0; 3], low: Default::default() }
    }
}

impl Sweep {
    fn step(&mut self, spheres: &[(RigidBodyHandle, Vec3, f32)]) {
        let axis = self.axes[0];
        let mut order: Vec<_> = spheres.iter().map(|&(h, c, r)| (h, c, r, c[axis] - r)).collect();
        order.sort_by(|a, b| a.3.total_cmp(&b.3));
        let mut misses = 0;
        for (i, a) in order.iter().enumerate() {
            for b in &order[i + 1..] {
                if (a.1 - b.1).length_squared() < (a.2 + b.2).powi(2) {
                    continue;
                }
                // The pair that ends the row is counted too (0x4E53BC is before the test at 0x4E53C8).
                misses += 1;
                if a.1[axis] + a.2 < b.3 {
                    break;
                }
            }
        }
        self.low = order.iter().map(|o| (o.0, o.3)).collect();
        self.misses[axis] = misses;
        for k in [1, 2] {
            let m = &mut self.misses[self.axes[k]];
            *m -= *m >> 5;
        }
        for k in [0, 1, 0] {
            if self.misses[self.axes[k + 1]] < self.misses[self.axes[k]] {
                self.axes.swap(k, k + 1);
            }
        }
    }
}

/// FUN_002390A8 for a polygon of three or four corners: a sphere against a one-sided polygon of front normal `n`: (the normal, the depth).
/// Beyond the radius from the plane on either side nothing. Over the face the polygon's normal with depth r − d, so a
/// centre behind it is pushed out to the front (r + |d|); beside an edge the direction from the edge, only for a
/// centre in front; past a corner the direction from the corner.
pub fn sphere_polygon(centre: Vec3, radius: f32, t: &[Vec3], n: Vec3) -> Option<(Vec3, f32)> {
    let d = n.dot(centre - t[0]);
    if radius < d.abs() {
        return None;
    }
    let unit = |v: Vec3, d2: f32| if 1e-6 < d2 { v / d2.sqrt() } else { n };
    // Per edge: 1 the inner side, 0 beside it (but behind), −1 before its start, −2 past its end.
    let k = t.len().min(4);
    let mut side = [0i32; 4];
    for i in 0..k {
        let (a, b) = (t[i], t[(i + 1) % k]);
        let e = b - a;
        if 0.0 <= n.cross(e).dot(centre - a) {
            side[i] = 1;
        } else if e.dot(centre - a) < 0.0 {
            side[i] = -1;
        } else if 0.0 < e.dot(centre - b) {
            side[i] = -2;
        } else if 0.0 < d {
            let v = centre - (a + e * (e.dot(centre - a) / e.length_squared()));
            let d2 = v.length_squared();
            return (d2 <= radius * radius).then(|| (unit(v, d2), radius - d2.sqrt()));
        }
    }
    if side[..k].iter().all(|&s| s == 1) {
        return Some((n, radius - d));
    }
    let i = (0..k).find(|&i| side[i] != side[(i + 1) % k] && (side[i] == -2 || side[(i + 1) % k] == -1))?;
    let v = centre - t[(i + 1) % k];
    let d2 = v.length_squared();
    (d2 <= radius * radius).then(|| (unit(v, d2), if 1e-6 < d2 { radius - d2.sqrt() } else { radius }))
}

/// FUN_0048B9C8 over a triangle collider (the city's meshes, `traffic_body::geometry`'s compounds): the hit whose
/// |depth − r| is least, the first of equals. The outer None: not a polygon collider. A four-cornered polygon is
/// split (0, 1, 2), (0, 2, 3) into two triangles in a row, which [`corners`] puts together again: behind a polygon
/// only its own corners and not the split's push.
fn polygons_contact(co: &Collider, centre: Vec3, radius: f32) -> Option<Option<(Vec3, f32)>> {
    let local = co.position().inverse_transform_point(centre);
    let aabb = rapier3d::parry::bounding_volume::Aabb::from_half_extents(local, Vec3::splat(radius));
    let mut best: Option<(Vec3, f32)> = None;
    let mut test = |t: &[Vec3]| {
        let Some(n) = (t[1] - t[0]).cross(t[2] - t[0]).try_normalize() else { return };
        if let Some(hit) = sphere_polygon(local, radius, t, n)
            && best.is_none_or(|b| (hit.1 - radius).abs() < (b.1 - radius).abs())
        {
            best = Some(hit);
        }
    };
    if let Some(mesh) = co.shape().as_trimesh() {
        let at = |i: usize| {
            let t = (i < mesh.num_triangles()).then(|| mesh.triangle(i as u32))?;
            Some([t.a, t.b, t.c])
        };
        let mut starts: Vec<usize> = mesh.bvh().intersect_aabb(&aabb).map(|i| polygon_start(&at, i as usize)).collect();
        starts.sort_unstable();
        starts.dedup();
        for i in starts {
            let (t, k) = corners(&at, i);
            test(&t[..k]);
        }
    } else {
        let parts = co.shape().as_compound()?.shapes();
        if !parts.iter().all(|(_, s)| s.as_triangle().is_some()) {
            return None;
        }
        let at = |i: usize| parts.get(i).and_then(|(_, s)| s.as_triangle()).map(|t| [t.a, t.b, t.c]);
        for i in (0..parts.len()).filter(|&i| polygon_start(&at, i) == i) {
            let (t, k) = corners(&at, i);
            test(&t[..k]);
        }
    }
    Some(best.map(|(n, depth)| (co.position().rotation * n, depth)))
}

/// Whether triangle `i + 1` is the second half of a four-cornered polygon whose first is `i`.
fn halves(at: &dyn Fn(usize) -> Option<[Vec3; 3]>, i: usize) -> bool {
    let (Some(a), Some(b)) = (at(i), at(i + 1)) else { return false };
    let n = |t: [Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    a[0] == b[0] && a[2] == b[1] && 0.99 < n(a).dot(n(b))
}

/// The first triangle of the polygon triangle `i` belongs to.
fn polygon_start(at: &dyn Fn(usize) -> Option<[Vec3; 3]>, i: usize) -> usize {
    if 0 < i && halves(at, i - 1) { i - 1 } else { i }
}

/// The corners of the polygon starting at triangle `i`, and their number.
fn corners(at: &dyn Fn(usize) -> Option<[Vec3; 3]>, i: usize) -> ([Vec3; 4], usize) {
    let t = at(i).unwrap_or([Vec3::ZERO; 3]);
    match at(i + 1) {
        Some(b) if halves(at, i) => ([t[0], t[1], t[2], b[2]], 4),
        _ => ([t[0], t[1], t[2], t[2]], 3),
    }
}

/// Whether a collider is in the level's static list for a camera: the city or a static prop it meets.
fn camera_fixed(c: &Collider) -> bool {
    let g = c.collision_groups().memberships;
    g.intersects(GROUP_CITY) || g.contains(GROUP_STATIC_PROP | GROUP_CAMERA)
}

/// The level's static list (list bit 1, FUN_004E03B8): the city mesh and the static props.
fn in_static_list(_: ColliderHandle, c: &Collider) -> bool {
    c.collision_groups().memberships.intersects(GROUP_CITY | GROUP_STATIC_PROP)
}

/// What the garage shows of the suspension this frame ([`Car::preview_suspension`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SuspensionView {
    /// The carcfg levels `HydraulicsState0` / `HydraulicsState1` shown; None leaves the car's.
    pub air_usable: Option<bool>,
    pub hydraulics_usable: Option<bool>,
    /// The airbag pattern to show.
    pub air: Option<u8>,
    /// The hydraulics demo's clock DAT_006179C0 (0 on the frame it starts).
    pub hydraulics: Option<f32>,
}

/// A wheel's push on an inactive level object (FUN_004F1E88, which hands its force on as the impulse F / 30).
#[derive(Clone, Copy, Debug)]
pub struct WheelPush {
    pub body: RigidBodyHandle,
    pub impulse: Vec3,
    pub at: Vec3,
}

impl WheelPush {
    /// What is left of the impulse past an activation threshold (FUN_004DF520's limit / |J|, taken off by
    /// FUN_004EAFA0); None when the object holds.
    pub fn past(&self, limit: f32) -> Option<Vec3> {
        let j = self.impulse.length();
        (limit < j && 1e-3 < j).then(|| self.impulse * (1.0 - limit / j))
    }
}

/// One wheel probe segment against the level (FUN_0025FEB8 → FUN_004E0600 → level vt+0x60): the nearest hit's collider,
/// distance and normal, `own` skipped. `fixed`: the static list is searched (car +0xC0 bit 0); `ghost`: only what an
/// eliminated racer meets. A segment that starts inside a body looks past it: the box's exit face fails its test
/// (FUN_00472A60), a capsule gives nothing (FUN_0047BFA8) and a polygon is met from its front only (FUN_0023BF40).
pub(crate) fn wheel_probe(world: &World, own: RigidBodyHandle, fixed: bool, ghost: bool, o: Vec3, d: Vec3, len: f32) -> Option<(ColliderHandle, f32, Vec3)> {
    let statics = GROUP_CITY | GROUP_STATIC_PROP;
    let mut inside: Vec<ColliderHandle> = Vec::new();
    loop {
        let seen = |h: ColliderHandle, c: &Collider| {
            let m = c.collision_groups().memberships;
            let is_static = m.intersects(statics);
            !inside.contains(&h) && (fixed || !is_static) && (!ghost || is_static)
        };
        let filter = QueryFilter::default().exclude_rigid_body(own).predicate(&seen);
        let (h, hit) = world.physics.cast_ray_and_get_normal(&Ray::new(o, d), len, true, filter)?;
        let city = world.physics.colliders.get(h).is_some_and(|c| c.collision_groups().memberships.intersects(statics));
        if city || 0.0 < hit.time_of_impact {
            return Some((h, hit.time_of_impact, hit.normal));
        }
        inside.push(h);
    }
}

impl World {
    /// Records the awake dynamic bodies' velocities; call right before `physics.step()`.
    pub fn snapshot(&mut self) {
        self.before.clear();
        for (h, b) in self.physics.bodies.iter() {
            if b.is_dynamic() && !b.is_sleeping() {
                self.before.insert(h, (b.linvel(), b.angvel(), b.center_of_mass()));
            }
        }
        let mut spheres = Vec::new();
        for &h in self.before.keys() {
            let merged = self.physics.bodies[h]
                .colliders()
                .iter()
                .filter_map(|&c| self.physics.colliders.get(c))
                .map(|c| c.shape().compute_bounding_sphere(c.position()))
                .reduce(|a, b| a.merged(&b));
            if let Some(b) = merged {
                spheres.push((h, b.center, b.radius));
            }
        }
        spheres.sort_by_key(|s| s.0.into_raw_parts());
        self.sweep.step(&spheres);
    }

    /// Whether `other` is the first object of its contact pair with `own`, whose point and normal the contact callbacks
    /// read: the higher bound type (FUN_004DC5D0: the city's 9 / 10, a composite's 16, a car's 3, a box's 2, a
    /// capsule's 1); between equal types an active object before an inactive one (FUN_004EA1C8) and of two active ones
    /// the one the sweep meets first.
    pub fn other_is_first(&self, own: RigidBodyHandle, other: &Collider) -> bool {
        if other.collision_groups().memberships.intersects(GROUP_CITY) {
            return true;
        }
        let Some(h) = other.parent() else { return false };
        let kind = |h| self.bound_types.get(&h).copied().unwrap_or(3);
        match kind(h).cmp(&kind(own)) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => match (self.sweep.low.get(&own), self.sweep.low.get(&h)) {
                (Some(a), Some(b)) => b < a,
                (None, Some(_)) => true,
                _ => false,
            },
        }
    }

    /// A body's linear velocity before the last step (a body that was asleep or not dynamic: its current one).
    pub fn linvel_before(&self, h: RigidBodyHandle) -> Vec3 {
        self.before.get(&h).map(|v| v.0).or_else(|| self.physics.bodies.get(h).map(|b| b.linvel())).unwrap_or(Vec3::ZERO)
    }

    /// A body's velocity at the world point `p` before the last step.
    pub fn point_velocity_before(&self, h: RigidBodyHandle, p: Vec3) -> Vec3 {
        match self.before.get(&h) {
            Some(&(v, w, c)) => v + w.cross(p - c),
            None => self.physics.bodies.get(h).map_or(Vec3::ZERO, |b| b.velocity_at_point(p)),
        }
    }

    /// Builds static colliders from every instance of a collision scene (exported by `mc3de collision`).
    pub fn new(collision: &Scene) -> Result<World> {
        let mut physics = PhysicsWorld::new();
        physics.integration_parameters.dt = 1.0 / 60.0;
        // The game's gravity constant (FUN_0025EE00 static loads: 9.8 · BoundGravity · mass).
        physics.gravity = Vec3::new(0.0, -crate::carsim::car::GRAVITY, 0.0);
        let mut surface_names: Vec<String> = Vec::new();
        let mut bound_names: Vec<&str> = Vec::new();
        let mut bounds = std::collections::HashMap::new();
        for inst in &collision.instances {
            let name = &collision.meshes[inst.mesh].name;
            let surface = name.split("#surface=").nth(1).map(|s| s.split('#').next().unwrap_or(s).to_string());
            let user_data = match surface {
                Some(sname) => {
                    let i = surface_names.iter().position(|n| *n == sname).unwrap_or_else(|| {
                        surface_names.push(sname);
                        surface_names.len() - 1
                    });
                    i as u128 + 1
                }
                None => 0,
            };
            let mut vertices = Vec::new();
            let mut indices = Vec::new();
            for p in &collision.meshes[inst.mesh].primitives {
                let base = vertices.len() as u32;
                vertices.extend(p.vertices.iter().map(|v| inst.transform.transform_point3(Vec3::from(v.position))));
                indices.extend(p.indices.chunks_exact(3).map(|t| [base + t[0], base + t[1], base + t[2]]));
            }
            if indices.is_empty() {
                continue;
            }
            let collider = ColliderBuilder::trimesh(vertices, indices)
                .context("city trimesh")?
                .friction(1.0)
                .user_data(user_data)
                .collision_groups(groups(GROUP_CITY, Group::ALL));
            let handle = physics.insert_collider(collider, None);
            let bound = name.split("#surface=").next().unwrap_or(name);
            let k = bound_names.iter().position(|n| *n == bound).unwrap_or_else(|| {
                bound_names.push(bound);
                bound_names.len() - 1
            });
            bounds.insert(handle, k);
        }
        // The broad-phase BVH used by scene queries is built during a step.
        physics.step();
        Ok(World { physics, surface_names, before: Default::default(), bounds, bound_types: Default::default(), sweep: Default::default() })
    }

    /// Gives every surface-tagged collider its `.physicst` friction (+0x28) and elasticity (+0x2C) with Rapier's
    /// multiply rule: the game combines a contact pair's materials as max(0, μA · μB) and min(1, eA · eB)
    /// (FUN_004DD248, city.md "Contact materials"). Untagged colliders keep friction 1 / elasticity 0.
    pub fn apply_surfaces(&mut self, surfaces: &crate::carsim::surface::Surfaces) {
        for (_, c) in self.physics.colliders.iter_mut() {
            let tag = c.user_data as u64 as usize;
            let Some(name) = tag.checked_sub(1).and_then(|i| self.surface_names.get(i)) else { continue };
            let Some(i) = surfaces.index_of(name) else { continue };
            let m = &surfaces.list[i];
            c.set_friction(m.friction);
            c.set_restitution(m.elasticity);
            c.set_friction_combine_rule(CoefficientCombineRule::Multiply);
            c.set_restitution_combine_rule(CoefficientCombineRule::Multiply);
            // FUN_001BB508 empties every contact pair with a deadly surface (0x1BBAFC): whatever touches deep water
            // goes through it. The pair stays visible to [`Car::fluid_contacts`].
            if 1.0 <= m.depth {
                c.set_solver_groups(InteractionGroups::none());
            }
        }
    }

    /// A collider `user_data` for a surface name (1 + its index in `surface_names`, added when new).
    pub fn surface_index(&mut self, name: &str) -> u128 {
        let i = self.surface_names.iter().position(|n| n == name).unwrap_or_else(|| {
            self.surface_names.push(name.to_owned());
            self.surface_names.len() - 1
        });
        i as u128 + 1
    }

    /// A player camera's sphere test (vt+0x68): (normal, depth).
    pub fn camera_sphere(&self, centre: Vec3, radius: f32, skip: RigidBodyHandle, fixed: bool) -> Option<(Vec3, f32)> {
        self.sphere_contact_in(centre, radius, camera_filter(skip, fixed), &|c| !fixed || camera_fixed(c))
    }

    /// A player camera's swept sphere (vt+0x6C): the fraction of the motion at the first hit and its normal, facing the
    /// motion.
    pub fn camera_sweep(&self, origin: Vec3, motion: Vec3, radius: f32, skip: RigidBodyHandle, fixed: bool) -> Option<(f32, Vec3)> {
        let ball = rapier3d::parry::shape::Ball::new(radius);
        let options = rapier3d::parry::query::ShapeCastOptions { max_time_of_impact: 1.0, stop_at_penetration: false, ..Default::default() };
        let seen = |_: ColliderHandle, c: &Collider| !fixed || camera_fixed(c);
        let filter = camera_filter(skip, fixed).predicate(&seen);
        self.physics.cast_shape(&Pose::from_translation(origin), motion, &ball, options, filter).map(|(_, hit)| {
            let n = hit.normal1;
            (hit.time_of_impact, if 0.0 < n.dot(motion) { -n } else { n })
        })
    }

    /// The pause camera's four further sweeps (CollideType 3, FUN_00593620): the normal of the first hit among the types
    /// 0x800 (the city 0x900 and the static props 0x810 / 0x910), 0x1000 (the traffic 0x1280), 0xC (the cars) and 0x10
    /// (the static props).
    pub fn camera_sides(&self, origin: Vec3, motion: Vec3, radius: f32, skip: RigidBodyHandle) -> [Option<Vec3>; 4] {
        let ball = rapier3d::parry::shape::Ball::new(radius.max(0.01));
        let options = rapier3d::parry::query::ShapeCastOptions { max_time_of_impact: 1.0, stop_at_penetration: false, ..Default::default() };
        let not_static = |_: ColliderHandle, c: &Collider| !c.collision_groups().memberships.intersects(GROUP_STATIC_PROP);
        let any = |_: ColliderHandle, _: &Collider| true;
        let first = |seen: Group, pick: &dyn Fn(ColliderHandle, &Collider) -> bool| {
            let filter = QueryFilter::default().exclude_rigid_body(skip).groups(groups(Group::ALL, seen)).predicate(&pick);
            self.physics.cast_shape(&Pose::from_translation(origin), motion, &ball, options, filter).map(|(_, hit)| if 0.0 < hit.normal1.dot(motion) { -hit.normal1 } else { hit.normal1 })
        };
        [first(GROUP_CITY | GROUP_STATIC_PROP, &any), first(GROUP_CAMERA, &not_static), first(GROUP_CAR, &any), first(GROUP_STATIC_PROP, &any)]
    }

    /// The replay director's sphere test (vt+0x68) over the colliders `seen` passes: (normal, depth).
    pub fn director_sphere(&self, centre: Vec3, radius: f32, skip: RigidBodyHandle, seen: &dyn Fn(&Collider) -> bool) -> Option<(Vec3, f32)> {
        self.sphere_contact_in(centre, radius, QueryFilter::default().exclude_rigid_body(skip), seen)
    }

    /// The replay director's swept sphere (vt+0x6C) over the colliders `seen` passes: the fraction at the first hit.
    pub fn director_sweep(&self, origin: Vec3, motion: Vec3, radius: f32, skip: RigidBodyHandle, seen: &dyn Fn(&Collider) -> bool) -> Option<f32> {
        let pick = |_: ColliderHandle, c: &Collider| seen(c);
        let filter = QueryFilter::default().exclude_rigid_body(skip).predicate(&pick);
        let ball = rapier3d::parry::shape::Ball::new(radius);
        let options = rapier3d::parry::query::ShapeCastOptions { max_time_of_impact: 1.0, stop_at_penetration: true, ..Default::default() };
        self.physics.cast_shape(&Pose::from_translation(origin), motion, &ball, options, filter).map(|(_, hit)| hit.time_of_impact)
    }

    /// The replay director's segment test (vt+0x60) over the colliders `seen` passes.
    pub fn director_segment(&self, from: Vec3, to: Vec3, skip: RigidBodyHandle, seen: &dyn Fn(&Collider) -> bool) -> bool {
        let pick = |_: ColliderHandle, c: &Collider| seen(c);
        let filter = QueryFilter::default().exclude_rigid_body(skip).predicate(&pick);
        self.physics.cast_ray(&Ray::new(from, to - from), 1.0, true, filter).is_some()
    }

    /// Whether a sphere overlaps the level's static list (the cinematic Air view's probe, collision vt+0x68 with the
    /// list mask 1, 0x517FC8: the city mesh and the static props; cars and movable props do not count).
    pub fn static_sphere_hit(&self, centre: Vec3, radius: f32) -> bool {
        let filter = QueryFilter::default().predicate(&in_static_list);
        let ball = rapier3d::parry::shape::Ball::new(radius);
        self.physics.intersect_shape(Pose::from_translation(centre), &ball, filter).next().is_some()
    }

    /// Whether the segment `from` → `to` hits the level's static list (the Air view's probes, collision vt+0x60 with
    /// the list mask 1).
    pub fn static_segment_hit(&self, from: Vec3, to: Vec3) -> bool {
        let filter = QueryFilter::default().predicate(&in_static_list);
        self.physics.cast_ray(&Ray::new(from, to - from), 1.0, true, filter).is_some()
    }

    /// The first hit of the segment `from` → `to` on any body but `skip` (collision vt+0x60 with the list mask 0xF):
    /// its fraction and normal.
    pub fn body_segment_hit(&self, from: Vec3, to: Vec3, skip: RigidBodyHandle) -> Option<(f32, Vec3)> {
        let filter = QueryFilter::default().exclude_rigid_body(skip).exclude_sensors();
        self.physics.cast_ray_and_get_normal(&Ray::new(from, to - from), 1.0, true, filter).map(|(_, hit)| (hit.time_of_impact, hit.normal))
    }

    /// The deepest penetration of a sphere into the colliders `filter` passes: (the normal out of the geometry, the
    /// depth), as the level's sphere test (vt+0x68 FUN_004E8408) keeps the deepest hit over its objects (its start
    /// depth −0.1 only lets a touch of depth 0 count, which moves nothing). Each bound has its own test (vt+0x70): the
    /// box's FUN_00473040, the capsule's FUN_0047B6F0 and a closed convex solid's are the exact contact; a polygon
    /// bound's FUN_0048B9C8 takes the polygon nearest the centre, pushing out of its front ([`sphere_polygon`]).
    pub fn sphere_contact_with(&self, centre: Vec3, radius: f32, filter: QueryFilter) -> Option<(Vec3, f32)> {
        self.sphere_contact_in(centre, radius, filter, &|_| true)
    }

    fn sphere_contact_in(&self, centre: Vec3, radius: f32, filter: QueryFilter, seen: &dyn Fn(&Collider) -> bool) -> Option<(Vec3, f32)> {
        let ball = rapier3d::parry::shape::Ball::new(radius);
        let pose = Pose::from_translation(centre);
        let mut best: Option<(Vec3, f32)> = None;
        // A polygon bound's nearest hit, by bound (the city's) or collider.
        let mut nearest: Vec<(Result<usize, ColliderHandle>, (Vec3, f32))> = Vec::new();
        for (h, co) in self.physics.intersect_shape(pose, &ball, filter).filter(|(_, c)| seen(c)) {
            if let Some(hit) = polygons_contact(co, centre, radius) {
                let Some(hit) = hit else { continue };
                let key = self.bounds.get(&h).copied().ok_or(h);
                match nearest.iter_mut().find(|n| n.0 == key) {
                    Some(n) if (hit.1 - radius).abs() < (n.1.1 - radius).abs() => n.1 = hit,
                    Some(_) => {}
                    None => nearest.push((key, hit)),
                }
                continue;
            }
            if let Ok(Some(c)) = rapier3d::parry::query::contact(&pose, &ball, co.position(), co.shape(), 0.0) {
                let depth = -c.dist;
                if 0.0 < depth && best.is_none_or(|b| b.1 < depth) {
                    best = Some((Vec3::from(c.normal2), depth));
                }
            }
        }
        for (_, hit) in nearest {
            if 0.0 < hit.1 && best.is_none_or(|b| b.1 < hit.1) {
                best = Some(hit);
            }
        }
        best
    }

    /// A 4 km flat ground plane at y = 0, for physics tests.
    pub fn flat() -> World {
        let mut physics = PhysicsWorld::new();
        physics.integration_parameters.dt = 1.0 / 60.0;
        physics.gravity = Vec3::new(0.0, -crate::carsim::car::GRAVITY, 0.0);
        physics.insert_collider(
            ColliderBuilder::cuboid(2000.0, 1.0, 2000.0).translation(Vec3::new(0.0, -1.0, 0.0)).friction(1.0).collision_groups(groups(GROUP_CITY, Group::ALL)),
            None,
        );
        physics.step();
        World { physics, surface_names: Vec::new(), before: Default::default(), bounds: Default::default(), bound_types: Default::default(), sweep: Default::default() }
    }

    /// Height of the ground below (x, z), casting down from `from_y`.
    /// The first surface below (x, from_y, z): its height and normal.
    pub fn ground_hit(&self, x: f32, z: f32, from_y: f32) -> Option<(f32, Vec3)> {
        let ray = Ray::new(Vec3::new(x, from_y, z), -Vec3::Y);
        self.physics.cast_ray_and_get_normal(&ray, 2000.0, true, QueryFilter::default()).map(|(_, hit)| (from_y - hit.time_of_impact, hit.normal))
    }

    /// The first static surface on the segment `from` → `to` (the rain's, the marker discs' and the traffic
    /// drop shadows' probes, collision vt+0x60): its point and
    /// normal. FUN_004E76D0 with the arguments (0, −1, −1, 1): no object left out, every type, and list mask 1 = the
    /// level's static list alone (FUN_004E03B8), i.e. the city mesh and the static props (level vt+0x84). Cars, traffic
    /// and knockable props are active or inactive objects (vt+0x88, state 2) in the other lists.
    pub fn segment_probe(&self, from: Vec3, to: Vec3) -> Option<(Vec3, Vec3)> {
        self.surface_probe(from, to).map(|(p, n, _)| (p, n))
    }

    /// `segment_probe`, and whether the bound hit has polygons (vt+0x54): 1 for the box, geometry and city types (2, 3,
    /// 9, 10; 0x5CF108), 0 for spheres, capsules and type 13 (0x5CD998); a composite (0x0B, 0x10) answers for the part.
    pub fn surface_probe(&self, from: Vec3, to: Vec3) -> Option<(Vec3, Vec3, bool)> {
        let ray = Ray::new(from, to - from);
        let filter = QueryFilter::only_fixed().groups(groups(Group::ALL, GROUP_CITY | GROUP_STATIC_PROP));
        self.physics.cast_ray_and_get_normal(&ray, 1.0, true, filter).map(|(h, hit)| {
            let shape = self.physics.colliders[h].shape();
            (ray.point_at(hit.time_of_impact), hit.normal, shape.as_ball().is_none() && shape.as_capsule().is_none())
        })
    }

    pub fn ground_height(&self, x: f32, z: f32, from_y: f32) -> Option<f32> {
        let ray = Ray::new(Vec3::new(x, from_y, z), -Vec3::Y);
        self.physics.cast_ray(&ray, 2000.0, true, QueryFilter::default()).map(|(_, toi)| from_y - toi)
    }
}

/// One visual wheel: the instance indices it moves (tyre + rim) and its rest centre in car space.
struct WheelVisual {
    /// The still tyre, then the rim's looks.
    parts: Vec<usize>,
    /// The tyre in its spin-blur textures (`Instance::rim_look` 2 and 3).
    tyre_looks: Vec<usize>,
    /// The brake caliper instances (`brake.ppf`): steered with the wheel but not spun.
    brakes: Vec<usize>,
    /// The rim's spinner insert instances (`rim.ppf#N@spinner`: the rim sub-meshes on matrix 1, drawn with the parts
    /// draw's second matrix; car_bones::Spinner).
    spinners: Vec<usize>,
    centre: Vec3,
    front: bool,
}

/// FUN_002DCFD8's orientation on a ground hit: forward f = (0, 0, 1) turned by the heading (FUN_00244F20), right
/// r = normalise(n × f), forward f′ = normalise(r × n); the car's local x, y, z map to r, n, f′. With n = +Y this is
/// the plain heading rotation. (The game stores it as Euler angles via FUN_0023FB18 in "zxy" order.)
pub fn ground_aligned(heading: f32, up: Option<Vec3>) -> Quat {
    let Some(n) = up.filter(|n| n.length_squared() > 1e-8) else { return Quat::from_rotation_y(heading) };
    let f = Vec3::new(heading.sin(), 0.0, heading.cos());
    let r = n.cross(f).normalize_or_zero();
    let fp = r.cross(n).normalize_or_zero();
    if r == Vec3::ZERO || fp == Vec3::ZERO {
        return Quat::from_rotation_y(heading);
    }
    Quat::from_mat3(&glam::Mat3::from_cols(r, n.normalize(), fp))
}


/// The ability-lock bits of car +0x14C, set when the car is built (FUN_002DF9A0, which first runs FUN_002DFAE0 for
/// bit 4): for the player from the career unlocks (`career::Profile::ability_locks`), and NITRO also always in frenzy
/// (race type 18) and autocross (21); for an AI car (vehicle +0x5E) bits 0, 1 and 3 clear, bit 2 from `AI_BO` and
/// bit 4 from `AI_SST`. A set bit blocks the ability.
pub mod locks {
    /// Reward 16 `IAC`: the arcade update's air control (0x2D7CEC); also read by FUN_002E5BC0 and FUN_00309070.
    pub const IAC: u16 = 1;
    /// Reward 15 `2WD`: the arcade update's two-wheel lean (0x2D630C).
    pub const TWO_WD: u16 = 2;
    /// Reward 14 `BO`: the start-line burnout (0x2DDD40 / 0x2DE7D8).
    pub const BO: u16 = 4;
    /// Reward 12 `NITRO`: the nitro's fire test FUN_002DAB28 and the HUD nitro bar FUN_0028B018.
    pub const NITRO: u16 = 8;
    /// Reward 13 `SST`: the slipstream turbo.
    pub const SST: u16 = 0x10;
}

pub struct Car {
    pub chassis: RigidBodyHandle,
    /// The `ontheroad` cheat (cheats.rs): contacts do no damage.
    pub no_damage: bool,
    controller: DynamicRayCastVehicleController,
    wheels: Vec<WheelVisual>,
    /// Rest transforms of the car scene's instances (car space).
    rest: Vec<Mat4>,
    /// Each instance's LOD level (None: every level) and the car's LOD rule (Scene::lod_rule).
    lods: Vec<Option<u8>>,
    /// Per instance: its rim look (`Instance::rim_look`).
    rim_looks: Vec<u8>,
    lod_rule: Option<[f32; 8]>,
    /// The drop shadow quad (`Scene::drop_shadow`, drop_shadow.rs).
    pub drop_shadow: Vec<[[f32; 5]; 3]>,
    /// Each instance's body-part slots (Instance::parts) and whether the car's config leaves it out
    /// (`select_parts`; customisation.md "Body parts").
    parts: Vec<Vec<(String, u8)>>,
    body_nodes: Vec<(String, String, u8)>,
    hidden: Vec<bool>,
    /// The camera volumes (Scene::camera_volumes) and the pop-up headlight entry bound to kind 12 (R-27).
    volumes: Vec<(u32, Vec<[f32; 4]>)>,
    popup_bound: Option<u8>,
    volume_wheels: Vec<Option<[f32; 3]>>,
    spawn: (Vec3, Quat),
    pub steer_angle: f32,
    /// The ported game simulation, and for each of its wheels the visual wheel index.
    pub sim: Option<CarSim>,
    sim_visual: Vec<usize>,
    /// The bound material this step's update wrote (FUN_002DF0C8), until `matslots` takes it.
    pub material_written: Option<(f32, f32)>,
    /// The arcade layer (turn assist and 180s) on top of the simulation.
    pub arcade: Option<crate::carsim::arcade::Arcade>,
    /// Player-controller drive state (controller +0x44, FUN_0050EC10): 1 forward, 2 reverse, 3 braking forward,
    /// 4 gas while rolling backward.
    drive_state: i32,
    /// Controller gear flags 0x100 (up) / 0x200 (down): kept while the gearbox is automatic.
    shift_flags: u32,
    /// Controller steer output (controller +0x18 / +0x58) and handbrake (+0x14), for the traced smoothing.
    steer_out: f32,
    handbrake_out: f32,
    /// Controller +0x1C (controls.md §1.6): the left stick's Y past a 0.8 dead zone, as sign · √, 0 while the lean
    /// button is held; the hill camera's input.
    hill_look: f32,
    /// The player's hill camera (player +0x52, the `hill_camera` option) with the camFX's `CamRiseUp`, `CamRiseDn`,
    /// `CamPitchUp`, `CamPitchDn` (all 0 with the option off); None for a car no local player drives.
    pub hill_cam: Option<[f32; 4]>,
    /// The race clock while the car is in the start-line mode (car +0x15C bit 0, set by the race's pre-race and
    /// countdown, cleared at "go"); None otherwise.
    pub start_line: Option<f32>,
    /// Player +0x78 (FUN_00514240): while set, FUN_00513B58 skips the player's control update (FUN_00517638), so the
    /// pad does not write the car's inputs (pre-race, and the countdown's first 0.5 s).
    pub input_off: bool,
    /// Car +0x17C while the car is in the finish mode (car +0x15C bit 2, FUN_002DD890(car, 4) from the racer finish
    /// FUN_003F4D10): the steering sign at the finish (−1 / 1).
    pub finish_steer: Option<f32>,
    /// Car +0x139 cleared: the car is a ghost (FUN_002F3860, Last Man Out's eliminated racers), which also drops its
    /// world icon (FUN_003DB3E8).
    pub ghost: bool,
    /// Car +0x281: the cloaked draw (set with the ghost by FUN_002F3860, cleared by Stealth's end FUN_002F38C0;
    /// Stealth's per-frame FUN_002F37B0 flickers it while less than 1 s is left), `Renderer::set_cloak`.
    pub cloaked: bool,
    /// The wreck (car mode bit 2, FUN_002DD890(car, 2) from FUN_002D49D8): set by a wrecking impact, holds the car
    /// braking until its delay runs out, then [`Car::update_wreck`] repairs and rights it.
    pub wreck: Option<Wreck>,
    /// The statistics FUN_002D49D8 counts for a local player's car (FUN_004BF040(record, key, Add, 1)): `gOUT` /
    /// `nOUT` at a wreck, `gWIP` / `nWIP` at a wipeout; the caller takes them into its recorder.
    pub stat_counts: Vec<&'static str>,
    /// The wipeout (car mode bit 8, FUN_002DD890(car, 8)): a two-wheeler knocked down by an impact above
    /// WipeoutThreshold (FUN_002D49D8) or found lying on its side (FUN_002C35F8); held braking until its delay runs
    /// out, then [`Car::update_wipeout`] sets it upright.
    pub wipeout: Option<Wipeout>,
    /// The buoyancy component's fluid flag (car +0x0C bit 0, FUN_00263588): set by the world's contact handler
    /// FUN_001BB508 when the car touches a surface with `depth` ≥ 1 (FUN_001BBB20: only `death.physicst`), through
    /// vt+0x18 with the level = the contacts' mean point; cleared by vt+0x10 in the wreck recovery (FUN_002C35F8,
    /// 0x2C3B94). The tyre sound then forces the water surface (id 6, audWheel FUN_00570638).
    pub in_fluid: bool,
    /// The fluid object's +0x10: the surface's height, the contact's y at the entry (0x1BB5A8).
    pub fluid_level: f32,
    /// The wheels' forces on inactive level objects since the last physics step ([`WheelPush`]).
    pub wheel_pushes: Vec<WheelPush>,
    /// Car +0xC0 bit 0 (FUN_0025FA30(car, 1, on); +0xC0 starts at 15, 0x25D5C4): the level-table mask of the wheel
    /// probes (FUN_0025FEB8 → level vt+0x64 FUN_004E8040, argument 11), bit 0 the static table (the city's bounds and
    /// the static props). Cleared on entering fluid (0x1BB760), set again by the car reset FUN_002DC140 (0x2DC210;
    /// from FUN_002DC090 and the wreck recovery 0x2C3BA8), so a sinking car's wheels no longer find the ground.
    pub probe_static: bool,
    /// The last wreck recovery found the car in fluid (FUN_00263588): it was not righted, and the caller runs
    /// FUN_003460A0 or FUN_0025D978.
    pub fluid_recovery: bool,
    /// Car +0x14E, the burnout state: −1 while the start line ramps the burnout, 1 / 2 while a burnout is held
    /// (ramping / full), 3 after its release while the launch runs, 0 otherwise (FUN_002DDBD8).
    pub burn_state: i8,
    /// Car +0x16C: the input override flags (FUN_002DDBD8 applies them to the controller's inputs before the modes): 1 /
    /// 2 brake 0 / 1, 0x100 / 0x200 handbrake 0 / 1, 8 / 4 throttle 1 / 0, 0x10 / 0x20 steer −1 / 1, 0x40 negates the
    /// steer. Set by scripts (frenzy: 9).
    pub input_override: u32,
    /// Car +0x144: the wheels' ordinary grip scale: 1 (the constructor), an AI car's tune +0x1C (FUN_00402E30).
    pub grip: f32,
    /// Car +0x80 / +0x90: the respawn position and heading a race checkpoint stored (FUN_003F3DC8 → FUN_005611D8);
    /// the debug reset puts the car there when set.
    pub respawn: Option<(Vec3, f32)>,
    /// The collision damage accumulator (FUN_002D41E8) and the body zones (`.damage`) it dents.
    pub health: Option<crate::carsim::damage::Health>,
    /// The stuck watch (owner +0x24, class 0x628210): built by the player set-up 0x50C218 for a local player's car
    /// only ([`Car::player_setup`]); started by the contact callback, stepped by [`Car::update_stuck`].
    pub stuck: Option<crate::carsim::stuck::Stuck>,
    /// Owner +0x48, the Zone handling blend (`carsim::zone_handling`): built by the player set-up FUN_0050BDF8
    /// (0x50BF88) only ([`Car::player_setup`]), with the loaded tunes its re-apply restores (W94 and the arcade tune;
    /// the wheels and centre of mass come back through [`CarSim::hydraulics_reapply`]).
    pub zone_handling: Option<(crate::carsim::zone_handling::ZoneHandling, f32, Option<crate::carsim::arcade::ArcadeTune>)>,
    /// The bike rider (owner +0x20, `rider.rs`): built by the player's and the AI's set-ups for a two-wheeler with
    /// its pack's clip table ([`Car::attach_rider`]); thrown by the wreck and the wipeout, reset by their recoveries.
    pub rider: Option<crate::rider::Rider>,
    /// The rider's input controller (owner +0 → +0x18 / +0x20 / +0x24 / +0x28), as the controller last wrote it.
    pub rider_input: crate::rider::Input,
    pub zones: Option<crate::carsim::damage::DamageState>,
    /// The vinyl texture the damaged zones are copied into (FUN_002C8858), when the car has a vinyl.
    pub vinyl: Option<crate::carsim::damage::VinylTexture>,
    /// Its paint map (`__metalflake__`), redrawn for every view (`Game::queue_paint`).
    pub paint: Option<mc3_assets::paint::CarPaint>,
    /// The glass's two looks (FUN_002FC880).
    pub windows: Option<crate::carsim::damage::Windows>,
    /// The nitro (car +0x180, `vehZone`).
    pub nitro: Option<crate::carsim::nitro::Nitro>,
    /// The slipstream turbo (car +0x184): built for opponents (0x4166C4) and for the player except in frenzy and
    /// autocross (0x50BF44: owner +0xE1, the constructor FUN_0050B660's argument from 0x511430).
    pub slipstream: Option<crate::carsim::slipstream::Slipstream>,
    /// FUN_00304278's caliper flag (0x2FEDE4..): the viewing local player's own car outside the POV camera (car
    /// +0x13C ≠ 0); false for every other car.
    pub show_brakes: bool,
    /// The hydraulics (car +0x18C): built for the player (FUN_002DCE28), usable with the carcfg's `HydraulicsState1`.
    pub hydraulics: Option<crate::carsim::hydraulics::Hydraulics>,
    /// The garage (game state 5) drives the air suspension itself, so the parked car's own switch is off.
    pub garage_suspension: bool,
    /// The air suspension (car +0x188): built for the player (FUN_002DCDD4), usable with `HydraulicsState0`.
    pub air_ride: Option<crate::carsim::airride::AirRide>,
    /// The controller's HYDRAULICS flag (C+0x28 bit 0x8000) and the button's previous state (the press edge).
    hyd_flag: bool,
    hyd_held: bool,
    /// WHEEL_FRONT_LEFT..BACK_RIGHT held at the last frame (for Press / Rel, FUN_0050B3A8 / FUN_0050B3E8).
    wheel_held: [bool; 4],
    /// Set when the nitro (0) or the slipstream turbo (1) fired: the value its fire writes to vehAudio +0x44
    /// (FUN_002DA940 / FUN_002E12F0), taken by the sound update.
    pub boost_fired: Option<u8>,
    /// The ability locks, car +0x14C (`locks`): set once when the car is built (FUN_002DF9A0 / FUN_002DFAE0).
    pub locks: u16,
    /// Pad vibration effects this car's events asked for since the last take (bit = `rumble` effect id): the pad
    /// branch of the force-feedback calls in the damage response, the wreck and the boosts (rumble.rs).
    pub rumble: u16,
    /// The contact callback's sparks since the last take (FUN_002D2CC8 → FUN_001D5410; [`Car::collide`]).
    pub sparks: Vec<crate::sparks::Scatter>,
    /// A camera shake the slipstream fire asked for (duration, scale), taken by the camera update.
    pub shake: Option<(f32, f32)>,
    /// The skeleton the car update poses besides the wheels (car_bones.rs, R-19), with each instance's bone
    /// (Instance::bone); None for a scene without a skeleton.
    pub bones: Option<crate::car_bones::Bones>,
    /// The car matrix of the last bone update (`bone_pose`).
    last_pose: Option<Mat4>,
    part_bones: Vec<Option<u16>>,
    /// The spinner inserts' entries (render object +0x134), per simulation wheel.
    spinners: Vec<crate::car_bones::Spinner>,
    /// Render object +0x16B: the first update kicks the spinners.
    spinner_kick: bool,
    /// `brakeTemp` (render object +0x158): the brake discs' glow, 0..1.
    pub brake_temp: f32,
}

/// Car mode 2 (the wreck) and the damage object's delay +0x2C.
#[derive(Clone, Copy, Debug)]
pub struct Wreck {
    /// Car +0x17C: −1 when the steering was negative at the wreck, else 1.
    pub steer: f32,
    /// Car +0x160: the body velocity normalised when its length is over 1, else the car's forward (−z row).
    pub dir: Vec3,
    /// Damage +0x2C = DamageOutDelay, counted down by the real frame time (FUN_002D4E40).
    pub delay: f32,
}

/// Car mode 8 (the wipeout) and the damage object's delay +0x2C.
#[derive(Clone, Copy, Debug)]
pub struct Wipeout {
    /// Car +0x160 (FUN_002DD890 for mode 8): the body velocity normalised when its length is over 1, else the
    /// negated velocity.
    pub dir: Vec3,
    /// Damage +0x2C = WipeoutDelay, counted down by the real frame time (FUN_002D4E40).
    pub delay: f32,
}

/// `brakeTemp` after an update (FUN_002F82D8, render object +0x158; the rates +0x15C / +0x160 from 0x2F6570): braking
/// (> 0.001) above a tenth of 60 mph heats it by 0.01 · brake · min(mph / 60, 1), full past 0.99; else it cools by 0.003
/// and is 0 below 0.01. The game's rates are per
/// update, one a race frame: 40 ms on the PAL PS2 (city.md), so the glow does not depend on the refresh rate here.
fn brake_temp(t: f32, brake: f32, speed: f32, dt: f32) -> f32 {
    let (k, steps) = ((speed * 2.237 / 60.0).clamp(0.0, 1.0), dt / 0.04);
    if 0.001 < brake && 0.1 < k {
        let t = t + 0.01 * brake * k * steps;
        if 0.99 < t { 1.0 } else { t }
    } else {
        let t = t - 0.003 * steps;
        if t < 0.01 { 0.0 } else { t }
    }
}

/// The rim a wheel draws (vu1.md "Rim level and spin blur"): the level-0 mesh (0) while the wheel turns at most π / 8
/// a frame and the camera is within R = 7 + 7 · (D − 0.305) / 0.406 m, D the front rim's diameter (FUN_00304278);
/// else the level-1 mesh with the texture FUN_003BD4E8 takes for the turn: `_m` (1) up to π / 8, `_m_b1` (2) up to
/// π / 2, `_m_b2` (3) above. The turn per frame is the pose record's +0xC, spin · dt · 0.9 (FUN_002F8580); dt is the
/// PS2's 40 ms frame at any refresh rate.
fn rim_look(spin: f32, distance: f32, rim_diameter: f32) -> u8 {
    const FRAME: f32 = 0.04;
    let turn = (spin * FRAME * 0.9).abs();
    let reach = 7.0 + 7.0 * (rim_diameter - 0.305) / 0.406;
    if std::f32::consts::FRAC_PI_2 < turn {
        3
    } else if 0.392_699_1 < turn {
        2
    } else if reach < distance {
        1
    } else {
        0
    }
}

pub(crate) fn body_nodes(scene: &mc3_assets::Scene) -> Vec<(String, String, u8)> {
    scene.instances.iter().filter(|i| i.lod.unwrap_or(0) == 0)
        .flat_map(|i| i.parts.iter().filter(|(k, _)| crate::garage::Body::KEYS.contains(&k.as_str())
                || crate::garage::Fitment::ACCESSORIES.iter().any(|(a, _)| a == k))
            .map(|(k, n)| (i.name.to_ascii_lowercase().replace(['/', '.'], "_"), k.clone(), *n)))
        .chain(scene.empty_parts.iter().map(|(k, i, n)| (format!("_{}_", n.to_ascii_lowercase()), k.clone(), *i))).collect()
}

pub(crate) fn node_index(nodes: &[(String, String, u8)], key: &str, name: &str) -> Option<u8> {
    let token = format!("_{}_", name.to_ascii_lowercase());
    // A node is `<group>_<part>_<mesh>` and a part may use another's mesh, so the name counts where it comes first.
    let at = |node: &str| node.find(&token);
    let part = nodes.iter().filter(|n| n.1 == key).filter_map(|n| at(&n.0)).min()?;
    let mut matches = nodes.iter().filter(|n| n.1 == key && at(&n.0) == Some(part)).map(|n| n.2);
    let first = matches.next()?;
    (first < 24 && matches.all(|n| n == first)).then_some(first)
}

impl Car {
    /// The movie lists part names in a different order to the mesh tables.
    pub fn body_index(&self, key: &str, name: &str) -> Option<u8> {
        node_index(&self.body_nodes, key, name)
    }

    /// Whether the model has rear outlets for exhaust tips (exhaust_tips.rs).
    pub fn has_outlets(&self) -> bool {
        self.bones.as_ref().is_some_and(|b| !b.rig.tips.is_empty())
    }

    /// The length of the model's list for a part key.
    pub fn body_count(&self, key: &str) -> u8 {
        self.body_nodes.iter().filter(|n| n.1 == key).map(|n| n.2 + 1).max().unwrap_or(0)
    }

    /// Car vt+0x34 (0x5BE2E0): no car mode (car +0x15C == 0: not on the start line, finished, wrecked or wiped out).
    pub fn free(&self) -> bool {
        self.start_line.is_none() && self.finish_steer.is_none() && self.wreck.is_none() && self.wipeout.is_none()
    }

    /// FUN_002DD890(car, 8): enter the wipeout with the delay `delay`. With the wreck's bit 2 already set the mode-2
    /// rule recomputes +0x17C and +0x160 instead, and the shared delay +0x2C becomes `delay`.
    fn enter_wipeout(&mut self, v: Vec3, fwd: Vec3, delay: f32) {
        if let Some(w) = &mut self.wreck {
            let steer = self.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
            w.steer = if steer < 0.0 { -1.0 } else { 1.0 };
            w.dir = if 1.0 < v.length() { v.normalize() } else { fwd };
            w.delay = delay;
            return;
        }
        let dir = if 1.0 < v.length() { v.normalize() } else { -v };
        self.wipeout = Some(Wipeout { dir, delay });
    }

    /// FUN_00416EB8's end for a two-wheeler rammed by a player's car: the rider thrown along the contact impulse and
    /// the wipeout entered (FUN_002DD890(car, 8)) with the damage tune's WipeoutDelay.
    pub fn ram_off(&mut self, world: &World, impulse: Vec3) {
        let Some(body) = world.physics.bodies.get(self.chassis) else { return };
        let (v, rot) = (body.linvel(), *body.rotation());
        if let Some(rider) = &mut self.rider {
            rider.throw(glam::Mat3::from_quat(rot), Some(impulse), &mut crate::engine_sound::Lcg::default());
        }
        let delay = self.health.as_ref().map_or(0.0, |h| h.tune.wipeout_delay);
        self.enter_wipeout(v, rot * -Vec3::Z, delay);
    }

    /// FUN_002DDBD8's start-line mode (car +0x15C bit 0; vehicle-arcade.md "Start-line mode"), after the controller
    /// wrote the inputs: with throttle and handbrake on and the clock above −3, first gear (FUN_002674A8) and full
    /// handbrake; otherwise neutral (FUN_00267488) and full brake when the burnout (+0x150) is 0, the handbrake off
    /// or the clock ≤ −3, else first gear, no throttle and full brake. Steering is zeroed unless the car has two
    /// wheels (car +0x18). Then the burnout ramp: above OptRPM with the clock above −1, +0x150 grows by the tune's
    /// +0xAC per second up to 1. Outside the mode the burnout is 0. With the `BO` lock (car +0x14C bit 2, tested at
    /// 0x2DDD40) the first case is skipped.
    fn start_line_inputs(start_line: Option<f32>, bo_locked: bool, arcade: &mut Option<crate::carsim::arcade::Arcade>, burn_state: &mut i8, sim: &mut CarSim) {
        let Some(clock) = start_line else { return };
        let burnout = arcade.as_ref().map_or(0.0, |a| a.burnout);
        let i = &mut sim.inputs;
        if !bo_locked && 0.0 < i.throttle && 0.0 < i.handbrake && -3.0 < clock {
            if sim.trans.gear < 2 {
                sim.trans.set_gear(2);
            }
            i.handbrake = 1.0;
        } else if burnout == 0.0 || i.handbrake == 0.0 || clock <= -3.0 {
            sim.trans.set_gear(1);
            i.brake = 1.0;
        } else {
            if sim.trans.gear < 2 {
                sim.trans.set_gear(2);
            }
            i.throttle = 0.0;
            i.brake = 1.0;
        }
        if sim.wheels.len() != 2 {
            i.steer = 0.0;
        }
        if sim.tune.engine.opt_rpm < sim.engine.rpm() && -1.0 < clock && *burn_state < 1 {
            *burn_state = -1;
            if let Some(a) = arcade {
                a.burnout = (a.burnout + sim.tune.wac * crate::carsim::wheel::DT).min(1.0);
            }
        }
    }

    /// FUN_002DD890(car, 0), the race's "go" (FUN_003EDF18): the mode word cleared, first gear (FUN_002674A8), the
    /// transmission timer +0x1C = 0 and the burnout state +0x14E = 0 (the burnout amount +0x150 is kept, so a
    /// start-line burnout launches the car through the burnout step).
    pub fn go(&mut self) {
        self.start_line = None;
        self.burn_state = 0;
        if let Some(sim) = &mut self.sim {
            if sim.trans.gear < 2 {
                sim.trans.set_gear(2);
            }
            sim.trans.timer = 0.0;
        }
    }

    /// The burnout (FUN_002DDBD8 0x2DE580..0x2DEEC8, after the mode overrides; vehicle-arcade.md "Burnout"), unless
    /// the start line is ramping (+0x14E < 0). The `BO` lock (car +0x14C bit 2, 0x2DE7D8) fails the hold.
    /// Held — the arcade controller not leaning (+0x10 = +0x12 = 0), the race clock above −3, throttle > 0.1,
    /// handbrake > 0, the speed (+0xB0) below +0xA4 (reversing) / +0xA0, a wheel on the ground and not a two-wheeler
    /// in reverse: reverse (FUN_002674F0(trans, 0)) or first gear, the auto-shift block (trans +0x21), the hold
    /// brakes (`CarSim::burnout_brakes`), +0x14E = 1 and +0x150 += +0xAC·dt up to 1 (at 1, +0x14E = 2). Otherwise,
    /// with +0x150 > 0: +0x14E = 3, the launch push (no handbrake, free driving, a wheel down): −Σ (the driven wheels in
    /// contact's longitudinal axes +0xD8), normalised, × gear sign × +0xA8 × throttle × (1 − brake) × (1 − handbrake)
    /// as an acceleration (FUN_0057AFB0); then +0x150 −= +0xB0·dt and −= (1 − throttle)·+0xAC·dt, not below 0; at 0,
    /// +0x14E = 0. While held the centre of mass moves to (x, 0, +0xB8 · a wheel's z) with the static loads redone and
    /// an all-wheel-drive car drives two wheels (FUN_0025EBF8); the boost refill while held is in
    /// `CarSim::step_inputs`. `player`: a local player's car, whose launch off the start line's mode counts `gBRN` / `nBRN`.
    fn burnout_step(&mut self, world: &mut World, race_clock: Option<f32>, free: bool, player: bool) {
        let (Some(sim), Some(a)) = (self.sim.as_mut(), self.arcade.as_mut()) else { return };
        sim.burnout_held = matches!(self.burn_state, 1 | 2);
        sim.burnout_brakes = false;
        sim.trans.block_auto = false;
        if self.burn_state < 0 {
            return;
        }
        let dt = crate::carsim::wheel::DT;
        let speed = world.physics.bodies[self.chassis].linvel().length();
        // FUN_0025FA00: gear > 1 → 1, neutral → 0, reverse → −1.
        let sign = match sim.trans.gear {
            g if 1 < g => 1.0,
            1 => 0.0,
            _ => -1.0,
        };
        let limit = if sign < 0.0 { sim.tune.wa4 } else { sim.tune.wa0 };
        let down = sim.wheels.iter().filter(|w| w.on_ground).count();
        let two = sim.wheels.len() == 2;
        let idle = self.locks & locks::BO == 0 && a.lean_state == 0 && race_clock.is_none_or(|c| -3.0 < c);
        let i = sim.inputs;
        if idle && 0.1 < i.throttle && 0.0 < i.handbrake && speed < limit && 0 < down && (0.0 <= sign || !two) {
            sim.trans.set_gear(if sign < 0.0 { 0 } else { 2 });
            sim.trans.block_auto = true;
            sim.burnout_brakes = true;
            self.burn_state = 1;
            // The tune's DrivetrainType 0 / 2: an all-wheel-drive car (car +0xB8 = 2) drives the rear only (FUN_0025EBF8(car,
            // 0)) and the centre of mass goes to (x, 0, +0xB8 · z) of car +0xD8 (the first front wheel); 1 / 3: type 3
            // drives the front only and the COM goes to car +0xDC (the first rear wheel); the wheels' static loads redone.
            let front = matches!(sim.tune.drivetrain_type, 0 | 2);
            if front && sim.drive_type == 2 {
                sim.set_drivetrain(0);
            } else if !front && sim.drive_type == 3 {
                sim.set_drivetrain(1);
            }
            if let Some(w) = sim.wheels.iter().find(|w| w.front == front) {
                let c = Vec3::new(sim.cog.x, 0.0, sim.tune.wb8 * w.mount.z);
                sim.set_com_and_loads(c);
            }
            if a.burnout < 1.0 {
                a.burnout = (a.burnout + sim.tune.wac * dt).min(1.0);
            } else {
                self.burn_state = 2;
            }
            return;
        }
        if 0.0 < a.burnout {
            if self.burn_state != 3 && player && self.start_line.is_none() {
                self.stat_counts.extend(["gBRN", "nBRN"]);
            }
            self.burn_state = 3;
            if i.handbrake == 0.0 && free && 0 < down {
                let mut d = Vec3::ZERO;
                for &k in &sim.driven.wheels {
                    let w = &sim.wheels[k];
                    if w.contact {
                        d -= w.long_axis;
                    }
                }
                let push = d.normalize_or_zero() * (sign * sim.tune.wa8 * i.throttle * (1.0 - i.brake) * (1.0 - i.handbrake));
                if push != Vec3::ZERO {
                    let mass = sim.tune.mass;
                    world.physics.bodies[self.chassis].add_force(push * mass, true);
                }
            }
            a.burnout -= sim.tune.wb0 * dt;
            a.burnout = (a.burnout - (1.0 - i.throttle) * sim.tune.wac * dt).max(0.0);
        }
        if a.burnout == 0.0 {
            self.burn_state = 0;
            // The tune's all-wheel drive back (FUN_0025EBF8(car, 2 / 3)).
            if matches!(sim.tune.drivetrain_type, 2 | 3) && sim.drive_type != sim.tune.drivetrain_type {
                sim.set_drivetrain(sim.tune.drivetrain_type);
            }
        }
    }

    /// Builds the car from its exported scene: body bounds -> chassis box; tyre instances -> wheels.
    /// `up`: the ground normal to align to (FUN_002DCFD8), or None to stay level.
    pub fn new(world: &mut World, scene: &Scene, position: Vec3, heading: f32, up: Option<Vec3>, tune: Option<CarTune>) -> Result<Car> {
        let is_tyre = |name: &str| name.contains("tire.ppf");
        let is_rim = |name: &str| name.contains("rim.ppf");
        let is_brake = |name: &str| name.contains("brake.ppf");

        // Instance bounds in car space.
        let bounds = |i: usize| {
            let inst = &scene.instances[i];
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for v in scene.meshes[inst.mesh].primitives.iter().flat_map(|p| &p.vertices) {
                let w = inst.transform.transform_point3(Vec3::from(v.position));
                lo = lo.min(w);
                hi = hi.max(w);
            }
            (lo, hi)
        };

        let mut body_lo = Vec3::splat(f32::MAX);
        let mut body_hi = Vec3::splat(f32::MIN);
        let mut tyres = Vec::new();
        for (i, inst) in scene.instances.iter().enumerate() {
            let (lo, hi) = bounds(i);
            if is_tyre(&inst.name) {
                // The spin-blur looks sit on the still tyre.
                if inst.rim_look != 0 {
                    continue;
                }
                tyres.push((i, (lo + hi) * 0.5, (hi.y - lo.y) * 0.5));
            } else if !is_rim(&inst.name) && !is_brake(&inst.name) && !crate::exhaust_tips::is_tip(&inst.name) {
                body_lo = body_lo.min(lo);
                body_hi = body_hi.max(hi);
            }
        }
        // Four tyres, or two on a bike (the model's wheel count M+0x3814, FUN_002DC5B8).
        if tyres.len() != 4 && tyres.len() != 2 {
            bail!("car has {} tyres; expected 4, or 2 on a bike", tyres.len());
        }

        // Rims belong to the nearest tyre.
        // The game's cars face -Z (like a right-handed camera): front wheels have z < 0.
        let mut wheels: Vec<WheelVisual> = tyres.iter().map(|&(i, c, _)| WheelVisual { parts: vec![i], tyre_looks: Vec::new(), brakes: Vec::new(), spinners: Vec::new(), centre: c, front: c.z < 0.0 }).collect();
        // Calipers and the tyre's spin-blur looks belong to the nearest tyre too.
        for (i, inst) in scene.instances.iter().enumerate() {
            if is_tyre(&inst.name) && inst.rim_look != 0 {
                let (lo, hi) = bounds(i);
                let c = (lo + hi) * 0.5;
                if let Some(w) = wheels.iter_mut().min_by(|a, b| a.centre.distance(c).total_cmp(&b.centre.distance(c))) {
                    w.tyre_looks.push(i);
                }
            }
            if is_brake(&inst.name) {
                let (lo, hi) = bounds(i);
                let c = (lo + hi) * 0.5;
                if let Some(w) = wheels.iter_mut().min_by(|a, b| a.centre.distance(c).total_cmp(&b.centre.distance(c))) {
                    w.brakes.push(i);
                }
            }
        }
        for (i, inst) in scene.instances.iter().enumerate() {
            if is_rim(&inst.name) {
                let (lo, hi) = bounds(i);
                let c = (lo + hi) * 0.5;
                if let Some(w) = wheels.iter_mut().min_by(|a, b| a.centre.distance(c).total_cmp(&b.centre.distance(c))) {
                    if inst.name.ends_with("@spinner") { w.spinners.push(i) } else { w.parts.push(i) }
                }
            }
        }

        // Chassis: a box over the body from just above the axles to the roof; mass ~1400 kg (tune later, V-02).
        let axle_y = tyres.iter().map(|t| t.1.y).sum::<f32>() / tyres.len() as f32;
        let lo = Vec3::new(body_lo.x, axle_y, body_lo.z);
        let half = (body_hi - lo) * 0.5;
        let centre = (body_hi + lo) * 0.5;
        let rotation = ground_aligned(heading, up);
        if let Some(tune) = tune {
            let mounts: Vec<(bool, Vec3)> = wheels.iter().map(|w| (w.front, w.centre)).collect();
            let sim = CarSim::new(tune, &mounts);
            let sim_visual = sim.wheels.iter().map(|sw| wheels.iter().position(|v| v.centre == sw.mount).unwrap_or(0)).collect();
            // Fallback when the pack has no bound: a box over the body from axle height to the roof.
            let axle_y = wheels.iter().map(|w| w.centre.y).sum::<f32>() / wheels.len() as f32;
            let box_lo = Vec3::new(body_lo.x, axle_y, body_lo.z);
            let size = (body_hi - box_lo) * 0.5;
            let body = RigidBodyBuilder::dynamic()
                .pose(Pose::from_parts(position, rotation))
                .additional_mass_properties(sim.mass_properties())
                .gravity_scale(0.0)
                .can_sleep(false)
                .ccd_enabled(true);
            let chassis = world.physics.insert_body(body);
            // The game's bound: the car's type-3 hull (VehicleBound), convex, in model space. Without one, the
            // interim box (GU-16).
            let hull = sim.tune.bound.as_ref().and_then(|b| {
                let pts: Vec<Vec3> = b.vertices.iter().map(|v| Vec3::from(*v)).collect();
                ColliderBuilder::convex_hull(&pts)
            });
            let collider = hull
                .unwrap_or_else(|| ColliderBuilder::cuboid(size.x, size.y, size.z).translation((body_hi + box_lo) * 0.5))
                .density(0.0)
                .friction(sim.tune.bound_friction)
                .restitution(sim.tune.bound_elasticity)
                // The game multiplies a contact pair's materials (FUN_004DD248), car against car too.
                .friction_combine_rule(CoefficientCombineRule::Multiply)
                .restitution_combine_rule(CoefficientCombineRule::Multiply)
                // The contact suppression of Agro's strikes (props::ContactHooks).
                .active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS);
            world.physics.insert_collider(collider.collision_groups(groups(GROUP_CAR, Group::ALL)), Some(chassis));
            if !sim.tune.surfaces.list.is_empty() {
                world.apply_surfaces(&sim.tune.surfaces);
            }
            let controller = DynamicRayCastVehicleController::new(chassis);
            let spinners = vec![crate::car_bones::Spinner::default(); sim.wheels.len()];
            return Ok(Car {
                material_written: None,
                chassis,
                no_damage: false,
                controller,
                wheels,
                rest: scene.instances.iter().map(|i| i.transform).collect(),
                lods: scene.instances.iter().map(|i| i.lod).collect(),
                rim_looks: scene.instances.iter().map(|i| i.rim_look).collect(),
                lod_rule: scene.lod_rule,
                drop_shadow: scene.drop_shadow.clone(),
                parts: scene.instances.iter().map(|i| i.parts.clone()).collect(),
                body_nodes: body_nodes(scene),
                hidden: scene.instances.iter().map(|i| hide_part(&i.parts, |_| 0)).collect(),
                volumes: scene.camera_volumes.clone(),
                popup_bound: scene.popup_bound,
                volume_wheels: scene.volume_wheels.clone(),
                bones: Car::bones_of(scene),
                last_pose: None,
                part_bones: scene.instances.iter().map(|i| i.bone).collect(),
                spinners,
                spinner_kick: true,
                brake_temp: 0.0,
                spawn: (position, rotation),
                steer_angle: 0.0,
                // FUN_0050C280 / FUN_00416BB8: the bike object (FUN_00308F60) for a two-wheeler.
                arcade: sim.tune.arcade.clone().map(if sim.wheels.len() == 2 { crate::carsim::arcade::Arcade::new_bike } else { crate::carsim::arcade::Arcade::new }),
                drive_state: 1,
                shift_flags: 0,
                steer_out: 0.0,
                handbrake_out: 0.0,
                hill_look: 0.0,
                hill_cam: None,
                start_line: None,
                input_off: false,
                finish_steer: None,
                ghost: false,
                cloaked: false,
                wreck: None,
                stat_counts: Vec::new(),
                wipeout: None,
                in_fluid: false,
                fluid_level: 0.0,
                wheel_pushes: Vec::new(),
                probe_static: true,
                fluid_recovery: false,
                burn_state: 0,
                input_override: 0,
                grip: 1.0,
                respawn: None,
                health: sim.tune.damage.clone().map(crate::carsim::damage::Health::new),
                stuck: None,
                zone_handling: None,
                rider: None,
                rider_input: Default::default(),
                nitro: sim.tune.nitro.clone().map(crate::carsim::nitro::Nitro::new),
                slipstream: sim.tune.slipstream.clone().map(crate::carsim::slipstream::Slipstream::new),
                show_brakes: false,
                hydraulics: sim.tune.carcfg_wheels.as_ref().filter(|_| sim.tune.hydraulics.is_some()).map(|c| crate::carsim::hydraulics::Hydraulics { usable: c.hydraulics, ..Default::default() }),
                garage_suspension: false,
                air_ride: sim.tune.carcfg_wheels.as_ref().filter(|_| sim.tune.air_ride.is_some()).map(|c| crate::carsim::airride::AirRide {
                    usable: c.air,
                    offset: [sim.tune.wheel_front.suspension_offset, sim.tune.wheel_front.suspension_offset, sim.tune.wheel_back.suspension_offset, sim.tune.wheel_back.suspension_offset],
                    ..Default::default()
                }),
                hyd_flag: false,
                hyd_held: false,
                wheel_held: [false; 4],
                boost_fired: None,
                locks: 0,
                rumble: 0,
                sparks: Vec::new(),
                shake: None,
                zones: None,
                vinyl: None,
                paint: None,
                windows: None,
                sim: Some(sim),
                sim_visual,
            });
        }
        let body = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(position, rotation))
            .linear_damping(0.05)
            .angular_damping(0.5)
            .can_sleep(false)
            .ccd_enabled(true);
        let chassis = world.physics.insert_body(body);
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z).translation(centre).mass(1400.0).friction(0.3);
        world.physics.insert_collider(collider.collision_groups(groups(GROUP_CAR, Group::ALL)), Some(chassis));

        let mut controller = DynamicRayCastVehicleController::new(chassis);
        controller.index_up_axis = 1;
        controller.index_forward_axis = 2; // the car faces -Z: forward forces are negated below
        let suspension_rest = 0.25;
        let tuning = WheelTuning {
            suspension_stiffness: 30.0,
            suspension_compression: 2.4,
            suspension_damping: 3.0,
            max_suspension_travel: 0.3,
            side_friction_stiffness: 1.0,
            friction_slip: 2.2,
            max_suspension_force: 40000.0,
        };
        for &(_, c, radius) in &tyres {
            // Suspension anchor above the wheel centre so the rest position matches the model.
            let anchor = c + Vec3::Y * suspension_rest;
            controller.add_wheel(anchor, -Vec3::Y, -Vec3::X, suspension_rest, radius, &tuning);
        }

        Ok(Car {
            material_written: None,
            chassis,
            no_damage: false,
            controller,
            wheels,
            rest: scene.instances.iter().map(|i| i.transform).collect(),
            lods: scene.instances.iter().map(|i| i.lod).collect(),
            rim_looks: scene.instances.iter().map(|i| i.rim_look).collect(),
            lod_rule: scene.lod_rule,
            drop_shadow: scene.drop_shadow.clone(),
            parts: scene.instances.iter().map(|i| i.parts.clone()).collect(),
            body_nodes: body_nodes(scene),
            hidden: scene.instances.iter().map(|i| hide_part(&i.parts, |_| 0)).collect(),
            volumes: scene.camera_volumes.clone(),
            popup_bound: scene.popup_bound,
            volume_wheels: scene.volume_wheels.clone(),
            bones: Car::bones_of(scene),
            last_pose: None,
            part_bones: scene.instances.iter().map(|i| i.bone).collect(),
            spinners: Vec::new(),
            spinner_kick: false,
            brake_temp: 0.0,
            spawn: (position, rotation),
            steer_angle: 0.0,
            sim: None,
            sim_visual: Vec::new(),
            arcade: None,
            drive_state: 1,
            shift_flags: 0,
            steer_out: 0.0,
            handbrake_out: 0.0,
            hill_look: 0.0,
            hill_cam: None,
            start_line: None,
            input_off: false,
            finish_steer: None,
            ghost: false,
            cloaked: false,
            wreck: None,
            stat_counts: Vec::new(),
            wipeout: None,
            in_fluid: false,
            fluid_level: 0.0,
            wheel_pushes: Vec::new(),
            probe_static: true,
            fluid_recovery: false,
            burn_state: 0,
            input_override: 0,
            grip: 1.0,
            respawn: None,
            health: None,
            stuck: None,
            zone_handling: None,
            rider: None,
            rider_input: Default::default(),
            zones: None,
            vinyl: None,
            paint: None,
            windows: None,
            nitro: None,
            slipstream: None,
            show_brakes: false,
            hydraulics: None,
            garage_suspension: false,
            air_ride: None,
            hyd_flag: false,
            hyd_held: false,
            wheel_held: [false; 4],
            boost_fired: None,
            locks: 0,
            rumble: 0,
            sparks: Vec::new(),
            shake: None,
        })
    }

    /// One frame of the ported simulation.
    fn update_sim(&mut self, world: &mut World, controls: Controls) {
        let chassis = self.chassis;
        let speed = self.speed(world);
        let Some(sim) = &mut self.sim else { return };
        'controller: {
            if self.input_off {
                break 'controller;
            }
            if let Some(ai) = controls.ai {
                // FUN_0025F998: −1 → reverse (FUN_00267468), 1 → first unless already forward (FUN_002674A8).
                if ai.gear < 0 {
                    if sim.trans.gear != 0 {
                        sim.trans.set_gear(0);
                    }
                } else if 0 < ai.gear && sim.trans.gear < 2 {
                    sim.trans.set_gear(2);
                }
                if let Some(g) = ai.force_gear {
                    sim.trans.set_gear(g);
                    sim.trans.timer = 0.0;
                }
                sim.inputs = Inputs { steer: ai.steer, throttle: ai.throttle, brake: ai.brake, handbrake: ai.handbrake };
                // The AI driver's sticks and stunt button (+0x20 / +0x24 / +0x28 bit 0), for the arcade object and the rider.
                let flags = u32::from(ai.stunt);
                if let Some(a) = &mut self.arcade {
                    a.inputs = crate::carsim::arcade::ArcadeInputs { flags, stick_x: ai.stick_x, stick_y: ai.stick_y };
                }
                self.rider_input = crate::rider::Input { steer: ai.steer, stick_y: ai.stick_y, stick_x: ai.stick_x, flags };
                if ai.sliding {
                    sim.aero_scale = crate::ai_driver::SLIDE_AERO;
                }
                break 'controller;
            }
            // Pedals and gear selection: the player controller's drive state machine (FUN_0050EC10,
            // docs/formats/controls.md §2). Q (FUN_002C31D8) = the vehicle has two wheels (a bike): false for cars.
            let dz = |v: f32, d: f32| if v.abs() <= d { 0.0 } else { (v - v.signum() * d) / (1.0 - d) };
            let mut x = dz((controls.throttle - controls.brake).clamp(-1.0, 1.0), 0.4).clamp(-1.0, 1.0);
            if x.abs() < 0.0001 {
                x = 0.0;
            }
            let v = speed; // forward speed (positive forward)
            let abs_speed = sim.speed;
            let (mut thr, mut brk) = (0.0f32, 0.0f32);
            let mut s = self.drive_state;
            let mut dir = if s == 2 { -1 } else { 1 };
            if abs_speed < 4.47 && x == 0.0 {
                s = 0;
            }
            match s {
                1 => {
                    if x < 0.0 {
                        brk = -x;
                        thr = 0.01;
                        s = 3;
                    } else {
                        thr = x;
                    }
                }
                2 => {
                    if 0.0 < x {
                        brk = x;
                        s = 4;
                    } else if x < 0.0 {
                        thr = -x;
                    }
                }
                3 => {
                    if 0.0 < x {
                        thr = x;
                        s = 1;
                    } else if x == 0.0 {
                        thr = 0.01;
                    } else if 6.705 <= v {
                        brk = -x;
                        thr = 0.01;
                    } else {
                        brk = -x;
                        s = 0;
                    }
                }
                4 => {
                    if x < 0.0 {
                        thr = -x;
                        s = 2;
                    } else if x == 0.0 {
                        thr = 0.01;
                        s = 0;
                    } else if -6.705 < v {
                        brk = x;
                        s = 0;
                    } else {
                        thr = 1.0;
                        brk = x;
                    }
                }
                _ => {}
            }
            if s == 0 {
                s = if x < 0.0 { 2 } else { 1 };
                dir = if x < 0.0 { -1 } else { 1 };
            }
            self.drive_state = s;
            // Manual shift flags (controls.md 2.4): read with last frame's mode; untouched while automatic.
            if !sim.trans.automatic {
                self.shift_flags = if controls.shift_up { 0x100 } else if controls.shift_down { 0x200 } else { 0 };
            }
            // Flag 0x4 (FUN_0050B260) → the gearbox mode, rewritten every frame.
            sim.trans.automatic = !controls.manual;
            // FUN_002DDB10: flag 0x2 selects reverse (gear 0), flag 0x1 selects first if below it (FUN_002674A8).
            if dir < 0 {
                if sim.trans.gear != 0 {
                    sim.trans.set_gear(0);
                }
            } else if sim.trans.gear < 2 {
                sim.trans.set_gear(2);
            }
            let (throttle, brake) = (thr, brk);
            // Steering sign: the game's STEER_AXIS is A(0) = (LX byte − 127.5)/127.5 (controls.md §4.2), and the
            // DualShock LX byte is 0 at full left, so steer is positive to the right; the wheel angle a = −steer·
            // SteeringLimit about +Y (FUN_0023F7B8 rows (c,0,−s),(0,1,0),(s,0,c)) then turns the wheels right. Our
            // controls are +1 = left, hence the negation below.
            // Steering and handbrake shaping (FUN_0050CE60, controls.md §1.3-1.4) with the car's driver tune.
            let drv = sim.tune.driver.clone().unwrap_or_default();
            let approach = |a: f32, b: f32, s: f32| if a < b { (a + s).min(b) } else if b < a { (a - s).max(b) } else { a };
            // Pad shaping with the Steering Sensitivity option g: dz(s, min(0.2, 0.2 − 0.15 g)) then |s|^(2 − g).
            let s_in = controls.steer.clamp(-1.0, 1.0);
            let g = controls.sensitivity.clamp(-1.0, 1.0);
            let shaped = {
                let d = 0.2f32.min(0.2 - g * 0.75 * 0.2);
                let v = if s_in.abs() <= d { 0.0 } else { (s_in - s_in.signum() * d) / (1.0 - d) };
                (v.signum() * v.abs().powf(2.0 - g)).clamp(-1.0, 1.0)
            };
            // FUN_0059DB10: speed scale toward SSSValue at SSSThreshold.
            let k = if drv.sss_threshold == 0.0 {
                1.0
            } else if drv.sss_threshold <= abs_speed {
                drv.sss_value
            } else {
                let u = abs_speed / drv.sss_threshold;
                let w = if u <= 0.0 { 0.0 } else { (u * std::f32::consts::FRAC_PI_2).sin() };
                (drv.sss_value - 1.0) * w + 1.0
            };
            let prev = self.steer_out;
            // Arcade input flags (controls.md §3) in the game's steer sign (+ = right): 0x1 stunt held, 0x80 lean
            // trigger when the shaped steer crosses ±0.75 with the stunt held; stick X (§1.5) while 0x81 is set.
            let (g_shaped, g_prev) = (-shaped, -prev);
            let mut aflags = 0u32;
            if controls.stunt {
                aflags |= 1;
                let th = 0.75;
                if (th < g_shaped && g_prev <= th) || (g_shaped < -th && -th <= g_prev) {
                    aflags |= 0x80;
                }
            }
            let stick_x = if aflags & 0x81 == 0 {
                0.0
            } else {
                let raw = -s_in;
                let x = if raw.abs() <= 0.2 { 0.0 } else { (raw - raw.signum() * 0.2) / 0.8 };
                let prev_x = self.arcade.as_ref().map(|a| a.inputs.stick_x).unwrap_or(0.0);
                if 0.0 < drv.steer_rate && aflags & 0x80 == 0 { approach(prev_x, x, drv.steer_rate * crate::carsim::wheel::DT) } else { x }
            };
            if let Some(a) = &mut self.arcade {
                // Stick Y (controls.md §1.5: dz(A(1), 0.4), ramped like X). Interim (GU-18): from the pad's left stick
                // (up = negative, the PS2 axis convention); the keyboard has no axis 1 binding traced, so 0.
                let stick_y = if aflags & 0x81 == 0 {
                    0.0
                } else {
                    let raw = controls.stick_y;
                    let y = if raw.abs() <= 0.4 { 0.0 } else { (raw - raw.signum() * 0.4) / 0.6 };
                    if 0.0 < drv.steer_rate && aflags & 0x80 == 0 { approach(a.inputs.stick_y, y, drv.steer_rate * crate::carsim::wheel::DT) } else { y }
                };
                a.inputs = crate::carsim::arcade::ArcadeInputs { flags: aflags, stick_x, stick_y };
            }
            // Controller +0x1C (controls.md §1.6): 0 while leaning (flag 0x1), else y = dz(A(1), 0.8),
            // t = sign(y) · √|y|, approached at tune +0x30 · 0.5.
            self.hill_look = if aflags & 0x1 != 0 {
                0.0
            } else {
                let raw = controls.stick_y;
                let y = if raw.abs() <= 0.8 { 0.0 } else { (raw - raw.signum() * 0.8) / 0.2 };
                let t = if y == 0.0 { 0.0 } else { y.signum() * y.abs().sqrt() };
                if 0.0 < drv.steer_rate { approach(self.hill_look, t, drv.steer_rate * 0.5 * crate::carsim::wheel::DT) } else { t }
            };
            let mut out = if 0.0 < drv.drift_rate && 0.95 < shaped && k * 0.9 < prev {
                approach(prev, shaped, drv.drift_rate * crate::carsim::wheel::DT)
            } else if 0.0 < drv.drift_rate && shaped < -0.95 && prev < -k * 0.9 {
                approach(prev, shaped, drv.drift_rate * crate::carsim::wheel::DT)
            } else if drv.steer_rate <= 0.0 {
                shaped * k
            } else {
                approach(prev, shaped * k, drv.steer_rate * crate::carsim::wheel::DT)
            };
            out = out.clamp(-1.0, 1.0);
            self.steer_out = out;
            // The controller's +0x18 steer (game sign), +0x20 / +0x24 the sticks and +0x28 the action flags (0x1 the
            // stunt, 0x20 the look-back) as the rider reads them.
            let (stick_x, stick_y) = self.arcade.as_ref().map_or((0.0, 0.0), |a| (a.inputs.stick_x, a.inputs.stick_y));
            self.rider_input = crate::rider::Input { steer: -out, stick_y, stick_x, flags: aflags | if controls.lookback { crate::rider::LOOKBACK } else { 0 } };
            let h = if controls.handbrake { 1.0 } else { 0.0 };
            self.handbrake_out = if 0.0 < drv.handbrake_rate && self.handbrake_out < h {
                (self.handbrake_out + drv.handbrake_rate * crate::carsim::wheel::DT).min(h)
            } else {
                h
            };
            sim.inputs = Inputs { steer: -out, throttle, brake, handbrake: self.handbrake_out };
            // After the car write: flag 0x100 → FUN_00267128 (up), else 0x200 → FUN_002671A8 (down).
            if self.shift_flags & 0x100 != 0 {
                sim.trans.shift_up();
            } else if self.shift_flags & 0x200 != 0 {
                sim.trans.shift_down();
            }
        }
        // FUN_002DDBD8: the override flags +0x16C first.
        let f = self.input_override;
        if f & 1 != 0 {
            sim.inputs.brake = 0.0;
        } else if f & 2 != 0 {
            sim.inputs.brake = 1.0;
        }
        if f & 0x100 != 0 {
            sim.inputs.handbrake = 0.0;
        } else if f & 0x200 != 0 {
            sim.inputs.handbrake = 1.0;
        }
        if f & 8 != 0 {
            sim.inputs.throttle = 1.0;
        } else if f & 4 != 0 {
            sim.inputs.throttle = 0.0;
        }
        if f & 0x10 != 0 {
            sim.inputs.steer = -1.0;
        } else if f & 0x20 != 0 {
            sim.inputs.steer = 1.0;
        } else if f & 0x40 != 0 {
            sim.inputs.steer = -sim.inputs.steer;
        }
        Self::start_line_inputs(self.start_line, self.locks & locks::BO != 0, &mut self.arcade, &mut self.burn_state, sim);
        // The finish mode (FUN_002DDBD8, car +0x15C bit 2 for the player): full brake, no throttle, handbrake =
        // clamp(forward speed / speed (+0xB0), 0, 1), steering = +0x17C.
        if let Some(s) = self.finish_steer {
            let body = &world.physics.bodies[chassis];
            let fwd = (*body.rotation() * -Vec3::Z).dot(body.linvel());
            let h = if 0.0 < fwd && 0.0 < sim.speed { (fwd / sim.speed).min(1.0) } else { 0.0 };
            sim.inputs = Inputs { steer: s, throttle: 0.0, brake: 1.0, handbrake: h };
        }
        // Mode 2 (the wreck): full brake, no throttle or handbrake, steering = +0x17C.
        if let Some(w) = self.wreck {
            sim.inputs = Inputs { steer: w.steer, throttle: 0.0, brake: 1.0, handbrake: 0.0 };
        } else if self.wipeout.is_some() {
            // Mode 8 (the wipeout, 0x2DDFA4..0x2DE044): no throttle or handbrake, brake 0.5, and the steering eased
            // at 5 per second (the game step DAT_00618E20) towards the body's angular velocity +0x54 (world z),
            // clamped to ±1.
            let t = world.physics.bodies[chassis].angvel().z.clamp(-1.0, 1.0);
            let s = sim.inputs.steer;
            let step = 5.0 * crate::carsim::wheel::DT;
            let steer = if s < t { (s + step).min(t) } else if t < s { (s - step).max(t) } else { s };
            sim.inputs = Inputs { steer, throttle: 0.0, brake: 0.5, handbrake: 0.0 };
        }
        // 0x2DEED8..0x2DEF1C: in mode 2 or 8 the drag scale (car +8 → +4) is the car tune's +0xD0 when that is
        // below 1 (WD0; 1 in every exported car).
        if (self.wreck.is_some() || self.wipeout.is_some()) && sim.tune.wd0 < 1.0 {
            sim.aero_scale = sim.tune.wd0;
        }
        // FUN_002DDBD8 0x2DEF24..0x2DEF94 → FUN_002DF958: every wheel's grip scale +0x16C = car +0x140 (1.5, the
        // constructor FUN_002DBF10) with the aero scale below 1 or in mode 8 (wipeout) or 2 (wreck), else 10 with the
        // override bit 0x80 (the Ice powerup), else car +0x144.
        let k = if sim.aero_scale < 1.0 || self.wreck.is_some() || self.wipeout.is_some() { 1.5 } else if self.input_override & 0x80 != 0 { 10.0 } else { self.grip };
        for w in &mut sim.wheels {
            w.grip_scale = k;
        }
        // Out of free driving (car vt+0x34 false), after the mode's inputs (0x2DE048..0x2DE06C): the nitro's
        // FUN_002DA900 (firing off, the exhaust flame's +0x92 cleared) and the slipstream turbo's FUN_002E12D8, every
        // frame.
        if !self.free() {
            if let Some(n) = &mut self.nitro {
                n.halt();
            }
            if let Some(s) = &mut self.slipstream {
                s.stop();
            }
        }
        // In a mode other than the start line (car vt+0x34 false, +0x15C bit 0 clear): +0x150 = +0x14E = +0x14F = 0.
        if self.start_line.is_none() && !self.free() {
            if let Some(a) = &mut self.arcade {
                a.burnout = 0.0;
            }
            self.burn_state = 0;
        }
        // 0x2DE08C..0x2DE0A4: while the nitro fires (+0x180 → +0x20), throttle +0x70 = 1.
        if let Some(sim) = self.sim.as_mut()
            && self.nitro.as_ref().is_some_and(|n| n.active)
        {
            sim.inputs.throttle = 1.0;
        }
        let free = self.free();
        let race_clock = self.start_line;
        // 0x2DE5xx: with the arcade controller idle (none, or +0x10 = +0x12 = 0) and no burnout held (+0x150 ≤ 0 or no
        // handbrake), the centre of mass z goes back to the tune's (+0x20) and the wheels' static loads are redone.
        if let Some(sim) = self.sim.as_mut()
            && self.arcade.as_ref().is_none_or(|a| !a.busy())
            && (self.arcade.as_ref().is_none_or(|a| a.burnout <= 0.0) || sim.inputs.handbrake == 0.0)
        {
            let z = sim.tune.center_of_mass[2];
            if sim.cog.z != z {
                let c = Vec3::new(sim.cog.x, sim.cog.y, z);
                sim.set_com_and_loads(c);
            }
        }
        self.burnout_step(world, race_clock, free, controls.ai.is_none());
        // The tail of FUN_002DDBD8: with +0xBC > 0 and the handbrake on, the centre of mass height eases towards
        // y + (+0xBC·y − y)·handbrake at 5·y per second (y the tune's CenterOfMass y), FUN_002DDB98 only.
        if let Some(sim) = self.sim.as_mut()
            && 0.0 < sim.tune.wbc
            && 0.0 < sim.inputs.handbrake
        {
            let ty = sim.tune.center_of_mass[1];
            let target = ty + (sim.tune.wbc * ty - ty) * sim.inputs.handbrake;
            sim.ease_com_height(target, 5.0);
        }
        let Some(sim) = self.sim.as_mut() else { return };
        let body = &world.physics.bodies[chassis];
        // Car slots +0x10 (the wrapper's FUN_002DF0C8) and +0x14 of the dispatcher FUN_002C3338.
        let arcade_blocks = self.arcade.as_ref().map_or(true, |a| a.busy());
        let up_y = (body.rotation() * Vec3::Y).y;
        let (friction, elasticity) = sim.wrapper_kinematics(arcade_blocks, up_y, body.translation());
        // FUN_002DF0C8 before the core step FUN_00260E88: a burnout holds the engine at no less than burnout · ω at
        // OptRPM (car +0x150, engine +0x44).
        if let Some(b) = self.arcade.as_ref().map(|a| a.burnout).filter(|b| 0.0 < *b) {
            sim.engine.omega = sim.engine.omega.max(b * sim.engine.omega_opt);
        }
        set_material(world, chassis, (friction, elasticity));
        self.material_written = Some((friction, elasticity));
        let body = &world.physics.bodies[chassis];
        sim.step_inputs(body);
        // The aero's controller (+0x1C) is only set for a player's two-wheeler (FUN_0050B920, 0x50BB14).
        sim.tuck = controls.ai.is_none() && sim.wheels.len() == 2 && self.arcade.as_ref().is_some_and(|a| a.inputs.flags & 1 != 0 && a.inputs.stick_y < -0.5);
        let probes = sim.probes(body);
        // The level's batch probe: the car's own instance skipped, the lists of +0xC0 (static, active, inactive) and the
        // objects whose types meet +0xBC, every one but for an eliminated racer (0x800, FUN_002F3860).
        let ghost = body.colliders().iter().any(|&c| world.physics.colliders.get(c).is_some_and(|c| c.collision_groups().memberships.intersects(GROUP_GHOST)));
        let probe_static = self.probe_static;
        let cast = |o: Vec3, d: Vec3, len: f32| wheel_probe(world, chassis, probe_static, ghost, o, d, len);
        let mut raw: Vec<Option<(ColliderHandle, f32, Vec3)>> = probes.iter().map(|&(o, d, len)| cast(o, d, len)).collect();
        let mut points: Vec<Vec3> = probes.iter().zip(&raw).map(|(&(o, d, _), h)| o + d * h.map_or(0.0, |h| h.1)).collect();
        // A two-wheeler's extra probes: the nearest remapped hit becomes the wheel's contact (FUN_0025FEB8).
        for (k, o, d, len, h) in sim.extra_probes(body) {
            if let Some((c, toi, normal)) = cast(o, d, len) {
                let t = toi + h;
                if raw[k].is_none_or(|(_, m, _)| t < m) {
                    raw[k] = Some((c, t, normal));
                    points[k] = o + d * toi;
                }
            }
        }
        // The level object under each wheel (wheel +0x48): not the city's or the static props'.
        let under: Vec<Option<RigidBodyHandle>> = raw
            .iter()
            .map(|h| {
                let c = world.physics.colliders.get((*h)?.0)?;
                if c.collision_groups().memberships.intersects(GROUP_CITY | GROUP_STATIC_PROP) {
                    return None;
                }
                c.parent()
            })
            .collect();
        sim.grounds = under
            .iter()
            .zip(&points)
            .map(|(h, &p)| {
                let b = world.physics.bodies.get((*h)?)?;
                let mut velocity = if b.is_dynamic() { b.velocity_at_point(p) } else { b.linvel() };
                // A thrown rider's (the articulated collider's vt+0x40 FUN_0057E1D8): each axis within ±20.
                if world.physics.colliders.get(b.colliders().first().copied()?).is_some_and(|c| c.collision_groups().memberships.intersects(crate::ragdoll::GROUP_RIDER)) {
                    velocity = velocity.clamp(Vec3::splat(-20.0), Vec3::splat(20.0));
                }
                Some(crate::carsim::car::Ground { velocity, mass: b.mass(), active: b.is_dynamic() })
            })
            .collect();
        let hits: Vec<Option<(f32, Vec3)>> = raw.iter().map(|h| h.map(|(_, t, n)| (t, n))).collect();
        // The hit polygon's surface (bound material list → physicslist.txt); none on untagged colliders.
        sim.wheel_surfaces = raw
            .iter()
            .map(|h| {
                let (handle, _, _) = (*h)?;
                let tag = world.physics.colliders.get(handle)?.user_data as usize;
                let name = world.surface_names.get(tag.checked_sub(1)?)?;
                sim.surfaces.index_of(name)
            })
            .collect();
        let body = &mut world.physics.bodies[chassis];
        sim.step(body, &hits);
        // FUN_004F1E88: the tyres' force on what they stand on, at the contact point. An active body takes it for the
        // step; an inactive one waits for `wheel_push` (its activation threshold).
        for ((w, h), &at) in sim.wheels.iter().zip(&under).zip(&points) {
            let Some(h) = h.filter(|_| w.push != Vec3::ZERO) else { continue };
            match world.physics.bodies.get_mut(h) {
                Some(b) if b.is_dynamic() => {
                    log::trace!("wheel on a body of {:.0} kg: {:.0} N", b.mass(), w.push.length());
                    let rider = b.colliders().first().and_then(|&c| world.physics.colliders.get(c)).is_some_and(|c| c.collision_groups().memberships.intersects(crate::ragdoll::GROUP_RIDER));
                    if rider {
                        // It integrates its own velocity ([`Car::rider_pre_step`]).
                        b.add_force_at_point(w.push, at, true);
                    } else {
                        b.apply_impulse_at_point(w.push * crate::carsim::wheel::DT, at, true);
                    }
                }
                Some(_) => self.wheel_pushes.push(WheelPush { body: h, impulse: w.push / 30.0, at }),
                None => {}
            }
        }
        let body = &mut world.physics.bodies[chassis];
        // The arcade controller (owner +0x28, vtable 0x627850, slot +0x14 = FUN_002D53E0) runs last in FUN_002C3338.
        if let Some(arcade) = &mut self.arcade
            && arcade.bike.is_some()
        {
            // A two-wheeler's object (FUN_00308F60, update FUN_00309070), which returns at once in the wreck and
            // wipeout modes (car +0x15C bits 1 / 3).
            if self.wreck.is_none() && self.wipeout.is_none() {
                arcade.bike_update(sim, body, controls.ai.is_some(), self.locks & locks::IAC != 0);
            }
        } else if let Some(arcade) = &mut self.arcade {
            // FUN_002D53E0 order: A/C (drift), B (airtime), D (lean), F (turn).
            arcade.drift(sim, body);
            arcade.airtime(sim);
            // The `2WD` lock (car +0x14C bit 1, 0x2D630C) skips D; the `IAC` lock (bit 0, 0x2D7CEC) skips H.
            if self.locks & locks::TWO_WD == 0
                && let Some(com) = arcade.lean(sim, body)
            {
                sim.cog = com;
            }
            // E follows D's exit (or comes straight here with the `2WD` lock).
            arcade.wheelie(sim, body);
            arcade.turn(sim, body);
            arcade.wobble(sim, body);
            if self.locks & locks::IAC == 0 {
                arcade.air_control(sim, body, controls.ai.is_some());
            }
        }
        // The owner update FUN_002C35F8: FUN_002C34B0 per wheel's tyre track.
        sim.tracks.feed(&sim.wheels);
        sim.fluid_step(body, self.in_fluid);
        // The body's own velocity step (implicit suspension damping, speed limits); Rapier then moves and collides.
        sim.integrate(body);
    }

    /// Applies controls and advances the vehicle by one physics step (call before `PhysicsWorld::step`).
    pub fn update(&mut self, world: &mut World, controls: Controls, dt: f32) {
        if controls.reset {
            self.reset(world);
        }
        // The car update's vinyl steps (FUN_002C87E0 → FUN_002C8858): damaged zones into the vinyl texture.
        if let (Some(zones), Some(vinyl)) = (&mut self.zones, &mut self.vinyl) {
            zones.draw_vinyl(vinyl);
        }
        if let Some(zones) = &mut self.zones {
            zones.apply_windows();
        }
        if self.sim.is_some() {
            self.update_sim(world, controls);
            return;
        }
        let speed = self.speed(world);
        // Speed-sensitive steering with a rate limit, like most arcade racers.
        let max_steer = 0.55 / (1.0 + speed.abs() * 0.035);
        let target = controls.steer * max_steer;
        self.steer_angle += (target - self.steer_angle).clamp(-3.0 * dt, 3.0 * dt);

        // Throttle forward; brake pedal brakes when moving forward, reverses when (nearly) stopped.
        let forward_speed = speed;
        let (engine, brake) = if controls.brake > 0.05 && forward_speed < 1.0 {
            (-controls.brake * 2500.0, 0.0)
        } else {
            (controls.throttle * 5500.0, controls.brake * 60.0)
        };
        for (i, wheel) in self.controller.wheels_mut().iter_mut().enumerate() {
            let front = self.wheels[i].front;
            wheel.steering = if front { self.steer_angle } else { 0.0 };
            wheel.engine_force = if front { 0.0 } else { -engine }; // rear-wheel drive; -Z is forward
            wheel.brake = brake + if controls.handbrake && !front { 120.0 } else { 0.0 };
            wheel.side_friction_stiffness = if controls.handbrake && !front { 0.35 } else { 1.0 };
        }
        let chassis = self.chassis;
        let PhysicsWorld { broad_phase, narrow_phase, bodies, colliders, .. } = &mut world.physics;
        let queries = broad_phase.as_query_pipeline_mut(
            narrow_phase.query_dispatcher(),
            bodies,
            colliders,
            QueryFilter::exclude_dynamic().exclude_rigid_body(chassis),
        );
        self.controller.update_vehicle(dt, queries);
    }

    /// FUN_002DD2B8 (the racer respawn's placement, via FUN_003FC5B0): a ray from `at` + 1 m down to `at` − 3 m
    /// (collision mask 0x800); the frame from the hit normal (x = n × the heading's z, z = x × n; world up without a
    /// hit, `ground_aligned`); the body point +0x84 (the rigid body's centre of mass here) = the hit, or `at` without
    /// one, plus ModelOffset (car +0x50..+0x58) in world axes; velocities zeroed and a gear above neutral set to first
    /// (FUN_002674F0(trans, 2)).
    pub fn place_on_ground(&mut self, world: &mut World, at: Vec3, heading: f32) {
        let hit = world.ground_hit(at.x, at.z, at.y + 1.0).filter(|(g, _)| *g >= at.y - 3.0);
        let (p, n) = match hit {
            Some((y, n)) => (Vec3::new(at.x, y, at.z), Some(n)),
            None => (at, None),
        };
        let rot = ground_aligned(heading, n);
        let offset = self.sim.as_ref().map_or(Vec3::ZERO, |s| s.cg_offset);
        let body = &mut world.physics.bodies[self.chassis];
        // The body's origin is the model origin; its centre of mass sits at + R·offset (carsim `cg_offset`).
        body.set_position(Pose::from_parts(p + offset - rot * offset, rot), true);
        body.set_linvel(Vec3::ZERO, true);
        body.set_angvel(Vec3::ZERO, true);
        if let Some(sim) = &mut self.sim {
            if 1 < sim.trans.gear {
                sim.trans.set_gear(2);
            }
        }
    }

    /// Debug teleport (E-09): places the car at (x, z) with `heading`, on the ground found by a ray from `y` + 1 down
    /// to `y` − 3 (as the spawn placement FUN_002DCFD8) or, without a hit, from 300 m down; aligned to the ground
    /// normal, at rest. Returns false when there is no ground.
    pub fn teleport(&mut self, world: &mut World, at: Vec3, heading: f32) -> bool {
        let hit = world.ground_hit(at.x, at.z, at.y + 1.0).filter(|(g, _)| *g >= at.y - 3.0).or_else(|| world.ground_hit(at.x, at.z, 300.0));
        let Some((y, n)) = hit else { return false };
        let body = &mut world.physics.bodies[self.chassis];
        body.set_position(Pose::from_parts(Vec3::new(at.x, y, at.z), ground_aligned(heading, Some(n))), true);
        body.set_linvel(Vec3::ZERO, true);
        body.set_angvel(Vec3::ZERO, true);
        if let Some(sim) = &mut self.sim {
            sim.reset();
        }
        if let Some(a) = &mut self.arcade {
            a.reset();
        }
        true
    }

    pub fn reset(&mut self, world: &mut World) {
        // The car reset FUN_002DC090 refills the nitro (FUN_002DA428); its FUN_002DC140 (0x2DC0F4) sets car +0xC0 bit 0.
        self.probe_static = true;
        self.leave_fluid();
        if let Some(n) = &mut self.nitro {
            n.reset();
        }
        if let Some((at, heading)) = self.respawn {
            if self.teleport(world, at, heading) {
                return;
            }
        }
        let body = &mut world.physics.bodies[self.chassis];
        let (p, r) = self.spawn;
        // Respawn where the car is now (upright, a little above), or at the spawn point if it fell out.
        let here = body.translation();
        let pos = if here.y > -50.0 { here + Vec3::Y * 1.5 } else { p };
        let yaw = self.heading(world);
        let body = &mut world.physics.bodies[self.chassis];
        body.set_position(Pose::from_parts(pos, if here.y > -50.0 { Quat::from_rotation_y(yaw) } else { r }), true);
        body.set_linvel(Vec3::ZERO, true);
        body.set_angvel(Vec3::ZERO, true);
        if let Some(sim) = &mut self.sim {
            sim.reset();
        }
        if let Some(a) = &mut self.arcade {
            a.reset();
        }
    }

    /// Forward speed in m/s (negative when reversing).
    /// The car's bound as a traffic obstacle (the player object's vt+0x14, 0x51B8A8): (AABB max x, AABB max z,
    /// bounding radius +0x38); None without an exported bound.
    /// The car bound's AABB max y (FUN_0025D950 +0x18; the 350Z's 1.304), 0 without an exported bound.
    pub fn bound_top(&self) -> f32 {
        self.sim.as_ref().and_then(|s| s.tune.bound.as_ref()).map_or(0.0, |b| b.max[1])
    }

    /// The bound's centroid (+0x20, its byte +6 set) in model space, else None: FUN_0046BD48's place.
    pub fn bound_centroid(&self) -> Option<Vec3> {
        let b = self.sim.as_ref()?.tune.bound.as_ref()?;
        (b.centroid.len() == 3).then(|| Vec3::new(b.centroid[0], b.centroid[1], b.centroid[2]))
    }

    /// The bound's AABB (FUN_0025D950 +0x08 / +0x14), None without an exported bound.
    pub fn bound_box(&self) -> Option<(Vec3, Vec3)> {
        let b = self.sim.as_ref()?.tune.bound.as_ref()?;
        (!b.vertices.is_empty()).then(|| b.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(*v)), hi.max(Vec3::from(*v)))))
    }

    /// The bound's AABB max z (FUN_0025D950 +0x1C), 0 without an exported bound.
    pub fn bound_max_z(&self) -> f32 {
        self.sim.as_ref().and_then(|s| s.tune.bound.as_ref()).map_or(0.0, |b| b.max[2])
    }

    pub fn bound_extents(&self) -> Option<(f32, f32, f32)> {
        let b = self.sim.as_ref()?.tune.bound.as_ref()?;
        (b.radius > 0.0).then_some((b.max[0], b.max[2], b.radius))
    }

    pub fn speed(&self, world: &World) -> f32 {
        let body = &world.physics.bodies[self.chassis];
        body.linvel().dot(body.rotation() * -Vec3::Z)
    }

    /// Sideways speed in m/s (positive = sliding to the car's right); drives the skid sound.
    pub fn lateral_speed(&self, world: &World) -> f32 {
        let body = &world.physics.bodies[self.chassis];
        body.linvel().dot(body.rotation() * Vec3::X)
    }

    /// FUN_0023FB18 with the order "zxy" (0x661EB0): the yaw atan2(z.x, z.z) of the car matrix.
    pub fn yaw_zxy(&self, world: &World) -> f32 {
        let z = world.physics.bodies[self.chassis].rotation() * Vec3::Z;
        z.x.atan2(z.z)
    }

    pub fn heading(&self, world: &World) -> f32 {
        let f = world.physics.bodies[self.chassis].rotation() * -Vec3::Z;
        f.x.atan2(f.z)
    }

    /// The chase camera's per-frame inputs (docs/formats/camera.md).
    pub fn camera_input(&self, world: &World) -> crate::camera::CameraInput {
        let body = &world.physics.bodies[self.chassis];
        match &self.sim {
            Some(sim) => crate::camera::CameraInput {
                pose: self.pose(world),
                speed: sim.speed,
                reverse: sim.trans.gear == 0,
                model_offset_y: sim.tune.model_offset[1],
                aero_scale: sim.aero_scale,
                fluid: self.in_fluid.then_some(self.fluid_level),
                wheel_slopes: sim.wheels.iter().filter(|w| w.on_ground).map(|w| w.long_axis.y).collect(),
                velocity: body.linvel(),
                airtime: sim.airtime,
                wheel_z: sim.wheels.first().zip(sim.wheels.last()).map(|(a, b)| (a.mount.z, b.mount.z)),
                arcade_hold: false,
                nitro_fov: self.nitro.as_ref().map_or(0.0, |n| n.fov),
                slip_fov: self.slipstream.as_ref().map_or(0.0, |s| s.fov),
                slip_dist: self.slipstream.as_ref().map_or(1.0, |s| s.dist),
                hill: self.hill_cam.map(|r| hill_term(self.hill_look, r)),
            },
            None => crate::camera::CameraInput { pose: self.pose(world), speed: body.linvel().length(), aero_scale: 1.0, ..Default::default() },
        }
    }

    /// The LOD level the car draw picks (FUN_002FD818 then FUN_002A7DC0, car-definition.md "LOD selection"):
    /// distances D0 · f and Di · f · k (i ≥ 1), f = 1 or 0.4 / the horizontal frustum slope when that is below 0.4,
    /// k = 2·(1 − |v · z|) + 1 with v the unit vector from the car to the eye and z the car's +Z axis; with d' = the
    /// view depth of the lodgroup centre minus its radius, the level rises from 0 while it is below 3 and d' is
    /// beyond its distance. Level 3 draws nothing (no `vlow` mesh). None without a rule (all parts drawn).
    pub fn lod_level(&self, chassis: Mat4, view: Mat4, eye: Vec3, slope_x: f32) -> Option<u8> {
        // Settings `lod_bias` scales the switch distances (PC-03; 1 = the traced ones).
        let mut r = self.lod_rule?;
        let bias = crate::settings::lod_bias();
        for d in &mut r[..3] {
            *d *= bias;
        }
        Some(lod_level(&r, chassis, view, eye, slope_x))
    }

    /// The distance level FUN_002FD818 picks mem 40.x by (0x2FEBF8..0x2FEC40, `envmap::mem40_level`): the distance from
    /// the camera position (FUN_0039D698) to the car's +0xC4 position (taken as the chassis position, inference) against
    /// the lodgroup distances as `lod_level` rewrites them. 0 without a LOD rule.
    pub fn mem40_level(&self, chassis: Mat4, eye: Vec3, slope_x: f32) -> u8 {
        let Some(mut r) = self.lod_rule else { return 0 };
        let bias = crate::settings::lod_bias();
        for d in &mut r[..3] {
            *d *= bias;
        }
        let f = if slope_x < 0.4 { 0.4 / slope_x } else { 1.0 };
        let pos = chassis.w_axis.truncate();
        let z = chassis.z_axis.truncate().normalize_or_zero();
        let k = 2.0 * (1.0 - (eye - pos).normalize_or_zero().dot(z).abs()) + 1.0;
        mc3_render::envmap::mem40_level([r[0] * f, r[1] * f * k, r[2] * f * k], pos.distance(eye))
    }

    /// Collapses the instances not in `level` (parts of other LOD levels; every tagged part at level 3).
    pub fn apply_lod(&self, transforms: &mut [Mat4], level: Option<u8>) {
        let Some(level) = level else { return };
        for (t, lod) in transforms.iter_mut().zip(&self.lods) {
            if lod.is_some_and(|l| l != level) {
                *t = Mat4::ZERO;
            }
        }
    }

    /// Redraws the tyres and rims for another carcfg than the one the export sized them with (the car draw scales the
    /// tyre by (2 · width, diameter, diameter) and the rim by the same matrix with its radial rows × the profile's
    /// ratio, i.e. to the rim diameter; car-definition.md "Tyre size"): each wheel's tyre (its first part) is scaled
    /// about the wheel centre in car space by (width, diameter) of `to` over `from`, its rims by (width, rim diameter).
    pub fn rescale_wheels(&mut self, from: &crate::carsim::carcfg::WheelSettings, to: &crate::carsim::carcfg::WheelSettings) {
        // The model's wheel diameters: 2 × the front-left / rear-left hub heights (FUN_002CA730).
        let left = |front: bool| self.wheels.iter().filter(|w| w.front == front).min_by(|a, b| a.centre.x.total_cmp(&b.centre.x)).map_or(-0.3, |w| 2.0 * w.centre.y);
        let model = [left(true), left(false)];
        let (d0, d1) = (from.diameters(model), to.diameters(model));
        log::debug!("wheels rescaled: tyre diameter {d0:?} -> {d1:?}, width {:?} -> {:?}, rim {:?} -> {:?}", from.width, to.width, from.rim, to.rim);
        for w in &self.wheels {
            let a = if w.front { 0 } else { 1 };
            let sx = to.width[a] / from.width[a].max(1e-6);
            let tyre = Mat4::from_scale(Vec3::new(sx, d1[a] / d0[a].max(1e-6), d1[a] / d0[a].max(1e-6)));
            let rim = Mat4::from_scale(Vec3::new(sx, to.rim[a] / from.rim[a].max(1e-6), to.rim[a] / from.rim[a].max(1e-6)));
            let about = |s: Mat4| Mat4::from_translation(w.centre) * s * Mat4::from_translation(-w.centre);
            for (k, &part) in w.parts.iter().enumerate() {
                self.rest[part] = about(if k == 0 { tyre } else { rim }) * self.rest[part];
            }
            for &part in &w.tyre_looks {
                self.rest[part] = about(tyre) * self.rest[part];
            }
            for &part in &w.spinners {
                self.rest[part] = about(rim) * self.rest[part];
            }
            // The caliper's axle row is the tyre's 2 · width (FUN_00304278).
            for &part in &w.brakes {
                self.rest[part] = about(Mat4::from_scale(Vec3::new(sx, 1.0, 1.0))) * self.rest[part];
            }
        }
    }

    /// The posable skeleton of an exported car (`Scene::skeleton` / `bone_rig`).
    fn bones_of(scene: &Scene) -> Option<crate::car_bones::Bones> {
        (!scene.skeleton.is_empty()).then(|| crate::car_bones::Bones::new(crate::car_bones::Skeleton::new(&scene.skeleton), scene.bone_rig.clone().unwrap_or_else(|| mc3_assets::BoneRig { trunk: -1, neon_shadow: -1, handlebars: -1, ..Default::default() })))
    }

    /// One car update's bone writers (FUN_002FC880; car_bones.rs) and the spinner inserts (FUN_002F8580's tail), with
    /// the frame step `dt`. Run after the exhaust effect, which reads the previous frame's bones as the game's does.
    /// `ground_hit` is the draw object's ground probe (FUN_002F7F80), asked only for a car with a neon shadow bone.
    pub fn update_bones(&mut self, world: &World, dt: f32, garage: bool, garage_raised: Option<bool>, lights: bool, ground_hit: impl FnOnce(&Car) -> Option<(Vec3, Vec3, f32)>) {
        if let Some(sim) = &self.sim {
            for (sp, w) in self.spinners.iter_mut().zip(&sim.wheels) {
                sp.step(w.spin, w.mount.x < 0.0, dt);
                if self.spinner_kick {
                    sp.kick(w.mount.x < 0.0, dt);
                }
            }
            self.spinner_kick = false;
            self.brake_temp = brake_temp(self.brake_temp, sim.inputs.brake, world.physics.bodies[self.chassis].linvel().length(), dt);
        }
        // The trunk spring samples the body's velocity at the bone's stored world position, the previous update's
        // (FUN_002FA600, 0x2FA6A0..0x2FA6EC).
        let stored = self.bone_pose(world);
        let body = &world.physics.bodies[self.chassis];
        let pose = Mat4::from_rotation_translation(*body.rotation(), body.translation());
        self.last_pose = Some(pose);
        // FUN_002F7F80's +0xE0: the ground frame, or on a miss the car's matrix with y = −10000.
        let ground = if self.bones.as_ref().is_some_and(|b| 0 <= b.rig.neon_shadow) {
            let rot = glam::Mat3::from_quat(*body.rotation());
            let frame = match crate::neon::ground_frame(rot, ground_hit(self), crate::neon::ground_lift(garage, self.wheels.len() == 2)) {
                Some((m, p, _)) => Mat4::from_cols(m.x_axis.extend(0.0), m.y_axis.extend(0.0), m.z_axis.extend(0.0), p.extend(1.0)),
                None => {
                    let mut m = pose;
                    m.w_axis.y = -10000.0;
                    m
                }
            };
            pose.inverse() * frame
        } else {
            Mat4::IDENTITY
        };
        let handlebar = self.rider.as_ref().map(|r| r.handlebar());
        let Some(bones) = &mut self.bones else { return };
        let sim = self.sim.as_ref();
        let zones = self.zones.as_ref();
        let inputs = crate::car_bones::Inputs {
            dt,
            throttle: sim.map_or(0.0, |s| s.inputs.throttle),
            brake: sim.map_or(0.0, |s| s.inputs.brake),
            speed: sim.map_or(0.0, |s| s.speed),
            vibration: sim.map_or(0.0, |s| s.engine.vibration),
            damage: self.health.as_ref().map(|h| h.fraction()),
            rear_dents: [6, 7, 8].map(|k| zones.map_or(0.0, |z| z.dent(k))),
            trunk_drawn: zones.is_some_and(|z| z.applied.get(9).copied().unwrap_or(false)),
            garage_raised,
            lights,
            ground,
            handlebar,
        };
        bones.update(&inputs, |p| body.velocity_at_point(stored.transform_point3(p)).y);
    }

    /// The car matrix the stored bone worlds stand on: the game keeps them in world space (render +0xD0 → +8) and
    /// rebuilds them at the end of the car update, so the exhaust effect and the engine smoke read the previous frame's.
    pub fn bone_pose(&self, world: &World) -> Mat4 {
        self.last_pose.unwrap_or_else(|| self.pose(world))
    }

    /// The wheel count (the game's model M+0x3814, FUN_002DC5B8: 2 for a bike's `whl_l0` / `whl_l1` only).
    pub fn wheel_count(&self) -> usize {
        self.wheels.len()
    }

    pub fn pose(&self, world: &World) -> Mat4 {
        let body = &world.physics.bodies[self.chassis];
        Mat4::from_rotation_translation(*body.rotation(), body.translation())
    }

    /// World transforms for every instance of the car scene: body parts follow the chassis; wheels also follow
    /// their suspension, steering and spin.
    /// With the chassis at `chassis` (the current pose or one interpolated between physics steps).
    /// Picks the body parts the car's `.carcfg` selects (`value(key)`, 0 without one): FUN_00302478 draws a part's node
    /// only when its index in every slot table on its path is the car's (customisation.md "Body parts").
    pub fn select_parts(&mut self, value: impl Fn(&str) -> i32) {
        // The side exhaust also needs `UseSideExhaust` (FUN_002F94C8 tests car +0x11EC with +0x11E8).
        if let Some(b) = &mut self.bones {
            // The car object's +0x118C, +0x11EC / +0x11E8 and +0x1200 (`BlowerIdx` − 1) for the bone writers.
            b.config = crate::car_bones::Config {
                rear_bumper: value("RearBumperIdx"),
                use_side: value("UseSideExhaust") != 0,
                side: value("ExhaustSide"),
                kit: value("BlowerIdx") - 1,
                half_raise: b.rig.half_raise,
            };
        }
        // The car object's +0x11A8 (`WheelieBarIdx`) decides the arcade wheelie (FUN_0050C280 / FUN_00416BB8).
        if let Some(a) = &mut self.arcade {
            a.set_wheelie_bar(value("WheelieBarIdx"));
        }
        // The rear tips need it clear, and stand on the shown rear bumper's outlets (FUN_00304278, exhaust_tips.rs).
        let side = value("UseSideExhaust") != 0;
        let value = |k: &str| match k {
            "ExhaustSide" if !side => -1,
            crate::exhaust_tips::OUTLET if side => -1,
            crate::exhaust_tips::OUTLET => value("RearBumperIdx"),
            _ => value(k),
        };
        self.hidden = self.parts.iter().map(|p| hide_part(p, &value)).collect();
    }

    /// Keeps another car's part choice (the same scene respawned, e.g. in a new city).
    pub fn keep_parts(&mut self, other: &Car) {
        if other.hidden.len() == self.hidden.len() {
            self.hidden = other.hidden.clone();
        }
    }

    /// Hides the body parts whose camera volume holds the eye (R-27): each car update (FUN_002FC880 0x2FD22C) moves
    /// view 0's camera position into car space and FUN_00308030 tests it against the model's volumes; the draw
    /// (FUN_002FD818 0x2FE5A0..) then leaves out, for that draw, the node bound to each volume holding it, with the
    /// nodes under it (the bound node of the front / rear bumper, side skirt, hood and taillight slots, and the last
    /// pop-up headlight entry). Kinds 18..21 gate the parts draw's wheel loops (FUN_00304278 arguments 7..10): the
    /// wheel of `whl_l0`, `whl_l1`, `whl_r0`, `whl_r1` (tyre, rim and brake) is left out while the eye is inside.
    pub fn hide_inside(&self, transforms: &mut [Mat4], chassis: Mat4, eye: Vec3) {
        self.cull_inner_rims(transforms, eye);
        self.pick_rims(transforms, eye);
        if self.volumes.is_empty() {
            return;
        }
        let p = chassis.inverse().transform_point3(eye);
        for (kind, planes) in &self.volumes {
            let Some(Some(bone)) = kind.checked_sub(18).and_then(|k| self.volume_wheels.get(k as usize)) else { continue };
            if !volume_holds(planes, p) {
                continue;
            }
            // The visual wheel on that bone (the wheel visuals sit at the axle bones).
            let bone = Vec3::from(*bone);
            let Some(w) = self.wheels.iter().filter(|w| w.centre.distance(bone) < 0.5).min_by(|a, b| {
                a.centre.distance(bone).total_cmp(&b.centre.distance(bone))
            }) else {
                continue;
            };
            for &i in w.parts.iter().chain(&w.tyre_looks).chain(&w.brakes).chain(&w.spinners) {
                if let Some(t) = transforms.get_mut(i) {
                    *t = Mat4::ZERO;
                }
            }
        }
        let inside: Vec<(&str, Option<u8>)> = self
            .volumes
            .iter()
            .filter(|(_, planes)| volume_holds(planes, p))
            .filter_map(|&(kind, _)| {
                let key = volume_key(kind)?;
                if kind == 12 { Some((key, Some(self.popup_bound?))) } else { Some((key, None)) }
            })
            .collect();
        if inside.is_empty() {
            return;
        }
        for (t, parts) in transforms.iter_mut().zip(&self.parts) {
            if parts.iter().any(|(k, i)| inside.iter().any(|(key, index)| k == key && index.is_none_or(|x| x == *i))) {
                *t = Mat4::ZERO;
            }
        }
    }

    /// FUN_00304278's facing test (0x304F40.. left, 0x305B60.. right): with row 0 of the wheel matrix (the tyre's x
    /// row, scaled by 2 · width; it points inward on both sides, the right joints being turned by π), the point q =
    /// wheel centre + 0.3 m (DAT_00616348) along it for the front wheels (loop entry 0, `whl_l0` / `whl_r0`), the
    /// centre itself for the rear (0, $f21), and v = normalise(q − eye): v · row0 < −0.05 makes the draw type 3
    /// (argument 11 is always 1), which skips the rim and the brake. So a wheel seen from the car's inner side draws
    /// its tyre only (R-28). The bikes' loop (model +0xE4 set, 0x305F9C) has no such test: their rims always draw.
    fn cull_inner_rims(&self, transforms: &mut [Mat4], eye: Vec3) {
        if self.wheels.len() == 2 {
            return;
        }
        for w in &self.wheels {
            let Some(&tyre) = w.parts.first() else { continue };
            let t = transforms[tyre];
            if t == Mat4::ZERO {
                continue;
            }
            let row0 = t.x_axis.truncate();
            let centre = t.transform_point3(self.rest[tyre].inverse().transform_point3(w.centre));
            let q = if w.front { centre + row0.normalize_or_zero() * 0.3 } else { centre };
            if (q - eye).normalize_or_zero().dot(row0) < -0.05 {
                for &i in w.parts[1..].iter().chain(&w.brakes).chain(&w.spinners) {
                    transforms[i] = Mat4::ZERO;
                }
            }
        }
    }

    /// Leaves one look of each wheel's rim (FUN_00304278's level, FUN_003BD4E8's blur; `rim_look`). An export without
    /// the level-1 looks keeps its one rim.
    fn pick_rims(&self, transforms: &mut [Mat4], eye: Vec3) {
        if self.rim_looks.iter().all(|&l| l == 0) {
            return;
        }
        let rim = self.sim.as_ref().and_then(|s| s.tune.carcfg_wheels.as_ref()).map_or_else(|| crate::carsim::carcfg::WheelSettings::opponent_default().rim[0], |w| w.rim[0]);
        for (k, w) in self.wheels.iter().enumerate() {
            let Some(&tyre) = w.parts.first() else { continue };
            let spin = self.sim.as_ref().and_then(|s| self.sim_visual.iter().position(|&v| v == k).and_then(|i| s.wheels.get(i))).map_or(0.0, |w| w.spin);
            let centre = transforms[tyre].transform_point3(self.rest[tyre].inverse().transform_point3(w.centre));
            let look = rim_look(spin, centre.distance(eye), rim);
            for &i in w.parts[1..].iter().chain(&w.spinners) {
                if self.rim_looks[i] != look {
                    transforms[i] = Mat4::ZERO;
                }
            }
            // The tyre always draws level 0 and only blurs with the spin (FUN_003BF000, the rims' thresholds).
            if !w.tyre_looks.is_empty() {
                let look = if look == 1 { 0 } else { look };
                for &i in w.tyre_looks.iter().chain([&tyre]) {
                    if self.rim_looks[i] != look {
                        transforms[i] = Mat4::ZERO;
                    }
                }
            }
            // The bikes' discs always ask for level 0, so only the spin picks their image.
            if self.wheels.len() == 2 {
                let look = if look == 1 { 0 } else { look };
                for &i in &w.brakes {
                    if self.rim_looks[i] != look {
                        transforms[i] = Mat4::ZERO;
                    }
                }
            }
        }
    }

    /// What FUN_002F8580 reads of the car (wheel_pose::Params): the body geometry (render object +0x314), the carcfg's
    /// cambers and tyre widths, the rear CamberLimit test and the tyre scale (2 · width, diameter, diameter) with the
    /// diameters from the model's wheel bones as the car setup takes them (FUN_002CA730).
    fn wheel_pose_params(&self, sim: &CarSim) -> crate::wheel_pose::Params {
        let mut p = crate::wheel_pose::Params { rear_camber: sim.tune.wheel_back.camber_limit != -1.0, ..Default::default() };
        if let Some(g) = &sim.tune.geometry {
            p.arch_top = [g.g0c, g.g10];
            p.arch_half = [g.g1c, g.g20];
            p.lean_back = g.g2c;
        }
        // Without a carcfg the game's stored configuration keeps its constructor's values (FUN_004ADBC0), as a `.rac`
        // opponent's does.
        let default = crate::carsim::carcfg::WheelSettings::opponent_default();
        {
            let c = sim.tune.carcfg_wheels.as_ref().unwrap_or(&default);
            let left = |front: bool| self.wheels.iter().filter(|w| w.front == front).min_by(|a, b| a.centre.x.total_cmp(&b.centre.x)).map_or(-0.3, |w| 2.0 * w.centre.y);
            let d = c.diameters([left(true), left(false)]);
            p.camber_deg = c.camber;
            p.width = c.width;
            p.scale = [Vec3::new(2.0 * c.width[0], d[0], d[0]), Vec3::new(2.0 * c.width[1], d[1], d[1])];
        }
        p
    }

    pub fn instance_transforms_with(&self, world: &World, chassis: Mat4) -> Vec<Mat4> {
        let mut out = self.instance_transforms_all(world, chassis);
        for (t, &h) in out.iter_mut().zip(&self.hidden) {
            if h {
                *t = Mat4::ZERO;
            }
        }
        out
    }

    fn instance_transforms_all(&self, _world: &World, chassis: Mat4) -> Vec<Mat4> {
        // A part bound to a bone moves with it (the draw takes the pose's world matrices): the export placed it at
        // the bone's rest world.
        let mut out: Vec<Mat4> = match &self.bones {
            Some(b) => self.rest.iter().zip(&self.part_bones).map(|(t, bone)| chassis * bone.map_or(Mat4::IDENTITY, |k| b.moved(k as usize)) * *t).collect(),
            None => self.rest.iter().map(|t| chassis * *t).collect(),
        };
        if let Some(sim) = &self.sim {
            // The wheel bones (FUN_002F8580, wheel_pose.rs): the export places each wheel's parts at its rest pose, so a
            // part is moved by the posed bone times the rest bone's inverse.
            let params = self.wheel_pose_params(sim);
            for (i, w) in sim.wheels.iter().enumerate() {
                let visual = &self.wheels[self.sim_visual[i]];
                let input = crate::wheel_pose::WheelIn {
                    frame: w.frame(),
                    front: w.front,
                    left: w.mount.x < 0.0,
                    height: w.height(),
                    radius: w.radius,
                    camber: w.camber(),
                    angle: w.angle,
                };
                let posed = crate::wheel_pose::pose(&input, &params);
                let rest = crate::wheel_pose::rest(visual.centre, w.front, input.left, &params);
                let local = posed.wheel * rest.wheel.inverse();
                for &part in visual.parts.iter().chain(&visual.tyre_looks) {
                    out[part] = chassis * local * self.rest[part];
                }
                // The spinner insert: the parts draw's second matrix, the axle turned by the spinner's angle.
                if let Some(sp) = self.spinners.get(i) {
                    let spun = posed.axle * sp.local(input.left) * rest.wheel.inverse();
                    for &part in &visual.spinners {
                        out[part] = chassis * spun * self.rest[part];
                    }
                }
                // The caliper rides the axle bone (no spin); drawn only when `show_brakes` (FUN_00304278's flag).
                let fixed = crate::wheel_pose::brake(&input, &params) * Mat4::from_translation(-visual.centre);
                for &part in &visual.brakes {
                    // A bike's discs are on the wheel bone (FUN_00304278, 0x305F9C).
                    let moved = if self.wheels.len() == 2 { local } else { fixed };
                    out[part] = if self.show_brakes { chassis * moved * self.rest[part] } else { Mat4::ZERO };
                }
            }
            return out;
        }
        for (i, wheel) in self.controller.wheels().iter().enumerate() {
            let visual = &self.wheels[i];
            let rest_len = wheel.suspension_rest_length;
            let drop = (wheel.raycast_info().suspension_length - rest_len).clamp(-0.3, 0.3);
            let local = Mat4::from_translation(visual.centre - Vec3::Y * drop)
                * Mat4::from_rotation_y(if visual.front { self.steer_angle } else { 0.0 })
                * Mat4::from_rotation_x(wheel.rotation)
                * Mat4::from_translation(-visual.centre);
            for &part in visual.parts.iter().chain(&visual.tyre_looks) {
                out[part] = chassis * local * self.rest[part];
            }
            for &part in &visual.brakes {
                out[part] = Mat4::ZERO;
            }
        }
        out
    }

    /// Collision-sound hits for this physics step, one per contact pair, as the vehicle's contact callback
    /// FUN_002D2CC8 (vtable slot 0x6277DC) issues them to the audImpact Hit (FUN_002D1860 → vt+0x18): the force is
    /// the summed contact impulse on the car (FUN_004A3B30, N·s; here Rapier's normal impulses), ignored at ≤ 30;
    /// with relative speed s = |v_car − v_other| > 5 m/s the hit is an impact when |cos(v_rel, n)| ≥ 0.6 (0.7 when
    /// the contact normal's y > 0.5) and a scrape otherwise. n is the contacts' averaged
    /// normal, pushing the pair's first object (`sparks::pair_normal`, [`World::other_is_first`]).
    /// `v_car` is the car's velocity before the physics step (interim ordering, GU-04).
    /// The summed contact impulse between this car and the body `other` this physics step (FUN_004A3B30 over the
    /// pair's contacts, signed onto this car), None without an active contact.
    pub fn impulse_with(&self, world: &World, other: RigidBodyHandle) -> Option<Vec3> {
        let body = world.physics.bodies.get(self.chassis)?;
        let mut sum = None;
        for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                let o = if pair.collider1 == col { pair.collider2 } else { pair.collider1 };
                if !pair.has_any_active_contact() || world.physics.colliders.get(o).and_then(|c| c.parent()) != Some(other) {
                    continue;
                }
                let sign = if pair.collider1 == col { 1.0 } else { -1.0 };
                let j: Vec3 = pair.total_impulse() * sign;
                *sum.get_or_insert(Vec3::ZERO) += j;
            }
        }
        sum
    }

    /// The bodies the chassis touches after a step (each once): the objects the car's contact callback FUN_002C4720
    /// sees through the pair listener (one call per contact list, deduplicated by body pair in FUN_004F2318).
    pub fn touching(&self, world: &World) -> Vec<rapier3d::prelude::RigidBodyHandle> {
        let mut out = Vec::new();
        let Some(body) = world.physics.bodies.get(self.chassis) else { return out };
        for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let other = if pair.collider1 == col { pair.collider2 } else { pair.collider1 };
                if let Some(h) = world.physics.colliders.get(other).and_then(|c| c.parent())
                    && h != self.chassis
                    && !out.contains(&h)
                {
                    out.push(h);
                }
            }
        }
        out
    }

    pub fn impacts(&self, world: &World, v_car: Vec3) -> Vec<(f32, bool)> {
        let mut out = Vec::new();
        let bodies = &world.physics.bodies;
        let Some(body) = bodies.get(self.chassis) else { return out };
        for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let first = pair.collider1 == col;
                let force = pair.total_impulse().length();
                if force <= 30.0 {
                    continue;
                }
                let other = if first { pair.collider2 } else { pair.collider1 };
                let Some(oc) = world.physics.colliders.get(other) else { continue };
                let v_other = oc.parent().map_or(Vec3::ZERO, |h| world.linvel_before(h));
                let rel = v_car - v_other;
                let s = rel.length();
                if s <= 5.0 {
                    continue;
                }
                let n = crate::sparks::pair_normal(pair, first != world.other_is_first(self.chassis, oc));
                let thr = if 0.5 < n.y { 0.7 } else { 0.6 };
                let c = rel.dot(n) / s;
                out.push((force, !(thr <= c || c <= -thr)));
            }
        }
        out
    }

    /// The nitro and the slipstream turbo for one simulation step (FUN_002DA5C0 / FUN_002E0CA8 run once per 1/60 s
    /// frame, like the car step). NITRO (controls.md "NITRO") fires the slipstream turbo when it can (flag 0x4 →
    /// FUN_002E1560), else the nitro when it can and the car has a slipstream turbo that is not firing (flag 0x8 →
    /// FUN_002DABC0 → FUN_002DA940); then both updates add their push to the body before the car step integrates the
    /// forces. Stuck (FUN_002DA4C8): no airtime (car vt+0x38) and the up row's y below 0.1. `leaders` are the other
    /// cars this one may draft (FUN_002E0B20). The `SST` lock (car +0x14C bit 4) blocks the turbo's fire (FUN_002E14D0)
    /// and its charge (FUN_002E0CA8 at 0x2E0F84); the `NITRO` lock (bit 3) the nitro's fire (FUN_002DAB28).
    /// Returns the leader drafted this step and the factor, which goes to that car's trail (+0x828 of its model's
    /// slipstream trail, FUN_002E0CA8).
    /// Per frame, the controller's hydraulics: FUN_0050CDB0 (a HYDRAULICS press toggles the flag when the car has no
    /// hydraulics or they are usable) and FUN_0050E3F8 (a usable car's hydraulics follow the flag, re-applying the
    /// suspension on a change; then the wheel buttons from WHEEL_FRONT_LEFT..BACK_RIGHT (`wheels` held): 1 on a press,
    /// 2 on a release, else 0 — bound only in the hydraulics map FUN_0050CD28 switches to, `controlmap::
    /// hydraulics_bindings`). Returns the flag (controller +0x28 bit 0x8000), which picks that map.
    pub fn hydraulics_controls(&mut self, held: bool, wheels: [bool; 4]) -> bool {
        let press = held && !self.hyd_held;
        self.hyd_held = held;
        if press && self.hydraulics.as_ref().is_none_or(|h| h.usable) {
            self.hyd_flag = !self.hyd_flag;
        }
        let edges: [i32; 4] = std::array::from_fn(|k| match (wheels[k], self.wheel_held[k]) {
            (true, false) => 1,
            (false, true) => 2,
            _ => 0,
        });
        self.wheel_held = wheels;
        let flag = self.hyd_flag;
        let (Some(h), Some(sim)) = (&mut self.hydraulics, &mut self.sim) else { return flag };
        let offsets: Vec<f32> = sim.wheels.iter().map(|w| w.offset).collect();
        let mut o = [0.0; 4];
        for (k, v) in offsets.iter().take(4).enumerate() {
            o[k] = *v;
        }
        if h.switch(self.hyd_flag, o) {
            log::info!("hydraulics {}", if h.on { "on" } else { "off" });
            sim.hydraulics_reapply(h.on);
        }
        if h.usable {
            h.buttons = edges;
        }
        flag
    }

    /// The controller's HYDRAULICS flag (C+0x28 bit 0x8000).
    pub fn hydraulics_flag(&self) -> bool {
        self.hyd_flag
    }

    /// An AI car's FUN_00417218 (each AI driver update, FUN_00417300): the pre-race wiggle drives the hydraulics'
    /// demo modes (`Hydraulics::ai_wiggle`); the re-apply bit it sets re-applies the suspension with the flag +0x10,
    /// which an AI car never sets (so the normal suspension: the port re-applies only on a change of mode).
    pub fn ai_hydraulics(&mut self, wiggle: i8) {
        let (Some(h), Some(sim)) = (&mut self.hydraulics, &mut self.sim) else { return };
        let o: [f32; 4] = std::array::from_fn(|k| sim.wheels.get(k).map_or(0.0, |w| w.offset));
        let was = h.mode;
        if h.ai_wiggle(wiggle, o) && was != h.mode {
            sim.hydraulics_reapply(h.on);
        }
    }

    /// The garage's suspension previews, each garage frame: FUN_00330E90 (the airbags show the highlighted pattern once
    /// settled, else they are off) and FUN_00330F98 (the hydraulics hop, rest and rock by the menu's clock). The
    /// highlighted level is the shown car's carcfg level (FUN_004AE470), so it decides what is usable.
    pub fn preview_suspension(&mut self, v: &SuspensionView) {
        self.garage_suspension = true;
        let free = self.free();
        let Some(sim) = &mut self.sim else { return };
        let o: [f32; 4] = std::array::from_fn(|k| sim.wheels.get(k).map_or(0.0, |w| w.offset));
        let mut reapply = None;
        if let Some(a) = &mut self.air_ride {
            if v.air_usable.is_some_and(|u| u != a.usable) {
                a.usable = !a.usable;
                reapply = Some(false);
            }
            match v.air {
                Some(p) => {
                    crate::carsim::airride::set_pattern(p);
                    if a.can_switch_on(free) {
                        a.switch_on(o);
                    }
                }
                None => a.switch_off(),
            }
        }
        if let Some(h) = &mut self.hydraulics {
            if v.hydraulics_usable.is_some_and(|u| u != h.usable) {
                h.usable = !h.usable;
                reapply = Some(h.usable && (h.on || h.mode != 0));
            }
            match v.hydraulics {
                Some(0.0) => {
                    h.raise(o);
                    reapply = Some(h.usable && (h.on || h.mode != 0));
                }
                Some(t) if t <= 0.1 => {}
                Some(t) if t <= 0.5 => {
                    if h.mode == 0 {
                        h.set_mode(3);
                        h.raise(o);
                        reapply = Some(h.usable);
                    }
                }
                Some(t) => h.set_mode(u32::from(1.0 < t)),
                // FUN_002D9C50, whose re-apply bit only matters after a demo.
                None if !h.on => {
                    if h.mode != 0 {
                        h.set_mode(0);
                        reapply = Some(false);
                    }
                    h.lower();
                }
                None => {}
            }
        }
        if let Some(on) = reapply {
            sim.hydraulics_reapply(on);
        }
    }

    /// Per step, the car update's tail (FUN_002DF0C8 0x2DF7B4..): the air suspension (when usable, outside game state
    /// 5: parked over 1 s below 2.235 m/s with the hydraulics idle → FUN_002CF420 switches it on; otherwise moving
    /// (+0x158 = 0) or the hydraulics busy → FUN_002CF280 off; then FUN_002CEF38), the hydraulics' FUN_002D9800; then
    /// the owner update's end: the hydraulics' offsets into the wheels while they are active (FUN_002D9B78), else the
    /// air suspension's whenever it is usable (FUN_002CF200).
    pub fn hydraulics_step(&mut self, dt: f32) {
        let free = self.free();
        let Some(sim) = &mut self.sim else { return };
        let base = [sim.tune.wheel_front.suspension_offset, sim.tune.wheel_back.suspension_offset];
        let hyd_busy = self.hydraulics.as_ref().is_some_and(|h| h.on || h.moving.iter().any(|&m| m));
        if let (Some(a), Some(tune)) = (&mut self.air_ride, sim.tune.air_ride.clone())
            && a.usable
        {
            let idle = sim.idle_time;
            if self.garage_suspension {
            } else if 1.0 < idle && sim.speed < 2.235 && !hyd_busy {
                if a.can_switch_on(free) {
                    let o: Vec<f32> = sim.wheels.iter().map(|w| w.offset).collect();
                    a.switch_on([o[0], o[1], o[2], o[3]]);
                }
            } else if idle == 0.0 || hyd_busy {
                a.switch_off();
            }
            a.update(&tune, base, dt);
        }
        if let (Some(h), Some(tune)) = (&mut self.hydraulics, sim.tune.hydraulics.clone()) {
            let ground: Vec<bool> = sim.wheels.iter().map(|w| w.on_ground).collect();
            h.update(&tune, base, &ground, dt);
        }
        if let Some(h) = self.hydraulics.as_ref().filter(|h| h.active()) {
            for (w, &o) in sim.wheels.iter_mut().zip(h.offset.iter()) {
                w.set_offset(o);
            }
        } else if let Some(a) = self.air_ride.as_ref().filter(|a| a.usable) {
            for (w, &o) in sim.wheels.iter_mut().zip(a.offset.iter()) {
                w.set_offset(o);
            }
        }
    }

    pub fn nitro_step(&mut self, world: &mut World, fire: bool, dt: f32, leaders: &[crate::carsim::slipstream::Leader]) -> Option<(usize, f32)> {
        let sim = self.sim.as_ref()?;
        let body = world.physics.bodies.get_mut(self.chassis)?;
        let rot = glam::Mat3::from_quat(*body.rotation());
        let stuck = sim.airtime <= 0.0 && rot.y_axis.y < 0.1;
        let down = sim.wheels.iter().filter(|w| w.on_ground).count() as f32;
        let ratio = down / sim.wheels.len().max(1) as f32;
        // Car vt+0x34: free driving (car +0x15C == 0).
        let free = self.free();
        let mut slip_fired = false;
        let mut drafted = None;
        if let Some(s) = &mut self.slipstream {
            let sst_locked = self.locks & locks::SST != 0;
            if fire && s.can_fire(sst_locked, free) {
                s.fire();
                slip_fired = true;
                self.boost_fired = Some(1);
                self.stat_counts.extend(["gSST", "nSST"]);
                self.rumble |= 1 << crate::rumble::BOOST;
                self.shake = Some(crate::carsim::slipstream::FIRE_SHAKE);
                log::info!("slipstream turbo: fired");
            }
            let me = body.translation();
            // FUN_002E0B20: the best factor (strictly greater wins, so the first of equals) and its leader.
            let best = (sim.tune.slipstream.as_ref().map_or(f32::MAX, |t| t.draft_speed) <= sim.speed * crate::carsim::slipstream::MPH)
                .then(|| {
                    leaders.iter().enumerate().fold(None, |b: Option<(usize, f32)>, (i, l)| {
                        let f = crate::carsim::slipstream::draft_factor(l, me);
                        if b.map_or(0.0, |b| b.1) < f { Some((i, f)) } else { b }
                    })
                })
                .flatten();
            let draft = best.map(|b| b.1);
            s.leader = best.map(|b| b.0);
            drafted = best;
            let was = s.available;
            let a = s.update(dt, draft, sim.speed, sim.inputs.throttle, ratio, rot.z_axis, sst_locked, true);
            if s.available != was {
                log::debug!("slipstream turbo: {}", if s.available { "available" } else { "lost" });
            }
            if a != Vec3::ZERO {
                body.add_force(a * sim.tune.mass, true);
            }
        }
        let slip_idle = self.slipstream.as_ref().is_some_and(|s| !s.firing);
        let Some(n) = self.nitro.as_mut() else { return drafted };
        // FUN_002DABC0's test FUN_002DAB28: not firing, the car's NITRO lock (+0x14C bit 3) clear and a charge left,
        // the car in free driving (vt+0x34), not stuck.
        if fire && !slip_fired && slip_idle && self.locks & locks::NITRO == 0 && free && n.can_fire(stuck) {
            n.fire();
            self.boost_fired = Some(0);
            self.rumble |= 1 << crate::rumble::BOOST;
            self.stat_counts.extend(["gNIT", "nNIT"]);
            log::info!("nitro: fired, {} left", n.charges);
        }
        // FUN_0025FA00: transmission gear > 1 → 1, 1 (neutral) → 0, 0 (reverse) → −1.
        let gear = match sim.trans.gear {
            g if 1 < g => 1.0,
            1 => 0.0,
            _ => -1.0,
        };
        let f = n.update(dt, rot.z_axis, sim.tune.mass, ratio, gear, stuck);
        if f != Vec3::ZERO {
            body.add_force(f, true);
        }
        drafted
    }

    /// FUN_002DABC0 from the AI driver's flag 8 (FUN_00417300, with car +0x180, the nitro): it fires when
    /// FUN_002DAB28 allows it — not firing, the car in free driving (vt+0x34) and not stuck (FUN_002DA4C8).
    pub fn fire_nitro(&mut self, world: &World) -> bool {
        if self.locks & locks::NITRO != 0 || self.nitro.as_ref().is_none_or(|n| n.charges <= 0) {
            return false;
        }
        let free = self.free();
        let (Some(sim), Some(n)) = (self.sim.as_ref(), self.nitro.as_mut()) else { return false };
        let Some(body) = world.physics.bodies.get(self.chassis) else { return false };
        let up = glam::Mat3::from_quat(*body.rotation()).y_axis;
        let stuck = sim.airtime <= 0.0 && up.y < 0.1;
        if n.active || !free || stuck {
            return false;
        }
        n.fire();
        self.boost_fired = Some(0);
        true
    }

    /// The garage drive-out's nitro (FUN_003375C0 at the end of state 2): two charges (+0x12 = 2), then FUN_002DA940
    /// with no test.
    pub fn garage_nitro(&mut self) {
        if let Some(n) = &mut self.nitro {
            n.charges = 2;
            n.fire();
            self.boost_fired = Some(0);
        }
    }

    /// FUN_003F8510 → FUN_002F5C90: the override flags +0x16C = 9 (full throttle, no brake) and, with the unlimited
    /// flag DAT_0061624E set, FUN_002DABC0: the nitro fires when FUN_002DAB28 allows it — not firing, the car in free
    /// driving (vt+0x34) and not stuck (FUN_002DA4C8) — whatever its charges (it still spends one, so they may go
    /// below 0).
    pub fn force_nitro(&mut self, world: &World) {
        self.input_override = 9;
        let free = self.free();
        let (Some(sim), Some(n)) = (self.sim.as_ref(), self.nitro.as_mut()) else { return };
        let Some(body) = world.physics.bodies.get(self.chassis) else { return };
        let up = glam::Mat3::from_quat(*body.rotation()).y_axis;
        let stuck = sim.airtime <= 0.0 && up.y < 0.1;
        if !n.active && free && !stuck {
            n.fire();
            self.boost_fired = Some(0);
            self.rumble |= 1 << crate::rumble::BOOST;
            log::info!("nitro: forced, {} left", n.charges);
        }
    }

    /// The buoyancy's vt+0x10 (FUN_0030C638): out of fluid, and no way back in for a second.
    fn leave_fluid(&mut self) {
        self.in_fluid = false;
        if let Some(sim) = &mut self.sim {
            sim.buoyancy.reset();
        }
    }

    /// FUN_001BB508's fluid entry: a contact with a surface whose `depth` is at least 1 (FUN_001BBB20) sets the
    /// fluid flag while it is clear (buoyancy vt+0x18), then deals the death blow: the damage modes cleared
    /// (FUN_002D2888(damage, 0xFF)), the damage object's vt+0x18 FUN_002D2B48(1e7) (offline: FUN_002D49D8 with a
    /// result of no flags, the damage raised by 1e7 × the static scale +0x10 but held below MaxDamage) and the
    /// response FUN_002D41E8 with the impulse (0, 1e8, 0), arguments 6 = 1 and 7 = 1 (a blast: no lift is taken off;
    /// no explosion, as the car is now in fluid), which wrecks it. Returns whether the car entered fluid this step
    /// (the caller shows the player's splash and sound). FUN_0025FA30(car, 1, 0) takes the static table out of the
    /// wheel probes (`probe_static`). `damage`: the car's damage is modelled (the player, the local players and the AI cars),
    /// else only the flag is set. `local`: a local player's car, whose wreck counts
    /// `gOUT` / `nOUT` (FUN_002D41E8's tail runs FUN_002D49D8, 0x2D4998).
    /// The entry's level (car +0x0C +0x10) is the mean of the contacts' points, both sides' (FUN_004A3168). The contact
    /// itself is dropped by the collider's solver groups ([`World::apply_surfaces`]), so the car sinks.
    pub fn fluid_contacts(&mut self, world: &World, damage: bool, local: bool) -> bool {
        if self.in_fluid {
            return false;
        }
        let Some(sim) = self.sim.as_mut() else { return false };
        let Some(body) = world.physics.bodies.get(self.chassis) else { return false };
        let mut level = None;
        'pairs: for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                // The handler runs for a pair in contact; Rapier's speculative points (dist > 0) are not touching yet.
                if !pair.manifolds().iter().any(|m| m.points.iter().any(|p| p.dist < 0.0)) {
                    continue;
                }
                let other = if pair.collider1 == col { pair.collider2 } else { pair.collider1 };
                let Some(tag) = world.physics.colliders.get(other).map(|c| c.user_data as usize) else { continue };
                let Some(name) = tag.checked_sub(1).and_then(|t| world.surface_names.get(t)) else { continue };
                if sim.surfaces.index_of(name).is_some_and(|i| 1.0 <= sim.surfaces.list[i].depth) {
                    log::info!("fluid: the car entered {name} at {:.1}", body.translation());
                    let place = |h| world.physics.colliders.get(h).map(|c| *c.position());
                    let (Some(a), Some(b)) = (place(pair.collider1), place(pair.collider2)) else { continue };
                    let (sum, n) = pair
                        .manifolds()
                        .iter()
                        .flat_map(|m| m.points.iter())
                        .filter(|p| p.dist < 0.0)
                        .fold((0.0, 0.0), |(s, n), p| (s + (a * p.local_p1).y + (b * p.local_p2).y, n + 2.0));
                    level = Some(sum / n);
                    break 'pairs;
                }
            }
        }
        let Some(level) = level else { return false };
        // vt+0x18 (0x1BB5B0): within a second of a reset the flag stays clear, and the car just goes through.
        if let Some(t) = &sim.tune.fluid
            && !sim.buoyancy.enter(t, level)
        {
            return false;
        }
        self.in_fluid = true;
        self.fluid_level = level;
        self.probe_static = false;
        self.rumble |= 1 << crate::rumble::FLUID;
        let up = glam::Mat3::from_quat(*body.rotation()).y_axis;
        let v = body.linvel();
        let fwd = *body.rotation() * -Vec3::Z;
        if let (true, Some(h)) = (damage, &mut self.health) {
            h.set_mode(0xFF, false);
            // FUN_002D2B48(1e7): new damage = damage + 1e7 · +0x10, at most MaxDamage − 1.
            h.damage = (h.damage + 1.0e7 * h.static_scale).min(h.tune.max_damage - 1.0);
            // FUN_002D41E8 against the death surface (a static object: scale +0x10), argument 7 set.
            let two_wheeler = self.wheels.len() == 2;
            let blow = crate::carsim::damage::Blow { blast: true, two_wheeler, player: true, racer: false };
            let r = h.respond(Vec3::new(0.0, 1.0e8, 0.0), up, h.static_scale, true, blow);
            let (flipped, end_lean, wreck) = (r.flipped, r.end_lean, r.wreck);
            if r.drag_reset && let Some(sim) = self.sim.as_mut() {
                sim.aero_scale = sim.tune.wd0;
            }
            let leaning = self.arcade.as_ref().is_some_and(|a| a.lean_state != 0);
            if end_lean && leaning && let Some(a) = self.arcade.as_mut() {
                a.lean_state = 99;
            }
            if flipped && let Some(z) = &mut self.zones {
                z.damage_group(4);
            }
            if wreck && self.finish_steer.is_none() {
                if local {
                    self.stat_counts.extend(["gOUT", "nOUT"]);
                }
                let dir = if 1.0 < v.length() { v.normalize() } else { fwd };
                let steer = self.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                self.wreck = Some(Wreck { steer: if steer < 0.0 { -1.0 } else { 1.0 }, dir, delay: h.tune.damage_out_delay });
                log::info!("damage: wrecked by the death surface, held {:.1} s", h.tune.damage_out_delay);
                self.rumble |= 1 << crate::rumble::WRECK;
            }
        }
        true
    }

    /// The damage path of the contact callback FUN_002D2CC8, per contact pair after the physics step: the response
    /// FUN_002D41E8 ([`Health::respond`]) with the pair's summed impulse, then the zone selection (0x2D3F38..0x2D4190)
    /// with the pair's contact points in car space, the damage fraction before and after, and the scratch: |s_car² −
    /// s_other²| / 10000 of the contact point speeds in the scrape case (relative speed > 5 m/s and |cos(v_rel, n)|
    /// below 0.6 / 0.7), else 0. A dynamic other body scales the impact by its mass (FUN_002D4DF8). `racers` are the
    /// racers' chassis (archetype type flags 8 / 4), for the wipeout branch. Every racer calls this (the AI through FUN_0041C420;
    /// the pad effects inside are the local players', owner +0x5E clear). The pair's contact sparks go to [`Self::sparks`]; `shot_kind` is the holder's shot type
    /// (FUN_002DB480: `pickups::NONE` without one).
    ///
    /// [`Health::respond`]: crate::carsim::damage::Health::respond
    pub fn collide(&mut self, world: &World, v_car: Vec3, racers: &[RigidBodyHandle], player: bool, shot_kind: u32) {
        let two_wheeler = self.wheels.len() == 2;
        let mut wiped = None;
        let (Some(health), Some(zones)) = (self.health.as_mut(), self.zones.as_mut()) else { return };
        let bodies = &world.physics.bodies;
        let Some(body) = bodies.get(self.chassis) else { return };
        let pose = *body.position();
        let up = glam::Mat3::from_quat(*body.rotation()).y_axis;
        for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let first = pair.collider1 == col;
                let j: Vec3 = pair.total_impulse() * if first { 1.0 } else { -1.0 };
                let other = if first { pair.collider2 } else { pair.collider1 };
                let other_handle = world.physics.colliders.get(other).and_then(|c| c.parent());
                let other_body = other_handle.and_then(|h| bodies.get(h));
                // The callback's head (0x2D2D48..0x2D2DD8), after its MaxDamage return: against an instance that is not
                // active in the level (index 0xFFFF, or a level state other than 1 / 5: the city, the static and the
                // inactive objects; here a body that is not dynamic) the stuck watch starts (owner +0x24 vt+0x18).
                if health.damage < health.tune.max_damage
                    && !other_body.is_some_and(|b| b.is_dynamic())
                    && let Some(s) = self.stuck.as_mut()
                {
                    s.start(body.center_of_mass());
                }
                // FUN_002D4DF8: mass × +0x14 against an active body, else +0x10 (both 0 in Agro's mode 4).
                let scale = other_body.filter(|b| b.is_dynamic() && 0.0 < b.mass()).map_or(health.static_scale, |b| b.mass() * health.dynamic_scale);
                let Some(co) = world.physics.colliders.get(col) else { continue };
                let points: Vec<Vec3> = pair
                    .manifolds()
                    .iter()
                    .flat_map(|m| m.points.iter().map(move |p| if first { p.local_p1 } else { p.local_p2 }))
                    .map(|p| pose.inverse_transform_point(co.position().transform_point(p)))
                    .collect();
                if points.is_empty() {
                    continue;
                }
                let v_other = other_handle.map_or(Vec3::ZERO, |h| world.linvel_before(h));
                let rel = v_car - v_other;
                let mut scratch = 0.0;
                let f = j.length();
                // FUN_002C4410: a local player's contact with another racer above 2500 N·s.
                if player && 2500.0 < f && other_handle.is_some_and(|h| h != self.chassis && racers.contains(&h)) {
                    self.stat_counts.extend(["gHOP", "nHOP"]);
                }
                let lead = world.physics.colliders.get(other).filter(|c| world.other_is_first(self.chassis, c));
                let n = crate::sparks::pair_normal(pair, first != lead.is_some());
                if 5.0 < rel.length() && 0.0 < f {
                    let thr = if 0.5 < n.y { 0.7 } else { 0.6 };
                    let c = rel.dot(n) / rel.length();
                    if !(thr <= c || c <= -thr) {
                        let world_p = pose.transform_point(points[0]);
                        let s_car = world.point_velocity_before(self.chassis, world_p).length_squared();
                        let s_other = other_handle.map_or(0.0, |h| world.point_velocity_before(h, world_p).length_squared());
                        scratch = (s_car - s_other).abs() / 10000.0;
                        // The scrape branch's pad call (the vt+0x24 call at 0x2D3C94, offline and for a local car, without a force
                        // feedback wheel): effect 2.
                        self.rumble |= 1 << crate::rumble::SCRAPE;
                    }
                }
                // The contact sparks (0x2D35D4..0x2D3B28), above 30 N·s, before the `ontheroad` return; none once the
                // damage is at MaxDamage (the callback's head returns). The roof sparks with the car lying over (up
                // row y below 0.1), then the scrape's (its LCG draw made whatever the holder); none while the
                // holder's shot (FUN_002DB480, owner +0x44) is a Shield.
                if 30.0 < f && health.damage < health.tune.max_damage {
                    // The velocities at the own side's point, the sparks at the first object's.
                    let mut world_points: Vec<Vec3> = points.iter().map(|&p| pose.transform_point(p)).collect();
                    let own_point = world_points[0];
                    if let Some(c) = lead {
                        let on = pair.manifolds().iter().flat_map(|m| m.points.iter().map(move |p| if first { p.local_p2 } else { p.local_p1 }));
                        world_points = on.map(|p| c.position().transform_point(p)).collect();
                    }
                    let v_self = world.point_velocity_before(self.chassis, own_point);
                    // The first wheel on the ground (+0x171): its centre's y (+0xE8).
                    let floor = self.sim.as_ref().and_then(|s| s.wheels.iter().find(|w| w.on_ground)).map_or(-100000.0, |w| w.centre.y);
                    let rule = crate::sparks::ContactRule::car(&health.tune, floor);
                    let dt = crate::carsim::wheel::DT;
                    let mut calls = Vec::new();
                    if up.y < 0.1 {
                        calls.extend(rule.roof(&world_points, v_self, dt));
                    }
                    if crate::sparks::scraping(rel, n) {
                        let v_other = other_handle.map_or(Vec3::ZERO, |h| world.point_velocity_before(h, own_point));
                        calls.extend(rule.scrape(&world_points, v_self, v_other, dt, &mut crate::sound::GameRand::shared()));
                    }
                    if shot_kind != crate::powerups::SHIELD {
                        self.sparks.extend(calls);
                    }
                }
                // The `ontheroad` cheat (DAT_0061624D): the contact callback FUN_002D2CC8 returns after the scrape
                // and before the damage response FUN_002D41E8 and the zone pass (outside network play).
                if self.no_damage {
                    continue;
                }
                let before = health.fraction();
                let lean = self.arcade.as_ref().map_or(0, |a| a.lean_state);
                let blow = crate::carsim::damage::Blow { blast: false, two_wheeler, player, racer: other_handle.is_some_and(|h| racers.contains(&h)) };
                // +0x38: the contact point in the car's frame (the pair's first contact, its own side: list +0x20 / +0x2C, 0x2D2E18).
                health.last_contact = points[0];
                let r = health.respond(j, up, scale, lean != 0, blow);
                let (impact, flipped, end_lean, wreck) = (r.impact, r.flipped, r.end_lean, r.wreck);
                // The wipeout branch: car +8 → +4 = the car tune's +0xD0 (WD0).
                if r.drag_reset && let Some(sim) = self.sim.as_mut() {
                    sim.aero_scale = sim.tune.wd0;
                }
                // FUN_002D49D8: a wipeout (not a wreck, not in the finish mode) enters mode 8 (FUN_002DD890) with the
                // delay WipeoutDelay and throws the rider (owner +0x20 vt+0x18) along the pair's summed impulse with its
                // y raised to 0 (0x2D4D80..), after the stats `gWIP` / `nWIP` for a local player (0x2D4CF8..). The
                // wreck below throws it the same way (0x2D4AF8..).
                let throw_dir = Vec3::new(j.x, j.y.max(0.0), j.z);
                let rows = glam::Mat3::from_quat(*body.rotation());
                if r.wipeout && !wreck && self.finish_steer.is_none() {
                    if player {
                        self.stat_counts.extend(["gWIP", "nWIP"]);
                    }
                    wiped = Some(health.tune.wipeout_delay);
                    if let Some(rider) = &mut self.rider {
                        rider.throw(rows, Some(throw_dir), &mut crate::engine_sound::Lcg::default());
                    }
                }
                // FUN_002D49D8: a wreck (not in the finish mode, car +0x15C bit 4) counts `gOUT` / `nOUT` for a local
                // player (owner +0x5E clear, 0x2D4A3C..), enters mode 2 (FUN_002DD890) and sets the delay to
                // DamageOutDelay.
                if wreck && self.finish_steer.is_none() {
                    if player {
                        self.stat_counts.extend(["gOUT", "nOUT"]);
                    }
                    let v = body.linvel();
                    let dir = if 1.0 < v.length() { v.normalize() } else { *body.rotation() * -Vec3::Z };
                    let steer = self.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                    self.wreck = Some(Wreck { steer: if steer < 0.0 { -1.0 } else { 1.0 }, dir, delay: health.tune.damage_out_delay });
                    log::info!("damage: wrecked, held {:.1} s", health.tune.damage_out_delay);
                    if let Some(rider) = &mut self.rider {
                        rider.throw(rows, Some(throw_dir), &mut crate::engine_sound::Lcg::default());
                    }
                    // FUN_002D49D8's pad branch: effect 7.
                    self.rumble |= 1 << crate::rumble::WRECK;
                }
                if end_lean && let Some(a) = self.arcade.as_mut() {
                    a.lean_state = 99;
                }
                if 0.0 < impact {
                    // FUN_002D41E8's pad branch for an impact above ImpactThreshold: effect 1.
                    self.rumble |= 1 << crate::rumble::IMPACT;
                    log::info!("damage: impact {impact:.0}, fraction {before:.3} -> {:.3}", health.fraction());
                }
                if flipped {
                    zones.damage_group(4);
                }
                zones.contact(&points, before, health.fraction(), scratch);
                zones.check_windows();
            }
        }
        if let Some(delay) = wiped {
            let body = &world.physics.bodies[self.chassis];
            let (v, fwd) = (body.linvel(), *body.rotation() * -Vec3::Z);
            log::info!("damage: wiped out, held {delay:.1} s");
            self.enter_wipeout(v, fwd, delay);
        }
    }

    /// The blasts' force contacts on this car's type-3 hull (FUN_004A07C0, `explosion::hull_forces`), applied as the
    /// solver's FUN_004DDE20 does: −F at each contact's world point on the chassis, a force for this step (the car
    /// sim's integration takes the body's user force). Returns, per blast that touched the hull, what the contact
    /// callback sees (FUN_004A2D60 counts a force contact as F · DAT_00618E20) for [`Self::blast_hit`].
    /// `own` is the slot of the car's active Pulse, whose contacts its callback FUN_002C4418 drops (0x2C4460..0x2C4480).
    pub fn blast_forces(&self, world: &mut World, blasts: &crate::explosion::Explosions, own: Option<usize>, dt: f32) -> Vec<crate::explosion::BlastHit> {
        let Some(bound) = self.sim.as_ref().and_then(|s| s.tune.bound.as_ref()) else { return Vec::new() };
        if bound.normals.len() != bound.polygons.len() || bound.areas.len() != bound.polygons.len() {
            return Vec::new();
        }
        let verts: Vec<Vec<Vec3>> = bound.polygons.iter().map(|p| p.iter().filter_map(|&i| bound.vertices.get(i as usize).map(|v| Vec3::from(*v))).collect()).collect();
        let polygons: Vec<crate::explosion::Polygon> = verts
            .iter()
            .zip(&bound.normals)
            .zip(&bound.areas)
            .map(|((v, n), &area)| crate::explosion::Polygon { vertices: v, normal: Vec3::from(*n), area })
            .collect();
        let Some(body) = world.physics.bodies.get_mut(self.chassis) else { return Vec::new() };
        let (position, rotation) = (body.translation(), glam::Mat3::from_quat(*body.rotation()));
        let mut hits = Vec::new();
        for b in blasts.live_blasts_but(own) {
            let contacts = crate::explosion::hull_forces(b, position, rotation, &polygons);
            if contacts.is_empty() {
                continue;
            }
            let (mut sum, point) = (Vec3::ZERO, contacts[0].0);
            let normal = crate::sparks::contact_normal(contacts.iter().map(|(_, f)| (f.normalize_or_zero(), 1)));
            for (at, f) in contacts {
                body.add_force_at_point(-f, at, true);
                sum -= f;
            }
            hits.push(crate::explosion::BlastHit { impulse: sum * dt, normal, point, centre: b.centre, harmful: b.harmful });
        }
        hits
    }

    /// The contact callback FUN_002D2CC8 against a blast (type 11, argument 7 set), below MaxDamage: the impact or
    /// scrape sound as any pair's (above 30 N·s and 5 m/s, the blast has no velocity); then for a harmful blast and
    /// without the `ontheroad` cheat the response FUN_002D41E8 with [`crate::explosion::damage_impulse`] and the static
    /// scale +0x10 (the blast is added to the level inactive, DAT_00619EEC +0x18 vt+0x88, so FUN_002D4DF8 does not take
    /// a mass), then FUN_002D49D8: a wreck as in [`Self::collide`]; an explode result (a wreck by more than ExplodeThreshold, the
    /// car neither in fluid nor already damaged out) damages every zone (FUN_002C7818), sets +0x46 and the hold to
    /// ExplosionDelay, and asks for the impact object's explosion sound (FUN_002D1A68). Returns the sounds, (force,
    /// scraping), an infinite force for the explosion's. `v_car` is the velocity before the step.
    ///
    /// The zones and the contact sparks take the pairs' first point (+0x20), which FUN_004A07C0 leaves in the hull's
    /// own frame (FUN_002390A8's c − r · n, never brought to the world): read as a world point it lies by the city's
    /// origin, so no zone holds it and no spark shows. Neither is run here.
    pub fn blast_hit(&mut self, world: &World, hit: &crate::explosion::BlastHit, v_car: Vec3, player: bool) -> Vec<(f32, bool)> {
        let mut sounds = Vec::new();
        self.blast_damage(world, hit, v_car, player, &mut sounds);
        // The owner's callback FUN_002C5308 goes on to the rider's (vt+0x1C) with the pair's own impulse.
        if self.free()
            && let (Some(rider), Some(body)) = (self.rider.as_mut(), world.physics.bodies.get(self.chassis))
        {
            rider.contact(hit.impulse, glam::Mat3::from_quat(*body.rotation()), self.sim.as_ref().map_or(0.0, |s| s.speed), false);
        }
        sounds
    }

    fn blast_damage(&mut self, world: &World, hit: &crate::explosion::BlastHit, v_car: Vec3, player: bool, sounds: &mut Vec<(f32, bool)>) {
        let two_wheeler = self.wheels.len() == 2;
        let (Some(health), Some(body)) = (self.health.as_mut(), world.physics.bodies.get(self.chassis)) else { return };
        if health.tune.max_damage <= health.damage {
            return;
        }
        let force = hit.impulse.length();
        if 30.0 < force && 5.0 < v_car.length() {
            let scraping = crate::sparks::scraping(v_car, hit.normal);
            sounds.push((force, scraping));
            if scraping {
                self.rumble |= 1 << crate::rumble::SCRAPE;
            }
        }
        if !hit.harmful || self.no_damage {
            return;
        }
        let j = crate::explosion::damage_impulse(hit.impulse, body.translation().distance(hit.centre), health.tune.max_damage, health.static_scale);
        health.last_contact = body.position().inverse_transform_point(hit.point);
        let rows = glam::Mat3::from_quat(*body.rotation());
        let lean = self.arcade.as_ref().map_or(0, |a| a.lean_state);
        let blow = crate::carsim::damage::Blow { blast: true, two_wheeler, player, racer: false };
        let r = health.respond(j, rows.y_axis, health.static_scale, lean != 0, blow);
        if r.drag_reset && let Some(sim) = self.sim.as_mut() {
            sim.aero_scale = sim.tune.wd0;
        }
        if r.end_lean && let Some(a) = self.arcade.as_mut() {
            a.lean_state = 99;
        }
        if r.flipped && let Some(z) = &mut self.zones {
            z.damage_group(4);
        }
        let explode = r.wreck && health.tune.explode_threshold < r.impact && !self.in_fluid && !health.damaged_out;
        if r.wreck && self.finish_steer.is_none() {
            if player {
                self.stat_counts.extend(["gOUT", "nOUT"]);
            }
            let v = body.linvel();
            let dir = if 1.0 < v.length() { v.normalize() } else { *body.rotation() * -Vec3::Z };
            let steer = self.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
            self.wreck = Some(Wreck { steer: if steer < 0.0 { -1.0 } else { 1.0 }, dir, delay: health.tune.damage_out_delay });
            log::info!("damage: wrecked by a blast, held {:.1} s", health.tune.damage_out_delay);
            if let Some(rider) = &mut self.rider {
                rider.throw(rows, Some(Vec3::new(j.x, j.y.max(0.0), j.z)), &mut crate::engine_sound::Lcg::default());
            }
            self.rumble |= 1 << crate::rumble::WRECK;
        }
        if 0.0 < r.impact {
            // FUN_002D41E8's pad branch for an impact above ImpactThreshold: effect 1.
            self.rumble |= 1 << crate::rumble::IMPACT;
            log::info!("damage: blast impact {:.0}", r.impact);
        }
        if explode {
            health.damaged_out = true;
            if let Some(z) = &mut self.zones {
                z.damage_all();
            }
            if let Some(w) = &mut self.wreck {
                w.delay = health.tune.explosion_delay;
            }
            sounds.push((f32::INFINITY, false));
            log::info!("damage: exploded, held {:.1} s", health.tune.explosion_delay);
        }
    }

    /// The wreck's per-frame part: FUN_002D4E40 counts the delay down by the real frame time `real_dt`; once it has
    /// run out the vehicle update FUN_002C35F8 clears the modes (FUN_002DD860), resets the damage (FUN_002D2A68:
    /// damage 0, every zone like new) and rebuilds the body upright where it is, x = unit(+0x160 × up), z = x × up,
    /// placed on the ground (FUN_002DD6E8 → FUN_002DD2B8), unless the car is in fluid (FUN_00263588, read before the
    /// buoyancy reset): then it stays as it is and `fluid_recovery` tells the caller to run FUN_003460A0 or
    /// FUN_0025D978. Then the engine reset (car +0x0C vt+0x10 =
    /// FUN_00262740), the car reset FUN_002DC140 (the whole mode word +0x15C cleared, so the start-line and finish
    /// modes too; [`CarSim::car_reset`]), the arcade reset (owner +0x28 vt+0x10 = FUN_002D5360) and the nitro reset
    /// FUN_002DA428 with its charge count (+0x12) kept; the resets of objects the port lacks are GU-64. Returns true
    /// on the frame the car recovers (the caller then resets the player's look-back warper and ability).
    ///
    /// [`CarSim::car_reset`]: crate::carsim::car::CarSim::car_reset
    /// FUN_0025D978, the car reset: inputs and speed cleared, the car-sim parts reset, and the car back at its reset
    /// point (car +0x80, the angles +0x8C; as they are, with no look for the ground) at the stored velocities +0x98 /
    /// +0xA4, zero. The point is the start grid's until something moves it: a player's checkpoint, an AI racer's route
    /// ([`crate::ai_route::Window::reset_at`]).
    pub fn reset_to_point(&mut self, world: &mut World) {
        let (at, rot) = match self.respawn {
            Some((at, heading)) => (at, Quat::from_rotation_y(heading)),
            None => self.spawn,
        };
        self.leave_fluid();
        if let Some(body) = world.physics.bodies.get_mut(self.chassis) {
            body.set_position(Pose::from_parts(at, rot), true);
            body.set_linvel(Vec3::ZERO, true);
            body.set_angvel(Vec3::ZERO, true);
        }
        if let Some(sim) = &mut self.sim {
            sim.reset();
            sim.inputs = Default::default();
        }
    }

    pub fn update_wreck(&mut self, world: &mut World, real_dt: f32) -> bool {
        let Some(w) = &mut self.wreck else { return false };
        w.delay -= real_dt;
        if 0.0 < w.delay {
            return false;
        }
        let dir = w.dir;
        self.wreck = None;
        // FUN_002DD860(car, 10): modes 2 and 8.
        self.wipeout = None;
        // FUN_00263588 is read before the buoyancy reset below: in fluid the car is not righted, and the caller runs
        // FUN_003460A0 (the player's Race Over pause) or FUN_0025D978 (reset in place).
        self.fluid_recovery = self.in_fluid;
        if let Some(h) = &mut self.health {
            h.reset();
        }
        if let Some(z) = &mut self.zones {
            z.reset();
        }
        let x = dir.cross(Vec3::Y).normalize_or_zero();
        let fwd = -x.cross(Vec3::Y);
        let heading = if fwd == Vec3::ZERO { 0.0 } else { (-fwd.x).atan2(-fwd.z) };
        let at = world.physics.bodies[self.chassis].center_of_mass();
        if self.fluid_recovery {
            log::info!("damage: wreck over in fluid, car repaired where it is");
        } else {
            log::info!("damage: wreck over, car repaired");
            self.place_on_ground(world, at, heading);
        }
        // The recovery's buoyancy reset (car +0x0C vt+0x10, 0x2C3B94); FUN_002DC140 (0x2C3BA8) puts the static table
        // back in the wheel probes.
        self.leave_fluid();
        self.probe_static = true;
        self.start_line = None;
        self.finish_steer = None;
        // FUN_002DC140: the burnout state +0x14E (and +0x14F) and amount +0x150 back to 0.
        self.burn_state = 0;
        if let Some(sim) = &mut self.sim {
            sim.engine.reset();
            sim.car_reset();
        }
        if let Some(a) = &mut self.arcade {
            a.reset();
            a.burnout = 0.0;
        }
        if let Some(n) = &mut self.nitro {
            let charges = n.charges;
            n.reset();
            n.charges = charges;
        }
        // The car reset FUN_002DC140 also resets the slipstream turbo (+0x184, FUN_002E0870), the air suspension
        // (+0x188, FUN_002CED28) and the hydraulics (+0x18C, FUN_002D8BF8).
        if let Some(s) = &mut self.slipstream {
            s.reset();
        }
        if let Some(a) = &mut self.air_ride {
            a.reset();
        }
        if let Some(h) = &mut self.hydraulics {
            h.reset();
        }
        // FUN_002C35F8's recovery (0x2C37D0): the rider's reset (owner +0x20 vt+0x0C) and the stuck watch's (owner
        // +0x24 vt+0x14).
        if let Some(r) = &mut self.rider {
            r.reset();
        }
        if let Some(s) = &mut self.stuck {
            s.reset();
        }
        // 0x2C3C34: owner +0x48's FUN_002E1A88.
        if let Some((z, ..)) = &mut self.zone_handling {
            z.reset();
        }
        true
    }

    /// The racers (indices into `racers`, the racers' chassis) this car's body touches this step: the contact callback
    /// FUN_002D2CC8's bump hand-on (0x2D3D7C: FUN_002DBAC0 on this car's holder with the other body's racer index,
    /// archetype flags 8 / 4) runs for each pair unless this car's damage has reached MaxDamage (the callback's head
    /// returns).
    pub fn racer_contacts(&self, world: &World, racers: &[RigidBodyHandle]) -> Vec<usize> {
        if self.health.as_ref().is_some_and(|h| h.tune.max_damage <= h.damage) {
            return vec![];
        }
        let Some(body) = world.physics.bodies.get(self.chassis) else { return vec![] };
        let mut out = Vec::new();
        for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let other = if pair.collider1 == col { pair.collider2 } else { pair.collider1 };
                let Some(o) = world.physics.colliders.get(other).and_then(|c| c.parent()) else { continue };
                if let Some(k) = racers.iter().position(|&h| h == o && h != self.chassis) {
                    if !out.contains(&k) {
                        out.push(k);
                    }
                }
            }
        }
        out
    }

    /// The jolt of this car's contact callback FUN_002D2CC8 (run by every racer's damage object: the player's base class
    /// 0x6277C8 directly, the AI's 0x631658 through FUN_0041C420): for each touching pair whose other body is a player's
    /// car (archetype flag 8, no 0x80 on the index; `players`), the blend t of [`jolt`] from this car's JoltThreshold and
    /// speed and the pair's summed impulse. The caller shakes that player's camera (FUN_005145E8 with
    /// [`jolt_shake`] of that player's own car's vehCamShake) when the CamShake option is on (+0x6C → +0x51). Runs
    /// before the `ontheroad` cheat's return (0x2D3EF4).
    ///
    /// [`jolt`]: crate::carsim::damage::jolt
    /// [`jolt_shake`]: crate::carsim::damage::jolt_shake
    pub fn jolts(&self, world: &World, players: &[RigidBodyHandle]) -> Vec<(RigidBodyHandle, f32)> {
        let (Some(h), Some(sim)) = (&self.health, &self.sim) else { return vec![] };
        let Some(body) = world.physics.bodies.get(self.chassis) else { return vec![] };
        let mut out = Vec::new();
        for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let other = if pair.collider1 == col { pair.collider2 } else { pair.collider1 };
                let Some(o) = world.physics.colliders.get(other).and_then(|c| c.parent()) else { continue };
                if o == self.chassis || !players.contains(&o) {
                    continue;
                }
                if let Some(t) = crate::carsim::damage::jolt(h.tune.jolt_threshold, sim.speed, pair.total_impulse().length()) {
                    out.push((o, t));
                }
            }
        }
        out
    }

    /// The wipeout's per-frame part of the vehicle update FUN_002C35F8, outside the wreck (mode 2 comes first):
    /// - in mode 8, FUN_002D4E40 counts the delay down by the real frame time `real_dt`; once it has run out the mode
    ///   is cleared (FUN_002DD860(car, 8)), the arcade reset (owner +0x28 vt+0x10 = FUN_002D5360) and the bike set
    ///   upright where it is, x = unit(+0x160 × up), z = x × up, placed on the ground (FUN_002DD6E8; no fluid check,
    ///   no repair), the drag scale (car +8 → +4) = 1, the rider reset (owner +0x20 vt+0x0C) and the stuck watch reset
    ///   (+0x24 vt+0x14) and owner +0x48's FUN_002E1A88. Returns true then; for the player the
    ///   caller re-initialises the look-back warper and resets the ability keeping its charges (+0xF4).
    /// - outside every mode (car vt+0x34), a two-wheeler (FUN_002C31D8) with damage +0x24 below MaxDamage, lying over
    ///   (owner +0x18 up y < 0.1) and on the ground (car vt+0x38, the airtime, ≤ 0), not finished (+0x15C bit 4):
    ///   FUN_002DD890(car, 8), the rider thrown (owner +0x20 vt+0x18(0)) and the delay = WipeoutDelay.
    pub fn update_wipeout(&mut self, world: &mut World, real_dt: f32) -> bool {
        if self.wreck.is_some() {
            return false;
        }
        if let Some(w) = &mut self.wipeout {
            w.delay -= real_dt;
            if 0.0 < w.delay {
                return false;
            }
            let dir = w.dir;
            self.wipeout = None;
            if let Some(a) = &mut self.arcade {
                a.reset();
            }
            let x = dir.cross(Vec3::Y).normalize_or_zero();
            let fwd = -x.cross(Vec3::Y);
            let heading = if fwd == Vec3::ZERO { 0.0 } else { (-fwd.x).atan2(-fwd.z) };
            let at = world.physics.bodies[self.chassis].center_of_mass();
            log::info!("damage: wipeout over, set upright");
            self.place_on_ground(world, at, heading);
            if let Some(sim) = &mut self.sim {
                sim.aero_scale = 1.0;
            }
            // 0x2C3CE4: the stuck watch's reset (owner +0x24 vt+0x14); the rider's (owner +0x20 vt+0x0C) before it.
            if let Some(r) = &mut self.rider {
                r.reset();
            }
            if let Some(s) = &mut self.stuck {
                s.reset();
            }
            // 0x2C3D2C: owner +0x48's FUN_002E1A88.
            if let Some((z, ..)) = &mut self.zone_handling {
                z.reset();
            }
            return true;
        }
        let Some(h) = &self.health else { return false };
        let Some(sim) = &self.sim else { return false };
        let body = &world.physics.bodies[self.chassis];
        let up = *body.rotation() * Vec3::Y;
        if self.free() && self.wheels.len() == 2 && h.damage < h.tune.max_damage && up.y < 0.1 && sim.airtime <= 0.0 {
            let (v, fwd, delay) = (body.linvel(), *body.rotation() * -Vec3::Z, h.tune.wipeout_delay);
            log::info!("damage: lying over, wiped out for {delay:.1} s");
            let rows = glam::Mat3::from_quat(*body.rotation());
            self.enter_wipeout(v, fwd, delay);
            if let Some(r) = &mut self.rider {
                r.throw(rows, None, &mut crate::engine_sound::Lcg::default());
            }
        }
        false
    }

    /// The rider set-up (FUN_00416B00 for the AI, 0x50C49C for the player; FUN_002E4AE0 / FUN_002E53E8): only for a
    /// two-wheeler, with the bike pack's clip table and the rider model's mirror pairs.
    pub fn attach_rider(&mut self, clips: crate::rider::Clips, mirror: Vec<i32>) {
        if self.wheels.len() == 2 {
            self.rider = Some(crate::rider::Rider::new(clips, mirror));
        }
    }

    /// The rider's update (owner +0x20 vt+0x10 = FUN_002E5BC0) on the game step `dt`; `garage`: DAT_00619B00 = 5. With a crash ragdoll its body is first eased
    /// upright and afterwards its capsules follow the pose; one the update asks for (FUN_002EA4C0) starts here, and
    /// those the reset dropped leave the world.
    pub fn update_rider(&mut self, world: &mut World, dt: f32, garage: bool) {
        let (Some(rider), Some(sim)) = (self.rider.as_mut(), self.sim.as_ref()) else { return };
        for r in rider.dropped.drain(..) {
            r.drop_from(world);
        }
        if let Some(r) = &mut rider.ragdoll {
            r.upright(world, dt);
        }
        let Some(body) = world.physics.bodies.get(self.chassis) else { return };
        let rows = glam::Mat3::from_quat(*body.rotation());
        let wobble = self.arcade.as_ref().and_then(|a| a.bike.as_ref().map(|b| b.wobble / a.tune.wobble_frequency)).unwrap_or(-1.0);
        let bike = crate::rider::Bike {
            steer: sim.inputs.steer,
            throttle: sim.inputs.throttle,
            brake: sim.inputs.brake,
            handbrake: sim.inputs.handbrake,
            speed: sim.speed,
            gear: sim.trans.gear,
            shift_timer: sim.trans.timer,
            burnout: self.arcade.as_ref().map_or(0.0, |a| a.burnout),
            hold: sim.hold(),
            iac_locked: self.locks & locks::IAC != 0,
            airtime: sim.airtime,
            velocity: body.linvel(),
            rows,
            wobble,
        };
        let (pos, rot, lin, ang, com) = (body.translation(), *body.rotation(), body.linvel(), body.angvel(), body.center_of_mass());
        rider.update(&self.rider_input, &bike, rows.y_axis.y, dt, garage);
        if let (Some(launch), Some(ty)) = (rider.launch.take(), rider.ragdoll_type.clone()) {
            let m = glam::Mat4::from_rotation_translation(rot, pos);
            rider.ragdoll = crate::ragdoll::Ragdoll::start(world, &ty, &rider.channels, m, launch, |p| lin + ang.cross(p - com));
        }
        if let (Some(r), Some(ty)) = (&rider.ragdoll, &rider.ragdoll_type) {
            r.follow(world, ty, &rider.channels);
        }
    }

    /// The replay director's rider point (FUN_00509AB0 0x509B04..0x509B34: car +0x20 the rider, its ragdoll instance
    /// +0x11C, set only by the launch FUN_002EA4C0 and cleared by the drop FUN_002EADE0, and its pose +0xB0): the pose's
    /// first world matrix (+8, 0x30 each; translation +0x24), world[0] = local[0] · the pose's root (car-definition.md),
    /// so the root bone's position channels 0..2 at the rider's matrix, the crash ragdoll's body as it is drawn
    /// ([`Self::rider_matrix`]). None without a ragdoll.
    pub fn rider_root(&self, world: &World) -> Option<Vec3> {
        let r = self.rider.as_ref()?;
        let m = r.ragdoll.as_ref()?.matrix(world)?;
        let c = r.channels.get(0..3)?;
        Some(m.transform_point3(Vec3::new(c[0], c[1], c[2])))
    }

    /// The rider's crash ragdoll before a physics step: its velocity for the step.
    pub fn rider_pre_step(&mut self, world: &mut World) {
        if let Some((r, ty)) = self.rider.as_mut().and_then(|r| Some((r.ragdoll.as_mut()?, r.ragdoll_type.as_ref()?))) {
            r.pre_step(world, ty);
        }
    }

    /// Where the rider is drawn (rider +0xC): the crash ragdoll's body while there is one, else the bike's matrix.
    pub fn rider_matrix(&self, world: &World) -> Option<glam::Mat4> {
        self.rider.as_ref()?.ragdoll.as_ref()?.matrix(world)
    }

    /// The owner's contact callback FUN_002C5308, once per touching pair: the car's vt+0x24 (FUN_002DCF20) lowers its
    /// centre of mass, so a car that scrapes along does not tip over; then the rider's call: while the car has no mode (car vt+0x34), each touching
    /// pair's summed impulse on this car goes to the rider's contact handler (vt+0x1C = FUN_002E9D98) with whether
    /// the other is a movable prop (its archetype's type flags & 2: 0x402 / 0x2, the port's [`GROUP_PROP`]).
    pub fn owner_contacts(&mut self, world: &World) {
        if let (Some(sim), Some(body)) = (self.sim.as_mut(), world.physics.bodies.get(self.chassis)) {
            // One callback per instance touched (the whole city is one).
            for _ in crate::props::pair_impulses(world, body) {
                sim.ease_com_height(0.001, 5.0);
            }
        }
        if !self.free() {
            return;
        }
        let speed = self.sim.as_ref().map_or(0.0, |s| s.speed);
        let Some(rider) = self.rider.as_mut() else { return };
        let Some(body) = world.physics.bodies.get(self.chassis) else { return };
        let rows = glam::Mat3::from_quat(*body.rotation());
        for &col in body.colliders() {
            for pair in world.physics.contact_pairs_with(col) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let first = pair.collider1 == col;
                let j: Vec3 = pair.total_impulse() * if first { 1.0 } else { -1.0 };
                let other = if first { pair.collider2 } else { pair.collider1 };
                let prop = world.physics.colliders.get(other).is_some_and(|c| c.collision_groups().memberships.contains(GROUP_PROP));
                rider.contact(j, rows, speed, prop);
            }
        }
    }

    /// The player set-up 0x50C218's stuck watch (FUN_0030DF08 / FUN_0030DF40 with the pack's `vehStuck`), for a local
    /// player's car; the AI set-up builds none.
    pub fn player_setup(&mut self) {
        self.stuck = self.sim.as_ref().and_then(|s| s.tune.stuck.clone()).map(crate::carsim::stuck::Stuck::new);
        self.zone_handling = self.sim.as_ref().map(|s| (Default::default(), s.tune.w94, self.arcade.as_ref().map(|a| a.tune.clone())));
    }

    /// The owner update's Zone handling part (FUN_002C35F8 0x2C4140..0x2C43C4, offline): while the player's ability
    /// is Zone in state 3 (`zone`), FUN_002E1AE8 at owner +0x48's blend and the config's re-apply bit set; otherwise a
    /// set bit re-blends the tunes from the pack (FUN_002E2290 → the arcade tune and W94 as loaded; FUN_002E01F8 /
    /// FUN_002E3C08 → the wheel tunes and centre of mass, with the hydraulics' FUN_002D9A00 when they are on or in a
    /// demo mode). Both paths then give a four-wheeler in a two-wheel lean (arcade V +0x12 ≠ 0) the arcade tune's
    /// LeanSteerLimit as its front SteeringLimit.
    pub fn zone_handling_step(&mut self, zone: bool) {
        let bike = self.wheels.len() == 2;
        let (Some((z, w94, arcade_base)), Some(sim)) = (self.zone_handling.as_mut(), self.sim.as_mut()) else { return };
        let mut changed = false;
        if zone {
            if let Some(t) = sim.tune.zone_handling.clone() {
                crate::carsim::zone_handling::apply(&t, z.blend, sim, self.arcade.as_mut().map(|a| &mut a.tune));
            }
            z.reapply = true;
            changed = true;
        } else if z.reapply {
            z.reapply = false;
            sim.tune.w94 = *w94;
            if let (Some(a), Some(base)) = (self.arcade.as_mut(), arcade_base.as_ref()) {
                a.tune = base.clone();
            }
            let on = self.hydraulics.as_ref().is_some_and(|h| h.usable && (h.on || h.mode != 0));
            sim.hydraulics_reapply(on);
            changed = true;
        }
        if let Some(a) = self.arcade.as_ref().filter(|a| changed && !bike && a.lean_state != 0) {
            let limit = a.tune.lean_steer_limit;
            sim.tune.wheel_front.steering_limit = limit;
            for w in sim.wheels.iter_mut().filter(|w| w.front) {
                w.tune.steering_limit = limit;
            }
        }
    }

    /// The stuck watch's step (vehicle manager list +0x54 → vt+0x10 FUN_0030DFE8) on the game step `dt`, and what it
    /// asks for: the turn about the world up through the body point (FUN_0023F088 on the body rows, +0x84 kept), or
    /// the drop (0x30E250..0x30E460) with the traffic bodies `traffic` typed 0x1000 for its push-out.
    /// True on the drop (state 4).
    pub fn update_stuck(&mut self, world: &mut World, traffic: &[RigidBodyHandle], dt: f32) -> bool {
        use crate::carsim::stuck::{StuckAction, StuckInput};
        let (Some(stuck), Some(sim)) = (self.stuck.as_mut(), self.sim.as_mut()) else { return false };
        let body = &world.physics.bodies[self.chassis];
        let com = body.center_of_mass();
        let rot = *body.rotation();
        let input = StuckInput {
            pos: com,
            up_y: (rot * Vec3::Y).y,
            wipeout: self.wipeout.is_some(),
            gear: sim.trans.gear as i32,
            throttle: sim.inputs.throttle,
            handbrake: sim.inputs.handbrake,
            wheel_contact: sim.wheels.iter().any(|w| w.on_ground),
            // Driver +0x18 in the game's sign (+ right).
            steer: -self.steer_out,
        };
        match stuck.step(&input, dt) {
            StuckAction::None => {}
            StuckAction::Turn(angle) => {
                let body = &mut world.physics.bodies[self.chassis];
                let turned = Quat::from_rotation_y(angle) * rot;
                // M = M × R on the rows keeps the body point: the origin moves with the turn about it.
                let origin = com + turned * (rot.inverse() * (body.translation() - com));
                body.set_position(Pose::from_parts(origin, turned), true);
            }
            StuckAction::Drop => {
                // The frame: x = unit(up × the body's z row), y = up, z = x × up (a z row along up leaves x = 0 and the
                // game a degenerate matrix; the port keeps the rotation then: both components must be exactly 0).
                let (x, y, z) = crate::carsim::stuck::upright_axes(rot * Vec3::Z);
                let upright = if x == Vec3::ZERO { rot } else { Quat::from_mat3(&glam::Mat3::from_cols(x, y, z)) };
                // FUN_0030E788: the level's sphere test (vt+0x68 FUN_004E8408, the deepest hit) from the body point,
                // each hit pushing it out: radius 2 against the active and inactive objects typed 0x1000 (the traffic
                // cars), radius 2 against the static objects typed 0x10 (the props), radius 1 against the static
                // objects typed 0x800 (the city and the props); the car's own instance skipped.
                let own = self.chassis;
                let typed = |_: ColliderHandle, c: &Collider| c.parent().is_some_and(|h| h != own && traffic.contains(&h));
                let mut p = com;
                let probes = [
                    (2.0, QueryFilter::default().predicate(&typed)),
                    (2.0, QueryFilter::exclude_dynamic().exclude_rigid_body(own).groups(groups(Group::ALL, GROUP_STATIC_PROP))),
                    (1.0, QueryFilter::exclude_dynamic().exclude_rigid_body(own).groups(groups(Group::ALL, GROUP_CITY | GROUP_STATIC_PROP))),
                ];
                for (radius, filter) in probes {
                    if let Some((n, depth)) = world.sphere_contact_with(p, radius, filter) {
                        p = crate::carsim::stuck::push_out(p, n, depth);
                    }
                }
                p.y += stuck.tune.translation;
                // FUN_002674F0(trans, 2) above neutral; FUN_004DAD30 the momentum and velocities 0; FUN_004DAA88 the
                // matrix set as the instance's (the body point then at + R·ModelOffset, FUN_004DA8C0).
                if 2 <= sim.trans.gear {
                    sim.trans.set_gear(2);
                }
                let body = &mut world.physics.bodies[self.chassis];
                body.set_position(Pose::from_parts(p, upright), true);
                body.set_linvel(Vec3::ZERO, true);
                body.set_angvel(Vec3::ZERO, true);
                log::info!("stuck: dropped upright at ({:.1}, {:.1}, {:.1})", p.x, p.y, p.z);
                return true;
            }
        }
        false
    }

    /// The zone dents for the carpaint deformation (FUN_002C7730 per zone, 0 without zones).
    pub fn zone_dents(&self) -> [f32; 16] {
        let mut d = [0.0; 16];
        if let Some(z) = &self.zones {
            for (k, v) in d.iter_mut().enumerate() {
                *v = z.dent(k);
            }
        }
        d
    }

    /// Engine-sound inputs from the ported simulation (DriveState fields as the vehAudio code reads them).
    pub fn sound_drive(&self) -> Option<crate::engine_sound::DriveState> {
        let sim = self.sim.as_ref()?;
        let e = &sim.engine;
        use crate::carsim::engine::RAD_TO_RPM;
        Some(crate::engine_sound::DriveState {
            rpm: e.rpm(),
            idle_rpm: e.omega_idle * RAD_TO_RPM,
            opt_rpm: e.omega_opt * RAD_TO_RPM,
            max_rpm: e.omega_max * RAD_TO_RPM,
            // |engine +0x10| / engine +0x14 (FUN_002D0B20).
            load: if 0.0 < e.torque_opt { e.torque.abs() / e.torque_opt } else { 0.0 },
            throttle: sim.inputs.throttle,
            gear: sim.trans.gear,
            gear_count: sim.trans.count(),
            // FUN_002C31D8 (Q) is "two wheels": a car never takes the wheelie pitch boost.
            wheelie: false,
            warble_allowed: true,
            sim_b0: sim.speed,
            // The wrapper's vtable +0x38 (0x5BE2F0) returns car +0x154, the airtime.
            rev_gate: sim.airtime,
            boost_timer: e.boost_timer,
            boost_duration: e.tune.boost_duration,
            torque_ratio: if 0.0 < e.torque_opt { e.torque / e.torque_opt } else { 0.0 },
            backfire_chance: sim.tune.wc0,
            shift_request: sim.trans.shift_request,
        })
    }

    /// Tyre-sound inputs per wheel (FUN_002D10F0 → FUN_00570B88): skid +0x168, suspension velocity
    /// +0x158 / (SuspensionExtent + SuspensionLimit), contact +0x171.
    pub fn sound_wheels(&self) -> Option<[crate::wheel_sound::WheelInput; 4]> {
        let sim = self.sim.as_ref()?;
        let mut out = [crate::wheel_sound::WheelInput::default(); 4];
        for (o, w) in out.iter_mut().zip(&sim.wheels) {
            *o = crate::wheel_sound::WheelInput {
                slip: w.skid,
                suspension: w.susp_vel / (w.tune.suspension_extent + w.tune.suspension_limit),
                contact: w.on_ground,
                sound_id: w.sound_id,
                fx: w.sound_fx,
            };
        }
        Some(out)
    }
}

/// Whether a part with these slots is left out under the `.carcfg` values: the car field of each slot is the key's
/// value (FUN_002C6678), and the part shows only where every slot's field equals its index (FUN_00302478).
fn hide_part(parts: &[(String, u8)], value: impl Fn(&str) -> i32) -> bool {
    // The pop-up headlight tag (`(popup headlights)`) is never a config choice: FUN_002F94C8 always selects them.
    parts.iter().any(|(key, index)| !key.starts_with('(') && value(key) != *index as i32)
}

/// The body-part slot FUN_002F94C8 binds to a camera volume kind (customisation.md "Camera volumes"): its `.carcfg`
/// key (the export's part tag). Kind 12 is the pop-up headlight entry `popup_bound`.
fn volume_key(kind: u32) -> Option<&'static str> {
    Some(match kind {
        12 => "(popup headlights)",
        13 => "TaillightGeomIdx",
        14 => "FrontBumperIdx",
        15 => "RearBumperIdx",
        16 => "SideSkirtIdx",
        17 => "HoodIdx",
        _ => return None,
    })
}

/// Whether car-space point `p` is inside a camera volume: FUN_00308358 counts it outside when n · p − d < 0 for any
/// plane (so a volume without planes holds every point).
pub fn volume_holds(planes: &[[f32; 4]], p: Vec3) -> bool {
    planes.iter().all(|n| n[0] * p.x + n[1] * p.y + n[2] * p.z - n[3] >= 0.0)
}

/// The car LOD level for a rule (Car::lod_level).
pub fn lod_level(r: &[f32; 8], chassis: Mat4, view: Mat4, eye: Vec3, slope_x: f32) -> u8 {
    let f = if slope_x < 0.4 { 0.4 / slope_x } else { 1.0 };
    let pos = chassis.w_axis.truncate();
    let z = chassis.z_axis.truncate().normalize_or_zero();
    let v = (eye - pos).normalize_or_zero();
    let k = 2.0 * (1.0 - v.dot(z).abs()) + 1.0;
    let dist = [r[0] * f, r[1] * f * k, r[2] * f * k];
    let centre = chassis.transform_point3(Vec3::new(r[4], r[5], r[6]));
    let depth = -(view.transform_point3(centre)).z - r[7];
    let mut level = 0;
    while level < 3 && depth > dist[level] {
        level += 1;
    }
    level as u8
}

/// Gives every collider of `body` a material's friction and elasticity.
pub fn set_material(world: &mut World, body: RigidBodyHandle, (friction, elasticity): (f32, f32)) {
    let colliders: Vec<ColliderHandle> = world.physics.bodies.get(body).map(|b| b.colliders().to_vec()).unwrap_or_default();
    for h in colliders {
        if let Some(c) = world.physics.colliders.get_mut(h) {
            c.set_friction(friction);
            c.set_restitution(elasticity);
        }
    }
}

/// The friction and elasticity of `body`'s colliders.
pub fn material(world: &World, body: RigidBodyHandle) -> (f32, f32) {
    let first = world.physics.bodies.get(body).and_then(|b| b.colliders().first());
    first.and_then(|&h| world.physics.colliders.get(h)).map_or((0.0, 0.0), |c| (c.friction(), c.restitution()))
}

#[cfg(test)]
mod surface_material_tests {
    use super::*;

    /// GU-112: the level-0 rim only when slow and near, the blur by the turn per 40 ms.
    /// FUN_004E5118: the lower end first, and an axis with more misses than another gives way to it.
    #[test]
    fn the_sweep_orders_pairs_and_changes_axis() {
        let h = |i| RigidBodyHandle::from_raw_parts(i, 0);
        let mut s = Sweep::default();
        // Two in a column over x: they overlap on the x axis and never touch.
        s.step(&[(h(0), Vec3::new(0.5, 0.0, 0.0), 1.0), (h(1), Vec3::new(0.0, 10.0, 0.0), 1.0)]);
        assert!(s.low[&h(1)] < s.low[&h(0)]);
        assert_eq!((s.axes[0], s.misses), (1, [1, 0, 0]));
        s.step(&[(h(0), Vec3::new(0.5, 0.0, 0.0), 1.0), (h(1), Vec3::new(0.0, 10.0, 0.0), 1.0)]);
        assert!(s.low[&h(0)] < s.low[&h(1)]);
    }

    #[test]
    fn brakes_heat_with_speed_and_cool() {
        let dt = 0.04;
        assert!((brake_temp(0.2, 1.0, 60.0, dt) - 0.21).abs() < 1e-6);
        assert!((brake_temp(0.2, 0.5, 60.0 / 2.237 / 2.0, dt) - 0.2025).abs() < 1e-6);
        assert_eq!(brake_temp(0.985, 1.0, 60.0, dt), 1.0);
        assert!((brake_temp(0.2, 1.0, 2.0, dt) - 0.197).abs() < 1e-6);
        assert_eq!(brake_temp(0.012, 0.0, 60.0, dt), 0.0);
    }

    #[test]
    fn rim_look_by_turn_and_distance() {
        let per_frame = |turn: f32| turn / (0.04 * 0.9);
        assert_eq!(rim_look(0.0, 6.9, 0.305), 0);
        assert_eq!(rim_look(0.0, 7.1, 0.305), 1);
        assert_eq!(rim_look(0.0, 13.9, 0.711), 0);
        assert_eq!(rim_look(per_frame(0.39), 1.0, 0.4), 0);
        assert_eq!(rim_look(per_frame(-0.40), 1.0, 0.4), 2);
        assert_eq!(rim_look(per_frame(1.57), 50.0, 0.4), 2);
        assert_eq!(rim_look(per_frame(1.58), 1.0, 0.4), 3);
    }
    use crate::carsim::surface::{Surface, Surfaces};

    #[test]
    fn the_segment_probe_meets_the_static_list_only() {
        let mut w = World::flat();
        // At x = 0 a traffic-like body, at 10 a knockable prop, at 20 a static prop, all 1 m high.
        let add = |w: &mut World, x: f32, body: RigidBodyBuilder, g: InteractionGroups| {
            let h = w.physics.insert_body(body.translation(Vec3::new(x, 0.5, 0.0)));
            w.physics.insert_collider(ColliderBuilder::cuboid(0.5, 0.5, 0.5).collision_groups(g), Some(h));
        };
        add(&mut w, 0.0, RigidBodyBuilder::kinematic_position_based(), groups(Group::ALL, Group::ALL));
        add(&mut w, 10.0, RigidBodyBuilder::fixed(), crate::props::inactive_groups());
        add(&mut w, 20.0, RigidBodyBuilder::fixed(), groups(GROUP_PROP | GROUP_STATIC_PROP, Group::ALL));
        w.physics.step();
        let height = |x: f32| w.segment_probe(Vec3::new(x, 3.0, 0.0), Vec3::new(x, -1.0, 0.0)).map(|(p, n)| ((p.y * 100.0).round() / 100.0 + 0.0, n.y.round()));
        assert_eq!([0.0, 10.0, 20.0].map(height), [Some((0.0, 1.0)), Some((0.0, 1.0)), Some((1.0, 1.0))]);
        // A static lamp post's capsule is met, but has no polygon.
        add(&mut w, 30.0, RigidBodyBuilder::fixed(), groups(GROUP_PROP | GROUP_STATIC_PROP, Group::ALL));
        let post = w.physics.insert_body(RigidBodyBuilder::fixed().translation(Vec3::new(40.0, 0.5, 0.0)));
        w.physics.insert_collider(ColliderBuilder::capsule_y(0.5, 0.2).collision_groups(groups(GROUP_PROP | GROUP_STATIC_PROP, Group::ALL)), Some(post));
        w.physics.step();
        let polygon = |x: f32| w.surface_probe(Vec3::new(x, 3.0, 0.0), Vec3::new(x, -1.0, 0.0)).map(|(_, _, p)| p);
        assert_eq!([0.0, 30.0, 40.0].map(polygon), [Some(true), Some(true), Some(false)]);
        // Only the segment's own length.
        assert!(w.segment_probe(Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, 2.0, 0.0)).is_none());
    }

    #[test]
    fn tagged_colliders_take_their_surface_material_and_multiply() {
        let mut world = World::flat();
        let tag = world.surface_index("wall");
        let wall = world.physics.insert_collider(ColliderBuilder::cuboid(1.0, 1.0, 1.0).user_data(tag), None);
        let plain = world.physics.insert_collider(ColliderBuilder::cuboid(1.0, 1.0, 1.0), None);
        let wall_mtl = Surface { name: "wall".into(), friction: 0.5, elasticity: 0.2, ..Surface::default_surface() };
        world.apply_surfaces(&Surfaces { list: vec![Surface::default_surface(), wall_mtl] });
        let c = &world.physics.colliders[wall];
        assert_eq!((c.friction(), c.restitution()), (0.5, 0.2));
        assert_eq!(c.friction_combine_rule(), CoefficientCombineRule::Multiply);
        let c = &world.physics.colliders[plain];
        assert_eq!((c.friction(), c.restitution()), (0.5, 0.0), "untagged colliders are left alone");
        assert_eq!(c.friction_combine_rule(), CoefficientCombineRule::Average);
    }
}

#[cfg(test)]
mod wheel_probe_tests {
    use super::*;

    /// Wheel probes meet dynamic bodies, not the car's own or the one they start in, and a ghost only the statics.
    #[test]
    fn probes_meet_moving_bodies() {
        let mut world = World::flat();
        let own = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(0.0, 1.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::cuboid(0.5, 0.5, 0.5).collision_groups(groups(GROUP_CAR, Group::ALL)), Some(own));
        let lid = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(0.0, 0.1, 0.0)));
        world.physics.insert_collider(ColliderBuilder::cuboid(1.0, 0.1, 1.0).collision_groups(groups(GROUP_CAR, Group::ALL)), Some(lid));
        world.physics.gravity = Vec3::ZERO;
        world.physics.step();
        let y = |fixed, ghost, from: f32| wheel_probe(&world, own, fixed, ghost, Vec3::new(0.0, from, 0.0), -Vec3::Y, 2.0).map(|(_, t, _)| from - t);
        assert!((y(true, false, 1.0).unwrap() - 0.2).abs() < 0.01);
        assert!((y(false, false, 1.0).unwrap() - 0.2).abs() < 0.01);
        assert!(y(true, true, 1.0).unwrap().abs() < 0.01);
        assert!(y(true, false, 0.1).unwrap().abs() < 0.01);
        assert!(y(false, true, 1.0).is_none());
        // A thrown rider (type 0x2000) is one of them: the wheels' mask takes every type.
        let rider = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(4.0, 0.5, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.1).collision_groups(crate::ragdoll::rider_groups()), Some(rider));
        world.physics.step();
        let t = wheel_probe(&world, own, true, false, Vec3::new(4.0, 1.0, 0.0), -Vec3::Y, 2.0).unwrap().1;
        assert!((t - 0.4).abs() < 0.01);
    }

    #[test]
    fn a_wheel_push_leaves_what_passes_the_threshold() {
        let p = WheelPush { body: RigidBodyHandle::invalid(), impulse: Vec3::new(0.0, 0.0, 200.0), at: Vec3::ZERO };
        assert!((p.past(50.0).unwrap().z - 150.0).abs() < 1e-3);
        assert!(p.past(200.0).is_none());
    }
}

#[cfg(test)]
mod ground_aligned_tests {
    use super::*;

    #[test]
    fn flat_ground_is_the_heading_and_slopes_tilt_up() {
        let h = 0.7;
        let q = ground_aligned(h, Some(Vec3::Y));
        assert!(q.angle_between(Quat::from_rotation_y(h)) < 1e-5);
        let n = Vec3::new(0.2, 1.0, 0.1).normalize();
        let q = ground_aligned(h, Some(n));
        assert!((q * Vec3::Y).distance(n) < 1e-5);
        // Forward stays in the vertical plane of the heading.
        let f = q * Vec3::Z;
        let side = Vec3::new(h.cos(), 0.0, -h.sin());
        assert!(f.dot(n).abs() < 1e-5);
        assert!((f - side * f.dot(side)).length() > 0.9);
    }
}

#[cfg(test)]
mod straight_line_tests {
    use super::*;

    /// Every exported car (out/engine, git-ignored) on flat ground at full throttle for 3 s: prints the heading
    /// drift and speed. A diagnostic for the carsim pivot / moment reference (GU-16); run with
    /// `cargo test --release straight_line -- --ignored --nocapture`. Switches: THR (throttle; the controller's 0.4
    /// dead zone is not applied here), NO_ARC (no arcade layer), NO_BOUND (box instead of the hull), NO_SURF.
    #[test]
    #[ignore]
    fn straight_line_drift_of_every_car() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
        let Ok(entries) = mc3_assets::fs::read_dir(root.join("audio/vehicles")) else { return };
        let surfaces = if std::env::var("NO_SURF").is_ok() { None } else { crate::carsim::surface::Surfaces::load(&root.join("audio/physicslib")).ok() };
        let mut rows = Vec::new();
        for e in entries.flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().trim_end_matches(".physics.json").to_owned();
            if !p.to_string_lossy().ends_with(".physics.json") {
                continue;
            }
            let Ok(scene) = Scene::load(root.join(format!("{name}.glb"))) else { continue };
            let Ok(phys) = crate::carsim::tune::CarPhysics::load(&p) else { continue };
            let mut tune = phys.stock;
            tune.driver = phys.driver;
            tune.bound = phys.bound;
            if std::env::var("NO_ARC").is_ok() { tune.arcade = None; }
            if std::env::var("NO_BOUND").is_ok() { tune.bound = None; }
            if let Some(s) = &surfaces {
                tune.surfaces = s.clone();
            }
            let mut world = World::flat();
            let Ok(mut car) = Car::new(&mut world, &scene, Vec3::new(0.0, 0.5, 0.0), 0.0, None, Some(tune)) else { continue };
            let h0 = car.heading(&world);
            let thr: f32 = std::env::var("THR").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
            let controls = Controls { throttle: thr, ..Default::default() };
            for _ in 0..180 {
                car.update(&mut world, controls, 1.0 / 60.0);
                world.physics.step();
            }
            let dh = (car.heading(&world) - h0 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            let x = world.physics.bodies[car.chassis].translation().x;
            rows.push((dh.abs(), name, dh, x, car.speed(&world) * 3.6));
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, n, dh, x, v) in &rows {
            println!("{n:28} heading drift {dh:+.4} rad, lateral {x:+.2} m, {v:.0} km/h");
        }
    }
}

#[cfg(test)]
mod lod_tests {
    use super::*;

    /// The 350Z rule: 30 / 50 / 100 / 110 m, centre (0, 0, −0.058), radius 3. Seen end-on (k = 1) at a normal FOV the
    /// car switches at 33, 53 and 103 m of view depth to the centre; side-on (k = 3) the later switches move out.
    #[test]
    fn a_part_shows_only_when_every_slot_on_its_path_is_selected() {
        // FUN_00302478: a node shows only at the car's index for its slot; a grill under the stock hood needs both.
        let cfg = |k: &str| match k {
            "HoodIdx" => 0,
            "FrontGrillIdx" => 2,
            _ => 0,
        };
        assert!(!hide_part(&[], cfg));
        assert!(!hide_part(&[("HoodIdx".into(), 0)], cfg));
        assert!(hide_part(&[("HoodIdx".into(), 3)], cfg));
        assert!(!hide_part(&[("HoodIdx".into(), 0), ("FrontGrillIdx".into(), 2)], cfg));
        assert!(hide_part(&[("HoodIdx".into(), 0), ("FrontGrillIdx".into(), 1)], cfg));
    }

    #[test]
    fn lod_level_follows_the_traced_rule() {
        let rule = [30.0, 50.0, 100.0, 110.0, 0.0, 0.0, -0.058, 3.0];
        let chassis = Mat4::IDENTITY;
        // Eye on the car's +Z axis looking at it: view depth = distance.
        let at = |d: f32, side: bool| {
            let eye = if side { Vec3::new(d, 0.0, -0.058) } else { Vec3::new(0.0, 0.0, d - 0.058) };
            let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 0.0, -0.058), Vec3::Y);
            lod_level(&rule, chassis, view, eye, 1.0)
        };
        assert_eq!(at(32.0, false), 0);
        assert_eq!(at(34.0, false), 1);
        assert_eq!(at(54.0, false), 2);
        assert_eq!(at(104.0, false), 3);
        assert_eq!(at(104.0, true), 1);
        assert_eq!(at(304.0, true), 3);
        // A narrow FOV (slope 0.2) doubles the distances.
        let eye = Vec3::new(0.0, 0.0, 40.0);
        let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
        assert_eq!(lod_level(&rule, chassis, view, eye, 0.2), 0);
    }
}

#[cfg(test)]
mod wreck_tests {
    use super::*;

    /// A wrecked car is held until its delay runs out (real time), then repaired and set upright on the ground
    /// facing its recorded direction (FUN_002C35F8).
    #[test]
    fn a_wreck_recovers_upright_after_its_delay() {
        // The exported 350Z (out/engine, git-ignored); skipped without it.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
        let Ok(scene) = Scene::load(root.join("vp_350z_04.glb")) else { return };
        let mut world = World::flat();
        let mut car = Car::new(&mut world, &scene, Vec3::new(5.0, 2.0, 7.0), 0.0, None, None).unwrap();
        // Lying on its side.
        world.physics.bodies[car.chassis].set_rotation(Quat::from_rotation_z(1.5), true);
        let dir = Vec3::new(1.0, 0.0, 0.0);
        car.wreck = Some(Wreck { steer: 1.0, dir, delay: 3.0 });
        assert!(!car.update_wreck(&mut world, 2.0));
        assert!(car.wreck.is_some());
        // FUN_002DD6E8 passes the body matrix (+0x60), whose position +0x84 is the placement point.
        let at = world.physics.bodies[car.chassis].center_of_mass();
        assert!(car.update_wreck(&mut world, 1.0));
        assert!(car.wreck.is_none());
        let body = &world.physics.bodies[car.chassis];
        assert!((*body.rotation() * Vec3::Y).distance(Vec3::Y) < 1e-4);
        assert!((*body.rotation() * -Vec3::Z).distance(dir) < 1e-4);
        // No carsim here, so no ModelOffset: the body origin lands on the ground below that point.
        let p = body.translation();
        assert!((p.x - at.x).abs() < 1e-3 && (p.z - at.z).abs() < 1e-3 && p.y.abs() < 1e-3, "{p:?} {at:?}");
    }

    /// A wiped-out bike is held until its delay runs out, then set upright facing its recorded direction, without the
    /// wreck's repair (FUN_002C35F8's mode-8 branch).
    #[test]
    fn a_wipeout_recovers_upright_after_its_delay() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
        let Ok(scene) = Scene::load(root.join("vp_350z_04.glb")) else { return };
        let mut world = World::flat();
        let mut car = Car::new(&mut world, &scene, Vec3::new(5.0, 2.0, 7.0), 0.0, None, None).unwrap();
        world.physics.bodies[car.chassis].set_rotation(Quat::from_rotation_z(1.5), true);
        let dir = Vec3::new(0.0, 0.0, 1.0);
        car.wipeout = Some(Wipeout { dir, delay: 2.0 });
        assert!(!car.free());
        assert!(!car.update_wipeout(&mut world, 1.5));
        assert!(car.update_wipeout(&mut world, 0.5));
        assert!(car.wipeout.is_none() && car.free());
        let body = &world.physics.bodies[car.chassis];
        assert!((*body.rotation() * Vec3::Y).distance(Vec3::Y) < 1e-4);
        assert!((*body.rotation() * -Vec3::Z).distance(dir) < 1e-4);
        // A wreck takes precedence: mode 2's recovery clears mode 8 too (FUN_002DD860(car, 10)).
        car.wipeout = Some(Wipeout { dir, delay: 5.0 });
        car.wreck = Some(Wreck { steer: 1.0, dir, delay: 0.5 });
        assert!(!car.update_wipeout(&mut world, 1.0));
        assert!(car.update_wreck(&mut world, 1.0));
        assert!(car.wipeout.is_none());
    }

    /// In fluid the recovery leaves the car where it is, not righted (FUN_00263588 before the buoyancy reset), and
    /// reports it for FUN_003460A0 / FUN_0025D978.
    #[test]
    fn a_wreck_in_fluid_is_not_righted() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
        let Ok(scene) = Scene::load(root.join("vp_350z_04.glb")) else { return };
        let mut world = World::flat();
        let mut car = Car::new(&mut world, &scene, Vec3::new(5.0, 2.0, 7.0), 0.0, None, None).unwrap();
        let tilt = Quat::from_rotation_z(1.5);
        world.physics.bodies[car.chassis].set_rotation(tilt, true);
        car.in_fluid = true;
        car.probe_static = false;
        car.wreck = Some(Wreck { steer: 1.0, dir: Vec3::X, delay: 1.0 });
        assert!(car.update_wreck(&mut world, 1.0));
        // FUN_002DC140 (0x2C3BA8) puts the static table back in the wheel probes.
        assert!(car.fluid_recovery && !car.in_fluid && car.probe_static);
        assert!(world.physics.bodies[car.chassis].rotation().angle_between(tilt) < 1e-4);
    }
}

#[cfg(test)]
mod burnout_tests {
    use super::*;

    /// The exported 350Z (out/engine, git-ignored) on flat ground: throttle with the handbrake holds it in place while
    /// the burnout fills (+0x14E 1 → 2), and the release launches it (+0x14E 3) until the burnout runs out.
    #[test]
    fn a_held_burnout_launches_the_car() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
        let Ok(scene) = Scene::load(root.join("vp_350z_04.glb")) else { return };
        let phys = match crate::carsim::tune::CarPhysics::load(&root.join("audio/vehicles/vp_350z_04.physics.json")) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipped: {e:#}");
                return;
            }
        };
        let mut tune = phys.stock;
        tune.driver = phys.driver;
        tune.bound = phys.bound;
        let mut world = World::flat();
        let mut car = Car::new(&mut world, &scene, Vec3::new(0.0, 0.5, 0.0), 0.0, None, Some(tune)).unwrap();
        let held = Controls { throttle: 1.0, handbrake: true, ..Default::default() };
        for _ in 0..120 {
            car.update(&mut world, held, 1.0 / 60.0);
            world.physics.step();
        }
        let burnout = car.arcade.as_ref().unwrap().burnout;
        assert_eq!((car.burn_state, burnout), (2, 1.0));
        assert!(car.speed(&world).abs() < 1.0, "{}", car.speed(&world));
        let go = Controls { throttle: 1.0, ..Default::default() };
        for _ in 0..30 {
            car.update(&mut world, go, 1.0 / 60.0);
            world.physics.step();
        }
        assert_eq!(car.burn_state, 3);
        // About 10 m/s after half a second (the push alone is +0xA8 = 20 m/s²).
        assert!(8.0 < car.speed(&world), "{}", car.speed(&world));
        // +0x150 falls by +0xB0 = 0.7 per second at full throttle: gone after ~1.4 s.
        for _ in 0..60 {
            car.update(&mut world, go, 1.0 / 60.0);
            world.physics.step();
        }
        assert_eq!(car.burn_state, 0);
    }
}

#[cfg(test)]
mod wheelie_tests {
    use super::*;

    /// A car without a wheelie bar lifts its nose when a burnout is released (arcade branch E); with one it does not.
    #[test]
    fn burnout_release_lifts_the_nose_without_a_wheelie_bar() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
        let Ok(scene) = Scene::load(root.join("vp_gallardo_04.glb")) else { return };
        let Ok(phys) = crate::carsim::tune::CarPhysics::load(&root.join("audio/vehicles/vp_gallardo_04.physics.json")) else { return };
        let pitch = |bar: i32| {
            let mut tune = phys.stock.clone();
            tune.driver = phys.driver.clone();
            tune.bound = phys.bound.clone();
            let mut world = World::flat();
            let mut car = Car::new(&mut world, &scene, Vec3::new(0.0, 0.5, 0.0), 0.0, None, Some(tune)).unwrap();
            car.select_parts(|k| if k == "WheelieBarIdx" { bar } else { 0 });
            let held = Controls { throttle: 1.0, handbrake: true, ..Default::default() };
            for _ in 0..120 {
                car.update(&mut world, held, 1.0 / 60.0);
                world.physics.step();
            }
            let go = Controls { throttle: 1.0, ..Default::default() };
            let mut lowest = f32::MAX;
            for _ in 0..40 {
                car.update(&mut world, go, 1.0 / 60.0);
                world.physics.step();
                // The forward row's y (R2.y): negative with the nose up (the car faces −z).
                let r = Mat3::from_quat((*world.physics.bodies[car.chassis].rotation()).into());
                lowest = lowest.min(r.col(2).y);
            }
            lowest
        };
        let (free, barred) = (pitch(0), pitch(1));
        assert!(free < barred - 0.01, "wheelie {free} vs wheelie bar {barred}");
    }
}

/// The player update's hill camera term (0x516610..): with controller +0x1C = v, the current chase camera's +0x1B0
/// (VertOffset, the look-at's lift) = −`CamRiseDn` · v and +0x1B4 (an added goal pitch) = −`CamPitchDn` · v for
/// v > 0, else −`CamRiseUp` · v and −`CamPitchUp` · v; both 0 with the option off (`r` all 0).
pub fn hill_term(v: f32, r: [f32; 4]) -> (f32, f32) {
    if 0.0 < v {
        (-r[1] * v, -r[3] * v)
    } else {
        (-r[0] * v, -r[2] * v)
    }
}

#[cfg(test)]
mod hill_tests {
    /// The stick pushed up (v < 0) lifts and pitches the camera by the Up factors, down by the Dn ones; the option
    /// off gives 0.
    #[test]
    fn hill_term_signs() {
        let r = crate::camfx::RISE_PITCH;
        let (lift, pitch) = super::hill_term(-1.0, r);
        assert!((lift - 0.75).abs() < 1e-6 && (pitch - 10f32.to_radians()).abs() < 1e-6);
        let (lift, pitch) = super::hill_term(0.5, r);
        assert!(lift == 0.0 && (pitch + 0.5 * 5f32.to_radians()).abs() < 1e-6);
        assert_eq!(super::hill_term(-1.0, [0.0; 4]), (0.0, 0.0));
    }
}

#[cfg(test)]
mod camera_volume_tests {
    use super::*;

    #[test]
    fn volume_holds_points_on_the_inner_side_of_every_plane() {
        // The 350Z's hood volume (kind 17): below the hood line, between the sides, ahead of z ≈ −2.07.
        let hood = [[0.0, -0.987, 0.163, -0.9], [-0.99, -0.118, 0.076, -1.017], [0.989, -0.128, 0.074, -1.027], [0.0, 0.092, 0.996, -2.065]];
        assert!(volume_holds(&hood, Vec3::new(0.0, 0.5, 1.8)), "a bumper-height point at the front");
        assert!(!volume_holds(&hood, Vec3::new(0.0, 1.5, 1.8)), "above the hood");
        assert!(!volume_holds(&hood, Vec3::new(2.0, 0.5, 1.8)), "beside the car");
        assert!(volume_holds(&[], Vec3::splat(100.0)), "no planes: never outside");
    }

    #[test]
    fn pop_up_tags_are_never_a_config_choice() {
        let parts = [("(popup headlights)".to_string(), 1u8)];
        assert!(!hide_part(&parts, |_| 0));
        assert_eq!(volume_key(12), Some("(popup headlights)"));
        assert_eq!(volume_key(17), Some("HoodIdx"));
        assert_eq!(volume_key(18), None);
    }
}

#[test]
fn body_catalogue_matches_mesh_names() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/vp_350z_04.glb");
    if !path.on_disk() { return; }
    let scene = Scene::load(path).unwrap();
    let nodes = body_nodes(&scene);
    assert!(nodes.iter().any(|(node, key, index)| node.contains("_bumf15_bmx_uad473_") && key == "FrontBumperIdx" && *index == 10));
}

#[cfg(test)]
mod sphere_tests {
    use super::*;

    /// FUN_002390A8: a one-sided polygon. Over the face the depth is r âˆ’ d on both sides; beside an edge and behind
    /// nothing; a corner takes its own direction.
    #[test]
    fn a_sphere_against_a_polygon() {
        // A 4 m square in the plane y = 0, its front up.
        let q = [Vec3::new(-2.0, 0.0, -2.0), Vec3::new(-2.0, 0.0, 2.0), Vec3::new(2.0, 0.0, 2.0), Vec3::new(2.0, 0.0, -2.0)];
        let at = |x: f32, y: f32, z: f32| sphere_polygon(Vec3::new(x, y, z), 1.0, &q, Vec3::Y);
        assert_eq!(at(0.5, 0.25, 0.0), Some((Vec3::Y, 0.75)));
        assert_eq!(at(0.5, -0.25, 0.0), Some((Vec3::Y, 1.25)));
        assert_eq!(at(0.5, 1.5, 0.0), None);
        let (n, d) = at(2.3, 0.4, 1.0).unwrap();
        assert!((n - Vec3::new(0.6, 0.8, 0.0)).length() < 1e-5 && (d - 0.5).abs() < 1e-5, "{n:?} {d}");
        assert_eq!(at(2.3, -0.4, 1.0), None);
        let (n, d) = at(2.3, 0.0, 2.4).unwrap();
        assert!((n - Vec3::new(0.6, 0.0, 0.8)).length() < 1e-5 && (d - 0.5).abs() < 1e-5, "{n:?} {d}");
        assert_eq!(at(3.0, 0.2, 3.0), None);
    }

    /// FUN_0048B9C8 over a mesh: the polygon nearest the centre, pushing out of its front also from behind; two
    /// surfaces of one bound count as one.
    #[test]
    fn a_sphere_against_a_mesh_takes_the_nearest_polygon() {
        let v = vec![
            // A floor at y = 0 (front up) as a split square, and a wall at x = 3 (front âˆ’x).
            Vec3::new(-5.0, 0.0, -5.0), Vec3::new(-5.0, 0.0, 5.0), Vec3::new(5.0, 0.0, 5.0), Vec3::new(5.0, 0.0, -5.0),
            Vec3::new(3.0, 0.0, -5.0), Vec3::new(3.0, 0.0, 5.0), Vec3::new(3.0, 4.0, 5.0), Vec3::new(3.0, 4.0, -5.0),
        ];
        let mesh = |i: Vec<[u32; 3]>| ColliderBuilder::trimesh(v.clone(), i).unwrap().build();
        let both = mesh(vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]]);
        // Below the floor: out through the top.
        assert_eq!(polygons_contact(&both, Vec3::new(-1.0, -0.5, 0.0), 1.0), Some(Some((Vec3::Y, 1.5))));
        // In front of both, the wall the nearer.
        let (n, d) = polygons_contact(&both, Vec3::new(2.8, 0.6, 1.0), 1.0).unwrap().unwrap();
        assert!((n + Vec3::X).length() < 1e-5 && (d - 0.8).abs() < 1e-5, "{n:?} {d}");
        assert_eq!(polygons_contact(&both, Vec3::new(-1.0, 3.0, 0.0), 1.0), Some(None));
        assert_eq!(polygons_contact(&ColliderBuilder::ball(1.0).build(), Vec3::ZERO, 1.0), None);
        // Behind the wall by 0.5 and above the floor by 0.3: one bound keeps the nearer polygon (the floor), two bounds
        // the deeper hit (out through the wall's front).
        let mut world = World { physics: PhysicsWorld::new(), surface_names: Vec::new(), before: Default::default(), bounds: Default::default(), bound_types: Default::default(), sweep: Default::default() };
        let a = world.physics.insert_collider(mesh(vec![[0, 1, 2], [0, 2, 3]]), None);
        let b = world.physics.insert_collider(mesh(vec![[4, 5, 6], [4, 6, 7]]), None);
        world.physics.step();
        let hit = |w: &World| w.sphere_contact_with(Vec3::new(3.5, 0.3, 0.0), 1.0, QueryFilter::default()).unwrap();
        let (n, d) = hit(&world);
        assert!((n + Vec3::X).length() < 1e-5 && (d - 1.5).abs() < 1e-5, "{n:?} {d}");
        world.bounds.insert(a, 0);
        world.bounds.insert(b, 0);
        let (n, d) = hit(&world);
        assert!((n - Vec3::Y).length() < 1e-5 && (d - 0.7).abs() < 1e-5, "{n:?} {d}");
    }

    /// The cameras' mask 0x300: the city and the objects in `GROUP_CAMERA`, the goal probe the fixed ones alone.
    #[test]
    fn cameras_meet_their_types() {
        let mut world = World { physics: PhysicsWorld::new(), surface_names: Vec::new(), before: Default::default(), bounds: Default::default(), bound_types: Default::default(), sweep: Default::default() };
        let mut wall = |x: f32, member: Group| {
            let c = ColliderBuilder::cuboid(0.5, 5.0, 5.0).translation(Vec3::new(x, 0.0, 0.0)).collision_groups(groups(member, Group::ALL));
            world.physics.insert_collider(c, None)
        };
        wall(3.0, GROUP_PROP);
        wall(5.0, GROUP_PROP | GROUP_STATIC_PROP);
        wall(7.0, GROUP_PROP | GROUP_CAMERA);
        wall(9.0, GROUP_PROP | GROUP_STATIC_PROP | GROUP_CAMERA);
        world.physics.step();
        let none = RigidBodyHandle::invalid();
        let (f, n) = world.camera_sweep(Vec3::ZERO, Vec3::X * 20.0, 0.5, none, false).unwrap();
        assert!((f - 0.3).abs() < 1e-3 && (n + Vec3::X).length() < 1e-4, "{f} {n:?}");
        let (f, _) = world.camera_sweep(Vec3::ZERO, Vec3::X * 20.0, 0.5, none, true).unwrap();
        assert!((f - 0.4).abs() < 1e-3, "{f}");
        assert!(world.camera_sphere(Vec3::new(5.0, 0.0, 0.0), 0.5, none, false).is_none());
        assert!(world.camera_sphere(Vec3::new(6.2, 0.0, 0.0), 0.5, none, true).is_none());
        assert!(world.camera_sphere(Vec3::new(6.2, 0.0, 0.0), 0.5, none, false).is_some());
    }
}

#[cfg(test)]
mod aero_tests {
    use super::*;

    /// The car-sim wrapper's aero (FUN_0030BF88 / FUN_0030C028) on the exported vehicles: at the transmission's top
    /// speed the drag slows the car by the tune's `Drag` m/s², a tucked two-wheeler by `DragSlipstream`, an airborne
    /// one not at all; and the flag's 0.0025 comes on top.
    #[test]
    fn drag_is_the_tunes_deceleration_at_top_speed() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine");
        let Ok(scene) = Scene::load(root.join("vp_ducati_999r_04.glb")) else { return };
        let Ok(phys) = crate::carsim::tune::CarPhysics::load(&root.join("audio/vehicles/vp_ducati_999r_04.physics.json")) else { return };
        let (drag, Some(tucked)) = (phys.stock.aero.drag, phys.stock.aero.drag_slipstream) else { return };
        assert!((drag - 4.3).abs() < 1e-3 && (tucked - 2.2).abs() < 1e-3);
        let top = phys.stock.trans.high * 0.44704;
        let run = |tuck: bool| {
            let mut tune = phys.stock.clone();
            tune.driver = phys.driver.clone();
            tune.bound = phys.bound.clone();
            let mut world = World::flat();
            let mut car = Car::new(&mut world, &scene, Vec3::new(0.0, 0.5, 0.0), 0.0, None, Some(tune)).unwrap();
            let go = Controls { throttle: 1.0, stunt: tuck, stick_y: if tuck { -1.0 } else { 0.0 }, ..Default::default() };
            for _ in 0..20 * 60 {
                car.update(&mut world, go, 1.0 / 60.0);
                world.physics.step();
            }
            (car.speed(&world), car)
        };
        let (upright, mut car) = run(false);
        let (low, tucked_car) = run(true);
        assert!(upright + 5.0 < low, "{upright} {low}");
        assert!(!car.sim.as_ref().unwrap().tuck && tucked_car.sim.as_ref().unwrap().tuck);
        let sim = car.sim.as_mut().unwrap();
        assert!((sim.aero_coefs().0 * top * top - drag).abs() < 1e-3);
        sim.tuck = true;
        assert!((sim.aero_coefs().0 * top * top - tucked).abs() < 1e-3);
        sim.airtime = 0.3;
        assert_eq!(sim.aero_coefs().0, 0.0);
        sim.extra_drag = 0.0025;
        assert_eq!(sim.aero_coefs().0, 0.0025);
    }
}

/// FUN_001BBB80: a racer's upward speed is at most 20 m/s, plus three quarters of its level speed above 20 m/s; past
/// that the whole velocity is scaled down to the limit.
pub fn limit_climb(v: Vec3) -> Option<Vec3> {
    let limit = (20.0 + 0.75 * (v.x.hypot(v.z) - 20.0)).max(20.0);
    (limit < v.y).then(|| v * (limit / v.y))
}

#[cfg(test)]
#[test]
fn a_racer_climbs_no_faster_than_its_limit() {
    assert_eq!(limit_climb(Vec3::new(0.0, 19.0, 5.0)), None);
    assert_eq!(limit_climb(Vec3::new(0.0, 40.0, 10.0)), Some(Vec3::new(0.0, 20.0, 5.0)));
    assert_eq!(limit_climb(Vec3::new(60.0, 45.0, 0.0)), None);
    assert_eq!(limit_climb(Vec3::new(60.0, 100.0, 0.0)), Some(Vec3::new(30.0, 50.0, 0.0)));
}

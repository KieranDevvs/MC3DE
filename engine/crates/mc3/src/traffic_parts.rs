//! The traffic cars' loose parts (R-20, traffic.md "Loose parts"): the `.mcambientwindow` chunks an Agro-hit car
//! carries and sheds. The traffic set-up FUN_0022D070 loads the models `$/fx/agro_chunk0`, `1`, `2`, `2`
//! (DAT_00615840[0..3]) and one physics archetype from agro_chunk0's bound, then makes 32 records at 0x6B9EE0
//! (0x60 bytes each): a phInst of that archetype (FUN_004DEEA0) added to the level as an inactive object (level
//! vt+0x88(record, 0, 0xF)) and reset by FUN_00228A78 (matrix +0x10..+0x3C the identity DAT_006BBB70, owner +0x40,
//! chunk +0x4C, detached flag +0x52 cleared). A car's four slots +0x168 index them (−1 none).
//!
//! - FUN_00228E00 (`PartRing::attach`) gives a car a record per chunk, round the ring.
//! - FUN_00228B90 (`PartRing::detach`) throws one off as a physical object.
//! - FUN_00223DA0 (`PartRing::release`) drops a leaving car's slots.
//!
//! The records are level objects: inactive ones are static colliders at their matrix, an active one moves with its
//! body until the level's sleep object puts it back to inactive, and any contact wakes an inactive one again
//! (`PartBodies`).

use crate::carsim::surface::Surface;
use crate::props::{Sleep, SleepAction};
use crate::vehicle::World;
use glam::{Mat4, Vec3};
use mc3_assets::bnd::{Bound, Shape};
use rapier3d::prelude::*;

/// The record ring's size (0x6B9EE0..0x6BAAE0, 0x60 each; FUN_00228E00 wraps DAT_00615850 past 0x1F).
pub const RECORDS: usize = 32;
/// Instances per part model: every slot of every car, since a record whose ring place was given out again is still
/// drawn by its old owner too. The city density files' pools hold at most 51 cars, the races at most 206 controlled
/// ambients (`numControlledAmbients`, the frenzy races).
pub const COPIES: usize = 4 * (51 + 206);
/// The level's grid cells (+0xD8, 50 m from FUN_002C25C4's FUN_004E1188(50, …)): an object is listed in the one cell
/// its bound centre is in (FUN_004E07F8).
const CELL: f32 = 50.0;
/// How far a query reaches past its sphere: the margin +0xE0, the largest bound radius seen up to half a cell
/// (FUN_004E3610). Only the sign matters here: see `found`.
const REACH: f32 = 25.0;
/// The chunk models by `m_chunks_<i>_mdlidx` (DAT_00615840[0..3], loaded from `agro_chunk0`, `1`, `2`, `2`).
pub const MODELS: [usize; 4] = [0, 1, 2, 2];
/// The archetype's density: DAT_00619EE0, 0.15 from the physics world's set-up FUN_002C25C4 (0x2C2654), × 1000 in
/// FUN_003A7D08.
pub const DENSITY: f32 = 0.15;
/// The archetype's gravity factor +0x3C: DAT_00619EE4, 2 from FUN_002C25C4 (0x2C2658), copied by the phys
/// archetype's constructor FUN_004D8F48.
pub const GRAVITY: f32 = 2.0;

/// A record (0x60 bytes at 0x6B9EE0 + 0x60·k).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartRecord {
    /// +0x40: the car (its body slot) it was last given to.
    pub owner: Option<usize>,
    /// +0x4C: the chunk index in the owner's `.mcambientwindow`.
    pub chunk: usize,
    /// +0x52: thrown off (FUN_00228B90).
    pub detached: bool,
    /// +0x10..+0x3C: the instance matrix (the chunk's local matrix while attached, the world one once thrown).
    pub matrix: Mat4,
}

impl Default for PartRecord {
    fn default() -> PartRecord {
        PartRecord { owner: None, chunk: 0, detached: false, matrix: Mat4::IDENTITY }
    }
}

/// What the level does with a record, for `PartBodies`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartEvent {
    /// The matrix written, then level vt+0x54 (FUN_004E6C88: an active object (state 1 / 5) goes inactive through
    /// vt+0xEC): a static collider at `matrix`.
    Place { record: usize, matrix: Mat4 },
    /// Level vt+0x54 alone: an active record goes inactive where it is.
    Deactivate { record: usize },
    /// FUN_00228B90: activated (level vt+0xD0 FUN_004E71B0) at the record's world matrix, then given the car's
    /// velocity there (FUN_0057C108) and its spin (FUN_0057C1D8). `slot` is the car.
    Detach { record: usize, slot: usize },
    /// FUN_00223DA0's level vt+0x54 for a car leaving the world: from the traffic's update, after the world step, so
    /// an active record is freed at once.
    Release { record: usize },
    /// FUN_00223DA0 after its parts: the car `slot` leaves, its vehicle (FUN_00229FC8) back to the pool first.
    Left { slot: usize },
}

/// The ring of records and the level work they ask for.
#[derive(Clone, Debug)]
pub struct PartRing {
    pub records: [PartRecord; RECORDS],
    /// DAT_00615850: the next record FUN_00228E00 takes.
    next: usize,
    events: Vec<PartEvent>,
}

impl Default for PartRing {
    fn default() -> PartRing {
        PartRing { records: [PartRecord::default(); RECORDS], next: 0, events: Vec::new() }
    }
}

impl PartRing {
    /// FUN_00228E00: for each of the car's `chunks` (local matrices, `m_numChunks` of them), its old record (if
    /// any) is deactivated (level vt+0x54) and the next ring record becomes the slot's: owner the car, chunk i,
    /// attached, matrix the chunk's local one, deactivated. The record's previous owner keeps its index (the game
    /// does not clear it), so two cars may draw one record.
    pub fn attach(&mut self, slot: usize, slots: &mut [Option<u8>; 4], chunks: &[Mat4]) {
        for (i, local) in chunks.iter().enumerate().take(4) {
            if let Some(old) = slots[i] {
                self.events.push(PartEvent::Deactivate { record: old as usize });
            }
            let k = self.next;
            self.records[k] = PartRecord { owner: Some(slot), chunk: i, detached: false, matrix: *local };
            self.events.push(PartEvent::Place { record: k, matrix: *local });
            slots[i] = Some(k as u8);
            self.next = if k + 1 > 0x1F { 0 } else { k + 1 };
        }
    }

    /// FUN_00228B90(car, record): unless already thrown, the record's matrix becomes its chunk's local matrix ×
    /// `car` (the car matrix +0x40, FUN_0023E2B8), it is flagged detached and activated. The chunk's local matrix is
    /// the one in the record's owner's chunk list (`local`). Returns whether it came off.
    pub fn detach(&mut self, record: usize, slot: usize, local: Mat4, car: Mat4) -> bool {
        let r = &mut self.records[record];
        if r.detached {
            return false;
        }
        r.matrix = car * local;
        r.detached = true;
        self.events.push(PartEvent::Detach { record, slot });
        true
    }

    /// FUN_00223DA0's loop (car `slot` leaving the world): each slot's record is deactivated (level vt+0x54) and the
    /// slot cleared, then the car's vehicle goes back to the pool (`Left`). The records keep their matrices and flags.
    pub fn release(&mut self, slot: usize, slots: &mut [Option<u8>; 4]) {
        for s in slots.iter_mut() {
            if let Some(k) = s.take() {
                self.events.push(PartEvent::Release { record: k as usize });
            }
        }
        self.events.push(PartEvent::Left { slot });
    }

    /// The level work the traffic's update asked for (`Release`, `Left`), taken out of the queue in order; the contact
    /// callback's (`Place`, `Deactivate`, `Detach`) stay for `take_events`.
    pub fn take_outside(&mut self) -> Vec<PartEvent> {
        let (out, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.events).into_iter().partition(|e| matches!(e, PartEvent::Release { .. } | PartEvent::Left { .. }));
        self.events = keep;
        out
    }

    /// The level work since the last call.
    pub fn take_events(&mut self) -> Vec<PartEvent> {
        std::mem::take(&mut self.events)
    }

    /// A body's pose written back into its record (the phInst matrix the level's integration moves).
    pub fn set_matrix(&mut self, record: usize, matrix: Mat4) {
        if let Some(r) = self.records.get_mut(record) {
            r.matrix = matrix;
        }
    }
}

/// A chunk's local matrix (FUN_00221248: FUN_00240040's rows of `_rot`, translation `_pos`).
pub fn chunk_matrix(pos: Vec3, rot: Vec3) -> Mat4 {
    let r = crate::camfx::euler_rows(rot);
    Mat4::from_cols(r[0].extend(0.0), r[1].extend(0.0), r[2].extend(0.0), pos.extend(1.0))
}

/// FUN_003A7D08 for a closed polygon set about `centre`: the mass (the volume Σ area · distance / 3 × density ·
/// 1000) and the diagonal of the inertia (|Σ| of each polygon's triangles' tetrahedra from `centre`; the triangles
/// are (0, 1, 2) and, for a quad, (0, 2, 3), FUN_003A64D8). The archetype is made with the diagonalisation off
/// (FUN_004DA3B0's argument 0), so the products of inertia are dropped.
pub fn polygon_mass(vertices: &[Vec3], polygons: &[&[u32]], centre: Vec3, density: f32) -> (f32, Vec3) {
    let rho = density * 1000.0;
    let (mut volume, mut second) = (0.0f32, Vec3::ZERO);
    for p in polygons {
        let tris: &[[usize; 3]] = if p.len() == 4 { &[[0, 1, 2], [0, 2, 3]] } else { &[[0, 1, 2]] };
        for t in tris {
            let [a, b, c] = t.map(|i| vertices[p[i] as usize] - centre);
            let v = a.dot(b.cross(c)) / 6.0;
            volume += v;
            // ∫ x² over the tetrahedron (0, a, b, c): v / 10 · (Σ x_i² + Σ_{i<j} x_i x_j).
            let sq = |x: Vec3, y: Vec3, z: Vec3| x * x + y * y + z * z + x * y + y * z + z * x;
            second += sq(a, b, c) * (v / 10.0);
        }
    }
    let m = volume.abs() * rho;
    let s = second * rho;
    (m, Vec3::new((s.y + s.z).abs(), (s.x + s.z).abs(), (s.x + s.y).abs()))
}

/// The level grid's cell of a bound centre (FUN_004E07F8: ⌊x / 50⌋, ⌊z / 50⌋, from the grid's corner, itself a multiple
/// of 50).
fn cell(at: Vec3) -> (i32, i32) {
    ((at.x / CELL).floor() as i32, (at.z / CELL).floor() as i32)
}

/// Whether a mover that touches an object at `at` finds it when the grid lists it in cell `c`: the query takes the
/// cells from its centre − (radius + margin) to + (radius + margin) (FUN_004E8E58). A record is listed elsewhere than it
/// lies only while attached, when it lies within a few metres of the world's origin, so any reach from that far up to
/// a cell gives the same four cells.
fn found(c: (i32, i32), at: Vec3) -> bool {
    let (lo, hi) = (cell(at - Vec3::splat(REACH)), cell(at + Vec3::splat(REACH)));
    (lo.0..=hi.0).contains(&c.0) && (lo.1..=hi.1).contains(&c.1)
}

/// The shared archetype (FUN_004DA038 with agro_chunk0's bound): its mass, inertia, centre and colliders.
pub struct Archetype {
    pub mass: f32,
    pub inertia: Vec3,
    pub cg: Vec3,
    bound: Bound,
}

impl Archetype {
    /// From `fx/agro_chunk0/bound/bound.bnd` (a `geometry` bound; the mass about its `cg`, which for the box is its
    /// centre, as is the bound's +0x2C FUN_003A7D08 is given).
    pub fn new(bound: Bound) -> Option<Archetype> {
        let Shape::Geometry { vertices, polygons } = &bound.shape else { return None };
        let cg = bound.cg.unwrap_or(bound.centroid);
        let polys: Vec<&[u32]> = polygons.iter().map(|p| p.vertices.as_slice()).collect();
        let (mass, inertia) = polygon_mass(vertices, &polys, cg, DENSITY);
        Some(Archetype { mass, inertia, cg, bound })
    }
}

/// The 32 records as Rapier bodies: fixed (an inactive level object, the props' inactive groups) at the record's
/// matrix, dynamic from a detach until the sleep object deactivates it.
pub struct PartBodies {
    arch: Archetype,
    handles: Vec<RigidBodyHandle>,
    sleep: Vec<Option<Sleep>>,
    held: Vec<Option<Pose>>,
    /// The grid cell each inactive record is listed in. FUN_00228E00 writes a new matrix without the level's vt+0x90,
    /// so a record given out again while it lay inactive keeps the cell it lay in and no query finds it.
    cells: Vec<(i32, i32)>,
    /// The archetype's bound as a blast's sphere meets it (a polygon bound, FUN_004A07C0).
    blast_parts: Vec<(Mat4, crate::explosion::Part)>,
    /// The blasts' force and torque on each record for this step (`blast`), taken back after it (`unblast`).
    blasted: Vec<(RigidBodyHandle, Vec3, Vec3)>,
    /// The blasts' force and torque on frozen bodies: FUN_004DDE20 adds them to the accumulators, which only the next
    /// sleep test reads (FUN_0057C060: it wakes the body with them or, quiet, clears them, FUN_00578BB0).
    frozen_push: std::collections::HashMap<usize, (Vec3, Vec3)>,
    /// The level the props share (`props::Records`, GU-118) and each record's active record there: a thrown or woken
    /// record takes one (vt+0x104 FUN_004E6DD8 with +0x12 clear) from the free list the props use.
    level: Option<crate::props::Level>,
    records: Vec<Option<u32>>,
}

fn pose_of(m: Mat4) -> Pose {
    let (_, r, t) = m.to_scale_rotation_translation();
    Pose::from_parts(t, r)
}

impl PartBodies {
    /// FUN_0022D070's records: each added inactive at the identity (FUN_00228A78).
    pub fn new(world: &mut World, arch: Archetype) -> PartBodies {
        // The bound's inline `mtl default` names the material manager's slot 0, which exists already, so its own
        // values (0.5 / 0.1) are dropped (FUN_003A9748 returns a known name's material, FUN_003A9600).
        let Surface { friction, elasticity, .. } = Surface::default_surface();
        let mut handles = Vec::new();
        for _ in 0..RECORDS {
            let body = RigidBodyBuilder::fixed()
                .can_sleep(false)
                .gravity_scale(GRAVITY)
                .additional_mass_properties(MassProperties::new(arch.cg, arch.mass, arch.inertia));
            let h = world.physics.insert_body(body);
            for c in crate::traffic_body::colliders(&arch.bound) {
                let c = c
                    .density(0.0)
                    .friction(friction)
                    .restitution(elasticity)
                    .friction_combine_rule(CoefficientCombineRule::Multiply)
                    .restitution_combine_rule(CoefficientCombineRule::Multiply)
                    .collision_groups(crate::props::inactive_groups());
                world.physics.insert_collider(c, Some(h));
            }
            handles.push(h);
        }
        let blast_parts = crate::traffic_body::blast_parts(&arch.bound);
        // The reset calls the level's vt+0x90 after the identity matrix, so the grid lists them there.
        let cells = vec![cell(arch.cg); RECORDS];
        PartBodies { arch, handles, sleep: vec![None; RECORDS], held: vec![None; RECORDS], cells, blast_parts, blasted: Vec::new(), frozen_push: Default::default(), level: None, records: vec![None; RECORDS] }
    }

    /// The level the props share, for the records' active records.
    pub fn set_level(&mut self, level: crate::props::Level) {
        self.level = Some(level);
    }

    /// The records out of the world (the traffic unloads).
    pub fn remove_all(&mut self, world: &mut World) {
        for h in self.handles.drain(..) {
            world.physics.remove_body(h);
        }
        self.sleep.fill(None);
        self.held.fill(None);
    }

    /// Deactivate (level vt+0x54 → vt+0xEC FUN_004E6CE0): a fixed body where it is, listed in that place's cell
    /// (FUN_004E2E20). Its active record is freed at once outside the step, else at the step's end (+0x13, `ended`).
    fn deactivate(&mut self, world: &mut World, k: usize) {
        if let (Some(level), Some(r)) = (&self.level, self.records[k]) {
            let mut level = level.lock().unwrap();
            level.deactivate(r);
            if !level.stepping() {
                self.records[k] = None;
            }
        }
        self.fix(world, k);
    }

    /// The body inactive: fixed where it is and listed there.
    fn fix(&mut self, world: &mut World, k: usize) {
        self.sleep[k] = None;
        self.held[k] = None;
        self.cells[k] = cell(self.centre(world, k));
        if let Some(b) = world.physics.bodies.get_mut(self.handles[k]) {
            b.set_gravity_scale(GRAVITY, false);
            b.set_body_type(RigidBodyType::Fixed, true);
            b.set_linvel(Vec3::ZERO, false);
            b.set_angvel(Vec3::ZERO, false);
        }
        crate::props::set_groups(world, self.handles[k], crate::props::inactive_groups());
        self.list(world, k);
    }

    /// The record's bound centre in the world.
    fn centre(&self, world: &World, k: usize) -> Vec3 {
        world.physics.bodies.get(self.handles[k]).map_or(Vec3::ZERO, |b| b.position().transform_point(self.arch.cg))
    }

    /// Lets an inactive record be hit only where the level's grid finds it.
    fn list(&self, world: &mut World, k: usize) {
        let on = self.sleep[k].is_some() || found(self.cells[k], self.centre(world, k));
        let colliders: Vec<ColliderHandle> = world.physics.bodies.get(self.handles[k]).map(|b| b.colliders().to_vec()).unwrap_or_default();
        for c in colliders {
            if let Some(c) = world.physics.colliders.get_mut(c)
                && c.is_enabled() != on
            {
                c.set_enabled(on);
            }
        }
    }

    /// Activated (level vt+0x104 FUN_004E6DD8): a dynamic body with a fresh sleep object, at rest, and an active
    /// record (list B within the step). Returns false for a record still active in the level (deactivated earlier in
    /// this step, +0x13): vt+0xD0 FUN_004E71B0 does nothing for a state-1 object and the step's end frees it.
    fn wake(&mut self, world: &mut World, k: usize) -> bool {
        if let Some(level) = &self.level {
            let mut level = level.lock().unwrap();
            if self.records[k].is_some_and(|r| level.is_deferred(r)) {
                return false;
            }
            if self.records[k].is_none() {
                let stepping = level.stepping();
                self.records[k] = Some(level.enter(stepping));
            }
        }
        let h = self.handles[k];
        if let Some(b) = world.physics.bodies.get_mut(h) {
            b.set_body_type(RigidBodyType::Dynamic, true);
            self.sleep[k] = Some(Sleep::new(Sleep::pose(b)));
        }
        self.held[k] = None;
        crate::props::set_groups(world, h, crate::props::awake_groups());
        self.list(world, k);
        true
    }

    /// The step's end (`Props::settle_with`): records `offs` freed, a body its sleep object deactivated in the step
    /// (kept active until now) fixed where it froze.
    pub fn ended(&mut self, world: &mut World, offs: &[u32]) {
        for &r in offs {
            let Some(k) = self.records.iter().position(|&x| x == Some(r)) else { continue };
            self.records[k] = None;
            if self.sleep[k].is_some() {
                self.fix(world, k);
            }
        }
    }

    /// FUN_00223DA0's frees from the traffic's update (`PartEvent::Release`), before the next step.
    pub fn release(&mut self, world: &mut World, record: usize) {
        if self.handles.len() >= RECORDS && self.sleep[record].is_some() {
            self.deactivate(world, record);
        }
    }

    /// After a step: every inactive record in contact with a moving body is activated, and the caller solves the step
    /// again. The pair handler FUN_004EACC0 asks each inactive side (FUN_004EB558) its vt+0x60, and a plain phInst's
    /// (vtable 0x6344D8, FUN_004DF310) always returns the object: there is no threshold, unlike a prop's or a car's
    /// FUN_004DF4A8 / FUN_004DF520.
    pub fn activate(&mut self, world: &mut World) -> bool {
        if self.handles.len() < RECORDS {
            return false;
        }
        let hit: Vec<usize> = (0..RECORDS).filter(|&k| self.sleep[k].is_none() && self.touched(world, k)).collect();
        let mut any = false;
        for &k in &hit {
            any |= self.wake(world, k);
        }
        any
    }

    /// Whether a dynamic body is in contact with record `k`.
    fn touched(&self, world: &World, k: usize) -> bool {
        let Some(body) = world.physics.bodies.get(self.handles[k]) else { return false };
        body.colliders().iter().any(|&h| {
            world.physics.narrow_phase.contact_pairs_with(h).any(|pair| {
                let other = if pair.collider1 == h { pair.collider2 } else { pair.collider1 };
                let parent = world.physics.colliders.get(other).and_then(|c| c.parent()).and_then(|b| world.physics.bodies.get(b));
                pair.has_any_active_contact() && parent.is_some_and(|b| b.is_dynamic())
            })
        })
    }

    /// The ring's level work. `velocity(slot, point)` gives a detaching car's velocity at the point and its spin:
    /// a car with a vehicle (+0x148) its body's (vt+0x40 at +0xA0, and +0xEC), else the graph velocity FUN_0022AAE0
    /// and no spin.
    ///
    /// The events come from the contact callback, inside the bracket from the sleep update (level vt+0x40) to the end
    /// of the integration (vt+0x44 FUN_004E7218), where a deactivation waits for the end (+0x13). So a record given
    /// out again while it still flies ends the step with its body's pose for its matrix, not the chunk's.
    pub fn apply(&mut self, world: &mut World, ring: &mut PartRing, events: &[PartEvent], velocity: &dyn Fn(&World, usize, Vec3) -> (Vec3, Vec3)) {
        if self.handles.len() < RECORDS {
            return;
        }
        for e in events {
            match *e {
                PartEvent::Place { record, matrix } => {
                    let (active, frozen) = (self.sleep[record].is_some(), self.held[record].is_some());
                    if active && !frozen {
                        self.deactivate(world, record);
                        if let Some(b) = world.physics.bodies.get(self.handles[record]) {
                            ring.set_matrix(record, Mat4::from_rotation_translation(*b.rotation(), b.translation()));
                        }
                        continue;
                    }
                    if let Some(b) = world.physics.bodies.get_mut(self.handles[record]) {
                        b.set_position(pose_of(matrix), true);
                    }
                    if active {
                        self.deactivate(world, record);
                    }
                    self.list(world, record);
                }
                PartEvent::Deactivate { record } | PartEvent::Release { record } => {
                    if self.sleep[record].is_some() {
                        self.deactivate(world, record);
                    }
                }
                PartEvent::Left { .. } => {}
                PartEvent::Detach { record, slot } => {
                    let m = ring.records[record].matrix;
                    let (v, w) = velocity(world, slot, m.w_axis.truncate());
                    if self.records[record].is_some_and(|r| self.level.as_ref().is_some_and(|l| l.lock().unwrap().is_deferred(r))) {
                        continue;
                    }
                    if let Some(b) = world.physics.bodies.get_mut(self.handles[record]) {
                        b.set_position(pose_of(m), true);
                    }
                    self.wake(world, record);
                    if let Some(b) = world.physics.bodies.get_mut(self.handles[record]) {
                        b.set_linvel(v, true);
                        b.set_angvel(w, true);
                    }
                }
            }
        }
    }

    /// Before a step: each active record's sleep object (FUN_004F27F0), as the props' (`Props::pre_step`, no
    /// damping: the archetype is kind 1).
    pub fn pre_step(&mut self, world: &mut World) {
        let dt = world.physics.integration_parameters.dt;
        let g = world.physics.gravity;
        let mass = self.arch.mass.max(1e-6);
        let pushed = std::mem::take(&mut self.frozen_push);
        for k in 0..RECORDS {
            let Some(sleep) = &mut self.sleep[k] else { continue };
            let Some(body) = world.physics.bodies.get(self.handles[k]) else { continue };
            let (j, mut jw) = crate::props::contact_impulse(world, body, body.center_of_mass());
            let (f, t) = pushed.get(&k).copied().filter(|_| sleep.state == 0).unwrap_or_default();
            jw += t * dt;
            let (v, w, dv) = if sleep.state == 0 { (Vec3::ZERO, Vec3::ZERO, (j + f * dt) / mass) } else { (body.linvel(), body.angvel(), (g * GRAVITY * mass * dt + j) / mass) };
            let action = sleep.update(v, w, dv, j / mass, Vec3::ZERO, Sleep::pose(body));
            let (r, pose) = (*body.rotation(), *body.position());
            let h = self.handles[k];
            match action {
                SleepAction::None => {}
                SleepAction::Freeze => {
                    if let Some(b) = world.physics.bodies.get_mut(h) {
                        b.set_linvel(Vec3::ZERO, false);
                        b.set_angvel(Vec3::ZERO, false);
                        b.set_gravity_scale(0.0, false);
                    }
                    self.held[k] = Some(pose);
                    crate::props::set_groups(world, h, crate::props::frozen_groups(false));
                }
                SleepAction::Wake => {
                    let inertia = self.arch.inertia.max(Vec3::splat(1e-6));
                    if let Some(b) = world.physics.bodies.get_mut(h) {
                        b.set_gravity_scale(GRAVITY, false);
                        b.set_linvel(dv, true);
                        b.set_angvel(r * ((r.inverse() * jw) / inertia), true);
                    }
                    self.held[k] = None;
                    crate::props::set_groups(world, h, crate::props::awake_groups());
                }
                // FUN_004E9820's sleep pass runs after vt+0x40 set +9: deferred (+0x13), the record stays active and
                // frozen until the step's end (`ended`).
                SleepAction::Deactivate => match (&self.level, self.records[k]) {
                    (Some(level), Some(r)) => level.lock().unwrap().defer(r),
                    _ => self.fix(world, k),
                },
            }
        }
    }

    /// The blasts against the records, before the step (F-17, damage.md "The other pair tests"): every awake active
    /// record takes −F at each of its force contacts (FUN_004A07C0 on the bound's polygons) for this step
    /// (FUN_004DDE20), taken back by [`Self::unblast`] after it. An inactive record is activated by any pair, as by a
    /// contact (`activate`), and takes it too. A frozen record (sleep state 0) takes no force, as a frozen prop
    /// (GU-160).
    pub fn blast(&mut self, world: &mut World, blasts: &crate::explosion::Explosions) {
        self.blasted.clear();
        if blasts.live_blasts().next().is_none() || self.handles.len() < RECORDS {
            return;
        }
        for k in 0..RECORDS {
            if self.sleep[k].is_none() && !found(self.cells[k], self.centre(world, k)) {
                continue;
            }
            let Some(body) = world.physics.bodies.get(self.handles[k]) else { continue };
            let pose = Mat4::from_rotation_translation(*body.rotation(), body.translation());
            let com = body.center_of_mass();
            let (mut force, mut torque, mut hit) = (Vec3::ZERO, Vec3::ZERO, false);
            for blast in blasts.live_blasts() {
                for (at, f) in self.blast_parts.iter().flat_map(|(m, p)| p.forces(blast, pose * *m)) {
                    force -= f;
                    torque += (at - com).cross(-f);
                    hit = true;
                }
            }
            if hit && self.sleep[k].is_none() {
                self.wake(world, k);
            }
            let Some(body) = world.physics.bodies.get_mut(self.handles[k]) else { continue };
            if force != Vec3::ZERO && self.held[k].is_some() {
                self.frozen_push.insert(k, (force, torque));
            } else if force != Vec3::ZERO {
                body.add_force(force, true);
                body.add_torque(torque, true);
                self.blasted.push((self.handles[k], force, torque));
            }
        }
    }

    /// After the step(s): the blasts' forces of [`Self::blast`] taken off the bodies again.
    pub fn unblast(&mut self, world: &mut World) {
        for (h, f, t) in self.blasted.drain(..) {
            if let Some(body) = world.physics.bodies.get_mut(h) {
                body.add_force(-f, false);
                body.add_torque(-t, false);
            }
        }
    }

    /// After the step(s): frozen records back at their poses (as `Props::hold`).
    pub fn hold(&self, world: &mut World) {
        for (k, pose) in self.held.iter().enumerate() {
            let Some(pose) = pose else { continue };
            if let Some(b) = world.physics.bodies.get_mut(self.handles[k]) {
                b.set_position(*pose, false);
                b.set_linvel(Vec3::ZERO, false);
                b.set_angvel(Vec3::ZERO, false);
            }
        }
    }

    /// The active records' matrices, for the ring.
    pub fn matrices(&self, world: &World) -> Vec<(usize, Mat4)> {
        (0..RECORDS)
            .filter(|&k| self.sleep[k].is_some())
            .filter_map(|k| world.physics.bodies.get(self.handles[k]).map(|b| (k, Mat4::from_rotation_translation(*b.rotation(), b.translation()))))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_bound() -> (Vec<Vec3>, Vec<Vec<u32>>) {
        // fx/agro_chunk0/bound/bound.bnd.
        let v = vec![
            Vec3::new(-0.115448, -0.318431, 0.745857),
            Vec3::new(0.238802, -0.318431, 0.745857),
            Vec3::new(-0.115448, 0.249721, 0.745857),
            Vec3::new(0.238802, 0.249721, 0.745857),
            Vec3::new(-0.115448, 0.249721, -0.745857),
            Vec3::new(0.238802, 0.249721, -0.745857),
            Vec3::new(-0.115448, -0.318431, -0.745857),
            Vec3::new(0.238802, -0.318431, -0.745857),
        ];
        let p = vec![vec![0, 1, 3, 2], vec![3, 5, 4, 2], vec![5, 7, 6, 4], vec![7, 1, 0, 6], vec![7, 5, 3, 1], vec![0, 2, 4, 6]];
        (v, p)
    }

    #[test]
    fn chunk_archetype_is_the_box_at_density_150() {
        let (v, p) = box_bound();
        let polys: Vec<&[u32]> = p.iter().map(|p| p.as_slice()).collect();
        let c = Vec3::new(0.061677, -0.034355, 0.0);
        let (m, i) = polygon_mass(&v, &polys, c, DENSITY);
        let (x, y, z) = (0.35425f32, 0.568152f32, 1.491714f32);
        let mass = x * y * z * 150.0;
        assert!((m - mass).abs() < 0.01, "{m} vs {mass}");
        assert!((m - 45.03).abs() < 0.02, "{m}");
        let want = Vec3::new(y * y + z * z, x * x + z * z, x * x + y * y) * (mass / 12.0);
        assert!((i - want).abs().max_element() < 1e-3, "{i} vs {want}");
    }

    fn archetype() -> Archetype {
        let (v, p) = box_bound();
        let polygons = p.into_iter().map(|v| mc3_assets::bnd::Polygon { vertices: v, material: 0, edges: Vec::new() }).collect();
        Archetype::new(Bound { shape: Shape::Geometry { vertices: v, polygons }, centroid: Vec3::ZERO, cg: Some(Vec3::new(0.061677, -0.034355, 0.0)), materials: Vec::new() }).unwrap()
    }

    const STILL: &dyn Fn(&World, usize, Vec3) -> (Vec3, Vec3) = &|_, _, _| (Vec3::ZERO, Vec3::ZERO);

    /// A ball of 100 kg moving at `v`.
    fn ball(world: &mut World, at: Vec3, v: Vec3) -> RigidBodyHandle {
        let h = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(at).linvel(v).gravity_scale(0.0).can_sleep(false));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(100.0), Some(h));
        h
    }

    /// The records take their active records from the props' level: thrown in the step (list B), then released by
    /// the traffic's update (freed at once); a deactivation in the step waits for its end.
    #[test]
    fn the_records_take_active_records_from_the_shared_level() {
        let mut world = World::flat();
        let mut parts = PartBodies::new(&mut world, archetype());
        let level = crate::props::new_level();
        parts.set_level(level.clone());
        let mut ring = PartRing::default();
        let mut slots = [None; 4];
        ring.attach(0, &mut slots, &[Mat4::IDENTITY, Mat4::IDENTITY]);
        ring.detach(0, 0, Mat4::IDENTITY, Mat4::from_translation(Vec3::new(5.0, 2.0, 0.0)));
        level.lock().unwrap().start_step();
        let events = ring.take_events();
        parts.apply(&mut world, &mut ring, &events, STILL);
        assert_eq!(parts.records[0], Some(0));
        // Given out again in the same step (FUN_00228E00's vt+0x54): deferred, so still listed until the step's end,
        // and a throw before then does nothing (vt+0xD0 on a state-1 object).
        ring.attach(0, &mut slots, &[Mat4::IDENTITY]);
        let events = ring.take_events();
        parts.apply(&mut world, &mut ring, &events, STILL);
        assert!(level.lock().unwrap().is_deferred(0));
        parts.apply(&mut world, &mut ring, &[PartEvent::Detach { record: 0, slot: 0 }], STILL);
        assert!(parts.sleep[0].is_none());
        // Thrown in this step it is in list B: the step's end moves it to list A with +0x13 still set, and the next
        // step's end frees it.
        let end = |level: &crate::props::Level| {
            let mut offs = Vec::new();
            level.lock().unwrap().step_end(|r, e| {
                if e == crate::props::StepEnd::Off {
                    offs.push(r)
                }
            });
            offs
        };
        assert!(end(&level).is_empty());
        level.lock().unwrap().start_step();
        let offs = end(&level);
        parts.ended(&mut world, &offs);
        assert_eq!((offs.as_slice(), parts.records[0]), (&[0][..], None));
        // Thrown again outside the step, then the car leaves: freed at once, back on top of the free list.
        parts.apply(&mut world, &mut ring, &[PartEvent::Detach { record: 1, slot: 0 }], STILL);
        let r = parts.records[1].unwrap();
        ring.release(0, &mut slots);
        for e in ring.take_outside() {
            if let PartEvent::Release { record } = e {
                parts.release(&mut world, record);
            }
        }
        assert_eq!(parts.records[1], None);
        assert_eq!(level.lock().unwrap().enter(false), r);
    }

    /// A part at rest is a fixed collider until anything touches it; the first contact, however light, wakes it.
    #[test]
    fn any_contact_wakes_a_resting_record() {
        let mut world = World::flat();
        let mut bodies = PartBodies::new(&mut world, archetype());
        let mut ring = PartRing::default();
        let mut slots = [None; 4];
        let at = Mat4::from_translation(Vec3::new(120.0, 3.0, 80.0));
        ring.attach(0, &mut slots, &[Mat4::IDENTITY]);
        assert!(ring.detach(0, 0, Mat4::IDENTITY, at));
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        bodies.deactivate(&mut world, 0);
        assert_eq!(bodies.cells[0], (2, 1));
        world.physics.step();
        assert!(!bodies.activate(&mut world), "nothing touches it");
        ball(&mut world, Vec3::new(120.06, 3.75, 80.0), Vec3::new(0.0, -0.5, 0.0));
        let woken = (0..30).any(|_| {
            world.physics.step();
            bodies.activate(&mut world)
        });
        assert!(woken && bodies.sleep[0].is_some() && world.physics.bodies[bodies.handles[0]].is_dynamic());
        assert!(bodies.sleep[1..].iter().all(Option::is_none));
    }

    /// The matrix written without the level's vt+0x90 (FUN_00228E00): a record that lay far off is not found at its new
    /// place, one that lay near the origin, or was still active and frozen, is.
    #[test]
    fn a_record_given_again_keeps_its_grid_cell() {
        let mut world = World::flat();
        let mut bodies = PartBodies::new(&mut world, archetype());
        let enabled = |world: &World, bodies: &PartBodies, k: usize| world.physics.colliders[world.physics.bodies[bodies.handles[k]].colliders()[0]].is_enabled();
        let mut ring = PartRing::default();
        let mut slots = [None; 4];
        let local = Mat4::from_translation(Vec3::new(0.0, 1.0, -2.0));
        ring.attach(0, &mut slots, &[local, local, local]);
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        assert!(enabled(&world, &bodies, 0), "the reset listed it at the origin");
        for (k, x) in [(0, 300.0), (1, 20.0), (2, 300.0)] {
            assert!(ring.detach(k, 0, local, Mat4::from_translation(Vec3::new(x, 0.0, 0.0))));
        }
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        bodies.deactivate(&mut world, 0);
        bodies.deactivate(&mut world, 1);
        bodies.held[2] = Some(*world.physics.bodies[bodies.handles[2]].position());
        ring.next = 0;
        ring.attach(1, &mut [None; 4], &[local, local, local]);
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        assert_eq!([0, 1, 2].map(|k| enabled(&world, &bodies, k)), [false, true, true]);
        assert_eq!(bodies.cells[..3], [(6, -1), (0, -1), (0, -1)]);
        assert!(ring.records[..3].iter().all(|r| r.matrix == local));
        // Thrown, it collides again.
        assert!(ring.detach(0, 1, local, Mat4::IDENTITY));
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        assert!(enabled(&world, &bodies, 0));
    }

    /// A record given out again while it flies keeps its body's pose: the deactivation waits for the step's end.
    #[test]
    fn a_flying_record_given_again_keeps_its_pose() {
        let mut world = World::flat();
        let mut bodies = PartBodies::new(&mut world, archetype());
        let mut ring = PartRing::default();
        let mut slots = [None; 4];
        let at = Mat4::from_translation(Vec3::new(70.0, 5.0, 0.0));
        ring.attach(0, &mut slots, &[Mat4::IDENTITY]);
        ring.detach(0, 0, Mat4::IDENTITY, at);
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        ring.next = 0;
        ring.attach(1, &mut [None; 4], &[Mat4::IDENTITY]);
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        assert!(bodies.sleep[0].is_none() && !ring.records[0].detached);
        assert!((ring.records[0].matrix.w_axis - at.w_axis).length() < 1e-5);
        assert_eq!((ring.records[0].owner, bodies.cells[0]), (Some(1), (1, 0)));
    }

    /// A thrown record next to a blast takes −F at its polygons' contacts for the step and gives it back after; an
    /// inactive one in reach wakes, one out of reach does not.
    #[test]
    fn blast_pushes_and_wakes_records() {
        let mut world = World::flat();
        let mut bodies = PartBodies::new(&mut world, archetype());
        let mut ring = PartRing::default();
        let mut slots = [None; 4];
        let at = Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0));
        ring.attach(0, &mut slots, &[Mat4::IDENTITY, Mat4::IDENTITY]);
        assert!(ring.detach(0, 0, Mat4::IDENTITY, at));
        let events = ring.take_events();
        bodies.apply(&mut world, &mut ring, &events, STILL);
        // Record 2 rests far off.
        world.physics.bodies.get_mut(bodies.handles[2]).unwrap().set_position(Pose::from_parts(Vec3::new(200.0, 2.0, 0.0), Rotation::IDENTITY), true);
        bodies.deactivate(&mut world, 2);
        let mut blasts = crate::explosion::Explosions::default();
        let mut b = crate::explosion::Blast::new(1.0e6, -1.0, -1.0, -1.0, -1.0, Vec3::new(3.0, 2.0, 0.0), true);
        b.radius = 20.0;
        blasts.start_blast(b);
        bodies.blast(&mut world, &blasts);
        let expected: Vec3 = bodies.blast_parts.iter().flat_map(|(m, part)| part.forces(&b, at * *m)).map(|(_, f)| -f).sum();
        let f = world.physics.bodies[bodies.handles[0]].user_force();
        assert!(1.0 < expected.length() && expected.x < 0.0 && (f - expected).length() < expected.length() * 1e-4, "{f:?} {expected:?}");
        assert!(bodies.sleep[1].is_some() && world.physics.bodies[bodies.handles[1]].user_force() != Vec3::ZERO);
        assert!(bodies.sleep[2].is_none());
        assert_eq!(bodies.blasted.len(), RECORDS - 1);
        bodies.unblast(&mut world);
        assert!(world.physics.bodies[bodies.handles[0]].user_force().length() < 1e-2 * expected.length());
    }

    #[test]
    fn attach_takes_ring_records_and_wraps() {
        let mut ring = PartRing { next: 30, ..Default::default() };
        let mut slots = [None; 4];
        let chunks = [Mat4::from_translation(Vec3::X), Mat4::from_translation(Vec3::Y), Mat4::from_translation(Vec3::Z)];
        ring.attach(7, &mut slots, &chunks);
        assert_eq!(slots, [Some(30), Some(31), Some(0), None]);
        assert_eq!(ring.next, 1);
        assert_eq!(ring.records[0], PartRecord { owner: Some(7), chunk: 2, detached: false, matrix: chunks[2] });
        let e = ring.take_events();
        assert_eq!(e.len(), 3);
        assert!(matches!(e[0], PartEvent::Place { record: 30, .. }));
        // Again: the old records are deactivated first, fresh ones taken.
        ring.attach(7, &mut slots, &chunks);
        assert_eq!(slots, [Some(1), Some(2), Some(3), None]);
        assert_eq!(ring.take_events()[0], PartEvent::Deactivate { record: 30 });
    }

    #[test]
    fn detach_once_then_release() {
        let mut ring = PartRing::default();
        let mut slots = [None; 4];
        let local = chunk_matrix(Vec3::new(0.0, 1.0, 2.0), Vec3::ZERO);
        ring.attach(3, &mut slots, &[local]);
        ring.take_events();
        let car = Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0));
        assert!(ring.detach(0, 3, local, car));
        assert!(!ring.detach(0, 3, local, car));
        assert_eq!(ring.records[0].matrix.w_axis.truncate(), Vec3::new(10.0, 1.0, 2.0));
        assert_eq!(ring.take_events(), vec![PartEvent::Detach { record: 0, slot: 3 }]);
        ring.release(3, &mut slots);
        assert_eq!(slots, [None; 4]);
        assert_eq!(ring.take_events(), vec![PartEvent::Release { record: 0 }, PartEvent::Left { slot: 3 }]);
        // The record keeps its flag and matrix until it is taken again.
        assert!(ring.records[0].detached);
    }

    #[test]
    fn chunk_matrix_rows_are_the_euler_rows() {
        let m = chunk_matrix(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, std::f32::consts::FRAC_PI_2, 0.0));
        // FUN_00240040 row 0 for a y turn of π/2: (cos y, 0, −sin y).
        assert!((m.x_axis.truncate() - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-6);
        assert_eq!(m.w_axis.truncate(), Vec3::new(1.0, 2.0, 3.0));
    }
}

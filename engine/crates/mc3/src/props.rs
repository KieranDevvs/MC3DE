//! Placed city props with physics (city.md "Prop physics"): street furniture, lights, poles, trees and signs from
//! the variant's prop library, exported by `mc3de propphysics` / `mc3de world` as `<variant>_props_physics.json`.
//!
//! Each body carries the archetype's mass and angular inertia and its capsule / box / hull shapes. A prop starts
//! inactive: in the game it sits in the level as a static collider until a contact pair's summed impulse exceeds
//! K · √mass (FUN_004DF520 through the prop's vt+0x70 FUN_00388880; K from vt+0x68 FUN_00388F00, 30), when the pair
//! handler FUN_004EACC0 activates it (FUN_004DE3A0) and solves the same step again with it dynamic (FUN_004EB360).
//! Here an inactive prop is a fixed body; `activate` checks the threshold after a step and the caller re-runs the
//! step from `saved` states. Trees (+0x92 = 1) are re-deactivated after every hit, and class-19 props (garage
//! doors) are registered as static level objects, so both stay fixed. Not reversed
//! yet (GU-30): the surface of box bounds. The centre of mass is the bound's CG point (mostly the prop's base).
//!
//! Contact materials: the game combines a pair's materials per contact (FUN_004DD248) as friction
//! max(0, μA · μB) and elasticity min(1, eA · eB), so prop colliders use Rapier's multiply rule (it outranks the
//! default average) with `prop.physicst`'s friction 1 and elasticity 0. Kind-3 archetypes with +0x94 ≥ 0 (street
//! lights, 0.2) then overwrite the elasticity of each contact in their pre-process callback FUN_003888C0, which runs
//! between the combine and the solve; `ContactHooks` does the same.

use crate::vehicle::World;
use anyhow::{Context, Result};
use glam::{Mat4, Quat, Vec3};
use mc3_assets::Scene;
use rapier3d::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// The level's links at a cell list's head (FUN_004E2E20 inactive, FUN_004E29B0 active; every list is doubly linked
/// and takes a new record in front, so a cell's list runs newest first), counted over every prop set: the city's and
/// the race's bodies are in the one level (DAT_00619EEC), the race props added later. Only the order matters, so one
/// process-wide count serves every set.
static LEVEL_LINKS: AtomicU64 = AtomicU64::new(1);

fn level_link() -> u64 {
    LEVEL_LINKS.fetch_add(1, Ordering::Relaxed)
}

/// The level grid's cell (z row, x column) of a point: 50 m cells (FUN_002C25C4 → FUN_004E1188(50, the city's box
/// ± 50), origin floor(min / 50) · 50), so the cell index FUN_004E07F8 takes is this less the grid's first cell. Its
/// object radius (bound +0x38) only widens the edge test (cell 3 beyond the grid by more than the radius, else clamped
/// to the edge), which never applies to a prop of the city's box.
pub fn level_cell(p: Vec3) -> (i32, i32) {
    ((p.z / 50.0).floor() as i32, (p.x / 50.0).floor() as i32)
}

/// The props library's break part pool (the 16 × 0x80 records at library +0x04, FUN_00394010).
pub const PART_POOL: usize = 16;

/// The level's active records (DAT_00619EEC; GU-118), shared by every prop set and the traffic's bodies and loose parts:
/// the 0x2C0-byte records at level +0x40 with their free list (cell 0's list, a stack: FUN_004E1EE0 takes the head,
/// FUN_004E24D8 puts a freed one back there), and the iteration array +0x98 (u16 record indices, count +0x96) with its
/// bitmap +0x9C. FUN_004E29B0 appends a record when it is linked and its bit is clear; nothing removes it then: the
/// iteration (vt+0x38 / vt+0x3C FUN_004E4B28 / FUN_004E4B58), on meeting a freed record (cell < 2), clears its bit and
/// moves the array's last entry into its place. A record linked while the level steps (+9, set by vt+0x40 FUN_004E9530
/// at each world substep's start, FUN_004E9820, cleared by vt+0x44 FUN_004E7218 at the end of FUN_004F24E8: `stepping`)
/// goes to the cell's list B (state 5) and to list A only at the step's end; a deactivation then (vt+0x54
/// FUN_004E6C88 → vt+0xEC FUN_004E6CE0) is deferred (record +0x13) to that end, or refused when the record's +0x12 is
/// set (the traffic vehicles' records: FUN_00217BC8 / FUN_00217F00 / FUN_00218380 activate with vt+0xD0(…, vehicle,
/// 1), and FUN_004E6DD8 stores the last argument at +0x12; FUN_004E24D8 clears it at the free).
///
/// The player and opponent cars' records are made first (the session start's re-grid FUN_002C1268 re-adds the active
/// objects before any prop activates) and never freed, so they stay ahead of every other entry and are left out.
/// Also the props library's 16-entry break part pool (FUN_00394010 / FUN_00394078 / FUN_003940F8): its entries'
/// occupants, the free list (taken at its head +4, freed to its tail +8) and the used list (oldest at its head +0xC).
#[derive(Debug)]
pub struct Records {
    free: Vec<u32>,
    /// The next record never handed out (record identity only decides the bitmap, so fresh records are numbered).
    fresh: u32,
    array: Vec<u32>,
    listed: std::collections::HashSet<u32>,
    live: std::collections::HashSet<u32>,
    /// State 5: linked during the step, in list B.
    in_b: std::collections::HashSet<u32>,
    /// +0x13: deactivated during the step, freed at its end.
    deferred: std::collections::HashSet<u32>,
    /// +0x12: never deactivated during the step (the traffic vehicles').
    kept: std::collections::HashSet<u32>,
    /// Level +9: between the substep's start (vt+0x40) and the step's end (vt+0x44).
    stepping: bool,
    /// Frees that the traffic's update makes after the world step (App_UpdateWorld runs FUN_004F2630, the world, before
    /// the traffic), done at the end of `step_end` in their order.
    after_step: Vec<u32>,
    /// The break part pool: each entry's part (None free; a freed entry's phInst keeps no archetype, FUN_004DEF50(…,
    /// 0) in FUN_0038B5F0) and its active record, the free list (front = head) and the used list (front = oldest).
    entries: [Option<(u64, Option<u32>)>; PART_POOL],
    pool_free: std::collections::VecDeque<usize>,
    pool_used: std::collections::VecDeque<usize>,
    /// Parts the pool recycled that their prop set has yet to remove (`Props::drop_evicted`).
    evicted: std::collections::HashSet<u64>,
}

impl Default for Records {
    fn default() -> Records {
        Records {
            free: Vec::new(),
            fresh: 0,
            array: Vec::new(),
            listed: Default::default(),
            live: Default::default(),
            in_b: Default::default(),
            deferred: Default::default(),
            kept: Default::default(),
            stepping: false,
            after_step: Vec::new(),
            entries: [None; PART_POOL],
            // FUN_00394010: the entries linked into the free list in index order.
            pool_free: (0..PART_POOL).collect(),
            pool_used: Default::default(),
            evicted: Default::default(),
        }
    }
}

/// What the step's end did with an active record (`Records::step_end`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepEnd {
    /// Out of list B, at list A's head in its current cell.
    ToA,
    /// Deactivated: freed, its inactive record at the head of its current cell's inactive list.
    Off,
    /// Still in list A: re-linked at its new cell's head when its cell changed.
    Stays,
}

/// The level shared between the prop sets and the traffic (one per session: the session start's re-grid rebuilds it).
pub type Level = std::sync::Arc<std::sync::Mutex<Records>>;

/// A fresh level.
pub fn new_level() -> Level {
    Default::default()
}

/// The walkers' table identity of break part pool entry `e` (the table keeps the entry's phInst pointer, entry +0x20,
/// so a recycled entry reads its new part), above every body identity.
pub fn part_entry_id(e: usize) -> u64 {
    (1 << 62) + e as u64
}

impl Records {
    /// An active record made (FUN_004E1EE0) and linked (FUN_004E29B0): into list B while the level steps
    /// (`in_step`), else list A; appended to the iteration array unless its bit is still set.
    pub fn enter(&mut self, in_step: bool) -> u32 {
        let r = self.free.pop().unwrap_or_else(|| {
            self.fresh += 1;
            self.fresh - 1
        });
        self.live.insert(r);
        if in_step {
            self.in_b.insert(r);
        }
        if self.listed.insert(r) {
            self.array.push(r);
        }
        r
    }

    /// A traffic vehicle's record (vt+0xD0 → vt+0x104 FUN_004E6DD8 with +0x12 = 1), in list B when the level steps.
    pub fn enter_kept(&mut self) -> u32 {
        let r = self.enter(self.stepping);
        self.kept.insert(r);
        r
    }

    /// Whether the level steps (+9).
    pub fn stepping(&self) -> bool {
        self.stepping
    }

    /// Record `r` freed (FUN_004E24D8: the deactivation outside the step, vt+0xEC; the removal vt+0x20 FUN_004E2288 at
    /// any time). Its array entry stays until an iteration meets it.
    pub fn leave(&mut self, r: u32) {
        if self.live.remove(&r) {
            self.in_b.remove(&r);
            self.deferred.remove(&r);
            self.kept.remove(&r);
            self.free.push(r);
        }
    }

    /// Record `r` freed by the traffic's update, which runs after the world step: at the end of the next `step_end`.
    pub fn leave_after_step(&mut self, r: u32) {
        self.after_step.push(r);
    }

    /// Record `r` deactivated during the step (vt+0xEC with +9 set and +0x12 clear: +0x13 = 1).
    pub fn defer(&mut self, r: u32) {
        if self.live.contains(&r) {
            self.deferred.insert(r);
        }
    }

    /// vt+0x54 FUN_004E6C88 → vt+0xEC FUN_004E6CE0 on record `r`: outside the step freed at once; within it deferred to
    /// the step's end (+0x13), or refused for a kept record (+0x12). Returns whether it was freed or deferred.
    pub fn deactivate(&mut self, r: u32) -> bool {
        if !self.live.contains(&r) {
            return false;
        }
        if !self.stepping {
            self.leave(r);
            true
        } else if self.kept.contains(&r) {
            false
        } else {
            self.deferred.insert(r);
            true
        }
    }

    /// Whether record `r` is deferred (+0x13 set).
    pub fn is_deferred(&self, r: u32) -> bool {
        self.deferred.contains(&r)
    }

    /// FUN_004E4B58's step from position `i`: the first live entry at or after it, each freed one met on the way
    /// replaced by the array's last entry (its bit cleared).
    fn next_live(&mut self, i: usize) -> Option<usize> {
        loop {
            let r = *self.array.get(i)?;
            if self.live.contains(&r) {
                return Some(i);
            }
            self.listed.remove(&r);
            let last = self.array.pop()?;
            if i == self.array.len() {
                return None;
            }
            self.array[i] = last;
        }
    }

    /// An iteration over the array with nothing else done: the freed entries removed.
    pub fn sweep(&mut self) {
        let mut i = 0;
        while let Some(k) = self.next_live(i) {
            i = k + 1;
        }
    }

    /// The world substep's start (FUN_004E9820): vt+0x40 FUN_004E9530 sets +9, then its sleep pass iterates the array
    /// (`sweep`).
    pub fn start_step(&mut self) {
        self.stepping = true;
        self.sweep();
    }

    /// The live records in the array's order (after a `sweep`, the array itself).
    #[cfg(test)]
    pub fn order(&self) -> Vec<u32> {
        self.array.iter().copied().filter(|r| self.live.contains(r)).collect()
    }

    /// FUN_004E7218 (vt+0x44, the step's end, +9 cleared first) over the array: a state-1 record with +0x13 is
    /// deactivated (vt+0xEC, now outside the step: freed at once, its entry left for the next iteration); a state-5
    /// record moves to list A's head (FUN_004E27C0, FUN_004E29B0) whatever its +0x13 (which stays set, so it is freed
    /// at the next step's end); then FUN_004E4840 re-links one whose cell changed. `each(record, end)` is called per
    /// live record in that order for the owner's links. Then the traffic's frees of this frame (`leave_after_step`).
    pub fn step_end(&mut self, mut each: impl FnMut(u32, StepEnd)) {
        self.stepping = false;
        let mut i = 0;
        while let Some(k) = self.next_live(i) {
            let r = self.array[k];
            let end = if self.in_b.remove(&r) {
                StepEnd::ToA
            } else if self.deferred.contains(&r) {
                self.leave(r);
                StepEnd::Off
            } else {
                StepEnd::Stays
            };
            each(r, end);
            i = k + 1;
        }
        for r in std::mem::take(&mut self.after_step) {
            self.leave(r);
        }
    }

    /// FUN_00394078: break part `id` takes the free list's head; with none free the oldest used entry is recycled first
    /// (FUN_003940F8 → FUN_0038B5F0: its part out of the prop manager and the level, vt+0x20 freeing its active record
    /// at once, the entry back on the free list's tail) and its part returned for its owner to remove. The entry joins
    /// the used list's tail. Returns the entry and the evicted part.
    pub fn take_part(&mut self, id: u64) -> (usize, Option<u64>) {
        let mut old = None;
        if self.pool_free.is_empty()
            && let Some(e) = self.pool_used.front().copied()
        {
            old = self.free_entry(e);
        }
        let e = self.pool_free.pop_front().unwrap_or(0);
        self.pool_used.push_back(e);
        self.entries[e] = Some((id, None));
        (e, old)
    }

    /// The active record of the part in entry `e` (FUN_004DF788's vt+0x78, after FUN_00394078).
    pub fn set_part_record(&mut self, e: usize, r: Option<u32>) {
        if let Some((_, rec)) = self.entries.get_mut(e).and_then(|x| x.as_mut()) {
            *rec = r;
        }
    }

    /// FUN_003940F8 on entry `e`: unlinked from the used list, its part's record freed (vt+0x20), the entry at the
    /// free list's tail; returns its part.
    fn free_entry(&mut self, e: usize) -> Option<u64> {
        self.pool_used.retain(|&u| u != e);
        let (id, r) = self.entries[e].take()?;
        if let Some(r) = r {
            self.leave(r);
        }
        self.pool_free.push_back(e);
        Some(id)
    }

    /// FUN_003940F8 for part `id` (the reset's FUN_0038B7F0): its entry freed; FUN_00394010 then rebuilds the lists.
    pub fn drop_part(&mut self, id: u64) {
        if let Some(e) = self.entries.iter().position(|x| x.is_some_and(|(p, _)| p == id)) {
            self.free_entry(e);
        }
    }

    /// The oldest used entry whose part passes goes back to the pool, its part left for its owner to remove.
    fn free_oldest(&mut self, far: impl Fn(u64) -> bool) {
        if let Some(e) = self.pool_used.iter().copied().find(|&e| self.entries[e].is_some_and(|(id, _)| far(id))) {
            let old = self.free_entry(e);
            self.evicted.extend(old);
        }
    }

    /// The pool entry part `id` occupies now.
    pub fn part_entry(&self, id: u64) -> Option<usize> {
        self.entries.iter().position(|x| x.is_some_and(|(p, _)| p == id))
    }

    /// FUN_00394010 (the props' reset): the free list rebuilt in index order, the used list empty.
    pub fn clear_parts(&mut self) {
        self.entries = [None; PART_POOL];
        self.pool_free = (0..PART_POOL).collect();
        self.pool_used.clear();
        self.evicted.clear();
    }
}

/// A body's identity for the walkers' obstacle table (the object pointer the table keeps): unique over the process.
static BODY_IDS: AtomicU64 = AtomicU64::new(1);

fn body_id() -> u64 {
    BODY_IDS.fetch_add(1, Ordering::Relaxed)
}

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
    /// Angular inertia about the body point `offset`.
    inertia: [f32; 3],
    /// The body point (centre of mass) in the prop frame: the bound's CG offset +0x2C when its flag +7 is set,
    /// else the placement origin (FUN_004DAE98).
    #[serde(default)]
    offset: [f32; 3],
    /// Archetype +0x94 when ≥ 0: replaces the combined elasticity of every contact (FUN_003888C0).
    #[serde(default)]
    elasticity: Option<f32>,
    /// The activation scale K (kind 3: +0x90; otherwise DAT_006160A4): active past a pair impulse of K · √mass.
    #[serde(default = "thirty")]
    activation: f32,
    shapes: Vec<Shape>,
    /// The bound is a composite (type 16; `PropArchetype.Composite`).
    #[serde(default)]
    composite: bool,
    /// The type's bound sound records (city.md "Prop sounds"; `PropPhysics.ReadSounds`).
    #[serde(default)]
    sounds: Vec<SoundDef>,
    /// The bound is wider than 0.8 on every axis (FUN_00389F38): frozen, it still queries the active objects.
    #[serde(default)]
    queries_frozen: bool,
    /// The prop type's +0x60 is set (`PropArchetype.TypeFrame`; only `a_prop_breakwin_02x`): the base activation
    /// FUN_00388FB0 skips its player-distance check.
    #[serde(default)]
    type_frame: bool,
    /// Kind 2 / 3 archetypes' damping (`PropPhysics.ReadDamping`), when a term is present.
    #[serde(default)]
    damping: Option<Damping>,
    /// The bound's AABB in the prop frame (bound +0x08 min, +0x14 max; `PropArchetype.BoundMin` / `BoundMax`).
    #[serde(default)]
    bound_min: [f32; 3],
    #[serde(default)]
    bound_max: [f32; 3],
    /// The bound's sphere centre +0x20 in the prop frame (`PropArchetype.Centre`): the point the level lists the
    /// object by (FUN_004E0980 → FUN_0046BCD0). Older exports lack it: the box's centre then (equal on 2,349 of the
    /// disc's 2,367 library archetypes).
    #[serde(default)]
    centre: Option<[f32; 3]>,
}

impl Archetype {
    /// The bound's centre +0x20 (`centre`), or the box's centre without it.
    fn cell_point(&self) -> Vec3 {
        self.centre.map(Vec3::from).unwrap_or_else(|| (Vec3::from(self.bound_min) + Vec3::from(self.bound_max)) * 0.5)
    }
}

/// A damping archetype's terms (+0x40..+0x7C, each present by its flag +0x88..+0x8D; city.md "Prop damping").
#[derive(Deserialize, Clone, Debug, Default)]
pub(crate) struct Damping {
    linear_c: Option<[f32; 3]>,
    linear_v: Option<[f32; 3]>,
    linear_v2: Option<[f32; 3]>,
    angular_c: Option<[f32; 3]>,
    angular_v: Option<[f32; 3]>,
    angular_v2: Option<[f32; 3]>,
}

impl Damping {
    /// A `.phys` archetype's damping block.
    pub(crate) fn from_phys(d: &mc3_assets::phys::Damping) -> Damping {
        let a = |v: Option<Vec3>| v.map(|v| v.to_array());
        Damping { linear_c: a(d.linear_c), linear_v: a(d.linear_v), linear_v2: a(d.linear_v2), angular_c: a(d.angular_c), angular_v: a(d.angular_v), angular_v2: a(d.angular_v2) }
    }

    /// FUN_004DB818's per-axis term in the body frame for the local rate `x`: |x|·x·v2 + x·v + (x > 0 ? c : −c), each
    /// when present, then limited to x / dt where |x| < |term|·dt (it would reverse the rate within the step).
    fn term(x: Vec3, c: Option<[f32; 3]>, v: Option<[f32; 3]>, v2: Option<[f32; 3]>, dt: f32) -> Vec3 {
        let mut f = Vec3::ZERO;
        if let Some(v2) = v2 {
            f = x.abs() * x * Vec3::from(v2);
        }
        if let Some(v) = v {
            f += x * Vec3::from(v);
        }
        if let Some(c) = c {
            let c = Vec3::from(c);
            f += Vec3::select(x.cmpgt(Vec3::ZERO), c, -c);
        }
        Vec3::select(x.abs().cmplt(f.abs() * dt), x / dt, f)
    }

    /// The world force and torque FUN_004DB818 adds after an integration (FUN_0057A728 / FUN_0057AC30) for the
    /// body's velocity `v` and spin `w` at rotation `r`: the linear term × −mass and the angular term × −inertia
    /// (body +0x00 / +0x08), each turned back into the world frame.
    pub(crate) fn forces(&self, mass: f32, inertia: Vec3, r: Quat, v: Vec3, w: Vec3, dt: f32) -> (Vec3, Vec3) {
        let inv = r.inverse();
        let f = Self::term(inv * v, self.linear_c, self.linear_v, self.linear_v2, dt) * -mass;
        let t = -(Self::term(inv * w, self.angular_c, self.angular_v, self.angular_v2, dt) * inertia);
        (r * f, r * t)
    }
}

/// A prop type's sound record as FUN_00390498 binds it to the record's voice (bank sound `name`, settings applied).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SoundDef {
    /// The record's slot (type +0x34 + 4 · slot).
    pub slot: u8,
    /// `bank:sound`.
    pub name: String,
    pub volume: f32,
    /// Record +0x0C: the summed contact impulse (N·s) the slot-1 sound needs.
    pub threshold: f32,
    pub near: f32,
    pub far: f32,
    pub exponent: f32,
}

/// The slot an animation object's own voice takes in a [`SoundEvent`] (city.md "Prop animation": object +0x44, its
/// type's +0x7C + 4 · state names); `ty` is then the prop. Not started by a plain move: only `restart` plays it.
pub const ANIM_SLOT: u8 = 15;
/// The same voice's stop at an unlooped track's end for a crossing gate: only when the sound's `.td` flag is clear.
pub const ANIM_END_SLOT: u8 = 16;
/// The type's +0x48 record: a loose break part's bounces, at these volumes (0x65B95C).
const BOUNCE_SLOT: u8 = 5;
const BOUNCES: [f32; 3] = [1.0, 0.5, 0.25];

/// A prop sound to play at the prop's matrix position: the type's slot-0 voice on activation (FUN_003887D8) or its
/// slot-1 voice on a hard contact (FUN_003889D0).
#[derive(Clone, Debug, PartialEq)]
pub struct SoundEvent {
    /// The prop type (its archetype index): each record has one voice per type.
    pub ty: usize,
    pub def: SoundDef,
    pub position: Vec3,
    /// Slot 0 stops the voice if it is playing and starts it again; slot 1 starts it only when it is not playing.
    pub restart: bool,
    /// Stop the voice if it is playing, nothing else (the effects' FUN_0038E9D8).
    pub stop: bool,
    pub tone: Option<Tone>,
}

/// What an event sets on its voice, which keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    /// FUN_0044A638.
    Volume(f32),
    /// FUN_0044A6A8.
    Pitch(f32),
    /// Only moves the voice, while it plays (FUN_0044BD40).
    Move,
}

fn one() -> f32 {
    1.0
}

fn thirty() -> f32 {
    30.0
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
    /// The polygons' vertex indices (geometry shapes).
    #[serde(default)]
    polygons: Vec<Vec<u32>>,
    #[serde(default)]
    surface: Option<String>,
    /// Type 3: each polygon's stored normal (+0x00) and area word (+0x0C), for a blast's force (FUN_004A07C0);
    /// older exports have none (FUN_003A8380's are computed, GU-160).
    #[serde(default)]
    normals: Vec<[f32; 3]>,
    #[serde(default)]
    areas: Vec<f32>,
}

/// A shape as a blast's sphere meets it (`explosion::Part`), with its matrix in the prop frame.
struct BlastShape {
    local: Mat4,
    part: crate::explosion::Part,
}

impl BlastShape {
    fn new(shape: &Shape) -> Option<BlastShape> {
        use crate::explosion::Part;
        let local = matrix(&shape.matrix);
        let verts: Vec<Vec3> = shape.vertices.iter().map(|v| Vec3::from(*v)).collect();
        let part = match shape.kind {
            1 => Part::Capsule { radius: shape.radius, length: shape.length },
            // FUN_0046DB00's vertices are corner × size + centroid: both from the exported vertices' extent.
            2 if !verts.is_empty() => {
                let (lo, hi) = verts.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), v| (a.min(*v), b.max(*v)));
                Part::boxed(hi - lo, (hi + lo) * 0.5)
            }
            3 => Part::polygons(
                &verts,
                shape.polygons.iter().enumerate().map(|(k, p)| {
                    let stored = shape.normals.get(k).zip(shape.areas.get(k)).map(|(n, &a)| (Vec3::from(*n), a));
                    (p.as_slice(), stored, None)
                }),
            ),
            _ => return None,
        };
        Some(BlastShape { local, part })
    }

    /// The blast's force contacts on this shape of a prop at `pose` (point, force on the blast).
    fn forces(&self, blast: &crate::explosion::Blast, pose: Mat4) -> Vec<(Vec3, Vec3)> {
        self.part.forces(blast, pose * self.local)
    }
}

#[derive(Deserialize)]
struct BodyDef {
    archetype: usize,
    class: u32,
    index: u32,
    matrix: [f32; 16],
    /// Registered with the level as a static object (vt+0x5C FUN_00390A08, the prop classes 5 / 6 / 19 / 20):
    /// never activated.
    #[serde(default)]
    stays: bool,
    /// The break parts (city.md "Break parts"; classes 9 / 10 / 11 / 23 / 24): drawn by the city instances
    /// `…#prop<class>.<index>~<j>@…`.
    #[serde(default)]
    parts: Vec<PartDef>,
    /// An R* logo (class 13, FUN_00397C10): its bit in the profile's city word (instance +0x70, the running kind-13
    /// count of the prop factory, FUN_00392D48).
    #[serde(default)]
    logo: Option<u32>,
    /// A race prop's kind (the class its factory makes; the race props' `class` is a placeholder).
    #[serde(default)]
    kind: Option<u32>,
}

/// A break part: its archetype and its offset in the parent's frame (the type's *(+0x58)[j] +0x04).
#[derive(Deserialize, Clone, Debug)]
struct PartDef {
    archetype: usize,
    #[serde(default)]
    offset: [f32; 3],
}

#[cfg_attr(test, derive(Clone))]
struct Body {
    handle: RigidBodyHandle,
    /// The library instance's class and index in its class list.
    key: (u32, u32),
    /// The placement's inverse, so a render instance follows the body as `pose · placement⁻¹ · instance`.
    placement_inv: Mat4,
    /// City scene instances drawn for this body.
    instances: Vec<usize>,
    /// Activated (dynamic, colliding with everything); it keeps its pose once it falls asleep again.
    moved: bool,
    /// Active in the level (dynamic, or frozen by its sleep object); false while inactive (state 2).
    active: bool,
    /// The active record's sleep object (+0x270), while active.
    sleep: Option<Sleep>,
    /// While frozen: the pose it is held at after each step (`Props::hold`).
    held: Option<Pose>,
    /// The level's static objects (never activated), and the kind-3 archetypes with +0x92 = 1: the trees and the
    /// windows, which leave the level right after the hit that activates them (`hand_back`).
    stays: bool,
    /// Such a tree: its one hit takes it out of the world and the picture.
    tree: bool,
    /// K · √mass, the pair impulse (N·s) that activates it.
    threshold: f32,
    /// The archetype (prop type) index.
    ty: usize,
    /// The type's slot-0 sound, played when it activates.
    sound: Option<SoundDef>,
    /// The type's slot-1 sound, played on a hard contact once the type is armed.
    hit_sound: Option<SoundDef>,
    /// The +0x48 record and the part's sound state +0x74: 0 no hard contact yet, 1..3 bounces left to play, 4 done.
    bounce: Option<SoundDef>,
    hits: u8,
    /// The break parts not yet made, with their city instances.
    parts: Vec<(PartDef, Vec<usize>)>,
    /// Every break part as placed, for the reset (FUN_00388318 frees the made ones, FUN_0038B7F0).
    all_parts: Vec<(PartDef, Vec<usize>)>,
    /// Broken into its parts: out of the world, not drawn.
    broken: bool,
    /// In the level's static table (state 0: classes 5 / 6 / 19 / 20 and the race props' `stays`, vt+0x5C
    /// FUN_00390A08), which the pedestrians' obstacle query (mask 0x0E) skips.
    level_static: bool,
    /// A break part made from a parent (keyed as the parent; no glows follow it).
    part: bool,
    /// An R* logo's bit.
    logo: Option<u32>,
    /// Its activation is the base FUN_00388FB0 (the sub-object vt+0x74 thunk 0x5C2C60 of classes 9..12 / 23..26, and
    /// the logo's FUN_00397EC8 after its collection) with the player-distance check (the type's +0x60 clear).
    near_check: bool,
    /// The type's effects object and the instance's packed origin (`set_effects`).
    fx: Option<(std::sync::Arc<mc3_assets::prop::Effects>, Vec3)>,
    /// The type's slot-3 sound (the effects' voice, FUN_0038E968).
    fx_sound: Option<SoundDef>,
    /// The game clock at the last activation (the stamp +0x2C = clock · 30).
    stamp: f32,
    /// The type has a breakable window (+0x60, `type_frame`): the activation shatters it (`breakwin`).
    window: bool,
    /// The level cell its record is listed in (`level_cell` of the bound centre +0x20, FUN_004E0980) and the count of
    /// its last link at that list's head (`level_link`): its place in the level query's order (`peds::TableProp`).
    cell: (i32, i32),
    link: u64,
    /// Its active record in the level (`Records`; state 1 / 5) while it has one. A deactivation during the step keeps
    /// it until the step's end (+0x13), so the level lists the body active until then.
    record: Option<u32>,
    /// Out of the level (state 6, its id −1): a window handed back (FUN_004E2288), a parent broken into its parts or a
    /// prop disabled out of the players' range (vt+0x1C FUN_004E2210); the reset adds it again (vt+0x88).
    out: bool,
    /// Its identity (the object the walkers' obstacle table keeps), and its position when it left the level.
    id: u64,
    last_at: Vec3,
}

impl Body {
    /// A loose break part's contacts (FUN_0038B2E0; not with cars): the first of its slot-1 threshold plays that voice when
    /// it is idle, the next three of the +0x48 record's restart that one, softer each time. FUN_0038B510 moves both.
    fn part_sounds(&mut self, world: &World, cars: &[RigidBodyHandle], out: &mut Vec<SoundEvent>) {
        let Some(body) = world.physics.bodies.get(self.handle) else { return };
        let event = |def: &SoundDef, restart, tone| SoundEvent { ty: self.ty, def: def.clone(), position: body.translation(), restart, stop: false, tone };
        out.extend(self.hit_sound.iter().chain(&self.bounce).filter(|_| 0 < self.hits).map(|d| event(d, false, Some(Tone::Move))));
        let mut hits = self.hits;
        for (_, j) in pair_impulses(world, body).into_iter().filter(|(o, _)| !o.is_some_and(|h| cars.contains(&h))) {
            match (hits, &self.hit_sound, &self.bounce) {
                (0, Some(d), _) if d.threshold <= j.length() => out.push(event(d, false, None)),
                (1..=3, _, Some(d)) if d.threshold <= j.length() => out.push(event(d, true, Some(Tone::Volume(BOUNCES[hits as usize - 1])))),
                _ => continue,
            }
            hits += 1;
        }
        self.hits = hits;
    }

    /// Inactive props that a pair can activate (not the level's static ones; not broken or out of the level).
    fn can_activate(&self) -> bool {
        !self.active && (!self.stays || self.window || self.tree) && !self.broken && !self.out
    }
}

/// An activation's effects to run (FUN_00388FB0 after FUN_003887D8; `propfx::activation`).
#[derive(Clone, Debug)]
pub struct FxEvent {
    pub ty: usize,
    pub effects: std::sync::Arc<mc3_assets::prop::Effects>,
    /// The prop's matrix rows (x, y, z, origin): the body's pose.
    pub rows: [Vec3; 4],
    pub origin: Vec3,
    /// The striking body's velocity (the contact list's other object, +0x0C → +0x40; zero without one).
    pub hit_v: Vec3,
    pub voice: Option<SoundDef>,
}

/// A breakable window's activation (FUN_00388FB0's +0x60 part, `breakwin::Windows::hit`).
pub struct WindowHit {
    pub key: (u32, u32),
    /// The prop's matrix rows (x, y, z, origin) at the activation.
    pub rows: [Vec3; 4],
    /// The striking body's velocity (the contact list's other object +0x0C → +0x40; zero without one).
    pub velocity: Vec3,
    /// The contact list's point (+0x2C), when the activation has a list.
    pub point: Option<Vec3>,
    /// The game clock at the activation (the stamp +0x2C).
    pub clock: f32,
    /// Struck by a blast's sphere (a type-0x0E bound of a type-11 object): its centre (the blast's matrix origin).
    pub blast: Option<Vec3>,
}

/// FUN_00388620: the seconds since an activation stamped at `stamp` (the stamp a u16 of clock · 30, read back / 30),
/// the difference wrapped at 2180 s.
pub fn since_activation(stamp: f32, clock: f32) -> f32 {
    let stamp = (stamp * 30.0) as i32 as u16 as f32 * 0.033333335;
    let d = clock - stamp;
    d - (d / 2180.0).trunc() * 2180.0
}

/// The world point of the first contact of `body`'s pairs with `other` (None: the static world), on the prop's
/// collider; None without one.
fn first_contact(world: &World, body: &RigidBody, other: Option<RigidBodyHandle>) -> Option<Vec3> {
    for &h in body.colliders() {
        for pair in world.physics.narrow_phase.contact_pairs_with(h) {
            if !pair.has_any_active_contact() {
                continue;
            }
            let o = if pair.collider1 == h { pair.collider2 } else { pair.collider1 };
            if world.physics.colliders.get(o).and_then(|c| c.parent()) != other {
                continue;
            }
            let c = world.physics.colliders.get(h)?;
            for m in pair.manifolds() {
                if let Some(p) = m.points.first() {
                    let local = if pair.collider1 == h { p.local_p1 } else { p.local_p2 };
                    return Some(c.position().transform_point(local));
                }
            }
        }
    }
    None
}

/// An activated prop with effects, for the per-frame tail (`propfx::active`).
pub struct FxRunning {
    pub key: (u32, u32),
    /// FUN_00388620: seconds since the activation.
    pub since: f32,
    /// The body's velocity, spin and centre of mass (its point velocity, FUN_004DB650).
    pub linvel: Vec3,
    pub angvel: Vec3,
    pub com: Vec3,
}

/// A body's pose as row-vector rows.
fn rows_of(body: &RigidBody) -> [Vec3; 4] {
    let r = *body.rotation();
    [r * Vec3::X, r * Vec3::Y, r * Vec3::Z, body.translation()]
}

/// The active record's sleep object (vtable 0x6348F0, FUN_004F27F0; constants DAT_00619EFC..DAT_00619F20).
#[derive(Clone, Debug)]
pub(crate) struct Sleep {
    /// 1 awake, 0 frozen (not integrated), 2 asleep (to be deactivated).
    pub(crate) state: u8,
    /// +0x08 quiet awake steps, +0x0C quiet frozen steps.
    quiet: u32,
    frozen: u32,
    /// +0x14 / +0x20: the linear and angular sums over consecutive moving steps.
    lin_sum: Vec3,
    ang_sum: Vec3,
    /// +0x48: steps since the stored pose (+0x2C rotation, +0x3C position).
    long: u32,
    pose: (Quat, Vec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SleepAction {
    None,
    Freeze,
    Wake,
    Deactivate,
}

/// DAT_00619EFC: the squared linear speed below which a step is quiet.
const SLEEP_VEL2: f32 = 0.005;
/// DAT_00619F00: the squared angular speed.
const SLEEP_ANG2: f32 = 0.006;
/// DAT_00619F04 quiet awake steps to freeze, DAT_00619F08 quiet frozen steps to sleep, DAT_00619F10 the long test's
/// period (enabled by DAT_00619F0C = 1).
const SLEEP_QUIET: u32 = 15;
const SLEEP_FROZEN: u32 = 120;
const SLEEP_LONG: u32 = 25;
/// DAT_00619F14 / F1C: the long test's speed scales; DAT_00619F18 / F20 its per-step drift limits.
const SLEEP_LONG_VEL: f32 = 10.0;
const SLEEP_LONG_ANG: f32 = 17.5;
const SLEEP_LONG_POS: f32 = 0.03;
const SLEEP_LONG_ROT: f32 = 0.04;

impl Sleep {
    /// FUN_004F2748: awake, counters and sums cleared, the pose stored (FUN_00244508).
    pub(crate) fn new(pose: (Quat, Vec3)) -> Sleep {
        Sleep { state: 1, quiet: 0, frozen: 0, lin_sum: Vec3::ZERO, ang_sum: Vec3::ZERO, long: 0, pose }
    }

    /// The body matrix +0x60's rotation and its position +0x84 (the centre of mass).
    pub(crate) fn pose(body: &RigidBody) -> (Quat, Vec3) {
        (*body.rotation(), body.center_of_mass())
    }

    /// FUN_004F2C50: still over the last 25 steps (spin and the predicted velocity `p` within the scaled limits, the
    /// impulse alone (`jdv` = +0xA8 / mass) raising |v|² by at most the same limit, the centre of mass moved less
    /// than 0.03·√0.005 per step and the rotation 0.04·√0.006 rad per step).
    fn long_still(&self, p: Vec3, v: Vec3, w: Vec3, jdv: Vec3, pose: (Quat, Vec3)) -> bool {
        if SLEEP_LONG_ANG * SLEEP_LONG_ANG * SLEEP_ANG2 < w.length_squared() {
            return false;
        }
        let lin = SLEEP_LONG_VEL * SLEEP_LONG_VEL * SLEEP_VEL2;
        if lin < p.length_squared() || lin < (v + jdv).length_squared() - v.length_squared() {
            return false;
        }
        let n = SLEEP_LONG as f32;
        if SLEEP_LONG_POS * SLEEP_LONG_POS * SLEEP_VEL2 <= (self.pose.1 - pose.1).length_squared() / (n * n) {
            return false;
        }
        let dot = self.pose.0.dot(pose.0);
        let angle = if dot <= -1.0 || 1.0 <= dot { 0.0 } else { 2.0 * dot.abs().acos() };
        (angle / n) * (angle / n) < SLEEP_LONG_ROT * SLEEP_LONG_ROT * SLEEP_ANG2
    }

    /// FUN_004F27F0 with the body's velocity `v` (+0x40), spin `w` (+0x4C), the velocity change `dv` its next
    /// integration would make, (force · dt + impulse) / mass (FUN_0057C060 × +0x04), the impulse's share `jdv`
    /// (+0xA8 / mass) and the pending push (+0xC0 + +0xD8, metres). The linear tests use the predicted velocity
    /// p = v + push · DAT_00618E28 (1/60, a factor, not a divisor); only the traffic wheels push (props pass 0).
    pub(crate) fn update(&mut self, v: Vec3, w: Vec3, dv: Vec3, jdv: Vec3, push: Vec3, pose: (Quat, Vec3)) -> SleepAction {
        let p = v + push * (1.0 / 60.0);
        if self.state == 1 {
            if self.long < SLEEP_LONG {
                self.long += 1;
            } else if self.long_still(p, v, w, jdv, pose) {
                // FUN_004F27B8: frozen, the body stopped (vt+0x14 FUN_00578B50).
                self.state = 0;
                self.frozen = 0;
                return SleepAction::Freeze;
            } else {
                self.long = 0;
                self.pose = pose;
            }
        }
        let quiet = 'q: {
            if SLEEP_ANG2 < w.length_squared() {
                self.ang_sum += w;
                if SLEEP_ANG2 * 1.8 < self.ang_sum.length_squared() {
                    self.ang_sum = w;
                    break 'q false;
                }
            }
            self.ang_sum = w;
            if SLEEP_VEL2 < p.length_squared() {
                self.lin_sum += p;
                if SLEEP_VEL2 * 1.8 < self.lin_sum.length_squared() {
                    self.lin_sum = p;
                    break 'q false;
                }
            }
            self.lin_sum = p;
            // The step's force and impulse: quiet unless they would raise the squared speed past the limit.
            (v + dv).length_squared() - v.length_squared() <= SLEEP_VEL2
        };
        match (quiet, self.state) {
            (true, 1) => {
                self.quiet += 1;
                if SLEEP_QUIET <= self.quiet {
                    self.state = 0;
                    self.frozen = 0;
                    return SleepAction::Freeze;
                }
                SleepAction::None
            }
            (true, _) => {
                self.frozen += 1;
                if SLEEP_FROZEN <= self.frozen {
                    self.state = 2;
                    return SleepAction::Deactivate;
                }
                SleepAction::None
            }
            (false, 1) => {
                self.quiet = 0;
                self.frozen = 0;
                SleepAction::None
            }
            (false, _) => {
                *self = Sleep::new(pose);
                SleepAction::Wake
            }
        }
    }
}

/// A body's summed contact impulse (the impulse on it) per other body, over its pairs with an active contact
/// (FUN_004A3B30 over a contact list).
pub(crate) fn pair_impulses(world: &World, body: &RigidBody) -> Vec<(Option<RigidBodyHandle>, Vec3)> {
    let mut per_body: Vec<(Option<RigidBodyHandle>, Vec3)> = Vec::new();
    for &h in body.colliders() {
        for pair in world.physics.narrow_phase.contact_pairs_with(h) {
            if !pair.has_any_active_contact() {
                continue;
            }
            // The impulse on the prop: total_impulse pushes collider 2 along the normal.
            let (other, j) = if pair.collider1 == h { (pair.collider2, -pair.total_impulse()) } else { (pair.collider1, pair.total_impulse()) };
            let key = world.physics.colliders.get(other).and_then(|c| c.parent());
            match per_body.iter_mut().find(|(k, _)| *k == key) {
                Some((_, sum)) => *sum += j,
                None => per_body.push((key, j)),
            }
        }
    }
    per_body
}

/// [`pair_impulses`] with each other body's mean contact point (FUN_004A3168: the mean of the contacts' two points),
/// for the effects placed at a hit.
pub(crate) fn pair_contacts(world: &World, body: &RigidBody) -> Vec<(Option<RigidBodyHandle>, Vec3, Vec3)> {
    let mut per_body: Vec<(Option<RigidBodyHandle>, Vec3, Vec3, u32)> = Vec::new();
    for &h in body.colliders() {
        for pair in world.physics.narrow_phase.contact_pairs_with(h) {
            if !pair.has_any_active_contact() {
                continue;
            }
            let (other, j) = if pair.collider1 == h { (pair.collider2, -pair.total_impulse()) } else { (pair.collider1, pair.total_impulse()) };
            let key = world.physics.colliders.get(other).and_then(|c| c.parent());
            let (Some(c1), Some(c2)) = (world.physics.colliders.get(pair.collider1), world.physics.colliders.get(pair.collider2)) else { continue };
            let (mut sum, mut n) = (Vec3::ZERO, 0);
            for m in pair.manifolds() {
                for p in &m.points {
                    sum += (c1.position().transform_point(p.local_p1) + c2.position().transform_point(p.local_p2)) * 0.5;
                    n += 1;
                }
            }
            match per_body.iter_mut().find(|(k, ..)| *k == key) {
                Some((_, js, ps, pn)) => {
                    *js += j;
                    *ps += sum;
                    *pn += n;
                }
                None => per_body.push((key, j, sum, n)),
            }
        }
    }
    per_body.into_iter().map(|(k, j, p, n)| (k, j, if n == 0 { Vec3::ZERO } else { p / n as f32 })).collect()
}

/// Inactive props (fixed level objects): `GROUP_PROP`, against everything.
pub(crate) fn inactive_groups() -> InteractionGroups {
    crate::vehicle::groups(crate::vehicle::GROUP_PROP, Group::ALL)
}

/// Awake active props: also in `GROUP_ACTIVE`, the movers a frozen prop meets.
pub(crate) const GROUP_ACTIVE: Group = Group::GROUP_5;
pub(crate) fn awake_groups() -> InteractionGroups {
    crate::vehicle::groups(crate::vehicle::GROUP_PROP | GROUP_ACTIVE, Group::ALL)
}

/// Frozen props (`GROUP_4`): no collision query of their own (FUN_004E9B50 skips a frozen record whose sleep object's
/// +0x10 is clear), so they meet only the movers that query them: cars and awake props, not the city, inactive props
/// or other frozen ones. A big one (`queries_frozen`, +0x10 set by the prop's vt+0x50) still queries with mask 8, the
/// level's active objects, keeping those whose matrix an instance drives (FUN_004DF048): also frozen props
/// (`GROUP_6`). The rider's crash ragdoll is an active instance too, so it is a mover.
const GROUP_FROZEN: Group = Group::GROUP_4;
const GROUP_FROZEN_BIG: Group = Group::GROUP_6;
pub(crate) fn frozen_groups(big: bool) -> InteractionGroups {
    let movers = crate::vehicle::GROUP_CAR | GROUP_ACTIVE | crate::ragdoll::GROUP_RIDER;
    if big {
        crate::vehicle::groups(GROUP_FROZEN | GROUP_FROZEN_BIG, movers | GROUP_FROZEN)
    } else {
        crate::vehicle::groups(GROUP_FROZEN, movers | GROUP_FROZEN_BIG)
    }
}

/// The x / z diagonal of a body's bound box in its own frame.
fn ground_span(world: &World, h: RigidBodyHandle) -> f32 {
    let Some(body) = world.physics.bodies.get(h) else { return 0.0 };
    let boxes = body.colliders().iter().filter_map(|&c| {
        let c = world.physics.colliders.get(c)?;
        Some(c.shape().compute_aabb(c.position_wrt_parent()?))
    });
    let (lo, hi) = boxes.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), b| (lo.min(b.mins), hi.max(b.maxs)));
    if lo.x <= hi.x { (hi.x - lo.x).hypot(hi.z - lo.z) } else { 0.0 }
}

/// Sets every collider of `h` to `groups`.
pub(crate) fn set_groups(world: &mut World, h: RigidBodyHandle, groups: InteractionGroups) {
    let colliders: Vec<ColliderHandle> = world.physics.bodies.get(h).map(|b| b.colliders().to_vec()).unwrap_or_default();
    for c in colliders {
        if let Some(c) = world.physics.colliders.get_mut(c) {
            c.set_collision_groups(groups);
        }
    }
}

/// A body's colliders in the level (`on`) or out of it (state 6: nothing meets them).
fn set_enabled(world: &mut World, h: RigidBodyHandle, on: bool) {
    let colliders: Vec<ColliderHandle> = world.physics.bodies.get(h).map(|b| b.colliders().to_vec()).unwrap_or_default();
    for c in colliders {
        if let Some(c) = world.physics.colliders.get_mut(c)
            && c.is_enabled() != on
        {
            c.set_enabled(on);
        }
    }
}

/// Whether a city instance is a break part (`…#prop<class>.<index>~<j>@…`).
fn is_part(name: &str) -> bool {
    name.split("#prop").nth(1).is_some_and(|k| k.split('@').next().is_some_and(|k| k.contains('~')))
}

/// The city's instance transforms with its break parts at a zero matrix (not drawn), or None without parts.
pub fn hidden_parts(city: &Scene) -> Option<Vec<Mat4>> {
    city.instances.iter().any(|i| is_part(&i.name)).then(|| city.instances.iter().map(|i| if is_part(&i.name) { Mat4::ZERO } else { i.transform }).collect())
}

/// Every contact's impulse on `body` and their torque about `com` (the contact solver's FUN_0057ACD0 sums: +0xA8 and
/// +0xB4).
pub(crate) fn contact_impulse(world: &World, body: &RigidBody, com: Vec3) -> (Vec3, Vec3) {
    let (mut j, mut t) = (Vec3::ZERO, Vec3::ZERO);
    for &h in body.colliders() {
        for pair in world.physics.narrow_phase.contact_pairs_with(h) {
            if !pair.has_any_active_contact() {
                continue;
            }
            let sign = if pair.collider1 == h { -1.0 } else { 1.0 };
            let Some(c1) = world.physics.colliders.get(pair.collider1) else { continue };
            for m in pair.solver_manifolds() {
                for p in &m.points {
                    let jk = m.data.normal * (p.data.impulse * sign);
                    j += jk;
                    t += (c1.position().transform_point(p.local_p1) - com).cross(jk);
                }
            }
        }
    }
    (j, t)
}

/// The first contact list's summed impulse on `body` and its torque about `com` (FUN_004A3B30 / FUN_004DEC28), or
/// None without one: per contact point, the normal impulse on the prop at the point on the first collider.
fn first_pair_impulse(world: &World, body: &RigidBody, com: Vec3) -> Option<(Vec3, Vec3)> {
    for &h in body.colliders() {
        for pair in world.physics.narrow_phase.contact_pairs_with(h) {
            if !pair.has_any_active_contact() {
                continue;
            }
            let sign = if pair.collider1 == h { -1.0 } else { 1.0 };
            let Some(c1) = world.physics.colliders.get(pair.collider1) else { continue };
            let (mut j, mut t) = (Vec3::ZERO, Vec3::ZERO);
            for m in pair.solver_manifolds() {
                for p in &m.points {
                    let jk = m.data.normal * (p.data.impulse * sign);
                    let at = c1.position().transform_point(p.local_p1);
                    j += jk;
                    t += (at - com).cross(jk);
                }
            }
            return Some((j, t));
        }
    }
    None
}

/// A prop body with its archetype's mass and colliders at `placement` (the game's phInst), of `kind`.
/// Rapier's own sleeping is off: the game's sleep objects decide (`Props::pre_step`).
fn insert_body(world: &mut World, arch: &Archetype, placement: Mat4, kind: RigidBodyType) -> RigidBodyHandle {
    let (t, r) = pose_of(placement);
    let body = RigidBodyBuilder::new(kind)
        .can_sleep(false)
        .pose(Pose::from_parts(t, r))
        .gravity_scale(arch.gravity)
        .additional_mass_properties(MassProperties::new(Vec3::from(arch.offset), arch.mass, Vec3::from(arch.inertia)));
    let handle = world.physics.insert_body(body);
    world.bound_types.insert(handle, if arch.composite { 16 } else { arch.shapes.first().map_or(3, |s| s.kind as u8) });
    for shape in &arch.shapes {
        let Some(c) = collider(shape) else { continue };
        let surface = shape.surface.as_deref().map(|s| world.surface_index(s)).unwrap_or(0);
        // Solid for everything, inactive (a static level object, state 2) or active.
        let c = c
            .density(0.0)
            .friction(1.0)
            .restitution(0.0)
            .friction_combine_rule(CoefficientCombineRule::Multiply)
            .restitution_combine_rule(CoefficientCombineRule::Multiply)
            .collision_groups(inactive_groups());
        let c = match arch.elasticity {
            Some(e) => c.user_data(surface | elasticity_tag(e)).active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS),
            None => c.user_data(surface),
        };
        world.physics.insert_collider(c, Some(handle));
    }
    handle
}

/// The awake dynamic bodies' poses and velocities before a step, to run it again after an activation.
pub struct Saved(Vec<(RigidBodyHandle, Pose, Vec3, Vec3)>);

/// Records every awake dynamic body (see `Props::activate`).
pub fn saved(world: &World) -> Saved {
    Saved(
        world
            .physics
            .bodies
            .iter()
            .filter(|(_, b)| b.is_dynamic() && !b.is_sleeping())
            .map(|(h, b)| (h, *b.position(), b.linvel(), b.angvel()))
            .collect(),
    )
}

impl Saved {
    /// Puts the recorded bodies back.
    pub fn restore(&self, world: &mut World) {
        for &(h, pose, v, w) in &self.0 {
            if let Some(b) = world.physics.bodies.get_mut(h) {
                b.set_position(pose, false);
                b.set_linvel(v, false);
                b.set_angvel(w, false);
            }
        }
    }
}

/// DAT_00617F68 +0x90 (FUN_003920C8): the squared x / z range in which a local player lets a prop activate.
pub const ACTIVATION_RANGE2: f32 = 22500.0;

pub struct Props {
    bodies: Vec<Body>,
    /// Sounds since the caller last took them (`take_sounds`).
    sounds: Vec<SoundEvent>,
    /// Types whose +0x4C is 1: set by an activation that played the slot-0 voice (FUN_003887D8).
    armed: std::collections::HashSet<usize>,
    /// The city scene's instance transforms as loaded.
    rest: Vec<Mat4>,
    /// The archetypes, to make break parts.
    archetypes: Vec<Archetype>,
    /// Break-part instances not drawn (their parents unbroken).
    hidden: std::collections::HashSet<usize>,
    /// The instance transforms need uploading (parts hidden, a prop broke).
    dirty: bool,
    /// Every library instance's city scene instances, by (class, index).
    keyed: HashMap<(u32, u32), Vec<usize>>,
    /// The animated props' moves this frame (`set_animated`).
    animated: HashMap<(u32, u32), Mat4>,
    /// The R* logo bits collected since the caller last took them (`take_logos`), with the logo's position (its
    /// matrix's translation, vt+0x24 → +0x24).
    logos: Vec<(u32, Vec3)>,
    /// Activations with effects since the caller last took them (`take_fx`).
    fx: Vec<FxEvent>,
    /// Breakable windows' activations since the caller last took them (`take_window_hits`).
    window_hits: Vec<WindowHit>,
    /// The game clock (DAT_0070E524), set by the caller before `activate`.
    pub clock: f32,
    /// Each archetype's shapes as a blast meets them.
    blast_shapes: Vec<Vec<BlastShape>>,
    /// The blasts' force and torque on each body for this step (`blast`), taken back after it (`unblast`).
    blasted: Vec<(RigidBodyHandle, Vec3, Vec3)>,
    /// The blasts' force and torque on frozen bodies: FUN_004DDE20 adds them to the accumulators, which only the next
    /// sleep test reads (FUN_0057C060: it wakes the body with them or, quiet, clears them, FUN_00578BB0).
    frozen_push: HashMap<usize, (Vec3, Vec3)>,
    /// The level's active records and break part pool, shared with the other prop set and the traffic (`set_level`).
    level: Level,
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
        // Box: its eight corners' hull (exact).
        2 => {
            let pts: Vec<Vec3> = shape.vertices.iter().map(|v| Vec3::from(*v)).collect();
            ColliderBuilder::convex_hull(&pts)?
        }
        // Polygon geometry (city.md type 3): collided polygon by polygon in the game, so its hull only when the
        // polygons bound a convex solid, else its triangles (`traffic_body::geometry`; GU-82). Without polygons
        // (older exports) the vertices' hull.
        3 => {
            let pts: Vec<Vec3> = shape.vertices.iter().map(|v| Vec3::from(*v)).collect();
            if shape.polygons.is_empty() {
                ColliderBuilder::convex_hull(&pts)?
            } else {
                let polygons: Vec<&[u32]> = shape.polygons.iter().map(|p| p.as_slice()).collect();
                crate::traffic_body::geometry(&pts, &polygons)?
            }
        }
        _ => return None,
    };
    Some(builder.position(Pose::from_parts(t, r)))
}

/// The surface index lives in the low 64 bits of a collider's user data (readers take `as usize`); a prop's
/// contact-elasticity override sits above it: bit 96 set, the f32 bits in 64..96.
fn elasticity_tag(e: f32) -> u128 {
    (1u128 << 96) | ((e.to_bits() as u128) << 64)
}

fn elasticity_of(user_data: u128) -> Option<f32> {
    (user_data >> 96 & 1 == 1).then(|| f32::from_bits((user_data >> 64) as u32))
}

/// Physics hooks for the world step: the street lights' per-contact elasticity (FUN_003888C0). The game calls the
/// pair's callbacks object 1 then object 2 (FUN_004F2318), so when both carry a value the second one's stands;
/// here collider 2's.
///
/// `ghost`: the player's chassis while Agro is active with `ImpactAffectsPlayer` clear. The car's contact callback
/// (FUN_002C4720) then sets every contact of its pairs with racers (archetype TypeFlags & 0xC) and traffic (types 6 /
/// 7) to a fixed zero impulse (FUN_004A3AC8(pair, 1): contact +0x50 = 1, +0x54.. = DAT_006BBC20 = 0), so neither
/// body gets a contact response; props (type 4) keep theirs. The bodies met that way are kept in `ghosted`.
///
/// `racers` (every racer's chassis) and `traffic` (the traffic bodies): the same callback, run for every racer car
/// (0x2C47C4, before the AI return at +0x5E), first flattens the pair's contact normals when the other side is a
/// traffic car (type 6 / 7) or a racer (type 8) with this car as the pair's object 1, so once per racer pair:
/// f = 1 − |upA.y · upB.y| (the y component of each side's matrix y row, list +0x2040 / +0x2044 → +0x20); when f < 1
/// each normal's y becomes y · f and x, z are scaled by √((1 − y'²) / (1 − y²)) when 1 − y² > 0 (`flatten_normal`).
///
/// `hitches`: each 18-wheeler's cab and trailer bodies; the cab's contact callback FUN_00227FC8 zeroes the contact
/// count of its pair with its own trailer's object, so the two never collide.
#[derive(Default)]
pub struct ContactHooks {
    pub ghost: Option<RigidBodyHandle>,
    pub ghosted: std::sync::Mutex<Vec<RigidBodyHandle>>,
    pub racers: Vec<RigidBodyHandle>,
    pub traffic: Vec<RigidBodyHandle>,
    pub hitches: Vec<(RigidBodyHandle, RigidBodyHandle)>,
}

/// FUN_002C4720's normal flattening (0x2C47C4..): `f` = 1 − |upA.y · upB.y|.
pub fn flatten_normal(n: Vec3, f: f32) -> Vec3 {
    if 1.0 <= f {
        return n;
    }
    let y = n.y * f;
    let d = 1.0 - n.y * n.y;
    if 0.0 < d {
        let s = ((1.0 - y * y) / d).sqrt();
        Vec3::new(n.x * s, y, n.z * s)
    } else {
        Vec3::new(n.x, y, n.z)
    }
}

impl PhysicsHooks for ContactHooks {
    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        let (b1, b2) = (context.rigid_body1, context.rigid_body2);
        if let (Some(x), Some(y)) = (b1, b2)
            && self.hitches.iter().any(|&(a, b)| (a, b) == (x, y) || (a, b) == (y, x))
        {
            if let Some(m) = context.rigid_mut() {
                m.solver_contacts.clear();
            }
            return;
        }
        let racer = |b: Option<RigidBodyHandle>| b.is_some_and(|b| self.racers.contains(&b));
        let traffic = |b: Option<RigidBodyHandle>| b.is_some_and(|b| self.traffic.contains(&b));
        // Two traffic cars (or a car and a trailer) likewise: their own callback FUN_00227E78.
        if (racer(b1) || traffic(b1)) && (racer(b2) || traffic(b2)) {
            let up = |b: Option<RigidBodyHandle>| b.and_then(|b| context.bodies.get(b)).map_or(1.0, |b| (*b.rotation() * Vec3::Y).y);
            let f = 1.0 - (up(b1) * up(b2)).abs();
            if let Some(m) = context.rigid_mut() {
                *m.normal = flatten_normal(*m.normal, f);
            }
        }
        if let Some(g) = self.ghost {
            for (a, b) in [(b1, b2), (b2, b1)] {
                if a == Some(g)
                    && let Some(b) = b.filter(|&b| self.racers.contains(&b) || self.traffic.contains(&b))
                {
                    if let Some(m) = context.rigid_mut() {
                        m.solver_contacts.clear();
                    }
                    let mut list = self.ghosted.lock().unwrap();
                    if !list.contains(&b) {
                        list.push(b);
                    }
                    return;
                }
            }
        }
        let e = [context.collider1, context.collider2]
            .into_iter()
            .filter_map(|h| context.colliders.get(h).and_then(|c| elasticity_of(c.user_data)))
            .last();
        if let (Some(e), Some(m)) = (e, context.rigid_mut()) {
            *m.restitution = e;
        }
    }
}

impl Props {
    /// Loads `path` and adds its bodies to `world`, linking each to the city instances named
    /// `…#prop<class>.<index>@…` (the tooling's library render parts).
    pub fn load(path: &Path, world: &mut World, city: &Scene) -> Result<Props> {
        let file: File = serde_json::from_slice(&mc3_assets::overlay::read(path).with_context(|| path.display().to_string())?)
            .with_context(|| format!("parsing {}", path.display()))?;
        let props = Self::from_file(file, world, city);
        log::info!("{}: {} prop bodies ({} drawn)", path.display(), props.bodies.len(), props.bodies.iter().filter(|b| !b.instances.is_empty()).count());
        Ok(props)
    }

    /// The same from a JSON value of the file's layout (`{ archetypes, bodies }`; the race props', built by the game).
    pub fn from_json(value: serde_json::Value, world: &mut World, scene: &Scene) -> Result<Props> {
        Ok(Self::from_file(serde_json::from_value(value)?, world, scene))
    }

    fn from_file(file: File, world: &mut World, city: &Scene) -> Props {
        let mut by_key: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        let mut by_part: HashMap<(u32, u32, usize), Vec<usize>> = HashMap::new();
        for (i, inst) in city.instances.iter().enumerate() {
            let Some(rest) = inst.name.split("#prop").nth(1) else { continue };
            let key = rest.split('@').next().unwrap_or("");
            let (key, part) = match key.split_once('~') {
                Some((k, j)) => (k, j.parse::<usize>().ok()),
                None => (key, None),
            };
            if let Some((c, n)) = key.split_once('.')
                && let (Ok(c), Ok(n)) = (c.parse(), n.parse())
            {
                match part {
                    Some(j) => by_part.entry((c, n, j)).or_default().push(i),
                    None => by_key.entry((c, n)).or_default().push(i),
                }
            }
        }
        let keyed = by_key.clone();
        let mut hidden = std::collections::HashSet::new();
        let mut bodies = Vec::with_capacity(file.bodies.len());
        for b in &file.bodies {
            let Some(arch) = file.archetypes.get(b.archetype) else { continue };
            let placement = matrix(&b.matrix);
            // Inactive: a static collider until activated.
            let handle = insert_body(world, arch, placement, RigidBodyType::Fixed);
            // The level's static objects (vt+0x5C FUN_00390A08: classes 5 / 6 / 19 / 20, the race props' `stays`)
            // are typed 0x800 by vt+0xA4 FUN_003908F8, which the Last Man Out ghosts meet.
            if matches!(b.class, 5 | 6 | 19 | 20) || b.stays {
                let mut member = crate::vehicle::GROUP_PROP | crate::vehicle::GROUP_STATIC_PROP;
                // FUN_003908F8 adds 0x100 when the bound's box (+0x08..+0x1C) is longer than 1 m across the ground.
                if 1.0 < ground_span(world, handle) {
                    member |= crate::vehicle::GROUP_CAMERA;
                }
                set_groups(world, handle, crate::vehicle::groups(member, Group::ALL));
            }
            let parts: Vec<(PartDef, Vec<usize>)> = b
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.archetype < file.archetypes.len())
                .map(|(j, p)| (p.clone(), by_part.remove(&(b.class, b.index, j)).unwrap_or_default()))
                .collect();
            hidden.extend(parts.iter().flat_map(|(_, i)| i.iter().copied()));
            let level_static = matches!(b.class, 5 | 6 | 19 | 20) || b.stays;
            bodies.push(Body {
                handle,
                key: (b.class, b.index),
                placement_inv: placement.inverse(),
                instances: by_key.remove(&(b.class, b.index)).unwrap_or_default(),
                moved: false,
                active: false,
                sleep: None,
                held: None,
                // Classes 5 / 19 (the animated garage doors) / 20 register with the level as static objects (vt+0x5C
                // FUN_00390A08 → level vt+0x84 FUN_004E3918, state 0), which FUN_004EB558 never activates. The R* logo's
                // archetype has +0x92 = 1, but the post-solve FUN_003889D0 hands back only classes 9..12 / 23..26
                // (type +0x4D), so the logo activates.
                stays: (arch.fixed && b.logo.is_none()) || matches!(b.class, 5 | 19 | 20) || b.stays,
                tree: arch.fixed && b.logo.is_none() && !arch.type_frame && !matches!(b.class, 5 | 19 | 20) && !b.stays,
                threshold: arch.activation * arch.mass.max(0.0).sqrt(),
                ty: b.archetype,
                sound: arch.sounds.iter().find(|s| s.slot == 0).cloned(),
                hit_sound: arch.sounds.iter().find(|s| s.slot == 1).cloned(),
                bounce: arch.sounds.iter().find(|s| s.slot == BOUNCE_SLOT).cloned(),
                hits: 0,
                all_parts: parts.clone(),
                parts,
                broken: false,
                part: false,
                level_static,
                // The logo spins from the start (FUN_003980C0), so it is drawn at its body.
                logo: b.logo,
                near_check: matches!(b.kind.unwrap_or(b.class), 9..=13 | 23..=26) && !arch.type_frame,
                fx: None,
                fx_sound: arch.sounds.iter().find(|s| s.slot == 3).cloned(),
                stamp: 0.0,
                window: arch.type_frame,
                // Each prop is in the level inactive at the head of its cell's list. The session start's re-grid
                // FUN_002C1268 removes every level object and adds them again sorted by address (FUN_00431C70 with
                // FUN_002C0E90; inactive ones through vt+0x88 → FUN_004E2E20), so each cell's list runs from the
                // highest address down. The library's instances lie in its pack in (class, index) order, the file's
                // order (all 72 libraries on the disc), and the race props are allocated after the library (GU-118),
                // so the links count up in the file's order, the race props' after the city's.
                cell: level_cell(placement.transform_point3(arch.cell_point())),
                link: if level_static { 0 } else { level_link() },
                record: None,
                out: false,
                id: body_id(),
                last_at: placement.w_axis.truncate(),
            });
            if b.logo.is_some() {
                bodies.last_mut().unwrap().moved = true;
            }
        }
        let dirty = !hidden.is_empty();
        let blast_shapes = file.archetypes.iter().map(|a| a.shapes.iter().filter_map(BlastShape::new).collect()).collect();
        Props {
            blast_shapes,
            blasted: Vec::new(),
            frozen_push: HashMap::new(),
            bodies,
            sounds: Vec::new(),
            armed: Default::default(),
            rest: city.instances.iter().map(|i| i.transform).collect(),
            archetypes: file.archetypes,
            hidden,
            dirty,
            logos: Vec::new(),
            fx: Vec::new(),
            window_hits: Vec::new(),
            clock: 0.0,
            keyed,
            animated: HashMap::new(),
            level: new_level(),
        }
    }

    /// Shares the level `level` (the other prop set's and the traffic's) from now on.
    pub fn set_level(&mut self, level: Level) {
        self.level = level;
    }

    /// The level this set uses.
    pub fn level(&self) -> Level {
        self.level.clone()
    }

    /// The animated props' moves (`pose · placement⁻¹`, by (class, index); `PropGlows::animate`) for the next
    /// `update`: their city instances are drawn moved, unless a body of theirs has moved or broken.
    pub fn set_animated(&mut self, moves: HashMap<(u32, u32), Mat4>) {
        self.animated = moves;
    }

    /// Binds each body to its type's effects object and its instance's packed origin, by (class, index) (the library
    /// instances; the race props are keyed (u32::MAX, banger)). Break parts keep none.
    pub fn set_effects(&mut self, find: impl Fn((u32, u32)) -> Option<(std::sync::Arc<mc3_assets::prop::Effects>, Vec3)>) {
        for b in self.bodies.iter_mut().filter(|b| !b.part) {
            b.fx = find(b.key);
        }
    }

    /// The body keyed `key`'s type and its slot-3 sound (the effects' voice), when it has one.
    pub fn fx_voice(&self, key: (u32, u32)) -> Option<(usize, SoundDef)> {
        let b = self.bodies.iter().find(|b| b.key == key && !b.part)?;
        Some((b.ty, b.fx_sound.clone()?))
    }

    /// The activations with effects since the last call.
    pub fn take_fx(&mut self) -> Vec<FxEvent> {
        std::mem::take(&mut self.fx)
    }

    /// FUN_003889D0's tail (after the solve): a kind-3 archetype with +0x92 = 1 (the trees and the windows) sets its
    /// state +0x2F = 2, clears its enabled bit and leaves the level (vt+0x20 FUN_004E2288: unlinked, its active record
    /// freed at once by FUN_004E24D8, state 6, its id −1). Nothing meets it then until the props' reset adds it again
    /// (FUN_00388318 → vt+0x88). A tree is no longer drawn either (PCSX2, 2026-12-22: a Jetta at 20 m/s loses about
    /// 1.3 m/s to a San Diego tree, which is gone; a second pass meets nothing).
    pub fn hand_back(&mut self, world: &mut World) {
        let mut level = self.level.lock().unwrap();
        for b in self.bodies.iter_mut().filter(|b| b.tree && b.active && !b.broken) {
            b.last_at = world.physics.bodies.get(b.handle).map_or(b.last_at, |body| body.translation());
            world.physics.remove_body(b.handle);
            if let Some(r) = b.record.take() {
                level.leave(r);
            }
            b.active = false;
            b.sleep = None;
            b.held = None;
            b.broken = true;
            self.dirty = true;
        }
        for b in self.bodies.iter_mut().filter(|b| b.window && b.stays && b.active && !b.out) {
            let (t, r) = pose_of(b.placement_inv.inverse());
            if let Some(body) = world.physics.bodies.get_mut(b.handle) {
                b.last_at = body.translation();
                body.set_body_type(RigidBodyType::Fixed, true);
                body.set_position(Pose::from_parts(t, r), true);
                body.set_linvel(Vec3::ZERO, false);
                body.set_angvel(Vec3::ZERO, false);
            }
            set_enabled(world, b.handle, false);
            if let Some(r) = b.record.take() {
                level.leave(r);
            }
            b.active = false;
            b.moved = false;
            b.sleep = None;
            b.held = None;
            b.out = true;
        }
    }

    /// The props' reset FUN_003920C8 (DAT_00617F68) on the race props: the list at +8 (FUN_00393DF0, the race's lines
    /// in order; it runs before the library's), each object's vt+0x50 FUN_00388318: back at its placement (FUN_00388480
    /// from the packed instance, vt+0x54), enabled (+8 bit 7) and inactive in the level (state 2), its made break parts
    /// freed (FUN_0038B7F0) and its state +0x2F = 0; then the part pool FUN_00394010. The level's static objects
    /// (classes 5 / 6 / 19 / 20, vt+0x50 FUN_0038D608 alone) never move and are left. An R* logo (FUN_00397CB8) is
    /// disabled again after the reset when collected (its bit set), which every disabled logo is.
    pub fn reset_all(&mut self, world: &mut World) {
        self.reset_in(world, |_| true, false);
        self.level.lock().unwrap().clear_parts();
    }

    /// The same reset on the city library (library +4: FUN_00392C88 walks its 29 class lists from the last class down
    /// to class 0, each from its last instance down), after the race props'.
    pub fn reset_library(&mut self, world: &mut World) {
        self.reset_in(world, |_| true, true);
        self.level.lock().unwrap().clear_parts();
    }

    /// FUN_00388318 (vt+0x50 of the classes 9 / 10 / 23 / 24) on the props `pick` names: a junction's knocked lights
    /// put back when a race's signal event resets the controller (FUN_005071B0 → FUN_00507D58).
    pub fn reset_where(&mut self, world: &mut World, pick: impl Fn((u32, u32)) -> bool) {
        self.reset_in(world, pick, false);
    }

    /// FUN_00388318 on each picked body, in the body order or (`from_last`) from the last body down.
    fn reset_in(&mut self, world: &mut World, pick: impl Fn((u32, u32)) -> bool, from_last: bool) {
        let n = self.bodies.len();
        let order: Vec<usize> = if from_last { (0..n).rev().collect() } else { (0..n).collect() };
        let mut gone = vec![false; n];
        let mut level = self.level.lock().unwrap();
        for i in order {
            let b = &mut self.bodies[i];
            if !pick(b.key) {
                continue;
            }
            // A made part is freed (FUN_0038B7F0 → FUN_003940F8 → FUN_0038B5F0: out of the level, vt+0x20).
            if b.part {
                if let Some(r) = b.record.take() {
                    level.leave(r);
                }
                level.drop_part(b.id);
                if !b.broken {
                    world.physics.remove_body(b.handle);
                }
                gone[i] = true;
                continue;
            }
            if b.level_static || (b.logo.is_some() && b.broken) {
                continue;
            }
            let placement = b.placement_inv.inverse();
            if b.broken {
                let Some(arch) = self.archetypes.get(b.ty) else { continue };
                b.handle = insert_body(world, arch, placement, RigidBodyType::Fixed);
            } else if let Some(body) = world.physics.bodies.get_mut(b.handle) {
                let (t, r) = pose_of(placement);
                body.set_body_type(RigidBodyType::Fixed, true);
                body.set_position(Pose::from_parts(t, r), true);
                body.set_linvel(Vec3::ZERO, false);
                body.set_angvel(Vec3::ZERO, false);
            }
            set_groups(world, b.handle, inactive_groups());
            set_enabled(world, b.handle, true);
            // The level (FUN_00388318, the instance already at its placement): a body out of the level is added at its
            // cell's head (vt+0x88); an active one goes inactive there (vt+0x54 FUN_004E6C88 → vt+0xEC FUN_004E6CE0,
            // outside the step: its record freed at once); an inactive one is re-listed (vt+0x28 FUN_004E4A18 →
            // FUN_004E48A0) only when its cell changed.
            let relink = b.broken || b.out || b.record.is_some();
            if let Some(r) = b.record.take() {
                level.leave(r);
            }
            if let Some(arch) = self.archetypes.get(b.ty) {
                let cell = level_cell(placement.transform_point3(arch.cell_point()));
                if relink || cell != b.cell {
                    b.link = level_link();
                }
                b.cell = cell;
            }
            b.out = false;
            b.parts = b.all_parts.clone();
            self.hidden.extend(b.parts.iter().flat_map(|(_, i)| i.iter().copied()));
            b.broken = false;
            b.active = false;
            // A logo is drawn at its body from the start (it spins).
            b.moved = b.logo.is_some();
            b.sleep = None;
            b.held = None;
            b.stamp = 0.0;
        }
        drop(level);
        let mut k = 0;
        self.bodies.retain(|_| {
            k += 1;
            !gone[k - 1]
        });
        self.dirty = true;
    }

    /// The breakable windows' activations since the last call.
    pub fn take_window_hits(&mut self) -> Vec<WindowHit> {
        std::mem::take(&mut self.window_hits)
    }

    /// The activated props with effects (state +0x2F set: activated, not disabled or broken), each frame's input to
    /// FUN_00387F18's tail.
    pub fn fx_running(&self, world: &World) -> Vec<FxRunning> {
        self.bodies
            .iter()
            .filter(|b| b.moved && !b.broken && b.logo.is_none())
            .filter_map(|b| {
                b.fx.as_ref()?;
                let body = world.physics.bodies.get(b.handle)?;
                let since = since_activation(b.stamp, self.clock);
                Some(FxRunning { key: b.key, since, linvel: body.linvel(), angvel: body.angvel(), com: body.center_of_mass() })
            })
            .collect()
    }

    /// The pedestrians' obstacles (peds.rs `Peds::update`; GU-118): the type-4 objects the level's query FUN_00464E78
    /// can return (mask 0x0E: the active, inactive and state-3 tables, not the static one), each by its identity with
    /// its instance position (+0x34, the body's origin), the walker avoidance's size, the bound box's larger x / z
    /// extent (FUN_00468D60: (+4 → archetype) +0x0C → bound +0x08..+0x1C), and its place in the query's order (its
    /// cell, list and link). A body out of the level (broken, disabled or handed back) is not listed, but the table
    /// keeps a pointer it took until its next refill, which reads the object where it left the level.
    ///
    /// A break part is its pool entry (the table keeps the entry's phInst, entry +0x20, `part_entry_id`): a recycled
    /// entry reads the part that took it, and a part no longer in the pool gives nothing. A table that took a part
    /// whose entry a reset freed (FUN_0038B5F0 → FUN_004DEF50(entry +0x20, 0): no archetype) would make FUN_00468D60
    /// read the bound pointer from address 0x0C (0x3C1A8001 on PCSX2, a word of the kernel's TLB-refill handler) and
    /// then its box at that odd, unmapped address: an address error on the EE. The port leaves the record out instead
    /// (PC-only).
    pub fn ped_obstacles(&self, world: &World) -> Vec<crate::peds::TableProp> {
        let level = self.level.lock().unwrap();
        self.bodies
            .iter()
            .filter(|b| !b.level_static)
            .filter_map(|b| {
                let a = self.archetypes.get(b.ty)?;
                let size = (a.bound_max[0] - a.bound_min[0]).max(a.bound_max[2] - a.bound_min[2]);
                let id = if b.part { part_entry_id(level.part_entry(b.id)?) } else { b.id };
                let gone = b.broken || b.out;
                let at = if gone { b.last_at } else { world.physics.bodies.get(b.handle)?.translation() };
                Some(crate::peds::TableProp { id, at, size, cell: b.cell, listed: !gone, active: b.record.is_some(), link: b.link })
            })
            .collect()
    }

    /// The level cell of body `i` now: FUN_004E0980 lists an object by its bound's sphere centre +0x20 through the
    /// instance matrix (FUN_0046BCD0: the unaligned quad at bound +0x20, `mtsab a0, 0` with a0 = bound + 0x20).
    fn cell_now(&self, i: usize, world: &World) -> Option<(i32, i32)> {
        let b = self.bodies.get(i)?;
        let centre = self.archetypes.get(b.ty)?.cell_point();
        let body = world.physics.bodies.get(b.handle)?;
        Some(level_cell(*body.rotation() * centre + body.translation()))
    }

    /// The end of the level's step (vt+0x44 FUN_004E7218, after the contact callbacks; `Records::step_end`), over the
    /// level's iteration array +0x98: a deferred deactivation (+0x13) goes inactive at the head of its cell's list
    /// (vt+0xEC FUN_004E6CE0 → FUN_004E2E20); a record in list B (state 5, activated in the step) moves to list A's
    /// head (FUN_004E27C0, FUN_004E29B0); then an active record whose cell changed is re-linked at its new cell's head
    /// (FUN_004E4840 → FUN_004E28B8, FUN_004E29B0). Over every prop set at once: they share the level (`set_level`).
    pub fn settle(sets: &mut [&mut Props], world: &mut World) {
        Self::settle_with(sets, world, |_, _| {});
    }

    /// `settle`, with `other(record, end)` for the records no prop holds (the traffic's vehicles and loose parts).
    /// A prop whose sleep object deactivated it in the step goes inactive here: fixed where it froze.
    pub fn settle_with(sets: &mut [&mut Props], world: &mut World, mut other: impl FnMut(u32, StepEnd)) {
        let mut levels: Vec<Level> = Vec::new();
        for p in sets.iter() {
            if !levels.iter().any(|l| std::sync::Arc::ptr_eq(l, &p.level)) {
                levels.push(p.level.clone());
            }
        }
        let mut owners: HashMap<(usize, u32), (usize, usize)> = HashMap::new();
        for (s, p) in sets.iter().enumerate() {
            let l = levels.iter().position(|l| std::sync::Arc::ptr_eq(l, &p.level)).unwrap_or(0);
            for (i, b) in p.bodies.iter().enumerate() {
                if let Some(r) = b.record {
                    owners.insert((l, r), (s, i));
                }
            }
        }
        for (l, level) in levels.iter().enumerate() {
            let mut level = level.lock().unwrap();
            let mut offs: Vec<(usize, usize)> = Vec::new();
            level.step_end(|r, end| {
                let Some(&(s, i)) = owners.get(&(l, r)) else { return other(r, end) };
                let p = &mut *sets[s];
                let cell = p.cell_now(i, world);
                let b = &mut p.bodies[i];
                if end == StepEnd::Off {
                    b.record = None;
                    offs.push((s, i));
                }
                let Some(cell) = cell else { return };
                if end != StepEnd::Stays || cell != b.cell {
                    b.link = level_link();
                    b.cell = cell;
                }
            });
            for (s, i) in offs {
                let p = &mut *sets[s];
                let gravity = p.archetypes.get(p.bodies[i].ty).map_or(1.0, |a| a.gravity);
                let b = &mut p.bodies[i];
                if b.part
                    && let Some(e) = level.part_entry(b.id)
                {
                    level.set_part_record(e, None);
                }
                if !b.active {
                    continue;
                }
                b.active = false;
                b.sleep = None;
                b.held = None;
                if let Some(body) = world.physics.bodies.get_mut(b.handle) {
                    body.set_gravity_scale(gravity, false);
                    body.set_body_type(RigidBodyType::Fixed, true);
                }
                set_groups(world, b.handle, inactive_groups());
            }
        }
    }

    /// Removes the bodies (and their colliders) from `world`.
    /// Whether `h` is one of the prop bodies (object type 4 for the contact callbacks).
    pub fn len(&self) -> usize {
        self.bodies.len()
    }

    pub fn contains(&self, h: RigidBodyHandle) -> bool {
        self.bodies.iter().any(|b| b.handle == h)
    }

    pub fn remove(self, world: &mut World) {
        for b in self.bodies.into_iter().filter(|b| !b.broken) {
            world.physics.remove_body(b.handle);
        }
    }

    /// Before a step (the world's pre-update FUN_004E9820, the sleep loop): each active prop's sleep object updates
    /// (FUN_004F27F0). Freezing stops the body (FUN_00578B50) and leaves it out of the integration, here a fixed body;
    /// a frozen body that is no longer quiet wakes (dynamic again); after 120 quiet frozen steps the level puts it
    /// back to inactive (level vt+0xEC FUN_004E6CE0, deferred to FUN_004E7218; the prop's vt+0x54 is empty), so it
    /// can be activated again.
    ///
    /// The sleep test's velocity change is what the game's next integration adds: the forces since the last one
    /// (gravity, FUN_004DB7C8, and damping, FUN_004DB818, both added right after an integration) × dt plus the
    /// contact impulses the collision phase accumulated (+0xA8, via the instance's vt+0x24 → body vt+0x30), / mass. A
    /// frozen body is not integrated or pre-updated, so its velocity and spin stay 0 and its change is the contact
    /// impulses alone. The impulses are the last Rapier step's on the body (GU-78: the game's are this step's
    /// collision at the integrated pose; Rapier solves contacts inside its step). After the test each awake damping
    /// body takes FUN_004DB818's force and torque for the coming step.
    pub fn pre_step(&mut self, world: &mut World) {
        let dt = world.physics.integration_parameters.dt;
        let g = world.physics.gravity;
        let pushed = std::mem::take(&mut self.frozen_push);
        let mut level = self.level.lock().unwrap();
        for (i, b) in self.bodies.iter_mut().enumerate().filter(|(_, b)| b.active) {
            let Some(sleep) = &mut b.sleep else { continue };
            let Some(arch) = self.archetypes.get(b.ty) else { continue };
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let mass = arch.mass.max(1e-6);
            let (j, mut jw) = contact_impulse(world, body, body.center_of_mass());
            let frozen = sleep.state == 0;
            let (v, w, dv) = if frozen {
                let (f, t) = pushed.get(&i).copied().unwrap_or_default();
                jw += t * dt;
                (Vec3::ZERO, Vec3::ZERO, (j + f * dt) / mass)
            } else {
                let (v, w) = (body.linvel(), body.angvel());
                let drag = arch.damping.as_ref().map_or(Vec3::ZERO, |d| d.forces(mass, Vec3::from(arch.inertia), *body.rotation(), v, w, dt).0);
                (v, w, ((g * arch.gravity * mass + drag) * dt + j) / mass)
            };
            let action = sleep.update(v, w, dv, j / mass, Vec3::ZERO, Sleep::pose(body));
            let r = *body.rotation();
            let pose = *body.position();
            let groups = match action {
                SleepAction::None => None,
                SleepAction::Freeze => Some(frozen_groups(arch.queries_frozen)),
                SleepAction::Wake => Some(awake_groups()),
                SleepAction::Deactivate => b.record.is_none().then(inactive_groups),
            };
            let awake = b.sleep.as_ref().is_some_and(|s| s.state == 1);
            let Some(body) = world.physics.bodies.get_mut(b.handle) else { continue };
            match action {
                SleepAction::None => {}
                SleepAction::Freeze => {
                    // Stopped (FUN_00578B50) and no longer integrated or pre-updated (no gravity or damping), but
                    // still in the contact solve with its mass (FUN_004DCFB8 → body vt+0x3C for any active record):
                    // a dynamic body held at this pose after each step (`hold`).
                    body.set_linvel(Vec3::ZERO, false);
                    body.set_angvel(Vec3::ZERO, false);
                    body.set_gravity_scale(0.0, false);
                    body.reset_forces(false);
                    body.reset_torques(false);
                    b.held = Some(pose);
                }
                SleepAction::Wake => {
                    // Integrated again from rest with the impulses: momentum j, angular momentum jw (world inertia
                    // from the archetype's body-frame diagonal).
                    let inertia = Vec3::from(arch.inertia).max(Vec3::splat(1e-6));
                    body.set_gravity_scale(arch.gravity, false);
                    body.set_linvel(dv, true);
                    body.set_angvel(r * ((r.inverse() * jw) / inertia), true);
                    b.held = None;
                }
                SleepAction::Deactivate => match b.record {
                    // FUN_004E9820's sleep pass runs after vt+0x40 set +9, so vt+0xEC only defers it (+0x13): the
                    // record stays active, frozen in the solve and not integrated (its sleep state 2), until the step's
                    // end frees it and links it inactive (`settle`).
                    Some(r) => level.defer(r),
                    None => {
                        body.set_gravity_scale(arch.gravity, false);
                        body.set_body_type(RigidBodyType::Fixed, true);
                        b.active = false;
                        b.sleep = None;
                        b.held = None;
                    }
                },
            }
            if let Some(d) = arch.damping.as_ref().filter(|_| awake) {
                let (f, t) = d.forces(mass, Vec3::from(arch.inertia), r, body.linvel(), body.angvel(), dt);
                body.reset_forces(false);
                body.reset_torques(false);
                body.add_force(f, true);
                body.add_torque(t, true);
            }
            if let Some(g) = groups {
                set_groups(world, b.handle, g);
            }
        }
    }

    /// After the step(s): every frozen prop back at its frozen pose and at rest (not integrated; its contact impulses
    /// stay on the narrow phase for the next sleep test).
    pub fn hold(&self, world: &mut World) {
        for b in &self.bodies {
            let Some(pose) = b.held else { continue };
            if let Some(body) = world.physics.bodies.get_mut(b.handle) {
                body.set_position(pose, false);
                body.set_linvel(Vec3::ZERO, false);
                body.set_angvel(Vec3::ZERO, false);
            }
        }
    }

    /// After a step: activates every inactive prop whose summed contact impulse with one other body exceeds its
    /// threshold (FUN_004DF520 per contact list, i.e. per object pair). Returns true when one did, so the caller
    /// runs the step again from the saved states with it dynamic (the game's re-solve FUN_004EB360).
    ///
    /// `players` are the local players' car positions: the base activation FUN_00388FB0 first asks FUN_0038EFD0
    /// whether one is within √(DAT_00617F68 +0x90) = 150 m in x / z (22500, FUN_003920C8); with none the prop is
    /// disabled instead (+8 bit 7 cleared, state +0x2F = 2, out of the prop manager's cells and the level,
    /// FUN_004DFC80; no active record, no sound), unless its type's +0x60 is set.
    pub fn activate(&mut self, world: &mut World, players: &[Vec3]) -> bool {
        let mut any = false;
        // A tree or window activated here leaves the level after the step (`hand_back`).
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !b.can_activate() {
                continue;
            }
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let per_body = pair_impulses(world, body);
            let Some(j) = per_body.iter().map(|(_, j)| j.length()).find(|&j| b.threshold < j && 1e-3 < j) else { continue };
            log::debug!("prop {:?} activated: pair impulse {j:.0} > {:.0} N·s", b.handle, b.threshold);
            // The striking body: the pair's other object (FUN_004A1AF8 / FUN_004A1B28), its velocity +0x40, and the
            // contact list's point.
            let other = per_body.iter().find(|(_, j)| b.threshold < j.length()).and_then(|(o, _)| *o);
            let velocity = other.and_then(|h| world.physics.bodies.get(h)).map_or(Vec3::ZERO, |o| o.linvel());
            let point = if b.window { first_contact(world, body, other) } else { None };
            self.activate_body(i, world, players, velocity, point, None, true);
            any = true;
        }
        any
    }

    /// The activation of body `i` (the prop's vt+0x70 past the threshold, then FUN_00388FB0) struck by a body of
    /// velocity `velocity` with the contact list's `point`, or by a blast centred at `blast`.
    /// `in_step`: the activation runs inside the level's step (a contact pair or a blast, FUN_004EACC0) rather than
    /// before it (a tyre's push from the car update, FUN_004F2218 → FUN_004F1E88).
    #[allow(clippy::too_many_arguments)]
    fn activate_body(&mut self, i: usize, world: &mut World, players: &[Vec3], velocity: Vec3, point: Option<Vec3>, blast: Option<Vec3>, in_step: bool) {
        let b = &mut self.bodies[i];
        let Some(body) = world.physics.bodies.get(b.handle) else { return };
        b.moved = true;
        b.active = true;
        // An R* logo's vt+0x74 FUN_00397EC8 collects it before the base activation FUN_00388FB0, on every
        // activation: a logo its sleep object put back (state 2) and hit again plays the effect, the sound and the
        // splash again, while FUN_004C9468 leaves a set bit (and its statistics) alone (`KnowledgeBase::collect`).
        let p = body.translation();
        if let Some(bit) = b.logo {
            self.logos.push((bit, p));
        }
        if b.near_check && !players.iter().any(|q| (q.x - p.x).powi(2) + (q.z - p.z).powi(2) < ACTIVATION_RANGE2) {
            log::debug!("prop {:?} disabled: no player within 150 m", b.handle);
            // Out of the level (vt+0x1C FUN_004E2210 → vt+0x20) with no active record.
            b.last_at = p;
            world.physics.remove_body(b.handle);
            b.broken = true;
            b.active = false;
            self.dirty = true;
            return;
        }
        // The active record (vt+0x60 → level vt+0x104 FUN_004E6DD8 → FUN_004E29B0): into list B within the step
        // (level +9), moved to list A at its end; before the step straight to list A's head in its cell.
        // A record its sleep object deactivated in this step stays active until the step's end (`settle`), so it is
        // never activated here: the pair handler's FUN_004EB558 finds its record (FUN_004E0098, state 1) and treats it
        // as active, and vt+0xD0 FUN_004E71B0 does nothing for a state-1 object.
        if b.record.is_none() {
            let mut level = self.level.lock().unwrap();
            let r = level.enter(in_step);
            b.record = Some(r);
            if b.part
                && let Some(e) = level.part_entry(b.id)
            {
                level.set_part_record(e, Some(r));
            }
            drop(level);
            if !in_step {
                b.link = level_link();
                b.cell = level_cell(body.position().transform_point(self.archetypes.get(b.ty).map_or(Vec3::ZERO, |a| a.cell_point())));
            }
        }
        // FUN_00388FB0 → FUN_003887D8: the type's first sound record's voice plays at the prop (its matrix +0x24,
        // the placement still), in the sound manager's group +0x24 (5, `Impacts`).
        if let Some(def) = &b.sound {
            self.sounds.push(SoundEvent { ty: b.ty, def: def.clone(), position: body.translation(), restart: true, stop: false, tone: None });
            self.armed.insert(b.ty);
        }
        // FUN_00388FB0: the state +0x2F = 1 and the stamp +0x2C = clock · 30, then the effects object's parts.
        b.stamp = self.clock;
        if let Some((fx, origin)) = &b.fx {
            self.fx.push(FxEvent { ty: b.ty, effects: fx.clone(), rows: rows_of(body), origin: *origin, hit_v: velocity, voice: b.fx_sound.clone() });
        }
        // With the type's +0x60: the window object (FUN_001C2E68) takes the striking body's velocity and the
        // contact list's point (or the blast's centre), then shatters (FUN_001C3290).
        if b.window {
            self.window_hits.push(WindowHit { key: b.key, rows: rows_of(body), velocity, point, clock: self.clock, blast });
        }
        // The new active record's sleep object starts awake with the body's pose (FUN_004F26F8 → FUN_004F2748).
        b.sleep = Some(Sleep::new(Sleep::pose(body)));
        if let Some(body) = world.physics.bodies.get_mut(b.handle) {
            body.set_body_type(RigidBodyType::Dynamic, true);
        }
        // Active: it collides with the world and other props too.
        set_groups(world, b.handle, awake_groups());
    }

    /// The wheels' pushes on the inactive props they stand on, before the step (FUN_004F1E88 → FUN_004EAFA0): past its
    /// threshold a prop activates, as by a contact, and takes the rest of the impulse.
    pub fn wheel_push(&mut self, world: &mut World, pushes: &[crate::vehicle::WheelPush], players: &[Vec3]) {
        for p in pushes {
            let Some(i) = self.bodies.iter().position(|b| b.handle == p.body && b.can_activate()) else { continue };
            let Some(rest) = p.past(self.bodies[i].threshold) else { continue };
            log::debug!("prop {:?} activated by a wheel: {:.0} N·s", p.body, p.impulse.length());
            self.activate_body(i, world, players, Vec3::ZERO, Some(p.at), None, false);
            if let Some(b) = world.physics.bodies.get_mut(p.body) {
                b.apply_impulse_at_point(rest, p.at, true);
            }
        }
    }

    /// The blasts against the props, before the step (F-17, damage.md "The other pair tests"): each live blast's
    /// force contacts on each prop's shapes (`explosion::forces`). An inactive prop activates when the pair's summed
    /// impulse, the forces × `dt` (FUN_004A2D60 for force contacts), exceeds its threshold (FUN_004DF520), as by a
    /// contact (the blast's own velocity is 0; a window takes the blast's case). Every awake active prop then takes
    /// −F at each contact point for this step (FUN_004DDE20), taken back by [`Self::unblast`] after it.
    pub fn blast(&mut self, world: &mut World, blasts: &crate::explosion::Explosions, dt: f32, players: &[Vec3]) {
        self.blasted.clear();
        if blasts.live_blasts().next().is_none() {
            return;
        }
        for i in 0..self.bodies.len() {
            if self.bodies[i].broken {
                continue;
            }
            let (handle, ty) = (self.bodies[i].handle, self.bodies[i].ty);
            let Some(shapes) = self.blast_shapes.get(ty) else { continue };
            let Some(body) = world.physics.bodies.get(handle) else { continue };
            let pose = Mat4::from_rotation_translation(*body.rotation(), body.translation());
            let pairs: Vec<(Vec3, Vec<(Vec3, Vec3)>)> = blasts
                .live_blasts()
                .map(|blast| (blast.centre, shapes.iter().flat_map(|s| s.forces(blast, pose)).collect::<Vec<_>>()))
                .filter(|(_, c)| !c.is_empty())
                .collect();
            if pairs.is_empty() {
                continue;
            }
            for (centre, contacts) in &pairs {
                let b = &self.bodies[i];
                if !b.active && b.can_activate() {
                    let j = contacts.iter().map(|(_, f)| *f).sum::<Vec3>() * dt;
                    if b.threshold < j.length() && 1e-3 < j.length() {
                        log::debug!("prop {:?} activated by a blast: {:.0} > {:.0} N·s", b.handle, j.length(), b.threshold);
                        self.activate_body(i, world, players, Vec3::ZERO, None, Some(*centre), true);
                    }
                }
            }
            let b = &self.bodies[i];
            if !b.active {
                continue;
            }
            let frozen = b.held.is_some();
            let Some(body) = world.physics.bodies.get_mut(handle) else { continue };
            let com = body.center_of_mass();
            let (mut force, mut torque) = (Vec3::ZERO, Vec3::ZERO);
            for (at, f) in pairs.iter().flat_map(|(_, c)| c) {
                force -= *f;
                torque += (*at - com).cross(-*f);
            }
            if frozen {
                self.frozen_push.insert(i, (force, torque));
                continue;
            }
            body.add_force(force, true);
            body.add_torque(torque, true);
            self.blasted.push((handle, force, torque));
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

    /// After a step (the contact lists' post-solve callback vt+0x4C, FUN_003889D0): for each prop whose type is armed
    /// and has a slot-1 sound, a contact pair whose summed impulse on the prop reaches the record's threshold +0x0C
    /// plays that sound, unless the other body is a car (archetype TypeFlags 8, the player set-up 0x50C06C, or 4, the
    /// AI's 0x416798: `cars`).
    pub fn contact_sounds(&mut self, world: &World, cars: &[RigidBodyHandle]) {
        for b in self.bodies.iter_mut().filter(|b| !b.broken) {
            if b.part {
                b.part_sounds(world, cars, &mut self.sounds);
                continue;
            }
            // FUN_001BB508 → FUN_00388678, before that callback: an activated prop against the world itself, the pitch
            // falling from 1.5 to 1 between 1000 and 2000 N·s, whatever the record's threshold.
            if let Some(def) = b.hit_sound.as_ref().filter(|_| b.active)
                && let Some(body) = world.physics.bodies.get(b.handle)
            {
                for (_, j) in pair_impulses(world, body).into_iter().filter(|(o, j)| o.is_none() && 1000.0 < j.length()) {
                    let pitch = 1.5 - 0.5 * ((j.length() - 1000.0) * 0.001).min(1.0);
                    self.sounds.push(SoundEvent { ty: b.ty, def: def.clone(), position: body.translation(), restart: false, stop: false, tone: Some(Tone::Pitch(pitch)) });
                }
            }
            let Some(def) = b.hit_sound.as_ref().filter(|_| self.armed.contains(&b.ty)) else { continue };
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let hit = pair_impulses(world, body).into_iter().any(|(other, j)| !other.is_some_and(|h| cars.contains(&h)) && def.threshold <= j.length());
            if hit {
                self.sounds.push(SoundEvent { ty: b.ty, def: def.clone(), position: body.translation(), restart: false, stop: false, tone: None });
            }
        }
    }

    /// FUN_003889D0's statistic: how many contacts a local player's car (`cars`) has with active props of the classes
    /// 9..12 and 23..26.
    pub fn player_hits(&self, world: &World, cars: &[RigidBodyHandle]) -> usize {
        self.bodies
            .iter()
            .filter(|b| b.active && !b.broken && matches!(b.key.0, 9..=12 | 23..=26))
            .filter_map(|b| world.physics.bodies.get(b.handle))
            .map(|b| pair_impulses(world, b).iter().filter(|(o, _)| o.is_some_and(|h| cars.contains(&h))).count())
            .sum()
    }

    /// The R* logos' vt+0x44 FUN_003980C0: each frame the logo's matrix turns about y by the frame step
    /// (FUN_0023F0F8(DAT_00618E20): rows (c, 0, −s), (0, 1, 0), (s, 0, c), one radian a second) and is set back
    /// (vt+0x54), active or not.
    pub fn spin_logos(&mut self, world: &mut World, dt: f32) {
        let turn = Quat::from_rotation_y(dt);
        for b in self.bodies.iter().filter(|b| b.logo.is_some()) {
            let Some(body) = world.physics.bodies.get_mut(b.handle) else { continue };
            // FUN_0023E810: M = M · R on the row-vector rows, so each axis turns about the world y (R · q).
            let r = turn * *body.rotation();
            body.set_rotation(r, true);
        }
    }

    /// The R* logo bits collected since the last call, with their positions.
    pub fn take_logos(&mut self) -> Vec<(u32, Vec3)> {
        std::mem::take(&mut self.logos)
    }

    /// The sounds since the last call.
    pub fn take_sounds(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.sounds)
    }

    /// The city's instance transforms with every prop that has moved at its body's pose, or None while none has.
    /// A prop that was knocked over keeps its pose after it falls asleep again.
    /// The moved props' world transforms relative to their placements (`pose · placement⁻¹`), by (class, index).
    pub fn moved(&self, world: &World) -> std::collections::HashMap<(u32, u32), Mat4> {
        self.bodies
            .iter()
            .filter(|b| b.moved && !b.broken && !b.part)
            .map(|b| {
                let body = &world.physics.bodies[b.handle];
                (b.key, Mat4::from_rotation_translation(*body.rotation(), body.translation()) * b.placement_inv)
            })
            .collect()
    }

    /// Hidden break parts and broken parents are drawn at a zero matrix.
    pub fn update(&mut self, world: &mut World) -> Option<Vec<Mat4>> {
        let mut out: Option<Vec<Mat4>> = None;
        if std::mem::take(&mut self.dirty) {
            out = Some(self.base());
        }
        for b in &mut self.bodies {
            if b.broken {
                continue;
            }
            // Class 19 stays fixed in the solver, but the garage animation moves its collision
            // geometry with the mesh. Apply the absolute displacement from rest, never accumulate it.
            if b.key.0 == 19 && let Some(delta) = self.animated.get(&b.key) {
                let (t, r) = pose_of(*delta * b.placement_inv.inverse());
                let pose = Pose::from_parts(t, r);
                let body = &mut world.physics.bodies[b.handle];
                if body.position() != &pose {
                    body.set_position(pose, false);
                }
            }
            if !b.moved {
                continue;
            }
            let body = &world.physics.bodies[b.handle];
            let pose = Mat4::from_rotation_translation(*body.rotation(), body.translation());
            let list = out.get_or_insert_with(|| {
                let mut l = self.rest.clone();
                for &i in &self.hidden {
                    l[i] = Mat4::ZERO;
                }
                l
            });
            for &i in &b.instances {
                list[i] = pose * b.placement_inv * self.rest[i];
            }
        }
        if !self.animated.is_empty() {
            let list = out.get_or_insert_with(|| {
                let mut l = self.rest.clone();
                for &i in &self.hidden {
                    l[i] = Mat4::ZERO;
                }
                l
            });
            let taken: std::collections::HashSet<(u32, u32)> = self.bodies.iter().filter(|b| b.moved || b.broken).map(|b| b.key).collect();
            for (key, m) in &self.animated {
                if taken.contains(key) {
                    continue;
                }
                for &i in self.keyed.get(key).into_iter().flatten() {
                    list[i] = *m * self.rest[i];
                }
            }
        }
        if let Some(list) = &mut out {
            for b in self.bodies.iter().filter(|b| b.broken) {
                for &i in &b.instances {
                    list[i] = Mat4::ZERO;
                }
            }
        }
        out
    }

    fn base(&self) -> Vec<Mat4> {
        let mut l = self.rest.clone();
        for &i in &self.hidden {
            l[i] = Mat4::ZERO;
        }
        l
    }

    /// After the solve (the post-solve callback vt+0x4C, FUN_003889D0): an active prop with break parts (classes
    /// 9 / 10 / 11 / 23 / 24, instance +0x2E ≠ 0) that has a contact list breaks. The list's summed impulse J on it
    /// and its torque Σ (pₖ − centre of mass) × jₖ (FUN_004A3B30 / FUN_004DEC28) are added to its momenta and applied
    /// at once (FUN_0057AC80 / FUN_0057AF60 → FUN_00579418); each part (FUN_0038B760) is placed at the parent's matrix
    /// moved by its offset and added active (FUN_004DF788, level vt+0x78) with the parent's velocity at the part's
    /// origin, v + ω × (origin − centre of mass), and its spin ω (FUN_004DFA48 / FUN_004DFB78); the parent leaves
    /// the level (vt+0x1C). The parts are added straight to the active list, not through the activation callback, so
    /// no activation sound plays. Within the step each part's record goes to list B in the part order, the parent's
    /// record is freed after them (`Records`). Each part takes an entry of the library's 16-part pool (FUN_00394078),
    /// recycling the oldest part in use when all are (FUN_003940F8 → FUN_0038B5F0: it leaves the level), whichever
    /// prop set holds it. Returns whether one broke.
    pub fn break_parts(&mut self, world: &mut World) -> bool {
        let mut made: Vec<Body> = Vec::new();
        let level = self.level.clone();
        let mut level = level.lock().unwrap();
        let mut evicted: Vec<u64> = Vec::new();
        for b in self.bodies.iter_mut().filter(|b| b.active && !b.broken && !b.parts.is_empty()) {
            let Some(body) = world.physics.bodies.get(b.handle) else { continue };
            let com = body.center_of_mass();
            let Some((j, torque)) = first_pair_impulse(world, body, com) else { continue };
            let Some(body) = world.physics.bodies.get_mut(b.handle) else { continue };
            body.apply_impulse(j, true);
            body.apply_torque_impulse(torque, true);
            let (v, w) = (body.linvel(), body.angvel());
            let pose = Mat4::from_rotation_translation(*body.rotation(), body.translation());
            log::debug!("prop {:?} broke into {} parts", b.key, b.parts.len());
            // FUN_0038B760 makes every part first (each FUN_00394078: a pool entry, a recycled one leaving the level
            // at once), then FUN_004DF788 adds them to the level in the part order.
            let ids: Vec<(u64, usize)> = b
                .parts
                .iter()
                .map(|_| {
                    let id = body_id();
                    let (e, old) = level.take_part(id);
                    evicted.extend(old);
                    (id, e)
                })
                .collect();
            for ((part, instances), (id, entry)) in b.parts.drain(..).zip(ids) {
                let arch = &self.archetypes[part.archetype];
                let offset = Mat4::from_translation(Vec3::from(part.offset));
                let placement = pose * offset;
                let handle = insert_body(world, arch, placement, RigidBodyType::Dynamic);
                set_groups(world, handle, awake_groups());
                let origin = placement.w_axis.truncate();
                if let Some(pb) = world.physics.bodies.get_mut(handle) {
                    pb.set_linvel(v + w.cross(origin - com), true);
                    pb.set_angvel(w, true);
                }
                let pb = &world.physics.bodies[handle];
                for i in &instances {
                    self.hidden.remove(i);
                }
                let record = level.enter(true);
                level.set_part_record(entry, Some(record));
                made.push(Body {
                    handle,
                    key: b.key,
                    // The part's rest placement: the parent's placement moved by the offset.
                    placement_inv: offset.inverse() * b.placement_inv,
                    instances,
                    moved: true,
                    active: true,
                    sleep: Some(Sleep::new(Sleep::pose(pb))),
                    held: None,
                    stays: false,
                    tree: false,
                    threshold: arch.activation * arch.mass.max(0.0).sqrt(),
                    ty: part.archetype,
                    sound: arch.sounds.iter().find(|s| s.slot == 0).cloned(),
                    hit_sound: arch.sounds.iter().find(|s| s.slot == 1).cloned(),
                    bounce: arch.sounds.iter().find(|s| s.slot == BOUNCE_SLOT).cloned(),
                    hits: 0,
                    parts: Vec::new(),
                    all_parts: Vec::new(),
                    broken: false,
                    part: true,
                    level_static: false,
                    logo: None,
                    near_check: false,
                    fx: None,
                    fx_sound: None,
                    stamp: 0.0,
                    window: false,
                    // A part enters the level active in the step (list B), linked at its end in the order made.
                    cell: level_cell(placement.transform_point3(arch.cell_point())),
                    link: 0,
                    record: Some(record),
                    out: false,
                    id,
                    last_at: origin,
                });
            }
            b.last_at = world.physics.bodies.get(b.handle).map_or(b.last_at, |body| body.translation());
            world.physics.remove_body(b.handle);
            if let Some(r) = b.record.take() {
                level.leave(r);
            }
            b.broken = true;
            b.active = false;
            b.sleep = None;
        }
        let any = !made.is_empty();
        self.bodies.extend(made);
        self.dirty |= any;
        level.evicted.extend(evicted);
        drop(level);
        self.drop_evicted(world);
        any
    }

    /// This set's break parts with their positions.
    pub fn part_positions(&self, world: &World) -> Vec<(u64, Vec3)> {
        self.bodies.iter().filter(|b| b.part && !b.broken).filter_map(|b| Some((b.id, world.physics.bodies.get(b.handle)?.translation()))).collect()
    }

    /// FUN_00394190, each frame (FUN_00392190): of the parts more than 200 m in x / z from every local player the
    /// oldest goes back to the pool; `drop_evicted` then removes it. `parts` are every set's.
    pub fn free_far_part(&self, parts: &[(u64, Vec3)], players: &[Vec3]) {
        let near = |p: Vec3| players.iter().any(|c| (c.x - p.x).powi(2) + (c.z - p.z).powi(2) < 40000.0);
        self.level.lock().unwrap().free_oldest(|id| parts.iter().any(|&(i, p)| i == id && !near(p)));
    }

    /// Removes this set's break parts the pool recycled (FUN_0038B5F0: unfiled from the manager, out of the level
    /// with vt+0x20, its type cleared): no longer drawn or met. The walkers' table keeps the entry, which now holds the
    /// new part (`ped_obstacles`).
    pub fn drop_evicted(&mut self, world: &mut World) {
        let mut level = self.level.lock().unwrap();
        if level.evicted.is_empty() {
            return;
        }
        for b in self.bodies.iter_mut().filter(|b| b.part && !b.broken) {
            if !level.evicted.remove(&b.id) {
                continue;
            }
            if let Some(body) = world.physics.bodies.get(b.handle) {
                b.last_at = body.translation();
            }
            world.physics.remove_body(b.handle);
            // Its record went when the pool recycled its entry (`Records::take_part`).
            b.record = None;
            self.hidden.extend(b.instances.iter().copied());
            b.broken = true;
            b.active = false;
            b.moved = false;
            b.sleep = None;
            b.held = None;
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_and_hull_colliders() {
        let id = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 3.5, 0.0, 1.0];
        let cap = Shape { kind: 1, matrix: id, radius: 0.15, length: 7.0, vertices: vec![], polygons: vec![], surface: None, normals: vec![], areas: vec![] };
        let c = collider(&cap).unwrap().build();
        let aabb = c.compute_aabb();
        assert!((aabb.maxs.y - 7.15).abs() < 1e-4 && (aabb.mins.y + 0.15).abs() < 1e-4);
        let hull = Shape { kind: 3, matrix: id, radius: 0.0, length: 0.0, vertices: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], polygons: vec![], surface: None, normals: vec![], areas: vec![] };
        assert!(collider(&hull).is_some());
        assert!(collider(&Shape { kind: 9, ..hull }).is_none());
    }

    #[test]
    fn elasticity_tag_keeps_the_surface_index() {
        let d = 3u128 | elasticity_tag(0.2);
        assert_eq!(d as usize, 3);
        assert_eq!(elasticity_of(d), Some(0.2));
        assert_eq!(elasticity_of(3), None);
        assert_eq!(elasticity_of(elasticity_tag(0.0)), Some(0.0));
    }

    /// A ball dropped on a fixed prop collider: multiply-combined with `prop.physicst`'s elasticity 0 it stops dead,
    /// with a street light's +0x94 override it bounces.
    #[test]
    fn a_light_overrides_the_contact_elasticity() {
        fn bounce(tag: Option<f32>) -> f32 {
            let mut w = PhysicsWorld::new();
            let floor = ColliderBuilder::cuboid(5.0, 0.5, 5.0)
                .restitution(0.0)
                .friction_combine_rule(CoefficientCombineRule::Multiply)
                .restitution_combine_rule(CoefficientCombineRule::Multiply);
            let floor = match tag {
                Some(e) => floor.user_data(elasticity_tag(e)).active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS),
                None => floor,
            };
            w.insert_collider(floor, None);
            let ball = w.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(0.0, 3.0, 0.0)));
            w.insert_collider(ColliderBuilder::ball(0.5).restitution(0.9), Some(ball));
            let mut up = 0.0f32;
            for _ in 0..240 {
                w.step_with_events(&ContactHooks::default(), &());
                up = up.max(w.bodies[ball].linvel().y);
            }
            up
        }
        assert!(bounce(None) < 0.5, "prop elasticity 0 multiplies to no bounce");
        assert!(bounce(Some(0.2)) > 0.5, "the 0.2 override bounces");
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
    fn the_level_lists_props_by_cell_then_active_then_newest() {
        let mut world = World::flat();
        let corners: Vec<serde_json::Value> = crate::explosion::BOX_CORNERS.iter().map(|c| serde_json::json!([c[0], c[1] + 0.5, c[2]])).collect();
        let at = |x: f32| serde_json::json!({"archetype":0,"class":9,"index":x as u32,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,x,0,0,1]});
        let json = serde_json::json!({"archetypes":[{"name":"crate","kind":1,"mass":50,"inertia":[4,4,4],
            "shapes":[{"type":2,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"vertices":corners}]}],
            "bodies":[at(10.0), at(20.0), at(60.0)]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        let order = |props: &Props, world: &World| {
            let ids = crate::peds::table_order(&props.ped_obstacles(world), Vec3::new(32.0, 0.0, 0.0));
            ids.iter().map(|id| props.bodies.iter().position(|b| b.id == *id).unwrap()).collect::<Vec<_>>()
        };
        // Loaded in file order, each at its cell's head: cell (0, 0) newest first, then cell (0, 1).
        assert_eq!(props.bodies.iter().map(|b| b.cell).collect::<Vec<_>>(), [(0, 0), (0, 0), (0, 1)]);
        assert_eq!(order(&props, &world), [1, 0, 2]);
        // Two activations in one step: list A at the step's end in activation order, so the later one is in front.
        props.activate_body(1, &mut world, &[Vec3::ZERO], Vec3::ZERO, None, None, true);
        props.activate_body(0, &mut world, &[Vec3::ZERO], Vec3::ZERO, None, None, true);
        Props::settle(&mut [&mut props], &mut world);
        assert_eq!(order(&props, &world), [0, 1, 2]);
        // An active body moved to the next cell is re-listed there, still ahead of the inactive one.
        let h = props.bodies[0].handle;
        world.physics.bodies.get_mut(h).unwrap().set_translation(Vec3::new(55.0, 0.0, 0.0), false);
        Props::settle(&mut [&mut props], &mut world);
        assert_eq!(props.bodies[0].cell, (0, 1));
        assert_eq!(order(&props, &world), [1, 0, 2]);
        // The reset lists the active ones inactive at their placements' heads (the later reset in front) and leaves
        // an unmoved inactive one where it was.
        let link = props.bodies[2].link;
        props.reset_all(&mut world);
        assert_eq!(props.bodies[2].link, link);
        assert_eq!(order(&props, &world), [1, 0, 2]);
        assert!(props.bodies[1].link > props.bodies[0].link && props.bodies[0].link > link);
        // The library's reset runs from its last instance down: the first instance ends in front.
        props.activate_body(0, &mut world, &[Vec3::ZERO], Vec3::ZERO, None, None, false);
        props.activate_body(1, &mut world, &[Vec3::ZERO], Vec3::ZERO, None, None, false);
        props.reset_library(&mut world);
        assert!(props.bodies[0].link > props.bodies[1].link);
        assert_eq!(order(&props, &world), [0, 1, 2]);
        // An activation before the step (a tyre's push) is at list A's head at once.
        props.activate_body(1, &mut world, &[Vec3::ZERO], Vec3::ZERO, None, None, false);
        assert_eq!(order(&props, &world), [1, 0, 2]);
    }

    #[test]
    fn a_prop_its_sleep_deactivated_stays_active_until_the_step_end() {
        let mut world = World::flat();
        let corners: Vec<serde_json::Value> = crate::explosion::BOX_CORNERS.iter().map(|c| serde_json::json!([c[0], c[1] + 0.5, c[2]])).collect();
        let json = serde_json::json!({"archetypes":[{"name":"crate","kind":1,"mass":50,"inertia":[4,4,4],
            "shapes":[{"type":2,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"vertices":corners}]}],
            "bodies":[{"archetype":0,"class":9,"index":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        props.activate_body(0, &mut world, &[Vec3::ZERO], Vec3::ZERO, None, None, false);
        let r = props.bodies[0].record.unwrap();
        // The sleep pass defers it (+0x13): still active, so no contact or push activates it again.
        props.level.lock().unwrap().start_step();
        props.level.lock().unwrap().defer(r);
        assert!(props.bodies[0].active && !props.bodies[0].can_activate());
        props.activate_body(0, &mut world, &[Vec3::ZERO], Vec3::ZERO, None, None, true);
        assert_eq!(props.bodies[0].record, Some(r));
        // The step's end frees the record and fixes the body where it is.
        Props::settle(&mut [&mut props], &mut world);
        let b = &props.bodies[0];
        assert!(!b.active && b.record.is_none() && b.sleep.is_none());
        assert!(world.physics.bodies[b.handle].is_fixed());
        assert_eq!(props.level.lock().unwrap().enter(false), r);
    }

    #[test]
    fn the_walkers_table_keeps_a_part_entry_not_the_part() {
        let mut world = World::flat();
        let corners: Vec<serde_json::Value> = crate::explosion::BOX_CORNERS.iter().map(|c| serde_json::json!([c[0], c[1] + 0.5, c[2]])).collect();
        let json = serde_json::json!({"archetypes":[{"name":"crate","kind":1,"mass":50,"inertia":[4,4,4],
            "shapes":[{"type":2,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"vertices":corners}]}],
            "bodies":[{"archetype":0,"class":9,"index":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        // Two parts in the pool: entries 0 and 1, the table's identities.
        let mut part = props.bodies[0].clone();
        part.part = true;
        for id in [500, 501] {
            let (e, _) = props.level.lock().unwrap().take_part(id);
            props.bodies.push(Body { id, cell: (0, e as i32), ..part.clone() });
        }
        let ids = |props: &Props, world: &World| props.ped_obstacles(world).iter().map(|o| o.id).collect::<Vec<_>>();
        assert_eq!(ids(&props, &world), [props.bodies[0].id, part_entry_id(0), part_entry_id(1)]);
        // Part 500 freed (a reset's FUN_0038B7F0): its entry gives nothing.
        props.level.lock().unwrap().drop_part(500);
        assert_eq!(ids(&props, &world), [props.bodies[0].id, part_entry_id(1)]);
        // The freed entry waits at the free list's tail: the next parts take entries 2..15 first, and only the 15th
        // after it takes entry 0 again, which a table still holding entry 0 then reads.
        for id in 502..516 {
            let (e, _) = props.level.lock().unwrap().take_part(id);
            assert_eq!(e, (id - 500) as usize);
        }
        assert_eq!(props.level.lock().unwrap().take_part(516), (0, None));
        props.bodies.push(Body { id: 516, ..part.clone() });
        assert_eq!(ids(&props, &world), [props.bodies[0].id, part_entry_id(1), part_entry_id(0)]);
    }

    /// The array of the San Diego save state (GU-118: six racers' records 95..90, then the newsstand's parts after
    /// three breaks): fresh records from the top of the free list, a parent's record freed after its parts, and each
    /// freed entry replaced by the array's last at the next iteration.
    #[test]
    fn the_level_array_reuses_records_lifo_and_swaps_freed_entries_out() {
        let mut l = Records::default();
        // The free list as the session start's re-grid leaves it: record 95 on top.
        l.free = (0..96).collect();
        for _ in 0..6 {
            l.enter(false);
        }
        assert_eq!(l.order(), [95, 94, 93, 92, 91, 90]);
        // A newsstand activates (89), then breaks into two parts in the step (88, 87) and leaves (89 freed).
        let parent = l.enter(true);
        let (a, b) = (l.enter(true), l.enter(true));
        l.leave(parent);
        assert_eq!((parent, a, b), (89, 88, 87));
        l.step_end(|_, _| {});
        // The step's end met 89 first: its place taken by 87, the last.
        assert_eq!(l.array, [95, 94, 93, 92, 91, 90, 87, 88]);
        // Two more newsstands, each the same way: the parent takes 89 again.
        for _ in 0..2 {
            let parent = l.enter(true);
            assert_eq!(parent, 89);
            l.enter(true);
            l.enter(true);
            l.leave(parent);
            l.sweep();
        }
        assert_eq!(l.array, [95, 94, 93, 92, 91, 90, 87, 88, 85, 86, 83, 84]);
        assert_eq!(l.free.last(), Some(&89));
        // A record freed and taken again before an iteration keeps its place (its bit still set).
        l.leave(88);
        assert_eq!(l.enter(false), 88);
        l.sweep();
        assert_eq!(l.array, [95, 94, 93, 92, 91, 90, 87, 88, 85, 86, 83, 84]);
    }

    #[test]
    fn a_deactivation_in_the_step_waits_for_its_end_and_list_b_moves_to_a() {
        let mut l = Records::default();
        let (a, b) = (l.enter(false), l.enter(true));
        l.defer(a);
        let mut seen = Vec::new();
        l.step_end(|r, e| seen.push((r, e)));
        assert_eq!(seen, [(a, StepEnd::Off), (b, StepEnd::ToA)]);
        // `a` was freed at the step's end and is on top of the free list.
        assert_eq!(l.enter(false), a);
    }

    #[test]
    fn the_part_pool_recycles_its_oldest_part() {
        let mut l = Records::default();
        // FUN_00394010's free list in index order.
        for id in 0..PART_POOL as u64 {
            assert_eq!(l.take_part(id), (id as usize, None));
        }
        // Full: the oldest (entry 0) is recycled and taken again.
        assert_eq!(l.take_part(100), (0, Some(0)));
        // A freed entry goes to the free list's tail and is the next taken.
        l.drop_part(1);
        assert_eq!(l.part_entry(1), None);
        assert_eq!(l.take_part(101), (1, None));
        // The used list now runs 2..15, 0, 1: entry 2 is the oldest.
        assert_eq!(l.take_part(102), (2, Some(2)));
        assert_eq!(l.part_entry(102), Some(2));
        l.clear_parts();
        assert_eq!(l.take_part(103), (0, None));
    }

    #[test]
    fn a_recycled_part_leaves_the_level_before_the_new_parts_enter() {
        let mut l = Records::default();
        for id in 0..PART_POOL as u64 {
            let (e, _) = l.take_part(id);
            let r = l.enter(false);
            l.set_part_record(e, Some(r));
        }
        // The 17th part: entry 0's part leaves the level (vt+0x20) at the take, so its record 0 is on top of the free
        // list when the new part enters (FUN_004DF788 after FUN_0038B760).
        let (e, old) = l.take_part(99);
        assert_eq!((e, old), (0, Some(0)));
        assert_eq!(l.enter(true), 0);
        // Taken again before an iteration, it keeps its place in the array.
        l.sweep();
        assert_eq!(l.order(), (0..PART_POOL as u32).collect::<Vec<_>>());
    }

    #[test]
    fn the_traffic_vehicles_records_share_the_free_list() {
        let mut l = Records::default();
        let prop = l.enter(false);
        // A static car struck in the step: its cab's record (+0x12 = 1) to list B; an in-step deactivation is refused.
        l.start_step();
        let cab = l.enter_kept();
        assert!(l.stepping() && !l.deactivate(cab));
        let mut seen = Vec::new();
        l.step_end(|r, e| seen.push((r, e)));
        assert_eq!(seen, [(prop, StepEnd::Stays), (cab, StepEnd::ToA)]);
        // Back on the graph in the traffic's tick (here before the step's end): freed after it, in order.
        l.start_step();
        l.leave_after_step(cab);
        let mut seen = Vec::new();
        l.step_end(|r, e| seen.push((r, e)));
        assert_eq!(seen, [(prop, StepEnd::Stays), (cab, StepEnd::Stays)]);
        // So a prop activated by a tyre before the next step takes the cab's record and keeps its array place.
        let next = l.enter(false);
        assert_eq!(next, cab);
        l.start_step();
        assert_eq!(l.order(), [prop, cab]);
        // A plain deactivation in the step is deferred; outside it the record is freed at once.
        assert!(l.deactivate(prop) && l.is_deferred(prop));
        l.step_end(|_, _| {});
        assert!(!l.deactivate(prop));
        assert!(l.deactivate(next) && l.enter(false) == next);
    }

    #[test]
    fn a_record_deferred_in_list_b_is_freed_at_the_next_step_end() {
        let mut l = Records::default();
        l.start_step();
        let r = l.enter(true);
        assert!(l.deactivate(r));
        let mut seen = Vec::new();
        l.step_end(|r, e| seen.push((r, e)));
        // FUN_004E7218 moves a state-5 record to list A without looking at +0x13 ...
        assert_eq!(seen, [(r, StepEnd::ToA)]);
        // ... which stays set, so the next step's end deactivates it.
        l.start_step();
        let mut seen = Vec::new();
        l.step_end(|r, e| seen.push((r, e)));
        assert_eq!(seen, [(r, StepEnd::Off)]);
    }

    #[test]
    fn the_cell_point_is_the_bound_centre() {
        let a = |centre: Option<[f32; 3]>| -> Archetype {
            serde_json::from_value(serde_json::json!({"name":"a","mass":1,"inertia":[1,1,1],"shapes":[],
                "bound_min":[0,0,0],"bound_max":[2,2,4],"centre":centre}))
            .unwrap()
        };
        assert_eq!(a(None).cell_point(), Vec3::new(1.0, 1.0, 2.0));
        assert_eq!(a(Some([0.5, 1.0, 0.0])).cell_point(), Vec3::new(0.5, 1.0, 0.0));
    }

    #[test]
    fn a_blast_activates_a_box_prop_and_pushes_it_away_for_one_step() {
        let mut world = World::flat();
        let corners: Vec<serde_json::Value> = crate::explosion::BOX_CORNERS.iter().map(|c| serde_json::json!([c[0], c[1] + 0.5, c[2]])).collect();
        let json = serde_json::json!({"archetypes":[{"name":"crate","kind":1,"mass":50,"inertia":[4,4,4],
            "shapes":[{"type":2,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"vertices":corners}]}],
            "bodies":[{"archetype":0,"class":9,"index":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        let h = props.bodies[0].handle;
        let mut blasts = crate::explosion::Explosions::default();
        // A weak blast 2.5 m off the +z face (1 m²): S · A / 60 ≈ 167 N·s, under 30 · √50 ≈ 212 N·s.
        let mut b = crate::explosion::Blast::new(10000.0, -1.0, -1.0, -1.0, -1.0, Vec3::new(10.0, 0.5, 3.0), true);
        b.radius = 5.0;
        blasts.start_blast(b);
        props.blast(&mut world, &blasts, 1.0 / 60.0, &[Vec3::ZERO]);
        assert!(!props.bodies[0].active);
        // Thirty times as strong: activated, pushed along −z.
        blasts.blasts[0].as_mut().unwrap().strength = 300000.0;
        props.blast(&mut world, &blasts, 1.0 / 60.0, &[Vec3::ZERO]);
        assert!(props.bodies[0].active);
        let f = world.physics.bodies[h].user_force();
        assert!(f.z < -1000.0 && f.x.abs() < 1e-2, "{f:?}");
        props.unblast(&mut world);
        assert!(world.physics.bodies[h].user_force().length() < 1e-2);
    }

    #[test]
    fn a_prop_activates_past_its_impulse_threshold_and_its_instance_follows() {
        let mut world = World::flat();
        let json = r#"{"archetypes":[{"name":"can","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],"offset":[0,0,0],
            "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.35,"length":0.3}]}],
            "bodies":[{"archetype":0,"class":9,"index":0,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]}"#;
        let path = std::env::temp_dir().join("mc3_props_test.json");
        mc3_assets::fs::write(&path, json).unwrap();
        let city = Scene {
            meshes: vec![],
            materials: vec![],
            textures: vec![],
            instances: vec![mc3_assets::Instance {
                pass: Default::default(),
                mesh: 0,
                transform: Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0)),
                name: "lib.pck#prop9.0@0x100".into(),
                lod: None, rim_look: 0,
                parts: Vec::new(),
                sphere: None,
                pvs: None,
                reflected: false,
                states: Vec::new(),
                bone: None,
            }],
            spawn_shift: None,
            city_bounds: None,
            lod_rule: None,
            empty_parts: Vec::new(),
            driving_rumble: None,
            impact_shake: None,
            exhaust_rule: None,
            exhaust: vec![],
            ..Default::default()
        };
        let mut props = Props::load(&path, &mut world, &city).unwrap();
        assert!(props.update(&mut world).is_none(), "untouched props keep their placement");
        let step = |world: &mut World, props: &mut Props| {
            let before = saved(world);
            world.physics.step();
            if props.activate(world, &[Vec3::ZERO]) {
                before.restore(world);
                world.physics.step();
            }
        };
        // A 1,000 kg ball pushing at 0.15 m/s: the contact impulse stays under 30 · √50 ≈ 212 N·s, so the
        // inactive prop holds like a wall.
        let slow = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(9.0, 0.5, 0.0)).linvel(Vec3::new(0.15, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(slow));
        for _ in 0..60 {
            step(&mut world, &mut props);
        }
        assert!(props.update(&mut world).is_none(), "a gentle push does not activate it");
        world.physics.remove_body(slow);
        // A 1,000 kg ball rolling into it at 10 m/s activates it, and the step is solved again with the prop
        // dynamic, so the ball keeps most of its speed.
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        for _ in 0..30 {
            step(&mut world, &mut props);
        }
        assert!(world.physics.bodies[ball].linvel().x > 5.0, "ball speed (rolling keeps 5/7 of 10 m/s, a fixed prop would stop it) {:?}", world.physics.bodies[ball].linvel());
        let moved = props.update(&mut world).expect("the hit prop moves");
        assert!(moved[0].w_axis.x > 10.5, "instance followed the body: {:?}", moved[0].w_axis);
        props.remove(&mut world);
    }

    #[test]
    fn a_static_race_prop_never_activates() {
        let mut world = World::flat();
        let json = serde_json::json!({"archetypes":[{"name":"a_prop_race_barrier_01x","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],
            "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.35,"length":0.3}]}],
            "bodies":[{"archetype":0,"class":u32::MAX,"index":3,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1],"stays":true}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        assert_eq!(props.len(), 1);
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        for _ in 0..30 {
            world.physics.step();
            assert!(!props.activate(&mut world, &[Vec3::ZERO]), "a kind 5 / 6 race prop is a static level object");
        }
        assert!(props.moved(&world).is_empty());
        assert!(world.physics.bodies[ball].linvel().x < 5.0, "the ball is stopped by it");
    }

    #[test]
    fn a_hit_tree_leaves_the_world_until_the_reset() {
        let mut world = World::flat();
        // `s_prop_alpha_tree_01x`: kind 3, +0x92 = 1 (`fixed`).
        let json = serde_json::json!({"archetypes":[{"name":"s_prop_alpha_tree_01x","kind":3,"mass":100,"fixed":true,"activation":30,"gravity":2,
            "inertia":[534.7,26.7,534.7],"shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,2,0,1],"radius":0.2,"length":3.6}]}],
            "bodies":[{"archetype":0,"class":9,"index":3,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        for _ in 0..60 {
            let bodies = saved(&world);
            world.physics.step();
            if props.activate(&mut world, &[Vec3::ZERO]) {
                bodies.restore(&mut world);
                world.physics.step();
            }
            props.hand_back(&mut world);
        }
        let tree = &props.bodies[0];
        assert!(tree.broken && tree.record.is_none() && world.physics.bodies.get(tree.handle).is_none());
        assert!(world.physics.bodies[ball].translation().x > 12.0, "the ball went through: {:?}", world.physics.bodies[ball].translation());
        props.reset_library(&mut world);
        let tree = &props.bodies[0];
        assert!(!tree.broken && tree.can_activate() && world.physics.bodies[tree.handle].is_fixed());
    }

    #[test]
    fn an_r_star_logo_spins_and_is_collected_on_each_activation() {
        let mut world = World::flat();
        // The disc's `a_prop_race_rstar` archetype: kind 3, mass 0.001, +0x92 = 1 (`fixed`), a 4 m box.
        let json = serde_json::json!({"archetypes":[{"name":"a_prop_race_rstar","kind":3,"mass":0.001,"fixed":true,"gravity":2,
            "inertia":[0.0037,0.0027,0.0037],"shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,1,0,1],"radius":0.5,"length":0.3}]}],
            "bodies":[{"archetype":0,"class":u32::MAX,"index":5,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1],"logo":7}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        props.spin_logos(&mut world, 0.5);
        let r = *world.physics.bodies[props.bodies[0].handle].rotation();
        assert!((r.angle_between(Quat::IDENTITY) - 0.5).abs() < 1e-4, "one radian a second about y: {r:?}");
        assert!(props.moved(&world).contains_key(&(u32::MAX, 5)), "drawn at its body from the start");
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 1.0, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        let mut activated = false;
        for _ in 0..30 {
            world.physics.step();
            activated |= props.activate(&mut world, &[Vec3::ZERO]);
        }
        assert!(activated, "the post-solve hand-back skips class 13, so +0x92 does not hold it");
        let taken = props.take_logos();
        assert_eq!(taken.iter().map(|l| l.0).collect::<Vec<_>>(), vec![7]);
        // Collected where the body was when it activated (near its placement at x = 10).
        assert!((taken[0].1.x - 10.0).abs() < 2.0, "{:?}", taken[0].1);
        // Put back by its sleep object (fixed where it stopped) and hit again.
        let h = props.bodies[0].handle;
        let at = world.physics.bodies[h].translation();
        world.physics.bodies[h].set_body_type(RigidBodyType::Fixed, true);
        world.physics.bodies[h].set_linvel(Vec3::ZERO, true);
        props.bodies[0].active = false;
        world.physics.remove_body(ball);
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(at + Vec3::new(-2.0, 0.0, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        for _ in 0..30 {
            world.physics.step();
            props.activate(&mut world, &[Vec3::ZERO]);
        }
        assert_eq!(props.take_logos().iter().map(|l| l.0).collect::<Vec<_>>(), vec![7], "a logo put back and hit again runs its collection again");
    }

    #[test]
    fn a_prop_hit_with_no_player_within_150_m_is_disabled() {
        let run = |type_frame: bool, logo: Option<u32>, player: Vec3| {
            let mut world = World::flat();
            let sound = serde_json::json!({"slot":0,"name":"Impacts_1:PLANTER_CRASH","volume":1.0,"threshold":2.0,"near":10.0,"far":40.0,"exponent":2.0});
            let json = serde_json::json!({"archetypes":[{"name":"p","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],"type_frame":type_frame,
                "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.35,"length":0.3}],"sounds":[sound]}],
                "bodies":[{"archetype":0,"class":if logo.is_some() { u32::MAX } else { 9 },"kind":logo.map(|_| 13),"index":3,
                    "matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1],"logo":logo}]});
            let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
            let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
            world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
            let mut activated = false;
            for _ in 0..30 {
                world.physics.step();
                activated |= props.activate(&mut world, &[player]);
            }
            assert!(activated);
            let b = &props.bodies[0];
            (b.broken, world.physics.bodies.get(b.handle).is_some(), props.take_sounds().len(), props.take_logos().into_iter().map(|l| l.0).collect::<Vec<_>>())
        };
        // A player 140 m away (x / z): the prop activates, with its sound.
        assert_eq!(run(false, None, Vec3::new(150.0, 0.0, 0.0)), (false, true, 1, vec![]));
        // 160 m: disabled, out of the world, silent.
        assert_eq!(run(false, None, Vec3::new(170.0, 0.0, 0.0)), (true, false, 0, vec![]));
        // The type's +0x60 skips the check.
        assert_eq!(run(true, None, Vec3::new(170.0, 0.0, 0.0)), (false, true, 1, vec![]));
        // An R* logo is collected first, then disabled.
        assert_eq!(run(false, Some(4), Vec3::new(170.0, 0.0, 0.0)), (true, false, 0, vec![4]));
    }

    #[test]
    fn an_activated_prop_plays_its_first_sound_at_its_placement() {
        let mut world = World::flat();
        let sound = |slot| serde_json::json!({"slot":slot,"name":"Impacts_1:PLANTER_CRASH","volume":1.0,"threshold":2.0,"near":10.0,"far":40.0,"exponent":2.0});
        let json = serde_json::json!({"archetypes":[{"name":"a_prop_planter_01x","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],
            "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.35,"length":0.3}],
            "sounds":[sound(1), sound(0)]}],
            "bodies":[{"archetype":0,"class":9,"index":3,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        let mut activated = false;
        for _ in 0..30 {
            world.physics.step();
            activated |= props.activate(&mut world, &[Vec3::ZERO]);
        }
        assert!(activated);
        let sounds = props.take_sounds();
        assert_eq!(sounds.len(), 1, "one play per activation");
        assert_eq!(sounds[0].def.slot, 0);
        assert_eq!(sounds[0].ty, 0);
        assert_eq!(sounds[0].position, Vec3::new(10.0, 0.0, 0.0));
        assert!(props.take_sounds().is_empty());
    }

    #[test]
    fn an_active_prop_breaks_into_its_parts_with_its_motion() {
        let mut world = World::flat();
        let arch = |name: &str, mass: f32| serde_json::json!({"name":name,"kind":1,"mass":mass,"inertia":[2.0,1.0,2.0],
            "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.3,"length":0.4}]});
        let json = serde_json::json!({"archetypes":[arch("a_prop_bench_01x", 50.0), arch("a_prop_bench_01x_breakpart02", 20.0), arch("a_prop_bench_01x_breakpart01", 30.0)],
            "bodies":[{"archetype":0,"class":9,"index":6,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1],
                "parts":[{"archetype":1,"offset":[0,0,0]},{"archetype":2,"offset":[0,0,0.5]}]}]});
        let at = |x: f32| Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
        let inst = |name: &str| mc3_assets::Instance { pass: Default::default(), mesh: 0, transform: at(10.0), name: name.into(), lod: None, rim_look: 0, parts: Vec::new(), sphere: None, pvs: None, reflected: false, states: Vec::new(), bone: None };
        let scene = Scene { instances: vec![inst("lib.pck#prop9.6@0x10"), inst("lib.pck#prop9.6~0@0x20"), inst("lib.pck#prop9.6~1@0x30")], ..Default::default() };
        let mut props = Props::from_json(json, &mut world, &scene).unwrap();
        // The parts are not drawn before the break.
        let first = props.update(&mut world).expect("the hidden parts are uploaded");
        assert_eq!(first[0], at(10.0));
        assert_eq!((first[1], first[2]), (Mat4::ZERO, Mat4::ZERO));
        assert!(props.update(&mut world).is_none());
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        let mut broke = false;
        for _ in 0..30 {
            world.physics.step();
            props.activate(&mut world, &[Vec3::ZERO]);
            broke |= props.break_parts(&mut world);
            if broke {
                break;
            }
        }
        assert!(broke, "the active bench breaks at its first contact");
        assert_eq!(props.len(), 3);
        let parent = &props.bodies[0];
        assert!(parent.broken && world.physics.bodies.get(parent.handle).is_none(), "the parent leaves the world");
        let parts: Vec<&RigidBody> = props.bodies[1..].iter().map(|b| &world.physics.bodies[b.handle]).collect();
        assert!(parts.iter().all(|b| b.is_dynamic() && 0.5 < b.linvel().x), "the parts fly on with the bench's velocity");
        assert!((parts[1].translation().z - parts[0].translation().z - 0.5).abs() < 1e-4, "part 1 at its offset");
        let drawn = props.update(&mut world).unwrap();
        assert_eq!(drawn[0], Mat4::ZERO, "the parent is no longer drawn");
        assert!(drawn[1] != Mat4::ZERO && drawn[2] != Mat4::ZERO);
        assert!(props.moved(&world).is_empty(), "no glow follows the parts");
        // FUN_003920C8's reset: the parts freed, the bench back at its placement, inactive, its parts hidden again.
        let part_handles: Vec<_> = props.bodies[1..].iter().map(|b| b.handle).collect();
        // Another prop's reset leaves the broken one and its parts; its own puts it back.
        let before = props.len();
        props.reset_where(&mut world, |k| k.1 == 9999);
        assert_eq!(props.len(), before);
        let key = props.bodies[0].key;
        props.reset_where(&mut world, |k| k == key);
        assert_eq!(props.len(), 1);
        assert!(part_handles.iter().all(|h| world.physics.bodies.get(*h).is_none()));
        let b = &props.bodies[0];
        assert!(!b.broken && !b.active && b.parts.len() == 2);
        let body = &world.physics.bodies[b.handle];
        assert!(body.is_fixed() && (body.translation() - Vec3::new(10.0, 0.0, 0.0)).length() < 1e-5);
        let drawn = props.update(&mut world).unwrap();
        assert_eq!(drawn[0], at(10.0));
        assert_eq!((drawn[1], drawn[2]), (Mat4::ZERO, Mat4::ZERO));
    }

    #[test]
    fn a_broken_part_clatters_three_times_and_is_freed_far_away() {
        let mut world = World::flat();
        let sound = |slot, thr| serde_json::json!({"slot":slot,"name":"Impacts_1:PAYPHONE_IMP","volume":1.0,"threshold":thr,"near":10.0,"far":40.0,"exponent":2.0});
        let arch = |name: &str| serde_json::json!({"name":name,"kind":1,"mass":50.0,"inertia":[2.0,1.0,2.0],
            "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.3,"length":0.4}],"sounds":[sound(1, 1.0), sound(5, 0.5)]});
        let json = serde_json::json!({"archetypes":[arch("a_prop_phone_01x"), arch("a_prop_phone_01x_breakpart01")],
            "bodies":[{"archetype":0,"class":9,"index":6,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1],"parts":[{"archetype":1,"offset":[0,0,0]}]}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
        let mut heard = Vec::new();
        for _ in 0..240 {
            world.physics.step();
            props.activate(&mut world, &[Vec3::ZERO]);
            props.contact_sounds(&world, &[ball]);
            heard.extend(props.take_sounds().into_iter().filter(|e| e.ty == 1 && e.tone != Some(Tone::Move)).map(|e| (e.def.slot, e.restart, e.tone)));
            props.break_parts(&mut world);
        }
        let bounce = |v| (5, true, Some(Tone::Volume(v)));
        assert_eq!(heard, [(1, false, None), bounce(1.0), bounce(0.5), bounce(0.25)]);
        let parts = props.part_positions(&world);
        let at = parts[0].1;
        props.free_far_part(&parts, &[at + Vec3::new(1000.0, 0.0, 0.0), at + Vec3::new(0.0, 500.0, 199.0)]);
        props.drop_evicted(&mut world);
        assert_eq!(props.part_positions(&world).len(), 1, "one player is near: height does not count");
        props.free_far_part(&parts, &[at + Vec3::new(0.0, 0.0, 201.0)]);
        props.drop_evicted(&mut world);
        assert!(props.part_positions(&world).is_empty());
    }

    #[test]
    fn an_armed_type_plays_its_contact_sound_except_against_a_car() {
        for car in [false, true] {
            let mut world = World::flat();
            let sound = |slot, thr| serde_json::json!({"slot":slot,"name":"Impacts_1:TRASH_CAN","volume":1.0,"threshold":thr,"near":10.0,"far":40.0,"exponent":2.0});
            let json = serde_json::json!({"archetypes":[{"name":"a_prop_trashcan_01x","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],
                "shapes":[{"type":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0.5,0,1],"radius":0.35,"length":0.3}],
                "sounds":[sound(0, 300.0), sound(1, 300.0)]}],
                "bodies":[{"archetype":0,"class":9,"index":3,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
            let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
            let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(8.0, 0.5, 0.0)).linvel(Vec3::new(10.0, 0.0, 0.0)));
            world.physics.insert_collider(ColliderBuilder::ball(0.5).mass(1000.0), Some(ball));
            let cars = if car { vec![ball] } else { vec![] };
            // As the game step: the activation, then the post-solve contact callbacks.
            let mut slots = Vec::new();
            for _ in 0..30 {
                world.physics.step();
                props.activate(&mut world, &[Vec3::ZERO]);
                props.contact_sounds(&world, &cars);
                slots.extend(props.take_sounds().into_iter().map(|e| (e.def.slot, e.restart)));
            }
            assert_eq!(slots[0], (0, true), "the activation sound comes first");
            let contact = slots.iter().filter(|s| s.0 == 1).count();
            if car {
                assert_eq!(contact, 0, "contacts with a car play no contact sound");
            } else {
                assert!(0 < contact && slots.iter().all(|s| s.0 == 0 || !s.1));
            }
        }
    }

    #[test]
    fn a_settled_prop_freezes_goes_inactive_and_can_be_hit_again() {
        let mut world = World::flat();
        let json = serde_json::json!({"archetypes":[{"name":"a_prop_planter_01x","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],
            "shapes":[{"type":2,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],
                "vertices":[[-0.5,0,-0.5],[0.5,0,-0.5],[0.5,0,0.5],[-0.5,0,0.5],[-0.5,1,-0.5],[0.5,1,-0.5],[0.5,1,0.5],[-0.5,1,0.5]]}],
            "sounds":[{"slot":0,"name":"Impacts_1:PLANTER_CRASH","volume":1.0,"threshold":1.0,"near":10.0,"far":40.0,"exponent":2.0}]}],
            "bodies":[{"archetype":0,"class":9,"index":3,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
        let mut props = Props::from_json(json, &mut world, &Scene::default()).unwrap();
        let hit = |world: &mut World, x: f32| {
            let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(x, 0.5, 0.0)).linvel(Vec3::new(6.0, 0.0, 0.0)));
            world.physics.insert_collider(ColliderBuilder::ball(0.4).mass(400.0), Some(ball));
            ball
        };
        let ball = hit(&mut world, 8.5);
        let (mut froze, mut deactivated, mut plays) = (None, None, 0);
        for step in 0..1200 {
            props.pre_step(&mut world);
            world.physics.step();
            props.activate(&mut world, &[Vec3::ZERO]);
            props.hold(&mut world);
            Props::settle(&mut [&mut props], &mut world);
            plays += props.take_sounds().iter().filter(|e| e.def.slot == 0).count();
            let b = &props.bodies[0];
            if froze.is_none() && b.sleep.as_ref().is_some_and(|s| s.state == 0) {
                froze = Some(step);
            }
            if b.moved && !b.active {
                deactivated = Some(step);
                break;
            }
            // Take the ball away once it has done its job.
            if step == 60 {
                world.physics.remove_body(ball);
            }
        }
        assert_eq!(plays, 1);
        let (froze, deactivated) = (froze.expect("it settles and freezes"), deactivated.expect("and goes inactive"));
        assert!(deactivated - froze >= SLEEP_FROZEN as usize, "120 quiet frozen steps: {froze} → {deactivated}");
        assert!(world.physics.bodies[props.bodies[0].handle].is_fixed());
        // Inactive again: a second hit activates it and replays the crash.
        let at = world.physics.bodies[props.bodies[0].handle].translation().x - 1.5;
        hit(&mut world, at);
        for _ in 0..60 {
            props.pre_step(&mut world);
            world.physics.step();
            props.activate(&mut world, &[Vec3::ZERO]);
            props.hold(&mut world);
            Props::settle(&mut [&mut props], &mut world);
            plays += props.take_sounds().iter().filter(|e| e.def.slot == 0).count();
        }
        assert_eq!(plays, 2);
    }

    /// A 50 kg planter, active, settled and frozen.
    fn frozen_planter(world: &mut World) -> Props {
        let json = serde_json::json!({"archetypes":[{"name":"a_prop_planter_01x","kind":1,"mass":50,"inertia":[18.7,4.08,18.7],
            "shapes":[{"type":2,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],
                "vertices":[[-0.5,0,-0.5],[0.5,0,-0.5],[0.5,0,0.5],[-0.5,0,0.5],[-0.5,1,-0.5],[0.5,1,-0.5],[0.5,1,0.5],[-0.5,1,0.5]]}]}],
            "bodies":[{"archetype":0,"class":9,"index":3,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,10,0,0,1]}]});
        let mut props = Props::from_json(json, world, &Scene::default()).unwrap();
        // Active and settled on the ground, then frozen.
        props.bodies[0].active = true;
        props.bodies[0].moved = true;
        let h = props.bodies[0].handle;
        props.bodies[0].sleep = Some(Sleep::new(Sleep::pose(&world.physics.bodies[h])));
        world.physics.bodies[h].set_body_type(RigidBodyType::Dynamic, true);
        set_groups(world, h, awake_groups());
        for _ in 0..200 {
            props.pre_step(world);
            world.physics.step();
            props.hold(world);
            if props.bodies[0].held.is_some() {
                break;
            }
        }
        assert!(props.bodies[0].held.is_some(), "it freezes");
        props
    }

    #[test]
    fn a_blast_wakes_a_frozen_prop_on_the_next_step() {
        let mut world = World::flat();
        let mut props = frozen_planter(&mut world);
        let mut blasts = crate::explosion::Explosions::default();
        let mut b = crate::explosion::Blast::new(30.0, -1.0, -1.0, -1.0, -1.0, Vec3::new(10.0, 0.5, 3.0), true);
        b.radius = 5.0;
        blasts.start_blast(b);
        // A weak one is cleared by the quiet test.
        props.blast(&mut world, &blasts, 1.0 / 60.0, &[Vec3::ZERO]);
        props.unblast(&mut world);
        props.pre_step(&mut world);
        assert!(props.bodies[0].held.is_some() && props.frozen_push.is_empty());
        blasts.blasts[0].as_mut().unwrap().strength = 300000.0;
        props.blast(&mut world, &blasts, 1.0 / 60.0, &[Vec3::ZERO]);
        props.unblast(&mut world);
        assert!(props.bodies[0].held.is_some());
        props.pre_step(&mut world);
        assert!(props.bodies[0].held.is_none());
        assert!(world.physics.bodies[props.bodies[0].handle].linvel().z < -0.5);
    }

    #[test]
    fn a_frozen_prop_is_solved_with_its_mass_held_and_woken_by_the_hit() {
        let mut world = World::flat();
        let mut props = frozen_planter(&mut world);
        let h = props.bodies[0].handle;
        let at = props.bodies[0].held.expect("it freezes").translation;
        // A 400 kg ball at 6 m/s: against a fixed body it would stop or bounce; against the 50 kg prop it carries on.
        let ball = world.physics.insert_body(RigidBodyBuilder::dynamic().translation(Vec3::new(at.x - 1.0, 0.5, 0.0)).linvel(Vec3::new(6.0, 0.0, 0.0)));
        world.physics.insert_collider(ColliderBuilder::ball(0.4).mass(400.0), Some(ball));
        let mut hit = false;
        for _ in 0..30 {
            props.pre_step(&mut world);
            if props.bodies[0].held.is_none() {
                hit = true;
                break;
            }
            world.physics.step();
            props.hold(&mut world);
            // Held: not integrated while frozen.
            assert!((world.physics.bodies[h].translation() - at).length() < 1e-5);
        }
        assert!(hit, "the contact impulse wakes it");
        assert!(0.0 < world.physics.bodies[ball].linvel().x, "solved with the prop's mass, not as a wall");
        assert!(0.5 < world.physics.bodies[h].linvel().x, "it leaves with the impulse / mass");
    }

    #[test]
    fn the_sleep_object_freezes_after_fifteen_quiet_steps_and_wakes_on_motion() {
        let pose = (Quat::IDENTITY, Vec3::ZERO);
        let mut s = Sleep::new(pose);
        for i in 0..14 {
            assert_eq!(s.update(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, pose), SleepAction::None, "step {i}");
        }
        // At the top of a bounce the next step's gravity alone (g · dt) passes the limit: not quiet, the count restarts.
        let fall = Vec3::new(0.0, -9.8 / 60.0, 0.0);
        assert_eq!(s.update(Vec3::ZERO, Vec3::ZERO, fall, Vec3::ZERO, Vec3::ZERO, pose), SleepAction::None);
        assert_eq!(s.quiet, 0);
        // (Restart the 25-step stillness test too, so the quiet count alone freezes it.)
        s.long = 0;
        for i in 0..14 {
            assert_eq!(s.update(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, pose), SleepAction::None, "step {i}");
        }
        assert_eq!(s.update(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, pose), SleepAction::Freeze);
        // Frozen: velocity and spin stay 0; a contact impulse of 0.08 m/s · mass wakes it at once.
        assert_eq!(s.update(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, pose), SleepAction::None);
        assert_eq!(s.update(Vec3::ZERO, Vec3::ZERO, Vec3::new(0.08, 0.0, 0.0), Vec3::ZERO, Vec3::ZERO, pose), SleepAction::Wake);
        assert_eq!(s.state, 1);
    }

    #[test]
    fn a_pending_push_counts_as_velocity_times_a_sixtieth() {
        // The traffic wheels' push (+0xC0) enters the predicted velocity v + push / 60: a 0.3 m push is 0.005 m/s,
        // |p|² = 2.5e-5, quiet; a 6 m push (0.1 m/s, |p|² 0.01 > 0.005) twice in a row passes the 1.8 sum: moving.
        let pose = (Quat::IDENTITY, Vec3::ZERO);
        let mut s = Sleep::new(pose);
        s.update(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::new(0.0, 0.3, 0.0), pose);
        assert_eq!(s.quiet, 1);
        let push = Vec3::new(0.0, 6.0, 0.0);
        s.update(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, push, pose);
        s.update(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, push, pose);
        assert_eq!(s.quiet, 0);
        // The long test refuses an impulse alone that would raise |v|² past 10² · 0.005.
        let s = Sleep::new(pose);
        assert!(s.long_still(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, pose));
        assert!(!s.long_still(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::new(0.8, 0.0, 0.0), pose));
    }

    #[test]
    fn frozen_props_meet_only_the_movers_and_big_frozen_ones() {
        let city = crate::vehicle::groups(crate::vehicle::GROUP_CITY, Group::ALL);
        let car = crate::vehicle::groups(crate::vehicle::GROUP_CAR, Group::ALL);
        let (frozen, big) = (frozen_groups(false), frozen_groups(true));
        let meet = |a: InteractionGroups, b: InteractionGroups| a.test(b) && b.test(a);
        assert!(meet(frozen, car) && meet(frozen, awake_groups()) && meet(big, car));
        assert!(!meet(frozen, city) && !meet(frozen, inactive_groups()) && !meet(big, city) && !meet(big, inactive_groups()));
        // Nobody queries for a pair of ordinary frozen props; a big one queries the active objects, frozen ones too.
        assert!(!meet(frozen, frozen) && meet(big, frozen) && meet(big, big));
        assert!(meet(awake_groups(), inactive_groups()) && meet(awake_groups(), city));
    }

    #[test]
    fn damping_opposes_the_body_rates_and_stops_them_within_a_step() {
        // The cone's terms (s_prop_cone_01x): linearC, linearV2, angularC, angularV2 0.3.
        let k = Some([0.3; 3]);
        let d = Damping { linear_c: k, linear_v2: k, angular_c: k, angular_v2: k, ..Default::default() };
        let dt = 1.0 / 60.0;
        // 2 m/s along x: 0.3 · 4 + 0.3 = 1.5 m/s² per kg against it; at rest along y and z (−c, then limited to 0).
        let (f, t) = d.forces(10.0, Vec3::ONE, Quat::IDENTITY, Vec3::new(2.0, 0.0, 0.0), Vec3::ZERO, dt);
        assert!((f - Vec3::new(-15.0, 0.0, 0.0)).length() < 1e-4, "{f}");
        assert_eq!(t, Vec3::ZERO);
        // A slow rate whose term would reverse it within the step is stopped exactly: −mass · x / dt.
        let (f, _) = d.forces(10.0, Vec3::ONE, Quat::IDENTITY, Vec3::new(0.001, 0.0, 0.0), Vec3::ZERO, dt);
        assert!((f.x + 10.0 * 0.001 / dt).abs() < 1e-3, "{f}");
        // In the body frame: a body turned 90° about y sees world x as its z.
        let r = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let (f, _) = d.forces(10.0, Vec3::ONE, r, Vec3::new(2.0, 0.0, 0.0), Vec3::ZERO, dt);
        assert!((f - Vec3::new(-15.0, 0.0, 0.0)).length() < 1e-3, "{f}");
    }
}

#[cfg(test)]
mod flatten_tests {
    use super::flatten_normal;
    use glam::Vec3;

    #[test]
    fn contact_normals_flatten_by_the_pair_s_uprightness() {
        // Both upright: f = 1 − 1 = 0, the normal loses its y and x, z grow to keep it unit length.
        let n = Vec3::new(0.6, 0.8, 0.0);
        let m = flatten_normal(n, 0.0);
        assert!((m - Vec3::X).length() < 1e-6, "{m}");
        // f = 0.5: y 0.4, x √(0.84 / 0.36) · 0.6.
        let m = flatten_normal(n, 0.5);
        assert!((m.y - 0.4).abs() < 1e-6 && (m.length() - 1.0).abs() < 1e-5, "{m}");
        // One side lying on its side (up.y = 0, f = 1): unchanged; a vertical normal keeps x, z (1 − y² = 0).
        assert_eq!(flatten_normal(n, 1.0), n);
        assert_eq!(flatten_normal(Vec3::Y, 0.25), Vec3::new(0.0, 0.25, 0.0));
    }
}

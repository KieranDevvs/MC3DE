//! `ptx` particle emitters (X-19): the per-emitter particle simulation traced in docs/formats/particles.md
//! ("Emitter runtime"). Spawn FUN_001F4528, update FUN_001F50C8, colour / radius / rotation getters on the `ptx`
//! vtable 0x6243D0; and the `.asbirthrule` system used by the wheel surface effects ("Birth-rule particle system").
//! Drawing is not hooked up yet (no particle renderer); this module is the simulation only.
#![allow(dead_code)]

use crate::sound::GameRand;
use glam::{Vec2, Vec3, Vec4};
use mc3_assets::tune::Tune;

/// The fields of a `ptx` tune the runtime reads (FUN_001EFD40 registration, defaults from FUN_001EF7F0).
#[derive(Clone, Debug, PartialEq)]
pub struct Ptx {
    pub life: f32,
    pub life_var: f32,
    pub position_var: Vec3,
    pub velocity: Vec3,
    pub velocity_var: Vec3,
    pub velocity_damping: Vec3,
    pub start_tile: i16,
    pub end_tile: i16,
    pub cycle_frames: bool,
    pub radius_birth: Vec2,
    pub radius_death_percent: f32,
    pub radius_change_rate: f32,
    pub use_death_percent: bool,
    pub gravity: f32,
    pub color_birth: Vec4,
    pub color_death: Vec4,
    pub rotate_speed: f32,
    pub rotate_var: f32,
    pub fade_in_time: f32,
    pub rate: f32,
    pub num_initial_particles: i32,
    pub texture_name: String,
    pub blend_set: i32,
}

impl Default for Ptx {
    /// FUN_001EF7F0's defaults.
    fn default() -> Ptx {
        Ptx {
            life: 1.0,
            life_var: 0.0,
            position_var: Vec3::ZERO,
            velocity: Vec3::ZERO,
            velocity_var: Vec3::ZERO,
            velocity_damping: Vec3::ZERO,
            start_tile: 0,
            end_tile: 0,
            cycle_frames: false,
            radius_birth: Vec2::ONE,
            radius_death_percent: 1.0,
            radius_change_rate: 0.0,
            use_death_percent: true,
            gravity: -9.8,
            color_birth: Vec4::ONE,
            color_death: Vec4::ONE,
            rotate_speed: 0.0,
            rotate_var: 0.0,
            fade_in_time: 0.0,
            rate: 0.0,
            num_initial_particles: 0,
            texture_name: String::new(),
            blend_set: 0,
        }
    }
}

fn vec2(t: &Tune, key: &str, d: Vec2) -> Vec2 {
    match t.get(key) {
        Some([x, y, ..]) => Vec2::new(x.parse().unwrap_or(d.x), y.parse().unwrap_or(d.y)),
        _ => d,
    }
}

fn vec4(t: &Tune, key: &str, d: Vec4) -> Vec4 {
    match t.get(key) {
        Some([x, y, z, w, ..]) => Vec4::new(
            x.parse().unwrap_or(d.x),
            y.parse().unwrap_or(d.y),
            z.parse().unwrap_or(d.z),
            w.parse().unwrap_or(d.w),
        ),
        _ => d,
    }
}

impl Ptx {
    pub fn from_tune(t: &Tune) -> Ptx {
        let d = Ptx::default();
        let int = |k: &str, v: i32| t.get(k).and_then(|s| s.first()).and_then(|s| s.parse().ok()).unwrap_or(v);
        Ptx {
            life: t.f32("Life", d.life),
            life_var: t.f32("LifeVar", d.life_var),
            position_var: t.vec3("PositionVar", d.position_var),
            velocity: t.vec3("Velocity", d.velocity),
            velocity_var: t.vec3("VelocityVar", d.velocity_var),
            velocity_damping: t.vec3("VelocityDamping", d.velocity_damping),
            start_tile: int("StartTextureTile", 0) as i16,
            end_tile: int("EndTextureTile", 0) as i16,
            cycle_frames: t.bool("cycleFrames", d.cycle_frames),
            radius_birth: vec2(t, "RadiusBirth", d.radius_birth),
            radius_death_percent: t.f32("RadiusDeathPercent", d.radius_death_percent),
            radius_change_rate: t.f32("radiusChangeRate", d.radius_change_rate),
            use_death_percent: t.bool("useDeathPercent", d.use_death_percent),
            gravity: t.f32("Gravity", d.gravity),
            color_birth: vec4(t, "ColorBirth", d.color_birth),
            color_death: vec4(t, "ColorDeath", d.color_death),
            rotate_speed: t.f32("RotateSpeed", d.rotate_speed),
            rotate_var: t.f32("RotateVar", d.rotate_var),
            fade_in_time: t.f32("m_fadeInTime", d.fade_in_time),
            rate: t.f32("Rate", d.rate),
            num_initial_particles: int("NumInitialParticles", 0),
            texture_name: t.get("TextureName").and_then(|s| s.first()).map(|s| s.trim_matches('"').to_owned()).unwrap_or_default(),
            blend_set: int("BlendSet", 0),
        }
    }

    /// Colour at life fraction `t` (0x5B9B98), before packing.
    pub fn color_at(&self, t: f32) -> Vec4 {
        let f = self.fade_in_time;
        if f > 0.0 && t < f {
            let mut c = self.color_birth;
            c.w *= t / f;
            c
        } else if f > 0.0 {
            self.color_birth.lerp(self.color_death, (t - f) / (1.0 - f))
        } else {
            self.color_birth.lerp(self.color_death, t)
        }
    }

    /// Radius at life fraction `t` when `useDeathPercent` is set (0x5B9AC0 / 0x5B9B20).
    pub fn radius_at(&self, t: f32) -> Vec2 {
        self.radius_birth + (self.radius_birth * self.radius_death_percent - self.radius_birth) * t
    }

    /// Rotation for the wrapped rotation index `i` in [0, 128) (FUN_005B9A88).
    pub fn rotation_at(&self, i: i32) -> f32 {
        self.life * (1.0 - i as f32 / 128.0) * self.rotate_speed
    }
}

/// One particle of an emitter (the 0x2C record).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: Vec3,
    pub velocity: Vec3,
    pub inv_life: f32,
    pub age: f32,
    pub rotation: f32,
    pub tile: u8,
}

/// Uniform in [-v, v] the way the game draws it: `r · (v − (−v)) + (−v)`, r = rand / 32768.
fn spread(rand: &mut GameRand, v: f32) -> f32 {
    rand.next() as f32 * (1.0 / 32768.0) * (v - -v) + -v
}

/// The particle library's frame flag (DAT_00614704 byte +0, FUN_001D97E0 once a game step): set when the step counter
/// DAT_00614708 is a multiple of k = (60 when 1 / step > 45, else 30) / 30 = 2 at the game's 60 Hz; 3 times that
/// offline while player 0's Zone is pressed on (`ability::Gauge::pressed`).
/// It gates the wheel surface particles' triggers, the traffic tyre smoke and the effect's wet-road parts.
#[derive(Clone, Copy, Debug, Default)]
pub struct LibraryFlag {
    /// DAT_00614708.
    pub counter: u32,
    pub set: bool,
}

impl LibraryFlag {
    pub const K: u32 = 2;

    /// FUN_001D97E0's flag part, one game step.
    pub fn step(&mut self, zone: bool) {
        self.counter = self.counter.wrapping_add(1);
        self.set = self.counter % (Self::K * if zone { 3 } else { 1 }) == 0;
    }
}

#[derive(Clone)]
pub struct Emitter {
    pub ptx: Ptx,
    pub position: Vec3,
    /// System velocity added to every spawn (emitter +0x28).
    pub velocity: Vec3,
    pub particles: Vec<Particle>,
    capacity: usize,
    carry: f32,
    /// The `rainParticle` class (FUN_001F0C08, getter vtable 0x624378): its radius getters (vt +0x44 / +0x48) read a
    /// 128-entry table (params +0x160 + 0x30·i) instead of computing `RadiusBirth` .. × `RadiusDeathPercent`.
    pub radius_table: Option<Box<[Vec2; 128]>>,
}

impl Emitter {
    pub fn new(ptx: Ptx, capacity: usize) -> Emitter {
        Emitter { ptx, position: Vec3::ZERO, velocity: Vec3::ZERO, particles: Vec::with_capacity(capacity), capacity, carry: 0.0, radius_table: None }
    }

    /// FUN_001F4528 for each new particle, capped by `NumInitialParticles` and the pool (FUN_001F4C40; the
    /// recycle-oldest flag +0x4D is never set by a tune, so spawning just stops when full).
    pub fn spawn(&mut self, count: usize, rand: &mut GameRand) {
        let cap = (self.ptx.num_initial_particles.max(0) as usize).min(self.capacity);
        for _ in 0..count {
            if self.particles.len() >= cap {
                break;
            }
            let p = &self.ptx;
            let mut life = p.life + spread(rand, p.life_var);
            if life < 0.0 {
                life = -life;
            } else if life == 0.0 {
                life += p.life_var * 0.5;
            }
            let mut position = self.position;
            position.x += spread(rand, p.position_var.x);
            position.y += spread(rand, p.position_var.y);
            position.z += spread(rand, p.position_var.z);
            let mut velocity = p.velocity;
            velocity.x += spread(rand, p.velocity_var.x);
            velocity.y += spread(rand, p.velocity_var.y);
            velocity.z += spread(rand, p.velocity_var.z);
            velocity += self.velocity;
            let rotation = spread(rand, p.rotate_var);
            // The tile-sequence flag (params +0x90) is only ever 0 (constructor), so the tile is random in the range.
            let range = (p.end_tile as i32 - p.start_tile as i32 + 1).max(1);
            let tile = (rand.next() as i32 % range + p.start_tile as i32) as u8;
            self.particles.push(Particle { position, velocity, inv_life: 1.0 / life, age: 0.0, rotation, tile });
        }
    }

    /// FUN_001F49A8 (vt+0x1C): `PositionVar`, `Velocity` and `VelocityVar` turned by the 3 × 3 `rows` (v' = Σ vᵢ ·
    /// rowᵢ), then [`Self::spawn`], then restored.
    pub fn spawn_rotated(&mut self, count: usize, rows: [Vec3; 3], rand: &mut GameRand) {
        let turn = |v: Vec3| rows[0] * v.x + rows[1] * v.y + rows[2] * v.z;
        let saved = (self.ptx.position_var, self.ptx.velocity, self.ptx.velocity_var);
        (self.ptx.position_var, self.ptx.velocity, self.ptx.velocity_var) = (turn(saved.0), turn(saved.1), turn(saved.2));
        self.spawn(count, rand);
        (self.ptx.position_var, self.ptx.velocity, self.ptx.velocity_var) = saved;
    }

    /// FUN_001F50C8.
    pub fn update(&mut self, dt: f32, rand: &mut GameRand) {
        if self.ptx.rate != 0.0 {
            let n = self.carry + self.ptx.rate * dt;
            let whole = n as i32;
            self.carry = n - whole as f32;
            if whole > 0 {
                self.spawn(whole as usize, rand);
            }
        }
        let (g, damp) = (self.ptx.gravity, self.ptx.velocity_damping);
        self.particles.retain_mut(|p| {
            p.age += dt * p.inv_life;
            if p.age > 1.0 {
                return false;
            }
            p.velocity.y += g * dt;
            p.velocity *= Vec3::ONE - damp * dt;
            p.position += p.velocity * dt;
            true
        });
    }
}

/// What the draw (FUN_001F5770) emits per particle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub position: Vec3,
    pub tile: u8,
    pub radius: Vec2,
    pub angle: f32,
    pub color: Vec4,
}

impl Emitter {
    /// FUN_001F5770's per-particle attributes; `dt` is the frame time the game multiplies into the radius change.
    pub fn sprites(&self, dt: f32) -> Vec<Sprite> {
        let p = &self.ptx;
        self.particles
            .iter()
            .map(|q| {
                let i = (q.age * 128.0) as i32;
                let (start, end) = (p.start_tile as i32, p.end_tile as i32);
                let tile = if p.cycle_frames && start != end {
                    let t = (start as f32 + (end - start) as f32 * q.age) as i32;
                    if t > end { (t - start) % (end - start) + start } else { t }
                } else {
                    q.tile as i32
                };
                let radius = if let (true, Some(t)) = (p.use_death_percent, &self.radius_table) {
                    // 0x5B9FC0: entry i (an age of exactly 1 would index past the table; clamped).
                    t[i.clamp(0, 127) as usize]
                } else if p.use_death_percent {
                    p.radius_at(i as f32 / 128.0)
                } else {
                    p.radius_birth + Vec2::splat(p.radius_change_rate * dt * (q.age / q.inv_life))
                };
                let mut r = (-(q.rotation * q.age * 128.0)) as i32;
                if r > 127 {
                    r -= 128;
                }
                if r < 0 {
                    r += 128;
                }
                Sprite { position: q.position, tile: tile as u8, radius, angle: p.rotation_at(r), color: p.color_at(i as f32 / 128.0) }
            })
            .collect()
    }
}

/// An `asBirthRule` tune (registration 0x450D68, defaults FUN_00450510).
#[derive(Clone, Debug, PartialEq)]
pub struct BirthRule {
    pub position: Vec3,
    pub position_var: Vec3,
    pub velocity: Vec3,
    pub velocity_var: Vec3,
    pub life: f32,
    pub life_var: f32,
    pub mass: f32,
    pub mass_var: f32,
    pub radius: f32,
    pub radius_var: f32,
    pub d_radius: f32,
    pub d_radius_var: f32,
    pub drag: f32,
    pub drag_var: f32,
    pub damp: f32,
    pub damp_var: f32,
    pub spew_rate: f32,
    pub spew_time_limit: f32,
    pub gravity: f32,
    pub height: f32,
    pub intensity: f32,
    /// `Color` as stored (s32 at +0x80): bytes r, g, b, a in memory order.
    pub color: [u8; 4],
    pub d_alpha: i32,
    pub d_alpha_var: i32,
    pub d_rotation: i32,
    pub d_rotation_var: i32,
    pub tex_frame_start: i32,
    pub tex_frame_end: i32,
    pub initial_blast: i32,
    pub birth_flags: u32,
}

impl Default for BirthRule {
    fn default() -> BirthRule {
        BirthRule {
            position: Vec3::ZERO,
            position_var: Vec3::ZERO,
            velocity: Vec3::ZERO,
            velocity_var: Vec3::ZERO,
            life: 1.0,
            life_var: 0.0,
            mass: 1.0,
            mass_var: 0.0,
            radius: 1.0,
            radius_var: 0.0,
            d_radius: 0.0,
            d_radius_var: 0.0,
            drag: 1.0,
            drag_var: 0.0,
            damp: 0.0,
            damp_var: 0.0,
            spew_rate: 0.0,
            spew_time_limit: 0.0,
            gravity: -9.8,
            height: 0.0,
            intensity: 1.0,
            color: [0xFF; 4],
            d_alpha: 0,
            d_alpha_var: 0,
            d_rotation: 0,
            d_rotation_var: 0,
            tex_frame_start: 0,
            tex_frame_end: 0,
            initial_blast: 0,
            birth_flags: 0,
        }
    }
}

/// Birth flags (rule +0xA0, kept per particle).
pub const BIRTH_BOUNCE: u32 = 2;
pub const BIRTH_CYCLE_FRAMES: u32 = 4;
pub const BIRTH_STICK: u32 = 8;

impl BirthRule {
    pub fn from_tune(t: &Tune) -> BirthRule {
        let d = BirthRule::default();
        let int = |k: &str, v: i64| t.get(k).and_then(|s| s.first()).and_then(|s| s.parse().ok()).unwrap_or(v);
        BirthRule {
            position: t.vec3("Position", d.position),
            position_var: t.vec3("PositionVar", d.position_var),
            velocity: t.vec3("Velocity", d.velocity),
            velocity_var: t.vec3("VelocityVar", d.velocity_var),
            life: t.f32("Life", d.life),
            life_var: t.f32("LifeVar", d.life_var),
            mass: t.f32("Mass", d.mass),
            mass_var: t.f32("MassVar", d.mass_var),
            radius: t.f32("Radius", d.radius),
            radius_var: t.f32("RadiusVar", d.radius_var),
            d_radius: t.f32("DRadius", d.d_radius),
            d_radius_var: t.f32("DRadiusVar", d.d_radius_var),
            drag: t.f32("Drag", d.drag),
            drag_var: t.f32("DragVar", d.drag_var),
            damp: t.f32("Damp", d.damp),
            damp_var: t.f32("DampVar", d.damp_var),
            spew_rate: t.f32("SpewRate", d.spew_rate),
            spew_time_limit: t.f32("SpewTimeLimit", d.spew_time_limit),
            gravity: t.f32("Gravity", d.gravity),
            height: t.f32("Height", d.height),
            intensity: t.f32("Intensity", d.intensity),
            color: (int("Color", -1) as i32).to_le_bytes(),
            d_alpha: int("DAlpha", 0) as i32,
            d_alpha_var: int("DAlphaVar", 0) as i32,
            d_rotation: int("DRotation", 0) as i32,
            d_rotation_var: int("DRotationVar", 0) as i32,
            tex_frame_start: int("TexFrameStart", 0) as i32,
            tex_frame_end: int("TexFrameEnd", 0) as i32,
            initial_blast: int("InitialBlast", 0) as i32,
            birth_flags: int("BirthFlags", 0) as u32,
        }
    }
}

/// One birth-rule particle (the 0x2C record plus its side arrays).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BirthParticle {
    pub position: Vec3,
    pub radius: f32,
    pub velocity: Vec3,
    pub life: f32,
    pub inv_mass: f32,
    pub drag: f32,
    pub damp: f32,
    pub gravity: f32,
    pub d_radius: f32,
    pub d_alpha: i8,
    pub d_rotation: i8,
    pub frame_start: u8,
    pub frame_end: u8,
    pub rgba: [u8; 4],
    pub rotation: u8,
    pub frame: u8,
    pub flags: u32,
    pub height: f32,
}

/// The birth-rule pool (FUN_00451368): birth FUN_00450628, spawn FUN_00451C88, update FUN_00451648.
pub struct BirthSystem {
    pub particles: Vec<BirthParticle>,
    pub capacity: usize,
    /// System intensity (+0x60), multiplied into each particle's rgb at spawn.
    pub intensity: f32,
    /// Wind (+0x70) added to the velocity for drag.
    pub wind: Vec3,
    /// System clock (+0x50) and spew carry (+0x68).
    pub time: f32,
    spew_carry: f32,
}

/// value + var × (r − 0.5): the birth rule's full-width variation.
fn vary(rand: &mut GameRand, value: f32, var: f32) -> f32 {
    value + var * (rand.next() as f32 * (1.0 / 32768.0) - 0.5)
}

impl BirthSystem {
    pub fn new(capacity: usize) -> BirthSystem {
        BirthSystem { particles: Vec::with_capacity(capacity), capacity, intensity: 1.0, wind: Vec3::ZERO, time: 0.0, spew_carry: 0.0 }
    }

    /// FUN_00451C88 → FUN_00450628 for `count` particles (capped by the pool), in the game's rand order.
    pub fn spawn(&mut self, rule: &BirthRule, count: usize, rand: &mut GameRand) {
        for _ in 0..count.min(self.capacity - self.particles.len()) {
            let velocity = Vec3::new(
                vary(rand, rule.velocity.x, rule.velocity_var.x),
                vary(rand, rule.velocity.y, rule.velocity_var.y),
                vary(rand, rule.velocity.z, rule.velocity_var.z),
            );
            let inv_mass = 1.0 / vary(rand, rule.mass, rule.mass_var);
            let life = vary(rand, rule.life, rule.life_var);
            let drag = vary(rand, rule.drag, rule.drag_var);
            let damp = vary(rand, rule.damp, rule.damp_var);
            let frame = if rule.birth_flags & BIRTH_CYCLE_FRAMES == 0 {
                let range = (rule.tex_frame_end - rule.tex_frame_start + 1).max(1);
                (rand.next() as i32 % range + rule.tex_frame_start) as u8
            } else {
                rule.tex_frame_start as u8
            };
            let radius = vary(rand, rule.radius, rule.radius_var);
            let position = Vec3::new(
                vary(rand, rule.position.x, rule.position_var.x),
                vary(rand, rule.position.y, rule.position_var.y),
                vary(rand, rule.position.z, rule.position_var.z),
            );
            let d_radius = vary(rand, rule.d_radius, rule.d_radius_var);
            let d_alpha = vary(rand, rule.d_alpha as f32, rule.d_alpha_var as f32) as i32 as i8;
            let d_rotation = vary(rand, rule.d_rotation as f32, rule.d_rotation_var as f32) as i32 as i8;
            let mut rgba = rule.color;
            for c in &mut rgba[..3] {
                *c = (*c as f32 * self.intensity) as i32 as u8;
            }
            self.particles.push(BirthParticle {
                position,
                radius,
                velocity,
                life,
                inv_mass,
                drag,
                damp,
                gravity: rule.gravity,
                d_radius,
                d_alpha,
                d_rotation,
                frame_start: rule.tex_frame_start as u8,
                frame_end: rule.tex_frame_end as u8,
                rgba,
                rotation: 0,
                frame,
                flags: rule.birth_flags,
                height: rule.height,
            });
        }
    }

    /// FUN_00451648's spew: the clock advances and, until `SpewTimeLimit` (0 = forever), `SpewRate` × dt × the
    /// distance factor particles spawn with the fraction carried. The factor (FUN_00451530) is always 1: its two
    /// ends (DAT_00715518 / 1C) are both set to 1.0 by FUN_00451158 and nothing else writes them.
    pub fn spew(&mut self, rule: &BirthRule, dt: f32, rand: &mut GameRand) {
        self.time += dt;
        if rule.spew_time_limit != 0.0 && rule.spew_time_limit <= self.time {
            return;
        }
        let n = rule.spew_rate * dt + self.spew_carry;
        self.spew_carry = n - (n as i32) as f32;
        if n >= 1.0 {
            self.spawn(rule, n as usize, rand);
        }
    }

    /// FUN_00451648's per-particle part (call `spew` first for a spewing rule).
    pub fn update(&mut self, dt: f32) {
        let k = dt * 60.0;
        let wind = self.wind;
        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.life -= dt;
            if p.life <= 0.0 || p.position.y < -50.0 || p.rgba[3] == 0 {
                // Removed by moving the last particle into its slot.
                self.particles.swap_remove(i);
                continue;
            }
            let w = p.velocity + wind;
            let f = -w.length() * p.drag;
            p.velocity.x += dt * w.x * f;
            p.velocity.y += dt * (w.y * f + p.gravity);
            p.velocity.z += dt * w.z * f;
            p.position += dt * p.velocity;
            if p.d_alpha != 0 && p.rgba[3] != 0 {
                let a = p.rgba[3] as i32 + (p.d_alpha as f32 * k) as i32;
                p.rgba[3] = if a < 0 { 0 } else { a as u8 };
            }
            p.rotation = p.rotation.wrapping_add((p.d_rotation as f32 * k) as i32 as u8);
            p.radius += p.d_radius * k;
            if p.flags & BIRTH_STICK != 0 && p.position.y < p.height {
                p.position.y = p.height;
                p.gravity = 0.0;
                p.velocity = Vec3::ZERO;
                p.life = 0.0;
            } else if p.flags & BIRTH_BOUNCE != 0 && p.position.y < p.height + p.radius {
                p.position.y = p.height;
                if p.velocity.y < 0.0 {
                    p.velocity.x *= p.damp;
                    p.velocity.z *= p.damp;
                    p.velocity.y = -p.velocity.y * p.damp;
                }
            }
            if p.flags & BIRTH_CYCLE_FRAMES != 0 && p.frame_start < p.frame_end {
                let (s, e) = (p.frame_start as i32, p.frame_end as i32);
                p.frame = ((p.frame as i8 as i32 - (s - 1)) % (e - s) + s) as u8;
            }
            i += 1;
        }
    }
}

/// The roadside-debris paper system (FUN_001F0DC8; docs/formats/particles.md "Roadside debris"): tumbling quads
/// with four independently moving corners. Fields as in the paper params block.
#[derive(Clone, Debug, PartialEq)]
pub struct PaperParams {
    pub air_direction: Vec3,
    pub gravity: f32,
    pub wind_force: f32,
    pub torque_dampen: f32,
    pub rand_factor: f32,
    pub wiggle_rate: f32,
    pub wiggle_amount: f32,
}

impl PaperParams {
    /// Constructor 0x1F0DC8 defaults with FUN_001CE108's overrides for the city trash system (no `trash.fx` exists).
    pub fn city_trash() -> PaperParams {
        PaperParams {
            air_direction: Vec3::Y,
            gravity: f32::from_bits(0xC085999A),
            wind_force: f32::from_bits(0x40C3BE77),
            torque_dampen: f32::from_bits(0x3D851EB8),
            rand_factor: f32::from_bits(0x419B51EC),
            wiggle_rate: f32::from_bits(0x4016A7F0),
            wiggle_amount: f32::from_bits(0x3F1AE148),
        }
    }
}

/// One paper particle (the 0x100 record at +0x10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    /// Basis rows (row-vector convention: world = local.x·rows[0] + local.y·rows[1] + local.z·rows[2] + centre).
    pub rows: [Vec3; 3],
    pub centre: Vec3,
    pub local: [Vec3; 4],
    pub world: [Vec3; 4],
    pub phase: [f32; 4],
    pub velocity: [Vec3; 4],
    pub spin: Vec3,
    pub inv_life: f32,
    pub age: f32,
    pub tile: u8,
    pub rgb: [u8; 3],
    /// Per-particle damping (the system field +0x90 set from `VelocityDamping.x` at the last spawn).
    pub damping: f32,
}

/// rand in [−1, 1]: 2r − 1.
fn signed(rand: &mut GameRand) -> f32 {
    let r = rand.next() as f32 * (1.0 / 32768.0);
    r + r - 1.0
}

/// FUN_0023F088 (M = M · R(angle, axis), rows convention): each basis row rotated by the axis-angle rotation.
fn rotate_rows(rows: &mut [Vec3; 3], angle: f32, axis: Vec3) {
    if angle == 0.0 || axis == Vec3::ZERO {
        return;
    }
    let r = glam::Mat3::from_axis_angle(axis.normalize(), angle);
    for row in rows.iter_mut() {
        *row = r * *row;
    }
}

pub struct PaperSystem {
    pub params: PaperParams,
    pub particles: Vec<Paper>,
    pub capacity: usize,
}

impl PaperSystem {
    pub fn new(params: PaperParams, capacity: usize) -> PaperSystem {
        PaperSystem { params, particles: Vec::with_capacity(capacity), capacity }
    }

    /// FUN_001F1780 → FUN_001F1B00: one paper from a `ptx` (size `RadiusBirth`, `PositionVar`, `Velocity`,
    /// `VelocityVar`, `Life` / `LifeVar`, tiles, damping `VelocityDamping.x`) at `position` with colour `rgb` (0..1).
    /// The spawn matrix 0x6BBB70 is the identity (static initialiser 0x242898).
    pub fn spawn(&mut self, ptx: &Ptx, position: Vec3, rgb: Vec3, rand: &mut GameRand) {
        if self.particles.len() >= self.capacity {
            return;
        }
        let (pv, size) = (ptx.position_var, ptx.radius_birth);
        let mut centre = Vec3::new(
            position.x + pv.x * signed(rand),
            position.y + pv.y * signed(rand),
            position.z + pv.z * signed(rand),
        );
        let local = [
            Vec3::new(-size.x, size.y, 0.0),
            Vec3::new(size.x, size.y, 0.0),
            Vec3::new(-size.x, -size.y, 0.0),
            Vec3::new(size.x, -size.y, 0.0),
        ];
        let r = rand.next() as f32 * (1.0 / 32768.0);
        let life = (ptx.life + r * (ptx.life_var - -ptx.life_var) + -ptx.life_var).max(0.0);
        let ax = signed(rand);
        let az = signed(rand);
        let angle = signed(rand);
        let mut rows = [Vec3::X, Vec3::Y, Vec3::Z];
        rotate_rows(&mut rows, angle, Vec3::new(ax, 0.0, az));
        centre.x += spread(rand, pv.x);
        centre.y += spread(rand, pv.y);
        centre.z += spread(rand, pv.z);
        let mut phase = [0.0; 4];
        let mut world = [Vec3::ZERO; 4];
        let mut velocity = [Vec3::ZERO; 4];
        for i in 0..4 {
            phase[i] = rand.next() as f32 * (1.0 / 32768.0) * 6.28 - 3.14;
            world[i] = local[i].x * rows[0] + local[i].y * rows[1] + local[i].z * rows[2] + centre;
            velocity[i] = Vec3::new(
                spread(rand, ptx.velocity_var.x) + ptx.velocity.x,
                spread(rand, ptx.velocity_var.y) + ptx.velocity.y,
                spread(rand, ptx.velocity_var.z) + ptx.velocity.z,
            );
        }
        let range = (ptx.end_tile as i32 - ptx.start_tile as i32 + 1).max(1);
        let tile = (rand.next() as i32 % range + ptx.start_tile as i32) as u8;
        let rgb = [(rgb.x * 255.0) as i32 as u8, (rgb.y * 255.0) as i32 as u8, (rgb.z * 255.0) as i32 as u8];
        self.particles.push(Paper {
            rows,
            centre,
            local,
            world,
            phase,
            velocity,
            spin: Vec3::ZERO,
            inv_life: 1.0 / life,
            age: 0.0,
            tile,
            rgb,
            damping: ptx.velocity_damping.x,
        });
    }

    /// FUN_001F18A0 / FUN_001F2450.
    pub fn update(&mut self, dt: f32, rand: &mut GameRand) {
        let q = self.params.clone();
        self.particles.retain_mut(|p| {
            p.age += dt * p.inv_life;
            if p.age > 1.0 {
                return false;
            }
            let n = p.rows[2];
            let mut sum = Vec3::ZERO;
            for v in p.velocity.iter_mut() {
                v.y += q.gravity * dt;
                let lift = q.wind_force * (-n.z * q.air_direction.z + -n.y * q.air_direction.y + -n.x * q.air_direction.x);
                let rx = spread(rand, q.rand_factor);
                let ry = spread(rand, q.rand_factor);
                let rz = spread(rand, q.rand_factor);
                *v += dt * (lift * -n + Vec3::new(rx, ry, rz));
                *v -= *v * p.damping * dt;
                sum += *v;
            }
            let mut torque = Vec3::ZERO;
            for i in 0..4 {
                torque += (p.world[i] - p.centre).cross(p.velocity[i]);
            }
            p.spin += dt * q.torque_dampen * torque;
            rotate_rows(&mut p.rows, p.spin.x, Vec3::X);
            rotate_rows(&mut p.rows, p.spin.y, Vec3::Y);
            rotate_rows(&mut p.rows, p.spin.z, Vec3::Z);
            p.centre += dt * sum * 0.25;
            if p.centre.y < 0.25 {
                p.centre.y = 0.25;
            }
            for i in 0..4 {
                p.phase[i] += q.wiggle_rate * dt;
                let l = p.local[i];
                p.world[i] = l.x * p.rows[0] + l.y * p.rows[1] + l.z * p.rows[2] + p.centre;
            }
            true
        });
    }

    /// FUN_001F2A90's vertices: corners with z += sin(phase) · WiggleAmount, and the colour
    /// c / 2 · (1 + max(0, rows[1].y)) as 0..255 bytes (alpha 0x80 = PS2 opaque).
    pub fn quad(&self, p: &Paper) -> ([Vec3; 4], [u8; 4]) {
        let mut v = p.world;
        for i in 0..4 {
            v[i].z += p.phase[i].sin() * self.params.wiggle_amount;
        }
        let up = p.rows[1].y.max(0.0);
        let c = |x: u8| (x as f32 * 0.5 * up + x as f32 * 0.5) as i32 as u8;
        (v, [c(p.rgb[0]), c(p.rgb[1]), c(p.rgb[2]), 0x80])
    }
}

impl Ptx {
    /// A prop effect entry's `ptx` part (`mc3_assets::prop::EffectEntry`, the same field offsets). Its texture is the
    /// city's shared particle sheet (+0x150 set by FUN_001EFAE8 at the type fixup).
    pub fn from_entry(e: &mc3_assets::prop::EffectEntry) -> Ptx {
        Ptx {
            life: e.life,
            life_var: e.life_var,
            position_var: e.position_var,
            velocity: e.velocity,
            velocity_var: e.velocity_var,
            velocity_damping: e.velocity_damping,
            start_tile: e.start_tile,
            end_tile: e.end_tile,
            cycle_frames: e.cycle_frames,
            radius_birth: e.radius_birth,
            radius_death_percent: e.radius_death_percent,
            radius_change_rate: e.radius_change_rate,
            use_death_percent: e.use_death_percent,
            gravity: e.gravity,
            color_birth: e.color_birth,
            color_death: e.color_death,
            rotate_speed: e.rotate_speed,
            rotate_var: e.rotate_var,
            fade_in_time: e.fade_in_time,
            rate: 0.0,
            num_initial_particles: 0,
            texture_name: String::new(),
            blend_set: e.blend_set,
        }
    }
}

/// FUN_001F3D10's colour pack: each channel's byte (int)(c · 255) & 0xFF, the alpha byte's (b + 1) >> 1 (the PS2
/// scale, 0x80 = 1.0); r in the low byte.
pub fn pack_pool_color(c: Vec4) -> u32 {
    let b = |x: f32| (x * 255.0) as i32 as u32 & 0xFF;
    b(c.x) | b(c.y) << 8 | b(c.z) << 16 | ((b(c.w) + 1) >> 1) << 24
}

/// FUN_001F2E28(t, k, a, b): per byte, the float 1 + byte / 256 (the byte in mantissa bits 15..22) lerped by `t`, and
/// the byte read back from the mantissa (floor of 256 · (x − 1)); the alpha's lerp is scaled by `k` about 1 first.
pub fn lerp_pool_color(t: f32, k: f32, a: u32, b: u32) -> u32 {
    let f = |c: u32, shift: u32| f32::from_bits((c >> shift & 0xFF) << 15 | 0x3F80_0000);
    let back = |x: f32| (x.to_bits() & 0x7F_FFFF) >> 15;
    let ch = |shift: u32| {
        let (x, y) = (f(a, shift), f(b, shift));
        x + t * (y - x)
    };
    let alpha = (ch(24) - 1.0) * k + 1.0;
    back(ch(0)) | back(ch(8)) << 8 | back(ch(16)) << 16 | back(alpha) << 24
}

/// One shared-pool particle (the 0x34-byte record).
#[derive(Clone, Debug)]
pub struct PoolParticle {
    pub position: Vec3,
    pub velocity: Vec3,
    /// +0x18 / +0x1C.
    pub inv_life: f32,
    pub age: f32,
    /// +0x20.
    pub rotation: f32,
    /// +0x24: the params it was spawned from.
    pub params: std::sync::Arc<Ptx>,
    /// +0x28 / +0x2C: the packed birth and death colours at the spawn.
    pub birth: u32,
    pub death: u32,
    /// +0x30.
    pub tile: u8,
    /// +0x31: settles on the cars (the pool's +0x34 at the spawn).
    pub settle: bool,
}

/// The shared particle pool (particles.md "Shared particle pool"; DAT_00617F6C, built at 0x392738 by FUN_001F2FE0
/// with 256 records and listed in the particle library DAT_00614704, which updates it once a frame; its texture
/// +0x2C is the city's shared particle sheet DAT_00617F70 cut into 8 × 8 tiles (+0x30 = 8, set at 0x391F6C)). The
/// props' effect entries spawn into it (FUN_001F4288).
#[derive(Clone, Debug)]
pub struct SharedPool {
    /// The ring (+4), the next slot +0x14 (the oldest is overwritten).
    pub ring: Vec<Option<PoolParticle>>,
    pub next: usize,
    /// +0x34: copied into each spawn's settle flag.
    pub settle: bool,
}

/// FUN_001F2FE0's size at 0x39273C.
pub const POOL_SIZE: usize = 256;
/// The shared sheet's tiles per row and column (pool +0x30, FUN_0031E7D8).
pub const POOL_TILES: u32 = 8;
/// The params' +0x8C (30, set by the constructor FUN_001EF7F0 and never by a tune): tiles a second with `cycleFrames`.
pub const TILE_RATE: f32 = 30.0;

impl Default for SharedPool {
    fn default() -> SharedPool {
        SharedPool { ring: vec![None; POOL_SIZE], next: 0, settle: false }
    }
}

/// What the pool's draw (FUN_001F3170) emits per particle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoolSprite {
    pub position: Vec3,
    pub tile: u32,
    /// The packed colour (PS2 scale).
    pub color: u32,
    pub radius: Vec2,
    pub angle: f32,
}

impl SharedPool {
    /// FUN_001F3D10(pool, from, count, params): `count` records at the ring's next slots.
    pub fn spawn(&mut self, from: Vec3, count: usize, params: &std::sync::Arc<Ptx>, rand: &mut GameRand) {
        let p = &**params;
        for _ in 0..count {
            let mut life = p.life + rand.next() as f32 * (1.0 / 32768.0) * (p.life_var - -p.life_var) + -p.life_var;
            if life < 0.0 {
                life = -life;
            } else if life == 0.0 {
                life += p.life_var * 0.5;
            }
            let position = Vec3::new(from.x + spread(rand, p.position_var.x), from.y + spread(rand, p.position_var.y), from.z + spread(rand, p.position_var.z));
            let velocity = Vec3::new(p.velocity.x + spread(rand, p.velocity_var.x), p.velocity.y + spread(rand, p.velocity_var.y), p.velocity.z + spread(rand, p.velocity_var.z));
            let rotation = spread(rand, p.rotate_var);
            // The tile-sequence flag +0x90 is 0 in every entry (as in every tune), so the tile is random in the range.
            let range = p.end_tile as i32 - p.start_tile as i32 + 1;
            let tile = if range == 0 { p.start_tile as u8 } else { ((rand.next() as i32 % range) as u8).wrapping_add(p.start_tile as u8) };
            self.ring[self.next] = Some(PoolParticle {
                position,
                velocity,
                inv_life: 1.0 / life,
                age: 0.0,
                rotation,
                params: params.clone(),
                birth: pack_pool_color(p.color_birth),
                death: pack_pool_color(p.color_death),
                tile,
                settle: self.settle,
            });
            self.next = (self.next + 1) % self.ring.len();
        }
    }

    /// FUN_001F4288(pool, from, count, frame, params): `PositionVar`, `Velocity` and `VelocityVar` turned by the 3 × 3
    /// `rows` (v' = Σ vᵢ · rowᵢ) for the spawn.
    pub fn spawn_rotated(&mut self, from: Vec3, count: usize, rows: [Vec3; 3], params: &Ptx, rand: &mut GameRand) {
        let turn = |v: Vec3| rows[0] * v.x + rows[1] * v.y + rows[2] * v.z;
        let p = std::sync::Arc::new(Ptx { position_var: turn(params.position_var), velocity: turn(params.velocity), velocity_var: turn(params.velocity_var), ..params.clone() });
        self.spawn(from, count, &p, rand);
    }

    /// FUN_001F3800 (once a frame, `dt` = DAT_00618E20): each record ages by dt / life; a living one (age ≤ 1) with the
    /// settle flag that is within 3 m of a car in x / z and between its height and 1 m above stops when rising and is
    /// put at the car's height (`cars`: the vehicle list's matrix positions, the first in list order that matches);
    /// then v.y += `Gravity` · dt, v ·= 1 − `VelocityDamping` · dt per axis, p += v · dt.
    pub fn update(&mut self, dt: f32, cars: &[Vec3]) {
        for slot in self.ring.iter_mut() {
            let Some(q) = slot else { continue };
            q.age += dt * q.inv_life;
            if 1.0 < q.age {
                *slot = None;
                continue;
            }
            if q.settle {
                for c in cars {
                    let (dx, dz) = (q.position.x - c.x, q.position.z - c.z);
                    if dx * dx + dz * dz <= 9.0 && c.y <= q.position.y && q.position.y <= c.y + 1.0 {
                        if 0.0 < q.velocity.y {
                            q.velocity = Vec3::ZERO;
                        }
                        if c.y < q.position.y {
                            q.position.y = c.y;
                        }
                        break;
                    }
                }
            }
            q.velocity.y += q.params.gravity * dt;
            q.velocity *= Vec3::ONE - q.params.velocity_damping * dt;
            q.position += q.velocity * dt;
        }
    }

    /// FUN_001F3170: the two draw lists (normal blend for `BlendSet` ≠ 2, additive for 2), each in ring order. The
    /// rotation index r = −(rotation · age · 128) wrapped into [0, 128), angle `RotateSpeed` · `Life` · (1 − r / 128)
    /// (vt+0x40); the tile with `cycleFrames` and a range: stored + seconds alive · 30, past the end wrapped into the
    /// range; the colour the birth → death lerp by age (FUN_001F2E28 with k = 1); the radius in the normal list
    /// `RadiusBirth` + `radiusChangeRate` · `dt` without `useDeathPercent`, else (and always in the additive list) the
    /// death-percent radius at ⌊age · 128⌋ / 128 (vt+0x48).
    pub fn sprites(&self, dt: f32) -> (Vec<PoolSprite>, Vec<PoolSprite>) {
        let (mut normal, mut additive) = (Vec::new(), Vec::new());
        for q in self.ring.iter().flatten() {
            let p = &q.params;
            let add = p.blend_set == 2;
            let mut r = (-(q.rotation * q.age * 128.0)) as i32;
            if r > 127 {
                r -= 128;
            }
            if r < 0 {
                r += 128;
            }
            let (start, end) = (p.start_tile as i32, p.end_tile as i32);
            let mut tile = q.tile as i32;
            if p.cycle_frames && start != end {
                tile = (q.tile as f32 + q.age / q.inv_life * TILE_RATE) as i32;
                if end < tile {
                    tile = (tile - start) % (end - start) + start;
                }
            }
            let i = (q.age * 128.0) as i32;
            let radius = if !add && !p.use_death_percent { p.radius_birth + Vec2::splat(p.radius_change_rate * dt) } else { p.radius_at(i as f32 / 128.0) };
            let s = PoolSprite { position: q.position, tile: tile as u32, color: lerp_pool_color(q.age, 1.0, q.birth, q.death), radius, angle: p.rotation_at(r) };
            if add { additive.push(s) } else { normal.push(s) }
        }
        (normal, additive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FUN_001D97E0 at 60 Hz: every second step, every sixth in Zone.
    #[test]
    fn the_library_flag_is_set_every_second_step() {
        let mut f = LibraryFlag::default();
        let seq: Vec<bool> = (0..4).map(|_| {
            f.step(false);
            f.set
        }).collect();
        assert_eq!(seq, vec![false, true, false, true]);
        assert_eq!((5..=12).filter(|_| { f.step(true); f.set }).count(), 2);
    }

    #[test]
    fn a_rotated_spawn_turns_the_spread_and_velocity_then_restores_them() {
        let ptx = Ptx { position_var: Vec3::new(1.0, 0.0, 0.0), velocity: Vec3::new(0.0, 0.0, 2.0), velocity_var: Vec3::ZERO, num_initial_particles: 64, life: 1.0, ..Ptx::default() };
        let mut e = Emitter::new(ptx, 64);
        // A quarter turn: x → z, z → −x.
        let rows = [Vec3::Z, Vec3::Y, -Vec3::X];
        e.spawn_rotated(32, rows, &mut GameRand::new(7));
        assert!(e.particles.iter().all(|p| p.position.x == 0.0 && p.position.z.abs() <= 1.0 && p.velocity.abs_diff_eq(Vec3::new(-2.0, 0.0, 0.0), 1e-6)));
        assert!(e.particles.iter().any(|p| p.position.z.abs() > 0.1));
        assert_eq!((e.ptx.position_var, e.ptx.velocity), (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 2.0)));
    }

    #[test]
    fn paper_spawns_flutters_and_expires() {
        let leaves = Ptx { radius_birth: Vec2::splat(0.19), life: 4.0, life_var: 0.0, velocity: Vec3::new(0.0, 3.3, 0.0), start_tile: 45, end_tile: 47, ..Ptx::default() };
        let mut sys = PaperSystem::new(PaperParams::city_trash(), 64);
        let mut rand = GameRand::new(3);
        sys.spawn(&leaves, Vec3::new(10.0, 1.0, 5.0), Vec3::splat(0.5), &mut rand);
        let p = sys.particles[0];
        assert!((45..=47).contains(&p.tile));
        assert_eq!(p.rgb, [127; 3]);
        assert!((p.centre - Vec3::new(10.0, 1.0, 5.0)).length() < 1e-6);
        for _ in 0..60 {
            sys.update(1.0 / 60.0, &mut rand);
        }
        let p = sys.particles[0];
        assert!((p.age - 0.25).abs() < 1e-4);
        assert!(p.centre.y >= 0.25);
        // Corners stay rigid around the centre.
        assert!(((p.world[0] - p.world[3]).length() - 2.0 * 0.19 * 2f32.sqrt()).abs() < 1e-3);
        for _ in 0..200 {
            sys.update(1.0 / 60.0, &mut rand);
        }
        assert!(sys.particles.is_empty());
    }

    #[test]
    fn birth_rule_reads_and_bounces() {
        let t = Tune::parse("type: a\nasBirthRule {\n  Velocity 0 -2 0 \n  Life 2 \n  Drag 0 \n  Damp 0.5 \n  Radius 0.1 \n  Gravity 0 \n  Color 513250952 \n  BirthFlags 2 \n  Height 0 \n  Position 0 0.05 0 \n}\n");
        let rule = BirthRule::from_tune(&t);
        assert_eq!(rule.color, 513250952i32.to_le_bytes());
        let mut sys = BirthSystem::new(128);
        sys.spawn(&rule, 1, &mut GameRand::new(7));
        sys.update(0.1);
        let p = sys.particles[0];
        // Fell below height + radius: put at the height and bounced at half speed.
        assert_eq!(p.position.y, 0.0);
        assert!((p.velocity.y - 1.0).abs() < 1e-6);
        sys.update(2.0);
        assert!(sys.particles.is_empty());
        let spewer = BirthRule { spew_rate: 30.0, spew_time_limit: 0.1, ..BirthRule::default() };
        let mut rand = GameRand::new(1);
        sys.spew(&spewer, 0.05, &mut rand);
        assert_eq!(sys.particles.len(), 1);
        sys.spew(&spewer, 0.05, &mut rand);
        assert_eq!(sys.particles.len(), 1);
    }

    const SMOKE: &str = "type: a\nptx {\n  TextureName \"\"\t\n  PositionVar 0.1 0.1 0.1 \n  RadiusBirth 0.5 0.5\n  RadiusDeathPercent 3.0 \n  Life 2.0 \n  LifeVar 0.0 \n  Velocity 0 0 0 \n  VelocityVar 0.4 0.4 0.4 \n  VelocityDamping 0.5 0.5 0.5 \n  Gravity 0.4 \n  ColorBirth 1 1 1 0.2 \n  ColorDeath 1 1 1 0 \n  NumInitialParticles 4 \n  Rate 0 \n}\n";

    #[test]
    fn reads_ptx_fields() {
        let p = Ptx::from_tune(&Tune::parse(SMOKE));
        assert_eq!(p.life, 2.0);
        assert_eq!(p.radius_birth, Vec2::splat(0.5));
        assert_eq!(p.num_initial_particles, 4);
        assert!(p.use_death_percent);
        assert_eq!(p.radius_at(1.0), Vec2::splat(1.5));
        assert_eq!(p.color_at(0.5).w, 0.1);
    }

    #[test]
    fn fade_in_ramps_alpha_then_lerps() {
        let p = Ptx { fade_in_time: 0.25, color_birth: Vec4::new(1.0, 1.0, 1.0, 0.8), color_death: Vec4::ZERO, ..Ptx::default() };
        assert!((p.color_at(0.125).w - 0.4).abs() < 1e-6);
        assert!((p.color_at(0.625).w - 0.4).abs() < 1e-6);
    }

    #[test]
    fn emitter_caps_ages_and_integrates() {
        let mut rand = GameRand::new(1);
        let mut e = Emitter::new(Ptx::from_tune(&Tune::parse(SMOKE)), 256);
        e.spawn(10, &mut rand);
        assert_eq!(e.particles.len(), 4);
        let v0 = e.particles[0].velocity;
        e.update(0.5, &mut rand);
        let p = e.particles[0];
        assert!((p.age - 0.25).abs() < 1e-6);
        assert!((p.velocity.x - v0.x * 0.75).abs() < 1e-6);
        assert!((p.velocity.y - (v0.y + 0.2) * 0.75).abs() < 1e-6);
        let s = e.sprites(0.5)[0];
        assert_eq!(s.radius, Vec2::splat(0.5 + 1.0 * 32.0 / 128.0));
        assert!((s.color.w - 0.2 * (1.0 - 32.0 / 128.0)).abs() < 1e-6);
        e.update(1.6, &mut rand);
        assert!(e.particles.is_empty());
    }
}

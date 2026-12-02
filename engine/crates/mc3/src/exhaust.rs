//! The car exhaust effect's nitro and nitro-puff emitters (particles.md "Car exhaust effect", FUN_002ED808): spawned
//! at the car's exhaust outlets (the `b<n>_exhaust<k>` / `carexhaust<k>` bone frames) and drawn as additive
//! camera-facing sprites from `fx_carparticles_4x4` (4 × 4 tiles; FUN_002ED250 binds it to every car-effect emitter).
//!
//! Not ported: the smoke and backfire-flame emitters, the outlet tables' side-exhaust selection (`UseSideExhaust`),
//! the nitrous colour (the emitter's colour argument; GU-53) and the VU sprite program's exact quad (GU-53).

use crate::particles::{Emitter, Ptx, Sprite};
use crate::sound::GameRand;
use glam::{Mat3, Mat4, Vec3, Vec4};
use mc3_render::DynTri;

/// One outlet: its frame in car space (rows as the game keeps them) and position.
#[derive(Clone, Copy, Debug)]
pub struct Outlet {
    pub rows: [Vec3; 3],
    pub position: Vec3,
}

pub struct ExhaustFx {
    pub outlets: Vec<Outlet>,
    pub nitro: Emitter,
    pub puff: Emitter,
    /// Effect +0x88 / +0x8C.
    pub intensity: f32,
    pub puff_amount: f32,
    /// +0x92 (firing) / +0x91 (a start or end edge).
    pub firing: bool,
    pub edge: bool,
}

impl ExhaustFx {
    /// The outlets for the car's rear bumper (carcfg `RearBumperIdx`): `b<idx>_exhaust0/1`, else `carexhaust0/1`.
    pub fn outlets_for(tags: &[(String, [f32; 12])], rear_bumper: i32) -> Vec<Outlet> {
        let pick = |prefix: String| -> Vec<Outlet> {
            (0..2)
                .filter_map(|k| tags.iter().find(|(n, _)| *n == format!("{prefix}{k}")))
                .map(|(_, m)| Outlet {
                    rows: [Vec3::new(m[0], m[1], m[2]), Vec3::new(m[3], m[4], m[5]), Vec3::new(m[6], m[7], m[8])],
                    position: Vec3::new(m[9], m[10], m[11]),
                })
                .collect()
        };
        let b = pick(format!("b{rear_bumper}_exhaust"));
        if b.is_empty() { pick("carexhaust".into()) } else { b }
    }

    pub fn new(outlets: Vec<Outlet>, nitro: Ptx, puff: Ptx) -> ExhaustFx {
        ExhaustFx { outlets, nitro: Emitter::new(nitro, 512), puff: Emitter::new(puff, 512), intensity: 0.0, puff_amount: 0.0, firing: false, edge: false }
    }

    /// One frame (FUN_002ED808's nitro part). `car`: the car's model → world matrix; `body_velocity`: body +0x40.
    pub fn update(&mut self, car: Mat4, body_velocity: Vec3, dt: f32, rand: &mut GameRand) {
        let rot = Mat3::from_mat4(car);
        let spawn = |e: &mut Emitter, outlet: &Outlet, count: usize, rand: &mut GameRand| {
            if count == 0 {
                return;
            }
            // The outlet frame in world space; the tune's Velocity / VelocityVar turned into it, the body's velocity
            // added (params +0x64 / +0x70 overwritten for the spawn and restored).
            let r = rot * Mat3::from_cols(outlet.rows[0], outlet.rows[1], outlet.rows[2]);
            let (v, var) = (e.ptx.velocity, e.ptx.velocity_var);
            e.ptx.velocity = r * v + body_velocity;
            e.ptx.velocity_var = r * var;
            e.position = car.transform_point3(outlet.position);
            e.spawn(count, rand);
            e.ptx.velocity = v;
            e.ptx.velocity_var = var;
        };
        if self.firing {
            self.intensity = 1.0;
        }
        if self.intensity != 0.0 {
            let count = ((self.intensity * 5.0) * dt * 30.0) as usize;
            for o in self.outlets.clone() {
                spawn(&mut self.nitro, &o, count, rand);
            }
            self.intensity = (self.intensity - dt * 4.5).clamp(0.0, 1.0);
        }
        if self.edge {
            self.edge = false;
            self.puff_amount = 1.0;
        }
        if self.puff_amount != 0.0 {
            let count = ((self.puff_amount * 30.0) * dt * 30.0) as usize;
            for o in self.outlets.clone() {
                spawn(&mut self.puff, &o, count, rand);
            }
            self.puff_amount = (self.puff_amount - dt * 9.0).clamp(0.0, 1.0);
        }
        self.nitro.update(dt, rand);
        self.puff.update(dt, rand);
    }

    /// The live sprites of both emitters as billboards.
    pub fn triangles(&self, dt: f32, right: Vec3, up: Vec3) -> Vec<DynTri> {
        let mut out = Vec::new();
        for e in [&self.nitro, &self.puff] {
            billboards(&e.sprites(dt), right, up, 4, 4, &mut out);
        }
        out
    }
}

/// Camera-facing quads for `sprites` on a `cols` × `rows` tile sheet: each sprite spans ±radius.x along the view's
/// right and ±radius.y along its up, turned by its angle in the view plane (GU-53), coloured with the GS-halved
/// colour as the other immediate-mode draws.
pub fn billboards(sprites: &[Sprite], right: Vec3, up: Vec3, cols: u32, rows: u32, out: &mut Vec<DynTri>) {
    for s in sprites {
        let (sn, cs) = s.angle.sin_cos();
        let (r, u) = (right * cs + up * sn, up * cs - right * sn);
        let (dx, dy) = (r * s.radius.x, u * s.radius.y);
        let p = [s.position - dx + dy, s.position + dx + dy, s.position - dx - dy, s.position + dx - dy];
        let (tc, tr) = ((s.tile as u32 % cols) as f32, (s.tile as u32 / cols % rows) as f32);
        let (w, h) = (1.0 / cols as f32, 1.0 / rows as f32);
        let uv = [[tc * w, tr * h], [(tc + 1.0) * w, tr * h], [tc * w, (tr + 1.0) * h], [(tc + 1.0) * w, (tr + 1.0) * h]];
        let c = crate::markers::gs_half(Vec4::new(s.color.x, s.color.y, s.color.z, 0.0), s.color.w);
        out.push(DynTri { corners: [p[0], p[1], p[2]], uv: [uv[0], uv[1], uv[2]], colors: [c; 3] });
        out.push(DynTri { corners: [p[2], p[1], p[3]], uv: [uv[2], uv[1], uv[3]], colors: [c; 3] });
    }
}

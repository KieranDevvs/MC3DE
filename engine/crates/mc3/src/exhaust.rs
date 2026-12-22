//! The car exhaust effect's nitro and nitro-puff emitters (particles.md "Car exhaust effect", FUN_002ED808): spawned
//! at the car's exhaust outlets (the `b<n>_exhaust<k>` / `carexhaust<k>` bone frames) and drawn as additive
//! camera-facing sprites from `fx_carparticles_4x4` (4 × 4 tiles; FUN_002ED250 binds it to every car-effect emitter).
//!
//! The smoke (`exhaustSmoke`, BlendSet 0, normal blend) and backfire-flame (`exhaustBackfire`, BlendSet 2) emitters
//! run from the same frame: the smoke from a random carry that fades out with speed, the flames from the flame timer
//! the backfire trigger keeps (`engine_sound::Backfire`, read one frame late, GU-53).
//!
//! The nitro emitter's `ColorBirth` RGB is the car's nitrous colour (FUN_002ED808's colour argument: car +0x304 →
//! +0x1340, FUN_002C6648), its alpha kept.
//!
//! Not ported: the outlet tables' side-exhaust selection (`UseSideExhaust`) and the VU sprite program's exact quad
//! (GU-53).

use crate::particles::{Emitter, Ptx, Sprite};
use crate::sound::GameRand;
use glam::{Mat3, Mat4, Vec3, Vec4};
use mc3_render::DynTri;

/// One outlet: its frame in car space (rows as the game keeps them) and position.
#[derive(Clone, Copy, Debug)]
pub struct Outlet {
    pub rows: [Vec3; 3],
    pub position: Vec3,
    /// The outlet's skeleton bone (`Scene::exhaust_bones`), whose posed world the effect reads (car_bones.rs).
    pub bone: Option<u16>,
}

/// The damaged-engine smoke (FUN_002EFD98, per-car effect +0x20 = the library's `engineSmoke` instance): puffs at
/// the `engine_smk_<k>` bone while the damage is above 7/11 of MaxDamage, 3 s on and 3.5 s off (DAT_006162C4 /
/// DAT_006162C8).
#[derive(Clone)]
pub struct EngineSmoke {
    pub emitter: Emitter,
    /// The bone positions in car space (model table +0x3154 / +0x3158: `engine_smk_0` / `engine_smk_1`).
    pub positions: [Vec3; 2],
    /// Effect byte +0x94: non-zero picks +0x3158 (0x2F0484). The constructor FUN_002ECDE8 does not write it
    /// ([`EngineSmoke::new`]); the reset FUN_002ED0B8 sets it from one draw of the game's LCG.
    pub second: bool,
    /// Effect +0x6C (starts at 3.0) and the spawn carry +0x64.
    pub timer: f32,
    pub carry: f32,
    /// The engine fire's (+0x1C, library +0x4C = `engineFire`) RadiusBirth.x: FUN_002EFD98 reads that emitter's
    /// params vt+0x38 for the smoke's count (0x2EFFE8).
    pub fire_radius: f32,
    /// The `trythisathome` fire (+0x1C, `engineFire`) with its carry +0x68, and the sparks (+0x24, `engineSparks`).
    pub fire: Emitter,
    pub fire_carry: f32,
    pub sparks: Emitter,
    /// The fire's light on the smoke: its place (smoke params +0x160) and colour (+0x16C, black without the fire).
    pub light: (Vec3, Vec3),
}

/// Smoke params +0x178: the light's range.
const LIGHT_RANGE: f32 = 0.75;

impl EngineSmoke {
    /// The constructor leaves +0x94 to the allocator, whose fill 0xCD (particles.md "Fresh memory")
    /// picks the second bone until the first reset.
    pub fn new(ptx: Ptx, fire: Ptx, sparks: Ptx, positions: [Vec3; 2]) -> EngineSmoke {
        let fire_radius = fire.radius_birth.x;
        // FUN_002ED250 makes the fire and the sparks with 0x20 particles each.
        let (fire, sparks) = (Emitter::new(fire, 32), Emitter::new(sparks, 32));
        EngineSmoke { emitter: Emitter::new(ptx, 512), positions, second: true, timer: 3.0, carry: 0.0, fire_radius, fire, fire_carry: 0.0, sparks, light: Default::default() }
    }

    /// The fire frees with the smoke (FUN_002ED0B8's vt+0x14 on every emitter instance).
    pub fn clear(&mut self) {
        for e in [&mut self.emitter, &mut self.fire, &mut self.sparks] {
            e.particles.clear();
        }
    }

    /// The bone the smoke spawns at (FUN_002EFD98 at 0x2F0484: +0x94 ≠ 0 → +0x3158, else +0x3154).
    pub fn position(&self) -> Vec3 {
        self.positions[self.second as usize]
    }

    /// One frame. `damage`: damage object +0x24 / MaxDamage; `speed`: car +0xB0; `fire`: the burning rider's point
    /// ([`fire_point`]), which with the cheat forces the smoke on and takes its place.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, car: Mat4, body_velocity: Vec3, speed: f32, damage: f32, fire: Option<Vec3>, dt: f32, rand: &mut GameRand) {
        // (Above 9/11 the game calls FUN_00263588, the "in fluid" getter, and drops the result.) The damage object's +0x46 (its
        // "damage out" state) suppresses the smoke; it is never set by the ported response, so it reads as clear.
        let mut on = 7.0 / 11.0 < damage;
        if on {
            self.timer -= dt;
        }
        if self.timer < -3.5 {
            self.timer = 3.0;
        }
        if self.timer < 0.0 {
            on = false;
        }
        if on || fire.is_some() {
            let step = body_velocity * dt;
            let r = self.fire_radius.max(0.05);
            let f = (speed * dt / r).max(1.0);
            let mut n = f as i32;
            self.carry += f - n as f32;
            if 1.0 < self.carry {
                n += self.carry as i32;
                self.carry -= (self.carry as i32) as f32;
            }
            // The tune's Life × (5 − f) below 5 particles a frame, its Velocity plus the body's, restored afterwards.
            let (life, vel) = (self.emitter.ptx.life, self.emitter.ptx.velocity);
            if f < 5.0 {
                self.emitter.ptx.life = life * (5.0 - f);
            }
            self.emitter.ptx.velocity = vel + body_velocity;
            let p = fire.unwrap_or_else(|| car.transform_point3(self.position()));
            let c = if fire.is_some() { 1.0 - ((n - 1) as f32 * 0.25).clamp(0.0, 1.0) } else { 0.0 };
            self.light = (p + step + Vec3::Y * 0.43, Vec3::new(1.0, 0.398, 0.211) * c);
            if fire.is_some() {
                let f = (speed * dt * 15.0).max(1.0);
                let mut n = f as i32;
                self.fire_carry += f - n as f32;
                if 1.0 < self.fire_carry {
                    n += self.fire_carry as i32;
                    self.fire_carry -= (self.fire_carry as i32) as f32;
                }
                let (life, vel) = (self.fire.ptx.life, self.fire.ptx.velocity);
                self.fire.ptx.life = (1.0 - (speed * dt * 0.5).clamp(0.0, 1.0)) * 0.5 + 0.039;
                self.fire.ptx.velocity = vel + body_velocity;
                for i in 0..n {
                    self.fire.position = p - step * (i as f32 / n as f32);
                    self.fire.spawn(1, rand);
                }
                (self.fire.ptx.life, self.fire.ptx.velocity) = (life, vel);
            }
            for i in 0..n {
                self.emitter.position = p - step * (i as f32 / n as f32);
                self.emitter.spawn(1, rand);
            }
            self.emitter.ptx.life = life;
            self.emitter.ptx.velocity = vel;
            if fire.is_some() && 1.0 < speed * dt {
                let vel = self.sparks.ptx.velocity;
                self.sparks.ptx.velocity = vel + body_velocity;
                self.sparks.position = p;
                self.sparks.spawn(1, rand);
                self.sparks.ptx.velocity = vel;
            }
        }
        self.emitter.update(dt, rand);
        self.fire.update(dt, rand);
        self.sparks.update(dt, rand);
    }

    /// FUN_001D9BD8: the smoke in its first tile and, over each puff while the fire is lit, its last tile unturned in the
    /// light's colour, at half the birth alpha, fading to nothing at the light's range. That colour is not halved.
    fn smoke_triangles(&self, dt: f32, right: Vec3, up: Vec3, out: &mut Vec<DynTri>) {
        let p = &self.emitter.ptx;
        let (at, color) = self.light;
        for mut s in self.emitter.sprites(dt) {
            s.tile = p.start_tile as u8;
            billboards(&[s], right, up, 4, 4, out);
            if 0.01 < color.length() {
                let near = 1.0 - (s.position.distance(at) / LIGHT_RANGE).clamp(0.0, 1.0);
                let first = out.len();
                billboards(&[Sprite { tile: p.end_tile as u8, angle: 0.0, ..s }], right, up, 4, 4, out);
                let byte = |v: f32| (v * 255.0) as i32 & 0xFF;
                let c = [byte(color.x), byte(color.y), byte(color.z), (byte(near * p.color_birth.w * 0.5) + 1) >> 1].map(|v| v as f32 / 128.0);
                out[first..].iter_mut().for_each(|t| t.colors = [c; 3]);
            }
        }
    }
}

/// The burning rider's point (FUN_002EFD98): the `head` bone's world matrix (rider +0xE0), its place plus 0.15 of its y
/// row, less one step of the body's velocity.
pub fn fire_point(head: Mat4, body_velocity: Vec3, dt: f32) -> Vec3 {
    (head.w_axis + head.y_axis * 0.15).truncate() - body_velocity * dt
}

#[derive(Clone)]
pub struct ExhaustFx {
    pub outlets: Vec<Outlet>,
    pub engine_smoke: Option<EngineSmoke>,
    pub smoke: Emitter,
    pub flames: Emitter,
    /// Effect +0x74: the smoke carry; +0x7C / +0x78 the flame trigger (meter, timer).
    pub smoke_carry: f32,
    pub trigger: crate::engine_sound::FlameTrigger,
    /// This frame's engine torque ratio and the tune's flame chance (set before `update`), and whether a flame fired
    /// since the audio last took it (vehAudio +0x16).
    pub torque_ratio: f32,
    pub flame_chance: f32,
    pub fired: bool,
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
    /// The nitro's calls on the effect since its last frame (`carsim::nitro::NitroFx`): FUN_002ED7D0 / FUN_002ED800
    /// write +0x92, FUN_002ED7D0 / FUN_002ED7F0 set +0x91.
    pub fn apply(&mut self, fx: crate::carsim::nitro::NitroFx) {
        if let Some(f) = fx.firing {
            self.firing = f;
        }
        if fx.edge {
            self.edge = true;
        }
    }

    /// FUN_002ED0B8, the effect's reset (the car render object's reset FUN_002F7530, its vt+0x0C): every emitter
    /// instance's vt+0x14 (FUN_001F4F88: all live particles freed; the spawn carry +0x18 kept), one draw of the game's
    /// LCG for the engine-smoke bone (+0x94 = the draw's bit 0 clear), and +0x96 / +0x93 / +0x92 / +0x91 / +0x90 /
    /// +0x97 cleared with the nitro intensity +0x88, the puff +0x8C, the lift-off meter +0x7C and the flame timer
    /// +0x78. The smoke carry +0x74 and the engine smoke's timer +0x6C and carry +0x64 are left.
    pub fn reset(&mut self, rand: &mut GameRand) {
        for e in [&mut self.smoke, &mut self.flames, &mut self.nitro, &mut self.puff] {
            e.particles.clear();
        }
        let r = rand.next();
        if let Some(e) = &mut self.engine_smoke {
            e.clear();
            e.second = r & 1 == 0;
        }
        self.firing = false;
        self.edge = false;
        self.intensity = 0.0;
        self.puff_amount = 0.0;
        self.trigger = Default::default();
    }

    /// Another car's reset: the backfire and the engine smoke are the car-effects library's one instance each
    /// (FUN_002ECDE8 copies its +0x58 / +0x50), so it frees this car's particles in them too.
    pub fn clear_shared(&mut self) {
        self.flames.particles.clear();
        if let Some(e) = &mut self.engine_smoke {
            e.clear();
        }
    }

    /// The nitrous colour written into the nitro emitter's `ColorBirth` (+0xB0..+0xB8) before its spawns.
    pub fn set_nitro_color(&mut self, rgb: [f32; 3]) {
        let c = &mut self.nitro.ptx.color_birth;
        (c.x, c.y, c.z) = (rgb[0], rgb[1], rgb[2]);
    }

    /// FUN_002ED808's outlet choice: with no bumper variants and no first side list (model +0x3194 + +0x1710[0] = 0),
    /// `carexhaust0/1` (+0x1590); otherwise, unless the side exhaust is on (customisation +0x11EC, carcfg
    /// `UseSideExhaust`, forced off when the model's +0x3198 is 0), the rear bumper's pair `b<RearBumperIdx>_exhaust0/1`
    /// (+0x2E94 + 8·bumper; no fallback); with it, side list `ExhaustSide` (+0x2970 + 16·side, count +0x1710[side]),
    /// exported as `side<s>_exhaust<k>`. Without the rule (older exports) the first case applies with the bumper pair
    /// first.
    pub fn outlets_for(tags: &[(String, [f32; 12])], bones: &std::collections::HashMap<String, usize>, rule: Option<&[i32]>, rear_bumper: i32, use_side: bool, side: i32) -> Vec<Outlet> {
        let pick = |prefix: String, n: usize| -> Vec<Outlet> {
            (0..n)
                .filter_map(|k| tags.iter().find(|(name, _)| *name == format!("{prefix}{k}")))
                .map(|(name, m)| Outlet {
                    rows: [Vec3::new(m[0], m[1], m[2]), Vec3::new(m[3], m[4], m[5]), Vec3::new(m[6], m[7], m[8])],
                    position: Vec3::new(m[9], m[10], m[11]),
                    bone: bones.get(name).map(|&b| b as u16),
                })
                .collect()
        };
        let Some(r) = rule.filter(|r| 18 <= r.len()) else {
            let b = pick(format!("b{rear_bumper}_exhaust"), 2);
            return if b.is_empty() { pick("carexhaust".into(), 2) } else { b };
        };
        let (variants, side_flag, counts) = (r[0], r[1], &r[2..18]);
        if variants + counts[0] == 0 {
            pick("carexhaust".into(), 2)
        } else if !(use_side && side_flag != 0) {
            pick(format!("b{rear_bumper}_exhaust"), 2)
        } else {
            let s = side.clamp(0, 15) as usize;
            pick(format!("side{s}_exhaust"), counts[s].clamp(0, 4) as usize)
        }
    }

    /// The outlets' frames from the car's posed bones (car space; the pose's world matrices, which the effect reads
    /// before the car update rebuilds them: the previous frame's).
    pub fn pose_outlets(&mut self, worlds: &[Mat4]) {
        for o in &mut self.outlets {
            if let Some(w) = o.bone.and_then(|b| worlds.get(b as usize)) {
                o.rows = [w.x_axis.truncate(), w.y_axis.truncate(), w.z_axis.truncate()];
                o.position = w.w_axis.truncate();
            }
        }
    }

    pub fn new(outlets: Vec<Outlet>, smoke: Ptx, flames: Ptx, nitro: Ptx, puff: Ptx) -> ExhaustFx {
        ExhaustFx {
            outlets,
            engine_smoke: None,
            smoke: Emitter::new(smoke, 512),
            flames: Emitter::new(flames, 512),
            smoke_carry: 0.0,
            trigger: Default::default(),
            torque_ratio: 0.0,
            flame_chance: 0.0,
            fired: false,
            nitro: Emitter::new(nitro, 512),
            puff: Emitter::new(puff, 512),
            intensity: 0.0,
            puff_amount: 0.0,
            firing: false,
            edge: false,
        }
    }

    /// One frame (FUN_002ED808's nitro part). `car`: the car's model → world matrix; `body_velocity`: body +0x40.
    pub fn update(&mut self, car: Mat4, body_velocity: Vec3, dt: f32, rand: &mut GameRand) {
        let rot = Mat3::from_mat4(car);
        // `turn_var`: the nitro emitters also turn VelocityVar (+0x70); smoke and flames only Velocity (+0x64).
        let spawn = |e: &mut Emitter, outlet: &Outlet, count: usize, turn_var: bool, rand: &mut GameRand| {
            if count == 0 {
                return;
            }
            // The outlet frame in world space; the tune's Velocity / VelocityVar turned into it, the body's velocity
            // added (params +0x64 / +0x70 overwritten for the spawn and restored).
            let r = rot * Mat3::from_cols(outlet.rows[0], outlet.rows[1], outlet.rows[2]);
            let (v, var) = (e.ptx.velocity, e.ptx.velocity_var);
            e.ptx.velocity = r * v + body_velocity;
            if turn_var {
                e.ptx.velocity_var = r * var;
            }
            e.position = car.transform_point3(outlet.position);
            e.spawn(count, rand);
            e.ptx.velocity = v;
            e.ptx.velocity_var = var;
        };
        // Smoke: carry += dt·30·(1 − min(|v| / 5, 1))·rand; past 1, one particle per outlet (only Velocity turned).
        let k = 1.0 - (body_velocity.length() / 5.0).min(1.0);
        self.smoke_carry += dt * 30.0 * k * (rand.next() & 0x7FFF) as f32 * (1.0 / 32768.0);
        if 1.0 < self.smoke_carry {
            self.smoke_carry -= 1.0;
            for o in self.outlets.clone() {
                spawn(&mut self.smoke, &o, 1, false, rand);
            }
        }
        // The flame trigger after the smoke (its rand() draw, when taken, follows the smoke's), then the flames: per
        // outlet ⌊timer·30·dt·30⌋ particles, the timer losing 9·dt after each outlet.
        let (ratio, chance) = (self.torque_ratio, self.flame_chance);
        if self.trigger.step(ratio, chance, dt, &mut || rand.next()) {
            self.fired = true;
        }
        let mut t = self.trigger.flame;
        if t != 0.0 {
            for o in self.outlets.clone() {
                let count = ((t * 30.0) * dt * 30.0).max(0.0) as usize;
                spawn(&mut self.flames, &o, count, false, rand);
                t -= dt * 9.0;
            }
            self.trigger.flame = t;
        }
        if self.firing {
            self.intensity = 1.0;
        }
        if self.intensity != 0.0 {
            let count = ((self.intensity * 5.0) * dt * 30.0) as usize;
            for o in self.outlets.clone() {
                spawn(&mut self.nitro, &o, count, true, rand);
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
                spawn(&mut self.puff, &o, count, true, rand);
            }
            self.puff_amount = (self.puff_amount - dt * 9.0).clamp(0.0, 1.0);
        }
        self.smoke.update(dt, rand);
        self.flames.update(dt, rand);
        self.nitro.update(dt, rand);
        self.puff.update(dt, rand);
    }

    /// The smoke's sprites (normal blend).
    pub fn smoke_triangles(&self, dt: f32, right: Vec3, up: Vec3) -> Vec<DynTri> {
        let mut out = Vec::new();
        billboards(&self.smoke.sprites(dt), right, up, 4, 4, &mut out);
        if let Some(e) = &self.engine_smoke {
            e.smoke_triangles(dt, right, up, &mut out);
        }
        out
    }

    /// The additive emitters' sprites (flames, nitro, nitro puff, the burning rider's fire and sparks).
    pub fn triangles(&self, dt: f32, right: Vec3, up: Vec3) -> Vec<DynTri> {
        let mut out = Vec::new();
        let burning = self.engine_smoke.iter().flat_map(|e| [&e.fire, &e.sparks]);
        for e in [&self.flames, &self.nitro, &self.puff].into_iter().chain(burning) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::tune::Tune;

    fn ptx(name: &str) -> Option<Ptx> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle").join(name);
        Tune::load(p).ok().map(|t| Ptx::from_tune(&t))
    }

    /// FUN_002EFD98: the damaged engine's smoke count is speed · dt over the engine fire's RadiusBirth.x (0.18 on
    /// the disc), not the smoke's own (0.09).
    #[test]
    fn engine_smoke_counts_by_the_fire_radius() {
        let (Some(smoke), Some(fire), Some(sparks)) = (ptx("enginesmoke.ptx"), ptx("enginefire.ptx"), ptx("enginesparks.ptx")) else { return };
        assert!((fire.radius_birth.x - 0.18).abs() < 1e-3 && (smoke.radius_birth.x - 0.09).abs() < 1e-3);
        let radius = fire.radius_birth.x;
        let mut e = EngineSmoke::new(smoke, fire, sparks, [Vec3::ZERO; 2]);
        // 30 m/s for 1/60 s: 0.5 / 0.18 = 2.78 → 2 now, the 0.78 carried.
        e.update(Mat4::IDENTITY, Vec3::ZERO, 30.0, 0.9, None, 1.0 / 60.0, &mut GameRand::new(1));
        assert!((e.carry - (0.5 / radius - 2.0)).abs() < 1e-4, "{}", e.carry);
        assert!(e.fire.particles.is_empty() && e.light.1 == Vec3::ZERO);
        // The cheat on an undamaged bike, above 60 m/s: the fire (up to its tune's 10), one spark and lit smoke at the rider; the range hides the
        // glow of the puffs further back.
        e.clear();
        let head = Mat4::from_translation(Vec3::Y);
        let v = Vec3::new(0.0, 0.0, 66.0);
        let p = fire_point(head, v, 1.0 / 60.0);
        assert!((p - Vec3::new(0.0, 1.15, -1.1)).length() < 1e-5, "{p}");
        e.update(Mat4::IDENTITY, v, 66.0, 0.0, Some(p), 1.0 / 60.0, &mut GameRand::new(1));
        assert_eq!((e.fire.particles.len(), e.sparks.particles.len(), e.emitter.particles.len()), (10, 1, 6));
        // Standing: one of each, no spark, the light at its brightest, a second sprite over the puff.
        e.clear();
        e.update(Mat4::IDENTITY, Vec3::ZERO, 0.0, 0.0, Some(Vec3::ZERO), 1.0 / 60.0, &mut GameRand::new(1));
        assert_eq!((e.fire.particles.len(), e.sparks.particles.len(), e.emitter.particles.len()), (1, 0, 1));
        assert_eq!(e.light.1.x, 1.0);
        let mut t = Vec::new();
        e.smoke_triangles(1.0 / 60.0, Vec3::X, Vec3::Y, &mut t);
        assert_eq!(t.len(), 4);
        assert!(t[2].colors[0][0] == 255.0 / 128.0 && t[0].colors[0][0] < 0.5);
    }

    #[test]
    fn exhaust_emitters_follow_the_traced_rules() {
        let (Some(s), Some(f), Some(n), Some(p)) = (ptx("exhaustsmoke.ptx"), ptx("exhaustbackfire.ptx"), ptx("exhaustnitro.ptx"), ptx("exhaustnitropuff.ptx")) else { return };
        let tags = vec![("b0_exhaust0".to_string(), [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -1.0, -0.4, 0.26, 2.1]), ("b0_exhaust1".to_string(), [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -1.0, 0.4, 0.26, 2.1])];
        let outlets = ExhaustFx::outlets_for(&tags, &Default::default(), None, 0, false, 0);
        assert_eq!(outlets.len(), 2);
        // FUN_002ED808 with tables: variants → the bumper pair, no carexhaust fallback; side exhaust on → side list.
        let side = ("side1_exhaust0".to_string(), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, -0.9, 0.3, 0.0]);
        let mut all = tags.clone();
        all.push(side);
        all.push(("carexhaust0".to_string(), [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.3, 2.0]));
        let mut rule = vec![0i32; 18];
        assert_eq!(ExhaustFx::outlets_for(&all, &Default::default(), Some(&rule), 0, false, 0).len(), 1, "no variants, no side list 0: carexhaust");
        rule[0] = 3;
        assert_eq!(ExhaustFx::outlets_for(&all, &Default::default(), Some(&rule), 0, false, 0).len(), 2);
        assert_eq!(ExhaustFx::outlets_for(&all, &Default::default(), Some(&rule), 5, false, 0).len(), 0, "missing pair: no fallback");
        rule[1] = 2;
        rule[3] = 1;
        let o = ExhaustFx::outlets_for(&all, &Default::default(), Some(&rule), 0, true, 1);
        assert_eq!(o.len(), 1);
        assert!((o[0].position.x + 0.9).abs() < 1e-6);
        let mut fx = ExhaustFx::new(outlets, s, f, n, p);
        let mut rand = GameRand::new(1);
        // Idle: smoke builds up (about 15 per second per outlet on average).
        for _ in 0..60 {
            fx.update(Mat4::IDENTITY, Vec3::ZERO, 1.0 / 60.0, &mut rand);
        }
        assert!(!fx.smoke.particles.is_empty());
        assert!(fx.flames.particles.is_empty() && fx.nitro.particles.is_empty());
        // Above 5 m/s no new smoke.
        let before = fx.smoke_carry;
        fx.update(Mat4::IDENTITY, Vec3::new(0.0, 0.0, -10.0), 1.0 / 60.0, &mut rand);
        assert_eq!(fx.smoke_carry, before);
        // A flame (timer 1): ⌊1·30·(1/60)·30⌋ = 15 particles at the first outlet, fewer at the second.
        fx.trigger.flame = 1.0;
        fx.update(Mat4::IDENTITY, Vec3::ZERO, 1.0 / 60.0, &mut rand);
        assert!(fx.flames.particles.len() >= 15);
        assert!((fx.trigger.flame - (1.0 - 2.0 * 9.0 / 60.0)).abs() < 1e-5, "9·dt per outlet");
        // The trigger runs inside the update: a full meter and engine braking fire a flame and flag it for the audio.
        fx.trigger = crate::engine_sound::FlameTrigger { meter: 1.0, flame: 0.0 };
        (fx.torque_ratio, fx.flame_chance) = (-1.0, 1.0);
        fx.update(Mat4::IDENTITY, Vec3::ZERO, 1.0 / 60.0, &mut rand);
        assert!(fx.fired && fx.trigger.meter == 0.0);
        (fx.torque_ratio, fx.flame_chance) = (0.0, 0.0);
        // Nitro: ⌊5·(1/60)·30⌋ = 2 per outlet, and a puff of 15 per outlet on the edge.
        fx.apply(crate::carsim::nitro::NitroFx { firing: Some(true), edge: true });
        fx.update(Mat4::IDENTITY, Vec3::ZERO, 1.0 / 60.0, &mut rand);
        assert_eq!(fx.nitro.particles.len(), 4);
        // (Particles whose random life is very short are freed in the same update.)
        assert!((20..=30).contains(&fx.puff.particles.len()), "{}", fx.puff.particles.len());
        // The outlet turned π about y sends the tune's −z velocity backwards (+z).
        assert!(fx.nitro.particles.iter().all(|q| q.velocity.z > 0.0));
        // FUN_002ED0B8: everything freed and the flags cleared; the smoke carry stays; one LCG draw picks the
        // engine-smoke bone (bit 0 clear → +0x3158).
        fx.engine_smoke = Some(EngineSmoke::new(fx.smoke.ptx.clone(), fx.smoke.ptx.clone(), fx.smoke.ptx.clone(), [Vec3::X, Vec3::Y]));
        fx.smoke_carry = 0.5;
        let mut probe = GameRand::new(7);
        let draw = probe.next();
        let mut seeded = GameRand::new(7);
        fx.reset(&mut seeded);
        assert!(fx.smoke.particles.is_empty() && fx.flames.particles.is_empty() && fx.nitro.particles.is_empty() && fx.puff.particles.is_empty());
        assert!(!fx.firing && !fx.edge && fx.intensity == 0.0 && fx.puff_amount == 0.0 && fx.trigger.meter == 0.0 && fx.trigger.flame == 0.0);
        assert_eq!(fx.smoke_carry, 0.5);
        let e = fx.engine_smoke.as_ref().unwrap();
        assert_eq!(e.second, draw & 1 == 0);
        assert_eq!(e.position(), if draw & 1 == 0 { Vec3::Y } else { Vec3::X });
    }
}

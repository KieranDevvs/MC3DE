//! The car effect's water parts (particles.md "Water"; FUN_002ED6C8 after the exhaust): the wheel splashes
//! FUN_002EF7C0 and the spray FUN_002EEED0 (both only while the particle library's frame flag is set), then the wakes
//! FUN_002EE8B8. The mist (effect +0x14, `mistParticle`) is built for every car with the effect; the rest only with the
//! effect's +0x95 (every local player's car offline): the wakes +4 / +8 (FUN_001DA1E8 on `waterTrail`), the
//! wet-road splashes +0x18 (`rainParticle`, the params class FUN_001F0C08), the spray +0x0C (`shallowWaterParticle`)
//! and the deep-water burst +0x10 (`deepWaterParticle`). All BlendSet 0; the four ptx emitters on
//! `fx_carparticles_4x4` (4 × 4), the wakes' `waterTrail` on `fx_trailparticle` (1 × 1) (FUN_002ED250).

use crate::particles::{Emitter, Ptx};
use crate::sound::GameRand;
use glam::{Mat4, Vec2, Vec3};

/// The surfaces' `ptxindex` for water (`splash`).
pub const SPLASH: i16 = 6;

/// What the water parts read of one wheel (the car's wheel objects +0xD8 / +0xDC / +0xE0 / +0xE4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelIn {
    /// +0x171.
    pub on_ground: bool,
    /// The surface (+0x138): its `ptxindex` pair (+0x44 / +0x46) and `SndFx` (+0x50).
    pub ptx_index: [i16; 2],
    pub sndfx: i16,
    /// +0x168.
    pub skid: f32,
    /// +0x10: the wheel's axle (its x row; FUN_00269148 crosses it with the contact normal for the rolling axis).
    pub axle: Vec3,
    /// +0x34: the mount point in the world.
    pub mount: Vec3,
}

impl WheelIn {
    fn splash(&self) -> bool {
        self.ptx_index[0] == SPLASH || self.ptx_index[1] == SPLASH
    }

    /// On the ground on a `splash` surface.
    fn wet(&self) -> bool {
        self.on_ground && self.splash()
    }
}

/// The car's state for one frame.
#[derive(Clone, Copy, Debug)]
pub struct CarIn {
    /// The car matrix (car +0xA0..: rows +0xA0 / +0xAC / +0xB8, translation +0xC4).
    pub pose: Mat4,
    /// Body +0x40.
    pub velocity: Vec3,
    /// +0xB0.
    pub speed: f32,
    /// FUN_00263588 (car +0x0C).
    pub in_fluid: bool,
    /// +0xD8, +0xDC, +0xE0, +0xE4 (front left, rear left, front right, rear right); a missing right wheel is `None`.
    pub wheels: [Option<WheelIn>; 4],
}

impl CarIn {
    fn wheel(&self, k: usize) -> WheelIn {
        self.wheels[k].unwrap_or_default()
    }

    /// The right wheel `k` (+0xE0 / +0xE4), else its left one (+0xD8 / +0xDC).
    fn right_or_left(&self, k: usize) -> WheelIn {
        self.wheels[k].or(self.wheels[k - 2]).unwrap_or_default()
    }
}

/// The frame's globals.
#[derive(Clone, Copy, Debug)]
pub struct FrameIn {
    /// DAT_00618E20.
    pub dt: f32,
    /// The particle library's frame flag (DAT_00614704 byte +0).
    pub flag: bool,
    /// DAT_00623088: the view's rain object exists (FUN_00511258 builds it only in the `rainy` weather).
    pub raining: bool,
    /// The session's local player count (DAT_00619B10 +0x50).
    pub players: u32,
}

/// The statics every car's effect shares: DAT_006162CC (the deep-water carry) and DAT_006162D0 (the spray carry).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SharedCarry {
    pub deep: f32,
    pub spray: f32,
}

/// FUN_002EE800 (the effect constructor, with +0x95): the `rainParticle` params' 128 radius pairs (+0x160 + 0x30·i):
/// x = 0.86 t, y = 0.6 (5 (t³ − 2t² + t) − 5 (t³ − t²)), t = i / 128. They replace the table FUN_001F0850 built
/// (`RadiusBirth` .. `RadiusBirth` × `RadiusDeathPercent`), which the class's radius getters (vt +0x44 / +0x48,
/// 0x5B9F88 / 0x5B9FC0) read.
pub fn rain_radius_table() -> Box<[Vec2; 128]> {
    let mut t = Box::new([Vec2::ZERO; 128]);
    for (i, r) in t.iter_mut().enumerate() {
        let f = i as f32 * 0.0078125;
        let f2 = f * f;
        *r = Vec2::new(f * 0.86 + 0.0, (((f2 * f - (f2 + f2)) + f) * 5.0 + (f2 * f - f2) * -5.0) * 0.6);
    }
    t
}

/// A wake (FUN_001DA1E8, 0x1F0 bytes, vtable 0x624028): an emitter of the `waterTrail` params (+0, 240 particles)
/// and a ring of the last four frames (+0x40 matrices, +0x150 positions; index +0x1E0). Its colours (+0x1A0), the
/// pairs at +0x180 and the tune object at +0x110 (FUN_001DA168's defaults) are written by the update and read by no
/// code; vt+0x0C (0x1DA398) is empty.
#[derive(Clone)]
pub struct Wake {
    pub emitter: Emitter,
    /// The ring: each frame's rows and its position (+0.4 in y).
    pub rows: [[Vec3; 3]; 4],
    pub positions: [Vec3; 4],
    /// +0x1E0, +0x1E4.
    pub index: usize,
    pub carry: f32,
}

impl Wake {
    /// The ring starts as the allocator's fill (particles.md "Fresh memory"): a slot not written yet spawns out of sight.
    pub fn new(ptx: Ptx) -> Wake {
        let fill = Vec3::splat(f32::from_bits(0xCDCD_CDCD));
        Wake { emitter: Emitter::new(ptx, 240), rows: [[fill; 3]; 4], positions: [fill; 4], index: 0, carry: 0.0 }
    }

    /// Vt+0x10 (FUN_001DA3A0)(k, rows, position, wet): the frame goes into the ring; the params' Velocity (+0x64) and
    /// VelocityVar (+0x70) are scaled by k for the spawns and restored; while wet, int(2k) plus the carry +0x1E4
    /// particles at each ring slot, newest first, turned by that slot's rows (vt+0x1C, FUN_001F49A8).
    pub fn update(&mut self, k: f32, rows: [Vec3; 3], position: Vec3, wet: bool, rand: &mut GameRand) {
        self.rows[self.index] = rows;
        self.positions[self.index] = position + Vec3::new(0.0, 0.4, 0.0);
        self.index = (self.index + 1) % 4;
        let (v, var) = (self.emitter.ptx.velocity, self.emitter.ptx.velocity_var);
        self.emitter.ptx.velocity = v * k;
        self.emitter.ptx.velocity_var = var * k;
        if wet {
            let mut n = (k + k) as i32;
            let c = self.carry + ((k + k) - n as f32);
            self.carry = c;
            if 1.0 < c {
                n += c as i32;
                self.carry = c - (c as i32) as f32;
            }
            let mut slot = self.index;
            for _ in 0..4 {
                slot = (slot + 3) % 4;
                for _ in 0..n.max(0) {
                    self.emitter.position = self.positions[slot];
                    self.emitter.spawn_rotated(1, self.rows[slot], rand);
                }
            }
        }
        self.emitter.ptx.velocity = v;
        self.emitter.ptx.velocity_var = var;
    }
}

/// The parts built only with the effect's +0x95.
#[derive(Clone)]
pub struct LocalWater {
    /// +4 (left) / +8 (right).
    pub wakes: [Wake; 2],
    /// +0x18: `rainParticle` (0x80), with [`rain_radius_table`].
    pub rain: Emitter,
    /// +0x0C: `shallowWaterParticle` (0x100).
    pub shallow: Emitter,
    /// +0x10: `deepWaterParticle` (0x80).
    pub deep: Emitter,
}

#[derive(Clone)]
pub struct WaterFx {
    /// +0x14: `mistParticle` (0x80).
    pub mist: Emitter,
    pub local: Option<LocalWater>,
    /// +0x44.. (the splashes) and +0x54.. (the mist): per-wheel carries.
    pub rain_carry: [f32; 4],
    pub mist_carry: [f32; 4],
    /// +0x3C (1.0) and +0x40 (0.8) (the constructor): the splash velocity's wheel-axle and body-velocity weights.
    pub axle_weight: f32,
    pub body_weight: f32,
}

/// The `tune/vehicle` params the effect uses, as FUN_002ED250 loads them.
pub struct WaterTunes {
    pub water_trail: Ptx,
    pub rain: Ptx,
    pub mist: Ptx,
    pub shallow: Ptx,
    pub deep: Ptx,
}

impl WaterTunes {
    pub fn load(vehicle: &std::path::Path) -> anyhow::Result<WaterTunes> {
        let ptx = |n: &str| -> anyhow::Result<Ptx> { Ok(Ptx::from_tune(&mc3_assets::tune::Tune::load(vehicle.join(n))?)) };
        Ok(WaterTunes {
            water_trail: ptx("watertrail.ptx")?,
            rain: ptx("rainparticle.ptx")?,
            mist: ptx("mistparticle.ptx")?,
            shallow: ptx("shallowwaterparticle.ptx")?,
            deep: ptx("deepwaterparticle.ptx")?,
        })
    }
}

impl WaterFx {
    /// FUN_002ECDE8's water part; `local` is its +0x95.
    pub fn new(t: &WaterTunes, local: bool) -> WaterFx {
        let local = local.then(|| {
            let mut rain = Emitter::new(t.rain.clone(), 0x80);
            rain.radius_table = Some(rain_radius_table());
            LocalWater {
                wakes: [Wake::new(t.water_trail.clone()), Wake::new(t.water_trail.clone())],
                rain,
                shallow: Emitter::new(t.shallow.clone(), 0x100),
                deep: Emitter::new(t.deep.clone(), 0x80),
            }
        });
        WaterFx { mist: Emitter::new(t.mist.clone(), 0x80), local, rain_carry: [0.0; 4], mist_carry: [0.0; 4], axle_weight: 1.0, body_weight: 0.8 }
    }

    /// FUN_002ED0B8's part: vt+0x14 (FUN_001F4F88, every live particle freed) on +0x14 and, with +0x95, +0x0C / +0x18
    /// / +0x10. The wakes, the carries and the statics are left.
    pub fn reset(&mut self) {
        self.mist.particles.clear();
        if let Some(l) = &mut self.local {
            for e in [&mut l.shallow, &mut l.rain, &mut l.deep] {
                e.particles.clear();
            }
        }
    }

    /// FUN_002ED6C8's water part, then every emitter's update.
    pub fn update(&mut self, car: &CarIn, f: &FrameIn, shared: &mut SharedCarry, rand: &mut GameRand) {
        if f.flag {
            self.splashes(car, f, rand);
            self.spray(car, f, shared, rand);
        }
        self.wakes(car, f, shared, rand);
        self.mist.update(f.dt, rand);
        if let Some(l) = &mut self.local {
            for w in &mut l.wakes {
                w.emitter.update(f.dt, rand);
            }
            for e in [&mut l.rain, &mut l.shallow, &mut l.deep] {
                e.update(f.dt, rand);
            }
        }
    }

    /// FUN_002EF7C0: per wheel (+0xD8, +0xDC, +0xE0 or +0xD8, +0xE4 or +0xDC), the splashes (+0x18) and the mist (+0x14).
    fn splashes(&mut self, car: &CarIn, f: &FrameIn, rand: &mut GameRand) {
        let wheels = [car.wheel(0), car.wheel(1), car.right_or_left(2), car.right_or_left(3)];
        let step = car.velocity * f.dt;
        let players = f.players.max(1) as f32;
        for (i, w) in wheels.iter().enumerate() {
            // Wet: on the ground and either raining or on a splash surface; never on a surface whose SndFx is 2 or 3
            // (the interiors / tunnels) unless it is a splash surface.
            let mut wet = w.on_ground && (f.raining || w.splash());
            if !w.splash() && (w.sndfx.wrapping_sub(2) as u16) < 2 {
                wet = false;
            }
            let (mut a, mut b) = (car.speed / 75.0, 0.0);
            if wet && 10.0 < car.speed {
                b = a * 0.25;
            } else if wet && 0.2 < w.skid {
                (a, b) = (1.0, 1.0);
            } else {
                a = 0.0;
            }
            let b = b.min(10.0);
            let a = (a * 0.75).min(10.0);
            self.mist_carry[i] += a.max(0.0) / players;
            self.rain_carry[i] += b.max(0.0) / players;
            let mut rain_n = 0;
            if 1.0 < self.rain_carry[i] {
                rain_n = self.rain_carry[i] as i32;
                self.rain_carry[i] -= rain_n as f32;
            }
            let mut mist_n = 0;
            if 1.0 < self.mist_carry[i] {
                mist_n = self.mist_carry[i] as i32;
                self.mist_carry[i] -= mist_n as f32;
            }
            // One step back along the frame's motion, then spread over it.
            let base = w.mount - step;
            if let Some(l) = self.local.as_mut().filter(|_| rain_n != 0) {
                l.rain.ptx.velocity = car.velocity * self.body_weight + w.axle * self.axle_weight;
                for j in 0..rain_n {
                    l.rain.position = base + step * (j as f32 / rain_n as f32);
                    l.rain.spawn(1, rand);
                }
            }
            if mist_n != 0 {
                self.mist.ptx.velocity = car.velocity * 0.5;
                for j in 0..mist_n {
                    self.mist.position = base + step * (j as f32 / mist_n as f32);
                    self.mist.spawn(1, rand);
                }
            }
        }
    }

    /// FUN_002EEED0 (with +0x95): the spray (+0x0C) at each wheel on a splash surface.
    fn spray(&mut self, car: &CarIn, f: &FrameIn, shared: &mut SharedCarry, rand: &mut GameRand) {
        let Some(l) = &mut self.local else { return };
        let step = car.velocity * f.dt;
        let k = ((car.speed - 10.0) / 25.0).clamp(0.0, 1.0);
        let (r0, r1) = (car.pose.x_axis.truncate(), car.pose.y_axis.truncate());
        let up_left = car.velocity + (r1 - r0) * (k * 4.0 + 0.0);
        let up_right = car.velocity + (r0 + r1) * (k * 4.0 + 0.0);
        let mut n = k as i32;
        shared.spray += k - n as f32;
        if 1.0 < shared.spray {
            n += shared.spray as i32;
            shared.spray -= (shared.spray as i32) as f32;
        }
        let n = n.min(10);
        // The test wheel and the position: +0xDC, +0xD8 with the first velocity; +0xE4 (else +0xDC), +0xE0 (else
        // +0xD8) with the second.
        let order = [(car.wheel(1), up_left), (car.wheel(0), up_left), (car.right_or_left(3), up_right), (car.right_or_left(2), up_right)];
        for i in 0..n.max(0) {
            // i / k (not i / n): the game's spread.
            let s = step * (i as f32 / k);
            for (w, v) in order {
                if w.wet() {
                    l.shallow.ptx.velocity = v;
                    l.shallow.position = w.mount + s;
                    l.shallow.spawn(1, rand);
                }
            }
        }
    }

    /// FUN_002EE8B8 (with +0x95, every frame): the wakes, then the deep-water burst (+0x10).
    fn wakes(&mut self, car: &CarIn, f: &FrameIn, shared: &mut SharedCarry, rand: &mut GameRand) {
        let Some(l) = &mut self.local else { return };
        let (fl, fr) = (car.wheel(0), car.right_or_left(2));
        // In fluid, or the front left wheel on the ground on a splash surface with a front right wheel present (whose
        // own contact is loaded at 0x2EE948 and not tested).
        let deep = car.in_fluid || (fl.wet() && car.wheels[2].is_some());
        let k = ((car.speed - 3.0) / 10.0).clamp(0.0, 1.0);
        let rows = [car.pose.x_axis.truncate(), car.pose.y_axis.truncate(), car.pose.z_axis.truncate()];
        l.wakes[0].update(k, [-rows[0], rows[1], rows[2]], fl.mount, fl.wet() && f.flag, rand);
        l.wakes[1].update(k, rows, fr.mount, fr.wet() && f.flag, rand);
        if deep {
            let v = car.velocity;
            let x = ((v.y * 1.05).abs() - 0.5) * 3.0;
            let x = x.max(0.0);
            let mut n = x as i32;
            shared.deep += x - n as f32;
            if 1.0 < shared.deep {
                n += shared.deep as i32;
                shared.deep -= (shared.deep as i32) as f32;
            }
            let n = n.min(10);
            // Velocity (+0x64, left written) and the car's position.
            l.deep.ptx.velocity = Vec3::new(v.x * 1.05, 4.0, v.z * 1.05);
            l.deep.position = car.pose.w_axis.truncate();
            for _ in 0..n.max(0) {
                l.deep.spawn(1, rand);
            }
        }
    }

    /// The four ptx emitters' sprites (on `fx_carparticles_4x4`, normal blend).
    pub fn triangles(&self, dt: f32, right: Vec3, up: Vec3) -> Vec<mc3_render::DynTri> {
        let mut out = Vec::new();
        crate::exhaust::billboards(&self.mist.sprites(dt), right, up, 4, 4, &mut out);
        if let Some(l) = &self.local {
            for e in [&l.rain, &l.shallow, &l.deep] {
                crate::exhaust::billboards(&e.sprites(dt), right, up, 4, 4, &mut out);
            }
        }
        out
    }

    /// The wakes' sprites (on `fx_trailparticle`, one tile, normal blend).
    pub fn wake_triangles(&self, dt: f32, right: Vec3, up: Vec3) -> Vec<mc3_render::DynTri> {
        let mut out = Vec::new();
        if let Some(l) = &self.local {
            for w in &l.wakes {
                crate::exhaust::billboards(&w.emitter.sprites(dt), right, up, 1, 1, &mut out);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tunes() -> Option<WaterTunes> {
        WaterTunes::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle")).ok()
    }

    fn wheel(x: f32, ptx: i16) -> WheelIn {
        WheelIn { on_ground: true, ptx_index: [ptx, -1], sndfx: 0, skid: 0.0, axle: Vec3::X, mount: Vec3::new(x, 0.3, 0.0) }
    }

    fn car(speed: f32, ptx: i16) -> CarIn {
        CarIn {
            pose: Mat4::IDENTITY,
            velocity: Vec3::new(0.0, 0.0, -speed),
            speed,
            in_fluid: false,
            wheels: [Some(wheel(-0.8, ptx)), Some(wheel(-0.8, ptx)), Some(wheel(0.8, ptx)), Some(wheel(0.8, ptx))],
        }
    }

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn rain_radius_curve() {
        let t = rain_radius_table();
        assert_eq!(t[0], Vec2::ZERO);
        // y = 3 t (1 − t): 0.75 at the middle.
        assert!((t[64].x - 0.43).abs() < 1e-6 && (t[64].y - 0.75).abs() < 1e-5, "{:?}", t[64]);
        assert!((t[127].x - 0.86 * 127.0 / 128.0).abs() < 1e-6);
        // The draw (useDeathPercent) reads the table at i = ⌊age · 128⌋.
        let Some(w) = tunes() else { return };
        let fx = WaterFx::new(&w, true);
        let mut rain = fx.local.unwrap().rain;
        rain.spawn(1, &mut GameRand::new(1));
        rain.particles[0].age = 0.5;
        assert_eq!(rain.sprites(DT)[0].radius, t[64]);
    }

    #[test]
    fn mist_for_every_car_the_rest_only_local() {
        let Some(t) = tunes() else { return };
        let (mut ai, mut me) = (WaterFx::new(&t, false), WaterFx::new(&t, true));
        let mut shared = SharedCarry::default();
        let mut rand = GameRand::new(1);
        let f = FrameIn { dt: DT, flag: true, raining: true, players: 1 };
        // Raining, 30 m/s on the road: b = 30 / 75 / 4 = 0.1 a frame into the splash carry, 0.3 into the mist's.
        for _ in 0..20 {
            ai.update(&car(30.0, 4), &f, &mut shared, &mut rand);
            me.update(&car(30.0, 4), &f, &mut shared, &mut rand);
        }
        assert!(!ai.mist.particles.is_empty() && ai.local.is_none());
        let l = me.local.as_ref().unwrap();
        assert!(!l.rain.particles.is_empty());
        // Not on a splash surface: no spray, no wakes, no deep burst.
        assert!(l.shallow.particles.is_empty() && l.deep.particles.is_empty() && l.wakes[0].emitter.particles.is_empty());
        // The splash velocity: 0.8 × the body's + the wheel's axle.
        let p = &l.rain.particles[0];
        assert!((p.velocity - Vec3::new(1.0, 0.0, -24.0)).length() < 0.2, "{:?}", p.velocity);
        // Dry, in a tunnel (SndFx 3), or without the library flag: nothing more.
        let n = me.mist.particles.len() + me.local.as_ref().unwrap().rain.particles.len();
        let carry = me.mist_carry;
        let mut tunnel = car(30.0, 4);
        for w in tunnel.wheels.iter_mut().flatten() {
            w.sndfx = 3;
        }
        me.splashes(&tunnel, &f, &mut rand);
        me.splashes(&car(30.0, 4), &FrameIn { raining: false, ..f }, &mut rand);
        assert_eq!(me.mist_carry, carry);
        assert_eq!(me.mist.particles.len() + me.local.as_ref().unwrap().rain.particles.len(), n);
    }

    #[test]
    fn slow_skidding_wheel_splashes_fully() {
        let Some(t) = tunes() else { return };
        let mut fx = WaterFx::new(&t, true);
        let mut rand = GameRand::new(3);
        let mut c = car(5.0, SPLASH);
        for w in c.wheels.iter_mut().flatten() {
            w.skid = 0.5;
        }
        // At or below 10 m/s a slipping wheel adds 1 (splash) and 0.75 (mist) a frame; a carry spawns only above 1.
        let f = FrameIn { dt: DT, flag: true, raining: false, players: 2 };
        fx.splashes(&c, &f, &mut rand);
        assert_eq!(fx.rain_carry, [0.5; 4]);
        assert_eq!(fx.mist_carry, [0.375; 4]);
        fx.splashes(&c, &f, &mut rand);
        fx.splashes(&c, &f, &mut rand);
        assert_eq!(fx.local.as_ref().unwrap().rain.particles.len(), 4);
        assert_eq!(fx.rain_carry, [0.5; 4]);
    }

    #[test]
    fn wakes_spray_and_deep_water() {
        let Some(t) = tunes() else { return };
        let mut fx = WaterFx::new(&t, true);
        let mut shared = SharedCarry::default();
        let mut rand = GameRand::new(5);
        let f = FrameIn { dt: DT, flag: true, raining: false, players: 1 };
        // Three dry frames fill the ring (no flag: no wake spawns, no splashes or spray).
        for _ in 0..3 {
            fx.update(&car(13.0, SPLASH), &FrameIn { flag: false, ..f }, &mut shared, &mut rand);
        }
        assert_eq!(shared.spray, 0.0);
        // 13 m/s on water: wake k = 1, int(2k) = 2 per ring slot, four slots → 8 per wake.
        fx.update(&car(13.0, SPLASH), &f, &mut shared, &mut rand);
        let l = fx.local.as_ref().unwrap();
        assert_eq!(l.wakes[0].emitter.particles.len() + l.wakes[1].emitter.particles.len(), 16);
        // The left wake's rows have x negated: the trail's +x velocity goes out to the left.
        assert!(l.wakes[0].emitter.particles.iter().all(|p| p.velocity.x < 0.0));
        assert!(l.wakes[1].emitter.particles.iter().all(|p| p.velocity.x > 0.0));
        // Spray k = (13 − 10) / 25 = 0.12 into the shared carry.
        assert!((shared.spray - 0.12).abs() < 1e-5);
        // On a splash surface with a front right wheel: the deep burst, (|1.05 vy| − 0.5)·3 → none when level.
        assert!(l.deep.particles.is_empty());
        let mut c = car(13.0, SPLASH);
        c.velocity.y = -2.0;
        fx.wakes(&c, &f, &mut shared, &mut rand);
        // (2.1 − 0.5) · 3 = 4.8 → 4, 0.8 carried.
        assert_eq!(fx.local.as_ref().unwrap().deep.particles.len(), 4);
        assert!((shared.deep - 0.8).abs() < 1e-5);
        let p = fx.local.as_ref().unwrap().deep.particles[0];
        assert!((p.velocity.y - 4.0).abs() < 3.0);
        // Without the flag the wakes stay dry; the ring still turns.
        let before = fx.local.as_ref().unwrap().wakes[0].index;
        fx.wakes(&car(13.0, SPLASH), &FrameIn { flag: false, ..f }, &mut shared, &mut rand);
        assert_eq!(fx.local.as_ref().unwrap().wakes[0].index, (before + 1) % 4);
        // FUN_002ED0B8 frees the ptx emitters but not the wakes.
        fx.reset();
        let l = fx.local.as_ref().unwrap();
        assert!(l.deep.particles.is_empty() && fx.mist.particles.is_empty());
        assert!(!l.wakes[0].emitter.particles.is_empty());
    }

    #[test]
    fn spray_full_speed() {
        let Some(t) = tunes() else { return };
        let mut fx = WaterFx::new(&t, true);
        let mut shared = SharedCarry::default();
        let mut rand = GameRand::new(9);
        // k = 1 at 35 m/s: one particle per wet wheel, the left pair up-left, the right pair up-right.
        fx.spray(&car(35.0, SPLASH), &FrameIn { dt: DT, flag: true, raining: false, players: 1 }, &mut shared, &mut rand);
        let s = &fx.local.as_ref().unwrap().shallow.particles;
        assert_eq!(s.len(), 4);
        assert!(s[0].velocity.x < 0.0 && s[2].velocity.x > 0.0 && s.iter().all(|p| 0.0 < p.velocity.y));
    }
}

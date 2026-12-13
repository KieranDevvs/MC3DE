//! Tyre surface particles (particles.md "Wheel surface particles"): each wheel in contact emits from its surface's
//! `ptxindex` birth rules (FUN_001F6128 trigger, FUN_001F6230 emission) into one 128-particle birth-rule system
//! (FUN_001F5E50), drawn with normal blend (system +0x54 = 0). Its texture is the one the player setup passes
//! (0x50C8E0: the car-effects library +8 = FUN_00392908 = the city's `<c>_shared_particle` sheet, DAT_00617F70), cut
//! into 32 × 32-pixel tiles; `ptx_wheel` (not on the disc) is only the fallback when none is passed.

use crate::carsim::wheel::Wheel;
use crate::particles::{BirthRule, BirthSystem};
use crate::sound::GameRand;
use glam::Vec3;
use mc3_assets::tune::Tune;
use mc3_render::DynTri;
use std::path::Path;

/// The rules by `ptxindex` (FUN_001F5C80, DAT_00614A28).
pub const RULES: [&str; 8] = ["dirt", "dust", "grass", "leaf", "smoke", "snow", "splash", "rock"];

pub struct WheelFx {
    pub rules: Vec<Option<BirthRule>>,
    pub system: BirthSystem,
    /// Manager +0x8C / +0x90: the per-slot spawn carry (shared by the wheels).
    pub carry: [f32; 2],
}

impl WheelFx {
    pub fn load(effects: &Path) -> WheelFx {
        let rules = RULES.iter().map(|n| Tune::load(effects.join(format!("{n}.asbirthrule"))).ok().map(|t| BirthRule::from_tune(&t))).collect();
        WheelFx { rules, system: BirthSystem::new(128), carry: [0.0; 2] }
    }

    /// Another owner's system with the same rules (the AI set-up 0x416AA4 builds one per racer, as the player set-up
    /// 0x50C8CC, both on the same sheet).
    pub fn fresh(&self) -> WheelFx {
        WheelFx { rules: self.rules.clone(), system: BirthSystem::new(128), carry: [0.0; 2] }
    }

    /// Vt+0x18 FUN_001F5E10 (the owner reset FUN_0059AE78 on owner +0x40): the carries +0x8C / +0x90 zeroed and
    /// FUN_00451498 on the system (+8): no live particles, the clock +0x50 = 0, the matrix +0x38 = none and the draw
    /// countdown +0x4C = 30 (the port keeps neither of the last two). The owner's re-apply FUN_002C2FF0 calls it
    /// (0x2C3108, after FUN_0059AE78 and the render object's reset), run for the lost hookman car.
    pub fn reset(&mut self) {
        self.carry = [0.0; 2];
        self.system.particles.clear();
        self.system.time = 0.0;
    }

    /// One frame: the trigger per wheel and slot (owner +0x40 vt+0x14 FUN_001F6070, which the owner update
    /// FUN_002C35F8 runs only while the particle library's frame flag is set: `emit`), then the system update.
    pub fn update(&mut self, wheels: &[Wheel], dt: f32, emit: bool, rand: &mut GameRand) {
        for w in wheels.iter().filter(|_| emit) {
            if !w.on_ground {
                continue;
            }
            // FUN_001F6128: slot 0 on slip ≥ ptxthreshold.x; slot 1 on slip > 0 and the clamped travel / limit ≥ .y.
            let t = &w.tune;
            let travel = w.travel.clamp(-t.travel_extent, t.travel_limit);
            let ratio = if travel < 0.0 || t.suspension_limit == 0.0 { 0.0 } else { travel / t.suspension_limit };
            if w.ptx_threshold[0] <= w.skid {
                self.emit(w, w.ptx_index[0], 0, dt, rand);
            }
            if 0.0 < w.skid && w.ptx_threshold[1] <= ratio {
                self.emit(w, w.ptx_index[1], 1, dt, rand);
            }
        }
        self.system.update(dt);
    }

    /// FUN_001F6230(manager, wheel, index, slot).
    fn emit(&mut self, w: &Wheel, index: i16, slot: usize, dt: f32, rand: &mut GameRand) {
        // Index 6 (splash) goes through the water path instead; ≥ 8 or −1: nothing.
        if !(0..8).contains(&index) || index == 6 {
            return;
        }
        let Some(rule) = self.rules[index as usize].as_ref() else { return };
        let (n, p, k, l) = (w.load, w.preload, w.k, w.tune.suspension_limit);
        let s = if n < p { n / p * 0.25 + 0.25 } else { ((n - p) / (k * l) * 0.5 + 0.5).min(1.0) };
        let clamp = |v: f32, lim: f32| v.max(-lim.abs()).min(lim.abs());
        let v = rule.velocity;
        let lat = w.v_lat + clamp(w.v_lat, v.x);
        let normal = w.v_normal + clamp(w.spin.abs() * w.radius, v.y);
        let long = -w.v_long + clamp(-w.v_slip, v.z);
        let velocity = w.lat_axis * lat + w.normal * normal + w.long_axis * long;
        let mut position = w.centre - velocity * (2.0 * dt) + Vec3::new(0.0, s * rule.radius, 0.0);
        self.carry[slot] += s * rule.initial_blast as f32 * dt;
        let count = self.carry[slot] as i32;
        self.carry[slot] -= count as f32;
        if count <= 0 {
            return;
        }
        let mut r = rule.clone();
        r.velocity = velocity;
        r.radius = rule.radius * s;
        for _ in 0..count {
            r.position = position;
            self.system.spawn(&r, 1, rand);
            position += velocity * dt / count as f32;
        }
    }

    /// Camera-facing quads (GU-53 shape; the VU drawer FUN_0052CD60 is not traced): ±radius, turned by rotation / 256
    /// of a turn, the frame's 32-pixel tile of the `sheet` (width, height), colour = the packed bytes / 128 (PS2 scale).
    pub fn triangles(&self, right: Vec3, up: Vec3, sheet: (u32, u32)) -> Vec<DynTri> {
        let (cols, rows) = ((sheet.0 / 32).max(1), (sheet.1 / 32).max(1));
        let (tw, th) = (1.0 / cols as f32, 1.0 / rows as f32);
        let mut out = Vec::with_capacity(self.system.particles.len() * 2);
        for p in &self.system.particles {
            let a = p.rotation as f32 * (std::f32::consts::TAU / 256.0);
            let (sn, cs) = a.sin_cos();
            let (r, u) = ((right * cs + up * sn) * p.radius, (up * cs - right * sn) * p.radius);
            let q = [p.position - r + u, p.position + r + u, p.position - r - u, p.position + r - u];
            let c = p.rgba.map(|b| b as f32 / 128.0);
            let (tc, tr) = ((p.frame as u32 % cols) as f32, (p.frame as u32 / cols % rows) as f32);
            let uv = [[tc * tw, tr * th], [(tc + 1.0) * tw, tr * th], [tc * tw, (tr + 1.0) * th], [(tc + 1.0) * tw, (tr + 1.0) * th]];
            out.push(DynTri { corners: [q[0], q[1], q[2]], uv: [uv[0], uv[1], uv[2]], colors: [c; 3] });
            out.push(DynTri { corners: [q[2], q[1], q[3]], uv: [uv[2], uv[1], uv[3]], colors: [c; 3] });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skidding_wheel_emits_its_surface_rule() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/effects");
        let mut fx = WheelFx::load(&dir);
        if fx.rules[4].is_none() {
            return;
        }
        let mut w = Wheel::new(crate::carsim::wheel::tests::tune(), false, Vec3::ZERO);
        w.on_ground = true;
        // Half the preload: s = 0.5 · 0.25 + 0.25 = 0.375.
        w.preload = 1000.0;
        w.load = 500.0;
        w.ptx_index = [4, -1];
        w.ptx_threshold = [0.5, 0.5];
        w.lat_axis = Vec3::X;
        w.normal = Vec3::Y;
        w.long_axis = Vec3::Z;
        let mut rand = GameRand::new(1);
        // Below the threshold: nothing.
        w.skid = 0.4;
        fx.update(std::slice::from_ref(&w), 1.0 / 60.0, true, &mut rand);
        assert!(fx.system.particles.is_empty());
        // Skidding: 0.375 · 64 (smoke `InitialBlast`) = 24 particles a second.
        w.skid = 1.0;
        for _ in 0..60 {
            fx.update(std::slice::from_ref(&w), 1.0 / 60.0, true, &mut rand);
        }
        let n = fx.system.particles.len();
        assert!((22..=25).contains(&n), "{n}");
        // The smoke colour bytes (0x63B4D7B4: r 0xB4, g 0xD7, b 0xB4, a 0x63) → / 128.
        let t = fx.triangles(Vec3::X, Vec3::Y, (256, 256));
        assert_eq!(t.len(), n * 2);
        // Without the library's frame flag no wheel triggers.
        let carry = fx.carry;
        fx.update(std::slice::from_ref(&w), 1.0 / 60.0, false, &mut rand);
        assert_eq!(fx.carry, carry);
        // FUN_001F5E10: no particles, the carries and the clock zeroed.
        fx.carry = [0.5, 0.25];
        fx.system.time = 3.0;
        fx.reset();
        assert!(fx.system.particles.is_empty() && fx.carry == [0.0; 2] && fx.system.time == 0.0);
        // A racer's own system: the same rules, nothing alive.
        fx.update(std::slice::from_ref(&w), 1.0 / 60.0, true, &mut rand);
        let other = fx.fresh();
        assert_eq!(other.rules, fx.rules);
        assert!(other.system.particles.is_empty() && other.carry == [0.0; 2]);
    }
}

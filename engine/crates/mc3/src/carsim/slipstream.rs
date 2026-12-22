//! The slipstream turbo (car +0x184; vehicle-physics.md "Nitrous"): charged only by drafting another racer
//! (FUN_002E0B20 / FUN_002E08B0), fired by NITRO before the nitro (FUN_002E14D0 / FUN_002E12F0), and while firing an
//! acceleration along the car that fades with the charge (FUN_002E0CA8).

use glam::Vec3;
use serde::Deserialize;

/// The car-sim tune's +0x84 sub-object, exported by offset (`S00` = +0x00): the keywords near `vehZone` in the string
/// table (`turboBoostExp`, `turboBoostAmount`, `turboUseTime`, …) are not matched to offsets.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SlipTune {
    /// +0x00: the push's charge exponent.
    #[serde(rename = "S00")]
    pub exp: f32,
    /// +0x04: the push (an acceleration, m/s², FUN_0057AFB0 scales by the mass).
    #[serde(rename = "S04")]
    pub amount: f32,
    /// +0x08: the burn time (s).
    #[serde(rename = "S08")]
    pub burn: f32,
    /// +0x0C: the drafting charge term (1 / +0x0C per second).
    #[serde(rename = "S0C")]
    pub charge: f32,
    /// +0x10 / +0x14: the rate time before / after the turbo is available (charge and drain).
    #[serde(rename = "S10")]
    pub rate_unavailable: f32,
    #[serde(rename = "S14")]
    pub rate_available: f32,
    /// +0x18: how long a full charge holds without drafting (s).
    #[serde(rename = "S18")]
    pub hold: f32,
    /// +0x1C: below this speed (mph) the charge drains eleven times as fast.
    #[serde(rename = "S1C")]
    pub drain_speed: f32,
    /// +0x20: the speed (mph) a car must reach to draft, and a leader to be drafted.
    #[serde(rename = "S20")]
    pub draft_speed: f32,
    /// +0x24: the leader's speed range over which its slipstream grows to full.
    #[serde(rename = "S24")]
    pub draft_range: f32,
    /// +0x28 / +0x2C: the camera values' rise / fall time.
    #[serde(rename = "S28")]
    pub cam_rise: f32,
    #[serde(rename = "S2C")]
    pub cam_fall: f32,
    /// +0x30: the FOV added while firing; +0x34: the chase distance scale while firing.
    #[serde(rename = "S30")]
    pub fov: f32,
    #[serde(rename = "S34")]
    pub dist: f32,
    /// +0x38: the ease time of +0x1C back to 1; +0x3C: its value while firing.
    #[serde(rename = "S38")]
    pub ease_time: f32,
    #[serde(rename = "S3C")]
    pub ease_value: f32,
    /// +0x40: the slipstream's length behind the leader; +0x44 / +0x48: its half-width at the leader / at the end
    /// (+0x48 also bounds |y|).
    #[serde(rename = "S40")]
    pub length: f32,
    #[serde(rename = "S44")]
    pub near_half: f32,
    #[serde(rename = "S48")]
    pub far_half: f32,
}

/// The camera shake the fire starts for the local player (FUN_002E12F0 → FUN_005145E8 → FUN_005194C8: the camFX
/// `Shake` block): duration +0x34 = 0.5 s and scale +0x38 = 0.78, set by the constructor FUN_002E07B0.
pub const FIRE_SHAKE: (f32, f32) = (0.5, 0.78);

/// m/s → mph as the game converts (× 2.237).
pub const MPH: f32 = 2.237;

/// A car another car can draft: its pose, its speed (car +0xB0, m/s) and its slipstream tune.
pub struct Leader<'a> {
    pub position: Vec3,
    pub rotation: glam::Quat,
    pub speed: f32,
    pub tune: &'a SlipTune,
}

/// FUN_002E08B0: the draft factor behind `leader` for a car at `p`: the leader's speed factor (0 below its +0x20 mph,
/// (s − +0x20) / +0x24 below +0x24, else 1) × (1 − zn) × (1 − xn) inside the box 0 ≤ z ≤ +0x40, |x|, |y| ≤ +0x48 of
/// the leader's frame (z backwards), with zn = z / +0x40 and xn = |x| / (+0x44 + (+0x48 − +0x44)·zn).
pub fn draft_factor(leader: &Leader, p: Vec3) -> f32 {
    let t = leader.tune;
    let s = leader.speed * MPH;
    if s < t.draft_speed {
        return 0.0;
    }
    let speed = if t.draft_range <= s { 1.0 } else { (s - t.draft_speed) / t.draft_range };
    let local = leader.rotation.inverse() * (p - leader.position);
    if !(0.0 <= local.z && local.z <= t.length && local.x.abs() <= t.far_half && local.y.abs() <= t.far_half) {
        return 0.0;
    }
    let zn = local.z / t.length;
    let xn = (local.x / (t.near_half + (t.far_half - t.near_half) * zn)).abs();
    (1.0 - zn) * (1.0 - xn) * speed
}

#[derive(Clone, Debug)]
pub struct Slipstream {
    pub tune: SlipTune,
    /// +0x24: the charge (1 = full).
    pub charge: f32,
    /// +0x28: firing.
    pub firing: bool,
    /// +0x29: available (charged full since it last ran out).
    pub available: bool,
    /// +0x2C: the hold timer.
    pub hold: f32,
    /// +0x40: this frame's draft factor.
    pub factor: f32,
    /// +0x14 / +0x18 / +0x1C: the camera values (FOV add, chase distance scale, eased value).
    pub fov: f32,
    pub dist: f32,
    pub ease: f32,
    /// The trail on this car's model (its +0x3C).
    pub trail: Trail,
    /// +0x48: the car this one drafted this frame (an index into the caller's leader list).
    pub leader: Option<usize>,
}

impl Slipstream {
    /// The constructor FUN_002E07B0 (charge 0, nothing available; +0x18 / +0x1C = 1) with the tune (FUN_002E08A0).
    pub fn new(tune: SlipTune) -> Slipstream {
        Slipstream { tune, charge: 0.0, firing: false, available: false, hold: 0.0, factor: 0.0, fov: 0.0, dist: 1.0, ease: 1.0, trail: Trail::default(), leader: None }
    }

    /// FUN_002E14D0: car +0x14C bit 4 clear (`blocked`), free driving (car +0x15C == 0), available, full and not firing.
    pub fn can_fire(&self, blocked: bool, free: bool) -> bool {
        !blocked && free && self.available && 1.0 <= self.charge && !self.firing
    }

    /// FUN_002E12F0: firing, charge 1. Its +0x10 = 0, owner +0x0C → +0x44 = 1, camera shake, rumble and the stats
    /// `gSST` / `nSST` are the caller's (`vehicle::Car`).
    pub fn fire(&mut self) {
        self.firing = true;
        self.charge = 1.0;
    }

    /// FUN_002E0870 (the car reset): not firing or available, charge and hold 0, the camera values back (+0x14 = 0,
    /// +0x18 = +0x1C = 1); its byte +0x20 has no ported counterpart.
    pub fn reset(&mut self) {
        self.stop();
        self.fov = 0.0;
        self.dist = 1.0;
        self.ease = 1.0;
    }

    /// FUN_002E12D8: everything off.
    pub fn stop(&mut self) {
        self.hold = 0.0;
        self.firing = false;
        self.charge = 0.0;
        self.available = false;
    }

    /// FUN_002E0CA8 for one game step `dt`. `draft` is FUN_002E0B20's best factor (Some when one is found; the car's
    /// own speed must reach +0x20 mph), `speed` the car's speed (m/s), `throttle` car +0x70, `ratio` the wheels in
    /// contact / wheel count, `forward_z` the body's z row, `camera` whether a local player's camera reads the values.
    /// Returns the acceleration to apply (× mass by the caller, FUN_0057AFB0).
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, dt: f32, draft: Option<f32>, speed: f32, throttle: f32, ratio: f32, z_row: Vec3, blocked: bool, camera: bool) -> Vec3 {
        let t = self.tune.clone();
        self.factor = 0.0;
        if self.firing {
            self.charge -= dt / t.burn;
            if self.charge <= self.factor {
                self.stop();
            }
            let a = z_row * (-self.charge.powf(t.exp) * t.amount * throttle * ratio);
            if camera {
                self.ease = t.ease_value;
                self.fov = approach(self.fov, t.fov, t.fov.abs() / t.cam_rise * dt);
                self.dist = approach(self.dist, t.dist, (t.dist - 1.0).abs() / t.cam_rise * dt);
            }
            return a;
        }
        if blocked {
            return Vec3::ZERO;
        }
        let r = if self.available { t.rate_available } else { t.rate_unavailable };
        match draft {
            None => {
                self.hold -= dt;
                if self.hold <= 0.0 {
                    // The car's own trail fades (+0x3C → +0x828 −= 0.1, not below 0).
                    self.trail.target = (self.trail.target - 0.1).max(0.0);
                    let step = dt / r;
                    self.charge -= step;
                    if speed * MPH < t.drain_speed {
                        self.charge -= step * 10.0;
                    }
                    if self.charge <= 0.0 {
                        self.stop();
                    }
                }
            }
            Some(f) => {
                self.factor = f;
                self.charge += (1.0 / t.charge + 1.0 / r) * dt * f;
                if 1.0 <= self.charge {
                    self.charge = 1.0;
                    self.available = true;
                    self.hold = t.hold;
                }
            }
        }
        if camera {
            if self.ease != 1.0 {
                self.ease += (1.0 - self.ease) * (1.0 / t.ease_time) * dt;
            }
            self.fov = approach(self.fov, 0.0, t.fov.abs() / t.cam_fall * dt);
            self.dist = approach(self.dist, 1.0, (t.dist - 1.0).abs() / t.cam_fall * dt);
        }
        Vec3::ZERO
    }
}

/// The slipstream trail on the car model (model +0x284, a 0x870-byte FUN_00566C50 object linked to the car's
/// slipstream turbo as its +0x3C by FUN_002F74B0, only for cars with one): a ring of 32 frames of the car, sampled
/// every 0.0333 s of game time (FUN_005676E8), drawn as a tube of 32 slices (FUN_00566EC8) with the texture
/// `fx_ssttrail_smoke` (the exhaust object DAT_006162C0 +0x10, FUN_002ED250).
#[derive(Clone, Debug)]
pub struct Trail {
    /// Per ring: rows x / y / z, position (+0x10..+0x3C), radius +0x40, alpha +0x44, spin rate +0x48, growth +0x4C.
    rings: [Ring; 32],
    /// +0x810: the next ring to write.
    next: usize,
    /// +0x824: the sampling timer (starts at 100, so the first frame samples).
    timer: f32,
    /// +0x828: the target strength (the draft factor of a car behind, FUN_002E0CA8), +0x82C its eased value.
    pub target: f32,
    pub shown: f32,
}

#[derive(Clone, Copy, Debug)]
struct Ring {
    rows: glam::Mat3,
    pos: Vec3,
    radius: f32,
    alpha: f32,
    spin: f32,
    growth: f32,
}

impl Default for Ring {
    fn default() -> Ring {
        Ring { rows: glam::Mat3::IDENTITY, pos: Vec3::ZERO, radius: 0.0, alpha: 0.0, spin: 0.0, growth: 0.0 }
    }
}

/// The constructor's constants (FUN_00566C50): the sample offset (+0x814..+0x81C) in the car's axes, the y scale of
/// the tube (+0x858), the growth (+0x854) and its decay (+0x85C), the spin range (+0x860), the start radius (+0x864)
/// and the alpha fade per second (+0x86C).
const OFFSET: Vec3 = Vec3::new(0.0, 0.8, 0.0);
const Y_SCALE: f32 = 0.2;
const GROWTH: f32 = 1.0;
const GROWTH_DECAY: f32 = 0.0;
const SPIN: f32 = 0.375;
const RADIUS: f32 = 2.0;
const FADE: f32 = 1.0;
/// The slices drawn (+0x830..+0x84F): 3..13 and 18..28 (the sides; the top and bottom are left open).
fn slice_on(k: usize) -> bool {
    (3..=13).contains(&k) || (18..=28).contains(&k)
}

impl Default for Trail {
    fn default() -> Trail {
        Trail { rings: [Ring::default(); 32], next: 0, timer: 100.0, target: 0.0, shown: 0.0 }
    }
}

impl Trail {
    /// FUN_005676E8(trail, car matrix) for the game step `dt`: every 0.0333 s the ring +0x810 takes the car's rows and
    /// its position moved by OFFSET in the car's axes, radius 2, alpha 1, growth 1 and a spin rate (2r − 1)·0.375
    /// (r from the shared rand); the eased strength +0x82C moves towards +0x828 by (target − shown)·dt, clamped to
    /// 0..1; then every ring grows (radius += growth·dt, growth −= growth·decay·dt), fades (alpha −= dt·1, clamped to
    /// 0..1) and turns about its own z by spin·dt (FUN_0023F3F0).
    pub fn update(&mut self, dt: f32, rows: glam::Mat3, pos: Vec3, rand: &mut crate::sound::GameRand) {
        self.timer += dt;
        if 0.0333 <= self.timer {
            let r = rand.next() as f32 * (1.0 / 32768.0) - 0.5;
            self.rings[self.next] = Ring { rows, pos: pos + rows * OFFSET, radius: RADIUS, alpha: 1.0, spin: (r + r) * SPIN, growth: GROWTH };
            self.timer = 0.0;
            self.next = (self.next + 1) % 32;
        }
        self.shown = (self.shown + (self.target - self.shown) * dt).clamp(0.0, 1.0);
        for g in &mut self.rings {
            g.radius += g.growth * dt;
            g.growth -= g.growth * GROWTH_DECAY * dt;
            g.alpha = (g.alpha - dt * FADE).clamp(0.0, 1.0);
            g.rows = g.rows * glam::Mat3::from_rotation_z(g.spin * dt);
        }
    }

    /// FUN_00566EC8's triangles: nothing while the eased strength is below 2/255. With a = clamp(2·strength, 0, 1),
    /// the rings from the newest back while their alpha · a > 0.03 and they lie in front of the camera ((p − eye) ·
    /// the camera's z row < 0); with at least two, each drawn slice k is a strip over those rings j: the points
    /// rows · (r·c_k.x, r·c_k.y·0.2, 0) + p and the same for c_(k+1), with c_k the 0.5-radius circle at 2πk/32 in the
    /// ring's x / y plane, UV (k / 32, j / 32), colour 0x7F7F7F and alpha (ring alpha · a·255 + 1) / 2 on the 0x80
    /// scale (0 on the newest ring). Drawn with FUN_0052ECB8(2, 0x80) (additive), no depth write.
    pub fn triangles(&self, eye: Vec3, cam_z: Vec3, out: &mut Vec<mc3_render::DynTri>) {
        if self.shown < 0.007843138 {
            return;
        }
        let a = (self.shown * 2.0).clamp(0.0, 1.0);
        let mut order = Vec::new();
        let mut i = if self.next == 0 { 31 } else { self.next - 1 };
        for _ in 0..32 {
            let g = &self.rings[i];
            if g.alpha * a <= 0.03 || 0.0 <= (g.pos - eye).dot(cam_z) {
                break;
            }
            order.push(i);
            i = if i == 0 { 31 } else { i - 1 };
        }
        // The game counts one ring past the last one it accepts (the loop exits with the count + 1).
        if order.len() < 32 {
            order.push(i);
        }
        if order.len() < 2 {
            return;
        }
        let circle = |k: usize| {
            let t = (k % 32) as f32 * 0.03125 * std::f32::consts::PI * 2.0;
            // (0, 0.5) turned by t (FUN_00244F90).
            Vec3::new(-0.5 * t.sin(), 0.5 * t.cos(), 0.0)
        };
        for k in (0..32).filter(|&k| slice_on(k)) {
            let (c0, c1) = (circle(k), circle(k + 1));
            let mut strip: Vec<(Vec3, [f32; 2], f32)> = Vec::new();
            for (j, &ri) in order.iter().enumerate() {
                let g = &self.rings[ri];
                let al = if j == 0 { 0.0 } else { ((((g.alpha * a * 255.0) as i32) & 0xFF) + 1 >> 1) as f32 / 128.0 };
                let at = |c: Vec3| g.rows.x_axis * (c.x * g.radius) + g.rows.y_axis * (c.y * g.radius * Y_SCALE) + g.pos;
                let v = j as f32 * 0.03125;
                strip.push((at(c0), [k as f32 * 0.03125, v], al));
                strip.push((at(c1), [(k + 1) as f32 * 0.03125, v], al));
            }
            let grey = 127.0 / 128.0;
            for w in 0..strip.len() - 2 {
                let (p, q, r) = (strip[w], strip[w + 1], strip[w + 2]);
                out.push(mc3_render::DynTri {
                    corners: [p.0, q.0, r.0],
                    uv: [p.1, q.1, r.1],
                    colors: [[grey, grey, grey, p.2], [grey, grey, grey, q.2], [grey, grey, grey, r.2]],
                });
            }
        }
    }
}

/// Moves `v` towards `to` by `step`, stopping at it.
fn approach(v: f32, to: f32, step: f32) -> f32 {
    if v < to { (v + step).min(to) } else if to < v { (v - step).max(to) } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tune() -> SlipTune {
        // The 350Z's values.
        SlipTune {
            exp: 3.0, amount: 100.0, burn: 1.5, charge: 0.5, rate_unavailable: 15.0, rate_available: 0.9, hold: 1.2,
            drain_speed: 20.0, draft_speed: 20.0, draft_range: 100.0, cam_rise: 1.0, cam_fall: 2.0, fov: 30.0, dist: 1.0,
            ease_time: 0.25, ease_value: 0.25, length: 45.0, near_half: 1.75, far_half: 4.0,
        }
    }

    #[test]
    fn drafting_charges_and_firing_pushes() {
        let t = tune();
        let leader = Leader { position: Vec3::ZERO, rotation: glam::Quat::IDENTITY, speed: 120.0 / MPH, tune: &t };
        // 9 m behind (the leader faces −z), centred: zn = 0.2, xn = 0, speed factor 1 (120 mph ≥ 100).
        let f = draft_factor(&leader, Vec3::new(0.0, 0.0, 9.0));
        assert!((f - 0.8).abs() < 1e-5, "{f}");
        // Ahead of the leader, or wider than the box: nothing.
        assert_eq!(draft_factor(&leader, Vec3::new(0.0, 0.0, -1.0)), 0.0);
        assert_eq!(draft_factor(&leader, Vec3::new(4.5, 0.0, 9.0)), 0.0);
        // Below the leader's +0x20 mph nothing; between, (s − 20) / 100.
        let slow = Leader { speed: 60.0 / MPH, ..leader };
        assert!((draft_factor(&slow, Vec3::new(0.0, 0.0, 9.0)) - 0.8 * 0.4).abs() < 1e-5);

        let mut s = Slipstream::new(t);
        let dt = 1.0 / 60.0;
        let mut frames = 0;
        while !s.available {
            s.update(dt, Some(f), 50.0, 1.0, 1.0, Vec3::Z, false, true);
            frames += 1;
        }
        // (1/0.5 + 1/15)·0.8 per second: full after ~0.6 s.
        assert!((35..40).contains(&frames), "{frames}");
        assert!(s.can_fire(false, true) && !s.can_fire(false, false));
        s.fire();
        let a = s.update(dt, None, 50.0, 1.0, 1.0, Vec3::Z, false, true);
        let c = 1.0 - dt / 1.5;
        assert!((a.z + c.powi(3) * 100.0).abs() < 1e-3, "{a}");
        for _ in 0..90 {
            s.update(dt, None, 50.0, 1.0, 1.0, Vec3::Z, false, true);
        }
        // Burnt out after 1.5 s: off and unavailable.
        assert!(!s.firing && !s.available && s.charge == 0.0);
    }

    #[test]
    fn the_trail_samples_fades_and_draws_its_side_slices() {
        let mut t = Trail::default();
        let mut rand = crate::sound::GameRand::new(1);
        // Nothing drawn while the eased strength is below 2/255.
        let mut tris = Vec::new();
        t.triangles(Vec3::new(0.0, 0.0, 50.0), Vec3::Z, &mut tris);
        assert!(tris.is_empty());
        t.target = 1.0;
        // The car drives along −z at 30 m/s for 2 s; the camera far behind it looks along −z (its z row +z).
        let mut z = 0.0;
        for _ in 0..120 {
            t.update(1.0 / 60.0, glam::Mat3::IDENTITY, Vec3::new(0.0, 0.0, z), &mut rand);
            z -= 0.5;
        }
        assert!((t.shown - (1.0 - (-2.0f32).exp())).abs() < 0.02, "{}", t.shown);
        t.triangles(Vec3::new(0.0, 0.0, 100.0), Vec3::Z, &mut tris);
        // Rings fade at 1/s and stop below 0.03: about 0.97 s of samples every 0.0333 s, 29 or 30 rings, plus the one
        // the game counts past the last; 22 slices of a strip of 2 triangles per ring step.
        let rings = tris.len() / 22 / 2 + 1;
        assert!(tris.len() % 22 == 0 && (29..=31).contains(&rings), "{} tris, {rings} rings", tris.len());
        // The newest ring's vertices have alpha 0.
        assert_eq!(tris[0].colors[0][3], 0.0);
    }

    #[test]
    fn a_full_charge_holds_then_drains() {
        let mut s = Slipstream::new(tune());
        s.charge = 1.0;
        s.available = true;
        s.hold = 1.2;
        let dt = 0.1;
        for _ in 0..11 {
            s.update(dt, None, 50.0, 0.0, 1.0, Vec3::Z, false, false);
        }
        assert_eq!(s.charge, 1.0);
        // The hold runs out on the 12th step (1.2 s), then 1 / 0.9 per second; ×11 below 20 mph, which empties it
        // and makes it unavailable.
        s.hold = 0.05;
        s.update(dt, None, 50.0, 0.0, 1.0, Vec3::Z, false, false);
        assert!((s.charge - (1.0 - 0.1 / 0.9)).abs() < 1e-5);
        s.update(dt, None, 5.0, 0.0, 1.0, Vec3::Z, false, false);
        assert!(s.charge == 0.0 && !s.available);
    }
}

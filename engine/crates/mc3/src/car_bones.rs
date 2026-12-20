//! The car update's other bone writers (R-19; docs/formats/car-definition.md "Other bone writers"). Each frame
//! FUN_002FC880 writes local matrices of the car's pose (render object +0xD0 → +4) besides the wheel bones
//! ([`crate::wheel_pose`]), in this order: the exhaust tips FUN_002FC288, the pop-up headlights FUN_002FBA60, the
//! moving aero parts FUN_002FBBB0, the blower kit FUN_002FA328 and the trunk FUN_002FA600; the exhaust effect
//! (FUN_002F8280 → FUN_002ED6C8) then reads the pose's world matrices, which are still the previous frame's; the pose
//! rebuild (vt+0x10 / vt+0x14: world[0] = local[0] · car matrix, world[i] = local[i] · world[parent]) follows, and
//! FUN_002FC628 shakes the exhaust tips' world matrices last. Matrices here are glam (the game's rows are the
//! columns) and in car space (the rebuild's root is the car matrix +0xA0).
//!
//! The spinner inserts (FUN_002F8580's tail on render +0x134) are [`Spinner`].

use glam::{Mat3, Mat4, Vec3};
use mc3_assets::BoneRig;

/// A matrix as the export writes it (rows x, y, z, then the position).
pub fn mat(m: &[f32; 12]) -> Mat4 {
    Mat4::from_cols(
        Vec3::new(m[0], m[1], m[2]).extend(0.0),
        Vec3::new(m[3], m[4], m[5]).extend(0.0),
        Vec3::new(m[6], m[7], m[8]).extend(0.0),
        Vec3::new(m[9], m[10], m[11]).extend(1.0),
    )
}

/// The rest skeleton (`Scene::skeleton`): each bone's parent and rest local.
#[derive(Clone, Debug, Default)]
pub struct Skeleton {
    pub parents: Vec<i32>,
    pub rest: Vec<Mat4>,
}

impl Skeleton {
    pub fn new(bones: &[(i32, [f32; 12])]) -> Skeleton {
        Skeleton { parents: bones.iter().map(|b| b.0).collect(), rest: bones.iter().map(|b| mat(&b.1)).collect() }
    }

    /// The pose rebuild (FUN_0058E8E8 / FUN_0058EA28) in car space: world[i] = world[parent] · local[i] (glam), in
    /// bone order; a bone without a parent (or with a later one, which the game's order never has) hangs from the
    /// root.
    pub fn worlds(&self, locals: &[Mat4]) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(locals.len());
        for (i, l) in locals.iter().enumerate() {
            let p = self.parents.get(i).copied().unwrap_or(-1);
            out.push(if 0 <= p && (p as usize) < i { out[p as usize] * *l } else { *l });
        }
        out
    }
}

/// What FUN_002FC880's writers read of the car's configuration (car object +0x304).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    /// +0x118C `RearBumperIdx`.
    pub rear_bumper: i32,
    /// +0x11EC `UseSideExhaust`, +0x11E8 `ExhaustSide`.
    pub use_side: bool,
    pub side: i32,
    /// +0x1200: the blower kit, `BlowerIdx` − 1 (−1 none).
    pub kit: i32,
    /// Render object +0x131: set by the car setup FUN_002F6BF8 only for `vp_slr_mclaren_04` (stricmp, FUN_00432850):
    /// its aero part rises halfway unless braking.
    pub half_raise: bool,
}

/// The per-frame inputs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    /// DAT_00618E20.
    pub dt: f32,
    /// Car sim +0x70 / +0x74 / +0xB0.
    pub throttle: f32,
    pub brake: f32,
    pub speed: f32,
    /// The engine's vibration angle +0x28 ([`crate::carsim::engine::Engine::vibrate`]).
    pub vibration: f32,
    /// Damage / MaxDamage (damage object +0x24 / type +0xC → +0xC); None without a damage object.
    pub damage: Option<f32>,
    /// The zone dents FUN_002C7730(car, 6 / 7 / 8) (the rear zones).
    pub rear_dents: [f32; 3],
    /// Car +0x2709: damage zone 9 drawn.
    pub trunk_drawn: bool,
    /// In the garage (DAT_00619B00 == 5) the aero parts follow the garage's flag DAT_006179B0 +0x7C0 instead of the
    /// speed; None elsewhere.
    pub garage_raised: Option<bool>,
    /// The render object's lights flag +0x1C0: 1 from the constructor, 0 in the garage but for the drive-out.
    pub lights: bool,
    /// The render object's ground frame +0xE0 (FUN_002F7F80, `neon::ground_frame`; on a miss the car's matrix with y
    /// = −10000) times the car matrix's inverse: the neon shadow bone's local.
    pub ground: Mat4,
    /// FUN_002EB110(rider): the handlebar turn, None without a rider (owner +0x20).
    pub handlebar: Option<f32>,
}

/// The garage's aero flag (DAT_006179B0 +0x7C0) and its timer (+0x7C4), both 0 when the garage is made (0x324F54): its
/// update FUN_003375C0 flips the flag once the timer passes 5 s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GarageAero {
    pub raised: bool,
    timer: f32,
}

impl GarageAero {
    pub fn step(&mut self, dt: f32) {
        self.timer += dt;
        if 5.0 < self.timer {
            self.timer = 0.0;
            self.raised = !self.raised;
        }
    }
}

/// The writers' state on the render object.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// +0x198 the pop-up angle, +0x1A8 its rate.
    pub popup_angle: f32,
    pub popup_rate: f32,
    /// +0x1AC..+0x1BC the aero blends.
    pub aero: [f32; 5],
    /// +0x1D0 the blower valve.
    pub valve: f32,
    /// +0x124 the trunk rate, +0x128 its angle, +0x12C the last vertical velocity.
    pub trunk_rate: f32,
    pub trunk_angle: f32,
    pub trunk_vy: f32,
}

/// The trunk spring's constants (the render object constructor FUN_002F63C0: +0x118 = 0.2, +0x11C = 0.08,
/// +0x120 = −0.5).
const TRUNK_MAX_RATE: f32 = 0.2;
const TRUNK_STIFFNESS: f32 = 0.08;
const TRUNK_GAIN: f32 = -0.5;

/// FUN_002FC288's tip position: per component the bone data corner (+0x18 `lo`, +0x24 `hi`) farther from the rest
/// position `p` (`lo` when |p − hi| < |p − lo|), and the position moves from `p` towards it by `f`, the mean dent of
/// the rear zones.
pub fn tip_position(p: Vec3, lo: Vec3, hi: Vec3, f: f32) -> Vec3 {
    let pick = |p: f32, lo: f32, hi: f32| if (p - hi).abs() < (p - lo).abs() { lo } else { hi };
    let t = Vec3::new(pick(p.x, lo.x, hi.x), pick(p.y, lo.y, hi.y), pick(p.z, lo.z, hi.z));
    p + (t - p) * f
}

/// FUN_002FBA60's step: the rate eases halfway to 1.5 rad/s towards the target while the angle is more than 0.03
/// away, else halfway to 0; the angle adds rate · dt. Returns the angle's change.
pub fn popup_step(s: &mut State, target: f32, dt: f32) -> f32 {
    let d = (s.popup_angle - target).abs();
    s.popup_rate += if 0.03 < d { ((target - s.popup_angle) / d * 1.5 - s.popup_rate) * 0.5 } else { (0.0 - s.popup_rate) * 0.5 };
    s.popup_angle += s.popup_rate * dt;
    s.popup_rate * dt
}

/// FUN_002FBBB0's target blend: 1, or for the half-raise car 0.5 unless the brake is above 0.5; 0 unless raised.
pub fn aero_target(raised: bool, half: bool, brake: f32) -> f32 {
    let t = if half && brake <= 0.5 { 0.5 } else { 1.0 };
    if raised { t } else { 0.0 }
}

/// FUN_002FBBB0's damage gate: d = min((damage − 0.5) / 0.3, 1) (−0.5 / 0.3 without a damage object); the parts with
/// index below 5 − (int)(max(d, 0) · 5) move, the rest keep their pose.
pub fn aero_moving(damage: Option<f32>) -> i32 {
    let d = ((damage.unwrap_or(0.0) - 0.5) / 0.3).min(1.0);
    5 - (d.max(0.0) * 5.0) as i32
}

/// FUN_002FBBB0's local for one part at blend `b`: its matrix (M+0x3720) turned about its own x, y, z
/// (FUN_0023F1A0 / F2D0 / F3F0) by the turn (M+0x36A0) · b, its position lerped to M+0x36DC by b.
pub fn aero_local(rest: Mat4, turn: Vec3, raised: Vec3, b: f32) -> Mat4 {
    let mut m = rest * Mat4::from_rotation_x(turn.x * b) * Mat4::from_rotation_y(turn.y * b) * Mat4::from_rotation_z(turn.z * b);
    let p = m.w_axis.truncate();
    m.w_axis = (p + (raised - p) * b).extend(1.0);
    m
}

/// FUN_002FA328's valve: moves towards the throttle when more than 0.01 away, by at most 10 · dt.
pub fn valve_step(v: f32, throttle: f32, dt: f32) -> f32 {
    let d = v - throttle;
    if 0.01 < d.abs() {
        let step = d.abs().min(dt * 10.0);
        if d < 0.0 { v + step } else { v - step }
    } else {
        v
    }
}

/// FUN_0023F088(angle, m, axis): the 3x3 left-multiplied by the rotation about the axis (FUN_0023F578 →
/// FUN_0023F8B8): none for a zero angle, Rz(−angle) for a zero axis; the translation stays.
pub fn turn_about(m: Mat4, axis: Vec3, angle: f32) -> Mat4 {
    if angle == 0.0 {
        return m;
    }
    let r = if axis == Vec3::ZERO { Mat3::from_rotation_z(-angle) } else { Mat3::from_axis_angle(axis.normalize(), angle) };
    let t = r * Mat3::from_mat4(m);
    Mat4::from_cols(t.x_axis.extend(0.0), t.y_axis.extend(0.0), t.z_axis.extend(0.0), m.w_axis)
}

/// FUN_002FA328's valve local: the kit's valve matrix (M+0x31C0) turned about its own row 0 by valve · π/2.
pub fn valve_local(rest: Mat4, valve: f32) -> Mat4 {
    turn_about(rest, rest.x_axis.truncate(), valve * 1.570_796_4)
}

/// FUN_002FA600's spring with the trunk point's vertical velocity `vy`: k = min((vy − last) · −0.5, 0.03), the rate
/// moves by (max(k, 0) − angle) · 0.08, clamped to ±0.2, the angle adds it and bounces at 0 (rate · −0.25).
pub fn trunk_step(s: &mut State, vy: f32) {
    let k = ((vy - s.trunk_vy) * TRUNK_GAIN).min(0.03);
    s.trunk_vy = vy;
    let rate = (s.trunk_rate + (k.max(0.0) - s.trunk_angle) * TRUNK_STIFFNESS).clamp(-TRUNK_MAX_RATE, TRUNK_MAX_RATE);
    s.trunk_rate = rate;
    s.trunk_angle += rate;
    if s.trunk_angle < 0.0 {
        s.trunk_angle = 0.0;
        s.trunk_rate = -rate * 0.25;
    }
}

/// One spinner insert's entry (render object +0x134 + 0x10 · index: +0x00 rate, +0x04 angle, +0x0C target).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spinner {
    pub rate: f32,
    pub angle: f32,
    pub target: f32,
}

impl Spinner {
    /// FUN_002F8580: the target is the wheel spin +0x188 · dt · 0.9 (negated on the right); then the rate moves
    /// towards a target above 0.001 in magnitude by dt · 0.05 (not past it), decays by rate · 0.1 · dt, is clamped to
    /// ±3π · dt, and the angle adds it, wrapped by its truncated turns.
    pub fn step(&mut self, spin: f32, left: bool, dt: f32) {
        self.target = if left { spin } else { -spin } * dt * 0.9;
        let t = self.target;
        if 0.001 < t.abs() {
            if 0.0 < t {
                if self.rate < t {
                    self.rate += dt * 0.05;
                }
            } else if t < self.rate {
                self.rate -= dt * 0.05;
            }
        }
        let max = dt * 9.424_778;
        self.rate -= self.rate * 0.1 * dt;
        self.rate = self.rate.min(max).max(-max);
        self.angle += self.rate;
        self.angle -= (self.angle / 6.283_185_5).trunc() * 6.283_185_5;
    }

    /// Flag +0x16B (set by the configuration apply FUN_002C6678 when it changes the rims): the rates restart at
    /// −1.5π · dt on the left and 1.5π · dt on the right, after that update's step (0x2F93A8). Every car gets one: the
    /// set-ups FUN_0050B920 / FUN_00416250 / FUN_0050B708 apply the whole configuration again once its render object
    /// exists.
    pub fn kick(&mut self, left: bool, dt: f32) {
        let r = dt * 9.424_778 * 0.5;
        self.rate = if left { -r } else { r };
    }

    /// The parts draw's second matrix for the rim (FUN_00304278): the axle bone turned about x by the angle
    /// (FUN_0023F1A0), on the right after turning it about y by π (FUN_0023F2D0); relative to the axle.
    pub fn local(&self, left: bool) -> Mat4 {
        let spin = Mat4::from_rotation_x(self.angle);
        if left { spin } else { Mat4::from_rotation_y(std::f32::consts::PI) * spin }
    }
}

/// A car's posable skeleton with its writers.
#[derive(Clone, Debug)]
pub struct Bones {
    pub skeleton: Skeleton,
    pub rig: BoneRig,
    pub config: Config,
    pub state: State,
    /// The pose's locals (+4), kept between frames (the pop-ups turn theirs incrementally; skipped aero parts keep
    /// theirs).
    pub locals: Vec<Mat4>,
    /// The pose's worlds (+8) in car space after the last update, the tips' shake included.
    pub worlds: Vec<Mat4>,
    /// The rest worlds' inverses: a part placed at its bone's rest moves by worlds[b] · rest⁻¹.
    pub rest_inverse: Vec<Mat4>,
}

impl Bones {
    pub fn new(skeleton: Skeleton, rig: BoneRig) -> Bones {
        let locals = skeleton.rest.clone();
        let worlds = skeleton.worlds(&locals);
        let rest_inverse = worlds.iter().map(|w| w.inverse()).collect();
        Bones { skeleton, rig, config: Config { kit: -1, ..Default::default() }, state: State::default(), locals, worlds, rest_inverse }
    }

    fn bone(&self, b: i32) -> Option<usize> {
        (0 <= b && (b as usize) < self.locals.len()).then_some(b as usize)
    }

    /// The tip bones FUN_002FC288 / FUN_002FC628 move: the rear bumper's pair, or with the side exhaust the side's bone.
    fn tip_bones(&self) -> Vec<usize> {
        if self.config.use_side {
            let s = self.config.side;
            return (0..24).contains(&s).then(|| self.rig.side_exhausts.get(s as usize).copied()).flatten().and_then(|b| self.bone(b)).into_iter().collect();
        }
        self.rig.tips.iter().filter(|t| t.0 as i32 == self.config.rear_bumper).filter_map(|t| self.bone(t.2)).collect()
    }

    /// One car update's writers, the rebuild and the shake. `trunk_vy` gives the vertical world velocity of the car
    /// body at a car-space point (the rigid body's vt+0x40), asked only while the trunk spring runs.
    pub fn update(&mut self, i: &Inputs, trunk_vy: impl FnOnce(Vec3) -> f32) {
        let dt = i.dt;
        // FUN_002FC288: the tips' positions (rear bumper pair only; none with the side exhaust).
        if !self.config.use_side {
            let f = (i.rear_dents[0] + i.rear_dents[1] + i.rear_dents[2]) * 0.333_333_3;
            let tips: Vec<_> = self.rig.tips.iter().filter(|t| t.0 as i32 == self.config.rear_bumper).cloned().collect();
            for (_, _, bone, p, lo, hi) in tips {
                if let Some(b) = self.bone(bone) {
                    self.locals[b].w_axis = tip_position(Vec3::from(p), Vec3::from(lo), Vec3::from(hi), f).extend(1.0);
                }
            }
        }
        // FUN_002FBA60: the pop-up headlights (render +0x1C0, the lights flag, is 1 from the constructor in a race).
        // The garage's update holds it 0 in state 0 (FUN_003375C0, 0x338498) and the drive-out sets it (FUN_00332090).
        let target = if i.lights { self.rig.popup_angle } else { 0.0 };
        let turn = popup_step(&mut self.state, target, dt);
        for &bone in self.rig.popups.clone().iter() {
            if let Some(b) = self.bone(bone) {
                self.locals[b] *= Mat4::from_rotation_x(turn);
            }
        }
        // FUN_002FBBB0: the aero parts.
        let raised = i.garage_raised.unwrap_or(90.0 < i.speed * 2.237);
        let target = aero_target(raised, self.config.half_raise, i.brake);
        let moving = aero_moving(i.damage);
        for (index, bone, turn, pos, m) in self.rig.aero.clone() {
            let k = index as usize;
            let Some(b) = self.bone(bone) else { continue };
            if (index as i32) < moving && k < 5 {
                self.state.aero[k] += dt * (target - self.state.aero[k]);
                self.locals[b] = aero_local(mat(&m), Vec3::from(turn), Vec3::from(pos), self.state.aero[k]);
            }
        }
        // FUN_002FA328: the blower kit.
        let kit = self.config.kit;
        if (0..24).contains(&kit) {
            if let Some(b) = self.rig.blowers.get(kit as usize).and_then(|&b| self.bone(b)) {
                let r = Mat3::from_rotation_z(i.vibration * 0.5);
                let t = self.locals[b].w_axis;
                self.locals[b] = Mat4::from_cols(r.x_axis.extend(0.0), r.y_axis.extend(0.0), r.z_axis.extend(0.0), t);
            }
            if let Some(b) = self.rig.valves.get(kit as usize).and_then(|&b| self.bone(b)) {
                self.state.valve = valve_step(self.state.valve, i.throttle, dt);
                let rest = self.rig.valve_rest.get(kit as usize).map_or(Mat4::IDENTITY, mat);
                self.locals[b] = valve_local(rest, self.state.valve);
            }
        }
        // FUN_002FA600: the trunk (zone 9 drawn and damage above half), from the rest local the constructor captured
        // (render +0x250, FUN_002F94C8). The hood bone's write (render +0x220 · Rx(0)) holds it at rest.
        if let Some(b) = self.bone(self.rig.trunk) {
            if i.trunk_drawn && i.damage.is_some_and(|d| 0.5 < d) {
                let vy = trunk_vy(self.worlds[b].w_axis.truncate());
                trunk_step(&mut self.state, vy);
            }
            self.locals[b] = self.skeleton.rest[b] * Mat4::from_rotation_x(-self.state.trunk_angle);
        }
        // FUN_002FC880 0x2FCD1C: the neon shadow bone M+0x2DA0 (the bikes' and some cars') takes the ground frame,
        // local = +0xE0 · car⁻¹ (FUN_00240B20, FUN_0023E2B8); its world is written too, and the rebuild below
        // recomputes it from the local.
        if let Some(b) = self.bone(self.rig.neon_shadow) {
            self.locals[b] = i.ground;
        }
        // The rebuild, then FUN_002FC628: each tip's world moves along its own x row by vibration · 0.25.
        self.worlds = self.skeleton.worlds(&self.locals);
        for b in self.tip_bones() {
            let w = &mut self.worlds[b];
            let shift = w.x_axis.truncate() * (i.vibration * 0.25);
            w.w_axis += shift.extend(0.0);
        }
        // The draw FUN_002FD818 (0x2FDF00..): with a rider and unpaused, the handlebars' world M+0x2DAC turns about
        // its own z by −FUN_002EB110 (FUN_0023F3F0: x' = x·c + y·s, y' = y·c − x·s), after the rebuild, so the bones
        // under it do not follow. The draw turns the stored world in place once a draw and skips it while paused (no
        // rebuild then); turning once an update, after the rebuild, is the same.
        if let (Some(h), Some(b)) = (i.handlebar, self.bone(self.rig.handlebars)) {
            self.worlds[b] *= Mat4::from_rotation_z(-h);
        }
    }

    /// Whether a writer poses bone `b` or one of its ancestors.
    pub fn moves(&self, b: usize) -> bool {
        let written: Vec<i32> = self
            .rig
            .tips
            .iter()
            .map(|t| t.2)
            .chain(self.rig.blowers.iter().copied())
            .chain(self.rig.valves.iter().copied())
            .chain(self.rig.popups.iter().copied())
            .chain(self.rig.aero.iter().map(|a| a.1))
            .chain(self.rig.side_exhausts.iter().copied())
            .chain([self.rig.trunk, self.rig.neon_shadow, self.rig.handlebars])
            .filter(|&x| 0 <= x)
            .collect();
        let mut k = b as i32;
        while 0 <= k && (k as usize) < self.skeleton.parents.len() {
            if written.contains(&k) {
                return true;
            }
            let p = self.skeleton.parents[k as usize];
            if k <= p {
                break;
            }
            k = p;
        }
        false
    }

    /// The movement of a part placed at bone `b`'s rest pose.
    pub fn moved(&self, b: usize) -> Mat4 {
        match (self.worlds.get(b), self.rest_inverse.get(b)) {
            (Some(w), Some(r)) => *w * *r,
            _ => Mat4::IDENTITY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Mat4, b: Mat4) -> bool {
        a.abs_diff_eq(b, 1e-5)
    }

    #[test]
    fn rebuild_chains_parents() {
        let t = |x: f32| {
            let mut m = [0.0; 12];
            m[0] = 1.0;
            m[4] = 1.0;
            m[8] = 1.0;
            m[9] = x;
            m
        };
        let s = Skeleton::new(&[(-1, t(1.0)), (0, t(2.0)), (1, t(3.0))]);
        let w = s.worlds(&s.rest);
        assert_eq!(w[2].w_axis.truncate(), Vec3::new(6.0, 0.0, 0.0));
    }

    #[test]
    fn tips_move_to_the_farther_corner() {
        // The 350Z's b0 left tip: p = (−0.400, 0.257, 2.098), lo z 2.0716 (farther), hi x −0.3806 (farther).
        let p = Vec3::new(-0.400264, 0.257219, 2.098079);
        let lo = Vec3::new(-0.400264, 0.257219, 2.071635);
        let hi = Vec3::new(-0.380573, 0.257219, 2.098079);
        assert_eq!(tip_position(p, lo, hi, 0.0), p);
        let q = tip_position(p, lo, hi, 1.0);
        assert!((q - Vec3::new(-0.380573, 0.257219, 2.071635)).length() < 1e-6, "{q}");
    }

    #[test]
    fn the_garage_flips_the_aero_every_five_seconds() {
        let mut g = GarageAero::default();
        let seq: Vec<bool> = (0..12)
            .map(|_| {
                g.step(1.0);
                g.raised
            })
            .collect();
        assert_eq!(seq.iter().position(|&r| r), Some(5));
        assert!(seq[10] && !seq[11]);
    }

    #[test]
    fn popups_ease_to_the_raised_angle() {
        let mut s = State::default();
        let mut total = 0.0;
        for _ in 0..600 {
            total += popup_step(&mut s, 0.698, 1.0 / 60.0);
        }
        assert!((s.popup_angle - 0.698).abs() <= 0.03, "{}", s.popup_angle);
        assert!((total - s.popup_angle).abs() < 1e-5);
        // First step from rest: rate = 0.75.
        let mut s = State::default();
        popup_step(&mut s, std::f32::consts::PI, 0.1);
        assert!((s.popup_rate - 0.75).abs() < 1e-6 && (s.popup_angle - 0.075).abs() < 1e-6);
    }

    #[test]
    fn aero_gates() {
        assert_eq!(aero_target(true, false, 0.0), 1.0);
        assert_eq!(aero_target(true, true, 0.0), 0.5);
        assert_eq!(aero_target(true, true, 0.6), 1.0);
        assert_eq!(aero_target(false, true, 0.6), 0.0);
        assert_eq!(aero_moving(None), 5);
        assert_eq!(aero_moving(Some(0.5)), 5);
        assert_eq!(aero_moving(Some(0.62)), 3);
        assert_eq!(aero_moving(Some(0.8)), 0);
        // Blend 1: turned and moved to the raised position; blend 0: the matrix.
        let rest = Mat4::from_translation(Vec3::new(0.0, 0.797, 1.862));
        assert!(near(aero_local(rest, Vec3::new(-0.056549, 0.0, 0.0), Vec3::new(0.0, 0.876, 1.862), 0.0), rest));
        let up = aero_local(rest, Vec3::new(-0.056549, 0.0, 0.0), Vec3::new(0.0, 0.876, 1.862), 1.0);
        assert!(near(up, Mat4::from_translation(Vec3::new(0.0, 0.876, 1.862)) * Mat4::from_rotation_x(-0.056549)));
    }

    #[test]
    fn valve_and_trunk() {
        assert_eq!(valve_step(0.0, 0.005, 0.1), 0.0);
        assert!((valve_step(0.0, 1.0, 1.0 / 60.0) - 10.0 / 60.0).abs() < 1e-6);
        assert!((valve_step(0.0, 0.05, 1.0) - 0.05).abs() < 1e-6);
        assert!((valve_step(1.0, 0.0, 1.0 / 60.0) - (1.0 - 10.0 / 60.0)).abs() < 1e-6);
        // The valve turns about its own x row.
        let rest = Mat4::from_rotation_y(0.3) * Mat4::from_translation(Vec3::new(0.1, 0.2, 0.3));
        let v = valve_local(rest, 1.0);
        assert!(near(v, Mat4::from_translation(rest.w_axis.truncate()) * Mat4::from_mat3(Mat3::from_mat4(rest) * Mat3::from_rotation_x(1.570_796_4))));
        assert!(near(turn_about(Mat4::IDENTITY, Vec3::ZERO, 0.5), Mat4::from_rotation_z(-0.5)));
        // A drop (vy falls by 0.1): k = 0.05 → 0.03; rate = 0.03 · 0.08.
        let mut s = State::default();
        trunk_step(&mut s, -0.1);
        assert!((s.trunk_rate - 0.0024).abs() < 1e-7 && (s.trunk_angle - 0.0024).abs() < 1e-7 && s.trunk_vy == -0.1);
        // Rising: k < 0 → 0; the spring pulls back and bounces at 0 with a quarter of the rate.
        let mut s = State { trunk_angle: 0.001, trunk_rate: -0.01, ..Default::default() };
        trunk_step(&mut s, 0.0);
        assert_eq!(s.trunk_angle, 0.0);
        assert!((s.trunk_rate - (-(-0.01 - 0.001 * 0.08) * 0.25)).abs() < 1e-7);
    }

    #[test]
    fn spinners_lag_the_wheel() {
        let dt = 1.0 / 60.0;
        let mut s = Spinner::default();
        s.step(30.0, true, dt);
        assert!((s.target - 30.0 * dt * 0.9).abs() < 1e-6);
        let r = dt * 0.05 * (1.0 - 0.1 * dt);
        assert!((s.rate - r).abs() < 1e-8 && (s.angle - r).abs() < 1e-8);
        // The right side's target is negated, its rate falls.
        let mut s = Spinner::default();
        s.step(30.0, false, dt);
        assert!(s.rate < 0.0);
        // Clamped at ±3π · dt and wrapped.
        let mut s = Spinner { rate: 1.0, angle: 6.2, target: 0.0 };
        s.step(0.0, true, dt);
        assert!((s.rate - dt * 9.424_778).abs() < 1e-6);
        assert!((s.angle - (6.2 + dt * 9.424_778 - 6.283_185_5)).abs() < 1e-5);
        let mut s = Spinner::default();
        s.kick(true, dt);
        assert!((s.rate + dt * 1.5 * std::f32::consts::PI).abs() < 1e-5);
        // The right insert: Ry(π) then Rx(angle).
        let s = Spinner { angle: 0.4, ..Default::default() };
        assert!(near(s.local(false), Mat4::from_rotation_y(std::f32::consts::PI) * Mat4::from_rotation_x(0.4)));
    }

    #[test]
    fn update_poses_the_rig() {
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
        let mut trunk = id;
        trunk[10] = 1.24;
        let skeleton = Skeleton::new(&[(-1, id), (0, trunk), (0, id), (0, id)]);
        let rig = BoneRig {
            tips: vec![(0, 0, 2, [0.4, 0.25, 2.1], [0.4, 0.25, 2.0], [0.4, 0.25, 2.1]), (1, 0, 3, [0.0; 3], [0.0; 3], [0.0; 3])],
            trunk: 1,
            popups: vec![-1, -1, -1, -1],
            neon_shadow: -1,
            handlebars: -1,
            ..Default::default()
        };
        let mut b = Bones::new(skeleton, rig);
        let inputs = Inputs { dt: 1.0 / 60.0, vibration: 0.04, rear_dents: [0.5; 3], damage: Some(0.9), trunk_drawn: true, ..Default::default() };
        let mut asked = None;
        b.update(&inputs, |p| {
            asked = Some(p);
            -0.1
        });
        assert_eq!(asked, Some(Vec3::new(0.0, 1.24, 0.0)), "the trunk point is the previous world");
        assert!((b.state.trunk_angle - 0.0024).abs() < 1e-7);
        assert!(near(b.locals[1], Mat4::from_translation(Vec3::new(0.0, 1.24, 0.0)) * Mat4::from_rotation_x(-0.0024)));
        // Bumper 0's tip: z halfway to 2.0, then shaken along x by 0.04 · 0.25; bumper 1's untouched.
        assert!((b.worlds[2].w_axis.truncate() - Vec3::new(0.41, 0.25, 2.05)).length() < 1e-6, "{}", b.worlds[2].w_axis);
        assert_eq!(b.worlds[3], Mat4::IDENTITY);
        assert!(b.moves(1) && b.moves(2) && !b.moves(0));
        // Without zone 9 drawn the spring holds.
        let mut b2 = b.clone();
        b2.update(&Inputs { trunk_drawn: false, ..inputs }, |_| panic!("not asked"));
        assert_eq!(b2.state.trunk_angle, b.state.trunk_angle);
    }

    #[test]
    fn bike_bones() {
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
        let skeleton = Skeleton::new(&[(-1, id), (0, id), (0, id), (2, id)]);
        let rig = BoneRig { trunk: -1, neon_shadow: 1, handlebars: 2, ..Default::default() };
        let mut b = Bones::new(skeleton, rig);
        let ground = Mat4::from_translation(Vec3::new(0.0, -0.4, 0.0));
        b.update(&Inputs { ground, handlebar: Some(0.3), ..Default::default() }, |_| 0.0);
        assert!(near(b.worlds[1], ground));
        // x' = x·cos 0.3 − y·sin 0.3 for the turn by −0.3; the child keeps the rebuild's world.
        assert!((b.worlds[2].x_axis.truncate() - Vec3::new(0.3f32.cos(), -0.3f32.sin(), 0.0)).length() < 1e-6);
        assert_eq!(b.worlds[3], Mat4::IDENTITY);
        assert!(b.moves(1) && b.moves(3) && !b.moves(0));
        b.update(&Inputs { ground, handlebar: None, ..Default::default() }, |_| 0.0);
        assert_eq!(b.worlds[2], Mat4::IDENTITY);
    }
}

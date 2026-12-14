//! Camera effects (`tune/camera/default.camfx`, `camFX`; docs/formats/camera.md "camFX", K-02).
//!
//! The player's camFX object (player +0x10, constructor FUN_00518938) holds three effect blocks of 0xA8 bytes
//! (FUN_005189F8): `Shake` (+0x20), `Rumble` (+0xC8) and `DrivingRumble` (+0x170). Each frame the player update
//! applies the active blocks to the current camera matrix (FUN_00518DD8, called at 0x5168FC). In free driving only
//! `DrivingRumble` runs: the player update sets it every frame (FUN_00519488(camfx, 2, scale) at 0x516564) with a
//! scale from the car's speed (`driving_rumble_scale`). `Shake` starts only from the special cameras
//! (FUN_005194C8 via 0x5145E8) and `Rumble` only from an event handler (0x511214).

use crate::sound::GameRand;
use glam::Vec3;
use mc3_assets::tune::Tune;

/// One effect block (FUN_005189F8 defaults; the field names are the `camFX` registration's, FUN_00519520).
#[derive(Clone, Debug)]
pub struct FxBlock {
    pub car_rot_amp: Vec3,    // +0x00 CarRotAmp
    pub car_rot_freq: Vec3,   // +0x0C CarRotFreq
    pub car_rot_random: Vec3, // +0x18 CarRotRandom
    pub rot_amp: Vec3,        // +0x30 RotAmp
    pub rot_freq: Vec3,       // +0x3C RotFreq
    pub rot_random: Vec3,     // +0x48 RotRandom
    pub tran_amp: Vec3,       // +0x60 TranAmp
    pub tran_freq: Vec3,      // +0x6C TranFreq
    pub tran_random: Vec3,    // +0x78 TranRandom
    pub magnitude: f32,       // +0x94 Magnitude
    /// Phases (+0x24, +0x54, +0x84), timer +0x90, scale +0x98, rotation / translation rates +0x9C / +0xA0 and the
    /// state +0xA4 (0 off, 1 timed, 2 continuous).
    phase: [Vec3; 3],
    pub timer: f32,
    pub scale: f32,
    rot_rate: f32,
    tran_rate: f32,
    pub state: u32,
}

impl FxBlock {
    fn from_tune(t: &Tune, block: &str) -> FxBlock {
        let v = |k: &str, d: Vec3| t.vec3(&format!("{block}.{k}"), d);
        FxBlock {
            car_rot_amp: v("CarRotAmp", Vec3::ZERO),
            car_rot_freq: v("CarRotFreq", Vec3::splat(50.0)),
            car_rot_random: v("CarRotRandom", Vec3::ZERO),
            rot_amp: v("RotAmp", Vec3::new(0.0, 0.0, 0.02)),
            rot_freq: v("RotFreq", Vec3::new(35.0, 50.0, 40.0)),
            rot_random: v("RotRandom", Vec3::ZERO),
            tran_amp: v("TranAmp", Vec3::new(0.2, 0.15, 0.2)),
            tran_freq: v("TranFreq", Vec3::new(35.0, 50.0, 41.0)),
            tran_random: v("TranRandom", Vec3::ZERO),
            magnitude: t.f32(&format!("{block}.Magnitude"), 3.0),
            phase: [Vec3::ZERO; 3],
            timer: 0.0,
            scale: 2.0,
            rot_rate: 1.0,
            tran_rate: 1.0,
            state: 0,
        }
    }

    /// FUN_005194C8(duration, scale, camfx), the `Shake` start (called by the special cameras with their
    /// JoltDuration / JoltAmplitude, 0x515E50): replaces a weaker running shake (Magnitude·scale·timer smaller than
    /// Magnitude·scale'·duration) with a timed one. Also the slipstream turbo's fire (FUN_002E12F0 → FUN_005145E8).
    pub fn start_timed(&mut self, duration: f32, scale: f32) {
        if self.magnitude * self.scale * self.timer < self.magnitude * scale * duration {
            self.timer = duration;
            self.tran_rate = 1.0;
            self.state = 1;
            self.scale = scale;
            self.rot_rate = 1.0;
        }
    }

    /// FUN_00519488(camfx, block, scale): continuous, timer 1, the given scale, rates 1.
    pub fn set_continuous(&mut self, scale: f32) {
        self.state = 2;
        self.timer = 1.0;
        self.scale = scale;
        self.rot_rate = 1.0;
        self.tran_rate = 1.0;
    }
}

/// FUN_00518B88: phase += rate·(1/60)·freq per axis; out = (sin(phase)·amp + (2r − 1)·random)·k with one `rand()`
/// per axis (x, y, z in that order).
fn oscillate(rate: f32, k: f32, phase: &mut Vec3, freq: Vec3, amp: Vec3, random: Vec3, rand: &mut GameRand) -> Vec3 {
    *phase += freq * (rate * (1.0 / 60.0));
    let mut r = || rand.next() as f32 * 3.0517578e-05;
    let (rx, ry, rz) = (r(), r(), r());
    Vec3::new(
        (phase.x.sin() * amp.x + rx * (random.x + random.x) - random.x) * k,
        (phase.y.sin() * amp.y + ry * (random.y + random.y) - random.y) * k,
        (phase.z.sin() * amp.z + rz * (random.z + random.z) - random.z) * k,
    )
}

/// A camera frame as the game's 4 × 3 matrices hold it: rows x (right), y (up), z (back) and the position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
    pub pos: Vec3,
}

impl Frame {
    /// FUN_0023F1A0: turn the frame about its own x row by `a` (right-handed).
    pub(crate) fn rot_own_x(&mut self, a: f32) {
        let (s, c) = a.sin_cos();
        let (y, z) = (self.y, self.z);
        self.z = z * c - y * s;
        self.y = y * c + z * s;
    }
    /// FUN_0023F3F0: turn the frame about its own z row by `a`.
    fn rot_own_z(&mut self, a: f32) {
        let (s, c) = a.sin_cos();
        let (x, y) = (self.x, self.y);
        self.y = y * c - x * s;
        self.x = x * c + y * s;
    }
    /// FUN_0023F0F8: M = M · RotY(a) on the rotation rows (FUN_0023F7B8, right-handed about world y).
    pub(crate) fn rot_world_y(&mut self, a: f32) {
        let q = glam::Quat::from_rotation_y(a);
        self.x = q * self.x;
        self.y = q * self.y;
        self.z = q * self.z;
    }
}

/// FUN_00240040: the rotation rows from Euler angles e (c = cos e, s = sin e).
pub(crate) fn euler_rows(e: Vec3) -> [Vec3; 3] {
    let (sx, cx) = e.x.sin_cos();
    let (sy, cy) = e.y.sin_cos();
    let (sz, cz) = e.z.sin_cos();
    [
        Vec3::new(cy * cz, cy * sz, -sy),
        Vec3::new(sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy),
        Vec3::new(cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy),
    ]
}

/// The player's camFX object.
#[derive(Clone, Debug)]
pub struct CamFx {
    /// Shake, Rumble, DrivingRumble.
    pub blocks: [FxBlock; 3],
    /// `CamRiseUp` +0x10, `CamRiseDn` +0x14, `CamPitchUp` +0x18, `CamPitchDn` +0x1C (FUN_00518938's defaults 0.75, 0,
    /// 10°, 5°; `default.camfx` sets none): the hill camera's factors (`vehicle::hill_term`).
    pub rise_pitch: [f32; 4],
    /// `CamRotRate` +0x0C (FUN_00518938: 0.3): the race-end Over view's orbit rate (rad/s, FUN_00517808).
    pub rot_rate: f32,
}

/// FUN_00518938's `CamRiseUp`, `CamRiseDn`, `CamPitchUp`, `CamPitchDn`.
pub const RISE_PITCH: [f32; 4] = [0.75, 0.0, 0.17453292, 0.08726646];

pub const SHAKE: usize = 0;
/// `Rumble`: Agro's strike mode (FUN_005145B8 / FUN_005145D8).
pub const RUMBLE: usize = 1;
pub const DRIVING_RUMBLE: usize = 2;

impl CamFx {
    pub fn from_tune(t: &Tune) -> CamFx {
        let d = RISE_PITCH;
        let rise_pitch = [t.f32("CamRiseUp", d[0]), t.f32("CamRiseDn", d[1]), t.f32("CamPitchUp", d[2]), t.f32("CamPitchDn", d[3])];
        CamFx { blocks: [FxBlock::from_tune(t, "Shake"), FxBlock::from_tune(t, "Rumble"), FxBlock::from_tune(t, "DrivingRumble")], rise_pitch, rot_rate: t.f32("CamRotRate", 0.3) }
    }

    /// FUN_00518DD8(camfx, camera matrix, car position), once per frame. For each active block with
    /// k = Magnitude·scale·timer ≠ 0: three oscillators give the car-relative rotation c, the rotation r and the
    /// translation t. With c ≠ 0 and the camera more than √0.02 m from the car, the camera orbits the car: a frame
    /// looking from the camera at the car (FUN_002410D8) is turned by c.x about its x, c.z about its z and c.y about
    /// world y, the camera moves to car − distance · its z row, and the camera's rows turn by c.y about world y, −c.z
    /// about their z and −c.x about their x. Then camera = E(r, t) · camera (FUN_0023E2B8): r turns it in its own
    /// frame and t moves it along its own axes. Timed blocks (state 1) count their timer down by 1/60.
    pub fn apply(&mut self, cam: &mut Frame, car: Vec3, rand: &mut GameRand) {
        for b in &mut self.blocks {
            match b.state {
                0 => continue,
                1 => {
                    b.timer -= 1.0 / 60.0;
                    if b.timer <= 0.0 {
                        b.state = 0;
                        continue;
                    }
                }
                _ => {}
            }
            let k = b.magnitude * b.scale * b.timer;
            if k == 0.0 {
                continue;
            }
            let [p0, p1, p2] = &mut b.phase;
            let c = oscillate(1.0, k, p0, b.car_rot_freq, b.car_rot_amp, b.car_rot_random, rand);
            let r = oscillate(b.rot_rate, k, p1, b.rot_freq, b.rot_amp, b.rot_random, rand);
            let t = oscillate(b.tran_rate, k, p2, b.tran_freq, b.tran_amp, b.tran_random, rand);
            if c.length_squared() != 0.0 && 0.02 < cam.pos.distance_squared(car) {
                let d = cam.pos - car;
                let z = (-d).normalize();
                let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
                let mut look = Frame { x, y: z.cross(x), z, pos: car };
                look.rot_own_x(c.x);
                look.rot_own_z(c.z);
                look.rot_world_y(c.y);
                let dist = d.length();
                cam.rot_world_y(c.y);
                cam.rot_own_z(-c.z);
                cam.rot_own_x(-c.x);
                cam.pos = car - look.z * dist;
            }
            let e = euler_rows(r);
            let rows = |v: Vec3| cam.x * v.x + cam.y * v.y + cam.z * v.z;
            *cam = Frame { x: rows(e[0]), y: rows(e[1]), z: rows(e[2]), pos: cam.pos + rows(t) };
        }
    }
}

/// The DrivingRumble scale the player update computes each frame (0x516460..0x516564), when player +0x51 is set
/// (options +0x288 = 1 or 3; the options reset sets 1): u = clamp01(speed / (Trans High mph · 0.44704)); with the
/// car's rumble values (scale, low, high) from its pack, k = 0 below `low`, else clamp01((u − low) / (high − low))²
/// · scale (high − low ≤ 0 counts as 0.01); 0 while the airtime (car vt+0x38) exceeds 0.1.
pub fn driving_rumble_scale(speed: f32, high_mph: f32, rumble: [f32; 3], airtime: f32) -> f32 {
    let [scale, low, high] = rumble;
    let u = (speed / (high_mph * 0.44704)).clamp(0.0, 1.0);
    let mut k = 0.0;
    if low < u {
        let mut span = high - low;
        if span <= 0.0 {
            span = 0.01;
        }
        k = ((u - low).clamp(0.0, 1.0) / span).min(1.0);
        k = k * k * scale;
    }
    if 0.1 < airtime {
        k = 0.0;
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driving_rumble_ramps_in_over_the_top_speed_band() {
        let r = [1.0, 0.8, 0.9];
        let top = 100.0 * 0.44704;
        assert_eq!(driving_rumble_scale(0.79 * top, 100.0, r, 0.0), 0.0);
        assert!((driving_rumble_scale(0.85 * top, 100.0, r, 0.0) - 0.25).abs() < 1e-4);
        assert_eq!(driving_rumble_scale(top, 100.0, r, 0.0), 1.0);
        assert_eq!(driving_rumble_scale(top, 100.0, r, 0.2), 0.0);
    }

    #[test]
    fn a_zero_effect_leaves_the_camera_alone_and_rotation_stays_orthonormal() {
        let t = Tune::parse("camFX {
  DrivingRumble {
    CarRotAmp 0.05 0.05 0.05
    CarRotRandom 0.05 0.05 0.05
    RotRandom 0.01 0.01 0.01
    TranAmp 0 0 0
    Magnitude 0.05
  }
}
");
        let mut fx = CamFx::from_tune(&t);
        let mut cam = Frame { x: Vec3::X, y: Vec3::Y, z: Vec3::Z, pos: Vec3::new(0.0, 2.0, 5.0) };
        let mut rand = GameRand::new(1);
        fx.apply(&mut cam, Vec3::ZERO, &mut rand);
        assert_eq!(cam.pos, Vec3::new(0.0, 2.0, 5.0));
        fx.blocks[DRIVING_RUMBLE].set_continuous(1.0);
        for _ in 0..30 {
            fx.apply(&mut cam, Vec3::ZERO, &mut rand);
        }
        assert!((cam.x.length() - 1.0).abs() < 1e-3 && cam.x.dot(cam.y).abs() < 1e-3 && cam.y.dot(cam.z).abs() < 1e-3);
        // The driving rumble is small: well under a degree and a centimetre.
        assert!(cam.z.angle_between(Vec3::Z) < 0.05, "{:?}", cam.z);
        assert!((cam.pos.length() - Vec3::new(0.0, 2.0, 5.0).length()).abs() < 0.05);
    }
}

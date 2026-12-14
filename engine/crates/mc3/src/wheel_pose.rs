//! The car's wheel bones (R-19; docs/formats/car-definition.md "Wheel bones"). Each frame the car update
//! FUN_002FC880 runs FUN_002F8580, which writes, for every wheel record of the model (M+0x3824 the left wheels
//! `whl_l0` / `whl_l1`, M+0x3844 the right ones), the axle bone's local matrix from the car simulation's wheel frame
//! (wheel +0x10..+0x3C, [`crate::carsim::wheel::Wheel::frame`]) and the wheel bone's from the spin angle +0x13C. The
//! parts draw FUN_00304278 then draws the tyre and the rim with the wheel bone and the brake caliper with the axle
//! bone. All matrices here are in car space (the game multiplies the world wheel frame by the inverse of the car's
//! matrix +0xA0, FUN_00240B20 / FUN_0023E2B8, and the skeleton's `vroot` / `wheels` parents are at the origin).

use glam::{Mat3, Mat4, Vec3};

/// The game's degrees-to-radians constant in FUN_002F8580 (0.01745, not π/180).
const DEG: f32 = 0.01745;

/// What FUN_002F8580 reads of the car besides the wheels, per axle (0 front, 1 rear).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// The body geometry (render object +0x314, pack root +0xA4): +0x0C / +0x10 the wheel-arch tops.
    pub arch_top: [f32; 2],
    /// +0x1C / +0x20: the wheel-arch half widths ([`tyre_offset`]).
    pub arch_half: [f32; 2],
    /// +0x2C: the front wheels' z row leans back to the body's z row by this fraction.
    pub lean_back: f32,
    /// The carcfg cambers in degrees (vehicle +0x12EC / +0x12F0).
    pub camber_deg: [f32; 2],
    /// The tyre widths (vehicle +0x12D4 / +0x12CC).
    pub width: [f32; 2],
    /// The rear carcfg camber applies only when the rear wheel tune's CamberLimit (car tune +0x58 → +0x28) is not −1.
    pub rear_camber: bool,
    /// The axle bone's row scales: (2 · width, diameter, diameter) (render object +0x1E4.. front / +0x1F0.. rear,
    /// FUN_002F8580's head from vehicle +0x12D4 / +0x12D8 and +0x12CC / +0x12D0).
    pub scale: [Vec3; 2],
}

impl Default for Params {
    fn default() -> Params {
        Params { arch_top: [0.0; 2], arch_half: [0.0; 2], lean_back: 0.0, camber_deg: [0.0; 2], width: [0.0; 2], rear_camber: false, scale: [Vec3::ONE; 2] }
    }
}

/// One wheel as FUN_002F8580 reads it.
#[derive(Clone, Copy, Debug)]
pub struct WheelIn {
    /// The wheel frame +0x10 in car space (rows 0..2 as the columns, +0x34 the position).
    pub frame: (Mat3, Vec3),
    pub front: bool,
    /// On the model's left list (M+0x3824: `whl_l*`, mount x < 0).
    pub left: bool,
    /// FUN_00268418(wheel): the clamped travel less the suspension offset.
    pub height: f32,
    /// +0x10C.
    pub radius: f32,
    /// +0x164 ([`crate::carsim::wheel::Wheel::camber`]).
    pub camber: f32,
    /// +0x13C, the spin angle.
    pub angle: f32,
}

/// FUN_00301398(width, model, front), the car setup's tyre offset (vehicle +0x12DC front / +0x12E0 rear, 0x2C6884 /
/// 0x2C68A4; the carcfg's TireOffset value it is also handed in $f13 is never read): with h the arch half width,
/// h − width / 2 when h ≠ 0 and h < width / 2, else 0. The setup writes it only when the vehicle has a model (+0x1804),
/// else the reset's 0 (0x2C5A0C) stays.
pub fn tyre_offset(arch_half: f32, width: f32) -> f32 {
    let half = width * 0.5;
    if arch_half != 0.0 && arch_half < half { arch_half - half } else { 0.0 }
}

/// The two bones of one wheel, in car space, with the tyre scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub axle: Mat4,
    pub wheel: Mat4,
}

/// FUN_002F8580 for one wheel on a car (the model's +0xE4 byte clear; a bike's is set, V-09):
/// - the frame's z row, for a front wheel, lerped towards the body's z row by `lean_back` (0x2F8650..);
/// - the rows scaled by (2 · width, diameter, diameter);
/// - with a positive arch top f, d = f − height − radius, and when d < 0 the position moves d along the frame's row 1;
/// - the position moved inward by the tyre offset along the normalised row 0 (left −, right +);
/// - turned about its own z (FUN_0023F3F0) by the camber: the carcfg's degrees × 0.01745 + +0x164, negated on the
///   right;
/// - the wheel bone: the identity turned about x by the spin angle +0x13C (FUN_0023F0C0), and on the right also about
///   y by π (FUN_0023F2D0(π)).
pub fn pose(w: &WheelIn, p: &Params) -> Pose {
    let a = if w.front { 0 } else { 1 };
    let (m, mut pos) = w.frame;
    let (x, y, mut z) = (m.x_axis, m.y_axis, m.z_axis);
    if w.front && 0.0 < p.lean_back {
        z += (Vec3::Z - z) * p.lean_back;
    }
    let f = p.arch_top[a];
    if 0.0 < f {
        let d = f - w.height - w.radius;
        if d < 0.0 {
            pos += y * d;
        }
    }
    let o = tyre_offset(p.arch_half[a], p.width[a]);
    let xn = x.normalize_or_zero();
    pos += if w.left { -xn * o } else { xn * o };
    let base = if w.front { p.camber_deg[0] * DEG } else if p.rear_camber { p.camber_deg[1] * DEG } else { 0.0 };
    let c = base + w.camber;
    let s = p.scale[a];
    let axle = Mat4::from_cols((x * s.x).extend(0.0), (y * s.y).extend(0.0), (z * s.z).extend(0.0), pos.extend(1.0))
        * Mat4::from_rotation_z(if w.left { c } else { -c });
    Pose { axle, wheel: axle * wheel_local(w.angle, w.left) }
}

/// The wheel bone's local matrix: Rx(angle), then Ry(π) on the right.
pub fn wheel_local(angle: f32, left: bool) -> Mat4 {
    let spin = Mat4::from_rotation_x(angle);
    if left { spin } else { spin * Mat4::from_rotation_y(std::f32::consts::PI) }
}

/// The pose the export places the wheel parts in: at the mount, unturned, unspun, with the tyre scale.
pub fn rest(mount: Vec3, front: bool, left: bool, p: &Params) -> Pose {
    let s = p.scale[if front { 0 } else { 1 }];
    let axle = Mat4::from_translation(mount) * Mat4::from_scale(s);
    Pose { axle, wheel: axle * wheel_local(0.0, left) }
}

/// The brake caliper's matrix (the parts draw's copy of the axle bone, FUN_00304278 0x3046xx: rows 1 and 2
/// normalised; GU-133 for its row 0 and its rim-size scale, which the export bakes): the unscaled frame turned by the
/// camber.
pub fn brake(w: &WheelIn, p: &Params) -> Mat4 {
    let full = pose(w, &Params { scale: [Vec3::ONE; 2], ..*p });
    let (x, y, z) = (full.axle.x_axis.truncate(), full.axle.y_axis.truncate(), full.axle.z_axis.truncate());
    Mat4::from_cols(x.extend(0.0), y.normalize_or_zero().extend(0.0), z.normalize_or_zero().extend(0.0), full.axle.w_axis)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wheel(front: bool, left: bool) -> WheelIn {
        WheelIn { frame: (Mat3::IDENTITY, Vec3::new(if left { -0.77 } else { 0.77 }, 0.32, -1.3)), front, left, height: 0.0, radius: 0.3, camber: 0.0, angle: 0.0 }
    }

    #[test]
    fn tyre_offset_follows_fun_00301398() {
        assert_eq!(tyre_offset(0.0, 0.3), 0.0);
        assert_eq!(tyre_offset(0.13, 0.245), 0.0);
        assert!((tyre_offset(0.11, 0.275) - (0.11 - 0.1375)).abs() < 1e-6);
    }

    #[test]
    fn rest_frame_is_the_export_placement() {
        let p = Params { scale: [Vec3::new(0.49, 0.68, 0.68), Vec3::ONE], ..Default::default() };
        for left in [true, false] {
            let w = wheel(true, left);
            let got = pose(&w, &p);
            let want = rest(w.frame.1, true, left, &p);
            assert!(got.wheel.abs_diff_eq(want.wheel, 1e-6));
        }
    }

    #[test]
    fn negative_camber_leans_both_tops_inward() {
        let p = Params { camber_deg: [-2.5, -1.0], rear_camber: true, ..Default::default() };
        for left in [true, false] {
            let up = pose(&wheel(true, left), &p).axle.y_axis.truncate();
            let inward = if left { 1.0 } else { -1.0 };
            assert!(up.x * inward > 0.0, "left {left}: {up}");
            assert!((up.x.abs() - (2.5 * DEG).sin()).abs() < 1e-6);
        }
        // The rear carcfg camber needs a rear CamberLimit other than −1; +0x164 still applies.
        let p = Params { camber_deg: [0.0, -5.0], rear_camber: false, ..Default::default() };
        let mut w = wheel(false, true);
        assert_eq!(pose(&w, &p).axle.y_axis.truncate(), Vec3::Y);
        w.camber = 0.1;
        assert!((pose(&w, &p).axle.y_axis.x + 0.1f32.sin()).abs() < 1e-6);
    }

    #[test]
    fn arch_top_pushes_a_raised_wheel_down() {
        let p = Params { arch_top: [0.41, 0.48], ..Default::default() };
        let mut w = wheel(true, true);
        w.height = 0.2;
        // d = 0.41 − 0.2 − 0.3 = −0.09 along row 1.
        assert!((pose(&w, &p).axle.w_axis.y - (0.32 - 0.09)).abs() < 1e-6);
        w.height = 0.05;
        assert!((pose(&w, &p).axle.w_axis.y - 0.32).abs() < 1e-6);
    }

    #[test]
    fn tyre_offset_moves_both_sides_inward() {
        let p = Params { arch_half: [0.11, 0.11], width: [0.275, 0.275], ..Default::default() };
        let l = pose(&wheel(true, true), &p).axle.w_axis.x;
        let r = pose(&wheel(true, false), &p).axle.w_axis.x;
        assert!((l - (-0.77 + 0.0275)).abs() < 1e-6);
        assert!((r - (0.77 - 0.0275)).abs() < 1e-6);
    }

    #[test]
    fn front_z_row_leans_back_and_spin_turns_about_x() {
        let p = Params { lean_back: 0.2, ..Default::default() };
        let mut w = wheel(true, true);
        w.frame.0 = Mat3::from_rotation_y(0.5);
        let z = pose(&w, &p).axle.z_axis.truncate();
        let want = Mat3::from_rotation_y(0.5).z_axis * 0.8 + Vec3::Z * 0.2;
        assert!(z.abs_diff_eq(want, 1e-6));
        // The rear is not leaned.
        w.front = false;
        assert!(pose(&w, &p).axle.z_axis.truncate().abs_diff_eq(Mat3::from_rotation_y(0.5).z_axis, 1e-6));
        // The wheel bone spins about the axle's x and the right side is turned by π.
        let mut w = wheel(false, false);
        w.angle = 0.3;
        let m = pose(&w, &Params::default()).wheel;
        assert!(m.x_axis.truncate().abs_diff_eq(-Vec3::X, 1e-6));
        assert!(m.y_axis.truncate().abs_diff_eq(Vec3::new(0.0, 0.3f32.cos(), 0.3f32.sin()), 1e-6));
    }

    #[test]
    fn camber_is_turned_before_the_tyre_scale() {
        // FUN_0023F3F0 mixes the already scaled rows: the axle is R · S · Rz, not R · Rz · S.
        let s = Vec3::new(0.5, 0.7, 0.7);
        let p = Params { camber_deg: [10.0, 0.0], scale: [s, s], ..Default::default() };
        let m = pose(&wheel(true, true), &p).axle;
        let want = Mat4::from_translation(Vec3::new(-0.77, 0.32, -1.3)) * Mat4::from_scale(s) * Mat4::from_rotation_z(10.0 * DEG);
        assert!(m.abs_diff_eq(want, 1e-6));
    }
}

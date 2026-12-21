//! The frame's Z buffer (GU-181, vu1.md "The frame's Z buffer").
//!
//! The game's main frame tests depth in a 16-bit Z buffer: FUN_00527C38(512, 448, 0x20, 0x10, 0) asks for a 32-bit
//! draw buffer with 16 Z bits, and the frame binding FUN_0052A8A8(0, 0, ..) builds ZBUF (DAT_006F4888) with ZBP
//! DAT_0070E5EC and PSM 0x3A (PSMZ16S; 0x32 PSMZ16 only beside a 16-bit draw buffer). Every PCSX2 save read so far
//! holds ZBUF = 0x3A0000B0 (ZBP 0xB0, PSMZ16S, ZMSK clear) in EE memory, and the GS memory at block 0xB0 × 32 decodes
//! coherently only with the PSMZ16S block layout. The Z of an engine depth (0 at the near plane, 1 at the far plane)
//! is ⌊65535 · (1 − depth)⌋: DAT_0070E5C0 = 65535 for 16 bits, the viewport FUN_00530F30 scales NDC z by ∓65535 / 2
//! with offset DAT_00715C90 = 0, and `ftoi4` truncates. The flush FUN_002AD1D8 always sets ZTE (TEST bit 16) and
//! ZTST = state 0x78 (1 ALWAYS, 2 GEQUAL), so every depth-tested draw keeps the nearer or equal Z, and two surfaces in
//! one Z step tie.
//!
//! The port stores depth in `Depth16Unorm` (round(65535 · depth)) and draws every main-view matrix through
//! [`frame_depth`], which moves clip z back by half a step: the stored value is then ⌊65535 · depth⌋ = 65534 − Z, so
//! LessEqual on the stored values is GEQUAL on Z, ties included. The step goes towards the near plane (about
//! 4e-6 m in front of it is lost), not the far plane, where half a step is tens of metres with the game's near / far.

use glam::Mat4;

/// The frame's depth format (PSMZ16S on the PS2).
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;

/// The largest Z of the 16-bit buffer (DAT_0070E5C0 = 65535, FUN_00527C38 for 16 Z bits).
pub const Z_MAX: f64 = 65535.0;

/// Half a 16-bit Z step in depth.
pub const HALF_STEP: f32 = 0.5 / 65535.0;

/// The GS Z (⌊65535 · (1 − depth)⌋, clamped to the 16-bit buffer) of an engine depth: larger is nearer.
pub fn gs_z(depth: f64) -> u32 {
    (Z_MAX * (1.0 - depth)).clamp(0.0, Z_MAX).floor() as u32
}

/// What `Depth16Unorm` stores for a fragment depth (round to nearest).
pub fn unorm16(depth: f32) -> u32 {
    (depth.clamp(0.0, 1.0) as f64 * 65535.0).round() as u32
}

/// `p` with half a Z step taken from its depth (clip z −= [`HALF_STEP`] · clip w), for every matrix that draws into
/// the frame's depth: round(65535 · depth − ½) = ⌊65535 · depth⌋ = 65534 − the GS Z.
pub fn frame_depth(p: Mat4) -> Mat4 {
    let mut cols = p.to_cols_array_2d();
    for c in &mut cols {
        c[2] -= HALF_STEP * c[3];
    }
    Mat4::from_cols_array_2d(&cols)
}

/// The GS Z of a stored frame depth value (65534 − stored; the clear, 65535, and the last step are Z 0).
pub fn stored_z(stored: u32) -> u32 {
    65534u32.saturating_sub(stored)
}

/// The stored value of a fragment drawn at engine depth `depth` through [`frame_depth`].
pub fn stored(depth: f32) -> u32 {
    unorm16(depth - HALF_STEP)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;

    /// The chase camera's projection (FUN_005311F0 as the port builds it, 0..1 depth) with near / far 0.5 / 600.
    fn proj(near: f32, far: f32) -> Mat4 {
        Mat4::perspective_rh(1.0, 512.0 / 448.0, near, far)
    }

    fn depth(near: f64, far: f64, d: f64) -> f64 {
        far * (d - near) / (d * (far - near))
    }

    #[test]
    fn the_stored_depth_compares_as_the_ps2s_16_bit_z() {
        for (near, far) in [(0.5f32, 600.0f32), (1.0, 1600.0), (0.1, 600.0)] {
            let q = frame_depth(proj(near, far));
            let mut checked = 0;
            for i in 0..20000 {
                let d = near as f64 * 1.01 + i as f64 * (far as f64 - near as f64 * 1.01) / 20000.0;
                let x = Z_MAX * depth(near as f64, far as f64, d);
                // Skip the few whose 65535 · depth lies within f32 rounding of a step boundary.
                if (x - x.round()).abs() < 0.05 {
                    continue;
                }
                let c = q * Vec4::new(0.0, 0.0, -d as f32, 1.0);
                let s = unorm16(c.z / c.w);
                assert_eq!(stored_z(s), gs_z(depth(near as f64, far as f64, d)), "{near} {far} {d}");
                assert_eq!(s, stored(depth(near as f64, far as f64, d) as f32), "{d}");
                checked += 1;
            }
            assert!(checked > 15000, "{checked}");
        }
    }

    #[test]
    fn surfaces_in_one_z_step_tie_and_the_far_plane_is_kept() {
        let (near, far) = (0.5, 600.0);
        let q = frame_depth(proj(near, far));
        let s = |d: f32| {
            let c = q * Vec4::new(0.0, 0.0, -d, 1.0);
            unorm16(c.z / c.w)
        };
        // At 100 m one Z step is about 0.3 m (d² / (65535 · near)): 100.1 m and 100.3 m share Z 272, so the later draw
        // passes LessEqual (GEQUAL) over the earlier one, as on the PS2.
        assert_eq!(gs_z(depth(0.5, 600.0, 100.1)), 272);
        assert_eq!(gs_z(depth(0.5, 600.0, 100.3)), 272);
        assert_eq!(s(100.1), s(100.3));
        assert!(s(99.0) < s(100.1));
        // Near the far plane Z is 0, as the clear: drawn (not clipped) and tied with it.
        let c = q * Vec4::new(0.0, 0.0, -(far - 0.01), 1.0);
        assert!(0.0 <= c.z && c.z <= c.w);
        assert_eq!(stored_z(s(far - 0.01)), 0);
        assert_eq!(stored_z(unorm16(1.0)), 0);
        // Just beyond the near plane (depth 1e-5, more than the half step taken off): kept, Z 65534.
        let c = q * Vec4::new(0.0, 0.0, -near * 1.00001, 1.0);
        assert!(0.0 <= c.z);
        assert_eq!(stored_z(unorm16(c.z / c.w)), 65534);
    }

    #[test]
    fn the_z_follows_the_viewport_scale() {
        // DAT_0070E5C0 = 65535 (0x477FFF00 for 16 Z bits), the viewport's +0x78 / +0x88 = ∓65535 / 2: NDC z −1 → Z
        // 65535, +1 → 0, the engine depth (ndc + 1) / 2.
        assert_eq!(f32::from_bits(0x477FFF00) as f64, Z_MAX);
        for ndc in [-1.0f64, -0.5, 0.0, 0.25, 0.999, 1.0] {
            let z = (-(Z_MAX / 2.0) * ndc + Z_MAX / 2.0).floor() as u32;
            assert_eq!(z, gs_z((ndc + 1.0) / 2.0), "{ndc}");
        }
    }
}

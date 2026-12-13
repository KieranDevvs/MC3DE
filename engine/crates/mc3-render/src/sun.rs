//! The sun (FUN_0024FFB0, glow.md "Sun", R-15): drawn by the view draw FUN_005116C0 at 0x511D48 only while the
//! session's local player count is 1, after the frame-buffer glow, the glow lists and the sparks and before the race's
//! vt+0xA8 draw (the pickups). With |`m_sunColor1`.rgb| > 0.05 and `m_sunColor1`.a > 0.05:
//!
//! 1. the position: (1, 0, 0) turned by `m_sunElevation` about z (FUN_00244F90) and by `m_sunRot` about y
//!    (FUN_00244F20), × (camera +0x140 (far) − 20), + the camera position; the distance factor
//!    f = clamp(|sun − eye| · `sm_distMod` · 0.05, 1, 10⁶) (FUN_0024F198);
//! 2. the occlusion test (FUN_0024E230, colour mask alpha only): a quad of half-size 5 f along the camera's x / y rows,
//!    vertex alpha 0 with ZTST ALWAYS, then the same quad with alpha 0x80 and ZTST GEQUAL, so the frame alpha over it
//!    is 0x80 where the sun is in front of the scene and 0 behind; its corners −x−y and +x+y are projected to the
//!    viewport (0, 0, 512, 448); if either lies outside it, mcGlow +0xA4 (256 × 256) is cleared and the result is
//!    its texels (0, 0) + 2 × 2 (zero); else FUN_0024DEC8 clears +0xA4 (alpha 0), copies the frame (+0x2BC, the draw
//!    buffer: FUN_0052C008 flags 0x0C000004, TBP from FUN_00528C10) from (x0 + 1, y0 + 1)..(x1 − 1, y1 − 1) into
//!    (5, 5)..(69, 69) and halves it `m_numDownSamples` times (`chain`);
//! 3. the disc (half-size `m_sunSize1` · f): alpha only, ZTST ALWAYS, the result's texels as the frame alpha, then
//!    `fx_hlight_glow` × `m_sunColor1` (halved bytes) with `ALPHA_1` 0x58 (Cs·Ad + Cd), still ZTST ALWAYS;
//! 4. the billboard (half-size `m_sunSize2`): `fx_hlight_glow` × `m_sunColor2`, additive (FUN_0052ECB8(2): Cs·As + Cd),
//!    ZTST GEQUAL, no z write, no fog (FUN_0052EE00(0) at the start).
//!
//! The textures +0xA4 and +0x2BC are bilinear (FUN_0052C758 ORs 0x60000 into +0x8C: TEX1 0x120) and clamped. GS
//! sprites sample at the pixel's integer coordinate, bilinear around (u − ½, v − ½) (`fbglow`).

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};

/// mcGlow +0xA4: the occlusion work texture (FUN_0052C008(256, 256, 0x80000004) in the constructor at 0x24D6A4).
pub const WORK_SIZE: u32 = 256;
/// The work texture's height as FUN_0024DEC8 compares it (+0x8A).
const WORK_HEIGHT: i32 = WORK_SIZE as i32;
/// The PS2 viewport of a one-view frame (camera DAT_0070E50C +0x16C..+0x178).
pub const VIEWPORT: [f32; 4] = [0.0, 0.0, 512.0, 448.0];
/// The frame copy and the down-sampling sprites a chain can hold: the copy and five halvings (64 → 2).
pub const MAX_PASSES: usize = 8;

/// The `mcGlow` fields (`tune/effects/<variant>.mcglow`) the sun reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// `m_sunColor1` (+0x70): the disc's colour.
    pub color1: [f32; 4],
    /// `m_sunColor2` (+0x80): the billboard's colour (and the road reflection's).
    pub color2: [f32; 4],
    /// `m_sunSize1` (+0x90), `m_sunSize2` (+0x94).
    pub size1: f32,
    pub size2: f32,
    /// `m_sunElevation` (+0x9C), `m_sunRot` (+0x98), radians.
    pub elevation: f32,
    pub rot: f32,
    /// `m_numDownSamples` (+0xA0).
    pub num_down_samples: i32,
    /// `sm_distMod` (+0x2B8).
    pub dist_mod: f32,
}

impl Params {
    /// FUN_0024FFB0's test: the sun is drawn when |`m_sunColor1`.rgb| > 0.05 and `m_sunColor1`.a > 0.05.
    pub fn drawn(&self) -> bool {
        let [r, g, b, a] = self.color1;
        (r * r + g * g + b * b).sqrt() > 0.05 && a > 0.05
    }
}

/// The sun's direction: (1, 0, 0) turned about z by the elevation (FUN_00244F90: x' = x c − y s, y' = x s + y c),
/// then about y by the rotation (FUN_00244F20: x' = x c + z s, z' = z c − x s).
pub fn direction(elevation: f32, rot: f32) -> Vec3 {
    let (se, ce) = elevation.sin_cos();
    let (sr, cr) = rot.sin_cos();
    Vec3::new(ce * cr, se, -ce * sr)
}

/// FUN_0024F198's distance factor: d · `sm_distMod` · 0.05, at most 10⁶ and at least 1.
pub fn distance_factor(d: f32, dist_mod: f32) -> f32 {
    (d * dist_mod * 0.05).min(1e6).max(1.0)
}

/// A colour as FUN_0024FFB0 / FUN_0024F198 pack it, in the PS2 scale (1.0 = 0x80): bytes (int)(c · 255) & 0xFF, the
/// RGB halved ((packed & 0xFEFEFE) >> 1) and the alpha (a + 1) >> 1.
pub fn gs_color(c: [f32; 4]) -> [f32; 4] {
    let byte = |c: f32| ((c * 255.0) as i32 & 0xFF) as u32;
    [(byte(c[0]) >> 1) as f32 / 128.0, (byte(c[1]) >> 1) as f32 / 128.0, (byte(c[2]) >> 1) as f32 / 128.0, ((byte(c[3]) + 1) >> 1) as f32 / 128.0]
}

/// A point in the PS2 viewport's pixels: FUN_0024E230's projection by 0x700006D0 (the view-projection), x = (ndc.x / 2
/// + ½) · W + X, y = (1 − (ndc.y / 2 + ½)) · H + Y.
pub fn project(view_proj: Mat4, p: Vec3) -> Vec2 {
    let c = view_proj * p.extend(1.0);
    let [x, y, w, h] = VIEWPORT;
    Vec2::new((c.x / c.w * 0.5 + 0.5) * w + x, (1.0 - (c.y / c.w * 0.5 + 0.5)) * h + y)
}

/// FUN_0024E230's on-screen test: the occlusion quad's corners centre − x − y and centre + x + y (x, y: the scaled
/// camera rows) projected, each inside [X, X + W] × [Y, Y + H]; then their coordinates truncated (cvt.w.s), the
/// arguments of FUN_0024DEC8. None: off screen.
pub fn occlusion_rect(view_proj: Mat4, centre: Vec3, x: Vec3, y: Vec3) -> Option<[i32; 4]> {
    let a = project(view_proj, centre - x - y);
    let b = project(view_proj, centre + x + y);
    let [vx, vy, vw, vh] = VIEWPORT;
    let inside = |p: Vec2| p.is_finite() && vx <= p.x && p.x <= vx + vw && vy <= p.y && p.y <= vy + vh;
    (inside(a) && inside(b)).then(|| [a.x as i32, a.y as i32, b.x as i32, b.y as i32])
}

/// One sprite of the chain: the destination rectangle (x0, y0, x1, y1) in the work texture and the source rectangle
/// (u0, v0, u1, v1) in texels (the frame for the first, the work texture for the rest).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sprite {
    pub dest: [i32; 4],
    pub src: [i32; 4],
}

/// FUN_0024DEC8 with FUN_0024E230's rectangle `r` (x0, y0, x1, y1): the frame from (x0 + 1, y0 + 1)..(x1 − 1, y1 − 1)
/// into (5, 5)..(69, 69), then while fewer than `n` halvings are done and the next size is at least 2, the last level
/// halved into the next slot below it (5 apart, a new column 69 to the right when it would pass the texture's
/// height). Returns the sprites and the result rectangle (x + 1, y + 1, size − 1, size − 1) of the last level.
pub fn chain(r: [i32; 4], n: i32) -> (Vec<Sprite>, [i32; 4]) {
    let mut sprites = vec![Sprite { dest: [5, 5, 69, 69], src: [r[0] + 1, r[1] + 1, r[2] - 1, r[3] - 1] }];
    // s7 / s2: the destination; s5 / sp+44: the source; s3: the source size; s1: the destination size.
    let (mut dx, mut dy, mut sx, mut sy, mut ss, mut ds) = (5, 74, 5, 5, 64, 32);
    let mut k = 0;
    if 2 <= ds && 0 < n {
        loop {
            sprites.push(Sprite { dest: [dx, dy, dx + ds, dy + ds], src: [sx, sy, sx + ss, sy + ss] });
            sy = dy;
            ss = ds;
            dy += ds + 5;
            sx = dx;
            if WORK_HEIGHT < dy + ss {
                dx = sx + 69;
                dy = 5;
            }
            ds = ss / 2;
            k += 1;
            if ds < 2 || n <= k {
                break;
            }
        }
    }
    (sprites, [sx + 1, sy + 1, ss - 1, ss - 1])
}

/// The off-screen branch's result: +0xA4's texels (0, 0) + 2 × 2 after its clear.
pub const OFF_SCREEN: [i32; 4] = [0, 0, 2, 2];

/// What the renderer draws for the sun this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunDraw {
    /// Corners (−x−y, −x+y, +x−y, +x+y) of the occlusion quad, the disc and the billboard.
    pub quads: [[Vec3; 4]; 3],
    /// The chain's sprites (none off screen).
    pub sprites: [Sprite; MAX_PASSES],
    pub sprite_count: usize,
    /// The result rectangle (x, y, w, h) in the work texture's texels, the disc's UVs.
    pub result: [i32; 4],
    /// The disc's and the billboard's vertex colours (`gs_color`).
    pub color1: [f32; 4],
    pub color2: [f32; 4],
}

fn quad(c: Vec3, x: Vec3, y: Vec3) -> [Vec3; 4] {
    [c - x - y, c - x + y, c + x - y, c + x + y]
}

/// A right-handed 0..1-depth perspective's far plane (`perspective_rh`: z.z = f / (n − f), w.z = n f / (n − f)).
pub fn far_plane(proj: Mat4) -> f32 {
    proj.w_axis.z / (1.0 + proj.z_axis.z)
}

/// The sun's position: the camera position + `direction` × (far − 20).
pub fn position(p: &Params, eye: Vec3, far: f32) -> Vec3 {
    eye + direction(p.elevation, p.rot) * (far - 20.0)
}

impl SunDraw {
    /// The sun for a camera at `eye` with rows `right` / `up` (x / y), its view-projection and far plane (camera
    /// +0x140). None when FUN_0024FFB0 draws nothing.
    pub fn new(p: &Params, view_proj: Mat4, eye: Vec3, right: Vec3, up: Vec3, far: f32) -> Option<SunDraw> {
        if !p.drawn() {
            return None;
        }
        let centre = position(p, eye, far);
        // FUN_0024F198: the distance to mcGlow +0xD4 (the eye FUN_00255C08 copies from the camera).
        let f = distance_factor((centre - eye).length(), p.dist_mod);
        let (ox, oy) = (right * 5.0 * f, up * 5.0 * f);
        let (list, result) = match occlusion_rect(view_proj, centre, ox, oy) {
            Some(r) => chain(r, p.num_down_samples),
            None => (Vec::new(), OFF_SCREEN),
        };
        let mut sprites = [Sprite::default(); MAX_PASSES];
        let sprite_count = list.len().min(MAX_PASSES);
        sprites[..sprite_count].copy_from_slice(&list[..sprite_count]);
        let d = p.size1 * f;
        Some(SunDraw {
            quads: [quad(centre, ox, oy), quad(centre, right * d, up * d), quad(centre, right * p.size2, up * p.size2)],
            sprites,
            sprite_count,
            result,
            color1: gs_color(p.color1),
            color2: gs_color(p.color2),
        })
    }
}

/// The uniform sun.wgsl reads.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct SunUniform {
    pub view_proj: [f32; 16],
    /// The scene target's size.
    pub scene: [f32; 4],
    /// The three quads' corners.
    pub corners: [[f32; 4]; 12],
    /// The disc's UV rectangle (u0, v0, u1, v1) in texels.
    pub disc_uv: [f32; 4],
    pub color1: [f32; 4],
    pub color2: [f32; 4],
    /// Per sprite: the destination, then the source rectangle.
    pub sprites: [[f32; 4]; 2 * MAX_PASSES],
}

impl SunUniform {
    pub fn new(s: &SunDraw, view_proj: Mat4, scene: (u32, u32)) -> SunUniform {
        let mut corners = [[0.0; 4]; 12];
        for (k, c) in s.quads.iter().flatten().enumerate() {
            corners[k] = c.extend(1.0).to_array();
        }
        let mut sprites = [[0.0; 4]; 2 * MAX_PASSES];
        for (k, sp) in s.sprites[..s.sprite_count].iter().enumerate() {
            sprites[2 * k] = sp.dest.map(|v| v as f32);
            sprites[2 * k + 1] = sp.src.map(|v| v as f32);
        }
        let [x, y, w, h] = s.result.map(|v| v as f32);
        SunUniform {
            view_proj: view_proj.to_cols_array(),
            scene: [scene.0 as f32, scene.1 as f32, 0.0, 0.0],
            corners,
            disc_uv: [x, y, x + w, y + h],
            color1: s.color1,
            color2: s.color2,
            sprites,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detroit_midnight_clear() -> Params {
        // tune/effects/detroit_midnight_clear.mcglow.
        Params {
            color1: [0.160143, 0.148425, 0.144531, 0.058581],
            color2: [1.0, 1.0, 1.0, 0.46875],
            size1: 52.0,
            size2: 110.0,
            elevation: 0.308975,
            rot: 5.558937,
            num_down_samples: 4,
            dist_mod: 0.399997,
        }
    }

    #[test]
    fn drawn_needs_colour_and_alpha_above_a_twentieth() {
        assert!(detroit_midnight_clear().drawn());
        // The midnight cloudy / rainy files: colour 0.
        assert!(!Params { color1: [0.0; 4], ..detroit_midnight_clear() }.drawn());
        // sd_midnight_clear: colour set, alpha 0.
        assert!(!Params { color1: [0.175764, 0.148421, 0.16158, 0.0], ..detroit_midnight_clear() }.drawn());
        assert!(!Params { color1: [0.02, 0.02, 0.02, 1.0], ..detroit_midnight_clear() }.drawn(), "|rgb| 0.035");
    }

    #[test]
    fn direction_turns_x_up_by_the_elevation_then_about_y() {
        let d = direction(0.0, 0.0);
        assert!((d - Vec3::X).length() < 1e-6);
        // Elevation π/2: straight up whatever the rotation.
        assert!((direction(std::f32::consts::FRAC_PI_2, 1.0) - Vec3::Y).length() < 1e-6);
        // Rotation π/2 about y: x' = x cos + z sin = 0, z' = z cos − x sin = −1.
        assert!((direction(0.0, std::f32::consts::FRAC_PI_2) - Vec3::NEG_Z).length() < 1e-6);
        let p = detroit_midnight_clear();
        let d = direction(p.elevation, p.rot);
        assert!((d.length() - 1.0).abs() < 1e-6);
        assert!((d.y - 0.308975f32.sin()).abs() < 1e-6);
    }

    #[test]
    fn far_plane_from_the_projection() {
        assert!((far_plane(Mat4::perspective_rh(1.0, 1.2, 0.5, 600.0)) - 600.0).abs() < 0.5, "f32 keeps about 0.1 m of it");
    }

    #[test]
    fn distance_factor_clamps() {
        // 580 m with sm_distMod 0.4: 11.6.
        assert!((distance_factor(580.0, 0.4) - 11.6).abs() < 1e-4);
        assert_eq!(distance_factor(10.0, 0.4), 1.0);
        assert_eq!(distance_factor(1e9, 1.0), 1e6);
    }

    #[test]
    fn colours_are_halved_bytes() {
        // (0.160143, …) · 255 = 40.8 → 40 → 20; alpha 0.058581 · 255 = 14.9 → 14 → (14 + 1) >> 1 = 7.
        let c = gs_color([0.160143, 0.148425, 0.144531, 0.058581]);
        assert_eq!(c.map(|v| v * 128.0), [20.0, 18.0, 18.0, 7.0]);
        // White, alpha 1: 255 → 127, alpha (255 + 1) >> 1 = 128.
        assert_eq!(gs_color([1.0; 4]).map(|v| v * 128.0), [127.0, 127.0, 127.0, 128.0]);
    }

    #[test]
    fn chain_halves_into_a_column() {
        // m_numDownSamples 4 (every shipped file): 64 → 32 → 16 → 8 → 4 at y = 74, 111, 132, 145.
        let (s, r) = chain([100, 200, 140, 160], 4);
        assert_eq!(s.len(), 5);
        assert_eq!(s[0], Sprite { dest: [5, 5, 69, 69], src: [101, 201, 139, 159] });
        assert_eq!(s[1], Sprite { dest: [5, 74, 37, 106], src: [5, 5, 69, 69] });
        assert_eq!(s[2], Sprite { dest: [5, 111, 21, 127], src: [5, 74, 37, 106] });
        assert_eq!(s[3], Sprite { dest: [5, 132, 13, 140], src: [5, 111, 21, 127] });
        assert_eq!(s[4], Sprite { dest: [5, 145, 9, 149], src: [5, 132, 13, 140] });
        assert_eq!(r, [6, 146, 3, 3]);
        // No halving: the copy's own level.
        assert_eq!(chain([0, 0, 10, 10], 0).1, [6, 6, 63, 63]);
        // Many: stops once the next size would be below 2 (the 2 × 2 level is the last).
        let (s, r) = chain([0, 0, 10, 10], 99);
        assert_eq!(s.len(), 6);
        assert_eq!(s[5].dest, [5, 154, 7, 156]);
        assert_eq!(r, [6, 155, 1, 1]);
    }

    #[test]
    fn occlusion_rect_is_none_off_screen() {
        let proj = Mat4::perspective_rh(1.0, 512.0 / 448.0, 0.5, 600.0);
        // Straight ahead (−z): bottom-left then top-right, y down.
        let r = occlusion_rect(proj, Vec3::new(0.0, 0.0, -100.0), Vec3::X * 5.0, Vec3::Y * 5.0).unwrap();
        assert!(r[0] < 256 && 256 < r[2] && r[3] < 224 && 224 < r[1], "{r:?}");
        // Partly off the left edge.
        assert_eq!(occlusion_rect(proj, Vec3::new(-60.0, 0.0, -100.0), Vec3::X * 5.0, Vec3::Y * 5.0), None);
    }

    #[test]
    fn sun_sits_short_of_the_far_plane() {
        let p = detroit_midnight_clear();
        let eye = Vec3::new(10.0, 2.0, 30.0);
        let s = SunDraw::new(&p, Mat4::IDENTITY, eye, Vec3::X, Vec3::Y, 600.0).unwrap();
        let centre = (s.quads[0][0] + s.quads[0][3]) * 0.5;
        assert!(((centre - eye).length() - 580.0).abs() < 1e-2);
        // f = 580 · 0.4 · 0.05 = 11.6: the occlusion quad 5 f, the disc 52 f, the billboard 110 (no f).
        assert!(((s.quads[0][3] - centre).x - 5.0 * 11.6).abs() < 1e-2);
        assert!(((s.quads[1][3] - centre).x - 52.0 * 11.6).abs() < 1e-1);
        assert!(((s.quads[2][3] - centre).y - 110.0).abs() < 1e-3);
        assert_eq!(s.color2.map(|v| v * 128.0), [127.0, 127.0, 127.0, 60.0]);
        assert!(SunDraw::new(&Params { color1: [0.0; 4], ..p }, Mat4::IDENTITY, eye, Vec3::X, Vec3::Y, 600.0).is_none());
    }
}

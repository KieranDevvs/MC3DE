//! The prop lights' glows (glow.md "Prop light glows", R-15). The prop manager's collection FUN_0038C520 →
//! FUN_0038CB68 picks the props to draw for a view and gives each a fade byte (+0x283C); pass 0x200 then sets mcGlow
//! +0xA8 = fade / 256 and calls each lit prop's draw (FUN_0038EC00 → FUN_00396DA8), which emits every light through
//! FUN_00259FA0 → FUN_00252300: a fixed-size glow record with the definition's flare (flag 1, pass 3 `fx_glowstar`),
//! glow (flag 2, pass 1) and cone (flag 8, pass 4) colours.
//!
//! Interim (GU-77): the collection's cell walk is not modelled. The game visits the light-grid cells in a spiral out
//! from the camera's cell, tests each cell's sphere (40 m cells, radius 28.3 m, 56.6 m for the 3 × 3 around the
//! camera) against the frustum, the occluders and the draw distance of the cell list's first prop, and stops at 512
//! props (0x200) per view; here every lit prop is tested on its own sphere only.

use crate::glow::{self, Entry, Far, Record};
use glam::{Mat4, Vec3, Vec4};
use mc3_assets::prop::LitProp;

/// The `parFileIO` sizes FUN_00252300 reads from the city manager: `flare_size` (+0x88, manager +0xC8) and
/// `light_glow_size` (+0x7C, manager +0xBC).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub flare_size: f32,
    pub glow_size: f32,
}

/// DAT_00617F54 / DAT_00617F58 / DAT_00617F60 (initialised data, never written): the fade start (× the draw distance),
/// the draw-distance scale and the off-screen distance under which lit props are still collected.
const FADE_START: f32 = 0.75;
const DRAW_SCALE: f32 = 1.0;
const NEAR_LIT: f32 = 45.0;

/// FUN_0038CB68's test for one prop: `depth` = the sphere centre's view depth |z| (FUN_0039C5C0), `split` = more than
/// one local player (DAT_00617F64: the draw distance halves). Returns the fade byte +0x283C, or None when the prop is
/// not collected: d = max(0, depth − radius) must be below the draw distance D; it is 255 up to 0.75 D and
/// ~(byte)((d − 0.75 D) / (0.25 D) · 255) beyond.
pub fn fade(p: &LitProp, depth: f32, split: bool) -> Option<u8> {
    let draw = if split { p.draw_distance * 0.5 } else { p.draw_distance } * DRAW_SCALE;
    let start = draw * FADE_START;
    let d = (depth.abs() - p.radius).max(0.0);
    if draw <= d {
        return None;
    }
    Some(if start < d { !(((d - start) / (draw - start) * 255.0) as i32 as u8) } else { 255 })
}

/// FUN_00259FA0 for one light at mcGlow +0xA8 = `alpha`: None when its flags +0x22 lack bit 2 or it flashes (+0x80
/// bit 0) and cos(clock · (direction.z + 12) + (x + z) · π · 2.4333334) is negative; else FUN_00252300's record. The
/// flashing factor scales the glow and flare colours (all four components); the alphas are × `alpha`.
pub fn record(l: &mc3_assets::prop::PlacedLight, par: &Params, alpha: f32, clock: f32, eye: Vec3) -> Option<Record> {
    if l.flags & 4 == 0 {
        return None;
    }
    let def = &l.def;
    let f = if def.flags & 1 != 0 {
        let f = (clock * (l.direction.z + 12.0) + (l.position.x + l.position.z) * std::f32::consts::PI * 2.433_333_4).cos();
        if f < 0.0 {
            return None;
        }
        f
    } else {
        1.0
    };
    let (flare, glow) = (def.flare_color * f, def.glow_color * f);
    let col = |c: Vec4| c.truncate().extend(c.w * alpha);
    let flags = (def.draw_flare as u8) | ((def.draw_glow as u8) << 1) | ((def.draw_cone as u8) << 3);
    Some(Record {
        colors: [col(flare), col(glow), col(def.cone_color), Vec4::ONE],
        position: l.position,
        star_size: par.flare_size * def.flare_size,
        soft_size: par.glow_size * def.flare_size,
        star_raise: def.flare_offset,
        soft_raise: def.glow_offset,
        cone_size: def.cone_size,
        cone_raise: def.cone_offset,
        intensity: 1.0,
        distance: l.position.distance(eye),
        fixed: true,
        flags,
        second: 0.02,
        z_row: l.direction,
        directional: def.flags & 2 != 0,
    })
}

/// The view's inputs: the eye, the view matrix (for the depth), the frustum and occluder tests, the split-screen
/// flag, the game clock (DAT_0070E524), the facing cut (`sm_fov`), the glow range (DAT_00615B14) and tan(fov / 2).
pub struct View<'a> {
    pub eye: Vec3,
    pub view: Mat4,
    pub in_frustum: &'a dyn Fn(Vec3, f32) -> bool,
    pub occluded: &'a dyn Fn(Vec3, f32) -> bool,
    pub split: bool,
    pub clock: f32,
    pub cut: f32,
    pub range: f32,
    pub tan_half: f32,
}

/// The library's lit props and their lights' runtime flags.
pub struct PropGlows {
    pub props: Vec<LitProp>,
}

impl PropGlows {
    /// One view: collects the props (FUN_0038CB68: enabled, inside the draw distance, on screen or a lit prop nearer
    /// than 45 m, not occluded) and queues their lights' glows (face FUN_002541B0, queue FUN_00251AA8 0xC0). Each
    /// light's flag bit 3 records whether its entry was queued (the class-0 placement reads it next frame).
    pub fn queue(&mut self, v: &View, par: &Params, entries: &mut Vec<Entry>, far: &mut Vec<Far>) {
        for p in &mut self.props {
            if !p.enabled {
                continue;
            }
            let centre = p.world_centre();
            let depth = v.view.transform_point3(centre).z;
            let Some(fade) = fade(p, depth, v.split) else { continue };
            let d = (depth.abs() - p.radius).max(0.0);
            if !(v.in_frustum)(centre, p.radius) && !(d < NEAR_LIT && !p.lights.is_empty()) {
                continue;
            }
            if (v.occluded)(centre, p.radius) {
                continue;
            }
            let alpha = fade as f32 * 0.003_906_25;
            for l in &mut p.lights {
                let Some(mut rec) = record(l, par, alpha, v.clock, v.eye) else { continue };
                glow::face(&mut rec, v.eye, v.cut);
                let (f, e) = glow::queue(&rec, v.range, v.tan_half);
                far.extend(f);
                if e.is_some() {
                    l.flags |= 8;
                } else {
                    l.flags &= !8;
                }
                entries.extend(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc3_assets::prop::{LightDef, Placement, PlacedLight};

    fn prop(draw: f32, radius: f32) -> LitProp {
        LitProp { placement: Placement::Fixed([Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO]), centre: Vec3::ZERO, radius, draw_distance: draw, enabled: true, lights: Vec::new() }
    }

    #[test]
    fn props_fade_over_the_last_quarter() {
        let p = prop(100.0, 2.0);
        assert_eq!(fade(&p, -50.0, false), Some(255));
        assert_eq!(fade(&p, -77.0, false), Some(255));
        // d = 85.5: (85.5 − 75) / 25 · 255 = 107.1 → 107, ~107 = 148.
        assert_eq!(fade(&p, -87.5, false), Some(148));
        assert_eq!(fade(&p, -102.0, false), None);
        // Split screen halves the draw distance.
        assert_eq!(fade(&p, -60.0, true), None);
    }

    #[test]
    fn flashing_lights_skip_their_dark_half() {
        let def = LightDef {
            kind: 1,
            intensity: 50.0,
            range: 20.0,
            position: Vec3::ZERO,
            direction: Vec3::ZERO,
            color: Vec4::ONE,
            glow_color: Vec4::new(1.0, 0.5, 0.5, 0.8),
            cone_color: Vec4::ONE,
            flare_color: Vec4::ONE,
            reflection_color: Vec4::ONE,
            draw_glow: true,
            draw_cone: true,
            draw_flare: true,
            decay_rate: 100.0,
            spot_angle: 180.0,
            spot_dropoff: 1.0,
            glow_offset: 0.5,
            cone_size: 2.0,
            cone_intensity: 1.0,
            cone_offset: 0.25,
            flare_offset: 0.0,
            flare_size: 2.0,
            flags: 1,
        };
        let l = PlacedLight { position: Vec3::ZERO, direction: Vec3::ZERO, cell: 0, flags: 5, def };
        let par = Params { flare_size: 0.5, glow_size: 3.0 };
        // cos(12 · t) at t = 0 is 1; at t = π / 12 it is −1.
        let r = record(&l, &par, 0.5, 0.0, Vec3::new(0.0, 0.0, 10.0)).unwrap();
        assert_eq!((r.flags, r.star_size, r.soft_size, r.colors[1].w), (11, 1.0, 6.0, 0.4));
        assert!(record(&l, &par, 0.5, std::f32::consts::PI / 12.0, Vec3::ZERO).is_none());
        assert!(record(&PlacedLight { flags: 1, ..l }, &par, 0.5, 0.0, Vec3::ZERO).is_none());
    }
}

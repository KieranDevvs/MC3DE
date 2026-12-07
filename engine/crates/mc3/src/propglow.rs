//! The prop lights' glows (glow.md "Prop light glows", R-15). The prop manager's collection FUN_0038C520 →
//! FUN_0038CB68 picks the props to draw for a view and gives each a fade byte (+0x283C); pass 0x200 then sets mcGlow
//! +0xA8 = fade / 256 and calls each lit prop's draw (FUN_0038EC00 → FUN_00396DA8), which emits every light through
//! FUN_00259FA0 → FUN_00252300: a fixed-size glow record with the definition's flare (flag 1, pass 3 `fx_glowstar`),
//! glow (flag 2, pass 1) and cone (flag 8, pass 4) colours.
//!
//! The collection walks the prop manager's cell lists (carried by the library, `mc3_assets::prop::Library`): cell 0
//! (the props larger than half a cell) first, then the light-grid cells in a spiral out from the camera's cell, each
//! cell's sphere tested against the frustum, the occluders and the draw distance of its list's first prop, up to 512
//! props per view.
//!
//! Interim (GU-77): the glow sources queue in the engine's order (markers, cars, traffic, opponents, props), which
//! decides what the per-view cap (`glow::push`) drops; props added at run time (race props, FUN_0038D4E8) are not
//! in the cell lists.

use crate::glow::{self, Entry, Far, Record};
use glam::{Mat4, Vec3, Vec4};
use mc3_assets::prop::{Library, LitProp};

/// The light grid (city manager DAT_00615B40 +0x26C width, +0x274 / +0x278 origin in cells; cell size DAT_00615B44 =
/// 40): writer not traced, fixed by the libraries' stored cells (city.md "Object light rig").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub width: i32,
    pub origin: (i32, i32),
}

impl Grid {
    /// The grid of a city by its name's prefix (`sd`, `atlanta`, `detroit`, `tokyo`).
    pub fn of_city(city: &str) -> Option<Grid> {
        let (width, origin) = match city {
            c if c.starts_with("sd") => (71, (-29, -30)),
            c if c.starts_with("atlanta") => (64, (-33, -34)),
            c if c.starts_with("detroit") => (96, (-58, -35)),
            c if c.starts_with("tokyo") => (90, (-48, -34)),
            _ => return None,
        };
        Some(Grid { width, origin })
    }
}

const CELL: f32 = 40.0;
/// FUN_0038CB68 stops at 0x200 collected props per view.
const MAX_PROPS: usize = 0x200;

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
    let draw = draw_distance(p, split);
    let start = draw * FADE_START;
    let d = (depth.abs() - p.radius).max(0.0);
    if draw <= d {
        return None;
    }
    Some(if start < d { !(((d - start) / (draw - start) * 255.0) as i32 as u8) } else { 255 })
}

fn draw_distance(p: &LitProp, split: bool) -> f32 {
    if split { p.draw_distance * 0.5 } else { p.draw_distance }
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

/// The library's props, cell lists and walk radius, and the city's light grid.
pub struct PropGlows {
    pub lib: Library,
    pub grid: Grid,
}

impl PropGlows {
    /// FUN_0038CB68 for one cell list: props in list order while fewer than 512 are collected; each must be enabled,
    /// not beyond its draw distance D from the cell (D ≤ `cell_depth` − radius skips it), have d = max(0, |view
    /// depth| − radius) < D, be on screen or a lit prop nearer than 45 m, and not be occluded.
    fn collect(&self, v: &View, cell_depth: f32, list: &[usize], out: &mut Vec<(usize, u8)>) {
        for &k in list {
            if MAX_PROPS <= out.len() {
                return;
            }
            let p = &self.lib.props[k];
            if !p.enabled {
                continue;
            }
            let draw = draw_distance(p, v.split) * DRAW_SCALE;
            if draw <= cell_depth - p.radius {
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
            out.push((k, fade));
        }
    }

    /// FUN_0038C520(manager, 1): the props collected for this view with their fade bytes, in collection order.
    pub fn collected(&self, v: &View) -> Vec<(usize, u8)> {
        let mut out = Vec::new();
        let Some(cell0) = self.lib.cells.first() else { return out };
        self.collect(v, 0.0, cell0, &mut out);
        let radius = if v.split { self.lib.walk_radius * 0.5 } else { self.lib.walk_radius };
        let n = ((radius + CELL * 0.5) / CELL + 0.5) as i32;
        let (ox, oz) = self.grid.origin;
        let cam = ((v.eye.x / CELL).floor() as i32 - ox, (v.eye.z / CELL).floor() as i32 - oz);
        let far = CELL * 1.4142;
        // The spiral (iVar14 / iVar13 the column / row offsets, iStack_8c / iStack_88 the arm lengths, iStack_84 the
        // axis, bVar2 the direction).
        let (mut x, mut z, mut arm_x, mut arm_z, mut along_x, mut forward) = (0i32, 0i32, 1i32, 1i32, false, true);
        for _ in 0..(4 * n * n + 1).max(0) {
            let (col, row) = (cam.0 + x, cam.1 + z);
            // FUN_0038D2E8: −1 outside the grid; cell 0 is not walked.
            let idx = if 0 <= col && col < self.grid.width && 0 <= row { row * self.grid.width + col } else { -1 };
            if let Some(list) = (0 < idx).then(|| self.lib.cells.get(idx as usize)).flatten().filter(|l| !l.is_empty()) {
                let centre = Vec3::new(((col + ox) as f32) * CELL + CELL * 0.5, 0.0, ((row + oz) as f32) * CELL + CELL * 0.5);
                let near = (x.abs() <= 1) && (z.abs() <= 1);
                let r = if near { far } else { far * 0.5 };
                if (v.in_frustum)(centre, r) {
                    let depth = (v.view.transform_point3(centre).z.abs() - CELL).max(0.0);
                    let head = draw_distance(&self.lib.props[list[0]], v.split);
                    if depth <= head && !(v.occluded)(centre, r) {
                        self.collect(v, depth, list, &mut out);
                    }
                }
            }
            if !along_x {
                if forward {
                    z += 1;
                    if z == arm_z {
                        along_x = true;
                    }
                } else {
                    z -= 1;
                    if z == -arm_z {
                        arm_z += 1;
                        along_x = true;
                    }
                }
            } else if forward {
                x += 1;
                if x == arm_x {
                    along_x = false;
                    forward = false;
                }
            } else {
                x -= 1;
                if x == -arm_x {
                    arm_x += 1;
                    along_x = false;
                    forward = true;
                }
            }
        }
        out
    }

    /// Pass 0x200: the collected props last to first, each lit one's lights queued (face FUN_002541B0, queue
    /// FUN_00251AA8 0xC0) at mcGlow +0xA8 = fade / 256. Each light's flag bit 3 records whether its entry was queued
    /// (the class-0 placement reads it next frame).
    pub fn queue(&mut self, v: &View, par: &Params, players: usize, entries: &mut Vec<Entry>, far: &mut Vec<Far>) {
        let collected = self.collected(v);
        for &(k, fade) in collected.iter().rev() {
            let alpha = fade as f32 * 0.003_906_25;
            for l in &mut self.lib.props[k].lights {
                let Some(mut rec) = record(l, par, alpha, v.clock, v.eye) else { continue };
                glow::face(&mut rec, v.eye, v.cut);
                if glow::push(&rec, v.range, v.tan_half, players, entries, far) {
                    l.flags |= 8;
                } else {
                    l.flags &= !8;
                }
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

    fn view<'a>(eye: Vec3, inf: &'a dyn Fn(Vec3, f32) -> bool, occ: &'a dyn Fn(Vec3, f32) -> bool) -> View<'a> {
        View { eye, view: Mat4::look_to_rh(eye, Vec3::NEG_Z, Vec3::Y), in_frustum: inf, occluded: occ, split: false, clock: 0.0, cut: 0.4, range: 300.0, tan_half: 1.0 }
    }

    #[test]
    fn the_walk_visits_cell_zero_then_nearby_cells_and_caps_at_512() {
        let grid = Grid { width: 4, origin: (0, 0) };
        let at = |x: f32, z: f32| LitProp { placement: Placement::Fixed([Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(x, 0.0, z)]), ..prop(100.0, 1.0) };
        // Cell 0: one big prop; cell 5 (col 1, row 1): one prop; cell 15 (col 3, row 3) is 2 cells away.
        let mut props = vec![at(500.0, 500.0), at(60.0, 60.0), at(140.0, 140.0)];
        let mut cells = vec![Vec::new(); 16];
        cells[0] = vec![0];
        cells[5] = vec![1];
        cells[15] = vec![2];
        let lib = Library { props: props.clone(), cells: cells.clone(), walk_radius: 100.0 };
        let pg = PropGlows { lib, grid };
        let (yes, no) = (|_: Vec3, _: f32| true, |_: Vec3, _: f32| false);
        let v = view(Vec3::new(60.0, 1.0, 60.0), &yes, &no);
        let got: Vec<usize> = pg.collected(&v).iter().map(|c| c.0).collect();
        // Cell 0's prop is 440 m deep, beyond its draw distance; cell 5's (the camera's cell) comes first in the
        // spiral, then cell 15 (offset (2, 2), inside n = 3), whose prop is 80 m deep (behind the camera: the depth
        // is |z|).
        assert_eq!(got, vec![1, 2]);
        // 600 props in cell 5: the cap keeps 512.
        props.extend(std::iter::repeat_n(at(60.0, 60.0), 600));
        cells[5] = (3..603).collect();
        let pg = PropGlows { lib: Library { props, cells, walk_radius: 100.0 }, grid };
        assert_eq!(pg.collected(&v).len(), 512);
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

//! The game's object light rig (FUN_00258750; docs/formats/city.md "Object light rig"): ambient plus three
//! directional slots: the two strongest city point lights and the sun from the variant's `parFileIO`.
#![allow(dead_code)]

use glam::Vec3;
use mc3_assets::prop::PlacedLight;
use std::collections::HashMap;

/// Light-grid cell size (DAT_00615B40-relative grid, cell size DAT_00615B44 = 40.0).
const CELL: f32 = 40.0;

/// The `parFileIO` fields the rig reads (offsets parFileIO-relative; the city manager embeds it at +0x40).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigParams {
    /// `mAmbientLight` +0xA0 (rgb).
    pub ambient: Vec3,
    /// `mDirectionalLightColor` +0xB0 (rgb).
    pub sun_color: Vec3,
    /// `mDirectionalRot` +0xC0 / `mDirectionalElevation` +0xC4, degrees.
    pub sun_rot: f32,
    pub sun_elevation: f32,
    /// `mAmbientTweakConstant` +0x48 / `mAmbientTweakRadius` +0x4C.
    pub tweak_constant: f32,
    pub tweak_radius: f32,
    /// `m_globalLightMod` +0x128 (manager +0x168): scales the point-light colours.
    pub global_light_mod: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rig {
    /// Slot directions (from the light towards the object; empty slots (0, 1, 0)).
    pub directions: [Vec3; 3],
    pub colors: [Vec3; 3],
    pub ambient: Vec3,
}

/// The city's placed lights bucketed by grid cell (column ⌊x/40⌋, row ⌊z/40⌋), as FUN_00259608 links them.
pub struct LightGrid {
    lights: Vec<PlacedLight>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

fn cell_of(p: Vec3) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32)
}

/// FUN_0041CF50 with an integral exponent: repeated multiplication (falls back to powf otherwise).
fn pow(base: f32, exp: f32) -> f32 {
    if exp == 0.0 {
        return 1.0;
    }
    if base == 0.0 {
        return 0.0;
    }
    if exp == exp.trunc() {
        let mut r = 1.0;
        if exp > 0.0 {
            for _ in 0..exp as i32 {
                r *= base;
            }
        } else {
            for _ in 0..(-exp) as i32 {
                r /= base;
            }
        }
        r
    } else {
        base.powf(exp)
    }
}

impl LightGrid {
    pub fn new(lights: Vec<PlacedLight>) -> LightGrid {
        let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, l) in lights.iter().enumerate() {
            cells.entry(cell_of(l.position)).or_default().push(i);
        }
        LightGrid { lights, cells }
    }

    /// FUN_00259608 for a light made at run time (a race prop's, FUN_0038F510 → FUN_00259938): linked at the head
    /// of its cell, so it is visited before the cell's older lights.
    pub fn add(&mut self, light: PlacedLight) {
        self.cells.entry(cell_of(light.position)).or_default().push(self.lights.len());
        self.lights.push(light);
    }

    /// FUN_00259B80: 0 beyond the squared range, else pow(1 − d / range, min(intensity, 50)) when above 0.001.
    fn strength(l: &PlacedLight, p: Vec3) -> f32 {
        let d2 = p.distance_squared(l.position);
        if d2 > l.def.range * l.def.range {
            return 0.0;
        }
        let exp = l.def.intensity.min(50.0);
        let t = 1.0 - d2.sqrt() / l.def.range;
        if t > 0.001 && exp.max(0.0) != 0.0 { pow(t, exp) } else { 0.0 }
    }

    /// FUN_00258B90 → FUN_00259668 / FUN_00259838: up to `n` active lights from the 3 × 3 cells around `p` (rows
    /// then columns, each cell's list newest first as FUN_00259608 links it), chosen exactly as the game does:
    /// with w = 1 − strength, the list fills in visit order; once full, every further light with w ≤ the
    /// threshold replaces the slot `r`, after which `r` becomes the last slot whose w exceeds the newcomer's and the
    /// threshold that slot's w. While filling, the replace slot stays 0 and the threshold 1e6 (the "best" tracker
    /// starts at 0 and never moves for w ≥ 0). Then only the first two positions are selection-sorted (lowest w).
    pub fn strongest(&self, p: Vec3, n: usize) -> Vec<&PlacedLight> {
        let (cx, cz) = cell_of(p);
        let mut slots: Vec<usize> = Vec::with_capacity(n);
        let mut w: Vec<f32> = Vec::with_capacity(n);
        let (mut replace, mut threshold, mut best) = (0usize, f32::from_bits(0x497423F0), 0.0f32);
        for z in cz - 1..=cz + 1 {
            for x in cx - 1..=cx + 1 {
                for &i in self.cells.get(&(x, z)).into_iter().flatten().rev() {
                    let l = &self.lights[i];
                    if l.flags & 1 == 0 {
                        continue;
                    }
                    let v = 1.0 - Self::strength(l, p);
                    if !(v <= threshold || slots.len() != n) {
                        continue;
                    }
                    if slots.len() < n {
                        if v < best {
                            replace = slots.len();
                            threshold = v;
                            best = v;
                        }
                        slots.push(i);
                        w.push(v);
                    } else {
                        slots[replace] = i;
                        w[replace] = v;
                        for (k, &wk) in w.iter().enumerate() {
                            if v < wk {
                                replace = k;
                            }
                        }
                        threshold = w[replace];
                        best = threshold;
                    }
                }
            }
        }
        // FUN_00259838: two passes of a selection sort whose min index starts at 0 (not i) each pass, so a pass that
        // finds nothing below w[i] swaps position i with position 0. The game sorts over the requested count; with
        // fewer lights found the extra weights are stale stack values, so only the found ones are used here.
        if slots.len() > 1 {
            for i in 0..2 {
                let (mut m, mut lowest) = (0, w[i]);
                for k in i..slots.len() {
                    if w[k] < lowest {
                        lowest = w[k];
                        m = k;
                    }
                }
                w.swap(i, m);
                slots.swap(i, m);
            }
        }
        slots.into_iter().map(|i| &self.lights[i]).collect()
    }

    /// FUN_00258750(intensity, manager, rig, p, n).
    pub fn rig(&self, q: &RigParams, p: Vec3, intensity: f32, n: usize) -> Rig {
        let found = self.strongest(p, n.max(2));
        let mut rig = Rig { directions: [Vec3::Y; 3], colors: [Vec3::ZERO; 3], ambient: Vec3::ZERO };
        for slot in 0..2 {
            let Some(l) = found.get(slot) else { continue };
            // FUN_00259E88: direction from the light to the object; colour FUN_00259D10 (horizontal distance).
            rig.directions[slot] = (p - l.position).normalize_or_zero();
            let r = l.def.range;
            let d = Vec3::new(p.x - l.position.x, 0.0, p.z - l.position.z).length().min(r);
            let k = pow(1.0 - d / r, l.def.intensity);
            let c = l.def.color.truncate() * k * q.global_light_mod;
            rig.colors[slot] = c.clamp(Vec3::ZERO, Vec3::ONE);
        }
        let mut ambient = q.ambient;
        for l in &found {
            if p.y <= l.position.y {
                let f = (1.0 - p.distance_squared(l.position) / (q.tweak_radius * q.tweak_radius)).clamp(0.0, 1.0);
                ambient += l.def.color.truncate() * (f * q.tweak_constant * (l.def.intensity / 50.0));
            }
        }
        rig.ambient = (ambient * intensity).min(Vec3::ONE);
        // FUN_00258A88 / FUN_0025D1E0: the sun.
        let (se, ce) = q.sun_elevation.to_radians().sin_cos();
        let (sr, cr) = q.sun_rot.to_radians().sin_cos();
        let mut v = Vec3::new(ce, se, 0.0);
        v = Vec3::new(v.z * sr + v.x * cr, v.y, v.z * cr - v.x * sr);
        rig.directions[2] = -v;
        rig.colors[2] = (q.sun_color * intensity).clamp(Vec3::ZERO, Vec3::ONE);
        rig
    }
}

/// FUN_001CEBE8's node colour for the roadside debris: 0.15 × (the three slot colours) + 0.4 × ambient.
pub fn debris_node_color(rig: &Rig) -> Vec3 {
    (rig.colors[0] + rig.colors[1] + rig.colors[2]) * 0.15 + rig.ambient * 0.4
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;
    use mc3_assets::prop::LightDef;

    fn light(pos: Vec3, intensity: f32) -> PlacedLight {
        PlacedLight {
            position: pos,
            direction: Vec3::ZERO,
            cell: 0,
            flags: 5,
            def: LightDef {
                kind: 0,
                intensity,
                range: 20.0,
                position: Vec3::ZERO,
                direction: Vec3::ZERO,
                color: Vec4::new(1.0, 0.5, 0.25, 1.0),
                glow_color: Vec4::ONE,
                cone_color: Vec4::ONE,
                flare_color: Vec4::ONE,
                reflection_color: Vec4::ONE,
                draw_glow: false,
                draw_cone: false,
                draw_flare: false,
                decay_rate: 100.0,
                spot_angle: 180.0,
                spot_dropoff: 1.0,
                glow_offset: 0.0,
                cone_size: 2.0,
                cone_intensity: 1.0,
                cone_offset: 0.0,
                flare_offset: 0.0,
                flare_size: 1.0,
                flags: 0,
            },
        }
    }

    #[test]
    fn rig_selects_and_lights_like_the_game() {
        let grid = LightGrid::new(vec![light(Vec3::new(10.0, 5.0, 0.0), 1.0), light(Vec3::new(2.0, 5.0, 0.0), 1.0), light(Vec3::new(100.0, 5.0, 0.0), 1.0)]);
        let q = RigParams {
            ambient: Vec3::splat(0.5),
            sun_color: Vec3::new(0.8, 0.4, 0.2),
            sun_rot: 0.0,
            sun_elevation: 90.0,
            tweak_constant: 0.1,
            tweak_radius: 20.0,
            global_light_mod: 1.0,
        };
        let rig = grid.rig(&q, Vec3::ZERO, 1.0, 2);
        // Visit order B (newest in the cell), A; the game's sort pass 1 finds nothing below w[1] and swaps it with
        // slot 0, so the weaker light A (10 m, colour × (1 − 10/20)) ends up first and B (2 m, × 0.9) second.
        assert!((rig.colors[0].x - 0.5).abs() < 1e-5);
        assert!((rig.colors[1].x - 0.9).abs() < 1e-5);
        assert_eq!(rig.directions[0], Vec3::new(-10.0, -5.0, 0.0).normalize());
        // Ambient: 0.5 + Σ clamp(1 − d²/400) × 0.1 × (1/50) × colour.
        let d1 = 1.0 - (4.0 + 25.0) / 400.0;
        let d2 = 1.0 - (100.0 + 25.0) / 400.0;
        assert!((rig.ambient.x - (0.5 + (d1 + d2) * 0.1 / 50.0)).abs() < 1e-6);
        // Sun straight up from elevation 90: direction (0, −1, 0).
        assert!((rig.directions[2] - Vec3::new(0.0, -1.0, 0.0)).length() < 1e-6);
        assert_eq!(rig.colors[2], Vec3::new(0.8, 0.4, 0.2));
    }

    #[test]
    fn an_added_light_is_visited_first_in_its_cell() {
        let mut grid = LightGrid::new(vec![light(Vec3::new(10.0, 5.0, 0.0), 1.0)]);
        grid.add(light(Vec3::new(2.0, 5.0, 0.0), 1.0));
        let found = grid.strongest(Vec3::ZERO, 1);
        // One slot: the first visited light (the added one) fills it, and the next one visited replaces it (the
        // threshold is still 1e6), so the library's older light ends in the slot.
        assert_eq!(found[0].position, Vec3::new(10.0, 5.0, 0.0));
    }
}

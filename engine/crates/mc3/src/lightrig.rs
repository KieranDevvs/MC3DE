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

impl Rig {
    /// The reset rig FUN_002A69E0: every direction (0, −1, 0), the colours 0, ambient 0.25.
    pub const RESET: Rig = Rig { directions: [Vec3::NEG_Y; 3], colors: [Vec3::ZERO; 3], ambient: Vec3::splat(0.25) };

    /// The rig as `Renderer::set_object_rigs` takes it.
    pub fn tuple(&self) -> mc3_render::RigTuple {
        (self.directions.map(|d| d.to_array()), self.colors.map(|c| c.to_array()), self.ambient.to_array())
    }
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
            rig.colors[slot] = point_color(l, p, q);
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
        rig.directions[2] = sun_direction(q);
        rig.colors[2] = (q.sun_color * intensity).clamp(Vec3::ZERO, Vec3::ONE);
        rig
    }
}

/// FUN_00259D10: a point light's colour at `p` (horizontal distance, capped at the range), × `m_globalLightMod`,
/// clamped to 0..1.
fn point_color(l: &PlacedLight, p: Vec3, q: &RigParams) -> Vec3 {
    let r = l.def.range;
    let d = Vec3::new(p.x - l.position.x, 0.0, p.z - l.position.z).length().min(r);
    (l.def.color.truncate() * pow(1.0 - d / r, l.def.intensity) * q.global_light_mod).clamp(Vec3::ZERO, Vec3::ONE)
}

/// FUN_0025D1E0: the sun's direction (the way its light travels).
pub fn sun_direction(q: &RigParams) -> Vec3 {
    let (se, ce) = q.sun_elevation.to_radians().sin_cos();
    let (sr, cr) = q.sun_rot.to_radians().sin_cos();
    let v = Vec3::new(ce, se, 0.0);
    -Vec3::new(v.z * sr + v.x * cr, v.y, v.z * cr - v.x * sr)
}

/// FUN_002FAB58(k, kept, target): turns `kept` towards `target` by k of the angle between them (FUN_002FA9C8: the
/// right-handed FUN_0023F578 rotation about target × kept by −k · acos(dot), i.e. about kept × target by k · acos;
/// parallel vectors give the zero axis, which FUN_0023F578 takes as z), normalised; |dot| < 0.001 snaps to the target.
pub fn ease_direction(kept: Vec3, target: Vec3, k: f32) -> Vec3 {
    let d = kept.dot(target);
    if d.abs() < 0.001 {
        return target;
    }
    let angle = k * d.clamp(-1.0, 1.0).acos();
    let axis = kept.cross(target);
    let rot = if axis == Vec3::ZERO { glam::Quat::from_rotation_z(angle) } else { glam::Quat::from_axis_angle(axis.normalize(), angle) };
    (rot * kept).normalize_or_zero()
}

/// FUN_002FAC58: a headlight's (direction to the car, strength) for the midnight slot: (1 − clamp(d / 50, 0, 1)) ×
/// clamp(dot(direction, −z row), 0, 1), the source's z row being its back (cars face −z).
pub fn headlight(car: Vec3, source: Vec3, source_z_row: Vec3) -> (Vec3, f32) {
    let v = car - source;
    let dir = v.normalize_or_zero();
    let far = (v.length() / 50.0).clamp(0.0, 1.0);
    (dir, (1.0 - far) * dir.dot(-source_z_row).clamp(0.0, 1.0))
}

/// What fills the player car rig's sun slot (FUN_002FB3B0 on DAT_00619B10 +4, the session's time index).
#[derive(Clone, Copy, Debug)]
pub enum SunSlot {
    /// Midnight (index 1): FUN_002FADA8's strongest headlight on the car (direction from it, strength), if any; the
    /// car's z row for the kept direction when there is none.
    Headlight(Option<(Vec3, f32)>, Vec3),
    /// Dawn / dusk: whether the world probe from 0.5 m above the car to 75 m up-sun hit something.
    Blocked(bool),
}

/// The player car's light rig (FUN_002FB3B0, the car update FUN_002FC880 outside the garage; docs/formats/city.md
/// "Player car rig"): its eased slot-0 and sun directions (car +0x2AC / +0x2E4, set up as (0, 1, 0) / (0, 0, 1) at
/// 0x2F6488 / 0x2F647C) and the sun's visibility +0x1CC (1 at 0x2F66C0).
#[derive(Clone, Copy, Debug)]
pub struct CarRig {
    point_dir: Vec3,
    sun_dir: Vec3,
    sun_vis: f32,
    /// The paint map's directional light (car +0x2E4 / +0x2F0 at midnight, else the sun's travel and the grey +0x1CC;
    /// the car draw FUN_002FD818 at 0x2FE0A0..0x2FE0F4).
    pub paint_light: (Vec3, Vec3),
    /// The rig as the update leaves it (slot 1 is the draw's static light, `with_static_light`).
    pub rig: Rig,
}

impl Default for CarRig {
    fn default() -> CarRig {
        CarRig { point_dir: Vec3::Y, sun_dir: Vec3::Z, sun_vis: 1.0, paint_light: (Vec3::Z, Vec3::ZERO), rig: reset_rig() }
    }
}

/// FUN_002A69E0: every slot (0, −1, 0) and black, ambient 0.25.
fn reset_rig() -> Rig {
    Rig { directions: [Vec3::NEG_Y; 3], colors: [Vec3::ZERO; 3], ambient: Vec3::splat(0.25) }
}

impl CarRig {
    /// One car update at `p` (car +0xC4). `ambient_scale`: `m_ambientScale` (root +0x144); `dt`: the game step
    /// (DAT_00618E20); `cloaked`: car +0x281.
    pub fn update(&mut self, grid: &LightGrid, q: &RigParams, ambient_scale: f32, p: Vec3, sun: SunSlot, dt: f32, cloaked: bool) {
        let mut rig = reset_rig();
        // FUN_00258608(1.0, …, 10): FUN_00258B90 lists the ten strongest (the first two sorted); the manager's tweak
        // constant / radius become 0.1 / 20; FUN_00258200 sums the tweak (lights at or above the car, clamp(1 − d² /
        // 400, 0, 1) × 0.1 × colour, each channel capped at 0.4) and `mAmbientLight` is added; FUN_00258A88(1.0) puts
        // the sun in slot 2.
        let found = grid.strongest(p, 10);
        let mut tweak = Vec3::ZERO;
        for l in &found {
            if p.y <= l.position.y {
                let f = (1.0 - p.distance_squared(l.position) / (20.0 * 20.0)).clamp(0.0, 1.0);
                tweak += l.def.color.truncate() * (f * 0.1);
            }
        }
        rig.ambient = tweak.min(Vec3::splat(0.4)) + q.ambient;
        rig.directions[2] = sun_direction(q);
        rig.colors[2] = q.sun_color.clamp(Vec3::ZERO, Vec3::ONE);
        // Slot 0: the direction eased by 0.25 (FUN_00259C68's light-to-car); the colour FUN_00259D10's as it is (the
        // eased copy +0x2B8 is overwritten).
        if let Some(l) = found.first() {
            self.point_dir = ease_direction(self.point_dir, (p - l.position).normalize_or_zero(), 0.25);
            rig.directions[0] = self.point_dir;
            rig.colors[0] = point_color(l, p, q);
        }
        match sun {
            SunSlot::Headlight(Some((dir, s)), _) => {
                self.sun_dir = ease_direction(self.sun_dir, dir, 0.1);
                rig.directions[2] = self.sun_dir;
                rig.colors[2] = Vec3::splat(s * s);
                self.paint_light = (self.sun_dir, rig.colors[2]);
            }
            SunSlot::Headlight(None, z_row) => {
                self.sun_dir = -z_row;
                rig.colors[2] = Vec3::ZERO;
                self.paint_light = (self.sun_dir, Vec3::ZERO);
            }
            SunSlot::Blocked(hit) => {
                let v = self.sun_vis;
                self.sun_vis = if hit { v - v * 3.0 * dt } else { v + (1.0 - v) * 3.0 * dt };
                rig.colors[2] *= self.sun_vis;
                self.paint_light = (sun_direction(q), Vec3::splat(self.sun_vis));
            }
        }
        // FUN_001D7B18 lifts the ambient by DAT_006146F8 = 0 (no change); the slots are halved and the ambient scaled.
        for c in &mut rig.colors {
            *c *= 0.5;
        }
        rig.ambient *= ambient_scale * 0.5;
        if cloaked {
            rig.colors = [Vec3::ZERO; 3];
            rig.ambient = Vec3::splat(0.5);
        }
        self.rig = rig;
    }

    /// FUN_002FB1B8 (the car draw FUN_002FD818 at 0x2FE578, not in the garage, game mode 5, nor cloaked): slot 1 =
    /// −normalize(normalize(eye − car) + (0, `m_staticLightYOffset`, 0)) with `m_staticLightColor` (root +0x134 /
    /// +0x138), after the update's halving.
    pub fn with_static_light(&self, p: Vec3, eye: Vec3, y_offset: f32, color: Vec3, cloaked: bool) -> Rig {
        let mut rig = self.rig;
        if !cloaked {
            let d = (eye - p).normalize_or_zero() + Vec3::new(0.0, y_offset, 0.0);
            rig.directions[1] = -d.normalize_or_zero();
            rig.colors[1] = color;
        }
        rig
    }
}

/// FUN_002FAFB8, the car rig in the garage (app state 5): ambient `AmbientColor` (front end +0x954), slot 0 from 2 m
/// above the camera (FUN_00338958: camera +0x34 + (0, 2, 0) − the car's +0x80) in `LightColor` (+0x95C), slot 1 along
/// −(0, 2, 0.6) in 0.5 grey (+0x93C / +0x948, constructor constants), slot 2 black; FUN_002A6A80 makes each
/// direction −normalize(vector), then everything is halved. `Light Intensity` is not read.
pub fn garage_rig(ambient: f32, light_color: f32, eye: Vec3, car: Vec3) -> Rig {
    Rig {
        directions: [-(eye + Vec3::new(0.0, 2.0, 0.0) - car).normalize_or_zero(), -Vec3::new(0.0, 2.0, 0.6).normalize(), -Vec3::ONE.normalize()],
        colors: [Vec3::splat(light_color * 0.5), Vec3::splat(0.25), Vec3::ZERO],
        ambient: Vec3::splat(ambient * 0.5),
    }
}

/// The pedestrians' rig intensity (DAT_006194B0 = 0.399, initialised data with no writer).
pub const PED_INTENSITY: f32 = 0.399;
/// The pedestrians' ambient scale (DAT_006194B4 = 0.999, initialised data with no writer).
pub const PED_AMBIENT_SCALE: f32 = 0.999;

/// FUN_0045FC40 (the pedestrian update FUN_00460350, its rig at instance +0x30, uploaded by the hook DAT_00615D08 =
/// FUN_002AE2F8 before the draw): FUN_00258750(0.399, manager, rig, p, 3 − LOD), then the ambient × 0.999 clamped to
/// [0, 1] and FUN_001D7B18's lift by DAT_006146F8 = 0 (no change). The slot colours are not halved.
pub fn ped_rig(grid: &LightGrid, q: &RigParams, p: Vec3, lod: u32) -> Rig {
    let mut rig = grid.rig(q, p, PED_INTENSITY, 3usize.saturating_sub(lod as usize));
    rig.ambient = (rig.ambient * PED_AMBIENT_SCALE).clamp(Vec3::ZERO, Vec3::ONE);
    rig
}

/// The bike rider's rig (the car draw FUN_002FD818 at 0x2FEF48.., before the rider's draw owner +0x20 vt+0x14): a copy
/// (FUN_005BE638) of the car's rig as uploaded for its body (car +0x2FC, with the static light), slot 1's colour
/// × 0.75 and the ambient × 5 clamped to [0, 1]. Drawn only when the rider's sphere (+0x64, radius 1.5) is in the
/// frustum and not occluded (FUN_0039E8E0).
pub fn rider_rig(car: &Rig) -> Rig {
    let mut rig = *car;
    rig.colors[1] *= 0.75;
    rig.ambient = (rig.ambient * 5.0).clamp(Vec3::ZERO, Vec3::ONE);
    rig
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
    fn ease_direction_turns_by_a_fraction_of_the_angle() {
        // 60° apart, a quarter of the way: 15°.
        let t = Vec3::new(60f32.to_radians().cos(), 60f32.to_radians().sin(), 0.0);
        let d = ease_direction(Vec3::X, t, 0.25);
        assert!((d - Vec3::new(15f32.to_radians().cos(), 15f32.to_radians().sin(), 0.0)).length() < 1e-5);
        // Within 0.001 of perpendicular the target is taken as it is.
        assert_eq!(ease_direction(Vec3::X, Vec3::new(0.0005, 1.0, 0.0), 0.25), Vec3::new(0.0005, 1.0, 0.0));
    }

    #[test]
    fn headlight_strength_falls_with_distance_and_angle() {
        // A car 25 m ahead (−z) facing the player: half strength.
        let (d, s) = headlight(Vec3::new(0.0, 0.0, -25.0), Vec3::ZERO, Vec3::Z);
        assert_eq!(d, Vec3::NEG_Z);
        assert!((s - 0.5).abs() < 1e-6);
        // Facing away: nothing.
        assert_eq!(headlight(Vec3::new(0.0, 0.0, 25.0), Vec3::ZERO, Vec3::Z).1, 0.0);
    }

    #[test]
    fn car_rig_halves_the_slots_and_scales_the_ambient() {
        let grid = LightGrid::new(vec![light(Vec3::new(2.0, 5.0, 0.0), 1.0)]);
        let q = RigParams { ambient: Vec3::splat(0.5), sun_color: Vec3::new(0.8, 0.4, 0.2), sun_rot: 0.0, sun_elevation: 90.0, tweak_constant: 0.0, tweak_radius: 1.0, global_light_mod: 1.0 };
        let mut r = CarRig::default();
        r.update(&grid, &q, 0.1, Vec3::ZERO, SunSlot::Blocked(false), 1.0 / 30.0, false);
        // Slot 0: colour (1, 0.5, 0.25) × (1 − 2/20) halved.
        assert!((r.rig.colors[0] - Vec3::new(1.0, 0.5, 0.25) * 0.9 * 0.5).length() < 1e-5);
        // Ambient: (0.5 + the tweak 0.1 · (1 − 29/400) · colour, capped at 0.4) × 0.1 × 0.5.
        let f = (1.0 - 29.0 / 400.0) * 0.1;
        assert!((r.rig.ambient - (Vec3::splat(0.5) + Vec3::new(1.0, 0.5, 0.25) * f) * 0.05).length() < 1e-6);
        // The sun stays fully visible on a clear probe; blocked it fades by 3 / s.
        assert_eq!(r.rig.colors[2], Vec3::new(0.4, 0.2, 0.1));
        r.update(&grid, &q, 0.1, Vec3::ZERO, SunSlot::Blocked(true), 0.1, false);
        assert!((r.rig.colors[2] - Vec3::new(0.4, 0.2, 0.1) * 0.7).length() < 1e-6);
        // The static light replaces slot 1 after the halving.
        let lit = r.with_static_light(Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0), 0.0, Vec3::splat(0.5), false);
        assert_eq!(lit.directions[1], Vec3::NEG_Z);
        assert_eq!(lit.colors[1], Vec3::splat(0.5));
    }

    #[test]
    fn rider_rig_dims_the_static_light_and_lifts_the_ambient() {
        let car = Rig { directions: [Vec3::X, Vec3::Y, Vec3::Z], colors: [Vec3::splat(0.2), Vec3::splat(0.4), Vec3::splat(0.1)], ambient: Vec3::new(0.05, 0.1, 0.3) };
        let r = rider_rig(&car);
        assert_eq!(r.directions, car.directions);
        assert_eq!(r.colors, [Vec3::splat(0.2), Vec3::splat(0.4 * 0.75), Vec3::splat(0.1)]);
        assert_eq!(r.ambient, Vec3::new(0.25, 0.5, 1.0));
    }

    #[test]
    fn ped_rig_scales_the_ambient_and_takes_three_minus_lod_lights() {
        let grid = LightGrid::new(vec![light(Vec3::new(5.0, 3.0, 0.0), 2.0), light(Vec3::new(-5.0, 3.0, 0.0), 1.0), light(Vec3::new(0.0, 3.0, 5.0), 3.0)]);
        let q = RigParams { ambient: Vec3::splat(0.5), sun_color: Vec3::splat(0.4), sun_rot: 0.0, sun_elevation: 45.0, tweak_constant: 0.1, tweak_radius: 20.0, global_light_mod: 1.0 };
        let p = Vec3::ZERO;
        for lod in 0..3 {
            let r = ped_rig(&grid, &q, p, lod);
            let g = grid.rig(&q, p, PED_INTENSITY, 3 - lod as usize);
            assert_eq!(r.directions, g.directions);
            assert_eq!(r.colors, g.colors);
            assert_eq!(r.ambient, (g.ambient * PED_AMBIENT_SCALE).clamp(Vec3::ZERO, Vec3::ONE));
        }
        // The sun slot at the pedestrians' intensity, not halved.
        assert_eq!(ped_rig(&grid, &q, p, 0).colors[2], Vec3::splat(0.4 * PED_INTENSITY));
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

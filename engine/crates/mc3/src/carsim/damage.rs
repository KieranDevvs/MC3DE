//! Car body damage state (damage.md "Damage model"): per-zone dent / scratch amounts, the spread of a hit to the
//! neighbouring zones (FUN_002C7958), zone selection from the contact points of a collision (FUN_002D2CC8 at
//! 0x2D3F38..0x2D4190), the window-break rule (FUN_002C7648 / FUN_002C78F8) and the "damage these zones fully"
//! helpers (FUN_002C7770 / FUN_002C7818). The zones come from the car's `.damage` file (`mc3_assets::damage`).
//! Drawing a damaged zone (FUN_002C8858: copying the damaged texture's texels inside the zone's sub-zone UV
//! rectangles into the car texture) is reported through [`DamageState::take_pending`]; the source is the damaged
//! vinyl (`mc3_assets::vinyl`) and the target the car's vinyl texture (damage.md).

use glam::Vec3;
use mc3_assets::damage::Damage;

/// Spread factors of a hit (FUN_002C7958): for each hit zone, `(target zone, factor, scratch too)`; the dent
/// (and, when flagged, the scratch) amount of the hit, already scaled by 0.5 / 0.35, times the factor is added to the
/// target and clamped to 1.
const SPREAD: &[(usize, &[(usize, f32, bool)])] = &[
    (0, &[(2, 0.4, true), (1, 0.75, true)]),
    (1, &[(3, 0.4, true), (0, 0.75, true)]),
    (6, &[(7, 0.6, true), (4, 0.4, true), (8, 0.2, true), (13, 0.2, true), (14, 0.2, true)]),
    (7, &[(6, 0.6, true), (8, 0.6, true), (13, 0.2, true), (14, 0.2, true), (15, 0.2, true)]),
    (8, &[(7, 0.6, true), (5, 0.4, true), (6, 0.2, true), (14, 0.2, true), (15, 0.2, true)]),
    (9, &[(2, 0.33, false), (10, 0.6, true), (11, 0.4, true), (12, 0.2, true)]),
    (10, &[(3, 0.33, false), (9, 0.6, true), (12, 0.4, true), (11, 0.2, true)]),
    (11, &[(4, 0.33, false), (9, 0.6, true), (13, 0.4, true), (14, 0.4, true), (10, 0.2, true), (12, 0.2, true), (15, 0.2, true)]),
    (12, &[(5, 0.33, false), (10, 0.6, true), (15, 0.4, true), (14, 0.4, true), (9, 0.2, true), (11, 0.2, true), (13, 0.2, true)]),
    (14, &[(7, 0.2, false), (6, 0.1, false), (8, 0.1, false), (13, 0.6, true), (15, 0.6, true)]),
];
/// Hits on zones 9..12 scale the amounts by 0x6160F0 / 0x6160F4 (0.5, 0.5) after the zone's own share.
const SIDE_SCALE: (f32, f32) = (0.5, 0.5);
/// After a hit, zones 2..5 keep at least 0x6160F8 (0.4) × the dent of zones 9..12.
const FLOOR: f32 = 0.4;
const FLOOR_PAIRS: [(usize, usize); 4] = [(2, 9), (3, 10), (4, 11), (5, 12)];
/// A zone is queued for drawing once its scratch amount reaches 0.75.
const DRAW_THRESHOLD: f32 = 0.75;
/// Zone groups at 0x616100 (FUN_002C7770 damages one group fully, FUN_002C7818 all of them).
pub const GROUPS: [&[usize]; 6] = [&[0, 1], &[1, 3, 5, 8], &[0, 2, 4, 6], &[6, 7, 8, 13, 14, 15], &[9, 10, 11, 12, 14], &[]];
/// Window `r` breaks when the dents of the zones in row `r` of 0x616190 sum to more than 3 (FUN_002C7648).
pub const WINDOW_ZONES: [&[usize]; 6] = [&[0, 1, 9, 10], &[1, 3, 5, 10, 12, 15], &[0, 2, 4, 9, 11, 13], &[13, 14, 15, 6, 7, 8], &[], &[]];
const WINDOW_SUM: f32 = 3.0;

/// The damage object's byte +0x44: set to 1 by the base constructor (0x2D29FC) and written nowhere else found. While
/// set, an impact from a racer's car (the other archetype's type flags +0x10 & 0xC: 8 the player's set-up, 4 the AI's)
/// does not take FUN_002D41E8's wipeout branch, unless the 1.8× rule for a local player's two-wheeler applies.
const RACER_HITS_NO_WIPEOUT: bool = true;

/// What the other side of a collision is, for FUN_002D41E8's wipeout branch.
#[derive(Clone, Copy, Debug, Default)]
pub struct Blow {
    /// Argument 7: the other instance is a blast object (type 11), or the death surface's forced call.
    pub blast: bool,
    /// The car has two wheels (FUN_002C31D8).
    pub two_wheeler: bool,
    /// A local player's vehicle (owner +0x5E clear).
    pub player: bool,
    /// The other instance is a racer's car (archetype type flags & 0xC).
    pub racer: bool,
}

/// FUN_002D41E8's result.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Response {
    /// +0: the impact (0 at or below ImpactThreshold).
    pub impact: f32,
    /// The upside-down case (impact > 500 with up.y < −0.7: tripled, FUN_002C7620(zones, 4)).
    pub flipped: bool,
    /// An impact above WeightxferThreshold while leaning: the lean state goes to 99.
    pub end_lean: bool,
    /// +9: the wreck.
    pub wreck: bool,
    /// +8: the wipeout (two-wheelers only).
    pub wipeout: bool,
    /// The wipeout branch ran: car +8 → +4 (the drag scale) = the car tune's +0xD0 (WD0).
    pub drag_reset: bool,
}

/// The collision damage accumulator (the damage object +0x28 against its vehDamage tune; FUN_002D41E8).
#[derive(Clone, Debug, Default)]
pub struct Health {
    pub tune: super::tune::DamageTune,
    /// +0x28.
    pub damage: f32,
    /// +0x4A: the mode bits FUN_002D2860 sets and FUN_002D2888 clears (4: Agro active).
    pub modes: u8,
    /// +0x10 / +0x14: the impact scales against a racer's car (`dynamic_scale`, +0x14) and against anything else
    /// (`static_scale`, +0x10; [`Self::scale_against`]), recomputed from the modes by FUN_002D28B8.
    pub static_scale: f32,
    pub dynamic_scale: f32,
    /// +0x46: damaged out by an explosion (FUN_002D49D8's explode result), cleared by the reset FUN_002D2A68.
    pub damaged_out: bool,
    /// +0x34: the last response's raw impact (|impulse| less its upward part, before the scale; 0x2D43CC), zeroed by
    /// FUN_002D4E40 (each frame before the contacts, GU-162); the Shield's glow reads it (FUN_002F3E80).
    pub last_impact: f32,
    /// +0x38..: that contact's point in the car's frame (0x2D4368..0x2D43C8, through the inverse of the car's matrix).
    pub last_contact: glam::Vec3,
}

impl Health {
    pub fn new(tune: super::tune::DamageTune) -> Health {
        Health { tune, damage: 0.0, modes: 0, static_scale: 1.0, dynamic_scale: 1.0, damaged_out: false, last_impact: 0.0, last_contact: glam::Vec3::ZERO }
    }

    /// FUN_002D2860 / FUN_002D2888: set or clear mode bits, then FUN_002D28B8.
    pub fn set_mode(&mut self, bits: u8, on: bool) {
        if on {
            self.modes |= bits;
        } else {
            self.modes &= !bits;
        }
        self.rescale();
    }

    /// FUN_002D28B8: both scales 1; bit 4 → 0; bit 8 × 0; bit 1 × 4.8 (static) / × 10 (dynamic); bit 2 × 0;
    /// bit 0x10 × 16.
    fn rescale(&mut self) {
        let (mut s, mut d) = if self.modes & 4 != 0 { (0.0, 0.0) } else { (1.0, 1.0) };
        if self.modes & 8 != 0 {
            (s, d) = (s * 0.0, d * 0.0);
        }
        if self.modes & 1 != 0 {
            (s, d) = (s * 4.8, d * 10.0);
        }
        if self.modes & 2 != 0 {
            (s, d) = (s * 0.0, d * 0.0);
        }
        if self.modes & 0x10 != 0 {
            (s, d) = (s * 16.0, d * 16.0);
        }
        (self.static_scale, self.dynamic_scale) = (s, d);
    }

    /// FUN_002D4DF8, the damage object's vt+0x1C: against a racer's car (archetype type flags +0x10 & 0xC) +0x14 × the
    /// other car's own damage object's +0x18 (its instance +0x40 → +0x10), else (traffic, props, the city) +0x10. That
    /// +0x18 is 1 from the reset FUN_002D2A68, no other writer found, so it is left out here. No mass is involved.
    pub fn scale_against(&self, racer: bool) -> f32 {
        if racer { self.dynamic_scale } else { self.static_scale }
    }

    /// The damage fraction (+0x28 / vehDamage +0x0C) that the zone selection reads.
    pub fn fraction(&self) -> f32 {
        if 0.0 < self.tune.max_damage { self.damage / self.tune.max_damage } else { 0.0 }
    }

    /// FUN_002D41E8 for the car's contact callback (argument 6 = 1): `impulse` is the summed contact impulse on the car
    /// (FUN_004A3B30), `up` the car matrix's up row, `scale` the damage object's vtable +0x1C ([`Self::scale_against`]). The
    /// impact is |impulse| less its upward part when that is positive, unless the owner's +0x28 record (the arcade
    /// controller V) has its lean state +0x12 or its s16 +0x10 set (`leaning`; +0x10 is never written by the ported
    /// code) or argument 7 is set (a blast object, `explosion`; the death surface's call), × scale × 0.33333, tripled above 500
    /// when the car is upside down (up.y < −0.7). Above ImpactThreshold it adds to the damage, and an impact above
    /// WeightxferThreshold while leaning ends the lean (V +0x12 = 99); reaching MaxDamage with an impact at or below
    /// FatalBlow leaves the damage at MaxDamage − 1, a larger one wrecks the car (result byte +9; FUN_002D49D8 sets
    /// the damage to MaxDamage). Returns the impact
    /// (0 when below the threshold), whether it was the upside-down case (which also calls FUN_002C7620(zones, 4)),
    /// whether the lean is to end and whether the car is wrecked. Then the wipeout branch: an impact above
    /// WipeoutThreshold (+0x18) with the new damage below MaxDamage, unless the other is a racer's car (+0x44, see
    /// [`RACER_HITS_NO_WIPEOUT`]) and not a local player's two-wheeler hit above 1.8 × WipeoutThreshold: a
    /// two-wheeler is wiped out (result +8 = not a blast) and the drag scale is reset (any vehicle).
    pub fn respond(&mut self, impulse: Vec3, up: Vec3, scale: f32, leaning: bool, blow: Blow) -> Response {
        let mut s = impulse.length();
        let lift = impulse.dot(up);
        if !leaning && !blow.blast && 0.0 < lift {
            s = (s - lift).max(0.0);
        }
        self.last_impact = s;
        s *= scale * 0.33333;
        let flipped = 500.0 < s && up.y < -0.7;
        if flipped {
            s *= 3.0;
        }
        if s <= self.tune.impact_threshold {
            return Response { flipped, ..Default::default() };
        }
        self.damage += s;
        let end_lean = leaning && self.tune.weightxfer_threshold < s;
        let mut wreck = false;
        if self.tune.max_damage <= self.damage {
            if s <= self.tune.fatal_blow {
                self.damage = self.tune.max_damage - 1.0;
            } else {
                // FUN_002D49D8 then sets damage +0x24 / +0x28 = MaxDamage (tune +0x0C).
                wreck = true;
            }
        }
        let (mut wipeout, mut drag_reset) = (false, false);
        if self.tune.wipeout_threshold < s && self.damage < self.tune.max_damage {
            let mut go = !(RACER_HITS_NO_WIPEOUT && blow.racer);
            if blow.player && blow.two_wheeler && self.tune.wipeout_threshold * 1.8 < s {
                go = true;
            }
            if go {
                wipeout = blow.two_wheeler && !blow.blast;
                drag_reset = true;
            }
        }
        if wreck {
            self.damage = self.tune.max_damage;
        }
        Response { impact: s, flipped, end_lean, wreck, wipeout, drag_reset }
    }

    /// The damage part of the reset FUN_002D2A68 (damage +0x24 / +0x28 = 0).
    /// Part of FUN_002D2A68: the damage, the modes +0x4A cleared, the scales +0x10 / +0x14 = 1.
    pub fn reset(&mut self) {
        self.damage = 0.0;
        self.damaged_out = false;
        self.modes = 0;
        self.static_scale = 1.0;
        self.dynamic_scale = 1.0;
    }
}

/// The jolt of the contact callback FUN_002D2CC8 (0x2D3134..0x2D3248): an impulse of `impulse` (N·s) on a car
/// moving at `speed` (car +0xB0) gives s = impulse × 0.33333 against J = JoltThreshold + (100 − JoltThreshold) ·
/// clamp((speed − 5) / 25, 0, 1); above it the shake's blend t = clamp((s − J) / 20000, 0, 1), else none.
pub fn jolt(jolt_threshold: f32, speed: f32, impulse: f32) -> Option<f32> {
    let s = impulse * 0.33333;
    let j = jolt_threshold + (100.0 - jolt_threshold) * ((speed - 5.0) / 25.0).clamp(0.0, 1.0);
    (j < s).then(|| ((s - j) / 20000.0).clamp(0.0, 1.0))
}

/// The shake FUN_005145E8(duration, amplitude) for a jolt blend `t` from the shaken player's vehCamShake values
/// [duration min, amplitude min, duration max, amplitude max].
pub fn jolt_shake(values: [f32; 4], t: f32) -> (f32, f32) {
    (values[0] + (values[2] - values[0]) * t, values[1] + (values[3] - values[1]) * t)
}

/// One body zone: the `zonebounds` sphere (bounds record +0x20 centre, +0x2C radius) and its amounts (+0x18 dent,
/// +0x1C scratch).
#[derive(Clone, Copy, Debug, Default)]
pub struct ZoneState {
    pub centre: Vec3,
    pub radius: f32,
    pub dent: f32,
    pub scratch: f32,
}

#[derive(Clone, Debug, Default)]
pub struct DamageState {
    pub zones: Vec<ZoneState>,
    /// Car +0x2710 + zone: queued for drawing; +0x2700 + zone: drawn. At least one entry (a car without zones queues
    /// entry 0, which FUN_002C8858 draws as the whole texture).
    pub pending: Vec<bool>,
    pub applied: Vec<bool>,
    /// Car +0x31F4 + window: queued to break; +0x31E4 + window: broken.
    pub windows_pending: Vec<bool>,
    pub windows_broken: Vec<bool>,
    /// Per zone, its sub-zones' UV rectangles (min, max), the regions FUN_002C8858 copies.
    pub rects: Vec<Vec<([f32; 2], [f32; 2])>>,
    /// Car +0x3212: set by the reset FUN_002C7570; the car update FUN_002C87E0 then rebuilds the clean vinyl
    /// (FUN_002CA498) before the zone copy.
    pub restore_vinyl: bool,
}

/// The car's vinyl texture (+0x1808, PSMT8) with its recoloured CLUT, its clean indices and the damaged variant's
/// (decal.pck root +0x08), for FUN_002C8858's zone copy. `dirty` asks the draw to upload it.
#[derive(Clone, Debug)]
pub struct VinylTexture {
    /// The texture's index in the car's scene.
    pub texture: usize,
    pub width: usize,
    pub height: usize,
    pub palette: Vec<[u8; 4]>,
    pub clean: Vec<u8>,
    pub damaged: Option<Vec<u8>>,
    pub indices: Vec<u8>,
    pub dirty: std::cell::Cell<bool>,
}

/// A car's glass, intact and broken (the car update FUN_002FC880's window parameters): `car_window` draws `none`
/// (opaque white) or, with a window broken, `car_window_blank_dmg` (class draw FUN_003B7FC8, `WindowsBroken`).
#[derive(Clone)]
pub struct Windows {
    /// The base texture's index in the car's scene, and the damaged image it takes.
    pub texture: usize,
    pub damaged: std::sync::Arc<Vec<u8>>,
    /// The tints (`vinyl::window_scale`).
    pub tint: [f32; 4],
    pub broken_tint: [f32; 4],
    /// What the renderer shows now.
    pub shown_broken: std::cell::Cell<bool>,
}

impl Windows {
    /// The new state to draw when it changed.
    pub fn change(&self, damage: Option<&DamageState>) -> Option<bool> {
        let broken = damage.is_some_and(DamageState::any_window_broken);
        (self.shown_broken.replace(broken) != broken).then_some(broken)
    }
}

impl VinylTexture {
    pub fn rgba(&self) -> Vec<u8> {
        mc3_assets::vinyl::VinylImage { width: self.width, height: self.height, indices: self.indices.clone(), palette: self.palette.clone() }.rgba()
    }
}

impl DamageState {
    pub fn new(damage: &Damage) -> DamageState {
        let zones: Vec<ZoneState> = damage
            .zones
            .iter()
            .map(|z| {
                let (centre, radius) = z.sphere().unwrap_or((Vec3::ZERO, 0.0));
                ZoneState { centre, radius, ..Default::default() }
            })
            .collect();
        let n = zones.len().max(1);
        let w = damage.window_zones.len();
        let rects = damage.zones.iter().map(|z| z.subzones.iter().map(|s| (s.uv_min.to_array(), s.uv_max.to_array())).collect()).collect();
        DamageState {
            zones,
            pending: vec![false; n],
            applied: vec![false; n],
            windows_pending: vec![false; w],
            windows_broken: vec![false; w],
            rects,
            restore_vinyl: false,
        }
    }

    /// FUN_002C7570 / FUN_002C7538 from the reset FUN_002D2A68: every zone's dent and scratch back to 0 and the
    /// queued, drawn and window flags cleared, so the car looks new.
    pub fn reset(&mut self) {
        for z in &mut self.zones {
            z.dent = 0.0;
            z.scratch = 0.0;
        }
        for f in [&mut self.pending, &mut self.applied, &mut self.windows_pending, &mut self.windows_broken] {
            f.iter_mut().for_each(|b| *b = false);
        }
        self.restore_vinyl = true;
    }

    /// The car update's vinyl steps (FUN_002C87E0): after a reset the clean vinyl again (FUN_002CA498), then
    /// FUN_002C8858 copies each queued zone's rectangles from the damaged vinyl and marks it drawn (a car without
    /// zones copies the whole image for its one entry). Without a damaged variant the game's stream lookup
    /// (FUN_003B2708) fails and the zones stay queued.
    pub fn draw_vinyl(&mut self, vinyl: &mut VinylTexture) {
        if std::mem::take(&mut self.restore_vinyl) {
            vinyl.indices.clone_from(&vinyl.clean);
            vinyl.dirty.set(true);
        }
        let Some(damaged) = &vinyl.damaged else { return };
        if !self.pending.iter().any(|&p| p) {
            return;
        }
        for k in self.take_pending() {
            let rects = if self.zones.is_empty() { &[][..] } else { self.rects.get(k).map_or(&[][..], Vec::as_slice) };
            if self.zones.is_empty() || !rects.is_empty() {
                mc3_assets::vinyl::copy_damage(&mut vinyl.indices, damaged, vinyl.width, vinyl.height, rects);
            }
        }
        vinyl.dirty.set(true);
    }

    /// The car update's last vinyl step FUN_002C8C70: window 0's queued break is applied. The others stay queued for
    /// good: the function handles only the first entry (seen live: +0x31F5..+0x31F7 left at 1 on racing cars).
    pub fn apply_windows(&mut self) {
        if self.windows_pending.first() == Some(&true) {
            self.windows_pending[0] = false;
            self.windows_broken[0] = true;
        }
    }

    /// FUN_002C7730: a zone's dent amount (0 out of range).
    pub fn dent(&self, zone: usize) -> f32 {
        self.zones.get(zone).map_or(0.0, |z| z.dent)
    }

    fn add(&mut self, zone: usize, dent: f32, scratch: f32) {
        if let Some(z) = self.zones.get_mut(zone) {
            z.dent = (z.dent + dent).min(1.0);
            z.scratch = (z.scratch + scratch).min(1.0);
        }
    }

    /// FUN_002C7958: hit `zone` with dent / scratch amounts.
    pub fn hit(&mut self, zone: usize, dent: f32, scratch: f32) {
        let (mut a, mut b) = (dent * 0.5, scratch * 0.35);
        if self.zones.is_empty() {
            self.pending[0] = true;
            return;
        }
        if zone >= self.zones.len() {
            return;
        }
        self.add(zone, a, b);
        if let Some((_, targets)) = SPREAD.iter().find(|(z, _)| *z == zone) {
            if (9..=12).contains(&zone) {
                a *= SIDE_SCALE.0;
                b *= SIDE_SCALE.1;
            }
            for &(t, f, both) in *targets {
                self.add(t, a * f, if both { b * f } else { 0.0 });
            }
        }
        for (lo, hi) in FLOOR_PAIRS {
            let floor = self.dent(hi) * FLOOR;
            if let Some(z) = self.zones.get_mut(lo)
                && z.dent < floor
            {
                z.dent = floor;
            }
        }
        if self.zones[zone].scratch >= DRAW_THRESHOLD && !self.applied[zone] {
            self.pending[zone] = true;
        }
    }

    /// The collision path (FUN_002D2CC8, 0x2D3F38..0x2D4190): `points` are the contact points in car space,
    /// `before` / `after` the car's damage fraction (object +0x28 / its type +0x0C) around the response
    /// (FUN_002D41E8), `scratch` the impact's |Δ(v²)| / 10000. Every zone whose sphere holds a point is hit; the
    /// dent starts as `after − before` and, for a zone less dented than `after`, becomes
    /// (after − dent) × (0.5 below a fraction of 0.5, else the fraction), carried on to the following zones.
    pub fn contact(&mut self, points: &[Vec3], before: f32, after: f32, scratch: f32) {
        let mut dent = after - before;
        for &p in points {
            for k in 0..self.zones.len() {
                let z = self.zones[k];
                if p.distance(z.centre) < z.radius {
                    if z.dent < after {
                        dent = (after - z.dent) * if after < 0.5 { 0.5 } else { after };
                    }
                    self.hit(k, dent, scratch);
                }
            }
        }
    }

    /// FUN_002C7648 / FUN_002C78F8: queue window `r` to break when its zones' dents sum past 3.
    pub fn check_windows(&mut self) {
        for (r, zones) in WINDOW_ZONES.iter().enumerate() {
            let sum: f32 = zones.iter().map(|&z| self.dent(z)).sum();
            if sum > WINDOW_SUM {
                self.break_window(r);
            }
        }
    }

    /// FUN_002C78F8.
    pub fn break_window(&mut self, r: usize) {
        if self.zones.is_empty() && self.windows_broken.is_empty() {
            self.pending[0] = true;
            return;
        }
        if r < self.windows_broken.len() && !self.windows_broken[r] && !self.windows_pending[r] {
            self.windows_pending[r] = true;
        }
    }

    /// FUN_002C7770: every not yet drawn zone of `group` takes a full hit (1, 1).
    pub fn damage_group(&mut self, group: usize) {
        for &z in GROUPS.get(group).copied().unwrap_or(&[]) {
            if !self.applied.get(z).copied().unwrap_or(true) {
                self.hit(z, 1.0, 1.0);
            }
        }
    }

    /// FUN_002C7818: every group.
    pub fn damage_all(&mut self) {
        for g in 0..GROUPS.len() {
            self.damage_group(g);
        }
    }

    /// FUN_002C8858: the zones queued for drawing, now marked drawn.
    pub fn take_pending(&mut self) -> Vec<usize> {
        let mut out = Vec::new();
        for k in 0..self.pending.len() {
            if self.pending[k] {
                self.pending[k] = false;
                self.applied[k] = true;
                out.push(k);
            }
        }
        out
    }

    /// Any window broken (the car update FUN_002FC880 switches the window shader's parameters).
    pub fn any_window_broken(&self) -> bool {
        self.windows_broken.iter().any(|&b| b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_racer_or_anything_else_scales_the_impact_by_the_modes_alone() {
        let mut h = Health::new(crate::carsim::tune::DamageTune { max_damage: 250000.0, impact_threshold: 2000.0, fatal_blow: 10000.0, ..Default::default() });
        assert_eq!((h.scale_against(true), h.scale_against(false)), (1.0, 1.0));
        // 9000 N·s from another racer: 3000 of 250000, not a wreck.
        let scale = h.scale_against(true);
        let r = h.respond(Vec3::new(9000.0, 0.0, 0.0), Vec3::Y, scale, false, Blow { racer: true, ..Default::default() });
        assert!(!r.wreck && (h.fraction() - 0.012).abs() < 1e-4, "{r:?}");
        h.set_mode(1, true);
        assert_eq!((h.scale_against(true), h.scale_against(false)), (10.0, 4.8));
        h.set_mode(4, true);
        assert_eq!((h.scale_against(true), h.scale_against(false)), (0.0, 0.0));
    }

    #[test]
    fn collision_response() {
        let tune = crate::carsim::tune::DamageTune { max_damage: 250000.0, impact_threshold: 2000.0, wipeout_threshold: 6000.0, weightxfer_threshold: 300.0, jolt_threshold: 6000.0, fatal_blow: 10000.0, wipeout_delay: 2.0, damage_out_delay: 3.0, ..Default::default() };
        let mut h = Health::new(tune);
        let car = Blow::default();
        let r = |h: &mut Health, j: Vec3, up: Vec3, lean: bool| h.respond(j, up, 1.0, lean, car);
        // 3000 N·s sideways: 1000 ≤ ImpactThreshold, nothing added.
        assert_eq!(r(&mut h, Vec3::new(3000.0, 0.0, 0.0), Vec3::Y, false), Response::default());
        // The upward part of the impulse does not count: (5000 − 4000)·(1/3)·… stays below the threshold.
        assert_eq!(r(&mut h, Vec3::new(3000.0, 4000.0, 0.0), Vec3::Y, false).impact, 0.0);
        // While leaning it counts, but 5000 / 3 is still below ImpactThreshold: no damage, the lean goes on.
        assert_eq!(r(&mut h, Vec3::new(3000.0, 4000.0, 0.0), Vec3::Y, true), Response::default());
        // A straight-up 9000 counts only while leaning, and above both thresholds it ends the lean.
        assert_eq!(r(&mut h, Vec3::new(0.0, 9000.0, 0.0), Vec3::Y, false).impact, 0.0);
        let o = r(&mut h, Vec3::new(0.0, 9000.0, 0.0), Vec3::Y, true);
        assert!((o.impact - 2999.97).abs() < 0.1 && o.end_lean, "{o:?}");
        h.damage = 0.0;
        let o = r(&mut h, Vec3::new(30000.0, 0.0, 0.0), Vec3::Y, false);
        assert!((o.impact - 9999.9).abs() < 0.1 && (h.fraction() - o.impact / 250000.0).abs() < 1e-6 && !o.end_lean);
        // Above WipeoutThreshold: the drag scale is reset, but a car is not wiped out.
        assert!(o.drag_reset && !o.wipeout);
        // Upside down: tripled; a blow at or below FatalBlow stops one short of MaxDamage.
        h.damage = 249000.0;
        let o = r(&mut h, Vec3::new(9000.0, 0.0, 0.0), -Vec3::Y, false);
        assert!(o.flipped && (o.impact - 8999.91).abs() < 0.1);
        assert_eq!(h.damage, 249999.0);
        // Past FatalBlow at MaxDamage the car is wrecked (and not wiped out); the reset repairs it.
        let o = r(&mut h, Vec3::new(36000.0, 0.0, 0.0), Vec3::Y, false);
        assert!(o.wreck && !o.wipeout && !o.drag_reset && h.damage == 250000.0);
        h.reset();
        assert_eq!(h.fraction(), 0.0);
    }

    #[test]
    fn jolt_threshold_falls_with_speed() {
        // Standing: 6000 · 3 N·s is only just J; at 30 m/s J is 100.
        assert_eq!(jolt(6000.0, 0.0, 18000.0), None);
        let t = jolt(6000.0, 0.0, 18030.0).unwrap();
        assert!(t > 0.0 && t < 1e-3);
        assert!((jolt(6000.0, 30.0, 3000.0).unwrap() - 900.0 / 20000.0).abs() < 1e-4);
        assert_eq!(jolt(6000.0, 30.0, 1e9), Some(1.0));
        assert_eq!(jolt_shake([0.4, 0.2, 0.8, 0.4], 0.5), (0.6, 0.3));
    }

    #[test]
    fn wipeout_branch() {
        let tune = crate::carsim::tune::DamageTune { max_damage: 250000.0, impact_threshold: 2000.0, wipeout_threshold: 6000.0, weightxfer_threshold: 300.0, jolt_threshold: 6000.0, fatal_blow: 10000.0, wipeout_delay: 2.0, damage_out_delay: 3.0, ..Default::default() };
        let bike = Blow { two_wheeler: true, player: true, ..Default::default() };
        // 7000 against the world: wiped out.
        let mut h = Health::new(tune.clone());
        assert!(h.respond(Vec3::new(21000.0, 0.0, 0.0), Vec3::Y, 1.0, false, bike).wipeout);
        // Against a racer's car only above 1.8 × WipeoutThreshold (10800) for a local player's bike.
        let racer = Blow { racer: true, ..bike };
        let mut h = Health::new(tune.clone());
        let o = h.respond(Vec3::new(21000.0, 0.0, 0.0), Vec3::Y, 1.0, false, racer);
        assert!(!o.wipeout && !o.drag_reset);
        let mut h = Health::new(tune.clone());
        assert!(h.respond(Vec3::new(36000.0, 0.0, 0.0), Vec3::Y, 1.0, false, racer).wipeout);
        // A blast never wipes out, but still resets the drag scale.
        let mut h = Health::new(tune);
        let o = h.respond(Vec3::new(21000.0, 0.0, 0.0), Vec3::Y, 1.0, false, Blow { blast: true, ..bike });
        assert!(!o.wipeout && o.drag_reset);
    }

    fn z350() -> Option<DamageState> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle/customdata/vp_350z_04/vp_350z_04.damage");
        let text = mc3_assets::overlay::read_to_string(p).ok()?;
        Some(DamageState::new(&mc3_assets::damage::parse(&text).unwrap()))
    }

    #[test]
    fn drawn_zones_copy_the_damaged_vinyl_and_a_reset_restores_it() {
        let Some(mut d) = z350() else { return };
        let (w, h) = (64, 64);
        let mut v = VinylTexture {
            texture: 0,
            width: w,
            height: h,
            palette: vec![[0; 4]; 256],
            clean: vec![1; w * h],
            damaged: Some(vec![2; w * h]),
            indices: vec![1; w * h],
            dirty: std::cell::Cell::new(false),
        };
        for _ in 0..3 {
            d.hit(0, 1.0, 1.0);
        }
        d.draw_vinyl(&mut v);
        assert!(v.dirty.replace(false) && d.applied[0] && !d.pending[0]);
        // Zone 0's first rectangle's corner is now damaged; texels outside every zone 0 rectangle are not.
        let (min, _) = d.rects[0][0];
        let at = |u: f32, vv: f32| ((w as f32 * vv) as usize) * w + (w as f32 * u) as usize;
        assert_eq!(v.indices[at(min[0], min[1])], 2);
        assert!(v.indices.iter().any(|&i| i == 1));
        d.reset();
        d.draw_vinyl(&mut v);
        assert!(v.dirty.get() && v.indices.iter().all(|&i| i == 1));
    }

    #[test]
    fn a_hit_spreads_to_its_neighbours() {
        let Some(mut d) = z350() else { return };
        d.hit(0, 1.0, 1.0);
        assert_eq!(d.zones[0].dent, 0.5);
        assert!((d.zones[0].scratch - 0.35).abs() < 1e-6);
        assert!((d.zones[1].dent - 0.375).abs() < 1e-6);
        assert!((d.zones[2].dent - 0.2).abs() < 1e-6);
        assert!(!d.pending[0]);
        // Scratch reaches 0.75 on the third hit (0.35 × 3, clamped): only the hit zone is queued, once.
        d.hit(0, 1.0, 1.0);
        d.hit(0, 1.0, 1.0);
        assert_eq!(d.take_pending(), vec![0]);
        d.hit(0, 1.0, 1.0);
        assert!(d.take_pending().is_empty());
    }

    #[test]
    fn side_hits_scale_their_spread_and_lift_the_floor() {
        let Some(mut d) = z350() else { return };
        d.hit(9, 1.0, 1.0);
        assert_eq!(d.zones[9].dent, 0.5);
        assert!((d.zones[10].dent - 0.15).abs() < 1e-6);
        // Zone 2 gets 0.25 × 0.33 from the spread, then the floor 0.4 × zone 9's 0.5.
        assert!((d.zones[2].dent - 0.2).abs() < 1e-6);
        assert_eq!(d.zones[2].scratch, 0.0);
    }

    #[test]
    fn windows_break_when_their_zones_are_dented() {
        let Some(mut d) = z350() else { return };
        d.damage_all();
        d.check_windows();
        assert_eq!(&d.windows_pending[..4], &[true; 4]);
        assert!(!d.windows_pending[4]);
        // FUN_002C8C70 applies the first window's break and leaves the rest queued.
        assert!(!d.any_window_broken());
        d.apply_windows();
        assert_eq!(&d.windows_broken[..4], &[true, false, false, false]);
        assert_eq!(&d.windows_pending[..4], &[false, true, true, true]);
        assert!(d.any_window_broken());
    }

    #[test]
    fn contacts_hit_the_zones_around_them() {
        let Some(mut d) = z350() else { return };
        let c = d.zones[6].centre;
        d.contact(&[c], 0.0, 0.2, 0.0);
        assert!(d.zones[6].dent > 0.0);
    }

    #[test]
    fn modes_scale_the_impacts() {
        let mut h = Health::new(Default::default());
        h.set_mode(4, true);
        assert_eq!((h.static_scale, h.dynamic_scale), (0.0, 0.0));
        h.set_mode(4, false);
        assert_eq!((h.static_scale, h.dynamic_scale), (1.0, 1.0));
        h.set_mode(1 | 0x10, true);
        assert_eq!((h.static_scale, h.dynamic_scale), (4.8 * 16.0, 160.0));
        h.reset();
        assert_eq!((h.modes, h.static_scale, h.dynamic_scale), (0, 1.0, 1.0));
    }
}

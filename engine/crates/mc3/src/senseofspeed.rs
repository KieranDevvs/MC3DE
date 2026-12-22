//! The sense-of-speed effect's per-frame state (R-16; glow.md "Sense of speed"): the `mcSenseOfSpeed` object
//! (DAT_00614714, FUN_001DBEC0 with `tune/vehicle/default.mcsenseofspeed`, FUN_001DC8A0) and FUN_001DC108, which
//! sets the glow object's (DAT_0061462C) blur fields and calls FUN_001CA438 (drawn by `mc3_render::sos`).

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use glam::{Mat4, Vec3, Vec4};
use mc3_assets::tune::Tune;
use mc3_render::sos::{Mover, SosDraw};

/// m/s → mph (FUN_001DC108's 2.237).
const MPH: f32 = 2.237;
/// m/s → mph in the movers' lists (0x400F295F at 0x22C24C).
const MPH_LIST: f32 = 2.2369;

/// The `mcSenseOfSpeed` fields FUN_001DC108 reads (constructor FUN_001DBEC0; the file sets the four tune fields and
/// the two fade globals).
#[derive(Clone, Debug, PartialEq)]
pub struct SosTune {
    /// +0x30 `m_sstBlurScale` (0.04).
    pub sst_blur_scale: f32,
    /// +0x34 `m_sstBlurAlpha` (0.5).
    pub sst_blur_alpha: f32,
    /// +0x38 / +0x3C: the speed range, mph (20 / 120).
    pub speed_min: f32,
    pub speed_max: f32,
    /// +0x44: the second argument's factor with DAT_00619958 +9 set (0.66).
    pub demo_scale: f32,
    /// +0x48 / +0x4C: the plain branch's step +0x48 + (+0x4C − +0x48) · 1 (0.02 / 0.03).
    pub step_min: f32,
    pub step_max: f32,
    /// +0x50: the plain branch's alpha (0.269).
    pub plain_alpha: f32,
    /// +0x54 / +0x58: the Agro branch's step and alpha (0.02 / 0.269).
    pub agro_step: f32,
    pub agro_alpha: f32,
    /// +0x5C / +0x60: the Agro blend's ease in / out, seconds (0.5 / 0.5).
    pub agro_in: f32,
    pub agro_out: f32,
    /// +0x70 `m_agroColor` (1, 0.596, 0.596), +0x7C `m_zoneColor` (0.596, 0.596, 1).
    pub agro_color: Vec3,
    pub zone_color: Vec3,
    /// `g_motionBlurFadeStart` / `g_motionBlurFadeEnd` (globals 0x614840 / 0x614844: 0.007 / 0.019 in the data).
    pub fade_start: f32,
    pub fade_end: f32,
}

impl Default for SosTune {
    /// FUN_001DBEC0's values and the fade globals' data values.
    fn default() -> SosTune {
        SosTune {
            sst_blur_scale: f32::from_bits(0x3D23D70A),
            sst_blur_alpha: 0.5,
            speed_min: 20.0,
            speed_max: 120.0,
            demo_scale: f32::from_bits(0x3F28F5C3),
            step_min: f32::from_bits(0x3CA3D70A),
            step_max: f32::from_bits(0x3CF5C28F),
            plain_alpha: f32::from_bits(0x3E89BA5E),
            agro_step: f32::from_bits(0x3CA3D70A),
            agro_alpha: f32::from_bits(0x3E89BA5E),
            agro_in: 0.5,
            agro_out: 0.5,
            agro_color: Vec3::new(1.0, f32::from_bits(0x3F189375), f32::from_bits(0x3F189375)),
            zone_color: Vec3::new(f32::from_bits(0x3F189375), f32::from_bits(0x3F189375), 1.0),
            fade_start: f32::from_bits(0x3BE56042),
            fade_end: f32::from_bits(0x3C9BA5E3),
        }
    }
}

impl SosTune {
    /// FUN_001DC8A0's six fields over the constructor's values.
    pub fn from_tune(t: &Tune) -> SosTune {
        let d = SosTune::default();
        SosTune {
            agro_color: t.vec3("m_agroColor", d.agro_color),
            zone_color: t.vec3("m_zoneColor", d.zone_color),
            sst_blur_scale: t.f32("m_sstBlurScale", d.sst_blur_scale),
            sst_blur_alpha: t.f32("m_sstBlurAlpha", d.sst_blur_alpha),
            fade_start: t.f32("g_motionBlurFadeStart", d.fade_start),
            fade_end: t.f32("g_motionBlurFadeEnd", d.fade_end),
            ..d
        }
    }
}

/// The glow object's blur fields, which persist between frames (a branch leaves the ones it does not set).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlowFields {
    /// +0xD4.
    pub plain: bool,
    /// +0x344 / +0x348.
    pub step: f32,
    pub alpha: f32,
    /// +0x338 / +0x33C.
    pub centre: [f32; 2],
    /// +0x320 / +0x32C.
    pub color_a: Vec3,
    pub color_b: Vec3,
    /// +0x340.
    pub layers: i32,
}

impl Default for GlowFields {
    /// The glow object's constructor (0x1C8B14..0x1C8EB0): +0x320 0.62, +0x32C 0.55, centre 0, 5 layers, step
    /// 0.014, alpha 0.3, +0xD4 set.
    fn default() -> GlowFields {
        GlowFields {
            plain: true,
            step: f32::from_bits(0x3C656042),
            alpha: f32::from_bits(0x3E99999A),
            centre: [0.0, 0.0],
            color_a: Vec3::splat(f32::from_bits(0x3F1EB852)),
            color_b: Vec3::splat(f32::from_bits(0x3F0CCCCD)),
            layers: 5,
        }
    }
}

/// The player's state FUN_001DC108 reads this frame.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    /// The vehicle's speed +0xB0, m/s.
    pub speed: f32,
    /// Zone: FUN_004B2030 holds for the car's class (the gauge is Zone's) and the gauge's active blend (player
    /// +0x114 = component +0x28).
    pub zone_blend: Option<f32>,
    /// The vehicle's slipstream record +0x184 with its byte +0x28 (firing) set: its +0x24 (the charge).
    pub slipstream: Option<f32>,
    /// The car's position (car +0x18 → +0x34) and its body's velocity (vehicle +0x68 → +0x0C → +0x40).
    pub position: Vec3,
    pub velocity: Vec3,
    /// DAT_00619958 +9 (paused).
    pub paused: bool,
}

/// The `mcSenseOfSpeed` object with the glow object's blur fields.
#[derive(Clone, Debug)]
pub struct SenseOfSpeed {
    pub tune: SosTune,
    /// +0x64: the Agro blend.
    pub agro_blend: f32,
    pub glow: GlowFields,
}

/// The distance (m) within which FUN_0022AEC8 / FUN_00213DD0 list a car or train for the source.
const MOVER_RANGE: f32 = 40.0;

/// FUN_0022AEC8 / FUN_00213DD0: the weight of a car or train moving at `velocity` past the player's body velocity:
/// clamp((|Δv| · 2.2369 − 20) / 100, 0, 1); None from 0.98 (not listed).
pub fn mover_weight(velocity: Vec3, player: Vec3) -> Option<f32> {
    let f = (((velocity - player).length() * MPH_LIST - 20.0) / 100.0).clamp(0.0, 1.0);
    (f < 0.98).then_some(f)
}

/// A traffic car's weight: within 40 m of the eye and moving faster than 10 mph.
pub fn car_weight(eye: Vec3, position: Vec3, velocity: Vec3, player: Vec3) -> Option<f32> {
    mover_weight(velocity, player).filter(|_| (eye - position).length() < MOVER_RANGE && 10.0 < velocity.length() * MPH_LIST)
}

/// A train car's weight: its near end (the distance less the half length +0xF0) within 40 m; no speed test.
pub fn train_weight(eye: Vec3, position: Vec3, half_length: f32, velocity: Vec3, player: Vec3) -> Option<f32> {
    mover_weight(velocity, player).filter(|_| (eye - position).length() - half_length < MOVER_RANGE)
}

/// The lists FUN_001C9C78 draws and then empties: the traffic (DAT_006157DC / E0, 8 cars) and the trains (0x70E5C8 /
/// DAT_006157B4, 4). They fill whenever the cars draw, so while the plain path does not run they keep the first entries.
#[derive(Clone, Debug, Default)]
pub struct MoverLists {
    cars: Vec<Mover>,
    trains: Vec<Mover>,
}

impl MoverLists {
    pub fn add_car(&mut self, m: Mover) {
        if self.cars.len() < 8 {
            self.cars.push(m);
        }
    }

    pub fn add_train(&mut self, m: Mover) {
        if self.trains.len() < 4 {
            self.trains.push(m);
        }
    }

    /// The traffic's restart (FUN_00219D38).
    pub fn clear_cars(&mut self) {
        self.cars.clear();
    }

    /// A train's placement (FUN_002138C8).
    pub fn clear_trains(&mut self) {
        self.trains.clear();
    }

    pub fn clear(&mut self) {
        self.clear_cars();
        self.clear_trains();
    }

    /// The draw order: the cars, then the trains.
    pub fn all(&self) -> Vec<Mover> {
        self.cars.iter().chain(&self.trains).cloned().collect()
    }
}

impl SenseOfSpeed {
    pub fn new(tune: SosTune) -> SenseOfSpeed {
        SenseOfSpeed { tune, agro_blend: 0.0, glow: GlowFields::default() }
    }

    /// `tune/vehicle/default.mcsenseofspeed` (FUN_001DC030), or the constructor's values without it.
    pub fn load(tune_dir: Option<&std::path::Path>) -> SenseOfSpeed {
        let tune = tune_dir.and_then(|d| Tune::load(d.join("vehicle").join("default.mcsenseofspeed")).ok()).map_or_else(SosTune::default, |t| SosTune::from_tune(&t));
        SenseOfSpeed::new(tune)
    }

    /// FUN_001DC108's Agro blend +0x64: += the world step DAT_00618E20 / +0x5C while Agro is active (player +0x11C =
    /// 1, +0x118 = 3), else −= it / +0x60, clamped to [0, 1]. Once a frame (the port's tick).
    pub fn advance_agro(&mut self, agro: bool, dt: f32) {
        let t = &self.tune;
        self.agro_blend = if agro { self.agro_blend + 1.0 / t.agro_in * dt } else { self.agro_blend - 1.0 / t.agro_out * dt }.clamp(0.0, 1.0);
    }

    /// FUN_001DC108 in the front end (app state 7): FUN_001CA438(weight, weight, 0.1) with `weight` the camera path's
    /// (FUN_003225A0, `fecam::FeCamera::blur_weight`).
    pub fn front_end(&mut self, weight: f32) -> SosDraw {
        let (t, g) = (&self.tune, &mut self.glow);
        g.plain = false;
        g.alpha = 0.5;
        g.step = 0.04;
        g.color_b = Vec3::splat(0.55);
        g.color_a = Vec3::splat(0.62);
        g.centre = [0.0, 0.0];
        SosDraw {
            plain: false,
            weight,
            scale: weight,
            fade: 0.1,
            layers: g.layers,
            step: g.step,
            alpha: g.alpha,
            centre: g.centre,
            color_a: g.color_a.to_array(),
            color_b: g.color_b.to_array(),
            fade_start: t.fade_start,
            fade_end: t.fade_end,
        }
    }

    /// The rest of FUN_001DC108 for a one-player view with a car (the callers skip it in the garage, DAT_00619B00 =
    /// 5, with more than one local player, or without a car; the front end's app state 7 is `front_end`): returns
    /// FUN_001CA438's arguments with the glow fields. `view_proj` is the view's camera (scratchpad 0x700006D0 after
    /// FUN_0052E0C8(0x6BBB70)).
    pub fn update(&mut self, i: &Inputs, view_proj: &Mat4) -> SosDraw {
        let t = &self.tune;
        let z = i.zone_blend.map_or(0.0, |b| if 0.5 < b { ((b - 0.5) + (b - 0.5)).clamp(0.0, 1.0) } else { 0.0 });
        let a = self.agro_blend;
        let s = ((i.speed * MPH - t.speed_min) / (t.speed_max - t.speed_min)).clamp(0.0, 1.0);
        let g = &mut self.glow;
        let mut k = 1.0;
        if z != 0.0 {
            g.plain = false;
            g.step = z * -0.03 + 0.04;
            g.alpha = z * -0.15 + 0.5;
            g.centre = [0.0, 0.0];
            let c = (t.zone_color - Vec3::splat(0.55)) * z + Vec3::splat(0.55);
            g.color_a = c;
            g.color_b = c;
        } else if let Some(q) = i.slipstream {
            k = if 0.8 < q { -((q - 0.8) * 5.0) + 1.0 } else { q / 0.8 * 0.6 + 0.4 };
            g.plain = false;
            g.step = t.sst_blur_scale * k;
            g.alpha = t.sst_blur_alpha;
        } else if a != 0.0 {
            g.plain = false;
            g.step = t.agro_step;
            g.alpha = t.agro_alpha;
            let c = (t.agro_color - Vec3::splat(0.55)) * a + Vec3::splat(0.55);
            g.color_a = c;
            g.color_b = c;
            g.centre = [0.0, 0.0];
        } else {
            g.plain = true;
            g.step = t.step_min + (t.step_max - t.step_min) * 1.0;
            g.alpha = t.plain_alpha;
            g.centre = centre(view_proj, i.position, i.velocity);
            g.color_b = Vec3::splat(f32::from_bits(0x3F0CCCCD));
            g.color_a = Vec3::splat(f32::from_bits(0x3F1EB852));
        }
        let w = s.max(a).max(z);
        let f = if i.paused { t.demo_scale } else { 1.0 };
        SosDraw {
            plain: g.plain,
            weight: w * k,
            scale: k * f,
            fade: 0.0,
            layers: g.layers,
            step: g.step,
            alpha: g.alpha,
            centre: g.centre,
            color_a: g.color_a.to_array(),
            color_b: g.color_b.to_array(),
            fade_start: t.fade_start,
            fade_end: t.fade_end,
        }
    }
}

/// FUN_001C96D0: the car's position plus 200 m along its normalised velocity (the position itself when it is
/// still), through the view-projection: (x / w, −y / w).
pub fn centre(view_proj: &Mat4, position: Vec3, velocity: Vec3) -> [f32; 2] {
    let l2 = velocity.length_squared();
    let v = if 0.0 < l2 { velocity / l2.sqrt() * 200.0 } else { Vec3::ZERO };
    let p = *view_proj * Vec4::from((position + v, 1.0));
    [p.x / p.w, -(p.y / p.w)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(speed: f32) -> Inputs {
        Inputs { speed, zone_blend: None, slipstream: None, position: Vec3::ZERO, velocity: Vec3::new(0.0, 0.0, -speed), paused: false }
    }

    fn view_proj() -> Mat4 {
        crate::camera::perspective_rh(1.0, 4.0 / 3.0, 1.0, 1600.0) * Mat4::look_at_rh(Vec3::new(0.0, 2.0, 6.0), Vec3::new(0.0, 1.0, 0.0), Vec3::Y)
    }

    #[test]
    fn movers_are_weighted_by_their_speed_past_the_player() {
        let v = |mph: f32| Vec3::new(0.0, 0.0, -mph / MPH_LIST);
        // With the player: no blur; 70 mph apart: half; from 118 mph apart not listed.
        assert_eq!(mover_weight(v(60.0), v(60.0)), Some(0.0));
        assert!((mover_weight(v(60.0), v(130.0)).unwrap() - 0.5).abs() < 1e-5);
        assert_eq!(mover_weight(v(0.0), v(118.5)), None);
        let at = Vec3::new(0.0, 0.0, -39.0);
        assert_eq!(car_weight(Vec3::ZERO, at, v(60.0), v(60.0)), Some(0.0));
        assert_eq!(car_weight(Vec3::ZERO, at, v(9.0), v(9.0)), None, "a traffic car at 10 mph or less is not listed");
        assert_eq!(car_weight(Vec3::ZERO, at * 1.1, v(60.0), v(60.0)), None);
        // A train's half length counts, its own speed does not.
        assert_eq!(train_weight(Vec3::ZERO, at * 1.1, 10.0, v(0.0), v(0.0)), Some(0.0));
    }

    #[test]
    fn the_front_end_blurs_through_the_fan() {
        let mut s = SenseOfSpeed::new(SosTune::default());
        assert!(!s.front_end(0.0).draws());
        let d = s.front_end(1.0);
        assert!(d.draws() && !d.plain);
        assert_eq!((d.scale, d.fade, d.step, d.alpha, d.centre), (1.0, 0.1, 0.04, 0.5, [0.0, 0.0]));
    }

    #[test]
    fn defaults_are_the_constructors() {
        let t = SosTune::default();
        assert!((t.step_min - 0.02).abs() < 1e-7 && (t.step_max - 0.03).abs() < 1e-7);
        assert!((t.plain_alpha - 0.269).abs() < 1e-4 && (t.demo_scale - 0.66).abs() < 1e-6);
        assert!((t.agro_color.y - 0.596).abs() < 1e-3);
        let g = GlowFields::default();
        assert!((g.step - 0.014).abs() < 1e-6 && (g.alpha - 0.3).abs() < 1e-6 && g.layers == 5 && g.plain);
    }

    #[test]
    fn plain_speed_weight_ramps_from_20_to_120_mph() {
        let mut s = SenseOfSpeed::new(SosTune::default());
        let vp = view_proj();
        // 20 mph and below: w = 0, not drawn.
        let d = s.update(&inputs(20.0 / MPH), &vp);
        assert!(d.plain && d.weight == 0.0 && !d.draws());
        // 70 mph: half.
        let d = s.update(&inputs(70.0 / MPH), &vp);
        assert!((d.weight - 0.5).abs() < 1e-5);
        assert!((d.step - 0.03).abs() < 1e-6 && d.scale == 1.0 && d.fade == 0.0);
        assert_eq!(d.color_b, [f32::from_bits(0x3F0CCCCD); 3]);
        // 200 mph: clamped to 1.
        assert_eq!(s.update(&inputs(200.0 / MPH), &vp).weight, 1.0);
    }

    #[test]
    fn plain_centre_is_200_m_ahead_on_screen() {
        let vp = view_proj();
        // Driving straight away from the camera: the point 200 m ahead, (0, 0, −200), is on the screen's vertical
        // centre line, above its centre (y down is negative).
        let c = centre(&vp, Vec3::ZERO, Vec3::new(0.0, 0.0, -30.0));
        let p = vp * Vec4::new(0.0, 0.0, -200.0, 1.0);
        assert!(c[0].abs() < 1e-5 && c[1] < 0.0);
        assert_eq!(c, [p.x / p.w, -(p.y / p.w)]);
        // Still: the car's own position.
        let p = vp * Vec4::new(0.0, 0.0, 0.0, 1.0);
        assert_eq!(centre(&vp, Vec3::ZERO, Vec3::ZERO), [p.x / p.w, -(p.y / p.w)]);
    }

    #[test]
    fn zone_overrides_and_tints() {
        let mut s = SenseOfSpeed::new(SosTune::default());
        let mut i = inputs(10.0);
        // Below half the active blend gives nothing.
        i.zone_blend = Some(0.5);
        assert!(s.update(&i, &view_proj()).plain);
        i.zone_blend = Some(1.0);
        let d = s.update(&i, &view_proj());
        assert!(!d.plain && d.weight == 1.0 && d.centre == [0.0, 0.0]);
        assert!((d.step - 0.01).abs() < 1e-6 && (d.alpha - 0.35).abs() < 1e-6);
        assert_eq!(d.color_a, s.tune.zone_color.to_array());
        assert_eq!(d.color_a, d.color_b);
    }

    #[test]
    fn slipstream_shapes_its_scale_and_keeps_the_centre() {
        let mut s = SenseOfSpeed::new(SosTune { sst_blur_scale: 0.09, sst_blur_alpha: 0.8625, ..SosTune::default() });
        let vp = view_proj();
        // 100 m/s: past 120 mph, s = 1.
        let before = s.update(&inputs(100.0), &vp).centre;
        let mut i = inputs(100.0);
        i.slipstream = Some(0.4);
        let d = s.update(&i, &vp);
        // k = 0.4 / 0.8 · 0.6 + 0.4 = 0.7; the step 0.09 · 0.7; the centre and colours stay the plain branch's.
        assert!(!d.plain && (d.step - 0.063).abs() < 1e-6 && d.alpha == 0.8625);
        assert_eq!(d.centre, before);
        assert!((d.scale - 0.7).abs() < 1e-6 && (d.weight - 0.7).abs() < 1e-6);
        // Past 0.8 it falls: q = 1 → k = 0.
        i.slipstream = Some(1.0);
        assert!(s.update(&i, &vp).weight.abs() < 1e-6);
    }

    #[test]
    fn agro_blend_eases_in_and_out() {
        let mut s = SenseOfSpeed::new(SosTune::default());
        let i = inputs(5.0);
        s.advance_agro(true, 0.25);
        let d = s.update(&i, &view_proj());
        // 0.25 s of 0.5: half; the Agro branch's step / alpha and its tint at a = 0.5.
        assert!((s.agro_blend - 0.5).abs() < 1e-6 && !d.plain && (d.weight - 0.5).abs() < 1e-6);
        assert!((d.color_a[1] - (0.55 + (s.tune.agro_color.y - 0.55) * 0.5)).abs() < 1e-6);
        s.advance_agro(false, 1.0);
        assert_eq!(s.agro_blend, 0.0);
        assert!(s.update(&i, &view_proj()).plain);
    }

    #[test]
    fn tune_file_sets_the_six_fields() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        if !p.join("vehicle/default.mcsenseofspeed").on_disk() {
            return;
        }
        let s = SenseOfSpeed::load(Some(&p));
        assert!((s.tune.sst_blur_scale - 0.089999).abs() < 1e-6 && (s.tune.sst_blur_alpha - 0.862548).abs() < 1e-6);
        assert!((s.tune.fade_start - 0.006998).abs() < 1e-7 && (s.tune.fade_end - 0.018998).abs() < 1e-7);
        assert!((s.tune.zone_color.z - 1.0).abs() < 1e-6);
        // The speed range is the constructor's.
        assert_eq!((s.tune.speed_min, s.tune.speed_max), (20.0, 120.0));
    }
}

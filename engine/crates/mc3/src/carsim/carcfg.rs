//! The `.carcfg` wheel settings (vehicle-setup.md "Carcfg wheel settings"): FUN_002E01F8 writes the car's front and
//! rear wheel tunes (+0x54 / +0x58 of the car's blended car-sim tune) from the customisation every owner update, and
//! the re-apply FUN_002E3C08 copies them into the wheels and lowers the centre of mass by the size change.
//!
//! - radius (+0x04) = ½ · tyre diameter, the diameter (FUN_004AF860 → FUN_004AF978) = rim diameter
//!   DAT_00669A10[RimSize − 12] / DAT_00669840[TireProfile] (TireProfile −1 picks the profile nearest the model's
//!   own wheel, FUN_004AF900; no shipped carcfg has −1);
//! - +0x08 (the wheel's lateral threshold +0x110) = DAT_00619A18[TireWidth] (FUN_004AF840 → FUN_004AFAB0);
//! - SuspensionOffset +0x48 (wheel +0x118) = DAT_00669B48[RideHeight] (FUN_004AFA90).
//!
//! Axle 0 is the front (carcfg `…0`, the model's front-left wheel bone M+0x3824), axle 1 the rear (M+0x3828).

use super::tune::CarTune;
use mc3_assets::tune::Tune;

/// DAT_00669A10: rim diameters in metres for RimSize 12..28 (the UI names `rim_12`..`rim_28`): (RimSize + 3) · 0.0254.
const RIM_DIAMETERS: [f32; 17] = [0.381, 0.4064, 0.4318, 0.4572, 0.4826, 0.508, 0.5334, 0.5588, 0.5842, 0.6096, 0.635, 0.6604, 0.6858, 0.7112, 0.7366, 0.762, 0.7874];
/// DAT_00669840: rim / tyre diameter ratio by TireProfile 0..7.
const PROFILE_RATIOS: [f32; 8] = [0.4155, 0.4758, 0.5389, 0.6, 0.66, 0.725, 0.782, 0.83];
/// DAT_00619A18: TireWidth 0..8.
const TIRE_WIDTHS: [f32; 9] = [0.195, 0.215, 0.235, 0.255, 0.275, 0.295, 0.315, 0.335, 0.355];
/// DAT_00669B48: RideHeight 0..15 → suspension offset (lowered 1..8, raised 9..14).
const RIDE_OFFSETS: [f32; 16] = [0.0, -0.025, -0.05, -0.075, -0.1, -0.1125, -0.125, -0.1375, -0.15, 0.125, 0.1125, 0.1, 0.075, 0.05, 0.025, 0.0];

/// One car's carcfg wheel settings, per axle (0 front, 1 rear).
#[derive(Clone, Debug, PartialEq)]
pub struct WheelSettings {
    /// Tyre diameters (model +0x12D8 front / +0x12D0 rear).
    pub diameter: [f32; 2],
    pub width: [f32; 2],
    pub ride: [f32; 2],
    /// `HydraulicsState1` (carcfg +0x60): the hydraulics (car +0x18C) are usable (FUN_002E3C08 sets their +0x0C).
    pub hydraulics: bool,
    /// `HydraulicsState0` (carcfg +0x5F): the air suspension (car +0x188) is usable, and FUN_002E3C08 scales the front
    /// wheel tune's SteeringLimit (+0x24) by 0.66.
    pub air: bool,
}

/// FUN_004AF900: the profile whose ratio is nearest rim / diameter (the first local minimum over 0..7).
fn nearest_profile(rim: f32, diameter: f32) -> usize {
    let mut best = f32::MAX;
    for (p, r) in PROFILE_RATIOS.iter().enumerate() {
        let d = (rim / diameter - r).abs();
        if best <= d {
            return p.saturating_sub(1);
        }
        best = d;
    }
    PROFILE_RATIOS.len() - 1
}

impl WheelSettings {
    /// From a `.carcfg`; `model_diameters` are 2 × the front / rear wheel bone heights (FUN_002CA730), used only for
    /// TireProfile −1.
    pub fn from_carcfg(cfg: &Tune, model_diameters: [f32; 2]) -> WheelSettings {
        let idx = |name: &str, n: usize| (cfg.f32(name, 0.0).max(0.0) as usize).min(n - 1);
        let mut s = WheelSettings { diameter: [0.0; 2], width: [0.0; 2], ride: [0.0; 2], hydraulics: cfg.f32("HydraulicsState1", 0.0) != 0.0, air: cfg.f32("HydraulicsState0", 0.0) != 0.0 };
        for a in 0..2 {
            let rim = RIM_DIAMETERS[(cfg.f32(&format!("RimSize{a}"), 18.0) as i32 - 12).clamp(0, RIM_DIAMETERS.len() as i32 - 1) as usize];
            let profile = cfg.f32(&format!("TireProfile{a}"), -1.0) as i32;
            let p = if profile < 0 { nearest_profile(rim, model_diameters[a].abs()) } else { (profile as usize).min(PROFILE_RATIOS.len() - 1) };
            s.diameter[a] = rim / PROFILE_RATIOS[p];
            s.width[a] = TIRE_WIDTHS[idx(&format!("TireWidth{a}"), TIRE_WIDTHS.len())];
            s.ride[a] = RIDE_OFFSETS[idx(&format!("RideHeight{a}"), RIDE_OFFSETS.len())];
        }
        s
    }

    /// FUN_002E01F8 on the car's tune, then FUN_002E3C08's centre-of-mass drop: with m = the model's mean wheel
    /// diameter (front-left and rear-left bones, 2 · y), c = the carcfg's mean diameter and o = the mean of the
    /// front and rear ride offsets, d = (c − m) / 2 + o, quartered when negative; CenterOfMass.y −= d, at least 0.01.
    /// Returns (the centre-of-mass drop d, the hull lift p = max(0, m/2 − c/2 − o) for FUN_002DFCD8).
    pub fn apply(&self, tune: &mut CarTune, model_diameters: [f32; 2]) -> (f32, f32) {
        for (w, a) in [(&mut tune.wheel_front, 0), (&mut tune.wheel_back, 1)] {
            w.radius = self.diameter[a] * 0.5;
            w.half_width = self.width[a];
            w.suspension_offset = self.ride[a];
        }
        if self.air {
            tune.wheel_front.steering_limit *= 0.66;
        }
        let m = (model_diameters[0] + model_diameters[1]) * 0.5;
        let c = (self.diameter[0] + self.diameter[1]) * 0.5;
        let o = (self.ride[0] + self.ride[1]) * 0.5;
        let mut d = (c - m) * 0.5 + o;
        if d < 0.0 {
            d *= 0.25;
        }
        tune.center_of_mass[1] = drop_com(tune.center_of_mass[1], d);
        (d, (m * 0.5 - c * 0.5 - o).max(0.0))
    }
}

/// FUN_002DFB60 (player / AI setup) then FUN_002DFCD8(p) (FUN_002E3C08, cars only): the hull's bottom vertices (within
/// 0.05 of the lowest y, at most 4: car +0x190..+0x19C) go to y' = min(lowest + WD8 + p, the next row's lowest y −
/// 0.05) and x' = ±(the widest |x| above the bottom − tan(WDC)·(the next row − 0.05 − y')), by the vertex's side.
pub fn adjust_hull(vertices: &mut [[f32; 3]], wd8: f32, wdc: f32, p: f32) {
    let low = vertices.iter().map(|v| v[1]).fold(1000.0f32, f32::min);
    let mut bottom = Vec::new();
    let (mut next, mut half) = (1000.0f32, 0.0f32);
    for (i, v) in vertices.iter().enumerate() {
        if low - 0.05 < v[1] && v[1] < low + 0.05 {
            bottom.push(i);
        } else if low + 0.05 < v[1] {
            next = next.min(v[1]);
            half = half.max(v[0].abs());
        }
    }
    let top = next - 0.05;
    for &i in bottom.iter().take(4) {
        let y = (low + wd8 + p).min(top);
        let w = wdc.tan() * (top - y);
        let x = if vertices[i][0] < 0.0 { -half + w } else { half - w };
        vertices[i] = [x, y, vertices[i][2]];
    }
}

/// FUN_002E3C08's centre-of-mass height: y − d, at least 0.01.
pub fn drop_com(y: f32, d: f32) -> f32 {
    let y = y - d;
    if y < 0.01 { 0.01 } else { y }
}

impl WheelSettings {
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_350z_stock_wheels() {
        // vp_350z_04.carcfg: RimSize 18, TireProfile 6, TireWidth 1 / 2, RideHeight 0.
        let cfg = Tune::parse("RimSize0 18\nRimSize1 18\nTireProfile0 6\nTireProfile1 6\nTireWidth0 1\nTireWidth1 2\nRideHeight0 0\nRideHeight1 3\n");
        let s = WheelSettings::from_carcfg(&cfg, [0.6, 0.6]);
        assert!((s.diameter[0] - 0.5334 / 0.782).abs() < 1e-6);
        assert_eq!((s.width, s.ride, s.hydraulics, s.air), ([0.215, 0.235], [0.0, -0.075], false, false));
        assert_eq!(nearest_profile(0.4572, 0.4572 / 0.66), 4);
        assert_eq!(nearest_profile(0.4572, 0.4572 / 0.83), 7);
        assert_eq!(nearest_profile(0.4572, 0.4572 / 0.4155), 0);
    }

    #[test]
    fn hull_bottom_lifts() {
        // A box-ish hull: bottom at 0.3 (two near rows within 0.05), the next row at 0.6, half width 0.9.
        let mut v = vec![[-0.8, 0.3, 1.0], [0.8, 0.32, 1.0], [-0.8, 0.3, -1.0], [0.8, 0.3, -1.0], [-0.9, 0.6, 0.0], [0.9, 0.6, 0.0], [0.0, 1.2, 0.0]];
        adjust_hull(&mut v, 0.05, 0.0, 0.02);
        assert!(v[0][0] == -0.9 && (v[0][1] - 0.37).abs() < 1e-6 && v[0][2] == 1.0);
        assert!(v[1][0] == 0.9 && (v[1][1] - 0.37).abs() < 1e-6);
        assert_eq!(v[4], [-0.9, 0.6, 0.0]);
        // Capped at the next row − 0.05.
        adjust_hull(&mut v, 0.05, 0.0, 1.0);
        assert!((v[0][1] - 0.55).abs() < 1e-6);
    }
}

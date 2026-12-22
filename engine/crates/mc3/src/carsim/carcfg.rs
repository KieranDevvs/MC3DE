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

/// The stored configuration's cambers as its constructor FUN_004ADBC0 sets them (car-definition.md).
pub const CAMBER_DEFAULT: [f32; 2] = [-2.5, -1.0];

/// One car's carcfg wheel settings, per axle (0 front, 1 rear).
#[derive(Clone, Debug, PartialEq)]
pub struct WheelSettings {
    /// Rim diameters (DAT_00669A10[RimSize − 12]) and TireProfile (−1: the profile nearest the model's wheel); the
    /// tyre diameters (model +0x12D8 front / +0x12D0 rear) are `diameters`.
    pub rim: [f32; 2],
    pub profile: [i32; 2],
    pub width: [f32; 2],
    pub ride: [f32; 2],
    /// `Camber0` / `Camber1` in degrees (carcfg +0x08 / +0x0C; the constructor FUN_004ADBC0 sets −2.5 / −1), copied to
    /// vehicle +0x12EC / +0x12F0 by the car setup (0x2C6860 / 0x2C686C) for the wheel draw (FUN_002F8580).
    pub camber: [f32; 2],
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
    /// From a `.carcfg`.
    pub fn from_carcfg(cfg: &Tune) -> WheelSettings {
        let idx = |name: &str, n: usize| (cfg.f32(name, 0.0).max(0.0) as usize).min(n - 1);
        let mut s = WheelSettings { rim: [0.0; 2], profile: [-1; 2], width: [0.0; 2], ride: [0.0; 2], camber: [cfg.f32("Camber0", CAMBER_DEFAULT[0]), cfg.f32("Camber1", CAMBER_DEFAULT[1])], hydraulics: cfg.f32("HydraulicsState1", 0.0) != 0.0, air: cfg.f32("HydraulicsState0", 0.0) != 0.0 };
        for a in 0..2 {
            s.rim[a] = RIM_DIAMETERS[(cfg.f32(&format!("RimSize{a}"), 18.0) as i32 - 12).clamp(0, RIM_DIAMETERS.len() as i32 - 1) as usize];
            s.profile[a] = cfg.f32(&format!("TireProfile{a}"), -1.0) as i32;
            s.width[a] = TIRE_WIDTHS[idx(&format!("TireWidth{a}"), TIRE_WIDTHS.len())];
            s.ride[a] = RIDE_OFFSETS[idx(&format!("RideHeight{a}"), RIDE_OFFSETS.len())];
        }
        s
    }

    /// The carcfg a `.rac` opponent starts with, and keeps in race types 1..3 or without a `<vp>.carcfg` (customisation.md
    /// "Opponent configs"; 0x3D701C: a new 0x104-byte carcfg, constructor FUN_004ADBC0 with the wheel
    /// block FUN_004AD620 and the upgrade states FUN_004ADA88, then FUN_004AF7B0 writes only its TypeName): RimSize 16 on
    /// both axles, TireProfile −1 (0xFF), TireWidth 0, RideHeight 0, no hydraulics or air suspension.
    pub fn opponent_default() -> WheelSettings {
        WheelSettings { rim: [RIM_DIAMETERS[4]; 2], profile: [-1; 2], width: [TIRE_WIDTHS[0]; 2], ride: [RIDE_OFFSETS[0]; 2], camber: CAMBER_DEFAULT, hydraulics: false, air: false }
    }

    /// The tyre diameters (FUN_004AF978): rim / DAT_00669840[profile]; a −1 profile is the one FUN_004AF900 picks for
    /// the model's wheel diameter `model_diameters` (2 × the front / rear wheel bone heights, FUN_002CA730; the car setup
    /// FUN_002C6678 then stores it in the carcfg, FUN_004AF8C0).
    pub fn diameters(&self, model_diameters: [f32; 2]) -> [f32; 2] {
        let mut d = [0.0; 2];
        for a in 0..2 {
            let p = if self.profile[a] < 0 { nearest_profile(self.rim[a], model_diameters[a].abs()) } else { (self.profile[a] as usize).min(PROFILE_RATIOS.len() - 1) };
            d[a] = self.rim[a] / PROFILE_RATIOS[p];
        }
        d
    }

    /// FUN_002E01F8 on the car's tune, then FUN_002E3C08's centre-of-mass drop: with m = the model's mean wheel
    /// diameter (front-left and rear-left bones, 2 · y), c = the carcfg's mean diameter and o = the mean of the
    /// front and rear ride offsets, d = (c − m) / 2 + o, quartered when negative; CenterOfMass.y −= d, at least 0.01.
    /// Returns (the centre-of-mass drop d, the hull lift p = max(0, m/2 − c/2 − o) for FUN_002DFCD8).
    pub fn apply(&self, tune: &mut CarTune, model_diameters: [f32; 2]) -> (f32, f32) {
        let diameter = self.diameters(model_diameters);
        for (w, a) in [(&mut tune.wheel_front, 0), (&mut tune.wheel_back, 1)] {
            w.radius = diameter[a] * 0.5;
            w.half_width = self.width[a];
            w.suspension_offset = self.ride[a];
        }
        if self.air {
            tune.wheel_front.steering_limit *= 0.66;
        }
        let m = (model_diameters[0] + model_diameters[1]) * 0.5;
        let c = (diameter[0] + diameter[1]) * 0.5;
        let o = (self.ride[0] + self.ride[1]) * 0.5;
        let mut d = (c - m) * 0.5 + o;
        if d < 0.0 {
            d *= 0.25;
        }
        tune.center_of_mass[1] = drop_com(tune.center_of_mass[1], d);
        (d, (m * 0.5 - c * 0.5 - o).max(0.0))
    }
}

/// FUN_002C7478 → FUN_004AF9B0: whether a tyre of this rim (12..28), profile (0..7) and ride height (0..14) fits the
/// arch of `axle` on a car of body geometry `g`: with r half the tyre's diameter and o the ride offset, r + o reaches
/// the axle's low limit plus +0x30, r − o stays within +0x0C / +0x10, and r within half of +0x14 / +0x18 (the former
/// limit when that is not above 0).
pub fn tyre_fits(g: &super::upgrade::Geometry, axle: usize, rim: u8, profile: u8, ride: u8) -> bool {
    let (Some(rim), Some(ratio), Some(&o)) = (usize::from(rim).checked_sub(12).and_then(|i| RIM_DIAMETERS.get(i)), PROFILE_RATIOS.get(usize::from(profile)), RIDE_OFFSETS.get(usize::from(ride))) else { return false };
    let (low, high, largest) = if axle == 0 { (g.g24, g.g0c, g.g14) } else { (g.g28, g.g10, g.g18) };
    let largest = if largest * 0.5 <= 0.0 { high } else { largest * 0.5 };
    let r = rim / ratio * 0.5;
    low + g.g30 <= r + o && r - o <= high && r <= largest
}

/// The shipped cars' own wheels (out/, git-ignored; skipped without it) all fit their arches. Motorcycles have no
/// limits and no Dimensions menu.
#[cfg(test)]
#[test]
fn every_cars_own_wheels_fit() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
    let Ok(files) = mc3_assets::fs::read_dir(out.join("engine/audio/vehicles")) else { return };
    let mut checked = 0;
    for path in files.flatten().map(|f| f.path()) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Some(vp) = name.strip_suffix(".physics.json").filter(|n| n.starts_with("vp_")) else { continue };
        let Ok(cfg) = crate::Tune::load(out.join("assets/tune/vehicle/customdata").join(format!("{vp}.carcfg"))) else { continue };
        let v: serde_json::Value = serde_json::from_str(&mc3_assets::fs::read_to_string(&path).unwrap()).unwrap();
        let Ok(g) = serde_json::from_value::<super::upgrade::Geometry>(v["Geometry"].clone()) else { continue };
        if g.g0c <= 0.0 || cfg.f32("TireProfile0", -1.0) < 0.0 {
            continue;
        }
        for a in 0..2 {
            let v = |k: &str| cfg.f32(&format!("{k}{a}"), 0.0) as u8;
            assert!(tyre_fits(&g, a, v("RimSize"), v("TireProfile"), v("RideHeight")), "{vp} axle {a}");
        }
        checked += 1;
    }
    assert!(70 < checked, "{checked} cars");
}

#[cfg(test)]
#[test]
fn a_tyre_fits_between_the_arch_limits() {
    let g = super::upgrade::Geometry { g0c: 0.40, g10: 0.36, g14: 0.82, g18: 0.70, g1c: 0.0, g20: 0.0, g24: 0.28, g28: 0.28, g2c: 0.0, g30: 0.01 };
    // rim_18 / Profile_4: r = 0.5334 / 0.66 / 2 = 0.404.
    assert!(!tyre_fits(&g, 0, 18, 4, 0));
    assert!(tyre_fits(&g, 0, 18, 4, 14), "raised by 0.025");
    // rim_15: r = 0.346; the rear's half of +0x18 is 0.35, and lowered by 0.1 it goes past both limits.
    assert!(tyre_fits(&g, 1, 15, 4, 0) && !tyre_fits(&g, 1, 15, 4, 4));
    // rim_16: r = 0.366 is past the rear's largest radius whatever the height.
    assert!(!tyre_fits(&g, 1, 16, 4, 13));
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
        let s = WheelSettings::from_carcfg(&cfg);
        assert!((s.diameters([0.6, 0.6])[0] - 0.5334 / 0.782).abs() < 1e-6);
        // The opponents' default: 19" (RimSize 16) at the profile nearest the model's wheel (0.66 m: 0.4826 / 0.66
        // = 0.731 → profile 5, 0.725).
        let o = WheelSettings::opponent_default();
        assert!((o.diameters([0.66, 0.66])[0] - 0.4826 / 0.725).abs() < 1e-6);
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

    /// Every exported car (out/, git-ignored; skipped without it): the tyres' rest scale in the model is the engine's
    /// (2 · width, diameter, diameter), so the posed wheel bone over the rest bone lands on the game's scaled rows.
    #[test]
    fn exported_tyres_have_the_carcfgs_scale() {
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let Ok(dir) = mc3_assets::fs::read_dir(out.join("engine")) else { return };
        let mut checked = 0;
        for path in dir.flatten().map(|e| e.path()) {
            let vp = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            if !vp.starts_with("vp_") || path.extension().is_none_or(|e| e != "glb") {
                continue;
            }
            let Ok(cfg) = Tune::load(out.join("assets/tune/vehicle/customdata").join(format!("{vp}.carcfg"))) else { continue };
            let scene = mc3_assets::Scene::load(&path).unwrap();
            let tyres: Vec<_> = scene.instances.iter().filter(|i| i.name.contains("tire.ppf") && i.rim_look == 0).map(|i| i.transform).collect();
            if tyres.len() != 4 {
                continue;
            }
            let s = WheelSettings::from_carcfg(&cfg);
            // The front is −z; the hub heights are the wheels' own y.
            let hub = |front: bool| tyres.iter().find(|m| (m.w_axis.z < 0.0) == front).map_or(0.0, |m| 2.0 * m.w_axis.y);
            let d = s.diameters([hub(true), hub(false)]);
            for m in &tyres {
                let a = if m.w_axis.z < 0.0 { 0 } else { 1 };
                let got = [m.x_axis.length(), m.y_axis.length(), m.z_axis.length()];
                for (g, want) in got.iter().zip([2.0 * s.width[a], d[a], d[a]]) {
                    assert!((g - want).abs() < 1e-3, "{vp} axle {a}: {got:?}, want {} / {}", 2.0 * s.width[a], d[a]);
                }
            }
            checked += 1;
        }
        println!("{checked} cars checked");
    }
}

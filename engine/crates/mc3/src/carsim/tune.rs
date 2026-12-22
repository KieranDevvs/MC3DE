//! Car physics tune as exported by `mc3de audio` to `vehicles/<vp>.physics.json` (MC3DE.Formats VehiclePhysics).
//! Field names are the game's tune names.
#![allow(dead_code)]

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EngineTune {
    pub ang_inertia: f32,
    pub max_horse_power: f32,
    #[serde(rename = "IdleRPM")]
    pub idle_rpm: f32,
    #[serde(rename = "OptRPM")]
    pub opt_rpm: f32,
    #[serde(rename = "MaxRPM")]
    pub max_rpm: f32,
    #[serde(rename = "EngageRPM")]
    pub engage_rpm: f32,
    #[serde(rename = "GCL")]
    pub gcl: f32,
    pub gear_change_throttle: f32,
    pub boost_duration: f32,
    #[serde(rename = "BoostHP")]
    pub boost_hp: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TransTune {
    pub manual_num_gears: i32,
    pub reverse: f32,
    pub low: f32,
    pub high: f32,
    pub upshift_bias: f32,
    pub downshift_bias_min: f32,
    pub downshift_bias_max: f32,
    pub max_downshifts: i32,
    pub gear_bias: f32,
    pub gear_change_time: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DrivetrainTune {
    pub ang_inertia: f32,
    pub brake_dynamic_coef: f32,
    pub brake_static_coef: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WheelTune {
    /// Unregistered +0x04 / +0x08: radius and the lateral threshold copied to wheel +0x10C / +0x110 (FUN_00267A80).
    pub radius: f32,
    pub half_width: f32,
    pub tire_disp_limit_lat: f32,
    pub tire_disp_limit_long: f32,
    pub tire_damp_coef_lat: f32,
    pub tire_damp_coef_long: f32,
    pub surface_drag_coef_lat: f32,
    pub surface_drag_coef_long: f32,
    pub steering_limit: f32,
    pub camber_limit: f32,
    pub wobble_limit: f32,
    pub axle_limit: f32,
    pub brake_coef: f32,
    pub handbrake_coef: f32,
    pub steering_offset: f32,
    pub travel_limit: f32,
    pub travel_extent: f32,
    pub suspension_offset: f32,
    pub suspension_limit: f32,
    pub suspension_extent: f32,
    pub suspension_clamp: f32,
    pub suspension_factor: f32,
    pub suspension_damp_coef: f32,
    pub suspension_damp_factor: f32,
    pub optimum_slip_percent: f32,
    pub static_fric: f32,
    pub sliding_fric: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AxleTune {
    pub torque_coef: f32,
    pub damp_coef: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AeroTune {
    pub ang_c_damp: [f32; 3],
    pub ang_vel_damp: [f32; 3],
    pub ang_vel2_damp: [f32; 3],
    /// +0x3C / +0x38 / +0x2C of the car-sim wrapper's aero data (FUN_0030C2E8): the deceleration in m/s² at the top
    /// speed, a tucked two-wheeler's, and the downforce there. `drag_slipstream` is missing from exports made before
    /// 2026-12-20, whose `Drag` is the base class's unread +0x28.
    pub drag: f32,
    #[serde(default)]
    pub drag_slipstream: Option<f32>,
    pub down: f32,
}

/// One car-sim tune set (FUN_00261628 fields plus its sub-blocks).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CarTune {
    pub model_offset: [f32; 3],
    pub center_of_mass: [f32; 3],
    pub mass: f32,
    pub size: [f32; 3],
    pub inertia_box: [f32; 3],
    pub bound_friction: f32,
    pub bound_elasticity: f32,
    pub bound_gravity: f32,
    pub air_gravity: f32,
    pub drivetrain_type: i32,
    pub wheel_front: WheelTune,
    pub wheel_back: WheelTune,
    pub engine: EngineTune,
    pub trans: TransTune,
    pub drivetrain: DrivetrainTune,
    pub freetrain: DrivetrainTune,
    pub axle_front: Option<AxleTune>,
    pub axle_back: Option<AxleTune>,
    pub aero: AeroTune,
    /// The fluid tune (car-sim tune +0x78); missing from exports made before 2026-12-22.
    #[serde(default)]
    pub fluid: Option<super::buoyancy::FluidTune>,
    #[serde(default)]
    pub nitro: Option<NitroTune>,
    /// The slipstream turbo tune (car-sim tune +0x84).
    #[serde(default)]
    pub slipstream: Option<super::slipstream::SlipTune>,
    /// The air suspension tune (car-sim tune +0x88).
    #[serde(default, rename = "AirRide")]
    pub air_ride: Option<super::airride::AirTune>,
    /// The hydraulics tune (car-sim tune +0x8C).
    #[serde(default)]
    pub hydraulics: Option<super::hydraulics::HydTune>,
    /// The `.carcfg` wheel settings (FUN_002E01F8), applied by `CarSim::new` with the model's wheel heights.
    #[serde(skip)]
    pub carcfg_wheels: Option<super::carcfg::WheelSettings>,
    /// The pack's body geometry (root +0xA4; set on the tune by [`CarPhysics::load_upgraded`]).
    #[serde(default)]
    pub geometry: Option<super::upgrade::Geometry>,
    /// Tuned per part (carcfg +0xDD = −1): `CarSim::new` rebuilds the air suspension's depths
    /// ([`super::upgrade::air_depths`]).
    #[serde(skip)]
    pub upgraded: bool,
    /// Wrapper fields by offset (names not registered): +0x94 / +0x98 / +0x9C speed-dependent steering (FUN_002DD710).
    #[serde(rename = "W94", default)]
    pub w94: f32,
    #[serde(rename = "W98", default)]
    pub w98: f32,
    #[serde(rename = "W9C", default)]
    pub w9c: f32,
    /// +0xCC aero scale set on landing after more than 0.25 s in the air, +0xD0 aero scale while airborne,
    /// +0xD4 bound elasticity while airborne (wrapper kinematics FUN_002DF0C8).
    /// +0xC0 backfire chance: the per-frame probability that a lift-off fires the exhaust flame and its pop
    /// (FUN_002ED808 compares rand()/32768 with it). The packs hold 0 to 0.15.
    /// The burnout (FUN_002DDBD8, vehicle-arcade.md "Burnout"): +0xA0 / +0xA4 the speed (m/s) below which a
    /// forward / reverse burnout can be held, +0xA8 the launch push (m/s²), +0xAC the rate car +0x150 grows by per
    /// second while held (and on the start line; 2.5 in every pack) and falls by × (1 − throttle) after, +0xB0 its
    /// decay per second after the release.
    #[serde(rename = "WA0", default)]
    pub wa0: f32,
    #[serde(rename = "WA4", default)]
    pub wa4: f32,
    #[serde(rename = "WA8", default)]
    pub wa8: f32,
    #[serde(rename = "WAC", default)]
    pub wac: f32,
    #[serde(rename = "WB0", default)]
    pub wb0: f32,
    /// +0xB8: while a burnout is held the centre of mass moves to z = +0xB8 × a wheel's mount z (FUN_002DDBD8).
    #[serde(rename = "WB8", default)]
    pub wb8: f32,
    /// +0xBC: with the handbrake on, the centre of mass height eases towards y + (+0xBC·y − y)·handbrake (FUN_002DDBD8's
    /// tail; 0.75 in the 350Z).
    #[serde(rename = "WBC", default)]
    pub wbc: f32,
    #[serde(rename = "WC0", default)]
    pub wc0: f32,
    #[serde(rename = "WCC", default)]
    pub wcc: f32,
    #[serde(rename = "WD0", default)]
    pub wd0: f32,
    #[serde(rename = "WD4", default)]
    pub wd4: f32,
    /// +0xD8 / +0xDC (copied from stock by the blend): the hull bottom's lift and side-slope angle (FUN_002DFCD8).
    #[serde(rename = "WD8", default)]
    pub wd8: f32,
    #[serde(rename = "WDC", default)]
    pub wdc: f32,
    pub arcade: Option<super::arcade::ArcadeTune>,
    /// The AI driving tune (+0x90, `ai_driver.rs`).
    #[serde(rename = "Ai", default)]
    pub ai: Option<crate::ai_driver::AiTune>,
    /// The pack's driver tune, attached by the loader (not part of the car-sim block).
    #[serde(skip)]
    pub driver: Option<DriverTune>,
    /// The collision bound, attached by the loader.
    #[serde(skip)]
    pub bound: Option<BoundTune>,
    /// The pack's vehDamage tune (root +0xA0), attached by the loader.
    #[serde(skip)]
    pub damage: Option<DamageTune>,
    /// The pack's vehStuck tune (root +0x94), attached by the loader.
    #[serde(skip)]
    pub stuck: Option<super::stuck::StuckTune>,
    /// The pack's Zone handling block (root +0x44), attached by the loader.
    #[serde(skip)]
    pub zone_handling: Option<super::zone_handling::ZoneHandlingTune>,
    /// The physics surface list (physicslib/), attached by the loader.
    #[serde(skip)]
    pub surfaces: super::surface::Surfaces,
}

/// Driver tune (pack root +0x98, FUN_0050F780): the player controller's steering and handbrake shaping.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DriverTune {
    #[serde(rename = "SSSThreshold")]
    pub sss_threshold: f32,
    #[serde(rename = "SSSValue")]
    pub sss_value: f32,
    pub steer_rate: f32,
    pub handbrake_rate: f32,
    pub drift_rate: f32,
}

/// The nitro tune (`vehZone`, car-sim tune +0x80; abilities.md "Run-time object"). `n14` / `n18`: the FOV rise and
/// fall times as FUN_002DA5C0 uses them (the keywords `FovOutTime` / `FovInTime` are not matched to offsets).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NitroTune {
    pub nitros_max: i32,
    pub nitro_boost_exp: f32,
    pub nitro_boost_amount: f32,
    pub nitro_boost_time: f32,
    #[serde(rename = "NitroFOV")]
    pub nitro_fov: f32,
    #[serde(rename = "N14")]
    pub n14: f32,
    #[serde(rename = "N18")]
    pub n18: f32,
}

/// vehDamage (pack root +0xA0, registration 0x2D4FA8): the collision damage accumulator's limits (damage.md
/// "Collision damage"). Only the fields the ported response reads are kept.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DamageTune {
    /// +0x0C.
    pub max_damage: f32,
    /// +0x14: impacts at or below this add nothing.
    pub impact_threshold: f32,
    /// +0x18: an impact above this below MaxDamage wipes a two-wheeler out (mode 8) and resets the drag scale.
    pub wipeout_threshold: f32,
    /// +0x1C: an impact above this (and above ImpactThreshold) ends a two-wheel lean (V +0x12 = 99).
    pub weightxfer_threshold: f32,
    /// +0x20: a wreck by a blast above this explodes (FUN_002D41E8's result +10; damage.md "Result flags").
    pub explode_threshold: f32,
    /// +0x24: the jolt's threshold at standing speed (FUN_002D2CC8 0x2D3174; damage.md "Jolt").
    pub jolt_threshold: f32,
    /// +0x28: an impact above this may take the car past MaxDamage.
    pub fatal_blow: f32,
    /// +0x2C: how long a wiped-out two-wheeler is held (FUN_002D49D8 / FUN_002C35F8 → damage +0x2C), real seconds.
    pub wipeout_delay: f32,
    /// +0x30: how long a wrecked car is held (FUN_002D49D8 → damage +0x2C), in real seconds.
    pub damage_out_delay: f32,
    /// +0x34: the hold after an explosion (FUN_002D49D8 → damage +0x2C), in real seconds.
    pub explosion_delay: f32,
    /// +0x40 / +0x50: the contact sparks' colours A / B (FUN_002D2CC8 → FUN_001D5410; particles.md "Car contact
    /// sparks").
    pub spark_start_color: [f32; 4],
    pub spark_end_color: [f32; 4],
    /// +0x60: the scrape sparks' spread (doubled one time in ten).
    pub spark_vel_var: [f32; 3],
    /// +0x6C: the roof sparks' spread.
    pub roof_spark_vel_var: [f32; 3],
    /// +0x78 / +0x7C / +0x80: the sparks' life, the scrape count's scale (per 100 of |Δv²|) and size.
    pub spark_life_time: f32,
    pub spark_emit_mod: f32,
    pub spark_size: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CarPhysics {
    pub stock: CarTune,
    pub max: CarTune,
    #[serde(default)]
    pub driver: Option<DriverTune>,
    #[serde(default)]
    pub bound: Option<BoundTune>,
    #[serde(default)]
    pub damage: Option<DamageTune>,
    #[serde(default)]
    pub stuck: Option<super::stuck::StuckTune>,
    /// The Zone handling block (pack root +0x44, `carsim::zone_handling`).
    #[serde(default)]
    pub zone_handling: Option<super::zone_handling::ZoneHandlingTune>,
}

/// The car's collision bound (type-3 polygon hull from the main pack, model space; VehicleBound.cs).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BoundTune {
    pub vertices: Vec<[f32; 3]>,
    pub polygons: Vec<Vec<u32>>,
    /// Each polygon's stored normal (+0x00) and area word (+0x0C, its low byte the material index), for a blast's
    /// force on the hull (FUN_004A07C0, `explosion::hull_forces`).
    pub normals: Vec<[f32; 3]>,
    pub areas: Vec<f32>,
    /// The AABB max (+0x14) and the bounding radius (+0x38).
    pub max: [f32; 3],
    pub radius: f32,
    /// The centroid (+0x20) when the bound's byte +6 is set, else empty (FUN_0046BD48).
    pub centroid: Vec<f32>,
}

impl CarPhysics {
    pub fn load(path: impl AsRef<Path>) -> Result<CarPhysics> {
        Self::load_blended(path, 0.0)
    }

    /// Loads the file with `stock` replaced by the stock / fully-upgraded blend at `t` (FUN_002E2290: t = max(0,
    /// carcfg +0xDD / 100), the upgrade fraction; see [`blend_tune`]).
    pub fn load_blended(path: impl AsRef<Path>, t: f32) -> Result<CarPhysics> {
        let path = path.as_ref();
        let text = mc3_assets::overlay::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut v: serde_json::Value = serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        if v["Stock"]["Aero"].get("DragSlipstream").is_none() {
            log::warn!("{}: made by an older export, so its drag is wrong (export again with `mc3de audio`)", path.display());
        }
        if v["Stock"].get("Fluid").is_none() {
            log::warn!("{}: made by an older export, so the car sinks without lift in deep water (export again with `mc3de audio`)", path.display());
        }
        if 0.0 < t {
            if let (Some(stock), Some(max)) = (v.get("Stock").cloned(), v.get("Max").cloned()) {
                v["Stock"] = blend_tune(&stock, &max, t);
            }
        }
        serde_json::from_value(v).with_context(|| format!("parsing {}", path.display()))
    }

    /// Loads the file with `stock` tuned per part by the carcfg's upgrade levels (+0x52..+0x5E), as the game does for
    /// a carcfg whose blend level +0xDD is −1 (FUN_002C2FF0 → FUN_002E2300; [`super::upgrade::apply`]). A file
    /// without the pack's `Mods` rows keeps the stock tune.
    pub fn load_upgraded(path: impl AsRef<Path>, levels: &[u8], bike: bool) -> Result<CarPhysics> {
        let path = path.as_ref();
        let text = mc3_assets::overlay::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut v: serde_json::Value = serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        if let (Some(stock), Some(max), Some(mods)) = (v.get("Stock").cloned(), v.get("Max").cloned(), v.get("Mods").cloned()) {
            let mods: super::upgrade::Mods = serde_json::from_value(mods).with_context(|| format!("parsing {} Mods", path.display()))?;
            v["Stock"] = super::upgrade::apply(&stock, &max, &mods, levels, bike, super::upgrade::GRIP);
            if let Some(g) = v.get("Geometry").cloned() {
                v["Stock"]["Geometry"] = g;
            }
        }
        let mut p: CarPhysics = serde_json::from_value(v).with_context(|| format!("parsing {}", path.display()))?;
        p.stock.upgraded = true;
        Ok(p)
    }
}

/// a + (b − a)·t, as the blends compute it.
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The traced blend of two exported tune sets (stock, max) at t (FUN_002E0308 and the per-block functions; the
/// keys are the exporter's, VehiclePhysics.cs):
/// - the car: `ModelOffset`, `CenterOfMass` (FUN_00561280), `Mass` .. `AirGravity` and `DrivetrainType` (an int,
///   truncated; FUN_00261370);
/// - the wrapper `W94` .. `WD4` lerped, `WD8` / `WDC` copied from stock (FUN_002E0308);
/// - `Engine` (FUN_00263110), `Drivetrain` / `Freetrain` (FUN_00262470), `AxleFront` / `AxleBack` (FUN_0026C4A8),
///   `Aero` (vt+0x0C, FUN_0026BAC8), `Nitro` (FUN_002DAC58: `NitrosMax` truncated), `Hydraulics` (FUN_002D9DB0)
///   and `Ai` (FUN_0030C4C0): every field;
/// - `Trans` (FUN_00267618): every field, `ManualNumGears` and `MaxDownshifts` as truncated ints;
/// - `WheelFront` / `WheelBack` (FUN_0026AE18): every field but `Radius` and `HalfWidth` (+0x04 / +0x08, kept);
/// - `Arcade` (FUN_002D8200: +0x30 `TurnFactor` onward, then its tail call FUN_0059D6E0 with the same arguments:
///   `Turn` .. `Wheelie`, +0x0C..+0x2C): every field.
///
/// Anything else is kept from stock.
pub fn blend_tune(stock: &serde_json::Value, max: &serde_json::Value, t: f32) -> serde_json::Value {
    use serde_json::Value;
    fn num(v: &Value, t: f32, other: &Value, int: bool) -> Value {
        match (v, other) {
            (Value::Number(a), Value::Number(b)) => {
                let (a, b) = (a.as_f64().unwrap_or(0.0) as f32, b.as_f64().unwrap_or(0.0) as f32);
                let r = lerp(a, b, t);
                if int { Value::from(r.trunc() as i64) } else { Value::from(r as f64) }
            }
            (Value::Array(a), Value::Array(b)) if a.len() == b.len() => Value::Array(a.iter().zip(b).map(|(x, y)| num(x, t, y, int)).collect()),
            _ => v.clone(),
        }
    }
    let mut out = stock.clone();
    let keys = |skip: &[&str], ints: &[&str], block: &str, out: &mut Value| {
        let (Some(Value::Object(s)), Some(Value::Object(m))) = (stock.get(block), max.get(block)) else { return };
        let mut o = s.clone();
        for (k, v) in s {
            if skip.contains(&k.as_str()) {
                continue;
            }
            if let Some(mv) = m.get(k) {
                o.insert(k.clone(), num(v, t, mv, ints.contains(&k.as_str())));
            }
        }
        out[block] = Value::Object(o);
    };
    // The car and wrapper fields at the top level.
    if let (Value::Object(s), Value::Object(m)) = (stock, max) {
        for (k, v) in s {
            let lerped = matches!(
                k.as_str(),
                "ModelOffset" | "CenterOfMass" | "Mass" | "Size" | "InertiaBox" | "BoundFriction" | "BoundElasticity" | "BoundGravity" | "AirGravity" | "DrivetrainType"
            ) || (k.starts_with('W') && k.len() == 3 && u32::from_str_radix(&k[1..], 16).is_ok_and(|o| (0x94..=0xD4).contains(&o)));
            if lerped {
                if let Some(mv) = m.get(k) {
                    out[k] = num(v, t, mv, k == "DrivetrainType");
                }
            }
        }
    }
    for b in ["Engine", "Drivetrain", "Freetrain", "AxleFront", "AxleBack", "Aero", "Ai"] {
        keys(&[], &[], b, &mut out);
    }
    keys(&[], &["NitrosMax"], "Nitro", &mut out);
    // The air suspension (+0x88, FUN_002CF488) and the hydraulics (+0x8C, FUN_002D9DB0): every field.
    keys(&[], &[], "AirRide", &mut out);
    keys(&[], &[], "Hydraulics", &mut out);
    keys(&[], &["ManualNumGears", "MaxDownshifts"], "Trans", &mut out);
    keys(&["Radius", "HalfWidth"], &[], "WheelFront", &mut out);
    keys(&["Radius", "HalfWidth"], &[], "WheelBack", &mut out);
    keys(&[], &[], "Arcade", &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exported tunes (out/engine/audio/vehicles, git-ignored): every car's physics file parses, with plausible
    /// masses and a torque curve. Skipped without the export.
    #[test]
    fn blend_lerps_traced_fields() {
        let stock = serde_json::json!({"Mass": 1000.0, "DrivetrainType": 0, "WD8": 1.0, "W94": 0.0,
            "WheelFront": {"Radius": 0.3, "SteeringLimit": 0.5}, "Trans": {"ManualNumGears": 5, "High": 1.0},
            "Arcade": {"Turn": 1.0, "TurnFactor": 2.0}});
        let max = serde_json::json!({"Mass": 2000.0, "DrivetrainType": 3, "WD8": 9.0, "W94": 4.0,
            "WheelFront": {"Radius": 0.4, "SteeringLimit": 1.5}, "Trans": {"ManualNumGears": 6, "High": 3.0},
            "Arcade": {"Turn": 5.0, "TurnFactor": 4.0}});
        let b = blend_tune(&stock, &max, 0.5);
        assert_eq!(b["Mass"], 1500.0);
        assert_eq!(b["DrivetrainType"], 1);
        assert_eq!(b["WD8"], 1.0);
        assert_eq!(b["W94"], 2.0);
        assert_eq!(b["WheelFront"]["Radius"].as_f64().unwrap() as f32, 0.3);
        assert_eq!(b["WheelFront"]["SteeringLimit"], 1.0);
        assert_eq!(b["Trans"]["ManualNumGears"], 5);
        assert_eq!(b["Trans"]["High"], 2.0);
        // FUN_0059D6E0 blends Turn .. Wheelie too.
        assert_eq!(b["Arcade"]["Turn"], 3.0);
        assert_eq!(b["Arcade"]["TurnFactor"], 3.0);
    }

    #[test]
    fn every_exported_car_tune_parses() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio/vehicles");
        let Ok(entries) = mc3_assets::fs::read_dir(&dir) else { return };
        let mut n = 0;
        for e in entries.flatten() {
            let p = e.path();
            if !p.to_string_lossy().ends_with(".physics.json") {
                continue;
            }
            let t = CarPhysics::load(&p).unwrap_or_else(|e| panic!("{e:#}"));
            assert!((50.0..20000.0).contains(&t.stock.mass), "{}: mass {}", p.display(), t.stock.mass);
            assert!(t.stock.size.iter().all(|&s| 0.0 < s), "{}: size {:?}", p.display(), t.stock.size);
            // Every pack has its vehStuck (root +0x94).
            let stuck = t.stuck.as_ref().unwrap_or_else(|| panic!("{}: no Stuck", p.display()));
            assert!(0.0 < stuck.pos_thresh && stuck.pos_thresh < stuck.move_thresh && 0.0 < stuck.stuck_min_drop_retrigger_time, "{}: {stuck:?}", p.display());
            n += 1;
        }
        assert!(n == 0 || 80 <= n, "only {n} tunes");
    }
}

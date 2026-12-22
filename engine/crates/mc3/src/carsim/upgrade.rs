//! The performance upgrades' physics (vehicle-physics.md "Performance upgrades"): a car whose carcfg blend level
//! +0xDD is −1 (every carcfg after the reset FUN_004ADC38: the player's) is tuned per part. The owner's re-apply
//! FUN_002C2FF0 first blends at 0 (the stock tunes) and then calls FUN_002E2300, which sums the pack's `vehMods`
//! rows (pack root +0xC8) for the carcfg's levels +0x52..+0x5E into per-stat percentages and lerps the stat's tune
//! fields between the stock and the fully upgraded tune by them.
//!
//! Each row is a list of s16: +0x00 the category, +0x02 the level count, +0x04..+0x0A the percentage at levels
//! 0..3 (`L1Percentage` +0x06, `L2Percentage` +0x08; FUN_0030C980's defaults 0 / 50 / 100 / 100), then the stat
//! weights. A part adds `(short)(weight · (pct[level] / 100))` to each stat of its category (FUN_0030C9F8 /
//! FUN_0030C9B0), and a field moves by `sum / 100`.

use serde_json::Value;

/// The pack's `vehMods` rows, as exported (VehiclePhysics.cs `Mods`).
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Mods {
    /// Exhaust, headers, intake, turbo, engine, computer, nitrous (FUN_0030CB80: `EngineHP`, `EngineRPM`,
    /// `GearRatios`, `Drag`, `Wheelie`, `Burnout`, `Nitro`, `Wobble`, `Backfire`).
    pub power: Vec<Vec<i32>>,
    /// Clutch, gear kits (FUN_0030CDE8: `ShiftTime`, `Boost`, `NumGears`, `GearRatios`).
    pub trans: Vec<Vec<i32>>,
    /// Suspension, sway bars (FUN_0030D148: `Spring`, `Shock`, `Drift`, `Turn`, `SSS`, `SimCG`, `Spin`, `Axle`,
    /// `Inertia`, `AngDamp`).
    pub chassis: Vec<Vec<i32>>,
    /// FUN_0030CF88: `BrakeCoef`, `HandbrakeCoef`.
    pub brakes: Vec<Vec<i32>>,
    /// FUN_0030D3D8: `Tread`, `Sidewall`, `Compound`.
    pub tires: Vec<Vec<i32>>,
}

/// The stats of one category for the given levels (FUN_0030D5C8 and its siblings): the rows' weights from +0x0C,
/// each scaled by its level's percentage and truncated to a short, summed.
pub fn stats(rows: &[Vec<i32>], levels: &[u8], count: usize) -> Vec<i32> {
    let mut sum = vec![0i32; count];
    for (row, &level) in rows.iter().zip(levels) {
        let pct = row.get(2 + level as usize).copied().unwrap_or(0);
        let f = pct as i16 as f32 / 100.0;
        for (i, s) in sum.iter_mut().enumerate() {
            let w = row.get(6 + i).copied().unwrap_or(0) as i16;
            *s = (*s as i16).wrapping_add((w as f32 * f) as i32 as i16) as i32;
        }
    }
    sum
}

/// The carcfg multipliers +0xD3 (rear wheel friction), +0xD4 (front) and +0xD5 (aero +0x08 / +0x20) at the reset's
/// 100 (the `.carcfg` text has none); the in-race tuner changes them on the built car (`CarSim::set_grip`).
pub const GRIP: [i8; 3] = [100, 100, 100];

/// FUN_002E2300 on the exported tune sets: `stock` with the upgraded fields lerped toward `max`. `levels` are the
/// carcfg's level bytes +0x52..+0x5E (`garage::Upgrades::state`); `bike` is the model's wheel count +0x3814 = 2.
/// The air suspension's `R04` / `R0C` need the tyre diameters, so `CarSim::new` rebuilds them ([`air_depths`]).
pub fn apply(stock: &Value, max: &Value, mods: &Mods, levels: &[u8], bike: bool, grip: [i8; 3]) -> Value {
    let lv = |a: usize, b: usize| levels.get(a..b).unwrap_or(&[]);
    let p = stats(&mods.power, lv(0, 7), 9);
    let t = stats(&mods.trans, lv(7, 9), 4);
    let c = stats(&mods.chassis, lv(9, 11), 10);
    let b = stats(&mods.brakes, lv(11, 12), 2);
    let ti = stats(&mods.tires, lv(12, 13), 3);
    let f = |s: i32| s as f32 / 100.0;

    let mut out = stock.clone();
    let mut mix = |block: Option<&str>, keys: &[&str], k: f32| {
        for key in keys {
            let get = |v: &Value| match block {
                Some(bl) => v.get(bl).and_then(|o| o.get(*key)).cloned(),
                None => v.get(*key).cloned(),
            };
            let (Some(s), Some(m)) = (get(stock), get(max)) else { continue };
            let v = lerp_value(&s, &m, k);
            match block {
                Some(bl) => {
                    if let Some(o) = out.get_mut(bl).and_then(Value::as_object_mut) {
                        o.insert(key.to_string(), v);
                    }
                }
                None => {
                    if let Some(o) = out.as_object_mut() {
                        o.insert(key.to_string(), v);
                    }
                }
            }
        }
    };
    let wheels = |mix: &mut dyn FnMut(Option<&str>, &[&str], f32), keys: &[&str], k: f32| {
        mix(Some("WheelFront"), keys, k);
        mix(Some("WheelBack"), keys, k);
    };
    // Power.
    mix(Some("Engine"), &["MaxHorsePower", "AngInertia"], f(p[0]));
    mix(Some("Engine"), &["IdleRPM", "OptRPM", "MaxRPM"], f(p[1]));
    // `Drag` (p[3]) moves the aero data's +0x28 (0x2E2494), the base class's field, which the car-sim wrapper's aero
    // never reads (it has its own +0x3C / +0x38, FUN_0030BF88): the stat changes nothing.
    mix(Some("Arcade"), &["WheelieAngle", "WheelieRate", "Wheelie", "WheelieLimit", "WheelieDamp", "WheelieBoostAcc", "WheelieBoostDuration"], f(p[4]));
    mix(None, &["WA0", "WA8", "WB0"], f(p[5]));
    mix(Some("Arcade"), &["BurnoutRate", "BurnoutLimit", "BurnoutTurn", "BurnoutTurnRev", "BurnoutLean", "BurnoutGrip"], f(p[5]));
    if !bike {
        mix(Some("Arcade"), &["WobbleAmplitude", "WobbleFrequency"], f(p[7]));
    }
    mix(Some("Nitro"), &["NitroBoostAmount", "NitroBoostExp", "NitroBoostTime"], f(p[6]));
    mix(None, &["WC0"], f(p[8]));
    // Transmission.
    mix(Some("Engine"), &["GCL", "GearChangeThrottle", "EngageRPM"], f(t[0]));
    mix(Some("Trans"), &["GearChangeTime"], f(t[0]));
    mix(Some("Engine"), &["BoostHP", "BoostDuration"], f(t[1]));
    // Brakes.
    wheels(&mut mix, &["BrakeCoef"], f(b[0]));
    if bike {
        mix(Some("Arcade"), &["WobbleAmplitude", "WobbleFrequency"], f(b[0]));
    }
    wheels(&mut mix, &["HandbrakeCoef"], f(b[1]));
    // Chassis.
    wheels(&mut mix, &["SuspensionExtent", "SuspensionLimit", "SuspensionFactor"], f(c[0]));
    wheels(&mut mix, &["SuspensionDampCoef", "SuspensionDampFactor"], f(c[1]));
    mix(Some("Arcade"), &["DriftThrust", "DriftDecay", "Drift"], f(c[2]));
    mix(Some("Arcade"), &["Turn", "TurnLimit", "TurnDamp"], f(c[3]));
    mix(None, &["W94", "W98", "W9C"], f(c[4]));
    mix(None, &["CenterOfMass", "WBC"], f(c[5]));
    mix(Some("Arcade"), &["Spin180", "Reverse180"], f(c[6]));
    mix(Some("AxleFront"), &["TorqueCoef"], f(c[7]));
    mix(Some("AxleBack"), &["TorqueCoef"], f(c[7]));
    mix(None, &["Size", "InertiaBox"], f(c[8]));
    mix(Some("Aero"), &["AngCDamp", "AngVelDamp", "AngVel2Damp"], f(c[9]));
    // Tires.
    mix(None, &["WC8"], f(ti[0]));
    wheels(&mut mix, &["TireDispLimitLat", "TireDispLimitLong", "TireDampCoefLat", "TireDampCoefLong"], f(ti[1]));
    wheels(&mut mix, &["StaticFric", "SlidingFric", "OptimumSlipPercent"], f(ti[2]));
    // The hydraulics and the air suspension's limits and speeds take the upgraded tune whole.
    mix(Some("Hydraulics"), &["H04", "H08", "H0C", "H10", "H14", "H18", "H1C", "H20", "H24", "H28"], 1.0);
    mix(Some("AirRide"), &["R00", "R08", "R14", "R10"], 1.0);
    // The gear ratios take the power and the transmission percentages together.
    mix(Some("Trans"), &["Low", "High", "Reverse", "GearBias"], (p[2] + t[3]) as f32 / 100.0);
    drop(mix);

    // The rounded ones: the nitro count (s16) and the gear count (int, through a short).
    let round = |s: i64, m: i64, k: f32| {
        let v = s as f32 + (m as f32 - s as f32) * k;
        (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i32 as i16 as i64
    };
    for (block, key, k) in [("Nitro", "NitrosMax", f(p[6])), ("Trans", "ManualNumGears", f(t[2]))] {
        let (Some(s), Some(m)) = (stock.get(block).and_then(|o| o.get(key)).and_then(Value::as_i64), max.get(block).and_then(|o| o.get(key)).and_then(Value::as_i64)) else { continue };
        out[block][key] = Value::from(round(s, m, k));
    }
    // The carcfg multipliers.
    let scale = |out: &mut Value, block: &str, key: &str, idx: Option<usize>, g: i8| {
        let k = g as f32 / 100.0;
        let slot = match idx {
            Some(i) => out.get_mut(block).and_then(|o| o.get_mut(key)).and_then(|a| a.get_mut(i)),
            None => out.get_mut(block).and_then(|o| o.get_mut(key)),
        };
        if let Some(v) = slot {
            if let Some(x) = v.as_f64() {
                *v = Value::from((x as f32 * k) as f64);
            }
        }
    };
    for key in ["StaticFric", "SlidingFric"] {
        scale(&mut out, "WheelFront", key, None, grip[1]);
        scale(&mut out, "WheelBack", key, None, grip[0]);
    }
    scale(&mut out, "Aero", "AngCDamp", Some(1), grip[2]);
    scale(&mut out, "Aero", "AngVel2Damp", Some(1), grip[2]);
    out
}

/// The pack's body geometry (root +0xA4, tag 0x7A22F0; car model +0x314), exported by offset: its registration is
/// not found. +0x0C / +0x10 front / rear and +0x24, +0x30 feed [`air_depths`]; +0x1C / +0x20 are the wheel-arch
/// limits of FUN_00301398.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Geometry {
    #[serde(rename = "G0C", default)]
    pub g0c: f32,
    #[serde(rename = "G10", default)]
    pub g10: f32,
    /// +0x14 / +0x18: twice the largest front / rear tyre radius (FUN_002C7478); 0 leaves it to +0x0C / +0x10.
    #[serde(rename = "G14", default)]
    pub g14: f32,
    #[serde(rename = "G18", default)]
    pub g18: f32,
    /// +0x1C / +0x20: the front / rear wheel-arch half widths (FUN_00301398, the tyre offset).
    #[serde(rename = "G1C", default)]
    pub g1c: f32,
    #[serde(rename = "G20", default)]
    pub g20: f32,
    #[serde(rename = "G24", default)]
    pub g24: f32,
    /// +0x28: `g24` for the rear axle (FUN_002C7478).
    #[serde(rename = "G28", default)]
    pub g28: f32,
    /// +0x2C: how far the front wheels' drawn z row leans back to the body's (FUN_002F8580).
    #[serde(rename = "G2C", default)]
    pub g2c: f32,
    #[serde(rename = "G30", default)]
    pub g30: f32,
}

/// FUN_002E2300's air-suspension depths (`R04` front, `R0C` rear): with r half the tyre diameter (model +0x12D8 front
/// / +0x12D0 rear, the carcfg's), min(geometry +0x0C / +0x10 − r, r − (+0x24 + +0x30)) plus the wheel tune's
/// `SuspensionOffset` as the blend left it (the stock tune's: the carcfg's ride height is written afterwards,
/// FUN_002E01F8).
pub fn air_depths(g: &Geometry, diameters: [f32; 2], offsets: [f32; 2]) -> [f32; 2] {
    let depth = |top: f32, d: f32, off: f32| {
        let r = d * 0.5;
        let (a, b) = (top - r, r - (g.g24 + g.g30));
        (if b < a { b } else { a }) + off
    };
    [depth(g.g0c, diameters[0], offsets[0]), depth(g.g10, diameters[1], offsets[1])]
}

/// a + (b − a)·k in f32 for numbers and element-wise for arrays.
fn lerp_value(a: &Value, b: &Value, k: f32) -> Value {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(0.0) as f32, y.as_f64().unwrap_or(0.0) as f32);
            Value::from((x + (y - x) * k) as f64)
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => Value::Array(x.iter().zip(y).map(|(p, q)| lerp_value(p, q, k)).collect()),
        _ => a.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The 350Z's rows (vp_350z_04 pack, vehMods).
    fn mods() -> Mods {
        let row = |cat: i32, n: i32, l: [i32; 4], w: &[i32]| [vec![cat, n], l.to_vec(), w.to_vec()].concat();
        Mods {
            power: vec![
                row(0, 2, [0, 50, 100, 100], &[15, 5, 5, 15, 20, 20, 0, 20, 15]),
                row(0, 2, [0, 50, 100, 100], &[15, 5, 5, 15, 20, 20, 0, 20, 15]),
                row(0, 2, [0, 50, 100, 100], &[15, 5, 5, 15, 20, 20, 0, 20, 15]),
                row(0, 2, [0, 50, 100, 100], &[20, 40, 15, 20, 0, 0, 0, 0, 20]),
                row(0, 2, [0, 50, 100, 100], &[20, 35, 20, 20, 20, 20, 0, 20, 20]),
                row(0, 2, [0, 50, 100, 100], &[15, 10, 20, 15, 20, 20, 0, 20, 15]),
                row(0, 2, [0, 50, 100, 100], &[0, 0, 0, 0, 0, 0, 100, 0, 0]),
            ],
            trans: vec![row(1, 2, [0, 50, 100, 100], &[100, 25, 0, 0]), row(1, 2, [0, 50, 100, 100], &[0, 75, 100, 30])],
            chassis: vec![
                row(3, 2, [0, 50, 100, 100], &[100, 100, 90, 75, 75, 100, 90, 0, 90, 80]),
                row(3, 2, [0, 50, 100, 100], &[0, 0, 10, 25, 25, 0, 10, 100, 10, 20]),
            ],
            brakes: vec![row(2, 2, [0, 50, 100, 100], &[100, 100])],
            tires: vec![row(4, 3, [0, 33, 67, 100], &[100, 100, 100])],
        }
    }

    #[test]
    fn full_upgrades_sum_to_the_whole_way() {
        let m = mods();
        let full = [2u8; 15];
        assert_eq!(stats(&m.power, &full[..7], 9), vec![100, 100, 70, 100, 100, 100, 100, 100, 100]);
        assert_eq!(stats(&m.trans, &full[7..9], 4), vec![100, 100, 100, 30]);
        assert_eq!(stats(&m.chassis, &full[9..11], 10), vec![100; 10]);
        // Level 1 halves each weight, truncated: 15 · 0.5 = 7.
        assert_eq!(stats(&m.power, &[1, 0, 0, 0, 0, 0, 0], 9), vec![7, 2, 2, 7, 10, 10, 0, 10, 7]);
        assert_eq!(stats(&m.tires, &[1], 3), vec![33, 33, 33]);
    }

    #[test]
    fn apply_moves_each_stat_by_its_percentage() {
        let stock = json!({"Engine": {"MaxHorsePower": 100.0, "IdleRPM": 800.0, "GCL": 1.0}, "Trans": {"Low": 2.0, "ManualNumGears": 4},
            "Nitro": {"NitrosMax": 2}, "WheelFront": {"StaticFric": 1.0, "BrakeCoef": 1.0}, "CenterOfMass": [0.0, 0.0, 0.0], "Mass": 1000.0});
        let max = json!({"Engine": {"MaxHorsePower": 200.0, "IdleRPM": 1000.0, "GCL": 3.0}, "Trans": {"Low": 4.0, "ManualNumGears": 6},
            "Nitro": {"NitrosMax": 5}, "WheelFront": {"StaticFric": 2.0, "BrakeCoef": 3.0}, "CenterOfMass": [1.0, 2.0, 3.0], "Mass": 2000.0});
        // Exhaust at level 1 (HP 7 %, gear ratios 2 %), gear kits at level 2 (gear ratios 30 %, gears 100 %), nitrous at
        // level 1 (50 %).
        let mut levels = [0u8; 15];
        levels[0] = 1;
        levels[6] = 1;
        levels[8] = 2;
        let o = apply(&stock, &max, &mods(), &levels, false, GRIP);
        assert_eq!(o["Engine"]["MaxHorsePower"].as_f64().unwrap() as f32, 107.0);
        assert_eq!(o["Engine"]["IdleRPM"].as_f64().unwrap() as f32, 804.0);
        assert_eq!(o["Engine"]["GCL"].as_f64().unwrap() as f32, 1.0);
        assert_eq!(o["Trans"]["Low"].as_f64().unwrap() as f32, 2.0 + 2.0 * 0.32);
        assert_eq!((o["Trans"]["ManualNumGears"].as_i64(), o["Nitro"]["NitrosMax"].as_i64()), (Some(6), Some(4)));
        assert_eq!(o["WheelFront"]["BrakeCoef"].as_f64().unwrap() as f32, 1.0);
        assert_eq!(o["Mass"], stock["Mass"]);
        assert_eq!(apply(&stock, &max, &mods(), &[0; 15], false, GRIP), stock, "no upgrades: the stock tune");
    }

    /// The exported 350Z (out/engine/audio/vehicles, git-ignored; skipped without it): fully upgraded, the horsepower
    /// reaches the upgraded tune while the gear ratios go 70 % (power) + 30 % (gear kits) of the way.
    #[test]
    fn the_350z_fully_upgraded() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio/vehicles/vp_350z_04.physics.json");
        let Ok(text) = mc3_assets::fs::read_to_string(&path) else { return };
        let v: Value = serde_json::from_str(&text).unwrap();
        let mods: Mods = serde_json::from_value(v["Mods"].clone()).unwrap();
        assert_eq!(mods.power.len(), 7);
        let mut levels = [2u8; 15];
        levels[12] = 3;
        let o = apply(&v["Stock"], &v["Max"], &mods, &levels, false, GRIP);
        let hp = |x: &Value| x["Engine"]["MaxHorsePower"].as_f64().unwrap() as f32;
        assert_eq!(hp(&o), hp(&v["Max"]));
        let low = |x: &Value| x["Trans"]["Low"].as_f64().unwrap() as f32;
        assert_eq!(low(&o), low(&v["Stock"]) + (low(&v["Max"]) - low(&v["Stock"])) * 1.0);
        crate::carsim::tune::CarPhysics::load_upgraded(&path, &levels, false).unwrap();
    }

    #[test]
    fn air_depths_take_the_tighter_limit() {
        let g = Geometry { g0c: 0.41, g10: 0.48, g14: 0.0, g18: 0.0, g1c: 0.13, g20: 0.11, g24: 0.26, g28: 0.26, g2c: 0.2, g30: 0.01 };
        // Front r 0.3: min(0.11, 0.03) + 0.05; rear r 0.35: min(0.13, 0.08) − 0.02.
        let d = air_depths(&g, [0.6, 0.7], [0.05, -0.02]);
        assert!((d[0] - 0.08).abs() < 1e-6 && (d[1] - 0.06).abs() < 1e-6, "{d:?}");
    }
}

//! The movies' figures: the performance bars (FUN_0032F0A0), the panel beside the performance parts (FUN_0032F6C8)
//! and the Auto Upgrade table (FUN_0032DD20 / FUN_0032E710). customisation.md "Performance figures".
use super::*;
use crate::carsim::upgrade::{self, Mods};
use serde_json::Value as Json;

/// FUN_0032F0A0 compares the name +0xDF with these five: their bars have no range.
const NO_RANGE: [&str; 5] = ["vp_cl55_amg_04", "vp_sl55_amg_04", "vp_g55_amg_03", "vp_d_cls55_05", "vp_d_gt750_04"];

/// FUN_00327A28: the config's (category, item) of a menu's name.
pub(super) fn part(id: &str) -> Option<(usize, usize)> {
    Some(match id {
        "Exhaust_Level" => (0, 0),
        "Headers" => (0, 1),
        "Intake" => (0, 2),
        "Turbo" => (0, 3),
        "Engine_Upgrade" => (0, 4),
        "Computer" => (0, 5),
        "Nitrous_Level" => (0, 6),
        "Clutch" => (1, 0),
        "Gear_Kits" => (1, 1),
        "Suspension_Level" => (2, 0),
        "Sway_Bars" => (2, 1),
        "Brake" => (3, 0),
        "Tires_Type" => (4, 0),
        "Airbags" => (5, 0),
        "Hydraulics" => (5, 1),
        _ => return None,
    })
}

/// The performance shop's entered menus' names (garage +0x1C8 ..) and the highlighted row's (empty for a level).
pub(super) fn menus(p: &flash::Player) -> (Vec<String>, String) {
    let n = |k: &str| p.get_global(k).int();
    let row = |array: &str, i: i32| if i < 1 { String::new() } else { paint::entry(p, array, i) };
    let first = n("choice1");
    if first < 1 {
        return (Vec::new(), row("UpgradeTypesNames", n("selected1")));
    }
    let mut entered = vec![row("UpgradeTypesNames", first)];
    let list = match entered[0].as_str() {
        "Power_Engine" => "PowerUpgradeNames",
        "Transmission" => "TransmissionUpgradeNames",
        "Chassis" => "ChassisUpgradeNames",
        _ => return (entered, String::new()),
    };
    let second = n("choice2");
    if second < 1 {
        return (entered, row(list, n("selected2")));
    }
    entered.push(row(list, second));
    (entered, String::new())
}

/// A vehicle's stock and fully upgraded tunes with its `vehicle.lst` record.
pub(super) struct Figures {
    stock: Json,
    max: Json,
    mods: Mods,
    /// The record's `Handling` of `PerformanceBase` and `PerformanceFull` (bytes +0x17 and +0x1A over 255).
    handling: [f32; 2],
    ranged: bool,
    bike: bool,
}

impl Figures {
    pub fn load(app: &App, model: &str) -> Option<Figures> {
        let path = audio_root(&app.args).join("vehicles").join(format!("{model}.physics.json"));
        let v: Json = serde_json::from_slice(&mc3_assets::overlay::read(path).ok()?).ok()?;
        let t = &app.career.as_ref()?.t;
        let rec = t.vehicle_recs.get(usize::try_from(t.vehicle(model)).ok()?)?;
        Figures::new(&v, rec, model)
    }

    fn new(v: &Json, rec: &career::VehicleRec, model: &str) -> Option<Figures> {
        // Two wheels (the vehicle model's +0x3814): every motorcycle class.
        let bike = rec.bike();
        Some(Figures {
            stock: v.get("Stock")?.clone(),
            max: v.get("Max")?.clone(),
            mods: serde_json::from_value(v.get("Mods")?.clone()).ok()?,
            handling: [rec.base[2], rec.full[2]].map(|b| b as f32 / 255.0),
            // Not the special classes (FUN_004B2178), nor group D (FUN_004B2210) unless a motorcycle.
            ranged: !matches!(rec.class, 9 | 10) && (rec.group != 3 || bike) && !NO_RANGE.contains(&model),
            bike,
        })
    }

    fn tune(&self, levels: &[u8; 15]) -> Json {
        upgrade::apply(&self.stock, &self.max, &self.mods, levels, self.bike, upgrade::GRIP)
    }

    /// FUN_0032F0A0: per bar {value, max, min}.
    fn bars(&self, tune: &Json, levels: &[u8; 15]) -> [[f32; 3]; 3] {
        let f = |v: &Json, a: &str, b: &str| v[a][b].as_f64().unwrap_or(0.0) as f32;
        let accel = |v: &Json| {
            let mass = v["Mass"].as_f64().unwrap_or(1.0) as f32;
            ((1.0 - (1.58 - f(v, "Engine", "MaxHorsePower") / mass) / 1.301) + 0.1) * 0.909_090_9 * 100.0
        };
        let speed = |v: &Json| ((1.0 - (248.0 - f(v, "Trans", "High")) / 113.0) + 0.25) * 0.8 * 100.0;
        // The suspension, sway bar and tire levels.
        let steps = (levels[9] as f32 + levels[10] as f32 + levels[12] as f32) * 0.1425;
        let [low, high] = self.handling.map(|h| h * 100.0);
        let handling = low + (high - low) * steps.clamp(0.0, 1.0);
        let range = |v: f32, max: f32, min: f32| if self.ranged { [v, max, min] } else { [v; 3] };
        [
            range(accel(tune), accel(&self.max), accel(&self.stock)),
            range(speed(tune), speed(&self.max), speed(&self.stock)),
            range(handling, high, low),
        ]
    }

    pub fn write_bars(&self, p: &mut flash::Player, levels: &[u8; 15]) {
        self.write(p, &self.tune(levels), levels);
    }

    fn write(&self, p: &mut flash::Player, tune: &Json, levels: &[u8; 15]) {
        for (name, values) in ["One", "Two", "Three"].into_iter().zip(self.bars(tune, levels)) {
            for (suffix, v) in ["", "Max", "Min"].into_iter().zip(values) {
                p.set_global(&format!("ValueBar{name}{suffix}"), Value::Float(v));
            }
        }
    }

    /// FUN_0032F6C8: the bars with the part's own figures under them, for the entered menus.
    fn panel(&self, p: &mut flash::Player, strings: &crate::strings::Strings, levels: &[u8; 15], entered: &[String]) {
        let tune = self.tune(levels);
        self.write(p, &tune, levels);
        let f = |a: &str, b: &str| tune[a][b].as_f64().unwrap_or(0.0) as f32;
        let text = |id: &str| strings.lookup(id).unwrap_or_default().to_owned();
        p.set_global("stringtwo", Value::Str(text("topspeed")));
        p.set_global("ValueTwo", Value::Int(f("Trans", "High") as i32));
        let menu = |i: usize| entered.get(i).map_or("", String::as_str);
        let one = match (menu(0), menu(1)) {
            ("Power_Engine", "Nitrous_Level") => Some(format!("{}: {}", text("numNitrous"), f("Nitro", "NitrosMax") as i32)),
            ("Transmission", "Clutch") => Some(format!("{}: {}", text("shifttime"), flash::fixed(f("Engine", "GCL"), 2))),
            ("Chassis", "Suspension_Level") => Some(format!("{}: {}", text("springRate"), flash::fixed(f("WheelFront", "SuspensionExtent"), 3))),
            ("Chassis", "Sway_Bars") => Some(format!("{}: {}", text("axleTorque"), flash::fixed(f("AxleFront", "TorqueCoef"), 3))),
            ("Tires_Type", _) => Some(format!("{}: {}", text("tireFrictionCoef"), flash::fixed(f("WheelFront", "StaticFric"), 3))),
            ("Brake", _) => Some(format!("{}: {}", text("brakeCoef"), flash::fixed(f("WheelFront", "BrakeCoef"), 3))),
            _ => None,
        };
        let mut mode = 1 + one.is_some() as i32;
        if let Some(one) = one {
            p.set_global("stringone", Value::Str(one));
        }
        if menu(1) == "Suspension_Level" {
            mode = 3;
            let two = format!("{}: {}", text("shockStiffness"), flash::fixed(f("WheelFront", "SuspensionDampCoef"), 3));
            p.set_global("stringTwo", Value::Str(two));
        }
        p.set_global("DisplayPerformance", Value::Int(mode));
        p.set_global("updateperformance", Value::Int(1));
    }
}

/// The performance shop's state between frames.
#[derive(Default)]
pub(super) struct Panel {
    figures: Option<Figures>,
    key: Option<(Vec<String>, String, [u8; 15])>,
    /// Auto Upgrade was highlighted on the last frame.
    summary: bool,
}

impl Panel {
    pub fn new(figures: Option<Figures>) -> Panel {
        Panel { figures, ..Default::default() }
    }

    /// FUN_00330A70 / FUN_0032F6C8: the highlighted level of the entered part's menu is tried on the car.
    pub fn sync(&mut self, p: &mut flash::Player, strings: &crate::strings::Strings, cfg: &Upgrades) {
        let Some(figures) = &self.figures else { return };
        let (entered, row) = menus(p);
        let mut shown = cfg.clone();
        if let Some((cat, item)) = entered.last().and_then(|id| part(id)) {
            let i = p.get_global(&format!("selected{}", entered.len() + 1)).int() - 1;
            if let Ok(level) = u8::try_from(i) {
                // The Airbags menu's rows are patterns of one part (0x330D3C).
                shown.set_level(cat, item, if (cat, item) == (5, 0) { level.min(1) } else { level });
            }
        }
        let key = (entered, row, shown.state);
        if self.key.as_ref() == Some(&key) {
            return;
        }
        // FUN_00330A70 (DAT_006179B7..B9): on a new row or menu, the list behind the row opens on the fitted level.
        if self.key.as_ref().is_none_or(|k| (&k.0, &k.1) != (&key.0, &key.1)) {
            let row = part(&key.1).map_or(0, |(cat, item)| i32::from(shown.level(cat, item)));
            p.set_global(&format!("selected{}", key.0.len() + 2), Value::Int(row + 1));
        }
        figures.panel(p, strings, &shown.state, &key.0);
        // The highlighted part's fitted level, drawn on its icon.
        match part(&key.1) {
            Some((cat, item)) if cat != 5 => {
                p.set_global("Levelupgrade", Value::Int(shown.level(cat, item).into()));
                p.set_global("DisplayUpgrade", Value::Int(1));
            }
            Some(_) => p.set_global("DisplayUpgrade", Value::Int(0)),
            None if matches!(key.1.as_str(), "Power_Engine" | "Transmission" | "Chassis" | "autoupgrade") => {
                p.set_global("DisplayUpgrade", Value::Int(0));
            }
            None => {}
        }
        self.key = Some(key);
    }

    /// An installation: the figures are written again.
    pub fn refresh(&mut self) {
        self.key = None;
        self.summary = false;
    }
}

/// The movie's names of the performance parts (FUN_0032DAC0), in the config's order.
const PARTS: [(usize, usize, &str, &str); 13] = [
    (0, 0, "Exhaust", "Exhaust_Level"),
    (0, 1, "Header", "Headers"),
    (0, 2, "Intake", "Intake"),
    (0, 3, "Turbo", "Turbo"),
    (0, 4, "Engine", "Engine_Upgrade"),
    (0, 5, "CPU", "Computer"),
    (0, 6, "Nitrous", "Nitrous_Level"),
    (1, 0, "Clutch", "Clutch"),
    (1, 1, "GearKits", "Gear_Kits"),
    (2, 0, "Suspension", "Suspension_Level"),
    (2, 1, "SwayBars", "Sway_Bars"),
    (3, 0, "Brakes", "Brake"),
    (4, 0, "Tires", "Tires_Type"),
];

/// FUN_0032B5F8 / FUN_0032DD20: the names some classes give a part; `class` is the vehicle record's.
pub(super) fn class_name(id: &str, class: i32, bike: bool) -> &str {
    match id {
        "Turbo" if class != 0 => "SuperCharger",
        "Computer" if bike => "JetKit",
        _ => id,
    }
}

impl App {
    /// FUN_0032E710's preview while Auto Upgrade is highlighted: the table, the price and `showsummary`.
    pub(super) fn auto_summary(&mut self, s: &mut Screen) {
        let (entered, row) = menus(&s.player);
        let on = entered.is_empty() && row == "autoupgrade";
        if !on || (s.panel.summary && s.player.get_global("showsummary").int() != 0) {
            s.panel.summary = on;
            return;
        }
        s.panel.summary = true;
        let Some((quote, cfg)) = self.auto_quote(s) else { return };
        let strings = &self.game.strings;
        let (class, bike) = self.shown_class(s);
        let p = &mut s.player;
        p.set_global("txtSummary_performance", Value::Str(strings.get("G_Performance").into()));
        p.set_global("txtSummary_notapplicable", Value::Str(strings.get("ST_Unavailable").into()));
        for (cat, item, name, id) in PARTS {
            p.set_global(&format!("Names{name}"), Value::Str(strings.get(class_name(id, class, bike)).into()));
            // Level 4 hides a mark: the current one without a price list, the red one with nothing to buy.
            let (now, then) = (s.cfg.level(cat, item), cfg.level(cat, item));
            let now = if s.prices.len(cat, item) < 1 { 4 } else { now };
            p.set_global(&format!("CurrentLevel{name}"), Value::Int(now.into()));
            p.set_global(&format!("MaxLevel{name}"), Value::Int(if then > s.cfg.level(cat, item) { then.into() } else { 4 }));
        }
        if quote.count == 0 {
            p.set_global("txtUpgrade", Value::Str(strings.get("NoAutoUpgradeAvailable").into()));
            p.set_global("showsummary", Value::Int(2));
        } else {
            let text = format!("{} {} {} ${}.00?", strings.get("AutoUpgradeVerify"), quote.count, strings.get("partsFor"), quote.cost);
            p.set_global("Description", Value::Str(text));
            p.set_global("showsummary", Value::Int(1));
        }
        log::info!("garage auto preview {quote:?}");
    }

    fn auto_quote(&self, s: &Screen) -> Option<(AutoUpgrade, Upgrades)> {
        let money = self.career.as_ref()?.kb.money;
        let vp = sound::vp_name(self.args.car.as_deref()?);
        let (q, cfg, ..) = s.auto(self.game.save.as_ref()?.car_record(&vp), money);
        Some((q, cfg))
    }

    /// The movie's Yes (`autoupgrade` = 1): FUN_0032E710 for real, its message, then the preview again.
    pub(super) fn auto_buy(&mut self, s: &mut Screen) {
        s.player.set_global("autoupgrade", Value::Int(0));
        let Some((quote, _)) = self.auto_quote(s) else { return };
        let done = quote.count > 0 && self.apply_garage_sale(s, Some(quote)).is_some();
        let cost = if done { quote.cost } else { 0 };
        let text = format!("{} ${cost}.00", self.game.strings.get("AutoUpgradeDone"));
        s.player.set_global("txtUpgrade", Value::Str(text));
        s.panel.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figures(model: &str) -> Option<Figures> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
        let v = mc3_assets::fs::read(root.join(format!("engine/audio/vehicles/{model}.physics.json"))).ok()?;
        let list = mc3_assets::fs::read(root.join("assets/tune/vehicle/vehicle.lst")).ok()?;
        let list = String::from_utf8_lossy(&list);
        let i = list
            .lines()
            .filter_map(|l| l.trim().strip_prefix("Name"))
            .map(str::trim)
            .filter(|n| n.starts_with("vp_"))
            .position(|n| n == model)?;
        Figures::new(&serde_json::from_slice(&v).ok()?, career::vehicle_recs(&list).get(i)?, model)
    }

    // The PS2's own figures, read off the Scion's Buy Vehicles screen and its Turbo menu.
    #[test]
    fn the_scions_bars_match_the_game() {
        let Some(f) = figures("vp_d_scion_tc_05") else { return };
        let shown = |levels: [u8; 15]| f.bars(&f.tune(&levels), &levels);
        let tenth = |v: f32| (v * 10.0) as i32;
        let stock = shown([0; 15]);
        assert_eq!([tenth(stock[0][0]), tenth(stock[1][0])], [136, 207]);
        assert!(stock.iter().all(|[v, max, min]| v == min && max > min));
        let mut cfg = Upgrades::default();
        cfg.set_level(0, 3, 1);
        let turbo = shown(cfg.state);
        assert_eq!([tenth(turbo[0][0]), tenth(turbo[1][0])], [146, 227]);
        assert_eq!(turbo[2], stock[2]);
    }

    #[test]
    fn class_names() {
        assert_eq!(class_name("Turbo", 0, false), "Turbo");
        assert_eq!(class_name("Turbo", 4, false), "SuperCharger");
        assert_eq!(class_name("Computer", 5, true), "JetKit");
        assert_eq!(class_name("Computer", 4, false), "Computer");
    }
}

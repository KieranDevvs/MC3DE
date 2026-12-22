//! Resolve the movie's part names against the exported 24-entry vehicle tables.
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::*;

#[derive(Clone)]
struct Part {
    kind: usize,
    row: usize,
    mesh: u8,
    name: String,
    status: String,
    price: i32,
    available: bool,
}

pub(super) struct Catalog {
    parts: Vec<Part>,
    current: [u8; KINDS.len()],
    scoop: ScoopRule,
    preview: Option<(usize, u8)>,
    wheels: [Vec<Option<WheelItem>>; 2],
    pending_wheel: Option<WheelItem>,
    bike: bool,
    fitment: crate::garage::Fitment,
    dimensions: Option<crate::garage::Fitment>,
    /// The entered menus and the highlighted row the next list was last set for.
    opened: Option<[i32; 6]>,
    /// The Dimensions menu, value list and highlighted row, and the fitment, `sync_dimensions` last wrote for.
    synced: Option<([i32; 3], crate::garage::Fitment)>,
}

/// A part menu of the Visual Shop (FUN_0032BDD0: the menu picks the movie's arrays and the config slot).
struct Kind {
    /// The row of `BodyUpgradeNames`, and the row of its submenu when it has one.
    menu: &'static str,
    sub: i32,
    /// `BodyUpgrade<arrays>Names` / `Status` / `Price`.
    arrays: &'static str,
    /// The config field. The first six are `Body::KEYS`, the others `Fitment::ACCESSORIES`.
    key: &'static str,
    /// The slot's bits in the car record (customisation.md). 0: single bits of set 0 ([`owned_bit`]).
    owned: u16,
}

impl Kind {
    fn arrays(&self) -> String {
        format!("{}{}", if self.key == RIDER { "Rider" } else { "BodyUpgrade" }, self.arrays)
    }
}

const fn kind(menu: &'static str, sub: i32, arrays: &'static str, key: &'static str, owned: u16) -> Kind {
    Kind { menu, sub, arrays, key, owned }
}

const KINDS: [Kind; 29] = [
    kind("Front Bumper", 0, "FrontBumper", "FrontBumperIdx", 0x18E),
    kind("Rear Bumpers", 0, "RearBumper", "RearBumperIdx", 0x191),
    kind("Side Parts", 0, "SideSkirt", "SideSkirtIdx", 0x194),
    kind("Spoiler", 0, "Spoiler", "SpoilerIdx", 0x19D),
    kind("Hoods", 1, "HoodStyle", "HoodIdx", 0x197),
    kind("Tail Lights", 1, "TaillightsStyle", "TaillightGeomIdx", 0x1A0),
    kind("Wheelie Bar", 0, "WheelieBar", "WheelieBarIdx", 0x1A4),
    kind("Chop Top", 0, "ChopTop", "BodyIdx", 0x1A3),
    kind("OneShotKit", 0, "OneShotKit", "OneShotKitIdx", 0x1A5),
    kind("MudFlaps", 0, "MudFlap", "OneShotKitIdx", 0x1A5),
    kind("BrushGuard", 0, "BrushGuard", "BrushGuardIdx", 0x1A6),
    kind("FrontGrill", 0, "FrontGrill", "FrontGrillIdx", 0x1B1),
    kind("Louvers", 0, "Louvers", "FrontGrillIdx", 0x1B1),
    kind("Hoods", 2, "HoodMaterial", "CarbonFiberHood", 0),
    kind("Tail Lights", 2, "TaillightsMaterial", "TaillightMaterialIdx", 0),
    kind("Exhaust", 0, "ExhaustTips", EXHAUST, 0x1A7),
    // The bikes' own menu over the taillights' arrays and slot (jump table 0x64F690, entry 131).
    kind("Exhaust_material", 0, "TaillightsMaterial", "TaillightMaterialIdx", 0),
    rider("CJ"), rider("Enzo"), rider("Gomez"), rider("Kioshi"), rider("Lil"), rider("Malik"),
    rider("Mary"), rider("Mike"), rider("Ron"), rider("Vito"), rider("Cop"), rider("Starter"),
];
/// A group of the Rider menu (slot 0x30, arrays `Rider<group>..`). Riders are free and have no record bits: the slot's
/// size in FUN_004AF0D8 is 0.
const fn rider(group: &'static str) -> Kind {
    kind(group, 0, group, RIDER, 0)
}
const RIDER: &str = "RiderIdx";
/// The Exhaust menu's part index is its record bit: a rear tip (`ExhaustRear`), then the side exhausts
/// (`ExhaustSide`) after the `customexhausts` names (FUN_004AE5E0 case 10).
const EXHAUST: &str = "ExhaustSide";

/// How the Hoods and Exhaust menus fit their parts. A scoop's part index here is its record bit: the hood count + the kit 0..4.
#[derive(Clone, Copy)]
struct ScoopRule {
    hoods: u8,
    /// The turbo level (config +0x55), the size a kit is fitted at.
    turbo: u8,
    /// The `customexhausts` count, for the Exhaust menu.
    tips: u8,
}

/// The Hoods row of `KINDS` and `Body::KEYS`.
const HOOD: usize = 4;
/// `BlowerIdx` in `Fitment::ACCESSORIES`.
const BLOWER: usize = 2;

impl ScoopRule {
    /// The menu's index for a fitted hood and blower (FUN_00327D08).
    fn shown(self, hood: u8, blower: u8) -> u8 {
        if blower > 1 { self.hoods + (blower - 2) % crate::garage::SCOOPS } else { hood }
    }

    /// FUN_0032AC58: a scoop goes on the `mhd1` hood, list entry 1; any other hood takes the scoop off.
    fn fit(self, fitted: u8, index: u8) -> (u8, u8) {
        if index < self.hoods {
            (index, 0)
        } else if self.turbo > 2 {
            (1, fitted)
        } else {
            (1, crate::garage::scoop_level(2 + index - self.hoods, self.turbo))
        }
    }
}

/// The menu's submenu array and the kinds under it.
fn submenu(menu: &str) -> Option<&'static str> {
    match menu {
        "Hoods" => Some("BodyUpgradeHoodNames"),
        "Tail Lights" => Some("BodyUpgradeTaillightsNames"),
        _ => None,
    }
}

/// The entered row of the shop's first list.
fn top(p: &flash::Player) -> String {
    usize::try_from(p.get_global("choice1").int() - 1).map_or_else(|_| String::new(), |i| entry(p, "UpgradeTypesNames", i).text())
}

/// The Wheels menu is up. It is the only row on 27 cars, so its place is not fixed.
pub(super) fn in_wheels(p: &flash::Player) -> bool {
    top(p) == "Wheels"
}

/// The status array of the list behind the highlighted row, `depth` menus deep (FUN_0032BDD0).
fn next_list(p: &flash::Player, depth: i32) -> Option<String> {
    let name = |key: &str, field: &str| Some(entry(p, key, usize::try_from(p.get_global(field).int() - 1).ok()?).text());
    let kind = match depth {
        0 => find_kind(&name("UpgradeTypesNames", "selected1").filter(|n| n == "Exhaust_material")?, 0)?,
        1 => match top(p).as_str() {
            "Wheels" => return Some(WheelKind::parse(&name("WheelUpgradesNames", "selected2")?)?.status().into()),
            "Rider" => find_kind(&name("RiderNames", "selected2")?, 0)?,
            "Body Upgrades" => find_kind(&name("BodyUpgradeNames", "selected2")?, 0)?,
            _ => return None,
        },
        2 if top(p) == "Body Upgrades" => find_kind(&name("BodyUpgradeNames", "choice2")?, p.get_global("selected3").int())?,
        _ => return None,
    };
    Some(format!("{}Status", KINDS[kind].arrays()))
}

/// FUN_003311A8 / FUN_0032A710: when the highlighted row or the entered menu changes, the list behind it is set to the
/// fitted part's row, or to the first.
fn open_on_fitted(p: &mut flash::Player, opened: &mut Option<[i32; 6]>, fit: Option<&crate::garage::Fitment>) {
    let n = |k: String| p.get_global(&k).int();
    let choices: [i32; 5] = std::array::from_fn(|i| n(format!("choice{}", i + 1)));
    let depth = choices.iter().take_while(|&&c| c > 0).count() as i32;
    let mut now = [n(format!("selected{}", depth + 1)); 6];
    now[1..].copy_from_slice(&choices);
    if depth > 4 || opened.replace(now) == Some(now) {
        return;
    }
    let dimension = fit.filter(|_| depth == 2 && top(p) == "Wheels").map(|fit| dimension_row(p, fit));
    let row = dimension.unwrap_or_else(|| next_list(p, depth).and_then(|key| {
        let Value::Object(o) = p.get_global(&key) else { return None };
        let len = p.get(o, "length").int().clamp(0, 200);
        (1..=len).find(|&row| paint::entry(p, &key, row) == "4")
    }));
    p.set_global(&format!("selected{}", depth + 2), Value::Int(row.unwrap_or(1)));
}

/// FUN_003312D0 cases 0x28..0x2A and 0x2D: a dimension's values open on the fitted one, the front axle's under
/// Front-Rear and Front Dimensions (ids 0x25 / 0x26), the rear's under Rear (FUN_004AF280 slots 0x18, 0x19, 0x1A,
/// 0x1F: config +0x16, +0x18, +0x14, +0x12 per axle; a profile of −1 reads `Profile_4`).
fn dimension_row(p: &flash::Player, fit: &crate::garage::Fitment) -> Option<i32> {
    let name = |key: &str, field: &str| paint::entry(p, key, p.get_global(field).int());
    let axle = match name("WheelUpgradesNames", "choice2").as_str() {
        "Front-Rear Dimensions" | "Front Dimensions" => 0,
        "Rear Dimensions" => 1,
        _ => return None,
    };
    let category = name("WheelDimensionNames", "selected3");
    let key = dimension_key(&category)?;
    let names = format!("{key}Names");
    let Value::Object(o) = p.get_global(&names) else { return None };
    let len = p.get(o, "length").int().clamp(0, 200);
    (1..=len).find(|&row| dimension(&paint::entry(p, &names, row), &category).is_some_and(|(base, value)| {
        let fitted = fit.dimensions[base + axle];
        value == if base == 8 && fitted == 255 { 4 } else { fitted }
    }))
}

fn find_kind(menu: &str, sub: i32) -> Option<usize> {
    KINDS.iter().position(|k| k.menu == menu && k.sub == sub)
}

/// The part the car came with: index 0, or the Exhaust menu's first row (the car's own tip or side exhaust). The
/// taillight material (slot 0x14) is owned through its record bits alone (FUN_0032A098).
fn is_stock(kind: &Kind, row: usize, mesh: u8) -> bool {
    match kind.key {
        EXHAUST => row == 0,
        "TaillightMaterialIdx" => false,
        _ => mesh == 0,
    }
}

/// The part's byte and bit in the car record (FUN_00327D08). The materials have single bits: the carbon hood 0x0E, the
/// taillights' normal 0x1A, carbon 0x10 and chrome 0x0F.
fn owned_bit(kind: &Kind, mesh: u8) -> (u16, u8) {
    let (base, bit) = match (kind.key, mesh) {
        ("CarbonFiberHood", _) => (0x1B6, 0x0E),
        ("TaillightMaterialIdx", 0) => (0x1B6, 0x1A),
        ("TaillightMaterialIdx", 1) => (0x1B6, 0x10),
        ("TaillightMaterialIdx", _) => (0x1B6, 0x0F),
        _ => (kind.owned, u16::from(mesh)),
    };
    (base + bit / 8, 1 << (bit % 8))
}

/// `customriders`: each group's name and count, its riders named `<name>_<n>` in record order.
fn rider_names(text: &str) -> Vec<String> {
    wheel_names(text, "riders").chunks_exact(2)
        .flat_map(|g| (0..g[1].parse().unwrap_or(0)).map(|n: u8| format!("{}_{n}", g[0])))
        .collect()
}

/// The list index of a row's part name: a node of the model, or the fixed names of the material switches.
fn part_index(node: impl Fn(&str, &str) -> Option<u8>, hoods: u8, tips: &[String], riders: &[String], key: &str, row: usize, name: &str) -> Option<u8> {
    match name {
        // The movie's scoop names stop before the size digit.
        _ if key == "HoodIdx" && name.starts_with("mscp") =>
            Some(hoods + node("BlowerIdx", &format!("{name}0"))?.checked_sub(2)?),
        "normal_hood" | "normal_taillights" => Some(0),
        "carbon_hood" | "carbon_taillights" => Some(1),
        "chrome_taillights" => Some(2),
        _ if key == EXHAUST => tips.iter().position(|t| t.eq_ignore_ascii_case(name))
            .or_else(|| Some(tips.len() + usize::from(node(key, name)?)))
            .and_then(|n| u8::try_from(n).ok()),
        _ if key == RIDER => riders.iter().position(|r| r.eq_ignore_ascii_case(name)).and_then(|n| u8::try_from(n).ok()),
        _ if row == 0 => Some(0),
        _ => node(key, name),
    }
}

/// Puts a part into a configuration; `fitment` supplies the rest of its accessory bytes.
fn choose(body: &mut Body, mut fitment: crate::garage::Fitment, scoop: ScoopRule, kind: usize, mesh: u8) {
    if kind == HOOD {
        let (hood, blower) = scoop.fit(fitment.accessories[BLOWER], mesh);
        fitment.accessories[BLOWER] = blower;
        body.fitment = Some(fitment);
        return body.choose(kind, hood);
    }
    if kind < Body::KEYS.len() {
        return body.choose(kind, mesh);
    }
    let side = mesh.checked_sub(scoop.tips);
    for ((key, _), v) in crate::garage::Fitment::ACCESSORIES.iter().zip(&mut fitment.accessories) {
        match (KINDS[kind].key, *key, side) {
            (EXHAUST, "UseSideExhaust", _) => *v = u8::from(side.is_some()),
            (EXHAUST, "ExhaustSide", Some(n)) => *v = n,
            (EXHAUST, "ExhaustRear", None) => *v = mesh,
            (EXHAUST, ..) => {}
            (part, key, _) if part == key => *v = mesh,
            _ => {}
        }
    }
    body.fitment = Some(fitment);
}

fn fitment_of(body: &Body, cfg: &mc3_assets::tune::Tune) -> crate::garage::Fitment {
    body.fitment.unwrap_or_else(|| {
        let mut config = crate::carconfig::default_config(&mut 0);
        crate::carconfig::apply_carcfg(&mut config, cfg);
        crate::garage::Fitment::read(&config)
    })
}

/// The level highlighted in the mechanic's Turbo menu (FUN_00330A70 writes it into the shown car).
pub(super) fn turbo_row(p: &flash::Player) -> Option<u8> {
    let n = |k: &str| p.get_global(k).int();
    let menu = usize::try_from(n("choice2") - 1).ok()?;
    (n("choice1") == 1 && entry(p, "PowerUpgradeNames", menu).text() == "Turbo").then_some(())?;
    u8::try_from(n("selected3") - 1).ok()
}

/// The level highlighted in the mechanic's Brakes menu, which has no list of parts.
pub(super) fn brake_row(p: &flash::Player) -> Option<u8> {
    let n = |k: &str| p.get_global(k).int();
    (n("choice1") == 5).then_some(())?;
    u8::try_from(n("selected2") - 1).ok()
}

fn entry(p: &flash::Player, key: &str, i: usize) -> Value {
    if let Value::Object(o) = p.get_global(key) {
        p.get(o, &i.to_string())
    } else {
        Value::Undefined
    }
}

/// The career rule's part name (FUN_00329B20 by slot). Empty: the whole list is open.
fn rule(key: &str) -> &'static str {
    match key {
        "FrontBumperIdx" => "frontbumper",
        "RearBumperIdx" => "rearbumper",
        "SideSkirtIdx" => "skirt",
        "SpoilerIdx" => "spoiler",
        "HoodIdx" => "hood",
        "TaillightGeomIdx" => "taillight",
        "FrontGrillIdx" => "frontgrill",
        EXHAUST => "exhaust",
        _ => "",
    }
}

impl Catalog {
    pub(super) fn new(app: &App, p: &mut flash::Player) -> Option<Self> {
        let car = app.game.car.as_ref()?;
        let cfg = crate::player_carcfg(&app.args)?;
        let body = app.args.body;
        let value = |key| body.value(key, Some(&cfg)) as u8;
        let tips: Vec<String> = app.game.tune_dir.as_deref()
            .and_then(|dir| mc3_assets::overlay::read_to_string(std::path::Path::new(dir).join("vehicle/customdata/customexhausts.txt")).ok())
            .map_or_else(Vec::new, |text| wheel_names(&text, "exhausts").into_iter().map(str::to_string).collect());
        let riders = app.game.tune_dir.as_deref()
            .and_then(|dir| mc3_assets::overlay::read_to_string(std::path::Path::new(dir).join("vehicle/customdata/customriders.txt")).ok())
            .map_or_else(Vec::new, |text| rider_names(&text));
        let scoop = ScoopRule {
            tips: tips.len() as u8,
            hoods: car.body_count("HoodIdx"),
            turbo: crate::installed_parts(app.args.performance, Some(&cfg))[3],
        };
        let mut current = KINDS.map(|k| match k.key {
            EXHAUST if value("UseSideExhaust") == 0 => value("ExhaustRear"),
            EXHAUST => scoop.tips + value(EXHAUST),
            key => value(key),
        });
        current[HOOD] = scoop.shown(current[HOOD], value("BlowerIdx"));
        let record = app.args.car.as_deref()
            .and_then(|car| Some(app.game.save.as_ref()?.car_record(&sound::vp_name(car))))
            .unwrap_or_default();
        let unlocks = app.visual_unlocks();
        let menus: Vec<String> = ["UpgradeTypesNames", "BodyUpgradeNames", "RiderNames"].iter()
            .flat_map(|list| (0..24).map(|i| entry(p, list, i).text()).take_while(|n| !n.is_empty()).collect::<Vec<_>>())
            .collect();
        for (i, group) in menus.iter().filter(|m| KINDS.iter().any(|k| k.key == RIDER && k.menu == *m)).enumerate() {
            p.set_global_elem("RiderStatus", i, Value::Int(if unlocks.rider_group(group) { 1 } else { 5 }));
        }
        let mut parts = Vec::new();
        for (kind, k) in KINDS.iter().enumerate() {
            // One-shot kits, grilles and the taillight material each serve two menus; a movie lists one of them.
            if !menus.iter().any(|m| m == k.menu) {
                continue;
            }
            let base = k.arrays();
            let status = format!("{base}Status");
            let names = format!("{base}Names");
            let prices = format!("{base}Price");
            let Value::Object(array) = p.get_global(&names) else {
                continue;
            };
            let len = p.get(array, "length").int().clamp(0, 24) as usize;
            let share = if k.key == RIDER { unlocks.rider_skins() } else { unlocks.part(rule(k.key)) };
            let open = unlocks::open_rows(len, share);
            for row in 0..len {
                let name = entry(p, &names, row).text();
                let mesh = part_index(|k, n| car.body_index(k, n), scoop.hoods, &tips, &riders, k.key, row, &name)
                    .filter(|&m| k.key != EXHAUST || m >= scoop.tips || car.has_outlets());
                let Some(mesh) = mesh else {
                    p.set_global_elem(&status, row, Value::Int(0));
                    continue;
                };
                if k.key == RIDER {
                    // FUN_0032A098 marks no rider as fitted: 1 open, 5 shut.
                    let available = row < open && unlocks.rider_group(k.menu);
                    p.set_global_elem(&status, row, Value::Int(if row < open { 1 } else { 5 }));
                    parts.push(Part { kind, row, mesh, name, status: status.clone(), price: 0, available });
                    continue;
                }
                let price = dollars(&entry(p, &prices, row).text());
                let (at, bit) = owned_bit(k, mesh);
                let owned = is_stock(k, row, mesh)
                    || (kind < Body::KEYS.len() && body.owned_mask(kind) & (1 << mesh) != 0)
                    || record.visual_owned.iter().any(|&(o, bits)| o == at && bits & bit != 0);
                let available = owned || (row < open && price > 0);
                let code = if mesh == current[kind] {
                    4
                } else if owned {
                    3
                } else if available {
                    2
                } else if row >= open {
                    5
                } else {
                    0
                };
                p.set_global_elem(&status, row, Value::Int(code));
                parts.push(Part {
                    kind,
                    row,
                    mesh,
                    name,
                    status: status.clone(),
                    price,
                    available,
                });
            }
        }
        let fitment = fitment_of(&body, &cfg);
        Some(Self {
            dimensions: None,
            opened: None,
            synced: None,
            wheels: [WheelKind::Rim, WheelKind::Tyre].map(|kind| wheel_catalog(app, p, fitment, kind)),
            pending_wheel: None,
            bike: car.wheel_count() == 2,
            fitment,
            parts,
            current,
            scoop,
            preview: None,
        })
    }

    /// The fitted model's place in `Fitment::models` (FUN_004AF280 slot 7 reads `BikeTireMdlIdx` on a bike).
    fn model_slot(&self, kind: WheelKind) -> usize {
        kind as usize + usize::from(self.bike && matches!(kind, WheelKind::Tyre))
    }

    pub(super) fn wheel_install(&mut self, app: &mut App, p: &mut flash::Player) -> Option<i32> {
        p.set_global("gotoinstallation", Value::Int(0));
        if let Some(choice) = self.pending_wheel.take() {
            let mut fitment = self.fitment;
            let kind = choice.kind;
            let before = fitment.models[self.model_slot(kind)];
            choice.put(&mut fitment);
            let balance = apply_finish(app, p, choice.price, |body, record| {
                body.fitment = Some(fitment);
                record.remember_visual(kind.offset() + u16::from(choice.index / 8), 1 << (choice.index % 8));
            })?;
            self.fitment = fitment;
            for item in self.wheels[kind as usize].iter_mut().flatten() {
                if item.row == choice.row {
                    item.price = 0;
                    p.set_global_elem(kind.status(), item.row, Value::Int(4));
                } else if item.index == before {
                    p.set_global_elem(kind.status(), item.row, Value::Int(3));
                }
            }
            return Some(balance);
        }
        let fitment = self.dimensions.take()?;
        let balance = apply_finish(app, p, 0, |body, _| body.fitment = Some(fitment))?;
        self.fitment = fitment;
        Some(balance)
    }

    fn selected(&self, p: &flash::Player) -> Option<&Part> {
        let row = |field: &str| usize::try_from(p.get_global(field).int() - 1).ok();
        let (kind, row) = match top(p).as_str() {
            "Rider" => (find_kind(&entry(p, "RiderNames", row("choice2")?).text(), 0)?, row("selected3")?),
            menu @ "Exhaust_material" => (find_kind(menu, 0)?, row("selected2")?),
            _ => return self.selected_body(p),
        };
        self.parts.iter().find(|v| v.kind == kind && v.row == row)
    }

    fn selected_body(&self, p: &flash::Player) -> Option<&Part> {
        let item = usize::try_from(p.get_global("choice2").int() - 1).ok()?;
        let menu = entry(p, "BodyUpgradeNames", item).text();
        let (sub, field) = match submenu(&menu) {
            Some(_) => (p.get_global("choice3").int(), "selected4"),
            None => (0, "selected3"),
        };
        let kind = find_kind(&menu, sub)?;
        let row = usize::try_from(p.get_global(field).int() - 1).ok()?;
        self.parts.iter().find(|v| v.kind == kind && v.row == row)
    }

    pub(super) fn selection(&self, p: &flash::Player) -> (String, bool) {
        if p.get_global("choice1").int() == 0 {
            let id = entry(
                p,
                "UpgradeTypesNames",
                (p.get_global("selected1").int() - 1).max(0) as usize,
            )
            .text();
            let enabled = matches!(id.as_str(), "Body Upgrades" | "Wheels" | "Rider" | "Exhaust_material");
            return (id, enabled);
        }
        if in_wheels(p) {
            let branch = p.get_global("choice2").int();
            let selected = if branch == 0 { p.get_global("selected2").int() } else { branch };
            let label = paint::entry(p, "WheelUpgradesNames", selected);
            if let Some(kind) = WheelKind::parse(&label) {
                let items = &self.wheels[kind as usize];
                if branch == 0 { return (label, items.iter().any(Option::is_some)); }
                let row = p.get_global("selected3").int();
                return (paint::entry(p, kind.names(), row), items.get((row - 1) as usize).is_some_and(Option::is_some));
            }
            let (id, enabled, _) = wheel_selection(p, self.fitment);
            return (id, enabled);
        }
        let bike = match top(p).as_str() {
            "Rider" if p.get_global("choice2").int() == 0 => {
                let id = entry(p, "RiderNames", (p.get_global("selected2").int() - 1).max(0) as usize).text();
                let ok = self.parts.iter().any(|v| KINDS[v.kind].key == RIDER && KINDS[v.kind].menu == id && v.available);
                return (id, ok);
            }
            "Rider" | "Exhaust_material" => true,
            _ => false,
        };
        if !bike && p.get_global("choice2").int() == 0 {
            let id = entry(
                p,
                "BodyUpgradeNames",
                (p.get_global("selected2").int() - 1).max(0) as usize,
            )
            .text();
            let ok = self.parts.iter().any(|v| KINDS[v.kind].menu == id);
            return (id, ok);
        }
        let item = (p.get_global("choice2").int() - 1).max(0) as usize;
        let menu = entry(p, "BodyUpgradeNames", item).text();
        if let Some(group) = submenu(&menu).filter(|_| !bike && p.get_global("choice3").int() == 0) {
            let row = p.get_global("selected3").int().max(1);
            let ok = find_kind(&menu, row).is_some_and(|k| self.parts.iter().any(|v| v.kind == k));
            return (entry(p, group, row as usize - 1).text(), ok);
        }
        self.selected(p)
            .map(|v| {
                let scoop = v.kind == HOOD && v.mesh >= self.scoop.hoods;
                (
                    if scoop { format!("{}{}", v.name, self.scoop.turbo) } else { v.name.clone() },
                    v.available && v.mesh != self.current[v.kind],
                )
            })
            .unwrap_or(("CF_Unavailable".into(), false))
    }

    pub(super) fn wheel_preview(&self) -> Option<crate::garage::Fitment> {
        let item = self.pending_wheel?;
        let mut fit = self.fitment;
        item.put(&mut fit);
        (fit != self.fitment).then_some(fit)
    }

    pub(super) fn open_on_fitted(&mut self, p: &mut flash::Player) {
        if p.get_global("boxisonscreen").int() == 0 {
            open_on_fitted(p, &mut self.opened, Some(&self.fitment));
        }
    }

    /// The fitted taillights' name (FUN_004AF280 slot 0x13).
    pub(super) fn taillights(&self) -> Option<&str> {
        self.parts.iter().find(|v| KINDS[v.kind].key == "TaillightGeomIdx" && v.mesh == self.current[v.kind]).map(|v| v.name.as_str())
    }

    pub(super) fn in_riders(&self, p: &flash::Player) -> bool {
        top(p) == "Rider"
    }

    /// The dimension lists' statuses, written while the list is behind the highlighted row (FUN_00328528), and the
    /// rows of the Dimensions menus that a car never opens.
    pub(super) fn sync_dimensions(&mut self, app: &App, p: &mut flash::Player) {
        if !in_wheels(p) || p.get_global("choice2").int() == 0 || p.get_global("boxisonscreen").int() != 0 {
            return;
        }
        let at = (["choice2", "choice3", "selected3"].map(|k| p.get_global(k).int()), self.fitment);
        if self.synced.replace(at) == Some(at) {
            return;
        }
        let Some(axles) = Axles::parse(&paint::entry(p, "WheelUpgradesNames", p.get_global("choice2").int())) else { return };
        let Some(g) = app.game.car.as_ref().and_then(|c| c.sim.as_ref()).and_then(|s| s.tune.geometry.as_ref()) else { return };
        let suspension = crate::installed_parts(app.args.performance, crate::player_carcfg(&app.args).as_ref())[SUSPENSION];
        // FUN_00328158: the Tire Profile row; FUN_00328528: the Ride Height row while it is highlighted.
        let muscle = shown_class(app) == Some(MUSCLE);
        if axles != Axles::Front {
            p.set_global_elem("WheelDimensionStatus", 1, Value::Int(if axles == Axles::Both || muscle { 1 } else { 6 }));
        }
        let open = p.get_global("choice3").int();
        let row = if open > 0 { open } else { p.get_global("selected3").int() };
        let category = paint::entry(p, "WheelDimensionNames", row);
        if open == 0 && category == "Ride Height" && suspension == 0 {
            p.set_global_elem("WheelDimensionStatus", 3, Value::Int(6));
        }
        let Some(key) = dimension_key(&category) else { return };
        let names = format!("{key}Names");
        let Value::Object(o) = p.get_global(&names) else { return };
        for row in 0..p.get(o, "length").int().clamp(0, 200) {
            let Some((_, value)) = dimension(&paint::entry(p, &names, row + 1), &category) else { continue };
            let status = dimension_status(g, &self.fitment, axles, muscle, suspension, &category, value);
            p.set_global_elem(&format!("{key}Status"), row as usize, Value::Int(status));
        }
    }

    pub(super) fn preview(&mut self, app: &mut App, p: &flash::Player) {
        let wheels = in_wheels(p);
        if p.get_global("boxisonscreen").int() == 0 {
            let branch = paint::entry(p, "WheelUpgradesNames", p.get_global("choice2").int());
            self.pending_wheel = WheelKind::parse(&branch).filter(|_| wheels).and_then(|kind| {
                self.wheels[kind as usize].get((p.get_global("selected3").int() - 1) as usize).copied().flatten()
            });
        }
        let dimensions = wheels.then(|| wheel_selection(p, self.fitment).2).flatten();
        if dimensions != self.dimensions && p.get_global("boxisonscreen").int() == 0 {
            let settings = |fitment| {
                let mut cfg = mc3_assets::tune::Tune::default();
                Body { fitment: Some(fitment), ..Default::default() }.apply_parts(&mut cfg);
                crate::carsim::carcfg::WheelSettings::from_carcfg(&cfg)
            };
            if let Some(car) = &mut app.game.car {
                car.rescale_wheels(&settings(self.dimensions.unwrap_or(self.fitment)),
                    &settings(dimensions.unwrap_or(self.fitment)));
            }
            self.dimensions = dimensions;
        }
        if wheels { return; }
        let next = self
            .selected(p)
            .filter(|v| v.available)
            .map(|v| (v.kind, v.mesh));
        if next != self.preview {
            self.preview = next;
            let mut body = app.args.body;
            if let Some((k, n)) = next {
                choose(&mut body, self.fitment, self.scoop, k, n)
            }
            app.show_body(body);
        }
    }
}

impl App {
    pub(super) fn show_body(&mut self, body: Body) {
        let cfg = crate::player_carcfg(&self.args);
        if let Some(car) = &mut self.game.car {
            car.select_parts(|key| body.value(key, cfg.as_ref()));
        }
        self.show_rider(body, cfg);
    }

    /// Puts the configuration's rider on the bike when another one sits there.
    fn show_rider(&mut self, body: Body, cfg: Option<mc3_assets::tune::Tune>) {
        let game = &mut self.game;
        let name = crate::rider_name(body.value(RIDER, cfg.as_ref()).max(0) as usize);
        if game.player_rider.as_ref().is_none_or(|r| r.name == name) {
            return;
        }
        let (Some(mut cfg), Some(car), Some(vp), Some(tune)) = (cfg, &mut game.car, self.args.car.as_deref(), game.tune_dir.as_deref()) else { return };
        body.apply_parts(&mut cfg);
        let Some(mut rider) = crate::rider_setup(car, &game.scene_dir, std::path::Path::new(tune), &sound::vp_name(vp), Some(&cfg)) else { return };
        if let Some(i) = game.shelved_riders.iter().position(|r| r.name == name) {
            rider.model = game.shelved_riders.swap_remove(i).model;
        }
        game.shelved_riders.extend(game.player_rider.replace(rider));
    }

    /// The car's parts with its scoop at a turbo level's size; None when that changes nothing (FUN_0032D7F0).
    fn scoop_at(&self, turbo: u8) -> Option<Body> {
        let cfg = crate::player_carcfg(&self.args)?;
        let mut body = self.args.body;
        let mut fitment = fitment_of(&body, &cfg);
        let blower = crate::garage::scoop_level(fitment.accessories[BLOWER], turbo);
        if blower == fitment.accessories[BLOWER] {
            return None;
        }
        fitment.accessories[BLOWER] = blower;
        body.fitment = Some(fitment);
        Some(body)
    }

    /// The Turbo menu resizes the scoop with the highlighted level.
    pub(super) fn preview_scoop(&mut self, turbo: u8) {
        self.show_body(self.scoop_at(turbo).unwrap_or(self.args.body));
    }

    /// Keeps the scoop at the installed turbo's size.
    pub(super) fn keep_scoop(&mut self) {
        let cfg = crate::player_carcfg(&self.args);
        let turbo = crate::installed_parts(self.args.performance, cfg.as_ref())[3];
        if let Some(body) = self.scoop_at(turbo) {
            self.args.body = body;
            if let Some(slot) = self.game.save.as_mut().filter(|_| self.career.is_some()).and_then(|s| current_slot_mut(s, &self.args)) {
                slot.body.fitment = body.fitment;
                self.game.save_changed = true;
            }
        }
        self.show_body(self.args.body);
    }

    /// The car's parts with the brakes a level shows (FUN_00330A70, FUN_00331EC8); None on a bike.
    fn brakes_at(&self, level: u8) -> Option<Body> {
        if self.game.car.as_ref()?.wheel_count() != 4 {
            return None;
        }
        let mut body = self.args.body;
        let mut fitment = fitment_of(&body, &crate::player_carcfg(&self.args)?);
        fitment.models[3] = crate::garage::brake_model(level);
        body.fitment = Some(fitment);
        Some(body)
    }

    /// The Brakes menu puts the highlighted level's discs on the shown car. True: the car is being reloaded.
    pub(super) fn preview_brakes(&mut self, s: &mut Screen, level: u8) -> bool {
        let Some(fit) = self.brakes_at(level).and_then(|b| b.fitment) else { return false };
        self.show_brakes(s, fit)
    }

    /// Leaving the Brakes menu, and Auto Upgrade: the car keeps the discs of its brake level.
    pub(super) fn keep_brakes(&mut self, s: &mut Screen) -> bool {
        let cfg = crate::player_carcfg(&self.args);
        let level = crate::installed_parts(self.args.performance, cfg.as_ref())[11];
        let Some(body) = self.brakes_at(level) else { return false };
        let Some(fit) = body.fitment else { return false };
        let shown = self.shown_brakes(s);
        if fitment_of(&self.args.body, &cfg.unwrap_or_default()).models[3] != fit.models[3] {
            self.args.body = body;
            if let Some(slot) = self.game.save.as_mut().filter(|_| self.career.is_some()).and_then(|v| current_slot_mut(v, &self.args)) {
                slot.body.fitment = body.fitment;
                self.game.save_changed = true;
            }
        }
        shown != Some(fit.models[3]) && self.show_brakes(s, fit)
    }

    fn shown_brakes(&self, s: &Screen) -> Option<u8> {
        s.brakes.or_else(|| Some(fitment_of(&self.args.body, &crate::player_carcfg(&self.args)?).models[3]))
    }

    fn show_brakes(&mut self, s: &mut Screen, fit: crate::garage::Fitment) -> bool {
        if self.shown_brakes(s) == Some(fit.models[3]) {
            return false;
        }
        s.brakes = Some(fit.models[3]);
        s.preview_loading = true;
        s.wait_release = true;
        let mut args = self.args.clone();
        args.wheel_preview = Some(fit);
        self.begin_loading(args, false);
        true
    }

    pub(super) fn buy_body(&mut self, s: &mut Screen) -> Option<()> {
        let catalog = s.visual.as_mut()?;
        let rider = catalog.selected(&s.player).filter(|v| KINDS[v.kind].key == RIDER);
        let mut changed = catalog.parts.iter().filter(|v| match rider {
            Some(r) => v.kind == r.kind && v.row == r.row,
            None => catalog.current[v.kind] != v.mesh && entry(&s.player, &v.status, v.row).int() == 4,
        });
        let part = changed.next()?.clone();
        if !part.available || changed.next().is_some() {
            return None;
        }
        let vp = sound::vp_name(self.args.car.as_deref()?);
        let save = self.game.save.as_mut()?;
        let mut record = save.car_record(&vp);
        let c = self.career.as_mut()?;
        let body = &mut current_slot_mut(save, &self.args)?.body;
        let old = catalog.current[part.kind];
        let k = &KINDS[part.kind];
        let bit = owned_bit(k, part.mesh);
        let plain = part.kind < Body::KEYS.len();
        let owned = (plain && body.owned_mask(part.kind) & (1 << part.mesh) != 0)
            || record.visual_owned.iter().any(|&(o, bits)| o == bit.0 && bits & bit.1 != 0);
        let cost = if is_stock(k, part.row, part.mesh) || owned {
            0
        } else {
            part.price
        };
        if cost < 0 || cost > c.kb.money || (old >= 24 && !matches!(k.key, EXHAUST | RIDER)) {
            return None;
        }
        let money = c.kb.money - cost;
        if s.player.get_global("Fortune").text() != format!("${money}.00") {
            return None;
        }
        record.spent = record.spent.checked_add(cost)?;
        choose(body, catalog.fitment, catalog.scoop, part.kind, part.mesh);
        if plain {
            body.remember(part.kind, (1 << old) | (1 << part.mesh));
        } else if k.key != RIDER {
            let (at, bits) = owned_bit(k, old);
            record.remember_visual(at, bits);
            record.remember_visual(bit.0, bit.1);
        }
        catalog.fitment = body.fitment.unwrap_or(catalog.fitment);
        record.merge_body(body);
        self.args.body = *body;
        for slot in &mut save.garage {
            if slot.car.eq_ignore_ascii_case(&vp) {
                slot.body.owned = self.args.body.owned;
                slot.body.style_owned = self.args.body.style_owned;
            }
        }
        save.set_car_record(&vp, &record);
        c.kb.money = money;
        save.money = money;
        self.game.save_changed = true;
        // Two menus share the one-shot kit and the grille slot.
        for (have, other) in catalog.current.iter_mut().zip(&KINDS) {
            if other.key == k.key {
                *have = part.mesh;
            }
        }
        catalog.preview = None;
        s.player.set_global("gotoinstallation", Value::Int(0));
        s.player.set_global("updateMoney", Value::Int(0));
        if let Some(h) = &mut s.hud {
            h.player
                .set_global("Fortune", Value::Str(format!("${money}.00")));
            h.player.set_global("updateMoney", Value::Int(1));
        }
        s.wait_release = true;
        self.show_body(self.args.body);
        log::info!(
            "garage body {} mesh {} cost {cost} balance {money}",
            part.name,
            part.mesh
        );
        Some(())
    }
}

// FUN_004AE5E0 slots 24/25/26/31. Movie order can differ by car.
fn dimension(id: &str, category: &str) -> Option<(usize, u8)> {
    let number = |prefix: &str| id.strip_prefix(prefix)?.parse::<u16>().ok();
    match category {
        "Rim Size" => Some((6, number("rim_").filter(|v| (12..=28).contains(v))? as u8)),
        "Tire Profile" => Some((8, number("Profile_").filter(|v| *v < 8)? as u8)),
        "Tire Width" => {
            let delta = number("tw_")?.checked_sub(195)?;
            (delta <= 160 && delta % 20 == 0).then_some((4, (delta / 20) as u8))
        }
        "Ride Height" => {
            let rows = ["rh_0", "rh_100", "rh_200", "rh_300", "rh_400", "rh_500", "rh_600",
                "rh_700", "rh_800", "rh+600", "rh+500", "rh+400", "rh+300", "rh+200", "rh+100"];
            Some((2, rows.iter().position(|&v| v == id)? as u8))
        }
        _ => None,
    }
}

/// The movie arrays of a wheel dimension's values.
fn dimension_key(category: &str) -> Option<&'static str> {
    Some(match category {
        "Rim Size" => "RimSize",
        "Tire Profile" => "TiresProfile",
        "Tire Width" => "TiresWidth",
        "Ride Height" => "RideHeight",
        _ => return None,
    })
}

/// The Dimensions menus (ids 0x25, 0x26 and 0x27).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Axles { Both, Front, Rear }

impl Axles {
    fn parse(menu: &str) -> Option<Self> {
        Some(match menu {
            "Front-Rear Dimensions" => Self::Both,
            "Front Dimensions" => Self::Front,
            "Rear Dimensions" => Self::Rear,
            _ => return None,
        })
    }
}

/// `SuspensionState0` (config +0x5B, FUN_004AE568 category 2) in the performance levels.
const SUSPENSION: usize = 9;
/// The vehicle record's class (+8) that FUN_004B2158 tests.
const MUSCLE: usize = 4;

fn shown_class(app: &App) -> Option<usize> {
    let list = std::path::Path::new(app.game.tune_dir.as_deref()?).join("vehicle/vehicle.lst");
    crate::hud::vehicle_classes(&mc3_assets::overlay::read_to_string(list).ok()?).get(&sound::vp_name(app.args.car.as_deref()?)).copied()
}

/// FUN_0032A098 for slots 0x18, 0x19, 0x1A and 0x1F: a width is 4 when fitted; a rim size, profile or height that
/// FUN_00329430 refuses is 6, with either axle under Front-Rear, and so is every height without a suspension level.
/// All others are 1. FUN_00329430 under Rear Dimensions, muscle cars apart: no profile, a rim within 2 steps of the
/// front's and a height within 5.
fn dimension_status(g: &crate::carsim::upgrade::Geometry, fit: &crate::garage::Fitment, axles: Axles, muscle: bool, suspension: u8, category: &str, value: u8) -> i32 {
    let [ride, width, rim, profile] = [2, 4, 6, 8].map(|base| [fit.dimensions[base], fit.dimensions[base + 1]]);
    // FUN_004AF280 names an unset profile `Profile_4`.
    let profile = profile.map(|p| if p == 0xFF { 4 } else { p });
    let own = usize::from(axles == Axles::Rear);
    if category == "Tire Width" {
        return if value == width[own] { 4 } else { 1 };
    }
    if category == "Ride Height" && suspension == 0 {
        return 6;
    }
    if axles == Axles::Rear && !muscle {
        let refused = match category {
            "Tire Profile" => true,
            "Rim Size" => 2 < value.abs_diff(rim[0]),
            _ => 5 < value.abs_diff(ride[0]),
        };
        if refused {
            return 6;
        }
    }
    let fits = |a: usize| {
        let (r, p, h) = match category {
            "Rim Size" => (value, profile[a], ride[a]),
            "Tire Profile" => (rim[a], value, ride[a]),
            _ => (rim[a], profile[a], value),
        };
        crate::carsim::carcfg::tyre_fits(g, a, r, p, h)
    };
    if fits(own) && (axles != Axles::Both || fits(1)) { 1 } else { 6 }
}

#[test]
fn dimensions_that_do_not_fit_are_greyed() {
    // Radii 0.28..0.40, both axles; rim_18 / Profile_4 is 0.404 and rim_17 0.385.
    let g = crate::carsim::upgrade::Geometry { g0c: 0.40, g10: 0.40, g14: 0.0, g18: 0.0, g1c: 0.0, g20: 0.0, g24: 0.27, g28: 0.27, g2c: 0.0, g30: 0.01 };
    let mut fit = crate::garage::Fitment::default();
    fit.dimensions = [0, 0, 0, 0, 2, 3, 17, 14, 4, 0xFF];
    let of = |axles, muscle, suspension, category, value| dimension_status(&g, &fit, axles, muscle, suspension, category, value);
    assert_eq!([17, 18].map(|v| of(Axles::Front, false, 0, "Rim Size", v)), [1, 6]);
    // The rear's rim stays within 2 steps of the front's 17, except on a muscle car.
    assert_eq!([14, 15].map(|v| of(Axles::Rear, false, 0, "Rim Size", v)), [6, 1]);
    assert_eq!(of(Axles::Rear, true, 0, "Rim Size", 14), 1);
    assert_eq!([false, true].map(|m| of(Axles::Rear, m, 0, "Tire Profile", 4)), [6, 1]);
    assert_eq!([0, 1].map(|s| of(Axles::Front, false, s, "Ride Height", 0)), [6, 1]);
    assert_eq!([2, 3].map(|v| of(Axles::Rear, false, 0, "Tire Width", v)), [1, 4]);
}

fn wheel_selection(p: &flash::Player, mut fit: crate::garage::Fitment)
    -> (String, bool, Option<crate::garage::Fitment>)
{
    let n = |key| p.get_global(key).int();
    let field = |base: &str, suffix: &str, row| paint::entry(p, &format!("{base}{suffix}"), row);
    let branch = n("choice2");
    let row = if branch == 0 { n("selected2") } else { branch };
    let name = field("WheelUpgrades", "Names", row);
    let axles = match name.as_str() {
        "Front-Rear Dimensions" => 0..2,
        "Front Dimensions" => 0..1,
        "Rear Dimensions" => 1..2,
        _ => return (name, false, None),
    };
    if branch == 0 { return (name, field("WheelUpgrades", "Status", row) != "6", None); }
    let kind = n("choice3");
    let row = if kind == 0 { n("selected3") } else { kind };
    let category = field("WheelDimension", "Names", row);
    let Some(key) = dimension_key(&category) else { return (category, false, None) };
    if kind == 0 { return (category, field("WheelDimension", "Status", row) != "6", None); }
    let row = n("selected4");
    let id = field(key, "Names", row);
    let enabled = matches!(field(key, "Status", row).as_str(), "1" | "2" | "3" | "4")
        && field(key, "Price", row) == "$0.00";
    let Some((base, value)) = dimension(&id, &category).filter(|_| enabled) else {
        return (id, false, None);
    };
    for axle in axles { fit.dimensions[base + axle] = value; }
    (id, true, Some(fit))
}

#[test]
fn wheel_dimensions_use_table_values() {
    assert_eq!(dimension("rim_20", "Rim Size"), Some((6, 20)));
    assert_eq!(dimension("tw_235", "Tire Width"), Some((4, 2)));
    assert_eq!(dimension("Profile_7", "Tire Profile"), Some((8, 7)));
    assert_eq!(dimension("rh_300", "Ride Height"), Some((2, 3)));
    assert_eq!(dimension("tw_236", "Tire Width"), None);
    assert_eq!(dimension("rim_34", "Rim Size"), None);
}

#[derive(Clone, Copy)]
enum WheelKind { Rim = 0, Tyre = 1 }

impl WheelKind {
    fn parse(label: &str) -> Option<Self> {
        match label { "Rims" => Some(Self::Rim), "Tires" => Some(Self::Tyre), _ => None }
    }
    fn names(self) -> &'static str { match self { Self::Rim => "RimsNames", Self::Tyre => "TiresNames" } }
    fn status(self) -> &'static str { match self { Self::Rim => "RimsStatus", Self::Tyre => "TiresStatus" } }
    fn price(self) -> &'static str { match self { Self::Rim => "RimsPrice", Self::Tyre => "TiresPrice" } }
    fn offset(self) -> u16 { match self { Self::Rim => 0x175, Self::Tyre => 0x1b4 } }
}

#[derive(Clone, Copy)]
struct WheelItem { kind: WheelKind, index: u8, row: usize, price: i32 }

impl WheelItem {
    /// FUN_004AE5E0 slots 8 and 7; a tyre goes to both `TireMdlIdx` and `BikeTireMdlIdx`.
    fn put(self, fit: &mut crate::garage::Fitment) {
        match self.kind {
            WheelKind::Rim => fit.models[0] = self.index,
            WheelKind::Tyre => fit.models[1..3].fill(self.index),
        }
    }
}

fn wheel_names<'a>(text: &'a str, group: &str) -> Vec<&'a str> {
    let mut names = text.lines().flat_map(|line| line.split(';').next().unwrap_or("").split_whitespace());
    if !names.any(|name| name == group) || names.next() != Some("{") { return Vec::new(); }
    names.take_while(|&name| name != "}").collect()
}

fn wheel_catalog(app: &App, p: &mut flash::Player, mut fit: crate::garage::Fitment, kind: WheelKind) -> Vec<Option<WheelItem>> {
    let Some(dir) = app.game.tune_dir.as_deref() else { return Vec::new() };
    let file = std::path::Path::new(dir).join("vehicle/customdata/customwheels.txt");
    let Ok(text) = mc3_assets::overlay::read_to_string(file) else { return Vec::new() };
    let wheels = app.game.car.as_ref().map_or(0, |car| car.wheel_count());
    // FUN_004B5AB8 slot 7: the name is looked up in `tires`, then in `biketires`.
    let (group, installed) = match kind {
        WheelKind::Rim => ("rims", fit.models[0]),
        WheelKind::Tyre if wheels == 2 => ("biketires", fit.models[2]),
        WheelKind::Tyre => ("tires", fit.models[1]),
    };
    let names = wheel_names(&text, group);
    let Some(car) = app.args.car.as_deref() else { return Vec::new() };
    let record = app.game.save.as_ref().map(|s| s.car_record(&sound::vp_name(car))).unwrap_or_default();
    let Value::Object(o) = p.get_global(kind.names()) else { return Vec::new() };
    let len = p.get(o, "length").int().clamp(0, 200);
    let open = unlocks::open_rows(len as usize, match kind { WheelKind::Rim => app.visual_unlocks().rims(), WheelKind::Tyre => 1.0 });
    (0..len).map(|i| {
        let name = paint::entry(p, kind.names(), i + 1);
        let index = names.iter().position(|key| key.eq_ignore_ascii_case(&name))?;
        if index >= 200 { return None; }
        let exists = |path: String| mc3_assets::overlay::resolve(app.game.scene_dir.join(path)).file_on_disk();
        match kind {
            WheelKind::Rim => if !exists(format!("rims/rim_{index}.glb")) { return None; },
            WheelKind::Tyre => {
                fit.models[1..3].fill(index as u8);
                if !crate::tyre_slots(fit, wheels)?.iter().all(|slot| exists(format!("tires/tire_{slot}.glb"))) { return None; }
            }
        }
        let row = i as usize;
        let index = index as u8;
        let raw = paint::entry(p, kind.price(), i + 1);
        let owned = index == installed || record.visual_owned.iter().any(|&(at, value)|
            at == kind.offset() + u16::from(index / 8) && value & (1 << (index % 8)) != 0);
        let status = if index == installed { 4 } else if owned { 3 } else if row < open { 2 } else { 5 };
        p.set_global_elem(kind.status(), row, Value::Int(status));
        let price = match status {
            3 | 4 => 0,
            2 if raw == "$0.00" || dollars(&raw) > 0 => dollars(&raw),
            _ => return None,
        };
        Some(WheelItem { kind, index, row, price })
    }).collect()
}

#[test]
fn rim_model_skips_commented_entries() {
    assert_eq!(wheel_names("tires { a }\nrims { first\n ;unused\n second ; note\n}", "rims"), ["first", "second"]);
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle/customdata/customwheels.txt");
    if let Ok(text) = mc3_assets::fs::read_to_string(file) {
        let names = wheel_names(&text, "rims");
        let tyres = wheel_names(&text, "tires");
        assert_eq!(tyres.len(), 11);
        assert_eq!(tyres[6], "whl_tir_falken_blk");
        assert_eq!(names[136], "whl_rm_350z_04");
        assert_eq!(names[87], "whl_rm_mxm_creed");
    }
}

#[test]
fn part_rows_resolve_to_the_models_tables() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
    let Ok(text) = mc3_assets::fs::read_to_string(root.join("assets/tune/vehicle/customdata/customexhausts.txt")) else { return };
    let tips: Vec<String> = wheel_names(&text, "exhausts").into_iter().map(str::to_string).collect();
    for (vp, arrays, want) in [
        ("vp_belair_57", "HoodStyle", &[0u8, 2, 8, 4, 7, 9, 5, 10, 3, 6, 11, 13, 12, 14, 15] as &[u8]),
        ("vp_belair_57", "WheelieBar", &[0, 1, 2, 3, 4, 5, 6]),
        ("vp_belair_57", "MudFlap", &[0, 1, 2, 3]),
        ("vp_belair_57", "ChopTop", &[0, 1]),
        ("vp_belair_57", "ExhaustTips", &[64, 70, 71, 72, 73, 74, 75, 76, 65, 66, 67, 68, 69]),
        ("vp_350z_04", "ExhaustTips", &[5, 0, 1, 3, 4, 2, 45, 46, 44, 29, 32, 33, 30, 31, 37, 38, 34, 36, 35]),
        ("vp_belair_57", "TaillightsMaterial", &[0, 2, 1]),
        ("vp_hummer_02", "BrushGuard", &[0, 3, 1, 4, 5]),
        ("vp_hummer_02", "OneShotKit", &[0, 1, 2]),
        ("vp_hummer_02", "FrontGrill", &[0, 1, 2, 3, 4, 5]),
    ] {
        let (movie, model) = (root.join(format!("assets/flash/vs_{vp}.pck")), root.join(format!("engine/{vp}.glb")));
        if !movie.on_disk() || !model.on_disk() {
            return;
        }
        let mut p = crate::load_flash(&movie).unwrap();
        p.step().unwrap();
        let nodes = crate::vehicle::body_nodes(&mc3_assets::Scene::load(model).unwrap());
        let key = KINDS.iter().find(|k| k.arrays == arrays).unwrap().key;
        let names = format!("BodyUpgrade{arrays}Names");
        let got: Vec<u8> = (0..want.len())
            .map(|r| part_index(|k, n| crate::vehicle::node_index(&nodes, k, n), 11, &tips, &[], key, r, &entry(&p, &names, r).text()).unwrap())
            .collect();
        assert_eq!(got, want, "{vp} {arrays}");
    }
}

#[test]
fn riders_follow_the_custom_list() {
    let names = rider_names("riders { a 2 ; note\n b 1 }");
    assert_eq!(names, ["a_0", "a_1", "b_0"]);
    let at = |name: &str| part_index(|_, _| None, 0, &[], &names, RIDER, 0, name);
    assert_eq!((at("b_0"), at("c_0")), (Some(2), None));
}

/// The record bits of FUN_00327D08, and a part written over the car's other accessory bytes.
#[test]
fn part_choices_and_record_bits() {
    let of = |arrays: &str| KINDS.iter().position(|k| k.arrays == arrays).unwrap();
    let bit = |arrays: &str, mesh| owned_bit(&KINDS[of(arrays)], mesh);
    assert_eq!(bit("SideSkirt", 9), (0x195, 2));
    assert_eq!(bit("Louvers", 3), (0x1B1, 8));
    assert_eq!([2, 66].map(|m| bit("ExhaustTips", m)), [(0x1A7, 4), (0x1A7 + 8, 4)]);
    assert_eq!(bit("HoodMaterial", 1), (0x1B7, 0x40));
    assert_eq!([0, 1, 2].map(|m| bit("TaillightsMaterial", m)), [(0x1B9, 4), (0x1B8, 1), (0x1B7, 0x80)]);
    let mut cfg = crate::carconfig::default_config(&mut 0);
    cfg[0x28] = 4;
    let mut body = Body::default();
    let scoop = ScoopRule { hoods: 11, turbo: 0, tips: 64 };
    let exhaust = |body: &Body| ["ExhaustRear", "UseSideExhaust", "ExhaustSide", "WheelieBarIdx"].map(|k| body.value(k, None));
    choose(&mut body, crate::garage::Fitment::read(&cfg), scoop, of("ExhaustTips"), 71);
    assert_eq!(exhaust(&body), [0, 1, 7, 4]);
    let fitted = body.fitment.unwrap();
    choose(&mut body, fitted, scoop, of("ExhaustTips"), 9);
    assert_eq!(exhaust(&body), [9, 0, 7, 4]);
    let fitted = body.fitment.unwrap();
    choose(&mut body, fitted, scoop, of("Cop"), 5);
    assert_eq!(body.value(RIDER, None), 5);
}

/// FUN_0032AC58 / FUN_00327D08: the second kit on a level 1 turbo, its record bit, then a plain hood.
#[test]
fn scoops_sit_on_the_first_hood() {
    let scoop = ScoopRule { hoods: 11, turbo: 1, tips: 64 };
    let fitment = crate::garage::Fitment::read(&crate::carconfig::default_config(&mut 0));
    let mut body = Body::default();
    choose(&mut body, fitment, scoop, HOOD, 12);
    let parts = |b: &Body| (b.value("HoodIdx", None) as u8, b.value("BlowerIdx", None) as u8);
    assert_eq!(parts(&body), (1, 8));
    assert_eq!(scoop.shown(1, 8), 12);
    assert_eq!(owned_bit(&KINDS[HOOD], 12), (0x198, 0x10));
    assert_eq!([0, 1, 2, 3].map(|t| crate::garage::scoop_level(8, t)), [3, 8, 13, 8]);
    let fitted = body.fitment.unwrap();
    choose(&mut body, fitted, scoop, HOOD, 4);
    assert_eq!(parts(&body), (4, 0));
    assert_eq!(scoop.shown(4, 0), 4);
}

#[test]
fn a_part_built_from_anothers_mesh_keeps_its_own_index() {
    let nodes = [("mbumf7", "mbumf7", 7), ("mbumf8", "mbumf8", 8), ("mbumf9", "mbumf8", 9)]
        .map(|(part, mesh, i)| (format!("vroot_f_bumpers_{part}_gto70_{mesh}_gto70_geo_mesh_pck"), "FrontBumperIdx".to_string(), i));
    let find = |name| crate::vehicle::node_index(&nodes, "FrontBumperIdx", name);
    assert_eq!((find("mbumf8_gto70"), find("mbumf9_gto70"), find("mbumf6_gto70")), (Some(8), Some(9), None));
}

/// Every part and rim the shops can reach, on every vehicle.
#[test]
fn every_shop_row_resolves() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out");
    let data = root.join("assets/tune/vehicle/customdata");
    let read = |f: &str| mc3_assets::fs::read_to_string(data.join(f));
    let (Ok(exhausts), Ok(riders), Ok(wheels), Ok(movies)) = (read("customexhausts.txt"), read("customriders.txt"),
        read("customwheels.txt"), mc3_assets::fs::read_dir(root.join("assets/flash"))) else { return };
    let tips: Vec<String> = wheel_names(&exhausts, "exhausts").into_iter().map(str::to_string).collect();
    let riders = rider_names(&riders);
    let [rims, tyres, bike_tyres] = ["rims", "tires", "biketires"].map(|g| wheel_names(&wheels, g));
    assert_eq!(bike_tyres.len(), 10);
    let mut missing = Vec::new();
    for file in movies.flatten() {
        let name = file.file_name().into_string().unwrap();
        let Some(vp) = name.strip_prefix("vs_").and_then(|n| n.strip_suffix(".pck")) else { continue };
        let Ok(scene) = mc3_assets::Scene::load(root.join(format!("engine/{vp}.glb"))) else { continue };
        let nodes = crate::vehicle::body_nodes(&scene);
        let mut p = crate::load_flash(&file.path()).unwrap();
        p.step().unwrap();
        let list = |p: &flash::Player, key: &str| -> Vec<String> {
            let Value::Object(o) = p.get_global(key) else { return Vec::new() };
            (0..p.get(o, "length").int().clamp(0, 200) as usize).map(|i| entry(p, key, i).text()).collect()
        };
        missing.extend(list(&p, "RimsNames").into_iter().filter(|r| !rims.iter().any(|n| n.eq_ignore_ascii_case(r))).map(|r| format!("{vp} {r}")));
        missing.extend(list(&p, "TiresNames").into_iter().filter(|t| !tyres.contains(&t.as_str()) && !bike_tyres.contains(&t.as_str())).map(|t| format!("{vp} {t}")));
        let row = list(&p, "UpgradeTypesNames").iter().position(|m| m == "Wheels").unwrap();
        p.set_global("choice1", Value::Int(row as i32 + 1));
        assert!(in_wheels(&p), "{vp}");
        // Each wheel list opens on its fitted row, the next one on the first.
        let menus = list(&p, "WheelUpgradesNames");
        let mut opened = None;
        for (kind, label) in [(WheelKind::Rim, "Rims"), (WheelKind::Tyre, "Tires")] {
            let rows = list(&p, kind.names()).len();
            let Some(at) = menus.iter().position(|m| m == label).filter(|_| rows > 0) else { continue };
            for i in 0..rows {
                p.set_global_elem(kind.status(), i, Value::Int(if i + 1 == rows { 4 } else { 2 }));
            }
            p.set_global("selected2", Value::Int(at as i32 + 1));
            open_on_fitted(&mut p, &mut opened, None);
            assert_eq!(p.get_global("selected3").int(), rows as i32, "{vp} {label}");
            p.set_global("selected3", Value::Int(1));
            open_on_fitted(&mut p, &mut opened, None);
            assert_eq!(p.get_global("selected3").int(), 1, "an unchanged highlight keeps the row");
        }
        // A dimension's values open on the fitted one: the rear axle's under Rear Dimensions.
        let dims = list(&p, "WheelDimensionNames");
        let rims = list(&p, "RimSizeNames");
        if let (Some(at), Some(size), Some(last)) = (menus.iter().position(|m| m == "Rear Dimensions"),
            dims.iter().position(|d| d == "Rim Size"), rims.iter().rposition(|r| dimension(r, "Rim Size").is_some()))
        {
            let mut fit = crate::garage::Fitment::default();
            fit.dimensions[7] = dimension(&rims[last], "Rim Size").unwrap().1;
            p.set_global("choice2", Value::Int(at as i32 + 1));
            p.set_global("selected3", Value::Int(size as i32 + 1));
            open_on_fitted(&mut p, &mut opened, Some(&fit));
            assert_eq!(p.get_global("selected4").int(), last as i32 + 1, "{vp} rim size");
            p.set_global("choice2", Value::Int(0));
        }
        // The GT750, H3T and Super Hemi movies hold other cars' parts, but their Visual Shop lists only Wheels.
        let mut menus = list(&p, "UpgradeTypesNames");
        if menus.iter().any(|m| m == "Body Upgrades") {
            menus.extend(list(&p, "BodyUpgradeNames"));
        }
        menus.extend(list(&p, "RiderNames"));
        let hoods = nodes.iter().filter(|n| n.1 == "HoodIdx").map(|n| n.2 + 1).max().unwrap_or(0);
        for k in KINDS.iter().filter(|k| menus.iter().any(|m| m == k.menu)) {
            let names = format!("{}Names", k.arrays());
            for (row, part) in list(&p, &names).iter().enumerate() {
                if part_index(|k, n| crate::vehicle::node_index(&nodes, k, n), hoods, &tips, &riders, k.key, row, part).is_none() {
                    missing.push(format!("{vp} {names} {part}"));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

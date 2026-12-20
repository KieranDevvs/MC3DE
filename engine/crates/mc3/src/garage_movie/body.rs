//! Resolve the movie's part names against the exported 24-entry vehicle tables.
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
    /// The `customexhausts` count.
    rear: u16,
    preview: Option<(usize, u8)>,
    wheels: [Vec<Option<WheelItem>>; 2],
    pending_wheel: Option<WheelItem>,
    fitment: crate::garage::Fitment,
    dimensions: Option<crate::garage::Fitment>,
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

const fn kind(menu: &'static str, sub: i32, arrays: &'static str, key: &'static str, owned: u16) -> Kind {
    Kind { menu, sub, arrays, key, owned }
}

const KINDS: [Kind; 16] = [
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
];
const EXHAUST: &str = "ExhaustSide";
/// No side exhaust is fitted.
const NONE: u8 = 255;

/// The menu's submenu array and the kinds under it.
fn submenu(menu: &str) -> Option<&'static str> {
    match menu {
        "Hoods" => Some("BodyUpgradeHoodNames"),
        "Tail Lights" => Some("BodyUpgradeTaillightsNames"),
        _ => None,
    }
}

fn find_kind(menu: &str, sub: i32) -> Option<usize> {
    KINDS.iter().position(|k| k.menu == menu && k.sub == sub)
}

/// The part's byte and bit in the car record (FUN_00327D08). `rear` = the `customexhausts` count, which the side
/// exhausts follow in their slot (FUN_004AE5E0 case 10). The materials have single bits: the carbon hood 0x0E, the
/// taillights' normal 0x1A, carbon 0x10 and chrome 0x0F.
fn owned_bit(kind: &Kind, mesh: u8, rear: u16) -> (u16, u8) {
    let (base, bit) = match (kind.key, mesh) {
        ("CarbonFiberHood", _) => (0x1B6, 0x0E),
        ("TaillightMaterialIdx", 0) => (0x1B6, 0x1A),
        ("TaillightMaterialIdx", 1) => (0x1B6, 0x10),
        ("TaillightMaterialIdx", _) => (0x1B6, 0x0F),
        (EXHAUST, _) => (kind.owned, rear + u16::from(mesh)),
        _ => (kind.owned, u16::from(mesh)),
    };
    (base + bit / 8, 1 << (bit % 8))
}

/// The list index of a row's part name: a node of the model, or the fixed names of the material switches.
fn part_index(node: impl Fn(&str, &str) -> Option<u8>, key: &str, row: usize, name: &str) -> Option<u8> {
    match name {
        "normal_hood" | "normal_taillights" => Some(0),
        "carbon_hood" | "carbon_taillights" => Some(1),
        "chrome_taillights" => Some(2),
        _ if row == 0 && key != EXHAUST => Some(0),
        _ => node(key, name),
    }
}

/// Puts a part into a configuration; `fitment` supplies the rest of its accessory bytes.
fn choose(body: &mut Body, mut fitment: crate::garage::Fitment, kind: usize, mesh: u8) {
    if kind < Body::KEYS.len() {
        return body.choose(kind, mesh);
    }
    for ((key, _), v) in crate::garage::Fitment::ACCESSORIES.iter().zip(&mut fitment.accessories) {
        if *key == KINDS[kind].key {
            *v = mesh;
        } else if KINDS[kind].key == EXHAUST && *key == "UseSideExhaust" {
            *v = 1;
        }
    }
    body.fitment = Some(fitment);
}

fn entry(p: &flash::Player, key: &str, i: usize) -> Value {
    if let Value::Object(o) = p.get_global(key) {
        p.get(o, &i.to_string())
    } else {
        Value::Undefined
    }
}

impl Catalog {
    pub(super) fn new(app: &App, p: &mut flash::Player) -> Option<Self> {
        let car = app.game.car.as_ref()?;
        let cfg = crate::player_carcfg(&app.args)?;
        let body = app.args.body;
        let value = |key| body.value(key, Some(&cfg)) as u8;
        let current = KINDS.map(|k| if k.key == EXHAUST && value("UseSideExhaust") == 0 { NONE } else { value(k.key) });
        let rear = app.game.tune_dir.as_deref()
            .and_then(|dir| mc3_assets::overlay::read_to_string(std::path::Path::new(dir).join("vehicle/customdata/customexhausts.txt")).ok())
            .map_or(0, |text| wheel_names(&text, "exhausts").len() as u16);
        let record = app.args.car.as_deref()
            .and_then(|car| Some(app.game.save.as_ref()?.car_record(&sound::vp_name(car))))
            .unwrap_or_default();
        let mut parts = Vec::new();
        for (kind, k) in KINDS.iter().enumerate() {
            let base = format!("BodyUpgrade{}", k.arrays);
            let status = format!("{base}Status");
            let names = format!("{base}Names");
            let prices = format!("{base}Price");
            let Value::Object(array) = p.get_global(&names) else {
                continue;
            };
            for row in 0..p.get(array, "length").int().clamp(0, 24) as usize {
                let name = entry(p, &names, row).text();
                let mesh = part_index(|k, n| car.body_index(k, n), k.key, row, &name);
                let Some(mesh) = mesh else {
                    p.set_global_elem(&status, row, Value::Int(0));
                    continue;
                };
                let price = dollars(&entry(p, &prices, row).text());
                // Preserve unavailable entries in the vehicle-specific movie.
                let (at, bit) = owned_bit(k, mesh, rear);
                let owned = mesh == 0
                    || (kind < Body::KEYS.len() && body.owned_mask(kind) & (1 << mesh) != 0)
                    || record.visual_owned.iter().any(|&(o, bits)| o == at && bits & bit != 0);
                // 4 is the pack's own installed row, which this car need not have fitted.
                let available = owned || (matches!(entry(p, &status, row).int(), 2 | 4) && price > 0);
                let code = if mesh == current[kind] {
                    4
                } else if owned {
                    3
                } else if available {
                    2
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
        let fitment = body.fitment.unwrap_or_else(|| {
            let mut config = crate::carconfig::default_config(&mut 0);
            crate::carconfig::apply_carcfg(&mut config, &cfg);
            crate::garage::Fitment::read(&config)
        });
        Some(Self {
            dimensions: None,
            wheels: [WheelKind::Rim, WheelKind::Tyre].map(|kind| wheel_catalog(app, p, fitment, kind)),
            pending_wheel: None,
            fitment,
            parts,
            current,
            rear,
            preview: None,
        })
    }

    pub(super) fn wheel_install(&mut self, app: &mut App, p: &mut flash::Player) -> Option<i32> {
        p.set_global("gotoinstallation", Value::Int(0));
        if let Some(choice) = self.pending_wheel.take() {
            let mut fitment = self.fitment;
            let kind = choice.kind;
            fitment.models[kind as usize] = choice.index;
            let balance = apply_finish(app, p, choice.price, |body, record| {
                body.fitment = Some(fitment);
                record.remember_visual(kind.offset() + u16::from(choice.index / 8), 1 << (choice.index % 8));
            })?;
            self.fitment = fitment;
            if let Some(Some(item)) = self.wheels[kind as usize].get_mut(choice.row) {
                item.price = 0;
                p.set_global_elem(kind.status(), choice.row, Value::Int(3));
            }
            return Some(balance);
        }
        let fitment = self.dimensions.take()?;
        let balance = apply_finish(app, p, 0, |body, _| body.fitment = Some(fitment))?;
        self.fitment = fitment;
        Some(balance)
    }

    fn selected(&self, p: &flash::Player) -> Option<&Part> {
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
            let enabled = matches!(id.as_str(), "Body Upgrades" | "Wheels");
            return (id, enabled);
        }
        if p.get_global("choice1").int() == 2 {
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
        if p.get_global("choice2").int() == 0 {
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
        if let Some(group) = submenu(&menu).filter(|_| p.get_global("choice3").int() == 0) {
            let row = p.get_global("selected3").int().max(1);
            let ok = find_kind(&menu, row).is_some_and(|k| self.parts.iter().any(|v| v.kind == k));
            return (entry(p, group, row as usize - 1).text(), ok);
        }
        self.selected(p)
            .map(|v| {
                (
                    v.name.clone(),
                    v.available && v.mesh != self.current[v.kind],
                )
            })
            .unwrap_or(("CF_Unavailable".into(), false))
    }

    pub(super) fn wheel_preview(&self) -> Option<crate::garage::Fitment> {
        let item = self.pending_wheel?;
        let mut fit = self.fitment;
        fit.models[item.kind as usize] = item.index;
        (fit != self.fitment).then_some(fit)
    }

    pub(super) fn preview(&mut self, app: &mut App, p: &flash::Player) {
        let wheels = p.get_global("choice1").int() == 2;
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
                choose(&mut body, self.fitment, k, n)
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
    }

    pub(super) fn buy_body(&mut self, s: &mut Screen) -> Option<()> {
        if !self.career_session {
            return None;
        }
        let catalog = s.visual.as_mut()?;
        let mut changed = catalog.parts.iter().filter(|v| {
            catalog.current[v.kind] != v.mesh && entry(&s.player, &v.status, v.row).int() == 4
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
        let bit = owned_bit(k, part.mesh, catalog.rear);
        let plain = part.kind < Body::KEYS.len();
        let owned = (plain && body.owned_mask(part.kind) & (1 << part.mesh) != 0)
            || record.visual_owned.iter().any(|&(o, bits)| o == bit.0 && bits & bit.1 != 0);
        let cost = if part.mesh == 0 || owned {
            0
        } else {
            part.price
        };
        if cost < 0 || cost > c.kb.money || (old >= 24 && old != NONE) {
            return None;
        }
        let money = c.kb.money - cost;
        if s.player.get_global("Fortune").text() != format!("${money}.00") {
            return None;
        }
        record.spent = record.spent.checked_add(cost)?;
        choose(body, catalog.fitment, part.kind, part.mesh);
        if plain {
            body.remember(part.kind, (1 << old) | (1 << part.mesh));
        } else {
            if old != NONE {
                let (at, bits) = owned_bit(k, old, catalog.rear);
                record.remember_visual(at, bits);
            }
            record.remember_visual(bit.0, bit.1);
            catalog.fitment = body.fitment?;
        }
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
    let key = match category.as_str() {
        "Rim Size" => "RimSize",
        "Tire Profile" => "TiresProfile",
        "Tire Width" => "TiresWidth",
        "Ride Height" => "RideHeight",
        _ => return (category, false, None),
    };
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

fn wheel_names<'a>(text: &'a str, group: &str) -> Vec<&'a str> {
    let mut names = text.lines().flat_map(|line| line.split(';').next().unwrap_or("").split_whitespace());
    if !names.any(|name| name == group) || names.next() != Some("{") { return Vec::new(); }
    names.take_while(|&name| name != "}").collect()
}

fn wheel_catalog(app: &App, p: &mut flash::Player, mut fit: crate::garage::Fitment, kind: WheelKind) -> Vec<Option<WheelItem>> {
    let Some(dir) = app.game.tune_dir.as_deref() else { return Vec::new() };
    let file = std::path::Path::new(dir).join("vehicle/customdata/customwheels.txt");
    let Ok(text) = mc3_assets::overlay::read_to_string(file) else { return Vec::new() };
    if matches!(kind, WheelKind::Tyre) && !app.game.car.as_ref().is_some_and(|car| car.wheel_count() == 4) {
        return Vec::new();
    }
    let installed = fit.models[kind as usize];
    let names = wheel_names(&text, match kind { WheelKind::Rim => "rims", WheelKind::Tyre => "tires" });
    let Some(car) = app.args.car.as_deref() else { return Vec::new() };
    let record = app.game.save.as_ref().map(|s| s.car_record(&sound::vp_name(car))).unwrap_or_default();
    let Value::Object(o) = p.get_global(kind.names()) else { return Vec::new() };
    (0..p.get(o, "length").int().clamp(0, 200)).map(|i| {
        let name = paint::entry(p, kind.names(), i + 1);
        let index = names.iter().position(|key| key.eq_ignore_ascii_case(&name))?;
        if index >= 200 { return None; }
        let exists = |path: String| mc3_assets::overlay::resolve(app.game.scene_dir.join(path)).is_file();
        match kind {
            WheelKind::Rim => if !exists(format!("rims/rim_{index}.glb")) { return None; },
            WheelKind::Tyre => {
                fit.models[1] = index as u8;
                if !crate::tyre_slots(fit)?.iter().all(|slot| exists(format!("tires/tire_{slot}.glb"))) { return None; }
            }
        }
        let row = i as usize;
        let index = index as u8;
        let status = paint::entry(p, kind.status(), i + 1);
        let raw = paint::entry(p, kind.price(), i + 1);
        let owned = index == installed || record.visual_owned.iter().any(|&(at, value)|
            at == kind.offset() + u16::from(index / 8) && value & (1 << (index % 8)) != 0);
        let price = if owned || status == "3" {
            if status != "4" { p.set_global_elem(kind.status(), row, Value::Int(3)); }
            0
        } else if matches!(status.as_str(), "1" | "2" | "4") && (raw == "$0.00" || dollars(&raw) > 0) {
            dollars(&raw)
        } else { return None };
        Some(WheelItem { kind, index, row, price })
    }).collect()
}

#[test]
fn rim_model_skips_commented_entries() {
    assert_eq!(wheel_names("tires { a }\nrims { first\n ;unused\n second ; note\n}", "rims"), ["first", "second"]);
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/vehicle/customdata/customwheels.txt");
    if let Ok(text) = std::fs::read_to_string(file) {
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
    for (vp, arrays, want) in [
        ("vp_belair_57", "WheelieBar", &[0u8, 1, 2, 3, 4, 5, 6] as &[u8]),
        ("vp_belair_57", "MudFlap", &[0, 1, 2, 3]),
        ("vp_belair_57", "ChopTop", &[0, 1]),
        ("vp_belair_57", "ExhaustTips", &[0, 6, 7, 8, 9, 10, 11, 12, 1, 2, 3, 4, 5]),
        ("vp_belair_57", "TaillightsMaterial", &[0, 2, 1]),
        ("vp_hummer_02", "BrushGuard", &[0, 3, 1, 4, 5]),
        ("vp_hummer_02", "OneShotKit", &[0, 1, 2]),
        ("vp_hummer_02", "FrontGrill", &[0, 1, 2, 3, 4, 5]),
    ] {
        let (movie, model) = (root.join(format!("assets/flash/vs_{vp}.pck")), root.join(format!("engine/{vp}.glb")));
        if !movie.exists() || !model.exists() {
            return;
        }
        let mut p = crate::load_flash(&movie).unwrap();
        p.step().unwrap();
        let nodes = crate::vehicle::body_nodes(&mc3_assets::Scene::load(model).unwrap());
        let key = KINDS.iter().find(|k| k.arrays == arrays).unwrap().key;
        let names = format!("BodyUpgrade{arrays}Names");
        let got: Vec<u8> = (0..want.len())
            .map(|r| part_index(|k, n| crate::vehicle::node_index(&nodes, k, n), key, r, &entry(&p, &names, r).text()).unwrap())
            .collect();
        assert_eq!(got, want, "{vp} {arrays}");
    }
}

/// The record bits of FUN_00327D08, and a part written over the car's other accessory bytes.
#[test]
fn part_choices_and_record_bits() {
    let of = |arrays: &str| KINDS.iter().position(|k| k.arrays == arrays).unwrap();
    let bit = |arrays: &str, mesh| owned_bit(&KINDS[of(arrays)], mesh, 64);
    assert_eq!(bit("SideSkirt", 9), (0x195, 2));
    assert_eq!(bit("Louvers", 3), (0x1B1, 8));
    assert_eq!(bit("ExhaustTips", 2), (0x1A7 + 8, 4));
    assert_eq!(bit("HoodMaterial", 1), (0x1B7, 0x40));
    assert_eq!([0, 1, 2].map(|m| bit("TaillightsMaterial", m)), [(0x1B9, 4), (0x1B8, 1), (0x1B7, 0x80)]);
    let mut cfg = crate::carconfig::default_config(&mut 0);
    cfg[0x28] = 4;
    let mut body = Body::default();
    choose(&mut body, crate::garage::Fitment::read(&cfg), of("ExhaustTips"), 7);
    let value = |k| body.value(k, None);
    assert_eq!((value("ExhaustSide"), value("UseSideExhaust"), value("WheelieBarIdx")), (7, 1, 4));
}

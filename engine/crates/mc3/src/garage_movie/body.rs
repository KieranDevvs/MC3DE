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
    current: [u8; 6],
    preview: Option<(usize, u8)>,
    wheels: [Vec<Option<WheelItem>>; 2],
    pending_wheel: Option<WheelItem>,
    fitment: crate::garage::Fitment,
    dimensions: Option<crate::garage::Fitment>,
}

fn category(item: &str) -> Option<(usize, &'static str)> {
    match item {
        "Front Bumper" | "Front Bumpers" => Some((0, "FrontBumper")),
        "Rear Bumper" | "Rear Bumpers" => Some((1, "RearBumper")),
        "Side Parts" => Some((2, "SideSkirt")),
        "Spoiler" | "Spoilers" => Some((3, "Spoiler")),
        "Hoods" | "Hood" => Some((4, "HoodStyle")),
        "Tail Lights" | "Taillights" => Some((5, "TaillightsStyle")),
        _ => None,
    }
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
        let current = Body::KEYS.map(|key| body.value(key, Some(&cfg)) as u8);
        let mut parts = Vec::new();
        for kind in 0..Body::KEYS.len() {
            let prefix = [
                "FrontBumper",
                "RearBumper",
                "SideSkirt",
                "Spoiler",
                "HoodStyle",
                "TaillightsStyle",
            ][kind];
            let base = format!("BodyUpgrade{prefix}");
            let status = format!("{base}Status");
            let names = format!("{base}Names");
            let prices = format!("{base}Price");
            let Value::Object(array) = p.get_global(&names) else {
                continue;
            };
            for row in 0..p.get(array, "length").int().clamp(0, 24) as usize {
                let name = entry(p, &names, row).text();
                let mesh = if row == 0 {
                    Some(0)
                } else {
                    car.body_index(Body::KEYS[kind], &name)
                };
                let Some(mesh) = mesh else {
                    p.set_global_elem(&status, row, Value::Int(0));
                    continue;
                };
                let price = dollars(&entry(p, &prices, row).text());
                // Preserve unavailable entries in the vehicle-specific movie.
                let owned = mesh == 0 || body.owned_mask(kind) & (1 << mesh) != 0;
                let available = owned || (entry(p, &status, row).int() == 2 && price > 0);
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
        let kind = category(&entry(p, "BodyUpgradeNames", item).text())?.0;
        let field = if kind >= 4 {
            if p.get_global("choice3").int() != 1 {
                return None;
            }
            "selected4"
        } else {
            "selected3"
        };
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
            let ok = category(&id).is_some_and(|(k, _)| self.parts.iter().any(|v| v.kind == k));
            return (id, ok);
        }
        let item = (p.get_global("choice2").int() - 1).max(0) as usize;
        if let Some((kind, _)) = category(&entry(p, "BodyUpgradeNames", item).text())
            && kind >= 4
            && p.get_global("choice3").int() == 0
        {
            let group = if kind == 4 {
                "BodyUpgradeHoodNames"
            } else {
                "BodyUpgradeTaillightsNames"
            };
            let idx = (p.get_global("selected3").int() - 1).max(0) as usize;
            return (entry(p, group, idx).text(), idx == 0);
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
                body.choose(k, n)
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
        let owned = body.owned_mask(part.kind);
        let cost = if part.mesh == 0 || owned & (1 << part.mesh) != 0 {
            0
        } else {
            part.price
        };
        if cost < 0 || cost > c.kb.money || old >= 24 {
            return None;
        }
        let money = c.kb.money - cost;
        if s.player.get_global("Fortune").text() != format!("${money}.00") {
            return None;
        }
        record.spent = record.spent.checked_add(cost)?;
        body.choose(part.kind, part.mesh);
        body.remember(part.kind, (1 << old) | (1 << part.mesh));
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
        catalog.current[part.kind] = part.mesh;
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

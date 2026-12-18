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
        Some(Self {
            parts,
            current,
            preview: None,
        })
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
            return (id.clone(), id == "Body Upgrades");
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

    pub(super) fn preview(&mut self, app: &mut App, p: &flash::Player) {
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

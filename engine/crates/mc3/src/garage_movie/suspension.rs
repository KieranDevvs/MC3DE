//! Chassis options outside the ordinary performance price tables.
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::*;

const TYPES: [(&str, &str, usize); 2] = [("Airbags", "Airbag", 6), ("Hydraulics", "Hydraulics", 2)];

fn cell(p: &flash::Player, key: &str, i: usize) -> Value {
    match p.get_global(key) {
        Value::Object(o) => p.get(o, &i.to_string()),
        _ => Value::Undefined,
    }
}

// FUN_00327D08 uses bit 0x28 + 4 * item. All nonzero air patterns share a purchase.
fn owned(rec: &CarRecord, cfg: &Upgrades, item: usize) -> bool {
    cfg.level(5, item) != 0 || rec.owns(5, item, item as u8)
}

pub(super) fn sync(p: &mut flash::Player, cfg: &Upgrades, rec: &CarRecord) {
    for (item, (name, prefix, count)) in TYPES.into_iter().enumerate() {
        let active = cfg.level(5, item);
        let status = format!("{prefix}Status");
        let Value::Object(o) = p.get_global(&status) else {
            continue;
        };
        let len = (p.get(o, "length").int().max(0) as usize).min(count);
        p.set_global(&format!("CurrentLevel{name}"), Value::Int(active.into()));
        for row in 0..len {
            let v = if row == active as usize {
                4
            } else if row == 0 || owned(rec, cfg, item) {
                3
            } else if dollars(&cell(p, &format!("{prefix}Price"), row).text()) > 0 {
                2
            } else {
                0
            };
            p.set_global_elem(&status, row, Value::Int(v));
        }
    }
}

pub(super) fn label(p: &flash::Player, id: String, item: i32) -> (String, bool) {
    let Some(&(_, prefix, count)) = TYPES.iter().find(|(name, _, _)| *name == id) else {
        return (id, false);
    };
    if item == 0 {
        return (
            id,
            matches!(p.get_global(&format!("{prefix}Status")), Value::Object(_)),
        );
    }
    let row = (p.get_global("selected3").int() - 1) as usize;
    if row >= count {
        return (id, false);
    }
    let status = cell(p, &format!("{prefix}Status"), row).int();
    let key = cell(p, &format!("{prefix}Names"), row).text();
    if p.get_global("boxisonscreen").int() == 1 {
        let brand = (p.get_global("selected4").int() - 1) as usize;
        let text = cell(p, &format!("{prefix}Brand"), brand).text();
        if !text.is_empty() {
            return (text, true);
        }
    }
    (key, matches!(status, 2 | 3))
}

/// The previous frame's menu values (garage +0x4A8 and +0x4C4) and the demo's clock DAT_006179C0.
#[derive(Default)]
pub(super) struct Demo {
    choice2: i32,
    selected3: i32,
    clock: f32,
}

impl Demo {
    /// FUN_00330E90 / FUN_00330F98's tests: two menus deep (Chassis, then Airbags 0x2B or Hydraulics 0x2C).
    pub(super) fn view(&mut self, p: &flash::Player, cfg: &Upgrades, dt: f32) -> crate::vehicle::SuspensionView {
        let n = |k: &str| p.get_global(k).int();
        let (choice2, row) = (n("choice2"), n("selected3"));
        let (entered, moved) = (choice2 != self.choice2, row != self.selected3);
        (self.choice2, self.selected3) = (choice2, row);
        self.clock += dt;
        let mut v = crate::vehicle::SuspensionView {
            air_usable: Some(cfg.level(5, 0) != 0),
            hydraulics_usable: Some(cfg.level(5, 1) != 0),
            ..Default::default()
        };
        if n("choice1") != 3 || choice2 < 1 || n("choice3") > 0 || row < 1 {
            return v;
        }
        match cell(p, "ChassisUpgradeNames", choice2 as usize - 1).text().as_str() {
            "Airbags" => {
                v.air_usable = Some(1 < row);
                if !moved && n("arc_increment") != 1 {
                    v.air = crate::carsim::airride::pattern_named(&cell(p, "AirbagNames", row as usize - 1).text());
                }
            }
            "Hydraulics" => {
                v.hydraulics_usable = Some(row == 2);
                if row == 2 {
                    if entered || moved {
                        self.clock = 0.0;
                    }
                    v.hydraulics = Some(self.clock);
                }
            }
            _ => {}
        }
        v
    }
}

pub(super) fn sale(
    s: &Screen,
    mut rec: CarRecord,
    money: i32,
) -> Option<(Upgrades, CarRecord, i32)> {
    let p = &s.player;
    if p.get_global("choice1").int() != 3 {
        return None;
    }
    let row = usize::try_from(p.get_global("selected2").int() - 1).ok()?;
    let name = cell(p, "ChassisUpgradeNames", row).text();
    let item = TYPES.iter().position(|(key, _, _)| *key == name)?;
    let (_, prefix, count) = TYPES[item];
    let status = format!("{prefix}Status");
    let mut installed = (0..count).filter(|&i| cell(p, &status, i).int() == 4);
    let level = installed.next()?;
    if installed.next().is_some() || s.cfg.level(5, item) as usize == level {
        return None;
    }
    let cost = if level == 0 || owned(&rec, &s.cfg, item) {
        0
    } else {
        let amount = dollars(&cell(p, &format!("{prefix}Price"), level).text());
        if amount <= 0 {
            return None;
        }
        amount
    };
    if cost > money {
        return None;
    }
    let mut balance = money - cost;
    if p.get_global("Fortune").text() != format!("${balance}.00") {
        return None;
    }
    let mut cfg = s.cfg.clone();
    cfg.set_level(5, item, level as u8);
    rec.spent = rec.spent.checked_add(cost)?;
    Shop {
        cfg: &mut cfg,
        rec: &mut rec,
        prices: &s.prices,
        money: &mut balance,
        perf_menu: true,
        airbag_pattern: None,
        dirty: false,
    }
    .installed(5, item);
    Some((cfg, rec, balance))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_rows_share_air_purchase_but_not_hydraulics() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/flash/ms_vp_impalass_96.pck");
        if !file.on_disk() {
            return;
        }
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        let mut cfg = Upgrades::default();
        cfg.set_level(5, 0, 2);
        sync(&mut p, &cfg, &CarRecord::default());
        assert_eq!(cell(&p, "AirbagStatus", 2).int(), 4);
        assert_eq!(cell(&p, "AirbagStatus", 5).int(), 3);
        assert_eq!(cell(&p, "HydraulicsStatus", 1).int(), 2);
        assert_eq!(dollars(&cell(&p, "HydraulicsPrice", 1).text()), 1850);
        assert_eq!(dollars(&cell(&p, "AirbagPrice", 1).text()), 1400);
        // The demo: the hydraulics' second row restarts the clock, then runs it; the airbags show a settled row.
        let row = |key: &str, name: &str| (0..8).find(|&i| cell(&p, key, i).text() == name).unwrap() as i32 + 1;
        let (hyd, air) = (row("ChassisUpgradeNames", "Hydraulics"), row("ChassisUpgradeNames", "Airbags"));
        let patterns: Vec<_> = (0..6).map(|i| crate::carsim::airride::pattern_named(&cell(&p, "AirbagNames", i).text())).collect();
        // The menu has its own order, so the pattern goes by name (FUN_004B5AB8 on list 0x24).
        assert_eq!(patterns, [255, 0, 4, 3, 1, 2].map(Some));
        let mut d = Demo::default();
        let mut at = |choice2, row| {
            for (k, v) in [("choice1", 3), ("choice2", choice2), ("choice3", 0), ("selected3", row), ("arc_increment", 0)] {
                p.set_global(k, Value::Int(v));
            }
            d.view(&p, &Upgrades::default(), 0.25)
        };
        assert_eq!(at(0, 1).hydraulics, None);
        assert_eq!((at(hyd, 1).hydraulics, at(hyd, 2).hydraulics, at(hyd, 2).hydraulics), (None, Some(0.0), Some(0.25)));
        assert_eq!(at(hyd, 2).hydraulics_usable, Some(true));
        assert_eq!((at(air, 3).air, at(air, 3).air), (None, Some(4)));
        assert_eq!(at(0, 1).air_usable, Some(false));
    }
}

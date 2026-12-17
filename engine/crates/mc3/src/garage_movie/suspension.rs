//! Chassis options outside the ordinary performance price tables.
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
        if !file.exists() {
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
    }
}

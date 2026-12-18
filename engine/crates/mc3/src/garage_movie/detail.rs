//! Plate styles use customplates.txt order. Vinyl IDs index the all block of decaltextures.txt.
use super::{paint::entry, *};
use mc3_assets::plate::{PlateStyle, parse_styles};

pub(super) struct Catalog {
    styles: Vec<PlateStyle>,
    pending: Option<Item>,
    vinyls: Vec<String>,
    packs: Option<mc3_assets::vinyl::VinylPacks>,
    model: String,
}
#[derive(Clone, Copy)]
enum Item {
    Plate(u8),
    Vinyl(u16, i32),
}
fn category(p: &flash::Player, row: i32) -> String {
    let name = entry(p, "VinylUpgradesNames", row);
    if name == "VinylManufacturer" {
        "Manufacturer".into()
    } else {
        name
    }
}
fn vinyl_names(file: &str) -> Vec<String> {
    file.split_once('{')
        .and_then(|(_, body)| body.split_once('}'))
        .map_or_else(Vec::new, |(body, _)| {
            body.split_whitespace()
                .map(str::to_ascii_lowercase)
                .collect()
        })
}
fn vinyl_index(names: &[String], model: &str, id: &str) -> Option<u16> {
    if id.is_empty() {
        return None;
    }
    let base = id.to_ascii_lowercase();
    let specific = format!("{}_{}", base, model.strip_prefix("vp_").unwrap_or(model));
    names
        .iter()
        .position(|v| v == &specific)
        .or_else(|| names.iter().position(|v| v == &base))
        .and_then(|i| i.try_into().ok())
}
pub(super) fn label(p: &flash::Player) -> String {
    let n = |key| p.get_global(key).int();
    if n("choice1") == 0 {
        entry(p, "UpgradeTypesNames", n("selected1"))
    } else if n("choice1") == 4 {
        if n("choice2") == 0 {
            entry(p, "VinylChoiceNames", n("selected2"))
        } else if n("choice3") == 0 {
            entry(p, "VinylUpgradesNames", n("selected3"))
        } else {
            entry(
                p,
                &format!("{}VinylNames", category(p, n("choice3"))),
                n("selected4"),
            )
        }
    } else if n("choice2") == 0 {
        entry(p, "LicencePlateUpgradeNames", n("selected2"))
    } else {
        entry(p, "LicencePlatesStyleNames", n("selected3"))
    }
}
impl Catalog {
    fn sync_owned(&self, p: &mut flash::Player, record: &CarRecord) {
        let length = |p: &flash::Player, key: &str| match p.get_global(key) {
            Value::Object(o) => p.get(o, "length").int().clamp(0, 2640),
            _ => 0,
        };
        if record.visual_owned.is_empty() { return; }
        for group in 1..=length(p, "VinylUpgradesNames") {
            let key = category(p, group);
            let names = format!("{key}VinylNames");
            let status = format!("{key}VinylStatus");
            for row in 1..=length(p, &names) {
                let id = entry(p, &names, row);
                let Some(index) = vinyl_index(&self.vinyls, &self.model, &id) else { continue };
                if record.owns_vinyl(index) && matches!(entry(p, &status, row).as_str(), "1" | "2") {
                    p.set_global_elem(&status, (row - 1) as usize, Value::Int(3));
                }
            }
        }
    }

    pub(super) fn new(app: &App, p: &mut flash::Player) -> Option<Self> {
        let file = std::path::Path::new(app.game.tune_dir.as_deref()?)
            .join("vehicle/customdata/customplates.txt");
        let styles = parse_styles(&mc3_assets::overlay::read_to_string(&file).ok()?);
        let vinyls = mc3_assets::overlay::read_to_string(file.with_file_name("decaltextures.txt"))
            .map(|s| vinyl_names(&s))
            .unwrap_or_default();
        let dir = std::path::Path::new(app.game.tune_dir.as_deref()?)
            .parent()?
            .join("resources/vehicle");
        let packs = (|| {
            let packs = mc3_assets::vinyl::VinylPacks::new(
                mc3_assets::overlay::read(dir.join("decal.pck")).ok()?,
                mc3_assets::overlay::read(dir.join("decal.ppf")).ok()?,
            )
            .ok()?;
            (packs.count().ok()? == vinyls.len()).then_some(packs)
        })();
        let catalog = Self {
            styles,
            vinyls,
            packs,
            model: sound::vp_name(app.args.car.as_deref()?),
            pending: None,
        };
        if let Some(save) = &app.game.save {
            catalog.sync_owned(p, &save.car_record(&catalog.model));
        }
        Some(catalog)
    }
    pub(super) fn select(&mut self, p: &flash::Player) -> (String, bool) {
        let n = |key| p.get_global(key).int();
        if n("boxisonscreen") == 0 {
            self.pending = None;
        }
        let id = label(p);
        if n("choice1") == 0 {
            return (
                id,
                n("selected1") == 1 || (n("selected1") == 4 && self.packs.is_some()),
            );
        }
        if n("choice2") == 0 {
            return (id, n("selected2") == 1);
        }
        if n("choice1") == 4 {
            if n("choice3") == 0 {
                return (id.clone(), !id.is_empty());
            }
            let row = n("selected4");
            let key = category(p, n("choice3"));
            let price = entry(p, &format!("{key}VinylPrice"), row);
            let status = entry(p, &format!("{key}VinylStatus"), row);
            let cost = if status == "3" { 0 } else { dollars(&price) };
            if n("boxisonscreen") == 0
                && matches!(status.as_str(), "1" | "2" | "3")
                && (cost > 0 || price == "$0.00" || status == "3")
            {
                self.pending =
                    vinyl_index(&self.vinyls, &self.model, &id).map(|i| Item::Vinyl(i, cost));
            }
            return (id, self.pending.is_some());
        }
        let row = n("selected3");
        if n("boxisonscreen") == 0 && entry(p, "LicencePlatesStylePrice", row) == "$0.00" {
            self.pending = self
                .styles
                .iter()
                .position(|style| style.name.eq_ignore_ascii_case(&id))
                .and_then(|i| u8::try_from(i).ok())
                .map(Item::Plate);
        }
        (id, self.pending.is_some())
    }
    pub(super) fn install(&mut self, app: &mut App, p: &mut flash::Player) -> Option<i32> {
        p.set_global("gotoinstallation", Value::Int(0));
        let item = self.pending.take()?;
        let cost = match item {
            Item::Plate(_) => 0,
            Item::Vinyl(i, price) => {
                if i != 0 {
                    let packs = self.packs.as_ref()?;
                    packs.info(i as usize).ok()??;
                    packs.clean(i as usize).ok()??;
                }
                price
            }
        };
        apply_finish(app, p, cost, |body, record| match item {
            Item::Plate(i) => body.plate = Some(i),
            Item::Vinyl(i, _) => {
                record.remember_vinyl(i);
                body.vinyl = Some(i);
                body.vinyl_colors = None;
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owned_design_is_free_in_the_350z_movie() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = assets.join("flash/ds_vp_350z_04.pck");
        let names = assets.join("tune/vehicle/customdata/decaltextures.txt");
        if !file.exists() || !names.exists() { return; }
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        let catalog = Catalog {
            styles: Vec::new(), pending: None, packs: None, model: "vp_350z_04".into(),
            vinyls: vinyl_names(&std::fs::read_to_string(names).unwrap()),
        };
        let mut record = CarRecord::default();
        record.remember_vinyl(348);
        for group in 1..=32 {
            let key = category(&p, group);
            if key.is_empty() || key == "undefined" { continue; }
            let names = format!("{key}VinylNames");
            let status = format!("{key}VinylStatus");
            let Value::Object(rows) = p.get_global(&names) else { continue };
            for row in 1..=p.get(rows, "length").int() {
                if vinyl_index(&catalog.vinyls, &catalog.model, &entry(&p, &names, row)) != Some(348) { continue; }
                assert!(matches!(entry(&p, &status, row).as_str(), "1" | "2"));
                catalog.sync_owned(&mut p, &record);
                assert_eq!(entry(&p, &status, row), "3");
                return;
            }
        }
        panic!("missing previously purchased 350Z design");
    }

    #[test]
    fn vinyl_purchases_share_a_byte_without_touching_performance() {
        let mut record = CarRecord::default();
        for index in [1, 7, 1, 2639, 2640] { record.remember_vinyl(index); }
        let bytes = record.to_bytes();
        assert_eq!(bytes[0x25], 0x82);
        assert_eq!(bytes[0x16e], 0x80);
        assert_eq!(bytes[0x16f], 0);
        let restored = CarRecord::from_bytes(&bytes);
        assert!(restored.owns_vinyl(1) && restored.owns_vinyl(7) && restored.owns_vinyl(2639));
        assert!(!restored.owns_vinyl(2) && !restored.owns_vinyl(2640));
    }

    #[test]
    fn match_model_before_base() {
        let names = vinyl_names("all { nodecal stripe stripe_demo } sports { stripe2 }");
        assert_eq!(vinyl_index(&names, "vp_demo", "stripe"), Some(2));
        assert_eq!(vinyl_index(&names, "vp_car", "stripe"), Some(1));
        assert_eq!(vinyl_index(&names, "vp_car", "stripe2"), None);
    }
}

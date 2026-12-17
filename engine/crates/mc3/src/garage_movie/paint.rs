//! Only accept free presets with a matching decal.pck job.
use super::*;
use mc3_assets::paint::{PaintJob, paint_map};

pub(super) struct Catalog {
    groups: Vec<Vec<PaintJob>>,
    installed: PaintJob,
    preview: Option<[u8; 2]>,
}
pub(super) fn entry(p: &flash::Player, key: &str, row: i32) -> String {
    match p.get_global(key) {
        Value::Object(o) if row > 0 => p.get(o, &(row - 1).to_string()).text(),
        _ => String::new(),
    }
}
impl Catalog {
    pub(super) fn new(app: &App) -> Option<Self> {
        let dir = std::path::Path::new(app.game.tune_dir.as_deref()?)
            .parent()?
            .join("resources/vehicle");
        let packs = mc3_assets::vinyl::VinylPacks::new(
            mc3_assets::overlay::read(dir.join("decal.pck")).ok()?,
            mc3_assets::overlay::read(dir.join("decal.ppf")).ok()?,
        )
        .ok()?;
        Some(Self {
            groups: PaintJob::groups(&packs).ok()?,
            installed: app.game.car_paint.as_ref()?.0.clone(),
            preview: None,
        })
    }
    pub(super) fn resolve(&self, p: &flash::Player) -> (String, bool, Option<[u8; 2]>) {
        let n = |key| p.get_global(key).int();
        if n("choice1") == 0 {
            let id = entry(p, "UpgradeTypesNames", n("selected1"));
            let enabled = id == "Paint";
            return (id, enabled, None);
        }
        let kind = n("choice2");
        if kind == 0 {
            return (
                entry(p, "PaintTypeNames", n("selected2")),
                (1..=5).contains(&n("selected2")),
                None,
            );
        }
        let Some(key) = ["MTL", "GL", "Met", "Prl", "CS"].get((kind - 1) as usize) else {
            return (String::new(), false, None);
        };
        let row = n("selected3");
        let id = entry(p, &format!("Color{key}Names"), row);
        let price = entry(p, &format!("Color{key}Price"), row);
        let found = if price == "$0.00" && !id.is_empty() && id != "custom" {
            self.groups.iter().enumerate().find_map(|(g, group)| {
                group
                    .iter()
                    .position(|j| j.name == id)
                    .map(|i| [g as u8, i as u8])
            })
        } else {
            None
        };
        (id, found.is_some(), found)
    }
    fn show(&mut self, app: &mut App, next: Option<[u8; 2]>) {
        if self.preview == next {
            return;
        }
        self.preview = next;
        let job = next.map_or(&self.installed, |[g, i]| {
            &self.groups[g as usize][i as usize]
        });
        if let Some((active, map, _)) = &mut app.game.car_paint {
            *active = job.clone();
            *map = paint_map(job);
        }
    }
    pub(super) fn select(&mut self, app: &mut App, p: &flash::Player) -> (String, bool) {
        let (name, enabled, next) = self.resolve(p);
        if p.get_global("boxisonscreen").int() == 0 {
            self.show(app, next);
        }
        (name, enabled)
    }
    pub(super) fn install(&mut self, app: &mut App, p: &mut flash::Player) {
        p.set_global("gotoinstallation", Value::Int(0));
        if let (Some([g, i]), Some(save)) = (self.preview, app.game.save.as_mut()) {
            if p.get_global("Fortune").text() == format!("${}.00", save.money) {
                if let Some(slot) = current_slot_mut(save, &app.args) {
                    slot.body.paint = self.preview;
                    app.args.body = slot.body;
                    app.game.save_changed = true;
                    self.installed = self.groups[g as usize][i as usize].clone();
                    log::info!("garage paint {}", self.installed.name);
                }
            }
        }
        self.show(app, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gloss_movie_named_preset_and_custom_gate() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = dir.join("flash/ps_vp_350z_04.pck");
        if !file.exists() {
            return;
        }
        let read = |name: &str| {
            mc3_assets::overlay::read(dir.join("resources/vehicle").join(name)).unwrap()
        };
        let packs =
            mc3_assets::vinyl::VinylPacks::new(read("decal.pck"), read("decal.ppf")).unwrap();
        let groups = PaintJob::groups(&packs).unwrap();
        let catalog = Catalog {
            installed: groups[0][0].clone(),
            groups,
            preview: None,
        };
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        p.set_global("system", Value::Str("ps2".into()));
        for pad in [0, 64, 8192, 64] {
            for frame in 0..40 {
                p.set_pad(if frame == 0 { pad } else { 0 });
                p.update(0.033).unwrap();
            }
        }
        let (name, enabled, key) = catalog.resolve(&p);
        assert_eq!(name, "yellowgloss");
        assert!(enabled);
        let [g, i] = key.unwrap();
        assert_eq!(catalog.groups[g as usize][i as usize].name, name);
        p.set_global("selected3", Value::Int(10));
        assert_eq!(catalog.resolve(&p), ("custom".to_string(), false, None));
    }
}

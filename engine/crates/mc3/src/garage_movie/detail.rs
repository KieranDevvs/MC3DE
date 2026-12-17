//! Licence plate backgrounds use customplates.txt file order, not Flash row order.
use super::{paint::entry, *};
use mc3_assets::plate::{PlateStyle, parse_styles};

pub(super) struct Catalog {
    styles: Vec<PlateStyle>,
    pending: Option<u8>,
}
pub(super) fn label(p: &flash::Player) -> String {
    let n = |key| p.get_global(key).int();
    if n("choice1") == 0 {
        entry(p, "UpgradeTypesNames", n("selected1"))
    } else if n("choice2") == 0 {
        entry(p, "LicencePlateUpgradeNames", n("selected2"))
    } else {
        entry(p, "LicencePlatesStyleNames", n("selected3"))
    }
}
impl Catalog {
    pub(super) fn new(app: &App) -> Option<Self> {
        let file = std::path::Path::new(app.game.tune_dir.as_deref()?)
            .join("vehicle/customdata/customplates.txt");
        let styles = parse_styles(&mc3_assets::overlay::read_to_string(file).ok()?);
        Some(Self {
            styles,
            pending: None,
        })
    }
    pub(super) fn select(&mut self, p: &flash::Player) -> (String, bool) {
        let n = |key| p.get_global(key).int();
        if n("boxisonscreen") == 0 {
            self.pending = None;
        }
        let id = label(p);
        if n("choice1") == 0 {
            return (id, n("selected1") == 1);
        }
        if n("choice2") == 0 {
            return (id, n("selected2") == 1);
        }
        let row = n("selected3");
        if n("boxisonscreen") == 0 && entry(p, "LicencePlatesStylePrice", row) == "$0.00" {
            self.pending = self
                .styles
                .iter()
                .position(|style| style.name.eq_ignore_ascii_case(&id))
                .and_then(|i| u8::try_from(i).ok());
        }
        (id, self.pending.is_some())
    }
    pub(super) fn install(&mut self, app: &mut App, p: &mut flash::Player) -> Option<()> {
        p.set_global("gotoinstallation", Value::Int(0));
        let index = self.pending.take()?;
        let save = app.game.save.as_mut()?;
        if p.get_global("Fortune").text() != format!("${}.00", save.money) {
            return None;
        }
        let slot = current_slot_mut(save, &app.args)?;
        slot.body.plate = Some(index);
        app.args.body = slot.body;
        app.game.save_changed = true;
        log::info!("garage plate {}", self.styles[index as usize].name);
        Some(())
    }
}

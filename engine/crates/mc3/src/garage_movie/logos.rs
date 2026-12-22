//! Detail Shop image strips. FUN_004AF280 slots 1 and 2 use separate name lists.
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::{paint::entry, *};
use mc3_assets::{plate, vinyl::VinylPacks};

#[derive(Default)]
pub(super) struct Shop {
    preview: Option<Purchase>,
    rows: Option<(usize, String)>,
    lists: Option<[Vec<String>; 2]>,
    cfg: Option<mc3_assets::tune::Tune>,
    pub lettering: lettering::Editor,
    /// The menu path and highlighted row when the list behind it was last put on its fitted row.
    opened: Option<[i32; 4]>,
}

/// The logo list behind the highlighted row (FUN_003312D0; customisation.md "The row a list opens on"): its menu
/// path and row, strip, arrays and the `selected` it opens at. `Badges_Sides` / `Badges_Rear` (0x61 / 0x62, slot 2,
/// index 10 / 11: strips 12 / 13), `Sides slot N` (0x15.., slot 2, index N − 1: strip N + 1), and under a window the
/// `Manufacturer` and `Parts` categories (0x80 / 0x81, slot 1, index 0 under `Front Window` 0x13, 1 under `Rear Window`
/// 0x14: strips 0 / 1).
fn behind(p: &flash::Player) -> Option<([i32; 4], usize, &'static str, &'static str)> {
    let n = |k| p.get_global(k).int();
    let (group, choice, pos) = (detail::group(p, "choice1"), n("choice2"), n("choice3"));
    match (group, choice, pos) {
        (3, 0, _) if n("choice1") > 0 => {
            let a = n("selected2");
            matches!(a, 1 | 2).then_some(([3, 0, 0, a], 11 + a as usize, "Badges", "selected3"))
        }
        (2, 2, 0) => {
            let b = n("selected3");
            (1..=10).contains(&b).then_some(([2, 2, 0, b], b as usize + 1, "DecalSideCategory1", "selected4"))
        }
        (2, 1, 1 | 2) if n("choice4") == 0 => {
            let c = n("selected4");
            let key = match c {
                1 => "DecalFrontWindowCategory1",
                2 => "DecalFrontWindowCategory2",
                _ => return None,
            };
            Some(([2, 1, pos, c], pos as usize - 1, key, "selected5"))
        }
        _ => None,
    }
}

/// The row of `key`'s list named as strip `strip`'s fitted logo (FUN_004AF280 slots 1 / 2: the `big` or `logos`
/// name at the strip's short, config +0x74 + 2 · strip), else 1.
fn fitted_row(p: &flash::Player, key: &str, tables: &[Vec<String>; 2], logos: &[i16; 14], strip: usize) -> i32 {
    let names = format!("{key}Names");
    let name = usize::try_from(logos[strip]).ok().and_then(|i| tables[usize::from(strip >= 2)].get(i));
    let Value::Object(o) = p.get_global(&names) else { return 1 };
    let len = p.get(o, "length").int().clamp(0, 200);
    name.and_then(|name| (1..=len).find(|&r| entry(p, &names, r).eq_ignore_ascii_case(name))).unwrap_or(1)
}

#[derive(Clone, Copy)]
pub(super) struct Purchase {
    strip: usize,
    logos: [i16; 14],
    pub cost: i32,
}

impl Purchase {
    pub fn install(self, body: &mut Body, record: &mut CarRecord) {
        body.logos = Some(self.logos);
        // FUN_004AE5E0 slot 1 switches the window's lettering off.
        if let Some(on) = body.lettering.as_mut().and_then(|t| t.on.get_mut(self.strip)) {
            *on = 0;
        }
        record.remember_logo(self.strip, self.logos[self.strip] as usize);
    }
}

struct Row {
    strip: usize,
    key: &'static str,
    status: &'static str,
    row: i32,
}

fn route(p: &flash::Player) -> Result<Row, (String, bool)> {
    let n = |k| p.get_global(k).int();
    let menu = |key, row, enabled| Err((entry(p, key, row), enabled));
    let (group, choice, pos, cat) = (detail::group(p, "choice1"), n("choice2"), n("choice3"), n("choice4"));
    let (a, b, c) = (n("selected2"), n("selected3"), n("selected4"));
    match (group, choice, pos, cat) {
        (3, 0, _, _) => menu("BadgesPositionsNames", a, matches!(a, 1 | 2)),
        (3, 1 | 2, _, _) => Ok(Row {
            strip: 11 + choice as usize,
            key: "Badges",
            row: b,
            status: if choice == 1 {
                "BadgesSidesStatus"
            } else {
                "BadgesRearStatus"
            },
        }),
        (2, 0, _, _) => menu("DecalChoiceNames", a, (1..=4).contains(&a)),
        (2, 1, 0, _) => menu("DecalPositionsWindowNames", b, matches!(b, 1 | 2)),
        (2, 2, 0, _) => menu("DecalPositionsBodyNames", b, (1..=10).contains(&b)),
        (2, 1, 1 | 2, 0) => menu("DecalCategoryNames", c, (1..=3).contains(&c)),
        (2, 1, 1 | 2, 1 | 2) => Ok(Row {
            strip: pos as usize - 1,
            row: n("selected5"),
            key: if cat == 1 {
                "DecalFrontWindowCategory1"
            } else {
                "DecalFrontWindowCategory2"
            },
            status: if cat == 1 {
                "DecalFrontWindowCategory1Status"
            } else {
                "DecalFrontWindowCategory2Status"
            },
        }),
        (2, 2, 1..=10, _) => Ok(Row {
            strip: pos as usize + 1,
            row: c,
            key: "DecalSideCategory1",
            status: "DecalSideCategory1Status",
        }),
        _ => Err((String::new(), false)),
    }
}

pub(super) fn label(p: &flash::Player) -> String {
    if let Some(label) = lettering::label(p) {
        return label;
    }
    match route(p) {
        Ok(r) => entry(p, &format!("{}Names", r.key), r.row),
        Err((label, _)) => label,
    }
}

pub(super) fn texture(app: &App) -> Option<(usize, &mc3_assets::TextureData)> {
    let scene = app.game.car_scene.as_ref()?;
    let i = scene
        .materials
        .iter()
        .find(|m| m.slot.as_deref() == Some("__logo__"))?
        .base?;
    Some((i, scene.textures.get(i)?))
}

fn list(text: &str, name: &str) -> Vec<String> {
    text.split_once(name)
        .and_then(|(_, t)| t.split_once('{'))
        .and_then(|(_, t)| t.split_once('}'))
        .map(|(t, _)| t.split_whitespace().map(str::to_ascii_lowercase).collect())
        .unwrap_or_default()
}

/// The car's logo strips: the saved version's, else its `.carcfg`'s.
fn fitted(app: &App, cfg: &mc3_assets::tune::Tune) -> [i16; 14] {
    app.args.body.logos.unwrap_or_else(|| {
        std::array::from_fn(|i| cfg.get("Logos").and_then(|l| l.get(i)).and_then(|v| v.parse().ok()).unwrap_or_default())
    })
}

impl Shop {
    /// The statuses the custom decal and the decal colours share with the rest of the Decals menu.
    pub fn sync(&mut self, app: &App, p: &mut flash::Player) {
        if self.cfg.is_none() {
            self.cfg = crate::player_carcfg(&app.args);
        }
        if let Some(cfg) = &self.cfg {
            lettering::sync(app, p, &fitted(app, cfg));
        }
    }

    fn tables(&mut self, app: &App) -> Option<&[Vec<String>; 2]> {
        if self.lists.is_none() {
            let path = std::path::Path::new(app.game.tune_dir.as_deref()?)
                .join("vehicle/customdata/logotextures.txt");
            let text = mc3_assets::overlay::read_to_string(path).ok()?;
            self.lists = Some([list(&text, "big"), list(&text, "logos")]);
        }
        self.lists.as_ref()
    }

    /// FUN_003311A8 / FUN_003312D0 → FUN_0032A710: the logo list behind the highlighted row opens on the strip's
    /// fitted logo, else on row 1.
    pub fn open_on_fitted(&mut self, app: &App, p: &mut flash::Player, packs: Option<&VinylPacks>) {
        if let Some(now) = lettering::fonts_behind(p) {
            if self.opened.replace(now) != Some(now) {
                p.set_global("selected6", Value::Int(lettering::font_row(app, p, packs)));
            }
            return;
        }
        let Some((now, strip, key, target)) = behind(p) else { return };
        if self.opened.replace(now) == Some(now) {
            return;
        }
        if self.cfg.is_none() {
            self.cfg = crate::player_carcfg(&app.args);
        }
        let logos = self.cfg.as_ref().map(|cfg| fitted(app, cfg));
        let row = match (logos, self.tables(app)) {
            (Some(logos), Some(tables)) => fitted_row(p, key, tables, &logos, strip),
            _ => 1,
        };
        p.set_global(target, Value::Int(row));
    }

    pub fn restore(&mut self, app: &mut App) {
        self.rows = None;
        if self.preview.take().is_some() {
            app.game.garage_texture_update =
                texture(app).map(|(index, data)| (index, data.rgba.clone()));
        }
    }

    pub fn select(
        &mut self,
        app: &mut App,
        p: &mut flash::Player,
        packs: Option<&VinylPacks>,
    ) -> (bool, Option<Purchase>) {
        let row = match route(p) {
            Ok(row) => row,
            Err((_, enabled)) => {
                self.restore(app);
                return (enabled, None);
            }
        };
        let purchase = packs.and_then(|packs| self.resolve(app, p, packs, row));
        if purchase.is_none() && self.preview.is_some() {
            self.restore(app);
        }
        (purchase.is_some(), purchase)
    }

    fn resolve(
        &mut self,
        app: &mut App,
        p: &mut flash::Player,
        packs: &VinylPacks,
        r: Row,
    ) -> Option<Purchase> {
        let names = format!("{}Names", r.key);
        self.tables(app)?;
        let table = &self.lists.as_ref()?[usize::from(r.strip >= 2)];
        let lookup = |p: &flash::Player, row| {
            let name = entry(p, &names, row);
            table.iter().position(|t| t.eq_ignore_ascii_case(&name))
        };
        let index = lookup(p, r.row)?;
        if self.cfg.is_none() {
            self.cfg = crate::player_carcfg(&app.args);
        }
        let cfg = self.cfg.as_ref()?;
        let mut logos = fitted(app, cfg);
        let text = lettering::fitted(app);
        if self
            .rows
            .as_ref()
            .is_none_or(|(strip, key)| *strip != r.strip || key != r.key)
        {
            let record = app
                .game
                .save
                .as_ref()?
                .car_record(&sound::vp_name(app.args.car.as_deref()?));
            let Value::Object(rows) = p.get_global(&names) else {
                return None;
            };
            for i in 1..=p.get(rows, "length").int().clamp(0, 136) {
                let Some(id) = lookup(p, i) else { continue };
                if !matches!(entry(p, r.status, i).as_str(), "2" | "3" | "4") {
                    continue;
                }
                let code = if (logos[r.strip] == id as i16 && text.on.get(r.strip).is_none_or(|on| *on == 0))
                    || (r.strip >= 12 && logos[r.strip] == 0 && i == 1)
                {
                    4
                } else if i == 1 || record.owns_logo(r.strip, id) {
                    3
                } else {
                    2
                };
                p.set_global_elem(r.status, (i - 1) as usize, Value::Int(code));
            }
            self.rows = Some((r.strip, r.key.into()));
        }
        let price = entry(p, &format!("{}Price", r.key), r.row);
        let cost = match entry(p, r.status, r.row).as_str() {
            "2" if dollars(&price) > 0 => dollars(&price),
            "3" => 0,
            _ => return None,
        };
        logos[r.strip] = index.try_into().ok()?;
        if let Some(old) = self
            .preview
            .filter(|old| old.strip == r.strip && old.logos == logos && old.cost == cost)
        {
            return Some(old);
        }
        let field = if r.strip < 2 {
            plate::ROOT_BIG_LOGOS
        } else {
            plate::ROOT_LOGOS
        };
        let (name, _) = plate::logo_texture(packs, field, index).ok()?;
        if !table[index].eq_ignore_ascii_case(&name) {
            return None;
        }
        let mut cfg = cfg.clone();
        cfg.set_i16_list("Logos", &logos);
        let mut text = text;
        if let Some(on) = text.on.get_mut(r.strip) {
            *on = 0;
        }
        text.apply(&mut cfg);
        let rgba = plate::car_logos(packs, &cfg).ok()?.rgba();
        let (slot, old) = texture(app)?;
        if old.rgba.len() != rgba.len() {
            return None;
        }
        app.game.garage_texture_update = Some((slot, rgba));
        self.preview = Some(Purchase {
            strip: r.strip,
            logos,
            cost,
        });
        self.preview
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_logo_sets_and_strip_positions() {
        let mut body = Body::default();
        let mut record = CarRecord::default();
        for (strip, index) in [(1, 17), (11, 18), (13, 75)] {
            let mut logos = body.logos.unwrap_or_default();
            logos[strip] = index;
            Purchase {
                strip,
                logos,
                cost: 200,
            }
            .install(&mut body, &mut record);
        }
        let mut options = vec![0; crate::ps2save::OPTIONS_SIZE];
        crate::ps2save::put_body(&mut options, 0, body);
        let saved = crate::ps2save::read_body(&options, 0);
        assert_eq!(
            saved.logos.unwrap(),
            [0, 17, 0, 0, 0, 0, 0, 0, 0, 0, 0, 18, 0, 75]
        );
        let loaded = CarRecord::from_bytes(&record.to_bytes());
        assert!(loaded.owns_logo(0, 17));
        assert!(!loaded.owns_logo(2, 17));
        assert!(loaded.owns_logo(2, 18));
        assert!(loaded.owns_logo(12, 75));
        assert!(!loaded.owns_logo(0, 136));
        assert!(!loaded.owns_logo(2, 96));
    }

    #[test]
    fn logo_lists_open_on_the_strips_fitted_logo() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = assets.join("flash/ds_vp_350z_04.pck");
        let names = assets.join("tune/vehicle/customdata/logotextures.txt");
        if !file.on_disk() || !names.on_disk() { return; }
        let text = mc3_assets::fs::read_to_string(names).unwrap();
        let tables = [list(&text, "big"), list(&text, "logos")];
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        let top = |p: &flash::Player, name: &str| (1..20).find(|&r| entry(p, "UpgradeTypesNames", r) == name).unwrap();
        // Decals → Body → Sides slot 3: strip 4.
        p.set_global("choice1", Value::Int(top(&p, "Decals")));
        p.set_global("choice2", Value::Int(2));
        p.set_global("selected3", Value::Int(3));
        let (_, strip, key, target) = behind(&p).unwrap();
        assert_eq!((strip, key, target), (4, "DecalSideCategory1", "selected4"));
        assert_eq!(entry(&p, "DecalPositionsBodyNames", 3), "Sides slot 3");
        let want = 3;
        let name = entry(&p, &format!("{key}Names"), want).to_ascii_lowercase();
        let mut logos = [0; 14];
        logos[strip] = tables[1].iter().position(|t| *t == name).unwrap() as i16;
        assert_eq!(fitted_row(&p, key, &tables, &logos, strip), want);
        logos[strip] = -1;
        assert_eq!(fitted_row(&p, key, &tables, &logos, strip), 1);
        // Badges → Rear: strip 13.
        p.set_global("choice1", Value::Int(top(&p, "Badges")));
        p.set_global("choice2", Value::Int(0));
        p.set_global("selected2", Value::Int(2));
        assert_eq!(behind(&p).map(|b| (b.1, b.2)), Some((13, "Badges")));
        // Decals → Windows → Rear Window → Parts: strip 1.
        p.set_global("choice1", Value::Int(top(&p, "Decals")));
        p.set_global("choice2", Value::Int(1));
        p.set_global("choice3", Value::Int(2));
        p.set_global("selected4", Value::Int(2));
        assert_eq!([1, 2].map(|r| entry(&p, "DecalPositionsWindowNames", r)), ["Front Window", "Rear Window"]);
        assert_eq!([1, 2].map(|r| entry(&p, "DecalCategoryNames", r)), ["Manufacturer", "Parts"]);
        assert_eq!(behind(&p).map(|b| (b.1, b.3)), Some((1, "selected5")));
        // The rear window's custom decal, CustomDecalsFonts highlighted.
        p.set_global("choice4", Value::Int(3));
        let fonts = (1..10).find(|&r| entry(&p, "DecalCustomChoiceNames", r) == "CustomDecalsFonts");
        p.set_global("selected5", Value::Int(fonts.unwrap()));
        assert!(lettering::fonts_behind(&p).is_some() && behind(&p).is_none());
    }

    #[test]
    fn detail_movie_routes_and_prices() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = assets.join("flash/ds_vp_350z_04.pck");
        let names = assets.join("tune/vehicle/customdata/logotextures.txt");
        if !file.on_disk() || !names.on_disk() {
            return;
        }
        let text = mc3_assets::fs::read_to_string(names).unwrap();
        for (buttons, strip, price) in [
            (&[8192, 8192, 64, 64, 64, 64, 8192][..], 0, 200),
            (&[8192, 8192, 64, 64, 8192, 64, 64, 8192], 1, 200),
            (&[8192, 8192, 64, 8192, 64, 64, 8192], 2, 100),
            (&[32768, 64, 64, 8192], 12, 200),
            (&[32768, 64, 8192, 64, 8192], 13, 200),
        ] {
            let mut p = load_flash(&file).unwrap();
            p.step().unwrap();
            p.set_global("system", Value::Str("ps2".into()));
            p.set_global("Fortune", Value::Str("$22000.00".into()));
            let step = |p: &mut flash::Player, pad| {
                for i in 0..if pad == 0 { 50 } else { 20 } {
                    p.set_pad(if i == 0 { pad } else { 0 });
                    p.update(0.033).unwrap();
                }
            };
            step(&mut p, 0);
            for &pad in buttons {
                step(&mut p, pad);
            }
            let row = route(&p).unwrap();
            assert_eq!(row.strip, strip);
            assert_eq!(row.row, 2);
            let names = list(&text, if strip < 2 { "big" } else { "logos" });
            assert!(names.contains(&label(&p).to_ascii_lowercase()));
            assert_eq!(
                dollars(&entry(&p, &format!("{}Price", row.key), row.row)),
                price
            );
            for pad in [64, 4096, 64] {
                step(&mut p, pad);
            }
            assert_eq!(p.get_global("gotoinstallation").int(), 1);
            assert_eq!(
                p.get_global("Fortune").text(),
                format!("${}.00", 22000 - price)
            );
        }
    }
}

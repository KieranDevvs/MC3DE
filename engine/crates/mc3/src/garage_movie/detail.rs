//! Plate styles use customplates.txt order. Vinyl IDs index the all block of decaltextures.txt.
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::{paint::entry, *};
use crate::garage::Lettering;
use mc3_assets::plate::{PlateStyle, parse_styles};

pub(super) struct Catalog {
    styles: Vec<PlateStyle>,
    editor: Option<PlateEditor>,
    logos: logos::Shop,
    color_preview: Option<DecalFinish>,
    vinyl_preview: Option<Option<Channels>>,
    pending: Option<Item>,
    vinyls: Vec<String>,
    packs: Option<mc3_assets::vinyl::VinylPacks>,
    model: String,
    /// The shop, branch and highlighted row when the list behind it was last put on its fitted row.
    opened: Option<[i32; 3]>,
}
type Channels = [[u8; 4]; 2];
#[derive(Clone, Copy)]
enum Item {
    Plate(u8),
    Letters([u8; 7]),
    Logo(logos::Purchase),
    /// The custom window decal's price, paid on entering its menu.
    CustomDecal(i32),
    Lettering(Lettering),
    Color(DecalFinish, i32),
    Vinyl(u16, i32),
    Channels(Option<Channels>, i32),
}
/// The row of the shop's first list at `var` by its cars' place: 1 plates, 2 decals, 3 badges, 4 vinyls (0 none).
/// A bike's movie lists only the plates and the vinyls.
pub(super) fn group(p: &flash::Player, var: &str) -> i32 {
    match entry(p, "UpgradeTypesNames", p.get_global(var).int()).as_str() {
        "Licence Plate" => 1,
        "Decals" => 2,
        "Badges" => 3,
        "Vinyls" => 4,
        _ => 0,
    }
}
/// The movie's array base (`<base>Names` ...) for a row of `VinylUpgradesNames`.
fn category(p: &flash::Player, row: i32) -> String {
    match entry(p, "VinylUpgradesNames", row).as_str() {
        "VinylManufacturer" => "ManufacturerVinyl".into(),
        // A bike's one list (0x64D719, 0x64E33C).
        "specificdecals" => "SpecialVynil".into(),
        name => format!("{name}Vinyl"),
    }
}
/// FUN_0032B5F8: the description of a vinyl, which has no text of its own.
pub(super) fn vinyl_text(p: &flash::Player, id: &str) -> &'static str {
    if p.get_global("selected4").int() == 1 {
        "no_vinyl_desc"
    } else if entry(p, "VinylUpgradesNames", p.get_global("choice3").int()) == "Flags" {
        "flag_vinyl_desc"
    } else if id.starts_with("vnyl_stock") {
        "default_vinyl_desc"
    } else {
        "vinyl_desc"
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
    let (top, group) = (n("choice1"), group(p, "choice1"));
    if matches!(group, 2 | 3) {
        if group == 2 && matches!(n("choice2"), 3 | 4) {
            entry(p, if n("choice2") == 4 { "ColorDecalsChromeNames" } else { "ColorDecalsNormalNames" }, n("selected3"))
        } else {
            logos::label(p)
        }
    } else if top == 0 {
        entry(p, "UpgradeTypesNames", n("selected1"))
    } else if group == 4 {
        if n("choice2") == 0 {
            entry(p, "VinylChoiceNames", n("selected2"))
        } else if n("choice2") == 2 {
            entry(p, "ColorVynilsNames", n("selected3"))
        } else if n("choice3") == 0 {
            entry(p, "VinylUpgradesNames", n("selected3"))
        } else {
            entry(
                p,
                &format!("{}Names", category(p, n("choice3"))),
                n("selected4"),
            )
        }
    } else if n("choice2") == 2 {
        entry(p, "LicencePlatesLettersNames", n("selected4"))
    } else if n("choice2") == 0 {
        entry(p, "LicencePlateUpgradeNames", n("selected2"))
    } else {
        entry(p, "LicencePlatesStyleNames", n("selected3"))
    }
}
// FUN_0032B404 sets channel A by name and pairs channel B explicitly.
fn channels(p: &flash::Player, packs: &mc3_assets::vinyl::VinylPacks) -> Option<Item> {
    let row = p.get_global("selected3").int();
    let status = entry(p, "ColorVynilsStatus", row);
    let price = entry(p, "ColorVynilsPrice", row);
    let cost = match status.as_str() {
        "3" => 0,
        "1" | "2" if price == "$0.00" || dollars(&price) > 0 => dollars(&price),
        _ => return None,
    };
    let id = entry(p, "ColorVynilsNames", row);
    let second = match id.as_str() {
        "default" => return Some(Item::Channels(None, cost)),
        "custom" => {
            let values = [1, 2].map(|i| {
                let [x, y, a] = ["X", "Y", "A"].map(|axis|
                    p.get_global(&format!("Color{i}{axis}")).int().clamp(0, 255) as u8);
                [255, x, y, a]
            });
            return Some(Item::Channels(Some(values), cost));
        }
        "white" | "black" => id.as_str(),
        "red" => "yellow",
        "blue" => "red",
        "green" => "blue",
        "yellow" => "green",
        _ => return None,
    };
    let list = packs.color_list(mc3_assets::vinyl::VINYL_COLORS).ok()?;
    let code = |name: &str| list.colors.iter().position(|(_, key)| key == name)
        .and_then(|i| u8::try_from(i).ok()).map(|i| [i, 0, 0, 100]);
    Some(Item::Channels(Some([code(&id)?, code(second)?]), cost))
}

fn decal_choice(p: &flash::Player, packs: &mc3_assets::vinyl::VinylPacks)
    -> Option<(DecalFinish, mc3_assets::vinyl::DecalColor, i32)>
{
    use mc3_assets::vinyl;
    let chrome = p.get_global("choice2").int() == 4;
    let (key, field) = if chrome { ("ColorDecalsChrome", vinyl::CHROME_COLORS) }
        else { ("ColorDecalsNormal", vinyl::OPAQUE_COLORS) };
    let row = p.get_global("selected3").int();
    let id = entry(p, &format!("{key}Names"), row);
    let price = entry(p, &format!("{key}Price"), row);
    let status = entry(p, &format!("{key}Status"), row);
    let cost = match status.as_str() {
        "3" => 0,
        "1" | "2" if price == "$0.00" || dollars(&price) > 0 => dollars(&price),
        _ => return None,
    };
    let list = packs.color_list(field).ok()?;
    if id == "custom" {
        let [x, y, alpha] = ["Color1X", "Color1Y", "ColorA"]
            .map(|k| p.get_global(k).int().clamp(0, 255) as u8);
        let alpha = if chrome { alpha } else { 100 };
        let finish = DecalFinish { chrome, index: 255, custom: Some([x, y, alpha]) };
        let rgba = if chrome { vinyl::chrome_color(&list, -1, x, y, alpha)? }
            else { vinyl::vinyl_color(&list, -1, x, y, alpha)? };
        return Some((finish, vinyl::DecalColor { chrome, rgba }, cost));
    }
    let index = list.colors.iter().position(|(_, name)| name.eq_ignore_ascii_case(&id))?;
    let finish = DecalFinish { chrome, index: index.try_into().ok()?, custom: None };
    Some((finish, vinyl::DecalColor { chrome, rgba: list.colors[index].0 }, cost))
}

struct PlateEditor {
    letters: [u8; 7],
    slot: Option<usize>,
    row: i32,
}

impl PlateEditor {
    // The movie refreshes both text layers on each timeline update.
    fn sync_text(&self, p: &mut flash::Player) {
        use flash::Obj;
        let Some(root) = p.clips.iter().rposition(|c| c.placed && c.vars.contains_key("txtslot7")) else { return };
        for (i, &letter) in self.letters.iter().enumerate() {
            let Value::Object(slot) = p.get(Obj::Clip(root), &format!("txtslot{}", i + 1)) else { continue };
            for layer in ["slot1", "slot2"] {
                if let Value::Object(Obj::Clip(id)) = p.get(slot, layer) {
                    let clip = &mut p.clips[id];
                    if clip.text.as_deref().map(str::as_bytes) != Some(&[letter][..]) {
                        clip.text = Some(char::from(letter).to_string());
                    }
                }
            }
        }
    }

    fn update(&mut self, p: &mut flash::Player) -> Option<bool> {
        let pos = usize::try_from(p.get_global("selected3").int() - 1).ok()?;
        let letter = self.letters.get_mut(pos)?;
        let key = "LicencePlatesLettersNames";
        let Value::Object(chars) = p.get_global(key) else { return None };
        if self.slot != Some(pos) {
            self.slot = Some(pos);
            let row = (1..=p.get(chars, "length").int()).find(|&i| entry(p, key, i).as_bytes() == [*letter]);
            self.row = row.unwrap_or(1);
            p.set_global("selected4", Value::Int(self.row));
            return Some(false);
        }
        let row = p.get_global("selected4").int();
        if row == self.row { return Some(false); }
        let name = entry(p, key, row);
        let &[byte] = name.as_bytes() else { return None };
        if entry(p, "LicencePlatesLettersPrice", row) != "$0.00" { return None; }
        let changed = *letter != byte;
        self.row = row;
        *letter = byte;
        Some(changed)
    }
}

impl Catalog {
    pub(super) fn sync_plate(&self, p: &mut flash::Player) {
        if let Some(editor) = &self.editor {
            editor.sync_text(p);
        }
    }

    fn preview(&self, app: &mut App, letters: Option<[u8; 7]>) -> Option<()> {
        let scene = app.game.car_scene.as_ref()?;
        let index = scene.materials.iter().find(|m| m.slot.as_deref() == Some("__licenseplate__"))?.base?;
        let original = scene.textures.get(index)?;
        let rgba = if let Some(text) = letters {
            let mut cfg = crate::player_carcfg(&app.args)?;
            if let Some(style) = app.args.body.plate { cfg.set_i32("LicenseBG", style.into()); }
            for (i, ch) in text.into_iter().enumerate() {
                cfg.set_i32(&format!("letter{}", i + 1), ch.into());
            }
            mc3_assets::plate::car_plate(self.packs.as_ref()?, &self.styles, &cfg).ok()?.rgba()
        } else {
            original.rgba.clone()
        };
        if rgba.len() != original.rgba.len() { return None; }
        app.game.garage_texture_update = Some((index, rgba));
        Some(())
    }

    fn sync_owned(&self, p: &mut flash::Player, record: &CarRecord) {
        let length = |p: &flash::Player, key: &str| match p.get_global(key) {
            Value::Object(o) => p.get(o, "length").int().clamp(0, 2640),
            _ => 0,
        };
        if record.visual_owned.iter().any(|&(at, bits)| at == 0x1b9 && bits & 1 != 0) {
            Self::unlock_vinyl(p);
        }
        // FUN_00327D08 maps both decal palettes to bit 25.
        if record.visual_owned.iter().any(|&(at, bits)| at == 0x1b9 && bits & 2 != 0) {
            Self::unlock_colors(p);
        }
        if record.visual_owned.is_empty() { return; }
        for group in 1..=length(p, "VinylUpgradesNames") {
            let key = category(p, group);
            let names = format!("{key}Names");
            let status = format!("{key}Status");
            for row in 1..=length(p, &names) {
                let id = entry(p, &names, row);
                let Some(index) = vinyl_index(&self.vinyls, &self.model, &id) else { continue };
                if record.owns_vinyl(index) && matches!(entry(p, &status, row).as_str(), "1" | "2" | "5") {
                    p.set_global_elem(&status, (row - 1) as usize, Value::Int(3));
                }
            }
        }
    }

    /// FUN_0032A098 for the plates and vinyls: a shut row reads 5, an open one 2 (plates 1), a bought one 3 and the
    /// fitted one 4 (never a plate). FUN_003299C8: a vinyl category is shut (5) until `<category>_Vinyls` is won, else
    /// 1. FUN_00329790: the plate's Letters are shut (5) while a style from index 0x40 on is fitted.
    fn sync_rows(&self, app: &App, p: &mut flash::Player) {
        let fitted = app.args.body.vinyl.unwrap_or(0);
        let unlocks = app.visual_unlocks();
        let mut lists = vec![("LicencePlatesStyle".to_owned(), unlocks.plates(), 1)];
        let letters = self.fitted_plate(app).is_none_or(|i| i < 0x40);
        p.set_global_elem("LicencePlateUpgradeStatus", 1, Value::Int(if letters { 1 } else { 5 }));
        for group in 1..=32 {
            let name = entry(p, "VinylUpgradesNames", group);
            if !name.is_empty() && name != "undefined" {
                let won = unlocks.named(&format!("{name}_Vinyls"));
                p.set_global_elem("VinylUpgradesStatus", group as usize - 1, Value::Int(if won { 1 } else { 5 }));
                lists.push((category(p, group), unlocks.vinyls(&name), 2));
            }
        }
        for (key, share, open) in lists {
            let names = format!("{key}Names");
            let Value::Object(rows) = p.get_global(&names) else { continue };
            let len = p.get(rows, "length").int().clamp(0, 2640) as usize;
            let count = unlocks::open_rows(len, share);
            for row in 0..len {
                let id = entry(p, &names, row as i32 + 1);
                let on = open != 1 && vinyl_index(&self.vinyls, &self.model, &id) == Some(fitted);
                let status = if on { 4 } else if row < count { open } else { 5 };
                p.set_global_elem(&format!("{key}Status"), row, Value::Int(status));
            }
        }
        if let Some(save) = &app.game.save {
            self.sync_owned(p, &save.car_record(&self.model));
        }
    }

    /// The fitted plate style's index in customplates.txt (config +0x3A).
    fn fitted_plate(&self, app: &App) -> Option<usize> {
        match app.args.body.plate {
            Some(i) => Some(i.into()),
            None => usize::try_from(crate::player_carcfg(&app.args)?.i32("LicenseBG", 0)).ok(),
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
            editor: None,
            logos: logos::Shop::default(),
            color_preview: None, vinyl_preview: None, opened: None,
            vinyls,
            packs,
            model: sound::vp_name(app.args.car.as_deref()?),
            pending: None,
        };
        catalog.sync_rows(app, p);
        Some(catalog)
    }
    fn unlock_vinyl(p: &mut flash::Player) {
        if let Some(row) = (1..=32).find(|&r| entry(p, "ColorVynilsNames", r) == "custom")
            && entry(p, "ColorVynilsStatus", row) == "2" {
            p.set_global_elem("ColorVynilsStatus", (row - 1) as usize, Value::Int(3));
        }
    }

    fn preview_channels(&mut self, app: &mut App, next: Option<Option<Channels>>) -> Option<()> {
        if self.vinyl_preview == next { return Some(()); }
        let texture = app.game.car.as_ref()?.vinyl.as_ref()?;
        let rgba = if let Some(colors) = next {
            let packs = self.packs.as_ref()?;
            let mut body = app.args.body;
            body.vinyl_colors = colors;
            let choice = body.vinyl_choice(None)?;
            let info = packs.info(choice.index).ok()??;
            let mut image = packs.clean(choice.index).ok()??;
            if (image.width, image.height) != (texture.width, texture.height) { return None; }
            let (a, b) = choice.colors(packs, &info).ok()?;
            image.palette = mc3_assets::vinyl::recolour(&image.palette, info.keep_palette, a, b);
            image.rgba()
        } else { texture.rgba() };
        app.game.garage_texture_update = Some((texture.texture, rgba));
        self.vinyl_preview = next;
        Some(())
    }

    fn unlock_colors(p: &mut flash::Player) {
        for key in ["ColorDecalsNormal", "ColorDecalsChrome"] {
            let status = format!("{key}Status");
            for row in 1..=32 {
                if entry(p, &format!("{key}Names"), row) == "custom" && entry(p, &status, row) == "2" {
                    p.set_global_elem(&status, (row - 1) as usize, Value::Int(3));
                    break;
                }
            }
        }
    }

    // The detail movie opens choice3 and debits Fortune without setting
    // ColorPickerPurchased. Check the pending paid row on that transition.
    // The custom window decal does the same on choice4.
    pub(super) fn buying_color(&self, p: &flash::Player) -> bool {
        if matches!(self.pending, Some(Item::CustomDecal(_))) {
            return p.get_global("choice4").int() == 3;
        }
        matches!(self.pending, Some(Item::Color(DecalFinish { index: 255, .. }, price) | Item::Channels(Some(_), price)) if price > 0)
            && p.get_global("choice3").int() > 0
            && p.get_global("choice3").int() == p.get_global("selected3").int()
    }

    pub(super) fn purchase(&mut self, app: &mut App, p: &mut flash::Player) -> Option<i32> {
        let item = self.pending.take()?;
        if let Item::CustomDecal(price) = item {
            return apply_finish(app, p, price, |_, rec| rec.remember_visual(lettering::OWNED.0, lettering::OWNED.1));
        }
        if let Item::Channels(_, price) = item {
            let balance = apply_finish(app, p, price, |_, rec| rec.remember_visual(0x1b9, 1))?;
            Self::unlock_vinyl(p);
            return Some(balance);
        }
        let Item::Color(_, price) = item else { return None };
        let balance = apply_finish(app, p, price, |_, rec| rec.remember_visual(0x1b9, 2))?;
        Self::unlock_colors(p);
        Some(balance)
    }

    /// FUN_003311A8 / FUN_003312D0 → FUN_0032A710 (customisation.md "The row a list opens on"): when the highlighted
    /// row changes, the list behind it opens on the fitted entry, else on row 1. `States` (0x21, slot 0x16: the
    /// config's +0x3A) opens the plate styles on the fitted style, a vinyl category (slot 6: short +0x90) on the fitted
    /// vinyl, the row `sync_rows` gives status 4. `Vinyl_Style` (0x72) has no slot. The decal colours
    /// (0x3D / 0x3E, slot 0x2C) both open on the fitted finish's name: the chrome list's (+0xA1) when +0xA0 is set,
    /// else the normal list's (+0xA2), `custom` for −1.
    /// `Vinyl_Color` (0x3B, slot 0x2B) opens the vinyl colours on channel (row − 2)'s fitted colour (+0x9D / +0x9E in
    /// the table +0x160, which is pack root +0x84 as for the calipers' slot 0x28; −1 `custom`).
    /// `fitted(shop, slot, index)` names the fitted entry of slot 0x16, 0x2B or 0x2C.
    fn open_on_fitted(&mut self, p: &mut flash::Player, fitted: impl FnOnce(&Self, u8, i32) -> Option<String>) {
        let n = |k: &str| p.get_global(k).int();
        let colors = match (group(p, "choice1"), n("choice2")) {
            (2, 0) if n("choice1") > 0 => match entry(p, "DecalChoiceNames", n("selected2")).as_str() {
                "Decals_Normal_color" => Some(("ColorDecalsNormal", 0x2C, 0)),
                "Decals_Chrome_color" => Some(("ColorDecalsChrome", 0x2C, 0)),
                _ => return,
            },
            (4, 0) if n("choice1") > 0 && entry(p, "VinylChoiceNames", n("selected2")) == "Vinyl_Color" =>
                Some(("ColorVynils", 0x2B, n("selected2") - 2)),
            (1, 0) if n("choice1") > 0 && entry(p, "LicencePlateUpgradeNames", n("selected2")) == "States" =>
                Some(("LicencePlatesStyle", 0x16, 0)),
            _ => None,
        };
        if let Some((key, slot, index)) = colors {
            {
                let row = n("selected2");
                let now = [group(p, "choice1"), 0, row];
                if self.opened.replace(now) == Some(now) {
                    return;
                }
                let name = fitted(self, slot, index);
                let names = format!("{key}Names");
                let row = name.and_then(|name| {
                    let Value::Object(o) = p.get_global(&names) else { return None };
                    let len = p.get(o, "length").int().clamp(0, 200);
                    (1..=len).find(|&r| entry(p, &names, r).eq_ignore_ascii_case(&name))
                });
                p.set_global("selected3", Value::Int(row.unwrap_or(1)));
                return;
            }
        }
        let (now, target, key) = match (group(p, "choice1"), n("choice2"), n("choice3")) {
            (4, 0, _) if n("choice1") > 0 => {
                let row = n("selected2");
                if entry(p, "VinylChoiceNames", row) != "Vinyl_Style" { return; }
                ([4, 0, row], "selected3", None)
            }
            (4, 1, 0) => {
                let row = n("selected3");
                ([4, 1, row], "selected4", Some(category(p, row)))
            }
            _ => return,
        };
        if self.opened.replace(now) == Some(now) {
            return;
        }
        let row = key.and_then(|key| {
            let Value::Object(o) = p.get_global(&format!("{key}Names")) else { return None };
            let len = p.get(o, "length").int().clamp(0, 2640);
            (1..=len).find(|&r| entry(p, &format!("{key}Status"), r) == "4")
        });
        p.set_global(target, Value::Int(row.unwrap_or(1)));
    }

    /// FUN_004AF280 slot 0x2B: vinyl channel `index`'s fitted colour, from `Body::vinyl_colors` or the config's
    /// `VinylColorA` / `B`.
    fn fitted_vinyl_color(&self, app: &App, index: i32) -> Option<String> {
        let index = usize::try_from(index).ok().filter(|&i| i < 2)?;
        let palette = match app.args.body.vinyl_colors {
            Some(channels) => channels[index][0] as i8,
            None => crate::player_carcfg(&app.args)?.i32(&format!("VinylColor{}", ["A", "B"][index]), 0) as i8,
        };
        if palette == -1 {
            return Some("custom".into());
        }
        let list = self.packs.as_ref()?.color_list(mc3_assets::vinyl::VINYL_COLORS).ok()?;
        list.colors.get(usize::try_from(palette).ok()?).map(|(_, name)| name.clone())
    }

    /// FUN_004AF280 slot 0x2C: the fitted decal colour's name.
    fn fitted_decal_color(&self, app: &App) -> Option<String> {
        use mc3_assets::vinyl;
        let finish = app.args.body.decal_finish.or_else(|| {
            let cfg = crate::player_carcfg(&app.args)?;
            let chrome = cfg.i32("UseChromeDecals", 0) != 0;
            let index = cfg.i32(if chrome { "ChromeDecalColorIdx" } else { "DecalColorIdx" }, 0) as u8;
            Some(DecalFinish { chrome, index, custom: None })
        })?;
        if finish.index == 255 {
            return Some("custom".into());
        }
        let list = self.packs.as_ref()?.color_list(if finish.chrome { vinyl::CHROME_COLORS } else { vinyl::OPAQUE_COLORS }).ok()?;
        list.colors.get(usize::from(finish.index)).map(|(_, name)| name.clone())
    }

    pub(super) fn select(&mut self, app: &mut App, p: &mut flash::Player) -> (String, bool) {
        if p.get_global("boxisonscreen").int() == 0 {
            self.open_on_fitted(p, |shop, slot, index| {
                match slot {
                    0x16 => shop.fitted_plate(app).and_then(|i| shop.styles.get(i)).map(|s| s.name.clone()),
                    0x2B => shop.fitted_vinyl_color(app, index),
                    _ => shop.fitted_decal_color(app),
                }
            });
        }
        if group(p, "choice1") == 1 && p.get_global("choice2").int() == 2 {
            let editor = self.editor.get_or_insert_with(|| {
                let letters = app.args.body.plate_letters.unwrap_or_else(|| {
                    let cfg = crate::player_carcfg(&app.args);
                    std::array::from_fn(|i| cfg.as_ref().map_or(32, |c| c.i32(&format!("letter{}", i + 1), 32) as u8))
                });
                PlateEditor { letters, slot: None, row: 0 }
            });
            let changed = editor.update(p);
            let text = editor.letters;
            self.pending = changed.map(|_| Item::Letters(text));
            if changed == Some(true) { self.preview(app, Some(text)); }
            return (label(p), self.pending.is_some());
        }
        if self.editor.take().is_some() { self.preview(app, None); }
        let n = |key| p.get_global(key).int();
        let (top, group) = (n("choice1"), group(p, "choice1"));
        if n("boxisonscreen") == 0 {
            self.pending = None;
        }
        if group == 4 && n("choice2") == 2 {
            if n("boxisonscreen") == 0 {
                self.pending = self.packs.as_ref().and_then(|packs| channels(p, packs));
                if let Some(Item::Channels(colors, _)) = self.pending {
                    let next = (label(p) != "custom" || n("choice3") > 0).then_some(colors);
                    if self.preview_channels(app, next).is_none() { self.pending = None; }
                }
            }
            return (label(p), self.pending.is_some());
        }
        self.preview_channels(app, None);
        if group == 2 && matches!(n("choice2"), 3 | 4) {
            if n("boxisonscreen") == 0 {
                let choice = self.packs.as_ref().and_then(|packs| decal_choice(p, packs));
                let next = choice.map(|(f, _, _)| f)
                    .filter(|f| f.index != 255 || n("choice3") != 0);
                if self.color_preview != next {
                    app.game.garage_decal_update = Some(next.and(choice.map(|(_, color, _)| color)));
                    self.color_preview = next;
                }
                self.pending = choice.map(|(f, _, price)| Item::Color(f, price));
            }
            return (label(p), self.pending.is_some());
        }
        if self.color_preview.take().is_some() { app.game.garage_decal_update = Some(None); }
        if matches!(group, 2 | 3) {
            if n("boxisonscreen") != 0 { return (label(p), self.pending.is_some()); }
            self.logos.sync(app, p);
            self.logos.open_on_fitted(app, p, self.packs.as_ref());
            if let Some((enabled, text)) = self.logos.lettering.select(app, p, self.packs.as_ref()) {
                self.pending = text.map(Item::Lettering);
                return (label(p), enabled);
            }
            let (enabled, purchase) = self.logos.select(app, p, self.packs.as_ref());
            self.pending = purchase.map(Item::Logo).or_else(|| lettering::price(app, p).map(Item::CustomDecal));
            return (label(p), enabled);
        }
        self.logos.restore(app);
        let id = label(p);
        if top == 0 {
            return (
                id,
                match self::group(p, "selected1") { 0 => false, 1 => true, _ => self.packs.is_some() },
            );
        }
        if n("choice2") == 0 {
            // FUN_00328158: the vinyl colours are shut (6) without a vinyl and for one that keeps its own palette (the
            // info's +0x0C, car +0x1209).
            let colourable = app.args.body.vinyl.filter(|i| *i > 0).is_some_and(|i| {
                self.packs.as_ref().and_then(|packs| packs.info(i.into()).ok()?).is_some_and(|info| !info.keep_palette)
            });
            let row = n("selected2");
            if group == 4 {
                p.set_global_elem("VinylChoiceStatus", 1, Value::Int(if colourable { 1 } else { 6 }));
            }
            return (id, row == 1 ||
                (group == 4 && row == 2 && colourable) ||
                (group == 1 && row == 2 && self.packs.is_some()
                    && entry(p, "LicencePlateUpgradeStatus", 2) != "5"));
        }
        if group == 4 {
            if n("choice3") == 0 {
                return (id.clone(), !id.is_empty() && entry(p, "VinylUpgradesStatus", n("selected3")) != "5");
            }
            let row = n("selected4");
            let key = category(p, n("choice3"));
            let price = entry(p, &format!("{key}Price"), row);
            let status = entry(p, &format!("{key}Status"), row);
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
        if n("boxisonscreen") == 0
            && entry(p, "LicencePlatesStylePrice", row) == "$0.00"
            && entry(p, "LicencePlatesStyleStatus", row) != "5"
        {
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
            Item::Logo(purchase) => purchase.cost,
            Item::Color(_, cost) | Item::Channels(_, cost) => cost,
            Item::Plate(_) | Item::Letters(_) | Item::Lettering(_) => 0,
            Item::CustomDecal(_) => return None,
            Item::Vinyl(i, price) => {
                if i != 0 {
                    let packs = self.packs.as_ref()?;
                    packs.info(i as usize).ok()??;
                    packs.clean(i as usize).ok()??;
                }
                price
            }
        };
        let balance = apply_finish(app, p, cost, |body, record| match item {
            Item::Logo(purchase) => purchase.install(body, record),
            Item::Lettering(text) => self.logos.lettering.install(text, body, record),
            Item::CustomDecal(_) => {}
            Item::Channels(colors, _) => body.vinyl_colors = colors,
            Item::Color(finish, _) => body.decal_finish = Some(finish),
            Item::Plate(i) => body.plate = Some(i),
            Item::Letters(text) => {
                body.plate_letters = Some(text);
                // FUN_00327D08 menu 0x17, set 0 bit 0x11.
                record.remember_visual(0x1b8, 2);
            }
            Item::Vinyl(i, _) => {
                record.remember_vinyl(i);
                body.vinyl = Some(i);
                body.vinyl_colors = None;
            }
        })?;
        self.sync_rows(app, p);
        Some(balance)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decal_and_vinyl_colours_use_named_pack_entries() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = assets.join("flash/ds_vp_350z_04.pck");
        let dir = assets.join("resources/vehicle");
        if !file.on_disk() || !dir.join("decal.pck").on_disk() || !dir.join("decal.ppf").on_disk() { return; }
        let packs = mc3_assets::vinyl::VinylPacks::new(
            mc3_assets::fs::read(dir.join("decal.pck")).unwrap(), mc3_assets::fs::read(dir.join("decal.ppf")).unwrap(),
        ).unwrap();
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        for row in 1..=8 {
            p.set_global("selected3", Value::Int(row));
            let Some(Item::Channels(colors, cost)) = channels(&p, &packs) else { panic!("vinyl row {row}") };
            assert_eq!(colors.is_none(), row == 1);
            assert_eq!(cost, if row == 8 { 500 } else { 0 });
            if row == 4 {
                let list = packs.color_list(mc3_assets::vinyl::VINYL_COLORS).unwrap();
                let names = colors.unwrap().map(|c| list.colors[c[0] as usize].1.as_str());
                assert_eq!(names, ["red", "yellow"]);
            }
        }
        p.set_global("Color1A", Value::Int(80));
        p.set_global("Color2A", Value::Int(95));
        Catalog::unlock_vinyl(&mut p);
        let Some(Item::Channels(Some([a, b]), cost)) = channels(&p, &packs) else { panic!() };
        assert_eq!((a[3], b[3], cost), (80, 95, 0));
        for (menu, row, stored) in [(3, 4, 6), (4, 3, 3), (4, 4, 7)] {
            p.set_global("choice2", Value::Int(menu));
            p.set_global("selected3", Value::Int(row));
            let (finish, expected, cost) = decal_choice(&p, &packs).unwrap();
            assert_eq!(finish.index, stored);
            assert_eq!(cost, 0);
            let mut cfg = mc3_assets::tune::Tune::default();
            finish.apply(&mut cfg);
            assert_eq!(mc3_assets::vinyl::DecalColor::from_carcfg(&cfg, &packs), Some(expected));
        }
        p.set_global("selected3", Value::Int(6));
        let (custom, _, cost) = decal_choice(&p, &packs).unwrap();
        assert_eq!((custom.index, cost), (255, 1000));
        Catalog::unlock_colors(&mut p);
        for (menu, row) in [(3, 7), (4, 6)] {
            p.set_global("choice2", Value::Int(menu));
            p.set_global("selected3", Value::Int(row));
            let (finish, expected, cost) = decal_choice(&p, &packs).unwrap();
            assert_eq!((finish.index, cost), (255, 0));
            let mut cfg = mc3_assets::tune::Tune::default();
            finish.apply(&mut cfg);
            assert_eq!(mc3_assets::vinyl::DecalColor::from_carcfg(&cfg, &packs), Some(expected));
        }
    }

    #[test]
    fn plate_movie_edits_separate_slots_and_only_confirms_on_accept() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/flash/ds_vp_350z_04.pck");
        if !file.on_disk() { return; }
        for (exit, installed) in [(16, 0), (64, 1)] {
            let mut p = load_flash(&file).unwrap();
            p.step().unwrap();
            p.set_global("system", Value::Str("ps2".into()));
            p.set_global("Fortune", Value::Str("$22000.00".into()));
            let mut editor = PlateEditor { letters: *b"AZ 0123", slot: None, row: 0 };
            for pad in [0, 8192, 64, 8192, 64, 4096, 8192, 4096, 32768, exit] {
                if pad == exit && editor.slot == Some(0) && editor.letters[0] == b'B' {
                    let root = p.clips.iter().rposition(|c| c.placed && c.vars.contains_key("txtslot7")).unwrap();
                    let Value::Object(slot) = p.get(flash::Obj::Clip(root), "txtslot2") else { panic!() };
                    for layer in ["slot1", "slot2"] {
                        let Value::Object(flash::Obj::Clip(id)) = p.get(slot, layer) else { panic!() };
                        assert_eq!(p.clips[id].text.as_deref(), Some("*"));
                    }
                }
                for i in 0..if pad == 0 { 50 } else { 20 } {
                    if p.get_global("choice2").int() == 2 {
                        editor.update(&mut p).unwrap();
                    }
                    p.set_pad(if i == 0 { pad } else { 0 });
                    p.update(0.033).unwrap();
                    if editor.slot.is_some() { editor.sync_text(&mut p); }
                }
            }
            assert_eq!(&editor.letters, b"B* 0123");
            assert_eq!(p.get_global("gotoinstallation").int(), installed);
            assert_eq!(p.get_global("Fortune").text(), "$22000.00");
        }
    }

    #[test]
    fn plate_styles_and_vinyls_open_on_the_fitted_row() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/ds_vp_350z_04.pck");
        if !file.on_disk() { return; }
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        let mut shop = Catalog {
            styles: Vec::new(), editor: None, logos: logos::Shop::default(), color_preview: None, vinyl_preview: None,
            opened: None, pending: None, packs: None, model: "vp_350z_04".into(), vinyls: Vec::new(),
        };
        let row = |p: &flash::Player, key: &str, name: &str| (1..40).find(|&r| entry(p, key, r) == name).unwrap();
        p.set_global("choice1", Value::Int(row(&p, "UpgradeTypesNames", "Licence Plate")));
        p.set_global("selected2", Value::Int(row(&p, "LicencePlateUpgradeNames", "States")));
        let plate = entry(&p, "LicencePlatesStyleNames", 3);
        shop.open_on_fitted(&mut p, |_, slot, _| (slot == 0x16).then_some(plate));
        assert_eq!(p.get_global("selected3").int(), 3);
        p.set_global("choice1", Value::Int(row(&p, "UpgradeTypesNames", "Vinyls")));
        p.set_global("selected2", Value::Int(row(&p, "VinylChoiceNames", "Vinyl_Style")));
        p.set_global("selected3", Value::Int(5));
        shop.open_on_fitted(&mut p, |_, _, _| None);
        assert_eq!(p.get_global("selected3").int(), 1, "the categories have no fitted row");
        p.set_global("choice2", Value::Int(1));
        let key = format!("{}Status", category(&p, 1));
        // The movie starts with `nodecal` fitted; sync_rows gives every row its status.
        p.set_global_elem(&key, 0, Value::Int(2));
        p.set_global_elem(&key, 1, Value::Int(4));
        shop.open_on_fitted(&mut p, |_, _, _| None);
        assert_eq!(p.get_global("selected4").int(), 2);
        // The decal colours open on the fitted finish's name in either list, else on row 1.
        p.set_global("choice2", Value::Int(0));
        p.set_global("choice1", Value::Int(row(&p, "UpgradeTypesNames", "Decals")));
        let named = entry(&p, "ColorDecalsNormalNames", 3);
        p.set_global("selected2", Value::Int(row(&p, "DecalChoiceNames", "Decals_Normal_color")));
        shop.open_on_fitted(&mut p, |_, _, _| Some(named.to_uppercase()));
        assert_eq!(p.get_global("selected3").int(), 3);
        p.set_global("selected2", Value::Int(row(&p, "DecalChoiceNames", "Decals_Chrome_color")));
        shop.open_on_fitted(&mut p, |_, _, _| Some("no such colour".into()));
        assert_eq!(p.get_global("selected3").int(), 1);
        // The vinyl colours: channel A under Vinyl_Color, the second of the vinyls' rows.
        p.set_global("choice1", Value::Int(row(&p, "UpgradeTypesNames", "Vinyls")));
        let colour = row(&p, "VinylChoiceNames", "Vinyl_Color");
        assert_eq!(colour, 2);
        p.set_global("selected2", Value::Int(colour));
        let named = entry(&p, "ColorVynilsNames", 4);
        shop.open_on_fitted(&mut p, |_, slot, index| (slot == 0x2B && index == 0).then(|| named.clone()));
        assert_eq!(p.get_global("selected3").int(), 4);
    }

    #[test]
    fn owned_design_is_free_in_the_350z_movie() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = assets.join("flash/ds_vp_350z_04.pck");
        let names = assets.join("tune/vehicle/customdata/decaltextures.txt");
        if !file.on_disk() || !names.on_disk() { return; }
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        let catalog = Catalog {
            styles: Vec::new(), editor: None, logos: logos::Shop::default(), color_preview: None, vinyl_preview: None, opened: None, pending: None, packs: None, model: "vp_350z_04".into(),
            vinyls: vinyl_names(&mc3_assets::fs::read_to_string(names).unwrap()),
        };
        let mut record = CarRecord::default();
        record.remember_vinyl(348);
        for group in 1..=32 {
            let key = category(&p, group);
            if key.is_empty() || key == "undefined" { continue; }
            let names = format!("{key}Names");
            let status = format!("{key}Status");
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

    /// Every vinyl and plate the Detail Shop can reach, on every vehicle.
    #[test]
    fn every_detail_shop_row_resolves() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let read = |f: &str| mc3_assets::fs::read_to_string(assets.join("tune/vehicle/customdata").join(f));
        let (Ok(vinyls), Ok(plates), Ok(movies)) = (read("decaltextures.txt"), read("customplates.txt"), mc3_assets::fs::read_dir(assets.join("flash"))) else { return };
        let (vinyls, plates) = (vinyl_names(&vinyls), parse_styles(&plates));
        let mut missing = Vec::new();
        for file in movies.flatten() {
            let name = file.file_name().into_string().unwrap();
            let Some(vp) = name.strip_prefix("ds_").and_then(|n| n.strip_suffix(".pck")).filter(|n| n.starts_with("vp_")) else { continue };
            let mut p = load_flash(&file.path()).unwrap();
            p.step().unwrap();
            let len = |p: &flash::Player, key: &str| match p.get_global(key) { Value::Object(o) => p.get(o, "length").int(), _ => 0 };
            for row in 1..=len(&p, "UpgradeTypesNames") {
                p.set_global("choice1", Value::Int(row));
                if group(&p, "choice1") == 0 { missing.push(format!("{vp} row {row}")); }
            }
            assert_eq!(group(&p, "choice1"), 4, "{vp}: vinyls are last");
            p.set_global("choice2", Value::Int(1));
            for list in 1..=len(&p, "VinylUpgradesNames") {
                p.set_global("choice3", Value::Int(list));
                let rows = len(&p, &format!("{}Names", category(&p, list)));
                // The police bike lists Checkers without its array.
                if rows == 0 && entry(&p, "VinylUpgradesNames", list) != "Checkers" { missing.push(format!("{vp} list {list}")); }
                for row in 1..=rows {
                    p.set_global("selected4", Value::Int(row));
                    if vinyl_index(&vinyls, vp, &label(&p)).is_none() { missing.push(format!("{vp} {list} {}", label(&p))); }
                }
            }
            for row in 1..=len(&p, "LicencePlatesStyleNames") {
                let id = entry(&p, "LicencePlatesStyleNames", row);
                if !plates.iter().any(|s| s.name.eq_ignore_ascii_case(&id)) { missing.push(format!("{vp} {id}")); }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }
}

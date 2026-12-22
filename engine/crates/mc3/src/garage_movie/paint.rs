//! Free body presets and named component finishes from the vehicle movie and decal.pck.
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::*;
use mc3_assets::paint::PaintJob;

#[derive(Clone, Copy)]
struct Finish {
    slot: usize,
    index: u8,
    price: i32,
}

pub(super) struct Catalog {
    lists: Vec<mc3_assets::vinyl::ColorList>,
    pending: Option<Finish>,
    wheel_preview: Option<(mc3_render::WheelPart, [f32; 4])>,
    tint_preview: Option<[f32; 4]>,
    groups: Vec<Vec<PaintJob>>,
    installed: PaintJob,
    preview: Option<[u8; 2]>,
    custom_preview: Option<[u8; 23]>,
    /// The menu whose rows were last marked.
    marked: (i32, i32),
    /// `choice1`, `choice2` and the highlighted row when the list behind it was last put on its fitted row.
    opened: Option<[i32; 3]>,
}
pub(super) fn entry(p: &flash::Player, key: &str, row: i32) -> String {
    match p.get_global(key) {
        Value::Object(o) if row > 0 => p.get(o, &(row - 1).to_string()).text(),
        _ => String::new(),
    }
}

/// The entered Paint Shop menu. A movie leaves out the rows its vehicle lacks, so the row number alone says nothing;
/// the game looks the row's name up (FUN_0032BD28).
fn menu(p: &flash::Player) -> i32 {
    let name = entry(p, "UpgradeTypesNames", p.get_global("choice1").int());
    MENUS.iter().position(|m| *m == name).map_or(0, |i| i as i32 + 1)
}
const MENUS: [&str; 9] = ["Paint", "Windows tinting", "Rims Color", "Calipers Color", "Exhaust Color", "Neon", "Nitrous Color", "Hud", "Trim"];
/// `Finish::slot` of the first of `Body::CHROME_KEYS`.
const CHROME: usize = 12;
/// `Finish::slot` of the neon's flash rate, `NeonFlashRate` +0x9F (part slot 0x2F, the names at 0x669920).
const FLASH: usize = 14;
const FLASH_RATES: [&str; 6] = ["nflash_none", "nflash_default", "nflash_1", "nflash_2", "nflash_3", "nflash_4"];
/// The paint menu's rows: job group, list, `Finish::slot` of its custom row.
const PAINTS: [(u8, &str); 5] = [(4, "ColorMTL"), (0, "ColorGL"), (1, "ColorMet"), (3, "ColorPrl"), (2, "ColorCS")];

/// The open colour list: its slot (7 + group for paint) and the names' prefix.
fn open_list(menu: i32, nested: i32) -> Option<(usize, &'static str)> {
    Some(match (menu, nested) {
        (1, 1..=5) => {
            let (group, key) = PAINTS[nested as usize - 1];
            (7 + usize::from(group), key)
        }
        (2, _) => (6, "ColorWindowsTint"),
        (3, 1) => (0, "ColorRims"),
        (3, 2) => (1, "ColorRimsInsert"),
        (4, _) => (2, "ColorCalipers"),
        (5, _) => (CHROME + 1, "ColorExhaust"),
        (9, _) => (CHROME, "ColorTrim"),
        (6, 1) => (3, "ColorNeon"),
        (6, 2) => (FLASH, "FlashingNeon"),
        (7, _) => (4, "ColorNitrous"),
        (8, _) => (5, "ColorHud"),
        _ => return None,
    })
}

impl Catalog {
    fn list(&self, slot: usize) -> &mc3_assets::vinyl::ColorList {
        &self.lists[if slot >= CHROME { 0 } else { slot }]
    }

    fn lists(packs: &mc3_assets::vinyl::VinylPacks) -> Option<Vec<mc3_assets::vinyl::ColorList>> {
        [0x7c, 0x80, 0x84, 0x90, 0x80, 0x84, mc3_assets::vinyl::WINDOW_COLORS]
            .into_iter()
            .map(|key| packs.color_list(key).ok())
            .collect()
    }

    // Movie rows are a subset in a different order from the renderer's lists.
    fn finish(&self, p: &flash::Player) -> (String, bool, Option<Finish>) {
        let n = |key| p.get_global(key).int();
        let nested = n("choice2");
        let menu = menu(p);
        let (slot, key, row) = match (menu, nested) {
            (3, 0) | (6, 0) => {
                let key = if menu == 3 {
                    "ColorRimsType"
                } else {
                    "ColorNeonType"
                };
                let row = n("selected2");
                let name = entry(p, &format!("{key}Names"), row);
                let enabled = (1..=2).contains(&row) && entry(p, &format!("{key}Status"), row) != "6";
                return (name, enabled, None);
            }
            menu => {
                let Some((slot, key)) = open_list(menu.0, menu.1) else { return (String::new(), false, None) };
                let row = n(if matches!(menu.0, 1 | 3 | 6) { "selected3" } else { "selected2" });
                if (7..CHROME).contains(&slot) && entry(p, &format!("{key}Names"), row) != "custom" {
                    return (String::new(), false, None);
                }
                (slot, key, row)
            }
        };
        let name = entry(p, &format!("{key}Names"), row);
        let status = entry(p, &format!("{key}Status"), row);
        let raw = entry(p, &format!("{key}Price"), row);
        let price = if matches!(status.as_str(), "3" | "4") { 0 } else { dollars(&raw) };
        let index = self.index(slot, &name);
        let allowed = matches!(status.as_str(), "1" | "2" | "3" | "4")
            && (raw.trim_start_matches('$') == "0.00" || price > 0 || matches!(status.as_str(), "3" | "4"));
        let item = index.filter(|_| allowed).and_then(|i| {
            Some(Finish {
                slot,
                index: i.try_into().ok()?,
                price,
            })
        });
        (name, item.is_some(), item)
    }

    fn index(&self, slot: usize, name: &str) -> Option<usize> {
        if name == "custom" {
            return Some(255);
        }
        let find = |id: &str| self.list(slot).colors.iter().position(|(_, k)| k == id);
        match slot {
            FLASH => FLASH_RATES.iter().position(|k| *k == name),
            7..CHROME => self.groups[slot - 7].iter().position(|j| j.name == name),
            // FUN_004AFAC8's nitrous names follow the inserts' order, with nbc_default first.
            4 => match name.strip_prefix("nbc_") {
                Some("default") => find("black"),
                id => find(id.unwrap_or(name)),
            },
            _ => find(name),
        }
    }

    /// The fitted index of a slot, 255 for custom; a paint's only in its own group, but a custom paint in all
    /// (FUN_004AF280 part 5).
    fn fitted(body: &Body, cfg: &mc3_assets::tune::Tune, slot: usize) -> Option<usize> {
        let int = |key: &str| usize::from(cfg.i32(key, 0) as u8);
        let pick = |own: Option<u8>, key: &str| Some(own.map_or_else(|| int(key), usize::from));
        match slot {
            0..6 => pick(body.colors[slot], Body::COMPONENT_KEYS[slot]),
            6 => pick(body.window_tint, "WindowTintIdx"),
            7..CHROME => {
                let [group, index] = match (body.paint, body.custom_paint) {
                    (Some([g, i]), _) => [usize::from(g), usize::from(i)],
                    (None, Some(_)) => [0, 255],
                    (None, None) => [int("PaintType"), int("PaintPreset")],
                };
                (index == 255 || group == slot - 7).then_some(index)
            }
            FLASH => pick(body.neon_flash_rate, "NeonFlashRate"),
            _ => pick(body.chrome[slot - CHROME], Body::CHROME_KEYS[slot - CHROME]),
        }
    }

    /// FUN_00323C18: the shown configuration's HUD colour in the Hud menu, None outside it. The custom row shows the
    /// wheel once it is entered, `installed` before.
    pub(super) fn hud_color(&self, p: &flash::Player, installed: [f32; 4]) -> Option<[f32; 4]> {
        if menu(p) != 8 || p.get_global("choice1").int() == 0 {
            return None;
        }
        let Some(f) = self.pending.filter(|f| f.slot == 5) else { return Some(installed) };
        if f.index != 255 {
            return Some(self.lists[5].colors.get(usize::from(f.index)).map_or(installed, |c| c.0));
        }
        if p.get_global("choice2").int() == 0 {
            return Some(installed);
        }
        let [x, y, a] = Self::wheel(p);
        let c = mc3_assets::vinyl::color_wheel(x.into(), y.into(), 1.0, true);
        Some([c[0], c[1], c[2], f32::from(a) / 100.0 * 0.5 + 0.5])
    }

    /// The rows of the menu just opened (FUN_00329128): 1, no label, for the free colours and 2, the price, for the
    /// custom one, as the movies hold them. Nothing marks the fitted colour. Neon other than `none` reads 2, or 3 once
    /// one was bought (set 0 bit 0x12). Pearlescent and ColorShift paint are shut (5) until their rewards are won;
    /// ColorShift's opens both.
    /// FUN_00328158: the neon's Flashing row is open (1) while the car has neon, else shut (6).
    fn sync_rows(&self, app: &App, p: &mut flash::Player, menu: i32, nested: i32) {
        let Some(cfg) = crate::player_carcfg(&app.args) else { return };
        if (menu, nested) == (6, 0) {
            let lit = Self::fitted(&app.args.body, &cfg, 3) != Some(0);
            p.set_global_elem("ColorNeonTypeStatus", 1, Value::Int(if lit { 1 } else { 6 }));
        }
        if (menu, nested) == (1, 0) {
            let unlocks = app.visual_unlocks();
            let [pearl, shift] = ["Pearlescent_reward", "ColorShift_reward"].map(|r| unlocks.named(r));
            for (row, open) in [(3, pearl || shift), (4, shift)] {
                p.set_global_elem("PaintTypeStatus", row, Value::Int(if open { 1 } else { 5 }));
            }
        }
        if let (Some(save), Some(car)) = (&app.game.save, &app.args.car) {
            Self::sync_editors(p, &save.car_record(&sound::vp_name(car)));
        }
    }

    // FUN_00327D08 group zero, in Body::COMPONENT_KEYS order, glass, paint, then trim and exhaust.
    const PICKER_BITS: [u8; 14] = [6, 7, 8, 10, 11, 13, 5, 1, 2, 4, 3, 0, 12, 9];

    /// The record byte and mask of set 0 bit 0x12, a bought neon colour (FUN_00327D08).
    const NEON_BOUGHT: (u16, u8) = (0x1b8, 4);

    fn sync_editors(p: &mut flash::Player, record: &CarRecord) {
        if record.visual_owned.iter().any(|&(at, bits)| at == Self::NEON_BOUGHT.0 && bits & Self::NEON_BOUGHT.1 != 0) {
            if let Value::Object(o) = p.get_global("ColorNeonNames") {
                for row in 2..=p.get(o, "length").int() {
                    if entry(p, "ColorNeonNames", row) != "custom" {
                        p.set_global_elem("ColorNeonStatus", row as usize - 1, Value::Int(3));
                    }
                }
            }
        }
        let keys = ["ColorRims", "ColorRimsInsert", "ColorCalipers", "ColorNeon",
            "ColorNitrous", "ColorHud", "ColorWindowsTint",
            "ColorGL", "ColorMet", "ColorCS", "ColorPrl", "ColorMTL", "ColorTrim", "ColorExhaust"];
        for (key, bit) in keys.into_iter().zip(Self::PICKER_BITS) {
            if !record.visual_owned.iter().any(|&(at, bits)|
                at == 0x1b6 + u16::from(bit / 8) && bits & (1 << (bit % 8)) != 0
            ) { continue; }
            let names = format!("{key}Names");
            let status = format!("{key}Status");
            let Value::Object(o) = p.get_global(&names) else { continue };
            for row in 1..=p.get(o, "length").int() {
                if entry(p, &names, row) == "custom" && entry(p, &status, row) == "2" {
                    p.set_global_elem(&status, (row - 1) as usize, Value::Int(3));
                }
            }
        }
    }

    pub(super) fn new(app: &App, p: &mut flash::Player) -> Option<Self> {
        if let (Some(save), Some(car)) = (&app.game.save, &app.args.car) {
            Self::sync_editors(p, &save.car_record(&sound::vp_name(car)));
        }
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
            lists: Self::lists(&packs)?,
            pending: None,
            wheel_preview: None, tint_preview: None,
            installed: app.game.car.as_ref()?.paint.as_ref()?.job.clone(),
            preview: None, custom_preview: None, marked: (0, 0), opened: None,
        })
    }
    pub(super) fn resolve(&self, p: &flash::Player) -> (String, bool, Option<[u8; 2]>) {
        let n = |key| p.get_global(key).int();
        if n("choice1") == 0 {
            let id = entry(p, "UpgradeTypesNames", n("selected1"));
            let enabled = MENUS.contains(&id.as_str());
            return (id, enabled, None);
        }
        if n("choice1") != 1 {
            let (id, ok, _) = self.finish(p);
            return (id, ok, None);
        }
        let kind = n("choice2");
        if kind == 0 {
            return (
                entry(p, "PaintTypeNames", n("selected2")),
                (1..=5).contains(&n("selected2")) && entry(p, "PaintTypeStatus", n("selected2")) != "5",
                None,
            );
        }
        let Some(key) = ["MTL", "GL", "Met", "Prl", "CS"].get((kind - 1) as usize) else {
            return (String::new(), false, None);
        };
        let row = n("selected3");
        let id = entry(p, &format!("Color{key}Names"), row);
        if id == "custom" {
            return (id, self.finish(p).1, None);
        }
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
    // FUN_00328C04 writes ColorShift wheels in reverse and FUN_004AE158
    // spaces their stops using integer division with the final byte forced to 255.
    fn custom_bytes(p: &flash::Player, kind: u8) -> [u8; 23] {
        let mut bytes = [0; 23];
        bytes[0] = kind;
        bytes[1] = 255;
        let count = match kind {
            2 => p.get_global("maxchoicecolor").int().clamp(2, 5) as usize,
            3 => 2,
            _ => 1,
        };
        for i in 0..count {
            let target = if kind == 2 { count - 1 - i } else { i };
            let offset = 2 + 3 * target;
            for (axis, ch) in ["X", "Y"].iter().enumerate() {
                bytes[offset + axis] = p.get_global(&format!("Color{}{ch}", i + 1)).int().clamp(0, 255) as u8;
            }
            bytes[offset + 2] = if kind == 1 { Self::wheel(p)[2] } else { 100 };
            if kind == 2 {
                bytes[17 + i] = if i == count - 1 { 255 } else { (i * (255 / (count - 1))) as u8 };
                bytes[22] = count as u8;
            }
        }
        bytes
    }

    fn show(&mut self, app: &mut App, next: Option<[u8; 2]>, custom: Option<[u8; 23]>) {
        if self.preview == next && self.custom_preview == custom {
            return;
        }
        self.preview = next;
        self.custom_preview = custom;
        let custom_job = custom.and_then(|bytes| {
            let body = Body { custom_paint: Some(bytes), ..Default::default() };
            let mut cfg = mc3_assets::tune::Tune::default();
            body.apply_custom_paint(&mut cfg);
            PaintJob::from_carcfg(&cfg, &self.groups).ok()
        });
        let job = custom_job.as_ref().or_else(|| next.map(|[g, i]| &self.groups[g as usize][i as usize]))
            .unwrap_or(&self.installed);
        if let Some(paint) = app.game.car.as_mut().and_then(|c| c.paint.as_mut()) {
            paint.set(job);
        }
    }
    fn wheel(p: &flash::Player) -> [u8; 3] {
        ["Color1X", "Color1Y", "ColorA"].map(|k| p.get_global(k).int().clamp(0, 255) as u8)
    }

    pub(super) fn purchase(&mut self, app: &mut App, p: &mut flash::Player) -> Option<i32> {
        p.set_global("ColorPickerPurchased", Value::Int(0));
        let item = self.pending.filter(|f| f.index == 255 && f.price > 0)?;
        let bit = Self::PICKER_BITS[item.slot];
        apply_finish(app, p, item.price, |_, record| {
            record.remember_visual(0x1b6 + u16::from(bit / 8), 1 << (bit % 8));
        })
    }

    /// FUN_003311A8 / FUN_003312D0 → FUN_0032A710 (customisation.md "The row a list opens on"): when the highlighted
    /// row changes, the list behind it is put on the fitted entry's row (FUN_004AF280 names it, `custom` for a custom
    /// colour), else on row 1. Paint's types open on the fitted type (slot 4, +0x3B); a type's colours on the fitted
    /// colour only in that type (slot 5). The rims' and neon's sub-menus have no slot and open on row 1.
    fn open_on_fitted(&mut self, app: &App, p: &mut flash::Player) {
        let n = |k: &str| p.get_global(k).int();
        let (c1, c2) = (n("choice1"), n("choice2"));
        let (depth, top) = if c1 == 0 {
            let name = entry(p, "UpgradeTypesNames", n("selected1"));
            (0, MENUS.iter().position(|m| *m == name).map_or(0, |i| i as i32 + 1))
        } else {
            (1, menu(p))
        };
        if depth == 1 && (!matches!(top, 1 | 3 | 6) || c2 > 0) {
            return;
        }
        let now = [c1, c2, n(if depth == 0 { "selected1" } else { "selected2" })];
        if self.opened.replace(now) == Some(now) {
            return;
        }
        let cfg = crate::player_carcfg(&app.args);
        let row = cfg.and_then(|cfg| self.fitted_row(p, &app.args.body, &cfg, depth, top, now[2]));
        p.set_global(if depth == 0 { "selected2" } else { "selected3" }, Value::Int(row.unwrap_or(1)));
    }

    /// The fitted row of the list behind row `row` of menu `top` (depth 0: the top menu's rows).
    fn fitted_row(&self, p: &flash::Player, body: &Body, cfg: &mc3_assets::tune::Tune, depth: i32, top: i32, row: i32) -> Option<i32> {
        {
            if (depth, top) == (0, 1) {
                let group = match (body.paint, body.custom_paint) {
                    (Some([g, _]), _) => g,
                    (None, Some(c)) => c[0],
                    (None, None) => cfg.i32("PaintType", 0) as u8,
                };
                return PAINTS.iter().position(|(g, _)| *g == group).map(|i| i as i32 + 1);
            }
            let (slot, key) = match depth {
                0 if matches!(top, 3 | 6) => return None,
                0 => open_list(top, 0)?,
                _ => open_list(top, row)?,
            };
            let fitted = Self::fitted(body, cfg, slot)?;
            let names = format!("{key}Names");
            let Value::Object(o) = p.get_global(&names) else { return None };
            (1..=p.get(o, "length").int().clamp(0, 200)).find(|&r| self.index(slot, &entry(p, &names, r)) == Some(fitted))
        }
    }

    pub(super) fn select(&mut self, app: &mut App, p: &mut flash::Player) -> (String, bool) {
        if p.get_global("boxisonscreen").int() == 0 {
            self.open_on_fitted(app, p);
        }
        let open = (menu(p), p.get_global("choice2").int());
        // A list without a nested menu keeps its rows while its picker is open.
        let open = if matches!(open.0, 1 | 3 | 6) { open } else { (open.0, 0) };
        if self.marked != open {
            self.marked = open;
            self.sync_rows(app, p, open.0, open.1);
        }
        let (name, enabled, next) = self.resolve(p);
        if p.get_global("boxisonscreen").int() == 0 {
            self.pending = self.finish(p).2;
            app.game.garage_neon = self.pending.filter(|f| matches!(f.slot, 3 | FLASH)).and_then(|f| {
                if f.slot == FLASH {
                    return app.game.neon.map(|n| Some(crate::neon::Neon { flash_rate: f.index.into(), ..n }));
                }
                if f.index == 0 { return Some(None); }
                if f.index == 255 && p.get_global("choice3").int() == 0 { return None; }
                let [x, y, _] = Self::wheel(p);
                let rgba = mc3_assets::vinyl::vinyl_color(&self.lists[3], f.index as i8, x, y, 100)?;
                Some(Some(crate::neon::Neon {
                    color: glam::Vec4::from(rgba),
                    flash_rate: app.game.neon.map_or(0.0, |n| n.flash_rate),
                }))
            });
            let preview = self.pending.and_then(|f| {
                use mc3_render::WheelPart;
                use mc3_assets::vinyl::{chrome_color, vinyl_color};
                let part = match f.slot {
                    0 => WheelPart::Rim,
                    1 => WheelPart::Insert,
                    2 => WheelPart::Caliper,
                    CHROME => WheelPart::Chrome,
                    s if s == CHROME + 1 => WheelPart::Exhaust,
                    _ => return None,
                };
                let chrome = f.slot == 0 || f.slot >= CHROME;
                let choice = if f.slot >= 2 { "choice2" } else { "choice3" };
                if f.index == 255 && p.get_global(choice).int() == 0 { return None; }
                let [x, y, alpha] = Self::wheel(p);
                let a = if chrome { alpha } else { 100 };
                let resolve = if chrome { chrome_color } else { vinyl_color };
                Some((part, resolve(self.list(f.slot), f.index as i8, x, y, a)?))
            });
            if preview != self.wheel_preview {
                self.wheel_preview = preview;
                app.game.garage_wheel_update = Some(preview);
            }
            let tint = self.pending.filter(|f| f.slot == 6).and_then(|f| {
                if f.index == 255 && p.get_global("choice2").int() != 6 { return None; }
                let [x, y, alpha] = Self::wheel(p);
                mc3_assets::vinyl::vinyl_color(&self.lists[6], f.index as i8, x, y, alpha)
                    .map(mc3_assets::vinyl::window_scale)
            });
            if self.tint_preview != tint {
                self.tint_preview = tint;
                app.game.garage_tint_update = Some(tint);
            }
            let custom = self.pending.filter(|f| (7..CHROME).contains(&f.slot) && p.get_global("choice3").int() > 0)
                .map(|f| Self::custom_bytes(p, (f.slot - 7) as u8));
            self.show(app, next, custom);
        }
        (name, enabled)
    }
    pub(super) fn install(&mut self, app: &mut App, p: &mut flash::Player) -> Option<i32> {
        p.set_global("gotoinstallation", Value::Int(0));
        self.marked = (0, 0);
        if let Some(f) = self.pending.take() {
            if (7..CHROME).contains(&f.slot) {
                let bytes = self.custom_preview?;
                let installed = app.game.car.as_ref()?.paint.as_ref()?.job.clone();
                let balance = apply_finish(app, p, f.price, |body, _| {
                    body.custom_paint = Some(bytes);
                    body.paint = None;
                })?;
                self.installed = installed;
                return Some(balance);
            }
            return apply_finish(app, p, f.price, |body, record| {
                if f.slot == 3 && !matches!(f.index, 0 | 255) {
                    record.remember_visual(Self::NEON_BOUGHT.0, Self::NEON_BOUGHT.1);
                }
                if f.slot == FLASH {
                    body.neon_flash_rate = Some(f.index);
                } else if f.slot >= CHROME {
                    body.chrome[f.slot - CHROME] = Some(f.index);
                    body.custom_chrome[f.slot - CHROME] = (f.index == 255).then(|| Self::wheel(p));
                } else if f.slot == 6 {
                    body.window_tint = Some(f.index);
                    body.custom_tint = (f.index == 255).then(|| Self::wheel(p));
                } else {
                    body.colors[f.slot] = Some(f.index);
                    body.custom_colors[f.slot] = (f.index == 255).then(|| {
                        let mut wheel = Self::wheel(p);
                        if f.slot != 0 && f.slot != 5 { wheel[2] = 100; }
                        wheel
                    });
                }
            });
        }
        if let (Some([g, i]), Some(save)) = (self.preview, app.game.save.as_mut()) {
            if p.get_global("Fortune").text() == format!("${}.00", save.money) {
                if let Some(slot) = current_slot_mut(save, &app.args) {
                    slot.body.paint = self.preview;
                    slot.body.custom_paint = None;
                    app.args.body = slot.body;
                    app.game.save_changed = true;
                    self.installed = self.groups[g as usize][i as usize].clone();
                    log::info!("garage paint {}", self.installed.name);
                }
            }
        }
        self.show(app, None, None);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_glass_uses_the_window_list_and_preserves_the_custom_row() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = dir.join("flash/ps_vp_350z_04.pck");
        let dir = dir.join("resources/vehicle");
        if !file.on_disk() || !dir.join("decal.pck").on_disk() || !dir.join("decal.ppf").on_disk() { return; }
        let packs = mc3_assets::vinyl::VinylPacks::new(
            mc3_assets::fs::read(dir.join("decal.pck")).unwrap(),
            mc3_assets::fs::read(dir.join("decal.ppf")).unwrap(),
        ).unwrap();
        let mut p = load_flash(&file).unwrap();
        p.step().unwrap();
        let shop = Catalog {
            lists: Catalog::lists(&packs).unwrap(),
            pending: None, wheel_preview: None, tint_preview: None, groups: Vec::new(),
            installed: PaintJob::default(), preview: None, custom_preview: None, marked: (0, 0), opened: None,
        };
        p.set_global("choice1", Value::Int(2));
        for row in 1..=5 {
            p.set_global("selected2", Value::Int(row));
            let finish = shop.finish(&p).2.unwrap();
            assert_eq!(finish.slot, 6);
            assert_eq!(finish.index as i32, row - 1);
        }
        p.set_global("selected2", Value::Int(6));
        let custom = shop.finish(&p).2.unwrap();
        assert_eq!((custom.index, custom.price), (255, 1000));
        let mut record = CarRecord::default();
        record.remember_visual(0x1b6, 0x20);
        record.remember_visual(0x1b7, 0x21);
        Catalog::sync_editors(&mut p, &record);
        // FUN_00329128: one bought neon colour opens them all; `none` stays free and the custom one is its own.
        let neon = |p: &flash::Player| std::array::from_fn(|r| entry(p, "ColorNeonStatus", r as i32 + 1).parse::<u8>().unwrap());
        assert_eq!(neon(&p), [1, 2, 2, 2, 2, 2]);
        record.remember_visual(Catalog::NEON_BOUGHT.0, Catalog::NEON_BOUGHT.1);
        Catalog::sync_editors(&mut p, &record);
        assert_eq!(neon(&p), [1, 3, 3, 3, 3, 2]);
        assert_eq!(entry(&p, "ColorCalipersStatus", 6), "3");
        assert_eq!(entry(&p, "ColorHudStatus", 7), "3");
        assert_eq!(entry(&p, "ColorRimsStatus", 6), "2");
        assert_eq!(shop.finish(&p).2.unwrap().price, 0);
        p.set_global("Color1X", Value::Int(68));
        p.set_global("Color1Y", Value::Int(60));
        p.set_global("ColorA", Value::Int(64));
        assert_eq!(Catalog::wheel(&p), [68, 60, 64]);
        let mut cfg = mc3_assets::tune::Tune::default();
        cfg.set_i32("WindowTintIdx", 2);
        let color = mc3_assets::vinyl::window_tint(&cfg, &shop.lists[6]).unwrap();
        assert_eq!(color, [48.0 / 128.0, 0.0, 0.0, 0.5]);
        cfg.set_i32("WindowTintIdx", 255);
        cfg.set_i32("WindowTintCustomA", 70);
        assert_eq!(mc3_assets::vinyl::window_tint(&cfg, &shop.lists[6]).unwrap()[3], 89.0 / 128.0);
    }

    #[test]
    fn gloss_movie_named_preset_and_custom_gate() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let file = dir.join("flash/ps_vp_350z_04.pck");
        if !file.on_disk() {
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
            lists: Catalog::lists(&packs).unwrap(),
            pending: None,
            wheel_preview: None, tint_preview: None,
            groups,
            preview: None, custom_preview: None, marked: (0, 0), opened: None,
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
        assert_eq!(catalog.resolve(&p), ("custom".to_string(), true, None));
        let gloss = catalog.finish(&p).2.unwrap();
        assert_eq!((gloss.slot, gloss.price), (7, 1000));
        p.set_global("maxchoicecolor", Value::Int(3));
        for n in 1..=3 { p.set_global(&format!("Color{n}X"), Value::Int(20 * n)); }
        let shift = Catalog::custom_bytes(&p, 2);
        assert_eq!([shift[2], shift[5], shift[8]], [60, 40, 20]);
        assert_eq!(&shift[17..23], &[0, 127, 255, 0, 0, 3]);
        let pearl = Catalog::custom_bytes(&p, 3);
        assert_eq!([pearl[2], pearl[5]], [20, 40]);
        for (group, sub, row, slot, index, price) in [
            (3, 1, 3, 0, 3, 0), // copper is the third movie row, fourth colour
            (4, 0, 4, 2, 6, 0),
            (6, 1, 2, 3, 1, 250),
            (7, 0, 1, 4, 0, 0),
            (7, 0, 3, 4, 6, 0),
            (8, 0, 1, 5, 11, 0),
            (6, 2, 2, FLASH, 1, 0),
            (6, 2, 6, FLASH, 5, 0),
            (5, 0, 3, CHROME + 1, 3, 0),
            (5, 0, 6, CHROME + 1, 255, 1000),
        ] {
            p.set_global("choice1", Value::Int(group));
            p.set_global("choice2", Value::Int(sub));
            p.set_global(
                if sub == 0 { "selected2" } else { "selected3" },
                Value::Int(row),
            );
            let (label, ok, item) = catalog.finish(&p);
            assert!(ok, "{group}: {label}");
            let f = item.unwrap();
            assert_eq!((f.slot, f.index, f.price), (slot, index, price), "{label}");
        }
    }

    #[test]
    fn rows_go_by_name_where_a_movie_leaves_some_out() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        if !dir.join("flash/ps_vp_skully_01.pck").on_disk() || !dir.join("resources/vehicle/decal.pck").on_disk() { return; }
        let read = |name: &str| mc3_assets::overlay::read(dir.join("resources/vehicle").join(name)).unwrap();
        let packs = mc3_assets::vinyl::VinylPacks::new(read("decal.pck"), read("decal.ppf")).unwrap();
        let shop = Catalog {
            lists: Catalog::lists(&packs).unwrap(),
            pending: None, wheel_preview: None, tint_preview: None, groups: Vec::new(),
            installed: PaintJob::default(), preview: None, custom_preview: None, marked: (0, 0), opened: None,
        };
        // No glass and no calipers on the chopper, no calipers on the bike; both end with trim and the HUD.
        for (car, slots) in [
            ("skully_01", vec![CHROME + 1, 4, CHROME, 5]),
            ("ninja_03", vec![6, CHROME + 1, 4, CHROME, 5]),
            ("charger_69", vec![6, 2, CHROME + 1, 4, CHROME, 5]),
        ] {
            let mut p = load_flash(&dir.join(format!("flash/ps_vp_{car}.pck"))).unwrap();
            p.step().unwrap();
            p.set_global("selected2", Value::Int(1));
            let found: Vec<_> = (1..=9).filter_map(|row| {
                p.set_global("choice1", Value::Int(row));
                shop.finish(&p).2.map(|f| f.slot)
            }).collect();
            assert_eq!(found, slots, "{car}");
        }
    }

    #[test]
    fn fitted_rows() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        if !dir.join("flash/ps_vp_350z_04.pck").on_disk() || !dir.join("resources/vehicle/decal.pck").on_disk() { return; }
        let read = |name: &str| mc3_assets::overlay::read(dir.join("resources/vehicle").join(name)).unwrap();
        let packs = mc3_assets::vinyl::VinylPacks::new(read("decal.pck"), read("decal.ppf")).unwrap();
        let shop = Catalog {
            lists: Catalog::lists(&packs).unwrap(),
            pending: None, wheel_preview: None, tint_preview: None, groups: PaintJob::groups(&packs).unwrap(),
            installed: PaintJob::default(), preview: None, custom_preview: None, marked: (0, 0), opened: None,
        };
        let mut p = load_flash(&dir.join("flash/ps_vp_350z_04.pck")).unwrap();
        p.step().unwrap();
        let mut cfg = mc3_assets::tune::Tune::default();
        cfg.set_i32("PaintType", 1);
        cfg.set_i32("PaintPreset", 4);
        cfg.set_i32("CaliperColor", 2);
        let mut body = Body::default();
        body.chrome[1] = Some(255);
        let rows = |p: &mut flash::Player, body: &Body, menu, nested| {
            let (slot, key) = open_list(menu, nested).unwrap();
            let Value::Object(o) = p.get_global(&format!("{key}Names")) else { panic!("{key}") };
            let Some(fitted) = Catalog::fitted(body, &cfg, slot) else { return Vec::new() };
            (1..=p.get(o, "length").int()).map(|r| entry(p, &format!("{key}Names"), r)).filter(|n| shop.index(slot, n) == Some(fitted)).collect::<Vec<_>>()
        };
        assert_eq!(rows(&mut p, &body, 4, 0), ["red"]);
        assert_eq!(rows(&mut p, &body, 5, 0), ["custom"]);
        assert_eq!(rows(&mut p, &body, 7, 0), ["nbc_default"]);
        assert_eq!(rows(&mut p, &body, 6, 2), ["nflash_none"]);
        assert_eq!(rows(&mut p, &body, 1, 3), [shop.groups[1][4].name.as_str()]);
        assert!(rows(&mut p, &body, 1, 2).is_empty());
        // The list behind a highlighted row opens on the fitted entry: paint type 1 (ColorMet, the types' row 3), its
        // preset 4, the caliper colour; another type's colours and the rims' sub-menu on row 1 (None).
        let fit = |body: &Body, depth, top, row| shop.fitted_row(&p, body, &cfg, depth, top, row);
        let calipers = (1..).find(|&r| entry(&p, "ColorCalipersNames", r) == "red");
        assert_eq!([fit(&body, 0, 1, 1), fit(&body, 0, 4, 4), fit(&body, 0, 3, 3), fit(&body, 1, 1, 2)], [Some(3), calipers, None, None]);
        assert_eq!(fit(&body, 1, 1, 3).map(|r| entry(&p, "ColorMetNames", r)), Some(shop.groups[1][4].name.clone()));
        body.custom_paint = Some([0; 23]);
        assert_eq!((rows(&mut p, &body, 1, 1), rows(&mut p, &body, 1, 5)), (vec!["custom".into()], vec!["custom".into()]));
    }
}

/// Every row of every list of the Paint Shop, on every vehicle.
#[test]
fn every_paint_shop_row_resolves() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
    let read = |name: &str| mc3_assets::overlay::read(dir.join("resources/vehicle").join(name));
    let (Ok(pck), Ok(ppf), Ok(movies)) = (read("decal.pck"), read("decal.ppf"), mc3_assets::fs::read_dir(dir.join("flash"))) else { return };
    let packs = mc3_assets::vinyl::VinylPacks::new(pck, ppf).unwrap();
    let shop = Catalog {
        lists: Catalog::lists(&packs).unwrap(), pending: None, wheel_preview: None, tint_preview: None,
        groups: PaintJob::groups(&packs).unwrap(), installed: PaintJob::default(), preview: None, custom_preview: None, marked: (0, 0), opened: None,
    };
    let mut missing = Vec::new();
    for file in movies.flatten() {
        let name = file.file_name().into_string().unwrap();
        if !name.starts_with("ps_vp_") || !name.ends_with(".pck") { continue; }
        let mut p = load_flash(&file.path()).unwrap();
        p.step().unwrap();
        for (row, sub) in (1..=9).flat_map(|r| (0..=5).map(move |s| (r, s))) {
            p.set_global("choice1", Value::Int(row));
            // Paint, neon and the HUD colours have submenus.
            let m = menu(&p);
            if m == 0 || matches!(m, 1 | 3 | 6) == (sub == 0) || (m != 1 && sub > 2) { continue; }
            let Some((slot, key)) = open_list(m, sub) else { continue };
            let names = format!("{key}Names");
            let Value::Object(o) = p.get_global(&names) else { missing.push(format!("{name} {names}")); continue };
            for r in 1..=p.get(o, "length").int() {
                let colour = entry(&p, &names, r);
                if shop.index(slot, &colour).is_none() { missing.push(format!("{name} {names} {colour}")); }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

//! The Detail Shop's custom window decal: eight letters for the front or rear window in one of thirteen fonts
//! (customisation.md "Custom window lettering").
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use super::{paint::entry, *};
use crate::garage::Lettering;
use mc3_assets::vinyl::VinylPacks;

/// Byte and bit in the car record (FUN_00327D08): set 0 bit 0x15 for the lettering, 0x17 for a font.
pub(super) const OWNED: (u16, u8) = (0x1b8, 0x20);
const FONT_OWNED: (u16, u8) = (0x1b8, 0x80);
const FONTS: i32 = 2;

/// An open letters or fonts list.
struct Open {
    window: usize,
    menu: i32,
    /// `selected6`; FUN_00326B40 hands the letters to the movie when it changes, else takes the movie's.
    slot: Option<i32>,
    text: Lettering,
    /// The window's switch on entry (DAT_006179BB).
    was_on: u8,
}

#[derive(Default)]
pub(super) struct Editor(Option<Open>);

fn owns(app: &App, (at, bit): (u16, u8)) -> bool {
    let Some((save, car)) = app.game.save.as_ref().zip(app.args.car.as_deref()) else { return false };
    save.car_record(&sound::vp_name(car)).visual_owned.iter().any(|&(o, bits)| o == at && bits & bit != 0)
}

/// The car's lettering: the saved version's, else its `.carcfg`'s.
pub(super) fn fitted(app: &App) -> Lettering {
    app.args.body.lettering.unwrap_or_else(|| crate::player_carcfg(&app.args).map_or_else(Lettering::default, |c| Lettering::read(&c)))
}

/// The window (0 front, 1 rear) whose custom decal menu is entered.
fn window(p: &flash::Player) -> Option<usize> {
    let n = |k| p.get_global(k).int();
    ((detail::group(p, "choice1"), n("choice2"), n("choice4")) == (2, 1, 3)).then(|| usize::try_from(n("choice3") - 1).ok()).flatten().filter(|w| *w < 2)
}

pub(super) fn label(p: &flash::Player) -> Option<String> {
    window(p)?;
    let n = |k| p.get_global(k).int();
    Some(match n("choice5") {
        0 => entry(p, "DecalCustomChoiceNames", n("selected5")),
        FONTS => entry(p, "DecalCustomFontNames", n("selected6")),
        _ => {
            let letter = p.get_global(&format!("DecalsSlot{}", n("selected6"))).int();
            entry(p, "DecalCustomLettersNames", letter + 1)
        }
    })
}

/// The lettering's price while its row is highlighted and not bought yet.
pub(super) fn price(app: &App, p: &flash::Player) -> Option<i32> {
    let n = |k| p.get_global(k).int();
    if (detail::group(p, "choice1"), n("choice2"), n("choice4"), n("selected4")) != (2, 1, 0, 3) || !matches!(n("choice3"), 1 | 2) || owns(app, OWNED) {
        return None;
    }
    Some(dollars(&entry(p, "DecalCategoryPrice", 3))).filter(|v| *v > 0)
}

/// FUN_00328528 / FUN_00328158: the bought lettering reads 3; the fonts are shut (6) while the window has no
/// lettering, and both decal colours while the car has no decal at all.
pub(super) fn sync(app: &App, p: &mut flash::Player, logos: &[i16; 14]) {
    let text = fitted(app);
    if detail::group(p, "choice1") != 2 {
        return;
    }
    let bare = logos[..12].iter().all(|l| *l == 0) && text.on == [0; 2];
    for row in [2, 3] {
        p.set_global_elem("DecalChoiceStatus", row, Value::Int(if bare { 6 } else { 1 }));
    }
    p.set_global_elem("DecalCategoryStatus", 2, Value::Int(if owns(app, OWNED) { 3 } else { 2 }));
    if let Some(w) = window(p) {
        p.set_global_elem("DecalCustomChoiceStatus", 1, Value::Int(if text.on[w] != 0 { 1 } else { 6 }));
    }
}

impl Editor {
    /// Runs the custom decal menu: whether the row can be chosen and what installing would fit. None outside it.
    pub(super) fn select(&mut self, app: &mut App, p: &mut flash::Player, packs: Option<&VinylPacks>) -> Option<(bool, Option<Lettering>)> {
        let n = |k: &str| p.get_global(k).int();
        let menu = window(p).map(|w| (w, n("choice5"))).filter(|m| m.1 > 0);
        if self.0.as_ref().is_some_and(|o| menu != Some((o.window, o.menu))) {
            self.close(app, p, packs);
        }
        let here = window(p)?;
        let Some((w, menu)) = menu else {
            return Some((n("selected5") == 1 || fitted(app).on[here] != 0, None));
        };
        let slot = n("selected6");
        if self.0.is_none() {
            let mut text = fitted(app);
            let was_on = std::mem::replace(&mut text.on[w], 1);
            self.0 = Some(Open { window: w, menu, slot: None, text, was_on });
            if menu == FONTS {
                sync_fonts(app, p, packs, text.font);
            }
            show(app, packs, &text);
        }
        let open = self.0.as_mut()?;
        let before = open.text;
        if menu == FONTS {
            let name = entry(p, "DecalCustomFontNames", slot);
            let font = packs.and_then(|packs| font_index(packs, &name));
            if let Some(font) = font {
                open.text.font = font;
            }
            let text = open.text;
            if before != text {
                show(app, packs, &text);
            }
            let new = font.is_some_and(|f| f != fitted(app).font);
            return Some((new, new.then_some(text)));
        }
        if open.slot != Some(slot) {
            open.slot = Some(slot);
            for (i, letter) in open.text.letters[w].into_iter().enumerate() {
                p.set_global(&format!("DecalsSlot{}", i + 1), Value::Int(letter.into()));
            }
        } else if let Some(letter) = usize::try_from(slot - 1).ok().and_then(|i| open.text.letters[w].get_mut(i)) {
            *letter = p.get_global(&format!("DecalsSlot{slot}")).int().clamp(0, 36) as u8;
        }
        let text = open.text;
        if before != text {
            show(app, packs, &text);
        }
        Some((true, Some(text)))
    }

    /// FUN_003318F8 on leaving without installing: the window's switch and the font go back, the letters stay.
    pub(super) fn close(&mut self, app: &mut App, p: &flash::Player, packs: Option<&VinylPacks>) {
        let Some(open) = self.0.take() else { return };
        let old = fitted(app);
        let mut text = Lettering { font: old.font, ..open.text };
        text.on[open.window] = open.was_on;
        if text != old {
            apply_finish(app, p, 0, |body, _| body.lettering = Some(text));
        }
        show(app, packs, &fitted(app));
    }

    /// Fits the lettering; the list is left with nothing to put back.
    pub(super) fn install(&mut self, text: Lettering, body: &mut Body, record: &mut CarRecord) {
        let (at, bit) = if self.0.take().is_some_and(|o| o.menu == FONTS) { FONT_OWNED } else { OWNED };
        body.lettering = Some(text);
        record.remember_visual(at, bit);
    }
}

fn font_index(packs: &VinylPacks, name: &str) -> Option<u8> {
    (0..=u8::MAX).map_while(|i| Some((i, mc3_assets::plate::logo_texture(packs, mc3_assets::plate::ROOT_LOGO_FONTS, i.into()).ok()?.0)))
        .find(|(_, n)| n.eq_ignore_ascii_case(name))
        .map(|(i, _)| i)
}

/// FUN_003312D0 under a window's custom decal: with `CustomDecalsFonts` (0x7A, slot 3) highlighted, the menu path
/// and row whose fonts list (`selected6`) opens on the fitted font (FUN_004AF280: the table +0x18 by +0x92).
pub(super) fn fonts_behind(p: &flash::Player) -> Option<[i32; 4]> {
    let n = |k| p.get_global(k).int();
    let w = window(p)?;
    let row = n("selected5");
    (n("choice5") == 0 && entry(p, "DecalCustomChoiceNames", row) == "CustomDecalsFonts").then_some([2, 1, w as i32 + 1, 100 + row])
}

/// The fonts list's row of the fitted font, else 1.
pub(super) fn font_row(app: &App, p: &flash::Player, packs: Option<&VinylPacks>) -> i32 {
    let font = fitted(app).font;
    packs.and_then(|packs| (1..=13).find(|&r| font_index(packs, &entry(p, "DecalCustomFontNames", r)) == Some(font))).unwrap_or(1)
}

/// FUN_0032A098 for the fonts: 4 fitted, else 3 once one was bought, else 2.
fn sync_fonts(app: &App, p: &mut flash::Player, packs: Option<&VinylPacks>, font: u8) {
    let Some(packs) = packs else { return };
    let other = if owns(app, FONT_OWNED) { 3 } else { 2 };
    for row in 0..13 {
        let on = font_index(&packs, &entry(p, "DecalCustomFontNames", row + 1)) == Some(font);
        p.set_global_elem("DecalCustomFontStatus", row as usize, Value::Int(if on { 4 } else { other }));
    }
}

/// Draws the car's decal sheet with `text` and keeps it as what cancelled decal previews go back to.
fn show(app: &mut App, packs: Option<&VinylPacks>, text: &Lettering) {
    let sheet = (|| {
        let mut cfg = crate::player_carcfg(&app.args)?;
        if let Some(logos) = app.args.body.logos {
            cfg.set_i16_list("Logos", &logos);
        }
        text.apply(&mut cfg);
        mc3_assets::plate::car_logos(packs?, &cfg).ok()
    })();
    let Some(rgba) = sheet.map(|s| s.rgba()) else { return };
    let Some((index, _)) = logos::texture(app).filter(|(_, old)| old.rgba.len() == rgba.len()) else { return };
    if let Some(t) = app.game.car_scene.as_mut().and_then(|s| s.textures.get_mut(index)) {
        t.rgba.clone_from(&rgba);
    }
    app.game.garage_texture_update = Some((index, rgba));
}

#[test]
fn the_movie_debits_the_decal_on_entry_and_scrolls_the_letters() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/flash/ds_vp_350z_04.pck");
    if !file.on_disk() {
        return;
    }
    let mut p = load_flash(&file).unwrap();
    p.step().unwrap();
    p.set_global("system", Value::Str("ps2".into()));
    p.set_global("Fortune", Value::Str("$22000.00".into()));
    let press = |p: &mut flash::Player, pads: &[u32]| {
        for &pad in pads {
            for i in 0..if pad == 0 { 50 } else { 20 } {
                p.set_pad(if i == 0 { pad } else { 0 });
                p.update(0.033).unwrap();
            }
        }
    };
    press(&mut p, &[0, 8192, 8192, 64, 64, 8192, 64, 32768]);
    assert_eq!((window(&p), p.get_global("selected4").int()), (None, 3));
    assert_eq!(dollars(&entry(&p, "DecalCategoryPrice", 3)), 200);
    press(&mut p, &[64, 4096, 64]);
    assert_eq!((window(&p), p.get_global("Fortune").text()), (Some(1), "$21800.00".into()));
    assert_eq!(label(&p).as_deref(), Some("CustomDecalsLetters"));
    press(&mut p, &[64]);
    for i in 1..=8 {
        p.set_global(&format!("DecalsSlot{i}"), Value::Int(36));
    }
    assert_eq!(label(&p).as_deref(), Some(" "));
    press(&mut p, &[4096, 4096, 8192]);
    assert_eq!((p.get_global("DecalsSlot1").int(), p.get_global("selected6").int()), (1, 2));
    press(&mut p, &[64, 4096, 64]);
    assert_eq!((p.get_global("gotoinstallation").int(), p.get_global("choice5").int()), (1, 0));
}

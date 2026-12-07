//! Licence plates (customisation.md "Licence plates"): the car's `__licenseplate__` texture, a 128 × 64 PSMT8 image the
//! customisation resource (FUN_002C55A0, +0x1810) creates and FUN_002C8DF8 composes from the plate style
//! (`tune/vehicle/customdata/customplates.txt`, read by FUN_002CA7F0 into the 0x4C-byte table at 0x70FC40) and the
//! `.carcfg`'s `LicenseBG` (the style index) and `letter1..7`.
//!
//! The backgrounds and fonts are decal.pck root +0x1C / +0x20: stream records (vtable 0x7AA6F8) into `decal.ppf`
//! whose resource object points (+4) at a texture object (the city layout, tag 0x7A27A8 = 0x7A2320 + 0x488), indexed
//! by each name's first appearance in `customplates.txt` (backgrounds of every style, fonts of styles with letters).
//! Their texels are linear PSMT8 rows (stored bottom row first) with a CSM1-ordered CLUT (+0x84 = 1), as are the
//! plate's own (FUN_002B7448 sets +0x84 for PSMT8 and copies the rows as they are).

use anyhow::{Context, Result, ensure};

use crate::vinyl::VinylPacks;

/// One `plates` entry: `<name> { background b font f textoffset x y numletters n }`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlateStyle {
    pub name: String,
    pub background: String,
    pub font: String,
    pub x: i32,
    pub y: i32,
    pub letters: usize,
}

/// A PSMT8 image as the game holds it: linear indices (row 0 first, the bottom of the picture) and its 256-entry
/// CLUT in CSM1 order (PS2 alpha 0..128).
#[derive(Clone, Debug)]
pub struct IndexedImage {
    pub width: usize,
    pub height: usize,
    pub indices: Vec<u8>,
    pub clut: Vec<[u8; 4]>,
}

/// CSM1 index → CLUT entry (the swap of bits 3 and 4 in FUN_002C8DF8's alpha test).
pub fn csm1(i: u8) -> usize {
    ((i & 0xE7) | ((i >> 1) & 8) | ((i & 8) << 1)) as usize
}

impl IndexedImage {
    /// RGBA8 in memory row order, alpha scaled from the PS2's 0..128.
    pub fn rgba(&self) -> Vec<u8> {
        self.indices
            .iter()
            .flat_map(|&i| {
                let c = self.clut[csm1(i)];
                [c[0], c[1], c[2], (c[3] as u32 * 255 / 128).min(255) as u8]
            })
            .collect()
    }
}

/// The glyph order of the plate fonts (FUN_002C8DB8: the table at 0x6483E0; a character not in it is 26, a space).
pub const GLYPHS: &[u8; 42] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ *@&+ 0123456789";

pub fn glyph(c: u8) -> u8 {
    GLYPHS.iter().position(|&g| g == c).unwrap_or(26) as u8
}

/// Reads `customplates.txt`'s `plates` block in file order (the style index is the `.carcfg`'s `LicenseBG`).
pub fn parse_styles(text: &str) -> Vec<PlateStyle> {
    let mut styles = Vec::new();
    let mut tokens = text.split_whitespace().peekable();
    // `plates {` then `<name> { key values… }` blocks until the closing brace.
    while let Some(t) = tokens.next() {
        if t == "plates" && tokens.peek() == Some(&"{") {
            tokens.next();
            break;
        }
    }
    while let Some(name) = tokens.next() {
        if name == "}" || tokens.next() != Some("{") {
            break;
        }
        let mut s = PlateStyle { name: name.to_owned(), background: String::new(), font: String::new(), x: 0, y: 0, letters: 0 };
        while let Some(key) = tokens.next() {
            match key {
                "}" => break,
                "background" => s.background = tokens.next().unwrap_or_default().to_owned(),
                "font" => s.font = tokens.next().unwrap_or_default().to_owned(),
                "textoffset" => {
                    s.x = tokens.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                    s.y = tokens.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                }
                "numletters" => s.letters = tokens.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                _ => {}
            }
        }
        styles.push(s);
    }
    styles
}

/// The background and font lists as FUN_002CA7F0 builds them (0x7118C0 / 0x711A40): each name once, in order of
/// first use; a font only from styles with letters.
pub fn name_lists(styles: &[PlateStyle]) -> (Vec<String>, Vec<String>) {
    let (mut backgrounds, mut fonts) = (Vec::<String>::new(), Vec::<String>::new());
    for s in styles {
        if !backgrounds.contains(&s.background) {
            backgrounds.push(s.background.clone());
        }
        if s.letters > 0 && !fonts.contains(&s.font) {
            fonts.push(s.font.clone());
        }
    }
    (backgrounds, fonts)
}

/// The plate background (`ROOT_BACKGROUNDS`) or font (`ROOT_FONTS`) `index` of decal.pck, with its name.
pub fn texture(packs: &VinylPacks, field: usize, index: usize) -> Result<(String, IndexedImage)> {
    let res = packs.resource(field, index)?.context("empty plate texture record")?;
    let base = u32_at(res, 0)?;
    let at = |p: u32| -> Result<usize> { Ok((p.checked_sub(base).context("bad pointer")? + 0x20) as usize) };
    let t = at(u32_at(res, 0x24)?)?;
    ensure!(u32_at(res, t)? == 0x007A_27A8, "plate texture record {index}: not a texture object");
    let name = crate::vinyl::cstr(res, at(u32_at(res, t + 0x78)?)?)?;
    let tex0 = u64::from_le_bytes(res.get(t + 0x10..t + 0x18).context("tex0")?.try_into()?);
    ensure!((tex0 >> 20) & 0x3F == 0x13, "{name}: not PSMT8");
    ensure!(res.get(t + 0x84) == Some(&1), "{name}: CLUT not CSM1-ordered");
    let (width, height) = (1usize << ((tex0 >> 26) & 15), 1usize << ((tex0 >> 30) & 15));
    // Level 0's indices, then the CLUT after the last level's indices (CityTextures' layout).
    let levels = (*res.get(t + 0x86).context("levels")? as usize).clamp(1, 7);
    let level = |k: usize| -> Result<(usize, u32)> { Ok((u32_at(res, t + 0x4C + 12 * k)? as usize, u32_at(res, t + 0x50 + 12 * k)?)) };
    let (off0, ref0) = level(0)?;
    let indices = packs.stream(ref0)?.get(off0 + 0x90..off0 + 0x90 + width * height).context("indices past the slot")?.to_vec();
    let (offl, refl) = level(levels - 1)?;
    let last = ((width >> (levels - 1)).max(1) * (height >> (levels - 1)).max(1)).max(16);
    let clut = packs.stream(refl)?.get(offl + 0x90 + last..offl + 0x90 + last + 0x400).context("CLUT past the slot")?;
    let clut = clut.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    Ok((name, IndexedImage { width, height, indices, clut }))
}

pub const ROOT_BACKGROUNDS: usize = 0x1C;
pub const ROOT_FONTS: usize = 0x20;

/// FUN_002C8DF8 in the PSMT8 case (+0x1384 = 5): the plate takes the background's indices and CLUT; then for each of
/// the style's letters, glyph g = (row g >> 4, column g & 15) of 16 × 32 font cells, counted from the font's row 0,
/// is copied to x = `textoffset x` + 16·i, rows from `textoffset y`, both counted from the plate's last row, wherever
/// the glyph's index has alpha > 0x3F in the plate's CLUT.
pub fn compose(style: &PlateStyle, background: &IndexedImage, font: Option<&IndexedImage>, letters: &[u8]) -> IndexedImage {
    // The plate texture (FUN_002C55A0: 128 × 64) receives width × height of the background's indices.
    let (w, h) = (128usize, 64usize);
    let mut plate = IndexedImage { width: w, height: h, indices: background.indices.iter().copied().chain(std::iter::repeat(0)).take(w * h).collect(), clut: background.clut.clone() };
    let Some(font) = font else { return plate };
    for (i, &c) in letters.iter().take(style.letters).enumerate() {
        let g = glyph(c) as usize;
        let (row, col) = (g >> 4, g & 15);
        for gx in 0..16 {
            for gy in 0..32 {
                let (sx, sy) = (col * 16 + gx, font.height as i64 - 1 - (row * 32) as i64 - gy as i64);
                let (dx, dy) = (style.x as i64 + 16 * i as i64 + gx as i64, h as i64 - 1 - (style.y as i64 + gy as i64));
                if sy < 0 || dx < 0 || dy < 0 || dx >= w as i64 || dy >= h as i64 {
                    continue;
                }
                let Some(&src) = font.indices.get(sy as usize * font.width + sx) else { continue };
                if plate.clut[csm1(src)][3] > 0x3F {
                    plate.indices[dy as usize * w + dx as usize] = src;
                }
            }
        }
    }
    plate
}

/// The car's plate from its `.carcfg` (`LicenseBG` and `letter1..7`, carcfg block +0x32..+0x3A, read at 0x2C6AD0).
pub fn car_plate(packs: &VinylPacks, styles: &[PlateStyle], cfg: &crate::tune::Tune) -> Result<IndexedImage> {
    let int = |k: &str| cfg.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
    let style = styles.get(int("LicenseBG").max(0) as usize).context("LicenseBG out of range")?;
    let letters: Vec<u8> = (1..=7).map(|n| int(&format!("letter{n}")) as u8).collect();
    let (backgrounds, fonts) = name_lists(styles);
    // FUN_002CA778 → the list index, clamped to 0..0x5F.
    let bg = backgrounds.iter().position(|b| *b == style.background).context("background")?.min(0x5F);
    let (bg_name, background) = texture(packs, ROOT_BACKGROUNDS, bg)?;
    ensure!(bg_name == style.background, "decal.pck background {bg} is {bg_name}, not {}", style.background);
    let font = match fonts.iter().position(|f| *f == style.font) {
        Some(f) if style.letters > 0 => {
            let (name, font) = texture(packs, ROOT_FONTS, f.min(0x5F))?;
            ensure!(name == style.font, "decal.pck font {f} is {name}, not {}", style.font);
            Some(font)
        }
        _ => None,
    };
    Ok(compose(style, &background, font.as_ref(), &letters))
}

/// Whether the car's logo image (`__logo__`, customisation resource +0x180C) is fully transparent: every `Logos`
/// entry (carcfg +0x74 → car +0x10F8) 0 and neither `UseCustomLogosFront` / `Rear` (+0x61 / +0x62 → +0x10B4 / 5)
/// set. FUN_002C55A0 clears the image (index 0), and FUN_002C966C copies each strip's whole CLUT and indices from
/// logo 0, `dcl_blank_lg` (root +0x14, strips 0–1) or `dcl_blank_sm` (+0x10): both use only index 126, and it and
/// entry 0 have alpha 0 in their CLUTs, so every texel ends with alpha 0 (customisation.md "Licence plates").
pub fn logos_blank(cfg: &crate::tune::Tune) -> bool {
    let all_zero = |k: &str| cfg.get(k).is_none_or(|v| v.iter().all(|s| s.parse::<i32>().unwrap_or(0) == 0));
    all_zero("Logos") && all_zero("UseCustomLogosFront") && all_zero("UseCustomLogosRear")
}

fn u32_at(b: &[u8], o: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(b.get(o..o + 4).context("read past the end")?.try_into()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Option<(VinylPacks, Vec<PlateStyle>)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets");
        let dir = root.join("resources/vehicle");
        let packs = VinylPacks::new(crate::overlay::read(dir.join("decal.pck")).ok()?, crate::overlay::read(dir.join("decal.ppf")).ok()?).ok()?;
        let styles = parse_styles(&crate::overlay::read_to_string(root.join("tune/vehicle/customdata/customplates.txt")).ok()?);
        Some((packs, styles))
    }

    #[test]
    fn stock_logos_are_blank() {
        let parse = |t: &str| crate::tune::Tune::parse(&format!("CarCfg {{
{t}
}}
"));
        assert!(logos_blank(&parse("UseCustomLogosFront 0
 UseCustomLogosRear 0
 Logos 0 0 0 0 0 0 0 0 0 0 0 0 0 0")));
        assert!(!logos_blank(&parse("Logos 0 0 0 0 0 0 0 0 0 0 0 0 74 74")));
        assert!(!logos_blank(&parse("UseCustomLogosFront 1
 Logos 0 0 0 0 0 0 0 0 0 0 0 0 0 0")));
    }

    #[test]
    fn glyph_order_follows_the_font_sheet() {
        assert_eq!(glyph(b'A'), 0);
        assert_eq!(glyph(b'Z'), 25);
        assert_eq!(glyph(b'0'), 32);
        assert_eq!(glyph(b'9'), 41);
        assert_eq!(glyph(b'?'), 26);
    }

    #[test]
    fn the_pack_lists_follow_customplates_order() {
        let Some((packs, styles)) = data() else { return };
        assert_eq!(styles.len(), 81);
        assert_eq!(styles[4], PlateStyle { name: "california_1".into(), background: "ca_plate_1".into(), font: "ca_font_1".into(), x: 10, y: 23, letters: 7 });
        let (backgrounds, fonts) = name_lists(&styles);
        assert_eq!((backgrounds.len(), fonts.len()), (80, 63));
        for (i, b) in backgrounds.iter().enumerate() {
            assert_eq!(&texture(&packs, ROOT_BACKGROUNDS, i).unwrap().0, b);
        }
        for (i, f) in fonts.iter().enumerate() {
            assert_eq!(&texture(&packs, ROOT_FONTS, i).unwrap().0, f);
        }
    }

    #[test]
    fn the_350z_plate_spells_its_letters() {
        let Some((packs, styles)) = data() else { return };
        let cfg = crate::tune::Tune::parse("CarCfg {\n LicenseBG 4\n letter1 52\n letter2 68\n letter3 74\n letter4 69\n letter5 53\n letter6 52\n letter7 50\n}\n");
        let plate = car_plate(&packs, &styles, &cfg).unwrap();
        assert_eq!((plate.width, plate.height, plate.rgba().len()), (128, 64, 128 * 64 * 4));
        // Letters changed pixels inside the text box only, and the "4" cell (x 10..26) holds glyph pixels.
        let (_, bg) = texture(&packs, ROOT_BACKGROUNDS, 4).unwrap();
        let changed: Vec<usize> = (0..128 * 64).filter(|&i| plate.indices[i] != bg.indices[i]).collect();
        assert!(changed.len() > 200, "{} glyph pixels", changed.len());
        assert!(changed.iter().all(|&i| (10..10 + 7 * 16).contains(&(i % 128)) && (64 - 23 - 32..64 - 23).contains(&(i / 128))));
        assert!(changed.iter().any(|&i| (10..26).contains(&(i % 128))));
    }
}

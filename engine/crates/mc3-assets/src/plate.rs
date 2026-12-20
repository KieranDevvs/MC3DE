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
pub const ROOT_LOGOS: usize = 0x10;
pub const ROOT_BIG_LOGOS: usize = 0x14;
pub const ROOT_LOGO_FONTS: usize = 0x18;

/// A `logoTextures` image (decal.pck root +0x10 `logos` 64 × 32, +0x14 `big` 128 × 64, +0x18 `fonts` 256 × 128):
/// the list holds the texture objects themselves (tag 0x7A27A8, resident in decal.pck), whose level 0 (+0x4C
/// offset, +0x50 handle) streams from `decal.ppf`; the CLUT is at the last level's data + 0x90 + u16 +0x80 × 16
/// (FUN_002C966C's copy).
pub fn logo_texture(packs: &VinylPacks, field: usize, index: usize) -> Result<(String, IndexedImage)> {
    let pck = packs.pck();
    let (data, count) = packs.table(field)?;
    ensure!(index < count, "logo {index} out of range ({count})");
    let t = (u32_at(pck, data + index * 4)?.checked_sub(crate::vinyl::BASE).context("bad logo pointer")?) as usize;
    ensure!(u32_at(pck, t)? == 0x007A_27A8, "logo {index}: not a texture object");
    let name = crate::vinyl::cstr(pck, (u32_at(pck, t + 0x78)? - crate::vinyl::BASE) as usize)?;
    let tex0 = u64::from_le_bytes(pck.get(t + 0x10..t + 0x18).context("tex0")?.try_into()?);
    ensure!((tex0 >> 20) & 0x3F == 0x13, "{name}: not PSMT8");
    ensure!(pck.get(t + 0x84) == Some(&1), "{name}: CLUT not CSM1-ordered");
    let (width, height) = (1usize << ((tex0 >> 26) & 15), 1usize << ((tex0 >> 30) & 15));
    let levels = (*pck.get(t + 0x86).context("levels")? as usize).clamp(1, 7);
    let level = |k: usize| -> Result<(usize, u32)> { Ok((u32_at(pck, t + 0x4C + 12 * k)? as usize, u32_at(pck, t + 0x50 + 12 * k)?)) };
    let (off0, ref0) = level(0)?;
    let indices = packs.stream(ref0)?.get(off0 + 0x90..off0 + 0x90 + width * height).context("indices past the slot")?.to_vec();
    let (offl, refl) = level(levels - 1)?;
    let at = offl + 0x90 + u16::from_le_bytes(pck.get(t + 0x80..t + 0x82).context("clut offset")?.try_into()?) as usize * 16;
    let clut = packs.stream(refl)?.get(at..at + 0x400).context("CLUT past the slot")?;
    let clut = clut.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    Ok((name, IndexedImage { width, height, indices, clut }))
}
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

/// Where FUN_002C966C puts the 14 logo strips (x, y) in the 128 × 128 logo image, counted from its last row; strips
/// 0–1 are 128 × 16 from the `big` list, the rest 64 × 16 from `logos` (all doubled in game mode 5, decal_g.pck).
pub const LOGO_STRIPS: [(usize, usize); 14] =
    [(0, 0), (0, 16), (0, 32), (63, 32), (0, 48), (63, 48), (0, 64), (63, 64), (0, 80), (63, 80), (0, 96), (63, 96), (0, 111), (63, 111)];

/// The lettering's width per font (DAT_006199F8, 13 fonts); a letter is 16 rows high.
const LETTER_WIDTH: usize = 16;
/// Letters from this one on are blanks (FUN_002C9670).
const BLANK: usize = 0x24;

/// One window's lettering in FUN_002C9670: the strip at (`x0`, `y0`) is cleared to the font's first texel, the blanks at
/// both ends of the eight letters are dropped and the rest is centred. Letter n is the font sheet's cell
/// (n mod columns, n / columns), its rows counted from the sheet's last row.
fn draw_letters(image: &mut IndexedImage, font: &IndexedImage, letters: [usize; 8], (x0, y0): (usize, usize)) -> Result<()> {
    let (width, last) = (image.width, image.height - 1);
    for y in 0..16 {
        let row = (last - (y0 + y)) * width + x0;
        image.indices[row..row + 128].fill(*font.indices.first().context("empty font")?);
    }
    let first = letters.iter().take_while(|l| **l >= BLANK).count();
    let end = 8 - letters[first..].iter().rev().take_while(|l| **l >= BLANK).count();
    let columns = font.width / LETTER_WIDTH;
    let start = x0 + (128 - LETTER_WIDTH * (end - first)) / 2;
    for (i, letter) in letters[first..end].iter().enumerate() {
        for x in 0..LETTER_WIDTH {
            for y in 0..16 {
                let at = (font.height - 1).checked_sub(letter / columns * 16 + y).context("letter past the font")? * font.width;
                image.indices[(last - (y0 + y)) * width + start + i * LETTER_WIDTH + x] = font.indices[at + letter % columns * LETTER_WIDTH + x];
            }
        }
    }
    Ok(())
}

/// The car's logo image (`__logo__`, customisation resource +0x180C) when its resource is built with logos (+0x1220:
/// the player's cars, not bikes (FUN_004B2188) nor the racers' vehicles, FUN_00416250), composed as FUN_002C966C does
/// on its first run (the strip cache +0x1130 starts at −1, so every strip is drawn): a 128 × 128 PSMT8 image cleared
/// to index 0; for strip i, logo `Logos[i]` (carcfg +0x74 → car +0x10F8) of `big` (i < 2) or `logos` gives its whole
/// CLUT and its rows: texel (x, y) of the strip, y counted from the source's last row, goes to (x0 + x, y0 + y)
/// counted from the image's last row. Every logo image shares one CLUT, whose entries 0 and 126 (`dcl_blank_*`)
/// have alpha 0, so blank strips stay transparent. A window whose `UseCustomLogosFront` / `Rear` (carcfg +0x61 / +0x62 →
/// car +0x10B4 / +0x10B5) is set shows its `Custom<window>Msg1..8` in font `CustomWindowFontRear` instead.
pub fn car_logos(packs: &VinylPacks, cfg: &crate::tune::Tune) -> Result<IndexedImage> {
    const N: usize = 128;
    let logos: Vec<i32> = cfg.get("Logos").map(|v| v.iter().map(|s| s.parse().unwrap_or(0)).collect()).unwrap_or_default();
    let mut image = IndexedImage { width: N, height: N, indices: vec![0; N * N], clut: vec![[0; 4]; 256] };
    for (i, &(x0, y0)) in LOGO_STRIPS.iter().enumerate() {
        let window = ["Front", "Rear"].get(i).filter(|w| cfg.i32(&format!("UseCustomLogos{w}"), 0) != 0);
        if let Some(w) = window {
            let font = usize::try_from(cfg.i32("CustomWindowFontRear", 0)).context("negative font")?;
            let (_, font) = logo_texture(packs, ROOT_LOGO_FONTS, font)?;
            image.clut.clone_from(&font.clut);
            draw_letters(&mut image, &font, std::array::from_fn(|k| cfg.i32(&format!("Custom{w}Msg{}", k + 1), 0) as u8 as usize), (x0, y0))?;
            continue;
        }
        let logo = logos.get(i).copied().unwrap_or(0);
        let field = if i < 2 { ROOT_BIG_LOGOS } else { ROOT_LOGOS };
        let (_, src) = logo_texture(packs, field, usize::try_from(logo).context("negative logo")?)?;
        image.clut.clone_from(&src.clut);
        let w = if i < 2 { 128 } else { 64 };
        for x in 0..w {
            for y in 0..16 {
                let (dx, dy) = (x0 + x, N - 1 - (y0 + y));
                let sy = src.height - 1 - y;
                image.indices[dy * N + dx] = *src.indices.get(sy * src.width + x).context("strip past the logo")?;
            }
        }
    }
    Ok(image)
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
    fn logo_strips_follow_the_carcfg() {
        let Some((packs, _)) = data() else { return };
        let parse = |t: &str| crate::tune::Tune::parse(&format!("CarCfg {{
{t}
}}
"));
        assert_eq!(logo_texture(&packs, ROOT_BIG_LOGOS, 118).unwrap().0, "dcl_mftr_saleen_lg");
        // Stock blank logos: every texel transparent.
        let blank = car_logos(&packs, &parse("Logos 0 0 0 0 0 0 0 0 0 0 0 0 0 0")).unwrap();
        assert_eq!((blank.width, blank.height), (128, 128));
        assert!(blank.rgba().chunks_exact(4).all(|p| p[3] == 0));
        // The Saleen's `Logos 118 …`: only strip 0 (rows 0..16 from the top, the whole width) shows anything.
        let saleen = car_logos(&packs, &parse("Logos 118 0 0 0 0 0 0 0 0 0 0 0 0 0")).unwrap();
        let rgba = saleen.rgba();
        let opaque: Vec<usize> = (0..128 * 128).filter(|&p| rgba[p * 4 + 3] > 0).collect();
        assert!(opaque.len() > 100, "{} opaque texels", opaque.len());
        assert!(opaque.iter().all(|&p| p / 128 >= 128 - 16));
    }

    #[test]
    fn letters_are_trimmed_and_centred() {
        // Cell n of a 256 x 128 sheet is filled with n + 1, its bottom row with 100 + n.
        let cell = |x: usize, y: usize| ((127 - y) / 16 * 16 + x / 16, (127 - y) % 16 == 0);
        let indices = (0..256 * 128).map(|p| { let (n, edge) = cell(p % 256, p / 256); if edge { 100 + n as u8 } else { n as u8 + 1 } }).collect();
        let font = IndexedImage { width: 256, height: 128, indices, clut: vec![[0; 4]; 256] };
        let mut image = IndexedImage { width: 128, height: 128, indices: vec![0; 128 * 128], clut: vec![[0; 4]; 256] };
        draw_letters(&mut image, &font, [36, 0, 36, 35, 36, 36, 36, 36], (0, 16)).unwrap();
        let row = |y: usize| &image.indices[(127 - y) * 128..(128 - y) * 128];
        let clear = font.indices[0];
        assert!(row(15).iter().chain(row(32)).all(|v| *v == 0));
        assert_eq!([row(17)[39], row(17)[40], row(17)[56], row(17)[72], row(17)[87], row(17)[88]], [clear, 1, 37, 36, 36, clear]);
        assert_eq!([row(16)[40], row(16)[72], row(16)[0]], [100, 135, clear]);
        draw_letters(&mut image, &font, [40; 8], (0, 0)).unwrap();
        assert!(image.indices[127 * 128..].iter().all(|v| *v == clear));
    }

    #[test]
    fn window_lettering_uses_the_packs_fonts() {
        let Some((packs, _)) = data() else { return };
        let blank = logo_texture(&packs, ROOT_LOGOS, 0).unwrap().1.clut;
        for i in 0..13 {
            let (name, font) = logo_texture(&packs, ROOT_LOGO_FONTS, i).unwrap();
            assert!(name.starts_with("dcl_font_"), "{name}");
            assert_eq!((font.width, font.height), (256, 128));
            // Graffitti Treat alone has its own CLUT, which the strips drawn after it replace.
            assert_eq!(font.clut == blank, i != 4, "{name}");
        }
        let cfg = |text: &str| crate::tune::Tune::parse(&format!("CarCfg {{\n{text}\n}}\n"));
        let rgba = car_logos(&packs, &cfg("UseCustomLogosRear 1\nCustomRearMsg1 12\nCustomRearMsg2 2\nCustomRearMsg3 28\nCustomRearMsg4 36\nCustomRearMsg5 36\nCustomRearMsg6 36\nCustomRearMsg7 36\nCustomRearMsg8 36")).unwrap().rgba();
        let shown: Vec<usize> = (0..128 * 128).filter(|&p| rgba[p * 4 + 3] > 0).collect();
        assert!(shown.len() > 100 && shown.iter().all(|p| (96..112).contains(&(p / 128)) && (40..88).contains(&(p % 128))), "{shown:?}");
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

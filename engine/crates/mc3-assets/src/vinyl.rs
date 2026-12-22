//! Car vinyls (vinyl.md): `resources/vehicle/decal.pck` (`decal_g.pck` in game mode 5, loaded by FUN_002CADB0 into
//! DAT_006160CC) holds two parallel tables of 2,569 stream records at root +0x0C (clean vinyls) and root +0x08
//! (their damaged variants), indexed by the car's vinyl (car +0x1204). A record is 0x10 bytes: vtable (0x7A2CA8 clean,
//! 0x7AA6E8 damaged), the stream handle's runtime resource pointer, the byte offset in the slot and the handle
//! `pack << 23 | slot` (pack 1 = `decal.ppf`; FUN_0042CC30 loads nothing when bits 23..31 are clear, as for the vinyls
//! without a damaged variant). A streamed resource is a 0x20-byte header (+0x00 the load address of +0x20 that its pointers use,
//! +0x0C its size), then the object at +0x20:
//! - clean (fixup FUN_002CCB10): +0x04 → image (vtable 0x7AA6D8: u16 width +4, u16 height +6, 256 RGBA palette +8,
//!   +0x408 → RLE texels), decoded by FUN_003B2890: a flag byte; when set, an escape byte; then each byte is one
//!   index, and the escape value is followed by a count of further copies of it;
//! - damaged (fixup FUN_00524010): a texture object (u16 width +0, height +2, +0x0C → width × height raw indices,
//!   +0x10 → its own palette); FUN_002C8858 copies only its indices into the car's vinyl texture.
//!
//! The clean object's +0x08 → the vinyl's info (vtable 0x7A2CB8, FUN_002CC440): +0x0C "keep the palette" flag,
//! +0x10 / +0x20 the default colours A / B (RGBA floats). The car's vinyl palette is recoloured by FUN_002CA068
//! ([`recolour`]). Root +0x7C..+0x90 are named colour lists (vtable 0x7A30B8: +0x04 → RGBA floats, +0x08 name,
//! +0x48 → name pointers, +0x4C count): `chromecolors`, `wheelinserts`, `calipercolors`, `opaquecolors`,
//! `windowcolors`, `neoncolors`; the vinyl colours `VinylColorA` / `VinylColorB` index `calipercolors`
//! (root +0x84, FUN_002CC400).

use anyhow::{Context, Result, bail, ensure};

pub(crate) const BASE: u32 = 0x0680_0000 - 0x80;

pub struct VinylPacks {
    pck: Vec<u8>,
    ppf: Vec<u8>,
    slots: Vec<(usize, usize)>,
}

/// A decoded vinyl image: palette indices (row-major) and a 256-entry RGBA palette (alpha 0..128, PS2 scale).
#[derive(Clone, Debug)]
pub struct VinylImage {
    pub width: usize,
    pub height: usize,
    pub indices: Vec<u8>,
    pub palette: Vec<[u8; 4]>,
}

fn u32_at(b: &[u8], o: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(b.get(o..o + 4).context("read past the end")?.try_into()?))
}
fn u16_at(b: &[u8], o: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(b.get(o..o + 2).context("read past the end")?.try_into()?) as usize)
}

impl VinylPacks {
    pub fn new(pck: Vec<u8>, ppf: Vec<u8>) -> Result<VinylPacks> {
        ensure!(ppf.get(0..4) == Some(b"pf05"), "decal.ppf is not a pf05 pack");
        let n = u32_at(&ppf, 4)? as usize;
        let slots = (0..n)
            .map(|i| {
                let e = u32_at(&ppf, 12 + i * 4)? as usize;
                Ok(((e & 0x7FFFF) * 2048, (e >> 20) * 2048))
            })
            .collect::<Result<_>>()?;
        Ok(VinylPacks { pck, ppf, slots })
    }

    pub(crate) fn table(&self, field: usize) -> Result<(usize, usize)> {
        let arr = (u32_at(&self.pck, 0x80 + field)? - BASE) as usize;
        Ok(((u32_at(&self.pck, arr)? - BASE) as usize, u16_at(&self.pck, arr + 4)?))
    }

    /// The decal.pck memory image.
    pub fn pck(&self) -> &[u8] {
        &self.pck
    }

    /// Number of vinyls (the clean table's count).
    pub fn count(&self) -> Result<usize> {
        Ok(self.table(0x0C)?.1)
    }

    /// The streamed resource of record `index` in the table at root `field` (None for an empty handle).
    pub(crate) fn resource(&self, field: usize, index: usize) -> Result<Option<&[u8]>> {
        let (data, count) = self.table(field)?;
        ensure!(index < count, "vinyl {index} out of range ({count})");
        let rec = (u32_at(&self.pck, data + index * 4)? - BASE) as usize;
        let (off, handle) = (u32_at(&self.pck, rec + 8)? as usize, u32_at(&self.pck, rec + 12)? as usize);
        if handle & 0xFF80_0000 == 0 {
            return Ok(None);
        }
        let &(start, len) = self.slots.get(handle & 0xFFFFF).context("bad slot")?;
        let slot = self.ppf.get(start..start + len).context("slot past the end")?;
        let size = u32_at(slot, off + 12)? as usize;
        slot.get(off..off + size).context("resource past the slot end").map(Some)
    }

    /// The `decal.ppf` slot of a stream handle (`pack << 23 | slot`, pack 1).
    pub(crate) fn stream(&self, handle: u32) -> Result<&[u8]> {
        ensure!(handle >> 23 == 1, "handle {handle:#x} is not in decal.ppf");
        let &(start, len) = self.slots.get(handle as usize & 0x7F_FFFF).context("bad slot")?;
        self.ppf.get(start..start + len).context("slot past the end")
    }

    /// The clean vinyl `index` (root +0x0C).
    pub fn clean(&self, index: usize) -> Result<Option<VinylImage>> {
        let Some(res) = self.resource(0x0C, index)? else { return Ok(None) };
        let base = u32_at(res, 0)?;
        let at = |p: u32| -> Result<usize> { Ok((p.checked_sub(base).context("bad pointer")? + 0x20) as usize) };
        let img = at(u32_at(res, 0x24)?)?;
        if u32_at(res, img)? != 0x007A_A6D8 {
            bail!("vinyl {index}: not an image object");
        }
        let (width, height) = (u16_at(res, img + 4)?, u16_at(res, img + 6)?);
        let palette = palette(res, img + 8)?;
        // An empty image (0 x 0, no texel pointer) decodes to nothing (FUN_003B2890 returns early).
        let texels = u32_at(res, img + 0x408)?;
        if texels == 0 {
            return Ok(Some(VinylImage { width: 0, height: 0, indices: Vec::new(), palette }));
        }
        let mut o = at(texels)?;
        // FUN_003B2890. Like the game, a stream that ends before the image does reads on into the bytes after it
        // (zeros past the resource).
        let byte = |o: usize| res.get(o).copied().unwrap_or(0);
        let escape = if byte(o) != 0 { o += 2; Some(byte(o - 1)) } else { o += 1; None };
        let mut indices = Vec::with_capacity(width * height);
        let mut run = 0u32;
        while indices.len() < width * height {
            if run == 0 {
                let b = byte(o);
                o += 1;
                indices.push(b);
                if Some(b) == escape {
                    run = byte(o) as u32;
                    o += 1;
                }
            } else {
                run -= 1;
                indices.push(escape.unwrap_or(0));
            }
        }
        Ok(Some(VinylImage { width, height, indices, palette }))
    }

    /// The damaged variant of vinyl `index` (root +0x08).
    pub fn damaged(&self, index: usize) -> Result<Option<VinylImage>> {
        let Some(res) = self.resource(0x08, index)? else { return Ok(None) };
        let base = u32_at(res, 0)?;
        let at = |p: u32| -> Result<usize> { Ok((p.checked_sub(base).context("bad pointer")? + 0x20) as usize) };
        let (width, height) = (u16_at(res, 0x20)?, u16_at(res, 0x22)?);
        let texels = at(u32_at(res, 0x2C)?)?;
        let indices = res.get(texels..texels + width * height).context("texels past the end")?.to_vec();
        let palette = palette(res, at(u32_at(res, 0x30)?)?)?;
        Ok(Some(VinylImage { width, height, indices, palette }))
    }
}

/// A vinyl's info record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VinylInfo {
    /// +0x0C: the palette is used as stored (no recolouring).
    pub keep_palette: bool,
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
}

/// A named colour list of the root.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorList {
    pub name: String,
    pub colors: Vec<([f32; 4], String)>,
}

/// Root fields of the colour lists.
pub const COLOR_LISTS: [usize; 6] = [0x7C, 0x80, 0x84, 0x88, 0x8C, 0x90];
/// The vinyl colours' list (`calipercolors`).
pub const VINYL_COLORS: usize = 0x84;

fn f32s(b: &[u8], o: usize) -> Result<[f32; 4]> {
    let mut c = [0.0; 4];
    for (k, v) in c.iter_mut().enumerate() {
        *v = f32::from_bits(u32_at(b, o + k * 4)?);
    }
    Ok(c)
}

pub(crate) fn cstr(b: &[u8], o: usize) -> Result<String> {
    let t = b.get(o..).context("string past the end")?;
    let end = t.iter().position(|&c| c == 0).context("unterminated string")?;
    Ok(String::from_utf8_lossy(&t[..end]).into_owned())
}

impl VinylPacks {
    /// The colour list at root `field` (one of [`COLOR_LISTS`]).
    pub fn color_list(&self, field: usize) -> Result<ColorList> {
        let o = (u32_at(&self.pck, 0x80 + field)? - BASE) as usize;
        ensure!(u32_at(&self.pck, o)? == 0x007A_30B8, "root +{field:#x} is not a colour list");
        let colors = (u32_at(&self.pck, o + 4)? - BASE) as usize;
        let names = (u32_at(&self.pck, o + 0x48)? - BASE) as usize;
        let n = u32_at(&self.pck, o + 0x4C)? as usize;
        let colors = (0..n)
            .map(|i| Ok((f32s(&self.pck, colors + i * 16)?, cstr(&self.pck, (u32_at(&self.pck, names + i * 4)? - BASE) as usize)?)))
            .collect::<Result<_>>()?;
        Ok(ColorList { name: cstr(&self.pck, o + 8)?, colors })
    }

    /// Vinyl `index`'s info record (None for an empty handle).
    pub fn info(&self, index: usize) -> Result<Option<VinylInfo>> {
        let Some(res) = self.resource(0x0C, index)? else { return Ok(None) };
        let base = u32_at(res, 0)?;
        let o = (u32_at(res, 0x28)?.checked_sub(base).context("bad pointer")? + 0x20) as usize;
        ensure!(u32_at(res, o)? == 0x007A_2CB8, "vinyl {index}: not an info record");
        Ok(Some(VinylInfo { keep_palette: res[o + 0x0C] != 0, color_a: f32s(res, o + 0x10)?, color_b: f32s(res, o + 0x20)? }))
    }
}

/// FUN_002CA068: the car's vinyl CLUT from the stored palette and the two vinyl colours (car +0x13C0 / +0x13D0,
/// or the info's defaults when `UseDefaultVinylColor`). Per entry (r, g, b, a): s = r / 255 weights colour A,
/// t = g / 255 colour B, each channel c = clamp(A·s + B·t), and w = b / 255 pulls it to grey:
/// rgb = (c + (0.5 − c)·w)·255, alpha = (c + (1 − c)·w) · a. With `keep_palette` the entries are copied unchanged.
pub fn recolour(palette: &[[u8; 4]], keep_palette: bool, a: [f32; 4], b: [f32; 4]) -> Vec<[u8; 4]> {
    if keep_palette {
        return palette.to_vec();
    }
    palette
        .iter()
        .map(|p| {
            let (s, t, w) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
            let c = |k: usize| (a[k] * s + b[k] * t).clamp(0.0, 1.0);
            let rgb = |k: usize| ((c(k) + (0.5 - c(k)) * w) * 255.0) as i32 as u8;
            let alpha = ((c(3) + (1.0 - c(3)) * w) * p[3] as f32 * 0.0078125 * 128.0) as i32 as u8;
            [rgb(0), rgb(1), rgb(2), alpha]
        })
        .collect()
}

/// FUN_00244CE8: HSV (hue 0..1) to RGB.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    if s == 0.0 {
        return [v, v, v];
    }
    let f6 = (h - h.trunc()) * 6.0;
    let i = f6 as i32;
    let f = f6 - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// FUN_00244E08: how far the colour's luma ± chroma (NTSC YIQ, the chroma rotated by 33°) leaves −0.1..1.1: the
/// top (> 0) or the bottom (< 0), 0 inside.
fn chroma_excess(c: [f32; 3]) -> f32 {
    let y = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
    let (u, v) = ((c[2] - y) * 0.492, (c[0] - y) * 0.877);
    let (a, b) = (v * 0.544_639_05 + u * 0.838_670_55, v * 0.838_670_55 - u * 0.544_639_05);
    let m = (a * a + b * b).max(0.0).sqrt();
    if y + m > 1.1 {
        y + m
    } else if y - m < -0.1 {
        y - m
    } else {
        0.0
    }
}

/// FUN_00326C98: scales an out-of-range colour (1.099 / excess above, 0.099 / |excess| below) and clamps to 0..1.
fn legalise(c: [f32; 3]) -> [f32; 3] {
    let e = chroma_excess(c);
    let k = if e > 0.0 { 1.099 / e } else if e < 0.0 { 0.099 / -e } else { 1.0 };
    c.map(|x| (x * k).clamp(0.0, 1.0))
}

/// FUN_00326D88: the customisation colour wheel. (x, y) are the stored 0..255 picker coordinates (`VinylColorAX` /
/// `AY`, …); `value` < 0 selects the darker 0.65-scaled variant, `clamp_value` (the last argument) keeps the
/// value in 0.5..1. Rows below 2y = 255 are a wheel around (64, 64): hue from the angle (asin, FUN_0041CAD0), saturation
/// 1.95 × the radius (beyond 1 the value falls as 1 / s²); rows at or below that are a grey ramp.
pub fn color_wheel(x: f32, y: f32, value: f32, clamp_value: bool) -> [f32; 3] {
    let y2 = y + y;
    if y2 > 255.0 {
        let g = if clamp_value { (y2 - 256.0) * 1.5 + 100.0 } else { (y2 - 256.0) * 3.0 } / 255.0;
        return [g, g, g];
    }
    let fx = (x * 4.0) * 0.003_906_25 - 1.0;
    let fy = (y2 + y2) * 0.003_906_25 - 1.0;
    let mut r = if fx != 0.0 || fy != 0.0 { (fx * fx + fy * fy).max(0.0).sqrt() } else { 0.0 };
    let (ax, ay) = (fx.abs(), fy.abs());
    let k = if ay < ax {
        if ax > 0.001 { (ax - ay) / ax } else { 0.0 }
    } else if ay > 0.001 {
        (ay - ax) / ay
    } else {
        0.0
    };
    let ring = r / ((1.0 - k) * 0.419_999_96 + 1.0);
    let mut hue = if r < 0.01 {
        0.0
    } else {
        let mut a = (fy / r).asin();
        if fx < 0.0 {
            a = std::f32::consts::PI - a;
        }
        360.0 - a * 180.0 / std::f32::consts::PI
    };
    r *= 1.95;
    let mut v = 1.0;
    if r > 1.0 {
        v = 1.0 / r;
        r = 1.0;
        v *= v;
    }
    while hue >= 360.0 {
        hue -= 360.0;
    }
    while hue < 0.0 {
        hue += 360.0;
    }
    hue /= 360.0;
    if value < 0.0 {
        let t = ring + ring;
        if ring > 0.5 {
            r = (t - 1.0) * 0.399_999_98 + 0.6;
            v = (1.0 - (t - 1.0)) * 0.6;
        } else {
            r = t * 0.6;
            v = (1.0 - t) * 0.399_999_98 + 0.6;
        }
        if v < 0.99 {
            v += 0.01;
        }
    }
    if clamp_value {
        v = v.clamp(0.5, 1.0);
    }
    let c = hsv_to_rgb(hue, r, v);
    if value < 0.0 { c.map(|x| x * 0.65) } else { legalise(c) }
}

/// A vinyl colour as the car constructor sets it (0x2C6DF8..0x2C6EE8): `index` into `calipercolors`, or for −1 the
/// colour wheel at (x, y) with alpha / 100.
pub fn vinyl_color(list: &ColorList, index: i8, x: u8, y: u8, alpha: u8) -> Option<[f32; 4]> {
    if index == -1 {
        let c = color_wheel(x as f32, y as f32, 1.0, false);
        Some([c[0], c[1], c[2], alpha as f32 / 100.0])
    } else {
        list.colors.get(index as usize).map(|c| c.0)
    }
}

/// Root field of the chrome colours (`chromecolors`, FUN_002CC3E0).
pub const CHROME_COLORS: usize = 0x7C;
pub const WINDOW_COLORS: usize = 0x8C;
pub const OPAQUE_COLORS: usize = 0x88;

/// FUN_002C6678 selects +0x1360 (chrome, alpha is lift) or +0x1370 (normal RGBA).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecalColor {
    pub chrome: bool,
    pub rgba: [f32; 4],
}

impl DecalColor {
    pub fn from_carcfg(cfg: &crate::tune::Tune, packs: &VinylPacks) -> Option<Self> {
        let chrome = cfg.i32("UseChromeDecals", 0) != 0;
        let (field, key, prefix) = if chrome {
            (CHROME_COLORS, "ChromeDecalColorIdx", "ChromeDecalCustom")
        } else {
            (OPAQUE_COLORS, "DecalColorIdx", "NormalDecalCustom")
        };
        let list = packs.color_list(field).ok()?;
        let index = cfg.i32(key, 1) as i8;
        let [x, y, a] = ["X", "Y", "A"].map(|s| cfg.i32(&format!("{prefix}{s}"), 0) as u8);
        let resolve = if chrome { chrome_color } else { vinyl_color };
        Some(Self { chrome, rgba: resolve(&list, index, x, y, a)? })
    }

    pub fn scale(self) -> [f32; 4] {
        let mut scale = window_scale(self.rgba);
        if self.chrome { scale[3] = 1.0; }
        scale
    }
}

/// FUN_002C6678 stores the list RGBA (or colour wheel and alpha percent) at +0x13A0.
/// FUN_003B7AE8 uses byte RGB and half alpha for program 10's material scale.
pub fn window_scale(rgba: [f32; 4]) -> [f32; 4] {
    let [r, g, b, a] = rgba.map(|x| (x * 255.0) as u8);
    [r, g, b, a.div_ceil(2)].map(|x| x as f32 / 128.0)
}

/// The carcfg's glass colour (car +0x13A0).
pub fn window_color(cfg: &crate::tune::Tune, list: &ColorList) -> Option<[f32; 4]> {
    let byte = |name| cfg.i32(name, 0) as u8;
    let index = cfg.i32("WindowTintIdx", 0) as i8;
    vinyl_color(list, index, byte("WindowTintCustomX"), byte("WindowTintCustomY"), byte("WindowTintCustomA"))
}

/// A race car's window Fresnel terms (`WinFresnelEnvScale`, `Min`, `Max`, `Scale`): the car constructor's +0x13B0
/// (0x2C5B30..0x2C5B54), which the car update FUN_002FC880 writes over the shader's defaults every frame (FUN_002F7968).
pub const WINDOW_FRESNEL: [f32; 4] = [0.9, 0.124, 1.0, 1.5];

/// With a window broken (FUN_002FC880 at 0x2FCAE8..0x2FCBA8): all 0 but the scale, so no reflection.
pub const BROKEN_FRESNEL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The glass colour with a window broken (0x2FCB04..0x2FCB80): +0x13A0 in HSV (FUN_00244BD0) with the saturation at
/// most DAT_00616324 (0.35) and the value DAT_00616328 (0.61), back to RGB (FUN_00244CE8), alpha 1.
pub fn broken_window_color(rgba: [f32; 4]) -> [f32; 4] {
    let [r, g, b, _] = rgba;
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    const V: f32 = 0.61;
    if max == min {
        return [V, V, V, 1.0];
    }
    // The hue stays: a channel's share of the way from the value down to the least one.
    let s = ((max - min) / max).min(0.35);
    let channel = |c: f32| V * (1.0 - s * (max - c) / (max - min));
    [channel(r), channel(g), channel(b), 1.0]
}

/// The glass colour as `window_scale` (car +0x13A0).
pub fn window_tint(cfg: &crate::tune::Tune, list: &ColorList) -> Option<[f32; 4]> {
    window_color(cfg, list).map(window_scale)
}

/// A chrome colour as the car constructor FUN_002C6678 sets it (0x2C6F88..0x2C7050): `ChromeColor` (+0xA5 → car +0x1300),
/// `RimChromecolor` (+0xA6 → +0x1310) and `ExhaustChromeColor` (+0xA7 → +0x1320) index `chromecolors` (root +0x7C),
/// or for −1 the colour wheel at (x, y) with value −1 (FUN_00326D88(x, y, −1, out, 0)) and alpha / 150. The alpha is
/// the chrome classes' ambient lift (`rim_chrome_color_a`: the list's `chrome` is (1, 1, 1, 0.2), the class default).
pub fn chrome_color(list: &ColorList, index: i8, x: u8, y: u8, alpha: u8) -> Option<[f32; 4]> {
    if index == -1 {
        let c = color_wheel(x as f32, y as f32, -1.0, false);
        Some([c[0], c[1], c[2], alpha as f32 / 150.0])
    } else {
        list.colors.get(index as usize).map(|c| c.0)
    }
}

/// The rims' chrome colour from a `.carcfg` (`RimChromecolor`, `RimCustomX` / `Y` / `A`; car +0x1310), which the car
/// update FUN_002FC880 writes every frame through FUN_002F7D10 into the wheel parameter array (car +0x30) at the rim
/// model's `rim_chrome_color_r..a` slots (FUN_003027E4: render object +0x9C..+0xA2).
pub fn rim_chrome_color(cfg: &crate::tune::Tune, list: &ColorList) -> Option<[f32; 4]> {
    let int = |k: &str| cfg.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<i32>().ok());
    chrome_color(list, int("RimChromecolor")? as i8, int("RimCustomX").unwrap_or(0) as u8, int("RimCustomY").unwrap_or(0) as u8, int("RimCustomA").unwrap_or(0) as u8)
}

/// The body's chrome colour (`ChromeColor`, car +0x1300) and the exhaust's (`ExhaustChromeColor`, +0x1320), see
/// [`chrome_color`] and `Material::set_body_chrome`.
pub fn body_chrome_colors(cfg: &crate::tune::Tune, list: &ColorList) -> Option<[[f32; 4]; 2]> {
    let byte = |k: String| cfg.i32(&k, 0) as u8;
    let get = |key: &str, custom: &str| {
        chrome_color(list, cfg.i32(key, 0) as i8, byte(format!("{custom}X")), byte(format!("{custom}Y")), byte(format!("{custom}A")))
    };
    Some([get("ChromeColor", "ChromeCustom")?, get("ExhaustChromeColor", "ExhaustCustom")?])
}

/// Root field of the wheel insert colours (`wheelinserts`, FUN_002CC410).
pub const WHEEL_INSERTS: usize = 0x80;

/// The rims' insert colour from a `.carcfg` (FUN_002C6678 at 0x2C7070..0x2C70E8: `RimInsertColor` +0xA8 indexes
/// `wheelinserts` (root +0x80), or for −1 the colour wheel at (`RimInsertCustomX`, `Y`) with value 1 and alpha
/// `RimInsertCustomA` / 100; car +0x1330), which the car update FUN_002FC880 writes every frame through FUN_002F7D90
/// into the rim model's `rim_insert_color_r..a` slots (FUN_003027F0: render object +0xA4..+0xAA).
pub fn rim_insert_color(cfg: &crate::tune::Tune, list: &ColorList) -> Option<[f32; 4]> {
    let int = |k: &str| cfg.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<i32>().ok());
    vinyl_color(list, int("RimInsertColor")? as i8, int("RimInsertCustomX").unwrap_or(0) as u8, int("RimInsertCustomY").unwrap_or(0) as u8, int("RimInsertCustomA").unwrap_or(0) as u8)
}

/// A car's vinyl choice from its `.carcfg` (car-definition.md: `Vinyl` +0x90, the vinyl colour block +0x9C..+0xB1);
/// `Vinyl` is the decal.pck index (FUN_002C7518), and vinyl 0 is fully transparent (no vinyl).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarVinyl {
    pub index: usize,
    pub use_default_colors: bool,
    /// (`VinylColorA`, `AX`, `AY`, `AAlpha`) and likewise B.
    pub a: (i8, u8, u8, u8),
    pub b: (i8, u8, u8, u8),
}

impl CarVinyl {
    pub fn from_carcfg(cfg: &crate::tune::Tune) -> CarVinyl {
        let int = |k: &str| cfg.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let color = |c: &str| (int(&format!("VinylColor{c}")) as i8, int(&format!("VinylColor{c}X")) as u8, int(&format!("VinylColor{c}Y")) as u8, int(&format!("VinylColor{c}Alpha")) as u8);
        CarVinyl { index: int("Vinyl").max(0) as usize, use_default_colors: int("UseDefaultVinylColor") != 0, a: color("A"), b: color("B") }
    }

    /// The two vinyl colours (car +0x13C0 / +0x13D0, or the info's defaults with `UseDefaultVinylColor`).
    pub fn colors(&self, packs: &VinylPacks, info: &VinylInfo) -> Result<([f32; 4], [f32; 4])> {
        if self.use_default_colors {
            return Ok((info.color_a, info.color_b));
        }
        let list = packs.color_list(VINYL_COLORS)?;
        let c = |(i, x, y, al): (i8, u8, u8, u8)| vinyl_color(&list, i, x, y, al).with_context(|| format!("vinyl colour {i} out of range"));
        Ok((c(self.a)?, c(self.b)?))
    }
}

/// FUN_002C8858's zone copy: the damaged vinyl's indices inside each sub-zone UV rectangle `(min, max)` replace the
/// car vinyl's (damage.md "Drawing"). Per rectangle, the columns from (int)(W·u0), (int)(W·(u1 + 0.5/W) − W·u0) of
/// them, and the rows from (int)(W·v0) (the game scales v0 by the width too), (int)(H·(v1 + 0.5/H) − H·v0) of them;
/// both images are indexed with the width as the row stride. Texels past the image are skipped (the game has no
/// bounds check). No rectangles (a car without zones): the whole image.
pub fn copy_damage(dst: &mut [u8], src: &[u8], width: usize, height: usize, rects: &[([f32; 2], [f32; 2])]) {
    if rects.is_empty() {
        let n = (width * height).min(dst.len()).min(src.len());
        dst[..n].copy_from_slice(&src[..n]);
        return;
    }
    let (w, h) = (width as f32, height as f32);
    for &(min, max) in rects {
        let x0f = w * min[0];
        let cols = (w * (max[0] + 0.5 / w) - x0f) as i32;
        let rows = (h * (max[1] + 0.5 / h) - h * min[1]) as i32;
        let (x0, y0) = (x0f as i32, (w * min[1]) as i32);
        for r in 0..rows {
            for c in 0..cols {
                let (x, y) = (x0 + c, y0 + r);
                if x < 0 || y < 0 || x as usize >= width || y as usize >= height {
                    continue;
                }
                let i = y as usize * width + x as usize;
                if let (Some(d), Some(&s)) = (dst.get_mut(i), src.get(i)) {
                    *d = s;
                }
            }
        }
    }
}

fn palette(res: &[u8], o: usize) -> Result<Vec<[u8; 4]>> {
    let p = res.get(o..o + 0x400).context("palette past the end")?;
    Ok(p.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect())
}

impl VinylImage {
    /// RGBA8 with the PS2 alpha (0..128) scaled to 0..255.
    pub fn rgba(&self) -> Vec<u8> {
        self.indices
            .iter()
            .flat_map(|&i| {
                let c = self.palette[i as usize];
                [c[0], c[1], c[2], (c[3] as u32 * 255 / 128).min(255) as u8]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_window_keeps_its_hue() {
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
        assert_eq!(broken_window_color([0.2, 0.2, 0.2, 0.4]), [0.61, 0.61, 0.61, 1.0]);
        // Saturation 0.25 stays, 1 is cut to 0.35.
        assert!(near(broken_window_color([0.8, 0.7, 0.6, 0.1]), [0.61, 0.61 * 0.875, 0.61 * 0.75, 1.0]));
        assert!(near(broken_window_color([1.0, 0.0, 0.0, 0.1]), [0.61, 0.61 * 0.65, 0.61 * 0.65, 1.0]));
    }

    fn packs() -> Option<VinylPacks> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/vehicle");
        let pck = crate::overlay::read(dir.join("decal.pck")).ok()?;
        let ppf = crate::overlay::read(dir.join("decal.ppf")).ok()?;
        Some(VinylPacks::new(pck, ppf).unwrap())
    }

    #[test]
    fn damage_copy_follows_the_uv_rectangles() {
        // 8 × 8: u 0.25..0.5 → columns 2.. for (int)(8 · 0.5625 − 2) = 2; v 0.5..0.75 → rows 4.. for 2.
        let mut dst = vec![0u8; 64];
        let src = vec![9u8; 64];
        copy_damage(&mut dst, &src, 8, 8, &[([0.25, 0.5], [0.5, 0.75])]);
        let set: Vec<usize> = (0..64).filter(|&i| dst[i] == 9).collect();
        assert_eq!(set, vec![4 * 8 + 2, 4 * 8 + 3, 5 * 8 + 2, 5 * 8 + 3]);
        let mut all = vec![0u8; 64];
        copy_damage(&mut all, &src, 8, 8, &[]);
        assert!(all.iter().all(|&b| b == 9));
    }

    #[test]
    fn every_vinyl_and_its_damaged_variant_decode() {
        let Some(p) = packs() else { return };
        let n = p.count().unwrap();
        assert_eq!(n, 2569);
        let (mut clean, mut damaged) = (0, 0);
        for i in 0..n {
            let c = p.clean(i).unwrap_or_else(|e| panic!("clean {i}: {e:#}"));
            let d = p.damaged(i).unwrap_or_else(|e| panic!("damaged {i}: {e:#}"));
            if let Some(c) = &c {
                clean += 1;
                assert!(matches!(c.width, 0 | 128 | 256), "vinyl {i}: {}", c.width);
                if let Some(d) = &d
                    && c.width > 0
                {
                    assert_eq!((c.width, c.height), (d.width, d.height), "vinyl {i}");
                }
            }
            damaged += d.is_some() as usize;
        }
        println!("{clean} clean, {damaged} damaged of {n}");
        assert_eq!(clean, n);
        for i in 0..n {
            p.info(i).unwrap_or_else(|e| panic!("info {i}: {e:#}")).unwrap();
        }
    }

    #[test]
    fn carcfg_vinyl_fields() {
        let cfg = crate::tune::Tune::parse("type: a
CarCfg {
  UseDefaultVinylColor 0 
  VinylColorA -1 
  VinylColorAX 64 
  VinylColorAY 64 
  VinylColorAAlpha 90 
  VinylColorB 1 
  Vinyl 662 
}
");
        let v = CarVinyl::from_carcfg(&cfg);
        assert_eq!(v, CarVinyl { index: 662, use_default_colors: false, a: (-1, 64, 64, 90), b: (1, 0, 0, 0) });
        let Some(p) = packs() else { return };
        let info = p.info(662).unwrap().unwrap();
        let (a, b) = v.colors(&p, &info).unwrap();
        assert_eq!(a, [1.0, 1.0, 1.0, 0.9]);
        assert_eq!(b, [1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn colour_lists_read() {
        let Some(p) = packs() else { return };
        let names: Vec<_> = COLOR_LISTS.iter().map(|&f| p.color_list(f).unwrap()).map(|l| (l.name, l.colors.len())).collect();
        assert_eq!(names[2], ("calipercolors".to_string(), 17));
        assert_eq!(names[5], ("neoncolors".to_string(), 11));
        let calipers = p.color_list(VINYL_COLORS).unwrap();
        assert_eq!(calipers.colors[1], ([1.0, 1.0, 1.0, 1.0], "white".to_string()));
    }

    #[test]
    fn rim_chrome_colour_follows_the_carcfg() {
        let cfg = |idx: i32| crate::tune::Tune::parse(&format!("RimChromecolor {idx}\nRimCustomX 64\nRimCustomY 64\nRimCustomA 75\n"));
        let Some(p) = packs() else { return };
        let list = p.color_list(CHROME_COLORS).unwrap();
        assert_eq!(list.name, "chromecolors");
        // Entry 0 `chrome` is the rim class's default (1, 1, 1, lift 0.2); entry 1 `gold`.
        assert_eq!(rim_chrome_color(&cfg(0), &list), Some([1.0, 1.0, 1.0, 0.2]));
        assert_eq!(rim_chrome_color(&cfg(1), &list).map(|c| c[3]), Some(0.5));
        // 255 (−1): the colour wheel with value −1 (× 0.65) and alpha / 150.
        let w = color_wheel(64.0, 64.0, -1.0, false);
        assert_eq!(rim_chrome_color(&cfg(255), &list), Some([w[0], w[1], w[2], 0.5]));
    }

    #[test]
    fn rim_insert_colour_follows_the_carcfg() {
        let cfg = |idx: i32| crate::tune::Tune::parse(&format!("RimInsertColor {idx}\nRimInsertCustomX 128\nRimInsertCustomY 64\nRimInsertCustomA 50\n"));
        let Some(p) = packs() else { return };
        let list = p.color_list(WHEEL_INSERTS).unwrap();
        assert_eq!(list.name, "wheelinserts");
        assert_eq!(rim_insert_color(&cfg(0), &list), Some(list.colors[0].0));
        // 255 (−1): the colour wheel with value 1 and alpha / 100.
        let w = color_wheel(128.0, 64.0, 1.0, false);
        assert_eq!(rim_insert_color(&cfg(255), &list), Some([w[0], w[1], w[2], 0.5]));
    }

    #[test]
    fn colour_wheel_maps_hue_and_grey() {
        // Centre: no saturation, white (legalised: luma 1 > 1.1 is false, so unchanged).
        assert_eq!(color_wheel(64.0, 64.0, 1.0, false), [1.0, 1.0, 1.0]);
        // Right edge of the wheel (fx = 1, fy = 0): hue 0 → saturated red, value 1 / 1.95².
        let c = color_wheel(128.0, 64.0, 1.0, false);
        assert!(c[1] == 0.0 && c[2] == 0.0 && c[0] > 0.0, "{c:?}");
        // Below the wheel: the grey ramp.
        assert_eq!(color_wheel(0.0, 128.0, 1.0, false), [0.0; 3]);
        assert!((color_wheel(0.0, 170.0, 1.0, false)[0] - 84.0 * 3.0 / 255.0).abs() < 1e-6);
        assert_eq!(hsv_to_rgb(1.0 / 3.0, 1.0, 1.0), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn recolour_weights_the_two_colours() {
        let a = [1.0, 0.0, 0.0, 1.0];
        let b = [0.0, 0.0, 1.0, 1.0];
        // Pure A, pure B, then A pulled fully to grey; alpha scales the stored alpha.
        let p = recolour(&[[255, 0, 0, 128], [0, 255, 0, 64], [255, 0, 255, 128]], false, a, b);
        assert_eq!(p[0], [255, 0, 0, 128]);
        assert_eq!(p[1], [0, 0, 255, 64]);
        assert_eq!(p[2], [127, 127, 127, 128]);
    }
}

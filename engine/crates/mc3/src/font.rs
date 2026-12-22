//! The game's bitmap fonts (`fonts/*.fonttex`, exported by `mc3de strings` to `<data>/strings/fonts`) and text
//! layout as the game draws it (docs/formats/strings.md): a glyph is placed at (x, line y + a + baseline) and the pen
//! advances by w + b + spacing; a space advances the space width; a newline adds the line height.
//! Fonts with a non-zero outline margin (header [6..9]) also load the `_NNs` pages (black, alpha-only); the draw
//! routine FUN_002BC8A0 then makes two passes over the same glyph rectangles and positions, the outline page first.

use anyhow::{Context, Result};
use mc3_render::ui::{Sprite, UiLayer, UiSampling, UiTexture};
use std::path::Path;

#[derive(Clone, Copy, Debug)]
struct Glyph {
    ch: u32,
    page: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    a: f32,
    b: f32,
}

pub struct Font {
    /// The lists' scroll arrows, up and down (`load_arrows`).
    pub arrows: Option<[UiTexture; 2]>,
    glyphs: Vec<Glyph>,
    pages: Vec<UiTexture>,
    outline: Vec<UiTexture>,
    page_size: Vec<(f32, f32)>,
    line_height: f32,
    spacing: f32,
    space: f32,
    baseline: f32,
    /// Header [5] (+0x3C): with the baseline [4] (+0x38) the measured line height (FUN_002BC8A0's measure pass).
    descent: f32,
    #[allow(dead_code)]
    /// Monospace cell: the loader FUN_002BC048 replaces header [3] (+0x34) with the largest w + b of all glyphs.
    cell: f32,
    /// The pictures of keyboard keys (`keycaps`, PC-only), the game font's largest symbols in size: their height and the
    /// top edge's offset `a`, about the capitals' middle.
    caps: UiTexture,
    cap: (f32, f32),
    /// FUN_002BDB20's flag +0x60 as a pixel offset: 0.5 with bilinear pages, 0 with nearest ones ([`smooth`]).
    half: f32,
}

/// Whether a font's +0x60 is set: bilinear pages and a pen without the − 0.5. Fonts are shared by name, so the last
/// setter counts: the drop counter's setup (FUN_00278258) sets `spaceout-bold` after the clock, rank and lap counter
/// clear it, and the lists (FUN_005864B0) and text splashes set `smallspace`. The others stay clear.
fn smooth(name: &str) -> bool {
    matches!(name, "smallspace" | "spaceout-bold")
}

/// `Glyph::page` of a key's picture.
const CAPS: usize = usize::MAX;

/// A key's height over a capital's.
const CAP_HEIGHT: f32 = 1.3;

const BACKSPACE: char = '\u{8}';

/// A text box's horizontal alignment within its width (box +0x18): flag 4 right, flag 1 centre, else left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    /// Neither flag (the help box, `Alignment` 1).
    Left,
    Centre(f32),
    Right(f32),
}

impl Font {
    /// Loads `<dir>/<name>.json` and its pages `<name>_NN.png` (and `_NNs.png` when the font is outlined).
    pub fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str) -> Result<Font> {
        let path = dir.join(format!("{name}.json"));
        let json: serde_json::Value = serde_json::from_slice(&mc3_assets::overlay::read(&path).with_context(|| format!("reading {}", path.display()))?)?;
        let header: Vec<f32> = json["header"].as_array().context("header")?.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect();
        let glyphs: Vec<Glyph> = json["glyphs"]
            .as_array()
            .context("glyphs")?
            .iter()
            .filter_map(|g| {
                let v: Vec<f64> = g.as_array()?.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
                Some(Glyph { ch: v[0] as u32, page: v[1] as usize, x: v[2] as f32, y: v[3] as f32, w: v[4] as f32, h: v[5] as f32, a: v[6] as f32, b: v[7] as f32 })
            })
            .collect();
        let page_count = json["pages"].as_u64().unwrap_or(1) as usize;
        let outlined = header.get(6..10).is_some_and(|m| m.iter().any(|v| *v != 0.0));
        let mut pages = Vec::new();
        let mut page_size = Vec::new();
        let mut outline = Vec::new();
        let read_page = |file: String| -> Result<image::RgbaImage> {
            let png = dir.join(file);
            Ok(crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8())
        };
        // A page past the textures the disc has (`bigstencil` names 9 pages, with 3 symbols on its page 8, and ships
        // 8) draws with the renderer's default texture, the white DAT_006F4864 (FUN_00522618 gives 0 for a missing
        // texture, FUN_005226D0 selects the default for 0): a solid block in the text's colour.
        let page = |k: usize, file: String| -> Result<image::RgbaImage> {
            match read_page(file) {
                Ok(img) => Ok(img),
                Err(e) if 0 < k => {
                    log::warn!("font {name}: {e:#}; its glyphs on page {k} draw white");
                    Ok(image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])))
                }
                Err(e) => Err(e),
            }
        };
        // The pages' `flags2` 0x00010001 clamps both axes.
        let sampling = UiSampling { bilinear: smooth(name), ..Default::default() };
        for k in 0..page_count {
            let img = page(k, format!("{name}_{k:02}.png"))?;
            let (w, h) = img.dimensions();
            pages.push(ui.add_texture_sampled(device, queue, w, h, &img, sampling));
            page_size.push((w as f32, h as f32));
            if outlined {
                let img = page(k, format!("{name}_{k:02}s.png"))?;
                let (w, h) = img.dimensions();
                outline.push(ui.add_texture_sampled(device, queue, w, h, &img, sampling));
            }
        }
        let capital = glyphs.iter().find(|g| g.ch == u32::from('H')).map_or((header[0] * 0.8, -header[0] * 0.6), |g| (g.h, g.a));
        let cap = (capital.0 * CAP_HEIGHT, capital.1 + capital.0 * (1.0 - CAP_HEIGHT) * 0.5);
        Ok(Font {
            arrows: None,
            caps: crate::keycaps::texture(ui, device, queue),
            cap,
            cell: glyphs.iter().map(|g| g.w + g.b).fold(0.0, f32::max),
            glyphs,
            pages,
            outline,
            page_size,
            line_height: header[0],
            spacing: header[1],
            space: header[2],
            baseline: header[4],
            descent: header.get(5).copied().unwrap_or(0.0),
            half: if smooth(name) { 0.5 } else { 0.0 },
        })
    }

    /// The menus' font with the images every list owns (FUN_005864B0).
    pub fn with_arrows(mut self, ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path) -> Font {
        let mut load = |name| crate::navsys_draw::load_texture(ui, device, queue, tune_dir, name, Default::default()).map_err(|e| log::warn!("{name}: {e:#}")).ok();
        self.arrows = load("ui_arrowup").zip(load("ui_arrowdown")).map(|(u, d)| [u, d]);
        self
    }

    fn glyph(&self, ch: u32) -> Option<Glyph> {
        if let Some(c) = char::from_u32(ch).filter(|&c| crate::keycaps::is_key(c)) {
            let (h, a) = self.cap;
            return Some(Glyph { ch, page: CAPS, x: 0.0, y: 0.0, w: crate::keycaps::atlas().aspect(c) * h, h, a, b: 0.0 });
        }
        self.glyphs.binary_search_by_key(&ch, |g| g.ch).ok().map(|i| self.glyphs[i])
    }

    /// Sprites for `text` with its top-left line origin at (x, y), scaled by `scale`, tinted `color`.
    /// Line advance in pixels at scale 1.
    pub fn line_height(&self) -> f32 {
        self.line_height
    }

    /// The width FUN_002BC8A0 gives a line in a text box: the last glyph's pen position (stored in 1/16 pixels, read
    /// back whole) + scale · (w + b), the pen starting at 0.499; 0 for a line without glyphs.
    pub fn line_width(&self, line: &str, scale: f32) -> f32 {
        let line = &*crate::prompts::menu(line);
        let mut px = 0.499f32;
        let mut width = 0.0;
        for c in line.chars() {
            let glyph = if c == ' ' || c == BACKSPACE { None } else { self.glyph(c as u32) };
            match (c, glyph) {
                (BACKSPACE, _) => px -= (((self.space as i32) / 4) as f32) * scale,
                (_, None) => px += self.space * scale,
                (_, Some(g)) => {
                    width = ((px * 16.0) as i32 >> 4) as f32 + scale * (g.w + g.b);
                    px += (g.w + g.b + self.spacing) * scale;
                }
            }
        }
        (width as i32) as f32
    }

    /// FUN_002BC8A0's wrap (text box flag 8) as line breaks: the pen runs from the box's left edge (+0x14, 0) + 0.499
    /// at `scale`; a glyph whose right end (pen + scale · w) reaches the box's right edge (+0x18, `right`) starts a new
    /// line, from just after the line's last space when it has one (that space is dropped), else at the glyph.
    pub fn wrap(&self, text: &str, scale: f32, right: f32) -> String {
        self.wrap_from(text, scale, 0.0, right)
    }

    /// [`Self::wrap`] with the box's left edge +0x14 at `left`: the first line's pen starts at the box origin (+4, 0)
    /// and each new line's at `left` + 0.499.
    pub fn wrap_from(&self, text: &str, scale: f32, left: f32, right: f32) -> String {
        let chars: Vec<char> = crate::prompts::menu(text).chars().collect();
        let mut out: Vec<char> = Vec::with_capacity(chars.len());
        let mut px = 0.499f32;
        let mut space: Option<usize> = None;
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let glyph = if c == '\n' || c == ' ' || c == BACKSPACE { None } else { self.glyph(c as u32) };
            match (c, glyph) {
                ('\n', _) => {
                    px = left + 0.499;
                    space = None;
                    out.push(c);
                }
                (' ', _) => {
                    space = Some(out.len());
                    px += self.space * scale;
                    out.push(c);
                }
                (BACKSPACE, _) => {
                    px -= (((self.space as i32) / 4) as f32) * scale;
                    out.push(c);
                }
                (_, None) => {
                    px += self.space * scale;
                    out.push(c);
                }
                (_, Some(g)) => {
                    if right <= px + scale * g.w {
                        if let Some(sp) = space.take() {
                            // Back to the last space: it becomes the break and the line restarts after it.
                            let back = out.len() - sp - 1;
                            out.truncate(sp);
                            out.push('\n');
                            px = left + 0.499;
                            i -= back;
                            continue;
                        }
                        out.push('\n');
                        px = left + 0.499;
                    }
                    px += (g.w + g.b + self.spacing) * scale;
                    out.push(c);
                }
            }
            i += 1;
        }
        out.into_iter().collect()
    }

    /// FUN_002BC8A0 through a text box (+0x50 of a HUD element): each line is placed from the box origin (+4 / +8,
    /// here 0) with the pen at 0.499 and shifted by the box alignment against the box width (+0x18): flag 4 right
    /// (W − width), else flag 1 centre ((W − width) / 2). Returns the measure (FUN_002BD9F0): the widest line's right
    /// end after the shift and the height ((last line y + header[4] + header[5]) · scale + scale). Sprites are
    /// pushed only when `out` is given. The GS samples a pixel at its whole coordinate and the port at its centre, so
    /// the game's x − 0.5 is x here and its unshifted x is x + 0.5.
    #[allow(clippy::too_many_arguments)]
    pub fn layout_box(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], align: Align, mut out: Option<&mut Vec<Sprite>>) -> (f32, f32) {
        let text = &*crate::prompts::menu(text);
        let mut right = 0.0f32;
        let mut line_y = 0.0;
        for (k, line) in text.split('\n').enumerate() {
            if k > 0 {
                line_y += self.line_height * scale;
            }
            let w = self.line_width(line, scale);
            let shift = match align {
                Align::Left => 0.0,
                Align::Right(width) => width - w,
                Align::Centre(width) => (((width - w) * 8.0) as i32 >> 4) as f32,
            };
            if w > 0.0 {
                right = right.max(shift + w);
            }
            if let Some(o) = out.as_deref_mut() {
                self.layout_with(line, x + self.half + 0.499 + shift, y + self.half + 0.499 + line_y, scale, color, None, o);
            }
        }
        (right, ((line_y + self.baseline + self.descent) * scale + scale) as i32 as f32)
    }

    /// FUN_002BC8A0 through a box with flags 9 (centred and wrapped): the text wrapped from `left` (+0x14) to `right`
    /// (+0x18, [`Self::wrap_from`]); each line's width counts from its start pen (0 for the first, `left` after a
    /// break) and it is shifted by half of `right` less that end.
    #[allow(clippy::too_many_arguments)]
    pub fn layout_centre_wrap(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], left: f32, right: f32, out: &mut Vec<Sprite>) {
        let wrapped = self.wrap_from(text, scale, left, right);
        for (k, line) in wrapped.split('\n').enumerate() {
            let start = if k == 0 { 0.0 } else { left };
            let end = start + self.line_width(line, scale);
            let shift = (((right - end) * 8.0) as i32 >> 4) as f32;
            self.layout_with(line, x + self.half + start + shift + 0.499, y + self.half + 0.499 + k as f32 * self.line_height * scale, scale, color, None, out);
        }
    }

    /// FUN_002BC8A0 through a box with flags 0x50A and its own scales (+0x30 / +0x34): the text wrapped from 0 to
    /// `right` on the scaled x, its pen (from the box's +8, `pen_y`) in unscaled units under the scales, at the
    /// origin `x`, `y`. Returns the pen y flag 0x100 writes back: its whole part plus the line height.
    #[allow(clippy::too_many_arguments)]
    pub fn layout_pen(&self, text: &str, (x, y): (f32, f32), pen_y: f32, (sx, sy): (f32, f32), color: [f32; 4], right: f32, out: &mut Vec<Sprite>) -> f32 {
        let wrapped = self.wrap_from(text, 1.0, 0.0, right / sx);
        let start = out.len();
        self.layout_with(&wrapped, 0.499, pen_y + 0.499, 1.0, color, None, out);
        for s in &mut out[start..] {
            let [a, b, w, h] = s.dst;
            s.dst = [x + self.half + a * sx, y + self.half + b * sy, w * sx, h * sy];
        }
        let last = pen_y + 0.499 + wrapped.matches('\n').count() as f32 * self.line_height;
        last.trunc() + self.line_height
    }

    pub fn layout(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], out: &mut Vec<Sprite>) {
        self.layout_with(text, x, y, scale, color, None, out);
    }

    /// As [`Self::layout`] in the draw routine's monospace mode (text box flag bit 7): every character takes one
    /// cell (`cell`, or the font's widest w + b when None; a text box may override it at +0x24) and glyphs are
    /// centred in it.
    /// Not called: the HUD's text boxes clear bit 7 (FUN_0028E830, FUN_00274E58, FUN_002927D8, FUN_0027C9F8).
    #[allow(clippy::too_many_arguments, dead_code)]
    pub fn layout_mono(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], cell: Option<f32>, out: &mut Vec<Sprite>) {
        self.layout_with(text, x, y, scale, color, Some(cell.unwrap_or(self.cell)), out);
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_with(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], mono: Option<f32>, out: &mut Vec<Sprite>) {
        let text = &*crate::prompts::menu(text);
        if !self.outline.is_empty() {
            self.pass(text, x, y, scale, color, mono, &self.outline, out);
        }
        self.pass(text, x, y, scale, color, mono, &self.pages, out);
    }

    /// One pass of FUN_002BC8A0's layout: newline adds the line height; space advances the space width (the cell in
    /// monospace); backspace backs up a quarter of the space width (truncated toward zero); any other
    /// character without a glyph (CR, no-break space, unknown) advances like a space.
    #[allow(clippy::too_many_arguments)]
    fn pass(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], mono: Option<f32>, pages: &[UiTexture], out: &mut Vec<Sprite>) {
        let (mut px, mut py) = (x, y);
        let blank = mono.unwrap_or(self.space);
        for c in text.chars() {
            let glyph = if c == '\n' || c == ' ' || c == BACKSPACE { None } else { self.glyph(c as u32) };
            match (c, glyph) {
                ('\n', _) => {
                    px = x;
                    py += self.line_height * scale;
                }
                // Monospace backspace reads a text-box field not traced yet; the proportional rule is used.
                (BACKSPACE, _) => px -= (((self.space as i32) / 4) as f32) * scale,
                (_, None) => px += blank * scale,
                (_, Some(g)) if g.page == CAPS => {
                    // Once, with the glyphs' own pass. A key keeps its colours: the text's gives the alpha, and black
                    // text (a shadow) a black key.
                    if std::ptr::eq(pages, self.pages.as_slice()) {
                        let shade = if color[..3].iter().all(|v| *v < 0.05) { 0.0 } else { 1.0 };
                        let dst = [px, py + (g.a + self.baseline) * scale, g.w * scale, g.h * scale];
                        out.push(Sprite::new(self.caps, dst, crate::keycaps::atlas().uv(c), [shade, shade, shade, color[3].min(1.0)]));
                    }
                    px += mono.unwrap_or(g.w + g.b + self.spacing) * scale;
                }
                (_, Some(g)) => {
                    let (pw, ph) = self.page_size[g.page];
                    let centre = mono.map_or(0.0, |cell| ((cell - (g.w + g.b)) as i32) as f32 * 0.5);
                    out.push(Sprite {
                        texture: pages[g.page],
                        dst: [px + centre * scale, py + (g.a + self.baseline) * scale, g.w * scale, g.h * scale],
                        uv: [g.x / pw, g.y / ph, (g.x + g.w) / pw, (g.y + g.h) / ph],
                        color,
                        corners: None, mask: None,
                    });
                    px += mono.unwrap_or(g.w + g.b + self.spacing) * scale;
                }
            }
        }
    }
}

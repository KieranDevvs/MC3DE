//! The game's bitmap fonts (`fonts/*.fonttex`, exported by `mc3de strings` to `<data>/strings/fonts`) and text
//! layout as the game draws it (docs/formats/strings.md): a glyph is placed at (x, line y + a + baseline) and the pen
//! advances by w + b + spacing; a space advances the space width; a newline adds the line height.
//! Fonts with a non-zero outline margin (header [6..9]) also load the `_NNs` pages (black, alpha-only); the draw
//! routine FUN_002BC8A0 then makes two passes over the same glyph rectangles and positions, the outline page first.

use anyhow::{Context, Result};
use mc3_render::ui::{Sprite, UiLayer, UiTexture};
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
    glyphs: Vec<Glyph>,
    pages: Vec<UiTexture>,
    outline: Vec<UiTexture>,
    page_size: Vec<(f32, f32)>,
    line_height: f32,
    spacing: f32,
    space: f32,
    baseline: f32,
    #[allow(dead_code)]
    /// Monospace cell: the loader FUN_002BC048 replaces header [3] (+0x34) with the largest w + b of all glyphs.
    cell: f32,
}

const BACKSPACE: char = '\u{8}';

impl Font {
    /// Loads `<dir>/<name>.json` and its pages `<name>_NN.png` (and `_NNs.png` when the font is outlined).
    pub fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, dir: &Path, name: &str) -> Result<Font> {
        let path = dir.join(format!("{name}.json"));
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?)?;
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
        let mut load_page = |file: String| -> Result<(UiTexture, (f32, f32))> {
            let png = dir.join(file);
            let img = image::open(&png).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
            let (w, h) = img.dimensions();
            Ok((ui.add_texture(device, queue, w, h, &img), (w as f32, h as f32)))
        };
        for k in 0..page_count {
            let (tex, size) = load_page(format!("{name}_{k:02}.png"))?;
            pages.push(tex);
            page_size.push(size);
            if outlined {
                outline.push(load_page(format!("{name}_{k:02}s.png"))?.0);
            }
        }
        Ok(Font {
            cell: glyphs.iter().map(|g| g.w + g.b).fold(0.0, f32::max),
            glyphs,
            pages,
            outline,
            page_size,
            line_height: header[0],
            spacing: header[1],
            space: header[2],
            baseline: header[4],
        })
    }

    fn glyph(&self, ch: u32) -> Option<&Glyph> {
        self.glyphs.binary_search_by_key(&ch, |g| g.ch).ok().map(|i| &self.glyphs[i])
    }

    /// Sprites for `text` with its top-left line origin at (x, y), scaled by `scale`, tinted `color`.
    /// Line advance in pixels at scale 1.
    pub fn line_height(&self) -> f32 {
        self.line_height
    }

    pub fn layout(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], out: &mut Vec<Sprite>) {
        self.layout_with(text, x, y, scale, color, None, out);
    }

    /// As [`Self::layout`] in the draw routine's monospace mode (text box flag bit 7): every character takes one
    /// cell (`cell`, or the font's widest w + b when None; a text box may override it at +0x24) and glyphs are
    /// centred in it.
    /// Not called yet: the HUD/front end that uses monospace boxes is not ported (F-92, X-15).
    #[allow(clippy::too_many_arguments, dead_code)]
    pub fn layout_mono(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], cell: Option<f32>, out: &mut Vec<Sprite>) {
        self.layout_with(text, x, y, scale, color, Some(cell.unwrap_or(self.cell)), out);
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_with(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], mono: Option<f32>, out: &mut Vec<Sprite>) {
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

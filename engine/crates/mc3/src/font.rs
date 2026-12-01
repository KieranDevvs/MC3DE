//! The game's bitmap fonts (`fonts/*.fonttex`, exported by `mc3de strings` to `<data>/strings/fonts`) and text
//! layout as the game draws it (docs/formats/strings.md): a glyph is placed at (x, line y + a + baseline) and the pen
//! advances by w + b + spacing; a space advances the space width; a newline adds the line height.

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
    page_size: Vec<(f32, f32)>,
    line_height: f32,
    spacing: f32,
    space: f32,
    baseline: f32,
}

impl Font {
    /// Loads `<dir>/<name>.json` and its pages `<name>_NN.png`.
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
        let mut pages = Vec::new();
        let mut page_size = Vec::new();
        for k in 0..page_count {
            let png = dir.join(format!("{name}_{k:02}.png"));
            let img = image::open(&png).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
            let (w, h) = img.dimensions();
            pages.push(ui.add_texture(device, queue, w, h, &img));
            page_size.push((w as f32, h as f32));
        }
        Ok(Font {
            glyphs,
            pages,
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
    pub fn layout(&self, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4], out: &mut Vec<Sprite>) {
        let (mut px, mut py) = (x, y);
        for c in text.chars() {
            match c {
                '\n' => {
                    px = x;
                    py += self.line_height * scale;
                }
                ' ' => px += self.space * scale,
                _ => {
                    let Some(g) = self.glyph(c as u32) else { continue };
                    let (pw, ph) = self.page_size[g.page];
                    out.push(Sprite {
                        texture: self.pages[g.page],
                        dst: [px, py + (g.a + self.baseline) * scale, g.w * scale, g.h * scale],
                        uv: [g.x / pw, g.y / ph, (g.x + g.w) / pw, (g.y + g.h) / ph],
                        color,
                    });
                    px += (g.w + g.b + self.spacing) * scale;
                }
            }
        }
    }
}

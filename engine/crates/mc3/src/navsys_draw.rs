//! Career map background, city and title (U-04, FUN_00276318).
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use mc3_render::ui::{Sprite, UiLayer, UiSampling, UiTexture};

/// TEX level zero. See MC3DE.Formats/Textures/Texture.cs: linear indices, BGRA palette,
/// low nibble first for P4 and PA4. The navsys textures are not in the PNG HUD export.
pub fn decode(data: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    ensure!(data.len() >= 14, "missing TEX header");
    let word = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
    let (w, h) = (word(0) as usize, word(2) as usize);
    ensure!(w > 0 && h > 0 && word(6) > 0, "empty TEX");
    let packed = match word(4) {
        15 | 16 => true,
        1 | 14 => false,
        format => anyhow::bail!("unsupported TEX format {format}"),
    };
    let end = 14 + if packed { 64 } else { 1024 };
    let pixels = w * h;
    let bytes = if packed { pixels.div_ceil(2) } else { pixels };
    let indices = data.get(end..end + bytes).context("short TEX palette or mip")?;
    let palette = &data[14..end];
    let mut rgba = Vec::with_capacity(pixels * 4);
    for i in 0..pixels {
        let index = if packed { (indices[i / 2] >> (4 * (i % 2))) & 15 } else { indices[i] };
        let p = index as usize * 4;
        rgba.extend_from_slice(&[palette[p + 2], palette[p + 1], palette[p], palette[p + 3]]);
    }
    Ok((w as u32, h as u32, rgba))
}

pub fn load_texture(
    ui: &mut UiLayer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tune_dir: &Path,
    name: &str,
    sampling: UiSampling,
) -> Result<UiTexture> {
    ensure!(
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
        "invalid navsys texture name"
    );
    let path = tune_dir
        .parent()
        .context("missing assets directory")?
        .join("texture")
        .join(format!("{}.tex", name.to_ascii_lowercase()));
    let (w, h, rgba) = decode(&mc3_assets::overlay::read(&path)?).with_context(|| format!("reading {}", path.display()))?;
    Ok(ui.add_texture_sampled(device, queue, w, h, &rgba, sampling))
}

use mc3_assets::tune::Tune;
use std::collections::HashMap;

fn field<const N: usize>(t: &Tune, key: &str, fallback: [f32; N]) -> [f32; N] {
    let Some(values) = t.get(key).filter(|v| v.len() == N) else {
        return fallback;
    };
    std::array::from_fn(|i| values[i].parse().ok().filter(|x: &f32| x.is_finite()).unwrap_or(fallback[i]))
}

fn bounds(t: &Tune) -> [f32; 4] {
    let [x, y] = field(t, "behindFlash.position", [256., 224.]);
    let [w, h] = field(t, "behindFlash.size", [512., 300.]);
    [x - w * 0.5, y - h * 0.5, w, h]
}

fn normalized([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    use crate::hud::{FRAME_H, FRAME_W};
    [x / FRAME_W, y / FRAME_H, w / FRAME_W, h / FRAME_H]
}

// FUN_00289848 installs the per-city viewport and opacity. FUN_00287FE8 uses scale for both dimensions.
fn city_rect(t: &Tune, city: usize) -> Result<([f32; 4], f32)> {
    let name = if city == 0 { "san_diego" } else { crate::fecam::CITIES[city] };
    let val = |key: &str| t.f32(&format!("{name}_{key}"), f32::NAN);
    let (x, y, size, alpha) = (val("posX"), val("posY"), val("scale"), val("opacity"));
    ensure!(
        x.is_finite() && y.is_finite() && size.is_finite() && size > 0. && (0.0..=1.).contains(&alpha),
        "invalid {name} career viewport"
    );
    Ok(([x, y, size, size], alpha))
}

// Cache normalized sprites with their owning UI layer. Resizing only changes the destination transform.
#[derive(Default)]
pub struct Layers {
    panels: HashMap<(&'static str, String), Option<Sprite>>,
    backgrounds: HashMap<&'static str, Option<Sprite>>,
    locks: HashMap<usize, Option<Sprite>>,
    cities: HashMap<(usize, bool), Option<Sprite>>,
    titles: HashMap<&'static str, Vec<Sprite>>,
}

impl Layers {
    pub fn panel(&mut self, ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue,
        tune: &Path, lang: &'static str, key: &str, name: &str, (x,y,w,h): (f32,f32,f32,f32)) -> Option<Sprite> {
        let sprite = self.panels.entry((lang, name.to_owned())).or_insert_with(|| {
            let t = Tune::load(mc3_assets::tune::ui_path(tune, true, lang, "careerhud.ui")).ok()?;
            let [cx,cy] = field(&t, &format!("{key}.position"), [0.;2]);
            let [sw,sh] = field(&t, &format!("{key}.size"), [0.;2]);
            let tex = load_texture(ui, device, queue, tune, name, Default::default()).ok()?;
            Some(Sprite::new(tex, normalized([cx-sw*0.5,cy-sh*0.5,sw,sh]), [0.,1.,1.,0.],
                field(&t, &format!("{key}.color"), [1.;4])))
        }).as_ref()?;
        let [u,v,a,b] = sprite.dst;
        Some(Sprite { dst: [x+u*w,y+v*h,a*w,b*h], ..*sprite })
    }

    pub fn viewport(&self, city: usize, locked: bool) -> Option<[f32; 4]> {
        Some(self.cities.get(&(city, locked))?.as_ref()?.dst)
    }

    pub fn sprites(
        &mut self,
        ui: &mut UiLayer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tune: &Path,
        lang: &'static str,
        city: usize,
        locked: bool,
        (x, y, w, h): (f32, f32, f32, f32),
    ) -> (Vec<Sprite>, Vec<Sprite>) {
        let mut texture = |name: &str, sampling| {
            load_texture(ui, device, queue, tune, name, sampling)
                .map_err(|e| log::warn!("navsys {name}: {e:#}"))
                .ok()
        };
        let bg = self.backgrounds.entry(lang).or_insert_with(|| {
            let t = Tune::load(mc3_assets::tune::ui_path(tune, true, lang, "careerhud.ui")).unwrap_or_default();
            let [u, v] = field(&t, "behindFlash.uvDataMin", [-10.; 2]);
            let [a, b] = field(&t, "behindFlash.uvDataMax", [10.; 2]);
            let tex = texture(
                "navsys_bg",
                UiSampling {
                    repeat_u: true,
                    repeat_v: true,
                    ..Default::default()
                },
            )?;
            Some(Sprite::new(
                tex,
                normalized(bounds(&t)),
                [u, b, a, v],
                field(&t, "behindFlash.color", [1.; 4]),
            ))
        });
        let map = self.cities.entry((city, locked)).or_insert_with(|| {
            let (dst, alpha) = Tune::load(tune.join("hud/dynamic/ps2map_1_player_game-player_0.hudmapglobalcareer"))
                .and_then(|t| city_rect(&t, city))
                .map_err(|e| log::warn!("navsys viewport: {e:#}"))
                .ok()?;
            let tex = texture(&format!("hud_map_{}{}", crate::fecam::CITIES[city], if locked { "_locked" } else { "" }), Default::default())?;
            Some(Sprite::new(tex, normalized(dst), [0., 1., 1., 0.], [1., 1., 1., alpha]))
        });
        let lock = locked.then(|| self.locks.entry(city).or_insert_with(|| {
            let t = Tune::load(tune.join("hud/dynamic/ps2map_1_player_game-player_0.hudmapglobalcareer")).ok()?;
            let [cx, cy] = field(&t, &format!("{}_lockOffset", crate::fecam::CITIES[city]), [256., 224.]);
            let [sw, sh] = field(&t, "lock.size", [115., 145.]);
            let dst = normalized([cx - sw * 0.5, cy - sh * 0.5, sw, sh]);
            Some(Sprite::new(texture("hud_map_locked", Default::default())?, dst, [0., 1., 1., 0.], field(&t, "lock.color", [1.; 4])))
        }).as_ref()).flatten();
        let title = self.titles.entry(lang).or_insert_with(|| {
            crate::navsys_layout::load(tune, lang)
                .unwrap_or_else(|e| {
                    log::warn!("navsys title: {e:#}");
                    Vec::new()
                })
                .into_iter()
                .filter_map(|t| {
                    let tex = texture(&t.image, Default::default())?;
                    let [x, y] = t.position;
                    let [w, h] = t.size;
                    let [u, v] = t.uv_pos;
                    Some(Sprite::new(tex, [x, y, w, h], [u, v + t.uv_size[1], u + t.uv_size[0], v], t.color))
                })
                .collect()
        });
        let transform = |s: &Sprite| {
            let [u, v, a, b] = s.dst;
            Sprite {
                dst: [x + u * w, y + v * h, a * w, b * h],
                ..*s
            }
        };
        (
            bg.iter().chain(map.iter()).chain(lock).map(transform).collect(),
            title.iter().map(transform).collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_is_centered_in_the_hud_viewport() {
        assert_eq!(bounds(&Tune::default()), [0., 74., 512., 300.]);
        let t = Tune::parse("ui {\n behindFlash.position 256 230\n behindFlash.size 512 340\n}");
        assert_eq!(bounds(&t), [0., 60., 512., 340.]);
    }

    #[test]
    fn career_viewports_use_the_ps2_tune() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/hud/dynamic/ps2map_1_player_game-player_0.hudmapglobalcareer");
        if !path.file_on_disk() {
            return;
        }
        let t = Tune::load(path).unwrap();
        for (i, rect) in [
            [115., 101., 387., 387.],
            [141., 85., 311., 311.],
            [103., 84., 400., 400.],
            [131., 64., 368., 368.],
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(city_rect(&t, i).unwrap(), (rect, 0.899975));
        }
    }

    #[test]
    fn tex_indices_and_palette_channels() {
        for format in [1, 14, 15, 16] {
            let mut data = vec![0; 14 + if format >= 15 { 64 } else { 1024 }];
            data[..8].copy_from_slice(&[3, 0, 1, 0, format, 0, 1, 0]);
            data[18..26].copy_from_slice(&[3, 2, 1, 4, 7, 6, 5, 8]);
            if format >= 15 {
                data.extend([0x21, 0xF1]);
            } else {
                data.extend([1, 2, 1]);
            }
            assert_eq!(decode(&data).unwrap(), (3, 1, vec![1, 2, 3, 4, 5, 6, 7, 8, 1, 2, 3, 4]));
            data.pop();
            assert!(decode(&data).is_err());
        }
    }

    #[test]
    fn shipped_background_and_titles() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/texture");
        for (stem, size) in [("navsys_bg", (8, 8)), ("navsys_title01_en", (64, 32))] {
            let Ok(data) = mc3_assets::overlay::read(dir.join(format!("{stem}.tex"))) else {
                continue;
            };
            let (w, h, rgba) = decode(&data).unwrap();
            assert_eq!((w, h), size);
            assert_eq!(rgba.len(), (w * h * 4) as usize);
        }
    }
}

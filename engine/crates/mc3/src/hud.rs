//! The in-race HUD (F-92), drawn with the 2D layer in the game's own frame space and scaled to the window.
//!
//! The PS2 frame is 512x448 (Game_Main → FUN_004B6AB0 sets display mode 2; FUN_004BF418 → 512x448), and HUD
//! coordinates are pixels of that frame, so the engine lays the HUD out at 512x448 and stretches it to the window as
//! the PS2 output is stretched to the display.
//!
//! Placement (HUD base class, docs/formats/hud.md): each element has an anchor in `hud_<players>_player_game-
//! player_<n>.hudhud` (`anchor.<name>..X/Y.{RelativePosBetweenTwoSides, MinDistToSide, MaxDistToCloserSide}`),
//! resolved by FUN_00272D20 inside the viewport's safe area (FUN_00272880: 1/20 of the frame in from each side),
//! plus the element's PosX/PosY (FUN_00279378).
//!
//! Speedometer (hudSpeedometer, draw FUN_002947E8, setup FUN_00294448): dial texture `hud_speed_1/2/3` chosen by the
//! transmission's High design speed (mph, car +0x14 → +4 → +0xC): ≤ 175, ≤ 200, else 250, with k = 1/175, 1/200,
//! 1/250. Needle angle = ZeroSpeedAngle + min(speed_mps · 2.237 · k, 1) · |MaxSpeedAngle − ZeroSpeedAngle|.

use anyhow::{Context, Result};
use mc3_assets::tune::Tune;
use mc3_render::ui::{Sprite, UiLayer, UiTexture};
use std::path::Path;

pub const FRAME_W: f32 = 512.0;
pub const FRAME_H: f32 = 448.0;

/// One axis of a hudHud anchor.
#[derive(Clone, Copy, Debug)]
struct AnchorAxis {
    frac: f32,
    min: f32,
    max: f32,
}

impl AnchorAxis {
    fn load(t: &Tune, name: &str, axis: &str) -> AnchorAxis {
        let k = |f: &str| format!("anchor.{name}..{axis}.{f}");
        AnchorAxis { frac: t.f32(&k("RelativePosBetweenTwoSides"), 0.0), min: t.f32(&k("MinDistToSide"), 0.0), max: t.f32(&k("MaxDistToCloserSide"), 0.0) }
    }

    /// FUN_00272D20: position between `lo` and `hi` (integers, as the game computes).
    fn resolve(&self, lo: i32, hi: i32) -> i32 {
        let span = hi - lo;
        let min = self.min as i32;
        let max = self.max as i32;
        let mut v = ((span as f32 * self.frac) as i32).max(min);
        v = v.min(span - min);
        v = if self.frac < 0.5 { v.min(max) } else { v.max(span - max) };
        lo + v
    }
}

/// Single-player viewport safe area (FUN_00272880 with one player, viewport 0): x 1/20..19/20, y 1/20..19/20.
fn safe_area() -> (i32, i32, i32, i32) {
    let (w, h) = (FRAME_W as i32, FRAME_H as i32);
    (w / 20, w - w / 20, h / 20, h - h / 20)
}

struct Speedometer {
    dials: [UiTexture; 3],
    dial_size: [(f32, f32); 3],
    pos: (f32, f32),
    scaling: f32,
    center: (f32, f32),
    zero_angle: f32,
    max_angle: f32,
    color: [f32; 4],
    seg_speed: [f32; 4],
    seg_needle: [f32; 4],
    rot_center: (f32, f32),
}

pub struct Hud {
    speedometer: Option<Speedometer>,
}

impl Hud {
    /// `tune_dir`: the extracted tune folder; `hud_dir`: the exported HUD textures (`mc3de hud`).
    pub fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path) -> Hud {
        let speedometer = Speedometer::load(ui, device, queue, tune_dir, hud_dir).map_err(|e| log::warn!("speedometer: {e:#}")).ok();
        Hud { speedometer }
    }

    /// Sprites for a `width` x `height` window. `speed`: car +0xB0 (m/s); `trans_high`: the transmission's High
    /// design speed (mph).
    pub fn sprites(&self, width: f32, height: f32, speed: f32, trans_high: f32) -> Vec<Sprite> {
        let mut out = Vec::new();
        let (sx, sy) = (width / FRAME_W, height / FRAME_H);
        if let Some(s) = &self.speedometer {
            s.draw(sx, sy, speed, trans_high, &mut out);
        }
        out
    }
}

impl Speedometer {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path) -> Result<Speedometer> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune("hud_1_player_game-player_0.hudhud")?;
        let inst = tune("speedometer_1_player_game-player_0.hudspeedometer")?;
        let shared = tune("speedometer.huddamageshared")?;
        let views = tune("speedometer_views_1.hudspeedometersharednumviewports")?;
        let (l, r, t, b) = safe_area();
        let ax = AnchorAxis::load(&hud, "speedometer", "X").resolve(l, r);
        let ay = AnchorAxis::load(&hud, "speedometer", "Y").resolve(t, b);
        let mut load = |n: usize| -> Result<(UiTexture, (f32, f32))> {
            let png = hud_dir.join(format!("hud_speed_{n}.png"));
            let img = image::open(&png).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
            let (w, h) = img.dimensions();
            Ok((ui.add_texture(device, queue, w, h, &img), (w as f32, h as f32)))
        };
        let (d1, s1) = load(1)?;
        let (d2, s2) = load(2)?;
        let (d3, s3) = load(3)?;
        let c = shared.get("RegularColor").map(|v| v.iter().map(|x| x.parse().unwrap_or(1.0)).collect::<Vec<f32>>()).unwrap_or_default();
        let td = |k: &str| shared.f32(&format!("TexData.{k}"), 0.0);
        Ok(Speedometer {
            dials: [d1, d2, d3],
            dial_size: [s1, s2, s3],
            pos: (ax as f32 + inst.f32("PosX", 0.0), ay as f32 + inst.f32("PosY", 0.0)),
            scaling: views.f32("Scaling", 1.0),
            center: (shared.f32("Speed_Center_X", 0.0), shared.f32("Speed_Center_Y", 0.0)),
            zero_angle: shared.f32("ZeroSpeedAngle", 0.0),
            max_angle: shared.f32("MaxSpeedAngle", 0.0),
            color: [c.first().copied().unwrap_or(1.0), c.get(1).copied().unwrap_or(1.0), c.get(2).copied().unwrap_or(1.0), c.get(3).copied().unwrap_or(1.0)],
            // The game's misspelt "Witdth" keys.
            seg_speed: [td("Segment_Speed_X"), td("Segment_Speed_Y"), td("Segment_Speed_Witdth"), td("Segment_Speed_Height")],
            seg_needle: [td("Segment_Needle_X"), td("Segment_Needle_Y"), td("Segment_Needle_Witdth"), td("Segment_Needle_Height")],
            rot_center: (td("Needle_Center_Of_Rotation_X"), td("Needle_Center_Of_Rotation_Y")),
        })
    }

    fn draw(&self, sx: f32, sy: f32, speed: f32, trans_high: f32, out: &mut Vec<Sprite>) {
        let (i, k) = if trans_high <= 175.0 { (0, 1.0 / 175.0) } else if trans_high <= 200.0 { (1, 1.0 / 200.0) } else { (2, 1.0 / 250.0) };
        let (tw, th) = self.dial_size[i];
        let s = self.scaling;
        let (px, py) = self.pos;
        let to_screen = |x: f32, y: f32| [x * sx, y * sy];
        // Dial: FUN_0052AFB0 with the texture's V running from the segment's bottom to its top.
        let [x, y, w, h] = self.seg_speed;
        out.push(Sprite {
            texture: self.dials[i],
            dst: [px * sx, py * sy, w * s * sx, h * s * sy],
            uv: [x / tw, (y + h) / th, (x + w) / tw, y / th],
            color: [1.0; 4],
            corners: None,
        });
        // Needle: its segment, relative to the centre of rotation, rotated by the needle angle about the frame z
        // axis, then placed at Pos + Speed_Center (all lengths times Scaling).
        let f = (speed * 2.237 * k).min(1.0);
        let angle = (self.zero_angle + f * (self.max_angle - self.zero_angle).abs()).to_radians();
        let (sn, cs) = angle.sin_cos();
        let [nx, ny, nw, nh] = self.seg_needle;
        let (cx, cy) = self.rot_center;
        let (ox, oy) = (px + self.center.0 * s, py + self.center.1 * s);
        let place = |tx: f32, ty: f32| {
            let (dx, dy) = ((tx - cx) * s, (ty - cy) * s);
            to_screen(ox + dx * cs - dy * sn, oy + dx * sn + dy * cs)
        };
        out.push(Sprite {
            texture: self.dials[i],
            dst: [0.0; 4],
            uv: [nx / tw, (ny + nh) / th, (nx + nw) / tw, ny / th],
            color: self.color,
            corners: Some([place(nx, ny), place(nx + nw, ny), place(nx, ny + nh), place(nx + nw, ny + nh)]),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speedometer_anchor_resolves_like_fun_00272d20() {
        // 1 player: X 0.83 / 0 / 105 over 25..487, Y 1.0 / 150 / 150 over 22..426.
        let (l, r, t, b) = safe_area();
        assert_eq!((l, r, t, b), (25, 487, 22, 426));
        assert_eq!(AnchorAxis { frac: 0.829996, min: 0.0, max: 105.0 }.resolve(l, r), 25 + 383);
        assert_eq!(AnchorAxis { frac: 1.0, min: 150.0, max: 150.0 }.resolve(t, b), 22 + 254);
    }
}

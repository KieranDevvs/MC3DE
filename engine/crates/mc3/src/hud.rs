//! The in-race HUD (F-92), drawn with the 2D layer in the game's own frame space and scaled to the window.
//!
//! The PS2 frame is 512x448 (Game_Main → FUN_004B6AB0 sets display mode 2; FUN_004BF418 → 512x448), and HUD
//! coordinates are pixels of that frame, so the engine lays the HUD out at 512x448 and stretches it to the window as
//! the PS2 output is stretched to the display. See docs/formats/hud.md.
//!
//! Placement: each element has an anchor index given by the HUD manager's setup calls (0x271A00..0x271C14), naming
//! one record of `hud_<players>_player_game-player_<n>.hudhud` (index table 0x615BE8: 0 speedometer, 1 localMap,
//! 2 globalMap, 3 rearviewMirror, 4 leftStatsGrp, 5 rightStatsGrp, 6 chat, 7 notify, 8 origin, 9 careerMap),
//! resolved by FUN_00272D20 inside the safe area (FUN_00272880), plus the element's PosX/PosY (FUN_00279378).
//!
//! Gauges (dial + rotating needle, hudSpeedometer FUN_002947E8 and the tachometer FUN_00298E28): the dial sprite uses
//! the dial segment with V from bottom to top; the needle is its segment around its centre of rotation, rotated by
//! Zero + f·|Max − Zero| degrees and placed at Pos + Center, all lengths times the view Scaling.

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

/// The resolved anchor point of a named hudHud record.
fn anchor(hud: &Tune, name: &str) -> (f32, f32) {
    let (l, r, t, b) = safe_area();
    (AnchorAxis::load(hud, name, "X").resolve(l, r) as f32, AnchorAxis::load(hud, name, "Y").resolve(t, b) as f32)
}

/// A dial with a needle; `dials` are the alternative dial textures (same layout).
struct Gauge {
    dials: Vec<(UiTexture, (f32, f32))>,
    pos: (f32, f32),
    scaling: f32,
    center: (f32, f32),
    zero_angle: f32,
    max_angle: f32,
    color: [f32; 4],
    seg_dial: [f32; 4],
    seg_needle: [f32; 4],
    rot_center: (f32, f32),
}

/// Field names of one gauge class.
struct GaugeKeys {
    inst: &'static str,
    shared: &'static str,
    views: &'static str,
    anchor: &'static str,
    center: &'static str,
    zero: &'static str,
    max: &'static str,
    color: &'static str,
    segment: &'static str,
    textures: &'static [&'static str],
}

const SPEEDOMETER: GaugeKeys = GaugeKeys {
    inst: "speedometer_1_player_game-player_0.hudspeedometer",
    shared: "speedometer.huddamageshared",
    views: "speedometer_views_1.hudspeedometersharednumviewports",
    anchor: "speedometer",
    center: "Speed_Center",
    zero: "ZeroSpeedAngle",
    max: "MaxSpeedAngle",
    color: "RegularColor",
    segment: "Segment_Speed",
    textures: &["hud_speed_1", "hud_speed_2", "hud_speed_3"],
};

/// The tachometer (setup FUN_00298A78, shared object "tachometer" built by FUN_002996E0, anchor 0).
const TACHOMETER: GaugeKeys = GaugeKeys {
    inst: "tachometer_1_player_game-player_0.huddamage",
    shared: "tachometer.huddamageshared",
    views: "tachometer_views_1.huddamagesharednumviewports",
    anchor: "speedometer",
    center: "Tach_Center",
    zero: "ZeroRpmAngle",
    max: "MaxRpmAngle",
    color: "RegularTachColor",
    segment: "Segment_Tach",
    textures: &["hud_tac_1", "hud_tac_2", "hud_tac_3", "hud_tac_4"],
};

impl Gauge {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, keys: &GaugeKeys) -> Result<Gauge> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune("hud_1_player_game-player_0.hudhud")?;
        let inst = tune(keys.inst)?;
        let shared = tune(keys.shared)?;
        let views = tune(keys.views)?;
        let (ax, ay) = anchor(&hud, keys.anchor);
        let mut dials = Vec::new();
        for name in keys.textures {
            let png = hud_dir.join(format!("{name}.png"));
            let img = image::open(&png).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
            let (w, h) = img.dimensions();
            dials.push((ui.add_texture(device, queue, w, h, &img), (w as f32, h as f32)));
        }
        let c: Vec<f32> = shared.get(keys.color).map(|v| v.iter().map(|x| x.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
        let td = |k: &str| shared.f32(&format!("TexData.{k}"), 0.0);
        let seg = |s: &str| [td(&format!("{s}_X")), td(&format!("{s}_Y")), td(&format!("{s}_Witdth")), td(&format!("{s}_Height"))];
        Ok(Gauge {
            dials,
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            scaling: views.f32("Scaling", 1.0),
            center: (shared.f32(&format!("{}_X", keys.center), 0.0), shared.f32(&format!("{}_Y", keys.center), 0.0)),
            zero_angle: shared.f32(keys.zero, 0.0),
            max_angle: shared.f32(keys.max, 0.0),
            color: [c.first().copied().unwrap_or(1.0), c.get(1).copied().unwrap_or(1.0), c.get(2).copied().unwrap_or(1.0), c.get(3).copied().unwrap_or(1.0)],
            // The game's misspelt "Witdth" keys.
            seg_dial: seg(keys.segment),
            seg_needle: seg("Segment_Needle"),
            rot_center: (td("Needle_Center_Of_Rotation_X"), td("Needle_Center_Of_Rotation_Y")),
        })
    }

    /// Draws dial `dial` with the needle at fraction `f` of its sweep.
    fn draw(&self, sx: f32, sy: f32, dial: usize, f: f32, out: &mut Vec<Sprite>) {
        let (texture, (tw, th)) = self.dials[dial.min(self.dials.len() - 1)];
        let s = self.scaling;
        let (px, py) = self.pos;
        let [x, y, w, h] = self.seg_dial;
        out.push(Sprite { texture, dst: [px * sx, py * sy, w * s * sx, h * s * sy], uv: [x / tw, (y + h) / th, (x + w) / tw, y / th], color: [1.0; 4], corners: None });
        let angle = (self.zero_angle + f * (self.max_angle - self.zero_angle).abs()).to_radians();
        let (sn, cs) = angle.sin_cos();
        let [nx, ny, nw, nh] = self.seg_needle;
        let (cx, cy) = self.rot_center;
        let (ox, oy) = (px + self.center.0 * s, py + self.center.1 * s);
        let place = |tx: f32, ty: f32| {
            let (dx, dy) = ((tx - cx) * s, (ty - cy) * s);
            [(ox + dx * cs - dy * sn) * sx, (oy + dx * sn + dy * cs) * sy]
        };
        out.push(Sprite {
            texture,
            dst: [0.0; 4],
            uv: [nx / tw, (ny + nh) / th, (nx + nw) / tw, ny / th],
            color: self.color,
            corners: Some([place(nx, ny), place(nx + nw, ny), place(nx, ny + nh), place(nx + nw, ny + nh)]),
        });
    }
}

/// Car values the HUD shows.
#[derive(Clone, Copy, Debug, Default)]
pub struct HudInput {
    /// car +0xB0 (m/s).
    pub speed: f32,
    /// The transmission's High design speed (mph): picks the speedometer dial.
    pub trans_high: f32,
    /// Engine ω and ωmax (rad/s; engine +0x08 / +0x40).
    pub omega: f32,
    pub omega_max: f32,
}

pub struct Hud {
    speedometer: Option<Gauge>,
    tachometer: Option<Gauge>,
}

impl Hud {
    /// `tune_dir`: the extracted tune folder; `hud_dir`: the exported HUD textures (`mc3de hud`).
    pub fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path) -> Hud {
        let mut load = |k: &GaugeKeys| Gauge::load(ui, device, queue, tune_dir, hud_dir, k).map_err(|e| log::warn!("{}: {e:#}", k.anchor)).ok();
        let tachometer = load(&TACHOMETER);
        let speedometer = load(&SPEEDOMETER);
        Hud { speedometer, tachometer }
    }

    /// Sprites for a `width` x `height` window, in the HUD manager's draw order (tachometer +0x2C after the
    /// speedometer +0x28 in its list).
    pub fn sprites(&self, width: f32, height: f32, car: HudInput) -> Vec<Sprite> {
        let mut out = Vec::new();
        let (sx, sy) = (width / FRAME_W, height / FRAME_H);
        if let Some(g) = &self.speedometer {
            // FUN_00294448: dial by High ≤ 175 / ≤ 200 / else, k = 1/175, 1/200, 1/250; f = min(speed·2.237·k, 1).
            let (i, k) = if car.trans_high <= 175.0 { (0, 1.0 / 175.0) } else if car.trans_high <= 200.0 { (1, 1.0 / 200.0) } else { (2, 1.0 / 250.0) };
            g.draw(sx, sy, i, (car.speed * 2.237 * k).min(1.0), &mut out);
        }
        if let Some(g) = &self.tachometer {
            // FUN_00298A78: dial by max RPM ≤ 7000 → hud_tac_1, ≤ 9000 → _2, ≤ 10000 → _4, else _3 (vehicle class 6
            // forces 12000; GU-20). The needle fraction is ω/ωmax (FUN_002628F8 / FUN_00262830), unclamped.
            let max_rpm = car.omega_max * 9.549296;
            let i = if max_rpm <= 7000.0 { 0 } else if max_rpm <= 9000.0 { 1 } else if max_rpm <= 10000.0 { 3 } else { 2 };
            let f = if car.omega_max > 0.0 { car.omega / car.omega_max } else { 0.0 };
            g.draw(sx, sy, i, f, &mut out);
        }
        out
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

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
use mc3_render::ui::{Mask, Sprite, UiLayer, UiSampling, UiTexture};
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

/// Which HUD: the session's local player count (DAT_00619B10 +0x50) and this player's viewport slot (+0x128 of its
/// 0x2C-byte record). The tunes are `<name>_<players>_player_game-player_<slot>` (FUN_00278FE8; the anchors
/// `hud_<players>_player_game-player_<slot>.hudhud`, 0x2719BC) and `<name>_views_<n>` with n the player count, 3
/// reading the 4-player file (the setups, e.g. FUN_00294448: `movn` 4 when the count is 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub players: u32,
    pub slot: u32,
}

impl Slot {
    #[cfg_attr(not(test), allow(dead_code))]
    pub const SINGLE: Slot = Slot { players: 1, slot: 0 };

    fn hud(&self) -> String {
        format!("hud_{}_player_game-player_{}.hudhud", self.players, self.slot)
    }

    fn inst(&self, name: &str, ext: &str) -> String {
        format!("{name}_{}_player_game-player_{}.{ext}", self.players, self.slot)
    }

    /// The shared tunes' segment: `SinglePlayer` for one player, else `MultiPlayer` (the nitro, slipstream and
    /// mirror constructors: element +0x2C = 1 picks the first block, 0x28AD50 / 0x28C254 / 0x292B20).
    fn block(&self) -> &'static str {
        if self.players == 1 { "SinglePlayer" } else { "MultiPlayer" }
    }

    fn views(&self, name: &str, ext: &str) -> String {
        format!("{name}_views_{}.{ext}", if self.players == 3 { 4 } else { self.players })
    }
}

/// The viewport safe area (left, right, top, bottom) in frame pixels (FUN_00272880): 1/20 of the frame in from the
/// frame's edges, and the frame's middle where the slot borders another player's view. Two players are stacked
/// (slot 0 the top half, 1 the bottom); three or four take quarters (slots 0..3 left to right, top to bottom).
fn safe_area(slot: Slot) -> (i32, i32, i32, i32) {
    let (w, h) = (FRAME_W as i32, FRAME_H as i32);
    let (mw, mh) = (w / 20, h / 20);
    let (n, p) = (slot.players as i32, slot.slot as i32);
    let top = if p == 0 || (p == 1 && n >= 3) { mh } else { h / 2 };
    let bottom = if (p == 0 && n == 1) || (p == 1 && n == 2) || p == 2 || p == 3 { h - mh } else { h / 2 };
    let left = if p == 0 || (p == 1 && n == 2) || p == 2 { mw } else { w / 2 };
    let right = if (p == 0 && (1..=2).contains(&n)) || p == 1 || p == 3 { w - mw } else { w / 2 };
    (left, right, top, bottom)
}

/// The player's viewport in frame units (x, y, w, h): the whole frame for one player, the halves one above the other
/// for two, quarters for three or four (the layouts of camera.md "Split-screen viewports").
fn slot_viewport(slot: Slot) -> (f32, f32, f32, f32) {
    let (w, h) = (FRAME_W, FRAME_H);
    match (slot.players, slot.slot) {
        (0 | 1, _) => (0.0, 0.0, w, h),
        (2, p) => (0.0, p as f32 * h * 0.5, w, h * 0.5),
        (_, p) => ((p & 1) as f32 * w * 0.5, (p >> 1) as f32 * h * 0.5, w * 0.5, h * 0.5),
    }
}

/// The resolved anchor point of a named hudHud record.
fn anchor(hud: &Tune, name: &str, slot: Slot) -> (f32, f32) {
    let (l, r, t, b) = safe_area(slot);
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

/// The damage meter (hudDamageMeter, manager +0x3C, anchor 0; setup FUN_00275210, draw FUN_002753E8): eleven
/// `hud_damage_ring` segments around the dial centre. Segment i (angle FirstPiePieceStartAngle + i·PiePieceAngle)
/// shows with alpha a when i / 11 < f (f = the car's damage fraction, clamped to 1), else alpha 0; a is
/// RegularColor.a below BlinkThreshold, else |(RegularColor.a − 0.2)·sin(clock·f·BlinkRate)| + 0.2. A segment is the
/// quad whose corners are (Segment_X + Segment_Height, Segment_Y), (… , Segment_Y + Segment_Witdth), … with the UVs
/// of the Witdth × Height texel rectangle (FUN_00275768: the texels lie on their side), times the view scale, moved by
/// −Center·scale, turned by the angle (FUN_0023F838: x' = x·cos − y·sin) and placed at the element's position.
struct DamageRing {
    texture: UiTexture,
    size: (f32, f32),
    pos: (f32, f32),
    scale: f32,
    blink_threshold: f32,
    blink_rate: f32,
    start_angle: f32,
    step_angle: f32,
    color: [f32; 4],
    /// Segment_Witdth, Segment_Height, Segment_X, Segment_Y, Center_X, Center_Y (shared +0x30..+0x44).
    seg: [f32; 6],
}

impl DamageRing {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot) -> Result<DamageRing> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("damagemeter", "huddamage"))?;
        let shared = tune("damagemeter.huddamageshared")?;
        // `damagemeter_views_1` does not exist: the views object keeps its constructor scale 1.0 (FUN_00276010).
        let scale = Tune::load(dir.join(slot.views("damagemeter", "huddamagesharednumviewports"))).map(|t| t.f32("Scaling", 1.0)).unwrap_or(1.0);
        let png = hud_dir.join("hud_damage_ring.png");
        let img = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
        let (w, h) = img.dimensions();
        let (ax, ay) = anchor(&hud, "speedometer", slot);
        let c: Vec<f32> = shared.get("RegularColor").map(|v| v.iter().map(|x| x.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
        let td = |k: &str| shared.f32(&format!("DialTexture.{k}"), 0.0);
        Ok(DamageRing {
            texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX_NEAREST),
            size: (w as f32, h as f32),
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            scale,
            blink_threshold: shared.f32("BlinkThreshold", 0.0),
            blink_rate: shared.f32("BlinkRate", 0.0),
            start_angle: shared.f32("FirstPiePieceStartAngle", 0.0),
            step_angle: shared.f32("PiePieceAngle", 0.0),
            color: [c.first().copied().unwrap_or(1.0), c.get(1).copied().unwrap_or(1.0), c.get(2).copied().unwrap_or(1.0), c.get(3).copied().unwrap_or(1.0)],
            seg: [td("Segment_Witdth"), td("Segment_Height"), td("Segment_X"), td("Segment_Y"), td("Center_X"), td("Center_Y")],
        })
    }

    /// `damage`: the damage object's +0x24 / vehDamage MaxDamage; `clock`: the game clock (DAT_0070E524).
    fn draw(&self, sx: f32, sy: f32, damage: f32, clock: f32, out: &mut Vec<Sprite>) {
        let f = damage.min(1.0);
        let a0 = self.color[3];
        let alpha = if f < self.blink_threshold { a0 } else { ((a0 - 0.2) * (clock * f * self.blink_rate).sin()).abs() + 0.2 };
        let [sw, sh, x, y, cx, cy] = self.seg;
        let (tw, th) = self.size;
        let s = self.scale;
        let (u0, u1, v0, v1) = (x / tw, (x + sw) / tw, y / th, (y + sh) / th);
        for i in 0..11 {
            if !((i as f32) / 11.0 < f) {
                continue;
            }
            let (sn, cs) = (self.start_angle + i as f32 * self.step_angle).to_radians().sin_cos();
            let place = |px: f32, py: f32| {
                let (dx, dy) = (px * s - cx * s, py * s - cy * s);
                [(dx * cs - dy * sn + self.pos.0) * sx, (dx * sn + dy * cs + self.pos.1) * sy]
            };
            // FUN_00275768's strip order: (X+H, Y) uv (u1, v1), (X+H, Y+W) (u0, v1), (X, Y) (u1, v0), (X, Y+W) (u0, v0).
            let corners = [place(x + sh, y), place(x + sh, y + sw), place(x, y), place(x, y + sw)];
            out.push(Sprite {
                texture: self.texture,
                dst: [0.0; 4],
                uv: [u1, v1, u0, v0],
                color: [self.color[0], self.color[1], self.color[2], alpha],
                corners: Some(corners),
                mask: None,
            });
        }
    }
}

/// The nitro bar (hudNitro, manager +0x44, anchor 0; setup FUN_0028AE88, draw FUN_0028B018): one `hud_turbo_nitrobars`
/// sprite whose height shows f = min(charges, 5) plus the burn left while firing (nitro +0x12 / +0x1C), drawn when the
/// nitro has ever held a charge (+0x0E > 0) and car +0x14C bit 3 is clear. With the `SinglePlayer` block of
/// `nitro.hudnitroshared` (W, H, X, Y, BarOffsetFromBottom O, BarActualHeightInPixels B) and the view scale s (no
/// `nitro_views_1` file: the constructor's 1.0, FUN_0028B5E8): screen x Pos.x .. Pos.x + W, y Pos.y + (O − f·B)·s ..
/// Pos.y + O·s; texels u X .. X + W, v Y + O + f·B (top) .. Y + O (bottom). Its colour is the HUD colour the manager
/// hands every element (FUN_00271E30 → vt+0x3C): RGB as given, alpha halved twice on the way to the sprite.
struct NitroBar {
    texture: UiTexture,
    size: (f32, f32),
    pos: (f32, f32),
    scale: f32,
    /// W, H, X, Y, O, B.
    seg: [f32; 6],
}

impl NitroBar {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot) -> Result<NitroBar> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("nitro", "hudnitro"))?;
        let shared = tune("nitro.hudnitroshared")?;
        let scale = Tune::load(dir.join(slot.views("nitro", "hudnitrosharednumviewports"))).map(|t| t.f32("Scaling", 1.0)).unwrap_or(1.0);
        let png = hud_dir.join("hud_turbo_nitrobars.png");
        let img = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
        let (w, h) = img.dimensions();
        let (ax, ay) = anchor(&hud, "speedometer", slot);
        let k = |n: &str| shared.f32(&format!("{}.{n}", slot.block()), 0.0);
        Ok(NitroBar {
            texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX),
            size: (w as f32, h as f32),
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            scale,
            seg: [k("Segment_Width"), k("Segment_Height"), k("Segment_NitrBar_X"), k("Segment_NitroBar_Y"), k("BarOffsetFromBottom"), k("BarActualHeightInPixels")],
        })
    }

    fn draw(&self, sx: f32, sy: f32, nitro: &NitroHud, hud_color: [f32; 4], out: &mut Vec<Sprite>) {
        if nitro.max_held <= 0 {
            return;
        }
        let f = nitro.charges.min(5) as f32 + nitro.burn.unwrap_or(0.0);
        let [w, _h, x, y, o, b] = self.seg;
        let (tw, th) = self.size;
        let (px, py) = (self.pos.0.trunc(), self.pos.1.trunc());
        let s = self.scale;
        let (y0, y1) = ((py + (o - f * b) * s).trunc(), (py + o * s).trunc());
        // Alpha: byte (a·255 + 1) >> 1 (FUN_00271E30), / 255 (vt+0x3C), then the sprite's (a·255 + 1) >> 1 of 0x80.
        let a1 = (((hud_color[3] * 255.0) as i32 & 0xFF) + 1) >> 1;
        let a3 = (a1 + 1) >> 1;
        out.push(Sprite {
            texture: self.texture,
            dst: [px * sx, y0 * sy, w * sx, (y1 - y0) * sy],
            uv: [x / tw, (y + o + f * b) / th, (x + w) / tw, (y + o) / th],
            color: [hud_color[0], hud_color[1], hud_color[2], a3 as f32 / 128.0],
            corners: None,
            mask: None,
        });
    }
}

/// The flag element (hudFlag, manager +0x64, anchor 4 `leftStatsGrp`; constructor FUN_002794A0, setup FUN_002795C8,
/// draw FUN_00279738): one `hud_turbo_nitrobars` sprite, the shared tune `flag.hudflagshared`'s `FlagTexData`
/// (W, H, X, Y; `DetonatorTexData` only without a race), at Pos (anchor + PosX / PosY) sized W·ScreenScale ×
/// H·ScreenScale, texels X .. X + W, v Y + H (top) .. Y. Its fade +0x5C moves by the race state's step towards 1 while
/// the player's holder +0x31 is set (carrying the flag, or it in tag) and towards 0 otherwise; the sprite shows
/// while the fade is above 0 in the element colour (the HUD colour; with a team session (DAT_00619B10 +0x24) the
/// shared tune's RedColor (+0x30) when the player's vehicle is race +0x132C's carrier, flag 1, BlueColor (+0x40) when
/// +0x1330's, flag 2) with its alpha × the fade, normal blend.
struct FlagHud {
    texture: UiTexture,
    size: (f32, f32),
    pos: (f32, f32),
    scale: f32,
    /// W, H, X, Y.
    seg: [f32; 4],
    fade: std::cell::Cell<f32>,
    red: [f32; 4],
    blue: [f32; 4],
}

/// FUN_00279738's fade step: + `step` up to 1 while carrying, else − `step` down to 0 (from above 0 only).
pub fn flag_fade(fade: f32, carrying: bool, step: f32) -> f32 {
    if carrying {
        let f = fade + step;
        if 1.0 < f { 1.0 } else { f }
    } else if fade <= 0.0 {
        fade
    } else {
        let f = fade - step;
        if f < 0.0 { 0.0 } else { f }
    }
}

/// The powerup element's state (hudPowerup, FUN_0028BCD8): the held icon's fade +0x3C, the active one's +0x40 and the
/// types each last showed (+0x44 / +0x48).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerupFades {
    held: f32,
    active: f32,
    last_held: u32,
    last_active: u32,
}

impl PowerupFades {
    /// One frame: `held` the holder's type +0x3C, `active` its shot's or else its effect's (16 none). An icon fades in by
    /// `step` up to 1 and, when its type goes, out as the last one. Returns (type, alpha, slide) for the held icon and
    /// for the active one: slide is how far it still stands from its own place to the held icon's, which it leaves as
    /// that one fades out (a fired powerup only, the same type).
    pub fn step(&mut self, held: u32, active: u32, step: f32) -> [Option<(u32, f32, f32)>; 2] {
        // The type to show, whether it fades out.
        let fade = |f: &mut f32, last: u32, kind: u32| {
            if kind != NO_POWERUP {
                *f = (*f + step).min(1.0);
                (kind, false)
            } else if 0.0 < *f {
                *f -= step;
                if 0.0 < *f {
                    return (last, true);
                }
                *f = 0.0;
                (kind, false)
            } else {
                (kind, false)
            }
        };
        let (h, leaving) = fade(&mut self.held, self.last_held, held);
        let (a, _) = fade(&mut self.active, self.last_active, active);
        let mut out = [None; 2];
        if h != NO_POWERUP {
            self.last_held = h;
            out[0] = Some((h, self.held, 0.0));
        }
        if a != NO_POWERUP {
            self.last_active = a;
            out[1] = Some((a, self.active, if leaving && h == a { self.held } else { 0.0 }));
        }
        out
    }
}

/// No powerup (holder +0x3C, FUN_002DB480 / FUN_002DB4A0).
const NO_POWERUP: u32 = 16;

/// The powerup element (hudPowerup, manager +0x60, anchor 1 `localMap`; constructor FUN_0028BB48, setup FUN_0028BC80, draw
/// FUN_0028BCD8): the held type's icon `hud_pu_<icon>` at Pos in the shared tune's `RegularColor`, and the shot's or
/// effect's at ActivePos in `InvertedColor`, ScreenSize square (the whole texture, V reversed; FUN_00555350, normal
/// blend), each fading by the race state's step.
struct PowerupHud {
    /// The 15 types' icons (DAT_00715CD0), `None` when missing.
    textures: Vec<Option<UiTexture>>,
    pos: (f32, f32),
    active_pos: (f32, f32),
    size: f32,
    regular: [f32; 4],
    inverted: [f32; 4],
    fades: std::cell::Cell<PowerupFades>,
}

impl PowerupHud {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot) -> Result<PowerupHud> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("powerup", "hudpowerup"))?;
        let shared = tune("powerup.hudpowerupshared")?;
        let (ax, ay) = anchor(&hud, "localMap", slot);
        let color = |n: &str| {
            let c: Vec<f32> = shared.get(n).map(|x| x.iter().map(|y| y.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
            std::array::from_fn(|i| c.get(i).copied().unwrap_or(1.0))
        };
        let textures = crate::pickups::ICONS
            .iter()
            .map(|i| {
                let img = crate::data::open_image(mc3_assets::overlay::resolve(&hud_dir.join(format!("hud_pu_{}.png", i.to_ascii_lowercase())))).ok()?.to_rgba8();
                Some(ui.add_texture_sampled(device, queue, img.width(), img.height(), &img, UiSampling::TEX))
            })
            .collect();
        let at = |x: &str, y: &str| ((ax + inst.f32(x, 0.0)).trunc(), (ay + inst.f32(y, 0.0)).trunc());
        Ok(PowerupHud {
            textures,
            pos: at("PosX", "PosY"),
            active_pos: at("ActivePosX", "ActivePosY"),
            size: inst.f32("ScreenSize", 32.0),
            regular: color("RegularColor"),
            inverted: color("InvertedColor"),
            fades: Default::default(),
        })
    }

    fn draw(&self, sx: f32, sy: f32, held: u32, active: u32, step: f32, out: &mut Vec<Sprite>) {
        let mut fades = self.fades.get();
        let icons = fades.step(held, active, step);
        self.fades.set(fades);
        for (icon, (at, color)) in icons.into_iter().zip([(self.pos, self.regular), (self.active_pos, self.inverted)]) {
            let Some((kind, fade, slide)) = icon else { continue };
            let Some(&Some(texture)) = self.textures.get(kind as usize) else { continue };
            // 0x28BEB8..0x28BF14: the active place + (the held one's − it) × the held fade, truncated.
            let x = (at.0 + (self.pos.0 - at.0) * slide).trunc();
            let y = (at.1 + (self.pos.1 - at.1) * slide).trunc();
            let a = ((((color[3] * fade * 255.0) as i32) & 0xFF) + 1) >> 1;
            out.push(Sprite {
                texture,
                dst: [x * sx, y * sy, self.size * sx, self.size * sy],
                uv: [0.0, 1.0, 1.0, 0.0],
                color: [color[0], color[1], color[2], a as f32 / 128.0],
                corners: None,
                mask: None,
            });
        }
    }
}

impl FlagHud {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot) -> Result<FlagHud> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("flag", "hudflag"))?;
        let shared = tune("flag.hudflagshared")?;
        let png = hud_dir.join("hud_turbo_nitrobars.png");
        let img = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
        let (w, h) = img.dimensions();
        let (ax, ay) = anchor(&hud, "leftStatsGrp", slot);
        let k = |n: &str| shared.f32(&format!("FlagTexData.{n}"), 0.0);
        let color = |n: &str| {
            let c: Vec<f32> = shared.get(n).map(|x| x.iter().map(|y| y.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
            std::array::from_fn(|i| c.get(i).copied().unwrap_or(1.0))
        };
        Ok(FlagHud {
            texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX),
            size: (w as f32, h as f32),
            pos: ((ax + inst.f32("PosX", 0.0)).trunc(), (ay + inst.f32("PosY", 0.0)).trunc()),
            scale: inst.f32("ScreenScale", 1.0),
            seg: [k("Segment_Width"), k("Segment_Height"), k("Segment_X"), k("Segment_Y")],
            fade: std::cell::Cell::new(0.0),
            red: color("RedColor"),
            blue: color("BlueColor"),
        })
    }

    fn draw(&self, sx: f32, sy: f32, carrying: bool, team: u8, step: f32, hud_color: [f32; 4], out: &mut Vec<Sprite>) {
        let fade = flag_fade(self.fade.get(), carrying, step);
        self.fade.set(fade);
        if fade <= 0.0 {
            return;
        }
        let [w, h, x, y] = self.seg;
        let (tw, th) = self.size;
        let (px, py) = self.pos;
        let (x1, y1) = (px + (self.scale * w).trunc(), py + (self.scale * h).trunc());
        // Alpha: the element's (a·255 + 1) >> 1 (FUN_00271E30) / 255 (vt+0x3C), or a team colour's own, × the fade,
        // then (a·255 + 1) >> 1.
        let (rgb, a1) = match team {
            1 => (self.red, self.red[3] * 255.0),
            2 => (self.blue, self.blue[3] * 255.0),
            _ => (hud_color, ((((hud_color[3] * 255.0) as i32 & 0xFF) + 1) >> 1) as f32),
        };
        let a = ((((a1 * fade) as i32) & 0xFF) + 1) >> 1;
        out.push(Sprite {
            texture: self.texture,
            dst: [px * sx, py * sy, (x1 - px) * sx, (y1 - py) * sy],
            uv: [x / tw, (y + h) / th, (x + w) / tw, y / th],
            color: [rgb[0], rgb[1], rgb[2], a as f32 / 128.0],
            corners: None,
            mask: None,
        });
    }
}

/// The special-ability bar (hudZoneMeter, manager +0x30, anchor 1; setup FUN_00299DE0, draw FUN_0029A6E0): three
/// `hud_turbo_nitrobars` sprites from the `slipstreamturbo` shared tune's `ZoneBarTexData` (W, H, background /
/// turbo / canister texel origins, BarOffsetFromBottom O (+0x20), BarActualHeightInPixels B (+0x24)) at Pos and the
/// view scale s (no `zonebar_views_1`: 1.0): the background in colour 0x26FFFFFF; the fill, ⌊B · min(shown, 1)⌋ pixels
/// up from O + B; the canisters, (min(charges, 5) + the value while active) · H / 5 pixels when the tune's
/// `MaxAvailableCharges` > 0. Fill and canisters take the element colour (the HUD colour) or, while active,
/// `ZoneBarColorActive` with alpha A·(cos(clock·FlashRate) + 1)·0.35 + 0.3. Drawn with one local player and an
/// ability index 0..2.
struct ZoneBar {
    texture: UiTexture,
    size: (f32, f32),
    pos: (f32, f32),
    scale: f32,
    active_color: [f32; 4],
    flash_rate: f32,
    /// W, H, BgX, BgY, TurboX, TurboY, CanX, CanY, O, B.
    tex: [f32; 10],
}

impl ZoneBar {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot) -> Result<ZoneBar> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("zonebar", "hudzonemeter"))?;
        // FUN_0029AC80 loads the shared object by the name `slipstreamturbo` (0x646931).
        let shared = tune("slipstreamturbo.hudzonemetershared")?;
        let scale = Tune::load(dir.join(slot.views("zonebar", "hudzonemetersharednumviewports"))).map(|t| t.f32("Scaling", 1.0)).unwrap_or(1.0);
        let png = hud_dir.join("hud_turbo_nitrobars.png");
        let img = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
        let (w, h) = img.dimensions();
        let (ax, ay) = anchor(&hud, "localMap", slot);
        let c: Vec<f32> = shared.get("ZoneBarColorActive").map(|v| v.iter().map(|x| x.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
        let k = |n: &str| shared.f32(&format!("ZoneBarTexData.{n}"), 0.0);
        Ok(ZoneBar {
            texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX),
            size: (w as f32, h as f32),
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            scale,
            active_color: [c.first().copied().unwrap_or(1.0), c.get(1).copied().unwrap_or(1.0), c.get(2).copied().unwrap_or(1.0), c.get(3).copied().unwrap_or(1.0)],
            flash_rate: shared.f32("FlashRate", 6.0),
            tex: [
                k("Segment_Witdth"), k("Segment_Height"), k("Segment_Background_X"), k("Segment_Background_Y"), k("Segment_TurboBar_X"),
                k("Segment_TurboBar_Y"), k("Segment_Canister_X"), k("Segment_Canister_Y"), k("BarOffsetFromBottom"), k("BarActualHeightInPixels"),
            ],
        })
    }

    fn draw(&self, sx: f32, sy: f32, a: &AbilityHud, hud_color: [f32; 4], clock: f32, out: &mut Vec<Sprite>) {
        if !(0..3).contains(&a.index) {
            return;
        }
        let [w, h, bx, by, tx, ty, cx, cy, o, b] = self.tex;
        let (tw, th) = self.size;
        let (px, py) = (self.pos.0.trunc(), self.pos.1.trunc());
        let s = self.scale;
        let half = |v: f32| (((v * 255.0) as i32 & 0xFF) + 1 >> 1) as f32;
        // The element colour: alpha stored halved (FUN_00271E30 → vt+0x3C), halved again by the sprite.
        let mut color = [hud_color[0], hud_color[1], hud_color[2], ((half(hud_color[3]) as i32 + 1) >> 1) as f32 / 128.0];
        if a.state == 3 {
            let c = self.active_color;
            let alpha = c[3] * ((clock * self.flash_rate).cos() + 1.0) * 0.35 + 0.3;
            color = [c[0], c[1], c[2], half(alpha) / 128.0];
        }
        let mut quad = |y0: f32, y1: f32, u0: f32, v0: f32, u1: f32, v1: f32, c: [f32; 4]| {
            out.push(Sprite {
                texture: self.texture,
                dst: [px * sx, y0.trunc() * sy, (w * s).trunc() * sx, (y1.trunc() - y0.trunc()) * sy],
                uv: [u0 / tw, v0 / th, u1 / tw, v1 / th],
                color: c,
                corners: None,
                mask: None,
            });
        };
        // The background (colour 0x26FFFFFF: rgb 0xFF, alpha 0x26 on the 0x80 scale).
        quad(py, py + h * s, bx + w, by + h, bx, by, [255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 38.0 / 128.0]);
        let fill = (b * a.shown.clamp(0.0, 1.0)) as i32 as f32;
        quad(py + (o + b - fill) * s, py + (o + b) * s, tx + w, o + ty + fill, tx, o + ty, color);
        if 0 < a.max_charges {
            let mut n = a.charges.min(5) as f32;
            if a.state == 3 {
                n += a.value;
            }
            let f = n * (h / 5.0);
            quad(py + (o + b - f) * s, py + (o + b) * s, cx + w, o + cy + f, cx, o + cy, color);
        }
    }
}

/// The ability component the bar reads (player +0xEC: +0x08 charges, +0x0C shown, +0x10 value, +0x2C state, +0x30
/// index; the tune's `MaxAvailableCharges` at +0xF0).
#[derive(Clone, Copy, Debug)]
pub struct AbilityHud {
    pub index: i32,
    pub state: u8,
    pub shown: f32,
    pub value: f32,
    pub charges: i32,
    pub max_charges: i32,
}

impl Default for AbilityHud {
    fn default() -> Self {
        AbilityHud { index: -1, state: 0, shown: 0.0, value: 0.0, charges: 0, max_charges: 0 }
    }
}

/// The slipstream turbo bar (hudSSTurbo, manager +0x40, anchor 0; vtable 0x626328: setup FUN_0028C3B0, update
/// FUN_0028C6C8, draw FUN_0028CA18): the `hud_turbo_nitrobars` sprites of the `slipstreamturbo.hudssturboshared`
/// `SinglePlayer` block (registration FUN_0028CF00 / FUN_0028D008: W, H, background X / Y, bar X / Y, +0x18
/// BarOffsetFromBottom O, +0x1C BarActualHeightInPixels B) at Pos and the view scale s (no `slipstreamturbo_views_1`:
/// 1.0 from FUN_0028D1E0): the background in 0x26FFFFFF over x Pos.x .. + W, y Pos.y .. + H·s; the bar, ⌊B·value⌋ =
/// f pixels, over y Pos.y + (O + B − f)·s .. Pos.y + (O + B)·s, texels u X .. X + W, v O + Y + f .. O + Y. Its colour
/// is the element colour (the HUD colour) blended towards `HighlightTurboColor` (`HighlightBurnoutColor` while the
/// burnout car +0x150 is non-zero) by t = 0 below `LowerHighlightThreshold`, 1 when `UpperHighlightThreshold` −
/// Lower ≤ 0, else min(1, (value − Lower) / (Upper − Lower)), its alpha × the blink +0x6C.
struct TurboBar {
    texture: UiTexture,
    size: (f32, f32),
    pos: (f32, f32),
    scale: f32,
    thresholds: (f32, f32),
    turbo_color: [f32; 4],
    burnout_color: [f32; 4],
    /// W, H, BgX, BgY, BarX, BarY, O, B.
    seg: [f32; 8],
}

impl TurboBar {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot) -> Result<TurboBar> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("slipstreamturbo", "hudssturbo"))?;
        let shared = tune("slipstreamturbo.hudssturboshared")?;
        let scale = Tune::load(dir.join(slot.views("slipstreamturbo", "hudssturbosharednumviewports"))).map(|t| t.f32("Scaling", 1.0)).unwrap_or(1.0);
        let png = hud_dir.join("hud_turbo_nitrobars.png");
        let img = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
        let (w, h) = img.dimensions();
        let (ax, ay) = anchor(&hud, "speedometer", slot);
        let color = |n: &str| {
            let c: Vec<f32> = shared.get(n).map(|v| v.iter().map(|x| x.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
            [c.first().copied().unwrap_or(1.0), c.get(1).copied().unwrap_or(1.0), c.get(2).copied().unwrap_or(1.0), c.get(3).copied().unwrap_or(1.0)]
        };
        let k = |n: &str| shared.f32(&format!("{}.{n}", slot.block()), 0.0);
        Ok(TurboBar {
            texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX),
            size: (w as f32, h as f32),
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            scale,
            thresholds: (shared.f32("LowerHighlightThreshold", 0.0), shared.f32("UpperHighlightThreshold", 0.0)),
            turbo_color: color("HighlightTurboColor"),
            burnout_color: color("HighlightBurnoutColor"),
            seg: [
                k("Segment_Witdth"), k("Segment_Height"), k("Segment_Background_X"), k("Segment_Background_Y"), k("Segment_TurboBar_X"),
                k("Segment_TurboBar_Y"), k("BarOffsetFromBottom"), k("BarActualHeightInPixels"),
            ],
        })
    }

    /// `clock`: DAT_0070E524 for the blink.
    fn draw(&self, sx: f32, sy: f32, t: &TurboHud, hud_color: [f32; 4], clock: f32, out: &mut Vec<Sprite>) {
        let [w, h, bx, by, tx, ty, o, b] = self.seg;
        let (tw, th) = self.size;
        let (px, py) = (self.pos.0.trunc(), self.pos.1.trunc());
        let s = self.scale;
        let (lo, hi) = self.thresholds;
        let k = if t.value < lo { 0.0 } else if hi - lo <= 0.0 { 1.0 } else { ((t.value - lo) / (hi - lo)).min(1.0) };
        let half = |v: f32| (((v * 255.0) as i32 & 0xFF) + 1 >> 1) as f32;
        // The element colour (vt+0x3C: the HUD colour, its alpha byte already halved by FUN_00271E30).
        let elem = [hud_color[0], hud_color[1], hud_color[2], half(hud_color[3]) / 255.0];
        let hl = if t.burnout { self.burnout_color } else { self.turbo_color };
        let mix = |i: usize| elem[i] * (1.0 - k) + hl[i] * k;
        // FUN_0028C6C8: while the turbo can fire (and the map overlay, manager +0x20, is not shown: never here) the
        // alpha blinks, min(1, (cos(clock·15) + 1)·0.35 + 0.3); otherwise 1.
        let blink = if t.ready { (((clock * 15.0).cos() + 1.0) * 0.35 + 0.3).min(1.0) } else { 1.0 };
        let color = [mix(0), mix(1), mix(2), half(mix(3) * blink) / 128.0];
        let mut quad = |y0: f32, y1: f32, u0: f32, v0: f32, u1: f32, v1: f32, c: [f32; 4]| {
            out.push(Sprite {
                texture: self.texture,
                dst: [px * sx, y0.trunc() * sy, w * sx, (y1.trunc() - y0.trunc()) * sy],
                uv: [u0 / tw, v0 / th, u1 / tw, v1 / th],
                color: c,
                corners: None,
                mask: None,
            });
        };
        // FUN_0028CA18: only V is reversed on the right-hand meter.
        quad(py, py + h * s, bx, by + h, bx + w, by, [255.0 / 128.0, 255.0 / 128.0, 255.0 / 128.0, 38.0 / 128.0]);
        let fill = (b * t.value) as i32 as f32;
        quad(py + (o + b - fill) * s, py + (o + b) * s, tx, o + ty + fill, tx + w, o + ty, color);
    }
}

/// What the slipstream bar reads (FUN_0028C6C8): the value +0x68 (the slipstream charge car +0x184 → +0x24; with the
/// burnout car +0x150 non-zero, or no slipstream turbo, +0x150 when the burnout state car +0x14E > 0 else 0), whether
/// the burnout colour applies, and whether the turbo can fire (the blink).
#[derive(Clone, Copy, Debug, Default)]
pub struct TurboHud {
    pub value: f32,
    pub burnout: bool,
    pub ready: bool,
}

/// The nitro state the bar reads (car +0x180).
#[derive(Clone, Copy, Debug, Default)]
pub struct NitroHud {
    /// +0x0E, +0x12.
    pub max_held: i32,
    pub charges: i32,
    /// +0x1C while firing.
    pub burn: Option<f32>,
}

/// Field names of one gauge class.
struct GaugeKeys {
    /// The instance and views tunes' name and extension (`Slot::inst` / `Slot::views`).
    inst: (&'static str, &'static str),
    shared: &'static str,
    views: (&'static str, &'static str),
    anchor: &'static str,
    center: &'static str,
    zero: &'static str,
    max: &'static str,
    color: &'static str,
    segment: &'static str,
    textures: &'static [&'static str],
}

const SPEEDOMETER: GaugeKeys = GaugeKeys {
    inst: ("speedometer", "hudspeedometer"),
    shared: "speedometer.huddamageshared",
    views: ("speedometer", "hudspeedometersharednumviewports"),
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
    inst: ("tachometer", "huddamage"),
    shared: "tachometer.huddamageshared",
    views: ("tachometer", "huddamagesharednumviewports"),
    anchor: "speedometer",
    center: "Tach_Center",
    zero: "ZeroRpmAngle",
    max: "MaxRpmAngle",
    color: "RegularTachColor",
    segment: "Segment_Tach",
    textures: &["hud_tac_1", "hud_tac_2", "hud_tac_3", "hud_tac_4"],
};

impl Gauge {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot, keys: &GaugeKeys, hud_color: [f32; 4]) -> Result<Gauge> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst(keys.inst.0, keys.inst.1))?;
        let shared = tune(keys.shared)?;
        let views = tune(&slot.views(keys.views.0, keys.views.1))?;
        let (ax, ay) = anchor(&hud, keys.anchor, slot);
        let mut dials = Vec::new();
        for name in keys.textures {
            let png = hud_dir.join(format!("{name}.png"));
            let mut img = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
            tint_green(&mut img, hud_color);
            let (w, h) = img.dimensions();
            dials.push((ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX_NEAREST), (w as f32, h as f32)));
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
        out.push(Sprite { texture, dst: [px * sx, py * sy, w * s * sx, h * s * sy], uv: [x / tw, (y + h) / th, (x + w) / tw, y / th], color: [1.0; 4], corners: None, mask: None });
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
            corners: Some([place(nx, ny), place(nx + nw, ny), place(nx, ny + nh), place(nx + nw, ny + nh)]), mask: None,
        });
    }
}

/// The Paint Shop's HUD colour preview (FUN_00323B20, garage +0x8C4): a speedometer and a clock of their own, set up
/// without a player (FUN_00323DA8: slot −1), shown while the Hud menu (0x77) is entered (FUN_003388D8) and drawn
/// under the movies (FUN_003388F8) in the previewed colour (FUN_00323C18).
pub struct ColorPreview {
    dial: image::RgbaImage,
    gauge: Gauge,
    bold: crate::font::Font,
    color: Option<[f32; 4]>,
}

/// The clock's value without a race (0x274620).
const PREVIEW_CLOCK: f32 = 754.569;

impl ColorPreview {
    pub fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, fonts_dir: &Path) -> Result<ColorPreview> {
        let mut gauge = Gauge::load(ui, device, queue, tune_dir, hud_dir, Slot::SINGLE, &GaugeKeys { textures: &[], ..SPEEDOMETER }, [1.0; 4])?;
        (gauge.pos, gauge.scaling) = ((350.0, 240.0), 1.199);
        // FUN_00294448 without a car: `hud_speed_3`, and the needle rests at 0.
        let png = hud_dir.join("hud_speed_3.png");
        let dial = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
        let (w, h) = dial.dimensions();
        gauge.dials.push((ui.add_dynamic_texture_sampled(device, w, h, UiSampling::TEX_NEAREST), (w as f32, h as f32)));
        Ok(ColorPreview { dial, gauge, bold: crate::font::Font::load(ui, device, queue, fonts_dir, "spaceout-bold")?, color: None })
    }

    /// The sprites over `rect`, the 512 x 448 frame's place in the window.
    pub fn sprites(&mut self, ui: &UiLayer, queue: &wgpu::Queue, color: [f32; 4], rect: (f32, f32, f32, f32)) -> Vec<Sprite> {
        if self.color.replace(color) != Some(color) {
            let mut img = self.dial.clone();
            tint_green(&mut img, color);
            ui.update_texture(queue, self.gauge.dials[0].0, &img);
        }
        let (sx, sy) = (rect.2 / FRAME_W, rect.3 / FRAME_H);
        let mut out = Vec::new();
        self.gauge.draw(sx, sy, 0, 0.0, &mut out);
        RaceText::text(&self.bold, &race_time_text(PREVIEW_CLOCK, 1e-8), (135.0, 340.0), CLOCK_MAIN_SCALE, text_color(element_color(color)), CLOCK_BOX, sx, sy, &mut out);
        for s in &mut out {
            s.dst[0] += rect.0;
            s.dst[1] += rect.1;
            for p in s.corners.iter_mut().flatten() {
                p[0] += rect.0;
                p[1] += rect.1;
            }
        }
        out
    }
}

/// FUN_002790E8 on a texture's palette (here on its texels, which hold the palette's colours): every colour whose
/// green is at least 17 above its red and its blue becomes the HUD colour (FUN_00271E30) × green / 255. Its alpha is
/// the HUD colour's × green / 255, halved a second time, so full green is half as opaque as the colour.
pub fn tint_green(rgba: &mut [u8], hud_color: [f32; 4]) {
    let c = hud_color.map(|v| (v * 255.0) as i32 & 0xFF);
    let a = (c[3] + 1) >> 1;
    for t in rgba.chunks_exact_mut(4) {
        let [r, g, b] = [t[0] as i32, t[1] as i32, t[2] as i32];
        if g - r < 17 || g - b < 17 {
            continue;
        }
        let of = |v: i32| (v as f32 * (1.0 / 255.0) * (g as f32 / 255.0) * 255.0) as i32 & 0xFF;
        // GS alpha 0x80 is the exported 255.
        let alpha = ((of(a) + 1) >> 1).min(a);
        t.copy_from_slice(&[of(c[0]) as u8, of(c[1]) as u8, of(c[2]) as u8, (alpha * 255 / 128).min(255) as u8]);
    }
}

/// The gear indicator (hudGear: constructor FUN_00279CE8 at manager +0x34, anchor 0; setup FUN_00279E78, draw
/// FUN_0027A030). Texture `hud_tac_1`; the light sprite at Pos (LightTex × Scaling, rounded), the gear digit at
/// anchor + NumberPos (NumberTex × NumberScaling) from a 4-column grid of cells.
struct Gear {
    texture: UiTexture,
    size: (f32, f32),
    pos: (f32, f32),
    number_pos: (f32, f32),
    scaling: f32,
    number_scaling: f32,
    light: [f32; 4],
    number: [f32; 4],
}

impl Gear {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot, hud_color: [f32; 4]) -> Result<Gear> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("gear", "hudgear"))?;
        let shared = tune("gear.hudgearshared")?;
        let views = tune(&slot.views("gear", "hudgearsharednumviewports"))?;
        let (ax, ay) = anchor(&hud, "speedometer", slot);
        let png = hud_dir.join("hud_tac_1.png");
        let mut img = crate::data::open_image(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
        tint_green(&mut img, hud_color);
        let (w, h) = img.dimensions();
        let seg = |s: &str| ["X", "Y", "Width", "Height"].map(|k| shared.f32(&format!("{s}.Segment_{k}"), 0.0));
        Ok(Gear {
            texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX_NEAREST),
            size: (w as f32, h as f32),
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            number_pos: (ax + inst.f32("NumberPosX", 0.0), ay + inst.f32("NumberPosY", 0.0)),
            scaling: views.f32("Scaling", 1.0),
            number_scaling: views.f32("NumberScaling", 1.0),
            light: seg("LightTex"),
            number: seg("NumberTex"),
        })
    }

    /// `gear`: transmission +0x14 (0 reverse, 1 neutral, 2.. first..). The cell offsets are FUN_0027A030's switch:
    /// gears 0-3 → columns 0-3 of the first row, 4-7 → the next row up, 8 → column 3 two rows up; others → cell 0.
    fn draw(&self, sx: f32, sy: f32, gear: i32, out: &mut Vec<Sprite>) {
        let (tw, th) = self.size;
        let [lx, ly, lw, lh] = self.light;
        let (px, py) = self.pos;
        let (w, h) = ((lw * self.scaling + 0.5).trunc(), (lh * self.scaling + 0.5).trunc());
        out.push(Sprite { texture: self.texture, dst: [px * sx, py * sy, w * sx, h * sy], uv: [lx / tw, (ly + lh) / th, (lx + lw) / tw, ly / th], color: [1.0; 4], corners: None, mask: None });
        let [nx, ny, nw, nh] = self.number;
        let (col, row) = match gear {
            0..=3 => (gear as f32, 0.0),
            4..=7 => ((gear - 4) as f32, -1.0),
            8 => (3.0, -2.0),
            _ => (0.0, 0.0),
        };
        let (ox, oy) = (col * nw, row * nh);
        let (qx, qy) = self.number_pos;
        let (w, h) = ((nw * self.number_scaling).trunc(), (nh * self.number_scaling).trunc());
        out.push(Sprite {
            texture: self.texture,
            dst: [qx * sx, qy * sy, w * sx, h * sy],
            uv: [(nx + ox) / tw, (ny + nh + oy) / th, (nx + nw + ox) / tw, (ny + oy) / th],
            color: [1.0; 4],
            corners: None, mask: None,
        });
    }
}

/// City map rectangles (x min, x max, z min, z max) from FUN_002580B0 by the game's city index
/// (0 sd, 1 atlanta, 2 detroit; city table at 0x4B7618). Tokyo (3) reads its rectangle from the city manager
/// (+0x238..+0x24C), not traced (GU-21).
pub fn city_rect(city: &str, bounds: Option<[f32; 6]>) -> Option<[f32; 4]> {
    match city {
        "sd" => Some([-1160.0, 1680.0, -1240.0, 1800.0]),
        "atlanta" => Some([-1360.0, 1080.0, -1360.0, 1160.0]),
        "detroit" => Some([-1800.0, 1480.0, -1400.0, 1720.0]),
        // FUN_002580B0 index 3: the city root's +0x238 min / +0x244 max (x, z).
        _ => bounds.map(|b| [b[0], b[3], b[2], b[5]]),
    }
}

/// The local map (hudMapLocal, vtable 0x625FB0: draw FUN_00286368, view vt+0x78 FUN_002868C8, mask/border
/// FUN_00286D78, map quad FUN_0027D3F8; constructor FUN_00285FD0 at manager +0x18, anchor 1 "localMap").
struct LocalMap {
    pos: (f32, f32),
    size: f32,
    pivot: (f32, f32),
    zoom_auto: (f32, f32),
    thresholds: (f32, f32),
    smoothing: f32,
    background: [f32; 3],
    border_color: [f32; 4],
    border_warning: [[f32; 4]; 2],
    border_blink: f32,
    border_teams: [[f32; 4]; 2],
    border_scale: f32,
    /// `BorderRadius` (+0x34): the edge FUN_00286B48 clamps icons onto.
    border_radius: f32,
    seg: (f32, f32),
    border_xy: (f32, f32),
    damage: UiTexture,
    damage_size: (f32, f32),
    mask: UiTexture,
    white: UiTexture,
    maps: Vec<(String, UiTexture)>,
    zoom: std::cell::Cell<f32>,
    /// PlayerTriangleZoom (map.hudmaplocalshared +0x28, vt+0x88) and, from map.hudmapsharedalltypes,
    /// RacerIconBkgZoomMultiplier (+0x1C), PlayerColor (+0x20) and RacerOutlineColor (+0x90).
    player_zoom: f32,
    outline_mult: f32,
    player_color: [f32; 4],
    outline_color: [f32; 4],
    /// TriangleZoom (map.hudmaplocalshared +0x24, vt+0x84) and OpponentColor (map.hudmapsharedalltypes +0x40): the
    /// racers' icons (FUN_0027F208 → FUN_0027F708(…, 0, 1, 0)).
    triangle_zoom: f32,
    opponent_color: [f32; 4],
    /// `TeamRedIconColor` +0x70 / `TeamBlueIconColor` +0x80 (map.hudmapsharedalltypes).
    team_colors: [[f32; 4]; 2],
    /// CopColor2 (map.hudmapsharedalltypes +0x60): a pursuing cop's triangle (FUN_0027F208 → FUN_00283148).
    cop_color: [f32; 4],
    /// The checkpoint icons (FUN_0027FED0 → FUN_00283048): CircleZoom (map.hudmaplocalshared, vt+0x8C), and from
    /// map.hudmapsharedalltypes CheckpointIconBkgZoomMultiplier (+0x10), ActiveCheckpointBlinkSpeedModifier (+0x14),
    /// the colours Active / Inactive / Last / LastLap / SecondNext (+0x380..+0x3C0), RegularHeightBkgColor (+0x3D0),
    /// DifferentHeightBkgColor (+0x3E0) and CheckpointTexDef (+0x3F8..+0x3FB, bytes) in the 256 × 256 hud_map_damage.
    circle_zoom: f32,
    cp_bkg_mult: f32,
    cp_blink: f32,
    cp_colors: [[f32; 4]; 5],
    event_colors: [[[f32; 4]; 2]; 18],
    cp_bkg: [[f32; 4]; 2],
    cp_uv: [f32; 4],
    /// Capture the flag's flag icons (FUN_00282828): FlagZoom (map.hudmaplocalshared +0x30, vt+0x90), and from
    /// map.hudmapsharedalltypes FlagBlinkSpeedModifier (+0x18), FlagColor (+0xA0) and FlagTexDef (+0x3F4..+0x3F7).
    flag_zoom: f32,
    flag_blink: f32,
    flag_color: [f32; 4],
    flag_uv: [f32; 4],
}

/// The career map's textures (FUN_0027D100: map +0x9C `icon_garage`, +0xA0 `icon_trophy`, +0xA8 `icon_star`, +0xA4
/// `icon_warehouse`, +0xAC `icon_diamond`) and scales from map.hudmapsharedalltypes (plain, `…Max`): CruisingHookScale
/// +0xC0, FillerScale +0xF0, GarageIconScale +0x140, MoverIconScale +0x170, TournIconScale +0x1A0, SideQuestZoom +0x250.
struct NavIcons {
    textures: [UiTexture; 5],
    scales: [(f32, f32); 6],
}

impl NavIcons {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path) -> anyhow::Result<NavIcons> {
        let mut textures = Vec::new();
        for name in ["icon_garage", "icon_trophy", "icon_star", "icon_warehouse", "icon_diamond"] {
            textures.push(crate::navsys_draw::load_texture(ui, device, queue, tune_dir, name, Default::default())?);
        }
        let all = Tune::load(tune_dir.join("hud/dynamic/map.hudmapsharedalltypes"))?;
        let pair = |a: &str, b: &str| (all.f32(a, 0.0), all.f32(b, 0.0));
        Ok(NavIcons {
            textures: textures.try_into().map_err(|_| anyhow::anyhow!("icons"))?,
            scales: [
                pair("CruisingHookScale", "CruisingHookScaleMax"), pair("FillerScale", "FillerScaleMax"),
                pair("GarageIconScale", "GarageIconScaleMax"), pair("MoverIconScale", "MoverIconScaleMax"),
                pair("TournIconScale", "TournIconScaleMax"), pair("SideQuestZoom", "SideQuestZoomMax"),
            ],
        })
    }
}

/// Capture the flag / trial / bomb tag on the local map (FUN_00282A10, race types 10 / 11 / 15): the bases (race
/// +0x134C; with two, +0x1358 / +0x1364) and the flags on the ground (+0x1304.., while +0x12D0.. is set), as (x, z).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CtfMap {
    /// (x, z, slot): slot 0 the one base / flag, 1 and 2 with two.
    pub bases: Vec<(f32, f32, usize)>,
    pub flags: Vec<(f32, f32, usize)>,
}

/// FUN_00282A10's base colour: LastCheckpointColor (+0x3A0) with its alpha × (|sin(t · FlagBlinkSpeedModifier)| ·
/// 0.4 + 0.6), t the game clock (DAT_0070E524).
pub fn ctf_base_color(last: [f32; 4], blink: f32, t: f32) -> [f32; 4] {
    let k = (t * blink).sin().abs() * 0.4 + 0.6;
    [last[0], last[1], last[2], last[3] * k]
}

/// FUN_00282828's flag colour: FlagColor (+0xA0; TeamRed / TeamBlue for flags 1 / 2) toward ActiveCheckointColor
/// (+0x380) by s = |sin(t · FlagBlinkSpeedModifier)|, all four channels.
pub fn ctf_flag_color(flag: [f32; 4], active: [f32; 4], blink: f32, t: f32) -> [f32; 4] {
    let s = (t * blink).sin().abs();
    std::array::from_fn(|i| active[i] * s + flag[i] * (1.0 - s))
}

/// `%i:%02i:%02i` as the timer and clock format seconds (FUN_0028E380 / FUN_002745E8): minutes, seconds,
/// hundredths, each truncated; `zero_below` and less show 0:00:00, 100 minutes or more 99:59:99.
pub fn race_time_text(t: f32, zero_below: f32) -> String {
    let (mut m, mut s, mut h) = ((t / 60.0) as i32, (t as i32) % 60, ((t * 100.0) as i32) % 100);
    if t < zero_below {
        (m, s, h) = (0, 0, 0);
    } else if 99 < m {
        (m, s, h) = (99, 59, 99);
    }
    format!("{m}:{s:02}:{h:02}")
}

/// The race values the timer, clock, rank display and lap counter show (race +0x690 timed flag, the player's racer
/// record).
#[derive(Clone, Debug, Default)]
pub struct RaceTimes {
    pub race_type: usize,
    /// Race +0x690: the race counts down (local or global timed types).
    pub timed: bool,
    /// Racer +8: the time left.
    pub time_left: f32,
    /// Racer +4: how many time bonuses the pass handler has given (it sets +4 = 1 at 0x3F4004).
    pub bonuses: u32,
    /// The race state's step (+0x10) this frame, which the timer's flash clock adds.
    pub step: f32,
    /// The race clock (race state +0xC) and the racer's finish time (+0xC) once finished (+0 set).
    pub clock: f32,
    pub finished: Option<f32>,
    /// Racer +0x10 (FUN_003DBD20) and the racer count (DAT_0070E584 +0x28).
    pub place: i32,
    pub racers: i32,
    /// Race +0x664 laps; racer +0x14 laps remaining, +0x18 lap start, +0x20 last lap time.
    pub laps: i32,
    pub laps_left: i32,
    pub lap_start: f32,
    pub last_lap: f32,
    /// The drop counter's values (FUN_002783D0, types 10, 11, 13, 15, 18, 20): its label (`Points` for tag and
    /// frenzy, `Painted` for paint, else `Drops`; FUN_00278258), the racer's score (+0x40) and race vt+0x104 (frenzy:
    /// the target +0x13E4).
    pub points: Option<(String, i32, i32)>,
    /// Paint's second value (FUN_002783D0, type 20): the other team's score (+0x5C4 + 0x30·team) as `%d/%d` and its
    /// colour (team 1 0x4C4CB2 red, team 2 0xBF5935 blue, as R | G << 8 | B << 16, with the element's alpha).
    pub points_other: Option<(i32, [f32; 3])>,
    /// Autocross (type 21): the target, the personal best and the split delta.
    pub autocross: Option<AutocrossTimes>,
    /// Tag (type 13): the clock's value race +0x12DC − the clock while no racer is it (else −clock), and whether the
    /// clock is visible (vt+0x40: hidden by the set-up FUN_003CE390, shown by FUN_003CE908 while the clock is in
    /// 0..=60 with no it).
    pub tag_clock: Option<f32>,
    /// The string-table texts of `TARGET TIME`, `PERSONAL BEST` and `LAP TIMES` (the ids stand in when missing).
    pub labels: [String; 3],
}

/// The autocross values the clock and the lap counter read: race +0x12E0 (the target), +0x12E4 (the personal best)
/// and the racer's +0x60 (the last split's delta).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AutocrossTimes {
    pub target: f32,
    pub personal_best: f32,
    pub delta: f32,
}

/// The HUD colour as an element holds it (+0x40): the manager's FUN_00271E30 passes alpha as (a·255 + 1) >> 1 and
/// vt+0x3C stores bytes / 255.
fn element_color(hud_color: [f32; 4]) -> [f32; 4] {
    [hud_color[0], hud_color[1], hud_color[2], ((((hud_color[3] * 255.0) as i32 & 0xFF) + 1) >> 1) as f32 / 255.0]
}

/// A text colour as the box holds it (+0x88 → box +0x38): bytes, alpha (a·255 + 1) >> 1 of 0x80.
fn text_color(c: [f32; 4]) -> [f32; 4] {
    [c[0], c[1], c[2], ((((c[3] * 255.0) as i32 & 0xFF) + 1) >> 1) as f32 / 128.0]
}

fn lerp4(a: [f32; 4], b: [f32; 4], f: f32) -> [f32; 4] {
    [a[0] * (1.0 - f) + b[0] * f, a[1] * (1.0 - f) + b[1] * f, a[2] * (1.0 - f) + b[2] * f, a[3] * (1.0 - f) + b[3] * f]
}

/// The race texts: the timer (mcHudTimer, manager +0x48, vtable 0x6263F0: setup FUN_0028E1B8, draw FUN_0028E380),
/// clock (mcHudClock, +0x4C, vtable 0x6257E0: setup FUN_00274480, draw FUN_002745E8), rank display (hudRankDisplay,
/// +0x54, vtable 0x6264D0: setup FUN_00291B78, draw FUN_00291D78), all anchor 4 `leftStatsGrp`, and the lap counter
/// (hudLapCounter, +0x58, anchor 5 `rightStatsGrp`, vtable 0x625D48: setup FUN_0027B5A8, update FUN_0027C7A8, draw
/// FUN_0027B860). Fonts `spaceout-bold` and `fe_font_01_pal` (FUN_002BB830). Each draws through its text box (+0x50).
struct RaceText {
    bold: crate::font::Font,
    digits: crate::font::Font,
    timer_pos: (f32, f32),
    clock_pos: (f32, f32),
    rank_pos: (f32, f32),
    lap_pos: (f32, f32),
    /// The drop counter (hudDropCounter, manager +0x5C, anchor 4 `leftStatsGrp`, vtable 0x625A58: setup FUN_00278258,
    /// draw FUN_002783D0): `drop_counter_<n>_player_game-player_<i>.huddropcounter` PosX / PosY.
    drop_pos: (f32, f32),
    /// The lap counter's second position +0xA8 / +0xAC (anchor + SecondXPos / SecondYPos, FUN_0027CA88).
    lap_second: (f32, f32),
    /// `timer.mchudtimershared` (FUN_0028E988): Lower / UpperHighlightThreshold (+0x30 / +0x34), ExtraTimeFadeOutStart
    /// / Done (+0x38 / +0x3C), RunningOutOfTimeColor (+0x10), ExtraTimeColor (+0x20).
    lower: f32,
    upper: f32,
    fade_start: f32,
    fade_done: f32,
    out_of_time: [f32; 4],
    extra_time: [f32; 4],
    /// `rankdisplay.hudrankdisplayshared` / `lapcounter.hudlapcountershared` (FUN_002928F0): OtherColor (+0x10),
    /// OffsetX / OffsetY (+0x20 / +0x24), PulseRate (+0x28).
    rank_other: [f32; 4],
    rank_offset: (f32, f32),
    rank_pulse_rate: f32,
    lap_other: [f32; 4],
    lap_offset: (f32, f32),
    lap_pulse_rate: f32,
    /// Timer +0x94 / +0x98: the extra-time flash and its clock; the bonuses seen.
    flash: std::cell::Cell<Option<f32>>,
    seen_bonuses: std::cell::Cell<u32>,
    /// The rank pulse: DAT_006BE4F0 (the last place, DAT_006BE4F4 = seen) and its phase DAT_00615C34 (−1 = off).
    rank_last: std::cell::Cell<Option<i32>>,
    rank_phase: std::cell::Cell<f32>,
    /// The lap counter's last lap +0xA4 and pulse +0xE4.
    lap_last: std::cell::Cell<i32>,
    lap_phase: std::cell::Cell<f32>,
    /// `lap_counter_views_<players>` (loaded by the setup FUN_0027B5A8; `_1` exists): DescScale +0x10, MainScale +0x14.
    lap_desc_scale: f32,
    lap_main_scale: f32,
    /// `clock.mchudclockshared` RegularColor (DAT_006257C4 +0x10): the autocross clock's labels.
    clock_regular: [f32; 4],
    /// The lap counter's autocross state (FUN_0027C7A8): the lap-time history +0xC0..+0xD0, the last lap shown +0xA4
    /// (set from lap 2 on; the setup's 1 before), the flash value +0xDC and its timer +0xE0.
    autox_history: std::cell::Cell<[f32; 5]>,
    autox_last: std::cell::Cell<i32>,
    autox_flash: std::cell::Cell<(f32, f32)>,
}

/// The views objects (`<name>_views_<players>`) have no single-player file, so one player keeps the constructor
/// values: the timer's (FUN_0028EA78) scale 1.0; the clock's (FUN_00274FA8) DescScale 0.45, MainScale 1.0; the rank
/// display's (FUN_002929A0) DescScale 0.5, MainScale 1.0. The lap counter's constructor (FUN_0027CCD8) has 0.5 / 1.0
/// too, but `lap_counter_views_1` exists (0.455 / 1.005) and its setup loads it (`RaceText::lap_desc_scale`).
const TIMER_SCALE: f32 = 1.0;
const CLOCK_DESC_SCALE: f32 = 0.45;
const CLOCK_MAIN_SCALE: f32 = 1.0;
const RANK_DESC_SCALE: f32 = 0.5;
const RANK_MAIN_SCALE: f32 = 1.0;
const LAP_DESC_SCALE: f32 = 0.5;
const LAP_MAIN_SCALE: f32 = 1.0;
/// The drop counter's views object is the clock's class (0x625830: constructor FUN_00274FA8, reader FUN_00274FF8 for
/// both `.mchudclocksharednumviewports` and `.huddropcountersharednumviewports`): DescScale 0.45, MainScale 1.0.
const DROP_DESC_SCALE: f32 = 0.45;
const DROP_MAIN_SCALE: f32 = 1.0;
/// FUN_002783D0: paint's other-team colours (team 1, team 2) as R, G, B bytes.
pub const PAINT_RED: [f32; 3] = [178.0, 76.0, 76.0];
pub const PAINT_BLUE: [f32; 3] = [53.0, 89.0, 191.0];
/// FUN_00278DA0: the box width +0x68 = 200, flag 4 (right) (+0x60 = 300 is not the width: the rank's FUN_002927D8 puts
/// its 140 at +0x68 too).
const DROP_BOX: crate::font::Align = crate::font::Align::Right(200.0);

/// The text boxes: FUN_0028E830 (timer: width 140, flag 4 right), FUN_00274E58 then the draw's flags (clock: width
/// 250, flag 1 centre), FUN_002927D8 (rank: 140, right), FUN_0027C9F8 (lap counter: 200, right).
const TIMER_BOX: crate::font::Align = crate::font::Align::Right(140.0);
const CLOCK_BOX: crate::font::Align = crate::font::Align::Centre(250.0);
const RANK_BOX: crate::font::Align = crate::font::Align::Right(140.0);
const LAP_BOX: crate::font::Align = crate::font::Align::Right(200.0);

/// The drop counter's value (FUN_002783D0): `%d/%d` (0x643400) with the limit, or without one `%d/%s` (0x643411)
/// with the single character 0x221E.
fn points_text(score: i32, of: i32) -> String {
    if of == 0 { format!("{score}/\u{221E}") } else { format!("{score}/{of}") }
}

impl RaceText {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, fonts_dir: &Path, slot: Slot) -> Result<RaceText> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let (ax, ay) = anchor(&hud, "leftStatsGrp", slot);
        let (bx, by) = anchor(&hud, "rightStatsGrp", slot);
        let pos = |t: &Tune, (x, y): (f32, f32)| (x + t.f32("PosX", 0.0), y + t.f32("PosY", 0.0));
        let timer = tune(&slot.inst("timer", "mchudtimer"))?;
        let clock = tune(&slot.inst("timer", "mchudclock"))?;
        let rank = tune(&slot.inst("rank_display", "hudrankdisplay"))?;
        let lap = tune(&slot.inst("lap_counter", "hudlapcounter"))?;
        let drop = tune(&slot.inst("drop_counter", "huddropcounter"))?;
        let shared = tune("timer.mchudtimershared")?;
        let rank_shared = tune("rankdisplay.hudrankdisplayshared")?;
        let lap_shared = tune("lapcounter.hudlapcountershared")?;
        let lap_views = Tune::load(dir.join(slot.views("lap_counter", "hudlapcountersharednumviewports"))).ok();
        let clock_shared = Tune::load(dir.join("clock.mchudclockshared")).ok();
        let c4 = |t: &Tune, k: &str| {
            let v: Vec<f32> = t.get(k).map(|x| x.iter().map(|y| y.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
            [v.first().copied().unwrap_or(1.0), v.get(1).copied().unwrap_or(1.0), v.get(2).copied().unwrap_or(1.0), v.get(3).copied().unwrap_or(1.0)]
        };
        Ok(RaceText {
            bold: crate::font::Font::load(ui, device, queue, fonts_dir, "spaceout-bold")?,
            digits: crate::font::Font::load(ui, device, queue, fonts_dir, "fe_font_01_pal")?,
            timer_pos: pos(&timer, (ax, ay)),
            clock_pos: pos(&clock, (ax, ay)),
            rank_pos: pos(&rank, (ax, ay)),
            lap_pos: pos(&lap, (bx, by)),
            drop_pos: pos(&drop, (ax, ay)),
            lap_second: (bx + lap.f32("SecondXPos", 0.0), by + lap.f32("SecondYPos", 0.0)),
            lower: shared.f32("LowerHighlightThreshold", 0.0),
            upper: shared.f32("UpperHighlightThreshold", 0.0),
            fade_start: shared.f32("ExtraTimeFadeOutStart", 0.0),
            fade_done: shared.f32("ExtraTimeFadeOutDone", 0.0),
            out_of_time: c4(&shared, "RunningOutOfTimeColor"),
            extra_time: c4(&shared, "ExtraTimeColor"),
            rank_other: c4(&rank_shared, "OtherColor"),
            rank_offset: (rank_shared.f32("OffsetX", 0.0), rank_shared.f32("OffsetY", 0.0)),
            rank_pulse_rate: rank_shared.f32("PulseRate", 0.0),
            lap_other: c4(&lap_shared, "OtherColor"),
            lap_offset: (lap_shared.f32("OffsetX", 0.0), lap_shared.f32("OffsetY", 0.0)),
            lap_pulse_rate: lap_shared.f32("PulseRate", 0.0),
            flash: std::cell::Cell::new(None),
            seen_bonuses: std::cell::Cell::new(0),
            rank_last: std::cell::Cell::new(None),
            rank_phase: std::cell::Cell::new(-1.0),
            lap_last: std::cell::Cell::new(-1),
            lap_phase: std::cell::Cell::new(0.0),
            lap_desc_scale: lap_views.as_ref().map_or(LAP_DESC_SCALE, |t| t.f32("DescScale", LAP_DESC_SCALE)),
            lap_main_scale: lap_views.as_ref().map_or(LAP_MAIN_SCALE, |t| t.f32("MainScale", LAP_MAIN_SCALE)),
            clock_regular: clock_shared.as_ref().map_or([1.0; 4], |t| c4(t, "RegularColor")),
            autox_history: std::cell::Cell::new([0.0; 5]),
            autox_last: std::cell::Cell::new(1),
            autox_flash: std::cell::Cell::new((0.0, 0.0)),
        })
    }

    /// One FUN_002BC8A0 call through the element's box at frame position (x, y) (whole pixels), scaled to the
    /// target; returns the box measure (FUN_002BD9F0: width, height).
    #[allow(clippy::too_many_arguments)]
    fn text(font: &crate::font::Font, text: &str, (x, y): (f32, f32), scale: f32, color: [f32; 4], align: crate::font::Align, sx: f32, sy: f32, out: &mut Vec<Sprite>) -> (f32, f32) {
        Self::text_pen(font, text, (x, y), 0.0, scale, color, align, sx, sy, out)
    }

    /// As `text` with the box's pen y (+8, in the font's units, so placed at `scale` · pen below the position).
    #[allow(clippy::too_many_arguments)]
    fn text_pen(font: &crate::font::Font, text: &str, (x, y): (f32, f32), pen: f32, scale: f32, color: [f32; 4], align: crate::font::Align, sx: f32, sy: f32, out: &mut Vec<Sprite>) -> (f32, f32) {
        let start = out.len();
        let m = font.layout_box(text, x.trunc(), y.trunc() + scale * pen, scale, color, align, Some(&mut *out));
        for s in &mut out[start..] {
            s.dst = [s.dst[0] * sx, s.dst[1] * sy, s.dst[2] * sx, s.dst[3] * sy];
        }
        m
    }

    fn draw(&self, sx: f32, sy: f32, r: &RaceTimes, hud_color: [f32; 4], dt: f32, out: &mut Vec<Sprite>) {
        let elem = element_color(hud_color);
        self.draw_timer_or_clock(sx, sy, r, elem, r.step, out);
        self.draw_rank(sx, sy, r, elem, out);
        self.draw_laps(sx, sy, r, elem, dt, out);
        self.draw_points(sx, sy, r, elem, out);
    }

    /// FUN_002783D0 (one machine): the label (+0x98, `spaceout-bold`, DescScale) then the score as `%d/%d` with race
    /// vt+0x104 (MainScale), through the box (FUN_00278DA0), in the element colour. The box shares one pen (+4 / +8,
    /// zeroed before the label): its flags (0xF02 from FUN_002BB7C8, then FUN_00278DA0's & 0xFFFFFF7C | 4 = 0xF04)
    /// keep 0x100, so after each text FUN_002BC8A0 moves the pen to x 0, y (int)(y + 0.499) + the font's line height
    /// (+0x28): the label on line 0, the score on line 1, the other team's on line 2, each line in its text's scale
    /// (glyph y = scale · (pen + a + baseline)), right-aligned to the box width 200 (the pen's x cancels).
    /// Frenzy's, tag's, capture the flag's and paint's (the player's team, then the other team in its colour). A
    /// limit of 0 (vt+0x104 = 0) takes `%d/%s` (0x643411) with the character 0x221E, the infinity sign. Tag's network
    /// leader (FUN_004B7218) is not drawn (M-04).
    fn draw_points(&self, sx: f32, sy: f32, r: &RaceTimes, elem: [f32; 4], out: &mut Vec<Sprite>) {
        let Some((label, score, of)) = &r.points else { return };
        let color = text_color(elem);
        Self::text(&self.bold, label, self.drop_pos, DROP_DESC_SCALE, color, DROP_BOX, sx, sy, out);
        // The box's scales (+0x80 / +0x84) become MainScale for the value only outside paint (20) and tag (13).
        let scale = if r.race_type == 20 || r.race_type == 13 { DROP_DESC_SCALE } else { DROP_MAIN_SCALE };
        let lh = self.bold.line_height();
        Self::text_pen(&self.bold, &points_text(*score, *of), self.drop_pos, lh, scale, color, DROP_BOX, sx, sy, out);
        if let Some((other, rgb)) = r.points_other {
            let c = text_color([rgb[0] / 255.0, rgb[1] / 255.0, rgb[2] / 255.0, elem[3]]);
            Self::text_pen(&self.bold, &points_text(other, *of), self.drop_pos, (lh + 0.499).trunc() + lh, scale, c, DROP_BOX, sx, sy, out);
        }
    }

    fn draw_timer_or_clock(&self, sx: f32, sy: f32, r: &RaceTimes, elem: [f32; 4], dt: f32, out: &mut Vec<Sprite>) {
        if r.timed {
            // FUN_0028E380: f = 0 at or below the lower threshold, else min((t − lower) / (upper − lower), 1):
            // RunningOutOfTimeColor → the element colour.
            let t = r.time_left;
            let f = if t <= self.lower { 0.0 } else { ((t - self.lower) / (self.upper - self.lower)).min(1.0) };
            let mut color = lerp4(self.out_of_time, elem, f);
            // Racer +4 restarts the flash; while its clock (+0x98, += the frame step) is below ExtraTimeFadeOutDone
            // the colour comes from ExtraTimeColor, fading back from ExtraTimeFadeOutStart.
            if self.seen_bonuses.replace(r.bonuses) != r.bonuses && r.bonuses != 0 {
                self.flash.set(Some(0.0));
            }
            if let Some(c) = self.flash.get() {
                let c = c + dt;
                if self.fade_done <= c {
                    self.flash.set(None);
                } else {
                    self.flash.set(Some(c));
                    let g = if c <= self.fade_start { 0.0 } else { ((c - self.fade_start) / (self.fade_done - self.fade_start)).min(1.0) };
                    color = lerp4(self.extra_time, color, g);
                }
            }
            Self::text(&self.bold, &race_time_text(t, 0.01), self.timer_pos, TIMER_SCALE, text_color(color), TIMER_BOX, sx, sy, out);
            return;
        }
        // FUN_002745E8, autocross (type 21): `TARGET TIME` (RegularColor, DescScale) at the position; with one local
        // player and a personal best above 0, the target (`%i:%02i:%02i`, the element colour, MainScale), then
        // `PERSONAL BEST` and the personal best, else the target alone; each line below the last (its measured height).
        // Both fonts are `spaceout-bold` (FUN_00274480).
        if r.race_type == 21 {
            let Some(a) = r.autocross else { return };
            let (x, mut y) = self.clock_pos;
            let label = text_color(self.clock_regular);
            let value = text_color(elem);
            y += Self::text(&self.bold, &r.labels[0], (x, y), CLOCK_DESC_SCALE, label, CLOCK_BOX, sx, sy, out).1;
            let mut t = a.target;
            if 0.0 < a.personal_best {
                y += Self::text(&self.bold, &race_time_text(a.target, 1e-8), (x, y), CLOCK_MAIN_SCALE, value, CLOCK_BOX, sx, sy, out).1;
                y += Self::text(&self.bold, &r.labels[1], (x, y), CLOCK_DESC_SCALE, label, CLOCK_BOX, sx, sy, out).1;
                t = a.personal_best;
            }
            Self::text(&self.bold, &race_time_text(t, 1e-8), (x, y), CLOCK_MAIN_SCALE, value, CLOCK_BOX, sx, sy, out);
            return;
        }
        // FUN_002745E8: not in timed races nor types 0..3; type 13 (tag): race +0x12DC − the clock while no racer is
        // it, else −clock, nothing at or below 0. Otherwise the race clock, or the finish time once finished.
        if r.race_type <= 3 {
            return;
        }
        if r.race_type == 13 {
            if let Some(t) = r.tag_clock.filter(|&t| 0.0 < t) {
                Self::text(&self.bold, &race_time_text(t, 1e-8), self.clock_pos, CLOCK_MAIN_SCALE, text_color(elem), CLOCK_BOX, sx, sy, out);
            }
            return;
        }
        let t = r.finished.unwrap_or(r.clock);
        Self::text(&self.bold, &race_time_text(t, 1e-8), self.clock_pos, CLOCK_MAIN_SCALE, text_color(elem), CLOCK_BOX, sx, sy, out);
    }

    /// FUN_00291D78 for the checkpoint races (FUN_004B9E98: 4..9, 19, 21, 22; not 21): nothing with one racer;
    /// `POS` (OtherColor, DescScale), the place (racer +0x10, `%d` in fe_font_01_pal, the element colour, MainScale
    /// + sin(phase) · 0.5 while the phase DAT_00615C34 ≥ 0: a place change sets it to 0, each draw adds
    /// PulseRate · 0.01, at π it stops at −1) below it, then ` /%d` (the racer count, OtherColor, DescScale) at
    /// + (OffsetX, its own measured height + OffsetY). Type 17 (destroy, `DES`) is not drawn (GU-60).
    fn draw_rank(&self, sx: f32, sy: f32, r: &RaceTimes, elem: [f32; 4], out: &mut Vec<Sprite>) {
        if !matches!(r.race_type, 4..=9 | 19 | 22) || r.racers == 1 {
            return;
        }
        let (x, y) = self.rank_pos;
        let (_, h) = Self::text(&self.bold, "POS", (x, y), RANK_DESC_SCALE, text_color(self.rank_other), RANK_BOX, sx, sy, out);
        if self.rank_last.replace(Some(r.place)).is_some_and(|p| p != r.place) {
            self.rank_phase.set(0.0);
        }
        let mut scale = RANK_MAIN_SCALE;
        let phase = self.rank_phase.get();
        if 0.0 <= phase {
            scale += phase.sin() * 0.5;
            let next = phase + self.rank_pulse_rate * 0.01;
            self.rank_phase.set(if std::f32::consts::PI <= next { -1.0 } else { next });
        }
        Self::text(&self.digits, &r.place.to_string(), (x, y + h), scale, text_color(elem), RANK_BOX, sx, sy, out);
        let total = format!(" /{}", r.racers);
        let (_, h2) = self.bold.layout_box(&total, 0.0, 0.0, RANK_DESC_SCALE, [1.0; 4], RANK_BOX, None);
        let (ox, oy) = self.rank_offset;
        Self::text(&self.bold, &total, (x + ox, y + h2 + oy), RANK_DESC_SCALE, text_color(self.rank_other), RANK_BOX, sx, sy, out);
    }

    /// FUN_0027C7A8 / FUN_0027B860, normal races: shown (+0x9C, FUN_0027B5A8) when the race has more than one lap
    /// and is not of type 0..3, 10, 11, 15 or 18 (type 21 draws its lap-time list, `draw_lap_times`). The lap time (+0xC0:
    /// the race clock − the lap start while unfinished and the clock ≥ 0, the last lap once finished) as
    /// `%c%i:%02i:%02i` with a space sign at the second position + (0, 12) (MainScale, the element colour); `LAP`
    /// (OtherColor, DescScale) at the position; the lap (laps − (remaining − 1) while laps remain, else laps; `%d` in
    /// fe_font_01_pal, the element colour, MainScale + sin(+0xE4) · 0.5 while +0xE4 > 0: a new lap sets it to π, each
    /// draw subtracts PulseRate · dt) below it; ` /%d` (laps, OtherColor, DescScale) at + (OffsetX + the lap's
    /// measured width, the lap's height + OffsetY). The flash (+0xDC / +0xE0) follows the split delta only autocross writes.
    fn draw_laps(&self, sx: f32, sy: f32, r: &RaceTimes, elem: [f32; 4], dt: f32, out: &mut Vec<Sprite>) {
        if r.race_type == 21 {
            self.draw_lap_times(sx, sy, r, elem, dt, out);
            return;
        }
        if r.laps <= 1 || matches!(r.race_type, 0..=3 | 10 | 11 | 15 | 18) {
            return;
        }
        let lap = if 0 < r.laps_left { r.laps - (r.laps_left - 1) } else { r.laps };
        if self.lap_last.replace(lap) != lap {
            self.lap_phase.set(std::f32::consts::PI);
        }
        let lap_time = match r.finished {
            Some(_) => r.last_lap,
            None if 0.0 <= r.clock => r.clock - r.lap_start,
            None => 0.0,
        };
        let (m, s, h) = ((lap_time.abs() / 60.0) as i32, (lap_time.abs() as i32) % 60, ((lap_time.abs() * 100.0) as i32) % 100);
        let (m, s, h) = if 99 < m { (99, 59, 99) } else { (m, s, h) };
        let (x2, y2) = self.lap_second;
        Self::text(&self.bold, &format!(" {m}:{s:02}:{h:02}"), (x2, y2 + 12.0), self.lap_main_scale, text_color(elem), LAP_BOX, sx, sy, out);
        let mut scale = self.lap_main_scale;
        let phase = self.lap_phase.get();
        if 0.0 < phase {
            scale += phase.sin() * 0.5;
            self.lap_phase.set((phase - self.lap_pulse_rate * dt).max(0.0));
        }
        let (x, y) = self.lap_pos;
        let (_, h_lap) = Self::text(&self.bold, "LAP", (x, y), self.lap_desc_scale, text_color(self.lap_other), LAP_BOX, sx, sy, out);
        let number = lap.to_string();
        Self::text(&self.digits, &number, (x, y + h_lap), scale, text_color(elem), LAP_BOX, sx, sy, out);
        let (w_n, h_n) = self.digits.layout_box(&number, 0.0, 0.0, scale, [1.0; 4], LAP_BOX, None);
        let (ox, oy) = self.lap_offset;
        Self::text(&self.bold, &format!(" /{}", r.laps), (x + ox + w_n, y + h_lap + h_n + oy), self.lap_desc_scale, text_color(self.lap_other), LAP_BOX, sx, sy, out);
    }

    /// The lap counter for autocross (type 21, always shown): the update FUN_0027C7A8 (rows +0xD4 = min(laps, 5); the
    /// lap shown +0xA0; a new one shifts the history +0xC0.. and starts the pulse +0xE4 = π; unfinished, +0xC0 = the
    /// clock − the lap start while the flash is off and the clock ≥ 0, +0xC4 = the last lap; finished, +0xC0 = the
    /// last lap; +0xDC follows the racer's split delta +0x60, a change restarting the 3 s flash +0xE0 unless
    /// finished, else it runs down by dt) and the draw FUN_0027B860: `LAP TIMES` (OtherColor, DescScale) at the second
    /// position + (0, 12), then a row per lap (row i: history[lap shown − i − 1], in lap order), green (0.2, 1, 0)
    /// when at or below the target (or showing the same time, FUN_0035CB18), red (1, 0, 0.2) otherwise, alpha 0.4,
    /// with p = the pulse / π: the previous lap (or every row once finished) at MainScale · (0.75 + 0.25p) blended
    /// toward the element colour by p, the running lap at MainScale · (1 − 0.25p) by 1 − p, the rest at 0.75; each as
    /// ` m:ss:hh` (FUN_0027C3E0). Then the flash (+0xE0 > 0): the delta signed (`+` / `-`, `%c%2i:%02i` under a
    /// minute), green below 0 / red, alpha × min(+0xE0, 1), at MainScale, one row lower than the last row's height
    /// (the draw adds it twice).
    fn draw_lap_times(&self, sx: f32, sy: f32, r: &RaceTimes, elem: [f32; 4], dt: f32, out: &mut Vec<Sprite>) {
        let Some(a) = r.autocross else { return };
        let finished = r.finished.is_some();
        let rows = r.laps.min(5).max(0) as usize;
        let shown = if 0 < r.laps_left { r.laps - (r.laps_left - 1) } else { r.laps };
        let mut hist = self.autox_history.get();
        if shown != self.autox_last.get() {
            hist.copy_within(0..4, 1);
            self.lap_phase.set(std::f32::consts::PI);
        }
        let (mut flash_v, mut flash_t) = self.autox_flash.get();
        if 0 <= shown {
            if finished {
                hist[0] = r.last_lap;
            } else {
                if flash_t <= 0.0 && 0.0 <= r.clock {
                    hist[0] = r.clock - r.lap_start;
                }
                hist[1] = r.last_lap;
            }
        }
        if flash_v != a.delta {
            flash_v = a.delta;
            if !finished {
                flash_t = 3.0;
            }
        } else if 0.0 < flash_t {
            flash_t = (flash_t - dt).max(0.0);
        }
        if 2 <= shown {
            self.autox_last.set(shown);
        }
        self.autox_history.set(hist);
        self.autox_flash.set((flash_v, flash_t));
        // The draw: the pulse runs down by PulseRate · dt first.
        let phase = self.lap_phase.get();
        if 0.0 < phase {
            self.lap_phase.set((phase - self.lap_pulse_rate * dt).max(0.0));
        }
        let p = self.lap_phase.get() / std::f32::consts::PI;
        let (x, mut y) = (self.lap_second.0, self.lap_second.1 + 12.0);
        y += Self::text(&self.bold, &r.labels[2], (x, y), self.lap_desc_scale, text_color(self.lap_other), LAP_BOX, sx, sy, out).1;
        let mut h = 0.0;
        for i in 0..rows as i32 {
            let mut idx = shown - i - 1;
            if r.laps < shown {
                idx -= 1;
            }
            let o = self.lap_other;
            let (mut color, mut value) = ([o[0], o[1], o[2], 0.4], 0.0);
            if (0..shown).contains(&idx) {
                value = hist.get(idx as usize).copied().unwrap_or(0.0);
                let rgb = if value <= a.target || crate::autocross::same_shown(value, a.target) { [0.2, 1.0, 0.0] } else { [1.0, 0.0, 0.2] };
                color = [rgb[0], rgb[1], rgb[2], 0.4];
            }
            let (f, scale) = if idx == 1 || finished {
                (p, self.lap_main_scale * (p * 0.25 + 0.75))
            } else if idx == 0 {
                (1.0 - p, self.lap_main_scale * (1.0 - p * 0.25))
            } else {
                (0.0, self.lap_main_scale * 0.75)
            };
            let color = lerp4(color, elem, f);
            h = Self::text(&self.bold, &lap_time_text(value, false), (x, y), scale, text_color(color), LAP_BOX, sx, sy, out).1;
            y += h;
        }
        if 0.0 < flash_t {
            let rgb = if flash_v < 0.0 { [0.2, 1.0, 0.0] } else { [1.0, 0.0, 0.2] };
            let color = [rgb[0], rgb[1], rgb[2], elem[3] * flash_t.min(1.0)];
            Self::text(&self.bold, &lap_time_text(flash_v, true), (x, y + h), self.lap_main_scale, text_color(color), LAP_BOX, sx, sy, out);
        }
    }
}

/// FUN_0027C3E0's text: |t| as minutes, seconds % 60, hundredths % 100 (99:59:99 from 100 minutes) after a sign
/// character: a space, or for a signed value `+` / `-`; a signed value under a minute drops the minutes
/// (`%c%2i:%02i`), else `%c%i:%02i:%02i`.
pub fn lap_time_text(t: f32, signed: bool) -> String {
    let a = t.abs();
    let (mut m, mut s, mut h) = ((a / 60.0) as i32, a as i32 % 60, (a * 100.0) as i32 % 100);
    if 99 < m {
        (m, s, h) = (99, 59, 99);
    }
    let sign = if !signed { ' ' } else if t < 0.0 { '-' } else { '+' };
    if m == 0 && signed {
        format!("{sign}{s:2}:{h:02}")
    } else {
        format!("{sign}{m}:{s:02}:{h:02}")
    }
}

/// A splash's animation (vtable 0x626760; constructor FUN_00297C00, keys FUN_00297F98, update FUN_00297CB0): the
/// `anim.` block of `<name>.hudsplash*`. Each ramp is (start, end, length).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplashAnim {
    /// A dynamic text's `BlendColor` (+0x30) RGB; white for the images.
    pub blend: [f32; 3],
    /// The mover animation (vtable 0x626740), when the splash has one.
    pub mover: Option<Mover>,
    pub start_offset: f32,
    pub length: f32,
    pub height: f32,
    pub fade_in: (f32, f32, f32),
    pub fade_out: (f32, f32, f32),
    pub scale_in: (f32, f32, f32),
    pub scale_out: (f32, f32, f32),
}

impl SplashAnim {
    /// The constructor's values: every ramp (0.1, 1, 1), start offset 0, length 3, height 0.5.
    pub fn load(t: &Tune) -> SplashAnim {
        let ramp = |k: &str| (t.f32(&format!("anim.{k}.StartValue"), 0.1), t.f32(&format!("anim.{k}.EndValue"), 1.0), t.f32(&format!("anim.{k}.AnimLength"), 1.0));
        let blend = t.get("BlendColor").map(|v| v.iter().map(|x| x.parse().unwrap_or(1.0)).collect::<Vec<f32>>()).map_or([1.0; 3], |v| {
            [v.first().copied().unwrap_or(1.0), v.get(1).copied().unwrap_or(1.0), v.get(2).copied().unwrap_or(1.0)]
        });
        SplashAnim {
            blend,
            mover: None,
            start_offset: t.f32("anim.AnimStartOffset", 0.0),
            length: t.f32("anim.AnimLength", 3.0),
            height: t.f32("anim.Height", 0.5),
            fade_in: ramp("FadeIn"),
            fade_out: ramp("FadeOut"),
            scale_in: ramp("ScaleIn"),
            scale_out: ramp("ScaleOut"),
        }
    }

    /// FUN_00297CB0 at time t (already advanced): None once t ≥ length + start offset, else (alpha, scale). With
    /// u = t − start offset: before 0 alpha 0 and scale 1; up to the in-ramp's length the in-ramp; after
    /// length − the out-ramp's length the out-ramp; between, the in-ramp's end.
    pub fn at(&self, t: f32) -> Option<(f32, f32)> {
        if self.length + self.start_offset <= t {
            return None;
        }
        let u = t - self.start_offset;
        if u < 0.0 {
            return Some((0.0, 1.0));
        }
        let ramp = |i: (f32, f32, f32), o: (f32, f32, f32)| {
            if u <= i.2 {
                i.0 + (i.1 - i.0) * (u / i.2)
            } else if self.length - o.2 < u {
                o.0 + (o.1 - o.0) * ((u - (self.length - o.2)) / o.2)
            } else {
                i.1
            }
        };
        Some((ramp(self.fade_in, self.fade_out), ramp(self.scale_in, self.scale_out)))
    }
}

/// The mover animation (vtable 0x626740, constructor FUN_00298110, keys FUN_00298658, update FUN_00298210):
/// `MoveToPositionLength` +0x44, `MoveToTimerLength` +0x48 and the frame-pixel offsets `SrcOffsetX/Y` +0x4C / +0x50,
/// `DestOffsetX/Y` +0x54 / +0x58 (constructor 0, 1, (350, 0), (−350, 0)); no start offset. The fade and scale are the
/// standard ramps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mover {
    pub move_in: f32,
    pub move_out: f32,
    pub src: (f32, f32),
    pub dest: (f32, f32),
}

impl Mover {
    pub fn load(t: &Tune) -> Mover {
        Mover {
            move_in: t.f32("anim.MoveToPositionLength", 0.0),
            move_out: t.f32("anim.MoveToTimerLength", 1.0),
            src: (t.f32("anim.SrcOffsetX", 350.0).trunc(), t.f32("anim.SrcOffsetY", 0.0).trunc()),
            dest: (t.f32("anim.DestOffsetX", -350.0).trunc(), t.f32("anim.DestOffsetY", 0.0).trunc()),
        }
    }

    /// FUN_00298210's position offset at time t of an animation `length` long: while t < move-in, from the source
    /// offset in by sin(u · π/2); after length − move-out, out to the destination offset by 1 − cos(u · π/2);
    /// between, none.
    pub fn offset(&self, t: f32, length: f32) -> (f32, f32) {
        if t < self.move_in {
            let u = t / self.move_in;
            let e = if 0.0 < u { if u < 1.0 { (u * std::f32::consts::FRAC_PI_2).sin() } else { 1.0 } } else { 0.0 };
            (self.src.0 * (1.0 - e), self.src.1 * (1.0 - e))
        } else if length - self.move_out < t {
            let u = (t - (length - self.move_out)) / self.move_out;
            let e = if 0.0 < u { if u < 1.0 { (u * std::f32::consts::FRAC_PI_2).cos() } else { 0.0 } } else { 1.0 };
            (self.dest.0 * (1.0 - e), self.dest.1 * (1.0 - e))
        } else {
            (0.0, 0.0)
        }
    }
}

/// The text splashes with the mover animation (FUN_00295830): 8 `splash_time_changed` (10 characters, sounds 29 / 30
/// HUD_TIME_ADD_APPEAR / _DISAPPEAR) and 22 `splash_prepare` (manager +0x64, 100 characters, channel 0, sound +0x68 =
/// entry 26 `kAudSfx_MsgPrepareToRace`, `no_sfx`; the career cruise's race picks) and 28 `splash_race_announcement`
/// (manager +0x7C, 60 characters, channel 0, no sound; the cruise's race activations) and 18..20 `splash_flagmsg_big`
/// (50 characters, channel 0, sounds +0x44 / +0x4C / +0x48 = entries 17 HUD_FLAG_DELIVERED, 19
/// HUD_FLAG_PICKUP, 18 HUD_FLAG_LOST and no second; tag's it message FUN_003CED40, capture the flag's FUN_003E3EE8).
const SPLASH_MOVERS: [(usize, &str); 6] =
    [(8, "splash_time_changed"), (18, "splash_flagmsg_big"), (19, "splash_flagmsg_big"), (20, "splash_flagmsg_big"), (22, "splash_prepare"), (28, "splash_race_announcement")];

/// The splash tunes of the image splashes 0..3 (FUN_00295830).
const SPLASH_IMAGES: [(&str, &str); 4] = [("msg_1", "splash_start_1"), ("msg_2", "splash_start_2"), ("msg_3", "splash_start_3"), ("msg_go", "splash_start_go")];

/// The race editor's messages. 23 (+0x68) is `splash_winrace` (50 characters, no sound): the editor's `Race Created` / `RaceLoaded`.
/// The text splashes ported (FUN_00295830 builds them with FUN_002977C8, the dynamic text class, font `smallspace`,
/// channel 0, the standard animation): 9 and 10 (manager +0x30 / +0x34) take `splash_player_winlose`.
/// 11 (+0x38) is `splash_player_finished` (channel 1, sound entry 25 HUD_PLAYER_FINISHED), a racer's finish
/// (FUN_003F4C20; 12 and 13 are the same splash again and are only looked at, never queued).
/// 24 (+0x6C) is `splash_music`, the song title (channel 2, 100 characters, no sound). 21 (+0x60) is `splash_pickup`
/// (channel 0, 50 characters, no sound of its own), the powerup notice FUN_002DBE58.
/// 29 (+0x80) is `splash_collectable` (channel 0, 30 characters, no sound), the R* logo message (FUN_00397EC8).
/// 14 (+0x44) is `splash_hookman` (channel 0, 60 characters, no sound) and 16 / 17 (+0x4C / +0x50)
/// `splash_hookman_timer` (channels 1 / 0, 40 characters, no sound): the cruise's hookman texts (FUN_003E7610).
const SPLASH_TEXTS: [(usize, &str); 12] = [
    (9, "splash_player_winlose"),
    (10, "splash_player_winlose"),
    (11, "splash_player_finished"),
    (14, "splash_hookman"),
    (15, "splash_hookman_wide"),
    (16, "splash_hookman_timer"),
    (17, "splash_hookman_timer"),
    (21, "splash_pickup"),
    (23, "splash_winrace"),
    (24, "splash_music"),
    (27, "splash_lastman_elimination"),
    (29, "splash_collectable"),
];

/// Each splash's channel (splash +0x10, the third constructor argument in FUN_00295830): 4 `splash_target_time`, 11..13
/// `splash_player_finished`, 16 `splash_hookman_timer` and 25 / 26 `splash_flagmsg_team` / `_blue` run on channel 1,
/// 24 `splash_music` on channel 2, the rest on channel 0.
pub fn splash_channel(index: u8) -> u8 {
    match index {
        4 | 11..=13 | 16 | 25 | 26 => 1,
        24 => 2,
        _ => 0,
    }
}

/// The splashes whose queuers empty the splash's channel first (FUN_00296968: every ring entry dropped with vt+0x3C,
/// the ring reset): 24 (the song title, FUN_001ADA78) and 23 (`splash_winrace`, FUN_00316DA0 / FUN_0031A598).
fn splash_clears_channel(index: u8) -> bool {
    matches!(index, 23 | 24)
}

/// `splash_race_announcement` (FUN_003E6BF8).
pub const SPLASH_ANNOUNCEMENT: u8 = 28;

/// A queued splash: the manager index, the game clock when queued (FUN_00296758) and, for a text splash, its text
/// (FUN_00296BA8).
#[derive(Clone, Debug, PartialEq)]
pub struct SplashEvent {
    pub index: u8,
    pub at: f32,
    pub text: String,
}

/// The animations of the ported splashes by manager index: the images 0..3 (`.hudsplashimage`) and the texts
/// (`.hudsplashdynamictext`), from `tune/hud/dynamic`.
pub fn load_splash_anims(tune_dir: &Path) -> Vec<Option<SplashAnim>> {
    let dir = tune_dir.join("hud").join("dynamic");
    let load = |f: String| Tune::load(dir.join(f)).ok().map(|t| SplashAnim::load(&t));
    let mut anims: Vec<Option<SplashAnim>> = SPLASH_IMAGES.iter().map(|(_, tune)| load(format!("{tune}.hudsplashimage"))).collect();
    for (k, tune) in SPLASH_TEXTS {
        if anims.len() <= k {
            anims.resize(k + 1, None);
        }
        anims[k] = load(format!("{tune}.hudsplashdynamictext"));
    }
    for (k, tune) in SPLASH_MOVERS {
        if anims.len() <= k {
            anims.resize(k + 1, None);
        }
        anims[k] = Tune::load(dir.join(format!("{tune}.hudsplashdynamictext"))).ok().map(|t| {
            let mut a = SplashAnim::load(&t);
            a.mover = Some(Mover::load(&t));
            a.start_offset = 0.0;
            a
        });
    }
    anims
}

/// Channel 0 replayed from the queue times (FUN_00296758 / FUN_00296390): a splash starts when it is queued or when
/// the one before it ends, whichever is later, and runs for its animation's length + start offset. A splash queued
/// again while still in the ring is added again (it is reset only when not queued, FUN_00296B00, and the finished
/// entry's reset replays it); when the ring already holds 10 (FUN_00296A20) its oldest entry is dropped first (vt+0x3C),
/// cut short if showing, and the next starts then. Returns (event, start, end) in order, the event's position in
/// `events`.
///
/// The three channels run independently (FUN_00296390 updates and draws channels 0, 1, 2 in turn each frame); a splash
/// that clears its channel (`splash_clears_channel`) cuts the showing entry short and drops the rest before it is added.
pub fn splash_spans(events: &[SplashEvent], anims: &[Option<SplashAnim>]) -> Vec<(usize, f32, f32)> {
    (0..3).flat_map(|c| channel_spans(events, anims, c)).collect()
}

/// FUN_00296A50: splash `index` is in its channel's ring at `now`, showing or waiting.
pub fn splash_queued(events: &[SplashEvent], anims: &[Option<SplashAnim>], index: u8, now: f32) -> bool {
    splash_spans(events, anims).into_iter().any(|(i, _, end)| events[i].index == index && events[i].at <= now && now < end)
}

fn channel_spans(events: &[SplashEvent], anims: &[Option<SplashAnim>], channel: u8) -> Vec<(usize, f32, f32)> {
    let len = |i: usize| anims.get(events[i].index as usize).and_then(|a| a.as_ref()).map_or(0.0, |a| a.length + a.start_offset);
    let mut spans: Vec<(usize, f32, f32)> = Vec::new();
    let mut ring: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    let mut head_start = 0.0f32;
    // Runs the ring up to time `t`: each head that ends by then is finished and the next starts at its end.
    let advance = |ring: &mut std::collections::VecDeque<usize>, spans: &mut Vec<(usize, f32, f32)>, head_start: &mut f32, t: f32| {
        while let Some(&h) = ring.front() {
            let end = *head_start + len(h);
            if t < end {
                break;
            }
            spans.push((h, *head_start, end));
            ring.pop_front();
            *head_start = end;
        }
    };
    for (i, e) in events.iter().enumerate() {
        if splash_channel(e.index) != channel || !matches!(anims.get(e.index as usize), Some(Some(_))) {
            continue;
        }
        advance(&mut ring, &mut spans, &mut head_start, e.at);
        if splash_clears_channel(e.index) {
            if let Some(h) = ring.pop_front() {
                if head_start < e.at {
                    spans.push((h, head_start, e.at));
                }
            }
            ring.clear();
        }
        if ring.len() == 10 {
            if let Some(h) = ring.pop_front() {
                if head_start < e.at {
                    spans.push((h, head_start, e.at));
                }
            }
            head_start = e.at;
        }
        if ring.is_empty() {
            head_start = e.at;
        }
        ring.push_back(i);
    }
    advance(&mut ring, &mut spans, &mut head_start, f32::INFINITY);
    spans
}

/// The splash sounds starting between `before` and `now`, as (manager index, sound 0 / 1). FUN_00297CB0 plays the
/// splash's sound 0 once when u = time − start offset first exceeds 0.1 (DAT_00615C3C); the mover FUN_00298210
/// plays sound 0 on its first update (t ≤ the fade-in length / 2) and sound 1 on entering a move phase.
pub fn splash_sounds(events: &[SplashEvent], anims: &[Option<SplashAnim>], before: f32, now: f32) -> Vec<(usize, u8)> {
    let mut out = Vec::new();
    for (i, start, end) in splash_spans(events, anims) {
        let k = events[i].index as usize;
        let Some(Some(a)) = anims.get(k) else { continue };
        let times: Vec<(f32, u8)> = match a.mover {
            Some(m) => {
                let second = if 0.0 < m.move_in { start } else { start + (a.length - m.move_out) };
                vec![(start, 0), (second, 1)]
            }
            None => vec![(start + a.start_offset + 0.1, 0)],
        };
        for (at, slot) in times {
            if before <= at && at < now && at < end {
                out.push((k, slot));
            }
        }
    }
    out
}

/// An image splash (hudSplashImage, vtable 0x626878: constructor FUN_00297170, draw FUN_00297260): the texture at
/// its own size × the animated scale, centred at (viewport x + w / 2, viewport y + h · Height), colour (1, 1, 1,
/// alpha), UVs v flipped (the HUD textures are stored upside down), normal blend.
struct SplashImage {
    texture: UiTexture,
    size: (f32, f32),
}

/// The map prompt (`hudIndicator`, vtable 0x625CB0, HUD manager +0x38; built only in career with a session type 0..2,
/// the cruise: 0x2712CC): the language's `hud_messageOn_<lang>` ("Press Select") slides in from the left when a race
/// announcement (`SplashEvent` queued by FUN_003E6BF8) reaches the head of its channel, whose draw calls FUN_0027AAF0.
struct MapPrompt {
    texture: UiTexture,
    /// PC-only: the picture without its SELECT button, and the key drawn in its place while the keyboard is in use.
    blank: UiTexture,
    keys: UiTexture,
    /// PosX / PosY and ActivePosX / ActivePosY (FUN_0027B0B8, both at the same anchor), sizeX / sizeY and ActiveSizeX / Y.
    rest: [f32; 4],
    active: [f32; 4],
    uv: [f32; 4],
    times: PromptTimes,
}

/// The SELECT button and its name in the map prompt's 128 x 64 pictures, the same place in every language: left, top,
/// right, bottom.
const PROMPT_BUTTON: [u32; 4] = [60, 31, 104, 53];

/// The prompt's times: `delayLimit`, `transTimeLimit`, `timeLimit` (s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PromptTimes {
    pub delay: f32,
    pub slide: f32,
    pub hold: f32,
}

/// How far the prompt is out at `now` (0 at rest, 1 in place; FUN_0027ADA8's factor taken from 1), for the rising times
/// `starts` at which it was started. FUN_0027AF50: state 1 the delay, 2 in, 3 held, 4 out. A start (FUN_0027AAF0)
/// zeroes the delay's and the hold's clocks; during the way out it turns the slide back with its clock at 1 − t.
pub fn prompt_slide(starts: &[f32], t: PromptTimes, now: f32) -> f32 {
    match prompt_state(starts, t, now) {
        Some((2, from)) => ((now - from) / t.slide).min(1.0),
        Some((3, _)) => 1.0,
        Some((4, from)) => 1.0 - ((now - from) / t.slide).min(1.0),
        _ => 0.0,
    }
}

/// The prompt's state at `now` (1 the delay, 2 in, 3 held, 4 out) and when its clock was 0; None at rest (state 0,
/// where FUN_0027AF50 frees the announcement's name +0x88).
pub fn prompt_state(starts: &[f32], t: PromptTimes, now: f32) -> Option<(u8, f32)> {
    // (state, when the state's clock was 0).
    let mut s: Option<(u8, f32)> = None;
    let run = |mut s: Option<(u8, f32)>, until: f32| {
        while let Some((state, from)) = s {
            let end = from + if state == 1 { t.delay } else if state == 3 { t.hold } else { t.slide };
            if until <= end {
                break;
            }
            s = (state < 4).then_some((state + 1, end));
        }
        s
    };
    for &at in starts.iter().take_while(|&&at| at <= now) {
        s = Some(match run(s, at) {
            None => (1, at),
            Some((4, from)) => (2, at - (1.0 - (at - from))),
            Some((2, from)) => (2, from),
            Some((state, _)) => (state, at),
        });
    }
    run(s, now)
}

impl MapPrompt {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, lang: &str, slot: Slot) -> anyhow::Result<MapPrompt> {
        let dir = tune_dir.join("hud").join("dynamic");
        let hud = Tune::load(dir.join(slot.hud()))?;
        let t = Tune::load(dir.join(slot.inst("indicator", "hudindicator")))?;
        let img = crate::data::open_image(mc3_assets::overlay::resolve(hud_dir.join(format!("hud_messageon_{lang}.png"))))?.to_rgba8();
        let (w, h) = img.dimensions();
        let mut blank = img.clone();
        let [x0, y0, x1, y1] = PROMPT_BUTTON;
        for y in y0.min(h)..y1.min(h) {
            // The picture is stored upside down.
            let row = h - 1 - y;
            if x1 < w {
                let (a, b) = (*img.get_pixel(x0 - 1, row), *img.get_pixel(x1, row));
                for x in x0..x1 {
                    let t = (x - x0) as f32 / (x1 - x0) as f32;
                    blank.put_pixel(x, row, image::Rgba(std::array::from_fn(|c| (f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * t) as u8)));
                }
            }
        }
        let (ax, ay) = anchor(&hud, "origin", slot);
        let v = |k: &str| t.f32(k, 0.0);
        let uv = |k: &str, d: f32| -> [f32; 2] { std::array::from_fn(|i| t.get(k).and_then(|v| v.get(i)?.parse().ok()).unwrap_or(d)) };
        let (a, b) = (uv("selectOn.uvDataMin", 0.0), uv("selectOn.uvDataMax", 1.0));
        Ok(MapPrompt {
            texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX),
            blank: ui.add_texture_sampled(device, queue, w, h, &blank, UiSampling::TEX),
            keys: crate::keycaps::texture(ui, device, queue),
            rest: [ax + v("PosX"), ay + v("PosY"), v("sizeX"), v("sizeY")],
            active: [ax + v("ActivePosX"), ay + v("ActivePosY"), v("ActiveSizeX"), v("ActiveSizeY")],
            // FUN_00276810: the top edge takes the larger v (the HUD textures are stored upside down).
            uv: [a[0], b[1], b[0], a[1]],
            times: PromptTimes { delay: v("delayLimit"), slide: v("transTimeLimit"), hold: v("timeLimit") },
        })
    }

    /// FUN_0027AE98: the box centred at its position (FUN_00276810), from rest to in place; off the frame at rest.
    fn draw(&self, sx: f32, sy: f32, out_by: f32, out: &mut Vec<Sprite>) {
        let [x, y, w, h]: [f32; 4] = std::array::from_fn(|i| self.rest[i] + (self.active[i] - self.rest[i]) * out_by);
        let key = crate::prompts::key_for(0x100);
        let texture = if key.is_some() { self.blank } else { self.texture };
        out.push(Sprite { texture, dst: [(x - w * 0.5) * sx, (y - h * 0.5) * sy, w * sx, h * sy], uv: self.uv, color: [1.0; 4], corners: None, mask: None });
        if let Some(c) = key {
            let [x0, y0, x1, y1] = PROMPT_BUTTON.map(|v| v as f32);
            let [u0, v0, u1, v1] = self.uv;
            // The button's middle in the 128 x 64 picture, in the box; the key as high as the button and its name.
            let (cu, cv) = ((x0 + x1) * 0.5 / 128.0, 1.0 - (y0 + y1) * 0.5 / 64.0);
            let (cx, cy) = (x - w * 0.5 + (cu - u0) / (u1 - u0) * w, y - h * 0.5 + (cv - v0) / (v1 - v0) * h);
            let kh = (y1 - y0) / 64.0 / (v1 - v0).abs() * h;
            let kw = kh * crate::keycaps::atlas().aspect(c);
            out.push(Sprite::new(self.keys, [(cx - kw * 0.5) * sx, (cy - kh * 0.5) * sy, kw * sx, kh * sy], crate::keycaps::atlas().uv(c), [1.0; 4]));
        }
    }
}

/// The splash manager (`splashscrmgr`, HUD manager +0x50, constructor FUN_00295830): image splashes 0..3 = `msg_1`,
/// `msg_2`, `msg_3`, `msg_go` (`msg_go_<lang>` for the other languages, DAT_00619AF8) with the `splash_start_1` /
/// `_2` / `_3` / `_go` tunes, and the text splashes 8, 9 / 10, 15 (channel 0) and 24 (channel 2). FUN_00296758 queues a
/// splash on its channel (a 10-entry ring); FUN_00296390 each frame advances each channel's head (vt+0x28 → the animation update,
/// adding the step unless paused) and draws it until it ends, then starts the next.
///
/// A dynamic text splash (vtable 0x6267A0, draw FUN_002978E0 after FUN_00297500): its text in the font, the box
/// colour `BlendColor` (+0x30) with the animated fade as alpha, the animated scale as the box scale; measured
/// (FUN_002BD9F0, box width = the frame width), then centred (flag 1) in a box of the measured width − 1 and drawn
/// from (x − w / 2, y − h / 2) at the splash position. The font's +0x60 is set (FUN_002BDB20(font, 1)).
struct Splashes {
    anims: Vec<Option<SplashAnim>>,
    images: Vec<Option<SplashImage>>,
    font: Option<crate::font::Font>,
}

impl Splashes {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, fonts_dir: &Path, lang: &str) -> Splashes {
        let anims = load_splash_anims(tune_dir);
        let images = SPLASH_IMAGES
            .iter()
            .map(|(tex, _)| {
                // FUN_00295830: `msg_go_<lang>` for the languages other than English.
                let tex = if *tex == "msg_go" && lang != "en" { format!("{tex}_{lang}") } else { tex.to_string() };
                let img = crate::data::open_image(mc3_assets::overlay::resolve(hud_dir.join(format!("{tex}.png")))).map_err(|e| log::warn!("splash {tex}: {e}")).ok()?.to_rgba8();
                let (w, h) = img.dimensions();
                Some(SplashImage { texture: ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX), size: (w as f32, h as f32) })
            })
            .collect();
        let font = crate::font::Font::load(ui, device, queue, fonts_dir, "smallspace").map_err(|e| log::warn!("splash font: {e:#}")).ok();
        Splashes { anims, images, font }
    }

    /// Draws, channel by channel, the splash whose span (`splash_spans`) holds `now`, in `slot`'s viewport.
    fn draw(&self, sx: f32, sy: f32, events: &[SplashEvent], now: f32, slot: Slot, out: &mut Vec<Sprite>) {
        for (i, start, _) in splash_spans(events, &self.anims).into_iter().filter(|s| s.1 <= now && now < s.2) {
            self.draw_one(sx, sy, &events[i], now - start, slot, out);
        }
    }

    /// One splash `t` seconds into its span. The centre is (viewport x + w / 2, viewport y + h · Height), Height at
    /// least 0.272 with more than one player; the image draw FUN_00297260 adds the manager's y offset +0x88 to
    /// both corners, 50 with two local players off the network (0x29634C), else 0 (the text draw ignores it).
    fn draw_one(&self, sx: f32, sy: f32, e: &SplashEvent, t: f32, slot: Slot, out: &mut Vec<Sprite>) {
        let k = e.index as usize;
        let Some(Some(anim)) = self.anims.get(k) else { return };
        let Some((alpha, scale)) = anim.at(t) else { return };
        let (ox, oy) = anim.mover.map_or((0.0, 0.0), |m| m.offset(t, anim.length));
        let (vx, vy, vw, vh) = slot_viewport(slot);
        let height = if 1 < slot.players && anim.height < 0.272 { 0.272 } else { anim.height };
        let (cx, cy) = (vx + vw * 0.5 + ox, vy + vh * height + oy);
        if let Some(Some(img)) = self.images.get(k) {
            let (hw, hh) = (scale * img.size.0 * 0.5, scale * img.size.1 * 0.5);
            let dy = if slot.players == 2 { 50.0 } else { 0.0 };
            let (x0, y0, x1, y1) = ((cx - hw) as i32 as f32, (cy - hh) as i32 as f32 + dy, (cx + hw) as i32 as f32, (cy + hh) as i32 as f32 + dy);
            let a = ((((alpha * 255.0) as i32 & 0xFF) + 1) >> 1) as f32 / 128.0;
            out.push(Sprite { texture: img.texture, dst: [x0 * sx, y0 * sy, (x1 - x0) * sx, (y1 - y0) * sy], uv: [0.0, 1.0, 1.0, 0.0], color: [1.0, 1.0, 1.0, a], corners: None, mask: None });
        } else if let Some(font) = &self.font {
            let (w, h) = font.layout_box(&e.text, 0.0, 0.0, scale, [1.0; 4], crate::font::Align::Left, None);
            let color = text_color([anim.blend[0], anim.blend[1], anim.blend[2], alpha]);
            let start_out = out.len();
            font.layout_box(&e.text, cx - w * 0.5, cy - h * 0.5, scale, color, crate::font::Align::Centre(w - 1.0), Some(&mut *out));
            for s in &mut out[start_out..] {
                s.dst = [s.dst[0] * sx, s.dst[1] * sy, s.dst[2] * sx, s.dst[3] * sy];
            }
        }
    }
}

/// A car as the rear-view mirror sees it: its matrix rows (x, y, z axes, then the position) and its light kind
/// (FUN_002933F0: 0 headlights, 1 / 2 the cop colours, 3..5 the same for a two-wheeler's single light).
#[derive(Clone, Debug)]
pub struct MirrorCar {
    pub rows: [[f32; 3]; 4],
    pub kind: u8,
    /// FUN_002C31D8: the car's model has two wheels (M+0x3814 = 2), picking the single light (kind + 3).
    pub two_wheels: bool,
}

/// The mirror's inputs: the player's car matrix and the racers behind.
#[derive(Clone, Debug, Default)]
pub struct MirrorInput {
    pub player: [[f32; 3]; 4],
    pub cars: Vec<MirrorCar>,
}

/// A convex outline (x, y, depth, u, v) cut to the depths `near`..`far`; empty when nothing is left.
fn clip_depth(outline: &[[f32; 5]], near: f32, far: f32) -> Vec<[f32; 5]> {
    let cut = |points: &[[f32; 5]], inside: &dyn Fn(f32) -> f32| {
        let mut out = Vec::new();
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            let (da, db) = (inside(a[2]), inside(b[2]));
            if 0.0 <= da {
                out.push(*a);
            }
            if (0.0 <= da) != (0.0 <= db) {
                let t = da / (da - db);
                out.push(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t));
            }
        }
        out
    };
    cut(&cut(outline, &|d| d - near), &|d| far - d)
}

/// The rear-view mirror (hudRearViewMirror, anchor 3 `rearviewMirror`, vtable 0x626598: setup FUN_00292CA0, draw
/// FUN_00292E30). It shows no scene, only the other cars' headlights: the frame `hud_rvmirrors` (SinglePlayer
/// segment W × H at Frame X / Y, × the views scale, 1.0 for one player: FUN_00294120), its mask (Mask X / Y) written to
/// frame alpha, then a quad per car through a rear camera into the mirror's viewport, added weighted by that alpha.
struct Mirror {
    frame: UiTexture,
    mask: UiTexture,
    lights: UiTexture,
    light: UiTexture,
    tex_size: (f32, f32),
    pos: (f32, f32),
    /// Segment_Witdth, Segment_Height, Segment_Frame_X / Y.
    seg: [f32; 4],
    /// `mirror.hudrearviewmirrorshared` (FUN_00293DF0): FieldOfView +0x10, HeadlightsNearClippingDist +0x14,
    /// FarClippingPlane +0x18, HeadlightsScaleFactor +0x1C, YAxisScaleFactor +0x20, RegularHeadlightColor +0x60,
    /// CopColor1 +0x70, CopColor2 +0x80.
    fov: f32,
    near_dist: f32,
    far: f32,
    light_scale: f32,
    y_scale: f32,
    colors: [[f32; 4]; 3],
}

impl Mirror {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot) -> Result<Mirror> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("mirror", "hudrearviewmirror"))?;
        let shared = tune("mirror.hudrearviewmirrorshared")?;
        let (ax, ay) = anchor(&hud, "rearviewMirror", slot);
        let read = |png: &str| -> Result<image::RgbaImage> {
            let path = hud_dir.join(format!("{png}.png"));
            Ok(crate::data::open_image(mc3_assets::overlay::resolve(&path)).with_context(|| format!("reading {}", path.display()))?.to_rgba8())
        };
        let frames = read("hud_rvmirrors")?;
        let (tw, th) = frames.dimensions();
        let k = |n: &str| shared.f32(&format!("{}.{n}", slot.block()), 0.0);
        let (w, h) = (k("Segment_Witdth"), k("Segment_Height"));
        // The mask strip as a texture of its own: outside it the mask is 0, as outside the written frame alpha.
        let (mx, my) = (k("Segment_Mask_X") as u32, k("Segment_Mask_Y") as u32);
        let mask_img = image::imageops::crop_imm(&frames, mx, my, w as u32, h as u32).to_image();
        let c4 = |key: &str| {
            let v: Vec<f32> = shared.get(key).map(|x| x.iter().map(|y| y.parse().unwrap_or(1.0)).collect()).unwrap_or_default();
            [v.first().copied().unwrap_or(1.0), v.get(1).copied().unwrap_or(1.0), v.get(2).copied().unwrap_or(1.0), v.get(3).copied().unwrap_or(1.0)]
        };
        let lights = read("hud_rvmirror_lights")?;
        let light = read("hud_rvmirror_light")?;
        Ok(Mirror {
            frame: ui.add_texture_sampled(device, queue, tw, th, &frames, UiSampling::TEX),
            mask: ui.add_texture_sampled(device, queue, mask_img.width(), mask_img.height(), &mask_img, UiSampling::CUT),
            lights: ui.add_texture_sampled(device, queue, lights.width(), lights.height(), &lights, UiSampling::TEX),
            light: ui.add_texture_sampled(device, queue, light.width(), light.height(), &light, UiSampling::TEX),
            tex_size: (tw as f32, th as f32),
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            seg: [w, h, k("Segment_Frame_X"), k("Segment_Frame_Y")],
            fov: shared.f32("FieldOfView", 60.0),
            near_dist: shared.f32("HeadlightsNearClippingDist", 0.0),
            far: shared.f32("FarClippingPlane", 1000.0),
            light_scale: shared.f32("HeadlightsScaleFactor", 1.0),
            y_scale: shared.f32("YAxisScaleFactor", 1.0),
            colors: [c4("RegularHeadlightColor"), c4("CopColor1"), c4("CopColor2")],
        })
    }

    fn draw(&self, sx: f32, sy: f32, m: &MirrorInput, out: &mut Vec<Sprite>) {
        let [w, h, fx, fy] = self.seg;
        let (tw, th) = self.tex_size;
        let (x, y) = self.pos;
        // The frame: (x, y) to (x + W·s, y + H·s), whole pixels, UVs v flipped (FUN_0052AFB0), normal blend.
        let (x1, y1) = ((x + w) as i32 as f32, (y + h) as i32 as f32);
        out.push(Sprite { texture: self.frame, dst: [x * sx, y * sy, (x1 - x) * sx, (y1 - y) * sy], uv: [fx / tw, (fy + h) / th, (fx + w) / tw, fy / th], color: [1.0; 4], corners: None, mask: None });
        // The camera (0x292E30): at the player's position (y × YAxisScaleFactor), its z row the car's forward in the
        // ground plane f = −(z row) (x, z) normalised, x row (−f.z, 0, f.x): it looks back along −z, mirrored.
        let p = m.player;
        let (fx_, fz_) = (-p[2][0], -p[2][2]);
        let l = (fx_ * fx_ + fz_ * fz_).sqrt();
        if l <= 0.0 {
            return;
        }
        let f = [fx_ / l, 0.0, fz_ / l];
        let cam = [p[3][0], p[3][1] * self.y_scale, p[3][2]];
        let r0 = [-f[2], 0.0, f[0]];
        // FUN_005311F0(FieldOfView, W / H, 0.1, far): y scale 1 / tan(fov / 2), x scale that / aspect; FUN_00530F30:
        // the viewport is the mirror's rectangle.
        let t = 1.0 / (self.fov.to_radians() * 0.5).tan();
        let (kx, ky) = (t / (w / h), t);
        let to_view = |q: [f32; 3]| -> [f32; 3] {
            let d = [q[0] - cam[0], q[1] - cam[1], q[2] - cam[2]];
            let (vx, vy, vz) = (d[0] * r0[0] + d[2] * r0[2], d[1], d[0] * f[0] + d[2] * f[2]);
            [vx, vy, -vz]
        };
        let project = |q: [f32; 5]| [x + (q[0] * kx / q[2] + 1.0) * 0.5 * w, y + (1.0 - q[1] * ky / q[2]) * 0.5 * h];
        for car in &m.cars {
            // FUN_002C31D8 (the model's wheel count M+0x3814 = 2) picks the single light.
            let kind = car.kind + if car.two_wheels { 3 } else { 0 };
            // FUN_00293828: headlights (kinds 0 / 3) closer than HeadlightsNearClippingDist in x / z are skipped.
            let (dx, dz) = (p[3][0] - car.rows[3][0], p[3][2] - car.rows[3][2]);
            if matches!(kind, 0 | 3) && dx * dx + dz * dz < self.near_dist * self.near_dist {
                continue;
            }
            // The car's matrix with its rows × HeadlightsScaleFactor (FUN_002408F8) and y × YAxisScaleFactor; the quad
            // (1, −0.5), (1, 0.5), (−1, −0.5), (−1, 0.5) in its x / y plane, UVs (0, 0), (0, 1), (1, 0), (1, 1).
            let r = car.rows;
            let o = [r[3][0], r[3][1] * self.y_scale, r[3][2]];
            let s = self.light_scale;
            let world = |a: f32, b: f32| [o[0] + s * (a * r[0][0] + b * r[1][0]), o[1] + s * (a * r[0][1] + b * r[1][1]), o[2] + s * (a * r[0][2] + b * r[1][2])];
            // The strip goes through the immediate VU microcode (FUN_00530200: MSCAL 0 of program 18, then program 20),
            // whose clipper (0xA1, 0x24F) cuts every triangle to the frustum. The sides are the mirror's rectangle,
            // outside which the mask is 0; near and far are cut here.
            let corner = |a: f32, b: f32, u: f32, v: f32| {
                let [px, py, depth] = to_view(world(a, b));
                [px, py, depth, u, v]
            };
            let outline = clip_depth(&[corner(1.0, -0.5, 0.0, 0.0), corner(-1.0, -0.5, 1.0, 0.0), corner(-1.0, 0.5, 1.0, 1.0), corner(1.0, 0.5, 0.0, 1.0)], 0.1, self.far);
            let color = self.colors[match kind % 3 {
                0 => 0,
                1 => 1,
                _ => 2,
            }];
            let color = [color[0], color[1], color[2], ((((color[3] * 255.0) as i32 & 0xFF) + 1) >> 1) as f32 / 128.0];
            let texture = if kind < 3 { self.lights } else { self.light };
            // The mask drawn like the frame (v flipped): a screen point's mask UV.
            let muv = |q: [f32; 2]| [(q[0] - x) / w, 1.0 - (q[1] - y) / h];
            let to_px = |q: [f32; 2]| [q[0] * sx, q[1] * sy];
            // The outline as quads sharing its first corner (a spare corner doubled).
            for i in (1..outline.len().saturating_sub(1)).step_by(2) {
                let last = outline[(i + 2).min(outline.len() - 1)];
                let quad = [outline[0], outline[i], last, outline[i + 1]];
                let at = quad.map(project);
                out.push(Sprite {
                    texture,
                    dst: [0.0; 4],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color,
                    corners: Some(at.map(to_px)),
                    mask: Some(Mask { texture: self.mask, uv: at.map(muv), dest_alpha: true, additive: true, corner_uv: Some(quad.map(|q| [q[3], q[4]])) }),
                });
            }
        }
    }
}

/// The race's checkpoints as the map sees them (FUN_0027FED0: the race's count +0x24 and records +0x28, 0x140 bytes
/// each, and the player's racer record race +0x98).
#[derive(Clone, Debug, Default)]
pub struct MapCheckpoints {
    pub race_type: usize,
    /// Position (+0x110: x, z) and `Type Different` (+0x130) by checkpoint.
    pub positions: Vec<(f32, f32)>,
    pub different: Vec<bool>,
    /// Racer +0x30 (the checkpoint shown next), +0x14 (laps remaining), +0x48 (passed bits) and +0 (the race is
    /// over for the racer: no icons).
    pub next: Option<usize>,
    pub laps_left: i32,
    pub passed: u64,
    pub finished: bool,
    /// Tag (13): no racer is it yet (race +0x12C4 = −1), when the meeting point is drawn as the unordered races' are.
    pub meeting: bool,
    /// Paint (20): each checkpoint's look (+0x78, `paint::LOOK_*`).
    pub looks: Vec<usize>,
}

/// FUN_00282610 (paint's map checkpoints): the icon colour by the checkpoint's look: 7 red, 8 blue, 9 green, else
/// white.
pub fn paint_icon_color(look: usize) -> [f32; 4] {
    match look {
        7 => [1.0, 0.0, 0.0, 1.0],
        8 => [0.0, 0.0, 1.0, 1.0],
        9 => [0.0, 1.0, 0.0, 1.0],
        _ => [1.0, 1.0, 1.0, 1.0],
    }
}

/// A checkpoint icon's foreground colour slot (map.hudmapsharedalltypes +0x380 + 0x10·slot).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckpointColor {
    Active,
    /// Only for the other checkpoints FUN_0027FED0 draws with a3 ≠ 0 (not the local map).
    Inactive,
    Last,
    LastLap,
    SecondNext,
}

/// FUN_0027FED0 as the local map calls it (a3 = 0): the icons to draw, in order, as (checkpoint, colour, pulsing).
///
/// Ordered races (FUN_004B9ED0's types but 21 / 22: 7, 8, 9, 19) draw the second-next checkpoint (next + 1; on the
/// last lap or a single-lap race only while it exists, else modulo the count; SecondNext, or the last-checkpoint
/// colour when it is the lap's last) and then the next one (Active, or the last-checkpoint colour), whose alpha
/// pulses. Unordered races (FUN_004B9F08: 4..6) and types 16 / 18 draw every unpassed checkpoint, Active but the
/// last; so does type 13 while race +0x12C4 is −1 (`meeting`). The last-checkpoint colour is Last with fewer than
/// two laps remaining, LastLap otherwise. Type 20 draws through FUN_00282610 instead (`paint_icon_color`).
pub fn checkpoint_icons(m: &MapCheckpoints) -> Vec<(usize, CheckpointColor, bool)> {
    checkpoint_pass(m, false)
}

fn checkpoint_pass(m: &MapCheckpoints, global: bool) -> Vec<(usize, CheckpointColor, bool)> {
    use CheckpointColor::*;
    let n = m.positions.len();
    let mut out = Vec::new();
    if n == 0 || m.finished {
        return out;
    }
    let last = if m.laps_left < 2 { Last } else { LastLap };
    if matches!(m.race_type, 7 | 8 | 9 | 19) {
        let Some(next) = m.next else { return out };
        let second = if m.laps_left < 2 { Some(next + 1).filter(|&s| s < n) } else { Some((next + 1) % n) };
        // FUN_0027FED0, 0x280144..0x280228: a3=1 adds unpassed checkpoints before the highlighted pair.
        if global {
            for k in 0..n {
                if k == next % n || Some(k) == second || (k < 64 && m.passed & (1 << k) != 0) {
                    continue;
                }
                out.push((k, if k + 1 == n { last } else { Inactive }, false));
            }
        }
        if let Some(s) = second {
            out.push((s, if next + 2 == n { last } else { SecondNext }, false));
        }
        out.push((next % n, if next + 1 == n { last } else { Active }, true));
    } else if matches!(m.race_type, 4..=6 | 16 | 18) || (m.race_type == 13 && m.meeting) {
        for k in 0..n {
            if k < 64 && m.passed & (1 << k) != 0 {
                continue;
            }
            out.push((k, if k + 1 == n { last } else { Active }, false));
        }
    }
    out
}

impl LocalMap {
    fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, slot: Slot, hud_color: [f32; 4]) -> Result<LocalMap> {
        let dir = tune_dir.join("hud").join("dynamic");
        let tune = |f: &str| Tune::load(dir.join(f)).with_context(|| format!("hud tune {f}"));
        let hud = tune(&slot.hud())?;
        let inst = tune(&slot.inst("map", "hudmaplocal"))?;
        let shared = tune("map.hudmaplocalshared")?;
        let (ax, ay) = anchor(&hud, "localMap", slot);
        let v = |t: &Tune, k: &str, n: usize, d: f32| -> Vec<f32> {
            let mut v: Vec<f32> = t.get(k).map(|x| x.iter().map(|y| y.parse().unwrap_or(d)).collect()).unwrap_or_default();
            v.resize(n, d);
            v
        };
        let read = |png: &str| -> Result<image::RgbaImage> {
            let path = hud_dir.join(format!("{png}.png"));
            Ok(crate::data::open_image(mc3_assets::overlay::resolve(&path)).with_context(|| format!("reading {}", path.display()))?.to_rgba8())
        };
        let mut damage_img = read("hud_map_damage")?;
        tint_green(&mut damage_img, hud_color);
        let (dw, dh) = damage_img.dimensions();
        let td = |k: &str| shared.f32(&format!("TexData.{k}"), 0.0);
        let (sw, sh) = (td("Segment_Witdth"), td("Segment_Height"));
        // The mask segment (Segment_Mask_X/Y, here 127/255) runs past the texture edge; the GS repeats the texture,
        // so its texels are taken with wrap-around into a texture of their own.
        let (mx, my) = (td("Segment_Mask_X") as i64, td("Segment_Mask_Y") as i64);
        let mut mask_img = image::RgbaImage::new(sw as u32, sh as u32);
        for y in 0..sh as i64 {
            for x in 0..sw as i64 {
                let px = *damage_img.get_pixel(((mx + x).rem_euclid(dw as i64)) as u32, ((my + y).rem_euclid(dh as i64)) as u32);
                mask_img.put_pixel(x as u32, y as u32, px);
            }
        }
        let damage = ui.add_texture_sampled(device, queue, dw, dh, &damage_img, UiSampling::TEX);
        let mask = ui.add_texture_sampled(device, queue, sw as u32, sh as u32, &mask_img, UiSampling::CUT);
        let mut maps = Vec::new();
        for city in ["sd", "atlanta", "detroit", "tokyo"] {
            if let Ok(img) = read(&format!("hud_map_{city}")) {
                let (w, h) = img.dimensions();
                maps.push((city.to_owned(), ui.add_texture_sampled(device, queue, w, h, &img, UiSampling::TEX)));
            }
        }
        let pivot = v(&inst, "MapPivotShift", 2, 0.0);
        let all = tune("map.hudmapsharedalltypes")?;
        let pc = v(&all, "PlayerColor", 4, 1.0);
        let oc = v(&all, "RacerOutlineColor", 4, 1.0);
        let opp = v(&all, "OpponentColor", 4, 1.0);
        let cop2 = v(&all, "CopColor2", 4, 1.0);
        let red = v(&all, "TeamRedIconColor", 4, 1.0);
        let blue = v(&all, "TeamBlueIconColor", 4, 1.0);
        let c4 = |k: &str| {
            let c = v(&all, k, 4, 1.0);
            [c[0], c[1], c[2], c[3]]
        };
        let tex = |k: &str| all.f32(&format!("CheckpointTexDef.{k}"), 0.0);
        // FUN_002835E8: u from Left to Left + Width, v from Bottom to Bottom + Height, in 1/256 units.
        let cp_uv = [tex("Left") / 256.0, tex("Bottom") / 256.0, (tex("Left") + tex("Width")) / 256.0, (tex("Bottom") + tex("Height")) / 256.0];
        let ftex = |k: &str| all.f32(&format!("FlagTexDef.{k}"), 0.0);
        let flag_uv = [ftex("Left") / 256.0, ftex("Bottom") / 256.0, (ftex("Left") + ftex("Width")) / 256.0, (ftex("Bottom") + ftex("Height")) / 256.0];
        let bg = v(&shared, "BackgoundColor", 3, 0.0);
        let bc = v(&shared, "RegularBorderColor", 4, 1.0);
        let border = |k: &str| {
            let c = v(&shared, k, 4, 1.0);
            [c[0], c[1], c[2], c[3]]
        };
        Ok(LocalMap {
            pos: (ax + inst.f32("PosX", 0.0), ay + inst.f32("PosY", 0.0)),
            size: inst.f32("MapScreenSize", 128.0),
            pivot: (pivot[0], pivot[1]),
            zoom_auto: (shared.f32("MapZoomAutoClose", 1.0), shared.f32("MapZoomAutoFar", 1.0)),
            thresholds: (shared.f32("LowerZoomThreshold", 0.0), shared.f32("UpperZoomThreshold", 1.0)),
            smoothing: shared.f32("AutoZoomSmoothing", 0.0),
            background: [bg[0], bg[1], bg[2]],
            border_color: [bc[0], bc[1], bc[2], bc[3]],
            border_warning: [border("CopWarningBorderColor1"), border("CopWarningBorderColor2")],
            border_blink: shared.f32("CopWarningBlinkSpeedModifier", 0.0),
            border_teams: [border("TeamRedBorderColor"), border("TeamBlueBorderColor")],
            border_scale: shared.f32("BorderScale", 1.0),
            border_radius: shared.f32("BorderRadius", 0.0),
            seg: (sw, sh),
            border_xy: (td("Segment_Border_X"), td("Segment_Border_Y")),
            damage,
            damage_size: (dw as f32, dh as f32),
            mask,
            white: ui.white(),
            maps,
            zoom: std::cell::Cell::new(shared.f32("MapZoomAutoClose", 1.0)),
            player_zoom: shared.f32("PlayerTriangleZoom", 1.0),
            outline_mult: all.f32("RacerIconBkgZoomMultiplier", 1.0),
            player_color: [pc[0], pc[1], pc[2], pc[3]],
            outline_color: [oc[0], oc[1], oc[2], oc[3]],
            triangle_zoom: shared.f32("TriangleZoom", 1.0),
            opponent_color: [opp[0], opp[1], opp[2], opp[3]],
            team_colors: [[red[0], red[1], red[2], red[3]], [blue[0], blue[1], blue[2], blue[3]]],
            cop_color: [cop2[0], cop2[1], cop2[2], cop2[3]],
            circle_zoom: shared.f32("CircleZoom", 1.0),
            cp_bkg_mult: all.f32("CheckpointIconBkgZoomMultiplier", 1.0),
            cp_blink: all.f32("ActiveCheckpointBlinkSpeedModifier", 0.0),
            // The tune keys are spelt "Checkoint" in the data.
            event_colors: [
                ["GarageColor", "GarageColorSelected"], ["FillerColor", "FillerColorSelected"],
                ["TournTypeRestColor", "TournTypeRestColorSelected"], ["TournColor", "TournColorSelected"],
                ["CruisingHookColor", "CruisingHookColorSelected"], ["MoverColor", "MoverColorSelected"], ["TokyoRaceColor", "TokyoRaceSelectedColor"],
                ["nonCurrentSQ", "nonCurrentSQSelected"], ["TournTypeRestColorWrongCar", "TournTypeRestColorWrongCarSelected"],
                ["TournClassRestColor", "TournClassRestColorSelected"], ["TournClassRestColorWrongCar", "TournClassRestColorWrongCarSelected"],
                ["CultureClassColor", "CultureClassColorSel"], ["SUVClassColor", "SUVClassColorSel"],
                ["PerfClassColor", "PerfClassColorSel"], ["LuxuryClassColor", "LuxuryClassColorSel"],
                ["MuscleClassColor", "MuscleClassColorSel"], ["ChopperClassColor", "ChopperClassColorSel"],
                ["SportBikeColor", "SportBikeColorSel"],
            ].map(|keys| keys.map(c4)),
            cp_colors: [c4("ActiveCheckointColor"), c4("InactiveCheckointColor"), c4("LastCheckpointColor"), c4("LastLapCheckpointColor"), c4("SecondNextCheckointColor")],
            cp_bkg: [c4("RegularHeightBkgColor"), c4("DifferentHeightBkgColor")],
            cp_uv,
            flag_zoom: shared.f32("FlagZoom", 1.0),
            flag_blink: all.f32("FlagBlinkSpeedModifier", 0.0),
            flag_color: c4("FlagColor"),
            flag_uv,
        })
    }

    /// FUN_00286D78: the border ring's colour; the team and tag colours keep RegularBorderColor's alpha.
    fn border(&self, car: &HudInput) -> [f32; 4] {
        let plain = |c: [f32; 3]| [c[0], c[1], c[2], self.border_color[3]];
        match car.map_border {
            None => self.border_color,
            Some(MapBorder::Tint(c)) => plain(c),
            Some(MapBorder::Team(red)) => {
                let c = self.border_teams[if red { 0 } else { 1 }];
                plain([c[0], c[1], c[2]])
            }
            Some(MapBorder::Warning) => {
                let f = (car.clock * self.border_blink).sin().abs();
                let [a, b] = self.border_warning;
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
            }
        }
    }

    fn draw(&self, sx: f32, sy: f32, car: &HudInput, out: &mut Vec<Sprite>) {
        let Some(rect) = city_rect(&car.city, car.city_bounds) else { return };
        let Some(map) = self.maps.iter().find(|(c, _)| *c == car.city).map(|(_, t)| *t) else { return };
        // Auto zoom (map zoom mode 3; GU-21): f = clamp((mph - Lower) / (Upper - Lower), 0, 1), then smoothed.
        let (lo, hi) = self.thresholds;
        let f = ((car.speed * 2.237 - lo) / (hi - lo)).clamp(0.0, 1.0);
        let target = self.zoom_auto.1 * f + self.zoom_auto.0 * (1.0 - f);
        // The game applies zoom = target·(1 − s) + zoom·s once per 1/60 s draw; s^(60·dt) gives the same
        // convergence at any frame rate (and exactly that at 60 fps) (PC-02).
        let s = if 0.0 < car.dt { self.smoothing.powf(car.dt * 60.0) } else { self.smoothing };
        if car.map_zoom_reset {
            self.zoom.set(self.zoom_auto.0);
        }
        let zoom = target * (1.0 - s) + self.zoom.get() * s;
        self.zoom.set(zoom);
        // The view's heading (FUN_002868C8): the car's forward, or (0, 1) with the rotation option off.
        let (fx, fz) = if car.north_up { (0.0, 1.0) } else { car.forward };
        let r = self.size * 0.5;
        let (cx, cy) = (self.pos.0 + r, self.pos.1 + r);
        // The map viewport's orthographic projection FUN_00531418(left −s/2, right s/2, top s/2, bottom −s/2) and the
        // viewport's negative y scale make view +y point down the screen.
        let to_screen = |x: f32, y: f32| [(cx + x) * sx, (cy + y) * sy];
        // FUN_0052E5E0 transform for the border and mask: rows (fz, -fx), (fx, fz), translation = MapPivotShift.
        let local = |lx: f32, ly: f32| to_screen(lx * fz + ly * fx + self.pivot.0, -lx * fx + ly * fz + self.pivot.1);
        // Mask UVs for a frame point (inverse of `local`, then the mask quad's UVs: top row first).
        let mask_uv = |p: [f32; 2]| {
            let (x, y) = (p[0] / sx - cx - self.pivot.0, p[1] / sy - cy - self.pivot.1);
            let (lx, ly) = (x * fz - y * fx, x * fx + y * fz);
            [(lx + r) / (2.0 * r), (r - ly) / (2.0 * r)]
        };
        // 1. Border ring: half size MapScreenSize·BorderScale/2, normal blend.
        let hb = self.size * self.border_scale * 0.5;
        let (bx, by) = self.border_xy;
        let (tw, th) = self.damage_size;
        let (w, h) = self.seg;
        out.push(Sprite {
            texture: self.damage,
            dst: [0.0; 4],
            uv: [bx / tw, by / th, (bx + w) / tw, (by + h) / th],
            color: self.border(car),
            corners: Some([local(-hb, hb), local(hb, hb), local(-hb, -hb), local(hb, -hb)]),
            mask: None,
        });
        // 2. Background inside the mask (FUN_0052A6B8 with BackgoundColor, ALPHA_1 mode 9).
        let quad = [to_screen(-r, r), to_screen(r, r), to_screen(-r, -r), to_screen(r, -r)];
        out.push(Sprite {
            texture: self.white,
            dst: [0.0; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [self.background[0], self.background[1], self.background[2], 1.0],
            corners: Some(quad),
            mask: Some(Mask { texture: self.mask, uv: quad.map(mask_uv), dest_alpha: true, additive: false, corner_uv: None }),
        });
        // 3. The city map texture as a world quad at y = 0 (FUN_0027D3F8), seen through the view of FUN_002868C8:
        //    x = zoom·(fz·sW·dx - fx·sD·dz), y = zoom·(fx·sW·dx + fz·sD·dz), sW = size/width, sD = size/depth.
        let [x0, x1, z0, z1] = rect;
        let (s_w, s_d) = (self.size / (x1 - x0), self.size / (z1 - z0));
        let view = |x: f32, z: f32| {
            let (dx, dz) = (x - car.position.0, z - car.position.1);
            to_screen(zoom * (fz * s_w * dx - fx * s_d * dz), zoom * (fx * s_w * dx + fz * s_d * dz))
        };
        // Corner UVs as FUN_0027D3F8: (x0, z1) → (0, 0), (x1, z1) → (1, 0), (x0, z0) → (0, 1), (x1, z0) → (1, 1).
        let corners = [view(x0, z1), view(x1, z1), view(x0, z0), view(x1, z0)];
        out.push(Sprite {
            texture: map,
            dst: [0.0; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0; 4],
            corners: Some(corners),
            mask: Some(Mask { texture: self.mask, uv: corners.map(mask_uv), dest_alpha: true, additive: false, corner_uv: None }),
        });
        // FUN_00282E68, tag: the discs round the it car. The blend is still the map's (preset 9, by the mask's alpha
        // alone), so they cover the map.
        for (radius, color) in car.tag_it.iter().flat_map(|_| TAG_DISCS) {
            let (x, z) = car.tag_it.unwrap_or_default();
            for q in disc_quads(x, z, radius) {
                let corners = q.map(|(x, z)| view(x, z));
                let uv = corners.map(mask_uv);
                out.push(Sprite { texture: self.white, dst: [0.0; 4], uv: [0.0, 0.0, 1.0, 1.0], color, corners: Some(corners), mask: Some(Mask { texture: self.mask, uv, dest_alpha: true, additive: false, corner_uv: None }) });
            }
        }
        // 4. The racers (FUN_0027F208, before the player's icon): each opponent's triangle in its own frame, at
        //    TriangleZoom (vt+0x84): the outline (RacerOutlineColor, × RacerIconBkgZoomMultiplier) then OpponentColor,
        //    normal blend (FUN_0052ECB8(0, 0x80)). A racer outside the map is moved onto its edge (vt+0x9C,
        //    FUN_00286B48).
        // vt+0x9C (FUN_00286B48): with d = point − the player's car and the view record (FUN_002854F0: width W, depth
        // D), a point with dx² + (dz·W/D)² ≥ ρ², ρ = BorderRadius · (MapScreenSize / Segment_Witdth) · (W /
        // MapScreenSize) / zoom, is moved onto that ellipse. Through the view (x ∝ zoom·size·dx/W, y ∝ zoom·size·dz/D)
        // that is the circle of radius size · BorderRadius / Segment_Witdth around the car's map position.
        let edge = if 0.0 < self.seg.0 { self.size * self.border_radius / self.seg.0 } else { r };
        let on_map = |x: f32, z: f32| {
            let c = view(x, z);
            let (dx, dy) = (c[0] / sx - cx, c[1] / sy - cy);
            let (px, py) = (dx - self.pivot.0, dy - self.pivot.1);
            let d = (px * px + py * py).sqrt();
            if edge <= d { (self.pivot.0 + px * edge / d, self.pivot.1 + py * edge / d) } else { (dx, dy) }
        };
        for (i, &(pos, rear, cop)) in car.opponents.iter().enumerate() {
            let fill = match car.opponent_teams.get(i).copied().flatten() {
                Some(true) => self.team_colors[0],
                Some(false) => self.team_colors[1],
                None => self.opponent_color,
            };
            // A pursuing cop: FUN_00283148 straight from its matrix (TriangleZoom, CopColor2), no outline and not moved
            // onto the map's edge (that is FUN_0027F708's clamped path, vt+0x9C).
            let (dx, dy) = if cop {
                let c = view(pos.0, pos.1);
                (c[0] / sx - cx, c[1] / sy - cy)
            } else {
                on_map(pos.0, pos.1)
            };
            // The car's rear (+Z row) in the map's frame; the tip points the other way.
            let back = (fz * rear.0 - fx * rear.1, fx * rear.0 + fz * rear.1);
            let side = (back.1, -back.0);
            let passes: &[(f32, [f32; 4])] = if cop { &[(self.triangle_zoom, self.cop_color)] } else { &[(self.triangle_zoom * self.outline_mult, self.outline_color), (self.triangle_zoom, fill)] };
            for &(scale, color) in passes {
                let p = |a: f32, b: f32| to_screen(dx + (a * side.0 + b * back.0) * scale, dy + (a * side.1 + b * back.1) * scale);
                let tip = p(0.0, -1.1);
                out.push(Sprite { texture: self.white, dst: [0.0; 4], uv: [0.0, 0.0, 1.0, 1.0], color, corners: Some([tip, tip, p(-0.7, 1.1), p(0.7, 1.1)]), mask: None });
            }
        }
        // 5. The checkpoints (FUN_0027FED0, after the racers): per icon FUN_00283048 draws the background quad
        //    (× CheckpointIconBkgZoomMultiplier, RegularHeightBkgColor or DifferentHeightBkgColor) then the icon, both
        //    the CheckpointTexDef cell on a world-aligned square of half size CircleZoom · 1.5 frame pixels
        //    (FUN_002835E8; scaled isotropically, GU-56), normal blend. The next checkpoint's colours (both quads)
        //    have their alpha × |sin(t · ActiveCheckpointBlinkSpeedModifier)| · 0.5 + 0.5, t the system clock
        //    (+0x160, seconds).
        if let Some(cps) = &car.checkpoints {
            let pulse = (car.system_clock * self.cp_blink).sin().abs() * 0.5 + 0.5;
            // Paint (FUN_00282610, after the racer's finished test at 0x2805B0): every checkpoint not in the racer's
            // passed bits, coloured by its look, no pulse.
            let icons: Vec<(usize, [f32; 4], bool)> = if cps.race_type == 20 {
                if cps.finished {
                    Vec::new()
                } else {
                    (0..cps.positions.len()).filter(|&k| k >= 64 || cps.passed & (1 << k) == 0).map(|k| (k, paint_icon_color(cps.looks.get(k).copied().unwrap_or(9)), false)).collect()
                }
            } else {
                checkpoint_icons(cps).into_iter().map(|(k, slot, blink)| (k, self.cp_colors[slot as usize], blink)).collect()
            };
            for (k, mut fg, blink) in icons {
                let (x, z) = cps.positions[k];
                let (dx, dy) = on_map(x, z);
                let mut bkg = self.cp_bkg[cps.different.get(k).copied().unwrap_or(false) as usize];
                if blink {
                    bkg[3] *= pulse;
                    fg[3] *= pulse;
                }
                let base = self.circle_zoom * 1.5;
                for (half, color) in [(base * self.cp_bkg_mult, bkg), (base, fg)] {
                    // World offset (ox, oz) on the map: the view's heading rotation.
                    let p = |ox: f32, oz: f32| to_screen(dx + (fz * ox - fx * oz) * half, dy + (fx * ox + fz * oz) * half);
                    // Strip (1, −1), (1, 1), (−1, −1), (−1, 1) with u Right / Left, v Bottom + Height / Bottom.
                    out.push(Sprite { texture: self.damage, dst: [0.0; 4], uv: self.cp_uv, color, corners: Some([p(-1.0, 1.0), p(1.0, 1.0), p(-1.0, -1.0), p(1.0, -1.0)]), mask: None });
                }
            }
        }
        // GU-166: interim destination marker in the location pass. Use the active
        // checkpoint pulse and FUN_00286B48 edge clamp until location art is verified.
        if let Some(target) = car.nav_target.filter(|p| p.is_finite()) {
            let (dx, dy) = on_map(target.x, target.z);
            let pulse = (car.system_clock * self.cp_blink).sin().abs() * 0.5 + 0.5;
            let base = self.circle_zoom * 1.5;
            for (half, mut color) in [(base * self.cp_bkg_mult, self.cp_bkg[0]), (base, self.cp_colors[CheckpointColor::Active as usize])] {
                color[3] *= pulse;
                let p = |ox: f32, oz: f32| to_screen(dx + (fz * ox - fx * oz) * half, dy + (fx * ox + fz * oz) * half);
                out.push(Sprite { texture: self.damage, dst: [0.; 4], uv: self.cp_uv, color, corners: Some([p(-1., 1.), p(1., 1.), p(-1., -1.), p(1., -1.)]), mask: None });
            }
        }
        // The flags (FUN_00282A10, after the checkpoints and the location passes 3): each base as a checkpoint icon
        // (FUN_00283048: CircleZoom, the background RegularHeightBkgColor, the icon LastCheckpointColor with its
        // alpha pulsing, CheckpointTexDef), then each flag on the ground (FUN_00282828 → FUN_002835E8 without a
        // background: FlagZoom, FlagTexDef, the FlagColor-to-Active blend); both moved onto the map's edge
        // (vt+0x9C). The flag's matrix takes the view's heading (fx, fz) as its z row, so its square stays upright
        // on screen.
        if let Some(c) = &car.ctf_map {
            let base = self.circle_zoom * 1.5;
            // One base: LastCheckpointColor pulsing; two: TeamRedIconColor / TeamBlueIconColor.
            for &(x, z, k) in &c.bases {
                let fg = match k {
                    1 | 2 => self.team_colors[k - 1],
                    _ => ctf_base_color(self.cp_colors[CheckpointColor::Last as usize], self.flag_blink, car.clock),
                };
                let (dx, dy) = on_map(x, z);
                for (half, color) in [(base * self.cp_bkg_mult, self.cp_bkg[0]), (base, fg)] {
                    let p = |ox: f32, oz: f32| to_screen(dx + (fz * ox - fx * oz) * half, dy + (fx * ox + fz * oz) * half);
                    out.push(Sprite { texture: self.damage, dst: [0.0; 4], uv: self.cp_uv, color, corners: Some([p(-1.0, 1.0), p(1.0, 1.0), p(-1.0, -1.0), p(1.0, -1.0)]), mask: None });
                }
            }
            let half = self.flag_zoom * 1.5;
            for &(x, z, k) in &c.flags {
                let from = if k == 1 || k == 2 { self.team_colors[k - 1] } else { self.flag_color };
                let color = ctf_flag_color(from, self.cp_colors[CheckpointColor::Active as usize], self.flag_blink, car.clock);
                let (dx, dy) = on_map(x, z);
                let p = |a: f32, b: f32| to_screen(dx + a * half, dy + b * half);
                out.push(Sprite { texture: self.damage, dst: [0.0; 4], uv: self.flag_uv, color, corners: Some([p(-1.0, 1.0), p(1.0, 1.0), p(-1.0, -1.0), p(1.0, -1.0)]), mask: None });
            }
        }
        // 6. The player's icon (FUN_0027F160 → FUN_0027F708 → FUN_00283148): an untextured triangle in the car's
        //    frame, (0, 0, −1.1), (∓0.7, 0, 1.1), scaled so it is `scale` frame pixels per unit whatever the zoom:
        //    first the outline (RacerOutlineColor, PlayerTriangleZoom × RacerIconBkgZoomMultiplier), then the icon
        //    (PlayerColor, PlayerTriangleZoom). Through the view it points up heading-up, and turns with the car
        //    north-up.
        let back = (fz * car.forward.0 - fx * car.forward.1, fx * car.forward.0 + fz * car.forward.1);
        let side = (back.1, -back.0);
        for (scale, color) in [(self.player_zoom * self.outline_mult, self.outline_color), (self.player_zoom, self.player_color)] {
            let p = |a: f32, b: f32| to_screen((a * side.0 + b * back.0) * scale, (a * side.1 + b * back.1) * scale);
            let tip = p(0.0, -1.1);
            out.push(Sprite {
                texture: self.white,
                dst: [0.0; 4],
                uv: [0.0, 0.0, 1.0, 1.0],
                color,
                // A triangle as a quad with two corners at the tip.
                corners: Some([tip, tip, p(-0.7, 1.1), p(0.7, 1.1)]),
                mask: None,
            });
        }
    }
}

/// Car values the HUD shows.
/// The vehicle classes in the order of the executable's name table 0x619A40 (FUN_004B1430 maps `Class` names to
/// these indices; FUN_004B21C0 tests index 6, `sportbike`).
pub const VEHICLE_CLASSES: [&str; 11] = ["culture", "suv", "performance", "luxury", "muscle", "chopper", "sportbike", "dirtbike", "atv", "copcar", "copbike"];

/// The vehicle table DAT_006E0170 (0x1C per car, count DAT_006E0174): the `Vehicle` blocks' names in
/// `vehicle.lst` order (read live over PINE 2026-12-06: 94 cars, `vp_eclipse_04` first, `vp_d_tokyo_cop_01` last), the
/// car indices of FUN_004B2A90.
pub fn vehicle_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_vehicle = false;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("Vehicle"), None) => in_vehicle = true,
            (Some("Manufacturer"), None) => in_vehicle = false,
            (Some("Name"), Some(n)) if in_vehicle => {
                out.push(n.to_ascii_lowercase());
                in_vehicle = false;
            }
            _ => {}
        }
    }
    out
}

/// `tune/vehicle/vehicle.lst` `Vehicle { Name … Class … }` blocks → vehicle name (lower case) → class index.
pub fn vehicle_classes(text: &str) -> std::collections::HashMap<String, usize> {
    let mut out = std::collections::HashMap::new();
    let (mut in_vehicle, mut name) = (false, None::<String>);
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("Vehicle"), None) => (in_vehicle, name) = (true, None),
            (Some("Manufacturer"), None) => in_vehicle = false,
            (Some("Name"), Some(n)) if in_vehicle => name = Some(n.to_ascii_lowercase()),
            (Some("Class"), Some(c)) if in_vehicle => {
                if let (Some(n), Some(i)) = (&name, VEHICLE_CLASSES.iter().position(|k| k.eq_ignore_ascii_case(c))) {
                    out.insert(n.clone(), i);
                }
            }
            _ => {}
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct HudInput {
    /// The HUD manager draw's gate (FUN_002721E8, hud.md "When"): `elements_hidden` skips the arrow and every element
    /// (paused, or race state 1, 2, 7..11); `splashes_hidden` is FUN_00296390's draw flag clear (paused, states 7..11).
    pub elements_hidden: bool,
    pub splashes_hidden: bool,
    /// The HUD reset FUN_00272690 ran (the lost follower): the local map's vt+0x34 FUN_00286840 sets the zoom +0x44
    /// to the shared tune's value for the map zoom mode (+0x10 `MapZoomClose`, +0x14 `MapMedium`, +0x18
    /// `MapZoomFar`, +0x1C `MapZoomAutoClose`), so for the port's auto mode `MapZoomAutoClose`.
    pub map_zoom_reset: bool,
    /// car +0xB0 (m/s).
    pub speed: f32,
    /// The transmission's High design speed (mph): picks the speedometer dial.
    pub trans_high: f32,
    /// Engine ω and ωmax (rad/s; engine +0x08 / +0x40).
    pub omega: f32,
    pub omega_max: f32,
    /// Transmission gear index (+0x14).
    pub gear: i32,
    /// Car position (x, z) and forward direction (x, z), and the city file prefix ("atlanta", ...).
    pub position: (f32, f32),
    pub forward: (f32, f32),
    /// The mini map rotation option off (options +0x2B0 ≠ 0, the `minimap_rotation` setting): FUN_002868C8 takes
    /// (0, 1) for the view's heading instead of the car's, so the map keeps north up and the player's icon turns.
    pub north_up: bool,
    /// The opponent racers on the map, in the racer list's order: position (x, z), rear direction (+Z row, x, z) and
    /// whether it is a cop in pursuit (drawn as FUN_00283148's bare triangle in CopColor2).
    pub opponents: Vec<((f32, f32), (f32, f32), bool)>,
    /// The racers' team colours, by `opponents` index: Some(true) TeamRedIconColor (+0x70, team 1), Some(false)
    /// TeamBlueIconColor (+0x80), none OpponentColor (FUN_0027F208 for types 10, 11, 15, 20 with session +0x24;
    /// FUN_0027E7A8 with FUN_004BE048 and +0x24).
    pub opponent_teams: Vec<Option<bool>>,
    /// The race's checkpoints and the player's progress, while racing.
    pub checkpoints: Option<MapCheckpoints>,
    /// Current cruise destination (SetAsTarget via FUN_0026DF08).
    pub nav_target: Option<glam::Vec3>,
    /// Capture the flag / trial / bomb tag: the bases and the flags on the ground for the local map.
    pub ctf_map: Option<CtfMap>,
    /// The player's holder +0x31: carrying the flag (capture the flag / trial / bomb tag) or it (tag).
    pub carrying: bool,
    /// The player's held powerup type and their shot's, or else their effect's (16 none); `None` without holders.
    pub powerup: Option<(u32, u32)>,
    /// With a team session: 1 / 2 while the player carries capture the flag's flag 1 / 2 (race +0x132C / +0x1330).
    pub flag_team: u8,
    /// The local map border's colour when it is not RegularBorderColor.
    pub map_border: Option<MapBorder>,
    /// Tag: where the it car is (x, z), unless it is under Stealth.
    pub tag_it: Option<(f32, f32)>,
    /// The race timer / clock values, while racing.
    pub race_times: Option<RaceTimes>,
    /// Every HUD splash queued this race, in order.
    pub splashes: Vec<SplashEvent>,
    /// The queue times of the announcements (splash 28) that start the map prompt (`MapPrompt`).
    pub map_prompts: Vec<f32>,
    /// The rear-view mirror's view, when it is shown.
    pub mirror: Option<MirrorInput>,
    pub city: String,
    /// The city scene's bounds (`Scene::city_bounds`), Tokyo's map rectangle.
    pub city_bounds: Option<[f32; 6]>,
    /// The car's vehicle name (`vp_350z_04`), for its class in `vehicle.lst`.
    pub vehicle: String,
    /// Seconds since the last HUD draw (the game draws at 60 Hz; per-draw smoothing is scaled to it).
    pub dt: f32,
    /// The car's damage fraction (damage object +0x24 / vehDamage MaxDamage) and the game clock, for the damage meter.
    pub damage: f32,
    pub clock: f32,
    /// The system clock (DAT_00618CB4 +0x160, FUN_0041EBA8): real seconds since boot, the ms counter FUN_00398C30 / 1000
    /// summed by FUN_0041E3B0; unlike the game clock it runs through pauses and time warps.
    pub system_clock: f32,
    /// The nitro (car +0x180) and the HUD colour (FUN_00271E30: the carcfg's `HudColor`).
    pub nitro: NitroHud,
    /// The slipstream turbo (car +0x184) for its bar.
    pub turbo: TurboHud,
    pub hud_color: [f32; 4],
    pub ability: AbilityHud,
}

pub struct Hud {
    speedometer: Option<Gauge>,
    tachometer: Option<Gauge>,
    /// Vehicle name → class index (`tune/vehicle/vehicle.lst`).
    classes: std::collections::HashMap<String, usize>,
    gear: Option<Gear>,
    local_map: Option<LocalMap>,
    global_icons: Option<Tune>,
    nav_icons: Option<NavIcons>,
    /// The global map's square (x, y, size) in frame pixels (`map_<players>_..hudmapglobal`, HUD anchor `globalMap`).
    global_view: Option<[f32; 3]>,
    race_text: Option<RaceText>,
    mirror: Option<Mirror>,
    splashes: Splashes,
    map_prompt: Option<MapPrompt>,
    damage_ring: Option<DamageRing>,
    nitro_bar: Option<NitroBar>,
    turbo_bar: Option<TurboBar>,
    zone_bar: Option<ZoneBar>,
    flag: Option<FlagHud>,
    powerup: Option<PowerupHud>,
    /// Spread the frame over the whole window instead of keeping its 4:3 proportions (`hud_aspect` "stretch").
    pub stretch: bool,
    /// The player and viewport this HUD belongs to.
    pub slot: Slot,
}

/// Where the 512 x 448 HUD frame goes in a `width` x `height` window: (x, y, w, h). Stretched it fills the window
/// (the PS2's 16:9 mode); otherwise it keeps the 4:3 display shape the frame has on a 4:3 TV, centred.
pub fn frame_rect(width: f32, height: f32, stretch: bool) -> (f32, f32, f32, f32) {
    if stretch || width <= 0.0 || height <= 0.0 {
        return (0.0, 0.0, width, height);
    }
    let (w, h) = if width * 3.0 > height * 4.0 { (height * 4.0 / 3.0, height) } else { (width, width * 3.0 / 4.0) };
    ((width - w) * 0.5, (height - h) * 0.5, w, h)
}

/// What the local map's border shows in place of RegularBorderColor (FUN_00286D78).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapBorder {
    /// A cop chases this player, or an enemy carries the team's own flag: blinking between CopWarningBorderColor1
    /// and 2 by |sin(clock · CopWarningBlinkSpeedModifier)|.
    Warning,
    /// The player's team: red (1), else blue.
    Team(bool),
    /// Tag (`tag::Tag::border_tint`).
    Tint([f32; 3]),
}

/// Tag's discs round the it car (FUN_00282E68), in drawing order: the radii race +0x12F0, +0x12EC, +0x12E8 (the
/// bands) with the colours +0x1330, +0x1320, +0x1310.
const TAG_DISCS: [(f32, [f32; 4]); 3] = [(120.0, [0.1, 0.8, 0.1, 0.25]), (75.0, [0.1, 0.1, 0.8, 0.33]), (30.0, [0.8, 0.1, 0.1, 0.4])];

/// FUN_002840B8's fan as three quads: the octagon with corners (±0.5, ±1) and (±1, ±0.5) times the radius, square to
/// the city whatever the car's heading.
fn disc_quads(x: f32, z: f32, radius: f32) -> [[(f32, f32); 4]; 3] {
    let p = |a: f32, b: f32| (x + a * radius, z + b * radius);
    [
        [p(-0.5, 1.0), p(0.5, 1.0), p(-1.0, 0.5), p(1.0, 0.5)],
        [p(-1.0, 0.5), p(1.0, 0.5), p(-1.0, -0.5), p(1.0, -0.5)],
        [p(-1.0, -0.5), p(1.0, -0.5), p(-0.5, -1.0), p(0.5, -1.0)],
    ]
}

// FUN_00282470 and FUN_00287FE8: the city fills the square viewport, positive Z down.
// The same world rectangle is used for the local map; the global view has no heading rotation.
fn global_point([x0, x1, z0, z1]: [f32; 4], [x, y, w, h]: [f32; 4], pos: (f32, f32)) -> (f32, f32) {
    (x + w * ((pos.0 - x0) / (x1 - x0)), y + h * ((pos.1 - z0) / (z1 - z0)))
}

/// Shared transform for the movie selection cursor and the location pass.
pub fn nav_point(car: &HudInput, viewport: [f32; 4], pos: glam::Vec3) -> Option<(f32, f32)> {
    let bounds = city_rect(&car.city, car.city_bounds)?;
    let (u, v) = global_point(bounds, viewport, (pos.x, pos.z));
    (u.is_finite() && v.is_finite()).then_some((u, v))
}

impl Hud {
    /// The career map's records (FUN_002885F8 on the map element, vtable 0x625E18): the open races first
    /// (FUN_00280648), then the tournaments, garages and movers (FUN_0027D768), the destination last (FUN_002813A8).
    /// The destination pulses: colour and size from the plain to the `…Selected` / `…Max` values by
    /// f = sin(t · ActiveCheckpointBlinkSpeedModifier) · 0.5 + 0.5 (FUN_0028A190 / FUN_0028A200), t the system clock.
    /// City races are checkpoint circles at FillerScale, a hookman's race his triangle at CruisingHookScale, Tokyo's
    /// races before `TokyoRacesComplete` `icon_diamond` and club races `icon_star` at SideQuestZoom, tournaments
    /// `icon_trophy`, garages `icon_garage` and movers `icon_warehouse` at their scales (FUN_00283A98: a world-aligned
    /// square of half size 1.5 · scale, normal blend).
    #[allow(clippy::too_many_arguments)]
    pub fn nav_events(&self, car: &HudInput, viewport: [f32; 4], rect: (f32, f32, f32, f32), events: &[crate::nav_events::Event], target: Option<usize>, vehicle: Option<(i32, i32)>, out: &mut Vec<Sprite>) {
        use crate::nav_events::EventKind;
        let (Some(map), Some(icons)) = (&self.local_map, &self.nav_icons) else { return };
        let (x, y, w, h) = rect;
        let (sx, sy) = (w / FRAME_W, h / FRAME_H);
        let f = (car.system_clock * map.cp_blink).sin() * 0.5 + 0.5;
        let rank = |e: &crate::nav_events::Event| match e.kind {
            _ if e.uid.is_some() => 0,
            EventKind::Tournament => 1,
            EventKind::Garage => 2,
            _ => 3,
        };
        let mut order: Vec<usize> = (0..events.len()).filter(|&i| Some(i) != target).collect();
        order.sort_by_key(|&i| rank(&events[i]));
        order.extend(target.filter(|&i| i < events.len()));
        let (group, class) = vehicle.unwrap_or((-1, -1));
        for i in order {
            let e = &events[i];
            let Some((u, v)) = nav_point(car, viewport, e.pos) else { continue };
            let (cx, cy) = (x + w * u, y + h * v);
            let pulse = Some(i) == target;
            let mix = |[normal, selected]: [[f32; 4]; 2]| if pulse { std::array::from_fn(|k| selected[k] * f + normal[k] * (1. - f)) } else { normal };
            let size = |(lo, hi): (f32, f32)| if pulse { hi * f + lo * (1. - f) } else { lo };
            let colour = |k: usize| mix(map.event_colors[k]);
            let mut square = |texture, uv, half: f32, color| {
                out.push(Sprite::new(texture, [cx - sx * half, cy - sy * half, 2. * sx * half, 2. * sy * half], uv, color));
            };
            let icon = [0., 1., 1., 0.];
            match e.kind {
                _ if e.heading.is_some() && e.kind != EventKind::TokyoCity => {
                    let (fx, fz) = e.heading.unwrap_or((0., 1.));
                    let scale = size(icons.scales[0]);
                    for (scale, color) in [(scale * map.outline_mult, map.outline_color), (scale, colour(4))] {
                        let vertex = |a: f32, b: f32| [cx + sx * scale * (a * fz + b * fx), cy + sy * scale * (b * fz - a * fx)];
                        let tip = vertex(0.0, -1.1);
                        out.push(Sprite { texture: map.white, dst: [0.; 4], uv: [0., 0., 1., 1.], color, corners: Some([tip, tip, vertex(-0.7, 1.1), vertex(0.7, 1.1)]), mask: None });
                    }
                }
                EventKind::City | EventKind::Hookman => {
                    let half = 1.5 * size(icons.scales[1]);
                    let [l, b, r, top] = map.cp_uv;
                    square(map.damage, [l, top, r, b], half * map.cp_bkg_mult, map.cp_bkg[0]);
                    square(map.damage, [l, top, r, b], half, colour(1));
                }
                EventKind::TokyoCity => square(icons.textures[4], icon, 1.5 * size(icons.scales[5]), colour(6)),
                EventKind::Club => {
                    let k = if e.class == class && (0..7).contains(&class) { 11 + class as usize } else { 7 };
                    square(icons.textures[2], icon, 1.5 * size(icons.scales[5]), colour(k));
                }
                EventKind::Tournament => {
                    // FUN_0027D768 kinds 2..4: the car fits when both its group and its class pass.
                    let fits = (e.group == crate::tasks::ANY_GROUP || e.group == group) && (e.class == crate::tasks::ANY_CLASS || e.class == class);
                    let k = if e.class != crate::tasks::ANY_CLASS {
                        if fits { 2 } else { 8 }
                    } else if e.group != crate::tasks::ANY_GROUP {
                        if fits { 9 } else { 10 }
                    } else {
                        3
                    };
                    square(icons.textures[1], icon, 1.5 * size(icons.scales[4]), colour(k));
                }
                EventKind::Garage => square(icons.textures[0], icon, 1.5 * size(icons.scales[2]), colour(0)),
                EventKind::Mover => square(icons.textures[3], icon, 1.5 * size(icons.scales[3]), colour(5)),
            }
        }
    }

    /// FUN_002885F8 in app state 6, the race editor's map (HUD +0x1C): the city's map at opacity 0.55 (the full-screen
    /// fill before it has `BackgoundColor`'s alpha 0), then FUN_0027EED8: the working copy's checkpoints
    /// (FUN_0027EAC0, `points` with their colour index), the snapped point in the active colour blinking with the game
    /// clock, and the cursor: `ui_re_select` (`select`) at zoom 10 blending white and red with |sin(clock ·
    /// FlagBlinkSpeedModifier)|, or the triangle without the texture.
    #[allow(clippy::too_many_arguments)]
    pub fn editor_map(&self, car: &HudInput, points: &[((f32, f32), usize)], snapped: (f32, f32), cursor: (f32, f32), select: Option<UiTexture>, rect: (f32, f32, f32, f32), out: &mut Vec<Sprite>) {
        let (Some(map), Some(t), Some(bounds), Some([vx, vy, size])) = (&self.local_map, &self.global_icons, city_rect(&car.city, car.city_bounds), self.global_view) else {
            return;
        };
        // FUN_0027D3F8 draws nothing without the city's texture, and the icons need it drawn.
        let Some(city) = map.maps.iter().find(|(c, _)| *c == car.city).map(|(_, t)| *t) else { return };
        let (x, y, w, h) = rect;
        let (sx, sy) = (w / FRAME_W, h / FRAME_H);
        let view = [vx, vy, size, size];
        out.push(Sprite::new(city, [x + sx * vx, y + sy * vy, sx * size, sy * size], [0., 1., 1., 0.], [1., 1., 1., 0.55]));
        let mut quad = |pos, half: f32, texture, uv, color| {
            let (u, v) = global_point(bounds, view, pos);
            out.push(Sprite::new(texture, [x + sx * (u - half), y + sy * (v - half), 2. * sx * half, 2. * sy * half], uv, color));
        };
        let base = 1.5 * t.f32("CircleZoom", 0.0);
        let pulse = (car.clock * map.cp_blink).sin().abs() * 0.5 + 0.5;
        let [l, b, r, top] = map.cp_uv;
        for (pos, slot, alpha) in points.iter().map(|&(p, k)| (p, k, 1.0)).chain([(snapped, CheckpointColor::Active as usize, pulse)]) {
            for (half, mut color) in [(base * map.cp_bkg_mult, map.cp_bkg[0]), (base, map.cp_colors[slot])] {
                color[3] *= alpha;
                quad(pos, half, map.damage, [l, top, r, b], color);
            }
        }
        let k = (car.clock * map.flag_blink).sin().abs();
        let color = [1.0, 1.0 - k, 1.0 - k, 1.0];
        match select {
            Some(tex) => quad(cursor, 15.0, tex, [0., 1., 1., 0.], color),
            None => {
                let (u, v) = global_point(bounds, view, cursor);
                let p = |a: f32, b: f32| [x + sx * (u + 10.0 * a), y + sy * (v + 10.0 * b)];
                out.push(Sprite { texture: map.white, dst: [0.; 4], uv: [0., 0., 1., 1.], color, corners: Some([p(0., -1.1), p(0., -1.1), p(-0.7, 1.1), p(0.7, 1.1)]), mask: None });
            }
        }
    }

    /// FUN_002885F8: checkpoints before rivals, player last. The current career city is unlocked.
    pub fn career_icons(&self, car: &HudInput, viewport: [f32; 4], rect: (f32, f32, f32, f32), out: &mut Vec<Sprite>) {
        let (Some(map), Some(t), Some(bounds)) = (&self.local_map, &self.global_icons, city_rect(&car.city, car.city_bounds)) else {
            return;
        };
        let (x, y, w, h) = rect;
        let point = |pos| {
            let (u, v) = global_point(bounds, viewport, pos);
            (x + w * u, y + h * v)
        };
        let (sx, sy) = (w / FRAME_W, h / FRAME_H);
        if let Some(cps) = &car.checkpoints {
            let base = 1.5 * t.f32("CircleZoom", 0.0);
            let pulse = (car.system_clock * map.cp_blink).sin().abs() * 0.5 + 0.5;
            for (k, slot, blink) in checkpoint_pass(cps, true) {
                let (cx, cy) = point(cps.positions[k]);
                let bg = map.cp_bkg[cps.different.get(k).copied().unwrap_or(false) as usize];
                for (half, mut color) in [(base * map.cp_bkg_mult, bg), (base, map.cp_colors[slot as usize])] {
                    if blink {
                        color[3] *= pulse;
                    }
                    let (a, b) = (sx * half, sy * half);
                    let [u, v, r, s] = map.cp_uv;
                    out.push(Sprite::new(map.damage, [cx - a, cy - b, 2.0 * a, 2.0 * b], [u, s, r, v], color));
                }
            }
        }
        // FUN_00282E68, tag: the discs round the it car, here with their own alpha (blend preset 0).
        if let Some((px, pz)) = car.tag_it {
            for (radius, color) in TAG_DISCS {
                for q in disc_quads(px, pz, radius) {
                    let corners = q.map(|p| {
                        let (cx, cy) = point(p);
                        [cx, cy]
                    });
                    out.push(Sprite { texture: map.white, dst: [0.0; 4], uv: [0.0, 0.0, 1.0, 1.0], color, corners: Some(corners), mask: None });
                }
            }
        }
        // FUN_00283148 uses the same car-space triangle as the local map, with global zoom.
        let mut triangle = |pos, (fx, fz): (f32, f32), scale: f32, color| {
            let (cx, cy) = point(pos);
            let vertex = |a, b| [cx + sx * scale * (a * fz + b * fx), cy + sy * scale * (b * fz - a * fx)];
            let tip = vertex(0.0, -1.1);
            out.push(Sprite {
                texture: map.white,
                dst: [0.; 4],
                uv: [0., 0., 1., 1.],
                color,
                corners: Some([tip, tip, vertex(-0.7, 1.1), vertex(0.7, 1.1)]),
                mask: None,
            });
        };
        let zoom = t.f32("TriangleZoom", 0.0);
        for &(pos, rear, cop) in &car.opponents {
            if !cop {
                triangle(pos, rear, zoom * map.outline_mult, map.outline_color);
            }
            triangle(pos, rear, zoom, if cop { map.cop_color } else { map.opponent_color });
        }
        let player = t.f32("PlayerTriangleZoom", 0.0);
        triangle(car.position, car.forward, player * map.outline_mult, map.outline_color);
        triangle(car.position, car.forward, player, map.player_color);
    }


    /// `tune_dir`: the extracted tune folder; `hud_dir`: the exported HUD textures (`mc3de hud`).
    /// `slot`: the local player count and this HUD's viewport (`Slot::SINGLE` for one player).
    #[allow(clippy::too_many_arguments)]
    pub fn load(ui: &mut UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, tune_dir: &Path, hud_dir: &Path, fonts_dir: &Path, lang: &str, slot: Slot, hud_color: [f32; 4]) -> Hud {
        let mirror = Mirror::load(ui, device, queue, tune_dir, hud_dir, slot).map_err(|e| log::warn!("mirror: {e:#}")).ok();
        let splashes = Splashes::load(ui, device, queue, tune_dir, hud_dir, fonts_dir, lang);
        let map_prompt = MapPrompt::load(ui, device, queue, tune_dir, hud_dir, lang, slot).map_err(|e| log::warn!("map prompt: {e:#}")).ok();
        let race_text = RaceText::load(ui, device, queue, tune_dir, fonts_dir, slot).map_err(|e| log::warn!("race text: {e:#}")).ok();
        let mut load = |k: &GaugeKeys| Gauge::load(ui, device, queue, tune_dir, hud_dir, slot, k, hud_color).map_err(|e| log::warn!("{}: {e:#}", k.anchor)).ok();
        let tachometer = load(&TACHOMETER);
        let speedometer = load(&SPEEDOMETER);
        let gear = Gear::load(ui, device, queue, tune_dir, hud_dir, slot, hud_color).map_err(|e| log::warn!("gear: {e:#}")).ok();
        let local_map = LocalMap::load(ui, device, queue, tune_dir, hud_dir, slot, hud_color).map_err(|e| log::warn!("local map: {e:#}")).ok();
        let classes = mc3_assets::overlay::read_to_string(tune_dir.join("vehicle").join("vehicle.lst"))
            .map(|t| vehicle_classes(&t))
            .map_err(|e| log::warn!("vehicle.lst: {e}"))
            .unwrap_or_default();
        let damage_ring = DamageRing::load(ui, device, queue, tune_dir, hud_dir, slot).map_err(|e| log::warn!("damage meter: {e:#}")).ok();
        let nitro_bar = NitroBar::load(ui, device, queue, tune_dir, hud_dir, slot).map_err(|e| log::warn!("nitro bar: {e:#}")).ok();
        let turbo_bar = TurboBar::load(ui, device, queue, tune_dir, hud_dir, slot).map_err(|e| log::warn!("slipstream bar: {e:#}")).ok();
        let zone_bar = ZoneBar::load(ui, device, queue, tune_dir, hud_dir, slot).map_err(|e| log::warn!("zone bar: {e:#}")).ok();
        let powerup = PowerupHud::load(ui, device, queue, tune_dir, hud_dir, slot).map_err(|e| log::warn!("powerup element: {e:#}")).ok();
        let flag = FlagHud::load(ui, device, queue, tune_dir, hud_dir, slot).map_err(|e| log::warn!("flag element: {e:#}")).ok();
        let dynamic = tune_dir.join("hud").join("dynamic");
        let global_view = Tune::load(dynamic.join(slot.hud())).ok().zip(Tune::load(dynamic.join(slot.inst("map", "hudmapglobal"))).ok()).map(|(hud, t)| {
            let (ax, ay) = anchor(&hud, "globalMap", slot);
            [ax + t.f32("PosX", 0.0), ay + t.f32("PosY", 0.0), t.f32("MapScreenSize", 0.0)]
        });
        let nav_icons = NavIcons::load(ui, device, queue, tune_dir).map_err(|e| log::warn!("career map icons: {e:#}")).ok();
        Hud { speedometer, tachometer, gear, global_view, nav_icons, global_icons: Tune::load(tune_dir.join("hud/dynamic/map.hudmapglobalshared")).ok(),
            local_map, race_text, mirror, splashes, map_prompt, classes, damage_ring, nitro_bar, turbo_bar, zone_bar, flag, powerup, stretch: false, slot }
    }

    /// Sprites for a `width` x `height` window, in the HUD manager's per-frame draw order (each element's vt+0x30,
    /// called at 0x272560..0x2725E4): tachometer +0x2C, gear +0x34, speedometer +0x28, then the local map +0x18.
    /// The queue time of the announcement whose city and name the map prompt holds at `now` (FUN_0027AAF0 copies them
    /// to +0x8C / +0x88 as each announcement's splash comes up; +0x88 is freed when the prompt is back at rest,
    /// FUN_0027AF50): the latest started one while the prompt is up.
    pub fn map_prompt_holder(&self, events: &[SplashEvent], prompts: &[f32], now: f32) -> Option<f32> {
        let p = self.map_prompt.as_ref()?;
        let started: Vec<(f32, f32)> = splash_spans(events, &self.splashes.anims)
            .into_iter()
            .filter(|&(i, start, _)| events[i].index == SPLASH_ANNOUNCEMENT && prompts.contains(&events[i].at) && start <= now)
            .map(|(i, start, _)| (start, events[i].at))
            .collect();
        let starts: Vec<f32> = started.iter().map(|s| s.0).collect();
        prompt_state(&starts, p.times, now)?;
        started.iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|s| s.1)
    }

    /// Whether splash `index` is showing at `now` (its span in `splash_spans` holds it).
    pub fn splash_showing(&self, events: &[SplashEvent], index: u8, now: f32) -> bool {
        splash_spans(events, &self.splashes.anims).into_iter().any(|(i, start, end)| events[i].index == index && start <= now && now < end)
    }

    pub fn sprites(&self, width: f32, height: f32, car: HudInput) -> Vec<Sprite> {
        let mut out = Vec::new();
        let (ox, oy, fw, fh) = frame_rect(width, height, self.stretch);
        let (sx, sy) = (fw / FRAME_W, fh / FRAME_H);
        if !car.elements_hidden {
            self.element_sprites(sx, sy, &car, &mut out);
        }
        // +0x50: the splash manager.
        if !car.splashes_hidden {
            self.splashes.draw(sx, sy, &car.splashes, car.clock, self.slot, &mut out);
        }
        // +0x38: the map prompt, started as each announcement's splash comes up.
        if let Some(p) = self.map_prompt.as_ref().filter(|_| !car.elements_hidden && !car.map_prompts.is_empty()) {
            let starts: Vec<f32> = splash_spans(&car.splashes, &self.splashes.anims)
                .into_iter()
                .filter(|&(i, ..)| car.splashes[i].index == SPLASH_ANNOUNCEMENT && car.map_prompts.contains(&car.splashes[i].at))
                .map(|(_, start, _)| start)
                .collect();
            let by = prompt_slide(&starts, p.times, car.clock);
            if 0.0 < by {
                p.draw(sx, sy, by, &mut out);
            }
        }
        if ox != 0.0 || oy != 0.0 {
            for s in &mut out {
                s.dst[0] += ox;
                s.dst[1] += oy;
                if let Some(c) = &mut s.corners {
                    for p in c {
                        p[0] += ox;
                        p[1] += oy;
                    }
                }
            }
        }
        out
    }

    /// The elements before the splashes, in draw order (0x2724AC..0x2725E4).
    fn element_sprites(&self, sx: f32, sy: f32, car: &HudInput, out: &mut Vec<Sprite>) {
        // The per-frame draw starts with the damage meter (+0x3C at 0x2724AC), before +0x24 and the +0x40.. list.
        if let Some(r) = &self.damage_ring {
            r.draw(sx, sy, car.damage, car.clock, out);
        }
        // +0x24 (the rear-view mirror, drawn with the 3D views), the slipstream bar +0x40, then the nitro bar +0x44.
        if let Some(t) = &self.turbo_bar {
            t.draw(sx, sy, &car.turbo, car.hud_color, car.clock, out);
        }
        if let Some(n) = &self.nitro_bar {
            n.draw(sx, sy, &car.nitro, car.hud_color, out);
        }
        if let Some(g) = &self.tachometer {
            // FUN_00298A78: dial by max RPM ≤ 7000 → hud_tac_1, ≤ 9000 → _2, ≤ 10000 → _4, else _3 (vehicle class 6,
            // `sportbike`, forces 12000: FUN_004B21C0 on the vehicle.lst table DAT_006E0170). The needle fraction is ω/ωmax (FUN_002628F8 / FUN_00262830), unclamped.
            let sportbike = self.classes.get(&car.vehicle.to_ascii_lowercase()) == Some(&6);
            let max_rpm = if sportbike { 12000.0 } else { car.omega_max * 9.549296 };
            let i = if max_rpm <= 7000.0 { 0 } else if max_rpm <= 9000.0 { 1 } else if max_rpm <= 10000.0 { 3 } else { 2 };
            let f = if car.omega_max > 0.0 { car.omega / car.omega_max } else { 0.0 };
            g.draw(sx, sy, i, f, out);
        }
        // +0x48 / +0x4C / +0x54 / +0x58: the race timer, clock, rank display and lap counter.
        if let (Some(t), Some(r)) = (&self.race_text, &car.race_times) {
            t.draw(sx, sy, r, car.hud_color, car.dt, out);
        }
        // +0x30: the ability bar.
        if let Some(z) = &self.zone_bar {
            z.draw(sx, sy, &car.ability, car.hud_color, car.clock, out);
        }
        if let Some(g) = &self.gear {
            g.draw(sx, sy, car.gear, out);
        }
        if let Some(g) = &self.speedometer {
            // FUN_00294448: dial by High ≤ 175 / ≤ 200 / else, k = 1/175, 1/200, 1/250; f = min(speed·2.237·k, 1).
            let (i, k) = if car.trans_high <= 175.0 { (0, 1.0 / 175.0) } else if car.trans_high <= 200.0 { (1, 1.0 / 200.0) } else { (2, 1.0 / 250.0) };
            g.draw(sx, sy, i, (car.speed * 2.237 * k).min(1.0), out);
        }
        // +0x60, then the flag element +0x64.
        if let Some(p) = &self.powerup {
            let (held, active) = car.powerup.unwrap_or((NO_POWERUP, NO_POWERUP));
            p.draw(sx, sy, held, active, car.race_times.as_ref().map_or(0.0, |r| r.step), out);
        }
        if let Some(f) = &self.flag {
            f.draw(sx, sy, car.carrying, car.flag_team, car.race_times.as_ref().map_or(0.0, |r| r.step), car.hud_color, out);
        }
        if let Some(m) = &self.local_map {
            m.draw(sx, sy, car, out);
        }
        // +0x24 (anchor 3): the rear-view mirror.
        if let (Some(mr), Some(mi)) = (&self.mirror, &car.mirror) {
            mr.draw(sx, sy, mi, out);
        }
    }
}

/// The HUD's 3D arrow (`hudArrow`, vtable 0x626B10, constructor FUN_0029BEC8; hud.md "3D arrow"). The HUD manager
/// owns two (+0x0C `hud_arrow_04x_h`, +0x10 `hud_arrow_classic_04x_h`, set up by FUN_0029C040 from FUN_00271988) and
/// draws one by its +0x90, the player's options value (0x6E0398 +0x2A0 per profile, FUN_00511FC0 → FUN_002721E0): 0
/// `CM_Arrow_Middle`, 1 `CM_Arrow_Classic` (the reset's default, FUN_004BC790), else `CM_Arrow_Off`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArrowTune {
    /// `Offset Scaling X` / `Y` (+0x18 / +0x1C, spaces dropped at registration), `Scale` (+0x20); defaults 1.0.
    pub offset: (f32, f32),
    pub scale: f32,
    /// `AmbientLight` (+0x430), `Light1Diffuse` (+0x440), `Light1Dir` (+0x450); `GlowZoom` (+0x45C), `GlowPos` (+0x460).
    pub ambient: [f32; 3],
    pub diffuse: [f32; 4],
    pub light_dir: [f32; 3],
    pub glow_zoom: f32,
    pub glow_pos: (f32, f32),
}

impl ArrowTune {
    /// FUN_0029CB10's fields with the constructor's defaults (offsets and scale 1.0, ambient 0.5, diffuse and
    /// direction 1.0).
    pub fn from_tune(t: &Tune) -> ArrowTune {
        let v = |k: &str| t.get(k).map(|v| v.iter().filter_map(|s| s.parse::<f32>().ok()).collect::<Vec<f32>>()).unwrap_or_default();
        let v3 = |k: &str, d: [f32; 3]| match v(k).as_slice() {
            [a, b, c, ..] => [*a, *b, *c],
            _ => d,
        };
        let diffuse = match v("Light1Diffuse").as_slice() {
            [a, b, c, d, ..] => [*a, *b, *c, *d],
            _ => [1.0; 4],
        };
        let glow_pos = match v("GlowPos").as_slice() {
            [a, b, ..] => (*a, *b),
            _ => (0.0, 0.0),
        };
        ArrowTune {
            offset: (t.f32("OffsetScalingX", 1.0), t.f32("OffsetScalingY", 1.0)),
            scale: t.f32("Scale", 1.0),
            ambient: v3("AmbientLight", [0.5; 3]),
            diffuse,
            light_dir: v3("Light1Dir", [1.0; 3]),
            glow_zoom: t.f32("GlowZoom", 1.0),
            glow_pos,
        }
    }
}

/// The arrow's own viewport (FUN_0029C040: FUN_0052A358, then FUN_005311F0(40, 0, 0.5, 10)): vertical FOV 40°, the
/// main view's aspect, near 0.5, far 10; the draw clears its depth (FUN_0052A3F8 flag 2) and tests / writes z.
pub const ARROW_FOV: f32 = 40.0;
pub const ARROW_NEAR: f32 = 0.5;
pub const ARROW_FAR: f32 = 10.0;

/// The race's point for the arrow (race vt+0xF0 with the player's racer): the checkpoint classes' FUN_003F40C8 (types
/// 4..9, 16, 18 through FUN_003F84F0, and 7) give the racer's next checkpoint (+0x30 modulo the count), or the last
/// one when the racer is finished (+0) or has none; no point with no checkpoints. Type 22 draws no arrow
/// (FUN_0029C2D0 tests race +0x10 ≠ 0x16); the roam / follow class (0, 2, 3) and autocross (21) return none. Tag's
/// FUN_003CFFF0 is `tag::Tag::point` (the caller's). Find_hook's (`find_hook_point`), paint's
/// and capture the flag's are the caller's too; destroy has no shipped race.
pub fn arrow_target(race_type: usize, checkpoints: &[(f32, f32, f32)], next: Option<usize>, finished: bool) -> Option<(f32, f32, f32)> {
    if !matches!(race_type, 4..=9 | 16 | 18) || checkpoints.is_empty() {
        return None;
    }
    let k = match next {
        Some(n) if !finished => n % checkpoints.len(),
        _ => checkpoints.len() - 1,
    };
    Some(checkpoints[k])
}

/// The arrow's model matrix (FUN_0029C2D0) from the camera frame (scratchpad 0x70000610.. rows: x right, y up, z
/// back, position): the point 2.4 in front, `offset.1` up and `offset.0` left, its rows the look-at FUN_002410D8
/// toward `target` (z = −normalize(target − p), x = normalize(z.z, 0, −z.x), y = z × x), each scaled by `scale`
/// (FUN_002408F8). Column-major (glam): the columns are the game's rows. The same build with the point to the right
/// is made first and not drawn.
pub fn arrow_matrix(cam: (glam::Vec3, glam::Vec3, glam::Vec3, glam::Vec3), tune: &ArrowTune, target: glam::Vec3) -> glam::Mat4 {
    let (x, y, z, pos) = cam;
    let p = pos - z * 2.4 + y * tune.offset.1 - x * tune.offset.0;
    let d = target - p;
    let zr = -d.normalize_or_zero();
    let xr = glam::Vec3::new(zr.z, 0.0, -zr.x).normalize_or_zero();
    let yr = zr.cross(xr);
    glam::Mat4::from_cols((xr * tune.scale).extend(0.0), (yr * tune.scale).extend(0.0), (zr * tune.scale).extend(0.0), p.extend(1.0))
}

/// The arrow's lights (hud.md "3D arrow" lighting): its `.mod` packets run VU program 18's lit path (MSCAL 0, batch
/// with normals and the draw-state lighting bit 4 → 0x27D): colour = min(mem 31 + Σ_k max(n · −dir_k, 0) · mem 28+k,
/// 1) × mem 42 (the default material, 1), alpha 1, the texture modulated by it; the light directions reach object
/// space through the model matrix (mem 12..14) with its `Scale`, so each dot carries the scale. The lights are the
/// HUD's immediate state: the reset FUN_0052F678 (from the HUD manager draw) leaves light 0 white (the 0x6F6120
/// default, FUN_0052DF48) along (0.49999, −0.70711, 0.49999) and light 2 black; the arrow sets light 1 to
/// `Light1Diffuse` along the normalised `Light1Dir` and the ambient to FUN_0052F890(`AmbientLight` × 255 truncated) /
/// 255. Returned as the renderer's rig (light → object directions, colours pre-multiplied by `Scale`, ambient).
pub fn arrow_rig(tune: &ArrowTune) -> ([[f32; 3]; 3], [[f32; 3]; 3], [f32; 3]) {
    let half = f32::from_bits(0x3EFF_FEBD);
    let light0 = [half, f32::from_bits(0xBF35_0481), half];
    let d = glam::Vec3::from(tune.light_dir);
    let len2 = d.length_squared();
    let light1 = if len2 > 0.0 { d * (1.0 / len2.sqrt()) } else { glam::Vec3::ZERO };
    let s = tune.scale;
    let [r, g, b, _] = tune.diffuse;
    let ambient = tune.ambient.map(|a| ((a * 255.0) as i32 & 0xFF) as f32 * 0.003_921_569);
    ([light0, light1.to_array(), [0.0, -1.0, 0.0]], [[s; 3], [r * s, g * s, b * s], [0.0; 3]], ambient)
}

#[cfg(test)]
mod flag_tests {
    use super::*;

    #[test]
    fn a_mirror_light_is_cut_at_the_near_and_far_planes() {
        let quad = |d: [f32; 4]| [[-1.0, 0.0, d[0], 0.0, 0.0], [1.0, 0.0, d[1], 1.0, 0.0], [1.0, 1.0, d[2], 1.0, 1.0], [-1.0, 1.0, d[3], 0.0, 1.0]];
        assert_eq!(clip_depth(&quad([5.0; 4]), 1.0, 10.0), quad([5.0; 4]), "inside: as it was");
        assert!(clip_depth(&quad([0.5; 4]), 1.0, 10.0).is_empty());
        assert!(clip_depth(&quad([11.0; 4]), 1.0, 10.0).is_empty());
        // The left side lies at depth 0, the right at 2: half the quad is left, cut at u = 0.5.
        let half = clip_depth(&quad([0.0, 2.0, 2.0, 0.0]), 1.0, 10.0);
        assert_eq!(half, [[0.0, 0.0, 1.0, 0.5, 0.0], [1.0, 0.0, 2.0, 1.0, 0.0], [1.0, 1.0, 2.0, 1.0, 1.0], [0.0, 1.0, 1.0, 0.5, 1.0]]);
    }

    #[test]
    fn powerup_icons_fade_and_slide() {
        let mut f = PowerupFades::default();
        assert_eq!(f.step(16, 16, 0.25), [None, None]);
        assert_eq!(f.step(6, 16, 0.25), [Some((6, 0.25, 0.0)), None]);
        f.step(6, 16, 1.0);
        // Fired: the held icon fades out as the active one fades in and leaves its place.
        assert_eq!(f.step(16, 6, 0.25), [Some((6, 0.75, 0.0)), Some((6, 0.25, 0.75))]);
        assert_eq!(f.step(16, 6, 0.75), [None, Some((6, 1.0, 0.0))]);
        // Hit by another type: no slide.
        f.step(6, 16, 1.0);
        assert_eq!(f.step(16, 1, 0.5)[1], Some((1, 0.5, 0.0)));
        // The effect ends: the last icon fades out.
        assert_eq!(f.step(16, 16, 0.25), [Some((6, 0.25, 0.0)), Some((1, 0.25, 0.0))]);
        assert_eq!(f.step(16, 16, 0.25), [None, None]);
    }

    #[test]
    fn flag_fade_and_map_colours() {
        assert_eq!(flag_fade(0.0, true, 0.5), 0.5);
        assert_eq!(flag_fade(0.8, true, 0.5), 1.0);
        assert_eq!(flag_fade(0.3, false, 0.5), 0.0);
        assert_eq!(flag_fade(0.0, false, 0.5), 0.0);
        // t = 0: the base at 0.6 of its alpha, the flag in FlagColor.
        assert_eq!(ctf_base_color([1.0, 0.5, 0.0, 1.0], 9.0, 0.0), [1.0, 0.5, 0.0, 0.6]);
        assert_eq!(ctf_flag_color([0.0; 4], [1.0; 4], 9.0, 0.0), [0.0; 4]);
        let t = std::f32::consts::FRAC_PI_2 / 9.0;
        assert!((ctf_flag_color([0.0; 4], [1.0; 4], 9.0, t)[0] - 1.0).abs() < 1e-5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FUN_0027AF50's states for the disc's times (0.2 s, 0.5 s, 5 s): delay, in, held, out; a start while held keeps it
    /// up, one on the way out brings it back.
    #[test]
    fn a_race_without_a_limit_counts_to_infinity() {
        assert_eq!(points_text(3, 500), "3/500");
        assert_eq!(points_text(120, 0), "120/\u{221E}");
    }

    #[test]
    fn the_map_prompt_holds_its_announcement_until_it_is_back_at_rest() {
        let t = PromptTimes { delay: 1.0, slide: 0.5, hold: 5.0 };
        let state = |now| prompt_state(&[0.0], t, now).map(|s| s.0);
        assert_eq!([state(0.5), state(1.25), state(3.0), state(6.75), state(7.5)], [Some(1), Some(2), Some(3), Some(4), None]);
    }

    #[test]
    fn the_map_prompt_slides() {
        let t = PromptTimes { delay: 0.2, slide: 0.5, hold: 5.0 };
        let at = |starts: &[f32], now| prompt_slide(starts, t, now);
        assert_eq!(at(&[10.0], 9.0), 0.0);
        assert_eq!(at(&[10.0], 10.1), 0.0);
        assert!((at(&[10.0], 10.45) - 0.5).abs() < 1e-4);
        assert_eq!(at(&[10.0], 12.0), 1.0);
        assert!((at(&[10.0], 15.95) - 0.5).abs() < 1e-4);
        assert_eq!(at(&[10.0], 17.0), 0.0);
        assert_eq!(at(&[10.0, 14.0], 18.9), 1.0);
        assert_eq!(at(&[10.0, 14.0], 20.0), 0.0);
        assert_eq!(at(&[10.0, 15.9], 16.5), 1.0);
    }

    #[test]
    fn the_arrow_is_lit_by_the_hud_lights_through_its_scale() {
        // arrow_classic_1_player_0: ambient 1 saturates the clamp (texture × 1).
        let one = ArrowTune { offset: (0.829, 0.125), scale: 0.06175, ambient: [1.0; 3], diffuse: [1.0; 4], light_dir: [1.0; 3], glow_zoom: 1.0, glow_pos: (0.0, 0.0) };
        let (d, c, a) = arrow_rig(&one);
        assert_eq!(a, [1.0; 3]);
        assert!((d[1][0] - 0.57735).abs() < 1e-5 && (d[0][1] + 0.7071).abs() < 1e-6);
        assert_eq!(c[0], [0.06175; 3]);
        assert_eq!(c[2], [0.0; 3]);
        // The split-screen tunes: ambient 0.5 → 127 / 255, the lights only add Scale × the dots.
        let two = ArrowTune { ambient: [0.5; 3], scale: 0.08, ..one };
        let (_, c, a) = arrow_rig(&two);
        assert!((a[0] - 127.0 / 255.0).abs() < 1e-6);
        assert!((c[1][0] - 0.08).abs() < 1e-7);
    }

    #[test]
    fn frame_rect_keeps_four_three() {
        assert_eq!(frame_rect(2560.0, 1080.0, false), (560.0, 0.0, 1440.0, 1080.0));
        assert_eq!(frame_rect(1280.0, 1024.0, false), (0.0, 32.0, 1280.0, 960.0));
        assert_eq!(frame_rect(2560.0, 1080.0, true), (0.0, 0.0, 2560.0, 1080.0));
    }

    #[test]
    fn speedometer_anchor_resolves_like_fun_00272d20() {
        // 1 player: X 0.83 / 0 / 105 over 25..487, Y 1.0 / 150 / 150 over 22..426.
        let (l, r, t, b) = safe_area(Slot::SINGLE);
        assert_eq!((l, r, t, b), (25, 487, 22, 426));
        // Two players stacked, four in quarters (FUN_00272880).
        assert_eq!(safe_area(Slot { players: 2, slot: 0 }), (25, 487, 22, 224));
        assert_eq!(safe_area(Slot { players: 2, slot: 1 }), (25, 487, 224, 426));
        assert_eq!(safe_area(Slot { players: 4, slot: 1 }), (256, 487, 22, 224));
        assert_eq!(safe_area(Slot { players: 3, slot: 2 }), (25, 256, 224, 426));
        assert_eq!(Slot { players: 3, slot: 2 }.views("gear", "hudgearsharednumviewports"), "gear_views_4.hudgearsharednumviewports");
        assert_eq!(AnchorAxis { frac: 0.829996, min: 0.0, max: 105.0 }.resolve(l, r), 25 + 383);
        assert_eq!(AnchorAxis { frac: 1.0, min: 150.0, max: 150.0 }.resolve(t, b), 22 + 254);
    }

    #[test]
    fn mover_slides_out_to_the_destination() {
        // `splash_time_changed`: no move-in, move-out 0.251 s of 1.754, destination (209, −67).
        let m = Mover { move_in: 0.0, move_out: 0.251427, src: (350.0, 0.0), dest: (209.0, -67.0) };
        assert_eq!(m.offset(0.5, 1.754434), (0.0, 0.0));
        let (x, y) = m.offset(1.754434 - 0.251427 * 0.5, 1.754434);
        let e = 1.0 - (std::f32::consts::FRAC_PI_4).cos();
        assert!((x - 209.0 * e).abs() < 1e-3 && (y + 67.0 * e).abs() < 1e-3, "{x} {y}");
        let a = SplashAnim { blend: [1.0; 3], mover: Some(m), start_offset: 0.0, length: 1.754434, height: 0.23, fade_in: (0.0, 1.0, 0.6), fade_out: (1.0, 0.0, 0.15), scale_in: (0.1, 1.0, 0.6), scale_out: (1.0, 0.4, 0.15) };
        let mut anims = vec![None; 9];
        anims[8] = Some(a);
        let ev = SplashEvent { index: 8, at: 10.0, text: "+5".into() };
        assert_eq!(splash_sounds(std::slice::from_ref(&ev), &anims, 9.9, 10.1), vec![(8, 0)]);
        assert_eq!(splash_sounds(std::slice::from_ref(&ev), &anims, 11.4, 11.6), vec![(8, 1)]);
    }

    #[test]
    fn splash_channel_runs_one_at_a_time() {
        let a = SplashAnim { blend: [1.0; 3], mover: None, start_offset: 0.0, length: 1.0, height: 0.38, fade_in: (0.0, 1.0, 0.3), fade_out: (1.0, 0.0, 0.2), scale_in: (0.1, 1.0, 1.0), scale_out: (0.1, 1.0, 0.0) };
        let anims = vec![Some(a); 4];
        let ev = |index, at| SplashEvent { index, at, text: String::new() };
        // 3 at t 10, 2 at 10.5 (waits for 3 to end at 11), 2 again at 10.6 (added again: plays after).
        let spans = splash_spans(&[ev(2, 10.0), ev(1, 10.5), ev(1, 10.6)], &anims);
        assert_eq!(spans, vec![(0, 10.0, 11.0), (1, 11.0, 12.0), (2, 12.0, 13.0)]);
        // An eleventh entry drops the oldest (the one showing, cut at the queue time); the next starts then.
        let many: Vec<SplashEvent> = (0..11).map(|k| ev(0, 10.0 + 0.01 * k as f32)).collect();
        let spans = splash_spans(&many, &anims);
        assert_eq!(spans.len(), 11);
        assert_eq!(spans[0], (0, 10.0, 10.1));
        assert_eq!(spans[1].1, 10.1);
        // Each sound 0.1 s into its splash.
        assert_eq!(splash_sounds(&[ev(2, 10.0), ev(1, 10.5)], &anims, 10.05, 10.15), vec![(2, 0)]);
        assert_eq!(splash_sounds(&[ev(2, 10.0), ev(1, 10.5)], &anims, 11.05, 11.15), vec![(1, 0)]);
    }

    #[test]
    fn a_splash_is_queued_until_it_ends() {
        let anims = vec![Some(SplashAnim::load(&Tune::parse("type: a\nX {\n anim.AnimLength 3.0\n}\n"))); 24];
        let e = |index, at| SplashEvent { index, at, text: String::new() };
        let events = [e(23, 1.0)];
        assert!(!splash_queued(&events, &anims, 23, 0.5));
        assert!(splash_queued(&events, &anims, 23, 1.0));
        assert!(!splash_queued(&events, &anims, 23, 4.0));
        // Waiting behind another splash of its channel counts too.
        let events = [e(15, 1.0), e(9, 1.0)];
        assert!(splash_queued(&events, &anims, 9, 2.0));
    }

    #[test]
    fn splash_channels_run_apart_and_the_song_title_clears_its_own() {
        let a = SplashAnim { blend: [1.0; 3], mover: None, start_offset: 0.0, length: 2.5, height: 0.77, fade_in: (0.0, 1.0, 0.5), fade_out: (1.0, 0.0, 0.5), scale_in: (0.7, 0.7, 0.5), scale_out: (0.71, 0.7, 0.6) };
        let mut anims = vec![None; 25];
        anims[3] = Some(a);
        anims[24] = Some(a);
        let ev = |index, at| SplashEvent { index, at, text: String::new() };
        // GO (channel 0) and a song title (channel 2) at the same time both show at once.
        let spans = splash_spans(&[ev(3, 10.0), ev(24, 10.0)], &anims);
        assert_eq!(spans, vec![(0, 10.0, 12.5), (1, 10.0, 12.5)]);
        // A second title 1 s later empties channel 2: the first is cut short and the new one starts at once.
        let spans = splash_spans(&[ev(24, 10.0), ev(24, 10.5), ev(24, 11.0)], &anims);
        assert_eq!(spans, vec![(0, 10.0, 10.5), (1, 10.5, 11.0), (2, 11.0, 13.5)]);
        assert_eq!((splash_channel(24), splash_channel(12), splash_channel(15)), (2, 1, 0));
    }

    #[test]
    fn splash_anim_follows_fun_00297cb0() {
        // splash_start_go: length 0.905685, fade in 0 → 1 over 0.350586, fade out 0.848625 → 0 over 0.309998,
        // scale in 0.1 → 1 over 0.9.
        let a = SplashAnim { blend: [1.0; 3], mover: None, start_offset: 0.0, length: 0.905685, height: 0.38, fade_in: (0.0, 1.0, 0.350586), fade_out: (0.848625, 0.0, 0.309998), scale_in: (0.1, 1.0, 0.9), scale_out: (1.003788, 1.317187, 0.0) };
        let (f, s) = a.at(0.175293).unwrap();
        assert!((f - 0.5).abs() < 1e-4 && (s - (0.1 + 0.9 * 0.175293 / 0.9)).abs() < 1e-4);
        // In the fade-out ramp (u > length − 0.309998): from 0.848625 toward 0.
        let (f, _) = a.at(0.8).unwrap();
        assert!((f - 0.848625 * (1.0 - (0.8 - (0.905685 - 0.309998)) / 0.309998)).abs() < 1e-4);
        assert!(a.at(0.905685).is_none());
    }

    #[test]
    fn lap_time_text_follows_fun_0027c3e0() {
        assert_eq!(lap_time_text(83.456, false), " 1:23:45");
        assert_eq!(lap_time_text(-0.5, true), "- 0:50");
        assert_eq!(lap_time_text(12.25, true), "+12:25");
        assert_eq!(lap_time_text(-61.0, true), "-1:01:00");
    }

    #[test]
    fn race_time_text_formats_like_the_timer() {
        assert_eq!(race_time_text(83.456, 0.01), "1:23:45");
        assert_eq!(race_time_text(0.005, 0.01), "0:00:00");
        assert_eq!(race_time_text(-2.0, 1e-8), "0:00:00");
        assert_eq!(race_time_text(6000.0, 0.01), "99:59:99");
    }

    #[test]
    fn career_map_corners_and_center() {
        let bounds = city_rect("sd",None).unwrap();
        let point = |pos| global_point(bounds,[115.,101.,387.,387.],pos);
        assert_eq!(point((-1160.,-1240.)),(115.,101.));
        assert_eq!(point((1680.,1800.)),(502.,488.));
        assert_eq!(point((260.,280.)),(308.5,294.5));
    }

    #[test]
    fn checkpoint_icons_follow_fun_0027fed0() {
        use CheckpointColor::*;
        let mut m = MapCheckpoints { race_type: 7, positions: vec![(0.0, 0.0); 4], different: vec![false; 4], next: Some(1), laps_left: 1, ..Default::default() };
        // Ordered, single lap: second-next then the pulsing next.
        assert_eq!(checkpoint_icons(&m), vec![(2, SecondNext, false), (1, Active, true)]);
        assert_eq!(checkpoint_pass(&m, true), vec![(0, Inactive, false), (3, Last, false), (2, SecondNext, false), (1, Active, true)]);
        m.passed = 1;
        assert_eq!(checkpoint_pass(&m, true), vec![(3, Last, false), (2, SecondNext, false), (1, Active, true)]);
        m.passed = 0;
        m.next = Some(2);
        assert_eq!(checkpoint_icons(&m), vec![(3, Last, false), (2, Active, true)]);
        m.next = Some(3);
        assert_eq!(checkpoint_icons(&m), vec![(3, Last, true)]);
        // More than one lap left: the second-next wraps and the last checkpoint is LastLap.
        m.laps_left = 2;
        assert_eq!(checkpoint_icons(&m), vec![(0, SecondNext, false), (3, LastLap, true)]);
        // Unordered: every unpassed checkpoint.
        let u = MapCheckpoints { race_type: 4, positions: vec![(0.0, 0.0); 3], different: vec![false; 3], passed: 0b010, laps_left: 1, ..Default::default() };
        assert_eq!(checkpoint_icons(&u), vec![(0, Active, false), (2, Last, false)]);
        // Other race types and finished racers draw none.
        assert!(checkpoint_icons(&MapCheckpoints { race_type: 21, ..m.clone() }).is_empty());
        assert!(checkpoint_icons(&MapCheckpoints { finished: true, ..m }).is_empty());
    }

    #[test]
    fn vehicle_classes_follow_the_name_table() {
        let t = "Manufacturer
{
	Name		Ducati
}
Vehicle
{
	Name		vp_ducati_999r_04
	Class		SPORTBIKE
	Manufacturer	Ducati
}
Vehicle
{
	Name		vp_350z_04
	Class		CULTURE
}
";
        let c = vehicle_classes(t);
        assert_eq!(c.get("vp_ducati_999r_04"), Some(&6));
        assert_eq!(c.get("vp_350z_04"), Some(&0));
        assert!(!c.contains_key("ducati"));
    }
    #[test]
    fn arrow_points_at_the_next_checkpoint_from_in_front_of_the_camera() {
        let t = ArrowTune::from_tune(&Tune::parse("type: a
hudArrow {
  OffsetScalingX 0.828997 
  OffsetScalingY 0.124998 
  Scale 0.061750 
}
"));
        assert!((t.offset.0 - 0.829).abs() < 1e-3 && (t.offset.1 - 0.125).abs() < 1e-3 && (t.scale - 0.06175).abs() < 1e-5);
        assert_eq!(t.ambient, [0.5; 3]);
        let cps = [(0.0, 0.0, -10.0), (5.0, 0.0, 0.0), (9.0, 0.0, 9.0)];
        assert_eq!(arrow_target(7, &cps, Some(4), false), Some(cps[1]));
        assert_eq!(arrow_target(7, &cps, Some(0), true), Some(cps[2]));
        assert_eq!(arrow_target(7, &cps, None, false), Some(cps[2]));
        assert_eq!(arrow_target(22, &cps, Some(0), false), None);
        assert_eq!(arrow_target(21, &cps, Some(0), false), None);
        // Camera at the origin looking down −z: the arrow sits 2.4 ahead, left and up by the offsets.
        let cam = (glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z, glam::Vec3::ZERO);
        let m = arrow_matrix(cam, &t, glam::Vec3::new(-0.829, 0.125, -100.0));
        assert!((m.w_axis.truncate() - glam::Vec3::new(-0.829, 0.125, -2.4)).length() < 1e-4);
        // Its z row points away from the target (the model's −z toward it).
        assert!((m.z_axis.truncate().normalize() - glam::Vec3::Z).length() < 1e-4);
        assert!((m.x_axis.truncate().length() - t.scale).abs() < 1e-5);
    }
}

#[cfg(test)]
#[test]
fn only_green_texels_take_the_hud_colour() {
    // Full green, half green, a grey, and a green less than 17 above the red.
    let mut t = [0, 255, 0, 255, 0, 128, 0, 255, 90, 90, 90, 200, 100, 116, 0, 255];
    tint_green(&mut t, [1.0, 0.6, 0.0, 1.0]);
    assert_eq!(t, [255, 153, 0, 127, 128, 76, 0, 63, 90, 90, 90, 200, 100, 116, 0, 255]);
}

//! Race checkpoint markers (X-12, race.md "Marker draw"): the per-marker fade states and the flare models.
//!
//! Ported: the marker states (FUN_003C9C98 activation, the draw's fade-in for the racer's next checkpoint, the pass
//! fade-out, FUN_003C9D80 ramps), the distance fade, the billboard frame and the flare / flare-top / short-flare
//! placement and scale, the ground discs and the arrow icon, and their occluder tests (FUN_0039E8E0). The marker
//! "smoke" is a glow (`glow.rs`); the icon's 0.25 / 0.2·t texture matrix is overwritten by the arrow passes' own
//! matrices before use (race.md "Marker draw"), so it has nothing to port.

use glam::{Mat4, Vec3, Vec4};
use mc3_assets::tune::Tune;

/// One `mcCP` style (`tune/checkpoint/<name>.mccp`, fields FUN_003CDC28, defaults FUN_003CD9C8).
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub top_height: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub light_glow: Vec4,
    pub smoke1: Vec4,
    pub smoke2: Vec4,
    pub inner_disc1: Vec4,
    pub inner_disc2: Vec4,
    pub outer_disc1: Vec4,
    pub outer_disc2: Vec4,
    pub smoke_rate: f32,
    pub icon_scale: f32,
    pub icon_height: f32,
    pub icon_color: Vec4,
}

impl Default for Style {
    /// FUN_003CD9C8 (smoke colours pre-scaled by 1/8; the outer disc colours copy the inner disc 1, outer 2 with
    /// alpha 0).
    fn default() -> Style {
        let disc = Vec4::new(0.15, 0.95, 0.9, 0.25);
        Style {
            top_height: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            light_glow: Vec4::new(1.0, 0.3, 0.3, 1.0),
            smoke1: Vec4::new(0.64, 0.19, 0.19, 0.8) * 0.125,
            smoke2: Vec4::new(0.15, 0.95, 0.9, 0.15) * 0.125,
            inner_disc1: disc,
            inner_disc2: disc,
            outer_disc1: disc,
            outer_disc2: Vec4::new(disc.x, disc.y, disc.z, 0.0),
            smoke_rate: 0.02,
            icon_scale: 7.0,
            icon_height: 10.0,
            icon_color: Vec4::new(0.15, 0.95, 0.9, 1.0),
        }
    }
}

/// The 14 styles in table order (0x618A98); style 9 (`greencp`) for race type 20 (0x14), else 0 (`cp`).
pub const STYLE_NAMES: [&str; 14] = [
    "cp", "activecp", "finalcp", "finallapcp", "unorderedcp", "ctfpickupcp", "ctfdropoffcp", "redcp", "bluecp", "greencp",
    "sideracecp", "tournamentcp", "fillercp", "tokyoracecp",
];

impl Style {
    /// The registered keys only (`m_lineStartColor` and `m_lightColor` are ignored by the game).
    pub fn from_tune(t: &Tune) -> Style {
        let d = Style::default();
        let v4 = |k: &str, dv: Vec4| match t.get(k) {
            Some(w) if w.len() >= 4 => {
                let f: Vec<f32> = w.iter().map(|x| x.parse().unwrap_or(0.0)).collect();
                Vec4::new(f[0], f[1], f[2], f[3])
            }
            _ => dv,
        };
        Style {
            top_height: t.f32("m_topHeight", d.top_height),
            scale_x: t.f32("m_cpScaleX", d.scale_x),
            scale_y: t.f32("m_cpScaleY", d.scale_y),
            light_glow: v4("m_lightGlowColor", d.light_glow),
            smoke1: v4("m_smoke1Color", d.smoke1),
            smoke2: v4("m_smoke2Color", d.smoke2),
            inner_disc1: v4("m_innerDiscColor1", d.inner_disc1),
            inner_disc2: v4("m_innerDiscColor2", d.inner_disc2),
            outer_disc1: v4("m_outerDiscColor1", d.outer_disc1),
            outer_disc2: v4("m_outerDiscColor2", d.outer_disc2),
            smoke_rate: t.f32("m_smokeRate", d.smoke_rate),
            icon_scale: t.f32("m_iconScale", d.icon_scale),
            icon_height: t.f32("m_iconHeight", d.icon_height),
            icon_color: v4("m_iconColor", d.icon_color),
        }
    }
}

/// A marker part state (+0x74) and timer (+0x94): 0 shown, 1 fading out, 2 fading in, 3 hidden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub state: u8,
    pub timer: f32,
}

impl Part {
    /// FUN_003CA0D0: the alpha k.
    pub fn alpha(&self) -> f32 {
        match self.state {
            1 => 1.0 - self.timer,
            2 => self.timer,
            _ => 1.0,
        }
    }

    /// FUN_003C9D80: state 1 ramps at 10/s and then hides (3), state 2 at 4/s and then shows (0).
    pub fn update(&mut self, dt: f32) {
        match self.state {
            1 => {
                self.timer += dt * 10.0;
                if 1.0 <= self.timer {
                    self.timer = 0.0;
                    self.state = 3;
                }
            }
            2 => {
                self.timer += dt * 4.0;
                if 1.0 <= self.timer {
                    self.timer = 0.0;
                    self.state = 0;
                }
            }
            _ => {}
        }
    }
}

/// A marker's blink (FUN_003C9C98 resets it: shown +0xF1 = 1, blinking +0xF0 = 0, timer +0xF8 = 0). The marker update
/// FUN_003CA058 runs FUN_003CA098 while it blinks: the timer adds dt and past the period +0xF4 (0.3, FUN_003C9670)
/// flips the shown flag and restarts. The draw FUN_003CB6E8 skips a marker that is not shown (0x3CB738). Paint
/// (FUN_003EBF18) starts the blink; its record's end (FUN_003EB7A8) and the race end (FUN_003EC500) show the marker
/// and stop it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blink {
    pub on: bool,
    pub shown: bool,
    pub timer: f32,
}

/// Marker +0xF4 (FUN_003C9670): the blink's half period.
pub const BLINK_PERIOD: f32 = 0.3;

impl Default for Blink {
    fn default() -> Blink {
        Blink { on: false, shown: true, timer: 0.0 }
    }
}

impl Blink {
    pub fn update(&mut self, dt: f32) {
        if self.on {
            self.timer += dt;
            if BLINK_PERIOD < self.timer {
                self.shown = !self.shown;
                self.timer = 0.0;
            }
        }
    }

    /// FUN_003EBF18: +0xF0 = 1, +0xF8 = 0.
    pub fn start(&mut self) {
        self.on = true;
        self.timer = 0.0;
    }

    /// FUN_003EB7A8 / FUN_003EC500: +0xF1 = 1, +0xF0 = 0.
    pub fn stop(&mut self) {
        self.on = false;
        self.shown = true;
    }
}

/// Marker +0x6C / +0x70 (FUN_003C9670 defaults; no writer found): the inner disc radius and the flare height h.
pub const INNER_RADIUS: f32 = 5.0;
pub const FLARE_HEIGHT: f32 = 300.0;

/// The marker's world matrix pieces for one flare model.
pub struct Placement {
    pub flare: Option<Mat4>,
    pub top: Option<Mat4>,
    pub short: Option<Mat4>,
    pub alpha: f32,
}

/// FUN_003CA188(marker, racer): the look the marker draw FUN_003CB6E8 (0x3CBBB0) gives a checkpoint each frame,
/// stored at marker +0x68 (+0x64 = DAT_007141B0[look]). A part fading out (state 1) keeps its look; else the last
/// checkpoint (marker +0xB4, the record itself, against the last record) is `finalcp` (2) when the racer's laps
/// remaining (block +0x14) are below 2, else `finallapcp` (3); unordered races (types 4..6) use `unorderedcp` (4);
/// otherwise the look is kept for types 20 (paint) and 1 (the cruise) and is `cp` (0) for the rest, and then the
/// racer's current checkpoint (block +0x30, as FUN_003CA138) becomes `activecp` (1).
pub fn pick_look(look: usize, state: u8, race_type: usize, last: bool, laps_left: i32, current: bool) -> usize {
    if state == 1 {
        return look;
    }
    if race_type != 20 && last {
        return if laps_left < 2 { 2 } else { 3 };
    }
    if (4..=6).contains(&race_type) {
        return 4;
    }
    let look = if race_type == 20 || race_type == 1 { look } else { 0 };
    if current { 1 } else { look }
}

/// The distance fade f: 1 within 255 m, linear to 0 at 275 m (d² 65025..75625).
pub fn distance_fade(d2: f32) -> f32 {
    if 75625.0 < d2 {
        0.0
    } else if 65025.0 < d2 {
        1.0 - (d2 - 65025.0) * 9.433962e-05
    } else {
        1.0
    }
}

/// FUN_003CB6E8's flare part: the billboard frame at `pos` (z away from the camera horizontally, y up), then the
/// short flare scaled (sx, c, sx) when h = clamp(c, 0, 350) < 56, else the flare (sx, sy, sx) and the flare top
/// (sx, h/43, sx) raised by `m_topHeight`·h/43.
pub fn place(style: &Style, pos: Vec3, height: f32, camera: Vec3, alpha: f32) -> Placement {
    let d = Vec3::new(camera.x - pos.x, 0.0, camera.z - pos.z).normalize_or_zero();
    let (x, y, z) = (Vec3::new(-d.z, 0.0, d.x), Vec3::Y, -d);
    let m = |sx: f32, sy: f32, sz: f32, p: Vec3| Mat4::from_cols((x * sx).extend(0.0), (y * sy).extend(0.0), (z * sz).extend(0.0), p.extend(1.0));
    let h = height.clamp(0.0, 350.0);
    if h < 56.0 {
        Placement { flare: None, top: None, short: Some(m(style.scale_x, height, style.scale_x, pos)), alpha }
    } else {
        let s = h / 43.0;
        Placement {
            flare: Some(m(style.scale_x, style.scale_y, style.scale_x, pos)),
            top: Some(m(style.scale_x, s, style.scale_x, pos + Vec3::Y * style.top_height * s)),
            short: None,
            alpha,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_follows_fun_003ca188() {
        // An ordered race: the current checkpoint is `activecp`, the others `cp`, the last `finalcp` on the final lap
        // and `finallapcp` before it; a part fading out keeps its look.
        assert_eq!(pick_look(0, 0, 7, false, 1, true), 1);
        assert_eq!(pick_look(1, 0, 7, false, 1, false), 0);
        assert_eq!(pick_look(1, 1, 7, false, 1, false), 1);
        assert_eq!(pick_look(0, 2, 7, true, 1, true), 2);
        assert_eq!(pick_look(0, 2, 7, true, 2, true), 3);
        // Unordered races use `unorderedcp`; paint and the cruise keep their look unless current.
        assert_eq!(pick_look(0, 0, 4, false, 1, true), 4);
        assert_eq!(pick_look(8, 0, 20, true, 1, false), 8);
        assert_eq!(pick_look(10, 0, 1, false, 1, false), 10);
        assert_eq!(pick_look(10, 0, 1, false, 1, true), 1);
    }

    #[test]
    fn parts_fade_out_and_in() {
        let mut p = Part { state: 1, timer: 0.0 };
        p.update(0.05);
        assert!((p.alpha() - 0.5).abs() < 1e-6);
        p.update(0.06);
        assert_eq!(p.state, 3);
        p = Part { state: 2, timer: 0.0 };
        p.update(0.25);
        assert_eq!((p.state, p.alpha()), (0, 1.0));
    }

    #[test]
    fn style_reads_registered_keys_and_fade_bounds() {
        let t = Tune::parse("type: a\nmcCP {\n  m_cpScaleX 2.0\n  m_smoke1Color 0.1 0.2 0.3 0.4\n  m_lightColor 9 9 9 9\n}\n");
        let s = Style::from_tune(&t);
        assert_eq!((s.scale_x, s.scale_y), (2.0, 1.0));
        assert_eq!(s.smoke1, Vec4::new(0.1, 0.2, 0.3, 0.4));
        assert_eq!(distance_fade(255.0 * 255.0), 1.0);
        assert_eq!(distance_fade(276.0 * 276.0), 0.0);
        let p = place(&Style::default(), Vec3::ZERO, 500.0, Vec3::new(0.0, 0.0, 10.0), 1.0);
        let f = p.flare.unwrap();
        assert!((f.z_axis.truncate() - -Vec3::Z).length() < 1e-6);
        assert!(p.short.is_none() && p.top.is_some());
    }
}

/// The circle table DAT_006D4D30 (FUN_003C9758): 32 entries, (1, 0, 0) turned about y by 2π·k/31 (FUN_00244F20:
/// x' = z sin + x cos, z' = z cos − x sin).
pub fn circle() -> [Vec3; 32] {
    std::array::from_fn(|k| {
        let a = (k as f32 / 31.0) * std::f32::consts::PI * 2.0;
        Vec3::new(a.cos(), 0.0, -a.sin())
    })
}

/// Mem 42 of a model draw (vu1.md "Lighting"): state 8 (`basecolor`, here the draw's DAT_70000080 = `colour`, the
/// marker templates comment their `basecolor` out) × state 0x0E (DAT_70000098 = 0xFFFFFF | alpha `instance_alpha`):
/// rgb · 0xFF >> 8, then × 128 / 255 (`texcombine modulate`); alpha a8 · i8 >> 7 with the GS halves
/// a8 = (a·255 + 1) >> 1. Returned on the engine's instance scale (1.0 = PS2 0x80).
pub fn mem42(colour: Vec4, instance_alpha: f32) -> [f32; 4] {
    let byte = |v: f32| (v * 255.0) as i32 & 0xFF;
    let ch = |v: f32| ((byte(v) * 0xFF) >> 8) as f32 / 255.0;
    let a8 = (byte(colour.w) + 1) >> 1;
    let i8 = (byte(instance_alpha) + 1) >> 1;
    [ch(colour.x), ch(colour.y), ch(colour.z), ((a8 * i8) >> 7) as f32 / 128.0]
}

/// A GS colour (r, g, b written as (c·255 & 0xFE) / 2, alpha as (a·255 + 1) / 2) on the PS2 scale (0x80 = 1.0).
pub fn gs_half(c: Vec4, alpha: f32) -> [f32; 4] {
    let ch = |v: f32| (((v * 255.0) as i32 & 0xFF) & 0xFE) as f32 / 2.0 / 128.0;
    [ch(c.x), ch(c.y), ch(c.z), ((((alpha * 255.0) as i32) & 0xFF) + 1 >> 1) as f32 / 128.0]
}

/// The marker's ground-dropped matrix (FUN_003C9E30, marker +0xC0): a probe from the marker position + 1 to − 1;
/// on a hit, up = the hit normal, x = up × (1, 0, 0), z = x × up; otherwise the identity. The position is always the
/// marker's own (+0x24), not the hit point.
pub fn ground_rows(hit_normal: Option<Vec3>) -> glam::Mat3 {
    match hit_normal {
        Some(n) => {
            let x = n.cross(Vec3::X);
            glam::Mat3::from_cols(x, n, x.cross(n))
        }
        None => glam::Mat3::IDENTITY,
    }
}

/// FUN_003CB6E8's discs in the marker's frame (`rows`, at `centre`; the draw sets marker +0xC0 as the model matrix,
/// FUN_0052E0C8) at local (0, 0.1, 0): a 33-vertex fan (centre `m_innerDiscColor1` with alpha (a + k)·f,
/// rim of radius `inner` (marker +0x6C) `m_innerDiscColor2` with alpha a·k·f), then a strip from `inner`
/// (`m_outerDiscColor1`, a·k·f) out to `outer` (marker +0x34 = the checkpoint radius b; `m_outerDiscColor2`, a·k·f).
pub fn discs(style: &Style, rows: glam::Mat3, centre: Vec3, inner: f32, outer: f32, k: f32, f: f32) -> Vec<mc3_render::DynTri> {
    let lift = Vec3::new(0.0, 0.1, 0.0);
    let at = |v: Vec3| centre + rows * v;
    let c0 = gs_half(style.inner_disc1, (style.inner_disc1.w + k) * f);
    let rim = gs_half(style.inner_disc2, style.inner_disc2.w * k * f);
    let o1 = gs_half(style.outer_disc1, style.outer_disc1.w * k * f);
    let o2 = gs_half(style.outer_disc2, style.outer_disc2.w * k * f);
    let table = circle();
    let uv = [[0.0; 2]; 3];
    let mut out = Vec::with_capacity(31 * 3);
    for w in table.windows(2) {
        let (a, b) = (at(lift + w[0] * inner), at(lift + w[1] * inner));
        out.push(mc3_render::DynTri { corners: [at(lift), a, b], uv, colors: [c0, rim, rim] });
        let (a2, b2) = (at(lift + w[0] * outer), at(lift + w[1] * outer));
        out.push(mc3_render::DynTri { corners: [a, a2, b], uv, colors: [o1, o2, o1] });
        out.push(mc3_render::DynTri { corners: [b, a2, b2], uv, colors: [o1, o2, o2] });
    }
    out
}

/// FUN_002410D8: rows from a direction d: z = −normalize(d), x = normalize(z.z, 0, −z.x) (for a vertical d,
/// x = (−z.y, 0, 0)), y = z × x.
pub fn look_rows(d: Vec3) -> [Vec3; 3] {
    let z = -d.normalize_or_zero();
    if z.x == 0.0 && z.z == 0.0 {
        let x = Vec3::new(-z.y, 0.0, 0.0);
        return [x, z.cross(x), z];
    }
    let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
    [x, z.cross(x), z]
}

/// FUN_003CB6E8's icon (`checkpoint_arrow`) at the marker: the look-at rows toward `target` (the next checkpoint's
/// marker, marker +0x38, or checkpoint 0's position for the last one), spun by the game time t with M = M·R(axis, a)
/// (FUN_0023F088): −t about its z row, or for unordered races −6t about its y row then −4t about its z row; scaled
/// by `m_iconScale` (FUN_002408F8).
pub fn arrow(style: &Style, pos: Vec3, target: Vec3, t: f32, unordered: bool) -> Mat4 {
    let mut r = look_rows(target - pos);
    let spin = |r: &mut [Vec3; 3], axis: Vec3, a: f32| {
        let q = glam::Quat::from_axis_angle(axis.normalize_or_zero(), a);
        *r = r.map(|v| q * v);
    };
    if unordered {
        let y = r[1];
        spin(&mut r, y, -t * 6.0);
        let z = r[2];
        spin(&mut r, z, -t * 4.0);
    } else {
        let z = r[2];
        spin(&mut r, z, -t);
    }
    let s = style.icon_scale;
    Mat4::from_cols((r[0] * s).extend(0.0), (r[1] * s).extend(0.0), (r[2] * s).extend(0.0), pos.extend(1.0))
}

//! The world label FUN_003EED00 (R-24; race.md "World labels"): up to four lines of text in the `smallspace` font
//! at a world point's projection, with distance fades and line-strip leaders (GS PRIM 2 through FUN_00530200). The
//! label style FUN_003EEB58 (race +0x30): scale 0.5, the font `smallspace` and an orthographic camera over its own
//! viewport, so the lines are drawn in frame pixels as the text is.
//!
//! Positions are in GS units, the frame's pixel p at p + 2048 − size / 2 (the screen matrix FUN_00530F30 with the
//! offsets DAT_0070E5B8 = 2048 − W / 2, DAT_0070E5BC = 2048 − H / 2 and DAT_0061C390 / 394 = 0).

#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
/// One label (the arguments of FUN_003EED00).
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// The marker's position (param_4) and the player's (param_5).
    pub marker: glam::Vec3,
    pub player: glam::Vec3,
    /// param_1: the radius the last line fades over (from 0.8 · r to r of the player's distance to the marker).
    pub radius: f32,
    /// param_3: the colour of lines 2 and 3 and of the leaders (RGB 0..1).
    pub color: [f32; 3],
    /// param_6: 0 centres the text over the point with only an underline; 1 right-aligns it with a leader.
    pub leader: bool,
    /// param_7: the offset in screen fractions (× the frame size).
    pub offset: (f32, f32),
    /// param_8..param_11: the four lines (None skips one).
    pub lines: [Option<String>; 4],
}

/// The projection of the marker (FUN_00531678 with the label's translation as the world matrix): GS x, y, depth z
/// and 1 / w.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projected {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub inv_w: f32,
}

/// FUN_00531678 through the port's view-projection: the screen matrix FUN_00530F30 maps clip x and y to GS
/// 2048 + x / w · W / 2 and 2048 − y / w · H / 2 (+0x50 = W / 2, +0x64 = −H / 2, +0x80 / +0x84 = 2048 with
/// DAT_0061C390 / 394 = 0), and its depth to 65535 · (1 − NDC z) (+0x78 / +0x88 = ∓32767.5, DAT_0070E5C0 = 65535 for the
/// 16-bit Z buffer). So a label's z < 4095 hides it while its marker is within about 16 near planes of the camera.
pub fn project(view_proj: glam::Mat4, p: glam::Vec3, (w, h): (f32, f32)) -> Projected {
    let c = view_proj * p.extend(1.0);
    let inv_w = 1.0 / c.w;
    Projected { x: 2048.0 + c.x * inv_w * w * 0.5, y: 2048.0 - c.y * inv_w * h * 0.5, z: 65535.0 * (1.0 - c.z * inv_w), inv_w }
}

/// A text line to draw: FUN_002BC8A0 at (x, y) frame pixels, centred (width 0) or right-aligned, colour in GS
/// units (0x80 = 1.0).
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub line: usize,
    pub x: f32,
    pub y: f32,
    pub color: [f32; 4],
    pub right: bool,
}

/// The draw: text first, then the line strips (frame pixels, vertex colour in GS units).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draw {
    pub texts: Vec<Text>,
    pub strips: Vec<(Vec<[f32; 2]>, [f32; 4])>,
}

/// The label style's text scale (FUN_003EEB58: style +0 = 0.5).
pub const SCALE: f32 = 0.5;

/// FUN_003EED00's clamp `min(v, 1)` (the select on v < 1).
fn min1(v: f32) -> f32 {
    if v < 1.0 { v } else { 1.0 }
}

/// A fade `1 − max(min(v, 1), 0)`.
fn fade(v: f32) -> f32 {
    let v = min1(v);
    1.0 - if 0.0 < v { v } else { 0.0 }
}

/// A GS alpha byte from a fade: ((a · 255 & 0xFF) + 1) >> 1.
fn alpha(a: f32) -> f32 {
    ((((a * 255.0) as i32 & 0xFF) + 1) >> 1) as f32 / 128.0
}

/// FUN_003EED00. `camera`: the camera's world position (DAT_70000640); `projected`: the marker through the camera;
/// `frame`: the frame size W × H (DAT_0070E510 / 514); `width(i)`: line i's width (FUN_002BD9F0 without a box).
pub fn layout(l: &Label, camera: glam::Vec3, projected: Projected, frame: (f32, f32), width: impl Fn(usize) -> f32) -> Option<Draw> {
    let (w, h) = frame;
    let p = projected;
    // Drawn only inside the guard band, in front of the camera and past w = 1.
    if !(0.0 < p.inv_w && p.inv_w < 1.0) {
        return None;
    }
    if !(1024.0 < p.x && p.x < 3071.0 && 1024.0 < p.y && p.y < 3071.0 && p.z < 4095.0 && 0.0 < p.z) {
        return None;
    }
    let cam_dist = (l.marker - camera).length();
    // The widest of the four measures (iVar9, its ints).
    let widths: Vec<i32> = (0..4).map(|i| if l.lines[i].is_some() { width(i) as i32 } else { 0 }).collect();
    let widest = widths.iter().copied().fold(0, i32::max);
    let (mut x, mut y) = (p.x + l.offset.0 * w, p.y + l.offset.1 * h);
    if !l.leader {
        if 1875.0 < y {
            y = 1875.0;
        }
    } else {
        let xc = if x < 2295.0 { x } else { 2295.0 };
        let yc = if y < 2213.0 { y } else { 2213.0 };
        let lo = (widest + 0x708) as f32;
        x = if lo < xc { xc } else { lo };
        y = if 1850.0 < yc { yc } else { 1850.0 };
    }
    let player_dist = (l.player - l.marker).length();
    let (ox, oy) = (w * 0.5 - 2048.0, h * 0.5 - 2048.0);
    let (ax, ay) = (p.x + ox, p.y + oy);
    let (x, y) = (x + ox, y + oy);
    let head = fade((cam_dist - 75.0) / 25.0);
    let mid = fade((cam_dist - 50.0) / 25.0);
    let prompt = fade((player_dist - l.radius * 0.8) / (l.radius - l.radius * 0.8));
    let grey = 204.0 / 128.0;
    let byte = |c: f32| ((c * 255.0) as i32 & 0xFF) as f32;
    let mut d = Draw::default();
    let text = |line: usize, dy: f32, color: [f32; 4], d: &mut Draw| {
        if l.lines[line].is_some() {
            d.texts.push(Text { line, x, y: y - dy, color, right: l.leader });
        }
    };
    text(0, 15.0, [grey, grey, grey, alpha(head)], &mut d);
    if 0.03 < mid {
        let c = [byte(l.color[0]) / 128.0, byte(l.color[1]) / 128.0, byte(l.color[2]) / 128.0, alpha(mid)];
        text(1, 10.0, c, &mut d);
        text(2, 5.0, c, &mut d);
    }
    if 0.003 < prompt {
        text(3, 0.0, [grey, grey, grey, alpha(prompt)], &mut d);
    }
    // The lines: RGB bytes & 0xFE halved, the head's alpha.
    let half = |c: f32| (((c * 255.0) as i32 & 0xFE) >> 1) as f32 / 128.0;
    let lc = [half(l.color[0]), half(l.color[1]), half(l.color[2]), alpha(head)];
    let mut f0 = x + if l.leader { 5.0 } else { 2.5 };
    let ec = y + 5.0;
    let len = widths[0] as f32 + 5.0;
    if !l.leader {
        f0 += len * 0.5;
    }
    d.strips.push((vec![[f0 - len, ec], [f0, ec]], lc));
    if l.leader {
        if f0 < ax {
            d.strips.push((vec![[f0, ec], [ax, ay]], lc));
        } else {
            d.strips.push((vec![[f0, ec], [f0, ec + 55.0], [ax, ay]], lc));
        }
    }
    Some(d)
}

/// The race editor's label style (e+0xB0, FUN_003EEB58 at scale 1.3).
pub const EDITOR_SCALE: f32 = 1.3;

/// FUN_003EFB88(range, style, colour, point, offset, text): the point's projection (drawn only as `layout`'s guard
/// band allows), plus `offset` × the frame size, the text centred (box flags 0xF02 & ~6 | 1, width +0x18 = 0) at y
/// − 15 in frame pixels; colour the RGB bytes with alpha 1 − clamp((d − range / 2) / (range / 2), 0, 1), d the
/// camera's distance to the point.
pub fn editor_text(point: glam::Vec3, color: [f32; 4], range: f32, offset: (f32, f32), camera: glam::Vec3, projected: Projected, frame: (f32, f32)) -> Option<Text> {
    let (w, h) = frame;
    let p = projected;
    if !(0.0 < p.inv_w && p.inv_w < 1.0) {
        return None;
    }
    if !(1024.0 < p.x && p.x < 3071.0 && 1024.0 < p.y && p.y < 3071.0 && p.z < 4095.0 && 0.0 < p.z) {
        return None;
    }
    let d = (point - camera).length();
    let a = fade((d - range * 0.5) / (range - range * 0.5));
    let byte = |c: f32| ((c * 255.0) as i32 & 0xFF) as f32 / 128.0;
    let (x, y) = (p.x + offset.0 * w + w * 0.5 - 2048.0, p.y + offset.1 * h + h * 0.5 - 2048.0);
    Some(Text { line: 0, x, y: y - 15.0, color: [byte(color[0]), byte(color[1]), byte(color[2]), alpha(a)], right: false })
}

/// FUN_003E91B8 (the career cruise's vt+0x110): a label per shown offer (the checkpoints' uids +0x1370) at its
/// marker (checkpoint +0x110, the start beacon), for the player's car at `player` (FUN_0051B808 +0x24), with the
/// fade radius `RaceActivationRadius` (+0x1394), the style +0x30 and the colour 0x6D4EF0, centred (variant 0) with
/// no offset. The lines: a filler race's (FUN_004C9D40) `nv_tokyoRaceMiniBoxMsg` in Tokyo while
/// `TokyoRacesComplete` (FUN_004C89C8) is not set, else `nv_cityRaceMiniBoxMsg`; a side quest's (record +0x06 ≥ 0)
/// `nv_<class>` (the class names 0x619A40); any other race has none. Then `CM_<race>` (the city record +0x18), the
/// race type's name (FUN_0033EBD0 on the `.loc` record's type and laps) and the prize (FUN_003240B0) as
/// `%s / %s`, and the prompt: `circle to begin` when HEADLIGHTS is on circle (FUN_0050B218) else
/// `flash to begin`.
#[allow(clippy::too_many_arguments)]
pub fn cruise_labels(
    offers: &[crate::cruise::Offer],
    open: &[crate::kb::OpenRace],
    t: &crate::career::Tables,
    strings: &crate::strings::Strings,
    radius: f32,
    color: [f32; 3],
    player: glam::Vec3,
    circle: bool,
    tokyo_done: bool,
) -> Vec<Label> {
    const CLASSES: [&str; 11] = crate::hud::VEHICLE_CLASSES;
    let prompt = start_prompt(strings, circle);
    offers
        .iter()
        .filter_map(|of| {
            let o = open.iter().find(|o| o.r.uid == of.uid)?;
            let (city, race) = (o.r.city as usize, o.r.race as usize);
            let head = if o.is_filler() {
                if !tokyo_done && o.r.city == 3 { "nv_tokyoRaceMiniBoxMsg".to_owned() } else { "nv_cityRaceMiniBoxMsg".to_owned() }
            } else if o.r.side_quest >= 0 {
                format!("nv_{}", CLASSES.get(o.r.side_quest as usize)?)
            } else {
                return None;
            };
            let name = t.races.get(city).and_then(|l| l.get(race)).map_or(String::new(), |n| strings.get(&format!("CM_{n}")).to_owned());
            let rec = t.recs.get(city).and_then(|l| l.get(race));
            let kind = rec.and_then(|r| crate::frontend::race_type_label(r.race_type, r.laps == 1)).map_or("", |k| strings.get(k));
            let detail = format!("{kind} / {}", crate::loadscreen::money(o.prize as i32));
            Some(Label {
                marker: of.start,
                player,
                radius,
                color,
                leader: false,
                offset: (0.0, 0.0),
                lines: [Some(strings.get(&head).to_owned()), Some(name), Some(detail), Some(prompt.clone())],
            })
        })
        .collect()
}

/// FUN_003E8D98 (the career cruise's vt+0x10C), for one hookman car (driver path type +8 = 2) cruising with no
/// target (state +0x1CC = 0, FUN_003FE6B8): the label at the car (its matrix translation raised by its bound's AABB
/// max y (FUN_0025D950 +0x18) + 0.25) for the player's car at `player`, with the radius DAT_00618B14 (the flash
/// range, 50 m), the style +0x30 and the colour 0x6D4EF0, right-aligned with a leader (variant 1) at the offset
/// (−0.15, −0.3). The lines from its race (FUN_003E8900: the open or put-aside record by uid): the hookman's name
/// (city record +0x2C), `CM_<race>`, the race type's name (FUN_0033EBD0) and the prize (FUN_003240B0) as
/// L"%s / %s" (0x660D62), and the prompt (`circle to begin` / `flash to begin`, FUN_0050B218).
#[allow(clippy::too_many_arguments)]
pub fn hookman_label(car: glam::Vec3, bound_top: f32, r: &crate::kb::Record, prize: f32, t: &crate::career::Tables, strings: &crate::strings::Strings, color: [f32; 3], player: glam::Vec3, circle: bool) -> Label {
    let (city, race) = (r.city as usize, r.race as usize);
    let name = t.hookmen.get(city).and_then(|l| l.get(r.hookman as usize)).map_or(String::new(), |n| strings.get(n).to_owned());
    let race_name = t.races.get(city).and_then(|l| l.get(race)).map_or(String::new(), |n| strings.get(&format!("CM_{n}")).to_owned());
    let rec = t.recs.get(city).and_then(|l| l.get(race));
    let kind = rec.and_then(|x| crate::frontend::race_type_label(x.race_type, x.laps == 1)).map_or("", |k| strings.get(k));
    let detail = format!("{kind} / {}", crate::loadscreen::money(prize as i32));
    let prompt = start_prompt(strings, circle);
    Label {
        marker: car + glam::Vec3::new(0.0, bound_top + 0.25, 0.0),
        player,
        radius: crate::hookman::FLASH_RANGE,
        color,
        leader: true,
        offset: (-0.15, -0.3),
        lines: [Some(name), Some(race_name), Some(detail), Some(prompt)],
    }
}

/// FUN_004A84D0's cruise branch (the Tournament task's vt+0x28): the label at its start marker (+0x18 → +0x24) for
/// the player's car at `player`, with the fade radius `RaceActivationRadius` (race +0x1394), the task's style +0x1C
/// and the colour 0x6D4EF0, centred (variant 0) at the offset (0, −0.3). The lines: the `NameLong` text, an empty
/// line (0x6683D2), the prize (FUN_003240B0) as `%s` (0x6682CE) or, with a `Reward`, `%s / %s` (0x6683A2) with the
/// reward's text, and the prompt (`circle to begin` / `flash to begin` by FUN_0050B218).
pub fn tournament_label(l: &crate::taskmgr::TourLabel, strings: &crate::strings::Strings, radius: f32, color: [f32; 3], player: glam::Vec3, circle: bool) -> Label {
    let prize = crate::loadscreen::money(l.prize as i32);
    let detail = match &l.reward {
        Some(r) => format!("{prize} / {}", strings.get(r)),
        None => prize,
    };
    let prompt = start_prompt(strings, circle);
    Label {
        marker: glam::Vec3::from_array(l.marker),
        player,
        radius,
        color,
        leader: false,
        offset: (0.0, -0.3),
        lines: [Some(strings.get(&l.name_long).to_owned()), Some(String::new()), Some(detail), Some(prompt)],
    }
}

// The exported mcstrings02 keys contain spaces (FUN_0050B218 chooses the binding).
fn start_prompt(strings: &crate::strings::Strings, circle: bool) -> String {
    // PC-only: the keyboard's headlights key, in the circle button's place.
    let on_keyboard = strings.get("circle to begin");
    match crate::prompts::in_context(on_keyboard, crate::prompts::Context::Drive) {
        std::borrow::Cow::Owned(t) => t,
        _ => strings.get(if circle { "circle to begin" } else { "flash to begin" }).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn label(leader: bool) -> Label {
        Label {
            marker: Vec3::ZERO,
            player: Vec3::new(0.0, 0.0, 7.2),
            radius: 8.0,
            color: [1.0, 0.52, 0.28],
            leader,
            offset: (0.0, 0.0),
            lines: [Some("a".into()), Some("b".into()), Some("c".into()), Some("d".into())],
        }
    }

    #[test]
    fn centred_label_sits_under_the_clamp_with_an_underline() {
        // The 512 × 448 frame: GS (2048, 2100) is pixel (256, 276), clamped to GS y 1875 (pixel 51).
        let p = Projected { x: 2048.0, y: 2100.0, z: 100.0, inv_w: 0.1 };
        let d = layout(&label(false), Vec3::new(0.0, 0.0, -60.0), p, (512.0, 448.0), |i| [40.0, 0.0, 0.0, 0.0][i]).unwrap();
        let ys: Vec<f32> = d.texts.iter().map(|t| t.y).collect();
        assert_eq!(ys, vec![36.0, 41.0, 46.0, 51.0]);
        // Camera 60 away: head alpha 1, mid (60 − 50) / 25 = 0.4 → 0.6; player 7.2 of 8: (7.2 − 6.4) / 1.6 = 0.5.
        assert_eq!(d.texts[0].color[3], 128.0 / 128.0);
        assert_eq!(d.texts[1].color[3], (((153 & 0xFF) + 1) >> 1) as f32 / 128.0);
        assert_eq!(d.texts[1].color[0], 255.0 / 128.0);
        // Underline: L = 45, f0 = 256 + 2.5 + 22.5 = 281, from 236 to 281 at y 56.
        assert_eq!(d.strips, vec![(vec![[236.0, 56.0], [281.0, 56.0]], [127.0 / 128.0, 66.0 / 128.0, 35.0 / 128.0, 1.0])]);
    }

    #[test]
    fn leader_label_clamps_and_points_at_the_marker() {
        let p = Projected { x: 2400.0, y: 2300.0, z: 100.0, inv_w: 0.1 };
        let d = layout(&label(true), Vec3::new(0.0, 0.0, -10.0), p, (512.0, 448.0), |_| 30.0).unwrap();
        // x min(2400, 2295) = 2295 ≥ 30 + 1800; y min(2300, 2213) = 2213: pixels (503, 389).
        assert_eq!((d.texts[0].x, d.texts[0].y), (503.0, 374.0));
        // f0 = 508 ≥ the anchor x 608 − no: 508 < 608, so one segment to the anchor (608, 476).
        assert_eq!(d.strips[1], (vec![[508.0, 394.0], [608.0, 476.0]], d.strips[0].1));
    }

    #[test]
    fn editor_text_fades_over_the_outer_half() {
        let p = Projected { x: 2048.0, y: 2048.0, z: 100.0, inv_w: 0.5 };
        let t = editor_text(glam::Vec3::new(0.0, 0.0, 30.0), [1.0, 0.2, 0.0, 1.0], 70.0, (0.0, -0.25), glam::Vec3::ZERO, p, (512.0, 448.0)).unwrap();
        assert_eq!((t.x, t.y), (256.0, 224.0 - 112.0 - 15.0));
        assert_eq!(t.color[3], 1.0);
        let far = editor_text(glam::Vec3::new(0.0, 0.0, 70.0), [1.0; 4], 70.0, (0.0, 0.0), glam::Vec3::ZERO, p, (512.0, 448.0)).unwrap();
        assert_eq!(far.color[3], 0.0);
        assert!(editor_text(glam::Vec3::ZERO, [1.0; 4], 70.0, (0.0, 0.0), glam::Vec3::ZERO, Projected { inv_w: 1.5, ..p }, (512.0, 448.0)).is_none());
    }

    #[test]
    fn projection_centres_the_view_axis() {
        let vp = glam::Mat4::perspective_rh(1.0, 512.0 / 448.0, 0.5, 1000.0) * glam::Mat4::look_at_rh(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y);
        let p = project(vp, Vec3::new(0.0, 0.0, -10.0), (512.0, 448.0));
        assert!((p.x - 2048.0).abs() < 1e-3 && (p.y - 2048.0).abs() < 1e-3);
        assert!((p.inv_w - 0.1).abs() < 1e-6 && 0.0 < p.z && p.z < 4095.0);
        // 16 near planes (8 m) away and nearer, the GS depth passes 4095.
        assert!(4095.0 < project(vp, Vec3::new(0.0, 0.0, -7.9), (512.0, 448.0)).z);
    }

    #[test]
    fn behind_or_outside_draws_nothing() {
        let l = label(false);
        assert!(layout(&l, Vec3::ZERO, Projected { x: 2048.0, y: 2048.0, z: 10.0, inv_w: 1.5 }, (512.0, 448.0), |_| 0.0).is_none());
        assert!(layout(&l, Vec3::ZERO, Projected { x: 900.0, y: 2048.0, z: 10.0, inv_w: 0.5 }, (512.0, 448.0), |_| 0.0).is_none());
    }

    #[test]
    fn both_start_prompts_resolve_in_the_exported_tables() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/strings");
        for lang in ["en", "es", "fr", "de", "it"] {
            if !dir.join(format!("mcstrings02_pal.{lang}.json")).on_disk() { continue; }
            let strings = crate::strings::Strings::load(&dir, lang);
            for circle in [false, true] {
                let prompt = start_prompt(&strings, circle);
                assert!(!prompt.is_empty() && !prompt.ends_with(" to begin"), "{lang}: {prompt}");
            }
        }
    }

    #[test]
    fn a_hookman_label_names_the_hookman_and_its_race() {
        let t = crate::career::Tables { races: vec![vec!["sd_hook".into()]], hookmen: vec![vec!["Culture_1".into()]], ..Default::default() };
        let mut r = crate::kb::Record::new(0, 0);
        r.hookman = 0;
        let strings = crate::strings::Strings::default();
        let l = hookman_label(Vec3::new(1.0, 2.0, 3.0), 1.25, &r, 500.0, &t, &strings, [1.0; 3], Vec3::ZERO, false);
        assert_eq!(l.marker, Vec3::new(1.0, 3.5, 3.0));
        assert!(l.leader && l.offset == (-0.15, -0.3) && l.radius == 50.0);
        assert_eq!(l.lines[0].as_deref(), Some("Culture_1"));
        assert_eq!(l.lines[1].as_deref(), Some("CM_sd_hook"));
        assert_eq!(l.lines[3].as_deref(), Some("flash to begin"));
    }
}

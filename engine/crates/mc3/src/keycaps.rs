//! Pictures of keyboard keys for the button prompts (PC-only, U-11): a light key with the bound key's label on its
//! top, drawn by the port from shapes and strokes. The game has no keyboard art. Every key a control map can name
//! (`controlmap::dik`) has a picture in one atlas, and a private-use character that stands for it in text.

use crate::controlmap;
use std::sync::OnceLock;
use winit::keyboard::KeyCode;

/// The first key character: `BASE` + the key's DirectInput scan code.
const BASE: u32 = 0xE000;
/// The character of an action without a key: a blank key with a dash.
pub const UNBOUND: char = '\u{E0FF}';
/// A key's height in the atlas, in pixels.
const H: f32 = 64.0;
const PAD: u32 = 2;
const ATLAS_W: u32 = 1024;

/// The character that stands for `key` in text; `UNBOUND` for a key the maps cannot name.
pub fn char_of(key: KeyCode) -> char {
    (1..0xFF).find(|&c| controlmap::dik(c) == Some(key)).and_then(|c| char::from_u32(BASE + c as u32)).unwrap_or(UNBOUND)
}

pub fn is_key(c: char) -> bool {
    (BASE..=UNBOUND as u32).contains(&(c as u32))
}

/// What is printed on the key.
pub fn label(key: KeyCode) -> String {
    use KeyCode::*;
    match key {
        ArrowUp => "↑".into(),
        ArrowDown => "↓".into(),
        ArrowLeft => "←".into(),
        ArrowRight => "→".into(),
        Enter => "↵".into(),
        Escape => "ESC".into(),
        Minus => "-".into(),
        Equal => "=".into(),
        Backspace => "BKSP".into(),
        BracketLeft => "[".into(),
        BracketRight => "]".into(),
        ControlLeft => "CTRL".into(),
        ControlRight => "R CTRL".into(),
        ShiftLeft => "SHIFT".into(),
        ShiftRight => "R SHIFT".into(),
        AltLeft => "ALT".into(),
        AltRight => "R ALT".into(),
        Semicolon => ";".into(),
        Quote => "'".into(),
        Backquote => "`".into(),
        Backslash => "\\".into(),
        Comma => ",".into(),
        Period => ".".into(),
        Slash => "/".into(),
        CapsLock => "CAPS".into(),
        PageUp => "PG UP".into(),
        PageDown => "PG DN".into(),
        Insert => "INS".into(),
        Delete => "DEL".into(),
        NumpadMultiply => "NUM *".into(),
        NumpadDivide => "NUM /".into(),
        NumpadAdd => "NUM +".into(),
        NumpadSubtract => "NUM -".into(),
        NumpadDecimal => "NUM .".into(),
        NumpadEnter => "NUM ↵".into(),
        k => {
            // KeyW, Digit1, Numpad7, F1, Space, Tab, Home, End.
            let n = format!("{k:?}");
            match (n.strip_prefix("Key").or(n.strip_prefix("Digit")), n.strip_prefix("Numpad")) {
                (Some(r), _) => r.to_string(),
                (_, Some(r)) => format!("NUM {r}"),
                _ => n.to_uppercase(),
            }
        }
    }
}

/// A character's strokes on a grid 4 wide and 6 high (y down): polylines of `xy` digit pairs, `|` between them.
fn strokes(c: char) -> &'static str {
    match c {
        'A' => "06 02 20 42 46|04 44",
        'B' => "00 06 36 45 44 33 42 41 30 00|03 33",
        'C' => "41 30 10 01 05 16 36 45",
        'D' => "00 06 26 44 42 20 00",
        'E' => "40 00 06 46|03 33",
        'F' => "40 00 06|03 33",
        'G' => "41 30 10 01 05 16 36 45 43 23",
        'H' => "00 06|40 46|03 43",
        'I' => "10 30|20 26|16 36",
        'J' => "40 45 36 16 05 04",
        'K' => "00 06|40 03 46",
        'L' => "00 06 46",
        'M' => "06 00 23 40 46",
        'N' => "06 00 46 40",
        'O' => "10 30 41 45 36 16 05 01 10",
        'P' => "06 00 30 41 42 33 03",
        'Q' => "10 30 41 45 36 16 05 01 10|24 46",
        'R' => "06 00 30 41 42 33 03|23 46",
        'S' => "41 30 10 01 02 13 33 44 45 36 16 05",
        'T' => "00 40|20 26",
        'U' => "00 05 16 36 45 40",
        'V' => "00 26 40",
        'W' => "00 16 23 36 40",
        'X' => "00 46|40 06",
        'Y' => "00 23 40|23 26",
        'Z' => "00 40 06 46",
        '0' => "10 30 41 45 36 16 05 01 10|32 14",
        '1' => "11 20 26|16 36",
        '2' => "01 10 30 41 42 06 46",
        '3' => "01 10 30 41 42 33 44 45 36 16 05|13 33",
        '4' => "36 30 04 44",
        '5' => "40 00 03 33 44 45 36 16 05",
        '6' => "41 30 10 01 05 16 36 45 44 33 03",
        '7' => "00 40 16",
        '8' => "10 30 41 42 33 13 02 01 10|13 04 05 16 36 45 44 33",
        '9' => "05 16 36 45 41 30 10 01 02 13 43",
        '-' => "03 43",
        '=' => "02 42|04 44",
        '+' => "03 43|21 25",
        '*' => "21 25|02 44|42 04",
        '[' => "30 10 16 36",
        ']' => "10 30 36 16",
        '/' => "40 06",
        '\\' => "00 46",
        ';' => "22 22|24 25 16",
        '\'' => "20 22",
        '`' => "10 22",
        ',' => "24 25 16",
        '.' => "25 26",
        '↑' => "26 20|02 20 42",
        '↓' => "20 26|04 26 44",
        '←' => "43 03|21 03 25",
        '→' => "03 43|21 43 25",
        '↵' => "40 44 04|22 04 26",
        _ => "",
    }
}

/// One key's place in the atlas (pixels) and its width over its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cap {
    x: u32,
    y: u32,
    w: u32,
}

pub struct Atlas {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    caps: Vec<(char, Cap)>,
}

impl Atlas {
    fn cap(&self, c: char) -> Cap {
        let find = |c: char| self.caps.iter().find(|(k, _)| *k == c).map(|(_, cap)| *cap);
        find(c).or_else(|| find(UNBOUND)).unwrap_or(Cap { x: 0, y: 0, w: H as u32 })
    }

    /// The key's width over its height.
    pub fn aspect(&self, c: char) -> f32 {
        self.cap(c).w as f32 / H
    }

    /// The key's rectangle in texture coordinates (u0, v0, u1, v1).
    pub fn uv(&self, c: char) -> [f32; 4] {
        let k = self.cap(c);
        let (w, h) = (self.width as f32, self.height as f32);
        [k.x as f32 / w, k.y as f32 / h, (k.x + k.w) as f32 / w, (k.y as f32 + H) / h]
    }
}

/// The atlas on the 2D layer.
pub fn texture(ui: &mut mc3_render::ui::UiLayer, device: &wgpu::Device, queue: &wgpu::Queue) -> mc3_render::ui::UiTexture {
    let a = atlas();
    ui.shared_texture(device, queue, "keycaps", (a.width, a.height, &a.rgba))
}

/// Every key's picture, drawn once.
pub fn atlas() -> &'static Atlas {
    static ATLAS: OnceLock<Atlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        let keys = (1..0xFF).filter_map(|c| Some((char::from_u32(BASE + c as u32)?, label(controlmap::dik(c)?))));
        let art: Vec<(char, Art)> = keys.chain([(UNBOUND, "-".to_string())]).map(|(c, l)| (c, Art::new(&l))).collect();
        let (mut x, mut y) = (PAD, PAD);
        let mut caps = Vec::new();
        for (c, a) in &art {
            if ATLAS_W < x + a.width + PAD {
                (x, y) = (PAD, y + H as u32 + 2 * PAD);
            }
            caps.push((*c, Cap { x, y, w: a.width }));
            x += a.width + 2 * PAD;
        }
        let (width, height) = (ATLAS_W, (y + H as u32 + PAD).next_multiple_of(4));
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for ((_, a), (_, cap)) in art.iter().zip(&caps) {
            for py in 0..H as u32 {
                for px in 0..a.width {
                    let at = (((cap.y + py) * width + cap.x + px) * 4) as usize;
                    rgba[at..at + 4].copy_from_slice(&a.pixel(px as f32 + 0.5, py as f32 + 0.5));
                }
            }
        }
        Atlas { width, height, rgba, caps }
    })
}

/// One key laid out: its width, the label's segments and their half width, in pixels.
struct Art {
    width: u32,
    segments: Vec<[f32; 4]>,
    half: f32,
}

impl Art {
    fn new(label: &str) -> Art {
        // Labels of one, up to three and more characters: the height of a letter.
        let height = match label.chars().count() {
            1 => 27.0,
            2 | 3 => 22.0,
            _ => 19.0,
        };
        let u = height / 6.0;
        let (gap, space) = (1.9 * u, 1.6 * u);
        let mut pen = 0.0;
        let mut segments = Vec::new();
        for c in label.chars() {
            if c == ' ' {
                pen += space;
                continue;
            }
            for line in strokes(c).split('|') {
                let points: Vec<(f32, f32)> = line.split(' ').filter_map(|p| Some((p.get(0..1)?.parse().ok()?, p.get(1..2)?.parse().ok()?))).collect();
                for p in points.windows(2) {
                    segments.push([pen + p[0].0 * u, p[0].1 * u, pen + p[1].0 * u, p[1].1 * u]);
                }
            }
            pen += 4.0 * u + gap;
        }
        let text = (pen - gap).max(0.0);
        let width = (text + 30.0).max(H).ceil();
        // Centred on the key's top.
        let (ox, oy) = ((width - text) * 0.5, TOP + (H - BOTTOM - TOP - height) * 0.5);
        for s in &mut segments {
            *s = [s[0] + ox, s[1] + oy, s[2] + ox, s[3] + oy];
        }
        Art { width: width as u32, segments, half: height * 0.095 }
    }

    fn pixel(&self, x: f32, y: f32) -> [u8; 4] {
        let w = self.width as f32;
        // Coverage of a shape whose edge is at distance 0 (negative inside).
        let cover = |d: f32| (0.5 - d).clamp(0.0, 1.0);
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
        let outer = cover(rounded(x, y, [1.0, 1.0, w - 1.0, H - 1.0], 11.0));
        let side = cover(rounded(x, y, [3.5, 3.5, w - 3.5, H - 3.5], 9.0));
        let top = cover(rounded(x, y, [7.0, TOP, w - 7.0, H - BOTTOM], 7.0));
        let ink = cover(self.segments.iter().map(|s| segment(x, y, s)).fold(f32::MAX, f32::min) - self.half);
        let mut c = [26.0, 28.0, 33.0];
        c = mix(c, mix([188.0, 192.0, 200.0], [132.0, 136.0, 146.0], y / H), side);
        c = mix(c, mix([252.0; 3], [226.0, 229.0, 234.0], y / H), top);
        c = mix(c, [22.0, 24.0, 28.0], ink);
        [c[0] as u8, c[1] as u8, c[2] as u8, (outer * 255.0) as u8]
    }
}

/// The key top's distance from the key's upper and lower edges.
const TOP: f32 = 5.5;
const BOTTOM: f32 = 13.0;

fn rounded(x: f32, y: f32, [x0, y0, x1, y1]: [f32; 4], r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let (dx, dy) = ((x - cx).abs() - (x1 - x0) * 0.5 + r, (y - cy).abs() - (y1 - y0) * 0.5 + r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

fn segment(x: f32, y: f32, &[x0, y0, x1, y1]: &[f32; 4]) -> f32 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let n = dx * dx + dy * dy;
    let t = if n == 0.0 { 0.0 } else { (((x - x0) * dx + (y - y0) * dy) / n).clamp(0.0, 1.0) };
    (x - x0 - dx * t).hypot(y - y0 - dy * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bindable_key_has_a_labelled_picture() {
        let a = atlas();
        let mut labels = std::collections::HashSet::new();
        for k in (1..0xFF).filter_map(controlmap::dik) {
            let l = label(k);
            assert!(l.chars().all(|c| c == ' ' || !strokes(c).is_empty()), "{k:?}: {l} has an undrawn character");
            assert!(labels.insert(l.clone()), "{l} names two keys");
            let c = char_of(k);
            assert!(is_key(c) && c != UNBOUND, "{k:?}");
            let [u0, v0, u1, v1] = a.uv(c);
            assert!(0.0 <= u0 && u0 < u1 && u1 <= 1.0 && 0.0 <= v0 && v0 < v1 && v1 <= 1.0);
        }
        // A wide label takes a wider key; a letter's key is square.
        assert_eq!(a.aspect(char_of(KeyCode::KeyW)), 1.0);
        assert_eq!(a.aspect(char_of(KeyCode::Enter)), 1.0);
        assert!(1.5 < a.aspect(char_of(KeyCode::Space)));
    }

    #[test]
    fn a_key_is_light_with_dark_ink_and_clear_corners() {
        let art = Art::new("I");
        assert_eq!(art.pixel(0.5, 0.5)[3], 0);
        assert_eq!(art.pixel(32.0, 27.0), [22, 24, 28, 255]);
        assert!(230 < art.pixel(14.0, 27.0)[0]);
    }
}

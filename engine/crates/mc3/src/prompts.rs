//! Button prompts for the keyboard (PC-only, U-11). The game names its pad's buttons in three ways: symbol characters
//! in its strings (`⊗`), words (`START button`, in five languages) and pictures in its movies and HUD. While the
//! keyboard is in use each becomes the picture of the key (`keycaps`) that does the same, from the current bindings.
//! The strings themselves stay as they are: text is rewritten where it is laid out, so a prompt follows a new
//! binding, or a pad being picked up, at once.

use crate::controlmap::{self, KeyboardMap};
use crate::keycaps;
use std::borrow::Cow;
use std::cell::Cell;
use std::sync::RwLock;
use winit::keyboard::KeyCode;

/// What a pad button means where a prompt names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Context {
    /// The button itself: the menus and every screen that reads the pad's word.
    #[default]
    Menu,
    /// Driving with the game's default pad map (`psx2_controls_automatic_a`), as the tutorials' subtitles and the
    /// race markers speak of it.
    Drive,
    /// Driving with the hydraulics on (`controlmap::hydraulics_bindings`): the shoulder buttons are the wheels.
    Hydraulics,
}

#[derive(Default)]
struct State {
    keyboard: bool,
    /// A name is being typed: letters are text, so the prompts name the editing keys.
    typing: bool,
    map: KeyboardMap,
}

static STATE: RwLock<Option<State>> = RwLock::new(None);

thread_local! {
    static PAD_NAMES: Cell<bool> = const { Cell::new(false) };
}

fn update(f: impl FnOnce(&mut State)) {
    f(STATE.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(State::default));
}

fn read<T>(f: impl FnOnce(&State) -> T) -> Option<T> {
    if PAD_NAMES.get() {
        return None;
    }
    STATE.read().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|s| s.keyboard).map(f)
}

/// The bindings the prompts show.
pub fn set_map(map: &KeyboardMap) {
    update(|s| s.map = map.clone());
}

/// Whether the keyboard (else a pad) was used last.
pub fn set_keyboard(on: bool) {
    if STATE.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|s| s.keyboard != on) {
        update(|s| s.keyboard = on);
    }
}

pub fn set_typing(on: bool) {
    if STATE.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.typing != on) {
        update(|s| s.typing = on);
    }
}

/// Runs `f` with the pad's own names: the controller screen, which is about the pad.
pub fn with_pad_names<T>(f: impl FnOnce() -> T) -> T {
    let before = PAD_NAMES.replace(true);
    let r = f();
    PAD_NAMES.set(before);
    r
}

/// `text` as the menus show it.
pub fn menu(text: &str) -> Cow<'_, str> {
    in_context(text, Context::Menu)
}

/// `text` with its button names as key characters while the keyboard is in use, else as it is.
pub fn in_context(text: &str, context: Context) -> Cow<'_, str> {
    if !may_name_a_button(text) {
        return Cow::Borrowed(text);
    }
    read(|s| rewrite(text, context, s)).map_or(Cow::Borrowed(text), Cow::Owned)
}

/// The key character for pad button `bit` in the menus, while the keyboard is in use.
pub fn key_for(bit: u32) -> Option<char> {
    read(|s| s.key(Context::Menu, bit))
}

impl State {
    fn key(&self, context: Context, bit: u32) -> char {
        if self.typing && context == Context::Menu {
            let edit = match bit {
                CROSS => Some(KeyCode::Enter),
                TRIANGLE => Some(KeyCode::Escape),
                L1 => Some(KeyCode::Backspace),
                R1 => Some(KeyCode::Space),
                _ => None,
            };
            if let Some(k) = edit {
                return keycaps::char_of(k);
            }
        }
        action(context, bit).and_then(|a| self.map.keys(a).first()).map_or(keycaps::UNBOUND, |&k| keycaps::char_of(k))
    }

    fn action_key(&self, action: &str) -> char {
        self.map.keys(action).first().map_or(keycaps::UNBOUND, |&k| keycaps::char_of(k))
    }
}

const L2: u32 = 1;
const R2: u32 = 2;
const L1: u32 = 4;
const R1: u32 = 8;
const TRIANGLE: u32 = 0x10;
const CIRCLE: u32 = 0x20;
const CROSS: u32 = 0x40;
const SQUARE: u32 = 0x80;
const SELECT: u32 = 0x100;
const L3: u32 = 0x200;
const R3: u32 = 0x400;
const START: u32 = 0x800;
const UP: u32 = 0x1000;
const RIGHT: u32 = 0x2000;
const DOWN: u32 = 0x4000;
const LEFT: u32 = 0x8000;

/// The keyboard map's action that does what pad button `bit` does.
fn action(context: Context, bit: u32) -> Option<&'static str> {
    let shared = |bit| match bit {
        CROSS => Some("GAS"),
        SQUARE => Some("BRAKE"),
        TRIANGLE => Some("CAM_UP"),
        CIRCLE => Some("HEADLIGHTS"),
        L3 => Some("IN_ZONE"),
        R3 => Some("HORN"),
        SELECT => Some("PC_SELECT"),
        START => Some("PAUSE"),
        LEFT => Some("CAM_PAN_LEFT"),
        RIGHT => Some("CAM_PAN_RIGHT"),
        DOWN => Some("HYDRAULICS"),
        _ => None,
    };
    match context {
        Context::Menu => controlmap::MENU_KEYS.iter().find(|(_, b)| *b == bit).map(|(a, _)| *a),
        Context::Drive => match bit {
            L1 => Some("WEIGHT_XFER"),
            R1 => Some("HANDBRAKE"),
            L2 => Some("LOOKBACK"),
            R2 => Some("NITRO"),
            b => shared(b),
        },
        Context::Hydraulics => match bit {
            L1 => Some("WHEEL_FRONT_LEFT"),
            R1 => Some("WHEEL_FRONT_RIGHT"),
            L2 => Some("WHEEL_BACK_LEFT"),
            R2 => Some("WHEEL_BACK_RIGHT"),
            b => shared(b),
        },
    }
}

/// The game's fonts' button symbols (strings.md; the string ids `XButton`, `Circle`, `Square`, `Triangle`, `L1`, …).
fn symbol(c: char) -> Option<u32> {
    Some(match c {
        '\u{2297}' => CROSS,
        '\u{3007}' => CIRCLE,
        '\u{20DE}' => SQUARE,
        '\u{2206}' => TRIANGLE,
        '\u{2514}' => L1,
        '\u{255A}' => L2,
        '\u{2518}' => R1,
        '\u{255D}' => R2,
        _ => return None,
    })
}

/// Buttons named by their letters. `X` is only a button beside the word for one.
const TOKENS: [(&str, u32); 9] =
    [("SELECT", SELECT), ("START", START), ("L1", L1), ("L2", L2), ("L3", L3), ("R1", R1), ("R2", R2), ("R3", R3), ("X", CROSS)];
/// The word for a button before its name (French, Italian, Spanish: kept) or after it (English, German: dropped, the
/// picture says it).
const BEFORE: [&str; 3] = ["touche ", "tasto ", "botón "];
const AFTER: [&str; 2] = [" button", "-taste"];

/// The direction buttons' names (string ids `DPad …`, and the subtitles'), the longer first.
const DIRECTIONS: [(&str, &[u32]); 52] = [
    ("left or right directional buttons", &[LEFT, RIGHT]),
    ("left and right directional buttons", &[LEFT, RIGHT]),
    // `… left or right directional` / `buttons will …`, over two subtitles.
    ("left or right directional", &[LEFT, RIGHT]),
    ("touches directionnelles gauche et droite", &[LEFT, RIGHT]),
    ("directionnelles gauche et droite", &[LEFT, RIGHT]),
    ("richtungstasten links", &[LEFT]),
    ("tasti direzionali sinistra e destra", &[LEFT, RIGHT]),
    ("botones de dirección izquierdo y derecho", &[LEFT, RIGHT]),
    ("botones de dirección izquierdo o derecho", &[LEFT, RIGHT]),
    ("botones de dirección izquierdo", &[LEFT]),
    ("left/right directional buttons", &[LEFT, RIGHT]),
    ("up/down directional buttons", &[UP, DOWN]),
    ("up directional button", &[UP]),
    ("down directional button", &[DOWN]),
    ("left directional button", &[LEFT]),
    ("right directional button", &[RIGHT]),
    ("directional buttons", &[]),
    ("touches directionnelles gauche/droite", &[LEFT, RIGHT]),
    ("touches directionnelles haut/bas", &[UP, DOWN]),
    ("touches directionnelles", &[]),
    ("touche directionnelle haut", &[UP]),
    ("touche directionnelle bas", &[DOWN]),
    ("touche directionnelle gauche", &[LEFT]),
    ("touche directionnelle droite", &[RIGHT]),
    ("directionnelle haut", &[UP]),
    ("directionnelle bas", &[DOWN]),
    ("directionnelle gauche", &[LEFT]),
    ("directionnelle droite", &[RIGHT]),
    ("richtungstasten links/rechts", &[LEFT, RIGHT]),
    ("richtungstasten oben/unten", &[UP, DOWN]),
    ("richtungstasten", &[]),
    ("richtungstaste oben", &[UP]),
    ("richtungstaste unten", &[DOWN]),
    ("richtungstaste links", &[LEFT]),
    ("richtungstaste rechts", &[RIGHT]),
    ("tasti direzionali sinistra/destra", &[LEFT, RIGHT]),
    ("tasti direzionali su/giù", &[UP, DOWN]),
    ("tasti direzionali", &[]),
    ("tasto direzionale su", &[UP]),
    ("tasto direzionale giù", &[DOWN]),
    ("tasto direzionale sinistro", &[LEFT]),
    ("tasto direzionale destro", &[RIGHT]),
    ("botones de dirección izquierda/derecha", &[LEFT, RIGHT]),
    ("botones de dirección arr./ab.", &[UP, DOWN]),
    ("botones de dirección", &[]),
    ("botón de dirección arriba", &[UP]),
    ("botón de dirección abajo", &[DOWN]),
    ("botón de dirección izquierdo", &[LEFT]),
    ("botón de dirección derecho", &[RIGHT]),
    ("de dirección izquierdo", &[LEFT]),
    ("de dirección derecho", &[RIGHT]),
    ("de dirección abajo", &[DOWN]),
];
/// The left stick, which steers. The hill camera's subtitles (`thill`) push it up, which no key does.
const STEER: [&str; 4] = ["left analog stick", "joystick analogique gauche", "levetta analogica sinistra", "joystick analógico izquierdo"];

/// Whether `text` can hold a button's name: most text is drawn without a second look.
fn may_name_a_button(text: &str) -> bool {
    text.chars().any(|c| symbol(c).is_some())
        || ["utton", "ouche", "irection", "irezional", "irecci", "aste", "asto", "otón", "L1", "L2", "L3", "R1", "R2", "R3", "nalog", "nalóg"].iter().any(|w| text.contains(w))
}

/// `rest` without `word` at its start, the case ignored.
fn strip<'a>(rest: &'a str, word: &str) -> Option<&'a str> {
    let mut r = rest.chars();
    for w in word.chars() {
        if r.next().is_none_or(|c| !c.to_lowercase().eq(w.to_lowercase())) {
            return None;
        }
    }
    Some(r.as_str())
}

fn rewrite(text: &str, context: Context, state: &State) -> String {
    let ends_word = |rest: &str| rest.chars().next().is_none_or(|c| !c.is_alphanumeric());
    // A letter name at the start of `rest`: its button and what follows.
    let token = |rest: &str| TOKENS.iter().find_map(|&(t, bit)| Some((bit, rest.strip_prefix(t)?)).filter(|(_, r)| ends_word(r))).map(|(b, r)| (b, text.len() - r.len()));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut word = true;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        if let Some(bit) = symbol(c) {
            out.push(state.key(context, bit));
            at += c.len_utf8();
            word = true;
            continue;
        }
        if word {
            if let Some((bits, r)) = DIRECTIONS.iter().find_map(|(d, bits)| Some((bits, strip(rest, d).filter(|r| ends_word(r))?))) {
                let all: &[u32] = if context == Context::Menu { &[UP, DOWN, LEFT, RIGHT] } else { &[LEFT, RIGHT] };
                out.extend(if bits.is_empty() { all } else { bits }.iter().map(|&b| state.key(context, b)));
                at = text.len() - r.len();
                continue;
            }
            if context == Context::Drive
                && let Some(r) = STEER.iter().find_map(|s| strip(rest, s).filter(|r| ends_word(r)))
            {
                out.extend(["STEER_LEFT", "STEER_RIGHT"].map(|a| state.action_key(a)));
                at = text.len() - r.len();
                continue;
            }
            if let Some((bit, end)) = BEFORE.iter().find_map(|w| token(strip(rest, w)?)) {
                let noun = text[at..end].find(' ').map_or(0, |i| i + 1);
                out.push_str(&text[at..at + noun]);
                out.push(state.key(context, bit));
                at = end;
                continue;
            }
            if let Some((bit, end)) = token(rest) {
                let after = AFTER.iter().find_map(|w| strip(&text[end..], w).filter(|r| ends_word(r)));
                let end = match after {
                    Some(r) => Some(text.len() - r.len()),
                    // The subtitles list buttons: `L1, L2, R1 and R2 button`.
                    None => (context != Context::Menu && !matches!(bit, CROSS | SELECT | START)).then_some(end),
                };
                if let Some(end) = end {
                    out.push(state.key(context, bit));
                    at = end;
                    continue;
                }
            }
        }
        out.push(c);
        at += c.len_utf8();
        word = !c.is_alphanumeric();
    }
    out
}

/// The pad buttons painted in the game's movies: FNV-1a of a bitmap's size and pixels, and the button's bit. The same
/// picture is in many packs (the squares and circles in every paint shop's).
const ICONS: [(u64, u32); 10] = [
    (0x1f05_e0bd_4433_9931, CROSS),
    (0xe4b4_efce_ddb1_7eff, CROSS),
    (0x3d1f_8c88_6e5a_d0ce, CROSS),
    (0x2987_c178_5841_5d1e, TRIANGLE),
    (0x825d_4632_b310_84bb, TRIANGLE),
    (0x4b67_6f4c_9a29_e04f, TRIANGLE),
    (0xb799_312f_f960_d878, SQUARE),
    (0x04e5_87e6_ae1c_ed5a, SQUARE),
    (0x86af_2ed4_28e4_c5f6, CIRCLE),
    (0x69f4_ab20_de13_ee9b, BLANK),
];
/// `icon` of the bare button in the nav system's movies (navsys 29, navsys_t 25), on which they draw the symbol.
pub const BLANK: u32 = 0;

/// The pad button a movie's text names on its own: the plates of the shoulder buttons and SELECT.
pub fn button_name(text: &str) -> Option<u32> {
    plates().find(|(t, _)| *t == text.trim()).map(|(_, bit)| bit)
}

/// The names `button_name` knows, with their buttons.
pub fn plates() -> impl Iterator<Item = (&'static str, u32)> {
    TOKENS.into_iter().filter(|(_, bit)| *bit != CROSS)
}

/// The pad button a movie bitmap of this size shows.
pub fn icon(width: u32, height: u32, rgba: &[u8]) -> Option<u32> {
    let h = hash(width, height, rgba);
    ICONS.iter().find(|(k, _)| *k == h).map(|&(_, bit)| bit)
}

fn hash(width: u32, height: u32, rgba: &[u8]) -> u64 {
    [width, height].iter().flat_map(|v| v.to_le_bytes()).chain(rgba.iter().copied()).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State { keyboard: true, typing: false, map: KeyboardMap::default().with_port_keys() }
    }

    fn keys(k: &[KeyCode]) -> String {
        k.iter().map(|&k| keycaps::char_of(k)).collect()
    }

    #[test]
    fn symbols_and_words_become_keys() {
        let s = state();
        let menu = |t: &str| rewrite(t, Context::Menu, &s);
        let k = |c: KeyCode| keycaps::char_of(c);
        assert_eq!(menu("⊗: Place / ∆ Back"), format!("{}: Place / {} Back", k(KeyCode::Enter), k(KeyCode::KeyB)));
        assert_eq!(menu("Press START button"), format!("Press {}", k(KeyCode::KeyP)));
        assert_eq!(menu("SELECT-Taste: Hilfe"), format!("{}: Hilfe", k(KeyCode::KeyM)));
        assert_eq!(menu("Botón R3 para ocultar"), format!("Botón {} para ocultar", k(KeyCode::KeyH)));
        assert_eq!(menu("Tasto R1/ Tasto L1: zoom"), format!("Tasto {}/ Tasto {}: zoom", k(KeyCode::PageDown), k(KeyCode::PageUp)));
        assert_eq!(menu("directional buttons: size"), format!("{}: size", keys(&[KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight])));
        // Not buttons.
        for t in ["SELECT", "START RACE", "VW Golf R32", "XL1 X", "Select a car", "GLR1 L10"] {
            assert_eq!(menu(t), t);
        }
    }

    #[test]
    fn subtitles_name_what_the_button_does() {
        let s = state();
        let k = |c: KeyCode| keycaps::char_of(c);
        let mut m = state();
        m.map.actions.insert("GAS".into(), vec![KeyCode::KeyI]);
        assert_eq!(rewrite("the gas, the X button, ", Context::Drive, &m), format!("the gas, the {}, ", k(KeyCode::KeyI)));
        assert_eq!(rewrite("touche L1, touche L2", Context::Drive, &s), rewrite("touche L1, touche L2", Context::Drive, &s));
        assert_eq!(rewrite("L1, L2, R1 and R2 button.", Context::Hydraulics, &s), format!("{}, {}, {} and {}.", k(KeyCode::Numpad7), k(KeyCode::Numpad1), k(KeyCode::Numpad9), k(KeyCode::Numpad3)));
        assert_eq!(rewrite("Steer using the left analog stick.", Context::Drive, &s), format!("Steer using the {}.", keys(&[KeyCode::ArrowLeft, KeyCode::ArrowRight])));
        assert_eq!(rewrite("down directional button.", Context::Drive, &s), format!("{}.", k(KeyCode::KeyG)));
        m.map.actions.insert("NITRO".into(), Vec::new());
        assert_eq!(rewrite("(R2 button)", Context::Drive, &m), format!("({})", keycaps::UNBOUND));
    }

    #[test]
    fn plates_name_their_button() {
        assert_eq!(["L1", " SELECT ", "R2", "X", "START RACE", ""].map(button_name), [Some(L1), Some(SELECT), Some(R2), None, None, None]);
    }

    #[test]
    fn typing_names_the_editing_keys() {
        let s = State { typing: true, ..state() };
        assert_eq!(rewrite("⊗∆└", Context::Menu, &s), keys(&[KeyCode::Enter, KeyCode::Escape, KeyCode::Backspace]));
        assert_eq!(rewrite("∆", Context::Drive, &State { map: KeyboardMap::default(), ..state() }), keycaps::UNBOUND.to_string());
    }

    #[test]
    fn the_pads_names_stay_on_its_own_screen() {
        assert!(with_pad_names(|| key_for(CROSS)).is_none());
    }
}

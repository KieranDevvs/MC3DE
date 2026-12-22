//! The game's control maps (`tune/controller/*.map`, exported by `mc3de audio`). The PC keyboard map
//! (`pc_controls_keyboard_only.map`, shipped on the PS2 disc from the unreleased PC port) binds each action to a
//! DirectInput scan code (DVC 0 = keyboard): e.g. GAS 200 = Up, BRAKE 208 = Down, STEER_LEFT 203 = Left,
//! STEER_RIGHT 205 = Right, HANDBRAKE 57 = Space, SHIFT_UP 18 = E, SHIFT_DOWN 16 = Q, NITRO 45 = X.

use mc3_assets::tune::Tune;
use std::collections::HashMap;
use std::path::Path;
use winit::keyboard::KeyCode;

/// DirectInput scan code (DIK_*) → winit key.
pub fn dik(code: i32) -> Option<KeyCode> {
    use KeyCode::*;
    Some(match code {
        1 => Escape,
        2 => Digit1,
        3 => Digit2,
        4 => Digit3,
        5 => Digit4,
        6 => Digit5,
        7 => Digit6,
        8 => Digit7,
        9 => Digit8,
        10 => Digit9,
        11 => Digit0,
        12 => Minus,
        13 => Equal,
        14 => Backspace,
        15 => Tab,
        16 => KeyQ,
        17 => KeyW,
        18 => KeyE,
        19 => KeyR,
        20 => KeyT,
        21 => KeyY,
        22 => KeyU,
        23 => KeyI,
        24 => KeyO,
        25 => KeyP,
        26 => BracketLeft,
        27 => BracketRight,
        28 => Enter,
        29 => ControlLeft,
        30 => KeyA,
        31 => KeyS,
        32 => KeyD,
        33 => KeyF,
        34 => KeyG,
        35 => KeyH,
        36 => KeyJ,
        37 => KeyK,
        38 => KeyL,
        39 => Semicolon,
        40 => Quote,
        41 => Backquote,
        42 => ShiftLeft,
        43 => Backslash,
        44 => KeyZ,
        45 => KeyX,
        46 => KeyC,
        47 => KeyV,
        48 => KeyB,
        49 => KeyN,
        50 => KeyM,
        51 => Comma,
        52 => Period,
        53 => Slash,
        54 => ShiftRight,
        56 => AltLeft,
        57 => Space,
        59 => F1,
        60 => F2,
        61 => F3,
        62 => F4,
        63 => F5,
        64 => F6,
        65 => F7,
        66 => F8,
        67 => F9,
        68 => F10,
        55 => NumpadMultiply,
        58 => CapsLock,
        71 => Numpad7,
        72 => Numpad8,
        73 => Numpad9,
        75 => Numpad4,
        76 => Numpad5,
        77 => Numpad6,
        79 => Numpad1,
        80 => Numpad2,
        81 => Numpad3,
        74 => NumpadSubtract,
        78 => NumpadAdd,
        82 => Numpad0,
        83 => NumpadDecimal,
        87 => F11,
        88 => F12,
        156 => NumpadEnter,
        157 => ControlRight,
        181 => NumpadDivide,
        184 => AltRight,
        199 => Home,
        200 => ArrowUp,
        201 => PageUp,
        203 => ArrowLeft,
        205 => ArrowRight,
        207 => End,
        208 => ArrowDown,
        209 => PageDown,
        210 => Insert,
        211 => Delete,
        _ => return None,
    })
}

/// Action → keys, from `map0` and `map1` of a PC keyboard map.
#[derive(Clone, Debug, Default)]
pub struct KeyboardMap {
    pub actions: HashMap<String, Vec<KeyCode>>,
}

impl KeyboardMap {
    pub fn load(path: &Path) -> anyhow::Result<KeyboardMap> {
        Ok(Self::from_tune(&Tune::load(path)?))
    }

    pub fn from_tune(tune: &Tune) -> KeyboardMap {
        let mut actions: HashMap<String, Vec<KeyCode>> = HashMap::new();
        for map in ["map0", "map1"] {
            for action in ACTIONS {
                let dvc = tune.get(&format!("{map}.{action}_DVC")).and_then(|v| v.first()?.parse::<i32>().ok());
                let key = tune.get(&format!("{map}.{action}_KEY")).and_then(|v| v.first()?.parse::<i32>().ok());
                if let (Some(0), Some(k)) = (dvc, key) {
                    if let Some(code) = dik(k) {
                        actions.entry(action.to_string()).or_default().push(code);
                    }
                }
            }
        }
        KeyboardMap { actions }
    }

    pub fn keys(&self, action: &str) -> &[KeyCode] {
        self.actions.get(action).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The map with the port's own keys (`PORT_KEYS`) after the file's (U-11).
    pub fn with_port_keys(mut self) -> KeyboardMap {
        for (action, keys) in PORT_KEYS {
            let have = self.actions.entry(action.to_string()).or_default();
            // The menus' keys are the file's when it has any.
            if needed(action) && !have.is_empty() {
                continue;
            }
            have.extend(keys.iter().filter(|k| !have.contains(k)).copied().collect::<Vec<_>>());
        }
        self
    }

    /// Whether `key` is bound to an action the engine reads.
    pub fn uses(&self, key: KeyCode) -> bool {
        KEY_ROWS.iter().any(|r| self.keys(r.action).contains(&key))
    }

    /// `key` made row `row`'s only key (U-11). An action with that key in the same place (`KeyRow::place`) loses it;
    /// one left without any takes the key this row had. Returns the actions that changed.
    pub fn assign(&mut self, row: usize, key: KeyCode) -> Vec<&'static str> {
        let KeyRow { action, place, .. } = KEY_ROWS[row];
        let old = self.keys(action).to_vec();
        let mut changed = vec![action];
        self.actions.insert(action.to_string(), vec![key]);
        for r in KEY_ROWS.iter().filter(|r| r.action != action && r.place & place != 0) {
            let keys = self.actions.entry(r.action.to_string()).or_default();
            if keys.contains(&key) {
                keys.retain(|&k| k != key);
                if keys.is_empty() {
                    keys.extend(old.iter().copied().find(|&k| k != key));
                }
                changed.push(r.action);
            }
        }
        changed
    }

    /// Row `row` without a key; false for an action the menus need.
    pub fn clear(&mut self, row: usize) -> bool {
        let action = KEY_ROWS[row].action;
        if needed(action) {
            return false;
        }
        self.actions.insert(action.to_string(), Vec::new());
        true
    }

    /// Applies the settings' `key_bindings`: each listed action's keys replace the map's. Returns the problems
    /// (unknown actions or key names) for logging; a binding with no valid key leaves the action unbound.
    pub fn rebind(&mut self, bindings: &std::collections::BTreeMap<String, Vec<String>>) -> Vec<String> {
        let mut problems = Vec::new();
        for (action, names) in bindings {
            if !ACTIONS.contains(&action.as_str()) {
                problems.push(format!("unknown action {action}"));
                continue;
            }
            let keys = names
                .iter()
                .filter_map(|n| key_by_name(n).or_else(|| {
                    problems.push(format!("{action}: unknown key {n}"));
                    None
                }))
                .collect();
            self.actions.insert(action.clone(), keys);
        }
        for (action, keys) in PORT_KEYS.iter().filter(|(a, _)| needed(a)) {
            if self.keys(action).is_empty() {
                self.actions.insert(action.to_string(), keys.to_vec());
            }
        }
        problems
    }
}

/// A key by its winit `KeyCode` name ("KeyW", "ArrowUp", "Space"), among the keys a DirectInput map can bind.
pub fn key_by_name(name: &str) -> Option<KeyCode> {
    (0..256).filter_map(dik).find(|k| format!("{k:?}").eq_ignore_ascii_case(name))
}

/// The actions in the game's control maps.
pub const ACTIONS: &[&str] = &[
    "STEER_LEFT", "STEER_RIGHT", "GAS", "BRAKE", "SHIFT_UP", "SHIFT_DOWN", "HANDBRAKE", "WEIGHT_XFER", "NITRO", "LOOKBACK",
    "CAM_UP", "CAM_DOWN", "MAP", "MAP_ZOOM_IN", "MAP_ZOOM_OUT", "HEADLIGHTS", "HORN", "PAUSE", "TALK", "MUSIC_UP", "MUSIC_DOWN",
    "POPUP_LEFT", "POPUP_RIGHT", "POPUP_UP", "POPUP_DOWN", "POPUP_SELECT", "POPUP_BACK", "IN_ZONE",
    // Read by the engine but not in the PC map (the PS2 maps' names), then the port's own (U-11).
    "HYDRAULICS", "WHEEL_FRONT_LEFT", "WHEEL_FRONT_RIGHT", "WHEEL_BACK_LEFT", "WHEEL_BACK_RIGHT", "CAM_PAN_LEFT",
    "CAM_PAN_RIGHT", "PC_RESET", "PC_SELECT", "PC_SQUARE", "PC_CIRCLE", "PC_L1", "PC_R1", "PC_L2", "PC_R2", "PC_L3", "PC_R3",
];

/// The pad's buttons on the keyboard in the menus: action and the button's bit. The PC map has keys for the first
/// seven; the other nine buttons, which screens also read, are the port's (U-11).
pub const MENU_KEYS: [(&str, u32); 16] = [
    ("POPUP_UP", 0x1000), ("POPUP_DOWN", 0x4000), ("POPUP_LEFT", 0x8000), ("POPUP_RIGHT", 0x2000), ("POPUP_SELECT", 0x40),
    ("POPUP_BACK", 0x10), ("PAUSE", 0x800), ("PC_SELECT", 0x100), ("PC_SQUARE", 0x80), ("PC_CIRCLE", 0x20), ("PC_L1", 0x4),
    ("PC_R1", 0x8), ("PC_L2", 0x1), ("PC_R2", 0x2), ("PC_L3", 0x200), ("PC_R3", 0x400),
];

/// Keys the port adds to the PC map's (U-11): W A S D beside its arrows, and keys for the actions it does not have.
/// The menus' own are repeated so they work without the file.
const PORT_KEYS: [(&str, &[KeyCode]); 29] = {
    use KeyCode::*;
    [
        ("GAS", &[ArrowUp, KeyW]), ("BRAKE", &[ArrowDown, KeyS]), ("STEER_LEFT", &[ArrowLeft, KeyA]), ("STEER_RIGHT", &[ArrowRight, KeyD]),
        ("HANDBRAKE", &[Space]), ("HYDRAULICS", &[KeyG]), ("WHEEL_FRONT_LEFT", &[Numpad7]), ("WHEEL_FRONT_RIGHT", &[Numpad9]),
        ("WHEEL_BACK_LEFT", &[Numpad1]), ("WHEEL_BACK_RIGHT", &[Numpad3]), ("CAM_PAN_LEFT", &[Comma]), ("CAM_PAN_RIGHT", &[Period]),
        ("PC_RESET", &[KeyR]), ("PC_SELECT", &[KeyM]), ("PC_SQUARE", &[Delete]), ("PC_CIRCLE", &[KeyF]), ("PC_L1", &[PageUp]),
        ("PC_R1", &[PageDown]), ("PC_L2", &[Home]), ("PC_R2", &[End]), ("PC_L3", &[KeyC]), ("PC_R3", &[KeyH]),
        ("POPUP_UP", &[ArrowUp]), ("POPUP_DOWN", &[ArrowDown]), ("POPUP_LEFT", &[ArrowLeft]), ("POPUP_RIGHT", &[ArrowRight]),
        ("POPUP_SELECT", &[Enter]), ("POPUP_BACK", &[KeyB]), ("PAUSE", &[KeyP]),
    ]
};

/// Where an action's key counts, as bits: 1 driving, 2 the menus. A key does one thing in each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRow {
    pub action: &'static str,
    /// The row's text: a string id of the game's, or the port's English.
    pub label: &'static str,
    pub place: u8,
}

/// The keyboard screen's rows (U-11): every action a key does something for. The PC map's others (MAP, MAP_ZOOM_IN,
/// MAP_ZOOM_OUT, CAM_DOWN, TALK) have no reader in the single-player game.
pub const KEY_ROWS: [KeyRow; 40] = {
    const fn r(action: &'static str, label: &'static str, place: u8) -> KeyRow {
        KeyRow { action, label, place }
    }
    [
        r("GAS", "GAS", 1),
        r("BRAKE", "BRAKE", 1),
        r("STEER_LEFT", "Steer Left", 1),
        r("STEER_RIGHT", "Steer Right", 1),
        r("HANDBRAKE", "HANDBRAKE", 1),
        r("NITRO", "NITRO", 1),
        r("WEIGHT_XFER", "WEIGHT_XFER", 1),
        r("IN_ZONE", "IN_ZONE", 1),
        r("LOOKBACK", "LOOKBACK", 1),
        r("CAM_UP", "CAM_UP", 1),
        r("CAM_PAN_LEFT", "Look Left", 1),
        r("CAM_PAN_RIGHT", "Look Right", 1),
        r("SHIFT_UP", "SHIFT_UP", 1),
        r("SHIFT_DOWN", "SHIFT_DOWN", 1),
        r("HEADLIGHTS", "HEADLIGHTS", 1),
        r("HORN", "HORN", 1),
        r("HYDRAULICS", "HYDRAULICS", 1),
        r("WHEEL_FRONT_LEFT", "Front Left Wheel", 1),
        r("WHEEL_FRONT_RIGHT", "Front Right Wheel", 1),
        r("WHEEL_BACK_LEFT", "Back Left Wheel", 1),
        r("WHEEL_BACK_RIGHT", "Back Right Wheel", 1),
        r("MUSIC_UP", "MUSIC_UP", 1),
        r("MUSIC_DOWN", "MUSIC_DOWN", 1),
        r("PC_RESET", "Reset Vehicle", 1),
        r("PAUSE", "Pause / Start", 3),
        r("PC_SELECT", "Map / Help", 3),
        r("POPUP_UP", "Menu Up", 2),
        r("POPUP_DOWN", "Menu Down", 2),
        r("POPUP_LEFT", "Menu Left", 2),
        r("POPUP_RIGHT", "Menu Right", 2),
        r("POPUP_SELECT", "Menu Accept", 2),
        r("POPUP_BACK", "Menu Back", 2),
        r("PC_SQUARE", "Clear / Toggle", 2),
        r("PC_CIRCLE", "Remove / Step", 2),
        r("PC_L1", "Previous / Zoom Out", 2),
        r("PC_R1", "Next / Zoom In", 2),
        r("PC_L2", "Previous Option", 2),
        r("PC_R2", "Next Option", 2),
        r("PC_L3", "Free Camera / Grab", 2),
        r("PC_R3", "Hide Menus", 2),
    ]
};

/// Without these the menus could not be worked: their keys can be changed, not cleared.
fn needed(action: &str) -> bool {
    action.starts_with("POPUP_") || action == "PAUSE"
}

/// One pad's state in the game's terms: the button word DAT_006BB57C (`Input::pad_buttons` layout) and the
/// stick bytes read by DVC 9 KEY 0..3 (0x6BB546, 547, 544, 545; LX, LY, RX, RY by inference, controls.md 4.2),
/// 0..255 with 0 = left / up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadState {
    pub buttons: u32,
    pub sticks: [u8; 4],
    /// The mouse block the poll reads for DVC 1..4 (controls.md 4.2.2).
    pub mouse: MouseState,
}

impl Default for PadState {
    fn default() -> Self {
        PadState { buttons: 0, sticks: [128; 4], mouse: MouseState::default() }
    }
}

/// The mouse as the poll FUN_00234D08 reads it (block 0x70F440, controls.md 4.2.2): the cursor position times
/// 1 / frame width and 1 / frame height (0x70F44C × 0x70F450, 0x70F454 × 0x70F458; the scales are set by
/// FUN_00527C38 from the display mode's width and height), so 0..1 across the frame, and the button word 0x70F440.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MouseState {
    pub x: f32,
    pub y: f32,
    pub buttons: u32,
}

/// A PS2 pad map (`psx2_controls_automatic_<a|b|c>.map`, map0): action → (DVC, KEY), evaluated as the poll
/// FUN_00234D08 and FUN_0050B2A0 do (controls.md 4.1-4.2; the XOR mask byte is 0).
#[derive(Clone, Debug, Default)]
pub struct PadMap {
    pub bindings: HashMap<String, (i32, i32)>,
}

impl PadMap {
    pub fn load(path: &Path) -> anyhow::Result<PadMap> {
        Ok(Self::from_tune(&Tune::load(path)?))
    }

    /// A map from its 40 bindings (the profile's map, FUN_0050AEC0's working copy).
    pub fn from_bindings(b: &Bindings) -> PadMap {
        PadMap { bindings: MAP_ACTIONS.iter().zip(b).filter(|(_, b)| **b != (0, 0)).map(|(n, b)| (n.to_string(), *b)).collect() }
    }

    pub fn from_tune(tune: &Tune) -> PadMap {
        let mut bindings = HashMap::new();
        for action in PAD_ACTIONS {
            let get = |s: &str| tune.get(&format!("map0.{action}_{s}")).and_then(|v| v.first()?.parse::<i32>().ok()).unwrap_or(0);
            let (dvc, key) = (get("DVC"), get("KEY"));
            if (dvc, key) != (0, 0) {
                bindings.insert(action.to_string(), (dvc, key));
            }
        }
        PadMap { bindings }
    }

    /// The poll's byte u for one binding (FUN_00234D08): DVC 6 all KEY bits held, 7 any bit, 9 stick bytes and
    /// the ±0.8 stick thresholds; DVC 1 the mouse position, 3 / 4 the mouse buttons (all / any KEY bits).
    pub fn byte(&self, action: &str, pad: &PadState) -> u8 {
        let Some(&(dvc, key)) = self.bindings.get(action) else { return 0 };
        let stick = |i: usize| (pad.sticks[i] as f32 - 127.5) * 0.007843138;
        let flag = |b: bool| if b { 0xFF } else { 0 };
        match (dvc, key) {
            (6, k) => flag(pad.buttons & k as u32 == k as u32),
            (7, k) => flag(pad.buttons & k as u32 != 0),
            (9, k @ 0..=3) => pad.sticks[k as usize],
            (9, 4) => flag(stick(1) < -0.8),
            (9, 5) => flag(stick(1) > 0.8),
            (9, 6) => flag(stick(0) < -0.8),
            (9, 7) => flag(stick(0) > 0.8),
            (9, 8) => flag(stick(3) < -0.8),
            (9, 9) => flag(stick(3) > 0.8),
            (9, 10) => flag(stick(2) < -0.8),
            (9, 11) => flag(stick(2) > 0.8),
            // DVC 1: (int)(pos · 1/size · 255) & 0xFF (cvt.w.s truncates); KEY 0 x, 1 y.
            (1, 0) => (((pad.mouse.x * 255.0) as i32) & 0xFF) as u8,
            (1, 1) => (((pad.mouse.y * 255.0) as i32) & 0xFF) as u8,
            // DVC 3 / 4: the mouse button word, all KEY bits / any bit.
            (3, k) => flag(pad.mouse.buttons & k as u32 == k as u32),
            (4, k) => flag(pad.mouse.buttons & k as u32 != 0),
            _ => 0,
        }
    }

    /// FUN_0050B2A0 A(i): analog bindings (DVC 9, 0xB, 1) give (b − 127.5)/127.5 with a 0.1 dead zone; digital
    /// ones give b >> 7 (0 or 1).
    pub fn value(&self, action: &str, pad: &PadState) -> f32 {
        let b = self.byte(action, pad);
        match self.bindings.get(action) {
            Some((9 | 0xB | 1, _)) => {
                let a = ((b as f32 - 127.5) * 0.007843138).clamp(-1.0, 1.0);
                if a > 0.1 { (a - 0.1) / 0.9 } else if a < -0.1 { (a + 0.1) / 0.9 } else { 0.0 }
            }
            Some(_) => (b >> 7) as f32,
            None => 0.0,
        }
    }
}

/// The map's 40 actions in the name table's order (0x66B698, `{index, name}`, DAT_0066B7D8 = 40): a map holds
/// (DVC, KEY) per action at `+ i·8` (controls.md 4.1).
pub const MAP_ACTIONS: [&str; 40] = [
    "STEER_AXIS", "STEER_AXIS_UP_DN", "GAS", "BRAKE", "REDUNDANT_FUCKING_GAS_FOR_DESIGNERS", "SHIFT_UP", "SHIFT_DOWN",
    "HANDBRAKE", "WEIGHT_XFER", "NITRO", "LOOKBACK", "CAM_UP", "CAM_DOWN", "MAP", "CAM_ZOOM_IN", "CAM_ZOOM_OUT",
    "HEADLIGHTS", "HORN", "PAUSE", "TALK", "MUSIC_UP", "MUSIC_DOWN", "CAM_PAN_LEFT", "CAM_PAN_RIGHT", "CAM_PAN_UP",
    "CAM_PAN_DOWN", "HYDRAULICS", "POPUP_LEFT", "POPUP_RIGHT", "POPUP_UP", "POPUP_DOWN", "POPUP_ANALOG_LEFT_RIGHT",
    "POPUP_ANALOG_UP_DOWN", "POPUP_SELECT", "POPUP_BACK", "IN_ZONE", "WHEEL_FRONT_LEFT", "WHEEL_FRONT_RIGHT",
    "WHEEL_BACK_LEFT", "WHEEL_BACK_RIGHT",
];

/// One map (0x140 bytes): (DVC, KEY) per action of `MAP_ACTIONS`; (0, 0) is unbound.
pub type Bindings = [(i32, i32); 40];

/// FUN_004BA430: the pad map a player's controller switches to while its HYDRAULICS flag is on (FUN_0050CD28; cleared
/// by FUN_004B9FA0, then these): the left stick steers (DVC 9 KEY 0 / 1), the right stick's Y is REDUNDANT_GAS,
/// cross GAS, square BRAKE, triangle CAM_UP, D-pad up MAP, circle HEADLIGHTS, R3 HORN, select TALK, D-pad left /
/// right CAM_PAN_LEFT / RIGHT, D-pad down HYDRAULICS, L3 IN_ZONE, and the wheels L1 front left, R1 front right, L2
/// back left, R2 back right. Everything else (handbrake, nitro, shifts, look back, pause, music, the popups) is
/// unbound while it is in use.
pub fn hydraulics_bindings() -> Bindings {
    let mut b: Bindings = [(0, 0); 40];
    for (action, dvc, key) in [
        (0, 9, 0),
        (1, 9, 1),
        (2, 6, 0x40),
        (3, 6, 0x80),
        (4, 9, 3),
        (11, 6, 0x10),
        (13, 6, 0x1000),
        (16, 6, 0x20),
        (17, 6, 0x400),
        (19, 6, 0x100),
        (22, 6, 0x8000),
        (23, 6, 0x2000),
        (26, 6, 0x4000),
        (35, 6, 0x200),
        (36, 6, 0x4),
        (37, 6, 0x8),
        (38, 6, 0x1),
        (39, 6, 0x2),
    ] {
        b[action] = (dvc, key);
    }
    b
}

/// A map file's `map0` as the loader FUN_004BA020 reads it (`<name>_DVC` / `<name>_KEY` for each of the 40 names).
pub fn bindings_from_tune(tune: &Tune) -> Bindings {
    std::array::from_fn(|i| {
        let get = |s: &str| tune.get(&format!("map0.{}_{s}", MAP_ACTIONS[i])).and_then(|v| v.first()?.parse::<i32>().ok()).unwrap_or(0);
        (get("DVC"), get("KEY"))
    })
}

/// The pad's entries of the control-name table 0x66AC50 (12 bytes: kind = DVC, code = KEY, name), which
/// FUN_004BA838 searches for a binding: the name is a string id (a button glyph or a description), or, when one
/// character long, the text itself (FUN_004BA1F8). The table's keyboard, mouse and wheel entries are left out: the
/// PS2 pad binds only these.
pub const PAD_CONTROL_NAMES: &[(i32, i32, &str)] = &[
    (6, 0x1, "L2"),
    (6, 0x2, "R2"),
    (6, 0x4, "L1"),
    (6, 0x8, "R1"),
    (6, 0x10, "Triangle"),
    (6, 0x20, "Circle"),
    (6, 0x40, "XButton"),
    (6, 0x80, "Square"),
    (6, 0x100, "Select"),
    (6, 0x200, "L3"),
    (6, 0x400, "R3"),
    (6, 0x800, "START"),
    (6, 0x1000, "DPad Up"),
    (6, 0x2000, "DPad Right"),
    (6, 0x4000, "DPad Down"),
    (6, 0x8000, "DPad Left"),
    (9, 0xC, "DPad Left/Right"),
    (9, 0xD, "DPad Up/Down"),
    (9, 0x0, "Left Analog X"),
    (9, 0x1, "Left Analog Y"),
    (9, 0x2, "Right Analog X"),
    (9, 0x3, "Right Analog Y"),
    (9, 0x6, "L Analog Left"),
    (9, 0x7, "L Analog Right"),
    (9, 0x4, "L Analog Up"),
    (9, 0x5, "L Analog Down"),
    (9, 0xA, "R Analog Left"),
    (9, 0xB, "R Analog Right"),
    (9, 0x8, "R Analog Up"),
    (9, 0x9, "R Analog Down"),
    (8, 0x8, "L1"),
    (8, 0x9, "R1"),
];

/// FUN_004BA838: a binding's name in the control-name table, None when it has none (unbound or unknown).
pub fn control_name(dvc: i32, key: i32) -> Option<&'static str> {
    PAD_CONTROL_NAMES.iter().find(|&&(d, k, _)| (d, k) == (dvc, key)).map(|&(_, _, n)| n)
}

/// FUN_00383018: the actions the controller screen does not list (besides STEER_AXIS_UP_DN, which its loop skips):
/// the redundant gas 4, CAM_DOWN 12, the camera zoom 14 / 15, HORN 17, PAUSE 18, TALK 19, the camera pans 22..25,
/// the pop-up actions 27..34 and the wheel buttons 36..39.
pub fn config_hidden(action: usize) -> bool {
    matches!(action, 1 | 4 | 12 | 14 | 15 | 17 | 18 | 19 | 22..=25 | 27..=34 | 36..=39)
}

/// FUN_00383140's binding text for an action row (FUN_004BA1F8 on the map): GAS shows BRAKE's binding when BRAKE is
/// on a stick (DVC 9: one axis for both pedals); None leaves the value column empty.
pub fn config_binding(b: &Bindings, action: usize) -> Option<&'static str> {
    let source = if action == 2 && b[3].0 == 9 { 3 } else { action };
    control_name(b[source].0, b[source].1)
}

/// FUN_00382F30 for a row with no binding text: whether it is marked unmapped (the row in the alt colour, and
/// leaving asks `MB_ConfirmUnmappedControls`). With exactly one of SHIFT_UP / SHIFT_DOWN bound, every such row is;
/// otherwise all but the redundant gas, the shifts and the music tracks (4, 5, 6, 20, 21; the jump table 0x65B350).
pub fn config_unmapped(b: &Bindings, action: usize) -> bool {
    let bound = |i: usize| b[i] != (0, 0);
    if bound(5) != bound(6) {
        return true;
    }
    !matches!(action, 4..=6 | 20 | 21)
}

/// Square on an action row (the controller screen's event −0x3FFFF415): the action's binding cleared, and BRAKE's
/// with GAS (FUN_00381FC8).
pub fn config_clear(b: &mut Bindings, action: usize) {
    b[action] = (0, 0);
    if action == 2 {
        b[3] = (0, 0);
    }
}

/// FUN_004BA550(map, axis): the actions bound to an axis's inputs are cleared (DVC 9 KEY 0..3 with their two
/// ±0.8 halves: 0 with 6 / 7, 1 with 4 / 5, 2 with 10 / 11, 3 with 8 / 9; the d-pad pairs 12 / 13 with the
/// buttons 0x8000 / 0x2000 and 0x1000 / 0x4000 (DVC 6); the jump table 0x66B820).
pub fn unbind_axis(b: &mut Bindings, axis: i32) {
    for e in b.iter_mut() {
        let hit = match axis {
            0 => *e == (9, 0) || *e == (9, 6) || *e == (9, 7),
            1 => *e == (9, 1) || *e == (9, 4) || *e == (9, 5),
            2 => *e == (9, 2) || *e == (9, 10) || *e == (9, 11),
            3 => *e == (9, 3) || *e == (9, 8) || *e == (9, 9),
            12 => *e == (6, 0x8000) || *e == (6, 0x2000) || *e == (9, 12),
            13 => *e == (6, 0x1000) || *e == (6, 0x4000) || *e == (9, 13),
            _ => false,
        };
        if hit {
            *e = (0, 0);
        }
    }
}

const DPAD: [i32; 4] = [0x1000, 0x2000, 0x4000, 0x8000];

/// FUN_00382828 for the pad (the profile's device 2): the input the controller screen takes while it waits. For the
/// analog actions (FUN_0050ADD8: STEER_AXIS, GAS, BRAKE) a stick moved more than 0.3 from its rest (the screen's
/// +0x64.., zeroed by FUN_00381CB0) gives its axis (DVC 9 KEY 0..3, LX, LY, RX, RY in that order), else a new
/// button press: the d-pad's left / right or up / down as their axes (KEY 12 / 13), others as DVC 6 with the new
/// bits; for the others a new press first, then a stick past ±0.5 (LX 6 / 7, LY 4 / 5, RX 10 / 11, RY 8 / 9).
/// `pressed` is the new-press word ((previous ^ current) & current).
pub fn capture(action: usize, pressed: u32, sticks: [u8; 4]) -> Option<(i32, i32)> {
    let v = |i: usize| ((sticks[i] as f32 - 127.5) * 0.007843138).clamp(-1.0, 1.0);
    // The stick bytes in the order the capture reads them: 0x6BB546 (LX), 547 (LY), 544 (RX), 545 (RY).
    let (lx, ly, rx, ry) = (v(0), v(1), v(2), v(3));
    if matches!(action, 0 | 2 | 3) {
        for (k, a) in [lx, ly, rx, ry].into_iter().enumerate() {
            if a.abs() > 0.3 {
                return Some((9, k as i32));
            }
        }
        if pressed == 0 {
            return None;
        }
        if pressed & 0xA000 != 0 {
            return Some((9, 12));
        }
        if pressed & 0x5000 != 0 {
            return Some((9, 13));
        }
        return Some((6, pressed as i32));
    }
    if pressed != 0 {
        return Some((6, pressed as i32));
    }
    let halves = [(lx, 6, 7), (ly, 4, 5), (rx, 10, 11), (ry, 8, 9)];
    halves.into_iter().find_map(|(a, lo, hi)| if a < -0.5 { Some((9, lo)) } else if a > 0.5 { Some((9, hi)) } else { None })
}

/// FUN_003834B0: an input taken for an action row. `Some(true)` assigned (the other actions on the same input are
/// cleared: FUN_003830B0 answers yes for every pair, as FUN_0050AE08 is 0), `Some(false)` refused (the list's error
/// flash, vt+0xC8 and FUN_0033F6C0), None ignored (not in the control-name table; the list just comes back). Start
/// (0x800) and select (0x100) are refused. STEER_AXIS takes only a whole stick or d-pad axis (both halves, with
/// STEER_AXIS_UP_DN on the other axis) not used by GAS / BRAKE; GAS / BRAKE take a button (clearing the redundant
/// gas, and any d-pad button bindings when a stick axis is taken) or a stick axis other than steering's (one axis
/// drives both pedals, stored on BRAKE; the right stick's Y clears both first); the others refuse stick halves and
/// axes 2 / 3 and, with steering on the d-pad, its buttons, and further cases on the pedals' sticks (below).
pub fn assign(b: &mut Bindings, row: usize, dvc: i32, key: i32) -> Option<bool> {
    if key == 0x800 || key == 0x100 {
        return Some(false);
    }
    control_name(dvc, key)?;
    if row == 0 {
        if dvc != 9 || b[2] == (9, key) || b[3] == (9, key) {
            return Some(false);
        }
        let (x, y) = match key {
            0 | 1 => (0, 1),
            12 | 13 => (12, 13),
            _ => return Some(false),
        };
        unbind_axis(b, x);
        unbind_axis(b, y);
        b[0] = (9, x);
        b[1] = (9, y);
        return Some(true);
    }
    if row == 2 || row == 3 {
        if dvc == 9 && (key == 12 || key == 13 || b[0].1 == key || b[1].1 == key) {
            return Some(false);
        }
        b[4] = (0, 0);
        if (dvc, key) == (9, 3) {
            unbind_axis(b, 3);
            unbind_axis(b, 2);
            b[3] = (9, 3);
            b[2] = (0, 0);
            return Some(true);
        }
        for i in 0..40 {
            if i != row && b[i] == (dvc, key) {
                b[i] = (0, 0);
            } else if dvc == 9 && b[i].0 == 6 && DPAD.contains(&b[i].1) {
                b[i] = (0, 0);
            }
        }
        if dvc == 9 {
            b[3] = (9, key);
            b[2] = (0, 0);
        } else {
            b[row] = (dvc, key);
        }
        if row == 2 && b[3].0 == 9 && dvc == 6 {
            b[3] = (0, 0);
        }
        return Some(true);
    }
    let stick_half = dvc == 9 && matches!(key, 2..=11);
    let steer_dpad = b[0].1 == 12 && dvc == 6 && DPAD.contains(&key);
    if stick_half || steer_dpad {
        return Some(false);
    }
    if matches!(b[3].1, 8 | 9) || matches!(b[2].1, 8 | 9) {
        if (dvc == 8 && matches!(key, 8 | 9)) || (dvc == 6 && matches!(key, 4 | 8)) {
            return Some(false);
        }
    } else if (b[3].1 < 2 && dvc == 9 && matches!(key, 0 | 1 | 4..=7)) || (dvc == 6 && DPAD.contains(&key) && row == 10) {
        return Some(false);
    }
    for i in 0..40 {
        // FUN_00383018 (which does not name STEER_AXIS_UP_DN).
        if (!config_hidden(i) || i == 1) && i != row && b[i] == (dvc, key) {
            b[i] = (0, 0);
        }
    }
    b[row] = (dvc, key);
    Some(true)
}

/// The pad actions the engine reads (names as in the map files).
pub const PAD_ACTIONS: &[&str] = &[
    "STEER_AXIS", "STEER_AXIS_UP_DN", "GAS", "BRAKE", "REDUNDANT_FUCKING_GAS_FOR_DESIGNERS", "SHIFT_UP", "SHIFT_DOWN",
    "HANDBRAKE", "WEIGHT_XFER", "NITRO", "LOOKBACK", "HEADLIGHTS", "HORN", "PAUSE", "HYDRAULICS", "IN_ZONE", "MUSIC_UP",
    "MUSIC_DOWN",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_is_taken_from_the_action_that_had_it() {
        let row = |a: &str| KEY_ROWS.iter().position(|r| r.action == a).unwrap();
        let mut m = KeyboardMap::default().with_port_keys();
        // Space was the handbrake's only key: it takes the horn's old one, none here.
        assert_eq!(m.assign(row("HORN"), KeyCode::Space), ["HORN", "HANDBRAKE"]);
        assert_eq!((m.keys("HORN"), m.keys("HANDBRAKE")), (&[KeyCode::Space][..], &[][..]));
        // GAS keeps its other key; the menus' up arrow is another place.
        m.assign(row("NITRO"), KeyCode::ArrowUp);
        assert_eq!((m.keys("GAS"), m.keys("POPUP_UP")), (&[KeyCode::KeyW][..], &[KeyCode::ArrowUp][..]));
        // Accept and back swap, so neither is lost. The map key counts in both places.
        m.assign(row("POPUP_BACK"), KeyCode::Enter);
        assert_eq!((m.keys("POPUP_BACK"), m.keys("POPUP_SELECT")), (&[KeyCode::Enter][..], &[KeyCode::KeyB][..]));
        assert_eq!(m.assign(row("PC_SELECT"), KeyCode::KeyR), ["PC_SELECT", "PC_RESET"]);
        assert_eq!(m.keys("PC_RESET"), &[KeyCode::KeyM]);
        assert!(!m.clear(row("PAUSE")) && m.clear(row("PC_RESET")));
        assert!(!m.uses(KeyCode::KeyM) && m.uses(KeyCode::KeyR));
    }

    #[test]
    fn the_default_keys_do_one_thing_in_each_place() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio/tune/controller/pc_controls_keyboard_only.map");
        for m in [Some(KeyboardMap::default()), KeyboardMap::load(&path).ok()].into_iter().flatten().map(KeyboardMap::with_port_keys) {
            for (i, a) in KEY_ROWS.iter().enumerate() {
                assert!(ACTIONS.contains(&a.action));
                for b in &KEY_ROWS[..i] {
                    assert!(a.place & b.place == 0 || !m.keys(a.action).iter().any(|k| m.keys(b.action).contains(k)), "{} and {}", a.action, b.action);
                }
            }
        }
    }

    #[test]
    fn rebind_replaces_listed_actions_only() {
        let mut m = KeyboardMap::default();
        m.actions.insert("GAS".into(), vec![KeyCode::ArrowUp]);
        m.actions.insert("BRAKE".into(), vec![KeyCode::ArrowDown]);
        let mut b = std::collections::BTreeMap::new();
        b.insert("GAS".to_string(), vec!["KeyW".to_string(), "nope".to_string()]);
        b.insert("FLY".to_string(), vec!["Space".to_string()]);
        let problems = m.rebind(&b);
        assert_eq!(m.keys("GAS"), &[KeyCode::KeyW]);
        assert_eq!(m.keys("BRAKE"), &[KeyCode::ArrowDown]);
        // The menus keep a key whatever the file says.
        assert_eq!(m.keys("POPUP_SELECT"), &[KeyCode::Enter]);
        assert_eq!(problems.len(), 2);
        assert_eq!(key_by_name("space"), Some(KeyCode::Space));
    }


    #[test]
    fn pc_keyboard_map_binds_arrows_and_space() {
        let tune = Tune::parse("type: a\nmapping {\n  map0 {\n    GAS_DVC 0\n    GAS_KEY 200\n    HANDBRAKE_DVC 0\n    HANDBRAKE_KEY 57\n    NITRO_DVC 9\n    NITRO_KEY 2\n  }\n}\n");
        let m = KeyboardMap::from_tune(&tune);
        assert_eq!(m.keys("GAS"), &[KeyCode::ArrowUp]);
        assert_eq!(m.keys("HANDBRAKE"), &[KeyCode::Space]);
        assert!(m.keys("NITRO").is_empty(), "only keyboard (DVC 0) bindings");
    }

    #[test]
    fn controller_screen_capture_and_assign() {
        let rest = [128u8; 4];
        // Analog rows: a stick past 0.3 gives its axis before any press; the d-pad gives its axes.
        assert_eq!(capture(0, 0x40, [128, 200, 128, 128]), Some((9, 1)));
        assert_eq!(capture(2, 0x8000, rest), Some((9, 12)));
        assert_eq!(capture(3, 0x1000, rest), Some((9, 13)));
        assert_eq!(capture(3, 0x40, rest), Some((6, 0x40)));
        assert_eq!(capture(0, 0, rest), None);
        // Other rows: a press first, then a stick half past 0.5.
        assert_eq!(capture(10, 0x8, [0, 128, 128, 128]), Some((6, 0x8)));
        assert_eq!(capture(10, 0, [0, 128, 128, 128]), Some((9, 6)));
        assert_eq!(capture(10, 0, [128, 128, 128, 255]), Some((9, 9)));
        assert_eq!(capture(10, 0, [160, 128, 128, 128]), None);

        let mut b: Bindings = [(0, 0); 40];
        b[0] = (9, 0);
        b[1] = (9, 1);
        b[2] = (6, 0x40);
        b[3] = (6, 0x80);
        b[10] = (6, 0x8);
        b[13] = (6, 0x1);
        // Start / select refused; a code outside the name table ignored.
        assert_eq!(assign(&mut b, 10, 6, 0x800), Some(false));
        assert_eq!(assign(&mut b, 10, 6, 0x3), None);
        // A button taken from another listed action clears it there.
        assert_eq!(assign(&mut b, 10, 6, 0x1), Some(true));
        assert_eq!((b[10], b[13]), ((6, 0x1), (0, 0)));
        // Stick halves are refused on button rows.
        assert_eq!(assign(&mut b, 10, 9, 6), Some(false));
        // Steering takes the d-pad as both axes, clearing their buttons elsewhere.
        b[16] = (6, 0x2000);
        assert_eq!(assign(&mut b, 0, 9, 12), Some(true));
        assert_eq!((b[0], b[1], b[16]), ((9, 12), (9, 13), (0, 0)));
        assert_eq!(assign(&mut b, 0, 6, 0x40), Some(false));
        // With steering on the d-pad its buttons are refused elsewhere.
        assert_eq!(assign(&mut b, 16, 6, 0x2000), Some(false));
        // The right stick's Y drives both pedals, stored on BRAKE.
        assert_eq!(assign(&mut b, 2, 9, 3), Some(true));
        assert_eq!((b[2], b[3]), ((0, 0), (9, 3)));
        assert_eq!(config_binding(&b, 2), Some("Right Analog Y"));
        // A pedal button afterwards drops BRAKE's axis.
        assert_eq!(assign(&mut b, 2, 6, 0x40), Some(true));
        assert_eq!((b[2], b[3]), ((6, 0x40), (0, 0)));
        // Clearing an axis frees its halves too.
        b[20] = (9, 6);
        b[21] = (9, 7);
        unbind_axis(&mut b, 0);
        assert_eq!((b[20], b[21]), ((0, 0), (0, 0)));
    }

    #[test]
    fn controller_screen_rows() {
        let t = Tune::parse("type: a
mapping {
  map0 {
    STEER_AXIS_DVC 9
    STEER_AXIS_KEY 0
    GAS_DVC 6
    GAS_KEY 64
    BRAKE_DVC 6
    BRAKE_KEY 128
    NITRO_DVC 6
    NITRO_KEY 2
  }
}
");
        let mut b = bindings_from_tune(&t);
        assert_eq!(b[2], (6, 64));
        let shown: Vec<usize> = (0..40).filter(|&i| !config_hidden(i)).collect();
        assert_eq!(shown, [0, 2, 3, 5, 6, 7, 8, 9, 10, 11, 13, 16, 20, 21, 26, 35]);
        assert_eq!(config_binding(&b, 0), Some("Left Analog X"));
        assert_eq!(config_binding(&b, 2), Some("XButton"));
        assert_eq!(config_binding(&b, 7), None);
        // HANDBRAKE unbound is marked, the optional shifts and music tracks are not.
        assert!(config_unmapped(&b, 7));
        assert!(!config_unmapped(&b, 5) && !config_unmapped(&b, 20));
        // With BRAKE on a stick, GAS shows BRAKE's binding.
        b[3] = (9, 3);
        assert_eq!(config_binding(&b, 2), Some("Right Analog Y"));
        // Half a shift pair marks every unbound row.
        b[5] = (6, 0x4);
        assert!(config_unmapped(&b, 20));
        config_clear(&mut b, 2);
        assert_eq!((b[2], b[3]), ((0, 0), (0, 0)));
        let m = PadMap::from_bindings(&b);
        assert_eq!(m.bindings.get("NITRO"), Some(&(6, 2)));
        assert!(!m.bindings.contains_key("GAS"));
    }

    #[test]
    fn pad_map_a_reads_buttons_and_sticks() {
        let t = Tune::parse("type: a
mapping {
  map0 {
    STEER_AXIS_DVC 9
    STEER_AXIS_KEY 0
    GAS_DVC 6
    GAS_KEY 64
    REDUNDANT_FUCKING_GAS_FOR_DESIGNERS_DVC 9
    REDUNDANT_FUCKING_GAS_FOR_DESIGNERS_KEY 3
  }
}
");
        let m = PadMap::from_tune(&t);
        let idle = PadState::default();
        assert_eq!(m.value("GAS", &idle), 0.0);
        assert_eq!(m.value("GAS", &PadState { buttons: 0x40, ..idle }), 1.0);
        assert_eq!(m.value("STEER_AXIS", &idle), 0.0);
        assert_eq!(m.value("STEER_AXIS", &PadState { sticks: [255, 128, 128, 128], ..idle }), 1.0);
        assert!((m.value("REDUNDANT_FUCKING_GAS_FOR_DESIGNERS", &PadState { sticks: [128, 128, 128, 0], ..idle }) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn pc_mouse_map_steers_by_cursor_x_and_buttons() {
        // pc_controls_mouse.map's driving bindings.
        let t = Tune::parse("type: a
mapping {
  map0 {
    STEER_AXIS_DVC 1
    STEER_AXIS_KEY 0
    GAS_DVC 3
    GAS_KEY 1
    BRAKE_DVC 3
    BRAKE_KEY 2
    HANDBRAKE_DVC 3
    HANDBRAKE_KEY 4
  }
}
");
        let m = PadMap::from_tune(&t);
        let at = |x: f32, buttons: u32| PadState { mouse: MouseState { x, y: 0.5, buttons }, ..PadState::default() };
        assert_eq!(m.value("STEER_AXIS", &at(0.5, 0)), 0.0, "centre is inside the 0.1 dead zone");
        assert_eq!(m.value("STEER_AXIS", &at(1.0, 0)), 1.0);
        assert_eq!(m.value("STEER_AXIS", &at(0.0, 0)), -1.0);
        assert_eq!((m.value("GAS", &at(0.5, 1)), m.value("BRAKE", &at(0.5, 1)), m.value("HANDBRAKE", &at(0.5, 6))), (1.0, 0.0, 1.0));
    }
}

#[cfg(test)]
mod hydraulics_map_tests {
    use super::*;

    #[test]
    fn hydraulics_map_binds_the_wheels_to_the_shoulder_buttons() {
        let b = hydraulics_bindings();
        let name = |a: &str| MAP_ACTIONS.iter().position(|n| *n == a).and_then(|i| control_name(b[i].0, b[i].1));
        assert_eq!(
            [name("WHEEL_FRONT_LEFT"), name("WHEEL_FRONT_RIGHT"), name("WHEEL_BACK_LEFT"), name("WHEEL_BACK_RIGHT")],
            [Some("L1"), Some("R1"), Some("L2"), Some("R2")]
        );
        assert_eq!(name("HYDRAULICS"), Some("DPad Down"));
        assert_eq!((name("HANDBRAKE"), name("NITRO")), (None, None));
        assert_eq!(b.iter().filter(|x| **x != (0, 0)).count(), 18);
    }
}

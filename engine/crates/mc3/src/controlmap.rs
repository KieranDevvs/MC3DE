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
        71 => Numpad7,
        72 => Numpad8,
        73 => Numpad9,
        75 => Numpad4,
        76 => Numpad5,
        77 => Numpad6,
        79 => Numpad1,
        80 => Numpad2,
        81 => Numpad3,
        82 => Numpad0,
        157 => ControlRight,
        184 => AltRight,
        200 => ArrowUp,
        203 => ArrowLeft,
        205 => ArrowRight,
        208 => ArrowDown,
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
];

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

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
}

/// The actions in the game's control maps.
pub const ACTIONS: &[&str] = &[
    "STEER_LEFT", "STEER_RIGHT", "GAS", "BRAKE", "SHIFT_UP", "SHIFT_DOWN", "HANDBRAKE", "WEIGHT_XFER", "NITRO", "LOOKBACK",
    "CAM_UP", "CAM_DOWN", "MAP", "MAP_ZOOM_IN", "MAP_ZOOM_OUT", "HEADLIGHTS", "HORN", "PAUSE", "TALK", "MUSIC_UP", "MUSIC_DOWN",
    "POPUP_LEFT", "POPUP_RIGHT", "POPUP_UP", "POPUP_DOWN", "POPUP_SELECT", "POPUP_BACK", "IN_ZONE",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc_keyboard_map_binds_arrows_and_space() {
        let tune = Tune::parse("type: a\nmapping {\n  map0 {\n    GAS_DVC 0\n    GAS_KEY 200\n    HANDBRAKE_DVC 0\n    HANDBRAKE_KEY 57\n    NITRO_DVC 9\n    NITRO_KEY 2\n  }\n}\n");
        let m = KeyboardMap::from_tune(&tune);
        assert_eq!(m.keys("GAS"), &[KeyCode::ArrowUp]);
        assert_eq!(m.keys("HANDBRAKE"), &[KeyCode::Space]);
        assert!(m.keys("NITRO").is_empty(), "only keyboard (DVC 0) bindings");
    }
}

//! Driving input: keyboard, gamepads (gilrs: XInput and others) and, with settings `mouse_steering`, the mouse
//! through the PC mouse map. All are combined.
//!
//! Keyboard: the game's PC keyboard map (`tune/controller/pc_controls_keyboard_only.map`, see controlmap.rs) when
//! exported: Up gas, Down brake, Left/Right steer, Space handbrake. W/S/A/D and R (reset) stay as extras.
//! Steering is smoothed per car by the traced controller logic in vehicle.rs (driver tune SteerRate etc.).
//! gamepad   through the PS2 pad map (pad_scheme); triangle (North) is the map's CAM_UP

use crate::controlmap::{KeyboardMap, MouseState, PadMap, PadState};
use crate::vehicle::Controls;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

/// The menus' reader (hudKeyboardInput) between updates: which buttons were down and when each last counted.
/// FUN_00421408: a button counts when it goes down, again after 0.5 s (DAT_00618CF4) and then every 0.15 s
/// (DAT_00618CF0) while held. All twelve menu buttons repeat, confirm and back included (DAT_007142E0).
#[derive(Default)]
pub struct MenuRepeat {
    held: u32,
    /// Keyboard keys down since before the menu opened: these wait for a release (PC only: the accelerator is also up).
    blocked: u32,
    /// The buttons whose last count was the press itself.
    first: u32,
    at: [f64; 16],
    updated: f64,
}

/// The reader's twelve buttons: all but L3 and R3 (DAT_00714280).
const MENU_BUTTONS: u32 = 0xFFFF & !0x600;

impl MenuRepeat {
    /// The buttons that count at `now` (seconds) with `pad` and `keys` held: new presses, and repeats. A quarter second
    /// without an update means that no menu was open. What the pads hold while one opens (measured on PCSX2, GU-188):
    /// the list's own reader takes up / down as pressed at once; the menu's was reset (FUN_004210F0), so the other
    /// buttons first count 0.5 s later.
    pub fn update(&mut self, pad: u32, keys: u32, now: f64) -> (u32, u32) {
        let word = pad | keys;
        let mut repeats = 0;
        if 0.25 < now - self.updated {
            (self.held, self.blocked, self.first, self.at) = (word, word, !0, [now; 16]);
            if self.updated != f64::NEG_INFINITY {
                self.blocked = keys & !pad;
                repeats = pad & 0x5000;
            }
        }
        self.updated = now;
        self.blocked &= word;
        let new = word & !self.held;
        self.held = word;
        self.first |= new;
        for i in 0..16 {
            let bit = 1 << i;
            if new & bit != 0 {
                self.at[i] = now;
            } else if word & MENU_BUTTONS & !self.blocked & bit != 0 && (if self.first & bit != 0 { 0.5 } else { 0.15 }) < now - self.at[i] {
                self.at[i] = now;
                self.first &= !bit;
                repeats |= bit;
            }
        }
        (new, repeats)
    }

    /// Everything held waits for its release.
    pub fn block(&mut self) {
        self.updated = f64::NEG_INFINITY;
    }
}

/// FUN_00421798: a left stick past 0.7 of its way (DAT_00618CF8) is the direction pad.
fn stick_buttons([x, y, ..]: [u8; 4]) -> u32 {
    let v = |b: u8| (f32::from(b) - 127.5) * 0.007843138;
    let bit = |on: bool, b: u32| if on { b } else { 0 };
    bit(v(y) < -0.7, 0x1000) | bit(0.7 < v(y), 0x4000) | bit(v(x) < -0.7, 0x8000) | bit(0.7 < v(x), 0x2000)
}

pub struct Input {
    /// Pad 0's buttons and stick directions last read: a new one makes the prompts the pad's.
    last_pad: u32,
    menu_repeat: MenuRepeat,
    menu_clock: mc3_assets::time::Instant,
    #[cfg(not(target_arch = "wasm32"))]
    gilrs: Option<gilrs::Gilrs>,
    /// The page's gamepads (PC-09, `web.rs`).
    #[cfg(target_arch = "wasm32")]
    pub page_pads: [Option<PadState>; 4],
    keyboard_steer: f32,
    map: KeyboardMap,
    /// The PS2 pad map the gamepad goes through (None: the map file was not found).
    pad_map: Option<PadMap>,
    /// Player 2's own map (split-screen; None: player 1's).
    pad2_map: Option<PadMap>,
    /// The PC mouse map (`pc_controls_mouse.map`) when settings `mouse_steering` is on.
    mouse_map: Option<PadMap>,
    /// The mouse in the poll's terms, kept up to date by the window events.
    pub mouse: MouseState,
    /// Settings `manual_transmission` (controller flag 0x4).
    manual: bool,
    /// Steering Sensitivity g.
    sensitivity: f32,
    /// SHIFT_UP / SHIFT_DOWN held last frame, for the press edges.
    shift_held: (bool, bool),
    cam_held: bool,
    skip_held: u32,
    pan_held: bool,
    /// CAM_UP held last frame on each extra player's pad (slots 1..3).
    pad_cam_held: [bool; 4],
    pad_pan_held: [bool; 4],
    /// Each pad's SHIFT_UP, SHIFT_DOWN, MUSIC_UP, MUSIC_DOWN last poll (`pad_controls`).
    pad_edges_held: [[bool; 4]; 4],
    zone_held: bool,
    music_held: (bool, bool),
    /// The first force-feedback gamepad's two motor effects (small / weak, large / strong), played continuously
    /// and scaled by gain; the motor bytes last applied.
    #[cfg(not(target_arch = "wasm32"))]
    ff: Option<(gilrs::GamepadId, gilrs::ff::Effect, gilrs::ff::Effect)>,
    motors: [u8; 2],
    /// Each local controller selects its own live map. Keep profile edits even during a switch.
    hydraulics_on: [bool; 4],
    hydraulics_map: PadMap,
    /// `--input-script`'s pad buttons for pad 0 (OR-ed in; Some once a script pressed one, so a pad is present
    /// even with none connected).
    pub script_pad: Option<u32>,
    /// The control channel's (`--control`) sticks for pad 0 (lx, ly, rx, ry; 128 centre), merged per axis with the
    /// real pad's by the larger deflection (`merge_sticks`).
    pub agent_sticks: Option<[u8; 4]>,
    /// The control channel's analog drive (throttle 0..1, steer −1..1 with +1 left, brake 0..1), merged into the
    /// controls (`merge_drive`).
    pub agent_drive: Option<[f32; 3]>,
}

/// Per axis, the stick value further from the centre (128): an agent's input never hides the player's.
pub fn merge_sticks(real: [u8; 4], agent: [u8; 4]) -> [u8; 4] {
    let d = |v: u8| (v as i32 - 128).abs();
    std::array::from_fn(|i| if d(agent[i]) > d(real[i]) { agent[i] } else { real[i] })
}

/// The agent's analog drive merged into `c`: the larger throttle and brake, the steer of larger magnitude.
pub fn merge_drive(c: &mut Controls, agent: [f32; 3]) {
    c.throttle = c.throttle.max(agent[0].clamp(0.0, 1.0));
    let s = agent[1].clamp(-1.0, 1.0);
    if s.abs() > c.steer.abs() {
        c.steer = s;
    }
    c.brake = c.brake.max(agent[2].clamp(0.0, 1.0));
}

impl Input {
    /// Sets the Steering Sensitivity g (the options screen).
    /// The pad map after the controller screen saves it (FUN_0050B428 rebinds the player's controller).
    /// The PC keyboard map in use (the game's file with the settings' `key_bindings`).
    pub fn keyboard_map(&self) -> &KeyboardMap {
        &self.map
    }

    pub fn set_keyboard_map(&mut self, m: KeyboardMap) {
        crate::prompts::set_map(&m);
        self.map = m;
    }

    pub fn pad_map(&self) -> Option<&PadMap> {
        self.map_for(0)
    }

    fn map_for(&self, slot: usize) -> Option<&PadMap> {
        if *self.hydraulics_on.get(slot)? {
            Some(&self.hydraulics_map)
        } else if slot == 1 && self.pad2_map.is_some() {
            // Player 2's own live map (0x6F40D8 + 0x140, M-01).
            self.pad2_map.as_ref()
        } else {
            self.pad_map.as_ref()
        }
    }

    pub fn set_pad_map(&mut self, m: PadMap) {
        self.pad_map = Some(m);
    }

    /// Player 2's map (the profile's second, options +0x140).
    pub fn set_pad2_map(&mut self, m: PadMap) {
        self.pad2_map = Some(m);
    }

    /// FUN_0050CD28 switches only the toggling player's controller. Clearing the flag
    /// restores the current profile bindings (FUN_0050AEC0).
    pub fn set_hydraulics_map(&mut self, slot: usize, on: bool) {
        if let Some(flag) = self.hydraulics_on.get_mut(slot) {
            *flag = on;
        }
    }

    pub fn set_sensitivity(&mut self, g: f32) {
        self.sensitivity = g;
    }

    /// The PC options' gearbox and mouse steering (None: off).
    pub fn set_manual(&mut self, manual: bool) {
        self.manual = manual;
    }

    pub fn set_mouse_map(&mut self, map: Option<PadMap>) {
        self.mouse_map = map;
    }

    pub fn new(map: Option<KeyboardMap>, pad_map: Option<PadMap>, mouse_map: Option<PadMap>, physical_pads: bool, manual: bool, sensitivity: f32) -> Self {
        #[cfg(target_arch = "wasm32")]
        let _ = physical_pads;
        #[cfg(not(target_arch = "wasm32"))]
        let gilrs = physical_pads.then(gilrs::Gilrs::new).and_then(|result| match result {
            Ok(g) => {
                for (_, pad) in g.gamepads() {
                    log::info!("gamepad: {}", pad.name());
                }
                Some(g)
            }
            Err(e) => {
                log::warn!("gamepads unavailable: {e}");
                None
            }
        });
        let map = map.unwrap_or_else(|| KeyboardMap::default().with_port_keys());
        crate::prompts::set_map(&map);
        crate::prompts::set_keyboard(true);
        Input { last_pad: 0, menu_repeat: MenuRepeat::default(), menu_clock: mc3_assets::time::Instant::now(),
            #[cfg(not(target_arch = "wasm32"))]
            gilrs,
            #[cfg(target_arch = "wasm32")]
            page_pads: [None; 4],
            keyboard_steer: 0.0, map, pad_map, pad2_map: None, mouse_map, mouse: MouseState { x: 0.5, y: 0.5, buttons: 0 }, manual, sensitivity, shift_held: (false, false), cam_held: false, skip_held: 0, pan_held: false, pad_cam_held: [false; 4], pad_pan_held: [false; 4], pad_edges_held: [[false; 4]; 4], zone_held: false, music_held: (false, false),
            #[cfg(not(target_arch = "wasm32"))]
            ff: None,
            motors: [0, 0], hydraulics_on: [false; 4], hydraulics_map: PadMap::from_bindings(&crate::controlmap::hydraulics_bindings()), script_pad: None, agent_sticks: None, agent_drive: None }
    }

    /// Drives the first gamepad's motors with the game's act-direct bytes (rumble.rs): motor 0 (the small motor,
    /// 0 / 1) on the weak motor, motor 1 (the large one, 0..255) on the strong motor.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_motors(&mut self, motors: [u8; 2]) {
        if motors == self.motors {
            return;
        }
        let Some(g) = self.gilrs.as_mut() else { return };
        let first = g.gamepads().find(|(_, p)| p.is_ff_supported()).map(|(id, _)| id);
        if self.ff.as_ref().map(|f| f.0) != first {
            self.ff = first.and_then(|id| {
                use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Replay, Ticks};
                let mut make = |kind| {
                    let e = EffectBuilder::new()
                        .add_effect(BaseEffect { kind, scheduling: Replay { play_for: Ticks::from_ms(50), ..Default::default() }, envelope: Default::default() })
                        .gamepads(&[id])
                        .gain(0.0)
                        .finish(g)
                        .map_err(|e| log::warn!("rumble: {e}"))
                        .ok()?;
                    e.play().ok()?;
                    Some(e)
                };
                let weak = make(BaseEffectType::Weak { magnitude: u16::MAX })?;
                let strong = make(BaseEffectType::Strong { magnitude: u16::MAX })?;
                log::info!("rumble: gamepad force feedback on");
                Some((id, weak, strong))
            });
        }
        if let Some((_, weak, strong)) = &self.ff {
            let _ = weak.set_gain(motors[0].min(1) as f32);
            let _ = strong.set_gain(motors[1] as f32 / 255.0);
        }
        self.motors = motors;
    }

    /// The browser build: kept for the page, which drives the motors.
    #[cfg(target_arch = "wasm32")]
    pub fn set_motors(&mut self, motors: [u8; 2]) {
        self.motors = motors;
    }

    #[cfg(target_arch = "wasm32")]
    pub fn motors(&self) -> [u8; 2] {
        self.motors
    }

    /// The first gamepad's buttons as the game's pad word (DAT_006BB57C): ~(data[2] << 8 | data[3]) of the libpad
    /// report, so L2 1, R2 2, L1 4, R1 8, triangle 0x10, circle 0x20, cross 0x40, square 0x80, select 0x100,
    /// L3 0x200, R3 0x400, start 0x800, up 0x1000, right 0x2000, down 0x4000, left 0x8000. The layout agrees with
    /// every default map (controls.md 4.4: GAS 64 = cross, BRAKE 128 = square, HORN 1024 = R3, IN_ZONE 512 = L3).
    pub fn pad_buttons(&mut self) -> u32 {
        self.pad_state().map_or(0, |p| p.buttons)
    }

    /// The front-end menus' reader (hudKeyboardInput, FUN_00421550): the buttons of every port its mask +0x48 takes,
    /// all four by default (0x33331): the first four gamepads' words or-ed, with their left sticks.
    pub fn menu_pad_buttons(&mut self) -> u32 {
        (0..4).filter_map(|n| self.pad_state_of(n)).fold(0, |a, p| a | p.buttons | stick_buttons(p.sticks))
    }

    /// The directions the left sticks stand for.
    pub fn menu_stick_buttons(&mut self) -> u32 {
        (0..4).filter_map(|n| self.pad_state_of(n)).fold(0, |a, p| a | stick_buttons(p.sticks))
    }

    /// The menu buttons that count this update, new presses and repeats, over every pad and the menu keys.
    pub fn menu_presses(&mut self, keys: &HashSet<KeyCode>) -> (u32, u32) {
        let (pad, keys) = (self.menu_pad_buttons(), self.menu_keys(keys));
        let now = self.menu_clock.elapsed().as_secs_f64();
        self.menu_repeat.update(pad, keys, now)
    }

    pub fn block_menu_presses(&mut self) {
        self.menu_repeat.block();
    }

    /// The connected gamepads (gilrs order: player n + 1 on pad n).
    pub fn pad_count(&self) -> usize {
        #[cfg(target_arch = "wasm32")]
        return self.page_pads.iter().flatten().count();
        #[cfg(not(target_arch = "wasm32"))]
        self.gilrs.as_ref().map_or(0, |g| g.gamepads().count())
    }

    /// The first gamepad as the game sees a pad: button word and stick bytes (0 = left / up, 255 = right / down).
    pub fn pad_state(&mut self) -> Option<PadState> {
        self.pad_state_of(0)
    }

    /// Gamepad `n` (gilrs order) as a PS2 pad: player n + 1's controller port in split-screen.
    pub fn pad_state_of(&mut self, n: usize) -> Option<PadState> {
        let scripted = self.script_pad.filter(|_| n == 0);
        let sticks = self.agent_sticks.filter(|_| n == 0);
        let real = self.real_pad_state(n);
        let mut out = match (real, scripted) {
            (Some(mut p), Some(b)) => {
                p.buttons |= b;
                Some(p)
            }
            (None, Some(b)) => Some(PadState { buttons: b, sticks: [128; 4], mouse: MouseState::default() }),
            (real, None) => real,
        };
        if let Some(a) = sticks {
            let p = out.get_or_insert(PadState { buttons: 0, sticks: [128; 4], mouse: MouseState::default() });
            p.sticks = merge_sticks(p.sticks, a);
        }
        if n == 0 {
            let [lx, ly, rx, ry] = out.map_or([128; 4], |p| p.sticks);
            let word = out.map_or(0, |p| p.buttons) | stick_buttons([lx, ly, 0, 0]) << 16 | stick_buttons([rx, ry, 0, 0]) << 12;
            if word & !self.last_pad != 0 {
                crate::prompts::set_keyboard(false);
            }
            self.last_pad = word;
        }
        out
    }

    #[cfg(target_arch = "wasm32")]
    fn real_pad_state(&mut self, n: usize) -> Option<PadState> {
        self.page_pads.iter().flatten().nth(n).copied()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn real_pad_state(&mut self, n: usize) -> Option<PadState> {
        let g = self.gilrs.as_mut()?;
        while g.next_event().is_some() {}
        let (_, pad) = g.gamepads().nth(n)?;
        use gilrs::Axis;
        use gilrs::Button::*;
        let buttons = [
            (LeftTrigger2, 1), (RightTrigger2, 2), (LeftTrigger, 4), (RightTrigger, 8), (North, 0x10), (East, 0x20),
            (South, 0x40), (West, 0x80), (Select, 0x100), (LeftThumb, 0x200), (RightThumb, 0x400), (Start, 0x800),
            (DPadUp, 0x1000), (DPadRight, 0x2000), (DPadDown, 0x4000), (DPadLeft, 0x8000),
        ]
        .into_iter()
        .filter(|(b, _)| pad.is_pressed(*b))
        .fold(0, |w, (_, bit)| w | bit);
        // gilrs axes are −1..1 with up positive; PS2 stick bytes are 0..255 with up = 0.
        let x = |a: Axis| ((pad.value(a) + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8;
        let y = |a: Axis| ((1.0 - pad.value(a)) * 127.5).round().clamp(0.0, 255.0) as u8;
        Some(PadState { buttons, sticks: [x(Axis::LeftStickX), y(Axis::LeftStickY), x(Axis::RightStickX), y(Axis::RightStickY)], mouse: MouseState::default() })
    }

    /// A key's share of the pad word for the movie skip test, from the game's PC keyboard map: PAUSE keys stand
    /// for start (0x800) and POPUP_SELECT keys for cross (0x40); keys bound to any other action change the word
    /// without either bit; unbound keys are ignored (None).
    pub fn movie_key(&self, code: KeyCode) -> Option<u32> {
        let bound = |a: &str| self.map.keys(a).contains(&code);
        if bound("PAUSE") {
            Some(0x800)
        } else if bound("POPUP_SELECT") {
            Some(0x40)
        } else {
            crate::controlmap::ACTIONS.iter().any(|a| bound(a)).then_some(0)
        }
    }

    /// The held keys as menu pad bits through the game's PC keyboard map (pc_controls_keyboard_only.map): POPUP_UP
    /// (up arrow) up 0x1000, POPUP_DOWN down 0x4000, POPUP_LEFT left 0x8000, POPUP_RIGHT right 0x2000, POPUP_SELECT
    /// (Enter) cross 0x40, POPUP_BACK (B) triangle 0x10, PAUSE (P) start 0x800, and the port's keys for the other
    /// buttons (`controlmap::MENU_KEYS`). Escape also stands for triangle on
    /// the front end (a port choice: no map binds it).
    pub fn menu_keys(&self, held: &HashSet<KeyCode>) -> u32 {
        let mut w = held.iter().fold(0, |w, &k| w | self.menu_key(k));
        if held.contains(&KeyCode::Escape) {
            w |= 0x10;
        }
        w
    }

    /// One key's menu pad bits.
    pub fn menu_key(&self, code: KeyCode) -> u32 {
        crate::controlmap::MENU_KEYS.iter().filter(|(a, _)| self.map.keys(a).contains(&code)).fold(0, |w, (_, b)| w | b)
    }

    /// The driving keys that are not also menu keys as a stick (PC-only), for the screens that read one: steering and
    /// gas / brake are its axes. W A S D by default.
    pub fn key_stick(&self, held: &HashSet<KeyCode>) -> [u8; 2] {
        let down = |a: &str| self.map.keys(a).iter().any(|k| held.contains(k) && self.menu_key(*k) == 0);
        let axis = |low: &str, high: &str| match (down(low), down(high)) {
            (true, false) => 0,
            (false, true) => 255,
            _ => 128,
        };
        [axis("STEER_LEFT", "STEER_RIGHT"), axis("GAS", "BRAKE")]
    }

    /// Whether any action the engine reads has `code`.
    pub fn uses(&self, code: KeyCode) -> bool {
        self.map.uses(code)
    }

    /// Whether the keyboard map binds `code` to `action` (pc_controls_keyboard_only.map: PAUSE, POPUP_UP, ...).
    pub fn bound(&self, action: &str, code: KeyCode) -> bool {
        self.map.keys(action).contains(&code)
    }

    /// Local player `slot`'s (1..3) driving controls in split-screen: gamepad `slot` through the PS2 pad map, as
    /// player 1's pad is read in [`Input::controls`] (no keyboard or mouse: those stay player 1's). Of the press-edge
    /// actions only CAM_UP is read for these players (shifts, IN_ZONE and music are player 1's).
    pub fn pad_controls(&mut self, slot: usize) -> Controls {
        let mut c = Controls { manual: self.manual, sensitivity: self.sensitivity, ..Default::default() };
        let (Some(pad), Some(m)) = (self.pad_state_of(slot), self.map_for(slot).cloned()) else { return c };
        let a = |n: &str| m.value(n, &pad);
        let x = a("GAS") - a("BRAKE") - a("REDUNDANT_FUCKING_GAS_FOR_DESIGNERS");
        c.throttle = x.max(0.0);
        c.brake = (-x).max(0.0);
        c.steer = -a("STEER_AXIS");
        c.stick_y = a("STEER_AXIS_UP_DN");
        c.handbrake = a("HANDBRAKE") != 0.0;
        c.stunt = a("WEIGHT_XFER") != 0.0;
        c.lookback = a("LOOKBACK") != 0.0;
        c.horn = a("HORN") != 0.0;
        c.headlights = a("HEADLIGHTS") != 0.0;
        c.nitro = a("NITRO") != 0.0;
        c.hydraulics = a("HYDRAULICS") != 0.0;
        c.wheels = WHEEL_ACTIONS.map(|n| a(n) != 0.0);
        c.cam_pans = PAN_ACTIONS.map(|n| a(n) != 0.0);
        let cam = a("CAM_UP") != 0.0;
        c.cam_up = cam && !self.pad_cam_held[slot];
        c.cam_up_held = cam;
        self.pad_cam_held[slot] = cam;
        let pan = c.cam_pans[0] || c.cam_pans[1];
        c.cam_pan = pan && !self.pad_pan_held[slot];
        self.pad_pan_held[slot] = pan;
        // The press edges FUN_0050B3A8 takes on this player's controller: SHIFT_UP / SHIFT_DOWN (bound only when the
        // player's map binds them) and MUSIC_UP / MUSIC_DOWN.
        let edges = [a("SHIFT_UP"), a("SHIFT_DOWN"), a("MUSIC_UP"), a("MUSIC_DOWN")].map(|v| v != 0.0);
        let held = &mut self.pad_edges_held[slot];
        let new: [bool; 4] = std::array::from_fn(|k| edges[k] && !held[k]);
        *held = edges;
        [c.shift_up, c.shift_down, c.music_up, c.music_down] = new;
        c
    }

    pub fn controls(&mut self, keys: &HashSet<KeyCode>, dt: f32) -> Controls {
        let down = |k: &[KeyCode]| k.iter().any(|k| keys.contains(k));
        let map = &self.map;
        let action = |name: &str| down(map.keys(name));
        let mut c = Controls {
            throttle: action("GAS") as u8 as f32,
            brake: action("BRAKE") as u8 as f32,
            steer: 0.0,
            handbrake: action("HANDBRAKE"),
            stunt: action("WEIGHT_XFER"),
            stick_y: 0.0,
            reset: action("PC_RESET"),
            manual: self.manual,
            sensitivity: self.sensitivity,
            shift_up: false,
            shift_down: false,
            cam_up: false,
            cam_up_held: false,
            cam_pan: false,
            cam_pans: [false; 4],
            skip: false,
            lookback: action("LOOKBACK"),
            horn: action("HORN"),
            headlights: action("HEADLIGHTS"),
            in_zone: false,
            nitro: action("NITRO"),
            hydraulics: action("HYDRAULICS"),
            wheels: WHEEL_ACTIONS.map(|n| action(n)),
            music_up: false,
            music_down: false,
            ai: None,
        };
        // SHIFT_UP / SHIFT_DOWN press edges (FUN_0050B3A8) from the keyboard map (E / Q); the pad maps bind none.
        let (up, dn) = (action("SHIFT_UP"), action("SHIFT_DOWN"));
        c.shift_up = up && !self.shift_held.0;
        c.shift_down = dn && !self.shift_held.1;
        self.shift_held = (up, dn);
        // CAM_UP press edge (FUN_0050B3A8(…, 11)): the PC map's CAM_UP key or the pad map's (psx2 maps: button 16,
        // triangle), edge taken below.
        let mut cam = action("CAM_UP");
        // CAM_PAN_LEFT / RIGHT (the PC keyboard map binds neither; the pad maps' D-pad left / right).
        let mut pans = PAN_ACTIONS.map(|n| action(n));
        // IN_ZONE press edge (keyboard map key 44 = Z; pad map below).
        let mut zone = action("IN_ZONE");
        let (mut mu, mut md) = (action("MUSIC_UP"), action("MUSIC_DOWN"));
        // Digital steering target; the car's controller smooths it with the driver tune (vehicle.rs).
        let target = (action("STEER_LEFT") as i32 - action("STEER_RIGHT") as i32) as f32;
        let _ = dt;
        self.keyboard_steer = target;
        c.steer = target;

        // The pad through the chosen PS2 map (settings `pad_scheme`, psx2_controls_automatic_<a|b|c>.map), as
        // FUN_0050CE60 reads it: x = GAS − BRAKE − REDUNDANT_GAS, steer = −STEER_AXIS (ours is +1 = left).
        let mut devices = Vec::new();
        if let (Some(pad), Some(m)) = (self.pad_state(), self.pad_map().cloned()) {
            devices.push((m, pad));
        }
        // The PC mouse map (settings `mouse_steering`) through the same poll: cursor x steers, buttons drive.
        if let Some(m) = self.mouse_map.clone() {
            devices.push((m, PadState { mouse: self.mouse, ..PadState::default() }));
        }
        for (m, pad) in devices {
            let a = |n: &str| m.value(n, &pad);
            let x = a("GAS") - a("BRAKE") - a("REDUNDANT_FUCKING_GAS_FOR_DESIGNERS");
            c.throttle = c.throttle.max(x.max(0.0));
            c.brake = c.brake.max((-x).max(0.0));
            let s = a("STEER_AXIS");
            if s != 0.0 {
                c.steer = -s;
            }
            let y = a("STEER_AXIS_UP_DN");
            if y != 0.0 {
                c.stick_y = y;
            }
            c.handbrake |= a("HANDBRAKE") != 0.0;
            c.stunt |= a("WEIGHT_XFER") != 0.0;
            c.lookback |= a("LOOKBACK") != 0.0;
            c.horn |= a("HORN") != 0.0;
            c.headlights |= a("HEADLIGHTS") != 0.0;
            zone |= a("IN_ZONE") != 0.0;
            mu |= a("MUSIC_UP") != 0.0;
            md |= a("MUSIC_DOWN") != 0.0;
            c.nitro |= a("NITRO") != 0.0;
            c.hydraulics |= a("HYDRAULICS") != 0.0;
            for (w, n) in c.wheels.iter_mut().zip(WHEEL_ACTIONS) {
                *w |= a(n) != 0.0;
            }
            cam |= a("CAM_UP") != 0.0;
            for (p, n) in pans.iter_mut().zip(PAN_ACTIONS) {
                *p |= a(n) != 0.0;
            }
        }
        c.cam_up = cam && !self.cam_held;
        c.cam_up_held = cam;
        self.cam_held = cam;
        let pan = pans[0] || pans[1];
        c.cam_pans = pans;
        // Raw pad bits 0x810, newly pressed; on the keyboard the map's POPUP_BACK and PAUSE keys stand for them.
        let skip = (self.pad_buttons() | self.menu_keys(keys)) & 0x810;
        c.skip = skip & !self.skip_held != 0;
        self.skip_held = skip;
        c.cam_pan = pan && !self.pan_held;
        self.pan_held = pan;
        // MUSIC_UP / MUSIC_DOWN press edges (keyboard map keys 13 / 12, pad 8192 / 32768).
        c.music_up = mu && !self.music_held.0;
        c.music_down = md && !self.music_held.1;
        self.music_held = (mu, md);
        c.in_zone = zone && !self.zone_held;
        self.zone_held = zone;
        if let Some(a) = self.agent_drive {
            merge_drive(&mut c, a);
        }
        c
    }
}

/// WHEEL_FRONT_LEFT..BACK_RIGHT (map actions 36..39), in the hydraulics' slot order.
const PAN_ACTIONS: [&str; 4] = ["CAM_PAN_LEFT", "CAM_PAN_RIGHT", "CAM_PAN_UP", "CAM_PAN_DOWN"];
const WHEEL_ACTIONS: [&str; 4] = ["WHEEL_FRONT_LEFT", "WHEEL_FRONT_RIGHT", "WHEEL_BACK_LEFT", "WHEEL_BACK_RIGHT"];

#[cfg(test)]
mod agent_merge_tests {
    use super::*;

    #[test]
    fn local_hydraulics_maps_are_independent_and_restore_current_bindings() {
        let mut profile = [(0, 0); 40];
        profile[2] = (6, 4);
        let mut input = Input::new(None, Some(PadMap::from_bindings(&profile)), None, false, false, 0.0);
        let pad = PadState { buttons: 4, ..Default::default() };
        for active in 0..4 {
            input.set_hydraulics_map(active, true);
            for slot in 0..4 {
                let m = input.map_for(slot).unwrap();
                assert_eq!(m.value("WHEEL_FRONT_LEFT", &pad) != 0.0, slot == active);
                assert_eq!(m.value("GAS", &pad) != 0.0, slot != active);
            }
            input.set_hydraulics_map(active, false);
        }
        input.set_hydraulics_map(0, true);
        input.set_hydraulics_map(1, true);
        profile[2] = (6, 8);
        input.set_pad_map(PadMap::from_bindings(&profile));
        input.set_hydraulics_map(0, false);
        assert_eq!(input.pad_map().unwrap().bindings["GAS"], (6, 8));
        assert_eq!(input.map_for(1).unwrap().value("WHEEL_FRONT_LEFT", &pad), 1.0);
    }

    #[test]
    fn agent_sticks_take_the_larger_deflection_per_axis() {
        assert_eq!(merge_sticks([128, 20, 200, 128], [0, 128, 140, 255]), [0, 20, 200, 255]);
        // Equal deflection keeps the player's.
        assert_eq!(merge_sticks([100, 128, 128, 128], [156, 128, 128, 128]), [100, 128, 128, 128]);
    }

    #[test]
    fn agent_drive_never_hides_the_player() {
        let mut c = Controls { throttle: 1.0, steer: -0.2, ..Default::default() };
        merge_drive(&mut c, [0.5, 0.6, 0.3]);
        assert_eq!((c.throttle, c.steer, c.brake), (1.0, 0.6, 0.3));
        let mut c = Controls { steer: 0.9, ..Default::default() };
        merge_drive(&mut c, [2.0, -0.5, 0.0]);
        assert_eq!((c.throttle, c.steer), (1.0, 0.9));
    }
}

#[test]
fn held_menu_buttons_repeat() {
    let mut r = MenuRepeat::default();
    // Held while the menu opens: down counts at once, cross after 0.5 s, a key only once released.
    let held: Vec<u32> = (0..36).map(|i| r.update(0x4040, 0x1000, 10.0 + f64::from(i) / 64.0).1).collect();
    assert_eq!((held[0], held[33]), (0x4000, 0x4040));
    assert_eq!(held.iter().filter(|&&w| w != 0).count(), 2);
    r.update(0, 0, 10.7);
    assert_eq!(r.update(0, 0x1000, 10.75), (0x1000, 0));
    // From the movies nothing held counts.
    r.block();
    assert!((0..60).all(|i| r.update(0x4040, 0, 11.0 + f64::from(i) / 64.0) == (0, 0)));
    let mut fired = Vec::new();
    r.update(0, 0, 12.45);
    r.update(0x4000, 0, 12.5);
    for i in 1..=64 {
        let t = 12.5 + f64::from(i) / 64.0;
        if r.update(0x4400, 0, t).1 != 0 {
            fired.push(i);
        }
    }
    assert_eq!(fired, [33, 43, 53, 63], "after 0.5 s, then every 0.15 s; R3 never");
    // 0.7 of the way is byte 217 (0.702), not 216 (0.694).
    assert_eq!([216, 217].map(|y| stick_buttons([128, y, 0, 0])), [0, 0x4000]);
    assert_eq!(stick_buttons([0, 128, 0, 0]), 0x8000);
}

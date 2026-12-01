//! Driving input: keyboard and gamepads (gilrs: XInput and others). Keyboard and pad are combined.
//!
//! Keyboard: the game's PC keyboard map (`tune/controller/pc_controls_keyboard_only.map`, see controlmap.rs) when
//! exported: Up gas, Down brake, Left/Right steer, Space handbrake. W/S/A/D and R (reset) stay as extras.
//! Steering is smoothed per car by the traced controller logic in vehicle.rs (driver tune SteerRate etc.).
//! gamepad   right trigger throttle, left trigger brake/reverse, left stick steer, A/South handbrake, Y/North reset

use crate::controlmap::KeyboardMap;
use crate::vehicle::Controls;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

pub struct Input {
    gilrs: Option<gilrs::Gilrs>,
    keyboard_steer: f32,
    map: KeyboardMap,
    /// Settings `manual_transmission` (controller flag 0x4).
    manual: bool,
    /// SHIFT_UP / SHIFT_DOWN held last frame, for the press edges.
    shift_held: (bool, bool),
}

impl Input {
    pub fn new(map: Option<KeyboardMap>, manual: bool) -> Self {
        let gilrs = match gilrs::Gilrs::new() {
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
        };
        Input { gilrs, keyboard_steer: 0.0, map: map.unwrap_or_default(), manual, shift_held: (false, false) }
    }

    /// The first gamepad's buttons as the game's pad word (DAT_006BB57C): ~(data[2] << 8 | data[3]) of the libpad
    /// report, so L2 1, R2 2, L1 4, R1 8, triangle 0x10, circle 0x20, cross 0x40, square 0x80, select 0x100,
    /// L3 0x200, R3 0x400, start 0x800, up 0x1000, right 0x2000, down 0x4000, left 0x8000. The layout agrees with
    /// every default map (controls.md 4.4: GAS 64 = cross, BRAKE 128 = square, HORN 1024 = R3, IN_ZONE 512 = L3).
    pub fn pad_buttons(&mut self) -> u32 {
        let Some(g) = &mut self.gilrs else { return 0 };
        while g.next_event().is_some() {}
        let Some((_, pad)) = g.gamepads().next() else { return 0 };
        use gilrs::Button::*;
        [
            (LeftTrigger2, 1), (RightTrigger2, 2), (LeftTrigger, 4), (RightTrigger, 8), (North, 0x10), (East, 0x20),
            (South, 0x40), (West, 0x80), (Select, 0x100), (LeftThumb, 0x200), (RightThumb, 0x400), (Start, 0x800),
            (DPadUp, 0x1000), (DPadRight, 0x2000), (DPadDown, 0x4000), (DPadLeft, 0x8000),
        ]
        .into_iter()
        .filter(|(b, _)| pad.is_pressed(*b))
        .fold(0, |w, (_, bit)| w | bit)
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

    pub fn controls(&mut self, keys: &HashSet<KeyCode>, dt: f32) -> Controls {
        let down = |k: &[KeyCode]| k.iter().any(|k| keys.contains(k));
        let map = &self.map;
        let action = |name: &str, extra: &[KeyCode]| down(map.keys(name)) || down(extra);
        let mut c = Controls {
            throttle: action("GAS", &[KeyCode::KeyW, KeyCode::ArrowUp]) as u8 as f32,
            brake: action("BRAKE", &[KeyCode::KeyS, KeyCode::ArrowDown]) as u8 as f32,
            steer: 0.0,
            handbrake: action("HANDBRAKE", &[KeyCode::Space]),
            stunt: action("WEIGHT_XFER", &[]),
            stick_y: 0.0,
            reset: down(&[KeyCode::KeyR]),
            manual: self.manual,
            shift_up: false,
            shift_down: false,
        };
        // SHIFT_UP / SHIFT_DOWN press edges (FUN_0050B3A8) from the keyboard map (E / Q); the pad maps bind none.
        let (up, dn) = (action("SHIFT_UP", &[]), action("SHIFT_DOWN", &[]));
        c.shift_up = up && !self.shift_held.0;
        c.shift_down = dn && !self.shift_held.1;
        self.shift_held = (up, dn);
        // Digital steering target; the car's controller smooths it with the driver tune (vehicle.rs).
        let target = (action("STEER_LEFT", &[KeyCode::KeyA, KeyCode::ArrowLeft]) as i32 - action("STEER_RIGHT", &[KeyCode::KeyD, KeyCode::ArrowRight]) as i32) as f32;
        let _ = dt;
        self.keyboard_steer = target;
        c.steer = target;

        if let Some(g) = &mut self.gilrs {
            while g.next_event().is_some() {}
            if let Some((_, pad)) = g.gamepads().next() {
                use gilrs::{Axis, Button};
                let trigger = |b: Button| pad.button_data(b).map(|d| d.value()).unwrap_or(0.0);
                let stick = pad.value(Axis::LeftStickX);
                // Analog actions get a 0.1 dead zone (FUN_0050B2A0).
                let stick = if stick.abs() <= 0.1 { 0.0 } else { (stick - stick.signum() * 0.1) / 0.9 };
                c.throttle = c.throttle.max(trigger(Button::RightTrigger2));
                c.brake = c.brake.max(trigger(Button::LeftTrigger2));
                if stick != 0.0 {
                    c.steer = -stick;
                }
                // Axis 1 with the PS2 convention (up = negative); gilrs reports up as positive.
                c.stick_y = -pad.value(Axis::LeftStickY);
                c.handbrake |= pad.is_pressed(Button::South);
                c.reset |= pad.is_pressed(Button::North);
            }
        }
        c
    }
}

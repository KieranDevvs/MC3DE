//! Driving input: keyboard and gamepads (gilrs: XInput and others). Keyboard and pad are combined.
//!
//! Keyboard: the game's PC keyboard map (`tune/controller/pc_controls_keyboard_only.map`, see controlmap.rs) when
//! exported: Up gas, Down brake, Left/Right steer, Space handbrake. W/S/A/D and R (reset) stay as extras.
//! The digital-steering ramp below is interim (GU-18) until the controller code is traced.
//! gamepad   right trigger throttle, left trigger brake/reverse, left stick steer, A/South handbrake, Y/North reset

use crate::controlmap::KeyboardMap;
use crate::vehicle::Controls;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

pub struct Input {
    gilrs: Option<gilrs::Gilrs>,
    keyboard_steer: f32,
    map: KeyboardMap,
}

impl Input {
    pub fn new(map: Option<KeyboardMap>) -> Self {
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
        Input { gilrs, keyboard_steer: 0.0, map: map.unwrap_or_default() }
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
            reset: down(&[KeyCode::KeyR]),
        };
        // Keyboard steering ramps like an analogue stick (interim rates, GU-18).
        let target = (action("STEER_LEFT", &[KeyCode::KeyA, KeyCode::ArrowLeft]) as i32 - action("STEER_RIGHT", &[KeyCode::KeyD, KeyCode::ArrowRight]) as i32) as f32;
        let rate = if target == 0.0 { 6.0 } else { 3.5 };
        self.keyboard_steer += (target - self.keyboard_steer).clamp(-rate * dt, rate * dt);
        c.steer = self.keyboard_steer;

        if let Some(g) = &mut self.gilrs {
            while g.next_event().is_some() {}
            if let Some((_, pad)) = g.gamepads().next() {
                use gilrs::{Axis, Button};
                let trigger = |b: Button| pad.button_data(b).map(|d| d.value()).unwrap_or(0.0);
                let stick = pad.value(Axis::LeftStickX);
                let stick = if stick.abs() < 0.12 { 0.0 } else { stick };
                c.throttle = c.throttle.max(trigger(Button::RightTrigger2));
                c.brake = c.brake.max(trigger(Button::LeftTrigger2));
                if stick != 0.0 {
                    c.steer = -stick;
                }
                c.handbrake |= pad.is_pressed(Button::South);
                c.reset |= pad.is_pressed(Button::North);
            }
        }
        c
    }
}

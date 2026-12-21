//! The options a profile keeps (S-01, pc-save.md "Options"): on the PS2 the control map, camera, HUD, audio, vibration,
//! subtitle and language options are part of the options structure 0x6E0398, which the career file stores whole
//! (savegame.md). The engine's live values are in `Settings`; a save carries its own copy. The PC-only settings (window,
//! graphics, the user volume sliders, the keyboard) stay in `settings.json` alone.

use serde::{Deserialize, Serialize};

use crate::settings::{Settings, HUD_ARROWS, SOUND_MODES};

/// Each field is `Settings`' field of the same name, with its PS2 offset there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad_bindings: Option<Vec<[i32; 2]>>,
    /// Player 2's map, options +0x140.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad2_bindings: Option<Vec<[i32; 2]>>,
    pub vibration: bool,
    pub airbag_pattern: u8,
    pub cinematic_camera: bool,
    pub camera_shake: bool,
    pub hill_camera: bool,
    pub rear_mirror: u8,
    pub hud_arrow: String,
    pub default_camera: u8,
    pub minimap_rotation: bool,
    pub icon_transparency: bool,
    pub steering_sensitivity: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movie_subtitles: Option<bool>,
    pub game_volumes: [f32; 4],
    pub sound_mode: String,
    pub cheat_hotkeys: Vec<String>,
    pub language: String,
}

impl Default for ProfileOptions {
    fn default() -> Self {
        Self::of(&Settings::default().clamped())
    }
}

fn word(o: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(o[at..at + 4].try_into().unwrap())
}

impl ProfileOptions {
    /// The live options.
    pub fn of(s: &Settings) -> Self {
        ProfileOptions {
            pad_bindings: s.pad_bindings.clone(),
            pad2_bindings: s.pad2_bindings.clone(),
            vibration: s.vibration,
            airbag_pattern: s.airbag_pattern,
            cinematic_camera: s.cinematic_camera,
            camera_shake: s.camera_shake,
            hill_camera: s.hill_camera,
            rear_mirror: s.rear_mirror,
            hud_arrow: s.hud_arrow.clone(),
            default_camera: s.default_camera,
            minimap_rotation: s.minimap_rotation,
            icon_transparency: s.icon_transparency,
            steering_sensitivity: s.steering_sensitivity,
            movie_subtitles: s.movie_subtitles,
            game_volumes: s.game_volumes,
            sound_mode: s.sound_mode.clone(),
            cheat_hotkeys: s.cheat_hotkeys.clone(),
            language: s.language.clone(),
        }
    }

    /// A new save's options: FUN_00577980 resets the structure (FUN_004BB5F8 → FUN_004BC790). The reset keeps the
    /// language in use (+0x560 = DAT_00619AF8), turns the subtitles on for one other than English (+0x2D2) and fills
    /// the ten strings +0x363 with `hotkeys` (`ps2save::taunts`).
    pub fn reset(language: &str, hotkeys: Vec<String>) -> Self {
        ProfileOptions { language: language.into(), movie_subtitles: Some(language != "en"), cheat_hotkeys: hotkeys, ..Self::default() }
    }

    /// The load's copy back to the live options (FUN_004BC1B8), with the settings file's range checks.
    pub fn apply(&self, s: &mut Settings) {
        let o = self.clone();
        s.pad_bindings = o.pad_bindings;
        s.pad2_bindings = o.pad2_bindings;
        s.vibration = o.vibration;
        s.airbag_pattern = o.airbag_pattern;
        s.cinematic_camera = o.cinematic_camera;
        s.camera_shake = o.camera_shake;
        s.hill_camera = o.hill_camera;
        s.rear_mirror = o.rear_mirror;
        s.hud_arrow = o.hud_arrow;
        s.default_camera = o.default_camera;
        s.minimap_rotation = o.minimap_rotation;
        s.icon_transparency = o.icon_transparency;
        s.steering_sensitivity = o.steering_sensitivity;
        s.movie_subtitles = o.movie_subtitles;
        s.game_volumes = o.game_volumes;
        s.sound_mode = o.sound_mode;
        s.cheat_hotkeys = o.cheat_hotkeys;
        s.language = o.language;
        *s = std::mem::take(s).clamped();
    }

    /// Writes player 0's options into a PS2 options structure, and player 1's control map (+0x140); player 1's other
    /// options, which the engine does not have, keep the structure's. A `pad_bindings` / `pad2_bindings` of `None`
    /// keeps that control map, and empty hotkeys their strings.
    pub fn put(&self, o: &mut [u8]) {
        let mut put = |at: usize, v: u32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let mut s = Settings::default();
        self.apply(&mut s);
        for (i, b) in s.pad_bindings.iter().flatten().take(40).enumerate() {
            put(i * 8, b[0] as u32);
            put(i * 8 + 4, b[1] as u32);
        }
        for (i, b) in s.pad2_bindings.iter().flatten().take(40).enumerate() {
            put(0x140 + i * 8, b[0] as u32);
            put(0x140 + i * 8 + 4, b[1] as u32);
        }
        put(0x280, s.vibration as u32);
        put(0x288, match (s.cinematic_camera, s.camera_shake) {
            (false, false) => 0,
            (true, true) => 1,
            (true, false) => 2,
            (false, true) => 3,
        });
        put(0x290, s.hill_camera as u32);
        put(0x298, s.rear_mirror as u32);
        put(0x2A0, s.hud_arrow_index() as u32);
        put(0x2A8, s.default_camera as u32);
        put(0x2B0, !s.minimap_rotation as u32);
        put(0x2B8, !s.icon_transparency as u32);
        put(0x2C8, (s.steering_sensitivity as f32 * 0.1).to_bits());
        for (i, v) in s.game_volumes.iter().enumerate() {
            put(0x2D4 + 4 * i, v.to_bits());
        }
        put(0x2E4, s.sound_mode_index() as u32);
        put(0x560, crate::frontend::LANGUAGES.iter().position(|l| *l == s.lang()).unwrap_or(0) as u32);
        o[0x55E] = s.airbag_pattern;
        o[0x2D2..0x2D4].copy_from_slice(&(s.subtitles() as u16).to_le_bytes());
        for (i, h) in s.cheat_hotkeys.iter().take(10).enumerate().filter(|(_, h)| !h.is_empty()) {
            let at = 0x363 + i * 0x28;
            o[at..at + 0x28].fill(0);
            for (b, c) in o[at..at + 0x27].iter_mut().zip(h.chars()) {
                *b = c as u32 as u8;
            }
        }
    }

    /// Player 0's options from a PS2 options structure, each value as its option screen reads it (frontend.md).
    pub fn read(o: &[u8]) -> Self {
        let d = Self::default();
        let camera = word(o, 0x288);
        let g = f32::from_bits(word(o, 0x2C8));
        ProfileOptions {
            pad_bindings: Some((0..40).map(|i| [word(o, i * 8) as i32, word(o, i * 8 + 4) as i32]).collect()),
            pad2_bindings: Some((0..40).map(|i| [word(o, 0x140 + i * 8) as i32, word(o, 0x140 + i * 8 + 4) as i32]).collect()),
            vibration: word(o, 0x280) == 1,
            airbag_pattern: o[0x55E],
            cinematic_camera: matches!(camera, 1 | 2),
            camera_shake: matches!(camera, 1 | 3),
            hill_camera: word(o, 0x290) == 1,
            rear_mirror: word(o, 0x298).min(2) as u8,
            hud_arrow: HUD_ARROWS[word(o, 0x2A0).min(2) as usize].into(),
            default_camera: if o[0x2A8] < 5 { o[0x2A8] } else { d.default_camera },
            minimap_rotation: word(o, 0x2B0) == 0,
            icon_transparency: o[0x2B8] != 1,
            steering_sensitivity: if g.is_finite() { (g.clamp(-1.0, 1.0) * 10.0).round() as i32 } else { 0 },
            movie_subtitles: Some(o[0x2D2..0x2D4] != [0, 0]),
            game_volumes: std::array::from_fn(|i| f32::from_bits(word(o, 0x2D4 + 4 * i))),
            sound_mode: SOUND_MODES.get(word(o, 0x2E4) as usize).unwrap_or(&SOUND_MODES[0]).to_string(),
            cheat_hotkeys: (0..10).map(|i| o[0x363 + i * 0x28..0x363 + (i + 1) * 0x28].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect()).collect(),
            language: crate::frontend::LANGUAGES.get(word(o, 0x560) as usize).unwrap_or(&"en").to_string(),
        }
    }
}

/// Writes the settings file and, when a profile is loaded and its options changed, the profile's copy of them. The PS2
/// marks the options changed (FUN_004BBFE8) and waits for a save point; as with the nickname, the engine writes at
/// once, so quitting from the menus keeps the change. Only the options of the file are replaced: the rest of the
/// session's progress still waits for its save point.
pub fn store(settings: &Settings, save: &mut Option<crate::save::Save>) {
    settings.save();
    let Some(s) = save else { return };
    let now = ProfileOptions::of(settings);
    if s.options.as_ref() == Some(&now) {
        return;
    }
    s.options = Some(now);
    let Some(dir) = crate::save::Save::dir() else { return };
    let path = crate::save::Save::file(&dir, &s.profile);
    let written = crate::save::Save::load(&path).and_then(|mut f| {
        f.options = s.options.clone();
        f.store(&path)
    });
    match written {
        Ok(()) => log::info!("save {} written (options)", s.profile),
        Err(e) => log::warn!("save {}: {e:#}", s.profile),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed() -> ProfileOptions {
        ProfileOptions {
            pad_bindings: Some((0..40).map(|i| [i, 39 - i]).collect()),
            pad2_bindings: Some((0..40).map(|i| [39 - i, i]).collect()),
            vibration: false,
            airbag_pattern: 3,
            cinematic_camera: false,
            camera_shake: true,
            hill_camera: false,
            rear_mirror: 1,
            hud_arrow: "Off".into(),
            default_camera: 4,
            minimap_rotation: false,
            icon_transparency: true,
            steering_sensitivity: -7,
            movie_subtitles: Some(true),
            game_volumes: [0.1, 0.2, 0.3, 0.4].map(crate::settings::round_tenth),
            sound_mode: "Mono".into(),
            cheat_hotkeys: (0..10).map(|i| format!("code{i}")).collect(),
            language: "de".into(),
        }
    }

    #[test]
    fn options_go_through_the_settings_and_leave_the_pc_ones() {
        let mut s = Settings { width: 1920, volume_music: 0.5, mute: true, ..Settings::default() };
        changed().apply(&mut s);
        assert_eq!(ProfileOptions::of(&s), changed());
        assert_eq!((s.width, s.volume_music, s.mute), (1920, 0.5, true));
    }

    #[test]
    fn options_round_trip_the_ps2_structure() {
        let mut o = vec![0u8; crate::ps2save::OPTIONS_SIZE];
        changed().put(&mut o);
        assert_eq!(ProfileOptions::read(&o), changed());
        for (cinematic_camera, camera_shake, v) in [(false, false, 0), (true, true, 1), (true, false, 2), (false, true, 3)] {
            let c = ProfileOptions { cinematic_camera, camera_shake, ..changed() };
            c.put(&mut o);
            assert_eq!(o[0x288], v);
            assert_eq!(ProfileOptions::read(&o), c);
        }
        // Player 1's map is its own (+0x140); its other copies are not touched.
        assert_eq!(o[0x140], 39);
        assert!(o[0x284] == 0 && o[0x28C] == 0);
    }

    #[test]
    fn a_new_save_keeps_only_the_language() {
        let r = ProfileOptions::reset("fr", vec!["x".into()]);
        assert_eq!((r.language.as_str(), r.movie_subtitles, r.default_camera, r.rear_mirror), ("fr", Some(true), 2, 2));
        assert_eq!(ProfileOptions::reset("en", Vec::new()).movie_subtitles, Some(false));
    }
}

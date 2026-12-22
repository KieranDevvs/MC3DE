//! User settings (E-07): `settings.json` in the per-user config folder (`%APPDATA%\MC3DE` on Windows,
//! `$XDG_CONFIG_HOME/mc3de` or `~/.config/mc3de` elsewhere; `MC3_SETTINGS` overrides the file path). Written with
//! the defaults on first run; unknown or missing fields fall back to the defaults. Command-line options override it.
//! It also holds the game's own options as last used; a loaded profile brings its own copy (`profile_options`, S-01).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// NVIDIA DLSS (PC-only, PC-08; `dlss`): off, antialiasing at the full size, or how small the scene is drawn before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DlssMode {
    #[default]
    Off,
    Dlaa,
    Quality,
    Balanced,
    Performance,
    UltraPerformance,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowMode {
    #[default]
    Windowed,
    /// Borderless full screen on the current monitor.
    Borderless,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub window_mode: WindowMode,
    pub vsync: bool,
    /// Multisample anti-aliasing: 1 (off, as on the PS2), 2, 4 or 8; the GPU's next lower count where it lacks one
    /// (every wgpu backend has 4).
    pub msaa: u32,
    /// Anisotropic texture filtering: 1 (off, as on the PS2), 2, 4, 8 or 16. PC-only, as are the next four
    /// (`mc3_render::enhance`), all off by default and left out of the PS2 look.
    pub texture_filtering: u16,
    /// Ambient occlusion: 0 off, 1 low, 2 high.
    pub ambient_occlusion: u8,
    /// Reflections in the road: 0 off, 1 low, 2 high.
    pub road_reflections: u8,
    /// Bloom: 0 off, 1 low, 2 high.
    pub bloom: u8,
    /// Sharpening, 0 (off)..1.
    pub sharpening: f32,
    /// DLSS or DLAA, where the GPU has it; it takes the place of MSAA, FXAA and the render scale. Off by default.
    pub dlss: DlssMode,
    /// Scene resolution relative to the window, 0.25..2 (1 = native).
    pub render_scale: f32,
    /// FXAA post filter.
    pub fxaa: bool,
    /// PS2 look (R-23): the 3D scene drawn at the game's own 512 x 448 frame (`PS2_FRAME`) and stretched to the
    /// window, as the HUD already is; MSAA, FXAA and the render scale are ignored.
    pub ps2_look: bool,
    /// Car LOD distance scale (PC-03): the traced switch distances (30 / 50 / 100 m, F-16) × this; 1 = the PS2.
    pub lod_bias: f32,
    /// Draw distance scale (PC-03): the camera's far plane (the camera tunes' `CameraFar`, 1600 m) × this; 1 = the PS2.
    pub draw_distance: f32,
    /// Traffic drop shadows (GU-131).
    pub shadows: bool,
    /// 0: no framebuffer glow or speed blur, 1: framebuffer glow, 2: glow and speed blur.
    pub effects_quality: u8,
    /// "auto", "vulkan", "dx12", "metal" or "gl".
    pub backend: String,
    /// User volume sliders 0..1, multiplied onto the game's own mixer levels.
    pub volume_master: f32,
    pub volume_music: f32,
    pub volume_effects: f32,
    pub mute: bool,
    /// Manual gearbox: the controller then acts as with a map binding both SHIFT_UP and SHIFT_DOWN (flag 0x4,
    /// FUN_0050B260, controls.md 2.3). The PS2 maps never do, so the default is automatic.
    pub manual_transmission: bool,
    /// PS2 pad scheme for gamepads: "a", "b" or "c" (`psx2_controls_automatic_<x>.map`; A is the first entry in
    /// psx2_controls.maps).
    pub pad_scheme: String,
    /// The pad map as the controller screen (MenuCtrlConfig, screen 0x0C) leaves it: (DVC, KEY) for each of the 40
    /// actions (`controlmap::MAP_ACTIONS`), the profile's map in the options (0x6E0398 + slot · 0x140). None uses
    /// the `pad_scheme` preset's file.
    pub pad_bindings: Option<Vec<[i32; 2]>>,
    /// Player 2's pad map (the profile's second map, options +0x140; split-screen, M-01), as its controller screen
    /// leaves it. None uses the `.maps` list's first preset (`psx2_controls_automatic_a`), the options reset's map for
    /// both players (FUN_004BD0A8).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad2_bindings: Option<Vec<[i32; 2]>>,
    /// The cheat keyboard's hotkeys (options +0x363, ten 0x28-byte strings, FUN_004BBEF8): slots 0..4 unshifted, 5..9
    /// shifted, set from the cheat screen's R2 column (frontend.md "Cheat codes"). Empty strings by default.
    pub cheat_hotkeys: Vec<String>,
    /// Mouse driving through the game's PC mouse map (`pc_controls_mouse.map`, I-02): the cursor's x across the
    /// window steers (DVC 1 KEY 0), mouse buttons are GAS 1, BRAKE 2, HANDBRAKE 4 (DVC 3). The PS2 game never loads
    /// the PC maps, so the default is off.
    pub mouse_steering: bool,
    /// Pad vibration: the game's per-player `CM_Feedback` option (options +0x280, reset to on by FUN_004BC790;
    /// rumble.rs).
    pub vibration: bool,
    /// The airbag pattern of a parked car with air suspension (options +0x55E: 0 `ab_same` .. 4 `ab_r2l`, 255 `ab_none`),
    /// set by the garage's Airbags menu.
    pub airbag_pattern: u8,
    /// The game's Steering Sensitivity option, −10..10 as its menu shows it (g = n / 10; FUN_0034FD70 steps g by
    /// 0.1 within −1..1; the options reset FUN_004BC790 sets 0).
    pub steering_sensitivity: i32,
    /// Keyboard rebinding: action name (as in the game's maps: GAS, BRAKE, STEER_LEFT, STEER_RIGHT, HANDBRAKE,
    /// SHIFT_UP, SHIFT_DOWN, WEIGHT_XFER, LOOKBACK, HORN, CAM_UP, …) → key names (winit `KeyCode` names such as
    /// "KeyW", "ArrowUp", "Space", "ShiftLeft"). Each listed action's keys replace the ones from the game's PC map
    /// (`pc_controls_keyboard_only.map`); unlisted actions keep the map's keys. Empty by default.
    pub key_bindings: std::collections::BTreeMap<String, Vec<String>>,
    /// The race HUD on windows wider (or narrower) than 4:3: "4:3" keeps the HUD frame's 4:3 proportions, centred
    /// (round gauges stay round); "stretch" spreads the 512 x 448 frame over the whole window, as the PS2's 16:9
    /// option does (FUN_00527DE0 only changes the 3D aspect; the HUD keeps its frame coordinates, and only
    /// FUN_0028B7D0 divides an icon width by the aspect factor DAT_0061C318). PC-01.
    pub hud_aspect: String,
    /// The game's language (DAT_00619AF8, its options +0x560): "en", "es", "fr", "de" or "it", the codes of the
    /// table 0x616070 (FUN_002BDCB8) for slots 0..4. It picks the string tables, the movies' `lang` and the
    /// localised images. L-01.
    pub language: String,
    /// The music channel (DAT_006144D0, the options spinner FUN_001AD8E8; `CM_Music_Channel_<name>`): "Rap", "Pop",
    /// "Techno", "Drum", "Dance" or "All_Cities" (the game's default, 5). GU-05.
    pub music_channel: String,
    /// The rear-view mirror option (options 0x6E0398 +0x298 per player, FUN_004BD9E0; reset to 2 by FUN_004BC790):
    /// 0 always shown, 1 never, 2 (the game's default) only in a one-player race with AI racers whose type is not
    /// roam / find_hook (FUN_00292E30's +0x51). GU-62.
    pub rear_mirror: u8,
    /// The HUD's 3D arrow option (options 0x6E0398 +0x2A0 per profile, `CM_Arrow_Middle` / `CM_Arrow_Classic` /
    /// `CM_Arrow_Off`; reset to 1, Classic, by FUN_004BC790): "Middle", "Classic" or "Off" (hud.md "3D arrow").
    pub hud_arrow: String,
    /// The mini map's rotation (options +0x2B0 per profile, FUN_004BDA08; reset to 0, `CM_Mini_Map_Rotation_On`):
    /// true turns the map with the car (FUN_002868C8 takes the car's heading), false keeps north up (0, 1).
    pub minimap_rotation: bool,
    /// The default camera (options +0x2A8 per profile, DAT_006E0640; reset to 2): 0 POV, 1..4 chase1..4. Copied into
    /// the player's camera slot DAT_006F2CD8 when a session starts (FUN_0033EA98 / FUN_003495E0), from which the
    /// player's camera index (+0x48) is taken (FUN_00514A88, FUN_005173C0).
    pub default_camera: u8,
    /// The cinematic camera (options +0x288 per profile, 1 or 2 of its four values; reset 1, on): player +0x50, the
    /// look-back camera's random yaw and slow motion in the air (FUN_00515900 / FUN_00515C80).
    pub cinematic_camera: bool,
    /// The camera shake (options +0x288, 1 or 3; reset 1, on): player +0x51, the DrivingRumble scale and the camFX
    /// apply (camera.md "camFX").
    pub camera_shake: bool,
    /// The hill camera (options +0x290 per profile; reset 1, on): player +0x52, the chase cameras' +0x1B0 / +0x1B4
    /// from the vehicle record (0x51656C, `vehicle::hill_term`).
    pub hill_camera: bool,
    /// The movie subtitles option (options +0x2D2, FUN_004BBDE0; `CM_Movie_Subtitles_On` / `_Off`): reset by
    /// FUN_004BC790 to on only on the PAL disc (DAT_0061C4A4) with a language other than English (DAT_00619AF8 ≠ 0).
    /// `None` takes that default for the language. The PSS movies have none (movies.md); the in-engine cutscenes'
    /// `tune/subtitle/story` tracks read it (`subtitle.rs`).
    pub movie_subtitles: Option<bool>,
    /// The icon mode's transparency (options +0x2B8 per profile, FUN_004BDA28; reset to 1,
    /// `CM_Icon_Mode_Transparency_Off`): true draws the racers' world icons with the depth test off (FUN_003E9620 /
    /// FUN_002FF480: ZTST 1, always) instead of 2 (`icons`, applied at the game load).
    pub icon_transparency: bool,
    /// The game's audio options (options 0x6E0398 +0x2D4..+0x2E0, DAT_006E066C..678; reset by FUN_004BC790; the
    /// options screen MenuAudio, S-04): SFX, Voice, Music and Player Vehicle, 0..1 in tenths (FUN_004BD288). Each
    /// sound's volume is multiplied by its category's value (audio.md "Audio options").
    pub game_volumes: [f32; 4],
    /// The sound mode (options +0x2E4, DAT_006E067C; reset to 0): "Stereo", "Surround" or "Mono". The game hands it
    /// to the IOP sound library as an output mode (the manager update FUN_00206DB8 → FUN_00447DC8 with 0x1E / 0x20 /
    /// 0x1D); kept and shown, the PC output stays stereo (GU-89).
    pub sound_mode: String,
    /// Mod folders (PC-06), laid out like the exported data folder (`out/engine`): a file there replaces the
    /// exported file at the same relative path; earlier folders win. Only files the engine opens by name are
    /// replaced, not folder listings. Empty by default.
    pub mods: Vec<String>,
}

/// The graphics scales read where the camera and the car LOD are computed (PC-03): the LOD distances, the far plane, the car
/// shadows and the effects quality, their defaults until set.
static GRAPHICS: std::sync::Mutex<(f32, f32, bool, u8)> = std::sync::Mutex::new((1.0, 1.0, true, 2));

/// The MSAA counts the GPU draws the scene's formats with, as a bit set (`set_msaa_counts`); 1 and 4 always.
static MSAA_COUNTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1 | 4);

pub fn set_msaa_counts(counts: u32) {
    MSAA_COUNTS.store(counts | 1 | 4, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the session's GPU runs DLSS (`dlss::device`).
static DLSS_AVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_dlss_available(yes: bool) {
    DLSS_AVAILABLE.store(yes, std::sync::atomic::Ordering::Relaxed);
}

pub fn dlss_available() -> bool {
    DLSS_AVAILABLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// The largest count the GPU has up to `wanted`.
pub fn supported_samples(wanted: u32) -> u32 {
    let has = MSAA_COUNTS.load(std::sync::atomic::Ordering::Relaxed);
    [8, 4, 2, 1].into_iter().find(|&n| n <= wanted && has & n != 0).unwrap_or(1)
}

/// The game's audio option defaults (FUN_004BC790): SFX 0.8, Voice 1, Music 1, Player Vehicle 0.6.
pub const GAME_VOLUMES: [f32; 4] = [0.8, 1.0, 1.0, 0.6];

/// The game's audio options in use (the sounds' category multipliers), [`GAME_VOLUMES`] until set.
static AUDIO_OPTIONS: std::sync::Mutex<[f32; 4]> = std::sync::Mutex::new(GAME_VOLUMES);

/// Sets the game's audio options (SFX, Voice, Music, Player Vehicle), read when sounds are set up.
pub fn set_game_volumes(v: [f32; 4]) {
    *AUDIO_OPTIONS.lock().unwrap() = v;
}

/// The sound mode last sent to the sound library (the sound manager's +0x80, 0 from its constructor FUN_00205EE0).
static SENT_SOUND_MODE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// FUN_00206DB8: when the options' sound mode (+0x2E4: 0 stereo, 1 surround, 2 mono) differs from the last one sent,
/// the sound library gets 0x1E / 0x20 / 0x1D (FUN_00447DC8 → command 0x1012, `mc3_audio::set_output_mode`). An
/// unchanged stereo setting sends nothing, so the library keeps AUDVAG's start-up mode (the rear inversion).
pub fn sync_sound_mode(mode: usize) {
    if SENT_SOUND_MODE.swap(mode, std::sync::atomic::Ordering::Relaxed) != mode {
        mc3_audio::set_output_mode(match mode {
            1 => 0x20,
            2 => 0x1D,
            _ => 0x1E,
        });
    }
}

/// The game's audio option for a sound category (FUN_00205EE0: 0 SFX, 1 Voice, 2 Music, 3 Player Vehicle).
pub fn game_volume(category: usize) -> f32 {
    AUDIO_OPTIONS.lock().unwrap().get(category).copied().unwrap_or(1.0)
}

/// FUN_004BD288: clamps to [0, 1] and rounds to tenths, (int)(v·10 + 0.5) · 0.1.
pub fn round_tenth(v: f32) -> f32 {
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    (v * 10.0 + 0.5) as i32 as f32 * 0.1
}

/// The 3D arrow options in option order (MenuHud FUN_003524D8).
pub const HUD_ARROWS: [&str; 3] = ["Middle", "Classic", "Off"];

/// The sound modes in option order (FUN_00384390: `CM_Stereo`, `CM_Surround`, `CM_Mono`).
pub const SOUND_MODES: [&str; 3] = ["Stereo", "Surround", "Mono"];

/// The graphics settings shared by all views, set at the start and by the PC options screen.
pub fn set_graphics(s: &Settings) {
    *GRAPHICS.lock().unwrap() = (s.lod_bias, s.draw_distance, s.shadows, s.effects_quality);
}

pub fn shadows() -> bool {
    GRAPHICS.lock().unwrap().2
}

pub fn effects_quality() -> u8 {
    GRAPHICS.lock().unwrap().3
}

/// The car LOD distance scale (1 unless set).
pub fn lod_bias() -> f32 {
    GRAPHICS.lock().unwrap().0
}

/// The far-plane scale (1 unless set).
pub fn draw_distance() -> f32 {
    GRAPHICS.lock().unwrap().1
}

/// The PS2 game's frame size (FUN_004BF418 display mode 2, DAT_0070E510 / 514).
pub const PS2_FRAME: (u32, u32) = (512, 448);

impl Default for Settings {
    fn default() -> Self {
        Settings {
            width: 1280,
            height: 720,
            window_mode: WindowMode::Windowed,
            vsync: true,
            msaa: 1,
            texture_filtering: 1,
            ambient_occlusion: 0,
            road_reflections: 0,
            bloom: 0,
            sharpening: 0.0,
            dlss: DlssMode::Off,
            render_scale: 1.0,
            fxaa: false,
            ps2_look: false,
            lod_bias: 1.0,
            draw_distance: 1.0,
            shadows: true,
            effects_quality: 2,
            backend: "auto".into(),
            volume_master: 1.0,
            volume_music: 1.0,
            volume_effects: 1.0,
            mute: false,
            manual_transmission: false,
            pad_scheme: "a".into(),
            pad_bindings: None,
            pad2_bindings: None,
            cheat_hotkeys: Vec::new(),
            mouse_steering: false,
            vibration: true,
            airbag_pattern: 0,
            steering_sensitivity: 0,
            key_bindings: Default::default(),
            hud_aspect: "4:3".into(),
            language: "en".into(),
            music_channel: "All_Cities".into(),
            rear_mirror: 2,
            hud_arrow: "Classic".into(),
            minimap_rotation: true,
            default_camera: 2,
            cinematic_camera: true,
            camera_shake: true,
            hill_camera: true,
            movie_subtitles: None,
            icon_transparency: false,
            game_volumes: GAME_VOLUMES,
            sound_mode: "Stereo".into(),
            mods: Vec::new(),
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("MC3_SETTINGS") {
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
        let dir = if cfg!(target_arch = "wasm32") {
            // The page's own files (PC-09).
            PathBuf::from("user")
        } else if cfg!(windows) {
            PathBuf::from(std::env::var_os("APPDATA")?).join("MC3DE")
        } else if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
            PathBuf::from(x).join("mc3de")
        } else {
            PathBuf::from(std::env::var_os("HOME")?).join(".config").join("mc3de")
        };
        Some(dir.join("settings.json"))
    }

    /// Loads the settings file, creating it with the defaults when it does not exist. A broken file is reported and
    /// the defaults are used (the file is left as it is).
    pub fn load() -> Settings {
        let Some(path) = Self::path() else { return Settings::default() };
        match mc3_assets::overlay::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(s) => {
                    log::info!("settings: {}", path.display());
                    s.clamped()
                }
                Err(e) => {
                    log::warn!("settings {}: {e}; using defaults", path.display());
                    Settings::default()
                }
            },
            Err(_) => {
                let s = Settings::default();
                if let Some(dir) = path.parent() {
                    let _ = mc3_assets::fs::create_dir_all(dir);
                }
                match serde_json::to_string_pretty(&s).map(|t| mc3_assets::fs::write(&path, t)) {
                    Ok(Ok(())) => log::info!("settings: wrote defaults to {}", path.display()),
                    _ => log::warn!("settings: could not write {}", path.display()),
                }
                s
            }
        }
    }

    pub fn clamped(mut self) -> Settings {
        self.width = self.width.clamp(320, 16384);
        self.height = self.height.clamp(240, 16384);
        self.render_scale = if self.render_scale.is_finite() { self.render_scale.clamp(0.25, 2.0) } else { 1.0 };
        self.effects_quality = self.effects_quality.min(2);
        self.texture_filtering = self.texture_filtering.clamp(1, mc3_render::MAX_ANISOTROPY);
        for v in [&mut self.ambient_occlusion, &mut self.road_reflections, &mut self.bloom] {
            *v = (*v).min(2);
        }
        self.sharpening = if self.sharpening.is_finite() { self.sharpening.clamp(0.0, 1.0) } else { 0.0 };
        self.lod_bias = if self.lod_bias.is_finite() { self.lod_bias.clamp(0.25, 8.0) } else { 1.0 };
        self.draw_distance = if self.draw_distance.is_finite() { self.draw_distance.clamp(0.25, 8.0) } else { 1.0 };
        for v in [&mut self.volume_master, &mut self.volume_music, &mut self.volume_effects] {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        }
        for (v, d) in self.game_volumes.iter_mut().zip(GAME_VOLUMES) {
            *v = if v.is_finite() { round_tenth(*v) } else { d };
        }
        self.sound_mode = SOUND_MODES[self.sound_mode_index()].into();
        self
    }

    /// The movie subtitles option: the setting, else FUN_004BC790's PAL default (on unless the language is English).
    pub fn subtitles(&self) -> bool {
        self.movie_subtitles.unwrap_or_else(|| self.lang() != "en")
    }

    /// The 3D arrow option's value (`CM_Arrow_Middle` 0, `CM_Arrow_Classic` 1, `CM_Arrow_Off` 2; case ignored,
    /// anything else 1).
    pub fn hud_arrow_index(&self) -> usize {
        HUD_ARROWS.iter().position(|m| m.eq_ignore_ascii_case(&self.hud_arrow)).unwrap_or(1)
    }

    /// The sound mode's index in [`SOUND_MODES`] (case ignored); anything else is 0, Stereo.
    pub fn sound_mode_index(&self) -> usize {
        SOUND_MODES.iter().position(|m| m.eq_ignore_ascii_case(&self.sound_mode)).unwrap_or(0)
    }

    /// Writes the settings file (the options screens' changes).
    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = mc3_assets::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self).map(|t| mc3_assets::fs::write(&path, t)) {
            Ok(Ok(())) => log::info!("settings: saved {}", path.display()),
            _ => log::warn!("settings: could not write {}", path.display()),
        }
    }

    /// The language code, checked against the PAL game's five text languages (slots 0..4 of 0x616070; `pt` reads
    /// the Japanese block and Japanese has no font on the PAL disc, L-02); anything else is English.
    pub fn lang(&self) -> &'static str {
        match self.language.to_ascii_lowercase().as_str() {
            "es" => "es",
            "fr" => "fr",
            "de" => "de",
            "it" => "it",
            "en" => "en",
            other => {
                log::warn!("settings: language {other:?} is not one of en, es, fr, de, it; using en");
                "en"
            }
        }
    }

    /// The music channel's index in the DAT_006144D8 table (case ignored); anything else is 5, `All_Cities`.
    pub fn music_channel_index(&self) -> usize {
        let name = self.music_channel.to_ascii_lowercase();
        crate::sound::MUSIC_CHANNELS.iter().position(|(n, _)| n.to_ascii_lowercase() == name).unwrap_or_else(|| {
            log::warn!("settings: music_channel {:?} is not one of Rap, Pop, Techno, Drum, Dance, All_Cities; using All_Cities", self.music_channel);
            5
        })
    }

    /// The MSAA sample count to use: 4 for any value above 1, else 1.
    pub fn msaa_samples(&self) -> u32 {
        if self.ps2_look || self.dlss_mode().is_some() { 1 } else { supported_samples(self.msaa) }
    }

    /// DLSS's mode, where it runs: on this GPU, without the PS2 look.
    pub fn dlss_mode(&self) -> Option<mc3_dlss::Mode> {
        self.dlss.mode().filter(|_| dlss_available() && !self.ps2_look)
    }

    /// The renderer's picture options (none in the PS2 look).
    pub fn enhance(&self) -> mc3_render::enhance::Enhance {
        if self.ps2_look {
            return Default::default();
        }
        mc3_render::enhance::Enhance { ambient_occlusion: self.ambient_occlusion, reflections: self.road_reflections, bloom: self.bloom, sharpening: self.sharpening }
    }

    /// The fixed scene size in PS2-look mode: the game's frame, display mode 2 of FUN_004BF418 (512 x 448, set by
    /// Game_Main through FUN_004B6AB0 / FUN_004BF408; hud.md).
    pub fn fixed_scene_size(&self) -> Option<(u32, u32)> {
        self.ps2_look.then_some(PS2_FRAME)
    }

    /// FXAA unless the PS2 look is on.
    pub fn post_fxaa(&self) -> bool {
        self.fxaa && !self.ps2_look
    }

    pub fn backends(&self) -> wgpu::Backends {
        match self.backend.as_str() {
            "vulkan" => wgpu::Backends::VULKAN,
            "dx12" => wgpu::Backends::DX12,
            "metal" => wgpu::Backends::METAL,
            "gl" => wgpu::Backends::GL,
            _ => wgpu::Backends::PRIMARY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_files_keep_defaults_and_values_are_clamped() {
        let s: Settings = serde_json::from_str(r#"{ "width": 1920, "window_mode": "borderless", "volume_music": 3.0 }"#).unwrap();
        let s = s.clamped();
        assert_eq!((s.width, s.height, s.window_mode), (1920, 720, WindowMode::Borderless));
        assert_eq!(s.volume_music, 1.0);
        assert!(s.vsync);
    }

    #[test]
    fn ps2_look_fixes_the_scene_to_the_game_frame() {
        let s: Settings = serde_json::from_str(r#"{ "ps2_look": true, "msaa": 4, "fxaa": true }"#).unwrap();
        assert_eq!((s.fixed_scene_size(), s.msaa_samples(), s.post_fxaa()), (Some((512, 448)), 1, false));
        let d = Settings::default();
        assert_eq!((d.fixed_scene_size(), d.msaa_samples()), (None, 1));
    }

    #[test]
    fn shadow_and_effect_options_round_trip() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.shadows);
        assert_eq!(old.effects_quality, 2);
        for level in [0, 1, 2, 9] {
            let s = Settings { shadows: false, effects_quality: level, ..Settings::default() };
            let mut loaded: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            loaded = loaded.clamped();
            assert!(!loaded.shadows);
            assert_eq!(loaded.effects_quality, level.min(2));
        }
    }

    #[test]
    fn graphics_scales_default_to_the_ps2_and_clamp() {
        let d = Settings::default();
        assert_eq!((d.lod_bias, d.draw_distance), (1.0, 1.0));
        let s: Settings = serde_json::from_str(r#"{ "lod_bias": 100.0, "draw_distance": 0.0 }"#).unwrap();
        let s = s.clamped();
        assert_eq!((s.lod_bias, s.draw_distance), (8.0, 0.25));
    }

    #[test]
    fn key_bindings_parse() {
        let s: Settings = serde_json::from_str(r#"{ "key_bindings": { "GAS": ["KeyW", "ArrowUp"] } }"#).unwrap();
        assert_eq!(s.key_bindings["GAS"], vec!["KeyW".to_string(), "ArrowUp".to_string()]);
    }
}

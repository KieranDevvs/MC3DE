//! The front-end screens (U-03, docs/formats/frontend.md "Main menu"): MenuModeSelect (front-end screen 0x14,
//! constructor FUN_00353B90 on MenuSimple, vtable 0x629B88) lists its items in `PauseMenuList` (the list class the
//! pause menu uses, `pause::PauseMenu`) laid out by `tune/ui/<lang>/menumodeselect.ui`, over the background movie
//! `bg_main.swf` with `MenuOptionScreen` = 3.

use crate::pause::{Action, Item};

/// MenuModeSelect's activation (FUN_00353C50) sets the front-end movie's `MenuOptionScreen` to 3 (and its update
/// FUN_00353DE0 puts it back to 3 whenever it differs).
pub const MAIN_MENU_OPTION_SCREEN: i32 = 3;

/// What FUN_00353FC0 tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct MainMenuContext {
    /// (DAT_006144F0 +0x293E0 or the PAL byte DAT_0061C4A4, 0 in the data) and DAT_00614430 +4: the network entry.
    /// App +4 is whether `dev9.irx` (the network adapter's driver) loaded (App_Init, FUN_001F7350), so a PC, with
    /// no PS2 network adapter, never shows it (M-03).
    pub network: bool,
    /// The garage's car count DAT_006E08FC.
    pub garage_cars: usize,
}

/// FUN_00353FC0, MenuModeSelect's item builder: `CM_Career`, `CM_Tokyo`, `CM_Arcade`, `CM_Networking` (with the
/// network), `GE_EXIT_TO_RE` (FUN_0033B480(9)), `SD_Garage` (FUN_0033B480(0x0C), with cars in the garage),
/// `CM_Options` (FUN_00339D58(7)) and `CM_QuitGame` (FUN_0033B480(0x26)); the selection starts on the first
/// (FUN_00587FF8(list, 0, −1)). The heading call FUN_00339020(`Frontend`) is the empty stub.
pub fn main_menu_items(c: &MainMenuContext) -> Vec<Item> {
    let mut v = Vec::new();
    let mut push = |label: &'static str, action| v.push(Item { label: label.into(), action, value: false });
    push("CM_Career", Action::Career);
    push("CM_Tokyo", Action::Tokyo);
    push("CM_Arcade", Action::Arcade);
    if c.network {
        push("CM_Networking", Action::Network);
    }
    push("GE_EXIT_TO_RE", Action::RaceEditor);
    if c.garage_cars != 0 {
        push("SD_Garage", Action::Garage);
    }
    push("CM_Options", Action::Options);
    push("CM_QuitGame", Action::QuitGame);
    v
}

/// The question MenuConfirm (front-end screen 6, FUN_0034AA68; set up by FUN_0033B580 from the stored choice
/// +0xFC) shows for a front-end action (pause state 7): the race-editor and garage exits take the plain texts
/// there, the `_Warn` ones being for a race before its state 6.
pub fn confirm_prompt(action: Action) -> Option<&'static str> {
    match action {
        Action::QuitGame => Some("PM_AreYouSureQuitGame"),
        // FUN_0037E3C8 → FUN_0033B480(box, 2): a classic save asks `PM_OverwriteClassic` (1) instead.
        Action::OverwriteSave(_) => Some("PM_Overwrite"),
        Action::RaceEditor => Some("PM_AreYouSureExitToEditor"),
        Action::Garage => Some("PM_AreYouSureExitToGarage"),
        Action::TuneVehicle => Some("PM_NoReplayUntilRestart"),
        _ => None,
    }
}

/// MenuConfirm's question for Go to Menus (FUN_0033B580, choice 0x16) offline: `PM_AreYouSureExitToMenus_Warn`
/// while the race is not over (race state DAT_00619DB8 +4 < 6) and the session's race type (DAT_00619B10 +0x18) is
/// neither 1 `find_hook` nor 3 `follow`, else `PM_AreYouSureExitToMenus`.
pub fn menus_prompt(race_type: usize, race_state: i32) -> &'static str {
    if race_state < 6 && race_type != 1 && race_type != 3 {
        "PM_AreYouSureExitToMenus_Warn"
    } else {
        "PM_AreYouSureExitToMenus"
    }
}

/// MenuConfirm's question for Restart Tournament (FUN_0033B580's default case, choice 7) over the pause (pause manager
/// state 2): `PM_AreYouSure_Warn` while the race is not over (race state < 6), else `PM_AreYouSure`.
pub fn are_you_sure_prompt(race_state: i32) -> &'static str {
    if race_state < 6 { "PM_AreYouSure_Warn" } else { "PM_AreYouSure" }
}

/// MenuConfirm's question for Look For Other Races (FUN_0033B580, choice 0x14): `StartCruise_Warn` while the race
/// is not over (race state < 6), else `StartCruise`.
pub fn cruise_prompt(race_state: i32) -> &'static str {
    if race_state < 6 { "StartCruise_Warn" } else { "StartCruise" }
}

/// MenuConfirm's question for Go to Garage over the pause (FUN_0033B580, choice 0x0C, pause manager state 2):
/// `PM_AreYouSureExitToGarage_Warn` while the race is not over (race state < 6), else `PM_AreYouSureExitToGarage`.
pub fn garage_prompt(race_state: i32) -> &'static str {
    if race_state < 6 { "PM_AreYouSureExitToGarage_Warn" } else { "PM_AreYouSureExitToGarage" }
}

/// The front end's message box (`Reset_Confirmation`, FUN_00364F50, front end +0x10C) as MenuConfirm (screen 6)
/// opens it: the question in its description (`Reset_Confirmation-Description`, a text widget in `smallspace`,
/// FUN_00365070) and a list (`Reset_Confirmation-ListMenu`) of `Yes` (4) and `No` (8), `No` selected
/// (FUN_0033B580 → FUN_00365E68(box, question, 0x0C, 8) → FUN_00365EC8). In the front end the list sits under the
/// description (FUN_003657D0: x its own, y the description's y + text height) and feeds the movie as a message-box
/// list. Cross or start answers with the selected item (FUN_00365AC0); triangle answers with the first no / cancel
/// item (FUN_003663C0). The description's text colour is its `BlendColor` (FUN_00424650); its scale is GU-88.
///
/// In a race the front end is built again on the `tune/ui/ingame` folder (FUN_00344B98 from 0x1AA058), and no
/// background switch runs there, so the box keeps the ingame tune with no FeView record: the list stays at its
/// own position (FUN_003657D0 moves it only in app state 7) and the box feeds `pause.swf` itself
/// ([`ConfirmLook::race_globals`]).
pub struct ConfirmLook {
    pub desc: HelpBox,
    /// The description's `BBoxHeight` (widget +0xC4).
    pub desc_height: f32,
    pub color: [f32; 4],
    pub shadow: Option<([f32; 2], [f32; 4])>,
    pub list: crate::pause::Style,
}

impl ConfirmLook {
    /// MenuConfirm's in-race feed to `pause.swf` (FUN_003657D0 outside app state 7): `offSetX` = the description's
    /// x − 20, `offSetY` = its y, `highlightOffsetY` 87, `targetMenuHeight` = its height (+0xC4) and
    /// `targetMenuWidth` 640. The list's own feed (FUN_0033F6D8) sends only `menuLineHeight` while screen 6 is up.
    pub fn race_globals(&self) -> [(&'static str, crate::flash::Value); 5] {
        use crate::flash::Value;
        [
            ("offSetX", Value::Int(self.desc.x as i32 - 20)),
            ("offSetY", Value::Int(self.desc.y as i32)),
            ("highlightOffsetY", Value::Float(87.0)),
            ("targetMenuHeight", Value::Int(self.desc_height as i32)),
            ("targetMenuWidth", Value::Int(640)),
        ]
    }

    pub fn from_ui(ui: &mc3_assets::tune::Tune) -> ConfirmLook {
        let d = "Reset_Confirmation-Description";
        let l = |k: &str| format!("Reset_Confirmation-ListMenu.{k}");
        let v4 = |k: &str, def: [f32; 4]| crate::pause::vec4(ui, k, def);
        let shadow = (ui.f32(&format!("{d}.EnableShadow"), 0.0) != 0.0).then(|| {
            ([ui.f32(&format!("{d}.ShadowOffsetX"), 3.0), ui.f32(&format!("{d}.ShadowOffsetY"), 3.0)], v4(&format!("{d}.ShadowColor"), [0.0, 0.0, 0.0, 0.5]))
        });
        ConfirmLook {
            desc: HelpBox::from_keys(ui, d, (0.0, 0.0, 0.0)),
            desc_height: ui.f32(&format!("{d}.BBoxHeight"), 0.0),
            color: v4(&format!("{d}.BlendColor"), [1.0; 4]),
            shadow,
            list: crate::pause::Style {
                x: ui.f32(&l("PosX"), 0.0),
                y: ui.f32(&l("PosY"), 0.0),
                zoom: ui.f32(&l("TextZoom"), 1.0),
                row: ui.f32(&l("RowHeight"), 22.0),
                // The text column's OffsetY (FUN_0033FCD8), which a FeView record's VerticalOffset replaces.
                vert_offset: ui.f32(&l("Column_0.OffsetY"), 0.0),
                highlight_y: 0.0,
                bbox: ui.f32(&l("BoundingBoxHeight"), 0.0),
                width: ui.f32(&l("Column_0.Width"), 0.0),
                align: ui.f32(&l("Column_0.AlignmentH"), 1.0) as i32,
                reg: v4("RegColor", [0.8, 0.5, 0.12, 1.0]),
                cursor: v4("CursorColor", [0.8, 0.8, 0.8, 1.0]),
                pulse_speed: ui.f32(&l("CursorPulseSpeed"), 0.0),
                pulse_min: ui.f32(&l("CursorMinPulseValue"), 0.0),
                move_len: ui.f32(&l("UpDownAnimLengthMin"), 0.0),
                arrows: crate::pause::arrow_offsets(ui, &l("")),
            },
        }
    }
}

/// FeView's message box records (FUN_003211D0: FeView +0x820.., FUN_003665E0 `Msg Box <name>`, tuned by
/// FUN_00366630 as `MsgBox<name>.PosY` / `TextZoom` / `RowHeight` / `VerticalOffset` / `HighlightYOffset`), indexed by
/// the front-end background (FeView +0x3C).
pub const MSG_BOX_RECORDS: [&str; 8] =
    ["MsgBoxMainMenu", "MsgBoxArcade", "MsgBoxCareer", "MsgBoxOptions", "MsgBoxNetworking", "MsgBoxSaveGameSelect", "MsgBoxTitleScreen", "MsgBoxLanguageSelect"];

/// The record a background switch applies (FUN_00322350 / FUN_00322308: background 6, the title's
/// `bg_savegame.swf`, stores 5).
pub fn msg_box_record(background: usize) -> usize {
    if background == 6 { 5 } else { background }
}

impl ConfirmLook {
    /// A background switch's FUN_00323908 → FUN_00366248 on the front end's box (+0x10C, built in the front end's
    /// constructor FUN_00341DA8, so after the box's own init and tune): PosY → the description's y (vt+0x94),
    /// TextZoom → the description's scale (FUN_004249E8) and the list's zoom (FUN_0033FD30), RowHeight → list +0x60,
    /// VerticalOffset → the text columns' OffsetY (FUN_0033FCD8), HighlightYOffset → +0x42E. Missing keys take
    /// FUN_003665E0's defaults (0, 1.0, 30, 0, 0).
    pub fn apply_record(&mut self, feview: &mc3_assets::tune::Tune, background: usize) {
        let name = MSG_BOX_RECORDS[msg_box_record(background)];
        let k = |key: &str| format!("{name}.{key}");
        let zoom = feview.f32(&k("TextZoom"), 1.0);
        self.desc.y = feview.f32(&k("PosY"), 0.0);
        self.desc.scale = [zoom, zoom];
        self.list.zoom = zoom;
        self.list.row = feview.f32(&k("RowHeight"), 30.0);
        self.list.vert_offset = feview.f32(&k("VerticalOffset"), 0.0);
        self.list.highlight_y = feview.f32(&k("HighlightYOffset"), 0.0);
    }
}

/// MenuGeneral (FUN_003503F0 on MenuSimple, vtable 0x629528, front end +0x20) is screen 7, the main menu's
/// `CM_Options`: `menugeneral.ui`, `bg_options.swf`, `MenuOptionScreen` 1, `Showcredits` 0, heading `CM_Options`
/// (activation FUN_003504B0, update FUN_00350640).
pub const OPTIONS_OPTION_SCREEN: i32 = 1;

/// FUN_003506F8's items in the front end (pause state 7; each a link to a screen through FUN_00339D58):
/// `CM_Controller_Config` 0x0C, `CM_GameOptions` 0x41, `CM_Hud_Options` 8, `CM_AudioOptions` 9,
/// `CM_Camera_Options` 0x3C, `CM_Cheat_Codes` 0x32, `CM_LanguageSelect` 0x3B with the PAL byte DAT_0061C4A4, and
/// `CM_Credits` 0x42. (In a race the items are [`race_options_items`].)
pub fn options_items(pal: bool) -> Vec<Item> {
    let mut v = Vec::new();
    let mut push = |label: &'static str, screen| v.push(Item { label: label.into(), action: Action::Screen(screen), value: false });
    push("CM_Controller_Config", 0x0C);
    // A port addition beside the pad's (U-11).
    push(KEY_CONFIG_LABEL, KEY_CONFIG_SCREEN);
    push("CM_GameOptions", 0x41);
    push("CM_Hud_Options", 8);
    push("CM_AudioOptions", 9);
    push("CM_Camera_Options", 0x3C);
    push("CM_Cheat_Codes", 0x32);
    if pal {
        push("CM_LanguageSelect", 0x3B);
    }
    push("CM_Credits", 0x42);
    // A port addition after the game's lines (U-09 / PC-03): the PC options screen (`PC_OPTIONS_SCREEN`).
    push("PC Options", PC_OPTIONS_SCREEN);
    v
}

/// The keyboard screen's number (a port addition; unused by the game).
pub const KEY_CONFIG_SCREEN: u8 = 0xF1;
/// Its line in the options lists and its heading, beside the game's `Controller Mappings`.
pub const KEY_CONFIG_LABEL: &str = "Keyboard Mappings";
/// Its heading in the front end, where the longer one takes two lines (the game heads the pad's `Controller`).
pub const KEY_CONFIG_HEADING: &str = "Keyboard";

/// The keyboard screen (a port addition, U-09 / U-11): `Load: PC Default` (the game's `pc_controls_keyboard_only.map`
/// with the port's own keys, without the settings' `key_bindings`), then `controlmap::KEY_ROWS` with their keys as
/// pictures, laid out as the controller screen's two columns. Cross on an action takes the next key; `waiting` is the
/// row that does.
pub fn key_config_items(map: &crate::controlmap::KeyboardMap, waiting: Option<usize>) -> Vec<Item> {
    let mut v = vec![Item { label: "Load: PC Default".into(), value: false, action: Action::KeyReset }];
    for (i, r) in crate::controlmap::KEY_ROWS.iter().enumerate() {
        let heading = match r.action {
            "GAS" => Some("Driving"),
            "PAUSE" => Some("Menus"),
            _ => None,
        };
        v.extend(heading.map(|h| Item { label: h.into(), value: false, action: Action::Header }));
        let keys = map.keys(r.action);
        let shown = if waiting == Some(i) {
            "Press a Key".to_string()
        } else if keys.is_empty() {
            crate::keycaps::UNBOUND.to_string()
        } else {
            keys.iter().map(|&k| crate::keycaps::char_of(k).to_string()).collect::<Vec<_>>().join(" ")
        };
        v.push(Item { label: format!("{}{}{shown}", r.label, crate::pause::TAB).into(), value: false, action: Action::KeyAction(i as u8) });
    }
    v
}

/// The PC options screen's window sizes.
pub const RESOLUTIONS: [(u32, u32); 6] = [(1280, 720), (1600, 900), (1920, 1080), (2560, 1440), (3200, 1800), (3840, 2160)];

/// The PC options screen's number (none of the game's screens use 0xF0).
pub const PC_OPTIONS_SCREEN: u8 = 0xF0;

/// The PC options screen (a port addition, U-09 / PC-03 / E-07): the `settings.json` options the game has no screen
/// for, one value line each (left / right step it, `pc_option_step`), in English (the game's tables have no such
/// strings). A step takes effect at once (`App::apply_pc_option`); back saves them.
pub fn pc_options_items(s: &crate::settings::Settings) -> Vec<Item> {
    let on = |b: bool| if b { "On" } else { "Off" };
    let times = |n: u32| if n > 1 { format!("{n}x") } else { "Off".into() };
    let level = |n: u8| ["Off", "Low", "High"][usize::from(n.min(2))];
    let lines = [
        format!("Resolution: {} x {}", s.width, s.height),
        format!("Window: {}", if s.window_mode == crate::settings::WindowMode::Borderless { "Borderless" } else { "Windowed" }),
        format!("V-Sync: {}", on(s.vsync)),
        format!("MSAA: {}", times(crate::settings::supported_samples(s.msaa))),
        format!("FXAA: {}", on(s.fxaa)),
        // The game's font has no `%`.
        format!("Render Scale: {:.2}x", s.render_scale),
        format!("DLSS: {}", if crate::settings::dlss_available() { s.dlss.name() } else { "Off" }),
        format!("Texture Filtering: {}", times(u32::from(s.texture_filtering))),
        format!("Ambient Occlusion: {}", level(s.ambient_occlusion)),
        format!("Road Reflections: {}", level(s.road_reflections)),
        format!("Bloom: {}", level(s.bloom)),
        format!("Sharpening: {}", if s.sharpening > 0.0 { format!("{:.2}", s.sharpening) } else { "Off".into() }),
        format!("PS2 Look: {}", on(s.ps2_look)),
        format!("Draw Distance: {:.2}x", s.draw_distance),
        format!("Car Detail Distance: {:.2}x", s.lod_bias),
        format!("HUD Aspect: {}", if s.hud_aspect == "stretch" { "Stretch" } else { "4:3" }),
        format!("Mouse Steering: {}", on(s.mouse_steering)),
        format!("Manual Gearbox: {}", on(s.manual_transmission)),
    ];
    lines.into_iter().enumerate().map(|(i, l)| Item { label: l.into(), action: Action::PcOption(i as u8), value: true }).collect()
}

/// One PC options line stepped by `dir` (−1 / 1): the toggles flip, the scales move by 0.25 within the ranges
/// `Settings::validate` keeps (render scale 0.25..2, the distances 0.25..8).
pub fn pc_option_step(s: &mut crate::settings::Settings, line: u8, dir: i32) {
    use crate::settings::WindowMode;
    let scale = |v: f32, hi: f32| (v + 0.25 * dir as f32).clamp(0.25, hi);
    let level = |v: u8| (i32::from(v) + dir).clamp(0, 2) as u8;
    match line {
        // The window size steps through common 16:9 sizes (a size not in the list goes to the nearest above).
        0 => {
            let at = RESOLUTIONS.iter().position(|&(w, _)| w >= s.width).unwrap_or(RESOLUTIONS.len() - 1);
            let at = if RESOLUTIONS[at].0 != s.width && dir < 0 { at } else { (at as i32 + dir).clamp(0, RESOLUTIONS.len() as i32 - 1) as usize };
            (s.width, s.height) = RESOLUTIONS[at];
        }
        1 => s.window_mode = if s.window_mode == WindowMode::Borderless { WindowMode::Windowed } else { WindowMode::Borderless },
        2 => s.vsync = !s.vsync,
        // The counts this GPU has.
        3 => {
            let has: Vec<u32> = [1, 2, 4, 8].into_iter().filter(|&n| crate::settings::supported_samples(n) == n).collect();
            let at = has.iter().rposition(|&n| n <= s.msaa).unwrap_or(0) as i32;
            s.msaa = has[(at + dir).clamp(0, has.len() as i32 - 1) as usize];
        }
        4 => s.fxaa = !s.fxaa,
        5 => s.render_scale = scale(s.render_scale, 2.0),
        6 if crate::settings::dlss_available() => {
            use crate::settings::DlssMode;
            s.dlss = DlssMode::ALL[(s.dlss as i32 + dir).clamp(0, DlssMode::ALL.len() as i32 - 1) as usize];
        }
        7 => s.texture_filtering = if dir > 0 { (s.texture_filtering.max(1) * 2).min(mc3_render::MAX_ANISOTROPY) } else { (s.texture_filtering / 2).max(1) },
        8 => s.ambient_occlusion = level(s.ambient_occlusion),
        9 => s.road_reflections = level(s.road_reflections),
        10 => s.bloom = level(s.bloom),
        11 => s.sharpening = (s.sharpening + 0.25 * dir as f32).clamp(0.0, 1.0),
        12 => s.ps2_look = !s.ps2_look,
        13 => s.draw_distance = scale(s.draw_distance, 8.0),
        14 => s.lod_bias = scale(s.lod_bias, 8.0),
        15 => s.hud_aspect = if s.hud_aspect == "stretch" { "4:3".into() } else { "stretch".into() },
        16 => s.mouse_steering = !s.mouse_steering,
        17 => s.manual_transmission = !s.manual_transmission,
        _ => {}
    }
}

/// MenuIGTune (screen 0x3A, constructor FUN_00352AE0, vtable 0x629968 on MenuSimple), the in-race tuner: three
/// slider lines over the player's car config (DAT_00619B10 +0x120) bytes +0xD3 (rear grip), +0xD4 (front grip) and
/// +0xD5 (the aero damping multiplier). The screen keeps dampening (+0x120, 0..100), grip (+0x124, 90..100) and
/// the front / rear ratio (+0x128, 10..90).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IgTune {
    pub damp: i32,
    pub grip: i32,
    pub ratio: i32,
    /// The config bytes (+0xD3, +0xD4, +0xD5) as last written.
    cfg: [i8; 3],
}

/// MenuIGTune's lines (FUN_003532D8): `CM_Dampening` (FUN_00352FE0), `CM_Grip` (FUN_00353078) and `CM_GripRatio`
/// (FUN_003530B8) as value lines, then `Reset_IGTune` (FUN_00353188), `Test_IGTune` (FUN_00352D58) and
/// `Exit_IGTune` (FUN_00353218).
pub fn ig_tune_items() -> Vec<Item> {
    ["CM_Dampening", "CM_Grip", "CM_GripRatio", "Reset_IGTune", "Test_IGTune", "Exit_IGTune"]
        .iter()
        .enumerate()
        .map(|(i, l)| Item { label: (*l).into(), action: Action::IgTune(i as u8), value: i < 3 })
        .collect()
}

impl IgTune {
    /// The activation FUN_00352B90: dampening 100 − +0xD5; with d = +0xD4 − +0xD3 (a byte), grip is the larger
    /// side and the ratio 50 − d.
    pub fn from_cfg(cfg: [i8; 3]) -> IgTune {
        let d = cfg[1].wrapping_sub(cfg[0]) as i32;
        let grip = if d < 0 { cfg[0] } else { cfg[1] } as i32;
        IgTune { damp: 100 - cfg[2] as i32, grip, ratio: 50 - d, cfg }
    }

    /// `Reset_IGTune` (FUN_00353188): grip 100, ratio 50, dampening 0; the config 100, 100, 100.
    pub fn reset() -> IgTune {
        IgTune { damp: 0, grip: 100, ratio: 50, cfg: [100; 3] }
    }

    pub fn cfg(&self) -> [i8; 3] {
        self.cfg
    }

    /// A value line's left / right (`dir` −1 / 1): dampening ±10 in 0..100 writes +0xD5 = 100 − it
    /// (FUN_00352FE0); grip ±1 in 90..100 (FUN_00353078) then the ratio step with 0; the ratio ±5 in 10..90
    /// (FUN_003530B8) splits the grip: e = 50 − ratio, 0 both sides the grip, e < 0 the rear the grip and the front
    /// grip + e, e > 0 the front the grip and the rear grip − e. Gives the new config.
    pub fn step(&mut self, line: usize, dir: i32) -> [i8; 3] {
        match line {
            0 => {
                self.damp = (self.damp + dir * 10).clamp(0, 100);
                self.cfg[2] = (100 - self.damp) as i8;
            }
            1 => {
                self.grip = (self.grip + dir).clamp(90, 100);
                return self.step(2, 0);
            }
            _ => {
                self.ratio = (self.ratio + dir * 5).clamp(10, 90);
                let (g, e) = (self.grip as i8, (50 - self.ratio) as i8);
                (self.cfg[0], self.cfg[1]) = match e {
                    0 => (g, g),
                    e if e < 0 => (g, g.wrapping_add(e)),
                    e => (g.wrapping_sub(e), g),
                };
            }
        }
        self.cfg
    }

    /// The sliders' positions (FUN_00352D90, −100..100): dampening · 2 − 100, (grip − 90) · 20 − 100 and
    /// (int)((ratio − 10) · 2.5) − 100.
    pub fn slider_vals(&self) -> [i32; 3] {
        [self.damp * 2 - 100, (self.grip - 90) * 20 - 100, ((self.ratio - 10) as f32 * 2.5) as i32 - 100]
    }

    /// The movie's slider globals each update (FUN_00352D90) with the selected line: `sliderOns[i]` 1 except the
    /// selected slider's 0 (it shows `sliderVal` instead), `sliderVals[i]` the positions, `sliderOn` 1 while the
    /// selection is below line 4.
    pub fn globals(&self, selected: usize) -> (i32, [i32; 3], [i32; 3], Option<i32>) {
        let vals = self.slider_vals();
        let ons = std::array::from_fn(|i| (i != selected) as i32);
        ((selected < 4) as i32, ons, vals, vals.get(selected).copied())
    }
}

/// FUN_003506F8's items in a race (app state ≠ 7), under the heading `OptionsScreen` (FUN_003504B0 → FUN_00346FD8):
/// - `CM_TuningOptions` while racing: the app state is not 3, the race state is 4, the session's +0x4C is 1 (app
///   state 6 sets it on every reload), DAT_006F2CF0 is 0 and the race is not over (front end +0xE9);
/// - `CM_Controller_Config` 0x0C unless the player's car has its hydraulics on (car +0x18C +0x10);
/// - `CM_GameOptions` 0x41, `CM_Hud_Options` 8, `CM_AudioOptions` 9, `CM_Camera_Options` 0x3C.
pub fn race_options_items(tuning: bool, controller: bool) -> Vec<Item> {
    let mut v = Vec::new();
    if tuning {
        v.push(Item { label: "CM_TuningOptions".into(), action: Action::TuneVehicle, value: false });
    }
    let mut push = |label: &'static str, screen| v.push(Item { label: label.into(), action: Action::Screen(screen), value: false });
    if controller {
        push("CM_Controller_Config", 0x0C);
    }
    // A port addition (U-11). The keyboard has its own keys for the hydraulics, so it stays while they are on.
    push(KEY_CONFIG_LABEL, KEY_CONFIG_SCREEN);
    push("CM_GameOptions", 0x41);
    push("CM_Hud_Options", 8);
    push("CM_AudioOptions", 9);
    push("CM_Camera_Options", 0x3C);
    v
}

/// MenuAudio's `MenuOptionScreen` (its activation FUN_00384810 and update FUN_003848F0).
pub const AUDIO_OPTION_SCREEN: i32 = 4;

/// The shown tenth of a volume option, (int)(v·10 + 0.3) (FUN_00384390).
pub fn volume_tenths(v: f32) -> i32 {
    (v * 10.0 + 0.3) as i32
}

/// FUN_00384390's items in the front end: `CM_SFX_Volume_%d`, `CM_Music_Volume_%d`, `CM_Voice_Volume_%d`,
/// `CM_Player_Vehicle_Volume_%d` with each option's tenth, then the sound mode `CM_Stereo` / `CM_Surround` /
/// `CM_Mono`; all value lines (list kind 2). `volumes` in option order (SFX, Voice, Music, Player Vehicle). In a race
/// a leading music channel line `CM_Music_Channel_%s` (FUN_001AC698, stepped by FUN_00384338 → FUN_001AD8E8) shows
/// when the music manager has a list and the sound manager's +0x70 is clear; the front-end sound set-up FUN_002078D8
/// sets +0x70, so the front end has no such line.
pub fn audio_items(volumes: [f32; 4], sound_mode: usize) -> Vec<Item> {
    let mut v: Vec<Item> = [("SFX", 0), ("Music", 2), ("Voice", 1), ("Player_Vehicle", 3)]
        .into_iter()
        .map(|(name, cat)| Item { label: format!("CM_{name}_Volume_{}", volume_tenths(volumes[cat as usize])).into(), action: Action::Volume(cat), value: true })
        .collect();
    let mode = ["CM_Stereo", "CM_Surround", "CM_Mono"][sound_mode.min(2)];
    v.push(Item { label: mode.into(), action: Action::SoundMode, value: true });
    v
}

/// A volume line's step (FUN_00384278 and its three twins): the shown tenth (at most 10) plus `dir`, past 10 to 0 and
/// below 0 to 10, stored through FUN_004BBE10 (FUN_004BD288's rounding).
pub fn step_volume(v: f32, dir: i32) -> f32 {
    let n = volume_tenths(v).min(10) + dir;
    let n = if n > 10 { 0 } else if n < 0 { 10 } else { n };
    crate::settings::round_tenth(n as f32 * 0.1)
}

/// The sound mode line's step (FUN_003841E8): the mode (at most 2) plus `dir`, past 2 to 0 and below 0 to 2.
pub fn step_sound_mode(mode: usize, dir: i32) -> usize {
    let n = mode.min(2) as i32 + dir;
    if n > 2 { 0 } else if n < 0 { 2 } else { n as usize }
}

/// MenuLanguage's `MenuOptionScreen` (its update FUN_003537E0 also sets `ShowPrompt` 1).
pub const LANGUAGE_OPTION_SCREEN: i32 = 6;

/// MenuCheats (screen 0x32) on `bg_options`: `MenuOptionScreen` 5 (the activation FUN_0034A130).
pub const CHEATS_OPTION_SCREEN: i32 = 5;
/// MenuNickname's `MenuOptionScreen` (FUN_003572F8).
pub const NICKNAME_OPTION_SCREEN: i32 = 5;

/// Whether MenuNickname takes an accepted (trimmed) text as the nickname (FUN_00357628: its length is above 1).
pub fn nickname_accepted(text: &str) -> bool {
    text.chars().count() > 1
}

/// MenuCredits (screen 0x42) on `bg_options`: `MenuOptionScreen` 4 (the activation FUN_0034AE98).
pub const CREDITS_OPTION_SCREEN: i32 = 4;

/// MenuCheats' message box (+0x120, the constructor FUN_00349F40): the text widget at (80, 165), 360 wide (the box's
/// right edge 359), scale 1.2, alignment 0 (centred).
pub const CHEATS_MESSAGE: HelpBox = HelpBox { x: 80.0, y: 165.0, right: 359.0, align: 0, scale: [1.2, 1.2] };

/// MenuCheats' update (FUN_0034A7A0) on an accepted text: FUN_0034A4B0's verdict as the message box's text and how
/// long it shows (a match clears the text and shows `CC_OK` for 3 s; no match shows `Sorry` for 1 s).
pub fn cheat_message(matched: bool) -> (&'static str, f32) {
    if matched { ("CC_OK", 3.0) } else { ("Sorry", 1.0) }
}

/// The language codes by slot (the table 0x616070, FUN_002BDCB8), the order of MenuLanguage's lines.
pub const LANGUAGES: [&str; 5] = ["en", "es", "fr", "de", "it"];

/// MenuLanguage's items (FUN_00353940): `PLAY_IN_ENGLISH`, `PLAY_IN_SPANISH`, `PLAY_IN_FRENCH`, `PLAY_IN_GERMAN`,
/// `PLAY_IN_ITALIAN` as plain lines with ids 0..4 (FUN_005881A8), all calling FUN_00353700; outside the front end
/// (app state ≠ 7) a sixth line `BackToPauseMenu` (FUN_0033A270 on the front end).
pub fn language_items() -> Vec<Item> {
    ["PLAY_IN_ENGLISH", "PLAY_IN_SPANISH", "PLAY_IN_FRENCH", "PLAY_IN_GERMAN", "PLAY_IN_ITALIAN"]
        .into_iter()
        .zip(0..)
        .map(|(l, k)| Item { label: l.into(), action: Action::Language(k), value: false })
        .collect()
}

/// MenuCamera's `MenuOptionScreen` (its activation FUN_00348398 and update FUN_003487B8).
pub const CAMERA_OPTION_SCREEN: i32 = 4;

/// MenuCamera's items (FUN_00348890, list title `Video Options`), all value lines: in the front end (app state 7) the
/// default camera `CM_Default_Camera_POV` / `CM_Default_Camera_1`..`4` (else `no camera`); then
/// `CM_CinematicCam_On` / `_Off`, `CM_HillCam_On` / `_Off` and `CM_CamShake_On` / `_Off`. Options +0x288 holds the
/// cinematic camera and the shake together: 0 neither, 1 both, 2 cinematic only, 3 shake only.
pub fn camera_items(default: u8, cinematic: bool, hill: bool, shake: bool) -> Vec<Item> {
    let cam = ["CM_Default_Camera_POV", "CM_Default_Camera_1", "CM_Default_Camera_2", "CM_Default_Camera_3", "CM_Default_Camera_4"].get(default as usize).copied().unwrap_or("no camera");
    let lines = [
        cam,
        if cinematic { "CM_CinematicCam_On" } else { "CM_CinematicCam_Off" },
        if hill { "CM_HillCam_On" } else { "CM_HillCam_Off" },
        if shake { "CM_CamShake_On" } else { "CM_CamShake_Off" },
    ];
    lines.into_iter().zip(0..).map(|(l, k)| Item { label: l.into(), action: Action::CameraOption(k), value: true }).collect()
}

/// The default camera step (FUN_003486D0): (v + dir) mod 5, kept non-negative.
pub fn step_camera_option(v: u8, dir: i32) -> u8 {
    (v as i32 + dir).rem_euclid(5) as u8
}

/// Options +0x288 from the cinematic and shake flags (FUN_00348500 / FUN_003485E8 flip one of them), and back
/// (player +0x50 = (v − 1) < 2 unsigned, +0x51 = v is 1 or 3).
#[cfg(test)]
pub fn cam_flags_value(cinematic: bool, shake: bool) -> i32 {
    match (cinematic, shake) {
        (false, false) => 0,
        (true, true) => 1,
        (true, false) => 2,
        (false, true) => 3,
    }
}

/// MenuGameOptions' items in the front end (FUN_0034FF80): `CM_ManualSave` (only in the front end, app state 7; a
/// plain line whose callback FUN_0034FDF0 sets DAT_006144F5 and the save select's +0x128 and switches to screen
/// 0x28), then the value lines `RO_Wheel_Sensitivity` with round(g·10) (FUN_00435D68), `CM_Movie_Subtitles_On` /
/// `_Off` (options +0x2D2), `CM_Feedback_On` (the profile's +0x280 = 1) / `_Off`, and the autosave line:
/// `autosave_off` (a value line; FUN_0034FF00 starts autosaving, FUN_001AFF48(…, `startsaving`)) or `autosave_on`
/// (list kind 1, nothing to step) by the save manager DAT_006144F0 +0x293E0.
pub fn game_option_items(strings: &crate::strings::Strings, sensitivity: i32, subtitles: bool, feedback: bool, autosave: bool) -> Vec<Item> {
    let item = |label: std::borrow::Cow<'static, str>, k: u8, value: bool| Item { label, action: Action::GameOption(k), value };
    vec![
        item("CM_ManualSave".into(), 0, false),
        item(crate::strings::format_int(strings.get("RO_Wheel_Sensitivity"), sensitivity).into(), 1, true),
        item(if subtitles { "CM_Movie_Subtitles_On" } else { "CM_Movie_Subtitles_Off" }.into(), 2, true),
        item(if feedback { "CM_Feedback_On" } else { "CM_Feedback_Off" }.into(), 3, true),
        item(if autosave { "autosave_on" } else { "autosave_off" }.into(), 4, !autosave),
    ]
}

/// The steering sensitivity step (FUN_0034FD70): g + dir·0.1 clamped to [−1, 1], kept here in tenths.
pub fn step_sensitivity(n: i32, dir: i32) -> i32 {
    (n + dir).clamp(-10, 10)
}

/// MenuGameOptions' `MenuOptionScreen` (its activation FUN_0034FBA8 and update FUN_0034FCA8 pass 1).
pub const GAME_OPTION_SCREEN: i32 = 1;

/// MenuHud's `MenuOptionScreen` (its activation FUN_00352948 and update FUN_00352A28).
pub const HUD_OPTION_SCREEN: i32 = 4;

/// FUN_003524D8's items in the front end (all value lines): the 3D arrow `CM_Arrow_Middle` / `CM_Arrow_Classic` /
/// `CM_Arrow_Off` (options +0x2A0: 0 / 1 / 2), the mirror `CM_Mirror_On` / `CM_Mirror_Off` / `CM_Mirror_Auto` (+0x298:
/// 0 / 1 / 2), `CM_Mini_Map_Rotation_On` / `_Off` (+0x2B0 0 / else) and `CM_Icon_Mode_Transparency_Off` / `_On`
/// (+0x2B8 1 / else). Outside the front end (app state DAT_00619958 +4 ≠ 7) a leading `CM_Hud_On` / `CM_Hud_Off` line
/// (front end +0xEA + player, FUN_00352180) shows.
pub fn hud_items(arrow: usize, mirror: u8, rotation: bool, transparency: bool) -> Vec<Item> {
    let arrow = ["CM_Arrow_Middle", "CM_Arrow_Classic", "CM_Arrow_Off"][arrow.min(2)];
    let mirror = match mirror {
        2 => "CM_Mirror_Auto",
        1 => "CM_Mirror_Off",
        _ => "CM_Mirror_On",
    };
    let rotation = if rotation { "CM_Mini_Map_Rotation_On" } else { "CM_Mini_Map_Rotation_Off" };
    let icons = if transparency { "CM_Icon_Mode_Transparency_On" } else { "CM_Icon_Mode_Transparency_Off" };
    [arrow, mirror, rotation, icons].into_iter().zip(0..).map(|(l, k)| Item { label: l.into(), action: Action::HudOption(k), value: true }).collect()
}

/// The arrow / mirror step (FUN_003522E8 / FUN_00352228): 0 with −1 gives 2, 2 with +1 gives 0, else value + dir.
pub fn step_three(v: usize, dir: i32) -> usize {
    match (v, dir) {
        (0, -1) => 2,
        (2, 1) => 0,
        _ => (v as i32 + dir).clamp(0, 2) as usize,
    }
}

/// The message box's items (FUN_00365EC8 with 0x0C): `Yes` (4) then `No` (8); the selection starts on 8.
pub fn confirm_items() -> (Vec<Item>, usize) {
    confirm_items_mask(0x0C, 8)
}

/// FUN_00365E68(box, text, mask, default) → FUN_00365EC8: the buttons the mask asks for, in the order 4 `Yes`, 8
/// `No`, 1 `Accept`, 2 `Cancel`, the selection on `default`'s.
pub fn confirm_items_mask(mask: u8, default: u8) -> (Vec<Item>, usize) {
    let items: Vec<Item> = [(4, "Yes"), (8, "No"), (1, "Accept"), (2, "Cancel")]
        .into_iter()
        .filter(|&(v, _)| mask & v != 0)
        .map(|(v, l)| Item { label: l.into(), value: false, action: Action::Answer(v) })
        .collect();
    let selected = items.iter().position(|i| i.action == Action::Answer(default)).unwrap_or(0);
    (items, selected)
}

/// MenuCtrlConfig (screen 0x0C) on `bg_options`: `MenuOptionScreen` 2, 1 while its message box is up (FUN_003824D8).
pub const CTRL_CONFIG_OPTION_SCREEN: i32 = 2;

/// FUN_00383140: the controller screen's rows: `Presets`, the presets (the `.maps` list's `Name`s), `Controls`,
/// then each listed action (`controlmap::config_hidden`) as its name and, after a tab, its binding's name
/// (`config_binding`, empty when unbound); the second vector marks the unbound rows `config_unmapped` flags.
pub fn ctrl_config_items(b: &crate::controlmap::Bindings, presets: &[String]) -> (Vec<Item>, Vec<bool>) {
    use crate::controlmap::{config_binding, config_hidden, config_unmapped, MAP_ACTIONS};
    let mut items = vec![Item { label: "Presets".into(), value: false, action: Action::Header }];
    for (k, p) in presets.iter().enumerate() {
        items.push(Item { label: p.clone().into(), value: false, action: Action::CtrlPreset(k as u8) });
    }
    items.push(Item { label: "Controls".into(), value: false, action: Action::Header });
    let mut alt = vec![false; items.len()];
    for (i, name) in MAP_ACTIONS.iter().enumerate().filter(|&(i, _)| !config_hidden(i)) {
        let binding = config_binding(b, i);
        items.push(Item { label: format!("{name}{}{}", crate::pause::TAB, binding.unwrap_or("")).into(), value: false, action: Action::CtrlAction(i as u8) });
        alt.push(binding.is_none() && config_unmapped(b, i));
    }
    (items, alt)
}

/// FUN_0033B580's front-end setup: the answer triangle gives (FUN_003663C0: the first item whose value is 2 or 8).
pub fn confirm_cancel(items: &[Item]) -> Option<u8> {
    items.iter().find_map(|i| match i.action {
        Action::Answer(v @ (2 | 8)) => Some(v),
        _ => None,
    })
}

/// FUN_0033DBB0's step to the next race type in direction `dir`: the types run −1 (the race editor's user races)
/// ..= 22 with `bomb_tag` (15) skipped, and `cp_ordered` (7) comes twice, one lap then circuit going forward (the
/// screen's byte +0x131, `one_lap`).
pub fn step_race_type(t: i32, dir: i32, one_lap: &mut bool) -> i32 {
    if t == 7 && ((dir > 0 && *one_lap) || (dir < 0 && !*one_lap)) {
        *one_lap = dir < 0;
        return 7;
    }
    let mut n = (t + dir + 1).rem_euclid(24) - 1;
    if n == 15 {
        n = (dir + 16).rem_euclid(24) - 1;
    }
    if n == 7 {
        *one_lap = dir > 0;
    }
    n
}

/// FUN_0033D9A0: the race types the arcade and Next Race offer (DAT_00617AE0, the front-end mode, is 0 in arcade:
/// FUN_00353E60 clears it, so `frenzy` (18) and `autocross` (21) are in).
pub fn arcade_type_allowed(t: i32, front_end_mode: i32) -> bool {
    match t {
        1..=3 | 15 => false,
        18 | 21 => front_end_mode == 0,
        _ => true,
    }
}

/// FUN_0033D6F8(setup, dir, one lap) over a city's career races (`(type, laps)` in `.loc` order) from `start`: the
/// first race at or after it in steps of `dir` whose type is `want` and allowed, a `cp_ordered` (7) with one lap or
/// several as `one_lap`, and available (FUN_004D43B0). Coming back to `start` it stops there, succeeding only for a
/// cruise (`want` 0).
pub fn walk_races(races: &[(i32, i32)], start: usize, want: i32, dir: i32, one_lap: bool, available: impl Fn(usize) -> bool) -> (usize, bool) {
    let n = races.len() as i32;
    if n == 0 {
        return (0, false);
    }
    let mut u = start.min(races.len() - 1);
    loop {
        let (t, laps) = races[u];
        if t == want && arcade_type_allowed(t, 0) && !(t == 7 && (laps == 1) != one_lap) && available(u) {
            return (u, true);
        }
        u = if n == 1 { 0 } else { (u as i32 + dir).rem_euclid(n) as usize };
        if u == start {
            return (u, want == 0);
        }
    }
}

/// FUN_0033EBD0: the race type's label in the arcade list (`one_lap`: the race's laps == 1); `None` for the types it
/// has no text for.
pub fn race_type_label(t: i32, one_lap: bool) -> Option<&'static str> {
    Some(match t {
        0 | 1 => "HS_short_Cruise",
        4 => "HM_Unordered",
        7 if one_lap => "HM_Ordered",
        7 => "HM_Circuit",
        8 => "HM_Blitz_Local",
        9 => "HM_Blitz",
        10 | 15 => "CM_Battle_Mode_Capture_The_Flag",
        13 => "CM_Battle_Mode_Tag",
        16 => "HM_Lose_the_Cops",
        17 => "HM_Destroy",
        18 => "CM_Battle_Mode_Frenzy",
        19 => "HM_Last_Man_Out",
        20 => "CM_Battle_Mode_Paint",
        21 => "HM_Autocross",
        22 => "HM_Ordered_Track",
        _ => return None,
    })
}

/// The arcade race set-up (DAT_00619B18 +0 city, +0x18 race type, +0x68 the race's name, +0x4C racers) as
/// MenuArcade (screen 0x19, FUN_0033C750) edits it. Type −1 offers the race editor's user races of the city's page
/// (set-up +0x48 set, +0x47 the slot, race.md "User races"): the race type is then the record's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcadeSetup {
    pub city: usize,
    pub race_type: i32,
    /// The race's place in its city's `.loc` list.
    pub race: usize,
    /// The screen's +0x131: the `cp_ordered` entry is the one-lap one.
    pub one_lap: bool,
    pub players: i32,
    /// +0x48 / +0x47: a user race, its slot on the city's page (record city · 15 + slot; DAT_00616465).
    pub user: Option<usize>,
}

/// What the arcade set-up reads: per city (game order, `career::CITIES`) its races `(type, laps)`, whether the city
/// is unlocked (FUN_004D42A8) and whether a race is available (FUN_004D43B0).
pub trait ArcadeWorld {
    fn races(&self, city: usize) -> &[(i32, i32)];
    fn city_unlocked(&self, city: usize) -> bool;
    fn available(&self, city: usize, race: usize) -> bool;
    /// The user race in record city · 15 + slot (slot 0..15): its type (+0x15) and whether FUN_0031AB48 accepts it.
    fn user_race(&self, _city: usize, _slot: usize) -> Option<(i32, bool)> {
        None
    }
    /// FUN_0031A308: one of the city's 15 records has 2 to 32 checkpoints and this type.
    fn has_user_type(&self, _city: usize, _race_type: i32) -> bool {
        false
    }
}

/// FUN_0033D6F8's user-race walk (set-up +0x48) from `start` on the city's page: a city below 4 whose record
/// FUN_0031AB48 accepts, the record's type equal to the set-up's or the app state 7 (MC3Frontend, where the arcade
/// runs: always); else the next slot in `dir` (mod 15), picked (FUN_0031A370) and its type taken, failing when the walk
/// comes back to `start`. Returns the slot reached and whether it succeeded.
pub fn walk_user_races(w: &impl ArcadeWorld, city: usize, start: usize, dir: i32) -> (usize, bool) {
    let mut u = start;
    loop {
        let ok = city < 4 && w.user_race(city, u).is_some_and(|(_, r)| r);
        if !ok {
            u = (u as i32 + dir).rem_euclid(15) as usize;
        }
        if ok {
            return (u, true);
        }
        if u == start {
            return (u, false);
        }
    }
}

impl ArcadeSetup {
    /// FUN_0033DBB0(setup, dir): steps the race type until the city has a race of it (naming its first race and
    /// walking forward from there).
    /// From a user race the next type is 0 forward, 22 back. Type −1 (FUN_0033DBB0's −1 branch: the set-up's name
    /// cleared, FUN_0031A370(city, 0)) walks the city's user races from slot 0 ([`walk_user_races`]).
    pub fn step_type(&mut self, w: &impl ArcadeWorld, dir: i32) {
        let races = w.races(self.city);
        if races.is_empty() {
            return;
        }
        let mut t = self.race_type;
        for _ in 0..64 {
            t = if self.user.is_some() { if 0 < dir { 0 } else { 22 } } else { step_race_type(t, dir, &mut self.one_lap) };
            if t == -1 {
                let (u, ok) = walk_user_races(w, self.city, 0, 1);
                self.user = Some(u);
                self.race_type = w.user_race(self.city, u).map_or(7, |(ty, _)| ty);
                if ok {
                    return;
                }
                continue;
            }
            self.user = None;
            let (u, ok) = walk_races(races, 0, t, 1, self.one_lap, |r| w.available(self.city, r));
            if ok {
                self.race_type = t;
                self.race = u;
                return;
            }
        }
    }

    /// FUN_0033D9E8(dir): the next city in `dir` (of four) with races that is unlocked; on a change the type is
    /// stepped forward and back (re-checking it there), the city's first race named and walked forward, the type
    /// stepping in `dir` until a race is found.
    pub fn step_city(&mut self, w: &impl ArcadeWorld, dir: i32) {
        let mut c = self.city as i32;
        for _ in 0..4 {
            c = (c + dir).rem_euclid(4);
            if !w.races(c as usize).is_empty() && w.city_unlocked(c as usize) {
                break;
            }
        }
        let c = c as usize;
        if c == self.city {
            return;
        }
        self.city = c;
        self.step_type(w, 1);
        self.step_type(w, -1);
        for _ in 0..64 {
            if let Some(slot) = self.user {
                let (u, ok) = walk_user_races(w, c, slot, 1);
                self.user = Some(u);
                if ok {
                    return;
                }
                self.step_type(w, dir);
                continue;
            }
            let (u, ok) = walk_races(w.races(c), 0, self.race_type, 1, self.one_lap, |r| w.available(c, r));
            self.race = u;
            if ok {
                return;
            }
            self.step_type(w, dir);
        }
    }

    /// FUN_0033DDE0(dir): the next race in the city's list, then the walk from it in `dir` (its result unchecked).
    /// With a user race: the slot after the current in `dir` (mod 15) picked, then the walk from it.
    pub fn step_race(&mut self, w: &impl ArcadeWorld, dir: i32) {
        if let Some(slot) = self.user {
            let next = (slot as i32 + dir).rem_euclid(15) as usize;
            let (u, _) = walk_user_races(w, self.city, next, dir);
            self.user = Some(u);
            self.race_type = w.user_race(self.city, u).map_or(self.race_type, |(ty, _)| ty);
            return;
        }
        let races = w.races(self.city);
        let n = races.len() as i32;
        if n == 0 {
            return;
        }
        let next = if n == 1 { 0 } else { (self.race as i32 + dir).rem_euclid(n) as usize };
        self.race = walk_races(races, next, self.race_type, dir, self.one_lap, |r| w.available(self.city, r)).0;
    }

    /// FUN_00345090, back in the front end from a race: a session of a user race (`slot`, type `ty`) keeps it in the
    /// set-up while the city has a user race of that type (FUN_0031A308); otherwise, or in a locked city (San Diego
    /// then), the set-up goes to the city's first cruise (type 0, FUN_004B7A98).
    pub fn return_from_user_race(&mut self, w: &impl ArcadeWorld, slot: usize, ty: i32) {
        let unlocked = w.city_unlocked(self.city);
        if unlocked && w.has_user_type(self.city, ty) {
            self.user = Some(slot);
            self.race_type = ty;
            return;
        }
        if !unlocked {
            self.city = 0;
        }
        self.user = None;
        self.race_type = 0;
        self.race = w.races(self.city).iter().position(|r| r.0 == 0).unwrap_or(0);
    }

    /// MenuArcade's activation checks (FUN_0033CB00): a type FUN_0033D9A0 refuses steps forward, a locked city
    /// steps forward, an unavailable race steps forward. A user race is picked again from its slot (FUN_0031A370), and
    /// one that is no longer raceable (FUN_0031AB48) steps the type forward.
    pub fn validate(&mut self, w: &impl ArcadeWorld) {
        if !arcade_type_allowed(self.race_type, 0) {
            self.step_type(w, 1);
        }
        if !w.city_unlocked(self.city) {
            self.step_city(w, 1);
        }
        if let Some(slot) = self.user {
            match w.user_race(self.city, slot) {
                Some((ty, true)) => self.race_type = ty,
                _ => self.step_type(w, 1),
            }
        } else if !w.available(self.city, self.race) {
            self.step_race(w, 1);
        }
    }

    /// FUN_0033ECC0, the arcade items (single player, offline): the city `CM_<city>` (FUN_0033D9E8), the race type
    /// (FUN_0033DDA0), the race `CM_<loc name>` (FUN_0033DDE0; not for a cruise), the racers `CM_<n>_Players`
    /// (FUN_0033DF48); then one vehicle entry per player (FUN_0033E520, the label built from `Player0_Vehicle` and the
    /// garage car). All are value items.
    /// `cars`: each player's car item label ([`car_label`]; offline, front-end mode 0, one per racer).
    /// With a user race the type reads `GE_EXIT_TO_RE` and the race item is the record's name (`%s` of the working
    /// copy, 0x33EF98), given as `race_name`.
    pub fn items(&self, city_name: &str, race_name: &str, laps: i32, cars: &[String]) -> Vec<Item> {
        let mut v = vec![Item { label: format!("CM_{city_name}").into(), action: Action::ArcadeCity, value: true }];
        if self.user.is_some() {
            v.push(Item { label: "GE_EXIT_TO_RE".into(), action: Action::ArcadeType, value: true });
            v.push(Item { label: race_name.to_string().into(), action: Action::ArcadeRace, value: true });
        } else {
            v.push(Item { label: race_type_label(self.race_type, laps == 1).unwrap_or_default().into(), action: Action::ArcadeType, value: true });
            if self.race_type != 0 {
                v.push(Item { label: format!("CM_{race_name}").into(), action: Action::ArcadeRace, value: true });
            }
        }
        v.push(Item { label: format!("CM_{}_Players", self.players).into(), action: Action::ArcadePlayers, value: true });
        for (i, c) in cars.iter().enumerate().take(self.players.max(0) as usize) {
            v.push(Item { label: c.clone().into(), action: Action::ArcadeCar(i), value: true });
        }
        v
    }

}

/// FUN_0033DF48 offline (DAT_00617AE0 = 0): MenuArcade's `CM_<n>_Players` stepped by `dir` and wrapped into
/// 1 ..= min(2, controllers), the controllers being the pads in state 4 (DAT_006BB574, stride 0x1C0, four ports) or the
/// Logitech wheels (FUN_00459E50), whichever is more; with one controller it stays 1. With none the game leaves the
/// stepped count unwrapped; the port counts the keyboard as player 1's controller (PC-only), so `pads` ≥ 1 here.
pub fn step_players(players: i32, dir: i32, pads: usize) -> i32 {
    let count = pads.clamp(1, 2) as i32;
    let n = players + dir;
    if count == 1 { 1 } else { (n - 1).rem_euclid(count) + 1 }
}

/// FUN_0034B3A8: the set-up's opponent maximum (+0x40 when MenuArcade's cross sets it): autocross (21) 6, else the
/// race record's `OpponentCount` (+0x0F) capped at 5 (3 with two players or more); user races 4 / 5 (paint, 20) /
/// 3 are not offered here.
pub fn max_opponents(race_type: i32, opponent_count: i32, players: i32) -> i32 {
    if race_type == 21 {
        return 6;
    }
    opponent_count.min(if players >= 2 { 3 } else { 5 })
}

/// MenuCustom (screen 0x1A, FUN_0034B118(this, `MenuCustom`, 10, 0x1B), vtable 0x628EC8): the arcade race options
/// (DAT_00619D7C time, D80 weather, D8C pedestrians, D88 traffic; set-up +0x1C power-ups, +0x40 opponents). MenuArcade's
/// cross resets them (FUN_0033E298: time and weather −1, traffic and pedestrians 4) and sets the opponents to
/// [`max_opponents`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomOptions {
    /// −1 the race's own, 0 dawn, 1 midnight, 2 dusk (`career::TIMES`).
    pub time: i32,
    /// −1 the race's own, 0 clear, 1 cloudy, 2 rainy.
    pub weather: i32,
    /// 4 the race's default, 0 none.
    pub pedestrians: i32,
    /// 4 the race's default, 0..3 none / low / medium / high.
    pub traffic: i32,
    pub powerups: bool,
    pub opponents: i32,
    pub max_opponents: i32,
    /// The forced opponent car (+0x120, FUN_004BE808), −1 for random.
    pub opponent_car: i32,
}

impl CustomOptions {
    pub fn new(max_opponents: i32) -> CustomOptions {
        CustomOptions { time: -1, weather: -1, pedestrians: 4, traffic: 4, powerups: false, opponents: max_opponents, max_opponents, opponent_car: -1 }
    }

    /// FUN_0034BC10, the items for an offline arcade race of `race_type` in `city` (game order): time
    /// (FUN_0034B2D8), weather (FUN_0034B340), and unless autocross (21) / track (22) pedestrians (FUN_0034B1D0),
    /// traffic (FUN_0034B258, not for frenzy 18) and, except cruise / frenzy, power-ups (FUN_0034B218); then for
    /// every type but cruise, tag (13), frenzy and autocross the opponents `CM_<n>_Opponents` (FUN_0034B468) and, with
    /// any, the opponent car (FUN_0034B598, `Opponent_Car` with `DefaultOpponent` or the car's `<name>_short`).
    pub fn items(&self, race_type: i32, city: usize, opponent_car_name: Option<&str>) -> Vec<Item> {
        let item = |label: String, action| Item { label: label.into(), action, value: true };
        let mut v = vec![item(time_label(self.time).into(), Action::CustomTime), item(weather_label(self.weather, city).into(), Action::CustomWeather)];
        if race_type != 21 && race_type != 22 {
            v.push(item(pedestrian_label(self.pedestrians).into(), Action::CustomPedestrians));
            if race_type != 18 {
                v.push(item(traffic_label(self.traffic).into(), Action::CustomTraffic));
            }
            if !matches!(race_type, 0 | 21 | 18) {
                v.push(item(if self.powerups { "RO_PowerUpsAct_Player_Activated" } else { "RO_PowerUpsMode_None" }.into(), Action::CustomPowerups));
            }
        }
        if !matches!(race_type, 0 | 13 | 18 | 21) {
            v.push(item(format!("CM_{}_Opponents", self.opponents), Action::CustomOpponents));
            if self.opponents > 0 {
                let car = opponent_car_name.map_or("DefaultOpponent".to_string(), |n| format!("{n}_short"));
                v.push(item(format!("Opponent_Car|{car}"), Action::CustomOpponentCar));
            }
        }
        v
    }

    /// Left / right on an item: time and weather run −1..=2 wrapping (FUN_0034B2D8 / FUN_0034B340), pedestrians and
    /// (offline) traffic toggle between 4 and 0 (FUN_0034B1D0 / FUN_0034B258), power-ups toggle, opponents run
    /// 0..=max wrapping (FUN_0034B468).
    pub fn change(&mut self, action: Action, dir: i32) {
        let wrap = |v: i32| (v + dir + 1).rem_euclid(4) - 1;
        match action {
            Action::CustomTime => self.time = wrap(self.time),
            Action::CustomWeather => self.weather = wrap(self.weather),
            Action::CustomPedestrians => self.pedestrians = if self.pedestrians == 4 { 0 } else { 4 },
            Action::CustomTraffic => self.traffic = if self.traffic == 4 { 0 } else { 4 },
            Action::CustomPowerups => self.powerups = !self.powerups,
            Action::CustomOpponents => {
                self.opponents = if self.max_opponents == 0 { 0 } else { (self.opponents + dir).rem_euclid(self.max_opponents + 1) }
            }
            _ => {}
        }
    }
}

/// FUN_0034B598: MenuCustom's opponent car stepped by `dir` from `current` (slot 0's car, FUN_004BE838; −1 the
/// default) over the showroom positions (`order`, DAT_006E0178; a car's position is its vehicle entry's +0x12, which
/// FUN_004B1D88 fills), −1 standing before position 0 and the steps wrapping over −1..count − 1, skipping cars
/// `allowed` refuses (FUN_004D4678: `IsUnlocked(VAI, car, 1)`) until a car passes or −1 is reached. The result goes
/// into all eight slots (FUN_004BE808) and the menu's +0x120.
pub fn step_opponent_car(current: i32, dir: i32, order: &[usize], allowed: &dyn Fn(usize) -> bool) -> i32 {
    let n = order.len() as i32;
    let mut pos = if current < 0 { -1 } else { order.iter().position(|&v| v as i32 == current).map_or(-1, |p| p as i32) };
    loop {
        let i = pos + dir;
        pos = if n == 0 {
            -1
        } else {
            let t = (i + 1) % (n + 1);
            if i < -1 { t + n } else { t - 1 }
        };
        if pos < 0 || allowed(order[pos as usize]) {
            break;
        }
    }
    if pos < 0 { -1 } else { order[pos as usize] as i32 }
}

/// DAT_00617AF0: MenuCustomRaceType's lap choices; index 0 keeps the race's own laps (`RE_LAP_DEFAULT`).
pub const LAP_CHOICES: [i32; 13] = [0, 1, 2, 3, 4, 5, 10, 15, 20, 30, 50, 75, 99];

/// FUN_004BDFD8: the battle types (10..=15).
pub fn is_battle(race_type: i32) -> bool {
    (10..=15).contains(&race_type)
}

/// MenuCustomRaceType (front-end screen 0x1B, constructor FUN_0034C1F8, vtable 0x628FD8) after MenuCustom: the
/// lap choice (screen byte +0x120, an index into [`LAP_CHOICES`]) and Last Man Out (set-up +0x46). Its activation
/// FUN_0034C2D0 clears Last Man Out and, unless coming back from screen 0x26, the lap choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RaceTypeOptions {
    pub lap: usize,
    pub last_man_out: bool,
}

impl RaceTypeOptions {
    /// The laps the race takes (FUN_0034C870: DAT_00619D84 = the choice, 0 = the race's own).
    pub fn laps(&self) -> i32 {
        LAP_CHOICES[self.lap]
    }

    /// FUN_0034CD68 offline (heading `Race Type`) for a race of `race_type` with `race_laps` (`.loc` +0x10) and
    /// `opponents` (set-up +0x40): autocross (21) gets `StartRace` and the laps; a one-lap race only `StartRace`;
    /// others Last Man Out (laps > 1, not types 4 / 5 / 6, more than one opponent: otherwise it is switched off)
    /// and, unless it is on, the laps. The battle types, 18 and 20 take FUN_0034D4D8's items instead (`BattleOptions::items`).
    pub fn items(&mut self, race_type: i32, race_laps: i32, opponents: i32) -> Vec<Item> {
        let start = Item { label: "StartRace".into(), action: Action::StartRace, value: false };
        let lmo = self.last_man_out;
        self.last_man_out = false;
        if takes_battle_items(race_type) {
            return Vec::new();
        }
        if race_type == 21 {
            return vec![start, self.lap_item()];
        }
        if race_laps == 1 {
            return vec![start];
        }
        let mut v = Vec::new();
        if race_laps > 1 && !matches!(race_type, 4..=6) && opponents > 1 {
            self.last_man_out = lmo;
            let label = if lmo { "RO_LastManOut_On" } else { "RO_LastManOut_Off" };
            v.push(Item { label: label.into(), action: Action::LastManOut, value: true });
        }
        if !self.last_man_out {
            v.push(self.lap_item());
        }
        v
    }

    fn lap_item(&self) -> Item {
        let label = if self.lap == 0 { "RE_LAP_DEFAULT".to_string() } else { format!("RO_Lap_Limit%{}", self.laps()) };
        Item { label: label.into(), action: Action::RaceLaps, value: true }
    }

    /// Left / right: the laps (FUN_0034E428, ignored with Last Man Out on) wrap over the 13 choices, autocross's
    /// over the first 6; Last Man Out (FUN_0034E3D8) toggles and, turned on, resets the laps.
    pub fn change(&mut self, action: Action, dir: i32, race_type: i32) {
        match action {
            Action::RaceLaps if !self.last_man_out => {
                let n = if race_type == 21 { 6 } else { 13 };
                self.lap = (self.lap as i32 + dir).rem_euclid(n) as usize;
            }
            Action::LastManOut => {
                self.last_man_out = !self.last_man_out;
                if self.last_man_out {
                    self.lap = 0;
                }
            }
            _ => {}
        }
    }
}

/// FUN_0034C6D0: the battle types, paint (20) and frenzy (18) take FUN_0034D4D8's items ([`BattleOptions`]).
pub fn takes_battle_items(race_type: i32) -> bool {
    is_battle(race_type) || race_type == 20 || race_type == 18
}

/// DAT_00617B28 / B40 / B50 / B68: the limit choices (set-up +0x2C) of tag (13), paint (20), frenzy (18) and the
/// other types.
pub fn limit_choices(race_type: i32) -> &'static [i32] {
    match race_type {
        13 => &[0, 75, 150, 250, 500, 1000],
        20 => &[0, 60, 80, 100],
        18 => &[0, 100, 250, 500, 750, 1000],
        _ => &[0, 1, 3, 5, 10],
    }
}

/// DAT_00617B80: the time limit choices in minutes (set-up +0x30).
pub const TIME_CHOICES: [i32; 8] = [0, 5, 10, 15, 20, 30, 45, 60];

/// The battle set-up MenuCustomRaceType's FUN_0034D4D8 edits: team mode (+0x24: 0 none, 1 cooperative, 2 balanced,
/// 3 unbalanced), capture-the-flag mode (+0x28: classic / split / basewar), the flag option (+0x34: handicap for
/// tag, heavy flag otherwise), the limit (+0x2C) and the time limit (+0x30).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattleOptions {
    pub teams: i32,
    pub ctf_mode: i32,
    pub flag: bool,
    pub limit: i32,
    pub time: i32,
}

impl BattleOptions {
    /// FUN_0033EB28 (MenuArcade's cross FUN_0033E298, and FUN_0034C6D0 for the other types): +0x34 = 1, +0x30 = 10,
    /// +0x24 = +0x28 = 0; tag: +0x2C = 500, +0x34 = 0; paint: +0x34 = 0, +0x24 = 2, +0x2C = 60; frenzy: +0x2C = 100;
    /// autocross / track keep +0x2C (0 here); others 3. (Its +0x1C power-up writes are MenuCustom's.)
    pub fn defaults(race_type: i32) -> BattleOptions {
        let mut b = BattleOptions { teams: 0, ctf_mode: 0, flag: true, limit: 3, time: 10 };
        match race_type {
            13 => (b.limit, b.flag) = (500, false),
            20 => (b.flag, b.teams, b.limit) = (false, 2, 60),
            18 => b.limit = 100,
            21 | 22 => b.limit = 0,
            _ => {}
        }
        b
    }

    /// FUN_0034D4D8 offline (heading `Race Type`): capture the flag (10, or 15 with flag transfer off) gets its mode
    /// (FUN_0034D428) and `FLAGTRANSFER_ON` (10) / `_OFF` (15); battle and paint the teams (FUN_0034D3B8); battle the
    /// flag option (FUN_0034D340); battle, paint and frenzy the limit (`RO_Point_Limit` for tag / frenzy,
    /// `RO_Paint_Percentage` for paint, else `RO_Capture_Limit`; `GP_None` for 0); battle and paint but tag the
    /// time limit (`%d RO_Minutes` in `RO_Time_Limit`, `GP_None` for 0).
    pub fn items(&self, race_type: i32) -> Vec<Item> {
        let item = |label: String, action| Item { label: label.into(), action, value: true };
        let value = |v: i32| if v == 0 { "GP_None".to_string() } else { v.to_string() };
        let mut v = Vec::new();
        if race_type == 10 || race_type == 15 {
            let mode = ["RO_Classic_CTF", "RO_Team_Mode_split", "RO_Team_Mode_basewar"][self.ctf_mode.clamp(0, 2) as usize];
            v.push(item(mode.into(), Action::BattleCtfMode));
            v.push(item(if race_type == 10 { "FLAGTRANSFER_ON" } else { "FLAGTRANSFER_OFF" }.into(), Action::BattleFlagTransfer));
        }
        let battle = is_battle(race_type);
        if battle || race_type == 20 {
            let teams = ["RO_Team_Mode_None", "RO_Team_Mode_Cooperative", "RO_Team_Mode_Balanced", "RO_Team_Mode_Unbalanced"][self.teams.clamp(0, 3) as usize];
            v.push(item(teams.into(), Action::BattleTeams));
        }
        if battle {
            let flag = match (race_type, self.flag) {
                (13, false) => "RO_ITHandicap_Off",
                (13, true) => "RO_ITHandicap_On",
                (_, false) => "RO_HeavyFlag_Off",
                (_, true) => "RO_HeavyFlag_On",
            };
            v.push(item(flag.into(), Action::BattleFlag));
        }
        if battle || race_type == 20 || race_type == 18 {
            let key = match race_type {
                13 | 18 => "RO_Point_Limit",
                20 => "RO_Paint_Percentage",
                _ => "RO_Capture_Limit",
            };
            v.push(item(format!("{key}%{}", value(self.limit)), Action::BattleLimit));
        }
        if (battle || race_type == 20) && race_type != 13 {
            let t = if self.time == 0 { value(0) } else { format!("{}~RO_Minutes", self.time) };
            v.push(item(format!("RO_Time_Limit%{t}"), Action::BattleTime));
        }
        v
    }

    /// Left / right. Mode (FUN_0034E2F0) wraps over 3 and, leaving classic with no teams, steps the teams up.
    /// Flag transfer (FUN_0034D480) swaps type 10 and 15 (returned). Teams offline (FUN_0034E170) step over 0..=3
    /// skipping unbalanced, none for paint or a non-classic mode, and cooperative with one racer or no opponents.
    /// The flag option (FUN_0034E398) toggles. The limit (FUN_0034DFA0) and time (FUN_0034E0C0) step through their
    /// tables from the first entry not below (limit) or equal to (time) the current value, wrapping.
    pub fn change(&mut self, action: Action, dir: i32, race_type: i32, racers: i32, opponents: i32) -> i32 {
        match action {
            Action::BattleCtfMode => {
                let m = (self.ctf_mode + dir).rem_euclid(3);
                // The step runs before the mode is stored, so with the old (classic) mode.
                if m != 0 && self.teams == 0 {
                    self.step_teams(1, race_type, racers, opponents);
                }
                self.ctf_mode = m;
            }
            Action::BattleFlagTransfer => return if race_type == 10 { 15 } else { 10 },
            Action::BattleTeams => self.step_teams(dir, race_type, racers, opponents),
            Action::BattleFlag => self.flag = !self.flag,
            Action::BattleLimit => {
                let t = limit_choices(race_type);
                let i = t.iter().position(|&v| v >= self.limit).unwrap_or(t.len()) as i32;
                self.limit = t[(i + dir).rem_euclid(t.len() as i32) as usize];
            }
            Action::BattleTime => {
                let i = TIME_CHOICES.iter().position(|&v| v == self.time).unwrap_or(8) as i32;
                self.time = TIME_CHOICES[(i + dir).rem_euclid(8) as usize];
            }
            _ => {}
        }
        race_type
    }

    fn step_teams(&mut self, dir: i32, race_type: i32, racers: i32, opponents: i32) {
        let no_none = race_type == 20 || self.ctf_mode != 0;
        let allowed = |m: i32| m != 3 && !(no_none && m == 0) && !(m == 1 && (racers == 1 || opponents == 0));
        let mut m = self.teams;
        for _ in 0..4 {
            m = (m + dir).rem_euclid(4);
            if allowed(m) {
                break;
            }
        }
        self.teams = m;
    }
}

/// A player's car on the arcade screen (DAT_006F2CF0[player] flag, DAT_006F2CF2[player] index): a garage slot
/// (flag 0, DAT_006E0900 records) or a showroom car (flag 1, DAT_006E2778 records, one per vehicle-list entry; the
/// index is the vehicle's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarChoice {
    Garage(usize),
    Showroom(usize),
}

/// What FUN_00348018 steps over: the garage slots' car names, the showroom order (position → vehicle,
/// `career::showroom_order`) and which vehicles may be picked.
pub struct CarLists<'a> {
    pub garage: &'a [String],
    pub order: &'a [usize],
    pub unlocked: &'a dyn Fn(usize) -> bool,
}

impl CarLists<'_> {
    /// FUN_00347AA8 with the arcade's filter (−1) and special editions allowed (1): any car not named `blank`.
    fn garage_ok(&self, i: usize) -> bool {
        !self.garage[i].eq_ignore_ascii_case("blank")
    }

    /// FUN_00347F10: the first allowed garage slot from `i` in steps of `dir`.
    fn try_garage(&self, i: i32, dir: i32) -> Option<CarChoice> {
        let mut i = i;
        while 0 <= i && (i as usize) < self.garage.len() {
            if self.garage_ok(i as usize) {
                return Some(CarChoice::Garage(i as usize));
            }
            i += dir;
        }
        None
    }

    /// FUN_00347DE0: the first unlocked showroom car (FUN_004D4638) from position `p` in steps of `dir`.
    fn try_showroom(&self, p: i32, dir: i32) -> Option<CarChoice> {
        let mut p = p;
        while 0 <= p && (p as usize) < self.order.len() {
            let v = self.order[p as usize];
            if (self.unlocked)(v) {
                return Some(CarChoice::Showroom(v));
            }
            p += dir;
        }
        None
    }

    /// FUN_00348018(front end, 0, dir, −1, 1, player) from MenuArcade's car item (FUN_0033E520): from a garage
    /// slot the next garage slot, then the showroom from its end in `dir`, then the garage from its end; from a
    /// showroom car the next showroom position (vehicle +0x12), then the garage from its end, then the showroom
    /// from its end. None keeps the car.
    pub fn step(&self, cur: CarChoice, dir: i32) -> Option<CarChoice> {
        let start = |n: usize| if dir < 0 { n as i32 - 1 } else { 0 };
        match cur {
            CarChoice::Garage(i) => self
                .try_garage(i as i32 + dir, dir)
                .or_else(|| self.try_showroom(start(self.order.len()), dir))
                .or_else(|| self.try_garage(start(self.garage.len()), dir)),
            CarChoice::Showroom(v) => {
                let p = self.order.iter().position(|&x| x == v).map_or(-1, |p| p as i32);
                self.try_showroom(p + dir, dir)
                    .or_else(|| self.try_garage(start(self.garage.len()), dir))
                    .or_else(|| self.try_showroom(start(self.order.len()), dir))
            }
        }
    }
}

/// FUN_0033ECC0's car item label for player `i` (0-based): `Player0_Vehicle` (with i + 1) and the slot's profile
/// name (+0xF5) for a garage car, `Showroom0_Vehicle` and `<vp>_short` (from +0xDF) for a showroom car, joined by
/// `%s %s`.
pub fn car_label(i: usize, car: CarChoice, garage_names: &[String], vehicles: &[String]) -> String {
    match car {
        CarChoice::Garage(s) => format!("Player0_Vehicle%{}|={}", i + 1, garage_names.get(s).map_or("", |n| n.as_str())),
        CarChoice::Showroom(v) => format!("Showroom0_Vehicle%{}|{}_short", i + 1, vehicles.get(v).map_or("", |n| n.as_str())),
    }
}

/// MenuVehicle's items (FUN_00363A40, screen 0x0B, list title `Vehicle Select`; frontend.md "Vehicle select"):
/// unless in career (DAT_00619B00 = 2) with fewer than two garage cars (DAT_006E08FC), one value item per racer
/// (`labels`, [`car_label`]; session +0x50) stepping its car (FUN_00363800), then in the race editor (app state 6)
/// `CM_RestartNewCar` (FUN_00359FE0), else `RestartCruise` for race types 0 / 1 / 3 or `RestartRace`
/// (FUN_00363878); then `SD_Garage` (FUN_0033B480(0x0C)) with one local player (FUN_004B7138) outside the editor and
/// an editor session (DAT_00616467).
pub fn vehicle_items(labels: &[String], career: bool, garage_cars: usize, editor: bool, race_type: i32, one_local: bool, editor_session: bool) -> Vec<Item> {
    let mut v = Vec::new();
    if !career || garage_cars > 1 {
        for (i, l) in labels.iter().enumerate() {
            v.push(Item { label: l.clone().into(), action: Action::VehicleCar(i), value: true });
        }
        let (label, action) = match (editor, race_type) {
            (true, _) => ("CM_RestartNewCar", Action::RestartNewCar),
            (false, 0 | 1 | 3) => ("RestartCruise", Action::VehicleRestart),
            (false, _) => ("RestartRace", Action::VehicleRestart),
        };
        v.push(Item { label: label.into(), action, value: false });
    }
    if one_local && !editor && !editor_session {
        v.push(Item { label: "SD_Garage".into(), action: Action::Garage, value: false });
    }
    v
}

/// A screen's help box (FUN_00424CF8, the text widget class of vtable 0x631E90 on FUN_00424520): tuned from the
/// screen's `.ui` as `<name>_Help.*` (FUN_00428510 → FUN_00422848; the constructor's values stand where a key is
/// missing). Drawn by FUN_00424F88 → FUN_002BE880 through its text box (+0x80, FUN_002BB7C8: colour 0x80FFFFFF,
/// flags 0xF02 | 8 wrap) at (`PosX`, `PosY`) +0x4C / +0x50 in the string's font (`smallspace` for the help texts) at
/// the string's scale (1.0); FUN_00424A18 sets the box's right edge +0x18 = `BBoxWidth` − 1, its bottom +0x10 =
/// `BBoxHeight` − 1, its scale from `ScaleX` / `ScaleY` and its alignment from `Alignment` (0 flag 1 centred, 1 flag 2
/// left, 2 flag 4 right). `EnableShadow` (+0xCC, 0 for MenuArcade) would draw it first in `ShadowColor` at
/// `ShadowOffsetX` / `Y`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HelpBox {
    pub x: f32,
    pub y: f32,
    pub right: f32,
    pub align: i32,
    pub scale: [f32; 2],
}

impl HelpBox {
    /// A text widget tuned as `<prefix>.PosX` etc. (FUN_00428510 → FUN_00422848), with the constructor's defaults.
    pub fn from_keys(ui: &mc3_assets::tune::Tune, prefix: &str, defaults: (f32, f32, f32)) -> HelpBox {
        let k = |key: &str| format!("{prefix}.{key}");
        HelpBox {
            x: ui.f32(&k("PosX"), defaults.0),
            y: ui.f32(&k("PosY"), defaults.1),
            right: ui.f32(&k("BBoxWidth"), defaults.2) - 1.0,
            align: ui.f32(&k("Alignment"), 1.0) as i32,
            scale: [ui.f32(&k("ScaleX"), 1.0), ui.f32(&k("ScaleY"), 1.0)],
        }
    }

    /// `defaults`: the constructor's (x, y, width) (MenuArcade: 125, 300, 360).
    pub fn from_ui(ui: &mc3_assets::tune::Tune, name: &str, defaults: (f32, f32, f32)) -> HelpBox {
        let k = |key: &str| format!("{name}_Help.{key}");
        HelpBox {
            x: ui.f32(&k("PosX"), defaults.0),
            y: ui.f32(&k("PosY"), defaults.1),
            right: ui.f32(&k("BBoxWidth"), defaults.2) - 1.0,
            align: ui.f32(&k("Alignment"), 1.0) as i32,
            scale: [ui.f32(&k("ScaleX"), 1.0), ui.f32(&k("ScaleY"), 1.0)],
        }
    }
}

/// MenuArcade's select (FUN_0033CF40): the help text for the set-up's race type (with Last Man Out on, ordered
/// races show the Last Man Out text); other types keep the box's text.
pub fn arcade_help(race_type: i32, last_man_out: bool) -> Option<&'static str> {
    Some(match race_type {
        0 => "FE_CRUISE_HELP",
        4..=6 => "FE_UNORDERED_HELP",
        7..=9 if last_man_out => "FE_LASTMANOUT_HELP",
        7..=9 => "FE_ORDERED_HELP",
        10 | 15 => "FE_CTF_HELP",
        13 => "FE_TAG_HELP",
        18 => "FE_FRENZY_HELP",
        19 => "FE_LASTMANOUT_HELP",
        20 => "FE_PAINT_HELP",
        21 => "FE_AUTOCROSS_HELP",
        22 => "FE_TRACKRACE_HELP",
        _ => return None,
    })
}

/// What MenuCareer's items (FUN_003499C8) depend on: Tokyo (DAT_00617AEC, the main menu's `CM_Tokyo`), the garage's
/// car count (DAT_006E08FC) and current slot's profile name, whether the task `CareerStart` / `CareerStart` and
/// `Movie` / `TokyoNavIntro` are retired (FUN_004D3C38; an unknown type counts as retired), the `C` rule of each city
/// (FUN_004D42E8, cities with races only) and the career city.
#[derive(Clone, Debug, Default)]
pub struct CareerMenuContext {
    pub tokyo: bool,
    pub garage_cars: usize,
    pub car_name: String,
    pub career_started: bool,
    pub tokyo_started: bool,
    pub city_rule: [bool; 4],
    pub city: usize,
    /// FUN_00360DE0 > 0: some statistics category has records (`statsscreen::categories`).
    pub stats: bool,
}

/// MenuCareer (front-end screen 0x1C, FUN_00348CB8, vtable 0x628A88) on `bg_career.swf`: `MenuOptionScreen` 1.
pub const CAREER_OPTION_SCREEN: i32 = 1;

/// FUN_003499C8, the items in order: `BuyACar` with an empty garage, else `ContinueCareer` (`ContinueCareerStart`
/// before `CareerStart` is retired) or for Tokyo `ContinueTokyo` / `ContinueTokyoStart` (action FUN_003496C8); with
/// cars, outside Tokyo and Atlanta's `C` rule holding, the city `CM_<city>` (FUN_00349370, a value item when more
/// than one city's rule holds, FUN_00380AC0(this, 1)); with more than one car the current slot's profile name
/// (FUN_00349320); with cars and the career or Tokyo started `SD_Garage` (FUN_003498C8); then `KB_EnterNickname`
/// (screen 0x3E, FUN_00346A00) and, with cars and a statistics category with records (FUN_00360DE0),
/// `StatsDisplay` (screen 0x39).
pub fn career_items(c: &CareerMenuContext) -> Vec<Item> {
    let item = |label: String, action, value| Item { label: label.into(), action, value };
    let mut v = Vec::new();
    let cont = match (c.garage_cars, c.tokyo) {
        (0, _) => "BuyACar",
        (_, false) if c.career_started => "ContinueCareer",
        (_, false) => "ContinueCareerStart",
        (_, true) if c.tokyo_started => "ContinueTokyo",
        (_, true) => "ContinueTokyoStart",
    };
    v.push(item(cont.into(), Action::CareerContinue, false));
    if c.garage_cars != 0 && c.city_rule[1] && !c.tokyo {
        let several = c.city_rule.iter().filter(|&&r| r).count() > 1;
        v.push(item(format!("CM_{}", crate::career::CITIES[c.city.min(3)]), Action::CareerCity, several));
    }
    if c.garage_cars > 1 {
        v.push(item(format!("={}", c.car_name), Action::CareerCar, true));
    }
    if c.garage_cars != 0 && (c.career_started || c.tokyo_started) {
        v.push(item("SD_Garage".into(), Action::CareerGarage, false));
    }
    v.push(item("KB_EnterNickname".into(), Action::EnterNickname, false));
    if c.garage_cars != 0 && c.stats {
        v.push(item("StatsDisplay".into(), Action::StatsDisplay, false));
    }
    v
}

/// MenuSaveGameSelect's `MenuOptionScreen` while its list is up (FUN_0037EBC8; 4 while the card is busy).
pub const SAVE_SELECT_OPTION_SCREEN: i32 = 1;
/// The save rows of the list (FUN_00575F88 adds rows 0..=4).
pub const SAVE_SLOTS: usize = 5;
/// The slot text's city names (0x675074.., not from the string table).
pub const SAVE_CITIES: [&str; 4] = ["San Diego", "Atlanta", "Detroit", "Tokyo"];

/// A save as the slot list shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveSlotInfo {
    pub name: String,
    pub percent: i32,
    pub city: u32,
}

/// The load list (FUN_00575F88 with DAT_006144F5 = 0): rows 0..=4 are the saves in card order (`%s ( %d%%-%s )`,
/// FUN_0037E2D8) and then `SS_CreateNewSavegame` (FUN_0037E4D8) while there is room (the engine's folder has no
/// limit), two blank rows and `IO_ContinueNoSave` (FUN_0037E230).
pub fn save_select_items(saves: &[SaveSlotInfo]) -> Vec<Item> {
    let item = |label: String, action| Item { label: label.into(), action, value: false };
    let mut v: Vec<Item> = (0..SAVE_SLOTS)
        .map(|i| match saves.get(i) {
            Some(s) => item(format!("={} ( {}%-{} )", s.name, s.percent, SAVE_CITIES.get(s.city as usize).copied().unwrap_or("")), Action::LoadSave(i)),
            None => item("SS_CreateNewSavegame".into(), Action::NewSave),
        })
        .collect();
    v.push(item("=".into(), Action::Blank));
    v.push(item("=".into(), Action::Blank));
    v.push(item("IO_ContinueNoSave".into(), Action::ContinueNoSave));
    v
}

/// The save list (FUN_00575F88 with DAT_006144F5 = 1, opened by the game options' `CM_ManualSave`, FUN_0034FDF0):
/// rows 0..=4 are the saves as `%s ( %s)` of `SS_Overwrite` and the name (0x6750D0, FUN_0037E3C8: MenuConfirm with
/// `PM_Overwrite`), then `SS_SaveNewSavegame` (FUN_0037E4D8, the name keyboard) while there is room, two blank rows
/// and `IO_ContinueNoSave` (FUN_0037E230). `overwrite` is `SS_Overwrite` in the current language.
pub fn save_mode_items(saves: &[SaveSlotInfo], overwrite: &str) -> Vec<Item> {
    let item = |label: String, action| Item { label: label.into(), action, value: false };
    let mut v: Vec<Item> = (0..SAVE_SLOTS)
        .map(|i| match saves.get(i) {
            Some(s) => item(format!("={overwrite} ( {})", s.name), Action::OverwriteSave(i)),
            None => item("SS_SaveNewSavegame".into(), Action::SaveAsNew),
        })
        .collect();
    v.push(item("=".into(), Action::Blank));
    v.push(item("=".into(), Action::Blank));
    v.push(item("IO_ContinueNoSave".into(), Action::ContinueNoSave));
    v
}

/// FUN_001B1468: the first selection is the newest save (the greatest card timestamp, entry +0x2A), else row 0.
pub fn newest_save(times: &[Option<mc3_assets::time::SystemTime>]) -> usize {
    let mut best: Option<(usize, mc3_assets::time::SystemTime)> = None;
    for (i, t) in times.iter().enumerate().take(SAVE_SLOTS) {
        if let Some(t) = t {
            if best.is_none_or(|(_, b)| *t > b) {
                best = Some((i, *t));
            }
        }
    }
    best.map_or(0, |(i, _)| i)
}

/// FUN_00349370: the career city stepped in `dir` over sd, atlanta, detroit (mod 3) to one with races whose `C`
/// rule holds. (It also sets the garage camera, career +0x20..+0x2C: sd (358, 0, −42, 334), atlanta (308.5, 0.2,
/// 173.6, 358.6), detroit (−160.8, 0.1, −64.4, 325.7), others (0.8, 1.1, 0.4, 325.7).)
pub fn step_career_city(city: usize, dir: i32, rule: &[bool; 4]) -> usize {
    let mut c = city as i32;
    for _ in 0..3 {
        c = (c + dir).rem_euclid(3);
        if rule[c as usize] {
            return c as usize;
        }
    }
    city
}

/// FUN_0034B980.
pub fn time_label(t: i32) -> &'static str {
    match t {
        -1 => "RO_Any_TOD",
        0 => "RO_Dawn",
        2 => "RO_Dusk",
        _ => "RO_Midnight",
    }
}

/// FUN_0034B900: weather 2 is snow in Detroit (city 2).
pub fn weather_label(w: i32, city: usize) -> &'static str {
    match w {
        -1 => "RO_Any_Weather",
        1 => "RO_Fog",
        2 if city == 2 => "RO_Snow",
        2 => "RO_Rain",
        _ => "RO_Clear",
    }
}

/// FUN_0034B9E0.
pub fn pedestrian_label(v: i32) -> &'static str {
    match v {
        0 => "RO_Pedestrian_Density_None",
        1 => "RO_Pedestrian_Density_Low",
        2 => "RO_Pedestrian_Density_Medium",
        3 => "RO_Pedestrian_Density_High",
        _ => "RO_Pedestrian_Density_Default",
    }
}

/// FUN_0034BA50.
pub fn traffic_label(v: i32) -> &'static str {
    match v {
        0 => "RO_Traffic_Density_None",
        1 => "RO_Traffic_Density_Low",
        2 => "RO_Traffic_Density_Medium",
        3 => "RO_Traffic_Density_High",
        _ => "RO_Traffic_Density_Default",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn players_wrap_over_the_controllers() {
        use super::step_players;
        assert_eq!((step_players(1, 1, 1), step_players(1, -1, 1)), (1, 1));
        assert_eq!((step_players(1, 1, 2), step_players(2, 1, 2), step_players(1, -1, 2)), (2, 1, 2));
        // Four pads still cap at two.
        assert_eq!((step_players(2, 1, 4), step_players(1, 0, 4)), (1, 1));
    }

    #[test]
    fn nickname_needs_two_characters() {
        assert!(!super::nickname_accepted(""));
        assert!(!super::nickname_accepted("K"));
        assert!(super::nickname_accepted("KD"));
    }

    use super::*;

    #[test]
    fn message_box_masks_and_controller_rows() {
        let (items, sel) = confirm_items_mask(3, 2);
        assert_eq!(items.iter().map(|i| i.action).collect::<Vec<_>>(), [Action::Answer(1), Action::Answer(2)]);
        assert_eq!(sel, 1);
        assert_eq!(confirm_items().1, 1);
        let mut b: crate::controlmap::Bindings = [(0, 0); 40];
        b[0] = (9, 0);
        b[2] = (6, 0x40);
        let (items, alt) = ctrl_config_items(&b, &["Load: Default".into()]);
        assert_eq!(items[0].action, Action::Header);
        assert_eq!(items[1].action, Action::CtrlPreset(0));
        assert_eq!(items[2].action, Action::Header);
        assert_eq!(&*items[3].label, "STEER_AXIS\tLeft Analog X");
        assert_eq!(&*items[4].label, "GAS\tXButton");
        // BRAKE unbound: listed with an empty binding and marked.
        assert_eq!(&*items[5].label, "BRAKE\t");
        assert_eq!(alt[..6], [false, false, false, false, false, true]);
    }

    #[test]
    fn options_links() {
        let v = options_items(true);
        assert_eq!(v.iter().map(|i| i.action).collect::<Vec<_>>(), [0x0C, KEY_CONFIG_SCREEN, 0x41, 8, 9, 0x3C, 0x32, 0x3B, 0x42, PC_OPTIONS_SCREEN].map(Action::Screen));
        assert_eq!(options_items(false).len(), 9);
    }

    #[test]
    fn cheat_messages() {
        assert_eq!(cheat_message(true), ("CC_OK", 3.0));
        assert_eq!(cheat_message(false), ("Sorry", 1.0));
        assert_eq!((CHEATS_MESSAGE.x, CHEATS_MESSAGE.y, CHEATS_MESSAGE.right, CHEATS_MESSAGE.align), (80.0, 165.0, 359.0, 0));
    }

    #[test]
    fn language_lines() {
        let v = language_items();
        assert_eq!(v.len(), 5);
        assert_eq!(v[3].action, Action::Language(3));
        assert_eq!(LANGUAGES[3], "de");
    }

    #[test]
    fn camera_lines() {
        let s = crate::settings::Settings::default();
        let v = camera_items(s.default_camera, s.cinematic_camera, s.hill_camera, s.camera_shake);
        assert_eq!(v.iter().map(|i| i.label.as_ref()).collect::<Vec<_>>(), ["CM_Default_Camera_2", "CM_CinematicCam_On", "CM_HillCam_On", "CM_CamShake_On"]);
        assert_eq!((step_camera_option(0, -1), step_camera_option(4, 1), step_camera_option(2, 1)), (4, 0, 3));
        // The reset's +0x288 = 1 is both on; each flag is the decoded player byte.
        for v in 0..4u32 {
            let (cin, shake) = (v.wrapping_sub(1) < 2, v == 1 || v == 3);
            assert_eq!(cam_flags_value(cin, shake), v as i32);
        }
    }

    #[test]
    fn game_option_lines() {
        let s = crate::strings::Strings::default();
        let v = game_option_items(&s, -3, false, true, false);
        assert_eq!(v.iter().map(|i| i.label.as_ref()).collect::<Vec<_>>(), ["CM_ManualSave", "RO_Wheel_Sensitivity", "CM_Movie_Subtitles_Off", "CM_Feedback_On", "autosave_off"]);
        assert_eq!(v.iter().map(|i| i.value).collect::<Vec<_>>(), [false, true, true, true, true]);
        assert_eq!((step_sensitivity(10, 1), step_sensitivity(-10, -1), step_sensitivity(2, -1)), (10, -10, 1));
    }

    #[test]
    fn hud_lines() {
        let s = crate::settings::Settings::default();
        let v = hud_items(s.hud_arrow_index(), s.rear_mirror, s.minimap_rotation, s.icon_transparency);
        assert_eq!(v.iter().map(|i| i.label.as_ref()).collect::<Vec<_>>(), ["CM_Arrow_Classic", "CM_Mirror_Auto", "CM_Mini_Map_Rotation_On", "CM_Icon_Mode_Transparency_Off"]);
        assert_eq!((step_three(0, -1), step_three(2, 1), step_three(1, 1), step_three(1, -1)), (2, 0, 2, 0));
    }

    #[test]
    fn audio_lines() {
        let v = audio_items(crate::settings::GAME_VOLUMES, 0);
        assert_eq!(v.iter().map(|i| i.label.as_ref()).collect::<Vec<_>>(), ["CM_SFX_Volume_8", "CM_Music_Volume_10", "CM_Voice_Volume_10", "CM_Player_Vehicle_Volume_6", "CM_Stereo"]);
        assert!(v.iter().all(|i| i.value));
        assert_eq!(step_volume(0.8, 1), 0.90000004);
        assert_eq!(step_volume(1.0, 1), 0.0);
        assert_eq!(step_volume(0.0, -1), 1.0);
        assert_eq!(volume_tenths(step_volume(0.6, -1)), 5);
        assert_eq!((step_sound_mode(0, -1), step_sound_mode(2, 1), step_sound_mode(1, 1)), (2, 0, 2));
    }

    #[test]
    fn msg_box_record_applies() {
        let feview = mc3_assets::tune::Tune::parse("type: a\nmc3FeView {\n  MsgBoxMainMenu.PosY 200 \n  MsgBoxMainMenu.TextZoom 1.000000 \n  MsgBoxMainMenu.RowHeight 35 \n  MsgBoxMainMenu.VerticalOffset 5 \n  MsgBoxMainMenu.HighlightYOffset 0 \n  MsgBoxSaveGameSelect.TextZoom 0.800000 \n}\n");
        let ui = mc3_assets::tune::Tune::parse("type: a\nx {\n  Reset_Confirmation-Description.ScaleX 0.5 \n  Reset_Confirmation-Description.PosY 9 \n}\n");
        let mut look = ConfirmLook::from_ui(&ui);
        look.apply_record(&feview, 0);
        assert_eq!((look.desc.y, look.desc.scale, look.list.zoom, look.list.row, look.list.vert_offset, look.list.highlight_y), (200.0, [1.0, 1.0], 1.0, 35.0, 5.0, 0.0));
        assert_eq!(msg_box_record(6), 5);
        look.apply_record(&feview, 6);
        assert_eq!((look.desc.y, look.desc.scale, look.list.row), (0.0, [0.8, 0.8], 30.0));
    }

    #[test]
    fn save_select() {
        let s = [SaveSlotInfo { name: "Kid".into(), percent: 12, city: 1 }];
        let v = save_select_items(&s);
        let l: Vec<_> = v.iter().map(|i| i.label.to_string()).collect();
        assert_eq!(l, ["=Kid ( 12%-Atlanta )", "SS_CreateNewSavegame", "SS_CreateNewSavegame", "SS_CreateNewSavegame", "SS_CreateNewSavegame", "=", "=", "IO_ContinueNoSave"]);
        assert_eq!(v[0].action, Action::LoadSave(0));
        assert_eq!(v[7].action, Action::ContinueNoSave);
        let v = save_mode_items(&s, "Overwrite Profile");
        let l: Vec<&str> = v.iter().map(|i| &*i.label).collect();
        assert_eq!(l, ["=Overwrite Profile ( Kid)", "SS_SaveNewSavegame", "SS_SaveNewSavegame", "SS_SaveNewSavegame", "SS_SaveNewSavegame", "=", "=", "IO_ContinueNoSave"]);
        assert_eq!(v[0].action, Action::OverwriteSave(0));
        assert_eq!(v[1].action, Action::SaveAsNew);
        let t0 = mc3_assets::time::SystemTime::UNIX_EPOCH;
        let t1 = t0 + std::time::Duration::from_secs(5);
        assert_eq!(newest_save(&[Some(t0), Some(t1), None]), 1);
        assert_eq!(newest_save(&[]), 0);
    }

    fn labels(c: &MainMenuContext) -> Vec<String> {
        main_menu_items(c).iter().map(|i| i.label.to_string()).collect()
    }

    #[test]
    fn career_menu() {
        let labels = |c: &CareerMenuContext| career_items(c).iter().map(|i| i.label.to_string()).collect::<Vec<_>>();
        let mut c = CareerMenuContext { city_rule: [true, false, false, false], ..Default::default() };
        assert_eq!(labels(&c), ["BuyACar", "KB_EnterNickname"]);
        c.garage_cars = 2;
        c.car_name = "Mine".into();
        c.career_started = true;
        c.city_rule = [true, true, false, false];
        assert_eq!(labels(&c), ["ContinueCareer", "CM_sd", "=Mine", "SD_Garage", "KB_EnterNickname"]);
        c.tokyo = true;
        c.career_started = false;
        assert_eq!(labels(&c), ["ContinueTokyoStart", "=Mine", "KB_EnterNickname"]);
        c.stats = true;
        assert_eq!(labels(&c).last().map(String::as_str), Some("StatsDisplay"));
        assert_eq!(step_career_city(0, 1, &[true, false, true, true]), 2);
        assert_eq!(step_career_city(2, 1, &[true, false, true, true]), 0);
    }

    #[test]
    fn help_texts() {
        assert_eq!(arcade_help(8, false), Some("FE_ORDERED_HELP"));
        assert_eq!(arcade_help(8, true), Some("FE_LASTMANOUT_HELP"));
        assert_eq!(arcade_help(12, false), None);
        let ui = mc3_assets::tune::Tune::parse("ui {
 MenuArcade_Help.PosX 125
 MenuArcade_Help.BBoxWidth 302
}
");
        let b = HelpBox::from_ui(&ui, "MenuArcade", (125.0, 300.0, 360.0));
        assert_eq!((b.x, b.y, b.right, b.align), (125.0, 300.0, 301.0, 1));
    }

    #[test]
    fn car_steps() {
        let garage = vec!["vp_a".to_string(), "blank".to_string(), "vp_c".to_string()];
        let order = vec![2, 0, 1, 3];
        let unlocked = |v: usize| v != 1;
        let l = CarLists { garage: &garage, order: &order, unlocked: &unlocked };
        assert_eq!(l.step(CarChoice::Garage(0), 1), Some(CarChoice::Garage(2)));
        assert_eq!(l.step(CarChoice::Garage(2), 1), Some(CarChoice::Showroom(2)));
        assert_eq!(l.step(CarChoice::Showroom(2), 1), Some(CarChoice::Showroom(0)));
        assert_eq!(l.step(CarChoice::Showroom(0), 1), Some(CarChoice::Showroom(3)));
        assert_eq!(l.step(CarChoice::Showroom(3), 1), Some(CarChoice::Garage(0)));
        assert_eq!(l.step(CarChoice::Garage(0), -1), Some(CarChoice::Showroom(3)));
        assert_eq!(l.step(CarChoice::Showroom(2), -1), Some(CarChoice::Garage(2)));
        let none: Vec<String> = Vec::new();
        let l = CarLists { garage: &none, order: &order, unlocked: &unlocked };
        assert_eq!(l.step(CarChoice::Showroom(3), 1), Some(CarChoice::Showroom(2)));
        assert_eq!(car_label(0, CarChoice::Showroom(1), &none, &["a".into(), "vp_x".into()]), "Showroom0_Vehicle%1|vp_x_short");
    }

    #[test]
    fn battle_items() {
        let labels = |b: &BattleOptions, t| b.items(t).iter().map(|i| i.label.to_string()).collect::<Vec<_>>();
        let mut b = BattleOptions::defaults(10);
        assert_eq!(labels(&b, 10), ["RO_Classic_CTF", "FLAGTRANSFER_ON", "RO_Team_Mode_None", "RO_HeavyFlag_On", "RO_Capture_Limit%3", "RO_Time_Limit%10~RO_Minutes"]);
        assert_eq!(b.change(Action::BattleFlagTransfer, 1, 10, 1, 7), 15);
        // Leaving classic with no teams moves them on: one racer skips cooperative, unbalanced is never offered.
        b.change(Action::BattleCtfMode, 1, 10, 1, 7);
        assert_eq!((b.ctf_mode, b.teams), (1, 2));
        b.change(Action::BattleTeams, 1, 10, 1, 7);
        assert_eq!(b.teams, 2);
        b.change(Action::BattleLimit, -1, 10, 1, 7);
        assert_eq!(b.limit, 1);
        b.limit = 4;
        b.change(Action::BattleLimit, 1, 10, 1, 7);
        assert_eq!(b.limit, 10);
        b.change(Action::BattleTime, -1, 10, 1, 7);
        assert_eq!(b.time, 5);
        let t = BattleOptions::defaults(13);
        assert_eq!(labels(&t, 13), ["RO_Team_Mode_None", "RO_ITHandicap_Off", "RO_Point_Limit%500"]);
        let p = BattleOptions::defaults(20);
        assert_eq!(labels(&p, 20), ["RO_Team_Mode_Balanced", "RO_Paint_Percentage%60", "RO_Time_Limit%10~RO_Minutes"]);
        assert_eq!(labels(&BattleOptions::defaults(18), 18), ["RO_Point_Limit%100"]);
        let mut n = BattleOptions::defaults(12);
        n.change(Action::BattleTeams, 1, 12, 2, 3);
        assert_eq!(n.teams, 1);
        n.time = 0;
        assert_eq!(labels(&n, 12)[3], "RO_Time_Limit%GP_None");
    }

    #[test]
    fn race_type_items() {
        let labels = |o: &mut RaceTypeOptions, t, l, n| o.items(t, l, n).iter().map(|i| i.label.to_string()).collect::<Vec<_>>();
        let mut o = RaceTypeOptions::default();
        assert_eq!(labels(&mut o, 21, 3, 0), ["StartRace", "RE_LAP_DEFAULT"]);
        assert_eq!(labels(&mut o, 7, 1, 7), ["StartRace"]);
        assert_eq!(labels(&mut o, 7, 3, 7), ["RO_LastManOut_Off", "RE_LAP_DEFAULT"]);
        assert_eq!(labels(&mut o, 5, 3, 7), ["RE_LAP_DEFAULT"]);
        o.change(Action::RaceLaps, -1, 7);
        assert_eq!((o.lap, o.laps()), (12, 99));
        assert_eq!(labels(&mut o, 7, 3, 1), ["RO_Lap_Limit%99"]);
        o.change(Action::LastManOut, 1, 7);
        assert_eq!(labels(&mut o, 7, 3, 7), ["RO_LastManOut_On"]);
        assert_eq!(o.laps(), 0);
        o.change(Action::RaceLaps, 1, 7);
        assert_eq!(o.lap, 0);
        // Without its item Last Man Out goes off again.
        assert_eq!(labels(&mut o, 7, 3, 1), ["RE_LAP_DEFAULT"]);
        assert!(!o.last_man_out);
        let mut o = RaceTypeOptions { lap: 5, last_man_out: false };
        o.change(Action::RaceLaps, 1, 21);
        assert_eq!(o.lap, 0);
    }

    #[test]
    fn pc_options() {
        let mut s = crate::settings::Settings::default();
        let items = pc_options_items(&s);
        assert_eq!(items.len(), 18);
        // Nothing the PS2 does not do is on by default.
        for l in ["MSAA", "FXAA", "DLSS", "Texture Filtering", "Ambient Occlusion", "Road Reflections", "Bloom", "Sharpening", "Mouse Steering", "Manual Gearbox"] {
            assert!(items.iter().any(|i| i.label.to_string() == format!("{l}: Off")), "{l}");
        }
        assert!(items.iter().all(|i| i.value));
        pc_option_step(&mut s, 5, 1);
        assert_eq!(s.render_scale, 1.25);
        for _ in 0..10 {
            pc_option_step(&mut s, 5, 1);
        }
        assert_eq!(s.render_scale, 2.0);
        pc_option_step(&mut s, 1, -1);
        assert_eq!(s.window_mode, crate::settings::WindowMode::Borderless);
        assert_eq!(pc_options_items(&s)[1].label, "Window: Borderless");
        // 1366 is not listed: left goes to the size at or above it, right one past that.
        (s.width, s.height) = (1366, 768);
        pc_option_step(&mut s, 0, -1);
        assert_eq!((s.width, s.height), (1600, 900));
        pc_option_step(&mut s, 0, 1);
        assert_eq!((s.width, s.height), (1920, 1080));
        for _ in 0..9 {
            pc_option_step(&mut s, 0, 1);
        }
        assert_eq!(s.width, 3840);
    }

    #[test]
    fn the_keyboard_screen_shows_keys() {
        use crate::keycaps::{char_of, UNBOUND};
        use winit::keyboard::KeyCode;
        let mut m = crate::controlmap::KeyboardMap::default();
        m.actions.insert("GAS".into(), vec![KeyCode::KeyW, KeyCode::ArrowUp]);
        let items = key_config_items(&m, Some(1));
        assert_eq!(items.len(), 3 + crate::controlmap::KEY_ROWS.len());
        let tab = crate::pause::TAB;
        assert_eq!(items[2].label, format!("GAS{tab}{} {}", char_of(KeyCode::KeyW), char_of(KeyCode::ArrowUp)));
        assert_eq!(items[3].label, format!("BRAKE{tab}Press a Key"));
        assert_eq!(items[4].label, format!("Steer Left{tab}{UNBOUND}"));
    }

    #[test]
    fn ig_tune_sliders() {
        // The reset config (100, 100, 100): no dampening, grip 100, the ratio centred.
        let mut t = IgTune::from_cfg([100, 100, 100]);
        assert_eq!((t.damp, t.grip, t.ratio), (0, 100, 50));
        assert_eq!(t.slider_vals(), [-100, 100, 0]);
        // Dampening 10 steps of 10, clamped at 100: +0xD5 = 100 − it.
        assert_eq!(t.step(0, 1), [100, 100, 90]);
        for _ in 0..12 {
            t.step(0, 1);
        }
        assert_eq!(t.cfg()[2], 0);
        // The ratio toward the front (−5 per step): 50 − 45 = 5 > 0, so the front keeps the grip and the rear loses 5.
        assert_eq!(t.step(2, -1), [95, 100, 0]);
        // Grip −1 re-splits the same ratio.
        assert_eq!(t.step(1, -1), [94, 99, 0]);
        assert_eq!(t.slider_vals(), [100, 80, -13]);
        // The ratio past the centre: the rear keeps the grip.
        t.ratio = 50;
        assert_eq!(t.step(2, 1), [99, 94, 0]);
        // A config read back gives the same split.
        let u = IgTune::from_cfg([99, 94, 0]);
        assert_eq!((u.damp, u.grip, u.ratio), (100, 99, 55));
        assert_eq!(IgTune::reset().cfg(), [100, 100, 100]);
    }

    #[test]
    fn race_options_follow_the_race() {
        let l = |t, c| race_options_items(t, c).iter().map(|i| i.label.to_string()).collect::<Vec<_>>();
        assert_eq!(l(true, true), ["CM_TuningOptions", "CM_Controller_Config", KEY_CONFIG_LABEL, "CM_GameOptions", "CM_Hud_Options", "CM_AudioOptions", "CM_Camera_Options"]);
        assert_eq!(l(false, false), [KEY_CONFIG_LABEL, "CM_GameOptions", "CM_Hud_Options", "CM_AudioOptions", "CM_Camera_Options"]);
    }

    #[test]
    fn go_to_menus_warns_while_racing() {
        assert_eq!(menus_prompt(7, 5), "PM_AreYouSureExitToMenus_Warn");
        assert_eq!(menus_prompt(7, 6), "PM_AreYouSureExitToMenus");
        assert_eq!(menus_prompt(1, 2), "PM_AreYouSureExitToMenus");
        assert_eq!(menus_prompt(3, 2), "PM_AreYouSureExitToMenus");
        assert_eq!((cruise_prompt(4), cruise_prompt(6)), ("StartCruise_Warn", "StartCruise"));
        assert_eq!((garage_prompt(5), garage_prompt(9)), ("PM_AreYouSureExitToGarage_Warn", "PM_AreYouSureExitToGarage"));
    }

    #[test]
    fn the_main_menu_follows_the_network_and_garage() {
        assert_eq!(labels(&MainMenuContext::default()), ["CM_Career", "CM_Tokyo", "CM_Arcade", "GE_EXIT_TO_RE", "CM_Options", "CM_QuitGame"]);
        let all = MainMenuContext { network: true, garage_cars: 1 };
        assert_eq!(labels(&all), ["CM_Career", "CM_Tokyo", "CM_Arcade", "CM_Networking", "GE_EXIT_TO_RE", "SD_Garage", "CM_Options", "CM_QuitGame"]);
        assert_eq!(confirm_prompt(Action::QuitGame), Some("PM_AreYouSureQuitGame"));
        let (items, selected) = confirm_items();
        assert_eq!(items.iter().map(|i| i.label.to_string()).collect::<Vec<_>>(), ["Yes", "No"]);
        assert_eq!((selected, confirm_cancel(&items)), (1, Some(8)));
        assert_eq!(confirm_prompt(Action::Arcade), None);
    }

    struct World(Vec<Vec<(i32, i32)>>, Vec<bool>);
    impl ArcadeWorld for World {
        fn races(&self, c: usize) -> &[(i32, i32)] {
            &self.0[c]
        }
        fn city_unlocked(&self, c: usize) -> bool {
            self.1[c]
        }
        fn available(&self, _: usize, _: usize) -> bool {
            true
        }
    }

    #[test]
    fn race_types_step_with_two_ordered_entries() {
        let mut one = false;
        let mut forward = vec![];
        let mut t = 5;
        for _ in 0..5 {
            t = step_race_type(t, 1, &mut one);
            forward.push((t, one));
        }
        assert_eq!(forward, [(6, false), (7, true), (7, false), (8, false), (9, false)]);
        assert_eq!(step_race_type(14, 1, &mut one), 16);
        assert_eq!(step_race_type(16, -1, &mut one), 14);
        assert_eq!(step_race_type(22, 1, &mut one), -1);
        assert_eq!(step_race_type(-1, -1, &mut one), 22);
        let mut one = false;
        assert_eq!((step_race_type(8, -1, &mut one), one), (7, false));
        assert_eq!((step_race_type(7, -1, &mut one), one), (7, true));
        assert_eq!(race_type_label(7, true), Some("HM_Ordered"));
    }

    #[test]
    fn the_arcade_setup_walks_cities_types_and_races() {
        // City 0: ordered 1 lap, circuit 3 laps, tag; city 1 locked; city 2: autocross; city 3 empty.
        let w = World(vec![vec![(7, 1), (7, 3), (13, 1)], vec![(7, 1)], vec![(21, 1), (21, 1)], vec![]], vec![true, false, true, true]);
        assert_eq!(walk_races(w.races(0), 0, 13, 1, false, |_| true), (2, true));
        assert_eq!(walk_races(w.races(0), 2, 9, 1, false, |_| true), (2, false));
        let mut s = ArcadeSetup { city: 0, race_type: 7, race: 0, one_lap: true, players: 1, user: None };
        s.step_type(&w, 1);
        assert_eq!((s.race_type, s.race, s.one_lap), (7, 1, false));
        s.step_type(&w, 1);
        assert_eq!((s.race_type, s.race), (13, 2));
        // The type steps forward to autocross, then back down to cruise, which every city has (the walk accepts
        // type 0 on coming back to its start).
        s.step_city(&w, 1);
        assert_eq!((s.city, s.race_type, s.race), (2, 0, 0));
        s.step_race(&w, 1);
        assert_eq!(s.race, 1);
        s.step_city(&w, 1);
        assert_eq!(s.city, 0);
        let labels: Vec<String> = s.items("sd", "x", 1, &["car".to_string()]).iter().map(|i| i.label.to_string()).collect();
        assert_eq!(labels[0], "CM_sd");
    }

    /// A world with user races: city 0's slots 3 and 9 raceable (types 4 and 7).
    struct Users(World);
    impl ArcadeWorld for Users {
        fn races(&self, c: usize) -> &[(i32, i32)] {
            self.0.races(c)
        }
        fn city_unlocked(&self, c: usize) -> bool {
            self.0.city_unlocked(c)
        }
        fn available(&self, c: usize, r: usize) -> bool {
            self.0.available(c, r)
        }
        fn user_race(&self, city: usize, slot: usize) -> Option<(i32, bool)> {
            Some(match (city, slot) {
                (0, 3) => (4, true),
                (0, 9) => (7, true),
                _ => (7, false),
            })
        }
        fn has_user_type(&self, city: usize, ty: i32) -> bool {
            city == 0 && (ty == 4 || ty == 7)
        }
    }

    #[test]
    fn a_user_race_survives_the_return_while_one_of_its_type_is_left() {
        let w = Users(World(vec![vec![(7, 1), (0, 1)], vec![(7, 1), (0, 1)], vec![], vec![]], vec![true, true, false, true]));
        let at = |city, slot, ty| {
            let mut s = ArcadeSetup { city, race_type: 7, race: 0, one_lap: true, players: 1, user: None };
            s.return_from_user_race(&w, slot, ty);
            let before = (s.city, s.user, s.race_type, s.race);
            s.validate(&w);
            (before, s.user)
        };
        assert_eq!(at(0, 3, 4), ((0, Some(3), 4, 0), Some(3)));
        // Its own slot is empty now, another of the type is left: kept by the return, stepped on by MenuArcade.
        assert_eq!(at(0, 5, 4), ((0, Some(5), 4, 0), None));
        // None of the type left: the city's first cruise.
        assert_eq!(at(0, 3, 20), ((0, None, 0, 1), None));
        assert_eq!(at(1, 3, 4), ((1, None, 0, 1), None));
        // A locked city: San Diego's.
        assert_eq!(at(2, 3, 4), ((0, None, 0, 1), None));
    }

    #[test]
    fn the_arcade_offers_user_races() {
        let w = Users(World(vec![vec![(0, 1), (7, 1)], vec![(0, 1)], vec![], vec![]], vec![true, true, true, true]));
        assert_eq!(walk_user_races(&w, 0, 0, 1), (3, true));
        assert_eq!(walk_user_races(&w, 0, 4, -1), (3, true));
        assert_eq!(walk_user_races(&w, 1, 0, 1), (0, false));
        // Back from cruise: type −1 picks the first raceable slot, its type the record's.
        let mut s = ArcadeSetup { city: 0, race_type: 0, race: 0, one_lap: false, players: 1, user: None };
        s.step_type(&w, -1);
        assert_eq!((s.user, s.race_type), (Some(3), 4));
        let labels: Vec<String> = s.items("sd", "SD 3", 1, &[]).iter().map(|i| i.label.to_string()).collect();
        assert_eq!(labels[..3], ["CM_sd", "GE_EXIT_TO_RE", "SD 3"]);
        s.step_race(&w, 1);
        assert_eq!((s.user, s.race_type), (Some(9), 7));
        s.step_race(&w, 1);
        assert_eq!(s.user, Some(3));
        // Forward from a user race: cruise.
        s.step_type(&w, 1);
        assert_eq!((s.user, s.race_type), (None, 0));
        // City 1 has none: back from cruise the type passes −1 to 22, then down to the first type it has.
        let mut s = ArcadeSetup { city: 1, race_type: 0, race: 0, one_lap: false, players: 1, user: None };
        s.step_type(&w, -1);
        assert_eq!((s.user, s.race_type), (None, 0));
    }

    #[test]
    fn the_opponent_car_steps_over_the_allowed_showroom_cars() {
        // Showroom positions 0..3 hold vehicles 2, 0, 3, 1; vehicle 3 is not allowed.
        let order = [2, 0, 3, 1];
        let ok = |v: usize| v != 3;
        assert_eq!(step_opponent_car(-1, 1, &order, &ok), 2);
        assert_eq!(step_opponent_car(2, 1, &order, &ok), 0);
        assert_eq!(step_opponent_car(0, 1, &order, &ok), 1);
        assert_eq!(step_opponent_car(1, 1, &order, &ok), -1);
        assert_eq!(step_opponent_car(-1, -1, &order, &ok), 1);
        assert_eq!(step_opponent_car(1, -1, &order, &ok), 0);
        assert_eq!(step_opponent_car(2, -1, &order, &ok), -1);
        // Nothing allowed: back to the default.
        assert_eq!(step_opponent_car(-1, 1, &order, &|_| false), -1);
        assert_eq!(step_opponent_car(-1, 1, &[], &ok), -1);
    }

    #[test]
    fn custom_options_cycle_and_list() {
        let mut o = CustomOptions::new(max_opponents(7, 7, 1));
        assert_eq!(o.opponents, 5);
        o.change(Action::CustomTime, -1);
        assert_eq!(o.time, 2);
        o.change(Action::CustomTime, 1);
        o.change(Action::CustomTime, 1);
        assert_eq!(o.time, 0);
        o.change(Action::CustomOpponents, 1);
        assert_eq!(o.opponents, 0);
        let labels: Vec<String> = o.items(7, 2, None).iter().map(|i| i.label.to_string()).collect();
        assert_eq!(labels, ["RO_Dawn", "RO_Any_Weather", "RO_Pedestrian_Density_Default", "RO_Traffic_Density_Default", "RO_PowerUpsMode_None", "CM_0_Opponents"]);
        o.change(Action::CustomWeather, -1);
        assert_eq!(weather_label(o.weather, 2), "RO_Snow");
        assert_eq!(o.items(21, 0, None).len(), 2);
        assert_eq!(max_opponents(21, 0, 1), 6);
    }

    #[test]
    fn vehicle_select_items_follow_fun_00363a40() {
        let labels = vec!["Showroom0_Vehicle%1|vp_a_short".to_string()];
        let names = |v: &[Item]| v.iter().map(|i| i.label.to_string()).collect::<Vec<_>>();
        let race = vehicle_items(&labels, false, 0, false, 7, true, false);
        assert_eq!(names(&race), [labels[0].as_str(), "RestartRace", "SD_Garage"]);
        assert_eq!(race[0].action, Action::VehicleCar(0));
        assert!(race[0].value && !race[1].value);
        assert_eq!(names(&vehicle_items(&labels, false, 0, false, 0, true, false))[1], "RestartCruise");
        // The editor: the test race, no garage; an editor session: no garage.
        assert_eq!(names(&vehicle_items(&labels, false, 0, true, 7, true, false)), [labels[0].as_str(), "CM_RestartNewCar"]);
        assert_eq!(names(&vehicle_items(&labels, false, 0, false, 7, true, true)), [labels[0].as_str(), "RestartRace"]);
        // Career with one garage car: only the garage.
        assert_eq!(names(&vehicle_items(&labels, true, 1, false, 7, true, false)), ["SD_Garage"]);
    }
}

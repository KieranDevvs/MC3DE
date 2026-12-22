//! The in-race pause menu (G-09, docs/formats/frontend.md "Pause"): MenuPause's item list (FUN_00358BF0) in the
//! `PauseMenuList` (list class FUN_0033F550, row draw FUN_00340A78) over the `pause.swf` background, which the game
//! feeds through `_global` every frame (FUN_0033F6D8, FUN_00340A78).
//!
//! Interim (GU-68): Next Race takes every race as available.

use crate::flash::Value;
use mc3_assets::tune::Tune;

/// The column separator in a two-column label.
pub const TAB: char = '\t';

/// What an item does (the action record FUN_0042A5E0 / FUN_0042A618 binds: a member function and an argument).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A heading row (list item flag bit 0: not selectable; the moves step over it, FUN_005889C8).
    Header,
    /// MenuCtrlConfig: a preset row (its index in the `.maps` list) and an action row (its index in the map).
    CtrlPreset(u8),
    CtrlAction(u8),
    /// FUN_0033B2A8, the pause toggle.
    Continue,
    /// MenuPause FUN_00358088.
    Restart,
    /// MenuPause FUN_003582A0.
    QuitRun,
    /// FUN_0033B480(7): MenuConfirm `PM_AreYouSure_Warn` / `PM_AreYouSure`, whose yes (FUN_0033BAF0 case 7) is
    /// MenuPause's restart FUN_00358088.
    RestartTournament,
    /// The race-over menu's career items (FUN_0035A9C0): the race flags' label (FUN_003597D8), `ContinueWithHookman`
    /// (FUN_003596B8) and `ContinueWithSideQuest` (FUN_00359748).
    ContinueLabel,
    ContinueHookman,
    ContinueSideQuest,
    /// The race-over menu's `InstantReplay` (FUN_00357E70, no question and no career event).
    ReplayNow,
    /// MenuPause FUN_00358418 (argument 1).
    NextRace,
    /// FUN_0033B480(0x15).
    Replay,
    /// The replay menu's `ContinueReplay` (FUN_00357F68).
    ContinueReplay,
    /// The replay menu's `RestartReplay` (FUN_00357FF8).
    RestartReplay,
    /// FUN_0033B480(0x14).
    LookForRacers,
    /// FUN_00339D58(7), the options screen.
    Options,
    /// MenuGeneral's in-race `CM_TuningOptions` (FUN_003506F8): MenuConfirm 0x24 (`PM_NoReplayUntilRestart`) while
    /// race flag +0x0D is set, then screen 0x3A (`menuigtune.ui`); with the flag clear screen 0x3A directly.
    TuneVehicle,
    /// MenuResults' `Accept` (FUN_0035E220): the screen deactivated (vt+0xE0(1)), the movie's `transition` 1 and race
    /// state 8.
    Accept,
    /// FUN_00339D58(0x0B).
    ChangeVehicle,
    /// FUN_0033B480(0x0C).
    Garage,
    /// MenuVehicle's car item for a player (FUN_00363800 → FUN_00348018).
    VehicleCar(usize),
    /// MenuVehicle's `RestartRace` / `RestartCruise` (FUN_00363878).
    VehicleRestart,
    /// MenuVehicle's `CM_RestartNewCar` in the race editor (MenuRaceEditor FUN_00359FE0).
    RestartNewCar,
    /// FUN_0033B480(9).
    RaceEditor,
    /// A race editor screen's item (race.md "The editor's menus").
    Editor(crate::userraces::EditorAction),
    /// FUN_0033B480(0x16).
    Menus,
    /// The main menu's (frontend::main_menu_items) career entries: FUN_00353E98 / FUN_00353ED0 (DAT_00617AE0 = 0,
    /// screen 0x1C, DAT_00617AEC 0 / 1 for Tokyo).
    Career,
    Tokyo,
    /// FUN_00353E60: DAT_00617AE0 = 0, FUN_0033D4B8, FUN_0033EA98, screen 0x19 (MenuArcade).
    Arcade,
    /// FUN_00353F08: FUN_0033D4B8, screen 0x1E.
    Network,
    /// A screen link (FUN_0042A618 with the callback FUN_00339D58: the front end switches to screen n), MenuGeneral's
    /// entries.
    Screen(u8),
    /// MenuAudio's volume lines (frontend::audio_items): the option category (0 SFX, 1 Voice, 2 Music, 3 Player
    /// Vehicle) stepped by FUN_00384278 / FUN_00383FC8 / FUN_00383F08 / FUN_003840D8.
    Volume(u8),
    /// MenuAudio's sound mode line (FUN_003841E8).
    SoundMode,
    /// MenuAudio's in-race music channel line (FUN_00384338 → FUN_001AD8E8).
    MusicChannel,
    /// The keyboard screen's lines (a port addition, frontend::key_config_items): the PC map's reset, and an action
    /// (its index in `controlmap::ACTIONS`).
    KeyReset,
    KeyAction(u8),
    /// The PC options screen's lines (a port addition, frontend::pc_options_items).
    PcOption(u8),
    /// MenuIGTune's lines (frontend::ig_tune_items): 0..2 the sliders, 3 reset, 4 test, 5 exit.
    IgTune(u8),
    /// MenuHud's lines (frontend::hud_items): 0 the 3D arrow (FUN_003522E8), 1 the rear-view mirror
    /// (FUN_00352228), 2 the mini map rotation (FUN_003523A8), 3 the icon transparency (FUN_00352440).
    HudOption(u8),
    /// MenuGameOptions' lines (frontend::game_option_items): 0 `CM_ManualSave` (FUN_0034FDF0), 1 the steering
    /// sensitivity (FUN_0034FD70), 2 the movie subtitles (FUN_0034FE30), 3 the vibration (FUN_0034FE78), 4 the
    /// autosave (FUN_0034FF00).
    GameOption(u8),
    /// MenuCamera's lines (frontend::camera_items): 0 the default camera (FUN_003486D0), 1 the cinematic camera
    /// (FUN_00348500), 2 the hill camera (FUN_00348468), 3 the camera shake (FUN_003485E8).
    CameraOption(u8),
    /// MenuLanguage's lines (frontend::language_items): the language slot 0..4 of the table 0x616070 (FUN_00353700).
    Language(u8),
    /// A message box answer (MenuConfirm's list, FUN_00365EC8): 4 yes, 8 no, 1 accept, 2 cancel.
    Answer(u8),
    /// FUN_0033B480(0x26): the confirm `PM_AreYouSureQuitGame`, whose yes (FUN_0033BAF0) goes back to the title.
    QuitGame,
    /// MenuArcade's value items (frontend::ArcadeSetup): city FUN_0033D9E8, race type FUN_0033DDA0, race
    /// FUN_0033DDE0, players FUN_0033DF48.
    ArcadeCity,
    ArcadeType,
    ArcadeRace,
    ArcadePlayers,
    CareerContinue,
    CareerCity,
    CareerCar,
    CareerGarage,
    EnterNickname,
    /// MenuCareer's `StatsDisplay` (screen 0x39).
    StatsDisplay,
    /// MenuStatsDisplay: a category line (FUN_00361038, `statsscreen::CATEGORIES` index), the race filter's
    /// `ST_ShowRaceStats` (FUN_00361158), city (FUN_00362340) and race type (FUN_00362428) lines, and a stats row.
    StatsCategory(u8),
    StatsShowRaces,
    StatsCity,
    StatsRaceType,
    StatsRow,
    /// A player's car (FUN_0033E520).
    ArcadeCar(usize),
    /// MenuCustom's value items (frontend::CustomOptions).
    CustomTime,
    CustomWeather,
    CustomPedestrians,
    CustomTraffic,
    CustomPowerups,
    CustomOpponents,
    CustomOpponentCar,
    StartRace,
    RaceLaps,
    LastManOut,
    BattleCtfMode,
    BattleFlagTransfer,
    BattleTeams,
    BattleFlag,
    BattleLimit,
    BattleTime,
    /// The save game select's rows (FUN_00575F88): a save (FUN_0037E2D8, load), an empty slot
    /// (`SS_CreateNewSavegame`, FUN_0037E4D8, the name keyboard), a blank row (no action) and `IO_ContinueNoSave`
    /// (FUN_0037E230).
    LoadSave(usize),
    NewSave,
    Blank,
    ContinueNoSave,
    /// The save list (DAT_006144F5 = 1, the game options' `CM_ManualSave`): a save to overwrite (FUN_0037E3C8,
    /// MenuConfirm `PM_Overwrite`) and an empty slot (`SS_SaveNewSavegame`, FUN_0037E4D8, the name keyboard).
    OverwriteSave(usize),
    SaveAsNew,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The string id (FUN_002BE4C0 on the table 0x6BE860).
    pub label: std::borrow::Cow<'static, str>,
    /// A value item (list kind 2: left / right call the action with −1 / 1, the movie shows its arrows).
    pub value: bool,
    pub action: Action,
}

/// The race-flags object DAT_00617ADC +0x98: the constructor FUN_0037DF28's defaults, changed through the setters
/// FUN_0037DFD0 (+4), FUN_0037DFD8 (+5), FUN_0037DFF0 (+7), FUN_0037E000 (+9), FUN_0037E008 (+0x0D), FUN_0037E010
/// (+0x0B) and FUN_0037E018 (+0x0C); +0x0A has no setter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaceFlags {
    /// +0: the career's continue label (FUN_0037DFE0; the tournaments' `ContinueTournament` / `ContinueCareer` /
    /// `ContinueTokyoChallenge` / `Continue`), read by the replay menu FUN_0035A9C0's career branch; None the
    /// constructor's.
    pub label: Option<&'static str>,
    /// +6 (FUN_0037DFE8) and +8 (FUN_0037DFF8): set / cleared by the tournaments; +6 opens the replay menu's career
    /// branch with the label, +8 has no reader found.
    pub career_continue: bool,
    pub flag8: bool,
    pub look_for_racers: bool,
    pub restart: bool,
    pub restart_tournament: bool,
    pub replay: bool,
    pub quit_run: bool,
    pub garage: bool,
    pub menus: bool,
    pub replay_ready: bool,
}

impl Default for RaceFlags {
    fn default() -> Self {
        RaceFlags { label: None, career_continue: false, flag8: true, look_for_racers: true, restart: true, restart_tournament: false, replay: true, quit_run: false, garage: true, menus: true, replay_ready: true }
    }
}

/// What FUN_00358BF0 tests, for one offline player with the pause state 2.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    /// The session's race type (DAT_00619B10 +0x18, `race::RACE_TYPES`).
    pub race_type: usize,
    /// Career (DAT_00619B00 == 2).
    pub career: bool,
    /// Started from the race editor (DAT_00616467).
    pub editor: bool,
    /// An editor session (session +0x48 with +0x50 < 2).
    pub editor_session: bool,
    /// The race is over (front end +0xE9).
    pub race_over: bool,
    /// The race state DAT_00619DB8 +4.
    pub race_state: i32,
    pub flags: RaceFlags,
}

/// FUN_00358BF0's list for one offline player while paused (state 2).
pub fn items(c: &Context) -> Vec<Item> {
    let cruise = matches!(c.race_type, 0 | 1 | 3);
    let mut v = Vec::new();
    let mut push = |label: &'static str, action| v.push(Item { label: label.into(), action, value: false });
    if !c.race_over {
        push(if cruise { "ContinueCruise" } else { "ContinueRace" }, Action::Continue);
    }
    if c.flags.quit_run {
        push("QuitThisRun", Action::QuitRun);
    } else if c.flags.restart {
        push(if cruise { "RestartCruise" } else { "RestartRace" }, Action::Restart);
    }
    if c.flags.restart_tournament {
        push("RestartTournament", Action::RestartTournament);
    }
    if !c.career && !c.editor && c.race_type != 0 {
        push("NextRace", Action::NextRace);
    }
    if c.flags.replay && c.flags.replay_ready && !c.editor && c.race_state > 3 {
        push("InstantReplay", Action::Replay);
    }
    if c.career && !matches!(c.race_type, 1 | 3) && c.flags.look_for_racers {
        push("LookForOtherRaces", Action::LookForRacers);
    }
    push("CM_Options", Action::Options);
    if !c.career {
        push("CM_ChangeVehicle", Action::ChangeVehicle);
    } else if c.flags.garage {
        push("SD_Garage", Action::Garage);
    }
    if c.editor_session {
        push("GE_EXIT_TO_RE", Action::RaceEditor);
    }
    if !c.editor && c.flags.menus {
        push("GE_EXIT_TO_MC3FE", Action::Menus);
    }
    v
}

/// Next Race (MenuPause FUN_00358418 with argument 1, offline and not an editor session): the session's race list
/// (the city's `.loc` order, `(race type, laps)` per race) is walked by FUN_0033D6F8 from the race after `current`
/// in steps of `dir` for a race of the current type (`cp_ordered` (7) also keeps one lap or several, the record's
/// +0x10 == 1), of a type FUN_0033D9A0 allows (not 1-3 or 15; 18 and 21 only while DAT_00617AE0 is 0) and
/// available (FUN_004D43B0). A `bomb_tag` (15) race looks for `capture_the_flag` (10). When the walk comes back to
/// its start the race after `current` is loaded whatever its type (the walk's result is not checked). `None` for
/// an empty list.
pub fn next_race(races: &[(usize, i32)], current: usize, dir: i32, available: impl Fn(usize) -> bool) -> Option<usize> {
    let n = races.len() as i32;
    let &(cur_type, cur_laps) = races.get(current)?;
    let wrap = |i: i32| if n == 1 { 0 } else { i.rem_euclid(n) as usize };
    let want = if cur_type == 15 { 10 } else { cur_type };
    let one_lap = cur_laps == 1;
    // DAT_00617AE0, a front-end mode the front-end screens set to 1 / 2: its initial 0 here (GU-68).
    let front_end_mode = 0;
    let allowed = |t: usize| match t {
        1..=3 | 15 => false,
        18 | 21 => front_end_mode == 0,
        _ => true,
    };
    let start = wrap(current as i32 + dir);
    let mut u = start;
    loop {
        let (t, laps) = races[u];
        if allowed(t) && t == want && !(t == 7 && (laps == 1) != one_lap) && available(u) {
            return Some(u);
        }
        u = wrap(u as i32 + dir);
        if u == start {
            return Some(start);
        }
    }
}

/// The list's layout and colours: `pausemenulist.ui` (the list tune FUN_0058ADA0 + FUN_0033FD70), with MenuSimple's
/// `menupause.ui` position, zoom, row height and vertical offset applied on activation (FUN_00380018).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Frame pixels (512x448).
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
    pub row: f32,
    /// `VertOffset`: the text columns' OffsetY (FUN_0033FCD8).
    pub vert_offset: f32,
    /// `HilightYOffset` (+0x42E).
    pub highlight_y: f32,
    /// `BoundingBoxHeight` (+0x5C).
    pub bbox: f32,
    /// The text column: column 2 (`Column_2.Width`; columns 0, 1 are images of width 0, so it starts at x).
    pub width: f32,
    /// `Column_2.AlignmentH` (0 centre, 1 left, 2 right).
    pub align: i32,
    /// `Reg Color` (+0x3E0, the list colour slot 0) and `Cursor Color` (+0x3F0, slot 1).
    pub reg: [f32; 4],
    pub cursor: [f32; 4],
    pub pulse_speed: f32,
    pub pulse_min: f32,
    /// `UpDownAnimLengthMin`: a single press counts 10 lines (+0x3BC), past `NumLinesToMaxUpDownSpeed`, so the
    /// move takes the minimum length (FUN_005889C8).
    pub move_len: f32,
    /// `UpArrowXOffset` / `UpArrowYOffset` and `DownArrow…`: the scroll arrows, from the list's position.
    pub arrows: [[f32; 2]; 2],
}

pub fn vec4(t: &Tune, key: &str, default: [f32; 4]) -> [f32; 4] {
    match t.get(key) {
        Some([a, b, c, d, ..]) => [a.parse().unwrap_or(default[0]), b.parse().unwrap_or(default[1]), c.parse().unwrap_or(default[2]), d.parse().unwrap_or(default[3])],
        _ => default,
    }
}

/// A list's arrow offsets; its keys start with `prefix`. FUN_005864B0's defaults are 0.
pub fn arrow_offsets(t: &Tune, prefix: &str) -> [[f32; 2]; 2] {
    ["Up", "Down"].map(|a| ["X", "Y"].map(|c| t.f32(&format!("{prefix}{a}Arrow{c}Offset"), 0.0).trunc()))
}

impl Style {
    pub fn from_tunes(list: &Tune, menu: &Tune) -> Style {
        // The constructor defaults (FUN_0033F550 / FUN_0037F5A8) stand where a tune lacks a value.
        Style {
            x: menu.f32("ScreenX", 0.0),
            y: menu.f32("ScreenY", 0.0),
            zoom: menu.f32("TextZoom", 1.0),
            row: menu.f32("RowHeight", 22.0),
            vert_offset: menu.f32("VertOffset", 0.0),
            highlight_y: menu.f32("HilightYOffset", 0.0),
            bbox: list.f32("BoundingBoxHeight", 0.0),
            width: list.f32("Column_2.Width", 0.0),
            align: list.f32("Column_2.AlignmentH", 1.0) as i32,
            reg: vec4(list, "RegColor", [0.8, 0.5, 0.12, 1.0]),
            cursor: vec4(list, "CursorColor", [0.8, 0.8, 0.8, 1.0]),
            pulse_speed: list.f32("CursorPulseSpeed", 0.0),
            pulse_min: list.f32("CursorMinPulseValue", 0.0),
            move_len: list.f32("UpDownAnimLengthMin", 0.0),
            arrows: arrow_offsets(list, ""),
        }
    }
}

/// One item's text as FUN_00340A78 draws it (FUN_002BC8A0): the box origin, the x / y zoom and the colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub text: String,
    /// The first cell's width: its column's, or the summed widths of the columns it spans (`PauseMenu::spans`).
    pub width: f32,
    pub x: f32,
    pub y: f32,
    pub zoom_x: f32,
    pub zoom_y: f32,
    pub color: [f32; 4],
}

/// The flash screen's height over the frame's (FUN_0033F6D8: 480 / DAT_0070E514).
const SCREEN_RATIO: f32 = 480.0 / crate::hud::FRAME_H;

/// The list's cursor sounds, queued by [`PauseMenu::up`] / [`PauseMenu::down`] for the app to play (FUN_00589050: a
/// move stops and replays list +0x3A0, common.txt entry 52 `kAudSfx_SelectUp` UI_NAV1_UP, or +0x3A4, entry 46
/// `kAudSfx_SelectDown` UI_NAV2_DOWN; a move that goes nowhere only queries the error object +0x3B0, vt+0x50
/// FUN_005CCE70, which plays nothing).
static SOUNDS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

pub const SOUND_UP: &str = "UI_NAV1_UP";
pub const SOUND_DOWN: &str = "UI_NAV2_DOWN";
/// MenuSimple's value sounds (+0x104 / +0x108, vt+0xF4 / vt+0xF8 FUN_0037FA50 / FUN_0037FAB0): entry 48
/// `kAudSfx_SelectLeft` UI_NAV3_LEFT and entry 50 `kAudSfx_SelectRight` UI_NAV4_RIGHT.
pub const SOUND_LEFT: &str = "UI_NAV3_LEFT";
pub const SOUND_RIGHT: &str = "UI_NAV4_RIGHT";

/// The cursor sounds since the last call.
pub fn take_sounds() -> Vec<&'static str> {
    SOUNDS.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default()
}

pub fn queue_sound(name: &'static str) {
    if let Ok(mut s) = SOUNDS.lock() {
        s.push(name);
    }
}

pub struct PauseMenu {
    pub style: Style,
    pub items: Vec<Item>,
    pub selected: usize,
    /// The previous selection (+0x300 per group, copied from the selection +0x2D0 by FUN_0058B370 before each move;
    /// 0 after the list reset).
    previous: usize,
    /// Per-row zoom (+0x428): the selected row grows by 0.01 a frame up to 1.07 · zoom, the others shrink back.
    zoom: Vec<f32>,
    /// Seconds since the menu opened (the clock FUN_0041EBA8 for the pulse and the move animation).
    time: f32,
    move_start: Option<f32>,
    frames: f32,
    /// A second text column (MenuCtrlConfig's list, `ControllerConfigList` column 3): its x from the list's x; a label
    /// label with a tab (`TAB`) draws its second part there. 0 for the one-column lists.
    pub value_x: f32,
    /// The pad's own screen: its buttons keep their names while the keyboard is in use (PC-only, `prompts`).
    pub pad_names: bool,
    /// More text columns (the stats lists' columns 2 and 4): each (x from the list's x, width, `AlignmentH`); a
    /// label's tab-separated parts after the first go to them in order. Empty for the other lists.
    pub columns: Vec<(f32, f32, i32)>,
    /// The list's +0x431: a message box's list (FUN_003657D0), whose movie `offSetY` is (y + `HilightYOffset`) ·
    /// 480 / 448 rather than y + `HilightYOffset` − 20.
    pub message_box: bool,
    /// The first row shown while the mouse picked the selection (a port addition, U-09): the centred list would
    /// otherwise scroll the hovered row to the middle and move another row under the cursor. Cleared by the keys.
    pinned: Option<usize>,
    /// The list's +0x420 / +0x424: while set, each update (FUN_0033FE60) puts this alpha into Cursor Color's
    /// (+0x3FC). MenuCtrlConfig sets 0.3 while it waits for an input (`dim`).
    dim: Option<f32>,
    /// The list's +0x42C: FUN_0033F6C0 sets 20 and each update counts it down, drawing colour slot 1 (Cursor Color)
    /// as (0.8, 0.3, 0.3, 0.9) meanwhile: a refused input's flash (`flash`).
    flash: u8,
    /// The last move's direction (+0x368: 1 up, 2 down), the sign of the scroll slide.
    down_move: bool,
    /// Per row, a colour in place of Cursor Color (FUN_003401A8 while the results screen MenuResults is active, its
    /// +0x44 bit 0: by its row byte +0x22E[row], 4 (1, 0.68, 0, 1) a local player's row, 2 (0.3, 0.5, 0.95, 1)
    /// the blue team's heading, 1 (0.8, 0.3, 0.19, 1) the red team's). Empty for the other lists.
    pub row_colors: Vec<Option<[f32; 4]>>,
    /// Per row, the columns its first cell spans (the cell's byte +4, FUN_005885E8; the row draw FUN_00589858 sums
    /// the widths of the columns it covers). Empty (or 1) for one column.
    pub spans: Vec<u8>,
}

/// FUN_003401A8's results-screen row colours by the row byte (MenuResults +0x22E[row]).
pub fn results_row_color(kind: u8) -> Option<[f32; 4]> {
    match kind {
        4 => Some([1.0, 0.68, 0.0, 1.0]),
        2 => Some([0.3, 0.5, 0.95, 1.0]),
        1 => Some([0.8, 0.3, 0.19, 1.0]),
        _ => None,
    }
}

/// FUN_0033FE60's colour slot 1 while the list's +0x42C counts down.
const FLASH_COLOR: [f32; 4] = [0.8, 0.3, 0.3, 0.9];

impl PauseMenu {
    pub fn new(style: Style, items: Vec<Item>) -> PauseMenu {
        let zoom = vec![style.zoom; items.len()];
        PauseMenu { style, items, selected: 0, previous: 0, zoom, time: 0.0, move_start: None, frames: 0.0, value_x: 0.0, pad_names: false, columns: Vec::new(), message_box: false, pinned: None, dim: None, flash: 0, down_move: false, row_colors: Vec::new(), spans: Vec::new() }
    }

    /// The rows replaced in place (the list rebuilt, as FUN_00383140), the selection kept within them.
    pub fn set_items(&mut self, items: Vec<Item>) {
        self.zoom.resize(items.len(), self.style.zoom);
        self.selected = self.selected.min(items.len().saturating_sub(1));
        self.items = items;
        self.pinned = None;
    }

    /// The first selectable row (FUN_005880E0 at activation).
    pub fn select_first(&mut self) {
        if let Some(i) = self.items.iter().position(|i| i.action != Action::Header) {
            self.selected = i;
            self.previous = i;
        }
    }

    /// The selectable rows' count (FUN_005889C8 moves only with two or more).
    fn selectable(&self) -> usize {
        self.items.iter().filter(|i| i.action != Action::Header).count()
    }

    /// The rows shown (FUN_0058A1B0, centred list +0x375): (BoundingBoxHeight + 6) / RowHeight rows from
    /// clamp(selection − n / 2, 0, count − n); all of them without a bounding box.
    pub fn visible(&self) -> std::ops::Range<usize> {
        let s = &self.style;
        let count = self.items.len();
        if s.bbox <= 0.0 || s.row <= 0.0 {
            return 0..count;
        }
        let n = ((s.bbox as i32 + 6) / s.row as i32).max(0) as usize;
        if count <= n {
            return 0..count;
        }
        if let Some(first) = self.pinned.filter(|&f| f + n <= count && (f..f + n).contains(&self.selected)) {
            return first..first + n;
        }
        let first = (self.selected as i32 - n as i32 / 2).clamp(0, (count - n) as i32) as usize;
        first..(first + n).min(count)
    }

    /// POPUP_UP / POPUP_DOWN: the centred list wraps (+0x376), so any non-empty list plays the move sound (a single
    /// item counts as moved, FUN_00589050).
    pub fn up(&mut self) {
        self.pinned = None;
        if !self.items.is_empty() {
            queue_sound(SOUND_UP);
        }
        if self.items.len() > 1 && self.selectable() > 1 {
            self.previous = self.selected;
            loop {
                self.selected = (self.selected + self.items.len() - 1) % self.items.len();
                if self.items[self.selected].action != Action::Header {
                    break;
                }
            }
            self.move_start = Some(self.time);
            self.down_move = false;
        }
    }

    /// The selectable row under the frame point (`fx`, `fy`) in 512 × 448 frame pixels, for the PC mouse (a port
    /// addition, U-09): a row spans `row` down from its text top ([`PauseMenu::rows`]) and the list's column
    /// [x, x + width] (any x when the width is untuned); headers do not count.
    pub fn row_at(&self, fx: f32, fy: f32) -> Option<usize> {
        let s = &self.style;
        if s.row <= 0.0 || (s.width > 0.0 && !(s.x..s.x + s.width).contains(&fx)) {
            return None;
        }
        let shown = self.visible();
        let first = shown.start;
        shown.into_iter().find(|&i| {
            let y = s.y + (i - first) as f32 * s.row + s.vert_offset;
            (y..y + s.row).contains(&fy) && self.items[i].action != Action::Header
        })
    }

    /// The frame point (512 × 448 pixels) in the middle of row `i` (`side` −1 / 1: a quarter of the column width left /
    /// right of its middle), the inverse of [`PauseMenu::row_at`], for scripted input (`--input-script`).
    pub fn row_point(&self, i: usize, side: i32) -> Option<(f32, f32)> {
        let s = &self.style;
        let shown = self.visible();
        if s.row <= 0.0 || !shown.contains(&i) {
            return None;
        }
        let y = s.y + (i - shown.start) as f32 * s.row + s.vert_offset + s.row * 0.5;
        let x = if s.width > 0.0 { s.x + s.width * (0.5 + 0.25 * side as f32) } else { crate::hud::FRAME_W * 0.5 };
        Some((x, y))
    }

    /// A left click's side on value row `i` (PC only; the PS2 has no pointer): −1 left of the text column's middle,
    /// 1 right of it, as POPUP_LEFT / POPUP_RIGHT; 0 for a row that is not a value row or a list without a column
    /// width.
    pub fn click_side(&self, i: usize, fx: f32) -> i32 {
        let s = &self.style;
        match self.items.get(i) {
            Some(it) if it.value && s.width > 0.0 => if fx < s.x + s.width * 0.5 { -1 } else { 1 },
            _ => 0,
        }
    }

    /// Moves the selection to row `i` with the cursor sound and slide up / down give (the mouse's hover).
    pub fn select(&mut self, i: usize) {
        if i == self.selected || self.items.get(i).is_none_or(|it| it.action == Action::Header) {
            return;
        }
        queue_sound(if i < self.selected { SOUND_UP } else { SOUND_DOWN });
        self.pinned = Some(self.visible().start);
        self.previous = self.selected;
        self.selected = i;
        self.move_start = Some(self.time);
    }

    pub fn down(&mut self) {
        self.pinned = None;
        if !self.items.is_empty() {
            queue_sound(SOUND_DOWN);
        }
        if self.items.len() > 1 && self.selectable() > 1 {
            self.previous = self.selected;
            loop {
                self.selected = (self.selected + 1) % self.items.len();
                if self.items[self.selected].action != Action::Header {
                    break;
                }
            }
            self.move_start = Some(self.time);
            self.down_move = true;
        }
    }

    /// MenuSimple's left / right (FUN_003802C0, events −0x3FFFF444 / −0x3FFFF443): on a value item (flag 2) the
    /// item's step runs and the left / right sound plays, whatever the step does; `true` when it is a value item.
    pub fn side(&self, dir: i32) -> bool {
        let value = dir != 0 && self.items.get(self.selected).is_some_and(|i| i.value);
        if value {
            queue_sound(if dir < 0 { SOUND_LEFT } else { SOUND_RIGHT });
        }
        value
    }

    pub fn action(&self) -> Option<Action> {
        self.items.get(self.selected).map(|i| i.action)
    }

    /// MenuCtrlConfig's capture (FUN_00381FC8 on cross): +0x420 set, Reg Color's and Cursor Color's alphas 1 and
    /// +0x424 0.3, so the list draws at alpha 0.3 while it waits. `false` is FUN_003834B0's start (an input taken):
    /// +0x420 clear and both alphas (and +0x424) 1.
    pub fn dim(&mut self, on: bool) {
        self.style.reg[3] = 1.0;
        self.style.cursor[3] = 1.0;
        self.dim = on.then_some(0.3);
    }

    /// FUN_0033F6C0: the list's error flash, 20 updates.
    pub fn flash(&mut self) {
        self.flash = 20;
    }

    /// Colour slot 1 as FUN_0033FE60 sets it: the flash colour while +0x42C runs, else Cursor Color with +0x424's
    /// alpha while +0x420 is set.
    fn slot1(&self) -> [f32; 4] {
        if self.flash > 0 {
            return FLASH_COLOR;
        }
        let mut c = self.style.cursor;
        if let Some(a) = self.dim {
            c[3] = a;
        }
        c
    }

    /// The per-row zoom runs once per draw, the game's fixed 1/60 s frame (DAT_00618E20); so does the flash count.
    pub fn step(&mut self, dt: f32) {
        self.time += dt;
        self.frames += dt * 60.0;
        while self.frames >= 1.0 {
            self.frames -= 1.0;
            self.flash = self.flash.saturating_sub(1);
            for (i, z) in self.zoom.iter_mut().enumerate() {
                if i == self.selected {
                    if *z < self.style.zoom * 1.07 {
                        *z += 0.01;
                    }
                } else if self.style.zoom < *z {
                    *z -= 0.01;
                }
            }
        }
    }

    /// The selected row's colour: Cursor Color + (Reg Color − Cursor Color) · move · pulse (FUN_003401A8), the pulse
    /// min + (1 − min) · |sin(clock · speed)| (FUN_00587418); the previous selection fades back by 1 − move (no
    /// pulse; FUN_00587418 passes move and pulse as the row draw's f14 / f15, which FUN_00340A78 hands on as
    /// FUN_003401A8's f12 / f13); other rows take Cursor Color.
    fn color(&self, i: usize) -> [f32; 4] {
        let s = &self.style;
        let cursor = self.row_colors.get(i).copied().flatten().unwrap_or_else(|| self.slot1());
        let moved = match self.move_start {
            Some(t0) if s.move_len > 0.0 => ((self.time - t0) / s.move_len).clamp(0.0, 1.0),
            _ => 1.0,
        };
        if i != self.selected {
            if i == self.previous {
                return std::array::from_fn(|k| cursor[k] + (s.reg[k] - cursor[k]) * (1.0 - moved));
            }
            return cursor;
        }
        let pulse = s.pulse_min + (1.0 - s.pulse_min) * (self.time * s.pulse_speed).sin().abs();
        let t = moved * pulse;
        std::array::from_fn(|k| cursor[k] + (s.reg[k] - cursor[k]) * t)
    }

    /// The rows the draw lays out (FUN_00589858 through FUN_0058A3B8 → FUN_0058A1B0) and the y of the first: the
    /// window, one more row above it when the selection is not the first row and the window does not start at 0, one
    /// more below when the selection is not the last row and the window does not reach the end (the scissor,
    /// [`PauseMenu::clip`], hides them), and the top moved by the scroll slide +0x38C (FUN_00587418: RowHeight ·
    /// (1 − move), up negative, down positive) while the window really moves: not when the selection's centring was
    /// clamped, nor at the top with a downward (or no) slide or at the end with an upward one.
    fn drawn(&self) -> (std::ops::Range<usize>, f32) {
        let s = &self.style;
        let shown = self.visible();
        let count = self.items.len();
        if s.bbox <= 0.0 || s.row <= 0.0 || shown.is_empty() {
            return (shown, s.y);
        }
        let n = ((s.bbox as i32 + 6) / s.row as i32).max(0);
        let (mut first, mut last) = (shown.start, shown.end - 1);
        let mut y = s.y;
        let moved = match self.move_start {
            Some(t0) if s.move_len > 0.0 => ((self.time - t0) / s.move_len).clamp(0.0, 1.0),
            _ => 1.0,
        };
        let slide = s.row * (1.0 - moved) * if self.down_move { 1.0 } else { -1.0 };
        let centred = self.selected as i32 - n / 2;
        if (count as i32) > n
            && self.pinned.is_none()
            && centred == first as i32
            && !(first == 0 && slide >= 0.0)
            && !(last == count - 1 && slide <= 0.0)
        {
            y += slide.trunc();
        }
        if self.selected != 0 && first > 0 {
            first -= 1;
            y -= s.row;
        }
        if self.selected != count - 1 && last < count - 1 {
            last += 1;
        }
        (first..last + 1, y)
    }

    /// FUN_0058AB58: where the 32 x 32 scroll arrows stand (`ui_arrowup`, `ui_arrowdown`) while rows are hidden above
    /// / below. The game takes a hidden one away 0.1 s later (FUN_0058B5B0), without a fade.
    pub fn arrows(&self) -> [Option<[f32; 2]>; 2] {
        let (shown, s) = (self.visible(), &self.style);
        let at = |on: bool, [x, y]: [f32; 2]| on.then_some([s.x + x, s.y + y]);
        [at(0 < shown.start, s.arrows[0]), at(shown.end < self.items.len(), s.arrows[1])]
    }

    /// The draw's scissor (FUN_00589858 → FUN_00530F30): frame y from the list's y down BoundingBoxHeight; None
    /// without a bounding box.
    pub fn clip(&self) -> Option<(f32, f32)> {
        let s = &self.style;
        (s.bbox > 0.0).then_some((s.y, s.y + s.bbox))
    }

    /// The rows, top-down from the list's y, each in the text column; a label wider than the column is squeezed to it
    /// (column byte +0x10, FUN_002BD9F0's measure). `measure` gives a label's width at a zoom.
    pub fn rows(&self, label: impl Fn(&str) -> String, measure: impl Fn(&str, f32) -> f32) -> Vec<Row> {
        let s = &self.style;
        let (shown, top) = self.drawn();
        let first = shown.start;
        self.items[shown.clone()]
            .iter()
            .zip(shown)
            .map(|(item, i)| {
                let text = label(&item.label);
                let zoom = self.zoom[i];
                // A two-column label is measured by its first column.
                let w = measure(text.split(TAB).next().unwrap_or(""), zoom);
                let span = self.spans.get(i).copied().unwrap_or(1).max(1) as usize;
                let width = s.width + self.columns.iter().take(span - 1).map(|c| c.1).sum::<f32>();
                let zoom_x = if w > width && width > 0.0 { zoom * (width / w) } else { zoom };
                Row { text, width, x: s.x, y: top + (i - first) as f32 * s.row + s.vert_offset, zoom_x, zoom_y: zoom, color: self.color(i) }
            })
            .collect()
    }

    /// The `_global` values the game sets on `pause.swf` each frame: FUN_0033F6D8 (colours, line height, highlight
    /// offset, the menu box) and FUN_00340A78 (the selection); `race_state` 9 skips the geometry.
    pub fn globals(&self, race_state: i32) -> Vec<(&'static str, Value)> {
        let s = &self.style;
        let n = self.items.len() as f32;
        let mut g = vec![
            ("colorBase", Value::Int(0x801E_4680u32 as i32)),
            ("colorRim", Value::Int(0x80E4_E4E4u32 as i32)),
            ("colorMenuHighlight", Value::Int(0x80FF_B000u32 as i32)),
            ("colorTitle", Value::Int(0x80FF_B000u32 as i32)),
        ];
        if race_state != 9 {
            g.push(("menuLineHeight", Value::Float(s.row * SCREEN_RATIO)));
            g.push(("highlightOffsetY", Value::Float((s.highlight_y + 6.0) * SCREEN_RATIO + 1.0)));
            g.push(("offSetX", Value::Float(s.x - 20.0)));
            g.push(("targetMenuWidth", Value::Float(640.0)));
            g.push(("offSetY", Value::Float(s.y * SCREEN_RATIO)));
            g.push(("targetMenuHeight", Value::Float((n * s.row).min(s.bbox))));
        }
        // Every row is visible, so the first shown is 0 and curSelection is the selection itself.
        g.push(("actualselection", Value::Int(self.selected as i32)));
        g.push(("showArrows", Value::Int(self.items.get(self.selected).is_some_and(|i| i.value) as i32)));
        g.push(("curSelection", Value::Int(self.selected as i32)));
        g
    }
}

impl PauseMenu {
    /// The front end's share of FUN_0033F6D8 / FUN_00340A78 (the pause state is 7, so the values go to the front-end
    /// movie DAT_00617980 +0x6B4, here `bg_main.swf`): `offSetX` the list x (+0x4C), `offSetY` y + `HilightYOffset`
    /// − 20 (the list's +0x431 is 0: only the message box's lists set it, FUN_003657D0), `lineheight` RowHeight ·
    /// 480 / 448, `scrollable` whether the selected item is a slider (kind 2), `currentselection` and
    /// `actualselection` the selection (every row shown). The colours FUN_0033F6D8 also sets go to the pause wrapper.
    pub fn frontend_globals(&self) -> Vec<(&'static str, Value)> {
        let s = &self.style;
        vec![
            ("offSetX", Value::Int(s.x as i32)),
            ("offSetY", Value::Int(if self.message_box { ((s.y + s.highlight_y) * SCREEN_RATIO) as i32 } else { s.y as i32 + s.highlight_y as i32 - 20 })),
            ("lineheight", Value::Float(s.row * SCREEN_RATIO)),
            ("scrollable", Value::Int(self.items.get(self.selected).is_some_and(|i| i.value) as i32)),
            ("currentselection", Value::Int(self.selected as i32)),
            ("actualselection", Value::Int(self.selected as i32)),
        ]
    }
}

/// Whether start opens the pause (FUN_003EA310, not paused): race states 3 (countdown) to 5 only, so neither before the
/// countdown nor once the race is over. `None` without a race clock (the free roam's running state).
pub fn start_opens(race_state: Option<u8>) -> bool {
    race_state.is_none_or(|s| (3..6).contains(&s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_pauses_from_the_countdown_to_the_finish() {
        let open: Vec<u8> = (0..=11).filter(|&s| start_opens(Some(s))).collect();
        assert_eq!(open, [3, 4, 5]);
        assert!(start_opens(None));
    }

    fn labels(c: &Context) -> Vec<String> {
        items(c).iter().map(|i| i.label.to_string()).collect()
    }

    #[test]
    fn next_race_keeps_the_type_and_lap_kind() {
        // ordered 1 lap, tag, circuit 3 laps, ordered 1 lap, frenzy.
        let r = [(7, 1), (13, 1), (7, 3), (7, 1), (18, 1)];
        assert_eq!(next_race(&r, 0, 1, |_| true), Some(3));
        assert_eq!(next_race(&r, 3, 1, |_| true), Some(0));
        // Only one circuit: the walk comes back to itself.
        assert_eq!(next_race(&r, 2, 1, |_| true), Some(2));
        assert_eq!(next_race(&r, 4, 1, |_| true), Some(4));
        // Nothing available: the race after the current one.
        assert_eq!(next_race(&r, 0, 1, |_| false), Some(1));
        // A cruise type is never matched.
        assert_eq!(next_race(&[(2, 1), (2, 1)], 0, 1, |_| true), Some(1));
        assert_eq!(next_race(&[], 0, 1, |_| true), None);
    }

    #[test]
    fn single_race_items_follow_the_flags() {
        let c = Context { race_type: 2, race_state: 4, ..Default::default() };
        assert_eq!(labels(&c), ["ContinueRace", "RestartRace", "NextRace", "InstantReplay", "CM_Options", "CM_ChangeVehicle", "GE_EXIT_TO_MC3FE"]);
        // Before the start (state 3) there is no replay; a cruise (type 0) has no next race.
        let c = Context { race_type: 0, race_state: 3, ..Default::default() };
        assert_eq!(labels(&c), ["ContinueCruise", "RestartCruise", "CM_Options", "CM_ChangeVehicle", "GE_EXIT_TO_MC3FE"]);
        // Career: the garage instead of the vehicle change, other racers for race types other than 1 / 3.
        let c = Context { race_type: 2, career: true, race_over: true, race_state: 5, flags: RaceFlags { quit_run: true, ..Default::default() }, ..Default::default() };
        assert_eq!(labels(&c), ["QuitThisRun", "InstantReplay", "LookForOtherRaces", "CM_Options", "SD_Garage", "GE_EXIT_TO_MC3FE"]);
    }

    #[test]
    fn centred_list_window_and_headers() {
        let item = |a| Item { label: "x".into(), value: false, action: a };
        let mut items = vec![item(Action::Header)];
        items.extend((0..20).map(|i| item(Action::CtrlAction(i))));
        let mut s = style();
        s.row = 20.0;
        s.bbox = 194.0;
        let mut m = PauseMenu::new(s, items);
        m.select_first();
        assert_eq!(m.selected, 1);
        // (194 + 6) / 20 = 10 rows, centred on the selection and clamped to the list.
        assert_eq!(m.visible(), 0..10);
        m.selected = 12;
        assert_eq!(m.visible(), 7..17);
        m.selected = 20;
        assert_eq!(m.visible(), 11..21);
        // Moving skips the header, wrapping past it.
        m.selected = 1;
        m.up();
        assert_eq!(m.selected, 20);
        m.down();
        assert_eq!(m.selected, 1);
        s.bbox = 0.0;
        assert_eq!(PauseMenu::new(s, vec![item(Action::Header); 3]).visible(), 0..3);
    }

    #[test]
    fn mouse_rows() {
        let item = |a| Item { label: "x".into(), value: false, action: a };
        // ScreenX 210, ScreenY 130, RowHeight 23, Column_2.Width 253: row i spans y 130 + 23i .. + 23, x 210 .. 463.
        let mut m = PauseMenu::new(style(), vec![item(Action::Header), item(Action::CtrlAction(0)), item(Action::CtrlAction(1))]);
        m.select_first();
        assert_eq!(m.row_at(300.0, 135.0), None); // the header
        assert_eq!(m.row_at(300.0, 160.0), Some(1));
        assert_eq!(m.row_at(462.0, 176.0), Some(2));
        assert_eq!(m.row_at(470.0, 176.0), None);
        assert_eq!(m.row_at(300.0, 199.5), None);
        // A value row's halves step it (210 + 253 / 2 = 336.5).
        assert_eq!(m.click_side(1, 300.0), 0);
        m.items[1].value = true;
        assert_eq!((m.click_side(1, 300.0), m.click_side(1, 337.0)), (-1, 1));
        m.select(2);
        assert_eq!((m.selected, m.previous), (2, 1));
        m.select(0);
        assert_eq!(m.selected, 2);
    }

    /// The scrolled window draws a row past each end (hidden by the scissor) and slides one row over a move.
    #[test]
    fn scroll_slide_and_extra_rows() {
        let blank = || Item { label: "x".into(), value: false, action: Action::Blank };
        // BoundingBoxHeight 280, RowHeight 23: (280 + 6) / 23 = 12 rows from y 130; the scissor 130..410.
        let mut m = PauseMenu::new(style(), (0..30).map(|_| blank()).collect());
        assert_eq!(m.clip(), Some((130.0, 410.0)));
        assert_eq!(m.drawn(), (0..13, 130.0));
        for _ in 0..7 {
            m.down();
        }
        // Selection 7: the window starts at 1 and has just moved, so its rows start a row lower (where they were),
        // with row 0 above them.
        assert_eq!(m.drawn(), (0..14, 130.0));
        m.step(0.13);
        assert_eq!(m.drawn(), (0..14, 107.0));
        // Moving up at the top of the list (the window clamped at 0) does not slide.
        for _ in 0..7 {
            m.up();
        }
        assert_eq!(m.drawn(), (0..13, 130.0));
    }

    /// A row the mouse picks keeps the centred list where it was, so the cursor stays over that row; the keys
    /// centre it again.
    #[test]
    fn mouse_pins_the_scroll() {
        let item = || Item { label: "x".into(), value: false, action: Action::CtrlAction(0) };
        // BoundingBoxHeight 280, RowHeight 23: (280 + 6) / 23 = 12 rows of 20.
        let mut m = PauseMenu::new(style(), (0..20).map(|_| item()).collect());
        assert_eq!(m.visible(), 0..12);
        let (x, y) = m.row_point(10, 0).unwrap();
        assert_eq!(m.row_at(x, y), Some(10));
        m.select(10);
        assert_eq!(m.visible(), 0..12);
        assert_eq!(m.row_at(x, y), Some(10));
        m.down();
        assert_eq!((m.selected, m.visible()), (11, 5..17));
    }

    #[test]
    fn scroll_arrows_stand_where_rows_are_hidden() {
        let list = Tune::parse("type: a\nui {\n  BoundingBoxHeight 60\n  UpArrowXOffset 234\n  UpArrowYOffset -19\n  DownArrowXOffset 234\n  DownArrowYOffset 243\n}\n");
        let menu = Tune::parse("type: a\nui {\n  ScreenX 10\n  ScreenY 100\n  RowHeight 20\n}\n");
        let mut m = PauseMenu::new(Style::from_tunes(&list, &menu), vec![Item { label: "x".into(), value: false, action: Action::Header }; 5]);
        let (up, down) = (Some([244.0, 81.0]), Some([244.0, 343.0]));
        assert_eq!(m.arrows(), [None, down]);
        m.selected = 2;
        assert_eq!(m.arrows(), [up, down]);
        m.selected = 4;
        assert_eq!(m.arrows(), [up, None]);
        m.items.truncate(3);
        m.selected = 0;
        assert_eq!(m.arrows(), [None; 2]);
    }

    fn style() -> Style {
        let list = Tune::parse("type: a\nui {\n  BoundingBoxHeight 280\n  Column_2.Width 253\n  Column_2.AlignmentH 0\n  RegColor 0.5 0.3 0.0 1.0\n  CursorColor 0.9 0.9 0.9 0.75\n  CursorPulseSpeed 0.75\n  CursorMinPulseValue 0.5\n  UpDownAnimLengthMin 0.13\n}\n");
        let menu = Tune::parse("type: a\nui {\n  ScreenX 210\n  ScreenY 130\n  TextZoom 0.72\n  RowHeight 23\n  VertOffset 0\n  HilightYOffset 0\n}\n");
        Style::from_tunes(&list, &menu)
    }

    /// MenuCtrlConfig's capture dims colour slot 1 to alpha 0.3 (both alphas 1 after it); a refused input flashes
    /// slot 1 red for 20 frames.
    #[test]
    fn capture_dim_and_flash() {
        let blank = || Item { label: "x".into(), value: false, action: Action::Blank };
        let mut m = PauseMenu::new(style(), vec![blank(), blank()]);
        assert_eq!(m.color(1), [0.9, 0.9, 0.9, 0.75]);
        m.dim(true);
        assert_eq!(m.color(1), [0.9, 0.9, 0.9, 0.3]);
        m.dim(false);
        assert_eq!(m.color(1), [0.9, 0.9, 0.9, 1.0]);
        m.flash();
        assert_eq!(m.color(1), FLASH_COLOR);
        m.step(19.5 / 60.0);
        assert_eq!(m.color(1), FLASH_COLOR);
        m.step(1.0 / 60.0);
        assert_eq!(m.color(1), [0.9, 0.9, 0.9, 1.0]);
    }

    #[test]
    fn cursor_sounds() {
        let mut m = PauseMenu::new(style(), vec![Item { label: "PM_Resume".into(), value: false, action: Action::Blank }]);
        m.up();
        m.down();
        assert!(!m.side(1));
        m.items[0].value = true;
        assert!(m.side(-1) && m.side(1) && !m.side(0));
        let s = take_sounds();
        assert!(s.contains(&SOUND_UP) && s.contains(&SOUND_DOWN) && s.contains(&SOUND_LEFT) && s.contains(&SOUND_RIGHT));
    }

    #[test]
    fn rows_wrap_pulse_and_squeeze() {
        let c = Context { race_type: 2, race_state: 4, ..Default::default() };
        let mut m = PauseMenu::new(style(), items(&c));
        m.up();
        assert_eq!(m.selected, m.items.len() - 1);
        m.down();
        assert_eq!(m.action(), Some(Action::Continue));
        // Just moved: the previous row (the last) still holds Reg Color and fades back to Cursor Color.
        let n = m.items.len();
        let rows = m.rows(|s| s.to_string(), |_, z| 100.0 * z);
        assert_eq!(rows[n - 1].color, [0.5, 0.3, 0.0, 1.0]);
        m.time += 0.13;
        let rows = m.rows(|s| s.to_string(), |_, z| 100.0 * z);
        assert_eq!(rows[n - 1].color, [0.9, 0.9, 0.9, 0.75]);
        // Settled at a sin peak: the full Reg Color; other rows Cursor Color.
        m.move_start = None;
        m.time = std::f32::consts::FRAC_PI_2 / 0.75;
        let rows = m.rows(|s| s.to_string(), |s, z| if s == "GE_EXIT_TO_MC3FE" { 400.0 * z } else { 100.0 * z });
        assert_eq!(rows[0].color, [0.5, 0.3, 0.0, 1.0]);
        assert_eq!(rows[1].color, [0.9, 0.9, 0.9, 0.75]);
        assert_eq!((rows[1].x, rows[1].y), (210.0, 153.0));
        let last = rows.last().unwrap();
        assert!((last.zoom_x - 0.72 * 253.0 / 288.0).abs() < 1e-5 && last.zoom_y == 0.72);
        // The selected row's zoom grows a hundredth a frame to 1.07 · zoom.
        m.step(1.0);
        assert!(m.zoom[0] >= 0.72 * 1.07 && m.zoom[0] < 0.72 * 1.07 + 0.01 && m.zoom[1] == 0.72);
    }

    #[test]
    fn globals_feed_the_movie() {
        let c = Context { race_type: 2, race_state: 4, ..Default::default() };
        let m = PauseMenu::new(style(), items(&c));
        let g: std::collections::HashMap<_, _> = m.globals(4).into_iter().collect();
        assert!(matches!(g["offSetX"], Value::Float(x) if x == 190.0));
        assert!(matches!(g["targetMenuHeight"], Value::Float(h) if h == 7.0 * 23.0));
        assert!(matches!(g["colorBase"], Value::Int(v) if v as u32 == 0x801E_4680));
        assert!(!m.globals(9).iter().any(|(k, _)| *k == "offSetY"));
    }
}

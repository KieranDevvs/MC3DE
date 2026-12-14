//! MC3DE engine entry point.
//!
//! ```text
//! Fly:    mc3 [scene] [--cam x,y,z,yaw,pitch]     scene: a .glb path or a name in the data folder
//!                                                 (default atlanta_midnight_clear)
//! Drive:  mc3 [city] --car <vp_name|car.glb> [--collision <collision.glb>] [--chase <car>_chase1.camtrackcs]
//! Settings: settings.json in the user config folder (settings.rs); options here override it.
//! Data:   [--data <dir>] engine data (default: MC3_DATA, else the nearest out/engine; see data.rs)
//!             [--spawn x,z,heading]
//! Common: [--backend vulkan|dx12|gl|metal] [--size 1280x720] [--msaa 1|4] [--render-scale 0.25..2] [--fxaa]
//!         [--shot out.png]
//!         [--simulate steps --throttle -1..1 --steer -1..1]   headless physics run (with --shot)
//!         [--script "secs:throttle:steer[:hsn[:stick_y]];..."] scripted controls for --simulate (h handbrake, s stunt, n nitro,
//!         g headlights)
//!         [--tune <dir>] tune folder (default <data>/../assets/tune)   [--switch city,time,weather] (with --shot)
//! Variant hotkeys: 1-4 city (Atlanta, Detroit, San Diego, Tokyo), T time of day, Y weather.
//! Audio: [--audio <dir>] (default <scene dir>/audio, from `mc3de audio`) [--mute]; M next track, N music on/off.
//! ```
//! Rendering interpolates the car and chase camera between physics steps (E-04).
//! F3 toggles the debug overlay (fps, car, audio; `--overlay` puts it in a --shot). Backquote opens the debug
//! console (console.rs: city / time / weather, tp, reset, music, overlay, help).
//! Fly controls: WASD move, Q/E down/up, hold right mouse to look, Shift fast, P prints the camera.
//! Drive controls: see `input.rs`; C toggles chase/fly camera; Esc quits. PAUSE (P, pad start) opens the pause menu
//! (arrows / Enter, pad d-pad / cross); `--pause` draws it into a --shot.

mod ability;
mod rider;
mod senseofspeed;
mod rewards_screen;
mod career;
mod cheats;
mod keyboard;
mod ai_driver;
mod avoid;
mod ai_route;
mod difficulty;
#[allow(dead_code)] // Run by the career race set-up (mediator vt+0x34), which waits for the career flow (X-13).
mod dyndiff;
mod cop;
mod frenzy;
mod lastman;
mod flash;
mod autocross;
mod corridor;
mod audio_mix;
mod audio_reverb;
mod camera;
mod cinematic;
mod wipeout;
mod camfx;
mod cutscene;
mod markers;
mod icons;
mod neon;
mod cityvis;
mod occlusion;
mod exhaust;
mod glow;
mod wheel_fx;
mod wheel_pose;
mod car_bones;
mod water;
mod tyre_tracks;
mod prerace;
mod recovery;
mod replay;
mod race;
mod racestats;
mod cruise;
mod hookman;
mod console;
mod carsim;
mod data;
mod chunks;
mod sparks;
mod debris;
mod settings;
mod spline;
#[allow(dead_code)] // Run by the career flow (X-13), which waits for the front end and the profile (X-15 / X-21).
mod kb;
#[allow(dead_code)] // Run by the career root (X-13), which waits for the front end and the profile (X-15 / X-21).
mod flow;
mod frontend;
mod stats;
mod statsscreen;
#[allow(dead_code)] // The career flow that runs the tasks waits for the front end (X-13 / X-15).
mod tasks;
#[allow(dead_code)] // Run by the career root (X-13), which waits for the front end and the profile (X-15 / X-21).
mod taskmgr;
#[allow(dead_code)] // Driven by the front end (X-15) and the race session (G-04 / G-05).
mod career_root;
mod careerstream;
mod userraces;
mod ps2save;
mod carconfig;
#[allow(dead_code)]
mod garage;
mod save;
#[allow(dead_code)]
mod mediator;
mod strings;
mod controlmap;
mod engine_sound;
mod font;
mod hud;
mod impact_sound;
mod input;
mod rumble;
mod lightrig;
mod loadscreen;
mod movie;
mod pause;
mod sound;
mod particlefog;
mod rain;
mod snow;
mod particles;
mod peds;
mod pickups;
mod powerups;
mod propglow;
mod props;
mod reflectors;
mod traffic;
mod traffic_body;
mod traffic_parts;
mod traffic_sound;
mod triggers;
mod trains;
mod vehicle;
mod wheel_sound;
mod worldlabel;

use anyhow::{Context, Result, bail};
use camera::{ChaseCamera, ChaseTune, FlyCamera, PovTune};
use glam::Vec3;
use mc3_assets::{Scene, tune::Tune};
use mc3_render::{ModelId, Renderer};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

/// The process start, the origin of the system clock (`hud::HudInput::system_clock`).
static BOOT: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
use vehicle::{Car, Controls, World};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const PHYSICS_DT: f32 = 1.0 / 60.0;

/// The frame step in a race (FUN_00433440 in the mode the app's vt+0x1C FUN_001A7288 sets for the game states, app
/// state 7 → FUN_001A71C8; DAT_00618E30 = 0, so no fixed step): the real frame time DAT_00618E54 clamped to
/// [DAT_00618E38, DAT_00618E34] = [1e−4, 1/25] (1/20 with two players, DAT_00619B14 +0x50 ≥ 2; read live at the front
/// end over PINE: 0 / 0.04 / 1e−4) and quantised to 1/65535 s (the replay-recorded u16, DAT_00618E4D set), then the
/// world step DAT_00618E20 = it × the time warp DAT_00618E50, clamped the same. Returns (real, world).
/// The replay director's level queries (`replay::Scene`) on the port's physics world, the player's chassis skipped
/// where the game skips the car (the game's object lists and type masks are not modelled: GU-122).
struct ReplayLevel<'a> {
    world: &'a World,
    car: rapier3d::prelude::RigidBodyHandle,
}

impl replay::Scene for ReplayLevel<'_> {
    fn sphere(&self, centre: Vec3, radius: f32, skip_car: bool) -> Option<(Vec3, f32)> {
        let skip = if skip_car { self.car } else { rapier3d::prelude::RigidBodyHandle::invalid() };
        self.world.sphere_hit(centre, radius, skip).then(|| self.world.sphere_contact(centre, radius, skip).unwrap_or((Vec3::Y, 0.0)))
    }
    fn sweep(&self, radius: f32, from: Vec3, to: Vec3) -> Option<f32> {
        self.world.sweep_sphere(from, to - from, radius, self.car)
    }
    fn segment(&self, from: Vec3, to: Vec3) -> bool {
        self.world.segment_hit(from, to, self.car)
    }
}

/// The player car as the replay director reads it (`replay::CarView`).
fn replay_car(w: &World, car: &Car) -> replay::CarView {
    let m = car.pose(w);
    let (lo, hi) = car.sim.as_ref().and_then(|s| s.tune.bound.as_ref()).map_or((Vec3::ZERO, Vec3::ZERO), |b| {
        b.vertices.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(*v)), hi.max(Vec3::from(*v))))
    });
    replay::CarView {
        pos: m.w_axis.truncate(),
        rows: [m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate()],
        speed: car.speed(w),
        steer: car.sim.as_ref().map_or(0.0, |s| s.inputs.steer),
        in_fluid: car.in_fluid,
        lean: car.arcade.as_ref().is_some_and(|a| a.lean_state != 0),
        bound_min: lo,
        bound_max: hi,
    }
}

fn game_step(frame: f32, warp: f32) -> (f32, f32) {
    const MIN: f32 = 1e-4;
    const MAX: f32 = 1.0 / 25.0;
    let real = ((frame.clamp(MIN, MAX) * 65535.0) as u32 & 0xFFFF) as f32 / 65535.0;
    (real, (real * warp).clamp(MIN, MAX))
}

/// What a frame through the replay recorder ends with (`Game::run_frame`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplayFrame {
    Continue,
    /// The stream ran out (FUN_004308B8 → 0).
    Exhausted,
    /// The last position check failed (FUN_001BEE40 → false).
    Desync,
}

#[derive(Clone)]
struct Args {
    scene: String,
    collision: Option<String>,
    car: Option<String>,
    chase: Option<String>,
    spawn: Option<(f32, f32, f32)>,
    /// `--garage`: the car at the city's garage spot with the garage's overview camera (`garage_view`).
    garage: bool,
    /// `--garage-view N`: with `--garage`, the camera at the end of a move to view N (`garage::VIEW_NAMES`).
    garage_view: Option<usize>,
    /// `--reset-point N`: start at reset point N of the city's `.reset` file instead of 0 ("Garage").
    reset_point: usize,
    backends: wgpu::Backends,
    camera: Option<FlyCamera>,
    shot: Option<String>,
    size: (u32, u32),
    simulate: u32,
    /// `--replay-check N`: record N frames of a headless drive through the replay recorder, reload the race and
    /// replay them, reporting the position checks (X-22, `replay_check`).
    replay_check: u32,
    /// Extra spawn height for physics tests (m).
    drop: f32,
    /// Scripted controls for --simulate: "seconds:throttle:steer[:flags]" segments separated by ";" (flags: h =
    /// handbrake, s = stunt). Throttle −1..1 (negative = brake).
    script: Option<String>,
    throttle: f32,
    steer: f32,
    tune: Option<String>,
    switch: Option<String>,
    audio: Option<String>,
    mute: bool,
    sound_check: Option<String>,
    data: Option<String>,
    /// `--vinyl N`: the car's vinyl (decal.pck index), drawn in its default colours (vinyl.md).
    vinyl: Option<usize>,
    /// `--carcfg NAME`: the customisation preset (`tune/vehicle/customdata/NAME.carcfg`, e.g. `vp_350z_04_8`) the car's
    /// vinyl comes from; default the car's stock `<vp>.carcfg`.
    carcfg: Option<String>,
    /// `--dent A`: dev check of the carpaint deformation, every damage zone's dent set to A (0..1) and queued for
    /// the vinyl's damage copy.
    dent: Option<f32>,
    settings: settings::Settings,
    overlay: bool,
    /// `--bench N`: after the shot, render N frames headless and report frame times (T-09).
    bench: u32,
    /// Movies to play before the game (`--movie a,b`, `--intro`), by name under `<data>/movies` or path.
    movies: Vec<String>,
    /// `--flash NAME` / `--flash-frames N` (with --shot): a front-end Flash movie played N steps (default 60).
    flash: Option<String>,
    flash_frames: u32,
    /// `--pause` (with --shot): the pause menu over the shot, its movie stepped --flash-frames times.
    pause: bool,
    /// `--main-menu` (with --shot): the front end's main menu (MenuModeSelect on `bg_main.swf`) stepped --flash-frames
    /// times, `--menu-select N` moves the selection down N times first.
    main_menu: bool,
    /// `--input-script "secs:action[:arg];…"`: scripted key / mouse events from the app's start through the window's
    /// handlers, for checking the windowed game (`ScriptEvent`).
    input_script: Vec<(f32, ScriptEvent)>,
    /// `--confirm` (with --main-menu): the selected item's MenuConfirm question over the menu (Quit Game with
    /// `--menu-select 5`).
    confirm: bool,
    /// `--options` (with --main-menu and --shot): the options screen MenuGeneral (screen 7) over the main menu.
    options: bool,
    /// `--audio-options` (with --main-menu --options and --shot): the audio options screen MenuAudio (screen 9).
    audio_options: bool,
    /// `--credits` (with --main-menu --options and --shot): MenuCredits (screen 0x42).
    credits: bool,
    /// `--ctrl-config` (with --main-menu --options and --shot): MenuCtrlConfig (screen 0x0C) over the saved map.
    ctrl_config: bool,
    /// `--hud-options` (with --main-menu --options and --shot): the HUD options screen MenuHud (screen 8).
    hud_options: bool,
    /// `--game-options` (with --main-menu --options and --shot): MenuGameOptions (screen 0x41).
    game_options: bool,
    /// `--camera-options` (with --main-menu --options and --shot): MenuCamera (screen 0x3C).
    camera_options: bool,
    /// `--language-select` (with --main-menu --options and --shot): MenuLanguage (screen 0x3B).
    language_select: bool,
    /// `--save-select` (with --shot): the save game select over the saves folder's profiles, as --main-menu.
    save_select: bool,
    /// `--manual-save` (with --main-menu --options --game-options and --shot): the save list (the save game select
    /// in save mode, `CM_ManualSave`); --menu-select N moves its selection, --confirm opens its overwrite box.
    manual_save: bool,
    /// `--name-keyboard TEXT` (with --shot): the save game select's name keyboard with TEXT typed (`_` stands for a
    /// space), as --save-select.
    name_keyboard: Option<String>,
    /// `--cheat-codes TEXT` (with --main-menu --options and --shot): MenuCheats (screen 0x32) with TEXT typed and,
    /// when not empty, accepted (`_` types a space). `R2:TEXT` types TEXT and opens the R2 hotkey column instead.
    cheat_codes: Option<String>,
    /// `--nickname TEXT` (with --career and --shot): MenuNickname (screen 0x3E) over the career menu, the keyboard
    /// holding the profile's nickname with TEXT typed after it (`_` types a space).
    nickname: Option<String>,
    /// `--stats-display PRESSES` (with --career and --shot): MenuStatsDisplay with the pad presses (`d` down, `u` up,
    /// `l` / `r` left / right, `x` cross, `t` triangle, comma-separated) applied.
    stats_display: Option<String>,
    /// `--stats-record KEY[@SID]=VALUE,...`: statistics records set by hand (an integer or a float value).
    stats_record: Option<String>,
    menu_select: u32,
    /// `--profile NAME`: the save of profile NAME (S-01, `saves/<NAME>.json` in the per-user folder; created empty
    /// when missing).
    profile: Option<String>,
    /// `--export-ps2-save DIR` (with `--profile`): the profile written as a PS2 card save folder (X-21).
    export_ps2: Option<String>,
    /// `--import-ps2-save DIR`: a PS2 card save folder (`BESLES-53717<name>`) made a profile (S-02).
    import_ps2: Option<String>,
    /// `--career` / `--tokyo` (with --shot): MenuCareer (screen 0x1C on `bg_career.swf`) for the career or Tokyo.
    career: Option<bool>,
    /// `--arcade` (with --shot): the arcade set-up screen (MenuArcade on `bg_arcade.swf`); `--arcade-steps a,b,…`
    /// presses right on item a, then b, … first (`x`: cross, opening MenuCustom).
    arcade: bool,
    arcade_steps: Vec<usize>,
    /// `--flash-global NAME=VALUE` (repeatable, with --flash): a `_global` string set before the movie runs.
    flash_globals: Vec<(String, String)>,
    /// `--split MODE` (with --shot): the frame drawn in split-screen layout MODE (1..3, `split_viewport`), every
    /// viewport from the player's camera (the other players' cars and cameras are M-01).
    split: u32,
    /// `--players N` (1..4): the session's local player count (DAT_00619B10 +0x50). Players 2..N drive copies of the
    /// player's car from gamepads 2..N, spread on the start grid (FUN_003DC558), each in its own viewport (M-01).
    players: usize,
    /// `--cutscene NAME`: play `cutscene/NAME` (its `cast.ian` when it has one, as the game; otherwise the
    /// per-actor `.anim` curve path) through the cutscene camera.
    cutscene: Option<String>,
    /// `--cutscene-at x,y,z,dx,dy,dz`: the scene's placement (a race's `Pos` and `EndPos` − `Pos`).
    cutscene_at: Option<(Vec3, Vec3)>,
    /// `--race PATH`: a `.rac` race (path, or a name searched under `tune/race`): the player starts at its
    /// `PlayerPosDir` and its intro cutscene plays (X-12, partial).
    race: Option<String>,
    /// The player's car config bytes +0xD3 / +0xD4 / +0xD5 kept by MenuIGTune's `Exit_IGTune` (FUN_00353218 copies
    /// the config to the garage slot), so the next load keeps them; none is the reset's 100, 100, 100.
    grip: Option<[i8; 3]>,
    /// `--tuner` (with --pause and --shot): the in-race tuner MenuIGTune (screen 0x3A) over the pause.
    tuner: bool,
    /// `--pc-options` (with --main-menu --options and --shot): the PC options screen (a port addition).
    pc_options: bool,
    /// `--key-config` (with --main-menu --options and --shot): the keyboard screen (a port addition).
    key_config: bool,
    /// The front end's lap override DAT_00619D84 (MenuCustomRaceType's choice; 0 or none keeps `NumOfLaps`).
    laps: Option<i32>,
    /// `--last-man-out`: the set-up's Last Man Out (+0x46, MenuCustomRaceType's `RO_LastManOut`), copied to the
    /// session DAT_00619B10 +0x46 (`lastman`).
    last_man_out: bool,
    /// `--point-limit N`: the set-up's limit +0x2C (session +0x2C; FUN_0033EB28's default, 100 for frenzy, when
    /// absent), MenuCustomRaceType's `RO_Point_Limit` / `RO_Capture_Limit` / `RO_Paint_Percentage`. Frenzy's target.
    point_limit: Option<i32>,
    /// `--traffic N`: the session's traffic option +0x0C (0 none, 1 low, 2 medium, 3 high, 4 the race's own; the
    /// session reset FUN_004BDDE0 sets 4; MenuCustom's cross FUN_0034BAC0 stores a choice other than 4).
    traffic: Option<i32>,
    /// `--powerups on|off`: the session's power-ups option +0x1C (set-up +0x1C, MenuCustom's toggle). Absent: on for
    /// the race types the `.rinf` reader FUN_004BE178 turns it on for (10, 11, 15, 20), plus tag (13, FUN_0033EB28's
    /// default; GU-99).
    powerups: Option<bool>,
    /// The career set-up's session fields (FUN_004CD2B0): +0x20 the race starter (FUN_004BDDE0's default 1) and, for
    /// autocross, +0x40 the slot count with the slots' cars (−1 = random).
    starter: bool,
    autocross_cars: Option<Vec<i32>>,
    /// +0x45: the cops (0 none, 1 one, 2 several; 100 from the session constructor outside career).
    session_cops: u8,
    /// The session's AI nitro level +0x44 (FUN_004BDDE0: 100; a career race's FUN_004CDB58), the AI racers' nitro cap.
    session_nitros: u8,
    /// The career's cruise (session race type 1, FUN_004C0270 sets DAT_00619B14 +0x18 = 1): the race class
    /// `find_hook` with its race offers (`cruise`).
    career_cruise: bool,
    /// The career cruise's base race (FUN_004B7A98: the city's first roam race), whose player start, pre-race cameras
    /// and bangers FUN_003DFA68 reads (vt+0xF4 of the cruise's load FUN_003E9FF0).
    cruise_base: Option<String>,
    /// The career cruise's hookman cars (`cruise::hookman_cars`) and the career order the hookmen mediator keys on.
    hookman_cars: Option<(u8, Vec<cruise::HookmanCar>)>,
    /// FUN_001B91F8's hookman speech pools (city, hookman, name) for the career cruise.
    hookman_speech: Option<Vec<(i32, i32, String)>>,
    /// `--opponents N,M`: the arcade set-up's opponent count +0x40 (N) and the race record's `OpponentCount` (M):
    /// FUN_004CD2B0 clears the session mask's bits N..M, so the `.rac` `Opponent` blocks N..M do not spawn.
    opponents: Option<(i32, i32)>,
    /// The arcade's race set-up block (FUN_0033E850 → FUN_004CD108 → FUN_004CD2B0; `--opponent-slots
    /// MASK;vp:config:upgrade;…` sets it by hand, an empty entry leaving the racer's car): its mask replaces
    /// `opponents`', and each slot (vehicle, config name, upgrade blend) replaces the kept competitor's car
    /// (FUN_003D7760).
    race_setup: Option<ArcadeRaceSetup>,
    /// A career race's difficulty inputs (DAT_00619B00 = 2): the current race record's `CareerOrder` (+0x25), its
    /// preset flow (FUN_004CFDF8), `RetryScore` (+0x0C) and `TargetRetryScore` (+0x08).
    career_difficulty: Option<(i32, usize, f32, f32, f32)>,
    /// The career cruise's hookmen mediator (vt+0x34 FUN_003F6C10): the career difficulty (FUN_004C2368, flow 1 in
    /// Tokyo) over the career order's (FUN_004C2258 at +0xABD), and the current career race's retry score and
    /// target (FUN_004C7D28) for the fail-safe fade (FUN_003F6418).
    hookman_difficulty: Option<(f32, Option<(f32, f32)>)>,
    /// A career session's city (DAT_00619B10 +0) and its profile logo word (DAT_00619E00 +0x0C → +0xAD4 + 4 · city):
    /// the R* logos placed (FUN_00397CB8). None outside career.
    career_logos: Option<(usize, u32)>,
    /// A career race's current record for its loading screen (FUN_001AB138 in career).
    career_load: Option<(loadscreen::CareerRace, loadscreen::CareerTexts)>,
    /// The replay's reload (pause-manager state 3, FUN_001A5918 → FUN_001BB0B8): the recorded simulation seed put
    /// back where the play state's enter would step it (X-22), and (interim, GU-122) the simulation and `rand()`
    /// seeds the recorded race's load started from.
    replay_seed: Option<replay::Seeds>,
}

/// The arcade race's set-up block as the race load reads it.
#[derive(Clone, Debug, Default)]
struct ArcadeRaceSetup {
    mask: u32,
    slots: Vec<Option<(String, String, f32)>>,
}

fn floats(s: &str) -> Result<Vec<f32>> {
    s.split(',').map(|x| x.trim().parse::<f32>().map_err(Into::into)).collect()
}

fn parse_args() -> Result<Args> {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from(mut args: impl Iterator<Item = String>) -> Result<Args> {
    let settings = settings::Settings::load();
    let mut out = Args {
        bench: 0,
        reset_point: 0,
        garage: false,
        garage_view: None,
        scene: String::new(),
        collision: None,
        car: None,
        chase: None,
        spawn: None,
        backends: settings.backends(),
        camera: None,
        shot: None,
        size: (settings.width, settings.height),
        simulate: 0,
        replay_check: 0,
        drop: 0.0,
    script: None,
        throttle: 0.0,
        steer: 0.0,
        tune: None,
        switch: None,
        audio: None,
        mute: settings.mute,
        sound_check: None,
        data: None,
        vinyl: None,
        carcfg: None,
        dent: None,
        settings,
        overlay: false,
        movies: Vec::new(),
        flash: None,
        flash_frames: 60,
        pause: false,
        main_menu: false,
        input_script: Vec::new(),
        confirm: false,
        options: false,
        audio_options: false,
        credits: false,
        ctrl_config: false,
        hud_options: false,
        game_options: false,
        camera_options: false,
        language_select: false,
        save_select: false,
        manual_save: false,
        name_keyboard: None,
        cheat_codes: None,
        nickname: None,
        stats_display: None,
        stats_record: None,
        menu_select: 0,
        career: None,
        profile: None,
        export_ps2: None,
        import_ps2: None,
        arcade: false,
        arcade_steps: Vec::new(),
        flash_globals: Vec::new(),
        split: 0,
        players: 1,
        cutscene: None,
        cutscene_at: None,
        race: None,
        laps: None,
        grip: None,
        tuner: false,
        pc_options: false,
        key_config: false,
        last_man_out: false,
        point_limit: None,
        traffic: None,
        powerups: None,
        starter: true,
        autocross_cars: None,
        session_cops: 100,
        session_nitros: 100,
        career_cruise: false,
        cruise_base: None,
        hookman_cars: None,
        hookman_speech: None,
        opponents: None,
        race_setup: None,
        career_difficulty: None,
        hookman_difficulty: None,
        career_logos: None,
        replay_seed: None,
        career_load: None,
    };
    while let Some(a) = args.next() {
        let mut value = || args.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--backend" => {
                out.backends = match value()?.as_str() {
                    "vulkan" => wgpu::Backends::VULKAN,
                    "dx12" => wgpu::Backends::DX12,
                    "gl" => wgpu::Backends::GL,
                    "metal" => wgpu::Backends::METAL,
                    other => bail!("unknown backend {other}"),
                }
            }
            "--cam" => {
                let v = floats(&value()?)?;
                out.camera = Some(FlyCamera { position: Vec3::new(v[0], v[1], v[2]), yaw: v[3], pitch: v[4], fov: 60.0 });
            }
            "--collision" => out.collision = Some(value()?),
            "--car" => out.car = Some(value()?),
            "--vinyl" => out.vinyl = Some(value()?.parse()?),
            "--dent" => out.dent = Some(value()?.parse()?),
            "--cutscene" => out.cutscene = Some(value()?),
            "--race" => out.race = Some(value()?),
            "--laps" => out.laps = Some(value()?.parse()?),
            "--last-man-out" => out.last_man_out = true,
            "--point-limit" => out.point_limit = Some(value()?.parse()?),
            "--traffic" => out.traffic = Some(value()?.parse()?),
            "--powerups" => out.powerups = Some(value()? == "on"),
            "--opponent-slots" => {
                let v = value()?;
                let mut parts = v.split(';');
                let mask = u32::from_str_radix(parts.next().unwrap_or("").trim_start_matches("0x"), 16)?;
                let slots = parts
                    .map(|s| {
                        let f: Vec<&str> = s.split(':').collect();
                        (f.len() == 3).then(|| (f[0].to_string(), f[1].to_string(), f[2].parse().unwrap_or(0.0)))
                    })
                    .collect();
                out.race_setup = Some(ArcadeRaceSetup { mask, slots });
            }
            "--opponents" => {
                let v = value()?;
                let (n, m) = v.split_once(',').ok_or_else(|| anyhow::anyhow!("--opponents N,M"))?;
                out.opponents = Some((n.trim().parse()?, m.trim().parse()?));
            }
            "--cutscene-at" => {
                let v = floats(&value()?)?;
                if v.len() != 6 {
                    bail!("--cutscene-at takes x,y,z,dx,dy,dz");
                }
                out.cutscene_at = Some((Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5])));
            }
            "--carcfg" => out.carcfg = Some(value()?),
            "--chase" => out.chase = Some(value()?),
            "--reset-point" => out.reset_point = value()?.parse()?,
            "--garage" => out.garage = true,
            "--garage-view" => out.garage_view = Some(value()?.parse()?),
            "--spawn" => {
                let v = floats(&value()?)?;
                out.spawn = Some((v[0], v[1], v.get(2).copied().unwrap_or(0.0)));
            }
            "--shot" => out.shot = Some(value()?),
            "--pause" => out.pause = true,
            "--main-menu" => out.main_menu = true,
            "--confirm" => out.confirm = true,
            "--options" => out.options = true,
            "--tuner" => out.tuner = true,
            "--pc-options" => out.pc_options = true,
            "--key-config" => out.key_config = true,
            "--audio-options" => out.audio_options = true,
            "--credits" => out.credits = true,
            "--ctrl-config" => out.ctrl_config = true,
            "--hud-options" => out.hud_options = true,
            "--game-options" => out.game_options = true,
            "--camera-options" => out.camera_options = true,
            "--language-select" => out.language_select = true,
            "--save-select" => out.save_select = true,
            "--manual-save" => out.manual_save = true,
            "--name-keyboard" => out.name_keyboard = Some(value()?),
            "--cheat-codes" => out.cheat_codes = Some(value()?),
            "--nickname" => out.nickname = Some(value()?),
            "--stats-display" => out.stats_display = Some(value()?),
            "--stats-record" => out.stats_record = Some(value()?),
            "--career" => out.career = Some(false),
            "--profile" => out.profile = Some(value()?),
            "--export-ps2-save" => out.export_ps2 = Some(value()?),
            "--import-ps2-save" => out.import_ps2 = Some(value()?),
            "--tokyo" => out.career = Some(true),
            "--arcade" => out.arcade = true,
            "--arcade-steps" => out.arcade_steps = value()?.split(',').map(|v| match v {
                "x" => Ok(usize::MAX),
                "s" => Ok(usize::MAX - 1),
                _ => v.parse(),
            }).collect::<Result<_, _>>()?,
            "--menu-select" => out.menu_select = value()?.parse()?,
            "--split" => out.split = value()?.parse()?,
            "--players" => out.players = value()?.parse::<usize>()?.clamp(1, 4),
            "--simulate" => out.simulate = value()?.parse()?,
            "--replay-check" => out.replay_check = value()?.parse()?,
            "--drop" => out.drop = value()?.parse()?,
            "--script" => out.script = Some(value()?),
            "--throttle" => out.throttle = value()?.parse()?,
            "--steer" => out.steer = value()?.parse()?,
            "--tune" => out.tune = Some(value()?),
            "--switch" => out.switch = Some(value()?),
            "--audio" => out.audio = Some(value()?),
            "--mute" => out.mute = true,
            "--sound-check" => out.sound_check = Some(value()?),
            "--data" => out.data = Some(value()?),
            "--version" => {
                println!("mc3 {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--msaa" => out.settings.msaa = value()?.parse()?,
            "--render-scale" => out.settings.render_scale = value()?.parse()?,
            "--fxaa" => out.settings.fxaa = true,
            "--ps2-look" => out.settings.ps2_look = true,
            "--hud-aspect" => out.settings.hud_aspect = value()?,
            "--language" => out.settings.language = value()?,
            "--music-channel" => out.settings.music_channel = value()?,
            "--rear-mirror" => out.settings.rear_mirror = value()?.parse().map_err(|e| anyhow::anyhow!("--rear-mirror: {e}"))?,
            "--overlay" => out.overlay = true,
            "--bench" => out.bench = value()?.parse()?,
            "--input-script" => out.input_script = parse_input_script(&value()?)?,
            "--movie" => out.movies.extend(value()?.split(',').map(|m| m.trim().to_string()).filter(|m| !m.is_empty())),
            // The boot movies in the order the app's request 0x11 handler plays them (movies.md).
            "--intro" => out.movies.extend(["rockstar", "sdlogo", "mc3intro"].map(String::from)),
            "--flash" => out.flash = Some(value()?),
            "--flash-frames" => out.flash_frames = value()?.parse()?,
            "--flash-global" => {
                let v = value()?;
                let (k, val) = v.split_once('=').context("--flash-global needs NAME=VALUE")?;
                out.flash_globals.push((k.to_string(), val.to_string()));
            }
            "--size" => {
                let s = value()?;
                let (w, h) = s.split_once('x').context("--size WxH")?;
                out.size = (w.parse()?, h.parse()?);
            }
            _ if out.scene.is_empty() && !a.starts_with("--") => out.scene = a,
            other => bail!("unexpected argument {other}"),
        }
    }
    // Data folder (E-06): short names resolve inside it; the scene defaults to Atlanta at midnight.
    let root = data::locate(out.data.as_deref());
    if let Some(r) = &root {
        log::info!("game data: {}", r.display());
    }
    if out.scene.is_empty() {
        if root.is_none() {
            bail!("no game data found: run `mc3de setup <iso>` first, or pass --data <dir> (or set MC3_DATA).
                   usage: mc3 [scene] [--car vp_name] [--collision c.glb] [--data dir] [--backend ..] [--cam ..] [--shot out.png]");
        }
        out.scene = "atlanta_midnight_clear".into();
    }
    out.scene = data::resolve_glb(root.as_deref(), &out.scene);
    // Mod overrides (PC-06): files under the settings' `mods` folders replace the exported ones beside the scene.
    let base = std::path::Path::new(&out.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    mc3_assets::overlay::set(&base, out.settings.mods.iter().map(std::path::PathBuf::from).collect());
    settings::set_graphics(out.settings.lod_bias, out.settings.draw_distance);
    settings::set_game_volumes(out.settings.game_volumes);
    settings::sync_sound_mode(out.settings.sound_mode_index());
    out.car = out.car.map(|c| data::resolve_glb(root.as_deref(), &c));
    out.collision = out.collision.map(|c| data::resolve_glb(root.as_deref(), &c));
    if out.car.is_some() && out.collision.is_none() {
        out.collision = data::collision_for(&out.scene).filter(|c| std::path::Path::new(c).is_file());
        if out.collision.is_none() {
            bail!("--car needs --collision (no <city>_collision.glb beside the scene)");
        }
    }
    if out.tune.is_none() {
        out.tune = root.as_deref().and_then(data::tune_dir).map(|d| d.to_string_lossy().into_owned());
    }
    Ok(out)
}

/// Fog and sky colour of a city variant, from tune/<city>_<time>_<weather>.parfileio and skyhat_<...>.parfileio.
#[derive(Clone, Copy, Debug)]
struct Environment {
    fog_color: [f32; 3],
    fog_start: f32,
    fog_end: f32,
    fog_max: f32,
    clear_color: [f32; 3],
    /// Full-screen colour filter from effects/<stem>.mccolorfilter (see [`color_filter`]).
    color_filter: [f32; 4],
    /// `mAmbientLight` rgb (parFileIO +0xA0), used by the road reflectors.
    ambient: [f32; 3],
    /// The glow manager's frame block (FUN_00250870 over the city's three `glowCondition` tunes).
    glow: glow::Condition,
    /// parFileIO +0x108 `m_roadShiniess`, +0x120 `m_reflectionWidthMod`, +0x124 `m_reflectionHeightMod` (the car
    /// lights' road reflections).
    road: (f32, f32, f32),
    /// The car-light values of the variant's `.mcglow`.
    lamps: Option<glow::LampTune>,
    /// The frame-buffer glow (`hdr/<stem>_hdrparam0.mcfbglowparams`, R-15).
    fb_glow: Option<mc3_render::fbglow::FbGlow>,
    /// The sun's fields of the variant's `.mcglow` (FUN_0024FFB0, R-15).
    sun: Option<mc3_render::sun::Params>,
    /// The sky hat's base colour factor (FUN_0025C1E8: rainy weather, the lightning flash always 0).
    sky_base: f32,
}

/// FUN_0024D778 / FUN_00250870: the variant's `<stem>.mcglow` gives `sm_currentFoggyVal` / `sm_currentBrightVal`; the
/// conditions are `<city>_midnight_clear`, `<city>_foggy` and `<city>_bright` (`tune/effects/*.glowcondition`, a
/// missing one keeps the defaults).
fn glow_condition(dir: &std::path::Path, stem: &str) -> glow::Condition {
    let fx = dir.join("effects");
    let city = stem.split('_').next().unwrap_or(stem);
    let cond = |n: &str| Tune::load(fx.join(format!("{city}_{n}.glowcondition"))).map(|t| glow::Condition::from_tune(&t)).unwrap_or_default();
    let (foggy, bright) = Tune::load(fx.join(format!("{stem}.mcglow"))).map(|t| (t.f32("sm_currentFoggyVal", 0.0), t.f32("sm_currentBrightVal", 0.0))).unwrap_or((0.0, 0.0));
    glow::Condition::frame(&cond("midnight_clear"), &cond("foggy"), &cond("bright"), foggy, bright)
}

/// `tune/effects/<stem>.mccolorfilter`, the mcColorFilter tune (fields registered by FUN_001DDB78, object built by
/// FUN_001DD868 with the variant name "%s_%s_%s"): u8 color_r/g/b (default 255), u8 color_a (default 0), bool
/// m_drawFilter (default 1). FUN_001DD9E0 draws it only when m_drawFilter is set and color_a > 5, as one
/// full-screen sprite with GS alpha (color_a + 1) >> 1 (0..128). Returns RGB 0..1 and As/128; alpha 0 = off.
fn color_filter(dir: &std::path::Path, stem: &str) -> [f32; 4] {
    let Ok(t) = Tune::load(dir.join("effects").join(format!("{stem}.mccolorfilter"))) else { return [0.0; 4] };
    let byte = |k: &str, d: u8| t.get(k).and_then(|v| v.first()).and_then(|s| s.parse::<i64>().ok()).map(|v| v as u8).unwrap_or(d);
    let a = byte("color_a", 0);
    if !t.bool("m_drawFilter", true) || a <= 5 {
        return [0.0; 4];
    }
    [byte("color_r", 255) as f32 / 255.0, byte("color_g", 255) as f32 / 255.0, byte("color_b", 255) as f32 / 255.0, ((a as u32 + 1) >> 1) as f32 / 128.0]
}

/// The city's additive slot colour (F-35): the instance / placement draws' pass 4 (FUN_0024B2B0 0x24B520, the
/// placement twin 0x2564D8) set the base colour to `m_reflectedObjectColorMod` (parFileIO +0x110) as GS bytes,
/// rgb (int)(c · 255) and alpha ((int)(a · 255) + 1) >> 1, against the default 0x80 (= 1.0): the factor is byte / 128.
/// A cutscene actor drawn as a skinned character (F-51).
/// The pedestrians' bodies (the pack's types, in order; per type its looks `<scene>/peds/<city>_<body>_look<k>.glb`, the
/// detail level 0 the game always draws) and
/// each animation group's walk / idle clips (`tune/ped/<city>/<group>.cal` rows 0 and 4 → `ped/anim/<file>.anim`).
struct PedAssets {
    /// Per type, per look.
    bodies: Vec<Vec<PedBodyAsset>>,
    /// Group 0 `mped01`, 1 `fped01`; per group the slots [walk, idle].
    clips: Vec<Vec<Option<PedClip>>>,
}

struct PedBodyAsset {
    scene: Scene,
    skin: mc3_assets::skin::Skin,
    /// One drawn copy per pedestrian of this type this frame (each is skinned on its own).
    models: Vec<ModelId>,
}

struct PedClip {
    frames: Vec<Vec<f32>>,
    looping: bool,
    transformed: bool,
    /// The `.cal` row's Lateral column (the clip record's +10 byte, FUN_00461260's side-dependent dives).
    lateral: bool,
}

impl PedAssets {
    fn clip(&self, group: usize, slot: usize) -> Option<&PedClip> {
        self.clips.get(group)?.get(slot)?.as_ref()
    }
}

struct CutsceneActor {
    name: String,
    scene: Scene,
    skin: mc3_assets::skin::Skin,
    model: Option<ModelId>,
    /// Each material's first-pass colour scale under the rig (`cutscene::first_pass_lit_scale`; 1 without a template).
    lit_scales: Vec<Vec3>,
}

/// A skinned `rider.ppf` model for the engine's draw: drawn opaque when every template's first pass is an opaque
/// overwrite (`cutscene::first_pass_opaque`), with each material's first-pass colour scale.
fn skinned_actor(name: &str, glb: &std::path::Path, tune_root: &std::path::Path) -> Result<CutsceneActor> {
    let mut scene = Scene::load(glb)?;
    let skin = mc3_assets::skin::Skin::load(glb)?;
    let lib = tune_root.parent().unwrap_or(tune_root).join("shaderlib");
    let opaque = !scene.materials.is_empty() && scene.materials.iter().all(|m| mc3_assets::overlay::read_to_string(lib.join(&m.name)).is_ok_and(|t| cutscene::first_pass_opaque(&t)));
    if opaque {
        scene.instances.iter_mut().for_each(|i| i.pass = mc3_assets::Pass::Opaque);
    }
    let lit_scales = scene.materials.iter().map(|m| mc3_assets::overlay::read_to_string(lib.join(&m.name)).map_or(Vec3::ONE, |t| cutscene::first_pass_lit_scale(&t))).collect();
    Ok(CutsceneActor { name: name.to_string(), scene, skin, model: None, lit_scales })
}

/// Poses and places a rider's model (FUN_00458C88's fast path from the rider's channels, skinned on the CPU), lit by
/// `rig` through the skinned entry when there is one.
fn draw_rider(renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue, actor: &mut CutsceneActor, rider: &rider::Rider, m: glam::Mat4, rig: Option<lightrig::Rig>, visible: bool) {
    let id = *actor.model.get_or_insert_with(|| renderer.add_model(device, queue, &actor.scene));
    renderer.set_visible(id, visible);
    if !visible {
        return;
    }
    let Ok(pose) = actor.skin.pose(&rider.channels) else { return };
    let rows = [m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate()];
    for (mi, mesh) in actor.scene.meshes.iter().enumerate() {
        for (pi, prim) in mesh.primitives.iter().enumerate() {
            if !actor.skin.weights.get(mi).and_then(|w| w.get(pi)).is_some_and(|w| w.len() == prim.vertices.len()) {
                continue;
            }
            let verts = match &rig {
                Some(r) => {
                    let scale = actor.lit_scales.get(prim.material).copied().unwrap_or(Vec3::ONE);
                    actor.skin.skin_lit(mi, pi, &prim.vertices, &pose, |n| {
                        let n = (rows[0] * n.x + rows[1] * n.y + rows[2] * n.z).normalize_or_zero();
                        mc3_render::lighting::skinned_lit(mc3_render::lighting::rig_sum(r.directions, r.colors, r.ambient, n), scale)
                    })
                }
                None => actor.skin.skin(mi, pi, &prim.vertices, &pose),
            };
            renderer.update_vertices(queue, id, mi, pi, &verts);
        }
    }
    renderer.set_instances(queue, id, &vec![m; actor.scene.instances.len()]);
}

/// The rider set-up for a two-wheeler (FUN_00416B00 / 0x50C49C → FUN_002E53E8): its clips from the bike pack
/// `resources/vehicle/<vp>/<vp>_g.pck` (table T at root +0x4C) and its model, the `rider.ppf` slot of the rider record
/// the profile's +0x1214 names (decal.pck root +0x40, 0xC0 bytes each, record i streaming slot i): the carcfg's
/// `RiderIdx` (+0x2D, FUN_002C6678 at 0x2C69E0) when the carcfg has one, else the car constructor's 0 (0x2C587C).
/// Returns the model for the draw; nothing for a car.
fn rider_setup(car: &mut Car, scene_dir: &std::path::Path, tune_root: &std::path::Path, vp: &str, cfg: Option<&Tune>) -> Option<CutsceneActor> {
    if car.wheel_count() != 2 {
        return None;
    }
    let assets = tune_root.parent().unwrap_or(tune_root);
    let idx = cfg.map_or(0.0, |c| c.f32("RiderIdx", 0.0)).max(0.0) as usize;
    let load = || -> Result<(rider::Clips, CutsceneActor)> {
        let pack = mc3_assets::overlay::read(assets.join("resources").join("vehicle").join(vp).join(format!("{vp}_g.pck")))?;
        let clips = rider::Clips::read(&pack)?;
        let actor = skinned_actor("rider", &scene_dir.join("riders").join(format!("rider_{idx:02}.glb")), tune_root)?;
        Ok((clips, actor))
    };
    match load() {
        Ok((clips, actor)) => {
            log::info!("{vp}: rider {idx}, {} clips", clips.clips.len());
            car.attach_rider(clips, actor.skin.mirror.clone());
            Some(actor)
        }
        Err(e) => {
            log::warn!("{vp}: no rider ({e:#})");
            None
        }
    }
}

fn additive_slot_color(tune_dir: Option<&str>, stem: &str) -> [f32; 4] {
    let dir = std::path::PathBuf::from(tune_dir.unwrap_or("../out/assets/tune"));
    let Ok(par) = Tune::load(dir.join(format!("{stem}.parfileio"))) else { return [1.0; 4] };
    let v: Vec<f32> = par.get("m_reflectedObjectColorMod").map(|v| v.iter().filter_map(|s| s.parse().ok()).collect()).unwrap_or_default();
    if v.len() < 4 {
        return [1.0; 4];
    }
    let byte = |c: f32| ((c * 255.0) as i32 & 0xFF) as f32;
    [byte(v[0]) / 128.0, byte(v[1]) / 128.0, byte(v[2]) / 128.0, ((byte(v[3]) as i32 + 1) >> 1) as f32 / 128.0]
}

impl Environment {
    /// `stem` is the city variant name, e.g. "atlanta_midnight_clear". The tune folder defaults to the
    /// extracted assets (../out/assets/tune) when it exists.
    fn load(tune_dir: Option<&str>, stem: &str) -> Option<Environment> {
        let dir = std::path::PathBuf::from(tune_dir.unwrap_or("../out/assets/tune"));
        let par = Tune::load(dir.join(format!("{stem}.parfileio"))).ok()?;
        let sky = Tune::load(dir.join(format!("skyhat_{stem}.parfileio"))).ok();
        let fog = par.vec3("fog_color", Vec3::ZERO);
        let clear = sky.map(|s| s.vec3("m_clearColor", fog)).unwrap_or(fog);
        Some(Environment {
            fog_color: fog.to_array(),
            fog_start: par.f32("fog_start", 0.0),
            fog_end: par.f32("fog_end", 1000.0),
            // FUN_00257D78 → FUN_002AE4F8 uploads (1 - fog_clamp) * 255 as the lower bound of the GS fog value F
            // (the upper bound is (1 - threshold) * 255 = 255), so the strongest fog is fog_clamp.
            fog_max: par.f32("fog_clamp", 1.0).clamp(0.0, 1.0),
            clear_color: clear.to_array(),
            color_filter: color_filter(&dir, stem),
            ambient: par.vec3("mAmbientLight", Vec3::ZERO).to_array(),
            glow: glow_condition(&dir, stem),
            road: (par.f32("m_roadShiniess", 0.0), par.f32("m_reflectionWidthMod", 0.0), par.f32("m_reflectionHeightMod", 0.0)),
            lamps: Tune::load(dir.join("effects").join(format!("{stem}.mcglow"))).ok().map(|t| glow::LampTune::from_tune(&t)),
            sun: Tune::load(dir.join("effects").join(format!("{stem}.mcglow"))).ok().and_then(|t| glow::sun_params(&t)),
            // The weather index (session +0x8: clear 0, cloudy 1, rainy 2) is the variant name's last word.
            sky_base: mc3_render::sky_base_scale(if stem.ends_with("_rainy") { 2 } else { 0 }, 0.0),
            fb_glow: Tune::load(dir.join("hdr").join(format!("{stem}_hdrparam0.mcfbglowparams")))
                .ok()
                .and_then(|t| glow::fb_glow_params(&t))
                .map(|p| mc3_render::fbglow::FbGlow::from_params(&p)),
        })
    }
}

/// The garage (customisation.md "Garage"): FUN_00325BB8 puts the car at `CarSpot<city>` with the euler (0,
/// `CarAngle<city>`, 0) (the port settles it on the ground there, as the car's 60 settling steps do), and
/// FUN_00326588 places the camera at view 10, the overview (`OverviewSpot` looking at `OverviewLookatSpot`, both
/// turned by FUN_00325B38 and added to the car spot), with `CameraFOV` (the camera's +0x88); `--garage-view` ends a
/// move to another view of the car's `.mcgarage` (`garage::GarageCamera`). Spawn (x, z, heading)
/// and camera; None outside the four cities or without the tune. The spot ((x, y, z), heading) and the camera.
fn garage_view(tune_dir: Option<&str>, city: &str, vp: &str, view: Option<usize>) -> Option<(((f32, f32, f32), f32), FlyCamera, GarageLive)> {
    let i = garage::SHARED_CITIES.iter().position(|c| *c == city)?;
    let dir = std::path::Path::new(tune_dir?).join("garage");
    let s = garage::Shared::from_tune(&Tune::load(dir.join("garage.garageshared")).ok()?);
    let views = Tune::load(dir.join(format!("{vp}.mcgarage"))).map(|t| garage::Views::from_tune(&t, &s)).unwrap_or_else(|_| garage::Views::new(&s));
    let mut cam = garage::GarageCamera::new(&s, &views, i);
    if let Some(v) = view.filter(|&v| v < garage::VIEW_NAMES.len()) {
        cam.move_to(&s, &views, i, v, 0.0, 0.0, true);
        cam.update(0.0);
    }
    let (eye, spot) = (cam.eye(), s.car_spot[i]);
    log::info!("garage: {city} car at ({:.1}, {:.1}, {:.1}) angle {:.3}, view {} `{}`, camera ({:.1}, {:.1}, {:.1})", spot.x, spot.y, spot.z, s.car_angle[i], cam.view, garage::VIEW_NAMES[cam.view], eye.x, eye.y, eye.z);
    let fly = FlyCamera::looking(eye, cam.target, cam.fov);
    Some((((spot.x, spot.y, spot.z), s.car_angle[i]), fly, GarageLive { shared: s, views, city: i, cam }))
}

/// The garage's live camera (the front end's camera and its views), run each frame by `App::garage_camera`.
struct GarageLive {
    shared: garage::Shared,
    views: garage::Views,
    city: usize,
    cam: garage::GarageCamera,
}

/// In the garage (DAT_00619B00 = 5) the variant's prop library is `<variant>_garage_props` in place of the street
/// one (FUN_00391DC0): the scene's street props (`…_props.pck#prop…`) are dropped and the exported garage library
/// (`<variant>_garage_props.glb` beside the scene) is added.
fn garage_props(city: &mut Scene, scene: &str) {
    let before = city.instances.len();
    city.instances.retain(|i| !i.name.contains("_props.pck#prop"));
    let path = std::path::Path::new(scene).with_extension("").to_string_lossy().into_owned() + "_garage_props.glb";
    match Scene::load(&path) {
        Ok(props) => {
            log::info!("garage: {} street props out, {} garage props in ({path})", before - city.instances.len(), props.instances.len());
            city.append(props);
        }
        Err(e) => log::warn!("garage: no garage props ({e:#})"),
    }
}

/// The city's garage position from the PS2 career HUD map tune (`hud/dynamic/ps2map_1_player_game-player_0
/// .hudmapglobalcareer`, `<city>_garagePos`; San Diego is "san_diego" there).
fn garage_position(tune_dir: Option<&str>, city: &str) -> Option<Vec3> {
    let path = std::path::Path::new(tune_dir?).join("hud").join("dynamic").join("ps2map_1_player_game-player_0.hudmapglobalcareer");
    let tune = Tune::load(path).ok()?;
    let name = if city == "sd" { "san_diego" } else { city };
    let key = format!("{name}_garagePos");
    tune.get(&key).is_some().then(|| tune.vec3(&key, Vec3::ZERO))
}

/// Where the car starts without --spawn: the city's first reset point (`tune/city/<city>.reset`, "Garage"; the
/// game places the player's car there with its heading, FUN_003DC558). Vertically the car is put on the ground
/// there (GU-19). Without a reset file: the garage position of the career HUD map tune or the city centre, heading 0.
/// When nothing is under the point, the nearest ground in a 64-point spiral out to 320 m is used.
/// A `.rac` by path, or by file name (with or without `.rac`) anywhere under `<tune>/race`.
/// A race file's city list: the `.loc` / `.locinf` beside its `race/<city>` folder (`race/<city>/<type>/<difficulty>/
/// <name>.rac`), its `City` name, and the race's place in the list (FUN_004B95E0 by name; `None` when it is not
/// The lines of the options screen `action` is on (FUN_00384390 / FUN_003524D8 / FUN_00348890 / FUN_0034FF80):
/// in a race (app state ≠ 7) MenuAudio leads with the music channel (the music manager has its race list and
/// the front-end sound unload FUN_00207980 cleared the sound manager's +0x70), MenuHud with `CM_Hud_On` /
/// `_Off` (front end +0xEA + player), MenuCamera drops the default camera and MenuGameOptions the manual save.
fn option_items(game: &Game, s: &settings::Settings, action: pause::Action, race: bool) -> Vec<pause::Item> {
    let mut v = match action {
        pause::Action::HudOption(_) => frontend::hud_items(s.hud_arrow_index(), s.rear_mirror, s.minimap_rotation, s.icon_transparency),
        pause::Action::CameraOption(_) => frontend::camera_items(s.default_camera, s.cinematic_camera, s.hill_camera, s.camera_shake),
        pause::Action::PcOption(_) => frontend::pc_options_items(s),
        pause::Action::GameOption(_) => frontend::game_option_items(&game.strings, s.steering_sensitivity, s.subtitles(), s.vibration, game.autosave_on()),
        _ => frontend::audio_items(s.game_volumes, s.sound_mode_index()),
    };
    if race {
        match action {
            pause::Action::HudOption(_) => v.insert(0, pause::Item { label: if game.hud_on { "CM_Hud_On" } else { "CM_Hud_Off" }.into(), action: pause::Action::HudOption(4), value: true }),
            pause::Action::CameraOption(_) => v.retain(|i| i.action != pause::Action::CameraOption(0)),
            pause::Action::GameOption(_) => v.retain(|i| i.action != pause::Action::GameOption(0)),
            _ => v.insert(0, pause::Item { label: format!("CM_Music_Channel_{}", sound::MUSIC_CHANNELS[s.music_channel_index()].0).into(), action: pause::Action::MusicChannel, value: true }),
        }
    }
    v
}

/// MenuGeneral's in-race links (FUN_00339D58): the screen's `.ui`, a line kind for option_items and its heading
/// (the activations' FUN_00346FD8 titles; MenuGameOptions' in a race is `OptionsScreen`).
fn race_option_screen(screen: u8) -> (&'static str, pause::Action, &'static str) {
    match screen {
        9 => ("menuaudio.ui", pause::Action::Volume(0), "AudioOptions"),
        8 => ("menuhud.ui", pause::Action::HudOption(0), "HudOptions"),
        0x3C => ("menucamera.ui", pause::Action::CameraOption(1), "CameraScreen"),
        _ => ("menugameoptions.ui", pause::Action::GameOption(1), "OptionsScreen"),
    }
}

/// One MenuCtrlConfig update on its screen `a` (the front end's or the pause's); Some(map) when triangle leaves
/// with the map to keep.
fn ctrl_config_step(c: &mut CtrlConfig, a: &mut Paused, pressed: u32, dt: f32, sticks: [u8; 4], tune: Option<&std::path::Path>, lang: &'static str) -> Option<controlmap::Bindings> {
        if let Some(conf) = &mut a.confirm {
            if pressed & 0x1000 != 0 {
                conf.menu.up();
            }
            if pressed & 0x4000 != 0 {
                conf.menu.down();
            }
            let answer = if pressed & (0x40 | 0x800) != 0 {
                match conf.menu.action() {
                    Some(pause::Action::Answer(v)) => Some(v),
                    _ => None,
                }
            } else if pressed & 0x10 != 0 {
                frontend::confirm_cancel(&conf.menu.items)
            } else {
                None
            };
            let Some(v) = answer else { return None };
            let asked = conf.action;
            a.confirm = None;
            a.option_screen = frontend::CTRL_CONFIG_OPTION_SCREEN;
            c.wait = 0.7;
            match (asked, v) {
                (pause::Action::CtrlPreset(k), 1) => {
                    if let Some(p) = c.presets.get(k as usize) {
                        log::info!("controller config: preset {}", p.0);
                        c.bindings = p.1;
                        c.rebuild(a);
                    }
                }
                (pause::Action::Header, 1) => return Some(c.bindings),
                _ => {}
            }
            return None;
        }
        if let Some(row) = c.capture {
            let Some((dvc, key)) = controlmap::capture(row, pressed, sticks) else { return None };
            c.capture = None;
            c.wait = 0.7;
            a.menu.dim(false);
            match controlmap::assign(&mut c.bindings, row, dvc, key) {
                Some(true) => {
                    log::info!("controller config: {} = ({dvc}, {key:#x})", controlmap::MAP_ACTIONS[row]);
                    c.rebuild(a);
                }
                Some(false) => {
                    log::info!("controller config: ({dvc}, {key:#x}) refused for {}", controlmap::MAP_ACTIONS[row]);
                    a.menu.flash();
                }
                None => {}
            }
            return None;
        }
        if c.wait > 0.0 {
            c.wait -= dt;
            return None;
        }
        if pressed & 0x1000 != 0 {
            a.menu.up();
        }
        if pressed & 0x4000 != 0 {
            a.menu.down();
        }
        match a.menu.action() {
            Some(pause::Action::CtrlPreset(k)) if pressed & 0x40 != 0 => {
                if let Some(tune) = tune {
                    a.open_confirm_with(tune, lang, pause::Action::CtrlPreset(k), "MB_ConfirmResetMapping", 7, frontend::confirm_items_mask(3, 2));
                    a.option_screen = 1;
                }
            }
            Some(pause::Action::CtrlAction(i)) if pressed & 0x40 != 0 => {
                c.capture = Some(i as usize);
                a.menu.dim(true);
            }
            Some(pause::Action::CtrlAction(i)) if pressed & 0x80 != 0 => {
                controlmap::config_clear(&mut c.bindings, i as usize);
                c.rebuild(a);
            }
            _ => {}
        }
        if pressed & 0x10 != 0 {
            if c.marked {
                if let Some(tune) = tune {
                    a.open_confirm_with(tune, lang, pause::Action::Header, "MB_ConfirmUnmappedControls", 7, frontend::confirm_items_mask(3, 2));
                    a.option_screen = 1;
                }
            } else {
                return Some(c.bindings);
            }
        }
        None
    }


/// listed).
fn race_loc(path: &std::path::Path) -> Result<(String, Vec<mc3_assets::race::LocRace>, Option<usize>)> {
    let parts: Vec<_> = path.components().collect();
    let i = parts.iter().rposition(|c| c.as_os_str().eq_ignore_ascii_case("race")).context("not under a race folder")?;
    let race_dir: std::path::PathBuf = parts[..=i].iter().collect();
    let rel = parts[i + 1..].iter().collect::<std::path::PathBuf>().with_extension("");
    let mut parts = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned());
    let city_dir = parts.next().context("no city folder")?;
    let key: Vec<String> = parts.collect();
    let key = key.join("\\");
    let read = |ext: &str| mc3_assets::overlay::read(race_dir.join(format!("{city_dir}.{ext}"))).map(|b| String::from_utf8_lossy(&b).into_owned());
    let (city, list) = mc3_assets::race::parse_loc(&read("loc")?, &read("locinf")?)?;
    let current = list.iter().position(|r| r.name.eq_ignore_ascii_case(&key));
    Ok((city, list, current))
}

fn load_race(tune: &std::path::Path, name: &str) -> Result<(mc3_assets::race::Race, std::path::PathBuf)> {
    let direct = std::path::Path::new(name);
    let path = if direct.is_file() {
        direct.to_path_buf()
    } else {
        // A `.loc` name (`follow\easy\…`) is found by its file name.
        let base = name.rsplit(['\\', '/']).next().unwrap_or(name);
        let file = if base.ends_with(".rac") { base.to_ascii_lowercase() } else { format!("{}.rac", base.to_ascii_lowercase()) };
        let mut stack = vec![tune.join("race")];
        let mut found = None;
        while let (None, Some(d)) = (&found, stack.pop()) {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(&file)) {
                    found = Some(p);
                }
            }
        }
        found.with_context(|| format!("race {name} not found under {}", tune.join("race").display()))?
    };
    let text = String::from_utf8_lossy(&mc3_assets::overlay::read(&path)?).into_owned();
    Ok((mc3_assets::race::parse(&text).with_context(|| path.display().to_string())?, path))
}

/// The scene of a city variant beside `scene` (`<city>_<time>_<weather>` with its extension), or `scene` when that
/// file is missing.
fn variant_scene(scene: &str, city: &str, time: &str, weather: &str) -> String {
    let stem = format!("{}_{}_{}", city.to_ascii_lowercase(), time.to_ascii_lowercase(), weather.to_ascii_lowercase());
    let p = std::path::Path::new(scene);
    let candidate = match p.extension() {
        Some(ext) => p.with_file_name(format!("{stem}.{}", ext.to_string_lossy())).to_string_lossy().into_owned(),
        None => stem,
    };
    if p.extension().is_none() || std::path::Path::new(&candidate).is_file() {
        candidate
    } else {
        scene.to_string()
    }
}

/// `--race`: the race is set in its own world (W-03), the city / time / weather of the `.rinf` beside its `.rac`
/// (`mc3_assets::race::parse_world`); the scene given is kept when the race has no `.rinf` or that variant's file is
/// missing.
fn race_world_scene(args: &Args) -> Option<String> {
    let tune = std::path::PathBuf::from(args.tune.as_deref().unwrap_or("../out/assets/tune"));
    let (_, path) = load_race(&tune, args.race.as_deref()?).ok()?;
    let text = mc3_assets::overlay::read_to_string(path.with_extension("rinf")).ok()?;
    let w = mc3_assets::race::parse_world(&text);
    let city = w.city.or_else(|| std::path::Path::new(&args.scene).file_stem()?.to_str()?.split('_').next().map(str::to_string))?;
    Some(variant_scene(&args.scene, &city, w.time.as_deref()?, w.weather.as_deref()?))
}

/// The lap counter's messages (FUN_0027C7A8 → draw FUN_0027B860, splash 15 `splash_hookman_wide`), only while it is
/// shown (FUN_0027B5A8: not for race types 0..3, 10, 11, 15, 18 nor one-lap races; type 21 always) and from the
/// second lap on: "Final Lap" (`LastLap`) when the shown lap reaches the race's laps; the best lap (`Best Lap:` +
/// " %i:%02i:%02i") when it changes while the racer has not finished; neither for type 21. `lap_text`: the lap and
/// best lap last shown.
fn lap_messages(progress: &race::RaceProgress, lap_text: &mut (i32, f32), strings: &strings::Strings, clock: f32, splashes: &mut Vec<hud::SplashEvent>) {
    let kind = progress.race_type;
    let shown = kind == 21 || (!matches!(kind, 0..=3 | 10 | 11 | 15 | 18) && 1 < progress.laps);
    if !shown {
        return;
    }
    let laps = progress.laps;
    let lap = if 0 < progress.racer.laps_left { laps - (progress.racer.laps_left - 1) } else { laps };
    let (prev, prev_best) = *lap_text;
    if 2 <= lap {
        if lap == laps && lap != prev && kind != 21 {
            splashes.push(hud::SplashEvent { index: 15, at: clock, text: strings.get("LastLap").to_owned() });
        }
        let best = progress.racer.best_lap;
        if best != prev_best {
            if progress.racer.finished.is_none() && kind != 21 {
                let (m, s, h) = if 100.0 <= best / 60.0 { (99, 59, 99) } else { ((best / 60.0) as i32, best as i32 % 60, (best * 100.0) as i32 % 100) };
                let text = format!("{} {}", strings.get("Best Lap:"), format!(" {m}:{s:02}:{h:02}"));
                splashes.push(hud::SplashEvent { index: 15, at: clock, text });
            }
            lap_text.1 = best;
        }
        lap_text.0 = lap;
    }
}

/// FUN_003F4D10's result splash for a local player's finish or time-out: (index, text), index 0 for none.
fn finish_splash(strings: &strings::Strings, progress: &race::RaceProgress, won: bool, timeout: bool, place: i32) -> (u8, String) {
    if progress.race_type == 21 {
        (0, String::new())
    } else if progress.race_type == 18 {
        if progress.racer.time_left <= 0.0 {
            (10, strings.get("hud_time_up").to_owned())
        } else if won {
            (9, strings.get("hud_you_win").to_owned())
        } else {
            (10, strings.get("hud_you_lose").to_owned())
        }
    } else if won {
        (9, strings.get("rw_1_pl").to_owned())
    } else if timeout {
        (10, strings.get("hud_time_up").to_owned())
    } else {
        match place {
            2 => (10, strings.get("rw_2_pl").to_owned()),
            3 => (10, strings.get("rw_3_pl").to_owned()),
            n => (10, strings::format_int(strings.get("rw_gre4_pl"), n)),
        }
    }
}

/// A car's exhaust effect (FUN_002ECDE8 / FUN_002ED808): its outlets by its carcfg's rear bumper and side exhaust,
/// the four `tune/vehicle/exhaust*.ptx` emitters, the damaged-engine smoke at `engine_smk_0/1` (FUN_002EFD98) and the
/// nitrous colour; `None` when the car has no outlets.
fn build_exhaust(scene: &Scene, cfg: Option<&Tune>, tune_dir: &std::path::Path, assets: &std::path::Path) -> Result<Option<exhaust::ExhaustFx>> {
    let bumper = cfg.map_or(0, |c| c.f32("RearBumperIdx", 0.0) as i32);
    let use_side = cfg.is_some_and(|c| c.f32("UseSideExhaust", 0.0) != 0.0);
    let side = cfg.map_or(0, |c| c.f32("ExhaustSide", 0.0) as i32);
    let outlets = exhaust::ExhaustFx::outlets_for(&scene.exhaust, &scene.exhaust_bones, scene.exhaust_rule.as_deref(), bumper, use_side, side);
    if outlets.is_empty() {
        return Ok(None);
    }
    let ptx = |n: &str| -> Result<particles::Ptx> { Ok(particles::Ptx::from_tune(&Tune::load(tune_dir.join("vehicle").join(n))?)) };
    let mut fx = exhaust::ExhaustFx::new(outlets, ptx("exhaustsmoke.ptx")?, ptx("exhaustbackfire.ptx")?, ptx("exhaustnitro.ptx")?, ptx("exhaustnitropuff.ptx")?);
    // The engine-smoke bones `engine_smk_0` / `engine_smk_1` (model table +0x3154 / +0x3158; every exported car has
    // both, so the table's −1 fallback, car +0xC4 + (0, 2, 0), is not reached).
    let bone = |name: &str| scene.exhaust.iter().find(|(n, _)| n == name).map(|(_, m)| Vec3::new(m[9], m[10], m[11]));
    if let Some(first) = bone("engine_smk_0") {
        // The smoke's count divides by the engine fire's RadiusBirth.x (FUN_002EFD98 reads effect +0x1C's params).
        if let (Ok(t), Ok(fire)) = (Tune::load(tune_dir.join("vehicle").join("enginesmoke.ptx")), ptx("enginefire.ptx")) {
            fx.engine_smoke = Some(exhaust::EngineSmoke::new(particles::Ptx::from_tune(&t), fire.radius_birth.x, [first, bone("engine_smk_1").unwrap_or(first)]));
        }
    }
    // The nitrous colour (0x2C70EC..0x2C7164 → car +0x304 +0x1340): `NitrousColor` −1 / 255 → the colour wheel at
    // (NitrousCustomX, NitrousCustomY) with value 1 (unclamped); otherwise that entry of the decal.pck root +0x80 list
    // (FUN_002CC410).
    let nitrous_color = || -> Result<Option<[f32; 3]>> {
        let Some(cfg) = cfg else { return Ok(None) };
        let idx = cfg.f32("NitrousColor", 0.0) as i32;
        if idx == 255 || idx == -1 {
            return Ok(Some(mc3_assets::vinyl::color_wheel(cfg.f32("NitrousCustomX", 128.0), cfg.f32("NitrousCustomY", 128.0), 1.0, false)));
        }
        let dir = assets.join("resources").join("vehicle");
        let packs = mc3_assets::vinyl::VinylPacks::new(mc3_assets::overlay::read(dir.join("decal.pck"))?, mc3_assets::overlay::read(dir.join("decal.ppf"))?)?;
        Ok(packs.color_list(0x80)?.colors.get(idx as usize).map(|c| [c.0[0], c.0[1], c.0[2]]))
    };
    match nitrous_color() {
        Ok(Some(c)) => fx.set_nitro_color(c),
        Ok(None) => {}
        Err(e) => log::warn!("nitrous colour: {e:#}"),
    }
    Ok(Some(fx))
}

/// The car effects' sheet `fx_carparticles_4x4` (FUN_002ED250).
fn exhaust_texture(assets: &std::path::Path) -> Result<(u32, u32, Vec<u8>)> {
    let png = assets.parent().context("no out folder")?.join("png").join("texture").join("fx_carparticles_4x4.png");
    let img = image::open(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
    Ok((img.width(), img.height(), img.into_raw()))
}

/// What the effect's water parts read of a car (particles.md "Water"): its matrix, body velocity, speed +0xB0, the
/// in-fluid flag and its wheels in the game's order +0xD8 / +0xDC / +0xE0 / +0xE4 (the port's wheels 0 / 2 / 1 / 3),
/// each with its axle +0x10 (the steered x row) and mount point +0x34 as the frame leaves them (`Wheel::frame`).
fn water_car(car: &Car, world: &World) -> Option<water::CarIn> {
    let sim = car.sim.as_ref()?;
    let body = &world.physics.bodies[car.chassis];
    let (rot, pos) = (*body.rotation(), body.translation());
    let wheel = |k: usize| {
        sim.wheels.get(k).map(|w| water::WheelIn {
            on_ground: w.on_ground,
            ptx_index: w.ptx_index,
            // The game reads +0x50 as a short; the shipped surfaces' SndFx (0, 2, 3) fit the byte the wheel keeps.
            sndfx: w.sound_fx as i16,
            skid: w.skid,
            axle: rot * w.frame().0.x_axis,
            mount: rot * w.frame().1 + pos,
        })
    };
    Some(water::CarIn { pose: car.pose(world), velocity: body.linvel(), speed: car.speed(world), in_fluid: car.in_fluid, wheels: [wheel(0), wheel(2), wheel(1), wheel(3)] })
}

use sound::nearest_listener;

/// The split-screen layout (session +0x54, `mc3_render::split_viewport`) for `players` local players.
fn split_layout(players: usize) -> u32 {
    match players {
        0 | 1 => 0,
        2 => 2,
        _ => 3,
    }
}

/// FUN_003DC558 (the world start's player placement, offline and outside the race editor): local player `slot` of
/// `players` starts at reset point 0 moved by `((slot & 1) − 0.5) · 2.5` m across and `(slot >> 1) · 6` m along
/// (cos h, 0, −sin h) and (sin h, 0, cos h) — two columns, rows going back from the point (the car faces
/// (−sin h, −cos h)); one player stays on the point. The race editor's layouts (session +0x48) and the network
/// game's use of the opponents' places (+0x108) are not ported.
fn grid_offset(slot: usize, players: usize, heading: f32) -> Vec3 {
    if !(2..=8).contains(&players) {
        return Vec3::ZERO;
    }
    let along = (slot >> 1) as f32 * 6.0;
    let across = ((slot & 1) as f32 - 0.5) * 2.5;
    let (sin, cos) = heading.sin_cos();
    Vec3::new(cos * across + sin * along, 0.0, -sin * across + cos * along)
}

/// `race_start`: a race's rewrite of reset point 0 (FUN_003D49D0: `PlayerPosDir`).
/// `grid`: the player's (slot, local players) on FUN_003DC558's start grid around the point.
#[allow(clippy::too_many_arguments)]
fn spawn_point(world: &World, city_scene: &Scene, tune_dir: Option<&str>, city: &str, shift: Option<f32>, index: usize, race_start: Option<&mc3_assets::reset::ResetPoint>, grid: (usize, usize)) -> Result<(f32, f32, f32, f32, Option<Vec3>)> {
    let (lo, hi) = city_scene.bounds();
    let points = tune_dir
        .and_then(|d| mc3_assets::overlay::read_to_string(std::path::Path::new(d).join("city").join(format!("{city}.reset"))).ok())
        .map(|t| mc3_assets::reset::parse(&t))
        .unwrap_or_default();
    if index > 0 && index >= points.len() {
        bail!("--reset-point {index}: {city} has {} reset points", points.len());
    }
    let reset = match race_start {
        Some(r) if index == 0 => Some(r.clone()),
        _ => points.into_iter().nth(index),
    };
    if let Some(r) = reset {
        // FUN_002DCFD8 (the car reset after FUN_0051B618 / FUN_0051B718): a ray from y + 1 down to y − 3; on a hit
        // the car's origin is the hit point, otherwise it stays at the file's y.
        // FUN_0051B618 first moves the point along the car's local z rotated by the heading (FUN_00244F20):
        // (0, 0, shift) → (shift·sin h, 0, shift·cos h).
        let s = shift.unwrap_or(0.0);
        let p = r.position + grid_offset(grid.0, grid.1, r.heading) + Vec3::new(s * r.heading.sin(), 0.0, s * r.heading.cos());
        // On a hit the car is also aligned to the ground normal (ground_aligned).
        return Ok(match world.ground_hit(p.x, p.z, p.y + 1.0).filter(|(g, _)| *g >= p.y - 3.0) {
            Some((y, n)) => (p.x, y, p.z, r.heading, Some(n)),
            None => (p.x, p.y, p.z, r.heading, None),
        });
    }
    // No `.reset` file: search for ground near the garage (engine fallback, not game behaviour).
    let (c, heading) = (garage_position(tune_dir, city).unwrap_or((lo + hi) * 0.5), 0.0);
    // Ground within 10 m of the reference height, so a roof (the garage building itself) is skipped.
    let ceiling = c.y + 10.0;
    (0..64)
        .map(|i| {
            let a = i as f32 * 2.4;
            let r = (i as f32).sqrt() * 40.0;
            (c.x + a.cos() * r, c.z + a.sin() * r)
        })
        .find_map(|(x, z)| world.ground_height(x, z, ceiling).map(|g| (x, g, z, heading, None)))
        .context("no ground near the spawn point")
}

fn overview(scene: &Scene) -> FlyCamera {
    let (lo, hi) = scene.bounds();
    let centre = (lo + hi) * 0.5;
    let extent = (hi - lo).length().max(1.0);
    FlyCamera { position: centre + Vec3::new(0.0, extent * 0.25, extent * 0.45), yaw: 0.0, pitch: -0.45, fov: 60.0 }
}

/// Binds the car's paint to its carpaint materials: the paint map (`__metalflake__`) of the `.carcfg`'s paint job
/// (customisation.md, `mc3_assets::paint`; without the reflected city lights) and the chosen vinyl, the clean vinyl
/// from `resources/vehicle/decal.pck` + `.ppf` with its CLUT recoloured (FUN_002CA068), as `__decal__` (vinyl.md),
/// and the licence plate (`__licenseplate__`, `mc3_assets::plate`).
fn apply_car_paint(
    scene: &mut Scene,
    assets: &std::path::Path,
    cfg: Option<&Tune>,
    choice: Option<&mc3_assets::vinyl::CarVinyl>,
) -> Result<(Option<(mc3_assets::paint::PaintJob, Vec<u8>, usize)>, Option<carsim::damage::VinylTexture>)> {
    use mc3_assets::vinyl;
    let dir = assets.join("resources").join("vehicle");
    let packs = vinyl::VinylPacks::new(mc3_assets::overlay::read(dir.join("decal.pck"))?, mc3_assets::overlay::read(dir.join("decal.ppf"))?)?;
    let mut paint_out = None;
    if let Some(cfg) = cfg {
        let job = mc3_assets::paint::PaintJob::from_carcfg(cfg, &mc3_assets::paint::PaintJob::groups(&packs)?)?;
        let map = mc3_assets::paint::paint_map(&job);
        let n = mc3_assets::paint::MAP_SIZE as u32;
        scene.textures.push(mc3_assets::TextureData { width: n, height: n, rgba: map.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2], 255]).collect(), mips: Vec::new(), ..Default::default() });
        let t = scene.textures.len() - 1;
        for m in &mut scene.materials {
            if let mc3_assets::Layer::CarPaint { paint, .. } = &mut m.layer {
                *paint = Some(t);
            }
            // aa_trim / carpaint_novinyl bind the same map (FUN_003B5C50: `__metalflake__` → DAT_00616220) through
            // texgen (GU-12; carpaint_novinyl's point-light pass 2 is not drawn).
            if matches!(m.layer, mc3_assets::Layer::Rig { texgen: Some(_), .. }) && m.slot.as_deref() == Some("__metalflake__") {
                m.base = Some(t);
            }
        }
        log::info!("paint job {} (type {})", job.name, job.paint_type);
        // The rims' chrome colour and lift (R-13): the carcfg's `RimChromecolor` (car +0x1310), which the car update
        // FUN_002FC880 writes into the rim model's `rim_chrome_color_r..a` every frame (FUN_002F7D10).
        if let Some(c) = vinyl::rim_chrome_color(cfg, &packs.color_list(vinyl::CHROME_COLORS)?) {
            for m in &mut scene.materials {
                m.set_rim_chrome(c);
            }
        }
        // The rims' insert colour (`davin_speed_reflector_insert`): the carcfg's `RimInsertColor` (car +0x1330), written
        // into the rim model's `rim_insert_color_r..a` every frame (FUN_002F7D90), the class draw's `basecolor`.
        if let Some(c) = vinyl::rim_insert_color(cfg, &packs.color_list(vinyl::WHEEL_INSERTS)?) {
            for m in &mut scene.materials {
                m.set_rim_insert(c);
            }
        }
        paint_out = Some((job, map, t));
        // The licence plate (`__licenseplate__`): the carcfg's `LicenseBG` style and letters (mc3_assets::plate).
        let styles = mc3_assets::plate::parse_styles(&mc3_assets::overlay::read_to_string(assets.join("tune/vehicle/customdata/customplates.txt"))?);
        let plate = mc3_assets::plate::car_plate(&packs, &styles, cfg)?;
        scene.textures.push(mc3_assets::TextureData { width: plate.width as u32, height: plate.height as u32, rgba: plate.rgba(), mips: Vec::new(), ..Default::default() });
        let t = scene.textures.len() - 1;
        for m in scene.materials.iter_mut().filter(|m| m.slot.as_deref() == Some("__licenseplate__")) {
            m.base = Some(t);
        }
        // The logos (`__logo__`): the carcfg's `Logos` strips composed as FUN_002C966C does (mc3_assets::plate);
        // custom logo text (no shipped carcfg asks for it) keeps the preview colour.
        if mc3_assets::plate::custom_logo_text(cfg) {
            log::warn!("custom logo text: drawn as the preview colour (FUN_002C966C's font path not ported)");
        } else {
            let logos = mc3_assets::plate::car_logos(&packs, cfg)?;
            scene.textures.push(mc3_assets::TextureData { width: logos.width as u32, height: logos.height as u32, rgba: logos.rgba(), mips: Vec::new(), ..Default::default() });
            let t = scene.textures.len() - 1;
            for m in scene.materials.iter_mut().filter(|m| m.slot.as_deref() == Some("__logo__")) {
                m.base = Some(t);
            }
        }
    }
    let Some(choice) = choice else { return Ok((paint_out, None)) };
    let image = packs.clean(choice.index)?.context("no such vinyl")?;
    let info = packs.info(choice.index)?.context("no vinyl info")?;
    anyhow::ensure!(image.width > 0, "empty vinyl");
    let (a, b) = choice.colors(&packs, &info)?;
    let image = vinyl::VinylImage { palette: vinyl::recolour(&image.palette, info.keep_palette, a, b), ..image };
    // The damaged variant (root +0x08) the zone copy reads, when it has the vinyl's size.
    let damaged = packs.damaged(choice.index)?.filter(|d| (d.width, d.height) == (image.width, image.height)).map(|d| d.indices);
    scene.textures.push(mc3_assets::TextureData { width: image.width as u32, height: image.height as u32, rgba: image.rgba(), mips: Vec::new(), ..Default::default() });
    let t = scene.textures.len() - 1;
    let mut bound = 0;
    for m in &mut scene.materials {
        if let mc3_assets::Layer::CarPaint { vinyl, .. } = &mut m.layer {
            *vinyl = Some(t);
            bound += 1;
        }
    }
    anyhow::ensure!(bound > 0, "the car has no carpaint material (re-export it)");
    let texture = carsim::damage::VinylTexture {
        texture: t,
        width: image.width,
        height: image.height,
        clean: image.indices.clone(),
        indices: image.indices,
        palette: image.palette,
        damaged,
        dirty: std::cell::Cell::new(false),
    };
    Ok((paint_out, Some(texture)))
}

/// Everything the game simulates and draws, independent of the window (used by both window and --shot runs).
struct Game {
    city: Scene,
    car_scene: Option<Scene>,
    /// `--bench` profile (T-09): accumulated milliseconds of trains + debris, car update, physics step, chase camera.
    profile: Option<[f64; 4]>,
    /// Last `.reset` point used by the F5 debug teleport.
    teleport_index: usize,
    /// Real seconds of the last frame (for per-draw effects the game runs at 60 Hz).
    frame_dt: f32,
    /// The game clock (DAT_0070E524, seconds): zeroed at boot (0x4333D0) and advanced by each frame's time in
    /// FUN_00433440; copied into the shader waveform parameters every frame (0x1A3870).
    clock: f32,
    world: Option<World>,
    /// The variant's prop bodies in `world` (props.rs).
    props: Option<props::Props>,
    car: Option<Car>,
    chase: Option<ChaseCamera>,
    /// The car's chase camera tunes (`<vp>_chase1..4.camtrackcs`) and the selected camera index (player +0x48:
    /// 0 POV, 1..4 chase1..4; FUN_00517490 uses camera slot 9 + index).
    chase_tunes: Vec<Option<ChaseTune>>,
    /// The car's POV camera (`<vp>_pov.campovcs`, index 0).
    pov_tune: Option<(ChaseTune, PovTune)>,
    /// The car's reverse camera (`<vp>_reverse.camtrackcs`, slot 14) and, while LOOKBACK cuts to it, the chase
    /// camera it replaced (the game keeps its camera objects).
    reverse_tune: Option<ChaseTune>,
    /// The player's cinematic camera (player +0x4C, `<vp>_cinematic.camtrackcs`; `cinematic.rs`): its set-up state.
    /// While it is the view, `chase` is a camera built from its tune (`ChaseCamera::cinematic`).
    cinematic: Option<cinematic::Cinematic>,
    /// Player +0x284: the look-back slow motion (`tune/vehicle/lookback.timewarper`, FUN_0051C100), started while
    /// looking back in a jump (FUN_00515C80) and stopped on landing or release.
    lookback_warp: Option<(ability::TimeWarper, ability::WarpTune)>,
    /// Player +0x2C8: the explosion slow motion (`tune/vehicle/explosion.timewarper`, FUN_0051C4A0 at 0x5114BC),
    /// started by the wipeout camera's switch with the car damaged out (FUN_0051C190, 0x515E50) and stopped at the race
    /// end (FUN_00517808).
    explosion_warp: Option<(ability::TimeWarper, ability::WarpTune)>,
    /// The opponent the player drafted last step (its slipstream +0x48), for the trails' visibility.
    player_leader: Option<usize>,
    /// The slipstream trails' layer (`fx_ssttrail_smoke`, additive) and texture.
    trail_layer: Option<mc3_render::DynLayerId>,
    trail_texture: Option<(u32, u32, Vec<u8>)>,
    /// The player's camera effects (`tune/camera/default.camfx`, K-02).
    camfx: Option<camfx::CamFx>,
    /// The player's pad vibration object (veh +0x14, rumble.rs) and its clock (seconds of game frames).
    rumble: rumble::Rumble,
    rumble_clock: f64,
    saved_chase: Option<ChaseCamera>,
    /// Local players 2..N (M-01): their chase cameras and this frame's controls, by slot − 1. Their cars are
    /// `opponents` entries with `local` set.
    local_chase: Vec<ChaseCamera>,
    local_controls: Vec<Controls>,
    /// Their camera indices (0 POV, 1..4 chase1..4), as `cam_index`.
    local_cam_index: Vec<usize>,
    /// Their HUDs' splash queues (each local player's HUD +0x50 splash manager, as `splashes`).
    local_splashes: Vec<Vec<hud::SplashEvent>>,
    /// The first player's racer name (`race::local_player_name`; the other local players' are their records' `name`).
    player_name: String,
    /// The nickname without a profile (the options' +0x4F4 lives for the session; the options reset clears it, 0x4BC8DC).
    nickname: String,
    /// Their camera transitions (the old camera, time left, total), as `cam_blend`.
    local_blend: Vec<Option<(ChaseCamera, f32, f32)>>,
    /// Their camera effects (each player's own camFX, the player update 0x516460..0x516904) and, during a
    /// transition, the view they produced, as `camfx` / `blend_view`.
    local_camfx: Vec<Option<camfx::CamFx>>,
    local_blend_view: Vec<Option<(Vec3, Vec3, Vec3)>>,
    /// Their lap counters' last shown lap and best lap, as `lap_text`.
    local_lap_text: Vec<(i32, f32)>,
    /// Their LOOKBACK state and the camera the reverse camera replaced, as `looking_back` / `saved_chase`.
    local_looking: Vec<(bool, Option<ChaseCamera>)>,
    looking_back: bool,
    cam_index: usize,
    /// The camera options (settings `camera_shake` / `cinematic_camera`): player +0x51 gates the camFX (DrivingRumble
    /// and the apply), +0x50 the look-back camera's random yaw in the air (and so its slow motion).
    cam_shake: bool,
    cinematic_cam: bool,
    /// The local players' hill camera (player +0x52 from the `hill_camera` option) with the camFX's rise / pitch
    /// factors, all 0 with the option off (`Car::hill_cam`).
    hill_cam: [f32; 4],
    /// A camera transition in progress (FUN_0031F508): the previous camera (still updated), seconds left, total time.
    cam_blend: Option<(ChaseCamera, f32, f32)>,
    /// The transition camera's view after this step's camera effects (position, forward, up).
    blend_view: Option<(Vec3, Vec3, Vec3)>,
    fly: FlyCamera,
    use_chase: bool,
    car_model: Option<ModelId>,
    /// The race's opponent cars: car, model scene and its renderer model.
    opponents: Vec<OpponentCar>,
    /// The city road graph for the opponents' routes (`<assets>/city/<city>/<city>_city.aib`).
    ai_graph: Option<mc3_assets::roadgraph::RoadGraph>,
    /// The cops' shared wanted table (0x6D4F50).
    cop_wanted: cop::Wanted,
    /// The race's `CopImmune` circles (centre, radius).
    cop_immune: Vec<(Vec3, f32)>,
    /// The race's controlled ambients (race.md), added to the traffic when it loads.
    race_ambients: Vec<mc3_assets::race::ControlledAmbient>,
    /// The race's trigger manager (race +0x5C) and each racer's position at its last test (player, then opponents).
    triggers: Option<triggers::Triggers>,
    /// The race reset's kind-16 prepares, applied once the racers exist.
    racer_actions: Vec<triggers::Action>,
    /// The race's `ControlledTrain` records (position, speed) and the train each claimed with its direction
    /// (FUN_003EEA08), for kind-12 trigger events.
    race_trains: Vec<(Vec3, f32, Option<(usize, bool)>)>,
    /// Each racer's position at the start of the latest physics step (player first, then the opponents): the
    /// physics instance's car +0x68 → +0x44 (FUN_004DADB8 → FUN_004DB108), the trigger tests' "before" position.
    trigger_prev: Vec<Vec3>,
    /// The race's pickup records (race +0x80, `pickups`) and each racer's held powerup (vehicle +0x44 → +0x3C; player
    /// first, then the opponents).
    pickups: Option<pickups::Pickups>,
    held: Vec<u32>,
    /// Each racer's powerup holder state (vehicle +0x44: the shot and the applied effect; `powerups`), and the types'
    /// tunes (`weapons.mcpowerupmgr`).
    holders: Vec<powerups::Holder>,
    powerup_tunes: Vec<powerups::PowerupTune>,
    /// The collision groups a car in Stealth had (FUN_002F3860 keeps them in holder +0x20 / +0x24).
    stealth_groups: Vec<Option<rapier3d::prelude::InteractionGroups>>,
    /// The SuspensionDampCoefs (front, rear) a car in Bouncy had (holder +0x18 / +0x1C).
    bouncy_saved: Vec<Option<(f32, f32)>>,
    /// Powerup voice sounds for the audio side: (racer, voice, `bank:name`, position).
    powerup_car_sounds: Vec<(usize, u8, String, Vec3)>,
    /// Racers (0 the player, k + 1 opponent k) whose vehAudio is reset (FUN_002D0508) by the next audio update.
    audio_resets: Vec<usize>,
    /// Holder requests raised where the game's fields are borrowed (the elimination), run by the next `powerup_step`.
    pending_powerup_fx: Vec<powerups::Fx>,
    /// A frenzy race's state (type 18, `frenzy`).
    /// The career's name tables, unlocker and profile (a fresh one: the port keeps no career save yet).
    career: Option<(career::Tables, career::Unlocker, career::Profile)>,
    /// The profile's save (S-01, `--profile NAME`): its garage feeds the front end.
    save: Option<save::Save>,
    /// The statistics recorder DAT_00619DF8 (offline single-player).
    stats: stats::Stats,
    /// The play time since `ghTP` last took it (DAT_00614438: the main loop adds each frame's time, FUN_001A2830;
    /// the stats screen's activation FUN_00360C18 and the save FUN_004C7318 / 0x5144C8 add it in hours and clear it).
    play_time: f32,
    /// Whether the save has changes to write (FUN_001B1670: the options' changed byte +0x12924 = DAT_006F2CBC, set
    /// by every options setter through FUN_004BBFE8, or the career's +0x20).
    save_changed: bool,
    /// The save manager's name is `startsaving` (+0x293E0, FUN_0034FF00): autosave was switched on in the game
    /// options for a session without a save, which shows `autosave_on` until a save is made or the session goes on
    /// without one.
    start_saving: bool,
    /// Race state 10 was entered this frame (its enter FUN_003EE418 is the race's save point).
    save_point: bool,
    frenzy: Option<frenzy::Frenzy>,
    /// Last Man Out's elimination state (`lastman`): the lap flag race +0x12E0 and the racers in +0x12E4.
    last_man: Option<lastman::LastMan>,
    /// The roads' +0x20 the race's parse leaves (`traffic::race_road_density`); none without a race (the load's 0.08).
    road_density: Option<f32>,
    /// An autocross race's state (type 21, `autocross`).
    autocross: Option<autocross::Autocross>,

    /// The opponents' last `PreRace` call this frame (FUN_002D0170 from FUN_004031D0 / FUN_00403450), for the sound.
    pre_race_audio: Option<bool>,
    /// The pre-race rev curves (`tune/audio/prerace/prerace.data`, FUN_00206380) and the racers' shared hold state.
    prerace_curves: Vec<audio_mix::MixCurve>,
    prerace_shared: prerace::Shared,
    /// DAT_00618BFC: the race clock of the last ram (FUN_00415360; shared by all racers, 0 at load).
    last_ram: f32,
    /// The race object's +0xF0: audio event 10 (the race-over music) has been sent.
    race_over_music: bool,
    /// A career session (DAT_00619B00 = 2): the race or cruise the career root asked for.
    career_session: bool,
    /// The career's city and logo word at the load (`Args::career_logos`): the R* logos left to collect.
    career_logos: Option<(usize, u32)>,
    /// The R* logos collected this session (city, bit), for the career's `collect` (FUN_004C9468).
    logos_collected: Vec<(usize, u32)>,
    /// Race state +0x26: Go to Menus in career left the race through state 10 (the save, then the front end).
    to_menus: bool,
    /// Race state +0x38: state 11 ran the career's update and leave (here also: the menus exit ran).
    race_left: bool,
    /// The checkpoint mediator's tune (`checkpoint.mediator`).
    mediator_tune: difficulty::MediatorTune,
    /// Race +0x0D: the race's result was reported (FUN_003DDBB8: the career's event and the statistics).
    race_reported: bool,
    /// Race +0x0F: the career's post-race rewards were handled (FUN_003DD9B8, once per race).
    rewards_done: bool,
    /// The career difficulty ratio the load's mediator realised (FUN_003F65B8), for the race record.
    career_realised: Option<f32>,
    /// The rewards object's found list (+0x74) and paid flags (+0x9C) from the last `race_rewards`.
    reward_pages: Vec<(usize, bool)>,
    /// Race state 7's results screen was opened (FUN_003EE598 → race vt+0x100(1), once per state 7 entry).
    results_shown: bool,
    /// The career cruise's race offers (`cruise::Cruise`) and, once one is picked, its race clock from state 6
    /// (race type 1: 6 → 10 → 11, FUN_003ECB40).
    cruise: Option<cruise::Cruise>,
    cruise_clock: Option<race::RaceClock>,
    /// The cruise class's hookman fields (+0x12C8.., the flash latch DAT_00618B1C; `hookman::Hookmen`).
    hookmen: hookman::Hookmen,
    /// The race type the player's car's ability locks were computed with (FUN_002DF9A0 reads the current race's
    /// type, DAT_00619B10 +0x18), for the hookman's re-applies (`HookmanAi::relock`).
    locks_race_kind: Option<usize>,
    /// A hookman update ran FUN_002DF9A0 on the player's car this step: the locks are re-applied next step.
    relock: bool,
    /// The game step of the last tick (DAT_00618E20, what the race state's step +0x10 takes).
    step: f32,
    /// The player's trip meter (car +0x2C, `racestats::Trip`): a new player's car starts one (FUN_0050C910).
    trip: racestats::Trip,
    /// The race id (race +0x12B4, `racestats::race_id`; −1 = none), the session's city (DAT_00619B10 +0) and the
    /// player car's vehicle index (car +0x4C → +4, `vehicle.lst` order; none for a car outside it).
    race_id: i32,
    city_id: u16,
    vehicle_id: Option<u16>,
    /// The player's racer +0x5D (won) as the finish left it (the lap handler's vt+0x140 test).
    player_won: bool,
    /// The career's changed byte (+0x20), which FUN_001B1670 reads with the options' (App keeps it current).
    career_changed: bool,
    /// The race-end save point fell in a career session: the App writes the career's stream with the save.
    career_save_due: bool,
    /// The live places (racer +0x10, FUN_003DBD20): the player first, then the opponents.
    places: Vec<i32>,
    /// The race's lead offset tables (+0x744 ahead, +0x764 behind; FUN_003DC378 / FUN_003DC390): zero from the race
    /// constructor (0x3D2140) unless the race start's difficulty preset writes them (`difficulty`, AI-03).
    lead_offsets: ([f32; 8], [f32; 8]),
    /// The HUD splashes queued this race (FUN_00296758 indices into the splash manager's list) and the game clock
    /// when each was queued, in order.
    splashes: Vec<hud::SplashEvent>,
    /// The lap counter's last shown lap (+0xA4, setup 1) and best lap (+0xBC, setup −1), for its messages.
    lap_text: (i32, f32),
    /// The string tables (`<data>/strings`) for the splash texts.
    strings: strings::Strings,
    /// The race's `DontShowCountdown`.
    hide_countdown: bool,
    /// The image splashes' animations (for their sounds) and the game clock the sounds were last checked at.
    splash_anims: Vec<Option<hud::SplashAnim>>,
    splash_sound_clock: f32,
    accumulator: f32,
    /// Shift presses not yet given to a simulation step.
    pending_shift: (bool, bool),
    /// Collision-sound hits from the physics steps since the last sound update (`Car::impacts`).
    impacts: Vec<(f32, bool)>,
    /// HUD sounds to play (true) or stop (false) since the sound last took them.
    hud_sound_events: Vec<(&'static str, bool)>,
    /// Speech events the game raised since the sound last took them (FUN_001A4660: id, heli flag).
    speech_events: Vec<(u8, u32)>,
    /// Event 0x32's inputs (FUN_001BA780): the best local place, the racer count, a local racer out (+0x99), the
    /// current race record's (retry score, target) and whether the car can upgrade.
    race_result_speech: Option<(i32, i32, bool, Option<(f32, f32)>, bool)>,
    /// The career's garage speech pools were built for this game (FUN_001B9778 → FUN_001B89B0).
    garage_speech_loaded: bool,
    /// The pedestrians' dive lines (event 0x24): the female flag and player 0's car speed.
    ped_speech: Vec<(bool, f32)>,
    /// FUN_001B91F8's hookman pools to load into the speech manager (city, hookman, name), set at a career cruise load.
    hookman_speech: Option<Vec<(i32, i32, String)>>,
    /// The HUD reset FUN_00272690 ran this step (the lost follower): its sound part on the next audio update.
    hud_reset: bool,
    /// The death surface's `Impacts_2:SPLASH` (FUN_001BB508) is due on the next audio update.
    death_sound: bool,
    /// The pause object's race-over byte +0xE9 (DAT_00617ADC +0xC → +0xC), set by the death surface (FUN_001BB508)
    /// and the in-fluid recovery: the pause shows `RaceOverScreen` without `Continue…` (with the racer's finish).
    race_lost: bool,
    /// The in-fluid recovery's FUN_003460A0 is due: the pause opens.
    race_lost_pause: bool,
    /// The same reset's local map part (FUN_00286840), taken by player 0's next HUD input.
    map_zoom_reset: std::cell::Cell<bool>,
    /// E-04 render interpolation: the chassis pose and chase camera (position, direction) before the last physics
    /// step; rendering blends them with the current state by accumulator / step.
    prev_pose: Option<(Vec3, glam::Quat)>,
    prev_cam: Option<(Vec3, Vec3)>,
    env: Option<Environment>,
    city_model: Option<ModelId>,
    /// The loaded city (game state 0): its scene file and the garage flag its props were placed for (`garage_props`).
    /// A later load in the same world keeps it (FUN_001A6050 / FUN_001A6798 / FUN_001A6470 keep state 0 when the
    /// set-up's city, time and weather are unchanged): `take_city`. None after a variant switch.
    city_key: Option<(String, bool)>,
    /// This game's city was kept from the last one (its uploaded model is reused, `upload`).
    city_kept: bool,
    /// (city, time, weather) parsed from the scene name, e.g. atlanta / midnight / clear; enables switching.
    variant: Option<(String, String, String)>,
    scene_dir: std::path::PathBuf,
    tune_dir: Option<String>,
    car_path: Option<String>,
    /// The cheat globals (G-12, cheats.rs), entered with the console's `cheat <code>`.
    cheats: cheats::Cheats,
    car_tune: Option<crate::carsim::tune::CarTune>,
    /// The city's trains (F-43), when it has any and their data is exported.
    trains: Option<trains::CityTrains>,
    /// The variant's ambient traffic (AI-02), when its density file and models are exported.
    traffic: Option<traffic::CityTraffic>,
    /// The traffic cars' bodies (V-07, `traffic_body`), made with the first physics step after the traffic loads.
    traffic_bodies: Option<traffic_body::TrafficBodies>,
    /// The traffic's loose parts' 32 level records (`traffic_parts`, FUN_0022D070), made with the traffic bodies;
    /// Some(None) when agro_chunk0's bound is missing.
    traffic_parts: Option<Option<traffic_parts::PartBodies>>,
    /// Their models `agro_chunk0..2` (DAT_00615840), `PART_COPIES` instances each.
    part_models: Vec<(Scene, Option<ModelId>)>,
    /// The traffic's sound slots (DAT_006157C0, traffic.md "Traffic sounds") and the pool slots hit hard enough this
    /// frame to take one (the contact callback's FUN_00216AD8).
    traffic_sound: traffic_sound::TrafficSound,
    /// MenuHud's in-race `CM_Hud_On` / `_Off` (front end +0xEA + player, 1 at boot per PCSX2; FUN_00352180 flips it and
    /// FUN_00272BF8 → FUN_00272A28 hides the HUD's elements). The front end is rebuilt per race, so each load sets it.
    hud_on: bool,
    /// The player's car config bytes (+0xD3 rear grip, +0xD4 front grip, +0xD5 aero damping; carsim::CarSim::set_grip).
    grip: [i8; 3],
    /// MenuPause +0x120: set by the in-race tuner's activation (FUN_00352B90), cleared by its exit (FUN_00353218).
    /// While set the pause (FUN_003460A0) opens on the tuner (screen 0x3A) rather than the pause list (2), unless the
    /// race is over (front end +0xE9): the tuner's test drive. MenuPause is built per race, so each load clears it.
    tuning: bool,
    /// Race flag +0x0D (FUN_0037E008): cleared by the in-race tuner, so the pause offers no replay until a restart.
    replay_ready: bool,
    traffic_hits: Vec<(usize, f32)>,
    /// The body chunks (DAT_0061458C, chunks.rs) and their three models.
    chunks: chunks::Chunks,
    chunk_models: Vec<(Scene, Option<ModelId>)>,
    /// The impact sparks (DAT_00694E58, sparks.rs), the last update's draw list, the fixed-step carry, their
    /// texture `fx_spark` (DAT_00614694) and additive layer, and whether they streak (one local player).
    sparks: sparks::Sparks,
    spark_list: Vec<usize>,
    spark_carry: f32,
    /// The particle library's frame flag (DAT_00614704 byte +0, FUN_001D97E0 once a game step).
    particle_flag: particles::LibraryFlag,
    spark_texture: Option<(u32, u32, Vec<u8>)>,
    spark_layer: Option<mc3_render::DynLayerId>,
    /// The tyre tracks' texture (`tire_track`, DAT_00715528[1]) and layer.
    track_texture: Option<(u32, u32, Vec<u8>)>,
    track_layer: Option<mc3_render::DynLayerId>,
    spark_streaks: bool,
    /// The traffic window glass (emitter DAT_00615834: `tune/vehicle/ambientWindowGlass`, 256 particles,
    /// `fx_ambient_glass`, BlendSet 0) and its layer.
    glass: Option<particles::Emitter>,
    glass_texture: Option<(u32, u32, Vec<u8>)>,
    glass_layer: Option<mc3_render::DynLayerId>,
    /// The traffic contact's body bits (emitter DAT_00615838: `tune/vehicle/ambientBodyChunk`, 256 particles,
    /// `fx_ambient_body_chunk`, BlendSet 0) and its layer.
    body_bits: Option<particles::Emitter>,
    body_bit_texture: Option<(u32, u32, Vec<u8>)>,
    body_bit_layer: Option<mc3_render::DynLayerId>,
    /// The traffic tyre smoke (emitter DAT_00615830: `tune/vehicle/ambientTireSmoke`, 256 particles,
    /// `fx_smoke_particle`, BlendSet 0) and its layer.
    tyre_smoke: Option<particles::Emitter>,
    tyre_smoke_texture: Option<(u32, u32, Vec<u8>)>,
    tyre_smoke_layer: Option<mc3_render::DynLayerId>,
    /// The city's road reflectors (F-44): studs, their model (one instance per stud slot) and its renderer id.
    reflectors: Option<(reflectors::ReflectorField, Scene, Option<ModelId>)>,
    /// The roadside debris (X-19) and its texture (`<c>_shared_particle`, uploaded once per city).
    debris: Option<debris::RoadsideDebris>,
    /// The variant's placed city lights (`resources/prop/<stem>_props.pck`, `_garage_props` in the garage), for the
    /// car paint's reflected lights.
    light_grid: Option<lightrig::LightGrid>,
    /// `--garage`: the garage (DAT_00619B00 = 5), whose prop library is `<stem>_garage_props` (FUN_00391DC0).
    garage: bool,
    /// The garage's camera (`--garage`), run by `App::garage_camera`.
    garage_cam: Option<GarageLive>,
    /// The props library's lit props and the parFileIO sizes their glows use (R-15, `propglow`).
    prop_glows: Option<(propglow::PropGlows, propglow::Params)>,
    /// The variant's rig parameters and `mAmbientVehicleModifier` (parFileIO +0x50, the car rig's intensity).
    rig_params: Option<(lightrig::RigParams, f32)>,
    /// The player car rig's own parFileIO values: `m_ambientScale` (root +0x144), `m_staticLightYOffset` (+0x134),
    /// `m_staticLightColor` (+0x138).
    car_rig_par: Option<(f32, f32, Vec3)>,
    /// The player car's light rig (FUN_002FB3B0), updated each game step.
    car_rig: lightrig::CarRig,
    /// The player's rider model (`rider_setup`), when the car is a two-wheeler.
    player_rider: Option<CutsceneActor>,
    /// The player car's zone dents (FUN_002C7730 per zone), for the carpaint deformation.
    car_dents: [f32; 16],
    /// The player's special-ability gauge (player +0xEC), by the car's vehicle class.
    ability: Option<ability::Gauge>,
    /// The HUD colour (FUN_00271E30): the carcfg's `HudColor` from decal.pck root +0x84, or the custom wheel colour.
    hud_color: [f32; 4],
    /// DAT_00614434, the time warp applied to the next frame's step.
    time_scale: f32,
    /// The replay object DAT_00614514 (X-22, replay.rs): its recorder, made by every race load (FUN_001BAE50) and
    /// recording from the play state's enter. None in the headless `--shot` runs.
    replay: Option<Box<replay::Recorder>>,
    /// Pause-manager state 3: the replay plays this race.
    replaying: bool,
    /// R+0x38: the replay ended (FUN_001BAEC8).
    replay_ended: bool,
    /// The race reached state 6 and 3.1 s passed in the replay (FUN_003ECB40 case 6, state 3).
    replay_race_end: bool,
    /// The (time warp, frame step) of this frame as recorded or replayed (App_UpdateWorld / FUN_00433440).
    replay_step: Option<(f32, f32)>,
    /// The last checkpoint's `Arrow` value (race def; the replay's finish shot, FUN_0051DD38 +0x128).
    finish_arrow: f32,
    /// The car's paint job, its paint map without lights (PS2 units) and the map's texture index in the car scene.
    car_paint: Option<(mc3_assets::paint::PaintJob, Vec<u8>, usize)>,
    /// The playing cutscene (F-51); it drives the camera until its `ENDSCENE`.
    cutscene: Option<cutscene::Cutscene>,
    /// The cutscene's actors drawn as skinned characters (F-51): entity name, its rider model, skin and model id.
    cutscene_actors: Vec<CutsceneActor>,
    /// The pedestrians (F-21, `peds`): the spawner and its bodies / clips (`load_peds`).
    peds: Option<peds::Peds>,
    ped_assets: Option<PedAssets>,
    /// The previous city's pedestrian models, hidden at the next `sync`.
    stale_ped_models: Vec<ModelId>,
    /// Race +0x70C / +0x6F4 / +0x700: the `FinishingCutScene` entry for the racer count (FUN_003D8A88), its
    /// directory and placement; the outro FUN_003DF7B0 runs when there is one.
    outro: Option<(std::path::PathBuf, Vec3, Vec3)>,
    /// The `--race` progress and its clock (DAT_00619DB8).
    race: Option<(race::RaceProgress, race::RaceClock)>,
    /// The race's pre-race camera (race +0x730) and its current view (position, rows).
    pre_race_cam: Option<race::PreRaceCamera>,
    pre_race_view: Option<(Vec3, [Vec3; 3])>,
    /// `CameraTransition` and the switch back to the player's camera (FUN_00517490(2.0, view, 3)): the pre-race
    /// view it blends from and the time left (None before the switch).
    pre_race_transition: u8,
    pre_race_blend: Option<(Vec3, Vec3, f32)>,
    /// Checkpoint markers: the style, one part state per checkpoint, and the flare / flare-top / short-flare models
    /// (one slot per checkpoint each).
    marker_style: markers::Style,
    marker_parts: Vec<markers::Part>,
    marker_models: Vec<(Scene, Option<ModelId>)>,
    /// The racers' world icons (FUN_002FF480): the `mcIconGlobal` colours and `fx_opponent_icon` (one copy per icon
    /// slot, sized at the upload).
    icon_params: icons::Params,
    icon_model: Option<(Scene, Option<ModelId>)>,
    /// The race's props (`numBangers`, W-04) and their models per pack (`<scene>/props/<stem>_<pack>.glb`), placed.
    race_bangers: Vec<mc3_assets::race::Banger>,
    /// The race's `FinishingGrid` places (race +0x714, `Race::finish_spot`): position and heading per racer.
    finishing_grid: Vec<(Vec3, f32)>,
    banger_models: Vec<(Scene, Option<ModelId>)>,
    /// The race props' bodies (`props::Props` JSON layout) for `load_race_props`, and the bodies once made: their
    /// render instances are the banger model's `…#prop<u32::MAX>.<k>@…` parts.
    race_body_json: Option<serde_json::Value>,
    race_props: Option<props::Props>,
    /// The props' activation sounds since the last sound update (source 0 the city's, 1 the race's).
    prop_sounds: Vec<(u8, props::SoundEvent)>,
    /// The HUD's 3D arrow (hud.md "3D arrow"): its tune, model and the model's matrix this frame (None: not drawn).
    hud_arrow: Option<(hud::ArrowTune, Scene, Option<ModelId>)>,
    hud_arrow_matrix: Option<glam::Mat4>,
    /// The in-race pause menu is up (DAT_00619958 +9): the HUD manager draw then skips the arrow and elements.
    pub hud_paused: bool,
    /// The sense-of-speed object (DAT_00614714) with the glow object's blur fields (R-16, `senseofspeed`): the Agro
    /// blend advances in the tick, the rest runs in the view's frame.
    sense_of_speed: Box<std::cell::RefCell<senseofspeed::SenseOfSpeed>>,
    /// The player car's neon underglow (R-12) and its two textures (`fx_car_neon_glow`, `vp_shadow`) and layers.
    neon: Option<neon::Neon>,
    neon_textures: Vec<(u32, u32, Vec<u8>)>,
    neon_layers: Option<(mc3_render::DynLayerId, mc3_render::DynLayerId)>,
    /// The car exhaust effect's nitro emitters, their sheet (`fx_carparticles_4x4`) and layer, and last frame's nitro
    /// firing state (for the start / end edges, FUN_002ED7D0 / FUN_002ED7F0).
    exhaust: Option<exhaust::ExhaustFx>,
    exhaust_texture: Option<(u32, u32, Vec<u8>)>,
    exhaust_layer: Option<mc3_render::DynLayerId>,
    exhaust_smoke_layer: Option<mc3_render::DynLayerId>,
    /// The tyre surface particles (FUN_001F5E50) and their layer (the white fallback texture).
    wheel_fx: Option<wheel_fx::WheelFx>,
    wheel_fx_layer: Option<mc3_render::DynLayerId>,
    /// The car effect's water parts (particles.md "Water"): the player's (built with +0x95, a local player offline),
    /// the `tune/vehicle` params every car's copy is built from, the statics DAT_006162CC / DAT_006162D0 and the wakes'
    /// sheet `fx_trailparticle` and layer.
    water: Option<water::WaterFx>,
    water_tunes: Option<water::WaterTunes>,
    water_shared: water::SharedCarry,
    water_trail_texture: Option<(u32, u32, Vec<u8>)>,
    water_trail_layer: Option<mc3_render::DynLayerId>,
    debris_texture: Option<(u32, u32, Vec<u8>)>,
    /// The variant's particle fog (F-35, `resources/city/<variant>_fog.pck`) and its texture `fx_particlefog_particle`.
    fog: Option<mc3_assets::fogpack::FogPack>,
    /// The city's `.occlude` occluders and the last view's selection (R-06).
    occluders: Option<mc3_assets::occlude::Occluders>,
    /// The city draw's visibility (R-06, `cityvis`): the variant pack's PVS and the views' lists.
    city_vis: Option<cityvis::CityVis>,
    /// Per city scene instance, its prop in the library (`prop_glows`' props), for the mesh passes' collection;
    /// built on first use for the current city scene (None: rebuild).
    city_prop_parts: Option<Vec<Option<usize>>>,
    occluder_view: occlusion::OccluderView,
    fog_texture: Option<(u32, u32, Vec<u8>)>,
    /// Renderer dynamic layers (debris; fog normal / additive), rebuilt when `layers_dirty`.
    debris_layer: Option<mc3_render::DynLayerId>,
    fog_layers: Option<(mc3_render::DynLayerId, mc3_render::DynLayerId)>,
    /// The view's rain (R-16, `tune/effects/<variant>.mcrain`, rainy variants), its texture `fx_splash` and layer.
    rain: Option<rain::Rain>,
    rain_texture: Option<(u32, u32, Vec<u8>)>,
    rain_layer: Option<mc3_render::DynLayerId>,
    /// The view's "snow" (R-16, `tune/weather/snow/<city>_<time>.snow`, rainy variants): its texture and layer.
    snow: Option<snow::Snow>,
    snow_texture: Option<(u32, u32, Vec<u8>)>,
    snow_layer: Option<mc3_render::DynLayerId>,
    /// The checkpoint markers' ground discs (untextured, normal blend).
    marker_layer: Option<mc3_render::DynLayerId>,
    /// The pickups' draw (abilities.md "Draw", FUN_00553618): the 15 type tunes, the textures (glow, bubble, the 15
    /// icons; `None` when missing), their layers (the same order, then the untextured fan) and `hud_powerup`.
    pickup_tunes: Vec<pickups::DrawTune>,
    /// Each type's `SoundEffects.PlayerStart` from `powerup/weapons.mcpowerupmgr` (object +0x1D), played by the notice.
    pickup_start_sounds: Vec<String>,
    /// Powerup sounds queued by the race update for the audio side (`bank:name`).
    powerup_sound_events: Vec<String>,
    pickup_textures: Vec<Option<(u32, u32, Vec<u8>)>>,
    pickup_layers: Vec<Option<mc3_render::DynLayerId>>,
    pickup_model: Option<(Scene, Option<ModelId>)>,
    /// The checkpoint markers' glows (FUN_00255458): the `fx_hlight_glow` and `fx_starpattern` textures and their
    /// additive layers.
    glow_textures: Vec<(u32, u32, Vec<u8>)>,
    /// The car environment map's backdrop (FUN_00561540, manager +0x34): `fx_static_envmap_garage` in the garage,
    /// else `fx_static_envmap_night`.
    env_backdrop: Option<(u32, u32, Vec<u8>)>,
    glow_layers: Option<(mc3_render::DynLayerId, mc3_render::DynLayerId)>,
    /// Passes 3 and 4 (`fx_glowstar` +0x13C, `fx_glowcone` +0x138), for the prop lights.
    prop_glow_layers: Option<(mc3_render::DynLayerId, mc3_render::DynLayerId)>,
    /// The player car's light groups for their road reflections (FUN_00310BE8 → FUN_00255CD8), the
    /// `fxltglow_dry_weather` texture and its additive layer.
    car_lights: Option<glow::CarLights>,
    /// The traffic models' lamps (FUN_0021F98C), per traffic model.
    traffic_lamps: Vec<glow::TrafficLamps>,
    /// The car's headlight colour (lights +0xC0, FUN_0030FC08: `m_hasXenonHeadlights` of its `default.mccarcustom`).
    head_color: glam::Vec4,
    /// The car draw object's +0x13E: HEADLIGHTS held last frame (FUN_002F7608's press test).
    headlights_held: bool,
    reflection_texture: Option<(u32, u32, Vec<u8>)>,
    reflection_layer: Option<mc3_render::DynLayerId>,
    layers_dirty: bool,
    debris_rand: sound::GameRand,
    /// The last rendered view-projection, for the debris spawner's frustum test (FUN_00531710), and the camera's
    /// position (DAT_70000640, the world labels' distance fades).
    last_view_proj: Option<glam::Mat4>,
    last_eye: Vec3,
    /// The world labels of this update (FUN_003E91B8, the career cruise's race labels), drawn before the HUD, and
    /// their colour (0x6D4EF0, GU-135: the ingame `pausemenulist.ui` `RegColor`), read at the first use.
    world_labels: Vec<worldlabel::Label>,
    label_color: Option<[f32; 3]>,
}

const CITIES: [&str; 4] = ["atlanta", "detroit", "sd", "tokyo"];
const TIMES: [&str; 3] = ["dawn", "dusk", "midnight"];
const WEATHERS: [&str; 3] = ["clear", "cloudy", "rainy"];

impl Game {
    /// MenuModeSelect's item conditions (FUN_00353FC0): no network adapter (M-03), and the garage's car count
    /// DAT_006E08FC from the loaded save (capped at the 30 slots, as `Save::garage` loads it).
    fn main_menu_context(&self) -> frontend::MainMenuContext {
        let garage_cars = self.save.as_ref().map_or(0, |s| s.garage.len().min(crate::garage::GARAGE_SLOTS));
        frontend::MainMenuContext { network: false, garage_cars }
    }

    /// A matched cheat code's effects (FUN_0034A4B0's branches, cheats.md), with a note for the ones the engine does
    /// not show yet.
    fn apply_cheat(&mut self, c: cheats::Cheat) -> Option<&'static str> {
        self.cheats.apply(c);
        match c {
            // FUN_002D2CC8 reads the flag on every contact.
            cheats::Cheat::OnTheRoad => {
                if let Some(car) = &mut self.car {
                    car.no_damage = true;
                }
                None
            }
            // The vehicle setup (0x51038C → FUN_0050FC20) picks and loads the ability; a loaded car takes it at once
            // by loading it again.
            cheats::Cheat::ForceAbility(_) | cheats::Cheat::HyperAgro => {
                if let Some(path) = self.car_path.clone() {
                    self.ability = load_ability(self.tune_dir.as_deref(), &path, &self.cheats, self.local_controls.is_empty());
                }
                None
            }
            // The profile's money (+0xAC0): − 1 while above 0, + 1 while at most 99999.
            cheats::Cheat::Money(d) => match &mut self.save {
                Some(s) => {
                    if (d < 0 && s.money > 0) || (d > 0 && s.money <= 99_999) {
                        s.money += d;
                    }
                    None
                }
                None => Some("no profile loaded: the money cheat has nothing to change"),
            },
            cheats::Cheat::Unlock => None,
            _ => Some("no engine effect yet (cheats.md)"),
        }
    }

    /// A save of the profile (FUN_001B0068's `SaveCareerData`): the engine writes the loaded save with the
    /// statistics table and clears the changed flag.
    /// The save manager has a name (+0x293E0 non-empty): a loaded or made save, or `startsaving`; the game options
    /// then show `autosave_on`.
    fn autosave_on(&self) -> bool {
        self.save.is_some() || self.start_saving
    }

    fn store_save(&mut self, why: &str) {
        let Some(s) = &mut self.save else { return };
        s.set_stats(&self.stats);
        let Some(dir) = save::Save::dir() else { return };
        match s.store(&save::Save::file(&dir, &s.profile)) {
            Ok(()) => {
                log::info!("save {} written ({why})", s.profile);
                self.save_changed = false;
            }
            Err(e) => log::warn!("save {}: {e:#}", s.profile),
        }
    }

    /// A car's vehicle index (car +0x4C → +4: its `vehicle.lst` position).
    fn vehicle_index(&self, vp: &str) -> Option<u16> {
        let (t, ..) = self.career.as_ref()?;
        t.vehicles.iter().position(|v| v.eq_ignore_ascii_case(vp)).map(|v| v as u16)
    }

    /// FUN_003DDC70 for result `e` (`racestats::record`): the career's counts, then per local player (the player, then
    /// the other local players, M-01) the wins, the race's time records and the trip meter's flush (FUN_00514358).
    fn race_stats(&mut self, e: i32) {
        let Some((p, _)) = &self.race else { return };
        let kind = p.race_type;
        let slot = |r: &race::Racer, won: bool, place: i32, vehicle: Option<u16>| racestats::Slot {
            won,
            finished: r.finished.is_some(),
            time: r.finished.unwrap_or(0.0),
            best_lap: r.best_lap,
            best_lap_distance: r.best_lap_trip,
            place,
            vehicle,
        };
        let player = slot(&p.racer, self.player_won, self.places.first().copied().unwrap_or(1), self.vehicle_id);
        racestats::record(&mut self.stats, e, self.career_session, kind, self.race_id, &player, &self.trip);
        if self.car.is_some() {
            self.trip.flush(&mut self.stats, self.city_id, self.vehicle_id, &mut self.play_time);
        }
        for i in 0..self.opponents.len() {
            let Some(trip) = self.opponents[i].trip else { continue };
            let vehicle = self.vehicle_index(&self.opponents[i].vp);
            let place = self.places.get(i + 1).copied().unwrap_or(1);
            let s = slot(&self.opponents[i].progress.racer, self.opponents[i].won, place, vehicle);
            racestats::record(&mut self.stats, e, false, kind, self.race_id, &s, &trip);
            let mut t = trip;
            t.flush(&mut self.stats, self.city_id, vehicle, &mut self.play_time);
            self.opponents[i].trip = Some(t);
        }
    }

    /// The player's teardown FUN_00511588 flushes the trip meters (FUN_00514358) when a world is left.
    fn flush_trips(&mut self) {
        if self.car.is_some() {
            self.trip.flush(&mut self.stats, self.city_id, self.vehicle_id, &mut self.play_time);
        }
        for i in 0..self.opponents.len() {
            let Some(mut t) = self.opponents[i].trip else { continue };
            let vehicle = self.vehicle_index(&self.opponents[i].vp);
            t.flush(&mut self.stats, self.city_id, vehicle, &mut self.play_time);
            self.opponents[i].trip = Some(t);
        }
    }

    /// FUN_003EE418, race state 10's enter: with one local player (session +0x50) outside a replay, offline
    /// (DAT_00619D5C +0x10 < 0), a save with changes (FUN_001B1670) and a save loaded (the save manager's name
    /// +0x293E0, set when a save is loaded or made) the profile is saved (FUN_001B0068(…, 1, 0, 0, 0, 0)); the
    /// front end's +0x21A records whether it was (the save message, not ported).
    fn race_save_point(&mut self) {
        // FUN_001B1670: the options' changed byte DAT_006F2CBC or the career's +0x20.
        if !self.local_controls.is_empty() || !(self.save_changed || self.career_changed) || !self.autosave_on() {
            return;
        }
        if self.career_session && self.save.is_some() {
            self.career_save_due = true;
            return;
        }
        if self.save.is_none() {
            // `startsaving` names no card directory: the write fails (-0x10) and the save message is
            // `IO_JustActivatedSaving_Error` (FUN_00332780 / FUN_00577D20 test FUN_001AFF18).
            log::info!("race end: {}", self.strings.get("IO_JustActivatedSaving_Error"));
            return;
        }
        self.store_save("race end");
    }

    fn load(args: &Args) -> Result<Game> {
        Self::load_keeping(args, None)
    }

    /// `load` with the city scene kept from the running game (`take_city`), as the game's reloads keep game state 0.
    fn load_keeping(args: &Args, kept: Option<Scene>) -> Result<Game> {
        // The replay's reload starts from the seeds the recorded load started from (GU-122: the engine's load draws
        // what the game's state-3 reload FUN_001A6798(app, 0) keeps), so its draws repeat.
        if let Some(r) = &args.replay_seed {
            engine_sound::set_sim_seed(r.load_sim);
            sound::set_shared_seed(r.load_shared);
        }
        let load_seeds = (engine_sound::sim_seed(), sound::shared_seed());
        let mut game = Self::load_scene(args, kept)?;
        if let Some(r) = &mut game.replay {
            (r.seeds.load_sim, r.seeds.load_shared) = load_seeds;
        }
        Ok(game)
    }

    fn load_scene(args: &Args, kept: Option<Scene>) -> Result<Game> {
        let t = Instant::now();
        let city_kept = kept.is_some();
        let city = match kept {
            Some(city) => city,
            None => {
                let mut city = Scene::load(&args.scene)?;
                if let Some(stem) = std::path::Path::new(&args.scene).file_stem().and_then(|s| s.to_str()) {
                    city.scale_pass_colors(mc3_assets::Pass::Additive, additive_slot_color(args.tune.as_deref(), stem));
                }
                if args.garage {
                    garage_props(&mut city, &args.scene);
                }
                city
            }
        };
        log::info!(
            "{}{}: {} meshes, {} materials, {} textures, {} instances, {} triangles ({:.1}s)",
            args.scene,
            if city_kept { " (kept)" } else { "" },
            city.meshes.len(),
            city.materials.len(),
            city.textures.len(),
            city.instances.len(),
            city.triangle_count(),
            t.elapsed().as_secs_f32()
        );
        let mut game = Game::load_rest(Game::base(args, city), args)?;
        game.city_key = Some((args.scene.clone(), args.garage));
        game.city_kept = city_kept;
        Ok(game)
    }

    /// The city scene for a load with `args` when it is in this game's world (same scene file and garage props):
    /// taken out, as the old game is neither updated nor drawn behind the loading screen; its uploaded model goes to
    /// the new game at the swap.
    fn take_city(&mut self, args: &Args) -> Option<Scene> {
        let key = (args.scene.clone(), args.garage);
        (self.city_model.is_some() && self.city_key.as_ref() == Some(&key)).then(|| {
            self.city_key = None;
            std::mem::take(&mut self.city)
        })
    }

    /// The game's state for a city scene before the rest of the load (also the placeholder while loading).
    fn base(args: &Args, city: Scene) -> Game {
        let save = args.profile.as_deref().and_then(load_profile);
        Game {
            fly: args.camera.unwrap_or_else(|| overview(&city)),
            garage: args.garage,
            garage_cam: None,
            city,
            car_scene: None,
            world: None,
            car: None,
            chase: None,
            chase_tunes: Vec::new(),
            pov_tune: None,
            reverse_tune: None,
            lookback_warp: None,
            explosion_warp: None,
            player_leader: None,
            trail_layer: None,
            trail_texture: None,
            camfx: None,
            rumble: rumble::Rumble::default(),
            rumble_clock: 0.0,
            saved_chase: None,
            local_chase: Vec::new(),
            local_controls: Vec::new(),
            local_cam_index: Vec::new(),
            local_looking: Vec::new(),
            local_splashes: Vec::new(),
            player_name: String::new(),
            nickname: String::new(),
            local_lap_text: Vec::new(),
            local_blend: Vec::new(),
            local_camfx: Vec::new(),
            local_blend_view: Vec::new(),
            looking_back: false,
            cam_index: 1,
            cam_shake: args.settings.camera_shake,
            cinematic_cam: args.settings.cinematic_camera,
            hill_cam: [0.0; 4],
            cam_blend: None,
            cinematic: None,
            blend_view: None,
            use_chase: false,
            car_model: None,
            opponents: Vec::new(),
            ai_graph: None,
            cop_wanted: cop::Wanted::default(),
            cop_immune: Vec::new(),
            race_ambients: Vec::new(),
            triggers: None,
            racer_actions: Vec::new(),
            race_trains: Vec::new(),
            trigger_prev: Vec::new(),
            pickups: None,
            held: Vec::new(),
            holders: Vec::new(),
            powerup_tunes: Vec::new(),
            stealth_groups: Vec::new(),
            bouncy_saved: Vec::new(),
            powerup_car_sounds: Vec::new(),
            audio_resets: Vec::new(),
            pending_powerup_fx: Vec::new(),
            career: None,
            save: save.clone(),
            stats: match (&args.stats_record, &save) {
                (Some(text), _) => stats_by_hand(text),
                (None, Some(s)) => s.stats(),
                (None, None) => stats::Stats::new(),
            },
            play_time: 0.0,
            save_changed: false,
            start_saving: false,
            save_point: false,
            frenzy: None,
            last_man: None,
            road_density: None,
            autocross: None,
            pre_race_audio: None,
            prerace_curves: Vec::new(),
            prerace_shared: prerace::Shared::default(),
            last_ram: 0.0,
            race_over_music: false,
            career_session: false,
            career_logos: None,
            logos_collected: Vec::new(),
            race_reported: false,
            rewards_done: false,
            career_realised: None,
            reward_pages: Vec::new(),
            results_shown: false,
            cruise: None,
            cruise_clock: None,
            hookmen: hookman::Hookmen::default(),
            locks_race_kind: None,
            relock: false,
            step: 0.0,
            mediator_tune: difficulty::MediatorTune::default(),
            to_menus: false,
            race_left: false,
            trip: racestats::Trip::default(),
            race_id: -1,
            city_id: 0,
            vehicle_id: None,
            player_won: false,
            career_changed: false,
            career_save_due: false,
            places: Vec::new(),
            lead_offsets: ([0.0; 8], [0.0; 8]),
            splashes: Vec::new(),
            lap_text: (1, -1.0),
            strings: strings::Strings::default(),
            hide_countdown: false,
            splash_anims: Vec::new(),
            splash_sound_clock: 0.0,
            accumulator: 0.0,
            pending_shift: (false, false),
            impacts: Vec::new(),
            speech_events: Vec::new(),
            race_result_speech: None,
            garage_speech_loaded: false,
            ped_speech: Vec::new(),
            hookman_speech: None,
            hud_reset: false,
            death_sound: false,
            race_lost: false,
            race_lost_pause: false,
            map_zoom_reset: std::cell::Cell::new(false),
            hud_sound_events: Vec::new(),
            prev_pose: None,
            prev_cam: None,
            env: std::path::Path::new(&args.scene).file_stem().and_then(|s| s.to_str()).and_then(|stem| Environment::load(args.tune.as_deref(), stem)),
            city_model: None,
            city_key: None,
            city_kept: false,
            variant: std::path::Path::new(&args.scene).file_stem().and_then(|s| s.to_str()).and_then(|stem| {
                let parts: Vec<&str> = stem.split('_').collect();
                (parts.len() == 3 && CITIES.contains(&parts[0])).then(|| (parts[0].to_owned(), parts[1].to_owned(), parts[2].to_owned()))
            }),
            scene_dir: std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default(),
            tune_dir: args.tune.clone(),
            car_path: args.car.clone(),
            cheats: cheats::Cheats::default(),
            car_tune: load_car_tune(args),
            trains: None,
            traffic: None,
            traffic_bodies: None,
            traffic_parts: None,
            part_models: Vec::new(),
            traffic_sound: traffic_sound::TrafficSound::new(String::new()),
            hud_on: true,
            grip: args.grip.unwrap_or([100; 3]),
            tuning: false,
            replay_ready: true,
            traffic_hits: Vec::new(),
            chunks: chunks::Chunks::default(),
            chunk_models: Vec::new(),
            sparks: sparks::Sparks::default(),
            spark_list: Vec::new(),
            spark_carry: 0.0,
            particle_flag: Default::default(),
            spark_texture: None,
            spark_layer: None,
            track_texture: None,
            track_layer: None,
            spark_streaks: args.players < 2,
            glass: None,
            glass_texture: None,
            glass_layer: None,
            body_bits: None,
            body_bit_texture: None,
            body_bit_layer: None,
            tyre_smoke: None,
            tyre_smoke_texture: None,
            tyre_smoke_layer: None,
            reflectors: None,
            debris: None,
            light_grid: None,
            prop_glows: None,
            rig_params: None,
            car_rig_par: None,
            car_rig: lightrig::CarRig::default(),
            player_rider: None,
            car_dents: [args.dent.unwrap_or(0.0); 16],
            ability: args.car.as_deref().and_then(|c| load_ability(args.tune.as_deref(), c, &cheats::Cheats::default(), args.players == 1)),
            sense_of_speed: Box::new(std::cell::RefCell::new(senseofspeed::SenseOfSpeed::load(Some(std::path::Path::new(args.tune.as_deref().unwrap_or("../out/assets/tune")))))),
            time_scale: 1.0,
            replay: None,
            replaying: false,
            replay_ended: false,
            replay_race_end: false,
            replay_step: None,
            finish_arrow: 0.0,
            hud_color: [1.0; 4],
            car_paint: None,
            cutscene: None,
            cutscene_actors: Vec::new(),
            peds: None,
            ped_assets: None,
            stale_ped_models: Vec::new(),
            outro: None,
            race: None,
            pre_race_cam: None,
            pre_race_view: None,
            pre_race_transition: 0,
            pre_race_blend: None,
            marker_style: markers::Style::default(),
            marker_parts: Vec::new(),
            marker_models: Vec::new(),
            icon_params: icons::Params::default(),
            icon_model: None,
            race_bangers: Vec::new(),
            finishing_grid: Vec::new(),
            banger_models: Vec::new(),
            race_body_json: None,
            race_props: None,
            prop_sounds: Vec::new(),
            hud_arrow: None,
            hud_arrow_matrix: None,
            hud_paused: false,
            neon: None,
            neon_textures: Vec::new(),
            neon_layers: None,
            exhaust: None,
            exhaust_texture: None,
            exhaust_layer: None,
            exhaust_smoke_layer: None,
            wheel_fx: None,
            wheel_fx_layer: None,
            water: None,
            water_tunes: None,
            water_shared: Default::default(),
            water_trail_texture: None,
            water_trail_layer: None,
            debris_texture: None,
            fog: None,
            occluders: None,
            city_vis: None,
            city_prop_parts: None,
            occluder_view: occlusion::OccluderView::default(),
            fog_texture: None,
            debris_layer: None,
            fog_layers: None,
            rain: None,
            rain_texture: None,
            rain_layer: None,
            snow: None,
            snow_texture: None,
            snow_layer: None,
            marker_layer: None,
            pickup_tunes: Vec::new(),
            pickup_start_sounds: Vec::new(),
            powerup_sound_events: Vec::new(),
            pickup_textures: Vec::new(),
            pickup_layers: Vec::new(),
            pickup_model: None,
            glow_textures: Vec::new(),
            env_backdrop: None,
            glow_layers: None,
            prop_glow_layers: None,
            car_lights: None,
            head_color: glow::headlight_color(false),
            traffic_lamps: Vec::new(),
            headlights_held: false,
            reflection_texture: None,
            reflection_layer: None,
            layers_dirty: true,
            debris_rand: sound::GameRand::shared(),
            props: None,
            frame_dt: PHYSICS_DT,
            clock: 0.0,
            teleport_index: 0,
            profile: None,
            last_view_proj: None,
            last_eye: Vec3::ZERO,
            world_labels: Vec::new(),
            label_color: None,
        }
    }

    /// The rest of the load (cars, race, props, …) after the city scene.
    fn load_rest(mut game: Game, args: &Args) -> Result<Game> {
        let tune_root = std::path::PathBuf::from(args.tune.as_deref().unwrap_or("../out/assets/tune"));
        let (race, race_path) = match args.race.as_deref().map(|r| load_race(&tune_root, r)).transpose()? {
            // The race +0x664 takes DAT_00619D84 when it is non-zero (race.md "Laps").
            Some((mut r, p)) => {
                if let Some(n) = args.laps.filter(|&n| n > 0) {
                    r.laps = Some(n);
                }
                // FUN_003D6E88 keeps an `Opponent` block only when its bit of the session mask is set (+0x3D4,
                // FUN_004CD2B0; the arcade's opponent count clears the competitors past it).
                let kept = args.race_setup.as_ref().map_or_else(|| race::opponent_mask(args.opponents), |s| s.mask);
                if kept != u32::MAX {
                    let total = r.opponents.len();
                    r.opponents = std::mem::take(&mut r.opponents).into_iter().enumerate().filter(|&(i, _)| kept >> i.min(31) & 1 != 0).map(|(_, o)| o).collect();
                    log::info!("opponents: mask {kept:#x} ({} of {total} blocks kept)", r.opponents.len());
                }
                // FUN_003D7760 (unless find_hook / hookman_cruise / follow): a racer whose set-up slot names a car
                // takes it, and the slot's config and upgrade.
                if let Some(s) = &args.race_setup
                    && !["find_hook", "hookman_cruise", "follow"].iter().any(|t| r.race_type.eq_ignore_ascii_case(t))
                {
                    for (o, (vp, _, upgrade)) in r.opponents.iter_mut().zip(&s.slots).filter_map(|(o, s)| Some((o, s.as_ref()?))) {
                        o.car = vp.clone();
                        o.upgrade = *upgrade;
                    }
                }
                // Last Man Out (`cp_ordered` / `ordered_track`): FUN_003F8728's laps, the racer count less one.
                let kind = race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).unwrap_or(0);
                if args.last_man_out && lastman::applies(kind) {
                    let classes = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_classes(&t)).unwrap_or_default();
                    let racers = mc3_assets::race::racer_count(&r, |c| classes.get(c).copied());
                    r.laps = Some(lastman::laps(racers));
                    game.last_man = Some(lastman::LastMan::new(racers));
                    log::info!("last man out: {racers} racers, {} laps", lastman::laps(racers));
                }
                (Some(r), Some(p))
            }
            None => (None, None),
        };
        // The session's city (the scene's city code) and the race id (race +0x12B4) from the race's `.loc` entry.
        let scene_city = std::path::Path::new(&args.scene).file_stem().and_then(|s| s.to_str()).and_then(|s| s.split('_').next()).and_then(|c| career::CITIES.iter().position(|k| k.eq_ignore_ascii_case(c)));
        game.city_id = scene_city.unwrap_or(0) as u16;
        // The career cruise's race class (FUN_003E5398, `careercruise`) reads `tune/race/careercruise.race` (vt+0x14,
        // FUN_003E9A18); its set-up (FUN_003E6D08) clears +0x12C0 (`Cruise::armed`).
        if args.career_cruise && race.is_none() {
            let t = mc3_assets::tune::Tune::load(tune_root.join("race").join("careercruise.race")).map(|t| cruise::Tune::load(&t)).unwrap_or_default();
            game.cruise = Some(cruise::Cruise::new(t));
            game.hookmen = hookman::Hookmen::default();
            game.hookman_speech = args.hookman_speech.clone();
        }
        // FUN_003E81F8 → FUN_003E83C8 / FUN_003E5620: each hookman car is the first opponent of its hookman-cruise
        // `.rac` (when that race has exactly one), with the follow race loaded too when it has one (a failed load drops
        // the car); at most 3. The cars form the cruise's opponent list (race type 1, `find_hook`).
        // Each car keeps its cruise race's laps and, from a follow race of one opponent (FUN_003E5620 / FUN_003E8A64),
        // the follow route with that race's laps and shortcuts and its `FollowMaxDistance`.
        type Follow = (mc3_assets::race::Route, i32, Vec<mc3_assets::race::Shortcut>, f32);
        let mut hook_cars: Vec<(cruise::HookmanCar, i32, Option<Follow>)> = Vec::new();
        let hook_race = (args.career_cruise && race.is_none()).then(|| args.hookman_cars.as_ref()).flatten().map(|(_, cars)| {
            let mut r = mc3_assets::race::Race { race_type: "find_hook".into(), ..Default::default() };
            for h in cars {
                if cruise::MAX_HOOKMAN_CARS <= hook_cars.len() {
                    break;
                }
                let cruise_race = match load_race(&tune_root, &h.cruise) {
                    Ok((c, _)) => c,
                    Err(e) => {
                        log::warn!("hookman car {:#x}: {e:#}", h.uid);
                        continue;
                    }
                };
                let follow = match h.follow.as_ref().map(|f| load_race(&tune_root, f)) {
                    Some(Err(e)) => {
                        log::warn!("hookman car {:#x} follow race: {e:#}", h.uid);
                        continue;
                    }
                    Some(Ok((f, _))) if f.opponents.len() == 1 => Some((f.opponents[0].route.clone(), f.laps.unwrap_or(1), f.shortcuts.clone(), f.follow_max_distance.unwrap_or(mc3_assets::race::FOLLOW_MAX_DISTANCE))),
                    _ => None,
                };
                if cruise_race.opponents.len() != 1 {
                    log::warn!("hookman car {:#x}: {} has {} opponents, not one (not ported)", h.uid, h.cruise, cruise_race.opponents.len());
                    continue;
                }
                let mut o = cruise_race.opponents[0].clone();
                if let Some(v) = &h.vehicle {
                    o.car = v.clone();
                }
                o.upgrade = h.upgrade;
                log::info!("hookman car {:#x}: hookman {}, {} ({}), mode {}, cruise race {}", h.uid, h.hookman, o.car, h.config.as_deref().unwrap_or("stock"), h.mode, h.cruise);
                r.opponents.push(o);
                hook_cars.push((h.clone(), cruise_race.laps.unwrap_or(1), follow));
            }
            r
        });
        game.race_id = match (&race, &race_path) {
            (Some(r), Some(p)) => race_loc(p).map_or(-1, |(city, list, current)| {
                let kind = race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).unwrap_or(0);
                let loc_laps = current.and_then(|i| list.get(i)).map_or(0, |e| e.laps);
                racestats::race_id(career::CITIES.iter().position(|k| k.eq_ignore_ascii_case(&city)), current, kind, loc_laps, r.laps.unwrap_or(1))
            }),
            _ => -1,
        };
        if race.is_some() {
            log::info!("race id {:#x} (city {})", game.race_id, game.city_id);
        }
        // The career cruise (session type 1): its load FUN_003E9FF0 names no race; vt+0xF4 (FUN_003DFA68) reads the
        // city's first roam race (FUN_004B7A98) for `PlayerPosDir` (the start, heading atan2(−x, −z)),
        // `NumPreRaceCameras` (FUN_003D8EE0) and `numBangers` (FUN_003D6240, the R* logos among them).
        let cruise_base = match (args.career_cruise, &race, args.cruise_base.as_deref()) {
            (true, None, Some(name)) => match load_race(&tune_root, name) {
                Ok((r, _)) => {
                    log::info!("career cruise: base race {name} ({} bangers)", r.bangers.len());
                    Some(r)
                }
                Err(e) => {
                    log::warn!("career cruise: base race {name}: {e:#}");
                    None
                }
            },
            _ => None,
        };
        let race_start = race.as_ref().or(cruise_base.as_ref()).and_then(|r| r.start()).map(|(position, heading)| mc3_assets::reset::ResetPoint { position, heading, name: String::new() });
        // The starter's intro plays only when the session has a starter (+0x20; FUN_003D49D0 at 0x3D56B8), else the race
        // uses its pre-race camera.
        if let (Some(race), None, true) = (&race, &args.cutscene, args.starter) {
            // FUN_003DF450 → FUN_0026CC48: the intro picked for the racer count (FUN_003D8A88), loaded from its
            // `cast.ian` (the only path the game takes), placed by FUN_0026CD48.
            let classes = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_classes(&t)).unwrap_or_default();
            let racers = mc3_assets::race::racer_count(race, |c| classes.get(c).copied());
            match race.intro.as_ref().and_then(|n| n.pick(racers)) {
                Some((name, pos, dir)) => {
                    let dir_path = tune_root.parent().unwrap_or(&tune_root).join("cutscene").join(name.to_ascii_lowercase());
                    match cutscene::Cutscene::load(&dir_path, false) {
                        Ok(mut cs) => {
                            cs.place(pos, dir);
                            log::info!("race intro cutscene {name} ({racers} racers)");
                            game.cutscene = Some(cs);
                            game.load_cutscene_actors(&tune_root);
                        }
                        Err(e) => log::info!("race intro cutscene {name}: not played ({e:#})"),
                    }
                }
                None => log::info!("race: no intro cutscene for {racers} racers"),
            }
        }
        // The race parse picks the outro for the racer count too (race +0x70C), with or without a starter.
        if let Some(race) = &race {
            let classes = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_classes(&t)).unwrap_or_default();
            let racers = mc3_assets::race::racer_count(race, |c| classes.get(c).copied());
            game.outro = race.outro.as_ref().and_then(|n| n.pick(racers)).map(|(name, pos, dir)| (tune_root.parent().unwrap_or(&tune_root).join("cutscene").join(name.to_ascii_lowercase()), pos, dir));
        }
        // The race state's clock: the pre-race lasts at least the intro cutscene (its camera frames / 30).
        let intro_length = game.cutscene.as_ref().map_or(0.0, |c| c.camera_length());
        // Without an intro cutscene the race builds its pre-race camera (race +0x730, FUN_003D49D0) from the
        // `CameraNode` entry for the racer count: `anim/<name>.anim`, its length = frames / 30 (FUN_003F1A38).
        game.pre_race_cam = match (&race, &game.cutscene) {
            (Some(r), None) => {
                let classes = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_classes(&t)).unwrap_or_default();
                let racers = mc3_assets::race::racer_count(r, |c| classes.get(c).copied());
                r.pre_race_camera.as_ref().and_then(|n| {
                    let (name, _, transform) = n.pick(racers)?;
                    let bytes = mc3_assets::overlay::read(tune_root.parent().unwrap_or(&tune_root).join("anim").join(format!("{}.anim", name.to_ascii_lowercase()))).ok()?;
                    let anim = mc3_assets::anim1::parse(&bytes).ok()?;
                    log::info!("race: pre-race camera {name}");
                    Some(race::PreRaceCamera::new(anim, n.position, n.direction.normalize_or_zero(), *transform))
                })
            }
            _ => None,
        };
        let camera_length = game.pre_race_cam.as_ref().map_or(0.0, |c| c.length());
        game.pre_race_transition = race.as_ref().map_or(0, |r| r.camera_transition);
        // The glow manager's textures (`fx_hlight_glow` +0x128, `fx_starpattern` +0x12C), for the checkpoint glows and
        // the car lamps.
        let png = game.scene_dir.parent().map(|p| p.join("png").join("texture")).unwrap_or_default();
        game.glow_textures = ["fx_hlight_glow", "fx_starpattern", "fx_glowstar", "fx_glowcone"]
            .iter()
            .filter_map(|n| image::open(mc3_assets::overlay::resolve(png.join(format!("{n}.png")))).map_err(|e| log::warn!("glow texture {n}: {e}")).ok())
            .map(|i| {
                let i = i.to_rgba8();
                (i.width(), i.height(), i.into_raw())
            })
            .collect();
        let backdrop = if game.garage { "fx_static_envmap_garage" } else { "fx_static_envmap_night" };
        game.env_backdrop = image::open(mc3_assets::overlay::resolve(png.join(format!("{backdrop}.png"))))
            .map_err(|e| log::warn!("envmap backdrop {backdrop}: {e}"))
            .ok()
            .map(|i| {
                let i = i.to_rgba8();
                (i.width(), i.height(), i.into_raw())
            });
        if let Some(r) = &race {
            // FUN_003C9758 / FUN_003C9C98: style 9 for race type 20, else 0; every marker starts fading out (1).
            let kind = race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).unwrap_or(0);
            let name = markers::STYLE_NAMES[if kind == 20 { 9 } else { 0 }];
            game.marker_style = Tune::load(tune_root.join("checkpoint").join(format!("{name}.mccp"))).map(|t| markers::Style::from_tune(&t)).unwrap_or_default();
            game.marker_parts = vec![markers::Part { state: 1, timer: 0.0 }; r.checkpoints.len()];
            // The marker draw sets the defaults (FUN_002A4EF0) and fog off (state 2 = 0, FUN_0052EE00(0)); the flares'
            // templates (`cp_flarebg`, `cp_flaretop`: alphafunc less 0, failalpha rgbaonly) blend every texel without
            // depth, the arrow's pass 1 (`blendset add`, alphafunc always) adds with depth.
            for m in ["checkpoint_flare", "checkpoint_flaretop", "checkpoint_flare_short", "checkpoint_arrow"] {
                let pass = if m == "checkpoint_arrow" { mc3_assets::Pass::MarkerAdd } else { mc3_assets::Pass::MarkerFlare };
                match Scene::load(game.scene_dir.join(format!("{m}.glb"))) {
                    Ok(mut scene) => {
                        let one: Vec<_> = std::mem::take(&mut scene.instances).into_iter().map(|mut i| {
                            i.pass = pass;
                            i
                        }).collect();
                        scene.instances = (0..r.checkpoints.len()).flat_map(|_| one.iter().cloned()).collect();
                        game.marker_models.push((scene, None));
                    }
                    Err(e) => log::warn!("race marker {m}: {e:#}"),
                }
            }
            // The arrow's second pass (`checkpoint_arrow.shadert`): texture %1 `fx_cparrow_stripe`, `basecolor 255 255
            // 255 255`, `ps2blend Cs 0 As Cd` (additive by the texel alpha), U slid by `slides waveform 1.0 sine 1.0
            // time 0.0 0.5`. The exported model carries only %0 (`fx_cparrow_envmap`), so its texture is swapped.
            let stripe = tune_root.parent().and_then(|a| a.parent()).map(|o| o.join("png").join("texture").join("fx_cparrow_stripe.png"));
            match (Scene::load(game.scene_dir.join("checkpoint_arrow.glb")), stripe.map(image::open)) {
                (Ok(mut scene), Some(Ok(img))) => {
                    let img = img.to_rgba8();
                    scene.textures = vec![mc3_assets::TextureData { width: img.width(), height: img.height(), rgba: img.into_raw(), mips: Vec::new(), ..Default::default() }];
                    for m in &mut scene.materials {
                        m.base = Some(0);
                        m.base_color = [1.0; 4];
                        m.slide_sine = Some([1.0, 1.0, 0.5]);
                    }
                    let one: Vec<_> = std::mem::take(&mut scene.instances).into_iter().map(|mut i| {
                        i.pass = mc3_assets::Pass::MarkerStripe;
                        i
                    }).collect();
                    scene.instances = (0..r.checkpoints.len()).flat_map(|_| one.iter().cloned()).collect();
                    game.marker_models.push((scene, None));
                }
                _ => log::warn!("race marker: no arrow stripe pass"),
            }
        }
        // The racers' world icons (FUN_002FF480): `fx_opponent_icon` (DAT_00711C04, FUN_003C9758) in the colours of
        // `globaliconparams.mciconglobal`; additive, no z write, unfogged, ZTST by the icon transparency option
        // (player 0's options +0x2B8, read each draw; here at the load).
        game.icon_params = Tune::load(tune_root.join("vehicle").join("globaliconparams.mciconglobal")).map(|t| icons::Params::from_tune(&t)).unwrap_or_default();
        match Scene::load(game.scene_dir.join("fx_opponent_icon.glb")) {
            Ok(mut scene) => {
                let pass = if args.settings.icon_transparency { mc3_assets::Pass::IconAlways } else { mc3_assets::Pass::Icon };
                for i in &mut scene.instances {
                    i.pass = pass;
                }
                // Untextured, `lighting dir`: the object rig's sum × mem 42 (the icon colour), GU-94.
                for m in &mut scene.materials {
                    m.base = None;
                    m.layer = mc3_assets::Layer::Rig { scale: [1.0; 4], morph: false, texgen: None, tinted: true, opaque: false, extra: mc3_assets::RigPasses::None };
                }
                game.icon_model = Some((scene, None));
            }
            Err(e) => log::warn!("world icons: {e:#}"),
        }
        // The HUD's 3D arrow (FUN_0029C040): `hud_arrow_04x_h` (Middle) or `hud_arrow_classic_04x_h` (Classic) with
        // the tune `arrow[_classic]_<players>_player_<slot>` (one player, slot 0), every texture slot bound to
        // `hud_arrowcolor` (as the model's own material is).
        if race.is_some() {
            let (model, tune) = match args.settings.hud_arrow.to_ascii_lowercase().as_str() {
                "middle" => ("hud_arrow_04x_h", "arrow_1_player_0"),
                "classic" => ("hud_arrow_classic_04x_h", "arrow_classic_1_player_0"),
                _ => ("", ""),
            };
            if !model.is_empty() {
                let t = Tune::load(tune_root.join("hud").join("dynamic").join(format!("{tune}.hudarrow"))).map(|t| hud::ArrowTune::from_tune(&t));
                match (t, Scene::load(game.scene_dir.join(format!("{model}.glb")))) {
                    (Ok(t), Ok(mut scene)) => {
                        // Lit by the HUD's lights through program 18 (hud::arrow_rig), × mem 42 = the default
                        // material FUN_00527960 (1, 1, 1, 1): the `.mod`'s own ambient / diffuse are read and dropped.
                        for m in &mut scene.materials {
                            m.layer = mc3_assets::Layer::Rig { scale: [1.0; 4], morph: false, texgen: None, tinted: false, opaque: false, extra: mc3_assets::RigPasses::None };
                        }
                        game.hud_arrow = Some((t, scene, None));
                    }
                    (t, m) => log::warn!("hud arrow {model}: {:?} {:?}", t.err(), m.err()),
                }
            }
        }
        // The body chunks' models (FUN_001BF7A8: `model/chunk%d`, one per buffer): drawn by VU program 2 at the constant
        // colour of mem 42 (the vertices' own colours unused), 127 instances each, spent ones parked at y −1000 as the
        // game's are. Their texture `l_roads_fwy_wall04_x` exists nowhere, so the game's lookup gives solid white (GU-81): white × 0.5.
        for k in 0..chunks::BUFFERS {
            match Scene::load(game.scene_dir.join(format!("chunk{k}.glb"))) {
                Ok(mut scene) => {
                    for mesh in &mut scene.meshes {
                        for p in &mut mesh.primitives {
                            for v in &mut p.vertices {
                                v.color = [1.0; 4];
                            }
                        }
                    }
                    for m in &mut scene.materials {
                        m.base = None;
                        m.base_color = [1.0; 4];
                        m.layer = mc3_assets::Layer::None;
                    }
                    let one = std::mem::take(&mut scene.instances);
                    scene.instances = (0..chunks::RING).flat_map(|_| one.iter().cloned()).collect();
                    game.chunk_models.push((scene, None));
                }
                Err(e) => log::warn!("chunk{k}: {e:#}"),
            }
        }
        // The traffic's loose parts (traffic_parts.rs; FUN_0022D070: `$/fx/agro_chunk0`, `1`, `2`): `ambient_chunk`
        // (`lighting dir`, modulate) at the draw's GS base colour, the instance colour; the shader's `none` texture
        // is white.
        for k in 0..3 {
            match Scene::load(game.scene_dir.join(format!("agro_chunk{k}.glb"))) {
                Ok(mut scene) => {
                    for m in &mut scene.materials {
                        if m.base.is_none() {
                            m.base_color = [1.0; 4];
                        }
                        m.layer = mc3_assets::Layer::None;
                    }
                    let one = std::mem::take(&mut scene.instances);
                    scene.instances = (0..traffic_parts::COPIES).flat_map(|_| one.iter().cloned()).collect();
                    game.part_models.push((scene, None));
                }
                Err(e) => log::warn!("agro_chunk{k}: {e:#}"),
            }
        }
        game.race = race.as_ref().map(|r| (race::RaceProgress::new(r), race::RaceClock::new(r, camera_length, intro_length)));
        game.finish_arrow = race.as_ref().and_then(|r| r.checkpoint_arrow.last().copied()).unwrap_or(0.0);
        // FUN_003F7640: the target +0x13E4 = session +0x2C (byte +0x13EE clear).
        game.frenzy = game.race.as_ref().filter(|(p, _)| p.race_type == 18).map(|_| {
            let mut f = frenzy::Frenzy::new();
            f.target = args.point_limit.unwrap_or(frenzy::TARGET);
            f
        });
        game.road_density = race.as_ref().zip(game.race.as_ref()).map(|(r, (p, _))| traffic::race_road_density(r.density, args.traffic.unwrap_or(4), p.race_type as usize));
        // Autocross (type 21): the loader FUN_003F1CC0 reads `<race>.autox` beside the `.rac` and draws the slots'
        // cars (FUN_003F2B88); the set-up vt+0xEC (FUN_003F20F0 → FUN_003F2D28) the slots' times and the target, from
        // the player's car (the session car) and the weather (session +8, rain 2); the start vt+0x30 (FUN_003F23A8)
        // clears the splits.
        game.autocross = game.race.as_ref().filter(|(p, _)| p.race_type == 21).map(|(p, _)| {
            let names = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_names(&t)).unwrap_or_default();
            let n = p.checkpoints.len();
            let text = race_path.as_ref().and_then(|rp| mc3_assets::overlay::read_to_string(rp.with_extension("autox")).map_err(|e| log::warn!("autocross {}: {e}", rp.display())).ok()).unwrap_or_default();
            let rows = autocross::parse_autox(&text, &names, n);
            let mut rand = engine_sound::Lcg::default();
            let cars = args.autocross_cars.clone().unwrap_or_else(|| vec![-1; autocross::SLOTS]);
            let mut a = autocross::Autocross::new(n, &cars, names.len(), &mut rand);
            let car = args.car.as_deref().map(sound::vp_name).and_then(|vp| names.iter().position(|c| c.eq_ignore_ascii_case(&vp)));
            let rainy = game.variant.as_ref().is_some_and(|v| v.2 == "rainy");
            a.set_target(&rows, car, rainy, &mut rand);
            a.reset();
            log::info!("autocross: target {:.2} s (slot {:?}), {} splits", a.target, a.target_slot, n);
            a
        });
        game.splashes.clear();
        game.lap_text = (1, -1.0);
        game.hide_countdown = race.as_ref().is_some_and(|r| r.dont_show_countdown);
        if let Some(t) = &game.tune_dir {
            game.splash_anims = hud::load_splash_anims(std::path::Path::new(t));
            game.career = career::load(std::path::Path::new(t))
                .map(|(t, u)| {
                    let p = career::Profile::new(&t);
                    (t, u, p)
                })
                .map_err(|e| log::warn!("career: {e:#}"))
                .ok();
        }
        game.vehicle_id = game.career.as_ref().zip(args.car.as_deref()).and_then(|((t, ..), car)| {
            let vp = sound::vp_name(car);
            t.vehicles.iter().position(|v| v.eq_ignore_ascii_case(&vp)).map(|v| v as u16)
        });
        game.strings = strings::Strings::load(&game.scene_dir.join("strings"), args.settings.lang());
        if let Some(name) = &args.cutscene {
            let tune_dir = std::path::Path::new(args.tune.as_deref().unwrap_or("../out/assets/tune"));
            let dir = tune_dir.parent().unwrap_or(tune_dir).join("cutscene").join(name);
            let curve = !dir.join("cast.ian").exists();
            match cutscene::Cutscene::load(&dir, curve) {
                Ok(mut cs) => {
                    if let Some((p, d)) = args.cutscene_at {
                        cs.place(p, d);
                    }
                    log::info!("cutscene {name} ({})", if curve { "curve data" } else { "cast.ian" });
                    game.cutscene = Some(cs);
                    game.load_cutscene_actors(tune_dir);
                }
                Err(e) => log::warn!("cutscene {name}: {e:#}"),
            }
        }
        game.race_ambients = race.as_ref().map(|r| r.controlled_ambients.clone()).unwrap_or_default();
        if let Some((city, time, weather)) = game.variant.clone() {
            game.trains = game.load_trains(&city);
            game.traffic = game.load_traffic(&city, &time);
            if let (Some(d), Some(t)) = (game.road_density, &mut game.traffic) {
                t.road_density = d;
            }
            // A frenzy race (type 18): its class's set-up FUN_003F7640 (race vt+0x30) → the density apply (vt+0xC4,
            // FUN_003D8678): every road's +0x20 = race +0x66C = 0.015.
            if let (Some(f), Some(t)) = (&game.frenzy, &mut game.traffic) {
                t.road_density = f.road_density();
            }
            game.traffic_lamps = game.traffic.iter().flat_map(|t| &t.models).map(|m| glow::TrafficLamps::new(&m.scene.exhaust)).collect();
            game.reflectors = game.load_reflectors(&city).map(|(f, s)| (f, s, None));
            game.race_bangers = race.as_ref().or(cruise_base.as_ref()).map(|r| r.bangers.clone()).unwrap_or_default();
            game.career_logos = args.career_logos;
            game.finishing_grid = race.as_ref().map(|r| (0..r.finishing_grid.len()).filter_map(|i| r.finish_spot(i)).collect()).unwrap_or_default();
            game.load_debris(&city, &time, &weather);
        }
        // The play state's enter FUN_001A5700 first starts the replay recorder, which reseeds the simulation stream
        // (`engine_sound::replay_reseed`); the race parse's draws (the registration picks) came before it. The replay's
        // reload puts the recorded seed back at the same point (FUN_001BB0B8 → FUN_001BECA0, before the session start
        // FUN_001A3AA8); its stream is attached after the load (`App::replay_loaded`).
        let seed = match &args.replay_seed {
            Some(r) => {
                if engine_sound::replay_reseed() != r.seed {
                    log::warn!("replay: the reload's seed differs from the recorded {}", r.seed);
                }
                engine_sound::set_sim_seed(r.seed);
                r.seed
            }
            None => engine_sound::replay_reseed(),
        };
        let mut recorder = Box::new(replay::Recorder::new());
        recorder.start_recording(args.players, seed);
        game.replay = Some(recorder);
        // The session start FUN_001A3AA8 resets the traffic (trains back at their `.train` positions, claims cleared;
        // here the freshly loaded trains), then FUN_001A3E70 runs the race's vt+0x34 → vt+0x9C reset below.
        // The race reset (race vt+0x9C FUN_003DEEE8 → FUN_005A5960): every trigger is prepared and the timer
        // triggers fired; kind-10 events remove, re-place or start the controlled ambients.
        if let Some(r) = &race {
            let claims = game.trains.as_ref().map(|t| t.claim(&r.controlled_trains)).unwrap_or_default();
            game.race_trains = r.controlled_trains.iter().enumerate().map(|(k, c)| (c.position, c.speed, claims.get(k).copied().flatten())).collect();
            // Before the race (0x3D35F4), with the session's cops byte +0x45 clear (a career race without cops; the
            // session constructor's 100 elsewhere), FUN_005A6480 → FUN_005A4628 sets `Randomness` 0 on every trigger
            // with two or more kind-10 events whose ambient is a `va_cop` (vt+0x1C FUN_005A6B68).
            let no_cops = |list: &[mc3_assets::race::Trigger]| -> Vec<mc3_assets::race::Trigger> {
                list.iter()
                    .cloned()
                    .map(|mut t| {
                        let cops = t.events.iter().filter(|e| e.kind == 10 && usize::try_from(e.index).ok().and_then(|i| r.controlled_ambients.get(i)).is_some_and(|a| a.vehicle.to_ascii_lowercase().contains("va_cop"))).count();
                        if args.session_cops == 0 && 1 < t.events.len() && 1 < cops {
                            t.randomness = 0.0;
                        }
                        t
                    })
                    .collect()
            };
            let mut t = triggers::Triggers::new(&no_cops(&r.triggers), &no_cops(&r.timer_triggers));
            if !t.is_empty() {
                let mut out = Vec::new();
                t.reset(&mut engine_sound::Lcg::default(), &mut out);
                if let Some(traffic) = &mut game.traffic {
                    for a in out {
                        match a {
                            triggers::Action::Racer { .. } | triggers::Action::RacerPrepare(_) => game.racer_actions.push(a),
                            triggers::Action::Train { record, fire } => train_action(&mut game.trains, &game.race_trains, record, fire),
                            _ => traffic.ambient_action(a),
                        }
                    }
                    log::info!("race: {} triggers, {} timer triggers; {} of {} controlled ambients in the world", r.triggers.len(), r.timer_triggers.len(), traffic.ambients_present(), r.controlled_ambients.len());
                }
                game.triggers = Some(t);
            }
        }
        if let Some(env) = &game.env {
            log::info!("environment: fog {:?} {:.0}..{:.0} m (max {:.2}), sky {:?}, colour filter {:?}", env.fog_color, env.fog_start, env.fog_end, env.fog_max, env.clear_color, env.color_filter);
        }
        if let (Some(collision), Some(car_path)) = (&args.collision, &args.car) {
            // "flat": a large ground plane for physics tests (development aid, not game content).
            let mut world = if collision == "flat" { World::flat() } else { World::new(&Scene::load(collision)?)? };
            let mut car_scene = Scene::load(car_path)?;
            // R-08: the car draw FUN_002FD4A8 copies the state defaults before each car's materials.
            car_scene.resolve_material_states(mc3_assets::gs::RenderState::CARS);
            let shift = car_scene.spawn_shift;
            let garage = args.garage.then(|| garage_view(game.tune_dir.as_deref(), &game.variant.as_ref().map(|v| v.0.clone()).unwrap_or_default(), &sound::vp_name(car_path), args.garage_view)).flatten();
            let (x, ground, z, heading, up) = match args.spawn.filter(|_| garage.is_none()) {
                // The garage floor is under the building's roof: probed from 2 m above the spot.
                _ if let Some(((x, y, z), heading)) = garage.as_ref().map(|g| g.0) => (x, world.ground_height(x, z, y + 2.0).unwrap_or(y), z, heading, None),
                Some((x, z, heading)) => (x, world.ground_height(x, z, 300.0).context("no ground at the spawn point")?, z, heading, None),
                None => {
                    let city = game.variant.as_ref().map(|v| v.0.clone()).unwrap_or_default();
                    spawn_point(&world, &game.city, game.tune_dir.as_deref(), &city, shift, args.reset_point, race_start.as_ref(), (0, args.players))?
                }
            };
            let mut car = Car::new(&mut world, &car_scene, Vec3::new(x, ground + args.drop, z), heading, up, game.car_tune.clone())?;
            car.player_setup();
            if let (Some(g), Some(sim)) = (args.grip, car.sim.as_mut()) {
                sim.set_grip(g);
            }
            car.zones = car_zones(game.tune_dir.as_deref(), car_path);
            // `--dent`: also every zone queued for the vinyl's damage copy (FUN_002C8858).
            if let (Some(_), Some(z)) = (args.dent, &mut car.zones) {
                z.pending.iter_mut().for_each(|p| *p = true);
            }
            // The car's first chase camera (<audio>/tune/camera/<vp>_chase1.camtrackcs), unless --chase is given.
            let chase_path = args.chase.clone().map(std::path::PathBuf::from).or_else(|| {
                let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
                let p = root.join("tune").join("camera").join(format!("{}_chase1.camtrackcs", sound::vp_name(car_path)));
                p.exists().then_some(p)
            });
            let tune = match chase_path {
                Some(p) => ChaseTune::from_tune(&Tune::load(&p)?),
                None => ChaseTune::default(),
            };
            game.chase_tunes = (1..=4)
                .map(|n| {
                    let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                    let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
                    let p = root.join("tune").join("camera").join(format!("{}_chase{n}.camtrackcs", sound::vp_name(car_path)));
                    Tune::load(&p).ok().map(|t| ChaseTune::from_tune(&t))
                })
                .collect();
            game.pov_tune = {
                let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
                let p = root.join("tune").join("camera").join(format!("{}_pov.campovcs", sound::vp_name(car_path)));
                Tune::load(&p).ok().map(|t| (ChaseTune::from_tune(&t), PovTune::from_tune(&t)))
            };
            game.reverse_tune = {
                let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
                let p = root.join("tune").join("camera").join(format!("{}_reverse.camtrackcs", sound::vp_name(car_path)));
                Tune::load(&p).ok().map(|t| ChaseTune::from_tune(&t))
            };
            // The cinematic camera (FUN_00514668: `%s_cinematic`, player +0x4C); 15 cars ship the file, the others keep
            // the constructor's values (FUN_00590FD0 reads nothing).
            game.cinematic = {
                let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
                let p = root.join("tune").join("camera").join(format!("{}_cinematic.camtrackcs", sound::vp_name(car_path)));
                Some(cinematic::Cinematic::from_tune(Tune::load(&p).ok().as_ref()))
            };
            game.camfx = {
                let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
                Tune::load(root.join("tune").join("camera").join("default.camfx")).ok().map(|t| camfx::CamFx::from_tune(&t))
            };
            game.hill_cam = if args.settings.hill_camera { game.camfx.as_ref().map_or(camfx::RISE_PITCH, |f| f.rise_pitch) } else { [0.0; 4] };
            car.hill_cam = Some(game.hill_cam);
            let mut chase = ChaseCamera::new(tune, heading);
            // The player starts on the profile's camera slot, the default camera option (FUN_00514A88: player +0x48
            // from DAT_006F2CD8; 2, chase2, by default): slot 9 + index. --chase keeps its camera as chase1.
            let start = args.settings.default_camera.min(4) as usize;
            if args.chase.is_none() && start != 1 {
                let cam = if start == 0 { game.pov_tune.clone().map(|(t, p)| ChaseCamera::pov(t, p)) } else { game.chase_tunes.get(start - 1).cloned().flatten().map(|t| ChaseCamera::new(t, heading)) };
                match cam {
                    Some(c) => {
                        chase = c;
                        game.cam_index = start;
                    }
                    None => log::warn!("default camera {start}: no tune; chase1"),
                }
            }
            step_camera(&mut chase, &car, &world);
            game.chase = Some(chase);
            let mut car_scene = car_scene;
            // The vinyl: `--vinyl N` in its default colours, else the car's stock `.carcfg` choice.
            let tune_dir = std::path::Path::new(args.tune.as_deref().unwrap_or("../out/assets/tune"));
            let cfg = Tune::load(tune_dir.join("vehicle").join("customdata").join(format!("{}.carcfg", args.carcfg.clone().unwrap_or_else(|| sound::vp_name(car_path))))).ok();
            // The body parts its carcfg selects (customisation.md "Body parts").
            car.select_parts(|k| cfg.as_ref().map_or(0, |c| c.f32(k, 0.0) as i32));
            let choice = match args.vinyl {
                Some(index) => Some(mc3_assets::vinyl::CarVinyl { index, use_default_colors: true, a: (0, 0, 0, 0), b: (0, 0, 0, 0) }),
                None => cfg.as_ref().map(mc3_assets::vinyl::CarVinyl::from_carcfg),
            };
            match apply_car_paint(&mut car_scene, tune_dir.parent().unwrap_or(tune_dir), cfg.as_ref(), choice.filter(|c| c.index > 0).as_ref()) {
                Ok((paint, vinyl)) => {
                    game.car_paint = paint;
                    car.vinyl = vinyl;
                }
                Err(e) => log::warn!("car paint: {e:#}"),
            }
            // The neon (0x2C71E4): the carcfg's choice from the `neoncolors` list (decal.pck root +0x90).
            let assets = tune_dir.parent().unwrap_or(tune_dir).to_path_buf();
            let load_neon = || -> Result<Option<(neon::Neon, Vec<(u32, u32, Vec<u8>)>)>> {
                let Some(cfg) = cfg.as_ref() else { return Ok(None) };
                let dir = assets.join("resources").join("vehicle");
                let packs = mc3_assets::vinyl::VinylPacks::new(mc3_assets::overlay::read(dir.join("decal.pck"))?, mc3_assets::overlay::read(dir.join("decal.ppf"))?)?;
                let Some(n) = neon::Neon::from_carcfg(cfg, &packs.color_list(0x90)?) else { return Ok(None) };
                let png = assets.parent().context("no out folder")?.join("png");
                let read = |p: std::path::PathBuf| -> Result<(u32, u32, Vec<u8>)> {
                    let img = image::open(mc3_assets::overlay::resolve(&p)).with_context(|| format!("reading {}", p.display()))?.to_rgba8();
                    Ok((img.width(), img.height(), img.into_raw()))
                };
                let glow = read(png.join("texture").join("fx_car_neon_glow.png"))?;
                let shadow = read(png.join("vehicle").join("shared_texture").join("texture").join("vp_shadow.png"))?;
                Ok(Some((n, vec![glow, shadow])))
            };
            // The HUD colour (FUN_00271E30): `HudColor` −1 / 255 → the colour wheel at (HudCustomX, HudCustomY) with
            // value 1 and alpha HudCustomA / 100 · 0.5 + 0.5; otherwise that entry of the decal.pck root +0x84 list.
            let load_hud_color = || -> Result<Option<[f32; 4]>> {
                let Some(cfg) = cfg.as_ref() else { return Ok(None) };
                let idx = cfg.f32("HudColor", 0.0) as i32;
                if idx == 255 || idx == -1 {
                    let c = mc3_assets::vinyl::color_wheel(cfg.f32("HudCustomX", 128.0), cfg.f32("HudCustomY", 128.0), 1.0, true);
                    return Ok(Some([c[0], c[1], c[2], cfg.f32("HudCustomA", 100.0) / 100.0 * 0.5 + 0.5]));
                }
                let dir = assets.join("resources").join("vehicle");
                let packs = mc3_assets::vinyl::VinylPacks::new(mc3_assets::overlay::read(dir.join("decal.pck"))?, mc3_assets::overlay::read(dir.join("decal.ppf"))?)?;
                Ok(packs.color_list(0x84)?.colors.get(idx as usize).map(|c| c.0))
            };
            match load_hud_color() {
                Ok(Some(c)) => game.hud_color = c,
                Ok(None) => {}
                Err(e) => log::warn!("hud colour: {e:#}"),
            }
            // The caliper colour (vehicle +0x1350, set at 0x2C72A0; the brake shader's caliperR/G/B/A, FUN_002F7A98):
            // `CaliperColor` ≥ 0 → `calipercolors` (decal.pck root +0x84, FUN_002CC400) [it], −1 (255) → the colour wheel
            // FUN_00326D88(CaliperCustomX, CaliperCustomY, 1, 0) with alpha CaliperCustomA / 100.
            let caliper = || -> Result<Option<[f32; 4]>> {
                let Some(cfg) = cfg.as_ref() else { return Ok(None) };
                let idx = cfg.f32("CaliperColor", 0.0) as i32;
                if idx == 255 || idx == -1 {
                    let c = mc3_assets::vinyl::color_wheel(cfg.f32("CaliperCustomX", 128.0), cfg.f32("CaliperCustomY", 128.0), 1.0, false);
                    return Ok(Some([c[0], c[1], c[2], cfg.f32("CaliperCustomA", 100.0) / 100.0]));
                }
                let dir = assets.join("resources").join("vehicle");
                let packs = mc3_assets::vinyl::VinylPacks::new(mc3_assets::overlay::read(dir.join("decal.pck"))?, mc3_assets::overlay::read(dir.join("decal.ppf"))?)?;
                Ok(packs.color_list(0x84)?.colors.get(idx as usize).map(|c| c.0))
            };
            match caliper() {
                Ok(Some(c)) => {
                    // Each caliper primitive gets its own material in that constant colour.
                    let brakes: Vec<usize> = car_scene.instances.iter().filter(|i| i.name.contains("brake.ppf")).map(|i| i.mesh).collect();
                    log::debug!("calipers: {} in colour {c:?}", brakes.len());
                    for m in brakes {
                        for p in 0..car_scene.meshes[m].primitives.len() {
                            let mut mat = car_scene.materials[car_scene.meshes[m].primitives[p].material].clone();
                            mat.base_color = c;
                            car_scene.materials.push(mat);
                            car_scene.meshes[m].primitives[p].material = car_scene.materials.len() - 1;
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => log::warn!("caliper colour: {e:#}"),
            }
            match load_neon() {
                Ok(Some((n, tex))) => {
                    log::info!("neon: {:?}", n);
                    game.neon = Some(n);
                    game.neon_textures = tex;
                    game.layers_dirty = true;
                }
                Ok(None) => {}
                Err(e) => log::warn!("neon: {e:#}"),
            }
            // The slipstream trail's texture (FUN_002ED250: `fx_ssttrail_smoke`, the exhaust object's +0x10).
            let trail_png = assets.parent().map(|p| p.join("png").join("texture").join("fx_ssttrail_smoke.png"));
            match trail_png.as_ref().map(image::open) {
                Some(Ok(img)) => {
                    let img = img.to_rgba8();
                    game.trail_texture = Some((img.width(), img.height(), img.into_raw()));
                    game.layers_dirty = true;
                }
                Some(Err(e)) => log::warn!("slipstream trail texture: {e}"),
                None => {}
            }
            // The tyre tracks' texture (FUN_004526A8: `tire_track`).
            match image::open(assets.parent().map(|p| p.join("png").join("texture").join(format!("{}.png", tyre_tracks::TEXTURE))).unwrap_or_default()) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    game.track_texture = Some((img.width(), img.height(), img.into_raw()));
                }
                Err(e) => log::warn!("tyre track texture: {e}"),
            }
            // The sparks' texture (FUN_001D6360: `fx_spark`).
            match image::open(assets.parent().map(|p| p.join("png").join("texture").join("fx_spark.png")).unwrap_or_default()) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    game.spark_texture = Some((img.width(), img.height(), img.into_raw()));
                }
                Err(e) => log::warn!("spark texture: {e}"),
            }
            // The traffic tyre smoke (0x22D2F4: FUN_001D9980(`tune/vehicle/ambientTireSmoke`, 256), texture
            // `fx_smoke_particle` as one tile, FUN_001EFAB8(.., 1, 1)).
            match Tune::load(tune_dir.join("vehicle").join("ambienttiresmoke.ptx")) {
                Ok(t) => game.tyre_smoke = Some(particles::Emitter::new(particles::Ptx::from_tune(&t), 256)),
                Err(e) => log::warn!("tyre smoke ptx: {e}"),
            }
            match image::open(assets.parent().map(|p| p.join("png").join("texture").join("fx_smoke_particle.png")).unwrap_or_default()) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    game.tyre_smoke_texture = Some((img.width(), img.height(), img.into_raw()));
                }
                Err(e) => log::warn!("tyre smoke texture: {e}"),
            }
            // The traffic window glass (0x22D334: FUN_001D9980(`tune/vehicle/ambientWindowGlass`, 256), texture
            // `fx_ambient_glass`).
            match Tune::load(tune_dir.join("vehicle").join("ambientwindowglass.ptx")) {
                Ok(t) => game.glass = Some(particles::Emitter::new(particles::Ptx::from_tune(&t), 256)),
                Err(e) => log::warn!("window glass ptx: {e}"),
            }
            // The contact's body bits (0x22D388: `tune/vehicle/ambientBodyChunk`, 256, `fx_ambient_body_chunk`).
            match Tune::load(tune_dir.join("vehicle").join("ambientbodychunk.ptx")) {
                Ok(t) => game.body_bits = Some(particles::Emitter::new(particles::Ptx::from_tune(&t), 256)),
                Err(e) => log::warn!("body bit ptx: {e}"),
            }
            match image::open(assets.parent().map(|p| p.join("png").join("texture").join("fx_ambient_body_chunk.png")).unwrap_or_default()) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    game.body_bit_texture = Some((img.width(), img.height(), img.into_raw()));
                }
                Err(e) => log::warn!("body bit texture: {e}"),
            }
            match image::open(assets.parent().map(|p| p.join("png").join("texture").join("fx_ambient_glass.png")).unwrap_or_default()) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    game.glass_texture = Some((img.width(), img.height(), img.into_raw()));
                }
                Err(e) => log::warn!("window glass texture: {e}"),
            }
            game.wheel_fx = Some(wheel_fx::WheelFx::load(&assets.join("tune").join("effects")));
            // The effect's water params (FUN_002ED250: `waterTrail` on `fx_trailparticle`, the others on
            // `fx_carparticles_4x4`); the player's set-up passes +0x95 = 1 offline (0x50C140).
            match water::WaterTunes::load(&tune_dir.join("vehicle")) {
                Ok(t) => {
                    game.water = Some(water::WaterFx::new(&t, true));
                    game.water_tunes = Some(t);
                }
                Err(e) => log::warn!("water ptx: {e:#}"),
            }
            match image::open(assets.parent().map(|p| p.join("png").join("texture").join("fx_trailparticle.png")).unwrap_or_default()) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    game.water_trail_texture = Some((img.width(), img.height(), img.into_raw()));
                }
                Err(e) => log::warn!("water trail texture: {e}"),
            }
            game.layers_dirty = true;
            // The exhaust effect (FUN_002ECDE8, built by the car setup FUN_002F6BF8 for the player and every AI racer).
            match build_exhaust(&car_scene, cfg.as_ref(), tune_dir, &assets) {
                Ok(Some(fx)) => {
                    log::info!("exhaust: {} outlets", fx.outlets.len());
                    game.exhaust = Some(fx);
                }
                Ok(None) => {}
                Err(e) => log::warn!("exhaust: {e:#}"),
            }
            // The effects' sheet (`fx_carparticles_4x4`, FUN_002ED250).
            match exhaust_texture(&assets) {
                Ok(tex) => {
                    game.exhaust_texture = Some(tex);
                    game.layers_dirty = true;
                }
                Err(e) => log::warn!("exhaust: {e:#}"),
            }
            // Player +0x284 (FUN_0051C100 → FUN_0051C430): the look-back slow motion's tune.
            game.lookback_warp = Tune::load(tune_dir.join("vehicle").join("lookback.timewarper"))
                .ok()
                .map(|t| (ability::TimeWarper::new(args.players == 1), ability::WarpTune::from_tune(&t)));
            // Player +0x2C8 (FUN_0051C4A0 with "vehicle\\explosion", 0x5114BC): the explosion slow motion's tune.
            game.explosion_warp = Tune::load(tune_dir.join("vehicle").join("explosion.timewarper"))
                .ok()
                .map(|t| (ability::TimeWarper::new(args.players == 1), ability::WarpTune::from_tune(&t)));
            // The light groups (FUN_0030EF58) with the carcfg's part kits (0 without one).
            let kit = |k: &str| cfg.as_ref().map_or(0, |c| c.f32(k, 0.0) as i32);
            let kits = glow::Kits { front: kit("FrontBumperIdx"), rear: kit("RearBumperIdx"), brush: kit("BrushGuardIdx"), tail: kit("TaillightGeomIdx") };
            let mut lights = glow::CarLights::new(&car_scene.exhaust, kits);
            if let Some(b) = &car.bones {
                lights.bind_bones(&car_scene.exhaust, &car_scene.exhaust_bones, |k| b.moves(k));
            }
            let custom = Tune::load(tune_dir.join("vehicle").join("customdata").join(sound::vp_name(car_path)).join("default.mccarcustom")).ok();
            game.head_color = glow::headlight_color(custom.is_some_and(|c| c.f32("m_hasXenonHeadlights", 0.0) != 0.0));
            log::info!("car lights: {} fog, {} brake, {} side (kits {kits:?})", lights.fog.len(), lights.brake.len(), lights.side.len());
            let png = tune_dir.parent().and_then(|a| a.parent()).map(|o| o.join("png").join("texture")).unwrap_or_default().join("fxltglow_dry_weather.png");
            match image::open(mc3_assets::overlay::resolve(&png)) {
                Ok(i) => {
                    let i = i.to_rgba8();
                    game.reflection_texture = Some((i.width(), i.height(), i.into_raw()));
                    game.car_lights = Some(lights);
                    game.layers_dirty = true;
                }
                Err(e) => log::warn!("{}: {e}", png.display()),
            }
            // The race's opponents (`.rac` `Opponent { CarType, PosDir … }`), placed like the player through the reset
            // placement (FUN_0051B618 / FUN_0051B718, race.md): their own models and car sims, driven by the
            // ported AI (AI-03, GU-54).
            // FUN_003D6E88: the race's opponent count (+0x18) is 0 for autocross (type 0x15), so none of its
            // `Opponent` records spawns.
            if let Some(r) = race.as_ref().or(hook_race.as_ref()).filter(|r| !r.race_type.eq_ignore_ascii_case("autocross")) {
                let city = game.variant.as_ref().map(|v| v.0.clone()).unwrap_or_default();
                if let Some(assets) = game.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent()) {
                    match mc3_assets::roadgraph::RoadGraph::load(assets.join("city").join(&city).join(format!("{city}_city.aib"))) {
                        Ok(g) => game.ai_graph = Some(g),
                        Err(e) => log::warn!("opponent routes: {e:#}"),
                    }
                }
                let scene_dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let audio_root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| scene_dir.join("audio"));
                let classes = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_classes(&t)).unwrap_or_default();
                // FUN_00206380: the pre-race rev curves.
                match mc3_assets::overlay::read_to_string(tune_root.join("audio").join("prerace").join("prerace.data")) {
                    Ok(t) => game.prerace_curves = audio_mix::parse_curves(&t),
                    Err(e) => log::warn!("prerace.data: {e}"),
                }
                // The race start's difficulty preset (FUN_003DEAB8 → mediator vt+0x30 → FUN_003F6018): outside career the
                // checkpoint classes look `FillerRaces` up by the player's car (FUN_004C3330 on its `vehicle.lst`
                // AiCORange; the port's player car is the stock config, upgrade 0) and write it over every AI racer's
                // rubber band and the race's lead tables.
                let race_kind = race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).unwrap_or(0);
                // In career the checkpoint mediator's vt+0x34 (FUN_003F6D60 → FUN_003F65B8, at the load): the current race
                // record's difficulty over its default re-levels each AI car's upgrade (FUN_003F6628, by the car-sim
                // tunes' transmission `High`, stock and full, and its `vehicle.lst` AiCORange at the career key) and
                // sets the rubber-band scale +0x3C from the rest (FUN_003F68F8); the realised ratio goes back to the
                // record once (+0x07).
                // The career cruise's hookman cars take the hookmen mediator's (vt+0x34 FUN_003F6C10) the same way, keyed by
                // the career order (vt+0x3C FUN_003F6C90, +0xABD).
                let hook_levels = match (&args.hookman_cars, args.hookman_difficulty, race.is_none()) {
                    (Some((order, _)), Some((ratio, _)), true) => Some(("hookmen.mediator", *order as i32, ratio)),
                    _ => None,
                };
                let checkpoint_levels = args.career_difficulty.filter(|_| difficulty::checkpoint_flow(race_kind).is_some()).map(|(key, _, _, _, ratio)| ("checkpoint.mediator", key, ratio));
                let career_levels = hook_levels.or(checkpoint_levels).map(|(file, key, ratio)| {
                    let m = mc3_assets::overlay::read_to_string(tune_root.join("progress").join(file)).map(|t| dyndiff::Mediator::load(&Tune::parse(&t))).unwrap_or_default();
                    let ranges = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| difficulty::vehicle_co_ranges(&t)).unwrap_or_default();
                    // The vehicle list's AI cars (FUN_0051B290): the competitor records (+9), not the cops.
                    let ai: Vec<usize> = (0..r.opponents.len()).filter(|&i| r.opponents[i].competitor && !matches!(classes.get(&r.opponents[i].car.to_ascii_lowercase()), Some(9 | 10))).collect();
                    let cars: Vec<(f32, f32)> = ai.iter().map(|&i| {
                        let o = &r.opponents[i];
                        let vp = o.car.to_ascii_lowercase();
                        let speed = crate::carsim::tune::CarPhysics::load(audio_root.join("vehicles").join(format!("{vp}.physics.json"))).map_or(0.0, |p| p.max.trans.high - p.stock.trans.high);
                        let (start, end) = ranges.get(&vp).copied().unwrap_or((0, 0xFF));
                        (speed, (key - start) as f32 / (end - start) as f32)
                    }).collect();
                    let (lv, scale, realised) = m.apply(ratio, &cars);
                    log::info!("career difficulty: ratio {ratio}, upgrades {lv:?}, rubber band {scale:?}, realised {realised}");
                    // Each level to the racer's record, in list order (GU-104).
                    let mut by_slot = vec![None; r.opponents.len()];
                    for (&i, l) in ai.iter().zip(lv) {
                        by_slot[i] = l;
                    }
                    (by_slot, scale, realised)
                });
                let career_scale = career_levels.as_ref().and_then(|d| d.1);
                // The checkpoint mediator's tune (vt+0x28 at the set-up; its +0x48 scores a career win).
                game.mediator_tune = mc3_assets::overlay::read_to_string(tune_root.join("progress").join("checkpoint.mediator")).map(|t| difficulty::MediatorTune::parse(&t)).unwrap_or_default();
                let preset = mc3_assets::overlay::read_to_string(tune_root.join("progress").join("definitions.rubberbanding")).ok().and_then(|t| {
                    let table = mc3_assets::rubberbanding::RubberBanding::parse(&t);
                    let ranges = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| difficulty::vehicle_co_ranges(&t)).unwrap_or_default();
                    let (start, end) = ranges.get(&sound::vp_name(car_path).to_ascii_lowercase()).copied().unwrap_or((0, 0xFF));
                    // In career (FUN_003F6D40 with the checkpoint mediator's career key and flow) the current race
                    // record's order and flow, then the fail-safe fade (FUN_003F6418, `checkpoint.mediator`).
                    if let Some((key, flow, retry, target, _)) = args.career_difficulty {
                        let m = mc3_assets::overlay::read_to_string(tune_root.join("progress").join("checkpoint.mediator")).map(|t| difficulty::MediatorTune::parse(&t)).unwrap_or_default();
                        let p = difficulty::career_preset(&table, race_kind, key, flow, &m, retry, target, career_scale);
                        if p.is_some() {
                            log::info!("difficulty preset: flow {flow} at career order {key}, retries {retry} / {target}");
                        }
                        return p;
                    }
                    let key = difficulty::arcade_key(start, end, -1);
                    let p = difficulty::race_preset(&table, race_kind, key);
                    if p.is_some() {
                        log::info!("difficulty preset: FillerRaces at career order {key}");
                    }
                    p
                });
                // The cruise's hookmen mediator (FUN_003E5F78 → FUN_003F6B88, vtable 0x630948): vt+0x30 FUN_003F6BD0 →
                // FUN_003F6018 with flow 3 keyed by the career order +0xABD (vt+0x3C FUN_003F6C90): the throttles scaled
                // by +0x3C (FUN_003F6308; vt+0x34's, else the constructor's 0.5) and, with a current career race, the
                // fail-safe fade (FUN_003F6418) by `hookmen.mediator` (no fail-safe keys: the constructor's defaults).
                let preset = match (&args.hookman_cars, race.is_none()) {
                    (Some((order, _)), true) => mc3_assets::overlay::read_to_string(tune_root.join("progress").join("definitions.rubberbanding"))
                        .ok()
                        .and_then(|t| mc3_assets::rubberbanding::RubberBanding::parse(&t).lookup(3, *order as i32))
                        .map(|p| difficulty::scale_throttles(p, career_scale.unwrap_or(difficulty::MEDIATOR_SCALE)))
                        .map(|p| match args.hookman_difficulty.and_then(|d| d.1) {
                            Some((retry, target)) => {
                                let m = mc3_assets::overlay::read_to_string(tune_root.join("progress").join("hookmen.mediator")).map(|t| difficulty::MediatorTune::parse(&t)).unwrap_or_default();
                                difficulty::fail_safe_fade(p, &m, retry, target)
                            }
                            None => p,
                        }),
                    _ => preset,
                };
                if let Some(p) = &preset {
                    game.lead_offsets = (p.ahead, p.behind);
                }
                let levels = career_levels.as_ref().map(|d| d.0.clone()).unwrap_or_default();
                // Only the checkpoint mediator's vt+0x34 (FUN_003F6D60) hands the realised ratio back to the race record.
                game.career_realised = career_levels.filter(|_| hook_levels.is_none()).map(|d| d.2);
                // FUN_003DD2D0's names: the vehicle table's order and the city (Tokyo has its own list).
                let vehicle_names = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_names(&t)).unwrap_or_default();
                let tokyo = game.variant.as_ref().is_some_and(|v| v.0 == "tokyo");
                // The local players are named first (FUN_003EDF18 calls FUN_003D1388 before FUN_003DD2D0), so the
                // opponents skip their names.
                let nickname = game.save.as_ref().map(|s| s.nickname().to_string());
                game.player_name = race::local_player_name(&game.strings, 0, args.players, nickname.as_deref());
                let mut names: Vec<String> = (0..args.players).map(|i| race::local_player_name(&game.strings, i, args.players, nickname.as_deref())).collect();
                for (slot, o) in r.opponents.iter().enumerate() {
                    let vp = o.car.to_ascii_lowercase();
                    let glb = std::path::Path::new(car_path).with_file_name(format!("{vp}.glb"));
                    let Ok(mut scene) = Scene::load(&glb) else {
                        log::warn!("opponent {vp}: no model at {}", glb.display());
                        continue;
                    };
                    scene.resolve_material_states(mc3_assets::gs::RenderState::CARS);
                    let heading = (-o.direction.x).atan2(-o.direction.z);
                    let start = mc3_assets::reset::ResetPoint { position: o.position, heading, name: String::new() };
                    let city = game.variant.as_ref().map(|v| v.0.clone()).unwrap_or_default();
                    // The opponent's carcfg (customisation.md "Opponent configs"): a default one (0x3D701C), then,
                    // for every race type but 1..3 (find_hook, hookman_cruise, follow), FUN_003D7760 loads
                    // `<race>/<NN>_<vp>.carcfg` (no shipped file has that form) or else the stock `<vp>.carcfg` onto it
                    // (FUN_004AFE60). Without a file the default stays (`WheelSettings::opponent_default`).
                    let loads = !matches!(r.race_type.to_ascii_lowercase().as_str(), "find_hook" | "hookman_cruise" | "follow");
                    // A set-up slot's name (racer setup +0x279, the arcade's `<vehicle>_<n>` preset) comes first.
                    let named = args.race_setup.as_ref().and_then(|s| s.slots.get(slot)?.as_ref()).map(|s| s.1.clone()).filter(|n| !n.is_empty());
                    let dir = tune_root.join("vehicle").join("customdata");
                    let hook = hook_cars.get(slot).filter(|_| race.is_none());
                    let cfg_name = loads.then(|| named.clone().into_iter().chain(std::iter::once(vp.clone())).find(|n| dir.join(format!("{n}.carcfg")).is_file())).flatten();
                    // FUN_003E8718: a hookman car's `CarConfig` (FUN_004BB5A8, applied by FUN_004AFE60).
                    let cfg_name = cfg_name.or_else(|| hook.and_then(|h| h.0.config.clone()).filter(|n| dir.join(format!("{n}.carcfg")).is_file()));
                    let cfg = cfg_name.as_ref().and_then(|n| Tune::load(dir.join(format!("{n}.carcfg"))).ok());
                    // Its name: seeded by the set-up slot's name's hash when it has one, else the car's vehicle table
                    // index; the local players' and earlier racers' names are skipped.
                    let seed = match &named {
                        Some(n) => race::name_hash(n),
                        None => vehicle_names.iter().position(|v| v.eq_ignore_ascii_case(&vp)).map_or(-1, |i| i as i32),
                    };
                    let name = race::opponent_name(&game.strings, seed, tokyo, &names);
                    log::info!("opponent {slot}: {vp}, carcfg {}, upgrade {}, name {name}", cfg_name.as_deref().unwrap_or("(default)"), o.upgrade);
                    let wheels = cfg.as_ref().map_or_else(carsim::carcfg::WheelSettings::opponent_default, carsim::carcfg::WheelSettings::from_carcfg);
                    // Its sound records' upgrade levels (the default carcfg's are 0).
                    let audio_levels = cfg.as_ref().map(|c| engine_sound::AudioLevels::from_levels(&crate::garage::Upgrades::from_carcfg(c).state)).unwrap_or_default();
                    let mut opponent_vinyl = None;
                    if let Some(cfg) = &cfg {
                        // Its paint job, plate and vinyl, as the player's (apply_car_paint).
                        let choice = mc3_assets::vinyl::CarVinyl::from_carcfg(cfg);
                        let assets = tune_root.parent().unwrap_or(&tune_root);
                        match apply_car_paint(&mut scene, assets, Some(cfg), Some(&choice).filter(|c| c.index > 0)) {
                            Ok((_, v)) => opponent_vinyl = v,
                            Err(e) => log::warn!("opponent {vp} paint: {e:#}"),
                        }
                    }
                    // FUN_004ADD20: the career's re-levelled upgrade (+0xDD) replaces the slot's.
                    let upgrade = levels.get(slot).copied().flatten().map_or(o.upgrade, |l| l as f32 / 100.0);
                    let tune = car_tune_upgraded(&audio_root, &vp, upgrade).map(|mut t| {
                        t.carcfg_wheels = Some(wheels.clone());
                        t
                    });
                    match spawn_point(&world, &game.city, game.tune_dir.as_deref(), &city, scene.spawn_shift, 0, Some(&start), (0, 1)) {
                        Ok((x, y, z, h, up)) => match Car::new(&mut world, &scene, Vec3::new(x, y, z), h, up, tune) {
                            Ok(mut c) => {
                                log::info!("opponent {vp} at ({x:.0}, {y:.1}, {z:.0})");
                                // The body parts its carcfg selects (stock without one).
                                c.select_parts(|k| cfg.as_ref().map_or(0, |c| c.f32(k, 0.0) as i32));
                                // FUN_00416BB8: the AI's arcade flags (no Spin180 / Reverse180).
                                if let Some(a) = &mut c.arcade {
                                    a.ai_flags();
                                }
                                c.vinyl = opponent_vinyl.take();
                                // The export sized the tyres for the stock `<vp>.carcfg`; with the default carcfg the
                                // game draws the default's sizes.
                                if cfg.is_none() {
                                    if let Ok(stock) = Tune::load(tune_root.join("vehicle").join("customdata").join(format!("{vp}.carcfg"))) {
                                        c.rescale_wheels(&carsim::carcfg::WheelSettings::from_carcfg(&stock), &wheels);
                                    }
                                }
                                // FUN_003D2CF0 (0x3D3028): every racer of the list DAT_00618B68 takes the session's AI
                                // nitro level +0x44 as its nitro's cap (+0x180 → +0x10); the race setup's car reset
                                // (FUN_002DA428) then fills its charges to min(cap, NitrosMax).
                                if let Some(n) = &mut c.nitro {
                                    n.cap = args.session_nitros as i32;
                                    n.reset();
                                }
                                let mut progress = race::RaceProgress::new(r);
                                progress.wide = true;
                                let rubber_band = match &preset {
                                    Some(p) => ai_driver::RubberBand::from_preset(p),
                                    None => ai_driver::RubberBand::from_record(o.throttle_limit, &o.rubber_band),
                                };
                                // The race's laps replace the route's (race +0x664).
                                let laps = r.laps.unwrap_or(1);
                                // FUN_003D6E88: a car of vehicle class 9 / 10 (FUN_004B2178) makes a cop record (type
                                // 2), whose path class (FUN_00411000) starts watching from its place (state 1) and does
                                // not follow the route.
                                let class = classes.get(&vp).copied();
                                let cop = matches!(class, Some(9 | 10));
                                let route = if cop || hook.is_some() { None } else { game.ai_graph.as_ref().and_then(|g| ai_route::AiRoute::new(o.route.clone(), laps, r.shortcuts.clone(), g)) };
                                // A hookman car (record type 1): its driver on the cruise route, the race's laps its own.
                                let hook_ai = hook.map(|(h, laps, f)| {
                                    let follow = f.as_ref().map(|(r, l, sc, _)| (r.clone(), *l, sc.clone()));
                                    let mut ai = hookman::HookmanAi::new(Some((o.route.clone(), *laps)), follow, h.mode, h.start, f.as_ref().map(|f| f.3));
                                    (ai.uid, ai.hookman) = (h.uid, h.hookman);
                                    ai
                                });
                                if route.is_none() && !cop && hook.is_none() {
                                    log::warn!("opponent {vp}: no route; heading for the checkpoints");
                                }
                                // The light groups with its carcfg's part kits (0 with the default carcfg).
                                let kit = |k: &str| cfg.as_ref().map_or(0, |c| c.f32(k, 0.0) as i32);
                                let mut lights = glow::CarLights::new(&scene.exhaust, glow::Kits { front: kit("FrontBumperIdx"), rear: kit("RearBumperIdx"), brush: kit("BrushGuardIdx"), tail: kit("TaillightGeomIdx") });
                                if let Some(b) = &c.bones {
                                    lights.bind_bones(&scene.exhaust, &scene.exhaust_bones, |k| b.moves(k));
                                }
                                let head_color = glow::headlight_color(
                                    Tune::load(tune_dir.join("vehicle").join("customdata").join(&vp).join("default.mccarcustom")).ok().is_some_and(|c| c.f32("m_hasXenonHeadlights", 0.0) != 0.0),
                                );
                                let exhaust = build_exhaust(&scene, cfg.as_ref(), &tune_root, tune_root.parent().unwrap_or(&tune_root)).unwrap_or_else(|e| {
                                    log::warn!("opponent {vp} exhaust: {e:#}");
                                    None
                                });
                                names.push(name.clone());
                                game.opponents.push(OpponentCar { exhaust, water: game.water_tunes.as_ref().map(|t| water::WaterFx::new(t, false)), wheel_fx: game.wheel_fx.as_ref().map(|w| w.fresh()), car: racer_locks(c, cop, game.career.as_ref()), rider_draw: None, start_time: if cop { 0.0 } else { o.early_start }, scene, model: None, driver: ai_driver::Driver::new(), vp: vp.clone(), name, audio_levels, impacts: Vec::new(), progress, rubber_band, traffic_penalty: 1.0, disrupted: false, powerup_timer: 0.0, racer_stepped: false, competitor: !cop && o.competitor, route, nav: None, cop, cop_ai: cop.then(|| cop::CopAi::with_route(o.cop, o.enabled_at_start, Some((o.route.clone(), laps))).non_competitor(!o.competitor)), class, id: game.opponents.len(), curve: None, road: (Vec3::ZERO, 0.0), sst_request: false, path_nitro: 0, nitro_request: 0, nitro_wait: 0.0, nitro_from: Vec3::ZERO, lights, head_color, hold: {
                                    // The race path reset FUN_003F9E78; the cop path reset FUN_004111B0 runs it, then FUN_003FA048 again.
                                    let mut r = || engine_sound::Lcg::default().next01();
                                    let mut h = prerace::Hold::reset(&mut r);
                                    if cop {
                                        h.rearm(&mut r);
                                    }
                                    h
                                }, recovery: recovery::Monitor::default(), launch: false, launch_timer: 0.0, launch_steer: 0.0, action: None, ramming: false, ram_done: false, rams_player: o.rams_player, nav_ran: false, wall: -8.0, avoid_times: [0.0; 24], local: None, trip: None, won: false, lead: f32::MAX, hook: hook_ai });
                                if let Some(o) = game.opponents.last_mut() {
                                    o.rider_draw = rider_setup(&mut o.car, &game.scene_dir, &tune_root, &vp, cfg.as_ref());
                                }
                            }
                            Err(e) => log::warn!("opponent {vp}: {e:#}"),
                        },
                        Err(e) => log::warn!("opponent {vp}: {e:#}"),
                    }
                }
            }
            // Local players 2..N (M-01): the player's car (scene, paint, tune) again on FUN_003DC558's grid, each a
            // racer of the race with its own chase camera. The game's other players pick their own cars in the
            // front end (U-03); here they share the player's.
            for slot in 1..args.players {
                let city = game.variant.as_ref().map(|v| v.0.clone()).unwrap_or_default();
                let scene = car_scene.clone();
                let placed = spawn_point(&world, &game.city, game.tune_dir.as_deref(), &city, scene.spawn_shift, args.reset_point, race_start.as_ref(), (slot, args.players))
                    .and_then(|(x, y, z, h, up)| Ok((Car::new(&mut world, &scene, Vec3::new(x, y + args.drop, z), h, up, game.car_tune.clone())?, h)));
                let (mut c, h) = match placed {
                    Ok(p) => p,
                    Err(e) => {
                        log::warn!("player {}: {e:#}", slot + 1);
                        continue;
                    }
                };
                c.player_setup();
                c.zones = car.zones.clone();
                c.vinyl = car.vinyl.clone();
                c.keep_parts(&car);
                let kit = |k: &str| cfg.as_ref().map_or(0, |c| c.f32(k, 0.0) as i32);
                let mut lights = glow::CarLights::new(&scene.exhaust, glow::Kits { front: kit("FrontBumperIdx"), rear: kit("RearBumperIdx"), brush: kit("BrushGuardIdx"), tail: kit("TaillightGeomIdx") });
                if let Some(b) = &c.bones {
                    lights.bind_bones(&scene.exhaust, &scene.exhaust_bones, |k| b.moves(k));
                }
                if let Some(player_chase) = &game.chase {
                    let mut chase = match player_chase.pov.clone() {
                        Some(pov) => ChaseCamera::pov(player_chase.tune.clone(), pov),
                        None => ChaseCamera::new(player_chase.tune.clone(), h),
                    };
                    step_camera(&mut chase, &c, &world);
                    game.local_chase.push(chase);
                }
                let empty = mc3_assets::race::Race::default();
                let progress = race::RaceProgress::new(race.as_ref().unwrap_or(&empty));
                log::info!("player {} at grid slot {slot}", slot + 1);
                let id = game.opponents.len();
                // The player's car and carcfg: the player's effect.
                let mut c = c;
                c.hill_cam = Some(game.hill_cam);
                game.opponents.push(OpponentCar { exhaust: game.exhaust.clone(), water: game.water_tunes.as_ref().map(|t| water::WaterFx::new(t, true)), wheel_fx: game.wheel_fx.as_ref().map(|w| w.fresh()), car: c, rider_draw: None, start_time: 0.0, scene, model: None, driver: ai_driver::Driver::new(), vp: sound::vp_name(car_path), name: race::local_player_name(&game.strings, slot, args.players, None), audio_levels: Default::default(), impacts: Vec::new(), progress, rubber_band: ai_driver::RubberBand::from_record(1.0, &Default::default()), traffic_penalty: 1.0, disrupted: false, powerup_timer: 0.0, racer_stepped: false, competitor: true, route: None, nav: None, cop: false, cop_ai: None, class: None, id, curve: None, road: (Vec3::ZERO, 0.0), sst_request: false, path_nitro: 0, nitro_request: 0, nitro_wait: 0.0, nitro_from: Vec3::ZERO, lights, head_color: game.head_color, hold: prerace::Hold::reset(&mut || 0.0), recovery: recovery::Monitor::default(), launch: false, launch_timer: 0.0, launch_steer: 0.0, action: None, ramming: false, ram_done: false, rams_player: 0, nav_ran: false, wall: -8.0, avoid_times: [0.0; 24], local: Some(slot), trip: Some(racestats::Trip::default()), won: false, lead: f32::MAX, hook: None });
                if let Some(o) = game.opponents.last_mut() {
                    o.rider_draw = rider_setup(&mut o.car, &game.scene_dir, &tune_root, &sound::vp_name(car_path), cfg.as_ref());
                }
            }
            game.local_controls = vec![Controls::default(); args.players.saturating_sub(1)];
            game.local_cam_index = vec![game.cam_index; game.local_chase.len()];
            game.local_looking = (0..game.local_chase.len()).map(|_| (false, None)).collect();
            game.local_splashes = vec![Vec::new(); args.players.saturating_sub(1)];
            game.local_lap_text = vec![(1, -1.0); args.players.saturating_sub(1)];
            game.local_blend = (0..game.local_chase.len()).map(|_| None).collect();
            game.local_camfx = vec![game.camfx.clone(); game.local_chase.len()];
            game.local_blend_view = vec![None; game.local_chase.len()];
            // The race reset's kind-16 prepares, held until the racers exist.
            for a in std::mem::take(&mut game.racer_actions) {
                racer_action(&mut game.opponents, a);
            }
            // FUN_003F7640: every player's car +0x16C = 9 (full throttle, no brake) for the whole frenzy race.
            if game.frenzy.is_some() {
                car.input_override = frenzy::INPUT_OVERRIDE;
            }
            if let Some(r) = &race {
                game.cop_immune = r.cop_immune.clone();
                // The pre-race state's enter (FUN_003EDB50 → FUN_003DF4D8): without an intro cutscene, a race with a
                // pre-race camera (+0x734) raises event 7, the pre-race chatter, for its cars' classes (the vehicle list
                // DAT_0070E584: class 5 chopper, 4 muscle; bit 0 / 1 of the argument), when there are AI cars
                // (FUN_003D9FE0: vehicles − players > 0) and the career root's left state (FUN_004C0928) ≠ 3, which
                // the audio side tests when it takes the event.
                if game.cutscene.is_none() && game.pre_race_cam.is_some() && game.opponents.iter().any(|o| o.local.is_none()) {
                    let classes = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("vehicle.lst")).map(|t| hud::vehicle_classes(&t)).unwrap_or_default();
                    let player = sound::vp_name(car_path);
                    let all: Vec<Option<usize>> = std::iter::once(classes.get(&player).copied()).chain(game.opponents.iter().map(|o| o.class)).collect();
                    let bits = u32::from(all.contains(&Some(5))) | u32::from(all.contains(&Some(4))) << 1;
                    game.speech_events.push((sound::speech_event::PRERACE, bits));
                }
            }
            game.car_scene = Some(car_scene);
            game.world = Some(world);
            // The player's slipstream turbo is not built in frenzy (18) and autocross (21) (0x511424). Its ability
            // locks (FUN_002DF9A0 at 0x5114F4, not in a network game) come from the unlocker and the profile.
            let race_kind = race.as_ref().and_then(|r| race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)));
            if matches!(race_kind, Some(18 | 21)) {
                car.slipstream = None;
            }
            if let Some((_, u, p)) = &game.career {
                car.locks = career::player_locks(u, p, race_kind);
            }
            game.locks_race_kind = race_kind;
            // The race load's pickup set-up (FUN_003D49D0 → FUN_00550F00, offline): `SwapPosition` stays only with two
            // players, no opponents (race +0x18) and capture the flag (10 / 11); `+1 Nitro` only with reward 12
            // `NITRO` unlocked (FUN_004D4708, default unlocked). The grid is the city manager's (propglow::Grid).
            if let (Some(r), Some((pg, _))) = (race.as_ref(), game.prop_glows.as_ref()) {
                let on = args.powerups.unwrap_or(matches!(race_kind, Some(10 | 11 | 13 | 15 | 20)));
                let swap = args.players == 2 && game.opponents.is_empty() && matches!(race_kind, Some(10 | 11));
                let nitro = game.career.as_ref().is_none_or(|(_, u, p)| u.reward(p, career::reward::NITRO));
                let mut pk = pickups::Pickups::new(&r.powerups, on, pg.grid, swap, nitro);
                // No records of its own (race +0x88 = 0): the checkpoint classes (4..9, 16..18, 21, 22) and paint (20)
                // build them along the checkpoints (slot +0xEC FUN_003F3308 / FUN_003EB558).
                if on && pk.list.is_empty() && matches!(race_kind, Some(4..=9 | 16..=18 | 20..=22)) {
                    let cps: Vec<([f32; 7], f32)> = r.checkpoints.iter().copied().zip(r.checkpoint_arrow.iter().copied()).collect();
                    let ordered = matches!(race_kind, Some(7 | 8 | 9 | 19 | 21 | 22));
                    let physics = &game.world.as_ref().expect("the world is loaded").physics;
                    // The world's ray query (level vtable 0x6274B8 +0x60 FUN_004E76D0) from 2 m above to 2 m below:
                    // the low byte 0xF takes all four object lists and the per-object test (+0x114 FUN_004E4ED0) gets
                    // nothing excluded and the type / include masks −1, so every body counts, the cars too.
                    let probe = |q: Vec3| {
                        let ray = rapier3d::prelude::Ray::new(q + Vec3::Y * 2.0, -Vec3::Y);
                        physics.cast_ray(&ray, 4.0, true, rapier3d::prelude::QueryFilter::default()).map(|(_, toi)| q + Vec3::Y * (2.0 - toi))
                    };
                    pk = pickups::Pickups::along(&cps, ordered, pg.grid, nitro, &probe);
                }
                // The race start FUN_003DEAB8 → race vt+0xA4 FUN_003DCFF0 → FUN_00550E90.
                pk.reset(game.clock);
                if !pk.list.is_empty() {
                    log::info!("pickups: {} records (power-ups {})", pk.list.len(), if on { "on" } else { "off" });
                    game.pickups = Some(pk);
                    game.held = vec![pickups::NONE; 1 + game.opponents.len()];
                    game.holders = vec![powerups::Holder::default(); 1 + game.opponents.len()];
                    game.stealth_groups = vec![None; 1 + game.opponents.len()];
                    game.bouncy_saved = vec![None; 1 + game.opponents.len()];
                    game.load_pickup_art();
                }
            }
            game.player_rider = rider_setup(&mut car, &game.scene_dir, &tune_root, &sound::vp_name(car_path), cfg.as_ref());
            game.car = Some(car);
            game.use_chase = true;
            if let Some((_, cam, live)) = garage {
                game.fly = cam;
                game.garage_cam = Some(live);
                game.use_chase = false;
                // The garage is the front end (game state 4): no race HUD.
                game.hud_on = false;
            }
            game.load_props();
            game.load_race_props();
            log::info!("driving: spawn ({x:.0}, {ground:.1}, {z:.0})");
        }
        Ok(game)
    }

    fn upload(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue) {
        // A kept city keeps its model (the swap hands it over); its instances are reset below.
        let city = match self.city_model.filter(|_| self.city_kept) {
            Some(id) => id,
            None => renderer.add_model(device, queue, &self.city),
        };
        // The props' break parts are drawn only once their parent breaks (`Props::break_parts`).
        if let Some(transforms) = props::hidden_parts(&self.city) {
            renderer.set_instances(queue, city, &transforms);
        } else if self.city_kept {
            // The old game's props may have moved instances.
            renderer.set_instances(queue, city, &self.city.instances.iter().map(|i| i.transform).collect::<Vec<_>>());
        }
        self.city_model = Some(city);
        // Every car's draw uploads its own dent table (FUN_002FD818 → FUN_002FD4A8 → FUN_002FD2E8): the player's is
        // slot 0, an opponent's its id + 1 (`dent_slot`).
        for o in &mut self.opponents {
            let id = renderer.add_model(device, queue, &o.scene);
            renderer.set_model_dent(id, dent_slot(o.id));
            o.model = Some(id);
        }
        if let Some(car) = &self.car_scene {
            let id = renderer.add_model(device, queue, car);
            renderer.set_model_dent(id, Some(0));
            self.car_model = Some(id);
        }
        self.upload_trains(renderer, device, queue);
        self.upload_traffic(renderer, device, queue);
        self.upload_reflectors(renderer, device, queue);
        for (scene, id) in &mut self.marker_models {
            *id = Some(renderer.add_model(device, queue, scene));
        }
        for (scene, id) in &mut self.chunk_models {
            *id = Some(renderer.add_model(device, queue, scene));
        }
        for (scene, id) in &mut self.part_models {
            *id = Some(renderer.add_model(device, queue, scene));
        }
        // One `hud_powerup` slot per pickup record.
        if let (Some((scene, id)), Some(pk)) = (&mut self.pickup_model, &self.pickups) {
            let per = scene.instances.len();
            let one: Vec<_> = scene.instances[..per].to_vec();
            scene.instances = (0..pk.list.len().max(1)).flat_map(|_| one.iter().cloned()).collect();
            *id = Some(renderer.add_model(device, queue, scene));
            scene.instances.truncate(per);
        }
        // One icon slot per racer car (the opponents, AI and local players).
        if let Some((scene, id)) = &mut self.icon_model {
            let per = scene.instances.len();
            let one: Vec<_> = scene.instances[..per].to_vec();
            scene.instances = (0..self.opponents.len().max(1)).flat_map(|_| one.iter().cloned()).collect();
            *id = Some(renderer.add_model(device, queue, scene));
            scene.instances.truncate(per);
        }
        self.upload_bangers(renderer, device, queue);
        if let Some((_, scene, id)) = &mut self.hud_arrow {
            let m = renderer.add_model(device, queue, scene);
            renderer.set_overlay(m, true);
            *id = Some(m);
        }
    }

    /// The playing cutscene's actors (F-51, cutscenes.md "Actors"): the game makes each a pedestrian-system instance
    /// (FUN_0045E968); a race starter's body is its `rider.ppf` slot (`customriders.txt`, `cutscene::rider_slot`),
    /// exported as `riders/rider_NN.glb`. An actor without a model is not drawn.
    fn load_cutscene_actors(&mut self, tune_root: &std::path::Path) {
        self.cutscene_actors.clear();
        let Some(cs) = &self.cutscene else { return };
        let riders = mc3_assets::overlay::read_to_string(tune_root.join("vehicle").join("customdata").join("customriders.txt")).unwrap_or_default();
        for a in cs.actors() {
            let Some(slot) = cutscene::rider_slot(&riders, a.name) else {
                log::info!("cutscene actor {}: no rider slot, not drawn", a.name);
                continue;
            };
            let glb = self.scene_dir.join("riders").join(format!("rider_{slot:02}.glb"));
            match skinned_actor(a.name, &glb, tune_root) {
                Ok(actor) if a.values.len() >= 3 + 3 * actor.skin.joints.len() => {
                    log::info!("cutscene actor {} = rider {slot}", a.name);
                    self.cutscene_actors.push(actor);
                }
                Ok(actor) => log::info!("cutscene actor {}: {} values for {} bones, not drawn", a.name, a.values.len(), actor.skin.joints.len()),
                Err(e) => log::info!("cutscene actor {}: {} not loaded ({e:#})", a.name, glb.display()),
            }
        }
    }

    fn upload_bangers(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue) {
        for (scene, id) in &mut self.banger_models {
            if id.is_none() {
                *id = Some(renderer.add_model(device, queue, scene));
            }
        }
    }

    /// The race props (FUN_003D6240 → FUN_00392068 → FUN_003939B0): each `.rac` banger's type from its pack (the
    /// race's layout pack or its own; `Banger::pack`) at its matrix (`Banger::rows`), drawn from the pack's model
    /// (`<scene>/props/<stem>_<pack>.glb`, part `<type>@…`), and, when lit, filed into the prop manager's cell lists
    /// (the level entry vt+0x50 → FUN_00388318 → FUN_0038D608: FUN_0038D0A8, enabled) for its glows. Types only in
    /// the city library (`d_prop_fwy_trailer_01x`, …; found by name among the loaded types, FUN_00392928) take the
    /// meshes of the library's first instance of the type, moved to the banger's matrix. Lit ones add their light
    /// records to the light grid (FUN_00259608). Their bodies (`load_race_props`): the type's archetype
    /// (`props/<pack>_physics.json`, or the library's) at the banger's matrix.
    fn load_bangers(&mut self, assets: &std::path::Path, stem: &str) {
        self.banger_models.clear();
        self.race_body_json = None;
        // The bodies: kinds 5 / 6 enter the level static (vt+0x38 FUN_0038D588 → vt+0x5C FUN_00390A08 → level
        // vt+0x84), kinds 9 / 10 inactive (FUN_00388230 → level vt+0x88, then vt+0x50 FUN_00388318), activating like
        // the library's; other kinds (the R* logo 13) are not made here.
        let mut archetypes: Vec<serde_json::Value> = Vec::new();
        let mut bodies: Vec<serde_json::Value> = Vec::new();
        // The R* logos enter like 9 / 10 (their vt+0x50 FUN_00397CB8 runs FUN_00388318 first).
        let mut add_body = |archetypes: &mut Vec<serde_json::Value>, list: Option<&serde_json::Value>, name: &str, kind: u8, k: usize, rows: [glam::Vec3; 4], logo: Option<u32>| {
            if !matches!(kind, 5 | 6 | 9 | 10 | 13) {
                return;
            }
            let Some(a) = list.and_then(|l| l.as_array()).and_then(|l| l.iter().find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))) else { return };
            let index = archetypes.iter().position(|x| x["name"] == a["name"]).unwrap_or_else(|| {
                archetypes.push(a.clone());
                archetypes.len() - 1
            });
            let m = glam::Mat4::from_cols(rows[0].extend(0.0), rows[1].extend(0.0), rows[2].extend(0.0), rows[3].extend(1.0));
            bodies.push(serde_json::json!({ "archetype": index, "class": u32::MAX, "index": k, "matrix": m.to_cols_array(), "stays": matches!(kind, 5 | 6), "logo": logo, "kind": kind }));
        };
        let read_json = |path: std::path::PathBuf| -> Option<serde_json::Value> { serde_json::from_slice(&mc3_assets::overlay::read(path).ok()?).ok() };
        let library_physics = read_json(self.scene_dir.join(format!("{stem}_props_physics.json")));
        let race_name = |k: usize, name: &str| format!("race#prop{}.{k}@{name}", u32::MAX);
        let mut packs: Vec<(String, Vec<usize>)> = Vec::new();
        let split = !self.local_controls.is_empty();
        let mut rand = crate::sound::GameRand::shared();
        let mat = |rows: [glam::Vec3; 4]| glam::Mat4::from_cols(rows[0].extend(0.0), rows[1].extend(0.0), rows[2].extend(0.0), rows[3].extend(1.0));
        let mut library: Option<Option<Vec<u8>>> = None;
        let mut from_library: Vec<mc3_assets::Instance> = Vec::new();
        let mut logo_count = 0u32;
        for (k, b) in self.race_bangers.iter().enumerate() {
            let Some(pack) = b.pack() else {
                // Any other name must already be a loaded type (FUN_003939B0 hangs otherwise): the city library's.
                let lib = library.get_or_insert_with(|| mc3_assets::overlay::read(assets.join("resources").join("prop").join(format!("{stem}_props.pck"))).ok());
                let found = lib.as_deref().map(|d| mc3_assets::prop::library_instance(d, &b.name));
                let Some(Ok(Some(li))) = found else {
                    log::warn!("race prop {}: no placed instance of the type in the {stem} library", b.name);
                    continue;
                };
                let rows = b.rows();
                let to = mat(rows) * mat(li.rows).inverse();
                let key = format!("#prop{}.{}@", li.class, li.index);
                let n = from_library.len();
                from_library.extend(self.city.instances.iter().filter(|i| i.name.contains(&key)).map(|i| mc3_assets::Instance { transform: to * i.transform, name: race_name(k, &i.name), ..i.clone() }));
                add_body(&mut archetypes, library_physics.as_ref().map(|j| &j["archetypes"]), &b.name, li.ty.kind, k, rows, None);
                if n == from_library.len() {
                    log::warn!("race prop {}: library instance {key} has no mesh", b.name);
                }
                if !li.ty.lights.is_empty() {
                    let p = li.ty.placed(rows, u32::MAX, k as u32, || rand.next());
                    if let Some(grid) = &mut self.light_grid {
                        p.lights.iter().for_each(|l| grid.add(*l));
                    }
                    if let Some((pg, _)) = &mut self.prop_glows {
                        pg.add(p, split);
                    }
                }
                continue;
            };
            match packs.iter_mut().find(|(p, _)| p.eq_ignore_ascii_case(&pack)) {
                Some((_, list)) => list.push(k),
                None => packs.push((pack, vec![k])),
            }
        }
        let mut merged = Scene::default();
        if !from_library.is_empty() {
            merged.append(self.city.subset(from_library));
        }
        for (pack, list) in packs {
            let file = format!("{stem}_{pack}").to_ascii_lowercase();
            let scene = match Scene::load(self.scene_dir.join("props").join(format!("{file}.glb"))) {
                Ok(s) => s,
                Err(e) => {
                    log::warn!("race props {file}: {e:#}");
                    continue;
                }
            };
            let types = mc3_assets::overlay::read(assets.join("resources").join("prop").join(format!("{file}.pck")))
                .ok()
                .and_then(|b| mc3_assets::prop::PropType::all(&b).map_err(|e| log::warn!("race props {file}: {e:#}")).ok())
                .unwrap_or_default();
            let physics = read_json(self.scene_dir.join("props").join(format!("{file}_physics.json")));
            let mut placed = scene.clone();
            placed.instances.clear();
            for k in list {
                let b = &self.race_bangers[k];
                // The R* logos (kind 13, class 13 FUN_00397C10): numbered by the prop factory's running kind-13 count
                // (FUN_00392D48, instance +0x70); vt+0x50 FUN_00397CB8 disables them (+8 bit 7 cleared, vt+0x60(1))
                // outside career (DAT_00619B00 ≠ 2) or once their bit is set in the city's profile word.
                let mut logo = None;
                if types.iter().any(|t| t.name.eq_ignore_ascii_case(&b.name) && t.kind == 13) {
                    let bit = logo_count;
                    logo_count += 1;
                    match self.career_logos {
                        Some((_, word)) if word & (1u32 << (bit & 31)) == 0 => logo = Some(bit),
                        _ => continue,
                    }
                }
                let rows = b.rows();
                let m = mat(rows);
                let prefix = format!("{}@", b.name.to_ascii_lowercase());
                let parts: Vec<_> = scene.instances.iter().filter(|i| i.name.to_ascii_lowercase().starts_with(&prefix)).collect();
                if parts.is_empty() {
                    log::warn!("race prop {}: no mesh in {file}", b.name);
                }
                placed.instances.extend(parts.into_iter().map(|i| mc3_assets::Instance { transform: m * i.transform, name: race_name(k, &i.name), ..i.clone() }));
                if let Some(t) = types.iter().find(|t| t.name.eq_ignore_ascii_case(&b.name)) {
                    add_body(&mut archetypes, physics.as_ref().map(|j| &j["archetypes"]), &b.name, t.kind, k, rows, logo);
                }
                if let Some(t) = types.iter().find(|t| t.name.eq_ignore_ascii_case(&b.name))
                    && !t.lights.is_empty()
                {
                    // vt+0x64 FUN_0038F510: each light record goes into the light grid (FUN_00259608) and the prop
                    // into the glow cells.
                    let p = t.placed(rows, u32::MAX, k as u32, || rand.next());
                    if let Some(grid) = &mut self.light_grid {
                        p.lights.iter().for_each(|l| grid.add(*l));
                    }
                    if let Some((pg, _)) = &mut self.prop_glows {
                        pg.add(p, split);
                    }
                }
            }
            if !placed.instances.is_empty() {
                merged.append(placed);
            }
        }
        if !merged.instances.is_empty() {
            self.banger_models.push((merged, None));
        }
        if !bodies.is_empty() {
            self.race_body_json = Some(serde_json::json!({ "archetypes": archetypes, "bodies": bodies }));
        }
    }

    /// The race props' bodies in the current world (after `load_bangers` and the world).
    fn load_race_props(&mut self) {
        if let (Some(old), Some(world)) = (self.race_props.take(), &mut self.world) {
            old.remove(world);
        }
        let (Some(json), Some(world), Some((scene, _))) = (self.race_body_json.clone(), &mut self.world, self.banger_models.first()) else { return };
        match props::Props::from_json(json, world, scene) {
            Ok(p) => {
                log::info!("race props: {} bodies", p.len());
                self.race_props = Some(p);
            }
            Err(e) => log::warn!("race prop bodies: {e:#}"),
        }
    }

    fn upload_reflectors(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue) {
        if let Some((_, scene, id)) = &mut self.reflectors {
            *id = Some(renderer.add_model(device, queue, scene));
        }
    }

    /// `<assets>/city/<city>/<city>_reflector.ait` and the stud model `<data>/fx_reflector.glb`.
    fn load_reflectors(&self, city: &str) -> Option<(reflectors::ReflectorField, Scene)> {
        let assets = std::path::Path::new(self.tune_dir.as_deref()?).parent()?;
        let path = assets.join("city").join(city).join(format!("{city}_reflector.ait"));
        let model = self.scene_dir.join("fx_reflector.glb");
        if !path.exists() || !model.exists() {
            return None;
        }
        let load = || -> Result<(reflectors::ReflectorField, Scene)> {
            let field = reflectors::ReflectorField::new(mc3_assets::reflector::Reflectors::load(&path)?);
            let mut scene = Scene::load(&model)?;
            let mut one = std::mem::take(&mut scene.instances);
            // FUN_001DBD08: the defaults (fogblend 0: unfogged) and alphablend 1; `road_reflector.shadert` blends normally
            // over alphafunc notequal 0 with depth.
            for i in &mut one {
                i.pass = mc3_assets::Pass::Unfogged;
            }
            scene.instances = (0..field.capacity).flat_map(|_| one.iter().cloned()).collect();
            Ok((field, scene))
        };
        match load() {
            Ok(r) => {
                log::info!("{city}: {} reflector rails, {} stud slots", r.0.data.rails.len(), r.0.capacity);
                Some(r)
            }
            Err(e) => {
                log::warn!("{city}: no reflectors: {e:#}");
                None
            }
        }
    }

    /// FUN_002DADE8 on racer `i`'s holder: its effect and shot end, the held type is dropped.
    fn reset_holder(&mut self, i: usize) {
        let mut fx = Vec::new();
        if let (Some(held), Some(h)) = (self.held.get_mut(i), self.holders.get_mut(i)) {
            powerups::reset(i, held, h, &self.powerup_tunes, &mut fx);
        }
        self.powerup_fx(fx);
    }

    /// The holders once a frame (game step `dt`): the player's IN_ZONE press fires the held type when it can (the
    /// controller's FUN_0050E578 sets flag 0x10, FUN_0050CE60 → FUN_002DB6A0 with LOOKBACK as the backwards flag),
    /// then every racer's holder update FUN_002DAEC8 (the vehicle update FUN_002C35F8 at 0x2C3734). The AI's use is
    /// not ported.
    fn powerup_step(&mut self, controls: &Controls, dt: f32) {
        if self.holders.is_empty() || self.world.is_none() {
            return;
        }
        let mut fx = std::mem::take(&mut self.pending_powerup_fx);
        if controls.in_zone {
            let free = self.car.as_ref().is_some_and(|c| c.free());
            if let (Some(held), Some(h)) = (self.held.get_mut(0), self.holders.get_mut(0)) {
                let kind = *held;
                if powerups::fire(0, held, h, controls.lookback, free, &self.powerup_tunes, &mut fx) {
                    log::info!("powerup: the player fires type {kind}{}", if controls.lookback { " backwards" } else { "" });
                }
            }
        }
        let world = self.world.as_ref().unwrap();
        let poses: Vec<glam::Mat4> = self.car.iter().map(|c| c.pose(world)).chain(self.opponents.iter().map(|o| o.car.pose(world))).collect();
        powerups::update(dt, &mut self.holders, &poses, &self.powerup_tunes, &mut fx);
        // Stealth's per-frame slot FUN_002F37B0: with less than 1 s left the cloak (+0x281) is set when a draw of the
        // game's rand (× 2⁻¹⁵) is below the time left, else cleared.
        let mut sim_rand = engine_sound::Lcg::default();
        for (i, h) in self.holders.iter().enumerate() {
            let Some(a) = h.active.filter(|a| a.kind == powerups::STEALTH && a.timer > 0.0 && a.timer < 1.0) else { continue };
            let car = if i == 0 { self.car.as_mut() } else { self.opponents.get_mut(i - 1).map(|o| &mut o.car) };
            if let Some(car) = car {
                car.cloaked = sim_rand.next01() < a.timer;
            }
        }
        self.powerup_fx(fx);
    }

    /// The racers' powerup use in their step FUN_003FC940 (after the reactions, so per physics step): past 5 s of race
    /// clock, for each local player (FUN_00514528 order) and then each other AI racer (DAT_00618B68) within 50 m in x /
    /// z whose holder's effect is not Stealth (FUN_002DB4A0 ≠ 4), FUN_003FD6C0 → FUN_003FD3F0 (`powerups::ai_roll`)
    /// while no action is pending (+0x133); the team test before it (race +0x84 == 3 or the session's +0x24: the same
    /// team, other +0x30 / racer +0x40, is skipped) has no team data in the port, so every car counts. Then the stuck
    /// test FUN_003FD2A0 (`powerups::ai_stuck`). An action reaches the driver in the same racer update (FUN_004032A8 →
    /// FUN_003FB948 clears the timer; FUN_00417300 flags 0x10 / 0x20 → FUN_002DB6A0), which fires the holder.
    #[allow(clippy::too_many_arguments)]
    fn ai_powerups(world: &vehicle::World, player: Option<&vehicle::Car>, opponents: &mut [OpponentCar], held_types: &mut [u32], holders: &mut [powerups::Holder], tunes: &[powerups::PowerupTune], pending: &mut Vec<powerups::Fx>, clock: f32, dt: f32) {
        if holders.is_empty() {
            return;
        }
        let mut sim_rand = engine_sound::Lcg::default();
        let mut rand = || sim_rand.next01();
        // The cars: the local players first (player 0, then the split-screen slots), then the AI racers.
        let pos_of = |c: &vehicle::Car| c.pose(world).w_axis.truncate();
        let mut players: Vec<(usize, usize, Vec3)> = player.into_iter().map(|c| (0, 0, pos_of(c))).collect();
        players.extend(opponents.iter().enumerate().filter_map(|(j, o)| o.local.map(|s| (s, j + 1, pos_of(&o.car)))));
        players.sort_by_key(|p| p.0);
        let racers: Vec<(usize, Vec3)> = opponents.iter().enumerate().filter(|(_, o)| o.local.is_none()).map(|(j, o)| (j + 1, pos_of(&o.car))).collect();
        let mut fx = Vec::new();
        for i in 0..opponents.len() {
            if !std::mem::take(&mut opponents[i].racer_stepped) {
                continue;
            }
            let slot = i + 1;
            let (Some(&held), Some(h)) = (held_types.get(slot), holders.get(slot)) else { continue };
            let o = &opponents[i];
            let pose = o.car.pose(world);
            let me = powerups::AiView {
                pos: pose.w_axis.truncate(),
                z_row: pose.z_axis.truncate(),
                vel: world.physics.bodies[o.car.chassis].linvel(),
                road: o.road.0,
                brake: o.driver.brake,
            };
            let mut action = 0;
            if 5.0 < clock {
                let near = players.iter().map(|p| (p.1, p.2)).chain(racers.iter().copied().filter(|r| r.0 != slot));
                for (other, at) in near {
                    let close = (me.pos.x - at.x).powi(2) + (me.pos.z - at.z).powi(2) < 2500.0;
                    if !close || holders.get(other).is_some_and(|t| t.active_kind() == powerups::STEALTH) || action != 0 {
                        continue;
                    }
                    action = powerups::ai_roll(held, h, opponents[i].powerup_timer, &me, at, &tunes, &mut rand);
                }
            }
            let mut timer = opponents[i].powerup_timer;
            if action == 0 && powerups::ai_stuck(held, h, &mut timer, dt, &tunes, &mut rand) {
                action = -1;
            }
            if action != 0 {
                timer = 0.0;
                let car = &opponents[i].car;
                let free = car.free();
                let backward = 0 < action;
                if powerups::fire(slot, &mut held_types[slot], &mut holders[slot], backward, free, &tunes, &mut fx) {
                    log::info!("powerup: opponent {i} fires type {held}{} (t {clock:.1})", if backward { " backwards" } else { "" });
                }
            }
            opponents[i].powerup_timer = timer;
        }
        pending.extend(fx);
    }

    /// The holders' requests: the sounds on the racers' powerup voices and the types' effects (vt+0x14 / vt+0x18).
    fn powerup_fx(&mut self, fx: Vec<powerups::Fx>) {
        use powerups::Fx;
        for f in fx {
            match f {
                Fx::Sound { car, voice, name } => {
                    let at = self.world.as_ref().and_then(|w| self.racer_car_ref(car).map(|c| c.pose(w).w_axis.truncate()));
                    if let Some(at) = at {
                        self.powerup_car_sounds.push((car, voice, name, at));
                    }
                }
                Fx::Start { car, kind } => {
                    log::info!("powerup: type {kind} starts on racer {car}");
                    self.powerup_effect(car, kind, true);
                }
                Fx::End { car, kind } => {
                    log::info!("powerup: type {kind} ends on racer {car}");
                    self.powerup_effect(car, kind, false);
                }
                Fx::Deflect { car, from, kind } => log::info!("powerup: racer {car}'s Shield meets racer {from}'s type {kind} (FUN_002F3B38 not ported)"),
            }
        }
    }

    fn racer_car_ref(&self, i: usize) -> Option<&vehicle::Car> {
        if i == 0 { self.car.as_ref() } else { self.opponents.get(i - 1).map(|o| &o.car) }
    }

    /// A type's vt+0x14 (`on`) / vt+0x18 on racer `i`'s car: Ice (FUN_002F2E58: override flags +0x16C = 0x80, the
    /// wheels' grip / 10), Reverse Steering (0x40, the steer negated), Stop (2, full brake), Go (FUN_002F5C90: 9 and
    /// the unlimited nitro fired), each cleared to 0 at the end; Shield (FUN_002F5A68: the damage object's mode 2, no
    /// damage) and Quad Damage (mode 0x10, the impacts × 16); Stealth (FUN_002F3860: the car a ghost, groups 0x800,
    /// the old ones restored by FUN_002F38C0); Disruptor on an AI racer; Bouncy; Decoy does nothing. Swap Position,
    /// Pulse and the Disruptor's player overlay are not ported (G-10).
    fn powerup_effect(&mut self, i: usize, kind: u32, on: bool) {
        let Some(world) = self.world.as_mut() else { return };
        let car = if i == 0 { self.car.as_mut() } else { self.opponents.get_mut(i - 1).map(|o| &mut o.car) };
        let Some(car) = car else { return };
        match kind {
            1 => car.input_override = if on { 0x80 } else { 0 },
            2 => car.input_override = if on { 0x40 } else { 0 },
            10 => car.input_override = if on { 2 } else { 0 },
            9 => {
                if on {
                    car.force_nitro(world);
                } else {
                    car.input_override = 0;
                }
            }
            6 | 7 => {
                if let Some(h) = car.health.as_mut() {
                    h.set_mode(if kind == 6 { 2 } else { 0x10 }, on);
                }
            }
            4 => {
                let chassis = car.chassis;
                if on {
                    let old = world.physics.bodies.get(chassis).and_then(|b| b.colliders().first().copied()).and_then(|c| world.physics.colliders.get(c)).map(|c| c.collision_groups());
                    if let Some(slot) = self.stealth_groups.get_mut(i) {
                        *slot = old;
                    }
                    props::set_groups(world, chassis, vehicle::ghost_groups());
                    car.ghost = true;
                    car.cloaked = true;
                } else {
                    if let Some(g) = self.stealth_groups.get_mut(i).and_then(Option::take) {
                        props::set_groups(world, chassis, g);
                    }
                    car.ghost = false;
                    car.cloaked = false;
                }
            }
            // Disruptor (FUN_002F3950 / 3988): for a player (+0x5E clear) the player object's +0x80, the screen
            // overlay FUN_001C70A8 (not ported); the AI's speed reads the holder (FUN_003FA988).
            5 => {
                if let Some(o) = i.checked_sub(1).and_then(|k| self.opponents.get_mut(k)) {
                    o.disrupted = on;
                }
            }
            // Bouncy (FUN_002F5BD0 / 5C18): both wheel tunes' SuspensionDampCoef (owner +0x50 → +0x54 / +0x58 →
            // +0x5C) = 0.01, the old ones kept in holder +0x18 / +0x1C and put back; the dampers take it when the
            // springs are next rebuilt (FUN_00267D60).
            8 => {
                if let Some(sim) = car.sim.as_mut() {
                    if on {
                        let old = (sim.tune.wheel_front.suspension_damp_coef, sim.tune.wheel_back.suspension_damp_coef);
                        if let Some(slot) = self.bouncy_saved.get_mut(i) {
                            *slot = Some(old);
                        }
                        sim.set_damp_coefs(0.01, 0.01);
                    } else if let Some((f, r)) = self.bouncy_saved.get_mut(i).and_then(Option::take) {
                        sim.set_damp_coefs(f, r);
                    }
                }
            }
            // Swap Position (FUN_002F34C0, at the end): the rigid body's orientation and position (+0x60..+0x8C),
            // velocity (+0x40, FUN_0057C108) and spin (+0x4C, FUN_0057C1D8) trade with the vehicle list's entry 1
            // (DAT_0070E584 +4 → +0x14: player slot 1 with two or more local players, else the first competitor AI
            // racer); its FUN_001C6A08 calls are empty.
            3 if !on => {
                let chassis = car.chassis;
                let other = if self.opponents.iter().any(|o| o.local.is_some()) {
                    self.opponents.iter().position(|o| o.local == Some(1))
                } else {
                    self.opponents.iter().position(|o| o.local.is_none() && o.competitor)
                };
                let Some(other) = other.and_then(|k| self.opponents.get(k)).map(|o| o.car.chassis) else { return };
                if chassis == other {
                    return;
                }
                let state = |b: &rapier3d::prelude::RigidBody| (*b.position(), b.linvel(), b.angvel());
                let (Some(a), Some(b)) = (world.physics.bodies.get(chassis).map(state), world.physics.bodies.get(other).map(state)) else { return };
                for (h, (pos, lin, ang)) in [(chassis, b), (other, a)] {
                    if let Some(body) = world.physics.bodies.get_mut(h) {
                        body.set_position(pos, true);
                        body.set_linvel(lin, true);
                        body.set_angvel(ang, true);
                    }
                }
                log::info!("powerup: racer {i} swaps places with the vehicle list's entry 1");
            }
            3 | 12 => {}
            _ => log::info!("powerup: type {kind}'s effect is not ported (G-10)"),
        }
    }

    /// FUN_00553618 (the level load): per type the draw tune `tune/powerup/powerup_<name>.mcpowerup` (defaults when
    /// absent) and the icon `hud_pu_<icon>`, the textures `hud_pu_bkgrnd_glow` / `hud_pu_bubble` and the model
    /// `hud_powerup`.
    fn load_pickup_art(&mut self) {
        let Some(tune) = self.tune_dir.as_deref().map(std::path::PathBuf::from) else { return };
        let png = tune.parent().and_then(|a| a.parent()).map(|o| o.join("png").join("texture")).unwrap_or_default();
        // FUN_003CE178 → FUN_002F2BB8 per object: `SoundEffects.PlayerStart` into +0x1D (an empty "" plays nothing).
        let mgr = Tune::load(tune.join("powerup").join("weapons.mcpowerupmgr")).map_err(|e| log::warn!("powerups: {e:#}")).ok();
        self.powerup_tunes = powerups::PowerupTune::load_all(mgr.as_ref());
        self.pickup_start_sounds = self.powerup_tunes.iter().map(|t| t.sounds[powerups::PLAYER_START].clone()).collect();
        self.pickup_tunes = mc3_assets::race::POWERUP_NAMES
            .iter()
            .map(|n| Tune::load(tune.join("powerup").join(format!("powerup_{}.mcpowerup", n.to_lowercase()))).map(|t| pickups::DrawTune::from_tune(&t)).unwrap_or_default())
            .collect();
        let load = |name: &str| match image::open(png.join(format!("{}.png", name.to_lowercase()))) {
            Ok(img) => {
                let img = img.to_rgba8();
                Some((img.width(), img.height(), img.into_raw()))
            }
            Err(e) => {
                log::warn!("pickup texture {name}: {e}");
                None
            }
        };
        self.pickup_textures = ["hud_pu_bkgrnd_glow", "hud_pu_bubble"].into_iter().map(|n| load(n)).chain(pickups::ICONS.iter().map(|i| load(&format!("hud_pu_{i}")))).collect();
        match Scene::load(self.scene_dir.join("hud_powerup.glb")) {
            // FUN_00553D70's state for the model (GU-101): `Pass::Unfogged`.
            Ok(mut scene) => {
                for i in &mut scene.instances {
                    i.pass = mc3_assets::Pass::Unfogged;
                }
                self.pickup_model = Some((scene, None));
            }
            Err(e) => log::warn!("hud_powerup: {e:#}"),
        }
        self.layers_dirty = true;
    }

    /// The roadside debris (FUN_001CE108): `city/<city>/<city>_trash.ait`, `tune/effects/ground_particle_{trash,
    /// leaves}_<c>.ptx`, the node colours from the light rig over `resources/prop/<stem>_props.pck` and the variant's
    /// parFileIO, and the texture `<png>/city/<city>/texture/<c>_shared_particle.png`.
    fn load_debris(&mut self, city: &str, time: &str, weather: &str) {
        self.debris = None;
        self.debris_texture = None;
        self.layers_dirty = true;
        self.load_fog(city, time, weather);
        self.load_rain(city, time, weather);
        self.load_peds(city);
        self.load_occluders(city);
        self.load_city_vis(city, time, weather);
        self.city_prop_parts = None;
        let Some(assets) = self.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent().map(|p| p.to_path_buf())) else { return };
        let c = city.chars().next().unwrap_or('s');
        let stem = format!("{city}_{time}_{weather}");
        let library = self.prop_library(&stem);
        let lit = mc3_assets::overlay::read(assets.join("resources").join("prop").join(&library))
            .ok()
            .and_then(|b| mc3_assets::prop::library(&b).map_err(|e| log::warn!("{stem} props: {e:#}")).ok());
        self.light_grid = lit.as_ref().map(|lib| lightrig::LightGrid::new(lib.props.iter().flat_map(|p| p.lights.iter().copied()).collect()));
        let glow_par = Tune::load(assets.join("tune").join(format!("{stem}.parfileio")))
            .ok()
            .map(|par| propglow::Params { flare_size: par.f32("flare_size", 1.0), glow_size: par.f32("light_glow_size", 1.0) });
        let grid = mc3_assets::overlay::read(assets.join("resources").join("city").join(format!("{stem}.pck")))
            .ok()
            .and_then(|b| propglow::Grid::read(&b));
        self.prop_glows = lit.zip(glow_par).zip(grid).map(|((lib, par), grid)| (propglow::PropGlows::new(lib, grid), par));
        self.load_bangers(&assets, &stem);
        self.rig_params = Tune::load(assets.join("tune").join(format!("{stem}.parfileio"))).ok().map(|par| {
            (
                lightrig::RigParams {
                    ambient: par.vec3("mAmbientLight", Vec3::ZERO),
                    sun_color: par.vec3("mDirectionalLightColor", Vec3::ZERO),
                    sun_rot: par.f32("mDirectionalRot", 0.0),
                    sun_elevation: par.f32("mDirectionalElevation", 0.0),
                    tweak_constant: par.f32("mAmbientTweakConstant", 0.0),
                    tweak_radius: par.f32("mAmbientTweakRadius", 1.0),
                    global_light_mod: par.f32("m_globalLightMod", 1.0),
                },
                par.f32("mAmbientVehicleModifier", 1.0),
            )
        });
        self.car_rig_par = Tune::load(assets.join("tune").join(format!("{stem}.parfileio")))
            .ok()
            .map(|par| (par.f32("m_ambientScale", 1.0), par.f32("m_staticLightYOffset", 0.0), par.vec3("m_staticLightColor", Vec3::ZERO)));
        self.car_rig = lightrig::CarRig::default();
        let load = || -> Result<(debris::RoadsideDebris, (u32, u32, Vec<u8>))> {
            let rails = mc3_assets::reflector::Reflectors::load(assets.join("city").join(city).join(format!("{city}_trash.ait")))?;
            let ptx = |kind: &str| -> Result<particles::Ptx> {
                Ok(particles::Ptx::from_tune(&Tune::load(assets.join("tune").join("effects").join(format!("ground_particle_{kind}_{c}.ptx")))?))
            };
            let mut d = debris::RoadsideDebris::new(rails, ptx("trash")?, ptx("leaves")?);
            let par = Tune::load(assets.join("tune").join(format!("{stem}.parfileio")))?;
            let params = lightrig::RigParams {
                ambient: par.vec3("mAmbientLight", Vec3::ZERO),
                sun_color: par.vec3("mDirectionalLightColor", Vec3::ZERO),
                sun_rot: par.f32("mDirectionalRot", 0.0),
                sun_elevation: par.f32("mDirectionalElevation", 0.0),
                tweak_constant: par.f32("mAmbientTweakConstant", 0.0),
                tweak_radius: par.f32("mAmbientTweakRadius", 1.0),
                global_light_mod: par.f32("m_globalLightMod", 1.0),
            };
            let lights = mc3_assets::prop::library_lights(&mc3_assets::overlay::read(assets.join("resources").join("prop").join(&library))?)?;
            d.light_nodes(&lightrig::LightGrid::new(lights), &params);
            let png = assets.parent().context("no out folder")?.join("png").join("city").join(city).join("texture").join(format!("{c}_shared_particle.png"));
            let img = image::open(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
            Ok((d, (img.width(), img.height(), img.into_raw())))
        };
        match load() {
            Ok((d, tex)) => {
                log::info!("{city}: {} debris rails", d.rails.rails.len());
                self.debris = Some(d);
                self.debris_texture = Some(tex);
            }
            Err(e) => log::warn!("{city}: no roadside debris: {e:#}"),
        }
    }

    /// The city's potentially-visible set (`resources/city/<variant>.pck` root +0x1C, R-06).
    fn load_city_vis(&mut self, city: &str, time: &str, weather: &str) {
        self.city_vis = None;
        let Some(assets) = self.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent().map(|p| p.to_path_buf())) else { return };
        let path = assets.join("resources").join("city").join(format!("{city}_{time}_{weather}.pck"));
        match std::fs::read(&path).map_err(anyhow::Error::from).and_then(|d| mc3_assets::pvs::CityPvs::parse(&d)) {
            Ok(p) => {
                log::info!("{city}: PVS {} instances, {} placements, {} cell lists", p.instances.len(), p.placements.len(), p.lists.iter().flatten().count());
                self.city_vis = Some(cityvis::CityVis::new(p));
            }
            Err(e) => log::warn!("{}: no PVS: {e:#}", path.display()),
        }
    }

    /// FUN_0025A550 for view `view` (< 2) with the view's camera, and the city model's draw mask for it; a view
    /// without a PVS slot (players 3 and 4, GU-124) or a city without a PVS draws every object.
    /// The library props' mesh passes draw only the props the view's collection keeps with a mesh fade above 0
    /// (FUN_0038C520 / FUN_0038CB68, `PropGlows::meshes`).
    fn update_city_vis(&mut self, renderer: &mut Renderer, view_index: usize, (proj, view, eye): (glam::Mat4, glam::Mat4, Vec3), occluders: &occlusion::OccluderView) {
        let Some(city) = self.city_model else { return };
        let split = !self.local_controls.is_empty();
        let mut mask = match &mut self.city_vis {
            Some(v) if view_index < cityvis::VIEWS => {
                // FUN_002575F0 at the session start (FUN_001A3AA8): the PVS reset, once the players are known.
                if !v.reset_done {
                    v.reset(split);
                }
                v.update(view_index, eye, &occlusion::frustum_planes(proj * view), occluders, cityvis::PS2_FRAME_MS);
                Some(v.mask(view_index, &self.city.instances))
            }
            _ => None,
        };
        if let Some((pg, _)) = &self.prop_glows {
            let parts = self.city_prop_parts.get_or_insert_with(|| cityvis::prop_parts(&self.city.instances, &pg.lib));
            let vp = proj * view;
            let v = propglow::View {
                eye,
                view,
                in_frustum: &|c, r| sphere_in_frustum(&vp, c, r),
                occluded: &|c, r| occluders.occluded(c, r),
                split: !self.local_controls.is_empty(),
                clock: self.clock,
                cut: 0.0,
                range: 0.0,
                tan_half: 0.0,
            };
            let drawn = pg.meshes(&v);
            let m = mask.get_or_insert_with(|| vec![true; self.city.instances.len()]);
            for (on, k) in m.iter_mut().zip(parts.iter()) {
                if let Some(k) = k {
                    *on &= drawn.get(*k).copied().unwrap_or(true);
                }
            }
        }
        renderer.set_view_mask(city, view_index, mask.as_deref());
    }

    /// The city occluders (`city/<city>/<city>.occlude`, F-37).
    fn load_occluders(&mut self, city: &str) {
        self.occluders = None;
        self.occluder_view = occlusion::OccluderView::default();
        let Some(assets) = self.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent().map(|p| p.to_path_buf())) else { return };
        match mc3_assets::occlude::Occluders::load(assets.join("city").join(city).join(format!("{city}.occlude"))) {
            Ok(o) => {
                log::info!("{city}: {} occluders", o.geoms.len());
                self.occluders = Some(o);
            }
            Err(e) => log::warn!("{city}: no occluders: {e:#}"),
        }
    }

    /// The particle fog (FUN_001D3708): `resources/city/<variant>_fog.pck` and `<png>/texture/fx_particlefog_particle.png`.
    /// The pedestrians (FUN_0045DE68: `$/resources/city/%s_peds`; the game loads it when DAT_00619B10 +0x10F is set,
    /// which 0x4B6B20 sets to 1, and the fog likewise loads unconditionally here): the walk mesh and spawner, the
    /// bodies and the walk / idle clips. Nothing is drawn when any piece is missing.
    fn load_peds(&mut self, city: &str) {
        self.peds = None;
        if let Some(a) = self.ped_assets.take() {
            self.stale_ped_models.extend(a.bodies.iter().flatten().flat_map(|b| b.models.iter().copied()));
        }
        let Some(assets) = self.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent().map(|p| p.to_path_buf())) else { return };
        let result = (|| -> anyhow::Result<(peds::Peds, PedAssets)> {
            let pack = mc3_assets::peds::PedPack::parse(&mc3_assets::overlay::read(assets.join("resources").join("city").join(format!("{city}_peds.pck")))?)?;
            let lib = assets.join("shaderlib");
            let mut bodies = Vec::new();
            for t in &pack.types {
                let body = t.name.get(3..).unwrap_or(&t.name).to_ascii_lowercase();
                let mut looks = Vec::new();
                // The LOD group's sets (16): look k draws set min(k, count − 1) (FUN_002A64D8).
                for look in 0.. {
                    let glb = self.scene_dir.join("peds").join(format!("{city}_{body}_look{look}.glb"));
                    if !glb.exists() {
                        break;
                    }
                    let mut scene = Scene::load(&glb)?;
                    let skin = mc3_assets::skin::Skin::load(&glb)?;
                    // `ped.shadert`'s first pass is an opaque overwrite (`cutscene::first_pass_opaque`).
                    if scene.materials.iter().all(|m| mc3_assets::overlay::read_to_string(lib.join(&m.name)).is_ok_and(|t| cutscene::first_pass_opaque(&t))) {
                        scene.instances.iter_mut().for_each(|i| i.pass = mc3_assets::Pass::Opaque);
                    }
                    looks.push(PedBodyAsset { scene, skin, models: Vec::new() });
                }
                anyhow::ensure!(!looks.is_empty(), "no looks exported for {city}_{body} (mc3de peds)");
                bodies.push(looks);
            }
            let mut clips: Vec<Vec<Option<PedClip>>> = vec![Vec::new(), Vec::new()];
            for (g, group) in ["mped01", "fped01"].iter().enumerate() {
                let cal = mc3_assets::overlay::read_to_string(assets.join("tune").join("ped").join(city).join(format!("{group}.cal")))?;
                let rows: Vec<Vec<&str>> = cal.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|w| w.len() >= 5).collect();
                // Every row, at its slot index (FUN_00462C30, `peds::SLOT_INDEX`): the walk, the idle and the reactions'.
                clips[g] = (0..peds::SLOT_INDEX.len()).map(|_| None).collect();
                for (row, w) in rows.iter().enumerate() {
                    let file = assets.join("ped").join("anim").join(format!("{}.anim", w[1].to_ascii_lowercase()));
                    let clip = mc3_assets::overlay::read(&file).ok().and_then(|b| mc3_assets::anim1::parse(&b).ok());
                    if let Some(c) = peds::SLOT_INDEX.get(row).and_then(|&i| clips[g].get_mut(i)) {
                        *c = clip.map(|anim| PedClip { frames: anim.frames, transformed: w[2] != "no", looping: w[3] != "no", lateral: w[4] == "yes" });
                    }
                }
                anyhow::ensure!(clips[g].get(peds::WALK).is_some_and(|c| c.is_some()) && clips[g].get(peds::IDLE).is_some_and(|c| c.is_some()), "{group}: no walk / idle clip");
            }
            Ok((peds::Peds::new(pack, 1 + self.local_chase.len()), PedAssets { bodies, clips }))
        })();
        match result {
            Ok((p, a)) => {
                log::info!("pedestrians: {} polygons, {} types, limit {}", p.pack.polygons.len(), p.pack.types.len(), p.limit);
                self.peds = Some(p);
                self.ped_assets = Some(a);
            }
            Err(e) => log::info!("pedestrians not loaded ({e:#})"),
        }
    }

    /// The view's rain object (FUN_00564960, built by FUN_00511258 for every view, but only in the `rainy` weather:
    /// the session's +8 = 2 test at 0x511320 skips it and the snow object otherwise), the tune
    /// `tune/effects/<city>_<time>_<weather>.mcrain` and the texture `fx_splash`.
    fn load_rain(&mut self, city: &str, time: &str, weather: &str) {
        self.rain = None;
        self.rain_texture = None;
        self.snow = None;
        self.snow_texture = None;
        if weather != "rainy" {
            return;
        }
        let Some(assets) = self.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent().map(|p| p.to_path_buf())) else { return };
        // FUN_00511258: the snow object when FUN_00569AB8 finds `tune/weather/snow/<city>_<time>.snow` (all 12 do);
        // byte +0 (the sprite path) is cleared for every city but Detroit (session city 2).
        let detroit = city == "detroit";
        if let Ok(text) = mc3_assets::overlay::read_to_string(assets.join("tune").join("weather").join("snow").join(format!("{city}_{time}.snow"))) {
            let tune = snow::SnowTune::parse(&text);
            let png = assets.parent().map(|o| o.join("png").join("texture").join(format!("{}.png", tune.texture)));
            match png.as_ref().map(|p| image::open(mc3_assets::overlay::resolve(p))) {
                Some(Ok(img)) => {
                    let img = img.to_rgba8();
                    self.snow_texture = Some((img.width(), img.height(), img.into_raw()));
                    self.snow = Some(snow::Snow::new(tune, detroit, &mut sound::GameRand::shared()));
                }
                _ => log::warn!("{city}: no {} texture; no snow", tune.texture),
            }
        }
        let tune = mc3_assets::tune::Tune::load(assets.join("tune").join("effects").join(format!("{city}_{time}_{weather}.mcrain")))
            .map(|t| rain::RainTune::from_tune(&t, true))
            .unwrap_or_else(|_| rain::RainTune::defaults(true));
        let png = assets.parent().map(|o| o.join("png").join("texture").join("fx_splash.png"));
        match png.as_ref().map(|p| image::open(mc3_assets::overlay::resolve(p))) {
            Some(Ok(img)) => {
                let img = img.to_rgba8();
                self.rain_texture = Some((img.width(), img.height(), img.into_raw()));
                let mut r = rain::Rain::new(tune);
                r.splashes_on = !detroit;
                self.rain = Some(r);
            }
            _ => log::warn!("{city}: no fx_splash texture; no rain"),
        }
    }

    fn load_fog(&mut self, city: &str, time: &str, weather: &str) {
        self.fog = None;
        self.fog_texture = None;
        let Some(assets) = self.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent().map(|p| p.to_path_buf())) else { return };
        let load = || -> Result<(mc3_assets::fogpack::FogPack, (u32, u32, Vec<u8>))> {
            let pack = mc3_assets::fogpack::FogPack::parse(&mc3_assets::overlay::read(assets.join("resources").join("city").join(format!("{city}_{time}_{weather}_fog.pck")))?)?;
            let png = assets.parent().context("no out folder")?.join("png").join("texture").join("fx_particlefog_particle.png");
            let img = image::open(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
            Ok((pack, (img.width(), img.height(), img.into_raw())))
        };
        match load() {
            Ok((pack, tex)) => {
                log::info!("{city}: {} particle-fog volumes", pack.volumes.len());
                self.fog = Some(pack);
                self.fog_texture = Some(tex);
            }
            Err(e) => log::warn!("{city}: no particle fog: {e:#}"),
        }
    }

    fn upload_trains(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue) {
        if let Some(t) = &mut self.trains {
            for m in &mut t.models {
                let id = renderer.add_model(device, queue, &m.scene);
                // The trains' renderer: slot 6 (FUN_0022FF80), mask 0x20.
                renderer.set_pass_0x20(id, Some(6));
                m.id = Some(id);
            }
        }
    }

    fn upload_traffic(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue) {
        if let Some(t) = &mut self.traffic {
            for m in &mut t.models {
                let id = renderer.add_model(device, queue, &m.scene);
                // The traffic renderer: slot 5 (pack root +0x120), cars drawn in pass 0x20.
                renderer.set_pass_0x20(id, Some(5));
                m.id = Some(id);
                log::debug!("traffic model {} uploaded: {} instances", m.name, m.scene.instances.len());
            }
        }
    }

    /// The variant's traffic from the extracted assets (`<tune>/..`) and the `va_*` models in the scene folder.
    fn load_traffic(&self, city: &str, time: &str) -> Option<traffic::CityTraffic> {
        let assets = std::path::Path::new(self.tune_dir.as_deref()?).parent()?;
        match traffic::CityTraffic::load(assets, &self.scene_dir, city, time) {
            Ok(Some(mut t)) => {
                if let Err(e) = t.add_scripted(assets, &self.scene_dir, &self.race_ambients) {
                    log::warn!("{city}: race controlled ambients: {e:#}");
                }
                Some(t)
            }
            Ok(None) => None,
            Err(e) => {
                log::warn!("{city}: no traffic: {e:#}");
                None
            }
        }
    }

    /// The city's trains from the extracted assets (`<tune>/..`) and the train models in the scene folder.
    fn load_trains(&self, city: &str) -> Option<trains::CityTrains> {
        let assets = std::path::Path::new(self.tune_dir.as_deref()?).parent()?;
        match trains::CityTrains::load(assets, &self.scene_dir, city) {
            Ok(t) => t,
            Err(e) => {
                log::warn!("{city}: no trains: {e:#}");
                None
            }
        }
    }

    /// Switches to another city variant (W-01): loads `<city>_<time>_<weather>.glb` from the scene folder and its
    /// environment; when driving and the city changes, also its collision, respawning the car on the new city.
    fn switch(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue, city: &str, time: &str, weather: &str) -> Result<()> {
        let t = Instant::now();
        match Self::variant_scene(&self.scene_dir, self.tune_dir.as_deref(), city, time, weather)? {
            Some(scene) => self.switch_to(renderer, device, queue, city, time, weather, scene, t),
            None => Ok(()),
        }
    }

    /// The variant's city scene as `switch` uses it (none when not exported); runs on any thread (the hotkeys' load,
    /// `App::start_switch`).
    fn variant_scene(scene_dir: &std::path::Path, tune_dir: Option<&str>, city: &str, time: &str, weather: &str) -> Result<Option<Scene>> {
        let stem = format!("{city}_{time}_{weather}");
        let path = scene_dir.join(format!("{stem}.glb"));
        if !path.exists() {
            log::warn!("{} not exported (run mc3de world)", path.display());
            return Ok(None);
        }
        let mut scene = Scene::load(&path)?;
        scene.scale_pass_colors(mc3_assets::Pass::Additive, additive_slot_color(tune_dir, &stem));
        Ok(Some(scene))
    }

    /// `switch` with the variant's scene loaded (`variant_scene`); `t` when its load started.
    #[allow(clippy::too_many_arguments)]
    fn switch_to(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue, city: &str, time: &str, weather: &str, scene: Scene, t: Instant) -> Result<()> {
        let stem = format!("{city}_{time}_{weather}");
        self.city = scene;
        self.city_prop_parts = None;
        self.city_key = None;
        if let Some(id) = self.city_model {
            renderer.replace_model(device, queue, id, &self.city);
        }
        self.env = Environment::load(self.tune_dir.as_deref(), &stem);
        let city_changed = self.variant.as_ref().is_none_or(|v| v.0 != city);
        self.variant = Some((city.to_owned(), time.to_owned(), weather.to_owned()));
        // Traffic follows the city and time of day (the density file is per city and time).
        for m in self.traffic.iter().flat_map(|t| &t.models) {
            if let Some(id) = m.id {
                renderer.set_visible(id, false);
            }
        }
        // The old traffic's bodies leave the world (a new world drops them anyway).
        if let (Some(b), Some(w)) = (&mut self.traffic_bodies, &mut self.world) {
            b.remove_all(w);
        }
        self.traffic_bodies = None;
        if let (Some(Some(p)), Some(w)) = (&mut self.traffic_parts, &mut self.world) {
            p.remove_all(w);
        }
        self.traffic_parts = None;
        self.traffic_sound.reset();
        self.traffic_hits.clear();
        self.chunks.reset();
        self.sparks = sparks::Sparks::default();
        self.spark_list.clear();
        if let Some(g) = &mut self.glass {
            g.particles.clear();
        }
        if let Some(g) = &mut self.body_bits {
            g.particles.clear();
        }
        if let Some(g) = &mut self.tyre_smoke {
            g.particles.clear();
        }
        self.traffic = self.load_traffic(city, time);
        if let (Some(d), Some(t)) = (self.road_density, &mut self.traffic) {
            t.road_density = d;
        }
        if let (Some(f), Some(t)) = (&self.frenzy, &mut self.traffic) {
            t.road_density = f.road_density();
        }
        self.traffic_lamps = self.traffic.iter().flat_map(|t| &t.models).map(|m| glow::TrafficLamps::new(&m.scene.exhaust)).collect();
        self.upload_traffic(renderer, device, queue);
        if city_changed && self.world.is_some() {
            // The bodies go with the old world.
            self.props = None;
            self.race_props = None;
            let mut world = World::new(&Scene::load(self.scene_dir.join(format!("{city}_collision.glb")))?)?;
            let mut car_scene = Scene::load(self.car_path.as_deref().context("no car")?)?;
            car_scene.resolve_material_states(mc3_assets::gs::RenderState::CARS);
            let spot = spawn_point(&world, &self.city, self.tune_dir.as_deref(), city, car_scene.spawn_shift, 0, None, (0, 1))?;
            let mut car = Car::new(&mut world, &car_scene, Vec3::new(spot.0, spot.1, spot.2), spot.3, spot.4, self.car_tune.clone())?;
            car.player_setup();
            car.hill_cam = Some(self.hill_cam);
            if let Some(old) = &self.car {
                car.keep_parts(old);
            }
            // The same rider on the rebuilt bike, reset.
            if let Some(mut r) = self.car.as_mut().and_then(|o| o.rider.take()) {
                r.reset();
                car.rider = Some(r);
            }
            car.zones = self.car_path.as_deref().and_then(|p| car_zones(self.tune_dir.as_deref(), p));
            if let Some(chase) = &mut self.chase {
                *chase = match chase.pov.clone() {
                    Some(pov) => ChaseCamera::pov(chase.tune.clone(), pov),
                    None => ChaseCamera::new(chase.tune.clone(), spot.3),
                };
                step_camera(chase, &car, &world);
            }
            self.world = Some(world);
            self.car = Some(car);
            self.accumulator = 0.0;
        } else if city_changed {
            self.fly = overview(&self.city);
        }
        if city_changed {
            for m in self.trains.iter().flat_map(|t| &t.models) {
                if let Some(id) = m.id {
                    renderer.set_visible(id, false);
                }
            }
            self.trains = self.load_trains(city);
            self.upload_trains(renderer, device, queue);
            if let Some((_, _, Some(id))) = &self.reflectors {
                renderer.set_visible(*id, false);
            }
            self.reflectors = self.load_reflectors(city).map(|(f, s)| (f, s, None));
            self.upload_reflectors(renderer, device, queue);
        }
        for (_, id) in &self.banger_models {
            if let Some(id) = id {
                renderer.set_visible(*id, false);
            }
        }
        self.load_debris(city, time, weather);
        self.upload_bangers(renderer, device, queue);
        self.load_props();
        self.load_race_props();
        log::info!("switched to {stem} ({:.1}s)", t.elapsed().as_secs_f32());
        Ok(())
    }

    /// CAM_UP (FUN_00517638): index i → i − 1, 0 wrapping to 4, clamped to 0..4, then the camera of slot 9 + index
    /// (0 = POV, 1..4 = chase1..4), blended over the new camera's BlendTime (FUN_0031F0D8). A camera whose tune
    /// file is missing is skipped.
    fn next_camera(&mut self) {
        // FUN_00517638: no switch while the cinematic or the wipeout camera is the view or in a transition.
        if self.cinematic_current() != 0 || self.wipeout_current() != 0 {
            return;
        }
        let (Some(world), Some(car), Some(chase)) = (&self.world, &self.car, &mut self.chase) else { return };
        let step = |i: usize| if i == 0 { 4 } else { (i - 1).min(4) };
        let mut index = self.cam_index;
        let next = loop {
            index = step(index);
            if index == self.cam_index {
                return;
            }
            let cam = if index == 0 {
                self.pov_tune.clone().map(|(t, p)| ChaseCamera::pov(t, p))
            } else {
                self.chase_tunes.get(index - 1).cloned().flatten().map(|t| ChaseCamera::new(t, car.heading(world)))
            };
            if let Some(cam) = cam {
                break cam;
            }
        };
        self.cam_index = index;
        let mut next = next;
        next.aspect = chase.aspect;
        let time = next.tune.blend_time;
        step_camera(&mut next, car, world);
        let old = std::mem::replace(chase, next);
        // FUN_0031F0D8: no time → cut; otherwise blend from the old camera over the new one's BlendTime.
        self.cam_blend = (0.0 < time).then_some((old, time, time));
        self.prev_cam = None;
        log::info!("camera: {}", if index == 0 { "POV".to_owned() } else { format!("chase{index}") });
    }

    /// CAM_UP for local player `slot` (1..3): the same order, skipping and transition (FUN_0031F0D8: a cut with no
    /// BlendTime, else a blend from the old camera) as [`Game::next_camera`], over the same car's tunes.
    fn next_local_camera(&mut self, slot: usize) {
        if self.local_wipeout_current(slot) != 0 {
            return;
        }
        let Some(world) = &self.world else { return };
        let Some(o) = self.opponents.iter().find(|o| o.local == Some(slot)) else { return };
        let (Some(chase), Some(current)) = (self.local_chase.get_mut(slot - 1), self.local_cam_index.get_mut(slot - 1)) else { return };
        let step = |i: usize| if i == 0 { 4 } else { (i - 1).min(4) };
        let mut index = *current;
        let mut next = loop {
            index = step(index);
            if index == *current {
                return;
            }
            let cam = if index == 0 {
                self.pov_tune.clone().map(|(t, p)| ChaseCamera::pov(t, p))
            } else {
                self.chase_tunes.get(index - 1).cloned().flatten().map(|t| ChaseCamera::new(t, o.car.heading(world)))
            };
            if let Some(cam) = cam {
                break cam;
            }
        };
        *current = index;
        next.aspect = chase.aspect;
        let time = next.tune.blend_time;
        step_camera(&mut next, &o.car, world);
        let old = std::mem::replace(chase, next);
        if let Some(b) = self.local_blend.get_mut(slot - 1) {
            *b = (0.0 < time).then_some((old, time, time));
        }
    }

    /// LOOKBACK for local player `slot` (1..3): [`Game::look_back`] on its camera — the POV looks back, a chase
    /// camera cuts to the reverse camera (with the airborne random yaw; options +0x288 is 1 for every player) and
    /// back. The look-back time warper is the player's alone (one local player), so it is not involved.
    fn local_look_back(&mut self, slot: usize, held: bool) {
        if self.local_wipeout_current(slot) != 0 {
            return;
        }
        let Some(world) = &self.world else { return };
        let Some(o) = self.opponents.iter().find(|o| o.local == Some(slot)) else { return };
        let (Some(chase), Some(state)) = (self.local_chase.get_mut(slot - 1), self.local_looking.get_mut(slot - 1)) else { return };
        state.0 = held;
        if chase.pov.is_some() {
            chase.look_back = held;
            chase.activate();
            return;
        }
        if held {
            let Some(tune) = self.reverse_tune.clone() else { return };
            let mut rev = ChaseCamera::new(tune, 0.0);
            rev.aspect = chase.aspect;
            if 0.0 < o.car.camera_input(world).airtime {
                let a = self.debris_rand.next() as f32 * 3.0517578e-05;
                let b = self.debris_rand.next() as f32 * 3.0517578e-05;
                let yaw = a * 0.7853981 + 0.3926991;
                rev.manual_yaw = if b + b - 1.0 < 0.0 { -yaw } else { yaw };
            }
            step_camera(&mut rev, &o.car, world);
            state.1 = Some(std::mem::replace(chase, rev));
        } else if let Some(mut saved) = state.1.take() {
            saved.aspect = chase.aspect;
            saved.activate();
            step_camera(&mut saved, &o.car, world);
            *chase = saved;
        }
        if let Some(b) = self.local_blend.get_mut(slot - 1) {
            *b = None;
        }
    }

    /// LOOKBACK held / released (FUN_00515900, for player cameras 0..4): the POV looks back (+0x144 = −1, ReverseOffset)
    /// or the view cuts (FUN_0031F088, no blend) to the reverse camera; on release the POV looks forward again or the
    /// view cuts back to the camera of slot 9 + index. A cut activates the new camera (a one-step snap).
    /// While airborne (car vt+0x38 > 0) with player +0x50 == 1, the reverse camera gets a random yaw of
    /// ±(22.5° + 45°·r) from two `rand()` draws. Player +0x50 = (options +0x288[player] − 1) < 2 (0x515094), and
    /// the options reset FUN_004BC790 sets +0x288 = 1, so it is on.
    fn look_back(&mut self, held: bool) {
        // FUN_00515900 returns at once while the cinematic camera shows a view ≥ 8 (Hydraulics, AirRide, the race end).
        if self.cinematic.as_ref().is_some_and(|c| 8 <= c.view) {
            return;
        }
        // It also returns while the wipeout camera (+0x40) is the view or in a transition (FUN_0031F308 ≠ 0).
        if self.wipeout_current() != 0 {
            return;
        }
        // Released, the view cuts back to slot 9 + index, not to the cinematic camera it may have replaced.
        let chosen = if held && self.chase.as_ref().is_some_and(|c| c.cinematic) { self.chosen_camera() } else { None };
        self.looking_back = held;
        let Some(chase) = &mut self.chase else { return };
        if chase.pov.is_some() {
            chase.look_back = held;
            chase.activate();
            return;
        }
        if held {
            let Some(tune) = self.reverse_tune.clone() else { return };
            let mut rev = ChaseCamera::new(tune, 0.0);
            rev.aspect = chase.aspect;
            let airborne = match (&self.world, &self.car) {
                (Some(world), Some(car)) => 0.0 < car.camera_input(world).airtime,
                _ => false,
            };
            if airborne && self.cinematic_cam {
                let a = self.debris_rand.next() as f32 * 3.0517578e-05;
                let b = self.debris_rand.next() as f32 * 3.0517578e-05;
                let yaw = a * 0.7853981 + 0.3926991;
                rev.manual_yaw = if b + b - 1.0 < 0.0 { -yaw } else { yaw };
            }
            if let (Some(world), Some(car)) = (&self.world, &self.car) {
                step_camera(&mut rev, car, world);
            }
            let prev = std::mem::replace(chase, rev);
            self.saved_chase = Some(chosen.unwrap_or(prev));
        } else if let Some(mut saved) = self.saved_chase.take() {
            // Released: FUN_0051C208(player +0x284) (one local player, no network session).
            if let Some((w, t)) = &mut self.lookback_warp {
                w.stop(t);
            }
            saved.aspect = chase.aspect;
            saved.activate();
            if let (Some(world), Some(car)) = (&self.world, &self.car) {
                step_camera(&mut saved, car, world);
            }
            *chase = saved;
        }
        self.cam_blend = None;
        self.prev_cam = None;
    }

    /// The camera of slot 9 + index (FUN_00517490's target: the POV or chase1..4), built from the car's tunes and
    /// stepped once.
    fn chosen_camera(&self) -> Option<ChaseCamera> {
        let (world, car) = (self.world.as_ref()?, self.car.as_ref()?);
        let mut cam = if self.cam_index == 0 {
            self.pov_tune.clone().map(|(t, p)| ChaseCamera::pov(t, p))
        } else {
            self.chase_tunes.get(self.cam_index - 1).cloned().flatten().map(|t| ChaseCamera::new(t, car.heading(world)))
        }?;
        if let Some(c) = &self.chase {
            cam.aspect = c.aspect;
        }
        step_camera(&mut cam, car, world);
        Some(cam)
    }

    /// FUN_0031F308(manager, player +0x4C): 1 when the cinematic camera is the view, −1 inside a transition from or
    /// to it, else 0.
    fn cinematic_current(&self) -> i32 {
        match (&self.chase, &self.cam_blend) {
            (Some(c), None) if c.cinematic => 1,
            (Some(c), Some((old, _, _))) if c.cinematic || old.cinematic => -1,
            _ => 0,
        }
    }

    fn cinematic_view(&self) -> i32 {
        self.cinematic.as_ref().map_or(-1, |c| c.view)
    }

    /// FUN_005157A8(player, 1, k): unless the cinematic camera is the view or in a transition (views 11 / 12 go
    /// ahead), FUN_005213A8 sets view k up (with the current camera's +0xD8 as the scale); then views 11 / 12 cut to
    /// the camera (FUN_0031F088), the others zero its yaw (+0x1DC → +0x10..+0x1C) and blend to it over its BlendTime
    /// (+0x80, mode 3). Either way the camera is activated (FUN_00521330: every enable byte set) and snaps (+0xD4).
    fn cinematic_start(&mut self, k: i32) {
        if self.cinematic_current() != 0 && k != cinematic::RESULTS && k != cinematic::OVER {
            return;
        }
        let scale = self.chase.as_ref().map_or(0.0, |c| c.far);
        let (Some(world), Some(car), Some(cine)) = (&self.world, &self.car, &mut self.cinematic) else { return };
        let setup = match &car.sim {
            Some(sim) => cinematic::SetupInput {
                yaw_rate: world.physics.bodies[car.chassis].angvel().y,
                steer: sim.inputs.steer,
                free_wheel_z: sim.free.as_ref().and_then(|a| a.wheels.first()).and_then(|&i| sim.wheels.get(i)).map(|w| w.mount.z),
            },
            None => cinematic::SetupInput::default(),
        };
        if !cine.set_view(scale, k, &setup) {
            return;
        }
        let cut = k == cinematic::RESULTS || k == cinematic::OVER;
        if !cut {
            cine.yaw = 0.0;
        }
        cine.activate();
        let mut cam = ChaseCamera::new(cine.tune.clone(), 0.0);
        cam.cinematic = true;
        cam.manual_yaw = cine.yaw;
        if let Some(c) = &self.chase {
            cam.aspect = c.aspect;
        }
        step_camera(&mut cam, car, world);
        let time = cam.tune.blend_time;
        let old = self.chase.replace(cam);
        self.cam_blend = if cut || time <= 0.0 { None } else { old.map(|o| (o, time, time)) };
        self.prev_cam = None;
        log::info!("camera: cinematic {}", cinematic::VIEW_NAMES[k as usize]);
    }

    /// FUN_005157A8(player, 0, −1): with the cinematic camera the view (the manager's current camera), blend back to
    /// slot 9 + index over its BlendTime (+0x80, mode 3) and end its view (FUN_005213A8(1.0, +0x4C, −1)).
    fn cinematic_end(&mut self) {
        if self.cinematic_current() != 1 {
            return;
        }
        let Some(next) = self.chosen_camera() else { return };
        let old = self.chase.replace(next);
        let time = old.as_ref().map_or(0.0, |o| o.tune.blend_time);
        self.cam_blend = if 0.0 < time { old.map(|o| (o, time, time)) } else { None };
        self.prev_cam = None;
        if let Some(c) = &mut self.cinematic {
            c.view = -1;
        }
        log::info!("camera: cinematic view ended");
    }

    /// FUN_00517490(−1, player, 4): a cut (mode 4) to the camera of slot 9 + index, activated (a snap).
    fn cut_to_chosen(&mut self) {
        if let Some(next) = self.chosen_camera() {
            self.chase = Some(next);
        }
        self.cam_blend = None;
        self.prev_cam = None;
    }

    /// What FUN_00517808 reads from the player's controller and car (`cinematic::TriggerInput`).
    fn cinematic_input(&self, controls: &Controls) -> Option<cinematic::TriggerInput> {
        let (world, car) = (self.world.as_ref()?, self.car.as_ref()?);
        let sim = car.sim.as_ref()?;
        let pose = car.pose(world);
        let pos = pose.w_axis.truncate();
        // The car matrix (car +4 → +0x18): its position +0x34 and the centre half its y row above it.
        let centre = pos + pose.y_axis.truncate() * 0.5;
        let v = world.physics.bodies[car.chassis].linvel();
        let air_clear = 0.1 < sim.airtime
            && !world.sphere_hit(pos, 2.0, car.chassis)
            && !world.segment_hit(centre, centre + (v - Vec3::new(0.0, 2.5, 0.0)) * 2.0, car.chassis);
        let air_end_hit = self.cinematic_view() == cinematic::AIR && world.segment_hit(centre, centre + v - Vec3::Y, car.chassis);
        let arcade = car.arcade.as_ref();
        Some(cinematic::TriggerInput {
            bike: false,
            speed: sim.speed,
            tuck: false,
            brake: sim.inputs.brake,
            handbrake: sim.inputs.handbrake,
            stick_y: 0.0,
            stick_x: 0.0,
            // V +0x10 is never written by the ported arcade code (GU-120).
            v10: 0,
            lean: arcade.map_or(0, |a| a.lean_state),
            // W0 (car +0xD8) is wheel 0, W1 (+0xDC) wheel 2 (carsim/arcade.rs).
            w0_down: sim.wheels.first().is_some_and(|w| w.on_ground),
            w1_down: sim.wheels.get(2).is_some_and(|w| w.on_ground),
            burnout: arcade.map_or(0.0, |a| a.burnout),
            hydraulics: car.hydraulics.as_ref().map(|h| h.on),
            air_ride: car.air_ride.as_ref().map(|a| (a.usable, a.on)),
            pan_press: controls.cam_pan,
            cam_up_press: controls.cam_up,
            cam_up_held: controls.cam_up_held,
            airtime: sim.airtime,
            air_clear,
            air_end_hit,
            reverse_gear: sim.trans.gear == 0,
            car_handbrake: sim.inputs.handbrake,
        })
    }

    /// The cinematic camera's yaw relative to the car (FUN_00517808 before Results: Euler "zxy" index 1 of its matrix
    /// +0x10 times the inverse of the target matrix +0x70). The camera's last matrix when it is not the view (GU-120).
    fn cinematic_relative_yaw(&self) -> f32 {
        let (Some(world), Some(car)) = (&self.world, &self.car) else { return 0.0 };
        let live = match (&self.chase, &self.cam_blend) {
            (Some(c), _) if c.cinematic => Some(c.frame().z),
            (_, Some((old, _, _))) if old.cinematic => Some(old.frame().z),
            _ => None,
        };
        let z = live.or(self.cinematic.as_ref().and_then(|c| c.last_z)).or(self.chase.as_ref().map(|c| c.frame().z)).unwrap_or(Vec3::Z);
        let m = car.pose(world);
        let (x, zc) = (m.x_axis.truncate().normalize_or_zero(), m.z_axis.truncate().normalize_or_zero());
        z.dot(x).atan2(z.dot(zc))
    }

    /// FUN_00517808, once a frame at the end of the look-back handler FUN_00515C80: the race-end views by the race
    /// state (DAT_00619DB8 +4) and, while racing, the cinematic triggers and the current view's end (`cinematic.rs`).
    fn cinematic_update(&mut self, controls: &Controls, dt: f32) {
        if self.cinematic.is_none() || self.car.is_none() {
            return;
        }
        let (state, finished) = self.race.as_ref().map_or((-1, false), |(p, c)| (c.state as i32, p.racer.finished.is_some()));
        // States 5 / 6 with the player's racer finished (race +0x98 + slot · 0xA4, its +0): both time warpers stopped
        // (FUN_0051C208 on +0x284 / +0x2C8), the view ended, LOOKBACK released and the POV replaced by chase2 (a cut).
        if matches!(state, 5 | 6) && self.cinematic_view() < cinematic::FINISH && finished {
            for (w, t) in self.lookback_warp.iter_mut().chain(self.explosion_warp.iter_mut()) {
                w.stop(t);
            }
            self.cinematic_end();
            if self.looking_back {
                self.look_back(false);
            }
            if self.cam_index == 0 {
                self.cam_index = 2;
                self.cut_to_chosen();
            }
        }
        // (States ≥ 9 cut to player +0x20 when set; the port has none, GU-120.) With the wipeout camera (+0x40) or
        // the reverse camera (+0x38) the view or in a transition, nothing more (+0x3C is not ported).
        if (self.looking_back && self.saved_chase.is_some()) || self.wipeout_current() != 0 {
            return;
        }
        let Some(input) = self.cinematic_input(controls) else { return };
        let view = self.cinematic_view();
        if matches!(state, 5 | 6) && view < cinematic::RESULTS {
            if view != cinematic::FINISH && finished {
                if self.cam_index == 0 {
                    self.cam_index = 2;
                    self.cut_to_chosen();
                }
                self.cinematic_start(cinematic::FINISH);
            }
        } else if matches!(state, 5..=7) && view <= cinematic::RESULTS {
            // View 11 runs the free look FUN_00516C18 (the pause camera +0x60, not ported).
            if view != cinematic::RESULTS {
                let yaw = self.cinematic_relative_yaw();
                self.cinematic_start(cinematic::RESULTS);
                if let Some(c) = &mut self.cinematic {
                    c.yaw = yaw + std::f32::consts::PI;
                }
            }
        } else if matches!(state, 5..=8 | 10 | 11) {
            // The orbit: yaw −= CamRotRate · step; then Over (the pause camera +0x64 is never on in the port).
            let rate = self.camfx.as_ref().map_or(0.3, |f| f.rot_rate);
            if let Some(c) = &mut self.cinematic {
                c.yaw -= rate * dt;
            }
            if view != cinematic::OVER {
                self.cinematic_start(cinematic::OVER);
            }
        } else if self.cinematic_current() == 0
            && self.cinematic_cam
            && self.cam_blend.is_none()
            && self.pre_race_view.is_none()
            && self.pre_race_blend.is_none()
            && self.cam_index != 0
        {
            // Racing: player +0x50 (the cinematic option), no transition (FUN_0031EE10; the pre-race camera's view
            // and blend count as the manager's), not the POV.
            if let Some(k) = cinematic::race_trigger(&input) {
                self.cinematic_start(k);
            }
        }
        let (end, disable) = cinematic::view_end(self.cinematic_view(), &input);
        if end {
            self.cinematic_end();
        }
        if let Some(c) = &mut self.cinematic {
            if disable {
                c.enabled[cinematic::AIR_RIDE as usize] = false;
            }
            // The tail: AirRide's enable byte set again unless the air suspension is on.
            if !input.air_ride.is_some_and(|(_, on)| on) {
                c.enabled[cinematic::AIR_RIDE as usize] = true;
            }
            // The camera's +0x1DC → +0x14 is the cinematic object's own yaw.
            let yaw = c.yaw;
            let mut live = None;
            for cam in self.chase.iter_mut().chain(self.cam_blend.iter_mut().map(|b| &mut b.0)) {
                if cam.cinematic {
                    cam.manual_yaw = yaw;
                    live = Some(cam.frame().z);
                }
            }
            if live.is_some() {
                c.last_z = live;
            }
        }
    }

    /// FUN_0031F308(manager, player +0x40): 1 when the wipeout camera is the view, −1 inside a transition from or to
    /// it, else 0.
    fn wipeout_current(&self) -> i32 {
        match (&self.chase, &self.cam_blend) {
            (Some(c), None) if c.wipeout => 1,
            (Some(c), Some((old, _, _))) if c.wipeout || old.wipeout => -1,
            _ => 0,
        }
    }

    /// FUN_0031F308 for local player `slot`'s wipeout camera.
    fn local_wipeout_current(&self, slot: usize) -> i32 {
        match (self.local_chase.get(slot - 1), self.local_blend.get(slot - 1)) {
            (Some(c), Some(None)) if c.wipeout => 1,
            (Some(c), Some(Some((old, _, _)))) if c.wipeout || old.wipeout => -1,
            _ => 0,
        }
    }

    /// A new wipeout camera (player +0x40) on `car`, activated and stepped once; `turned` with the car damaged out
    /// (ReverseOn −1).
    fn wipeout_camera(car: &Car, world: &World, aspect: f32, turned: bool) -> ChaseCamera {
        let mut cam = ChaseCamera::plain(wipeout::tune(), wipeout::START_RATES);
        cam.wipeout = true;
        cam.turned = turned;
        cam.aspect = aspect;
        step_camera(&mut cam, car, world);
        cam
    }

    /// The wipeout camera's part of the look-back handler FUN_00515C80 (`wipeout.rs`), once a frame before the
    /// look-back slow motion and the cinematic triggers: while the car is wrecked (car +0x15C bit 2) or wiped out
    /// (bit 8) the view switches to it (a cut from the POV or with the car damaged out, else a 0.5 s blend), and
    /// once the modes clear with it the view, a cut back to slot 9 + index and the look-back slow motion eased out.
    /// The wreck recovery's camera reset (`wreck_camera_reset`) cuts back first in the usual case.
    fn wipeout_update(&mut self) {
        let (Some(world), Some(car)) = (&self.world, &self.car) else { return };
        let state = wipeout::State {
            mode: car.wreck.is_some() || car.wipeout.is_some(),
            current: self.wipeout_current(),
            index: self.cam_index,
            // Owner +0x10 +0x46 is set by an explosion (FUN_002D49D8), which needs a blast object (the explosion
            // pool, F-17); the port spawns none, so it is clear.
            exploded: false,
        };
        match wipeout::action(&state) {
            wipeout::Action::None => {}
            wipeout::Action::Start { cut, exploded } => {
                // The target is the rider (owner +0x20 +0x40) for a two-wheeler with its rider on, not damaged out and
                // not in fluid; bikes do not load (F-19), so it is the car body.
                let aspect = self.chase.as_ref().map_or(4.0 / 3.0, |c| c.aspect);
                let cam = Self::wipeout_camera(car, world, aspect, exploded);
                let old = self.chase.replace(cam);
                self.cam_blend = if cut { None } else { old.map(|o| (o, wipeout::BLEND_TIME, wipeout::BLEND_TIME)) };
                self.prev_cam = None;
                // The reverse camera, if it was the view, is gone: LOOKBACK (FUN_00515900, run each frame with the
                // button's state) does nothing while this camera is up and cuts to the reverse camera again after it.
                self.looking_back = false;
                self.saved_chase = None;
                if exploded {
                    // FUN_0051C190(player +0x2C8) offline with one local player (the warper's enabled flag), and the
                    // shake FUN_005145E8(JoltDuration, JoltAmplitude) on the player's camFX.
                    if let Some((w, t)) = &mut self.explosion_warp
                        && w.enabled
                    {
                        w.start(t);
                    }
                    if let Some(fx) = &mut self.camfx {
                        fx.blocks[camfx::SHAKE].start_timed(wipeout::JOLT.0, wipeout::JOLT.1);
                    }
                }
                log::info!("camera: wipeout ({})", if cut { "cut" } else { "blend" });
            }
            wipeout::Action::End => {
                self.cut_to_chosen();
                if let Some((w, t)) = &mut self.lookback_warp {
                    w.stop(t);
                }
                log::info!("camera: wipeout view ended");
            }
        }
    }

    /// The camera of slot 9 + index for local player `slot` (its POV or chase1..4 over the car's tunes), stepped once.
    fn local_chosen_camera(&self, slot: usize) -> Option<ChaseCamera> {
        let world = self.world.as_ref()?;
        let o = self.opponents.iter().find(|o| o.local == Some(slot))?;
        let index = *self.local_cam_index.get(slot - 1)?;
        let mut cam = if index == 0 {
            self.pov_tune.clone().map(|(t, p)| ChaseCamera::pov(t, p))
        } else {
            self.chase_tunes.get(index - 1).cloned().flatten().map(|t| ChaseCamera::new(t, o.car.heading(world)))
        }?;
        if let Some(c) = self.local_chase.get(slot - 1) {
            cam.aspect = c.aspect;
        }
        step_camera(&mut cam, &o.car, world);
        Some(cam)
    }

    /// [`Game::wipeout_update`] for local player `slot` (1..3), on its own cameras. Its explosion slow motion is off
    /// with more than one local player (DAT_00619B10 +0x50 ≠ 1).
    fn local_wipeout_update(&mut self, slot: usize) {
        let i = slot - 1;
        let Some(world) = &self.world else { return };
        let Some(o) = self.opponents.iter().find(|o| o.local == Some(slot)) else { return };
        let (Some(chase), Some(&index)) = (self.local_chase.get(i), self.local_cam_index.get(i)) else { return };
        let state = wipeout::State {
            mode: o.car.wreck.is_some() || o.car.wipeout.is_some(),
            current: self.local_wipeout_current(slot),
            index,
            exploded: false,
        };
        match wipeout::action(&state) {
            wipeout::Action::None => {}
            wipeout::Action::Start { cut, exploded } => {
                let cam = Self::wipeout_camera(&o.car, world, chase.aspect, exploded);
                let old = std::mem::replace(&mut self.local_chase[i], cam);
                if let Some(b) = self.local_blend.get_mut(i) {
                    *b = (!cut).then_some((old, wipeout::BLEND_TIME, wipeout::BLEND_TIME));
                }
                if let Some(l) = self.local_looking.get_mut(i) {
                    *l = (false, None);
                }
                if exploded && let Some(Some(fx)) = self.local_camfx.get_mut(i) {
                    fx.blocks[camfx::SHAKE].start_timed(wipeout::JOLT.0, wipeout::JOLT.1);
                }
            }
            wipeout::Action::End => {
                if let Some(next) = self.local_chosen_camera(slot) {
                    self.local_chase[i] = next;
                }
                if let Some(b) = self.local_blend.get_mut(i) {
                    *b = None;
                }
            }
        }
    }

    /// FUN_005173C0 on player +0x6C, when the car is righted after a wreck (GU-64): the cinematic view ended
    /// (FUN_005157A8(…, 0, −1)), LOOKBACK released (FUN_00515900(…, 0)), a cut back to slot 9 + index
    /// (FUN_00517490(−1, …, 4)), the camFX's three effect blocks switched off (FUN_00518B58: each block's state
    /// +0xA4 = 0) and the cinematic view reset (FUN_005213A8(1.0, +0x4C, −1)). Not ported: the replay director's
    /// reset (FUN_005175F0 → FUN_0051BBF8, player +0x44, K-05), the camera manager's vt+0x28 and the player bytes
    /// +0x5C / +0x64 / +0x6C / +0x78 (GU-120); the camera index it re-reads from the profile slot is the one in use.
    fn wreck_camera_reset(&mut self) {
        self.cinematic_end();
        if self.looking_back {
            self.look_back(false);
        }
        self.cut_to_chosen();
        if let Some(fx) = &mut self.camfx {
            for b in &mut fx.blocks {
                b.state = 0;
            }
        }
        if let Some(c) = &mut self.cinematic {
            c.view = -1;
        }
    }

    /// FUN_005173C0 for local player `slot` (1..3; they have no cinematic camera in the port): LOOKBACK released, a
    /// cut back to their camera and their camFX blocks off.
    fn local_wreck_camera_reset(&mut self, slot: usize) {
        if self.local_looking.get(slot - 1).is_some_and(|l| l.0) {
            self.local_look_back(slot, false);
        }
        // The cut to slot 9 + index (FUN_00517490(−1, …, 4)): the chosen camera again when the wipeout camera is up.
        let chosen = if self.local_chase.get(slot - 1).is_some_and(|c| c.wipeout) { self.local_chosen_camera(slot) } else { None };
        if let Some(c) = self.local_chase.get_mut(slot - 1) {
            match chosen {
                Some(next) => *c = next,
                None => c.activate(),
            }
        }
        if let Some(b) = self.local_blend.get_mut(slot - 1) {
            *b = None;
        }
        if let Some(Some(fx)) = self.local_camfx.get_mut(slot - 1) {
            for b in &mut fx.blocks {
                b.state = 0;
            }
        }
    }

    /// The current city's `.reset` points.
    fn reset_points(&self) -> Vec<mc3_assets::reset::ResetPoint> {
        let city = self.variant.as_ref().map(|v| v.0.clone()).unwrap_or_default();
        self.tune_dir
            .as_deref()
            .and_then(|d| mc3_assets::overlay::read_to_string(std::path::Path::new(d).join("city").join(format!("{city}.reset"))).ok())
            .map(|t| mc3_assets::reset::parse(&t))
            .unwrap_or_default()
    }

    /// FUN_003DD5F0 (race state 9's enter): with a `FinishingGrid` every racer of the vehicle list (the player, then
    /// the opponents that are not cops) up to the grid's count whose car is not in the start-line mode (car +0x15C
    /// bit 0) gets the grid entry as its reset point (vehicle +0x20..+0x2C, heading from "zxy") and is
    /// reset there (vt+0x24(1): FUN_0051B718 stores it as the car's respawn point +0x80 / +0x8C, FUN_002DCFD8 puts it
    /// on the ground, the car reset moves the car), its nitro charges (car +0x180 +0x12) kept across the reset's
    /// refill; then 60 world steps (FUN_004F2630), each followed by the vehicles' frame updates (FUN_002C3338), settle them
    /// within the frame (the port's step with its contact hooks alone, GU-98). Not ported (GU-98): the held powerup
    /// re-applied (FUN_002DB538 with vehicle +0x44 +0x3C).
    /// FUN_003DF7B0, the race outro (with the cutscene manager DAT_00615BC8 and a `FinishingCutScene` picked): the
    /// cutscene is placed at +0x6F4 / +0x700 and played (it fails to load in the shipped data, which has no outro
    /// `cast.ian`), then the world is reset for it: the traffic cleared (FUN_0021DC60, `CityTraffic::clear`) and
    /// the cops with `NonCompetitorAI` idle (FUN_00402170 → FUN_004111B0(…, 0)). Not ported: the racers' cutscene
    /// hand-over FUN_003DF6D8(race, 0), the props' reset FUN_003920C8, DAT_006237B0's FUN_0038D330 and the peds'
    /// FUN_0045E7C8 / FUN_0045EB20 (the port has no pedestrians).
    fn race_outro(&mut self) {
        let Some((dir, pos, heading)) = self.outro.clone() else { return };
        match cutscene::Cutscene::load(&dir, false) {
            Ok(mut cs) => {
                cs.place(pos, heading);
                log::info!("race outro cutscene {}", dir.display());
                self.cutscene = Some(cs);
            }
            Err(e) => log::info!("race outro cutscene {}: not played ({e:#})", dir.display()),
        }
        if let Some(t) = &mut self.traffic {
            t.clear();
        }
        for ai in self.opponents.iter_mut().filter(|o| o.cop).filter_map(|o| o.cop_ai.as_mut()).filter(|a| a.non_competitor) {
            ai.reset_idle();
        }
    }

    fn place_on_finishing_grid(&mut self) {
        let Some(world) = &mut self.world else { return };
        if self.finishing_grid.is_empty() {
            return;
        }
        let n = self.finishing_grid.len();
        let mut placed = 0;
        for (car, &spot) in self.car.iter_mut().chain(self.opponents.iter_mut().filter(|o| !o.cop).map(|o| &mut o.car)).zip(&self.finishing_grid) {
            if car.start_line.is_some() {
                continue;
            }
            let charges = car.nitro.as_ref().map(|n| n.charges);
            car.respawn = Some(spot);
            car.reset(world);
            if let (Some(n), Some(c)) = (&mut car.nitro, charges) {
                n.charges = c;
            }
            // The car reset's FUN_002DC140 clears the special modes (+0x15C) and +0x17C; FUN_002DD890(car, 4) then puts
            // the car in the finish mode with +0x17C = the sign of its steering input (+0x6C, which the reset keeps).
            car.wreck = None;
            let steer = car.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
            car.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
            placed += 1;
        }
        // The settle: 60 times the world step, then each of those vehicles' frame update (FUN_002C3338), no input
        // written (the finish mode's brakes act through `finish_steer`).
        for _ in 0..60 {
            world.physics.step_with_events(&props::ContactHooks::default(), &());
            for car in self.car.iter_mut().chain(self.opponents.iter_mut().filter(|o| !o.cop).map(|o| &mut o.car)).take(n) {
                car.update(world, Controls::default(), PHYSICS_DT);
            }
        }
        self.prev_pose = None;
        self.accumulator = 0.0;
        log::info!("race end: {placed} racers on the finishing grid");
    }

    /// Debug teleport (E-09): to the next `.reset` point of the city, or (`to_camera`) below the fly camera.
    fn teleport(&mut self, to_camera: bool) {
        let (at, heading, name) = if to_camera {
            (self.fly.position, self.fly.yaw, "fly camera".to_string())
        } else {
            let points = self.reset_points();
            if points.is_empty() {
                log::warn!("teleport: no reset points");
                return;
            }
            self.teleport_index = (self.teleport_index + 1) % points.len();
            let p = &points[self.teleport_index];
            (p.position, p.heading, format!("reset point {} \"{}\"", self.teleport_index, p.name))
        };
        self.teleport_to(at, heading, &name);
    }

    /// Puts the car on the ground at `at` (the spawn placement ray, else from 300 m); false when there is none.
    fn teleport_to(&mut self, at: Vec3, heading: f32, name: &str) -> bool {
        let (Some(world), Some(car)) = (&mut self.world, &mut self.car) else { return false };
        if car.teleport(world, at, heading) {
            self.prev_pose = None;
            self.accumulator = 0.0;
            log::info!("teleport: {name} ({:.0}, {:.0}, {:.0})", at.x, at.y, at.z);
            true
        } else {
            log::warn!("teleport: no ground at {name}");
            false
        }
    }

    /// Replaces the prop bodies with the current variant's (`<variant>_props_physics.json`), when driving.
    /// The variant's prop library pack (FUN_00391DC0): `<stem>_garage_props.pck` in the garage, else `<stem>_props.pck`.
    fn prop_library(&self, stem: &str) -> String {
        if self.garage { format!("{stem}_garage_props.pck") } else { format!("{stem}_props.pck") }
    }

    fn load_props(&mut self) {
        if let (Some(old), Some(world)) = (self.props.take(), &mut self.world) {
            old.remove(world);
        }
        // In the garage the library is the garage one (FUN_00391DC0): its bodies, bound to the garage props' instances.
        let Some((c, t, w)) = &self.variant else { return };
        let path = self.scene_dir.join(self.prop_library(&format!("{c}_{t}_{w}")).replace(".pck", "_physics.json"));
        let Some(world) = &mut self.world else { return };
        if !path.exists() {
            log::warn!("{} not exported (run mc3de world): props have no collision", path.display());
            return;
        }
        match props::Props::load(&path, world, &self.city) {
            Ok(p) => self.props = Some(p),
            Err(e) => log::warn!("props: {e:#}"),
        }
    }

    /// Next variant for a hotkey: 1-4 city, T time of day, Y weather.
    fn next_variant(&self, key: KeyCode) -> Option<(String, String, String)> {
        let (c, t, w) = self.variant.clone()?;
        let cycle = |list: &[&str], cur: &str| list[(list.iter().position(|x| *x == cur).unwrap_or(0) + 1) % list.len()].to_owned();
        Some(match key {
            KeyCode::Digit1 => ("atlanta".into(), t, w),
            KeyCode::Digit2 => ("detroit".into(), t, w),
            KeyCode::Digit3 => ("sd".into(), t, w),
            KeyCode::Digit4 => ("tokyo".into(), t, w),
            KeyCode::KeyT => (c, cycle(&TIMES, &t), w),
            KeyCode::KeyY => (c.clone(), t, cycle(&WEATHERS, &w)),
            _ => return None,
        })
    }

    /// Advances the simulation by `dt` seconds of real time in fixed physics steps.
    /// One frame through the replay recorder (X-22, replay.rs). Recording (app state 2): the frame start
    /// (FUN_001BEE40), the time warp and the quantised frame step (App_UpdateWorld, FUN_00433440), each human car's
    /// quantised controls (FUN_0050F2C8), which the cars then drive on, the frame (`tick`), and the frame end
    /// (FUN_001BEE80: every 30th frame the player's position). Playing (state 3) the same values are read in their
    /// place (FUN_0050F098) and the position compared. Without a recorder (the headless runs) just the frame.
    fn run_frame(&mut self, controls: Controls, dt: f32) -> ReplayFrame {
        let Some(r) = self.replay.as_mut().filter(|r| r.coder.recording() || r.coder.playing()) else {
            self.tick(controls, dt);
            return ReplayFrame::Continue;
        };
        if !r.frame_start() {
            return ReplayFrame::Desync;
        }
        let playing = r.coder.playing();
        let (warp, step) = if playing {
            (r.coder.read_u16(), r.coder.read_u16())
        } else {
            let (w, s) = (replay::quantise_warp(self.time_scale), replay::quantise_step(dt.clamp(1e-4, 1.0 / 25.0)));
            r.coder.write_u16(w);
            r.coder.write_u16(s);
            (w, s)
        };
        // The engine-only inputs (camera, music, the debug reset) are not recorded; live they pass through.
        let keep = |q: Controls, c: &Controls| Controls { cam_up: c.cam_up, cam_up_held: c.cam_up_held, cam_pan: c.cam_pan, music_up: c.music_up, music_down: c.music_down, reset: c.reset, ai: c.ai, ..q };
        let controls = if playing { replay::read_controls(&mut r.coder, controls.sensitivity) } else { keep(replay::write_controls(&mut r.coder, &controls), &controls) };
        for c in &mut self.local_controls {
            *c = if playing { replay::read_controls(&mut r.coder, c.sensitivity) } else { keep(replay::write_controls(&mut r.coder, c), c) };
        }
        self.replay_step = Some((warp as f32 / 65535.0, step as f32 / 65535.0));
        self.tick(controls, dt);
        let position = match (&self.world, &self.car) {
            (Some(w), Some(c)) => {
                let p = w.physics.bodies[c.chassis].center_of_mass();
                Vec3::new(p.x, p.y, p.z)
            }
            _ => Vec3::ZERO,
        };
        if !self.replaying {
            self.replay_record_finish();
        }
        let Some(r) = self.replay.as_mut() else { return ReplayFrame::Continue };
        let desync = r.desync;
        let end = r.frame_end(position);
        if !desync && r.desync {
            if let Some((frame, rec, now)) = r.desync_at {
                log::warn!("replay: desync at frame {frame}: recorded {rec:?}, replayed {now:?}");
            }
        }
        match end {
            replay::FrameEnd::Exhausted => ReplayFrame::Exhausted,
            replay::FrameEnd::Continue => ReplayFrame::Continue,
        }
    }

    /// The end of state 3's enter: FUN_001BB0B8 (R+0x38 cleared; FUN_001BECA0: the counters cleared, the stream
    /// opened for reading (FUN_00430470), the help text shown, not paused) on the reloaded race; the director reset
    /// (FUN_0051BBF8). The race's result is not reported in the replay.
    fn replay_loaded(&mut self, mut rec: Box<replay::Recorder>) -> bool {
        if !rec.start_playback() {
            log::warn!("replay: the stream has no RPY1 magic");
            return false;
        }
        log::info!("replay: playing {} frames", rec.coder.frames);
        self.replay = Some(rec);
        self.replaying = true;
        self.replay_ended = false;
        self.race_reported = true;
        // The director's reset (the race reset's FUN_005173C0 → FUN_005175F0 → FUN_0051BBF8 → FUN_0051E888; one
        // selector: player 0's; DAT_0061B1F0's setter is not found, so it stays clear).
        self.replay_director(false, |d, f, rand| d.reset(1, false, f, &mut || rand()));
        true
    }

    /// Triangle in the replay (FUN_0051D780 / FUN_0051D7D8): selector +0x28 = 1 at the director's next frame.
    fn replay_director_triangle(&mut self) {
        if let Some(r) = &mut self.replay {
            r.director.pad_triangle = true;
        }
    }

    /// Runs `act` on the replay director with this frame's inputs (`replay::Frame`: the player car, the level's probes,
    /// the road graph, the world step DAT_00618E20 (0 while paused), the race state, clock and type) and the shared
    /// `rand()`.
    fn replay_director(&mut self, paused: bool, act: impl FnOnce(&mut replay::Director, &replay::Frame, &mut dyn FnMut() -> u32)) {
        let (Some(r), Some(w), Some(car)) = (self.replay.as_mut(), &self.world, &self.car) else { return };
        let level = ReplayLevel { world: w, car: car.chassis };
        let (race_state, clock, race_type) = self.race.as_ref().map_or((0, 0.0, 0), |(p, c)| (c.state as i32, c.time, p.race_type));
        let f = replay::Frame { car: replay_car(w, car), scene: &level, graph: self.ai_graph.as_ref(), step: if paused { 0.0 } else { self.step }, paused, race_state, clock, race_type };
        let mut rand = sound::GameRand::shared();
        act(&mut r.director, &f, &mut || rand.next());
    }

    /// The replay's director each frame (FUN_0051BD30 → FUN_0051D5E8 live, the pause hook FUN_0051BD88 → FUN_0051D708
    /// while `paused`): its shots, cuts, finish shot and orbit. Returns the orbit's pause (true) or resume (false).
    fn replay_camera_update(&mut self, paused: bool) -> Option<bool> {
        self.replay_director(paused, |d, f, rand| {
            let shots = d.shots;
            d.update(f, &mut || rand());
            if d.shots != shots {
                log::debug!("replay director: shot {} mode {} ({:.2} / {:.2} s)", d.shots, d.shot.mode, d.min, d.max);
            }
        });
        self.replay.as_mut().and_then(|r| r.director.request.take())
    }

    /// FUN_0051D2F8 (the player camera's update outside the replay): the finish kept for the replay's finish shot.
    fn replay_record_finish(&mut self) {
        let gate = self.race.as_ref().and_then(|(p, _)| p.checkpoints.last().map(|c| (c.position, self.finish_arrow)));
        let entry = self.race.as_ref().map(|(p, _)| race::RankEntry::of(p));
        let time = entry.filter(|e| e.finished && !e.out && !e.timed_out).map(|e| e.finish_time);
        let (Some(r), Some(w), Some(car)) = (self.replay.as_mut(), &self.world, &self.car) else { return };
        r.director.record_finish(time, gate, &replay_car(w, car));
    }

    /// The replay's view: the director's shot camera, which its update cuts to (FUN_00509AB0 → FUN_0031F088) unless
    /// the intro or a cutscene holds the view (FUN_005099E8).
    fn replay_view(&self) -> Option<&replay::ShotCamera> {
        self.replaying.then_some(())?;
        self.replay.as_ref().map(|r| &r.director.camera)
    }

    /// The car's body is hidden: the POV camera, or the replay's car-mounted shot (car model +0x13C = 0).
    fn car_body_hidden(&self) -> bool {
        (self.use_chase && self.chase.as_ref().is_some_and(|c| c.pov.is_some())) || self.replay_view().is_some_and(|c| c.hides_car())
    }

    fn tick(&mut self, controls: Controls, dt: f32) {
        self.frame_dt = dt;
        if std::mem::take(&mut self.save_point) {
            self.race_save_point();
        }
        // App_UpdateWorld: the step is the real frame time (DAT_00618E54) × DAT_00618E50 = clamp(DAT_00614434, 0, 1)
        // in 1/65535 steps, the time warp the player update left last frame (FUN_00511FC0); the game clock, the
        // per-frame logic and the simulation run on the scaled step (DAT_00618E20, `game_step`), so a frame longer
        // than 1/25 s runs slow as in the game.
        // Through the replay recorder (`run_frame`) the frame's warp and quantised step are the recorded ones, and the
        // fixed physics steps follow that quantised world step, so a replay meets the same steps.
        let (real_dt, dt, physics_dt) = match self.replay_step.take() {
            Some((warp, real)) => {
                let world = (real * warp).clamp(1e-4, 1.0 / 25.0);
                (real, world, world)
            }
            None => {
                let warp = (self.time_scale.clamp(0.0, 1.0) * 65535.0) as u32 as f32 / 65535.0;
                let physics_dt = (dt.clamp(1e-4, 1.0 / 25.0) * warp).clamp(1e-4, 1.0 / 25.0);
                let (real_dt, dt) = game_step(dt, warp);
                (real_dt, dt, physics_dt)
            }
        };
        self.step = dt;
        self.clock += dt;
        // The players' trip meters (the car update FUN_002C35F8 → FUN_0059F9E0, on the game step DAT_00618E20).
        if let Some(world) = &self.world {
            if let Some(c) = &self.car {
                self.trip.tick(world.physics.bodies[c.chassis].linvel().length(), dt);
            }
            for o in &mut self.opponents {
                if let Some(t) = &mut o.trip {
                    t.tick(world.physics.bodies[o.car.chassis].linvel().length(), dt);
                }
            }
        }
        if controls.lookback != self.looking_back {
            self.look_back(controls.lookback);
        }
        // The slipstream trails (FUN_005676E8, from the car model's update, on the game step).
        if let Some(world) = &self.world {
            let mut rand = sound::GameRand::shared();
            let cars = self.car.iter_mut().chain(self.opponents.iter_mut().map(|o| &mut o.car));
            for c in cars {
                let pose = c.pose(world);
                if let Some(s) = &mut c.slipstream {
                    s.trail.update(dt, glam::Mat3::from_mat4(pose), pose.w_axis.truncate(), &mut rand);
                }
            }
        }
        // The player car's light rig (the car update FUN_002FC880 → FUN_002FB3B0 on the game step; the garage's
        // FUN_002FAFB8 is stateless, `frame_from`).
        if let (false, Some(world), Some(car), Some(grid), Some((params, _)), Some((ambient_scale, _, _))) = (self.garage, &self.world, &self.car, &self.light_grid, &self.rig_params, self.car_rig_par) {
            let pose = car.pose(world);
            let p = pose.w_axis.truncate();
            let sun = if self.variant.as_ref().is_some_and(|v| v.1 == "midnight") {
                lightrig::SunSlot::Headlight(self.strongest_headlight(world, p), pose.z_axis.truncate())
            } else {
                // The world probe (DAT_00619EEC +0x18 vt+0x60) from 0.5 m above the car to 75 m up-sun, the car itself
                // skipped as for the ground probe.
                let from = p + Vec3::new(0.0, 0.5, 0.0);
                let to = p - lightrig::sun_direction(params) * 75.0;
                let filter = rapier3d::prelude::QueryFilter::default().exclude_rigid_body(car.chassis);
                lightrig::SunSlot::Blocked(world.physics.cast_ray_and_get_normal(&rapier3d::prelude::Ray::new(from, to - from), 1.0, true, filter).is_some())
            };
            self.car_rig.update(grid, params, ambient_scale, p, sun, dt, car.cloaked);
        }
        // The tyre surface particles (FUN_001F6128 per wheel while the library's frame flag is set, then the system
        // update).
        if let (Some(fx), Some(car)) = (&mut self.wheel_fx, &self.car) {
            if let Some(sim) = &car.sim {
                fx.update(&sim.wheels, dt, self.particle_flag.set, &mut self.debris_rand);
            }
        }
        for o in &mut self.opponents {
            if let (Some(fx), Some(sim)) = (&mut o.wheel_fx, &o.car.sim) {
                fx.update(&sim.wheels, dt, self.particle_flag.set, &mut self.debris_rand);
            }
        }
        // The exhaust effect (FUN_002ED6C8 per frame): the nitro's calls on it (FUN_002ED7D0 / 7F0 / 800: +0x92 the
        // flame, +0x91 the puff) are applied before its frame.
        for o in &mut self.opponents {
            let c = &o.car;
            let reversing = c.sim.as_ref().is_some_and(|s| s.trans.gear == 0);
            o.lights.update(c.sim.as_ref().is_some_and(|s| 0.001 < s.inputs.brake), reversing, false, dt);
            // The cop path turns them on in its pursuit states 6 / 7 (FUN_00412310 at 0x4123B8, with the siren).
            if let Some(ai) = &o.cop_ai {
                o.lights.set_cop(ai.siren());
            }
            o.lights.update_cop(self.clock, dt);
        }
        if let (Some(l), Some(car)) = (&mut self.car_lights, &self.car) {
            // The brake level from the brake input (+0x74), the reverse level while in reverse (gear 0), the high
            // beams while HEADLIGHTS is held outside the wreck / finish / wipeout modes (car +0x15C & 0xE).
            let reversing = car.sim.as_ref().is_some_and(|s| s.trans.gear == 0);
            let hibeam = controls.headlights && car.finish_steer.is_none() && car.wreck.is_none() && car.wipeout.is_none();
            l.update(car.sim.as_ref().is_some_and(|s| 0.001 < s.inputs.brake), reversing, hibeam, dt);
            // FUN_002F7608: a press (held now, not before) toggles the cop lights (FUN_002F75E0 → FUN_0030FBD0).
            if hibeam && !self.headlights_held {
                let on = !l.cop_on;
                l.set_cop(on);
                log::info!("cop lights {} ({} beacons, {} flashers)", l.cop_on, l.cop.len(), l.lflash.len() + l.rflash.len());
            }
            self.headlights_held = hibeam;
            l.update_cop(self.clock, dt);
        }
        let body_hidden = self.car_body_hidden();
        if let (Some(fx), Some(world), Some(car)) = (&mut self.exhaust, &self.world, &mut self.car) {
            if let Some(n) = &mut car.nitro {
                fx.apply(n.take_fx());
            }
            let v = world.physics.bodies[car.chassis].linvel();
            if let Some(d) = car.sound_drive() {
                fx.torque_ratio = d.torque_ratio;
                fx.flame_chance = d.backfire_chance;
            }
            if let Some(b) = &car.bones {
                fx.pose_outlets(&b.worlds);
            }
            // FUN_002ED6C8 skips the whole effect (FUN_002ED808) while the car's body is hidden in the POV view.
            if !body_hidden {
                fx.update(car.pose(world), v, dt, &mut self.debris_rand);
            }
            if let Some(e) = &mut fx.engine_smoke {
                let damage = car.health.as_ref().map_or(0.0, |h| h.fraction());
                e.update(car.pose(world), v, car.speed(world), damage, dt, &mut self.debris_rand);
            }
        }
        // Every other car with the effect runs it too (FUN_002FC880 → FUN_002F8280 → FUN_002ED6C8); another local
        // player's is skipped while its own view is POV.
        if let Some(world) = &self.world {
            for o in &mut self.opponents {
                let Some(fx) = &mut o.exhaust else { continue };
                let car = &mut o.car;
                if let Some(n) = &mut car.nitro {
                    fx.apply(n.take_fx());
                }
                let v = world.physics.bodies[car.chassis].linvel();
                if let Some(d) = car.sound_drive() {
                    fx.torque_ratio = d.torque_ratio;
                    fx.flame_chance = d.backfire_chance;
                }
                if let Some(b) = &car.bones {
                    fx.pose_outlets(&b.worlds);
                }
                if !o.local.and_then(|k| self.local_chase.get(k - 1)).is_some_and(|ch| ch.pov.is_some()) {
                    fx.update(car.pose(world), v, dt, &mut self.debris_rand);
                }
                if let Some(e) = &mut fx.engine_smoke {
                    let damage = car.health.as_ref().map_or(0.0, |h| h.fraction());
                    e.update(car.pose(world), v, car.speed(world), damage, dt, &mut self.debris_rand);
                }
            }
        }
        // The rest of FUN_002ED6C8 for every car with the effect: the water parts (with the library flag the splashes
        // FUN_002EF7C0 and the spray FUN_002EEED0, then the wakes FUN_002EE8B8), whatever the view.
        if let Some(world) = &self.world {
            let frame = water::FrameIn { dt, flag: self.particle_flag.set, raining: self.rain.is_some(), players: (self.local_controls.len() + 1) as u32 };
            if let (Some(fx), Some(car)) = (&mut self.water, &self.car) {
                if let Some(c) = water_car(car, world) {
                    fx.update(&c, &frame, &mut self.water_shared, &mut self.debris_rand);
                }
            }
            for o in &mut self.opponents {
                if let (Some(fx), Some(c)) = (&mut o.water, water_car(&o.car, world)) {
                    fx.update(&c, &frame, &mut self.water_shared, &mut self.debris_rand);
                }
            }
        }
        // The rest of the car update FUN_002FC880 after its effect call: the bone writers, the pose rebuild and the
        // tips' shake (car_bones.rs), for the player and every racer.
        if let Some(world) = &self.world {
            if let Some(car) = &mut self.car {
                car.update_bones(world, dt, |c| car_ground_hit(world, c));
                if let (Some(l), Some(b)) = (&mut self.car_lights, &car.bones) {
                    l.pose(&b.worlds);
                }
            }
            for o in &mut self.opponents {
                o.car.update_bones(world, dt, |c| car_ground_hit(world, c));
                if let Some(b) = &o.car.bones {
                    o.lights.pose(&b.worlds);
                }
            }
        }
        for slot in 1..=self.local_controls.len() {
            let c = self.local_controls[slot - 1];
            if self.local_looking.get(slot - 1).is_some_and(|l| l.0 != c.lookback) {
                self.local_look_back(slot, c.lookback);
            }
            if c.cam_up && !self.local_looking.get(slot - 1).is_some_and(|l| l.0) {
                self.next_local_camera(slot);
            }
        }
        if controls.cam_up && !self.looking_back {
            self.next_camera();
        }
        let mut mark = Instant::now();
        let mut lap = |slot: usize, profile: &mut Option<[f64; 4]>| {
            if let Some(p) = profile {
                p[slot] += mark.elapsed().as_secs_f64() * 1000.0;
            }
            mark = Instant::now();
        };
        // The cutscene scene (FUN_003122B0) with the game's step DAT_00618E20 (the frame time capped at 1/60 s).
        if let Some(cs) = &mut self.cutscene {
            cs.update(dt);
            for m in cs.messages.drain(..) {
                log::info!("cutscene {}: {m}", cs.name);
            }
            if cs.ended {
                log::info!("cutscene {} ended", cs.name);
                self.cutscene = None;
            }
        }
        // The career cruise's race state after a pick (state 6, race type 1: on to 10 after 3.1 s, the save point).
        if let Some(clock) = &mut self.cruise_clock {
            let state = clock.state;
            clock.update(dt);
            if state != 10 && clock.state == 10 {
                self.save_point = true;
            }
        }
        if let (Some((progress, clock)), Some(world), Some(car)) = (&mut self.race, &self.world, &mut self.car) {
            let (before, state) = (clock.time, clock.state);
            let go = clock.update(dt);
            // In the replay (pause-manager state 3) FUN_003ECB40 case 6 ends the replay at 3.1 s (FUN_001BAEC8)
            // instead of moving the race on.
            if self.replaying && state == 6 && clock.state != 6 {
                clock.state = 6;
                clock.timer = replay::RACE_END_WAIT;
                self.replay_race_end = true;
            }
            if state != 10 && clock.state == 10 {
                self.save_point = true;
            }
            // FUN_003ED650 (state 3): the clock crossing −3 / −2 / −1 queues splash 2 / 1 / 0 (`msg_3` / `msg_2` /
            // `msg_1`) when race state +0x24 is set (no `DontShowCountdown`).
            if state == 3 && !self.hide_countdown {
                for (k, index) in [(-3.0, 2u8), (-2.0, 1), (-1.0, 0)] {
                    if before <= k && k < clock.time {
                        // For every local player's HUD (FUN_003ED650 loops over DAT_00619B10 +0x4C players).
                        for q in std::iter::once(&mut self.splashes).chain(self.local_splashes.iter_mut()) {
                            q.push(hud::SplashEvent { index, at: self.clock, text: String::new() });
                        }
                    }
                }
            }
            if go {
                log::info!("race: go");
                // FUN_003EDF18: splash 3 (`msg_go`) unless the session's race type is 0 (roam) or 16 (lose the cops:
                // splash 5, the `hud_lose_cops` text, not ported, GU-61).
                if clock.race_type != 0 && clock.race_type != 16 {
                    for q in std::iter::once(&mut self.splashes).chain(self.local_splashes.iter_mut()) {
                        q.push(hud::SplashEvent { index: 3, at: self.clock, text: String::new() });
                    }
                }
            }
            // The pre-race camera is the players' view from the pre-race start (FUN_003DF0F0 → FUN_003DF1E0 →
            // FUN_00518830) and plays during the pre-race (FUN_003DF068). It stays the view until the
            // `CameraTransition` point — its end (0, the state 2 update), the countdown start (1, FUN_003EDD08) or
            // "go" (2, FUN_003EDF18) — where FUN_00517490(2.0, view, 3) blends back to the player's camera over 2 s.
            let step = dt;
            if let Some(cam) = &mut self.pre_race_cam {
                let playing = clock.state == 2 && !cam.done();
                if playing {
                    if let Some(v) = cam.update(step) {
                        self.pre_race_view = Some(v);
                    }
                }
                let switch = match self.pre_race_transition {
                    1 => clock.state >= 3,
                    2 => clock.state >= 4,
                    _ => !playing,
                };
                if switch && self.pre_race_blend.is_none() {
                    if let Some((p, rows)) = self.pre_race_view {
                        self.pre_race_blend = Some((p, -rows[2], 2.0));
                    }
                    self.pre_race_cam = None;
                }
            }
            if let Some((_, _, left)) = &mut self.pre_race_blend {
                *left -= step;
                self.pre_race_view = None;
                if *left <= 0.0 {
                    self.pre_race_blend = None;
                }
            }
            // Pre-race and countdown hold the car in the start-line mode (FUN_0051A7A8 → FUN_002DD890).
            // Entering the racing state (FUN_003EDF18) sets car mode 0 (FUN_0051A7A8(…, 0) → FUN_002DD890(car, 0)).
            if car.start_line.is_some() && 4 <= clock.state {
                car.go();
            }
            car.start_line = (clock.state < 4).then_some(clock.time);
            if clock.state < 4 {
                car.finish_steer = None;
            }
            // Input off from the pre-race until the countdown's timer passes 0.5 s (FUN_003ED650).
            // State 7 enter (FUN_003EE598) turns input off again for the results.
            car.input_off = clock.state == 2 || (clock.state == 3 && clock.timer <= 0.5) || clock.state == 7;
            // The race update (vtable +0x40, with the checkpoint tests) runs every unpaused frame in every race state
            // (FUN_003EAFA0).
            let p = world.physics.bodies[car.chassis].translation();
            // Autocross: FUN_003F26C8 (race vt+0x3C) before the update records the split of the checkpoint passed
            // last (the lap handler resets the count in the same update, so the lap's last split is never recorded).
            if let Some(a) = &mut self.autocross {
                a.record_split(progress.racer.passed, progress.racer.last_pass, progress.racer.lap_start);
            }
            progress.racer.trip = self.trip.distance;
            let mut events = progress.update(clock.time, p);
            // The race update's trigger manager (FUN_003DD188 → FUN_005A5BD0): each racer's latest physics step (from `trigger_prev`, set at each step's start, to now).
            if let Some(t) = &mut self.triggers {
                let now: Vec<Vec3> = std::iter::once(p).chain(self.opponents.iter().map(|o| world.physics.bodies[o.car.chassis].translation())).collect();
                // Before the first physics step (or with the racer list changed) the step is empty.
                if self.trigger_prev.len() != now.len() {
                    self.trigger_prev = now.clone();
                }
                // The fire's value: each car's speed |v| (vehicle +0xB0, FUN_00561070).
                let speeds: Vec<f32> = std::iter::once(car.chassis).chain(self.opponents.iter().map(|o| o.car.chassis)).map(|h| world.physics.bodies[h].linvel().length()).collect();
                let pairs: Vec<(Vec3, Vec3, f32)> = self.trigger_prev.iter().copied().zip(now.iter().copied()).zip(speeds).map(|((a, b), v)| (a, b, v)).collect();
                let mut out = Vec::new();
                t.update(clock.time, &pairs[..1], &pairs[1..], &mut out);
                for a in out {
                    match a {
                        triggers::Action::Other { kind, index } => log::debug!("race {:.2} s: trigger event {kind} ({index}) not ported", clock.time),
                        triggers::Action::Racer { .. } | triggers::Action::RacerPrepare(_) => {
                            racer_action(&mut self.opponents, a);
                            continue;
                        }
                        triggers::Action::Train { record, fire } => {
                            train_action(&mut self.trains, &self.race_trains, record, fire);
                            continue;
                        }
                        _ => {}
                    }
                    if let Some(traffic) = &mut self.traffic {
                        traffic.ambient_action(a);
                    }
                }
            }
            // The pickup manager (FUN_003DD188 → FUN_00551188, after the triggers): the player, then the opponents
            // from the last, over the latest physics step.
            if let Some(pk) = &mut self.pickups {
                let now: Vec<Vec3> = std::iter::once(p).chain(self.opponents.iter().map(|o| world.physics.bodies[o.car.chassis].translation())).collect();
                if self.trigger_prev.len() == now.len() && self.held.len() == now.len() {
                    let (held0, held_rest) = self.held.split_at_mut(1);
                    let mut racers = vec![pickups::Racer {
                        before: self.trigger_prev[0],
                        now: now[0],
                        nitro: car.nitro.as_mut().map(|n| (&mut n.charges, n.max_held)),
                        held: &mut held0[0],
                        skip_last: progress.racer.laps_left < 2 && progress.racer.passed & 0xFF != 0,
                    }];
                    for ((o, h), (b, q)) in self.opponents.iter_mut().zip(held_rest.iter_mut()).zip(self.trigger_prev[1..].iter().zip(&now[1..])).rev() {
                        racers.push(pickups::Racer { before: *b, now: *q, nitro: o.car.nitro.as_mut().map(|n| (&mut n.charges, n.max_held)), held: h, skip_last: o.progress.racer.laps_left < 2 && o.progress.racer.passed & 0xFF != 0 });
                    }
                    let mut rand = || engine_sound::Lcg::default().next();
                    for t in pk.update(self.clock, &mut racers, &mut rand) {
                        let who = if t.racer == 0 { 0 } else { now.len() - t.racer };
                        log::info!("race {:.2} s: racer {who} takes pickup {} (type {})", clock.time, t.record, t.kind);
                        // FUN_002DBE58: for a holder of a local player with a HUD (DAT_0061B1E0's players), splash
                        // 21 `splash_pickup` with the powerup's string (object +0xC4 → +8) on its HUD, then the
                        // object's vt+0x38 FUN_002F11A8 plays its `PlayerStart` (+0x1D) on its emitter (+0xC0, the
                        // sound manager's +0x28 group, 6 `Hud And Checkpoints`).
                        if t.notice && who == 0 {
                            if let Some(id) = pickups::NAMES.get(t.kind as usize) {
                                let text = self.strings.get(id).to_owned();
                                log::info!("pickup notice: splash 21 {text:?}, sound {:?}", self.pickup_start_sounds.get(t.kind as usize));
                                self.splashes.push(hud::SplashEvent { index: 21, at: self.clock, text });
                                if let Some(snd) = self.pickup_start_sounds.get(t.kind as usize).filter(|n| !n.is_empty()) {
                                    self.powerup_sound_events.push(snd.clone());
                                }
                            }
                        }
                    }
                }
            }
            // Its lap handler FUN_003F24C0 (the best splits) and, at the finish, vt+0x140 FUN_003F29D0: won when no
            // slot's last split beats the best lap, and the finish time (+0x0C) becomes the best lap.
            if let Some(a) = &mut self.autocross {
                for e in &events {
                    if let race::Event::Lap(_) | race::Event::Finished(_) = e {
                        a.lap(progress.racer.best_lap);
                    }
                    if let race::Event::Finished(_) = e {
                        let place = a.place(progress.racer.best_lap);
                        progress.won = Some(place == 1);
                        progress.racer.finished = Some(progress.racer.best_lap);
                        log::info!("autocross: best lap {:.2} s against the target {:.2} s: place {place}", progress.racer.best_lap, a.target);
                    }
                }
            }
            // Frenzy's race update FUN_003F78D0 → FUN_003F7A48 for the unfinished player: the traffic passes in the
            // car's grid window, the target, and the forced nitro every 15 s (FUN_003F8510).
            if let Some(f) = &mut self.frenzy {
                if progress.racer.finished.is_none() {
                    let z = car.pose(world).z_axis.truncate();
                    let origin = self.city.city_bounds.map_or((0.0, 0.0), avoid::grid_origin);
                    let traffic: Vec<(usize, Vec3)> = self
                        .traffic
                        .as_ref()
                        .map(|t| t.car_positions().into_iter().filter(|&(_, q)| frenzy::in_window(origin, p, z, q)).collect())
                        .unwrap_or_default();
                    // The physics instance's position (car +0x68 → +0x44): the collider's update FUN_004DADB8 saves
                    // the matrix there (FUN_004DB108) at the start of each physics step, so it is the position before
                    // the latest step, as `prev_pose` holds.
                    let before_pos = self.prev_pose.map_or(p, |(t, _)| t);
                    let (count, score) = (f.count, f.score);
                    let step = f.update(dt, p, before_pos, z, &traffic, progress.racer.time_left);
                    if (count, score) != (f.count, f.score) {
                        log::info!("frenzy {:.1} s: passes {} (score {})", clock.time, f.count, f.score);
                    }
                    if step.nitro {
                        car.force_nitro(world);
                    }
                    if let Some(play) = step.alert {
                        self.hud_sound_events.push(("Hud_MC3:HUD_NITRO_ALERT", play));
                    }
                    if step.won {
                        events.push(progress.finish_now(clock.time, true));
                    }
                }
            }
            // FUN_003DE380 after the race update: the timed races' clock.
            events.extend(progress.tick_time(clock.state, dt, clock.time));
            // …for every local player (M-01): a time-out puts its car in the finish mode, as FUN_003F4D10.
            let mut timed_out = false;
            for (i, o) in self.opponents.iter_mut().enumerate().filter(|(_, o)| o.local.is_some()) {
                if o.progress.tick_time(clock.state, dt, clock.time).is_some() {
                    let place = self.places.get(i + 1).copied().unwrap_or(1);
                    let (index, text) = finish_splash(&self.strings, &o.progress, false, true, place);
                    if let (true, Some(q)) = (index != 0, o.local.and_then(|s| self.local_splashes.get_mut(s - 1))) {
                        q.push(hud::SplashEvent { index, at: self.clock, text });
                    }
                    let steer = o.car.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                    o.car.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
                    timed_out = true;
                }
            }
            // FUN_003F4D10 returns before the race state in the replay (state 3).
            if timed_out && !self.replaying && clock.state < 6 && progress.racer.finished.is_some() && self.opponents.iter().filter(|o| o.local.is_some()).all(|o| o.progress.racer.finished.is_some()) {
                clock.finish();
            }
            // The marker states: the racer's next checkpoint fades in while laps remain (FUN_003CB6E8), a passed one
            // fades out (FUN_003F3DC8), and every part ramps (FUN_003C9D80).
            let n = progress.checkpoints.len();
            for (k, part) in self.marker_parts.iter_mut().enumerate() {
                if part.state == 3 {
                    let current = progress.racer.next == Some(k);
                    let last_unordered = !current && progress.unordered() && progress.racer.passed + 1 == n && progress.racer.laps_left < 2;
                    let kind = progress.race_type;
                    if kind == 16 || kind == 20 || last_unordered || (current && (kind == 18 || kind == 13 || 0 < progress.racer.laps_left)) {
                        *part = markers::Part { state: 2, timer: 0.0 };
                    }
                }
            }
            for e in &events {
                if let race::Event::Checkpoint(k) = e {
                    if let Some(part) = self.marker_parts.get_mut(*k) {
                        if part.state != 3 {
                            *part = markers::Part { state: 1, timer: 0.0 };
                        }
                    }
                }
            }
            for part in &mut self.marker_parts {
                part.update(dt);
            }
            // Last Man Out's lap handler FUN_003F8980: an active racer's lap or finish sets the lap flag.
            if let Some(m) = &mut self.last_man
                && !progress.racer.eliminated
                && events.iter().any(|e| matches!(e, race::Event::Lap(_) | race::Event::Finished(_)))
            {
                m.lap = true;
            }
            for e in events {
                log::info!("race {:.2} s: {e:?}", clock.time);
                // FUN_003F3DC8: a `RespawnAllowed` checkpoint moves the player's respawn point there (car +0x80 =
                // the checkpoint position +0x110, +0x8C = (0, the car's "zxy" yaw, 0)).
                // FUN_003F4B40: a time bonus for the (unfinished) local player queues splash 8 with `%i` / `+%i`.
                if let race::Event::TimeBonus { seconds, global } = e {
                    let text = if global { format!("+{seconds}") } else { format!("{seconds}") };
                    self.splashes.push(hud::SplashEvent { index: 8, at: self.clock, text });
                }
                // Frenzy's lap handler FUN_003F7F30: a lap that is not the finish raises the density by 0.01 (≤ 1)
                // and applies it to every road (vt+0xC4).
                if let (race::Event::Lap(_), Some(f)) = (&e, &mut self.frenzy) {
                    f.lap();
                    if let Some(t) = &mut self.traffic {
                        t.road_density = f.road_density();
                    }
                    log::info!("frenzy: traffic density {:.3}", f.density);
                }
                if let race::Event::Checkpoint(k) = e {
                    if progress.respawn_allowed.get(k).copied().unwrap_or(true) {
                        car.respawn = Some((progress.checkpoints[k].position, car.yaw_zxy(world)));
                    }
                }
                // FUN_003F4D10: the finished player's car enters the finish mode (FUN_002DD890(car, 4): +0x17C =
                // the steering's sign), and the race state goes to 6 once every local player has finished.
                if let race::Event::Finished(_) | race::Event::TimeOut = e {
                    // FUN_003F4D10 (one machine, FUN_004B7218 = 0): the result splash. Won (race vtable +0x140, base
                    // FUN_003F3440: no opponent finished first, time left in a timed race) → 9 with `rw_1_pl`; otherwise 10 with `hud_time_up` when
                    // the racer's time is out, else the place (racer +0x10): `rw_2_pl`, `rw_3_pl` or `rw_gre4_pl`
                    // formatted with it. The elimination / cops / arrested messages are not ported (GU-61).
                    let won = progress.won.unwrap_or_else(|| matches!(e, race::Event::Finished(_)) && progress.base_won(self.opponents.iter().filter(|o| o.progress.racer.finished.is_some() && !o.progress.racer.eliminated).count()));
                    // Frenzy's finish (FUN_003F8118, also from the time-out FUN_003DE548) shows FUN_003F8200 instead:
                    // time left ≤ 0 → 10 `hud_time_up`; won → 9 `hud_you_win` (a tie, 9 `hud_tie`, needs several
                    // players); else 10 `hud_you_lose`.
                    // Autocross: its loader FUN_003F1CC0 sets race +0x12D1 (FUN_003F5808), which skips both the won and
                    // the place splashes (the time-up, elimination and arrested ones cannot occur there).
                    self.player_won = won;
                    let (index, text) = finish_splash(&self.strings, progress, won, matches!(e, race::Event::TimeOut), self.places.first().copied().unwrap_or(1));
                    // In the replay (pause-manager state 3) FUN_003F4D10 returns after the racer's mark, the finish
                    // camera and the ability reset: no result message and no race state.
                    if index != 0 && !self.replaying {
                        self.splashes.push(hud::SplashEvent { index, at: self.clock, text });
                    }
                    let steer = car.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                    car.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
                    // State 6 once every local player is done (M-01: the others are `local` racers).
                    if !self.replaying && self.opponents.iter().filter(|o| o.local.is_some()).all(|o| o.progress.racer.finished.is_some() || o.progress.racer.timed_out) {
                        clock.finish();
                    }
                    // …and resets the player's ability component (player +0xEC, FUN_00510200).
                    if let (race::Event::Finished(_), Some(g)) = (&e, &mut self.ability) {
                        g.reset();
                    }
                }
            }
            // The lap counter's messages (`lap_messages`).
            lap_messages(progress, &mut self.lap_text, &self.strings, self.clock, &mut self.splashes);
            // …and every other local player's lap counter on its own HUD (M-01).
            for o in &self.opponents {
                if let Some(slot) = o.local
                    && let (Some(text), Some(q)) = (self.local_lap_text.get_mut(slot - 1), self.local_splashes.get_mut(slot - 1))
                {
                    lap_messages(&o.progress, text, &self.strings, self.clock, q);
                }
            }
        }
        if let Some(t) = &mut self.trains {
            t.tick(dt);
        }
        if let Some(t) = &mut self.traffic {
            // The view: the player car's matrix (forward = model −z) and speed (the player update at 0x512274..0x5122C0),
            // or the fly camera without a car.
            let car = match (&self.world, &self.car) {
                (Some(w), Some(c)) => {
                    let b = &w.physics.bodies[c.chassis];
                    Some((b.translation(), *b.rotation() * -Vec3::Z, c.speed(w), c.bound_extents()))
                }
                _ => None,
            };
            let (focus, forward) = car.map_or((self.fly.position, self.fly.forward()), |c| (c.0, c.1));
            let player = car.map(|c| {
                let (half_width, half_length, radius) = c.3.unwrap_or((0.0, 0.0, 1.0));
                traffic::PlayerObstacle { position: c.0, forward: c.1, half_width, half_length, radius }
            });
            // The other grid members: the train carriages (type 5) and the opponent racers (type 1, FUN_00403450 at
            // 0x4036BC; their bound extents and radius through the player car's vt+0x14).
            let mut others = self.trains.as_ref().map(|tr| tr.obstacles()).unwrap_or_default();
            if let Some(w) = &self.world {
                others.extend(self.opponents.iter().map(|o| {
                    let m = o.car.pose(w);
                    let (half_width, half_length, radius) = o.car.bound_extents().unwrap_or((0.0, 0.0, 1.0));
                    traffic::PlayerObstacle { position: m.w_axis.truncate(), forward: -m.z_axis.truncate(), half_width, half_length, radius }
                }));
            }
            // One view per local player (FUN_00519900 → FUN_00502CC0: the local player count), each from its car.
            let mut views = vec![traffic::TrafficView { position: focus, forward, speed: car.map(|c| c.2.abs()) }];
            if let Some(w) = &self.world {
                let mut locals: Vec<_> = self.opponents.iter().filter_map(|o| o.local.map(|i| (i, o))).collect();
                locals.sort_by_key(|&(i, _)| i);
                for (_, o) in locals {
                    let m = o.car.pose(w);
                    views.push(traffic::TrafficView { position: m.w_axis.truncate(), forward: -m.z_axis.truncate(), speed: Some(o.car.speed(w).abs()) });
                }
            }
            t.tick(dt, &views, player, others);
            // The sound slots (FUN_00216DB8, from the traffic update at 0x21C684), with a view per local player
            // (FUN_002169A0: the camera, the car's position and velocity; at most two).
            let mut views = Vec::new();
            let camera = match (&self.chase, self.use_chase) {
                (Some(c), true) => c.render_position,
                _ => self.fly.position,
            };
            match (&self.world, &self.car) {
                (Some(w), Some(c)) => {
                    let b = &w.physics.bodies[c.chassis];
                    views.push(traffic_sound::View { listener: camera, position: b.translation(), velocity: b.linvel() });
                }
                _ => views.push(traffic_sound::View { listener: camera, position: camera, velocity: Vec3::ZERO }),
            }
            if let Some(w) = &self.world {
                for (i, chase) in self.local_chase.iter().enumerate().take(1) {
                    if let Some(o) = self.opponents.iter().find(|o| o.local == Some(i + 1)) {
                        let b = &w.physics.bodies[o.car.chassis];
                        views.push(traffic_sound::View { listener: chase.render_position, position: b.translation(), velocity: b.linvel() });
                    }
                }
            }
            let mut cars = t.sound_cars();
            if let (Some(b), Some(w)) = (&self.traffic_bodies, &self.world) {
                for c in &mut cars {
                    c.skid = b.skid_speed(w, c.key);
                }
            }
            let pools = t.sound_pools();
            self.traffic_sound.bank = self.ambient_bank();
            let mut rand = sound::GameRand::shared();
            let mut draw = || rand.next();
            for (slot, j) in std::mem::take(&mut self.traffic_hits) {
                if let Some(c) = cars.iter().find(|c| c.key == slot) {
                    self.traffic_sound.bind_contact(c, j, &views, &pools, &mut draw);
                }
            }
            let grid = self.city.city_bounds.map_or((0.0, 0.0), avoid::grid_origin);
            self.traffic_sound.update(&views, &cars, &pools, grid, dt, &mut draw);
        }
        // The pedestrians (FUN_0045E880 → FUN_00469700), with one view zone per player (0x1A3670 → FUN_0045E938):
        // its car instance's matrix, or the camera's without a car (FUN_0051B808).
        if self.peds.is_some() {
            let mut zones = Vec::new();
            match (&self.world, &self.car) {
                (Some(w), Some(c)) => {
                    let b = &w.physics.bodies[c.chassis];
                    zones.push(peds::Zone::new(b.translation(), *b.rotation() * Vec3::Z));
                }
                _ => zones.push(peds::Zone::new(self.fly.position, -self.fly.forward())),
            }
            if let Some(w) = &self.world {
                for (i, _) in self.local_chase.iter().enumerate().take(1) {
                    if let Some(o) = self.opponents.iter().find(|o| o.local == Some(i + 1)) {
                        let b = &w.physics.bodies[o.car.chassis];
                        zones.push(peds::Zone::new(b.translation(), *b.rotation() * Vec3::Z));
                    }
                }
            }
            let assets = self.ped_assets.as_ref();
            let frames = |group: usize, slot: usize| assets.and_then(|a| a.clip(group, slot)).map(|c| (c.frames.len(), c.looping));
            let mut lcg = engine_sound::Lcg::default();
            let mut rand = || lcg.next();
            // The object grid's other members (DAT_0061B164) by position, vt+0x18 radius and vt+0x10 velocity: the player
            // and the opponents (0x51B860: the car bound's radius, 1 without one; 0x51B848: the body's velocity), the
            // traffic cars (pool +0x270; 0x22AB50: the body's velocity) and the train segments (their half length).
            let mut objects: Vec<(Vec3, f32, Vec3)> = Vec::new();
            let mut player = None;
            if let Some(w) = &self.world {
                for c in self.car.iter().chain(self.opponents.iter().map(|o| &o.car)) {
                    let b = &w.physics.bodies[c.chassis];
                    objects.push((b.translation(), c.bound_extents().map_or(1.0, |e| e.2), b.linvel()));
                }
                player = self.car.as_ref().map(|c| w.physics.bodies[c.chassis].translation());
            }
            if let Some(t) = &self.traffic {
                objects.extend(t.grid_objects().into_iter().map(|(t, v)| (t.position, t.radius, v)));
            }
            if let Some(tr) = &self.trains {
                objects.extend(tr.grid_objects().into_iter().map(|(t, v)| (t.position, t.radius, v)));
            }
            // The level's prop objects for the walkers' obstacle table: the city's, then the race's.
            let mut props: Vec<Option<(Vec3, f32)>> = Vec::new();
            if let Some(w) = &self.world {
                for set in [&self.props, &self.race_props].into_iter().flatten() {
                    props.extend(set.ped_obstacles(w));
                }
            }
            let camera = self.camera_matrices(1.0).2;
            let grid = self.city.city_bounds.map_or((0.0, 0.0), avoid::grid_origin);
            // A Transformed slot's root position (channels 0..2) at a frame, for the root motion (FUN_004634F8).
            let root = |group: usize, slot: usize, f: usize| {
                let c = assets.and_then(|a| a.clip(group, slot)).filter(|c| c.transformed)?;
                let v = c.frames.get(f)?;
                (3 <= v.len()).then(|| Vec3::new(v[0], v[1], v[2]))
            };
            // The threat records (FUN_00464040): the players' cars (the car and the local split-screen opponents) by the
            // instance position, the body velocity, the z row, the speed (+0xB0) and the steer (+0x6C: each pad's steer).
            let mut threats = Vec::new();
            if let Some(w) = &self.world {
                // +0x39: the racer's finished flag.
                // +0x3B: the Zone ability active (only the player's car has a gauge here).
                let done = self.race.as_ref().is_some_and(|r| r.0.racer.finished.is_some());
                let zone = self.ability.as_ref().is_some_and(|g| g.kind == ability::Kind::Zone && g.state == 3);
                let pads = &self.local_controls;
                let locals = self.opponents.iter().filter_map(|o| o.local.map(|s| (&o.car, pads.get(s.wrapping_sub(1)).map_or(0.0, |c| c.steer), false, o.progress.racer.finished.is_some())));
                for (c, steer, zone, finished) in self.car.iter().map(|c| (c, controls.steer, zone, done)).chain(locals) {
                    let b = &w.physics.bodies[c.chassis];
                    threats.push(peds::Threat::new(b.translation(), b.linvel(), *b.rotation() * Vec3::Z, c.speed(w), steer, c.wheel_count() == 2, zone, c.sim.as_ref().is_some_and(|s| s.trans.gear == 0), finished));
                }
            }
            // FUN_0045EF30's level probe: a 0.1 m sphere swept from → to through the object lists 0x0B (FUN_004E03B8: list
            // i is bit i, so 0 static, 1 active and 3 the state-3 records) with type mask 0x100 (FUN_004E4ED0: the
            // object definition's +0x10 type flags): props (0x402 / 0x2), cars (0xC) and traffic (0x281) lack it, and the
            // level geometry carries it (the ground probe, mask 0x100 on the static list, finds the ground), so only the
            // city collision mesh counts (GU-118: no other 0x100 object known). The hit is the sphere's centre there. A hit on a surface whose material (FUN_004DEFE8) has elasticity (+0x2C) ≤ 0.01 with the
            // contact normal's y (+0x14) ≥ 0.001 does not count: the collider's restitution is its material's
            // elasticity, and the pipeline casts the ball as shape 2, so normal1 is the surface's (world) normal.
            let physics = self.world.as_ref().map(|w| &w.physics);
            let ray = |from: Vec3, to: Vec3| -> Option<Vec3> {
                let motion = to - from;
                let ball = rapier3d::parry::shape::Ball::new(0.1);
                let options = rapier3d::parry::query::ShapeCastOptions { max_time_of_impact: 1.0, stop_at_penetration: true, ..Default::default() };
                let ph = physics?;
                let filter = rapier3d::prelude::QueryFilter::default().groups(vehicle::groups(rapier3d::prelude::Group::ALL, vehicle::GROUP_CITY));
                let (h, hit) = ph.cast_shape(&rapier3d::prelude::Pose::from_translation(from), motion, &ball, options, filter)?;
                let soft = ph.colliders.get(h).is_some_and(|c| c.restitution() <= 0.01);
                (!(soft && 0.001 <= hit.normal1.y)).then(|| from + motion * hit.time_of_impact)
            };
            // FUN_0045F0A0, the world ray query (vt+0x60, list mask 1: the static list; type mask 0x100: the city mesh).
            let ground = |from: Vec3, to: Vec3| -> Option<Vec3> {
                let d = to - from;
                let len = d.length();
                (0.0 < len).then_some(())?;
                let city = rapier3d::prelude::QueryFilter::default().groups(vehicle::groups(rapier3d::prelude::Group::ALL, vehicle::GROUP_CITY));
                let hit = physics?.cast_ray(&rapier3d::prelude::Ray::new(from, d / len), len, true, city)?;
                Some(from + d / len * hit.1)
            };
            // A slot's clip record: the lateral flag (+10) and the clip's +4 length, the root's 3-D travel first → last
            // frame (0 for an untransformed clip; matches every packed clip's value).
            let clip = |group: usize, slot: usize| -> (bool, f32) {
                let Some(c) = assets.and_then(|a| a.clip(group, slot)) else { return (false, 0.0) };
                let travel = match (c.frames.first(), c.frames.last()) {
                    (Some(a), Some(b)) if c.transformed && 3 <= a.len() && 3 <= b.len() => Vec3::new(b[0] - a[0], b[1] - a[1], b[2] - a[2]).length(),
                    _ => 0.0,
                };
                (c.lateral, travel)
            };
            let senses = peds::Senses { threats: &threats, ray: &ray, ground: &ground, clip: &clip };
            if let Some(p) = &mut self.peds {
                p.update(dt, &zones, grid, &objects, camera, player, &props, &senses, &mut rand, &frames, &root);
                // Event 0x24 reads player 0's car speed (+0xB0) when it is handled (FUN_001BA158).
                let speed = match (&self.world, &self.car) {
                    (Some(w), Some(c)) => c.speed(w),
                    _ => 0.0,
                };
                self.ped_speech.extend(p.speech.drain(..).map(|female| (female, speed)));
            }
        }
        if let Some(d) = &mut self.debris {
            // The player car drives the range test and kicks debris up; without one, the fly camera's position.
            let cars: Vec<debris::Car> = match (&self.world, &self.car) {
                (Some(w), Some(c)) => vec![debris::Car { position: w.physics.bodies[c.chassis].translation(), speed: c.speed(w) }],
                _ => Vec::new(),
            };
            let player = cars.first().map(|c| c.position).unwrap_or(self.fly.position);
            // FUN_00531710: the rail's sphere (midpoint, half length) must touch the view frustum (here the engine's
            // last view-projection, GU-26) and pass the occluder test FUN_0039E8E0 (the last view's occluders).
            let vp = self.last_view_proj;
            let occ = &self.occluder_view;
            d.update(dt, player, &cars, |c, r| vp.is_none_or(|m| sphere_in_frustum(&m, c, r)) && !occ.occluded(c, r), &mut self.debris_rand);
        }
        lap(0, &mut self.profile);
        // The eye (DAT_70000640) for the traffic contact sparks' range test (FUN_001D4628).
        let eye = self.camera_matrices(1.0).2;
        let (Some(world), Some(car)) = (&mut self.world, &mut self.car) else { return };
        // The fixed-step physics (E-04) takes the step before the 1/65535 quantisation, so a 60 Hz frame (1092/65535 s
        // quantised, a hair under the step) still gives one physics step.
        self.accumulator = (self.accumulator + physics_dt).min(0.25);
        // Shift presses wait for the next simulation step, so none is lost on frames without one.
        self.pending_shift.0 |= controls.shift_up;
        self.pending_shift.1 |= controls.shift_down;
        let mut step_controls = Controls { shift_up: self.pending_shift.0, shift_down: self.pending_shift.1, ..controls };
        // The controller's hydraulics switch (FUN_0050CDB0 / FUN_0050E3F8, once a frame).
        car.hydraulics_controls(controls.hydraulics, controls.wheels);
        // The calipers show on the player's car outside the POV camera (index 0 clears car +0x13C; the wipeout
        // camera's cut sets it).
        car.show_brakes = self.cam_index != 0 || self.chase.as_ref().is_some_and(|c| c.wipeout);
        if self.accumulator >= PHYSICS_DT {
            self.pending_shift = (false, false);
        }
        while self.accumulator >= PHYSICS_DT {
            let body = &world.physics.bodies[car.chassis];
            self.prev_pose = Some((body.translation(), *body.rotation()));
            self.trigger_prev = std::iter::once(body.translation()).chain(self.opponents.iter().map(|o| world.physics.bodies[o.car.chassis].translation())).collect();
            self.prev_cam = self.chase.as_ref().map(|c| (c.render_position, c.forward()));
            // The cars this one may draft (FUN_002E0B20): the others with a slipstream turbo tune whose arcade controller
            // is not leaning (+0x12 = 0); two-wheelers are excluded, and the port has none.
            let (leader_ids, leaders): (Vec<usize>, Vec<carsim::slipstream::Leader>) = self
                .opponents
                .iter()
                .enumerate()
                .filter(|(_, o)| o.car.arcade.as_ref().is_none_or(|a| a.lean_state == 0))
                .filter_map(|(i, o)| {
                    let tune = &o.car.slipstream.as_ref()?.tune;
                    let b = &world.physics.bodies[o.car.chassis];
                    Some((i, carsim::slipstream::Leader { position: b.translation(), rotation: *b.rotation(), speed: o.car.sim.as_ref().map_or(0.0, |s| s.speed), tune }))
                })
                .unzip();
            car.hydraulics_step(PHYSICS_DT);
            let drafted = car.nitro_step(world, step_controls.nitro, PHYSICS_DT, &leaders);
            // The best leader's trail takes the factor (its slipstream +0x3C → +0x828); the player keeps the leader
            // (+0x48) for the trail's visibility.
            self.player_leader = drafted.map(|(i, _)| leader_ids[i]);
            if let Some((i, f)) = drafted
                && let Some(s) = &mut self.opponents[leader_ids[i]].car.slipstream
            {
                s.trail.target = f;
            }
            car.update(world, step_controls, PHYSICS_DT);
            // The opponents (FUN_00402248): held (FUN_004031D0) while the race is in its pre-race / countdown states
            // (2 / 3) until the race clock passes the racer's start time (+0x7C: the record's `UseEarlyStart`, 0 = the
            // go), driven by the AI after.
            let hold_clock = self.race.as_ref().and_then(|(_, c)| (c.state == 2 || c.state == 3).then_some(c.time));
            if !self.opponents.is_empty() {
                self.pre_race_audio = Some(self.opponents.iter().any(|o| hold_clock.is_some_and(|t| t <= o.start_time)));
            }
            // FUN_003DC158: each racer's lead = the nearest unfinished player's distance remaining (FUN_003F5870) minus
            // its own, then the race's place offsets (+0x744 / +0x764: zero unless the difficulty preset FUN_003F6018 wrote
            // them, `difficulty`).
            let player_remaining = match &mut self.race {
                Some((p, _)) if p.racer.finished.is_none() => {
                    let l = p.lap_length();
                    Some(p.update_remaining(l))
                }
                _ => None,
            };
            let time = self.race.as_ref().map_or(0.0, |(_, c)| c.time);
            let player_pos = world.physics.bodies[car.chassis].translation();
            // The player's traffic view (the player update at 0x512274..0x5122C0): its circles' centre.
            let bubble = traffic::view_centre(player_pos, *world.physics.bodies[car.chassis].rotation() * -Vec3::Z, Some(car.speed(world).abs()));
            // The object grid's members this step (DAT_0061B164): the player (type 0), the opponents (type 1, vtable
            // 0x630EE8), the traffic cars
            // (type 2) and the train carriages (type 5). The grid's origin comes
            // from the city bounds (FUN_004FEB48, `avoid::grid_origin`).
            let avoid_grid = {
                let ob = |c: &Car, kind: u8| {
                    let m = c.pose(world);
                    let (half_width, half_length, radius) = c.bound_extents().unwrap_or((0.0, 0.0, 1.0));
                    avoid::Obstacle { pos: m.w_axis.truncate(), z_row: m.z_axis.truncate(), vel: world.physics.bodies[c.chassis].linvel(), half_width, half_length, radius, kind, trailer: None }
                };
                let mut objects = vec![(None, ob(car, 0))];
                objects.extend(self.opponents.iter().map(|o| (Some(o.id), ob(&o.car, 1))));
                if let Some(t) = &self.traffic {
                    objects.extend(t.grid_objects().into_iter().zip(t.grid_trailers()).map(|((t, vel), trailer)| (None, avoid::Obstacle { pos: t.position, z_row: -t.forward, vel, half_width: t.half_width, half_length: t.half_length, radius: t.radius, kind: 2, trailer })));
                }
                if let Some(tr) = &self.trains {
                    objects.extend(tr.grid_objects().into_iter().map(|(t, vel)| (None, avoid::Obstacle { pos: t.position, z_row: -t.forward, vel, half_width: t.half_width, half_length: t.half_length, radius: t.radius, kind: 5, trailer: None })));
                }
                AvoidGrid { origin: self.city.city_bounds.map_or((0.0, 0.0), avoid::grid_origin), objects }
            };
            // The cars an opponent may draft (FUN_002E0B20): the player and the other opponents with a slipstream turbo
            // whose arcade controller is not leaning.
            let draftable: Vec<(Option<usize>, Vec3, glam::Quat, f32, carsim::slipstream::SlipTune)> = std::iter::once((None, &*car))
                .chain(self.opponents.iter().map(|o| (Some(o.id), &o.car)))
                .filter(|(_, c)| c.arcade.as_ref().is_none_or(|a| a.lean_state == 0))
                .filter_map(|(id, c)| {
                    let t = c.slipstream.as_ref()?.tune.clone();
                    let b = &world.physics.bodies[c.chassis];
                    Some((id, b.translation(), *b.rotation(), c.sim.as_ref().map_or(0.0, |s| s.speed), t))
                })
                .collect();
            let mut trail_hits: Vec<(Option<usize>, f32)> = Vec::new();
            // The cars a cop watches and chases (FUN_00412538): the player (busy while car +0x15C holds a mode: the
            // start line, the finish, the wreck) and the AI racers (cop records have racer +0x84 = 3, which the watch skips). No powerups
            // are ported, so nobody is in Stealth.
            // The car's vt+0x34 (0x5BE2E0): car +0x15C == 0, no car mode (start line, finish, wreck). The watch takes
            // only such cars, and the pursuit helpers FUN_004014A0 / FUN_00400F98 / FUN_00412BC0 count only cops in it.
            let free = |c: &Car| c.free();
            let cop_cars: Vec<cop::Candidate> = {
                let cand = |id: cop::TargetId, c: &Car| {
                    let m = c.pose(world);
                    cop::Candidate { id, pos: m.w_axis.truncate(), vel: world.physics.bodies[c.chassis].linvel(), z_row: m.z_axis.truncate(), busy: !free(c), stealth: false, live: free(c) }
                };
                std::iter::once(cand(cop::TargetId::Player, car)).chain(self.opponents.iter().filter(|o| !o.cop).map(|o| cand(cop::TargetId::Racer(o.id), &o.car))).collect()
            };
            // The cop list (0x7141E8, creation order) as the pursuit helpers see it, kept current as each cop steps.
            let view = |a: &cop::CopAi, c: &Car| cop::CopView { state: a.state, target: a.target, running: free(c) };
            let mut cop_views: Vec<cop::CopView> = self.opponents.iter().filter_map(|o| o.cop_ai.as_ref().map(|a| view(a, &o.car))).collect();
            let mut cop_index = 0;
            // The hookman cars' update (path vt+0x44 FUN_003FDDD8) sees the player (car +0x15C bit 1: the wreck, the
            // one FUN_002DD890(car, 2), from FUN_002D49D8; +0x13E the headlights as the light update writes them) and
            // FUN_003E97A0, kept current as each car updates.
            // FUN_002DF9A0 from last step's hookman update (the flash, the follower lost): the ability locks again.
            if std::mem::take(&mut self.relock) {
                if let Some((_, u, p)) = &self.career {
                    car.locks = career::player_locks(u, p, self.locks_race_kind);
                }
            }
            let hook_player = hookman::Player {
                pos: player_pos,
                held: car.wreck.is_some(),
                done: self.player_won,
                headlights: controls.headlights && car.finish_steer.is_none() && car.wreck.is_none() && car.wipeout.is_none(),
            };
            // FUN_003FDDD8's contact test walks the cop list (0x7141E8, count DAT_00618B50): the cop cars' positions.
            let hook_cops: Vec<Vec3> = self.opponents.iter().filter(|o| o.cop_ai.is_some()).map(|o| o.car.pose(world).w_axis.truncate()).collect();
            let hook_views: Vec<hookman::CarView> = self.opponents.iter().filter_map(|o| o.hook.as_ref().map(|h| hookman::CarView::of(h, false))).collect();
            let mut hook_busy = self.hookmen.busy(&hook_views);
            // Each opponent's slot in the cop list (None for racers).
            let cop_slot: Vec<Option<usize>> = {
                let mut n = 0;
                self.opponents.iter().map(|o| o.cop_ai.as_ref().map(|_| { n += 1; n - 1 })).collect()
            };
            // FUN_00412CA0's inputs: the player and the race's vt+0xF0 point for it — in the checkpoint races
            // (FUN_003F40C8) its next checkpoint, the last once it has finished; autocross (21, FUN_003F2B50) none.
            let cop_players = [(player_pos, car.pose(world).z_axis.truncate())];
            // The race class (FUN_003E9E30) decides vt+0xF0: the checkpoint classes (types 4..9, 16, 18, 22;
            // FUN_003F40C8, frenzy through FUN_003F84F0) give the next checkpoint; roam / hookman_cruise / follow
            // (FUN_003DEF50) and autocross (FUN_003F2B50) none. Destroy (17, FUN_003E0808): the nearest racer to player
            // 0 by squared 3-D distance (below FLT_MAX, strictly) among those whose race +0x1300 byte is clear and not
            // in Stealth (powerup 4), over the racer list DAT_00618B68 +8 whose entry 0 is player 0 itself, at
            // distance 0: with one player the point is the player's own position (destroy's eliminations, which set
            // +0x1300, are not ported, G-02). The unported classes' points (find_hook, capture_the_flag / trial /
            // bomb_tag, tag, paint) go with those classes (G-02).
            let cop_destination = self.race.as_ref().and_then(|(p, c)| {
                if c.race_type == 17 {
                    return Some(player_pos);
                }
                let n = p.checkpoints.len();
                if n == 0 || !matches!(c.race_type, 4..=9 | 16 | 18 | 22) {
                    return None;
                }
                let k = match (p.racer.finished, p.racer.next) {
                    (None, Some(k)) => k % n,
                    _ => n - 1,
                };
                Some(p.checkpoints[k].position)
            });
            let cop_world = cop::CopWorld { players: &cop_players, destination: cop_destination, immune: &self.cop_immune };
            // The racers' reactions see the local player (DAT_0061B1E0: its matrix and velocity) and share the last ram's
            // clock (DAT_00618BFC).
            // The reactions skip a player in Stealth (FUN_002DB4A0 == 4).
            let mut ram = {
                let m = car.pose(world);
                let hidden = self.holders.first().is_some_and(|h| h.active_kind() == powerups::STEALTH);
                ((!hidden).then(|| cop::Target { pos: m.w_axis.truncate(), vel: world.physics.bodies[car.chassis].linvel(), z_row: m.z_axis.truncate() }), self.last_ram)
            };
            // The triggers the opponents' laps and give-up resets prepare again (FUN_005A6348 / FUN_005A63F8).
            let mut rearmed = Vec::new();
            let mut local_done = false;
            for k in 0..self.opponents.len() {
                let (before, rest) = self.opponents.split_at_mut(k);
                let (o, after) = rest.split_first_mut().expect("k < len");
                // A local player (M-01): its pad's controls through the player's own path — the start line while
                // the race clock is before the go (as the player's car +0x15C), the checkpoint tests, hydraulics,
                // nitro / slipstream and the car update — instead of the AI.
                if let Some(slot) = o.local {
                    let c = self.local_controls.get(slot - 1).copied().unwrap_or_default();
                    if let Some((_, clock)) = &self.race {
                        o.car.start_line = (clock.state < 4).then_some(clock.time);
                    }
                    let at = o.car.pose(world).w_axis.truncate();
                    o.progress.racer.trip = o.trip.map_or(0.0, |t| t.distance);
                    let passed = o.progress.update(time, at);
                    if passed.iter().any(|e| matches!(e, race::Event::Lap(_) | race::Event::Finished(_))) {
                        if let Some(t) = &mut self.triggers {
                            t.lap(k as i32, o.progress.racer.laps_left, &mut engine_sound::Lcg::default(), &mut rearmed);
                        }
                        // FUN_003F8980 for this player (Last Man Out).
                        if let (Some(m), false) = (&mut self.last_man, o.progress.racer.eliminated) {
                            m.lap = true;
                        }
                    }
                    // FUN_003F4B40: its time bonuses queue splash 8 on its HUD.
                    for e in &passed {
                        if let (race::Event::TimeBonus { seconds, global }, Some(q)) = (e, self.local_splashes.get_mut(slot - 1)) {
                            let text = if *global { format!("+{seconds}") } else { format!("{seconds}") };
                            q.push(hud::SplashEvent { index: 8, at: self.clock, text });
                        }
                    }
                    // FUN_003F4D10 for this player: its result splash (won: no other racer finished first), and its
                    // car's finish mode (+0x17C = the steering's sign).
                    if let Some(e) = passed.iter().find(|e| matches!(e, race::Event::Finished(_) | race::Event::TimeOut)) {
                        // (An eliminated racer is marked finished but not counted: race +0x12C4 counts lap-handler
                        // finishes.)
                        let others = before.iter().chain(after.iter()).filter(|r| r.progress.racer.finished.is_some() && !r.progress.racer.eliminated).count()
                            + usize::from(self.race.as_ref().is_some_and(|(p, _)| p.racer.finished.is_some() && !p.racer.eliminated));
                        let won = o.progress.won.unwrap_or_else(|| matches!(e, race::Event::Finished(_)) && o.progress.base_won(others));
                        o.won = won;
                        let place = self.places.get(k + 1).copied().unwrap_or(1);
                        let (index, text) = finish_splash(&self.strings, &o.progress, won, matches!(e, race::Event::TimeOut), place);
                        if let (true, Some(q)) = (index != 0, self.local_splashes.get_mut(slot - 1)) {
                            q.push(hud::SplashEvent { index, at: self.clock, text });
                        }
                        let steer = o.car.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                        o.car.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
                        local_done = true;
                    }
                    o.car.hydraulics_controls(c.hydraulics, c.wheels);
                    o.car.hydraulics_step(PHYSICS_DT);
                    let leaders: Vec<carsim::slipstream::Leader> = draftable
                        .iter()
                        .filter(|(id, ..)| *id != Some(o.id))
                        .map(|(_, p, r, v, t)| carsim::slipstream::Leader { position: *p, rotation: *r, speed: *v, tune: t })
                        .collect();
                    if let Some((i, f)) = o.car.nitro_step(world, c.nitro, PHYSICS_DT, &leaders) {
                        trail_hits.push((draftable.iter().filter(|(id, ..)| *id != Some(o.id)).nth(i).and_then(|d| d.0), f));
                    }
                    o.car.update(world, c, PHYSICS_DT);
                    continue;
                }
                let held = hold_clock.is_some_and(|t| t <= o.start_time);
                // The AI checkpoint tests (FUN_003F4590 / FUN_003F47D8) at the car's matrix position.
                let at = o.car.pose(world).w_axis.truncate();
                let passed = o.progress.update(time, at);
                // FUN_003F3878 (each lap and the finish) → FUN_005A6348 with the laps left after it.
                if passed.iter().any(|e| matches!(e, race::Event::Lap(_) | race::Event::Finished(_))) {
                    if let Some(t) = &mut self.triggers {
                        t.lap(k as i32, o.progress.racer.laps_left, &mut engine_sound::Lcg::default(), &mut rearmed);
                    }
                    // Last Man Out's FUN_003F8A00: an active opponent's lap or finish sets the lap flag.
                    if let (Some(m), false) = (&mut self.last_man, o.progress.racer.eliminated || o.cop) {
                        m.lap = true;
                    }
                }
                let l = o.progress.lap_length();
                let mine = o.progress.update_remaining(l);
                // Path +0x20: d plus the race's behind offset (+0x764) when the player's place is ahead of the racer's,
                // else minus its ahead offset (+0x744), at n = clamp(|place difference|, 1, 8).
                let lead = player_remaining.map_or(f32::MAX, |p| p - mine);
                o.lead = lead;
                // FUN_003FB4B0 (after the rubber band): the penalty when outside the player's traffic bubble (view
                // circle 2, around the point 1.5 s of travel ahead of the player's car).
                o.traffic_penalty = match o.car.sim.as_ref() {
                    Some(s) => {
                        let (dx, dz) = (at.x - bubble.x, at.z - bubble.z);
                        let inside = dx * dx + dz * dz <= traffic::DESPAWN_RADIUS * traffic::DESPAWN_RADIUS;
                        o.rubber_band.outside_traffic(lead, o.car.speed(world), s.tune.trans.high, traffic::DESPAWN_RADIUS, inside)
                    }
                    None => 1.0,
                };
                let (mine_place, player_place) = (self.places.get(k + 1).copied().unwrap_or(1), self.places.first().copied().unwrap_or(1));
                let n = (mine_place - player_place).abs().clamp(1, 8) as usize;
                let lead = if player_place < mine_place { lead + self.lead_offsets.1[n - 1] } else { lead - self.lead_offsets.0[n - 1] };
                // FUN_00403450 step 1: below the kill height (the routing grid's min y, DAT_0061B170 +0x58 → +4, minus
                // 10) the path's vt+0x40 (the respawn) runs instead of the update (the car gets the held inputs here).
                let kill = self.ai_graph.as_ref().is_some_and(|g| at.y < g.routing.min.y - 10.0);
                // FUN_00403450: the recovery monitor (FUN_0040F3E8) runs each frame of the normal update; a race path
                // (type 3; a cop path is type 1) that gave up is reset in place (FUN_0040F760 → FUN_00403118), and a
                // running mode replaces the path frame (FUN_004033E0: the path's vt+0x44 / vt+0x14 / vt+0x48, the
                // cop's step included) with FUN_00403FE0's goal at speed 0.
                let (mut recovering, mut gave_up) = (false, false);
                if !held && !kill {
                    o.monitor(world, time, PHYSICS_DT);
                    gave_up = !o.cop && o.recovery.take_give_up();
                    recovering = !gave_up && o.recovery.mode != 0;
                }
                // A cop path's vt+0x44 (FUN_00411570) and its behaviour's goal; in state 7 it may set the body's
                // velocity (FUN_0057C108).
                let mut cop_drive = None;
                if let (Some(ai), false, false) = (&mut o.cop_ai, held || recovering, kill) {
                    let pose = o.car.pose(world);
                    let body = &world.physics.bodies[o.car.chassis];
                    let (half_width, half_length, _) = o.car.bound_extents().unwrap_or((0.0, 0.0, 1.0));
                    let me = cop::CopCar {
                        pos: at,
                        rot: glam::Mat3::from_mat4(pose),
                        vel: body.linvel(),
                        speed: body.linvel().length(),
                        steer: o.car.sim.as_ref().map_or(0.0, |s| s.inputs.steer),
                        width: half_width,
                        length: half_length,
                    };
                    // Racer +0x224 / +0x228: the grid objects near the car, with vt+0x14's radius and half width.
                    let near: Vec<cop::Neighbour> = avoid_grid
                        .objects
                        .iter()
                        .filter(|(id, _)| *id != Some(o.id))
                        .map(|(_, ob)| cop::Neighbour { pos: ob.pos, z_row: ob.z_row, extents: (ob.radius, ob.half_width), vel: ob.vel })
                        .collect();
                    // Both draw kinds step the shared simulation stream DAT_006D5550.
                    let next = || engine_sound::Lcg::default().next();
                    let (state, behaviour) = (ai.state, ai.behaviour);
                    let cop::CopStep { drive: d, velocity: v, backup, place, speech } = ai.step(self.ai_graph.as_ref(), &me, &cop_cars, &near, 1, PHYSICS_DT, &mut || next(), &mut || next() as f32 * (1.0 / 32768.0), &mut self.cop_wanted, &cop_views, cop_index, &cop_world);
                    cop_views[cop_index] = view(ai, &o.car);
                    self.speech_events.extend(speech.into_iter().map(|e| (e, 0)));
                    // FUN_00412B78 → FUN_00400E80, inside this cop's step: the other listed cops in order, not in state 1
                    // and within 1000 m of the target, are offered the record until 3 are on it.
                    if let Some((target, level)) = backup
                        && let Some(tpos) = cop_cars.iter().find(|c| c.id == target).map(|c| c.pos)
                    {
                        // Event 0x27 (`request_backup`) for a player target, its heli flag "no caller" (0).
                        if target == cop::TargetId::Player {
                            self.speech_events.push((cop::SPEECH_REQUEST_BACKUP, 0));
                        }
                        let mut on = 1;
                        for other in before.iter_mut().chain(after.iter_mut()) {
                            if cop::COPS_PER_TARGET <= on {
                                break;
                            }
                            let opos = other.car.pose(world).w_axis.truncate();
                            let live = free(&other.car);
                            let Some(a) = other.cop_ai.as_mut() else { continue };
                            if cop::backup_candidates(o.id, &[(other.id, a.state, opos)], tpos).is_empty() {
                                continue;
                            }
                            let had = a.target == Some(target);
                            if a.take_backup((target, level), live) {
                                on += 1;
                                // FUN_00412BC0: a cop taking a player target raises 0x28 (`responding_to_call` pending).
                                if !had && target == cop::TargetId::Player {
                                    self.speech_events.push((cop::SPEECH_RESPONDING, 1));
                                }
                                if let Some(slot) = cop_slot[other.id] {
                                    cop_views[slot] = view(a, &other.car);
                                }
                                log::info!("cop {} called as backup by cop {} on {target:?}", other.id, o.id);
                            }
                        }
                    }
                    if (time * 0.5).fract() < PHYSICS_DT * 0.5 {
                        log::debug!(target: "mc3::cop_trace", "cop {} t {time:.1} at ({:.0}, {:.0}) v {:.1} state {} behaviour {} drive {d:?} target {:?}", o.id, at.x, at.z, me.vel.length(), ai.state, ai.behaviour, cop_cars.iter().find(|c| Some(c.id) == ai.target).map(|c| (c.pos.x.round(), c.pos.z.round())));
                    }
                    if (state, behaviour) != (ai.state, ai.behaviour) {
                        log::info!("cop {} t {time:.1}: state {state} -> {}, behaviour {behaviour} -> {} (flags {:#x}), target {:?}", o.id, ai.state, ai.behaviour, ai.flags, ai.target);
                    }
                    if let Some(v) = v {
                        world.physics.bodies[o.car.chassis].set_linvel(v, true);
                    }
                    // FUN_003FC5B0: the relocated cop placed at the spot (FUN_002DD2B8), its velocity zero; the z row
                    // gives the heading (forward = −z).
                    if let Some((p, z)) = place {
                        o.car.place_on_ground(world, p, z.x.atan2(z.z));
                        log::info!("cop {} t {time:.1}: relocated to ({:.0}, {:.0})", o.id, p.x, p.z);
                    }
                    cop_drive = Some(d);
                }
                if o.cop_ai.is_some() {
                    cop_index += 1;
                }
                // A hookman car's path frame (vt+0x14 FUN_003FDD78, `hookman`): its behaviour's goal.
                if let (Some(h), false, false) = (&mut o.hook, held || recovering, kill) {
                    let pose = o.car.pose(world);
                    let body = &world.physics.bodies[o.car.chassis];
                    let (half_width, half_length, _) = o.car.bound_extents().unwrap_or((0.0, 0.0, 1.0));
                    let me = cop::CopCar {
                        pos: at,
                        rot: glam::Mat3::from_mat4(pose),
                        vel: body.linvel(),
                        speed: body.linvel().length(),
                        steer: o.car.sim.as_ref().map_or(0.0, |s| s.inputs.steer),
                        width: half_width,
                        length: half_length,
                    };
                    let near: Vec<cop::Neighbour> = avoid_grid
                        .objects
                        .iter()
                        .filter(|(id, _)| *id != Some(o.id))
                        .map(|(_, ob)| cop::Neighbour { pos: ob.pos, z_row: ob.z_row, extents: (ob.radius, ob.half_width), vel: ob.vel })
                        .collect();
                    let (state, behaviour) = (h.state, h.behaviour);
                    if h.update(self.ai_graph.as_ref(), at, me.rot, &[hook_player], &hook_cops, hook_busy, &mut self.hookmen.latch, PHYSICS_DT) {
                        hook_busy = true;
                    }
                    self.relock |= std::mem::take(&mut h.relock);
                    if (state, behaviour) != (h.state, h.behaviour) {
                        log::info!("hookman car {} t {time:.1}: state {state} -> {}, behaviour {behaviour} -> {}", o.id, h.state, h.behaviour);
                    }
                    let next = || engine_sound::Lcg::default().next();
                    cop_drive = Some(h.step(self.ai_graph.as_ref(), &me, &near, &mut || next() as f32 * (1.0 / 32768.0)));
                }
                // The AI's draws: the shared simulation stream DAT_006D5550 ((x >> 16) & 0x7FFF over 32768).
                let mut sim_rand = engine_sound::Lcg::default();
                let mut rand = || sim_rand.next01();
                // A finished racer keeps the normal update (FUN_00402248 has no finish test; the lap handler
                // FUN_003F3878's race vt+0x70, base FUN_005C7230 empty, class FUN_003F5568, changes no AI state).
                let ai = if kill {
                    None
                } else if gave_up {
                    o.give_up(world, self.ai_graph.as_ref(), &mut rand);
                    // FUN_00403118 → FUN_005A63F8 (its count goes to path +0x2C = charges − count, which nothing reads:
                    // race.md "Triggers", so it is not kept).
                    if let Some(t) = &mut self.triggers {
                        t.give_up(k as i32, &mut engine_sound::Lcg::default(), &mut rearmed);
                    }
                    // FUN_00403118 returns before FUN_004032A8: the car keeps the reset's cleared inputs.
                    Some(ai_driver::Output::default())
                } else if recovering {
                    o.recover(world, PHYSICS_DT)
                } else if held && (!o.cop || o.cop_ai.as_ref().is_some_and(|a| a.state < 2)) {
                    // FUN_004031D0 → the race path's vt+0x18 FUN_00414B28 → FUN_003FA660 (the racer's current
                    // behaviour is not the pre-race path, +0x184: path +0x14 is 0, GU-54); a cop path's vt+0x18
                    // FUN_004112F8 runs the same hold in states 0 / 1 (3 / 8 below).
                    o.hold_step(world, hold_clock.unwrap_or(time), PHYSICS_DT, &self.prerace_curves, &mut self.prerace_shared, &mut rand)
                } else if held && o.cop_ai.as_ref().is_some_and(|a| a.state == 3 || a.state == 8) {
                    let pose = o.car.pose(world);
                    let body = &world.physics.bodies[o.car.chassis];
                    let (half_width, half_length, _) = o.car.bound_extents().unwrap_or((0.0, 0.0, 1.0));
                    let me = cop::CopCar {
                        pos: at,
                        rot: glam::Mat3::from_mat4(pose),
                        vel: body.linvel(),
                        speed: body.linvel().length(),
                        steer: o.car.sim.as_ref().map_or(0.0, |s| s.inputs.steer),
                        width: half_width,
                        length: half_length,
                    };
                    let near: Vec<cop::Neighbour> = avoid_grid
                        .objects
                        .iter()
                        .filter(|(id, _)| *id != Some(o.id))
                        .map(|(_, ob)| cop::Neighbour { pos: ob.pos, z_row: ob.z_row, extents: (ob.radius, ob.half_width), vel: ob.vel })
                        .collect();
                    let next = || engine_sound::Lcg::default().next();
                    let ai = o.cop_ai.as_mut().expect("checked");
                    let d = ai.held_step(self.ai_graph.as_ref(), &me, &near, &mut || next(), &mut || next() as f32 * (1.0 / 32768.0));
                    o.held_cop_step(world, d, lead, PHYSICS_DT)
                } else if held {
                    // A held cop in state 9 (the pre-race path, behaviour 2) is not ported: it brakes.
                    None
                } else {
                    match cop_drive {
                        None if !o.cop => o.drive(world, &avoid_grid, self.ai_graph.as_ref(), time, &mut rand, lead, PHYSICS_DT, None, &mut ram),
                        Some(cop::CopDrive::Goal(g)) => o.drive(world, &avoid_grid, self.ai_graph.as_ref(), time, &mut rand, lead, PHYSICS_DT, Some(g), &mut ram),
                        Some(cop::CopDrive::Route) if o.hook.is_some() => {
                            // A hookman car's follow route (behaviour 1) or its point drive's planned route (5).
                            let planned = o.hook.as_mut().and_then(|h| h.route_mut().take());
                            o.route = planned;
                            let out = o.drive(world, &avoid_grid, self.ai_graph.as_ref(), time, &mut rand, lead, PHYSICS_DT, None, &mut ram);
                            if let Some(h) = &mut o.hook {
                                *h.route_mut() = o.route.take();
                            }
                            out
                        }
                        Some(cop::CopDrive::Route) => {
                            // Behaviour 5's waypoints come from the chase planner's route, driven like a race route.
                            let planned = o.cop_ai.as_mut().and_then(|a| a.planner.route.take());
                            o.route = planned;
                            let out = o.drive(world, &avoid_grid, self.ai_graph.as_ref(), time, &mut rand, lead, PHYSICS_DT, None, &mut ram);
                            if let Some(a) = &mut o.cop_ai {
                                a.planner.route = o.route.take();
                            }
                            out
                        }
                        // Behaviour 0 / FUN_003FB670: the goal is the car itself at speed 0 (the brakes held).
                        _ => None,
                    }
                };
                // FUN_0040E2B8 / FUN_004193F0: a stalled racer out of the players' sight respawns on its route, the
                // ground found from 100 m down to −30 m and the car set 1 m above it, placed by FUN_002DD2B8
                // (`Car::place_on_ground`).
                // The stall test runs in the race route's running test (vt+0x1C FUN_0040E178 → FUN_0040E2B8), part of the
                // path frame a recovery skips.
                if !held && !recovering && !gave_up && !o.ramming {
                    let sp = if kill { o.route.as_ref().and_then(|r| r.respawn_point()) } else { o.route.as_mut().and_then(|r| r.respawn_check(at, &[player_pos], time)) };
                    if let Some(sp) = sp {
                        // The waypoint's y is 0 when the ray from 100 m down to −30 m finds no ground. FUN_003FC5B0 places
                        // the car and sets its velocity (zero); the AI driver keeps its state.
                        {
                            let y = world.ground_hit(sp.x, sp.z, 100.0).filter(|(y, _)| -30.0 <= *y).map_or(0.0, |(y, _)| y);
                            let heading = if sp.dir == [0.0, 0.0] { 0.0 } else { (-sp.dir[0]).atan2(-sp.dir[1]) };
                            o.car.place_on_ground(world, Vec3::new(sp.x, y + 1.0, sp.z), heading);
                            log::info!("opponent respawned at ({:.0}, {:.0}) t {time:.1} from ({:.0}, {:.0})", sp.x, sp.z, at.x, at.z);
                        }
                    }
                }
                let c = match ai {
                    Some(out) => Controls { ai: Some(out), ..Default::default() },
                    // A held cop, or no goal: the brakes on through the AI inputs (the player's brake input would
                    // select reverse, FUN_0050EC10; GU-54).
                    None => Controls { ai: Some(ai_driver::Output { brake: 1.0, handbrake: 1.0, ..Default::default() }), ..Default::default() },
                };
                // The AI driver update's FUN_00417218: the pre-race wiggle (driver +0x11D = path +0x15D) runs the
                // hydraulics' demo modes; then the car update's FUN_002D9800 and the owner's FUN_002D9B78.
                o.car.ai_hydraulics(o.hold.wiggle);
                o.car.hydraulics_step(PHYSICS_DT);
                // The slipstream turbo's update (FUN_002E0CA8; the opponent fires it from its AI step above).
                let leaders: Vec<carsim::slipstream::Leader> = draftable
                    .iter()
                    .filter(|(id, ..)| *id != Some(o.id))
                    .map(|(_, p, r, v, t)| carsim::slipstream::Leader { position: *p, rotation: *r, speed: *v, tune: t })
                    .collect();
                if let Some((i, f)) = o.car.nitro_step(world, false, PHYSICS_DT, &leaders) {
                    trail_hits.push((draftable.iter().filter(|(id, ..)| *id != Some(o.id)).nth(i).and_then(|d| d.0), f));
                }
                o.car.update(world, c, PHYSICS_DT);
            }
            for a in rearmed {
                match a {
                    triggers::Action::Racer { .. } | triggers::Action::RacerPrepare(_) => racer_action(&mut self.opponents, a),
                    triggers::Action::Train { record, fire } => train_action(&mut self.trains, &self.race_trains, record, fire),
                    _ => {
                        if let Some(traffic) = &mut self.traffic {
                            traffic.ambient_action(a);
                        }
                    }
                }
            }
            self.last_ram = ram.1;
            Self::ai_powerups(world, Some(&*car), &mut self.opponents, &mut self.held, &mut self.holders, &self.powerup_tunes, &mut self.pending_powerup_fx, time, PHYSICS_DT);
            // A local player finishing last ends the race (state 6) when the player has finished too.
            if local_done
                && !self.replaying
                && let Some((p, clock)) = &mut self.race
                && clock.state < 6
                && (p.racer.finished.is_some() || p.racer.timed_out)
                && self.opponents.iter().filter(|o| o.local.is_some()).all(|o| o.progress.racer.finished.is_some() || o.progress.racer.timed_out)
            {
                clock.finish();
            }
            // Last Man Out's race update FUN_003F86D8: after the base update, FUN_003F8A50 when the lap flag is set.
            if let Some(m) = &mut self.last_man
                && let Some((p, clock)) = &mut self.race
                && std::mem::take(&mut m.lap)
            {
                // The racer list +0x5BC: the player, then the opponents (cop records are not racers).
                let ids: Vec<Option<usize>> = std::iter::once(None).chain(self.opponents.iter().enumerate().filter(|(_, o)| !o.cop).map(|(k, _)| Some(k))).collect();
                let racer = |id: &Option<usize>| match id {
                    None => &p.racer,
                    Some(k) => &self.opponents[*k].progress.racer,
                };
                let mut entries: Vec<lastman::Entry> = ids.iter().map(|id| lastman::Entry { active: !racer(id).eliminated, laps_left: racer(id).laps_left }).collect();
                let out = lastman::eliminate(&mut entries);
                for (id, e) in ids.iter().zip(&entries).filter(|(_, e)| e.active) {
                    match id {
                        None => p.racer.laps_left = e.laps_left,
                        Some(k) => self.opponents[*k].progress.racer.laps_left = e.laps_left,
                    }
                }
                for i in out {
                    let id = ids[i];
                    let (name, local) = match id {
                        None => (self.player_name.clone(), Some(0)),
                        Some(k) => (self.opponents[k].name.clone(), self.opponents[k].local),
                    };
                    // FUN_003F8BA0: every other local player gets splash 27 with `Opponent Eliminated` (`%s
                    // Eliminated`) formatted with the racer's name (its record's vt+0x18).
                    let text = self.strings.get("Opponent Eliminated").replacen("%s", &name, 1);
                    if local != Some(0) {
                        self.splashes.push(hud::SplashEvent { index: 27, at: self.clock, text: text.clone() });
                    }
                    for (slot, q) in self.local_splashes.iter_mut().enumerate() {
                        if local != Some(slot + 1) {
                            q.push(hud::SplashEvent { index: 27, at: self.clock, text: text.clone() });
                        }
                    }
                    log::info!("last man out {:.1} s: racer {i} ({}) eliminated", clock.time, if name.is_empty() { "a player" } else { &name });
                    // The record: +3 = 0, +0 = 0, +2 = 1, +0x0C = the race clock, then finished (+0 = 1).
                    let chassis = match id {
                        None => {
                            p.eliminate(clock.time);
                            car.chassis
                        }
                        Some(k) => {
                            self.opponents[k].progress.eliminate(clock.time);
                            self.opponents[k].car.chassis
                        }
                    };
                    if let Some(slot) = local {
                        // A local player (vt+0x10 ≠ 0): +0x5D = 0 and the finish vt+0x6C (FUN_003F4D10 on one machine):
                        // splash 27 `hud_lose_on_elimination` on its HUD, its car in the finish mode (FUN_0051B918(4)),
                        // its ability component reset (FUN_00510200).
                        let lose = hud::SplashEvent { index: 27, at: self.clock, text: self.strings.get("hud_lose_on_elimination").to_owned() };
                        let c = match id {
                            None => {
                                self.splashes.push(lose);
                                if let Some(g) = &mut self.ability {
                                    g.reset();
                                }
                                &mut *car
                            }
                            Some(k) => {
                                if let Some(q) = self.local_splashes.get_mut(slot - 1) {
                                    q.push(lose);
                                }
                                &mut self.opponents[k].car
                            }
                        };
                        let steer = c.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                        c.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
                        // Every local player out (racer +0 set) on one machine: race state 6, and no ghosting.
                        let all_out = p.racer.finished.is_some() && self.opponents.iter().filter(|o| o.local.is_some()).all(|o| o.progress.racer.finished.is_some());
                        if all_out {
                            if clock.state < 6 {
                                clock.finish();
                            }
                            continue;
                        }
                    } else {
                        // An AI racer: the finish mode FUN_002DD890(car, 4) (+0x17C = the steering's sign), then race
                        // vt+0x70 (FUN_003F5568: no message with Last Man Out on).
                        let c = &mut self.opponents[id.expect("an AI racer is an opponent")].car;
                        let steer = c.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                        c.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
                    }
                    // FUN_003F8E98: the holder reset FUN_002DADE8 (car +0x44 set: every racer's) empties the held
                    // powerup, then the car becomes a ghost (FUN_002F3860, groups 0x800, +0x139 = 0); one racer fewer in.
                    let k = id.map_or(0, |k| k + 1);
                    if let (Some(held), Some(h)) = (self.held.get_mut(k), self.holders.get_mut(k)) {
                        let mut fx = Vec::new();
                        powerups::reset(k, held, h, &self.powerup_tunes, &mut fx);
                        // A Stealth ending here leaves the car a ghost: FUN_002F3860 follows at once.
                        for f in fx {
                            if let powerups::Fx::End { kind: powerups::STEALTH, .. } = f {
                                if let Some(g) = self.stealth_groups.get_mut(k) {
                                    *g = None;
                                }
                            } else {
                                self.pending_powerup_fx.push(f);
                            }
                        }
                    }
                    props::set_groups(world, chassis, vehicle::ghost_groups());
                    // FUN_002F3860 also sets the cloaked draw (+0x281).
                    let c = match id {
                        None => &mut *car,
                        Some(k) => &mut self.opponents[k].car,
                    };
                    c.ghost = true;
                    c.cloaked = true;
                    m.racers_in -= 1;
                }
            }
            for (id, f) in trail_hits {
                let target = match id {
                    None => car.slipstream.as_mut(),
                    Some(k) => self.opponents.get_mut(k).and_then(|o| o.car.slipstream.as_mut()),
                };
                if let Some(s) = target {
                    s.trail.target = f;
                }
            }
            // The race update FUN_003F32C0 ranks the racers (FUN_003DBD20) after the race step.
            if let Some((p, _)) = &self.race {
                self.places = if race::ranks_by_score(p.race_type) {
                    // The score +0x40: the player's is frenzy's (vt+0xB8 FUN_003DD030, from the per-player pass
                    // counter); nothing writes an AI racer's in the ported classes, so theirs stay 0.
                    let mine = self.frenzy.as_ref().map_or(0, |f| f.score);
                    let scores: Vec<i32> = std::iter::once(mine).chain(self.opponents.iter().filter(|o| !o.cop).map(|_| 0)).collect();
                    let mut it = race::rank_by_score(&scores).into_iter();
                    let mut places = vec![it.next().unwrap_or(1)];
                    places.extend(self.opponents.iter().map(|o| if o.cop { 0 } else { it.next().unwrap_or(0) }));
                    places
                } else {
                    let entries: Vec<race::RankEntry> = std::iter::once(race::RankEntry::of(p)).chain(self.opponents.iter().filter(|o| !o.cop).map(|o| race::RankEntry::of(&o.progress))).collect();
                    // Cop records are not racers (FUN_003D8A88 leaves out the cop cars): they keep place 0.
                    let ranked = race::rank(&entries);
                    let mut it = ranked.into_iter();
                    let mut places = vec![it.next().unwrap_or(1)];
                    places.extend(self.opponents.iter().map(|o| if o.cop { 0 } else { it.next().unwrap_or(0) }));
                    places
                };
            }
            lap(1, &mut self.profile);
            // A shift press acts on one simulation step only (the game's edge test runs once per frame).
            step_controls.shift_up = false;
            step_controls.shift_down = false;
            let v_before = world.physics.bodies[car.chassis].linvel();
            let opp_before: Vec<Vec3> = self.opponents.iter().map(|o| world.physics.bodies[o.car.chassis].linvel()).collect();
            // The world pre-update's sleep loop (FUN_004E9820) before the step.
            for p in [&mut self.props, &mut self.race_props].into_iter().flatten() {
                p.pre_step(world);
            }
            // The R* logos' frame update turns them (vt+0x44 FUN_003980C0, one radian a second).
            if let Some(p) = &mut self.race_props {
                p.spin_logos(world, PHYSICS_DT);
            }
            // The traffic cars: static ones at their graph pose, physical ones with their wheels and sleep (V-07).
            let traffic_cars = self.traffic.as_ref().map(|t| t.body_cars()).unwrap_or_default();
            if let Some(t) = &self.traffic
                && self.traffic_bodies.is_none()
            {
                self.traffic_bodies = Some(traffic_body::TrafficBodies::new(t.body_pools(), &t.body_towing()));
            }
            // The loose parts' records (FUN_0022D070): one archetype from agro_chunk0's bound, 32 inactive objects.
            if self.traffic.is_some() && self.traffic_parts.is_none() {
                let path = self.tune_dir.as_deref().and_then(|t| std::path::Path::new(t).parent()).map(|a| a.join("fx").join("agro_chunk0").join("bound").join("bound.bnd"));
                let arch = path.and_then(|p| mc3_assets::overlay::read_to_string(&p).ok()).and_then(|t| mc3_assets::bnd::parse(&t).ok()).and_then(traffic_parts::Archetype::new);
                if arch.is_none() {
                    log::warn!("traffic parts: no fx/agro_chunk0/bound/bound.bnd");
                }
                self.traffic_parts = Some(arch.map(|a| traffic_parts::PartBodies::new(world, a)));
            }
            if let Some(Some(p)) = &mut self.traffic_parts {
                p.pre_step(world);
            }
            if let Some(b) = &mut self.traffic_bodies {
                b.pre_step(world, &traffic_cars);
            }
            // Traffic against traffic (FUN_002297B8, from the braking step): an obstacle car whose bound touched a
            // braking car's is made physical (FUN_00229C78), and the solver takes the pair's contact.
            if let (Some(b), Some(t)) = (&mut self.traffic_bodies, &mut self.traffic) {
                for slot in t.take_touched() {
                    if let Some(c) = traffic_cars.iter().find(|c| c.slot == slot)
                        && b.force(world, c)
                    {
                        let (_, r, _) = c.matrix.to_scale_rotation_translation();
                        t.set_physical(slot, r);
                    }
                }
            }
            world.snapshot();
            let before = props::saved(world);
            let mut hooks = props::ContactHooks {
                ghost: self.ability.as_ref().filter(|g| g.agro_active() && !g.tune.impact_affects_player).map(|_| car.chassis),
                racers: std::iter::once(car.chassis).chain(self.opponents.iter().map(|o| o.car.chassis)).collect(),
                traffic: self.traffic_bodies.as_ref().map(|b| b.handles()).unwrap_or_default(),
                hitches: self.traffic_bodies.as_ref().map(|b| b.hitches()).unwrap_or_default(),
                ..Default::default()
            };
            world.physics.step_with_events(&hooks, &());
            // A prop past its activation impulse turns dynamic and the step is solved again (FUN_004EACC0).
            // FUN_0038EFD0's local players (the session's slots with a vehicle): their cars' positions.
            let local_cars: Vec<Vec3> = std::iter::once(car.chassis)
                .chain(self.opponents.iter().filter(|o| o.local.is_some()).map(|o| o.car.chassis))
                .filter_map(|h| world.physics.bodies.get(h).map(|b| b.translation()))
                .collect();
            let city_props = self.props.as_mut().is_some_and(|p| p.activate(world, &local_cars));
            let race_props = self.race_props.as_mut().is_some_and(|p| p.activate(world, &local_cars));
            if let (Some(p), Some((city, _))) = (&mut self.race_props, self.career_logos) {
                for (bit, at) in p.take_logos() {
                    // FUN_00397D58's effect, FUN_001D5410: 500 sparks for 2 s from the logo's position, its height
                    // the floor (+0x28), size 0.25, rising at 5 m/s with spread (15, 2, 15), pale blue-white (0.8,
                    // 0.8, 1, 1) to faded pink (0.8, 0.5, 0.5, 0).
                    self.sparks.scatter(&mut sound::GameRand::shared(), 2.0, at.y, 0.25, 500, at, Vec3::new(0.0, 5.0, 0.0), Vec3::new(15.0, 2.0, 15.0), [0.8, 0.8, 1.0, 1.0], [0.8, 0.5, 0.5, 0.0], 1.0 / 60.0);
                    self.logos_collected.push((city, bit));
                }
            }
            for (source, p) in [(0u8, &mut self.props), (1, &mut self.race_props)] {
                if let Some(p) = p {
                    self.prop_sounds.extend(p.take_sounds().into_iter().map(|e| (source, e)));
                }
            }
            // A traffic car past its pool's `ImpulseLimit` becomes physical and the step is solved again, as a prop.
            let physical = self.traffic_bodies.as_mut().map(|b| b.activate(world, &traffic_cars)).unwrap_or_default();
            if let Some(t) = &mut self.traffic {
                for &slot in &physical {
                    if let Some(c) = traffic_cars.iter().find(|c| c.slot == slot) {
                        let (_, r, _) = c.matrix.to_scale_rotation_translation();
                        // FUN_00229988 clears +0x15B before FUN_00229C78.
                        t.clear_roar(slot);
                        t.set_physical(slot, r);
                    }
                }
            }
            if let Some(b) = &self.traffic_bodies {
                hooks.traffic = b.handles();
                hooks.hitches = b.hitches();
            }
            if race_props | city_props | !physical.is_empty() {
                before.restore(world);
                hooks.ghosted.get_mut().unwrap().clear();
                world.physics.step_with_events(&hooks, &());
            }
            // Frozen props are solved with their mass but not integrated: back to their frozen poses (GU-78).
            for p in [&self.props, &self.race_props].into_iter().flatten() {
                p.hold(world);
            }
            // The physical traffic cars' tick (FUN_00226FD8): posed from their bodies; asleep and upright, back to the
            // road graph (FUN_00229FC8).
            if let (Some(b), Some(t)) = (&mut self.traffic_bodies, &mut self.traffic) {
                // The cars' contact callback (FUN_00227FC8): damage per pair; a player in Agro's active state makes a
                // static car physical first (FUN_0021DC08).
                let agro = self.ability.as_ref().is_some_and(|g| g.agro_active());
                for (slot, j, is_player, point, other) in b.contacts(world, Some(car.chassis)) {
                    // A local player touching an undamaged car: the statistic gHTR (0x228110; offline, FUN_00513718).
                    if is_player && t.untouched(slot) {
                        self.stats.count("gHTR");
                    }
                    // A strike needs the car's damage byte not negative (FUN_00227FC8).
                    let agro = agro && is_player && t.strikable(slot);
                    if agro
                        && let Some(c) = traffic_cars.iter().find(|c| c.slot == slot)
                        && b.force(world, c)
                    {
                        let (_, r, _) = c.matrix.to_scale_rotation_translation();
                        t.set_physical(slot, r);
                    }
                    // Past 10000 N·s: 25 body chunks (0x2282D8).
                    if 10000.0 < j
                        && let Some(v) = t.hit_velocity(slot, agro)
                    {
                        self.chunks.traffic_hit(point, v, &mut sound::GameRand::shared());
                        // And 25 body bits at the contact (0x228454..): the body colour (or the forced chunk colour)
                        // lit by the car's object rig as its last draw left it, as ColorBirth and ColorDeath.
                        if let (Some(e), Some(lit)) = (&mut self.body_bits, t.bit_colour(slot)) {
                            (e.ptx.color_birth, e.ptx.color_death) = (lit, lit);
                            e.position = point;
                            e.spawn(25, &mut sound::GameRand::shared());
                        }
                    }
                    // Knocked by a struck car (another traffic car whose damage byte is negative): its parts (FUN_00228E00).
                    let knocked = other.is_some_and(|o| t.struck(o));
                    if t.contact(slot, j, agro, knocked) {
                        self.traffic_hits.push((slot, j));
                    }
                }
                // The contact sparks (FUN_001D4628 at the callback's end, 0x2286EC).
                for p in b.spark_pairs(world) {
                    let Some(v) = t.graph_velocity(p.slot) else { continue };
                    let calls = traffic_body::contact_sparks(&p, v, eye, &mut sound::GameRand::shared());
                    self.sparks.scatter_all(&mut sound::GameRand::shared(), &calls, 1.0 / 60.0);
                }
                // The parts' level work (FUN_00228E00 / FUN_00228B90 / FUN_00223DA0): a thrown part starts at its car's
                // velocity there (the vehicle body's, else the graph velocity) and spin.
                let events = t.parts.take_events();
                if let Some(Some(p)) = &mut self.traffic_parts {
                    p.hold(world);
                    let velocity = |world: &vehicle::World, slot: usize, at: Vec3| -> (Vec3, Vec3) {
                        match b.handle(slot).filter(|_| t.is_physical(slot)) {
                            Some(h) => (world.point_velocity_before(h, at), world.before.get(&h).map(|v| v.1).unwrap_or(Vec3::ZERO)),
                            None => (t.graph_velocity(slot).unwrap_or(Vec3::ZERO), Vec3::ZERO),
                        }
                    };
                    p.apply(world, &t.parts, &events, &velocity);
                    for (k, m) in p.matrices(world) {
                        t.parts.set_matrix(k, m);
                    }
                }
                b.hold(world);
                for r in b.reports(world) {
                    if t.physical_tick(&r, PHYSICS_DT) {
                        b.release(world, r.slot);
                    }
                }
                // A struck car's chunk bursts (FUN_00228758 → FUN_001BF9F8: life 1.5, a = b = 1, spread (8, 6, 8)).
                for burst in t.take_bursts() {
                    self.chunks.emit(1.5, 2.0, burst.position, burst.velocity, Vec3::new(8.0, 6.0, 8.0), burst.count, 7, &mut sound::GameRand::shared());
                    // And as many sparks (FUN_001D4ED0: life 2, no floor (−100000), size 0.1) along one 1/15 s step
                    // of the graph velocity × 1.5, moving at it + 3.5 up (the chunks' velocity has + 6), spread (2.5,
                    // 3, 2.5), white-yellow (1, 1, 0.7, 1) to orange (1, 0.3, 0.1, 1).
                    let v = burst.velocity - Vec3::new(0.0, 6.0, 0.0);
                    self.sparks.emit(
                        &mut sound::GameRand::shared(),
                        2.0,
                        -100000.0,
                        0.1,
                        burst.count,
                        burst.position,
                        burst.position + v / 15.0,
                        v + Vec3::new(0.0, 3.5, 0.0),
                        Vec3::new(2.5, 3.0, 2.5),
                        [1.0, 1.0, 0.7, 1.0],
                        [1.0, 0.3, 0.1, 1.0],
                        1.0 / 60.0,
                    );
                }
                // The window glass (FUN_00229018): the ptx's PositionVar is the window's (w, h, 0) and its Velocity
                // the world velocity taken into the window's frame, so FUN_001F49A8's turn gives it back.
                for g in t.take_glass() {
                    if let Some(e) = &mut self.glass {
                        e.position = g.position;
                        e.ptx.position_var = Vec3::new(g.size.x, g.size.y, 0.0);
                        e.ptx.velocity = Vec3::new(g.rows[0].dot(g.velocity), g.rows[1].dot(g.velocity), g.rows[2].dot(g.velocity));
                        e.spawn_rotated(g.count, g.rows, &mut sound::GameRand::shared());
                    }
                }
                // The tyre smoke (0x227538..0x2276C4): `m_fadeInTime` = 0.1, then with the particle library's frame
                // flag one particle at each skidding wheel of every physical car, carried by 0.3 × the body's
                // velocity there (the emitter's system velocity).
                if let Some(e) = &mut self.tyre_smoke {
                    e.ptx.fade_in_time = 0.1;
                    if self.particle_flag.set {
                        for r in b.reports(world) {
                            for (at, v) in b.tyre_smoke(world, r.slot) {
                                e.position = at;
                                e.velocity = v;
                                e.spawn(1, &mut sound::GameRand::shared());
                            }
                        }
                    }
                }
            }
            // The props' contact sounds (FUN_003889D0, after the solve), not against the cars (TypeFlags 8 / 4).
            let cars: Vec<_> = std::iter::once(car.chassis).chain(self.opponents.iter().map(|o| o.car.chassis)).collect();
            for (source, p) in [(0u8, &mut self.props), (1, &mut self.race_props)] {
                if let Some(p) = p {
                    p.contact_sounds(world, &cars);
                    self.prop_sounds.extend(p.take_sounds().into_iter().map(|e| (source, e)));
                    // The same callback breaks an active prop with break parts into them (city.md "Break parts").
                    p.break_parts(world);
                }
            }
            let ghosted = std::mem::take(hooks.ghosted.get_mut().unwrap());
            self.impacts.extend(car.impacts(world, v_before));
            // The racers' cars for the wipeout branch (archetype type flags 8: the player's set-up 0x50C06C; 4: the
            // vehicle record set-up 0x416798 that builds every opponent here).
            let racers: Vec<_> = std::iter::once(car.chassis).chain(self.opponents.iter().map(|o| o.car.chassis)).collect();
            // The holders' shot types (FUN_002DB480 on owner +0x44; racer 0 the player).
            let shot = |i: usize| self.holders.get(i).map_or(pickups::NONE, |h| h.shot_kind());
            for (k, (o, v)) in self.opponents.iter_mut().zip(opp_before).enumerate() {
                let hits = o.car.impacts(world, v);
                o.impacts.extend(hits);
                // Every racer's contact callback runs FUN_002D2CC8 (the AI's damage class 0x631658 through
                // FUN_0041C420): its damage response and zones, as the player's (M-01).
                {
                    o.car.collide(world, v, &racers, o.local.is_some(), shot(k + 1));
                }
                // The owner's contact callback FUN_002C5308 → the rider's (vt+0x1C).
                o.car.rider_contacts(world);
                self.sparks.scatter_all(&mut sound::GameRand::shared(), &std::mem::take(&mut o.car.sparks), 1.0 / 60.0);
            }
            car.collide(world, v_before, &racers, true, shot(0));
            car.rider_contacts(world);
            self.sparks.scatter_all(&mut sound::GameRand::shared(), &std::mem::take(&mut car.sparks), 1.0 / 60.0);
            // The jolt (FUN_002D2CC8 0x2D3134..): every racer's contact with a player's car shakes that player's camera.
            let players: Vec<_> = std::iter::once(car.chassis).chain(self.opponents.iter().filter(|o| o.local.is_some()).map(|o| o.car.chassis)).collect();
            let mut jolts = car.jolts(world, &players);
            for o in &self.opponents {
                jolts.extend(o.car.jolts(world, &players));
            }
            for (h, t) in jolts {
                let queue = |shake: &mut Option<(f32, f32)>, values: Option<[f32; 4]>| {
                    let Some(v) = values else { return };
                    let (d, k) = carsim::damage::jolt_shake(v, t);
                    // Each FUN_005194C8 call keeps the stronger timed shake (scale · duration).
                    if shake.is_none_or(|(d0, k0)| d0 * k0 < d * k) {
                        *shake = Some((d, k));
                    }
                };
                if h == car.chassis {
                    queue(&mut car.shake, self.car_scene.as_ref().and_then(|s| s.impact_shake));
                } else if let Some(o) = self.opponents.iter_mut().find(|o| o.car.chassis == h) {
                    queue(&mut o.car.shake, o.scene.impact_shake);
                }
            }
            // The car's contact callback FUN_002C4720 (local player only: owner +0x5E clear) per touching object: props
            // are type 4, traffic 6, opponents 8 (peds are never physics objects: no level object answers type 10).
            // Zone loses value on props and traffic, Agro strikes (ability.rs `Gauge::contact`).
            if let Some(g) = &mut self.ability {
                let speed = car.speed(world);
                let (player_rot, player_vel, player_mass) = {
                    let b = &world.physics.bodies[car.chassis];
                    (glam::Mat3::from_quat(*b.rotation()), b.linvel(), b.mass())
                };
                let mut touching = car.touching(world);
                touching.extend(ghosted.iter().filter(|h| !touching.contains(h)).copied().collect::<Vec<_>>());
                for h in touching {
                    let traffic = self.traffic_bodies.as_ref().and_then(|b| b.slot_of(h));
                    let what = if self.props.as_ref().is_some_and(|p| p.contains(h)) || self.race_props.as_ref().is_some_and(|p| p.contains(h)) {
                        ability::Strike::Prop
                    } else if self.opponents.iter().any(|o| o.car.chassis == h) {
                        ability::Strike::Opponent
                    } else if traffic.is_some() {
                        ability::Strike::Ambient
                    } else {
                        continue;
                    };
                    // Agro active against a racer (archetype TypeFlags & 0xC, argument 5 = 1) or a traffic car
                    // (argument 5 = 0), both sides active level objects (a physical traffic car): the strike push
                    // FUN_002C4BE8, the hit sound with its impulse, the camera shake and, with AgroFeedback, rumble
                    // effect 3. Props are neither pushed nor ghosted.
                    let racer = what == ability::Strike::Opponent;
                    // An 18-wheeler's cab or trailer (type 6 / 7) strikes the hitch's pair: the cab (A) as the struck
                    // body, then its trailer (B).
                    let key = |h: rapier3d::prelude::RigidBodyHandle| h.into_raw_parts().0 as u64 | (h.into_raw_parts().1 as u64) << 32;
                    let (h, trailer) = match traffic.and_then(|(s, _)| self.traffic_bodies.as_ref().and_then(|b| b.hitch(s))) {
                        Some((cab, trailer)) => (cab, Some(trailer)),
                        None => (h, None),
                    };
                    if g.agro_active()
                        && (racer || traffic.is_some_and(|(_, physical)| physical))
                        && let Some(b) = world.physics.bodies.get(h).filter(|b| b.is_dynamic())
                        && let Some(p) = g.strike_push(key(h), self.clock as f64, speed, player_rot, player_vel, b.angvel().y, racer, &mut engine_sound::Lcg::default())
                    {
                        if let Some(t) = trailer {
                            let (ma, mb) = (world.physics.bodies[h].mass(), world.physics.bodies.get(t).map_or(0.0, |b| b.mass()));
                            if let Some(v) = g.trailer_push(key(t), self.clock as f64, player_vel, p.velocity - player_vel, ma, mb) {
                                world.physics.bodies[t].set_linvel(v, true);
                            }
                        }
                        let b = &mut world.physics.bodies[h];
                        b.set_linvel(p.velocity, true);
                        // FUN_0057C2B8 caps the angular speed at the body's +0x24 (4π for every body, 0x5789CC).
                        let w = b.angvel() + p.spin;
                        b.set_angvel(if carsim::car::MAX_ANGULAR_SPEED < w.length() { w.normalize() * carsim::car::MAX_ANGULAR_SPEED } else { w }, true);
                        self.impacts.push((p.impulse_per_kg * b.mass(), false));
                        car.shake = Some(p.shake);
                        if g.tune.agro_feedback {
                            car.rumble |= 1 << rumble::BOOST;
                        }
                        if p.player_accel != Vec3::ZERO {
                            world.physics.bodies[car.chassis].add_force(p.player_accel * player_mass, true);
                        }
                        // The statistic gAGH (0x2C52B8; offline, FUN_00513718).
                        self.stats.count("gAGH");
                        log::info!("agro: pushed a body ({:.1} m/s)", p.velocity.length());
                    }
                    g.contact(what, speed);
                }
            }
            // FUN_002DF0C8's landing statistics for the player (owner +0x5E clear) after more than 0.5 s in the air: the
            // airtime as gsAT (largest) / gsJT (added), the take-off distance as gmJD (largest), and the same as nsAT /
            // nsJT / nmJD (kept networked or in mode 3 only). The AI cars' landings are dropped.
            if let Some((t, d)) = car.sim.as_mut().and_then(|s| s.landing.take()) {
                for (k, mode, v) in [("gsAT", stats::Mode::Max, t), ("gsJT", stats::Mode::Add, t), ("gmJD", stats::Mode::Max, d), ("nsAT", stats::Mode::Max, t), ("nsJT", stats::Mode::Add, t), ("nmJD", stats::Mode::Max, d)] {
                    self.stats.record(k, mode, stats::Value::Float(v));
                }
            }
            // FUN_00309070's one-wheel distance for the player's bike (gmWL / nmWL, FUN_004BEFD0 mode 0: added).
            if let Some(d) = car.arcade.as_ref().and_then(|a| a.bike.as_ref()).map(|b| b.wheelie_dist).filter(|d| 0.0 < *d) {
                for k in ["gmWL", "nmWL"] {
                    self.stats.record(k, stats::Mode::Add, stats::Value::Float(d));
                }
            }
            for o in &mut self.opponents {
                if let Some(s) = o.car.sim.as_mut() {
                    s.landing = None;
                }
            }
            for o in &mut self.opponents {
                o.slide_contact(world, car.chassis, PHYSICS_DT);
            }
            // FUN_001BB508 on a death surface; for the player (not an AI car, +0x5E), with one local player, outside
            // the team / score race types (FUN_004B9F28: 10..15, 18, 20) and before the racer's record byte +0 (its
            // finish) is set, offline: splash 10 with `Rust_Mod_Applied` (race types 0, 1, 3) or `hud_you_lose`
            // (FUN_00296BA8 / FUN_00296758) and the sound `Impacts_2:SPLASH` ("%s_2:%s" with FUN_00208400's
            // `Impacts` and the HUD table DAT_006B50C0 +0xDC, kAudSfx_Splash; FUN_00207610 in the +0x28 group). The
            // front-end manager's object (DAT_00617ADC +0xC → +0xC) gets vt+0x0C, +0xE9 = 1 and vt+0x14 before it,
            // not traced (F-17).
            if car.fluid_contacts(world, true) && !self.opponents.iter().any(|o| o.local.is_some()) {
                let (kind, finished) = self.race.as_ref().map_or((0, false), |(p, _)| (p.race_type, p.racer.finished.is_some()));
                if !matches!(kind, 10..=15 | 18 | 20) && !finished {
                    let id = if matches!(kind, 0 | 1 | 3) { "Rust_Mod_Applied" } else { "hud_you_lose" };
                    let text = self.strings.get(id).to_owned();
                    self.splashes.push(hud::SplashEvent { index: 10, at: self.clock, text });
                    self.death_sound = true;
                    self.race_lost = true;
                }
            }
            // The death surface's blow applies to every racer (FUN_001BB508 on the car's damage object).
            for o in &mut self.opponents {
                o.car.fluid_contacts(world, true);
            }
            lap(2, &mut self.profile);
            self.accumulator -= PHYSICS_DT;
            if let Some(chase) = &mut self.chase {
                step_camera(chase, car, world);
            }
            for o in &self.opponents {
                let Some(slot) = o.local else { continue };
                if let Some(cam) = self.local_chase.get_mut(slot - 1) {
                    step_camera(cam, &o.car, world);
                }
                // The transition keeps updating the old camera and counts its time down (FUN_0031F508).
                if let Some(b) = self.local_blend.get_mut(slot - 1) {
                    if let Some((old, left, _)) = b {
                        step_camera(old, &o.car, world);
                        *left -= PHYSICS_DT;
                    }
                    if b.as_ref().is_some_and(|b| b.1 <= 0.0) {
                        *b = None;
                    }
                }
            }
            // The transition keeps updating the old camera and counts its time down (FUN_0031F508).
            if let Some((old, left, _)) = &mut self.cam_blend {
                step_camera(old, car, world);
                *left -= PHYSICS_DT;
            }
            if self.cam_blend.as_ref().is_some_and(|b| b.1 <= 0.0) {
                self.cam_blend = None;
            }
            // Camera effects (player update 0x516460..0x516904): the DrivingRumble scale from the speed, then the
            // active blocks on the camera manager's current camera: the chase / POV camera, or during a
            // transition the transition camera, whose matrix is rebuilt from the two cameras every frame.
            self.blend_view = None;
            if !self.cam_shake {
                car.shake = None;
            }
            if let (true, Some(chase), Some(fx), Some(sim), Some(rumble)) =
                (self.cam_shake, &mut self.chase, &mut self.camfx, car.sim.as_ref(), self.car_scene.as_ref().and_then(|s| s.driving_rumble))
            {
                // FUN_00515C80 skips the DrivingRumble update (0x516460) in the wreck / wipeout modes (car +0x15C & 0xA).
                if car.wreck.is_none() && car.wipeout.is_none() {
                    let k = camfx::driving_rumble_scale(sim.speed, sim.tune.trans.high, rumble, sim.airtime);
                    fx.blocks[camfx::DRIVING_RUMBLE].set_continuous(k);
                }
                // The slipstream turbo's fire shakes the local player's camera (FUN_005145E8, the `Shake` block).
                if let Some((d, k)) = car.shake.take() {
                    fx.blocks[camfx::SHAKE].start_timed(d, k);
                }
                let car_pos = world.physics.bodies[car.chassis].translation();
                match &self.cam_blend {
                    Some((old, left, time)) => {
                        let t = 1.0 - left / time * old.tune.blend_goal;
                        let (p, f) = camera::blend_views((old.render_position, old.forward(), car_pos), (chase.render_position, chase.forward(), car_pos), t, 3);
                        let z = -f;
                        let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
                        let mut frame = camfx::Frame { x, y: z.cross(x), z, pos: p };
                        fx.apply(&mut frame, car_pos, &mut self.debris_rand);
                        self.blend_view = Some((frame.pos, -frame.z, frame.y));
                    }
                    None => chase.apply_fx(fx, car_pos, &mut self.debris_rand),
                }
            }
            // The other local players' own updates do the same on their cameras, in player order.
            let rumble = self.car_scene.as_ref().and_then(|s| s.driving_rumble);
            for slot in 1..=self.local_chase.len() {
                let i = slot - 1;
                self.local_blend_view[i] = None;
                let Some(o) = self.opponents.iter_mut().find(|o| o.local == Some(slot)) else { continue };
                if !self.cam_shake {
                    o.car.shake = None;
                    continue;
                }
                let (Some(chase), Some(Some(fx)), Some(sim), Some(rumble)) = (self.local_chase.get_mut(i), self.local_camfx.get_mut(i), o.car.sim.as_ref(), rumble) else { continue };
                if o.car.wreck.is_none() && o.car.wipeout.is_none() {
                    let k = camfx::driving_rumble_scale(sim.speed, sim.tune.trans.high, rumble, sim.airtime);
                    fx.blocks[camfx::DRIVING_RUMBLE].set_continuous(k);
                }
                if let Some((d, k)) = o.car.shake.take() {
                    fx.blocks[camfx::SHAKE].start_timed(d, k);
                }
                let car_pos = world.physics.bodies[o.car.chassis].translation();
                match &self.local_blend[i] {
                    Some((old, left, time)) => {
                        let t = 1.0 - left / time * old.tune.blend_goal;
                        let (p, f) = camera::blend_views((old.render_position, old.forward(), car_pos), (chase.render_position, chase.forward(), car_pos), t, 3);
                        let z = -f;
                        let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
                        let mut frame = camfx::Frame { x, y: z.cross(x), z, pos: p };
                        fx.apply(&mut frame, car_pos, &mut self.debris_rand);
                        self.local_blend_view[i] = Some((frame.pos, -frame.z, frame.y));
                    }
                    None => chase.apply_fx(fx, car_pos, &mut self.debris_rand),
                }
            }
            lap(3, &mut self.profile);
        }
        // The players' update (App_UpdateWorld 0x1A3900 FUN_0051A100 → FUN_00511FC0: the gauge, the warpers, the
        // look-back) runs after the frame's physics steps; FUN_0051A100's tail then runs the vehicle manager (the pad
        // vibration, then the wreck update), and the traffic update's Roar push (0x1A3994 FUN_0021C4A0) comes last
        // (GU-79); the forces they leave are taken by the next frame's steps, and the time scale by its step.
        // DAT_00614434 is recomputed each frame from the warpers (FUN_00511FC0); the step above used last frame's.
        self.time_scale = 1.0;
        self.powerup_step(&controls, dt);
        // The special ability (FUN_00510500 once a frame; IN_ZONE toggles it, 0x513C30, only with one local player:
        // 0x513BE8 skips the press when DAT_00619B10 +0x50 ≠ 1, so no player activates one in split-screen).
        let one_player = self.local_controls.is_empty();
        if let (Some(g), Some(world), Some(car)) = (&mut self.ability, &self.world, &self.car) {
            if controls.in_zone && one_player {
                g.toggle();
                log::info!("ability {:?}: state {}, charges {}", g.kind, g.state, g.charges);
            }
            let body = &world.physics.bodies[car.chassis];
            let rot = glam::Mat3::from_quat(*body.rotation());
            let v = body.linvel();
            let (down, total) = car.sim.as_ref().map_or((0, 1), |s| (s.wheels.iter().filter(|w| w.on_ground).count(), s.wheels.len().max(1)));
            let state = ability::CarState {
                speed: car.speed(world),
                lateral_velocity: v.dot(rot.x_axis),
                velocity_along_z: v.dot(rot.z_axis),
                ground_ratio: down as f32 / total as f32,
                burnout: car.arcade.as_ref().is_some_and(|a| 0.0 < a.burnout) && car.sim.as_ref().is_some_and(|s| 0.0 < s.inputs.handbrake),
            };
            g.update(&state, dt, real_dt);
            // FUN_00511FC0: DAT_00614434 = min(ability warper +0x134, warpers +0x298 / +0x2DC); the explosion warper
            // (+0x2C8, started when the damage object's +0x46 wreck state is set, not ported) stays at 1.
            self.time_scale = g.warper.scale.min(1.0);
            // 0x516584: with camera index 0 (the POV) current, its +0x154 / +0x158 = the ability's +0x20 / +0x24; the
            // POV update reads only +0x154 (FUN_0051AFD8).
            if let Some(c) = self.chase.as_mut().filter(|c| c.pov.is_some()) {
                c.fov_offset = g.fov_offset;
            }
        }
        // FUN_00510500's tail (0x510590..0x5105C4) writes owner +0x48 (+8 the active blend, +4 state 3); the owner
        // update FUN_002C35F8 (offline, 0x2C4140) then moves the car's tunes toward the Zone handling block while the
        // ability is Zone (component +0x30 = 0) in state 3, and re-blends them once it is not (`carsim::zone_handling`).
        if let Some(car) = &mut self.car {
            let (blend, state, zone) = self.ability.as_ref().map_or((0.0, 0, false), |g| (g.blend, g.state, g.kind == ability::Kind::Zone));
            if let Some((z, ..)) = &mut car.zone_handling {
                z.blend = blend;
                z.active = state == 3;
            }
            car.zone_handling_step(zone && state == 3);
        }
        // FUN_001DC108's Agro blend (once a frame on the world step).
        let agro = self.ability.as_ref().is_some_and(|g| g.agro_active());
        self.sense_of_speed.get_mut().advance_agro(agro, dt);
        // Agro's strike mode (FUN_005110E0 states 3 / 0): the damage object's mode 4 (no collision damage) and the
        // camFX `Rumble` block, continuous at 1 while active.
        if let Some(on) = self.ability.as_mut().and_then(|g| g.agro_mode.take()) {
            if let Some(h) = self.car.as_mut().and_then(|c| c.health.as_mut()) {
                h.set_mode(4, on);
            }
            if let Some(fx) = &mut self.camfx {
                let b = &mut fx.blocks[camfx::RUMBLE];
                if on {
                    b.set_continuous(1.0);
                } else {
                    b.state = 0;
                }
            }
        }
        // Roar's activation (FUN_005110E0 state 3 → FUN_0057B018): a pitch acceleration PlayerAccel about the body's
        // x axis (× Ix) into the torque accumulator, integrated by the next body step (`CarSim::integrate`).
        if let (Some(g), Some(world), Some(car)) = (&mut self.ability, &mut self.world, &self.car)
            && std::mem::take(&mut g.roar_push)
            && let (Some(sim), Some(body)) = (car.sim.as_ref(), world.physics.bodies.get_mut(car.chassis))
        {
            let ix = sim.mass_properties().principal_inertia().x;
            let r0 = glam::Mat3::from_quat(*body.rotation()).col(0);
            body.add_torque(r0 * (g.tune.player_accel * ix), true);
            log::info!("roar: pitch push {}", g.tune.player_accel);
        }
        // The wipeout camera (FUN_00515C80's first part), for the player and then the other local players.
        self.wipeout_update();
        for slot in 1..=self.local_chase.len() {
            self.local_wipeout_update(slot);
        }
        // The look-back slow motion (FUN_00515C80, the reverse camera current, one local player): airborne over 0.25 s
        // with the reverse camera's yaw (+0x1DC → +0x14) or pitch (+0x18, from CAM_PAN_UP / DOWN; not bound on the
        // keyboard, 0) set starts it (FUN_0051C190); on the ground (airtime ≤ 0) it stops (FUN_0051C208). The player
        // update then steps it (FUN_00511FC0) and the time scale takes the smaller warp.
        if let Some((w, t)) = &mut self.lookback_warp {
            let reverse = self.looking_back && self.saved_chase.is_some();
            if let (true, Some(world), Some(car), Some(chase)) = (reverse, &self.world, &self.car, &self.chase) {
                let airtime = car.camera_input(world).airtime;
                if 0.25 < airtime {
                    if chase.manual_yaw != 0.0 {
                        w.start(t);
                    }
                } else if airtime <= 0.0 {
                    w.stop(t);
                }
            }
            w.update(t, real_dt);
            self.time_scale = self.time_scale.min(w.scale);
        }
        // The explosion slow motion (player +0x2C8), stepped by the same player update; the time scale takes the
        // smallest warp (DAT_00614434 = min(+0x134, +0x298, +0x2DC)).
        if let Some((w, t)) = &mut self.explosion_warp {
            w.update(t, real_dt);
            self.time_scale = self.time_scale.min(w.scale);
        }
        // The cinematic camera's views (FUN_00517808, the end of FUN_00515C80).
        self.cinematic_update(&controls, dt);
        // The stuck watches (carsim/stuck.rs): the vehicle manager FUN_0059BE80 steps its list +0x54 (vt+0x10
        // FUN_0030DFE8) after the arcade controllers' list +0x5C and before the vibration list +0x6C, on the game step;
        // only the local players' cars have one (the player set-up 0x50C218).
        if let Some(world) = &mut self.world {
            let traffic = self.traffic_bodies.as_ref().map(|b| b.handles_typed(0x1000)).unwrap_or_default();
            if let Some(car) = &mut self.car {
                car.update_stuck(world, &traffic, dt);
            }
            for o in self.opponents.iter_mut().filter(|o| o.local.is_some()) {
                o.car.update_stuck(world, &traffic, dt);
            }
        }
        // The riders (owner +0x20 vt+0x10 = FUN_002E5BC0), once a frame on the game step, one clip frame per update
        // (DAT_00616258 by the time warp and the step mode).
        if let Some(world) = &self.world {
            let steps = rider::steps(self.time_scale, self.garage);
            if let Some(car) = &mut self.car {
                car.update_rider(world, dt, steps, self.garage);
            }
            for o in &mut self.opponents {
                o.car.update_rider(world, dt, steps, self.garage);
            }
        }
        // Pad vibration (rumble.rs): once a frame after the physics steps, as the game's App_UpdateWorld runs it
        // (0x1A3900 FUN_0051A100, after the world step 0x1A38C8 → object manager FUN_00560D80 vt+0x18 FUN_002DA1C0 →
        // FUN_0059BE80's list +0x6C → vt+0x2C FUN_005A10F0; PCSX2 call stack, GU-71): the frame's events from the
        // player's car, then the vibration object's update on the frame's game step.
        if let Some(car) = &mut self.car {
            self.rumble_clock += physics_dt as f64;
            let finished = self.race.as_ref().is_some_and(|(p, _)| p.racer.finished.is_some());
            let events = std::mem::take(&mut car.rumble);
            for id in 0..rumble::EFFECTS.len() {
                if events & 1 << id != 0 {
                    self.rumble.play(id, finished, self.rumble_clock);
                }
            }
            let sense = car.sim.as_ref().map(|s| rumble::CarSense {
                wheels: s
                    .wheels
                    .iter()
                    .map(|w| rumble::WheelSense { skid: w.skid, susp_vel: w.susp_vel, bump_stop: w.bump_stop, contact: w.on_ground, surface_effect: w.surface_effect })
                    .collect(),
                speed: s.speed,
                engine_omega: s.engine.omega,
                engine_idle: s.engine.omega_idle,
                in_fluid: car.in_fluid,
            });
            self.rumble.update(sense.as_ref(), finished, self.rumble_clock);
        }
        // The wreck's delay and recovery: the vehicle manager's owner loop after the vibration list (FUN_0059BE80's last
        // loop over list +4 → owner +0x1C vt+0x10 FUN_002C35F8 → damage vt+0x10 FUN_002D4E40; GU-79); the local
        // players' too (M-01).
        let mut recovered = Vec::new();
        if let Some(world) = &mut self.world {
            // The recovery's owner +0x44 → FUN_002DADE8 empties the powerup holder (+0x3C = 0x10).
            // Every racer's owner update runs it (the AI's damage object 0x631658 takes the same path, FUN_0041C420).
            for (i, o) in self.opponents.iter_mut().enumerate() {
                if o.car.update_wreck(world, real_dt) {
                    recovered.push(i + 1);
                    // In fluid, an AI car or with two local players: FUN_0025D978, the car reset in place; `gDIP`
                    // for a local player (+0x5E clear).
                    if o.car.fluid_recovery {
                        o.car.reset_in_place(world);
                        if o.local.is_some() {
                            self.stats.count("gDIP");
                        }
                    }
                } else {
                    // Outside the wreck: the wipeout (mode 8) and the tip-over check.
                    o.car.update_wipeout(world, real_dt);
                }
            }
        }
        for i in recovered {
            self.reset_holder(i);
            // The local players' camera reset (FUN_005173C0).
            if let Some(slot) = self.opponents.get(i - 1).and_then(|o| o.local) {
                self.local_wreck_camera_reset(slot);
            }
        }
        // Outside the wreck, the wipeout (mode 8) and the tip-over check; its recovery re-initialises the player's
        // look-back warper (FUN_0051C150) and resets the ability component (FUN_00510200) keeping its charges (+0xF4).
        if let (Some(world), Some(car)) = (&mut self.world, &mut self.car)
            && car.wreck.is_none()
            && car.update_wipeout(world, real_dt)
        {
            if let Some((w, _)) = &mut self.lookback_warp {
                *w = ability::TimeWarper::new(w.enabled);
            }
            if let Some(g) = &mut self.ability {
                let charges = g.charges;
                g.reset();
                g.charges = charges;
            }
        }
        if let (Some(world), Some(car)) = (&mut self.world, &mut self.car)
            && car.update_wreck(world, real_dt)
        {
            // In fluid (FUN_002C35F8 0x2C3898..): for the player (+0x5E clear) with input on (DAT_00619958 +9 clear),
            // one local player, outside the team / score types, offline and before the racer's finish byte, the pause
            // object's +0xE9 = 1, the game state vt+0x0C(1) and FUN_003460A0 (the pause opens, as Race Over); else
            // FUN_0025D978 resets the car where it is. Then for a local player (+0x5E clear) the stat `gDIP` (0x64819D,
            // mode 0, value 1) when FUN_00513718 passes (always offline).
            if car.fluid_recovery {
                self.stats.count("gDIP");
                let (kind, finished) = self.race.as_ref().map_or((0, false), |(p, _)| (p.race_type, p.racer.finished.is_some()));
                if !self.opponents.iter().any(|o| o.local.is_some()) && !matches!(kind, 10..=15 | 18 | 20) && !finished {
                    self.race_lost = true;
                    self.race_lost_pause = true;
                } else {
                    car.reset_in_place(world);
                }
            }
            self.reset_holder(0);
            // The player's camera reset (FUN_005173C0 on player +0x6C).
            self.wreck_camera_reset();
            // For the player (+0x5E clear): the look-back warper (player +0x284) re-initialised (FUN_0051C150) and the
            // ability component (+0xEC) reset (FUN_00510200).
            if let Some((w, _)) = &mut self.lookback_warp {
                *w = ability::TimeWarper::new(w.enabled);
            }
            if let Some(g) = &mut self.ability {
                g.reset();
            }
        }
        // The body chunks (0x1A390C FUN_001BF8B0, right after FUN_0051A100): one fixed 1/60 step a (60 Hz) frame.
        self.chunks.update(real_dt);
        // The sparks (FUN_001D5878, the same frame), one 1/60 step a 60 Hz frame.
        self.spark_carry += real_dt;
        while 1.0 / 60.0 <= self.spark_carry {
            self.spark_carry -= 1.0 / 60.0;
            // FUN_001D97E0 (0x1A39C8) comes just before the sparks.
            self.particle_flag.step();
            self.spark_list = self.sparks.update(&mut sound::GameRand::shared(), 1.0 / 60.0, 1.0 / 60.0);
            if let Some(g) = &mut self.glass {
                g.update(1.0 / 60.0, &mut sound::GameRand::shared());
            }
            if let Some(g) = &mut self.tyre_smoke {
                g.update(1.0 / 60.0, &mut sound::GameRand::shared());
            }
            if let Some(g) = &mut self.body_bits {
                g.update(1.0 / 60.0, &mut sound::GameRand::shared());
            }
        }
        // Roar active: the traffic update's push on the other vehicles (FUN_0021C8E8, once a frame), as forces and
        // torques taken by their next body step; any push rumbles effect 7 with AgroFeedback.
        if let (Some(g), Some(world), Some(car)) = (&mut self.ability, &mut self.world, &mut self.car)
            && g.roar_active()
        {
            let (player_pos, player_rot) = {
                let b = &world.physics.bodies[car.chassis];
                (b.translation(), glam::Mat3::from_quat(*b.rotation()))
            };
            let mut pushed = false;
            for o in &self.opponents {
                let h = o.car.chassis;
                let Some(b) = world.physics.bodies.get(h) else { continue };
                let (pos, rot, wy) = (b.translation(), glam::Mat3::from_quat(*b.rotation()), b.angvel().y);
                let key = h.into_raw_parts().0 as u64 | (h.into_raw_parts().1 as u64) << 32;
                if let Some(p) = g.roar_push(key, self.clock as f64, player_pos, player_rot, pos, rot, wy, &mut engine_sound::Lcg::default()) {
                    let (m, i) = match o.car.sim.as_ref() {
                        Some(s) => (s.tune.mass, s.mass_properties().principal_inertia()),
                        None => (b.mass(), b.mass_properties().local_mprops.principal_inertia()),
                    };
                    let b = &mut world.physics.bodies[h];
                    b.add_force(p.accel * m, true);
                    b.add_torque(rot.col(0) * (p.spin.x * i.x) + rot.col(1) * (p.spin.y * i.y) + rot.col(2) * (p.spin.z * i.z), true);
                    pushed = true;
                    log::info!("roar: pushed an opponent");
                }
            }
            // The traffic (type 6, after the racers here; the game takes the query's order): a car without a vehicle
            // gets +0x15B and Roar's side (FUN_0021C7A0) and is made physical (FUN_0021DC08, the body with FUN_00217A88's
            // Roar velocity); one with a vehicle and over 10 m/s is pushed unless in the strike ring.
            if let (Some(t), Some(b)) = (&mut self.traffic, &mut self.traffic_bodies) {
                for c in t.body_cars() {
                    let (_, r, pos) = c.matrix.to_scale_rotation_translation();
                    if !g.roar_reach(player_pos, player_rot, pos) {
                        continue;
                    }
                    let Some((category, _, physical)) = t.roar_view(c.slot) else { continue };
                    if !physical {
                        t.roar_side(c.slot, player_pos);
                        let roared = traffic_body::CarPose { roar: true, ..c };
                        if !b.force(world, &roared) {
                            continue;
                        }
                        t.set_physical(c.slot, r);
                    }
                    let Some((_, speed, _)) = t.roar_view(c.slot) else { continue };
                    let (Some(h), Some(side)) = (b.handle(c.slot), t.roar_side_of(c.slot)) else { continue };
                    if !(10.0 < speed) {
                        continue;
                    }
                    let key = h.into_raw_parts().0 as u64 | (h.into_raw_parts().1 as u64) << 32;
                    let rot = glam::Mat3::from_quat(r);
                    let Some(p) = g.roar_traffic_push(key, self.clock as f64, f32::from(side), rot, matches!(category, 0 | 2 | 3), &mut engine_sound::Lcg::default()) else { continue };
                    pushed = true;
                    if let (Some(p), Some(body)) = (p, world.physics.bodies.get(h)) {
                        let (m, i) = (body.mass(), body.mass_properties().local_mprops.principal_inertia());
                        b.push(c.slot, p.accel * m, rot.col(0) * (p.spin.x * i.x) + rot.col(1) * (p.spin.y * i.y) + rot.col(2) * (p.spin.z * i.z));
                        log::info!("roar: pushed traffic car {}", c.slot);
                    }
                }
            }
            if pushed && g.tune.agro_feedback {
                car.rumble |= 1 << rumble::WRECK;
            }
        }
    }

    /// Fraction of a physics step since the last one (E-04).
    fn alpha(&self) -> f32 {
        (self.accumulator / PHYSICS_DT).clamp(0.0, 1.0)
    }

    fn sync(&mut self, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue, aspect: f32) {
        // The cutscene actors (FUN_00460350 for a cutscene-driven instance): pose from the frame's values
        // (FUN_00458C88, root = values 0..2), placed by the actor's matrix (+0xF0); hidden once the scene ends.
        let actor_eye = self.camera_matrices(aspect).2;
        for actor in &mut self.cutscene_actors {
            let view = self.cutscene.as_ref().and_then(|cs| cs.actors().into_iter().find(|a| a.name == actor.name).map(|a| (a.values.to_vec(), a.rows, a.position)));
            let id = *actor.model.get_or_insert_with(|| renderer.add_model(device, queue, &actor.scene));
            let Some((values, rows, position)) = view else {
                renderer.set_visible(id, false);
                continue;
            };
            renderer.set_visible(id, true);
            // A `cast.ian` actor is a pedestrian instance (FUN_0045E968), cutscene-driven (+0x154 bit 6), so its draw
            // FUN_00460350 lights it with FUN_0045FC40's rig at the instance matrix's translation (bit 6: no root
            // offset), n = 3 − LOD, through program 1's skinned entry: min(rig, 1) × the template's mem 42.
            let rig = match (&self.light_grid, &self.rig_params) {
                (Some(grid), Some((params, _))) => {
                    let q = lightrig::RigParams { tweak_constant: 0.1, tweak_radius: 20.0, ..*params };
                    Some(lightrig::ped_rig(grid, &q, position, peds::lod(actor_eye, position)))
                }
                _ => None,
            };
            if let Ok(pose) = actor.skin.pose(&values) {
                for (mi, mesh) in actor.scene.meshes.iter().enumerate() {
                    for (pi, prim) in mesh.primitives.iter().enumerate() {
                        if actor.skin.weights.get(mi).and_then(|w| w.get(pi)).is_some_and(|w| w.len() == prim.vertices.len()) {
                            let verts = match &rig {
                                Some(r) => {
                                    let scale = actor.lit_scales.get(prim.material).copied().unwrap_or(Vec3::ONE);
                                    actor.skin.skin_lit(mi, pi, &prim.vertices, &pose, |n| {
                                        let n = (rows[0] * n.x + rows[1] * n.y + rows[2] * n.z).normalize_or_zero();
                                        mc3_render::lighting::skinned_lit(mc3_render::lighting::rig_sum(r.directions, r.colors, r.ambient, n), scale)
                                    })
                                }
                                None => actor.skin.skin(mi, pi, &prim.vertices, &pose),
                            };
                            renderer.update_vertices(queue, id, mi, pi, &verts);
                        }
                    }
                }
            }
            let world = glam::Mat4::from_cols(rows[0].extend(0.0), rows[1].extend(0.0), rows[2].extend(0.0), position.extend(1.0));
            renderer.set_instances(queue, id, &vec![world; actor.scene.instances.len()]);
        }
        // The pedestrians (FUN_00460350): posed at the clip's frame (int) +0x0C (FUN_005B6090) with a Transformed slot's
        // root x / z cancelled (FUN_00463460's offset, taken off the position), at the instance's matrix (its facing,
        // FUN_002410D8).
        for id in self.stale_ped_models.drain(..) {
            renderer.set_visible(id, false);
        }
        let camera_eye = self.camera_matrices(aspect).2;
        if let (Some(p), Some(a)) = (&self.peds, &mut self.ped_assets) {
            let mut used: Vec<Vec<usize>> = a.bodies.iter().map(|l| vec![0; l.len()]).collect();
            for ped in p.peds.iter().filter(|q| peds::lod(camera_eye, q.position) <= 2) {
                let group = p.pack.types.get(ped.kind).map_or(0, |t| usize::from(t.group.starts_with('f')));
                let Some(clip) = a.clips.get(group).and_then(|g| g.get(ped.slot)).and_then(|c| c.as_ref()) else { continue };
                let Some(looks) = a.bodies.get_mut(ped.kind) else { continue };
                let look = (ped.look as usize).min(looks.len() - 1);
                let body = &mut looks[look];
                let Some(frame) = clip.frames.get((ped.frame as usize).min(clip.frames.len().saturating_sub(1))) else { continue };
                let mut values = frame.clone();
                if clip.transformed && values.len() >= 3 {
                    values[0] = 0.0;
                    values[2] = 0.0;
                }
                let n = used[ped.kind][look];
                used[ped.kind][look] += 1;
                if body.models.len() <= n {
                    body.models.push(renderer.add_model(device, queue, &body.scene));
                }
                let id = body.models[n];
                renderer.set_visible(id, true);
                let [x, y, z] = peds::rows(ped.facing);
                // The pedestrian's own rig (FUN_0045FC40 at its position, n = 3 − LOD; the manager's tweak constant /
                // radius are 0.1 / 20 after the first player update) and VU program 1's skinned entry (MSCAL 8, vu1.md
                // "Program 1"): min(rig, 1) × mem 42, `ped.shadert` basecolor 255 under `modulate` = 128 → × 1, the
                // normal through the first bone. Baked into the skinned vertices' colour (texture × vertex colour).
                let rig = match (&self.light_grid, &self.rig_params) {
                    (Some(grid), Some((params, _))) => {
                        let q = lightrig::RigParams { tweak_constant: 0.1, tweak_radius: 20.0, ..*params };
                        Some(lightrig::ped_rig(grid, &q, ped.position, peds::lod(camera_eye, ped.position)))
                    }
                    _ => None,
                };
                if let Ok(pose) = body.skin.pose(&values) {
                    for (mi, mesh) in body.scene.meshes.iter().enumerate() {
                        for (pi, prim) in mesh.primitives.iter().enumerate() {
                            if body.skin.weights.get(mi).and_then(|w| w.get(pi)).is_some_and(|w| w.len() == prim.vertices.len()) {
                                let verts = match &rig {
                                    Some(r) => body.skin.skin_lit(mi, pi, &prim.vertices, &pose, |n| {
                                        let n = (x * n.x + y * n.y + z * n.z).normalize_or_zero();
                                        mc3_render::lighting::skinned_lit(mc3_render::lighting::rig_sum(r.directions, r.colors, r.ambient, n), Vec3::ONE)
                                    }),
                                    None => body.skin.skin(mi, pi, &prim.vertices, &pose),
                                };
                                renderer.update_vertices(queue, id, mi, pi, &verts);
                            }
                        }
                    }
                }
                let world = glam::Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), ped.position.extend(1.0));
                renderer.set_instances(queue, id, &vec![world; body.scene.instances.len()]);
            }
            for (k, looks) in a.bodies.iter().enumerate() {
                for (l, body) in looks.iter().enumerate() {
                    for &id in &body.models[used[k][l]..] {
                        renderer.set_visible(id, false);
                    }
                }
            }
        }
        if self.cutscene.is_none() && !self.cutscene_actors.is_empty() && self.cutscene_actors.iter().all(|a| a.model.is_some()) {
            for a in &self.cutscene_actors {
                renderer.set_visible(a.model.unwrap(), false);
            }
            self.cutscene_actors.clear();
        }
        let (proj, view, eye) = self.camera_matrices(aspect);
        self.last_view_proj = Some(proj * view);
        self.last_eye = eye;
        // FUN_0039E818: this view's occluders.
        self.occluder_view = self.occluders.as_ref().map(|o| occlusion::OccluderView::build(o, eye, proj * view)).unwrap_or_default();
        if self.layers_dirty {
            renderer.clear_dynamic_layers();
            if let Some((w, h, rgba)) = &self.env_backdrop {
                renderer.set_env_backdrop(device, queue, *w, *h, rgba);
            }
            self.debris_layer = self.debris_texture.as_ref().map(|(w, h, rgba)| {
                renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::AlphaTest, 5.0 / 128.0, *w, *h, rgba)
            });
            self.fog_layers = self.fog_texture.as_ref().map(|(w, h, rgba)| {
                (
                    renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba),
                    renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, *w, *h, rgba),
                )
            });
            // The tyre particles: normal blend on the city's shared particle sheet (the debris texture).
            self.wheel_fx_layer = match (&self.wheel_fx, &self.debris_texture) {
                (Some(_), Some((w, h, rgba))) => Some(renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba)),
                _ => None,
            };
            // The wakes' `waterTrail` (BlendSet 0) on `fx_trailparticle`.
            self.water_trail_layer = self.water_trail_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba));
            // The smoke has BlendSet 0 (FUN_0052ECB8(0): (Cs − Cd)·As + Cd).
            self.exhaust_smoke_layer = self.exhaust_texture.as_ref().map(|(w, h, rgba)| {
                renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba)
            });
            // FUN_00566EC8: FUN_0052ECB8(2, 0x80), Cs·As + Cd, no depth write.
            self.trail_layer = self.trail_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, *w, *h, rgba));
            // BlendSet 0: (Cs − Cd)·As + Cd.
            self.body_bit_layer = self.body_bit_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba));
            self.tyre_smoke_layer = self.tyre_smoke_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba));
            self.glass_layer = self.glass_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba));
            // FUN_001D5B08: FUN_0052ECB8(2, 0x80), Cs·As + Cd.
            // FUN_00453440: blend preset 0 ((Cs − Cd)·As + Cd), no depth write.
            self.track_layer = self.track_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba));
            self.spark_layer = self.spark_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, *w, *h, rgba));
            self.exhaust_layer = self.exhaust_texture.as_ref().map(|(w, h, rgba)| {
                // BlendSet 2 → FUN_0052ECB8(2): Cs·As + Cd.
                renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, *w, *h, rgba)
            });
            self.neon_layers = (self.neon_textures.len() == 2).then(|| {
                // FUN_002FFD08 draws with FUN_0052ECB8(2, 0x80): GS ALPHA 0x48, Cs·As + Cd (additive).
                let mut l = |t: &(u32, u32, Vec<u8>)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, t.0, t.1, &t.2);
                let a = l(&self.neon_textures[0]);
                (a, l(&self.neon_textures[1]))
            });
            self.marker_layer = (!self.marker_parts.is_empty()).then(|| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, 1, 1, &[255, 255, 255, 255]));
            // FUN_00253F48: FUN_0052ECB8(2, 0x80), Cs·As + Cd, at the end of phase 4 into its target.
            self.reflection_layer = self.reflection_texture.as_ref().map(|(w, h, rgba)| {
                let l = renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, *w, *h, rgba);
                renderer.set_reflection(l, true);
                l
            });
            // FUN_00252520's sprite state FUN_0052ECB8(2, 0x80): Cs·As + Cd.
            self.prop_glow_layers = (self.glow_textures.len() == 4).then(|| {
                let mut l = |t: &(u32, u32, Vec<u8>)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, t.0, t.1, &t.2);
                let a = l(&self.glow_textures[2]);
                (a, l(&self.glow_textures[3]))
            });
            self.glow_layers = (self.glow_textures.len() == 4).then(|| {
                let mut l = |t: &(u32, u32, Vec<u8>)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Additive, 0.0, t.0, t.1, &t.2);
                let a = l(&self.glow_textures[0]);
                (a, l(&self.glow_textures[1]))
            });
            // FUN_00564DF0: FUN_0052ECB8(0, 0x80) normal blend, ZTST GEQUAL, no z write.
            self.rain_layer = self.rain_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba));
            // FUN_00568BF0: lighting, z write and fog off, FUN_0052ECB8(0, 0x80) normal blend (the depth test as the
            // rain's draw left it).
            self.snow_layer = self.snow_texture.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, *w, *h, rgba));
            // The pickups: the glow FUN_0052ECB8(2) additive; the icon, the bubble and the fan after FUN_00553D70's
            // FUN_0052ECB8(0) normal blend.
            self.pickup_layers = self
                .pickup_textures
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    let kind = if k == 0 { mc3_render::DynKind::Additive } else { mc3_render::DynKind::Blend };
                    t.as_ref().map(|(w, h, rgba)| renderer.add_dynamic_layer(device, queue, kind, 0.0, *w, *h, rgba))
                })
                .collect();
            if !self.pickup_textures.is_empty() {
                self.pickup_layers.push(Some(renderer.add_dynamic_layer(device, queue, mc3_render::DynKind::Blend, 0.0, 1, 1, &[255, 255, 255, 255])));
            }
            // The view draw's calls after the frame-buffer glow (FUN_001CD4B0 at 0x511C18): the particle fog
            // (FUN_001D38B0 → FUN_001D3FC8, 0x511C30), the glow lists (FUN_00252520, 0x511C38), the sparks
            // (FUN_001D5B08, 0x511CE8) and the race's vt+0xA8 (0x511D68: the pickups); the rain (FUN_00564DF0, 0x511C9C)
            // comes between the glow lists and the sparks.
            let after: Vec<mc3_render::DynLayerId> = [self.fog_layers.map(|(a, b)| [a, b]), self.prop_glow_layers.map(|(a, b)| [a, b]), self.glow_layers.map(|(a, b)| [a, b])]
                .into_iter()
                .flatten()
                .flatten()
                .chain(self.rain_layer)
                .chain(self.snow_layer)
                .chain(self.spark_layer)
                .chain(self.pickup_layers.iter().flatten().copied())
                .collect();
            for l in after {
                renderer.set_after_glow(l, true);
            }
            // The sun (FUN_0024FFB0, 0x511D48) comes between the sparks and the pickups; its texture is the glow
            // manager's `fx_hlight_glow` (+0x128).
            for l in self.pickup_layers.iter().flatten() {
                renderer.set_after_sun(*l, true);
            }
            if let Some((w, h, rgba)) = self.glow_textures.first() {
                renderer.set_sun_texture(device, queue, *w, *h, rgba);
            }
            self.layers_dirty = false;
        }
        // FUN_001F2A90: one strip per paper, UVs of its tile in the 8 × 8 sheet, colour in the PS2 scale.
        let quads: Vec<mc3_render::DynQuad> = self.debris.as_ref().map_or_else(Vec::new, |d| {
            d.papers
                .particles
                .iter()
                .map(|p| {
                    let (corners, c) = d.papers.quad(p);
                    let (col, row) = ((p.tile % 8) as f32, (p.tile / 8) as f32);
                    let (u0, v0, u1, v1) = (col / 8.0, row / 8.0, (col + 1.0) / 8.0, (row + 1.0) / 8.0);
                    mc3_render::DynQuad {
                        corners,
                        uv: [[u0, v0], [u1, v0], [u0, v1], [u1, v1]],
                        color: [c[0] as f32 / 128.0, c[1] as f32 / 128.0, c[2] as f32 / 128.0, c[3] as f32 / 128.0],
                    }
                })
                .collect()
        });
        if let Some(id) = self.debris_layer {
            renderer.set_dynamic_quads(device, id, &quads);
        }
        // FUN_001D3FC8: camera-facing sprites (radius `m_particleSize`, frame 0), nearest first, normal or additive.
        // The view draw calls FUN_001D38B0 (0x511C30) only while the session has one local player (+0x50 = 1).
        if let (Some(_), Some((normal, additive))) = (&self.fog, self.fog_layers) {
            if !self.local_controls.is_empty() {
                renderer.set_dynamic_quads(device, normal, &[]);
                renderer.set_dynamic_quads(device, additive, &[]);
            }
        }
        if let (Some(pack), Some((normal, additive)), true) = (&self.fog, self.fog_layers, self.local_controls.is_empty()) {
            let (proj, view, eye) = self.camera_matrices(aspect);
            let vp = proj * view;
            let inv = view.inverse();
            let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
            let mut by_kind: [Vec<mc3_render::DynQuad>; 2] = [Vec::new(), Vec::new()];
            let visible = |min: Vec3, max: Vec3| sphere_in_frustum(&vp, (min + max) * 0.5, (max - min).length() * 0.5);
            for (add, list) in particlefog::sprites(pack, eye, &view, visible, |c, r| self.occluder_view.occluded(c, r)) {
                for s in list {
                    // VU1 program 21 (MSCAL 0x0C) offsets the clip-space centre by the corner table FUN_0052C998
                    // builds: (±0.25·P00, ±0.25·P11) × the sprite's w (here m_particleSize) at rotation 0, i.e. a
                    // view-aligned square of half-size 0.25 × m_particleSize at the centre's depth (vu1.md).
                    let half = 0.25 * s.radius;
                    let (r, u) = (right * half, up * half);
                    let c = s.rgba;
                    by_kind[add as usize].push(mc3_render::DynQuad {
                        corners: [s.position - r + u, s.position + r + u, s.position - r - u, s.position + r - u],
                        uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
                        color: [c[0] as f32 / 128.0, c[1] as f32 / 128.0, c[2] as f32 / 128.0, c[3] as f32 / 128.0],
                    });
                }
            }
            renderer.set_dynamic_quads(device, normal, &by_kind[0]);
            renderer.set_dynamic_quads(device, additive, &by_kind[1]);
        }
        // The rain (FUN_00512600 → FUN_00564F30, then FUN_00564DF0 → FUN_00565DE8 at 0x511C9C): the view's ground
        // frame is the target car's (its draw object +0xE0, FUN_002F7F80: `neon::ground_frame`) with its speed +0xB0,
        // or, without a car, the frame of a probe from the camera + 0.5 to − 30 with speed 0.
        if let (Some(layer), true) = (self.rain_layer, self.rain.is_some()) {
            let (proj, view, eye) = self.camera_matrices(aspect);
            let back = view.inverse().z_axis.truncate();
            let world = self.world.as_ref();
            let probe = |a: Vec3, b: Vec3| world.and_then(|w| w.segment_probe(a, b));
            let (frame_z, speed) = match (&self.car, world) {
                (Some(car), Some(w)) => {
                    let body = &w.physics.bodies[car.chassis];
                    let rot = glam::Mat3::from_quat(*body.rotation());
                    let from = body.translation() + Vec3::new(0.0, 0.5, 0.0);
                    let filter = rapier3d::prelude::QueryFilter::default().exclude_rigid_body(car.chassis);
                    let hit = w
                        .physics
                        .cast_ray_and_get_normal(&rapier3d::prelude::Ray::new(from, -Vec3::Y), 3.5, true, filter)
                        .map(|(_, h)| (from - Vec3::Y * h.time_of_impact, h.normal, h.time_of_impact / 3.5));
                    (neon::ground_frame(rot, hit).map_or(rot.z_axis, |(f, _, _)| f.z_axis), car.speed(w))
                }
                _ => {
                    let hit = probe(eye + Vec3::new(0.0, 0.5, 0.0), eye - Vec3::new(0.0, 30.0, 0.0));
                    (hit.map_or(back, |(_, n)| n.cross(back).cross(n)), 0.0)
                }
            };
            let players = 1 + self.local_controls.len() as i32;
            let dt = self.frame_dt;
            let mut wind = rain::WIND.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(r) = &mut self.rain {
                r.update(dt, rain::CameraRows { back, position: eye }, frame_z, speed, players, probe, &mut sound::GameRand::shared(), &mut wind);
                let inv = view.inverse();
                let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
                let quads: Vec<mc3_render::DynQuad> = r
                    .sprites()
                    .into_iter()
                    .map(|(p, rx, ry, c)| {
                        let (r, u) = (right * rx, up * ry);
                        mc3_render::DynQuad {
                            corners: [p - r + u, p + r + u, p - r - u, p + r - u],
                            uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
                            color: [c[0] as f32 / 128.0, c[1] as f32 / 128.0, c[2] as f32 / 128.0, c[3] as f32 / 128.0],
                        }
                    })
                    .collect();
                renderer.set_dynamic_quads(device, layer, &quads);
                // The snow object (FUN_00512600: the rain centre +0x1474 into +0xA4, then FUN_005688E0; its draw
                // FUN_00568BF0 at 0x511CC0 only while the rain object is not under cover, +0x14C0).
                if let (Some(s), Some(snow_layer)) = (&mut self.snow, self.snow_layer) {
                    let mut rand = sound::GameRand::shared();
                    s.update(dt, &mut rand);
                    let quads: Vec<mc3_render::DynQuad> = if r.under_cover {
                        Vec::new()
                    } else {
                        s.follow(r.centre, &mut rand);
                        let vp = proj * view;
                        s.quads(r.centre.y, right, up, |c, radius| sphere_in_frustum(&vp, c, radius))
                            .into_iter()
                            .map(|(corners, uv, c)| mc3_render::DynQuad { corners, uv, color: [c[0] as f32 / 128.0, c[1] as f32 / 128.0, c[2] as f32 / 128.0, c[3] as f32 / 128.0] })
                            .collect()
                    };
                    renderer.set_dynamic_quads(device, snow_layer, &quads);
                }
            }
        }
        if let Some((field, scene, Some(id))) = &self.reflectors {
            let (proj, view, eye) = self.camera_matrices(aspect);
            let ambient = self.env.map(|e| Vec3::from(e.ambient)).unwrap_or(Vec3::ZERO);
            let (studs, colors) = field.studs(&reflectors::View { camera: eye, view_proj: proj * view, tan_half_fov: 1.0 / proj.y_axis.y, ambient });
            // One stud per slot, each slot holding the model's instances.
            let per = scene.instances.len() / field.capacity.max(1);
            let base: Vec<glam::Mat4> = scene.instances[..per].iter().map(|i| i.transform).collect();
            let mats: Vec<glam::Mat4> = studs.iter().flat_map(|m| base.iter().map(move |b| *m * *b)).collect();
            let cols: Vec<[f32; 4]> = colors.iter().flat_map(|c| std::iter::repeat_n(*c, per)).collect();
            renderer.set_instances_colored(queue, *id, &mats, &cols);
        }
        if let (Some(props), Some(world), Some(id)) = (&mut self.props, &mut self.world, self.city_model)
            && let Some(transforms) = props.update(world)
        {
            renderer.set_instances(queue, id, &transforms);
        }
        if let (Some(props), Some(world), Some((_, Some(id)))) = (&mut self.race_props, &mut self.world, self.banger_models.first())
            && let Some(transforms) = props.update(world)
        {
            renderer.set_instances(queue, *id, &transforms);
        }
        // The glow manager's queue for this frame (FUN_00251AA8 entries and far sprites).
        // mcGlow +0x1FC: one buffer per local player.
        let glow_players = self.local_controls.len() + 1;
        let (mut glow_entries, mut glow_far) = (Vec::new(), Vec::new());
        let tan_half = 1.0 / proj.y_axis.y;
        // The road reflection list (mcGlow +0x129C0, FUN_00251AA8's flag-0x10 entries), drawn into phase 4's target by
        // FUN_00253F48 after the phase's renderers and then emptied: the sun's entry (queued after pass 4, so it is
        // drawn with the next frame's list, first), then pass 4's renderers in slot order: the props (slot 4), the
        // traffic (slot 6), the cars (slot 10).
        let road_view = {
            let inv = view.inverse();
            glow::RoadView {
                eye: inv.w_axis.truncate(),
                eye_z_y: inv.z_axis.y,
                cut: self.env.and_then(|e| e.lamps).map_or(0.4, |l| l.fov),
                road: self.env.map_or((0.0, 0.0, 0.0), |e| e.road),
            }
        };
        let mut road_list = Vec::new();
        if let Some(p) = self.env.as_ref().and_then(|e| e.sun.as_ref()).filter(|p| p.drawn()) {
            let far = mc3_render::sun::far_plane(proj);
            road_list.push(glow::sun_reflection(mc3_render::sun::position(p, road_view.eye, far), road_view.eye, road_view.eye_z_y, glam::Vec4::from(p.color2), road_view.road));
        }
        // The view draw's order (FUN_005116C0): the pass loop FUN_0024A810 (passes 1 .. 0x800, renderer slots 0 .. 17 in
        // each), so traffic (pass 1), props (0x200), cars (0x400); then the race's markers (vt+0x118).
        let mut marker_glows = Vec::new();
        // Checkpoint markers (FUN_003CB6E8): hidden markers get a zero matrix; the colours follow mem 42 (markers::mem42).
        if let Some((progress, _)) = &self.race {
            let camera = view.inverse().w_axis.truncate();
            let n = progress.checkpoints.len();
            let mut mats = vec![vec![glam::Mat4::ZERO; n]; 5];
            let mut cols = vec![vec![[0.0f32; 4]; n]; 5];
            let mut discs = Vec::new();
            for (k, cp) in progress.checkpoints.iter().enumerate() {
                let Some(part) = self.marker_parts.get(k) else { continue };
                if part.state == 3 {
                    continue;
                }
                let f = markers::distance_fade(cp.position.distance_squared(camera));
                let p = markers::place(&self.marker_style, cp.position, markers::FLARE_HEIGHT, camera, part.alpha());
                // The icon (FUN_003CB6E8): not for race types 21 / 22, nor on the last checkpoint of the final lap;
                // aimed at the next checkpoint (checkpoint 0 for the last); colour `m_iconColor` × a', a' =
                // clamp(icon alpha, 0, 1) (1 on the last checkpoint) × f; alpha × the part alpha (GU-48).
                let kind = progress.race_type;
                let last = k + 1 == n;
                let final_lap = progress.racer.passed + 1 >= n && progress.racer.laps_left < 2;
                let shown = !(kind == 21 || kind == 22) && (!last || !final_lap) && (progress.unordered() || kind != 1);
                // The icon is occluder-tested at the marker position with radius 2.2.
                if shown && 0.0 < f && !self.occluder_view.occluded(cp.position, 2.2) {
                    let target = if last { progress.checkpoints[0].position } else { progress.checkpoints[k + 1].position };
                    let ic = self.marker_style.icon_color;
                    let a = if last { 1.0 } else { ic.w.clamp(0.0, 1.0) } * f;
                    mats[3][k] = markers::arrow(&self.marker_style, cp.position, target, self.clock, progress.unordered());
                    cols[3][k] = [ic.x * a * 255.0 / 128.0, ic.y * a * 255.0 / 128.0, ic.z * a * 255.0 / 128.0, ic.w * a * part.alpha()];
                    // Pass 2: `basecolor 255` (GS 0x80 after the halving, ×1 under modulate), no fade.
                    mats[4][k] = mats[3][k];
                    cols[4][k] = [1.0; 4];
                }
                // The discs: the base sphere (marker +0xE4 = the position, radius e) must pass the occluder test.
                if 0.003 < f && !self.occluder_view.occluded(cp.position, cp.radius) {
                    // FUN_003C9E30's probe (marker position ± 1 m) for the disc frame.
                    let from = cp.position + Vec3::Y;
                    let normal = self.world.as_ref().and_then(|w| {
                        w.physics
                            .cast_ray_and_get_normal(&rapier3d::prelude::Ray::new(from, -Vec3::Y), 2.0, true, rapier3d::prelude::QueryFilter::exclude_dynamic())
                            .map(|(_, h)| h.normal)
                    });
                    discs.extend(markers::discs(&self.marker_style, markers::ground_rows(normal), cp.position, markers::INNER_RADIUS, cp.radius, part.alpha().clamp(0.0, 1.0), f));
                }
                // The flares: DAT_70000080 = `m_smoke1Color`, DAT_70000098 alpha = the part alpha (no distance fade).
                let c = markers::mem42(self.marker_style.smoke1, p.alpha);
                for (slot, m) in [p.flare, p.top, p.short].into_iter().enumerate() {
                    if let Some(m) = m {
                        mats[slot][k] = m;
                        cols[slot][k] = c;
                    }
                }
                // The glow (FUN_00255458): at the billboard position plus rand·0.1 along its x row, colour
                // min(`m_innerDiscColor1`·3, 1) with alpha 1, size 0.4 + 0.2·rand, flags 3, queue 0xC0, the range
                // DAT_00615B14 = 300 for the call.
                let jitter = self.debris_rand.next() as f32 * 3.0517578e-05 * 0.1;
                let to_eye = Vec3::new(camera.x - cp.position.x, 0.0, camera.z - cp.position.z).normalize_or_zero();
                let x_row = Vec3::new(-to_eye.z, 0.0, to_eye.x);
                let pos = cp.position + x_row * jitter;
                let size = self.debris_rand.next() as f32 * 3.0517578e-05 * 0.2 + 0.4;
                let col = (self.marker_style.inner_disc1 * 3.0).min(glam::Vec4::ONE).truncate().extend(1.0);
                let mut rec = glow::Record { colors: [col; 4], position: pos, star_size: size, soft_size: size, star_raise: 0.0, soft_raise: 0.0, intensity: 1.0, distance: pos.distance(camera), fixed: false, flags: 3, second: 0.02, ..Default::default() };
                glow::face(&mut rec, camera, 0.4);
                marker_glows.push(rec);
            }
            for (slot, (scene, id)) in self.marker_models.iter().enumerate() {
                let Some(id) = id else { continue };
                let per = scene.instances.len() / n.max(1);
                let base: Vec<glam::Mat4> = scene.instances[..per].iter().map(|i| i.transform).collect();
                let m: Vec<glam::Mat4> = mats[slot].iter().flat_map(|m| base.iter().map(move |b| *m * *b)).collect();
                let c: Vec<[f32; 4]> = cols[slot].iter().flat_map(|c| std::iter::repeat_n(*c, per)).collect();
                renderer.set_instances_colored(queue, *id, &m, &c);
            }
            if let Some(layer) = self.marker_layer {
                renderer.set_dynamic_triangles(device, layer, &discs);
            }
        }
        // The pickups (manager vt FUN_00551970 → FUN_00552258 → FUN_00553A20): blocks within ±4 of the camera's with one
        // local player (±2 in split screen; the city manager's +0x1C → +0x34 byte, which would force 2, is 0 in every
        // shipped city pack).
        if let Some(pk) = &mut self.pickups {
            let inv = view.inverse();
            let (camera, right, up) = (inv.w_axis.truncate(), inv.x_axis.truncate(), inv.y_axis.truncate());
            let range = if glow_players == 1 { 4 } else { 2 };
            let skip_last = self.race.as_ref().is_some_and(|(p, _)| p.racer.laps_left < 2 && p.racer.passed & 0xFF != 0);
            let physics = self.world.as_ref().map(|w| &w.physics);
            // FUN_00552258's probe: the world ray query (every body) from the position down by 1.3 × `Height`.
            let probe = |q: Vec3, len: f32| {
                physics.is_some_and(|ph| ph.cast_ray(&rapier3d::prelude::Ray::new(q, -Vec3::Y), len, true, rapier3d::prelude::QueryFilter::default()).is_some())
            };
            let shown = pk.visible(camera, range, skip_last, &probe);
            let mut tris: Vec<Vec<mc3_render::DynTri>> = vec![Vec::new(); self.pickup_layers.len()];
            let n = pk.list.len().max(1);
            let mut mats = vec![glam::Mat4::ZERO; n];
            let mut cols = vec![[0.0f32; 4]; n];
            for (i, grounded) in shown {
                let r = &pk.list[i];
                let Some(t) = self.pickup_tunes.get(r.kind as usize) else { continue };
                let d = pickups::draw(t, r.position, grounded, camera, right, up);
                if let Some(v) = tris.get_mut(0) {
                    v.extend(d.glow);
                }
                if let Some(v) = tris.get_mut(1) {
                    v.extend(d.bubble);
                }
                if let Some(v) = tris.get_mut(2 + r.kind as usize) {
                    v.extend(d.icon);
                }
                if let Some(v) = tris.last_mut() {
                    v.extend(d.fan);
                }
                mats[i] = d.model;
                cols[i] = d.tint;
            }
            for (layer, t) in self.pickup_layers.iter().zip(&tris) {
                if let Some(layer) = layer {
                    renderer.set_dynamic_triangles(device, *layer, t);
                }
            }
            if let Some((scene, Some(id))) = &self.pickup_model {
                let base: Vec<glam::Mat4> = scene.instances.iter().map(|i| i.transform).collect();
                let per = base.len();
                let m: Vec<glam::Mat4> = mats.iter().flat_map(|m| base.iter().map(move |b| *m * *b)).collect();
                let c: Vec<[f32; 4]> = cols.iter().flat_map(|c| std::iter::repeat_n(*c, per)).collect();
                renderer.set_instances_colored(queue, *id, &m, &c);
            }
        }
        // The racers' world icons (race slot +0x11C, FUN_003DB3E8, before the markers): unless paused (DAT_00616330,
        // cleared by the pause state's FUN_001A3AA8) or the HUD is off (manager +0x98), `fx_opponent_icon` (type 1)
        // over each AI racer whose car is not a ghost (+0x139), then over every other local player (colour 0, no
        // team session). Split-screen views share player 0's set.
        if let (Some((scene, Some(id))), Some(w)) = (&self.icon_model, &self.world) {
            let eye = view.inverse().w_axis.truncate();
            let per = scene.instances.len();
            let slots = self.opponents.len().max(1);
            let mut mats = vec![glam::Mat4::ZERO; slots];
            let mut cols = vec![[0.0f32; 4]; slots];
            if self.hud_on && !self.hud_paused {
                let ai = self.opponents.iter().filter(|o| o.local.is_none() && !o.car.ghost).map(|o| (&o.car, icons::racer_color(o.cop)));
                let locals = self.opponents.iter().filter(|o| o.local.is_some()).map(|o| (&o.car, 0));
                for (k, (car, color)) in ai.chain(locals).enumerate().take(slots) {
                    let pos = car.pose(w).w_axis.truncate();
                    let d = pos.distance(eye);
                    mats[k] = icons::matrix(pos, car.bound_top(), self.clock, icons::scale(d, tan_half));
                    let c = self.icon_params.colors[color];
                    cols[k] = markers::mem42(glam::Vec4::new(c.x, c.y, c.z, c.w * icons::fade(d)), 1.0);
                }
            }
            let base: Vec<glam::Mat4> = scene.instances.iter().map(|i| i.transform).collect();
            let m: Vec<glam::Mat4> = mats.iter().flat_map(|m| base.iter().map(move |b| *m * *b)).collect();
            let c: Vec<[f32; 4]> = cols.iter().flat_map(|c| std::iter::repeat_n(*c, per)).collect();
            renderer.set_instances_colored(queue, *id, &m, &c);
        }
        // The body chunks (FUN_001BF960 → vt+0xC FUN_001C0128 per buffer, skipped with no live chunk).
        for (k, (scene, id)) in self.chunk_models.iter().enumerate() {
            let (Some(id), Some(b)) = (id, self.chunks.buffers.get(k)) else { continue };
            let per = scene.instances.len() / chunks::RING;
            let base: Vec<glam::Mat4> = scene.instances[..per].iter().map(|i| i.transform).collect();
            let hidden = glam::Mat4::from_scale(Vec3::ZERO);
            let m: Vec<glam::Mat4> = b.chunks.iter().flat_map(|c| {
                let t = if b.live == 0 { hidden } else { chunks::transform(c) };
                base.iter().map(move |x| t * *x)
            }).collect();
            renderer.set_instances_colored(queue, *id, &m, &vec![chunks::COLOR; m.len()]);
        }
        // The traffic draw's rig (FUN_0022AEC8 pass 1, per car and view): a car is drawn unless its sphere (position
        // +0x64, pool radius +0x270) is outside the frustum (FUN_0039C5C0 = 0), its view depth |z| is beyond the draw
        // distance FUN_00229C00 (a pooled car: DAT_006B7BC4 = DAT_006157D0, 200 m in play; doubled behind the front end)
        // or the occluders hide it (FUN_0039E8E0); a drawn car's rig is refreshed (FUN_00258750(mAmbientVehicleModifier,
        // rig +0x1A0, +0x64, n = 3); the tweak constant / radius 0.1 / 20 after the first player update).
        if let (Some(t), Some(grid), Some((params, intensity))) = (&mut self.traffic, &self.light_grid, &self.rig_params) {
            let q = lightrig::RigParams { tweak_constant: 0.1, tweak_radius: 20.0, ..*params };
            for (slot, p, r) in t.rig_cars() {
                let depth = (view * p.extend(1.0)).z.abs();
                if depth <= 200.0 && sphere_in_frustum(&(proj * view), p, r) && !self.occluder_view.occluded(p, r) {
                    let rig = grid.rig(&q, p, *intensity, 3);
                    t.set_rig_scale(slot, ((rig.colors[0] + rig.colors[1] + rig.colors[2]) * 0.75 + rig.ambient).clamp(Vec3::ZERO, Vec3::ONE));
                }
            }
        }
        // The traffic cars' lamps (FUN_0022AEC8, pass 1 of the traffic renderer, slot 6, within 500 m, unless the car's sphere (position, pool +0x270) is
        // occluded; the frustum half of the gate, FUN_0039C5C0, only drops lamps that are off screen anyway).
        if let (Some(lamp), Some(t)) = (self.env.and_then(|e| e.lamps), &self.traffic) {
            let eye = view.inverse().w_axis.truncate();
            for (pool, world, signal, tint, tail) in t.lamp_cars() {
                if 500.0 <= world.w_axis.truncate().distance(eye) || t.models.get(pool).is_some_and(|m| self.occluder_view.occluded(world.w_axis.truncate(), m.radius)) {
                    continue;
                }
                let Some(lamps) = self.traffic_lamps.get(pool) else { continue };
                for (mut rec, cut) in lamps.lamps(world, signal, tint, self.clock, &lamp, tail) {
                    rec.distance = rec.position.distance(eye);
                    glow::face(&mut rec, eye, cut);
                    glow::push(&rec, 300.0, tan_half, glow_players, &mut glow_entries, &mut glow_far);
                }
            }
        }
        // Pass 4 runs after pass 1, so FUN_00251AA8's entries cap for its reflections sees the traffic lamps only.
        let pass4_full = 350 / glow_players <= glow_entries.len();
        // The prop lights (FUN_0038C520 pass 0x200 → FUN_00259FA0 per light).
        if let Some((pg, par)) = &mut self.prop_glows {
            // FUN_0038CEF0: last frame's collected props follow their physics bodies.
            let mut moved = match (&self.props, &self.world) {
                (Some(p), Some(w)) => p.moved(w),
                _ => Default::default(),
            };
            if let (Some(p), Some(w)) = (&self.race_props, &self.world) {
                moved.extend(p.moved(w));
            }
            pg.follow(&moved, !self.local_controls.is_empty());
            let vp = proj * view;
            let occ = &self.occluder_view;
            let v = propglow::View {
                eye: view.inverse().w_axis.truncate(),
                view,
                in_frustum: &|c, r| sphere_in_frustum(&vp, c, r),
                occluded: &|c, r| occ.occluded(c, r),
                split: !self.local_controls.is_empty(),
                clock: self.clock,
                cut: self.env.and_then(|e| e.lamps).map_or(0.4, |l| l.fov),
                range: 300.0,
                tan_half,
            };
            // Pass 4 (before pass 0x200): the glow entries hold the traffic lamps (pass 1).
            pg.reflections(&v, &road_view, pass4_full, &mut road_list);
            pg.queue(&v, par, glow_players, &mut glow_entries, &mut glow_far);
        }
        // FUN_0025A550 (the city draw's lists) and the props' collection for the mesh passes, for this view.
        let occ = std::mem::take(&mut self.occluder_view);
        self.update_city_vis(renderer, 0, (proj, view, view.inverse().w_axis.truncate()), &occ);
        self.occluder_view = occ;
        // The car lamps (FUN_0030FE30 from the car draw, pass 0x400 of the car renderer, slot 10), each record faced
        // with its cut and queued, in the renderer's list order: each car joins at the head when built (FUN_002F6BF8 →
        // FUN_0024AFE0), the AI racers first (FUN_00401D70, racer order) and then the local players (FUN_00519888, slot
        // order), so the last local player draws first and the first AI racer last. The opponents' records use the
        // `…Opponent` alphas and sizes, no flag 0x20.
        if let (Some(lamp), Some(world)) = (self.env.and_then(|e| e.lamps), &self.world) {
            let eye = view.inverse().w_axis.truncate();
            let mut queue_car = |recs: Vec<(glow::Record, f32)>| {
                for (mut rec, cut) in recs {
                    rec.distance = rec.position.distance(eye);
                    glow::face(&mut rec, eye, cut);
                    glow::push(&rec, 300.0, tan_half, glow_players, &mut glow_entries, &mut glow_far);
                }
            };
            let mut locals: Vec<&OpponentCar> = self.opponents.iter().filter(|o| o.local.is_some()).collect();
            locals.sort_by_key(|o| std::cmp::Reverse(o.local));
            for o in locals {
                queue_car(o.lights.lamps(o.car.pose(world), o.head_color, &lamp, false));
            }
            if let (Some(l), Some(car)) = (&self.car_lights, &self.car) {
                queue_car(l.lamps(car.pose(world), self.head_color, &lamp, true));
            }
            for o in self.opponents.iter().rev().filter(|o| o.local.is_none()) {
                queue_car(o.lights.lamps(o.car.pose(world), o.head_color, &lamp, false));
            }
        }
        // The checkpoint markers' glows, queued after the pass loop (race vt+0x118 from the view draw; glow.md "FUN_00251AA8 in detail").
        for rec in &marker_glows {
            glow::push(rec, 300.0, tan_half, glow_players, &mut glow_entries, &mut glow_far);
        }
        if let Some((star3, cone4)) = self.prop_glow_layers {
            let inv = view.inverse();
            let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
            let cond = self.env.map(|e| e.glow).unwrap_or_default();
            renderer.set_dynamic_triangles(device, star3, &glow::glowstar(&glow_entries, &cond, right, up));
            renderer.set_dynamic_triangles(device, cone4, &glow::cone(&glow_entries, &cond, right, up));
        }
        if let Some((soft_layer, star_layer)) = self.glow_layers {
            let inv = view.inverse();
            let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
            let cond = self.env.map(|e| e.glow).unwrap_or_default();
            renderer.set_dynamic_triangles(device, soft_layer, &glow::soft(&glow_entries, &glow_far, &cond, right, up));
            renderer.set_dynamic_triangles(device, star_layer, &glow::star(&glow_entries, &cond, right, up));
        }
        if let (Some(fx), Some(layer)) = (&self.wheel_fx, self.wheel_fx_layer) {
            let inv = view.inverse();
            let sheet = self.debris_texture.as_ref().map_or((256, 256), |(w, h, _)| (*w, *h));
            let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
            let mut tris = fx.triangles(right, up, sheet);
            // The racers' own systems (each owner draws its +0x40), after the player's.
            for o in &self.opponents {
                if let Some(w) = &o.wheel_fx {
                    tris.extend(w.triangles(right, up, sheet));
                }
            }
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        // The slipstream trails (FUN_00566EC8 from the car draw): the local player's car's, and the one of the car the
        // player drafts (its +0x44 the player and the player's +0x48 that car).
        if let (Some(layer), Some(car)) = (self.trail_layer, &self.car) {
            let inv = view.inverse();
            let (eye, cam_z) = (inv.w_axis.truncate(), inv.z_axis.truncate());
            let mut tris = Vec::new();
            if let Some(s) = &car.slipstream {
                s.trail.triangles(eye, cam_z, &mut tris);
            }
            if let Some(s) = self.player_leader.and_then(|i| self.opponents.get(i)).and_then(|o| o.car.slipstream.as_ref()) {
                s.trail.triangles(eye, cam_z, &mut tris);
            }
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        // The impact sparks (FUN_001D5B08), facing the camera like the exhaust's sprites (sprite program 4).
        // The tyre tracks (FUN_00453440 after the scene loop): every racer car's trails.
        if let Some(layer) = self.track_layer {
            let mut tris = Vec::new();
            for sim in self.car.iter().chain(self.opponents.iter().map(|o| &o.car)).filter_map(|c| c.sim.as_ref()) {
                sim.tracks.triangles(&mut tris);
            }
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        if let Some(layer) = self.spark_layer {
            let inv = view.inverse();
            let sprites = self.sparks.sprites(&self.spark_list, proj * view, self.spark_streaks);
            let mut tris = Vec::new();
            exhaust::billboards(&sprites, inv.x_axis.truncate(), inv.y_axis.truncate(), 1, 1, &mut tris);
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        // The traffic tyre smoke (FUN_001F5770 sprites).
        if let (Some(layer), Some(g)) = (self.tyre_smoke_layer, &self.tyre_smoke) {
            let inv = view.inverse();
            let mut tris = Vec::new();
            exhaust::billboards(&g.sprites(self.frame_dt), inv.x_axis.truncate(), inv.y_axis.truncate(), 1, 1, &mut tris);
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        // The traffic window glass (FUN_001F5770 sprites).
        if let (Some(layer), Some(g)) = (self.glass_layer, &self.glass) {
            let inv = view.inverse();
            let mut tris = Vec::new();
            exhaust::billboards(&g.sprites(self.frame_dt), inv.x_axis.truncate(), inv.y_axis.truncate(), 1, 1, &mut tris);
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        // The traffic contact's body bits.
        if let (Some(layer), Some(g)) = (self.body_bit_layer, &self.body_bits) {
            let inv = view.inverse();
            let mut tris = Vec::new();
            exhaust::billboards(&g.sprites(self.frame_dt), inv.x_axis.truncate(), inv.y_axis.truncate(), 1, 1, &mut tris);
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        // The exhaust nitro sprites, facing the camera (the view's right / up rows).
        if let Some(layer) = self.exhaust_layer {
            let inv = view.inverse();
            let (right, up) = (inv.x_axis.truncate(), inv.y_axis.truncate());
            let all = || self.exhaust.iter().chain(self.opponents.iter().filter_map(|o| o.exhaust.as_ref()));
            let tris: Vec<_> = all().flat_map(|f| f.triangles(self.frame_dt, right, up)).collect();
            renderer.set_dynamic_triangles(device, layer, &tris);
            if let Some(smoke) = self.exhaust_smoke_layer {
                let mut tris: Vec<_> = all().flat_map(|f| f.smoke_triangles(self.frame_dt, right, up)).collect();
                // The water emitters (BlendSet 0, the same sheet).
                let water = || self.water.iter().chain(self.opponents.iter().filter_map(|o| o.water.as_ref()));
                tris.extend(water().flat_map(|w| w.triangles(self.frame_dt, right, up)));
                renderer.set_dynamic_triangles(device, smoke, &tris);
                if let Some(trail) = self.water_trail_layer {
                    let tris: Vec<_> = water().flat_map(|w| w.wake_triangles(self.frame_dt, right, up)).collect();
                    renderer.set_dynamic_triangles(device, trail, &tris);
                }
            }
        }
        // The traffic renderer's pass 4 (FUN_0022AEC8, slot 6): the lamps' reflections of each car pass 1 drew in this
        // view (byte +0x15C + view clear: depth within FUN_00229C00, in the frustum, not occluded).
        if let (Some(_), Some(t)) = (self.reflection_layer, &self.traffic) {
            let comp = |slot: usize| self.traffic_bodies.as_ref().and_then(|b| b.compressions(slot));
            let view_proj = proj * view;
            for c in t.reflection_cars(road_view.eye, 200.0, &comp) {
                let depth = (view * c.position.extend(1.0)).z.abs();
                if c.draw < depth || !sphere_in_frustum(&view_proj, c.position, c.radius) || self.occluder_view.occluded(c.position, c.radius) {
                    continue;
                }
                let Some(lamps) = self.traffic_lamps.get(c.pool) else { continue };
                for s in lamps.reflections(c.matrix, c.tail, c.ground_y, c.signal, c.parked, &road_view) {
                    glow::push_reflection(&mut road_list, pass4_full, Some(s));
                }
            }
        }
        // The car renderer's pass 4 (FUN_002FD818, slot 10, in its list order as the lamps): each car's light
        // reflections (FUN_00310BE8, car +0x108 = the ground frame's y, FUN_002F7F80: −10000 on a miss) and, with the
        // neon on, FUN_002FFD08 modes 1 and 4 (the neon's reflections); then the list is drawn (FUN_00253F48).
        if let Some(layer) = self.reflection_layer {
            if let Some(world) = &self.world {
                let entries_full = pass4_full;
                let ground_y = |c: &Car| car_ground_hit(world, c).map_or(-10000.0, |(p, _, _)| p.y + 0.05);
                let mut locals: Vec<&OpponentCar> = self.opponents.iter().filter(|o| o.local.is_some()).collect();
                locals.sort_by_key(|o| std::cmp::Reverse(o.local));
                let car_pass = |lights: &glow::CarLights, c: &Car, head: glam::Vec4, list: &mut Vec<particles::Sprite>| {
                    for s in lights.reflections(c.pose(world), ground_y(c), head, &road_view) {
                        glow::push_reflection(list, entries_full, Some(s));
                    }
                };
                for o in locals {
                    car_pass(&o.lights, &o.car, o.head_color, &mut road_list);
                }
                if let (Some(l), Some(car)) = (&self.car_lights, &self.car) {
                    car_pass(l, car, self.head_color, &mut road_list);
                    let rot = glam::Mat3::from_quat(*world.physics.bodies[car.chassis].rotation());
                    if let (Some(n), Some(sim)) = (&self.neon, &car.sim)
                        && let Some((lo, hi)) = hull_bounds(sim)
                        && 3 <= sim.wheels.len()
                        && let Some((frame, pos, p)) = neon::ground_frame(rot, car_ground_hit(world, car))
                    {
                        for s in neon::reflections(n, frame, pos, rot.y_axis, p, lo, hi, sim.wheels[0].centre, sim.wheels[2].centre, self.clock, &road_view) {
                            glow::push_reflection(&mut road_list, entries_full, Some(s));
                        }
                    }
                }
                for o in self.opponents.iter().rev().filter(|o| o.local.is_none()) {
                    car_pass(&o.lights, &o.car, o.head_color, &mut road_list);
                }
            }
            let inv = view.inverse();
            let mut tris = Vec::new();
            exhaust::billboards(&road_list, inv.x_axis.truncate(), inv.y_axis.truncate(), 1, 1, &mut tris);
            renderer.set_dynamic_triangles(device, layer, &tris);
        }
        // The neon underglow (FUN_002FFD08), from the car's matrix, its hull AABB and its left wheel hubs.
        if let (Some(n), Some((glow_layer, centre_layer)), Some(world), Some(car)) = (&self.neon, self.neon_layers, &self.world, &self.car) {
            if let Some(sim) = &car.sim
                && let Some((lo, hi)) = hull_bounds(sim)
                && 3 <= sim.wheels.len()
            {
                let rot = glam::Mat3::from_quat(*world.physics.bodies[car.chassis].rotation());
                match neon::ground_frame(rot, car_ground_hit(world, car)) {
                    Some((frame, pos, p)) => {
                        let g = neon::geometry(n, frame, pos, rot.y_axis, p, lo, hi, sim.wheels[0].centre, sim.wheels[2].centre, self.clock);
                        renderer.set_dynamic_triangles(device, glow_layer, &g.glow);
                        renderer.set_dynamic_triangles(device, centre_layer, &g.centre);
                    }
                    None => {
                        renderer.set_dynamic_triangles(device, glow_layer, &[]);
                        renderer.set_dynamic_triangles(device, centre_layer, &[]);
                    }
                }
            }
        }
        if let Some(t) = &self.trains {
            // The segment draw FUN_00213DD0 lights each car with its own rig: FUN_00258750(1.0, manager, rig, the car's
            // position, 3) (the tweak constant / radius 0.1 / 20 after the first player update), uploaded through the
            // hook DAT_00615D08 before the car's model draw (train.shadert, `fs_train`). No light grid: unset (unlit).
            let q = self.rig_params.as_ref().map(|(params, _)| lightrig::RigParams { tweak_constant: 0.1, tweak_radius: 20.0, ..*params });
            let mut rigs = Vec::new();
            for (i, m) in t.models.iter().enumerate() {
                if let Some(id) = m.id {
                    let per = t.nodes_per_car(i);
                    let mut index = Vec::new();
                    for car in t.car_matrices(i) {
                        let rig = self.light_grid.as_ref().zip(q.as_ref()).map(|(grid, q)| grid.rig(q, car.w_axis.truncate(), 1.0, 3));
                        rigs.push(rig.map(|r| (r.directions.map(|d| d.to_array()), r.colors.map(|c| c.to_array()), r.ambient.to_array())));
                        index.extend(std::iter::repeat_n(rigs.len() as u32, per));
                    }
                    renderer.set_instances_rigged(queue, id, &t.instance_transforms(i), &index);
                }
            }
            renderer.set_object_rigs(&rigs);
        }
        if let Some(t) = &mut self.traffic {
            // FUN_0022AEC8 pass 1 draws a car only when its view depth |z| is within the draw distance FUN_00229C00,
            // its sphere is in the frustum (FUN_0039C5C0) and the occluders leave it (FUN_0039E8E0) (traffic.md, GU-113 /
            // GU-114 / GU-115), and paints its `ambient_body` materials with the car's
            // base colour (FUN_0021F8E8 → FUN_003B8BD8).
            let eye = view.inverse().w_axis.truncate();
            let view_proj = proj * view;
            let ids: Vec<_> = t.models.iter().map(|m| m.id).collect();
            for (i, id) in ids.into_iter().enumerate() {
                if let Some(id) = id {
                    let mut transforms = t.instance_transforms(i, &view);
                    let per = t.nodes_per_car(i);
                    let mut colors = vec![[1.0; 4]; transforms.len()];
                    let cars = t.instance_cars(i, eye, 200.0);
                    let mut drawn = vec![false; cars.len()];
                    for (k, (active, p, r, d, paint)) in cars.into_iter().enumerate() {
                        let range = k * per..(k + 1) * per;
                        if !active || range.end > transforms.len() {
                            continue;
                        }
                        let depth = (view * p.extend(1.0)).z.abs();
                        if d < depth || !sphere_in_frustum(&view_proj, p, r) || self.occluder_view.occluded(p, r) {
                            transforms[range].fill(glam::Mat4::ZERO);
                        } else {
                            drawn[k] = true;
                            // The fade byte +0xBF: 0xFF to 0.75·D, then (D − depth) · 255 / (0.25·D); below 0x40 FUN_0021F8E8
                            // gets f = (255 − 4·b) / 255 (else 0) as `ambientBodyColorA`, alpha ((int)(f·255) + 1) >> 1.
                            let b = if depth <= d * 0.75 { 255 } else { ((d - depth) * (255.0 / (d - d * 0.75))) as i32 as u8 };
                            let f = if b < 0x40 { (255 - 4 * b as i32) as f32 / 255.0 } else { 0.0 };
                            let alpha = ((((f * 255.0) as i32) & 0xFF) + 1 >> 1) as f32 / 128.0;
                            let c = paint.unwrap_or(Vec3::ONE);
                            colors[range].fill([c.x, c.y, c.z, alpha]);
                        }
                    }
                    // Pass 0x10: the drop shadows (`CityTraffic::drop_shadows`; the node is not leaned with the body),
                    // cast against every collider but the car's own body (GU-131).
                    let (world, bodies) = (self.world.as_ref(), self.traffic_bodies.as_ref());
                    let mut cast = |slot: usize, from: Vec3, to: Vec3| -> Option<(f32, Vec3)> {
                        let world = world?;
                        let mut filter = rapier3d::prelude::QueryFilter::default();
                        if let Some(h) = bodies.and_then(|b| b.handle(slot)) {
                            filter = filter.exclude_rigid_body(h);
                        }
                        let len = from.y - to.y;
                        world
                            .physics
                            .cast_ray_and_get_normal(&rapier3d::prelude::Ray::new(from, -Vec3::Y), len, true, filter)
                            .map(|(_, h)| (from.y - h.time_of_impact, h.normal))
                    };
                    let shadows = t.drop_shadows(i, &view, &drawn, &mut cast);
                    let nodes = t.shadow_nodes(i).to_vec();
                    for (k, shadow) in shadows.into_iter().enumerate() {
                        for (j, _) in nodes.iter().enumerate().filter(|(_, s)| **s) {
                            if let Some(slot) = transforms.get_mut(k * per + j) {
                                *slot = shadow.unwrap_or(glam::Mat4::ZERO);
                            }
                        }
                    }
                    renderer.set_instances_colored(queue, id, &transforms, &colors);
                }
            }
        }
        // The traffic's loose parts (FUN_0022AEC8 after each car's body, 0x22C4B0..): an attached part with its car's
        // gate, a thrown one by its own sphere (radius 2) against the car's draw distance; each at the draw's GS base
        // colour.
        {
            let eye = view.inverse().w_axis.truncate();
            let view_proj = proj * view;
            let mut per: Vec<(Vec<glam::Mat4>, Vec<[f32; 4]>)> = vec![(Vec::new(), Vec::new()); self.part_models.len()];
            for d in self.traffic.as_ref().map(|t| t.part_draws(eye, 200.0)).unwrap_or_default() {
                let depth = (view * d.centre.extend(1.0)).z.abs();
                if d.distance < depth || !sphere_in_frustum(&view_proj, d.centre, d.radius) || self.occluder_view.occluded(d.centre, d.radius) {
                    continue;
                }
                if let Some((m, c)) = per.get_mut(d.model).filter(|(m, _)| m.len() < traffic_parts::COPIES) {
                    m.push(d.matrix);
                    c.push(d.colour.to_array());
                }
            }
            for ((scene, id), (mats, cols)) in self.part_models.iter().zip(per) {
                let Some(id) = id else { continue };
                let n = scene.instances.len() / traffic_parts::COPIES;
                let base: Vec<glam::Mat4> = scene.instances[..n].iter().map(|i| i.transform).collect();
                let mut m: Vec<glam::Mat4> = mats.iter().flat_map(|t| base.iter().map(move |b| *t * *b)).collect();
                let mut c: Vec<[f32; 4]> = cols.iter().flat_map(|c| std::iter::repeat_n(*c, n)).collect();
                m.resize(scene.instances.len(), glam::Mat4::ZERO);
                c.resize(scene.instances.len(), [1.0; 4]);
                renderer.set_instances_colored(queue, *id, &m, &c);
            }
        }
        if let Some(model) = self.car_model {
            let pov = self.car_body_hidden();
            renderer.set_visible(model, !pov);
            renderer.set_cloak(model, self.car.as_ref().is_some_and(|c| c.cloaked));
        }
        for o in &self.opponents {
            if let Some(model) = o.model {
                renderer.set_cloak(model, o.car.cloaked);
            }
        }
        if let Some(world) = &self.world {
            for OpponentCar { car: o, model, .. } in &self.opponents {
                if let Some(model) = model {
                    let body = &world.physics.bodies[o.chassis];
                    let m = glam::Mat4::from_rotation_translation(*body.rotation(), body.translation());
                    let mut transforms = o.instance_transforms_with(world, m);
                    o.hide_inside(&mut transforms, m, self.camera_matrices(aspect).2);
                    renderer.set_instances(queue, *model, &transforms);
                    // Damaged zones copied into its vinyl (FUN_002C8858).
                    if let Some(v) = o.vinyl.as_ref().filter(|v| v.dirty.replace(false)) {
                        renderer.update_texture(queue, *model, v.texture, &v.rgba());
                    }
                }
            }
        }
        if let (Some(world), Some(car), Some(model)) = (&self.world, &self.car, self.car_model) {
            let body = &world.physics.bodies[car.chassis];
            let (pos, rot) = (body.translation(), *body.rotation());
            let chassis = match self.prev_pose {
                Some((p0, r0)) => {
                    let a = self.alpha();
                    glam::Mat4::from_rotation_translation(r0.slerp(rot, a), p0.lerp(pos, a))
                }
                None => glam::Mat4::from_rotation_translation(rot, pos),
            };
            let mut transforms = car.instance_transforms_with(world, chassis);
            // The car's LOD (F-16): the level by view depth, frustum slope and viewing angle.
            let (proj, view, eye) = self.camera_matrices(aspect);
            car.apply_lod(&mut transforms, car.lod_level(chassis, view, eye, 1.0 / proj.x_axis.x));
            // Parts whose camera volume holds the eye (R-27).
            car.hide_inside(&mut transforms, chassis, eye);
            renderer.set_instances(queue, model, &transforms);
            // Damaged zones copied into the vinyl (FUN_002C8858).
            if let Some(v) = car.vinyl.as_ref().filter(|v| v.dirty.replace(false)) {
                renderer.update_texture(queue, model, v.texture, &v.rgba());
            }
            // The paint map's reflected city lights (FUN_002CE570 → FUN_00258B90(manager, car position, list, 10, 0)
            // and FUN_002CDE70 per light), redrawn each frame from the car's position and the camera.
            if let (Some((job, base, index)), Some(grid)) = (&self.car_paint, &self.light_grid) {
                let car_pos = chassis.w_axis.truncate();
                let spots: Vec<_> =
                    grid.strongest(car_pos, 10).iter().map(|l| mc3_assets::paint::light_spot(job, car_pos, l.position, eye)).collect();
                let mut map = base.clone();
                mc3_assets::paint::add_lights(&mut map, job, &spots);
                let rgba: Vec<u8> = map.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2], 255]).collect();
                renderer.update_texture(queue, model, *index, &rgba);
            }
        }
        // The riders (FUN_002E97A8, the rider's vt+0x14 from the car draw FUN_002FD818): the pose at the bike's matrix,
        // drawn below LOD 3 (FUN_002E9638 by the distance to the camera); the player's under the car rig's copy
        // (`lightrig::rider_rig`), hidden with the car body.
        let eye = self.camera_matrices(aspect).2;
        if let (Some(world), Some(car)) = (&self.world, &self.car) {
            let body = &world.physics.bodies[car.chassis];
            let (pos, rot) = (body.translation(), *body.rotation());
            let m = match self.prev_pose {
                Some((p0, r0)) => glam::Mat4::from_rotation_translation(r0.slerp(rot, self.alpha()), p0.lerp(pos, self.alpha())),
                None => glam::Mat4::from_rotation_translation(rot, pos),
            };
            let rig = match (&self.garage_cam, self.car_rig_par) {
                (Some(g), _) if self.garage => Some(lightrig::garage_rig(g.shared.ambient, g.shared.light_color, eye, pos)),
                (_, Some((_, y_offset, color))) if !self.garage && self.light_grid.is_some() && self.rig_params.is_some() => Some(self.car_rig.with_static_light(pos, eye, y_offset, color, car.cloaked)),
                _ => None,
            };
            let shown = !self.car_body_hidden();
            if let (Some(actor), Some(r)) = (&mut self.player_rider, &car.rider) {
                draw_rider(renderer, device, queue, actor, r, m, rig.map(|r| lightrig::rider_rig(&r)), shown && rider::lod(eye.distance(pos)) < 3);
            }
        }
        if let Some(world) = &self.world {
            for o in &mut self.opponents {
                let (Some(actor), Some(r)) = (&mut o.rider_draw, &o.car.rider) else { continue };
                let body = &world.physics.bodies[o.car.chassis];
                let m = glam::Mat4::from_rotation_translation(*body.rotation(), body.translation());
                draw_rider(renderer, device, queue, actor, r, m, None, rider::lod(eye.distance(body.translation())) < 3);
            }
        }
        // The HUD's 3D arrow (FUN_0029C2D0, each HUD draw): toward the race's point for the player (race vt+0xF0).
        self.hud_arrow_matrix = None;
        if let (Some((tune, _, Some(id))), Some((p, _))) = (&self.hud_arrow, &self.race) {
            let cps: Vec<(f32, f32, f32)> = p.checkpoints.iter().map(|c| (c.position.x, c.position.y, c.position.z)).collect();
            // FUN_002721E8 draws it only unpaused and outside race states 1, 2 (intro) and 7..11 (finish / results).
            let state = self.race.as_ref().map_or(0, |(_, c)| c.state);
            let shown = self.hud_on && !self.hud_paused && !matches!(state, 1 | 2 | 7..=11);
            let target = hud::arrow_target(p.race_type, &cps, p.racer.next, p.racer.finished.is_some()).filter(|_| shown);
            if let Some((tx, ty, tz)) = target {
                let (_, view, _) = self.camera_matrices(aspect);
                let c = view.inverse();
                let m = hud::arrow_matrix((c.x_axis.truncate(), c.y_axis.truncate(), c.z_axis.truncate(), c.w_axis.truncate()), tune, Vec3::new(tx, ty, tz));
                renderer.set_instances(queue, *id, &[m]);
                self.hud_arrow_matrix = Some(m);
            }
            renderer.set_visible(*id, target.is_some());
        }
    }

    /// The sound listeners (FUN_0044BDE0, added by each local player's update, 0x512208 / 0x512A84 / 0x512C60, at most
    /// four): per local player its camera's pan origin +0x24 (2 m behind: the position + 2 · the z row, z = −forward),
    /// distance origin +0x30 (1 m ahead: the position − z) and x row (the camera's right, forward × up here).
    /// FUN_00208448: the city's ambient sound bank, `Ambient_<city letter>`, or `Ambient_L` with several local
    /// players; the traffic and train voice names are prefixed with it.
    fn ambient_bank(&self) -> String {
        if self.local_chase.is_empty() {
            format!("Ambient_{}", self.variant.as_ref().and_then(|v| v.0.chars().next()).unwrap_or('a').to_ascii_lowercase())
        } else {
            "Ambient_L".to_owned()
        }
    }

    fn listeners(&self) -> Vec<(Vec3, Vec3, Vec3)> {
        let record = |p: Vec3, f: Vec3| (p - f * 2.0, p + f, f.cross(Vec3::Y).normalize_or_zero());
        let mut out = vec![match (&self.chase, self.use_chase) {
            (Some(chase), true) => record(chase.render_position, chase.forward()),
            _ => record(self.fly.position, self.fly.forward()),
        }];
        out.extend(self.local_chase.iter().map(|c| record(c.render_position, c.forward())));
        out
    }

    /// Local player `player`'s view (0: the player's camera, else that local player's chase camera, M-01).
    fn player_frame(&self, player: usize, aspect: f32) -> mc3_render::Frame {
        let (proj, view, eye) = self.player_matrices(player, aspect);
        let mut frame = self.frame_from(aspect, (proj, view, eye));
        // The environment map's subject is the view's own car (the view draw at 0x511A1C: player +0x18 → +0x34).
        if player > 0 && frame.env_map.is_some() {
            let subject = match (&self.world, self.opponents.iter().find(|o| o.local == Some(player))) {
                (Some(w), Some(o)) => Some(o.car.pose(w).w_axis.truncate()),
                _ => None,
            };
            frame.env_map = Some(self.env_map(subject, view, eye));
        }
        frame
    }

    /// The view's car environment map (`mc3_render::envmap`): from the view's car `subject`, the camera at `eye` with
    /// view matrix `view` (its x row the camera's right).
    fn env_map(&self, subject: Option<Vec3>, view: glam::Mat4, eye: Vec3) -> mc3_render::envmap::EnvMap {
        let midnight = self.variant.as_ref().is_some_and(|v| v.1 == "midnight");
        mc3_render::envmap::env_map(subject, eye, view.row(0).truncate(), self.garage, midnight)
    }

    /// Projection, view and eye position of local player `player`'s camera (`camera_matrices` for player 0).
    fn player_matrices(&self, player: usize, aspect: f32) -> (glam::Mat4, glam::Mat4, Vec3) {
        let Some(i) = player.checked_sub(1) else { return self.camera_matrices(aspect) };
        let Some(chase) = self.local_chase.get(i) else { return self.camera_matrices(aspect) };
        // During a transition both cameras track the car's matrix position, as the player's (`camera_matrices`), and
        // the camera effects' view replaces the blend.
        if let (Some(_), Some(Some((p, f, up)))) = (self.local_blend.get(i).and_then(Option::as_ref), self.local_blend_view.get(i)) {
            return chase.matrices_with_up(aspect, *p, *f, *up);
        }
        match (self.local_blend.get(i).and_then(Option::as_ref), &self.world, self.opponents.iter().find(|o| o.local == Some(player))) {
            (Some((old, left, time)), Some(w), Some(o)) => {
                let t = 1.0 - left / time * old.tune.blend_goal;
                let tracked = w.physics.bodies[o.car.chassis].translation();
                let (p, f) = camera::blend_views((old.render_position, old.forward(), tracked), (chase.render_position, chase.forward(), tracked), t, 3);
                chase.matrices_at(aspect, p, f)
            }
            _ => chase.matrices(aspect),
        }
    }

    /// FUN_002FADA8: the strongest headlight on the player car at `p`: the traffic cars (type 2) in the object grid's
    /// 5 × 5 cells around the car's (FUN_004FF070 with reach 2; positions below the grid's minimum are outside it),
    /// then the vehicle list's other cars (DAT_0070E584: the local players and the competitor AI racers), each by
    /// `lightrig::headlight`, the first strictly strongest (above 0) kept.
    fn strongest_headlight(&self, world: &World, p: Vec3) -> Option<(Vec3, f32)> {
        let mut best: Option<(Vec3, f32)> = None;
        let mut consider = |source: Vec3, z_row: Vec3| {
            let (d, s) = lightrig::headlight(p, source, z_row);
            if best.map_or(0.0, |b| b.1) < s {
                best = Some((d, s));
            }
        };
        if let (Some(origin), Some(t)) = (self.city.city_bounds.map(avoid::grid_origin), &self.traffic) {
            let cell = |q: Vec3| (origin.0 <= q.x && origin.1 <= q.z).then(|| (((q.x - origin.0) / 20.0) as i32, ((q.z - origin.1) / 20.0) as i32));
            if let Some((cx, cz)) = cell(p) {
                for (o, _) in t.grid_objects() {
                    if cell(o.position).is_some_and(|(x, z)| (x - cx).abs() <= 2 && (z - cz).abs() <= 2) {
                        consider(o.position, -o.forward);
                    }
                }
            }
        }
        for o in self.opponents.iter().filter(|o| o.competitor) {
            let m = o.car.pose(world);
            consider(m.w_axis.truncate(), m.z_axis.truncate());
        }
        best
    }

    /// FUN_001DC108 (the `mcSenseOfSpeed` draw, slot 14): nothing in the garage (DAT_00619B00 = 5), with more than one
    /// local player or without a car; in the pause (app state 3) only when FUN_00514A30(player +0x6C) holds (GU-130:
    /// not traced, so not drawn while paused or in the replay).
    fn sense_of_speed_draw(&self, view_proj: glam::Mat4) -> Option<mc3_render::sos::SosDraw> {
        let (Some(world), Some(car)) = (&self.world, &self.car) else { return None };
        if self.garage || !self.local_controls.is_empty() || self.hud_paused || self.replaying {
            return None;
        }
        let gauge = self.ability.as_ref();
        let inputs = senseofspeed::Inputs {
            speed: car.speed(world),
            // FUN_004B2030 holds exactly for the Zone classes (the gauge's kind, `ability::Kind::for_class`).
            zone_blend: gauge.filter(|g| g.kind == ability::Kind::Zone).map(|g| g.blend),
            slipstream: car.slipstream.as_ref().filter(|s| s.firing).map(|s| s.charge),
            position: car.pose(world).w_axis.truncate(),
            velocity: world.physics.bodies[car.chassis].linvel(),
            paused: self.hud_paused,
        };
        Some(self.sense_of_speed.borrow_mut().update(&inputs, &view_proj))
    }

    fn frame(&self, aspect: f32) -> mc3_render::Frame {
        self.frame_from(aspect, self.camera_matrices(aspect))
    }

    fn frame_from(&self, aspect: f32, (proj, view, eye): (glam::Mat4, glam::Mat4, Vec3)) -> mc3_render::Frame {
        let mut sky_view = view;
        sky_view.w_axis = glam::Vec4::W;
        let mut frame = mc3_render::Frame::new(proj * view, proj * sky_view, eye);
        if let Some(env) = &self.env {
            frame.fog_color = env.fog_color;
            frame.fog_start = env.fog_start;
            frame.fog_end = env.fog_end;
            frame.fog_max = env.fog_max;
            frame.clear_color = env.clear_color;
            frame.sky_base = env.sky_base;
            frame.color_filter = env.color_filter;
            // Drawn by the renderer only for a single view (FUN_001CD4B0 runs while the session has one local player).
            frame.fb_glow = env.fb_glow;
            // FUN_0024FFB0 at 0x511D48 (the renderer draws it for a single view): the camera's x / y rows and its far
            // plane (+0x140).
            if let Some(p) = &env.sun {
                let inv = view.inverse();
                frame.sun = mc3_render::sun::SunDraw::new(p, proj * view, eye, inv.x_axis.truncate(), inv.y_axis.truncate(), mc3_render::sun::far_plane(proj));
            }
            // Pass 8 rebuilds the car environment map for every view of a city or the garage (FUN_0024A80C with the
            // manager DAT_00615B40 +0x1D0, built with the city at 0x257990).
            let subject = match (&self.world, &self.car) {
                (Some(w), Some(c)) => Some(c.pose(w).w_axis.truncate()),
                _ => None,
            };
            frame.env_map = Some(self.env_map(subject, view, eye));
        }
        frame.sense_of_speed = self.sense_of_speed_draw(proj * view);
        frame.time = self.clock;
        if self.hud_arrow_matrix.is_some() {
            frame.overlay_view_proj = Some(camera::perspective_rh(hud::ARROW_FOV.to_radians(), aspect, hud::ARROW_NEAR, hud::ARROW_FAR) * view);
            frame.overlay_rig = self.hud_arrow.as_ref().map(|(t, _, _)| hud::arrow_rig(t));
        }
        // The player car's light rig, uploaded for its `lighting dir` shaders (FUN_002AE2F8 / FUN_002ADC28): in the
        // garage FUN_002FAFB8's, elsewhere the update's (`car_rig`) with the draw's static light (FUN_002FB1B8).
        if let (Some(world), Some(car)) = (&self.world, &self.car) {
            let p = car.pose(world).w_axis.truncate();
            let rig = match (&self.garage_cam, self.car_rig_par) {
                (Some(g), _) if self.garage => Some(lightrig::garage_rig(g.shared.ambient, g.shared.light_color, eye, p)),
                (_, Some((_, y_offset, color))) if !self.garage && self.light_grid.is_some() && self.rig_params.is_some() => Some(self.car_rig.with_static_light(p, eye, y_offset, color, car.cloaked)),
                _ => None,
            };
            if let Some(rig) = rig {
                frame.car_rig = Some((rig.directions.map(|d| d.to_array()), rig.colors.map(|c| c.to_array()), rig.ambient.to_array()));
            }
        }
        // FUN_002FD2E8: VU mem 792 + k .w = min(dent_k · 1.25, 1) / 255.
        let dents = match (&self.car, self.car_dents) {
            (Some(car), d) if d == [0.0; 16] => car.zone_dents(),
            (_, d) => d,
        };
        frame.car_dent[0] = dents.map(|d| (d * 1.25).min(1.0) / 255.0);
        for o in &self.opponents {
            if let Some(s) = dent_slot(o.id) {
                frame.car_dent[s as usize] = o.car.zone_dents().map(|d| (d * 1.25).min(1.0) / 255.0);
            }
        }
        frame
    }

    /// Projection, view and eye position of the active camera (chase or fly).
    fn camera_matrices(&self, aspect: f32) -> (glam::Mat4, glam::Mat4, Vec3) {
        // The replay's shot camera (a root camera: near 0.5, far 600), which its update cuts to unless the intro or a
        // cutscene holds the view (FUN_005099E8); it looks along its −z row.
        if self.pre_race_view.is_none()
            && self.cutscene.as_ref().is_none_or(|c| c.view.is_none())
            && let Some(c) = self.replay_view()
        {
            let proj = camera::perspective_rh(c.fov.to_radians(), aspect, replay::SHOT_NEAR, replay::SHOT_FAR);
            return (proj, camera::look_to_rh(c.eye, -c.rows[2], c.rows[1]), c.eye);
        }
        // The blend back from the pre-race camera (manager transition, mode 3, BlendGoal 1): both views track the car.
        if let (Some((p, f, left)), Some(chase)) = (self.pre_race_blend, &self.chase) {
            let car = match (&self.world, &self.car) {
                (Some(w), Some(c)) => w.physics.bodies[c.chassis].translation(),
                _ => chase.target,
            };
            let t = (1.0 - left / 2.0).clamp(0.0, 1.0);
            let (bp, bf) = camera::blend_views((p, f, car), (chase.render_position, chase.forward(), car), t, 3);
            // FUN_0031F508 lerps +0x88..+0x90 (FOV, near, far) from the pre-race camera's (40, 0.5, 600) by the eased t.
            let e = (1.0 - (t * std::f32::consts::PI).cos()) * 0.5;
            let (fov, near, far) = chase.lens();
            let lerp = |a: f32, b: f32| a + (b - a) * e;
            let up = chase.up();
            return (
                camera::perspective_rh(lerp(race::PRE_RACE_FOV, fov).to_radians(), aspect, lerp(cutscene::CAMERA_NEAR, near), lerp(cutscene::CAMERA_FAR, far)),
                camera::look_to_rh(bp, bf, up),
                bp,
            );
        }
        // The pre-race camera (a root camera: FOV 40, near 0.5, far 600) while it is the view.
        if let Some((p, rows)) = self.pre_race_view {
            return (camera::perspective_rh(race::PRE_RACE_FOV.to_radians(), aspect, cutscene::CAMERA_NEAR, cutscene::CAMERA_FAR), camera::look_to_rh(p, -rows[2], rows[1]), p);
        }
        // The cutscene manager's camera (FUN_0026C550): looks along its −z row with its y row up.
        if let Some(v) = self.cutscene.as_ref().and_then(|c| c.view) {
            let fov = (v.fov * cutscene::CAMERA_FOV_SCALE).to_radians();
            return (camera::perspective_rh(fov, aspect, cutscene::CAMERA_NEAR, cutscene::CAMERA_FAR), camera::look_to_rh(v.position, -v.rows[2], v.rows[1]), v.position);
        }
        match (&self.chase, self.use_chase) {
            (Some(chase), true) if self.cam_blend.is_some() => {
                let (old, left, time) = self.cam_blend.as_ref().unwrap();
                let t = 1.0 - left / time * old.tune.blend_goal;
                // Both cameras track the car matrix (+0x70): its position is the tracked point.
                let tracked = match (&self.world, &self.car) {
                    (Some(w), Some(c)) => w.physics.bodies[c.chassis].translation(),
                    _ => chase.target,
                };
                if let Some((p, f, up)) = self.blend_view {
                    return chase.matrices_with_up(aspect, p, f, up);
                }
                let (p, f) = camera::blend_views((old.render_position, old.forward(), tracked), (chase.render_position, chase.forward(), tracked), t, 3);
                chase.matrices_at(aspect, p, f)
            }
            (Some(chase), true) => match self.prev_cam {
                Some((p0, f0)) => {
                    let a = self.alpha();
                    let fwd = f0.lerp(chase.forward(), a).try_normalize().unwrap_or(chase.forward());
                    chase.matrices_at(aspect, p0.lerp(chase.render_position, a), fwd)
                }
                None => chase.matrices(aspect),
            },
            _ => self.fly.matrices(aspect),
        }
    }

    fn status(&self) -> String {
        let traffic = self.traffic.as_ref().map(|t| format!(", traffic {}", t.active_cars())).unwrap_or_default();
        // R-06: view 0's city lists (instances + placements), and the fallback's radius when it was taken.
        let vis = self.city_vis.as_ref().map(|v| {
            let (i, p) = v.visible(0);
            if v.fallback(0) { format!(", city {}+{} (radius {:.0})", i.len(), p.len(), v.radius(0)) } else { format!(", city {}+{} (PVS)", i.len(), p.len()) }
        });
        self.car_status() + &traffic + &vis.unwrap_or_default()
    }

    fn car_status(&self) -> String {
        match (&self.world, &self.car) {
            (Some(w), Some(c)) => {
                let p = w.physics.bodies[c.chassis].translation();
                let rot = *w.physics.bodies[c.chassis].rotation();
                let roll = (rot * Vec3::X).y.clamp(-1.0, 1.0).asin();
                let up = (rot * Vec3::Y).y;
                let gear = c.sim.as_ref().map(|s| format!(", gear {}", s.trans.gear - 1)).unwrap_or_default();
                format!("car at ({:.1}, {:.2}, {:.1}), {:.0} km/h, heading {:.2}, roll {:.2}, up {:.2}{gear}", p.x, p.y, p.z, c.speed(w) * 3.6, c.heading(w), roll, up)
            }
            _ => String::new(),
        }
    }
}

/// Sphere against the six clip planes of a view-projection (wgpu depth 0..1): false when wholly outside one.
/// FUN_002F7F80's ground probe for a car's draw object: a ray from the car's position + 0.5 down 3.5 m (to − 3.0),
/// the car itself skipped; (hit point, normal, fraction along the ray).
fn car_ground_hit(world: &World, car: &Car) -> Option<(Vec3, Vec3, f32)> {
    let from = world.physics.bodies[car.chassis].translation() + Vec3::new(0.0, 0.5, 0.0);
    let filter = rapier3d::prelude::QueryFilter::default().exclude_rigid_body(car.chassis);
    world
        .physics
        .cast_ray_and_get_normal(&rapier3d::prelude::Ray::new(from, -Vec3::Y), 3.5, true, filter)
        .map(|(_, h)| (from - Vec3::Y * h.time_of_impact, h.normal, h.time_of_impact / 3.5))
}

/// The hull bound's AABB (car-sim +0x08 / +0x14), None without a bound.
fn hull_bounds(sim: &carsim::car::CarSim) -> Option<(Vec3, Vec3)> {
    let verts = &sim.tune.bound.as_ref()?.vertices;
    (!verts.is_empty()).then(|| verts.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| (lo.min(Vec3::from(*v)), hi.max(Vec3::from(*v)))))
}

fn sphere_in_frustum(m: &glam::Mat4, c: Vec3, r: f32) -> bool {
    let rows = [m.row(0), m.row(1), m.row(2), m.row(3)];
    let planes = [rows[3] + rows[0], rows[3] - rows[0], rows[3] + rows[1], rows[3] - rows[1], rows[2], rows[3] - rows[2]];
    planes.iter().all(|p| {
        let n = p.truncate();
        let len = n.length();
        len == 0.0 || (n.dot(c) + p.w) / len >= -r
    })
}

async fn gpu(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        })
        .await
        .context("no suitable GPU adapter")?;
    let info = adapter.get_info();
    log::info!("adapter: {} ({:?})", info.name, info.backend);
    // Timestamp queries when the adapter has them (T-09: `--bench` per-pass GPU timings).
    let features = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
    let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { required_features: features, ..Default::default() }).await?;
    Ok((adapter, device, queue))
}

/// The result of [`replay_check`].
struct ReplayCheck {
    frames: usize,
    checks: usize,
    bytes: usize,
    /// The first failed position check: (frame, recorded, replayed).
    desync: Option<(u32, Vec3, Vec3)>,
    /// Whether the replay ran to the stream's end on the last frame.
    exhausted: bool,
    /// Per car (the player, then the opponents), the largest distance between the recorded and the replayed
    /// position at the 30-frame marks.
    drift: Vec<f32>,
}

impl std::fmt::Display for ReplayCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "replay check: {} frames, {} position checks, {} bytes, ", self.frames, self.checks, self.bytes)?;
        match self.desync {
            None => write!(f, "no desync")?,
            Some((n, a, b)) => write!(f, "desync at frame {n} (recorded {a:?}, replayed {b:?})")?,
        }
        write!(f, ", stream end {}, car drift {:?}", self.exhausted, self.drift)
    }
}

/// The replay's determinism check (X-22): load the race, drive `frames` frames of varying length with scripted
/// controls through the recorder (`Game::run_frame`), then reload it with the recorded seed and replay the stream,
/// as the Instant Replay does.
fn replay_check(args: &Args, frames: u32) -> Result<ReplayCheck> {
    let mut a = args.clone();
    a.replay_seed = None;
    let mut game = Game::load(&a)?;
    if game.replay.is_none() {
        anyhow::bail!("no replay recorder");
    }
    let marks = |g: &Game| -> Vec<Vec3> {
        let Some(w) = &g.world else { return Vec::new() };
        g.car.iter().chain(g.opponents.iter().map(|o| &o.car)).map(|c| w.physics.bodies[c.chassis].center_of_mass()).map(|p| Vec3::new(p.x, p.y, p.z)).collect()
    };
    let mut recorded = Vec::new();
    // `MC3_REPLAY_TRACE`: every frame's seeds and Rapier bodies, compared while replaying to find the first
    // difference (a determinism aid).
    let tracing = std::env::var_os("MC3_REPLAY_TRACE").is_some();
    let snapshot = |g: &Game| -> (u32, u32, Vec<(u32, Vec3, Vec3)>) {
        let bodies = g.world.as_ref().map(|w| w.physics.bodies.iter().map(|(h, b)| (h.into_raw_parts().0, b.translation(), b.linvel())).collect()).unwrap_or_default();
        (engine_sound::sim_seed(), sound::shared_seed(), bodies)
    };
    let mut trace = Vec::new();
    for i in 0..frames {
        let t = i as f32;
        // Frame times between about 1/90 and 1/30 s; full throttle with a weave, a handbrake tap and nitro.
        let dt = (1.0 / 60.0) * (1.0 + 0.5 * (t * 0.37).sin());
        let controls = Controls { throttle: 1.0, steer: 0.6 * (t * 0.013).sin(), handbrake: i % 400 > 380, nitro: i % 500 > 450, ..Default::default() };
        game.run_frame(controls, dt);
        if tracing {
            trace.push(snapshot(&game));
        }
        if i % 30 == 29 {
            recorded.push(marks(&game));
        }
    }
    let rec = game.replay.take().expect("recorder");
    let bytes = rec.coder.stream.len();
    a.replay_seed = Some(rec.seeds);
    drop(game);
    let mut game = Game::load(&a)?;
    // As the app's state 3: the playback started and the director reset, then run each frame (its orbit's pause of
    // the world is not taken here; the director's `rand()` draws must not disturb the re-simulation).
    if !game.replay_loaded(rec) {
        anyhow::bail!("the stream has no RPY1 magic");
    }
    let mut drift = Vec::new();
    let shots;
    let mut exhausted = false;
    let mut n = 0;
    for i in 0..frames {
        let end = game.run_frame(Controls::default(), 1.0 / 60.0);
        game.replay_camera_update(false);
        if let Some(was) = trace.get(i as usize) {
            let now = snapshot(&game);
            if *was != now {
                let k = was.2.iter().zip(&now.2).position(|(a, b)| a != b);
                println!("trace: frame {i} differs: seeds {:?} / {:?}, {} / {} bodies, first {:?} / {:?}", (was.0, was.1), (now.0, now.1), was.2.len(), now.2.len(), k.map(|k| was.2[k]), k.map(|k| now.2[k]));
                trace.clear();
            }
        }
        if i % 30 == 29 {
            for (k, (p, q)) in marks(&game).iter().zip(&recorded[n]).enumerate() {
                if drift.len() <= k {
                    drift.push(0.0);
                }
                drift[k] = f32::max(drift[k], p.distance(*q));
            }
            n += 1;
        }
        match end {
            ReplayFrame::Continue => {}
            ReplayFrame::Exhausted => {
                exhausted = i + 1 == frames;
                break;
            }
            ReplayFrame::Desync => break,
        }
    }
    let r = game.replay.as_ref().expect("recorder");
    shots = r.director.shots;
    println!("replay director: {shots} shots, {} orbits, last mode {}", r.director.orbits, r.director.shot.mode);
    Ok(ReplayCheck { frames: frames as usize, checks: (frames / 30) as usize, bytes, desync: r.desync_at, exhausted, drift })
}

fn screenshot(args: &Args, mut game: Game) -> Result<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: args.backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let (adapter, device, queue) = pollster::block_on(gpu(&instance, None))?;
    let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, args.settings.msaa_samples());
    renderer.render_scale = args.settings.render_scale;
    renderer.fxaa = args.settings.post_fxaa();
    renderer.fixed_size = args.settings.fixed_scene_size();
    if args.settings.ps2_look {
        renderer.use_ps2_filtering(&device);
    }
    game.upload(&mut renderer, &device, &queue);
    if let Some(chase) = &mut game.chase {
        chase.aspect = args.size.0 as f32 / args.size.1.max(1) as f32;
    }
    if let Some(s) = &args.switch {
        let v: Vec<&str> = s.split([',', '_']).collect();
        game.switch(&mut renderer, &device, &queue, v[0], v[1], v[2])?;
    }
    let fixed = Controls { throttle: args.throttle.max(0.0), brake: (-args.throttle).max(0.0), steer: args.steer, ..Default::default() };
    // Scripted segments: (end time, controls).
    let mut segments: Vec<(f32, Controls)> = Vec::new();
    if let Some(script) = &args.script {
        let mut t = 0.0;
        for seg in script.split(';').filter(|s| !s.trim().is_empty()) {
            let f: Vec<&str> = seg.trim().split(':').collect();
            let num = |i: usize| f.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let flags = f.get(3).copied().unwrap_or("");
            t += num(0);
            let thr = num(1);
            // Flags: h handbrake, s stunt, c a CAM_UP press at the segment's first step, l LOOKBACK held, n NITRO,
            // g HEADLIGHTS held.
            segments.push((t, Controls { throttle: thr.max(0.0), brake: (-thr).max(0.0), steer: num(2), handbrake: flags.contains('h'), stunt: flags.contains('s'), stick_y: num(4), cam_up: flags.contains('c'), lookback: flags.contains('l'), nitro: flags.contains('n'), headlights: flags.contains('g'), hydraulics: flags.contains('y'), ..Default::default() }));
        }
    }
    let mut last_segment = usize::MAX;
    for step in 0..args.simulate {
        let now = step as f32 * PHYSICS_DT;
        let seg = segments.iter().position(|(end, _)| now < *end);
        let mut controls = seg.map(|i| segments[i].1).unwrap_or(if segments.is_empty() { fixed } else { Controls::default() });
        controls.cam_up &= seg.is_some() && seg != Some(last_segment);
        last_segment = seg.unwrap_or(usize::MAX);
        game.tick(controls, PHYSICS_DT);
        for (force, scraping) in game.impacts.drain(..) {
            println!("t={:>5.2}s  impact {:.0} N·s{}", step as f32 * PHYSICS_DT, force, if scraping { " (scrape)" } else { "" });
        }
        if step % 30 == 0 {
            println!("t={:>5.1}s  {}", step as f32 * PHYSICS_DT, game.status());
        }
    }
    if args.simulate > 0 {
        println!("t={:>5.1}s  {}", args.simulate as f32 * PHYSICS_DT, game.status());
    }
    if args.camera.is_some() {
        game.use_chase = false;
    }
    let (w, h) = args.size;
    game.sync(&mut renderer, &device, &queue, w as f32 / h.max(1) as f32);
    // --overlay draws the debug overlay (E-09) into the screenshot.
    let mut ui = mc3_render::ui::UiLayer::with_white(&device, &queue, wgpu::TextureFormat::Rgba8Unorm);
    // The PS2 look draws the HUD (and --pause's screen) into its 512 x 448 frame, before the post pass (R-23).
    // --split draws one HUD per viewport, each from its slot's tunes (U-06; the player count is the layout's view
    // count: two players, layouts 1 / 2, three or four, layout 3).
    let players = match args.split {
        _ if args.players > 1 => args.players as u32,
        0 => 1,
        1 | 2 => 2,
        _ => 4,
    };
    let huds: Vec<_> = (0..players).filter_map(|slot| load_hud(&mut ui, &device, &queue, &game, &args.settings, hud::Slot { players, slot })).collect();
    // --pause hides the HUD elements as the live pause does (FUN_002721E8).
    game.hud_paused = args.pause;
    let (hw, hh) = args.settings.fixed_scene_size().unwrap_or((w, h));
    let frame_sprites: Vec<_> = huds.iter().flat_map(|hd| hud_sprites(hd, &game, hw, hh, &args.settings)).collect();
    let (frame_sprites, mut sprites) = if args.settings.ps2_look { (frame_sprites, Vec::new()) } else { (Vec::new(), frame_sprites) };
    if args.overlay {
        sprites.extend(load_overlay_font(&mut ui, &device, &queue, &game.scene_dir).map(|f| overlay_sprites(&f, 0.0, &game.status(), "")).unwrap_or_default());
    }
    // --flash NAME: a front-end movie (`<assets>/flash/NAME.pck`) played for --flash-frames steps by the engine's
    // Flash player over a black screen, its stage scaled to the shot (the game's screen scale DAT_0070F1B0 / B4: the
    // viewport size over the stage's 640 × 480, flash.md "Screen scale").
    let mut triangles = Vec::new();
    if let Some(name) = &args.flash {
        let tune = std::path::PathBuf::from(args.tune.as_deref().unwrap_or("../out/assets/tune"));
        let path = tune.parent().unwrap_or(&tune).join("flash").join(format!("{name}.pck"));
        let pack = mc3_assets::flash::FlashPack::parse(mc3_assets::overlay::read(&path).with_context(|| path.display().to_string())?)?;
        let mut player = flash::Player::new(pack)?;
        for (k, v) in &args.flash_globals {
            player.set_global(k, flash::Value::Str(v.clone()));
        }
        for _ in 0..args.flash_frames {
            player.step()?;
        }
        sprites.clear();
        sprites.push(mc3_render::ui::Sprite::new(ui.white(), [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]));
        let stage = player.pack.stage;
        let (x0, y0, fw, fh) = ui_rect(&args.settings, w as f32, h as f32);
        let (sx, sy) = (fw / (stage[1] - stage[0]).max(1.0), fh / (stage[3] - stage[2]).max(1.0));
        let mut textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture> = std::collections::HashMap::new();
        for b in player.draw()? {
            let texture = match b.texture {
                flash::TextureKey::White => ui.white(),
                key => match textures.get(&key) {
                    Some(&t) => t,
                    None => {
                        let t = flash_texture(&mut ui, &device, &queue, &player.pack, key)?;
                        textures.insert(key, t);
                        t
                    }
                },
            };
            let vertices = b.vertices.iter().map(|v| mc3_render::ui::UiVertex { pos: [x0 + (v.pos[0] - stage[0]) * sx, y0 + (v.pos[1] - stage[2]) * sy], uv: v.uv, color: v.color }).collect();
            triangles.push(mc3_render::ui::UiTriangles { texture, vertices, prim: Default::default() });
        }
    }
    // --pause: the pause menu (G-09) opened on the shot's frame and stepped --flash-frames times at 60 Hz.
    let mut over = Vec::new();
    let (mut frame_triangles, mut frame_over) = (Vec::new(), Vec::new());
    if args.pause {
        let mut paused = Paused::new(&game, args.settings.lang()).context("--pause needs the tune folder")?;
        let race_state = game.race.as_ref().map_or(0, |(_, c)| c.state as i32);
        // --options: the pause's Options screen (MenuGeneral in a race).
        if args.options {
            paused.open_race_options(&game, args.settings.lang());
            // With --audio-options / --hud-options / --camera-options / --game-options: that screen over it.
            if let (true, Some(tune)) = (args.ctrl_config, game.tune_dir.as_deref()) {
                let tune = std::path::Path::new(tune);
                paused.push_menu(Paused::ctrl_config_menu(tune, true, args.settings.lang()), game.strings.get("Configure").to_string());
                CtrlConfig::new(tune, &args.settings, &mut paused);
            }
            let screen = [(args.audio_options, 9), (args.hud_options, 8), (args.camera_options, 0x3C), (args.game_options, 0x41)].iter().find(|(on, _)| *on).map(|&(_, n)| n);
            if let (Some(n), Some(tune)) = (screen, game.tune_dir.as_deref()) {
                let (ui, kind, heading) = race_option_screen(n);
                let items = option_items(&game, &args.settings, kind, true);
                paused.push_race_screen(std::path::Path::new(tune), args.settings.lang(), ui, items, game.strings.get(heading).to_string());
            }
        }
        // --tuner: MenuIGTune (screen 0x3A) over the list, its first line selected.
        if args.tuner && let Some(tune) = game.tune_dir.as_deref() {
            paused.push_race_screen(std::path::Path::new(tune), args.settings.lang(), "menuigtune.ui", frontend::ig_tune_items(), game.strings.get("TuningOptions").to_string());
            paused.tuner = Some(frontend::IgTune::from_cfg(game.grip));
        }
        // --confirm: Go to Menus' message box (FUN_0033B580, choice 0x16) over the list.
        if args.confirm {
            if let (Some(i), Some(tune)) = (paused.menu.items.iter().position(|it| it.action == pause::Action::Menus), game.tune_dir.as_deref()) {
                paused.menu.selected = i;
                let race_type = game.race.as_ref().map_or(0, |(_, c)| c.race_type);
                paused.open_confirm(std::path::Path::new(tune), args.settings.lang(), pause::Action::Menus, frontend::menus_prompt(race_type, race_state));
            }
        }
        for _ in 0..args.flash_frames {
            paused.step(1.0 / 60.0, race_state);
        }
        println!("pause items: {:?}", paused.menu.items.iter().map(|i| game.strings.get(&i.label)).collect::<Vec<_>>());
        let font = font::Font::load(&mut ui, &device, &queue, &game.scene_dir.join("strings").join("fonts"), "smallspace")?;
        // In the PS2 look the pause screen goes into the frame with the HUD.
        let rect = if args.settings.ps2_look { (0.0, 0.0, hw as f32, hh as f32) } else { ui_rect(&args.settings, w as f32, h as f32) };
        let (t, rows) = pause_layers(&mut ui, &device, &queue, &mut paused, Some(&font), &game.strings, rect, true);
        if args.settings.ps2_look {
            (frame_triangles, frame_over) = (t, rows);
        } else {
            (triangles, over) = (t, rows);
        }
    }
    if args.arcade {
        let mut a = Arcade::open(args, &game)?;
        for &i in &args.arcade_steps {
            if i == usize::MAX - 1 {
                // Select: the help box.
                a.toggle_help();
                continue;
            }
            if i == usize::MAX {
                // Cross: MenuArcade → MenuCustom → MenuCustomRaceType.
                if a.custom.is_none() {
                    a.open_custom();
                } else {
                    a.open_race_type();
                }
                continue;
            }
            a.screen.menu.selected = i.min(a.screen.menu.items.len().saturating_sub(1));
            a.change(1, &game.strings);
        }
        for _ in 0..args.flash_frames {
            a.screen.step(1.0 / 60.0, 0);
        }
        println!("arcade items: {:?} -> {:?}, laps {}", a.screen.menu.items.iter().map(|i| game.strings.get(&i.label)).collect::<Vec<_>>(), a.race(&args.scene), a.laps());
        if let (Some(t), Some((_, scene))) = (game.tune_dir.as_deref(), a.race(&args.scene)) {
            let weather = if scene.contains("_rainy") { 2 } else { 0 };
            println!("arcade race setup: {:?}", a.race_setup(&game, std::path::Path::new(t), weather));
        }
        let font = font::Font::load(&mut ui, &device, &queue, &game.scene_dir.join("strings").join("fonts"), "smallspace")?;
        sprites.clear();
        sprites.push(mc3_render::ui::Sprite::new(ui.white(), [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]));
        (triangles, over) = pause_layers(&mut ui, &device, &queue, &mut a.screen, Some(&font), &game.strings, ui_rect(&args.settings, w as f32, h as f32), true);
    }
    if let Some(tokyo) = args.career {
        let mut c = CareerMenu::open(args, &game, tokyo)?;
        for _ in 0..args.flash_frames {
            c.screen.step(1.0 / 60.0, 0);
        }
        println!("career items: {:?}", c.screen.menu.items.iter().map(|i| game.strings.get(&i.label)).collect::<Vec<_>>());
        let font = font::Font::load(&mut ui, &device, &queue, &game.scene_dir.join("strings").join("fonts"), "smallspace")?;
        sprites.clear();
        sprites.push(mc3_render::ui::Sprite::new(ui.white(), [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]));
        (triangles, over) = pause_layers(&mut ui, &device, &queue, &mut c.screen, Some(&font), &game.strings, ui_rect(&args.settings, w as f32, h as f32), true);
        if let Some(presses) = &args.stats_display {
            let mut s = StatsMenu::open(args, &mut game)?;
            for p in presses.split(',').filter(|p| !p.is_empty()) {
                let pad = match p {
                    "d" => 0x4000,
                    "u" => 0x1000,
                    "l" => 0x8000,
                    "r" => 0x2000,
                    "x" => 0x40,
                    "t" => 0x10,
                    _ => 0,
                };
                s.event(pad, &game.stats);
            }
            for _ in 0..args.flash_frames {
                s.screen.step(1.0 / 60.0, 0);
            }
            println!("stats display: state {}, menu {:?}, rows {:?}", s.state, s.screen.menu.items.iter().map(|i| game.strings.get(&i.label)).collect::<Vec<_>>(), s.list.items.iter().map(|i| i.label.to_string()).collect::<Vec<_>>());
            let rect = ui_rect(&args.settings, w as f32, h as f32);
            sprites.truncate(1);
            (triangles, over) = pause_layers(&mut ui, &device, &queue, &mut s.screen, Some(&font), &game.strings, rect, s.state != 1);
            if s.state == 1 {
                over.extend(pause_text(&font, &s.headings, &game.strings, rect));
                over.extend(pause_text(&font, &s.list, &game.strings, rect));
            }
        }
        if let Some(typed) = &args.nickname {
            let tune = std::path::PathBuf::from(game.tune_dir.clone().context("--nickname needs the tune folder")?);
            let mut menu = Paused::nickname(&tune, args.settings.lang(), &game.strings);
            for _ in 0..args.flash_frames {
                menu.step(1.0 / 60.0, 0);
            }
            let nickname = game.save.as_ref().map_or("", |s| s.nickname());
            let mut nk = NameKeyboard::for_nickname(&tune, args.settings.lang(), nickname);
            for c in typed.chars() {
                nk.kb.typed(if c == '_' { ' ' } else { c });
            }
            println!("nickname keyboard: {:?}", nk.kb.text);
            let rect = ui_rect(&args.settings, w as f32, h as f32);
            sprites.truncate(1);
            (triangles, over) = pause_layers(&mut ui, &device, &queue, &mut menu, Some(&font), &game.strings, rect, false);
            let assets = keyboard_assets(&mut ui, &device, &queue, &game.scene_dir, &tune)?;
            let mut s = keyboard_sprites(&nk, &assets, Some(&font), &game.strings, rect);
            s.append(&mut over);
            over = s;
        }
    }
    if let Some(typed) = &args.name_keyboard {
        let tune = std::path::PathBuf::from(game.tune_dir.clone().context("--name-keyboard needs the tune folder")?);
        let mut menu = Paused::save_select(&tune, args.settings.lang(), &[]);
        menu.option_screen = 5;
        for _ in 0..args.flash_frames {
            menu.step(1.0 / 60.0, 0);
        }
        let mut nk = NameKeyboard::for_save(&tune, args.settings.lang());
        for c in typed.chars() {
            nk.kb.typed(if c == '_' { ' ' } else { c });
        }
        for _ in 0..args.menu_select {
            nk.kb.pad(0x4000);
        }
        let fonts = game.scene_dir.join("strings").join("fonts");
        let chat = font::Font::load(&mut ui, &device, &queue, &fonts, "chat")?;
        let png = tune.parent().and_then(|a| a.parent()).context("no out folder")?.join("png").join("texture").join("ui_keyboardparts.png");
        let img = image::open(mc3_assets::overlay::resolve(&png))?.to_rgba8();
        let (tw, th) = img.dimensions();
        let tex = ui.add_texture(&device, &queue, tw, th, &img);
        let heading = font::Font::load(&mut ui, &device, &queue, &fonts, "smallspace")?;
        sprites.clear();
        sprites.push(mc3_render::ui::Sprite::new(ui.white(), [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]));
        let rect = ui_rect(&args.settings, w as f32, h as f32);
        (triangles, _) = pause_layers(&mut ui, &device, &queue, &mut menu, None, &game.strings, rect, false);
        over = keyboard_sprites(&nk, &(chat, tex, (tw as f32, th as f32)), Some(&heading), &game.strings, rect);
    }
    if args.main_menu || args.save_select {
        let mut cheat_kb: Option<NameKeyboard> = None;
        let tune = game.tune_dir.clone().context("--main-menu needs the tune folder")?;
        let mut menu = if args.save_select {
            Paused::save_select(std::path::Path::new(&tune), args.settings.lang(), &save::Save::dir().map(|d| save::Save::list(&d)).unwrap_or_default())
        } else {
            Paused::main_menu(std::path::Path::new(&tune), args.settings.lang(), &game.main_menu_context())
        };
        for _ in 0..args.menu_select {
            menu.menu.down();
        }
        if args.options {
            menu = Paused::options(std::path::Path::new(&tune), args.settings.lang(), &game.strings);
            if args.audio_options {
                menu = Paused::audio_options(std::path::Path::new(&tune), args.settings.lang(), &game.strings, &args.settings);
            }
            if args.key_config {
                let tune = std::path::Path::new(&tune);
                menu = Paused::front_end_screen(tune, args.settings.lang(), "menuctrlconfig.ui", "bg_options", Vec::new(), frontend::CTRL_CONFIG_OPTION_SCREEN, Some("KEYBOARD"));
                menu.menu = Paused::ctrl_config_menu(tune, false, args.settings.lang());
                let mut map = keyboard_map_file(args).unwrap_or_default();
                map.rebind(&args.settings.key_bindings);
                menu.menu.set_items(frontend::key_config_items(&map));
                menu.menu.select_first();
            }
            if args.pc_options {
                menu = Paused::pc_options(std::path::Path::new(&tune), args.settings.lang(), &args.settings);
            }
            if args.credits {
                menu = Paused::credits(std::path::Path::new(&tune), args.settings.lang());
            }
            if args.language_select {
                menu = Paused::language_select(std::path::Path::new(&tune), args.settings.lang(), &game.strings);
            }
            if args.camera_options {
                menu = Paused::camera_options(std::path::Path::new(&tune), args.settings.lang(), &game.strings, &args.settings);
            }
            if args.game_options {
                menu = Paused::game_options(std::path::Path::new(&tune), args.settings.lang(), &game.strings, &args.settings, game.autosave_on());
            }
            if args.manual_save {
                let listed = save::Save::dir().map(|d| save::Save::list(&d)).unwrap_or_default();
                menu = Paused::save_mode_select(std::path::Path::new(&tune), args.settings.lang(), &listed, game.strings.get("SS_Overwrite"));
                for _ in 0..args.menu_select {
                    menu.menu.down();
                }
            }
            if args.hud_options {
                menu = Paused::hud_options(std::path::Path::new(&tune), args.settings.lang(), &game.strings, &args.settings);
            }
            if args.ctrl_config {
                menu = CtrlConfig::open(std::path::Path::new(&tune), &args.settings, &game.strings).0;
            }
            if let Some(typed) = &args.cheat_codes {
                let tune = std::path::Path::new(&tune);
                menu = Paused::cheat_codes(tune, args.settings.lang(), &game.strings);
                let mut nk = NameKeyboard::for_cheats(tune, args.settings.lang(), &args.settings.cheat_hotkeys);
                let (side, typed) = match typed.strip_prefix("R2:") {
                    Some(t) => (true, t),
                    None => (false, typed.as_str()),
                };
                for c in typed.chars() {
                    nk.kb.typed(if c == '_' { ' ' } else { c });
                }
                if side {
                    nk.kb.pad(0x2);
                } else if !typed.is_empty() {
                    let found = cheats::lookup(nk.kb.text.trim_matches(' '));
                    println!("cheat codes: {:?} -> {found:?}", nk.kb.text);
                    if found.is_some() {
                        nk.kb.set_text("");
                    }
                    if let Some((_, shown)) = &mut menu.help {
                        *shown = Some(frontend::cheat_message(found.is_some()).0.to_string());
                    }
                }
                cheat_kb = Some(nk);
            }
        }
        if args.confirm {
            match menu.menu.action().and_then(frontend::confirm_prompt) {
                Some(q) => {
                    let a = menu.menu.action().unwrap();
                    // The save list's box takes `bg_savegame`'s FeView record (background 6).
                    let bg = if matches!(a, pause::Action::OverwriteSave(_)) { 6 } else { 0 };
                    menu.open_confirm_with(std::path::Path::new(&tune), args.settings.lang(), a, q, bg, frontend::confirm_items());
                }
                None => log::warn!("--confirm: the selected item asks no question"),
            }
        }
        for _ in 0..args.flash_frames {
            menu.step(1.0 / 60.0, 0);
        }
        println!("main menu items: {:?}", menu.menu.items.iter().map(|i| game.strings.get(&i.label)).collect::<Vec<_>>());
        let font = font::Font::load(&mut ui, &device, &queue, &game.scene_dir.join("strings").join("fonts"), "smallspace")?;
        sprites.clear();
        sprites.push(mc3_render::ui::Sprite::new(ui.white(), [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]));
        let rect = ui_rect(&args.settings, w as f32, h as f32);
        (triangles, over) = pause_layers(&mut ui, &device, &queue, &mut menu, Some(&font), &game.strings, rect, cheat_kb.is_none());
        if let Some(nk) = &cheat_kb {
            let assets = keyboard_assets(&mut ui, &device, &queue, &game.scene_dir, std::path::Path::new(&tune))?;
            let mut s = keyboard_sprites(nk, &assets, Some(&font), &game.strings, rect);
            s.append(&mut over);
            over = s;
        }
    }
    let views = split_views(&mut game, &mut renderer, args.split, w as f32 / h as f32);
    let pixels = mc3_render::render_offscreen(&device, &queue, &renderer, w, h, &views, Some((&ui, (&frame_sprites, &frame_triangles, &frame_over), (&sprites, &triangles, &over))))?;
    let path = args.shot.as_deref().unwrap();
    image::save_buffer(path, &pixels, w, h, image::ColorType::Rgba8)?;
    println!("{} ({:?}): {} draw calls -> {path}", adapter.get_info().name, adapter.get_info().backend, renderer.draw_calls());
    if 0 < args.bench {
        bench(args, &mut game, &mut renderer, &device, &queue)?;
    }
    Ok(())
}

/// The frames of split-screen layout `mode` (`mc3_render::split_viewport`), each with its viewport's aspect (the
/// display's × w / h, FUN_00530F30); mode 0 is the whole frame.
/// With more than one local player only their viewports are drawn (a three-player session leaves the fourth
/// quarter to the clear colour, GU-76); `--split` alone draws the player's view in every viewport.
fn split_views(game: &mut Game, renderer: &mut Renderer, mode: u32, aspect: f32) -> Vec<(mc3_render::Frame, Option<[f32; 4]>)> {
    let players = game.local_controls.len() as u32 + 1;
    (0..if players > 1 { players } else { 4 })
        .map_while(|player| mc3_render::split_viewport(mode, player).map(|r| (player, r)))
        .map(|(player, rect @ [_, _, w, h])| {
            let a = aspect * w / h;
            if let Some(chase) = &mut game.chase {
                chase.aspect = a;
            }
            for c in &mut game.local_chase {
                c.aspect = a;
            }
            // FUN_0025A550 per view, with the view's own occluders (FUN_0039E818).
            let m = game.player_matrices(player as usize, a);
            let occ = game.occluders.as_ref().map(|o| occlusion::OccluderView::build(o, m.2, m.0 * m.1)).unwrap_or_default();
            game.update_city_vis(renderer, player as usize, m, &occ);
            (game.player_frame(player as usize, a), (mode != 0).then_some(rect))
        })
        .collect()
}

/// `--bench N` (T-09): N frames of simulation + sync + render into a reused offscreen target at the shot size, each
/// waited for on the GPU; prints the mean and 95th-percentile times of the simulation step and of the whole frame.
fn bench(args: &Args, game: &mut Game, renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<()> {
    let (w, h) = args.size;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bench"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: renderer.color_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let targets = renderer.create_targets(device, w, h);
    let controls = Controls { throttle: args.throttle.max(0.0), brake: (-args.throttle).max(0.0), steer: args.steer, ..Default::default() };
    let (mut sim, mut total) = (Vec::new(), Vec::new());
    let (mut gpu_scene, mut gpu_post) = (Vec::new(), Vec::new());
    // Accumulated CPU milliseconds of the sync, the frame description, the render (encode + submit) and the wait.
    let mut split = [0.0f64; 4];
    renderer.gpu_timer = mc3_render::GpuTimer::new(device, queue);
    if renderer.gpu_timer.is_none() {
        println!("  (no timestamp queries on this adapter: no per-pass GPU times)");
    }
    game.profile = Some([0.0; 4]);
    for _ in 0..args.bench {
        let t0 = Instant::now();
        game.tick(controls, PHYSICS_DT);
        let t1 = Instant::now();
        game.sync(renderer, device, queue, w as f32 / h.max(1) as f32);
        let t2 = Instant::now();
        let frame = game.frame(w as f32 / h as f32);
        let t3 = Instant::now();
        renderer.render(device, queue, &view, &targets, &frame);
        let t4 = Instant::now();
        device.poll(wgpu::PollType::wait_indefinitely()).context("device poll")?;
        for (s, d) in split.iter_mut().zip([t2 - t1, t3 - t2, t4 - t3, t4.elapsed()]) {
            *s += d.as_secs_f64() * 1000.0;
        }
        sim.push((t1 - t0).as_secs_f64() * 1000.0);
        total.push(t0.elapsed().as_secs_f64() * 1000.0);
        if let Some(t) = &renderer.gpu_timer {
            let (scene, post) = t.read(device)?;
            gpu_scene.push(scene);
            gpu_post.extend(post);
        }
    }
    if !gpu_scene.is_empty() {
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let post = if gpu_post.is_empty() { String::from("no post pass") } else { format!("post pass {:.3} ms", mean(&gpu_post)) };
        println!("  GPU per frame: scene pass {:.3} ms, {post} (mean of {} frames)", mean(&gpu_scene), gpu_scene.len());
    }
    renderer.gpu_timer = None;
    let stats = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v.iter().sum::<f64>() / v.len() as f64, v[(v.len() * 95 / 100).min(v.len() - 1)])
    };
    let ((sm, s95), (tm, t95)) = (stats(&mut sim), stats(&mut total));
    println!("bench {} frames at {w}x{h}: frame {tm:.2} ms mean / {t95:.2} ms p95 ({:.0} fps), simulation {sm:.2} / {s95:.2} ms, {} draw calls drawn",
        args.bench, 1000.0 / tm, format!("{} of {}", renderer.drawn(), renderer.draw_calls()));
    if let Some(w) = &game.world {
        let awake = w.physics.bodies.iter().filter(|(_, b)| b.is_dynamic() && !b.is_sleeping()).count();
        let dynamic = w.physics.bodies.iter().filter(|(_, b)| b.is_dynamic()).count();
        println!("  bodies: {dynamic} dynamic, {awake} awake after the run");
    }
    if let Some(p) = game.profile.take() {
        let n = args.bench as f64;
        println!("  per frame: trains + debris {:.2} ms, car {:.2} ms, physics step {:.2} ms, chase camera {:.2} ms", p[0] / n, p[1] / n, p[2] / n, p[3] / n);
    }
    let n = args.bench as f64;
    println!("  per frame: sync {:.2} ms, frame {:.2} ms, render (encode + submit) {:.2} ms, GPU wait {:.2} ms", split[0] / n, split[1] / n, split[2] / n, split[3] / n);
    gpu_memory(device);
    Ok(())
}

/// `--bench`'s GPU memory budget (R-26): wgpu's allocator report (gpu-allocator on DX12 / Vulkan) after the run,
/// with the bench target and its render targets still alive: the bytes allocated and the bytes reserved in memory
/// blocks, then the largest allocations grouped by their label.
fn gpu_memory(device: &wgpu::Device) {
    let Some(r) = device.generate_allocator_report() else {
        println!("  GPU memory: no allocator report on this backend");
        return;
    };
    let mib = |b: u64| b as f64 / (1024.0 * 1024.0);
    println!("  GPU memory: {:.1} MiB allocated in {} allocations, {:.1} MiB reserved in {} blocks",
        mib(r.total_allocated_bytes), r.allocations.len(), mib(r.total_reserved_bytes), r.blocks.len());
    let mut groups: std::collections::HashMap<&str, (u64, usize)> = std::collections::HashMap::new();
    for a in &r.allocations {
        let g = groups.entry(if a.name.is_empty() { "(unlabelled)" } else { a.name.as_str() }).or_default();
        g.0 += a.size;
        g.1 += 1;
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, (b, _))| std::cmp::Reverse(*b));
    for (name, (bytes, n)) in groups.iter().take(12) {
        println!("    {:>8.1} MiB  {n:>5} x {name}", mib(*bytes));
    }
}

struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    targets: mc3_render::Targets,
    renderer: Renderer,
    ui: mc3_render::ui::UiLayer,
    /// The debug overlay font (E-09), when the exported fonts are present.
    font: Option<font::Font>,
    /// The in-race HUD (F-92), when driving.
    /// One HUD per local player, each from its slot's tunes (U-06).
    huds: Vec<hud::Hud>,
}

/// The HUD when driving: needs the tune folder and the exported HUD textures (`<data>/hud`).
/// The HUDs of `players` local players (`hud::Slot` 0..players).
fn load_huds(ui: &mut mc3_render::ui::UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, game: &Game, settings: &settings::Settings, players: usize) -> Vec<hud::Hud> {
    let players = players as u32;
    (0..players).filter_map(|slot| load_hud(ui, device, queue, game, settings, hud::Slot { players, slot })).collect()
}

fn load_hud(ui: &mut mc3_render::ui::UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, game: &Game, settings: &settings::Settings, slot: hud::Slot) -> Option<hud::Hud> {
    game.car.as_ref()?;
    let tune = std::path::PathBuf::from(game.tune_dir.as_deref()?);
    let mut hud = hud::Hud::load(ui, device, queue, &tune, &game.scene_dir.join("hud"), &game.scene_dir.join("strings").join("fonts"), settings.lang(), slot);
    // In the PS2 look the HUD is drawn into the 512 x 448 frame, which it fills as on the PS2 (R-23).
    hud.stretch = settings.ps2_look || settings.hud_aspect.eq_ignore_ascii_case("stretch");
    Some(hud)
}

/// HUD sprites for the current car: speed (car +0xB0, m/s) and the transmission's High design speed.
fn hud_sprites(hud: &hud::Hud, game: &Game, width: u32, height: u32, settings: &settings::Settings) -> Vec<mc3_render::ui::Sprite> {
    let mirror_option = settings.rear_mirror;
    let Some(w) = &game.world else { return Vec::new() };
    // The HUD's player (M-01): slot 0 is the player's car and race record; slot k is local player k + 1, a racer
    // in `opponents` (its place is its entry in `places`, after the player's).
    let player = hud.slot.slot as usize;
    let (c, own_progress, place) = if player == 0 {
        let Some(c) = &game.car else { return Vec::new() };
        (c, game.race.as_ref().map(|(p, _)| p), game.places.first().copied().unwrap_or(1))
    } else {
        let Some((i, o)) = game.opponents.iter().enumerate().find(|(_, o)| o.local == Some(player)) else { return Vec::new() };
        (&o.car, game.race.as_ref().map(|_| &o.progress), game.places.get(i + 1).copied().unwrap_or(1))
    };
    let body = &w.physics.bodies[c.chassis];
    let p = body.translation();
    // FUN_002868C8 normalises the car's forward row in the XZ plane.
    let fwd = (*body.rotation() * Vec3::Z) * Vec3::new(1.0, 0.0, 1.0);
    let fwd = fwd.try_normalize().unwrap_or(Vec3::Z);
    let city = game.variant.as_ref().map(|v| v.0.clone()).unwrap_or_default();
    let vehicle = game.car_path.as_deref().and_then(|c| std::path::Path::new(c).file_stem()?.to_str().map(str::to_string)).unwrap_or_default();
    let mut input = hud::HudInput { speed: c.speed(w), position: (p.x, p.z), forward: (fwd.x, fwd.z), city, vehicle, dt: game.frame_dt, city_bounds: game.city.city_bounds, north_up: !settings.minimap_rotation, ..Default::default() };
    if player == 0 {
        input.map_zoom_reset = game.map_zoom_reset.replace(false);
    }
    // FUN_0027F208: racers whose vehicle has +0x139 set (`NonCompetitorAI` absent) and whose path +0x18 < 0. A cop
    // record (+0x84 = 3) is drawn only while its path vt+0x30 (0x412510: the pursuit target +0x218 in states 4..7)
    // is set, as FUN_00283148's bare triangle in CopColor2; a watching cop draws none.
    input.opponents = game
        .opponents
        .iter()
        .filter(|o| o.local.is_none())
        .filter_map(|o| {
            let pursuit = o.cop_ai.as_ref().is_some_and(|a| (4..=7).contains(&a.state) && a.target.is_some());
            if o.cop && !pursuit {
                return None;
            }
            let m = o.car.pose(w);
            let (q, z) = (m.w_axis, m.z_axis);
            Some(((q.x, q.z), (z.x, z.z), o.cop))
        })
        .collect();
    // FUN_0027E7A8 (after the racers; the location passes between draw nothing in a chosen race): every other local
    // player in player order (FUN_0051A060), through FUN_0027F708(…, 0, 1, 0) in the racers' colour (+0x40) as the
    // racers' icons. Its skip of the Stealth powerup (FUN_002DB4A0 = 4) and its team colours (FUN_004BE048 with
    // session +0x24) need powerups / team modes (G-10), not ported.
    for k in (0..game.local_controls.len() + 1).filter(|&k| k != player) {
        let car = if k == 0 { game.car.as_ref() } else { game.opponents.iter().find(|o| o.local == Some(k)).map(|o| &o.car) };
        if let Some(car) = car {
            let m = car.pose(w);
            input.opponents.push(((m.w_axis.x, m.w_axis.z), (m.z_axis.x, m.z_axis.z), false));
        }
    }
    input.checkpoints = own_progress.map(|p| hud::MapCheckpoints {
        race_type: p.race_type,
        positions: p.checkpoints.iter().map(|c| (c.position.x, c.position.z)).collect(),
        different: p.different.clone(),
        next: p.racer.next,
        laps_left: p.racer.laps_left,
        passed: p.passed_bits(),
        finished: p.racer.finished.is_some(),
    });
    input.race_times = own_progress.zip(game.race.as_ref().map(|(_, c)| c)).map(|(p, clock)| hud::RaceTimes {
        race_type: p.race_type,
        timed: p.timed,
        time_left: p.racer.time_left,
        bonuses: p.racer.bonuses,
        step: clock.step,
        clock: clock.time,
        finished: p.racer.finished,
        place,
        // FUN_003D8A88 counts no class 9 (`copcar`) cars; with Last Man Out FUN_00291D78 shows the racers in
        // (race +0x12E4).
        racers: game.last_man.map_or_else(|| 1 + game.opponents.iter().filter(|o| o.class != Some(9)).count() as i32, |m| m.racers_in),
        laps: p.laps,
        laps_left: p.racer.laps_left,
        lap_start: p.racer.lap_start,
        last_lap: p.racer.last_lap,
        points: game.frenzy.as_ref().map(|f| (game.strings.get("Points").to_owned(), f.score, f.target)),
        autocross: game.autocross.as_ref().map(|a| hud::AutocrossTimes { target: a.target, personal_best: a.personal_best, delta: a.delta }),
        labels: ["TARGET TIME", "PERSONAL BEST", "LAP TIMES"].map(|id| game.strings.get(id).to_owned()),
    });
    // The career cruise (race type 1) is timed while a one-shot race runs (+0x690): the timer (FUN_0028E380) shows the
    // time left; type 1 has no clock, rank or lap counter.
    if input.race_times.is_none() && player == 0 {
        if let Some(cr) = game.cruise.as_ref().filter(|c| c.timed && game.cruise_clock.is_none()) {
            input.race_times = Some(hud::RaceTimes {
                race_type: 1,
                timed: true,
                time_left: cr.time_left,
                bonuses: 0,
                step: game.step,
                clock: 0.0,
                finished: None,
                place: 1,
                racers: 1,
                laps: 0,
                laps_left: 0,
                lap_start: 0.0,
                last_lap: 0.0,
                points: None,
                autocross: None,
                labels: ["TARGET TIME", "PERSONAL BEST", "LAP TIMES"].map(|id| game.strings.get(id).to_owned()),
            });
        }
    }
    // Each local player's HUD has its own splash queue (M-01).
    input.splashes = match player {
        0 => game.splashes.clone(),
        k => game.local_splashes.get(k - 1).cloned().unwrap_or_default(),
    };
    // FUN_002721E8's gate. States 7 / 9 clear the splash draw flag in modes 1 / 2 and race types 10, 11, 15, else
    // set it; the port's session is single-player (DAT_00619B00 = 1, as the autocross best and the pause take it),
    // so they hide the splashes too. Pause state 3 / 6's extra paths (the music channel, the global map) are not
    // ported.
    let state = game.race.as_ref().map_or(0, |(_, c)| c.state);
    // MenuHud's `CM_Hud_Off` (FUN_00272A28) hides every element too; the splashes, maps and chat stay.
    input.elements_hidden = !game.hud_on || game.hud_paused || matches!(state, 1 | 2 | 7..=11);
    input.splashes_hidden = game.hud_paused || matches!(state, 7..=11);
    // Pause-manager state 3 (the replay): FUN_002721E8 draws no element and the splash manager channel 2 only.
    if game.replaying {
        input.elements_hidden = true;
        input.splashes.retain(|e| hud::splash_channel(e.index) == 2);
    }
    // The rear-view mirror (FUN_00292E30): shown unless the player's mirror option (options +0x298, reset to 2 by
    // FUN_004BC790) is 1, and with 2 only when +0x51 is set: one player, opponents, and the session's race type not
    // 0 or 1 (FUN_00292CA0); 0 shows it always (`rear_mirror` setting). The cars are the AI racers (DAT_00618B68),
    // each with headlights (kind 0).
    let race_type = game.race.as_ref().map_or(0, |(p, _)| p.race_type);
    let shown = match mirror_option {
        1 => false,
        2 => game.local_controls.is_empty() && game.opponents.iter().any(|o| o.local.is_none()) && race_type > 1,
        _ => true,
    };
    if shown {
        let rows = |m: glam::Mat4| [m.x_axis.truncate().to_array(), m.y_axis.truncate().to_array(), m.z_axis.truncate().to_array(), m.w_axis.truncate().to_array()];
        input.mirror = Some(hud::MirrorInput {
            player: rows(c.pose(w)),
            // FUN_002933F0 skips a hidden racer (path vt+0x34): the racer path's +0x1C4, set by its vt+0x4C
            // (FUN_00414C40, from every racer update FUN_00403450) once the racer's race record +0 (finished) is set.
            // FUN_002933F0: kind 0, or for a cop in pursuit (path vt+0x30 = FUN_00412510: the target in states 4..7)
            // 1 while the light object's left flash level (car +8 → +0x29C +0x38) is above 0, else 2 while the right
            // (+0x3C) is, else 0 (+3 for a two-wheeler, in `Mirror`).
            cars: game
                .opponents
                .iter()
                .filter(|o| o.local.is_none())
                .filter(|o| o.cop || o.progress.racer.finished.is_none())
                .map(|o| {
                    let pursuit = o.cop_ai.as_ref().is_some_and(|a| (4..=7).contains(&a.state) && a.target.is_some());
                    let kind = if !pursuit { 0 } else if 0.0 < o.lights.flash.0 { 1 } else if 0.0 < o.lights.flash.1 { 2 } else { 0 };
                    hud::MirrorCar { rows: rows(o.car.pose(w)), kind, two_wheels: o.car.wheel_count() == 2 }
                })
                .collect(),
        });
    }
    if let Some(s) = &c.sim {
        input.trans_high = s.trans.tune.high;
        input.omega = s.engine.omega;
        input.omega_max = s.engine.omega_max;
        input.gear = s.trans.gear as i32;
    }
    input.damage = c.health.as_ref().map_or(0.0, |h| h.fraction());
    // FUN_0028B018 draws the bar only with the NITRO lock (car +0x14C bit 3) clear.
    if let Some(n) = c.nitro.as_ref().filter(|_| c.locks & vehicle::locks::NITRO == 0) {
        input.nitro = hud::NitroHud { max_held: n.max_held, charges: n.charges, burn: n.active.then_some(n.timer) };
    }
    input.turbo = turbo_hud(c);
    input.hud_color = game.hud_color;
    if let Some(g) = game.ability.as_ref().filter(|_| player == 0) {
        input.ability = hud::AbilityHud { index: g.kind as i32, state: g.state, shown: g.shown, value: g.value, charges: g.charges, max_charges: g.tune.max_charges };
    }
    input.clock = game.clock;
    input.system_clock = BOOT.get_or_init(Instant::now).elapsed().as_secs_f32();
    hud.sprites(width as f32, height as f32, input)
}

/// Debug overlay (E-09): frame rate, car state and audio status in the game's arial12 font, top-left.
fn overlay_sprites(font: &font::Font, fps: f32, status: &str, audio: &str) -> Vec<mc3_render::ui::Sprite> {
    let mut out = Vec::new();
    let text = format!("{fps:.0} fps\n{status}\n{audio}");
    // arial12 has outline pages, drawn under the glyphs by Font::layout.
    font.layout(&text, 8.0, 8.0, 1.0, [1.0, 1.0, 1.0, 1.0], &mut out);
    out
}

fn load_overlay_font(ui: &mut mc3_render::ui::UiLayer, device: &wgpu::Device, queue: &wgpu::Queue, data_dir: &std::path::Path) -> Option<font::Font> {
    let dir = data_dir.join("strings").join("fonts");
    font::Font::load(ui, device, queue, &dir, "arial12").map_err(|e| log::warn!("overlay font: {e:#}")).ok()
}

/// The front end's loading screen while the game loads on a worker thread: FUN_001AB138's default case (types 0 /
/// 3, a city load) plays `flash/loading_generic_<city letter>.pck` (the city record's +4: sd s, atlanta a, detroit d,
/// tokyo t; table 0x66A458) with the `_global` values it sets (`showMenus` 1, `system` "ps2" FUN_00320AE8, `lang`
/// FUN_002BDCB8; the career / race values are left unset). When the load ends the movie gets
/// `_global.StartOfTransitionOut` = 1 (FUN_001AC1E8) and the game starts once it sets `EndOfTransitionOut` to 1
/// (FUN_001AAB40's wait).
/// A Flash player's frame as UI triangles over a w x h target, the stage stretched to it (the movie draw's screen
/// scale DAT_0070F1B0 / B4 is the frame size over the stage size, 0x20B5B4..). Textures are uploaded on first use.
/// The pause screen's layers in `rect`: `pause.swf`'s triangles, then (while open, `rows`) the item rows.
#[allow(clippy::too_many_arguments)]
fn pause_layers(
    ui: &mut mc3_render::ui::UiLayer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    p: &mut Paused,
    font: Option<&font::Font>,
    strings: &strings::Strings,
    rect: (f32, f32, f32, f32),
    rows: bool,
) -> (Vec<mc3_render::ui::UiTriangles>, Vec<mc3_render::ui::Sprite>) {
    let mut triangles = p.player.as_ref().map(|player| flash_triangles(ui, device, queue, player, &mut p.textures, rect)).unwrap_or_default();
    if let Some(r) = &mut p.rewards {
        if let Some(m) = &r.movie {
            triangles.extend(flash_triangles(ui, device, queue, m, &mut r.textures, rect));
        }
    }
    let text = match (font, &p.help) {
        (Some(font), _) if p.confirm.is_some() => confirm_sprites(font, p.confirm.as_mut().unwrap(), strings, rect),
        (Some(font), Some((b, Some(id)))) => help_text(font, b, strings.get(id), rect),
        (Some(font), _) if rows => pause_text(font, &p.menu, strings, rect),
        _ => Vec::new(),
    };
    (triangles, text)
}

/// A Flash movie from its pack (the overlay first), stepped once; None (logged) when it is missing or bad.
fn load_flash(path: &std::path::Path) -> Option<flash::Player> {
    mc3_assets::overlay::read(path)
        .map_err(|e| log::warn!("flash {}: {e}", path.display()))
        .ok()
        .and_then(|pack| mc3_assets::flash::FlashPack::parse(pack).and_then(flash::Player::new).map_err(|e| log::warn!("flash {}: {e:#}", path.display())).ok())
}

/// Uploads a Flash bitmap (its texture object +0x08) or font-page texture object with the GS sampling it sends
/// (`FlashPack::sampling`: CLAMP_1 repeat and TEX1_1 bilinear in every shipped pack).
fn flash_texture(
    ui: &mut mc3_render::ui::UiLayer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pack: &mc3_assets::flash::FlashPack,
    key: flash::TextureKey,
) -> Result<mc3_render::ui::UiTexture> {
    let (tex, object) = match key {
        flash::TextureKey::Bitmap(a) => {
            let c = pack.character_at(a).context("bitmap")?;
            (pack.bitmap(c)?, pack.u32(a + 8)?)
        }
        flash::TextureKey::Object(a) => (pack.texture(a, None)?, a),
        flash::TextureKey::White => return Ok(ui.white()),
    };
    let s = pack.sampling(object)?;
    let sampling = mc3_render::ui::UiSampling { repeat_u: s.repeat_u, repeat_v: s.repeat_v, bilinear: s.bilinear };
    Ok(ui.add_texture_sampled(device, queue, tex.width, tex.height, &tex.rgba, sampling))
}

fn flash_triangles(
    ui: &mut mc3_render::ui::UiLayer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    p: &flash::Player,
    textures: &mut std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
    (x0, y0, w, h): (f32, f32, f32, f32),
) -> Vec<mc3_render::ui::UiTriangles> {
    let stage = p.pack.stage;
    let (sx, sy) = (w / (stage[1] - stage[0]).max(1.0), h / (stage[3] - stage[2]).max(1.0));
    let batches = match p.draw() {
        Ok(b) => b,
        Err(e) => {
            log::warn!("flash draw: {e:#}");
            return Vec::new();
        }
    };
    let mut triangles = Vec::new();
    for b in batches {
        let texture = match b.texture {
            flash::TextureKey::White => ui.white(),
            key => match textures.get(&key) {
                Some(&t) => t,
                None => {
                    let t = flash_texture(ui, device, queue, &p.pack, key).unwrap_or_else(|_| ui.white());
                    textures.insert(key, t);
                    t
                }
            },
        };
        let vertices = b.vertices.iter().map(|v| mc3_render::ui::UiVertex { pos: [x0 + (v.pos[0] - stage[0]) * sx, y0 + (v.pos[1] - stage[2]) * sy], uv: v.uv, color: v.color }).collect();
        triangles.push(mc3_render::ui::UiTriangles { texture, vertices, prim: Default::default() });
    }
    triangles
}

struct Loading {
    player: Option<flash::Player>,
    textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
    rx: std::sync::mpsc::Receiver<Result<Game>>,
    loaded: Option<Game>,
    last: Instant,
    /// A restart from the pause menu: the old race stays still until the new one is up.
    restart: bool,
    /// The boot load behind the legal screen: the title screen follows it (U-02).
    legal: bool,
    /// The loader type (FUN_001AA9E8's second argument).
    ty: loadscreen::LoadType,
    /// The load-screen clip (loader +0x4008, FUN_001AC3D0) on the running audio until it has faded out and stopped
    /// (FUN_001AC368), and its fade.
    clip: Option<mc3_audio::VoiceId>,
    fade: loadscreen::ClipFade,
    /// Wall time not yet spent on whole loading-thread passes (`loadscreen::passes_due`).
    pass_acc: f32,
}

/// The title screen (MenuTitleScreen, constructor FUN_00362F10, front-end screen 0x29 at front end +0xB4): the
/// front end's entry index DAT_00617984 is 6 at boot, so FUN_00344CD8 switches to screen 0x29 with background movie
/// 6, `bg_savegame.swf` (FUN_00322350's table at 0x64CDF0). Its update FUN_003632D0 sets the movie's `PressStart`
/// to the string `Press_Start`; start / cross (events −0x3FFFF448 / −0x3FFFF434, FUN_00363060) go on to the save
/// game select (screen 0x28); after 30 s it replays `mc3intro` (FUN_004BE918) with the legal flag 0x619B06 set.
struct Title {
    /// The save game select (MenuSaveGameSelect, screen 0x28) once start was pressed, over the profiles it lists.
    saves: Option<Paused>,
    /// The save game select is the save list over the game options (DAT_006144F5 = 1, the manual save).
    save_mode: bool,
    listed: Vec<save::Listed>,
    /// The name keyboard (screen 0x11) over the save game select after `SS_CreateNewSavegame`.
    kb: Option<NameKeyboard>,
    /// The keyboard's `chat` font and `ui_keyboardparts` texture, loaded with its first use.
    kb_assets: Option<(font::Font, mc3_render::ui::UiTexture, (f32, f32))>,
    /// MenuCheats' message countdown (+0x124): 3 s after a match, 1 s after none.
    cheat_timer: f32,
    /// MenuCtrlConfig's state while it is the options link.
    ctrl: Option<CtrlConfig>,
    /// The keyboard screen's state while it is the options link (a port addition): the action waiting for a key,
    /// and the time before the list takes input again.
    keys_cfg: Option<(Option<usize>, f32)>,
    /// The main menu once a save (or none) was chosen.
    menu: Option<Paused>,
    /// The arcade set-up screen over the main menu (MenuArcade, screen 0x19).
    arcade: Option<Arcade>,
    /// The career menu over the main menu (MenuCareer, screen 0x1C).
    career: Option<CareerMenu>,
    /// The options screen over the main menu (MenuGeneral, screen 7).
    options: Option<Paused>,
    /// A screen linked from the options screen (MenuAudio, screen 9).
    options_link: Option<Paused>,
    player: Option<flash::Player>,
    textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
    idle: f32,
    last: Instant,
    prev_pad: u32,
    /// The mouse buttons and frame-pixel cursor at the last update (U-09's hover and click edges).
    prev_mouse: u32,
    cursor: Option<(f32, f32)>,
}

impl Title {
    fn new(args: &Args, press_start: &str) -> Title {
        let tune = std::path::PathBuf::from(args.tune.as_deref().unwrap_or("../out/assets/tune"));
        let path = tune.parent().unwrap_or(&tune).join("flash").join("bg_savegame.pck");
        let player = mc3_assets::overlay::read(&path)
            .map_err(|e| log::warn!("title screen {}: {e}", path.display()))
            .ok()
            .and_then(|pack| mc3_assets::flash::FlashPack::parse(pack).and_then(flash::Player::new).map_err(|e| log::warn!("title screen: {e:#}")).ok())
            .map(|mut p| {
                p.set_global("system", flash::Value::Str("ps2".into()));
                p.set_global("lang", flash::Value::Str(args.settings.lang().into()));
                p.set_global("PressStart", flash::Value::Str(press_start.into()));
                p
            });
        Title { saves: None, save_mode: false, listed: Vec::new(), kb: None, kb_assets: None, cheat_timer: 0.0, ctrl: None, keys_cfg: None, menu: None, arcade: None, career: None, options: None, options_link: None, player, textures: std::collections::HashMap::new(), idle: 0.0, last: Instant::now(), prev_pad: u32::MAX, prev_mouse: 0, cursor: None }
    }
}

/// MenuArcade (front-end screen 0x19, FUN_0033C750, frontend.md "Arcade") on `bg_arcade.swf` (background 1,
/// `MenuOptionScreen` 1, the heading `CM_Arcade`), with its race set-up and the four cities' race lists.
struct Arcade {
    screen: Paused,
    setup: frontend::ArcadeSetup,
    world: ArcadeLists,
    /// MenuCustom (screen 0x1A) after cross: the race options over the same background.
    custom: Option<frontend::CustomOptions>,
    /// MenuCustomRaceType (screen 0x1B) after MenuCustom's cross: laps and Last Man Out.
    race_type: Option<frontend::RaceTypeOptions>,
    /// The battle set-up (FUN_0033EB28's defaults at MenuArcade's cross, edited on MenuCustomRaceType).
    battle: frontend::BattleOptions,
    /// MenuCustomRaceType's byte +0x124: flag transfer off (capture the flag as type 15), kept across visits.
    flag_transfer_off: bool,
    /// The players' cars (DAT_006F2CF0 / F2) and what the car select steps over: the garage slots' cars and profile
    /// names (empty: the engine loads no save, S-01), the vehicle names, the showroom order and the unlocks.
    cars: Vec<frontend::CarChoice>,
    garage: Vec<String>,
    garage_names: Vec<String>,
    /// The slots' configuration records (`garage::Slot::config`).
    garage_configs: Vec<Option<String>>,
    vehicles: Vec<String>,
    order: Vec<usize>,
    car_unlocked: Vec<bool>,
}

/// The on-screen keyboard as the save game select opens it (FUN_0037E4D8: heading `KB_EnterSaveName`, the name at
/// most 8 characters (FUN_005861F8), shift off and not allowed, punctuation keys off (FUN_0037E808: +0x54 = 1)).
struct NameKeyboard {
    kb: keyboard::Keyboard,
    look: keyboard::Look,
    heading: String,
    /// The heading's position (the menu's `KeyboardTitlePosX` / `Y`, FUN_00380D18 → vt+0x94).
    heading_pos: (f32, f32),
}

impl NameKeyboard {
    fn for_save(tune: &std::path::Path, lang: &'static str) -> NameKeyboard {
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(tune, false, lang, name)).map_err(|e| log::warn!("keyboard: {e:#}")).unwrap_or_default();
        let menu = load("menusavegameselect.ui");
        // FUN_00341DA8's keyboard: 10 columns, buffer 0x78, flags 0x66.
        let mut kb = keyboard::Keyboard::new(10, 0x78, keyboard::DIGITS | keyboard::LETTERS | keyboard::PUNCT_C | keyboard::SIDE);
        kb.no_punct = true;
        kb.shift = false;
        kb.shift_enabled = false;
        kb.set_max_len(8);
        kb.reset();
        kb.set_text("");
        let look = keyboard::Look::from_tune(&load("chatkeyboard.ui")).save_select((menu.f32("KeyboardPosX", 125.0), menu.f32("KeyboardPosY", 200.0)));
        NameKeyboard { kb, look, heading: "KB_EnterSaveName".into(), heading_pos: (menu.f32("KeyboardTitlePosX", 65.0), menu.f32("KeyboardTitlePosY", 140.0)) }
    }

    /// The keyboard as MenuCheats' activation (FUN_0034A130) sets it: the same keyboard object (front end +0x128,
    /// FUN_00341DA8's flags 0x66) with the punctuation keys on (+0x54 = 0), the text cleared (FUN_00584438), at most
    /// 24 characters (FUN_005861F8(0x18)), shift allowed (+0x52 = 1), the heading `KB_EnterCheat`, textLeft −12,
    /// textTop −15, keySpace 30, textScale 1.1, the character alpha 0.8 and the key colour 0.6 grey, at
    /// `menucheats.ui`'s `KeyboardPosX` / `Y` and `KeyboardTitlePosX` / `Y` (vt+0xEC, FUN_00380D18). +0x53 = 1 lets R2
    /// open the side column (`KB_Set` etc.), its slots labelled with the saved hotkeys (FUN_00585DE0).
    fn for_cheats(tune: &std::path::Path, lang: &'static str, hotkeys: &[String]) -> NameKeyboard {
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(tune, false, lang, name)).map_err(|e| log::warn!("keyboard: {e:#}")).unwrap_or_default();
        let menu = load("menucheats.ui");
        let mut kb = keyboard::Keyboard::new(10, 0x78, keyboard::DIGITS | keyboard::LETTERS | keyboard::PUNCT_C | keyboard::SIDE);
        kb.no_punct = false;
        kb.shift_enabled = true;
        kb.set_max_len(24);
        kb.reset();
        kb.set_text("");
        kb.side_enabled = true;
        kb.set_hotkeys(hotkeys);
        let mut look = keyboard::Look::from_tune(&load("chatkeyboard.ui")).save_select((menu.f32("KeyboardPosX", 125.0), menu.f32("KeyboardPosY", 150.0)));
        look.text_left = -12.0;
        look.text_top = -15.0;
        NameKeyboard { kb, look, heading: "KB_EnterCheat".into(), heading_pos: (menu.f32("KeyboardTitlePosX", 60.0), menu.f32("KeyboardTitlePosY", 95.0)) }
    }

    /// The keyboard as MenuNickname's activation (FUN_003572F8) sets it: the text the current nickname
    /// (DAT_006E088C), punctuation on (+0x54 = 0), at most 20 characters (FUN_005861F8(0x14)), shift allowed
    /// (+0x52 = 1), R2's side column off (+0x53 = 0, +0x4D = 0), the heading `KB_EnterNickname` and the cheat screen's
    /// look (textLeft −12, textTop −15, keySpace 30, textScale 1.1, alpha 0.8, key colour 0.6) at `menunickname.ui`'s
    /// positions (the constructor FUN_00357238's defaults 125 / 150 / 60 / 95).
    fn for_nickname(tune: &std::path::Path, lang: &'static str, nickname: &str) -> NameKeyboard {
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(tune, false, lang, name)).map_err(|e| log::warn!("keyboard: {e:#}")).unwrap_or_default();
        let menu = load("menunickname.ui");
        let mut kb = keyboard::Keyboard::new(10, 0x78, keyboard::DIGITS | keyboard::LETTERS | keyboard::PUNCT_C | keyboard::SIDE);
        kb.no_punct = false;
        kb.shift_enabled = true;
        kb.set_max_len(20);
        kb.reset();
        kb.set_text(nickname);
        let mut look = keyboard::Look::from_tune(&load("chatkeyboard.ui")).save_select((menu.f32("KeyboardPosX", 125.0), menu.f32("KeyboardPosY", 150.0)));
        look.text_left = -12.0;
        look.text_top = -15.0;
        NameKeyboard { kb, look, heading: "KB_EnterNickname".into(), heading_pos: (menu.f32("KeyboardTitlePosX", 60.0), menu.f32("KeyboardTitlePosY", 95.0)) }
    }
}

/// MenuCtrlConfig (screen 0x0C, frontend.md "Controller config (MenuCtrlConfig)"): the working map (0x6F40D8 + slot ·
/// 0x140), the presets of `psx2_controls.maps`, the action row waiting for an input (states 3 / 2), the time left
/// before the list takes input again (+0x84: 0.7 s, +0x88, after each return to state 1) and whether a row is
/// marked unmapped (+0x8C).
struct CtrlConfig {
    bindings: controlmap::Bindings,
    presets: Vec<(String, controlmap::Bindings)>,
    capture: Option<usize>,
    wait: f32,
    marked: bool,
}

impl CtrlConfig {
    /// The screen as FUN_00381978 opens it: the working map from the profile's (the saved `pad_bindings`, else the
    /// scheme's preset), the rows built and the first selectable row selected.
    fn open(tune: &std::path::Path, settings: &settings::Settings, strings: &strings::Strings) -> (Paused, CtrlConfig) {
        let mut screen = Paused::ctrl_config(tune, settings.lang(), strings);
        let c = CtrlConfig::new(tune, settings, &mut screen);
        (screen, c)
    }

    /// The working map and rows on `screen`, the first selectable row selected.
    fn new(tune: &std::path::Path, settings: &settings::Settings, screen: &mut Paused) -> CtrlConfig {
        let presets = CtrlConfig::presets(tune);
        let bindings = match settings.pad_bindings.as_deref() {
            Some(b) if b.len() == 40 => std::array::from_fn(|i| (b[i][0], b[i][1])),
            _ => {
                let k = match settings.pad_scheme.to_ascii_lowercase().as_str() {
                    "b" => 1,
                    "c" => 2,
                    _ => 0,
                };
                presets.get(k).map(|p| p.1).unwrap_or([(0, 0); 40])
            }
        };
        let mut c = CtrlConfig { bindings, presets, capture: None, wait: 0.7, marked: false };
        c.rebuild(screen);
        screen.menu.select_first();
        c
    }

    /// The presets (FUN_004BA958's `.maps` list: `Filename` and `Name` per `Map`, each loaded by FUN_004BA020).
    fn presets(tune: &std::path::Path) -> Vec<(String, controlmap::Bindings)> {
        let dir = tune.join("controller");
        let list = std::fs::read_to_string(mc3_assets::overlay::resolve(&dir.join("psx2_controls.maps"))).map_err(|e| log::warn!("controller presets: {e}")).unwrap_or_default();
        let mut out = Vec::new();
        let mut file = None;
        for line in list.lines() {
            let mut w = line.split_whitespace();
            match (w.next(), w.next()) {
                (Some("Filename"), Some(f)) => file = Some(f.to_string()),
                (Some("Name"), Some(n)) => {
                    if let Some(f) = file.take() {
                        let t = mc3_assets::tune::Tune::load(dir.join(format!("{f}.map"))).map_err(|e| log::warn!("controller preset {f}: {e:#}")).unwrap_or_default();
                        out.push((n.to_string(), controlmap::bindings_from_tune(&t)));
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// FUN_00383140 on the screen's list, keeping the selection.
    fn rebuild(&mut self, screen: &mut Paused) {
        let names: Vec<String> = self.presets.iter().map(|(n, _)| n.clone()).collect();
        // An unmapped row's column 0 gets the default texture (DAT_006F4864, as every image cell starts), which the
        // list's image draw FUN_0058A4E0 skips: nothing shows, the rows only set the screen's +0x8C (`marked`).
        let (items, unmapped) = frontend::ctrl_config_items(&self.bindings, &names);
        self.marked = unmapped.iter().any(|&a| a);
        screen.menu.set_items(items);
    }
}

/// The keyboard's font (`chat`) and key texture (`ui_keyboardparts`), loaded when a keyboard first opens.
fn keyboard_assets(
    ui: &mut mc3_render::ui::UiLayer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene_dir: &std::path::Path,
    tune: &std::path::Path,
) -> anyhow::Result<(font::Font, mc3_render::ui::UiTexture, (f32, f32))> {
    let chat = font::Font::load(ui, device, queue, &scene_dir.join("strings").join("fonts"), "chat")?;
    let png = tune.parent().and_then(|a| a.parent()).context("no out folder")?.join("png").join("texture").join("ui_keyboardparts.png");
    let img = image::open(mc3_assets::overlay::resolve(&png)).with_context(|| format!("reading {}", png.display()))?.to_rgba8();
    let (w, h) = img.dimensions();
    Ok((chat, ui.add_texture(device, queue, w, h, &img), (w as f32, h as f32)))
}

/// The keyboard's sprites in the frame (FUN_00585290 with FUN_00584970 per key, then the heading FUN_00581550), in
/// the 640 × 448 frame mapped onto `rect`.
fn keyboard_sprites(
    nk: &NameKeyboard,
    (font, tex, (tw, th)): &(font::Font, mc3_render::ui::UiTexture, (f32, f32)),
    heading_font: Option<&font::Font>,
    strings: &strings::Strings,
    (x0, y0, w, h): (f32, f32, f32, f32),
) -> Vec<mc3_render::ui::Sprite> {
    use mc3_render::ui::Sprite;
    let (kb, look) = (&nk.kb, &nk.look);
    let scale = look.text_scale;
    let ks = look.key_space;
    let mut out = Vec::new();
    // +0x80: the height of `W` (FUN_002BD9F0) when unset (−1).
    let hw = font.layout_box("W", 0.0, 0.0, scale, [1.0; 4], font::Align::Left, None).1 as i32 as f32;
    // Characters, punctuation and the hotkey slots draw their text (a slot's longer than 18 characters as its first
    // 14 and `...`); the other keys their string.
    let label = |k: &keyboard::Key| {
        let t = if kb.shift { &k.upper } else { &k.lower };
        if matches!(k.kind, keyboard::CHAR | keyboard::PUNCT | keyboard::SIDE_SLOT) {
            if k.kind == keyboard::SIDE_SLOT && t.chars().count() > 18 {
                format!("{}...", t.chars().take(14).collect::<String>())
            } else {
                t.clone()
            }
        } else {
            strings.get(t).to_string()
        }
    };
    // With the side column open (+0x4D) its keys take the grid's rows (FUN_00585290): row r's slot from column 0,
    // the last row `Back` then `KB_Set`.
    let side_key = |r: usize, c: usize| {
        if c == 0 {
            kb.side.get(r).copied()
        } else {
            kb.side.last().copied()
        }
    };
    for r in 0..kb.rows {
        let mut c = 0;
        while c < kb.cols {
            let cell = if kb.side_open { side_key(r, c) } else { kb.key_at(r, c) };
            let Some(k) = cell else {
                c += 1;
                continue;
            };
            let key = &kb.keys[k];
            let kw = key.width.max(1) as f32;
            let (bw, bh) = (ks * kw, hw + 6.0);
            let bx = look.left + ks * c as f32 - (bw / (kw * 2.0)).trunc();
            let by = look.top + ks * r as f32 - (bh / 2.0).trunc();
            let color = keyboard::key_color(kb, k, look);
            let [u0, v0, u1, v1] = keyboard::key_uv(key.width, kb.cursor_key() == Some(k));
            out.push(Sprite::new(*tex, [bx, by, bw, bh], [u0 / tw, v0 / th, u1 / tw, v1 / th], color));
            let text = label(key);
            let (mw, mh) = font.layout_box(&text, 0.0, 0.0, scale, color, font::Align::Left, None);
            let cx = look.text_left + bx + (bw / 2.0).trunc() - ((mw as i32 / 2) + 6) as f32;
            let cy = look.text_top + by + (bh / 2.0).trunc() - (mh as i32 / 2) as f32;
            font.layout_box(&text, cx, cy, scale, color, font::Align::Left, Some(&mut out));
            c += key.width.max(1) as usize;
        }
    }
    // The text field: the wide part across the columns below the rows, two `W` heights + 5 tall; red (225, 20, 20)
    // once the text is at its limit or flashing during the duplicate-name warning, else the key colour. The warning
    // shows `KB_Duplicate_Name` in place of the text.
    let fx = look.left - (ks / 2.0).trunc();
    let fy = look.top + kb.rows as f32 * ks;
    let fc = if kb.field_red() { [225.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, look.key_color[3]] } else { look.key_color };
    out.push(Sprite::new(*tex, [fx, fy, ks * kb.cols as f32, 2.0 * hw + 5.0], [1.0 / tw, 48.0 / th, 160.0 / tw, 23.0 / th], fc));
    let field = if kb.duplicate > 0.0 { strings.get("KB_Duplicate_Name") } else { kb.text.as_str() };
    font.layout_box(field, fx + 10.0, fy + 3.0, scale, look.select_color, font::Align::Left, Some(&mut out));
    if kb.blink < 30 {
        font.layout_box("|", fx + 10.0, fy + 3.0, scale, look.select_color, font::Align::Left, Some(&mut out));
    }
    // The heading (FUN_00581550 at rest): a shadow 4 left and 5 up in (0, 0, 0, 0.22), then the text in (0.55, 0.41,
    // 0.22, 1), `smallspace` at scale 1.
    if let Some(hf) = heading_font {
        let t = strings.get(&nk.heading);
        let (hx, hy) = nk.heading_pos;
        hf.layout_box(t, hx - 4.0, hy - 5.0, 1.0, [0.0, 0.0, 0.0, 0.22], font::Align::Left, Some(&mut out));
        hf.layout_box(t, hx, hy, 1.0, [0.55, 0.41, 0.22, 1.0], font::Align::Left, Some(&mut out));
    }
    let (fx, fy) = (w / hud::FRAME_W, h / hud::FRAME_H);
    for s in &mut out {
        s.dst[0] = x0 + s.dst[0] * fx;
        s.dst[2] *= fx;
        s.dst[1] = y0 + s.dst[1] * fy;
        s.dst[3] *= fy;
    }
    out
}

/// The replay's help text (FUN_001BB1E0, Game_Loop 0x1A2D34): with the recorder's +4 set, the race state above 3 and
/// the player HUD's splash 0x18 (the song title) not showing, the four `REPLAY_*` lines stacked from (18, display
/// height − 106) in steps of 17, `smallspace` at 0.6 in 0x80F5E6BF, in the 512 x 448 frame mapped to `rect`. Front end
/// +0xD8 (1 = the race's screen up) is taken as no menu over the race.
/// The world labels (FUN_003EED00) of this update in the `smallspace` font, laid out in the 512 x 448 frame and
/// scaled to `rect`: the text (FUN_002BC8A0 through the label's box) and the line strips (FUN_00530200 type 2 with
/// the white texture DAT_006F4864).
fn world_label_layers(game: &Game, font: &font::Font, white: mc3_render::ui::UiTexture, (ox, oy, fw, fh): (f32, f32, f32, f32)) -> (Vec<mc3_render::ui::Sprite>, Vec<mc3_render::ui::UiTriangles>) {
    let (mut sprites, mut lines) = (Vec::new(), Vec::new());
    let Some(vp) = game.last_view_proj else { return (sprites, lines) };
    let frame = (hud::FRAME_W, hud::FRAME_H);
    let (sx, sy) = (fw / frame.0, fh / frame.1);
    for l in &game.world_labels {
        let width = |i: usize| l.lines[i].as_deref().map_or(0.0, |t| font.layout_box(t, 0.0, 0.0, worldlabel::SCALE, [1.0; 4], font::Align::Left, None).0);
        let Some(d) = worldlabel::layout(l, game.last_eye, worldlabel::project(vp, l.marker, frame), frame, width) else { continue };
        for t in &d.texts {
            let Some(text) = l.lines[t.line].as_deref() else { continue };
            let align = if t.right { font::Align::Right(0.0) } else { font::Align::Centre(0.0) };
            let start = sprites.len();
            font.layout_box(text, t.x.trunc(), t.y.trunc(), worldlabel::SCALE, t.color, align, Some(&mut sprites));
            for s in &mut sprites[start..] {
                s.dst = [s.dst[0] * sx + ox, s.dst[1] * sy + oy, s.dst[2] * sx, s.dst[3] * sy];
            }
        }
        for (points, color) in d.strips {
            let vertices = points.iter().map(|p| mc3_render::ui::UiVertex { pos: [p[0] * sx + ox, p[1] * sy + oy], uv: [0.0, 0.0], color }).collect();
            lines.push(mc3_render::ui::UiTriangles { texture: white, vertices, prim: mc3_render::ui::UiPrim::LineStrip });
        }
    }
    (sprites, lines)
}

fn replay_help_sprites(game: &Game, hud: Option<&hud::Hud>, font: &font::Font, rect: (f32, f32, f32, f32)) -> Vec<mc3_render::ui::Sprite> {
    let mut out = Vec::new();
    let state = game.race.as_ref().map_or(0, |(_, c)| c.state);
    let shown = game.replaying && game.replay.as_ref().is_some_and(|r| r.show_text) && 3 < state;
    let song = hud.is_some_and(|h| h.splash_showing(&game.splashes, 0x18, game.clock));
    if !shown || song {
        return out;
    }
    let mut y = hud::FRAME_H - replay::HELP_FROM_BOTTOM;
    for id in replay::HELP_LINES {
        font.layout_box(game.strings.get(id), replay::HELP_X, y, replay::HELP_SCALE, replay::HELP_COLOUR, font::Align::Left, Some(&mut out));
        y += replay::HELP_STEP;
    }
    let (x0, y0, w, h) = rect;
    let (fx, fy) = (w / hud::FRAME_W, h / hud::FRAME_H);
    for s in &mut out {
        s.dst[0] = x0 + s.dst[0] * fx;
        s.dst[2] *= fx;
        s.dst[1] = y0 + s.dst[1] * fy;
        s.dst[3] *= fy;
    }
    out
}

/// `--stats-record`'s records (`KEY[@SID]=VALUE`, set).
fn stats_by_hand(text: &str) -> stats::Stats {
    let mut s = stats::Stats::new();
    for part in text.split(',').filter(|p| !p.is_empty()) {
        let Some((key, v)) = part.split_once('=') else { continue };
        let (name, sid) = key.split_once('@').map_or((key, 0), |(n, i)| (n, i.parse().unwrap_or(0)));
        let value = v.parse::<i32>().map(stats::Value::Int).or_else(|_| v.parse::<f32>().map(stats::Value::Float));
        if let Ok(value) = value {
            s.record_id(name, sid, stats::Mode::Set, value);
        }
    }
    s
}

/// `--export-ps2-save DIR --profile NAME`: the saved profile as the PS2 writes it (savegame.md): the folder
/// `BESLES-53717<name>` with the career file (a new profile's options, FUN_004BB5F8, with the profile's names, garage
/// and car records; the career stream; the slot bytes), `file01` (the default user races: the engine keeps none),
/// `icon.sys` and the icon `iconview.ico`.
/// The export's own choices: English (language 0), DAT_0061C4A4 clear, the PAL region (DAT_00619AF4 = 2) and `rand`
/// seed 1 for the plates; a profile whose career never ran gets a new career's stream.
fn export_ps2_save(args: &Args, out: &std::path::Path) -> Result<()> {
    let name = args.profile.as_deref().context("--export-ps2-save needs --profile NAME")?;
    let dir = save::Save::dir().context("no per-user folder")?;
    let s = save::Save::load(&save::Save::file(&dir, name)).with_context(|| format!("profile {name}"))?;
    let tune_dir = std::path::PathBuf::from(args.tune.as_deref().unwrap_or("../out/assets/tune"));
    let scene_dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let vehicles = hud::vehicle_names(&mc3_assets::overlay::read_to_string(tune_dir.join("vehicle").join("vehicle.lst"))?);
    let customdata = tune_dir.join("vehicle").join("customdata");
    let carcfg = |v: &str| Tune::load(customdata.join(format!("{v}.carcfg"))).ok();
    let map = CtrlConfig::presets(&tune_dir).first().map(|p| p.1).unwrap_or([(0, 0); 40]);
    let strings = strings::Strings::load(&scene_dir.join("strings"), "en");
    let text = |id: &str| strings.lookup(id).map(str::to_string);
    let env = ps2save::OptionsEnv { vehicles: &vehicles, carcfg: &carcfg, map, text: &text, af4: 2, language: 0, c4a4: false, seed: 1 };
    let mut o = ps2save::default_options(&env);
    let mut seed = 1;
    ps2save::put_profile(&mut o, &s.profile, s.nickname.as_deref().unwrap_or(&s.profile));
    let slots: Vec<(Option<usize>, Option<Tune>, String)> = s
        .garage
        .iter()
        .map(|g| (vehicles.iter().position(|v| v.eq_ignore_ascii_case(&g.car)), g.config.as_deref().and_then(carcfg), g.name.clone()))
        .collect();
    ps2save::put_garage(&mut o, &slots, s.current, &mut seed);
    for c in &s.cars {
        if let Some(i) = vehicles.iter().position(|v| v.eq_ignore_ascii_case(&c.car)) {
            ps2save::put_car_record(&mut o, i, &garage::CarRecord { spent: c.spent, perf_owned: c.perf_owned });
        }
    }
    let fields = match s.career() {
        Some(f) => f,
        None => career_root::Career::load(&tune_dir, 1)?.save(0.0),
    };
    let stream = careerstream::encode(&fields)?;
    let (t, _) = career::load(&tune_dir)?;
    let stamp = ps2save::stamp(std::array::from_fn(|c| t.races[c].len()));
    let file = ps2save::career_file(stamp, &o, s.percent as f32, s.city as i32, &stream)?;
    let folder = format!("BESLES-53717{}", s.profile);
    let root = out.join(&folder);
    std::fs::create_dir_all(&root)?;
    std::fs::write(root.join(&folder), &file)?;
    std::fs::write(root.join("file01"), userraces::UserRaces::default().to_file())?;
    std::fs::write(root.join("icon.sys"), ps2save::icon_sys(s.percent as f32, &s.profile))?;
    // FUN_00236120 copies the icon from the disc.
    std::fs::write(root.join("iconview.ico"), mc3_assets::overlay::read(&tune_dir.parent().unwrap_or(&tune_dir).join("psx2icon").join("iconview.psi"))?)?;
    println!("{}: career file {} bytes (stream {} bytes), file01, icon.sys, iconview.ico", root.display(), file.len(), stream.len());
    Ok(())
}

/// `--import-ps2-save DIR`: a PS2 card save folder (the career file named as the folder, savegame.md) made a profile in
/// the saves folder. The file must carry this data's stamp (the game's error −10 otherwise); the career stream is read
/// through the career (FUN_004BF990's order) and written back in the PC form with its statistics; the profile name,
/// nickname, garage slots (vehicle and name; the slots' visual configuration is not kept by the PC save) and car
/// records come from the options; the percentage and city from the slot bytes. An existing profile is not replaced.
/// A card image or archive (`.ps2`, `.max`, `.psu`) needs the folder taken out of it first.
fn import_ps2_save(args: &Args, folder: &std::path::Path) -> Result<()> {
    let name = folder.file_name().and_then(|n| n.to_str()).context("save folder name")?;
    let file = std::fs::read(folder.join(name)).with_context(|| format!("{}", folder.join(name).display()))?;
    let tune_dir = std::path::PathBuf::from(args.tune.as_deref().unwrap_or("../out/assets/tune"));
    let (t, _) = career::load(&tune_dir)?;
    let stamp = ps2save::stamp(std::array::from_fn(|c| t.races[c].len()));
    let (options, block) = ps2save::read_career_file(&file, stamp)?;
    let p = ps2save::read_profile(options);
    let vehicles = hud::vehicle_names(&mc3_assets::overlay::read_to_string(tune_dir.join("vehicle").join("vehicle.lst"))?);
    let mut c = career_root::Career::load(&tune_dir, 1)?;
    let mut f = taskmgr::Fields::from_stream(block)?;
    c.load_save(&mut f, false);
    if !f.stream_done() {
        bail!("the career stream was not read to its end");
    }
    let profile = if p.profile.is_empty() { name.trim_start_matches("BESLES-53717").to_string() } else { p.profile.clone() };
    let mut s = save::Save::new(&profile);
    s.nickname = Some(if p.nickname.is_empty() { profile.clone() } else { p.nickname.clone() });
    s.garage = p.slots.iter().map(|(car, n)| save::SavedSlot { car: car.clone(), name: n.clone(), config: None }).collect();
    s.current = p.current;
    for (i, r) in &p.cars {
        if let Some(v) = vehicles.get(*i) {
            s.set_car_record(v, r);
        }
    }
    s.money = c.kb.money;
    s.set_stats(&c.kb.stats);
    s.set_career(&c.save(0.0));
    s.percent = file[0x12928] as i32;
    s.city = file[0x12929] as u32;
    let dir = save::Save::dir().context("no per-user folder")?;
    let path = save::Save::file(&dir, &profile);
    if path.exists() {
        bail!("profile {profile} exists ({}); not replaced", path.display());
    }
    std::fs::create_dir_all(&dir)?;
    s.store(&path)?;
    println!("{}: profile {profile}, {} garage slots, money {}", path.display(), s.garage.len(), s.money);
    Ok(())
}

/// `--profile NAME`'s save: loaded from the saves folder, or a new one written there (as the settings file is).
fn load_profile(name: &str) -> Option<save::Save> {
    let Some(dir) = save::Save::dir() else {
        log::warn!("profile {name}: no per-user folder");
        return None;
    };
    let path = save::Save::file(&dir, name);
    if path.is_file() {
        return save::Save::load(&path).map_err(|e| log::warn!("profile {name}: {e:#}")).ok();
    }
    let s = save::Save::new(name);
    if let Err(e) = s.store(&path) {
        log::warn!("profile {name}: {e:#}");
    }
    log::info!("profile {name}: new save {}", path.display());
    Some(s)
}

/// MenuCareer (front-end screen 0x1C, frontend.md "Career menu") on `bg_career.swf`. The engine loads no save
/// (S-01): the garage is empty and the career is new, so its items are `BuyACar` and `KB_EnterNickname` unless the
/// profile's rules say otherwise.
struct CareerMenu {
    screen: Paused,
    ctx: frontend::CareerMenuContext,
    /// Its `StatsDisplay` screen (MenuStatsDisplay, screen 0x39).
    stats: Option<StatsMenu>,
}

/// MenuStatsDisplay (screen 0x39, `statsscreen`, frontend.md "Stats screen") on the career's `bg_career`: its menu
/// list (+0xFC: the categories in state 0, the race filter in state 2), `StatsList` (+0x138) and `StatsHeadings`
/// (+0x13C) shown in state 1, the state +0x128, the category +0x124 and the race filter.
struct StatsMenu {
    screen: Paused,
    list: pause::PauseMenu,
    headings: pause::PauseMenu,
    state: u8,
    category: usize,
    filter: statsscreen::RaceFilter,
    /// Per city record: each `.loc` race's (name, type, laps); the vehicle table's names.
    races: Vec<Vec<(String, i32, u8)>>,
    vehicles: Vec<String>,
    /// FUN_00380AC0(this, 0): more than one city with races is unlocked (FUN_004D42A8).
    cities_value: bool,
    units: statsscreen::Units,
}

impl StatsMenu {
    /// The activation FUN_00360C18: the play time is first added to `ghTP` (FUN_004BEFD0, hours) and cleared; the
    /// categories (FUN_00360DE0) and the race filter (FUN_00362618) are read, the state is 0, and the lists are
    /// built (vt+0xE4 FUN_00360D68).
    fn open(args: &Args, game: &mut Game) -> Result<StatsMenu> {
        let tune = std::path::PathBuf::from(game.tune_dir.as_deref().context("no tune folder")?);
        let lang = args.settings.lang();
        game.stats.record("ghTP", stats::Mode::Add, stats::Value::Float(game.play_time / 3600.0));
        game.play_time = 0.0;
        let (races, vehicles, cities_value) = match &game.career {
            Some((t, u, p)) => {
                let races: Vec<Vec<(String, i32, u8)>> = (0..statsscreen::CITIES).map(|c| t.races.get(c).map(|names| names.iter().zip(&t.recs[c]).map(|(n, r)| (n.clone(), r.race_type, r.laps)).collect()).unwrap_or_default()).collect();
                let open = (0..statsscreen::CITIES).filter(|&c| !races[c].is_empty() && career::city_unlocked(u, p, c, game.cheats.unlock)).count();
                (races, t.vehicles.clone(), open > 1)
            }
            None => (vec![Vec::new(); statsscreen::CITIES], Vec::new(), false),
        };
        let race = |c: usize, r: usize| races.get(c)?.get(r).map(|x| (x.1, x.2));
        let filter = statsscreen::RaceFilter::new(&statsscreen::query(&game.stats, b'r', None), race);
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(&tune, false, lang, name)).map_err(|e| log::warn!("stats screen: {e:#}")).unwrap_or_default();
        let table = |name: &str| {
            let t = load(&format!("{}.ui", name.to_ascii_lowercase()));
            let col = |n: u8, k: &str, d: f32| t.f32(&format!("Column_{n}.{k}"), d);
            let mut style = pause::Style::from_tunes(&t, &t);
            style.x = t.f32(&format!("{name}.PosX"), 0.0);
            style.y = t.f32(&format!("{name}.PosY"), 0.0);
            style.vert_offset = col(0, "OffsetY", 0.0);
            style.width = col(0, "Width", 0.0);
            style.align = col(0, "AlignmentH", 1.0) as i32;
            let mut m = pause::PauseMenu::new(style, Vec::new());
            // Columns 2 and 4 after the widths before them.
            let x2 = col(0, "Width", 0.0) + col(1, "Width", 0.0);
            let x4 = x2 + col(2, "Width", 0.0) + col(3, "Width", 0.0);
            m.columns = vec![(x2, col(2, "Width", 0.0), col(2, "AlignmentH", 1.0) as i32), (x4, col(4, "Width", 0.0), col(4, "AlignmentH", 1.0) as i32)];
            m
        };
        let screen = Paused::front_end_screen(&tune, lang, "menustatsdisplay.ui", "bg_career", Vec::new(), frontend::CAREER_OPTION_SCREEN, Some(game.strings.get("CM_Internet_Leaderboard")));
        let units = statsscreen::Units { metric: lang != "en", pal: true };
        let mut s = StatsMenu { screen, list: table("StatsList"), headings: table("StatsHeadings"), state: 0, category: 0, filter, races, vehicles, cities_value, units };
        s.rebuild(&game.stats);
        Ok(s)
    }

    /// vt+0xE4 FUN_00360D68 by the state: 0 the categories (FUN_003611D0: the categories with records, the
    /// selection kept on the last category when it still has them, else the first that has), 1 the stats list
    /// (FUN_00361400: FUN_00361650 for the general / career / city lists, FUN_00361820 the races matching the
    /// filter with their best time and average speed, FUN_00361BA8 the vehicles' wins and distance), 2 the race
    /// filter (FUN_00361490: `ST_ShowRaceStats`, the city `CM_<city>` (a value line when several cities are
    /// open), the race type name). The update (FUN_003620F8) sets `showbar` 0 and `MenuOptionScreen` 6 in state 1,
    /// else 1 and 1.
    fn rebuild(&mut self, stats: &stats::Stats) {
        let item = |label: String, action, value| pause::Item { label: label.into(), action, value };
        let items = match self.state {
            0 => {
                let present = statsscreen::categories(stats);
                if !present.get(self.category).copied().unwrap_or(false) {
                    self.category = present.iter().position(|&p| p).unwrap_or(0);
                }
                let items: Vec<pause::Item> = statsscreen::CATEGORIES.iter().enumerate().filter(|(i, _)| present[*i]).map(|(i, (_, l))| item(l.to_string(), pause::Action::StatsCategory(i as u8), false)).collect();
                let selected = items.iter().position(|i| i.action == pause::Action::StatsCategory(self.category as u8)).unwrap_or(0);
                self.set_menu(items, selected);
                return self.show(stats);
            }
            2 => {
                let city = career::CITIES[self.filter.city.min(3)];
                let ty = statsscreen::race_type_name(self.filter.race_type, self.filter.circuit).unwrap_or("");
                vec![
                    item("ST_ShowRaceStats".into(), pause::Action::StatsShowRaces, false),
                    item(format!("CM_{city}"), pause::Action::StatsCity, self.cities_value),
                    item(ty.to_string(), pause::Action::StatsRaceType, true),
                ]
            }
            _ => {
                return self.show(stats);
            }
        };
        self.set_menu(items, 0);
        self.show(stats);
    }

    fn set_menu(&mut self, items: Vec<pause::Item>, selected: usize) {
        let style = self.screen.menu.style;
        self.screen.menu = pause::PauseMenu::new(style, items);
        for _ in 0..selected {
            self.screen.menu.down();
        }
        let _ = pause::take_sounds();
    }

    /// State 1's lists (FUN_00361400), and the movie's `showbar` / `MenuOptionScreen` (FUN_003620F8).
    fn show(&mut self, stats: &stats::Stats) {
        let on = self.state == 1;
        if let Some(player) = &mut self.screen.player {
            player.set_global("showbar", flash::Value::Int(if on { 0 } else { 1 }));
            player.set_global("MenuOptionScreen", flash::Value::Int(if on { 6 } else { 1 }));
        }
        if !on {
            return;
        }
        let u = self.units;
        let (rows, keys) = match self.category {
            statsscreen::RACES => {
                let race = |c: usize, r: usize| self.races.get(c)?.get(r).map(|x| (x.1, x.2));
                let recs: Vec<_> = statsscreen::query(stats, b'r', None).into_iter().filter(|r| self.filter.matches(r.0, race)).collect();
                let name = |sid: u16| {
                    let (r, c) = statsscreen::race_of(sid);
                    format!("CM_{}", self.races.get(c).and_then(|l| l.get(r)).map_or("", |x| x.0.as_str()))
                };
                (statsscreen::keyed_rows(&recs, statsscreen::RACE_KEYS, name, u), Some(statsscreen::RACE_KEYS))
            }
            statsscreen::VEHICLES => {
                let recs = statsscreen::query(stats, b'v', None);
                let name = |sid: u16| self.vehicles.get(sid as usize).cloned().unwrap_or_default();
                (statsscreen::keyed_rows(&recs, statsscreen::VEHICLE_KEYS, name, u), Some(statsscreen::VEHICLE_KEYS))
            }
            c => (statsscreen::general_rows(&statsscreen::query(stats, statsscreen::CATEGORIES[c].0, None), u), None),
        };
        let lit = |t: &str| if t.is_empty() { String::new() } else { format!("={t}") };
        let items = rows.iter().map(|r| pause::Item { label: format!("{}{}{}{}{}", r.label, pause::TAB, lit(&r.cols[0]), pause::TAB, lit(&r.cols[1])).into(), action: pause::Action::StatsRow, value: false }).collect();
        let style = self.list.style;
        let columns = std::mem::take(&mut self.list.columns);
        self.list = pause::PauseMenu::new(style, items);
        self.list.columns = columns;
        // The headings (FUN_00361820 / FUN_00361BA8): `ST_<key>` of the two keys in columns 2 and 4.
        let items = match keys {
            Some([(a, _), (b, _)]) => vec![pause::Item { label: format!("{}ST_{a}{}ST_{b}", pause::TAB, pause::TAB).into(), action: pause::Action::Header, value: false }],
            None => Vec::new(),
        };
        let style = self.headings.style;
        let columns = std::mem::take(&mut self.headings.columns);
        self.headings = pause::PauseMenu::new(style, items);
        self.headings.columns = columns;
    }

    /// The events (FUN_00361F70): triangle in state 1 goes back to the race filter (races) or the categories, in
    /// state 2 to the categories, in state 0 back to the career menu (true); the rest are MenuSimple's: up / down,
    /// left / right on the filter's value lines, cross on a line's action.
    fn event(&mut self, pressed: u32, stats: &stats::Stats) -> bool {
        if pressed & 0x10 != 0 {
            match self.state {
                0 => return true,
                1 if self.category == statsscreen::RACES => self.state = 2,
                _ => self.state = 0,
            }
            self.rebuild(stats);
            return false;
        }
        let menu = if self.state == 1 { &mut self.list } else { &mut self.screen.menu };
        if pressed & 0x1000 != 0 {
            menu.up();
        }
        if pressed & 0x4000 != 0 {
            menu.down();
        }
        if self.state == 2 {
            let dir = if pressed & 0x8000 != 0 { -1 } else if pressed & 0x2000 != 0 { 1 } else { 0 };
            if dir != 0 && self.screen.menu.side(dir) {
                match self.screen.menu.action() {
                    Some(pause::Action::StatsCity) => self.filter.step_city(dir),
                    Some(pause::Action::StatsRaceType) => self.filter.step_race_type(dir),
                    _ => {}
                }
                let selected = self.screen.menu.selected;
                self.rebuild(stats);
                self.screen.menu.selected = selected;
            }
        }
        if pressed & 0x40 != 0 {
            match self.screen.menu.action() {
                // FUN_00361038: races open the filter, the others the list.
                Some(pause::Action::StatsCategory(c)) if self.state == 0 => {
                    self.category = c as usize;
                    self.state = if self.category == statsscreen::RACES { 2 } else { 1 };
                    self.rebuild(stats);
                }
                Some(pause::Action::StatsShowRaces) if self.state == 2 => {
                    self.state = 1;
                    self.rebuild(stats);
                }
                _ => {}
            }
        }
        false
    }
}

impl CareerMenu {
    /// The activation FUN_00348EA8: the city is the career's (+0x54; a new career's 0) or Tokyo (3), checked by
    /// FUN_00349920 (a city whose `C` rule fails becomes 0); the heading `CM_Career` / `CM_Tokyo`.
    fn open(args: &Args, game: &Game, tokyo: bool) -> Result<CareerMenu> {
        let tune = std::path::PathBuf::from(game.tune_dir.as_deref().context("no tune folder")?);
        let mut ctx = frontend::CareerMenuContext { tokyo, ..Default::default() };
        if let Some(g) = game.save.as_ref().map(|s| s.garage()) {
            ctx.garage_cars = g.slots.len();
            ctx.car_name = g.slots.get(g.current as usize).map(|s| s.name.clone()).unwrap_or_default();
        }
        if let Some((t, u, p)) = &game.career {
            ctx.career_started = t.task_retired(p, "CareerStart", "CareerStart");
            ctx.tokyo_started = t.task_retired(p, "Movie", "TokyoNavIntro");
            for c in 0..4 {
                ctx.city_rule[c] = career::city_rule(u, p, c);
            }
        }
        ctx.stats = statsscreen::categories(&game.stats).iter().any(|&c| c);
        ctx.city = if tokyo { 3 } else { 0 };
        let title = game.strings.get(if tokyo { "CM_Tokyo" } else { "CM_Career" }).to_string();
        let screen = Paused::front_end_screen(&tune, args.settings.lang(), "menucareer.ui", "bg_career", frontend::career_items(&ctx), frontend::CAREER_OPTION_SCREEN, Some(&title));
        Ok(CareerMenu { screen, ctx, stats: None })
    }

    fn rebuild(&mut self) {
        let items = frontend::career_items(&self.ctx);
        let selected = self.screen.menu.selected.min(items.len().saturating_sub(1));
        let style = self.screen.menu.style;
        self.screen.menu = pause::PauseMenu::new(style, items);
        self.screen.menu.selected = selected;
    }
}

/// The cities' `.loc` lists (game order: sd, atlanta, detroit, tokyo) with each race's (type, laps), and the
/// unlock state FUN_004D42A8 / FUN_004D43B0 give for the loaded profile.
struct ArcadeLists {
    lists: Vec<Vec<mc3_assets::race::LocRace>>,
    pairs: Vec<Vec<(i32, i32)>>,
    unlocked: Vec<bool>,
    available: Vec<Vec<bool>>,
}

impl frontend::ArcadeWorld for ArcadeLists {
    fn races(&self, city: usize) -> &[(i32, i32)] {
        &self.pairs[city]
    }
    fn city_unlocked(&self, city: usize) -> bool {
        self.unlocked[city]
    }
    fn available(&self, city: usize, race: usize) -> bool {
        self.available[city].get(race).copied().unwrap_or(false)
    }
}

impl Arcade {
    /// The set-up starts from the session's (FUN_0033D4B8 copies DAT_00619B14: here the command line's race, or
    /// the scene's city cruising), then MenuArcade's activation checks it (FUN_0033CB00).
    fn open(args: &Args, game: &Game) -> Result<Arcade> {
        let tune = std::path::PathBuf::from(game.tune_dir.as_deref().context("no tune folder")?);
        let race_dir = tune.join("race");
        let mut lists = Vec::new();
        for city in &career::CITIES[..4] {
            let read = |ext: &str| mc3_assets::overlay::read(race_dir.join(format!("{city}.{ext}"))).map(|b| String::from_utf8_lossy(&b).into_owned());
            lists.push(match (read("loc"), read("locinf")) {
                (Ok(loc), Ok(inf)) => mc3_assets::race::parse_loc(&loc, &inf).map(|(_, l)| l).unwrap_or_default(),
                _ => Vec::new(),
            });
        }
        let pairs: Vec<Vec<(i32, i32)>> = lists
            .iter()
            .map(|l| l.iter().map(|r| (race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).map_or(-1, |t| t as i32), r.laps)).collect())
            .collect();
        let roadtrip = game.cheats.unlock;
        let unlocked = (0..4).map(|c| game.career.as_ref().is_none_or(|(_, u, p)| career::city_unlocked(u, p, c, roadtrip))).collect();
        let available = (0..4)
            .map(|c| (0..lists[c].len()).map(|r| game.career.as_ref().is_none_or(|(t, u, p)| career::race_available(u, p, t, c, r, roadtrip))).collect())
            .collect();
        let world = ArcadeLists { lists, pairs, unlocked, available };
        let stem = std::path::Path::new(&args.scene).file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        let scene_city = career::CITIES[..4].iter().position(|c| stem.starts_with(&format!("{c}_"))).unwrap_or(0);
        let from_race = args.race.as_deref().and_then(|name| {
            let (_, path) = load_race(&tune, name).ok()?;
            let (city, _, current) = race_loc(&path).ok()?;
            let c = career::CITIES[..4].iter().position(|x| x.eq_ignore_ascii_case(&city))?;
            let r = current?;
            Some((c, r))
        });
        let (city, race) = from_race.unwrap_or((scene_city, 0));
        let (race_type, laps) = world.pairs[city].get(race).copied().unwrap_or((0, 1));
        let mut setup = frontend::ArcadeSetup { city, race_type, race, one_lap: laps == 1, players: 1 };
        setup.validate(&world);
        let title = game.strings.get("CM_Arcade").to_string();
        let mut screen = Paused::front_end_screen(&tune, args.settings.lang(), "menuarcade.ui", "bg_arcade", Vec::new(), 1, Some(&title));
        // MenuArcade's constructor: the help box `MenuArcade_Help` at 125, 300, 360 wide.
        let ui = mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(&tune, false, args.settings.lang(), "menuarcade.ui")).unwrap_or_default();
        screen.help = Some((frontend::HelpBox::from_ui(&ui, "MenuArcade", (125.0, 300.0, 360.0)), None));
        let (vehicles, order, car_unlocked) = match &game.career {
            Some((t, u, p)) => (
                t.vehicles.clone(),
                career::showroom_order(&t.vehicle_recs.iter().map(|r| r.ui_order).collect::<Vec<_>>()),
                (0..t.vehicles.len()).map(|v| career::vehicle_unlocked(u, p, v as i32)).collect(),
            ),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
        // The profile's garage (S-01): player 1 starts on its current slot (DAT_006F2CF0 0, F2 the slot). Without
        // one the command line's car stands for the player's as its showroom car, else the first unlocked one.
        let g = game.save.as_ref().map(|s| s.garage()).unwrap_or_default();
        let current = args.car.as_deref().map(sound::vp_name).and_then(|vp| vehicles.iter().position(|v| v.eq_ignore_ascii_case(&vp)));
        let first = order.iter().copied().find(|&v| car_unlocked.get(v).copied().unwrap_or(false));
        let cars = if g.slots.is_empty() {
            current.or(first).map(frontend::CarChoice::Showroom).into_iter().collect()
        } else {
            vec![frontend::CarChoice::Garage(g.current as usize)]
        };
        let garage: Vec<String> = g.slots.iter().map(|s| s.car.clone()).collect();
        let garage_names: Vec<String> = g.slots.iter().map(|s| s.name.clone()).collect();
        let garage_configs: Vec<Option<String>> = g.slots.iter().map(|s| s.config.clone()).collect();
        let mut a = Arcade {
            screen,
            setup,
            world,
            custom: None,
            race_type: None,
            battle: frontend::BattleOptions::defaults(0),
            flag_transfer_off: false,
            cars,
            garage,
            garage_names,
            garage_configs,
            vehicles,
            order,
            car_unlocked,
        };
        a.rebuild();
        Ok(a)
    }

    /// FUN_0033ECC0 (vt+0xE4) after every change: the items again, the selection kept.
    fn rebuild(&mut self) {
        let s = &self.setup;
        let (name, laps) = self.world.lists[s.city].get(s.race).map_or((String::new(), 1), |r| (r.name.clone(), r.laps));
        let items = match (&self.custom, &mut self.race_type) {
            (Some(_), Some(_)) if frontend::takes_battle_items(s.race_type) => self.battle.items(s.race_type),
            (Some(o), Some(t)) => t.items(s.race_type, laps, o.opponents),
            (Some(o), None) => o.items(s.race_type, s.city, None),
            _ => {
                let cars: Vec<String> = self.cars.iter().enumerate().map(|(i, &c)| frontend::car_label(i, c, &self.garage_names, &self.vehicles)).collect();
                s.items(career::CITIES[s.city], &name, laps, &cars)
            }
        };
        let mut items = items;
        // FUN_0033ECC0's city item is a value item only when more than one city (with races) is unlocked
        // (FUN_00380AC0(this, 0), FUN_004D42A8).
        if let Some(i) = items.first_mut().filter(|i| i.action == pause::Action::ArcadeCity) {
            i.value = self.world.unlocked.iter().enumerate().filter(|&(c, &u)| u && !self.world.pairs[c].is_empty()).count() > 1;
        }
        let selected = self.screen.menu.selected.min(items.len().saturating_sub(1));
        let style = self.screen.menu.style;
        self.screen.menu = pause::PauseMenu::new(style, items);
        self.screen.menu.selected = selected;
    }

    fn change(&mut self, dir: i32, _strings: &strings::Strings) {
        // Left / right reach only value items (list kind 2); a plain item has no step.
        if !self.screen.menu.items.get(self.screen.menu.selected).is_some_and(|i| i.value) {
            return;
        }
        let Some(action) = self.screen.menu.action() else { return };
        match action {
            pause::Action::ArcadeCity => self.setup.step_city(&self.world, dir),
            pause::Action::ArcadeType => self.setup.step_type(&self.world, dir),
            pause::Action::ArcadeRace => self.setup.step_race(&self.world, dir),
            // FUN_0033DF48 offline: 1 .. min(2, the connected pads); one local player here (M-01).
            pause::Action::ArcadePlayers => self.setup.players = 1,
            pause::Action::ArcadeCar(i) => {
                let unlocked = |v: usize| self.car_unlocked.get(v).copied().unwrap_or(false);
                let lists = frontend::CarLists { garage: &self.garage, order: &self.order, unlocked: &unlocked };
                if let Some(c) = self.cars.get(i).and_then(|&c| lists.step(c, dir)) {
                    self.cars[i] = c;
                }
            }
            a => {
                if let (Some(_), true) = (&self.race_type, frontend::takes_battle_items(self.setup.race_type)) {
                    let opponents = self.custom.map_or(0, |o| o.opponents);
                    let t = self.battle.change(a, dir, self.setup.race_type, self.setup.players, opponents);
                    if t != self.setup.race_type {
                        self.flag_transfer_off = t == 15;
                        self.setup.race_type = t;
                    }
                } else if let Some(t) = &mut self.race_type {
                    t.change(a, dir, self.setup.race_type);
                } else if let Some(o) = &mut self.custom {
                    o.change(a, dir);
                }
            }
        }
        self.rebuild();
    }

    /// Select on MenuArcade (FUN_0033CF40, offline): the help box with the race type's text, or (shown) closed again
    /// (FUN_0033D0C8). The movie's `showbar` follows.
    fn toggle_help(&mut self) {
        let lmo = self.race_type.is_some_and(|t| t.last_man_out);
        let id = frontend::arcade_help(self.setup.race_type, lmo);
        if let Some((_, shown)) = &mut self.screen.help {
            *shown = match shown {
                Some(_) => None,
                None => id.map(str::to_string),
            };
            let bar = shown.is_none() as i32;
            if let Some(p) = &mut self.screen.player {
                p.set_global("showbar", flash::Value::Int(bar));
            }
        }
    }

    fn help_shown(&self) -> bool {
        self.screen.help.as_ref().is_some_and(|(_, s)| s.is_some())
    }

    /// MenuArcade's cross (FUN_0033E298): the race options reset (time / weather −1, traffic / pedestrians 4) with
    /// the opponents at their maximum (FUN_0034B3A8), and MenuCustom follows.
    fn open_custom(&mut self) {
        let opponents = self.world.lists[self.setup.city].get(self.setup.race).map_or(0, |r| r.opponents);
        let mut custom = frontend::CustomOptions::new(frontend::max_opponents(self.setup.race_type, opponents, self.setup.players));
        // FUN_0033EB28's power-ups (set-up +0x1C): on for tag (13) and paint (20), off for frenzy (18) and autocross /
        // track (21 / 22); other types keep the set-up's value, the `.rinf` reader's (on for 10, 11, 15; GU-99).
        custom.powerups = matches!(self.setup.race_type, 10 | 11 | 13 | 15 | 20);
        self.custom = Some(custom);
        self.battle = frontend::BattleOptions::defaults(self.setup.race_type);
        self.screen.menu.selected = 0;
        self.rebuild();
    }

    /// MenuCustom's cross (FUN_0034B118's next screen 0x1B): MenuCustomRaceType, its activation (FUN_0034C2D0)
    /// clearing Last Man Out and the lap choice.
    /// Type 10 becomes 15 with flag transfer off; two or more racers with no opponents get teams none (frenzy) or
    /// balanced.
    fn open_race_type(&mut self) {
        self.race_type = Some(frontend::RaceTypeOptions::default());
        if self.flag_transfer_off && self.setup.race_type == 10 {
            self.setup.race_type = 15;
        }
        if self.setup.players >= 2 && self.custom.is_some_and(|o| o.opponents == 0) {
            self.battle.teams = if self.setup.race_type == 18 { 0 } else { 2 };
        }
        self.screen.menu.selected = 0;
        self.rebuild();
    }

    /// Player 1's car model for the race (FUN_0033E298 copies the chosen record into the set-up): the showroom car's
    /// or garage slot's `<vp>.glb` beside the scene (its configuration: `car_config`).
    fn car_path(&self, scene: &str) -> Option<String> {
        let vp = match *self.cars.first()? {
            frontend::CarChoice::Showroom(v) => self.vehicles.get(v)?,
            frontend::CarChoice::Garage(i) => self.garage.get(i)?,
        };
        let dir = std::path::Path::new(scene).parent()?;
        Some(data::resolve_glb(Some(dir), vp)).filter(|p| std::path::Path::new(p).is_file())
    }

    /// Player 1's configuration record (FUN_0033E298 copies the chosen record): a garage slot's own `.carcfg`, else
    /// (a showroom car, or a slot without one) the car's stock one (None).
    fn car_config(&self) -> Option<String> {
        match *self.cars.first()? {
            frontend::CarChoice::Showroom(_) => None,
            frontend::CarChoice::Garage(i) => self.garage_configs.get(i)?.clone(),
        }
    }

    /// The lap override FUN_0034C870 puts in DAT_00619D84 (0 keeps the race's).
    fn laps(&self) -> i32 {
        self.race_type.map_or(0, |t| t.laps())
    }

    /// The set-up's opponent count +0x40 with the race record's `OpponentCount` (FUN_0033E850 → FUN_004CD108 /
    /// FUN_004CD2B0); none for roam (0) and tag (13), which skip it.
    fn opponent_option(&self) -> Option<(i32, i32)> {
        let o = self.custom?;
        let r = self.world.lists[self.setup.city].get(self.setup.race)?;
        (!matches!(self.setup.race_type, 0 | 13)).then_some((o.opponents, r.opponents))
    }

    /// The race set-up block for the arcade race (FUN_0033E850 → FUN_004CD108, `Mediator::arcade_setup`): the
    /// opponents the career mediator picks at the player car's career order (FUN_004C3330 on its `vehicle.lst`
    /// AiCORange, stock upgrade), all of MenuCustom's opponent car when one is chosen. The knowledge base is the
    /// loaded profile's; its `Seed` (and the selector's) start from the clock, as the career reset seeds it.
    fn race_setup(&self, game: &Game, tune: &std::path::Path, weather: u32) -> Option<ArcadeRaceSetup> {
        let o = self.custom?;
        if matches!(self.setup.race_type, 0 | 13) {
            return None;
        }
        let (t, u, p) = game.career.as_ref()?;
        let progress = tune.join("progress");
        let load = |n: &str| Tune::load(progress.join(n)).ok();
        let mut m = mediator::Mediator::new(load("tune.racesetup").as_ref(), load("vehilcesetup.progress").as_ref());
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as i32).unwrap_or(1);
        let mut kb = kb::Kb::new(t, 0, 34, seed);
        kb.p = p.clone();
        let mut sel_seed = kb.seed;
        let vp = match *self.cars.first()? {
            frontend::CarChoice::Showroom(v) => self.vehicles.get(v)?.clone(),
            frontend::CarChoice::Garage(i) => self.garage.get(i)?.clone(),
        };
        let ranges = mc3_assets::overlay::read_to_string(tune.join("vehicle").join("vehicle.lst")).map(|t| difficulty::vehicle_co_ranges(&t)).unwrap_or_default();
        let car_order = ranges.get(&vp.to_ascii_lowercase()).map_or(p.career_order as i32, |&(s, e)| difficulty::arcade_key(s, e, -1));
        let mut e = mediator::Env { t, u, kb: &mut kb, sel_seed: &mut sel_seed, players: self.setup.players, skill: 1.0 };
        let (_, s) = m.arcade_setup(&mut e, self.setup.city as i32, self.setup.race as i32, o.opponents, o.opponent_car, car_order, false, weather);
        let slots: Vec<_> = s.slots.iter().map(|s| s.as_ref().and_then(|s| Some((t.vehicles.get(s.car as usize)?.clone(), s.config.clone(), (s.upgrade.max(0) as f32) / 100.0)))).collect();
        log::info!("arcade opponents: {:?} (mask {:#x}, order {car_order})", slots, s.mask);
        Some(ArcadeRaceSetup { mask: s.mask, slots })
    }

    /// The set-up's traffic option +0x0C at the start (FUN_0034C870 → FUN_0033E630): MenuCustom's choice
    /// (FUN_0034BAC0), or with the menu's 4 the level FUN_004B98A0 of the race record's `AmbientDensity` (+0x04).
    fn traffic_option(&self) -> Option<i32> {
        match self.custom.map_or(4, |o| o.traffic) {
            4 => self.world.lists[self.setup.city].get(self.setup.race).and_then(|r| r.ambient).map(traffic::level_of),
            t => Some(t),
        }
    }

    /// The race file and the scene of its `Time` / `Weather` for the set-up's race, MenuCustom's time and weather
    /// replacing the race's when set (FUN_0034BAC0: set-up +4 / +8 unless −1).
    fn race(&self, scene: &str) -> Option<(Option<String>, String)> {
        let r = self.world.lists[self.setup.city].get(self.setup.race)?;
        let city = career::CITIES[self.setup.city];
        let file = r.name.rsplit(['\\', '/']).next().unwrap_or(&r.name).to_string();
        let pick = |v: i32, names: &[&'static str]| (0..3).contains(&v).then(|| names[v as usize].to_string());
        let time = self.custom.and_then(|o| pick(o.time, &career::TIMES)).or_else(|| r.time.clone());
        let weather = self.custom.and_then(|o| pick(o.weather, &career::WEATHERS)).or_else(|| r.weather.clone());
        let scene = match (time, weather) {
            (Some(t), Some(w)) => variant_scene(scene, city, &t, &w),
            // Without them the race's own world (`.rinf`, W-03) is taken when it loads.
            _ => scene.to_string(),
        };
        Some((Some(file), scene))
    }
}

/// The audio folder `game_audio` reads (`--audio`, else `audio` beside the scene).
fn audio_root(args: &Args) -> std::path::PathBuf {
    let scene_dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| scene_dir.join("audio"))
}

impl Loading {
    /// `legal`: the legal screen instead of the city's (`legal_<lang>`, U-02). `restart`: a pause-menu Restart /
    /// Next Race (FUN_001A6050, type 0: the city's generic movie); a `--garage` load is the garage's (type 1,
    /// FUN_001A6470: `loadscreen_garage_<letter>`, mode 0, `NameOfGarage`); otherwise a race (type 2, FUN_001A6798)
    /// plays one of the city's arcade movies, `loadscreen_arcade_<letter><rand() % 5 + 1>`, falling back to the
    /// generic one when the pack is missing (FUN_0042A2B8 on `$/flash`). With no `--race` the boot load is a city load
    /// (type 3, generic). `clip`: the audio the load-screen clip plays on and the `rand()` it is picked with, before
    /// the movie (FUN_001AAE98 makes the clip, then the movie); types 0..2 only. `kept`: the running game's city
    /// (`Game::take_city`).
    fn start(args: &Args, legal: bool, restart: bool, clip: Option<(&sound::GameAudio, &mut sound::GameRand)>, kept: Option<Scene>) -> Loading {
        use loadscreen::LoadType;
        let ty = if legal {
            LoadType::Legal
        } else if restart {
            LoadType::Restart
        } else if args.garage {
            LoadType::Garage
        } else if args.race.is_some() {
            LoadType::Race
        } else {
            LoadType::City
        };
        let clip = clip.filter(|_| ty.has_clip()).and_then(|(audio, rand)| audio.play_loadscreen(&audio_root(args), rand));
        let stem = std::path::Path::new(&args.scene).file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        let city = stem.split('_').next().unwrap_or_default().to_string();
        let letter = match city.as_str() {
            "sd" => Some("s"),
            "atlanta" => Some("a"),
            "detroit" => Some("d"),
            "tokyo" => Some("t"),
            _ => None,
        };
        let tune = std::path::PathBuf::from(args.tune.as_deref().unwrap_or("../out/assets/tune"));
        let flash_dir = tune.parent().unwrap_or(&tune).join("flash");
        let race = (!legal && !restart).then(|| args.race.as_deref()).flatten().and_then(|name| {
            let (r, path) = load_race(&tune, name).map_err(|e| log::warn!("loading screen: {e:#}")).ok()?;
            let race_type = race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).unwrap_or(0);
            let (_, list, current) = race_loc(&path).map_err(|e| log::warn!("loading screen: {e:#}")).ok()?;
            Some((race_type, current.map(|i| (list[i].name.clone(), list[i].laps))))
        });
        let mut mode = loadscreen::GENERIC;
        let mut game = 0;
        let pack_name = if legal {
            Some(format!("legal_{}", args.settings.lang()))
        } else {
            letter.map(|l| {
                let generic = format!("loading_generic_{l}");
                // FUN_001AB138 case 1: the mode is the garage's even when the pack falls back.
                if ty == LoadType::Garage {
                    mode = loadscreen::GARAGE;
                    let name = format!("loadscreen_garage_{l}");
                    return if flash_dir.join(format!("{name}.pck")).is_file() { name } else { generic };
                }
                if race.is_none() {
                    return generic;
                }
                // In career the pack follows the current race record, the mode is career (challenge in Tokyo) and
                // a missing pack falls back to the generic one with the mode kept.
                if let Some((c, _)) = &args.career_load {
                    let (name, g) = loadscreen::career_pack(c, l, &mut sound::GameRand::shared());
                    mode = if l == "t" { loadscreen::CHALLENGE } else { loadscreen::CAREER };
                    game = g;
                    return if !name.is_empty() && flash_dir.join(format!("{name}.pck")).is_file() { name } else { generic };
                }
                let name = loadscreen::arcade_pack(l, &mut sound::GameRand::shared());
                if flash_dir.join(format!("{name}.pck")).is_file() {
                    mode = loadscreen::ARCADE;
                    name
                } else {
                    generic
                }
            })
        };
        let strings = (!legal).then(|| strings::Strings::load_tables(&std::path::Path::new(&args.scene).parent().unwrap_or(std::path::Path::new("")).join("strings"), args.settings.lang(), &["mcloadstrings"]));
        let info = race.as_ref().map(|(t, listed)| loadscreen::RaceInfo { race_type: *t, listed: listed.as_ref().map(|(n, l)| (n.as_str(), *l)) });
        let player = pack_name.and_then(|name| {
            let path = flash_dir.join(format!("{name}.pck"));
            let pack = mc3_assets::overlay::read(&path).map_err(|e| log::warn!("loading screen {}: {e}", path.display())).ok()?;
            let mut p = mc3_assets::flash::FlashPack::parse(pack).and_then(flash::Player::new).map_err(|e| log::warn!("loading screen: {e:#}")).ok()?;
            log::info!("loading screen {name}");
            p.set_global("showMenus", flash::Value::Int(1));
            if let Some(strings) = &strings {
                let garage = if ty == LoadType::Garage { career::CITIES.iter().position(|c| *c == city).map_or("", loadscreen::garage_name) } else { "" };
                for (k, v) in loadscreen::globals(strings, mode, game, &city, if matches!(mode, loadscreen::ARCADE | loadscreen::CAREER | loadscreen::CHALLENGE) { info.as_ref() } else { None }, args.career_load.as_ref().filter(|_| matches!(mode, loadscreen::CAREER | loadscreen::CHALLENGE)).map(|(_, t)| t), garage, loadscreen::career_start_money(&tune)) {
                    p.set_global(k, match v {
                        loadscreen::Global::Str(s) => flash::Value::Str(s.into()),
                        loadscreen::Global::Int(i) => flash::Value::Int(i),
                    });
                }
            }
            p.set_global("system", flash::Value::Str("ps2".into()));
            p.set_global("lang", flash::Value::Str(args.settings.lang().into()));
            Some(p)
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let a = args.clone();
        // The load's by-value `Game` hops need more than a spawned thread's default 2 MiB as fields grow (build.rs).
        std::thread::Builder::new()
            .name("game load".into())
            .stack_size(GAME_STACK)
            .spawn(move || {
                let _ = tx.send(Game::load_keeping(&a, kept));
            })
            .expect("spawn the game load thread");
        Loading { player, textures: std::collections::HashMap::new(), rx, loaded: None, last: Instant::now(), restart: false, legal, ty, clip, fade: Default::default(), pass_acc: 0.0 }
    }
}

impl App {
    /// A W-01 variant hotkey: the scene loads on a worker thread while the game runs on (port-only; the game has no
    /// runtime time / weather switch, W-03), then `poll_switch` applies it.
    fn start_switch(&mut self, (c, t, w): (String, String, String)) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (dir, tune) = (self.game.scene_dir.clone(), self.game.tune_dir.clone());
        let (c2, t2, w2) = (c.clone(), t.clone(), w.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Game::variant_scene(&dir, tune.as_deref(), &c2, &t2, &w2));
        });
        log::info!("switch to {c} {t} {w}: loading");
        self.pending_switch = Some((rx, (c, t, w), Instant::now()));
    }

    /// Applies a finished `start_switch` load.
    fn poll_switch(&mut self) {
        let Some((rx, _, _)) = &self.pending_switch else { return };
        let r = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err(anyhow::anyhow!("the loader stopped")),
        };
        let Some((_, (c, t, w), started)) = self.pending_switch.take() else { return };
        let Some(g) = &mut self.gfx else { return };
        let applied = match r {
            Ok(Some(scene)) => self.game.switch_to(&mut g.renderer, &g.device, &g.queue, &c, &t, &w, scene, started),
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        if let Err(e) = applied {
            log::error!("switch failed: {e:#}");
        }
        self.last = Instant::now();
    }

    /// A load behind the loading screen from the running game (FUN_001AA9E8 from app states 2, 3, 5 and 6; `restart`
    /// is state 6's type 0): the clip on the game's audio, drawn from the shared `rand()` before the movie's pick, and
    /// the city kept when the load is in the same world (`Game::take_city`). The old game stays still until the swap.
    fn begin_loading(&mut self, args: Args, restart: bool) {
        // A variant still loading belongs to the game being replaced.
        self.pending_switch = None;
        let kept = self.game.take_city(&args);
        let mut rand = sound::GameRand::shared();
        let mut l = Loading::start(&args, false, restart, self.sound.as_ref().map(|s| (s, &mut rand)), kept);
        l.restart = true;
        self.loading = Some(l);
    }

    /// MenuPause's activation (FUN_00357858): the list from the race's state, the layout tunes, `pause.swf` with
    /// `highlightOff` 0.
    fn open_pause(&mut self) {
        let Some(paused) = Paused::new(&self.game, self.args.settings.lang()) else { return };
        self.open_pause_screen(paused);
        let race_over = self.game.race_lost || self.game.race.as_ref().is_some_and(|(progress, _)| progress.racer.finished.is_some());
        // FUN_00358BF0: the `Race Over` list (pause state 2, +0xE9) raises audio event 9 (the speech manager's pause
        // flag, FUN_001BABE0).
        if race_over && !self.game.replaying {
            self.game.speech_events.push((sound::speech_event::RACE_OVER_PAUSE, 0));
        }
        // FUN_003460A0: with MenuPause +0x120 set and the race not over the pause opens on the tuner (0x3A). The port
        // puts it over the pause list, so its back leads there (the PS2's screen stack under it is not traced).
        if self.game.tuning && !race_over {
            self.open_ig_tune();
        }
    }

    /// A screen over the race (the pause list's font loaded once).
    fn open_pause_screen(&mut self, paused: Paused) {
        self.pause_closing = None;
        self.race_ctrl = None;
        if self.pause_font.is_none() {
            if let Some(g) = &mut self.gfx {
                let fonts = self.game.scene_dir.join("strings").join("fonts");
                self.pause_font = font::Font::load(&mut g.ui, &g.device, &g.queue, &fonts, "smallspace").map_err(|e| log::warn!("pause font: {e:#}")).ok();
            }
        }
        log::info!("paused: {:?}", paused.menu.items.iter().map(|i| i.label.to_string()).collect::<Vec<_>>());
        self.pause = Some(paused);
        self.last = Instant::now();
    }

    /// Unpausing: MenuSimple's deactivation hides the list at once (FUN_00380250 → list vt+0xA8(1), state 6) and
    /// the race resumes; RacePauseMenu's update (FUN_0033A7E8) then sets the movie's `showMenus` 0 and keeps the
    /// screen, and so `pause.swf`, up until its guard (DAT_00617ACC, the clock + 0.3 s while a menu was up) runs out.
    fn close_pause(&mut self) {
        if let Some(mut p) = self.pause.take() {
            if let Some(player) = &mut p.player {
                player.set_global("showMenus", flash::Value::Int(0));
                self.pause_closing = Some((p, 0.3));
            }
        }
        self.last = Instant::now();
        log::info!("unpaused");
    }

    /// The pause toggle (PAUSE / start; FUN_0033B2A8).
    fn toggle_pause(&mut self) {
        // PAUSE (event −0x3FFFF447) goes to the screen up: MenuResults' events (vt+0x1C FUN_0035CFC8) drop it.
        if self.results_up() {
            return;
        }
        // The garage's own screens are not ported (C-01): start leaves it (FUN_00332220).
        if self.game.garage && self.pause.is_none() {
            self.garage_save_point();
            return;
        }
        if self.pause.is_some() {
            // MenuPause's events (FUN_00357960) drop PAUSE while the pause object's race-over byte +0xE9 is set.
            if self.game.race_lost {
                return;
            }
            self.close_pause();
        } else if self.game.chase.is_some() {
            self.open_pause();
        }
    }

    /// FUN_00337180's camera part each frame in the garage: the control FUN_00336690 over player 0's pad, then the
    /// move's step FUN_00332B58 when one is on, the view taken by the free camera (the stick and L1 / R1 are the
    /// garage's; Start leaves it, `toggle_pause`).
    fn garage_camera(&mut self) {
        let pad = self.input.pad_state().unwrap_or_default();
        let gp = garage::GaragePad { rx: pad.sticks[2], ry: pad.sticks[3], l1: if pad.buttons & 4 != 0 { 255 } else { 0 }, r1: if pad.buttons & 8 != 0 { 255 } else { 0 }, buttons: pad.buttons };
        let car = match (&self.game.world, &self.game.car) {
            (Some(w), Some(c)) => garage::GarageCar { y: w.physics.bodies[c.chassis].translation().y, bike: c.wheel_count() == 2, hydraulics_on: c.hydraulics.as_ref().is_some_and(|h| h.on) },
            _ => garage::GarageCar::default(),
        };
        let (dt, clock) = (self.game.step, self.game.clock);
        let Some(g) = &mut self.game.garage_cam else { return };
        g.cam.control(&g.shared, &g.views, g.city, gp, car, dt, clock);
        if g.cam.moving() {
            g.cam.update(clock);
        }
        self.game.fly = FlyCamera::looking(g.cam.eye(), g.cam.target, g.cam.fov);
    }

    /// The garage's save point FUN_00332578 (MenuGarage's exits): with garage cars (DAT_006E08FC) the slot +0x731
    /// takes the front end's current config (FUN_004ADD90; the port keeps the config in the slot, so it is unchanged)
    /// and the options are marked changed (DAT_006F2CBC); then, with saving on (the save manager's name +0x293E0),
    /// the save request FUN_001B0068 (`SaveCareerData`, written with the career's stream in a career session; the
    /// exit waits on the save message, +0x734, which the port does not show), else the exit at once
    /// (FUN_00332220). No changes test here, unlike the race's.
    fn garage_save_point(&mut self) {
        if self.game.save.as_ref().is_some_and(|s| !s.garage().slots.is_empty()) {
            self.game.save_changed = true;
        }
        if self.game.autosave_on() {
            if self.game.save.is_none() {
                log::info!("garage: {}", self.game.strings.get("IO_JustActivatedSaving_Error"));
            } else if self.career_session && self.career.is_some() {
                self.career_save("garage");
            } else {
                self.game.store_save("garage");
            }
        }
        self.garage_exit();
    }

    /// Leaving the garage, FUN_00332220 (from MenuGarage's exits, after the save point FUN_00332578):
    /// the slot +0x731 becomes the garage's current one (DAT_006E08FD). In career: with no car or a cop car in the
    /// slot (FUN_002C31A0 → FUN_004B2178), DAT_00617984 = 2, career event 5 (the city menu), the career city
    /// (knowledge base +0x50) made current (FUN_004C0940), the update and the leave, so the front end comes back
    /// at MenuCareer; with a car, the session race reset (set-up +0x13 / +0x14 = 1, +0x15 / +0x49 / +0x4A = 0) and
    /// the update and the leave: the career goes on to its next state. Outside career it requests app state 6 (back
    /// to the race) or 0x16 (the front end); the port comes back to the front end.
    fn garage_exit(&mut self) {
        let career = self.career_session && self.career.is_some();
        log::info!("garage: exit{}", if career { " (career)" } else { "" });
        if !career {
            self.front_end();
            return;
        }
        let car = self.game.save.as_ref().and_then(|s| {
            let g = s.garage();
            g.slots.get(g.current as usize).map(|s| s.car.clone())
        });
        self.career_call(|c| {
            let cop = car.as_deref().and_then(|n| c.t.vehicle_recs.get(c.t.vehicle(n) as usize)).is_some_and(|r| r.cop());
            if car.is_none() || cop {
                c.event(5, None);
                let city = c.kb.city;
                c.root.set_city(city);
            }
            c.update();
            c.leave();
        });
        self.career_next();
    }

    /// Pad bits on the pause screen (the pad's edges, or a mapped key's): start toggles the pause; up / down / cross
    /// work the list, or MenuConfirm's message box over it (FUN_00365AC0: cross sends the selected answer, triangle
    /// the first no / cancel, FUN_003663C0).
    fn pause_press(&mut self, pressed: u32) {
        // MenuRewards' events (vt+0x1C FUN_0035E910) drop triangle, up, down and select; cross runs the results
        // list's selected action record (not ported, GU-104) and the rest go to MenuSimple's. The movie takes the pad through the
        // key table.
        if self.pause.as_ref().is_some_and(|p| p.rewards.is_some()) {
            return;
        }
        if self.race_ctrl.is_some() {
            // Key events between frames: no time passes.
            self.race_ctrl_press(pressed, 0.0);
            return;
        }
        if pressed & 0x800 != 0 {
            self.toggle_pause();
            return;
        }
        let Some(p) = &mut self.pause else { return };
        if let Some(c) = &mut p.confirm {
            if pressed & 0x1000 != 0 {
                c.menu.up();
            }
            if pressed & 0x4000 != 0 {
                c.menu.down();
            }
            let answer = if pressed & 0x40 != 0 {
                match c.menu.action() {
                    Some(pause::Action::Answer(v)) => Some(v),
                    _ => None,
                }
            } else if pressed & 0x10 != 0 {
                frontend::confirm_cancel(&c.menu.items)
            } else {
                None
            };
            if let Some(v) = answer {
                self.pause_confirm_answer(v);
            }
            return;
        }
        if pressed & 0x1000 != 0 {
            p.menu.up();
        }
        if pressed & 0x4000 != 0 {
            p.menu.down();
        }
        // An options screen over the list: left / right step a value line (MenuSimple's callbacks with −1 / 1).
        let dir = if pressed & 0x8000 != 0 { -1 } else if pressed & 0x2000 != 0 { 1 } else { 0 };
        let stepped = p.menu.side(dir).then(|| p.menu.action()).flatten();
        if pressed & 0x10 != 0
            && let Some((menu, heading)) = p.back.pop()
        {
            // Back from a screen with values keeps them (the settings file); the tuner's deactivation (FUN_00352CA8)
            // hides its sliders (`sliderOns` 0).
            let left = std::mem::replace(&mut p.menu, menu);
            if p.tuner.take().is_some() {
                if let Some(player) = &mut p.player {
                    for i in 0..3 {
                        player.set_global_elem("sliderOns", i, flash::Value::Int(0));
                    }
                    player.set_global("sliderOn", flash::Value::Int(0));
                }
            } else if left.items.iter().any(|i| i.value) {
                self.args.settings.save();
            }
            p.heading = heading;
            return;
        }
        if let Some(pause::Action::IgTune(line)) = stepped {
            let cfg = self.pause.as_mut().and_then(|p| p.tuner.as_mut()).map(|t| t.step(line as usize, dir));
            if let Some(cfg) = cfg {
                self.ig_tune_apply(cfg);
            }
            return;
        }
        if let Some(act) = stepped {
            self.option_step(act, dir);
            let items = self.option_items(act, true);
            if let Some(p) = &mut self.pause {
                p.menu.items = items;
            }
            return;
        }
        if pressed & 0x40 != 0 {
            self.pause_select();
        }
    }

    /// The tuning line's screen 0x3A (FUN_00339228): MenuIGTune over the pause on the ingame `pausemenulist.ui` and
    /// `menuigtune.ui`, heading `TuningOptions`, its state from the car's config (FUN_00352B90), the race flag
    /// +0x0D cleared (no replay until a restart).
    fn open_ig_tune(&mut self) {
        let Some(tune) = self.game.tune_dir.clone() else { return };
        let lang = self.args.settings.lang();
        let heading = self.game.strings.get("TuningOptions").to_string();
        self.game.replay_ready = false;
        let t = frontend::IgTune::from_cfg(self.game.grip);
        log::info!("tuner: {t:?}");
        // FUN_00352B90: MenuPause +0x120 = 1, and PauseMenuList's column 2 (the text) `AlignmentH` (+0x58 +0x34) = 1,
        // centred, until the test, exit or deactivation (FUN_00352D58 / FUN_00353218 / FUN_00352CA8) put back 0.
        self.game.tuning = true;
        if let Some(p) = &mut self.pause {
            p.push_race_screen(std::path::Path::new(&tune), lang, "menuigtune.ui", frontend::ig_tune_items(), heading);
            p.menu.style.align = 1;
            p.tuner = Some(t);
        }
    }

    /// A tuner change: the config to the car's copy (FUN_004AE0A8) and its re-tune (the config bit 0x80 →
    /// FUN_002C35F8 → FUN_002E2300; carsim::CarSim::set_grip), the race flag +0x0D cleared.
    fn ig_tune_apply(&mut self, cfg: [i8; 3]) {
        self.game.grip = cfg;
        self.game.replay_ready = false;
        if let Some(sim) = self.game.car.as_mut().and_then(|c| c.sim.as_mut()) {
            sim.set_grip(cfg);
        }
        log::info!("tuner: config {cfg:?}");
    }

    /// MenuGeneral's `CM_Controller_Config` over the pause (FUN_00339D58(0x0C)): MenuCtrlConfig on the ingame
    /// `controllerconfiglist.ui` / `menuctrlconfig.ui`, heading `Configure`, over the profile's map.
    fn open_race_ctrl_config(&mut self) {
        let Some(tune) = self.game.tune_dir.clone().map(std::path::PathBuf::from) else { return };
        let lang = self.args.settings.lang();
        let heading = self.game.strings.get("Configure").to_string();
        let Some(p) = &mut self.pause else { return };
        p.push_menu(Paused::ctrl_config_menu(&tune, true, lang), heading);
        self.race_ctrl = Some(CtrlConfig::new(&tune, &self.args.settings, p));
    }

    /// The pad's bits while MenuCtrlConfig is over the pause (ctrl_config_step); triangle's leave keeps the map
    /// (save_ctrl_config's) and returns to the Options list.
    fn race_ctrl_press(&mut self, pressed: u32, dt: f32) {
        let sticks = self.input.pad_state().map_or([128; 4], |p| p.sticks);
        let tune = self.game.tune_dir.clone().map(std::path::PathBuf::from);
        let lang = self.args.settings.lang();
        let (Some(c), Some(p)) = (&mut self.race_ctrl, &mut self.pause) else { return };
        let Some(b) = ctrl_config_step(c, p, pressed, dt, sticks, tune.as_deref(), lang) else { return };
        self.args.settings.pad_bindings = Some(b.iter().map(|&(d, k)| [d, k]).collect());
        self.args.settings.save();
        self.input.set_pad_map(controlmap::PadMap::from_bindings(&b));
        self.race_ctrl = None;
        if let Some(p) = &mut self.pause
            && let Some((menu, heading)) = p.back.pop()
        {
            p.menu = menu;
            p.heading = heading;
        }
    }

    /// MenuGeneral's links over the pause (FUN_00339D58): MenuAudio (9), MenuHud (8), MenuCamera (0x3C) and
    /// MenuGameOptions (0x41) laid out by the ingame `pausemenulist.ui` and the screen's `.ui`, with their in-race
    /// lines (option_items) and headings (the activations' FUN_00346FD8 titles).
    fn open_race_option_screen(&mut self, screen: u8) {
        let (ui, kind, heading) = race_option_screen(screen);
        let items = self.option_items(kind, true);
        let lang = self.args.settings.lang();
        let heading = self.game.strings.get(heading).to_string();
        let Some(tune) = self.game.tune_dir.clone() else { return };
        if let Some(p) = &mut self.pause {
            p.push_race_screen(std::path::Path::new(&tune), lang, ui, items, heading);
        }
    }

    /// The pause's Options (FUN_00339D58(7)): MenuGeneral over the pause list, laid out by the ingame
    /// `pausemenulist.ui` and `menugeneral.ui`, with its in-race items and the heading `OptionsScreen`.
    fn open_race_options(&mut self) {
        let lang = self.args.settings.lang();
        if let Some(p) = &mut self.pause {
            p.open_race_options(&self.game, lang);
        }
    }

    /// MenuConfirm's answer over the pause (FUN_0034AC50): 1 / 4 act on the stored choice (FUN_0033BAF0), 2 / 8 go
    /// back to the list (FUN_0033BA88).
    fn pause_confirm_answer(&mut self, answer: u8) {
        let Some(c) = self.pause.as_mut().and_then(|p| p.confirm.take()) else { return };
        let yes = matches!(answer, 1 | 4);
        log::info!("pause message box: {} to {:?}", if yes { "yes" } else { "no" }, c.action);
        if yes && c.action == pause::Action::Menus {
            self.go_to_menus();
        } else if yes && matches!(c.action, pause::Action::LookForRacers | pause::Action::Garage) {
            self.career_leave_race(c.action);
        } else if yes && c.action == pause::Action::Replay {
            self.pause_replay();
        } else if yes && c.action == pause::Action::TuneVehicle {
            self.open_ig_tune();
        } else if yes {
            log::info!("pause message box: {:?} is not ported yet", c.action);
        }
    }

    /// Go to Menus' yes offline (FUN_0033BAF0 case 0x16 → FUN_0033BF48(0)): the pause hooks, then with no network
    /// session and not in career DAT_00617984 = (DAT_00619B00 ≠ 4) and app state 0x16, the front end. Every race the
    /// front end starts loads through app state 6 (FUN_001A6050), which sets DAT_00619B00 = 4, so the front end
    /// enters at 0 (FUN_00344CD8): the main menu, screen 0x14. Here the race is left frozen behind the front end
    /// (the engine keeps one loaded scene; the next race reloads it) and the audio starts afresh.
    ///
    /// In career (offline) it first sends the career event 5 and leaves (FUN_004C00D0(…, 1)), clears the session's
    /// +0x18 and names its race list's first race (FUN_004BE760; the port's next load sets its own race), sets race
    /// state +0x26 and the race state 10 (the race-end save, `race_save_point`) with DAT_00617984 = 2: state 10's
    /// update then (`career_menus`) reports 5 through FUN_003DDBB8 and enters the front end at MenuCareer.
    fn go_to_menus(&mut self) {
        log::info!("pause: go to menus");
        self.pause = None;
        self.pause_closing = None;
        if self.game.career_session && self.career.is_some() {
            self.career_call(|c| {
                c.event(5, None);
                c.leave();
            });
            self.game.to_menus = true;
            if let Some((_, clock)) = &mut self.game.race {
                clock.state = 10;
                clock.timer = 0.0;
            }
            self.game.save_point = true;
            return;
        }
        self.front_end();
    }

    /// Race state 10's update with +0x26 set, offline, once the save is done (FUN_003ECB40 case 10): FUN_003DDBB8(race,
    /// 5), then the pause manager's states 8 and 0x16: the front end, entered at DAT_00617984 = 2, MenuCareer (screen
    /// 0x1C) for the career or Tokyo as it was entered (DAT_00617AEC).
    fn career_menus(&mut self) {
        if self.game.race.is_some() {
            self.race_result(5);
        }
        self.open_career_menu();
    }

    /// The front end entered at DAT_00617984 = 2 (FUN_00344CD8): MenuCareer, screen 0x1C over `bg_career`.
    fn open_career_menu(&mut self) {
        self.front_end();
        match CareerMenu::open(&self.args, &self.game, self.career_tokyo) {
            Ok(c) => {
                if let Some(t) = &mut self.title {
                    t.career = Some(c);
                }
            }
            Err(e) => log::warn!("career menu: {e:#}"),
        }
    }

    /// The career cruise's update (race vt+0x3C FUN_003E5B48, every unpaused frame): the open races of the session's
    /// city are offered at their start beacons (`cruise::offers`) and a headlight flash inside one picks it
    /// (`Cruise::update`). The pick (FUN_003E7EA8 with `Prepare_To_Race`): the player's car in the finish mode
    /// (FUN_0051A7A8(…, 4)), event 0x21, the racer's +0x5D (won) and +0x00 set (no result is reported: +0x0D is set below), splash 22 `splash_prepare` with the
    /// text (sound entry 26 `kAudSfx_MsgPrepareToRace`, `no_sfx`), race state 6; then FUN_004C0010 (`race_picked`),
    /// FUN_003DDC70(0) (type 1: the trip meters' flush only) and race +0x0D. The activations, their announcements
    /// and the one-shot races' timed run are ported (`cruise`); with the hookman cars (`hookman`) the activations wait
    /// while FUN_003E97A0 holds, the markers follow FUN_003E8848 and the raced car's marker ends its race to the
    /// start on entry (FUN_003E7D40). Not ported: the markers' beacons and icons.
    fn cruise_offers(&mut self) {
        self.game.world_labels.clear();
        let views = self.hook_views();
        let busy = self.game.hookmen.busy(&views);
        let carried: Vec<i8> = self.game.opponents.iter().filter_map(|o| o.hook.as_ref().map(|h| h.hookman)).collect();
        let active = self.game.hookmen.followed.is_some() || self.game.hookmen.raced.is_some();
        let raced = self.game.hookmen.raced;
        let raced_done = raced.and_then(|k| self.game.opponents.iter().filter_map(|o| o.hook.as_ref()).nth(k)).is_some_and(|h| h.done());
        let (Some(cr), Some(c), Some(world), Some(car)) = (&mut self.game.cruise, &mut self.career, &self.game.world, &mut self.game.car) else { return };
        if !self.game.career_session || self.game.cruise_clock.is_some() {
            return;
        }
        let city = self.game.city_id as usize;
        let now = self.game.clock;
        if !std::mem::replace(&mut cr.scheduled, true) {
            cr.schedule(&mut c.kb, city as i8, now, true);
        }
        // The update's first part: a put-aside race activated (FUN_003E67B0), announced (FUN_003E6980) and the next
        // activation drawn (FUN_003E6628(race, 0)).
        let activation = if cr.picked || busy { None } else { cr.activate(&mut c.kb, city as i8, now) };
        let at = world.physics.bodies[car.chassis].translation();
        let starts: Vec<[f32; 3]> = c.t.recs.get(city).map(|l| l.iter().map(|r| r.start).collect()).unwrap_or_default();
        // FUN_003E5B48: a reopened one-shot race (+0x24 bit 2) runs FUN_003E5FA0 (its timed run to the start, announced
        // only when it starts); vt+0xF0 has no point for the port (no hookman chase, map waypoint or named start).
        let activation = activation.filter(|&i| {
            let o = c.kb.open[i];
            if !cruise::one_shot(&o) {
                return true;
            }
            let start = c.t.recs.get(o.r.city as usize).and_then(|l| l.get(o.r.race as usize)).map_or(Vec3::ZERO, |r| Vec3::from_array(r.start));
            let run = cr.start_one_shot(&mut c.kb, i, city as i8, false, at, start);
            log::info!("career cruise: one-shot race {:#x} (city {}, race {}) {}", o.r.uid, o.r.city, o.r.race, if run { format!("runs, {:.0} s to its start", cr.time_left) } else { "put aside again".into() });
            if !run {
                cr.schedule(&mut c.kb, city as i8, now, false);
            }
            run
        });
        if cr.exhausted && cr.next.is_finite() {
            cr.next = f32::INFINITY;
            log::info!("career cruise: no put-aside race left to activate ({} put aside)", c.kb.put_aside.len());
        }
        if let Some(i) = activation {
            let o = c.kb.open[i];
            // FUN_003E6980: a race without a hookman → `CC_new_race_available`; a hookman's (event 0x34 with its city
            // and hookman) → `CC_looking_for_a_challenger` with the hookman's name (city record +0x2C), after
            // `<city>_colon` and a line break (the format "%s\n%s" at 0x660CFA) for another city. Splash 28
            // `splash_race_announcement` (FUN_003E6BF8; its extra argument from 0x660D24 and the HUD +0x38 is not
            // ported, nor the race's `CM_<name>` line +0x13BC).
            if o.r.hookman != -1 {
                self.game.speech_events.push((sound::speech_event::HOOKMAN, (o.r.city as u8 as u32) | (o.r.hookman as u8 as u32) << 8));
            }
            let strings = &self.game.strings;
            let text = if o.r.hookman == -1 {
                strings.get("CC_new_race_available").to_owned()
            } else {
                let name = c.t.hookmen.get(o.r.city as usize).and_then(|l| l.get(o.r.hookman as usize)).map_or("", |n| strings.get(n));
                let line = strings.get("CC_looking_for_a_challenger").replacen("%s", name, 1);
                if o.r.city as usize == city {
                    line
                } else {
                    let colon = career::CITIES.get(o.r.city as usize).map_or(String::new(), |n| strings.get(&format!("{n}_colon")).to_owned());
                    format!("{colon}\n{line}")
                }
            };
            log::info!("career cruise: race {:#x} (city {}, race {}) activated: {text:?}", o.r.uid, o.r.city, o.r.race);
            self.game.splashes.push(hud::SplashEvent { index: 28, at: now, text });
            cr.schedule(&mut c.kb, city as i8, now, false);
        }
        let class = self.game.vehicle_id.and_then(|v| c.t.vehicle_recs.get(v as usize)).map_or(-1, |r| r.class);
        let offers = cruise::offers(&c.kb.open, city as i8, class, &starts, &carried, active, raced);
        // FUN_003E91B8 (race vt+0x110, drawn by FUN_003DB350 in race state 4): the offers' labels while
        // FUN_003E97A0 does not hold.
        if !busy {
            let tune = self.game.tune_dir.as_deref().map(std::path::PathBuf::from);
            let lang = self.args.settings.lang();
            let color = *self.game.label_color.get_or_insert_with(|| {
                let t = tune.map(|t| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(&t, true, lang, "pausemenulist.ui")).unwrap_or_default()).unwrap_or_default();
                let c = pause::vec4(&t, "RegColor", [0.8, 0.5, 0.12, 1.0]);
                [c[0], c[1], c[2]]
            });
            // FUN_0050B218: HEADLIGHTS (map action 16) on circle alone (DVC 6, KEY 0x20).
            let circle = self.input.pad_map().is_some_and(|m| m.bindings.get("HEADLIGHTS") == Some(&(6, 0x20)));
            let tokyo_done = c.t.generic("TokyoRacesComplete").is_some_and(|id| c.u.is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::GENERIC), id, false));
            let labels = worldlabel::cruise_labels(&offers, &c.kb.open, &c.t, &self.game.strings, cr.tune.activation_radius, color, at, circle, tokyo_done);
            self.game.world_labels = labels;
        }
        if cr.shown != Some(offers.len()) {
            cr.shown = Some(offers.len());
            let nearest = offers.iter().map(|o| (o.start - at).length()).fold(f32::MAX, f32::min);
            log::info!("career cruise: {} races offered in city {city} (nearest {nearest:.0} m)", offers.len());
        }
        // Car +0x13E: HEADLIGHTS held, written outside the wreck / finish modes (FUN_002F7608).
        let flashing = self.last_controls.headlights && car.finish_steer.is_none() && car.wreck.is_none() && car.wipeout.is_none();
        let picked = cr.update(&offers, at, flashing);
        // The raced hookman car's marker entered (FUN_003DC3A8): FUN_003E7D40(uid, won = the hookman's race to the
        // start not done): car mode 4, event 0x1C (not posted), racer +0 / +0x5D / +0xC, the race picked,
        // `CC_RaceToRaceStart_won` / `_lost` (splash 22), race state 6.
        if picked.is_none() && !cr.picked
            && let Some(uid) = cruise::entered(cr, &offers, at)
        {
            cr.picked = true;
            let won = !raced_done;
            log::info!("career cruise: race to the start {uid:#x} entered ({})", if won { "won" } else { "lost" });
            self.cruise_pick(uid, if won { "CC_RaceToRaceStart_won" } else { "CC_RaceToRaceStart_lost" }, true);
            return;
        }
        let Some(uid) = picked else {
            // FUN_003DE380 after the update: the one-shot race's time; at 0 FUN_003E99C8 → FUN_003E60D0(0, 0) puts it
            // aside again with `CC_one_shot_race_missed` (splash 28, as the announcements).
            if cr.tick(&mut c.kb, self.game.step) {
                log::info!("career cruise: one-shot race missed");
                let text = self.game.strings.get("CC_one_shot_race_missed").to_owned();
                self.game.splashes.push(hud::SplashEvent { index: 28, at: now, text });
            }
            return;
        };
        log::info!("career cruise: race {uid:#x} picked ({} offered)", offers.len());
        // With a one-shot race running, the pick ends it: made (FUN_003E60D0(1, 0)) when it is the one picked, else put
        // aside again without a message (FUN_003E60D0(0, 1)).
        if cr.one_shot != 0 {
            let made = cr.one_shot == uid;
            cr.end_one_shot(&mut c.kb, made, true);
        }
        let steer = car.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
        car.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
        self.game.player_won = true;
        let text = self.game.strings.get("Prepare_To_Race").to_owned();
        self.game.splashes.push(hud::SplashEvent { index: 22, at: self.game.clock, text });
        self.game.cruise_clock = Some(race::RaceClock { state: 6, timer: 0.0, time: 0.0, pre_race: 0.0, countdown: 0.0, race_type: 1, step: 0.0 });
        self.career_call(|c| c.race_picked(uid));
        self.game.flush_trips();
        self.game.race_reported = true;
    }

    /// The hookman cars as FUN_003E6F90 reads them (racers 0..n of the cruise), `near` the player's car within 28 m
    /// (x-z, `hookman::MADE_RANGE2`).
    fn hook_views(&self) -> Vec<hookman::CarView> {
        let (Some(world), Some(car)) = (&self.game.world, &self.game.car) else { return Vec::new() };
        let p = world.physics.bodies[car.chassis].translation();
        self.game
            .opponents
            .iter()
            .filter_map(|o| {
                let h = o.hook.as_ref()?;
                let q = world.physics.bodies[o.car.chassis].translation();
                Some(hookman::CarView::of(h, (p.x - q.x).powi(2) + (p.z - q.z).powi(2) < hookman::MADE_RANGE2))
            })
            .collect()
    }

    /// A hookman race picked (FUN_003E7C08 / FUN_003E7D40 with `finish` = the player's car in mode 4, FUN_0051A7A8,
    /// and racer +0; FUN_003E7950 without): racer +0x5D and +0xC, the race picked (FUN_004C0010), race +0x0D, the
    /// splash 22 `text`, race state 6. (Unlike the marker pick FUN_003E7EA8 no trip flush runs.)
    fn cruise_pick(&mut self, uid: u16, text: &str, finish: bool) {
        if finish && let Some(car) = &mut self.game.car {
            let steer = car.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
            car.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
        }
        self.game.player_won = true;
        let text = self.game.strings.get(text).to_owned();
        self.game.splashes.push(hud::SplashEvent { index: 22, at: self.game.clock, text });
        self.game.cruise_clock = Some(race::RaceClock { state: 6, timer: 0.0, time: 0.0, pre_race: 0.0, countdown: 0.0, race_type: 1, step: 0.0 });
        if let Some(cr) = &mut self.game.cruise {
            cr.picked = true;
        }
        self.career_call(|c| c.race_picked(uid));
        self.game.race_reported = true;
    }

    /// The cruise class's hookman handling (vt+0x40 FUN_003E6F90, after the racers; `hookman::Hookmen::handle`) and
    /// its outcomes: FUN_003E7770 / FUN_003E7860 (a running one-shot race ended quietly, FUN_003E60D0(0, 1); the car's
    /// race reopened when put aside, FUN_003E7A98; `hud_follow` / `hud_race_to_race_start` with the hookman's name,
    /// splash 14), the warnings (FUN_003E7610: `hud_catch_up`, the number, splash 16 / 17 by the warning's parity;
    /// `hud_keep_up`, splash 14), FUN_003E7B08 (`hud_you_lost` with the name, the car's driver reset FUN_003FE4D0 with
    /// the flash latch, the next activation at least `MinDelayForRaceActivationAfterFollow` away unless none is left)
    /// and the picks, with the lost player's nitro refill (FUN_002DA428), damage reset (FUN_002DC110), splash flush
    /// and start-block reset (FUN_00281578), the HUD reset and the hookman car's reset. Events 0x17..0x1E are music
    /// no-ops; 0x34 plays the hookman's pre-race speech; FUN_002ED800 clears the player's nitro flame (+0x92) and the
    /// lost hookman car's effect is reset (FUN_002ED0B8). Not ported: the parts of the lost hookman car's reset
    /// (FUN_003FE500 → FUN_002C2FF0) on objects the port lacks (GU-106, GU-132).
    fn cruise_hookmen(&mut self) {
        if !self.game.career_session || self.game.opponents.iter().all(|o| o.hook.is_none()) {
            return;
        }
        let views = self.hook_views();
        let picked = self.game.cruise.as_ref().is_some_and(|c| c.picked);
        let state = self.game.cruise_clock.as_ref().map_or(4, |c| c.state);
        let Some(out) = self.game.hookmen.handle(&views, picked, state) else { return };
        let car = |g: &Game, k: usize| g.opponents.iter().enumerate().filter(|(_, o)| o.hook.is_some()).nth(k).map(|(i, _)| i);
        let Some(i) = (match out {
            hookman::Outcome::FollowMade(k) | hookman::Outcome::Lost(k) | hookman::Outcome::Follow(k) | hookman::Outcome::RaceToStart(k) | hookman::Outcome::HookmanThere(k) | hookman::Outcome::Pick(k) => car(&self.game, k),
            _ => car(&self.game, self.game.hookmen.followed.unwrap_or(0)),
        }) else {
            return;
        };
        let (uid, hookman) = self.game.opponents[i].hook.as_ref().map_or((0, -1), |h| (h.uid, h.hookman));
        let city = self.game.city_id as usize;
        let name = self.career.as_ref().and_then(|c| c.t.hookmen.get(city).and_then(|l| l.get(hookman as usize)).cloned()).unwrap_or_default();
        let name = self.game.strings.get(&name).to_owned();
        log::info!("career cruise: hookman car {i} (race {uid:#x}): {out:?}");
        // FUN_003E7A98 and the one-shot race's quiet end (FUN_003E60D0(0, 1)).
        let reopen = |app: &mut App| {
            if let (Some(cr), Some(c)) = (&mut app.game.cruise, &mut app.career) {
                if cr.one_shot != 0 {
                    cr.end_one_shot(&mut c.kb, false, true);
                }
                if c.kb.find_open(uid).is_none()
                    && let Some(j) = c.kb.find_put_aside(uid)
                {
                    c.kb.reopen(j);
                }
            }
        };
        let now = self.game.clock;
        let text = |app: &App, id: &str| app.game.strings.get(id).replacen("%s", &name, 1);
        match out {
            hookman::Outcome::FollowMade(_) => self.cruise_pick(uid, "Prepare_To_Race", true),
            hookman::Outcome::Pick(_) => {
                reopen(self);
                self.cruise_pick(uid, "Prepare_To_Race", false);
            }
            hookman::Outcome::Follow(_) | hookman::Outcome::RaceToStart(_) => {
                reopen(self);
                // FUN_003E7770 / FUN_003E7860: event 0x34 with the session's city and the hookman.
                self.game.speech_events.push((sound::speech_event::HOOKMAN, (city as u8 as u32) | (hookman as u8 as u32) << 8));
                let id = if matches!(out, hookman::Outcome::Follow(_)) { "hud_follow" } else { "hud_race_to_race_start" };
                let t = text(self, id);
                self.game.splashes.push(hud::SplashEvent { index: 14, at: now, text: t });
            }
            hookman::Outcome::Lost(_) => {
                // FUN_003E7B08's resets of the player's car: the nitro refill FUN_002DA428 (charges = min(cap,
                // NitrosMax), +0x18 / +0x1C cleared)
                // and FUN_002DC110, the damage object's reset (owner +0x10 vt+0x0C = FUN_002D2A68: damage 0, every
                // zone like new).
                if let Some(car) = self.game.car.as_mut() {
                    if let Some(n) = &mut car.nitro {
                        n.reset();
                    }
                    // FUN_002ED800 on the car's effect (car +8 → +0x214): the nitro flame's +0x92 cleared, no puff.
                    if let Some(fx) = &mut self.game.exhaust {
                        fx.apply(carsim::nitro::NitroFx { firing: Some(false), edge: false });
                    }
                    if let Some(h) = &mut car.health {
                        h.reset();
                    }
                    if let Some(z) = &mut car.zones {
                        z.reset();
                    }
                }
                // The HUD reset FUN_00272690 → FUN_00296610 empties every splash channel (each ring entry released
                // with vt+0x3C) and resets the 30 splashes (vt+0x34) before `hud_you_lost` is queued.
                self.game.splashes.clear();
                // and the gauges' vt+0x34: the ability and slipstream bars stop their loops (`GameAudio::hud_reset`);
                // the others are no-ops (0x5BC0E8 and the like) or belong to elements the port draws from game state
                // (the lap counter, not shown in the cruise) or lacks (the powerup element, the maps' vt+0x40 / FUN_00286840).
                self.game.hud_reset = true;
                self.game.map_zoom_reset.set(true);
                let t = text(self, "hud_you_lost");
                self.game.splashes.push(hud::SplashEvent { index: 14, at: now, text: t });
                if let Some(h) = &mut self.game.opponents[i].hook {
                    h.reset();
                }
                // FUN_003FE500: the hookman car's owner re-apply FUN_002C2FF0 (vehicle record vt+0x0C): the tunes
                // re-blended with the config's hydraulics bit 0x80 cleared, the wheel settings and the centre of mass
                // (FUN_002E2290 / FUN_002E01F8 / FUN_002E3C08); FUN_0059AE78's car reset (owner +4 vt+0x0C =
                // FUN_0025D978: inputs and speed cleared, the car-sim parts reset, the body's velocities zero; run
                // again at the end), damage reset (owner +0x10 vt+0x0C = FUN_002D2A68) and arcade reset (owner +0x28
                // vt+0x10 = FUN_002D5360). The rest is noted in GU-106.
                // FUN_0059AE78's owner +0 vt+0x0C: the AI driver's reset FUN_00416DC8.
                self.game.opponents[i].driver.reset();
                // The owner reset reaches the car's vehAudio reset FUN_002D0508 (`GameAudio::reset_racer`), its boost
                // index +0x44 = −1.
                self.game.opponents[i].car.boost_fired = None;
                self.game.audio_resets.push(i + 1);
                let o = &mut self.game.opponents[i].car;
                if let Some(sim) = &mut o.sim {
                    sim.hydraulics_reapply(false);
                    sim.reset();
                    sim.inputs = Default::default();
                }
                if let Some(h) = &mut o.health {
                    h.reset();
                }
                if let Some(z) = &mut o.zones {
                    z.reset();
                }
                if let Some(a) = &mut o.arcade {
                    a.reset();
                }
                if let Some(world) = &mut self.game.world {
                    let body = &mut world.physics.bodies[o.chassis];
                    body.set_linvel(Vec3::ZERO, true);
                    body.set_angvel(Vec3::ZERO, true);
                }
                // FUN_0059AE78's owner +8 vt+0x0C, the render object's reset FUN_002F7530, ends with the effect's
                // reset FUN_002ED0B8 (car +0x214).
                if let Some(fx) = &mut self.game.opponents[i].exhaust {
                    fx.reset(&mut sound::GameRand::shared());
                }
                if let Some(w) = &mut self.game.opponents[i].water {
                    w.reset();
                }
                // Then (FUN_002C2FF0 at 0x2C3108, after the audio's and the skid trails' resets): owner +0x40 vt+0x18,
                // the tyre surface particles' reset FUN_001F5E10.
                if let Some(w) = &mut self.game.opponents[i].wheel_fx {
                    w.reset();
                }
                self.game.hookmen.latch = true;
                // FUN_00281578: the map waypoint DAT_00615C1C = −1 (the port has none) and the race start block
                // cleared, then named "" in the session's city (FUN_004C7A40(kb, −1), FUN_004C7AA0(kb, "")).
                if let Some(c) = &mut self.career {
                    c.kb.set_start(None);
                    c.kb.set_start_named("", self.game.city_id as i32);
                }
                if let Some(cr) = &mut self.game.cruise
                    && !cr.exhausted
                {
                    cr.next = cr.next.max(now + cr.tune.after_follow);
                }
            }
            hookman::Outcome::KeepUp => {
                let t = self.game.strings.get("hud_keep_up").to_owned();
                self.game.splashes.push(hud::SplashEvent { index: 14, at: now, text: t });
            }
            hookman::Outcome::CatchUp(w) | hookman::Outcome::Warning(w) => {
                let t = if matches!(out, hookman::Outcome::CatchUp(_)) { self.game.strings.get("hud_catch_up").to_owned() } else { w.to_string() };
                self.game.splashes.push(hud::SplashEvent { index: if w & 1 != 0 { 16 } else { 17 }, at: now, text: t });
            }
            hookman::Outcome::HookmanThere(_) => {
                // FUN_002DD890(the hookman's car, 4): the finish mode.
                let c = &mut self.game.opponents[i].car;
                let steer = c.sim.as_ref().map_or(0.0, |s| s.inputs.steer);
                c.finish_steer = Some(if steer < 0.0 { -1.0 } else { 1.0 });
            }
        }
    }

    /// Race state 7's enter FUN_003EE598 (race +0x31, only ever cleared): race vt+0x100(1), which for every race class
    /// is FUN_003DE270 offline (FUN_003F5810 calls it when offline or racer +0x98 is set): nothing for the session
    /// types 1, 3 and 16 (their state 7 moves on to 8 by itself after 3.1 s), else FUN_00345600 opens front-end screen
    /// 3, MenuResults (front end +0x40, FUN_0035CBC8), when no screen is up. Its activation (FUN_0035CD00 /
    /// FUN_0035D208) hides `PauseMenuList`, sets the movie's `highlightOff` 1 and heading `ResultsScreen` and fills `ResultsList`
    /// (FUN_0035D850): the finished racers (`race::results_order`) with their names (record vt+0x18) and
    /// `race::result_value`, then `Accept` (FUN_0035E220: race state 8).
    fn race_results(&mut self) {
        let Some((p, clock)) = &self.game.race else { return };
        if clock.state != 7 {
            self.game.results_shown = false;
            return;
        }
        if std::mem::replace(&mut self.game.results_shown, true) || matches!(clock.race_type, 1 | 3 | 16) || self.pause.is_some() {
            return;
        }
        // The team / score types (FUN_004B9F28: 10..15, 18, 20) list by score (`%5d`, by team with session +0x24):
        // not ported, they get the Accept row alone.
        let scored = race::ranks_by_score(p.race_type);
        let entry = |r: &race::Racer| race::ResultEntry { finished: r.finished.is_some(), out: false, timed_out: r.timed_out, time: r.finished.unwrap_or(0.0) };
        let racers: Vec<(String, race::ResultEntry)> = std::iter::once((self.game.player_name.clone(), entry(&p.racer)))
            .chain(self.game.opponents.iter().filter(|o| !o.cop).map(|o| (o.name.clone(), entry(&o.progress.racer))))
            .collect();
        let entries: Vec<_> = racers.iter().map(|r| r.1).collect();
        let mut items: Vec<pause::Item> = if scored { Vec::new() } else { race::results_order(&entries) }
            .into_iter()
            .map(|i| {
                let (name, e) = &racers[i];
                let value = match race::result_value(e, self.args.last_man_out) {
                    Ok(t) => format!("={t}"),
                    Err(id) => id.to_string(),
                };
                pause::Item { label: format!("={name}{}{value}", pause::TAB).into(), action: pause::Action::Header, value: false }
            })
            .collect();
        items.push(pause::Item { label: "Accept".into(), action: pause::Action::Accept, value: false });
        let Some(mut paused) = Paused::new(&self.game, self.args.settings.lang()) else { return };
        if let Some(tune) = self.game.tune_dir.as_deref() {
            let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(std::path::Path::new(tune), true, self.args.settings.lang(), name)).map_err(|e| log::warn!("results: {e:#}")).unwrap_or_default();
            // The rows go to `ResultsList` (front end +0xEC, FUN_0033C3F8; 4 columns, FUN_00341DA8): the name in column 2
            // (FUN_0033C458), the value in column 3 (FUN_0033C488), laid out by `resultslist.ui`.
            let t = load("resultslist.ui");
            let col = |n: u8, k: &str, d: f32| t.f32(&format!("Column_{n}.{k}"), d);
            let mut style = pause::Style::from_tunes(&t, &t);
            style.x = t.f32("ResultsList.PosX", 0.0);
            style.y = t.f32("ResultsList.PosY", 0.0);
            style.vert_offset = col(2, "OffsetY", 0.0);
            style.width = col(2, "Width", 0.0);
            style.align = col(2, "AlignmentH", 1.0) as i32;
            paused.menu = pause::PauseMenu::new(style, items);
            let x3 = col(0, "Width", 0.0) + col(1, "Width", 0.0) + col(2, "Width", 0.0);
            paused.menu.columns = vec![(x3, col(3, "Width", 0.0), col(3, "AlignmentH", 1.0) as i32)];
        }
        paused.menu.selected = paused.menu.items.len() - 1;
        paused.heading = self.game.strings.get("ResultsScreen").to_string();
        if let Some(player) = &mut paused.player {
            player.set_global("highlightOff", flash::Value::Int(1));
        }
        log::info!("results: {:?}", paused.menu.items.iter().map(|i| i.label.to_string()).collect::<Vec<_>>());
        self.open_pause_screen(paused);
    }

    /// The results screen is up (its list ends in `Accept`).
    fn results_up(&self) -> bool {
        self.pause.as_ref().is_some_and(|p| p.rewards.is_some() || p.menu.items.iter().any(|i| i.action == pause::Action::Accept))
    }

    /// Race state 9's enter FUN_003EE668: timer 0; FUN_003DD9B8 (the career's rewards, `race_rewards`); offline with
    /// one local player FUN_003DD5F0, race vt+0xE0 (FUN_003DF2B8 in every class) and the outro FUN_003DF7B0 (the
    /// race's `FinishingCutScene`: only checkpoint races have one, and they wait in state 7 for the results screen,
    /// not ported); then the front end's screen 4 when FUN_0035E4C0 holds, which FUN_0035E488 rules out for the
    /// race types 0..3 and 16 (the ones that reach this state here), else state 10 (11 online).
    fn race_state_9(&mut self) {
        let clock = match (&mut self.game.race, &mut self.game.cruise_clock) {
            (Some((_, c)), _) | (None, Some(c)) => c,
            _ => return,
        };
        if clock.state != 9 {
            return;
        }
        clock.timer = 0.0;
        let race_type = clock.race_type;
        self.race_rewards();
        // Offline with fewer than two local players: FUN_003DD5F0, then race vt+0xE0 and the outro FUN_003DF7B0.
        if self.args.players < 2 {
            self.game.place_on_finishing_grid();
            self.game.race_outro();
        }
        // FUN_0035E4C0: no screen up, career (race state +0x32), FUN_0035E488 clear (not the session types 0..3 /
        // 16), offline, not the replay; the manager's MenuRewards object +0x44 exists in career only, and the pause
        // request +0x21E is covered by the no-screen test (the port's pause opens at once).
        if self.game.career_session && self.pause.is_none() && !matches!(race_type, 0..=3 | 16) && self.open_rewards() {
            return;
        }
        self.race_state_10();
    }

    /// Race state 10's enter (FUN_003EE418): the save point.
    fn race_state_10(&mut self) {
        let clock = match (&mut self.game.race, &mut self.game.cruise_clock) {
            (Some((_, c)), _) | (None, Some(c)) => c,
            _ => return,
        };
        clock.timer = 0.0;
        clock.state = 10;
        self.game.save_point = true;
    }

    /// FUN_003456B0(screen 4): MenuRewards over the race (activation FUN_0035E568): `reward01_<lang>` with
    /// `highlightOff` 1, the front-end movie's `highlightOff` / `transition` 1, the layout from `tune/menurewards.txt`,
    /// the race result from the career (`Career::pay_race`) and a page per reward found (`race_rewards`).
    fn open_rewards(&mut self) -> bool {
        let Some(tune) = self.game.tune_dir.clone() else { return false };
        let tune = std::path::PathBuf::from(tune);
        let lang = self.args.settings.lang();
        let Some(mut paused) = Paused::new(&self.game, lang) else { return false };
        let look = mc3_assets::overlay::read(&tune.join("menurewards.txt")).map(|b| rewards_screen::Look::parse(&String::from_utf8_lossy(&b))).unwrap_or_default();
        let Some(c) = &self.career else { return false };
        let strings = &self.game.strings;
        let text = |id: &str| strings.get(id).to_string();
        let pages = self.game.reward_pages.iter().map(|(i, paid)| {
            let it = &c.rewards.items[*i];
            rewards_screen::Page::new(&it.name, &it.string_id, paid.then_some(it.cash), &text)
        }).collect();
        let screen = rewards_screen::Screen::new(look, c.race_title.clone(), c.race_rank, c.race_prize, c.kb.money, pages);
        let flash = tune.parent().unwrap_or(&tune).join("flash");
        let mut movie = load_flash(&flash.join(format!("{}.pck", rewards_screen::Screen::first_movie(lang))));
        if let Some(m) = &mut movie {
            m.set_global("highlightOff", flash::Value::Int(1));
        }
        paused.menu.items.clear();
        paused.heading = self.game.strings.get("RewardsScreen").to_string();
        if let Some(f) = &mut paused.player {
            f.set_global("highlightOff", flash::Value::Int(1));
            f.set_global("transition", flash::Value::Int(1));
        }
        log::info!("rewards: {:?}, place {}, prize {}, {} pages", screen.title, screen.rank, screen.prize, screen.pages.len());
        paused.rewards = Some(Box::new(RewardsUp { screen, movie, textures: std::collections::HashMap::new() }));
        self.open_pause_screen(paused);
        true
    }

    /// FUN_003DD9B8 (career, outside the replay, once per race, +0x0F): the individual rewards unlocked since the
    /// race's set-up (`Career::new_rewards`). A vehicle (subtype 1) goes to the garage (FUN_0032EDE8: its
    /// `<ConfigFile>.carcfg`, `Garage::add`; owned already or a full garage pays `CashValue` as money; the result
    /// kept in the paid flags +0x9C) and `k$CE` records the value (mode 0); then one speech event: 0x2F with a
    /// performance reward, else 0x30 with parts, else 0x31 with paint, else 0x32 (A-07, not played).
    fn race_rewards(&mut self) {
        if !self.game.career_session || std::mem::replace(&mut self.game.rewards_done, true) {
            return;
        }
        let Some(c) = &mut self.career else { return };
        let found = c.new_rewards();
        self.game.reward_pages = found.iter().map(|&i| (i, false)).collect();
        let mut kinds = [false; 5];
        for &i in &found {
            let it = c.rewards.items[i].clone();
            kinds[it.subtype.min(4) as usize] = true;
            log::info!("career reward: {} ({})", it.name, self.game.strings.get(&it.string_id));
            if it.subtype != 1 {
                continue;
            }
            let path = self.game.tune_dir.as_deref().map(|t| std::path::Path::new(t).join("vehicle").join("customdata").join(format!("{}.carcfg", it.config)));
            let Some(cfg) = path.and_then(|p| mc3_assets::tune::Tune::load(p).ok()) else {
                // FUN_004AFE60 failing hangs the game.
                log::warn!("career reward {}: no {}.carcfg", it.name, it.config);
                continue;
            };
            let car = cfg.get("TypeName").and_then(|v| v.first()).cloned().unwrap_or_else(|| it.config.clone());
            // The config's own profile name (`ProfileName1..12` bytes, 0-terminated).
            let name: String = (1..=12).map(|k| cfg.i32(&format!("ProfileName{k}"), 0)).take_while(|&b| b != 0).map(|b| b as u8 as char).collect();
            let added = match &mut self.game.save {
                Some(s) => {
                    let mut g = s.garage();
                    // The car's profile record (FUN_004AF820 → FUN_004B2A90 by the vehicle name).
                    let mut rec = s.car_record(&car);
                    let added = g.add(&car, Some(&name), it.cash, &mut rec, &mut c.kb.money);
                    if added && let Some(slot) = g.slots.last_mut() {
                        slot.config = Some(it.config.clone());
                    }
                    s.set_garage(&g);
                    s.set_car_record(&car, &rec);
                    added
                }
                None => false,
            };
            self.game.save_changed = true;
            log::info!("career reward {}: {}", it.name, if added { "added to the garage" } else { "paid as money" });
            if let Some(p) = self.game.reward_pages.iter_mut().find(|p| p.0 == i) {
                p.1 = !added;
            }
            self.game.stats.record("k$CE", stats::Mode::Add, stats::Value::Int(it.cash));
        }
        let event = if kinds[4] { 0x2F } else if kinds[2] { 0x30 } else if kinds[3] { 0x31 } else { 0x32 };
        log::info!("career rewards: {} found, speech event {event:#x}", found.len());
        if event != 0x32 {
            self.game.speech_events.push((event, 0));
            return;
        }
        // FUN_001BA780's inputs: FUN_001A4DC8's best local place by finish time (the racers out, +0x99, have no
        // traced writer, GU-60), the vehicle list's count DAT_0070E584 +0x28, the current race record FUN_004C7D28.
        let Some(c) = &self.career else { return };
        let others: Vec<Option<f32>> = self.game.opponents.iter().filter(|o| !o.cop).map(|o| o.progress.racer.finished).collect();
        let place = self.game.race.as_ref().map_or(1000, |(p, _)| race::finish_place(p.racer.finished, &others)) as i32;
        let record = c.kb.current_index().map(|i| (c.kb.open[i].r.retry_score, c.kb.open[i].r.target_retry_score));
        let s = career_speech(c, self.game.vehicle_id);
        self.game.race_result_speech = Some((place, 1 + others.len() as i32, false, record, s.rating < s.cap));
    }

    /// Race states 10 / 11's updates (FUN_003ECB40), offline: state 10, once the save its enter started is done (race
    /// state +0x14; the port saves at once) and with +0x26 clear, calls the front end's vt+0xD8(1) (not ported) and
    /// goes to 11; state 11 for the session's race types 1 / 3 (`find_hook`, `follow`) runs the career's update and
    /// leave (FUN_004BFB88, FUN_004C00D0(…, 0)) once (+0x38), here followed by the state the career asked for.
    fn race_over_states(&mut self) {
        if self.game.save_point {
            return;
        }
        if self.game.to_menus {
            // +0x26 set: state 10 reports 5 and enters the front end (`career_menus`); state 11 would only switch
            // to the front end again.
            if !std::mem::replace(&mut self.game.race_left, true) {
                self.career_menus();
            }
            return;
        }
        let clock = match (&mut self.game.race, &mut self.game.cruise_clock) {
            (Some((_, c)), _) | (None, Some(c)) => c,
            _ => return,
        };
        if clock.state == 10 {
            clock.state = 11;
            clock.timer = 0.0;
        }
        if clock.state == 11 && matches!(clock.race_type, 1 | 3) && !self.game.race_left {
            self.game.race_left = true;
            if self.game.career_session && self.career.is_some() {
                log::info!("race over: the career's update and leave");
                self.career_call(|c| {
                    c.update();
                    c.leave();
                });
                self.career_next();
            }
        }
    }

    /// The career's score object (root +0x1C): the race's mediator (`difficulty::Mediator`) with the player's place,
    /// the racer count (the player and every opponent record), the smallest |lead| over the AI racers and the race
    /// clock. None without a race (the root's +0x1C stays unset).
    fn race_score(&self, e: i32) -> Option<f32> {
        let (p, clock) = self.game.race.as_ref()?;
        let place = self.game.places.first().copied().unwrap_or(1);
        let racers = 1 + self.game.opponents.len() as i32;
        let nearest = self.game.opponents.iter().filter(|o| o.local.is_none()).map(|o| o.lead.abs()).fold(1e8_f32, f32::min);
        Some(difficulty::Mediator::of(p.race_type).score(e, &self.game.mediator_tune, place, racers, nearest, clock.time))
    }

    /// App state 0x16: the front end over the frozen race, the audio started afresh, at the main menu.
    fn front_end(&mut self) {
        self.discard_replay();
        self.input.set_motors([0, 0]);
        if self.sound.is_some() {
            self.sound = Some(game_audio(&self.args));
        }
        self.title = Some(Title::new(&self.args, self.game.strings.get("Press_Start")));
        self.open_main_menu();
    }

    /// POPUP_SELECT on an item: Continue closes the menu; the other actions are not ported yet.
    fn pause_select(&mut self) {
        let Some(p) = &self.pause else { return };
        match p.menu.action() {
            Some(pause::Action::Continue) => self.close_pause(),
            // FUN_00357F68: back to the replay as it was paused (DAT_00614540) or running.
            Some(pause::Action::ContinueReplay) => self.close_pause(),
            Some(pause::Action::RestartReplay) => self.start_replay(),
            Some(pause::Action::Accept) => {
                if let Some(player) = self.pause.as_mut().and_then(|p| p.player.as_mut()) {
                    player.set_global("transition", flash::Value::Int(1));
                }
                self.close_pause();
                if let Some((_, clock)) = &mut self.game.race {
                    log::info!("results: accept, race state 8");
                    clock.state = 8;
                    clock.timer = 0.0;
                }
            }
            // MenuPause FUN_00358088 (offline) → the app state 6 (FUN_001A6050): the session's states
            // are torn down and reloaded behind the loading screen (FUN_001AA9E8(0, 0, 1)), and the race state
            // starts again at 1. Here: the loading screen and a fresh Game::load from the same arguments.
            // In career FUN_00358088 reports the race restarted (FUN_003DDBB8(race, 3)), updates the career and leaves
            // for the state it asked for (the race again, `career_next`).
            Some(pause::Action::Restart) if self.game.career_session && self.career.is_some() => {
                self.pause = None;
                log::info!("pause: career restart");
                self.race_result(3);
                self.career_call(|c| {
                    c.update();
                    c.leave();
                });
                self.career_next();
            }
            Some(pause::Action::Restart) => {
                self.pause = None;
                log::info!("pause: restart");
                self.begin_loading(self.args.clone(), true);
            }
            // MenuPause FUN_00358418(…, 1) offline: the next race of the session's type in the city's `.loc` list
            // goes into the race set-up with its time and weather (FUN_004BE370), then the same state-6 reload.
            Some(pause::Action::NextRace) => match self.next_race() {
                Ok((race, scene)) => {
                    self.pause = None;
                    log::info!("pause: next race {race} ({scene})");
                    self.args.race = Some(race);
                    self.args.scene = scene;
                    self.begin_loading(self.args.clone(), true);
                }
                Err(e) => log::warn!("pause: next race: {e:#}"),
            },
            Some(pause::Action::Options) => self.open_race_options(),
            Some(pause::Action::Screen(n @ (8 | 9 | 0x3C | 0x41))) => self.open_race_option_screen(n),
            Some(pause::Action::Screen(0x0C)) => self.open_race_ctrl_config(),
            Some(pause::Action::IgTune(3)) => {
                log::info!("tuner: reset");
                if let Some(p) = &mut self.pause {
                    p.tuner = Some(frontend::IgTune::reset());
                }
                self.ig_tune_apply(frontend::IgTune::reset().cfg());
            }
            // FUN_00352D58: back to the race (FUN_0033B2A8) with the car as tuned; the garage keeps its config.
            Some(pause::Action::IgTune(4)) => {
                log::info!("tuner: test");
                self.close_pause();
            }
            // FUN_00353218: the config to the garage slot (FUN_004ADD90), the profile marked changed (DAT_006F2CBC),
            // the car's copy and back to the race.
            Some(pause::Action::IgTune(5)) => {
                log::info!("tuner: exit with {:?}", self.game.grip);
                self.args.grip = Some(self.game.grip);
                self.game.tuning = false;
                self.close_pause();
            }
            // FUN_0033B480(0x24): the tuning line's MenuConfirm (race flag +0x0D is set while racing).
            // With the flag clear (a tuner visit already cleared it) the line switches to 0x3A directly (DAT_00654F58).
            Some(pause::Action::TuneVehicle) if !self.game.replay_ready => self.open_ig_tune(),
            Some(pause::Action::TuneVehicle) => {
                if let (Some(tune), Some(p)) = (self.game.tune_dir.clone(), &mut self.pause) {
                    p.open_confirm(std::path::Path::new(&tune), self.args.settings.lang(), pause::Action::TuneVehicle, "PM_NoReplayUntilRestart");
                }
            }
            // FUN_0033B480(0x16): MenuConfirm with FUN_0033B580's question for 0x16.
            Some(pause::Action::Menus) => {
                let (race_type, race_state) = self.game.race.as_ref().map_or((0, 0), |(_, c)| (c.race_type, c.state as i32));
                let question = frontend::menus_prompt(race_type, race_state);
                if let (Some(tune), Some(p)) = (self.game.tune_dir.clone(), &mut self.pause) {
                    p.open_confirm(std::path::Path::new(&tune), self.args.settings.lang(), pause::Action::Menus, question);
                }
            }
            // FUN_0033B480(0x14) / (0x0C): MenuConfirm with FUN_0033B580's question.
            Some(act @ (pause::Action::LookForRacers | pause::Action::Garage)) => {
                let race_state = self.game.race.as_ref().map_or(0, |(_, c)| c.state as i32);
                let question = if act == pause::Action::Garage { frontend::garage_prompt(race_state) } else { frontend::cruise_prompt(race_state) };
                if let (Some(tune), Some(p)) = (self.game.tune_dir.clone(), &mut self.pause) {
                    p.open_confirm(std::path::Path::new(&tune), self.args.settings.lang(), act, question);
                }
            }
            // FUN_0033B480(0x15): MenuConfirm with FUN_0033B580's `PM_ShowReplayConfirm`.
            Some(pause::Action::Replay) => {
                if let (Some(tune), Some(p)) = (self.game.tune_dir.clone(), &mut self.pause) {
                    p.open_confirm(std::path::Path::new(&tune), self.args.settings.lang(), pause::Action::Replay, "PM_ShowReplayConfirm");
                }
            }
            Some(a) => log::info!("pause: {a:?} is not ported yet"),
            None => {}
        }
    }

    /// FUN_0033BAF0 case 0x15 → MenuPause FUN_00357F08: in career the career's event 3 straight away
    /// (FUN_004BFD60, not through FUN_003DDBB8: no statistics and race +0x0D untouched; the race's score object as
    /// for any event), the pause object's +0x21C cleared, then FUN_00357E70: the pause hooks (DAT_00619318 vt+0x10),
    /// FUN_00207CE0, race vt+0xD8(1) and the pause manager's request 0xE (FUN_001A5278 queues it, FUN_001A5340 →
    /// FUN_001A7868 → state 3, the replay). The replay is `start_replay` (X-22).
    fn pause_replay(&mut self) {
        if self.game.career_session && self.career.is_some() {
            let score = self.race_score(3);
            log::info!("pause: replay (career event 3)");
            self.career_call(|c| c.event(3, score));
        }
        self.start_replay();
    }

    /// Request 0xE (`StartReplay`; FUN_00357E70 from Instant Replay's yes, FUN_00357FF8 from Restart Replay and the
    /// `EndReplay` menu's idle restart) → FUN_001A7868 → state 3's enter FUN_001A5918: the race world reloaded
    /// (FUN_001A6798(app, 0)) with the recorded seed (FUN_001BB0B8 → FUN_001BECA0, `Args::replay_seed`), the stream
    /// opened for reading after the load (`replay_loaded`). Here the reload is a whole `Game::load` behind the
    /// restart's loading screen (GU-122).
    fn start_replay(&mut self) {
        self.pause = None;
        let Some(rec) = self.game.replay.take().filter(|r| 0 < r.coder.frames) else {
            log::warn!("replay: no recording");
            return;
        };
        log::info!("replay: request 0xE, {} frames ({} bytes) from seed {}", rec.coder.frames, rec.coder.stream.len(), rec.seeds.seed);
        let mut a = self.args.clone();
        a.replay_seed = Some(rec.seeds);
        self.replay_pending = Some(rec);
        // FUN_001A5918 → FUN_001A6798(app, 0): a race load (type 2).
        self.begin_loading(a, false);
    }

    /// One frame of the replay (app state 3): the replay pad controls (FUN_001BF200, from FUN_001BAFA8 while the race
    /// state is below 7 and no menu is up), then unless paused the frame through the recorder (`Game::run_frame`),
    /// its end conditions (FUN_001BAFA8 / FUN_001BB040 / FUN_003ECB40) and the frame advance's pause
    /// (FUN_001BEE80 → FUN_001BF128).
    fn replay_update(&mut self, pressed: u32, dt: f32) {
        let state = self.game.race.as_ref().map_or(0, |(_, c)| c.state as i32);
        let live = self.game.replay.as_ref().is_some_and(|r| r.coder.playing() && !r.desync);
        let keys = std::mem::take(&mut self.replay_keys);
        if live && 3 < state && state < 7 && !self.game.replay_ended {
            let a = replay::pad_actions(pressed | keys);
            if a.advance {
                // FUN_001BF0A0: DAT_00614541 = 1; paused, FUN_001BF170(1, 0) resumes for the one frame.
                self.replay_advance = true;
                self.replay_paused = false;
            }
            if a.toggle_pause {
                // FUN_001BF0E8: FUN_001BF128 (pause) or FUN_001BF170(0, 0) (resume, no advance).
                if self.replay_paused {
                    self.replay_paused = false;
                    self.replay_advance = false;
                } else {
                    self.replay_paused = true;
                }
            }
            if a.toggle_text
                && let Some(r) = &mut self.game.replay
            {
                r.show_text = !r.show_text;
            }
            if a.change_camera {
                self.game.replay_director_triangle();
            }
        }
        self.input.set_motors([0, 0]);
        if self.replay_paused || self.game.replay_ended {
            if let Some(pause) = self.game.replay_camera_update(true) {
                self.replay_orbit(pause);
            }
            return;
        }
        let sensitivity = self.last_controls.sensitivity;
        let end = self.game.run_frame(Controls { sensitivity, ..Default::default() }, dt);
        if let Some(pause) = self.game.replay_camera_update(false) {
            self.replay_orbit(pause);
        }
        let ended = match end {
            ReplayFrame::Exhausted => {
                log::info!("replay: the stream ended");
                true
            }
            ReplayFrame::Desync => true,
            ReplayFrame::Continue => std::mem::take(&mut self.game.replay_race_end),
        };
        if ended {
            self.end_replay();
        } else if self.replay_advance {
            self.replay_paused = true;
        }
    }

    /// The director's orbit pausing the replay (FUN_0051E4D8 → FUN_001BF128) or resuming it (FUN_0051E4F8 →
    /// FUN_001BF170(0, 0)).
    fn replay_orbit(&mut self, pause: bool) {
        self.replay_paused = pause;
        self.replay_advance = false;
    }

    /// FUN_001BAEC8: R+0x38 set, the `EndReplay` menu opened (FUN_003465D0), request 0xF (`EndReplay` → request 1,
    /// the pause), and the cars' controller bytes given back (the engine's cars keep their input).
    fn end_replay(&mut self) {
        self.game.replay_ended = true;
        self.replay_paused = true;
        self.replay_idle = 0.0;
        self.open_pause();
    }

    /// Leaving for the front end (FUN_001A5B08 → FUN_001BB1B0 → the next App_PostDraw's FUN_001BF068): the buffer goes
    /// back to the streamer and the recording is gone.
    fn discard_replay(&mut self) {
        self.game.replay = None;
        self.game.replaying = false;
        self.game.replay_ended = false;
        self.replay_pending = None;
        self.replay_paused = false;
        self.replay_advance = false;
    }

    /// FUN_0033BAF0's career answers: 0x14 → FUN_00357D68 (the event 4, back to cruising), 0x0C → FUN_00353F38 (the
    /// root's garage state, FUN_004C05C8, then the event 6), each followed by the update and the leave
    /// (`career_next`). Outside career they switch the pause manager (the arcade's roam restart, state 6; the front
    /// end's garage, 0x12), not ported.
    fn career_leave_race(&mut self, act: pause::Action) {
        if !self.game.career_session {
            log::info!("pause message box: {act:?} outside career is not ported yet");
            return;
        }
        if self.career.is_none() {
            return;
        }
        self.pause = None;
        self.career_call(|c| {
            if act == pause::Action::Garage {
                c.root.garage();
                c.event(6, None);
            } else {
                c.event(4, None);
            }
            c.update();
            c.leave();
        });
        self.career_next();
    }

    /// The race Next Race loads (`pause::next_race` over the city's `.loc` / `.locinf`) and the city variant of
    /// its `Time` / `Weather` beside the current scene (kept when that file is missing). Availability is
    /// FUN_004D43B0 over the career's unlocker and (fresh) profile, the `roadtrip` cheat opening every race.
    fn next_race(&self) -> Result<(String, String)> {
        let tune = std::path::PathBuf::from(self.args.tune.as_deref().unwrap_or("../out/assets/tune"));
        let name = self.args.race.as_deref().context("no race")?;
        let (_, path) = load_race(&tune, name)?;
        let (city, list, current) = race_loc(&path)?;
        let current = current.context("the race is not in its city's .loc")?;
        let types: Vec<(usize, i32)> = list
            .iter()
            .map(|r| (race::RACE_TYPES.iter().position(|t| t.eq_ignore_ascii_case(&r.race_type)).unwrap_or(0), r.laps))
            .collect();
        let city_index = career::CITIES.iter().position(|c| c.eq_ignore_ascii_case(&city));
        let available = |r: usize| match (&self.game.career, city_index) {
            (Some((t, u, p)), Some(c)) => career::race_available(u, p, t, c, r, self.game.cheats.unlock),
            _ => true,
        };
        let next = &list[pause::next_race(&types, current, 1, available).context("empty race list")?];
        // The file is found by its name (`load_race`; the shipped race file names are unique), so the `.loc`'s case
        // need not match the folders'.
        let race = next.name.rsplit(['\\', '/']).next().unwrap_or(&next.name).to_string();
        let scene = match (&next.time, &next.weather) {
            (Some(time), Some(weather)) => variant_scene(&self.args.scene, &city, time, weather),
            _ => self.args.scene.clone(),
        };
        Ok((race, scene))
    }

    /// One paused update: the pad's start / up / down / cross edges, the menu clock and the movie with the game's
    /// `_global` values.
    fn update_pause(&mut self, dt: f32) {
        let pad = self.input.pad_buttons();
        let mut pressed = (pad ^ self.menu_prev_pad) & pad;
        self.menu_prev_pad = pad;
        let (cursor, buttons) = self.menu_cursor();
        pressed |= self.take_wheel();
        let clicked = buttons & !self.menu_prev_mouse;
        self.menu_prev_mouse = buttons;
        let moved = cursor != self.menu_cursor_at;
        self.menu_cursor_at = cursor;
        // On the pause list only the left click (cross) and hover are used; a message box or a screen over the list
        // (Options) also takes triangle.
        let boxed = self.pause.as_ref().is_some_and(|p| p.confirm.is_some() || !p.back.is_empty());
        let list = self.pause.as_mut().map(|p| match &mut p.confirm {
            Some(c) => &mut c.menu,
            None => &mut p.menu,
        });
        pressed |= mouse_menu(list, cursor, moved, clicked) & if boxed { 0xA050 } else { 0x40 };
        // The `EndReplay` menu (FUN_0035A8F8): an ended replay restarts after 20 s on the menu without input.
        let on_list = self.pause.as_ref().is_some_and(|p| p.confirm.is_none() && p.back.is_empty() && p.rewards.is_none()) && self.race_ctrl.is_none();
        if self.game.replaying && self.game.replay_ended && on_list && pressed == 0 && !moved {
            self.replay_idle += dt;
            if replay::IDLE_RESTART < self.replay_idle {
                self.replay_idle = 0.0;
                log::info!("replay: idle on EndReplay, restarting");
                self.start_replay();
                return;
            }
        } else {
            self.replay_idle = 0.0;
        }
        if self.race_ctrl.is_some() {
            self.race_ctrl_press(pressed, dt);
        } else {
            self.pause_press(pressed);
        }
        let race_state = self.game.race.as_ref().map_or(0, |(_, c)| c.state as i32);
        if self.pause.as_ref().is_some_and(|p| p.rewards.is_some()) {
            self.rewards_step(dt, pad);
            return;
        }
        if let Some(p) = &mut self.pause {
            p.step(dt, race_state);
        }
    }

    /// MenuRewards' update (FUN_0035E9F8) with pad 0's keys on its movie (the key table, `flash::PAD_KEYS`), then
    /// both movies' steps; past the last page FUN_0035F478 closes it (the deactivation FUN_0035E828 sets the front-end
    /// movie's `transition` 1) and race state 10 follows.
    fn rewards_step(&mut self, dt: f32, pad: u32) {
        let flash_dir = self.game.tune_dir.as_deref().map(|t| { let t = std::path::Path::new(t); t.parent().unwrap_or(t).join("flash") });
        let strings = &self.game.strings;
        let Some(p) = &mut self.pause else { return };
        let Some(r) = &mut p.rewards else { return };
        if let Some(m) = &mut r.movie {
            m.set_pad(pad);
        }
        let text = |id: &str| strings.get(id).to_string();
        let mut done = false;
        match r.screen.update(r.movie.as_mut(), p.player.as_mut(), &text) {
            rewards_screen::Ask::Load(name) => {
                r.movie = flash_dir.as_deref().and_then(|d| load_flash(&d.join(format!("{name}.pck"))));
                if let Some(m) = &mut r.movie {
                    m.set_global("highlightOff", flash::Value::Int(1));
                }
                r.textures.clear();
            }
            rewards_screen::Ask::Appear => pause::queue_sound("UI_SCREEN_APPEAR"),
            rewards_screen::Ask::Done => done = true,
            rewards_screen::Ask::None => {}
        }
        if let Some(m) = &mut r.movie {
            if let Err(e) = m.update(dt) {
                log::warn!("rewards movie: {e:#}");
                r.movie = None;
            }
        }
        if let Some(f) = &mut p.player {
            if let Err(e) = f.update(dt) {
                log::warn!("rewards: front-end movie: {e:#}");
                p.player = None;
            }
        }
        if done {
            if let Some(f) = &mut p.player {
                f.set_global("transition", flash::Value::Int(1));
            }
            self.close_pause();
            self.race_state_10();
        }
    }

}

impl Paused {
    /// MenuPause's activation (FUN_00357858): the list from the race's state, the layout tunes (`ui/ingame/en`),
    /// `pause.swf` with `highlightOff` 0. None without a tune folder.
    fn new(game: &Game, lang: &'static str) -> Option<Paused> {
        let tune = std::path::PathBuf::from(game.tune_dir.as_deref()?);
        // The language's folder, else English (FUN_0041E240; the pause screen's two files are the same in all five).
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(&tune, true, lang, name)).map_err(|e| log::warn!("pause: {e:#}")).unwrap_or_default();
        let style = pause::Style::from_tunes(&load("pausemenulist.ui"), &load("menupause.ui"));
        let (race_type, race_state, race_over) = match &game.race {
            Some((progress, clock)) => (clock.race_type, clock.state as i32, progress.racer.finished.is_some() || game.race_lost),
            None => (0, 0, game.race_lost),
        };
        let context = pause::Context { race_type, race_state, race_over, career: game.career_session, flags: pause::RaceFlags { replay_ready: game.replay_ready, ..Default::default() }, ..Default::default() };
        // In the replay (pause-manager state 3) the menu is FUN_0035A9C0's `Replay` list (FUN_0035A6A0).
        let items = if game.replaying {
            replay::menu_items(&replay::MenuContext { ended: game.replay_ended, career: game.career_session, flags: context.flags, ..Default::default() })
        } else {
            pause::items(&context)
        };
        let menu = pause::PauseMenu::new(style, items);
        let path = tune.parent().unwrap_or(&tune).join("flash").join("pause.pck");
        let player = mc3_assets::overlay::read(&path)
            .map_err(|e| log::warn!("pause {}: {e}", path.display()))
            .ok()
            .and_then(|pack| mc3_assets::flash::FlashPack::parse(pack).and_then(flash::Player::new).map_err(|e| log::warn!("pause: {e:#}")).ok())
            .map(|mut p| {
                p.set_global("showMenus", flash::Value::Int(1));
                p.set_global("system", flash::Value::Str("ps2".into()));
                p.set_global("lang", flash::Value::Str(lang.into()));
                p.set_global("highlightOff", flash::Value::Int(0));
                p
            });
        let heading = game.strings.get(if game.replaying {
            "Replay"
        } else if race_over {
            "RaceOverScreen"
        } else {
            "PauseScreen"
        })
        .to_string();
        Some(Paused { menu, heading, player, textures: std::collections::HashMap::new(), front_end: false, option_screen: 0, help: None, confirm: None, back: Vec::new(), tuner: None, rewards: None })
    }

    /// The main menu (MenuModeSelect, front-end screen 0x14, frontend.md "Main menu"): its items (FUN_00353FC0) in
    /// the list laid out by the front end's `pausemenulist.ui` and `menumodeselect.ui` (`tune/ui/<lang>`, FUN_0041E240
    /// falling back to English), over `bg_main.swf` (background 0 of FUN_00322350's table) with `MenuOptionScreen` 3.
    /// The save game select (MenuSaveGameSelect, screen 0x28, frontend.md "Save game select"): the load list
    /// (FUN_00575F88) of the first five profiles in the list laid out by `pausemenulist.ui` and
    /// `menusavegameselect.ui`, on `bg_savegame.swf` with `MenuOptionScreen` 1, the newest save selected.
    fn save_select(tune: &std::path::Path, lang: &'static str, listed: &[save::Listed]) -> Paused {
        let shown = &listed[..listed.len().min(frontend::SAVE_SLOTS)];
        let infos: Vec<_> = shown.iter().map(|l| frontend::SaveSlotInfo { name: l.save.profile.clone(), percent: l.save.percent, city: l.save.city }).collect();
        let mut p = Paused::front_end_screen(tune, lang, "menusavegameselect.ui", "bg_savegame", frontend::save_select_items(&infos), frontend::SAVE_SELECT_OPTION_SCREEN, None);
        p.menu.selected = frontend::newest_save(&shown.iter().map(|l| l.modified).collect::<Vec<_>>());
        p
    }

    /// The save game select in save mode (FUN_0034FDF0: DAT_006144F5 = 1, screen 0x28 from the game options'
    /// `CM_ManualSave`): the save list (frontend::save_mode_items) on the same screen.
    fn save_mode_select(tune: &std::path::Path, lang: &'static str, listed: &[save::Listed], overwrite: &str) -> Paused {
        let shown = &listed[..listed.len().min(frontend::SAVE_SLOTS)];
        let infos: Vec<_> = shown.iter().map(|l| frontend::SaveSlotInfo { name: l.save.profile.clone(), percent: l.save.percent, city: l.save.city }).collect();
        let mut p = Paused::front_end_screen(tune, lang, "menusavegameselect.ui", "bg_savegame", frontend::save_mode_items(&infos, overwrite), frontend::SAVE_SELECT_OPTION_SCREEN, None);
        p.menu.selected = frontend::newest_save(&shown.iter().map(|l| l.modified).collect::<Vec<_>>());
        p
    }

    fn main_menu(tune: &std::path::Path, lang: &'static str, context: &frontend::MainMenuContext) -> Paused {
        Paused::front_end_screen(tune, lang, "menumodeselect.ui", "bg_main", frontend::main_menu_items(context), frontend::MAIN_MENU_OPTION_SCREEN, None)
    }

    /// MenuGeneral (screen 7) in the front end: its links on `bg_options` with the heading `CM_Options` (the PAL
    /// disc's language entry included).
    fn options(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings) -> Paused {
        let mut p = Paused::front_end_screen(tune, lang, "menugeneral.ui", "bg_options", frontend::options_items(true), frontend::OPTIONS_OPTION_SCREEN, Some(strings.get("CM_Options")));
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        p
    }

    /// MenuCheats (screen 0x32, FUN_00349F40, vtable 0x628B98) in the front end: no lines (FUN_0034AA10, list title
    /// `Cheat Codes`) on `bg_options` with `MenuOptionScreen` 5, `KeyboardShown` 1 (the update repeats it), the
    /// heading `CM_Cheat_Codes` and `txtR2Prompt` = `Cheat_R2Prompt` (the activation FUN_0034A130). Its message box
    /// (+0x120, the text widget `Help`, FUN_00424CF8) is placed by the constructor at (80, 165), 360 × 600, scale 1.2,
    /// alignment 0 (centred; vt+0xC4 sets +0xC8), hidden; the screen's tune (MenuSimple's FUN_003810A0) does not tune it.
    fn cheat_codes(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings) -> Paused {
        let mut p = Paused::front_end_screen(tune, lang, "menucheats.ui", "bg_options", Vec::new(), frontend::CHEATS_OPTION_SCREEN, Some(strings.get("CM_Cheat_Codes")));
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
            player.set_global("KeyboardShown", flash::Value::Int(1));
            player.set_global("txtR2Prompt", flash::Value::Str(strings.get("Cheat_R2Prompt").to_string()));
        }
        p.help = Some((frontend::CHEATS_MESSAGE, None));
        p
    }

    /// MenuNickname (screen 0x3E, from MenuCareer's `KB_EnterNickname`) on the career's `bg_career` (the link
    /// FUN_00346A00 keeps it) with `MenuOptionScreen` 5 and the heading `CM_Nickname` (the activation FUN_003572F8).
    fn nickname(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings) -> Paused {
        Paused::front_end_screen(tune, lang, "menunickname.ui", "bg_career", Vec::new(), frontend::NICKNAME_OPTION_SCREEN, Some(strings.get("CM_Nickname")))
    }

    /// MenuCtrlConfig (screen 0x0C) on `bg_options`: its list is `ControllerConfigList` (`controllerconfiglist.ui`:
    /// column 1 the label from the list's x + `Column_0.Width`, column 3 the binding after `Column_1.Width` +
    /// `Column_2.Width`) placed by `menuctrlconfig.ui` (the tune FUN_00383C38), the
    /// heading `Configure`.
    fn ctrl_config(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings) -> Paused {
        let mut p = Paused::front_end_screen(tune, lang, "menuctrlconfig.ui", "bg_options", Vec::new(), frontend::CTRL_CONFIG_OPTION_SCREEN, Some(strings.get("Configure")));
        p.menu = Paused::ctrl_config_menu(tune, false, lang);
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        p
    }

    /// MenuCtrlConfig's list: `ControllerConfigList` placed by `menuctrlconfig.ui` (front end or ingame folder).
    fn ctrl_config_menu(tune: &std::path::Path, in_race: bool, lang: &'static str) -> pause::PauseMenu {
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(tune, in_race, lang, name)).map_err(|e| log::warn!("controller config: {e:#}")).unwrap_or_default();
        let list = load("controllerconfiglist.ui");
        let mut style = pause::Style::from_tunes(&list, &load("menuctrlconfig.ui"));
        let col = |n: u8| list.f32(&format!("Column_{n}.Width"), 0.0);
        style.x += col(0);
        style.width = col(1);
        style.align = list.f32("Column_1.AlignmentH", 1.0) as i32;
        let mut menu = pause::PauseMenu::new(style, Vec::new());
        menu.value_x = col(1) + col(2);
        menu
    }

    /// MenuCredits (screen 0x42, `mcMenuCredits`, vtable 0x628DB8 on MenuSimple) in the front end: no lines (the items
    /// FUN_0034B0E0 only set the list's mode 1), `MenuOptionScreen` 4 (the activation FUN_0034AE98, no heading), and
    /// each update while the screen is 0x42 (FUN_0034AF58) `system` `ps2`, `lang` (the language's code,
    /// FUN_002BDCB8), `video` `pal` (the PAL byte DAT_0061C4A4, set on this disc; `ntsc` without) and, while the pause
    /// request flag front end +0x21E is clear (always in the front end), `Showcredits` 1: `bg_options` rolls the
    /// credits. The deactivation FUN_0034AF20 sets `Showcredits` 0; triangle goes back (MenuSimple's events).
    fn credits(tune: &std::path::Path, lang: &'static str) -> Paused {
        let mut p = Paused::front_end_screen(tune, lang, "menucredits.ui", "bg_options", Vec::new(), frontend::CREDITS_OPTION_SCREEN, None);
        if let Some(player) = &mut p.player {
            player.set_global("video", flash::Value::Str("pal".into()));
            player.set_global("Showcredits", flash::Value::Int(1));
        }
        p
    }

    /// MenuLanguage (screen 0x3B, `MenuLanguage`) in the front end: the five languages (FUN_00353940) on
    /// `bg_options` with `MenuOptionScreen` 6, `ShowPrompt` 1 and the heading `LanguageScreen` (FUN_00353658 /
    /// FUN_003537E0).
    fn language_select(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings) -> Paused {
        let mut p = Paused::front_end_screen(tune, lang, "menulanguage.ui", "bg_options", frontend::language_items(), frontend::LANGUAGE_OPTION_SCREEN, Some(strings.get("LanguageScreen")));
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
            player.set_global("ShowPrompt", flash::Value::Int(1));
        }
        p
    }

    /// MenuCamera (screen 0x3C, `MenuCamera`) in the front end: its lines (FUN_00348890) from the settings on
    /// `bg_options` with `MenuOptionScreen` 4 and the heading `CameraScreen` (the activation FUN_00348398).
    fn camera_options(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings, s: &settings::Settings) -> Paused {
        let items = frontend::camera_items(s.default_camera, s.cinematic_camera, s.hill_camera, s.camera_shake);
        let mut p = Paused::front_end_screen(tune, lang, "menucamera.ui", "bg_options", items, frontend::CAMERA_OPTION_SCREEN, Some(strings.get("CameraScreen")));
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        p
    }

    /// MenuGameOptions (screen 0x41, vtable 0x629418) in the front end: its lines (FUN_0034FF80) from the settings on
    /// `bg_options` with `MenuOptionScreen` 1 and the heading `CM_GameOptions` (the activation FUN_0034FBA8).
    fn game_options(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings, s: &settings::Settings, autosave: bool) -> Paused {
        let items = frontend::game_option_items(strings, s.steering_sensitivity.clamp(-10, 10), s.subtitles(), s.vibration, autosave);
        let mut p = Paused::front_end_screen(tune, lang, "menugameoptions.ui", "bg_options", items, frontend::GAME_OPTION_SCREEN, Some(strings.get("CM_GameOptions")));
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        p
    }

    /// The PC options screen (a port addition, frontend::pc_options_items): MenuGameOptions' layout and movie
    /// (`menugameoptions.ui`, `bg_options`, `MenuOptionScreen` 1), heading `PC OPTIONS`.
    fn pc_options(tune: &std::path::Path, lang: &'static str, s: &settings::Settings) -> Paused {
        let mut p = Paused::front_end_screen(tune, lang, "menugameoptions.ui", "bg_options", frontend::pc_options_items(s), frontend::GAME_OPTION_SCREEN, Some("PC OPTIONS"));
        // Eight rows at a time (the options screen's nine reach the button prompts), the list scrolling with the
        // selection (`PauseMenu::visible`).
        p.menu.style.bbox = p.menu.style.row * 8.0 - 6.0;
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        p
    }

    /// MenuHud (screen 8, `MenuHud`) in the front end: its arrow, mirror, mini map rotation and icon transparency
    /// lines (FUN_003524D8) from the settings on `bg_options` with `MenuOptionScreen` 4 and the heading `HudOptions`
    /// (the activation FUN_00352948).
    fn hud_options(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings, s: &settings::Settings) -> Paused {
        let items = frontend::hud_items(s.hud_arrow_index(), s.rear_mirror, s.minimap_rotation, s.icon_transparency);
        let mut p = Paused::front_end_screen(tune, lang, "menuhud.ui", "bg_options", items, frontend::HUD_OPTION_SCREEN, Some(strings.get("HudOptions")));
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        p
    }

    /// MenuAudio (screen 9, constructor FUN_00383E68, vtable 0x62C0D8) in the front end: its volume and sound mode
    /// lines (FUN_00384390) from the settings on `bg_options` with `MenuOptionScreen` 4 and the heading
    /// `AudioOptions` (the activation FUN_00384810).
    fn audio_options(tune: &std::path::Path, lang: &'static str, strings: &strings::Strings, settings: &settings::Settings) -> Paused {
        let mut p = Paused::front_end_screen(tune, lang, "menuaudio.ui", "bg_options", frontend::audio_items(settings.game_volumes, settings.sound_mode_index()), frontend::AUDIO_OPTION_SCREEN, Some(strings.get("AudioOptions")));
        if let Some(player) = &mut p.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        p
    }

    /// A front-end screen on the MenuSimple list: the items laid out by the front end's `pausemenulist.ui` and the
    /// screen's `.ui`, over a background movie with its `MenuOptionScreen` and heading (FUN_00346FD8's `title`).
    fn front_end_screen(tune: &std::path::Path, lang: &'static str, ui: &str, movie: &str, items: Vec<pause::Item>, option_screen: i32, title: Option<&str>) -> Paused {
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(tune, false, lang, name)).map_err(|e| log::warn!("front end: {e:#}")).unwrap_or_default();
        let style = pause::Style::from_tunes(&load("pausemenulist.ui"), &load(ui));
        let menu = pause::PauseMenu::new(style, items);
        let path = tune.parent().unwrap_or(tune).join("flash").join(format!("{movie}.pck"));
        let player = mc3_assets::overlay::read(&path)
            .map_err(|e| log::warn!("main menu {}: {e}", path.display()))
            .ok()
            .and_then(|pack| mc3_assets::flash::FlashPack::parse(pack).and_then(flash::Player::new).map_err(|e| log::warn!("main menu: {e:#}")).ok())
            .map(|mut p| {
                p.set_global("system", flash::Value::Str("ps2".into()));
                p.set_global("lang", flash::Value::Str(lang.into()));
                p.set_global("MenuOptionScreen", flash::Value::Int(option_screen));
                if let Some(t) = title {
                    p.set_global("title", flash::Value::Str(t.into()));
                }
                p
            });
        Paused { menu, heading: String::new(), player, textures: std::collections::HashMap::new(), front_end: true, option_screen, help: None, confirm: None, back: Vec::new(), tuner: None, rewards: None }
    }

    /// One menu step: the clock, then the movie with the game's `_global` values.
    /// The pause's Options (FUN_00339D58(7)) in a race: MenuGeneral over the pause list (kept for back), laid out by
    /// the ingame `pausemenulist.ui` and `menugeneral.ui`, with its in-race items and the heading `OptionsScreen`.
    fn open_race_options(&mut self, game: &Game, lang: &'static str) {
        let Some(tune) = game.tune_dir.as_deref() else { return };
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(std::path::Path::new(tune), true, lang, name)).map_err(|e| log::warn!("options: {e:#}")).unwrap_or_default();
        let style = pause::Style::from_tunes(&load("pausemenulist.ui"), &load("menugeneral.ui"));
        let (racing, over) = game.race.as_ref().map_or((false, false), |(p, c)| (c.state == 4, p.racer.finished.is_some()));
        let hydraulics = game.car.as_ref().and_then(|c| c.hydraulics.as_ref()).is_some_and(|h| h.on);
        let mut menu = pause::PauseMenu::new(style, frontend::race_options_items(racing && !over, !hydraulics));
        menu.select_first();
        self.push_menu(menu, game.strings.get("OptionsScreen").to_string());
    }

    /// A screen over the pause list (kept for back), laid out by the ingame `pausemenulist.ui` and its `.ui`.
    fn push_race_screen(&mut self, tune: &std::path::Path, lang: &'static str, ui: &str, items: Vec<pause::Item>, heading: String) {
        let load = |name: &str| mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(tune, true, lang, name)).map_err(|e| log::warn!("options: {e:#}")).unwrap_or_default();
        let style = pause::Style::from_tunes(&load("pausemenulist.ui"), &load(ui));
        let mut menu = pause::PauseMenu::new(style, items);
        menu.select_first();
        self.push_menu(menu, heading);
    }

    fn push_menu(&mut self, menu: pause::PauseMenu, heading: String) {
        let under = std::mem::replace(&mut self.menu, menu);
        let under_heading = std::mem::replace(&mut self.heading, heading);
        self.back.push((under, under_heading));
        log::info!("pause: {} {:?}", self.heading, self.menu.items.iter().map(|i| i.label.to_string()).collect::<Vec<_>>());
    }

    /// MenuConfirm's activation (FUN_0034AAF0 → FUN_0033B580): the message box opens with `question`.
    fn open_confirm(&mut self, tune: &std::path::Path, lang: &'static str, action: pause::Action, question: &'static str) {
        self.open_confirm_with(tune, lang, action, question, 0, frontend::confirm_items());
    }

    /// FUN_00365E68 with the background whose FeView record styles the box and the buttons the mask gives.
    fn open_confirm_with(&mut self, tune: &std::path::Path, lang: &'static str, action: pause::Action, question: &'static str, background: usize, (items, selected): (Vec<pause::Item>, usize)) {
        // In a race the front end is built on `tune/ui/ingame` and no background switch applies a FeView record.
        let in_race = !self.front_end;
        let ui = mc3_assets::tune::Tune::load(mc3_assets::tune::ui_path(tune, in_race, lang, "reset_confirmation.ui")).map_err(|e| log::warn!("message box: {e:#}")).unwrap_or_default();
        let mut look = frontend::ConfirmLook::from_ui(&ui);
        if !in_race {
            // The main menu's background is 0 (`bg_main.swf`), whose switch applied FeView's `MsgBoxMainMenu`.
            let feview = tune.join("ui").join("en").join("feview.mc3feview");
            let feview = mc3_assets::tune::Tune::load(feview).map_err(|e| log::warn!("message box: {e:#}")).unwrap_or_default();
            look.apply_record(&feview, background);
        }
        let mut menu = pause::PauseMenu::new(look.list, items);
        menu.selected = selected;
        menu.message_box = !in_race;
        self.confirm = Some(Confirm { action, question, look, menu, in_race });
    }

    fn step(&mut self, dt: f32, race_state: i32) {
        self.menu.step(dt);
        if let Some(c) = &mut self.confirm {
            c.menu.step(dt);
        }
        if let Some(player) = &mut self.player {
            if self.front_end {
                let globals = match &self.confirm {
                    Some(c) => c.menu.frontend_globals(),
                    None => self.menu.frontend_globals(),
                };
                for (k, v) in globals {
                    player.set_global(k, v);
                }
                if player.get_global("MenuOptionScreen").int() != self.option_screen {
                    player.set_global("MenuOptionScreen", flash::Value::Int(self.option_screen));
                }
                if let Err(e) = player.update(dt) {
                    log::warn!("front-end movie: {e:#}");
                    self.player = None;
                }
                return;
            }
            let globals = match &self.confirm {
                // MenuConfirm over the pause: the box list's colours, line height and selection (its own feed stops
                // after `menuLineHeight` on screen 6, FUN_0033F6D8), then the box's geometry (FUN_003657D0).
                Some(c) => {
                    let mut g: Vec<_> = c.menu.globals(race_state).into_iter().filter(|(k, _)| !matches!(*k, "highlightOffsetY" | "offSetX" | "targetMenuWidth" | "offSetY" | "targetMenuHeight")).collect();
                    g.extend(c.look.race_globals());
                    g
                }
                None => self.menu.globals(race_state),
            };
            for (k, v) in globals {
                player.set_global(k, v);
            }
            player.set_global("sectionName", flash::Value::Str(self.heading.clone()));
            if let Some(t) = &self.tuner {
                let (on, ons, vals, val) = t.globals(self.menu.selected);
                player.set_global("sliderOn", flash::Value::Int(on));
                for i in 0..3 {
                    player.set_global_elem("sliderOns", i, flash::Value::Int(ons[i]));
                    player.set_global_elem("sliderVals", i, flash::Value::Int(vals[i]));
                }
                if let Some(v) = val {
                    player.set_global("sliderVal", flash::Value::Int(v));
                }
            }
            if let Err(e) = player.update(dt) {
                log::warn!("pause movie: {e:#}");
                self.player = None;
            }
        }
    }
}

/// The pause rows as sprites over a w x h target: FUN_002BC8A0 per row in the text column (frame pixels, 512x448,
/// scaled to the target), a squeezed row left-aligned at the column (its width is the column's).
/// Where a full-frame 2D layer (the HUD frame, the Flash movies) goes in a `w` x `h` window (`hud_aspect`, PC-01).
/// The list the front end draws with its rows, in draw_title's order (a confirm's list over its screen): the one the
/// mouse points into.
fn title_menu(t: &mut Title) -> Option<&mut pause::PauseMenu> {
    fn rows(p: &mut Paused, shown: bool) -> Option<&mut pause::PauseMenu> {
        match (&mut p.confirm, &p.help) {
            (Some(c), _) => Some(&mut c.menu),
            (None, Some((_, Some(_)))) => None,
            _ => shown.then_some(&mut p.menu),
        }
    }
    let kb = t.kb.is_none();
    if t.saves.is_some() && (t.menu.is_none() || t.save_mode) {
        rows(t.saves.as_mut()?, kb)
    } else if let Some(a) = &mut t.arcade {
        rows(&mut a.screen, true)
    } else if let Some(c) = &mut t.career {
        match &mut c.stats {
            Some(s) => {
                let shown = s.state != 1;
                rows(&mut s.screen, shown)
            }
            None if t.options_link.is_none() => rows(&mut c.screen, true),
            None => rows(t.options_link.as_mut()?, kb),
        }
    } else if let Some(o) = &mut t.options_link {
        rows(o, kb)
    } else if let Some(o) = &mut t.options {
        rows(o, true)
    } else {
        rows(t.menu.as_mut()?, true)
    }
}

/// The mouse on a menu list (a port addition, U-09): moving over a row selects it; a left click on a row is cross
/// (0x40), on a value row left / right (0x8000 / 0x2000) by the half clicked (`PauseMenu::click_side`), and a right
/// click anywhere triangle (0x10). Returns the pad bits to add.
fn mouse_menu(menu: Option<&mut pause::PauseMenu>, cursor: Option<(f32, f32)>, moved: bool, clicked: u32) -> u32 {
    let mut bits = if clicked & 2 != 0 { 0x10 } else { 0 };
    if let (Some((fx, fy)), Some(m)) = (cursor, menu) {
        if let Some(i) = m.row_at(fx, fy) {
            if moved || clicked & 1 != 0 {
                m.select(i);
            }
            if clicked & 1 != 0 {
                bits |= match m.click_side(i, fx) {
                    -1 => 0x8000,
                    1 => 0x2000,
                    _ => 0x40,
                };
            }
        }
    }
    bits
}

/// One `--input-script` event.
#[derive(Clone, Debug)]
enum ScriptEvent {
    /// `key:<KeyCode name>`: a press, then its release.
    Key(KeyCode, bool),
    /// `text:<chars>`: typed characters (the name keyboard).
    Text(String),
    /// `click:left|right|middle`: a mouse button press, then its release.
    Button(u32, bool),
    /// `move:x,y`: the cursor at the window fraction (x, y).
    Move(f32, f32),
    /// `row:i[:l|r]`: the cursor over row i of the top list (its left / right half for a value row).
    Row(usize, i32),
    /// `pad:<button>[:secs]`: pad 0's button (`cross`, `circle`, `square`, `triangle`, `start`, `select`, `up`,
    /// `down`, `left`, `right`, `l1`, `r1`, `l2`, `r2`, `l3`, `r3`; the pad word bits) held, released after `secs`
    /// (default 0.1).
    Pad(u32, bool),
    /// `wheel:lines`: the mouse wheel turned (positive away from the user).
    Wheel(f32),
    /// `log`: the top list's selection and rows to the log.
    Log,
    /// `cruise:<city>`: (a port test hook) the career loaded and its cruise (root state 3) started in the city
    /// directly, without the career's own state.
    Cruise(i32),
    /// `win`: (a port test hook) the race ends with the player won: race state 6 (FUN_003F4D10's every local player
    /// finished) with the won flag, as a first-place finish leaves them.
    Win,
    /// `continue:<city>`: (a port test hook) MenuCareer's Continue in the city (`career_continue`).
    Continue(i32),
    /// `tp:x,y,z,heading`: (a port test hook) the console's teleport (heading in degrees).
    Teleport(Vec3, f32),
    /// `quit`.
    Quit,
}

/// `secs:action[:arg]` entries separated by `;`; key and click entries add their release 0.1 s later.
fn parse_input_script(text: &str) -> anyhow::Result<Vec<(f32, ScriptEvent)>> {
    let mut out = Vec::new();
    for entry in text.split(';').map(str::trim).filter(|e| !e.is_empty()) {
        let mut parts = entry.splitn(3, ':');
        let t: f32 = parts.next().unwrap_or("").parse().map_err(|_| anyhow::anyhow!("input script: bad time in {entry:?}"))?;
        let action = parts.next().unwrap_or("");
        let arg = parts.next().unwrap_or("");
        match action {
            // `hold`: pressed and left down.
            "key" | "hold" => {
                let k = controlmap::key_by_name(arg).or_else(|| matches!(arg, "Escape" | "Delete" | "Enter").then(|| match arg {
                    "Escape" => KeyCode::Escape,
                    "Delete" => KeyCode::Delete,
                    _ => KeyCode::Enter,
                }));
                let k = k.ok_or_else(|| anyhow::anyhow!("input script: unknown key {arg:?}"))?;
                out.push((t, ScriptEvent::Key(k, true)));
                if action == "key" {
                    out.push((t + 0.1, ScriptEvent::Key(k, false)));
                }
            }
            "text" => out.push((t, ScriptEvent::Text(arg.to_string()))),
            "click" => {
                let bit = match arg {
                    "left" | "" => 1,
                    "right" => 2,
                    "middle" => 4,
                    _ => anyhow::bail!("input script: unknown button {arg:?}"),
                };
                out.push((t, ScriptEvent::Button(bit, true)));
                out.push((t + 0.1, ScriptEvent::Button(bit, false)));
            }
            "move" => {
                let (x, y) = arg.split_once(',').ok_or_else(|| anyhow::anyhow!("input script: move needs x,y"))?;
                out.push((t, ScriptEvent::Move(x.trim().parse()?, y.trim().parse()?)));
            }
            "row" => {
                let (i, side) = arg.split_once(':').unwrap_or((arg, ""));
                let side = match side {
                    "l" => -1,
                    "r" => 1,
                    _ => 0,
                };
                out.push((t, ScriptEvent::Row(i.parse()?, side)));
            }
            "wheel" => out.push((t, ScriptEvent::Wheel(arg.parse()?))),
            "pad" => {
                let (name, hold) = arg.split_once(':').unwrap_or((arg, "0.1"));
                let bit = match name {
                    "l2" => 1,
                    "r2" => 2,
                    "l1" => 4,
                    "r1" => 8,
                    "triangle" => 0x10,
                    "circle" => 0x20,
                    "cross" => 0x40,
                    "square" => 0x80,
                    "select" => 0x100,
                    "l3" => 0x200,
                    "r3" => 0x400,
                    "start" => 0x800,
                    "up" => 0x1000,
                    "right" => 0x2000,
                    "down" => 0x4000,
                    "left" => 0x8000,
                    _ => anyhow::bail!("input script: unknown pad button {name:?}"),
                };
                out.push((t, ScriptEvent::Pad(bit, true)));
                out.push((t + hold.parse::<f32>()?, ScriptEvent::Pad(bit, false)));
            }
            "log" => out.push((t, ScriptEvent::Log)),
            "cruise" => out.push((t, ScriptEvent::Cruise(arg.parse()?))),
            "win" => out.push((t, ScriptEvent::Win)),
            "continue" => out.push((t, ScriptEvent::Continue(arg.parse()?))),
            "tp" => {
                let v: Vec<f32> = arg.split(',').map(|x| x.trim().parse()).collect::<Result<_, _>>()?;
                anyhow::ensure!(v.len() == 4, "input script: tp needs x,y,z,heading");
                out.push((t, ScriptEvent::Teleport(Vec3::new(v[0], v[1], v[2]), v[3])));
            }
            "quit" => out.push((t, ScriptEvent::Quit)),
            _ => anyhow::bail!("input script: unknown action {action:?}"),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(out)
}

/// The game's audio for the scene and car `args` name, with the settings' volumes and music channel.
fn game_audio(args: &Args) -> sound::GameAudio {
    let root = audio_root(args);
    let city = std::path::Path::new(&args.scene).file_stem().and_then(|s| s.to_str()).and_then(|s| s.split('_').next()).map(str::to_string);
    let levels = player_carcfg(args).map(|c| crate::garage::Upgrades::from_carcfg(&c).state).unwrap_or_default();
    let mut audio = sound::GameAudio::new(&root, args.car.as_deref(), city.as_deref(), engine_sound::AudioLevels::from_levels(&levels));
    let st = &args.settings;
    audio.set_user_volumes(st.volume_master, st.volume_music, st.volume_effects);
    audio.set_music_channel(st.music_channel_index());
    audio
}

/// The career's inputs for the speech (`sound::CareerSpeech`): the root's left state, the money and the upgrade cap of
/// the player car's group (FUN_001B9AA0: the unlocker's `PERF` rules for levels 1 / 2). Interim (GU-136): the port
/// keeps no per-car configuration record (C-05), so the config's part-change bits +0xD8 are 0 and its rating +0xDC
/// is the fresh record's 0xFF (FUN_004ADC38), −1 as the signed byte the handlers compare.
fn career_speech(c: &career_root::Career, vehicle: Option<u16>) -> sound::CareerSpeech {
    let group = vehicle.and_then(|v| c.t.vehicle_recs.get(v as usize)).map_or(0, |r| r.group);
    let perf = |level: i32| c.u.is_unlocked(&c.kb.p, career::Kind::Builtin(career::reward::PERF), (group << 16) + level, true);
    sound::CareerSpeech { left_state: c.root.left_state, changed_bits: 0, rating: -1, cap: sound::upgrade_cap(perf(1), perf(2)), money: c.kb.money }
}

fn ui_rect(settings: &settings::Settings, w: f32, h: f32) -> (f32, f32, f32, f32) {
    hud::frame_rect(w, h, settings.hud_aspect.eq_ignore_ascii_case("stretch"))
}

/// A help box's text (FUN_00424F88 → FUN_002BE880): wrapped at the box's right edge and laid out from (x, y) − 0.5
/// (FUN_002BC8A0's pen start) in the box's alignment, white (the text box colour 0x80FFFFFF).
fn help_text(font: &font::Font, b: &frontend::HelpBox, text: &str, (x0, y0, w, h): (f32, f32, f32, f32)) -> Vec<mc3_render::ui::Sprite> {
    let (fx, fy) = (w / hud::FRAME_W, h / hud::FRAME_H);
    let scale = b.scale[0];
    let align = match b.align {
        0 => font::Align::Centre(b.right),
        2 => font::Align::Right(b.right),
        _ => font::Align::Left,
    };
    let mut sprites = Vec::new();
    font.layout_box(&font.wrap(text, scale, b.right), b.x - 0.5, b.y - 0.5, scale, [1.0; 4], align, Some(&mut sprites));
    for s in &mut sprites {
        s.dst[0] = x0 + s.dst[0] * fx;
        s.dst[2] *= fx;
        s.dst[1] = y0 + s.dst[1] * fy;
        s.dst[3] *= fy;
    }
    sprites
}

/// MenuConfirm's message box: the description (FUN_00424F88: the shadow first at its offset, then the text,
/// wrapped in the box) and below it the Yes / No list (FUN_003657D0 moves the list to the description's y + its text
/// height as FUN_0041F3F8 measures it, at the widget scale, GU-88), drawn as the menus' rows.
fn confirm_sprites(font: &font::Font, c: &mut Confirm, strings: &strings::Strings, rect: (f32, f32, f32, f32)) -> Vec<mc3_render::ui::Sprite> {
    let (x0, y0, w, h) = rect;
    let (fx, fy) = (w / hud::FRAME_W, h / hud::FRAME_H);
    let b = &c.look.desc;
    let scale = b.scale[0];
    let align = match b.align {
        0 => font::Align::Centre(b.right),
        2 => font::Align::Right(b.right),
        _ => font::Align::Left,
    };
    let text = font.wrap(strings.get(c.question), scale, b.right);
    let mut sprites = Vec::new();
    if let Some((off, color)) = c.look.shadow {
        font.layout_box(&text, b.x - 0.5 + off[0], b.y - 0.5 + off[1], scale, color, align, Some(&mut sprites));
    }
    let (_, text_h) = font.layout_box(&text, b.x - 0.5, b.y - 0.5, scale, c.look.color, align, Some(&mut sprites));
    for s in &mut sprites {
        s.dst[0] = x0 + s.dst[0] * fx;
        s.dst[2] *= fx;
        s.dst[1] = y0 + s.dst[1] * fy;
        s.dst[3] *= fy;
    }
    // FUN_003657D0 puts the list under the text only in the front end (app state 7).
    if !c.in_race {
        c.menu.style.y = b.y + text_h;
    }
    sprites.extend(pause_text(font, &c.menu, strings, rect));
    sprites
}

fn pause_text(font: &font::Font, menu: &pause::PauseMenu, strings: &strings::Strings, (x0, y0, w, h): (f32, f32, f32, f32)) -> Vec<mc3_render::ui::Sprite> {
    let (fx, fy) = (w / hud::FRAME_W, h / hud::FRAME_H);
    let style = menu.style;
    let mut sprites = Vec::new();
    // A `a|b` label is two strings joined by a space (`%s %s`, as FUN_0034BC10's opponent car); a `key%v` part is
    // the string with `v` in its `%s` (as FUN_0034CD68's `RO_Lap_Limit`).
    // `v` may be `a~b` parts, each a number or a string id, joined by a space (`%d %s`, as RO_Time_Limit's minutes);
    // it fills the string's first `%s` or `%d`. A `=text` part is the text itself (a garage slot's profile name).
    let value = |v: &str| v.split('~').map(|p| if p.parse::<i32>().is_ok() { p.to_string() } else { strings.get(p).to_string() }).collect::<Vec<_>>().join(" ");
    let fill = |t: &str, v: &str| match [t.find("%s"), t.find("%d")].into_iter().flatten().min() {
        Some(i) => format!("{}{}{}", &t[..i], v, &t[i + 2..]),
        None => t.to_string(),
    };
    let part = |k: &str| match k.split_once('%') {
        _ if k.starts_with('=') => k[1..].to_string(),
        Some((k, v)) => fill(strings.get(k), &value(v)),
        None => strings.get(k).to_string(),
    };
    // A two-column label (`label TAB binding`, the controller screen's) keeps its columns apart: each is looked up,
    // the second drawn left-aligned (`Column_3.AlignmentH` 1) at `value_x` past the first.
    let label = |id: &str| id.split(pause::TAB).map(|c| if c.is_empty() { String::new() } else { c.split('|').map(part).collect::<Vec<_>>().join(" ") }).collect::<Vec<_>>().join(&pause::TAB.to_string());
    for r in menu.rows(label, |t, z| font.line_width(t, z)) {
        let (text, column) = match r.text.split_once(pause::TAB) {
            Some((a, b)) => (a.to_string(), Some(b.to_string())),
            None => (r.text.clone(), None),
        };
        if !menu.columns.is_empty() {
            for (part, &(cx, cw, ca)) in r.text.split(pause::TAB).skip(1).zip(&menu.columns) {
                let align = match ca {
                    0 => font::Align::Centre(cw),
                    2 => font::Align::Right(cw),
                    _ => font::Align::Left,
                };
                let start = sprites.len();
                font.layout_box(part, 0.0, r.y, r.zoom_y, r.color, align, Some(&mut sprites));
                for s in &mut sprites[start..] {
                    s.dst[0] = x0 + (r.x + cx + s.dst[0]) * fx;
                    s.dst[2] *= fx;
                    s.dst[1] = y0 + s.dst[1] * fy;
                    s.dst[3] *= fy;
                }
            }
        } else if let Some(c) = column.filter(|c| !c.is_empty()) {
            let start = sprites.len();
            font.layout_box(&c, 0.0, r.y, r.zoom_y, r.color, font::Align::Left, Some(&mut sprites));
            for s in &mut sprites[start..] {
                s.dst[0] = x0 + (r.x + menu.value_x + s.dst[0]) * fx;
                s.dst[2] *= fx;
                s.dst[1] = y0 + s.dst[1] * fy;
                s.dst[3] *= fy;
            }
        }
        let r = pause::Row { text, ..r };
        let start = sprites.len();
        let squeeze = r.zoom_x / r.zoom_y;
        let align = if squeeze < 1.0 {
            font::Align::Left
        } else {
            match style.align {
                0 => font::Align::Centre(style.width),
                2 => font::Align::Right(style.width),
                _ => font::Align::Left,
            }
        };
        font.layout_box(&r.text, 0.0, r.y, r.zoom_y, r.color, align, Some(&mut sprites));
        for s in &mut sprites[start..] {
            s.dst[0] = x0 + (r.x + s.dst[0] * squeeze) * fx;
            s.dst[2] *= squeeze * fx;
            s.dst[1] = y0 + s.dst[1] * fy;
            s.dst[3] *= fy;
        }
    }
    if let Some((c0, c1)) = menu.clip() {
        clip_sprites_y(&mut sprites, y0 + c0 * fy, y0 + c1 * fy);
    }
    sprites
}

/// Cuts axis-aligned sprites to the rows y0..y1 (the list draw's scissor, FUN_00530F30), their v range with them;
/// sprites wholly outside are dropped.
fn clip_sprites_y(sprites: &mut Vec<mc3_render::ui::Sprite>, y0: f32, y1: f32) {
    sprites.retain_mut(|s| {
        if s.corners.is_some() || s.dst[3] <= 0.0 {
            return true;
        }
        let (top, bottom) = (s.dst[1], s.dst[1] + s.dst[3]);
        let (a, b) = (top.max(y0), bottom.min(y1));
        if b <= a {
            return false;
        }
        let (v0, v1) = (s.uv[1], s.uv[3]);
        let dv = (v1 - v0) / s.dst[3];
        s.uv[1] = v0 + (a - top) * dv;
        s.uv[3] = v0 + (b - top) * dv;
        s.dst[1] = a;
        s.dst[3] = b - a;
        true
    });
}

struct App {
    args: Args,
    game: Game,
    loading: Option<Loading>,
    /// A free-roam variant switch's scene loading on a worker thread (the W-01 hotkeys; port-only), applied when it
    /// arrives (`poll_switch`).
    pending_switch: Option<(std::sync::mpsc::Receiver<Result<Option<Scene>>>, (String, String, String), Instant)>,
    input: input::Input,
    gfx: Option<Gfx>,
    keys: HashSet<KeyCode>,
    looking: bool,
    last: Instant,
    title_timer: f32,
    /// F3 debug overlay (E-09) and the smoothed frame rate it shows.
    overlay: bool,
    fps: f32,
    /// Debug console (E-09, backquote).
    console: console::Console,
    sound: Option<sound::GameAudio>,
    last_controls: Controls,
    /// Movies still to play, and the one playing (K-04).
    movie_queue: std::collections::VecDeque<String>,
    title: Option<Title>,
    movie: Option<Playing>,
    /// Pad word last update and the keyboard's share of the skip input (FUN_00364A90).
    movie_prev_pad: u32,
    /// The title's exit (triangle there): the event loop ends at its next wait.
    quit: bool,
    /// Mouse-wheel lines not yet turned into menu steps (`App::take_wheel`).
    wheel: f32,
    /// When the app started (`--input-script` times).
    script_start: Instant,
    /// The front end's music list is up (music events 2 / 3, FUN_001BE628 / FUN_001BE9A0).
    fe_music: bool,
    movie_keys: movie::SkipInput,
    /// The in-race pause menu while paused (G-09), its font (`smallspace`) and last update's pad word.
    pause: Option<Paused>,
    /// After unpausing, the pause screen's movie and the time left before the screen deactivates.
    pause_closing: Option<(Paused, f32)>,
    pause_font: Option<font::Font>,
    /// Characters typed while the name keyboard is up (its typed-character path, keyboard::Keyboard::typed).
    typed: Vec<char>,
    menu_prev_pad: u32,
    /// The mouse buttons and frame-pixel cursor at the last pause update (U-09).
    menu_prev_mouse: u32,
    menu_cursor_at: Option<(f32, f32)>,
    /// MenuCtrlConfig over the pause (the in-race Options' `CM_Controller_Config`).
    race_ctrl: Option<CtrlConfig>,
    /// The career root DAT_00619E00 (G-04), kept across the reloads its races and cruises make.
    career: Option<career_root::Career>,
    /// A movie the career root asked for is queued or playing (its end goes to `Career::movie_done`).
    /// DAT_00617AEC: the career was entered from MenuCareer's Tokyo branch (the menu's heading and city on return).
    career_tokyo: bool,
    career_movie: bool,
    /// The next load is the career's (`Game::career_session`).
    career_session: bool,
    /// The replay (X-22): DAT_00614540 (paused by Cross, frame advance or its end) and DAT_00614541 (a frame advance
    /// pending), the recording waiting for the replay's reload, the `EndReplay` menu's idle time (front end +0x140)
    /// and the keyboard's replay presses (as pad bits) since the last frame.
    replay_paused: bool,
    replay_advance: bool,
    replay_pending: Option<Box<replay::Recorder>>,
    replay_idle: f32,
    replay_keys: u32,
}

/// The pause menu on screen: the item list and the `pause.swf` background.
struct Paused {
    menu: pause::PauseMenu,
    /// The heading MenuPause's draw (FUN_00357C90 → FUN_00346FD8) writes to the movie's `_global.sectionName` each
    /// frame: `PauseScreen`, or `RaceOverScreen` once the race is over (front end +0xE9); `pause.swf` copies it into
    /// `_root.box.slot.text`.
    heading: String,
    player: Option<flash::Player>,
    textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
    /// A front-end screen (pause state 7): the list feeds the front-end movie (`PauseMenu::frontend_globals`).
    front_end: bool,
    /// The front-end movie's `MenuOptionScreen` the screen keeps (3 for the main menu, 1 for arcade).
    option_screen: i32,
    /// The screen's help box and, while it is shown, its string id: the list is hidden and the movie's `showbar` is
    /// 0 (FUN_0033CF40; FUN_0033D0C8 puts both back).
    help: Option<(frontend::HelpBox, Option<String>)>,
    /// MenuConfirm's message box over the screen (screen 6), with the action that asked.
    confirm: Option<Confirm>,
    /// The screens under this one in a race (the pause list under MenuGeneral): each list and heading, restored by
    /// back (MenuSimple's triangle, FUN_003802C0 → FUN_0033A270(0)).
    back: Vec<(pause::PauseMenu, String)>,
    /// MenuIGTune's state while the tuner is the screen (its slider globals each update).
    tuner: Option<frontend::IgTune>,
    /// MenuRewards (screen 4) is the screen: its state and movie (+0x120) over the front-end movie.
    rewards: Option<Box<RewardsUp>>,
}

/// MenuRewards' state, its movie and the movie's textures.
struct RewardsUp {
    screen: rewards_screen::Screen,
    movie: Option<flash::Player>,
    textures: std::collections::HashMap<flash::TextureKey, mc3_render::ui::UiTexture>,
}

/// MenuConfirm (screen 6): the front end's message box with its question and Yes / No list (`frontend::ConfirmLook`).
struct Confirm {
    action: pause::Action,
    question: &'static str,
    look: frontend::ConfirmLook,
    menu: pause::PauseMenu,
    /// Over the race's pause (not the front end): the ingame tune, the list left where it is, the box's own feed.
    in_race: bool,
}

/// The movie on screen: its frames, the texture they are uploaded to, the clock and the soundtrack voice.
struct Playing {
    file: movie::MovieFile,
    texture: mc3_render::ui::UiTexture,
    start: Instant,
    shown: Option<usize>,
    voice: Option<mc3_audio::VoiceId>,
    /// The name the skip rule compares (file stem: `rockstar`, `sdlogo`, `mc3intro`, ...).
    name: String,
}

impl App {
    fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let window = Arc::new(event_loop.create_window(
            Window::default_attributes()
                .with_title("Midnight Club 3: DUB Edition Remix (MC3DE engine)")
                .with_inner_size(winit::dpi::PhysicalSize::new(self.args.size.0, self.args.size.1))
                .with_fullscreen((self.args.settings.window_mode == settings::WindowMode::Borderless).then_some(winit::window::Fullscreen::Borderless(None))),
        )?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: self.args.backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let surface = instance.create_surface(window.clone())?;
        let (adapter, device, queue) = pollster::block_on(gpu(&instance, Some(&surface)))?;
        let size = window.inner_size();
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).context("surface unsupported")?;
        // Prefer a non-sRGB format: the PS2 output is not gamma-converted.
        if let Some(f) = surface.get_capabilities(&adapter).formats.into_iter().find(|f| !f.is_srgb()) {
            config.format = f;
        }
        config.present_mode = if self.args.settings.vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
        surface.configure(&device, &config);
        let mut renderer = Renderer::new(&device, &queue, config.format, self.args.settings.msaa_samples());
        renderer.render_scale = self.args.settings.render_scale;
        renderer.fxaa = self.args.settings.post_fxaa();
        renderer.fixed_size = self.args.settings.fixed_scene_size();
        if self.args.settings.ps2_look {
            renderer.use_ps2_filtering(&device);
        }
        self.game.upload(&mut renderer, &device, &queue);
        let targets = renderer.create_targets(&device, config.width, config.height);
        let mut ui = mc3_render::ui::UiLayer::with_white(&device, &queue, config.format);
        let font = load_overlay_font(&mut ui, &device, &queue, &self.game.scene_dir);
        let huds = load_huds(&mut ui, &device, &queue, &self.game, &self.args.settings, self.args.players);
        self.gfx = Some(Gfx { window, surface, device, queue, config, targets, renderer, ui, font, huds });
        Ok(())
    }

    /// Starts the next queued movie when none is playing; returns true while a movie is on screen.
    fn movie_active(&mut self) -> bool {
        while self.movie.is_none() {
            let Some(name) = self.movie_queue.pop_front() else { return false };
            let Some(g) = &mut self.gfx else { self.movie_queue.push_front(name); return true };
            let (mjv, wav) = movie::resolve(&name, &self.game.scene_dir.join("movies"));
            let file = match movie::MovieFile::open(&mjv) {
                Ok(f) => f,
                Err(e) => {
                    log::warn!("movie {name}: {e:#} (export with `mc3de movies <VIDEO> <data>/movies --engine`)");
                    continue;
                }
            };
            let texture = g.ui.add_dynamic_texture(&g.device, file.width, file.height);
            let voice = match (&self.sound, mc3_audio::load_wav(&wav)) {
                (Some(s), Ok(snd)) => Some(s.play_movie(&snd)),
                (_, Err(e)) => {
                    log::warn!("movie {name} soundtrack: {e:#}");
                    None
                }
                _ => None,
            };
            log::info!("movie {name}: {} frames, {:.1} s", file.frames(), file.duration());
            let stem = mjv.file_stem().and_then(|s| s.to_str()).unwrap_or(&name).to_string();
            self.movie = Some(Playing { file, texture, start: Instant::now(), shown: None, voice, name: stem });
        }
        true
    }

    /// Ends the current movie (it finished, or the player skipped it).
    fn end_movie(&mut self) {
        if let Some(p) = self.movie.take() {
            if let (Some(s), Some(v)) = (&self.sound, p.voice) {
                s.stop_voice(v);
            }
        }
        self.last = Instant::now();
    }

    fn update(&mut self) {
        self.run_input_script();
        if !self.movie_active() && self.career_movie && self.movie_queue.is_empty() {
            self.career_movie = false;
            self.career_movie_done();
        }
        if self.movie_active() {
            // FUN_00364A90: the pad word against last update's, plus the keyboard (Enter = start, Space = cross).
            let pad = self.input.pad_buttons();
            let mut input = std::mem::take(&mut self.movie_keys);
            input.changed |= pad != self.movie_prev_pad;
            input.pressed |= (pad ^ self.movie_prev_pad) & pad;
            self.movie_prev_pad = pad;
            // The front end never runs before these movies, so the boot flag 0x619B07 is still 1.
            if let Some(p) = &self.movie {
                if movie::should_skip(&p.name, true, p.start.elapsed().as_secs_f32(), input) {
                    self.end_movie();
                }
            }
            return;
        }
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.game.play_time += dt;
        // The menus' cursor sounds (taken every frame so they do not pile up without audio): the front end's bank
        // `Hud_MC3_FE` (FUN_002078D8) while it runs, else the race's `Hud_MC3` (FUN_00207248).
        let menu_sounds = pause::take_sounds();
        if let Some(sound) = &mut self.sound {
            let bank = if self.title.is_some() { "Hud_MC3_FE" } else { "Hud_MC3" };
            for name in menu_sounds {
                sound.play_menu(bank, name);
            }
        }
        // The pause (G-09): while the menu is up the race does not update.
        if self.pause.is_some() {
            // Motors stop while the menu is up (GU-71).
            self.input.set_motors([0, 0]);
            self.update_pause(dt);
            return;
        }
        if self.loading.as_ref().is_some_and(|l| l.restart) {
            return;
        }
        self.sync_front_end_music();
        if self.title.is_some() {
            if let Some(s) = &mut self.sound {
                s.update_music(dt);
            }
            self.update_title();
            self.sync_front_end_music();
            return;
        }
        if let Some((p, left)) = &mut self.pause_closing {
            *left -= dt;
            if *left <= 0.0 {
                self.pause_closing = None;
            } else if let Some(player) = &mut p.player {
                if let Err(e) = player.update(dt) {
                    log::warn!("pause movie: {e:#}");
                    self.pause_closing = None;
                }
            }
        }
        let pad = self.input.pad_buttons();
        let pressed = (pad ^ self.menu_prev_pad) & pad;
        self.menu_prev_pad = pad;
        if pressed & 0x800 != 0 && self.loading.is_none() {
            self.toggle_pause();
            if self.pause.is_some() {
                return;
            }
        }
        // FUN_0050CD28: player 1's HYDRAULICS flag picks the pad's map (the built-in hydraulics map while on).
        self.input.set_hydraulics_map(self.game.car.as_ref().is_some_and(|c| c.hydraulics_flag()));
        let controls = self.input.controls(&self.keys, dt);
        self.last_controls = controls;
        // Players 2..N: gamepads 2..N (M-01, I-05).
        for (i, c) in self.game.local_controls.iter_mut().enumerate() {
            *c = self.input.pad_controls(i + 1);
        }
        // MUSIC_UP / MUSIC_DOWN (0x50E37C..: events 35 / 34 unless DAT_00619958 +8, the pause).
        if let Some(s) = &mut self.sound {
            if controls.music_up {
                s.next_track();
            }
            if controls.music_down {
                s.previous_track();
            }
        }
        if self.game.replaying {
            self.replay_update(pressed, dt);
        } else if self.game.use_chase {
            self.game.run_frame(controls, dt);
            // Race state 6's enter FUN_003EE308 (every local player done): with the pause manager outside the replay
            // (state 3), FUN_003DD8A8, then the result to the career (FUN_003DDBB8: 0 when the player's racer +0x5D
            // won is set, else 1).
            if !self.game.race_reported && self.game.race.as_ref().is_some_and(|(_, c)| c.state == 6) {
                self.race_pay();
                self.race_result(if self.game.player_won { 0 } else { 1 });
            }
            self.cruise_offers();
            self.cruise_hookmen();
            self.race_results();
            self.race_state_9();
            if std::mem::take(&mut self.game.career_save_due) {
                self.career_save("race end");
            }
            self.race_over_states();
            if std::mem::take(&mut self.game.race_lost_pause) && self.pause.is_none() {
                self.open_pause();
            }
            self.game.rumble.enabled = self.args.settings.vibration;
            self.input.set_motors(self.game.rumble.motors());
        } else {
            self.input.set_motors([0, 0]);
            self.game.run_frame(Controls::default(), dt);
            let cam = &mut self.game.fly;
            let speed = if self.keys.contains(&KeyCode::ShiftLeft) { 400.0 } else { 60.0 } * dt;
            let forward = cam.forward();
            let right = forward.cross(Vec3::Y).normalize_or_zero();
            let mut v = Vec3::ZERO;
            for (key, dir) in [
                (KeyCode::KeyW, forward),
                (KeyCode::KeyS, -forward),
                (KeyCode::KeyD, right),
                (KeyCode::KeyA, -right),
                (KeyCode::KeyE, Vec3::Y),
                (KeyCode::KeyQ, -Vec3::Y),
            ] {
                if self.keys.contains(&key) {
                    v += dir;
                }
            }
            cam.position += v.normalize_or_zero() * speed;
            self.garage_camera();
        }
        // Taken every frame, so they do not pile up without audio.
        let prop_sounds = std::mem::take(&mut self.game.prop_sounds);
        // The R* logos collected (vt+0x74 FUN_00397EC8): the profile bit and statistics (FUN_004C9468), the
        // sound (FUN_00397D58: `<bank>:<DAT_006B50C0 +0x98>`, common.txt entry 38 `kAudSfx_RockstarLogo`
        // ROCKSTAR_ICON, on the sound manager's front-end voice FUN_00207610) and player 0's HUD splash 29
        // (`splash_collectable`): `Flag_Vinyls_Unlocked` / `Rockstar_Plates_Unlocked` / `More_Riders_Unlocked`
        // when cities 0..2 hold 12 / 24 / 36 in all, else `splash_collected %d of %d` (the city's count, 12).
        // The effect (FUN_001D5410) is emitted where the logo is taken (`Sparks::scatter`).
        for (city, bit) in std::mem::take(&mut self.game.logos_collected) {
            let Some(c) = &mut self.career else { continue };
            c.kb.collect(city, bit);
            log::info!("R* logo {bit} collected in city {city}: {} of 12", c.kb.p.logos[city].count_ones());
            if let Some(sound) = &mut self.sound {
                sound.front_end(Some("Hud_MC3:ROCKSTAR_ICON"));
            }
            let count = |k: usize| c.kb.p.logos[k].count_ones() as i32;
            let s = &self.game.strings;
            let text = match count(0) + count(1) + count(2) {
                12 => s.get("Flag_Vinyls_Unlocked").to_owned(),
                24 => s.get("Rockstar_Plates_Unlocked").to_owned(),
                36 => s.get("More_Riders_Unlocked").to_owned(),
                _ => strings::printf(s.get("splash_collected %d of %d"), &[strings::Arg::D(count(city)), strings::Arg::D(12)]),
            };
            self.game.splashes.push(hud::SplashEvent { index: 29, at: self.game.clock, text });
        }
        if let Some(sound) = &mut self.sound {
            let listeners = self.game.listeners();
            for (source, e) in prop_sounds {
                sound.play_prop(source, &e, &listeners);
            }
            sound.update_props(&listeners);
            sound.update_traffic(&mut self.game.traffic_sound, &listeners);
            sound.update_trains(&self.game.trains.as_ref().map(|t| t.voices(&self.game.ambient_bank())).unwrap_or_default(), &listeners);
            // The rain object's loop (FUN_00564F30: only while it is active, the `rainy` weather).
            sound.rain_loop(self.game.rain.as_ref().filter(|r| r.tune.active).map(|r| r.loop_volume()));
            let car = match (&self.game.world, &mut self.game.car) {
                (Some(w), Some(c)) => {
                    let car_pos = c.pose(w).w_axis.truncate();
                    let (listener_distance, listener_pan) = nearest_listener(&listeners, car_pos);
                    Some(sound::CarSoundState { speed: c.speed(w), body_speed: w.physics.bodies[c.chassis].linvel().length(), lateral_speed: c.lateral_speed(w), throttle: self.last_controls.throttle, listener_distance, listener_pan, drive: c.sound_drive(), wheels: c.sound_wheels(), in_fluid: c.in_fluid, burnout: c.arcade.as_ref().map_or(0.0, |a| a.burnout), horn: self.last_controls.horn, hydraulics: c.hydraulics.as_ref().filter(|h| h.usable).map(|h| (h.active(), h.moving, h.dir)), air_ride: c.air_ride.as_ref().filter(|a| a.usable).map(|a| (a.on || a.moving.iter().any(|&m| m), a.moving, a.dir)), impacts: std::mem::take(&mut self.game.impacts), backfire_fired: self.game.exhaust.as_mut().is_some_and(|fx| std::mem::take(&mut fx.fired)), boost_fired: c.boost_fired.take(), ability: self.game.ability.as_ref().map(|g| (g.kind as u8, g.state == 3, 0.0 < g.value)), siren_on: None })
                }
                _ => None,
            };
            if let Some(on) = self.game.pre_race_audio.take() {
                sound.set_pre_race(on);
            }
            // FUN_004A7B60 (offline): once the race state is 8 and the pause menu is not being opened (FUN_003DE348:
            // its +0x21E, set by the pause request FUN_003458B0), audio event 10 goes out once (+0xF0). Won: the
            // local player's place by finish time is 1 (FUN_001A4DC8).
            if !self.game.race_over_music && self.pause.is_none() {
                if let Some((p, c)) = &self.game.race {
                    if c.state as i32 == 8 {
                        self.game.race_over_music = true;
                        let others: Vec<Option<f32>> = self.game.opponents.iter().filter(|o| !o.cop).map(|o| o.progress.racer.finished).collect();
                        sound.race_over(race::finish_place(p.racer.finished, &others) == 1);
                    }
                }
            }
            // The splash sounds: the HUD sound table DAT_006B50C0 entries 59 / 60 (`tune/audio/common.txt`
            // `kAudSfx_TimeCountdown` HUD_COUNTDOWN for 3 / 2 / 1, `kAudSfx_TimeGo` HUD_COUNTDOWN_GO for GO) in the HUD
            // bank, `Hud_MC3` (FUN_00207248; `Hud_MC3_LM` with DAT_00619B10 +0x108 set).
            // Every local player's HUD plays its own splashes' sounds (player 0's queue, then the others').
            let now = self.game.clock;
            let queues = std::iter::once(&self.game.splashes).chain(self.game.local_splashes.iter());
            let started: Vec<(usize, (usize, u8))> = queues
                .enumerate()
                .flat_map(|(p, q)| hud::splash_sounds(q, &self.game.splash_anims, self.game.splash_sound_clock, now).into_iter().map(move |k| (p, k)))
                .collect();
            for (player, k) in started {
                // Splash 9 / 10: entries 33 / 32, `kAudSfx_MsgYouWin` HUD_YOU_WIN / `kAudSfx_MsgYouLose` HUD_YOU_LOSE.
                // Splash 15 (`splash_hookman_wide`) has no sound object (FUN_00295830 passes 0).
                // Splash 8 (the mover): entries 29 / 30, `kAudSfx_MsgTimeAdd` HUD_TIME_ADD_APPEAR / `kAudSfx_MsgTimeLost`
                // HUD_TIME_ADD_DISAPPEAR.
                let name = match k {
                    (0..=2, 0) => "Hud_MC3:HUD_COUNTDOWN",
                    (3, 0) => "Hud_MC3:HUD_COUNTDOWN_GO",
                    (8, 0) => "Hud_MC3:HUD_TIME_ADD_APPEAR",
                    (8, 1) => "Hud_MC3:HUD_TIME_ADD_DISAPPEAR",
                    (9, 0) => "Hud_MC3:HUD_YOU_WIN",
                    (10, 0) => "Hud_MC3:HUD_YOU_LOSE",
                    _ => continue,
                };
                sound.play_splash(player, name);
            }
            self.game.splash_sound_clock = now;
            // The ability's charge sound (component +0x5C vt+0x10) when a charge is gained.
            if self.game.ability.as_mut().is_some_and(|g| std::mem::take(&mut g.charge_sound)) {
                sound.play_hud("Hud_MC3:HUD_SPECIAL_ABILITY");
            }
            // The opponents' engine sounds (Opponent Car group), loaded on first sight of each opponent.
            // The other local players' cars have the player's sounds instead (below).
            if sound.opponent_count() != self.game.opponents.iter().filter(|o| o.local.is_none()).count() {
                sound.clear_opponents();
                for o in self.game.opponents.iter().filter(|o| o.local.is_none()) {
                    sound.add_opponent(&o.vp, o.audio_levels);
                }
            }
            // The vehAudio resets raised this frame (FUN_002D0508), before the cars' updates.
            for racer in std::mem::take(&mut self.game.audio_resets) {
                let ai = racer.checked_sub(1).filter(|&k| self.game.opponents.get(k).is_some_and(|o| o.local.is_none()));
                let ai_index = ai.map(|k| self.game.opponents[..k].iter().filter(|o| o.local.is_none()).count());
                sound.reset_racer(racer, ai_index);
            }
            if let Some(w) = &self.game.world {
                // The AI cars' vehAudio (FUN_002D0CF8 for every car): their path's throttle, no horn (only the player
                // and network control paths call FUN_002D1A78), a cop's siren from its path (FUN_002D1AC8), their exhaust
                // effect's flames and their nitro / slipstream fires.
                let states: Vec<sound::CarSoundState> = self
                    .game
                    .opponents
                    .iter_mut()
                    .filter(|o| o.local.is_none())
                    .map(|o| {
                        let p = o.car.pose(w).w_axis.truncate();
                        let (listener_distance, listener_pan) = nearest_listener(&listeners, p);
                        let c = &mut o.car;
                        sound::CarSoundState {
                            speed: c.speed(w),
                            body_speed: w.physics.bodies[c.chassis].linvel().length(),
                            lateral_speed: c.lateral_speed(w),
                            throttle: c.sim.as_ref().map_or(0.0, |s| s.inputs.throttle),
                            listener_distance,
                            listener_pan,
                            drive: c.sound_drive(),
                            wheels: c.sound_wheels(),
                            burnout: c.arcade.as_ref().map_or(0.0, |a| a.burnout),
                            in_fluid: c.in_fluid,
                            ability: None,
                            backfire_fired: o.exhaust.as_mut().is_some_and(|fx| std::mem::take(&mut fx.fired)),
                            boost_fired: c.boost_fired.take(),
                            horn: false,
                            hydraulics: c.hydraulics.as_ref().filter(|h| h.usable).map(|h| (h.active(), h.moving, h.dir)),
                            air_ride: c.air_ride.as_ref().filter(|a| a.usable).map(|a| (a.on || a.moving.iter().any(|&m| m), a.moving, a.dir)),
                            impacts: std::mem::take(&mut o.impacts),
                            siren_on: Some(o.cop_ai.as_ref().is_some_and(|a| a.siren())),
                        }
                    })
                    .collect();
                sound.update_opponents(&states, dt);
                // The other local players' vehAudio, built and driven as the player's (0x50C7E0, M-01): their pad's
                // throttle and HORN, their car's state, their exhaust effect's flames (vehAudio +0x16). The ability
                // (none with several players, 0x513BE8) is the player's alone.
                let locals: Vec<(String, sound::CarSoundState)> = (1..=self.game.local_controls.len())
                    .filter_map(|slot| {
                        let controls = self.game.local_controls[slot - 1];
                        let o = self.game.opponents.iter_mut().find(|o| o.local == Some(slot))?;
                        let c = &mut o.car;
                        let p = c.pose(w).w_axis.truncate();
                        let (listener_distance, listener_pan) = nearest_listener(&listeners, p);
                        Some((o.vp.clone(), sound::CarSoundState { speed: c.speed(w), body_speed: w.physics.bodies[c.chassis].linvel().length(), lateral_speed: c.lateral_speed(w), throttle: controls.throttle, listener_distance, listener_pan, drive: c.sound_drive(), wheels: c.sound_wheels(), in_fluid: c.in_fluid, burnout: c.arcade.as_ref().map_or(0.0, |a| a.burnout), horn: controls.horn, hydraulics: c.hydraulics.as_ref().filter(|h| h.usable).map(|h| (h.active(), h.moving, h.dir)), air_ride: c.air_ride.as_ref().filter(|a| a.usable).map(|a| (a.on || a.moving.iter().any(|&m| m), a.moving, a.dir)), impacts: std::mem::take(&mut o.impacts), backfire_fired: o.exhaust.as_mut().is_some_and(|fx| std::mem::take(&mut fx.fired)), boost_fired: c.boost_fired.take(), ability: None, siren_on: None }))
                    })
                    .collect();
                sound.update_locals(&locals, dt);
            }
            // The slipstream bar's sounds (FUN_0028C6C8): with a slipstream turbo and no burnout.
            if let Some(c) = &self.game.car {
                let t = turbo_hud(c);
                sound.slipstream_meter(t.value, t.ready, c.slipstream.is_some() && !t.burnout);
            }
            for (name, play) in std::mem::take(&mut self.game.hud_sound_events) {
                if play {
                    sound.play_hud(name);
                } else {
                    sound.stop_hud(name);
                }
            }
            for name in std::mem::take(&mut self.game.powerup_sound_events) {
                sound.play_powerup(&name);
            }
            for (car, voice, name, at) in std::mem::take(&mut self.game.powerup_car_sounds) {
                sound.play_car_powerup(car, voice, &name, at, &listeners);
            }
            if std::mem::take(&mut self.game.hud_reset) {
                sound.hud_reset();
            }
            // The `Explosion` mix event from the explosion slow motion's state (0x5166A4).
            if let Some((w, _)) = &self.game.explosion_warp {
                sound.explosion_warp(w.state);
            }
            if std::mem::take(&mut self.game.death_sound) {
                sound.play_hud("Impacts_2:SPLASH");
            }
            if let Some(list) = self.game.hookman_speech.take() {
                sound.load_hookman_speech(&list);
            }
            // The career's speech set-up and update inputs (FUN_001B9778 / FUN_001B9B34, career and offline).
            if self.game.career_session {
                if let Some(c) = &self.career {
                    if !std::mem::replace(&mut self.game.garage_speech_loaded, true) {
                        let city = career::CITIES.get(self.game.city_id as usize).copied().unwrap_or("sd");
                        let class = self.game.vehicle_id.and_then(|v| c.t.vehicle_recs.get(v as usize)).map_or(-1, |r| r.class);
                        sound.load_garage_speech(city, self.game.city_id == 3, class);
                    }
                    sound.set_career_speech(Some(career_speech(c, self.game.vehicle_id)));
                }
            }
            for (id, arg) in std::mem::take(&mut self.game.speech_events) {
                // FUN_001BA000 (event 7) plays only with the career root's left state (FUN_004C0928, +0x24) ≠ 3.
                if id == sound::speech_event::PRERACE && self.career.as_ref().is_some_and(|c| c.root.left_state == 3) {
                    continue;
                }
                sound.speech_event(id, arg);
            }
            if let Some((place, racers, out, record, can_upgrade)) = self.game.race_result_speech.take() {
                sound.race_result_speech(place, racers, out, record, can_upgrade);
            }
            for (female, speed) in std::mem::take(&mut self.game.ped_speech) {
                sound.ped_speech(female, speed);
            }
            sound.update(car, dt);
            // FUN_001ADA78: each song start shows its title on the player's HUD (splash 24 `splash_music`, channel 2,
            // its channel emptied first), the id looked up in the string tables.
            for id in sound.take_music_titles() {
                let text = self.game.strings.get(&id).to_owned();
                self.game.splashes.push(hud::SplashEvent { index: 24, at: self.game.clock, text });
            }
        }
        if dt > 0.0 {
            self.fps += (1.0 / dt - self.fps) * 0.1;
        }
        self.title_timer += dt;
        if self.title_timer > 0.25 {
            self.title_timer = 0.0;
            if let Some(g) = &self.gfx {
                let status = self.game.status();
                let audio = self.sound.as_ref().map(|s| s.status()).unwrap_or_default();
                g.window.set_title(&format!("MC3DE engine — {}  {audio}", if status.is_empty() { "fly camera".into() } else { status }));
            }
        }
    }

    /// One frame of the loading screen (`Loading`): the loading thread's passes due by now (FUN_001AAB40, one per
    /// `loadscreen::LOADING_VBLANKS` vblanks), each FUN_001AAC20's end test and clip fade, then FUN_001AACD8's fixed
    /// 1/30 s movie step. True once the game is loaded, the clip has faded out and stopped, and the movie's transition
    /// out has ended.
    fn draw_loading(&mut self, frame: wgpu::SurfaceTexture) -> bool {
        let (Some(g), Some(l)) = (&mut self.gfx, &mut self.loading) else { return false };
        if l.loaded.is_none() {
            match l.rx.try_recv() {
                Ok(Ok(game)) => {
                    log::info!("loaded; loading screen: transition out");
                    l.loaded = Some(game);
                    // FUN_001AADD8 (the race state's load end 0x1AA134, the garage state's enter 0x1BE440): +0x4004,
                    // so the pass sets `StartOfTransitionOut`, and the clip's 1.0 s fade. The loader's destructor
                    // (FUN_001AAE30) then waits for both; its 0.5 s fade replaces only a fade not yet stepped.
                    l.fade.start(loadscreen::ClipFade::LOADED);
                }
                Ok(Err(e)) => {
                    eprintln!("load failed: {e:#}");
                    std::process::exit(1);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    eprintln!("load failed: the loader stopped");
                    std::process::exit(1);
                }
            }
        }
        let dt = l.last.elapsed().as_secs_f32();
        l.last = Instant::now();
        // FUN_001A6470 sets the garage's step mode (1 vblank) once its states are loaded, before the destructor waits.
        let vblanks = if l.loaded.is_some() && l.ty == loadscreen::LoadType::Garage { loadscreen::GARAGE_VBLANKS } else { loadscreen::LOADING_VBLANKS };
        let passes = loadscreen::passes_due(&mut l.pass_acc, dt, vblanks, 8);
        let mut ready = false;
        for _ in 0..passes {
            // FUN_001AAC20: the clip holds the screen until its fade is done, then is stopped (FUN_001AC368).
            let mut pass_ready = l.loaded.is_some();
            if let Some(id) = l.clip {
                if l.loaded.is_some() && l.fade.done {
                    if let Some(s) = &self.sound {
                        s.stop_voice(id);
                    }
                    l.clip = None;
                } else {
                    pass_ready = false;
                    let v = l.fade.pass();
                    if let Some(s) = &self.sound {
                        s.set_voice_volume(id, v);
                    }
                }
            }
            if let Some(p) = &mut l.player {
                // FUN_001AC1E8 with +0x4004 set.
                if l.loaded.is_some() {
                    p.set_global("StartOfTransitionOut", flash::Value::Int(1));
                    pass_ready &= p.get_global("EndOfTransitionOut").int() == 1;
                }
                // FUN_001AACD8 → FUN_001AC250: the movie's fixed step.
                if let Err(e) = p.update(loadscreen::PASS_STEP) {
                    log::warn!("loading screen: {e:#}");
                    l.player = None;
                }
            }
            if pass_ready {
                ready = true;
                break;
            }
        }
        let (w, h) = (g.config.width as f32, g.config.height as f32);
        let mut triangles = Vec::new();
        if let Some(p) = &mut l.player {
            for s in std::mem::take(&mut p.sounds) {
                if let Some(audio) = &mut self.sound {
                    audio.front_end(s.map(|n| format!("Hud_MC3_GARAGE:{n}")).as_deref());
                }
            }
        }
        if let Some(p) = &l.player {
            triangles = flash_triangles(&mut g.ui, &g.device, &g.queue, p, &mut l.textures, ui_rect(&self.args.settings, w, h));
        }
        let view = frame.texture.create_view(&Default::default());
        let black = [mc3_render::ui::Sprite::new(g.ui.white(), [0.0, 0.0, w, h], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0])];
        g.ui.draw(&g.device, &g.queue, &view, g.config.width, g.config.height, &black);
        g.ui.draw_triangles(&g.device, &g.queue, &view, g.config.width, g.config.height, &triangles);
        g.queue.present(frame);
        ready
    }

    /// The title screen's movie over black, as the loading screen is drawn.
    fn draw_title(&mut self, frame: wgpu::SurfaceTexture) {
        let (Some(g), Some(t)) = (&mut self.gfx, &mut self.title) else { return };
        let (w, h) = (g.config.width as f32, g.config.height as f32);
        let rect = ui_rect(&self.args.settings, w, h);
        let (triangles, rows) = match (&mut t.menu, &t.player) {
            (m, _) if t.saves.is_some() && (m.is_none() || t.save_mode) => {
                let s = t.saves.as_mut().unwrap();
                let (tri, rows) = pause_layers(&mut g.ui, &g.device, &g.queue, s, self.pause_font.as_ref(), &self.game.strings, rect, t.kb.is_none());
                match (&mut t.kb, &t.kb_assets) {
                    (Some(nk), Some(assets)) => {
                        nk.kb.step_blink();
                        (tri, keyboard_sprites(nk, assets, self.pause_font.as_ref(), &self.game.strings, rect))
                    }
                    _ => (tri, rows),
                }
            }
            (_, _) if t.arcade.is_some() => {
                let a = t.arcade.as_mut().unwrap();
                pause_layers(&mut g.ui, &g.device, &g.queue, &mut a.screen, self.pause_font.as_ref(), &self.game.strings, rect, true)
            }
            (_, _) if t.career.as_ref().is_some_and(|c| c.stats.is_some()) => {
                let s = t.career.as_mut().and_then(|c| c.stats.as_mut()).unwrap();
                let (tri, mut rows) = pause_layers(&mut g.ui, &g.device, &g.queue, &mut s.screen, self.pause_font.as_ref(), &self.game.strings, rect, s.state != 1);
                if let (Some(font), 1) = (self.pause_font.as_ref(), s.state) {
                    rows.extend(pause_text(font, &s.headings, &self.game.strings, rect));
                    rows.extend(pause_text(font, &s.list, &self.game.strings, rect));
                }
                (tri, rows)
            }
            (_, _) if t.career.is_some() && t.options_link.is_none() => {
                let c = t.career.as_mut().unwrap();
                pause_layers(&mut g.ui, &g.device, &g.queue, &mut c.screen, self.pause_font.as_ref(), &self.game.strings, rect, true)
            }
            (_, _) if t.options_link.is_some() => {
                let o = t.options_link.as_mut().unwrap();
                let (tri, rows) = pause_layers(&mut g.ui, &g.device, &g.queue, o, self.pause_font.as_ref(), &self.game.strings, rect, t.kb.is_none());
                match (&mut t.kb, &t.kb_assets) {
                    // MenuCheats: the keyboard, then its message box over it.
                    (Some(nk), Some(assets)) => {
                        nk.kb.step_blink();
                        let mut s = keyboard_sprites(nk, assets, self.pause_font.as_ref(), &self.game.strings, rect);
                        s.extend(rows);
                        (tri, s)
                    }
                    _ => (tri, rows),
                }
            }
            (_, _) if t.options.is_some() => {
                let o = t.options.as_mut().unwrap();
                pause_layers(&mut g.ui, &g.device, &g.queue, o, self.pause_font.as_ref(), &self.game.strings, rect, true)
            }
            (Some(m), _) => pause_layers(&mut g.ui, &g.device, &g.queue, m, self.pause_font.as_ref(), &self.game.strings, rect, true),
            (None, Some(p)) => (flash_triangles(&mut g.ui, &g.device, &g.queue, p, &mut t.textures, rect), Vec::new()),
            (None, None) => (Vec::new(), Vec::new()),
        };
        let view = frame.texture.create_view(&Default::default());
        let black = [mc3_render::ui::Sprite::new(g.ui.white(), [0.0, 0.0, w, h], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0])];
        g.ui.draw(&g.device, &g.queue, &view, g.config.width, g.config.height, &black);
        g.ui.draw_triangles(&g.device, &g.queue, &view, g.config.width, g.config.height, &triangles);
        g.ui.draw(&g.device, &g.queue, &view, g.config.width, g.config.height, &rows);
        g.queue.present(frame);
    }

    /// Cross on a main-menu item. Career, Tokyo and Arcade lead into their screens (0x1C / 0x19), which are not
    /// ported: until they are, they start the game the command line set up. The other entries' screens are not
    /// ported either and do nothing yet.
    fn main_menu_select(&mut self) {
        let Some(action) = self.title.as_ref().and_then(|t| t.menu.as_ref()).and_then(|m| m.menu.action()) else { return };
        match action {
            pause::Action::Arcade => match Arcade::open(&self.args, &self.game) {
                Ok(a) => {
                    log::info!("main menu: arcade");
                    if let Some(t) = &mut self.title {
                        t.arcade = Some(a);
                    }
                }
                Err(e) => log::warn!("arcade: {e:#}"),
            },
            pause::Action::Career | pause::Action::Tokyo => match CareerMenu::open(&self.args, &self.game, action == pause::Action::Tokyo) {
                Ok(c) => {
                    log::info!("main menu: {action:?}");
                    if let Some(t) = &mut self.title {
                        t.career = Some(c);
                    }
                }
                Err(e) => log::warn!("career menu: {e:#}"),
            },
            pause::Action::Options => {
                log::info!("main menu: options");
                let lang = self.args.settings.lang();
                if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                    t.options = Some(Paused::options(std::path::Path::new(&tune), lang, &self.game.strings));
                }
            }
            a => match frontend::confirm_prompt(a) {
                Some(q) => {
                    log::info!("main menu: {a:?} asks {q}");
                    let tune = self.game.tune_dir.clone();
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(m)) = (tune, self.title.as_mut().and_then(|t| t.menu.as_mut())) {
                        m.open_confirm(std::path::Path::new(&tune), lang, a, q);
                    }
                }
                None => log::info!("main menu: {a:?} is not ported yet"),
            },
        }
    }

    /// One MenuGeneral update (MenuSimple's events FUN_003802C0): up / down move, triangle goes back to the main menu
    /// (FUN_0033A270(0)), cross on an entry switches to its screen (FUN_00339D58), none of which is ported yet.
    fn update_options(&mut self, pressed: u32, dt: f32) {
        if self.title.as_ref().is_some_and(|t| t.keys_cfg.is_some() && t.options_link.is_some()) {
            self.update_key_config(pressed, dt);
            return;
        }
        if self.title.as_ref().is_some_and(|t| t.ctrl.is_some() && t.options_link.is_some()) {
            self.update_ctrl_config(pressed, dt);
            return;
        }
        if self.title.as_ref().is_some_and(|t| t.kb.is_some() && t.options_link.is_some()) {
            self.update_cheat_codes(pressed, dt);
            return;
        }
        if let Some(a) = self.title.as_mut().and_then(|t| t.options_link.as_mut()) {
            // MenuAudio / MenuHud (MenuSimple's events): up / down move, left / right step the line's option (the
            // callbacks FUN_00384278 etc. / FUN_003522E8 etc.), triangle goes back to the options screen (the settings
            // file keeps the values).
            if pressed & 0x1000 != 0 {
                a.menu.up();
            }
            if pressed & 0x4000 != 0 {
                a.menu.down();
            }
            let dir = if pressed & 0x8000 != 0 { -1 } else if pressed & 0x2000 != 0 { 1 } else { 0 };
            let stepped = a.menu.side(dir).then(|| a.menu.action()).flatten();
            if let Some(act) = stepped {
                self.option_step(act, dir);
                let items = self.option_items(act, false);
                if let Some(a) = self.title.as_mut().and_then(|t| t.options_link.as_mut()) {
                    a.menu.items = items;
                }
            }
            let Some(a) = self.title.as_mut().and_then(|t| t.options_link.as_mut()) else { return };
            a.step(dt, 0);
            if pressed & 0x40 != 0
                && let Some(pause::Action::Language(k)) = a.menu.action()
            {
                self.choose_language(k);
                return;
            }
            if pressed & 0x40 != 0 && a.menu.action() == Some(pause::Action::GameOption(0)) {
                self.open_manual_save();
                return;
            }
            if pressed & 0x10 != 0 {
                self.args.settings.save();
                if let Some(t) = &mut self.title {
                    t.options_link = None;
                }
            }
            return;
        }
        self.update_general_options(pressed, dt);
    }

    /// A value line's step on an options screen (MenuSimple's left / right: the line's callback with −1 / 1); the
    /// settings file keeps the values (saved on back).
    fn option_step(&mut self, action: pause::Action, dir: i32) {
        let s = &mut self.args.settings;
        match action {
            pause::Action::Volume(c) => {
                        let v = &mut s.game_volumes[c as usize];
                        *v = frontend::step_volume(*v, dir);
                        settings::set_game_volumes(s.game_volumes);
                    }
            pause::Action::SoundMode => {
                        s.sound_mode = settings::SOUND_MODES[frontend::step_sound_mode(s.sound_mode_index(), dir)].into();
                        settings::sync_sound_mode(s.sound_mode_index());
                    }
            pause::Action::HudOption(0) => s.hud_arrow = settings::HUD_ARROWS[frontend::step_three(s.hud_arrow_index(), dir)].into(),
            pause::Action::HudOption(1) => s.rear_mirror = frontend::step_three(s.rear_mirror.min(2) as usize, dir) as u8,
            pause::Action::HudOption(2) => s.minimap_rotation = !s.minimap_rotation,
            pause::Action::HudOption(3) => s.icon_transparency = !s.icon_transparency,
            pause::Action::CameraOption(0) => s.default_camera = frontend::step_camera_option(s.default_camera.min(4), dir),
            pause::Action::CameraOption(1) => s.cinematic_camera = !s.cinematic_camera,
            pause::Action::CameraOption(2) => s.hill_camera = !s.hill_camera,
            pause::Action::CameraOption(3) => s.camera_shake = !s.camera_shake,
            pause::Action::GameOption(1) => {
                        s.steering_sensitivity = frontend::step_sensitivity(s.steering_sensitivity.clamp(-10, 10), dir);
                        self.input.set_sensitivity(s.steering_sensitivity as f32 * 0.1);
                    }
            pause::Action::GameOption(2) => s.movie_subtitles = Some(!s.subtitles()),
            pause::Action::GameOption(3) => s.vibration = !s.vibration,
                    // FUN_0034FF00: without a save name the save manager's becomes `startsaving` (FUN_001AFF48).
            pause::Action::GameOption(4) if !self.game.autosave_on() => {
                        log::info!("game options: autosave on (startsaving)");
                        self.game.start_saving = true;
                    }
            // FUN_00384338 → FUN_001AD8E8: ±1 over the six channels, wrapping; the song stops and the list follows.
            pause::Action::MusicChannel => {
                let ch = (s.music_channel_index() as i32 + dir).rem_euclid(sound::MUSIC_CHANNELS.len() as i32) as usize;
                s.music_channel = sound::MUSIC_CHANNELS[ch].0.into();
                if let Some(audio) = &mut self.sound {
                    audio.set_music_channel(ch);
                }
            }
            // FUN_00352180: front end +0xEA + player flips and goes to the player's HUD (FUN_00272BF8).
            pause::Action::HudOption(4) => self.game.hud_on = !self.game.hud_on,
            pause::Action::PcOption(n) => frontend::pc_option_step(s, n, dir),
            _ => {}
        }
    }

    fn option_items(&self, action: pause::Action, race: bool) -> Vec<pause::Item> {
        option_items(&self.game, &self.args.settings, action, race)
    }

    /// MenuGeneral in the front end: up / down, triangle back, cross on a link opens its screen.
    fn update_general_options(&mut self, pressed: u32, dt: f32) {
        let Some(o) = self.title.as_mut().and_then(|t| t.options.as_mut()) else { return };
        if pressed & 0x1000 != 0 {
            o.menu.up();
        }
        if pressed & 0x4000 != 0 {
            o.menu.down();
        }
        o.step(dt, 0);
        if pressed & 0x10 != 0 {
            if let Some(t) = &mut self.title {
                t.options = None;
            }
            return;
        }
        if pressed & 0x40 != 0 {
            match o.menu.action() {
                Some(pause::Action::Screen(9)) => {
                    log::info!("options: audio");
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                        t.options_link = Some(Paused::audio_options(std::path::Path::new(&tune), lang, &self.game.strings, &self.args.settings));
                    }
                }
                Some(pause::Action::Screen(0x3B)) => {
                    log::info!("options: language");
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                        t.options_link = Some(Paused::language_select(std::path::Path::new(&tune), lang, &self.game.strings));
                    }
                }
                Some(pause::Action::Screen(0x3C)) => {
                    log::info!("options: camera");
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                        t.options_link = Some(Paused::camera_options(std::path::Path::new(&tune), lang, &self.game.strings, &self.args.settings));
                    }
                }
                Some(pause::Action::Screen(0x41)) => {
                    log::info!("options: game options");
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                        t.options_link = Some(Paused::game_options(std::path::Path::new(&tune), lang, &self.game.strings, &self.args.settings, self.game.autosave_on()));
                    }
                }
                Some(pause::Action::Screen(frontend::PC_OPTIONS_SCREEN)) => {
                    log::info!("options: PC options");
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                        t.options_link = Some(Paused::pc_options(std::path::Path::new(&tune), lang, &self.args.settings));
                    }
                }
                Some(pause::Action::Screen(frontend::KEY_CONFIG_SCREEN)) => self.open_key_config(),
                Some(pause::Action::Screen(0x32)) => self.open_cheat_codes(),
                Some(pause::Action::Screen(0x0C)) => self.open_ctrl_config(),
                Some(pause::Action::Screen(0x42)) => {
                    log::info!("options: credits");
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                        t.options_link = Some(Paused::credits(std::path::Path::new(&tune), lang));
                    }
                }
                Some(pause::Action::Screen(8)) => {
                    log::info!("options: HUD");
                    let lang = self.args.settings.lang();
                    if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                        t.options_link = Some(Paused::hud_options(std::path::Path::new(&tune), lang, &self.game.strings, &self.args.settings));
                    }
                }
                a => log::info!("options: {a:?} is not ported yet"),
            }
        }
    }

    /// MenuGeneral's `CM_Controller_Config` (FUN_00339D58(0x0C)): MenuCtrlConfig over the profile's map (the
    /// `pad_bindings` setting, else the `pad_scheme` preset; FUN_0050AEC0 copies it to the working map).
    fn open_key_config(&mut self) {
        let Some(tune) = self.game.tune_dir.clone().map(std::path::PathBuf::from) else { return };
        log::info!("options: keyboard config");
        let lang = self.args.settings.lang();
        let mut screen = Paused::front_end_screen(&tune, lang, "menuctrlconfig.ui", "bg_options", Vec::new(), frontend::CTRL_CONFIG_OPTION_SCREEN, Some("KEYBOARD"));
        screen.menu = Paused::ctrl_config_menu(&tune, false, lang);
        screen.menu.set_items(frontend::key_config_items(self.input.keyboard_map()));
        screen.menu.select_first();
        if let Some(player) = &mut screen.player {
            player.set_global("Showcredits", flash::Value::Int(0));
        }
        if let Some(t) = &mut self.title {
            t.options_link = Some(screen);
            t.keys_cfg = Some((None, 0.3));
        }
    }

    /// One keyboard screen update (a port addition, frontend.md "PC keyboard and mouse"): up / down move, cross on
    /// `Load: PC Default` drops the settings' `key_bindings` and takes the game's map again, cross on an action waits
    /// for a key (`key_config_capture`), triangle saves the settings and goes back.
    fn update_key_config(&mut self, pressed: u32, dt: f32) {
        let Some(t) = &mut self.title else { return };
        let (Some((capture, wait)), Some(a)) = (&mut t.keys_cfg, &mut t.options_link) else { return };
        a.step(dt, 0);
        if capture.is_some() {
            return;
        }
        if *wait > 0.0 {
            *wait -= dt;
            return;
        }
        if pressed & 0x1000 != 0 {
            a.menu.up();
        }
        if pressed & 0x4000 != 0 {
            a.menu.down();
        }
        if pressed & 0x10 != 0 {
            t.keys_cfg = None;
            t.options_link = None;
            self.args.settings.save();
            return;
        }
        // Square (the screen's `..Clear Control` prompt; Delete on the keyboard) leaves the action without keys.
        if pressed & 0x80 != 0
            && let Some(pause::Action::KeyAction(i)) = a.menu.action()
        {
            let action = controlmap::ACTIONS[i as usize];
            log::info!("keyboard config: {action} cleared");
            self.args.settings.key_bindings.insert(action.to_string(), Vec::new());
            let mut map = self.input.keyboard_map().clone();
            map.actions.insert(action.to_string(), Vec::new());
            a.menu.set_items(frontend::key_config_items(&map));
            self.input.set_keyboard_map(map);
            return;
        }
        if pressed & 0x40 == 0 {
            return;
        }
        match a.menu.action() {
            Some(pause::Action::KeyAction(i)) => {
                log::info!("keyboard config: waiting for a key for {}", controlmap::ACTIONS[i as usize]);
                *capture = Some(i as usize);
            }
            Some(pause::Action::KeyReset) => {
                log::info!("keyboard config: the PC map's keys");
                self.args.settings.key_bindings.clear();
                let map = keyboard_map_file(&self.args).unwrap_or_default();
                a.menu.set_items(frontend::key_config_items(&map));
                self.input.set_keyboard_map(map);
            }
            _ => {}
        }
    }

    /// The key pressed while the keyboard screen waits: Escape cancels, a key the PC maps can name
    /// (`controlmap::key_by_name`) becomes the action's only key, in the map and the settings' `key_bindings`.
    fn key_config_capture(&mut self, code: KeyCode) {
        let Some(t) = &mut self.title else { return };
        let (Some((capture, wait)), Some(a)) = (&mut t.keys_cfg, &mut t.options_link) else { return };
        let Some(i) = capture.take() else { return };
        *wait = 0.3;
        let name = format!("{code:?}");
        if code == KeyCode::Escape || controlmap::key_by_name(&name).is_none() {
            log::info!("keyboard config: {name} not taken");
            return;
        }
        let action = controlmap::ACTIONS[i];
        log::info!("keyboard config: {action} = {name}");
        self.args.settings.key_bindings.insert(action.to_string(), vec![name]);
        let mut map = self.input.keyboard_map().clone();
        map.actions.insert(action.to_string(), vec![code]);
        a.menu.set_items(frontend::key_config_items(&map));
        self.input.set_keyboard_map(map);
    }

    fn open_ctrl_config(&mut self) {
        let Some(tune) = self.game.tune_dir.clone() else { return };
        let tune = std::path::PathBuf::from(tune);
        log::info!("options: controller config");
        let (screen, c) = CtrlConfig::open(&tune, &self.args.settings, &self.game.strings);
        if let Some(t) = &mut self.title {
            t.options_link = Some(screen);
            t.ctrl = Some(c);
        }
    }

    /// One MenuCtrlConfig update (events FUN_00381FC8, update FUN_003824D8; frontend.md "Controller config"): the
    /// list's up / down, cross on a preset asks `MB_ConfirmResetMapping` (Accept / Cancel; accept loads the preset),
    /// cross on an action waits for an input (controlmap::capture, applied by controlmap::assign), square clears the
    /// action, triangle saves the map (`pad_bindings`, the pad map rebound) and goes back, first asking
    /// `MB_ConfirmUnmappedControls` when a row is marked. The list takes input 0.7 s after each return to it.
    fn update_ctrl_config(&mut self, pressed: u32, dt: f32) {
        let sticks = self.input.pad_state().map_or([128; 4], |p| p.sticks);
        let tune = self.game.tune_dir.clone().map(std::path::PathBuf::from);
        let lang = self.args.settings.lang();
        let Some(t) = &mut self.title else { return };
        let (Some(c), Some(a)) = (&mut t.ctrl, &mut t.options_link) else { return };
        a.step(dt, 0);
        if let Some(b) = ctrl_config_step(c, a, pressed, dt, sticks, tune.as_deref(), lang) {
            self.save_ctrl_config(b);
        }
    }

    /// Triangle's leave (FUN_0050AE88 into the options, FUN_0050B428 on the player's controller, FUN_0033A270).
    fn save_ctrl_config(&mut self, b: controlmap::Bindings) {
        self.args.settings.pad_bindings = Some(b.iter().map(|&(d, k)| [d, k]).collect());
        self.args.settings.save();
        self.input.set_pad_map(controlmap::PadMap::from_bindings(&b));
        if let Some(t) = &mut self.title {
            t.ctrl = None;
            t.options_link = None;
        }
    }

    /// MenuGeneral's `CM_Cheat_Codes` (FUN_00339D58(0x32)): MenuCheats with the on-screen keyboard.
    fn open_cheat_codes(&mut self) {
        let Some(tune) = self.game.tune_dir.clone() else { return };
        let tune = std::path::PathBuf::from(tune);
        let lang = self.args.settings.lang();
        log::info!("options: cheat codes");
        let Some(t) = &mut self.title else { return };
        if t.kb_assets.is_none() {
            if let Some(g) = &mut self.gfx {
                t.kb_assets = keyboard_assets(&mut g.ui, &g.device, &g.queue, &self.game.scene_dir, &tune).map_err(|e| log::warn!("keyboard: {e:#}")).ok();
            }
        }
        t.options_link = Some(Paused::cheat_codes(&tune, lang, &self.game.strings));
        t.kb = Some(NameKeyboard::for_cheats(&tune, lang, &self.args.settings.cheat_hotkeys));
        t.cheat_timer = 0.0;
    }

    /// One MenuCheats update (FUN_0034A7A0, events FUN_0034A738): the keyboard takes the pad and typed characters;
    /// an accepted text (trimmed, FUN_00586110) goes to FUN_0034A4B0 (cheats::lookup), a match applies its effect,
    /// clears the text and shows `CC_OK` for 3 s, none shows `Sorry` for 1 s; the keyboard's cancel clears the text
    /// and stays; the message hides once its time has run out; triangle (−0x3FFFF447) goes back to the options
    /// screen (FUN_0033A270; the deactivation FUN_0034A3A0 hides the keyboard and the message).
    fn update_cheat_codes(&mut self, pressed: u32, dt: f32) {
        let typed: Vec<char> = std::mem::take(&mut self.typed);
        let Some(t) = &mut self.title else { return };
        let (Some(nk), Some(a)) = (&mut t.kb, &mut t.options_link) else { return };
        a.step(dt, 0);
        if pressed & 0x10 != 0 {
            t.kb = None;
            t.options_link = None;
            t.prev_pad = u32::MAX;
            return;
        }
        nk.kb.step_warning(dt);
        nk.kb.pad(pressed);
        for c in typed {
            nk.kb.typed(c);
        }
        // A hotkey stored in set mode goes into the profile's options (FUN_004BBEF8), here the settings file.
        let stored = nk.kb.stored.take();
        let mut entered = None;
        if nk.kb.accepted {
            nk.kb.accepted = false;
            entered = Some(nk.kb.text.trim_matches(' ').to_string());
        } else if nk.kb.cancelled {
            nk.kb.set_text("");
            nk.kb.cancelled = false;
        }
        if let Some(text) = entered {
            let found = cheats::lookup(&text);
            if found.is_some() {
                nk.kb.set_text("");
            }
            let (id, secs) = frontend::cheat_message(found.is_some());
            log::info!("cheat codes: {text:?} -> {found:?}");
            if let Some((_, shown)) = &mut a.help {
                *shown = Some(id.to_string());
            }
            t.cheat_timer = secs;
            if let Some(c) = found {
                if let Some(note) = self.game.apply_cheat(c) {
                    log::info!("cheat codes: {note}");
                }
            }
        }
        if let Some((i, code)) = stored {
            log::info!("cheat codes: hotkey {i} = {code:?}");
            let h = &mut self.args.settings.cheat_hotkeys;
            if h.len() <= i {
                h.resize(i + 1, String::new());
            }
            h[i] = code;
            self.args.settings.save();
        }
        let Some(t) = &mut self.title else { return };
        let Some(a) = &mut t.options_link else { return };
        if let Some((_, shown)) = &mut a.help {
            if t.cheat_timer <= 0.0 {
                *shown = None;
            } else if shown.is_some() {
                t.cheat_timer -= dt;
            }
        }
    }

    /// MenuCareer's `KB_EnterNickname` (screen 0x3E): MenuNickname with the keyboard holding the nickname.
    fn open_nickname(&mut self) {
        let Some(tune) = self.game.tune_dir.clone() else { return };
        let tune = std::path::PathBuf::from(tune);
        let lang = self.args.settings.lang();
        let nickname = self.game.save.as_ref().map_or(self.game.nickname.clone(), |s| s.nickname().to_string());
        log::info!("career menu: nickname {nickname:?}");
        let Some(t) = &mut self.title else { return };
        if t.kb_assets.is_none() {
            if let Some(g) = &mut self.gfx {
                t.kb_assets = keyboard_assets(&mut g.ui, &g.device, &g.queue, &self.game.scene_dir, &tune).map_err(|e| log::warn!("keyboard: {e:#}")).ok();
            }
        }
        t.options_link = Some(Paused::nickname(&tune, lang, &self.game.strings));
        t.kb = Some(NameKeyboard::for_nickname(&tune, lang, &nickname));
    }

    /// One MenuNickname update (FUN_00357628, events FUN_003575B0): the keyboard takes the pad and typed characters;
    /// an accepted text is trimmed (FUN_00586110) and, longer than one character, becomes the nickname
    /// (FUN_004BB890: when it differs, options +0x343 = 0, the copy, the options marked changed; here the save is
    /// written); the screen stays. The keyboard's cancel clears the text; triangle (−0x3FFFF447) goes back to the
    /// career menu (FUN_0033A270; the deactivation FUN_00357550 hides the keyboard).
    fn update_nickname(&mut self, pressed: u32, dt: f32) {
        let typed: Vec<char> = std::mem::take(&mut self.typed);
        let Some(t) = &mut self.title else { return };
        let (Some(nk), Some(a)) = (&mut t.kb, &mut t.options_link) else { return };
        a.step(dt, 0);
        if pressed & 0x10 != 0 {
            t.kb = None;
            t.options_link = None;
            return;
        }
        nk.kb.step_warning(dt);
        nk.kb.pad(pressed);
        for c in typed {
            nk.kb.typed(c);
        }
        if nk.kb.cancelled {
            nk.kb.set_text("");
            nk.kb.cancelled = false;
        }
        if !nk.kb.accepted {
            return;
        }
        nk.kb.accepted = false;
        let text = nk.kb.text.trim_matches(' ').to_string();
        if !frontend::nickname_accepted(&text) {
            return;
        }
        match &mut self.game.save {
            Some(s) if s.nickname() != text => {
                s.nickname = Some(text.clone());
                log::info!("nickname: {text:?}");
                // FUN_004BBFE8 marks the options changed; the engine writes the save at once.
                self.game.save_changed = true;
                self.game.store_save("nickname");
            }
            Some(_) => {}
            // Without a profile the options keep it for the session.
            None => self.game.nickname = text,
        }
    }

    /// One MenuCareer update (events FUN_003491C0 → MenuSimple's): up / down move, left / right step the city
    /// (the garage's car step needs garage slots, S-01), triangle goes back to the main menu, cross on Continue
    /// (FUN_003496C8) starts the career session (the engine's loaded game); the garage, nickname and dealership
    /// screens are not ported.
    fn update_career(&mut self, pressed: u32, dt: f32) {
        if self.title.as_ref().is_some_and(|t| t.kb.is_some() && t.options_link.is_some()) {
            self.update_nickname(pressed, dt);
            return;
        }
        let Some(c) = self.title.as_mut().and_then(|t| t.career.as_mut()) else { return };
        if let Some(s) = &mut c.stats {
            s.screen.step(dt, 0);
            s.list.step(dt);
            if s.event(pressed, &self.game.stats) {
                c.stats = None;
            }
            return;
        }
        if pressed & 0x1000 != 0 {
            c.screen.menu.up();
        }
        if pressed & 0x4000 != 0 {
            c.screen.menu.down();
        }
        let dir = if pressed & 0x8000 != 0 { -1 } else if pressed & 0x2000 != 0 { 1 } else { 0 };
        if c.screen.menu.side(dir) && c.screen.menu.action() == Some(pause::Action::CareerCity) {
            c.ctx.city = frontend::step_career_city(c.ctx.city, dir, &c.ctx.city_rule);
            c.rebuild();
        }
        c.screen.step(dt, 0);
        if pressed & 0x10 != 0 {
            if let Some(t) = &mut self.title {
                t.career = None;
            }
            return;
        }
        if pressed & 0x40 != 0 {
            match c.screen.menu.action() {
                Some(pause::Action::CareerContinue) => {
                    let city = if c.ctx.tokyo { 3 } else { c.ctx.city as i32 };
                    log::info!("career menu: continue in city {city}");
                    self.career_tokyo = c.ctx.tokyo;
                    self.career_continue(city);
                }
                Some(pause::Action::EnterNickname) => self.open_nickname(),
                Some(pause::Action::StatsDisplay) => match StatsMenu::open(&self.args, &mut self.game) {
                    Ok(s) => c.stats = Some(s),
                    Err(e) => log::warn!("stats screen: {e:#}"),
                },
                a => log::info!("career menu: {a:?} is not ported yet"),
            }
        }
    }

    /// MenuCareer's Continue (FUN_003496C8) past the menu: the career city set and the career started in it
    /// (FUN_004C0270(career +0x50)) through FUN_004C0898 (the root reset), FUN_004BFB88 (the update) and FUN_004C00D0
    /// (the root left for the game state it asked for, `career_next`). The career is made the first time (a fresh
    /// one: the port keeps no career save yet, S-01; its seed the clock, as FUN_004BF768's). The garage start (no cars
    /// with `GoToGarage` / `GarageAtCareerStart` retired, FUN_003498C8) and the cop-car help box wait on C-01; the
    /// career is loaded from the profile's stream (`Save::career`) when it has one, and not yet written back.
    fn career_continue(&mut self, city: i32) {
        self.career_load();
        self.career_start(city);
    }

    /// The career (FUN_004BF990 at the first Continue): loaded once from the tunes, with the profile's career stream
    /// when it has one.
    fn career_load(&mut self) {
        if self.career.is_none() {
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as i32).unwrap_or(1);
            match self.game.tune_dir.as_deref().map(|t| career_root::Career::load(std::path::Path::new(t), seed)) {
                Some(Ok(mut c)) => {
                    // FUN_004BF990: the profile's career stream, when it has one (its statistics become the game's).
                    // Without one the career's reset seeds its records into the game's table where they are missing
                    // (the profile's records stay: the PS2 resets the career when the profile is made, the port at
                    // its first Continue).
                    if let Some(mut f) = self.game.save.as_ref().and_then(|s| s.career()) {
                        c.load_save(&mut f, false);
                        self.game.stats = std::mem::take(&mut c.kb.stats);
                    } else {
                        for (k, v, _) in std::mem::take(&mut c.kb.stats.records) {
                            let (name, sid) = stats::name_of(k);
                            self.game.stats.record_id(&name, sid, stats::Mode::SetOnce, v);
                        }
                    }
                    self.career = Some(c);
                }
                Some(Err(e)) => log::warn!("career: {e:#}"),
                None => log::warn!("career: no tune folder"),
            }
        }
    }

    fn career_start(&mut self, city: i32) {
        let cars = self.game.save.as_ref().map_or(0, |s| s.garage().slots.len());
        let started = self.career_call(|c| {
            c.world.owned_cars = cars.min(30) as u8;
            c.root.reset();
            let (kb, root) = (&mut c.kb, &mut c.root);
            root.cruise(kb, city);
            c.update();
            c.leave();
        });
        if started.is_none() {
            return;
        }
        self.title = None;
        self.last = Instant::now();
        self.career_next();
    }

    /// The game state the career root left for (`Career::leave`, root +0x24; FUN_001A9780's switch): 5 its movie
    /// (queued; its end is `career_movie_done`), 4 its race (`career_race`), 3 the cruise of its city
    /// (`career_cruise`), 1 the city menu: FUN_004C00D0's requests 8 and 0x16 (app state 7, FUN_001A5B08) enter the
    /// front end at DAT_00617984, which every path to state 1 sets to 2 (the garage's exit FUN_00332220, Go to Menus
    /// FUN_0033BF48): MenuCareer (screen 0x1C, `open_career_menu`); 7 the garage (request 0x12: app state 5,
    /// FUN_001A6470 with DAT_00619B00 = 5, `career_garage`).
    fn career_next(&mut self) {
        let Some(c) = &mut self.career else { return };
        let out = std::mem::take(&mut c.out);
        let state = c.root.left_state;
        log::info!("career: state {state}, {out:?}");
        match state {
            5 => {
                let Some(name) = out.iter().rev().find_map(|e| if let taskmgr::Effect::Movie(n) = e { Some(n.clone()) } else { None }) else { return };
                self.movie_queue.push_back(name);
                self.career_movie = true;
            }
            4 => self.career_race(),
            3 => {
                let city = out.iter().rev().find_map(|e| if let taskmgr::Effect::Cruise(c) = e { Some(*c) } else { None }).unwrap_or(c.kb.city);
                self.career_cruise(city);
            }
            1 => self.open_career_menu(),
            7 => self.career_garage(),
            s => {
                log::info!("career: state {s} is not a game state");
                self.title = Some(Title::new(&self.args, self.game.strings.get("Press_Start")));
                self.open_main_menu();
            }
        }
    }

    /// FUN_001A9780's career part after a movie the root ran: the root torn down (`teardown`), the movie reported
    /// (FUN_004C0078), the career updated and left for its next state.
    fn career_movie_done(&mut self) {
        let done = self.career_call(|c| {
            c.teardown();
            c.movie_done();
            c.update();
            c.leave();
        });
        if done.is_some() {
            self.career_next();
        }
    }

    /// FUN_001AB138's career part for the current race record (FUN_004C7D28): the pack's kind and the texts.
fn career_load_screen(c: &career_root::Career) -> (loadscreen::CareerRace, loadscreen::CareerTexts) {
    use loadscreen::{CareerRace, CareerTexts};
    let mut texts = CareerTexts { event: 1, events: 1, ..Default::default() };
    let Some(o) = c.kb.find_open(c.kb.current).map(|i| &c.kb.open[i]) else { return (CareerRace::Filler, texts) };
    texts.prize = Some(o.prize);
    let race = if o.is_filler() {
        texts.reward = 1;
        CareerRace::Filler
    } else if 0 <= o.r.side_quest {
        let k = o.r.side_quest as usize;
        // +0x85 the class name (0x639200), +0x95 `ls_<class>` (0x619A40), +99 / +100 FUN_004D1160 + 1 / FUN_004D1120.
        texts.class = ["culture", "suv", "performance", "luxury", "muscle", "chopper", "sportbike"].get(k).copied().unwrap_or_default().into();
        texts.class_club = hud::VEHICLE_CLASSES.get(k).map(|n| format!("ls_{n}")).unwrap_or_default();
        texts.event = c.flow.side_quests.class_beaten(&c.kb, k) + 1;
        texts.events = c.flow.side_quests.class_total(k);
        texts.reward = 3;
        CareerRace::Class(k)
    } else if o.r.hookman == -1 {
        let (ty, inst) = kb::TaskNames::names(&c.tasks, o.task_type, o.task);
        if ty.eq_ignore_ascii_case("Tournament") || ty.eq_ignore_ascii_case("TokyoTournament") {
            // +0x75 the instance's text, +99 / +100 the races up to the task's sequence index and all its races
            // (FUN_004D39C0 → FUN_004AA9B8 / FUN_004AA998).
            texts.tournament = inst.clone();
            if let Some(t) = c.tasks.running.iter().find_map(|r| match &r.task {
                taskmgr::Task::Tournament(t) if r.ty == o.task_type && r.inst == o.task as usize => Some(&t.t),
                _ => None,
            }) {
                texts.event = t.def.sequence.iter().take(t.index + 1).filter(|e| !e.movie).count() as i32;
                texts.events = t.def.race_count() as i32;
            }
            texts.reward = 3;
        }
        CareerRace::Task(ty, inst)
    } else {
        // +0x65 the hookman's text, +99 its races beaten + 1 (FUN_004C8A78 / FUN_004C8AA0 +0x0C), +100 its `NumRaces`.
        let name = c.t.hookmen.get(o.r.city as usize).and_then(|h| h.get(o.r.hookman as usize)).cloned().unwrap_or_default();
        texts.hookman = name.clone();
        texts.event = c.kb.find_hookman(o.r.city as i32, o.r.hookman as i16).map_or(0, |k| c.kb.p.hookman_progress[k].2 as i32) + 1;
        texts.events = c.t.hook_recs.get(o.r.city as usize).and_then(|l| l.get(o.r.hookman as usize)).map_or(0, |h| h.num_races as i32);
        texts.reward = 1;
        CareerRace::Hookman(name)
    };
    (race, texts)
}

/// The scene of a city in the cruise conditions' time and weather (`career::TIMES` / `WEATHERS`).
    fn career_scene(&self, city: i32, time: u32, weather: u32) -> String {
        let name = career::CITIES.get(city.max(0) as usize).copied().unwrap_or("sd");
        let t = career::TIMES.get(time as usize).copied().unwrap_or("midnight");
        let w = career::WEATHERS.get(weather as usize).copied().unwrap_or("clear");
        variant_scene(&self.args.scene, name, t, w)
    }

    /// The player's car for a career load: the garage's current slot (DAT_006E08FD), else the one given.
    fn career_car(&mut self, scene: &str) {
        let slot = self.game.save.as_ref().and_then(|s| {
            let g = s.garage();
            g.slots.get(g.current as usize).cloned()
        });
        // The slot's configuration record: the `.carcfg` it came from, else the car's stock one.
        if let Some(s) = &slot {
            self.args.carcfg = s.config.clone();
        }
        if let Some(vp) = slot.map(|s| s.car) {
            let dir = std::path::Path::new(scene).parent().unwrap_or(std::path::Path::new(""));
            let path = data::resolve_glb(Some(dir), &vp);
            if std::path::Path::new(&path).is_file() {
                self.args.car = Some(path);
            }
        }
        self.args.collision = data::collision_for(scene).filter(|c| std::path::Path::new(c).is_file());
        self.args.profile = self.game.save.as_ref().map(|s| s.profile.clone());
    }

    /// The career's race (state 4): the race set-up block the entry filled (`Career::session`, DAT_00619B14: the
    /// city's `.loc` race, the conditions' time and weather, the mediator's racer slots) loaded as a race from the
    /// front end (FUN_001A6798). The results going back to `Career::event` are open (G-04).
    fn career_race(&mut self) {
        let Some(c) = &self.career else { return };
        let Some(s) = c.session.clone() else {
            log::warn!("career: race without a set-up block");
            return;
        };
        let Some(name) = c.t.races.get(s.city.max(0) as usize).and_then(|l| l.get(s.race.max(0) as usize)).cloned() else {
            log::warn!("career: race {} of city {} not in the tables", s.race, s.city);
            return;
        };
        let file = name.rsplit(['\\', '/']).next().unwrap_or(&name).to_string();
        let slots = s.slots.iter().map(|x| x.as_ref().and_then(|x| Some((c.t.vehicles.get(x.car as usize)?.clone(), x.config.clone(), (x.upgrade.max(0) as f32) / 100.0)))).collect();
        let scene = self.career_scene(s.city, s.time, s.weather);
        log::info!("career race {file} ({scene}), slots {slots:?}");
        self.args.race_setup = Some(ArcadeRaceSetup { mask: s.mask, slots });
        self.args.career_difficulty = c.kb.find_open(c.kb.current).map(|i| {
            let o = &c.kb.open[i];
            (o.career_order as i32, difficulty::career_flow(o.r.side_quest, o.task_type, o.r.hookman), o.r.retry_score, o.r.target_retry_score, o.r.difficulty / o.r.default_difficulty)
        });
        self.args.career_load = Some(Self::career_load_screen(c));
        self.args.career_logos = Self::career_logos(c, s.city);
        self.args.race = Some(file);
        self.args.laps = None;
        self.args.last_man_out = false;
        self.args.point_limit = None;
        // Session +0x0C / +0x10: the traffic and ped levels (4 = the race's own; 0 for autocross).
        self.args.traffic = Some(s.f0c);
        self.args.starter = s.starter;
        self.args.session_cops = s.cops;
        self.args.session_nitros = s.nitros;
        self.args.career_cruise = false;
        self.args.garage = false;
        self.args.hookman_cars = None;
        self.args.hookman_speech = None;
        self.args.hookman_difficulty = None;
        self.args.autocross_cars = (s.race_type == 21).then(|| (0..s.racers.clamp(0, 8) as usize).map(|j| s.slots.get(j).and_then(|x| x.as_ref()).map_or(-1, |x| x.car)).collect());
        self.args.opponents = None;
        self.career_car(&scene);
        self.args.scene = scene;
        self.career_session = true;
        self.begin_loading(self.args.clone(), false);
    }

    /// The session city's logo word (FUN_00397CB8 reads the profile's +0xAD4 + 4 · city).
    fn career_logos(c: &career_root::Career, city: i32) -> Option<(usize, u32)> {
        let city = usize::try_from(city).ok().filter(|&k| k < c.kb.p.logos.len())?;
        Some((city, c.kb.p.logos[city]))
    }

    /// The career's cruise (state 3): the city's free roam (no race) in the conditions' time and weather.
    fn career_cruise(&mut self, city: i32) {
        let Some(c) = &self.career else { return };
        let scene = self.career_scene(city, c.conditions.time, c.conditions.weather);
        log::info!("career cruise in {scene}");
        self.args.career_difficulty = None;
        self.args.career_logos = Self::career_logos(c, city);
        self.args.career_load = None;
        self.args.race = None;
        self.args.race_setup = None;
        self.args.laps = None;
        self.args.last_man_out = false;
        self.args.point_limit = None;
        self.args.traffic = None;
        self.args.powerups = None;
        self.args.starter = true;
        self.args.autocross_cars = None;
        self.args.session_cops = 100;
        self.args.session_nitros = 100;
        self.args.career_cruise = true;
        // The `.loc` name (`cruise\easy\…`) by its file, as `career_race` loads.
        self.args.cruise_base = c.t.cruise_race(city as usize).map(|n| n.rsplit(['\\', '/']).next().unwrap_or(n).to_string());
        self.args.garage = false;
        let cars = cruise::hookman_cars(&c.t, &c.kb, city as i8);
        log::info!(
            "career cruise: {} hookman cars from {} open and {} put-aside races ({} with a cruise race name)",
            cars.len(),
            c.kb.open.len(),
            c.kb.put_aside.len(),
            c.kb.open.iter().chain(c.kb.put_aside.iter().map(|p| &p.o)).filter(|o| o.cruise_name != -1).count()
        );
        self.args.hookman_cars = Some((c.kb.p.career_order, cars));
        // FUN_001B91F8: the open races in the session's city (record +4 = `CurrentCareerCity` +0x50) and the put-aside
        // ones of purpose 2 (FUN_004CA648; any city), each with a hookman (+5 ≠ −1), name from the city's list.
        let open = c.kb.open.iter().filter(|o| o.r.city as i32 == c.kb.city);
        let put = c.kb.put_aside.iter().filter(|p| p.purpose == 2).map(|p| &p.o);
        self.args.hookman_speech = Some(
            open.chain(put)
                .filter(|o| o.r.hookman != -1)
                .filter_map(|o| c.t.hookmen.get(o.r.city as usize)?.get(o.r.hookman as usize).map(|n| (o.r.city as i32, o.r.hookman as i32, n.clone())))
                .collect(),
        );
        let ratio = c.career_difficulty((city == 3) as i32) / c.order_difficulty(c.kb.p.career_order as i32);
        let fade = c.kb.current_index().map(|i| (c.kb.open[i].r.retry_score, c.kb.open[i].r.target_retry_score));
        self.args.hookman_difficulty = Some((ratio, fade));
        self.args.opponents = None;
        self.career_car(&scene);
        self.args.scene = scene;
        self.career_session = true;
        self.begin_loading(self.args.clone(), false);
    }

    /// The career's garage (root state 7): FUN_004C00D0's request 0x12, app state 5 (FUN_001A6470: DAT_00619B00 = 5,
    /// the game states reloaded) over the career city in the conditions' time and weather, with the garage's current
    /// car at the garage spot (`--garage`, customisation.md "Where the garage runs").
    fn career_garage(&mut self) {
        let Some(c) = &self.career else { return };
        let city = c.kb.city;
        let scene = self.career_scene(city, c.conditions.time, c.conditions.weather);
        log::info!("career garage in {scene}");
        self.args.career_difficulty = None;
        self.args.career_logos = None;
        self.args.career_load = None;
        self.args.race = None;
        self.args.race_setup = None;
        self.args.laps = None;
        self.args.last_man_out = false;
        self.args.point_limit = None;
        self.args.traffic = None;
        self.args.powerups = None;
        self.args.autocross_cars = None;
        self.args.career_cruise = false;
        self.args.hookman_cars = None;
        self.args.hookman_difficulty = None;
        self.args.opponents = None;
        self.args.garage = true;
        self.args.garage_view = None;
        self.career_car(&scene);
        self.args.scene = scene;
        self.career_session = true;
        self.begin_loading(self.args.clone(), false);
    }

    /// A call into the career with the statistics table it shares with the game (career +0xAC8 is the recorder
    /// DAT_00619DF8): the game's table is the career's for the call.
    fn career_call<R>(&mut self, f: impl FnOnce(&mut career_root::Career) -> R) -> Option<R> {
        let c = self.career.as_mut()?;
        c.kb.stats = std::mem::take(&mut self.game.stats);
        let r = f(c);
        self.game.stats = std::mem::take(&mut c.kb.stats);
        self.game.career_changed = c.root.changed;
        Some(r)
    }

    /// The race-end save point in a career session (FUN_003EE418 → FUN_001B0068's `SaveCareerData`, FUN_001B0140):
    /// the career's stream (FUN_004BFB10, the play time since the last save added to `ghTP` and cleared) and the
    /// save game select's slot bytes (the overall percentage, `CurrentCareerCity`) go into the profile's save, which
    /// is written; the career's changed byte is cleared (FUN_001B0140).
    fn career_save(&mut self, why: &str) {
        let hours = self.game.play_time / 3600.0;
        let Some((f, percent, city)) = self.career_call(|c| {
            let f = c.save(hours);
            c.root.changed = false;
            (f, c.percent[2], c.kb.city)
        }) else {
            return;
        };
        self.game.play_time = 0.0;
        self.game.career_changed = false;
        if let Some(s) = &mut self.game.save {
            s.set_career(&f);
            s.set_slot(percent, city.max(0) as u32);
        }
        self.game.store_save(why);
    }

    /// FUN_003DDBB8 (outside the replay): a race's result `e` (0 won, 1 finished otherwise, 3 restarted) goes to
    /// the career (FUN_004BFD60) in a career session the first time (race +0x0D clear) or when it is above 1; then
    /// the statistics FUN_003DDC70, which run only the first time (`Game::race_stats`); the first report marks the
    /// career changed (+0x20, also set by FUN_003DDC70). The race's score object (root +0x1C) is not passed.
    /// FUN_003DD8A8 (race state 6's enter, career, outside the replay, once: race +0x0E): the places
    /// (FUN_003DBD20, the port's `places`), the prize for the player's place of the vehicles less the players plus 1
    /// (`Career::pay_race`), added to the money +0xAC0 and recorded as `k$CE` (mode 0).
    fn race_pay(&mut self) {
        if !self.game.career_session {
            return;
        }
        let rank = self.game.places.first().copied().unwrap_or(1) as i32;
        // FUN_003D9FE0 + 1: the vehicle list (the local players and the competitor AI racers, FUN_0051B290) less the
        // players, plus 1.
        let vehicles = 1 + self.game.opponents.iter().filter(|o| o.competitor).count() as i32;
        let last = vehicles - self.args.players.max(1) as i32 + 1;
        let strings = &self.game.strings;
        let Some(c) = &mut self.career else { return };
        let prize = c.pay_race(rank, last, &|id: &str| strings.get(id).to_string());
        c.kb.money += prize;
        log::info!("race pay: place {rank} of {last}, prize {prize}, money {}, title {:?}", c.kb.money, c.race_title);
        self.game.stats.record("k$CE", stats::Mode::Add, stats::Value::Int(prize));
    }

    fn race_result(&mut self, e: i32) {
        let first = !self.game.race_reported;
        log::info!("race result {e}");
        if self.game.career_session && self.career.is_some() {
            let score = self.race_score(e);
            self.career_call(|c| {
                if first || 1 < e {
                    c.event(e, score);
                }
            });
        }
        if first {
            self.game.race_stats(e);
            self.game.career_changed = true;
            if let Some(c) = &mut self.career {
                c.root.changed = true;
            }
        }
        self.game.race_reported = true;
    }

    /// One arcade update: up / down move, left / right change the selected value (MenuSimple's events
    /// −0x3FFFF444 / −0x3FFFF443 call the item's action with −1 / 1), triangle goes back to the main menu
    /// (FUN_003802C0: screen 0x19 sets the set-up's racers to 1 and FUN_0033A270(0)), cross takes the race
    /// (FUN_0033E298: the set-up loads the named race, FUN_004BE370, and the screen 0x1A MenuCustom follows; until
    /// MenuCustom is ported the race loads straight away).
    fn update_arcade(&mut self, pressed: u32, dt: f32) {
        let Some(a) = self.title.as_mut().and_then(|t| t.arcade.as_mut()) else { return };
        // MenuArcade's events (FUN_0033D2D0): with the help box shown cross, triangle and select close it and
        // nothing else reaches the list; select opens it on MenuArcade only.
        if a.help_shown() {
            if pressed & (0x40 | 0x10 | 0x100) != 0 {
                a.toggle_help();
            }
            a.screen.step(dt, 0);
            return;
        }
        if pressed & 0x100 != 0 && a.custom.is_none() {
            a.toggle_help();
            a.screen.step(dt, 0);
            return;
        }
        if pressed & 0x1000 != 0 {
            a.screen.menu.up();
        }
        if pressed & 0x4000 != 0 {
            a.screen.menu.down();
        }
        let dir = if pressed & 0x8000 != 0 { -1 } else if pressed & 0x2000 != 0 { 1 } else { 0 };
        if dir != 0 {
            a.screen.menu.side(dir);
            a.change(dir, &self.game.strings);
        }
        a.screen.step(dt, 0);
        if pressed & 0x10 != 0 {
            // Back from MenuCustomRaceType to MenuCustom, MenuCustom to MenuArcade, or MenuArcade to the main menu
            // (FUN_0033A270(0)).
            if a.race_type.is_some() {
                a.race_type = None;
                a.rebuild();
            } else if a.custom.is_some() {
                a.custom = None;
                a.rebuild();
            } else if let Some(t) = &mut self.title {
                t.arcade = None;
            }
            return;
        }
        if pressed & 0x40 != 0 && a.custom.is_none() {
            a.open_custom();
            return;
        }
        if pressed & 0x40 != 0 && a.race_type.is_none() {
            a.open_race_type();
            return;
        }
        // Cross on MenuCustomRaceType starts the race (FUN_0034C600 → FUN_0034C870 offline), with Last Man Out (set-up
        // +0x46, `lastman`).
        if pressed & 0x40 != 0 {
            let Some((race, scene)) = a.race(&self.args.scene) else { return };
            let laps = a.laps();
            log::info!("arcade: {race:?} ({scene}), laps {laps}");
            self.args.race = race;
            self.args.laps = Some(laps);
            self.args.last_man_out = a.race_type.is_some_and(|t| t.last_man_out);
            // FUN_0034C870 copies the set-up (its limit +0x2C) to the session.
            self.args.point_limit = Some(a.battle.limit);
            // The race reload builds the game from the arguments: the profile chosen in the front end goes with it
            // (its racer name is the nickname).
            self.args.profile = self.game.save.as_ref().map(|s| s.profile.clone());
            self.args.traffic = a.traffic_option();
            self.args.powerups = a.custom.map(|o| o.powerups);
            self.args.starter = true;
            self.args.autocross_cars = None;
            self.args.session_cops = 100;
            self.args.session_nitros = 100;
            self.args.career_cruise = false;
            self.args.garage = false;
            self.args.hookman_cars = None;
        self.args.hookman_difficulty = None;
            self.args.opponents = a.opponent_option();
            let weather = if scene.contains("_rainy") { 2 } else { 0 };
            self.args.race_setup = self.game.tune_dir.as_deref().and_then(|t| a.race_setup(&self.game, std::path::Path::new(t), weather));
            if let Some(car) = a.car_path(&scene) {
                log::info!("arcade car {car}");
                self.args.carcfg = a.car_config();
                if self.args.collision.is_none() {
                    self.args.collision = data::collision_for(&scene).filter(|c| std::path::Path::new(c).is_file());
                }
                self.args.car = Some(car);
            }
            self.args.scene = scene;
            self.title = None;
            self.career_session = false;
            self.args.career_difficulty = None;
            self.args.career_logos = None;
            self.args.career_load = None;
            self.begin_loading(self.args.clone(), false);
        }
    }

    /// The front end's sounds (audio.md "Front-end, garage and race-editor music", "Event slots"): entering the front
    /// end (FUN_001BE628) starts the `Frontend` mix event and the `frontend` music list, leaving it (FUN_001BE9A0)
    /// stops both; here the front end is the title and
    /// its menus while no movie plays (a movie is its own app state, K-04).
    fn sync_front_end_music(&mut self) {
        let on = self.title.is_some() && self.movie.is_none() && self.loading.is_none();
        if on == self.fe_music {
            return;
        }
        self.fe_music = on;
        if let Some(s) = &mut self.sound {
            // FUN_001BE628 runs FUN_002078D8 before posting music event 2; FUN_001BE9A0 posts event 3 before FUN_00207980.
            if on {
                s.front_end_sounds();
                s.music_front_end();
            } else {
                s.music_leave_list();
                s.front_end_sounds_off();
            }
        }
    }

    /// One key event (the window's, or `--input-script`'s): `key` the physical key, `text` what it types. True when
    /// the app should exit (Escape outside the front end).
    fn key_input(&mut self, key: Option<KeyCode>, pressed: bool, repeat: bool, text: Option<&str>) -> bool {
            // On the keyboard screen Delete is square (clear the action's keys).
            if pressed
                && key == Some(KeyCode::Delete)
                && self.title.as_ref().is_some_and(|t| t.keys_cfg.is_some_and(|(c, _)| c.is_none()))
            {
                self.update_key_config(0x80, 0.0);
                return false;
            }
            // The keyboard screen waiting for a key takes the next press.
            if pressed
                && !repeat
                && self.title.as_ref().is_some_and(|t| t.keys_cfg.is_some_and(|(c, _)| c.is_some()))
            {
                if let Some(code) = key {
                    self.key_config_capture(code);
                }
                return false;
            }
            // The name keyboard takes the keys while it is up: characters through its typed path (FUN_00583F10:
            // Backspace 8, Enter 10, Escape 27), the arrows as up / down / left / right (hudKeyboardInput's
            // PC keys DIK 0xC8 / 0xD0 / 0xCB / 0xCD, slots 4..7).
            if pressed && self.title.as_ref().is_some_and(|t| t.kb.is_some()) {
                let arrow = match key {
                    Some(KeyCode::ArrowUp) => 0x1000,
                    Some(KeyCode::ArrowDown) => 0x4000,
                    Some(KeyCode::ArrowLeft) => 0x8000,
                    Some(KeyCode::ArrowRight) => 0x2000,
                    _ => 0,
                };
                if let Some(nk) = self.title.as_mut().and_then(|t| t.kb.as_mut()) {
                    if arrow != 0 {
                        nk.kb.pad(arrow);
                    }
                }
                match key {
                    Some(KeyCode::Backspace) => self.typed.push('\u{8}'),
                    Some(KeyCode::Enter | KeyCode::NumpadEnter) => self.typed.push('\n'),
                    Some(KeyCode::Escape) => self.typed.push('\u{1b}'),
                    _ if arrow == 0 => self.typed.extend(text.unwrap_or("").chars().filter(|c| !c.is_control())),
                    _ => {}
                }
                return false;
            }
            if let Some(code) = key {
                let opening = code == KeyCode::Backquote && !repeat;
                if self.movie.is_none() && pressed && (self.console.open || opening) {
                    self.console_key(code, text);
                    return false;
                }
                match pressed {
                    _ if self.movie.is_some() => {
                        // Mapped keys feed the movie skip test as pad changes (Input::movie_key: PAUSE = start,
                        // POPUP_SELECT = cross, from pc_controls_keyboard_only.map).
                        if let (false, Some(bits)) = (repeat, self.input.movie_key(code)) {
                            self.movie_keys.changed = true;
                            if pressed {
                                self.movie_keys.pressed |= bits;
                            }
                        }
                    }
                    true => {
                        // PAUSE toggles the pause menu; POPUP_UP / POPUP_DOWN / POPUP_SELECT / POPUP_BACK drive it
                        // as the pad's bits (pause_press).
                        if !repeat && self.loading.is_none() && self.title.is_none() {
                            if self.input.bound("PAUSE", code) {
                                self.toggle_pause();
                            } else if self.game.replaying && self.pause.is_none() {
                                // The replay's pad controls from the keyboard's menu keys (GU-122): POPUP_SELECT as
                                // cross (start / stop), POPUP_BACK as triangle (camera).
                                let bits = [("POPUP_SELECT", 0x40), ("POPUP_BACK", 0x10)];
                                self.replay_keys |= bits.iter().filter(|(a, _)| self.input.bound(a, code)).fold(0, |w, (_, b)| w | b);
                            } else if self.pause.is_some() {
                                let bits = [("POPUP_UP", 0x1000), ("POPUP_DOWN", 0x4000), ("POPUP_SELECT", 0x40), ("POPUP_BACK", 0x10), ("POPUP_LEFT", 0x8000), ("POPUP_RIGHT", 0x2000)];
                                let bit = bits.iter().filter(|(a, _)| self.input.bound(a, code)).fold(0, |w, (_, b)| w | b);
                                self.pause_press(bit);
                            }
                        }
                        match code {
                            // On the front end Escape is a back key (Input::menu_keys).
                            KeyCode::Escape if self.title.is_none() => return true,
                            KeyCode::F3 if !repeat => self.overlay = !self.overlay,
                            // Debug teleports (E-09): F5 cycles the car through the city's `.reset` points, F6 drops
                            // it below the fly camera.
                            KeyCode::F5 | KeyCode::F6 if !repeat => self.game.teleport(code == KeyCode::F6),
                            KeyCode::KeyP => {
                                let c = self.game.fly;
                                println!("--cam {:.1},{:.1},{:.1},{:.3},{:.3}", c.position.x, c.position.y, c.position.z, c.yaw, c.pitch);
                            }
                            KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 | KeyCode::KeyT | KeyCode::KeyY if !repeat && self.loading.is_none() && self.pending_switch.is_none() => {
                                if let Some(v) = self.game.next_variant(code) {
                                    self.start_switch(v);
                                }
                            }
                            KeyCode::KeyM if !repeat => {
                                if let Some(s) = &mut self.sound {
                                    s.next_track();
                                }
                            }
                            KeyCode::KeyN if !repeat => {
                                if let Some(s) = &mut self.sound {
                                    s.toggle_music();
                                }
                            }
                            KeyCode::F2 if self.game.chase.is_some() && !repeat => {
                                self.game.use_chase = !self.game.use_chase;
                                if !self.game.use_chase {
                                    if let Some(chase) = &self.game.chase {
                                        let d = chase.forward();
                                        self.game.fly = FlyCamera { position: chase.render_position, yaw: (-d.x).atan2(-d.z), pitch: d.y.asin(), fov: 60.0 };
                                    }
                                }
                            }
                            _ => {}
                        }
                        self.keys.insert(code);
                    }
                    false => {
                        self.keys.remove(&code);
                    }
                }
            }
        false
    }

    /// The `--input-script` events that are due (their releases follow 0.1 s later), through the window's handlers.
    fn run_input_script(&mut self) {
        let now = self.script_start.elapsed().as_secs_f32();
        while self.args.input_script.first().is_some_and(|(t, _)| *t <= now) {
            let (_, e) = self.args.input_script.remove(0);
            log::info!("input script: {e:?}");
            match e {
                ScriptEvent::Key(code, pressed) => {
                    if self.key_input(Some(code), pressed, false, None) {
                        log::info!("input script: exit requested");
                    }
                }
                ScriptEvent::Text(text) => self.typed.extend(text.chars()),
                ScriptEvent::Button(bit, pressed) => {
                    if pressed {
                        self.input.mouse.buttons |= bit;
                    } else {
                        self.input.mouse.buttons &= !bit;
                    }
                }
                ScriptEvent::Move(x, y) => {
                    self.input.mouse.x = x;
                    self.input.mouse.y = y;
                }
                ScriptEvent::Row(i, side) => {
                    let point = self.script_menu().and_then(|m| m.row_point(i, side));
                    match (point, self.gfx.as_ref()) {
                        (Some((fx, fy)), Some(g)) => {
                            let (w, h) = (g.config.width as f32, g.config.height as f32);
                            let (x0, y0, rw, rh) = ui_rect(&self.args.settings, w, h);
                            self.input.mouse.x = (fx / hud::FRAME_W * rw + x0) / w;
                            self.input.mouse.y = (fy / hud::FRAME_H * rh + y0) / h;
                        }
                        _ => log::warn!("input script: no row {i} on the screen"),
                    }
                }
                ScriptEvent::Wheel(lines) => self.wheel += lines,
                ScriptEvent::Pad(bits, pressed) => {
                    let w = self.input.script_pad.unwrap_or(0);
                    self.input.script_pad = Some(if pressed { w | bits } else { w & !bits });
                }
                ScriptEvent::Log => {
                    let state = self.script_menu().map(|m| (m.selected, m.items.iter().map(|it| it.label.to_string()).collect::<Vec<_>>()));
                    let speed = match (&self.game.car, &self.game.world) {
                        (Some(c), Some(w)) => c.speed(w),
                        _ => 0.0,
                    };
                    log::info!("input script: title {} pause {} car {speed:.1} m/s menu {state:?}", self.title.is_some(), self.pause.is_some());
                    if let Some(w) = &self.game.world {
                        if let Some(c) = &self.game.car {
                            let p = w.physics.bodies[c.chassis].translation();
                            log::info!("input script: player at ({:.0}, {:.1}, {:.0})", p.x, p.y, p.z);
                        }
                        for o in &self.game.opponents {
                            let p = w.physics.bodies[o.car.chassis].translation();
                            log::info!("input script: opponent {} {} at ({:.0}, {:.1}, {:.0}) {:.1} m/s", o.id, o.vp, p.x, p.y, p.z, o.car.speed(w));
                        }
                    }
                }
                ScriptEvent::Cruise(city) => {
                    self.career_load();
                    self.title = None;
                    self.career_cruise(city);
                }
                ScriptEvent::Teleport(at, heading) => {
                    let ok = self.game.teleport_to(at, heading.to_radians(), "input script");
                    log::info!("input script: teleport to {at} {}", if ok { "done" } else { "failed (no ground)" });
                }
                ScriptEvent::Continue(city) => {
                    self.career_tokyo = city == 3;
                    self.career_continue(city);
                }
                ScriptEvent::Win => {
                    if let Some((p, c)) = &mut self.game.race {
                        p.won = Some(true);
                        c.finish();
                        self.game.player_won = true;
                        // First place (the pay and the score read the places).
                        if let Some(first) = self.game.places.first_mut() {
                            *first = 1;
                        }
                    } else {
                        log::warn!("input script: win outside a race");
                    }
                }
                ScriptEvent::Quit => std::process::exit(0),
            }
        }
    }

    /// The list scripted row moves point at: the front end's top screen, else the race's pause list.
    fn script_menu(&mut self) -> Option<&mut pause::PauseMenu> {
        if let Some(t) = &mut self.title {
            return title_menu(t);
        }
        self.pause.as_mut().map(|p| &mut p.menu)
    }

    /// One title-screen update: the movie, start / cross (the engine has no save game select yet, U-03 / S-01, so they
    /// go straight into the loaded game), and the 30 s idle replay of `mc3intro` (the legal screen that follows it on
    /// the PS2 is not shown again: the world is already loaded).
    fn load_pause_font(&mut self) {
        if self.pause_font.is_none() {
            if let Some(g) = &mut self.gfx {
                let fonts = self.game.scene_dir.join("strings").join("fonts");
                self.pause_font = font::Font::load(&mut g.ui, &g.device, &g.queue, &fonts, "smallspace").map_err(|e| log::warn!("menu font: {e:#}")).ok();
            }
        }
    }

    /// A MenuConfirm answer (FUN_0034AC50: 1 / 4 yes → FUN_0033BAF0, 2 / 8 no → FUN_0033BA88). Yes to Quit Game
    /// (0x26) releases the profile (the save select's +0x12C, FUN_00577980) and goes back to the title screen
    /// (FUN_0033A270(0x29)); the race editor's and garage's yes (MenuPause FUN_00358318, MenuModeSelect FUN_00353F38)
    /// are not ported and close the box. No closes it (FUN_0033A270(0): back to the screen that asked).
    fn confirm_answer(&mut self, answer: u8) {
        let Some(t) = &mut self.title else { return };
        let Some(c) = t.menu.as_mut().and_then(|m| m.confirm.take()) else { return };
        let yes = matches!(answer, 1 | 4);
        log::info!("message box: {} to {:?}", if yes { "yes" } else { "no" }, c.action);
        if yes && c.action == pause::Action::QuitGame {
            self.game.save = None;
            t.menu = None;
            t.saves = None;
            t.listed.clear();
            t.idle = 0.0;
            t.prev_pad = u32::MAX;
        } else if yes {
            log::info!("message box: {:?} is not ported yet", c.action);
        }
    }

    /// Cross on a MenuLanguage line (FUN_00353700): a language other than the current one (DAT_00619AF8) is stored
    /// (FUN_004BBD40: options +0x560) and becomes the string table's (DAT_006BE888); the screen then goes back
    /// (FUN_0033A270(0)) and the front-end movie's texts are set again (FUN_00321CC0). Here: the `language` setting is
    /// saved, the strings reloaded and the main menu and options screens rebuilt in the new language.
    fn choose_language(&mut self, slot: u8) {
        let code = frontend::LANGUAGES[slot.min(4) as usize];
        if self.args.settings.lang() != code {
            log::info!("language: {code}");
            self.args.settings.language = code.into();
            self.args.settings.save();
            self.game.strings = strings::Strings::load(&self.game.scene_dir.join("strings"), code);
            let lang = self.args.settings.lang();
            if let (Some(tune), Some(t)) = (self.game.tune_dir.clone(), &mut self.title) {
                let tune = std::path::Path::new(&tune);
                if let Some(m) = &mut t.menu {
                    let selected = m.menu.selected;
                    *m = Paused::main_menu(tune, lang, &self.game.main_menu_context());
                    for _ in 0..selected {
                        m.menu.down();
                    }
                }
                if let Some(o) = &mut t.options {
                    let selected = o.menu.selected;
                    *o = Paused::options(tune, lang, &self.game.strings);
                    for _ in 0..selected {
                        o.menu.down();
                    }
                }
            }
            self.load_pause_font();
        }
        if let Some(t) = &mut self.title {
            t.options_link = None;
        }
    }

    /// The main menu (screen 0x14) over the title.
    fn open_main_menu(&mut self) {
        let Some(tune) = self.game.tune_dir.clone() else { return };
        if let Some(t) = &mut self.title {
            t.menu = Some(Paused::main_menu(std::path::Path::new(&tune), self.args.settings.lang(), &self.game.main_menu_context()));
        }
        self.load_pause_font();
    }

    /// The game options' `CM_ManualSave` (FUN_0034FDF0): the save game select in save mode (DAT_006144F5 = 1) over the
    /// game options, its rows the save list (frontend::save_mode_items) of the saves folder's profiles.
    fn open_manual_save(&mut self) {
        let Some(tune) = self.game.tune_dir.clone() else { return };
        let listed = save::Save::dir().map(|d| save::Save::list(&d)).unwrap_or_default();
        let lang = self.args.settings.lang();
        let overwrite = self.game.strings.get("SS_Overwrite").to_string();
        let Some(t) = &mut self.title else { return };
        log::info!("game options: the manual save ({} saves)", listed.len());
        t.saves = Some(Paused::save_mode_select(std::path::Path::new(&tune), lang, &listed, &overwrite));
        t.listed = listed;
        t.save_mode = true;
        t.prev_pad = u32::MAX;
        self.load_pause_font();
    }

    /// The save list's write (FUN_005771D0 in save mode → FUN_00575AB8 → FUN_001B0068): the session's data (the loaded
    /// save, or a new one when the session has none) goes into `path` and becomes the loaded save (FUN_001AFF48, the
    /// autosave name), then the main menu opens (screen 0x14). A typed name (`SS_SaveNewSavegame`) becomes the profile
    /// and the nickname (FUN_004BB7C0, FUN_004BB890). An overwrite passes no name: the PS2's card slot then holds the
    /// session's profile name, but the engine's files are named by their profile, so the slot keeps its name.
    fn manual_save(&mut self, name: &str, path: &std::path::Path, typed: bool) {
        let mut s = self.game.save.clone().unwrap_or_else(|| {
            let mut s = save::Save::new(name);
            if !self.game.nickname.is_empty() {
                s.nickname = Some(self.game.nickname.clone());
            }
            s
        });
        s.profile = name.to_string();
        if typed {
            s.nickname = Some(name.to_string());
        }
        s.set_stats(&self.game.stats);
        if let Err(e) = s.store(path) {
            log::warn!("save list: {e:#}");
            return;
        }
        log::info!("save list: {name} written ({})", path.display());
        self.game.save = Some(s);
        self.game.start_saving = false;
        self.game.save_changed = false;
        self.close_save_list();
        self.open_main_menu();
    }

    /// Leaves the save list and the options screens under it for the main menu.
    fn close_save_list(&mut self) {
        self.args.settings.save();
        let Some(t) = &mut self.title else { return };
        t.saves = None;
        t.save_mode = false;
        t.kb = None;
        t.options = None;
        t.options_link = None;
        t.listed.clear();
        t.prev_pad = u32::MAX;
    }

    /// One MenuSaveGameSelect update (frontend.md "Save game select"): up / down move, triangle goes back to the
    /// title (FUN_0037F380: state 0x0F, FUN_0033A270), cross runs the row's action: a save is loaded (FUN_0037E2D8,
    /// then screen 0x14), `IO_ContinueNoSave` goes on without one (FUN_0037E230, state 0x0E, screen 0x14), and
    /// `SS_CreateNewSavegame` opens the name keyboard (screen 0x11, not ported yet).
    fn update_save_select(&mut self, pressed: u32, dt: f32) {
        if self.title.as_ref().is_some_and(|t| t.kb.is_some()) {
            self.update_name_keyboard(pressed, dt);
            return;
        }
        let Some(t) = &mut self.title else { return };
        let Some(s) = &mut t.saves else { return };
        if let Some(c) = &mut s.confirm {
            if pressed & 0x1000 != 0 {
                c.menu.up();
            }
            if pressed & 0x4000 != 0 {
                c.menu.down();
            }
            let answer = if pressed & (0x40 | 0x800) != 0 {
                match c.menu.action() {
                    Some(pause::Action::Answer(v)) => Some(v),
                    _ => None,
                }
            } else if pressed & 0x10 != 0 {
                frontend::confirm_cancel(&c.menu.items)
            } else {
                None
            };
            s.step(dt, 0);
            let Some(v) = answer else { return };
            let action = s.confirm.take().map(|c| c.action);
            log::info!("message box: {} to {action:?}", if matches!(v, 1 | 4) { "yes" } else { "no" });
            // FUN_0033BAF0 case 2: yes runs FUN_0037E458 and FUN_0037E2D8 (state 3, the save into the slot).
            if let (true, Some(pause::Action::OverwriteSave(i))) = (matches!(v, 1 | 4), action) {
                if let Some(l) = t.listed.get(i) {
                    let (name, path) = (l.save.profile.clone(), l.path.clone());
                    self.manual_save(&name, &path, false);
                }
            }
            return;
        }
        if pressed & 0x1000 != 0 {
            s.menu.up();
        }
        if pressed & 0x4000 != 0 {
            s.menu.down();
        }
        s.step(dt, 0);
        if pressed & 0x10 != 0 && t.save_mode {
            // FUN_0037F380: state 0x0F, the screen goes back (FUN_0033A270) to the game options.
            log::info!("save list: back to the game options");
            t.saves = None;
            t.save_mode = false;
            t.prev_pad = u32::MAX;
            return;
        }
        if pressed & 0x10 != 0 {
            log::info!("save game select: back to the title");
            t.saves = None;
            t.prev_pad = u32::MAX;
            return;
        }
        if pressed & 0x40 == 0 {
            return;
        }
        match s.menu.action() {
            Some(pause::Action::OverwriteSave(i)) => {
                if let Some(tune) = self.game.tune_dir.clone() {
                    s.open_confirm_with(std::path::Path::new(&tune), self.args.settings.lang(), pause::Action::OverwriteSave(i), "PM_Overwrite", 6, frontend::confirm_items());
                }
            }
            Some(pause::Action::SaveAsNew) => self.open_name_keyboard(),
            Some(pause::Action::LoadSave(i)) => {
                let Some(l) = t.listed.get(i) else { return };
                log::info!("save game select: {} ({})", l.save.profile, l.path.display());
                self.game.save = Some(l.save.clone());
                self.game.start_saving = false;
                self.game.stats = l.save.stats();
                self.game.save_changed = false;
                self.open_main_menu();
            }
            Some(pause::Action::ContinueNoSave) => {
                log::info!("save game select: continue without saving");
                self.game.save = None;
                self.game.start_saving = false;
                if t.save_mode {
                    self.close_save_list();
                }
                self.open_main_menu();
            }
            Some(pause::Action::NewSave) => self.open_name_keyboard(),
            _ => {}
        }
    }

    /// FUN_0037E4D8: the name keyboard (screen 0x11) over the save game select, the movie at `MenuOptionScreen` 5
    /// (FUN_0037EBC8 while screen 0x11 is up).
    fn open_name_keyboard(&mut self) {
        let Some(tune) = self.game.tune_dir.clone() else { return };
        let tune = std::path::PathBuf::from(tune);
        let lang = self.args.settings.lang();
        let Some(t) = &mut self.title else { return };
        if t.kb_assets.is_none() {
            if let Some(g) = &mut self.gfx {
                t.kb_assets = keyboard_assets(&mut g.ui, &g.device, &g.queue, &self.game.scene_dir, &tune).map_err(|e| log::warn!("keyboard: {e:#}")).ok();
            }
        }
        log::info!("save game select: name keyboard");
        t.kb = Some(NameKeyboard::for_save(&tune, lang));
        if let Some(s) = &mut t.saves {
            s.option_screen = 5;
        }
    }

    /// One frame of the name keyboard: the pad (keyboard::Keyboard::pad) and typed characters; accept trims the name
    /// (FUN_00586110) and makes it the profile (FUN_004BB7C0 on the options' +0x2E8, the card write FUN_00575AB8,
    /// then screen 0x14); cancel goes back to the list. A name whose file exists already is refused with the
    /// keyboard's duplicate-name warning (FUN_00586098, which the PS2 shows for the race editor's names, MenuRacename
    /// FUN_0034F110; its save names go to separate card slots and have no such check): nothing is overwritten.
    fn update_name_keyboard(&mut self, pressed: u32, dt: f32) {
        let typed: Vec<char> = std::mem::take(&mut self.typed);
        let Some(t) = &mut self.title else { return };
        if let Some(s) = &mut t.saves {
            s.step(dt, 0);
        }
        let Some(nk) = &mut t.kb else { return };
        nk.kb.step_warning(dt);
        nk.kb.pad(pressed);
        for c in typed {
            nk.kb.typed(c);
        }
        if nk.kb.cancelled {
            log::info!("name keyboard: cancelled");
            t.kb = None;
            if let Some(s) = &mut t.saves {
                s.option_screen = frontend::SAVE_SELECT_OPTION_SCREEN;
            }
            t.prev_pad = u32::MAX;
            return;
        }
        if !nk.kb.accepted {
            return;
        }
        nk.kb.accepted = false;
        let name = nk.kb.text.trim_matches(' ').to_string();
        let Some(dir) = save::Save::dir() else {
            log::warn!("name keyboard: no per-user folder");
            return;
        };
        let path = save::Save::file(&dir, &name);
        if path.exists() {
            log::warn!("name keyboard: a save named {name} exists already ({})", path.display());
            nk.kb.warn_duplicate();
            return;
        }
        if t.save_mode {
            t.kb = None;
            self.manual_save(&name, &path, true);
            return;
        }
        let s = save::Save::new(&name);
        if let Err(e) = s.store(&path) {
            log::warn!("name keyboard: {e:#}");
            return;
        }
        log::info!("name keyboard: new save {name} ({})", path.display());
        t.kb = None;
        self.game.save = Some(s);
        self.game.start_saving = false;
        // A new save starts a new career (FUN_004BF768): its statistics table is cleared.
        self.game.stats = stats::Stats::new();
        self.game.save_changed = false;
        self.open_main_menu();
    }

    /// The cursor in 512 × 448 frame pixels (the UI rect the menus draw into) and the mouse button word.
    /// The mouse wheel in the menus (a port addition, U-09): one whole line a frame as POPUP_UP (0x1000, wheel away)
    /// or POPUP_DOWN (0x4000), which also scrolls a list the mouse pinned (`PauseMenu::visible`).
    fn take_wheel(&mut self) -> u32 {
        if 1.0 <= self.wheel {
            self.wheel -= 1.0;
            0x1000
        } else if self.wheel <= -1.0 {
            self.wheel += 1.0;
            0x4000
        } else {
            0
        }
    }

    fn menu_cursor(&self) -> (Option<(f32, f32)>, u32) {
        let cursor = self.gfx.as_ref().map(|g| {
            let (w, h) = (g.config.width as f32, g.config.height as f32);
            let (x0, y0, rw, rh) = ui_rect(&self.args.settings, w, h);
            ((self.input.mouse.x * w - x0) / rw * hud::FRAME_W, (self.input.mouse.y * h - y0) / rh * hud::FRAME_H)
        });
        (cursor, self.input.mouse.buttons)
    }

    fn update_title(&mut self) {
        // The pad word, with the keyboard's menu keys through the PC map (Input::menu_keys).
        let pad = self.input.pad_buttons() | self.input.menu_keys(&self.keys);
        let (cursor, buttons) = self.menu_cursor();
        let wheel = self.take_wheel();
        let Some(t) = &mut self.title else { return };
        let dt = t.last.elapsed().as_secs_f32().min(0.1);
        t.last = Instant::now();
        // A button held from the movies does not count until it is released (the first update only records it).
        let mut pressed = if t.prev_pad == u32::MAX { 0 } else { (pad ^ t.prev_pad) & pad };
        pressed |= wheel;
        t.prev_pad = pad;
        let clicked = buttons & !t.prev_mouse;
        t.prev_mouse = buttons;
        let moved = cursor != t.cursor;
        t.cursor = cursor;
        pressed |= mouse_menu(title_menu(t), cursor, moved, clicked);
        if let Some(p) = &mut t.player {
            if let Err(e) = p.update(dt) {
                log::warn!("title screen: {e:#}");
                t.player = None;
            }
        }
        if t.arcade.is_some() {
            self.update_arcade(pressed, dt);
            return;
        }
        if t.career.is_some() {
            self.update_career(pressed, dt);
            return;
        }
        if t.save_mode && t.saves.is_some() {
            self.update_save_select(pressed, dt);
            return;
        }
        if t.options.is_some() {
            self.update_options(pressed, dt);
            return;
        }
        if t.menu.is_none() && t.saves.is_some() {
            self.update_save_select(pressed, dt);
            return;
        }
        if let Some(c) = t.menu.as_mut().and_then(|m| m.confirm.as_mut()) {
            if pressed & 0x1000 != 0 {
                c.menu.up();
            }
            if pressed & 0x4000 != 0 {
                c.menu.down();
            }
            // Cross / start answer with the selected item (FUN_00365AC0), triangle with the first no / cancel item
            // (FUN_003663C0).
            let answer = if pressed & (0x40 | 0x800) != 0 {
                match c.menu.action() {
                    Some(pause::Action::Answer(v)) => Some(v),
                    _ => None,
                }
            } else if pressed & 0x10 != 0 {
                frontend::confirm_cancel(&c.menu.items)
            } else {
                None
            };
            if let Some(m) = &mut t.menu {
                m.step(dt, 0);
            }
            if let Some(v) = answer {
                self.confirm_answer(v);
            }
            return;
        }
        if let Some(m) = &mut t.menu {
            if pressed & 0x1000 != 0 {
                m.menu.up();
            }
            if pressed & 0x4000 != 0 {
                m.menu.down();
            }
            m.step(dt, 0);
            if pressed & 0x40 != 0 {
                self.main_menu_select();
            }
            return;
        }
        // Triangle on the title (also Escape, the front end's back key) exits the application: a port addition for a
        // controller-only PC (PC-05), as the PS2 title ignores it and its Quit Game only returns here.
        if pressed & 0x10 != 0 {
            log::info!("title screen: triangle, exit");
            self.quit = true;
            return;
        }
        // Start / cross (FUN_00363060): the save game select (screen 0x28); with `--profile` the save is chosen
        // already and the main menu opens.
        if pressed & (0x800 | 0x40) != 0 {
            log::info!("title screen: start");
            match self.game.tune_dir.clone() {
                Some(tune) if self.args.profile.is_none() => {
                    let listed = save::Save::dir().map(|d| save::Save::list(&d)).unwrap_or_default();
                    t.saves = Some(Paused::save_select(std::path::Path::new(&tune), self.args.settings.lang(), &listed));
                    t.listed = listed;
                    self.load_pause_font();
                }
                Some(_) => self.open_main_menu(),
                None => self.title = None,
            }
            self.last = Instant::now();
            return;
        }
        t.idle += dt;
        if t.idle > 30.0 {
            log::info!("title screen: idle, replaying mc3intro");
            t.idle = 0.0;
            t.prev_pad = u32::MAX;
            self.movie_queue.push_back("mc3intro".into());
        }
    }

    fn draw(&mut self) {
        self.poll_switch();
        let Some(g) = &mut self.gfx else { return };
        let frame = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                g.surface.configure(&g.device, &g.config);
                return;
            }
            _ => return,
        };
        if self.movie.is_none() && self.loading.is_some() {
            let done = self.draw_loading(frame);
            if done {
                let Some(g) = &mut self.gfx else { return };
                if let Some((game, legal)) = self.loading.take().and_then(|l| Some((l.loaded?, l.legal))) {
                    log::info!("loading screen done: game starts");
                    // The statistics and the play time are the career's (+0xAC8, DAT_00614438), not the race's. A
                    // replay's re-simulated race adds to neither.
                    let mut game = game;
                    let replay = self.replay_pending.take();
                    if !self.game.replaying {
                        self.game.flush_trips();
                    }
                    // FUN_001A9780: each game state torn down for the load resets the career root (FUN_004C0898: its
                    // state cleared, the holds released). The replay's state-3 enter is not such a load.
                    if let Some(c) = self.career.as_mut().filter(|_| replay.is_none()) {
                        c.teardown();
                        // The new race's set-up (FUN_003DEAB8, outside the replay) snapshots the rewards.
                        c.snapshot_rewards();
                        // FUN_003F6D60: the realised difficulty ratio × the default goes to the current race record
                        // (vt+0x0C) once (+0x07).
                        if let (Some(f), Some(i)) = (game.career_realised, c.kb.current_index()) {
                            let o = &mut c.kb.open[i];
                            if !o.r.adjusted {
                                let d = o.r.default_difficulty * f;
                                o.set_difficulty(d);
                                o.r.adjusted = true;
                            }
                        }
                    }
                    if game.city_kept {
                        game.city_model = self.game.city_model;
                    }
                    game.stats = std::mem::take(&mut self.game.stats);
                    game.play_time = self.game.play_time;
                    game.career_session = self.career_session;
                    game.career_changed = self.career.as_ref().is_some_and(|c| c.root.changed);
                    self.game = game;
                    if let Some(rec) = replay
                        && self.game.replay_loaded(rec)
                    {
                        self.replay_paused = false;
                        self.replay_advance = false;
                        self.replay_keys = 0;
                    }
                    if legal {
                        self.title = Some(Title::new(&self.args, self.game.strings.get("Press_Start")));
                    }
                    // FUN_001A43E8: the audio session reset of the (re)loaded race.
                    if let Some(s) = &mut self.sound {
                        s.music_race_start();
                        // FUN_002079F0, from the race-loading state FUN_001A99C0.
                        s.reverb_setup();
                    }
                    self.game.upload(&mut g.renderer, &g.device, &g.queue);
                    g.huds = load_huds(&mut g.ui, &g.device, &g.queue, &self.game, &self.args.settings, self.args.players);
                    self.last = Instant::now();
                }
            }
            return;
        }
        if self.movie.is_none() && self.title.is_some() {
            self.draw_title(frame);
            return;
        }
        let Some(g) = &mut self.gfx else { return };
        if let Some(p) = &mut self.movie {
            let view = frame.texture.create_view(&Default::default());
            match p.file.frame_at(p.start.elapsed().as_secs_f64()) {
                Some(i) => {
                    if p.shown != Some(i) {
                        match p.file.decode(i) {
                            Ok(rgba) => g.ui.update_texture(&g.queue, p.texture, &rgba),
                            Err(e) => log::warn!("movie frame {i}: {e:#}"),
                        }
                        p.shown = Some(i);
                    }
                    let (w, h) = (g.config.width as f32, g.config.height as f32);
                    let sprites = [
                        mc3_render::ui::Sprite::new(g.ui.white(), [0.0, 0.0, w, h], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]),
                        mc3_render::ui::Sprite::new(p.texture, movie::picture_rect(w, h), [0.0, 0.0, 1.0, 1.0], [1.0; 4]),
                    ];
                    g.ui.draw(&g.device, &g.queue, &view, g.config.width, g.config.height, &sprites);
                    g.queue.present(frame);
                }
                None => {
                    drop(frame);
                    self.end_movie();
                }
            }
            return;
        }
        let aspect = g.config.width as f32 / g.config.height.max(1) as f32;
        self.game.hud_paused = self.pause.is_some();
        self.game.sync(&mut g.renderer, &g.device, &g.queue, aspect);
        let view = frame.texture.create_view(&Default::default());
        if let Some(chase) = &mut self.game.chase {
            chase.aspect = aspect;
        }
        let mut sprites = Vec::new();
        // The PS2 look draws the HUD and the pause screen into its 512 x 448 frame, so they go through the present's
        // 16-bit copy as on the PS2 (R-23); the debug overlay and console stay over the window.
        let ps2_frame = self.args.settings.fixed_scene_size().filter(|_| self.args.settings.ps2_look);
        let (lw, lh) = ps2_frame.unwrap_or((g.config.width, g.config.height));
        let mut hud: Vec<_> = g.huds.iter().flat_map(|hud| hud_sprites(hud, &self.game, lw, lh, &self.args.settings)).collect();
        let rect = match ps2_frame {
            Some((w, h)) => (0.0, 0.0, w as f32, h as f32),
            None => ui_rect(&self.args.settings, lw as f32, lh as f32),
        };
        if self.pause.is_none() {
            if let Some(f) = &self.pause_font {
                hud.extend(replay_help_sprites(&self.game, g.huds.first(), f, rect));
            } else if self.game.replaying && self.game.replay.as_ref().is_some_and(|r| r.show_text) {
                let fonts = self.game.scene_dir.join("strings").join("fonts");
                self.pause_font = font::Font::load(&mut g.ui, &g.device, &g.queue, &fonts, "smallspace").map_err(|e| log::warn!("replay font: {e:#}")).ok();
            }
        }
        if !self.game.world_labels.is_empty() && self.pause_font.is_none() {
            let fonts = self.game.scene_dir.join("strings").join("fonts");
            self.pause_font = font::Font::load(&mut g.ui, &g.device, &g.queue, &fonts, "smallspace").map_err(|e| log::warn!("label font: {e:#}")).ok();
        }
        let (label_text, label_lines) = match &self.pause_font {
            Some(f) => world_label_layers(&self.game, f, g.ui.white(), rect),
            None => Default::default(),
        };
        let (pause_triangles, pause_rows) = match (&mut self.pause, &mut self.pause_closing) {
            (Some(p), _) => pause_layers(&mut g.ui, &g.device, &g.queue, p, self.pause_font.as_ref(), &self.game.strings, rect, true),
            (None, Some((p, _))) => pause_layers(&mut g.ui, &g.device, &g.queue, p, None, &self.game.strings, rect, false),
            _ => Default::default(),
        };
        let draw_layers = |view: &wgpu::TextureView, w: u32, h: u32, hud: &[mc3_render::ui::Sprite]| {
            // The race's draw (FUN_003DB350 → the labels) runs before the HUD's (FUN_002721E8, 0x511F00).
            if !label_text.is_empty() || !label_lines.is_empty() {
                g.ui.draw(&g.device, &g.queue, view, w, h, &label_text);
                g.ui.draw_triangles(&g.device, &g.queue, view, w, h, &label_lines);
            }
            g.ui.draw(&g.device, &g.queue, view, w, h, hud);
            g.ui.draw_triangles(&g.device, &g.queue, view, w, h, &pause_triangles);
            g.ui.draw(&g.device, &g.queue, view, w, h, &pause_rows);
        };
        // One view per local player in the session's layout (M-01); the whole frame with one player.
        let views = if self.args.split == 0 { vec![(self.game.frame(aspect), None)] } else { split_views(&mut self.game, &mut g.renderer, self.args.split, aspect) };
        g.renderer.render_views(&g.device, &g.queue, &view, &g.targets, &views, |frame_view, w, h| {
            if ps2_frame.is_some() {
                draw_layers(frame_view, w, h, &hud);
            }
        });
        if ps2_frame.is_none() {
            draw_layers(&view, lw, lh, &hud);
        }
        if self.overlay {
            if let Some(font) = &g.font {
                let audio = self.sound.as_ref().map(|s| s.status()).unwrap_or_default();
                sprites.extend(overlay_sprites(font, self.fps, &self.game.status(), &audio));
            }
        }
        if self.console.open {
            if let Some(font) = &g.font {
                let text = self.console.text();
                let lines = text.lines().count() as f32;
                let y = g.config.height as f32 - 8.0 - lines * font.line_height();
                font.layout(&text, 8.0, y, 1.0, [1.0, 1.0, 0.6, 1.0], &mut sprites);
            }
        }
        g.ui.draw(&g.device, &g.queue, &view, g.config.width, g.config.height, &sprites);
        if let Some(g) = &self.gfx {
            g.queue.present(frame);
        }
    }
}

impl App {
    /// A key press while the debug console is open (or the backquote that opens it).
    fn console_key(&mut self, code: KeyCode, text: Option<&str>) {
        match code {
            KeyCode::Backquote | KeyCode::Escape => {
                self.console.open = !self.console.open && code == KeyCode::Backquote;
                // Keys held when the console opened would otherwise stay pressed for the car.
                self.keys.clear();
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let line = self.console.submit();
                match console::parse(&line) {
                    Ok(cmd) => self.run_command(cmd),
                    Err(e) if !e.is_empty() => self.console.print(e),
                    Err(_) => {}
                }
            }
            KeyCode::Backspace => {
                self.console.line.pop();
            }
            _ => {
                if let Some(t) = text {
                    self.console.type_text(t);
                }
            }
        }
    }

    fn run_command(&mut self, cmd: console::Command) {
        use console::Command;
        match cmd {
            Command::Help => self.console.print(console::HELP),
            Command::Variant { city, time, weather } => {
                // The running game's city may be lent to a load (`Game::take_city`).
                if self.loading.is_some() || self.pending_switch.is_some() {
                    self.console.print("loading");
                    return;
                }
                let Some((c, t, w)) = self.game.variant.clone() else {
                    self.console.print("no city loaded");
                    return;
                };
                let (c, t, w) = (city.unwrap_or(c), time.unwrap_or(t), weather.unwrap_or(w));
                let Some(g) = &mut self.gfx else { return };
                match self.game.switch(&mut g.renderer, &g.device, &g.queue, &c, &t, &w) {
                    Ok(()) => self.console.print(format!("{c} {t} {w}")),
                    Err(e) => self.console.print(format!("switch failed: {e:#}")),
                }
                self.last = Instant::now();
            }
            Command::Teleport { x, y, z, heading } => {
                let ok = self.game.teleport_to(Vec3::new(x, y, z), heading.to_radians(), "console");
                self.console.print(if ok { format!("car at ({x:.0}, {z:.0})") } else { "no ground there".into() });
            }
            Command::Reset(n) => {
                let points = self.game.reset_points();
                match points.get(n) {
                    Some(p) => {
                        let ok = self.game.teleport_to(p.position, p.heading, &p.name);
                        self.console.print(if ok { format!("reset point {n} \"{}\"", p.name) } else { "no ground there".into() });
                    }
                    None => self.console.print(format!("{} reset points", points.len())),
                }
            }
            Command::MusicNext => {
                if let Some(s) = &mut self.sound {
                    s.next_track();
                }
            }
            Command::MusicToggle => {
                if let Some(s) = &mut self.sound {
                    s.toggle_music();
                }
            }
            Command::Overlay => self.overlay = !self.overlay,
            Command::Cheat(code) => {
                let Some(c) = cheats::lookup(&code) else {
                    self.console.print("no such code");
                    return;
                };
                self.console.print(format!("cheat: {c:?}"));
                if let Some(note) = self.game.apply_cheat(c) {
                    self.console.print(note);
                }
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_none() {
            if let Err(e) = self.init(event_loop) {
                eprintln!("init failed: {e:#}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    g.config.width = size.width.max(1);
                    g.config.height = size.height.max(1);
                    g.surface.configure(&g.device, &g.config);
                    g.targets = g.renderer.create_targets(&g.device, g.config.width, g.config.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let key = match event.physical_key {
                    PhysicalKey::Code(code) => Some(code),
                    _ => None,
                };
                if self.key_input(key, event.state == ElementState::Pressed, event.repeat, event.text.as_deref()) {
                    event_loop.exit();
                }
            }
            WindowEvent::MouseInput { button, state, .. } => {
                if button == MouseButton::Right {
                    self.looking = state == ElementState::Pressed;
                }
                // The mouse button word for the PC mouse map: left 1, right 2, middle 4 (the game's control-name
                // table 0x66B3AC: `mouseLeft` / `mouseRight` / `mouseMiddle`, controls.md).
                let bit = match button {
                    MouseButton::Left => 1,
                    MouseButton::Right => 2,
                    MouseButton::Middle => 4,
                    _ => 0,
                };
                if state == ElementState::Pressed {
                    self.input.mouse.buttons |= bit;
                } else {
                    self.input.mouse.buttons &= !bit;
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // A line per notch; a touchpad's pixels as 40 to the line.
                self.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.wheel = self.wheel.clamp(-4.0, 4.0);
            }
            WindowEvent::CursorMoved { position, .. } => {
                // Position × 1 / size, as the game scales its cursor by the frame (FUN_00527C38).
                if let Some(size) = self.gfx.as_ref().map(|g| g.window.inner_size()) {
                    self.input.mouse.x = (position.x as f32 / size.width.max(1) as f32).clamp(0.0, 1.0);
                    self.input.mouse.y = (position.y as f32 / size.height.max(1) as f32).clamp(0.0, 1.0);
                }
            }
            WindowEvent::RedrawRequested => {
                self.update();
                self.draw();
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: winit::event::DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.looking && !self.game.use_chase {
                self.game.fly.yaw += delta.0 as f32 * 0.003;
                self.game.fly.pitch = (self.game.fly.pitch - delta.1 as f32 * 0.003).clamp(-1.5, 1.5);
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.quit {
            el.exit();
            return;
        }
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }
}

/// The car's physics tune (`<audio>/vehicles/<vp>.physics.json`, stock set), if exported.
/// The player's special ability: the vehicle class from `tune/vehicle/vehicle.lst` picks Zone / Agro / Roar (0x51038C)
/// and its `tune/vehicle/<ability>.specialability`.
/// The cheats (FUN_0050FC20): `allin` / `dfens` / `Rjnr` force the kind; `hyperagro` overrides `Force` = (800, 800,
/// −6000) and `PlayerAccel` = 50 (outside network play, which the port does not have).
/// `one_player`: the session has one local player (DAT_00619B10 +0x50 == 1), which enables its time warper.
fn load_ability(tune_dir: Option<&str>, car_path: &str, cheats: &cheats::Cheats, one_player: bool) -> Option<ability::Gauge> {
    let dir = std::path::Path::new(tune_dir.unwrap_or("../out/assets/tune")).join("vehicle");
    let vp = sound::vp_name(car_path);
    let (class, itz) = ability::vehicle_entry(&mc3_assets::overlay::read_to_string(dir.join("vehicle.lst")).ok()?, &vp)?;
    let kind = ability::Kind::for_class(class, itz, cheats.force_ability)?;
    let tune = Tune::load(dir.join(kind.tune_name())).map_err(|e| log::warn!("{}: {e:#}", kind.tune_name())).ok()?;
    log::info!("special ability: {kind:?}");
    let mut t = ability::AbilityTune::from_tune(&tune);
    if cheats.hyper_agro {
        t.force = Vec3::new(800.0, 800.0, -6000.0);
        t.player_accel = 50.0;
    }
    Some(ability::Gauge::new(kind, t, one_player))
}

/// The car's body damage zones: `tune/vehicle/customdata/<vp>/<vp>.damage` (read by the car constructor FUN_002C55A0).
fn car_zones(tune_dir: Option<&str>, car_path: &str) -> Option<crate::carsim::damage::DamageState> {
    let vp = sound::vp_name(car_path);
    let path = std::path::Path::new(tune_dir.unwrap_or("../out/assets/tune")).join("vehicle").join("customdata").join(&vp).join(format!("{vp}.damage"));
    let text = mc3_assets::overlay::read_to_string(&path).ok()?;
    match mc3_assets::damage::parse(&text) {
        Ok(d) => Some(crate::carsim::damage::DamageState::new(&d)),
        Err(e) => {
            log::warn!("{}: {e:#}", path.display());
            None
        }
    }
}

/// The dent table an opponent's model takes (`Frame::car_dent`): its id + 1, while it fits.
fn dent_slot(id: usize) -> Option<u8> {
    (id + 1 < mc3_render::DENT_TABLES).then_some((id + 1) as u8)
}

/// A race opponent: its car, model and AI driver (`ai_driver.rs`), and the checkpoint it heads for.
struct OpponentCar {
    /// Its carcfg's upgrade levels for its sound records (`engine_sound::AudioLevels`).
    audio_levels: engine_sound::AudioLevels,
    /// Its exhaust effect (car +0x214, FUN_002ECDE8 from the car setup FUN_002F6BF8).
    exhaust: Option<exhaust::ExhaustFx>,
    /// Its effect's water parts (the mist for every racer; the rest for a local player, +0x95).
    water: Option<water::WaterFx>,
    /// Its tyre surface particles (owner +0x40, built by the AI set-up at 0x416AA4 and the player set-up at 0x50C8CC).
    wheel_fx: Option<wheel_fx::WheelFx>,
    car: Car,
    /// Its rider's model (`rider_setup`), when the car is a two-wheeler.
    rider_draw: Option<CutsceneActor>,
    /// The racer's start time +0x7C (the record's `UseEarlyStart`; cop records keep 0).
    start_time: f32,
    scene: Scene,
    model: Option<ModelId>,
    driver: ai_driver::Driver,
    /// The vehicle pack name (`vp_…`), for its sounds.
    vp: String,
    /// The racer's name (its record's vt+0x18: the opponents' +0x5C, set by FUN_003DD2D0; `race::opponent_name`).
    name: String,
    /// Contact hits since the sound last took them (force, scraping).
    impacts: Vec<(f32, bool)>,
    /// The racer's own checkpoint record (the AI tests, wide flag set) and rubber band.
    progress: race::RaceProgress,
    rubber_band: ai_driver::RubberBand,
    /// This frame's outside-traffic penalty on the cap (FUN_003FB4B0, `RubberBand::outside_traffic`).
    traffic_penalty: f32,
    /// Its holder's effect is the Disruptor (FUN_002DB4A0 = 5): FUN_003FA988 scales the race route's speed by 0.75.
    disrupted: bool,
    /// Path +0x164: the powerup timer (FUN_003FD130; cleared when an action 7 / 8 reaches the driver, FUN_003FB948).
    powerup_timer: f32,
    /// In the vehicle list DAT_0070E584 (FUN_0051B290): a local player, or an AI racer whose record has +9 set (no
    /// `NonCompetitorAI`, not a cop).
    competitor: bool,
    /// This physics step ran the racer step FUN_003FC940 past its action test (`drive`, not a cop): its powerup use
    /// (`Game::ai_powerups`) follows.
    racer_stepped: bool,
    /// The race route (`ai_route.rs`); None falls back to the checkpoints.
    route: Option<ai_route::AiRoute>,
    /// The navigator (FUN_00408FE0): the corridor built from the path's waypoint list, its current cell and frame
    /// (set when the list changes, corridor vt+0x08 → FUN_005AB120) and the spline's turn state.
    nav: Option<NavState>,
    /// A cop record (type 2): vehicle class 9 / 10 (FUN_004B2178).
    cop: bool,
    /// Its cop path (FUN_00411000): the watch, pursuit states and behaviours (`cop::CopAi`).
    cop_ai: Option<cop::CopAi>,
    /// The car's vehicle class (`vehicle.lst`), None when unknown.
    class: Option<usize>,
    /// Its index among the race's opponents (for the logs and the avoidance).
    id: usize,
    /// The last curve's points and directions (racer +0x104 / +0x194).
    curve: Option<([Vec3; 12], [Vec3; 12])>,
    /// The goal record's road ahead (+0x2C direction, +0x38 length), from the navigator's look-ahead (FUN_0040A2F8 →
    /// corridor vt+0x74) and kept between frames (the goal reset FUN_003FA290 leaves it).
    road: (Vec3, f32),
    /// Path +0x131: the slipstream turbo request (FUN_00415C70), handed to the driver by FUN_004032A8.
    sst_request: bool,
    /// Path +0x132: the nitro request (race trigger kind 16, FUN_003FD9D8(path, 2)); FUN_004032A8 raises the driver's
    /// +0x11A to it (kept as the maximum) and clears it. Driver +0x12C (non-zero while waiting) and +0x130: where the
    /// wait began.
    path_nitro: u8,
    nitro_request: u8,
    nitro_wait: f32,
    nitro_from: Vec3,
    /// The car's light groups (FUN_0030EF58, no part kits) and headlight colour (its `default.mccarcustom`).
    lights: glow::CarLights,
    head_color: glam::Vec4,
    /// The race path's pre-race hold (FUN_003FA660; reset by the path reset FUN_003F9E78).
    hold: prerace::Hold,
    /// The racer's recovery monitor (+0x74, FUN_0040F3E8; `recovery.rs`).
    recovery: recovery::Monitor,
    /// Path +0x134 / +0x13C / +0x138: the timed launch (FUN_003FCF28) and its timer and steer.
    launch: bool,
    launch_timer: f32,
    launch_steer: f32,
    /// Path +0x1AC / +0x1B0: the running action's timer (FUN_003FD030; None = 11, none): action 0 (the ram, 0.3 s,
    /// behaviour 6 with flags 2) or 9 (the burnout launch, 0 s, ended by the next frame's FUN_003FC940).
    action: Option<f32>,
    /// Behaviour 6 (engage, flags 2) is current (+0x170), entered by the ram; +0x10 its done byte (not alongside).
    ramming: bool,
    ram_done: bool,
    /// Path +0x1A0 (`RamsPlayer`, the record's +0x58): −2 rams the players.
    rams_player: i8,
    /// The spline's planned flag (navigator +0xB00 → +0xF8: cleared by FUN_003FA988, set by FUN_00408FE0) and path
    /// +0x30 (the corridor's wall distance at the car, corridor vt+0x18, when it is set; else −8), as last left.
    nav_ran: bool,
    wall: f32,
    /// Racer +0x288: the avoidance's time slots (`avoid::collect`).
    avoid_times: [f32; 24],
    /// A local player's slot (1..3, M-01): driven by its gamepad instead of the AI.
    local: Option<usize>,
    /// A local player's trip meter (car +0x2C; the AI's cars have none).
    trip: Option<racestats::Trip>,
    /// Path +0x1C: the lead d as FUN_003DC158 last wrote it (an AI racer's; FLT_MAX with no player racing).
    lead: f32,
    /// A career cruise hookman car's driver (record type 1, `hookman`).
    hook: Option<hookman::HookmanAi>,
    /// A local player's racer +0x5D (won) as its finish left it (as `Game::player_won`).
    won: bool,
}

/// The object grid's members for the opponents' avoidance: (opponent id, object), and the grid origin (x, z).
struct AvoidGrid {
    origin: (f32, f32),
    objects: Vec<(Option<usize>, avoid::Obstacle)>,
}

/// One opponent's navigator state.
struct NavState {
    list: Vec<ai_route::Waypoint>,
    corridor: corridor::Corridor,
    current: usize,
    frame: corridor::Frame,
    turn: spline::TurnState,
    /// +0x384: set on a new list until the second spline is set up (the car inside its current cell).
    pending: bool,
    /// The second spline +0xB04 (opponent-ai.md "Second spline"): set up once per list; kept across lists like the
    /// game's object (only +0xB08 clears on a new list).
    second: Option<SecondSpline>,
    /// +0xB08: the second spline planned for this list; +0xB09: that plan succeeded, with its radius (+0x14).
    planned: bool,
    second_radius: Option<f32>,
}

/// The second spline: its start (vt+0x2C at FUN_005AEA98's point and direction, speed 0), cell and frame
/// (FUN_005B3B78) and turn state.
#[derive(Clone)]
struct SecondSpline {
    pos: (f32, f32),
    dir: (f32, f32),
    current: usize,
    frame: corridor::Frame,
    turn: spline::TurnState,
}

impl OpponentCar {
    /// FUN_004031D0 for a racer the race clock has not reached: the hold FUN_003FA660 (`prerace.rs`), the goal the car
    /// itself (FUN_003FB670, the speed scale and floor 0, so speed 0; its direction field is a runtime constant the
    /// driver does not read within 1 m of the goal), then the driver's forced mode or FUN_00417C10. The launch's mode
    /// test (DAT_00619B00 ≠ 2, or car +0x14C bit 2 clear at 0x417340) passes: an AI car's bit 2 is set only in the
    /// career (game mode 2) with `AI_BO` locked, and the shipped rules have no `AI_BO` row (unlocked).
    /// The owner's contact callback (FUN_002C5308) handing this step's contact with the player's car to the driver
    /// (vt+0x14 FUN_00416EB8, the slide). Positions and rows are the two bodies' matrices.
    fn slide_contact(&mut self, world: &vehicle::World, player: rapier3d::prelude::RigidBodyHandle, dt: f32) {
        let Some(sim) = self.car.sim.as_ref() else { return };
        let Some(j) = self.car.impulse_with(world, player) else { return };
        let (Some(b), Some(p)) = (world.physics.bodies.get(self.car.chassis), world.physics.bodies.get(player)) else { return };
        let rot = *b.rotation();
        let view = ai_driver::CarView {
            pos: b.translation(),
            x_row: rot * Vec3::X,
            z_row: rot * Vec3::Z,
            velocity: Vec3::from(b.linvel()),
            speed: sim.speed,
            rear_wheel_z: 0.0,
        };
        self.driver.collide(&view, p.translation(), j, dt);
    }

    /// FUN_004031D0 for a held cop in states 3 / 8: the path frame's goal (cop path vt+0x18 → FUN_003FA988) is copied
    /// to the racer (FUN_003FDB20) and the target speed is FUN_00403450's scaling of the transmission tune's `High`
    /// (car +0xB4 → +0x60 → +0x0C, the raw mph value) by the goal's scale +0xE4 and floor +0xE8; FUN_004032A8 hands
    /// it to the driver with the frame's throttle cap. No avoidance, corner speed or blocked test (those are the racer
    /// update's).
    fn held_cop_step(&mut self, world: &vehicle::World, drive: cop::CopDrive, lead: f32, dt: f32) -> Option<ai_driver::Output> {
        let sim = self.car.sim.as_ref()?;
        let tune = sim.tune.ai.unwrap_or_default();
        let pose = self.car.pose(world);
        let pos = pose.w_axis.truncate();
        let (goal, speed) = match drive {
            cop::CopDrive::Goal(g) => (ai_driver::Goal { pos: g.point, dir: g.dir, ..Default::default() }, ai_driver::scaled_speed(sim.tune.trans.high, g.speed, g.floor)),
            // FUN_003FB670: the car itself, scale and floor 0.
            _ => (ai_driver::Goal { pos, ..Default::default() }, 0.0),
        };
        self.driver.goal = goal;
        self.driver.target_speed = speed;
        let body = &world.physics.bodies[self.car.chassis];
        let view = ai_driver::CarView {
            pos,
            x_row: pose.x_axis.truncate().normalize_or_zero(),
            z_row: pose.z_axis.truncate().normalize_or_zero(),
            velocity: body.linvel(),
            speed: sim.speed,
            rear_wheel_z: sim.wheels.get(2).map_or(0.0, |w| w.mount.z),
        };
        self.driver.set_cap(self.rubber_band.cap(view.velocity.length(), lead) * self.traffic_penalty);
        Some(self.driver.update(&view, &tune, dt))
    }

    fn hold_step(&mut self, world: &vehicle::World, clock: f32, dt: f32, curves: &[audio_mix::MixCurve], shared: &mut prerace::Shared, rand: &mut dyn FnMut() -> f32) -> Option<ai_driver::Output> {
        let sim = self.car.sim.as_ref()?;
        let tune = sim.tune.ai.unwrap_or_default();
        self.hold.update(clock, self.start_time, dt, curves, shared, true, rand);
        let pose = self.car.pose(world);
        let pos = pose.w_axis.truncate();
        self.driver.goal = ai_driver::Goal { pos, ..Default::default() };
        self.driver.target_speed = 0.0;
        let mode = self.hold.mode(true);
        log::debug!("opponent {} held at clock {clock:.2}: {mode:?} (wiggle {})", self.id, self.hold.wiggle);
        if let Some(out) = self.driver.forced(mode) {
            return Some(out);
        }
        let body = &world.physics.bodies[self.car.chassis];
        let view = ai_driver::CarView {
            pos,
            x_row: pose.x_axis.truncate().normalize_or_zero(),
            z_row: pose.z_axis.truncate().normalize_or_zero(),
            velocity: body.linvel(),
            speed: sim.speed,
            rear_wheel_z: sim.wheels.get(2).map_or(0.0, |w| w.mount.z),
        };
        Some(self.driver.update(&view, &tune, dt))
    }

    /// FUN_0040F3E8 with its inputs from the car (the vehicle the monitor's +0 points at: the matrix, its velocity, car
    /// +0x6C / +0x70 / +0x78 and the gearbox's gear) and the race clock.
    fn monitor(&mut self, world: &vehicle::World, clock: f32, dt: f32) {
        let Some(sim) = self.car.sim.as_ref() else { return };
        let pose = self.car.pose(world);
        let v = world.physics.bodies[self.car.chassis].linvel();
        let car = recovery::CarState {
            up_y: pose.y_axis.truncate().normalize_or_zero().y,
            flat_speed: (v.x * v.x + v.z * v.z).sqrt(),
            along_z: v.dot(pose.z_axis.truncate().normalize_or_zero()),
            steer: sim.inputs.steer,
            throttle: sim.inputs.throttle,
            handbrake: sim.inputs.handbrake,
            gear: sim.trans.gear,
        };
        let before = self.recovery.mode;
        self.recovery.update(&car, clock, pose.w_axis.truncate(), dt);
        if self.recovery.mode != before {
            log::info!("opponent {} t {clock:.1}: recovery mode {before} -> {} (logged {})", self.id, self.recovery.mode, self.recovery.count);
        }
    }

    /// A running recovery mode (FUN_00403450 with +0x74's mode set): FUN_00403FE0's goal, the car itself (FUN_0040FB90)
    /// with direction 0 (DAT_006BBC20, the zero vector FUN_002451B0 fills), changed by the mode: 1 FUN_004042F8 (with
    /// the spline's flag set, the corridor's nearest midline point (vt+0x24 FUN_005AB9D0) plus 4 m of the goal
    /// record's road direction (+0xC4), direction 0.45 of it; then with |steer| below 0.05 and no flag, 5 m along +z,
    /// i.e. behind; else the yaw nudge FUN_004044A0), 2 5 m along −z (ahead), 3 / 4 the car righted on its heading 0.3 m
    /// up. Then FUN_004032A8 at speed 0 and the driver. The path frame does not run, so the throttle cap (+0x28),
    /// the launch and the goal record's other fields (+0x29 blocked, the road +0x2C / +0x38) keep their last values.
    /// The goal's height is the car's, as for the navigator's goals (the corridor is flat); when the current cell is
    /// the corridor's last, FUN_005AB9D0 reads the slot past it (stale cell data the port does not keep), and the
    /// goal stays the car (GU-54).
    fn recover(&mut self, world: &mut vehicle::World, dt: f32) -> Option<ai_driver::Output> {
        let sim = self.car.sim.as_ref()?;
        let (steer, gear) = (sim.inputs.steer, sim.trans.gear);
        let pose = self.car.pose(world);
        let pos = pose.w_axis.truncate();
        let z = pose.z_axis.truncate().normalize_or_zero();
        let (mut at, mut dir) = (pos, Vec3::ZERO);
        match self.recovery.mode {
            1 => {
                if self.nav_ran {
                    let leg = self.nav.as_ref().and_then(|n| {
                        let m0 = n.corridor.cells.get(n.current)?.mid();
                        let m1 = n.corridor.cells.get(n.current + 1)?.mid();
                        Some(recovery::nearest_on_leg((m0[0], m0[1]), (m1[0], m1[1]), (pos.x, pos.z)))
                    });
                    if let Some(p) = leg {
                        at = Vec3::new(p.0 + self.road.0.x * 4.0, pos.y, p.1 + self.road.0.z * 4.0);
                        dir = self.road.0 * 0.45;
                    }
                }
                if steer.abs() < 0.05 {
                    if !self.nav_ran {
                        at = pos + z * 5.0;
                    }
                } else {
                    let (angle, first) = recovery::yaw_nudge(steer, gear, dt);
                    let body = &mut world.physics.bodies[self.car.chassis];
                    let rot = *body.rotation();
                    let t = body.translation();
                    body.set_position(rapier3d::prelude::Pose::from_parts(t, glam::Quat::from_rotation_y(angle) * rot), true);
                    if let (true, Some(sim)) = (first, &mut self.car.sim) {
                        sim.trans.set_gear(2);
                    }
                }
            }
            2 => at = pos - z * 5.0,
            3 | 4 => {
                let body = &mut world.physics.bodies[self.car.chassis];
                let t = body.translation();
                body.set_position(rapier3d::prelude::Pose::from_parts(t + Vec3::Y * 0.3, recovery::upright(z)), true);
            }
            _ => {}
        }
        self.driver.goal.pos = at;
        self.driver.goal.dir = dir;
        self.driver.target_speed = 0.0;
        if self.launch {
            return Some(self.driver.launch(self.launch_steer));
        }
        let sim = self.car.sim.as_ref()?;
        let tune = sim.tune.ai.unwrap_or_default();
        let pose = self.car.pose(world);
        let body = &world.physics.bodies[self.car.chassis];
        let view = ai_driver::CarView {
            pos: pose.w_axis.truncate(),
            x_row: pose.x_axis.truncate().normalize_or_zero(),
            z_row: pose.z_axis.truncate().normalize_or_zero(),
            velocity: body.linvel(),
            speed: sim.speed,
            rear_wheel_z: sim.wheels.get(2).map_or(0.0, |w| w.mount.z),
        };
        Some(self.driver.update(&view, &tune, dt))
    }

    /// FUN_00403118 (a race path that gave up): FUN_0025D978 resets the car where it stands (inputs cleared,
    /// velocities zero, the car-sim components' reset), the path's vt+0x20 (FUN_00414A88: the route restarted from the
    /// nearest recently walked node, FUN_0040CA58; then FUN_003FA048's re-arm: the hold's fields, the navigator
    /// FUN_00408F28, the turbo request, the launch) and a 4 s launch (FUN_003FCF28(4.0)) steering toward the goal
    /// record's road (path +0xD4). Not ported: the nitro top-up at the current checkpoint (FUN_002DA470; the AI's
    /// nitro never fires in this build) and path +0x2C (the checkpoint's +0x12 less FUN_005A63F8's count, cleared by
    /// FUN_003FA048; nothing reads it through the racer's path).
    fn give_up(&mut self, world: &mut vehicle::World, graph: Option<&mc3_assets::roadgraph::RoadGraph>, rand: &mut dyn FnMut() -> f32) {
        let body = &mut world.physics.bodies[self.car.chassis];
        body.set_linvel(Vec3::ZERO, true);
        body.set_angvel(Vec3::ZERO, true);
        if let Some(sim) = &mut self.car.sim {
            sim.reset();
            sim.inputs = Default::default();
        }
        let pose = self.car.pose(world);
        let pos = pose.w_axis.truncate();
        // FUN_00414A88 restarts the route only with it the current behaviour (+0x170 == +0x180).
        if let (Some(route), Some(g), false) = (&mut self.route, graph, self.ramming) {
            route.restart(g, pos, rand);
        }
        self.hold.rearm(rand);
        self.nav = None;
        self.nav_ran = false;
        self.sst_request = false;
        self.launch_timer = 4.0;
        self.launch = true;
        self.launch_steer = recovery::launch_steer(self.road.0, pose.z_axis.truncate().normalize_or_zero());
        log::info!("opponent {} gave up at ({:.0}, {:.0}): reset in place, launch steer {:.2}", self.id, pos.x, pos.z, self.launch_steer);
    }

    /// One AI step: the racer's goal (the path object +0x78's point, FUN_004033E0) is the navigator's on the route
    /// window, or the car itself at speed 0 once the window is done or empty (FUN_003FB670). The
    /// target speed is the racer's corner speed (FUN_00404778) for the curve's start direction (FUN_00418870),
    /// unscaled (the race route writes the +0xD4 / +0xD8 scale 1 and floor 0, FUN_0040CB68); the throttle cap is the rubber band (FUN_003FA988) for `lead`.
    /// `direct`: a behaviour's goal (vt+0x18: point, direction, the speed scale +0xE4 and floor +0xE8), used in place of
    /// the route and the navigator.
    #[allow(clippy::too_many_arguments)]
    fn drive(&mut self, world: &vehicle::World, grid: &AvoidGrid, graph: Option<&mc3_assets::roadgraph::RoadGraph>, clock: f32, rand: &mut dyn FnMut() -> f32, lead: f32, dt: f32, direct: Option<cop::Goal>, ram: &mut (Option<cop::Target>, f32)) -> Option<ai_driver::Output> {
        let sim = self.car.sim.as_ref()?;
        let tune = sim.tune.ai.unwrap_or_default();
        let pose = self.car.pose(world);
        let pos = pose.w_axis.truncate();
        // FUN_003FC940 (a racer's vt+0x44 → FUN_00414BF0; a cop's step does not run it): +0x134 = the launch timer is
        // set. A running action (+0x1AC ≠ 11) ends when the current behaviour's vt+0x2C reports done (the engage's
        // byte +0x10, 0x5C7E20; the route's is 0, 0x5C8250), or when its timer +0x1B0 runs below 0, which also skips
        // the rest of this frame's step (FUN_003FCEF0 re-enters the saved behaviour +0x174, the route, whose enter only
        // clears its +4). Then, past 5 s of race clock, the reactions to each local player within 50 m (x / z) not in
        // Stealth (powerup 4): `RamsPlayer` −2 → vt+0x50 FUN_00415360 (the others,
        // −3 / −5 / an index for the racers and `FishtailPlayer` / `BlockPlayer` / `AvoidSST` / `AttackCops`, are
        // in no shipped `.rac`); the turbo request (vt+0x64, below), the powerup use (FUN_003FD6C0 per car, then FUN_003FD2A0: `Game::ai_powerups`) and
        // last FUN_003FD8F8 (vt+0x6C): below 10 m/s (+0xE8), not in behaviour 3 / 4, with the burnout state +0x14E
        // below 2 and amount +0x150 below 0.8, the spline's flag and the wall distance +0x30 above 0 (both as the last
        // path frame left them), action 9 (FUN_003FD030(0, path, 9)) starts a 4 s launch (FUN_003FCF28(4.0)) steering
        // toward the road.
        let burnout = self.car.arcade.as_ref().map_or(0.0, |a| a.burnout);
        let vel = world.physics.bodies[self.car.chassis].linvel();
        let mut acted = false;
        if !self.cop {
            self.launch = self.launch_timer != 0.0;
            // FUN_003FCEF0 ends an action: +0x1AC = 11 (the timer and target 0) and the saved behaviour, the route, current.
            if let Some(t) = self.action {
                if self.ramming && self.ram_done {
                    (self.action, self.ramming) = (None, false);
                } else if t - dt < 0.0 {
                    (self.action, self.ramming) = (None, false);
                    acted = true;
                } else {
                    self.action = Some(t - dt);
                }
            }
            self.racer_stepped = !acted;
            if !acted {
                // FUN_00415360 → FUN_00414FC8(…, 0): at most one ram per 1.5 s of race clock among all racers, then a
                // draw of the simulation LCG (its `1 < r` test never holds) and the side-swipe test (`cop::alongside`,
                // wide); a ram stamps the clock and starts action 0 for 0.3 s at the player (FUN_003FD030(0.3, path,
                // 0, player) → FUN_003FC420(path, 6, 2): behaviour 6 with flags 2; its lead 1).
                if let (true, Some(p)) = (5.0 < clock && self.rams_player == -2, ram.0) {
                    if (p.pos.x - pos.x).powi(2) + (p.pos.z - pos.z).powi(2) < 2500.0 && 1.5 <= clock - ram.1 {
                        let _ = rand();
                        if cop::alongside(pos, vel, p.pos, p.vel, true) {
                            ram.1 = clock;
                            self.action = Some(0.3);
                            self.ramming = true;
                            self.ram_done = false;
                            log::info!("opponent {} t {clock:.1}: rams the player", self.id);
                        }
                    }
                }
                if vel.length() < 10.0 && self.car.burn_state < 2 && burnout < 0.8 && self.nav_ran && 0.0 < self.wall {
                    if self.launch_timer == 0.0 {
                        log::debug!("opponent {} t {clock:.1}: burnout launch", self.id);
                    }
                    self.action = Some(0.0);
                    self.launch_timer = 4.0;
                    self.launch = true;
                    self.launch_steer = recovery::launch_steer(self.road.0, pose.z_axis.truncate().normalize_or_zero());
                }
            }
        }
        // FUN_003FA988: the launch timer runs down; at 0, or with the burnout amount at 1, the launch ends. The spline's
        // flag clears (the navigator sets it again) and +0x30 = −8 until the corridor gives the wall distance.
        if 0.0 < self.launch_timer {
            self.launch_timer -= dt;
            if 1.0 <= burnout || self.launch_timer <= 0.0 {
                self.launch_timer = 0.0;
                self.launch = false;
            }
        } else {
            self.launch = false;
        }
        self.nav_ran = false;
        self.wall = -8.0;
        // Behaviour 6 with flags 2 (the ram; FUN_0040A5B0): its done byte +0x10 = not alongside the target
        // (FUN_00414FC8(…, 1), `cop::alongside`, wide). With the race route's direct goal (behaviour 1 +0x180, vt+0x18
        // FUN_0040CC98: its vt+0x34 FUN_0040E1B8 advances the window, then the window's first waypoint at y 0) and u =
        // the x / z direction from the car to it, n = (−u.z, 0, u.x) turned toward the target, the goal is the target
        // + 8u + 2n, its direction the unit vector from the car to it, speed scale 1 and floor 111.76 (250 mph). With no
        // window waypoint (the port's window gives none; the game reads its stale first slot) there is no goal and
        // FUN_003FB670 stops the car. The route's own running test (vt+0x1C, with the stall respawn) does not run.
        let mut direct = direct;
        if self.ramming {
            if let Some(p) = ram.0 {
                self.ram_done = !cop::alongside(pos, vel, p.pos, p.vel, true);
            }
            let first = match (&mut self.route, graph) {
                (Some(route), Some(g)) => route.update(g, pos, clock, rand).map(|(w0, _)| w0),
                _ => None,
            };
            direct = match (first, ram.0) {
                (Some(w0), Some(p)) => {
                    let to = Vec3::new(p.pos.x - pos.x, 0.0, p.pos.z - pos.z);
                    let u = to / to.length();
                    let r = Vec3::new(w0.x - pos.x, 0.0, w0.z - pos.z).normalize_or_zero();
                    let mut n = Vec3::new(-r.z, 0.0, r.x);
                    if n.x * u.x + n.z * u.z < 0.0 {
                        n = -n;
                    }
                    let point = p.pos + r * 8.0 + n * 2.0;
                    Some(cop::Goal { point, dir: (point - pos).normalize_or_zero(), speed: 1.0, floor: 111.76 })
                }
                _ => None,
            };
        }
        // The goal: the route window's first waypoint (at the car's height), passed toward the second, until the
        // navigator below replaces it.
        let routed = match (&mut self.route, graph) {
            _ if direct.is_some() => direct.map(|g| (g.point, g.dir)),
            _ if self.ramming => None,
            (Some(route), Some(g)) => route.update(g, pos, clock, rand).map(|(w0, w1)| {
                let at = w0.position(pos.y);
                let dir = match w1 {
                    Some(w1) => Vec3::new(w1.x - w0.x, 0.0, w1.z - w0.z).normalize_or_zero(),
                    None => (at - pos).with_y(0.0).normalize_or_zero(),
                };
                (at, dir)
            }),
            _ => None,
        };
        let (at, dir) = match routed {
            Some(g) => g,
            None => {
                // FUN_003FA988: the race route's running test (vt+0x1C FUN_0040E178 → FUN_0040CB68) reports its window
                // done and its direct goal (vt+0x18 FUN_0040CC98) gives none once done, or the window holds no waypoint
                // (FUN_003FB968 returns 0), so FUN_003FB670 makes the goal the car itself with scale and floor 0: the
                // racer brakes to a stop (also for a racer without a route, whose behaviour has nothing to walk).
                self.driver.goal = ai_driver::Goal { pos, ..Default::default() };
                self.driver.target_speed = 0.0;
                let body = &world.physics.bodies[self.car.chassis];
                let view = ai_driver::CarView {
                    pos,
                    x_row: pose.x_axis.truncate().normalize_or_zero(),
                    z_row: pose.z_axis.truncate().normalize_or_zero(),
                    velocity: body.linvel(),
                    speed: sim.speed,
                    rear_wheel_z: sim.wheels.get(2).map_or(0.0, |w| w.mount.z),
                };
                self.driver.set_cap(self.rubber_band.cap(view.velocity.length(), lead) * self.traffic_penalty);
                if self.launch {
                    return Some(self.driver.launch(self.launch_steer));
                }
                return Some(self.driver.update(&view, &tune, dt));
            }
        };
        // The navigator (FUN_00408FE0 → the spline's plan FUN_005B55F8): on a new waypoint list the corridor is rebuilt
        // (FUN_004097B8) with its current cell the segment nearest the car (FUN_005A9260) and the turn state reset;
        // the plan's goal on its arc replaces the interim goal when it gives one (GU-54).
        let (mut at, mut dir) = (at, dir);
        let mut brake: Option<(f32, f32)> = None;
        let mut road = None;
        if let (Some(route), None) = (&self.route, direct) {
            let list = route.path_list();
            if 2 <= list.len() {
                if self.nav.as_ref().is_none_or(|n| n.list != list) {
                    let corridor = corridor::Corridor::build(&list);
                    let current = corridor.nearest_segment([pos.x, pos.z]).unwrap_or(0);
                    let frame = corridor::Frame::at(&corridor.cells, current);
                    let (second, second_radius) = self.nav.take().map_or((None, None), |n| (n.second, n.second_radius));
                    self.nav = Some(NavState { list, corridor, current, frame, turn: spline::TurnState::default(), pending: true, second, planned: false, second_radius });
                }
                if let Some(nav) = &mut self.nav {
                    // FUN_00408FE0 sets the spline's flag after its plan (0x409148).
                    self.nav_ran = true;
                    // FUN_00408FE0: while +0x384 holds, once the car is inside its current cell (FUN_005A8E78) the
                    // second spline starts at corridor vt+0x88's point (FUN_005AEA98) and +0x384 clears.
                    if nav.pending && nav.current + 1 < nav.corridor.cells.len() && spline::in_cell(&nav.corridor.cells, nav.current, (pos.x, pos.z)) {
                        if let Some((p, d, c)) = spline::second_start(&nav.corridor, (pos.x, pos.z)) {
                            let frame = corridor::Frame::at(&nav.corridor.cells, c);
                            nav.second = Some(SecondSpline { pos: p, dir: d, current: c, frame, turn: spline::TurnState::default() });
                        }
                        log::debug!("opponent {} second spline: {:?}", self.id, nav.second.as_ref().map(|s| (s.pos, s.dir, s.current)));
                        nav.pending = false;
                    }
                    let z = pose.z_axis.truncate();
                    let (fx, fz) = (-z.x, -z.z);
                    let l = (fx * fx + fz * fz).sqrt();
                    if 0.0 < l {
                        let view = spline::NavView {
                            corridor: &nav.corridor,
                            current: nav.current,
                            frame: &nav.frame,
                            turn: nav.turn.turn,
                            pos: (pos.x, pos.z),
                            dir: (fx / l, fz / l),
                            speed: sim.speed.abs(),
                            two_wheel: self.car.wheel_count() == 2,
                        };
                        // FUN_0040A2F8(AI tune +0x08, spline): the road ahead into the goal record's +0x2C / +0x38.
                        road = nav.corridor.look_ahead(nav.current, [pos.x, pos.z], [fx / l, fz / l], sim.speed.abs(), tune.a08);
                        let mut turn = nav.turn;
                        let main = spline::plan(&view, &mut turn);
                        // FUN_004092B8: with a main plan, the second spline is planned once per list (+0xB08), +0xB09
                        // its success; while that holds the goal gets +0x20 = the x / z distance between the two
                        // splines' positions and +0x24 = the second's radius (FUN_005B3C40), FUN_00404778's brake cap.
                        if main.is_some() && !nav.planned {
                            if let Some(s) = &mut nav.second {
                                let sv = spline::NavView { corridor: &nav.corridor, current: s.current, frame: &s.frame, turn: s.turn.turn, pos: s.pos, dir: s.dir, speed: 0.0, two_wheel: false };
                                let mut st = s.turn;
                                nav.second_radius = spline::plan(&sv, &mut st).map(|g| g.radius);
                                s.turn = st;
                            }
                            log::debug!("opponent {} second plan: {:?}", self.id, nav.second_radius);
                            nav.planned = true;
                        }
                        if let (true, Some(r), Some(s)) = (nav.planned, nav.second_radius, &nav.second) {
                            let d = ((s.pos.0 - pos.x).powi(2) + (s.pos.1 - pos.z).powi(2)).sqrt();
                            brake = Some((d, r));
                        }
                        if let Some(mut g) = main {
                            // The side push (FUN_003FB968 → FUN_00409638 / FUN_00409640, then FUN_004092B8): the three
                            // nearest of each local player's midpoint with this car and every other racer's position;
                            // each at d = max(x / z distance, 1.75) < 6 adds unit(pos − p) · 0.18 / d, and the average
                            // moves the goal (FUN_005B3D50 → corridor vt+0x7C), rebuilt by vt+0x28 with the cap.
                            let mut pts: Vec<Vec3> = Vec::new();
                            for (id, ob) in &grid.objects {
                                let p = match (id, ob.kind) {
                                    (None, 0) => (ob.pos + pos) * 0.5,
                                    (Some(k), _) if *k != self.id => ob.pos,
                                    _ => continue,
                                };
                                if pts.len() < 3 {
                                    pts.push(p);
                                } else {
                                    let far = pts.iter().enumerate().map(|(i, q)| (i, (q.x - pos.x).powi(2) + (q.z - pos.z).powi(2))).fold((usize::MAX, 0.0f32), |b, (i, d)| if b.1 < d { (i, d) } else { b });
                                    if far.0 != usize::MAX && (p - pos).length_squared() < far.1 {
                                        pts[far.0] = p;
                                    }
                                }
                            }
                            let (mut sum, mut n) = ((0.0f32, 0.0f32), 0);
                            for p in &pts {
                                let (vx, vz) = (pos.x - p.x, pos.z - p.z);
                                let l2 = vx * vx + vz * vz;
                                let d = l2.sqrt().max(1.75);
                                if d < 6.0 {
                                    let (ux, uz) = if l2 < 1e-12 { (1.0, 0.0) } else { (vx / l2.sqrt(), vz / l2.sqrt()) };
                                    sum = (sum.0 + ux * 0.18 / d, sum.1 + uz * 0.18 / d);
                                    n += 1;
                                }
                            }
                            if 0 < n {
                                let push = (sum.0 / n as f32, sum.1 / n as f32);
                                if let Some(r) = view.side_push(g.radius, push) {
                                    let r = spline::capped_radius(r, view.speed);
                                    let (point, tangent) = spline::arc_goal(r, view.pos, view.dir);
                                    g = spline::Goal { radius: r, point, tangent };
                                }
                            }
                            at = Vec3::new(g.point.0, pos.y, g.point.1);
                            dir = Vec3::new(g.tangent.0, 0.0, g.tangent.1).normalize_or_zero();
                        } else if let Some((p, d)) = spline::fallback_goal(&nav.corridor, nav.current, view.pos) {
                            // FUN_0040A3D8: without a plan the goal is corridor vt+0x90's (FUN_005B0DC0) point on the
                            // next cross line and its direction (length 0.45, kept as the goal record holds it).
                            at = Vec3::new(p.0, pos.y, p.1);
                            dir = Vec3::new(d.0, 0.0, d.1);
                        }
                        nav.turn = turn;
                    }
                }
            }
        }
        // FUN_003FA988 after the navigator: +0x30 = corridor vt+0x18 (FUN_005AB230) at the car when the flag is set.
        if let (true, Some(nav)) = (self.nav_ran, &self.nav) {
            self.wall = spline::corridor_wall_distance(&nav.corridor.cells, nav.current, (pos.x, pos.z));
        }
        let k = self.progress.racer.next.unwrap_or(0);
        let body = &world.physics.bodies[self.car.chassis];
        let view = ai_driver::CarView {
            pos,
            x_row: pose.x_axis.truncate().normalize_or_zero(),
            z_row: pose.z_axis.truncate().normalize_or_zero(),
            velocity: body.linvel(),
            speed: sim.speed,
            rear_wheel_z: sim.wheels.get(2).map_or(0.0, |w| w.mount.z),
        };
        // FUN_00403450 mode 0: the obstacles (FUN_00406028) from the last curve (+0x104 / +0x194), then this frame's
        // curve and target speed, then the goal moved round them (FUN_00404FE8, the race path not special): the
        // speed becomes min(√(v² + 1.78816 · the x / z distance moved), the corner speed of the new curve).
        let (half_width, half_length, _) = self.car.bound_extents().unwrap_or((0.0, 0.0, 1.0));
        let z_row = pose.z_axis.truncate();
        let heading = avoid::racer_heading(z_row, sim.inputs.steer, body.linvel());
        let obstacles = match &self.curve {
            Some((pts, dirs)) => {
                let nearby: Vec<avoid::Obstacle> = grid
                    .objects
                    .iter()
                    .filter(|(id, ob)| *id != Some(self.id) && avoid::in_window(grid.origin, pos, heading, ob.pos))
                    .map(|(_, ob)| *ob)
                    .collect();
                let r = avoid::Racer { pos, z_row, vel: body.linvel(), heading, half_width, half_length, goal: at, pts, dirs, nav_flag: self.nav.is_some(), corridor: self.nav.as_ref().map(|n| (&n.corridor.cells[..], n.current)) };
                let obs = avoid::collect(&r, &nearby, &mut self.avoid_times);
                Some((obs, *pts, *dirs))
            }
            None => None,
        };
        let (tangent, pts) = ai_driver::curve(pos, at, dir);
        self.curve = Some((pts, ai_driver::curve_dirs(pos, at, dir)));
        // FUN_00404778's cap: with the goal's +0x20 positive, at most FUN_00404648(|+0x24|, +0x20).
        let cap = brake.filter(|(d, _)| 0.0 < *d).map_or(f32::MAX, |(d, r)| ai_driver::brake_speed(r, d, &tune));
        let mut speed = ai_driver::corner_speed(view.z_row, tangent, &tune).min(cap);
        let (mut at, mut dir) = (at, dir);
        if let Some((obs, pts, dirs)) = obstacles {
            let r = avoid::Racer { pos, z_row, vel: body.linvel(), heading, half_width, half_length, goal: at, pts: &pts, dirs: &dirs, nav_flag: self.nav.is_some(), corridor: self.nav.as_ref().map(|n| (&n.corridor.cells[..], n.current)) };
            if let Some((g, gd)) = avoid::choose(&r, &obs) {
                let moved = ((g.x - at.x).powi(2) + (g.z - at.z).powi(2)).sqrt();
                let v = (speed * speed + moved * 1.78816).sqrt();
                at = g;
                dir = gd;
                let (t2, _) = ai_driver::curve(pos, at, dir);
                speed = v.min(ai_driver::corner_speed(view.z_row, t2, &tune).min(cap));
                log::debug!("opponent {} avoids {} obstacles: goal ({:.0}, {:.0})", self.id, obs.len(), at.x, at.z);
            }
        }
        if let Some((d, l)) = road {
            self.road = (Vec3::new(d[0], 0.0, d[1]), l);
        }
        // FUN_00403450: speed · the scale (+0xD4), or the floor (+0xD8) when the scale is not positive or the floor is
        // below the speed and above the scaled speed (the route's waypoints: scale 1, floor 0).
        if let Some(g) = direct {
            speed = ai_driver::scaled_speed(speed, g.speed, g.floor);
        } else if self.disrupted {
            // FUN_003FA988: the route's scale 1 × 0.75 while the car's powerup is the Disruptor.
            speed = ai_driver::scaled_speed(speed, 0.75, 0.0);
        }
        // FUN_00403938: the active players and the other racers (DAT_00618B68) in this step's grid.
        let neighbours: Vec<_> = grid.objects.iter()
            .filter(|(id, o)| o.kind == 0 || (o.kind == 1 && *id != Some(self.id)))
            .map(|(_, o)| ai_driver::Neighbour { pos: o.pos, z_row: o.z_row, vel: o.vel })
            .collect();
        let blocked = ai_driver::blocked(pos, body.linvel(), &neighbours);
        self.driver.goal = ai_driver::Goal { pos: at, dir, road_dir: self.road.0, road_len: self.road.1, blocked, ..Default::default() };
        self.driver.target_speed = speed;
        self.driver.set_cap(self.rubber_band.cap(view.velocity.length(), lead) * self.traffic_penalty);
        // The racer's vt+0x44 → FUN_003FC940 → path vt+0x64 (FUN_00415C70, the race path 0x631470): with the slipstream
        // turbo able to fire and no request pending, FUN_003FD740 asks for one (+0x131) when the racer's speed (+0xE8)
        // is at least 26.8224 m/s, the road ahead at least 1 long, the car's heading within acos(0.98) of it
        // (−z · road direction > 0.98) and the road's length plus, when the goal's +0x20 is not negative, |+0x24| / 10
        // over 200. FUN_004032A8 hands it to the driver (+0x119) and clears it.
        let free = self.car.free();
        if let Some(s) = &self.car.slipstream
            && !acted
            && !self.cop
            && s.can_fire(self.car.locks & vehicle::locks::SST != 0, free)
            && !self.sst_request
            && 26.8224 <= view.velocity.length()
            && 1.0 <= self.road.1
            && 0.98 < -view.z_row.dot(self.road.0)
            && 200.0 < self.road.1 + brake.filter(|(d, _)| 0.0 <= *d).map_or(0.0, |(_, r)| r.abs() / 10.0)
        {
            self.sst_request = true;
        }
        // FUN_004032A8 (before the driver): path +0x132 → driver +0x11A, kept as the maximum.
        let p = std::mem::take(&mut self.path_nitro);
        if p != 0 && self.nitro_request < p {
            self.nitro_request = p;
        }
        // FUN_00417300's launch (+0x11C) returns before the request (+0x119) is looked at, so it waits for a driven frame.
        if self.launch {
            return Some(self.driver.launch(self.launch_steer));
        }
        let fire_request = std::mem::take(&mut self.sst_request);
        let out = self.driver.update(&view, &tune, dt);
        // FUN_00417300: the request (+0x119) sets the fire flag 4 when the steering (+0x18) is within ±0.01 and the
        // throttle (+0x0C) at least 0.99, and is dropped either way; the flag fires the turbo (FUN_002E1560, whose
        // FUN_002E14D0 tests the `SST` lock, car +0x14C bit 4).
        if fire_request && out.steer.abs() <= 0.01 && 0.99 <= out.throttle {
            if let Some(s) = &mut self.car.slipstream {
                if s.can_fire(self.car.locks & vehicle::locks::SST != 0, free) {
                    s.fire();
                    log::info!("opponent {} fires its slipstream turbo", self.id);
                }
            }
        }
        // FUN_00417300's nitro (+0x11A; its car +0x14C bit 3 test at 0x4175C0 always passes, FUN_002DF9A0 clearing an
        // AI car's bit 3): |steer| ≤ 0.05 and throttle ≥ 0.99 set flag 8 and drop the request, flag 8 firing the nitro
        // (FUN_002DABC0, with a nitro, car +0x180); otherwise the first such frame marks +0x12C = 0.33 and keeps the
        // car's position, and the request is dropped once the car is 150 m from there.
        if self.nitro_request != 0 {
            if out.steer.abs() <= 0.05 && 0.99 <= out.throttle {
                (self.nitro_request, self.nitro_wait, self.nitro_from) = (0, 0.0, Vec3::ZERO);
                if self.car.fire_nitro(world) {
                    log::info!("opponent {} fires its nitro (race trigger)", self.id);
                }
            } else if self.nitro_wait == 0.0 {
                (self.nitro_wait, self.nitro_from) = (0.33, pos);
            } else if 22500.0 <= self.nitro_from.distance_squared(pos) {
                (self.nitro_request, self.nitro_wait) = (0, 0.0);
            }
        }
        let wn = self.route.as_ref().map_or(0, |r| r.window.waypoints.len());
        log::debug!("opponent {} at ({:.0}, {:.0}) v {:.1} -> cp {k} goal ({:.0}, {:.0}) window {wn} target {:.1} lead {lead:.0}: {out:?}", self.id, pos.x, pos.z, view.velocity.length(), at.x, at.z, self.driver.target_speed);
        Some(out)
    }
}

/// Race trigger kind 16 on AI racer i (DAT_00618B68; FUN_005A6C40: none past the racer count): the cop path's park /
/// patrol (`cop::CopAi`), or for a race path (types 2 / 3) with mode 4 the nitro request (+0x132 = 2). A race path's
/// other modes force behaviour 1, the race route (FUN_003FC3D8(path, 1, 0)).
fn racer_action(opponents: &mut [OpponentCar], a: triggers::Action) {
    match a {
        triggers::Action::RacerPrepare(i) => {
            if let Some(ai) = opponents.get_mut(i).and_then(|o| o.cop_ai.as_mut()) {
                ai.trigger_park();
            }
        }
        triggers::Action::Racer { racer, mode } => {
            let Some(o) = opponents.get_mut(racer) else { return };
            match &mut o.cop_ai {
                Some(ai) => ai.trigger_patrol(),
                None if mode == 4 => o.path_nitro = 2,
                // FUN_003FC3D8(path, 1, 0): the current behaviour (the ram's behaviour 6, if any) is left and the race
                // route entered (FUN_0040CB40 clears its +4); a running action keeps its timer (+0x1AC / +0x1B0
                // untouched), and the route's vt+0x2C never reports done, so only the timer ends it.
                None => {
                    o.ramming = false;
                    log::debug!("opponent {racer}: race trigger re-enters the route (mode {mode})");
                }
            }
        }
        _ => {}
    }
}

/// Race trigger kind 12 on `ControlledTrain` record `record` (FUN_005A70F0 / FUN_005A71D0): with the record in the
/// list and its train claimed (index ≥ 0), FUN_00231E48 places the train at the record's position in the claimed
/// direction, moving at the record's speed when fired and stopped (speed 0) when prepared.
fn train_action(trains: &mut Option<trains::CityTrains>, records: &[(Vec3, f32, Option<(usize, bool)>)], record: usize, fire: bool) {
    let (Some(t), Some(&(position, speed, Some((k, forward))))) = (trains.as_mut(), records.get(record)) else { return };
    t.force(k, position, forward, if fire { speed } else { 0.0 });
    let cars: Vec<String> = t.trains[k].cars.iter().map(|c| format!("({:.0}, {:.0}, {:.0})", c.position.x, c.position.y, c.position.z)).collect();
    log::info!("race: controlled train {record} places train {k} at ({:.0}, {:.0}, {:.0}), forward {forward}, speed {:.0}; cars {}", position.x, position.y, position.z, if fire { speed } else { 0.0 }, cars.join(" "));
}

/// FUN_00402700 at 0x402A10: a car whose path object's +8 is 1 (only the cop path FUN_00411000 stores 1; the racer
/// base 0, record type 1 2, race types 10 / 11 4, 15 5, 20 6, the session flag's path 7) takes the `SST` lock
/// (car +0x14C bit 4) alone; every other racer runs FUN_002DF9A0's AI branch (`career::ai_locks`; the port's session
/// is single-player, DAT_00619B00 = 1).
fn racer_locks(mut c: vehicle::Car, cop: bool, career: Option<&(career::Tables, career::Unlocker, career::Profile)>) -> vehicle::Car {
    if cop {
        c.locks |= vehicle::locks::SST;
    } else if let Some((_, u, p)) = career {
        c.locks = career::ai_locks(u, p, 1);
    }
    c
}

/// The slipstream bar's inputs (FUN_0028C6C8): the slipstream charge, or with the burnout car +0x150 non-zero (or no
/// slipstream turbo) the burnout while the state +0x14E > 0.
fn turbo_hud(c: &vehicle::Car) -> hud::TurboHud {
    let burnout = c.arcade.as_ref().map_or(0.0, |a| a.burnout);
    match &c.slipstream {
        Some(t) if burnout == 0.0 => {
            let free = c.free();
            hud::TurboHud { value: t.charge, burnout: false, ready: t.can_fire(c.locks & vehicle::locks::SST != 0, free) }
        }
        _ => hud::TurboHud { value: if 0 < c.burn_state { burnout } else { 0.0 }, burnout: burnout != 0.0, ready: false },
    }
}

/// The player's `.carcfg`: `--carcfg NAME`, else the car's stock preset `<vp>.carcfg`.
fn player_carcfg_result(args: &Args) -> Option<Result<Tune>> {
    let car = args.car.as_deref()?;
    let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let cfg_name = args.carcfg.clone().unwrap_or_else(|| sound::vp_name(car));
    let tune_dir = args.tune.as_deref().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("../assets/tune"));
    Some(Tune::load(tune_dir.join("vehicle").join("customdata").join(format!("{cfg_name}.carcfg"))))
}

/// The game's PC keyboard map (`<audio>/tune/controller/pc_controls_keyboard_only.map`), without the settings'
/// `key_bindings`.
fn keyboard_map_file(args: &Args) -> Option<controlmap::KeyboardMap> {
    let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
    let path = root.join("tune").join("controller").join("pc_controls_keyboard_only.map");
    controlmap::KeyboardMap::load(&path).map_err(|e| log::warn!("keyboard map: {e:#}")).ok()
}

fn player_carcfg(args: &Args) -> Option<Tune> {
    player_carcfg_result(args)?.ok()
}

fn load_car_tune(args: &Args) -> Option<crate::carsim::tune::CarTune> {
    let car = args.car.as_deref()?;
    let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
    // The player's `.carcfg` (`--carcfg`, else the car's stock preset): its blend level +0xDD is the reset's −1, so
    // the car is tuned per part by its upgrade levels (FUN_002C2FF0 → FUN_002E2300), and its wheel settings apply
    // (FUN_002E01F8).
    let cfg_name = args.carcfg.clone().unwrap_or_else(|| sound::vp_name(car));
    let cfg = player_carcfg_result(args)?;
    let levels = cfg.as_ref().map(|c| crate::garage::Upgrades::from_carcfg(c).state).unwrap_or_default();
    // The bike branch (model +0x3814 = 2) differs only in which stat moves the arcade wobble, which bikes never use.
    let mut tune = car_tune_with(&root, &sound::vp_name(car), |p| crate::carsim::tune::CarPhysics::load_upgraded(p, &levels, false))?;
    match cfg {
        Ok(cfg) => tune.carcfg_wheels = Some(crate::carsim::carcfg::WheelSettings::from_carcfg(&cfg)),
        Err(e) => log::warn!("{cfg_name}.carcfg: {e:#}; the wheels keep the tune's sizes and the stock upgrades"),
    }
    Some(tune)
}

/// The tune blended toward the fully upgraded one at `t` (FUN_002E2290; carcfg +0xDD / 100).
fn car_tune_upgraded(root: &std::path::Path, vp: &str, t: f32) -> Option<crate::carsim::tune::CarTune> {
    car_tune_with(root, vp, |p| crate::carsim::tune::CarPhysics::load_blended(p, t))
}

fn car_tune_with(
    root: &std::path::Path,
    vp: &str,
    load: impl FnOnce(&std::path::Path) -> anyhow::Result<crate::carsim::tune::CarPhysics>,
) -> Option<crate::carsim::tune::CarTune> {
    let path = root.join("vehicles").join(format!("{vp}.physics.json"));
    match load(&path) {
        Ok(p) => {
            log::info!("car physics: {}", path.display());
            let mut tune = p.stock;
            tune.driver = p.driver;
            tune.bound = p.bound;
            tune.damage = p.damage;
            tune.stuck = p.stuck;
            tune.zone_handling = p.zone_handling;
            match crate::carsim::surface::Surfaces::load(&root.join("physicslib")) {
                Ok(s) => tune.surfaces = s,
                Err(e) => log::warn!("physics surfaces unavailable ({e:#}); wheels use grip 1 everywhere"),
            }
            Some(tune)
        }
        Err(e) => {
            log::warn!("car physics unavailable ({e:#}); using the interim Rapier vehicle");
            None
        }
    }
}

/// E-08: a panic is logged and written with a backtrace to `mc3-crash.txt` beside the executable (or in the
/// working directory when that is not writable), then the default hook runs.
fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let report = format!("MC3DE {} crashed (unix time {when})
{info}

backtrace:
{backtrace}
", env!("CARGO_PKG_VERSION"));
        log::error!("{info}");
        let beside_exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("mc3-crash.txt")));
        let written = beside_exe.iter().chain([std::path::PathBuf::from("mc3-crash.txt")].iter())
            .find(|p| std::fs::write(p, &report).is_ok()).cloned();
        if let Some(p) = written {
            eprintln!("crash report written to {}", p.display());
        }
        default(info);
    }));
}

/// The arguments' derived values: the split layout and the race's own world scene.
fn prepare_args(mut args: Args) -> Args {
    // The players' layout (session +0x54) when --split does not pick one: two players stacked (layout 2), three or
    // four in quarters (3), as the HUD's per-player tunes place them (hud.md "Frame and placement").
    if args.split == 0 {
        args.split = split_layout(args.players);
    }
    if let Some(scene) = race_world_scene(&args).filter(|s| *s != args.scene) {
        log::info!("race world: {scene} (the race's .rinf)");
        args.scene = scene;
    }
    args
}

/// The stack of a thread that loads or runs the game: the size build.rs reserves for the main thread.
const GAME_STACK: usize = 32 * 1024 * 1024;

fn main() -> Result<()> {
    BOOT.get_or_init(Instant::now);
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn")).init();
    install_panic_hook();
    let args = prepare_args(parse_args()?);
    if let Some(dir) = &args.import_ps2 {
        return import_ps2_save(&args, std::path::Path::new(dir));
    }
    if let Some(out) = &args.export_ps2 {
        return export_ps2_save(&args, std::path::Path::new(out));
    }
    if let Some(out) = &args.sound_check {
        let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
        return sound::GameAudio::sound_check(&root, args.car.as_deref().unwrap_or("vp_350z_04"), std::path::Path::new(out));
    }
    if args.replay_check > 0 {
        let r = replay_check(&args, args.replay_check)?;
        println!("{r}");
        return if r.desync.is_none() { Ok(()) } else { Err(anyhow::anyhow!("replay desync")) };
    }
    if args.shot.is_some() {
        let mut game = Game::load(&args)?;
        // The headless runs keep the plain frame (no replay recorder).
        game.replay = None;
        return screenshot(&args, game);
    }
    // Audio first, so a load-screen clip plays while the city loads (loader at 0x1AC3D0; only a `--race` /
    // `--garage` boot is a type 0..2 load). The game's rand() seed has been advanced by many calls by then, so the
    // clip's pick is seeded from the clock here.
    let sound = (!args.mute).then(|| game_audio(&args));
    // The game loads on a worker thread behind the front end's loading screen (`Loading`).
    // The legal screen (U-02): entering the front end (app state 7, FUN_001A5B08) with the boot flag 0x619B07 set
    // (1 in the executable's data until the first front-end screen, FUN_00362F10, clears it) or 0x619B06 (set when
    // the menus replay `mc3intro`, FUN_003632D0) shows loading screen 4 (FUN_001AA9E8(0, 4, 1) at 0x1A5E18), the
    // Flash pack `legal_<lang>` on the PAL disc (FUN_001AB138). The engine has no front end yet (U-03), so after the
    // boot movies (`--intro`) the legal screen covers the first load.
    // A windowed `--main-menu` (no --shot) also ends at the title.
    let legal = args.movies.last().is_some_and(|m| m == "mc3intro") || (args.main_menu && args.shot.is_none());
    let mut clip_rand = sound::GameRand::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1));
    let loading = Loading::start(&args, legal, false, sound.as_ref().filter(|_| args.movies.is_empty()).map(|s| (s, &mut clip_rand)), None);
    let game = Game::base(&args, Scene::default());
    let keymap = {
        let mut map = keyboard_map_file(&args);
        if !args.settings.key_bindings.is_empty() {
            let m = map.get_or_insert_with(Default::default);
            for problem in m.rebind(&args.settings.key_bindings) {
                log::warn!("settings key_bindings: {problem}");
            }
        }
        map
    };
    let pad_map = {
        let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
        let scheme = args.settings.pad_scheme.to_ascii_lowercase();
        let scheme = if matches!(scheme.as_str(), "a" | "b" | "c") { scheme } else { "a".into() };
        let path = root.join("tune").join("controller").join(format!("psx2_controls_automatic_{scheme}.map"));
        match args.settings.pad_bindings.as_deref() {
            Some(b) if b.len() == 40 => Some(controlmap::PadMap::from_bindings(&std::array::from_fn(|i| (b[i][0], b[i][1])))),
            _ => controlmap::PadMap::load(&path).map_err(|e| log::warn!("pad map: {e:#}")).ok(),
        }
    };
    let mouse_map = args.settings.mouse_steering.then(|| {
        let dir = std::path::Path::new(&args.scene).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let root = args.audio.clone().map(std::path::PathBuf::from).unwrap_or_else(|| dir.join("audio"));
        controlmap::PadMap::load(&root.join("tune").join("controller").join("pc_controls_mouse.map")).map_err(|e| log::warn!("mouse map: {e:#}")).ok()
    }).flatten();
    let mut app = App { input: input::Input::new(keymap, pad_map, mouse_map, args.settings.manual_transmission, (args.settings.steering_sensitivity.clamp(-10, 10) as f32 * 0.1).clamp(-1.0, 1.0)), game, gfx: None, keys: HashSet::new(), looking: false, last: Instant::now(), title_timer: 0.0, overlay: false, fps: 0.0, console: Default::default(), sound, last_controls: Controls::default(), movie_queue: args.movies.iter().cloned().collect(), title: None, movie: None, movie_prev_pad: 0, fe_music: false, quit: false, wheel: 0.0, script_start: Instant::now(), movie_keys: movie::SkipInput::default(), pause: None, pause_closing: None, pause_font: None, typed: Vec::new(), menu_prev_pad: 0, menu_prev_mouse: 0, menu_cursor_at: None, race_ctrl: None, career: None, career_movie: false, career_session: false, career_tokyo: false, replay_paused: false, replay_advance: false, replay_pending: None, replay_idle: 0.0, replay_keys: 0, loading: Some(loading), pending_switch: None, args };
    EventLoop::new()?.run_app(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod frustum_tests {
    use super::*;

    /// `--input-script` entries: key and pad presses gain their releases, sorted by time.
    #[test]
    fn input_script_parses() {
        let e = parse_input_script("2:pad:cross:0.5;1:key:Enter;3:row:4:r;0.5:wheel:-1;4:quit").unwrap();
        let times: Vec<f32> = e.iter().map(|(t, _)| *t).collect();
        assert_eq!(times, [0.5, 1.0, 1.1, 2.0, 2.5, 3.0, 4.0]);
        assert!(matches!(e[3].1, ScriptEvent::Pad(0x40, true)) && matches!(e[4].1, ScriptEvent::Pad(0x40, false)));
        assert!(matches!(e[1].1, ScriptEvent::Key(KeyCode::Enter, true)));
        assert!(matches!(e[5].1, ScriptEvent::Row(4, 1)));
        assert!(parse_input_script("1:pad:x").is_err() && parse_input_script("x:log").is_err());
    }

    #[test]
    fn voices_take_the_nearest_listener() {
        // Two listeners looking along −z, 100 m apart; a voice 4 m right of the second's distance origin.
        let at = |x: f32| (Vec3::new(x, 0.0, 2.0), Vec3::new(x, 0.0, -1.0), Vec3::X);
        let ls = [at(0.0), at(100.0)];
        let (d, pan) = nearest_listener(&ls, Vec3::new(104.0, 0.0, -1.0));
        assert!((d - 4.0).abs() < 1e-4);
        assert!(0.0 < pan);
        // A tie keeps the first.
        assert_eq!(nearest_listener(&ls, Vec3::new(50.0, 0.0, -1.0)).0, 50.0);
    }

    #[test]
    fn start_grid_two_columns_back_from_the_point() {
        assert_eq!(grid_offset(0, 1, 0.3), Vec3::ZERO);
        // Heading 0 faces −z: columns along x, rows back along +z.
        assert_eq!(grid_offset(0, 2, 0.0), Vec3::new(-1.25, 0.0, 0.0));
        assert_eq!(grid_offset(1, 2, 0.0), Vec3::new(1.25, 0.0, 0.0));
        assert_eq!(grid_offset(2, 3, 0.0), Vec3::new(-1.25, 0.0, 6.0));
        assert_eq!(split_layout(1), 0);
        assert_eq!(split_layout(2), 2);
        assert_eq!(split_layout(3), 3);
    }

    #[test]
    fn game_step_clamps_to_a_twenty_fifth_and_quantises() {
        let (r, w) = game_step(1.0 / 60.0, 1.0);
        assert_eq!(r, 1092.0 / 65535.0);
        assert_eq!(w, r);
        assert_eq!(game_step(0.2, 1.0).0, 2621.0 / 65535.0);
        assert_eq!(game_step(0.0, 1.0).1, 1e-4);
        let (r, w) = game_step(1.0 / 30.0, 0.239);
        assert!((w - r * 0.239).abs() < 1e-9);
    }

    #[test]
    #[allow(deprecated)]
    fn sphere_frustum_test() {
        let proj = glam::Mat4::perspective_rh(1.0, 1.0, 0.1, 1000.0);
        let view = glam::Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), Vec3::Y);
        let m = proj * view;
        assert!(sphere_in_frustum(&m, Vec3::new(0.0, 0.0, -50.0), 1.0));
        assert!(!sphere_in_frustum(&m, Vec3::new(0.0, 0.0, 50.0), 1.0));
        // Behind, but large enough to reach the near plane.
        assert!(sphere_in_frustum(&m, Vec3::new(0.0, 0.0, 5.0), 10.0));
        assert!(!sphere_in_frustum(&m, Vec3::new(500.0, 0.0, -50.0), 1.0));
    }
}

/// One camera step after a physics step: the camera's update, the POV sphere push-out (FUN_00591408) and the chase
/// collision (FUN_00593620).
fn step_camera(cam: &mut ChaseCamera, car: &Car, world: &World) {
    let mut input = car.camera_input(world);
    if cam.wipeout {
        // The wipeout camera's target matrix +0x70 is the body's (car +0x68 → +0xC, +0x60: its rotation, position the
        // centre of mass +0x84; 0x515D5C), and the player update's hill camera terms (+0x1B0 / +0x1B4) go to the
        // camera of slot 9 + index only (its activation FUN_00591B50 zeroes its own).
        let body = &world.physics.bodies[car.chassis];
        input.pose = glam::Mat4::from_rotation_translation(*body.rotation(), body.center_of_mass());
        input.hill = None;
    }
    cam.update(&input, PHYSICS_DT);
    cam.push_out(&|c, r| world.sphere_contact(c, r, car.chassis));
    cam.collide(Some(&|o, m, r| world.sweep_sphere(o, m, r, car.chassis)), PHYSICS_DT);
}

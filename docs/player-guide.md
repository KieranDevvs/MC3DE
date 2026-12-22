# MC3DE player guide

MC3DE runs *Midnight Club 3: DUB Edition Remix* content natively on PC from **your own PAL disc**
(SLES-53717). No game data ships with the project. This guide covers setup, controls, settings and troubleshooting.
The port is unfinished: you can drive around the cities, but there is no career, race or front end yet
(`docs/port-checklist.md` tracks what is done).

## 1. Setup

Requirements:
- the .NET 10 SDK;
- a Rust toolchain (stable, edition 2024);
- a GPU with Vulkan, DX12, Metal or OpenGL;
- about 10 GB free for the extracted disc and the exports;
- ffmpeg on the PATH, only for the movies.

1. Dump your disc to an `.iso` and put it in the repository root. It is git-ignored.
2. Run the one-step setup:

   ```
   dotnet run --project src/MC3DE.Tool -- setup "<your image>.iso"
   ```

   It checks that the disc is the PAL release, extracts it to `game/`, and exports everything the engine loads to
   `out/engine/` (cities, collision, audio, tunes, strings, cars). Other regions or builds are rejected with a
   message. `--check-only` only validates the disc. A rerun keeps the files already extracted.
3. Optional: the movies (several GB):

   ```
   dotnet run --project src/MC3DE.Tool -- movies game/VIDEO out/engine/movies --engine
   ```

4. Run the engine:

   ```
   cd engine
   cargo run --release                                        # the retail boot (movies, legal screen, title)
   cargo run --release -- --no-intro                          # straight to the main menu
   cargo run --release -- tokyo_dusk_rainy --car vp_350z_04   # an explicit scene: drive a car in Tokyo
   cargo run --release -- atlanta_midnight_clear              # an explicit scene: the fly camera
   ```

   There are three ways to start. With no arguments the game boots as on the console: the boot movies (skipped
   when they are not exported), the legal screen, the title (Press Start), the save select and the main menu.
   `--no-intro` goes straight to the main menu with your newest save loaded (the save select only opens when there
   is no save yet). Naming a scene (and a car) drops you straight into that city, with no menus.

The engine finds `out/engine` by itself; `--data <dir>` or the `MC3_DATA` variable point elsewhere.

## 2. Controls

### Driving: keyboard

The keyboard follows the game's own PC keyboard map (`pc_controls_keyboard_only.map`), plus WASD:

| Action | Keys |
|---|---|
| Throttle / brake (reverse when stopped) | Up / Down, or W / S |
| Steer | Left / Right, or A / D |
| Handbrake | Space |
| Stunt / lean (WEIGHT_XFER) | Left Shift |
| Shift up / down (manual gearbox only) | E / Q |
| Reset the car | R |
| Next camera (CAM_UP: chase1 → bumper POV → chase4 → 3 → 2) | C (the PC map's CAM_UP key) |
| Look back (LOOKBACK, held) | Numpad 0 (the PC map's LOOKBACK key) |

### Driving: gamepad

Gamepads use the PS2 control schemes A, B and C (`pad_scheme` setting, default A), as on the console:

| Action | Scheme A | Scheme B | Scheme C |
|---|---|---|---|
| Gas | Cross | Cross | R1 |
| Brake / reverse | Square | Square | L1 |
| Extra throttle | Right stick up | Right stick up | — |
| Look round the car while paused (L1 / R1 zoom) | Right stick | Right stick | Right stick |
| Steer | Left stick | Left stick | Left stick |
| Handbrake | R1 | L3 | Cross |
| Stunt / lean | L1 | L1 | Circle |

Triangle or Start (Escape, B or P on the keyboard) skips the shot before a race.

With an Xbox-style pad, Cross is A, Square is X, Circle is B and Triangle is Y. Triangle (Y) also resets the car;
that is an engine debug key.

### Other keys

| Key | Action |
|---|---|
| F2 | Chase / fly camera (C is the game's CAM_UP key) |
| WASD, Q / E, right mouse, Shift | Fly camera: move, down / up, look, fast |
| 1 – 4 | Atlanta, Detroit, San Diego, Tokyo |
| T / Y | Cycle time of day / weather |
| M / N | Next music track / music on-off |
| F3 | Debug overlay (fps, car state, audio) |
| F5 / F6 | Debug teleport: next reset point of the city / below the fly camera |
| P | Print the fly camera as a `--cam` argument |
| Esc | Quit (during a movie it counts as a skip input) |

### Skipping movies

- Press a keyboard key or a controller button, or click the mouse during either Rockstar logo.
  One press skips both logos and starts the main intro immediately.
- The intro skips on any input after 0.5 s, once the game has loaded. Until then a loading symbol turns in the
  lower right corner. The legal screen follows; the same inputs skip it to the title.
- Other movies skip on Start or Cross after 0.5 s. On the keyboard these are P and Enter.

## 3. Settings

`settings.json` is in `%APPDATA%\MC3DE` on Windows, and in `$XDG_CONFIG_HOME/mc3de` or `~/.config/mc3de` elsewhere.
The `MC3_SETTINGS` variable overrides the path. The file is written with the defaults on the first run; delete it to
reset. Command-line options override it.

| Field | Default | Meaning |
|---|---|---|
| `width`, `height` | 1280, 720 | Window size |
| `window_mode` | `windowed` | `windowed` or `borderless` |
| `vsync` | true | Vertical sync |
| `msaa` | 1 | 1 (off, as on the PS2), 2, 4 or 8; a count the GPU lacks becomes its next lower one |
| `texture_filtering` | 1 | Anisotropic filtering, 1 (off, as on the PS2) – 16: roads and walls stay sharp into the distance |
| `ambient_occlusion` | 0 | Darker corners and creases, and under cars: 0 off, 1 low, 2 high |
| `road_reflections` | 0 | Signs, lights and buildings on screen mirrored in the road, stronger in rain: 0 off, 1 low, 2 high |
| `bloom` | 0 | Light spreading around bright signs and lamps, on top of the game's own glow: 0 off, 1 low, 2 high |
| `sharpening` | 0.0 | Sharpening, 0 – 1 |
| `render_scale` | 1.0 | Scene resolution, 0.25 – 2 |
| `fxaa` | false | FXAA post filter |
| `dlss` | `off` | NVIDIA RTX cards on Vulkan, in builds made with DLSS: `dlaa` (full resolution, the best picture), `quality`, `balanced`, `performance` or `ultra-performance`. Takes the place of MSAA, FXAA and the render scale. There is no frame generation |
| `backend` | `auto` | `vulkan`, `dx12`, `metal` or `gl` |
| `volume_master`, `volume_music`, `volume_effects` | 1.0 | Volume sliders on top of the game's own mix |
| `mute` | false | No audio |
| `manual_transmission` | false | Manual gearbox (the PS2 is always automatic) |
| `pad_scheme` | `a` | PS2 control scheme for gamepads: `a`, `b` or `c` |
| `mouse_steering` | `false` | Drive with the mouse, as the game's unreleased PC mouse scheme does: the cursor's position across the window steers; left button gas, right brake, middle handbrake |
| `vibration` | `true` | Gamepad vibration (the game's Vibration On / Off option): the game's effects for skids, bumps, rough surfaces, impacts, wrecks and boosts |
| `lod_bias` | `1.0` | Car detail distance scale (0.25 – 8): cars switch to their simpler models this many times farther than on the PS2 |
| `draw_distance` | `1.0` | Far clipping distance scale (0.25 – 8) over the game's 1600 m |
| `shadows` | `true` | Set to `false` to disable traffic drop shadows and their ground checks. Car neon stays on. |
| `effects_quality` | `2` | `2` enables framebuffer glow and speed blur, `1` keeps glow only, and `0` disables both. Weather, particles and HUD remain active. |
| `mods` | `[]` | Mod folders, laid out like the exported data folder (`out/engine`): a file there replaces the exported file at the same path (earlier folders win) |
| `steering_sensitivity` | 0 | The game's Steering Sensitivity option, −10 – 10 |
| `language` | `en` | Text language: `en`, `es`, `fr`, `de` or `it` (`--language`) |
| `music_channel` | `All_Cities` | Music channel: `Rap`, `Pop`, `Techno`, `Drum`, `Dance` or `All_Cities` (`--music-channel`) |
| `rear_mirror` | `2` | Rear-view mirror: `0` always, `1` never, `2` in races with AI opponents (the game's default) (`--rear-mirror`) |
| `hud_aspect` | `4:3` | HUD, pause and loading screens on wide or tall windows: `4:3` keeps their PS2 shape, centred; `stretch` fills the window like the PS2's 16:9 mode (`--hud-aspect`) |

## 4. Troubleshooting

- **Setup rejects the disc**: only the PAL SLES-53717 disc is supported (checked by the SHA-1 of its executable).
  The message says what did not match. Re-dump the disc if it should be that release.
- **Black screen or no adapter**: try another backend with `--backend dx12`, `--backend vulkan` or `--backend gl`.
  The engine has no DX11 backend; DX11-class GPUs run through Vulkan or GL.
- **No sound**: check `mute` in the settings and the default output device. Without an output device the engine runs
  silently.
- **A movie does not play**: export it with the `movies` command above. The log names the missing file.
- **Gamepad ignored**: the engine uses the first pad gilrs finds. Unknown pads get a default mapping, which the log
  mentions.
- **Crash**: a report with a backtrace is written to `mc3-crash.txt` beside the executable, or to the working
  directory. Please include it when reporting a problem.

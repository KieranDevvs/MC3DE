# Engine runtime model (E-11)

How the Rust engine (`engine/`) organises game objects, and why. The decision: **plain owned subsystems, not an
ECS.** Each kind of game object lives in its own module with its own state and update function, owned by one `Game`
struct and stepped in a fixed order. This mirrors how the PS2 game itself is built: typed managers and per-class
update lists (for example the car dispatcher FUN_002C3338, the renderer slot table FUN_0024A810, the prop class
lists), not a generic component store. Porting traced code is then a matter of porting each manager's update.

## Layers

| Crate | Role |
|---|---|
| `mc3-assets` | Loads the exported data: glTF scenes (`Scene`: meshes, materials, textures, instances, extras such as `spawnShift` and `cityBounds`), tune files, prop light tables, reset points, fog packs, occluders. No game logic. |
| `mc3-render` | wgpu renderer. A `Scene` is uploaded once as a model (`ModelId`); afterwards only per-instance transforms and colours change (`set_instances`, `set_instances_colored`). Passes follow the game's (`Pass`: opaque, decal, additive, blend, prop, card, sky, translucent). Also the 2D UI layer (sprites, dynamic textures). |
| `mc3-audio` | cpal mixer: voices, streams, banks. |
| `mc3` | The game: the objects below, input, settings, the window loop. |

## Ownership

```
App (window, input devices, audio, movie playback, debug overlay)
└── Game (everything simulated and drawn; also used headless by --shot / --simulate)
    ├── city: Scene + city_model        static city geometry, drawn by the renderer
    ├── env: Environment                fog, sky, colour filter of the variant
    ├── world: World                    Rapier physics: city collision (trimesh, surface per collider)
    │   ├── car: Car                    chassis body + carsim::CarSim (+ arcade::Arcade)
    │   └── props: Props                one body per placed library prop, linked to city instances
    ├── trains: CityTrains              track-following trains / trams (own models)
    ├── reflectors, debris, particle fog, particles   per-city effect systems (own models / dynamic layers)
    ├── chase / fly                     cameras
    └── variant, scene_dir, tune_dir    what is loaded, for switching city / time / weather
```

- **One owner per object.** A subsystem owns its state and, when it draws, its `ModelId`. Cross-references use
  handles (`RigidBodyHandle`, `ModelId`, instance indices), never shared pointers. Rapier's sets are the only shared
  store: the car and the props hold body handles into `World::physics`.
- **Links between simulation and drawing** are by index: a prop body keeps the city instance indices it moves
  (`Props::update` returns new transforms for the city model); the car keeps its model's rest transforms; trains own
  their models.
- **Data → objects:** the .NET tooling exports everything to glTF / JSON / WAV (`mc3de world`, `audio`, …); the engine
  builds objects from those files only (`Scene::load`, `Props::load`, `CarTune`, …).

## Frame

`App` runs one frame as:

1. Input → `Controls` (keyboard map, pad schemes; `input.rs`).
2. `Game::tick(controls, dt)`: trains and debris with the real `dt`; the car, chase camera and physics in fixed
   1/60 s steps from an accumulator (`car.update` → `world.physics.step()` → camera update and collision), as the
   game's 60 Hz frame (PC-02).
3. `GameAudio::update(car state, dt)`: engine sound with `dt`, tyre / impact logic in 1/60 s steps.
4. `Game::sync(renderer)`: pushes per-frame transforms (car interpolated between physics steps (E-04), props that
   moved, trains, reflectors, effect layers) to the renderer.
5. `renderer.render(frame)` in the game's pass order, then the HUD / overlay sprites.

## Why not an ECS

- The game's objects are few kinds with very different, traced update orders; a component store would add a
  mapping layer between the reverse-engineered code and the port without removing any.
- Rendering is already batched per model and pass in `mc3-render`, so an ECS would not buy draw batching.
- Counts are small (one player car, a few thousand props, hundreds of reflectors), within what plain `Vec`s handle.

When traffic, peds and opponents arrive (AI-02, W-06, AI-03) they get their own managers in the same way (a
`Traffic` owning its cars' bodies and model instances), stepped from `Game::tick` in the game's order.

## Agent control channel (port tool)

`mc3 [scene] --control PORT` (off by default; with no scene it keeps the default start: the retail boot, or the main
menu with `--no-intro`) listens on `127.0.0.1:PORT` only (`control.rs`) so an agent can
drive the windowed game without OS-level input: the window needs no focus, and the player's keyboard, mouse and
pads keep working. The agent is an extra input source merged with the real one: its pad buttons are OR-ed into
pad 0's word (the `--input-script` plumbing, `Input::script_pad`), each stick axis takes whichever of the real and
agent values is further from centre (`input::merge_sticks`), and the analog drive takes the larger throttle and
brake and the steer of larger magnitude (`input::merge_drive`). A minimised window keeps updating (no draws).

One command per line; one reply line per command (`ok`, `ok <detail>`, `error: <why>`, or JSON for `state`):

| Command | Effect |
|---|---|
| `pad <button> [secs]` | pad 0's button held `secs` (default 0.1): `cross circle square triangle start select up down left right l1 r1 l2 r2 l3 r3` |
| `script <event>` | one `--input-script` event at once, without its time: `script row:2` (the cursor over the top menu's third row), `script click:left` |
| `key <KeyCode>` | a key press (winit `KeyCode` name, e.g. `Enter`, `ArrowDown`, `KeyP`) released 0.1 s later |
| `stick <lx> <ly> <rx> <ry>` / `stick off` | pad 0's sticks (0..255, 128 centre) |
| `throttle <0..1>`, `steer <-1..1>` (+1 left), `brake <0..1>` / `drive off` | the analog drive |
| `wait <secs>` / `frames <n>` | the reply comes after that wall time / that many updates |
| `shot <path>` | the next presented frame saved as a PNG (`ok WxH path`; not while minimised) |
| `state` | `{"app", "loading", "paused", "screen", "menu": {"selected", "items"}, "race": {"state", "type"}, "player": {"pos", "heading", "pitch", "speed", "rig": {"dirs", "colors", "ambient"}, "eye", "look", "fovy"}, "rivals": [{"uid", "mode", "state", "pos", "speed", "start", "countdown"}], "opponents": [{"pos", "velocity"}] (a race's, m/s), "walkers": [{"pos", "facing", "reaction", "head"}] (within 80 m of the camera), "scene", "race_name", "frame", "clock" (the game clock, DAT_0070E524)}` (heading in `tp`'s convention; `rig` is the player car rig as the update leaves it, after the halving, slot 1 added at the draw; `eye`, `look` and `fovy` the last frame's camera position, view direction and vertical field of view in degrees, GU-128). Rival mode 0 follows a route, 1 races to the supplied start position, 2 picks immediately. Positions are world XYZ, countdown in seconds. Garage `screen` reports `garage:<movie selection id>` with optional `:help` / `:dialog`, or `garage:hidden`. |
| `tp x,y,z,h` | the player's car teleported (heading degrees) |
| `ability` | one charge into the player's special ability gauge (`pad l3` uses it; `--cheat` can force the kind; GU-160) |
| `speed v` | the player's car set moving forwards at `v` m/s, wheels and engine untouched (V-04) |
| `powerup k [hit \| deflect]` | the player holds powerup type `k` (0..12, abilities.md; IN_ZONE fires it), or with `hit` its effect starts on them, or with `deflect` their Shield turns one back from 5 m behind and 3 m to the right, for a PCSX2 comparison (GU-162) |
| `tp-racer i x,y,z,h [park]` | opponent `i`'s car teleported (heading degrees; error when there is no such racer), to set up a view for a PCSX2 comparison (GU-94); `park` keeps it braked there with no AI goal until it is placed again without `park` (GU-128) |
| `quit` | exits |

`tools/mc3ctl.py [--port N] cmd...` sends commands and prints the replies (interactive with none; standard library
only). Example session (checked 2026-12-14 with the window unfocused):

```
mc3 atlanta_midnight_clear --main-menu --control 7373 --mute     # or `mc3 --no-intro --control 7373 --mute`: the main menu at once
python tools/mc3ctl.py --port 7373 "wait 10" "pad start" "wait 1" "pad up" "wait 0.5" "pad cross" "wait 1" state
   -> {"app":"front_end",...,"menu":{"selected":0,"items":["CM_Career","CM_Tokyo","CM_Arcade",...]},...}
python tools/mc3ctl.py --port 7373 "pad down" "wait 0.4" "pad down" "wait 0.4" "pad cross" "wait 1.5" "shot C:/tmp/arcade.png"
   -> ok 1280x720 C:/tmp/arcade.png   (MenuArcade)
python tools/mc3ctl.py --port 7373 "pad cross" "wait 1" "pad cross" "wait 1" "pad cross" "wait 20" "throttle 1" "wait 4" state "shot C:/tmp/race.png"
```

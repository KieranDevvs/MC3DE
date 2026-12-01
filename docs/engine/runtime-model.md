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

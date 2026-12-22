# MC3DE engine (Rust)

The game runtime. .NET (`src/`) stays the tooling: it reads the disc and exports engine assets; the engine
only loads those.

```
engine/
  crates/mc3-assets   glTF (.glb) scene loading: meshes, materials (+ city layer info), textures, named instances;
                      `tune` parser for the game's "type: a" text files
  crates/mc3-render   wgpu renderer: Vulkan / DX12 / Metal / OpenGL; city material model in scene.wgsl
  crates/mc3-audio    PS-ADPCM / RSTM / .mc3bank decoding and a cpal mixer (volume, pitch, pan, loop points)
  crates/mc3          the executable: window, input (keyboard, gilrs gamepads), cameras, vehicle physics (Rapier),
                      frame loop; --shot for offscreen PNGs, --simulate for headless physics runs
```

## Run

```powershell
# 1. Export engine assets from your extracted disc (game/ASSETS.DAT + TEXTURE.DAT)
dotnet run --project src/MC3DE.Tool -- gltf game/ASSETS.DAT resources/city/atlanta_midnight_clear.pck:city out/engine/atlanta_midnight_clear.glb
dotnet run --project src/MC3DE.Tool -- gltf game/ASSETS.DAT vp_350z_04.dat:car out/engine/vp_350z_04.glb

dotnet run --project src/MC3DE.Tool -- collision game/ASSETS.DAT atlanta out/engine/atlanta_collision.glb
# prop bodies (mass, inertia, bounds) for one variant; `world` writes them for every variant
dotnet run --project src/MC3DE.Tool -- propphysics game/ASSETS.DAT atlanta_midnight_clear out/engine/atlanta_midnight_clear_props_physics.json
# audio: named music/speech streams, sound banks, engine tables (~1 GB) into out/engine/audio
dotnet run --project src/MC3DE.Tool -- audio game/ASSETS.DAT out/engine/audio
# or everything: all 4 cities x 3 times x 3 weathers (+ collision and prop physics), ~1.2 GB
dotnet run --project src/MC3DE.Tool -- world game/ASSETS.DAT out/engine

# 2. Run (from engine/): fly around, or drive
cargo run -p mc3 --release -- ../out/engine/atlanta_midnight_clear.glb
cargo run -p mc3 --release -- ../out/engine/atlanta_midnight_clear.glb --collision ../out/engine/atlanta_collision.glb `
    --car ../out/engine/vp_350z_04.glb --chase ../out/assets/tune/camera/vp_350z_04_chase1.camtrackcs --spawn -150,-50,2.54
# headless physics check: 4 s at full throttle, then a chase-camera screenshot
cargo run -p mc3 -- <same args> --simulate 240 --throttle 1 --shot drive.png
cargo run -p mc3 -- ../out/engine/atlanta_midnight_clear.glb --backend dx12 --cam -150,15,-50,0.6,0.05 --shot shot.png
```

For background automation run `mc3.exe --hidden --control 17567 --no-intro`.
This keeps the live loop and control screenshots available without creating a window. It disables game audio and physical gamepads for this run.
Send `quit` on the control connection to exit. The renderer still needs a GPU
with a supported graphics backend. For a single offscreen capture use `--shot` instead.

Fly controls: WASD move, Q/E down/up, hold right mouse to look, Shift fast, P prints the camera as `--cam`, Esc quits.
City variants: 1-4 switch city (Atlanta, Detroit, San Diego, Tokyo), T cycles time of day, Y cycles weather (needs
the variants exported with `mc3de world`; fog and sky colour come from `out/assets/tune`).
Audio: car engine (the car's `.td` layers, pitched by a simulated gearbox), tyre skids, impacts, gear shifts and random
music tracks; M next track, N music on/off, `--mute` to disable, `--sound-check out.wav` renders a scripted run offline. `--race <name> --race-check 600` runs a race without a
window three times (the opponents' own drive for up to 600 s, the player put on each checkpoint, then the player driven
along the first finisher's line) and prints who finished.
Drive controls (the game's PC keyboard map plus WASD): W/S or Up/Down throttle and brake/reverse, A/D or Left/Right steer,
Space handbrake, Left Shift stunt, E/Q shift (manual gearbox setting), R reset, C toggles chase/fly camera. Gamepads go
through the PS2 control scheme A/B/C (`pad_scheme`); Triangle/Y resets. See `docs/player-guide.md` for every key and setting.

Cars with a physics tune drive on the game's own simulation (`mc3::carsim`, checklist GU-06); Rapier moves and
collides the body (city triangle-mesh collision). Cars face **-Z**.
Physics runs at a fixed 60 Hz; the chase camera reads the game's `camTrackCS` tune (look-at height, approach
rate, speed-dependent FOV and distance).
`--backend vulkan|dx12|gl|metal` forces a graphics API (default: best available). wgpu has no DX11 backend;
DX11-class GPUs run through Vulkan or GL.

## Asset contract (tooling -> engine)

`mc3de gltf` writes binary glTF 2.0 (`GltfExporter.cs`):

- One glTF mesh per unique game mesh, one node per placed instance (mirroring transforms allowed; drawn
  without back-face culling, like the PS2).
- Attributes: `POSITION`, `NORMAL`, `COLOR_0` (float4, PS2 scale: 1.0 = neutral), `TEXCOORD_0`, `TEXCOORD_1`.
- Unlit materials (`KHR_materials_unlit`), PNG textures, repeat sampling, no sRGB conversion.
- Two-layer city materials: `extras.mc3 = { kind, layerTexture, tint, layerScale }`, rendered in
  `scene.wgsl` exactly as the `shaderlib/city/*.shadert` passes describe:
  - `window`: `base + layer(TEXCOORD_1) * tint * base.a`
  - `detail`: `base * (1 - layer(TEXCOORD_0 * layerScale).a)`

## Status

- All four cities in all nine time/weather variants, switchable at runtime; every city mesh layer drawn with the
  GS state of its render pass (opaque, additive lights, decals, alpha-tested foliage); sky hat and distance fog.
  Identical output on Vulkan and DX12, GL works.
- Drivable 350Z on the city collision with the chase camera (keyboard and gamepad).
- Missing: some ground patches, fog, sky, lighting/time of day, real handling model, traffic, HUD, audio.

### Shared rim meshes

Setup exports one GLB per rim into the engine data folder's rims directory.
To refresh them alone from the repository root, run
`dotnet run --project src/MC3DE.Tool -c Release -- rims game/ASSETS.DAT out/engine/rims`.
The stock meshes remain available without this folder.

### Rear exhaust tips

Setup exports the 64 rear exhaust tips as one GLB. To refresh it alone, run
`dotnet run --project src/MC3DE.Tool -c Release -- exhausts game/ASSETS.DAT out/engine/exhausts`.
Without it cars have no rear tips.

### Shared car tyre meshes

Setup exports 98 tyre slots under tires. Existing installations can refresh
the library from the repository root with
`dotnet run --project src/MC3DE.Tool -c Release -- tires game/ASSETS.DAT out/engine/tires`.
The Visual Shop requires the selected design files for both axle profiles.

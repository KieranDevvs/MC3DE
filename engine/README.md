# MC3DE engine (Rust)

The game runtime. .NET (`src/`) stays the tooling: it reads the disc and exports engine assets; the engine
only loads those.

```
engine/
  crates/mc3-assets   glTF (.glb) scene loading: meshes, materials (+ city layer info), textures, named instances;
                      `tune` parser for the game's "type: a" text files
  crates/mc3-render   wgpu renderer: Vulkan / DX12 / Metal / OpenGL; city material model in scene.wgsl
  crates/mc3          the executable: window, input (keyboard, gilrs gamepads), cameras, vehicle physics (Rapier),
                      frame loop; --shot for offscreen PNGs, --simulate for headless physics runs
```

## Run

```powershell
# 1. Export engine assets from your extracted disc (game/ASSETS.DAT + TEXTURE.DAT)
dotnet run --project src/MC3DE.Tool -- gltf game/ASSETS.DAT resources/city/atlanta_midnight_clear.pck:city out/engine/atlanta_midnight_clear.glb
dotnet run --project src/MC3DE.Tool -- gltf game/ASSETS.DAT vp_350z_04.dat:car out/engine/vp_350z_04.glb

dotnet run --project src/MC3DE.Tool -- collision game/ASSETS.DAT atlanta out/engine/atlanta_collision.glb

# 2. Run (from engine/): fly around, or drive
cargo run -p mc3 --release -- ../out/engine/atlanta_midnight_clear.glb
cargo run -p mc3 --release -- ../out/engine/atlanta_midnight_clear.glb --collision ../out/engine/atlanta_collision.glb `
    --car ../out/engine/vp_350z_04.glb --chase ../out/assets/tune/camera/vp_350z_04_chase1.camtrackcs --spawn -150,-50,2.54
# headless physics check: 4 s at full throttle, then a chase-camera screenshot
cargo run -p mc3 -- <same args> --simulate 240 --throttle 1 --shot drive.png
cargo run -p mc3 -- ../out/engine/atlanta_midnight_clear.glb --backend dx12 --cam -150,15,-50,0.6,0.05 --shot shot.png
```

Fly controls: WASD move, Q/E down/up, hold right mouse to look, Shift fast, P prints the camera as `--cam`, Esc quits.
Drive controls: W/S or Up/Down throttle and brake/reverse, A/D or Left/Right steer, Space handbrake, R reset, C toggles
chase/fly camera. Gamepad: right/left trigger, left stick, A handbrake, Y reset.

Driving uses Rapier (rigid bodies, city triangle-mesh collision) with its ray-cast vehicle as the initial handling
model; the game's own drivetrain and tyre model (checklist X-08, V-02) replaces it later. Cars face **-Z**.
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

- Atlanta (midnight, clear): 4,252 instances, 434,670 triangles; identical output on Vulkan and DX12, GL works.
  Window interiors and road detail render as on PS2.
- Drivable 350Z on the city collision with the chase camera (keyboard and gamepad).
- Missing: some ground patches, fog, sky, lighting/time of day, real handling model, traffic, HUD, audio.

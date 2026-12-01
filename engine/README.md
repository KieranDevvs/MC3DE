# MC3DE engine (Rust)

The game runtime. .NET (`src/`) stays the tooling: it reads the disc and exports engine assets; the engine
only loads those.

```
engine/
  crates/mc3-assets   glTF (.glb) scene loading: meshes, materials (+ city layer info), textures, instances
  crates/mc3-render   wgpu renderer: Vulkan / DX12 / Metal / OpenGL; city material model in scene.wgsl
  crates/mc3          the executable: window, input, fly camera, frame loop; --shot for offscreen PNGs
```

## Run

```powershell
# 1. Export engine assets from your extracted disc (game/ASSETS.DAT + TEXTURE.DAT)
dotnet run --project src/MC3DE.Tool -- gltf game/ASSETS.DAT resources/city/atlanta_midnight_clear.pck:city out/engine/atlanta_midnight_clear.glb
dotnet run --project src/MC3DE.Tool -- gltf game/ASSETS.DAT vp_350z_04.dat:car out/engine/vp_350z_04.glb

# 2. Run (from engine/)
cargo run -p mc3 --release -- ../out/engine/atlanta_midnight_clear.glb
cargo run -p mc3 -- ../out/engine/atlanta_midnight_clear.glb --backend dx12 --cam -150,15,-50,0.6,0.05 --shot shot.png
```

Controls: WASD move, Q/E down/up, hold right mouse to look, Shift fast, P prints the camera as `--cam`, Esc quits.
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

- Atlanta (midnight, clear): 651 instances, 91,818 triangles, 3,247 draw calls; identical output on Vulkan and
  DX12, GL works. Window interiors and road detail render as on PS2.
- Missing: city ground/road and some building pieces (meshes not referenced by the instance table yet),
  fog, sky, lighting/time of day, cars in the world, physics, input mapping, audio.

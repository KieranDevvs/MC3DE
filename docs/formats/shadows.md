# Vehicle shadows (R-17)

Shared files loaded by FUN_00566A70 together with the texture `vehicle/shared_texture/vp_shadow.tex` (below, the
hulls are not drawn by any code found); the car's ground shadow is the car-mesh quad posed by the `drop_shadow` node
(section "Car drop shadow"):

| File | Content |
|---|---|
| `model/bound.mod` + `model/bound.em` | a generic car hull, 26 vertices / 48 triangles (about 1.7 m × 1.2 m × 3.9 m) |
| `model/carshadow_x.em` | the same hull shape, smaller (about 1.3 m × 1.0 m × 3.0 m) |
| `model/bikeshadow.em`, `model/bikeshadow_x.em` | bike hulls |
| `model/ridershadow_x.em` | the rider |

## `.em` edge meshes

Plain text, parsed at 0x31B4E8 (keywords `version:`, `verts:`, `tris:`, `edges:`, `optimized:`, `v`, `tri`, `e`,
strings at 0x64C63B..0x64C652):

```
version: 100
verts: 26
tris: 48
edges: 57
optimized: 1

v x y z flag          (verts lines; model space, y up, cars face −z; flag 0 in the shipped files)
tri a b c             (tris lines; vertex indices)
e v0 v1 t0 t1         (edges lines; the edge's two vertices and the two triangles sharing it)
```

Loading: FUN_00566A70 keeps `model/bound` and `model/bikeshadow` as edge meshes in DAT_00715D10 / DAT_00715D14
(FUN_0031B060) and the texture `vp_shadow` in DAT_00715D18; FUN_00566B30 releases them. Other models carry their
own hull: the `.mod` reader FUN_002A5420 loads an optional edge mesh (FUN_0031B0D0) into model +0x6C (e.g. the
`*_em.mod` / `*.em` pairs in `model/`: checkpoint flags, arrows, bombs). The code that draws these hulls is not
found yet: no other function reads DAT_00715D10..18 directly, and the only direct calls into the edge-mesh code
(0x31B000..0x31D200) come from the loaders and the parser FUN_0031B4C8 itself, so drawing goes through the
edge-mesh object's virtual functions, reached from the car / model objects.

A closed hull with an edge → triangle adjacency table is the input of a **stencil shadow volume**: the silhouette
edges (one adjacent triangle facing the light, the other away) are extruded away from the light. So the PS2 car
shadow is most likely a shadow volume of this hull, not a projected quad; `shaderlib/drop_shadow.shadert`
(texture modulate, colorwrite rgb) and `vp_shadow.tex` may be the darkening pass. Not yet traced: the light
direction, the extrusion length, how the hull is scaled to each car (both hulls are generic), and the stencil / GS
state of the passes.

Lead: the car draw FUN_002FD818 ends (0x2FF3AC / 0x2FF430, also in POV where the model passes are skipped) with
FUN_001D7888(car +0x308, matrix, priority), which inserts the object into a list sorted by priority at
DAT_006146BC. What that list draws is not traced yet.

## Car drop shadow (traced 2026-12-02)

- **Node.** Every car's skeleton has a `drop_shadow` node (350Z index 16). The model setup FUN_0021F98C stores its index
  at model +0x360 and sets / clears its bits in the masks +0x2B0 / +0x2B8 / +0x2C8. Each frame the car pose
  FUN_0022AEC8 casts a ray down through the collision world (DAT_00619EEC vt+0x18 → +0x60; hit point and normal kept
  at car +0x18C.., hit flag +0x17B) and builds the node's world matrix: up = the ground normal, the other axes from
  the car's heading (+0x58..+0x60), position = (car x, ground y + 0.05, car z). The node's local matrix is that ×
  the inverse car matrix (FUN_00240B20 / FUN_0023E2B8), written into the pose (+0xB0, +0x2A8) and pushed with vt+0x20.
- **Mesh.** The only flat mesh in a car pack is `neonglow.mesh`, 7 vertices at y 0 with UVs that run v ≈ 0.99 at the
  ends to 0.01 across the middle (350Z: x ±1.437, z −2.688..2.571; Aprilia: ±0.407, −1.328..1.346), i.e. a ground
  quad larger than the car. Its one material uses shader 2 of the 350Z's table, `drop_shadow` (the mesh shader table
  holds u16 indices from +0, mesh-pck.md; the earlier junk index came from reading at +4), so the quad is the drop
  shadow geometry; its binding to the `drop_shadow` node is not read (F-15).
- **Material.** Every car's shader table has a `drop_shadow` entry (350Z index 2) binding `vp_shadow` (64², white
  with an alpha falloff; `vp_shadow_ambient` is the black variant the traffic packs carry). `drop_shadow.shadert`
  (PS2): no lighting, texture modulate, colorwrite rgb. Its shader class (vtable 0x62F730, constructor FUN_003B8DC8)
  registers `shadowR` 1, `shadowG` 0, `shadowB` 0, `shadowA` 1 and `isAdditive` 0 (parameter indices in +0x30..+0x34);
  its draw FUN_003B8F90 sets the GS constant colour from the runtime parameter array (alpha (a·255 + 1) / 2) and the
  blend to additive (0x48 with 0x10000) when `isAdditive` is non-zero, else blend state 0. The runtime values come
  from the caller's parameter array (as for the caliper class, GU-31), whose writer is not found: no code references
  the car pack's `shadowR..isAdditive` names directly. The car pack's own parameter records ({ptr, name, f32}, 350Z at
  0x5A04..0x5AD8) hold the same values as the class defaults (1, 0, 0, 1, additive 0), and an opaque red shadow is
  implausible, so the game must override them at runtime.
- **Pass.** The car draw FUN_002FD818, pass 0x400 (also the neon's draw pass), first checks visibility (FUN_002FD4A8)
  and car +0x281 == 0, then calls FUN_003035D0(M, pose, car +0x2C): it sets render states cull (0x60) 2, z test
  (0x78) 2, z write (0x7C) 0, blend enable (0x8C) 1 and 0x64 = 1 (or DAT_00615D04 when below 1), and draws the model's
  lodgroup (M +0xD8, vt+0x20) with the node mask M +0x381C, so only the masked nodes' meshes (the `drop_shadow`
  node's quad) draw; it then restores z write 1. Each shader's draw then applies its own states (the `drop_shadow`
  class above).
- **Neon is separate.** The neon underglow is FUN_002FFD08: its update (mode 1) builds four side matrices from the car's
  bounds and the neon colour (car +0x304 → +0x1390..+0x1398, pulsed by +0x138C · clock), and its draw (mode 0x10)
  emits four `fx_car_neon_glow` trapezoids ((±0.375, 0, −0.5) to (±0.5, 0, 0.25)) and one centre quad (±1, 0, ±1)
  textured with `vp_shadow` (DAT_00616338, loaded by FUN_002FFBF0) in the neon colour at half alpha.
  Details (2026-12-02): mode 1 builds the side matrices (+0x10.., +0x40.., +0x70.., +0xA0..; copies at +0xD0..) from
  the bound's min / max (car-sim +0x08..+0x1C), the instance matrix and the front / rear wheel positions (+0xD8 /
  +0xDC → +0x34): each turned ±π/2 about the local y axis (FUN_0023F2D0: z' = z·cos + x·sin, x' = x·cos − z·sin) and scaled by the wheelbase or the half width (×0.95), and
  per side a fade 1 − clamp((side height − centre height)/2, 0, 1) (+0x190..+0x19C); the colour +0x1D0..+0x1DC =
  the neon colour (car +0x304 → +0x1390..+0x1398) × the pulse 0.5 + 0.5·sin(2π · flash rate (+0x138C) · game
  time) when the flash rate is non-zero, alpha = clamp((1 − param_1) · 1.2 · clamp(1.2 · (up · the matrix's y), 0,
  1), 0, 1). Mode 0x10 draws, for each side, a 4-vertex strip with `fx_car_neon_glow` (DAT_00616334) at
  (−0.375, 0, −0.5), (0.375, 0, −0.5), (−0.5, 0, 0.25), (0.5, 0, 0.25) with UVs (0,0) (0,1) (1,0) (1,1), colour
  (neon × fade, alpha) as GS halves; then a 6-vertex strip with `vp_shadow` over the centre matrix (+0x1A0) at alpha
  0.5. The neon choice is the carcfg's `NeonIdx` (`miscpartcolors.txt` Neon list: 0 none — 1,055 of the shipped
  presets — 1 white, 2 red, 3 blue, 4 green, 255 custom from `NeonCustomX/Y/A`) and `NeonFlashRate`; the colour
  values for the named entries are not traced yet (`NeonIdx` is carcfg +0xA4, registered as a byte at 0x4B0A5C;
  0x4AF598 maps it, unless −1 = custom, to a name through the part-name list at +0x138). The colour is written at
  0x2C71E4 from the car's runtime customisation (s0, byte +8 = the neon index, +3 = the flash rate): index 0 →
  neon off (+0x1388 = 0); −1 (custom) → on, flash rate (+0x138C) = byte +3, colour = the colour wheel FUN_00326D88(
  byte +49, byte +50, 1) (`vinyl::color_wheel`) with alpha (+0x139C) 1; any other index → on, flash rate, colour =
  the vec4 at index·16 of FUN_002CC430() → `decal.pck` root +0x90, the `neoncolors` list (11 entries,
  `VinylPacks::color_list(0x90)`). Ported as `mc3::neon` (placement interim, GU-50). The routine's matrix and
  alpha input are the car draw object's +0xE0 and +0x110 (0x2FDC0C..). Those are the draw object's ground frame (FUN_002F7F80): a world probe
  from the car's position + 0.5 to − 3.0; on a hit up = the hit normal, x = up × the car's z row, z = x × up, at the
  hit point + 0.05, and +0x110 = the hit fraction (on a miss y = −10000 and 1.0). The draw blend is FUN_0052ECB8(2):
  additive. Ported (`neon::ground_frame`).

- **States (2026-12-02).** FUN_003B8F90 writes the GS state shadow directly (city.md "Compiled render states":
  DAT_70000060[id]): state 3 (blend) = 0x10048 (raw ALPHA 0x48, additive) when `isAdditive` is non-zero, else 0 =
  blend set 0, the normal blend (Cs − Cd)·As + Cd; state 8 (base colour) from shadowR..A; state 7 (z write) 0. It then
  replays the template's stream (FUN_002B2118 → FUN_002B1F40); `drop_shadow.shadert` sets no basecolor or blend, so
  those stay. The parameter array is `*(car + 0x2C)` (FUN_003035D0's third argument). With the defaults (1, 0, 0, 1)
  the traffic cars' `vp_shadow_ambient` (RGB 0, alpha falloff) gives a black shadow fading out, while the player
  cars' `vp_shadow` (RGB 255) would give a red one.

Open (R-17): the mesh → node binding (F-15), and the player cars' shadow colour. **The parameter array (corrected
2026-12-07):** the pass draw passes a2 = s6 + 0x2C (0x2FDB3C) to FUN_003035D0, which hands `*a2` to the lodgroup
draw (M +0xD8 vt+0x20); so draw object +0x2C is a pointer, the first of five arrays at +0x2C..+0x3C that
FUN_00302B3C allocates (+0x2C = FUN_002B3568(the body model's registry, M +0xD8 → +4 → +0x20 → +8): a fresh copy of
the registry's values, FUN_002B3528 / FUN_002B34F0; +0x30 32 floats, +0x34 1, +0x38 / +0x3C 8, zeroed) and
FUN_00302C38 frees. Its siblings resolve the names the car code writes by index: FUN_003027E4 (wheel model, +0xCC:
`rim_chrome_color_r..a`, `rim_insert_color_r..a` → +0x9C..+0xAA, `rimSpeed` → +0x7A), FUN_00302960 (caliper, +0xD0:
`caliperR..A`, `rimSpeed`, `brakeTemp` → +0x5E..+0x64, +0x78, +0x76), FUN_00302A64 (+0xD4: `chrome_color_r..a` →
+0x94..+0x9A); FUN_002F7858 writes `rimSpeed` through +0x78 / +0x7A. None looks up `shadowR..isAdditive`, so the
shadow reads the pack registry's own values, which are (1, 0, 0, 1) with `isAdditive` 0 in all 94 car packs. With
`vp_shadow` white (RGB 255, alpha 0..255, opaque centre; `vp_shadow_ambient` black) and the quad's vertex colours
white (0x80), that path gives an opaque red shadow under the normal blend, which the game does not show: the colour
must change on the way (the drop_shadow template names no `ps2microcode`, so the base car renderer draws it, R-13,
whose colour source is untraced), or the quad is not what that pass draws (F-15). Settling it needs a live read of
the shadow draw's GS state (PCSX2); until then the engine keeps the quad hidden. (A live read could not be made on 2026-12-07: reaching a race needs the
emulator's menus driven by hand, and desktop control of the portable PCSX2 was not available.) (2026-12-06) The names `shadowR..isAdditive` occur twice in the executable (0x64B141.. and 0x65E1BB..,
beside `BodyColorA` and the caliper names); only the class constructor FUN_003B8DC8 references them (0x3B8E78 /
0x3B8EE8, the second copy), so no code sets these parameters by name: the writer goes by index.

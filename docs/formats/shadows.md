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
DAT_006146BC. The object is FUN_001D6810's (0x150 bytes, built at 0x2F6DEC and set up by FUN_001D7298). The car's
pass 0x80 queues it when car +0x1C0 is set and the game is not in the garage. Renderer slot 13 (mask 0x80, built
by FUN_001C7CE8) draws the list in the same pass through FUN_001D6478 → FUN_001D7690 → FUN_001D8698, one local
player only (traced 2026-12-21, models.md "Frame draw sites"). FUN_001D8698 draws several layers scaled per layer
(the count DAT_006146F4 × 1 / 0.5 / 0.25 by priority 0 / 1 / 2; 3 skips) with z write off and blend preset 7
(FUN_0052ECB8(7, 0x80)). What it looks like is not traced, and the port does not draw it.

## Car drop shadow (traced 2026-12-02)

- **Node.** Every car pack has a `drop_shadow` tag record { name, 16, 0 } (350Z at 0x3ED8; tags hold bone + 1), so it
  names bone 15, `neon` (parent `vroot`, rest at the car origin), the bone the LOD-0 descriptor hangs `neonglow.mesh`
  on. (Corrected 2026-12-13: FUN_0021F98C and FUN_0022AEC8, which an earlier note took for the car's pose, are the
  traffic model set-up and draw, section "Traffic drop shadow"; nothing in the exe looks the car pack's tag up (its
  string 0x64AF84 has no reference) and no code found poses the player car's bone 15 apart from the skeleton.)
- **Mesh.** The only flat mesh in a car pack is `neonglow.mesh`, 7 vertices at y 0 with UVs that run v ≈ 0.99 at the
  ends to 0.01 across the middle (350Z: x ±1.437, z −2.688..2.571; Aprilia: ±0.407, −1.328..1.346), i.e. a ground
  quad larger than the car. Its one material uses shader 2 of the 350Z's table, `drop_shadow` (the mesh shader table
  holds u16 indices from +0, mesh-pck.md; the earlier junk index came from reading at +4), so the quad is the drop
  shadow geometry. **Binding (read 2026-12-13):** the pass draws the body lodgroup with the node mask at car record
  +0x381C (the record at pack offset 0xD0 on the 350Z, its +0xD8 the lodgroup; the pointer is relocated by
  0x307564): a bitset { ptr words, u16 8 words, u16 250 bits } whose only set bit is 15, and the lodgroup draw
  FUN_002A7EF8 draws a sub-mesh only when its bone byte (+6) has its bit set, so pass 0x400 draws `neonglow.mesh`
  alone (LOD 0 only; the other levels have no quad).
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
  hit point + 0.05 (+ 0.0025 for a car, not a bike, in the garage, DAT_00619B00 = 5), and +0x110 = the hit fraction (on a miss y = −10000 and 1.0). The draw blend is FUN_0052ECB8(2):
  additive. Ported (`neon::ground_frame`).

- **States (2026-12-02).** FUN_003B8F90 writes the GS state shadow directly (city.md "Compiled render states":
  DAT_70000060[id]): state 3 (blend) = 0x10048 (raw ALPHA 0x48, additive) when `isAdditive` is non-zero, else 0 =
  blend set 0, the normal blend (Cs − Cd)·As + Cd; state 8 (base colour) from shadowR..A; state 7 (z write) 0. It then
  replays the template's stream (FUN_002B2118 → FUN_002B1F40); `drop_shadow.shadert` sets no basecolor or blend, so
  those stay. The parameter array is `*(car + 0x2C)` (FUN_003035D0's third argument). With the defaults (1, 0, 0, 1)
  the traffic cars' `vp_shadow_ambient` (RGB 0, alpha falloff) gives a black shadow fading out, while the player
  cars' `vp_shadow` (RGB 255) would give a red one.

- **Colour, re-derived (2026-12-13).** FUN_002A98C8 calls the shader's vt+0x28, the class's FUN_003B9160: it calls
  vt+0x3C = FUN_003B8F90(shader, the parameter array, 0x70E528, 0) (states 3 / 7 / 8 as above, then FUN_002B2118
  replays the first pass), draws the template (FUN_002B2158: each pass's stream FUN_002B1F40, then the material) and
  restores z write 1, blend set 0 and basecolor 0x80FFFFFF. The class's indices +0x30..+0x34 are 0..4, and the
  registry's first five nodes are `shadowR`, `shadowG`, `shadowB`, `shadowA`, `isAdditive` = (1, 0, 0, 1, 0) (350Z
  0x5A04..0x5AD0; no code stores into the array's first entries). So state 8 = 0x800000FF. FUN_003035D0 first
  resets the states (FUN_002A4EF0, instance colour 0x80FFFFFF) and sets lighting 1, which the template's `lighting
  none` (stream `01 00 09 07`) replaces; `texcombine modulate` makes state 0x2D = 1. Mem 42 (FUN_002AD1D8) = the
  basecolor as is (neutral instance colour) with RGB × 128 / 255: (128, 0, 0, 128). Program 1 (state word: texgen 0,
  lighting 0, the cull byte 0xC0 for cull 2, `texsrc 0`) takes the unlit branch 0x1B6: colour = ftoi0(the +128
  bytes · 0.0039215 × mem 42); the quad's +128 stream (`UNPACK` V4-8 unsigned at 0x118) is (255, 255, 255, 255), so
  RGBAQ = (127, 0, 0, 127). The texture is `vp_shadow` (the car renderer's set-up FUN_002F6B68 → FUN_00566A70 registers
  `vehicle/shared_texture/vp_shadow` with the texture library before any car loads; the binding fixup FUN_002B6DC0
  finds it by name, FUN_002B66F0): white, alpha 0..0x80. Under TEX0 MODULATE, `colorwrite rgb` (FBMSK 0xFF000000),
  the normal blend and z test without z write, that is an opaque red quad fading at its edges. Nothing traced turns
  it dark, so a step is still missed; a live GS read of this draw in a race would settle it, and a race cannot be
  reached in PCSX2 without pad input. The engine keeps the quad hidden (GU-131).

Open (R-17, GU-131): the player cars' and bikes' shadow colour (above). The bikes carry the same quad (`neonglow.mesh`,
Aprilia ±0.41 × −1.33..1.35) and `drop_shadow` shaders. **The parameter array (corrected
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

## Traffic drop shadow (traced and ported 2026-12-13)

A traffic model's `.type` binds its shadow mesh to the `drop_shadow` tag's bone (`va_bus_t`: `shadow_L.mesh 2`,
`drop_shadow 2`, bone `shadow` at the origin): a flat quad (y 0..0.007) with `ambient_shadow` (`lighting none`,
`texcombine modulate`, `blendset normal`, `colorwrite rgb`, `depthwrite 0`) and `vp_shadow_ambient` (RGB 0, alpha
falloff), a dark blob. The set-up FUN_0021F98C keeps the bone at model +0x360 and the node in the mask +0x2B0.

The traffic draw FUN_0022AEC8 (thunk 0x5BB188), **pass 0x10**: for a car pass 1 drew in this view (byte +0x15C + view
clear) with a pose (+0xB0) and view depth +0x160 at most DAT_006157D8 = 60 m, and while DAT_00615821 (1, never
written) is set:
- **Probe.** With p = the curve point +0xD4: |+0x184 − p.y| > 0.01 sets the recast flag +0x17C. When |p − +0x180|² >
  5.1, the flag is set or the car is physical (+0x148), it casts the collision world (DAT_00619EEC vt+0x18 → +0x60)
  from (+0x64, +0x68 + 0.25, +0x6C) to (+0x64, +0x68 − 3, +0x6C): the hit flag goes to +0x17B; a miss sets +0x17C, a hit
  keeps the normal (+0x18C..+0x194) and height (+0x19C) and clears it; +0x180 = p. Otherwise the kept hit stands. The
  constructor and manager reset FUN_00223810 set +0x17C = 1, +0x17B = 0.
- **Node.** While +0x17B is set: rows x = n × the car matrix's z row (+0x58), n, z = x × n, translation (+0x64, +0x19C +
  0.05, +0x6C) is the node's world matrix (pose +0xB0 + 0x30 · bone); × the inverse car matrix it is its local matrix
  (+0x2A8 → +4 + 0x40 · bone). Then the model draws (vt+0x20) with the parameters +0x2AC, the pose, sweep 0, level 0
  and the node mask +0x2B0: the shadow alone. The begin FUN_00222860 sets for pass 0x10 only basecolor and the instance
  colour 0x80FFFFFF.

Ported: `traffic::ShadowProbe` (the cache), `drop_shadow_matrix`, `CityTraffic::drop_shadows` and `shadow_nodes`;
the engine's traffic draw replaces the shadow node's transform (it is not leaned with the body; hidden without a hit
or past 60 m). The shadows draw in a step
of their own before pass 0x20's bodies (`Renderer::set_pass_0x10`).

**The query** (traced 2026-12-20): level vt+0x60 = FUN_004E76D0(segment, result, left-out object 0, type mask −1,
include mask −1, list mask 1), the nearest hit. FUN_004E03B8 maps the level's four lists to the bits 1, 2, 4, 8; bit 1
is the static list: the city mesh and what vt+0x84 (FUN_004E3918, state 0) adds, the static props. Traffic and
knockable props enter through vt+0x88 (FUN_004E39C8, state 2) and are in other lists, so the probe passes through them.
The rain's probes (FUN_00564F30 at 0x565268, 0x5652A4, 0x565358, 0x56537C), the car's ground frame (0x2F805C) and the
marker discs' probe (0x3C9ED0) pass the same arguments. Port:
`World::segment_probe`.

## PC graphics options (PC-03)

The PC setting `shadows: false` skips traffic ground casts and clears the shadow node transforms so they cannot inherit body transforms. It leaves neon and the unresolved player shadow path unchanged (GU-131).

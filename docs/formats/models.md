# Models — `.type`, `.mesh`, `.skel`

Text formats left over from the PC/Xbox-side asset pipeline (shared by every platform build), found in
ASSETS.DAT under `fx/` (effects, pickups, novelty heads) and `vehicle/va_*` (ambient traffic). All
65 `.type` models and 341 `.mesh` files load. Implemented in `src/MC3DE.Formats/Models/`.

Player cars are **not** in this form; they are the binary `vp_*.dat` packages (see `vehicle-package.md`).

## Syntax

All three use the same token syntax (`AgeText.cs`): whitespace-separated tokens, `{ }` groups,
`"quoted strings"`. Line breaks are not significant.

## `.type` — model definition

```
Version: 103
shadinggroup { shadinggroup { Count 1  Shaders n { <shader>.shadert <k> <arg1> ... <argk>  ... } } }
lodgroup { mesh {
    high <n> <mesh> <bone> ... <switchDistance>
    med  ...   low ...   vlow none <distance>
    center x y z   radius r } }
bound { bound bound.bnd }
skel { skel <name>.skel }          (vehicles)
bonetag { <tag> <boneIndex> ... }  (attachment points: wheels, light glows, shadow)
```

- A mesh material named `#k` uses shader slot `k`.
- Shader arguments are mostly texture names, but can also be `none`, engine placeholders such as
  `__envmap__`, or numeric parameters. Some texture names omit `.tex`.
- Texture lookup: the model's `texture/` folder, then the global `texture/` folder, then any folder
  (e.g. `vehicle/shared_texture/texture`).
- Mesh names in `.type` can differ in case from the archive (`whl0_H.mesh` vs `whl0_h.mesh`).

## `.mesh` — geometry

```
{ Skinned 0  PosSkin 0
  Pos  n { x y z ... }          positions
  Nrm  n { x y z ... }          normals
  Cpv  n { r g b a ... }        vertex colours (0..1; 0.5 = neutral, PS2-style)
  Tex0 n { u v ... }            UVs (no flip needed)
  Tex1 n { ... }                second UV set (unused so far)
  Adj  n { P i N i C0 i T0 i ... }   one entry per vertex: indices into the pools above
  Mtl  n { { Name "#k" Priority p  Prim m { { Type TRISTRIP|TRISTRIP2 Priority p Idx c { ... } } } } }
  Offset 0 }
```

- Primitives are triangle strips over `Adj` vertices. Repeated indices join strips (degenerates).
- `TRISTRIP2` (about a third of primitives) is a strip that starts with the opposite winding (traced
  2026-12-07, GU-69). The type names are the table 0x622FE8 (POINTS, LINES, TRIANGLES, TRISTRIP = 3, TRISTRIP2 = 4,
  QUADS, POLYGON; FUN_0055B9D0). FUN_00558280 converts one into the other without changing the triangles: TRISTRIP
  `[a, b, c, …]` becomes TRISTRIP2 `[a, a, b, c, …]`, and a TRISTRIP2 whose first two indices repeat loses one.
  The strip packer FUN_00558DC0 (strips only; it splits long strips with FUN_00558658, which flips the type when a
  piece takes an odd count) fills each VU batch with a running vertex count and wants type 3 at an even count and
  type 4 at an odd one, converting a strip of the other type with FUN_00558280 when none fits. The VU's back-face
  parity runs from the batch start (vu1.md "Back-face cull"), so a TRISTRIP's first triangle is on the even parity
  and a TRISTRIP2's on the odd one, as `Mesh.cs` expands them.
- No skinned meshes exist on the disc (`Skinned` is always 0); vehicles move parts by bones.

## `.skel` — skeleton

```
Version: 104
NumBones n
bone0 <name> { offset x y z  euler x y z  transX transY transZ rotX rotY rotZ scaleX scaleY scaleZ
    bone1 <child> { ... } }
```

Model space = the chain of parent offsets (rotations are all zero in sampled files; assumed radians,
X then Y then Z). Wheels sit on bones 4-7 at their axle positions.

## Material render states (traced 2026-12-13, R-08)

The GS state lives in the scratchpad block DAT_70000060[id] (+0x10C a dirty mask; FUN_002AD1D8 sends it). A
`.shadert` pass compiles to a state stream of (id, value) pairs (the template parser FUN_002B0AC0 → FUN_002B04B0),
replayed by FUN_002B1F40. The ids that decide how a texel is written:

| Id | Keyword | Values |
|---|---|---|
| 0 | `cull` | none 0, front 1, back 2 |
| 3 | `blendset` / `ps2blend` | presets normal 0, add 1, sub 2, lightmap 3, matte 4, overwrite 5, destalphainvdestalpha 6 (FUN_002AD1D8: 0x44, FIX 0x80 · 0x68, FIX 0x80 · 0x62, 0x81, 0x58, FIX 0x80 · 0xA8, 0x54); `ps2blend A B C D FIX` = A \| B << 2 \| C << 4 \| D << 6 \| FIX << 8 \| 0x10000 (raw GS ALPHA) |
| 4 | `alphafunc` | GS ATST: never 0, always 1, less 2, lessequal 3, equal 4, greaterequal 5, greater 6, notequal 7 |
| 5 | `alpharef` | raw; GS AREF = (v + (v >> 7)) >> 1 (so `alpharef 5` is 2 of 128) |
| 7 | `depthwrite` | 1 / on → 1, 0 / off → 0, any other word 1 (FUN_002B00B0) |
| 9 | `colorwrite` | an optional r, g, b, a in that order: bits 1, 2, 4, 8 |
| 11 | `alphablend` | PRMODE ABE (boolean as `depthwrite`) |
| 12 | `failalpha` | GS AFAIL: keep 0, rgbaonly 1, depthonly 2, rgbonly 3 |

Keywords and their words compare case-insensitively (FUN_00432850: `failalpha rgbOnly` is 3) and a word that matches
nothing takes the list's first value (FUN_002AFFE0). The other ids: 1 lighting, 2 fogblend, 6 depthfunc, 8 basecolor,
10 destalphatest, 13 smoothshade.

**Who sets what.** The defaults table 0x615D10 (FUN_002A4EF0): cull 0, lighting 0, fogblend 0, blend set 0, ATST 7
(NOTEQUAL) / AREF 0, depthfunc 2, depthwrite 1, basecolor 0x80FFFFFF, colorwrite 0xF, destalphatest 0, alphablend 1,
failalpha 0, smoothshade 1. The scene loop FUN_0024A810 copies it in before the begin of the renderers in slots 0,
2..6 and 8 (per pass); the car draw FUN_002FD4A8 copies it per car. A material's draw (the base shader's vt+0x28
FUN_002B3B30 for templated shaders, the shader classes' FUN_002B2158 / FUN_002B2418 for named ones such as
`ambient_body` FUN_003B8D00) saves the states of its template's mask (template +8, or the record's +0x2C), replays each
pass's stream and draws, then restores exactly those states: a material draws with the renderer's state plus its own
and leaves nothing behind (carpaint's FUN_003B6DC8 is the exception: it only marks states 3, 4 and 9 for resend).

- **Traffic** (`<city>_traffic.pck` root +0x120 → the renderer: mask 0x34, slot 5, vtable 0x624DA8; begin FUN_00222860,
  draw FUN_0024A668 → FUN_0022AEC8 per car): the cars are posed and drawn in pass 0x20, where the begin sets lighting,
  basecolor 0x00FFFFFF, blend set 0x10001 (raw ALPHA 0x01: (Cd − Cs)·As + Cs), ATST 1 (ALWAYS), AREF 0 and ABE 1 over
  the defaults (pass 4: blend set 0, ATST 6, AREF 0x2D, for the lamp glows). `ambient_body`'s draw FUN_003B8D00 leaves
  basecolor 0x80FFFFFF behind it (it is not in the class's restored mask), so every material drawn after the first car's
  body sees base alpha 0x80.
- **Trains** (slot 6, FUN_0022FF80, mask 0x20): the defaults; the begin FUN_0022FFD8 and the car draw FUN_00213DD0 set
  only the lighting.

Resolved per material (`mc3_assets::gs::RenderState`): `ambient_wheel` (normal, GREATER 0, rgb
only on fail) blend and drop As = 0 texels; `ambient_shadow` (normal, `depthwrite 0`) blends every texel without
depth in the traffic pass (ATST ALWAYS from the begin), drops As = 0 over the defaults; `emissive_*`,
`ambient_emissive_*` and `default` blend every texel with depth; `train_inside` writes Cs where As > 2 / 128 and only
depth elsewhere, back faces culled; `train_people` writes Cs where As > 2 / 128 and nothing elsewhere, no culling;
`train_shadow` blends every texel with depth; `train_ads` and the `ps2blend 0 0 As Cs` / `alphafunc always` templates
write Cs. The exporter writes each single-pass template's first-pass stream as the part's `extras.mc3.states`
([id, value] pairs; `TemplateStates.States`), splitting a mesh's materials by it.

- **Cars** (vp packs; the car renderer, slot 10, mask 0x594, begin FUN_003071F8): FUN_002FD4A8 copies the defaults
  before each car (then the dent FUN_002FD2E8, the light rig, the fog FUN_00257D78 and the model draw FUN_003033E8).
  Each material is a pack shader instance whose first-pass list (instance +8, `CarDefinition.ReadShaderStates`) is
  its template's compiled stream; the exporter writes it per material (`Model.MaterialStates`, the material's
  `extras.mc3.states`, ids 0, 3, 4, 5, 7, 9, 11, 12) when every instance behind the material key has the same list
  and a single-pass template, and the engine resolves it over `RenderState::CARS` (the defaults;
  `Scene::resolve_material_states`). Carpaint (R-11) replays `01 01 03 00 09 07` (lighting dir, blend set 0,
  colorwrite rgb) without restoring them; over the defaults that changes no resolved pass (blend set 0 is the
  defaults', frame alpha is not drawn), so the materials after it resolve the same (`carpaint_leftovers_change_no_pass`).
  The 350Z: `lit_textured` (normal, GEQUAL 32 → AREF 16, failalpha rgbaonly) blends with depth where As ≥ 16 / 128
  and without elsewhere; `aa_trim` / `aa_chrome` (alphablend 0 over NOTEQUAL 0) write Cs and drop As = 0;
  `black_matte`, `chrome`, `carbon_fiber` (`ps2blend 0 0 As Cs`, ALWAYS) write Cs; `car_window`, `car_decal`,
  `emissive_*` blend every texel with depth; `licenseplate` blends and drops As = 0. Multi-pass templates
  (`colored_glass`, `masked_chrome`, `default_shiny`, …) keep the model's default pass.
- **Car model draw** (FUN_003033E8, traced 2026-12-13): after the defaults it sets cull 2 (back), depthwrite 1,
  alphablend 1 and lighting (1, or DAT_00615D04 when below 1), marking each dirty only when it differs from the
  flushed copy, then draws the model through its vt+0x20 in two sweeps, 5 and 6 (each twice when its level argument
  is below 2, the second with the other matrix argument). Which meshes / materials each sweep draws is not traced, so
  the port draws a car's materials in primitive order and without the back-face cull (GU-125). The 350Z's rear
  window (`trunk` mesh: `car_window`, normal blend ALWAYS with depth, base alpha 0.5, over `colored_glass`) draws
  before the cabin meshes in that order, so its depth hides them and the road drawn earlier shows through it (the
  garage-street goldens); if sweep 6 holds the glass, the game draws the cabin first.
- **Pass 0x20**: the traffic (slot 5) and the trains (slot 6) draw in the scene loop's pass 0x20, after the city's
  additive (4) and decal (8) slots and before its blend slot (0x40); the engine draws those models there
  (`Renderer::set_pass_0x20`, lower slot first).
- **Order**: each material draws where its model draws it, among the model's other materials (the renderer's pass
  groups: a model's batches of every pass of the group in primitive order, each with its own pipeline), not in a
  separate pass after them.

## Tools

- `mc3de models game/ASSETS.DAT out/models [--lod high|med|low|vlow]` exports OBJ + MTL + PNG.
- Viewer **Models** tab: orbit view, LOD switch, untextured toggle. `MC3DE.Viewer --model <path.type>`
  opens straight onto a model.

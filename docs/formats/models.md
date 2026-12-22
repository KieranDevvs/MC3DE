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
pass's stream and draws, then restores exactly those states to the values it saved: a material draws with the
state it finds plus its own and leaves that state behind. Carpaint's FUN_003B6DC8 is the exception: it restores
nothing and only marks states 3, 4 and 9 for resend, so its list's alphafunc ALWAYS stays for the car's later
pass-0x100 materials (and a later material with a test of its own restores the ALWAYS, not the defaults). The tyre
class's draw FUN_003BF000 copies the defaults (FUN_002A4EF0), saves the whole block (states 0..0x14) and restores
that copy, so after a tyre the block holds the defaults. Each car's pass 0x100 starts from the defaults: its paint
map FUN_002CE830 ends in FUN_002A4EF0 (0x2CEC98) before the parts draw (GU-126; checked in the gu128_onoff `x_off`
save's DMA list, vu1.md "Blend").

- **Traffic** (`<city>_traffic.pck` root +0x120 → the renderer: mask 0x34, slot 5, vtable 0x624DA8; begin FUN_00222860,
  draw FUN_0024A668 → FUN_0022AEC8 per car): the cars are posed and drawn in pass 0x20, where the begin sets lighting,
  basecolor 0x00FFFFFF, blend set 0x10001 (raw ALPHA 0x01: (Cd − Cs)·As + Cs), ATST 1 (ALWAYS), AREF 0 and ABE 1 over
  the defaults (pass 4: blend set 0, ATST 6, AREF 0x2D, for the lamp glows). `ambient_body`'s draw FUN_003B8D00 leaves
  basecolor 0x80FFFFFF behind it (it is not in the class's restored mask), so every material drawn after the first car's
  body sees base alpha 0x80. **The first car's materials before that** (traced 2026-12-21, GU-125) see mem 42 alpha 0
  (basecolor 0x00FFFFFF × the begin's neutral instance colour 0x80FFFFFF, vu1.md "Lighting"). The window covers the
  first car whose view byte is clear, in the renderer list's order (FUN_0024A668). It ends at its first `ambient_body`, at an
  `emissive_headlight`, whose class draw FUN_003C2838 ends in FUN_003C28F8, which also writes 0x80FFFFFF, or at a loose part's draw, which sets
  0x80FFFFFF at 0x22C568 even for a culled car. The drop shadow is drawn in pass 0x10, whose
  begin leaves 0x80FFFFFF. `ambient_wheel` and `lit_textured_damage_noHDR` set a basecolor of their own, which their draws restore. So of
  the 39 road models' materials, only `ambient_emissive_brakelight` (a plain template: the class factory has no
  name for it) is drawn in the window. Each of its models has that shader as the shell's first `.mesh` material, before
  `ambient_body`: `va_civic_sh`, `va_cop_a`, `va_cop_s`, `va_explorer_sh`, `va_lifeguard_s` and `va_taxi_a` / `_d` / `_s`
  (`va_civic_sh`'s second brake block, after the body, is not in the window). A mesh's materials draw in their
  `.mesh` order (FUN_002A8F50 builds the shader list in that order; FUN_002A98C8 walks it), and the sub-meshes in
  the `lodgroup` order (FUN_002A7EF8). Over the begin's ALWAYS test with z write, that block blends with As = 0. It
  writes depth and no colour, so the body drawn after it fails the z test there. The per-part restores confirm the
  loose parts' end of it: for each drawn part (record view byte clear, 0x22C530) 0x22C568 writes 0x80FFFFFF to
  0x70000080 and, after the part's model draw (0x22C7B4), 0x22C7C4 writes it to 0x70000098, where 0x22C610 put the
  part's base colour (its ((a · 255) + 1) >> 1 alpha), so the basecolor slot.
  **Ported 2026-12-21 (GU-125).** The exporter walks each `.type` model's parts and materials in that draw order and
  gives a program-15 material drawn before the first `ambient_body` / `emissive_headlight` with no `basecolor` line of
  its own a key of its own (`#vu15#prebody`, `Model.PreBody`, `extras.mc3.preBody`; the drop shadow, pass 0x10, is left
  out); a non-program-15 one would be a warning, and none occurs. It also splits a mesh into parts by runs of
  consecutive materials of one signature, not by grouping, so the parts keep the `.mesh` order (`va_civic_sh`'s second
  brake block now draws after its body and undercarriage). The engine picks the window car each frame
  (`traffic::pre_body_car`: the drawn car with the latest list stamp, unless a loose part of a car before it in the list
  was drawn) and draws that car's slots of a `pre_body` material with mem 42 alpha 0 (`Renderer::set_pre_body`, an
  alternative bind group with tint.w = 0): under the template's normal blend, ALWAYS and z write the texels write only
  depth and frame alpha 0, as on the GS. Within a model the port draws a batch for all instances before the next
  batch, and the models one after another, so that car's depth-only block is drawn before its own body and before the
  other cars of its model, but after the traffic models drawn before its model (the cross-model order interim, GU-125).
- **Trains** (slot 6, FUN_0022FF80, mask 0x20): the defaults; the begin FUN_0022FFD8 and the car draw FUN_00213DD0 set
  only the lighting.

Resolved per material (`mc3_assets::gs::RenderState`): `ambient_wheel` (normal, GREATER 0, rgb
only on fail) blend and drop As = 0 texels; `ambient_body` (`ps2blend Cd Cs 0 As 0`, ALWAYS, z write: (Cd − Cs)·As + Cs, the Tokyo shells; traffic.md "Models") is `Pass::BaseColor`; `ambient_shadow` (normal, `depthwrite 0`) blends every texel without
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
  and a single-pass template, and the engine resolves it over `RenderState::CARS` (the defaults
  with the sweeps' cull back, "Car draw sweeps"; `Scene::resolve_material_states`). Carpaint (R-11) replays its instance list `01 01 06 02 03 00 09 0F 04 01` (lighting dir,
  depthfunc 2, blend set 0, colorwrite rgba, alphafunc always; corrected 2026-12-21, GU-126: the earlier `01 01 03 00
  09 07` is `colored_glass`'s / `licenseplate`'s; `gs::CARPAINT_STATES` → `Pass::TypeBlendAlways`, culled) without
  restoring them: over the defaults only the alpha test changes (`gs::CARS_AFTER_CARPAINT`), which turns `aa_trim` /
  `aa_chrome` (NOTEQUAL 0 from the defaults) into Cs writes of every texel (`Pass::TypeOpaque`, the AA1 edge draw
  untested) and `licenseplate` into a blend of every texel with depth (`Pass::TypeBlendAlways`) when drawn after a
  carpaint; likewise the few sweep-0 keys with no test of their own (two cars' `lit_textured_damage` trim with
  `blendset normal` / `colorwrite rgb`, the body `drop_shadow` keys, the Ninja's `wheel_inner`) when their batch
  follows the first carpaint. Applied since 2026-12-21 (GU-126): `Scene::resolve_material_states` also resolves each
  material over the base with carpaint's list (`Material::pass_after_carpaint`), and the renderer takes it for the
  pass-0x100 batches after the car's first carpaint batch in its draw order (`after_carpaint`; the wheel models and
  the glass sweeps keep the defaults' test). In the 350Z's detroit scene 21 `licenseplate`, 11 `aa_chrome` and 7
  `aa_trim` batches change pass and no golden pixel changes (inference: no visible texel of theirs has As = 0).
  The 350Z: `lit_textured` (normal, GEQUAL 32 → AREF 16, failalpha rgbaonly) blends with depth where As ≥ 16 / 128
  and without elsewhere; `aa_trim` / `aa_chrome` (alphablend 0 over NOTEQUAL 0) write Cs and drop As = 0;
  `black_matte`, `chrome`, `carbon_fiber` (`ps2blend 0 0 As Cs`, ALWAYS) write Cs; `car_window`, `car_decal`,
  `emissive_*` blend every texel with depth; `licenseplate` blends and drops As = 0. Multi-pass templates
  (…) keep the model's default pass, except `colored_glass`, `rubber`, `emissive_thirdbrakelight` and the
  `emissive_coplight_*` pair (their pass-1 lists since 2026-12-21, GU-172), `masked_chrome` / `sprocket` (the masked draw's
  own `3=0,4=1,9=15`) and, since 2026-12-21 (GU-127), the body's `default_shiny` (with an `__envmap__` / `__specular__`
  second layer: 124 materials in 91 cars), exported with its pass-1 instance list as the rims' `default_shiny_rim`
  always was: normal, GEQUAL 32 → AREF 16, `colorwrite rgba`, `failalpha rgbaonly` (`Pass::TypeBlendGequal`, whose
  premultiplied fragment sums pass 2's add before the one clamp; vu1.md "`default_shiny_rim` / `_no_alpha`"). Of the
  other two-pass templates only `chrome_wheel` adds by Ad over a normal-blended pass 1, and no exported car or wheel
  uses it.
- **Car model draw** (FUN_003033E8, traced 2026-12-13): after the defaults it sets cull 2 (back), depthwrite 1,
  alphablend 1 and lighting (1, or DAT_00615D04 when below 1), marking each dirty only when it differs from the
  flushed copy, then draws the model through its vt+0x20 in two sweeps, 5 and 6 (each twice when its level argument
  is below 2, the second with the other node mask). See "Car draw sweeps" below.
- **Pass 0x20**: the traffic (slot 5) and the trains (slot 6) draw in the scene loop's pass 0x20, after the city's
  additive (4) and decal (8) slots and before its blend slot (0x40); the engine draws those models there
  (`Renderer::set_pass_0x20`, lower slot first).
- **Order**: each material draws where its model draws it, among the model's other materials (the renderer's pass
  groups: a model's batches of every pass of the group in primitive order, each with its own pipeline), not in a
  separate pass after them.

### AA1 edge anti-aliasing (traced 2026-12-21, GU-126 / GU-127)

Three car classes draw with the GS's AA1 primitive mode: `aa_trim` (class 0x28, draw setup FUN_003BB620), `aa_chrome`
(0x29, FUN_003BBB88) and `more_chrome_wheel_hi_lod_aa` (0x1A, FUN_003BDFF0). The first two test the byte DAT_00618980
(1 in the executable's data; no code writes it), the third calls unconditionally. Each calls FUN_002AD160(1, 1, 0, 0)
before its draw and FUN_002AD160(1, 0, 0, 0) after it.

- FUN_002AD160(a, b, c, d) stores a << 4 | b << 7 | c << 8 | d << 9 at DAT_00615E20 and marks state 0x800 dirty. The
  state flush FUN_002AD1D8 (0x2AD450..0x2AD5B0) ORs in IIP << 3, FGE << 5 and ABE << 6 from the state block and
  uploads the PRMODE (register 0x1B) A+D pair to VU1 memory twice (`UNPACK` to 0x2D, and to 0x2F with CTXT ORed in),
  which the microprograms' packets send. So (1, 1, 0, 0) is TME | AA1.
- PRMODE applies because PRMODECONT is 0: the libgraph set-up at 0x546080 writes AC = 1, but the renderer's defaults
  FUN_0052F678 send register 0x1A = 0 (FUN_0052F238(0x1A, 0) at 0x52F80C), and no other caller of FUN_0052F238 writes
  0x1A.
- `aa_trim` and `aa_chrome` also call FUN_0052FA68(DAT_00618984) before the draw and restore the earlier value after.
  FUN_0052FA68 keeps its argument at 0x70E604 and through FUN_00531540 adds 16 × it to the viewport's depth offset
  (VU1 mem 9.z, FUN_005315A8), a depth bias. DAT_00618984 is 0.0 in the data, so the draw runs with no bias.
- Their states (the templates' "required for anti-aliasing" block): `alphablend off`, `depthwrite on`,
  `depthfunc closerequal`, `colorwrite rgb` and ALPHA (Cs − Cd)·As + Cd (`ps2blend Cs Cd As Cd 1` or `blendset normal`).
  `aa_trim` / `aa_chrome` keep the defaults' NOTEQUAL 0 test and the rims' class has `alphafunc always`. FBA_1 is never
  set.
- PCSX2, the agreed reference (from its software renderer's source, GSRendererSW / GSRasterizer / GSDrawScanline,
  read 2026-12-21; from memory and not checked against a running PCSX2): for an AA1 triangle that is not opaque
  (GSState `IsOpaque` is false with AA1), the interior is rasterised as usual with alpha 0x80. The ALPHA blend
  therefore leaves Cs and z is written there. Each edge is then stepped along its major axis, and on each row (or
  column) the pixel the edge crosses is drawn with alpha = that pixel's covered fraction along the minor axis. The
  ALPHA blend runs even with ABE 0 and z is not written. The alpha test runs on the fragment's own alpha before the
  coverage replaces it.
- Port (GU-126 / GU-127). `triangle_runs` visits each instance in order and draws each indexed triangle,
  then its matching expanded edge triple before the next interior. This costs extra draw calls on the three
  AA1 classes. Other batches retain their instanced ranges. The edge buffer uses the same triple offsets as
  the index buffer. If invalid indices made the streams different lengths the renderer omits the edge draw.
- `aa1_sample` evaluates the dependent-axis step at the pixel centre using the signed edge function divided
  by the major span. Corners use 1/16 pixel precision relative to the viewport's first pixel centre.
  A sample outside two edges is rejected. On a tie the top/left edge belongs to the interior and the
  bottom/right edge gets full edge coverage. The bounds follow
  [PCSX2 DrawEdgeTriangle](https://raw.githubusercontent.com/PCSX2/pcsx2/master/pcsx2/GS/Renderers/SW/GSRasterizer.cpp).
  Coverage is truncated after scaling by 65535 and shifting right nine bits, so half coverage gives 63,
  full gives 127. The RGB edge blend keeps LEQUAL and depth writes off.
- Verified by `aa1_runs_keep_each_instance_in_triangle_order` and the headless GPU test
  `aa1_corner_coverage_on_gpu`. Compared to the preceding build, the four car scenes changed by
  907 to 1094 pixels each. The other four were unchanged. No baseline was replaced.
- Eye-plane crossings. `edge_polygon` clips against the same near plane as the interior (clip z >= 0)
  before division. One hidden corner leaves a quad, evaluated as four boundaries without a diagonal.
  Two hidden corners leave a triangle. The expanded draw keeps hardware clipping for its attributes.
  Homogeneous edge directions and a perspective-interpolated pixel numerator and denominator avoid
  division at an original w of zero. The GPU test includes both cases, complete rejection, a corner
  exactly on each plane and a sample inside the quad. All eight golden scenes were byte-identical in RGB
  to the previous build.
- Direct comparison with the PCSX2 software save `gu128_onoff/x_off`. The Jetta's three PRMODE 0xB8
  draws (MSCAL 6 at 0x19DCFFC, 0x19E69C0 and 0x1A245EC) use FRAME 0xFF00000000080040. Read the
  512 by 448 PSMCT32 frame at block 0x800 from GS.bin. Project the EE strips (13, 40, 26 vertices)
  using VU words 238 onward scaled by 152.x, model 12..15, view-projection 4..7 and viewport 8..9.
  Cull by strip parity as for mem 34.x = 0xFA (vu1.md). These are trim draws. The wheel draws
  earlier in this capture do not exercise the AA1 rim template.
  - Ran the actual WGSL `aa1_sample` on the GPU for 6,365 pixel candidates across 41 surviving triangles.
    Independent major-axis stepping following the linked PCSX2 software routine yielded 1,486 nonzero
    samples. All 6,365 seven-bit coverage values agreed, including zeroes. This tests coverage given
    projected geometry, independently of texture sampling, depth rejection and the expanded mesh.
  - Compared the coverage transitions with the saved pixels directly. Along columns for strips 1 and 3
    and rows for strip 2, take the largest absolute change in mean RGB in the predicted band plus two
    adjacent differences on each side. Measure distance to the nearest change in combined coverage.
    Of 145, 67 and 133 lines, 141, 46 and 128 respectively land exactly on a transition. Across all
    strips 14 differ by one pixel and 16 by two. This is a spatial check, not exact RGB equality.
    FBMSK suppresses alpha writes and the final colour contains other draws. The frame alone cannot
    recover the original blend inputs. Local probes in scratch are astra_project.py, astra_cmp.rs
    and astra_compare.py, in run order. Run Python with `-P -B` to avoid scratch/dis.py.
- Sharp tips (2026-12-21). scene.wgsl edge_miter intersects the one-pixel offset lines.
  For opposing normals it uses the determinant to avoid cancellation in 1 + dot.
  Replaying the projected Jetta trim sample centres above against the expanded triangle
  half-planes, the four-pixel cap enclosed 821 of 1,486 nonzero samples. The intersection
  encloses all 1,486. This checks raster bounds before hardware rounding, not final colour.
- Remaining differences and verification:
  - The rim class's draw, seen in the running game (2026-12-22): no save shows a car with the `_aa` template (`vp_corvette_68`,
    `vp_delegance_03` and six rims have it), so the garage save's Scion was drawn through it. Its rims use class
    0x19; the data word 0x62EB48 (vtable 0x62EB20 +0x28) was changed over PINE from FUN_003BDC50 to FUN_003BDFF0, 2.4 s
    before a software-renderer save, when the turning view shows two wheels. The draw list then holds 12 more PRMODE
    writes with AA1 than the unpatched save, all in the wheels' draws, and the rims draw with PRMODE 0xB8, TEST 0x51103
    (ALWAYS), ALPHA 0x44 and FBMSK 0xFF000000: the Jetta trim's PRMODE and colour mask, so the same rasteriser path as
    the comparison above. The rim's edge pixels were not compared one by one.
  - The other corners' positions are not morphed (only carpaint morphs).

### Car draw sweeps (traced 2026-12-13, R-08)

The model at the car's +0xD8 (car record +0x14 → +0xD8) is the body lodgroup (the on-demand `.type` subclass,
vtable 0x62E4C0); its vt+0x20 FUN_003B1D88 calls FUN_002A7EF8(lodgroup, registry, parameter array, pose, **sweep**,
level, node mask): the level's mesh (FUN_002A7DC0) is walked sub-mesh by sub-mesh (bone matrix per sub-mesh, masked
by the node bitset), and each sub-mesh's materials go to FUN_002A98C8, which draws a material only when its table
shader's **draw bucket**, instance +4 bits 7..11 (bits 0..6 are the shader class), equals the sweep. A class
constructor sets the default bucket (`car_window` FUN_003B7820: class 0x0D, bucket 5) and a template's `drawbucket`
keyword (FUN_002B0AC0: a number, or a name from the 32-entry table 0x70FAE0) overrides it (`car_decal`:
`drawbucket 4`); the packs hold the result (`CarDefinition.ReadShaderBuckets`). Every template keeps one bucket in
all 94 cars: 0 carpaint, chrome, the emissive lights, black_matte, carbon_fiber, drop_shadow; 1 lit_textured,
masked_chrome, default_shiny, licenseplate; 2 rubber; 3 aa_trim, aa_chrome, sprocket; 4 colored_glass, car_decal(_chrome),
bike forks; 5 car_window. A switch's own bucket gates its sub-shaders: the 350Z's table entry 4 (class 5, +0x30 →
car_decal / car_decal_chrome) is bucket 6.

The car renderer (slot 10, FUN_002FD818 per car, scene passes ascending):
- **Pass 0x100**: the parts draw FUN_00304278 draws the model +0xD4 (sweeps 0..4), then per wheel the tyre (+0xC4 /
  +0xC8), rim (+0xCC) and caliper (+0xD0) through sweeps 0..4 (cull 2, or 0 by its eleventh argument), then the body:
  for sweep 0..4 it sets cull 2, depthwrite 1, alphablend 1 and the lighting and draws the lodgroup (vt+0x20) with
  the car's node mask (+0x1C), the selected body variant alone (FUN_003B1DF0), then the part mask (+0x24) at level 0.
  A cloaked car copies the view here, before its body.
- **Pass 0x400**: FUN_002FD4A8 → FUN_003033E8 draws the sweeps 5 and 6 (the window, the decal switch), then the
  drop shadow (FUN_003035D0: sweep 0 with the shadow node mask).
- Pass 4: the lights (FUN_00310BE8) and the neon; pass 0x80: FUN_001D7888 (car +0x308). Pass 0x10, in the
  renderer's mask 0x594, draws nothing (FUN_002FD818 returns).

So the window draws after the whole body and after the city's blend slot (0x40), and the cabin shows through it.
Ported: the exporter writes each car material's bucket as `extras.mc3.sweep` (`Model.MaterialSweeps`, keys whose
instances agree); a model with swept materials is drawn by the engine's car steps after the city's blend slot and
the props with `alpha` (`Renderer`, `Draws::CarBody` / `CarGlass`), its batches ordered by (sweep, primitive) with the
wheel models (no sweep) first, sweeps 5 / 6 in the second step. The cull: `gs::RenderState::CARS` is the defaults
with cull 2, and a swept material (or one of the wheel parts, which the parts draw culls the same way: its eleventh
argument is always 1) resolves to its unculled pass drawn through the renderer's back-culled pipelines
(`RenderState::pass_and_cull`, `Material::cull`; a template's own `cull none` wins). The cull keeps the faces the
mesh programs keep (vu1.md "Back-face cull"): the strip triangles are wound by the batch's vertex parity, not the
strip's (`PckMesh.StripTriangles`, mesh-pck.md).

### Frame draw sites (traced 2026-12-21, GU-125)

The renderer registry DAT_00615B08 (18 slots, filled by FUN_0024A770; the object's +0 pass mask, +0xC enable byte,
+0x18 vtable, +0x20 slot) as registered, the data-loaded objects read from every shipped pack:

| Slot | Mask | Renderer | Source |
|---|---|---|---|
| 0 | 0x2 | sky hat | city pack +0x190 (FUN_0025C948) |
| 1 | 0x8 | road reflector studs | FUN_001DA940 (0x1DA970..0x1DA980) |
| 2 / 3 | 0x4E | city placements / instances | city pack +0x198 / +0x194 |
| 4 | 0x66 | props | FUN_0038BD68, or the props pack root +8 (FUN_0038F3A8) |
| 5 | 0x34 | traffic | traffic pack root +0x120 (FUN_00222BF0) |
| 6 | 0x20 | trains | FUN_0022FF80; the trains pack's (FUN_00230170) |
| 8 | 0x8 | pedestrians | peds pack root +0xE0 (FUN_00466798), all four cities |
| 10 | 0x594 | cars | FUN_003071A0 |
| 11 | 0x8 | roadside debris | FUN_001CE108 |
| 12 / 13 / 14 | 0x80 | colour filter / car +0x308 list / sense of speed | FUN_001DD868 / FUN_001C7CE8 / FUN_001DBEC0 |

Slots 7, 9 and 15..17 have no registration. As registered, only the car renderer has the 0x100 and 0x400 bits, so
nothing else draws in those passes. Outside the scene loop the view draw FUN_005116C0 draws, among others, the body
chunks (0x511BB8), the breakable windows (0x511BCC), the race's markers and icons (0x511BF4), the frame glow
(0x511C18) and, after the race's vt+0xA8 pickups (0x511D68), each session player's powerup effect FUN_002DBD90
(0x511DC0: the holder's active type vt+0x2C / +0x30, the Shield's bubble FUN_002F4788, Ice's cube FUN_002F2E80).

Where the non-city models draw:
- **Studs**: slot 1, pass 8, before the city's decal slots. Draw FUN_001DBD08.
- **Pedestrians**: slot 8, pass 8, after the city's decal slots 2 / 3 and before the debris (11). The begin
  FUN_00466598 sets cull 2, the lighting, blend set 0x10000, basecolor 0x00FFFFFF, AREF 0 and ATST 1. The draw
  FUN_00466768 → FUN_0024A668 walks the renderer's object list (+8, links +0x14), each object's vt+0x10.
- **Riders**: the rider object (FUN_002E4AE0, vtable 0x627A58; car +0x20 on the bike classes) draws through vt+0x14 =
  FUN_002E97A8. The bike's pass-0x100 draw calls it at 0x2FF1BC, after the body and the occluder test. It draws sweeps
  0..6 in that one call, so the rider's glass-bucket materials are drawn there too. Its novelty head follows.
- **Traffic loose parts** (`agro_chunk0..2`): drawn by the traffic draw in pass 0x20, after each car's body
  (traffic.md).
- **Body chunks**: FUN_001BF960 at 0x511BB8, after the whole scene loop and before the markers.
- **Car +0x308** (FUN_001D6810, 0x150 bytes, built at 0x2F6DEC): the car's pass 0x80 queues it with FUN_001D7888,
  a list sorted by its priority argument. Slot 13's draw FUN_001D6478 → FUN_001D7690 (one local player only) then
  draws the list through FUN_001D8698. That is after the colour filter (12) and before the sense of speed (14).
  Priority 0 / 1 / 2 scale its layer count DAT_006146F4 by 1 / 0.5 / 0.25, and 3 skips it. What it draws is not
  traced (shadows.md), and the port does not draw it.
- **Car pass 4**: FUN_00310BE8 and the neon's mode 4 only queue reflection sprites into the target's list (glow.md
  "Cars"). The port builds that list in the game's order, so no mesh draw of the cars needs placing in pass 4.

Ported (`mc3_render::Site`, `Renderer::set_site`): the studs as `Site::Pass8(1)`, the pedestrians as
`Site::Pass8(8)`, a rider and its head as `Site::Rider(bike)` (drawn after their bike in the pass-0x100 step,
`rider_order`, unit tested), and the chunks as `Site::AfterScene`. The traffic draw now uses a single list across model IDs. FUN_0024AFE0 pushes at
the head, so descending insertion stamp gives the walk order. Each pooled or scripted car emits all of its
primitive runs before its parts at 0x22C4B0. A visible thrown part keeps its owner's stamp even if the body
is culled. Stable ties keep the original part order. `traffic_copies` maps each GPU slot back through the
instance permutation to its copy at upload, without splitting shared geometry. The shadow step filters
the same list. The existing first-car brake mask uses the same stamps.

Pass 8 now draws actors at slot 8 (peds.md) and papers at slot 11 (FUN_001CE108). After the scene loop
the remaining pre-glow layers including tyre tracks and windows draw before the markers and icons
(0x511BCC before 0x511BF4). The Shield and Ice already use the post-pickup effect list at 0x511DC0.
Within slot 8 the game walks its types newest first: FUN_0024AFE0 pushes an instance at the head of its type's list
(+0x18), and FUN_0024B108 pushes the type at the head of the renderer's list (+8) when its first instance arrives. The
port keeps upload order, which gives the same picture (2026-12-22): `ped.shadert` is `ps2blend 0 0 As Cs 0`,
`alphafunc always`, `basecolor` alpha 0, under the scene's GEQUAL with z write, so every pedestrian writes its own
colour and alpha 0 and the nearest wins in any order. Only two pedestrians on the same 16-bit Z at one pixel could differ.

## Tools

- `mc3de models game/ASSETS.DAT out/models [--lod high|med|low|vlow]` exports OBJ + MTL + PNG.
- Viewer **Models** tab: orbit view, LOD switch, untextured toggle. `MC3DE.Viewer --model <path.type>`
  opens straight onto a model.

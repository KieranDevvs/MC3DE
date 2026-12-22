# VU1 microprograms

The executable carries 22 VU1 microprograms in `.vutext`, uploaded with VIF MPG packets. List and disassemble them
with `python -I tools/vu/vudis.py list|dis|grep game/SLES_537.17 …` (a program starts with an MPG at address 0
and continues while the next MPG loads at the end of the previous one).

## Named shader microcode (registry, manager 7: `FUN_002AEA70(name, program)` at 0x3B5888..0x3B5950 and elsewhere)

The `ps2microcode <name>` lines of the `.shadert` templates select these. The registered pointer is the
program's MPG header (vudis `va` − 0x14).

| Program | Name | Instructions |
|---|---|---|
| 6 | `noise_cn_lighttexgen_dc` | 1545 |
| 7 | `noise_cn_pointlight_dc` | 1565 |
| 8 | `noise_pointlight_dc` | 1534 |
| 9 | `skinned_fresnel` | 1051 |
| 10 | `specular2_dc` | 1081 |
| 11 | `texgen_fresnel_dc` | 1033 |
| 12 | `carbon_fiber_dc` | 1135 |
| 13 | `carpaint_3pass_dc` | 1169 |
| 14 | `city_reflect_ci` | 1444 |
| 15 | `cpv_distort_vtx_dc` | 1534 |
| 16 | `distort_dc` | 1051 |
| 17 | `light_texgen_dc` | 1041 |

Programs 0–5 and 18–21 have no registered name. They are the base renderers, started by MSCAL from the
drawers: for example the sprite drawers FUN_0052D098 / FUN_0052CD60 start MSCAL 0x0C (GU-27).

## Program 1: the base renderer (traced 2026-12-13, R-13)

A pass whose template names no registered program (none, or `ps2microcode builtin`: the registry FUN_002AEA70 holds no
`builtin`, so the `ps2microcode` parser at 0x2B1724 leaves the pass's microcode index at 0) draws with the microcode
table's entry 0 (0x70FA70), which FUN_002A4DE0(city, custom) sets: the custom descriptor if given, else program 0
(0x5E9610, the city's colour-table renderer) when `city` ≠ 0, else **program 1** (0x5EC4F0). The car draws (0x2FDAA0,
0x2FF9D4, 0x30342C, …), the train types (FUN_0022FC50) and the pedestrians (0x45EA10, 0x46659C) pass (0, 0).

The state word at mem 34.x (FUN_002AD1D8: `UNPACK` 0x6C014022) is the layer byte +0x11 (state 0x2E, 0x70000118: the
`texsrc` index in the low nibble, the `texgen` mode in bits 0x30) | `lighting` (state 1: none 0, dir 1, point 2,
FUN_002AFFE0 at 0x2B0E90) << 1 | state 2 << 3 | the cull table byte (state 0) | states 0x12..0x14 << 11..13. Program 1's batch entry
(MSCAL 6 → 0x137) tests it:

- bits 0x30 (the `texgen` nibble) → 0x148: (u, v) = 0.2 · clip.xy + n.xy (I = 0.2, not divided by w) through
  the texture matrix, colour = the +128 bytes · 1/255 × mem 42, unlit;
- else bit value 2 (`lighting dir`) → 0x257: with bit value 1 clear **0x25C..0x2AE**, per vertex n = the +2 bytes
  (`itof0`; mem 24..26 hold the directions / 128), S = Σ_k max(n · mem 24+k column, 0) · mem 28+k + mem 31, colour =
  min(S, 1) (`miniw`) × the +128 bytes · I (`muly`; the `loi` at 0x25D is 0x3B807FED, a hair under 1/255, so a 255
  byte gives 0.99998 and `ftoi0` drops the last step: 64 → 63, 128 → 127) × mem 42, `ftoi0`; S.w = 1 (mem 31.w); UVs
  +44 `itof12` through the texture matrix. With bit value 1 set, 0x2AF: the second UV set (+44.zw) and +128 / +129;
- else bit value 4 (`lighting point`) → 0x524 (mem 28..31, the point-light path; never selected, below);
- else bit value 1 → 0x20A; else 0x1B6: the +128 colour × 1/255 × mem 42, unlit.

So the lit colour is the named programs' rig × mem 42 (below) **times the vertex colour / 255**. The car templates on
this branch (`lighting dir`, `texgen passthru`, `texsrc 0`): the rims' `wheel_inner`, `wheel_floating_poly` and
`single_pass_wheel` (classes 0x62EC30 / 0x62EBD0: draw FUN_003BD628 = the spin-blur texture pick FUN_003BD5F8, then
the template), `davin_speed_reflector_insert` (draw FUN_003BD7E0: `basecolor` = (`rim_insert_color_r`, `_g`, `_b`) ×
255, alpha ((a · 255) + 1) >> 1, defaults (1, 0.1, 0.1, 1), resolved per car into render object +0xA4..+0xAA by
FUN_003027F0; the car update FUN_002FC880 writes car +0x1330 there every frame through FUN_002F7D90, which the colour
apply FUN_002C6678 fills from the carcfg's `RimInsertColor` (`wheelinserts`, root +0x80) or the colour wheel at
(`RimInsertCustomX`, `Y`, 1) with alpha `RimInsertCustomA` / 100) and the car packs' `wheel_inner`; `sprocket`'s first pass writes only the frame alpha (`colorwrite a`).
Every rim vertex of the three wheel templates has +128 = (255, 255, 255, 255), so there the factor is 1 less `ftoi0`'s
step: the port (scene.wgsl flags bit 15, 2026-12-21, GU-127) computes ⌊min(S, 1) · byte · I · mem 42⌋ and the GS's
(T · C) >> 7 in integers, as `fs_train`, so a white vertex and texel give 253 with alpha 127 of 0x80.

Entry 8 (MSCAL 8 → 0x9E..0x136; the riders' and pedestrians' skinned chains) does not test mem 34.x's lighting bit:
per vertex the position (+86, × the header scale) is blended through up to three bones (VU 768 + 4i, indices +86.w,
+128.z / .w, weights +128.xy × 1/128, the third 1 − w0 − w1), the normal (+2 bytes) through the first bone's rotation
only, and the colour is min(S, 1) × (1, 1, 1, 1) × mem 42 with no vertex colour. A pedestrian's rig (instance +0x30)
is uploaded by the update FUN_00460350 through the hook DAT_00615D08 = FUN_002AE2F8 (0x460640, every frame before the
draw) and recomputed by FUN_0045FC40 when (+0x19A ≠ 0 and LOD +0xBC ≠ 2) or flag +0x154 bit 3 (then cleared):
FUN_00258750(DAT_006194B0 = 0.399, manager, rig, p, 3 − LOD), the ambient × DAT_006194B4 = 0.999 clamped to [0, 1],
FUN_001D7B18; p = the instance matrix's translation less the clip's root offset (FUN_00463460: x, 0, z of the current
frame) turned by its rows, unless flag +0x154 bit 6. `ped.shadert` (basecolor 255, `modulate`) makes mem 42 = 128, so
the pedestrian is texel × min(S, 1) (`lightrig::ped_rig`, `Skin::skin_lit`, `Ped::light`; peds.md "The light rig"). A
cutscene `cast.ian` actor is such an instance (cutscenes.md "Actors"), but its rig is never recomputed (bit 4 keeps
the slice flag 0, bit 3 is never set), so it is drawn under the reset rig FUN_002A69E0 (ambient 0.25). The bike
rider is drawn by the car draw FUN_002FD818 (0x2FEF48..: the rider owner +0x20, sphere +0x64 radius 1.5 in the
frustum and not occluded, then vt+0x14 with state 1 = `dir`) under a copy (FUN_005BE638) of the car's uploaded rig
(car +0x2FC, after the static light) with slot 1's colour × 0.75 (rig +0x60) and the ambient (+0x78) × 5 clamped to
[0, 1] (`lightrig::rider_rig`).

Ported (`ModelLoader.TemplateFirstPass` reports the branch as `builtin:dir`, `Model.VertexColour`, `extras.mc3.cpv`,
scene.wgsl flags bit 15, `mc3_render::lighting`; the pedestrians' colour baked into their CPU-skinned vertices). The
alpha byte: a packed car mesh's +128 stream is exported as COLOR_0 (bytes / 128, alpha forced to 0x80) and `_DENT`
(the raw bytes, w = the fourth byte + 1); the renderer takes `_DENT`.w as the vertex alpha of the `cpv` materials, so
their alpha is texel × mem 42.w × byte / 255 (every rim vertex holds 255). A `.mesh` Cpv channel is packed by the mesh
compiler FUN_002AB0C0 through FUN_002A9F20: ⌊min(c · 255 + 0.5, 255)⌋ per channel (`UNPACK` V4-8), so for `.type`
models the factor is that byte · I (`lighting::cpv_byte`).

**The trains (traced 2026-12-13, R-13).** The segment draw FUN_00213DD0 sets state 1 = 1 (`dir`, min(1,
DAT_00615D04 = 1)) before every car (0x214344), selects program 1 (FUN_002A4DE0(0, 0)), resets the rig
(FUN_002A68F0), fills it with FUN_00258750(1.0, manager, rig, the car matrix's translation, 3) and FUN_001D7B18 (no
change), uploads it through the hook DAT_00615D08 and draws the model (vt+0x20, indices 0 and 1: `bodyint.mesh`
then `body.mesh`). `train.shadert`'s passes, with the neutral instance colour 0x80FFFFFF:

1. `texture %1` (`none`: white, alpha 0x80), no `lighting` line (keeps `dir`), basecolor 22 / 127: mem 42 = (22 ·
   128 / 255, 64) (the neutral instance colour keeps the stored basecolor, below; corrected 2026-12-13 from 21);
   colour ftoi0(min(S, 1) × byte · I × mem 42), ≤ 11 → GS (11 · 255) >> 7 = 21; alpha 63 for a 255
   vertex, which fails `alpharef 127` (AREF 63), but `failalpha rgbonly` still blends the colour (normal, As = 63 /
   128) without writing depth.
2. Program 7's texgen (below), `lighting none`, basecolor 255 / 127 under `modulate`: mem 42 = (128, 128, 128, 64).
   The template's material is the `train.shadert` shader class (factory FUN_003B3800, vtable 0x62F9A0, constructor
   FUN_003B6528: bucket 0x3F; traced 2026-12-13; the factory is shader system DAT_00618938 +0x18, current while the
   retail world load FUN_001BDB10 places the world, whose train types reach class id 63 through its placement fixup
   FUN_003B47B0, GU-127): its draw FUN_003B6558 puts the city root's (DAT_00615B40) +0x1D0 →
   +0x28 (the environment map manager, constructed by FUN_00561378 at 0x257998, and its colour target) in as the
   second pass layer's first texture (instance +0x24 → +8; restored after), uploads mem 53 = (0.4, 0.5, 1, 1.5)
   (FUN_003B5FF0) and mem 52 = (0, 1, 0, 0) with the neutral dent table (FUN_002F42E0), then draws the template
   (FUN_002B2158). So pass 2 lays the map at 0.5 · (0.4 · clip.xy + n_c.xy) + 0.5 (× Q) with colour (128, 128, 128,
   ftoi0(64 · F)), F = clamp((n_c.w + 1) · 1.5, 0.5, 1): the texel, As = texel alpha × ⌊64 · F⌋ / 128, `ps2blend Cs
   Cd As Cd` (normal); AREF 63 GREATER with `failalpha rgbonly`, so it blends where it fails too.
3. `texture %0`, `lighting dir`, basecolor 255: mem 42 = (128, 128), the diffuse × ftoi0(min(S, 1) × byte
   · I × mem 42) >> 7, `ps2blend 0 0 As Cs` (= Cs) where the alpha passes AREF 2, else depth only.

Ported (`Renderer::set_object_rigs` / `set_instances_rigged`: each car's own rig as an instance rig index; scene.wgsl
`fs_train`, `lighting::train_body`, `lighting::train_reflection_alpha`): passes 3 and 1 in one normal-blended fragment,
pass 2 folded over pass 1 when the view drew the map.

## `carpaint_3pass_dc` (program 13)

- The entry table at 0x00..0x0B branches to 0x23, 0x2B, 0x25 and 0x0C.
- 0x0C..0x21 transforms the 4 × 4 matrix at VU memory 4..7 by the rows at 12..15 and stores the result at 20..23.
- The body has `xgkick` at 0x28, then four at 0x176..0x1E4 (one per batch), then 0x1E9, 0x264, 0x266, 0x417,
  0x419, 0x43D, 0x44E and 0x46C. Each `xitop` reads the batch count.
- **Batch setup (0x2B..0x7B):** reads the batch header (xitop vi5), checks bit 0 of mem 40.w, and culls the batch
  sphere against clip planes (mem 43..50, `clipw`, flag mask 0x555) and the extra planes listed at mem 832/833.
- **Positions (0x7C..0x9F):** integer vertex positions at +128 (itof0) − 127.5, scaled by the per-batch w (mem
  792 + index & 0xF), plus the offsets at +86 scaled by vf1.x. This is a morph/skin offset, written to +84.
- **Per-vertex loop (0xA5..0x10E, pipelined body 0xDA..0x104):**
  - The normal (+2, itof0, × 1/128 via vf17.z) goes through mem 24..26 (vf7..vf9). Its three components are
    clamped at 0 (`maxx`): three directional-light dot products.
  - Colour = those dots through mem 28..31 (vf10..vf13: light colours plus ambient), clamped to ≤ 1 (`miniw`),
    × mem 42 (vf18, the material colour), converted with `ftoi0`, stored at 0(vi7).
  - Position: model → clip by mem 20..23 (vf1..vf4), `clipw` flags gathered, divided by Q, `ftoi4` to screen.
  - Texture coordinates: view normal (mem 1..3 applied to the normal) × mem 53.x (vf19.x), plus w terms, plus
    0.2 × the view position (`mulai` I = 0.2). The result goes through the texture matrix at mem 16..18
    (vf14..vf16) and is divided by Q. This is the `texgen reflect` with the shader's scale / slide.
  - A fog / alpha term vf5.w = (view z) × mem 53.w, clamped to [mem 53.y, mem 53.z].
- **Passes (0x120..0x1E9):** a state machine on mem 58.w.
  - Pass 0 kicks the batch's GIF packet (mem 0x23..).
  - Each following pass builds a 2-quad GIF tag at mem 808/809, then an A+D packet of the four GS register quads
    the EE uploaded: pass 1 from mem 768..771, pass 2 from 772..775, pass 3 from 776..779.
  - It then branches to 0x35B / 0x310 / 0x2C5. Those resend the batch's triangles, clipping any that cross a plane
    (`fcor` tests, the clipper routine at 0x1EA) and reusing the vertex data computed above.
  - So **the three passes share the lit colour and texture coordinates and differ only in the GS registers the EE
    supplies** (texture, blend, test). Mem 40.x bit 0 selects the three-pass variant (0x19A; clear: two passes).
- 0x127..0x170: optional fog. When mem 40.z bit 0 / vi4 bit 3 is set, the per-vertex fog is (w − mem 32.x) ×
  32.y, clamped to [32.z, 32.w], and written into the vertices' w (`ftoi4`).
- **EE side: the carpaint shader class** (shader type 4, vtable 0x62E968, fixed up by `Shader_FixupLayered`).
  - The setup method +0x24 FUN_003B6790 registers four named parameters, with defaults:
    `CarPaintEnvScale` 0, `CarPaintFresnelMin` 0.2, `CarPaintFresnelMax` 0.9, `CarPaintFresnelScale` 0.99. It
    keeps their slots in bytes +0x30..+0x33.
  - The draw setup +0x3C FUN_003B68D8 writes, for each texture of each layer (texture +4 kind 0 or 1), four A+D
    quads: TEX0_1 (reg 6) = texture +0x90 (kind 1: +0x38), TEX1_1 (0x14) = +0x88 (+0x28), CLAMP_1 (8) = byte
    +0x85 (+0x30), MIPTBP1_1 (0x34) = +0x98 (kind 1: CLAMP again).
  - Twelve quads are uploaded with `UNPACK V4-32` 0x6C0C4300 to **VU mem 0x300 = 768..779** (TOPS-relative):
    one set per pass. So **pass n uses texture n of the shader**; only the texture changes.
  - Parameters → **mem 53** (0x6C014035): (EnvScale, FresnelMin, FresnelMax, FresnelScale) from the instance's
    parameter array.
  - Flags → mem 40 = (DAT_0061632C, 0, 0, DAT_00616313). The car draw FUN_002FD818 (0x2FE3BC, again at 0x2FEBEC)
    uploads mem 40 = (x, …) and keeps x in DAT_0061632C: x = 3 at the car's LOD 0 when its +0x304 object's +0x1221 is
    set (the vinyl texture exists: FUN_002C55A0's fifth argument, 1 from the player's vehicle setups FUN_0050B708 /
    FUN_0050B920, 0 from the racers' FUN_00416250 unless a cop), 2 at LOD 0 otherwise, 0 at the lower levels.
    In full (the pass-0x100 upload at 0x2FEBEC, traced 2026-12-21, GU-126): with cop = FUN_002C31A0 (vehicle class
    9 / 10) and network = FUN_004B7218 (session +0x108), neither a cop nor +0x1221 gives 2 at level 0, else 0; otherwise
    3 at level 0, or below level 2 in a network game, or below level 3 for a cop, else 0. The level here is not the
    mesh LOD's view depth: it is the distance from the view's camera position (FUN_0039D698) to the car's +0xC4
    (inference: its position) against the lodgroup's rewritten distances dist[0..2] (0 while within dist[0], else the
    first i with d ≤ dist[i], 3 past them). The first upload (0x2FE3BC, traced 2026-12-21) takes the same level
    with the simple rule (3 / 2 at level 0 by +0x1221, else 0) and is always replaced at 0x2FEBEC before any part
    draws (in between: the rig, fog, cloak copy and clip-plane uploads only), so only the second counts. Ported:
    `envmap::car_mem40`, `envmap::mem40_level`, `Car::mem40_level`, `Renderer::set_car_mem40` (offline: network 0).
  - Eight quads at 0x6BEB80 → mem 43..50: the batch clip planes used at 0x4C.
- Rereading the per-vertex loop with these names:
  - The reflection coordinates are scaled by `CarPaintEnvScale` (mem 53.x).
  - The clamped term vf5.w = view z × `CarPaintFresnelScale`, clamped to [`FresnelMin`, `FresnelMax`], is a
    **Fresnel factor** stored with each vertex (sq.w 43(vi5)), not fog.
- **Blend.** The shader's state list (the pass record at shader +8, its +0: bytes `id value … FF`, written by
  FUN_002B1F40 into the state block 0x70000060 + 4·id; FUN_003B68D8 → FUN_002B2118 → FUN_002B1F40) is, in every car
  pack's `carpaint.shadert` instance, `01 01 06 02 03 00 09 0F 04 01 FF` (corrected 2026-12-21, GU-126; the
  earlier `01 01 03 00 09 07` is `colored_glass`'s and `licenseplate`'s list):
  - block 0x64 = 1 (lighting dir); depthfunc (0x78) = 2;
  - blend set 0x6C = 0, i.e. ALPHA preset 0 = (Cs − Cd)·As + Cd;
  - colour mask 0x84 = 0xF (RGBA: every pass writes its As);
  - alphafunc 0x70 = 1 (ALWAYS).

  Checked in the gu128_onoff PCSX2 save's DMA list (EE 0x10E4DC..0x111B1C, 14 carpaint uploads `UNPACK` 0x6C0C4300 of
  the player's Jetta): each follows an A+D packet ALPHA 0x44, TEST 0x50003 (ATE, ALWAYS, ZTST GEQUAL), FRAME 0x80040
  (FBMSK 0). The class draw FUN_003B6DC8 restores nothing: it only invalidates states 3, 4 and 9 (cache −1, dirty
  bits 0x218, 0x3B6E58..0x3B6E98), so ALWAYS stays for the car's later pass-0x100 materials that set no alpha test
  (`gs::CARS_AFTER_CARPAINT`, applied per batch since 2026-12-21, GU-126; models.md "Who sets what"). Checked draw by
  draw over the Jetta's whole pass-0x100 list (EE 0x10C0CC..0x1176FC; GS PRMODE, TEST, FRAME and TEX0 per MSCAL):
  - 0x10C0CC: the car opens with a full flush (ALPHA 0x44, TEST 0x5000F = NOTEQUAL 0, PRMODE 0x78, FRAME 0x80040):
    the paint map FUN_002CE830 ends in the defaults copy FUN_002A4EF0 (0x2CEC98) before the parts draw.
  - The exhaust and wheel parts: their chrome / matte draws (ALPHA 0x0A) set ALWAYS themselves; each tyre (setup
    FUN_003BEAF0, draw FUN_003BF000, both opening with FUN_002A4EF0) is a full flush with TEST 0x5000F again, and the
    draw restores the defaults it copied (all 0x15 states). No masked template (FBMSK 0x00FFFFFF) draws before the
    first carpaint in this save.
  - 0x10E2BC on: the 14 carpaint uploads, each after TEST 0x50003; then every later body draw: `lit_textured`'s
    own TEST 0x5110B (GEQUAL, AREF 0x10, AFAIL 1, FBMSK 0xFF000000), `masked_chrome`'s pass 1 resent 0x50003 after
    it (the restore brings back the saved ALWAYS, not the defaults), `aa_trim`'s three AA1 draws (PRMODE 0xB8, ALPHA
    0x1_0000_0044) under ATST ALWAYS (0x51103: AREF / AFAIL left by an earlier pass, inert under ALWAYS). TEST
    0x5000F never comes back before the car's last draw (0x1176FC; the next renderer follows).
  - The Jetta has no `aa_chrome` or plate draw in this list that could be told apart; they follow the same rule.

  All passes share this state; only TEX0 / TEX1 / CLAMP / MIPTBP1 change.
- **Lighting (`lighting dir`, traced 2026-12-02).** The object light rig (FUN_00258750, city.md: directions
  +0x00 / +0x0C / +0x18, colours +0x54 / +0x60 / +0x6C, ambient +0x78) is set with FUN_002AE2F8(rig): it keeps the
  directions at 0x6BE4F8.. and uploads mem 28..31 = (colour 0, 0), (colour 1, 0), (colour 2, 0), (ambient, 1)
  (`UNPACK` 0x6C04001C; FUN_002AE1D0 re-uploads saved colours with another ambient). Per model, FUN_002ADC28(model
  matrix, rows r0..r2) uploads mem 24..26 with quad j = (−d0·r_j, −d1·r_j, −d2·r_j, 0) / 128 (`UNPACK` 0x6C030018),
  so with the integer normal n the program's dot k is −d_k · (n · M) / 128 = −d_k · n_world, clamped at 0 (n_world
  not renormalised: a scaled model matrix scales the dots, e.g. the distance-scaled world icons, GU-94); the colour
  is clamp(Σ dot_k · colour_k + ambient, ≤ 1) × mem 42. Mem 42 (state replay FUN_002AD1D8, 0x2AD948..0x2ADAC0) is
  the product of state 8 (`basecolor`, 0x70000080) and state 0x0E (0x70000098, the instance colour): rgb · rgb >> 8,
  alpha · alpha >> 7, except that a neutral 0x80FFFFFF on either side takes the other as is (0x2AD974 / 0x2AD984;
  corrected 2026-12-13: the earlier ports took basecolor · 0xFF >> 8, so 255 → 254, 22 → 21), each rgb × 1.0 when state 0x2D (0x70000114) is 2, else ×
  128 / 255 (so 0xFF → 128 = PS2 1.0). The `texcombine` keywords parse (FUN_002AFFE0 at 0x2B0C98) as decal 0,
  modulate 1, modulate2x 2, add 3, window 4 into shader byte +18, and the layer bind FUN_002B1BA0 (0x2B1EB0) copies
  that byte to 0x70000114, i.e. **state 0x2D** (traced 2026-12-13), for every pass it binds. Every texture's TEX0 is
  MODULATE (customisation.md), so `texcombine` only scales mem 42: modulate2x keeps it, decal / modulate / add /
  window halve it (× 128 / 255).
- **Parameter values:** every car pack's registry nodes hold the class defaults (EnvScale 0, FresnelMin 0.2,
  FresnelMax 0.9, FresnelScale 0.99), but each frame the car update FUN_002FC880 (0x2FCA74..0x2FCA94) overwrites them
  in the car's parameter array: FUN_002F78C8 writes the paint-type table row 0x6BE8E0 + 0x20 · `m_paintType` (car
  config +0x124C) as (row[0], row[1] · 0.5, row[2] · 0.5, row[3] · 0.5) through the model's slots +0x18..+0x1E
  (traced 2026-12-21, GU-126). Types 0..3 give (0.44, 0.275, 1, 0.675), 4 (0.44, 0, 0.012, 0.5), 5 (0.44, 0.075,
  0.3625, 0.5) (customisation.md "Paint-type table"). The gu128_onoff save's Jetta (type 1) uploads mem 53 = (0.44,
  0.275, 1, 0.675) with every carpaint batch. Port: `paint::carpaint_params`, set with the paint map (main.rs
  `apply_car_paint`).
- **Frame alpha** (GU-126): with `colorwrite rgba` and ALWAYS, the frame keeps the last pass's As: pass 3's
  (At · ⌊128 · F⌋) >> 7, At the map texel's alpha (mem 792.z = 1, mem 42.w = 0x80). The save's Jetta reads 13 where
  the body faces the view (48 · 35 >> 7: the map's backdrop alpha 48, F = FresnelMin 0.275) and 4..9 where its
  reflection falls on the map's road (alpha 17..35). Port: `envmap::paint_frame_alpha`, scene.wgsl kind 5 through
  the alpha-only draw (`Batch::frame_alpha`); a port render of the Jetta (detroit_midnight_clear, dynamic layers off)
  reads 13 on the lower body and 48 on the badge. Passes 1 / 2 (no map drawn): the texel's alpha (inference: the lit
  colour's alpha lane is mem 31.w · mem 42.w = 0x80, as in programs 6 / 17).
- **The two texgen sets, exactly** (0xA5..0xD9, one vertex): clip = M(20..23)·position; n = normal / 128;
  n_c = (x, y, w) of the clip matrix applied to (n, 0) (columns vf1..vf3, `mulax.xyw`), and n_c.z := 1.
  Set 1 (pass 1, the paint) = 0.2 · clip.xy + n_c.xy (I = 0.2, vf21); set 2 (pass 3, the environment map) =
  `CarPaintEnvScale` · clip.xy + n_c.xy (vf17). (Corrected 2026-12-22: the two were swapped here and in the port.)
  Both go through the texture matrix (mem 16..18, × (x, y, 1)) and × Q = 1 / clip.w, so the GS reconstructs the
  matrix result perspective-correct: the positions are **not** divided by w. The Fresnel term is
  clamp((n_c.w + 1) · FresnelScale, FresnelMin, FresnelMax) (`addz.w`, `mulw.w`, `maxy.w`, `miniz.w`).
- **Per-pass vertex data** (unclipped path 0x3E7..0x48F; the clipped path follows the same states):
  1. Pass 1 (texture 0 = input `color`): the lit colour (lights × mem 42), the first texgen set
     (scale 0.2).
  2. Pass 2 (texture 1 = `lightMap`): only when mem 40.x bit 0 is set (0x41E: `ibne` skips to 0x44F when it is
     clear; corrected 2026-12-13, R-11), i.e. on a car with its vinyl texture. The output UVs are
     replaced by the vertex's own model UVs (input +128 .xy).
  3. Pass 3 (texture 2 = `envMap`): colour = (1, 1, 1, a) × mem 42 (the material colour), with
     a = vertex +44.w × +44.z, the Fresnel term written by the per-vertex loop times the per-batch factor from
     mem 792. The UVs are the second texgen set (+128 .zw).

  With the normal blend, pass 3 lays the environment map over the paint with the Fresnel term as its opacity.
- Open:
  - (resolved) the textures: the 350Z's two carpaint instances (shader objects at file 0x6060 / 0x178C0; layer
    texture array +0x10, count +0x20 = 3) bind, in pass order, `__metalflake__` (the generated paint map,
    customisation.md), `__decal__` (the vinyl / decal texture, texture manager +0x10) and `__envmap__`;
  - (resolved) `__envmap__` is a run-time render target made by the environment-map manager's setup
    FUN_00561540 (freed by FUN_00561920):
    - a 256 × 256 32-bit colour target `EnvMap Color` (registered as `__envmap__`, FUN_002B66A0) and a 16-bit
      depth target `EnvMap Depth`;
    - the textures `fx_envmap_glow` and a static backdrop: `fx_static_envmap_garage` in the garage (mode 5), else
      `fx_static_envmap_night`;
    - an orthographic −1..1 camera, and a perspective camera with a 100° (garage) or 140° field of view, near 0.25,
      far 1000, view matrix negated;
    - an intensity +0xB8 = 0.374 in the garage or game mode 1, else 0.15.

    `fx_envmapbk_%s_%s` names the per-city / time background. So the paint's third pass reflects a live-rendered
    surroundings map. Per frame, FUN_00561A50 renders it:
    - z test / z write / alpha test states, then a clear (FUN_0052A3F8) with the colour at manager +0x28E0..+0x28EC
      (× 255, alpha halved): the constructor FUN_00561378 zeroes it (0x561498..0x5614BC) and no other store with
      those offsets exists in 0x561000..0x566000 or elsewhere (scan 2026-12-08; the other `+10464` bases are
      unrelated objects), so the clear is transparent black;
    - fog off, the identity world matrix 0x6BBB70, z write off, colour mask 0xF;
    - the city's sky hat (city manager +400 → FUN_0025C1E8, the sky draw) at the camera 0x70000030 with colour
      (1, 1, 1, 1).

    So the environment map starts as the clear colour plus the sky dome. **Frame order (traced 2026-12-07):** the
    manager is DAT_00615B40 +0x1D0 (built at 0x257990: FUN_00561378, 0x28F0 bytes, then FUN_00561540). The frame
    renderer FUN_0024A80C walks the render phases (bits 1..0x800 of DAT_00615B0C); for each it calls the
    begin / draw / end methods (vt+0xC / +0x14 / +0x10) of the 18 registered renderers (DAT_00615B08, FUN_0024A770;
    +0x00 the phase mask, +0x18 vtable, +0x20 index) whose mask has the bit. Phase 4 is bracketed by the env map:
    before it FUN_00562318 copies the current camera (DAT_0070E50C, 0x1A0 bytes, and the view matrix 0x70000030..)
    into the manager's camera +0x3C / +0x50, binds the 256 × 256 colour / depth targets (+0x28 / +0x2C, texture
    library vt+0x18) and draws the clear and the sky (FUN_00561A50); after it FUN_00562420 restores the frame buffer
    (library vt+0x1C) and FUN_00561F18 draws the target over the whole screen twice (FUN_002AE670, screen size
    DAT_0070E510 / 514): RGB (colour mask 7) with blend 0x58 (Cs · Ad + Cd), then alpha (mask 8) with blend preset 2.
    So in phase 4 the target collects that phase's draws (seen from the main camera, over the clear colour and the
    mirrored sky) and they reach the screen weighted by the frame's alpha: the wet-road reflection layer (R-16), not
    what the cars sample. Phase 8 rebuilds the target as the cars' environment map before their passes 0x100 / 0x400
    ("The environment map" below); phase 0x100 runs FUN_00562D60 (FUN_003B53A8 on DAT_00618944, not read). Renderers registered by the exe with bit 4: index 10 (vtable 0x627FB0, the car
    renderer, mask 0x594, begin FUN_003071F8 / end FUN_003072A0 swap in the car draw lists of DAT_00618938) and
    index 4 (vtable 0x62CCE8, the props, mask 0x66; FUN_0038BE98 sets alpha test 6 / ref 0x2D and z test for phase
    4). The pack-loaded renderers (vtables 0x624DA8, 0x624F78, 0x6250F0, 0x6251E8, 0x625268, 0x632CC8, index and
    mask from their pack data) are not resolved, nor what each draws in phase 4. `__specular__` (FUN_003B5214, a
    64 × 64 target) is redrawn each frame by FUN_003B5394 from the manager's +0x28: a reduced copy of `__envmap__`;
  - the exact second texgen set;
  - (resolved) the mem 792 table: 16 quads uploaded by `UNPACK` 0x6C104318 (absolute address 0x318) before a
    model draw, indexed per vertex by input +128.w & 0xF (the damage zone, damage.md). `.w` scales the vertex's
    morph offsets (+86) and `.z` is the pass-3 Fresnel factor. The writers:
    - FUN_002FD2E8 (every car's draw FUN_002FD818 → FUN_002FD4A8 at 0x2FD7A4, and 0x306C34): entry k = (0, 0, 1, min(dent_k · 1.25, 1) / 255)
      with dent_k the damage zone's dent (FUN_002C7730): **the car deforms by its damage, and pass 3 is fully on**;
    - FUN_002F4410(v) (0x2E9CE0): every entry (0, 0, 1, v / 255);
    - FUN_00303270 (0x3045A8): (0, 0, 1, 0), no morph;
    - FUN_0022ABD0 (per car in the loop at 0x1C9C78): `.w` = byte +0x157 · 3.5 (capped at 255) / 255 / 255 (1.25 /
      255 when the byte is negative; entry 1 only when the byte is 0x80), `.z` = 0; FUN_0022ADA0 then zeroes them.
    Each is preceded by `UNPACK` 0x6C014034 → mem 52 = (0, 1, 0, 0).
  - The morph stage (0x7C..0x9F, run when mem 40.w bit 0 is set) computes, per vertex, position =
    (itof0(+128.xyz) − 127.5) × table[+128.w & 0xF].w + itof0(+86.xyz) × batch scale (header +0.x) and stores it
    over +86. In the car packs every carpaint batch is `V3-16` positions → +86, `V2-16` / `V2-8` UVs → +44,
    `V4-8` → +128 (the dent vector and zone, not a colour), `V3-8` normals → +2 (the 350Z: 213 of 219 batches).

## The environment map (traced 2026-12-13, R-11)

What the cars' `__envmap__` passes sample: the manager's 256 × 256 colour target (+0x28) and 16-bit depth (+0x2C),
rebuilt for every view in phase 8 of the pass loop FUN_0024A80C (only phase 4 is gated, on a network session or one
local player, DAT_00619B10 +0x4C = 1), so the cars of the same view (passes 0x100 / 0x400) see it. The game never draws
a car or train without it (checked 2026-12-21, GU-127): the loop runs a pass when its bit is in DAT_00615B0C, a static
0x07FF whose only writer (FUN_001A9C38, 0x1AA2A4..0x1AA2BC) toggles only the pass-4 bit (value 4); pass 8's begin FUN_00562730 and end
FUN_00562F68 need only +0x1D0, which the city set-up creates when null (0x257984..0x2579A8: FUN_003B1480(0x28F0) →
FUN_00561378 → FUN_00561540); and the loop reads DAT_00615B40 +0x1D0 without testing the manager (0x24A94C). The port's
no-map fallbacks (the rims' pass-1 texture, the trains' left-out pass 2) are reached only with no city loaded (PC-only).

- **Subject.** The view draw (0x5119F4..0x511A6C) points manager +0x48 at the view's car position (player +0x18 →
  +0x34; in the garage a copy of the garage car's) or at the static (10000, −10000, 0), then calls FUN_00562530.
- **Camera** (FUN_00562530): the perspective camera +0x3C gets FUN_005311F0(+0x40, 1, 0.25, 1000), FOV +0x40 = 100°
  in the garage and 140° elsewhere (FUN_00561540), aspect 1, over the 256 × 256 viewport; its matrix +0x80 is
  FUN_002410D8(rows, eye − P) at P = subject + (0, 1, 0), eye = the main camera position (the view saved at +0x50:
  +0x74..+0x7C): z = −(eye − P) normalised, x = (z.z, 0, −z.x) normalised, y = z × x (straight up / down: x =
  (−z.y, 0, 0), y = (0, 0, z.y²)); then x and y are negated (a half turn about z). So it looks from just above the
  car back at the camera, the picture turned upside down.
- **Phase 8 begin** (FUN_00562730): +0xB0 / +0xB4 = 0.3 · the camera rows' dot with the camera → +0x48 direction
  (read by nothing found yet); binds the target with the orthographic camera +0x38 and clears it (FUN_0052A3F8 mode
  3) to manager +0x28E0 (zero: transparent black); saves the fog state at +0xC0.
- **Pass 8 city objects** (FUN_00563C58, from the city renderer slot 3's draw FUN_0024BAA8 when the pass is 8): the
  view's second visibility set (city.md "Visibility": |depth| < 100, ≤ 50 instances / ≤ 100 placements) queued by
  their vt+0x24 into manager +0xC4 / +0xE0 (0x50 each), drawn when one local player (DAT_00619B10 +0x50 = 1) with
  the camera above: basecolor 0x00FFFFFF, raw ALPHA 0x0A (Cs), ATST always, ABE 0, z write, z test GEQUAL, lighting
  and fog off; in the garage (DAT_00619B00 = 5) also the garage props' passes 2 and 0x20. Ported
  2026-12-20 (city.md "Visibility", GU-126); the garage props since 2026-12-21: every placed one, through FUN_0038EC00
  → FUN_00396DA8 in its own lod-flag pass, with no states of its own, so under these.
- **After pass 8** (FUN_00562F68), into the target with the camera above:
  1. A sprite over the whole target (FUN_002AE670) with the `none` texture DAT_0070E5FC (alpha 0x80), colour mask
     8, z test always, no z write, colour alpha ((int)(+0xB8 · 255) & 0xFF) + 1 >> 1: the alpha becomes the
     intensity +0xB8 (0.374 in the garage or at midnight, DAT_00619B10 +4 = 1; else 0.15): 48 or 19 of 0x80.
     Its TEST is 0x34003 (read 2026-12-21 from the garage save's draw list, EE 0x12E9A0..0x12F3E0, FRAME
     0xFFFFFF000401DE): ATE 1 ALWAYS, **DATE 1 with DATM 0**, ZTST ALWAYS. So it writes only where the target's alpha is
     below 0x80, and pixels an object left at As = 0x80 (the garage's light tubes, 381 pixels) keep it: they reflect at
     full strength in the paint.
  2. The sky hat's **second mesh** (FUN_0025C1E8(city, +0x80, (1, 1, 1, 1), 0, 0): param_5 = 0 picks object +0x38,
     param_4 = 0 not mirrored) at the camera, fog off, z test GEQUAL without z write, blend set 5 (overwrite) with
     ABE 1, colour mask 0xF: it writes its colour and its alpha As (texel × vertex alpha) where it covers.
  3. The backdrop +0x34 (`fx_static_envmap_garage` in the garage, else `fx_static_envmap_night` at every time of
     day), z test always, blend set 1 (Cs + Cd), colour mask 7: with +0x28D0 = 1 (constructor, 0x5614C4)
     FUN_00562D90 draws a sprite over the whole target with UVs (u0, 0) .. (u0 + width, height) in 1/16 texels and
     RGBAQ 0x80FFFFFF halved in RGB (0x7F), u0 = atan2(camera x row .x, .z) (FUN_0041CC00, the camera object
     DAT_00615B40 +0x19C) × width / 2π, + width when negative: a panorama turned with the camera heading.
- **Glows** (FUN_005641E8, one local player): the orthographic camera +0x3C, `fx_envmap_glow` (+0x30), raw ALPHA
  0x48 (Cs·As + Cd), and FUN_00254130 draws mcGlow's list at +0x2CC (records with flag 0x40, FUN_002514F0,
  glow.md) through the sprite program: FUN_0052CD60(1, centres +0x120C0, UV bytes +0x128C0, colours +0x11EC0,
  count), then the count is reset. Traced 2026-12-21, FUN_002514F0(mcGlow, record), only with city +0x1D0's list
  +0x48 set (C = its vec3, the map's centre), record +0xA0 (distance) < D = 75 (DAT_00615B28), fewer than 128 and
  record flag 0x20 clear: f = clamp(+0xA0 / D, 0, 1); colour = record colour 1 (+0x10..+0x1C) as bytes with alpha
  ((a · (1 − f) · 255) & 0xFF + 1) >> 1; with u = normalise(glow +0x64 − C) and w = normalise(mcGlow +0xD4 (the
  camera) − C), h = normalise(u + w) (the half vector: the reflecting normal); M = FUN_002410D8(C − camera) (camera.md: z
  = −d normalised, x = normalise(z.z, 0, −z.x), y = z × x; rows at +0x00 / +0x0C / +0x18), and t = h in M's frame
  (FUN_00240E80, its inverse; length L): centre x = −t.x / L · (1 − |h · M.x|) · 2 (DAT_00615B1C), y = t.y / L ·
  (1 − |h · M.z|) · 1.5 (DAT_00615B20), z 0; size +0x120CC = 0.1 + (0.05 − 0.1) · f (DAT_00615B24); UV bytes 0, 0.
  The records queued with 0xC0 (so through FUN_002514F0): the prop lights (glow.md, FUN_0025A1A8's caller), the car
  lamps (FUN_0030FE30 wrappers, 192) and the checkpoint markers (FUN_003CB6E8 → FUN_00255458, 192); the road
  reflections FUN_00255CD8 / FUN_00255EE0 queue 0x80 alone. The traffic lamps (FUN_0022AEC8, flags at sp+284) add 0x40
  (0x22AFB0..0x22B258) only when the scratch byte DAT_700005A0 is set (the second culling context: the view's car
  and the environment manager, city.md), the car's view depth from the environment camera (FUN_0039C670; its frustum
  result is discarded) is below half its draw distance (FUN_00229C00 · 0.5) and the environment camera's occluders
  (FUN_0039D690(…, view + 1), FUN_0039E8E0) do not hide it. Timing: the list is drawn and emptied in pass 8, so the
  map shows this frame's traffic (pass 1) and the previous frame's prop, car and marker glows (pass 0x200, pass
  0x400, after the loop). The frame (traced 2026-12-21): FUN_005641E8 sets mcGlow +0x80 to the identity 3 × 4
  DAT_006BBB70 (static initializer 0x2428AC), sets the camera +0x3C up as an orthographic −1..1 over 256 × 256
  (FUN_00531418: +0x10 = 2 / (r − l), +0x24 = 2 / (t − b)) and negates its projection rows +0x10..+0x2C, then binds
  basecolor 0x80FFFFFF, ATE with ATST GREATER, AREF 0x20, AFAIL RGB_ONLY (FUN_0052EBF0 / FUN_0052EEC0(6) /
  FUN_0052EEE0(0x20) / FUN_0052F000(3)), FBMSK 0, ZTST ALWAYS without z write. FUN_00254130 calls FUN_0052CA90 (the
  corner table FUN_0052C998 from the bound camera's +0x10 / +0x24, the tile table FUN_0052C8E0: tile 0 = (0.05, 0.05,
  0.95, 0.95)), then FUN_0052CD60 → program 21 ("Program 21" below): the camera's +0x198 = 0.25 scales mem 4..7's
  xy and the viewport mem 8 = (+0x50, +0x64) × +0x194 (4) undoes it, so a glow lands at map NDC (−x, −y) (y up) with
  half-size `size` (× the camera factor below), colour RGB halved and alpha as sent. Ported
  (`envmap::glow_triangles`, `glow::EnvGlows` / `glow::env_glow` / `glow::push_env`, `Renderer::set_env_glows`,
  scene.wgsl `fs_env_glow` / `fs_env_glow_alpha`): the colour added Cs·As + Cd in RGB, the alpha written only where
  As > 0x20 (a second draw: AFAIL RGB_ONLY keeps the colour of the failing pixels).
- **The glows' size (measured 2026-12-22).** The sprites are not `size` across: FUN_0052CA90 (the only caller of the
  corner-table builder) keeps two tables, one per projection pair, and puts them in the display list **by address** (DMA
  tag 0x30000080), so a sprite batch gets what its slot holds when the list is drawn. In 88 saves the two slots hold the
  main camera's pair and the map's perspective camera's (0.8391 = cot 50° in the garage, 0.364 = cot 70° in a race), never
  the glow camera's (−1, −1) that FUN_00254130 asks for. The maps agree: in the garage a glow of size 0.0953 (24.4 pixels)
  is 20 wide, in a race one of 0.0787 (20.1 pixels) is 7 wide. So a glow's half-size is `size` · cot(FOV / 2), and with
  positive factors its texture is not mirrored: its top row is at the bottom, as the main view's. Which later draw refills
  the slot is not traced. Ported: `envmap::glow_triangles`; before, race reflections had glows 2.7 times too large.
- **Sampling.** The target's texture object (FUN_002B9070, vtable 0x6271F8) has TEX0 PSMCT32 with TCC 1 and TFX 0
  (modulate) and TEX1 0x121 (bilinear, level 0). Its CLAMP is 5 (clamp both ways) as the car draws bind it, seen in the
  garage save's display list for `__envmap__` and `__metalflake__`; `__specular__` and the vinyl repeat. (Corrected
  2026-12-22: this said CLAMP 0.)
- **Depth (traced 2026-12-21, GU-126).** FUN_00561540 makes `EnvMap Depth` with format 2 and 0x10 bits per pixel
  (texture library vt+0x14). In the GS memory of a PCSX2 save (rival_icons, a midnight race (intensity 0.374), one local
  player; the software renderer's GS dump) the manager's texture objects give the colour at TBP 0x3BC0 (256 × 256,
  BW 4) and the depth at 0x39C0; decoded with the four 16-bit layouts, PSMZ16S is the only coherent one (summed
  neighbour difference 25.5 against 50..58). Its Z is GS Z = ⌊65535 · (1 − depth)⌋ for the engine's 0..1 depth:
  DAT_0070E5C0 = 65535 (FUN_00527C38 stores 0x477FFF00 for a 16-bit display, 0xFFFFFF / 2^32 − 256 for 24 / 32 bits),
  FUN_00530F30 puts the viewport's z scale / offset at ∓DAT_0070E5C0 / 2 (DAT_00715C90 = 0) and × 1/16 into mem 8.z /
  9.z, and the save holds mem 8.z = −2047.97, 9.z = 2047.97 for both the map's cameras (+0x38, +0x3C), so `ftoi4`
  yields Z. The frame's own buffer is 16-bit too (the same global, glow.md "Sense of speed"). Background Z is 0 (the
  clear), the city objects in that save span Z 150..5440 (about 100 m down to 3 m).
  The sky hat's second mesh (FUN_0025C1E8: DAT_70000078 = 2, ZTST GEQUAL; z write cleared) is tested with its own
  geometry's Z, the hat (radius about 101 m, height 43 m) placed at the map camera: in the save 143 city pixels at Z
  153..205 (an object near the horizon) carry the sky's As (27..34) instead of the intensity's 48, i.e. the hat, nearer
  there, was drawn over them, while the nearer city pixels kept 48. Ported: the map's depth target is `Depth16Unorm`
  (`envmap::DEPTH_FORMAT`), both of its matrices go through `envmap::gs_depth` (half a Z step added, so the stored
  round(65535 · depth) is 65535 − the GS Z and LessEqual compares as GEQUAL on Z, ties included), and the sky draws
  through scene.wgsl `vs_env_sky` with its true depth (the main view's `vs_sky` keeps the far plane, as the sky is
  drawn first and untested there). Two differences remain below one Z step: the VU truncates each vertex's Z before
  the GS interpolates it, where the port interpolates the exact depth, and the GPU's float-to-unorm conversion is
  exact only to its API's tolerance.

Ported (`mc3_render::envmap`, `Renderer::draw_env_map`): per view, before the scene, clear to (0, 0, 0, intensity)
(steps 1 and the clear: nothing else writes before the alpha sprite in the port), the reflection sky (`Pass::SkyReflect`,
the exporter's `CityPass.SkyReflect`), the backdrop, the glows (one local player); carpaint's pass 3 and the cloak's
env pass sample it. The objects' shaders write the alpha the sprite leaves (`env_kept`: 1 where As is 0x80, else the
intensity).

**Compared with PCSX2 (2026-12-21, GU-126 / GU-184).** The San Diego midnight garage: the map in the software renderer's
GS memory (TBP 0x3BC0) against the port's (control `envmap`), same car and camera. The scenery, the glows and the pixels
at alpha 0x80 are in the same places. The mean absolute difference was 8.5 levels, then 4.2 after two corrections:

- The GS samples a primitive at whole pixel coordinates, the GPU at pixel centres, so the port's map sat half a pixel off
  in both axes. `envmap::gs_pixel` moves the map's two cameras by half a pixel, and the backdrop reads its texel edges.
- The GS's MODULATE works in whole bytes: the bilinear texel and the vertex colour each lose their fraction, then
  (T · C) >> 7. The float form reads about two levels brighter. scene.wgsl `gs_modulate` does this for every unlit
  single-texture draw (city, props, garage light maps, the backdrop), in the main view too.

Mean RGB is now (84, 83, 78) against (82, 81, 76). Flat areas are about 1 level bright (0.993 × the objects, 0.986 × the
backdrop, −0.5). The rest is at edges and around the glows. Only this map was compared: no save gives a race's map
with the port's car and camera in the same place.

## `specular2_dc` (program 10): `car_window`'s passes (traced 2026-12-13, R-11)

- **Vertex loop** (0x89..0xE9, as program 13's morph and rig colour): per vertex the output STQ is the model UVs
  (+44.xy, `itof12`) × Q with Q from the texture matrix's z row (`mulq.xyz vf25`), the colour the rig × mem 42; the
  texgen set (mem 53.x · clip.xy + n_c.xy, through the texture matrix mem 16..18, × Q) is stored at +128.xy and copied
  to +128.zw (`mr32` twice: both halves the same set; program 13's second set with I = 0.2 is not here), and the
  Fresnel term F = clamp((n_c.w + 1) · mem 53.w, mem 53.y, mem 53.z) at +44.w (not × the mem 792 factor).
- **EE side** (class 0x0D, vtable 0x62F7E0; constructor FUN_003B7820, draw FUN_003B7FC8, setup vt+0x3C FUN_003B7AE8):
  the draw points layer texture 0 at `none` (+0x3C) or `car_window_blank_dmg` (+0x40) by the registry's `WindowsBroken`;
  the setup writes `basecolor` = `tintR..A` (alpha halved), mem 40 = (3, 0, 0, 0), mem 52 = (127, 127, 127, 255),
  mem 53 = (`WinFresnelEnvScale`, `WinFresnelMin` / 2, `WinFresnelMax` / 2, `WinFresnelScale`) (defaults 0.2, 0.2,
  0.9, 0.99; every pack holds them, but no car draws with them: "A car's windows" below), and per texture eight A+D quads: TEX0_1, TEX1_1, CLAMP_1, MIPTBP1_1 and four
  TEXFLUSH (address 0x3F): texture 0 at mem 768..775, texture 1 at 776..783 (`UNPACK` 0x6C104300, 16 quads). Every pack's
  instance binds (`none`, `__envmap__`).
- **Passes** (state mem 41.w, the unclipped path 0x359; the clipped path 0x282 / 0x2CD sends the same packets):
  1. 41.w = 0 (0x366): a TEXFLUSH + 768..775 packet (texture 0), then the batch as the loop wrote it.
     When mem 40.x & 3 = 0 the batch ends here.
  2. mem 40.x bit 0 (0x39A): TEXFLUSH + 776..780 (texture 1's registers), the batch rewritten (0x3C0..0x3E6): STQ.xy =
     +128.xy (the texgen set), RGBAQ = ftoi0((1, 1, 1, F) × mem 52) = (127, 127, 127, 255 · F); 41.w = 1, then (0x172)
     TEXFLUSH + 776..783 and the batch (0x3EA).
  3. mem 40.x bit 1 (0x3F4): TEXFLUSH + 778..782 (texture 1's CLAMP, MIPTBP1 and three TEXFLUSH), the batch rewritten
     with the same STQ and (127, 127, 127, F · mem 42.w), 41.w = 2. **Never drawn:** 41.w = 2 goes 0x13B → 0x168 →
     0x19C, which ends the program at 0x436 on either branch; the kick at 0x432 is reached only from 0x359, which
     41.w = 2 never reaches. The next batch starts over at 41.w = 0.

  No pass sends ALPHA or TEST: all draw with the material's state (`blendset normal`, `alphafunc always`, `colorwrite
  rgba`: (Cs − Cd)·As + Cd). With mem 40.x = 3, `car_window` draws **pass 1** (`none` × tint, the rig × mem 42 under
  `modulate2x`) and **pass 2**: the environment map (TEX0 TCC 1, TFX modulate) at 1 · (`WinFresnelEnvScale` · clip.xy
  + n_c.xy) + 0.5 (the template's `texgen reflect` with scales 1, slides 0.5) × 127 / 128 with As = texel alpha ×
  ⌊255 · F⌋ / 128, F in [0.1, 0.45] with the defaults, over pass 1. Ported: scene.wgsl flags bit 12 folds the two
  normal blends into one fragment (`envmap::fold_normal`, `envmap::window_alpha`); the export tags the window key with
  `extras.mc3.fresnel` (`CarDefinition.ReadWindowFresnel`).

**A car's windows (traced 2026-12-22, GU-167).** The car's constructor puts (0.9, 0.124, 1.0, 1.5) at +0x13B0
(0x2C5B30..0x2C5B54) and the car update FUN_002FC880 writes it over the four `WinFresnel*` values every frame (FUN_002F7968),
with the tint +0x13A0 over `tintR..A` (FUN_002F7A18). Live, the garage save's mem 53 is (0.9, 0.062, 0.5, 1.5). With any
window broken (damage.md "Windows") it binds `car_window_blank_dmg`, takes +0x13A0 in HSV with the saturation at most
DAT_00616324 (0.35) and the value DAT_00616328 (0.61), alpha 1, and sets the Fresnel to (0, 0, 0, 1): no reflection. A
cloaked car (+0x281) takes (0.25, 0.25, 0.25, 0), which is never seen: the cloak draws every batch through its own shader
(GU-103). Ported: `vinyl::WINDOW_FRESNEL`, `broken_window_color`, `Renderer::set_windows`.

## The tyre class (`tire.shadert`, traced and ported 2026-12-22, GU-167)

Class 0x1F, vtable 0x62E9C0: constructor FUN_003BE8E0, setup FUN_003BEAF0, draw FUN_003BF000; program 10. The class writes
mem 40.x = 3, mem 52 = (127, 127, 127, 0) and mem 53 = (0.1, 0.2, 0.8, 1.0) (DAT_00618964 / 68 / 6C).

1. The tyre texture × the rig × 127 / 128, ALPHA 0x0A: opaque, the texel's alpha written to the frame.
2. `__specular__` at s · (0.1 · clip.xy + n_c.xy) + 0.5, s = 0.5 × the view factor (FUN_003B5F50), × 127 / 128, ALPHA 0x58
   (Cs · Ad + Cd): added by the tyre texel's alpha. Its own alpha is 0 (mem 52.w).
3. Never drawn, as for `car_window`.

**Textures** by the wheel's spin `tireSpeed` (+0x30): the still one up to π / 8 rad (+0x44), `_b1` up to π / 2 (+0x40),
`_b2` above. A tyre always draws at level 0 (FUN_00304278). The registers were read in the garage save's display list
(0x154C60, 0x154CE0).

Ported: the export writes each tyre with its three looks (`extras.mc3.tyre`, `ModelLoader.LoadTyre`; the blurred ones are
`#S@look2` / `#S@look3` nodes with `rimLook`), `RigPasses::Tyre`, `envmap::tyre_pass`, `mount_tyres`. Before, tyres were
drawn lit by the texture alone and never blurred. Car files made by an older export keep their old look: export the cars and
the tyres again.

## `carbon_fiber_dc` (program 12): carbon fibre's three passes (traced 2026-12-13, R-11)

- **Vertex loop** (0x89..0xED; morph and rig colour as program 13): STQ = (+44.xy `itof12` × mem 52.x − mem 52.y) × Q
  (0xA6 / 0xAA / 0xB6 / 0xBA; Q from the texture matrix's z row), the colour the rig × mem 42; two texgen sets, each
  through the texture matrix (mem 16..18) and × Q: set A = 0.2 · clip.xy + n_c.xy (`mulai` I = 0.2) at +128.xy, set
  B = mem 53.x · clip.xy + n_c.xy at +128.zw; F = clamp((n_c.w + 1) · mem 53.w, mem 53.y, mem 53.z) at +44.w.
- **EE side** (class 0x21; constructor FUN_003B82D0 binds `fx_carbon_fiber`, `__specular__`, `__envmap__` and keeps
  +0x30 / +0x34 = 1, or arguments [3] / [4] of a five-argument instance: the packs hold 1 or 20; draw FUN_003B8430,
  setup vt+0x3C FUN_003B86D8): basecolor 0x80FFFFFF; per texture five A+D quads TEX0_1, TEX1_1, CLAMP_1, MIPTBP1_1 and
  **ALPHA_1** (0x42) = 0x0A, 0x58, 0x44 for textures 0, 1, 2, 15 quads at mem 768..782 (`UNPACK` 0x6C0F4300); mem 52 =
  (+0x30, +0x30 / 2 when > 1.1 else 0, 0, 0) and mem 53 = (0.8, 0.1, 0.8, 1) (`UNPACK` 0x6C024034). The draw saves
  the state block and the ALPHA copies around the template's draw and restores them, then resets the texture matrix
  (FUN_002AE128(0, 0)). The template (`carbon_fiber.shadert`): one pass, `texcombine modulate2x`, `ps2blend 0 0 As Cs
  0`, `alphafunc always`, `colorwrite rgba`, scales / slides 0.5 (the matrix s = 0.5 u + 0.5).
- **Passes** (state mem 41.w; unclipped 0x3BB, the clipped paths 0x32F / 0x2E4 / 0x299 send the same packets, and
  unlike program 10's third pass this one is kicked at 0x469):
  1. TEXFLUSH + 768..772 (`fx_carbon_fiber`, ALPHA 0x0A: (0 − 0)·As + Cs = Cs), the batch as written.
  2. mem 40.x bit 0: TEXFLUSH + 773..777 (`__specular__`, ALPHA 0x58: Cs · Ad + Cd), the batch rewritten (0x416..0x423)
     with STQ.xy = set A and RGBAQ = (90, 90, 50, 255).
  3. TEXFLUSH + 778..782 (`__envmap__`, ALPHA 0x44: (Cs − Cd)·As + Cd), the batch rewritten (0x44B..0x465) with STQ.xy
     = set B and RGBAQ = (127, 127, 127, ftoi0(F · mem 42.w)).

  The class uploads no mem 40, so the passes follow the last writer: the car draw's x (3 / 2 / 0, program 13 above:
  carpaint's setup re-uploads it), or the tyre class (`tire.shadert`, vtable 0x62E9C0, setup FUN_003BEAF0 / draw
  FUN_003BF000: (3, 0, 0, 0)); x = 3 (the player's car at LOD 0) draws all three, 2 passes 1 and 3, 0 pass 1 alone.
  The other mem 40 writers (UNPACK 0x6C014028, traced 2026-12-21) are `car_window`'s setup and draw (FUN_003B7AE8,
  FUN_003B7FC8: 3) and carpaint's setup FUN_003B68D8 (DAT_0061632C). FUN_00304278 draws +0xD4, then the wheels (tyre,
  rim, caliper), then the body sweeps, so carbon fibre gets the car's x only when a carpaint material drew after the
  last tyre, else 3. Ported (GU-126): `Renderer::set_car_mem40` writes `envmap::carbon_mem40` into each carbon
  material's texgen z from the batch order (`carpaint_since_tyre`, which until 2026-12-22 looked for a template name no
  tyre had and so never saw one; inference: the port's batch order stands for the
  part walk, as `rgb_only` assumes); scene.wgsl draws pass 1 when x & 3 = 0 alone, pass 2 only with bit 0.
  So carbon fibre is the texture lit (× 255 / 128, writing its alpha to the frame), plus the reduced map × (90, 90, 50)
  / 128 by that alpha (the texture's alpha is the weave's gloss mask: 0 .. 0x42), then the map at 0.8 · clip.xy + n_c.xy
  over it with As = texel alpha × ⌊128 · F⌋ / 128, F in [0.1, 0.8]. Ported: scene.wgsl flags bit 13 (`envmap::
  carbon_passes`, `envmap::carbon_alpha`); the export tags carbon keys with mem 52 (`extras.mc3.carbon`,
  `CarDefinition.CarbonUvScale`, one key per scale).

## `masked_chrome`: the map through texture %0's alpha (traced 2026-12-13, R-11)

Class 0x12 (vtable 0x62F260, constructor FUN_003BCBE8, setup FUN_003BCE08; the chrome table above), bucket 1. The
template draws two passes with program 7 (whose vertex loop is program 6's and whose texgen loop 0x160.. lays the UVs
as program 6's: (u, v) = mem 53.x · clip.xy + n_c.xy through the texture matrix, × Q; but its colour is not the rig,
"Program 7's texgen" below):

1. `texture %0` (the trim atlas or `__logo__`), `texgen passthru`, `texcombine modulate2x`, `blendset normal`,
   `colorwrite a` and the sweep's alpha test (NOTEQUAL 0): only the frame alpha is written, Ad = texel alpha × the
   vertex alpha 0x80 / 128.
2. `texture %1`, `texgen reflect` (scale 0.5, slide 0.5), `texcombine modulate`, `ps2blend Cs Cd Ad Cd` (ALPHA
   0x54), `alphafunc always`, `colorwrite rgba`: the texel × program 7's texgen colour (1, 1, 1, F) × mem 42, the
   basecolor the setup writes (the chrome colour × 255, alpha 0x80), with mem 53 = (0.8, 1, 1, 1) so F = 1; the
   setup's ambient lift (`chrome_color_a`) reaches no vertex of this pass. Laid over the frame by Ad. (Corrected
   2026-12-13, R-13: the R-11 port multiplied by the lifted rig.)

What %1 binds needs no runtime lookup: every instance's second pass layer (instance +0x24 → layer; texture array +8,
count byte +0x18, next layer +0x1C) holds `__envmap__` as the pack compiled it, though most instances' first layer
lists only %0 (172 instances in the 94 packs; test `Masked_chrome_keys_carry_the_envmap_pass`). Two instances carry
their own arguments ((0.65, 0, 0, lift 0.2) and (1, 1, 1, 0.2)). Ported: the export tags the keys (`extras.mc3.masked`
= the setup's texgen, states normal blend / ALWAYS / rgba, `CarDefinition.SecondLayerTextures`), and scene.wgsl
flags bit 14 draws pass 2's colour with As = Ad, normal-blended (`envmap::masked_pass`); flags bit 16 (masked_chrome,
not the rims' program-17 `more_chrome_wheel`) leaves the rig out.

Pass 1's holes (settled 2026-12-21, GU-126): the template sets no `alphafunc` or `failalpha`, so pass 1 runs with the
alpha test left in the state block. Before any carpaint of the car that is the defaults' NOTEQUAL 0 with AFAIL KEEP
(models.md "Who sets what"); after one it is carpaint's left-over ALWAYS (FUN_003B6DC8 restores nothing, `gs::
CARPAINT_STATES`). Every body `masked_chrome` draws after the carpaint: the parts draw FUN_00304278 draws the body's
sweeps in order and carpaint is bucket 0, `masked_chrome` bucket 1 (models.md "Car draw sweeps"). In the gu128_onoff
save's DMA list the Jetta's `masked_chrome` pass 1 (FRAME FBMSK 0x00FFFFFF, `colorwrite a`) is sent TEST 0x50003
(ALWAYS) after its carpaint, then pass 2 ALPHA 0x54 with the map. So pass 1 writes At = 0 at the holes and pass 2
blends there by Ad = 0: the frame colour is kept, as the port draws it (pass 2's colour by As = pass 1's At), and the
save's frame alpha shows pass 2's As (48, the map's) over the whole badge quad. The destination-alpha draw tried
earlier (blending the holes by the alpha under the body) is therefore not the PS2's and stays removed. Masked
templates drawn before the car's first carpaint (settled 2026-12-21, GU-126): the walk starts from the car defaults,
never a previous car's leftover, because the paint map FUN_002CE830 ends in FUN_002A4EF0 (0x2CEC98) before every
car's parts draw, the tyre draw FUN_003BF000 restores the defaults it copied, and no exhaust or wheel part carries
carpaint (all 94 car exports: every carpaint material is on the body, sweep 0). Such a draw would run NOTEQUAL 0 with
AFAIL KEEP, dropping the holes, but none needs it: the masked templates the wheel parts draw first set their pass 1's
test themselves (`more_chrome_wheel` ALWAYS, `sprocket` GEQUAL 200 and `brake_rotor` GEQUAL 2 with `failalpha
rgbaonly`; `tex_overlay_chrome_wheel_hi_lod` and `more_chrome_wheel_hi_lod` ALWAYS, from the shaderlib texts), and
`masked_chrome`, the only one without, is bucket 1 in every pack (803 body primitives; the two `grill_04` keys
without a sweep are single-pass with their own ALWAYS), so it always follows the body's carpaint.

## `light_texgen_dc` (program 17): the rims' chrome (traced 2026-12-13, R-13)

Program 17 is the rim pack's chrome program (`rim.ppf`; the `more_chrome_wheel*` templates, scratch disassembly
`vu17.txt`). Its vertex loop branches on mem 34.x: the texgen branch (bits 0x30, 0xD3..0x111) is program 6's texgen loop
word for word: n = normal / 128 through the xy rows of the clip matrix mem 20..22 (no w term), (u, v) = mem 53.x ·
clip.xy + n.xy through the texture matrix mem 16..18, × Q = 1 / clip.w, and colour = min(rig dots · mem 28..31 +
ambient, 1) × mem 42. Bit 4 (0x35A) is the point-light path (never selected, below), the others store the UVs. It is a single-pass program:
one xgkick (0x357), no A+D list at mem 768.

**Alpha lane of the texgen branches (traced 2026-12-21, GU-128).** Program 17 (0xFC..0x10B) and program 6 (0x17E..0x18A,
loop 0x19D..0x1AA, `ftoi0` at 0x19B / 0x1AA) build the colour in all four lanes: `mulax.xyzw` / `madday` / `maddaz` of
mem 28..30 by the three clamped dots, `maddw.xyzw` + mem 31, `miniw` 1, `mul.xyzw` × mem 42, `ftoi0`. FUN_002AE2F8
uploads mem 28..30 with w = 0 and mem 31 with w = 1, so the alpha is ftoi0(mem 42.w): no vertex alpha, no Fresnel.
Mem 42.w is the basecolor alpha × the instance colour's (alpha · alpha >> 7, or the other side when one is 0x80FFFFFF),
untouched by `texcombine`. The class draws set basecolor alpha 0x80: `more_chrome_wheel` FUN_003BE4D0 and the hi_lod
FUN_003BDC50 (`| 0x80000000`), `sprocket` FUN_003BA780 (0x80FFFFFF), `bike_brake_rotor_no_glow` FUN_003BA408,
`car_decal_chrome` FUN_003BB020 (class 7, vtable 0x62F418, from `Shader_FixupPoly` 0x3B47B0), `brake_rotor`
FUN_003B9848 (((int)(1 · 255) & 0xFF) + 1) >> 1 = 0x80 at every temperature). `bike_brake_rotor`'s FUN_003B9E40 packs
(((int)(t · 255) & 0xFF) + 1) >> 1 with t = `brakeTemp` instead, so its mem 42.w runs from 0 (cold) to 0x80. The masked
templates' pass 2 therefore writes As = the map texel's alpha (× mem 42.w / 128) to the frame (glow.md "Frame alpha").
The same mem 42.w reaches `bike_brake_rotor`'s pass 1 (program 1, ftoi0(byte · I · mem 42.w)), so a cold ring writes Ad = 0
and lays none of pass 2's chrome: on PCSX2 (vp_ninja_03, race start, 2026-12-22) a cold ring is pixel-identical to one not
drawn, and it fades in with the heat. Ported (scene.wgsl).

**The point-light branch is never selected (traced 2026-12-13, R-13).** Bit value 4 of mem 34.x is `lighting` = 2
(state 1, 0x70000064). No `.shadert` in the game data has `lighting point`; the only code writes of state 1 are the
car draw (0x2FF15C..0x2FF17C) and the train segment draw FUN_00213DD0 (0x214344), both min(·, DAT_00615D04) with 1 as
the fallback, and DAT_00615D04 starts at 1 and its only writers (0x2143A8, 0x26C9C8) store 1. So programs 1, 6 and 17
never take their point-light paths (0x524, 0x4AF, 0x35A), and on the rims the texgen test (bits 0x30) comes first anyway.
The headlight chrome's lift `headlights_on` does have a runtime writer (corrected 2026-12-21; an earlier note took "no
code references the name" for "no writer"): the car update writes the registry by index, see "The car's light levels".
Apart from its light lenses, the night lighting of a car is the rig's (city.md "Player car rig": the headlight in slot 2 at midnight,
the point lights in the ambient).

The rim classes (template factory FUN_003B3A10, strcmp → vtable; constructor vt+0x24, draw vt+0x28):

| Template | Class | Vtable | Draw |
|---|---|---|---|
| `more_chrome_wheel_hi_lod` | 0x19 | 0x62EB20 | FUN_003BDC50 |
| `more_chrome_wheel_hi_lod_aa` | 0x1A | 0x62EAC8 | FUN_003BDFF0: FUN_002AD160(1, 1, 0, 0) around FUN_003BDC50 (PRMODE AA1; models.md "AA1 edge anti-aliasing") |
| `tex_overlay_chrome_wheel_hi_lod` | 0x1B | 0x62EA70 | FUN_003BDC50 |
| `more_chrome_wheel` | 0x18 | 0x62EA18 | FUN_003BE4D0 |
| `single_pass_wheel` | 0x1C | 0x62EBD0 | FUN_003BD628 |

`subtract_chrome_wheel_hi_lod` shares 0x62EB20; `davin_speed_reflector_insert` (0x62EB78), `wheel_floating_poly`
(0x62EC30) and `default_shiny_rim(_no_alpha)` (0x62F3C0) are their own. The constructors register
`rim_chrome_color_r/g/b` = 1 and `rim_chrome_color_a` = 0.2 (indices at +0x41..+0x44); five arguments (hi_lod) or six
(overlay, `more_chrome_wheel`) give the instance its own colour (+0x30..+0x3C, flag byte +0x40; `more_chrome_wheel`
+0x50..+0x5C, flag +0x60), which the draw uses instead of the registered colour (so the car's `RimChromecolor` does not
reach it): 500 of `rim.ppf`'s rim instances are flagged, 74 with a non-default colour (`CarDefinition.RimOwnColour`,
exported as `extras.mc3.rimColour`, GU-127). FUN_003BDC50: the base
setup FUN_003B5F50; lift = `rim_chrome_color_a` (or +0x3C); the ambient re-uploaded as amb + (1 − amb) · lift
(FUN_002AE1D0); mem 53 = (0.8, 1, 1, 1); `basecolor` = the colour × 255 with alpha 0x80; FUN_002B2158 draws the
template; then the ambient and `basecolor` 0x80FFFFFF are restored. FUN_003BE4D0 adds DAT_00615E50 = 2 for the draw and
the spin-blur pick FUN_003BD5F8 → FUN_003BD4E8: texture %0 = the `_m` / `_m_b1` / `_m_b2` variant (+0x38 + 4i, loaded by
FUN_003BD390 from the base name with three suffix strings) for i = 0 when `rimSpeed` (render object +0x7A) ≤ π / 8,
1 up to π / 2, 2 above, falling back to a lower index when missing, and 0 always when flag +0x4C is clear
(FUN_003BD2B8 sets it unless the template's last argument is `noswap`).

**Rim level and spin blur (traced 2026-12-20, GU-112).** The sixth argument FUN_00304278 gives the rim's vt+0x20
(FUN_003B1D88 → FUN_002A7EF8 → FUN_002A7DC0) is the lodgroup level. Per wheel, with a = |spin per frame| (the wheel's
0x10-byte pose record +0xC) and d the distance from the camera to the wheel: level 0 when a ≤ 0.3926991 (π / 8) and
d ≤ R, else 1; R = 7 + 7 · (D − 0.305) / 0.406 m, D = car +0x12D8 × FUN_002CA708(car, 0). (Within R the code also asks
for 2 when d² > 2R², which cannot hold: levels 0 and 1 for the rim.) Corrected 2026-12-21: 3 is set, as a skip, not a
level: with the hub point P (the wheel position plus an offset along the wheel's frame) and v = normalise(P − camera),
when v · the wheel matrix's x row (`pfVar8[0..2]`) < −0.05 the value is 1, or 3 when FUN_00304278's eleventh argument
is set, and with 3 the rim (+0xCC) and the caliper (+0xD0) are not drawn at all; the tyre always is. The only caller
(FUN_002FD818, 0x2FE700 → 440(sp) → 16(sp)) passes the constant 1, which also selects cull 2 for every wheel part
(DAT_70000060 = 2; 0 would draw them unculled). Which wheel side the skip hides depends on the x row's direction per
wheel. In the exported cars (vp_350z_04, 2026-12-21) every tyre, rim and brake's x axis points to the car's centre line
on both sides (the right side turned, the caliper there mirrored); read so, P is on the wheel's inner side and the
skip fires when the camera is inboard of it, looking at the wheel from inside the car (the export keeps the game's
axes: a PCSX2 position and forward row read over PINE give the port the same view unchanged, GU-94 2026-12-21, and
the wheel frames are built from the game's bone matrices, car-definition.md). The skip is ported (R-28, `Vehicle::cull_inner_rims`); the cull is
(`mc3_assets::is_culled_part`). The tyre and the
caliper always ask for level 0. FUN_003033A0 writes a into the rim's, tyre's and caliper's `rimSpeed`.
The blur pick FUN_003BD4E8 belongs to `more_chrome_wheel`, `single_pass_wheel` and `wheel_floating_poly`. The packs
store it resolved: instance +0x38 / +0x3C / +0x40 the `_m` / `_m_b1` / `_m_b2` textures, +0x44 / +0x48 the thresholds
π / 2 and π / 8, +0x4C the flag (0 for `noswap`). Surveyed: all 183 non-empty `rim.ppf` slots have levels 0, 1 and 2
and no 3; every one of those instances has the three textures and the same thresholds (4 have the flag clear). Level 0
is drawn only below π / 8, where the pick is `_m`, so the blur shows on level 1 alone. The turn is the pose record's
+0xC = ω · dt · 0.9 (FUN_002F8580). D is the front rim's diameter: the tyre's diameter × the profile's rim ratio.
The bikes' loop (model +0xE4 set, 0x305F9C) picks the same way but has no facing test, so a bike's rim always draws.

Ported 2026-12-20: each rim and spinner is exported in four looks (`extras.mc3.rimLook`: 0 level 0; 1, 2, 3 level 1
over `_m`, `_m_b1`, `_m_b2`; `CarDefinition.RimBlurTextures`) and the engine leaves one per wheel (`vehicle::rim_look`,
`Car::pick_rims`), with dt fixed at the PS2's 40 ms frame so the blur does not depend on the refresh rate (PC choice).
Compared by eye against the old export only; not with the PS2 game.

The templates (`shaderlib/*.shadert`): `more_chrome_wheel_hi_lod` is one pass, `ps2microcode light_texgen_dc`,
`lighting dir`, `texture %0`, `texcombine modulate2x`, `ps2blend 0 0 As Cs 0`, `texgen reflect` (scale / slide 0.5),
`colorwrite rgba`, `alphafunc always`. `more_chrome_wheel` is masked_chrome's shape: pass 1 `texture %0` through the
base renderer, `colorwrite a`; pass 2 program 17 with `texture %1`, `ps2blend Cs Cd Ad Cd`. `tex_overlay` draws the
chrome (%1) as hi_lod, then %0 unlit, normal-blended, `colorwrite rgb`.

Each rim.ppf slot holds its own shader table (vtable 0x7A1138 + 0x1308; bindings 0x7A1260 + 0x1308, read by
CarDefinition on the slot rebased to its load address, `ModelLoader.RebasedSlot`). Every `more_chrome_wheel_hi_lod`
/ `_aa` instance binds `__envmap__` or `__specular__` as %0 (403); `more_chrome_wheel`'s second layer binds
`__envmap__` (226) or `__specular__` (144) (test `Rim_chrome_keys_carry_program_17s_texgen`).

The colour: the car update FUN_002FC880 writes the rim model's `rim_chrome_color_r..a` (resolved into render object
+0x9C..+0xA2 by FUN_003027E4) from car +0x1310 every frame (FUN_002F7D10 → the +0x30 registry array), and the car's
colour apply FUN_002C6678 fills +0x1310 from the carcfg: `RimChromecolor` indexes the `chromecolors` list (root +0x7C,
FUN_002CC3E0; entry 0 `chrome` = (1, 1, 1, 0.2), the class default), or −1 takes the colour wheel at
(`RimCustomX`, `RimCustomY`, −1) with alpha `RimCustomA` / 150 (`vinyl::rim_chrome_color`).

Ported: the export keys the hi_lod chrome (`colour:<template>#<map>`, texgen (0.8, 0.5, 0.5, lift 0.2), rig-lit at
255 / 128) and `more_chrome_wheel` over `__envmap__` or `__specular__` (masked, the rim's own %0 texture; the latter
`extras.mc3.maskedMap`), tagged `extras.mc3.rim`, and `davin_speed_reflector_insert` with its class defaults
(`extras.mc3.rimInsert`, replaced by the car's insert colour, `Material::set_rim_insert`); the
engine writes the carcfg's colour into them (`Material::set_rim_chrome`: (int)(c · 255) & 0xFF / 128 and the lift).
Interims: GU-127.

**Inherited pass state (traced 2026-12-13, R-13).** FUN_002B2158 / FUN_002B2418 save the states of the template's
mask (+0x2C) and the layer triple 0x70000110..0x70000118, then per pass FUN_002B1F40 replays only that pass's own
(id, value) stream (the parser FUN_002B04B0 records only the lines written), sets the microcode from the pass's byte +4
and binds the layer (FUN_002B1BA0), which always rewrites the texture, `texcombine` (byte +0x12 → state 0x2D) and the
`texgen` / `texsrc` byte (+0x11 → 0x70000118); after the passes the saved states come back. `nextpass` (0x2B16B0)
finishes the stream (FUN_002B05D8) and builds a fresh pass (FUN_002B1AF0 / FUN_002B19F8: microcode 0, layer byte +0x11
= 0, `texcombine` byte 1). So a later pass keeps the earlier passes' render states (`basecolor`, blend, …) unless it
sets them, but its microcode, `texgen passthru` / `texsrc 0` and `texcombine modulate` are the fresh pass's.

**`tex_overlay_chrome_wheel_hi_lod`** (class 0x1B, draw FUN_003BDC50): pass 1 is the hi_lod chrome of the first
layer's map (`__envmap__` / `__specular__`) through program 17, `ps2blend 0 0 As Cs` (opaque). Pass 2 names no program
and no texgen: program 1 with `lighting none`, texgen passthru, texsrc 0 → its unlit branch 0x1B6 (UVs +44 through the
texture matrix; colour = the +128 bytes · I (0.0039215) × mem 42, `ftoi0`), with the second layer's texture, the
`basecolor` the class draw set (the rim colour × 255, alpha 0x80: neither pass sets one) under `modulate` (× 128 / 255),
`blendset normal`, `colorwrite rgb`. Every vertex of its meshes has +128 = (255, 255, 255, 255), so the texture × the rim
colour byte / 255 is laid over the chrome by the texel alpha (`envmap::overlay_pass`, flags bit 18).

**`default_shiny_rim` / `_no_alpha`** (class vtable 0x62F3C0, constructor FUN_003BB298: bucket 1; draw FUN_003BB378 =
FUN_003B5F50(DAT_00618988 = 1, texture), vt+0x3C FUN_003BB2D8 = pass 1's states (FUN_002B2118) and mem 53 =
DAT_00618960 = (0.8, 0.2, 0.8, 1) (no writer in the executable), then FUN_002B2158; no colour or ambient of its own).
Program 11 (`texgen_fresnel_dc`) batch entry 0xAF tests mem 34.x: bits 0x30 → 0xD3..0x109, program 7's texgen word for
word ((u, v) = mem 53.x · clip.xy + n_c.xy through the texture matrix × Q; colour (1, 1, 1, F) × mem 42, F = min(max((n_c.w
+ 1) · mem 53.w, mem 53.y), mem 53.z)); bit 2 → 0x16D, with bit 1 clear 0x172..0x1AE: UVs +44 `itof12` through the
matrix, colour min(rig, 1) × mem 42 (no vertex colour). Pass 1 (`lighting dir`, passthru, basecolor 255, `modulate2x`)
is the rig-lit texture with its own states; pass 2 (`lighting none`, `texgen reflect` scale / slide 0.5, the second
layer's `__envmap__` / `__specular__`) the texgen. `default_shiny_rim`: basecolor 64 64 64 127 under `modulate` → mem 42
= (32.1, 64), colour 32 → the map × 32 / 128, `ps2blend Cs 0 Ad Cd`: added by pass 1's frame alpha (pass 1 `colorwrite
rgba`, normal blend, alpharef 32 GEQUAL, `failalpha rgbaonly`), folded into pass 1's blend (`envmap::shiny_add`, flags
bit 19). Pass 1's As is At exactly (alpha lane min(rig.w, 1) × mem 42.w, mem 28..30.w = 0, 31.w = 1, mem 42.w = 0x80
from basecolor alpha 255; AFAIL FB_ONLY writes RGBA where the test fails; the `rim.ppf` CLUTs peak at 0x80), so Ad = a₁
≤ 1. The GS clamps once after pass 2: min(fog(c₁)·a₁ + Cd(1 − a₁) + fog(e·k)·a₁, 1). Both passes are fogged: program
11's shared tail (0x1F0..0x214) writes F = clamp((w − mem 32.x) · mem 32.y, mem 32.z, mem 32.w) into XYZF with mem 34.x
bit 3, and the gu128_onoff `x_off` save's Jetta `default_shiny` trim (same states) sends pass 2 with TEST 0x51103,
ALPHA 0x58, ZBUF ZMSK, PRMODE 0x78 (FGE) and m34 0xF8 (pass 1: TEST 0x5110B, ALPHA 0x44, m34 0xCA). Ported 2026-12-21
(GU-127): the GEQUAL pipelines blend premultiplied (One, OneMinusSrcAlpha; scene.wgsl `gequal_out`), the fragment
sending (fog(c₁) + fog(e·k))·a₁ for this template and clamp(fog(c))·As otherwise (the normal blend unchanged), which
blends to the GS's sum exactly (`envmap::shiny_add_gs` / `shiny_add_premultiplied`). The body's `default_shiny` (the
same class and states) draws the same way since 2026-12-21: the exporter now writes its pass-1 instance list (`[3, 0]
[4, 5] [5, 32] [9, 15] [12, 1]`, the Jetta's trim TEST 0x5110B / ALPHA 0x44 / FBMSK 0 in the save) though the template
has two passes, so it resolves to `Pass::TypeBlendGequal` (also after a carpaint: its own test replaces carpaint's
ALWAYS) instead of `Pass::Default`, whose city test (GREATER 55 / 128) dropped the texels from 16 to 55 / 128 and the
failing texels' colour. `_no_alpha`: pass 1 `ps2blend 0 0 As Cs`, `colorwrite rgb`; pass 2 basecolor 255 under `modulate` → the map ×
1 laid over by its alpha × ⌊128 · F⌋ / 128, F = clamp(n_c.w + 1, 0.2, 0.8) (`ps2blend Cs Cd As Cd`; `envmap::shiny_blend`,
flags bits 19 + 20).

**`sprocket`** (the bikes; factory 0x3B4688 → 52-byte object, vtable 0x62ED38, constructor FUN_003BA6F8: bucket 3,
registers `sprocketSpeed` = 0 at +0x30; draw FUN_003BA780): the ambient re-uploaded with the constant lift 0.2, mem 53
= (0.8, 1, 1, 1) (FUN_003B5FF0), `basecolor` 0x80FFFFFF, FUN_003B5F50(1, texture), pass 1's layer byte +0x11 (object
+0x21) = 1 when `sprocketSpeed` > π / 8 else 0 (texsrc 1: program 1's second UV set), the template, then the ambient
and basecolor restored and 0x70000118 = 0. Pass 1 (program 1, `lighting dir`, `decal`, `colorwrite a`, alpharef 200
GEQUAL, `failalpha rgbaonly`, cull none) writes the texel alpha × ftoi0(byte · I · 128) / 128; pass 2 (program 6's
texgen, `texture %1` = `__envmap__` in all 14 packs, `modulate2x`, `ps2blend Cs Cd Ad Cd`, depth not written) the map
× the lifted rig × 255 / 128 by it: masked_chrome's shape, rig-lit (`extras.mc3.maskedLit`). The draw reads
`sprocketSpeed` from its variable array (param 3) at the constructor's index; nothing writes it (2026-12-21, GU-127: of
the registry lookup FUN_002B31E8's 123 call sites none outside the constructor names it, the copy at 0x64B330 is an
unreferenced duplicate, and the data holds the name only as the bikes' serialised registry entry), so pass 1 always
takes the first UV set. Every `sprocket` vertex holds +128 alpha byte 255, so pass 1's alpha is (At · 127) >> 7
(`envmap::sprocket_alpha`, `MaterialParams.mask_alpha`).

## `cpv_distort_vtx_dc` (program 15, `lit_textured`, `chrome`, `aa_trim`, `ambient_body`, …): skinned, `lighting dir`

First reading (2026-12-02, vertex loop 0x9F..0xF4): a two-bone skinned program. Per vertex, +86.xyz (itof0 × the batch
scale, header +0.x) is the position and +86.w the first bone index; the bone matrices are 4 quads at VU 768 + index
(rows 768..770, translation 771). +128 holds two weights (x, y, itof0 × 1/128) and the second bone index (z), so it is
**not a vertex colour** here either. Position and normal (+2) are blended through both bones; the colour is the same
`lighting dir` sum as program 13 (directions mem 24..26, colours / ambient mem 28..31, clamped ≤ 1 with `miniw`)
× (1, 1, 1, 1) (vf19) × mem 42. Who uploads the bone matrices (VU 768..) for car parts, and the remaining passes,
are not traced yet. Note (2026-12-02): the shader classes' draw setups (FUN_003B7AE8, FUN_003B86D8, FUN_003BEAF0, …)
upload a runtime-sized block of `UNPACK` 0x6Cnn4300 quads to VU 0x300 = 768, the per-pass GS registers as for
carpaint, so the "bone" quads at 768 + index are that block unless the index points past it. Checked 2026-12-13
(car packs' streams): the position unpack is `UNPACK` 0x69 (V3-16, no mask bit) at +86 with STMOD 0 and CL/WL 1/1,
so +86.w is the VIF's W fill, which PCSX2 (V3 unpacked with the V4 logic) makes the stream's next element: the next
vertex's X, zero under its quadword-alignment rule. +128 is the row register for all vertices (STROW (0x7F, 0x7F,
0x7F, 0 or 1), mask 0x55555555): w0 = 127 / 128, second bone 127. The first bone is then VU (768 + X) mod 1024, a
data-dependent address whose contents are runtime VU1 memory (a PCSX2 read at a car-part draw, which needs pad
input); the exported car parts are placed rigidly and match the game's layout, so the skinning is left open.

**Colour and alpha, exactly (traced 2026-12-21, GU-125; scratch vu15.dis 0xB0..0xF7).** The +128 quad is loaded into
vf30 (0xB0) only for its weights and bone index; 0xBB overwrites vf30.xyz with the three clamped dots (`maxx` 0) and
0xCB..0xCF make vf30 = mem 28 · d0 + mem 29 · d1 + mem 30 · d2 + mem 31 · 1 in all four lanes (`mulax.xyzw` …
`maddw.xyzw vf30, vf13, vf0w`). Mem 28..30.w are 0 and mem 31.w is 1 (FUN_002AE2F8's (colour, 0) / (ambient, 1)), so
S.w = 1. Then `miniw` (0xE3) clamps to ≤ 1, `mul vf31, vf31, vf19` (0xE7) multiplies by (1, 1, 1, 1) (vf19 from
`maxw.xyzw vf19, vf0, vf0w`, 0xC6), `mul vf27, vf31, vf18` (0xEB) by mem 42 (vf18, 0xDA) and `ftoi0` (0xF7) stores it:
colour = ftoi0(min(S, 1) × mem 42.rgb), alpha = ftoi0(mem 42.w). No vertex colour reaches either. The templates that
run it as their first pass (`ps2microcode cpv_distort_vtx_dc`): `ambient_body`, `ambient_emissive_brakelight`,
`ambient_emissive_taillight`, `emissive_thirdbrakelight`, `lit_textured`, `lit_textured_bike_forks`,
`lit_textured_damage`, `lit_textured_damage_noHDR`, `motion_blur`, `player_third_brakelight`. Of the 42 `va_*` models,
`ambient_body` (39), `ambient_emissive_brakelight` (20) and `lit_textured_damage_noHDR` (35) use it; no other exported
`.type` model does (the `fx/head_*` models are drawn from `shared_tex.ppf`). Their mem 42 in the traffic pass:
`ambient_body` the class's paint and fade (traffic.md "Paint and draw distance") × 128 / 255; the brake lens the
renderer's basecolor, 0x80FFFFFF after the first car's body (models.md "Material render states"), so (128, 128, 128,
128) under `modulate`: the lens texel itself under the rig, with its own alpha; `lit_textured_damage_noHDR`'s
`basecolor 255 255 255 0` (128, 128, 128, 0). Ported 2026-12-21: the exporter marks those `.type` materials
(`Model.Program15`, `extras.mc3.vu15` = mem 42 in PS2 units before the instance colour; non-body ones get their own
`#vu15` key, since `emissive_headlight` shares the shells' texture), the engine drops the vertex colour and draws
ftoi0(min(rig, 1) × tint × instance colour) through the GS modulate (scene.wgsl flags bit 2, `lighting::program15_bytes`),
and each drawn traffic car takes its own rig +0x1A0 as its instance rig (`CityTraffic::instance_rigs`). The brake
lens block drawn before the body of the first car the traffic draws sees the begin's basecolor 0x00FFFFFF instead:
mem 42 = (128, 128, 128, 0), alpha ftoi0(0) = 0 for every texel (GS (At · 0) >> 7 = 0). Ported the same day: the
exporter keys it `#vu15#prebody` (`extras.mc3.preBody`) and the engine draws that one car's copy with tint.w = 0
(`pre_body_params`), the rest as above (models.md "Material render states", GU-125).

Programs 6 (`noise_cn_lighttexgen_dc`: `chrome`, `aa_trim`, `brake_caliper`, …), 7 (`noise_cn_pointlight_dc`:
`colored_glass`, `licenseplate`, the coplight passes, …) and 8 (`noise_pointlight_dc`) have the identical vertex loop
(0x9F..0x127; 6 and 7 differ only in the branch to the pass section, 0x316 / 0x32A vs 0x30B), so the same skinning and
rig lighting; their pass sections differ (texgen, point lights), and so does program 7's texgen colour (below). Programs 9–12, 16 and 17 have different loops. Program 10
(`specular2_dc`: `car_window`, the emissive lights) is laid out like program 13 (morph stage, unskinned position,
texgen with mem 53) and colours the same way: clamp(Σ dots · mem 28..30 + mem 31, ≤ 1) × mem 42, no vertex colour. So do
9 (`skinned_fresnel`), 11 (`texgen_fresnel_dc`), 12 (`carbon_fiber_dc`), 16 (`distort_dc`) and 17 (`light_texgen_dc`):
each clamps the rig sum with `miniw` and multiplies by (1, 1, 1, 1) (vf19 from `maxw vf19, vf0, vf0w`) and mem 42.
So every named program 6–17 colours its vertices with the object rig × mem 42; none uses a vertex colour.

**Program 6's batch entry (0x06 → 0x129, traced 2026-12-07, GU-12).** It runs the morph stage (0x13B..0x15A, as
program 13), then branches on mem 34.x: bits 0x30 → the texgen loop 0x160..0x1AD; else bit 2 → 0x253 (stored UVs
+44, `itof12`, through the texture matrix, with the rig colour), bit 4 → 0x4AF (point-light falloff: distance² to
mem 0..2, inverse square root by the 0x5F3759DF constant), bit 1 → 0x206 (stored UVs, no lighting), else 0x1BD. All
end at the pass section 0x316. The texgen loop, per vertex: the normal (+2, `itof0`, × 1/128 with I) through the xy
rows of mem 20..22 gives n.xy; the position (+86) through mem 20..23 to clip; (u, v) = clip.xy × mem 53.x (`mulax`
before the `mulq`, so not divided by w) + n.xy (`maddw`); (u, v, 1) through the texture matrix mem 16..18 and × Q =
1 / w (perspective-correct STQ). The colour is the rig (normal through mem 24..26, `maxx` 0, mem 28..31, `miniw`) ×
mem 42. Unlike program 14 (clip.xy / w + n.xy) the clip term is scaled by mem 53.x, which the class's draw setup
uploads (`UNPACK` 0x6C014035):

| Class | Draw setup | mem 53 | Template texture matrix | Colour |
|---|---|---|---|---|
| `aa_trim` (0x28, vtable 0x62F1F4) | FUN_003BB620 | (0.439, 1, 1, 1) (FUN_003B5FF0) | scale 1, slide 0.5 | basecolor = `trim_color_r..b` × 255 (alpha 0x80); the ambient re-uploaded as amb + (1 − amb) × `trim_color_a` (FUN_002AE1D0) |
| `aa_chrome` (0x29, vtable 0x62F1B0) | FUN_003BBB88 | (0.2, 1, 1, 1) | scale 0.5, slide 0.5 | basecolor = `chrome_color_r..b`, the same ambient lift by `chrome_color_a` |
| `chrome` (0x10, vtable 0x62F310) | FUN_003BC570 → vt+0x3C FUN_003BC230 | (0.8, 1, 1, 1) | scale 0.5, slide 0.5 | basecolor = `chrome_color_r..b` (defaults 1), lift `chrome_color_a` (1); an instance with four arguments (+0x54) its own (r, g, b, lift); `chrome headlight` (+0x55): lift = `headlights_on` (default 0, FUN_003C2168), colour moved toward DAT_006D4C60 by it |
| `exhaust_chrome` (0x11, vtable 0x62F2B8) | FUN_003BCAE8 → FUN_003BC898 (mem 53 by FUN_003B6088) | (0.8, 1, 1, 1) | scale 0.5, slide 0.5 | basecolor = `side_exhaust_chrome_color_r..b` (defaults 0, 1, 0), lift `_a` (1); own arguments when +0x50; see below |
| `masked_chrome` (0x12, vtable 0x62F260) | FUN_003BD0C8 → FUN_003BCE08 | (0.8, 1, 1, 1) | pass 2: scale 0.5, slide 0.5 | basecolor = `chrome_color_r..b`, lift `chrome_color_a`; own arguments (six or more) when +0x40 |
| `carpaint_novinyl` (0x3E, vtable 0x62E8FC) | FUN_003B6FF0 | the registry's (CarPaintEnvScale, FresnelMin, FresnelMax, FresnelScale), defaults (0, 0.2, 0.9, 0.99) (FUN_003B6EA8) | scale 0.5, slide 0.5 | template basecolor 255 |

The registry defaults above never reach the screen on a configured car. FUN_002FC880 writes the car's colours every
frame into the slots the pack's model object (pack root +0x08) already holds: +0x7C..+0x82 `trim_color_r..a` (0.9 each,
FUN_002F7C98; alpha = the lift, stored as 0: `sw zero` at 0x2F7D04, GU-171 as corrected 2026-12-21), +0x84..+0x8A `chrome_color_r..a` (`ChromeColor`, FUN_002F7F00) and +0x8C..+0x92
`side_exhaust_chrome_color_r..a` (`ExhaustChromeColor`, FUN_002F7E10). Both index `chromecolors`, whose first entry is
(1, 1, 1, 0.2), so stock chrome has lift 0.2. Instances with their own arguments keep them.

Every car pack holds the defaults (`trim_color` (1, 1, 1, 1), `CarPaintEnvScale` 0); with the car's written trim colour
`aa_trim` is the paint map × the rig (no lift) × 229 / 128 at (s, t) = 0.439 · clip.xy + n.xy + 0.5, and `carpaint_novinyl`'s first
pass the paint map × the rig × 255 / 128 at 0.5 · n.xy + 0.5. Its pass 2 (program 7, `lighting none`, the same texgen,
`texture %1` = the second pass layer's `__envmap__` in all 24 packs with the class, `modulate2x`, basecolor 255,
`blendset normal`) lays the map × 255 / 128 over pass 1 by its alpha × ⌊128 · F⌋ / 128, F = clamp((n_c.w + 1) ·
FresnelScale, FresnelMin, FresnelMax) = clamp((n_c.w + 1) · 0.99, 0.2, 0.9) (mem 53 unhalved, FUN_003B6FF0 →
FUN_003B5FF0; defaults FUN_003B6EA8). Ported 2026-12-20 (`RigPasses::PaintFresnel`, GU-12).

`default_shiny` is built on the rims' `default_shiny_rim` class (0x62F3C0, FUN_003B3800 at 0x3B3E3C), so its pass 2 is
that class's "add" pass (below, the rims). `rubber` (class 0x62F520, draw FUN_003B81B0: mem 53 = (0, 0.8, 1, 1)) lays
the second layer's `__specular__` × 63 / 128 (basecolor 127 under `modulate`) over pass 1 by its alpha × ⌊128 ·
clamp(n_c.w + 1, 0.8, 1)⌋ / 128. `colored_glass` (class 0x62F838, setup FUN_003B73B8) uploads mem 53 = DAT_00618970 =
(0.9, 0.123, 1, 1.5); its pass 2, a fresh `modulate` pass with its own neutral basecolor 255, lays the second layer's
`__envmap__` × 1 at 0.5 · (0.9 · clip.xy + n_c.xy) + 0.5 by its alpha × ⌊128 · clamp((n_c.w + 1) · 1.5, 0.123, 1)⌋ /
128, normal-blended (`failalpha rgbonly`: a failed test still writes the colour). Ported 2026-12-20, GU-172.

The emissive lights (`emissive_headlight` 0x62E758, `_brakelight` 0x62E808, `_taillight` and `player_taillight`
0x62E8B8, `_reverselight` 0x62E860) are one pass of program 10 over (lens, `__envmap__`). Their setups (FUN_003C2200,
FUN_003C15F0, FUN_003C0980, FUN_003C0FA0) upload mem 52 = (127, 127, 127, 255), mem 53 = DAT_00618960 = (0.8, 0.2,
0.8, 1) and texture 1's registers (ALPHA 0x44, FRAME with the alpha byte masked) but no mem 40. Each writes `basecolor`
from registry switches (`headlights_on`, `tlights_on` + `blights_on`, `taillight_lights_on`, `reverselight_lights_on`).
All are 0 in the packs (off), and the car update writes the car's levels into them each frame ("The car's light
levels" below). Off: headlight white with alpha 0 (only
the map's pass shows), brake and reverse light grey 127, taillight neutral. `emissive_thirdbrakelight` (0x62E7B0,
setup FUN_003C1E28: grey 127 by `thirdbrake_on`, mem 53 = DAT_00618960) is two passes, program 15 then program 7 over
the second layer's `__envmap__` with basecolor 255 under `modulate`, normal blend: `default_shiny_rim_no_alpha`'s
pass. Ported 2026-12-20 (GU-172). With no mem 40 of their own and bucket 0 of pass 0x100, the program-10 lights
draw by the last upload, as carbon fibre does (`carbon_fiber_dc` above): pass 2 (0x39A) only when that x has bit 0,
so x = 3 lays the map and x = 2 / 0 draw the lens alone. Ported 2026-12-21 (GU-126: `envmap::specular2_pass2`, their
texgen.z set by `Renderer::set_car_mem40`).

**The car's light levels (GU-172, traced and ported 2026-12-21).** The body model's record holds a table of s16
parameter indices at +0x2C (−1 when the pack has no such parameter). The car update FUN_002FC880 writes the registry
copy at draw object +0x2C through it, so no code names the parameters. The indices were read from the live table of the
Buy Vehicles save:

| Index | Parameter | Value written | Setter |
|---|---|---|---|
| +0x00, +0x08 | `tlights_on`, `taillight_lights_on` | the lights level +0x1C4 | FUN_002F77B0 (0x2FCCD4) |
| +0x02, +0x04, +0x0C | `blights_on`, `thirdbrake_on`, `coloredglass_brakelightval` | the brake level +0x148 | FUN_002F7758 (0x2FCA44) |
| +0x06, +0x0A | `headlights_on`, `coloredglass_headlightval` | max(+0x1C4, the high-beam level +0x144) | FUN_002F77F0 (0x2FCCC0) |
| +0x0E | `reverselight_lights_on` | the reverse level +0x14C | FUN_002F7730 (0x2FCA58) |
| +0x10..+0x14 | `coplights1_on`, `coplights2_on`, `coplightbar_on` | the cop lights' switch, lights +0x34 | FUN_002F7660 (0x2FC9E8) |
| +0x16 | `coplightbaridx` | lights +0x30 | FUN_002F7708 |
| +0x92 / +0x94 | `CoplightRFlasher` / `CoplightLFlasher` | lights +0x3C / +0x38 | FUN_002F76E0 / FUN_002F76B8 |
| +0x3C..+0x42 | `shadowR..A` | shadows.md "Car drop shadow" | FUN_002F7B20 |

(Inference: the Scion has no cop parameters, so the +0x10..+0x16 and +0x92 / +0x94 names follow the order of the name
block at 0x64B0xx..0x64B330 and the lights object's own use of the levels.) The headlight colour DAT_006D4C60 is a copy
of DAT_006D4C50 (0.8, 0.8, 1, 1) for a car with xenon headlights (customisation +0x11ED), else DAT_006D4C40 (1, 0.95,
0.8, 1) (0x2FCCDC..0x2FCD08).

Each class setup lerps the rig ambient toward 1 by a lift (FUN_002AE1D0) and writes `basecolor`. Greys are
(int)((f · 0.5 + 0.5) · 255) with alpha 0x80:

| Class | Lift f | `basecolor` |
|---|---|---|
| `emissive_headlight` (FUN_003C2200) | h = `headlights_on` | lerp((1, 1, 1, 0), DAT_006D4C60, h) · 255, alpha (a · 255 + 1) >> 1 |
| `emissive_brakelight` (FUN_003C15F0) | 0.5 · `tlights_on` + 0.5 · `blights_on` | grey f |
| `emissive_taillight` (FUN_003C0980) | 0.5 · `taillight_lights_on` | 0x80FFFFFF |
| `emissive_reverselight` (FUN_003C0FA0) | `reverselight_lights_on` | grey f |
| `emissive_thirdbrakelight` (FUN_003C1E28) | 0.5 · `thirdbrake_on` | grey f |
| `emissive_coplight_pass1` (FUN_003C2AF0) | `coplights1_on`, or the flasher of its side (+0x30: `left` 1, `right` 0) | grey f |
| `emissive_coplight_pass2` (FUN_003C2ED8) | `coplights2_on` | grey f |
| `colored_glass` (FUN_003B73B8), mode 1 / 2 | 0.5 · head / 0.5 · head + 0.5 · brake | its own colour |
| `chrome headlight` (FUN_003BC230) | `headlights_on` | its own colour moved toward DAT_006D4C60 by h |

The factory FUN_003B3800 gives `player_taillight`, `player_brakelight`, `player_reverselight` and
`player_third_brakelight` the `emissive_*` classes, so their unlit greys are 127 too (the port drew 51 of them at 255).
The cop lenses' second passes are `colored_glass`'s (mem 53 = DAT_00618970) and the third brake light's (DAT_00618960).
`emissive_coplightbar` (FUN_003C32D0) is in no exported pack and is not ported. Ported: `Model.Lights` →
`extras.mc3.light` → `mc3_assets::LightLens::state`, `glow::CarLights::levels`, `Renderer::set_car_lights` (unit test
`light_lenses_follow_the_class_setups`). Not compared with the PS2 with the lights on; off, see customisation.md "The
garage against the software frame".

**`colored_glass`'s first-pass test (2026-12-21).** Pass 1 sets no `alphafunc`, so it draws under the car's ALWAYS: the
Buy Vehicles save sends TEST 0x51103, ALPHA 0x44, FBMSK 0xFF000000 and mem 42 = (5, 5, 5, 50) for the Scion's lens, and
0x533FB (GEQUAL 63, AFAIL RGB_ONLY) for pass 2. The exporter wrote no state list for two-pass templates, so the port
tested the lens against its default 55 / 128 and dropped it wherever the map added too little alpha. `colored_glass`,
`rubber`, the third brake light and the cop lenses now carry their pass-1 lists.

**Program 7's texgen (0x160..0x1B4, traced 2026-12-13, R-13).** Program 7 (`noise_cn_pointlight_dc`) tests the
`texgen` bits 0x30 first (0x15B), as program 6 does, so whatever the `lighting` state the loop runs: the UVs as program
6's, but the colour is vf13 = (1, 1, 1, F) (`maxw.xyz vf13, vf0, vf0w`) × mem 42 (`mul vf16, vf16, vf11`), F = min(max((n_c.w
+ 1) · mem 53.w, mem 53.y), mem 53.z) (`addz.w`, `mulw.w`, `maxy.w`, `miniz.w`; n_c.w the normal through the clip
matrix's w row). No rig term. The `lighting none` texgen passes that use it: `carpaint_novinyl`, `colored_glass`,
`default_shiny`, `rubber`, the coplight / third-brakelight passes and `train.shadert` pass 2; `masked_chrome`'s pass
2 (`lighting dir`) too. `lighting::texgen7_colour`.

The chrome classes (R-11, traced 2026-12-13; the template factory FUN_003B3A10.. maps each `.shadert` name to its
class vtable): each class draw restores the ambient (FUN_002AE1D0 with the saved +0x44) and basecolor 0x80FFFFFF
after the template's passes, and first calls FUN_003B5F50(DAT_00618988, texture), which sets the layer's
texture-matrix `scales` / `scalet` to 1 × (0.35 + 0.65 · (fov − 25) / 40), fov the camera's vertical FOV (GU-173;
this note earlier read it as a texture LOD). `chrome` / `aa_chrome` /
`exhaust_chrome` bind `__envmap__` or `__specular__` as %0; the packs register every chrome class's registry default,
and every `chrome headlight` pack has `headlights_on` 0. `__specular__` (FUN_003B5214: `specular`, 64 × 64, 32-bit,
the texture manager's create FUN_002B9CC8 as the map) is redrawn in pass 0x100 (FUN_00562D60 → FUN_003B53A8, after the
map's pass-8 rebuild): the orthographic camera (−1..1, view negated), FBMSK(1, 1), preset 0xE (overwrite), the map
as a sprite FUN_0052AFB0(0, 0, 64, 64, 0, 0, 256, 256) with RGBAQ 0x80FFFFFF halved in RGB (0x7F): the map reduced,
× 127 / 128 in RGB. Ported (`CarDefinition.ChromeSetup`, `extras.mc3.texgen`, the engine's flags bits 10 / 11 and
`Renderer::draw_env_map`'s second pass).

## `skinned_fresnel` (program 9) and the rider shader classes (traced 2026-12-21, F-19)

**Program 9's skinned entry** (MSCAL 8 → 0x4F, loop 0x75..0xBB; the riders' chains) never tests mem 34.x and never
reads the stored UVs (+44). Per vertex: the position (+86, × the header scale) through three bones, w0 = +128.x / 128
on the +86.w bone, w1 = +128.y / 128 on the +128.z bone, w2 = 1 − w0 − w1 on the +128.w bone (as program 1); the
normal (+2 bytes) through the +86.w bone's rotation only (the upper ops read the rows loaded at 0x80..0x82 before the
0x87..0x89 loads land), n = that / 128; S = Σ_k max(0, n · mem 24+k) · mem 28+k + mem 31, min(S, 1) (`miniw`) ×
(1, 1, 1, 1) (vf19); n_c = the clip matrix mem 20..22 · n (x, y, w); F = min(max((n_c.w + 1) · mem 53.w, mem 53.y),
mem 53.z) (`addz.w`, `mulw.w`, `maxy.w`, `miniz.w`); colour ftoi0((1, 1, 1, F) × mem 42 × min(S, 1)); (u, v) = mem
53.x · clip.xy (before the divide) + n_c.xy through the texture matrix mem 16..18, × Q. So every program-9 pass is
reflection-mapped and rig-lit whatever its `lighting` and `texgen` lines say. The pass section 0x1FD.. clips and
kicks once (0x35E). The unskinned entry 0x06 → 0xBF.. (mem 34 bits 0x30: 0xD0..0x107, the texgen with I = 0.2 and the
+128 colour bytes / 255 × mem 42) is not used by the riders.

**The rider shader classes.** Each rider shader instance (`rider.ppf`, RiderModel) carries its class id at +4 (low 7
bits), its first layer at +0x08 (state stream; texture array +0x10, count byte +0x20; LOD byte +0x0D) and its second
at +0x24 (→ layer: state stream +0, texture array +8, count byte +0x18, LOD byte +5; as the cars'). Every rider layer's
LOD byte is 3, so both passes always draw (FUN_002B26E8 draws a layer when the LOD ≤ its byte). The class's vt+0x1C
sets the id; the classes (vtables 0x62EDF0..0x62F108) and their draws (vt+0x28), each called per batch before the
batch's passes (FUN_002B26E8 walks the layers and draws the batch for each):

| Id | Template | Draw | mem 53 (FUN_003B5FF0) | Pass-2 basecolor override (FUN_003BF330 finds the stream's state 8) |
|---|---|---|---|---|
| 0x31 | `rider_skin` | FUN_003BF3D0 | (0, 0, 0.8, 0.7) | record +0x10..+0x1C (rgb × 255, alpha ((a · 255) & 0xFF + 1) >> 1) |
| 0x32 | `rider_leathers` | FUN_003BF728 | (0.2, 0, 1, 1) | record +0x20..+0x2C |
| 0x33 | `rider_cloth` | FUN_003BFB28 | (0, 0, record +0x4C, 1) | record +0x40..+0x48 with alpha 0x80, but the pass has no state 8, so none |
| 0x34 | `rider_visor_astronaut`, `_mirrored` | FUN_003C0128 | (0.8, 0.5, 0.9, 2) | none; GS colour DAT_70000080 = record +0x70..+0x7C (alpha halved) |
| 0x35 | `rider_visor_normal` | FUN_003C0350 | (0.8, 0.8, 1, 1.3) | none; GS colour = record +0x70..+0x7C |
| 0x36 | `rider_chrome` | FUN_003C0578 | (0.8, 1, 1, 1) (FUN_003B6088) | none; GS colour = the car's body chrome colour (car +0x1300, `ChromeColor`) rgb with alpha 0x80; the rig ambient raised to amb + (1 − amb) · its alpha for the draw |
| 0x37 | `rider_helmet_shiny` | FUN_003C0800 | (0.8, 0.275, 0.725, 1) | none |
| 0x38 | `rider_vinyl_jacket` | FUN_003BF930 | (0, 0, 1, 1) | record +0x60..+0x6C |
| 0x39 | `rider_hair` | FUN_003BF5C8 | (0, 0, 0.8, 0.7) | none (the instance's own %2..%4) |
| 0x3B | `rider_cloth_detailmap` | FUN_003BFF50 → FUN_003BFE70 | none | (255, 255, 255, ((p · 255) & 0xFF + 1) >> 1), p = record +0x98 when byte +0xB0 is set, else 0; the second layer's texture = `fx_rider_detailmap_<record +0x9C>` (the constructor FUN_003BFD80 looks up `fx_rider_detailmap_%d`, 0..2) |
| 0x3C | (no shipped rider instance) | FUN_003C0040 | none | as 0x3B from record +0xA8 / +0xAC / byte +0xB1 |

`rider_helmet_matte` and `rider_reflective` are the base class (id 1, draw FUN_002B26E8 alone): no mem 53 of their own,
so a program-9 pass of theirs takes the mem 53 the batch drawn before it uploaded (every shipped `helmet_matte` batch
follows a `leathers`, `skin` or `cloth` batch in the table: riders 24 / 25 after leathers, 33 / 35 after skin, 34
after cloth). The record is the rider's 0xC0-byte `decal.pck` record (root +0x40, index the profile +0x1214), copied
by the rider draw FUN_002E97A8 to DAT_006D4C70.. (+0x10 → DAT_006D4C70, …); with DAT_00616264 set it reads a 0xF0-byte
table (DAT_0061625C) instead, not traced. Each program-9 class draw first calls FUN_003B5F50(lod, the layer's
texture-matrix record, layer +0x14): it sets the record's `scales` and `scalet` parameters (+4, +0xC; their +0x10 value,
type byte +0x14 = 0) to lod · (0.35 + 0.65 · (fov − 25) / 40), fov the view's angle DAT_0070E50C +0x19C in degrees, and
rebuilds the matrix (FUN_002AF178) with the template's slides (0.5): the reflection's scale follows the field of view
(1 × lod at 65°). The lods: `skin` record +0x58, `leathers` +0x54, `vinyl_jacket` +0xB4, `cloth` +0x5C (FUN_002E97A8
copies them to DAT_00618990 / 94 / 9C / B8), `hair` 1.2, `helmet_shiny` and `visor_normal` 1; `rider_chrome` and
`visor_astronaut` / `_mirrored` call it with 1 on their first layer (instance +0x1C). The base class makes no call, so
its passes keep the templates' constant `scales 0.5`. `cloth_detailmap` (FUN_003BFE70) writes its second layer's
`scales` / `scalet` from record +0x90 / +0x94 (no slides: about the centre) and binds the instance's detail texture
record +0x9C (an int, an index into instance +0x34; every shipped one 0, `fx_rider_detailmap_0`). The shared textures are registered by name by the library constructor FUN_003B5700
(FUN_002B66A0(`fx_rider_skin_specular`, …): `texture/fx_rider_skin_specular.tex`, `_hair_specular`, `_vinyl_dot`,
`_detailmap_0..2`).

The second layers' textures (each instance, every shipped rider): `skin` `fx_rider_skin_specular` (some
`__specular__` or `fx_rider_vinyl_dot`), `cloth` and `vinyl_jacket` `fx_rider_skin_specular`, `hair`
`fx_rider_hair_specular`, `leathers` `fx_rider_vinyl_dot`, `helmet_shiny` and `visor_normal` `__envmap__`,
`helmet_matte` `__specular__`, `cloth_detailmap` `fx_rider_detailmap_0`. `rider_chrome` and `visor_astronaut` bind
`__envmap__` as their only texture, `visor_mirrored` a slot texture.

The compiled streams (state id byte, low 6 bits; a set top bit pair means a 4-byte value, else 1 byte; 0xFF ends):
1 lighting, 9 the colour mask (0x0F rgba, 0x07 rgb), 3 the GS ALPHA word (0x0A: Cs, overwrite; 0x44: (Cs − Cd)·As +
Cd; 0x58: Cs·Ad + Cd; 0x68 with FIX 0x7F: Cs·127/128 + Cd; 0x49: Cd·As + Cd), 8 the basecolor as RGBA bytes with the
alpha already halved (template 255 → 0x80, 64 → 0x20), 0 the cull, 4 / 5 the texture source and alpha test. Pass 2
blends: `skin`, `cloth`, `helmet_shiny`, `helmet_matte`, `visor_normal` 0x44; `leathers`, `vinyl_jacket` 0x58;
`hair` 0x68 rgb only; `cloth_detailmap` 0x49 rgb only (program 1, the model UVs at `scales` %2 / %3).

**Port (2026-12-21).** RiderModel reads each instance's class, both passes' state 8 and state 3 and the second layer's
texture; RiderGltf writes them as `extras.mc3` `riderClass`, `prevClass` (the class of the batch before the material's
first, for the base class's inherited mem 53), `base1` / `base2`, `blend1` / `blend2`, `secondSlot` and `second` (the
shared `fx_rider_*` texture embedded from `texture/<name>.tex`, or a slot texture; nothing for `__envmap__` /
`__specular__`). The engine (`mc3_render::rider::shade`) resolves each class draw from the rider record
(`packclip::read_rider_record`) and the car's body chrome colour, and scene.wgsl folds both passes into one fragment
(flags bit 27, `rider_fold`): the CPU skinning writes min(S, 1) (`rider_chrome`'s ambient lifted), the material holds
pass 1's mem 42, mem 53, pass 2's mem 42 and the scale (× the view's field-of-view factor, `Frame::fov`). Each material
draws in the opaque pass when its first pass overwrites, `visor_normal` in the translucent pass with both blends
composited. Cutscene race starters draw the same way with their own `decal.pck` record (FUN_0046ACE0's rider branch; the record's
+0x80 is `rider_chrome`'s colour in place of a car's; cutscenes.md, GU-174).

**Starter cloth (GU-127, 2026-12-21).** Of slots 56 through 69, only class 0x33 lacks
state 8 on the shipped starter models (12 materials, both passes). The PS2 basecolor lines
are comments. The scene reset (0x24A9F0) supplies neutral state 14, but pedestrian
begin FUN_00466598 writes 0x00FFFFFF to state 8 (0x4666BC..D0). Both cloth passes
therefore see white with zero alpha when opening the pedestrian draw. The second
pass contributes no reflection there. Cloth calls FUN_002B26E8 at 0x3BFC54 and
restores 0x80FFFFFF at 0x3BFC74. Skin, leathers and hair restore the same word
at 0x3BF53C, 0x3BF890 and 0x3BF688. Later cloth gets full alpha.
`rider::starter_entry` splits only the leading cloth primitive (57, 61, 62, 68).
Slots 61 and 62 also use that material later. The asset test walks every primitive
of all 14 starters. This models the dedicated starter opening the pass. A different
preceding cast member that changes state 8 would require tracking draw order.

## `distort_dc` (program 16, `distort.shadert`: Stealth's cloaked car body; traced 2026-12-08)

- The batch entry (0x06 → 0x27) runs the morph stage (0x27..0x58, as program 13), then on mem 34.x bits 0x30 the
  texgen loop 0x5E..0xCB (pipelined body 0x93..0xC1); otherwise 0xCC.
- Per vertex: the position (+86) through mem 20..23 to clip; the normal (+2, `itof0`, × 1/128) through mem 24..26,
  clamped at 0, then mem 28..31, `miniw`, × mem 42 for the colour (as every named program); the normal through the
  xy / w rows of mem 20..22 gives n.xy.
- The GIF packet's STQ: (u, v) = clip.xy / clip.w + mem 51.x · n.xy, then (4 u, −4 v, 1) through the texture
  matrix mem 16..18 and × Q. So the texture is sampled at the vertex's own screen position pushed along its normal:
  the refraction look over the frame-buffer copy the car draw makes (abilities.md, Stealth). The ×4 undoes the
  clip matrix's guard band (traced 2026-12-21, GU-103): the camera bind FUN_0052E1C0 uploads mem 4..7 (one UNPACK of 8
  quads to mem 0) as the view-projection with its x and y columns × camera +0x198 = 0.25 (FUN_00242B08 with
  diag(+0x198, +0x198, 1, 1); the constructor sets +0x194 = 4, +0x198 = 0.25 at 0x530E6C..0x530E74), and mem 20..23 =
  mem 4..7 × the model, so clip.xy / w is −0.25..0.25 over the screen and (4u, −4v) through the 0.5 / 0.5 template
  matrix is 0..1: the screen lands on the 256 × 256 copy once (`mc3_render::distort_copy_st`, in the port's clip
  space without the guard band: 0.5 · (u, −v) + 0.5). The same quarter is in n_c.xy and in the second set.
- A second set, clip.xy · mem 53.x + n.xy through the same matrix and × Q, is written back to the batch's vertex
  memory (+127 / +128) for the pass section (not traced), with a fog / alpha term from mem 53.y..w as program 13.
- Mem 51: the car draw FUN_002FD818's cloak branch uploads (DAT_00616320, 0, 0, 0) to it (`UNPACK` 0x6C014033);
  DAT_00616320 is −0.045 in the image, with no writer found by an immediate-offset scan (its neighbours 0.35 and
  the window colour cap 0x616324 = 0.61).
- Passes (0x10E.., state mem 41.w, reset to 0 per batch at 0xDF): state 0 kicks the batch with the distortion STQ
  under the EE's pass-0 GS state, then (0x387..0x3D2) a 2-quad A+D packet of mem 768..771, the batch again (same
  STQ), the A+D packet of 772..775, copies the second coordinate set (+128) into the packet's STQ and goes to state
  1; state 1 (0x3D4) kicks the batch, the A+D packet of 776..779, then rewrites each vertex's STQ from +44 / +128
  (a third set) and its colour to mem 42 × (1, 1, 1, +44.w · +44.z) and goes to state 2, which kicks the batch and
  ends. As in program 13: the 772..775 pass takes the model UVs (+128.xy, `itof12` × Q from +44) and the
  776..779 pass the second set (+128.zw: mem 53.x · clip.xy + n_c.xy through the texture matrix × Q) with alpha =
  the Fresnel term +44.w = clamp((n_c.w + 1) · mem 53.w, mem 53.y, mem 53.z) × the mem 792 entry's `.z` (+44.z, 1 from
  every writer). So up to four draws of the same triangles: two with the distortion coordinates, one with the second set and
  one with the third and a flat colour; the EE-supplied GS registers decide each one's texture, blend and tests.
- EE side: the `distort` class (ID 0x3D, vtable 0x62E588, `Shader_FixupLayered`). Its setup +0x24 FUN_003C3878
  registers `DistortEnvScale` 0, `DistortFresnelMin` 0.2, `DistortFresnelMax` 0.9, `DistortFresnelScale` 0.99 (the
  carpaint defaults); its draw setup +0x3C FUN_003C3A60 is carpaint's: per texture the TEX0 / TEX1 / CLAMP /
  MIPTBP1 quads, twelve uploaded to mem 768..779. So the passes differ only in the texture; the blend and tests
  are the shader's for all of them.
- Its material draw vt+0x28 FUN_003C39C0 calls the setup with a fourth argument 0, which first sets render state 8
  (basecolor, DAT_70000080) to 0x80FFFFFF, then replays the template's stream (FUN_002B2118 → FUN_002B1F40) and
  flushes (FUN_002AD1D8). `distort.shadert`'s one pass sets `lighting dir`, `depthfunc closerequal` (2: FUN_002AFFE0's
  list never 0, always 1, closerequal 2, closer 3), `blendset normal`, `colorwrite rgba` and `alphafunc always`, and
  no basecolor or depthwrite: so every `distort` draw has base colour 0x80FFFFFF, normal blend and ZTST GEQUAL
  whatever its caller set, and the caller's depthwrite (traced 2026-12-21, GU-162).
- GU-103, cloak fog. Program 16 loads vi4 from mem 34.x at 0x33. The ordinary path jumps from
  0xCA to 0xDD. At 0xE0..0xE3 it masks bit 3 and skips to 0x10E when clear. Otherwise 0xE7..0x10D
  reads mem 32, clamps (clip w minus x) times y to z..w and packs the F component. State 2 feeds
  both that bit and PRMODE FGE (0x2AD474, 0x2AD488). The cloak branch (+0x281 at 0x2FE74C)
  restores defaults after the copy at 0x2FE88C. FUN_002A4EF0 copies 21 words from 0x615D10 to
  0x70000060, so 0x615D18 (zero) becomes 0x70000068. The override through 0x2FEE80 uses
  `distort` with no fogblend write. The extra texture packets reuse the vertices. The cloak stays
  unfogged. This conclusion concerns the car override, not the immediate-mode bolts.
- The car pack's instance (vehicle model object +0x386C, every car the same layout) has three textures: 0
  `__metalflake__`, 1 an inline texture object of the pack, 2 `__envmap__`. The name resolver FUN_003B5C50 maps
  `__metalflake__` to DAT_00616220, a 256 × 256 32-bit render texture the texture manager creates as `paint`
  (FUN_002CD0E0). The cloak branch of the car draw brackets its viewport copy with that texture's vt+0x70 / +0x74,
  so pass 0 and the 768..771 pass sample the screen copy at the distortion coordinates, the 772..775 pass the
  pack texture at the second set and the 776..779 pass the city's environment map with the flat colour.
- The texture class (vtable 0x6271F8, made by the texture manager's create FUN_002B9070; type 3 is a w × h
  render texture) has vt+0x70 FUN_002B9670, which points the GS FRAME at the texture's own buffer (FUN_002B9580
  with its TBP / width / PSM) and sizes the target (FUN_0052A7E8), and vt+0x74 FUN_002B9708, which restores the
  back buffer. So the cloak's sprite (FUN_0052AFB0: the viewport DAT_0070E50C +0x16C..+0x178 as texture
  coordinates of the frame bound by FUN_001C9230(DAT_0061462C), drawn over 0..256) lands in `__metalflake__`.
- Mem 53 in the cloak: FUN_003B5FF0(sp + 144) with (0.4, 0, 0.2, 1) (0x2FE758..0x2FE794), in place of the
  `Distort*` parameters: the second set's clip-space scale 0.4 and the Fresnel clamp [0, 0.2] with scale 1. The draw
  setup FUN_003C3A60 with its fourth argument 0 uploads no mem 53 (only the twelve texture quads), so it stays in VU1
  memory for the rider's `rider_stealth.shadert` (class 1, which uploads none either; abilities.md, Stealth).
- The guard band is not specific to this program: every texgen sees the same quarter ("The guard band in the
  texgens" below, GU-180).
- The pack's texture 1 is a texture reference of type 0, an image in the pack (manager 4: vtable 0x627280, name
  pointer +0x78): `noalpha`, the 8 × 8 white mask with alpha 0 (car-definition.md), in every car pack. Under
  modulate2x and the normal blend (Cs − Cd)·As + Cd its pass leaves the colour unchanged.

## `city_reflect_ci` (program 14): `texgen reflect`

- The batch entry (0x06 → 0x104) branches on mem 34.x: bits 0x30 set run the reflect loop at 0x115..0x166; otherwise
  bit 2 → 0x213, bit 4 → 0x451, bit 1 → 0x1C6, else 0x176 (stored UVs at +50, `itof12`, through the texture
  matrix, as program 0).
- Reflect loop, per vertex: the normal (+2, `itof0`, × 1/128 with I) goes through the xy rows of mem 20..22 (the
  model → clip matrix the entry at 0x0C builds from 4..7 × 12..15, without the w row), giving n.xy; the position
  (+98 × the batch scale) goes through mem 20..23 to clip; (u, v) = clip.xy / clip.w (`mulq`, then `mulai` with
  I = 1) + n.xy (`maddw`). (u, v, 1) goes through the texture matrix at mem 16..18 and × Q = 1 / w, so the GS
  interpolates it perspective-correct. The colour is the colour-table entry (896 + W) × mem 42, as in program 0.
- With `city_specular`'s `scales / scalet 0.75` and `slides / slidet 0.5` the matrix (FUN_002AF440) is
  s = 0.75 u + 0.5, t = 0.75 v + 0.5: a scale with its slide set skips the centring (+0.5 − 0.5 · scale).

## The guard band in the texgens (traced 2026-12-21, GU-180)

Every formula in this file of the form `k · clip.xy + n_c.xy` (or `clip.xy / w + n.xy`) is in the PS2's clip space,
which carries the camera's ×4 guard band: the camera bind FUN_0052E1C0 uploads mem 4..7 = the view-projection × diag(
camera +0x198, +0x198, 1, 1), +0x198 = 0.25 from the camera constructor (0x530E74; the other +0x198 stores in
0x51xxxx..0x52xxxx are the camera controllers' tuning fields, camera.md, not DAT_0070E50C), and the viewport mem 8 / 9
four times the screen (read live for program 21 above). Each program's entry 0x0C..0x21 builds mem 20..23 = mem 4..7
× the model rows 12..15 with no other factor, and its texgen loop reads clip from mem 20..23 and n_c.xy from the xy
rows of mem 20..22, so both are a quarter of an unscaled clip space; n_c.w (the Fresnel term) is not. Nothing undoes
it outside `distort_dc`: the `loi` constants of programs 6, 7, 9..14, 17 are only 16 (the viewport z), 1/128 (the
normal), 1/255, 127.5, 0.5, 0.2 / 1 (the clip-term scale), −1 / 1 and 0x5F3759DF (point lights); only program 16 has
±4 (`vudis.py dis … N`, 2026-12-21). mem 53.x scales only the clip term against the normal term, which keeps their ratio
in both spaces, so no mem 53 value can compensate. The texture matrix mem 16..19 is uploaded by FUN_002AE128 as
FUN_002AF440 / FUN_002AF178 build it (identity × `scales` / `scalet`, the `slides`, and the rotation), with no factor
of 4; FUN_003B5F50's lod · (0.35 + 0.65 · (fov − 25) / 40) is 0.59..0.92 in the chase views. So the PS2's texgen
coordinate is scale · 0.25 · (k · clip.xy + n_c.xy) + slide in an unscaled clip space. Per program:

| Program | Texgen loop | Clip / normal from | Compensation | Port (scene.wgsl) |
|---|---|---|---|---|
| 6 `noise_cn_lighttexgen_dc` | 0x160..0x1AD: mem 53.x · clip.xy + n_c.xy | mem 20..23 / 20..22 | none | chrome, `aa_trim`, `aa_chrome`, `exhaust_chrome`, `sprocket` (flags bit 5, `texgen_scale`) |
| 7 `noise_cn_pointlight_dc` | 0x160..0x1B4, program 6's UVs | the same | none | `masked_chrome` pass 2, `carpaint_novinyl`, `colored_glass`, `rubber`, third brake, `train` pass 2 |
| 9 `skinned_fresnel` | 0x75..0xBB: mem 53.x · clip.xy + n_c.xy | the same | none | the rider classes (bit 27), the stealth rider |
| 10 `specular2_dc` | 0x89..0xE9: mem 53.x · clip.xy + n_c.xy | the same | none | `car_window`, the emissive lights |
| 11 `texgen_fresnel_dc` | 0xD3..0x109, program 7's | the same | none | `default_shiny(_rim)(_no_alpha)` |
| 12 `carbon_fiber_dc` | 0x89..0xED: 0.2 / mem 53.x · clip.xy + n_c.xy | the same | none | carbon fibre passes 2 and 3 |
| 13 `carpaint_3pass_dc` | 0xA5..0xD9: 0.2 / EnvScale · clip.xy + n_c.xy | the same | none | carpaint passes 1 and 3 |
| 14 `city_reflect_ci` | 0x115..0x166: clip.xy / w + n.xy | the same | none | city `texgen reflect` (`reflect_uv`) |
| 16 `distort_dc` | 0x5E..0xCB: (4u, −4v) | the same | ×4 on the first set only | the cloak (GU-103); its second set has none |
| 17 `light_texgen_dc` | 0xD3..0x111, program 6's | the same | none | the rims' chrome |

Ported: `scene_vertex` keeps the texgen inputs (`clip_xy`, `clip_n.xy`) in the PS2's space (× `GUARD_BAND` = 0.25),
so every texgen there is its program's own formula; `vs_cloak` takes the ×4 as the program does.

## The frame's Z buffer (traced 2026-12-21, GU-181)

- **Allocation.** The display set-up FUN_00527C38(512, 448, 0x20, 0x10, 0) asks for a 32-bit draw buffer and 16 Z
  bits: DAT_0070FADC = 0x10 and DAT_0070E5C0 = 65535.0 (0x477FFF00; 0x4B7FFF00 for 24 bits, 0x4F7FFF00 for 32).
  FUN_00527E38 lays out GS memory in pages: the display buffer, the draw buffer (8 × 14 pages at 32 bits), then the Z
  buffer at DAT_0070E5EC (8 × 7 pages at 16 bits).
- **Register.** FUN_0052A8A8(0, 0, ..) binds the frame and builds ZBUF (DAT_006F4888) from ZBP = DAT_0070E5EC and a
  PSM chosen by the Z depth: 0x3A (PSMZ16S) beside a 32-bit draw buffer, 0x32 (PSMZ16) beside a 16-bit one, 0x31 /
  0x30 for 24 / 32 bits. A render target passed as the second argument uses its own format instead.
- **Test and write.** The state flush FUN_002AD1D8 always sends TEST with ZTE = 1 (bit 16) and ZTST = state 0x78
  << 17. The game uses 1 (ALWAYS) and 2 (GEQUAL). ZBUF goes out with ZMSK = 1 when state 0x7C (z write) is 0. No
  draw has a depth bias: FUN_0052FA68 adds 16 × its argument to the viewport's depth offset, and all five of its
  callers pass 0.0. FUN_001D9558 and FUN_001D9BD8 (particles) and FUN_001F5470 load it with `mtc1 zero`; `aa_trim` /
  `aa_chrome` pass DAT_00618984, which is 0.0.
- **Z.** FUN_005311F0 builds a GL-style projection (+0x38 = −(f + n) / (f − n), +0x48 = −2fn / (f − n), +0x3C =
  −1). The viewport FUN_00530F30 sets +0x78 = −65535 / 2 and +0x88 = 65535 / 2 (DAT_00715C90 = 0 offset), and the
  camera bind FUN_0052E1C0 uploads them × 1/16 as mem 8.z / 9.z. `ftoi4` then gives Z = ⌊65535 · (1 − depth)⌋ for
  the engine's 0..1 depth: 65535 at the near plane, 0 at the far plane and for the clear. GEQUAL keeps the nearer
  or equal Z. At distance d one Z step is about d² / (65535 · n) (0.3 m at 100 m with the chase camera's n = 0.5),
  so near-coplanar surfaces in one step tie and the later draw wins.
- **GS memory (PCSX2, 2026-12-21).** The gu128_onoff saves (a midnight race, one local player, software renderer)
  give the following values. They were not taken from a PS2.
  - EE memory: ZBUF = 0x3A0000B0 (ZBP 0xB0, PSMZ16S, ZMSK 0), DAT_0070E5C0 = 65535.0 and DAT_00715C90 = 0.0.
  - The HUD camera's +0x78 / +0x88 = ∓32767.5 and +0x118 / +0x128 = ∓2047.97.
  - The 512 × 448 Z at block 0xB0 × 32 decodes coherently only with the PSMZ16S block layout (summed neighbour
    difference 9.8 against 20.0..21.4 for the other three 16-bit layouts).
  - At the save point the Z buffer holds only the HUD's 3D arrow (Z 10792..11657 at x 54..89, y 164..216, over the
    chevron in the frame) and 0 everywhere else. The arrow's draw clears depth first (FUN_0052A3F8, hud.md). As a
    result, no save holds the scene's own Z values.
- **Shared by.** The scene and everything drawn into the frame with a depth test uses this buffer. That includes the
  AA1 edge draws, decals, drop shadows, particles, the sun's GEQUAL occlusion quad, the light trails' GEQUAL mark,
  the sky (untested in the main view) and the HUD arrow after its clear. The sense of speed reads Z's high byte as
  PSMT8H (glow.md "Sense of speed").

Ported (`mc3_render::zbuf`):
- The frame's depth is `Depth16Unorm` (`DEPTH_FORMAT`), for every view drawn into the frame and for phase 4's
  target depth.
- Every main-view matrix goes through `zbuf::frame_depth`. This covers the scene and sky, the overlay (HUD arrow),
  phase 4, the sun's quads and the sense of speed's movers. The function takes half a Z step off clip z, so the
  stored round(65535 · depth − ½) = ⌊65535 · depth⌋ = 65534 − Z and LessEqual compares as GEQUAL, ties included.
- The half step goes towards the near plane, where it loses about 4e-6 m. Towards the far plane, where the car map
  takes its step (`envmap::gs_depth`), it would clip tens of metres before the far plane with the game's
  near / far.
- sos.wgsl reads Z = 65534 − the stored value (`zbuf::stored_z`).
- trails.wgsl tests the mark with ⌊65535 · depth⌋ ≤ stored (`trails::marked`).
- Remaining below one Z step, as for the map: the VU truncates each vertex's Z before the GS interpolates, and the
  GPU's float-to-unorm conversion is exact only to its API's tolerance. PC only: with MSAA the depth is per sample.

## Program 18: the immediate-mode overlay's mesh renderer (traced 2026-12-07)

- **Upload.** FUN_00526D00(descriptor) makes a microcode resident (current at DAT_0070E5E8; the old one's +0xC hook
  runs first): a DMA REF of [+0, +4) and, for the immediate-mode descriptor 0x61C2B8 (+0 0x612010, +4 0x613FB0),
  a second REF of 0x610A60..0x612010. The first block is program 19 (32 `T nop` slots at 0..0x1F) and program 20,
  whose MPGs load at **0x3E8**..0x7A2 (vudis numbers it from 0: its entries 0 / 2 / 4 / 6 are MSCAL 0x3E8 / 0x3EA /
  0x3EC / 0x3EE); the second is program 18 at 0..0x2B1, over program 19. The sprite path (0x52CCEC) replaces 0..0x83
  with program 21 and 0x52D350 puts program 18 back. Most of the 37 callers pass 0x61C2B8; the others (shader
  programs, program 4) build their own.
- **Traps.** Program 18's 0x0C..0x1F (and every program 19 / 21 slot that is no entry) are `nop`s with the T bit;
  FUN_00529070 sets FBRST TE1 (`cfc2` vi28 | 0x800) and installs the VU1 interrupt handler FUN_00528C58, which reads
  the TPC and prints "TRAP encountered in microcode at entry point %d [wrong ucode overlay?]". So an MSCAL into a
  slot is an error, not a fall-through.
- **Entries.** 0 → 0x5F (the mesh batch), 2 → 0x45 (matrix setup: vf1..vf4 = mem 12..15 × the rows at mem 4..7
  via 0x20; mem 8 / 9 to vf5 / vf6, × 16 in z with mem 34.x bit 0x4000; with the lighting bit 4, 0x35: the three
  light rows mem 24..26 through mem 12..14 to vf7..vf9 and the colours mem 28..31 to vf10..vf13), 4 → 0x207,
  6 → 0x24C, 8 → 0x240, 0xA → 0x1F5.
- **Batch (0x5F).** Optional matrix blending (header.x & 4, 0x93), the deform variants of mem 34.y bits 1..0x10
  (0xDE, 0x154, 0x1A4, 0x173, 0xF0), then by header.x & 2 (normals) and mem 34.x & 4 (lighting, FUN_0052E8A0):
  no normals → 0x213, normals unlit → 0x24D (colour = mem 42 × 128 per vertex), lit → **0x27D**: per vertex
  colour = min(vf13 + Σ_k max(n · vf7..9 column k, 0) · vf10+k, 1) (`maxx`, `miniw`) × mem 42 × 128, `ftoi0`,
  with the normal n = the vertex's +3 quad minus its `.w` (the ROW offset of the packed normal). The batch ends
  through vi15 = 0x3EA (program 20's draw entry 2: fog, clip and kick).
- The `.mod` chains (FUN_001EDB10) end with ITOP (the buffer) and MSCAL 0, or MSCAL 0x0E with FLUSH when the model
  was loaded with flags bit 0x10 (a single buffer at 0xCD; under this overlay 0x0E traps).

## Program 20: the immediate-mode renderer's state word and fog

GS TEST (FUN_0052F360, register 0x47 + context): ATE = DAT_0061C4C8 (set by FUN_0052EBF0, which itself only
writes PRMODE (register 0x1B, FUN_0052F2E0) with it as bit 6, **ABE**: it is the blend enable, and the alpha test
follows it at the next TEST write), ATST = DAT_0070E5AC
(FUN_0052EEC0), AREF = byte DAT_0070E5A9, AFAIL = DAT_0070E5B0, DATE = DAT_00715CB0 (FUN_0052EFE0), DATM =
DAT_00715CB4, ZTE always 1, ZTST = DAT_0070E5A4 (FUN_0052EC98); ZBUF (0x4E): ZMSK = !FUN_0052EE80's argument.

The EE draw-state API (FUN_0052EC98.., state in DAT_00715CA0..DAT_00715CBC) uploads its flag word with FUN_0052F3F8:
`UNPACK V4-32` 0x6C014021 → VU mem 33 = (DAT_00715CA4, DAT_00715CA0, DAT_00715CBC, DAT_00715CB8 as 0 / 1 / value|3).
Program 20's entry 0 (0x08) copies mem 33 to mem 34; its draw entry tests mem 34.x:
- bit 0x8 (set / cleared by **FUN_0052EE00(on)**, 0x52EE1C / 0x52EE38): **per-vertex fog** (0x57..0x9F): for each
  vertex, w = clamp((w − mem 32.x) · mem 32.y, mem 32.z, 255) (`maxz`, `minii` I = 255), `ftoi4`, merged into the
  vertex's w word; mem 32 holds the fog parameters;
- 0x30 (0x24): the alternative path at 0x17E; 0x2 (0x38): scale the batch's xy by mem 34.w before the kick;
  0x4000 (0xA7 / 0x59): selects mem 37 instead of mem 36 (clipper) and the fog path's branch at 0x64;
- bit value 4 (FUN_0052E8A0) is not tested in program 20.

## Back-face cull (the mesh programs' kick, e.g. program 14 at 0x412..0x44A; 10–13 share it)

The `.shadert` keyword `cull none / front / back` stores 0 / 1 / 2 (FUN_002B0AC0 → FUN_002B04B0, state 0). The
render-state flush FUN_002AD1DC packs it through the table 0x615E30 = (0, 0x80, 0xC0) into the state word
DAT_006BE614 (with colour write, ABE, …), uploaded by `UNPACK V4-32` 0x6C014022 to VU mem 34.x. Before the kick the
program tests mem 34.x bit 0x80; when set it walks the batch's vertices (positions at +4 + 3k, screen integers),
forms for each vertex the cross product e1.x·e2.y − e2.x·e1.y of the triangle ending there (e1 = v1 − v0,
e2 = v2 − v0; the sign flag via `fsand 0x2`) and writes the ADC bit (w bit 15) as (S·2 + p) & 0x8000, where p
starts at 0x7FFE with bit 0x40 set (else 0xFFFE) and gains 0x8000 per vertex (16-bit). So the parity runs from the
batch start, not each strip's, and with `back` (0xC0) the batch's even triangles survive when the cross product is
negative, i.e. counter-clockwise on screen (GS y down), the odd ones when it is positive; `front` (0x80) the reverse. The
exporter winds the strip triangles by this batch parity (`PckMesh.StripTriangles`), so the engine's back-face cull
(counter-clockwise front faces) keeps what the program keeps (R-08: the car sweeps' cull back).

## Program 21: sprites (MSCAL 0x0C, the drawers FUN_0052D098 / FUN_0052CD60)

- Entry 0x02 (0x20..0x36): the view-projection matrix vf1..vf4 = mem 4..7 × rows 12..15.
- Loop 0x39..0x80, per sprite (counting down from the header at xtop): position and size vf29 = (x, y, z, w) at
  0(vi5); vi6 = mem 112(vi5).x (rotation index; bit 0x80 negates w, a half turn), vi7 = .y (tile, UV quad at
  832 + vi7); colour vf28 at 224(vi5) (× 0.5, `ftoi0`).
- vf27 = M·(x, y, z, 1). The four corners are the corner-table quad at **mem 896 + vi6** = (A.x, A.y, B.x, B.y),
  with C = −B and D = −A, each × w and added to the clip-space xy (z and w unchanged), then divided by w (Q) and
  mapped by mem 8 (scale) / mem 9 (offset), `ftoi4`; two xgkicks send the packet at 0x335.
- **Corner table** (FUN_0052C998(px, py, table) at 0x52CBF0, from the camera projection's [0][0] / [1][1]; uploaded
  as 128 quads by `UNPACK` 0x6C800380 at 0x52CC5C): for i = 0..127, a = i·π/128, v = 0.25·(sin a − cos a),
  u = −0.25·(sin a + cos a): entry = (v·px, u·py, −u·px, v·py). At rotation 0 the corners are (±0.25·px, ±0.25·py) × w
  in clip space. px, py are the camera's unscaled projection (camera +0x10 / +0x24, cached in pairs at 0x6F5AD0),
  while the matrix the program uses (mem 4..7) carries a ×4 guard band: its projection rows are a quarter of it and
  the viewport mem 8 / 9 is four times the screen (1024, −896 about 2048 for 512 × 448). So the 0.25 cancels: a
  view-aligned square of **half-size 1.0 × w** world units at the sprite centre's depth. Read from the rival_icons
  save state (software renderer): the cache (2.0606, 2.7475) = 1 / tan 20° for the 40° view, mem 4..7's projection
  rows of length 0.515 / 0.687 = a quarter of it, mem 8 = (1024, −896, −2048, 0), mem 9 = (2048, 2048, 2048, 1).
  (An earlier reading here gave half-size 0.25 × w, missing the guard band.)
- The particle fog passes w = `m_particleSize` (weather.md), so its sprites have half-size `m_particleSize`.
- **Colour and UVs** (0x4A..0x77, GU-179): RGBAQ = the unpacked bytes with RGB × 0.5 (0x51 `loi 0.5`, 0x52
  `muli.xyz`) truncated by `ftoi0` (0x6F), alpha as sent; the GIF tag at 0x336 (from DAT_0061C480, uploaded by
  FUN_0052CA90 with the second tag, an empty EOP one, at 0x335) is a 4-vertex strip with the registers ST, RGBAQ, XYZ2,
  ST, XYZ2, ST, XYZ2, ST, XYZ2. The strip is A, −B, B, −A with ST (u0, v0), (u0, v1), (u1, v0), (u1, v1) of the tile's
  quad (u0, v0, u1, v1) × Q (0x4B / 0x4F / 0x50 / 0x54 / 0x6D, stores 0x70..0x7B). At rotation 0 A = (−0.25 px,
  −0.25 py) and B = (0.25 px, −0.25 py), so in a camera with px, py > 0 and the viewport's negative y scale A is the
  bottom left on screen and the texture's v0 row is at the bottom; tile set 1 (FUN_0052D098(1, ..) / FUN_0052CD60(1,
  ..), table 0x6F5AE0 from FUN_0052C8E0) is the inset (0.05, 0.05, 0.95, 0.95).

## City fog (programs 0 and 14)

The city renderers store each vertex's clip-space position at mem 109+ with xyz divided by w and **w kept** (program
14 0x23D / 0x255: `mulq.xyz` then `sq.xyzw … 109(vi8)`). When the batch's flag (vi1 bit 0x8) is set, 0x2BA..0x2E7
computes per vertex F = clamp((w − mem 32.x) · mem 32.y, mem 32.z, mem 32.w), `ftoi4`, and ORs it into the vertex's
w word (the GS fog coefficient). So the fog distance is the **view depth** (clip w), not the eye distance; mem 32
comes from the fog set-up FUN_002AE4F8 (city.md "Fog"). Program 0 does the same: clip positions at mem 109+
(0x30C / 0x324) and the identical fog loop at 0x389..0x3B7 (`lq vf1, 32(vi0)` at 0x390).

## Sprite program 4 (`FUN_0031E898(1)` uploads it from 0x5F1390; batches by FUN_0031EB30, MSCAL 2)

Traced 2026-12-06 (`vudis.py dis … 4`). Constants from FUN_0031E898: mem 8 / 9 (fog near, 1/(far − near), fog
base), mem 1023.xy = the camera's projection x / y scales × camera +0x198. The tile table (FUN_0031E7D8(n):
DAT_00617130[n] unpacked to mem 0xE4 = 228, n² entries: a UV rect per tile). Each sprite is two qwords at 0x226..:
- q0: position xyz, w = tile index (the UV rect at 228 + w).
- q1: +0x10 the packed colour, +0x14 rx, +0x18 ry, +0x1C angle (radians; × 1/2π, ftoi15 → the cos / sin table at
  292 + (turn fraction & 0xFF)).
The corners are C ± d1 and C ± d2 in clip space before the divide, d1 = (c·rx − s·ry, s·rx + c·ry) and d2 = (c·rx +
s·ry, s·rx − c·ry), each × the projection scales: a quad spanning ±rx along the view right and ±ry along its up in
world units, turned by the angle (right towards up for a positive angle). The exhaust sprites (GU-53) and the car
lights' road reflections (glow.md) use this drawer; `exhaust::billboards` draws the same quad.

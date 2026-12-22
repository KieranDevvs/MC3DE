# Frame-buffer glow (`tune/hdr/*.mcfbglowparams`)

Status: **chain traced and ported** (below; `mc3_render::fbglow`, fbglow.wgsl, 2026-12-13) and matched against the
PS2's own work buffers under PCSX2's software renderer ("Checked against the PS2", 2026-12-21), with the frame-alpha
interims of GU-128. The sun (FUN_0024FFB0, "Sun" below) is traced and ported (`mc3_render::sun`, sun.wgsl, 2026-12-13).

## File

`tune/hdr/<city>_<time>_<weather>_hdrparam<N>.mcfbglowparams` (name format `"%s_%s_%s_hdrparam%d"` at 0x63C961,
used at 0x1C915C), an `mcFbGlowParams` tune. Fields (registration FUN_001CDD50):

| Field | Type | Offset |
|---|---|---|
| `m_minLevels` | vec4 | +0x10 |
| `m_useFbAlpha` | bool | +0x30 |
| `m_horizAlpha` | f32 | +0x34 |
| `m_vertAlpha` | f32 | +0x38 |
| `m_addSmooth` | bool | +0x3C |
| `m_baseAtten` | f32 | +0x40 |
| `m_blurRadius` | int | +0x44 |
| `m_numGaussians` | int | +0x48 |
| `radius_scale0`, `amp0` | f32 | +0x50, +0x54 |
| `radius_scale1`, `amp1` | f32 | +0x58, +0x5C |

## Blur kernel (FUN_001CDF00)

With `R = m_blurRadius` and `h = (R - 1) / 2`, for each `i` in `0..R`:

```
x = i - h                                    (half-integer offsets when R is even)
w = sum over g < m_numGaussians of amp_g * exp(-radius_scale_g * x^2 / h^2)
```

(FUN_0041CE18 is `expf`, by range reduction on ln 2 and a Taylor series.) Taps with `w > 0.01` are kept as
`{x, 0, w}` (12 bytes each) from +0x60, with the count at +0x4C. The loader FUN_001C9120 (from 0x1BE1A4, with the
city name FUN_004B7168 and the session's time +4 / weather +8 names) runs its loop for N = 0 only, so only
`hdrparam0` is read (every shipped file is `hdrparam0`), and builds the blur packets from it (FUN_001C8888).

## Pass chain (FUN_001CD4E8, when glow object +0xC6 is set)

GS `ALPHA_1` values decode as A | B << 2 | C << 4 | D << 6 | FIX << 32 (A / B / D: 0 Cs, 1 Cd, 2 zero; C: 0 As,
1 Ad, 2 FIX). Sprites are drawn with FUN_0052AFB0 (texture rectangle → target rectangle); the per-viewport state
keeps parameter blocks at +0xE0 + index·0x240 (current index +0xDC; block +0x30 = `m_useFbAlpha`, +0x4C tap count,
+0x60 taps), the work-buffer size at +0xD8 (**0x80**, the constructor FUN_001C8AB8) and textures (FUN_0052C008):
+8 (frame size, the first copy's target, its top-left 256 × 256 used), +0x18 (frame size), +0x1C and +0x20 (128 ×
128) and DAT_006F4864 (an 8 × 8 white texture, alpha 0x80, built at 0x529130). FUN_0052C008 leaves +0x8C = 0x70001,
which FUN_0052BDD0 turns into CLAMP 5 (clamp in both directions) and TEX1 0x120 (bilinear). FUN_001CD4B0 runs
FUN_001CD4E8 because the constructor sets +0xC5 (FUN_001CCFE8 otherwise); the only other writes to the object
through DAT_0061462C store +0xD4.

**The view draw's order (FUN_005116C0, traced 2026-12-20).** 0x511A90 the city draw FUN_00257A78 (the scene loop, then
the tyre tracks), 0x511BB8 the body chunks, 0x511BCC the breakable windows, 0x511BF4 the race's vt+0x118, 0x511C18 the
frame glow, 0x511C30 the particle fog, 0x511C38 the glow lists, 0x511C68 the birth-rule particle systems (FUN_00452460
over the list DAT_006193D0, which FUN_00451158 joins), 0x511C74 the particle library DAT_00614704 (FUN_001D9558: up to
256 emitters and pools in the order FUN_001D9930 / FUN_001D9980 / FUN_001D9A20 added them), 0x511C9C the rain, 0x511CC0
the snow, 0x511CE0 the explosions, 0x511CE8 the sparks, 0x511D08 the light trails, 0x511D48 the sun, 0x511D68 the
race's vt+0xA8. The port's dynamic layers are registered in this order.

**When it runs.** The view draw FUN_005116C0 calls FUN_001CD4B0 at 0x511C18 only while the session's local player
count (DAT_00619B10 +0x50) is 1, after the scene loop, the particle chunks (FUN_001BF960, 0x511BB8), FUN_001C2FC0
and the race's marker draw (vt+0x118, 0x511BF4), and before the particle fog (FUN_001D38B0 → FUN_001D3FC8, 0x511C30,
also one player only), the glow lists (FUN_00252520, 0x511C38), the sparks (FUN_001D5B08, 0x511CE8), the sun
(FUN_0024FFB0, 0x511D48) and the race's vt+0xA8 draw (0x511D68: the pickups); the HUD comes after. The colour filter
(render layer 12) is inside the scene loop, before it.

1. **Copy** (FUN_001C9398): the frame into the work buffer with `ALPHA_1` 0x0A = Cs, or **0x88 = Cs·As
   when `m_useFbAlpha`** is set: the glow source is the frame colour times the frame's alpha, which the materials
   that write alpha set (e.g. the city's class-2 `hdr_object`, colorwrite rgba; city.md "Class-2 templates").
2. **Threshold**: an 8 × 8-texel sprite of the texture DAT_006F4864 over the buffer with 0x81 = (Cd − Cs)·As
   (subtract, clamped at 0), then the same with 0x7F00000069 = Cd·127/128 + Cd (about × 2). That the 8 × 8 texture
   holds `m_minLevels` is not traced yet.
3. **Blur**: horizontally into one buffer, then vertically into another. With the glow object's +0xC0 clear (or
   +0xC3 / +0xC4 clear for each direction), each kept tap draws the source shifted by int(x) texels with the sprite
   colour 0x80FFFFFF (FUN_0052F5A8): the first as a copy (mode 0xE), the rest additively (mode 7 = 0x8000000068 =
   Cs + Cd). The tap weights are **not** used on this path: it is an unweighted sum of the kept taps (those with
   w > 0.01). With those flags set, prebuilt GS packets are sent instead (FUN_001C7F58 with 0x690080 / 0x68CE00),
   whose contents (and so the weights, `m_horizAlpha`, `m_vertAlpha`) are not traced.
4. **Composite**: mode 7 (Cs + Cd), the blurred buffer stretched over the screen from (3, 3) (FUN_0052AFB0 with the
   viewport size − 3), or a prebuilt packet (0x68BFC0) when +0xC2 is set.

**Which path runs:** the glow object's constructor (0x1C8E8C..0x1C8EC4) sets +0xC0..+0xC6 (and +0xC9, +0xD4) to 1
and nothing else in the glow code writes them, so the **prebuilt-packet path** is the one the game uses for the copy
(+0xC1), both blurs (+0xC0 / +0xC3 / +0xC4) and the composite (+0xC2). Its blur packets (FUN_001C8318 horizontal,
FUN_001C8608 vertical) use the same blend modes as above, but:
- tap offsets are in 1 / 16 pixels (int(x · 16)), so half-texel taps fall between texels;
- each tap's sprite colour is c = int(w · `m_horizAlpha` · 255) & 0xFF as grey with alpha 0x80 (0x1C8430..0x1C8498;
  the vertical builder at 0x1C8720 reads the same +0x34), and the sprite writer FUN_001C8000 halves the RGB, so a
  tap contributes texture × (c / 2) / 128 ≈ texture × w · `m_horizAlpha`;
- each tap is drawn as eight 16-texel column strips (FUN_001C8170 sets the scissor per strip).
Nothing in the glow code reads parameter block +0x38, so `m_vertAlpha` appears unused on the PS2.

### The whole chain (PS2 units: colour 0..1 = 0..255, alpha and vertex colour 1 = 0x80)

The copy, threshold and composite sprites pass their colour as FUN_0052AFB0 / FUN_001C8000's 9th argument (the
callers' decompiles drop it), with an 11th "no halving" flag; without it the RGB is halved (0x7F7F7F).
1. Frame → the top-left 256 × 256 of +8, copy (mode 0xE), colour 0x80FFFFFF halved: texel × 0x7F >> 7, alpha kept
   (FUN_0052EF40(1, 1) writes alpha). Packet 0x68BD40 = FUN_001C88E0(16, …, 256, 256, W, H): 16-pixel strips whose
   UVs step by int(16 · W / 256 · 16) / 16, so u = 2x and v = 1.75y on the 512 × 448 frame.
2. +8 → +0x1C (128 × 128, packet 0x68BAC0 = FUN_001C88E0(16, …, 128, 128, 256, 256): u = 2x, v = 2y), again × 0x7F >>
   7, with `ALPHA_1` 0x88 (Cs·As >> 7) when `m_useFbAlpha`, else 0x0A (Cs): B = colour · frame alpha.
3. Threshold (0x1C95D0..0x1C9658): an untextured full-buffer sprite (FUN_0052EFC0(0)) of colour
   (int(m_minLevels.rgb · 255), alpha 0x80, not halved) with 0x81 = (Cd − Cs)·As: B = max(B − m_minLevels, 0).
4. Untextured sprite with 0x7F00000069 = Cd·127 / 128 + Cd: B = min(B · (1 + 127 / 128), 1).
5. +0x20 is first filled black (DAT_006F4864 under the colour 0x80000000, mode 0xE, 0x1CD64C). Horizontal blur into
   +0x20, then vertical into +0x1C (packets above): per kept tap a sprite whose destination starts at max(x_tap, 0)
   and ends at 128 + min(x_tap, 0) with the source from max(−x_tap, 0), i.e. dest(p) = B(p − x_tap) where that lies
   in the buffer, x in 1 / 16 px; each × ((int(w · m_horizAlpha · 255) & 0xFF) >> 1) >> 7, the first a copy (0xA8)
   and the rest added (0x68, FIX 0x80), clamped. The vertical packet's eight strips are 16-pixel columns. The two
   builders trim differently: FUN_001C8318 (horizontal) puts a tap with x < 0 at X 0 .. 128 + x with U from −x, one
   with x ≥ 0 at X x .. 128; FUN_001C8608 (vertical) puts a tap with x < 0 at Y 0 .. 128 with V from −x to 128 − x,
   past the buffer, so its last −x rows read the clamped last row (read back from the packets 0x690080 / 0x68CE00 in
   EE memory, 2026-12-21: tap 0 UV (9, 0)..(128, 128) at X 0..119 across, UV (0, 9)..(16, 137) at Y 0..128 down).
6. Composite (packet 0x68BFC0, FUN_001C81E8: 32 scissored 16-pixel strips): one sprite over the frame's (0, 0) ..
   (509, 445) (0x1FD0 / 0x1BD0 in 1/16) from +0x1C's texels (3, 3) .. (128, 128), colour 0x80FFFFFF **not** halved
   (texel × 0xFF >> 7, ≈ 2), added to the frame (Cs + Cd); the last three columns and rows of the frame get none.
`m_baseAtten`, `m_addSmooth` and `m_vertAlpha` are not read on this path. The gain of a large flat area is
(Σ (c_k >> 1) / 128)² · 255 / 128 times the thresholded B: about 2.35 for Atlanta / Detroit midnight clear (R 19,
`m_horizAlpha` 0.135), 0.94 for the R 20, 0.1 files, so a bright surface whose frame alpha is 0x80 saturates.

### GS rounding and the check against the PS2 (2026-12-21, GU-128)

Every chain sprite samples bilinearly as PCSX2's software renderer does (the agreed hardware reference): the sprite's
coordinate at the pixel's integer position in 1 / 16 texel, the four texels around (u − ½, v − ½) clamped, then
a + ((b − a) · f >> 4) with the 4-bit fraction f along u for the top and bottom rows and along v between them, each
step floored (`fbglow::gs_bilinear`, fbglow.wgsl `texel`); the modulate (texel × colour >> 7) and the blends work in
bytes. The sun's chain and phase 4's sprites use the same bilinear.

Checked against the PS2 (scratch tooling, not in the repo): GU-94's night state (`rival_icons`, San Diego midnight
clear, the player at rest) under the software renderer, saved over PINE with the view draw's calls after the glow
(0x511C30..0x511D68: fog, glow lists, particles, rain, snow, explosions, sparks, trails, sun, vt+0xA8) replaced by
nops so the frame and the work buffers hold the chain's own result, the glow toggled through glow object +0xC6
(FUN_001CD4E8's gate at 0x1CD51C) and its block's `m_useFbAlpha` (+0x30, read each frame at 0x1C9528) and
`m_minLevels` (+0x10..+0x18, read at 0x1C95D0) changed to make it draw: with the shipped values (threshold 54) this
frame's glow is empty on the PS2 (+0x1C all zero; the unpatched frames differ by the frame noise only), as the model
predicts. With `m_useFbAlpha` 0, and with `m_minLevels` 0:
- step 1: the +8 copy (TEX0 TBP 0x2120, its pages not overwritten later) equals the model from the frame on 99.3 % of
  11,000 texels (a rounded float bilinear: 26 %);
- steps 2..5: +0x1C (TBP 0x1D20, 128 × 128, PSMCT32) computed from the PS2's own +8 equals the buffer on every texel
  whose sources are intact (320 and 960 texels, both settings; the rounded float model 24 % / 95 %);
- step 6: the frame minus a glow-off save equals the composite of the saved +0x1C on 70 % / 87 % of the pixels whose
  scene did not change between saves, against a save-to-save floor of 84 % / 97 % (float: 16 % / 23 %); the last
  three columns and rows take nothing.
The frame alpha at the glow (the +8 copy's alpha, the same as the glow-off save's) on the player's Jetta in that frame:
body 11, rear window 16, plate 13, tail lights 12 (0x80 = 1).

**Port** (`mc3_render::fbglow`, `Frame::fb_glow`, `mc3::glow::fb_glow_params`): the variant's `hdrparam0` gives the
taps (int(x · 16), colour byte) and threshold bytes; the renderer ends the view's scene pass after the colour filter,
runs steps 1..5 into 256 × 256 / 128 × 128 work textures (each pass a full-target triangle computing the GS
sprite's coordinate at its pixel's integer position, the GS bilinear above, byte arithmetic: `fbglow::source`,
`threshold`, `tap`, `tap_covers`, `composite`), and resumes with the composite (additive, colour only) and then the draws traced after
0x511C18 (`Renderer::set_after_glow`, the pickup model's step). Only for a single view. Interims: GU-128.

### Frame alpha (what the glow's step 2 reads)

The GS writes the source alpha As (texture alpha × vertex alpha × base-colour alpha, 1 = 0x80) to the frame's
alpha wherever the colour mask (render state 0x84, FUN_002AD1D8: FBMSK bytes cleared per bit) includes A; blending
does not apply to alpha. Mask 0xF = RGBA (the defaults table), 7 = RGB only (alpha kept).
- City slots (FUN_00256268 leaves 0x84 at the defaults after the reset): opaque writes As (the additive slot writes As into phase 4's target, below); decal writes
  0 (its base colour 0x00FFFFFF has alpha 0); blend writes As for texels that pass the alpha test and keeps the
  old alpha for failing ones (AFAIL RGB only).
- Material overrides: `colorwrite rgb` (e.g. `doublesided`, water passes 2 / 3, city_specular) keeps the old
  alpha; `colorwrite rgba` (`hdr_object`) writes As; `colorwrite a` (water pass 1) writes only As.
- Frame clear: with the sky hat, the view clears (FUN_0052A3F8 at 0x511890) to `m_clearColor` (FUN_0025C0C0, plus
  the lightning flash) with **alpha 0** (no alpha byte is packed). The other branch (0x5118A8) clears to
  DAT_0061C4B0, set by FUN_00257A78 from env +0xA0..+0xAC = `refl_bk_color` with alpha (a·255 + 1) >> 1.
- Sky hat (FUN_0025C1E8): no depth write in the main view (the sky renderer's begin FUN_0025BDD8 clears the z write
  +0x7C at 0x25BE94; its end FUN_0025BEC0 sets it again; the scene loop calls begin, draw FUN_0025BF50, end);
  colour mask 0xF and constant colour 0x98 = the caller's colour. The main view passes the sky
  object's +0x100 = (1, 1, 1, 0.5), alpha 0x40 (corrected 2026-12-20, city.md "Sky, fog and variants"; the mirrored
  and environment-map skies pass (1, 1, 1, 1), 0x80), so the sky writes half its texture alpha. In rainy weather (session
  DAT_00619B10 +0x8 = 2) it also sets the base colour 0x80 to v | v << 8 | v << 16 | 0x80000000 with
  v = (int)((FUN_0025BFF8 flash · 0.5 + 0.5) · 255) & 0xFF (the flash is always 0: v = 0x7F), so mem 42's RGB and the
  sky's colour are 127 / 255 of the clear-weather value (alpha unchanged); this holds for every FUN_0025C1E8 draw
  (the main view, phase 4's mirrored sky, the car environment map). Port: `mc3_render::sky_base_scale`.
- Props (begin FUN_0038BE98): 0x84 is not set, so the defaults' 0xF stands and props write As. In pass
  0x20 (most props) As is the inverted distance fade, 0 for an unfaded prop, so those add nothing to the glow.
- **Phase 4 rewrites it** (below): after the city's phase 2 every frame alpha ≥ 0x80 becomes the reflection
  target's alpha. Phase 2 draws only the mesh slot +0x18 (the roads and ground); the buildings (slot +0x14) and the
  signs (+0x20) draw in phase 8 with alpha 0 (city.md "Render passes", corrected 2026-12-14), after phase 4.
- Two-pass city materials: `city_window` pass 1 (`alphablend off`, no colorwrite: the slot's 0xF) writes the base
  texture's As (its alpha masks the panes: walls 0, panes 0x80) and pass 2 is `colorwrite rgb`; `city_road` pass 2
  (the detail grain, no colorwrite) writes the grain's As (0..30). The city's vertex alpha is the colour-table
  entry's (city.md "Colour table"; the entries the meshes use have alpha 1).
- The HUD draws after the glow (it is not in its source). Cars, trains, pedestrians and particles write per their
  materials' colour masks (the car templates: 40 non-city templates `colorwrite rgba`, 35 `rgb`, 8 `a`, 26 the
  default). The port models the `rgb` mask on the non-city models' passes (cars, traffic, props drawn by their
  `.type` states; `Batch::rgb_only`, 2026-12-20): a material's own `colorwrite` (state 9) applies to its draw alone,
  since the material draw restores its states (models.md "Who sets what"). Carpaint's FUN_003B6DC8 restores nothing,
  but its list is `colorwrite rgba` (corrected 2026-12-21, GU-126: `01 01 06 02 03 00 09 0F 04 01`, vu1.md "Blend"),
  the defaults' mask, so it leaves the mask as it was; the car draw FUN_002FD4A8 copies the defaults back per car
  and pass. The number plates (`colorwrite rgb`) keep the frame alpha under them; the carpaint writes its own (below).
  The city's class-2 template 6 `doublesided` (both
  passes `colorwrite rgb`; templates 5 `hdr_object` and 7 `double_sided_hdr_object` are `rgba`) is exported with its
  state 9 = 7 and keeps the frame alpha the same way (2026-12-21), as does `city_specular` (both PS2 passes
  `colorwrite rgb`; one material each in Atlanta, Detroit and San Diego, drawn in the decal slot).
- Per-pass alpha of the folded passes (2026-12-21, GU-128): the port draws a multi-pass material as one fragment
  whose alpha is the blend factor, but the GS's frame keeps the As of the material's last pass that writes A
  (ALPHA_1 blends colour only). Inferred, not traced to a register write: FBA_1 stays 0, since none of the eight
  `addiu …, zero, 74` (0x4A) immediates in the executable feeds a GS A+D write (0x1B4F38, 0x1E0C2C, 0x3AD9AC and
  0x5909A8 build byte strings, 0x24E070 / 0x31AEE0 / 0x32FFE0 are counters and compares, 0x546A40 a syscall stub),
  and the software-renderer GS dump's frame alpha sits below 0x80 (sky 0.8, road 48), so no 0x80 is ORed in.
  scene.wgsl `shade` now reports that alpha (`gs_alpha`, or `gs_keep` where the frame's stays) and the port writes it:
  - Water: passes 2 / 3 are `colorwrite rgb`; pass 1 (`colorwrite a`, city.md "Water") writes its As = texel alpha
    × vertex alpha × 64 / 128 (basecolor alpha 127 → (127 + 1) >> 1) at uv × 0.25 + (0.375, frac(0.04 t) + 0.5)
    (U without a slide scales about the centre, FUN_002AF440), NOTEQUAL 0 with AFAIL KEEP. Pass 1 writes alpha
    and depth first (`water_alpha`, mask A). Passes 2 and 3 test their own whole-byte alpha, write
    RGB only and can write depth even where pass 1 failed. See city.md.
  - `car_window` and the emissive lights (one template state for program 10's two passes, `alphafunc always`):
    pass 2's As (map texel alpha × ⌊255 F⌋ / 128) where the view drew the map; `masked_chrome` (pass 2 `colorwrite
    rgba`, `alphafunc always`, vu1.md "`masked_chrome`"): pass 2's As = the map texel's alpha (F = 1, mem 42.w
    0x80), whatever Ad pass 1 left; `colored_glass` (pass 1 `colorwrite rgb`, pass 2 `rgba` with GEQUAL AREF 63 and
    `failalpha rgbonly`): pass 2's As where it passes, else the frame's. These batches draw their colour rgb-only
    and then an alpha-only draw (`Batch::frame_alpha`, pipeline `frame_alpha`, `fs_frame_alpha`; no blend, no depth
    write, LEQUAL against the colour draw's depth). Only under an always-passing pass (`TypeBlendAlways` / `NoZ`)
    and when the batch is not under carpaint's leftover `colorwrite rgb`; `colored_glass` by its own pass 2.
  - Carbon fibre (three passes, `colorwrite rgba`, `alphafunc always`, drawn unblended): pass 3's As = map texel
    alpha × ⌊128 F⌋ / 128 where the view drew the map.
  - Unblended single passes (`ps2blend 0 0 As Cs`: the car parts with `opaque`, `aa_trim` / `aa_chrome`
    (`fs_type_source`), `train_people` / `train_inside` (`fs_type_cutout`)): their As, where the port wrote 1.
  - The other `colorwrite a` templates (2026-12-21): `more_chrome_wheel`, `car_decal_chrome`, `brake_rotor`,
    `bike_brake_rotor(_no_glow)` and `sprocket` are masked_chrome's shape (pass 1 `colorwrite a`, pass 2 the map by
    Ad), and each pass 2 is `colorwrite rgba` under a test every texel passes (`alphafunc always`; GEQUAL AREF 0 on
    the brake discs; `car_decal_chrome` inherits pass 1's always). The lit programs' alpha lane (vu1.md
    "`light_texgen_dc`", "Alpha lane of the texgen branches") is ftoi0(min(rig.w, 1) × mem 42.w) with rig.w = mem
    31.w = 1, i.e. mem 42.w = the class's basecolor alpha 0x80 (FUN_003BE4D0, FUN_003BA780, FUN_003B9848, FUN_003BA408,
    FUN_003BB020), so the frame keeps the map texel's alpha, as masked_chrome's pass 2. The rims' `tex_overlay`
    keeps its opaque pass 1's (program 17, `colorwrite rgba`; pass 2 is `rgb`): the same value. `bike_brake_rotor`
    has a third pass (`colorwrite rgba`, GEQUAL AREF 0): its As, the texel alpha × the temperature's basecolor alpha.
    `default_shiny(_rim)` / `_no_alpha` pass 2 (`colorwrite rgba`, `alphafunc always`): the map's alpha ×
    ⌊mem 42.w · F⌋ / 128, mem 42.w 64 (basecolor alpha 127) or 128, F = clamp(n_c.w + 1, 0.2, 0.8). All take the
    alpha-only draw whatever their pass's test (`envmap::masked_frame_alpha` / `shiny_frame_alpha`, scene.wgsl);
    this includes the pumpkin's `default_shiny`, whose %1 is `fx_rider_vinyl_dot` even without the map.
  - The normal visor (class 0x35, FUN_003C0350, `rider_visor_normal.shadert`) blends both layers
    with 0x44. Both write RGBA and the first sets ALWAYS, unchanged by the second. The folded
    colour still blends by 1 - (1 - a1)(1 - a2), but only the second layer's modulated alpha
    reaches the glow buffer. Without the environment map the first layer remains. Four normal
    visor materials occur in the local rider export.
  - The 608 materials in the local pedestrian export all name `ped.shadert`. Its PS2 pass overwrites
    RGBA unconditionally with basecolor alpha zero, so the opaque draw clears alpha even on opaque texels.
  - Carpaint (program 13, `colorwrite rgba`, ALWAYS; GU-126, vu1.md "`carpaint_3pass_dc`"): pass 3's As = (At ·
    ⌊128 · F⌋) >> 7 where the view drew the map (`envmap::paint_frame_alpha`), else the paint map's / vinyl's texel
    alpha, through the alpha-only draw; F with the paint type's parameters (`paint::carpaint_params`).
  - Checked against PCSX2 (the gu128_onoff save `x_off`, a midnight race, software renderer, GS frame at page 0x800,
    read 2026-12-21): the player Jetta's badge writes 48 over its whole quad, transparent texels included: the map's
    intensity alpha, as above. Its body reads flat per-surface values (13 on the lower body and bumper, 9 / 7 / 5
    bands on the trunk, 17 on the rear glass) over the streaky road alpha: carpaint's pass 3 (13 = 48 · 35 >> 7, the
    map's backdrop alpha by FresnelMin 0.275 · 128), whose writer the save's DMA list confirms (each carpaint upload
    follows FRAME 0x80040, FBMSK 0). The port, rendering the Jetta in detroit_midnight_clear with the dynamic layers
    off (they draw over the car with their own alpha, below), reads 13 on the lower body and 48 on the badge.

  Debris sets GREATER 5 and FB_ONLY (0x1CFCBC..CC), but calls FUN_0052EF40(1, 0) at 0x1CFD00.
  FBMSK 0xFF000000 masks alpha for both outcomes. Both dynamic pipelines therefore write RGB only.
  The PS2 `train.shadert` uses RGBA throughout. The white first pass tops out at 63 and fails GREATER
  63 with RGB_ONLY. The reflection replaces alpha only above 63. Diffuse replaces either result above
  2 and otherwise writes depth only. `fs_train_alpha` tests in reverse and discards if neither passes,
  leaving the previous destination intact. The colour blend factor is independent of this value.

### GU-128 material audit

The local 94 `vp_*.glb` files were loaded through `Scene::resolve_material_states` over
`RenderState::CARS`, both with and without the preceding carpaint state. The 1,494 material
records below resolve identically in both cases. Counts are material records, not visible draws.

| Material | Count | Pass | Frame alpha |
|---|---:|---|---|
| `lit_textured` | 198 | TypeBlendGequal | State 9 = 7 masks A on both sides of GEQUAL 16. FB_ONLY still blends failing RGB without depth. |
| Opaque rig parts | 688 | TypeOpaque | Source alpha from the unblended shader, independent of the forced RGB opacity. |
| Windows | 86 | TypeBlendAlways | Last layer's alpha when writable. |
| Emissive lights | 522 | TypeBlendAlways | Same, respecting the inherited mask. |

Five records lacked state lists. For the car renderer only, use the named PS2 template's first
pass where its rig layer matches the known class. These are the GTO grille, Tokyo police chrome,
SSR headlights and Eclipse and IS300 brake lights. The recovered states agree with the other
instances of these templates. Explicit lists take precedence. A non-ALWAYS window or light
is unreachable in this set. Custom state combinations outside these templates remain unverified.

Riders use the last RGBA pass. The hair and cloth detail RGB overlays retain the first alpha.
The reflection passes take the second texel and program 9 alpha when present. Single-pass
chrome uses its own texel. `rider_alpha` truncates the interpolated vertex byte before GS
modulation. The normal visor keeps the independent combined opacity for the colour blend.
`frame_alpha_preserves_gs_byte_boundaries` exercises the rider and water WGSL helpers on the GPU.

Particle fog (0x511C30), birth rules (0x511C68), the emitter library (0x511C74) and weather,
explosions and sparks follow FUN_001CD4B0 at 0x511C18. The port marks those layers
`after_glow` and draws stage 1 after the composite. Their masks cannot change this frame's
glow input. This finding does not establish their final framebuffer alpha. Earlier physical
debris has its own RGB mask, described above.

## Phase 4: the reflection target and its alpha sprite (traced 2026-12-13)

The scene loop FUN_0024A810 starts with FUN_0024ABC0 (colour mask 7) and resets the state to the defaults table
DAT_00615D10 (0x70000084 = 0xF) before slots 0, 2..6 and 8. Phase 4 runs only when the session's +0x108 (network) is
set or +0x4C (local players) is 1, and is bracketed: FUN_00562318 copies the main camera into the environment
manager's camera and binds its 256 × 256 colour / depth targets (+0x28 / +0x2C), FUN_00561A50 clears them (colour
+0x28E0..+0x28EC = 0, so alpha 0) and draws the sky hat's **second mesh mirrored** (FUN_0025C1E8(sky, 0x70000030, (1,
1, 1, 1), 1, 0): mesh +0x38, the matrix's y row and the offset negated, cull 1; colour mask 0xF, so its texture
alpha), then the phase's renderers draw into it (the additive slot of the city, the props' and the car renderer's
phase-4 work, the pack renderers with bit 4). After them FUN_00562420 restores the frame and FUN_00561F18 draws the
target over the whole frame twice with FUN_002AE670 (UVs 0..256 over 0..W × 0..H, Z 0xFF000000, RGBAQ 0x80FFFFFF →
0x80808080):
1. colour mask 7, `ALPHA_1` 0x58 (Cs·Ad + Cd), alpha test GREATER (AREF state 0x40) with AFAIL 3, no z write: the target added
   to the frame weighted by the frame's alpha (the wet-road reflection, R-16);
2. colour mask 8 (alpha only), alpha test ALWAYS, state 0x88 = 2 → TEST bits DAT_00615E28[2] = 0xC000 (DATE 1,
   DATM 1): only pixels whose frame alpha has bit 7 (≥ 0x80) pass, and get the target texel's alpha.

So the frame alpha the glow reads is, for every surface drawn before phase 4 with alpha ≥ 0x80 (the phase-2 slot
+0x18's opaque texels), the mirrored sky's alpha at that screen position (0 above the reflection dome's horizon, the
dome texture's alpha below it: 9..49 for Detroit midnight), and what phases 8 and later write over it (the
buildings, signs and markings 0, the blend slot, the props, the cars). Until 2026-12-14 the port read the walls as
drawn in phase 2 (the exporter's slot mapping, city.md "Render passes"): their 0x80 took the whole mirrored sky and
reflection list in the colour sprite and fed the glow, which showed as white, washed-out lower storeys.

**The target's camera and contents (traced 2026-12-13, R-16).** FUN_00562318 copies the camera object (0x1A8 bytes)
and binds the target through the texture dictionary's vt+0x18 (FUN_002B9DF8(lib, +0x28, +0x2C, camera +0x3C, the
saved view +0x50, 0)): FRAME = the colour target (FUN_002B9580), the screen size DAT_0070E510 / 514 = the target's 256 ×
256 (FUN_0052A7E8), ZBUF = the depth target's (+0x38 >> 5; FUN_002B9D40), the copy made current (FUN_00527B48 →
FUN_00527B90) and its viewport reset to the new screen (FUN_00530EB8 → FUN_00530F30(0, 1, camera, 0, 0, 256, 256)):
+0x16C..+0x178 = (0, 0, 256, 256), aspect +0x134 = DAT_0061C318 · 256 / 256 and, the camera being a perspective one
(+0x138 bit 0 clear), FUN_005311F0(+0x19C FOV, +0x1A0 aspect 0, near, far) rebuilds its projection with that
aspect. DAT_0061C318 is the display aspect × 448 / 512 (FUN_00527DE0), so the target sees the view's vertical FOV
with clip x scaled by 512 / 448 against the view's (`fbglow::phase4_camera`); the sprites stretch it back over the
frame. vt+0x1C (FUN_002BA078) restores the frame, the ZBUF and the camera with its own viewport. The depth target
+0x2C is its own 256 × 256 16-bit texture (vt+0x14(lib, name, 2, 256, 256, 0x10, 0), FUN_00561540), cleared with the
colour by FUN_0052A3F8(1.0, 3, …) (bit 0 colour, bit 1 depth): the sky writes none, so the phase's draws are tested
against nothing the frame drew. Between FUN_00561A50 and FUN_00562420 run every renderer whose mask has bit 4
(FUN_0024A810: the city's additive slot, mesh slot +0x1C at LOD 0 (the reflected objects: the mirrored lamp and
sign glows below the road), with the base colour 0x98 = `m_reflectedObjectColorMod`, FUN_00256268; the
props' pass 4, which adds their lights' reflections and draws the meshes of `reflect` types; the traffic's and the
car renderer's pass 4, which only add reflections) and, if mcGlow exists, FUN_00253F48, the road reflection list
("The road reflection list" below). With more than one local player and no network session the test at the
phase's top skips it whole, its renderers included (and the code at 0x1AA2A4 clears bit 4 of the phase mask DAT_00615B0C,
0x7FF in the image, when the session's +0x50 is 2, and sets it otherwise); without the manager (+0x1D0, always built with the city at 0x257990) the renderers would draw into
the frame.

**The colour sprite** (the first FUN_002AE670): colour mask 7, `ALPHA_1` 0x58 = (Cs − 0)·Ad >> 7 + Cd (A = Cs, B =
0, C = Ad, D = Cd), the texel under RGBAQ 0x80808080, TEST = ATE, ATST 6 (GREATER), AREF (0x40 + 0) >> 1 = 0x20, AFAIL
3 (RGB only: a failing texel still writes its colour), no z write: every pixel takes the target's colour times its
frame alpha (`fbglow::phase4_color`). The road's grain alpha (0..30) gives it ≤ 30 / 128 of the mirrored sky and the
reflection list; phase-2 surfaces at 0x80 the whole of it; the clear (0) and the buildings drawn later (alpha 0)
none.

Port: per single view with the city (`Frame::env_map`), the renderer draws the target before the scene in the scene's
format and samples (`Renderer::draw_view`: clear, the reflection sky `Pass::SkyReflect` with the main sky pipeline,
the additive slot's step and the layers marked `Renderer::set_reflection`, the reflection list) with the uniform's
view and sky matrices through `fbglow::phase4_camera`; at the additive step the scene pass ends, `fs_glow_phase4`
computes both sprites (the colour to add and the new alpha; bilinear with repeat at u = x / 2, v = y · 256 / 448)
into a scene-sized texture and `fs_glow_alpha` adds the colour and replaces the alpha. With more than one view the
additive step and the list are not drawn. The additive slot's pipelines write As (into the target). Interims:
GU-128.

## Sun (FUN_0024FFB0, traced 2026-12-13; ported as `mc3_render::sun`)

The view draw calls FUN_0024FFB0(mcGlow) at 0x511D48 only while the session's local player count (DAT_00619B10
+0x50) is 1 (the test at 0x511D14), after the frame-buffer glow, the particle fog, the glow lists, the sparks and
FUN_001D0420 (0x511D08), and before the race's vt+0xA8 draw (0x511D68, the pickups). It draws only when
|`m_sunColor1`.rgb| > 0.05 and `m_sunColor1`.a > 0.05: 30 of the 54 files, every dawn and dusk variant of the four
cities plus Atlanta and Detroit midnight clear (the moon); not the other midnight ones (Detroit midnight rainy's alpha
is 0.047) nor the `pal` / `test2` files but their dawn / dusk clear. It sets fog off
(FUN_0052EE00(0)), ZTST GEQUAL (FUN_0052EC98(2)), z write off (FUN_0052EE80(0)), additive blend and the identity
world matrix 0x6BBB70.

**Position.** (1, 0, 0) turned by `m_sunElevation` about z (FUN_00244F90: x' = x c − y s, y' = x s + y c) and by
`m_sunRot` about y (FUN_00244F20: x' = x c + z s, z' = z c − x s), i.e. (cos e cos r, sin e, −cos e sin r), times the
render camera's far plane (DAT_0070E50C +0x140) − 20, plus the camera position (scratchpad 0x70000640).
FUN_0024F198(`m_sunSize1`, 5.0, mcGlow, {mcGlow +0xB0..+0xD0 (the camera's rows, FUN_00255C08), the position},
`m_sunColor1`, `fx_hlight_glow` (+0x128), `m_numDownSamples`) runs only with mcGlow +0x120 set (1 from the constructor,
0x24D1F0) and takes the distance factor f = clamp(|sun − mcGlow +0xD4 (the eye)| · `sm_distMod` (+0x2B8) · 0.05,
1, 10⁶).

**Occlusion (FUN_0024E230(5 f, 5 f, mcGlow, the block, &result, `m_numDownSamples`)).** It ORs 0x60000 into the +0x8C
flags of mcGlow +0x2BC and +0xA4 (FUN_0052C758 → FUN_0052BDD0: TEX1 0x120, bilinear; both keep CLAMP), sets ZTST
ALWAYS, z write off and, with mcGlow +0x2C0 clear (its only value: the constructor's store at 0x24D4AC is the one
writer), FBMSK alpha only (FUN_0052EF40(0, 1)). With the white 8 × 8 texture DAT_006F4864 it draws a quad of
half-size 5 f along the camera's x / y rows (scratchpad 0x70000610 / 0x70000620) with vertex colour 0 (As = 0), then
under ZTST GEQUAL the same quad along the block's rows (the same camera rows) with 0x807F7F7F (As = 0x80): the frame
alpha over the quad is 0x80 where the sun lies in front of the scene and 0 elsewhere. ZTST back to ALWAYS, it
projects the corners centre − x − y and centre + x + y through 0x700006D0 (the view-projection; FUN_0052E4E0 rebuilds
it when DAT_70000758 is set) to x = (ndc.x / 2 + ½) · W + X, y = (1 − (ndc.y / 2 + ½)) · H + Y with the camera's
viewport +0x16C..+0x178 (unsigned). If either corner lies outside [X, X + W] × [Y, Y + H], +0xA4 is bound as the
target, cleared (FUN_0052A6B8(0, 0, 0, 256, 256, 0xFF): RGBA 0x000000FF, so alpha 0) and the result is {+0xA4, 0, 0,
2, 2}. Otherwise FUN_0024DEC8(mcGlow, (int) x₀, (int) y₀, (int) x₁, (int) y₁, &result, n) (cvt.w.s truncates; corner
0 is bottom-left, so y₀ > y₁):
- copies 0x700006D0 to mcGlow +0xE0..+0x11C, switches to the 2D camera (FUN_00527B48(DAT_0070E508)), binds +0xA4 as
  the target and clears it the same way;
- one sprite (FUN_0052AFB0, colour 0x80FFFFFF halved: alpha × 0x80 >> 7, kept) from +0x2BC's texels (x₀ + 1, y₀ + 1)
  .. (x₁ − 1, y₁ − 1) into (5, 5)..(69, 69), so the copy is flipped vertically. +0x2BC is FUN_0052C008(frame width,
  frame height, 0x0C000004, 0) (0x24D688): flag 0x04000000 gives it the frame's buffer width and 0x08000000 makes
  FUN_0052C200 set its TBP to the current draw buffer (FUN_00528C10(1)), so it is the frame being drawn (PSMCT32);
- binds +0xA4 (FUN_0052C008(256, 256, 0x80000004, 0), 0x24D6A4) as the texture and halves the last level while the
  count is below n and the next size is at least 2, each after a TEXFLUSH (FUN_0024DE38): from (5, 74) down, 5 texels
  apart, a new column 69 texels right when the next would pass the texture's height (+0x8A); n = 4 in every shipped
  file, so 64 → 32 (5, 74), 16 (5, 111), 8 (5, 132), 4 (5, 145);
- restores the target and camera, ZTST ALWAYS, and returns {+0xA4, x + 1, y + 1, s − 1, s − 1} for the last level at
  (x, y) of size s: (6, 146, 3, 3).

A GS sprite samples at its pixels' integer positions, so a halving reads texels (2k − 1, 2k) of the level and the
first column and row of each level mix in the cleared border; the result rectangle reaches one texel past the 4 × 4
level (alpha 0) on its far sides.

**Disc (FUN_0024F198, after FUN_0024E230).** FBMSK alpha only, the result texture, ZTST ALWAYS, z write off, blend 0;
a strip of half-size `m_sunSize1` · f along the camera rows with colour 0x807F7F7F and UVs (x, y) / size at −x−y,
(x, y + h) at −x+y, (x + w, y) at +x−y, (x + w, y + h) at +x+y: the frame alpha over the disc becomes the visibility.
Then FBMSK RGBA, `fx_hlight_glow`, `ALPHA_1` 0x58 (Cs·Ad + Cd, FUN_0052F238(0x42, 0x58)), the same strip with UVs
0..1 and the colour `m_sunColor1` packed as ((r | g << 8 | b << 16) & 0xFEFEFE) >> 1 | ((a + 1) >> 1) << 24 (bytes
(int)(c · 255) & 0xFF): a halo `m_sunSize1` · f wide over everything, scaled by the visibility, still ZTST ALWAYS.
(With +0x2C0 set it would also draw the result texture over the frame, FUN_0052AFB0(0, 0, 512, 448, 0, 0, 256, 256).)

**Billboard.** Blend 0, ZTST GEQUAL, `fx_hlight_glow`, then FUN_0052ECB8(2, 0x80) (Cs·As + Cd): a strip of half-size
`m_sunSize2` (no distance factor) along the camera rows, UVs 0..1, colour `m_sunColor2` packed the same way.

**Road reflection.** A glow record (FUN_00250770): colour 3 (+0x30) = `m_sunColor2`, axes identity, position the sun,
+0x80 / +0x84 = 160 / 400, +0x88 = the camera's y − 2, +0x9C = 1, +0xA0 = 1, +0xA4..+0xA6 = 0, flags +0xA7 = 0x10,
queued by FUN_00251AA8(mcGlow, record, 0x80, 1): only the reflection list's entry (as FUN_00255CD8's, "Car light flares"
below: w = 160 · `m_reflectionWidthMod`, s = lerp(400 · `m_reflectionHeightMod`, w, |mcGlow +0xCC|), centred s below
+0x88). The list is drawn and emptied by FUN_00253F48 in pass 4 (it zeroes +0x64 at 0x254110), before 0x511D48, so
the game draws the sun's entry with the next frame's list.

**Port** (`mc3_render::sun`, sun.wgsl, `glow::sun_params`, `glow::sun_reflection`): `SunDraw::new` builds the three
quads, the projected rectangle (viewport (0, 0, 512, 448), the port's view-projection) and the chain's sprites; the
renderer draws the two occlusion quads (alpha only) after the after-glow layers, ends the scene pass, runs the chain
into a 256 × 256 texture (the copy reads the frame alpha as PS2 pixels, each halving reads a copy of the texture so
far, bilinear, bytes), resumes with the disc's alpha and colour and the billboard, then the layers marked
`set_after_sun` (the pickups) and the pickup model. The reflection joins the car lights' list (`reflection_layer`).
The sun's draws set no alpha test of their own and inherit the glow copy's ATST ALWAYS (FUN_001C9398; only savers run
between it and 0x511D48), so they are drawn untested; the sun is drawn only for one view, under the glow's own test
(0x511D14: local player count +0x50 = 1), as the port does (GU-128, 2026-12-21). The chain's bilinear is the GS's
("GS rounding" above). Interims: GU-128.

## The road reflection list (pass 4; traced and ported 2026-12-13)

Every entry of the list FUN_00253F48 draws into phase 4's target (mcGlow +0x129C0, 32 bytes, count +0x64) comes from
FUN_00251AA8(mcGlow, record, 0x80, 1) with record flag 0x10. Its order (which matters only for the caps): the sun's
entry (queued after pass 4, so drawn with the next frame's list, first), then pass 4's renderers in slot order: the
props (slot 4), the traffic (slot 6), the cars (slot 10). Emitters:

- **FUN_00255CD8 / FUN_00255EE0** (a1, a2, +0x88, t, mcGlow, …, count, matrices, colour, directional): per light a
  FUN_00250770 record with the light's rows and position (FUN_00255EE0 first multiplies each light's matrix by a
  parent matrix, FUN_0023E2B8), colour 3 = the colour with alpha × (`m_roadShiniess` + (1 − `m_roadShiniess`) · t),
  +0x80 / +0x84 = a1 / a2, +0x88, intensity 1, +0xA4 = directional, +0xA5 1, flags 0x10; only the colour array's first
  entry is read (both take the same `colour` pointer for every light). Then FUN_002541B0 (facing on the raw z row
  +0x58; a directional record turned away gets intensity 0; **the position moves 0.5 m towards the eye**) and
  FUN_00251AA8: nothing when the intensity is below 0.001 or the view's glow entries are full (350 / buffers, tested
  first; at pass 4 they hold the traffic lamps of pass 1), nor when the list holds 500 or +0x88 is above the eye
  (mcGlow +0xD8); else the entry: x / z of the moved position (+0x64 / +0x6C), y = +0x88 − s, (s, w) turned −π/2,
  w = a1 · `m_reflectionWidthMod`, s = lerp(a2 · `m_reflectionHeightMod`, w, |mcGlow +0xCC|), RGB of colour 3, alpha
  colour 3's × the intensity when +0xA4 (`glow::road_reflection`, `glow::push_reflection`).
- **Props** (FUN_0038C520(manager, 4): the collected props last to first, those with mesh fade 0 skipped):
  FUN_00396DA8 copies the prop's matrix (vt+0x24) to 0x6C3210 and calls FUN_0025A1A8(origin y 0x6C3238, light) for
  each light of a lit type: with flags +0x22 bit 2 and, for a flashing definition, while FUN_00259FA0's cosine is not
  negative (no colour scale), FUN_00255EE0(2, 10, origin y, 0, …, identity parent, 1, rows (x, y, the light's
  direction, its position), `reflection_color` +0x70, definition +0x80 bit 1). In the city libraries 241,938 light
  instances hold reflection colours (all alpha 1 or 0; the race props' too), almost all non-directional
  (`PropGlows::reflections`).
- **Traffic** (FUN_0022AEC8 pass 4, for a car whose byte +0x15C + view is clear, i.e. pass 1 drew it): +0x88 = the
  lowest y of the model wheels' points (+0x36C + 0xC·i, i < +0x334, x / z on the car matrix, y 0) from 100000, a
  physical car (+0x148) using only wheels whose compression (wheel +0x08) is at least 0.5 from `SuspensionTravel`
  (+0x7C); the parent the car matrix +0x40, two lights a group, all directional: with +0x152 bit 0 the left (bit 1,
  +0x4B0) and right (bit 2, +0x510) indicators (1, t 0, DAT_006B9D50 (0.8, 0.6, 0.1, 1)); unless the
  +0xB4 → +4 → +0x82 skip (return), the tail lights +0x450 (0.5, t 0, DAT_006B9D30 (0.4, 0, 0, 1); bit 3: 1, t 0.15,
  DAT_006B9D40 (0.6, 0, 0, 1); parent a towing car's trailer +0xF8 → +0x160) and the headlights +0x3F0 (1, t 1,
  DAT_006B9D20 (1, 0.9, 0.6, 1)), each group only when the model has it (+0x570 bits 4 / 8 / 2 / 1). The colours
  are set at the traffic init 0x22DBB8..0x22DC58 (`TrafficLamps::reflections`, `CityTraffic::reflection_cars`).
- **Cars** (the car renderer, mask 0x594; FUN_003071F8 / FUN_003072A0 only swap in its draw lists): FUN_002FD818
  pass 4, for a car whose +0x40 + 4·view is set (= !FUN_0039B840 at 0x2F6328: the bound's AABB (FUN_0025D950 +0x08 / +0x14)
  × DAT_0061631C = 1.1 through the car's matrix is culled when all eight corners lie outside one frustum plane, or
  for some selected occluder every corner has n · x − d ≤ DAT_0065C8C4 = −0.0 on every plane; ported as
  `OccluderView::box_culled`), calls FUN_00310BE8 and, with
  the neon on (customisation +5000), FUN_002FFD08 modes 1 and 4. FUN_00310BE8 ("Car light flares"): the headlights
  +0x90 (lights +0xC0 with alpha × fadeA), the fog lights (white, fadeA), each when fadeA > 0.01, the brake lights
  ((1, 0.1, 0.1), (fadeA + fadeB) / 2, when that is above 0.01) and the side lights ((0.8, 0.8, 0.2), fadeA / 2, when
  fadeA > 0.01) through FUN_00255CD8(0.5 / 0.5 / 0.5 / 0.25, 5 / 5 / 5 / 2.5, car +0x108, 0, …, 1). Car +0x108 is the
  ground frame's y (FUN_002F7F80: −10000 on a miss). Neon mode 4: FUN_00255CD8(2, 8, frame +0x28 = car +0x108, 0,
  mcGlow, 4, +0xD0 (the four side frames as mode 1 copied them, before their x rows are scaled), (colour +0x1D0's
  RGB × 0.75, alpha +0x1DC), 1) (`CarLights::reflections`, `neon::reflections`). The car renderer draws nothing
  else into the target.

Port: `Game::sync` builds the list in that order (the sun, `PropGlows::reflections` before the prop glows' queue,
the traffic, then the local players from the last, the player car with its neon, the AI racers from the last) and
draws it on `reflection_layer`. Interims: GU-128.

## Headlight cone (FUN_001D7888, FUN_001D7690; traced and ported 2026-12-22, `mc3::headlight_cone`, `mc3_render::headlight`, GU-193)

The player's car lights the road ahead. PCSX2 (San Diego race at midnight, 2026-12-22) shows it: with the renderer's flag
DAT_0070E600 cleared the road in front of the car goes dark, and nothing else changes.

- **Hand-over** (FUN_002FD818, pass 0x80, the player's own car only): lights on (car +0x1C0: everywhere but the garage),
  car +0x308 built (FUN_001D6810), and the look-back camera (player +0x38) neither the view nor an end of a running
  transition (FUN_0031F308). The matrix is the bone at vehicle model +0x2AF8 (`headlight_cone`, on some packs `hl_cone`;
  all 94 have one), −1 the car itself. With car +0x13C = 0 (POV) it starts 1.5 further along −z. FUN_001D7888 adds the
  record's offset. The priority is 1 when +0x13C = 1 and the speed is above car +0x298 (60 mph, read live), else 0. The
  draw FUN_001D7690 drops the list with more than one local player.
- **Record** (vehicle model +0x3864, registered by FUN_001D6600; the same in all 94 packs, test
  `Every_car_has_the_same_headlight_cone`): offset (0, 0.15, 1.26), `sharpness` +0x40 0.91, `falloff` +0x44 1.05,
  `m_aimTweak` +0x48 −0.24, `m_hiBeamTweak` +0x54 0.2, `m_hiBeamYScale` +0x38 1.008, +0x60 = 11. Its colour is not used
  on this path.
- **Model** `fx/fx_headlight_cone_car`: two elliptical cones along −z, about 32 long. Nothing names
  `fx_headlight_cone_bike`; bikes use the car's.
- **Layers** (FUN_001D8698): DAT_006146F4 (8) at priority 0, half at 1 (a quarter at 2, which is never passed). Row
  vectors: a turn about x by the aim, a scale of (1, `yscale` 1, 1), then per layer once more (sharpness, sharpness,
  1 + (falloff − 1) · 1, 2 or 4 by priority), then the bone. HEADLIGHTS held (+0x148, FUN_002F7608) adds the high-beam
  tweak to the aim and makes the scale (2, 1 + 1.008, 2).
- **Count.** Into a cleared 512 × 448 target with the scene's depth tested and not written: a layer's front faces add
  green 8, its back faces then take 9 off and scale by 127 / 128. A pixel keeps 8 per cone that contains its surface, at
  most 128. The base green is 11 (· 1.7 at priority 1, · 3.2 at 2), so the halved layers add 16 each.
- **Mask and frame** (FUN_001D7BA0): the count at the nearest texel in 256 × 256, · 127 >> 7, becomes the alpha of a white
  texture. Two sprites over (0, 0)..(512, 446), bilinear, colour only: frame += frame · A >> 7, then frame += tint ·
  (A · 9 >> 7) >> 7 with the tint (1, 0.9, 0.6), or (0.8, 0.8, 1) for `m_hasXenonHeadlights` (DAT_00614700).
- **Place**: slot 13, after the colour filter (12), before the sense of speed (14) and the cars of pass 0x100, so it falls
  on the road, the city and the traffic but not on the racers' bodies.

Checked against PCSX2's software renderer: the mask read from GS memory has our cone's shape and steps; the frame with the
cone predicted from the one without it is 60 / 54 / 54 against 61 / 55 / 55 beside the car. The port keeps the count at the
window's size with its samples. The cone needs the bone and the model from a new export (`mc3de setup`); older ones draw
none.

## Sense of speed (FUN_001DC108 → FUN_001CA438; traced and ported 2026-12-13, `mc3::senseofspeed`, `mc3_render::sos`)

FUN_001DD580 is not a blur but the per-view present copy ("Display output"). The live effect is the `mcSenseOfSpeed` object (DAT_00614714,
0x90 bytes, constructor FUN_001DBEC0 from FUN_001DC030, tune `tune/vehicle/default.mcsenseofspeed`, small-tunes.md;
registered by FUN_0024A770 with +0x20 = 0xE; its draw method at 0x5B97D8 calls FUN_001DC108). **Frame order:** the
constructor sets the renderer mask +0 = 0x80 and slot 14; the colour filter (FUN_001DD868) is mask 0x80, slot 12.
So both draw in FUN_0024A810's pass 0x80 (12 the colour filter, 13 the headlight cone, 14 the
sense of speed), after the traffic (pass 0x20) and the city, and before pass 0x100 (car bodies and wheels), 0x200
(prop light glows) and 0x400 (glass, drop shadows, neon): the player's and the opponents' cars are not blurred. Its state lives in the glow object DAT_0061462C: +0xD4 path flag, +0x320 / +0x32C two
RGB colours, +0x338 / +0x33C the blur centre (screen −1..1), +0x340 layer count, +0x344 layer step, +0x348 alpha.

**Defaults.** mcSenseOfSpeed (FUN_001DBEC0; the file sets the four tune fields and the two fade globals): +0x30
`m_sstBlurScale` 0.04 (file 0.09), +0x34 `m_sstBlurAlpha` 0.5 (file 0.8625), +0x38 / +0x3C the speed range 20 / 120
mph, +0x44 0.66, +0x48 0.02, +0x4C 0.03, +0x50 0.269 (0x3E89BA5E), +0x54 0.02, +0x58 0.269, +0x5C / +0x60 0.5 (Agro ease in / out,
seconds), +0x64 0 (the Agro blend), +0x68 0.01, +0x6C 0.35, +0x70 `m_agroColor` (1, 0.596, 0.596), +0x7C
`m_zoneColor` (0.596, 0.596, 1). The fade globals' data values are 0.007 / 0.019 (the file: 0.006998 / 0.018998).
Glow object (constructor at 0x1C8B14..): +0x320 = 0.62 ×3, +0x32C = 0.55 ×3, +0x338 /
+0x33C = 0, +0x340 = 5, +0x344 = 0.014, +0x348 = 0.3, +0x34C = 0.221; bytes +0xC7, +0xC8, +0xC9 and +0xD4 = 1
(0x1C8EA4..0x1C8EB0).

**FUN_001DC108 (per frame).**
- App state (DAT_00619958 +4) 7: +0xD4 = 0, +0x348 = 0.5, +0x344 = 0.04, +0x32C = 0.55, +0x320 = 0.62, centre 0, then
  FUN_001CA438(FUN_003225A0(DAT_00617980), the same, 0.1). FUN_003225A0(o): 0 when o +0x6AC = −1, else with r =
  DAT_00617988 / DAT_00617990 the trapezoid 4r (r < 0.25), 1 (r ≤ 0.75), 4 (1 − r) (a front-end transition weight).
- Otherwise nothing when DAT_00619B00 = 5 or the session has more than one local player (+0x50 ≠ 1), or the current
  player (FUN_0051A050(DAT_0061B1E0, +4)) has no car (+0x14).
- Zone: the ability kind +0x11C = 0 with state +0x118 = 3; Agro: kind 1 with state 3; slipstream: the vehicle's
  +0x184 record exists and its byte +0x28 is set.
- z (the Zone weight): 0 unless FUN_004B2030(the car's class record DAT_006E0170 + class · 0x1C): with DAT_00619ACC ≠
  −1 its result is (that = 0), else the record's ForceITZ +0xE or class ∈ {0, 2, 6}: exactly the classes whose
  ability is Zone (abilities.md). Then clamp(2 · (player +0x114 − 0.5), 0, 1) (both branches of the Zone test give
  this); player +0x114 is the ability component's (+0xEC) active blend +0x28 (`ability::Gauge::blend`).
- The Agro blend +0x64 += frame time / +0x5C while Agro, else −= frame time / +0x60; clamped to [0, 1].
- s (speed weight) = clamp((vehicle +0xB0 · 2.237 − +0x38) / (+0x3C − +0x38), 0, 1) (m/s → mph).
- k = 1; then the first that applies:
  - z ≠ 0: +0xD4 = 0, +0x344 = 0.04 − 0.03 z, +0x348 = 0.5 − 0.15 z, centre 0, +0x32C = +0x320 = 0.55 + (`m_zoneColor`
    − 0.55) · z;
  - slipstream: q = its +0x24; k = q > 0.8 ? 1 − 5 (q − 0.8) : q / 0.8 · 0.6 + 0.4; +0xD4 = 0, +0x344 =
    `m_sstBlurScale` · k, +0x348 = `m_sstBlurAlpha` (centre and colours as left);
  - Agro blend a ≠ 0: +0xD4 = 0, +0x344 = +0x54, +0x348 = +0x58, centre 0, both colours 0.55 + (`m_agroColor` − 0.55) · a;
  - else: +0xD4 = 1, +0x344 = +0x48 + (+0x4C − +0x48) · 1, +0x348 = +0x50, the centre = FUN_001C96D0: the car's
    position (car +0x18 → +0x34) + 200 m along its normalised body velocity (vehicle +0x68 → +0x0C → +0x40),
    projected by the view-projection (scratchpad 0x700006D0.., after FUN_0052E0C8(0x6BBB70)): (x / w, −y / w);
    +0x32C = 0.55, +0x320 = 0.62.
- w = max(s, a, z); f = +0x44 when byte DAT_00619958 +9 (the pause menu) is set, else 1. FUN_001CA438(w · k, k · f,
  0, glow) when the app state DAT_00619958 +4 is not 3 (the Instant Replay; the pause is +9) or FUN_00514A30(player
  +0x6C): in the replay (DAT_006199F0, the same app object) its camera director +0x44 has a selector +0xFC
  (replay.md section 4) for which FUN_0051EDC8 holds, an on-board shot: the deck's (+0x1E0) current entry is a type 5
  or 6 (FUN_005208D8) and the shot camera's (+0x30) mode +0x98 is 4 or 5 (traced 2026-12-20).

**FUN_001CA438(w, f, fade, glow).** Nothing unless +0x348 · w ≥ 0.001 and byte +0xC8. Render state: target +0x350,
FUN_0052ECB8(0xE, 0x80), ZTST FUN_0052EC98(1), z write and fog off, FUN_0052EEC0(1). Then:
- +0xD4 clear: viewport 256 × 256 on +0x350, texture +0x18, render target +0x24, a sprite copy of the frame (W × H)
  into it at 256 × 256 (FUN_0052AFB0), then FUN_001C9928(fade): a 6-vertex fan with texture DAT_006F4864, colour
  0x7F7F7F and alpha ((fade · 255) + 1) >> 1 (0 in a race, 0.1 in app state 7).
  The fan: centre (0, 0), rim (±1, ±1) with alpha 0x80, FBMSK RGB (alpha only written), Gouraud (PRMODE IIP from
  DAT_00715CAB, set by the immediate-mode defaults FUN_0052F678 → FUN_0052EDE0(1)): +0x24's alpha = fade + (0x80 −
  fade) · max(|x|, |y|), larger towards the edges. The copy's RGBAQ is 0x80FFFFFF halved by FUN_0052AFB0 (texel ×
  0x7F >> 7, alpha × 0x80 >> 7 kept), bilinear.
- +0xD4 set (plain speed): FUN_001DF1A0(+0x38 CLUT, shift +0x54 = 0) fills the CLUT: entry j = clamp((j / 255 −
  `g_motionBlurFadeStart`) / (`End` − `Start`), 0, 1) · 255 truncated; with the file's values j = 0, 1 → 0, 2 → 17,
  3 → 101, 4 → 184, ≥ 5 → 255. The packet: PRIM 0x356, DTHE 0, COLCLAMP 1, XYOFFSET_2 0, ZBUF_2 (the Z buffer +0x80,
  PSM 0x3A Z16S, ZMSK), SCISSOR, TEX0_2 the frame (CT32, TCC, DECAL), TEX1 bilinear, TEST off, FRAME_2 = +0x30. Then
  FUN_001E08E8(TBP of +0x34 + DAT_00614630, glow +0x6C, CLUT +0x38, CBP +0x3C): the CLUT upload; FUN_001DE458 pass 0
  (ALPHA 0x2A = Cs, TEX1 nearest, RGBAQ 0x80808080, TEX0 = the Z buffer's pages read as **PSMT8H** (the high byte of
  each 32-bit word: Z16's upper byte for one pixel of each pair) through the CLUT, CLD 1, 7 × 8 pages into +0x30);
  FUN_001DF3D0 copies Z as CT16 into the +0x34 area shifted 8 pixels in 16-pixel columns (ATST NEVER, AFAIL FB_ONLY)
  and pass 1 reads that copy, so the other pixel of each pair is remapped too (packets 0x69FC00 / 0x6A3C00 from
  FUN_001DDC70 / FUN_001DE358 are block-swizzle sprite lists, 32 sprites of 8 × 8 a page: run through the GS page
  layout, Z16S against CT32, they write each pixel once from its own Z; with Z16's block order they would not). Net: **+0x30 = CLUT[Z16 >> 8]
  in all four bytes per pixel**. Then three FUN_0052AFB0 copies (RGBAQ 0x80FFFFFF halved, flags 0 / 0, bilinear,
  1:1 copies at integer coordinates so each texel averages its 2 × 2 neighbours up and left): the frame (+0x2C, the
  draw buffer) into +0x34's RGB (FBMSK(1, 0)), +0x30 into +0x34's alpha (FBMSK(0, 1)), +0x34 (512 × 448) into +0x24
  (256 × 256, RGBA). So +0x24's alpha is the depth weight: GS Z = 65535 · (1 − depth) for the engine's
  perspective (DAT_0070E5C0 = 65535 for the 16-bit buffer, the viewport's +0x78 / +0x88 = ∓32767.5 from
  FUN_00530F30, offset DAT_00715C90 = 0), so with the chase camera's near / far 1 / 1600 the weight is 255 up to about
  49.6 m and 0 beyond about 118.6 m: near surfaces are blurred, the far city and the sky are not. Last,
  FUN_001C9C78 when byte +0xC9 (set): the cars FUN_0022AEC8 (the traffic draw) listed (DAT_006157DC / E0, at most 8,
  0x540 bytes of node matrices each, weights DAT_006157E8) and the trains (FUN_00213DD0, 0x70E5C8 / DAT_006157B4, at
  most 4) drawn into +0x24 with the scene's camera; the lists are then emptied (also by the traffic's and trains'
  restarts), so they keep their first entries while the plain path does not run.
  - Listed in app state 2 only, when the car is drawn: f = clamp((|v − the player's body velocity| · 2.2369 − 20) /
    100, 0, 1) < 0.98; a traffic car within 40 m of the camera and above 10 mph (its velocity FUN_0022AAE0), a train
    car with its distance less the half length (type +0xF0) under 40 m, at any speed. Both renderers' lists draw the
    latest added object first.
  - Every material draws with glow +0xCC (DAT_00615D80, `motion_blur.shadert`: `lighting none`, `ps2blend 0 0 As Cs 0`,
    texture +0xD0 `none` = white, alpha 0x80), base colour (0, f, 1 − f, f) with the alpha byte ((f · 255) + 1) >> 1,
    and the state DAT_70000084 = 8 (FBMSK: **alpha only**), _70 = 1 (ATST ALWAYS), _78 = 1 (ZTST ALWAYS), _7C = 0 (no
    z write; FUN_002AD1D8). So a car's weight replaces the depth weight wherever it draws, also behind other things: a
    car moving with the player is not blurred, one passing at 118 mph or more keeps the depth's weight.
- Both: viewport 512 × 448, texture +0x24, normal blend FUN_0052ECB8(0, 0x80), the zoom layers. For i = 1..+0x340:
  d = i · +0x344 · f; for each screen corner c of (−1, −1), (−1, 1), (1, −1), (1, 1), u = normalise(centre − c), the
  outer set c + u · d and the inner set c − u · d; colour = +0x32C + (+0x320 − +0x32C) · (1 − w) in RGB (× 255 bytes),
  alpha α_i: with +0xC7 clear α_i = +0x348 · w · (1 − (i − 1) / (N + 1)) and each set is a 4-vertex strip
  (FUN_00530200(4, 4), UVs 0..1); **with +0xC7 set (the constructor's value)** α_i = +0x348 · w · (1 − {0.2, 0.4,
  0.6, 0.8, 1.0}[i − 1]) (table 0x63C978) and each set is a GS sprite between its corners 0 and 3, mapped to
  (x + 1) / 2 · 512 and (y + 1) / 2 · 448 plus the frame offset, UV 0.5..255.5, sent as 32 scissored 16-pixel columns;
  a layer is drawn when α_i > 0.01, its alpha byte ((α_i · 255) + 1) >> 1. So the fifth layer never draws. The
  sprites: texture +0x24 with TCC 1 (FUN_0052BDD0 sets bit 34 unless the format is 2), MODULATE, RGBAQ RGB bytes
  (int)(colour · 255) & 0xFF (not halved), FBMSK(1, 0) (the frame's alpha kept), ZTST ALWAYS, Z 65535. As = texel
  alpha × vertex alpha >> 7 stays below 0x80.
- Then fog on, the camera +0x354 restored.

**Port.** `mc3::senseofspeed` runs FUN_001DC108 (the tune, the glow fields that persist between frames, the Agro
blend advanced in the tick on the world step) from the gauge (Zone kind and `blend`, Agro active), the car's
slipstream (`firing`, `charge`), speed, position and body velocity and the view's camera; `mc3_render::sos` draws it
for one view covering the frame (`Frame::sense_of_speed`): the scene pass ends before the car bodies' step (where the
colour filter, slot 12, now also draws), a source pass builds +0x24 (256 × 256) from the frame so far and the depth
buffer as above and then the listed cars and trains (`sos::Mover`, from `senseofspeed::MoverLists`), and the resumed
scene pass draws the layer sprites (normal blend, RGB only). In the front end `SenseOfSpeed::front_end` runs with the
camera path's weight (`fecam::FeCamera::blur_weight`). PC only: the sampling at other sizes than 512 × 448 and with
MSAA (GU-130).

## Starfield (`.mcstarfield`)

Never drawn (F-25): the sky hat's starfield object (+0x94, vtable 0x6252A8) has no draw method and no other reader
of sky +0x94 or of its `m_sizeMod` / `m_colorMod` (+0x17C4 / +0x17D0) exists; the files are read and nothing more.

## Sun and car-light glows: `tune/effects/<city>_<time>_<weather>.mcglow`

54 files, an `mcGlow` tune (registration FUN_0024D8B4 area, 43 fields): the sun disc (two colours with alpha, two
sizes, elevation and rotation, `m_numDownSamples`) and the star / glow sprite sizes and colours of the car lights
for the player, ambient traffic (`…Ambient`) and opponents (`…Opponent`, with separate alphas). The files' four
`m_ambientHeadlightColors_<n>` lines are not read: the name does not occur in the executable. Drawing them belongs
to R-12 (car lights) and R-15 (sun / flares).

| Field | Type | Offset |
|---|---|---|
| `sm_distMod` | f32 | +0x2B8 |
| `sm_fov` | f32 | +0x2B0 |
| `sm_currentBrightVal` | f32 | +0x20 |
| `sm_currentFoggyVal` | f32 | +0x1C |
| `m_sunColor1` | vec4 | +0x70 |
| `m_sunColor2` | vec4 | +0x80 |
| `m_sunSize1` | f32 | +0x90 |
| `m_sunSize2` | f32 | +0x94 |
| `m_sunElevation` | f32 | +0x9C |
| `m_sunRot` | f32 | +0x98 |
| `m_numDownSamples` | int | +0xA0 |
| `m_tailLightStarSize` | f32 | +0x148 |
| `m_tailLightGlowSize` | f32 | +0x14C |
| `m_brakeLightStarSize` | f32 | +0x150 |
| `m_brakeLightGlowSize` | f32 | +0x154 |
| `m_tailLightStarSizeAmbient` | f32 | +0x1DC |
| `m_tailLightGlowSizeAmbient` | f32 | +0x1D8 |
| `m_brakeLightStarSizeAmbient` | f32 | +0x1E4 |
| `m_brakeLightGlowSizeAmbient` | f32 | +0x1E0 |
| `m_headLightStarSize` | f32 | +0x158 |
| `m_headLightGlowSize` | f32 | +0x15C |
| `m_headLightColor` | vec4 | +0x250 |
| `m_tailLightStarSizeOpponent` | f32 | +0x168 |
| `m_tailLightGlowSizeOpponent` | f32 | +0x16C |
| `m_tailLightGlowAlphaOpponent` | f32 | +0x170 |
| `m_tailLightStarAlphaOpponent` | f32 | +0x174 |
| `m_brakeLightStarSizeOpponent` | f32 | +0x178 |
| `m_brakeLightGlowSizeOpponent` | f32 | +0x17C |
| `m_brakeLightGlowAlphaOpponent` | f32 | +0x180 |
| `m_brakeLightStarAlphaOpponent` | f32 | +0x184 |
| `m_headLightStarSizeAmbient` | f32 | +0x1D0 |
| `m_headLightGlowSizeAmbient` | f32 | +0x1D4 |
| `m_turnSignalStarSize` | f32 | +0x160 |
| `m_turnSignalGlowSize` | f32 | +0x164 |
| `m_tailLightGlowColor` | vec4 | +0x210 |
| `m_tailLightStarColor` | vec4 | +0x220 |
| `m_brakeLightStarColor` | vec4 | +0x270 |
| `m_brakeLightGlowColor` | vec4 | +0x260 |
| `m_tailLightGlowColorAmbient` | vec4 | +0x230 |
| `m_tailLightStarColorAmbient` | vec4 | +0x240 |
| `m_brakeLightStarColorAmbient` | vec4 | +0x290 |
| `m_brakeLightGlowColorAmbient` | vec4 | +0x280 |
| `m_turnSignalColor` | vec4 | +0x2A0 |

## Car light flares (traced 2026-12-02)

The car draw FUN_002FD818, pass 4, calls FUN_00310BE8(fadeA = car +0x1C4, fadeB = car +0x148, car +0x14C, car +0x144, car +0x108, lights = car +0x29C, car) (the
neon follows in the same pass). The lights object holds four groups of bone indices (into the pose matrices
car +0xD0 → +8, 0x30 bytes per bone; the bones are the car's `glow_*` bone tags, car-definition.md "Skeleton"):

| Count / indices | Colour | Alpha | Sprite sizes (a1, a2) |
|---|---|---|---|
| +0x90 / +0x94 | lights +0xC0..+0xCC (RGBA) | × fadeA | 0.5, 5.0 |
| +0x170 / +0x174 | white (1, 1, 1) | fadeA | 0.5, 5.0 |
| +0x2B0 / +0x2B4 | red (1, 0.1, 0.1) | (fadeA + fadeB) / 2 | 0.5, 5.0 |
| +0x1D0 / +0x1D4 | (0.8, 0.8, 0.2) | fadeA / 2 | 0.25, 2.5 |

Groups are drawn only above 0.01. The groups are filled at setup by FUN_0030EF58 from the car's bone tags
(FUN_00302418 looks a name up; patterns at 0x64BCE6..). Since the draw reads the posed worlds, a light whose bone
hangs from a moving bone (the pop-up headlights' `glow_headlight*` / `glow_hibeam*`) follows it (car-definition.md
"Other bone writers"; `CarLights::pose`):

| Group | Tags | Drawn by FUN_00310BE8 |
|---|---|---|
| +0x90 | `glow_headlight%d` | yes (car colour × fadeA) |
| +0x140 | `glow_hibeam%d` | no |
| +0x170 | `glow_foglight%d`, `glow_frontfoglight%d_%d`, `glow_brushguardfoglight%d_%d` | yes (white) |
| +0x1D0 | `glow_side%d`, `glow_frontside%d_%d`, `glow_rearside%d_%d` (a byte per light: 1 if the tag has `_r`, 2 if `_w`, else 0) | yes (amber) |
| +0x280 | `glow_taillight%d`, `glow_swaptaillight<kit>_%d` | no |
| +0x2B0 | `glow_brakelight%d`, `glow_swapbrakelight<kit>_%d` | yes (red) |
| +0x440 | `glow_reverse%d`, `glow_swapreverse<kit>_%d` | no |
| +0x2E0 | `glow_thirdbrakelight` | no |
| +0x2F4 | `glow_coplight%d` (flags from `_r` / `_w` / `_b`), then `glow_lflasher%d`, `glow_rflasher%d`, `glow_lightbar%d` | no |

`<kit>` is the car's selected taillight kit (customisation +0x12BC). The fades (car draw object, constructor around
0x2F6500):
- fadeA = +0x1C4, the lights level: each frame (0x2FCC8C) it moves towards the flag +0x1C0 (1 or 0) by
  (target − fadeA) · 10.5 · dt (dt = DAT_00618E20, 1/60). The flag is set to 1 at construction (0x2F66C8). The garage
  update clears it every frame while the car stands (0x3321BC) and the drive-out FUN_00332090 sets it, so the shown car's
  lights are off until it leaves (ported 2026-12-21). The writers at 0x415D70.. are not traced. The levels
  also light the lenses (vu1.md "The car's light levels").
- fadeB = +0x148, the brake light level (FUN_002F82D8): while the car's input +0x74 (brake) is above 0.001 it rises
  by (1 − fadeB) · 0.3 per frame (+0x150 = 0.3, set at construction; > 0.99 snaps to 1), otherwise it decays by
  fadeB · 0.3 (< 0.01 snaps to 0). +0x14C is the reverse-light level, rising the same way while the vehicle's
  transmission (+0x14) is in gear +0x14 = 0, reverse (the same gear field as the HUD's gear digit, 0 R / 1 N / 2..
  first.., and the gear-shift sound, FUN_002ECA08). So the brake flares' alpha (fadeA + fadeB) / 2 is half with the lights on and full when braking.

FUN_00255CD8(a1, a2, car +0x108, 0, mcGlow DAT_00615B10, count, matrices, colours,
1) emits one record per light: the bone matrix, the colour with alpha × (city +0x148 + (1 − city +0x148) · 0) (the
fourth argument is 0 here), the sizes, the distance to the glow manager's eye (mcGlow +0xD4..+0xDC), flags 0x10 /
1, then FUN_002541B0 and FUN_00251AA8(mcGlow, record, 0x80, 1) add and draw it.

**What FUN_00255CD8 draws (traced 2026-12-06): road reflections.** Its record: the bone matrix (rows +0x40..,
position +0x64), only colour 3 (+0x30) = the light colour with alpha × city manager +0x148 (parFileIO +0x108
`m_roadShiniess`; the fourth argument 0 drops the other term), +0x80 / +0x84 = a1 / a2, +0x88 = car +0x108, the
distance to the eye +0xA0, +0xA4 = 1 (directional: FUN_002541B0's facing against the bone's z row, cut at mcGlow +0x2B0
= 0.4), +0xA5 = 1, +0xA7 = 0x10. FUN_00251AA8 is called with its last argument 1, so a flag-0x10 record only adds an
entry to the reflection list (mcGlow +0x129C0, 32 bytes, ≤ 500 a frame, count +0x64) and returns: x / z of the light,
y = +0x88 − s, +0x0C = 0, +0x10 the colour (RGB of colour 3, alpha (colour 3 alpha · intensity)·255 halved), +0x14 =
s, +0x18 = w, +0x1C = −π/2, where w = a1 · `m_reflectionWidthMod` (manager +0x160 = parFileIO +0x120) and s = lerp(a2 ·
`m_reflectionHeightMod` (+0x164 = parFileIO +0x124), w, |mcGlow +0xCC|) (+0xCC is the eye matrix's third row y,
FUN_00255C08 copies the camera's rows +0xB0..+0xDC); a light whose +0x88 is above the eye (mcGlow +0xD8) is not
added. FUN_00253F48 draws the list: texture mcGlow +0x140 (`fxltglow_dry_weather`), blend FUN_0052ECB8(2, 0x80)
(additive), through the VU sprite program FUN_0031E7D8 / FUN_0031EB30 in batches of 32 (the program GU-53 also
waits on). Car +0x108 is the y of the car draw object's ground frame (FUN_002F7F80: the probe from the car + 0.5 to
− 3 m, hit point + 0.05; the neon uses the same frame), and program 4 (vu1.md) spans ±(+0x14) along the view right and
±(+0x18) along its up, turned by +0x1C = −π/2: so each light casts a streak s tall and w wide centred s below the road
height, i.e. hanging down from the road surface under the car. Ported: "The road reflection list" above.
**The lamp glows (FUN_0030FE30, traced 2026-12-06).** The car draw calls FUN_0030FE30(fadeA +0x1C4, fadeB +0x148,
reverse +0x14C, high beam +0x144, lights +0x29C, car) at 0x2FDBBC, in its pass 0x400 (FUN_00310BE8, the lamp meshes, is pass 4); it emits glow records
(FUN_00250770 defaults: colours 2 / 3 white) through per-group emitters, each record faced (FUN_002541B0) and queued
(FUN_00251AA8(manager, record, 0xC0, 1)); `local` = the car is the local player's (owner +0x5E clear and +0x5D the
player index):
- headlights +0x90 (lights colour +0xC0, alpha × fadeA) and, without the cop lights on (+0x34), high beams +0x140
  (colour +0x160 = white, alpha × +0x144) through FUN_002546B8: colours 0 and 1 = colour × `m_headLightColor`, star
  +0x70 = `m_headLightStarSize`, soft +0x74 = `m_headLightGlowSize` · 0.85, +0xA8 0.03, directional, flags 7 (0x27
  local), with mcGlow +0x2B0 = 0.4 and DAT_00615B14 = 300 around the calls; fog lights +0x170 (white × fadeA) through
  FUN_00254998: the same with star · 0.5, soft · 0.4, +0xA8 0.04. With the cop lights on the left / right high-beam
  halves (+0x40 / +0x44, the high beams with bone x < −0.1 / > 0.1) take the lights colour +0xC0 with alpha × +0x38
  / +0x3C, and the flashers +0x3A0 (`glow_lflasher%d`) / +0x3D0 (`glow_rflasher%d`) their own colours with the same
  levels, all through FUN_002546B8;
- tail lights +0x280 FUN_00255068(fadeA · 0.5, 0), brake lights +0x2B0 (fadeA, fadeB) and the third brake light +0x2E0
  (0, fadeB): with (a, b), colour 0 = lerp(`m_tailLightStarColor`, `m_brakeLightStarColor`, b), colour 1 = lerp(the
  glow colours, b), the alphas lerped the same way (other cars: colour 1's from +0x174 / +0x184, colour 0's from
  +0x170 / +0x180) × a, star / soft = lerp(the tail sizes, the brake sizes, b) (+0x148.. for the local car, the
  `…Opponent` sizes otherwise); flags 2, or 3 when colour 0's red > 0.004, | 0x20 local; directional, `sm_fov` cut;
- reverse lights +0x440 FUN_00254C80(+0x14C): colours (0.5, 0.5, 0.5, level), sizes 0.35, flags 3;
- side lights +0x1D0 FUN_00254E98(fadeA, colour DAT_006BEC10[byte +0x88]): the colour with alpha × fadeA, sizes 0.25,
  flags 2, facing cut −0.5. DAT_006BEC10 (set by the lights constructor FUN_0030EBD8): (1, 1, 0.2), (1, 0.1, 0.1), (1,
  1, 1), then (1, 1, 0.2), (1, 0.1, 0.1), (0.7, 0.7, 1), (0.3, 0.3, 1) (the last four for the cop lights);
- cop lights +0x2F4 (`glow_coplight%d`) with +0x34 set: FUN_00255458(1.0, 0, 0, 0, manager, bone, colour +0x320..,
  1, 0x27, 0xC0): colours 0, 1 and 3 the light's, star and soft size 1, directional, flags 0x27, the file's cut.
The cop colours come from the suffix of the tag's bone name (the tag `glow_coplight0` names the bone `glow_coplight0_b`;
FUN_0030EF58 reads the name's last two characters): `_r` DAT_006BEC50 (1, 0.1, 0.1), `_w` DAT_006BEC60 (0.7, 0.7, 1),
`_b` DAT_006BEC70 (0.3, 0.3, 1), otherwise DAT_006BEC40 (1, 1, 0.2); the side lights' byte uses `_r` / `_w` the same
way. The exporter writes such a bone under its own name as well (`extras.mc3.exhaust`). FUN_0030FC08, with +0x34:
t = DAT_0070E524 · 70 mod 18π, +0x38 = 1 − (cos t · 0.5 + 0.5) for t < 6π else 0, +0x3C the same at t + 9π; each
cop-light bone's pose matrix turns by dt · 15 about y (FUN_0023F0F8), so the directional beacons sweep; +0x30 steps by
dt · 9 up to the `glow_lightbar%d` count + 1 (+0x400; no ported reader). +0x34 is written by FUN_0030FBD0(lights, on)
(only when a cop group exists): FUN_002F75C0(car, on) from the cop path (0x4123B8: on in its pursuit states 6 / 7,
with the siren FUN_002D1AC8; off otherwise) and FUN_002F75E0 (toggle) from FUN_002F7608 on a HEADLIGHTS press.
Groups draw only above a level of 0.01. FUN_0030FC08 (per frame) sets lights +0xC0 = +0x10 (1, 0.9, 0.8, 1) or, with
`m_hasXenonHeadlights` (customisation +0x11ED, `default.mccarcustom`), +0x20 (0.84, 0.84, 1, 1), and runs the cop
flash cycle. The high-beam level +0x144 rises like the brake level while +0x13E is set: FUN_002F7608 writes the
HEADLIGHTS action's held state there (and to the car's +0x308 → +0x148). Ported (`glow::CarLights::lamps`,
`LampTune`, `set_cop` / `update_cop`; the player's car and the opponents; the beacons turn about their own y row,
the sign of FUN_0023F0F8's turn not checked).

**Which lights a car has (FUN_0030EF58, traced 2026-12-06).** The tag patterns at 0x64BCE6.. are tried per index and
looked up with FUN_00302418; the kit-specific ones take their kit number from the car's customisation record (the
third argument): `glow_headlight%d` (0..7) → +0x90; `glow_hibeam%d` (0..3) → +0x140, also split by the bone's x into
left (< −0.1, +0x40 / +0x48) and right (> 0.1, +0x44 / +0x68); `glow_foglight%d` (0..3), then
`glow_frontfoglight<kit +0x1184>_%d` and `glow_brushguardfoglight<kit +0x119C>_%d` (0..3 each) → +0x170;
`glow_side%d` (0..7) and `glow_frontside<kit +0x1184>_%d` → +0x1D0 with the `_r` / `_w` byte; the tail, brake and
reverse groups use the taillight kit +0x12BC. The stock 350Z has only `glow_headlight0/1`, `glow_hibeam0/1`,
`glow_side0/1`, `glow_reverse0/1` and `glow_thirdbrakelight` without a kit; its brake, tail and fog lights all come
from kit tags (`glow_swapbrakelight0..10_*`, `glow_frontfoglight3/6/18/20_*`, …). So porting the reflections needs
the customisation record's kit fields (+0x1184, +0x119C, +0x12BC: the selected front bumper / brush guard / taillight
parts) and the lights colour +0xC0. Resolved 2026-12-06: FUN_002C6678 copies them from the part record bytes +0x20 /
+0x21 / +0x2A / +0x2C, which by order and type are the `.carcfg` keys `FrontBumperIdx`, `RearBumperIdx`,
`BrushGuardIdx` and `TaillightGeomIdx` (+0x26 the `CarbonFiberHood` bool, +0x27 `BlowerIdx` stored − 1 fit the same
order); the reset (0x2C5810) leaves them 0, so the stock 350Z gets `glow_swapbrakelight0_*` and `glow_frontside0_*`.
Ported (`glow::CarLights`, the exporter now carries the `glow_*` tags in `extras.mc3.exhaust`): the fog, brake and
side groups, their fades and the reflection sprites. The sprites are depth-tested (FUN_00253F48's FUN_0052EFE0(0)
clears only DATE; FUN_0052F360 always sets ZTE) and hang below the road surface, so they show only where the road
lets the space under it through (the reflective road pass, `city_reflect_ci`, not ported: with the port's opaque
roads they are hidden; since R-16 phase 4 shows them). The headlights (+0x90) take the lights colour +0xC0 (since
2026-12-13).

Glow record (FUN_00250770 initialises it): +0x00 / +0x10 / +0x20 / +0x30 four RGBA colours (white), +0x40 / +0x4C /
+0x58 the x / y / z axis rows and +0x64 the position, +0x70 / +0x74.. sizes (the caller's a1 / a2 at +0x80 / +0x84;
defaults 2 and 10), +0x9C intensity, +0x98 size scale, +0xA0 distance, +0xA4 directional, +0xA5 min-size clamp,
+0xA6, +0xA7 flags, +0xA8 0.02.
- FUN_002541B0 (facing): with +0xA4 set, facing = (−(eye direction · z axis) − mcGlow +0x2B0) / (1 − mcGlow +0x2B0);
  at or below 0 the glow is dropped (intensity 0); intensity = min(1, facing); size scale = (+0xA5 ? max(0.25,
  facing) : 1) × max(1, 0.025 · distance); the position moves 0.5 m towards the eye.
- FUN_00251AA8 (queue): skipped when intensity < 0.001 or the frame's list is full (350 / buffers); flag 0x40 calls
  FUN_002514F0; flag 0x80 queues the glow (0xB0-byte entries at manager +0x2D0: the colours, axes and position,
  sizes, intensity, distance); with record flag 0x10 (car lights) it also adds a far point (up to 500 per frame) with
  size lerp(a2 · city +0x164, a1 · city +0x160, |manager +0xCC|) and colour = colour 3 × intensity; glows beyond
  DAT_00615B14 / 2 add a distance sprite and fade, and beyond 300 m (or DAT_00615B14) none is queued; the colours'
  alphas fade by 1 − distance / DAT_00615B14; the base size is +0x70 · 0.25 · distance · manager +0x2B4 ·
  (1 − 0.75 · min(1, distance / 100)) unless +0xA6. The queued lists are drawn by the manager later.
- FUN_00251AA8 in detail (2026-12-06), d = record +0xA0, B = DAT_00615B14 (300 by default and for the
  checkpoint glows), k = mcGlow +0x2B4 = tan(camera +0x19C (degrees) · 0.01745 · 0.5), written each frame by
  FUN_00255C08 with the eye +0xD4.. (constructor values: +0x2B0 = 0.4 the directional cut, +0x2C4 = 0.01 the far
  sprite factor, +0x2C8 = 0.003):
  - Skipped when intensity +0x9C < 0.001 or this buffer's count (mcGlow +0x4C[+0x200]) reached 350 / buffers (+0x1FC).
    The buffer count is 2 at construction (0x24CFCC) and then the session's local player count (DAT_00619B10 +0x50,
    0x24D5A8 / 0x24D600); +0x200 is the current view's buffer. The far-sprite list stops at 500 per view (+0x5C[view],
    checked against 500, not 500 / buffers). Ported: `glow::push`.
  - What the caps drop follows the queue order within a view (traced 2026-12-07). The view draw FUN_005116C0 runs
    FUN_00257A78 → the pass loop FUN_0024A810 (passes 1, 2, 4 .. 0x800; in each, the 18 renderer slots
    DAT_00615B08 in order, each whose pass mask +0 has the bit, through vt+0xC / +0x14 / +0x10), then the race's
    marker draw (race vt+0x118 = FUN_003DB608 → FUN_003CB6E8 per marker, at 0x511BF0), then the glow lists'
    draw FUN_00252520. So the queue fills in this order: traffic lamps (the traffic renderer, slot 6, its draw
    FUN_0022AEC8 pass 1; its pass 4 queues the road reflections through FUN_00255EE0, R-16), prop lights (pass
    0x200; their pass 4 reflections FUN_0025A1A8, R-16), car lamps (the car renderer, slot 10, FUN_002FD818 pass
    0x400 → FUN_0030FE30), then the checkpoint glows. A renderer's objects are a list (renderer +0x18, links +0 /
    +4) to which FUN_0024AFE0 adds at the head whenever FUN_0024A1F8(object, 1) adds an object not already
    there, so the latest added draws first. Cars join once, when built (FUN_002F6BF8 at 0x2F6F14), and leave when destroyed
    (FUN_002F67F0, FUN_002C5480); the AI players are built with their racers by FUN_00401D70 (FUN_00402700 →
    FUN_004161F0, whose setup FUN_00416250 calls the player's vt+0x18 = FUN_004167C0, the car setup), in racer order,
    and the local players after them by FUN_00519888 (FUN_00519900 → FUN_00511258 → FUN_0050B660, setup FUN_0050B920
    → vt+0x18 = FUN_0050C098), both from FUN_001A9C38 (0x1AA000, 0x1AA008). So the last local player's lamps queue
    first, then the other local players down to player 0, then the AI racers from last to first. Traffic cars join
    when they start (FUN_00224748 at 0x2241B8 / 0x2249B8; scripted cars at 0x231F38) and leave when stopped
    (FUN_00224A60, FUN_00223DA0), so the latest started queues first. Ported (`Traffic::lamp_cars`, the car lamp
    queue in `main.rs`).
  - Flag 0x40 first runs FUN_002514F0: a second list (up to 128, mcGlow +0x2CC; colour 1 of the record, faded by
    d / DAT_00615B28) used only when city +0x1D0 holds a list with +0x48 set and record flag 0x20 is clear: the car
    environment map's glows, drawn by FUN_005641E8 → FUN_00254130 with `fx_envmap_glow` (vu1.md "The environment
    map"; ported 2026-12-21, `glow::push_env` / `glow::EnvGlows`, GU-126).
  - Flag 0x10 (car lights): a far point (≤ 500, mcGlow +0x64; position +0x64 with y − lerp(+0x84·city +0x164,
    +0x80·city +0x160, |mcGlow +0xCC|), colour 3 with alpha × intensity when +0xA4).
  - B/2 < d < 500: a distance sprite (pass 5 list, ≤ 500): position +0x64 raised by +0x8C, colour 0's RGB with alpha
    colour 0 alpha · (d − B/2)/(B/2) (· intensity when +0xA4), clamped at full beyond B; size mcGlow +0x2C4 · d · k ·
    (1 − min(1, d/500)); then nothing more beyond B.
  - Beyond 300 m nothing is queued. Otherwise the 0xB0-byte entry (mcGlow +0x2D0 + 0xB0·n): colours 0..3 at
    +0x2D0.., axes +0x310.., position +0x334 (record +0x64), +0x374 / +0x375 / +0x377 the record's +0xA4 / +0xA5 /
    +0xA7, +0x376 = +0xA6. Without +0xA6: star size +0x340 = +0x70 · 0.25 · d·k · (1 − 0.75·min(1, d/100)) and
    +0x378 = +0xA8 + d·k · (0.05 − 0.034·min(1, d/100)); with it +0x340 = +0x70 and +0x378 = +0xA8. Colour 0, 1 and 2
    alphas × (1 − min(1, d/B)). +0x344..+0x364 = record +0x74..+0x94 (soft-point size +0x344 = +0x74, cone size +0x34C
    = +0x7C, y raises +0x35C / +0x360 / +0x364 = +0x8C / +0x90 / +0x94), +0x368 = size scale +0x98, +0x36C =
    intensity +0x9C, +0x370 = d. The per-pass counters count flag 1 (star or, with +0xA6, glowstar), 2 (soft point),
    8 (cone), 4.
- The manager (constructor around 0x24D5A0, FUN_00521ED0 texture lookups) holds `fx_hlight_glow` +0x128,
  `fx_starpattern` +0x12C, `fx_glowcone` +0x138, `fx_glowstar` +0x13C and `fxltglow_dry_weather` +0x140.
- FUN_00252520 draws the lists: it sets the sprite render states (FUN_0052EC30 / 0052EE00 / 0052ECB8(2, 0x80) /
  0052EC98(2) / 0052EE80(0)), draws one pass with texture +0x128 and one with +0x12C, builds per-glow billboard
  corners from the camera matrices DAT_00615B2C / 30 / 34 and each entry's sizes (+0x340 · scale, +0x378), and emits
  two-triangle strips (FUN_00530200(5, 6)) with the entry colour × intensity (halved for the GS). With manager
  +0x120 clear nothing is drawn and the frame's counters reset. Otherwise, after FUN_0024CB38 / FUN_00250870 fill a
  frame parameter block (global tint RGBA, sprite scales) from manager +0x10..+0x20:
  - Pass 1, entries with flag 2: point sprites through the batcher FUN_0052D098 (≤ 110 per batch) with
    `fx_hlight_glow`: position = entry +0x334..+0x33C with +0x360 added to y, size = +0x344 × the frame scale, colour =
    colour 1 (+0x2E0) × the frame tint × intensity (+0x36C).
  - Pass 2, entries with flag 1 and +0x376 clear: camera-facing quads (two-triangle strips, FUN_00530200(5, 6))
    with `fx_starpattern`, the corners built from the camera axes (scratchpad 0x70000610 / 0x70000620, the camera's x / y
    rows) rotated about its z row (0x70000630, the backward axis) by DAT_00615B2C / 30 / 34, size +0x340 × the frame scale and +0x378; colour = colour 0
    (+0x2D0) × the frame tint × intensity, halved per component for the GS.
  The frame parameter block is a `glowCondition` tune (vtable 0x625160, 0xD0 bytes; FUN_0024CA78 defaults,
  registration FUN_0024CC98): `softGlowMultiply` vec4 +0x20 and `softGlowScale` +0x30 (pass 1's tint and size scale),
  `starMultiply` +0x50 and `starScale` +0x60 (pass 2's), `coneMultiply` +0x80 / `coneScale` +0x90 and
  `stripeMultiply` +0xB0 / `stripeScale` +0xC0 (defaults 1, offsets zero). FUN_00250870 builds it each frame by
  blending (FUN_00250F50: per-field lerp, FUN_00250938) the two conditions the manager names at +0x1C / +0x20 with the
  weights +0x10 / +0x14 / +0x18. The conditions are `tune/effects/<name>.glowcondition` (13 files, small-tunes.md: `_foggy`
  and `_midnight_clear` for atlanta, detroit, sd, tokyo, pal and test2, plus `detroit_bright`), e.g. Atlanta midnight clear: softGlow 1.5 × (1, 1, 1, 0.54), star 1.0 × (1, 1, 1,
  0.63), cone 1.0 × (1, 1, 1, 0.46), stripe 1 × 1. Selection (FUN_0024D778(manager, city, time, weather)): the manager (constructor FUN_0024CE10) loads
  `<city>_<time>_<weather>.mcglow` and three conditions by `%s_%s` (FUN_0024CDC8): +0x18 `<city>_midnight_clear`,
  +0x10 `<city>_foggy`, +0x14 `<city>_bright` (a missing file keeps the FUN_0024CA78 defaults: multipliers 1, scales
  1). Per frame FUN_00250870 blends A = lerp(midnight, foggy, `sm_currentFoggyVal` +0x1C) and B = lerp(midnight,
  bright, `sm_currentBrightVal` +0x20) and averages them (FUN_00250938: (A + B) / 2 per field). The weights come from
  the variant's `.mcglow` (e.g. Atlanta midnight clear foggy 0.5, Detroit dawn clear 0.25, San Diego dusk rainy 1.5 —
  past 1, so the lerp extrapolates; bright 0 in these).
  Star geometry (pass 2): each glow draws two 6-vertex triangle strips (one per axis pair), centre C = entry +0x334
  with +0x35C added to y: C, C − A, C + B, C + A, C − B, C − A with UVs (0, ½), (1, ½), (0, 1), (1, ½), (0, 0),
  (1, ½); A = an axis × (+0x340 · `starScale`), B = a second axis × +0x378 (written to 0x6BDA38 / 0x6BDA48), the two
  axis pairs being the camera right / up axes (scratchpad 0x70000610 / 0x70000620) rotated about the camera's z
  row (0x70000630, pointing behind the camera) by FUN_0023F8B8 (a row-vector axis-angle matrix, v·M: right-handed,
  so a positive angle turns right toward up) with the static angles DAT_00615B2C = 0.1, DAT_00615B30 = 0.648 and DAT_00615B34 =
  −0.609 rad (never written; the first strip uses the first angle, the second the second). The centre vertex has the
  colour with its alpha, the outer five the same RGB with alpha 0 (GS colours halved), so each star fades from its
  centre.
  - Pass 3, entries with flag 1 and +0x376 set: point sprites with `fx_glowstar` (+0x13C): colour 0 ×
    `starMultiply` × intensity, size +0x340 × `starScale`, position raised by +0x35C.
  - Pass 4, entries with flag 8: point sprites with `fx_glowcone` (+0x138): colour 2 (+0x2F0) × `coneMultiply` ×
    intensity, size +0x34C × `coneScale`, position raised by +0x364 (which the pass also adds to the entry's y
    first, so the sprite sits at y + 2 · +0x364).
  - Pass 5: the far points queued by FUN_00251AA8 (positions +0xFB80, colours +0xF380, flags +0x11AC0) in one point
    batch (FUN_0052CD60) with `fx_hlight_glow`.
  - The point-sprite colours (passes 1, 3, 4 at 0x2529E0, 0x25391C, 0x253C78, and the far points' colour FUN_00251AA8
    packs at 0x251C80; traced 2026-12-21, corrected the same day, GU-179): the EE packs each RGB byte as c · 255 masked
    to 8 bits (`andi 0xFF`) and the alpha byte as (a · 255 + 1) / 2; VU1 program 21 then halves the RGB (0x51 `loi
    0.5`, 0x52 `muli.xyz vf28, vf28`, 0x6F `ftoi0`) and keeps the alpha, so the GS gets (c · 255 & 0xFF) >> 1, and a
    white sprite draws its texture at 127 / 128. The star fans of pass 2 halve their RGB on the EE instead (`srl 1` at
    0x253184; the immediate renderer does not halve). Ported (`glow::gs_sprite`).
  - The point-sprite shape (vu1.md "Program 21"): every pass writes rotation and tile 0, so each sprite is a
    view-aligned square of half-size w world units (pass 3 too: ± +0x340 × `starScale`), textured with tile set 1's
    inset (0.05, 0.05, 0.95, 0.95) and its v0 row at the bottom of the screen. Ported (`glow::quad`).
  Then the frame's counters reset and the blend state is restored. No pass binds `fxltglow_dry_weather` (+0x140) or
  the stripe values here.
The lights object's groups and fades are traced above (Car light flares, the lamp glows); the size scale +0x368
(record +0x98) is written at 0x2521D4 and read by none of FUN_00252520's passes.

## Prop light glows (traced 2026-12-07; ported as `mc3::propglow`)

The only glow records with the cone bit (+0xA7 & 8) are the prop lights'. Per view, the prop manager's collection
FUN_0038C520(manager, 1) walks the light-grid cells in a spiral out from the camera's cell (FUN_00257C10), as far as
the largest type draw distance (+0x303C), testing each cell's sphere (centre, radius 40 · 1.4142 / 2, or 40 · 1.4142
for the 3 × 3 around the camera) against the frustum (FUN_0039C5C0), the draw distance of the cell list's first prop
and the occluders (FUN_0039E8E0). The manager is part of the props library (root +8, fixup FUN_0038F3A8, which sets
DAT_006237B0), so its cell lists come pre-built: head array +0x28 (one pointer per light-grid cell, city manager
+0x268 of them; the grid fields are city pck data, city.md "Object light rig"), each instance linked prev +0x00 / next +0x04 with its cell at +0x0A, and the walk radius +0x303C
stored (Atlanta midnight clear 1887.6, San Diego dusk clear 800). The insert FUN_0038D0A8 (also run when a prop moves,
vt+0x54) puts a prop whose radius (type vt+0x1C) exceeds half a cell into cell 0 at the head, and any other into the
cell of its origin, before the first prop whose draw distance is not above its own; every Atlanta midnight clear prop
is in exactly one list, sorted that way. Cell 0 is collected first with cell depth 0 and never walked; the spiral runs
4n² + 1 steps, n = (int)((+0x303C (halved in split screen) + 20) / 40 + 0.5), from the camera's cell (FUN_00257C10:
⌊x / 40⌋ − origin), z first, the arms growing by one each half turn; a walked cell must have index > 0 (FUN_0038D2E8:
−1 outside the grid) and a list, its sphere is the cell centre (FUN_00257D20: ((col + origin) · 40 + 20, 0, …)) with
radius 40 · 1.4142 / 2 (40 · 1.4142 within one cell of the camera's), and its depth is max(0, |view depth| − 40).
FUN_0038CB68(cell depth, list) then collects the list's props in order while fewer than 0x200 are collected:

- the instance's +8 bit 7 must be set (FUN_0038D604 sets it when the prop enters the level);
- a prop whose draw distance D (below) is at most the cell depth − its radius is skipped;
- d = max(0, |view depth of the sphere centre| − radius), the sphere being the type's centre +0xA4 through the
  instance's matrix (FUN_0038EDE0, row vectors) and radius +0xA0; D = type +0x9C (the template loader
  FUN_00395410 sets it to radius · 25 clamped to 100..800) × DAT_00617F58 (1.0), halved with more than one local
  player (DAT_00617F64 = session +0x50 ≠ 1); the prop is skipped unless d < D;
- off screen it is still collected when d < DAT_00617F60 (45) and its type has lights (FUN_0038EDA0 = type +0x97);
- the occluder test on its sphere must fail;
- the fade byte +0x283C is 255 up to DAT_00617F54 · D (0.75 D), else ~(byte)((d − 0.75 D) / (0.25 D) · 255). (The
  byte +0x203C is the mesh passes' fade, 255 up to 0.375 D falling to 0 at 0.75 D.) The three constants are
  initialised data, never written.

The mesh passes (FUN_0038C520 with a pass other than 1 and 0x200, traced 2026-12-13) walk the same list last to
first and skip a prop whose +0x203C byte b is 0, i.e. at d ≥ 0.75 D (F = 0.75 D: 255 up to F / 2, then
(int)((F − d) · 255 / (F / 2))); the others draw through the class vt+0x18 with the per-draw colour register
DAT_70000080 = ((a + 1) >> 1) << 24 | 0xFFFFFF, a = 4b for b < 0x40 in passes 2, 4 and 0x40 (else 0xFF) and, in the
other passes, ~4b for b < 0x40 (else 0). Ported (R-06): the city model draws a library prop's parts (and its break
parts) only when the view collects it with b > 0 (`PropGlows::meshes`); the register's alpha is not applied (GU-124).

Pass 0x200 (FUN_0038C520(manager, 0x200)) goes through the collected props last to first: mcGlow +0xA8 = fade / 256,
then for a type with lights the class draw (vt+0x18 = FUN_0038EC00 for every prop class) → FUN_00396DA8, which calls
FUN_00259FA0 for each light record (class vt+0x2C). The matrix (class vt+0x24): classes 2 / 16 Euler angles +0x20 and
position +0x14 (FUN_003977C0); 9 / 10 / 23 / 24 and 20 a 4 × 3 matrix inline at +0x30 (0x5C32C0, FUN_005C4300);
class 0 (FUN_00391A70) identity x / y rows with the z row (+0x10) and position of the first light whose +0x22 has
bits 3 and 0, else of light 0.

FUN_00259FA0(light record: position +0x00, direction +0x10, definition +0x1C, flags +0x22): only with flags bit 2.
A definition with +0x80 bit 0 (flashing) takes f = cos(DAT_0070E524 · (direction.z + 12) + (x + z) · π · 2.4333334)
(FUN_0041C790 = cos) and draws nothing while f < 0; f scales the definition's `glow_color` +0x40 and `flare_color`
+0x60 (all four components) for the call. FUN_00252300(mcGlow, axes (1, 0, 0), (0, 1, 0), the direction, the position,
definition) fills the record:

| Record | Value |
| --- | --- |
| colour 0 / 1 / 2 | `flare_color` / `glow_color` / `cone_color`, each alpha × mcGlow +0xA8; colour 3 white |
| +0x70 / +0x74 | parFileIO `flare_size` (city manager +0xC8) / `light_glow_size` (+0xBC), each × `flare_size` +0xA4 |
| +0x78 / +0x7C | `cone_size` +0x94 |
| +0x8C / +0x90 / +0x94 | `flare_offset` +0xA0 / `glow_offset` +0x90 / `cone_offset` +0x9C |
| +0x98 / +0x9C | 1 / 1 |
| +0xA0 | the distance to the glow manager's eye (+0xD4) |
| +0xA4 | definition +0x80 bit 1 (directional) |
| +0xA5 / +0xA6 | 0 / 1 (fixed sizes) |
| +0xA7 | 1 `draw_flare` +0x83, 2 `draw_glow` +0x81, 8 `draw_cone` +0x82 |

then FUN_002541B0 and FUN_00251AA8(mcGlow, record, 0xC0, 1); the light's flags bit 3 is set when the entry was
queued (FUN_00251AA8 returns 1), else cleared. Pass 4 of the same draw (FUN_0025A1A8) emits each light's
`reflection_color` +0x70 through FUN_00255EE0 (sizes 2 / 10): "The road reflection list" above (ported).

**Moving props (traced 2026-12-07).** The view depth FUN_0039C5C0 returns is the w row of the view's plane set
(0x700002A0, copied by FUN_0039C71C from the per-view sets 0x700003A0 + 0x80·k that FUN_00531A18 builds: A₀'s w row
is (0, 0, −1, 0) times the view matrix, so w = −z in the view), and both FUN_0038CB68 and the cell walk take its
absolute value: d = |z| − radius, as ported. Each frame FUN_0038CEF0 goes through the props collected for each view
(manager +0x2C counts, +0x3C lists of 0x200) and, for each whose type +0x4D is not 15..29, calls vt+0x44
(FUN_00387F18 for the classes with an inline matrix, vtables 0x62C3A0..): FUN_0038EF00(prop, vt+0x24 matrix) files
it again (FUN_0038D0A8: cell 0 at the head when the type radius vt+0x1C exceeds half a cell, else the cell of the
matrix origin by FUN_00257B98, before the first prop whose draw distance (+0x9C, halved when DAT_00617F64) is not
above its own; −1 outside the grid takes it out of the lists; the unlink is FUN_0038D040) and then places each light
(FUN_00259A10: position = the rows times the definition's +0x18 plus the origin, direction = the rows times +0x24;
the light's cell +0x20 is kept). The move vt+0x54 (FUN_005C3220: copy the 4 × 3 matrix to +0x30) ends in the same
FUN_0038EF00. So a knocked-over street light's glows follow it. Ported (`PropGlows::follow`, from the physics
bodies' poses, `mc3::props::Props::moved`), before the view's collection, on the props the last one collected.

## PC graphics options (PC-03)

The PC setting `effects_quality` controls the frame submitted to the renderer. Level 0 omits framebuffer glow and sense of speed, level 1 submits glow where available, and level 2 retains both existing passes. The garage glow exclusion and renderer view restrictions still apply.

## Display output (the PCRTC merge, GU-178)

After the glow and the present (the 32-bit frame copied into the 16-bit display buffer with DTHE, R-23), the GS
display circuits show that buffer twice. FUN_00529BC8, the only writer of PMODE / SMODE2 / DISPFB / DISPLAY /
BGCOLOR, takes the merging branch when the fade level DAT_00715A2C is 1 and DAT_0061C3A4 is set (1 in the
executable's data; FUN_00528C9C clears it only when DAT_0061C380 = 0): PMODE EN1 + EN2, MMOD, ALP = DAT_0061C3AC
(0x80). With DAT_0061C380 = 2, circuit 2 reads one line down (DISPFB2 DBY + 1, DISPLAY2 DH − 1) and DAT_0061C3A8 = 2
clocks right; the frame flip FUN_005280BC keeps that offset per field (CSR FIELD, 0x528220..0x528238). A PCSX2 race
state's GS registers read PMODE 0x8067, DISPFB1 0x11000, DISPFB2 0x80000011000, DISPLAY1 0x1FF9FF02048290 (MAGH 4),
DISPLAY2 0x1FE9FF02048292. The screen is therefore circuit 1 × 128 / 255 + circuit 2 × 127 / 255: each line mixed
with the next, the lower one 0.4 pixel to the right. Ported under the PS2 look (post.wgsl `ps2_display`; the
sub-pixel shift as a linear mix, an inference).

**Brightness (traced and ported 2026-12-22).** In the game's states the frame is not shown by the default present
FUN_005282E0 (level 127, DAT_006F47E0) but by the hook FUN_001DD580 (FUN_00528B78 → DAT_00715C78; installed by FUN_001A5700
at 0x1A5894, FUN_001A5918 at 0x1A5A04 and FUN_001A6470 at 0x1A6734). It draws FUN_001DCD90 for each view: a copy whose
colour is DAT_00614738[view] (FUN_001DCCF8) = 0.5 + 0.5 × the city file's `Brightness` (parFileIO +0x134, lighting object
+0x174), × 255 cut to a byte, over 128. sd_midnight_clear has 0.298: 165 / 128 = 1.29; 1.28 was measured between the draw
and display buffers. The view table DAT_00614750 is set by FUN_001DCCE0 (0x519A0C, 0x51A874). The black-out FUN_001DCD38
(0x1A2ADC) needs DAT_0061442E, which only 0x1A3B18 writes, with 0. Corrected: earlier notes called this hook dead and the
field unread. Ported in post.wgsl.

## GU-128 lamp brightness after GU-179

The old quarter-size experiment predates the program 21 RGB fix. Rechecked the rival_icons
freeway lamp against the software GS dump, block 0x800 (PSMCT32, 512 by 448). The hidden,
muted sd_midnight_clear run used sd_drag_easy_firstrace_race01, a Jetta, racer 0 parked at
(-675.34, 0.02, -253.87, 104.7) and player at (-679.88, 0.02, -252.95, -77.7), three frames
before capture. Resize 640 by 480 bilinearly to 512 by 448. Take square means independently
around each peak (PS2 241,101 and PC 238,101). This checks brightness, not camera alignment.

| Half-width in pixels | GS RGB | PC RGB |
|---:|---|---|
| 0 | 225 218 240 | 219 216 239 |
| 2 | 174 167 186 | 181 174 190 |
| 4 | 136 124 135 | 140 127 137 |
| 6 | 108 95 102 | 112 98 104 |
| 12 | 71 58 60 | 75 62 64 |
| 20 | 50 40 39 | 55 45 44 |

The largest channel difference is seven levels. The earlier GU-179 port capture differs by at most
one level from the current build at these radii. Keep the traced scale and colour. The regression
test `rival_icons_lamp_star_matches_the_program_21_packet` uses entry 24 and the recorded condition
blend to check the star and soft quad sizes and the expected post-VU colour bytes separately.

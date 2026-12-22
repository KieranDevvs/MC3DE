# `.tex` — texture

Found throughout ASSETS.DAT (1,718 distinct files: city particles, fonts, UI, vehicle parts, effects).
Implemented in `src/MC3DE.Formats/Textures/Texture.cs`; every file on the disc decodes and matches
its expected size exactly.

## Layout (little-endian)

```
0x00 u16 width
0x02 u16 height
0x04 u16 format       see below
0x06 u16 mipCount     >= 1
0x08 u16 flags        1 for most, 0 for fonts; read and not used (FUN_00524920)
0x0A u32 flags2       clamp bits: 0x1 in u, 0x10000 in v; 0x00010001 on the 166 fonts and 9 effects, else 0
0x0E palette          16 or 256 entries x BGRA8 (blue first)
     mip levels       largest first, each max(1, w>>i) x max(1, h>>i) indices
```

| Value | Name | Indices | Palette | Alpha | Count |
|---|---|---|---|---|---|
| 1  | P8  | 8-bit | 256 | used (255 in every file) | 163 |
| 14 | PA8 | 8-bit | 256 | used | 452 |
| 15 | P4  | 4-bit | 16  | used (below 255 in 18 images) | 207 |
| 16 | PA4 | 4-bit | 16  | used | 896 |

- **The format does not decide the alpha** (corrected 2026-12-20): the reader FUN_00524920 loads the palette with the
  same FUN_00524870 for 1, 14, 15 and 16, alpha × 0x80 / 0xFF (DAT_0061C294), into the same 8- or 4-bit image (type
  5 / 6); the paths that would drop it need DAT_0061C28C = 0, which is 1 in the data and never written. The 15s with
  alpha: `hud_messageon*`, `hud_messageoff`, `background_corner_botleft`, `bar_right`, `icon_garage`,
  `illustration_race_tournament`, `ui_typing`.
- 4-bit indices: low nibble is the first (left) pixel.
- Palette entries are **B, G, R, A** (alpha 0-255); corrected 2026-12-07 (GU-39): the PS2 copies of the 27
  `vehicle/shared_texture` images in `shared_tex.ppf` (GS CLUTs, R first) equal these files exactly once red and
  blue are exchanged (alpha × 2 within 1), and `bluespot`, `orangespot` and `navsys_yellowgradient` only have
  their named colours read this way. `Texture.ToRgba` exchanges them. **No PS2 GS swizzling**: no CLUT (CSM1) reordering and no
  pixel block swizzle. The data looks platform-neutral (the archive also contains Xbox files), which
  is convenient for a PC port: textures can be uploaded almost as-is.
- Most textures have a `<name>_proxy.tex` twin: a 16x16 low-detail stand-in, presumably shown while the
  full texture streams in.

## Not yet decoded

- TEXTURE.DAT's city packs (`resources/city/<city>_<time>_<weather>.ppf`, ~58 MB each) use a separate
  container, magic `pf05`, with ~835 entries. Likely many textures in this or a related format.

## Sampling state of loaded `.tex` files (2026-12-20)

A texture object keeps its sampling in the flags word +0x8C, which FUN_0052BDD0 turns into GS registers: CLAMP_1 from
bit 0x1 (clamp u) and 0x10000 (clamp v), TEX1_1 from 0xC0000: 0 nearest, 0x40000 bilinear (0x120), 0x80000 0x0C0,
0xC0000 0x160. FUN_0052B8A0 starts it at 0x40000 (0x60000 for some formats) and adds 0x80000 for a file with
mipmaps; FUN_0052B9F0 ors in the file's `flags2`. So a `.tex` is bilinear, and repeats unless `flags2` clamps it. Textures are
shared by name (FUN_00521ED0), so the last change counts for every user. Changes found (FUN_0052C758):

- The damage meter (0x2752C4), speedometer (0x294620, 0x294C34) and tachometer (0x298C38) clear 0x40000: nearest.
- FUN_002BDB20(font, k) sets a font's pages bilinear (k = 1) or nearest (k = 0) through FUN_00522688, together with the
  pen's − 0.5 (hud.md "HUD text boxes"); a new font has k = 0 (FUN_002BBB10). Fonts are shared by name too
  (FUN_002BB830). `spaceout-bold` ends at 1: the drop counter's setup, which always runs, comes after the timer's (1)
  and the clock's, rank's and lap counter's (0). `smallspace` is 1 (text splashes, lists FUN_005864B0, keyboard heading),
  `fe_font_01_pal` 0; nothing sets the others.

- No caller clamps a loaded file's texture: 0x24E230 ors 0x60000 (filter bits only) into two of its object's
  textures, and 0x1D6928, 0x1DC9B4 and 0x5292A0 (clamp u and v, bilinear) change render targets made by FUN_0052C008.
  So the car environment map's `fx_static_envmap_*` backdrops (`flags2` 0) repeat (vu1.md "The environment map").

Port: `UiSampling::TEX` / `TEX_NEAREST`, `font::smooth`. A GS pixel samples at its whole coordinate and the port's at its centre,
so the game's x − 0.5 is x in the port and its unshifted x is x + 0.5. Not compared with the PS2 game.

The sprite draw FUN_0052AFB0 puts whole pixels into XYZ2, plus half a pixel (+ 8 in 12.4) when its tenth argument is set;
every HUD call (0x2799F0..0x29AC34) passes 0. The orthographic cameras of the HUD, the maps, the labels and Flash
(FUN_00531418) are whole frames without an offset. So bilinear sprites and Flash shapes are sampled half a GS pixel
before the port's pixel centre. The port keeps the corners and moves the sampling instead (`UiSampling::gs`,
ui.wgsl `gs_uv`), so nothing at the frame's edge is uncovered. Nearest ones at whole positions come out the same either
way. Filter: PCSX2's software renderer (GSDrawScanline, read 2026-12-20, the agreed reference) takes u − half a texel
and cuts the fraction to 4 bits (`srl16<12>`, `lerp16_4`); `gs_uv` does the same.
GS lines: its GSRasterizer::DrawEdgeLine lights one pixel per step along the longer axis, the nearest across it, with a
diamond rule for the two end pixels. `gs_line` draws that as a band one GS pixel thick (the end rule is not kept, at most
one pixel at an end).

## Sampling state (TEX1)

Texture objects keep their TEX1 at +0x88 (low word) / +0x8C (high word). Every packed texture read so far (Atlanta's
city pack, `decal.pck`, the car packs) has the same values: LCM 0, MXL = levels − 1, MMAG 1 (bilinear), MMIN 4
(bilinear within the nearest mip level), L 0, K = 0xFC0 (−4.0 in the 1/16 fixed point). FUN_002B7448 builds the
same for run-time textures, MMIN 5 (trilinear) when DAT_00615FE0 is set. With LCM 0 the GS picks the level from
the distance: LOD = log2(1/Q) + K.

**Detail bias** (GU-194, traced 2026-12-22). The city texture class's bind FUN_002B8718 adds DAT_0070FBE4 · 16 to K. The
city update FUN_00257660 sets that to −3.5 with one local player and 0.5 with more (through FUN_002B64D0, which also keeps
2^bias for the streamer's level choice FUN_002B6508). A PCSX2 save of a one-player race holds −3.5 and the bound TEX1
0xFFFFFF88_00000120: **K = −7.5**, so the second level starts 181 m away; in split screen K = −3.5, from 11 m. The vehicle
classes that upload their textures' registers themselves (`carpaint`, `car_window`, `carbon_fiber`, `tire` and the head,
brake, tail and reverse lights: vu1.md) send the stored −4.

The engine's PS2 look (R-23) samples bilinear / nearest mip at that level (round(log2(clip w) + K), clamped to MXL; PCSX2's
GSDrawScanline rounds +0.5) over the stored levels (city textures carry them in the glTF as `extras.mc3.mips`, F-05). The
other lights' classes (third brake light, cop lights) share its material kind and take the −4 as well. The enhanced look
keeps the GPU's own level choice.

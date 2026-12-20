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
0x08 u16 flags        unknown; 1 for most, 0 for fonts
0x0A u32 flags2       unknown; 0, or 0x00010001 (fonts, a few effects)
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

- `flags`/`flags2` meaning (probably wrap/clamp or filtering; fonts set them differently).
- TEXTURE.DAT's city packs (`resources/city/<city>_<time>_<weather>.ppf`, ~58 MB each) use a separate
  container, magic `pf05`, with ~835 entries. Likely many textures in this or a related format.

## Sampling state (TEX1)

Texture objects keep their TEX1 at +0x88 (low word) / +0x8C (high word). Every packed texture read so far (Atlanta's
city pack, `decal.pck`, the car packs) has the same values: LCM 0, MXL = levels − 1, MMAG 1 (bilinear), MMIN 4
(bilinear within the nearest mip level), L 0, K = 0xFC0 (−4.0 in the 1/16 fixed point). FUN_002B7448 builds the
same for run-time textures, MMIN 5 (trilinear) when DAT_00615FE0 is set. With LCM 0 the GS picks the level from
the distance: LOD = log2(1/Q) + K. The engine's PS2 look (R-23) samples bilinear / nearest mip at the GS's level (round(log2(clip w) − 4), clamped to MXL; PCSX2's GSDrawScanline rounds +0.5) over the stored levels (city textures carry them in the glTF as `extras.mc3.mips`, F-05).

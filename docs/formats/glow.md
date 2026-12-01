# Frame-buffer glow (`tune/hdr/*.mcfbglowparams`)

Status: **partial**. The tune fields and the blur-kernel build are traced; the GS pass chain is only mapped in
outline (below), so the engine does not draw the glow yet (R-15).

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
`{x, 0, w}` (12 bytes each) from +0x60, with the count at +0x4C.

## Pass chain (outline only)

- The per-viewport glow state keeps an array of parameter blocks at +0xE0 + index·0x240, with the current index
  at +0xDC and the work-buffer size (256) at +0xD8.
- FUN_001C9398 copies the frame into a 256×256 work buffer (`ALPHA_1` 0xE = copy), then applies two 8×8-texel
  sprites with `ALPHA_1` 0x81 and 0x7F00000069. These are the `m_minLevels` threshold step, but which value goes
  in which register is not traced.
- FUN_001CD4E8 then blurs horizontally into one buffer and vertically into another. For each kept tap it draws a
  sprite offset by `x` texels: the first with copy (`ALPHA_1` mode 0xE), the rest additive (mode 7 = 0x8000000068,
  `Cs·FIX/128 + Cd` with FIX 0x80). The tap weight `w` is not referenced in this path; where it modulates the
  sprites (vertex colour or the GS-packet builders FUN_001C8318 / FUN_001C8608) is still open.
- Last, a full-screen sprite composites the result with mode 7 (additive). `m_horizAlpha`, `m_vertAlpha`,
  `m_baseAtten`, `m_addSmooth` and `m_useFbAlpha` are not yet tied to a register.

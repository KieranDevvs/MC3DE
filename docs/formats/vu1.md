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

## `carpaint_3pass_dc` (program 13)

- The entry table at 0x00..0x0B branches to 0x23, 0x2B, 0x25 and 0x0C.
- 0x0C..0x21 transforms the 4 × 4 matrix at VU memory 4..7 by the rows at 12..15 and stores the result at 20..23.
- The body has `xgkick` at 0x28, then four at 0x176..0x1E4 (one per batch), then 0x1E9, 0x264, 0x266, 0x417,
  0x419, 0x43D, 0x44E and 0x46C. Each `xitop` reads the batch count.
- Not traced further. This is the open part of GU-12 / R-11: how the paint map, the lit vertex colour and the
  three passes combine.

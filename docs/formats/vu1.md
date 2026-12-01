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
    supplies** (texture, blend, test). Mem 40 bit 0 selects a two-pass variant (0x19A).
- 0x127..0x170: optional fog. When mem 40.z bit 0 / vi4 bit 3 is set, the per-vertex fog is (w − mem 32.x) ×
  32.y, clamped to [32.z, 32.w], and written into the vertices' w (`ftoi4`).
- Ruled out as the source of mem 768..779:
  - The `.type` draw FUN_002A64D8 uploads to VU address 0x300 with UNPACK V3-32 (`0x68000300 | 4n << 16`),
    but that is n 4 × 3 bone matrices (memcpy of n × 0x30 bytes, or FUN_0058EBC0's skinning matrices).
  - The constant `ori …, 0x300` at 0x3BAACC is a flag mask, not a VIF code.
  - The pass registers probably use a computed VIF address.
- Open: which register values the EE uploads to mem 768..779 for the car paint passes (texture, ALPHA, TEST).
  That decides how the paint map (%0), lightMap (%1) and envMap (%2) combine (GU-12 / R-11).

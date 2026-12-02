# Car vinyls (`resources/vehicle/decal.pck` + `decal.ppf`)

Read by `mc3_assets::vinyl`. FUN_002CADB0 loads `$/resources/vehicle/decal.pck` (`decal_g.pck` in game mode 5)
with the other shared vehicle packs and keeps its root in DAT_006160CC.

## Tables

Root +0x0C and root +0x08 are arrays `{ptr data, u16 count, u16 capacity}` of 2,569 (0xA09) pointers to 0x10-byte
stream records, indexed by the car's vinyl (car +0x1204; +0x1228 for cops, damage.md):

| Root | Record vtable | Content |
|---|---|---|
| +0x0C | 0x7A2CA8 | clean vinyl (fixup FUN_002CCB10, loaded by FUN_002CB7C0) |
| +0x08 | 0x7AA6E8 | damaged variant (fixup FUN_00524010, loaded by FUN_003B2708) |

A record: +0x00 vtable, +0x04 runtime resource pointer, +0x08 byte offset in the slot, +0x0C handle
`pack << 23 | slot`. FUN_0042CC30 loads nothing when bits 23..31 are clear: 293 vinyls have no damaged variant.
Pack 1 is `resources/vehicle/decal.ppf` (2,426 slots).

## Streamed resource

A 0x20-byte header (+0x00 the load address of +0x20, which the resource's pointers are relative to; +0x0C the
resource size), then the object at +0x20.

**Clean** object: +0x04 → image (vtable 0x7AA6D8): u16 width +4, u16 height +6 (256 or 128; one vinyl, 1644, is
0 × 0 with no texels), 256 RGBA palette entries +8 (PS2 alpha 0..128), +0x408 → texels. FUN_003B2890 decodes them:
a flag byte; when it is non-zero an escape byte follows; then every byte is one palette index, and after the
escape value a count byte gives that many further copies of it. The decoder runs for width × height indices and
reads on past the stream if it ends early (some vinyls' last row comes from the bytes that follow).

**Damaged** object: a texture object, u16 width +0, height +2, +0x0C → width × height raw indices, +0x10 → its
palette. The damage copy (FUN_002C8858) takes only its indices, drawn through the car's recoloured clean palette:
the same artwork plus scratch marks.

## Use

The car's vinyl texture (+0x1808, 256 × 256 PSMT8, 128 × 128 for small, 8 × 8 without a vinyl) receives the clean
indices; its CLUT is the palette with alpha cleared, recoloured by FUN_002CA068 from the car's vinyl colours; damage
copies damaged indices into the hit zones (damage.md). Drawing the vinyl on the body is R-11.

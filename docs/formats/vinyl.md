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

## Info record and colours

The clean object's +0x08 → the vinyl's info (vtable 0x7A2CB8, returned by FUN_002CC440): +0x0C a "keep the palette"
flag, +0x10 / +0x20 the default colours A / B (RGBA floats; vinyl 1: (0.231, 0.134, 0, 1) and (1, 0.693, 0.357, 1)).

Root +0x7C..+0x90 are named colour lists (vtable 0x7A30B8: +0x04 → RGBA floats, +0x08 name, +0x48 → name
pointers, +0x4C count): `chromecolors` (11), `wheelinserts` (11), `calipercolors` (17), `opaquecolors` (11),
`windowcolors` (5), `neoncolors` (11).

The car's vinyl colours (car +0x13C0 A, +0x13D0 B) are set at 0x2C6DF8..0x2C6EE8 from the `.carcfg` block at +0x9C
(car-definition.md): `VinylColorA` / `VinylColorB` index `calipercolors` (root +0x84, FUN_002CC400); −1 means a
custom colour from `VinylColorAX` / `AY` through the colour-wheel conversion FUN_00326D88 (x, y, 1), with alpha
`VinylColorAAlpha` / 100 (likewise B). `UseDefaultVinylColor` → car +0x1208 selects the info's defaults instead.

**Recolour** (FUN_002CA068, `mc3_assets::vinyl::recolour`): unless the info's flag is set, each stored palette entry
(r, g, b, a) becomes, with s = r/255, t = g/255, w = b/255 and per channel c = clamp(A·s + B·t, 0, 1):
rgb = (c + (0.5 − c)·w)·255 and alpha = (c + (1 − c)·w)·a. So red weights colour A, green colour B and blue blends
toward neutral grey (0.5, full brightness on the PS2); with the flag the stored palette is used as is.

**Colour wheel** (FUN_00326D88(x, y, value, out, clamp), `vinyl::color_wheel`; the vinyl colours call it with value
1, clamp 0). With y2 = 2y: when y2 > 255 the result is a grey ramp (y2 − 256)·3 / 255 (clamp: ·1.5 + 100). Otherwise
X = 4x/256 − 1, Y = 4y/256 − 1 (centre (64, 64)), r = |(X, Y)|; hue = 360° − asin(Y / r) (π − that for X < 0; 0 when
r < 0.01; asin is FUN_0041CAD0 through the atan2 series FUN_0041CC00), saturation = 1.95 r, and beyond 1 the
saturation is 1 and the value (1 / 1.95 r)². HSV → RGB is FUN_00244CE8. The colour is then legalised (FUN_00326C98):
FUN_00244E08 measures luma ± the YIQ chroma (rotated 33°); above 1.1 it is scaled by 1.099 / (luma + chroma), below
−0.1 by 0.099 / |luma − chroma|, then clamped to 0..1. A negative value instead derives saturation / value from the
radius' square-cornered ring (r / ((1 − k)·0.42 + 1)) and scales the colour by 0.65.

## Use

The car's vinyl texture (+0x1808, 256 × 256 PSMT8, 128 × 128 for small, 8 × 8 without a vinyl) receives the clean
indices; its CLUT is the palette with alpha cleared, recoloured by FUN_002CA068 from the car's vinyl colours; damage
copies damaged indices into the hit zones (damage.md). Drawing the vinyl on the body is R-11.

In the port, car exports tag `carpaint` materials (`extras.mc3.kind = "carpaint"`); `mc3 --car <vp> --vinyl N`
decodes vinyl N, recolours it with its default colours and binds it as the paint's second pass (scene.wgsl kind 5:
vinyl × 2 × lit colour, blended by vinyl alpha × vertex alpha), following carpaint_3pass_dc pass 2 (vu1.md). Without `--vinyl` the car's `.carcfg` choice applies (`Vinyl`,
`UseDefaultVinylColor`, `VinylColorA/B` read as signed bytes so 255 = −1 = colour wheel, `AX/AY/AAlpha`); `--carcfg
NAME` picks a preset. Vinyl 0 (used by every stock config) is fully transparent: one index 255 with alpha 0.

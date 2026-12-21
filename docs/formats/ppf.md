# `.ppf` — streamed city texture pack (magic `pf05`)

Found in TEXTURE.DAT as `resources/city/<city>_<time>_<weather>.ppf` (~58 MB each; 4 cities x
times x weathers = 268 packs). These hold the city's textures, streamed from DVD while driving.

Status: **container and addressing solved; slot contents not yet decoded.**

> Correction (later finding): slots are general streamed resources, not only textures. Vehicle packs
> (`resources/vehicle/tire.ppf` etc.) contain VIF mesh batches. Their mesh headers live in resident `.pck`
> files. See `car-definition.md`.

## Container

```
0x00  char[4] "pf05"
0x04  u32     count            number of texture slots (e.g. 835)
0x08  u32     0x11000          (purpose unknown; equals a typical slot stride)
0x0C  u32     entries[count]   one per slot
...   zero padding up to the first slot
```

Each entry packs a location in 2 KB DVD sectors, relative to the start of the `.ppf`:

```
sectorOffset = entry & 0x7FFFF          byte offset = sectorOffset * 2048
sectorCount  = entry >> 20              byte length = sectorCount * 2048
```

e.g. `0x02100020` is 0x21 sectors (67,584 bytes) at sector 0x20 (0x10000). Slots are laid out on a
0x11000 stride with the unused tail zero-filled. The game only reads the first 0x3000 bytes as the
header and copies the entry table as-is.

## How the game uses it

Ported knowledge (from the game's loader, functions around `0x0042B640`-`0x0042D140`):

- One pack object per loaded `.ppf`, kept in a global table. It stores the entry table, a per-slot
  pointer to the loaded texture (null when not resident) and the pack's file handle.
- A streaming thread keeps a queue of requested textures and always loads the one **closest to the
  drive's current read position** next (distance in sectors, with a priority weight), to minimise
  DVD seeks while driving.
- A request reads the slot's bytes **directly into a texture object's memory**, then marks it resident.
  So a slot is a ready-to-use in-memory texture image.

## Slot contents (open)

- The first 16 bytes are zero (filled at runtime). The bytes at +0x0D and +0x14 vary per slot
  (e.g. `0x81`/`0x22`, `0x21`/`0x1E`); the rest of the first 0x90 bytes is `0xCD` filler
  (uninitialised memory from an MSVC debug build of the PC-side packing tool).
- Data starts at +0x90. Its entropy profile shows several distinct regions per slot (dense data,
  a near-empty gap, a very dense block, low-entropy tails), and long runs where every 4th byte is
  <= 0x80 (PS2 alpha range). This looks like a block laid out for direct upload to PS2 video memory:
  several textures and/or mip levels at fixed GS addresses, likely in swizzled (GS-native) form.
- Next step: decode the texture object layout the slot is read into (fields at +0x0D/+0x14 and the
  runtime-filled header), then implement PS2 GS PSMT8/PSMT4/PSMCT32 unswizzling.
- Unlike `.tex` in ASSETS.DAT, these are **not** platform-neutral.

## Vehicle pack slots (decoded)

Vehicle packs (`resources/vehicle/*.ppf`: tire, rim, brake, shared_tex, ...) are fully decoded for
textures (`PpfPack.cs`, `mc3de ppf`). A slot is:

1. a 0x90-byte header;
2. **image blocks**, one per texture object: a 0x90-byte header (+0x0C u32 the length, +0x10 0xCDCDCDCD fill; the
   slot's own header is the first block's) then the indices and the CLUT, in the order of the objects;
3. a **serialised object area** using the slot's own load address for pointers;
4. VIF mesh batches (geometry, e.g. tyres).

Objects in the object area:

| Vtable | Layout | Meaning |
|---|---|---|
| `0x007A27A8` | `+8` upload word, `+12` u16 index bytes/256, `+14` u16 total bytes/256 (both GS memory), `+16` u64 **GS TEX0** (0x10 bytes per level); `+0x4C` u32 level 0's block offset, `+0x50` handle (pack << 23 \| slot; 12 bytes per level); `+0x78` ptr name, `+0x80` u16 last level's index bytes/16, `+0x86` u8 levels | texture, the city's class (city.md) |
| `0x007A2568` | `+8` ptr name (string follows the entry), `+12` ptr texture object | named texture, e.g. `whl_tir_bfghrch_blk_H`, `whld_rm_cobalt_05_M_b1` |

Texel encoding: PSMT8 and PSMT4 indices are stored **swizzled as PSMCT32** (uploaded as 32-bit for speed;
`Gs.UnswizzleT8/T4`). The CLUT follows the indices: 256 x RGBA (CSM1 entry order) or 16 x RGBA (linear).
Alpha is PS2-range (0x80 = opaque). TEX0's TBP0/CBP are 0 on disc (assigned at upload).

Some textures carry detail only in alpha with a black palette (e.g. tyre sidewalls), shaded by the
shader at runtime.

Results: tire.ppf 294 textures, rim.ppf 881 (699 PSMT8 + 182 PSMT4), brake.ppf 46, rider.ppf 73, all decode.

**Which image an object draws (corrected 2026-12-20, GU-112).** +0x08 was read as an image id, so every object of one
size in a slot decoded to the slot's first image: 698 of rim.ppf's textures, 196 of tire.ppf's and 3 of rider.ppf's
came out wrong (a rim's `_m` face and both blurs showed its `_h` image). It is the upload word (log2 width, log2
height, format), as ppf `shared_tex` already suggested. The texels are at the block +0x4C names, + 0x90, in the slot the
handle names: 57 rim textures and 44 of the 46 calipers' lie in another slot (rims that differ only by their spinner,
calipers that differ only by shape). The CLUT follows the last level's indices (+0x80 × 16 bytes). Every block so
found has its header's fill. `PpfPack.Textures`; tests `Slot_textures_read_the_block_their_object_names`,
`Vehicle_packs_decode_every_texture`.

`shared_tex.ppf` slots 0-16 have no object area. Each holds **image blocks**: a 0x90-byte header (+0x0C u32 the
block's length with the header, 256-aligned except at a slot's end; +0x10 0xCDCDCDCD fill; +0x00..+0x08 zero)
followed by the texels as in the other packs (indices swizzled as PSMCT32, then the CLUT; `PpfPack.Blocks`). The 29
images are not compressed. Their descriptors are the decal pack's registered texture objects (FUN_002CADB0: root
+0x24 → {array, count 29}, vtable 0x007A27A8, in the order of the registry
`tune/vehicle/customdata/shared_vehicle_textures.txt`; +0x08 is a size/format code, not an image id: 0xC6 128x128,
0xA6 128x64, 0xA5 64x64, 0x84 32x32, 0x63 16x16 PSMT8, 0x5063 8x8 PSMT4), and the car packs point at those same
objects (vtable 0x007A1260 records, e.g. vp_350z_04's `grill_00` → 0x016E01A0, 0xA0 apart like the decal objects).
The blocks lie in the slots as a first-fit packing of the registry order into slots of at most 20,480 bytes:
tl1elgte_01..10 in slots 0-9; wingswest_logo_00 and checker after tl1elgte_01 (slot 0); h2_step_00 and
sinal_light_00 after tl1elgte_02 (slot 1); grill_00..02 slot 10; grill_03..05 slot 11; fog_light_00/01, exh_00 slot
12; exh_01/02 slot 13; kazada_00 slot 14; radiator_00, signal_light_01 slot 15; suspension_00 slot 16. Each of the 27
images with a plain `.tex` twin in `vehicle/shared_texture/texture/` equals it pixel for pixel (RGB exact, alpha × 2
within 1), the `.tex` palette being BGRA (tex.md); the two without a twin (`wingswest_logo_00`, `sinal_light_00`, 8x8
PSMT4) are used by no model. So the port's use of the `.tex` twins draws the game's images (GU-39; test
`Shared_texture_slots_hold_the_tex_twins`). `psx2icon/*.xbpmap` (`pageno, offset, name, type, size`) is the **Xbox**
layout of the same packs: its sizes are DXT sizes + 256 (8,448 = a 128x128 DXT1 + 256), not PS2 ones.

A slot's base (the address its pointers are relative to) comes from a named entry (vtable `NamedTextureVtable`) when
it has one, else from its model block: a block whose first word is the stored address of the model object 0x20 past
it (vtable 0x007AA728). Both agree on every named slot of shared_tex (4), rim (183), tire (98), exhaust (64),
brake (18) and rider (70); `shared_tex.ppf` slots 19 and 20 (the bunny ears and snowman heads, cheats.md
"DAT_00619D68") have only the model block, at 0xB00 / 0x900 (`PpfPack.ModelBlockBase`).

City packs (`TEXTURE.DAT resources/city/*.ppf`) have **no** object area in their slots: their
descriptors live in the resident city files. Not decoded yet.

## Related

- City geometry is in ASSETS.DAT `resources/city/<city>_<time>_<weather>.pck` (~8 MB each) plus
  `_fog.pck` and `_bnd.pck` variants. Header starts `00 00 80 06 09 00 00 00 01 00 00 00 ...`.
  The extension list `pck ppf ppmap ptags` in the executable suggests `.ppmap`/`.ptags` exist as
  sections or are generated; no standalone files with those extensions are on the disc.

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
2. **texel data**, one block per distinct image, consecutively, in order of first appearance;
3. a **serialised object area** using the slot's own load address for pointers;
4. VIF mesh batches (geometry, e.g. tyres).

Objects in the object area:

| Vtable | Layout | Meaning |
|---|---|---|
| `0x007A27A8` | `+8` image id, `+12` u16 index bytes/256, `+14` u16 total bytes/256, `+16` u64 **GS TEX0** | texture; objects with the same image id share one image (LOD/state variants) |
| `0x007A2568` | `+8` ptr name (string follows the entry), `+12` ptr texture object | named texture, e.g. `whl_tir_bfghrch_blk_H`, `whld_rm_cobalt_05_M_b1` |

Texel encoding: PSMT8 and PSMT4 indices are stored **swizzled as PSMCT32** (uploaded as 32-bit for speed;
`Gs.UnswizzleT8/T4`). The CLUT follows the indices: 256 x RGBA (CSM1 entry order) or 16 x RGBA (linear).
Alpha is PS2-range (0x80 = opaque). TEX0's TBP0/CBP are 0 on disc (assigned at upload).

Some textures carry detail only in alpha with a black palette (e.g. tyre sidewalls), shaded by the
shader at runtime.

Results: tire.ppf 294 textures, rim.ppf 881 (699 PSMT8 + 182 PSMT4), all decode.

`shared_tex.ppf` slots 0-16 have no object area. Their layout is in `psx2icon/shared_tex.xbpmap`, a CSV
`pageno, offset, name, type, size` (e.g. `0,0,tl1elgte_01,mip0,8448`, `5,4352,grill_04,mip0,4352`,
`9,768,head_happy_face,drwShaderModel,13968`): slot, byte offset of the image within the slot's data, name, part
(`mip0..3` texels or a `drwShaderModel`) and size. The car packs reference these by name with their own texture
objects (e.g. vp_350z_04.pck +0x17CC0: a named-texture record "grill_00" pointing at a texture object with its
GS TEX0), which give the format and size. Decoding them = the car's TEX0 + the xbpmap location (not done yet).

The slot list is the registry `tune/vehicle/customdata/shared_vehicle_textures.txt` (29 names). 29 of the 42 xbpmap
rows are `mip0` car images; 27 of them have a plain `.tex` twin in `vehicle/shared_texture/texture/`, and 4 of those
slot copies equal the twin's texels byte for byte. The other slot copies are smaller than the twin's texels
(e.g. 8,448 bytes for the 128x128 P8 `tl1elgte_01`), so they are stored in another form; that form is not decoded
(GU-39). Findings (2026-12-06): the car packs name these images with records of vtable 0x007A1260 (+0x08 → the name,
+0x0C → the runtime image at 0x016Dxxxx, e.g. vp_350z_04.pck +0x17CB0 `grill_00` → 0x016E01A0), so they carry no
TEX0. In `decal.pck` each name is followed by a 0x007A27A8 texture object (8–32 bytes after it); the first one after
`tl1elgte_01`..`_10`, `grill_00`..`_04`, `exh_*`, `signal_light_01` reads PSMT8 128x64 (indices 8,192, total 9,216),
`grill_05` / `h2_step_00` / `kazada_00` / `radiator_00` PSMT8 256x128, `fog_light_01` PSMT4 8x8 (these may belong to
the decal entries the names sit in, `dcl_rccomponents_lg` etc., not to the slot copies). The 8,448-byte slots fit
128x128 PSMT4 (8,192) + a 256-byte CLUT block, and the 4,352-byte ones 64x128 PSMT4 + 256, but decoding them so does
not reproduce the twins: PSMT4 swizzled (`Gs.UnswizzleT4`) or linear, a 16-entry CLUT after or before the indices,
from the slot start or after its 0x90 header, at the twin's and other shapes, leaves a mean RGB error of 9–128 per
channel against the twin (0 for a match). The form is still unknown.
The loader FUN_002CADB0 (streams 2..7 = brake, rim, tire, …, `shared_tex`; then `decal` or, with DAT_00619B00 = 5,
`decal_g`, via Pck_LoadFile) registers every entry of the decal pack's root +0x24 list {array, count 29} in the
texture dictionary (FUN_002B66A0, keyed by the entry's vt+0x20 name). Those 29 entries are texture objects
(0x007A27A8) with full descriptors, e.g. entry 0: image id 0xC6, index bytes 0x40·256 = 16,384, total 0x44·256 =
17,408, TEX0 0x20000005DD308000 = PSMT8 128x128 with a 1,024-byte CLUT; `h2_step_00`'s 16x16 PSMT8 is 1,280 bytes. The
slot copies are about half those sizes (8,448 and 512), so the slot images are stored **compressed**; the
decompression is not in the stream registration: FUN_0042E8D8 → FUN_0042CC80 only reads the pack's first 0x3000
bytes (the slot table) into a stream object (FUN_0042BDC0 / FUN_0042CFE0, kept at DAT_00714CC0[stream]); the slot
reads and uploads happen in the streaming code, still to trace. The registered texture objects' +0x04 (0x1CB00 /
0x1D100) and +0x08 (0xC6, 0xA5, 0xA6, 0x63, 0x84, 0x5063) differ from the vehicle packs' image ids and may select
the slot and offset. `wingswest_logo_00` and `sinal_light_00` (288 bytes each) have no twin, and no model references them.

City packs (`TEXTURE.DAT resources/city/*.ppf`) have **no** object area in their slots: their
descriptors live in the resident city files. Not decoded yet.

## Related

- City geometry is in ASSETS.DAT `resources/city/<city>_<time>_<weather>.pck` (~8 MB each) plus
  `_fog.pck` and `_bnd.pck` variants. Header starts `00 00 80 06 09 00 00 00 01 00 00 00 ...`.
  The extension list `pck ppf ppmap ptags` in the executable suggests `.ppmap`/`.ptags` exist as
  sections or are generated; no standalone files with those extensions are on the disc.

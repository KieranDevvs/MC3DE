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

## Related

- City geometry is in ASSETS.DAT `resources/city/<city>_<time>_<weather>.pck` (~8 MB each) plus
  `_fog.pck` and `_bnd.pck` variants. Header starts `00 00 80 06 09 00 00 00 01 00 00 00 ...`.
  The extension list `pck ppf ppmap ptags` in the executable suggests `.ppmap`/`.ptags` exist as
  sections or are generated; no standalone files with those extensions are on the disc.

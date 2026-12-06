# Flash packs (`flash/*.pck`, 756 files; F-90, X-15)

The front end, the legal screens, the loading screens and the per-car cards are converted Flash movies stored as
**memory images** in the engine's resource format (overview.md "Resource files"): a 0x80-byte header `{u32 base,
u32 version 6, u32 1, u32 size}`, then the body; pointers are absolute in the packing tool's address space (rebase
with `ptr − base + 0x80`). The game loads a pack in place (e.g. FUN_00320C10 for the movie object at
DAT_00617970: `Pck_LoadFile`, a fixup context `{loaded, delta, size, previous}` pushed on DAT_0070E570) and fixes
it up with **FUN_0020B840 → FUN_0020B860**, which writes the real vtables over the tool's type tags and rebases
every pointer. The Flash player's code sits at about 0x205000..0x214000 (traced 2026-12-06).

## Objects

Every object starts with a **kind byte** at +0 (the rest of that word is 0xCD fill) and a **type tag** at +4 (a
packing-tool address, constant across all packs). The fixups dispatch on the kind byte, never on the tag. Unused
bytes are 0xCD.

### Root (character kind 0, tag 0x211A50 → vtable 0x624848; FUN_0020B860 on top of the sprite fixup FUN_0020FA60)

| Offset | Field |
|---|---|
| +0x08 u16 / +0x0C ptr | the root's frames (as a sprite, below) |
| +0x10 ptr | the character table: one pointer per character id; entry 0 unused |
| +0x14 u8 | 6 in `legal_en` (the SWF version, by the value) |
| +0x18 / +0x1C / +0x20 / +0x24 f32 | the stage rectangle x min / x max / y min / y max (0, 640, 0, 480 in `legal_en`) |
| +0x28 u16 | 0x3C00 in `legal_en`: 60.0 as 8.8 fixed point (the SWF frame-rate form, by the value) |
| +0x2A u16 | the character count (24 in `legal_en`; ids 1 .. count − 1 are fixed up) |

### Characters (FUN_0020EBE0, by kind)

| Kind | Tag | Vtable | Fixup | Layout (pointers rebased) | Meaning (from the data) |
|---|---|---|---|---|---|
| 1 | 0x211C00 | 0x624968 | FUN_0020F7E8 | +0x08 records (0x28 bytes, count u16 +0x14; each: +0x20 ptr, +0x24 ptr → a sub-record with +0x1C / +0x20 ptrs, FUN_0020F788 / FUN_0020F750), +0x0C array (count u16 +0x16), +0x10 ptr | shape (fills with a 2×3 matrix, then 16-bit packed outline / triangle coordinates) |
| 2 | 0x211C60 | 0x6249C8 | FUN_0020FA60 | +0x08 u16 frame count, +0x0C frames (8 bytes each: +4 the first record of the frame's list, FUN_002116B0) | sprite (movie clip) |
| 3 | 0x211CC0 | 0x624A28 | FUN_00210068 | +0x09 u8 count, +0x0C records (0x28 bytes, +0x24 ptr), +0x0A u8 count, +0x10 records (8 bytes, +4 ptr) | (button-like: records with states and actions; not identified) |
| 4 | 0x211C90 | 0x6249F8 | FUN_0020FB68 | +0x08 a texture reference handed to the texture fixup DAT_0070F1C0 (a GS packet: GIF tag 0x60000006…, the size as u16 pair, e.g. 0x00800080, and 1/size floats) | bitmap |
| 5 | 0x211AE0 | 0x624AB8 | FUN_00211400 | +0x0C cleared, +0x10 / +0x14 ptrs, +0x98 s16 page count, +0xA0 page pointers (each FUN_00211310: +0x00 texture-reference array of +0x10 entries through DAT_0070F1C0, +0x04 array (count u16 +0x0A), +0x0C ptr) | font (glyph pages) |
| 6 | 0x211AB0 | 0x624A88 | FUN_002114C8 | +0x08.. a 2×3 matrix (1, 0, 0, 1, …), +0x20 ptr (glyph runs) | static text |
| 7 | 0x211A80 | 0x624A58 | FUN_002114F0 | +0x08 string (or the empty string 0x63FB23 when the u16 +0x10 is 0), +0x0C ptr | edit text / text field |
| 8 | — | 0x624998 | FUN_0020F908 | no pointers | (not in the shipped packs) |

Counts over all 756 packs: kind 1 54,313, kind 2 81,824, kind 3 24,344, kind 4 34,213, kind 5 2,043, kind 6 12,340,
kind 7 11,783 (and one root each).

### Frame records (FUN_00213320, by kind; a frame's records are a singly linked list through +4)

| Kind | Tag | Vtable (at +8) | Layout | Meaning |
|---|---|---|---|---|
| 0 | 0x211D30 | 0x624B28 | +0x10, +0x14 ptrs (FUN_00213228) | place object |
| 1 | 0x211D10 | 0x624B08 | as kind 0, plus +0x1C count, +0x20 array of 0x0C-byte entries (FUN_00213208), +0x24 ptr (ActionScript bytecode) | place object with clip actions |
| 2 | 0x211CF0 | 0x624AE8 | — | remove object |
| 3 | 0x211D70 | 0x624B68 | +0x0C ptr → ActionScript bytecode (e.g. `88` ConstantPool `_global`, `StartTransitionOut`…, `96` Push, `1C` GetVariable) | do action |
| 4 | — | 0x624B48 | +0x0C ptr | (not seen in the sample of 200 packs) |

Over 200 packs every record with tag 0x211D30 has kind 0, 0x211D10 kind 1, 0x211CF0 kind 2 and 0x211D70 kind 3,
with a valid `next` pointer.

## Not yet traced

The shape record encodings (fills, the 16-bit coordinate pairs such as `f423 0acf`), the place-object fields
(depth, character id, matrix, colour transform), the button class, the bitmap / font texture references, the
ActionScript interpreter and the native functions the movies call (e.g. `StartTransitionOut`), and the draw path.

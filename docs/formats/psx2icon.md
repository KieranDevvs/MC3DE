# Memory-card icon (`psx2icon/`)

The PS2 browser's save icon. Reader: `src/MC3DE.Formats/Ps2/Ps2Icon.cs` and `Ps2IconSys.cs`.

## `.psi` icon model (`iconview`, `iconcopy`, `icondel`; 28,266 bytes each)

The standard PS2 icon format (the card stores it as `<name>.ico`):

| Offset | Field |
|---|---|
| 0x00 | u32 0x00010000 |
| 0x04 | u32 animation shapes (1) |
| 0x08 | u32 texture type (0x0F: bit 3 = compressed) |
| 0x0C | f32 1.0 |
| 0x10 | u32 vertex count (276) |
| 0x14 | vertices × { shapes × s16 xyzw, s16 normal xyzw, s16 u v, u8 rgba }, fixed point / 4096 |
| … | animation header: u32 id 1, u32 frame length, f32 speed, u32 offset, u32 frames |
| … | frames × { u32 shape, u32 keys, keys × (f32 time, f32 value) } |
| … | texture: 128 × 128 RGB5A1 (R in bits 0-4) |

A compressed texture is a u32 byte size, then RLE u16 codes: if bit 15 is set, copy 0x10000 − code literal
values; otherwise repeat the next value `code` times. All three files decode to exactly 16,384 pixels and end
on the last byte of the file.

## `icon.sys` (964 bytes)

| Offset | Field |
|---|---|
| 0x00 | "PS2D" |
| 0x06 | u16 title line-break byte offset |
| 0x0C | u32 background alpha (0..128) |
| 0x10 | 4 × s32 rgb_ background corner colours (0..255) |
| 0x50 | 3 × f32 xyz_ light directions |
| 0x80 | 3 × f32 rgb_ light colours |
| 0xB0 | f32 rgb_ ambient |
| 0xC0 | title, 68 bytes Shift-JIS |
| 0x104 | 3 × 64-byte icon file names (list, copy, delete) |
| 0x1C4 | 512 bytes of zero |

The game does not read the disc's `icon.sys`. It builds its own in a template at 0x70F460 (cleared and given
alpha 0x60 / ambient 0.5 by FUN_002356C0). FUN_001AE1C8 then sets:

- background (FUN_002357B8, colour × 255 truncated): (0, 40, 45), (0, 73, 84), (0, 22, 24), (0, 40, 45)
- lights (FUN_00235818): directions (−0.65, 0.35, 0.67), (0.35, 0.61, 0.71), (0.1, 0.1, 0.98); colours black,
  black, 0.4 grey
- ambient (FUN_00235880): 0.1 grey
- alpha (FUN_002358A8, × 128): 0.9 → 115
- icon names (FUN_00235788): `iconview` for all three

The title (FUN_002357A8) is "Midnight Club III" at boot. On save it becomes `MC3 Remix %d%%\n%s` (completion,
profile name; FUN_001B1400). Saving (FUN_00235E80) formats it into a 0x22-byte buffer and splits it at the '\n'.
FUN_00237C28 widens each half to full-width Shift-JIS, and the line break is 2 × the first half's length (0x20
with no '\n'). File names are `%s.ico`. FUN_00236120 copies `psx2icon/<name>.psi` to the card.

The disc file has the same lights, ambient and alpha, but its title is "Ｍｉｄｎｉｇｈｔ　Ｃｌｕｂ　２", its
colours are about half the game's, and it lists three different icons. It is a leftover.

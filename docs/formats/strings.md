# String tables (`fonts/*.strtbl`)

Nine files: `mcstrings01/02/04/08` (+ `_pal` copies with near-identical text) and `mcloadstrings`. Reader:
`src/MC3DE.Formats/Text/StringTable.cs`; export: `mc3de strings <ASSETS.DAT> <out>` → `<table>.<lang>.json`.

```
u32 n (10)              language slots
u32 offset[n]           0 en, 1 es, 2 fr, 3 de, 4 it, 5 jp, 6 jp (same block as 5), 7..9 = end of file (empty)
u32 0x200, u32 keyCount
keyCount x { u32 len, char[len], NUL }                       string ids, e.g. "Accept", "you win"
per language block:
  u32 count
  count x { u32 hash, u16 style, u32 fontLen, char[fontLen], u32 textLen, char16[textLen] (UTF-16, incl. NUL),
            f32 (1.0), f32 (1.0), u16 (0) }
```

- The hash is Jenkins one-at-a-time over the key's bytes, case-sensitive: all 1,841 keys of mcstrings01 match their
  entries (`StringTable.Hash`). Entries are not in key order.
- Each block ends exactly at the next block's offset.
- `style` (1, 15, 19, …) and the two floats (1.0 everywhere) are per-string drawing values; their use is not traced.
- Fonts named in the entries: e.g. "smallspace".
- Counts: mcstrings01 1,841 keys, 02 2,274, 04 593, 08 6,549.

## Other text files

- `tune/navtitle{ps2,xbx}[_<lang>].txt`: a UI layout (not strings): `image_list n` image names, then a tree of
  `item` blocks (`name`, `position`, `size`, `uv_pos`, `uv_size`, `color`, `highlight_color`, `flags n NAME`,
  `image`, `children n` … `end_item`). The per-language files swap in localised title images
  (`navsys_title01_<lang>`). This is the same item/layout language as the HUD files (F-92).
- `.csv` (526): plain comma-separated text with CRLF lines.
  - `tune/subtitle/{tutorial,tokyotut,reward,story}/*.csv` (524): header `Time Code, English, French Subtitles,
    German Subtitles, Italian, Spanish, thought, end time`; rows carry the start time and one column per language,
    plus control rows (`time correction`, `position`, `size`). Subtitles are F-94.
  - `tune/credits.csv` (665 rows): `group, name, column, title, note`.
  - `tune/progress/unlockingrules.csv` (506 rows): career unlock rules (F-74).

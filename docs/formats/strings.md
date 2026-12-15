# String tables (`fonts/*.strtbl`)

Nine files: `mcstrings01/02/04/08` (+ `_pal` copies with near-identical text) and `mcloadstrings`. Reader:
`src/MC3DE.Formats/Text/StringTable.cs`; export: `mc3de strings <ASSETS.DAT> <out>` → `<table>.<lang>.json`.

```
u32 n (10)              language slots
u32 offset[n]           the game's language order (names at 0x647DEA): 0 English, 1 Spanish, 2 French, 3 German,
                        4 Italian, 5 Portuguese (points at the Japanese block), 6 Japanese, 7 Chinese, 8 Korean,
                        9 Norwegian (7..9 = end of file, empty)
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

## Loading (the lookup table 0x6BE860)

FUN_002BE1C0(table 0x6BE860, name, slot, set, …) loads a string table into the slot (the language DAT_00619AF8): the
game state with vtable 0x623988 (enter FUN_001A9C38) loads `mcstrings02` as set 2; 0x6239C0 (FUN_001AA730)
`mcstrings04` (set 4) and `mcloadstrings` (0xFFFF); 0x623E80 (FUN_001BE2B0) `mcstrings08` (set 8); 0x623EB8
(FUN_001BE628) `mcstrings01` (set 1) into every slot 0..4. Each uses the `_pal` file when the byte DAT_0061C4A4 is
set. FUN_002BE100 unloads; FUN_002BE4C0(table, id) looks an id up: every set loaded into the language slot shares one container
(table + slot·4), searched by the id's hash (FUN_002BE788 → FUN_002BEF68); a miss builds a stand-in string from the
id itself. The order across sets cannot matter for the shipped tables: of the 8,993 English (`_pal`) ids, 1,365 are
in more than one of sets 01 / 02 / 04 / 08 and every such id has the same text in each (2026-12-06).

The language codes are the table 0x616070 (FUN_002BDCB8(slot)): `en`, `es`, `fr`, `de`, `it`, `pt`, `jp`, `ch`,
`ko`, `no`; the front end sets the Flash `_global.lang` to the code of DAT_00619AF8 (0x1AC190), and the HUD's GO
splash loads `msg_go_<code>` for slots other than 0. `hud_messageon_<lang>` and `navsys_title0N_<lang>` are on the
disc but no name in the executable refers to them; `navtitleps2_<lang>.txt` is loaded by the career map's set-up
FUN_0026E3A0 as `navTitlePS2_%s` with the code (frontend.md "Career map").

## Other text files

- `tune/navtitle{ps2,xbx}[_<lang>].txt`: a UI layout (not strings): `image_list n` image names, then a tree of
  `item` blocks (`name`, `position`, `size`, `uv_pos`, `uv_size`, `color`, `highlight_color`, `flags n NAME`,
  `image`, `children n` … `end_item`). The per-language files swap in localised title images
  (`navsys_title01_<lang>`). This is the same item/layout language as the HUD files (F-92).
- `.csv` (526): plain comma-separated text with CRLF lines.
  - `tune/subtitle/{tutorial,tokyotut,reward,story}/*.csv` (524): header `Time Code, English, French Subtitles,
    German Subtitles, Italian, Spanish, thought, end time`; rows carry the start time and one column per language,
    plus control rows (`time correction`, `position`, `size`). Subtitles are F-94; their display is movies.md
    "Movie subtitles".
  - `tune/credits.csv` (665 rows): `group, name, column, title, note`.
  - `tune/progress/unlockingrules.csv` (506 rows): career unlock rules (F-74).

## Fonts (`fonts/*.fonttex`, 24) — reader `src/MC3DE.Formats/Text/FontTex.cs`

```
f32 version 1.02, u32 header[10]   loader FUN_002BC048 → font +0x28..+0x4C:
   [0] line height, [1] spacing added to each advance, [2] space width, [3] fixed cell width from the file (the loader then
   overwrites +0x34 with the widest w + b; 2·[2] for v < 1.01), [4] baseline offset added to glyph y, [5] extra block height, [6..9] outline margins
u32 glyphCount (+0x2C)
glyphCount x { u32 char, u8 x, u8 y, u8 w, u8 h, i8 a, i8 b }     10 bytes each, sorted by char
u32 pageCount, u32 pageEnd[pageCount]                             cumulative glyph counts per texture page
```
Glyph rectangles are in the page texture `fonts/texture/<font>_NN.tex`; the `_NNs.tex` companion pages are loaded
only when an outline margin ([6..9]) is non-zero (the outlined/shadow variant). They are black with alpha; the draw
routine FUN_002BC8A0 then makes two passes (pass count 2 when any margin is set) over the same glyph rectangles and
positions, the `_NNs` page first, then the main page.

Draw details (FUN_002BC8A0): characters without a glyph (CR, no-break space, unknown) advance like a space; backspace
backs up [2]/4 (truncated). Monospace is a text-box option (flag bit 7): the cell is font +0x34, which the loader
replaces with the largest w + b of all glyphs (not the file's [3]), or the box's own value at +0x24; glyphs are
centred in the cell ((cell - (w + b)) / 2, truncated) and spaces advance one cell. Drawing: x advances by
w + b + [1]; y = line y + a + [4]; a space advances [2] (or [3] in monospace mode, where glyphs are centred in
cells of [3]); a newline adds [0]. All 24 fonts parse to exactly their file size. Japanese text uses fonts whose glyph sets are not
covered here yet (F-95).

## Subtitles (`tune/subtitle/*/*.csv`, 524) — reader `src/MC3DE.Formats/Text/Subtitles.cs`

Parsed by FUN_005A0070 (path `tune/subtitle/<name>.csv`): a header line, then rows of eight columns
`Time Code, English, French, German, Italian, Spanish, thought, end time` (Windows-1252, quoted fields).
- Times are seconds; a time containing ':' must be 11 characters and reads the two digits after the first ':' as
  minutes plus the rest (its ':' taken as '.') as seconds.
- Control rows, by their English column: `time correction` adds its time to all later rows; `position` sets the
  text box position (+0x358/+0x35C = time and end columns, e.g. 0.085, 0.8); `size` its size (+0x360/+0x364,
  e.g. 0.85, 0.15). Both are screen fractions.
- Other rows are lines (32-byte records at +0xC): start, end (both + the correction), the five texts, and
  thought = (column 6 == "TRUE"), which selects the "Thought Color" over the "Talk Color" (widget settings; their
  values are not in the subtitle files; they are the subtitle object's constructor values, movies.md "Movie
  subtitles").
- No shipped file (the `_x` copies aside) uses a ':' time.

## Japanese text

The font folder is chosen at 0x4B7278: `fontsj` when the language global DAT_00619AF8 is 6 (Japanese), otherwise
`fonts`. The PAL disc has no `fontsj` folder (no archive entry matches), and the `fonts/*.fonttex` glyph sets end
at U+3007 (〇), so this build cannot draw Japanese text even though the string tables carry it.

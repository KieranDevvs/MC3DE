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

## Place object (record kinds 0 / 1, vt+0x0C FUN_00212D20 / FUN_00212F10)

- +0x01 flags: bit 0 a scale pair, bit 1 a rotate / skew pair; +0x0C u16 depth; +0x0E u16 character id, 0xFFFF =
  modify the object already at that depth (FUN_0020C8C8 finds it), else the sprite's vt+0x24 places the character
  (the table entry `id` of DAT_0070F1A4 +0x10) at the depth. The new or found instance gets +0x6C |= 0x20.
- +0x10 → s16 values: [sx, sy] / 256 when bit 0, then [r0, r1] / 256 when bit 1, then [tx, ty] × 0.05 (twips → pixels);
  the instance matrix +0x08 = (sx, r0), +0x10 = (r1, sy), +0x18 = (tx, ty) (1, 0, 0, 1 for absent pairs).
- +0x14 → 8 bytes copied to the instance's colour transform +0x38: four signed multipliers (R, G, B, A; 64 = 1.0) and
  four signed adds; FUN_0020E458 maps a colour channel c to clamp(((c · mul) >> 8 + add) · 4, 0, 255). The draw also
  scales alpha by the instance byte +0x47 / 255 and halves every channel for the GS (0x80 = 1.0).
- Kind 1 adds +0x18 event flags (bit 0 `CLIP_LOAD`, bit 1 `CLIP_FRAME`, FUN_00212C80 run once / per frame) and +0x24
  the clip's ActionScript (registered through the sprite's vt+0x2C and kept at instance +0x7C). Remove (kind 2,
  FUN_002131A0): u16 +0x02 the depth (FUN_0020C9B8). Do action (kind 3, FUN_002130B0): FUN_00211720(+0x0C, sprite,
  `Action`).

## Shapes (kind 1; draw vt+0x0C FUN_0020F1B8)

The draw copies the instance's world matrix (+0x18..+0x2C: a, b, c, d, tx, ty) and runs the s16 command stream at
+0x10:

| Command | Operands | Effect |
|---|---|---|
| 0 | — | end |
| 1 | n, n points | stroke: n − 1 segments with the current line style, untextured, each a 6-vertex GS triangle fan (FUN_0020F050, FUN_00530200(5, 6)): with h = width >> 1 and r = width − h, a segment whose \|dy\| < \|dx\| is (x0, y0 − h), (x1, y1 − h), (x1 ± r, y1), (x1, y1 + r), (x0, y0 + r), (x0 ∓ h, y0) (the caps point away from the other end), else (x0 − h, y0), (x0, y0 ∓ h), (x0 + r, y0), (x1 + r, y1), (x1, y1 ± r), (x1 − h, y1) |
| 2 | n, n points | fill: one GS triangle fan (FUN_00530200(5, n)) of n vertices with the current fill style |
| 3 | 1 point | skipped (a move) |
| 4 | i | fill style i (1-based) from the 0x28-byte array at +0x08 (count u16 +0x14); 0 keeps the current |
| 5 | i | line style i (1-based) from the 8-byte array at +0x0C (count u16 +0x16): u16 width (twips), u32 colour at +4; default width 20, colour 0xFFFFFFFF |

Points are s16 twips; a vertex (FUN_0020EDF0) is p × 0.05 through the world matrix, then × the screen scale
DAT_0070F1B0 / DAT_0070F1B4, z 0; its UV is p × 0.05 through the fill's 2×3 texture matrix. A fill style: +0x04 u32
the solid colour (RGBA bytes), +0x08..+0x1C the bitmap / gradient matrix (6 floats), +0x20 → the bitmap character
(its texture +0x08 set through DAT_0070F1BC = FUN_00320368; none: untextured), +0x24 → a gradient: 6 floats (its
matrix), +0x18 u8 the stop count, +0x19 u8 radial, +0x1C → the stop ratios (bytes), +0x20 → the stop colours (u32).
Each vertex of a gradient fill gets t from the gradient matrix: linear (x' + 16384) · 255 / 32768, radial
√(x'² + y'²) · 255 / 16384, clamped to 0..255, then the colour between the two stops around t (channel-wise integer
lerp), or stop 0's outside them. Colours pass through the instance's colour transform.

Texture sampling: FUN_00320368 (DAT_0070F1BC; 0 selects the 8 × 8 white DAT_006F4864) sends the texture object's
packet at +0x10 by reference: a GIFtag (A+D, NLOOP 5) then TEX1_1, CLAMP_1, TEX0_1, MIPTBP1_1, MIPTBP2_1. The shape
draw does not read the fill's type byte, so the wrap is the texture's own: every bitmap (34,213) and font page (6,699)
of the 756 packs has CLAMP_1 = 0 (repeat in u and v) and TEX1_1 = 0xFC800000120 (MMAG 1 bilinear, MMIN 4, MXL 0, K
−3.5: bilinear on level 0). The engine reads both from the packet (`FlashPack::sampling`) and uploads each Flash
texture with that sampler (`UiLayer::add_texture_sampled`).

Vector glyph outlines (FUN_00210480, GS lines through FUN_00210150) are drawn by static text (0x210AA4) and edit text
(0x2110D0) only when the font has no page of the text's height. No shipped text reaches it: all 28,560 static-text
glyph runs and all 11,783 edit texts of the 756 packs name a font of their own pack with a page of their height.

## Bitmaps (kind 4; decoded by `FlashPack.Bitmap`, `mc3de flash`)

+0x08 → the engine texture object (FUN_0052C838: TEX0 at +0x40, width / height u16 at +0x80, the image record at
+0x94, the CLUT record at +0x90 with its entries from +0x10), +0x0C / +0x0E u16 the size, +0x10 / +0x14 1/width and
1/height, +0x20 the inline image record (FUN_005273B0: level pointers from +0x08, the level count byte +0x29), so the
texels are at +0x28. The image record's u16 +0x30 is 0x0101 when the texels are stored for an upload as PSMCT32
(swizzled), else the native format code (5 PSMT8, 6 PSMT4) with linear texels (low nibble first for PSMT4). Of the
35,279 bitmaps of the 767 packs, 25,206 are swizzled PSMT8, 8,806 linear PSMT8 and 201 linear PSMT4; every font page
(6,699 textures) is swizzled PSMT4. PSMT8 CLUTs are CSM1-ordered (256 entries), PSMT4 ones linear (16); alpha is
PS2-range (0x80 = opaque). Checked
on `legal_en`: the R★ logo, the Dolby Pro Logic II mark, the rating star and the Midnight Club 3 DUB Edition Remix
logo.

## Fonts and static text (kinds 5 / 6; draw FUN_00210820)

- Font (kind 5): +0x0C the vector glyphs (8 bytes each, → an s16 outline stream: 1 a line to (dx, dy), 2 a move by
  (dx, dy), 3..5 skip one value, 0 end; FUN_00210480 draws the lines as GS lines), +0x98 s16 the page count, +0xA0
  the page pointers. A page (FUN_00211310): +0x00 → its texture objects (count +0x10), +0x04 → one 12-byte record per
  glyph {u8 u, v, w, h in the page texture; s16 left, top, right, bottom in em units of 1/1024 of the height}, +0x08
  s16 the height (twips) it was rendered for, +0x0C → a byte per glyph choosing the texture (none: texture 0).
- Static text (kind 6): +0x08 six floats (the text matrix, composed with the instance's by FUN_0020E180), +0x20 → a
  u16 stream: 1 font id, height (twips; the glyph scale is height / 20480 per em unit); 2 the colour (two u16 halves,
  through the colour transform; the start colour is white); 3 y and 4 x, each v · 1024 / height em units; 5 n glyphs as
  (index, advance): with a page whose height equals the text's, each glyph is a textured quad (FUN_00210258, a 4-vertex
  strip, UVs = texel / 128 + 1/256) at (x, y), and x += advance · 1024 / height; without one the vector outline is drawn
  (FUN_00210480); 0 ends; other values are skipped.

## Edit text and buttons (kinds 7 / 3)

- Edit text (draw FUN_00210D80): +0x08 the initial text (UTF-8, FUN_00210B70: 1..3-byte codes, other lead bytes a
  space), +0x0C a variable name (when set and defined, its value as text, FUN_0020DD68 / FUN_0020E800), the instance's
  run-time text +0x40 overrides both; +0x10 u16 (2 when there is initial text), +0x12 s16 the leading, +0x14 the colour
  (the instance's +0x44 RGB replaces it unless white), +0x18 u16 the font id, +0x1A u16 the height (twips), +0x1C the
  width and +0x2C the alignment (0 left, 1 right, 2 centre, 3 justify; justify spreads the spare width over the gaps
  except on a paragraph's last line), widths in the font's em units. A character's glyph (FUN_00210B10): the font's
  128-byte map +0x18 below 0x80, else its position in the u16 code list +0x10 (count s16 +0x08), else 0; its advance
  the font's u16 table +0x14 (800 without one). Lines (FUN_00210C18) skip leading spaces and CRs and break at the last
  space before the width is passed (or before the overflowing character) or at a CR; the first baseline is the font's
  ascent (s16 +0x9A) and each line adds ascent + descent (+0x9C) + leading. Glyphs draw from the page of the height as
  for static text. In the shipped packs most edit texts are empty or a single placeholder (` `, `-`): the screens fill
  them at run time.
- Button (draw FUN_0020FF18): +0x09 u8 the record count, +0x0C 0x28-byte records {u8 states (1 up, 2 over, 4 down),
  +0x04 six floats (the matrix, composed before the instance's, FUN_0020E180), +0x1C the colour transform (concatenated
  with the instance's, FUN_0020E2D8), +0x24 → the character, drawn through its vt+0x0C}; the draw state 3 selects bit 4
  (down), 2 bit 2 (over), else bit 1 (up). +0x0A u8 the condition count, +0x10 8-byte conditions {u16 transition bits
  (1, 2, 4, 8 by the state change, FUN_0020FCA8) with the key code in bits 9..15, +0x04 → the ActionScript run on that
  transition (FUN_00211720 `Action`)}; FUN_0020FDA0 fires the key conditions on key presses (DAT_0070F1D4).

## Keys (traced 2026-12-08; ported, `Player::set_pad`)

The key table DAT_0070F1D4 (FUN_0020BC78, built for the movie system with the local pad count and an any-pad flag
+0x12C, FUN_0020B920): 128 byte pairs {down this step, down the step before}, +0x100 → the pad map DAT_0063F410,
+0x104 the pad count, +0x108 the pads' objects, +0x118 their 16-slot button words. FUN_0020AC80 runs FUN_0020BA38
before each step (FUN_0020B4E8): every pair rolls (before = now, now = 0), then each map entry (12 bytes {u8 key, s32
pad, s32 slot}, ended by pad −1) whose key is still up is set when its pad (connected: DAT_006BB574 + pad · 0x1C0
type 4) has the slot's sign bit (byte 0 ^ byte 3); with the any-pad flag a pad-0 entry tests pads 0..3. The slots
are filled by FUN_0020BBF8 from DAT_0063F328's 16 {type, mask, slot} entries: type 6 a digital button (the libpad
mask), type 9 a pressure byte. Pad 0's keys: d-pad up / right / down / left → 14 / 2 / 15 / 1, triangle → 8, cross
→ 13 (Enter), L1 → 49, L2 → 50, start → 6, select → 5, square → 3, circle → 4 (51 / 52 have the empty slots 7 / 9);
pads 1 and 2 map letters.

After a step, FUN_0020D210 walks the instances in pre-order (the instance, then its children +0x74 / siblings +0x78)
calling the character's vt+0x10: a sprite's frame, a button's FUN_0020FDA0, which for each condition whose key
(bits 9..15) went down this step calls vt+0x14 FUN_0020FCA8(2, 3) — every condition with bit 4 runs, on the
button's parent (instance +0x70) — and for one that went up (3, 2), bit 8. The key-only condition (no transition
bits) itself never runs: the movies pair it with a bit-4 copy of the script (`reward01`: 0x1A00 and 0x0004). The
focused instance DAT_0070F1A8 also fires (2, 3) / (3, 2) on key 13. The focus is picked each step, not by the movies
(FUN_0020CBD8, unless Enter is held: the clips FUN_0020CAC8 gathers, at most 32; with none focused the one with the
least x + 2y, else the d-pad's nearest), but a button takes it only when none of its conditions has a key
(vt+0x20 FUN_0020FBB0). In the 767 shipped movies all 24,342 buttons with scripts have a key, and the two without
scripts (`navsys_inrace`, `navsys_inrace_x`) have nothing to run, so it is not ported (counted 2026-12-20, GU-104).
The key flag DAT_0061579C is 1 and never written.

## ActionScript (the VM FUN_00211720; disassembled by `FlashScript`, `mc3de flash` → `scripts.txt`)

- Scripts: do-action records (frame record kind 3, +0x0C), clip events of place records (kind 1: +0x1C count, +0x20
  12-byte entries {u32 event bits — 1 `CLIP_LOAD` once, 2 `CLIP_FRAME` every frame — +0x04 the script}; +0x24 is the
  placed instance's **name**, which FUN_00212F10 sets as a variable of the parent holding the clip) and button
  conditions (+0x04). A script is a u16 (1) then SWF action records (opcode; with bit 7 a u16 length and operands),
  ending at 0; at most 9,999 actions run per call.
- Values are 8 bytes {value, u32 tag}: 0 a string held in 12-byte chunks, 1 a C string, 2 a boolean, 3 an integer,
  4 a float, 5 an object, 7 undefined (`TypeOf` gives `string` below 2, `number` for 3 / 4, `object` for 5, `boolean`
  for 2, else `undefined`). Numbers are single-precision: a pushed double (stored high word first) becomes a float.
- Opcodes executed: NextFrame 04, PrevFrame 05, Play 06, Stop 07 (the clip's vt+0x10..+0x1C), Add 0A, Subtract 0B,
  Multiply 0C, Divide 0D (by 0: `#ERROR#`), Equals 0E (|a − b| < 1e-5), Less 0F, And 10, Or 11, Not 12, StringEquals 13,
  StringLength 14 / 31, StringExtract 15 / 35, Pop 17 / Trace 26 (both drop the value), ToInteger 18, GetVariable 1C
  (vt+0x28, else vt+0x2C defines it undefined), SetVariable 1D / DefineLocal 3C (vt+0x2C), StringAdd 21, StringLess
  29, RandomNumber 30 (its own LCG DAT_006157A0, (x >> 16) % n), CharToAscii 32 / 36, AsciiToChar 33 / 37, GetTime
  34 (FUN_00398C30), Modulo 3F, NewObject 40 (vtable 0x6248B8), DefineLocal2 41, TypeOf 44, Add2 47 (strings
  concatenate), Less2 48, Equals2 49, PushDuplicate 4C, StackSwap 4D, GetMember 4E (object vt+0x28; a string's
  `length`), SetMember 4F (object vt+0x2C), Increment 50, Decrement 51, CallMethod 52 (object vt+0x34 with up to 120
  arguments), BitAnd 60, BitOr 61, BitXor 62, BitLShift 63, BitRShift 64, BitURShift 65, Greater 67, GotoFrame 81
  (vt+0x0C), ConstantPool 88, Push 96 (types 0 string, 1 float, 2 null, 3 undefined, 4 register, 5 bool, 6 double, 7
  int, 8 / 9 constant u8 / u16), Jump 99, If 9D (relative to the end of the action). Anything else is skipped (one
  GotoFrame2, 9F, occurs in the packs). There is no DefineFunction / CallFunction: the movies reach the game only
  through variables and object methods.
- The game ↔ movie interface is mostly `_global`: the 767 packs read or write 1,003 distinct `_global` members (most
  used: `Brand`, `slotArcNames`, `selected1..6`, `theArcList`, `arc_increment`, `choice1..5`, `RStick`, the upgrade
  order / name lists, `ShowRoomNames`, `Profilename`, `Fortune`, `updatemoney`, `RacetypeID`, `city`, `lang`,
  `ModeID`, `GameID`, `StartOfTransitionOut` / `EndOfTransitionOut`). The engine side sets and reads them with
  FUN_0020B240 / FUN_0020B208 (e.g. FUN_00320AE8). Clip properties (`_x`, `_alpha`, …) are members of the clip objects.
  Example (`legal_en`): the root stops on frame 0 and zeroes `_global.StartOfTransitionOut` / `EndOfTransitionOut`;
  the `legal` clip's frame event moves it to `_x` −700 with `_alpha` 0, then fades it in by 4 per frame until the game
  starts the transition out.

## Clip instances (properties FUN_0020C2A8 / FUN_0020C618, methods FUN_0020DBC8, update FUN_0020D3D0)

- Fields: +0x08 the place matrix (six floats, written by the place record), +0x20 the world matrix (six floats),
  +0x38 the place colour transform, +0x40 the combined one, +0x48 `text`, +0x4C..+0x4E `textColor` (R, G, B bytes),
  +0x4F the alpha byte, +0x50 u16 `_rotation` (degrees, stored mod 360), +0x54 `_x`, +0x58 `_y`, +0x5C `_xscale`,
  +0x60 `_yscale` (percent), +0x64 the clip's variable object (created on first use, vtable 0x6248B8), +0x6C flags
  (bit 5 visible / placed, bit 0 blocks `gotoAndPlay`), +0x70 `_parent` (none: the clip itself), +0x74 the first
  child, +0x78 the next sibling.
- Properties (string-compared): `this`, `_root` (DAT_0070F1AC), `_global` (DAT_0070F19C), `textColor` (0xRRGGBB),
  `_parent`, `_x`, `_y`, `_xscale`, `_yscale`, `_alpha` (byte · 100 / 255 read; percent · 255 / 100 written),
  `_rotation`, `text` (write); other names go to the character's own handler (vt+0x18 / +0x1C), then the variable
  object. Only edit text has a handler (FUN_00211190 / FUN_00211240): `_width` / `_height` are the character's +0x1C
  / +0x20 in em units × height (+0x1A) / 20480, and writing them changes the character (shared by its instances); no
  shipped movie names either. The variable object (vtable 0x6248B8, also every NewObject; vt+0x28 FUN_0020C540)
  answers `this` with itself (a case-sensitive compare, FUN_00432EC8), then its own members, then the movie's top-level table DAT_0070F1A0, then `_global`'s
  members, so an unqualified name a clip lacks reads the `_global` value (both players). Member tables are searched
  by FUN_0020BEC0 with FUN_00432850, which folds `A`..`Z` to lower case: member names are case-insensitive (the game
  sets `Showcredits`, `bg_options` reads `ShowCredits`; the engine keys its tables by the folded name). Methods: `gotoAndPlay(n)` (frame n − 1 then play; ignored with flag bit 0), `gotoAndStop(n)`, `play`,
  `stop`, `nextFrame`, `prevFrame`, else FUN_0020DDE0 (the `Sound`, `Color.setRGB`, `Math.sin`, `Array` objects
  named in the string table at 0x63F8F0..).
- World update (FUN_0020D3D0, for placed clips, recursively over the children): world = S · R · T · place · parent's
  world (row vectors, the left factor applied first), with S = (`_xscale` / 100, `_yscale` / 100), R the
  `_rotation` (FUN_0020E258) and T = (`_x`, `_y`), so the script properties act *inside* the placement: `legal_en`'s
  root places the `legal` clip at x = +700 px and its CLIP_FRAME script sets `_x` = −700, which puts it on the stage.
  The combined colour transform is the place one concatenated with the parent's (FUN_0020E2D8); its alpha multiplier
  is then scaled by the parent's alpha byte and its R / G / B multipliers by the parent's `textColor` bytes (B, G, R
  order as read). A leaf (no children) is handed to its character's draw (vt+0x0C) with the clip at +0x08 as the
  draw context (so the draw's +0x18 world, +0x38 colour transform and +0x47 alpha are the clip's +0x20, +0x40 and
  +0x4F), in state 2 (3 with the pad's select held) for the focused clip DAT_0070F1A8, else 1.

## Preview player (`FlashPlayer`)

`FlashPlayer` (MC3DE.Formats) runs a pack: clips with the traced properties and methods, place / remove records
(a place with an instance name sets it as a variable of the parent, FUN_00212F10; CLIP_LOAD scripts run when a clip
is placed), frame actions and CLIP_FRAME events, and the VM's opcodes and value rules (pushed null / undefined are an
integer 0; Equals2 compares strings as text, then floats, then integers, and any other pair as equal; RandomNumber
uses the LCG DAT_006157A0). `FlashRaster.DrawClip` draws its clip tree with the world and colour composition of
FUN_0020D3D0. `mc3de flash` writes `played60.png` (60 frames played, no game-side `_global` values).

The movie step (traced 2026-12-06): FUN_0020AC80 adds dt and runs, per 256 / frame-rate seconds (1/60 s for 0x3C00),
the pad focus navigation FUN_0020CBD8 (the nearest button in the pressed direction) and FUN_0020D210, which visits
every clip in pre-order (the clip, then its children through +0x74 / +0x78) and runs its character's vt+0x10. For a
sprite (FUN_0020F9C8) that is: when playing (+0x6C bit 0), each record of the current frame runs its vt+0x0C (the
place / place-with-events / remove / do-action handlers); when stopped, its vt+0x14 (only a place-with-events record
does anything: the CLIP_FRAME events of the clip at its depth, FUN_00213008). Then FUN_0020D358: a stop request
(bit 2, set by `stop`, FUN_005BA348) clears playing, a play request (bit 1, `play`, FUN_005BA338) sets it, and a
playing clip steps to the next frame. Frame jumps (FUN_0020C140: next / previous / goto) step forward one frame at a
time, wrapping at the end, where every child's placed bit (+0x6C bit 5, which the draw tests) is cleared; each frame
passed applies its records' vt+0x10 (place and remove executed, do-action skipped). CLIP_LOAD runs once per parent
(its flag bit 4).

The display list (traced 2026-12-07): a clip's children are a list sorted by ascending depth (+0x6A); the lookup
FUN_0020C8C8 stops at the first deeper child, and the place vt+0x24 FUN_0020C900 (clip vtable 0x624878) returns the
clip already at the depth or allocates one (FUN_0020BFA8: flags +0x6C = 1, playing; frame +0x68 0; no variables) and
links it before the first child whose depth is at or past its own. Either way FUN_0020C0E8 then sets its character
(+0x04), so a place at an occupied depth keeps the clip, its properties and variables, whatever the character; a
sprite (kind 0 / 2) whose frame count is not above the clip's frame is rewound to frame 0. The place-with-events
record (FUN_00212F10) runs its events from the record itself (FUN_00212C80: +0x1C count, +0x20 12-byte entries),
also for a modify (id 0xFFFF), which does not name the clip; the instance name is set on the parent only for a
new-character place (through the parent's vt+0x2C, a tag-5 value; the clip keeps the name pointer at +0x7C). Its
vt+0x10 (0x5BA410) forwards to vt+0x0C, so a frame jump runs these events too; only do-action's vt+0x10 (0x5BA3D8)
does nothing. Remove (FUN_0020C9B8) unlinks the clip at the depth, clearing the focus first when it is the focused
clip. With it,
`legal_en` settles on the stage: the `legal` clip sets `_x` −700 against its +700 placement and fades in. The edit text
fixup FUN_002114F0: when u16 +0x10 is 0 the text pointer is the packing tool's empty string (outside the pack), which
the game replaces by its own (0x63FB23).

## Top-level helpers (FUN_0020DA88 → the movie's table DAT_0070F1A0, +0x40)

FUN_0020DA88 registers by name (FUN_0020BE28; FUN_0020BEC0 finds them): `Math` (an object with the native `sin`,
FUN_0020D6B8: the radian sine FUN_0041C8B0, returning a float), `_global`, and the constructors `Array` (FUN_0020D6F8:
the arguments as members "0".."n − 1" and `length`), `Sound` (FUN_0020D8E0: natives `attachSound` FUN_0020D7A8,
`start` FUN_0020D7D0, `stop` FUN_0020D878) and `Color` (FUN_0020DA10: native `setRGB` FUN_0020D990 and `_target`, the
first argument). Natives are values with tag 6. `setRGB` writes the target clip's +0x4C / +0x4D / +0x4E as the
value's low / middle / high bytes, the reverse of the `textColor` property's order, so (with the draw scaling red by
+0x4E) `setRGB` tints in RGB order while the property's value acts as BGR. A method a clip does not handle is looked up
in this table (FUN_0020DDE0). Across the packs the movies call only the clip methods, `start` / `stop` /
`attachSound` (Sound), `sin` (Math, 1,411 calls) and `setRGB` (34). Both players provide them, and a variable lookup reaches
the table after the object's own members and before `_global`'s (FUN_0020C540, "Clip instances").

Sound (traced 2026-12-06): `attachSound(name)` sets the object's `soundName`; `start` hands it to the game's callback
PTR_00615794 = FUN_00207590, which formats `<bank>:<name>` (`%s:%s`, the bank DAT_006B5178) and plays it at volume 1
on the sound manager's single front-end voice (+0x6C, FUN_00207610: the voice is stopped and given the new sound);
`stop` (PTR_00615798 = FUN_002075E8) stops that voice. The bank is `Hud_MC3` (`Hud_MC3_LM` in one mode) after the
in-game sound set-up FUN_00207248 and `Hud_MC3_GARAGE` after the front-end one FUN_00207700. The movies attach the
garage menu's names (`BODY`, `BUMPER`, `RIMS`, `WINDOW_TINT`, … 67 in all), all listed in `hud_mc3_garage.td`; the
legal and loading movies use no sound. The engine's player queues these requests and plays them on a front-end
voice (`GameAudio::front_end`, with `Hud_MC3_GARAGE`).

## Fill types and previews

The fill style's +0x00 byte uses SWF's fill codes: 0x00 solid, 0x10 linear gradient, 0x41 clipped bitmap (bit 0
clipped, else repeating); bitmap fill matrices map p × 0.05 to normalised UVs (e.g. `legal_en`'s star: ±54 px ×
1/108 + 0.5 = 0..1). Movies are mostly a single root frame whose sprites animate and move by ActionScript: in
`legal_en` the root places the screen sprite 23 at x = 700 px (off the stage) and `bg_main`'s sprite 493 fades in from
an alpha add of −232 over 13 frames.

`FlashRaster` (MC3DE.Formats) draws a frame's display list (records applied in order, by depth; a place with id
0xFFFF modifies the depth's entry) with the shape draw above; `mc3de flash` writes `frame0.png` (the root) and
`sprite_<id>.png` (each sprite the root places, at the origin and at its last frame, nested sprites at theirs).
`legal_en`'s screen sprite renders the black backdrop, the dark-red tile grid fading in, the title logo and the R★
mark and the legal text. Preview-only choices (not traced): nearest texel sampling and a clamp chosen by the fill's bit 0 (the game
repeats every texture, above), colour transforms applied
innermost first, buttons in their up state, edit text with its initial text only, no clip depths and no vector glyph
outlines. The static text matrix is composed before the instance's (FUN_0020E180's operand order there puts the
instance's first; every shipped static-text matrix checked so far is a translation, not confirmed).

## Screen scale

The movie draw (0x20B570) sets DAT_0070F1B0 / B4 to the current camera's viewport width / height (DAT_0070E50C +0x174 /
+0x178, the rectangle +0x16C..+0x178) over the stage's x max / y max (root +0x1C / +0x24), updates the world
(FUN_0020D3D0) and draws, then zeroes both. Every one of the 756 packs has the stage (0, 640, 0, 480), so the port's
stage-to-target stretch (`main.rs`, `flash_triangles`) is the same scale.

## Per-screen values

What each screen's game code writes to and reads from `_global` is screen logic, not the player's: frontend.md
covers the screens traced so far, and the remaining screens are the checklist's U-01 / U-03 / U-04 / U-08.

### Showroom number formatting

The game's `%.Nf` cuts a number to its digits instead of rounding it (`flash::fixed`, 2026-12-22): 20.79 with one digit
is 20.7. FUN_00211720 uses FUN_0020E800 for StringExtract (0x15 / 0x35). Tag 4 promotes
the single to double via FUN_00550CA8 and formats through FUN_00432778 with
`%0.f` at 0x63FA36 for integral values or `%f` at 0x63FA3B otherwise.
In the supplied Buy Vehicles state, Scion tC ValueBarThree at 0x1C47064 is
25.882353. The movie's newvalue at 0x1C48DD4 is 25.799999237060547.
Six decimal places give 25.799999 and the four displayed characters are 25.7
(newstring at 0x1C48E24 points to 0x1C52F00). Native 960x720 showroom after
the change reads 13.6 / 20.7 / 25.7. The underlying stats are unchanged.

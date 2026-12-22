# Movies and still images

Status: IPU stills decoded (`src/MC3DE.Formats/Imaging/Ipu.cs`, `mc3de screens` → PNG); PSS movies demuxed and their audio decoded (`Imaging/Pss.cs`,
`mc3de movies <VIDEO> <out> [--mkv]` → `.m2v` + `.wav`, optionally muxed to `.mkv` by ffmpeg).

## PSS movies (`VIDEO/`)

Boot movies `ROCKSTAR.PSS`, `SDLOGO.PSS`, `MC3INTRO.PSS` (played in order by the app's request 0x11 handler,
overview.md) and folders `REWARD/`, `STORY/`, `TOKYOTUT/`, `TUTORIAL/`, opened as `cdrom1:/video/%s` (`%s.pss`).
PSS is an MPEG-2 program stream (the player is Sony's libmpeg; `mpeg.Play()` → FUN_003A0968). All 106 files
on the disc are laid out the same way:

- Video is stream 0xE0: MPEG-2 Main profile, 512 × 448, frame-rate code 4 (29.97 fps), 4:2:0.
- Audio is private stream 1 (0xBD). Every payload begins with a 4-byte sub-stream header `FF A0 00 00`.
- The first audio payload then carries `SShd` (u32 size 0x18, u32 type 1, u32 rate 12000, u32 channels 2,
  u32 interleave 0x200, 2 × −1) and `SSbd` (u32 body size), 0x28 bytes in all.
- FUN_003A29C0 skips 44 bytes on the first packet and 4 on the others. It passes "rate == 12000" to FUN_003A15C0
  as the ADPCM flag (+5); the raw flag (+6) is always 1.
- When the ADPCM flag is set, FUN_003A15D8 decodes each 0x100 input bytes as 0x40 L, 0x40 R, 0x40 L, 0x40 R. Each
  chunk goes through FUN_003A2350, a standard 4-bit IMA ADPCM decoder: high nibble first, index/step tables at
  0x6185C0 / 0x618600, sample clamped to −0x8000..0x7FFF.
- The output is 256 samples per channel per block (one 0x400-byte SPU2 block: L then R), played at 48 kHz.
- Both channel states (sample, index) reset to 0 per movie (FUN_003A1358 → FUN_003A2340).
- Audio length is therefore body bytes / 48000 per channel (ROCKSTAR: 336,000 B = 7.0 s; video 6.71 s).
- The 24000 branch (each sample doubled) and the raw PCM branch serve the stream player (FUN_003A15C0 from
  0x1AC55C), not movies.

For the engine, `--engine` also turns each video into `.mjv` (our format, `Imaging/MovieFrames.cs`). It holds
"MJV1", width, height, fps numerator and denominator, frame count, u64 frame offsets[n + 1], and the frames as
baseline JPEG (ffmpeg's MPEG-2 decode, `-q:v 2`). The `.m2v` is then deleted. The engine (`mc3::movie`) plays
`<data>/movies/<name>.mjv` with `<name>.wav`, shown 4:3 on black at the stream's frame rate.

### Playing a PSS as it is (PC-09, PC-only)

Where the engine finds no `.mjv` it plays a `.pss` beside it, without ffmpeg: the browser build has the disc's `VIDEO/`
there. `mc3_assets::pss` takes the stream apart as above and `mc3_assets::mpeg2` decodes the video, as far as ISO/IEC
13818-2 is used on the disc. A count over all 106 files (6,294 I, 29,041 P and 69,601 B pictures):

- frame pictures only, none progressive, both frame and field prediction and DCT; no field pictures, dual-prime or
  concealment vectors, and no repeated fields;
- `q_scale_type`, `intra_vlc_format` and `alternate_scan` always 1; DC precision 9 or 10 bits; the default matrices;
- a sequence header with every I picture, most groups open.

The transform is ffmpeg's `simple` one in the same fixed point, so the results can be compared exactly: all 104,936
pictures are byte for byte ffmpeg's (`-idct simple`, YUV), and all 106 soundtracks those of `mc3de movies`. The colours
are converted as the IPU does for the stills below, each chroma sample over its 2 x 2 pixels. That the player's libmpeg
converts with the IPU the same way is inferred, not traced; the `.mjv` path smooths the chroma instead. A picture takes
0.4 ms on the desktop.

## Movie subtitles (traced 2026-12-14, K-03)

L-03 regression coverage checks the first active cue of Story/Sgameint with subtitles enabled and
Tutorial/T180 with subtitles disabled (forced captions). Both must return five distinct nonempty
translations across EN, FR, DE, IT and ES. The legal screen test advances each corresponding Flash
pack 60 frames and checks bitmap and glyph output.

Correction: FUN_005A0070 is the subtitle loader, not a texture bind. The movie object (0x440 bytes, FUN_003643F0) is
created by the movie state's enter FUN_001A99C0 → FUN_003646D0 (DAT_00617BCC) and freed on leaving (0x364708), so its
two subtitle objects start fresh on each entry. FUN_001A99C0 plays the session's movie (+0xE8); with the session's
city +0x00 = 3 (Tokyo) and a name starting with `Tutorial` it tries `TokyoTut` + the name from its '/' first, and the
name itself when that does not play (`movie::tokyo_tutorial`, ported 2026-12-20: until then Tokyo played the other
cities' 27 tutorials). The career's movie start FUN_004C0540 keeps the session's city, which its last cruise
(FUN_004C0270) or race (FUN_004C03B0) start wrote. FUN_003643F0 builds them (0x3B0 bytes each, FUN_0059FCB8, vtable
0x635F98) at movie +4 and +8:
- +4 with the font `minidub`, +8 (the `_h` lines) with `bigstencil` (FUN_005A0028 → FUN_002BB830 under `$/fonts`;
  no name would give `navigator_large`);
- +8's talk and thought colours both (0.95, 0.68, 0, 1);
- both objects' language column +0x34C from DAT_00619AF8 by the jump table 0x658040: 0 (en) → 0, 1 (es) → 4,
  2 (fr) → 1, 3 (de) → 2, 4 (it) → 3, anything else (jp 6) 0 — the files' columns English, French, German,
  Italian, Spanish.

The subtitle object (FUN_0059FCB8): 25 line records of 0x20 bytes from +0x0C (start +0, end +4, the five language
texts +8..+0x18, thought +0x1C) with every start 100000; the line +0x350 = −1; +0x354 = 10; the clock +0x390 = 0;
position (+0x358, +0x35C) = (0.15, 0.6), size (+0x360, +0x364) = (0.7, 0.2); talk colour +0x370 = (1, 1, 1, 1),
thought colour +0x380 = (0.75, 0.9, 0.95, 1); a text box (+0x394, 0x40 bytes, FUN_002BB7C8) with flags 9 (bit 8
wrap, bit 1 centre). FUN_0059FF18(frame W, H, movie w, h) keeps W, H at +0x39C / +0x3A0 and min(W, w), min(H, h)
(a 0 keeps W / H) at +0x3A4 / +0x3A8; FUN_0059FF88 places the box: left (+0x14) and origin x (+4) = (W − w′) / 2 +
pos.x · w′, right (+0x18) = (W − w′) / 2 + (pos.x + size.x) · w′, top (+0x0C) and origin y (+8) = (H − h′) / 2 +
pos.y · h′, bottom (+0x10) = (H − h′) / 2 + (pos.y + size.y) · h′ (all truncated to integers). Vtable slot +0x14
(0x5A0678) registers `Position`, `Talk Color` and `Thought Color` for the widget-settings reader, but no settings
file is read for these objects, so the constructor's values stand.

Loading (FUN_00364758, before `mpeg.Play()`), by the movie subtitles option DAT_006E066A (options +0x2D2,
`CM_Movie_Subtitles_On` / `_Off`):
- on (≠ 0): object +4 loads `<name>` and +8 `<name>_h`;
- off (0): the name's `.txt` / `.pss` extension is stripped and `_tut` appended, so +4 loads `<name>_tut` and +8
  `<name>_tut_h`.
The flags +0x400 / +0x401 keep whether each load succeeded (strings.md "Subtitles": `tune/subtitle/<name>.csv`).
The box flags are then set again: +4's to 9, +8's to 0xA (wrap and bit 2, which FUN_002BC8A0 does not read: left
aligned). After a successful `mpeg.Play()` both objects get FUN_0059FF18(DAT_0070E510, DAT_0070E514, the movie's
width FUN_003A0DB8, height FUN_003A0DC0); the PSS movies are 512 × 448 like the frame, so the box is pos · (512,
448) to (pos + size) · (512, 448). So with the option off only the tutorials' `_tut` / `_tut_h` captions show
(108 `_tut` files, all under `tutorial/` and `tokyotut/`); story and reward movies show nothing.

Per update (FUN_00364A90, after the skip test), for each object whose load succeeded, FUN_005A0628: clock += dt
(DAT_00618E20); when the next record's start ≤ clock the line index steps to it (one step per update).
Per draw (FUN_00364C58, after the picture), for each loaded object, FUN_005A0410: when the index is ≥ 0 and the
clock ≤ that line's end, the text box colour (+0x38) is the talk or thought colour as (r · 255) | (g · 255) << 8 |
(b · 255) << 16 | ((a · 255 + 1) >> 1) << 24; the line's text in the language column (`"%s"`, each byte widened to
u16) is drawn by FUN_002BC8A0(x 0, y 0, scale 1, 1, the font, text, the box) after FUN_0052EBF0(1), the normal blend
FUN_0052ECB8(0, 0x80) and FUN_0052EF40(1, 1), with the box origin re-placed as above. So a line shows from its start until its
end or the next line's start, whichever comes first.

Engine (`mc3::subtitle`, K-03): the movie start loads both files by the option, the update steps the clock after the
skip test, and the draw lays the current line out in `minidub` (wrapped, centred) or `bigstencil` (wrapped, left)
in the 512 × 448 frame and maps it onto the picture rectangle.

The `texture/movie_*.tex` entries are unrelated to the loader. No PS2 executable string names a `_x` suffix: the 216
`*_x.csv` subtitle files (beside each name) are never opened, like the Xbox `xbox/` UI folders.

Skipping (FUN_00364A90, every update):

- The movie clock +0x408 advances 1/60 s per update.
- Nothing happens unless the pad word DAT_006BB588 (last frame) differs from DAT_006BB57C (now).
- With boot flag 0x619B07 set (1 in the executable's data, cleared only by the front-end screen constructor
  FUN_00362F10, so set for the boot movies):
  - a name starting `rockstar` (strncmp 8) is never skipped;
  - `sdlogo` (6) skips after 4 s on any change.
- `mc3intro` (8) skips after 0.5 s on any change.
- Every other movie skips after 0.5 s on a newly pressed start (0x800) or cross (0x40).
- The pad word is ~(data[2] << 8 | data[3]) of the libpad report: L2 1, R2 2, L1 4, R1 8, triangle 0x10,
  circle 0x20, cross 0x40, square 0x80, select 0x100, L3 0x200, R3 0x400, start 0x800, up 0x1000, right 0x2000,
  down 0x4000, left 0x8000. This agrees with all the default maps (controls.md 4.4).

PC override: during rockstar or sdlogo a fresh keyboard, mouse button or pad press ends the
current movie and removes consecutive studio logos from the queue. The main intro remains queued.
Releases and keyboard repeats alone do not skip logos. `mc3intro` at boot skips only once the game has loaded
(loading.md "Boot load"); a ring of dots in the corner shows that it has not. The console rules above describe the reference.

On the keyboard the engine uses the game's unused PC map (`pc_controls_keyboard_only.map`). PAUSE (DIK 25, P)
stands for start, POPUP_SELECT (DIK 28, Enter) for cross, and any other mapped key is a plain pad change.

When playback ends (FUN_003A0B70 returns 3), the movie stops the same way (FUN_00364A38).

Video and audio are written without their PTS: both are taken to start at 0. In the files the first video and
audio PTS are both about 0.045 s.

## Movie list `tune/ps2movies.txt`

Text: `FileCount n { … }`, one entry per line (76 entries: 73 `FileEntryTex`, 3 `FileEntryTexComplex`):

```
FileEntryTex         <name> <category> <condition-kind> <condition> <texture>
FileEntryTexComplex  <name> <category> <texture> <n> (<condition-kind> <condition>) x n
```

- name: the `.pss` file (`T180`, `Swcrace`, …); category: `Tutorial`, `Story`, … (the `VIDEO/` folder);
- condition: `default default` (always available) or `Movie <unlock>` where `<unlock>` names an unlock file
  (`CareerIntro`, `WorldChampUnlocked`, `TokyoIntro`, `SUVAbility`, … the `tune/progress` conditions, F-74); the
  complex form lists several alternatives (e.g. `Tagro` is unlocked by `SUVAbility` or `LuxuryAbility`);
- texture: the thumbnail (`movie_<name>`).

GU-166: `nav_movies.rs` reads the table in file order at map open. Eight default entries need no
completed task. The remaining entries check the active profile's retired tasks. Complex entries
accept any named alternative. The PAL test checks all 76 rows. The map uses the localized name
and `nv_<category>` with the entry's texture in movieDesc. FUN_002703C8's ViewMovie value 2
queues the category/name through the native player separately from career progression. On a
disposable Atlanta save the list contained 30 clips. Playing Tutorial/T2wheel and skipping
returned to its thumbnail and title with the same car position.

## Texture movies `tune/texmovie/*.movie`

Tune text without a class block: `rate <frames per second>` and a playback mode word (`rock` in both shipped files,
`s_anim_lights1/2`: animated light signs).

## IPU stills (`texture/*.ipu`, 18 files)

PS2 IPU intra-coded images (decoded by the IPU unit; MPEG-1/2 intra macroblocks, then colour conversion):
`char[4] "ipum"`, u32 data size (file size − 8), u16 width, u16 height, u32 frame count, then the IPU bitstream.
All 18 are 512x448 single frames: the city loading screens `atlanta_ls`, `detroit_ls`, `sd_ls`, `mciii`,
`ui_loadfrontend`, `ui_loadscreen_raceeditor`, and the legal screens `legal`, `legal_<lang>`, `legal_pal[_<lang>]`.

### How the game decodes an IPU still (FUN_00526460 → FUN_005261A8)

The file is read whole (`texture/<name>.ipu`); with magic `ipum` and frame count 1 it resets the IPU
(`IPU_CTRL = 0x40000000`, `IPU_CMD = 0`), DMAs the bitstream from file offset 16 (size rounded up to quadwords)
to the IPU (`ch4 IPU_TO`) and receives w·h·4 bytes (`ch3 IPU_FROM`), sets `IPU_CTRL = (flags & 0xFFFB) << 16`
with the flags from FUN_00526130, and issues one **IDEC** command `0x10010000 | DTD << 24` (quantiser scale code 1,
DTD from flag bit 2): the IPU decodes the intra macroblocks and colour-converts them to RGB32 in macroblock order
(16x16 pixels = 0x400 bytes). The game then reorders to rows and keeps RGB (alpha dropped) into a 24-bit texture,
**flipping vertically** (textures are stored bottom-up): output row y takes macroblock row (h − 1 − y) / 16 and line 15 − (y mod 16). In macroblock order the image is upright, which is what the PNG export keeps. Afterwards
it sends `IPU_CMD = 0x40000020` (FDEC 32 bits).

### Which screens the game actually shows

The loading screens are **Flash** packs, not these stills: FUN_001AB138 builds the name from the city's letter
(`loading_generic_<a|d|s|t>`, `loadscreen_garage_…`, `loadscreen_career_%s`, `loadscreen_career_class_%s%d`,
`loadscreen_career_filler_%s%02d`, `loadscreen_career_tokyo_%s`, `loadscreen_career_tournament_%s`) and loads
`flash/<name>.pck` (X-15). No code or tune names `atlanta_ls`, `detroit_ls`, `sd_ls`, `mciii`, `ui_loadfrontend` or
`ui_loadscreen_raceeditor` (the last two still show Midnight Club II art), so those IPU files look like leftovers;
the legal screens are built from `legal_%s` (0x639294).

## Resuming the engine export

Use setup --movies or movies --engine --resume with ffmpeg on PATH. The
engine export checks each PSS independently. Both outputs must be at least
as recent as the source. Check the MJV1 header, increasing offsets and
final length, and the RIFF and data lengths in the paired PCM WAV. These
checks catch truncation but cannot detect every corrupt payload. Rebuild
without --resume when changing encoders.

Local PAL verification covered 106 pairs. An independent scan found JPEG
start and end markers for all 104,936 indexed frames and stereo 48 kHz
WAV headers. A second pass skipped all 106 pairs. The hidden career run
played the 1,140-frame Tutorial/Tcustom with visible captions. This
does not establish PCSX2 subtitle alignment (pcsx2-parity.md, "Movies").

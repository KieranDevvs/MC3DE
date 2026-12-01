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

FUN_00364758 also binds two textures as the movie's render targets (FUN_005A0070): `%s` and `%s_h`. The name has
its `.txt` / `.pss` extension stripped and, when DAT_006E066A is 0, `_tut` appended. These are the
`texture/movie_*.tex` entries, which let a movie play on a menu card. There are no movie subtitles.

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

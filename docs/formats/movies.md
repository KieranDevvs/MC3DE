# Movies and still images

Status: **partial** (F-110 / F-111). Formats and lists are identified; the IPU/PSS decode is not written yet.

## PSS movies (`VIDEO/`)

Boot movies `ROCKSTAR.PSS`, `SDLOGO.PSS`, `MC3INTRO.PSS` (played in order by the app's request 0x11 handler,
overview.md) and folders `REWARD/`, `STORY/`, `TOKYOTUT/`, `TUTORIAL/`, opened as `cdrom1:/video/%s` (`%s.pss`).
PSS = MPEG-2 program stream with PS2 ADPCM audio (F-110).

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

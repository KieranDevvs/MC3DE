# Phase 1 — Disc survey

Disc: **Midnight Club 3: DUB Edition Remix**, PAL (Europe/Australia), serial **SLES-53717**, version 1.01.
Built 2005-12-13. Volume label `MC3REMIX`.

## Disc layout

Dual-layer DVD-9. Each layer has its own ISO 9660 filesystem; layer 1 starts at
sector `L0 - 16` (L0 = 2,084,960) and its sector numbers are relative to that.
Standard tools (7-Zip) read only layer 0. `tools/iso/ps2iso.py` reads both.

176 files, 5.46 GB of real data (the rest of the 8.5 GB image is padding).

| Layer | Contents |
|---|---|
| 0 | Boot executable, IOP modules, network GUI, the four `.DAT` archives |
| 1 | FMV only: `VIDEO/**.PSS` (intro, story cut-scenes, tutorials, car reward videos) |

### Layer 0 files of interest

| File | Size | What it is |
|---|---|---|
| `SYSTEM.CNF` | 54 B | Boot config: `BOOT2 = cdrom0:\SLES_537.17;1`, `VMODE = PAL` |
| `SLES_537.17` | 5.0 MB | **Main game executable** (MIPS R5900 ELF) |
| `ASSETS.DAT` | 1.44 GB | Main asset archive, 18,416 entries (models, anims, physics, city data…) |
| `TEXTURE.DAT` | 795 MB | Texture archive, 268 entries, uncompressed |
| `STREAMS.DAT` | 1.03 GB | Streamed audio (music, speech), 2,213 entries, hashed names |
| `BANKS.DAT` | 53 MB | Sound-effect banks (`*.bnk`), 283 entries, uncompressed |
| `SYSTEM/*.IRX` | small | IOP modules: pad (`PADMAN`), memory card, audio (`SCREAM`, `SNDRV*`, `AUDVAG`), USB keyboard, network |
| `NTGUIDVD.ELF`, `NETGUI/`, `DNAS.REL` | | Sony online setup GUI and DNAS online auth: **not needed for a port** |

## Main executable — `SLES_537.17`

- 32-bit little-endian MIPS ELF, one loadable segment at `0x001A0000`, entry `0x001A0008`.
- **No symbol table**, but **section headers are intact** (113 sections):
  - `.text` 4.3 MB of code at `0x1A0000`
  - `.vutext` 175 KB + ~100 `.DVP.overlay.*` sections: **VU1 microcode**, the vector-unit programs that transform and light geometry. The graphics phase must reimplement these.
  - `.data`, `.rodata`, `.bss`, `.spad` (scratchpad RAM at `0x70000000`)
- Strings leak a few internal names: source tree `c:\soft\mc35\src\...`, asset root `T:\mc3\assets`, files such as `hash.cpp`, `parse.cpp`, `bank.cpp`.
- No C++ RTTI type names found (likely built without RTTI). Expect function names to be recovered manually.

## Archive formats

### `Dave` / `DAVE` container (ASSETS, TEXTURE, BANKS)

```
0x000  char[4]  magic      "Dave" = packed names, "DAVE" = plain names
0x004  u32      count
0x008  u32      dir_size   size of the directory block
0x00C  u32      names_size size of the name table
0x800           directory: count x 16-byte entries
0x800+dir_size  name table
```

Directory entry (16 bytes, little-endian):

```
u32 name_offset   byte offset into the name table
u32 data_offset   absolute offset in the .DAT
u32 size          uncompressed size
u32 stored_size   bytes on disc; if != size the data is raw DEFLATE (zlib, no header)
```

- **`DAVE`** (BANKS.DAT): names are plain NUL-terminated ASCII. Fully readable today.
- **`Dave`** (ASSETS.DAT, TEXTURE.DAT): names are **6-bit packed**, LSB-first, each name byte-aligned,
  using the alphabet at `0x619F88` in the executable:
  `\0 #$()-./?0123456789_abcdefghijklmnopqrstuvwxyz~` (index 0 = end of name).
  **Solved** from the game's decoder `FUN_004fa0d0` (ported in `DaveNameDecoder.cs`):
  if the first code is 56 or more, the name starts with the first
  `N = (code0 - 56) | (code1 & 0x1F) << 3` characters of the **previous directory entry's** name,
  and its own characters follow from bit 12. Otherwise the codes are the name.
- Names are sorted (ordinal). Directories have their own entries (ending in `/`, size 0).
- Compression: 15,476 of 18,416 ASSETS entries are raw DEFLATE; all inflate to the exact `size`.
- **Duplicates:** 710 ASSETS names appear more than once (1,525 extra copies) with identical content
  at different offsets, almost certainly placed next to related data to reduce DVD seeks.

ASSETS.DAT holds 15,100 distinct files (1.5 GB) in 1,791 directories. Top-level folders:
`anim`, `audio`, `city`, `cutscene`, `flash`, `fonts`, `fx`, `geometry`, `model`, `ped`,
`physicslib`, `resources`, `rider`, `shaderlib`, `texture`, `tune`, `vehicle`, plus one
`vp_<car>.dat` per vehicle. Most common types: `.anim`, `.tex`, `.pck`, `.play`, `.ui`, `.carcfg`,
`.rinf`, `.rac`, `.cs`, `.csv`, `.mesh`, `.td`. Some Xbox leftovers (`*_xbox.gmf`, `xboxrscdone.txt`)
show the archive is shared with the Xbox build.

TEXTURE.DAT holds per-city, per-time, per-weather texture packs
(e.g. `resources/city/atlanta_midnight_rainy.ppf`, ~58 MB each).

### `Hash` container (STREAMS.DAT)

```
0x000  char[4] "Hash"
0x004  u32     count (2,213)
0x008  entries: count x { u32 name_hash, u32 offset, u32 size }
```

Names are hashes only; the original names (and the hash function) must come from the executable.

## Open questions (carry into Phase 2)

1. ~~Dave prefix back-references~~ — solved, see above.
2. **STREAMS.DAT name hash.** Find the hash function and the name list that feeds it.
3. Formats inside ASSETS (`.anim`, `.physics`, `.pck`, city `.dat`, models) and TEXTURE (likely PS2 GS texture data).
4. `.PSS` videos are standard Sony MPEG-2 + ADPCM streams. FFmpeg can likely play them as-is.

# Audio — STREAMS.DAT and BANKS.DAT

All audio is Sony **PS-ADPCM** ("VAG": 16-byte frames = shift/filter byte, flags byte, 28 4-bit samples).
Code: `src/MC3DE.Formats/Audio/`. Commands: `mc3de streams`, `mc3de banks`.

## STREAMS.DAT — music and speech

`Hash` archive (names are 32-bit hashes; see `phase1-disc-survey.md`). Every one of the 2,213 entries is an
`RSTM` stream:

```
0x00 "RSTM"
0x08 u32 sample rate      18000 / 24000 / 32000
0x0C u32 channels         1 or 2
0x18 u32 data size        (entry size = 0x800 + data size)
0x1C u32 channels x 16    interleave: one 16-byte frame per channel, alternating
0x800 PS-ADPCM data
```

- 1,840 mono 18 kHz (speech), 373 stereo (18/24/32 kHz; music and longer cues).
- Stereo interleave verified by left/right correlation: ~0.99 at 16 bytes, ~0 at any other block size.
- **Stream names**: the archive stores a 32-bit hash per stream. The game hashes the path plus `.rsm` on the EE
  (`FUN_004F9298`) and binary-searches the 12-byte entries (`FUN_004F9318`), then sends offset/size to the IOP
  streamer (`AUDVAG.IRX`):

  ```
  h = 0; i = 1
  for each byte c: c = upper(c); if c == '\' then c = '/'; h = rotl(h, 1) + c * i; i++
  ```

  Paths come from the playlists `tune/audio/playlist/**.play` ("num_songs: n", then one path per line, e.g.
  `music\Techno\PlumpDJs_TheRubOff`): 1,762 of 2,213 streams named (`StreamNames.cs`): music 135 (127 songs +
  transitions), speech 1,535, ambiences 85, engine revs 7. 451 remain unnamed (speech not in any playlist).

## BANKS.DAT — sound effects

`DAVE` archive of 283 `.bnk` banks (`Ambient_*`, `Impacts_*`, `Hud_*`, engines...).

```
0x00 u32 3, u32 2, u32 0x18 (offset of "SBlk"), u32 ?, u32 dataOffset, u32 dataSize
0x18 "SBlk"  per-sample parameter table (pitch/rate and loop data; layout not decoded yet)
dataOffset   PS-ADPCM samples back to back
```

The banks are Sony **989 Sound / SCREAM** banks (`SBlk` version 3; format understanding from vgmstream's
`bnk_sony.c` notes, implementation independent):

```
SBlk +0x16 u16 sounds, +0x18 u16 grains, +0x1A u16 waveforms
     +0x20 grain table (8 bytes: u16 info, u16 type; 0x0100 = tone, info = tone record offset)
     +0x34 tone table (0x18-byte records)
tone +0x02 s8 center note, +0x03 u8 fine (1/128 semitone), +0x10 u32 offset in the data region
     +0x14 size (0 in v3: the waveform runs to the first PS-ADPCM end-flag frame)
rate = 48000 * 2^((60 + center + fine/128) / 12)
```

All 283 banks read through their tone tables: **3,361 sounds** (2,574 looping) with per-sound rates,
mostly 13-27 kHz. (Splitting at end flags alone over-counted, 4,148, because looped tones contain several
end-flag frames.)

## Engine sounds (`audio/banks/<bank>.td`)

Text tables mapping layer names to sound indices in the car's engine bank (`E_<car>.bnk`, variants `E_<car>1..9`):

```
TD_FILE 3.0
NUMSOUNDS 8
	HIGH_ENGINE 0 1   HIGH_TAIL 1 1   IDLE_ENGINE 2 1   IDLE_TAIL 3 1
	LOW_ENGINE 4 1    LOW_TAIL 5 1    MID_ENGINE 6 1    MID_TAIL 7 1
```

Four RPM bands (idle, low, mid, high), each with an engine (on load) and a tail (exhaust / off load) loop. The
reference RPM of each band and the crossfade are not decoded yet; the engine uses 900 / 2500 / 4500 / 6500.

## Engine export (`mc3de audio`)

`out/engine/audio/`: `streams/<path>.rstm` (raw RSTM, named), `banks/<bank>.mc3bank` ("MC3B", version 1, count,
{offset, length, rate, flags(1 = loops)}, then the PS-ADPCM data), `engines/*.td`, `tune/**` (playlists, surface and
mix tunes). The engine decodes PS-ADPCM itself (`mc3-audio`).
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
- Stream names are hashes; the hash function and name list (from the executable) are still to be found.

## BANKS.DAT — sound effects

`DAVE` archive of 283 `.bnk` banks (`Ambient_*`, `Impacts_*`, `Hud_*`, engines...).

```
0x00 u32 3, u32 2, u32 0x18 (offset of "SBlk"), u32 ?, u32 dataOffset, u32 dataSize
0x18 "SBlk"  per-sample parameter table (pitch/rate and loop data; layout not decoded yet)
dataOffset   PS-ADPCM samples back to back
```

Samples are split at frames whose flags byte has bit 0 set (1 = end, 3 = loop end, 7 = end/silent);
flag 6 marks a loop start and 2 a loop body. 4,148 sounds, 3,360 looping.

Sample rates: only a handful of standard rates appear in the tables, so per-sample rates are probably stored
as SPU pitch values. Until decoded, `mc3de banks` writes at a fixed rate (`--rate`, default 22050).

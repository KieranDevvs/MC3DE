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
  `music\Techno\PlumpDJs_TheRubOff`): 1,771 of 2,213 streams named (`StreamNames.cs`, with the nine below): music 135 (127 songs +
  transitions), speech 1,535, ambiences 85, engine revs 7. 442 remain unnamed (speech not in any playlist).
  The garage's drive-outs are `garage/<class>.rsm` (class names DAT_00619A40; FUN_00332090): culture, suv,
  performance, luxury, muscle, chopper, sportbike, copcar and copbike exist, 4.6 to 5.1 s mono; dirtbike and atv do not.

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
`.td` holds only the names: each band's MinRPM / MaxRPM / MidRPM (pitch reference) come from the car pack's vehAudio
samples (`<bank>:<NAME>`, "Engine sound model" below), which also gives the crossfade (sample mix, step 6).

Reader FUN_004481C0 (`TD_FILE` ≥ 3.0, `NUMSOUNDS n`, then n × name (≤ 31 chars), sound index, flag): each entry is a
0x1C-byte object (vtable 0x6327A8) with the index at +0x08, the bank at +0x0C, the flag at +0x10 (read by vtable
slot +0x1C, FUN_0044AA28 turns it into a bool) and the `<bank>:<name>` hash at +0x14. The flag keeps a sound alive
while it is silent: when a playing sound's volume falls below 0.005, a flagged one releases its voice
(FUN_0044A4D8) and starts it again once the volume rises past 0.005 (FUN_0044A1E8; FUN_0044ACA0, FUN_0044B1B0,
FUN_0044B8D8, FUN_0058BA40), while an unflagged one stops / is marked finished (+0x6C = 1). Before playing a flagged
sound, FUN_0044CEC8 also sends IOP command 0x4003 with the bank handle (FUN_003C89C0; its IOP side is not traced).
In the shipped tables the engine, tail, drive and skid loops carry 1 and horns and one-shots mostly 0 (2,080 vs 646
entries).

## Engine export (`mc3de audio`)

`out/engine/audio/`: `streams/<path>.rstm` (raw RSTM, named), `banks/<bank>.mc3bank` ("MC3B", version 2, samples,
sounds, samples x {offset, length, rate, flags(1 = loops)}, sounds x {volume, tones, tones x {sample, volume, pan}},
then the PS-ADPCM data), `engines/*.td`, `vehicles/<vp>.json` (the car pack's vehAudio record), `tune/**`
(playlists, surface and mix tunes). The engine decodes PS-ADPCM itself (`mc3-audio`).

## Engine sound model (traced from SLES_537.17)

Traced 2026-12-01. These are behaviours, not tuning. Addresses are code in the executable.

### Data (car pack, per upgrade level 0-4)
The `vehAudio` record (car pack) has a flag at +0xC. When the flag is 0, the level is
`min(4, cfg[+0x56] + cfg[+0x52])` (exhaust + engine levels); when it is set, the level is 0. The other per-level
records use, with the same flag rule: turbo +0x60[min(2, cfg +0x55)] (FUN_002D23E8), tyres +0x30[min(2, cfg +0x5E)]
(FUN_002D2418), backfire +0x54[min(2, cfg +0x53)] (FUN_002D2448), gear shift +0x48[min(2, cfg +0x5A)] (FUN_002D2478)
and the suspension sounds +0x3C[2 with cfg +0x60, else 1 with cfg +0x5F, else 0] (FUN_002D24A8). Ported as
`engine_sound::AudioLevels` from the player's and each opponent's carcfg (every pack has 5 / 3 / 3 / 3 / 3 records).
- +0x6C[5] **Engine** objects; +0x80[5] **Exhaust** objects (both use the engine-audio class); +0x94[5] params.
- Engine-audio object: MinRPMRec +0x24, MaxRPMRec +0x28, NearDist +0x2C, FarDist +0x30,
  +0x34 sample count, +0x38 → 8 x {Sample[32], MinRPM +0x20, MaxRPM +0x24, MidRPM +0x28} (0x2C each),
  Warble* +0x3C..+0x58, BoostMixPercent +0x5C, BoostMixRate +0x60, HighPitchCurveEngageGear +0x64 (int),
  EngineRevSound +0x68, curves +0x88 Volume, +0x8C Pitch, +0x90 HighPitch, +0x94 UpShift, +0x98 DownShift.
- Curve (`FUN_00204xxx`): MinX +4, MinY +8, MaxX +0xC, MaxY +0x10, count +0x14, segments +0x18 (0x24 each:
  end X +0x10, y = a·x²+b·x+c with a,b,c at +0x18/+0x1C/+0x20).
  - `raw(x)`: the first segment with x ≤ end. Past the last segment, x clamps to the last end.
  - `norm(x)`: clamp01((raw'(x)·MaxY − MinY)/(MaxY − MinY)), where raw' returns 1.0 past the last segment.
- Params (names matched by how the code uses each field; no direct string references were found):
  - Exhaust: ExhaustMixBoost +4, ExhaustMixBoostOne +8, ExhaustIdleCutoff +0x38.
  - Engine gain: EngineVolDefault +0xC, EngineMaxGain +0x10, EnginePostUp/DownShiftMaxGain +0x14/+0x18.
  - Turbo: TurboApproachRate +0x1C, TurboAttenuationPct +0x44, TurboVolDefault +0x48, TurboMaxGain +0x4C.
  - Rev time: RevTimeMin/Max +0x20/+0x24.
  - RPM range: IdealRPMBlend +0x28, IdleRPMMode +0x54, MaxRPMMode +0x58, LastGearRPMMode +0x5C.
  - Shift timing: ShiftMixDuration +0x2C, PostUp/DownShiftMixDuration +0x30/+0x34.
  - Smoothing and other: ThrottleApproach +0x3C, NormalizedRPMApproach +0x40, WheeliePitchBoost +0x50.

### Per frame (`FUN_002d0cf8`; dt = DAT_00618e20 = 1/60)
1. rpm = engine.angVel(+8) × 9.549296. Engine idle/opt/max are at +0x48/+0x40/+0x44, in rad/s.
2. Target (`FUN_002d06a0`):
   - lo = IdleRPMMode ? idle : 0.
   - The mode is MaxRPMMode, or LastGearRPMMode when in the top gear.
   - hi depends on the mode: 1 → opt·Blend + max·(1−Blend); 2 → opt; otherwise max.
   - In a wheelie, rpm ×= WheeliePitchBoost.
   - x = clamp01((rpm−lo)/(hi−lo)).
3. Smoothed x (+0x18) approaches the target at NormalizedRPMApproach per second.
4. Both objects get SetShift(state, time) and then SetInput(x) (`FUN_002ebfc8`):
   - With a shift active, s = raw(Up/DownShiftCurve, t).
   - Otherwise x = norm(Pitch, or HighPitch when gear ≥ EngageGear, x) + s.
   - Clamp, then rpmOut = MinRPMRec + x·(MaxRPMRec − MinRPMRec).
5. Gains:
   - Engine gain = `FUN_002d0838`: the shift state machine plus smoothed throttle.
   - Exhaust gain = `FUN_002d0b20`: load = |torque|/maxTorque, with an idle cutoff.
   - The pitch scale is 1.0 for both.
6. Sample mix (`FUN_002ebb20`), for each sample i:
   - Active when Min ≤ rpm < Max; sample 0 also takes rpm below its Min.
   - It crossfades out linearly from the next sample's MinRPM to its own Max.
   - Pitch = rpm/MidRPM.
   - Volume ×= norm(VolumeCurve, x).
   - Warble (mode from `FUN_002ebee8`) adds random volume/RPM jitter (MSVC LCG) or the reverse sine.
   - Boost mix approaches BoostMixPercent at BoostMixRate and is reset when rpm/redline > 0.95.
7. Voice (`FUN_0044b270`):
   - gain = vol × att × group volume, where att = (1−(d−Near)/(Far−Near))² (pow 2.0, DAT_00619348).
   - Doppler pitch = 340/(Δd·60·2 + 340), clamped to [0.125, 4] (flags 0x28).
   - The player car uses group "Player Car" (volumegroup.mix: 0.87).

### Positional voices: listener choice, attenuation and pan (FUN_0044B6E8 → FUN_0044B270)

Each positional voice (position +0x3C..+0x44) picks the nearest listener (0x80-byte records from DAT_006D6CD0,
count DAT_0071550C, its index at +0x6E; nearest by the distance origin +0x30, the first on a tie; none → FUN_0044C2D8
fills a default). The list is cleared each frame (0x44C1F4) and refilled by FUN_0044BDE0(matrix, distance origin, flag),
at most four, called from the player update (0x512208 / 0x512A84 / 0x512C60) — one listener per local player's
camera in split-screen (ported: `Game::listeners`, `nearest_listener`). Within the voice's range (squared distance ≤ +0x5C), FUN_0044B270 computes:
- the gain: 1 inside Near (+0x54), 0 beyond Far (+0x58), else (1 − (d − Near)/(Far − Near))^e. The exponent e is
  +0x64 when +0x6D is set, else DAT_00619348 = 2.
- the pan value p, by mode +0x70 & 7:
  - mode 1: p = 0;
  - mode 3: p = a draw from the shared seed DAT_006D5558, in 0..1;
  - otherwise, with u = (voice − listener +0x24)/d: p = u · the listener's x row (+0x00);
    - mode 2 halves it;
    - other modes use p = 2 − p when the voice is behind (u.z·x.x − u.x·x.z > 0).
  So p runs −1 (left) … 0 (ahead) … 1 (right) … 2 (behind) … 3.
- Doppler (flag 0x08), as above: the distance change × 60 is doubled with flag 0x20, else × 0.125 with flag 0x100
  (0x44B618..0x44B63C; the traffic horn's voice, flags 0x108).

The caller stores the gain at +0x60 (flag 1). Unless the mono option DAT_00715504 is set, it clamps p to −1..3 and
re-sends it (flag 4, FUN_0044A738) when it moves more than 0.02. The flush FUN_0044ACA0 then calls the playback
handle's vt+0x30.

For the stream handle (vtable 0x632900, 0x44D940) that is FUN_003C9238:
- degrees = trunc(p · 90), +360 when p < 0, 360 → 0;
- FUN_003C9280 reads a 360-entry table at 0x65E6C8 of (L, R) = (cos(45° + deg/2), sin(45° + deg/2)): 0.707 each
  ahead, (0, 1) at 90°, (−0.707, 0.707) behind, (−1, 0) at 270°, negative meaning phase-inverted;
- it negates both when that lands closer to the previous pair (+0x0C / +0x10);
- it sends them ×16383 (IOP command 0x200C). AUDVAG (0x59A4) refuses it unless its last output mode command is 32
  (surround); its stream volume write (0x3F94) multiplies each side by the pair / 16383 only then (a negative one
  sets the phase-invert bit), and every stream starts with 11585 / 11585 (0x2FB0), so in surround all streams play
  at 0.707 per side and in stereo / mono they are unpanned (`mc3_audio::stream_gains`).

The bank-sound handle (vtable 0x632968, stored by 0x44CD28) has vt+0x40 = 0x44D130 → FUN_003C8BE0, which sends two
values ×1000 (command 0x400C); its second argument is not traced. The engine plays effects centred (A-01). (Its vt+0x30
FUN_0044D080 clamps a value to −1..3 for FUN_003C8AA8; vt+0x34 FUN_0044D0B8 is the reverb send, "Global reverb".)

### SCREAM sounds and the IOP volume path
- SBlk +0x16 u16 sound count, +0x1C sound table offset (12 bytes per sound): +0x00 u8 volume (0-127),
  +0x04 u8 grain count, +0x08 u32 byte offset of the first grain in the grain table. A `.td` index is a sound index.
- Tone record: +0x01 u8 volume, +0x02 s8 centre note, +0x03 fine, +0x04 s16 pan in degrees (engine pairs use ±5°),
  +0x0A..+0x0D ADSR, +0x10 data offset. Engine sounds are one or two tone grains started together (stereo pairs).
- EE → IOP: pitch is sent in cents (1200·log2 p, FUN_003c8a60, command 0x400A); volume as (√v − 1)·5000
  (FUN_003c89f0, command 0x4006). SNDSCRM.IRX rescales it linearly: (x + 5000)·scale/5000 (×1024, ×0x7FFF or ×127
  depending on the command), so the play volume is 127·√v; SCREAM squares voice volumes (below), so the SPU
  amplitude is proportional to v.
- `.mc3bank` version 2 carries the sound table (see `mc3de audio`).

### SCREAM voice volume and pan (SCREAM.IRX / SNDSCRM.IRX)
The game loads `libsd`, `scream` (SCREAM.IRX, the 989snd library, 62 exports) and `sndscrm` (the RPC server; or
`audvag` for the streaming variant), FUN_0056A440. IRX text starts at file offset 0xA0.
- Voice volume (SCREAM 0xE4A8, called at 0x43FC and 0x5B80): three (volume, pan) pairs: sound, tone and play.
  t = 258·v1·v3 / 127, then t·v2 / 127 (32766 at 127 / 127 / 127). Output mode (0x1196C, export 15) 1 = mono:
  both sides t. Otherwise a = (p1 + p2 + p3 + 90) mod 360 (degrees, 0 centre, 90 right) indexes the table at
  0x111DC: 180 pairs 16383·(cos(k/2°), sin(k/2°)); a < 180 gives (L, R) = t·table[a] / 16383, behind gives
  (L, R) = t·(sin, cos)[a − 180] / 16383, and in mode 0 one rear channel is negated (picked from the signs of the
  voice's previous volumes; mode 2 keeps both positive). SNDSCRM sets mode 0 at init and 1 / 2 / 0 on EE commands.
- Register conversion (0xEDD0, called for VOLL and VOLR at 0x5BA4 / 0x5BC0; the register code is
  (voice / 24) | (voice % 24) << 1, + 0x100 for R): for a volume group below 15 (the playing sound's +0x17, copied
  from the SBlk sound record's byte +1), x = min(side, 32766) · (group volume 0x1186C[g] · duck 0x118EC[g] >> 16)
  / 1024 (both arrays start at unity, 1024 and 0x10000), then x² / 32767 with x's sign; groups ≥ 15 pass the
  value through. The caller halves it, so a full voice is 0x3FFF, the register's full scale. Every shipped bank
  sound is in group 0 (2,175), 12 (248) or 13 (303), so the output amplitude per side is
  (s_sound · s_tone · √v · table)²: v · (s_sound · s_tone)² with pan gains cos² / sin² (0.5 each at centre).
  The group volumes (groups 0 / 12 / 13, (x + 5000)·1024 / 5000) are set by AUDVAG's command 0x100D (SNDSCRM's
  0x100A); the EE sends it (FUN_003C8348, (v − 1)·5000) only with v = 0 (the global mute FUN_00207C70 around loads,
  the shutdown) and v = 1 (the unmute FUN_00207CE0 at the race start and in the front end, the sound start-up), so
  they are unity whenever sounds play (GU-92).
- Output mode: the game runs AUDVAG (FUN_0056A440 is passed 4 by the sound manager, so `audvag`, RPC 0xBCFF; the
  other commands here were read from SNDSCRM and are re-checked under GU-92). AUDVAG command 0x1012 (case 18,
  0x12AC) maps 29 → mode 1 (mono), 30 → mode 2 with the cos / sin table (export 95(0)), 32 → mode 0 with the linear
  table 0x114AC (export 95(1): (16383, 182·k) below 90°, (16383, 16383) at 90°, (182·(180 − k), 16383) above);
  its init (0xF48) sets mode 0 and leaves the cos / sin table. The EE sends 0x1E / 0x20 / 0x1D for the options'
  stereo / surround / mono (+0x2E4 0 / 1 / 2) when the value differs from the sound manager's +0x80 (0 at
  construction, FUN_00206DB8), so an untouched stereo setting keeps the init's mode 0. (SNDSCRM's own command is
  0x1013 with 24 / 25 / 27.) Ported: `mc3_audio::set_output_mode`, `settings::sync_sound_mode`. Rear half in mode 0: with the previous volumes (L, R) both ≥ 0 the smaller side
  is negated (L on a tie); L < 0 ≤ R keeps negating L; R < 0 ≤ L keeps negating R; both < 0 negates R if L < R,
  else L. A front pan after negative volumes (0xE5EC..0xE6E8): one
  negative gives both sides the louder one's sign (its value over its magnitude, so ±1), both negative keep it. Ported
  2026-12-22 for playing voices (`mc3_audio::carry_pan`).
  Shipped tone pans are 0–359°; three tones sit behind (180° ×2, 207°).
- SPU2 levels (SNDSCRM init 0x1170.., the same in AUDVAG): MMIX 0xFC0 / 0xFCC, core 1 AVOL (core 0 input) 0x7FFF,
  core 0 and core 1 MVOL 0x3FFF, effect returns EVOL 0. SCREAM's `SetMasterVolume(group, v)` (export 13, 0xE358)
  writes core 1 MVOL = v·0x3FFF / 1024 only for group 16, and SNDSCRM calls it only for groups 0, 12 and 13, so
  the output masters stay at full scale. Core 1 BVOL is set from an EE command (0xF18).

### SCREAM grain sequencer (SCREAM.IRX)
Traced 2026-12-01 from SCREAM.IRX (text at file offset 0xA0). Ported in `mc3_audio::scream` and run by `sound::ToneSet`.

A bank sound is a program of grains (sound record +0x04 count, +0x08 first). Grain (8 bytes): u32 = data (24 bits)
| type << 24, u16 delay at +4. The data of tone (1, 9), LFO (4) and child-sound (5) grains is an offset from the
SBlk +0x34 table base (the bank's record area); for the others its three bytes are arguments b0, b1, b2.
- Timing: the IOP timer (timrman SetupHardTimer / SetTimerHandler at 0x6A18) fires every USec2SysClock(1 s) / 240,
  so a tick is 1/240 s (0x6BC8 also returns 240). A sound starts (0x3600) with index 0 and wait = grain 0's delay;
  each tick (0x3D00) decrements the wait and, at 0, runs grains (0x5784) until one leaves a wait: after a grain,
  index + 1 and wait = that grain's delay + the handler's return. A return of −1 ends the sound. Past the last grain
  the sound ends once no voice or child plays (index −1 meanwhile).
- Handlers (table at 0x10E88, by type): 0, 2, 3 return 0; **1 / 9 tone** (0x3F74): key on the tone record. Its
  volume +0x01 and pan +0x04 are values, or −1..−4 = the sound's register 0-3, −5 = random (rand & 0x7F,
  rand % 360), below −5 = global register −v − 6; register pans are scaled ×360/127. **4 LFO** (0x4464: sets up one
  of the sound's four LFOs from a 16-byte record; the modulation is not traced). **5 child sound** (0x5300): record
  +0 volume, +4 pan (same encoding; the volume is |v| clamped to 127), +0x0C sound index in the same bank (every
  shipped one; a negative index names the sound at +0x10). The child starts through 0x3600 with flags 0x7C: its
  play volume is the grain's (+0x0C) and its volume base +0x32 = the parent's +0x32 · +0x0C / 127, so the handler
  volume is grain volume × the parent's / 127 and the child's own record volume is not used; its pan base is the
  parent's (the grain's pan goes to +0x0E, which only replaces a −1 / −2 base, 0x3730); it inherits the parent's
  bend (+0x3A), pitch base (+0x3E) and registers (flag 0x40). 6-8 are used by no shipped bank, and 10-19 are errors
  (0x5754, −1).
- Play (SNDSCRM command 0x4002 → 0x4E8C → SCREAM export 80 → 0x3600): play volume −1 (the sound record's volume
  byte), volume base +0x32 = the EE volume as 0-1024 ((x + 5000)·1024 / 5000), pan base the EE pan; the handler
  volume +0x10 = record volume × base / 1024 (+ a volume LFO). The voice volume (0xE4A8) multiplies 127, the
  handler volume and the tone volume. Commands 0x4003 (export 25: a pass over the bank's sounds, 0xB1B0), 0x4004
  (export 23: continue a paused sound) and 0x4005 (export 24: stop, not immediate) take a SNDSCRM sound slot.
- Control (b0..b2 = data bytes): **0x14** null; **0x15** loop start; **0x16** loop end (back to the nearest loop start
  before it); **0x17** loop continue (on past the next loop end); **0x18** stop (−1); **0x19** random play (n = b0
  options of m = b1 grains; r = rand % n, bumped by one, wrapping, if it equals the last pick b2, which is stored back
  in the grain; play option r's grains, then skip the rest. A random play inside such a block is an error, −1);
  **0x1A** random delay (returns rand % (data + 1)); **0x1B** random pitch: bend = ((rand % 32767)·65535 / 32767 −
  32768)·b0 / 100; **0x1C** pitch bend b0 (b0·256 below 0, b0·32767/127 above); **0x1D** bend by b0·32767/127,
  clamped; **0x1E** reg[b0] = b1; **0x1F** reg[b0] = rand % (b2 − b1 + 1) + b1; **0x20 / 0x21** reg[b0] ± 1, clamped
  to −128..127; **0x22** test: the next grain runs only if reg[b0] < / = / > b2 for b1 = 0 / 1 / 2 (otherwise it is
  skipped); **0x23** marker b0; **0x24** go to marker b0; **0x25** go to a random marker in b0..b1; **0x26** wait
  while any voice plays (one tick at a time); **0x27** play cycle (as random play, options in turn, the counter in
  b2); **0x28** reg[b1] += b0, clamped; **0x29** key off the sound's voices; **0x2A** kill them; **0x2B** on-stop
  marker (normal play ends here; a stop (0x3E00) keys the voices off and runs the grains after it); **0x2C**
  reg[b1] = reg[b0]. A register b ≥ 0 is the sound's (+0x44 + b, set from the play call or 0); b < 0 is global
  register ~b (32 bytes at 0x10E68).
- rand (0x8FBC): an R250 generator over 250 u16 words at 0x10FE0, x[i] ^= x[(i + 103) mod 250], returning the new
  x[i]. Its seeding routine (0x8EA8, an LCG ×0x015A4E35 + 1) is never called, so the sequence starts from the
  IRX's static table (`mc3de audio` exports it as `scream_rand.bin`).
- Pitch (0x5E1C → 0xE014): in 1/128 semitones, note 60·128 + fine + modulation + bend·range·128 / 32768 (bend < 0,
  range = tone +0x08) or / 32767 (range = tone +0x09), relative to the tone's centre note (0xDF74 → SdNote2Pitch).
- Shipped programs: 2,726 sounds in 283 banks; 791 are more than tones started together (random play 293, random
  pitch 281, LFO 276, child sounds 347 grains, loops 150, registers / tests / markers in impacts, surfaces and props).
- Envelopes: at key-on SCREAM writes tone +0x0A / +0x0C to the voice's ADSR1 / ADSR2 (libsd SetParam 0x300 /
  0x400 at 0xCF80). The envelope itself is the sound chip's (the PS1 SPU's, kept by the SPU2; psx-spx "SPU ADSR"):
  one step per 48 kHz sample; attack rate ADSR1 bits 14-8 (+ bit 15 exponential), decay rate bits 7-4 ×4
  (exponential), sustain level (bits 3-0 + 1)·0x800, sustain rate ADSR2 bits 12-6 (bit 15 exponential, bit 14
  falling), release rate bits 4-0 ×4 (bit 5 exponential); a rate r waits 1 << max(0, r/4 − 11) samples (×4 for an
  exponential rise above 0x6000) and adds (7 − r%4 rising, −8 + r%4 falling) << max(0, 11 − r/4) (× level / 0x8000
  falling exponentially). Common shipped pairs: 0xA8FF / 0x9FC8 (2,333 tones: 85 ms exponential attack, held
  sustain, 10.7 ms linear release), 0x80FF / 0x9FCE.
- Stop (0xB068): a stop that is not immediate runs 0x3E00: with an on-stop marker the voices key off and every grain
  after it runs at once (waits ignored), the sound living on while voices play; otherwise the voices key off
  (0xD744) into their release. An immediate stop kills them (0xD8A4). Ported (`Sequencer::stop`, `Audio::key_off`).
- LFOs (traced and ported, `Sequencer::modulation`): a sound has four (handler +0x54 + 0x30·k); SCREAM runs at most
  10 at once (0x1C0C). Record (16 bytes, grain type 4): +0 LFO index, +1 target, +2 setting (the LFO a target 5 / 6
  acts on), +3 shape, +4 u16 square duty, +6 u16 depth (1024 = full), +8 flags (bit 0 invert, bit 1 random start
  phase), +0x0A u16 start phase, +0x0C u32 step; target 0 stops the LFO. Each tick (0x2108, in the timer routine
  0xBEE0 right after the grains) and once at setup: x = phase >> 16 (0..2047), phase += 2·step (27-bit wrap), wave
  by shape (table 0x10E50): 1 = trunc(32767·cos(2πx/2048)) (the table at 0xFE48 is exactly this), 2 = ±32767 by
  duty, 3 = triangle from 0 (peak at 512, trough at 1536), 4 = saw (x·32767/1023, then −32767 + (x − 1024)·32767/1024),
  5 = sample-and-hold (a new value each half). Targets (scale from 0x21A4): 1 volume: play volume +=
  ((w − 32767)·(sound volume·depth >> 10)) >> 16 (only lowers it); 2 pan += w·(depth·45 >> 8) >> 15 degrees;
  3 pitch += w·(depth·381 >> 6) >> 15 (1/128 semitones); 4 bend += w·(depth·32767 >> 10) >> 15; 5 the other LFO's
  step = base + ((((base >> 8)·depth >> 10)·w >> 15) << 8); 6 the other's depth = base + ((base·depth >> 10)·w >> 15).
  Shipped: 276 LFO grains, e.g. the bike engines (Cycle_*: LFO 0 a 10 Hz triangle on LFO 1's rate, LFO 1 an 18 Hz
  triangle on volume).


## Tyre sounds (audWheel, traced from SLES_537.17)

Data is embedded in the car pack: three audWheel objects (tag 0x7B0940; same fields as
`tune/vehicle/wheel.audwheel`, registration FUN_00570D70), picked by tyre upgrade from vehAudio +0x30
(`min(cfg+0x5E, 2)`). Runtime vtable 0x635110. The per-frame update is FUN_00570A88, fed by vehAudio
FUN_002D10F0:
- Per wheel (FUN_00570B88): slip = wheel +0x168, suspension = wheel +0x158 / (SuspensionExtent + SuspensionLimit),
  contact = wheel +0x171, surface id = surface +0x32. Speed = |velocity| (FUN_00570BE8).
- Other inputs: burnout amount (sim +0x150) and the engine sound's smoothed normalised RPM (vehAudio +0x18).
- Burnout release chirp (FUN_002D10F0 0x2D1208..0x2D12E0, before the update): a burnout of at least 1.0 latches
  vehAudio +0x17 when the record's +0x10 (vehicle class) is 2 or FUN_002D22F8 (the engine level: 0 for a
  single-level record, else min(4, carcfg +0x56 + +0x52)) is non-zero. While latched: with the transmission's
  shift request (sim → +0x14 trans → +0x18) at 1 (an upshift) and the burnout above 0.005, FUN_00570BE0(audWheel,
  1) sets audWheel +0x46 and +0x17 is cleared; any other non-zero request (a downshift) clears +0x17. At the start
  of the skid update (0x570110) a set +0x46 plays the chirp voice +0x7C (at the car, volume 1, vt+0x10) unless
  FUN_005700B8 finds all four wheel records with a surface sound id (none −1), then +0x46 is cleared. Ported
  (`WheelSound::release_chirp`, `CarAudio::frame_step`).
- Skid (FUN_005700F0):
  - s = Σ max(0, slip − 0.5) · 1.33 / wheels. With no wheel on the ground, both skid voices stop.
  - Two-wheel timer: with exactly 2 of 4 wheels in contact it rises at 4/s up to 2; reaching 2 arms a chirp.
    Otherwise it falls at 4/s and plays the armed chirp.
  - Gate: silent when RPM x < ThresholdRPM and speed·2.237 (mph) < ThresholdSpeed.
  - Burnout: s = max(s, b > 0.5 ? b − 0.375 : b·0.25).
  - vol = SquealEnvelope[i] + (Env[i+1] − Env[i])·(s·6 − i) with i = ⌊3s⌋ (Env[3] for i ≥ 3).
  - pitch = SkidStartPitch + (End − Start)·clamp01(s·SquealFrequencyMultiplier).
  - While the two-wheel timer runs, both blend toward SkidTwoWheelPitch/Volume by k = t (or 2 − t).
  - Voice volume = √(vol·MasterVolume). The sample is BurnoutPreSample during a burnout, otherwise SkidSample.
    The second voice (BurnoutPostSample) starts only while the burnout amount is falling.
- Suspension (FUN_00570960): the sum of contacted wheels' values above SoftThresholdVelocity plays the soft sound;
  above HardThresholdVelocity it plays the hard one (each only while its voice is idle).
- Surface (FUN_00570638, vtable +0x3C, after the skid and suspension): ids 0-12 map to the
  `.sndsurfacesoundlistentry` files in the order dirt, dust, grass, leaf, smoke, snow, splash, rock, grate, wood,
  railroad, cobble, stairs (table 0x6663F8; entry DriveSample +0x0C, SkidSample +0x2C, PreBurnoutName +0x4C,
  PostBurnoutName +0x6C, SkidVolume +0x8C). Other ids (roads) have no entry, so the default samples are used and
  there is no drive-surface loop.
  - Per wheel (FUN_00570B88 record of 12 bytes at +0x0C): slip, suspension, sound id (surface +0x32 byte, −1 with
    no surface), contact, and the SndFx byte (surface +0x50). (EE three-operand `mult` computes each record.)
  - id = the largest sound id among contacted wheels; 6 (splash) while the car is in fluid (+0x40, from
    FUN_00263588 on car +0xC). fx = the largest SndFx (0 when < 1 or id = 2 grass), kept at +0x68.
  - Drive volume +0x74 = 0 for id < 0, else speed·SurfVolMultiplier·SurfEndVol, capped at SurfEndVol.
  - On a change of id or fx state: the drive voice (+0x84) takes DriveSample; the skid voice (+0x80) takes the
    entry's PreBurnoutName during a burnout (+0x44), otherwise SkidSample, and keeps it (flag +0x43) instead of the
    default; the post-burnout voice (+0x90) takes PostBurnoutName when not burning out.
  - The drive voice plays at volume +0x74 and pitch +0x78 (1.0) with the car's position; it stops at volume 0.
    SkidVolume is copied to +0x5C, but the skid update overwrites +0x5C with MasterVolume each frame.
- Surface bank: the sample names use the bank "Surfaces_MC3"; the game loads it as "Surfaces_MC3_<city>"
  (FUN_00207E54, sprintf "%s_%s" with the city table's name: a, d, s, t), or "%s_LM" when FUN_00207C30 is true:
  more than one local player (session DAT_00619B10 +0x50 ≥ 2) or the network-game flag +0x108 (set only from a
  network session packet, FUN_001B4890 via the pending session 0x619B14). Single-player free roam uses the city
  bank, as the engine does.
- Tyre voices use the default distances (10 m / 100 m, DAT_00619340 / DAT_0061933C) and Doppler without
  the doubling flag.

## Collision sounds (audImpact, traced from SLES_537.17)

The car pack holds an audImpact object (tag 0x7ADED0, vehAudio +0x18; registration FUN_0044EC80; same fields as
`tune/vehicle/impact.audimpact`): ExplodeSound +0x04, ScrapeSound +0x24, and three 0x34-byte tiers via +0x44
(MinVolume, MaxVolume, MaxForce, Near/FarDistance, SoundName). Tier names without a bank use `Impacts_1`.
The player's voices use the "Player Car Impact" group (0.84). Runtime vtable 0x632A80:
- Hit (FUN_0044E628): stores the force and the scraping flag, and arms an impact.
- Play (FUN_0044E908): uses the first tier with force < MaxForce, else the last at MaxForce − 1.
  volume = Min + (Max − Min)·(MaxForce − force)/MaxForce, so harder hits within a tier are quieter. The tier
  voice restarts.
- Update (FUN_0044E660), with the car's speed:
  - An armed impact plays unless scraping. Scraping only continues while speed > 5 m/s.
  - While scraping, the first frame also plays an impact. Volume = 0.3 + 0.4·clamp((v−5)/45) and pitch =
    0.6 + 0.4·(v−5)/95 (DAT_00619350..68).
  - After scraping stops, the loop fades by 0.1 per frame (volume = fade × the +0x34 scale) and stops at ≤ 0.3.
    +0x34 is only written by the constructor (0 at 0x44E108; no vtable setter), so the fade is silent.
- Explosion voice: 15 m / 50 m. Scrape voice: default distances. No Doppler on collision voices.
- When it runs: inside the world step's collision phase, after the pair's resolution and before integration
  (port-checklist GU-04: FUN_004F2630 → FUN_004E9B50 → FUN_004EACC0 → FUN_004F2440 → vt+0x4C → FUN_005BDCB8 →
  listener +0x14).
- Who calls Hit: the vehicle's contact callback FUN_002D2CC8 (vtable slot 0x6277DC; it returns at once when the
  damage +0x24 has reached its maximum) sums the contact vectors of the collision record (FUN_004A3B30 →
  FUN_004A2D60: each contact's stored impulse +0x54, or its value × dt when the contact's +0x50 flag is set, signed
  for the car's side). With force F = |sum| > 30 and relative speed s = |v_car − v_other| (own velocity when the
  other side has no body) > 5 m/s, n = the averaged contact normal: |cos(v_rel, n)| ≥ 0.6 (0.7 when n.y > 0.5) is
  an impact, Hit(F, scraping = 0), otherwise a scrape, Hit(F, 1), both through FUN_002D1860, which also raises
  crew-speech events above 5000 / 20000. FUN_002C4BE8 (the ability strike push) calls it too, with the push
  impulse. The tier MaxForce values (8000 / 18000 / 30000) are in the same N·s scale: a 60 km/h wall hit is about
  25000.
## Load-screen clips (`audio/loadscreen/<n>.raw`, 18 files)

Headerless 16-bit signed little-endian mono PCM. The loader at 0x1AC3D0 picks `audio/Loadscreen/%d` with
n = rand() % 18 + 1 (the game's rand: seed 0x6D5558, seed·0x343FD + 0x269EC3, (seed >> 16) & 0x7FFF), reads the
`.raw` file and plays it once through FUN_003A15C0 at 24000 Hz, volume from a sound-manager call (vt+0x28, not
traced). `mc3de audio` copies them to `loadscreen/`; the engine plays one while the city loads.

## Vehicle audio tunes (F-104)

- `tune/vehicle/backfire*.audbackfire` (`audBackfire`, FUN_00308E00): `UpshiftSoundName` +0x24,
  `UpshiftVolumeBase` +0x44, `UpshiftVolumeRatio` +0x48, `DownshiftSoundName` +0x4C, `BackfireSoundName` +0x6C,
  `BackfireThrottle` +0x8C, `BackfireTriggerRPM` +0x90, `BackfireCutoffRPM` +0x94 (strings 32 bytes, others f32).
  The files spell the trigger key `BackfiretriggerRPM`; the lookup is case-sensitive (tune.md), so that value is
  never read and the constructor's default stays. `BankName` comes from the shared base registration below.
- **Backfire** (ported, `engine_sound::Backfire`): each car pack's vehAudio +0x54[3] holds audBackfire objects (tag
  0x7A2498); FUN_002D2448 picks [min(carcfg +0x53, 2)] ([0] for single-level records) and the setup (0x2CFD20,
  FUN_00308988 / FUN_00308A68) gives the runtime object two voices, +0x0C (pop) and +0x10 (drone). Every pack holds
  `Backfires:BACKFIRE` at 0.8 × 1.0 with an empty `BackfireSoundName`, BackfireThrottle 0.1, trigger 1500 and cutoff
  1000 RPM (the packs carry 1500 although the tune files misspell the key). The pop is not tied to gear changes: it is
  fired by the exhaust-flame effect.
  - Exhaust effect FUN_002ED808 (per frame from FUN_002ED6C8, which skips it for the viewed car while its body is
    hidden, car model +0x13C = 0 in the POV view): with r = engine +0x10 / +0x14 (torque / torque at OptRPM,
    signed) the meter +0x7C rises by r·dt·(+0x84) when r > 0 and falls by (+0x80)·dt otherwise, clamped to [0, 1]
    (+0x80 = +0x84 = 1.0, constructor 0x2ECF80). When meter ≥ 0.9, r < −0.5 and rand()/32768 < car-sim tune +0xC0
    (`WC0`: 0, 0.05, 0.1 or 0.15 per pack; constructor default 1.0) — or the effect's +0x90 byte is set — and the
    flame timer +0x78 is ≤ 0: meter = 0, timer = 1 and vehAudio +0x16 = 1. While the timer is non-zero each exhaust
    outlet draws a flame and takes 9·dt off it. One rand() for the smoke puff precedes the draw every frame.
  - FUN_002D0FE0 (gated by DAT_0061623D = 1) passes FUN_00308B28 the throttle (sim +0x70), vehAudio +0x20 (engine
    RPM, FUN_002628F8; 1.0 only when +0x10 and DAT_0061624C, the pre-race hold flag), the +0x16 flag (then cleared) and
    FUN_002D1830 (+0x13 set and the smoothed throttle +0x3C > DAT_00616240 = 1.0: never). With the flag it sets the
    pop voice to `UpshiftSoundName` at `UpshiftVolumeRatio` · `UpshiftVolumeBase` and plays it. Below
    `BackfireThrottle` and above `BackfireTriggerRPM` it starts `BackfireSoundName` on +0x10 when that voice is
    stopped and the name is non-empty; a playing drone stops unless the throttle is below `BackfireThrottle` and the
    RPM above `BackfireCutoffRPM`. FUN_00308D28 records gear changes (+0x14 = 1 up / 2 down, +0x18 gear) and forwards
    the gear to a sound-manager call; neither feeds the backfire.
- **Horn** (ported): pack vehAudio +0x1C is an audHorn object (tag 0x7B08B8: `BankName` +0x04, `Sample` +0x24,
  `Volume` +0x44). The setup builds runtime +0x64 (FUN_0056F7E8, vtable 0x635090) from it; FUN_0056F8A8 creates its
  voice for `Sample` at `Volume`. The HORN action (controls.md §3, bit 0x40) calls FUN_002D1A78(vehAudio, held),
  which writes the held flag to horn +0x0C; when the car also has a siren (+0x78) and the horn is pressed while not
  already held, it first toggles the siren's +0x0C byte. Per frame (FUN_002D16B8 → FUN_0056F938) a held horn starts
  its voice when stopped (following the car) and a released one stops it. 90 of the 94 packs leave `Sample` empty
  (volume 1.0), so their horn is silent; the four cop packs (`vp_impalass_cop_a/d/s_96`, `vp_kwz_cop_98`) use
  `Sirens_Helicopt:SIREN`.
- **Siren** (ported without reverb): pack vehAudio +0x24 (tag 0x79ED70, five cop packs incl. `vp_d_tokyo_cop_01`)
  holds Volume +0x04, ReverbClosest +0x10, ReverbFurthest +0x14, NearDist +0x18, FarDist +0x1C (cop values 1.0, 0.2,
  0.8, 30, 125); +0x08 / +0x0C are not read. The setup (0x2CFDC0) builds runtime +0x78 with FUN_00209A80(city index
  *DAT_00619B10): the sample comes from the table at 0x615740 (5-word entries: bank, count, name, …), whose four
  city entries all name `Sirens_Helicopt:SIREN` with count 1. FUN_0044F0F0 creates the voice (flags 0x108, volume
  +0x04, distances +0x18 / +0x1C) and the on-flag +0x0C starts at 0. FUN_002D1A78 toggles it on a horn press (held
  now, horn +0x0C clear) when the car has a horn object (`vp_d_tokyo_cop_01` has none, so its siren never starts).
  Per frame (FUN_002D16B8: FUN_0044F090 moves it, then vt+0x10 = FUN_00209C20) a switched-off siren stops; a
  switched-on one that is playing sends min(1, ReverbFurthest + (ReverbClosest − ReverbFurthest) · voice +0x60) to
  the sound manager (FUN_00207FF0 on DAT_00619318, channel 4, kept when not below the stored +0x98 level) and the
  base update (FUN_0044F2D8) starts it when stopped. AI cars never touch the horn (FUN_002D1A78's only callers are
  the player and network control paths 0x50E22C / 0x50F224 / 0x50F664); an AI cop sets its siren directly with
  FUN_002D1AC8(vehAudio, on) (+0x78 → +0x0C) from its path update FUN_00412310: on, with the cop lights
  (FUN_002F75C0), while the cop path's state +0x1C0 is 6 or 7 (the pursuit), off otherwise. The port plays the loop with distance attenuation, for the player and (2026-12-06) for each
  AI cop in the Opponent Car group (the setup FUN_002CFB40 gives every non-player car that group), on while its
  path is in state 6 or 7; the reverb send is not modelled: the sound manager's update (0x206EDC) applies the
  request as the global reverb, flag 1 → FUN_0044AF60(+0x8C depth), flag 2 → FUN_003C8510(1, +0x90 type, 0, 0),
  which belongs to the mixer (A-08).
- **Cheat-only bike loop** (vehAudio +0x28; silent in the game, so not ported): the pack object (tag 0x7B0868, base
  fields plus `SoundName` +0x24 and StartVolume / EndVolume / StartPitch / EndPitch at +0x44..+0x50: the `audFire`
  layout, 0.1 → 0.95, 0.08 → 1.1). Its `BankName` +4 and `SoundName` are empty in all 94 car packs and in
  `tune/vehicle/fire.audfire` (checked 2026-12-22; the `Wind:WINDNOISE` noted here before is the wind object's). An
  empty bank is not loaded (FUN_0056FB28) and a voice without a sample returns before it starts (FUN_0044A1E8). It becomes runtime +0x7C (FUN_0056F418, vtable 0x635048) when not
  networked (FUN_004B7218() = 0). Its update FUN_0056F578 (from FUN_002D16B8) ramps +0x10 by DAT_00618E24 (1/60) ·
  0.25 per frame up to 1 while the on-flag +0x0C is set, playing the sample at volume and pitch lerped from Start to
  End; when off it resets the ramp and stops. The only writer of the flag is FUN_002D1C28, called by the car
  damage-effects update FUN_002EFD98 with on = (cheat flag DAT_00619D64, or for network players their +0x24 byte)
  and car-sim +0x18 (wheel count) = 2; DAT_00619D64 starts at 0 and only the cheat handler FUN_0034A4B0 toggles it
  (G-12). The same condition forces that update's smoke/fire effect. Neither the vehAudio setup (FUN_002CFB40) nor its update builds or drives an `audBigAir`
  object; no other runtime user of the big-air tune class was found.
- **Reset** (vt+0x0C FUN_002D0508, run by the owner reset FUN_0059AE78, e.g. for a lost hookman, GU-106): the siren
  +0x78 vt+0x14 → FUN_0044F1C8 (on-flag +0x0C and +0x40 = 0, +0x10 = 1, +0x3C = 0, +0x44 = 0.9 + 0.2 · rand() from
  the shared DAT_006D5558, the voice stopped unless finished; none of +0x10 / +0x3C..+0x44 is read by the siren
  update), the bike loop +0x7C vt+0x20 FUN_0056F540 (+0x10 = 0, off, stopped), the wind +0x74 vt+0x24 FUN_00571258
  (stopped, +0x0C = 0), the gear shift +0x68 FUN_002EC800 (+0x10 = −1, +0x14 = 2, +0x0C = 0, +0x18 = 0, voice
  stopped), the backfire +0x6C FUN_00308CD0 (+0x18 = 2, +0x14 = 0, both voices stopped), the suspension +0x70
  FUN_00307D00 (its four voices stopped), the turbo +0x58 (when built), exhaust +0x54 and engine +0x50 sets vt+0x24
  FUN_002EB748 (+0x50 shift mode, +0x58 warble phase, +0x5C last throttle, +0x60 boost mix, +0x64 shift time = 0,
  then FUN_0056EC00: +0x10 = 0 and each sample voice stopped), the tyres +0x5C vt+0x24 FUN_0056FFB8 (+0x50 / +0x54 /
  +0x58 / +0x60 / +0x68 = 0, the bytes +0x40..+0x48 = 0, the voices +0x7C..+0x90 stopped), the impacts +0x60 vt+0x14
  FUN_0044E618 (+0x28..+0x2A = 0; their voices play on), the horn +0x64 vt+0x24 FUN_0056F910 (stopped); then +0x44 =
  −1, +0x18 / +0x1C = 0, the powerup voices +0x48 / +0x4C stopped (vt+0x20), +0x28 = 0, +0x30 = 2, +0x15 / +0x17 =
  0, +0x2C = 0. Ported (`CarAudio::reset`, `GameAudio::reset_racer`) apart from the silent bike loop.
- **Unused vehAudio parts**: no code reads engine-audio `EngineRevSound` (+0x68) or the params' `RevTimeMin` /
  `RevTimeMax` (+0x20 / +0x24): the only params readers are FUN_002D06A0, 2D0838, 2D0B20, 2D0C30, 2D0C98, 2D0CF8 and
  2D14B8. Runtime +0x48 / +0x4C are two plain voices (distances 5 / 40 m, setup end of FUN_002CFB40) that the
  special-ability code plays by name: FUN_002D1AE0 (+0x48, from FUN_002DB190 with the ability's `PlayerFiring`
  string +0x3D) and FUN_002D1B50 (+0x4C, stopping +0x48 first); FUN_002D13B8 only moves them with the car. The
  +0x40 object (FUN_0044FE78, a sequential list: setup 0x2D0034 with DAT_006B50C0 +0x18 `kAudSfx_CarNitro`
  HUD_NITRO and +0xE0 `kAudSfx_SSTEngaged` HUD_SST_ENGAGE, volume 1 (FUN_0044FD88), distances DAT_00616244 / 48 = 5 /
  50 m) is started by FUN_002D16B8 when +0x44 ≥ 0: index +0x14 = +0x44 − 1 and mode 1, so FUN_0044F9C0 advances it
  to entry +0x44, played through vt+0x20 (stop, then FUN_0044FFB0: group manager +0x18 = 2, the distances, play);
  +0x15 = 0 and +0x44 = −1 again. It stops once the car has passed and then dropped below 1.34112 m/s (+0xB0).
  +0x44 is written by the nitro fire FUN_002DA940 (0 → HUD_NITRO) and the slipstream turbo fire FUN_002E12F0
  (1 → HUD_SST_ENGAGE) (corrected 2026-12-06); the constructor, the reset FUN_002D0508 and FUN_002D16B8 write −1.
  Ported (`GameAudio`, `CarSoundState::boost_fired`).
- **Turbo** (ported, `VehicleEngineSound::turbo`): vehAudio +0x60[3] are engine-audio objects (FUN_002D23E8 picks
  [min(carcfg +0x55, 2)]); the setup (0x2CFED8) builds runtime +0x58 (FUN_002EB580, the engine-audio set class) only
  when the chosen object has samples (+0x34 ≠ 0). Per frame FUN_002D14B8 (DAT_0061623B = 1): the set's input +0x1C
  approaches the normalised RPM (+0x18) at `TurboApproachRate`/s and is capped at 1; its master volume is 0 in shift
  states 1 / 2, else (`TurboVolDefault` + (`TurboMaxGain` − `TurboVolDefault`) · smoothed throttle +0x3C) · exhaust
  gain +0x38; pitch scale 1, shift state and phase as for the engine (FUN_002EC108); then the usual set update. When
  vehAudio +0x13 is set — record +0x10 = 5 (the vehicle-class int: 0..10 across the packs, 5 on the eight chopper
  packs) and +0x11 = 0 (FUN_002CF530: 0 unless networked or two local players) — FUN_002D0C98 ducks the engine and
  exhaust by 1 − level · smoothed throttle · `TurboAttenuationPct`, the level (FUN_0056EE88, set +0x10) being the
  summed volume of the set's playing samples (FUN_0056ED58: those above 0.005). 72 packs carry a turbo in some tier,
  13 at tier 0 (placeholder `TURBO_BLANK` / `NO_SFX` samples).
- **Gear shifts** (ported, `engine_sound::Gearshift`): vehAudio +0x48[3] holds audGearshift objects (tag 0x7A1E98;
  FUN_002D2478 picks [min(carcfg +0x5A, 2)], [0] for single-level records): `BankName` +0x04, then ten 0x28-byte
  entries from +0x24 (sample name 32 bytes, volume +0x20, delay +0x24 in seconds). The setup (0x2CFCD4, only when
  DAT_00619B10[0x14] = 1, as for the backfire) builds runtime vehAudio +0x68 (FUN_002EC740: +0x10 entry = −1, +0x14
  last gear = 1, one voice +0x1C; FUN_002EC840 sets its group and voice flag 8). Per frame FUN_002D1070 (gated by
  DAT_00616234 = 1) passes the gear (sim +0x04 → +0x14 trans → +0x14) to FUN_002ECA08: on a change into gear g ≥ 2,
  an upshift into g = 3..7 picks entry g − 3 and a downshift into g = 6..2 picks entry 11 − g (anything else −1);
  the timer +0x0C takes that entry's delay. FUN_002EC890 then takes dt off the timer (from the change frame on);
  when it drops below 0 and the name is non-empty it stops the voice if playing, sets the sample, pitch 1.0 and the
  entry's volume and plays it, then clears the entry. Its stop request (vehAudio +0x13 and throttle > 1.0) never
  holds. Example (vp_350z_04, tier 0): upshifts `GearShift_Z3:GEAR_1..5` at 0.25 after 0.175–0.225 s,
  downshifts `GEAR_4..1`, `GEAR_2` at 0.2 after 0.125 s.
- `tune/vehicle/fire.audfire` (`audFire`, FUN_0056F6F0): `SoundName` +0x24, `StartVolume` +0x44, `EndVolume`
  +0x48, `StartPitch` +0x4C, `EndPitch` +0x50.
- Shared base of the vehicle audio tunes (FUN_0056FBD8, called first by each class's registration): `BankName`
  string +0x04.
- `tune/vehicle/horn*.audhorn` (`audHorn`, FUN_0056FA00): base, `Sample` +0x24, `Volume` +0x44.
- **Wind** (ported, `engine_sound::WindAudio`): each car pack's vehAudio +0x20 is an audWind object (tag 0x7A2440,
  runtime vtable 0x635170). Per frame FUN_002D1450 sets its speed to |body velocity| (m/s; car → +0x68 collider →
  +0x0C body, +0x40) and calls the update FUN_00571298: above `MinSpeed` the loop plays at
  min((s − MinSpeed) / (MaxSpeed − MinSpeed), 1) · `MaxSpeedVolume` (FUN_0044A638, started when stopped); at or
  below it the loop stops. The `VolumeCurve` is evaluated (FUN_0044BD40) but the result is not used. Vehicle
  audio record layout (vp pack, tag 0x7A1A28): +0x18 audImpact, +0x1C audHorn, +0x3C..+0x44 the suspension sounds
  (below), +0x20
  audWind, +0x28 the `audFire` object of tag 0x7B0868 ("Cheat-only bike loop"), +0x30 audWheel ×3,
  +0x48 gearshift ×3, +0x54 backfire ×3.
- Each car's vehAudio is built with the car (FUN_002CFB40), so every race load has fresh ones: `GameAudio::cars_loaded`
  (2026-12-22; the player's sounds were built only at the start and at the front end, so a car or city chosen in a menu
  kept the old engine sound and city lists, and a replay began with the last race's voices, 28 and 20 seed draws in its
  first frames against 32).
- The vehicle-audio update FUN_002D0CF8 (per frame, on the world step DAT_00618E20 read at 0x2D0D94, so the port
  feeds the car sounds the game step, the recorded one in a replay) drives its run-time objects: engine / exhaust (+0x50 / +0x54,
  FUN_002EC108), tyres FUN_002D10F0 (+0x5C audWheel), FUN_002D13B8 (+0x48), wind FUN_002D1450 (+0x74), hydraulics
  FUN_002D1698 → FUN_00307928 (+0x70; car +0x188 / +0x18C), impacts FUN_002D1640 (+0x60), backfire FUN_002D0FE0
  (+0x6C, FUN_00308B28), and FUN_002D16B8 (+0x40 / +0x64 / +0x78 / +0x7C: +0x78 only follows the position,
  FUN_0044F090). No per-frame big-air update is among them.
- **Suspension** (ported for the hydraulics, `GameAudio::hydraulic_voices`): vehAudio record +0x3C / +0x40 / +0x44
  are three suspension-sound records (tag 0x7A2408; fields FUN_00307D98 after the base FUN_0056FBD8: BankName
  +0x04, AirRiseSound +0x24, AirDropSound +0x44, HydraulicRiseSound +0x64, HydraulicDropSound +0x84, 32-byte
  strings; every pack: `SuspensionHydra` with `AIRBAG_UP` / `AIRBAG_DN` / `RISE` / `DROP`). The player's setup
  (0x2CFD6C, FUN_002D24A8) picks [0] for single-level records, else [2] with carcfg `HydraulicsState1`, [1] with
  `HydraulicsState0`, else [0], and builds vehAudio +0x70 (FUN_00307890: +0x0C the owner, four voices +0x10..+0x1C,
  volume 1 from the voice constructor FUN_0044B0C8 +0x68). Per frame FUN_002D1698 → FUN_00307928: the air
  suspension (car +0x188) through FUN_00307A20 when on (+0x0D) or a wheel moves (+0x30..), the hydraulics (car
  +0x18C) through FUN_00307B90 when on, in a demo mode or a wheel moves (+0x58..). Per wheel k: the voice follows the
  car (FUN_0044BD40 with the owner +0x18 → +0x34); a settled wheel's playing voice stops (vt+0x20, under
  DAT_00616358); a moving wheel takes HydraulicDropSound when its direction is −1 or HydraulicRiseSound when 1
  (non-empty; vt+0x28) and starts when stopped (vt+0x10). The air suspension's FUN_00307A20 reads its per-wheel +0x10.. instead:
  1 → AirDropSound (+0x44), −1 → AirRiseSound (+0x24); ported (`GameAudio::air_voices`). The port stops a voice before switching it to the other sample.
- `tune/vehicle/wind.audwind` (`audWind`, FUN_005713D0): base, `Sample` +0x24, `MinSpeed` +0x44, `MaxSpeed` +0x48,
  `MaxSpeedVolume` +0x4C. Its `VolumeCurve { MinX MaxX MinY MaxY Series0 {…} … }` block and `audBigAir`'s
  `Series0..7` are curve objects. Curve (FUN_00205040): `MinX` +0x04, `MinY` +0x08, `MaxX` +0x0C, `MaxY` +0x10 (f32), then
  `Series0`..`Series7` (nested, 0x24 bytes each from the pointer at +0x18): `X0` +0x00, `Y0` +0x04, `X1` +0x08,
  `Y1` +0x0C, `X2` +0x10, `Y2` +0x14 (three points per segment).
- FUN_0056F1A0 (base, `MinRPMRec` +0x24, `MaxRPMRec` +0x28, `NearDist` +0x2C, `FarDist` +0x30, then `Range%d`
  blocks with `Sample`, `MinRPM` +0x20, `MaxRPM` +0x24, `MidRPM` +0x28 at +0x38[...]) is an RPM-range sample class.
- Class names of the vehicle audio tunes (table at 0x648A80): `audEngine`, `audExhaust`, `audTurbo`, `audWheel`,
  `audBackfire`, `audGearshift`, `audSuspension`, `audImpact`, `audBigAir`, `audWind`, `audHorn`, `audFire`,
  `audSiren`. No field registration uses the siren's names (`ReverbClosest`, `ReverbFurthest`, `Volume`,
  `VolumeYelp1`, `VolumeYelp2`, `InRadius`, `OutRadius`, at 0x6662E0): a scan of every FUN_0055F7C0 call site
  (`scratch/regsites.py`) and of every address built in code (`scratch/addrrange.py`) finds no use of them, so
  `siren.audsiren`'s values are never read (the siren sound object near FUN_0044F0F0 uses the bank names
  `sirens:siren_long` / `_rapid` / `_hilow` and its own constants). `powerup.audpowerup`'s keys
  (`ShootingSoundName`, `ShootingFadeTime`, …) and the class name `audPowerup` do not occur in the executable at
  all: that file is not read either.

## Mix groups and event data (`tune/audio`)

- `volumegroup.mix` (class `mix`): one nested block per volume group (`Default`, `Music`, `Speech`, `PlayerCar`,
  …), each `Volume` f32 +0x10, `MuteOnPause` bool +0x20, `PauseOnSilence` bool +0x21 (FUN_004501F0).
  `volumegroup.xmix` (different volumes) is not read: no `xmix` string exists in the executable.
- `tune/audio/mix/<event>.audeventdata` (agro, explosion, frontend, garage, inthezone, postrace, prerace, roar,
  speech; FUN_0020A618): `NumGroups n`, then n × `GroupID id {` `VolumeCurveIn <name>`, `VolumeCurveOut <name>`,
  `PitchCurveIn <name>`, `PitchCurveOut <name>` `}`. Each name (32 bytes) is followed, when non-empty, by a curve
  block (curve object FUN_00204D28, 0x1C bytes, read through its own loader; layout as the curves above). Records
  are 0x94 bytes: id +0x00, the four names +0x04 / +0x24 / +0x44 / +0x64, the four curves +0x84..+0x90. These ramp
  the volume and pitch of each mix group in and out around an event.

### The pause (traced and ported 2026-12-20, GU-166)

- The pause manager DAT_00619958 (vtable 0x623808; requests queued by vt+0x0C FUN_001A5278, run by FUN_001A5340):
  request 1, in states 2 / 3 / 6, runs FUN_001A73D0: each local player's car audio vt+0x30(1), then the sound
  manager's vt+0x0C FUN_002074D0, and +9 = 1 (the game is paused). Request 2 (FUN_001A74C8) calls vt+0x10 (0x1A7548).
  The pause menu's opening FUN_0033BD30 (from FUN_00339228) also calls vt+0x0C; its close FUN_0033B2A8, shared by
  the pause menu and the career map, calls vt+0x10.
- FUN_002074D0: unless +0x74, FUN_00207548 → FUN_00447D68 → FUN_0044DF08(1); +0x75 = 1. FUN_00207510: unless +0x74,
  FUN_00207568 → FUN_0044DF08(0); +0x75 = 0. +0x74 follows the per-frame hold request +0x73 in the manager update
  FUN_00206DB8 (it pauses while +0x73 is set) and is clear in play.
- FUN_0044DF08(p) walks the groups (DAT_0070F198, linked through +0x28; built by FUN_0044DBD0: +0x20 `MuteOnPause`,
  +0x21 `PauseOnSilence`, +0x22 the voices' pause, +0x23 the pause) with FUN_0044DE70: on a change +0x23 = p, and for
  a `MuteOnPause` group its volume is recomputed (vt+0x28 FUN_00208678 → FUN_0044DD28: 0 while +0x23 and +0x20 are
  set, else +0x10) and +0x22 = p (1 instead when `PauseOnSilence` is set and the volume is below 0.005). The voices
  follow through FUN_0044ACA0 (flag 0x10: vt+0x18 pause while their group's +0x22, else vt+0x1C resume), and a new
  play FUN_0044A1E8 does nothing below 0.005. The shipped `volumegroup.mix` sets `MuteOnPause` on every group but
  `Pause` (10) and `PauseOnSilence` on none: while paused every voice holds silently, music, walla and speech
  included, and only group 10's sounds (the menus' and the career map's cursor sounds) play.
- Ported: `Audio::set_pause_mask` (held voices neither advance nor sound; a play in a held group starts nothing),
  `GameAudio::set_paused` from `volumegroup.mix`'s `MuteOnPause`, driven each frame by the pause menu (unless the
  race runs behind it), the career map and the paused Instant Replay. The movies' audio (the career map's archive plays
  clips while paused) is kept out of the pause, as in the game: the movie player decodes it into its own ring
  buffer (FUN_003A29C0 → FUN_003A15C0; vtable 0x62DE80) and sends it to the SPU2 through libsdr's sceSdRemote
  (FUN_00544A50, the `sceSdRemoteInit` RPC; called from 0x3A13F8, 0x3A1940 and 0x3A1C30), not through SCREAM's
  voices or the sound manager's groups.

### Mix events (traced 2026-12-02; ported as `mc3::audio_mix`, applied by `GameAudio`)

- **Groups** (sound manager FUN_00205EE0, objects FUN_002085F8 at +0x10 + 4·i): 0 `Music`, 1 `Speech`, 2 `Player Car`,
  3 `Opponent Car`, 4 `Car Impacts`, 5 `Impacts`, 6 `Hud And Checkpoints`, 7 `Ambient Effects`, 8 `Traffic`,
  9 `CityWalla`, 10 `Pause`, 11 `Player Car Impact`, 12 `Powerups`, 13 `Prop Whoosh Bys`. The `GroupID`s of the
  event files index this list.
- **Events** (FUN_00209D30, 0x10 bytes: +0 state, +4 the curve objects, +8 time, +0xC the data) at +0x48.. (nine;
  +0x48 `InTheZone`, +0x4C `Agro`, +0x50 `Roar`, …), state 2 (off) when built. Start FUN_0020A1F0: state 0, time 0
  (FUN_00206880 skips it in state 0 / 1); stop FUN_0020A200: state 1, time 0, the out curves' end flags cleared
  (FUN_002068D8 only in state 0). Update FUN_0020A0F8: time += dt; in state 1, state 2 once every group's volume-out
  and pitch-out curves are past their end (FUN_00204CF8; a missing curve counts as done).
- **Query** FUN_0020A268(event, group) for an event in state 0 / 1: the group's in (state 0) or out (state 1) curves
  at the event time, volume clamped to 0..1; reports a change when volume ≠ 1 or pitch ≠ 1. Per frame FUN_00206980
  updates all nine events, then per group multiplies the reported factors and applies them (FUN_002086E8 volume,
  FUN_00208720 pitch on the group object).
- **Curves** (FUN_00204D28; `Series0..7` until the first with a −1, FUN_00204F98): each series' three points fitted
  by FUN_00204E98 to y = a·x² + b·x + c, a = (x0(y1 − y2) + y0(x2 − x1) + x1·y2 − x2·y1) / ((x1 − x0)(x2 − x0)(x2 −
  x1)), b = (y2 − y0)/(x2 − x0) − a(x2 + x0), c = y0 − a·x0² − b·x0, ending at x2; evaluation (FUN_00204C60) takes the
  first piece ending at or after x and, past the last, clamps x to its end and flags the curve finished; no pieces →
  1.0.
- **One-player parts** (FUN_002CFB40, traced 2026-12-07): the turbo +0x58, gear shift +0x68, backfire +0x6C,
  suspension +0x70, wind +0x74 and the cheat bike loop +0x7C (also not networked) are built only when the session's
  local player count (DAT_00619B10 +0x50) is 1 — for the player and for every AI car alike; in split-screen no car has
  them. Always built: engine / exhaust +0x50 / +0x54, tyres +0x5C, impacts +0x60, horn +0x64 (record +0x1C), siren
  +0x78 (+0x24), +0x80 (+0x2C, FUN_00204930), the boost list +0x40 and the two ability voices +0x48 / +0x4C. Ported
  (`CarAudio::split_screen`, `EngineSound::drop_turbo`). Every AI car now has the player's vehAudio (`CarAudio` with
  group 3, 2026-12-07): with one local player its wind, gear shift, backfire, suspension and turbo too, a cop's siren
  set from its path, no horn (FUN_002D1A78's callers are the player and network control paths only).
- **Voice groups and distances**: every vehAudio voice is given the setup's group (wind vt+0x20, gear shift FUN_002EC840,
  backfire FUN_00308A68, horn, siren, suspension FUN_00307890: FUN_0044A868(voice, group)), so each plays at its car's
  group volume (Player Car 0.87 / Opponent Car 0.78, × the option); the wind, gear-shift, backfire, horn and suspension
  voices keep the voice defaults 10 / 100 m (no FUN_0044BC80 in their setups) and follow the car (FUN_0044BD40). The
  gear shift's voice also has Doppler (flag 8, FUN_002EC840, without the doubling; ported). Until 2026-12-07 the port played the
  player's wind / gear shift / backfire / horn / siren / suspension without the group volume.
- **AI cars' vehAudio** (traced 2026-12-07): the AI setup (0x416940) calls FUN_002CF530(obj, 1, 1, 0), so +0x10 and
  +0x11 are set (a player's: +0x10 only for a network game's remote player; +0x11 with it or with several local players,
  four in a network game, 0x50C744..0x50C7A0). +0x10 makes FUN_002D0CF8 write the RPM +0x20 = 1.0 while DAT_0061624C
  (the pre-race hold) is set, FUN_002D06A0 skip the two-wheeler pitch boost, FUN_002D0B20 (exhaust gain +0x38) return
  1.0, and FUN_002D0838 (engine gain +0x34) return 1.0 after the throttle smoothing (no gear-shift states); +0x11 keeps
  the setup from setting the turbo duck +0x13 (0x2CFF38). Ported (`VehicleEngineSound::ai` / `hold` / `no_duck`).
- **Which group a sound plays in:** the setup passes the group object: the vehicle audio setup FUN_002CFB40 gets
  manager +0x18 (2 `Player Car`) for every player's car (ported per local player as `CarAudio`), each local split-screen player's included (0x50C7E0: +0x1C only
  for a network game's remote player, FUN_004B7218 with its id ≠ the local id) and +0x1C (3 `Opponent Car`) otherwise, and its impact
  object +0x3C (11 `Player Car Impact`); the ability meter's sounds +0x28 (6 `Hud And Checkpoints`); music +0x10 (0).
  The engine mixer keeps a mix group per voice (music 0, effects 2 by default; impacts 11, ability sounds 6;
  the opponents' engine / exhaust / turbo voices 3 at `OpponentCar.Volume` 0.78 × the SFX option 0.8) and
  scales its volume and pitch by the group's factors; the `InTheZone` / `Agro` / `Roar` events are started and ended
  by the ability meter; PreRace, PostRace and Frontend are wired too (below). Speech and Explosion and the
  remaining groups' sounds are not wired yet.
- **Event slots and triggers** (FUN_00206880 start / FUN_002068D8 stop by index): 0 `InTheZone`, 1 `Agro`, 2 `Roar`
  (the ability meter); 3 `PreRace` (FUN_002D0170(x, on), which also sets DAT_0061624C: on from FUN_004031D0, off
  from FUN_00403450, both called per opponent racer by the opponent AI FUN_00402248); 4 `PostRace` (started by the
  music manager's race-over handler FUN_001AD350 on audio event 10, sent from race state 6's enter FUN_003EE308; it also
  switches to the race-over playlist, won +0x28 / lost +0x30, and nothing stops the event); 5 `Frontend` (0x1A6024,
  0x207928 / 0x2079D4); 6 `Garage` (0x207768 / 0x2078B8, 0x3256C0 / 0x325900); 7 `Speech` (the speech code 0x1B8974..
  0x1BAB98, stopped at 0x1B9BA0); 8 `Explosion` (0x5166C8 / 0x5166F0, player code). PreRace is ported with the
  opponents, PostRace with the race-over music (GU-05); Speech and Explosion wait on the speech and the wreck.
  `Frontend` (traced 2026-12-08): FUN_002078D8, called by the front end's entry FUN_001BE628, does nothing while the
  manager's +0x70 is set; else it builds the front end's sound object (+0x6C), sets +0x70, starts event 5 and loads the
  bank `Hud_MC3_FE` (0x63F179, FUN_002081A8). FUN_00207980 (the leave FUN_001BE9A0, after music event 3) releases
  +0x6C and the bank, clears +0x70 and stops event 5. The event has one group, 8 `Traffic`: volume 1 → 0.3 at 0.1 s →
  0.009 at 0.2 s. The third start, 0x1A6024, is in FUN_001A5B08, the app state that sets the session mode
  DAT_00619B00 = 3 (the race editor's test drive, G-07). `Garage`: FUN_00207700 (the garage entry FUN_001BE2B0)
  does nothing while +0x70 is set; else DAT_00615710 = 1, event 6 starts and the garage banks (0x63F148, 0x63F157) and
  the `culture` speech set load; FUN_00207838 (the leave) undoes them while DAT_00615710 is set. Its groups are 2, 5,
  9 and 0. Ported: `GameAudio::front_end_sounds` / `_off` with the port's front end (`App::sync_menu_music`,
  the mixer updated there too), `garage_sounds` with the port's garage.
  `Speech` (7) is started (FUN_00206880(manager, 7)) by the handlers of events 0x35 (narrator, FUN_001B8938), 0x1F,
  0x2F..0x31, 0x33 (garage), 0x34 (pre-race lines) and 0x32 (race result, on a win) before their line, when the speech
  volume (manager +0x14 → +0x0C) is not 0; the cop lines and the pre-race chatter (0x07) do not start it. The speech
  update FUN_001B9B34 stops it whenever no group-1 sound plays or waits. Ported: the stop (`GameAudio` after
  `Speech::update`), the start for the handlers when they come (`speech_mix_start`, A-07). `Explosion` (8): after the
  look-back update FUN_00515C80 (0x5166A4), with sound on, the player's second slow-motion warper (+0x2C8, started by
  the special cameras' path FUN_0051C190, not the look-back's +0x284) in state 0 (rising) starts it unless it runs
  (FUN_00206940: state 0 or 1) and in state 1 (falling) stops a running one (`explosion_warp`, called each frame with
  `Game::explosion_warp`'s state; the wipeout camera starts that warper, camera.md). Its
  groups are 0 and 9.

### Global reverb (traced and ported 2026-12-14, A-08; `audio_reverb.rs`, `mc3_audio::reverb`)

- Requests: FUN_00207FF0(level, manager, (depth, type)) keeps the request when `level` is not below this frame's
  stored level +0x98 (the manager's update zeroes +0x98 each frame), rebuilding the flags: a depth that differs from
  +0x84 goes to +0x8C (flag 1), a type that is not 0 and differs from +0x88 to +0x90 (flag 2). FUN_00207FB0(level,
  manager, preset) takes (depth, type) from the table at 0x615718: preset 0 (0, 0), 1 (0.86, 1), 2 (0.32, 2),
  3 (0.59, 4). The constructor leaves +0x84..+0x9C and DAT_00619330 (the depth last sent) at 0.
- Callers: the players' update FUN_0051A100 (0x51A444), each frame while the game is not paused and the player has a
  car (FUN_0051A060), requests level 2.0 with the preset = the player's tyre object's SndFx (vehAudio → +0x5C
  audWheel → +0x68, FUN_002D1C58: the largest SndFx byte of the contacted surfaces, city.md `SndFx:` +0x50,
  "Tyre sounds"); the siren (FUN_00209C20, while on) requests depth and level min(1, ReverbFurthest +
  (ReverbClosest − ReverbFurthest) · voice +0x60) with type 4, so the player's request (level 2) wins whenever it is
  made; the set-up FUN_002079F0 (from the race-loading state FUN_001A99C0, vtable 0x623950) zeroes +0x94, requests
  (0, 0) at level 100 and sends a depth of 0.01 (FUN_0044AF60), twice around its vt+0x1C.
- The manager's update FUN_00206DB8 (0x206EDC), with sound on (+4): flag 1 → +0x84 = depth and FUN_0044AF60(depth)
  (only a change of DAT_00619330) → FUN_003C84A8 → IOP command 0x100E (core 0, trunc((depth − 1)·5000) for both
  sides; AUDVAG 0x170C turns it back into (x + 5000)·0x7FFF / 5000); flag 2 → +0x88 = type and FUN_003C8510(1,
  type, 0, 0) → command 0x100F. A type of 0 is never sent: leaving a tunnel drops the depth to 0 and keeps the type.
- The send +0x94 moves toward +0x84 by DAT_00618E20 (1/60) a frame and is written to the groups `Player Car`,
  `Car Impacts`, `Impacts` and `Traffic` as their +0x18 (FUN_0044DD98, flag 4). The voice flush FUN_0044ACA0 (flag 8)
  passes min(1, voice +0x30 + group +0x18) (FUN_0044AA68) to the bank handle's vt+0x34 FUN_0044D0B8 →
  FUN_003C8B18, which sends command 0x400E [id, rec +0xC, rec +8, (√s − 1)·5000] for a SCREAM sound (table byte
  DAT_00714194[idx] + 4 = 25). **AUDVAG's 0x400E case (0x6948 → 0x6E00) only returns 1**, so the send is inaudible;
  streams' vt+0x34 is a no-op (0x5CCFD8) and their command 0x200F (AUDVAG 0x5F94) is never sent: streams are dry.

The IOP side (AUDVAG.IRX, SCREAM.IRX, LIBSD.IRX; text at file offset 0xA0, 0xA0 and **0xB0**):

- AUDVAG is loaded with `R` (FUN_002064F8 → FUN_004478D8(…, t0 = 1) → FUN_003C7D80 → FUN_0056A440 appends it):
  0x7CA8 = 1. Its init (0x1170) sets MMIX 0xFC0 / 0xFCC, core 1's AVOL 0x7FFF, MVOL 0x3FFF, EVOL 0 and core 0's
  effect off; under `R`, SCREAM export 86(1) puts MMIX bits 0 / 1 on core 1 (core 0's whole output into core 1's
  effect input), export 17(1, 0) turns core 0's reverb off, and export 69(2, 5) reserves core 1's work area for
  hall (so 0xC28 refuses types 6..8). A depth for core 0 goes to core 1 (0xE3C), the type apply skips core 0.
- Type: 0xC28 stores the core record (0x1FEA0 + 20: +8 mode, +0xC delay, +0x10 feedback) and sets 0x7CB4; the main
  loop's 0xCC0 disables the effect, sets core 1's EEA to 0x1FFFFF, calls `sceSdSetEffectAttr` (libsd export 23,
  0xC2C: EVOL = the record's depth +0x14 / +0x18 and the 32 registers of mode's preset, LIBSD 0x4A90 + mode · 0x44
  after a u32 mask and 0; address registers × 4 into halfwords, ESA = EEA − size · 8 + 1 with size from 0x4A68:
  2, 0x4D8, 0x3E8, 0x908, 0xDFC, 0x15BC, 0x1ED8, 0x3008, 0x3008, 0x780), clears the work area (export 25) and
  enables the effect. Core 1's effect stays off until the first type command. Depth: SCREAM export 18
  (0xA420 → 0xA49C) writes EVOLL / EVOLR (0x0B81 / 0x0C81). The ten presets are `mc3_audio::reverb::PRESETS`.
- Voice routing: at key-on (0xCC70.., voice record 0x17E3C + v · 48) a tone's +0x0E bit 0x01 sets the voice's
  VMIXEL / VMIXER (the mask 0x1198C, written at the KON flush 0xD164); bit 0x10 would drop its dry output (no
  shipped tone has it). 4,726 shipped tone grains have bit 1, 1,281 not. SCREAM allocates (0xC9E8) the lowest free
  voice of the sound's group range (sound record byte +1; table 0x11810, set by AUDVAG through export 65: group 12 →
  0..23, 13 → 24..43, 15 → 44..47, others 0..47), else steals (below); AUDVAG reserves the
  `v=4` stream voices 44..47 (export 90) with their effect bits clear. Shipped sounds are in groups 0 (2,175),
  12 (248) and 13 (303).
- Stealing (0xC9E8, traced 2026-12-20): among the range's voices not reserved (state +8 = 3) the one of the lowest
  priority (+0x1A, unsigned), then the oldest key-on (+0x1C, the 240 Hz tick 0x117EC), the first of equals, is cut
  (its owner told through +0x10) and taken, unless its priority is above the new tone's or at least 126; then −1, and
  the tone handler skips the tone (0x40CC). The priority is the tone record's s8 +0x00 (0x62BC; tone flags 0x02 /
  0x04 scale it by the play volume, and 0x08 allocates a voice on each core, 0xC840: no shipped tone has any of
  them). Shipped priorities: 0 (5,909 tones), 126 (73), 75 (18), 1 (5), 10, 94.
- Levels (AUDVAG 0x1170): MVOL 0x3FFF on both cores (registers 0x980 / 0xA80 / 0x981 / 0xA81; a fixed volume is held
  halved, so this is full) and AVOL 0x7FFF: core 0 reaches core 1's dry mix and effect input unchanged. SCREAM's
  master volume (0xE3C0.., volume · 0x3FFF / 1024) writes core 1's MVOL only, after the return.
- So: a voice on core 0 (0..23) always reaches the reverb, a core-1 voice only with its tone bit, streams never; the
  audible reverb is core 1 running the current type at EVOL = depth.

The engine: `.mc3bank` 7 carries each sound's group and each tone's flags and priority; the mixer gives bank tones an SPU2 voice
by group and feeds the wet ones into a port of the SPU2 reverb (psx-spx / PCSX2 `DoReverb`: same-side and
cross-side IIR, four combs, two all-pass stages, left and right on alternate 48 kHz samples, `(a·b) >> 15`, writes
clamped to s16 and skipped while the effect is off), returned × EVOL. Its input goes through the SPU2's 39-tap
half-band filter and its output, zeros on the other side's samples, through the same table doubled (psx-spx; the
windows as PCSX2's reference code runs them, 2026-12-20). On an output device not at 48 kHz the input and output are
held across its frames (PC only).

## Music channels and playlists (F-105, FUN_001AC848 and neighbours)

The music manager loads six channels × three situations of playlists (`.play`, FUN_00208AB0: `num_songs: n`, then a
path per line, `#` starts a comment), for city 0 of the city table (`sd`; every city's `music` folder has identical
lists):

| Channel (DAT_006144D8 table) | race (+0x20) | race over (+0x28) | race over, lost (+0x30) |
|---|---|---|---|
| 0 `Rap` | `rap_race_music` | `rap_raceover_music` | `rap_raceover_lose_music` |
| 1 `Pop` | `pop_race_music` | `pop_raceover_music` | `pop_raceover_lose_music` |
| 2 `Techno` | `techno_…` | … | … |
| 3 `Drum` | `drums_bass_…` | … | … |
| 4 `Dance` | `dance_hall_…` | … | … |
| 5 `All_Cities` | `<city>` | `<city>_raceover_music` | `<city>_raceover_lose_music` |

(all under `tune/audio/playlist/city/<city>/music/`); plus `transitions` (stingers), and single lists `garage`,
`frontend` and `raceeditor` for the current city (FUN_001ADC58 / FUN_001ADD88). The selected channel is
DAT_006144D0, **5 (`All_Cities`) by default**; its names in the string table are `CM_Music_Channel_<name>`;
the options spinner FUN_001AD8E8 (widget callback FUN_00384338) adds ±1, wrapping over the six channels, stops the
song (FUN_00205A78(mgr, 0, 0)) and takes the channel's race list. DAT_006144CC is only ever written 0 (0x1AD928 /
0x1AD940): the manager update FUN_001ADEC8 would step in list order (FUN_001AD438) for values 1 / 2, so the random pick
always applies. The session reset FUN_001A43E8 (clears manager +4 / +5 / +6) calls FUN_001AD2A0: the song stops,
`PostRace` goes off at once if running (FUN_00206940 / FUN_00206910 → FUN_0020A1E0: state 2, time 0), +0x18 = the race
list (+0x1C instead while +4 or +5), and +0xC, +7, +8, +0x10 = 0.

Situations (the music manager's audio events, FUN_001A4AD8 jump table 0x6382B0, events 0..35): 0 → FUN_001ADC58 (the
`garage` list, +5), 1 / 3 → FUN_001ADD38 / FUN_001ADE80 (music off the menu lists, +0x18 = 0), 2 → FUN_001ADD88(0)
(`frontend`, +4) and 6 → FUN_001ADD88(1) (`raceeditor`), 10 → FUN_001AD350 (race over), 34 / 35 → FUN_001AD520 /
FUN_001AD438 (previous / next song). Events 34 / 35 are MUSIC_DOWN / MUSIC_UP presses (0x50E37C.., unless DAT_00619958
+8): unless the guard DAT_006144C8 (counted down by dt in FUN_001ADEC8) runs, the list index +0x14 steps by one in
list order, past either end to −1 (silence: the song stops and no new one starts), and from −1 to the first / last
song; FUN_001AD7B8 then plays that index (FUN_00209510) and the guard is set to 0.33 s. When a song ends,
FUN_001AD628 picks the next at random (the rule below) and stores its index, unless +0x14 is −1. Ported
(`sound::Music::step`, `step_index`; MUSIC_UP / MUSIC_DOWN from the control maps, keyboard keys 13 / 12). Outside the garage and front end FUN_001AD2A0 sets the current list
+0x18 = +0x20[channel], the race list: for the default channel 5 that is `<city>` (`sd.play`), which is what plays while
cruising too. Race over (FUN_001AD350): +0x18 = +0x38 (`transitions.play`, 8 stingers) and FUN_001AD628 plays one of
them at once; then +0x18 = +0x28[channel] when the local player's place from FUN_001A4DC8 is 1 (the racers ranked by
finish time, unfinished or arrested 999999), else +0x30[channel]; and the `PostRace` mix event (4) starts. FUN_001AD350 also sets +7, so later song starts show
no title. Event 10 comes from race state 6's enter FUN_003EE308 (every race type and the cruise's picks, also in the
replay; corrected 2026-12-14: it was read as coming only from FUN_004A7B60, which is the Tournament task's update,
vtable 0x6338E8 +0x24, whose race branch sends it once more (+0xF0) in race state 8 while the pause object's
(DAT_00617ADC +0xC → +0xC) request flag +0x21E is clear, FUN_003DE348, with its results menu). Place (FUN_001A4DC8):
each racer's time is its finish time, or 999999 when unfinished or out (+1); its place is the count of racers, itself
included, whose time is not above its own; the local players' best place counts. Ported (GU-05).

Front-end, garage and race-editor music (traced 2026-12-08). The app states post the events through FUN_001A4660:
the front end's entry FUN_001BE628 event 2 (call 0x1BE8B4) and its leave FUN_001BE9A0 event 3 (0x1BEA34, which the
dispatcher passes on only while the sound manager's byte +0x70 is set); the garage state's entry FUN_001BE2B0 event 0
(0x1BE46C) and leave FUN_001BE4C8 event 1 (0x1BE560). FUN_001ADD88 / FUN_001ADC58 set +7 = 0 and +4 (front end, race
editor) or +5 (garage), build `city/%s/music/%s` (format 0x63975E) from the current city's name (FUN_004B7168: the
city table DAT_00619D4C, 0x4C bytes per city, at DAT_00619B10) and the list name, load it into +0x1C (released and
0 when the load fails) at the manager's volume (DAT_00619318 +0x7C), run FUN_001AD2A0 (channel 0 stops; +0x18 =
+0x1C) and FUN_001AD728: a random pick (FUN_00209430) into +0x14, queued on channel 0 (FUN_00205740, +6 = 1, no
title), which the update FUN_001ADEC8 starts (FUN_00205848, +6 = 0) once the channel is idle; later songs come from
FUN_001AD628 as in a race. The leave handlers FUN_001ADD38 / FUN_001ADE80 clear +7, +0x18 and +4 / +5 and release
+0x1C; the leaving state's sound calls end the song. Leaving a race, FUN_001AD3F8 clears the list and sets +8 = 0.5 s;
FUN_001A5048 then steps the update every 30 ms with volume 2 · (+8) until it runs out, and the song stops. Ported
2026-12-22 (`Music::fade_out` / `fade_step`, GU-196): the port steps it under the loading screen, where the game waits. Every city's `frontend` is the one song `music\HipHop\MFresh_FrontEnd`,
`garage` 7 `music\Instrumental\…` songs and `raceeditor` the 113 of the race list. Ported for the
front end (`GameAudio::music_front_end` / `music_leave_list`; the port's front end is the title and its menus while no
movie plays and nothing loads, `App::sync_menu_music`; the music update runs there too). The garage's
list starts and ends with the port's garage (`App::sync_menu_music`, 2026-12-20; the mix event before the list on entry,
after it on the leave). The race editor's list is ported (`music_race_editor`) but not started: the editor's own update
FUN_00318360 posts only events 34 / 35 (next / previous song), and the poster of event 6 is not found.

Song pick (playlist object, vtable 0x6247B0; FUN_00209430 → FUN_00209270): with n songs and the last index at +0x08:
n = 0 or 1 → 0; n = 2 → the other one; n < 32 → a random song whose bit is set in the unplayed mask (+0x0C, refilled
with all n bits when empty; the picked bit is cleared); n ≥ 32 → `rand() % n` repeated until it differs from the last.
`rand()` is the shared game LCG (DAT_006D5558). If the picked stream does not exist the pick is retried once. A path
`music\<genre>\<name>` is the stream `music/<genre>/<name>.rsm` (hash above).

## City walla (traced 2026-12-14, W-06)

The city's ambience streams, which play on the music's stream slot while the radio is off. The object (0x44 bytes,
FUN_001BC4E0) is the audio events object's +8 (vtable 0x6237F8), made by FUN_001A4488 at the end of the level state's
enter FUN_001A8E70 (vtable 0x6238F8) and released by FUN_001A44C0 at its leave FUN_001A91C0.

- Data (all under `tune/audio/city/<city>`, the city table's name): `.walladata` (FUN_001BD748): width +0x04,
  height +0x08 (u32, 128 × 128 in all four), a u32 not kept, then width × height bytes, each a colour index; `.colors`
  (FUN_001BD818: `Version`, `ColorTable { NumColors n RGB r g b … }`, 19 / 12 / 16 / 13 colours in sd / atlanta /
  detroit / tokyo); `.citywallatune` (FUN_001BD9A0, class `cityWallaTune`: `StartSpeed` +0x0C, `EndSpeed` +0x10, mph,
  defaults 20 / 80 from FUN_001BD580; `FadeOutCurve` +0x1C, a FUN_00204D28 curve; every city ships 30 / 80 with the
  curve 1 → 0.75 → 0.4 → 0.1 → 0 over 0..1).
- Lists: per colour two `.play` lists (FUN_002088C0, picks budget +0x10 = 100000: FUN_00209430 takes one per try and
  returns −1 at 0), `tune/audio/playlist/city/<city>/walla/<city>_<r>_<g>_<b>` (three digits each) + `m` at midnight
  (session +4 = 1) else `d`, then for the second list `i`, then `_rain` when rainy (+8 = 2), then `_nt` when the
  session's +0x10B is clear (it is 1, race.md); +0x34 / +0x3C, a list that fails to load is 0. Each holds 2 to 5
  `ambiences/A_<c>_<n><l>` streams (`streams/ambiences/*.rstm`).
- Placement: FUN_002580B0(city root, session city, &min, &max) (sd (−1160, −57.2, −1240)..(1680, 184.2, 1800), atlanta
  (−1360, −23.0, −1360)..(1080, 272.7, 1160), detroit (−1800, −16.1, −1400)..(1480, 302.4, 1720), else the city root's
  +0x238 / +0x244); the object keeps the offset (|min x|, 0, |min z|) at +0x08 and the size (|max x| + |min x|, …,
  |max z| + |min z|) at +0x14. A position's cell (FUN_001BD660): u = (x + offset x) / size x, w = (z + offset z) /
  size z, byte [(int)(w · height) · width + (int)(u · width)] (no range test).
- The constructor ends by starting the sound driver's record 7 (DAT_0061934C +0x380, vtable 0x6247D8: vt+0x10
  FUN_00209710; params FUN_0044C4A8 / FUN_0044C5C8(7)) with the value `rand() % 100 + 1` (one shared draw); the flush
  FUN_0044C978 (vt+0x0C, while the sound manager's +4 is set) sends changed records as IOP command 0x1015 [id, (int)
  value]: AUDVAG case 0x1015 (0x17BC) → SCREAM export 88 (0x3BA4): global register id − 1 (bytes 0x10E68..) = (s8)
  value. So global register 6 (SCREAM grain register ~6) holds the walla's random value.
- Update FUN_001BD108 (from the audio events update FUN_001A4360 each frame): the player (FUN_001BD4C8, offline 0);
  nothing unless FUN_00208090(manager) (not (+0x71 and the Music option > 0.005), and the SFX option ≥ 0.005) and the
  manager's +0x72 / +0x75 are clear. Sound manager +0x71 is 1 from its constructor FUN_00205EE0 and set by every song
  pick (FUN_001AD628 0x1AD6C0, FUN_001AD728 0x1AD768, FUN_001AD7B8 0x1AD870) and cleared when MUSIC_UP / DOWN step
  to −1 (FUN_001AD7B8 0x1AD83C): **the walla plays when the radio is stepped off** (or the Music option is 0). With
  a player: the volume (FUN_001BCF78) from the car's speed |v| (the car's +0xC vt+0x10): 1 up to StartSpeed ·
  0.44704, 0 above EndSpeed · 0.44704, between them the curve at (v − start) / (end − start) (FUN_00204BE8: the first
  piece whose X2 is ≥ x, else 1); without a car, 1 within ±100 of (+0x20, +0x24, +0x28), else 0; the cell of the car
  matrix's x / z (FUN_0051B808 +0x24 / +0x2C); the list set is +0x3C when the car's tyre object's SndFx is set (car
  +0x14 → +0xC → +0x5C audWheel → +0x68, FUN_002D1C48: the tunnel / room surfaces), else +0x34. Without a player
  the colour is 0 and the volume 1. Then record 7's value = `rand() % 100 + 1` (vt+0x2C FUN_00209940, a shared draw
  every frame). With the colour below the set's count: the same colour as +0x00 → if channel 2 is not playing
  (FUN_00205CD0: a slot whose +0x10 is 2 and whose stream plays) and the volume is not 0 and it is not busy
  (FUN_00205C50: vt+0x50, below), a pick (FUN_00209430) starts (FUN_002058B0(0, mgr, 2, song)) and a second pick
  is queued (FUN_00205678); while playing a pick is queued every frame. A new colour → +0x00 = it, a pick, and as
  above start + queue when not busy (volume not 0), or only queue when busy. Last FUN_00205D50(volume, mgr, 2).
- Channel 2 is the music slot +8 (FUN_00205538(0): voice FUN_00449B58, vtable 0x6327F8): FUN_002058B0 sets +0x0C = 2
  and, unless the song's stream id is the current +0x18 or the pending +0x1C, +0x1C = it and the voice stops; the slot
  update FUN_00206B00 (sound manager) then, once the voice is idle and +0x75 is clear, makes it current (+0x18), sets
  +0x10 = +0x0C, puts the voice in group +0x34 (9 `CityWalla`; 0 `Music` for channel 0) and starts it. A queued +0x20
  goes to the voice's vt+0x34 FUN_0044A058 → the handle's vt+0x58 FUN_0044D4C0 (the stream's path), IOP command 0x2014
  (AUDVAG 0x5EF8: the name at the stream record +0x108, +0x15 = 1); AUDVAG's reader (0x495C..0x4A20) opens that file
  when the playing one's data runs out, so the streams chain without a gap and the EE's +0x18 stays. FUN_00205D50:
  the voice's volume (FUN_0044A638: only a change of 0.005 or more, clamped to 0..1); when the volume × its group's
  (vt+0x4C FUN_0044AAA0) is below 0.005 the slot forgets its stream (+0x18 = 0). The music takes the slot back with
  its own FUN_002058B0 (channel 0: owner 2 is stopped by FUN_00205A78(mgr, 0, 1) in the slot update).
- The session reset FUN_001A43E8 → FUN_001BCDE8: FUN_001BCE30 (record 7 = 0; FUN_00205A78(mgr, 2, 0) stops channel
  2 while it owns the slot), +0x20 = 0, +0x00 = −1, +0x24 / +0x28 = 0. FUN_001BCE78 (each list's vt+0x14(list, x, 0),
  +0x00 = −1) is called by FUN_001A44F8 while the sound manager's +0x78 is set and by FUN_001A4600 (from the garage
  entry FUN_001BE2B0) while its +0x7C is set; both below.
- Corrections and the shared slot in full (traced 2026-12-20, checked on PCSX2 with the Music option written to 0):
  - FUN_00205C50 ("busy") is owner 2 and the voice's +0x0C: 1 at its play FUN_0044A1E8, 2 once the stream is active,
    0 at its stop or natural end (FUN_0044AAE8). Not a handle.
  - FUN_002058B0 refuses the music at a Music option of 0.005 or less (FUN_00208060), so FUN_001ADEC8, which finds
    channel 0 idle, picks again every frame: a shared draw, +0x71 = 1 and the title splash restarted each frame
    (nothing of it shows). After a step (FUN_001AD7B8) it waits 10 s (+0x0C).
  - FUN_00206B00 stops a playing stream for a pending one only while +0x18 is set, or when the music takes the voice
    back from the walla. FUN_00205D50 clears +0x18 of a voice that cannot be heard. So a song that plays when the
    option goes to 0 keeps the voice, silent, and the walla's queued streams chain behind it in the Music group; the
    walla gets the voice at the next reset that stops channel 0. Seen: owner 0, wanted 2, a stream pending and colour 3
    for over 100 s, then owner 2 after the reset.
  - With the manager's +0x70 (the front end's sounds) +0x18 is cleared while the stream is not open yet.
  - Manager +0x75 is its pause (vt+0x0C FUN_002074D0, vt+0x10 FUN_00207510 resumes); +0x72 is set by online menus only.
    +0x78 / +0x7C are the stream directories `racestreams` / `frontendstreams`; the list call vt+0x14 (FUN_00208FB8)
    looks each name up in them, so FUN_001BCE78 only resets the colour.
  - A player without a car (the menus; FUN_0051B808) is at its camera, and the volume is 1 within 100 of +0x20 on every
    axis, else 0. FUN_001A4458 sets +0x20 to the menu camera's target eye (0x322550, 0x322F64, 0x337D94). Seen: no
    stream during the title's flight until the camera was within 100 of its end.
  - The constructor's draw is the only shared one reached by direct calls in the level state's enter; the explosion
    pool's follow in the race load.
  - Positions off the map: only San Diego's sea bed (y −3, z −1562) among the four cities' ground. Elsewhere past a
    row's end the game reads the next row.
- Ported (`mc3::walla`, `mc3::stream_slot`, `GameAudio::update_streams` / `walla_reset`, `Audio::set_next` for the
  gapless chain). The options reach every group's level when they change (`GameAudio::sync_options`).

## Speech playlists (F-106)

Speech lines are streams named by playlists like the music (`speech\<group>\<line>`). The garage / results speech
manager (FUN_001B89B0) builds nine playlist objects (one per situation, at +0x14 + i × 4); each is loaded from several
`.play` files appended into one pool (vt+0x10 appends), and a pool left empty is freed. Inputs: the current city
`<c>` (the city record's name, DAT_00619D4C + city · 0x4C), whether the city index (DAT_00619B10) is 3, Tokyo (**no narrator lines** are added then), the
player car's vehicle class (DAT_006E0170 + class × 0x1C, +0x08: 0 tuner, 1 SUV, 2 super, 3 luxury, 4 muscle,
5 chopper, 6 sport bike) and whether that class is a bike (FUN_004B2188).

| Situation | Playlists added (`city/<c>/mechanic/…`, `narrator/…`) |
|---|---|
| 0 upgrade | mechanic `upgrade_gen`, narrator `upgrade_gen`; per class narrator + mechanic `upgrade_suv` / `_super` / `_luxury` / `_muscle` / `_chopper` / `_sportbike` (class 0 adds none); then bike: mechanic `upgrade_bike`, else narrator + mechanic `upgrade_car` |
| 1 cruise, can upgrade | mechanic + narrator `cruise_gen_canupgrade`; not a bike: mechanic `cruise_car_canupgrade` |
| 2 lost (positive) | mechanic `lose_gen_positive`; not a bike: mechanic `lose_car` |
| 3 lost (negative) | mechanic `lose_gen_negative`; not a bike: mechanic `lose_car` |
| 4 lost, can upgrade | mechanic `lose_gen_canupgrade`, `lose_gen_stock`; not a bike: `lose_car`, `lose_car_canupgrade` |
| 5 won | mechanic `win_gen`; narrator `win_gen` + per class `win_tuner` / `win_suv` / `win_super` / `win_luxury` / `win_muscle` / `win_chopper` / `win_bikes`; not a bike: mechanic `win_car` |
| 6 | mechanic `unlock_performance_parts` |
| 7 | mechanic `unlock_paint` |
| 8 | mechanic `unlock_parts` |

(Narrator entries are skipped for city 3 throughout.) Each pool then picks lines with the playlist rule above
(music section). Other speech pools: pedestrian reactions from a table at 0x63B028 (`city/<c>/ped/ped_male_drastic`,
`…_high`, `…_slight`, `ambient_hit`, …, with a `_quick` variant; FUN_001B95B8), pre-race chatter `prerace/generic`,
`prerace/chopper`, `prerace/muscle` (FUN_001B8790), `narrator/prerace_<race or hookman>`, and the cop radio lists
`city/<c>/cop/cop_*` (`warning`, `entering_pursuit`, `request_backup`, …). The table below has their triggers.

### Speech triggers

Game events reach the speech manager through FUN_001A4C18 (only when speech is enabled, DAT_00619318 + 4), by event
id; each handler plays one pool with FUN_001BABF8 (whose first two arguments set priority / delay):

| Event | Handler | Pool |
|---|---|---|
| 0x07 | FUN_001BA000 | pre-race chatter: only outside network play (FUN_004B7218), with the career root's left state (FUN_004C0928: DAT_00619E00 +0x24, the root state last left for a front end, 3 = the cruise) ≠ 3 and AI cars (FUN_003D9FE0: vehicles − players > 0); `prerace/chopper` (+0xE8) when a car of the vehicle list DAT_0070E584 is class 5, else `prerace/muscle` (+0xEC) for class 4, else `prerace/generic` (+0xF0), gap −1; then FUN_00205A20(manager, 1, 13) moves the speech slot's voice to mix group 13 (`Prop Whoosh Bys`, option category 0, so the SFX volume) and clears its beep byte; the next line's FUN_002058B0 puts it back in group 1. Raised by FUN_003DF4D8 from the pre-race state's enter FUN_003EDB50 (0x3EDBC0) when no intro cutscene runs and the race has a pre-race camera (+0x734) |
| 0x1F | FUN_001BA428 | garage pool +0x28 (`win…`), career and offline with DAT_00618B68 +4 set, after the `Speech` mix event, gap 1, delay 2; no FUN_001A4660 call passes 0x1F |
| 0x24 | FUN_001BA158 | pedestrian reaction: only when the player's speed is between 10 and 125 mph (DAT_00614504 / 08); pool +0x38 + 4 × (speed > 85 mph, DAT_0061450C) + 0x20 × (argument: a woman). Raised by FUN_00461260 (from FUN_004610B0) when a pedestrian starts a dive or run other than its current one. Ported (`Peds::speech`, `GameAudio::ped_speech`) |
| 0x25 | FUN_001BA368 | cop `detain` (+0xB8) |
| 0x26 | FUN_001BA398 | cop / heli `warning` (+0xA8, +0x24 for the helicopter) |
| 0x27 | FUN_001BA298 | cop / heli `request_backup` |
| 0x28 | FUN_001BA310 | sets flag +0x101 (no line) |
| 0x29 | FUN_001BA250 | cop / heli `entering_pursuit` (+0x98) |
| 0x2A | FUN_001BA320 | cop / heli `loses_player` (+0xAC) |
| 0x2B | FUN_001BA3E0 | cop / heli `barricade` (+0xB0) |
| 0x2F, 0x30 | FUN_001BA690 | garage pool +0x34 (`unlock_parts`; +0x2C `unlock_performance_parts` is built but never played), gap 1, delay 0.5 |
| 0x31 | FUN_001BA618 | garage pool +0x30 (`unlock_paint`), gap 1, delay 0.5 |
| 0x32 | FUN_001BA780 | race result (below) |
| 0x33 | FUN_001BA708 | garage pool +0x14 (`upgrade…`), gap −1, delay 2 |
| 0x34 | FUN_001BA4D0 | pre-race lines (pool list +0x10), gap 1, delay 0.5 |
| 0x35 | FUN_001B8938 | narrator pool +0xE0 (`narrator/<+0xE4>`, FUN_001B88B8), gap −1, delay 0.75; raised by the Tournament task FUN_004A7B60 with its announcement |
| 0x08 | FUN_001BA150 | no-op (raised at the race's Go, FUN_003EDF18) |
| 0x0B | FUN_001BA140 | returns 0.0: the start speech's length that the countdown's enter FUN_003EDD08 reads (FUN_001A4660 returns it), so `AudioDelayCountdown` never changes the countdown |
| 0x1B, 0x1C, 0x21 | none | FUN_001A4660 passes them to FUN_001A4C18 only, which has no case: the cruise's follow made (FUN_003E7C08), race to the start entered (FUN_003E7D40) and race picked (FUN_003E7EA8) play nothing (traced 2026-12-14) |
| 0x09 | FUN_001BABE0 | sets the pause flag +0x08 (raised by the `Race Over` pause list FUN_00358BF0 and the replay menu FUN_0035A9C0 outside pause state 3); it is cleared only by the reset FUN_001B9E08 at the next game-state load (FUN_001A43E8) |

Cop pools (FUN_001B9468, table 0x63B1F0): `cop_entering_pursuit`, `cop_request_backup`, `cop_responding_to_call`,
`cop_whacky`, `cop_warning`, `cop_loses_player`, `cop_barricade`, `cop_damage_out`, `cop_detain` at +0x98 + 4k, and
the `heli_…` versions 0x24 later (the table has no helicopter `whacky`, `barricade`, `damage_out` or `detain`).

Playing (FUN_001BABF8(gap, delay, manager, pool, channel, index)): nothing while the manager is paused (+8), off
(+9) or busy (+0x100), or before the channel's silence timer (+0xF8 for channel 0, +0xFC for 1) passes the gap; else
the pool's line by the playlist rule (FUN_00209430; FUN_00209510 with an index) goes to the sound manager's speech
slot (FUN_002058B0(delay, manager, 1, line): the slot +8 / +0xC = 1, its beep byte +0 = 1, its voice in group 1, the
line pending at +0x1C and the delay at +4), +0x100 = 1 and the timer restarts. The manager's slot update (0x206B38..
0x206CF8): a pending line starts once +4 is not above 0; until then +4 counts down by the frame step, and the first
frame it falls below 0.2 with the beep byte set plays `Hud_MC3:TWO_WAY_BEEP` on the manager's +0x28 voice
(FUN_00207610, volume 1) when the speech volume (+0x14 → +0x0C) is not 0, then clears the byte. So every line with a
delay (the hookman, garage and race-result lines) is preceded by the radio beep; the cop, pedestrian and chatter
lines (delay 0 or −1) are not. The speech manager plays no subtitles: the path has no subtitle call (the
`tune/subtitle` tracks belong to the movies, strings.md). The cop handlers use channel 0 with gaps 5 s (`detain`),
4 s (`warning`, `barricade`), 8 s (`request_backup`, `entering_pursuit`) and 2 s (`loses_player`); a refused
`request_backup` sets +0x102 (and +0x104 = the heli flag). The update FUN_001B9B34: while a group-1 sound plays (or
waits, FUN_00205C50 / FUN_00205BC0) +0x100 = 1, else +0x100 = 0 and both timers grow by the frame step; then a set
+0x102 retries `request_backup` (gap 4 s; cleared once it plays), else a set +0x101 (event 0x28) plays
`responding_to_call` (gap 1 s; cleared once it plays). The reset FUN_001B9E0C zeroes the timers and +0x100..+0x102.
Raised by the cop path (opponent-ai.md): 0x29 on state 6 → 7 against a player (with 0x2C, which has no case), 0x2A
when state 6 loses a player beyond 300 m, 0x25 / 0x26 from behaviour 6's flags 0x60 within √200 m of a player
(below / from 10 m/s), 0x27 from the backup call on a player target and 0x28 from each cop answering it. Ported
(`sound::Speech`, `GameAudio::speech_event`). Which game code raises each event id belongs to the systems that own
them (pursuit / AI X-11, race X-12, career X-13).

Career lines (career, offline):
- The set-up FUN_001B9778 clears DAT_00614510 / DAT_00614511 and, with a game state, builds the garage pools
  (FUN_001B89B0, table above; ported as `garage_lists`, `GameAudio::load_garage_speech`; Tokyo's `unlock_paint` and
  `unlock_parts` lists ship empty).
- FUN_003DD9B8 (race state 9's enter, the post-race rewards) raises one event: 0x2F with a performance reward, else
  0x30 with parts, else 0x31 with paint, else 0x32.
- 0x32 (FUN_001BA780): FUN_001A4DC8 gives the best local place by finish time (unfinished or out racers 999999) and
  whether a local racer is out. The byte at race +0x99 + i * 0xA4 (0x1A4F54, 0x1A4F94) is racer +1,
  the arrested flag cleared at 0x3D9E10 and never set offline (GU-60). The win branch at 0x1BA7DC
  precedes the out check at 0x1BA7E4, which suppresses a loss line. Place 1: the `won` pool +0x28 after the `Speech` mix event,
  when built and the speech volume is not 0. Else, gap 1 and delay 0.5, no mix event: with no current race record
  (FUN_004C7D28) `lost, positive` (+0x1C); with retries +0x0C above the target +0x08 and f = 1 / (retries − target),
  a car that can upgrade (FUN_001B9AA0's cap above the config's rating +0xDC) and a draw · f above 0.5 picks `lost,
  can upgrade` (+0x24), else a draw · f above 0.5 `lost, negative` (+0x20), else one above 0.75 `lost, positive`,
  else one not above 0.5 nothing, else `lost, negative`; otherwise a draw above 0.75 picks `lost, positive`, else
  one not above 0.25 nothing, else `lost, negative` only in last place (the vehicle list's count). Draws are the
  shared `rand()` / 32768 (`lost_pool`).
- FUN_001B9AA0, the upgrade cap: `IsUnlocked(9, group << 16 | level, 1)` (FUN_004D46D0 → FUN_004D5368) for the car's
  group (vehicle record +4): level 2 → 94, level 1 → 45, else 0 (`upgrade_cap`).
- The update FUN_001B9B34 after the busy test, unless paused (+8), off (+9) or without a game state, with the career
  root's left state 3: once (DAT_00614510) with more than 3 of the car config's part-change bits +0xD8 set
  (FUN_004AE318), event 0x33's handler and the bits cleared; else once (DAT_00614511) with at least 15001 money (profile
  +0xAC0), a draw above 0.8 (drawn every frame until then) and a cap above the rating, FUN_001BA5A0: `cruise, can
  upgrade` (+0x18) after the `Speech` mix event, gap 1, delay 0.5. Ported (`Speech::update`, `CareerSpeech`).
  The selected configuration supplies +0xD8 and +0xDC. `GameAudio::take_upgrade_line` reports the event
  once. The app clears the change word in the session and matching profile slot for the next save point.

## Audio options (options struct 0x6E0398, +0x2D4..+0x2E0)

| Address | Menu line (FUN_00384390) | Default (FUN_004BC790) |
|---|---|---|
| DAT_006E066C | `CM_SFX_Volume_%d` | 0.8 |
| DAT_006E0670 | `CM_Voice_Volume_%d` | 1.0 |
| DAT_006E0674 | `CM_Music_Volume_%d` | 1.0 |
| DAT_006E0678 | `CM_Player_Vehicle_Volume_%d` | 0.6 |

- The defaults go through FUN_004BD288, which clamps to [0, 1] and rounds to tenths: (int)(v·10 + 0.5) · 0.1.
- The options screen is MenuAudio (frontend.md "Audio options (MenuAudio)"); the engine keeps the values in the
  settings file (`game_volumes`, SFX / Voice / Music / Player Vehicle) and reads them when sounds are set up.
- The menu shows (int)(v·10 + 0.3).
- FUN_003D8678 is **not** the audio options apply (corrected 2026-12-06): it is the race's vt+0xC4, the traffic and
  ped density apply. DAT_0061B170 is the road graph and FUN_005017E8 its road by index: race +0x66C goes to every
  road's +0x20 (FUN_005041F0, cars per metre, then FUN_00502BB8) and race +0x670 to the peds (FUN_0045E180), each
  replaced by FUN_004B9820 / FUN_004B9918 unless *(DAT_00619B10+0xC) == 4 / +0x10 == 4 or the race type is 0x15
  (autocross; 0x12 frenzy too for the traffic). Frenzy uses it to ramp its traffic (race.md "Frenzy").
- FUN_00208090 treats a sound as audible only when its option is above 0.005; it checks Music, or SFX, per the
  sound's +0x71 flag.
- Per sound: FUN_004BBE80 copies the four values to 0x6F2CC0 (dirty flag 0x6F2CD0). FUN_002087E8 then refreshes
  every sound (FUN_0044DDE0 → vt+0x28). The getter FUN_00208678 returns the base volume (FUN_0044DD28) ×
  copy[category] when the sound's category (+0x30, set by the group constructor FUN_002085F8 argument a3) is < 4.
- Group categories (FUN_00205EE0):

  | Category | Option | Groups |
  |---|---|---|
  | 3 | Player Vehicle | Player Car, Player Car Impact |
  | 2 | Music | Music |
  | 1 | Voice | Speech |
  | 0 | SFX | Prop Whoosh Bys, Powerups, Pause, CityWalla, Traffic, Ambient Effects, Hud And Checkpoints, Impacts, Car Impacts, Opponent Car, Default |



# Traffic and pedestrians (`tune/traffic`, `tune/ped`)

## Density: `tune/traffic/<city>/<city>_<time>.density` (FUN_00230DE8, from the world loader FUN_0021A9F8)

```
City	atlanta
Time	Midnight

Pool_Size	a_bh	a_dt	a_fwy	a_lf	a_mt	a_ug	a_we

va_18wheeler_sh	0	0	0	0	0	0	0	0
...
Large
va_deliverytruck_a	3	3	3	3	3	3	3	3
va_citybus_a	3	3	3	3	3	3	3	3
Small
va_odessey_sh	15	15	15	15	15	15	15	15
```

The file is opened twice (path `tune/traffic/<city>`, name `"%s_%s"` = city and time, extension `density`;
FUN_00230D20):

1. **Count pass** (FUN_00231688): reads the header (FUN_002313D8), then every remaining line; `Large` stores the
   number of vehicle lines so far at +0x18, `Small` at +0x1C, any other line counts as a vehicle. FUN_00230F08 then
   allocates one weight array per area (8-byte entries at +0x08, count +0x0C).
2. **Read pass**: header again: `City <name>` → +0x10 (city index, FUN_004B9320), `Time <name>` → +0x14
   (FUN_004B9438), `Pool_Size` followed by the city's area names, read as fixed keywords from the city record
   (count at city +0x0C, name pointers at city +0x10). Then per vehicle (skipping `Large` / `Small`,
   FUN_00231510): the vehicle name (up to 100 characters) → record +0x04, the pool size (integer) → record +0x00
   (0x68-byte records), then one float weight per area → area[a][vehicle].
3. **Normalise** (FUN_00231628 → FUN_00230810): each area's weights are divided by their sum (when the sum is
   positive), giving per-area probabilities.

Columns are therefore `pool size` + one weight per area (7 areas in Atlanta: `a_bh`, `a_dt`, `a_fwy`, `a_lf`,
`a_mt`, `a_ug`, `a_we`). Vehicles listed before `Large` are present with zero weights (special vehicles: cops,
ambulances, trucks used by other systems).

## Ambient vehicle tune: `tune/traffic/<va>.vehicle` (fields FUN_00221BC0)

A `vehicle` tune per traffic vehicle. Fields (all f32 unless noted): `CenterOfSim` +0x68, `CenterOfGravity` +0x6C,
`TireGrip` +0x70, `SuspensionTension` +0x74, `SuspensionDamping` +0x78, `SuspensionTravel` +0x7C, `TireTension`
+0x80, `TireDamping` +0x84, `TireStretch` +0x88, `SpeedCoeff` +0x8C, `ImpulseLimit` +0x90, `CollideFriction` +0x94,
`CollideElasticity` +0x98, `DrawDistance` +0x1F8, `BodyColorTune` 8 × vec3 +0x1FC. Sound blocks `SoundDrive`
(+0x9C), `SoundWhoosh` (+0xD8), `SoundMusic` (+0x114, plus `SoundMusicChance` +0x18C), `SoundSqueal` (+0x150),
each `{ SoundName (string, 32) Flag (int) MinVelocity MaxVelocity InnerRadius OuterRadius Volume {…} Pitch {…} }`
(Volume / Pitch are curve objects registered by their own class: `MinX MaxX MinY MaxY Series0 { X0 Y0 … }`).
Then `SoundHornLoop` (string) +0x190, `SoundHornVolume` +0x1B0, `SoundHornInnerRadius` +0x1B4,
`SoundHornOuterRadius` +0x1B8, `SoundHornRolloff` +0x1BC, `SoundSkid` (string) +0x1C0, `SoundSkidPitchScale`
+0x1E0, `SoundSkidPitchMin` +0x1E4, `SoundSkidPitchMax` +0x1E8, `SoundSkidVolumeScale` +0x1EC,
`SoundSkidVolumeMin` +0x1F0, `SoundSkidVolumeMax` +0x1F4, and an `ImpactSound` block (when +0x6AC is set,
FUN_0044EC80; the audImpact layout in audio.md).

## Lit windows: `tune/traffic/<va>.mcambientwindow` (fields FUN_00220F90)

`m_numWindows` (int) +0x34, `m_numChunks` (int) +0x38, `m_forceChunkColor` (bool) +0x14, `m_chunkColor` (vec4)
+0x20; four windows (0x60 bytes each in the array at +0x0C): `m_windows_<i>_pos` vec3 +0x40, `_width` +0x00,
`_height` +0x04, `_rot` vec3 +0x4C; four chunks (0x50 bytes each, array +0x10): `m_chunks_<i>_mdlidx` int +0x48,
`_pos` vec3 +0x30, `_rot` vec3 +0x3C.

## Pedestrian animation lists (`tune/ped/<city>/`)

- `.cal` (FUN_00462110; a missing file hangs the game): a header line, then one row per animation: type name
  (resolved by FUN_00462068 to the animation slot: `walk`, `fastWalk`, `run`, `dive`, `idle`, …), animation file,
  then `Transformed`, `Loop`, `Lateral` as words; each flag is set when the word is not `no` (FUN_00462BF8).
- `.cagl` (FUN_00462608): `AnimationGroup` then one `.cal` name per line, each loaded in turn (FUN_00462018).

## `carspacing.carspacing`

`CarSpacing { spacing … CameraOffsetScale … }`: neither the class nor its field names occur in the executable,
so the game does not read this file.

## Open

The traffic spawner and ped system that use these (X-11).

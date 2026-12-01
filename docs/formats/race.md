# Races (`tune/race/<city>/<type>/<difficulty>/*.rac`, `.rinf`)

Status: **partial** (F-70). The `.rac` parser is traced; field meanings are filled in as their consumers are traced.

## `.rac` (parser FUN_003D49D0, keys at 0x65FBC0..0x65FE4C)

Text, `Key values` per line. Header keys, in parser order: `RaceType`, `RaceStartTime`, `ActualHookman`,
`BreakinHookman`, `NumOfLaps`, `RaceDensity`, `RacePreAudio`, `RaceDurAudio`, `BeforeCountDownLength`
(race-state DAT_00619DB8 +0x18), `CountDownLength` (+0x1C), `FinishedLength` (+0x20), `DontShowCountdown`
(+0x24 = !present), `AudioDelayCountdown` (+0x25), `CameraTransition` (`EndOfPreRaceCamera` 0 / `CountDownStart` 1 /
a third value 2; anything else hangs the parser), `FollowMaxDistance`, `FollowCountdown`, `RaceSpecificParams`.
Then a loop over sections: `numopponents` (FUN_003D6E88), `numHelicopters`, `numcheckpoints` (FUN_003D5E38),
`numBangers`, `numControlledAmbients`, `numControlledTrains`, `PlayerPosDir` (two vec3: position, direction),
`MultiPlayer { PosDir ... }`, `NumShortcut` (FUN_003D8288), `NumTriggers`, `NumTimerTriggers`, `numWeatherNodes`,
`NumAmbientRoads`, `NumPedestrianRoads` (unsupported: hangs), `NumClosedRoads`, `NumPowerUps`,
`numControlledModelTypes`, `NumPreRaceCameras`, `CutSceneList`, `FinishingGrid`, `numSounds`, `numAutoCopNodes`,
`RoadBlockData`.

### Checkpoints (FUN_003D5E38; 0x140-byte records)

`Checkpoint x y z a b c d [Arrow e n] [Type Normal|Different] [RespawnAllowed n]`:

| Value | Stored at | Use (traced so far) |
|---|---|---|
| x y z | +0x110 (and the matrix +0x10..+0x3C, identity rotation) | position |
| a | +0x120 | copied into the marker state by the race draw FUN_003CB6E8 |
| b | +0x124, +0x44 | radius of the marker's visibility test (FUN_003CB6E8) |
| c | +0x11C, +0x40 | marker height: the visibility test spans y .. y + c/2·k |
| d | +0x00 | |
| Arrow e n | +0x128 (float), +0x12C (int) | |
| Type | +0x130: 0 Normal, 1 Different | |
| RespawnAllowed n | +0x131 (default 1) | |

Defaults (constructor loop): +0x44 = +0xEC = +0xF0 = 5.0, +0xE8 = 1.0, +0xF4 = 10.0, +0xF8 = 3.

The checkpoint object at +0x10 (constructor FUN_003C9670, methods 0x3C9600..0x3CA400) holds the marker: matrix
+0x10..+0x3C (position at +0x34), height +0x40 (c), radius +0x44 (b), the next checkpoint's object +0x48 (linked by
FUN_003DA000 after parsing), marker style +0x64/+0x68 (one of 14 marker tunes loaded by FUN_003C9758 into
DAT_007141B0; style 9 for race type 0x14, else 0), 8 marker part states +0x74.. with timers +0x94.. (FUN_003C9D80:
state 1 ramps at 10/s then becomes 3, state 2 ramps at 4/s then 0), defaults +0x6C = 5.0, +0x70 = 300.0, +0xF4 =
0.3. FUN_003C9E30 drops the marker onto the ground with a vertical ray (±1 m around its y). The race draw
FUN_003CB6E8 culls the marker with a sphere of radius b over the height c/2 and fades it between 255 and 275 m from
the camera (65025..75625 m²). The pass test (racer progress) is not traced yet: it is not in the marker methods,
the race draw, the .rac parser, FUN_003DD5F0 / FUN_003E1F88, or the car wrapper's readers of +0x34..+0x48.

Random races (packed checkpoints DAT_006C2D20, 6 bytes each, set by FUN_003161F0 from FUN_003D3A68): a = byte 5,
b = a + a/3 (a + 5 when a ≥ 15), c = byte 6, position from the road graph (byte 4 / 255 along road ushort 2,
FUN_00501EB8), +0x128 = 5.0. So b, the marker radius, follows a, which reads as a road half-width.

Leads for the progress logic (not yet followed): `NumOfLaps` is stored at race +0x664 (readers: race setup
FUN_003D3A68, the race editor FUN_003F8728/FUN_003F9008, FUN_003D1508, FUN_003F24C0, the HUD at 0x27B5A8/0x27C7A8);
AI routes get their own lap count through FUN_00407C88 (+0x14 laps, +0x16 laps − 1). The HUD lap counter
(hudLapCounter, draw FUN_0027B860, tunes `lap_counter_*`, fonts spaceout-bold / fe_font) draws from its own state
(+0x98/+0xA0 lap values, per-lap times +0xC0..) and the race manager at +0xE8 (+0x12E0), filled by an event path
still to trace.

## `.rinf`

Race info summary (City, Time, Weather, RaceType, densities, ForcedCar, StartBeaconPosition, OpponentCount, NumLaps,
CutSceneBitMask, car type lists); the same fields as the `.locinf` blocks (docs: F-72).

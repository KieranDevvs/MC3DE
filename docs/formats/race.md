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

## `.rinf`

Race info summary (City, Time, Weather, RaceType, densities, ForcedCar, StartBeaconPosition, OpponentCount, NumLaps,
CutSceneBitMask, car type lists); the same fields as the `.locinf` blocks (docs: F-72).

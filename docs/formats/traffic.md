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

## Open

`tune/traffic/<va>.vehicle` (ambient vehicle physics and sounds, 41 files), `.mcambientwindow` (lit window quads,
16 files), `carspacing.carspacing` (`spacing`, `CameraOffsetScale`), and the pedestrian animation lists
`tune/ped/<city>/*.cal` (columns AnimationType, Animation File, Transformed, Loop, Lateral) and `*.cagl`
(`AnimationGroup` + `.cal` names); the traffic spawner that uses the densities (X-11).

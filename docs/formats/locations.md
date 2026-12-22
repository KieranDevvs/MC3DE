# Race locations: `tune/race/<city>.loc`, `.locinf`, `.override`

## `.loc` + `.locinf` (FUN_004B7760 → FUN_004B78B0)

Both files are read together: `.loc` is the main reader and `.locinf` (opened when it exists, reader name
`theInfo`) is a second reader advanced once per `Race` block. The tokenizer skips `;` comments.

`City <name>` (`.loc`'s first key) selects one of the six city records (0x4C bytes each, array at DAT_00619D4C,
name pointer at +0x00); then, in order:

1. **Races** (FUN_004B7BE8), repeated while the next token is `Race`:
   ```
   Race
   {
   	name	ordered\easy\atl_ordered_easy_welcome_race01
   	Purpose	SideQuest_Filler
   }
   ```
   The name is appended to the city's name list (+0x18, count +0x1C) and a 0x30-byte race record to +0x20 (count
   +0x24, constructor FUN_004B9A08). Optional keys: `DifficultyModifier f` → +0x20; `VehicleDemand` either a
   preset name or `{ Acceleration f TopSpe(ed) f Handling f }` → bytes +0x24 / +0x25 / +0x26 (value × 255,
   FUN_004B9CE8 / D28 / D68); `Purpose` either a preset name or `{ Hookman f SideQuest f Filler f }` → three
   weights at +0x2C.. (FUN_004B9DD0 / E20 / E70). The optional keys are taken **only in that order**, each when it
   is the next token (FUN_00434160), and the rest of the block is skipped (FUN_00434440): a key written after a
   later one is ignored. Six shipped races put `DifficultyModifier` after `Purpose` (4 Atlanta, 1 San Diego, 1
   Detroit; they keep 1.0) and two Detroit races put their braced `VehicleDemand` after `Purpose`, so only four
   races in all four cities set a demand. The constructor never writes +0x24..+0x26: a race without a demand keeps
   the heap's fill, 0xCD each (FUN_003AFDF0 fills new blocks through FUN_0042E6A0 with DAT_00618D38 = 0xCDCDCDCD;
   read live in PCSX2: all 528 others are CD CD CD). Then **the next `.locinf` block is read into the same record**
   (FUN_004B8148): the block's own name token is read but not compared, so the two files must list the races in the
   same order. City +0x14 counts the races.

   VehicleDemand presets (acceleration, top speed, handling): `handling` 0.5, 0.7, 1; `speed_handling` 0.5, 1, 1;
   `accel_handling` 1, 0.7, 1; `accel_speed_handling` 1, 1, 1; `accel` 1, 0.7, 0.6; `accel_speed` 1, 1, 0.6;
   `speed` 0.5, 1, 0.6. Unknown names leave the defaults.

   Purpose presets (Hookman, SideQuest, Filler weights): `All` 1, 1, 1; `Hookman_Only` 1, 0, 0; `Hookman`
   1, 0.3, 0.3; `SideQuest` 0.3, 1, 0.3; `Filler_Only`
   0, 0, 1; `Filler` 0.3, 0.3, 1; `Hookman_SideQuest` 1, 1, 0.3; `SideQuest_Filler` 0.3, 1, 1.
   Shipped `.loc` purposes: 93 `SideQuest_Filler`, 67 `Hookman_Only`, 12 `Filler_Only`.

   Race record (0x30): +0x00 race type, +0x04 ambient density (default 0.01), +0x08 ped density (default 0.1),
   +0x0C weather (u8), +0x0D time (u8, default 1 = midnight), +0x0E total cars, +0x0F opponents, +0x10 laps,
   +0x11 career order (u8, default 0xFF; set by `CareerOrder`), +0x14 start beacon (default (-80, 0.15, 90) from the
   constructor, then (50, 0, 0) when the block has none), +0x20 difficulty modifier (default 1), +0x24..+0x26
   vehicle demand, +0x27 cut-scene mask, +0x28 four bytes of 0xFF, +0x2C purpose weights. `.locinf` fields: see
   race.md (`.rinf`).

2. **RaceLinkage** blocks (FUN_004B8520): lists of race names; each name is looked up (FUN_004B7AD0) and placed in
   a 3-byte slot by its race type: type 2 (`hookman_cruise`) in byte 0, type 3 (`follow`) in byte 1, anything else
   in byte 2 (a second race for a used byte hangs the game). Slots at city +0x3C (count +0x40). Afterwards the
   (race, linkage) pairs are collected at +0x44 (count +0x48) and sorted (FUN_005D2A28 / FUN_005D2D90, comparator
   0x4B8918).

3. **Hookman** blocks (FUN_004B89C8 → FUN_004BB420): `name` → name list +0x2C (count +0x30), and a 12-byte record
   at +0x34 (count +0x38): `VehicleType` car index → +0x05, `CarConfig` name → +0x08, `numRaces n` → +0x00, then
   `forcedRace i name` → race index at +0x01 + i. The record's constructor (FUN_004BB3D8) sets the count to 3 and
   the forced races to 0xFF (none); race indices are stored as unsigned bytes (San Diego has 172 races). (Atlanta's
   `Culture_2_part_1` spells it `numRace`, so its count stays 3 and its forced races are not read.)

4. **Movies** (FUN_004B8D60): the block is skipped.

5. **CareerOrder** (FUN_004B8DB0): `{ <order> <race name> … }`; each name is resolved to (city, race) by
   FUN_004B9548 and the order number stored in the race record's +0x11.

## `.override` (FUN_005032F0, read with the road graph)

```
NumIntersectionRoad 172
IntersectionRoad
{
	Ellipse 150  -600.742188 0.000000 -918.037109  0.722179 0.007405 -0.691667  20.160818 10.278486
	...
}
```

`NumIntersectionRoad n` then `n` entries inside `IntersectionRoad { }` (FUN_00503440): `Ellipse id position
direction a b`, or without the `Ellipse` keyword `id position r` (a circle: a = b = r, direction (1, 0, 0)). The id
is read and ignored; the position is matched to a road of the road graph (FUN_00503598: the nearest centre (x, z)
within that road's own +0x18, as it stands after the entries before; -1 = none) and the shape
is stored on that road (FUN_00504430 with a, b, road, position, direction: centre +0x08 / +0x0C, unit direction
+0x10 / +0x14, a +0x18, b +0x1C). Ported 2026-12-22 (`RoadGraph::apply_overrides`). These are the intersection footprints
of the road graph (roadgraph.md).

## Open

Consumers: the career flow that picks races by purpose and career order, the Hookman encounters. The
intersection shapes are the opponents' route waypoints at intersections (opponent-ai.md, "Intersection").

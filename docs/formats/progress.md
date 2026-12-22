# Career progress data (`tune/progress/`)

Files: `<city>.progress` (4), `flow.progress`, `tasks.progress`, `raceselect.progress`, `dynamicdifficulty.progress`,
`vehilcesetup.progress`, `autocross.mediator`, `checkpoint.mediator`, `hookmen.mediator`, `definitions.rewards`,
`definitions.rubberbanding`, `tune.conditions`, `tune.fillerraces`, `tune.knowledgebase`, `tune.racesetup`,
`tune.rewards`, `tune.sidequests`, `unlockingrules.csv`, and `taskdata/` (task scripts: 47 `movie.*` unlock
announcements, `careerstart`, `cruiseingivencity`, `movieinnewcity`, `tournament` / `tokyotournament`, …).

## `tune.conditions`: time of day and weather in cruise

A tune object (`conditions`, vtable 0x633E30, constructor FUN_004C12B0: object name `tune`, folder
`tune/progress`, so `tune/progress/tune.conditions`, loaded by FUN_0055F3D8) owned by the career (+0x28 of DAT_00619E00 + 0x10). Fields
(FUN_004C17A8), one 0x18-byte record per time of day `t` in the order `dawn`, `midnight`, `dusk` (indices 0, 1, 2),
at +0x0C + t × 0x18:

| Field | Type | Offset | Default |
|---|---|---|---|
| `TODDef_MinDuration_<t>` | f32 | +0x00 | 1 |
| `TODDef_MaxDuration_<t>` | f32 | +0x04 | 2 |
| `TODDef_NextTOD_<t>` | u8 | +0x08 | 1 |
| `TODDef_<t>_<w>_Probability` for w = clear, cloudy, rainy | f32 × 3 | +0x0C | 0.1 each |

Shipped: dawn 1–2.1 events → dusk (2); midnight 4.75–7.375 → dawn (0); dusk 1–2.1 → midnight (1); weather
probabilities about 0.1 each.

Saved state (career save, FUN_004C13C8 / FUN_004C1458): `TimeOfDay` +0x54 (start 1 = midnight), `Weather` +0x58
(start 0 = clear), `TODTimeSpend` u8 +0x5C (0), `TODTimeAllocated` u8 +0x5D (3), `AdvanceTriggered` bool +0x5E (0)
(reset FUN_004C13A8).

**Advance**: FUN_004C14E8 sets `AdvanceTriggered`; the career event handler FUN_004A8948 does so for event 1 (after
incrementing its event counter +0xE0). When cruise starts in a city (FUN_004C0270), FUN_004C14F8 applies a
pending advance:

1. `TODTimeSpend += 1`; when it reaches `TODTimeAllocated`: `TimeOfDay = NextTOD[TimeOfDay]`, then
   `TODTimeAllocated = (u8)(r × (Max - Min) + Min)` for the new time of day, drawn again while it is 0, and
   `TODTimeSpend = 0`. r = ((seed >> 16) & 0x7FFF) / 32768 from an MSVC LCG (× 0x343FD + 0x269EC3) whose seed
   lives at owner + 0xAE4.
2. Weather: with p1, p2 the cloudy and rainy probabilities of the (new) time of day and p0 = 1 - p1 - p2 (the file's
   clear value is not used), draw r and pick the first w whose cumulative sum exceeds r. Rainy becomes clear when
   career flag 0x14 is not set (FUN_004D4980; rain not unlocked yet) or the previous weather was rainy; cloudy
   stays cloudy only when flag 0x15 is set (FUN_004D49A8), else clear.
3. `AdvanceTriggered = 0`.

The race info for the cruise then takes this time of day and weather (FUN_004C0270 → +0x04 / +0x08).

Details (FUN_004C14F8, traced 2026-12-07): the allocation is a byte, `(u8)(u32)(r · (Max − Min) + Min)`; the weather
loop adds (1 − cloudy − rainy), cloudy, rainy until the sum exceeds r (so with all three summing to 1 the last is
taken when nothing exceeds); rainy without `RAINY_C` unlocked, or after rainy, becomes clear; a cloudy draw becomes
`CLOUDY_C`'s unlock (1 / 0). The unlocker asked is the knowledge base's +0x0C. Ported: `career::Conditions`.

## `unlockingrules.csv` (FUN_004D3FC8 → FUN_004D7158)

Read with the generic CSV reader (FUN_0055EC78): the first 23 lines are skipped (the file's comment block, which
is why it warns not to change the number of comment lines), at most 512 rows (0x200), at most 10 conditions per
row. Per row: column 0 = reward item type, column 1 = reward id; rows with an empty type or id are skipped. The
pair is converted by the unlocker's vt+0x10 into (type, id) and appended (16-byte entries at +0x04..+0x0C); then
condition pairs from columns 2/3, 4/5, … are counted up to the first empty type (at most 10) and each converted by
vt+0x14 into an 8-byte (type, id) array. The rules are then sorted (FUN_005E4150 / FUN_005E4538) and FUN_004D5378
runs. Type names (case-insensitive) map to numbers through two tables:

- conditions (0x619E38, converter vt+0x14 = FUN_004D4CB0): 0 `GENERIC`, 1 `R`, 2 `H`, 3 `C`, 4 `IR`, 5 `VP`,
  6 `VAI`, 7 `CO_MIN`, 8 `CPC_MIN`, 9 `SQ`, 10 `LOGO`, 11 `FILLER`, 12 `TCPC_MIN`; other names are task types;
- rewards (0x619E70, converter vt+0x10 = FUN_004D49D0): 0 `GENERIC`, 1 `VP`, 2 `VP_ARCADE`, 3 `VAI`, 4 `H`, 5 `C`,
  6 `RACE_C`, 7 `MONEY`, 8 `SQ`, 9 `PERF`, 10 `VISUAL`, 11 `ZONEAGROROAR` (one name; the file uses it as such,
  7 rows), 12 `NITRO`, 13 `SST`, 14 `BO`, 15 `2WD`, 16 `IAC`, 17 `AI_NITRO`, 18 `AI_SST`, 19 `AI_BO`,
  20 `RAINY_C`, 21 `CLOUDY_C`; other names are task types.

**Evaluation**: `IsUnlocked(type, id, default)` (FUN_004D7500) finds the reward's rows in the sorted list; with
none it returns `default`. Otherwise the rows are tried in order and the first satisfied row unlocks the reward
(rows are alternatives, OR). A row is satisfied when all its conditions hold (FUN_004D7608, vt+0x20: AND over
vt+0x18 = FUN_004D50A8 per condition). The cruise weather roll asks for rewards 20 (`RAINY_C`) and 21
(`CLOUDY_C`) with id 0 (FUN_004D4980 / FUN_004D49A8), so rain and cloud follow their rows in this file.
Condition tests (FUN_004D50A8, by condition type): `GENERIC` → generic rule FUN_004D4238; `R` and `IR` →
always true; `H` → the hookman is beaten (FUN_004C8D78), else false when the race number is 99 or the hookman is
unknown, else hookman progress (+0x0C) ≥ race number; `C` → FUN_004D42E8; `VP` → FUN_004D4548; `VAI` →
FUN_004D4678; `CO_MIN` → career order (career +0xABD) ≥ id; `CPC_MIN` → (int) career percentage
(DAT_00619E00 + 0x58) ≥ id; `SQ` → with no race count the side quest is unlocked (FUN_004D4310), else races beaten
(FUN_004D1160) ≥ count; `LOGO` → R* logos collected (FUN_004C9550) ≥ id; `FILLER` → filler races beaten in the
city (FUN_004C89B8) ≥ count; `TCPC_MIN` → (int) Tokyo percentage (DAT_00619E00 + 0x5C) ≥ id; any other type is a
task, true when that task (type, instance) is retired (FUN_004D3AD0 / FUN_004D3C38).
FUN_004D5378 also indexes every `CO_MIN` condition (rule index, id) into a sorted list at +0x18.

**Id converters** (traced 2026-12-07). Rewards (FUN_004D49D0, jump table 0x66D2B0; a 0 result drops the row):
`GENERIC` → the registered rule's id (FUN_004D5618, strcmp; 999999999 = not registered → dropped); `VP` /
`VP_ARCADE` / `VAI` → the vehicle index in `vehicle.lst` order (FUN_004B2A90, −1 kept); `H` → the hookman (FUN_004B96A0:
the first city record whose hookman list has the name) packed `city << 24 | hookman << 8 | 99` (FUN_004D52E0; unknown
→ dropped); `C` → the city record (FUN_004B9320 over `sd`, `atlanta`, `detroit`, `tokyo`, `nocity`; an unknown name
hangs); `RACE_C` → `city << 16 | race` (FUN_004B9548, unknown → dropped); `MONEY` → the `MoneyRewards` set index
(FUN_004CEC20, strcmp, −1 kept); `SQ` and `ZONEAGROROAR` → the vehicle class (FUN_004B29B0, unknown → dropped);
`PERF` / `VISUAL` → the id's two words (strtok " 	
") as `group << 16 | atoi(level)` (groups `a`..`d`,
FUN_004B2A20; a missing word or unknown group → 99); 12..21 → 0. Conditions (FUN_004D4CB0, jump table 0x66D310;
nothing drops): `GENERIC` → the registered id, or 0 when not registered; `R` / `IR` → `city << 16 | race` (0 when
unknown); `H` → `"name [n]"` as `city << 24 | hookman << 8 | n` (n default 99; an unknown hookman → 0); `C` → the
city; `VP` / `VAI` → the vehicle index; `CO_MIN`, `CPC_MIN`, `LOGO`, `TCPC_MIN` → atoi; `SQ` → `"class [n]"` as
`class << 16 | n` (n default 0; unknown class → 0); `FILLER` → `"city n"` as `city << 16 | n`. Any other type name is
a task type (the registry's 12 classes, registered by FUN_004A6E68 in the order `CareerStart`, `CruiseInGivenCity`,
`Tournament`, `TokyoTournament`, `Movie`, `MovieNitrous`, `MovieHydraulics`, `MovieMotorcycle`, `MovieFirstUnordered`,
`MovieFirstOrdered`, `MovieInNewCity`, `GoToGarage`) with the `tasks.progress` instance as id (FUN_004D3A10 /
FUN_004D3A30); a reward of an unknown type is dropped, a condition becomes (`GENERIC`, 0).

**Generic rules**: FUN_004D4158 registers a name with the next id (+0x3C) in two sorted lists (+0x24 by name, +0x30 by
id). The game start (0x1A1438) builds the career first (FUN_004BF538 → FUN_004BF5A0 → FUN_004CE000 → FUN_004CF338:
`definitions.rewards`, each `IndividualRewards` item's `UnlockingId` at 0x4CFA30), then registers `TokyoRacesComplete`
(FUN_004D4138), then reads this file (FUN_004D3FC8). So the 138 item ids come first, in file order, then
`TokyoRacesComplete`; every `GENERIC` name in the shipped file is among them.

**Profile values the tests read** (the knowledge base, career +0x0C): `H` reads the beaten flags +0xA94 (city · 10 +
hookman; the reset FUN_004C8E30 clears the first four cities') and the progress list +0xA88 (16-byte entries: city
+0x00, hookman s16 +0x04, races beaten s8 +0x0C; FUN_004C8AC0 finds one, the reset empties it); `CO_MIN` the career
order +0xABD, which the reset sets to the first entry of the career-order list +0x14 (FUN_004C8EE0: (order, city,
race) for every race of cities 0..3, sorted by order; +0x18 the count, +0x1C the last index whose order is ≤ 200):
the lowest `.loc` CareerOrder, 1 in the shipped data; `LOGO` the bit set +0xAD4 (FUN_004C9550 with −1 counts all
four words); `FILLER` the s32 array +0xA74. A task condition holds when FUN_004D3C38 finds the type in the registry's
list +0x68 or the instance's object (list +0x5C, 12-byte (type, instance, object) entries) reports itself retired
(vt+0x3C).

With these rules a fresh profile (career order 1) has every ability (`NITRO`, `SST`, `BO`, `2WD`, `IAC`: `CO_MIN 1`)
and, with no rows, `AI_SST` and `AI_BO`; `AI_NITRO` waits for the `CareerStart` task. Ported: `mc3_assets::unlock`
(the rows), `career::Unlocker` / `Tables` / `Profile` (converters, `IsUnlocked`, the condition tests),
`career::player_locks` / `ai_locks` (FUN_002DF9A0), loaded at game start with a fresh profile.

Rows by reward type in the shipped file: 141 GENERIC, 94 VP, 77 RACE_C, 53 Movie, 30 H, 11 TokyoTournament,
11 PERF, 11 MONEY, 8 Tournament, 8 SQ, 7 ZONEAGROROAR, 6 VAI, 4 VISUAL, … one each of RAINY_C and CLOUDY_C.
Conditions: 142 H, 124 CO_MIN, 91 SQ, 60 Tournament, 40 TokyoTournament, 20 C, 13 Movie, 12 FILLER, …

## Prize money (`rewards`, FUN_004CE000.. / FUN_004CF338)

Each offered race (the knowledge base's lists +0xA58, 0x4C-byte entries, and +0xA64, 0x50 bytes; FUN_004CE620 walks
both) gets its prize once (+0x28 < 0 = not set yet; FUN_004CE6F8):

1. Base (FUN_004CE7C8): the last `MoneyRewards` set whose `MONEY` reward is unlocked (FUN_004CEBB0, from the last
   set down, FUN_004D46A8 = `IsUnlocked(7, set, 1)`; none → 100000). Its (low, high) at the profile's career order
   (FUN_004CEA50: lower_bound on the rows' order, linear between the row below and the row found; the first row's
   values below it, the last row's above). The range d = high − low widens by `DefaultRangeModifier` (x, y), or
   `OneShotRangeModifier` for a one-shot race (entry +0x24 bit 2): low + d · x, high + d · y; the low end is the
   smaller (min.s). Then r from the knowledge base's seed +0xAE4 (the MSVC LCG) and the prize r · (high − low) + low,
   rounded.
2. Reductions when FUN_004C9D40 holds (entry +0x06 bit 7 set — no side-quest class —, +0x05 = −1 — no hookman — and
   the u16 +0x1E is 0): × (1 − (1 − `ReductionPer100COLower`) · (profile order − race order) / 200) (FUN_004CF2C0; the
   race order is entry +0x25, or the profile's when −1) × max(1 − (1 − `ReductionForHalvedDifficulty`) · (1 −
   difficulty +0x2C) / 0.1, `ReductionCapForLowerDifficulty`) (FUN_004CF2F8; the constant is 0x3DCCCCD0), rounded.

Rounding (FUN_004CE970): the `Rounding` rows (amount, step) by lower_bound on the amount: an exact row start takes
its step, a value inside a range the step of the row before (the first row's below it, the last row's past it); the
value goes to the nearer multiple, ties up. At the race's end FUN_004CED58 (career only, DAT_00619B00 = 2) pays the
current entry's prize by rank (FUN_004CE920: rank 1 all of it, the last rank nothing, else ×
`MoneyMultiplierForRank_<rank>`, rounded) into the rewards object +0xAC (non-zero sets DAT_00619E00 +0x20) and keeps
the rank at +0x15C (ported, `Career::pay_race`; race.md "Race-over states"). The title +0xB0 (FUN_004CEE10, 85
bytes): outside a side quest (record +0x06 bit 7) the race's `CM_<name>` string without a hookman; with one,
`RewardsBeatHookTitle` (`You Beat %s!`, the hookman's name +0x2C) when the place is 1 and the hookman's `NumRaces`
(city +0x34 record byte 0) ≤ its open record's races beaten (+0x0C) + 1, else `RewardsHookRaceTitle` (name,
beaten + 1, races); in a side quest of class k `RewardsSideQuestTitle` (`SQ_<class>`, the class's beaten counts
FUN_004D1160 + 1, the `RacesTotal` over the first three cities FUN_004D1120). Ported: `career::Rewards` (`base`,
`race_prize`, `for_rank`, `round`).

## `tune.sidequests` (fields FUN_004D1418)

`SideQuests` tune. For the first three cities of the city table and the seven vehicle classes (`culture`, `suv`,
`performance`, `luxury`, `muscle`, `chopper`, `sportbike`; table 0x619A40): `RacesTotal_<city>_<class>` u8 at
+0x0C + city × 0x0E + class × 2 and `RacesAtATime_<city>_<class>` u8 at +0x0D + …; then per class
`COAtBegin_<class>` u8 +0x67 + class × 2 and `COAtEnd_<class>` u8 +0x68 + class × 2 (career-order range).

## Task scripts (`tune/progress/taskdata/<type>.<instance>`)

Loaded per task by FUN_004D17C0: folder `tune/progress/taskdata`, the file named after the task's type and instance;
the reader expects the header token `<Type>.<Instance>` (format `"%s.%s"`), then `{`, the class's body reader
(vt+0x48), then `}`. Optional keys are taken when present (FUN_00434160); `;` starts a comment.

Shared blocks:
- `MovieRaceSequence { NumItems n` then n × (`Movie <path>` | `Race <race name>`) `}` (FUN_004AC9A0).
- `Opponents { NumItems n` then n × `Opponent { Name <string-table key> }` `}` (FUN_004A9DB8; count u8 +0x44,
  0x0C-byte entries +0x48).
- `Points {` integers until `}` (FUN_004A9F40, from +0x4C).
- `Racers { NumItems n` then `Racer { [Name] [VehicleType] [CarConfig] }` … `}` (FUN_004AD368, 0x0C-byte entries).

Body readers:
- **Tournament** (FUN_004A9A40): `NameShort` → +0x20, `[NameLong]` → +0x24 (default the short name),
  `Description` → +0x28, `[Image]` → +0x30, `[AudioAnnounce]` → +0x2C, `[Prize]` → +0x34 (default 0),
  `[Reward]` → +0x3C, `[Reward2]` → +0x40, `[PerformanceGroup]` → +0xF8 (FUN_004B2A20; unknown = 4),
  `[VehicleClass]` → +0xFC (FUN_004B29B0; unknown = 11), `Opponents`, `MovieRaceSequence` (+0x10),
  `[EndingMovieIfLost]` → +0x74, `[EndingMovieIfWon]` → +0x70, `Points`.
- **CareerStart** (FUN_004AB828): `MovieRaceSequence` (+0x14), `[NumOpponents]` → +0x10, then when the sequence read
  succeeded `[Racers]` (+0x20).
- **Movie** and five subclasses (FUN_004AC058, shared by six vtables): `MovieRaceSequence` (+0x10),
  `[AnnounceTutorial]` → +0x1C = 1, `[PlayBeforeGarage]` → +0x1D = 1, `[Mode Tokyo | Career]` → +0x20 = 0 / 1
  (default 2; another word hangs the game).
- **CruiseInGivenCity** (FUN_004AB9E8): `City <name>` → +0x10 (city index, FUN_004B9320).

Files on the disc: 47 `movie.*` (unlock announcements, tutorials, side-quest open/end, `100percentcareer`,
`100percenttokyo`), `moviefirstordered`, `moviefirstunordered`, `moviehydraulics`, `moviemotorcycle`,
`movienitrous`, `movieinnewcity` ×2, `careerstart`, `cruiseingivencity` ×2, `tournament` ×8 and
`tokyotournament` ×11 (the Tokyo clubs and class tournaments).

`tokyotournament.*` files use the Tournament keys, and FUN_004A9A40 is the only code that reads them
(`NameShort`, `PerformanceGroup`, `Points` are referenced nowhere else), so both task types go through it.

## Tournament task (vtable 0x6338E8, constructor FUN_004A7008; ported, `tasks`)

The `Tournament` and `TokyoTournament` tasks share one class. Methods: vt+0x14 FUN_004A7380 (open: the sequence's
races registered with the knowledge base), vt+0x1C FUN_004A7400 (activate: in cruise, a start marker at the first
race's start when the player's car matches `PerformanceGroup` / `VehicleClass` (4 / 11 = any); in the race, +0x45 =
the racers past the player's, the opponents' names on their racers, their counted flags cleared), vt+0x24
FUN_004A7B60 (update), vt+0x28 FUN_004A84D0 (draw the marker), vt+0x2C FUN_004A87E8 (next step), vt+0x30
FUN_004A8948 (events), vt+0x38 FUN_004A8AC0 (movie done), vt+0x40 / +0x44 FUN_004A8BD8 / FUN_004A8C50 (profile
load / save: `HasBeenAnnounced`, `AlreadyWon`), vt+0x48 FUN_004A9A40 (the script body).

- **Sequence.** +0xE0 indexes `MovieRaceSequence`. FUN_004A8E60 steps past `Tutorial/Ttourna` while the knowledge
  base's +0xC90 is set and `Tutorial/Tautocro` while +0xC8F is (strcmp); FUN_004A8AC0 sets the flag of the movie
  just shown, steps on and skips again. FUN_004A8D70 resets: the index to the first race, the player's points +0xDC
  and flag +0xD9, the prize-paid flag +0x38, every opponent's points and flag; FUN_004A8D30 reopens the races
  (FUN_004A9348), resets, sets the index to 0, skips, and clears the started flag +0xE4.
- **Scoring.** `Points[n]` is the score for place n + 1. During the race (FUN_004A9420, from vt+0x24) each racer
  that has finished (racer +0) scores for its place (+0x10) once. When the race is over (FUN_004A9570) a player not
  yet counted takes the next place to give (FUN_004A96C0: 1 + the racers counted) and each opponent not counted
  scores `Points[p + (p < q) − 1]` for its race position p, q being the player's position, or 1 when the player
  had finished: an unfinished opponent ahead of an unfinished player scores one place lower.
- **Result.** FUN_004A97B0(strict) tests the index past (or at) the last race. Won (FUN_004A9710): past the last
  race and no opponent with more points (a tie is the player's). The standing (FUN_004A9828) is 1 + the opponents
  with more points. With `Prize` > 0, once past the last race, FUN_004A9908 pays FUN_004CE920(Prize, standing,
  racers + 1) (`Rewards::for_rank`) truncated into the money +0xAC0, records `k$CE` (mode 0, the amount) and keeps
  it for the results screen (FUN_004CF0C8 / D8 / A0). The results screen also records `kTOU` (mode 2: the count of
  done `Tournament` plus `TokyoTournament` tasks, FUN_004D3E08).
- **Next step** (FUN_004A87E8). Inactive or not started: reset. After a race (the entry before the index), the
  rest is scored and the race's record reopened (FUN_004A9020). A remaining entry is run (a race: FUN_004C03B0 with
  its record and the racer count DAT_00619B14 +0x40 = the opponent count; a movie: FUN_004C0540). Past the end:
  won → `EndingMovieIfWon`, or with none FUN_004A8CC0 (the races closed, the task left and retired, FUN_004D16D0);
  lost → `EndingMovieIfLost`, or with none FUN_004A8DF8 (the task left and reset).
- **Events** (FUN_004A8948, only on the active task): 0 / 1 a step done (index + 1 and the tutorial skip; 1 also
  sets the cruise conditions' trigger, FUN_004C14E8 on knowledge base +0x28); 3 retry (the series reset to its
  first race and that step started, FUN_004AD098: state 4 with the race, or 5 with a movie); 4 quit
  (FUN_004A8DF8); 5 the ending done (the task left; won → retired, else reset); 6 the task left and reset; 2 and
  any other number hang the game.
- **In the cruise** (traced 2026-12-14; ported, `TaskMgr::activate_cruise` / `cruise_update` / `cruise_labels`).
  The task manager's fan-outs reach every running task: FUN_004D3458 (vt+0x1C) at a game state's build in career
  (0x1AA15C, before the audio set-up at 0x1AA268), FUN_004D34B0 (vt+0x20) at its teardown, FUN_004D3508 (vt+0x24)
  from the race update FUN_003DE5C8 and FUN_004D3560 (vt+0x28) from the race's vt+0x48 FUN_003DEA60; each only
  with DAT_00619B00 = 2. Of the other classes only CareerStart has an activation (FUN_004AB348).
  - Activate FUN_004A7400 without flow control (+0x0C) in the cruise (race +0x10 = 1): the first race's name
    (FUN_004ACC48) found in a city's list (FUN_004B9548) keeps its city in +0x86. In the knowledge base's city
    (+0x50), when the player's vehicle record (DAT_006E0170 + type · 0x1C) matches `PerformanceGroup` (+4) and
    `VehicleClass` (+8), 4 / 11 meaning any, a marker (FUN_003C9670, 0x100 bytes) is made at the race's `.loc`
    start (+0x14..+0x1C) with height +0x30 = 300, +0x34 = race +0x1398, look +0x68 = 11, +0x64 = DAT_007141DC,
    +0x74 = 2, +0x94 = 0, the label style +0x1C (FUN_003EEB58) and +0xE5 cleared. Not yet announced (+0xF4), the
    speech's narrator name +0xE4 becomes `AudioAnnounce` (FUN_001A4578 → FUN_001B88B0), which the speech set-up's
    FUN_001B88B8 then loads as `narrator/<name>` (+0xE0). The map record +0x78 gets the short name, the
    description (copied to +0x100), the image, the start, the city and the two rewards' texts. With flow control
    the activation is the race's (`ContinueTournament`, `TournamentInput`, `TournamentResultsMenu`; ported, `taskmgr.rs`).
  - Deactivate FUN_004A7A70: the marker, the label style, the description copy and the two menus freed.
  - Update FUN_004A7B60's cruise branch: nothing when the knowledge base's city is not +0x86 and either is 3
    (Tokyo). With FUN_003E97A0 clear the map record is added (FUN_0028A570) and, not yet announced: the text
    `TournamentAnnouncement` with the `NameLong` text, after `<city>_colon` and a line break ("%s\n%s") when +0x86
    is not the session's city; +0x108 = the city, +0x10C = the `NameShort` text; FUN_003E6BF8 (splash 28 with the
    map prompt's callback FUN_0027AAF0 on +0x104, hud.md "The indicator"), audio event 0x35, announced. Then, with a marker and FUN_003E97A0 clear,
    the marker steps (FUN_003CA058) and with the headlights held (car +0x13E) a hit (FUN_003DC4A0(300, race
    +0x1394)) starts the series when not started and armed (+0xE5): +0xE4, FUN_004A90C8, the tutorial skip, root
    state 6, FUN_003E7EA8 with `Prepare_For_Tournament`, announced; a hit otherwise does nothing; every other
    update arms it.
  - Draw FUN_004A84D0's cruise branch: with a marker and FUN_003E97A0 clear the marker (FUN_003CB6E8) and its label
    (race.md "World labels"); ported 2026-12-14 (`TaskMgr::cruise_markers`, drawn after the
    cruise's 16 offer markers in look 11, the part stepped in the update, GU-150).
- **In its races** (traced 2026-12-14; ported 2026-12-14, `Career::tournament_race` / `tournament_score` /
  `tournament_standings`, `App::tournament_frame`, GU-151; the pages are `TournamentResultsMenu`, FUN_004AAA58: 4
  columns (rank, name, time `%i:%02i:%02i`, points; FUN_004AAAF8), 15 rows, `tournamentresultsmenu.ui`; rows heading
  across the 4 columns (the cell byte +4 is its column span, FUN_005885E8 / FUN_00589858), blank, headers, blank,
  the racers, blank, `Accept` across the columns; the player's row (+0x450[row]) drawn (1, 0.68, 0, 1) by
  FUN_004AADB8; the standings sort is stable, most points first (FUN_005D1A60).) The racers are the race's vt+0x5C(i): 0 the player, the
  opponents from FUN_004B7138 (the local players) on; racer +0 is its finished flag and +0x10 its place.
  - Activate FUN_004A7400 with flow control: the race flags DAT_00617ADC +0x98 get the label `ContinueTournament`
    (+0), +5 = 0, +7 = 1 (`RestartTournament`), +6 = 1, +8 = 0, +9 = 0; the root's holds +0x56 / +0x57 = 1
    (FUN_004C0820 / FUN_004C0828); the race state DAT_00619DB8 +0x31 = 1 (no results screen in state 7), +0x30 = 1
    (state 8 waits) and +0x32 = FUN_004A97B0(0) (the rewards screen only at the last race); the input `TournamentInput`
    (+0xE8, FUN_004208C8, 0x158 bytes) and `TournamentResultsMenu` (+0xEC, FUN_004AAA58, 0x490 bytes, given the input
    by FUN_00587D58; vt+0x2C, vt+0x30); +0xF0 = 0. +0x45 = the racers past the players (autocross, type 0x15:
    vt+0x60 less them; else FUN_003D9FE0), each named (racer +0x58 vt+0x14) with its opponent's `Name` text; every
    opponent's counted flag and the player's (+0xD9) cleared.
  - Update FUN_004A7B60's race branch (with flow control): FUN_004A9420 each frame (the player once finished scores
    `Points[place − 1]`, each racing opponent likewise). In race state 8 with the pause request +0x21E clear
    (FUN_003DE348) the results menu steps on +0xF0: 0 the pause's `sectionName` = `Tournament`, audio event 10,
    → 1; 1 the menus shown (`highlightOff`, `showMenus`) and, with `menuOn`, FUN_004A9FE8 the page
    `TournamentRaceResults` (rank, name, time (autocross +0x24, else +0x0C), points; the player's row marked,
    `Accept`); 2 FUN_004A9570 (the rest scored) and FUN_004A9908 (the prize), then once (+0xF5) past the last race:
    lost → the pause's +0x21C = 0 and flag +6 = 0; won → with no `EndingMovieIfWon` and the sequence index past
    its count flag +6 = 0 and the label `ContinueTokyoChallenge` (Tokyo) / `ContinueCareer`, else +0x0B = +0x0C = 0
    and `Continue`; +7 = 0, +4 = 0, +0x21C = 1, `kTOU` (FUN_004AA8E8), the percentages (FUN_004C0C80), the flow's
    generation (FUN_004C3D48) and root +0x20; with `menuOn` FUN_004AA330 the page `TournamentResults` (at the last
    race) or `TournamentStandings`, the player and the opponents sorted by points; 3 when the menu is done (vt+0xB0)
    race state 9 (FUN_003EDAD8). FUN_004AA7B0 moves +0xF0 on (to 3 at most) once the menu is neither shown nor
    busy (vt+0xB0 FUN_00587CC8 hidden, vt+0xAC FUN_0033FCA0 moving: states 3 to 6); the list is hidden (vt+0xA8(1), at
    once) only at 3, so the standings replace the results in the open screen. With the pause request set, the menu is paused (`Controller_<n>_Disconnect`, `Disconnected`) until
    FUN_004A7B10 clears it. Both menus' vt+0x6C run every frame.
  - Order in a frame (traced 2026-12-20): the race update FUN_003F32C0 runs FUN_003DE5C8, and in it the tasks' update
    FUN_004D3508, before the live places FUN_003DBD20. In autocross FUN_003F26C8 has just ranked the racer list by
    time, so the player scores by that place, not by the live 1. The task sets the race's racer count to its
    `Opponents` count, which is also autocross's slot count (session +0x40, at most 8): +0x45 never passes +0x44.
  - Draw FUN_004A84D0's race branch: with +0xF0 at 1 or 2 and `menuOn`, FUN_0052F678 and the menu's draw.

## Task manager (FUN_004D18D0, vtable 0x634258; ported, `taskmgr`)

The registry hangs off the knowledge base +0x10. Types (+0x08, 12-byte entries: id, name, factory; ids from 100 in
the game, from 1 in the port) are the twelve classes FUN_004A6E68 registers; instances come from `tasks.progress`
(+0x14, names ↔ ids +0x2C / +0x38). Lists: +0x5C the running tasks (type, instance name, object), +0x68 the retired
ones (type, name), +0x74 the index of the task in flow control (−1 none).

- **Scheduler** (FUN_004D2F38, each root update outside states 1 and 6). The two buffers +0x54 / +0x58 hold a state
  per unique (reward type, id) of the unlocking rules (FUN_004D76A8); they swap and FUN_004D7860 refills the new one
  with `IsUnlocked(type, id, 1)`. Every entry that turned on since the last update, whose type is a task type, whose
  id names an instance, and which is neither retired nor running, is created and started (FUN_004D2E58: the
  factory, pushed, vt+0x14(1)). After a reset or a load both buffers are zero, so every true reward fires once.
- **Task conditions** (FUN_004D3C38): the instance is retired, or running and its vt+0x3C reports it done
  (CareerStart past its last race, GoToGarage requested, a tournament won). FUN_004D3E08 counts them per type.
- **Flow control.** FUN_004D3338: with no controlling task, the first running one whose vt+0x0C is true takes it
  (vt+0x10(1)). FUN_004D3408 gives it up (vt+0x10(0)). The step FUN_004D35B8 runs the controlling task's vt+0x2C,
  then, if it kept control or none had it, vt+0x2C of every task without control. FUN_004D3660 (event, vt+0x30),
  FUN_004D3730 (race picked, vt+0x34) and FUN_004D3808 (movie done, vt+0x38) call the controlling task first, then
  the others. The iterators walk the vector by pointer: a task retiring inside a walk makes it skip the next.
- **Retire** (FUN_004D3050 via FUN_004D16D0): vt+0x18, pushed on the retired list, deleted, the flow index kept on
  its task, root +0x20 = 1.
- **Save / load** (FUN_004D2870 / FUN_004D2528): `FlowCtrlType`, `FlowCtrlName`, `NumRetiredTasks` × (`Type`,
  `Name`), `NumRunningTasks` × (`Type`, `Name`, then the task's vt+0x44 / vt+0x40). A loaded task is created with
  start flag 0; the one named by `FlowCtrl*` gets the flow index. With the old-save flag: `CareerStart` retired adds
  `MovieFirstOrdered OrderedTutorial` retired, `Movie CareerIntro` retired adds `Movie CustomizationTutorial`.

Classes (factories from FUN_004A6E68; the base FUN_004D16A8 has +4 type name, +8 instance name, +0xC `HasFlowCtrl`,
saved by FUN_004D1760 / FUN_004D1790; its slots are no-ops returning 0):

- **CareerStart** (0x28 bytes, vtable 0x633A10; script read in the constructor). Wants control outside Tokyo with a
  sequence; taking it holds the root (+0x57). Start: each race put aside (FUN_004C8080, purpose 4, the task's
  type and instance), the rewards walk (FUN_004CE620), then with `NumOpponents` the first race's opponents: their
  count, every sequence race's career order (FUN_004ACFE8), each racer's vehicle and config name, the third
  opponent byte from the vehicle's AI career-order range in percent (FUN_004D67C0) when the racers cover the
  opponents, `OpponentConfigsSet`, copied to the other races (FUN_004ACDA8), and the mediator's setup. Step: in
  Tokyo control is given up; in states 3..5 the entry runs (a race reopened if put aside, FUN_004C03B0, its career
  order set, the racer count `NumOpponents`; a movie FUN_004C0540); state 7 the garage, 1 the city menu. Event 0
  and movie done advance (FUN_004AB788): past the end the city is cruised, `AnnounceRace` set, control given up and
  the task retired. Saved: `PosInMovieRaceSequence`, `NumRaces` × `UniqueId`.
- **CruiseInGivenCity** (0x14, vtable 0x633A60; `City` read in the constructor). Always wants control; its step
  cruises the city (FUN_004C0270), gives control up and retires.
- **Movie** (0x30, vtable 0x633CE0; script read at the start). Wants control (FUN_004ABCB0) outside state 5, in
  state 7 only with `PlayBeforeGarage`, with a sequence, in its mode (2 any, 1 outside Tokyo, 0 Tokyo). Taking
  control holds the root and keeps its state, city (state 3) and uid (state 4). Step: in Tokyo-mode city the city is
  made current first (`MovieInNewCity`); the mode matching, the movie runs (an entry that is not a movie hangs);
  otherwise control is given up. Movie done: past the last entry the kept state comes back (4 with the uid, 3 with
  the city, 7; another hangs), `AnnounceTutorial` sets `AnnounceRace`, control given up, retired. A loaded movie
  gives up control. Subclasses replace vt+0x0C: `MovieNitrous` (the car has nitrous, or a grouped vehicle type that
  is not a motorcycle), `MovieHydraulics` (hydraulics), `MovieMotorcycle` (a motorcycle class 5, 6, 7, 10), each
  with a sequence; `MovieFirstUnordered` (the base test and the current race of type 4..6), `MovieFirstOrdered` (the
  base test, and in Tokyo a race of type 7, 8, 9, 19, 21, 22), `MovieInNewCity` (0x34: the root's city is its
  `City`).
- **GoToGarage** (0x14, vtable 0x633AB0). Always wants control. Step with control: when the player owns a car
  (DAT_006E08FC, the garage's car count) and the garage was asked for, control given up and retired; else the
  garage (state 7) and `GarageRequested`. Event 5 gives control up and clears the request. vt+0x3C is the request.
- **Tournament** (above): vt+0x0C the started flag +0xE4; vt+0x10 the base; vt+0x3C won (FUN_004A9710). Start puts
  the races aside (purpose 4) with no prize (FUN_004A9870); FUN_004A9020 puts a race back, FUN_004A9348 all of
  them; won with no ending movie, FUN_004A8CC0 runs every race out as lost (FUN_004A9270 → FUN_004C8498).

The root (DAT_00619E00, FUN_004BF5A0): +0x2C state, +0x30 city (FUN_004C0940 clears the uid on a change), +0x34
uid (FUN_004C0960: the city from its record, 5 for none), +0x36 movie name, +0x56 / +0x57 holds. The update
FUN_004BFB88: state 0 cruises the current city (FUN_004C0830; city 5 → DAT_0066C5C8, 0, a constant), outside
states 1 and 6 the scheduler and the flow take run, the state's request is made again unless held (1 city menu
FUN_004C0200, 3 cruise FUN_004C0270, 4 race FUN_004C03B0, 5 movie FUN_004C0540, 6 the flow take, 7 garage
FUN_004C05C8), the tasks step, and a change of control runs the update again.

## Career root (DAT_00619E00, FUN_004BF5A0; ported, `career_root`)

The root owns the knowledge base +0x0C (which owns the unlocker +0x0C and the task manager +0x10), the flow +0x10
(dynamic difficulty +0x1C, side quests +0x20, fillers +0x24, conditions +0x28), the prize money +0x14 and the race
mediator +0x18.

- **Reset** (FUN_004BF768, a new career): +0x20 / +0x24 cleared, the state cleared (FUN_004C0898), the knowledge
  base reset (FUN_004C6538, which also resets the unlocker FUN_004D4130 and the task manager FUN_004D2460), the flow
  reset (FUN_004C3C60, with the conditions' FUN_004C13A8), the percentages +0x58..+0x60 zeroed, `kCAR` recorded,
  and `kWIN`, `k2ND`, `k3RD`, `kTRS`, `k$CE`, `kTOU`, `k%AG`, `k%AF`, `k%AE` seeded (mode 4).
- **Leaving for a front end** (FUN_004C00D0): the state kept in +0x24, then cleared (FUN_004C08D8).
- **Events** (FUN_004BFD60, career mode only): the event is kept in +0x28. After a race, the first event adds the
  race's score object's value (root +0x1C, set by FUN_004C01F8 from the race session; vt+0x38 after FUN_004CA9B8
  gives it the event) to the current race's `RetryScore` (FUN_004C24D8). 5 → state 1, 6 → state 7; after a race
  1..3 → state 4 with the current race, 0 / 4 → state 3 in the current city, the career changed; after a cruise
  nothing; another state hangs. Then the task manager's event; after a race with event 0 the race is booked
  (FUN_004C06B8) and the flow generates (FUN_004C3D48) unless +0x56 holds, and the conditions' advance is triggered;
  the percentages are recomputed and `k%AG` / `k%AF` / `k%AE` (mode 2), `kCAR` and `kSKL` recorded.
- **Race booked** (FUN_004C06B8): a hookman's race counts on its progress entry and beats the hookman at its race
  count (FUN_004C8B18); a side-quest race is won (FUN_004D1010), a filler adds to its city's filler wins
  (FUN_004C35F0); the record goes to the history as won (FUN_004C8478); a side quest's class's offered races lose
  their setup (FUN_004D12F8).
- **Race picked** (FUN_004C0010): state 4 with the uid, the career changed, the task manager's vt+0x34 fan-out (no
  class implements it), `kCAR` / `kSKL`. **Movie over** (FUN_004C0078): the current city, state 3, the task
  manager's movie-done fan-out.
- **Cruise entry** (FUN_004C0270) past the state: at the first career order, or in Tokyo with no Tokyo progress, the
  flow generates; the fillers follow the player's car (FUN_004C3438); the rewards walk (FUN_004CE620); the race
  set-up block DAT_00619B14 (city, mode 4, racers 8; G-04); the conditions advance (FUN_004C14F8). **Race entry**
  (FUN_004C03B0) past the state: the dynamic difficulty's setup when the record has none (FUN_004C1A38), the
  mediator's setup (FUN_004C05E8), the race set-up block and the conditions' advance, the autocross slots
  (FUN_004CD2B0).
- **Percentages** (FUN_004C0C80). Career (FUN_004C0CF0): done = the first three cities' hookmen's races (all of a
  beaten hookman's, else those won so far) + side-quest races won + 2 × retired `Tournament`s + 1 with `CareerStart`
  done; total = all those hookman races + side-quest races + 2 × `Tournament` instances + 1. Tokyo (FUN_004C0F90):
  min(Tokyo filler wins, `NumTokyoRaces`) + 2 × retired `TokyoTournament`s over `NumTokyoRaces` + 2 × instances.
  +0x60 is the two combined. +0x58 / +0x5C are what the unlocker's percentage conditions read.
- **Race set-ups the tasks ask for** (`Effect::SetupRaces`): CareerStart (FUN_004AB0C8's part) and the
  tournaments set the mediator to always a starter (2), arcade, no cops (1) and the forced opponent count; CareerStart
  takes the racers as presets when fewer than the opponents, else the upgrades (FUN_004D67C0), then marks the configs
  set; a tournament counts its opponents like any race (+0x44) and sets the side-quest class. Then the opponents are
  copied to every race of the sequence and each race's basis is set up (FUN_004CCC58).
- **Teardown** (FUN_001A9780, the game state torn down after a movie or race): the state cleared (FUN_004C0898),
  which also releases the holds a movie task's own release keeps. It runs for every game state torn down (the app's
  reloads FUN_001A6798 (LoadRace) and FUN_001A6050 (the race editor) tear down the states they reload), whatever the mode. Ported: after a movie the root ran, and
  when a load replaces the game (`Career::teardown`).
- **Save** (FUN_004BFB10): the knowledge base (FUN_004C7318, the task manager's FUN_004D2870 at its end), then the
  flow (FUN_004C3CF8: side quests, fillers, conditions); savegame.md has the field order. **Load** (FUN_004BF990):
  the reset, the loads (FUN_004BFAC0 → FUN_004C6A08 / FUN_004C3C98, the stats table cleared and refilled in the saved
  order), the percentages, `kCAR` and `kSKL`. An import of an older save (DAT_006144F4) skips
  `CurrentStrictlyCareerCity` (the career city instead), the previous-race lists (each run race also becomes a
  previous race) and `NumFillerRacesWon`, reads a 0x2C-byte `CruiseStartData` of which the first 0x14 bytes count,
  and gives the task manager its fixups. The open races' `CruiseRaceName` is the race's name in its city's list (the
  index +0x1C as stored: the linkage byte goes in zero-extended, `lbu` before FUN_004C9E40 at 0x4C46B4 / 0x4C46D0,
  the loader stores FUN_004B7AD0's index with `lhu` / `sh` at 0x4CA13C, and FUN_004CC768 compares it with the
  unsigned slot; corrected 2026-12-08, it was taken as sign-extended, which dropped every hookman car whose cruise
  race is at 128 or later). An unknown `TaskName` hangs the
  game's loader (FUN_004D3D98 returns 0); the port loads no task. Saved after a movie task took control, a load gives
  control up (FUN_004ABDE8).

## Race mediator (flow +0x18, FUN_004CCAC0; ported, `mediator`)

`tune.racesetup` (FUN_004CDBD0) holds per flow (0 main, 1 side quest, 2 filler, 3 Tokyo; FUN_004CD810: Tokyo by
city, a filler by FUN_004C9D40, a side quest by +6) a basis at the start and at the end (`<flow>_Start_…` /
`<flow>_End_…`, defaults FUN_004CDD48: cops 0.1, starter 0.1, variety 0.5, types 1..8, high 0.5, opponents 1..8),
`CopsAndRaceStarter`, and `COLimitFor_<n>_AINitros` (the AI nitro level FUN_004CDB58: 0..3 below the first three
limits, else 100). The AI setup +0x70 (FUN_004D57A8, `vehilcesetup.progress`: `MinRatioToBestEval` 0.85) holds the
vehicle selector (FUN_004D7C30): ten attributes (table 0x66D448), all weighted (1, 1, 1), its pick FUN_005E3718 (keep
7, min evaluation 0, the ratio) drawing from DAT_006D5558, the same weighted selection as the flow's selectors.

- **Basis** (FUN_004CCC58): the flow's basis lerped by the career order / 200 (the mediator's +0x74, else the
  record's, else the profile's; Tokyo: by the Tokyo percentage / 100; the byte ranges by the career's integer
  interpolation, `flow::interp`). Cops (record +0x24 bit 0x10) never when +0x78 is 1, the city race lists no cops, or
  the race type is autocross (21) or frenzy (18); else forced on by 2, or drawn against `ProbabilityOfCops` from the
  knowledge base's `Seed` (with a forced starter only under `CopsAndRaceStarter`). A starter (bit 0x08) needs the
  city race's `CutSceneBitMask` to hold the racer count (FUN_004B9AE8); forced by +0x7C = 2, else drawn after the
  opponents against `ProbabilityOfRaceStarter` when the cars left 0x32000 of the budget and either
  `CopsAndRaceStarter` is set or there are no cops. The opponent count and cars follow (FUN_004D5898); when none fit
  with cops, again without them.
- **Memory** (FUN_004D6938): a new car 0x7D000, a repeated one 0x32000; a new bike 0x89800, a repeated one 0x3E800;
  cops as their type when new, 0x32000 repeated. The budget (FUN_004CD870) is 0x2D5000 less 0x32000 with a starter or
  in arcade, 0x96000 per local player, the opponents' cost (FUN_004D6BD0) and the race's non-competitors and (with
  cops) its cops (FUN_004CD958, the city race record's four extra cars +0x28, cops with bit 7).
- **Opponents** (FUN_004D5898): the count shaped towards the maximum by `EmphasizeHighOpponentNumber` (FUN_004D6F28),
  bounded by what fits the budget (FUN_004D6A88; autocross without a budget: 99) and by a forced count; the number of
  different cars shaped by the variety emphasis and bounded by FUN_004D69F0. A hookman's race starts with the
  hookman's car (FUN_004D6100). Cars are picked (FUN_004D61C8) through the selector, set to the race's vehicle demand
  and the order, skipping cars already chosen; the rest of the slots repeat chosen cars that suit the order (within 10
  of their AI range) and the unfixed slots are shuffled (FUN_004D5E38 / FUN_004D6DD8 / FUN_004D5FF0). Each opponent
  without a preset gets a random one of 10 its car's earlier slots do not use (FUN_004D6600), and an upgrade level,
  its car's place in its AI order range in percent (FUN_004D67C0).
- **Set-up block** (FUN_004CD2B0): the city, race and type, the conditions' time and weather (rain: at most five
  opponents), +0x0C / +0x10 0 for autocross else 4, the racer slots (car, config name, upgrade) and their mask, the
  cops mode (0 / 1 / several), the racers (100 unless autocross or no record), the starter and the nitro level.

## Dynamic difficulty (ported, `dyndiff`)

In career the race set-up runs the mediator's vt+0x34 after its tune load: `hookmen` FUN_003F6C10, `checkpoint`
FUN_003F6D60 (the other mediators have none). Both pass a ratio to FUN_003F65B8.

- **The order's difficulty** FUN_004C2258(co): `LowestCareerDifficulty` + (`Highest…` − `Lowest…`) · (co − first) /
  (last − first), the first and last career orders from the knowledge base's order table (+0x14).
- **A race's skill** FUN_004C1F20(record, paced): the record's evaluation (+0x18 vt+0x10) × the retry factor: r =
  min(retries +0x0C, `SkillMultiplierRetryCap` · target +0x08); r < target → (`SkillMultiplierAtZeroRetries` − 1)(1 −
  r/target) + 1, else max(1 − (1 − `SkillMultiplierAtTwiceTheRetries`)(r − target)/target, 0). Paced, with p = +0x14 /
  the city race's +0x20 / (order difficulty · 0.85) below 1, the evaluation is divided by p.
- **The estimate** FUN_004C1BF8: over the history ring (knowledge base +0x55C, 30 × 0x20, oldest at +0x920 + 1,
  count +0x924) the entries with +0x1C set, weighted (1 − cos(π (i + 1)/n)) / 2 (FUN_004C2438; paced when +6 bit 7 is
  set and +5 = 0xFF): e = Σ w·skill / Σ w; no history → −1. Then the open races (+0xA58, 0x4C each) at or past
  their target retries, not aside (+0x1E) and with skill ≤ e add unweighted: the result is min(e, (Σ w·skill + Σ
  s) / (Σ w + n)).
- **The difficulty** FUN_004C2368(flow): base = `SkillMultiplierAtCareerStart` · the order's difficulty; with an
  estimate, a = min(FUN_004C2078: the history count from `SkillFadeInStart` to `…End`, FUN_004C20F0: m + (1 − m) ·
  the same ramp with the career's (`CareerMaxSkillApplicabilityAtStart`, `CareerSkillFadeIn…`, count +0x9A8) or
  Tokyo's (+0xA54) values, 1 for flow 2) and the difficulty is estimate · a + base · (1 − a). FUN_004C21E8 scales the
  estimate by the order's difficulty over itself (1).
- **Hookmen** (FUN_003F6C10): ratio = FUN_004C2368(city = Tokyo) / the order's difficulty. **Checkpoint**
  (FUN_003F6D60): ratio = the current career race's +0x10 / +0x14; the result × +0x14 goes to its +0x18 vt+0x0C once
  (+7 set).
- **FUN_003F65B8**: FUN_003F6628 gives each AI car an upgrade level: r = `SpeedToDifficultyFudgeFactor` · (top speed
  of the car's full-upgrade config − of its base, +0x38 / +0x34 → +0x60 +0x0C) / 150, u0 = FUN_004B1FB0(the vehicle
  entry, the mediator's key) = (key − `AiCORangeStart`) / (`AiCORangeEnd` − start); with r > 0 the level is
  clamp(round((ratio − 1) · 100 / r) + ⌊100 u0⌋, 0, 100) (FUN_004ADD20 on the racer's config) and realises (level −
  ⌊100 u0⌋) · r / 100; f = 1 + the mean. The rest x = ratio − f + 1 goes to FUN_003F68F8: with AI cars, the
  rubber-band scale +0x3C = clamp(((x − 1) k + 1) / 2, `LowestAllowedRubberBanding`, `Highest…`) with k the
  `…IncreaseMapping` for x ≥ 1 else the `…DecreaseMapping`, realising (2·scale − 1)/k + 1. The car values are the car-sim tunes' transmission `High` (car +0x4C → +0x34 / +0x38, the stock / fully
upgraded tunes, → +0x60 → +0x0C, raw mph). Ported (`dyndiff::Mediator::apply` at a career race's load, and for
the hookmen at the career cruise's load with `hookmen.mediator`, `Args::hookman_difficulty`; only the checkpoint
class hands the realised ratio back to the race record).

## Career tunes (F-73)

All `type: a` tunes (tune.md); fields with their registration function and offsets.

- `flow.progress` (`progress`, FUN_004C5388): `MinRatioToBestEval` f32 +0x2C, `HookmanThreshold` f32 +0x30,
  `MaxNumberOfDelayedRaces` s32 +0x34, `RaceDelayedProbability` f32 +0x38, `DelayPriorityBoostForCurrentCity` s32
  +0x3C, `CruiseAndFollowProbability` f32 +0x40, `CruiseAndRaceToStartProbability` f32 +0x44,
  `CareerOrderStopperWindowFactor` f32 +0x78, `TargetNumberForRacesInCOWindow` s32 +0x7C, and
  `HookmenDoneTarget_<city>` f32 per city.
- `vehilcesetup.progress` (FUN_004D6FC8): `MinRatioToBestEval` f32 +0x14.
- `raceselect.progress` (FUN_004CC7B0): `MinimalDistanceBetweenRaceStartPositions` f32 +0x20 (80 m).
- `dynamicdifficulty.progress` (FUN_004C25B8): `HighestCareerDifficulty` f32 +0x10, `LowestCareerDifficulty` f32
  +0x14, `TargetRetriesAtCareerStart` +0x18, `TargetRetriesAtCareerEnd` +0x1C, `SkillMultiplierAtZeroRetries`
  +0x20, `SkillMultiplierAtTwiceTheRetries` +0x24, `SkillMultiplierRetryCap` +0x28 (f32), `SkillFadeInStart`
  +0x2C, `SkillFadeInEnd` +0x30 (s32), `SkillMultiplierAtCareerStart` f32 +0x34,
  `CareerMaxSkillApplicabilityAtStart` f32 +0x38, `CareerSkillFadeInStart` +0x3C, `CareerSkillFadeInEnd` +0x40
  (s32), `TokyoMaxSkillApplicabilityAtStart` f32 +0x44, `TokyoSkillFadeInStart` +0x48, `TokyoSkillFadeInEnd` +0x4C
  (s32).
- `*.mediator` (`mediator`, FUN_003F69F8; `checkpoint.mediator` also FUN_003F7058): `SpeedToDifficultyFudgeFactor`
  +0x10, `RubberBandingDifficultyIncreaseMapping` +0x14, `RubberBandingDifficultyDecreaseMapping` +0x18,
  `LowestAllowedRubberBanding` +0x1C, `HighestAllowedRubberBanding` +0x20, `LowestAheadMultiplier` +0x24,
  `LowestBehindMultiplier` +0x28, `LowestMaxThrottleMultiplier` +0x2C, `FailSafeFadeInStart` +0x30,
  `FailSafeFadeInDuration` +0x34, `FailSafeFadeInStartLowerCap` +0x38 (all f32); checkpoint:
  `MinDistanceAheadForNoPenalty` f32 +0x48.
- `tune.fillerraces` (`FillerRaces`, FUN_004C3648): `OneShotProbability` f32 +0x18; for d in `Easy`, `RatherEasy`,
  `Normal`, `Hard` (table 0x619E08): `<d>_MinRaces` s32 +0x1C + d × 0x0C, `<d>_MinPercentage` f32 +0x20 + …,
  `<d>_RelativeDifficulty` f32 +0x24 + …; the same with a `Tokyo_` prefix at +0x4C / +0x50 / +0x54 + d × 0x0C.
- `tune.racesetup` (`racesetup`, FUN_004CDBD0): for each flow f in `MainFlow`, `SideQuests`, `FillerRaces`,
  `TokyoRaces` (table 0x619E18; 0x34 bytes each): `<f>_CopsAndRaceStarter` bool +0x84 + f × 0x34, then `<f>_Start`
  at +0x88 and `<f>_End` at +0xA0, each (FUN_004CDD90) `_ProbabilityOfCops` f32 +0x00,
  `_ProbabilityOfRaceStarter` f32 +0x04, `_EmphasizeVehicleTypeVariety` f32 +0x08, `_MinVehicleTypes` u8 +0x0C,
  `_MaxVehicleTypes` u8 +0x0D, `_EmphasizeHighOpponentNumber` f32 +0x10, `_MinOpponentNumber` u8 +0x14,
  `_MaxOpponentNumber` u8 +0x15; then `COLimitFor_<n>_AINitros` s32 +0x154 + (n - 1) × 4 for n = 1..4.
- `tune.rewards` (`rewards`, FUN_004CFBF8): `DefaultRangeModifier` vec2 +0x40, `OneShotRangeModifier` vec2 +0x48,
  `ReductionPer100COLower` +0x160, `ReductionForHalvedDifficulty` +0x164, `ReductionCapForLowerDifficulty` +0x168,
  `MoneyMultiplierForRank_<n>` f32 per rank.
- `tune.knowledgebase` (`knowledgebase`, FUN_004C96A8): `MoneyAtCareerStart` s32 +0xAC4 (22000; the profile object's own field, beside the money +0xAC0: the constructor
  FUN_004C5B78 defaults it to 30000, loads this file, and its reset FUN_004C6538 copies it into the money), `NumTokyoRaces`
  s32 +0xC94 (34).

## Block files

- `<city>.progress` (FUN_004C4D20 → FUN_004C4E38): `RacesAvailable { <career order> <count> … }`: each pair
  stored as two bytes (FUN_004C5568) in the city's list (+0x48 + city × 0x0C) and sorted (comparator 0x4C5578).
- `tasks.progress` (FUN_004D2A68 → FUN_004D2B10): `Tasks { <type> <instance> … }`: pairs whose type the task
  registry knows (FUN_004D3980) are added (instance name +0x44 list, lookup tables +0x2C / +0x38 / +0x14, count
  u16 +0x52); unknown types are skipped.
- `definitions.rewards` (folder `tune/progress`, name `definitions`; FUN_004CF338):
  - `MoneyRewards { Set <name> { <career order> <low> <high> … } … }` (FUN_004CF3F8): sets of 16 bytes at +0x0C,
    each a list of 12-byte (s32 career order, f32 low, f32 high) rows.
  - `Rounding { <dollar amount> <round to multiple of> … }`.
  - `IndividualRewards { Item <name> { StringTableId <key> UnlockingId <id> [SubType vehicle | …] … } … }`
    (FUN_004CF848): string key +0x0C, unlocking id +0x10 (registered with the unlocker, FUN_004D4158), subtype
    +0x14 (0 = none, 1 = `vehicle`, then `vehicleparts`, `vehiclepaint`, `vehicleperformance`); a vehicle item
    adds `CashValue` s32 +0x18 and `ConfigFile` +0x1C.
- `definitions.rubberbanding` (FUN_004D01F8 → FUN_004D02A0): up to four flow blocks `<flow> { Set { CareerOrder n
  RubberBand { … } } … }` (flows named in the file: `MainFlow`, `SideQuests`, `FillerRaces`,
  `FollowAndRaceToStart`). In a `RubberBand` every key is optional but they must come in this order:
  `ThrottleLimit`, `MinDist`, `MaxDist`, `MinThrottle`, `BehindMaxThrottle`, `MinSpeed`, `BehindMinDist`,
  `BehindMaxDist`, `AheadDistOffsets { ≤ 8 values }`, `BehindDistOffsets { ≤ 8 values }`,
  `OutsideTrafficThresholdSpeed`, `OutsideTrafficPenalty` (the file's comment block explains each). Each set is a
  0x6C-byte record (career order u8 first; defaults FUN_004D0900; `MinSpeed` read in mph and stored × 0.44704),
  appended per flow and then sorted. The race mediators apply them (opponent-ai.md "Difficulty presets";
  `mc3_assets::rubberbanding`).


## Campaign regression coverage

`career_root::tests::rival_tournament_city_chain` uses the PAL tunes with simulated finishes. It runs the
opening race, Culture 1, Luxury 1 and Chopper 1, then approaches and flashes the SDAutoX marker. Only
the third round retires the task and pays $5,000 for first place. Reopening standings leaves the balance
unchanged. Standings refresh the profile after scoring remaining finishers, including on a loss.

Culture 1 part 2 then opens Atlanta. After a reload the test clears SUV 1, Culture 2, Muscle 2 part 1,
SUV 2 and Muscle 2 part 2, checks Detroit is gated until the last series and enters Detroit after reload.
This covers one route. It does not drive opponents or exercise every alternative unlock rule.
A hidden release run loaded separate test profiles saved at each unlock. Selecting Atlanta or Detroit
in the career menu started `Story/Saponint` or `Story/Svincint` respectively. Skipping the intro reached
free roam in the selected city (Cruise 1 and 2).

On career entry and garage exit the filler selector receives the current slot's vehicle index and stored
performance rating. A slot without an explicit rating keeps the zero fallback.

## Open

The career flow (the knowledge base's race records and flow states, the task scheduler FUN_004D3xxx and the other
task classes' logic) and side quests (X-13).

### First purchase and garage exit

The live career used to keep the slot count captured at Continue. Buying
a Scion updated the profile, but FUN_004ABB10 still saw zero and requested
the garage again. On exit, pass the active car and current slot count from
the same garage snapshot to Career::leave_garage. Refresh the equivalent
of DAT_006E08FC before updating tasks. Keep event 5 for no car or a police
vehicle. The regression test checks the normal progression from an empty
garage through Tutorial/Tordchek into San Diego race 1.

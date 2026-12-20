# Memory-card saves (X-21, started 2026-12-02)

The memory-card manager is a job queue: each request stores a job id and hands a named job to a worker thread.

- **Submit** FUN_001B1358(manager, job id, out id, name, arg, flag, wait): unless `wait` is set and a job is already
  pending (manager +4 ≠ 0), it posts `name` / `arg` to the worker with FUN_00543350(manager +0x2941C, …) and on
  success stores the job id in `*out`. FUN_001B13C8 is the variant that writes the id to manager +4.
- **CreateSavegame** FUN_001AEFA8 (job 0x0B, string 0x639F35): when manager +0x29420 is clear it first runs
  FUN_001AF5F0(manager, 1, 1) and sets manager +4 = 10; otherwise it submits job 0x0B. (It also formats the debug log
  path `c:\MC_Career_log_%s.txt`, 0x639F1E.)
- **SaveCareerData** FUN_001B0068 (job 0x65, string 0x63A2BA): stores three flag bytes at manager +0x29440..+0x29442,
  increments the save counter +0x29424 and submits job 0x65 with the buffer at +0x29454 (out id +0x2943C); without
  its third argument it sets manager +4 = 100.
- Other job names: `GetAllSavegamesOnCard` (0x63A160, used at 0x1AF630), `SaveRaceEditorData` (0x63A5FB). The
  icon file is written as `/%s/icon.sys` (0x640C2B, used at 0x236E6C); the icon itself is psx2icon.md.

**The libmc layer.** FUN_00543350 is `sceMcGetInfo` (IOP RPC 1 through FUN_00549488 on the client 0x6FAF40:
port, slot, type, free, format), FUN_005434D0 `sceMcGetDir` (RPC 0x0D: port, slot, name, mode, max entries, table of
0x40-byte entries), FUN_00543230 `sceMcSync` (waits on semaphore DAT_00621750, returns the last command and its
result DAT_006FC500) and FUN_00542B40 RPC 0x14. So "submitting" a job is only a card query whose result the
manager's state machine picks up; the save code (0x1A0000..0x1B2000) calls no libmc open / read / write, so the
files are written elsewhere (not found yet). Other `mc0:` users: FUN_001F7380 (the network configuration loader,
string 0x63E634) and 0x371A58; FUN_004B67A0 reads the boot path's region letter (SLU → 0, SLE → 2, SLP → 3,
DAT_00619AF4); the product code `SLES-53717` is at 0x669FD8.

**The card module** (0x236E20.., strings 0x640BC0..): it loads the IOP modules `mcman` / `mcserv`, names the
slots "Memory Card Slot 1 / 2", and addresses files as `%d:%d:/%s/` (port, slot, directory) with `/%s/%s`. A save
directory holds `icon.sys` (magic `PS2D`) and the icon `%s.ico`, made from `psx2icon` `.psi` (psx2icon.md); `/*`
lists a card. FUN_00236E20 is one step of its state machine (DAT_00615A48): 0x82 → 0x83 formats `/<dir>/icon.sys`
into 0x70F850 and checks it with FUN_002376A8; if absent (result ≠ 1) 0x84 checks `/<dir>` (0x640C38); the outcome
goes to DAT_0070F840 (1 found, −999 / other errors). The directory name comes from PTR_DAT_00615A4C, set by FUN_00235778
(callers: the GetDir entry's name +0x20, 0x1AFE38; the manager's name buffer +0x293E0, 0x1B03C8; and FUN_001AFF48,
which copies a name there with `%s`). **Save directory names** (FUN_001AFF90, 0x63A2B3 `%s%s%s`): the region
prefix (FUN_004B69C0 on DAT_00619AF4: `BA` US, `BE` Europe, `BI` Japan) + the product code (FUN_004B6830:
`SLUS-21355`, `SLES-53717`, `SLPM-21029`) + a run-time name (DAT_006E0680, the same string the career log path uses;
the profile name, not traced), at most 32 characters: e.g. `BESLES-53717<name>` on this PAL disc. The front end also
sets the fixed name `startsaving` (0x654CAA, 0x34FF34).

**Files and writes (traced 2026-12-02).** The card module's file path FUN_00237498(index) is `/<dir>/` + the
directory name again for index 0, or `file` + two digits for index n (e.g. `file01`). Reads and writes go through
libmc RPCs: 1 GetInfo (0x543350), 3 Close (0x542D68), 6 Write (0x5430B8), 0x0D GetDir (0x5434D0), 0x0F Delete
(0x5436F8), 0x10 Format (0x543628), 0x11 Unformat (0x543830), 0xFE init (0x542958), with Sync 0x543230. A request
FUN_002359B8(index, buffer, size) queues a write (module state 40), FUN_00235A18(index, buffer, size) a read (state
50), when the module is idle (DAT_00615A48 = 0) and a card is present; the steps write the buffer with FUN_00237A60
(and `icon.sys`, 964 bytes from 0x70F460, with FUN_00237A60 at 0x236064).
- **The career save** (0x1B03E4, after SaveCareerData's submit): file index 0 (`/<dir>/<dir>`), the manager's buffer
  at +0x10, **0x18AD4 = 101,076 bytes**.
- **`file01` = the race editor's user races** (0x1B0EEC, the SaveRaceEditorData state machine FUN_001B0CB0, states
  0x79..0x7E, log "saving race editor data"): 16,506 bytes from 0x6BEC88 = a 6-byte header (u16 version 5, u16 record
  size 0xDC, u16 1; FUN_00315D00) + **75 records of 0xDC (220) bytes** (race.md "User races" has the fields): the
  name (18 bytes), the city, time of day, weather, race type, traffic, pedestrians, the checkpoint count, 32
  six-byte checkpoints at +0x1A (the 0xC0-byte body) and the laps at +0xDA.
  A 76th record at 0x6C2D08 lies past the saved range (a scratch slot). Reads mirror these at 0x1AFE78, 0x1B0868, 0x1B08A4, 0x1B1184.

**The career file layout** (filled by the SaveCareerData state machine FUN_001B0140, state 0x68; offsets in the file,
which is the buffer at manager +0x10):

| Offset | Size | Contents |
|---|---|---|
| 0x00000 | 4 | header FUN_001B1980: 0x12C4D \| ((Σ of +0x14 of the first four city records, DAT_00619D4C, stride 0x4C) mod 256) << 18: a version stamp tied to the city data |
| 0x00004 | 0x12924 (76,068) | the **options structure** 0x6E0398, copied verbatim (FUN_004BC1B8: 0x2524 qwords + 4 bytes; audio / controls / camera options, audio.md, controls.md, camera.md; the profile name at +0x2E8 = 0x6E0680, which also ends the directory name) |
| 0x12928 | 1 | (int) of the career object's (DAT_00619E00) float +0x60 |
| 0x12929 | 1 | (career +0x0C) → +0x50 |
| 0x1292C | 25,000 | the career object serialised by FUN_004BFA38(DAT_00619E00, buffer, 25000) (progress.md, cheats.md) |

Total 0x18AD4 = 101,076 bytes. The states around it: 0x65 → card info (0x66 or straight to 0x68 when +0x29440),
0x66 → GetDir of `%s` (0x63A10C) on the name +0x293E0, 0x67 → when the save exists (and +0x29418) FUN_001B1260,
0x68 → build and write, 0x69 / 0x6A → wait (FUN_00237200) and FUN_00236370 (the icon). The load side (FUN_004BC270 copies options from a save, controls.md), and `file01`.

**The options structure 0x6E0398 (0x12924 bytes)**, from its field-by-field import copy FUN_004BC270 (old → new):
| Offset | Contents |
|---|---|
| 0x000 / 0x140 | the two players' control maps, `{int DVC, KEY}` × 40 actions (controls.md §4.5: the saved copy of the live map 0x6F40D8 + p · 0x140) |
| 0x280..0x2C4 | nine u32 per player, interleaved (+0x280 + 4·player, stride 8; e.g. +0x288 the camera choice, camera.md) |
| 0x2C8, 0x2CC | u32 (+0x2C8 the steering sensitivity, controls.md) |
| 0x2D0, 0x2D2 | u16 |
| 0x2D4..0x2E0 | four u32 (the audio options, audio.md) |
| 0x2E4 | u32 |
| 0x2E8, 0x2F1, 0x310, 0x344 | strings (+0x2E8 the profile name used in the save directory name) |
| 0x343 | byte |
| 0x363 | ten 0x28-byte strings |
| 0x4F4 | a string copied with FUN_00435C60 (a different string type) |
| 0x51E | string |
| 0x55E | byte: the airbag pattern (vehicle-setup.md "Air suspension"); 0x560 u32 (applied to DAT_00619AF8 / DAT_006BE888 on load); then FUN_004BD148 |
| 0x564, 0x565 | bytes |
| 0x568 | 30 records of 0x104 bytes (FUN_004ADD90: car configurations, the `.carcfg` layout of car-definition.md is 0x104 bytes) |
| 0x23E0 | one 0x104 configuration per vehicle-list entry (DAT_006E0170 from `vehicle.lst`: 94; 0x607C bytes to +0x845C hold 94) (FUN_004ADD90) |
| 0x845C | one 0x1BC car record per vehicle-list entry (94 fit before +0x12920; the import of an older save converts its 69 old 0x124-byte records from +0x6AF8, FUN_004AEC58, and copies its 69 configurations) |
| 0x12920, 0x12921 | bytes |
So the "options" are the whole player profile: controls, camera, audio, names and the garage's car configurations.

**The options reset** (FUN_004BB5F8(options, 1), run on the zeroed structure at boot, 0x1A0F6C; `ps2save::default_options`):
- FUN_004BC790: per player p the nine words at +0x280 + 4p (stride 8) = 1, 1, 1, 2, 1, 2, 0, 1 and the last
  (DAT_00619AF4 ≠ 0, ≠ 1 and DAT_00619AF8 ≠ 0); +0x2C8 = 0, +0x2CC = 1.049; +0x2D2 (u16) = DAT_0061C4A4 and
  DAT_00619AF8 ≠ 0; +0x560 = DAT_00619AF8 when DAT_0061C4A4, else 0; the volumes +0x2D4..+0x2E0 = 0.8, 1, 1, 0.6
  (FUN_004BD288: clamped to 0..1 and rounded to a tenth); +0x2E4, the strings +0x2E8 / +0x2F1 / +0x310 / +0x344 /
  +0x4F4 / +0x51E and +0x2D0 cleared; the ten taunts at +0x363 (0x28 bytes each) = the string-table texts
  `HK_Race_Again`, `HK_I_Host_Next`, `HK_Nice_Race`, `HK_I_Win`, `HK_Try_To_Keep_Up`, `HK_Lets_Do_SD`,
  `HK_Lets_Do_Detroit`, `HK_Lets_Do_Atlanta`, `HK_Lets_Use_Powerups`, `HK_Know_Any_Cheats` (each wide character's
  low byte), or `"%d"` of the index when no table is loaded; +0x55E, +0x564, +0x565, +0x12920..+0x12923 = 0; and
  +0x845C..+0x12920 (the car records) zeroed.
- FUN_004BD148: for each vehicle of DAT_006E0170 (count DAT_006E0174, 0x1C-byte entries) a fresh configuration
  (FUN_004ADBC0, car-definition.md "The stored configuration"); the first 30 are stored as the garage slots +0x568
  named `blank`; then its TypeName is the vehicle, `tune/vehicle/customdata/<vehicle>.carcfg` is read onto it
  (FUN_004AFE60) and its profile name is the vehicle; it is stored at +0x23E0 + i · 0x104 and the car record's +4 = 0.
  The slot count +0x564 and current slot +0x565 are 0.
- FUN_004BD0A8: both players' control maps (+0 / +0x140) = the map of the `.maps` list's first entry (DAT_00619D58,
  FUN_004BAAE8(list, 0) = list +4 + 0 · 0x14C).

The profile name +0x2E8 holds 8 characters and a terminator (the next string starts at +0x2F1); the nickname +0x4F4
is a wide string (cleared as a u16; FUN_00435C60 copies it) of up to 20 characters, ending before +0x51E.
`ps2save::career_file` assembles the 101,076-byte file around an options structure and an encoded career stream;
the bytes the game does not write there (+0x1292A / +0x1292B and the career block past the stream keep the buffer's
earlier contents) are zero.

**Loading (FUN_001B07C0, states up to 0x70).** The career file is read back into the same buffer (FUN_00235A18(0,
manager +0x10, 0x18AD4)) and accepted only when its header equals the current FUN_001B1980() stamp (else error −10,
"…" at 0x63A555): so a save only loads with the same city data (the stamp hashes the first four city records +0x14).
Then the options structure is copied back to 0x6E0398 (FUN_004BC1B8) and applied (FUN_004BBE80(options, 1); e.g.
DAT_00619AF8 / DAT_006BE888 = options +0x560), and the career block is read with FUN_004BF990(career, buffer, 25000,
legacy flag). **Import of an older save** (DAT_006144F4 set): a 0x108FC (67,836-byte) file is read to +0x18AE4 and
converted: the buffer is cleared, the two bytes come from +0x245BC / +0x245BD, the old options from +0x18AE8 go
through FUN_004BC270 (field by field, controls.md), 20,000 bytes of career stream from +0x245C0 are copied to the
career block, and a fresh header is stamped; the old file's layout is thus header 4 + options 0xBAD4 (47,828) +
2 bytes + 20,000 career bytes. (The "import savegame" strings `SS_NotEnoughSpaceToImportSavegame` … belong to this; the
source game is presumably the original Midnight Club 3, not checked.)

**The career block format** (FUN_004BFA38 → the stream helpers 0x590950..0x590B18, 0x5D0000..):
- a 12-byte header (FUN_005909A0): `XJ97`, version byte 1, the stream's flag byte (0 here, FUN_00590B18), a u16 (0),
  and a u32 patched on close to the bytes written (FUN_005909F0);
- then the fields in the order the career objects write them, untagged: each typed writer (FUN_005D1B88 for 4-byte
  values, aligned to 4; FUN_005D3378 for bytes, packed; …) writes a field name only when flag bit 0 is set and a
  4-byte length prefix only with bit 1 (FUN_00590BD0), and the career save uses flags 0. So the block is a fixed
  binary sequence defined by the code tree, with the names in the executable serving as labels:
  - FUN_004BFB10(career): FUN_004C7318(career +0x0C), then FUN_004C3CF8(career +0x10): FUN_004D0D00(+0x20),
    FUN_004C29B0(+0x24) = `LastPlayerVehicle` (u32 +0x7C), `LastPlayerPerformanceModValue` (byte +0x80);
    FUN_004C1458(+0x28) = `TimeOfDay` (+0x54), `Weather` (+0x58), `TODTimeSpend` (byte +0x5C),
    `TODTimeAllocated` (byte +0x5D), `AdvanceTriggered` (byte +0x5E) (writers FUN_005D3970 / 0x5D3A60 / 0x5D3428
    / 0x5D0988, the time-of-day state of progress.md "tune.conditions").
  Writer sizes and alignment (traced 2026-12-08 from the cores; the engine's codec is `mc3::careerstream`):
  u32 = FUN_005D1C50 / 0x5D75E8 / 0x5D3250 / 0x5DE300 / 0x5D3970 / 0x5D3A60 and the float FUN_005D8A00 (cores
  0x5D1B88 / 0x5D7520 / 0x5D3188 / 0x5DE238 / 0x5D38A8 / 0x5D3998 / 0x5D8938), each first aligning the position to 4;
  u16 = FUN_005D22D0 / 0x5D87D8 (cores 0x5D2208 / 0x5D8710), aligned to 2; u8 = FUN_005D3428 / 0x5D0988 / 0x5D3CD0 /
  0x5D8D20 (`Flags`), packed; strings = FUN_005D7610 (core FUN_00590D60): the C string with its terminator,
  unaligned (not a fixed 20 bytes); FUN_005D7720 (core 0x5D7638) = the 0x14-byte `CruiseStartData` block, aligned to
  4; FUN_005D8E20 (core 0x5D8D48) = the 3-byte `OpponentConfig`, aligned to 2. The alignment is of the absolute
  address (the block starts 4-aligned at file 0x1292C). The header's u32 at +8 is the bytes written, header included
  (FUN_005909F0). A label's size depends on its writer, not its name: the hookman entries (FUN_004D7A80) write `City`
  as a u32 and `HookmanIdx` as a u16, the race records (FUN_004C9A98, FUN_004C9788) both as bytes; the long-term race
  infos are 0x280 unnamed u16 values; the statistics' `v` is a u32 (FUN_005D3250) and `eId` / `sId` u32 / u16
  (FUN_004BED50). The order (names are labels only):
  - **FUN_004C7318(career +0x0C)**: `CurrentCareerCity` u32 (+0x50), `CurrentStrictlyCareerCity` u32 (+0x54),
    `NumOpenRaces` u32 + the open races, `NumPutAsideRaces` u32 + races, `NumHistoricRaces` u32 + races,
    `NumPreviousRacesCareer` u32 + {`City` u8, `RaceIdx` u16} per race (FUN_004C9788, ring of 30 at +0x928),
    `NumPreviousRacesTokyo` u32 + the same (ring of 40 at +0x9AC), `NumLongTermRaceInfos` u32 (always 0x280) + entries,
    `NumOpenHookmen` u32 + entries, `NumLongTermHookmanInfos` u32 (0x28) + 40 × `Beaten` u8, `CurrentCareerOrder` u8
    (+0xABD), `NumberOfWonRaces` u16 (+0xA70), `NumberOfSkippedRaces` u16 (+0xA72), 4 × `NumFillerRacesWon` u32 (no count),
    `Seed` u32 (+0xAE4), `UniqueRaceIdCounter` u16 (+0xAE8), **`Money` u32 (+0xAC0)**, `AnnounceRace` u8 (+0xC8E),
    `NumberOfTournamentsBeaten` u32 (0), `AutoXTutorialPlayed` u8 (+0xC8F), `TournamentTutorialPlayed` u8 (+0xC90),
    then the play time since the last save is added to the statistics as `ghTP` (FUN_004BEFD0 on DAT_00614438 /
    3600: a float, mode 0; DAT_00614438 zeroed), `NumStats` u32 (at most 0x1FA) + per stat FUN_004BF350 {`eId` u32, `sId`
    u16, `t` u8 (bits 0..2 of +8), `a` u8 (bits 3..5), `v` u32 (+0xC)}, 4 × `Collects` u32, `NumCarConfigNames` u32 (12) +
    12 × `CarConfig` string, `CruiseStartData` string, then FUN_004D2870 (the task flow: `FlowCtrlType` / `FlowCtrlName`
    strings ×2, `NumRetiredTasks` u32 + {`Type`, `Name`}, `NumRunningTasks` u32 + {`Type`, `Name`}).
  - **FUN_004D0D00(career +0x10 → +0x20)**: `NumCities` u32 (3), `NumCarClasses` u32 (7), then per city and class
    `NumRacesBeaten` u8, `NumRacesOpen` u8, `COLastRace` u8 (+0x3C + 7·class).
  - then `LastPlayerVehicle` / `LastPlayerPerformanceModValue` and the time-of-day fields above.
  The loops' records write themselves through their vtables: open races (0x4C-byte objects at +0xA58) and put-aside
  races (0x50 bytes at +0xA64) through vt+0x1C, historic races (a ring of 30 × 0x20 at +0x55C) through vt+0x1C,
  hookmen (0x10-byte entries at +0xA88) through vt+0x10; the long-term race infos are 0x280 unnamed u16 values
  (+0x5A); `NumFillerRacesWon` is four u32 (+0xA74); `Collects` four u32 (FUN_005D3250, +0xAD4). The record writers
  found in the executable (every caller of the typed writers, field labels in order):
  - FUN_004C9A98 (a race's identity): `UniqueId`, `City`, `RaceIdx`, `HookmanIdx`, `SideQuestIdx`, then the floats
    (FUN_005D8A00) `TargetRetryScore`, `RetryScore`, `Difficulty`, `DefaultDifficulty`, then
    `IsDifficultySetupAdjusted`;
  - FUN_004CA2E0 (a cruise / task race): `CruiseRaceName`, `TaskTypeName`, `TaskName` (strings; the race's name in
    its city's list, the task type's and instance's registry names, "" for none), `Flags` (FUN_005D8D20),
    `CareerOrder`, `NumOpponents`, `OpponentConfigsSet`, the floats `PrizeMoney`, `RelativeDifficulty`,
    `LastValidDifficulty`, `NumOpponentConfigs` (always 8) + 8 × `OpponentConfig` (3 bytes, FUN_005D8E20);
  - FUN_004CA6E0: `PurposeType`, `ReactivationPriority`, `MinWonRaces`; FUN_004CA838: `WasItWon`;
  - FUN_004A8C50: `HasBeenAnnounced`, `AlreadyWon`; FUN_004AB738: `PosInMovieRaceSequence`; FUN_004ABBC0:
    `GarageRequested`; FUN_004AD1F0: `NumRaces` + entries; FUN_004D7A80 (a hookman): `City`, `HookmanIdx`;
    FUN_004D7BE8: `NumRacesCompleted`; FUN_004D1790: `HasFlowCtrl`.
  The class chains (each writer calls its base first; vt+0x1C = the writer):
  - race identity: vtable 0x634088 (slot 0x6340A4 → FUN_004C9A98);
  - cruise / task race = identity + cruise fields: vtable 0x634060 (0x63407C → FUN_004CA2E0, which calls 0x4C9A98);
  - race with a purpose = cruise race + `PurposeType`, `ReactivationPriority`, `MinWonRaces`: vtable 0x634038
    (0x634054 → FUN_004CA6E0 → 0x4CA2E0);
  - won race = identity + `WasItWon`: vtable 0x634010 (0x63402C → FUN_004CA838 → 0x4C9A98);
  - hookman entries (vt+0x10): vtable 0x634328 (0x634338 → FUN_004D7BE8 `NumRacesCompleted`, which first calls
    FUN_004D7A80 `City`, `HookmanIdx`) and 0x634340 (0x634350 → FUN_004D7A80 alone);
  - the task objects (FUN_004A8C50, FUN_004AB738, FUN_004ABBC0, vtables at 0x633918.., 0x633A40.., 0x633AE0..)
    first write `HasFlowCtrl` (FUN_004D1790), some then `NumRaces` + entries (FUN_004AD1F0).
  Which class fills which list (from the loader FUN_004C6A80.., which constructs each list's class before reading):
  open races (0x4C) = cruise / task races (constructors FUN_004C9B90 / 0x4C9BE8 store vtable 0x634060); put-aside
  races (0x50) = races with a purpose (FUN_004CA4B0 / 0x4CA570, vtable 0x634038); historic races (0x20) = won races
  (FUN_004CA750 / 0x4CA788, vtable 0x634010); hookmen = the `NumRacesCompleted` class (FUN_004D7AD8 / 0x4D7B28,
  vtable 0x634328). So, e.g., an open race record is identity (`UniqueId` … `IsDifficultySetupAdjusted`) then the
  cruise fields (`CruiseRaceName` … `NumOpponentConfigs` + configs), and a historic one is identity + `WasItWon`.
  The loader (FUN_004C6A80..0x4C7310) reads the same sequence with the matching typed readers (e.g. FUN_005D20D8
  for u32 counts).

Open: the manager's state machine and its job handlers (the card file names, the career buffer at manager +0x29454 and its layout, any
checksum), the options block, and the race-editor save.

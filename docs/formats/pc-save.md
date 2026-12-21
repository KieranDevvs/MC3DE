# Engine save files (S-01)

The engine keeps one save per profile as JSON in the per-user folder: `saves/<profile>.json` beside `settings.json`
(`%APPDATA%\MC3DE\saves` on Windows, `$XDG_CONFIG_HOME/mc3de/saves` or `~/.config/mc3de/saves` elsewhere;
`MC3_SAVES` overrides the folder). Characters other than letters, digits, space, `-` and `_` in the profile name
become `_` in the file name. `mc3 … --profile NAME` loads it, or writes a new empty one when it is missing. Files are
written to `<name>.json.tmp` first and renamed over the old file. Reader and writer: `engine/crates/mc3/src/save.rs`.

This is a new format, not the PS2's (savegame.md). It holds the parts of the PS2 career file the engine uses so far,
named after their PS2 sources:

| Key | PS2 source | Contents |
|---|---|---|
| `version` | — | format version, 1; a newer file is refused |
| `profile` | options +0x2E8 | the profile name |
| `garage` | options +0x568 (30 × 0x104 configuration records), count DAT_006E08FC | the car slots in order: `car` (the vehicle name, record +0xDF), `name` (the slot's profile name, +0xF5, at most 12 characters) and, optional, `config`: the `.carcfg` the record was loaded from (a reward car's config, FUN_004AFE60); absent for the car's stock one. The optional `performance` object stores installed levels, change bits and rating (below) |
| `cars` | options +0x845C (one 0x1BC car record per vehicle-list entry, FUN_004AEC58) | `[{"car": "vp_350z_04", "spent": 12000, "perf_owned": 0}, …]`: per vehicle name, the money spent on it (+4; a reward car's is its value) and the performance parts bought (bit set 0x23 at +0x16F, customisation.md); only cars with a non-zero record; optional |
| `current` | DAT_006E08FD | the current slot |
| `money` | career +0xAC0 (`Money`) | mirrors the career stream Money field at save and load. Older mismatched summaries recover from the stream. Profiles without that field keep their saved balance. |
| `percent`, `city` | save file bytes 0x12928 / 0x12929 (FUN_001AFC88 → card entry +0x38 / +0x34) | the save game select's slot text (`%s ( %d%%-%s )`): the career's overall percentage +0x60 truncated, and `CurrentCareerCity` (0 San Diego .. 3 Tokyo); 0 / 0 for a new career; optional |
| `nickname` | options +0x4F4 (DAT_006E088C) | the nickname (MenuNickname, frontend.md): a new save's is its profile name; optional, a save without it keeps the profile name |
| `stats` | the statistics table career +0xAC8 (written in the career stream by FUN_004C7318) | `[{"key": "gHTR", "sid": 0, "value": {"t": "Int", "v": 3}, "mode": 0}, …]`: the key's four characters, its `sId`, the value (Int / Float) and the combine mode 0..4 (`stats::Mode`); optional. Loaded with the save; a new save's is empty (a new career clears the table) |
| `user_races` | the card's `file01` (16,506 bytes: the 6-byte header and 75 × 0xDC records, race.md "User races") | the race editor's 75 user races in record order, each `{"name", "city", "time", "weather", "race_type", "traffic", "peds", "checkpoints": [{"edge", "pos", "width", "height"}, …], "laps"}`; optional: absent stands for `file01`'s defaults (FUN_00315D00), and a list that is not 75 long is read as them. The editor's save (FUN_0031A978, `UserRaces::store`) writes it |
| `options` | options +0x000..+0x2E4, +0x363, +0x560 | the profile's options ("Options" below); optional: a save without it leaves the options in use alone |
| `career` | the `XJ97` career stream (FUN_004BFB10) | the stream's typed fields in write order as `[label, {"t": Int/Bool/Str/Float/Bytes, "v": …}]`; empty until the career runs in the engine (`CareerRoot::save` / `load_save`) |

Example:

```json
{"version": 1, "profile": "Test", "garage": [{"car": "vp_350z_04", "name": "Zed"}], "current": 0, "money": 5000, "career": []}
```

Who reads it: the save game select (frontend.md "Save game select": the folder's first five files in name order,
the newest by file time selected; choosing one loads it for the session), MenuCareer (the garage count and current slot's name, frontend.md "Career menu") and MenuArcade's car
select (the garage slots before the showroom; a slot's car model is loaded for the race). A new save is made by the save game select's
name keyboard (frontend.md "Keyboard"). Visual overrides are each slot's `body` (below).

## Options

Traced and ported 2026-12-20 (`profile_options.rs`). The PS2's options are part of the structure 0x6E0398 that the
career file stores whole, so each profile has its own. `options` holds player 0's, named as in `settings.json`:
the control map (+0x000; absent: the `pad_scheme` preset), vibration +0x280, the airbag
pattern +0x55E, the cinematic camera and camera shake
(+0x288: 0 none, 1 both, 2 cinematic only, 3 shake only), hill camera +0x290, mirror +0x298, 3D arrow +0x2A0, default
camera +0x2A8, mini map +0x2B0, icons +0x2B8, steering sensitivity +0x2C8, subtitles +0x2D2, the four volumes
+0x2D4, sound mode +0x2E4, the ten hotkey strings +0x363 and the language +0x560. Player 1's control map (+0x140) is
`pad2_bindings` (2026-12-21, M-01; absent: the `.maps` list's first preset, the options reset's FUN_004BD0A8); its
other copies (the odd words of +0x280..) have no engine counterpart and the PS2 export leaves them at their defaults. The music channel
(DAT_006144D0) is outside the structure and is not saved per profile.

- **Load** (FUN_001B07C0, 0x1B0A64): FUN_004BC1B8 copies the structure back, FUN_004BBE80 takes up the volumes and
  +0x560 becomes the language DAT_00619AF8 / DAT_006BE888. Ported: `App::apply_options`, and `--profile` at start.
- **New save** (FUN_0037EBC8 state 4 → FUN_00577980 → FUN_004BB5F8): the options are reset. The language in use stays
  (FUN_004BC790 with DAT_0061C4A4 set writes DAT_00619AF8 to +0x560), the subtitles are on for one other than English
  and the hotkeys are the ten `HK_` texts (savegame.md). Ported: `ProfileOptions::reset`.
- **Continue Without Saving** (FUN_0037E230): reset only while DAT_00623141 is clear, that is before any profile was
  loaded or made; otherwise the session's options stay. The engine keeps the options in use in both cases (a PC
  choice: they are `settings.json`'s).
- **Writing:** a PS2 setter marks the options changed (FUN_004BBFE8) and a save point writes them. PC choice, as with
  the nickname: leaving an options screen writes them at once, replacing only `options` in the file.

`--language` and `--rear-mirror` stay over a profile's options. Checked in the menus: a German profile with its own
volumes and sensitivity loads over English settings, a changed sensitivity reaches its file, and a new save resets
all but the language; `--export-ps2-save` then `--import-ps2-save` gives the same options back.

## Installed performance (C-05, S-01)

A version 1 slot may carry `body`. Its `selected` array gives the front bumper, rear bumper, side skirt
and spoiler indices in that order. Null means inherit the preset. Zero explicitly installs stock.
The four PC `owned` masks use mesh indices and are copied across versions of a model. The field is
omitted when empty. The two `style` indices and `style_owned` masks cover hood and taillight geometry.
PS2 conversion uses the FUN_004AF280 config layout in carconfig.rs, relative to options +0x568 + slot * 0x104.
The six mesh bytes are +0x20, +0x21, +0x22, +0x24, +0x25 and +0x2C. The seven `plate_letters` bytes at +0x32..+0x38 feed letter1..7 (0x2C6AD0).
Plate background is +0x3A,
preset paint group and index are +0x3B and +0x3C. Vinyl is a signed halfword at +0x90. The PC selector
uses the design's default colours (+0x9C). Component indices in Body::COMPONENT_KEYS order are
+0xA6, +0xA8, +0xAA, +0xA4, +0xA9 and +0xAB. Missing overrides leave the source config untouched.
For preset 255, `custom_paint` preserves all 23 bytes +0x3B through +0x51. The renderer reads
the five X/Y/A triples, shifts and gradient count via the existing PaintJob reader (0x2C6BF0..0x2C6D90).
For a positive design with +0x9C clear, `vinyl_colors` holds two [palette, X, Y, alpha] arrays
from +0x9D..+0x9E and +0xAC..+0xB1. Palette 255 is signed -1. A new shop selection clears the
corresponding custom data. A disposable CLI round trip preserved five stops and both channels.

PS2 visual ownership survives in optional `cars[].visual_owned` pairs [record offset, byte].
Only +8..+0x16E and +0x175..+0x1B9 are accepted (FUN_004AF158). These exclude spending,
performance and padding. FUN_00302CC0 appends the vehicle's six body tables in mesh order.
FUN_004B5AB8 looks up catalogue positions by name. In the supplied PCSX2 showroom state,
DAT_00619AD0 pointed to 0x14BA670. The Scion tC tables at +0x68/70/78/98/80/A8 had
21/21/21/21/11/11 entries. All 105 matched GLB names had their catalogue index, with no
mesh for the stock spoiler. All 2,569 vinyl names at +0x20 matched decaltextures.txt in order.

Export unions the six masks across versions at record +0x18E/191/194/19D/197/1A0.
Import shares those masks by vehicle name. Hood scoops use bits 11..15 of the hood slot (customisation.md "Hood scoops"). The
shops read and set the other catalogue bits through `visual_owned` (customisation.md "Which rows are open").

Optional `body.logos` stores fourteen signed indices from +0x74..+0x8F, ending before Vinyl.
Window purchases use +8..+0x18 of the car record, side designs and badges +0x19..+0x24.
Missing indices inherit the preset as a group.
`body.chrome` and `body.custom_chrome` hold the trim's (+0xA5, wheel +0xB8) and the exhaust's (+0xA7, +0xBE) colours.
`body.lettering` holds the custom window lettering: the two switches +0x61/+0x62, the letters +0x63..+0x72 and the font +0x92.

The Detail Shop stores vinyl ownership per model in slot 6 (+0x25, 2,640 bits, FUN_004AF158).
Only a validated purchase updates the record. On reopening the menu, owned entries with status
1 or 2 get status 3 (free reinstall). With ds_vp_350z_04, design 348 changed from a priced row
to status 3 when byte +0x50 bit 4 was set.

A disposable 350Z CLI export and re-import retained meshes [8,14,12,6,2,0], plate 7, paint [1,4],
vinyl 300, component indices [1,2,3,4,5,6] and $21,181. The first conversion lost the masks. The ownership conversion now covers all six tables.

A version 1 garage slot may carry `performance`. Absent fields on legacy slots leave the source preset in
control. An explicit all-zero set overrides even a tuned reward preset. The 15 bytes in `parts` correspond to
config +0x52 through +0x60, in `garage::STATE_KEYS` order. The first thirteen index the four level columns
in the exported part tables, so reads and writes reject values above 3 there. The last two are air suspension
and hydraulics flags. `changed_bits` preserves the full 32-bit word at +0xD8 and `rating` is the signed byte
at +0xDC. A fresh preset starts with 0 and -1 respectively (FUN_004ADC38).

Career uses the current slot. Arcade player one uses the selected slot, even if the same model appears twice.
Choosing the showroom clears the slot override. Physics and engine sound take the same levels. Wheel geometry
comes from the preset with its two suspension flags overridden. The arcade opponent setup and difficulty key
use the slot rating (FUN_004C3330). In career the upgrade speech event consumes the change word once.
A writeback checks the active index, vehicle name and preset. Purchases (`cars[].perf_owned`) remain shared
by model. The garage menus install new ones (X-14).

Verification on 2026-12-16 used a disposable profile with two `vp_350z_04` slots. Export to a PS2 folder and
reimport preserved the names, levels, change words, ratings (-1 and 76) and current index. Starting the first
San Diego career race twice from the same grid position, two seconds of full throttle from rest gave 20.67 m/s
for the zero-level slot and 26.91 m/s for the upgraded slot. These are native observations, not PS2 timings.

## Autocross records (S-01)

The existing version 1 statistics table stores the fastest completed race's best lap as a float
under `r:TI` with the race id as `sid`. A race id includes the city in bits 12 and 13. FUN_003F23A8
reads the value at race start for the personal best at +0x12E4. The port uses zero for a missing,
nonpositive or invalid record, an unlisted race or multiple local players. Finishing updates the
minimum even on a loss. An unfinished race leaves the saved best alone.

The PC loader constructs the race before taking the active session's statistics. Both direct launches
and the session handoff initialise the clock from the appropriate table, including unsaved results
on a retry. The file format is unchanged.

## Save points

GU-144 / GU-166: crossing a mainland Movers line to an unlocked city changes the active city
and sets the career change flag. This is needed for the state 10 save gate (FUN_003EE418,
FUN_001B1670) even after a garage save cleared earlier changes. The standard autosave setting
still applies. The file retains the destination city. The map's in-session target is transient.

The PS2's save manager (DAT_006144F0) keeps the loaded or made save's card name at +0x293E0 (FUN_001AFF48: the save
select's load FUN_005771D0 and FUN_001B1588; `startsaving` there, FUN_001AFF18, means a new save is due): with a name
set, the game saves by itself (the game options' `autosave_off` line starts it for a session without one). The
save game select's `IO_ContinueNoSave` clears the name (FUN_0037E230). `startsaving` names no card directory, so a
save point's write then fails (-0x10 / -0x0F) and the garage's and the card's error boxes (FUN_00332780,
FUN_00577D20) show `IO_JustActivatedSaving_Error` (return to the main menu and save the profile) instead of the
card errors. Ported (2026-12-08, `Game::start_saving` / `autosave_on`): the line, the name's states and the race's
save point, which logs that message without a save (the save message is not shown). The
saves (FUN_001B0068, the request `SaveCareerData` 0x65) come from:

- Race state 10's enter FUN_003EE418 (race.md "Race clock": after state 6's 3.1 s for race types 0..2, after the
  results for the others): with one local player (session +0x50), outside a replay (app state 3) and offline
  (DAT_00619D5C +0x10 < 0, or the race is not the editor's, session +0x48), when FUN_001B1670 finds changes — the
  options' changed byte (+0x12924 = DAT_006F2CBC, set to 1 by every options setter through FUN_004BBFE8: the
  nickname FUN_004BB890, the garage slots, the audio / control / camera values) or the career's +0x20 — and a name
  is set. The front end's +0x21A notes whether it saved (the save message). Online the race editor's data goes
  instead (FUN_001B0C20).
- Leaving the garage (FUN_00332578: with garage cars, DAT_006E08FC, the slot +0x731 takes the front end's current
  config, FUN_004ADD90, and the options are marked changed; with saving on, +0x293E0, the save request
  FUN_001B0068(…, 1, 0, …) with no changes test, the exit FUN_00332220 waiting on the save message (+0x734);
  with saving off the exit at once). Ported (`App::garage_save_point`: the profile's save, with the career's
  stream in a career session. The matching slot takes the installed levels, change word and rating.
  For legacy slots the engine reads the preset on exit if available).
- The save select's manual save (`CM_ManualSave`, 0x577130 in FUN_005770D8), and the garage's card error box: its Retry
  (0x3380A0 in the garage's update FUN_003375C0) asks for the save again, its Continue clears +0x293E0 and leaves
  (FUN_00332220), its Exit is FUN_00332660. The error box has no PC cause. These are all the callers of FUN_001B0068
  besides the save manager's own (0x1AF44C).

Ported (2026-12-08, `Game::race_save_point` / `store_save`): race state 10's save with one local player, a save
loaded and changes; the nickname marks changes and writes at once (a PC choice: no save point is reachable in the
engine without the career). The statistics go into the save with every write. The career (2026-12-08, G-04): FUN_001B1670 is the options' changed byte DAT_006F2CBC or the career's +0x20
(set by the first race report, FUN_003DDBB8, and by the career's own changes), which the writer FUN_001B0140 clears;
at the race-end save point of a career session the career's stream (FUN_004BFB10, `ghTP` taking the play time) and the
slot bytes (overall percentage, `CurrentCareerCity`) go into the save (`App::career_save`), and the first Continue
loads the stream back (FUN_004BF990). The statistics are one table: the career's calls run on the game's. The
save message is below. The manual save is ported (frontend.md "Save game select": the save list).

**The save message (MenuSaveMessage, screen 0x15; traced 2026-12-08).** Constructor FUN_0035F780 (vtable 0x62A848, on
MenuSimple, list `MemCardList` front end +0xF8); activation FUN_0035F870 (heading `SavingScreen`, the movie's
`highlightOff` 1), update FUN_0035F9C0 (while screen 0x15 is current the heading is set again and the list steps),
items FUN_0035FA58 by the front end's +0x21A: 0 `IO_MemcardWriteWarning` (a header row, rows 1..5 empty: no choice),
1 `IO_NoCardError`, 2 `IO_DirectoryDoesNotExistError`, 3..7 the other card errors, each with `IO_Retry` /
`IO_ContinueNoSave` / `IO_ExitToFrontendSave`, 8 (FUN_003466E0 forces it when the name is `startsaving`) the
just-activated-saving error. FUN_003466E0(front end) opens it (FUN_00339D58(0x15), or FUN_0033A188 from screen 1).
Race state 10's enter FUN_003EE418 shows 0 when the request FUN_001B0068 is accepted (pending flag race +0x14 = 1) and
1 when it is refused; state 10's update FUN_003ECB40 then polls the save manager each frame (FUN_001AE720): on result
0 it clears +0x14 and goes on to state 11 (with +0x26 clear); results −20..−9 set +0x21A to 1, 0 (−19), 3, 5, 2, 4, 6
or 7 and show the screen again. The pause request FUN_003458B0 is refused while screen 0x15 shows state 0. The
garage (FUN_003181E8, from FUN_00318360) and the garage's slot save FUN_0031A978 use the same screen. So the message
lasts as long as the card write. **Port (decision 2026-12-08):** the engine writes the JSON save within the save
point's frame and the next poll would report success, so state 0 would last one frame and is not drawn; the card
error states have no PC cause (a failed file write is logged).

**What marks a change (audited 2026-12-20).** Every writer of the two flags FUN_001B1670 reads:

- The career's +0x20 (DAT_00619E00): the race report (FUN_003DDC70), a prize (FUN_004CED58), a retired task
  (FUN_004D3050), the refreshed fillers (FUN_004C3438), a picked race (FUN_004C0010), the return to the cruise
  (FUN_004BFD60) and a won tournament (FUN_004A7B60), all ported; FUN_001B0140 clears it. FUN_00332660 and
  FUN_0033C370 also set it, only from the card error screens.
- The options' DAT_006F2CBC: the option setters (FUN_004BBFE8; the port writes the options on leaving a screen), the
  garage's functions (`save_changed` there), the career's car step, and the two ported 2026-12-20:
  - **The car select** (FUN_00348018 → FUN_00347F10): a garage car picked in MenuArcade or the pause's vehicle select
    becomes the profile's current slot DAT_006E08FD (`Game::pick_slot`). Garage steps start from that slot, shared by
    the players; a showroom pick leaves it alone.
  - **The in-race tuner's exit** (FUN_00353218): the config goes to the current garage slot, so its bytes +0xD3 (rear
    grip), +0xD4 (front) and +0xD5 (aero damping) stay with the slot: `body.grip` `[rear, front, damping]`, absent for
    100 each, carried by the PS2 import and export. FUN_004ADD90 writes the slot whatever car is driven; the port
    writes it only when the driven car is the slot's (a deliberate difference: a showroom car would replace the
    player's).

Every load inside a session keeps the profile held in memory with its unsaved changes (the game's options block
0x6E0398); only the save select reads the file. Checked live (hidden, 2026-12-20, two-slot profile): slot 1 picked in
MenuArcade, its front grip tuned to 95, back to the menus (still slot 1) and through the garage's save; a new session
started on slot 1 and its tuner opened with (100, 95, 100).

## PS2 export

`mc3 --profile NAME --export-ps2-save DIR` (main.rs `export_ps2_save`) writes the profile as the PS2 card folder
`DIR/BESLES-53717<profile>` (savegame.md): the career file (`ps2save::career_file`: the stamp from the first four
cities' `.loc` race counts, a new profile's options (`ps2save::default_options`, FUN_004BB5F8) with the profile name
+0x2E8, the nickname +0x4F4, the garage slots (+0x564 count, +0x565 current; a stock car's slot copies its vehicle's
configuration, a reward's is a new configuration with its `.carcfg`. Each slot's performance overrides those
defaults when present. Every slot has +0xDE = 1, as all the game's
slot writers set it) and the car records, then the
career stream (`careerstream::encode`; a profile whose career never ran gets a new career's) and the percentage /
city bytes), `file01` (the profile's user races, or the defaults), `icon.sys` (`ps2save::icon_sys`) and `iconview.ico` (the disc's
`psx2icon/iconview.psi`). The export picks English (language 0), DAT_0061C4A4 clear, the PAL region (DAT_00619AF4 =
2) and `rand` seed 1 for the default plates; the game would use its boot values. The folder is the card's file
layout; putting it on a `.ps2` card image is left to a card tool (or a PCSX2 folder memory card).

## PS2 import

`mc3 --import-ps2-save DIR` (main.rs `import_ps2_save`) reads a card save folder (`DIR` named `BESLES-53717<name>`,
its career file named the same): the file must carry the data's stamp (the game refuses others with error −10); the
options give the profile name (+0x2E8; the folder name without the prefix when empty), the nickname (+0x4F4), the
garage slots (count +0x564, current +0x565, each slot's TypeName, profile name, installed performance,
change word and rating. Front and rear bumpers, skirts and spoilers are included. Paint is still omitted), player 0's options ("Options") and the non-zero car records (+0x845C, by `vehicle.lst`
index); the career stream is read through a new career (`Career::load_save`, the game's FUN_004BF990 order, which must
use every byte) and stored as the profile's career fields with its statistics and money; the slot bytes 0x12928 /
0x12929 give the percentage and city; the folder's `file01`, when it reads and differs from the defaults, gives
`user_races`. The profile is written to the saves folder unless one of that name exists.

Optional body.window_tint stores +0xA3. For index 255, body.custom_tint preserves
the three colour wheel bytes +0xCA..+0xCC. Absent fields inherit the vehicle preset.

## GU-167 decal finishes

Optional body.decal_finish holds chrome, index and optional custom bytes. FUN_002C6678 selects Chrome (+0xA1) or Standard (+0xA2) via +0xA0. Index 255 selects three wheel bytes at +0xB2 or +0xB5 respectively. Chrome divides alpha by 150 and Standard by 100.

### Editor ownership

FUN_003243F8 registers Windows tinting at 15 and the two Decals colour
entries at 61 and 62. FUN_00327D08 maps these to purchase group zero,
bits 5 and 25 respectively. Keep +0x1B6 mask 0x20 and +0x1B9 mask 0x02
in the model record independently of each garage slot's installed colour.

### Component colours

body.custom_colors defaults to six absent entries, matching body.colors.
Only index 255 consumes a triple. In order the fields are rims (+0xBB),
inserts (+0xC1), calipers (+0xC7), neon (+0xCD), nitrous (+0xC4) and
HUD (+0xD0). Editor purchase bits in group zero are 6, 7, 8, 10, 11 and
13 (FUN_00327D08). The save test checks each position and neighbouring bytes.

body.neon_flash_rate preserves the NeonFlashRate byte at +0x9F. Omitted
values keep the base configuration. FUN_002C6678 reads it for the pulse
at +0x138C independently of the selected colour.

The paint editor writes custom_paint (+0x3B through +0x51) with preset
255, clearing the named paint pair. The five editor unlocks live in the
model record at +0x1B6 bits 0 through 4 in movie order.

Vinyl editor access uses +0x1B9 mask 1 (FUN_00327D08 group zero bit 24),
independent of decal access in mask 2. A custom vinyl uses both 255
selectors and both stored colour triples. Default clears vinyl_colors.

### Version-specific wheel and accessory settings

body.fitment is optional. Conversion preserves camber as two IEEE bit
patterns at +8, dimensions at +0x10..19 and model selectors at +0x1C..1F.
Accessory offsets follow FUN_004AFF60 registrations in carconfig.rs.
The +0x1A..1B gap is untouched. Tyre profile 255 means automatic (-1).
Nonfinite camber is kept for export but skipped in the simulation.

Export, import and re-export of the test 350Z with Modern 01 vinyl and
$19,481 preserved all 260 slot bytes. This checks one vehicle configuration.

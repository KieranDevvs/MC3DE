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
| `garage` | options +0x568 (30 × 0x104 configuration records), count DAT_006E08FC | the car slots in order: `car` (the vehicle name, record +0xDF) and `name` (the slot's profile name, +0xF5, at most 12 characters) |
| `current` | DAT_006E08FD | the current slot |
| `money` | career +0xAC0 (`Money`) | the money |
| `percent`, `city` | save file bytes 0x12928 / 0x12929 (FUN_001AFC88 → card entry +0x38 / +0x34) | the save game select's slot text (`%s ( %d%%-%s )`): the career's overall percentage +0x60 truncated, and `CurrentCareerCity` (0 San Diego .. 3 Tokyo); 0 / 0 for a new career; optional |
| `nickname` | options +0x4F4 (DAT_006E088C) | the nickname (MenuNickname, frontend.md): a new save's is its profile name; optional, a save without it keeps the profile name |
| `stats` | the statistics table career +0xAC8 (written in the career stream by FUN_004C7318) | `[{"key": "gHTR", "sid": 0, "value": {"t": "Int", "v": 3}, "mode": 0}, …]`: the key's four characters, its `sId`, the value (Int / Float) and the combine mode 0..4 (`stats::Mode`); optional. Loaded with the save; a new save's is empty (a new career clears the table) |
| `career` | the `XJ97` career stream (FUN_004BFB10) | the stream's typed fields in write order as `[label, {"t": Int/Bool/Str/Float/Bytes, "v": …}]`; empty until the career runs in the engine (`CareerRoot::save` / `load_save`) |

Example:

```json
{"version": 1, "profile": "Test", "garage": [{"car": "vp_350z_04", "name": "Zed"}], "current": 0, "money": 5000, "career": []}
```

Who reads it: the save game select (frontend.md "Save game select": the folder's first five files in name order,
the newest by file time selected; choosing one loads it for the session), MenuCareer (the garage count and current slot's name, frontend.md "Career menu") and MenuArcade's car
select (the garage slots before the showroom; a slot's car model is loaded for the race). Open: the slots' own
configuration records (upgrades, paint, vinyls: the 0x104 `.carcfg` layout), the options (controls, audio, camera:
settings.json holds the engine's), writing the file from the game (the dealership, rewards, the career's save
points), and the race editor's `file01`. A new save is made by the save game select's name keyboard (frontend.md "Keyboard").

## Save points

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
- Leaving the garage (FUN_00332578: the current slot's config copied, the options marked changed).
- A front-end save prompt (FUN_003375C0's yes) and the save select's manual save (`CM_ManualSave`, FUN_005771D0).

Ported (2026-12-08, `Game::race_save_point` / `store_save`): race state 10's save with one local player, a save
loaded and changes; the nickname marks changes and writes at once (a PC choice: no save point is reachable in the
engine without the career). The statistics go into the save with every write. Open: the career's changed flag and
the other options' setters (the engine keeps them in settings.json), the garage save, the save prompt, the save
message. The manual save is ported (frontend.md "Save game select": the save list).

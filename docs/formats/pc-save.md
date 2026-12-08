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

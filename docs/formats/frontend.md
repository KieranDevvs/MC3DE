# Front-end menus (U-01, G-09; traced 2026-12-06..07, in progress)

The menus are game code drawing over Flash backgrounds: each screen is a menu class (base FUN_00581110 / FUN_005810F0
for the per-frame update, events through vt+0x10) that lays out its text from a `.ui` tune and drives a Flash movie
through `_global` variables (docs/formats/flash.md). The `.ui` files (`tune/ui/<lang>/*.ui`, `tune/ui/ingame/<lang>/*.ui`;
1,116) are ordinary tunes of layout values only, e.g. `menupause.ui`: `ScreenX` 210, `ScreenY` 130, `TextZoom` 0.72,
`RowHeight` 23, the keyboard positions, and per-city camera look-at / target points; `racepausemenu.ui`: the
`MenuHeading` text colour, shadow, motion blur and slide-in / slide-out timings.

## `.ui` files (F-91)

- **Format:** all 1,116 are `type: a` tunes (the engine's `mc3_assets::tune::Tune`), with balanced blocks and the root
  block `ui`. The two lobby files use `LobbySubMenusShared` / `LobbySubMenusShared_x` as their root instead. They hold
  45,370 keys under 169 distinct names. The most common names are `OffsetY`, `Width`, `AlignmentH`, `ImageScale`
  (list columns, `Column_<n>.*`), `RowHeight`, `TextZoom`, `PosX` / `PosY`, `ScreenX` / `ScreenY`, `VertOffset`,
  the `Secondary*` and `Keyboard*` layout values, `HilightYOffset`, `BlendColor`, and per-city camera points
  (`atlantaLookat` / `Target`, `sd…`, `detroit…`, `dlc1..3…`; read as `%s Look at` / `%s Target`, see "Front-end
  city camera").
- **Key lookup:** most keys are read through the screens' member tables, not by literal name: `ScreenX` and
  `sdLookat` do not occur as strings in the executable. Each screen class reads its own keys; the pause screens'
  keys are traced above.
- **Folders:** FUN_00344B98 creates the menu container `raceMenuBase` (FUN_0041D950, vtable 0x631680) on the
  front-end manager and sets its folder with FUN_0041E138:
  - `tune/ui` for the front end, `tune/ui/ingame` in a race (third argument 0).
  - FUN_0041E138 builds ten folders `"%s%s%s"(dir, "/", code)`, one per code in table 0x616070: en, es, fr, de, it,
    pt, jp, ch, ko, no. They sit at container +0xAC + i·0x10.
  - The container's vt+0xA0 (FUN_0041E470 → FUN_0041E530) stores the current language DAT_00619AF8 at +0x9C and the
    fallback flag 1 at +0xA4.
- **Lookup:** a screen's tune `<name>.ui` (FUN_00428848; the class's vt+0x24 returns the extension `ui`, 0x664534)
  is found by FUN_0041E240:
  - The folder of the current language (FUN_0041E228) is tried first.
  - When the flag is set and the file is not there (FUN_0042A2B8 on the file system DAT_006D557C), the English
    folder (slot 0) is used.
- **Shipped folders:**
  - The front-end folders exist only for `en` (90 files, plus `feview.mc3feview` and `mcgarage.mcgarage`); the
    de / es / fr / it folders are empty, so every language uses the English layouts.
  - `ingame/{en,de,es,fr,it,jp}` hold the same 76 names each, with per-language layout differences in 113 file
    pairs (e.g. `menuracename.ui`, `memcardlist.ui`).
  - `xbox/` and `xboxws/` (285 files each) are the Xbox build's and never named by the PS2 executable.
- **Engine:** `mc3_assets::tune::ui_path(tune_dir, ingame, lang, name)` applies the same lookup; the pause screen
  loads its two files through it.

## The menu set (FUN_00341DA8)

FUN_00341DA8 builds the front end's objects on the front-end manager (DAT_00617ADC +0x0C): menu lists of the list class
FUN_0033F550 (name, then sizes and counts; items through FUN_00587DD0 / FUN_00587DF8, font `smallspace`) —
`PauseMenuList` (+0xF0), `SecondaryMenuList` (+0xF4), `MemCardList` (+0xF8), `NetNewsList`, `MatchList`, `StatsList`,
`StatsHeadings`, `mSubHeadingList`, `NetLobbyList`, `ControllerConfigList`, `ResultsList` — and the screens, each by its
constructor:

| Screen | Constructor | Screen | Constructor |
|---|---|---|---|
| RacePauseMenu | FUN_00338E58 (vtable 0x628680) | MenuPause | FUN_003577A0 (vtable 0x629FC8, on MenuSimple FUN_0037F5A8) |
| MenuLanguage | FUN_003535B8 | MenuCheats | FUN_00349F40 |
| MenuNickname | FUN_00357238 | Reset_Confirmation | FUN_00364F50 |
| MenuCtrlConfig | FUN_00381978 | MenuIGTune | FUN_00352AE0 |
| MenuAudio | FUN_00383E68 | MenuHud | FUN_003520E0 |
| MenuCamera | FUN_003482F8 | MenuSimple | FUN_0037F5A8 |
| MenuGameOptions | FUN_0034FB08 | MenuGeneral | FUN_003503F0 |
| MenuModeSelect | FUN_00353B90 | MenuVehicle | FUN_003635C8 |
| MenuVideo | FUN_00364150 | MenuSaveMessage | FUN_0035F780 |
| MenuRaceOver | FUN_0035A620 | MenuResults | FUN_0035CBC8 |
| MenuRewards | FUN_0035E2A0 | MenuRacename | FUN_0034ED38 |
| MenuRaceEditor | FUN_00359DC8 | MenuGenRandom | FUN_00350C78 |
| MenuCredits | FUN_0034ADF8 | MenuArcade | FUN_0033C750 |
| MenuCustom | FUN_0034B118 | MenuCustomRaceType | FUN_0034C1F8 |
| MenuCareer | FUN_00348CB8 | MenuStatsDisplay | FUN_00360860 |
| MenuSaveGameSelect | FUN_0037E020 | MenuTitleScreen | FUN_00362F10 |
| MenuConfirm | FUN_0034AA68 | (network screens) | FUN_00354928, FUN_00371A30, FUN_00373558, FUN_0036D3B0, … |

The keyboards (`Keyboard_Heading` FUN_00581348, `ChatKeyboard` FUN_00582468, `hudKeyboardInput` FUN_004208C8) are built
there too.

## Title screen

- The front end's entry (FUN_00344CD8) switches by DAT_00617984 (6 in the executable's data; 4 when DAT_00617AE0 is
  set): 0 → screen 0x14, background 0 `bg_main.swf`; 1 → 0x19, `bg_arcade`; 2 → 0x1C, `bg_career`; 4 → 0x20,
  `bg_network`; 5 → 0x28 (the save game select, front end +0xB0, with its +0x128 = 1), `bg_savegame`; 7 → 0x3B,
  `bg_options`; any other → 0x29, the title screen (front end +0xB4), background 6 = `bg_savegame.swf`. The
  backgrounds are the table at 0x64CDF0 of FUN_00322350, loaded into the front-end movie wrapper DAT_00617980 +0x6B4.
- MenuTitleScreen (FUN_00362F10, on MenuSimple, vtable 0x62AA68) clears the boot flags 0x619B06 / 0x619B07. Its
  update (FUN_003632D0) sets the movie's `PressStart` to the `Press_Start` string ("Press START button"), counts
  the frame time, and after 30 s (with the movie idle, FUN_003224A8) replays `mc3intro` (FUN_004BE918), sets
  0x619B06 (so the legal screen shows when the front end is entered again) and requests app states 8 and 0x10. Its
  events (FUN_00363060): start / cross (−0x3FFFF448 / −0x3FFFF434), when vt+0xB8 agrees, set the save game select's
  +0x128 and switch to screen 0x28.
- The menu tune `menutitlescreen.ui` has per-city `…Lookat` / `…Target` points. The executable builds the names
  as `%s Look at` / `%s Target` (the tune drops the spaces), see "Front-end city camera".

## Save game select

MenuSaveGameSelect (FUN_0037E020 on MenuSimple, vtable 0x62BDE0, front end +0xB0) is screen 0x28, opened by the
title's start / cross. It owns a `MemCard` object (+0x12C, constructor FUN_00574518, vtable 0x6351A0) whose state
stack (+0x64..+0x6C, pushed by FUN_005756D8 / FUN_00575C20 / FUN_00577930, run by FUN_00574D78) drives the card:
2/3 card check (FUN_001AEA48), 4..6 FUN_001AEE10, 0x14..0x17 the directory scans (FUN_001AF5F0 with DAT_006144F4 = 0,
then 1; worker command 0x14), errors `SS_NotEnoughSpaceOnCard` / `SS_NoMemoryCardInserted` /
`SS_NoValidMemoryCardInserted` (FUN_00576D90).

- The overrides: +0x8 0x37E100, events +0x1C FUN_0037F380, update +0x24 FUN_0037EBC8, +0x88 0x37F520, +0x98
  0x37E188, +0xB8 FUN_0037F2F8 (input allowed unless the MemCardList / the card object is animating), activation
  +0xDC FUN_0037E808, deactivation +0xE0 FUN_0037EB98 (FUN_00380250), +0xE4 FUN_0037E480 (front end +0x21B = 0),
  +0xE8 FUN_0037E498 (state 7).
- The menu's state +0x120: 0 / 9 / 5 scan the card, 1 / 2 the list is up (the movie's `MenuOptionScreen` 1;
  otherwise 4 and `showbar` 0), 3 a load (FUN_00577368 with the chosen row +0x130), 4 / 0x0B after the save name
  keyboard, 8 a new save, 10 / 11 / 14 done: screen 0x14 (FUN_00339D58), or back (FUN_0033A270(0)) when
  DAT_00617AE0 = 2; 0x0F back to the title (FUN_0033A270(0)).
- The load list (FUN_00575F88, DAT_006144F5 = 0; into `PauseMenuList` +0xF0, laid out from `menusavegameselect.ui`:
  `ScreenX` 60, `ScreenY` 140, `TextZoom` 0.83, `RowHeight` 30, `VertOffset` 36): rows 0..4 are the card's saves in
  their order (FUN_001AFC68: the manager's list +0x29430, 0x40-byte entries, +0x21 the name, +0x2A the time, +0x34
  the city, +0x38 the percentage, +0x3C used, +0x3D a classic (`SS_Classic`) save), each `%s ( %d%%-%s )` (name,
  percentage, `San Diego` / `Atlanta` / `Detroit` / `Tokyo` from 0x675074.., not the string table) with the load
  action FUN_0037E2D8; then while there is room (min(saves + free / 0x9B, 5)) `SS_CreateNewSavegame` (FUN_0037E4D8:
  the keyboard, screen 0x11, heading `KB_EnterSaveName`), else `SS_NotEnoughSpaceForSavegame` without an action;
  then two blank rows (flag 1, no action) and `IO_ContinueNoSave` (FUN_0037E230: no save, state 0x0E; the
  profile stays in memory, the port's `Save::unsaved`). The saving
  variant (DAT_006144F5 set, the game options' `CM_ManualSave`, FUN_0034FDF0) labels a save `%s ( %s)` (0x6750D0:
  `SS_Overwrite`, then the name; a classic save `SS_SaveAs`) with FUN_0037E3C8: MenuConfirm 2 (`PM_Overwrite`, Yes /
  No with No selected; a classic save asks 1, `PM_OverwriteClassic`), whose yes (FUN_0033BAF0 case 2) runs
  FUN_0037E458 and FUN_0037E2D8 (state 3 with the row: FUN_005771D0 without a name → FUN_00575AB8 →
  FUN_001B0068, then FUN_005770D8 clears DAT_006144F5); free rows are `SS_SaveNewSavegame` (FUN_0037E4D8, the
  keyboard, 8 characters, whose name becomes the profile and the nickname, FUN_004BB7C0 / FUN_004BB890, before the
  write). The first selection is the newest save (FUN_001B1468, the greatest +0x2A), else 0
  (FUN_00587FF8).
- Events (FUN_0037F380) in states 1 / 2 / 8: back (triangle) → state 0x0F; others go to MenuSimple's FUN_003802C0
  (cross runs the row's action). The list's movement (FUN_00589050) does not test the row flag, so the blank rows can
  be selected and do nothing.

Ported (`frontend::save_select_items`, `Paused::save_select`, 2026-12-08) over the engine's profiles
(pc-save.md): the first five `saves/*.json` in file-name order, the newest (file time) selected; cross loads a
profile or continues without one into the main menu, triangle goes back to the title. The PC folder has no size
limit, so the free rows are always `SS_CreateNewSavegame`, which opens the name keyboard (below). The slot
text's city and percentage come from the save's `city` / `percent` (the PS2 reads them from the save file's bytes
0x12928 / 0x12929, FUN_001AFC88). The title and this screen share one `bg_savegame.swf`, as on the PS2: its
`savegamescreen` is 0 on the title (FUN_003632D0) and 1 here (FUN_0037EBC8; a fresh load sets it by the screen,
FUN_00322FC0), which moves the logo up and widens the panel (`Title::open_saves`, 2026-12-20). `mc3 <scene> --save-select
--shot x.png` renders it.

The save list (2026-12-08, `frontend::save_mode_items`, `Paused::save_mode_select`, `App::manual_save`): the game
options' `CM_ManualSave` opens it over the options; a save asks `PM_Overwrite` in the message box (background 6's
FeView record) and yes writes the session's data (the loaded save, or a new one) into that file; `SS_SaveNewSavegame`
opens the name keyboard, whose name (refused when its file exists) becomes the profile and the nickname; either
write makes it the loaded save and opens the main menu (screen 0x14). `IO_ContinueNoSave` drops the loaded save for
the main menu; triangle goes back to the game options. An overwrite keeps the slot's profile name (the PS2 passes no
name, so its card slot takes the session's name; the engine's files are named by profile). Classic saves are not
read, so `SS_SaveAs` / `PM_OverwriteClassic` do not occur. `mc3 <scene> --main-menu --options --game-options
--manual-save [--menu-select N] [--confirm] --shot x.png`.

## Keyboard

Screen 0x11 is no menu object: FUN_00339D58 shows the front end's keyboard (FUN_00339090) — `ChatKeyboard`
(FUN_00582468, 0x920 bytes, vtable 0x635660, front end +0x128), its heading `Keyboard_Heading` (FUN_00581348, font
`smallspace`, front end +0x124, text id at +0xC4) and the pad reader `hudKeyboardInput` (FUN_004208C8, +0x130).

- **Input** (hudKeyboardInput): 12 slots, each a pad bit (DAT_00714280, read live in PCSX2: 0x40, 0x10, 0x800, 0x100,
  0x1000, 0x4000, 0x8000, 0x2000, 0x20, 0x80, 1, 2), a PC key (DAT_007142B0: DIK Enter, Esc, Space, Tab, up, down,
  left, right, F1..F4) and an event (the getters 0x421354.. through the table 0x664300): cross −0x3FFFF448,
  triangle −0x3FFFF447, start −0x3FFFF434, select −0x3FFFF433, up / down / left / right −0x3FFFF446 / 445 / 444 /
  443, slot 8 −0x3FFFF416, slot 9 −0x3FFFF415, L2 −0x3FFFF414, R2 −0x3FFFF413. FUN_00341DA8 moves slots 8 / 9 to R1
  (8) / L1 (4) (FUN_00421318); by default they are circle / square. Each menu has its own reader (+0x50) and moves
  slots the same way: MenuArcade (FUN_0033C918) slot 8 → select, so its −0x3FFFF416 help is on select; MenuSimple
  (FUN_0037FD78) and MenuCtrlConfig (FUN_00381B48) slot 8 → circle; MenuSaveGameSelect (FUN_0037E188) slot 9 →
  square; MenuPause (FUN_00357820) and FUN_003778A8 slot 0 → cross. The ports: FUN_00421550 ors the buttons of the
  four pads (state 4, DAT_006BB574 stride 0x1C0) that the reader's mask +0x48 enables (per pad 0x70 · 16^port for
  slots 0..3, 0x10 · 16^port for 4..7, 0x40 · 16^port for 8..11), default 0x33331 (DAT_00618CE8): any pad drives
  the menus. FUN_00341DA8 gives the keyboard's reader 0x770 (pads 0 and 1); MenuDisconnect's activation FUN_0034E578
  narrows its reader to front end +0x220's controller (−1: all), its deactivation FUN_0034E8D0 restores 0x33331.
  Port: `Input::menu_pad_buttons` (the title menus) and the pause (`update_pause`, M-01).
- **Keys** (FUN_005829C0(rows, columns, buffer, text, flags); the front end's: 10 columns, buffer 0x78, flags 0x66;
  a key, FUN_00582920: +0 width in cells, +1 height, +2 kind, +8 / +0xC the unshifted / shifted label): flag 1 the
  digits `%d`, else 2 the digits with their shifted characters (`0!` `1?` `2@` `3.` `4_` `5:` `6-` `7(` `8)` `9,`),
  filling the first row; 4 the letters a..z / A..Z and `KB_Shift` (4 cells, kind 4); then the punctuation groups
  (kind 5) 8 `? ! . ,`, 0x10 `; : \ ) ( =`, 0x80 `- * + /`, 0x20 `<> ~^ // "* +# '% == $$ &[ ;]`, padded to whole rows
  by the letters' and groups' count; then `KB_Backspace` (3 cells, kind 1, cell +0x67), `KB_Accept` (4, kind 2,
  +0x69), `KB_Space` (3, kind 0, +0x66); flag 0x40 adds a side column outside the grid (`KB_Empty` rows (kind 0x0C),
  `Back` (0x0B), `KB_Set` (0x0A); reached by R2, FUN_00583A60, when +0x53 allows). Kinds 3 / 5 type their label.
- **Cursor** (+0x57 row, +0x59 column, +0x5B cell): FUN_00583620(vertical, forward) steps the row (FUN_00583560) or
  column (FUN_005835A0), wrapping, until the cell holds a key other than the current one that is allowed: not
  `KB_Accept` while the text is blank (FUN_005848F8: empty or spaces) unless +0x50, not `KB_Shift` unless +0x52,
  not punctuation while +0x54, not the side column's keys. FUN_005835E8 resets to row 0 column 1 and steps left.
- **Events** (FUN_00583B10): cross presses the cursor's key (FUN_00584668); triangle cancels (+0x4C, event
  0x40022791); start puts the cursor on `KB_Accept` (with a text or +0x50); the directions move; R1 presses the space
  key, L1 the backspace key (FUN_00584478); L2 toggles shift (+0x4A) when +0x52; R2 the side column when +0x53. After
  each event a cursor left on `KB_Accept` with a blank text goes to cell 0.
- **Press** (FUN_00584668): at the length limit (+0x74; FUN_005861F8 caps it at the buffer +0x70) space and
  characters do nothing; space types ` ` (when +0x51), backspace deletes, accept sets +0x4B (event 0x40022790) when
  the text is not blank (or +0x50), characters type the label (shifted with +0x4A), shift toggles (when +0x52).
- **Typed characters** (FUN_00583F10 over FUN_00234348's buffer, table 0x675760 for 8..32): 8 / 14 backspace, 10
  accept, 27 cancel, 32 space; others press the first key whose unshifted label it is (shift off for it) or, with
  +0x52, whose shifted label it is; punctuation keys not while +0x54.
- **Look** (FUN_00586218 reads `<name>.left`, `.top`, `.textLeft`, `.textTop`, `.keySpace`, `.textScale`,
  `.keyColor`, `.charColor`, `.selectColor`, `.fadeInDelay`, `.fadeOutDelay` from `chatkeyboard.ui`; the menu's
  activation overrides them, below). FUN_00585290 measures `W` in the `chat` font (+0x80, H) and draws each key
  (FUN_005850C8 → FUN_00584970) from `ui_keyboardparts` (FUN_00521ED0): the box keySpace · width wide and H + 6 high,
  centred on (left + keySpace · column, top + keySpace · row), the atlas cell by width (1: u 1..16, v 127..110; 2 / 3:
  1..48, 87..70; 4: 58..121, 127..110; others 1..160, 48..31; the selected key's 20 texels up, 25 for the widest,
  which is 21 high); the label in `chat` at textScale, at (textLeft + box centre x − (label width / 2 + 6), textTop +
  box centre y − label height / 2) (integer halves). Key and label share the colour: the cursor's key 0xC8C8C8
  (0xFF1616 for `KB_Shift` with shift on), a key the cursor skips 0x808080, the others charColor (alpha: the fade
  +0x94). Below the rows the text field: (left − keySpace / 2, top + rows · keySpace), keySpace · columns wide, 2H + 5
  high, atlas (1, 48)..(160, 23), keyColor (red (225, 20, 20) when the text is at its limit, which also holds the
  blink counter at 0), the text at (+10, +3) in selectColor and a `|` at the same place for 30 of every 61 draws
  (DAT_00623144). The duplicate-name warning (FUN_00586098: +0xA4 = 1.5 s, +0x56 = 1, the common sound entry 48
  `kAudSfx_SelectLeft` UI_NAV3_LEFT; the update FUN_00583F10 takes the frame time off +0xA4) shows the string
  `KB_Duplicate_Name` in place of the text, the field red while the blink counter is in 0..9, 21..29 or 41..49.
  Its only caller is MenuRacename's accept (FUN_0034F110, the race editor's name: trimmed, then FUN_00315F40
  compares it with the profile's 15 race names at 0x6BEC8E + profile · 0xCE4, stride 0xDC, skipping the one being
  renamed; no match → FUN_0033B480(0x0F)). The save name has no duplicate check on the PS2 (each card slot is its own
  save). The heading (FUN_00581550 at rest, state 0) draws its text at the menu's title position in
  (0.55, 0.41, 0.22, 1) over a shadow 4 left and 5 up in (0, 0, 0, 0.22), `smallspace` scale 1; its show (FUN_00581EA8,
  state 5) holds 0.1 s in place.
- **Save name** (MenuSaveGameSelect): the activation (FUN_0037E808, front-end pause state 7) sets textLeft −11, textTop
  −22, keySpace 30, textScale 1.1, charColor alpha 0.8, keyColor RGB 0.6, punctuation off (+0x54), shift off and
  not allowed (+0x4A / +0x52 = 0), the side column off (+0x53 = 0); FUN_0037E4D8 resets the cursor, clears the text,
  caps it at 8 (FUN_005861F8), sets the heading `KB_EnterSaveName` and shows screen 0x11 (`MenuOptionScreen` 5); the
  position is `KeyboardPosX` / `Y` and the heading's `KeyboardTitlePosX` / `Y` (FUN_00380D18). Accept: the name
  trimmed of spaces (FUN_00586110) becomes the profile (options +0x2E8, FUN_004BB7C0) and the card write runs (state
  4 → 0x0B → screen 0x14).

Ported (`keyboard`, `NameKeyboard`, 2026-12-08) for the save name: the layout, cursor, events, typing (PC: text
input, Backspace 8, Enter 10, Escape 27, arrows), the draw and heading; accept writes `saves/<name>.json` and opens
the main menu, cancel returns to the list. The engine's saves are files named by the profile, so a name whose file
exists is refused with the duplicate-name warning above (the race editor's on the PS2; a PC deviation, nothing is
overwritten). The front end's sounds (common.txt `UI_*` entries) are not played yet. The key press animation (key +4) and the fades are not
ported. `mc3 <scene> --name-keyboard TEXT --shot x.png` renders it; the look has not been compared with PCSX2 yet
(the traced label offset puts labels on the keys' top edges).

## Main menu

- MenuModeSelect (FUN_00353B90 on MenuSimple, vtable 0x629B88; front end +0x58) is screen 0x14, the entry for
  DAT_00617984 = 0 (FUN_00344CD8: screens 0x29 and 0x28 stacked under it, background 0 `bg_main.swf`, front-end
  movie mode 9). The overrides: activation FUN_00353C50, deactivation FUN_00353DC0 (FUN_00380250), items
  FUN_00353FC0, update FUN_00353DE0, events the MenuSimple FUN_003802C0.
- Activation: the list (`PauseMenuList`, +0xF0) is set to mode 0 (vt+0xB8), MenuSimple's activation lays it out
  from `menumodeselect.ui` (`tune/ui/<lang>`: `ScreenX` 40, `ScreenY` 177, `TextZoom` 1.1, `RowHeight` 33,
  `VertOffset` −9), the items are built, and the front-end movie DAT_00617980 +0x6B4 gets `MenuOptionScreen` = 3
  (FUN_003207F8; the update puts 3 back whenever it differs). In the front end (pause state 7) FUN_00502D78 is called
  with per-city values (city 0: 105, 155, 170; 1: 125, 175, 210; 3: 55, 85, 170; others 114, 155, 160) and
  DAT_0061B170 (not traced yet).
- Items (FUN_00353FC0): `CM_Career` (FUN_00353E98: DAT_00617AE0 = 0, screen 0x1C via FUN_00346A98, DAT_00617AEC = 0),
  `CM_Tokyo` (FUN_00353ED0: the same with DAT_00617AEC = 1), `CM_Arcade` (FUN_00353E60: DAT_00617AE0 = 0, FUN_0033D4B8,
  FUN_0033EA98, screen 0x19), `CM_Networking` when (DAT_006144F0 +0x293E0 or the PAL byte DAT_0061C4A4) and
  DAT_00614430 +4 (FUN_00353F08: screen 0x1E). DAT_00614430 is the App object (FUN_001A11C0, vtable 0x6237B8);
  App_Init (0x1A12D0) stores in +4 the result of FUN_001F7350, the IOP module load (FUN_00246830) of `dev9`
  (`cdrom0:\SYSTEM\DEV9.IRX;1`, the network adapter's driver), so the entry needs the adapter. The PAL byte
  DAT_0061C4A4 is 0 in the data, `GE_EXIT_TO_RE` (FUN_0033B480(9)), `SD_Garage` when the garage has
  cars (DAT_006E08FC; FUN_0033B480(0x0C)), `CM_Options` (FUN_00339D58(7)) and `CM_QuitGame` (FUN_0033B480(0x26));
  then FUN_00587FF8(list, 0, −1) selects the first.
- Back (triangle, −0x3FFFF447) does nothing on screen 0x14 (FUN_003802C0).
- The list's movie feed in the front end (FUN_0033F6D8 / FUN_00340A78 with the pause state 7) goes to the front-end
  movie: `offSetX` = list x (+0x4C), `offSetY` = y + `HilightYOffset` − 20 (or (y + offset) · 480 / 448 when the
  list's +0x431 is set, which only the message box's lists do, FUN_003657D0), `lineheight` = RowHeight · 480 / 448,
  `scrollable` (the selected item is a slider), `currentselection` (the selection less the first shown, one less
  when FUN_0058A478 says so) and `actualselection`.
- MenuConfirm (FUN_0034AA68, vtable 0x628CA8, front end +0xB8) is screen 6: FUN_0033B480(n) stores n at front end
  +0xFC and switches to it; its activation (FUN_0034AAF0) opens the message box +0x10C with the question
  FUN_0033B580 picks for n (in the front end: 9 `PM_AreYouSureExitToEditor`, 0x0C `PM_AreYouSureExitToGarage`, 0x26
  `PM_AreYouSureQuitGame`; the `_Warn` texts are for a race before its state 6), with FUN_00365E68(box, text,
  0x0C, 8): FUN_00365EC8 lists the buttons the mask asks for (4 `Yes`, 8 `No`, 1 `Accept`, 2 `Cancel`, in that order,
  each item's value its bit) and selects the default 8. The box (FUN_00364F50 `Reset_Confirmation`, vtable 0x62ADA8;
  its init FUN_00365070) has the list `Reset_Confirmation-ListMenu` (+0x60 +8) and the description text widget
  `Reset_Confirmation-Description` (+0x60 +0xC, `smallspace`, FUN_004249E8 scale 0.8), tuned by
  `reset_confirmation.ui` (description at 40, 200 in a 425 × 140 box, shadow 3, 3; list at 165, rows 35, column 0
  138 wide centred). Its update FUN_003657D0 in the front end moves the list to the description's y + the text's
  height (text vt+0xC8) and sets the list's +0x431 (the movie feed's message-box `offSetY`); in a race it feeds
  `offSetX` / `offSetY` / `highlightOffsetY` 87 / `targetMenuHeight` / `targetMenuWidth` 640 to the pause movie.
  Each front-end background switch (FUN_00322350 / FUN_00322308 → FUN_00323908, while the box exists; it is built in
  the front end's constructor FUN_00341DA8) applies FeView's record for the background (FeView +0x820 + 4 · bg,
  bg 6 storing 5; records `Msg Box Main Menu`, `Arcade`, `Career`, `Options`, `Networking`, `Save Game Select`,
  `Title Screen`, `Language Select`, FUN_003665E0 defaults PosY 0, TextZoom 1, RowHeight 30, VerticalOffset 0,
  HighlightYOffset 0) with FUN_00366248: PosY → the description's y, TextZoom → the description's scale and the
  list's zoom, RowHeight → list +0x60, VerticalOffset → the text columns' OffsetY (FUN_0033FCD8), HighlightYOffset
  → +0x42E. The keys are `MsgBox<Name>.<field>` in `feview.mc3feview` (FUN_00366630); the main menu's is PosY 200,
  TextZoom 1, RowHeight 35, VerticalOffset 5. So the init's 0.8 and the tune's ScaleX are both replaced.
  Events (FUN_00365AC0): cross and start send the selected item's value (0x4001E71C), triangle the first item whose
  value is 2 or 8 (FUN_003663C0). MenuConfirm's FUN_0034AC50 then answers: 1 / 4 → FUN_0033BAF0, 2 / 8 →
  FUN_0033BA88 (back to the screen that asked, FUN_0033A270(0)). Yes to 0x26 releases the save select's profile object (+0xB0 +0x12C, FUN_00577980),
  clears DAT_006144F5 and goes back to the title (FUN_0033A270(0x29)); 9 runs MenuPause FUN_00358318, 0x0C
  MenuModeSelect FUN_00353F38 (outside the career's mode 2 the request 0x12 alone; the garage's exit then comes
  back to the front end. Ported 2026-12-20, `App::confirm_answer`).

Ported (`frontend`, 2026-12-08): the items (network hidden, the garage entry when the loaded save's garage has
cars, `Game::main_menu_context`), the layout, the
`bg_main.swf` feed, and start on the title screen opening the save game select (below; straight to the main menu
when `--profile` chose the save already).
Quit Game, Race Editor and Garage open MenuConfirm's box (`frontend::ConfirmLook`, `Paused::open_confirm`; `mc3
<scene> --main-menu --menu-select 5 --confirm --shot x.png`): yes to Quit Game returns to the title screen with no
profile; the race editor's and garage's yes open them. `mc3 <scene> --main-menu --shot x.png` renders it.

## Arcade

- MenuArcade (FUN_0033C750(this, `MenuArcade`, 10, 0x1A) on MenuSimple, vtable 0x628768; front end +0x5C) is screen
  0x19 (background 1 `bg_arcade.swf` when entered from FUN_00344CD8). Its constructor makes a help box (`%s_Help`,
  FUN_00424CF8, +0x120, at 125, 300, size 360 × 600) and stores the screen that follows, 0x1A (MenuCustom), at
  +0x13C. Overrides: activation FUN_0033CB00, deactivation FUN_0033CEE0 (hides the help box), items FUN_0033ECC0,
  update FUN_0033D150, events FUN_0033D2D0.
- The race set-up DAT_00619B18: +0 city (game order sd, atlanta, detroit, tokyo), +0x18 race type, +0x68 the race's
  name (its `.loc` name, FUN_004BE760; FUN_004BE668 finds its index by name, FUN_004B95E0), +0x48 a user race of the
  race editor (with +0x47 its slot), +0x4C / +0x50 racers, +0x120 + i · 0x2C the players' car configs. The main
  menu's Arcade (FUN_00353E60) clears the front-end mode DAT_00617AE0, copies the session's set-up DAT_00619B14
  into it (FUN_0033D4B8 → FUN_004B6BD8: a city ≥ 4 becomes 0, a cruise-like type 0 / 1 / 3 becomes 0 with the
  city's cruise race FUN_004B7A98) and resets the players' slots (FUN_0033EA98).
- Activation (FUN_0033CB00): a type FUN_0033D9A0 refuses steps the type forward (FUN_0033DDA0(1)), a locked city
  (FUN_004D42A8) steps the city forward (FUN_0033D9E8(1)), an unavailable race (FUN_004D43B0) steps the race
  forward (FUN_0033DDE0(1)); the heading is `CM_Arcade` (FUN_00346FD8).
- Items (FUN_0033ECC0, all list kind 2, so left / right call the action with −1 / 1 and the movie shows arrows):
  the city `CM_<city>` (FUN_0033D9E8), the race type (FUN_0033DDA0; label FUN_0033EBD0: 0 / 1 `HS_short_Cruise`, 4
  `HM_Unordered`, 7 `HM_Ordered` for a one-lap race else `HM_Circuit`, 8 `HM_Blitz_Local`, 9 `HM_Blitz`, 10 / 15
  `CM_Battle_Mode_Capture_The_Flag`, 13 `CM_Battle_Mode_Tag`, 16 `HM_Lose_the_Cops`, 17 `HM_Destroy`, 18
  `CM_Battle_Mode_Frenzy`, 19 `HM_Last_Man_Out`, 20 `CM_Battle_Mode_Paint`, 21 `HM_Autocross`, 22
  `HM_Ordered_Track`; a user race shows `GE_EXIT_TO_RE`), the race `CM_<race name>` (FUN_0033DDE0; not for a
  cruise), the racers `CM_<n>_Players` (FUN_0033DF48: offline 1 .. min(2, connected pads)), and per player a car
  entry (FUN_0033E520 → the car select FUN_00348018; label `Player0_Vehicle` / `Showroom0_Vehicle` with the car).
- Car select (FUN_0033E520: player = the selected row − screen byte +0x130, the first car row): FUN_00348018(front
  end, 0, dir, −1, 1, player) steps the player's car (DAT_006F2CF0[player]: 0 a garage slot DAT_006E0900 +
  DAT_006F2CF2[player] · 0x104, count DAT_006E08FC, current DAT_006E08FD; 1 a showroom car DAT_006E2778, one carcfg
  per vehicle-list entry, the career garage of customisation.md), then copies the chosen record into the set-up's
  car config (+0x120 + player · 0x2C, FUN_004AE0A8). From a garage slot: the next allowed slot in dir
  (FUN_00347F10), else the showroom from its end in dir (FUN_00347DE0), else the garage from its end. From a
  showroom car: the next showroom position (the vehicle's +0x12) in dir, else the garage from its end, else the
  showroom from its end. Showroom positions run over DAT_006E0178 (FUN_004B1D88: a vehicle's `UIOrder` is its
  position, the others fill the free positions in `vehicle.lst` order). Allowed (FUN_00347AA8 with filter −1): the
  name (+0xDF) is not `blank` (a special edition, vehicle +0x14, would be refused only with its last argument 0);
  showroom cars also need FUN_004D4638 (unknown names pass; else DAT_00619B1E, the `VP` rules default on, or the
  `VP_ARCADE` rules default off). The label (FUN_0033ECC0): `Player0_Vehicle` (`P%d Owned:`) with the slot's profile
  name (+0xF5), or `Showroom0_Vehicle` (`P%d Stock:`) with `<+0xDF>_short`, joined by `%s %s`.
- City (FUN_0033D9E8): (city + dir) mod 4 until a city with races that is unlocked (and, in a front-end mode other
  than 0, Tokyo only with set-up +0x3C == 1); on a change the type is stepped +1 then −1, the city's first race
  named and walked forward, stepping the type in dir until a race is found.
- Race type (FUN_0033DBB0): types −1 ..= 22 in steps of dir, skipping 15 (`bomb_tag`); `cp_ordered` (7) comes twice,
  one lap then circuit forward (the screen's +0x131); type −1 is the race editor's user races (FUN_0031AB48,
  FUN_0031A370), skipped when there are none. Each step names the city's first race and walks forward
  (FUN_0033D6F8); it repeats until the walk succeeds. From a user race (set-up +0x48) the next type is 0 forward,
  22 back. Type −1 clears the set-up's name (0x652566, empty), +0x47 = DAT_00616465, +0x48 = (it ≠ 0xFF), picks
  record city · 15 + 0 (FUN_0031A370(city, 0)) and walks: FUN_0033D6F8 with +0x48 starts at DAT_00616465 and
  accepts the working copy when the city is below 4, FUN_0031AB48 accepts it and its type equals the set-up's or
  the app state is 7 (MC3Frontend); else the slot steps by dir mod 15 and is picked (+0x47 the slot, +0x18 its
  type), failing back at the start. The race step FUN_0033DDE0 with +0x48 picks slot (DAT_00616465 + dir) mod 15 and
  walks from it. The items (FUN_0033ECC0) then read `GE_EXIT_TO_RE` for the type and `%s` of the working copy's
  name for the race (0x33EED8 / 0x33EF98). (`ArcadeSetup::user`, `walk_user_races`.)
- Back in the front end from a race (FUN_00345198 → FUN_00345090): a set-up on a user race stays on it while its city
  has a user race of the session's type (FUN_0031A308: one of the 15 records with 2 to 32 checkpoints and that type at
  +0x15). Otherwise, or when the city is locked (San Diego then), it goes to the city's first race of type 0 (cruise,
  FUN_004B7A98) with +0x48 cleared. MenuArcade's activation (FUN_0033CB00) then picks the slot DAT_00616465 again and
  steps the type forward when FUN_0031AB48 refuses that record. (`ArcadeSetup::return_from_user_race`, `validate`.)
- The walk (FUN_0033D6F8(set-up, dir, one lap)): from the named race, in steps of dir, the first race whose type is
  the set-up's, allowed (FUN_0033D9A0), a `cp_ordered` with laps == 1 as the flag, and available (FUN_004D43B0),
  naming it; coming back to the start it fails, except for a cruise (type 0), which succeeds there.
- Race (FUN_0033DDE0): the race after the named one in dir (wrapping), then the walk in dir (result unchecked).
- Cross (FUN_0033E298): the help box closed, the set-up loads the named race (FUN_004BE370: type, time, weather),
  or with +0x48 set skips that load and takes the working copy's time, weather, traffic, pedestrians and type
  (DAT_006C2D18 +3, +4, +6, +7, +5). MenuCustom's choices replace them unless left at −1 / 4 (FUN_0034BAC0, and again
  at the start, FUN_0033E630, which also takes the record's city and name),
  the players' cars come from the garage slots (DAT_006E0900 / DAT_006E2778 by DAT_006F2CF0 / F2), a few race
  defaults are reset (DAT_00619D78 = 1, D7C / D80 = −1, D84 = 0, D88 / D8C = 4, D81 = 0) and screen 0x1A (MenuCustom)
  follows (FUN_0034B510). Select (−0x3FFFF416) opens the help box with the race type's text (FUN_0033CF40:
  0x652686.. by type); triangle goes back (FUN_003802C0: racers = 1, FUN_0033A270(0)).
- Update (FUN_0033D150): `MenuOptionScreen` 1 (3 with front end +0x21E), `ShowTxtPromptHelp` 1, `ShowPrompt` 1.

Ported (`frontend::ArcadeSetup`, 2026-12-08): the set-up from the command line's race (or the scene's city), the
activation checks, the city / type / race steps and the walk over the cities' `.loc` lists with the profile's
unlocks, the items over `bg_arcade.swf` (the city a value item only with more than one city unlocked,
FUN_00380AC0(this, 0)); cross goes on to MenuCustom; the car select (`frontend::CarLists`,
2026-12-08) over the profile save's garage slots (pc-save.md; player 1 starts on the current slot) and the showroom with
the profile's unlocks (without garage slots the command line's car stands for player 1's as a showroom car, else
the first unlocked one), the chosen car's
model loaded for the race; the help box (`frontend::HelpBox`, below). `mc3 <scene> --arcade [--arcade-steps 1,2] --shot x.png` renders it.

## Career menu

MenuCareer (FUN_00348CB8 on MenuSimple, vtable 0x628A88, front end +0x68) is screen 0x1C (background 2,
`bg_career.swf`); the main menu's `CM_Career` (DAT_00617AEC = 0) and `CM_Tokyo` (1) open it. Its constructor makes a
help box `MenuCareer_Help` (+0x120) at 80, 120, 360 × 600 with `NO_COP_FOR_YOU`. Overrides: activation FUN_00348EA8,
deactivation FUN_00349060 (hides the help box), items FUN_003499C8, update FUN_00349280, events FUN_003491C0.

- Activation: the city (screen +0x130 and the session's +0) is the career's `CurrentStrictlyCareerCity` (career +0x0C
  → +0x54), or 3 for Tokyo; FUN_00349920 then keeps +0x54 when the current city +0x50 is Tokyo, else makes a city
  whose `C` rule (FUN_004D42E8) fails 0. Heading `CM_Career` / `CM_Tokyo`, `MenuOptionScreen` 1 (the update repeats
  it with `ShowPrompt` 1); in the front-end state FUN_00502D78 gets per-player-count values (not traced).
- Items (FUN_003499C8): Continue (plain, FUN_003496C8): `BuyACar` with an empty garage (DAT_006E08FC = 0), else
  `ContinueCareer` / `ContinueCareerStart` by whether the task `CareerStart` / `CareerStart` is retired
  (FUN_004D3A10 + FUN_004D3C38; an unknown type counts as retired), or for Tokyo `ContinueTokyo` /
  `ContinueTokyoStart` by `Movie` / `TokyoNavIntro`. With cars, outside Tokyo and Atlanta's `C` rule holding: the
  city `CM_<city>` (FUN_00349370; a value item when FUN_00380AC0(this, 1) finds more than one city with races whose
  rule holds, else plain). With more than one car: the current slot's profile name (+0xF5; FUN_00349320 =
  FUN_00348018(front end, 1, dir, …): the garage only), the slot's config copied to the session's car first. With
  cars and the career or Tokyo started: `SD_Garage` (FUN_003498C8). Then `KB_EnterNickname` (a link to screen 0x3E,
  FUN_00346A00) and, with cars and FUN_00360DE0 > 0 (the statistics categories with records, "Stats screen"),
  `StatsDisplay` (screen 0x39). With none
  of the optional items the movie's `showbar` is 0.
- City (FUN_00349370): (city + dir) mod 3 until a city with races (+0x14 > 0) whose `C` rule holds; the career city
  is set (FUN_004C7958) and the garage camera (career +0x20..+0x2C): sd (358, 0, −42, 334), atlanta (308.5, 0.2,
  173.6, 358.6), detroit (−160.8, 0.1, −64.4, 325.7), else (0.8, 1.1, 0.4, 325.7).
- Continue (FUN_003496C8): copies the race options DAT_00619D70..74 into the session (+0x10A..+0x10E); a cop car in
  the current slot (FUN_004B2178) shows the help box instead (FUN_003490B0); else the career city is set (or 3); with
  no cars and the task `GoToGarage` / `GarageAtCareerStart` retired, showroom record 0 becomes the session's car
  (DAT_006F2CF0 = 1, DAT_006179B5 = 1) and FUN_003498C8 runs (the career starts in the garage: FUN_004C05C8); else the
  career starts in the city (FUN_004C0270(career +0x50)), both through FUN_004C0898 / FUN_004BFB88 / FUN_004C00D0.
- Events (FUN_003491C0): with the help box shown any event closes it (FUN_00349138), else MenuSimple's.

Ported (`frontend::career_items`, `CareerMenu`, 2026-12-08; `--career` / `--tokyo` with --shot): the items from the
profile's rules and tasks, the city step, triangle back to the main menu. Continue (2026-12-08, `App::career_continue`)
starts the career root in the city (reset, `Root::cruise`, the update, `leave`; the root made on first use and loaded
from the profile's career stream when it has one) and takes the state it left: 5 plays its movie and reports its end
(`teardown`, `movie_done`, update, `leave`, again), 4 loads its race from the set-up block (`Career::session`: the
city's `.loc` race, the conditions' time and weather, the mediator's racer slots with their configs and upgrades), 3
loads the city's cruise in the conditions' time and weather with the garage's current car; the city menu (1) is MenuCareer:
the leave FUN_004C00D0(…, 0) requests app states 8 and 0x16 (state 7, FUN_001A5B08, the front end), which enters at
DAT_00617984, and every path to root state 1 sets it to 2 first (the garage's exit FUN_00332220 with career event 5;
Go to Menus FUN_0033BF48, which leaves with 1 and makes its own requests), so screen 0x1C (`App::open_career_menu`).
The garage (7) leaves through request 0x12 (app state 5, FUN_001A6470: DAT_00619B00 = 5, the game states 0..2 and 4
reloaded): the port loads the career city with `--garage` (customisation.md "Where the garage runs"). A new career with a car plays `Story/Sgameint`
and `Tutorial/Tcustom`, then asks for the garage; the next Continue plays `Tutorial/Tordchek` and starts CareerStart's
race, `sd_drag_easy_firstrace_race01` against three hookman cars. The garage comes from the profile's save
(`--profile`, pc-save.md); without one it is empty and the list is `BuyACar`, `KB_EnterNickname`. The selected profile loads its retired tasks before the main menu builds the career
list. The live profile is also passed to the scene loader before it evaluates vehicle and ability locks.
Selecting a different save resets the previous career. Left and right on the car item use FUN_00349320
with the garage list only. The chosen version travels with the in-memory save through scene changes.
SD_Garage uses the menu's city and FUN_003498C8 / FUN_004C05C8 to request state 7. In a disposable
two-slot profile after Rites of Passage, switching TC to Zed and opening Garage loaded the 350Z and
saved slot 1 on exit. The cop-car help box remains open.

## Stats screen (MenuStatsDisplay)

Screen 0x39 (`MenuStatsDisplay`, FUN_00360860 on MenuSimple, vtable 0x62A958), linked from MenuCareer's
`StatsDisplay` (FUN_00346A00 keeps `bg_career`), tuned by `menustatsdisplay.ui`. Besides its menu list (+0xFC) it
holds the front end's `StatsList` (+0x138) and `StatsHeadings` (+0x13C) (FUN_00360A10), a 0x200 × 0x30 query buffer
(+0x120), per city a 23-bit set of race types (+0x140..) and a circuit flag (+0x150..), and a 5-bit category set
(+0x154). The heading is `CM_Internet_Leaderboard` ("Stats", every update, FUN_00346FD8).

- Queries (FUN_001E6B78): the statistics table (career +0xAC8, `stats::Stats`) records accepted by a filter object
  copied to the buffer. Filter 0x623870 (FUN_001A8808): the key text (FUN_004BEDA8 `%c%c%c%c_%d`) starts with its
  letter, and its id is −1 or the `sId`. Filter 0x623860 (FUN_001A8880): the letter, then the race the `sId` names
  (race bits 0..11, city bits 12..15, FUN_001A8598): the city when +5 is set and the type when +0x0C is; type 7
  (`ordered`) also matches the circuit flag (+0x14) against laps (record +0x10) > 1.
- Categories (FUN_00360DE0): the letters `g`, `k`, `c`, `r`, `v` (bits 0..4) with records: `ST_Game`,
  `ST_Career`, `ST_Cities`, `ST_Races`, `ST_Vehicles`. MenuCareer shows `StatsDisplay` when any has.
- Activation FUN_00360C18: the play time DAT_00614438 (the main loop adds every frame's time, 0x1A2858) goes into
  `ghTP` in hours (FUN_004BEFD0, add) and is cleared; the categories, then FUN_00362618: each `r` record marks its
  city's race type, or (type 7 with laps > 1, FUN_00362918) its circuit flag; the filter's selection (+0x12C city,
  +0x130 type, +0x134 circuit) is the first city with a mark and its first type, else its circuits. State 0.
- The lists by state (+0x128, vt+0xE4 FUN_00360D68):
  - 0 (FUN_003611D0): the categories with records; the selection stays on the last category (+0x124) when it still
    has records, else the first that has. Cross (FUN_00361038): `ST_Races` goes to state 2, the others query their
    letter and go to state 1.
  - 1 (FUN_00361400): the menu hidden, `StatsList` / `StatsHeadings` shown (FUN_003622A8). Categories 0..2
    (FUN_00361650): a row per record from the last, `ST_<key text>` in column 0 and the value in column 2;
    none gives `ST_NoStatsHereYet`. Races (FUN_00361820): a row per race (`CM_<.loc name>`), made at the race's
    first record from the last, `-` in columns 2 and 4 until `r:TI` (column 2) or `rASP` (column 4, format `}`)
    fills them; the headings `ST_r:TI` / `ST_rASP` in columns 2 and 4. Vehicles (FUN_00361BA8): the same with the
    vehicle table's name and `vWIN` / `vDST` (format `}`).
  - 2 (FUN_00361490): `ST_ShowRaceStats` (cross: FUN_00361158 queries the races of the selection, state 1), the city
    `CM_<city>` (a value line when FUN_00380AC0(this, 0) finds more than one unlocked city with races;
    left / right FUN_00362340: the next city mod 4 that has the type, or else another of its types), the race type
    (FUN_0033EBD0, `ordered` as `HM_Ordered` / `HM_Circuit`; left / right FUN_00362428 → FUN_00362468: the next
    type the city has, mod 23, `ordered` visited as sprint then circuit, FUN_00362548 / FUN_003625A8).
- Events FUN_00361F70: triangle in state 1 goes to state 2 for the races, else 0; in state 2 to 0; in state 0 back
  (FUN_0033A270). The rest are MenuSimple's (FUN_003802C0). The update FUN_003620F8 sets `showbar` 0 and
  `MenuOptionScreen` 6 in state 1, else 1 and 1.
- Values (FUN_00362B70) by the key's second character, or the list's override: `:` `%d:%02d:%02d` (minutes,
  seconds clamped 0..59, hundredths, FUN_00362A78); `%` `%d%%`; `m` `%.1fft` (× 3.281), or `%.1fm` in another
  language or on the PAL disc (DAT_0061C4A4); `k` `%.1fmls`, or `%.1fkm` (× 1.609344) in another language; `v`
  `%.1fmph` / `%.1fk/h`; `}` `%.1f` (× 1.609344 in another language); `s` `%.2fs`; `h` `%d:%02d` hours and minutes;
  `$` the money (FUN_003240B0); else by the value's type `%d` or `%.1f` (nothing when negative). The values are read
  never below 0 (FUN_003629E0 / FUN_00362970).

Ported (`statsscreen`, `StatsMenu`, 2026-12-08; `--career --stats-display PRESSES [--stats-record K[@SID]=V,...]`
with --shot): the categories, the three states, the race filter, the formats, the play time into `ghTP`. The table
is the engine's `Game::stats`, kept across race loads and in the save (`stats`, pc-save.md).

## Nickname (MenuNickname)

Screen 0x3E (`MenuNickname`, constructor FUN_00357238, vtable 0x629EB8), linked from MenuCareer's
`KB_EnterNickname` (FUN_00346A00, which keeps the career's `bg_career`). The constructor's keyboard positions are
`KeyboardPosX` / `Y` 125 / 150 and `KeyboardTitlePosX` / `Y` 60 / 95; `menunickname.ui` sets 125 / 167 / 80 / 110.

- Activation FUN_003572F8: the front end's keyboard (+0x128) takes the nickname (options +0x4F4, DAT_006E088C) as its
  text and is shown; punctuation on (+0x54 = 0), textLeft −12, textTop −15, keySpace 30, textScale 1.1, the
  character alpha 0.8, the key colour 0.6, at most 20 characters (FUN_005861F8(0x14)), shift allowed (+0x52 = 1),
  the R2 side column off (+0x53 = 0, its open state +0x4D = 0); heading `KB_EnterNickname`, `MenuOptionScreen` 5,
  the screen heading `CM_Nickname`, widget +0xFC hidden.
- Update FUN_00357628: an accepted text (+0x4B) is trimmed (FUN_00586110) and, longer than one character, given to
  FUN_004BB890, which, when it differs from the nickname, clears options +0x343, copies it and marks the options
  changed; the screen stays. A cancel (+0x4C) clears the text.
- Events FUN_003575B0: the keyboard's events, then triangle (−0x3FFFF447) goes back (FUN_0033A270) unless the screen
  is 0x13. Deactivation FUN_00357550: the keyboard hidden, widget +0xFC shown.
- The nickname's other writers: a new save sets both the profile name and the nickname to the typed name
  (FUN_0037EBC8 / FUN_005771D0); the options reset clears it (0x4BC8DC). Readers: the racer names (below) and
  MenuRacename (0x34EDF8).
- Racer names: the race's GO (FUN_003EDF18) names the local players first (FUN_003D1388): player 0 of a one-player
  session (session +0x50 = 1) with a profile (DAT_006E0680, options +0x2E8, not empty) takes the nickname, every
  other `Player` formatted `%s %d` (0x65FAE8) with its number; then the opponents (FUN_003DD2D0), whose names skip
  the players'. Online FUN_003D12E8 uses the nickname or the network names.

Ported (`NameKeyboard::for_nickname`, `Paused::nickname`, `update_nickname`, `race::local_player_name`, 2026-12-08;
`--career --profile NAME --nickname TEXT` with --shot): the save keeps the nickname (`save::Save::nickname`, pc-save.md;
a save written before it keeps the profile name), an accepted change writes the save; without a profile it lives for
the session. The player's racer name feeds the opponents' name list and Last Man Out's `%s Eliminated`.

## Help box

MenuArcade's help box (+0x120, FUN_00424CF8: the text widget class, vtable 0x631E90 over FUN_00424520 / 0x631DB0) is
tuned from the screen's `.ui` as `MenuArcade_Help.*` (FUN_00428510 → FUN_00422848; the constructor's 125, 300 and
width 360 stand where keys are missing; `menuarcade.ui` gives PosX 125, PosY 130, BBoxWidth 302, BBoxHeight 600,
Alignment 1, Scale 1, EnableShadow 0). FUN_00424A18 copies the tuning into its text box (+0x80, FUN_002BB7C8:
flags 0xF02, colour 0x80FFFFFF; FUN_004245F0 adds flag 8, wrap): bottom +0x10 = BBoxHeight − 1, right +0x18 =
BBoxWidth − 1, scale +0x30 / +0x34 = ScaleX / Y, and Alignment 0 / 1 / 2 → flag 1 (centred) / 2 (left) / 4 (right).
The widget fields: +0x4C / +0x50 position, +0xC0 / +0xC4 width / height, +0xC8 alignment, +0xCC shadow on, +0xD0..DC
shadow colour (default 0, 0, 0, 0.5), +0xE0 / E4 shadow offset (3, 3), +0xE8 / EC scale.

- Text: vt+0xDC (FUN_004250E0 → FUN_00425160) looks the id up in the string table (the entry's font, `smallspace`
  for the `FE_*_HELP` texts, and its scale 1.0 / 1.0, offsets 0) into the text object +0x124.
- Draw (FUN_00424F88, when shown): with the shadow on, first in the shadow colour at the offset, then
  FUN_002BE880(x, y, text, box) → FUN_002BC8A0. The wrap there: a glyph whose right end (scaled pen + scale · w)
  reaches the box's right edge starts a new line at the box's left edge (+0x14) + 0.499, from just after the line's
  last space when there is one (the space is not drawn), else at that glyph. With flags & 0x805 == 0x800 (left)
  glyphs outside the box are dropped.
- MenuArcade's select (FUN_0033D2D0 → FUN_0033CF40, offline only, and not while front end +0x90 has its +0x2C4 set)
  hides the list (vt+0x6C 0, vt+0x9C 0), sets the text by race type (0 `FE_CRUISE_HELP`, 4..6 `FE_UNORDERED_HELP`,
  7..9 `FE_ORDERED_HELP`, or `FE_LASTMANOUT_HELP` with set-up +0x46 on, 10 / 15 `FE_CTF_HELP`, 13 `FE_TAG_HELP`, 18
  `FE_FRENZY_HELP`, 19 `FE_LASTMANOUT_HELP`, 20 `FE_PAINT_HELP`, 21 `FE_AUTOCROSS_HELP`, 22 `FE_TRACKRACE_HELP`;
  other types keep the last text), sets the movie's `showbar` to 0 and shows the box. While it is shown, cross,
  triangle and select close it (FUN_0033D0C8: `showbar` 1, box hidden, list shown) and other events pass to the
  base. The deactivation FUN_0033CEE0 hides it.

Ported (`frontend::HelpBox`, `Font::wrap`, 2026-12-08); `--arcade-steps …,s` opens it in a shot.

## Race options (MenuCustom)

- MenuCustom (FUN_0034B118(this, `MenuCustom`, 10, 0x1B), vtable 0x628EC8; front end +0x60) is screen 0x1A, after
  MenuArcade's cross; the screen after it is 0x1B (MenuCustomRaceType, +0x64). Overrides: activation FUN_0034B708
  (`ShowTxtPromptHelp` 0), items FUN_0034BC10, update FUN_0034B7C0, events FUN_0034BB60 (cross → FUN_0034BAC0).
- The options: DAT_00619D7C time (−1 the race's, 0 dawn, 1 midnight, 2 dusk), D80 weather (−1, 0 clear, 1 cloudy,
  2 rainy), D8C pedestrians, D88 traffic (4 the race's default), set-up +0x1C power-ups, +0x40 opponents, +0x120
  the forced opponent car. MenuArcade's cross resets them (time / weather −1, traffic / pedestrians 4, D78 = 1,
  D84 = 0) and sets +0x40 = FUN_0034B3A8 (autocross 6, else the race record's `OpponentCount` +0x0F capped at 5,
  or 3 with two players; user races 3 / 4 / 5); FUN_0034B510 clears the eight opponent slots (car −1).
- Items (FUN_0034BC10, all value items): time (`RO_Any_TOD` / `RO_Dawn` / `RO_Midnight` / `RO_Dusk`, FUN_0034B980;
  action FUN_0034B2D8 wraps −1..=2), weather (`RO_Any_Weather` / `RO_Clear` / `RO_Fog` / `RO_Rain`, `RO_Snow` in
  Detroit, FUN_0034B900; FUN_0034B340 wraps −1..=2); unless autocross / track (21 / 22) pedestrians
  (`RO_Pedestrian_Density_*`, FUN_0034B9E0; FUN_0034B1D0 toggles 4 / 0), traffic (not for frenzy 18;
  `RO_Traffic_Density_*`, FUN_0034BA50; FUN_0034B258 toggles 4 / 0 offline, cycles 0..=4 for a user race) and,
  except cruise / frenzy / autocross, power-ups (`RO_PowerUpsAct_Player_Activated` / `RO_PowerUpsMode_None`,
  FUN_0034B8E0; FUN_0034B218 toggles); for every type but cruise, tag, frenzy and autocross the opponents
  `CM_<n>_Opponents` (FUN_0034B468: 0..=max wrapping) and, with any, the opponent car (`Opponent_Car` and
  `DefaultOpponent` or `<car>_short` joined by `%s %s`; FUN_0034B598 steps through the vehicle table DAT_006E0170
  over cars FUN_004D4678 allows).
- Cross (FUN_0034BAC0): a time / weather other than −1 goes into the set-up (+4 / +8), pedestrians / traffic other
  than 4 into +0x10 / +0x0C, then screen 0x1B.
- Update (FUN_0034B7C0): while the selected row is a value row it sets `MenuArcadeSelected` = row +0x2D8 + 7,
  `MenuOptionScreen` 1, `ShowTxtPromptHelp` 0 and the heading `CM_Arcade` (not fed yet: the row fields are not
  traced).

Ported (`frontend::CustomOptions`, 2026-12-08): the options, their items and steps; cross from MenuArcade opens it,
triangle goes back, cross loads the race with the chosen time and weather (the scene variant) and the traffic
option (`--traffic`, set-up +0x0C, copied into the session by FUN_004B6BD8; the session reset FUN_004BDDE0 starts
it and +0x10 at 4), applied as traffic.md "Race density" says. The start FUN_0034C870 → FUN_0033E630 (a listed
race, set-up +0x48 clear) fills the set-up: time / weather from the record (+0x0D / +0x0C) when the menu's are −1,
and with the menu's traffic (DAT_00619D88) 4 the traffic +0x0C = FUN_004B98A0(record +0x04, `AmbientDensity` / 100;
below 0 → 4, then 0 / 1 / 2 / 3 from 0.009999 / 0.019999 / 0.039999), with the menu's pedestrians 4 the
pedestrians +0x10 = FUN_004B9998(record +0x08; below 0 → 4, 0 → 0, then 1 / 2 / 3 from 0.010415 / 0.01389).
`Arcade::traffic_option` / `Arcade::ped_option` (the record's `PedDensity`, read only beside `AmbientDensity`). The session keeps the value for later (career, free roam) loads, and so does the engine's
`--traffic`.
- Opponents (traced and ported 2026-12-08: `Mediator::arcade_setup`, `Arcade::race_setup`; `race::opponent_mask`,
  `--opponents N,M` for the count alone): FUN_0033E850 (a type other than roam 0 / tag 13) passes set-up +0x40
  to FUN_004CD108, which builds a race descriptor (FUN_004C9BE8; +0x02 race, +0x04 city), sets the count
  (FUN_004D6910) and runs the opponent set-up FUN_004CCC58 (`Setup basis`: FUN_004D5898 picks the cars and fills
  the descriptor's count +0x26); FUN_004CD2B0 then sets the session's opponent mask +0x3D4 to all ones and clears
  the bits from the count (at most 5 in rain: set-up +8 = 2) up to the record's `OpponentCount`, and sets or clears the
  record's cop / non-competitor bits (FUN_004B9C10) by descriptor bit 0x10; the `.rac` parser FUN_003D6E88 keeps an
  `Opponent` block only when its bit is set (race +0x18 = the set bits among the first n, FUN_004BE7B8). The
  shipped `.rac` files list the `OpponentCount` competitors first, then the record's non-competitors and cops
  (FUN_004B9C10's slots `OpponentCount` + k), so the engine drops blocks count..`OpponentCount` when the race loads;
  the racer count (the intro and pre-race camera picks) follows.
  FUN_004CD108 (args: the mediator, the set-up, its +0x40 count and the preset count:
  with MenuCustom's opponent car, FUN_0033E850 writes it into all eight slots (FUN_004BE808) and presets the whole
  count, else none) builds the descriptor (city, the race's record index, career order +0x25 = the player car's
  FUN_004C3330 + 15, at most 200; the preset slots' cars), resets the mediator (FUN_004CCC00), sets its order +0x74
  to the same, its starter +0x7C to 1 (never) and +0x80 to 0, cops +0x78 1 (never) for a user race only, and the AI
  set-up's forced count +0x34, presets +0x38 / +0x3C and side-quest flag +0x18; then FUN_004CCC58 (a filler's
  basis: the cops drawn against `ProbabilityOfCops`, the cars FUN_004D5898) and FUN_004CD2B0 (the slots: car,
  `<vehicle>_<n>` config, upgrade; the mask). The race load (FUN_003D7760, except find_hook / hookman_cruise /
  follow) gives each kept competitor its slot's car (FUN_004BE838 ≠ −1 → FUN_004AF7B0), loads the slot's config
  name before the stock `<vp>.carcfg`, and applies the slot's upgrade byte (FUN_004BE870 → FUN_004ADD20). The
  pedestrians: the race's ped density +0x670 or the session's +0x10 goes to the peds (FUN_0045E180,
  `Peds::apply_density`, traffic.md "Race density"). The opponent car (FUN_0034B598, ported 2026-12-14,
  `frontend::step_opponent_car`): from slot 0's car (FUN_004BE838; −1 the default) its showroom position (vehicle
  entry +0x12, filled by FUN_004B1D88) steps by the direction, wrapping over −1..count − 1 (−1 before position 0),
  over the cars FUN_004D4678 allows (`IsUnlocked(VAI, car, 1)`, progress.md) until one passes or −1; the car
  (FUN_004B2B28 of the position) goes into all eight slots (FUN_004BE808) and +0x120. Open: the power-ups (G-10).

## Options (MenuGeneral)

The main menu's `CM_Options` switches to screen 7 (FUN_00339D58(7); front end +0x20), MenuGeneral (FUN_003503F0 on
MenuSimple, `MenuGeneral`, 10 rows, vtable 0x629528; +0x120..+0x128 = 100, 150, 200). Overrides: destructor vt+0x08
FUN_00350448, update vt+0x24 FUN_00350640, tune vt+0x88 FUN_00350C58, init vt+0x98 FUN_00350490 (MenuSimple's),
activation vt+0xDC FUN_003504B0, deactivation vt+0xE0 FUN_00350620 (MenuSimple's), items vt+0xE4 FUN_003506F8.

- Activation: the list mode 0, MenuSimple's activation, the items, then on the front-end movie `Showcredits` 0 and
  `MenuOptionScreen` 1 and the heading `CM_Options` (`OptionsScreen` without the movie); in the front end
  FUN_00502D78(125, 175, 210) for cities 0 / 1, else (91, 135, 140). The update repeats `MenuOptionScreen` 1 and the
  heading while the screen is 7.
- Items (FUN_003506F8, list title `General Options`), each a screen link (FUN_0042A618 with FUN_00339D58): in a
  race, with one local player and the pause manager not in state 3, `CM_TuningOptions` (0x3A, or 0x24 when front end
  +0x98 +0xD is set); `CM_Controller_Config` 0x0C (in a race only when player 1's pad is present); `CM_GameOptions`
  0x41, `CM_Hud_Options` 8, `CM_AudioOptions` 9, `CM_Camera_Options` 0x3C; in the front end `CM_Cheat_Codes` 0x32,
  `CM_LanguageSelect` 0x3B with the PAL byte DAT_0061C4A4, and `CM_Credits` 0x42.
- Triangle goes back (MenuSimple FUN_003802C0 → FUN_0033A270(0)).

Ported (`frontend::options_items`, `Paused::options`, 2026-12-08): the front end's screen with the PAL disc's eight
entries; triangle returns to the main menu; cross on `CM_AudioOptions` / `CM_Hud_Options` / `CM_GameOptions` /
`CM_Camera_Options` / `CM_LanguageSelect` opens MenuAudio / MenuHud / MenuGameOptions / MenuCamera /
MenuLanguage (below). `mc3 <scene>
--main-menu --options --shot x.png`.

## Audio options (MenuAudio)

Screen 9 (constructor FUN_00383E68 on MenuSimple, vtable 0x62C0D8). Overrides: destructor vt+0x08 FUN_00383EA0, update
vt+0x24 FUN_003848F0, tune vt+0x88 FUN_00384988 and init vt+0x98 FUN_00383EE8 (MenuSimple's), activation vt+0xDC
FUN_00384810, deactivation vt+0xE0 FUN_003848D0 (MenuSimple's), items vt+0xE4 FUN_00384390.

- Activation: list mode 0, MenuSimple's activation, the items, then `MenuOptionScreen` 4 on the front-end movie and
  the heading `AudioOptions` (FUN_00346FD8); the update repeats both, and hides the list when the screen is not 9.
- Items (list title `Audio Options`), all value lines (list kind 2, left / right call with −1 / 1): in a race, when the
  music manager DAT_0061443C has a list (+0x0C) and the sound manager's +0x70 is clear (the front-end sound set-up
  FUN_002078D8 sets it, the garage's FUN_00207700 clears it), the music channel `CM_Music_Channel_%s` (FUN_001AC698;
  FUN_00384338 → FUN_001AD8E8); then `CM_SFX_Volume_%d`, `CM_Music_Volume_%d`, `CM_Voice_Volume_%d`,
  `CM_Player_Vehicle_Volume_%d` with (int)(v·10 + 0.3) of options +0x2D4 / +0x2DC / +0x2D8 / +0x2E0, and the sound
  mode +0x2E4: 0 `CM_Stereo`, 1 `CM_Surround`, 2 `CM_Mono`.
- A volume step (FUN_00384278 SFX, FUN_00383F08 Music, FUN_00383FC8 Voice, FUN_003840D8 Player Vehicle): the shown
  tenth capped at 10, plus the direction, past 10 to 0 and below 0 to 10; FUN_004BBE10 stores n·0.1 through
  FUN_004BD288 and, when it changed, copies the options to the sound manager (FUN_004BBE80) and marks them dirty
  (FUN_004BBFE8); FUN_002087E8 refreshes every sound, and Voice / Player Vehicle replay a test sound when speech is on.
  The sound mode (FUN_003841E8) steps the same way over 0..2, stores through FUN_004BBEC8 and calls the sound
  manager's vt+0x1C (FUN_00206DB8, which sends the IOP library 0x1E / 0x20 / 0x1D on a change: mono, stereo and surround pans, audio.md
  "Output mode"; GU-89).
- Triangle goes back (MenuSimple's FUN_003802C0).

Ported (`frontend::audio_items`, `step_volume`, `step_sound_mode`, `Paused::audio_options`, 2026-12-08): cross on the
options screen's `CM_AudioOptions` opens it; the values live in the settings file (`game_volumes`, `sound_mode`),
saved on triangle, and apply when sounds are next set up (not to sounds already playing; no test sound).
`mc3 <scene> --main-menu --options --audio-options --shot x.png`.

## Language select (MenuLanguage)

Screen 0x3B (`MenuLanguage` on MenuSimple; background 7, `bg_options`): activation FUN_00353658 (the heading
`LanguageScreen`), update FUN_003537E0 (`MenuOptionScreen` 6, `ShowPrompt` 1), items FUN_00353940.

- Items: `PLAY_IN_ENGLISH`, `PLAY_IN_SPANISH`, `PLAY_IN_FRENCH`, `PLAY_IN_GERMAN`, `PLAY_IN_ITALIAN`, plain lines with
  ids 0..4 (FUN_005881A8), the slots of the language table 0x616070; outside the front end a sixth line
  `BackToPauseMenu` (FUN_0033A270 on the front end).
- Cross (FUN_00353700): the line's id (list +0x2D0 + 16·selected) goes to the screen's +0x120; when it differs from
  DAT_00619AF8 it is stored (FUN_004BBD40: options +0x560 and DAT_00619AF8, marked dirty), becomes the string table's
  language DAT_006BE888 and the text system is refreshed (FUN_0041E460 vt+0x84(1)). Then the screen goes back
  (FUN_0033A270(0)), or, during the boot-time language select (DAT_00617BA8 set), DAT_00617984 = 5 and the app gets
  request 0x14; DAT_00617BA8 is cleared and FUN_00321CC0 sets the front-end movie's texts again.

Ported (`frontend::language_items`, `Paused::language_select`, `choose_language`, 2026-12-08): cross saves the
`language` setting, reloads the strings and rebuilds the main menu and options screens. `mc3 <scene> --main-menu --options --language-select --shot x.png`.

The boot-time select: the front end's first state (FUN_00322F88, while its +0x0C is clear) calls FUN_00345198,
which asks FUN_004B6940 for the console's language. That is 0 unless the disc is the PAL one (DAT_0061C4A4); on PAL
it maps the OSD language (FUN_00537C98: `GetOsdConfigParam`, or DAT_0061F894) 1 English → 0, 2 French → 2,
3 Spanish → 1, 4 German → 3, 5 Italian → 4, and any other (Japanese, Dutch, Portuguese, …) → −1. Only on −1, and
once (DAT_00619AFC), the game language and the string table's language (DAT_00619AF8, DAT_006BE888) become 0
English, the texts are refreshed, DAT_00617BA8 is set and DAT_00617984 = 7, so the front end enters on MenuLanguage
(screen 0x3B) instead of the title. During it, triangle does nothing (FUN_00353860 goes back only with DAT_00617BA8
clear), and the cross goes on to the save game select (DAT_00617984 = 5, above).

Not ported (decision, 2026-12-08): the PC has no OSD language. The port's language is the `language` setting,
always one of the five codes (an unknown code falls back to `en`), so FUN_004B6940's −1 case cannot arise and the
boot-time select is never entered. The screen itself is reachable from the options (`CM_LanguageSelect`).

## Cheat codes (MenuCheats)

Screen 0x32 (`MenuCheats`, FUN_00349F40 on MenuSimple, vtable 0x628B98; background 7, `bg_options`). Overrides:
events vt+0x1C FUN_0034A738, update vt+0x24 FUN_0034A7A0, tune FUN_0034A9F0 (MenuSimple's FUN_003810A0), init
FUN_0034A110, activation vt+0xDC FUN_0034A130, deactivation FUN_0034A3A0, items vt+0xE4 FUN_0034AA10 (no lines;
list title `Cheat Codes`).

- Constructor: the message box +0x120 is a text widget named `Help` (FUN_00424CF8, the help box class) at (80, 165)
  (vt+0x94), 360 × 600 (vt+0xB4), scale 1.2 × 1.2 (FUN_004249E8), alignment 0, centred (vt+0xC4 → +0xC8), shown (vt+0x6C(1)) with no text; +0x124 is its countdown, 1.0 at construction
  (so the empty box hides after the first second up). The keyboard positions +0x84..+0x8A are 125,
  150, 60, 95, which `menucheats.ui` repeats (`KeyboardPosX` / `Y`, `KeyboardTitlePosX` / `Y`).
- Activation: on the shared keyboard (front end +0x128) the punctuation keys on (+0x54 = 0) and the text cleared
  (FUN_00584438), the keyboard shown (FUN_00339090), MenuSimple's activation and the items; with the front-end movie:
  textTop −15, textLeft −12, keySpace 30, textScale 1.1, the character alpha 0.8, the key colour 0.6 grey, at most 24
  characters (FUN_005861F8(0x18)), shift allowed (+0x52 = 1), R2's side column allowed (+0x53 = 1), the keyboard's
  position (vt+0xEC), the heading `KB_EnterCheat` (front end +0x124 +0xC4), `MenuOptionScreen` 5 and
  `KeyboardShown` 1; then the screen heading `CM_Cheat_Codes`, `txtR2Prompt` = `Cheat_R2Prompt` ("Hotkeys") and
  the MenuSimple widget +0xFC hidden (the deactivation shows it again).
- Update: `KeyboardShown` 1 and `txtR2Prompt` each frame. An accepted text (+0x4B; trimmed by FUN_00586110) goes to
  FUN_0034A4B0 (cheats.md): no match (0) shows `Sorry` ("Invalid Code") for 1 s; a match (−1) clears the text and
  shows `CC_OK` ("Cheat Code Accepted") for 3 s (any other result would go to FUN_00343EB0, which FUN_0034A4B0 never
  returns). The keyboard's cancel (+0x4C) clears the text. While the box is shown its countdown runs down by the
  frame time; at 0 it hides. Both strings use `smallspace` at 1.0 (mcstrings01).
- Events: triangle (−0x3FFFF447) goes back (FUN_0033A270) unless the front end's screen is 0x13. The deactivation
  sets `KeyboardShown` 0, hides the box and the keyboard.

- The R2 hotkey column (+0x53 = 1 here only): FUN_005829C0's flag 0x40 adds rows − 1 `KB_Empty` keys a row wide
  (kind 0x0C; the cheat keyboard has 6 rows, so 5), then `Back` (0x0B) and `KB_Set` (0x0A) half a row each, in the
  cells after the grid (+0x5C lists them, +0x68 is `KB_Set`'s). The keyboard's show (FUN_00585EB0 → FUN_00585DE0)
  labels slot i with the options' hotkey strings (0x6E06FB = options +0x363, 0x28 bytes each): unshifted i,
  shifted i + rows − 1; the options start zeroed, so empty. R2 (FUN_00583A60, entry 45 after the event's 53)
  toggles the column (+0x4D): open puts the side cursor (+0x6C) on slot 0, closed clears set mode (+0x4E) and
  returns to the grid's cell. While open (FUN_00583B10): the directions go to FUN_00583938 (entry 45; up / down step
  over the slots and `Back`, wrapping, up from `KB_Set` by way of `Back`; left / right swap `Back` and `KB_Set`),
  triangle closes the column (entry 16) instead of cancelling, R1 / L1 do nothing, start goes to `KB_Accept` and
  closes it, L2 toggles shift (the shifted bank). Cross on a side key (FUN_00584668 → FUN_00584508, entry 53): a
  slot outside set mode types its label (FUN_00584438, cut to the limit), puts the cursor on `KB_Accept` and
  closes the column; in set mode it stores a non-empty text in the slot (FUN_00584380: FUN_004BBEF8 into the
  options, the key's unshifted or shifted label) and leaves set mode; `Back` closes the column (set mode off);
  `KB_Set` toggles set mode. Typed characters search all 100 cells, the column's too. The draw (FUN_00585290) puts
  the column's keys in the grid's rows while it is open: row r's slot from column 0 (a label longer than 18
  characters as its first 14 and `...`, others drawn as text), the last row `Back` then `KB_Set` (string ids);
  `KB_Set` is lit (0x1616FF when selected) in set mode (FUN_00584970). MenuCheats' triangle (FUN_0034A738) goes back
  whatever the keyboard does with it, so the column is left by `Back`, R2 or start.

Ported (`Paused::cheat_codes`, `NameKeyboard::for_cheats`, `update_cheat_codes`, `Game::apply_cheat`, 2026-12-08):
the R2 column too (`Keyboard::side` etc., the `cheat_hotkeys` setting for the options strings; `--cheat-codes
R2:TEXT` shows it open); the box is drawn over the keyboard (their draw order is not traced). `mc3 <scene> --main-menu --options --cheat-codes roadtrip --shot x.png` types and accepts the
text.

## Credits (MenuCredits)

Screen 0x42 (`mcMenuCredits` on MenuSimple, vtable 0x628DB8; background 7, `bg_options`). Overrides: destructor
FUN_0034AE30, update vt+0x24 FUN_0034AF58, tune FUN_0034B0C0 (MenuSimple's FUN_003810A0), init FUN_0034AE78,
activation vt+0xDC FUN_0034AE98, deactivation vt+0xE0 FUN_0034AF20, items vt+0xE4 FUN_0034B0E0 (no lines; the list
+0xF0 to mode 1).

- Activation: MenuSimple's activation, the items, the front end's screen hook (vt+0xD4) and `MenuOptionScreen` 4;
  no heading.
- Update (while shown): when the front end's screen is 0x42, the movie's `system` = `ps2`, `lang` = the language's
  code (FUN_002BDCB8: the table 0x616070), `video` = `pal` with the PAL byte DAT_0061C4A4 (else `ntsc`), and while the
  pause request flag front end +0x21E is clear `Showcredits` 1; then MenuSimple's update. Otherwise it hides itself
  and sets `Showcredits` 0. The deactivation sets `Showcredits` 0. Triangle goes back (MenuSimple's events).
- `bg_options` reads `ShowCredits` (Flash member names are case-insensitive, flash.md) and rolls `allcredits_PAL`.

Ported (`Paused::credits`, 2026-12-08). `mc3 <scene> --main-menu --options --credits --flash-frames 1200 --shot x.png`.

## Controller config (MenuCtrlConfig)

Screen 0x0C (`mcMenuControllerConfig`, constructor FUN_00381978, vtable 0x62C000; its list is the front end's +0xE8,
`ControllerConfigList`, 4 columns: 0 image (width 1), 1 the label (187), 2 empty (0), 3 the binding (255);
`controllerconfiglist.ui` PosX 51, PosY 130, BoundingBoxHeight 262, RowHeight 24, TextZoom 0.65, RegColor (0.5, 0.3,
0, 1), CursorColor (0.9, 0.9, 0.9, 0.75), AltColor (0.3, 0.5, 0.7, 1)). Overrides: destructor FUN_00381B00, events
vt+0x1C FUN_00381FC8, update vt+0x24 FUN_003824D8, tune FUN_00383C38 (`Screen X` / `Y`, `Text Zoom`, `Row Height`,
`VertOffset`, `HighlightYOffset` and `%s Look at` / `Target` per city), init FUN_00381B48, activation vt+0xAC
FUN_00381D00, deactivation FUN_00383EA0.

- Init: the pad reader's events 0xC0000BEA / BEB, slot 8 to pad bit 0x20 (circle) and PC keys 0x13 / 0x2E;
  the first time (DAT_0061B1B0) FUN_0050AEC0(0).
- Activation: the player +0x104 (0 in the front end, app state 7; else front end +0x220), the list positioned and
  sized from the screen's values, FUN_0050AEC0(profile slot) copies the profile's map from the options (0x6E0398 +
  slot · 0x140) to the working map (0x6F40D8 + slot · 0x140), the items (FUN_00383140), the heading `Configure`
  ("CONTROLLER"), state +0x60 = 0.
- Items (FUN_00383140): a `Presets` header (kind 1, not selectable; id −count − 1), one row per preset of the
  `.maps` list DAT_00619D58 (ids −1, −2, …; label the entry's `Name`, `Automatic_A` / `_B` / `_C` = "Load: Default" /
  "Load: B" / "Load: C"), a `Controls` header, then each of the 40 actions (name table 0x66B698) except
  STEER_AXIS_UP_DN and those FUN_00383018 hides (4, 12, 14, 15, 17, 18, 19, 22..25, 27..34, 36..39): label the
  action's name as a string id ("Steering", "Gas", …), column 3 the binding's name (FUN_004BA1F8: the control-name
  table 0x66AC50 entry's name, a string id such as `XButton` (a button glyph) or `L Analog Left`, or the text itself
  when one character long; GAS shows BRAKE's binding when BRAKE is on a stick, DVC 9). A row left without a binding
  is marked (the alt colour, FUN_005885D0, and +0x8C set) when FUN_00382F30 says so: with only one of SHIFT_UP /
  SHIFT_DOWN bound every such row is, else all but actions 4, 5, 6, 20, 21 (the jump table 0x65B350).
- Events (state 1, the list): up / down move (skipping the headers); cross on a preset asks
  `MB_ConfirmResetMapping` (state 4; yes copies the preset into the profile's map in the options, FUN_004BBBE8 marks
  them dirty when changed, and reloads the working map), cross on an action waits for a pad input (state 3 → 2;
  FUN_00382828 reads a new button press (DVC 6) or a stick past ±0.5 (DVC 9 KEY 4..11, the axes 0..3 for analog
  actions: STEER_AXIS, GAS, BRAKE, those FUN_0050ADD8 names) and FUN_003834B0 applies it under its conflict rules);
  square (slot 9, −0x3FFFF415) clears the action's binding (and BRAKE's with GAS); triangle saves the working map into
  the options (FUN_0050AE88), rebinds the player's controller (FUN_0050B428) and goes back, or first asks
  `MB_ConfirmUnmappedControls` (state 5) when a row is marked.
- Update: `MenuOptionScreen` 1 while a message box is up (states 4 / 5), else 2; the heading each frame.

- Unmapped rows: FUN_00383140 sets column 0 (the image column) of each to the front-end core's +0x14
  (DAT_00617ADC; FUN_00341DA8 stores DAT_006F4864 there, the renderer's default texture, beside `ui_arrowleft` /
  `ui_arrowright` at +0x18 / +0x1C). Every image cell starts as that texture (FUN_005882C8) and the image draw
  FUN_0058A4E0 (from the row draw FUN_00589858; a cell's texture scaled by the column's `ImageScale`, placed by its
  alignment and `OffsetY`) skips it, so nothing is drawn: the rows only set +0x8C. The list colours FUN_0033FCD8
  reads are `Reg Color` (+0x3E0), `Cursor Color` (+0x3F0), `Img Color` (+0x400) and `Alt Color` (+0x410); the tune
  spells them without the space.
- List window (FUN_0058A1B0, the centred list +0x375): (`BoundingBoxHeight` + 6) / `RowHeight` rows from
  clamp(selection − n / 2, 0, count − n); moves (FUN_005889C8) skip rows that are not selectable (the headers) and
  wrap (+0x376). The draw (the list's vt+0xC8, FUN_00589858, through FUN_0058A3B8, which passes FUN_0058A1B0 dummy
  flags) adds one row above (y − `RowHeight`) when the selection is not row 0 and the window does not start at 0,
  and one below when the selection is not the last row and the window does not reach the end; a scissor
  (FUN_00530F30) from the list's y (+0x50) `BoundingBoxHeight` (+0x5C) down hides what falls outside. The scroll
  slide: the list draw FUN_00587418 sets the per-group +0x38C to `RowHeight` · (1 − move) each frame, negative
  unless the last move was down (+0x368 = 2; FUN_005889C8 sets 1 up, 2 down), move the up / down animation's
  progress; the window adds it to its top only when the list is longer than the window, the centring was not
  clamped (selection − n / 2 is the window's start), and not at the top with a slide ≥ 0 or at the end with one
  ≤ 0. So the rows start where they were and slide one row over the move.
- List colours each update (FUN_0033FE60): slot 0 Reg Color, slot 1 Cursor Color (the unselected rows and the
  selected row's blend base), slot 2 Img Color. While +0x420 is set Cursor Color's alpha (+0x3FC) becomes +0x424;
  while the +0x42C counter runs (FUN_0033F6C0 sets 20; one per update) slot 1 is (0.8, 0.3, 0.3, 0.9) instead.
  MenuCtrlConfig's cross on an action (FUN_00381FC8, entering the capture) sets +0x420, both alphas 1 and +0x424
  0.3, so the list is dimmed while it waits; FUN_003834B0 (an input taken) clears +0x420 and puts the alphas and
  +0x424 back to 1; a refused input calls the screen's vt+0xC8(0) (a log) and FUN_0033F6C0 on the list, the flash.
  The 0.2 set with the message boxes (states 4 / 5) has no effect, +0x420 being clear then.

Ported (2026-12-08): `controlmap` (`MAP_ACTIONS`, `bindings_from_tune`, `PAD_CONTROL_NAMES`, `config_hidden`,
`config_binding`, `config_unmapped`, `config_clear`, `unbind_axis` (FUN_004BA550's jump table 0x66B820),
`capture` (FUN_00382828), `assign` (FUN_003834B0)), the screen (`CtrlConfig`, `Paused::ctrl_config`,
`frontend::ctrl_config_items`; `--ctrl-config` shows it) and the `pad_bindings` setting (the engine's pad map when
set). The capture's dimmed list and a refused input's flash (`PauseMenu::dim` / `flash`), the scroll slide, the
extra rows and the scissor (`PauseMenu::drawn` / `clip`, `clip_sprites_y`; for every list with a bounding box) are
ported too (2026-12-08); the slide takes `UpDownAnimLengthMin` as the move length, as the cursor animation does.

## Camera options (MenuCamera)

Screen 0x3C (`MenuCamera` on MenuSimple): activation FUN_00348398, update FUN_003487B8 (`MenuOptionScreen` 4, the
movie's `CameraScreen>>>` 1, the heading `CameraScreen`; the list hides when the screen is not 0x3C), items FUN_00348890
(list title `Video Options`). All value lines, per the player's profile (front end +0x220 → FUN_004B7148 +0x18):

- in the front end (app state 7) the default camera, byte DAT_006E0640 (options +0x2A8): `CM_Default_Camera_POV`,
  `CM_Default_Camera_1`..`4`, else `no camera`; FUN_003486D0 steps it mod 5 (kept ≥ 0), writes the profile's camera
  slot DAT_006F2CD8 + 12·n (FUN_004BEBB8) and the option (FUN_004BBB78);
- options +0x288 (DAT_006E0620) holds two flags: 0 none, 1 both, 2 cinematic only, 3 shake only. `CM_CinematicCam_Off`
  for 0 / 3, else `_On` (FUN_00348500: 0→2, 1→3, 2→0, 3→1); `CM_CamShake_Off` for 0 / 2, else `_On` (FUN_003485E8:
  0→3, 1→2, 2→1, 3→0); both through FUN_004BBA98;
- the hill camera +0x290 (DAT_006E0628): 0 `CM_HillCam_Off`, else `_On` (FUN_00348468 flips through FUN_004BBAD0).

Defaults (FUN_004BC790): +0x2A8 = 2, +0x288 = 1, +0x290 = 1. Readers: the player constructor FUN_00514A88 and the race
start reset 0x3DE988 / 0x3EE110 set player +0x50 = (v − 1) < 2 (cinematic), +0x51 = v is 1 or 3 (shake) through
FUN_004BD9A0, +0x52 = (+0x290 == 1) through FUN_004BD9C0; the session starts (arcade FUN_0033EA98, career
FUN_003495E0) copy +0x2A8 into the camera slot DAT_006F2CD8, and the player's camera index +0x48 is read from it
(FUN_00514A88, FUN_005173C0); CAM_UP (FUN_00514608) writes it back.

Ported (`frontend::camera_items`, `step_camera_option`, `Paused::camera_options`, 2026-12-08): the four lines over
the settings, saved on triangle. A game load starts on `default_camera` (chase2 by default; `--chase` keeps chase1),
`camera_shake` gates the camFX, `cinematic_camera` the look-back yaw and `hill_camera` the stick's lift and pitch
of the chase camera (camera.md; read at the game load, as the race start reset sets player +0x52). `mc3 <scene> --main-menu --options --camera-options --shot x.png`.

## Game options (MenuGameOptions)

Screen 0x41 (vtable 0x629418 on MenuSimple). Overrides: destructor FUN_0034FB40, update vt+0x24 FUN_0034FCA8, tune
FUN_003503D0 and init FUN_0034FB88 (MenuSimple's), activation vt+0xDC FUN_0034FBA8, deactivation FUN_0034FC88, items
vt+0xE4 FUN_0034FF80.

- Activation / update (while the screen is 0x41): with the front-end movie, the heading `CM_GameOptions` and
  `MenuOptionScreen` 1, else the heading `OptionsScreen`.
- Items: in the front end (app state 7) `CM_ManualSave` (a plain line: FUN_0034FDF0 sets DAT_006144F5 = 1 and the save
  select's +0x128 = 1, then screen 0x28); `RO_Wheel_Sensitivity` with round(g·10) of DAT_006E0660 (options +0x2C8;
  FUN_0034FD70: g + dir·0.1 clamped to [−1, 1], FUN_004BBDA8); the movie subtitles +0x2D2 (`CM_Movie_Subtitles_On` /
  `_Off`, FUN_0034FE30 flips through FUN_004BBDE0); the profile's vibration +0x280 (`CM_Feedback_On` when 1, else
  `_Off`; FUN_0034FE78 sets (v ≠ 1) through FUN_004BBA60); and the autosave line by the save manager DAT_006144F0
  +0x293E0: `autosave_off` as a value line (FUN_0034FF00 starts autosaving, FUN_001AFF48(…, `startsaving`), and hides
  the list) or `autosave_on` as a plain line.
- Defaults (FUN_004BC790): sensitivity 0, vibration 1, subtitles 1 only on the PAL disc with a non-English language.

Ported (`frontend::game_option_items`, `step_sensitivity`, `Paused::game_options`, 2026-12-08): the sensitivity (the
input's g changes at once), subtitles and vibration lines over the settings, saved on triangle; the manual save opens
the save list ("Save game select"); the autosave line's side step switches autosave on for a session without a save
(`startsaving`, pc-save.md "Save points") and the line then reads `autosave_on`. `mc3 <scene> --main-menu --options
--game-options --shot x.png`.

## HUD options (MenuHud)

Screen 8 (`MenuHud` on MenuSimple). Overrides found from its strings: items FUN_003524D8 (list title `Hud Options`),
activation FUN_00352948 and update FUN_00352A28 (`MenuOptionScreen` 4 and the heading `HudOptions`, as MenuAudio;
the update hides the list when the screen is not 8).

- The player is front end +0x220 (−1 → 0); the per-profile options are indexed by the player record's profile
  (FUN_004B7148(player) +0x18). Lines, all value lines:
  - outside the front end (app state DAT_00619958 +4 ≠ 7), `CM_Hud_On` / `CM_Hud_Off` by front end +0xEA + player;
    FUN_00352180 flips it and passes it to the player's HUD (FUN_0051A050 → +0x70, FUN_00272BF8);
  - the 3D arrow, options +0x2A0: 0 `CM_Arrow_Middle`, 1 `CM_Arrow_Classic`, else `CM_Arrow_Off` (FUN_003522E8 →
    FUN_004BBB40);
  - the rear-view mirror, +0x298: 2 `CM_Mirror_Auto`, 1 `CM_Mirror_Off`, else `CM_Mirror_On` (FUN_00352228 →
    FUN_004BBB08);
  - the mini map, +0x2B0: 0 `CM_Mini_Map_Rotation_On`, else `_Off` (FUN_003523A8 flips through FUN_004BBBB0);
  - the icons, byte +0x2B8: 1 `CM_Icon_Mode_Transparency_Off`, else `_On` (FUN_00352440 flips through FUN_004BBD68).
- The arrow and mirror steps: 0 with −1 gives 2, 2 with +1 gives 0, else value + direction. Defaults (FUN_004BC790):
  arrow 1, mirror 2, mini map 0, icons 1.
- Readers: the mini map getter FUN_004BDA08 is used by the local map's view FUN_002868C8 (rotation off: the heading
  (0, 1), north up) and FUN_00283A98 (one icon kind turned by its matrix only with rotation on); the icon getter
  FUN_004BDA28 by FUN_003E9620 and FUN_002FF480 reads player 0's byte directly: the racers' world icons drawn with
  ZTST 1 (always, "transparency on", seen through walls) or 2.

Ported (`frontend::hud_items`, `step_three`, `Paused::hud_options`, 2026-12-08): the four front-end lines over the
settings `hud_arrow`, `rear_mirror`, `minimap_rotation` and `icon_transparency`, saved on triangle; the mini map's
north-up view and turning player icon are drawn (`HudInput::north_up`); the arrow model and the world icons' depth
test (race.md "World icons") change at the next game load. `mc3 <scene> --main-menu --options --hud-options --shot x.png`.

## Race type (MenuCustomRaceType)

Screen 0x1B (front end +0x64, constructor FUN_0034C1F8, vtable 0x628FD8) follows MenuCustom's cross. Overrides:
activation FUN_0034C2D0, update FUN_0034C4E0 (heading `CM_Arcade`, `ShowTxtPromptHelp` 0), events FUN_0034C600,
items FUN_0034C6D0.

- Activation: set-up +0x46 (Last Man Out) = 0; unless the screen before was 0x26 (FUN_0033C6F0) the lap choice
  (screen byte +0x120) = 0 and +0x121 = its laps. A type 10 set-up with screen +0x124 set becomes 15. FUN_0034DEA0
  steps set-up +0x38 (mod 19) to a value FUN_00346218 accepts, both ways. +0x38 is the online vehicle filter:
  FUN_00346218 accepts it when some vehicle (the table DAT_006E0170 that FUN_004D4638 allows, then the extra list
  DAT_006E0900) passes FUN_00347AA8 with it (0 / −1 everything; 1 / 2 by vehicle +0xDE clear / set; 3..11 the
  class tests FUN_004B21E0 / FUN_004B21F0 / FUN_004B2200 combined with +0xDE; 12..18 FUN_004B2138 / 2128 / 2148 /
  2158 / 2168 / 2188 / 2178). Its only readers are online (traced 2026-12-08): the online items FUN_0034CAB8
  (0x34CBF0: −1 becomes 0), the car filter FUN_00347530 (only when DAT_00619D5C +0x10 ≠ −1) and the host info
  FUN_001B6F08 (byte +0x20). Offline it changes nothing, so the port keeps no value for it.
- Items: battle types (FUN_004BDFD8: 10..15), 20 (0x14, paint) and 18 (frenzy) go to FUN_0034D4D8 (below); the
  rest run FUN_0033EB28 (also run by MenuArcade's cross FUN_0033E298; per-type
  set-up defaults: +0x34 = 1, +0x30 = 10, +0x24 = +0x28 = 0; tag 13: +0x1C = 1, +0x2C = 500, +0x34 = 0; 20: +0x34 = 0,
  +0x1C = 1, +0x24 = 2, +0x2C = 60; 18: +0x1C = 0, +0x2C = 100; 21 / 22: +0x1C = 0; others +0x2C = 3) then
  FUN_0034CD68. Offline, heading `Race Type`:
  - autocross (21): `StartRace` (a plain item) and the laps;
  - a listed race (+0x48 = 0) whose `.loc` laps (+0x10) are 1: `StartRace` only;
  - otherwise (laps from `.loc`, or 0x6C2DE2 for a user race): Last Man Out when laps > 1, the type is not 4 / 5 / 6
    and the opponents (+0x40) are more than one (`RO_LastManOut_On` / `_Off`, a value item, FUN_0034E3D8); +0x46
    is cleared while its item is absent. Then, unless Last Man Out is on, the laps.
  - The laps item (FUN_0034E428): `RE_LAP_DEFAULT` for choice 0, else `RO_Lap_Limit` with the choice's laps in its
    `%s`. Left / right wrap the choice over the 13 entries of DAT_00617AF0 (0, 1, 2, 3, 4, 5, 10, 15, 20, 30, 50,
    75, 99), autocross over the first 6, and do nothing with Last Man Out on; turning Last Man Out on resets it.
- Cross (FUN_0034C600, anywhere on the list) offline runs FUN_0034C870: DAT_00619D78 = 1, DAT_00619D84 = the
  choice's laps (0 keeps `NumOfLaps`, race.md "Laps"), the rest of the set-up copied, FUN_004B6BD8(session, set-up)
  and request 6, LoadRace (app state 2): the race loads.

- Battle items (FUN_0034D4D8, offline; the online FUN_0034CAB8 first adds its own), all value items:
  - capture the flag (10, or 15 = flag transfer off): the mode +0x28 (FUN_0034D428: `RO_Classic_CTF`,
    `RO_Team_Mode_split`, `RO_Team_Mode_basewar`; FUN_0034E2F0 wraps it over 3 and, leaving classic while +0x24 is 0,
    first steps the teams +1 with the old mode) and `FLAGTRANSFER_ON` (type 10) / `_OFF` (15) (FUN_0034D480 swaps
    the type and keeps the choice in screen byte +0x124, which the activation re-applies);
  - battle and paint (FUN_004BE048): the teams +0x24 (FUN_0034D3B8: `RO_Team_Mode_None` / `_Cooperative` /
    `_Balanced` / `_Unbalanced`). FUN_0034E170 offline (DAT_00619D5C +0x10 < 0) steps mod 4 skipping 3, skipping
    0 for paint or a non-classic mode, and 1 with one racer (+0x4C) or no opponents (+0x40); online only 1 is
    skipped. The activation sets +0x24 to 0 (frenzy) or 2 when there are 2+ racers and no opponents;
  - battle: the flag option +0x34 (FUN_0034D340: `RO_ITHandicap_On` / `_Off` for tag 13, `RO_NeutralMode_*` for
    20 (unreachable here), else `RO_HeavyFlag_*`; FUN_0034E398 toggles);
  - battle, paint, frenzy: the limit +0x2C in `RO_Point_Limit` (tag, frenzy), `RO_Paint_Percentage` (paint) or
    `RO_Capture_Limit`, `%d` or `GP_None` for 0. FUN_0034DFA0 finds the first table entry not below the value and
    wraps: tag DAT_00617B28 (0, 75, 150, 250, 500, 1000), paint B40 (0, 60, 80, 100), frenzy B50 (0, 100, 250,
    500, 750, 1000), others B68 (0, 1, 3, 5, 10);
  - battle and paint but tag: the time limit +0x30 in `RO_Time_Limit` (`%d %s` with `RO_Minutes`, or `GP_None`).
    FUN_0034E0C0 wraps over DAT_00617B80 (0, 5, 10, 15, 20, 30, 45, 60) from the equal entry.

Ported (`frontend::RaceTypeOptions`, `frontend::BattleOptions`, 2026-12-08): the regular and battle items and steps
(FUN_0033EB28's defaults at MenuArcade's cross); cross on MenuCustom opens it, triangle goes back, cross loads the
race with the lap override (`--laps`, applied to race +0x664), Last Man Out (`--last-man-out`, race.md "Last Man
Out") and the limit +0x2C (`--point-limit`: frenzy's target, FUN_003F7640 copying session +0x2C to +0x13E4; 0 leaves
only the clock, FUN_003F7FC0). The battle and paint race classes are ported (race.md). The flag transfer swap: types 10 and 15 build the same race class (FUN_003E0988,
race.md "Race classes"), which reads the session type itself (G-02).

## Loading screens

FUN_001AB138 (object constructor FUN_001AB090) picks the loading movie by the type FUN_001AA9E8 passes it:

| Type | Caller | Movie | Mode (+0x17) |
|---|---|---|---|
| 0 | the race editor's load (app state 6, FUN_001A6050) | `loading_generic_<letter>` | 4 generic |
| 1 | garage (FUN_001A6470) | `loadscreen_garage_<letter>` | 0 garage |
| 2 | a race (LoadRace: app state 2, FUN_001A6798; also Restart / Next Race when it reloads), offline, not career | `loadscreen_arcade_<letter><NN>` | 2 arcade |
| 2 | the same, network | `loading_network_<letter><NN>` | 3 network |
| 3 | a city load | `loading_generic_<letter>` | 4 generic |
| 4 | boot / intro replay | `legal_<lang>` (PAL) or `legal` | — |
| 5 | — | `transition` | — |

The letter is the city record's +4 (s, a, d, t). NN is `rand() % 5 + 1` for arcade and `rand() % 10 + 1` for network,
drawn on the shared seed DAT_006D5558. If `$/flash/<name>` is missing (FUN_0042A2B8), the screen falls back to
`loading_generic_<letter>`.

Career races (type 2 with DAT_00619B00 = 2, traced 2026-12-08) pick by the current race record (FUN_004C7D28) and set
the mode +0x17 to 1 `career` (5 `challenge` in Tokyo) and +0x18 (`Game`):
- no record, or a filler (FUN_004C9D40): `loadscreen_career_filler_<letter><NN>`, NN `rand() % 10 + 1` (+0x18 0, +0x5A 1);
- a side quest (+0x06 set): `loadscreen_career_class_<class>1` with the class name table 0x639200 (culture, suv,
  performance, luxury, muscle, chopper, sportbike); +0x85 the class name, +0x95 `ls_<class>` looked up, +99 the class's
  progress + 1 (FUN_004D1160), +100 its total (FUN_004D1120); +0x18 3, +0x5A 3;
- a hookman's race (+0x05 ≠ −1): `loadscreen_career_<hookman name>` (city record +0x2C); +0x65 the name looked up,
  +99 the hookman's races beaten + 1, +100 its `NumRaces` (+0x34 entry +0); +0x18 1, +0x5A 1;
- a task's race: by its type's name (FUN_004D38D0) `TokyoTournament` → `loadscreen_career_tokyo_<instance>`,
  `Tournament` → `loadscreen_career_tournament_<instance>` (+0x75 the instance name looked up, +99 / +100 from
  FUN_004AA9B8 / FUN_004AA998 of the tournament; +0x18 2, +0x5A 3); another type the filler pack;
- the record's prize +0x28 above 1 is formatted as money into +0x5B (`RewardValue`), and FUN_0026D580 runs on it.
The fields go to `RewardType` (+0x5A through 0x6391B8), `RewardValue` (+0x5B), `CurrentEvent` (+99),
`NumberOfEvent` (+100), `HookmanName` (+0x65), `TournamentName` (+0x75), `Class` (+0x85) and `ClassClubName`
(+0x95), in that order. The hookman's progress entry is FUN_004C8A78(kb, city, the record's hookman) → FUN_004C8AA0;
the tournament's counts are FUN_004ACB88(sequence, 0, +0xE0) (the race entries up to its index) and FUN_004ACB48 (all
its race entries). Ported (`loadscreen::career_pack`, `CareerTexts`, `App::career_load_screen`); FUN_0026D580 on
the record is not traced.

It then sets these `_global` values, in order (all strings unless noted):

| Global | Value |
|---|---|
| `showMenus` | 1 (integer) |
| `City` | the city name (city record +0, e.g. `atlanta`) looked up in the string tables, cut to 19 bytes |
| `Mode` | `ls_<mode>` looked up (`ls_arcade` is "Arcade") |
| `ModeID` | the mode name (table 0x6390C8: garage, career, arcade, network, generic, challenge) |
| `Game`, `GameID` | table 0x639080 by +0x18: filler, hookman, tournament, classrace, worldchamp (career only; filler otherwise) |
| `Racetype` | FUN_0033EBD0(race type, laps) looked up, e.g. `HM_Autocross`; type 7 is `HM_Ordered` over one lap, else `HM_Circuit` |
| `RacetypeID` | table 0x639140 by race type (cruise, unordered, ordered, …, autocross, track race); `circuit` for types 7..9 over more than one lap; not set for type 3, whose entry is null |
| `NameOfRace` | `CM_<race name as listed in the city's .loc>` looked up; empty if the race is not listed |
| `NameOfGarage`, `RewardType` (table 0x6391B8: none, cash, ability, vehicle), `RewardValue`, `CurrentEvent`, `NumberOfEvent` (integers), `HookmanName`, `TournamentName`, `Class`, `ClassClubName` | career values; the constructor's defaults are empty strings, `none` and 1 |
| `MyMoney` | the profile's money as `$1,234,567` (FUN_003240B0). Groups after the first are padded to 3 digits, except that a middle group under 100 is padded by the low group's size (`00` if the low group is under 10, else `0`), so 1,002,030 reads `$1,02,030` |
| `lang` | the language code |

Laps come from the `.loc` entry's `NumLaps` (+0x10). DAT_00619D84 overrides them when it is non-zero. The loading
state loads `mcloadstrings` alongside the usual tables. Its 600 ids shared with them read the same.

The engine (`loadscreen.rs`, `Loading::start`) plays the arcade movie for a `--race` load, the generic one for
Restart / Next Race and the garage's for a `--garage` load (`NameOfGarage` by city, 2026-12-13). It sets every value
above. The load-screen clip, the pass pacing and the kept city are loading.md's. `MyMoney` is a new profile's money
for now, `$22,000` (`MoneyAtCareerStart`; no saved profile yet, S-01).

## Vehicle select (MenuVehicle, screen 0x0B; traced and ported 2026-12-14)

MenuVehicle (FUN_003635C8 on MenuSimple, vtable 0x62AB78, front end +0x30) is the pause's `CM_ChangeVehicle`
(FUN_00339D58(0x0B)) and the race editor's `RE_TEST_RACE`. Overrides: destructor FUN_00363600, update FUN_00363798
(while shown, the heading `VehicleSelectScreen` again and MenuSimple's update), tune FUN_003637E0 and init
FUN_00363648 (MenuSimple's), activation FUN_003636B8 (copies the car choices DAT_006F2CF0[2] / F2[2] into +0x120 /
+0x122, which nothing reads back; MenuSimple's activation, the items, the front end's vt+0xD4, the heading
`VehicleSelectScreen` "VEHICLE"), deactivation FUN_00363778 (MenuSimple's), items FUN_00363A40; events are
MenuSimple's (triangle back, FUN_0033A270(0)).

- Items (FUN_00363A40, `PauseMenuList`, title `Vehicle Select`; the front end's +0x21B = 0; the pause hooks'
  vt+0x0C): unless in career (DAT_00619B00 = 2) with fewer than two garage cars (DAT_006E08FC), per racer (session
  +0x50) a value item: a garage choice (DAT_006F2CF0[i] 0) whose slot F2[i] is not below the garage count first
  becomes the showroom (flag 1, index 1) with showroom record 0 copied into the set-up's car config (+0x120 +
  i · 0x2C) and named; else `Player0_Vehicle` (`P%d Owned:`) with the slot's profile name (+0xF5) or
  `Showroom0_Vehicle` (`P%d Stock:`) with `<+0xDF>_short`, joined by `%s %s` (as MenuArcade's). Then in app state 6
  `CM_RestartNewCar` (MenuRaceEditor FUN_00359FE0, race.md "The editor's menus"), else `RestartCruise` for session
  types 0 / 1 / 3 or `RestartRace` (FUN_00363878). Then with one local player (FUN_004B7138), outside app state 6 and
  not from the race editor (DAT_00616467), `SD_Garage` (FUN_0033B480(0x0C)).
- A car item's left / right (FUN_00363800): FUN_00348018(front end, DAT_00619B00 == 2, dir, −1, 1, the selected
  row): outside career the arcade's step ("Arcade"); in career (second argument set) the garage's current slot
  DAT_006E08FD + dir wrapping over the garage (0 with one car), stored as the player's choice (flag 0), the
  current slot and the profile marked changed (DAT_006F2CBC). Then the items again. Back keeps the choices.
- Restart (FUN_00363878): the pause hooks (DAT_00619318 vt+0x14, vt+0x10); each racer's chosen record
  (DAT_006E0900 or DAT_006E2778 + F2[i] · 0x104) into the set-up's car config (FUN_004AE0A8). In career: the career
  event 2 (FUN_004BFD60), its update and leave (FUN_004BFB88, FUN_004C00D0(root, 0)). Else, with no network
  session (FUN_004B7218) and a set-up type other than 0: FUN_004CD108(mediator, set-up, n, DAT_00619DB1 ? 0 : n)
  with n = the vehicle list's count (race vt+0x60 FUN_003DFFE8: DAT_0070E584 +0x28) less the local players
  (DAT_0061B1E0 +0x28), i.e. the race's competing AI cars; DAT_00619DB1 is FUN_0033E850's "no opponent car" flag
  (0 when MenuCustom's opponent car went into the slots, else 1; the editor's test race sets 1), so the opponents
  are picked again for the new car's career order, all of the opponent car when one was chosen. Then app request 6,
  LoadRace (as Restart).

Ported (`frontend::vehicle_items`, `App::open_vehicle_select`, `vehicle_step`, `vehicle_restart`, `CarSelect`;
`mc3 <scene> --race <r> --pause --vehicle-select --shot x.png`): the items over the pause, the car steps, back, the
garage line (the pause's garage confirm) and the restart: the car into the race arguments and, for an arcade race
(whose FUN_004CD108 call the port keeps, `Args::opponent_call`), the opponents picked again with the race's AI car
count. A command-line race had no mediator pick, so its opponents stay. The career branches are not reached (the
port's career pause shows `SD_Garage` in place of Change Vehicle, item 8 below). The race editor's
`CM_RestartNewCar` (the test race FUN_00359FE0, race.md "The editor's menus") is ported as `App::editor_test_race`:
the working copy raced as FUN_00315FE0 sets the session (`UserRace::raced`), four opponents picked with no presets,
DAT_00616467 kept as `Args::editor_test` (cleared only by the editor's start), which drops Next Race, the replay
and the garage line. Checked in a windowed run (2026-12-14): pause →
Change Vehicle → right twice (vp_350z_04 → scion tC → eclipse) → Restart Race reloads with the eclipse. The editor's test race checked through the control channel (2026-12-14): a random
race (27 checkpoints), RE_TEST_RACE, right (scion tC), CM_RestartNewCar: the race loads in Atlanta with the scion and
four eclipse opponents at state 4.

## MenuVideo (screen 0x0A)

MenuVideo (FUN_00364150 on MenuSimple, vtable 0x62AC88, front end +0x34; screen 0x0A by FUN_00339D58's table
0x651D10): activation FUN_003641F0 (MenuSimple's, the items, the front end's vt+0xD4; `MenuOptionScreen` 5 on the
front-end movie, else the heading `VideoScreen`), update FUN_003642B8 (MenuSimple's while shown), items FUN_00364308
(title `Video Options`; outside app state 7 one item `BackToPauseMenu`, FUN_0033A270(front end, 0)). Nothing
opens it: no call of FUN_00339D58 / FUN_00339228 / FUN_0033A188 passes 10, no screen-switch item record
(0x654F58, 0x655CA4, 0x6566CC, 0x656964, 0x656C44 → FUN_00339D58) is built with 10, and the screen word +0xD8 is
never stored as 10 (checked 2026-12-14 over the disassembly). It is a leftover (the Xbox build's `xbox/` tunes
have `menuvideo.ui` too), so the port has no screen for it.

## Pause

- `RacePauseMenu` (FUN_00338E58) owns a Flash movie wrapper (+0x1E4, FUN_00320458). Its update (vt+0x24,
  FUN_0033A7E8) reads the movie's `_global.menuOn` / `showMenus` (string ids 0x651E2C / 0x651E22), steps the movie
  (FUN_00320AE8 with dt −1), handles the network lobby's `OKforLobby`, sets `showbar` 0 in some modes, and on its
  close (+0xDC = 1, or 2) sets `showMenus` = 1 and waits for `menuOn` before closing (FUN_004210F0). A 0.3 s guard
  (DAT_00617ACC against the clock FUN_0041EBA8) delays re-opening.
- `MenuPause` (FUN_003577A0) handles the pad events (vt+0x1C, FUN_00357960): with the front end's screen state +0xD8
  = 6, event 0x4001E726 with the button bits 2 / 8 → FUN_0033BA88, 1 / 4 → FUN_0033BAF0; event −0x3FFFF447 →
  FUN_0033B2A8 (unless +0xE9, +0x21D or pause state 3); events −0x3FFFF448 / −0x3FFFF444 / −0x3FFFF443 change the
  selected `PauseMenuList` item's value (sliders: +0x0C −1 / 1). Its draw (vt+0x24, FUN_00357C90) picks the heading:
  `RaceOverScreen` when the race is over (+0xE9), `Replay` in pause state 3, else `PauseScreen` (FUN_00346FD8).
- `pause.swf` (flash/pause.pck) is the animated background: its scripts read `curSelection`, `tempselection`,
  `actualselection`, the slider lists (`sliderNames`, `sliderVals`, `sliderOns`, `sliderPositions`), the menu geometry
  (`menuLineHeight`, `menuLineScale`, `highlightOffsetY`, `targetMenuHeight`, `offSetX` / `offSetY`) and `showMenus` /
  `menuOn`, which the game code sets.

- The pause items (FUN_00358BF0, from MenuPause's activate FUN_00357858; FUN_005882C8 adds an item with its action
  record, FUN_00588540 sets its label from the string table). With the pause state DAT_00619958 +4 = 3 (replay)
  the heading is `Replay` only; with state 2 (paused), single player, the list is: the heading `Pause Menu`
  ("Game Paused"; `Race Over` once the race is over, +0xE9, which also fires audio event 9) and then
  1. `ContinueCruise` ("Continue Cruise") for race types 0 / 1 / 3, else `ContinueRace` ("Continue Race") — not when
     the race is over;
  2. with the race-flags object DAT_00617ADC +0x98: byte +0x0A set → `QuitThisRun`; else byte +0x05 set →
     `RestartCruise` (types 0 / 1 / 3) or `RestartRace` ("Restart Race");
  3. byte +0x07 → `RestartTournament` ("Restart Tournament", action 7);
  4. `NextRace` ("Next Race", action 1) when not in career (DAT_00619B00 ≠ 2), not from the race editor
     (DAT_00616467) and the race type ≠ 0;
  5. `InstantReplay` ("View Replay", action 0x15) when bytes +0x09 and +0x0D are set, not from the editor, and the
     race state DAT_00619DB8 +4 > 3;
  6. `LookForOtherRaces` ("Look for other racers", action 0x14) in career for race types other than 1 / 3 with
     byte +0x04;
  7. `CM_Options` ("Options", action 7 of DAT_006566CC) — always;
  8. outside career `CM_ChangeVehicle` ("Change Vehicle", action 0x0B); in career with byte +0x0B `SD_Garage`
     ("Go to Garage", action 0x0C);
  9. `GE_EXIT_TO_RE` ("Race Editor", action 9) for an editor session (session +0x48, +0x50 < 2);
  10. `GE_EXIT_TO_MC3FE` ("Go to Menus", action 0x16) with byte +0x0C, not from the editor.
  The network variants add `Community` and `ReturnToLobby`.
- Start and triangle (traced and ported 2026-12-20, `App::toggle_pause`, `pause::start_opens`). The controls' table at
  0x714280 (masks) and 0x664300 gives the menu events: cross −0x3FFFF448, triangle −0x3FFFF447, start −0x3FFFF434,
  select −0x3FFFF433, up / down / left / right −0x3FFFF446 / 445 / 444 / 443, circle / square −0x3FFFF416 / 415. Triangle
  on the pause list goes back to the race (unless +0xE9, +0x21D or app state 3). The lists ignore the start event: the
  race manager's FUN_003EA310 reads the newly pressed 0x800 itself.
  - Not paused (DAT_00619958 +9 = 0): the pause opens (FUN_003460A0) only with +0xE9 clear, DAT_0061442C clear and the
    race state 3..5. The race-over menu leaves +9 clear (FUN_003EE760 sends no pause request), so at state 11 start does
    nothing on the menu or on the screens opened from it.
  - Paused: it resumes (FUN_00346830) only while the pause object's +0x21B is set, for the pad that paused (+0x220). Only
    MenuPause's build FUN_00358BF0 (not with +0xE9) and the editor's list FUN_0035A140 set it; every MenuSimple
    activation (FUN_00380018), FUN_0033B580's question and FUN_0037E458 clear it, so start does nothing on the option
    screens or the question.
  - In the replay the pause's build hands over to MenuRaceOver (0x359644: vt+0xDC), whose activation clears +0x21B, so
    start never closes the replay's list. Paused with no screen up (+0xD8 = 1) it opens it.
- Pause toggling (FUN_0033B2A8, MenuPause's triangle −0x3FFFF447): the pause manager DAT_00619958 goes to state 2 when
  its +9 is set, else to 4 when +8 is (vt+0x0C), then FUN_0033B390. The confirm screen (state 6) answers with
  FUN_0033BA88 (no: back) / FUN_0033BAF0 (yes: runs the pending action +0xFC — 1..3 save / quit, 5 restart, 6 / 7
  …, 0x14 / 0x15 the lobby / replay, 0x24 / 0x25 / 0x26 …).

- The item records (FUN_0042A5E0 / FUN_0042A618): {object, a member-function pointer (8 bytes: 0xFFFF0000, the
  function), an argument, a kind (1 none, 2 with the argument, 4 …)}. Continue → FUN_0033B2A8 (the pause toggle);
  Restart → MenuPause FUN_00358088 (offline: the pause hooks, FUN_004B6FF0, FUN_00343F88, close, race-over cleared,
  request 6 LoadRace; in career FUN_003DFFF8 …); QuitThisRun → FUN_003582A0; NextRace → FUN_00358418(1);
  RestartTournament / LookForOtherRaces / InstantReplay / Garage / RaceEditor / Go to Menus → FUN_0033B480 with 7 /
  0x14 / 0x15 / 0x0C / 9 / 0x16; Options and Change Vehicle → the screen switch FUN_00339D58 with 7 / 0x0B.
- The race-flags object (DAT_00617ADC +0x98): constructor FUN_0037DF28 sets +4 = 1, +5 = 1, +6 = 0, +7 = 0, +8 = 1,
  +9 = 1, +0x0A = 0, +0x0B = 1, +0x0C = 1, +0x0D = 1 (and +0 a string); setters FUN_0037DFD0 (+4), FUN_0037DFD8 (+5),
  FUN_0037DFE0 (+0), FUN_0037DFE8 (+6), FUN_0037DFF0 (+7), FUN_0037DFF8 (+8), FUN_0037E000 (+9), FUN_0037E008 (+0x0D),
  FUN_0037E010 (+0x0B), FUN_0037E018 (+0x0C); +0x0A has none. The race-state-4 enter FUN_003EDF18 sets +0x0D;
  tournament / career code (FUN_004A7400, FUN_004A7B60, FUN_0035A9C0, FUN_004AB348) changes the others. So for an
  offline single race the list is Continue, Restart, Next Race (type ≠ 0), View Replay (racing), Options, Change
  Vehicle, Go to Menus. FUN_004B7218 is the session's +0x108 (online).
- Restart (offline, FUN_00358088; corrected 2026-12-14): the pause hooks, FUN_00343F88, the session's options back
  into the set-up (FUN_004B6FF0); in career (DAT_00619B00 = 2) it reports the race restarted (FUN_003DDBB8(race, 3))
  and leaves through the career, else it requests 6, LoadRace, from the app's manager (DAT_00619958, constructor
  FUN_001A5180, vtable 0x623808: vt+0x0C FUN_001A5278 queues a request in a ring of 10, vt+0x10 FUN_001A5340 runs
  them, vt+0x20 FUN_001A55D0 sets the state, running states 1..8's enter functions FUN_001A56D0, FUN_001A5700,
  FUN_001A5918, FUN_001A5A28, FUN_001A6470, FUN_001A6050, FUN_001A5B08, FUN_001A6760 and clearing +8..+0x0A).
  Requests 6 LoadRace and 7 ResetRace both run FUN_001A76C0: app state 2. Its enter FUN_001A5700 runs
  FUN_001A6798(app, 1): the set-up (DAT_00619B14) is compared with the session (DAT_00619B10) and each of game
  states 0..3 is torn down for reload when it is not loaded, an earlier one reloads, or a field it depends on
  differs (state 0: city +0x00, time +0x04, weather +0x08, +0x50, +0x10E, bytes +0x58..+0x67; state 1: +0x0C / +0x10
  set or clear, bytes +0x108 / +0x10A / +0x10B / +0x10C, or DAT_00619B00 = 5; state 2: the race name +0x68; state 3:
  the race type +0x18, the player count +0x4C, a player's car record, a user race's slot +0x47, race type 1, or
  entered from app state 6); states 4..8 are torn down always (FUN_001A9898(3, 3)). Only when
  one of states 0..3 reloads does it show the loading screen type 2 (FUN_001AA9E8(0, 2, 0), the race's) after the
  session copy FUN_004B6DB0; it restores DAT_00619B00 from DAT_0070E568 when it is 5 (the garage), sets the race
  step mode (vt+0x1C FUN_001A7288) and loads the torn-down states 0..3. App state 6, FUN_001A6050, is only the race
  editor's (request 0x15 LoadRaceEditor, race.md).
- Next Race (offline, not an editor session) is MenuPause FUN_00358418(…, 1): the pause hooks (DAT_00619318
  vt+0x10), the race set-up DAT_00619B14's name cleared, then the race after the session's (DAT_00619B10) in its
  city's `.loc` list (city record DAT_00619D4C + city · 0x4C: +0x14 count, +0x18 names, +0x20 the 0x30-byte records,
  locations.md) is named and FUN_0033D6F8 walks on from it in steps of the argument, wrapping, until a record whose
  type +0x00 equals the set-up's (a `bomb_tag` (15) session looks for `capture_the_flag` (10), restored to 15 after),
  whose type FUN_0033D9A0 allows (not 1 `find_hook`, 2 `hookman_cruise`, 3 `follow` or 15; 18 `frenzy` and 21
  `autocross` only while DAT_00617AE0 is 0: a front-end mode set to 1 by FUN_00371C78 and 2 by FUN_00371B98 (the
  network screens) and FUN_00345198 (a network invite, DAT_00614944 from FUN_0036CCD0), cleared by FUN_0036D668 /
  FUN_00372428 and the main menu's items; offline it stays 0), whose
  laps +0x10 == 1 matches the session race's for type 7 (sprint vs circuit), and that FUN_004D43B0 finds available
  (the career unlock test: always with the `roadtrip` cheat DAT_00619B1C, else FUN_004D42A8's city test and the
  race's career order +0x11 against the progress, cheats.md). When the walk comes back to its start that first
  candidate stays named (the result is not checked). FUN_004BE370 then loads the named record into the set-up (type,
  time +0x0D, weather +0x0C, the 15 / 10 swap), FUN_004B6FF0 copies the session's options over, and the app manager gets
  request 6, LoadRace, as Restart does.
- Quit, Options and the screens: FUN_0033B480(n) stores n at the front end's +0xFC (+0x100 = 0) and switches to
  screen 6 (FUN_00339D58(6): the front end's +0xB8 menu), which acts on the stored choice; Options and Change Vehicle
  switch straight to screens 7 (+0x20) and 0x0B (+0x30). QuitThisRun FUN_003582A0: the pause hooks, app request 2
  (DAT_00619958 vt+0x0C), close, DAT_00618AE0 +4 vt+0x80(0). These all lead into front-end screens.
- Go to Menus (offline): FUN_0033B480(0x16) opens MenuConfirm over the pause. Its question (FUN_0033B580, choice
  0x16) is `PM_AreYouSureExitToMenus_Warn` ("…your current progress will be lost") while the race state
  (DAT_00619DB8 +4) is below 6 and the session's race type (DAT_00619B10 +0x18) is neither 1 nor 3; otherwise it is
  `PM_AreYouSureExitToMenus`. The set-up records share one layout: FUN_001A6798 (and the editor's FUN_001A6050)
  compares DAT_00619B10's first words with DAT_00619B14's, and in the arcade set-up DAT_00619B18 +0x18 is the race type (FUN_0033E850: 0 roam).
  Yes (FUN_0033BAF0 case 0x16 → FUN_0033BF48(0)) runs the pause hooks. In career it leaves through race state 10
  (race.md "Race-over states 8..11") and the front end enters at MenuCareer. Then, with no network session and outside
  career, it sets DAT_00619B00 ≠ 4 into DAT_00617984 and requests app state 0x16. DAT_00619B00 is the session
  mode (corrected 2026-12-14): MenuCustom's GO FUN_0034C870 runs FUN_0033E850, which sets 0 for race type 0 (roam)
  and 1 for every other type; the network set-up FUN_001B4890 1 (0 with no race); career 2 (0x3496BC, the garage's
  career exit); the front end's enter FUN_001A5B08 3; the race editor's FUN_001A6050 4; the garage FUN_001A6470 5
  (kept in DAT_0070E568 by FUN_00334F68 and restored by FUN_001A6798 / FUN_001A5A28). Restart and Next Race keep
  it. So an arcade race enters the front end at 1, MenuArcade (screen 0x19, `bg_arcade`), and only the race editor
  at 0, the main menu (FUN_00344CD8). Ported (`frontend::menus_prompt`, `App::go_to_menus`, `open_arcade_menu`;
  `mc3 <scene> --race <r> --pause --confirm --shot x.png`). Yes leaves the race frozen behind the front end and
  starts the audio afresh.
- Options in a race: FUN_00339D58(7) puts MenuGeneral over the pause, laid out by the ingame `pausemenulist.ui` and
  `menugeneral.ui`. Its activation (FUN_003504B0) heads it `OptionsScreen` (FUN_00346FD8, `sectionName`) when the
  front-end movie is absent. Its items (FUN_003506F8, app state ≠ 7):
  - `CM_TuningOptions` while racing: the app state is not 3, the race state (DAT_00619DB8 +4) is 4, the session's
    +0x4C (FUN_004B7138) is 1, DAT_006F2CF0 is 0 and the race is not over (+0xE9). With race flag +0x0D set (it
    always is while racing) it asks MenuConfirm 0x24 `PM_NoReplayUntilRestart` (DAT_00654F60), and yes switches to
    screen 0x3A (FUN_00339228; `menuigtune.ui`); with the flag clear it switches to 0x3A directly (DAT_00654F58).
  - `CM_Controller_Config` (0x0C), unless the player's car has its hydraulics on (player → +0x14 → +4 → +0x18C
    +0x10).
  - `CM_GameOptions` 0x41, `CM_Hud_Options` 8, `CM_AudioOptions` 9, `CM_Camera_Options` 0x3C.
  - No cheats, language or credits.
  Back (MenuSimple's triangle) returns to the pause list. Ported (`frontend::race_options_items`,
  `Paused::open_race_options`, `--pause --options`): the list, back and the tuning confirm, with the
  screen 0x3A (below). The controller line opens MenuCtrlConfig over the pause, its list on the ingame
  `controllerconfiglist.ui` / `menuctrlconfig.ui` with the heading `Configure`; it works as in the front end and
  triangle's leave returns to the Options list (`App::open_race_ctrl_config`).
- In-race tuner (MenuIGTune, screen 0x3A, constructor FUN_00352AE0, vtable 0x629968 on MenuSimple; activation
  FUN_00352B90, update FUN_00352D90, deactivation FUN_00352CA8, items FUN_003532D8): heading `TuningOptions`, on the
  ingame `menuigtune.ui`. It works on the player's car config (DAT_00619B10 +0x120) bytes +0xD3 (rear grip), +0xD4
  (front grip) and +0xD5 (aero damping), keeping dampening (+0x120), grip (+0x124) and ratio (+0x128):
  - Activation: dampening = 100 − +0xD5; d = +0xD4 − +0xD3 (byte); grip = +0xD3 if d < 0 else +0xD4; ratio = 50 − d.
    It sets `sliderOn` 1, front end +0x2C +0x120 = 1, the list's +0x58 +0x34 = 1 and
    clears race flag +0x0D (FUN_0037E008: no replay until a restart; with the flag clear the Options' tuning line
    opens the screen without the question).
  - Front end +0x2C +0x120 is MenuPause's "reopen in the tuner" flag: while it is set FUN_003460A0 opens the tuner
    (screen 0x3A) in place of the pause menu (screen 2) unless the race is over; Exit (FUN_00353218) clears it, Test
    (FUN_00352D58) keeps it, so a test drive's next pause comes back to the tuner. The list's +0x58 +0x34 is
    PauseMenuList column 2's AlignmentH (FUN_0058B2E8), 1 (centred) while the tuner is up; Test, Exit and the
    deactivation (FUN_00352CA8) put it back to 0. Ported: `Game::tuning`, `open_pause`, `open_ig_tune`.
  - `CM_Dampening` (FUN_00352FE0): ±10 in 0..100, +0xD5 = 100 − it. `CM_Grip` (FUN_00353078): ±1 in 90..100, then
    the ratio step with 0. `CM_GripRatio` (FUN_003530B8): ±5 in 10..90; e = 50 − ratio splits the grip (e = 0 both
    sides it; e < 0 rear it, front it + e; e > 0 front it, rear it − e). Each copies the config to the car's
    (FUN_004AE0A8 → FUN_004ADD90) and clears +0x0D; the config bit 0x80 (set by the items) makes the vehicle update
    FUN_002C35F8 run FUN_002E2290 / FUN_002E2300 / FUN_002E01F8 again.
  - `Reset_IGTune` (FUN_00353188): grip 100, ratio 50, dampening 0, the bytes 100. `Test_IGTune` (FUN_00352D58):
    the list's +0x34 = 0 and back to the race (FUN_0033B2A8). `Exit_IGTune` (FUN_00353218): front end +0x2C +0x120
    = 0, the config into the garage slot (DAT_006E0900 + DAT_006E08FD · 0x104), the profile marked changed
    (DAT_006F2CBC = 1), the car's copy, back to the race.
  - Each update (FUN_00352D90) feeds `pause.swf`: `sliderOns[i]` 1 except the selected slider's 0, `sliderVal` the
    selected one's position, `sliderVals[i]` = dampening · 2 − 100, (grip − 90) · 20 − 100, (int)((ratio − 10) ·
    2.5) − 100, `sliderOn` 1 while the selection is below line 4. The deactivation sets `sliderOns` 0.
  Ported: `frontend::IgTune`, `App::open_ig_tune`, `CarSim::set_grip`, `--pause --tuner`; the exit's bytes are kept
  for the session's next loads (`Args::grip`), as the port's save keeps no config bytes.
- The option screens in a race (MenuAudio 9, MenuHud 8, MenuCamera 0x3C, MenuGameOptions 0x41) go over the pause on
  the ingame `pausemenulist.ui` and their `.ui`, headed `AudioOptions`, `HudOptions`, `CameraScreen` and
  `OptionsScreen`. Their lines differ from the front end's:
  - MenuAudio (FUN_00384390) leads with `CM_Music_Channel_<name>` when the music manager has a list and the sound
    manager's +0x70 is clear; the front-end sound unload FUN_00207980 clears it, so in a race it shows. Left / right
    (FUN_00384338 → FUN_001AD8E8) step the channel over Rap, Pop, Techno, Drum, Dance, All_Cities, wrapping; the
    playing song stops and the list follows.
  - MenuHud (FUN_003524D8) leads with `CM_Hud_On` / `CM_Hud_Off` from front end +0xEA + player (1 at the title in
    PCSX2). FUN_00352180 flips it and calls FUN_00272BF8 → FUN_00272A28, which hides or shows every HUD element but
    the location list, the global and career maps, the splashes and chat / notifications. The front end is rebuilt
    per race, so each race starts with the HUD on.
  - MenuCamera (FUN_00348890) has no default-camera line, MenuGameOptions (FUN_0034FF80) no manual save.
  Ported (`option_items`, `App::open_race_option_screen`, `Game::hud_on`; headless `--pause --options` with
  `--audio-options`, `--hud-options`, `--camera-options` or `--game-options`); back saves the settings.
- The box in a race: the front end is built again on `tune/ui/ingame` (FUN_00344B98 from 0x1AA058), and no
  background switch runs there, so no FeView record applies. The ingame `reset_confirmation.ui` puts the description
  at 80, 152 (388 × 120, scale 0.69 × 0.71) and the list at 60, 227 (rows 30, zoom 0.81, column 418, OffsetY −11).
  FUN_003657D0 leaves the list there (it moves it under the text only in app state 7) and feeds `pause.swf`:
  `offSetX` = description x − 20, `offSetY` = y, `highlightOffsetY` 87.0, `targetMenuHeight` = the description's
  height (+0xC4) and `targetMenuWidth` 640. While screen 6 is up, the list's feed FUN_0033F6D8 sends only
  `menuLineHeight` (row · 480 / 448) and returns (`ConfirmLook::race_globals`).
- The heading: MenuPause's draw (vt+0x24, FUN_00357C90) calls FUN_00346FD8 with `RaceOverScreen` ("RACE OVER")
  when the race is over (front end +0xE9), `Replay` in pause state 3, else `PauseScreen` ("PAUSE"); FUN_00346FD8
  narrows the string (FUN_00435F88) into the front end's +0x60 buffer and sets the movie's `_global.sectionName`
  (FUN_00320918; `title` on the network wrapper DAT_00617980 +0x6B4). `pause.swf`'s `box` clip copies it into
  `_root.box.slot.text` each frame. FUN_00339020, which the item builder calls with `Pause Menu` / `Race Over`, is an
  empty stub in this build, so the `MenuHeading` values of `racepausemenu.ui` are not used by the pause screen.
- Opening and closing: MenuSimple's activation shows the list at once (FUN_00380018 → list vt+0xA4(1), FUN_00587A80:
  state 5, no slide-in; with 0 it would be state 3, the `SlideIn*` slide from `SlideInOffScreenPos`), and its
  deactivation FUN_00380250 hides it at once (vt+0xA8(1), FUN_00587B88: state 6; 0 would slide out to
  `SlideOutOffScreenPos`), so the pause list never slides. The panel's entrance is `pause.swf`'s own: the `box` clip
  eases from its start toward `offSetX`. RacePauseMenu's update (FUN_0033A7E8) hides the movie (FUN_003211B8(0))
  while both `menuOn` and `showMenus` are 0, steps it (FUN_00320AE8, dt −1); while a menu is up it sets the guard
  DAT_00617ACC = clock + 0.3 and, on a pending close (+0xDC = 1), sets `showMenus` 1 and closes (FUN_004210F0) once
  `menuOn` is set; with no menu up it sets `showMenus` 0 and deactivates itself (vt+0x6C(0)) once the clock passes the
  guard. `pause.swf`'s scripts only initialise `showMenus` / `menuOn` (both 1), so the panel simply stays 0.3 s after
  the list goes, over the resumed race.

## The list class (FUN_0033F550 on FUN_005864B0)

- Base constructor FUN_005864B0(this, name, columns, rows, …, multi-page, font, …): column layouts at +0x58 (0x18
  each: width, alignment (0 centre, 1 left, 2 right), OffsetY, image scale, shrink-to-fit byte +0x10 = 1, vtable),
  column kinds at +0x2A8 (0xC each: u16 text flag, u8, u32 text length; FUN_00587DD0 image, FUN_00587DF8 text),
  cells +0x2B0, items +0x2AC (0x10 each: id, cell pointer, flags (bit 0 not selectable)), per page the count +0x29C
  and the selection +0x2D0; +0x375 (centred) and +0x376 (wrap) = 1 unless a list clears them (the list at front end
  +0xFC does). `PauseMenuList` (+0xF0) has 4 columns (0, 1, 3 images; 2 text, 64 characters) and 16 rows.
- The tune (FUN_0058ADA0, from `pausemenulist.ui`): `BoundingBoxHeight` +0x5C, `RowHeight` +0x60, `TextZoom` +0x64,
  `CursorPulseSpeed` +0x68, `CursorMinPulseValue` +0x6C, `CrossFadeAnimLength` +0x70, `UpDownAnimLengthMin` / `Max`
  +0x74 / +0x78, `NumLinesToMaxUpDownSpeed` +0x7C, the slide timings +0x80..+0x90, `Column_<n>.Width` /
  `.AlignmentH` / `.OffsetY` / `.ImageScale`, the arrow offsets +0x384..; FUN_0033FD70 adds `Reg Color` +0x3E0,
  `Cursor Color` +0x3F0, `Img Color` +0x400, `Alt Color` +0x410 (constructor defaults (0.8, 0.5, 0.12, 1),
  (0.8, 0.8, 0.8, 1), (0.8, 0.8, 0.8, 1), (0.8, 0.8, 0.8, 1)).
- MenuSimple's activation FUN_00380018 then moves the list to its `.ui` (`menupause.ui`: `ScreenX` / `ScreenY`
  +0x60 / +0x62 → list x / y, `RowHeight` +0x64 → list +0x60, `VertOffset` +0x68 → the text columns' OffsetY
  (FUN_0033FCD8), `TextZoom` +0x6C → +0x64 and every row's zoom (FUN_0033FD30), `HilightYOffset` +0xFA → +0x42E;
  the `Secondary*` and keyboard values follow at +0x70.., whose defaults (125, 145, 60, 90) match the file's order).
- Per frame (vt+0x24 FUN_0033FE60): the colour slots +0x330 + n·0x10 (FUN_00588190) get slot 0 = Reg, slot 1 =
  Cursor (or (0.8, 0.3, 0.3, 0.9) while +0x42C counts down), slot 2 = Img; then the base update FUN_00587108. Pad
  moves (FUN_00588828 → FUN_005889C8): up / down step over unselectable items, wrapping when +0x376; the move
  animation's length is Min + (Max − Min) · (1 − clamp(+0x3BC / `NumLinesToMaxUpDownSpeed`)), +0x3BC being 10 for a
  press (so the minimum).
- The draw (FUN_00587418): pulse = min + (1 − min) · |sin(clock · speed)| (FUN_0041C8B0 sin, FUN_0041EBA8 seconds),
  move = (clock − start) / length clamped, then the row draw (vt+0xC8; the pause list's FUN_00340A78 over the base
  FUN_00589858). Per row and column: text columns through FUN_002BC8A0 at (column x, row y + OffsetY), alignment
  flag 1 centre / 2 left / 4 right in the summed column width, zoom = the row's zoom, x-squeezed to the column when
  FUN_002BD9F0 measures it wider; image columns through FUN_0058A4E0. In centred mode the selected row's zoom grows
  0.01 a frame to 1.07 · TextZoom and the others shrink back, and unselected rows take alpha +0x42D / 10.
  The colour (vt+0xC4, FUN_003401A8 over FUN_005E89F8's slots 0 / 1): the selected row Cursor + (Reg − Cursor) ·
  move · pulse (FUN_00587418 passes move and pulse as f14 / f15), the previous selection the reverse fade by
  1 − move without the pulse, others Cursor; the row under the mouse
  (+0x3B8, FUN_0058A840; −1 without one) is brightened ×1.35. Alpha bytes are (a · 255 + 1) >> 1 (0x80 = 1).
  Rows step by +0x60 from the list y; (+0x5C + 6) / +0x60 rows are visible.
- The movie (`pause.swf`, the RacePauseMenu wrapper +0x1E4): FUN_00340A78 sets `actualselection` (the selection),
  `showArrows` (the item kind == 2, a slider) and `curSelection` (selection − first shown row, one less when the
  list is scrolled); FUN_0033F6D8 sets `colorBase` 0x801E4680, `colorRim` 0x80E4E4E4, `colorMenuHighlight` and
  `colorTitle` 0x80FFB000 and, unless race state 9, the floats `menuLineHeight` = RowHeight · 480 / 448,
  `highlightOffsetY` = (+0x42E + 6) · 480 / 448 + 1, `offSetX` = x − 20, `targetMenuWidth` 640, `offSetY` =
  y · 480 / 448, `targetMenuHeight` = min(rows · RowHeight, BoundingBoxHeight) (extents merged across lists drawn
  at the same clock); MenuPause's activation sets `highlightOff` 0. The movie's stage is stretched to the frame
  (the draw's scale DAT_0070F1B0 / B4 = frame size / stage size, 0x20B5B4).

Ported (`mc3::pause`, 2026-12-07): the offline item list, the list layout, colours, pulse, zoom and wrap, the
`pause.swf` globals, PAUSE / start to toggle, POPUP_UP / DOWN and POPUP_SELECT; Continue resumes; Restart reloads
the race behind the loading screen (below); the other actions are described below; the heading is fed as `sectionName` (above). On unpause the panel stays 0.3 s over the resumed race. Next Race walks the city's `.loc` / `.locinf` list (`pause::next_race`, every race taken as available) and reloads with the race's time / weather variant. The previous selection (+0x300 per group, the row draw's
stack arguments; FUN_0058B370 copies the selection +0x2D0 into it before each move, the reset zeroes both) fades back
by 1 − move (ported 2026-12-07). Open: the other actions, the menuOn / showMenus close handshake, and the network variants.

## PC keyboard and mouse (port addition)

The PS2 front end reads only the pad word. The port adds the keyboard and mouse:

- **Keyboard.** Held keys become pad bits through the game's own PC map (`pc_controls_keyboard_only.map`, the
  unreleased PC port's file on the disc). POPUP_UP / DOWN / LEFT / RIGHT (DIK 200 / 208 / 203 / 205, the arrows) are
  up 0x1000 / down 0x4000 / left 0x8000 / right 0x2000. POPUP_SELECT (28, Enter) is cross 0x40, POPUP_BACK (48, B)
  triangle 0x10 and PAUSE (25, P) start 0x800 (`Input::menu_keys`, OR-ed into the title's pad word). Escape is also
  triangle on the front end, a port choice because no map binds it; outside the front end it still quits.
- **Mouse.** No map binds a POPUP action to the mouse (`pc_controls_mouse.map` keeps the keyboard's keys), so the
  mouse is a port choice (`mouse_menu`):
  - Moving the cursor over a row selects it, with the up / down sound and slide.
  - A left click on a row is cross; on a value row it steps the value instead, left (0x8000) left of the text
    column's middle and right (0x2000) right of it (`PauseMenu::click_side`).
  - A right click anywhere is triangle.
  - A row spans `RowHeight` down from its text top, and the list's column [ScreenX, ScreenX + Column width]
    (`PauseMenu::row_at`); headers are skipped.
  - The list is the one drawn on top (`title_menu`, draw_title's order): a confirm's Yes / No list over its
    screen, nothing while a help box hides the list.
  - The in-race pause list takes hover and the left click; a screen over it (Options and its sub-screens) also
    the right click and the value steps.
  - A row the mouse picks pins the centred list's scroll (`PauseMenu::visible`, `pinned`): the game's list puts the
    selection in its middle, which would move another row under a still cursor. The keys and the wheel unpin it.
  - The wheel steps the selection: a line away from the user is up (0x1000), towards is down (0x4000), one a frame
    (`App::take_wheel`; a touchpad's pixels count 40 to the line).
- **Prompts (PC-only, U-11).** The game has no PC prompt set: its PC maps are on the disc, but no keyboard glyphs,
  strings or front-end images for them. While the keyboard was used last the port draws a keyboard key with the bound
  key's label in place of each pad button; a pad's first input brings the game's own pictures back, and a key press the
  keys again. The keys follow the bindings at once. The parts:
  - `keycaps` draws the key pictures itself (no game or third-party art): one atlas with every key a control map can
    name, and a private-use character (U+E000 + the DirectInput code) for each, so a key can stand in text.
  - `prompts` knows the bindings and turns a button into its key. In text (`font`, the movies' edit texts) it replaces
    the fonts' button symbols (strings.md) and the buttons named in words, in the five languages. Subtitles and race
    markers speak of driving (`Context`): R1 is the handbrake's key there, and the next item's key in a menu.
  - `flash::Buttons` finds the pictures in the movies: nine button bitmaps, by a hash of their pixels; the nav system's
    buttons, a blank disc (navsys 31, navsys_t 27) under a symbol of lines (three a triangle, a mirrored pair a cross)
    or rings (a circle); and the plates with a name on them (L1 / R1, L2 / R2, SELECT; the arcade's prints its name
    twice).
  - The HUD's map prompt (`hud_messageon_<lang>`) has SELECT painted in: the port covers it and draws the key there.
  - The Controller Mappings list keeps the pad's names. The tutorials' films show a filmed pad, which stays.
- **Exit.** Triangle on the title screen (Escape there too) exits the application, a port addition: the PS2
  title ignores triangle and its Quit Game (yes) only returns to the title, so a controller-only PC had no exit.
- **Scripted input.** `--input-script "secs:action[:arg];…"` replays key (`key:KeyJ`), text, click
  (`click:left|right`), cursor (`move:x,y`, or `row:i[:l|r]` over a row of the top list), wheel, pad 0's buttons
  (`pad:cross[:secs]`, OR-ed into the pad word, a pad present even with none connected) and `log` / `quit`
  events through the window's own handlers (`App::key_input`) from the app's start; with a windowed `--main-menu` the
  game ends at the title. This drove the checks of the windowed menus (2026-12-08). Port test hooks (no game
  counterpart): `continue:<city>` (MenuCareer's Continue), `cruise:<city>` (the career cruise started directly),
  `win` (the race ends at state 6 with the player won and placed first), `tp:x,y,z,heading` (the player's car
  moved, as the debug teleport) and `log` also lists the player's and the opponents' positions and speeds; with `MC3_SAVES` pointing at a copy of the saves they drive a career through its states.
- **PC options.** MenuGeneral's list ends with a port line, `PC Options` (screen 0xF0, unused by the game), opening
  a screen on MenuGameOptions' layout and movie with the `settings.json` options the game has no screen for:
  resolution (1280 x 720 .. 3840 x 2160, `frontend::RESOLUTIONS`), window mode, v-sync, MSAA, FXAA, render scale, DLSS (PC-08), texture filtering, ambient occlusion,
  road reflections, bloom, sharpening (PC-07), PS2 look, draw distance, car detail distance, HUD aspect, mouse
  steering and manual gearbox (`frontend::pc_options_items` / `pc_option_step`, scales in 0.25 steps).
  It shows eight rows at a time and scrolls. The labels are English: the game's string tables have none for them, and
  its font has no `%`.
  DLSS reads Off and does not step where it cannot run. Each step takes effect at once (`App::apply_pc_option`); back saves the values. The resolution is the window's: a
  borderless window keeps the screen's size and takes the resolution up when it goes back to windowed. MSAA makes the
  renderer's pipelines again and keeps the uploaded models (`Renderer::reconfigure`); the PS2 look and the
  texture filtering also change how textures are sampled, so the running game's models are uploaded again (`Game::forget_models`, `upload`).
- **Keyboard mappings (PC-only, U-09 / U-11).** A port line under the game's `Controller Mappings`, `Keyboard Mappings`
  (screen 0xF1), in the front end's options and in the pause menu's. It opens the keyboard's bindings on the
  controller screen's layout (`menuctrlconfig.ui`, `ControllerConfigList`, heading `Keyboard`; the front end's list is
  two rows shorter, so that no row lies under the prompts as the controller screen's last does):
  - `Load: PC Default` drops the settings' `key_bindings` and takes `pc_controls_keyboard_only.map` again, with the
    port's own keys for what that map leaves out (`controlmap::PORT_KEYS`: W A S D, the wheels' hydraulics, and the
    pad buttons the menus, garage, map and editor read).
  - `Driving` and `Menus` head the actions (`controlmap::KEY_ROWS`), each with its keys as pictures.
  - Cross on an action waits for the next key press. A key the DirectInput maps can name becomes the action's only
    key; if another action in the same part had it, that action takes the old key. Escape or an unnamed key cancels.
    Square or Delete clears the action; the keys the menus cannot do without cannot be left empty.
  - Triangle saves `key_bindings` to `settings.json`. The changes apply at once.

## Rewards screen (MenuRewards, screen 4; traced and ported 2026-12-08)

FUN_0035E2A0 (vtable 0x62A738): the movie +0x120 (FUN_00320458), the appear sound +0x124 (`common.txt` entry 43
`kAudSfx_ScreenAppear`, `UI_SCREEN_APPEAR`), the layout FUN_0035F4D8 from `tune/menurewards.txt` (`posX` +0x12C 212,
`posY` +0x130 140, `nextPosX` / `nextPosY` +0x134 / +0x138 234 / 140, `width` +0x128 512, `height n` +0x140 + 4n
156 / 75 / 75; defaults 300 and 330 / 340 / 350), the countdown +0x150 = 5. Race state 9's enter opens it
(FUN_003456B0) when FUN_0035E4C0 holds (race.md "Race-over states").

- Activation FUN_0035E568: the movie `reward01_<lang>` (`highlightOff` 1), the front-end movie's `highlightOff` and
  `transition` 1.
- Update FUN_0035E9F8 (front end in state 4): `ready` 1 on the movie turns the page (FUN_0035F188); with the movie
  loaded and the countdown above 0 it counts down, sets the items (vt+0xE4) and on the front-end movie the heading
  `RewardsScreen`, `transition` 1, `targetMenuHeight` (height 0 on the summary, else the movie's `FlashHeight` or
  height 1), `offSetX` / `offSetY` (`posX` / `posY`, else `nextPosX` / `nextPosY`), `targetMenuWidth` = (width + 30)
  · 640 / DAT_0070E510 (512: 677), `showMenus` 1, `menuOn` 1; then once `initGlobals` 1 on the movie and the appear
  sound. Then the movie steps.
- Items FUN_0035ED88: on the summary (+0x13C = 0) `screenTitle` (the rewards object's title +0xB0), `finalPosition`
  (+0x15C), `reward` (`rw_prz_mny` with the prize +0xAC), `total` (`rw_total_mny` with the money +0xAC0) and the
  page count (+0x14C, the found list +0xA8); past it `message` (+0x26D).
- Pages FUN_0035F188: past the last FUN_0035F478 deactivates the screen and sets race state 10. Else `initGlobals` 0,
  the countdown 5, the message (the found item's +0x0C string, or when paid as money `$%d %s` with its cash +0x18 and
  `instead of vehicle`), the movie `reward_<item +0x10>` (the `UnlockingId`: the `Item` name +0x08 is set for vehicles only;
  all 138 shipped items have the movie) with `highlightOff` 1, and +0x13C + 1. PC only: a missing movie's page is
  passed over.
- Events FUN_0035E910 (gated by vt+0xB8 FUN_0035E450: +0xF8 clear and the list's +0x368 = 0): triangle
  (−0x3FFFF447), up / down (−0x3FFFF446 / 445) and select (−0x3FFFF433) are dropped; cross (−0x3FFFF448) runs the
  ResultsList's selected action record (FUN_005880C0 → FUN_0042A698), which is blank (type 0, nothing runs): the results
  screen's deactivation FUN_0035CF20 reset the list (vt+0xA8 FUN_00587E50: the selection 0 and the 20 records from
  DAT_006D5588, zero); the rest go to MenuSimple. The movies take cross through the key table (flash.md "Keys"): `reward01`'s button (key 13
  and bit 4) sets `continueOn` once `tempo` is 2 (before that it jumps the panel to frame 70), and the panel's fade
  sets `_global.ready`.
- Deactivation FUN_0035E828: `initGlobals` 0, the countdown 5 again, `transition` 1 on the front-end movie.

The race is not paused under the screen (race.md "Race-over states 8..11").

Ported (`rewards_screen`, `App::open_rewards`; GU-104).

## Menu sounds

The front end's sounds are `tune/audio/common.txt` entries (the table DAT_006B50C0, `Name` lines in order;
FUN_00204878 names them in the current HUD bank). Entering the front end (FUN_001BE628) switches the bank to
`Hud_MC3_FE` (FUN_002078D8, which also starts the `Frontend` mix event 5); the garage uses `Hud_MC3_GARAGE`
(FUN_00207700, event 6) and a race `Hud_MC3` / `Hud_MC3_LM` (FUN_00207248). Every menu sound object is bound to the
sound manager's +0x38, mix group 10 `Pause` (FUN_0044A868).

- **Menu lists** (FUN_00586E88, on the list class): +0x3A0 entry 52 `kAudSfx_SelectUp` UI_NAV1_UP, +0x3A4 entry 46
  `kAudSfx_SelectDown` UI_NAV2_DOWN, +0x3A8 entry 43 `kAudSfx_ScreenAppear` UI_SCREEN_APPEAR, +0x3AC entry 44
  `kAudSfx_ScreenDisappear` UI_SCREEN_DISAPPEAR, +0x3B0 entry 16 `kAudSfx_MsgError` ERROR. The move FUN_00589050
  stops and replays the up / down object when the cursor moved (a wrapping list, +0x376, with one item counts);
  otherwise it calls the error object's vt+0x50 (FUN_005CCE70, a query of +0xC), so nothing plays. The list update
  FUN_00587418 plays the appear sound once its show (state 3) passes the delay +0x84, and the disappear sound when its
  hide (state 4) starts, each only with items. The show / hide are list vt+0xA4 FUN_00587A80 / vt+0xA8 FUN_00587B88
  (vtable 0x635708): an argument of 0 animates (state 3 / 4, with the sounds), any other is instant (state 5 / 6,
  silent). MenuSimple's activation FUN_00380018 shows its lists with 1 and its deactivation FUN_00380250 hides them
  with 1; the message box shows with 1 (FUN_00365418) and every caller of its hide FUN_003654D8 passes 1
  (MenuConfirm's FUN_0034ABD8 among them); the save game select's show (0x37E8B4) passes 1. So the ported screens'
  lists never play the appear / disappear sounds.
- **MenuSimple** (FUN_0037F5A8) builds its own objects +0x104.. (entries 48 left, 50 right, 52 up, 46 down, 43
  appear, 44 disappear, 16 error), played (stop, then play; vt+0x28 first when the argument is set) by the virtuals
  vt+0xF4 left FUN_0037FA50, +0xF8 right, +0xFC up, +0x100 down, +0x104 appear, +0x108 disappear (the same slots in
  every screen's vtable). Its event handler FUN_003802C0 (vt+0x1C) plays left / right on events −0x3FFFF444 /
  −0x3FFFF443 when the selected item is a value item (flag 2), after setting its step −1 / 1; MenuArcade (outside
  its help box, FUN_0033D2D0), MenuCareer (FUN_003491C0), MenuCustom (FUN_0034BB60), MenuCustomRaceType
  (FUN_0034C600) and MenuSaveGameSelect (FUN_0037F380) pass these events to it; MenuPause (FUN_00357960) and
  MenuModeSelect (FUN_00353860) do not. The appear / disappear virtuals are called only by screens the port does
  not have: the network screens' FUN_00378538 (the `raceDetails` toggle; vtable slot 0x62BB2C), FUN_0037D750
  (vtable slot 0x62BC3C) and FUN_0037BD48 (both on the network session DAT_00619D5C, playing front end +0x90's),
  FUN_0036C500 (from the 0x36B558..0x36D0F0 network screens) and FUN_003558F8 (the `ST_ColStat*` stats list,
  from 0x354F0C); FUN_0033A7E8's +0x104 / +0x108 calls are on DAT_00619D5C, not sounds.
- **Keyboard** (ChatKeyboard, one voice +0x8D0 re-pointed with vt+0x28 before each play; FUN_00580D10 builds the
  base's 45 / 53 / 16): a key press (FUN_00584668) plays entry 53 `kAudSfx_SelectXButton` UI_SEL_X_BUTTON for a
  typed character, an allowed space, shift (allowed or not) and backspace (FUN_00584478); a character or space at the
  limit plays nothing; an accepted text plays entry 45 `kAudSfx_SelectAccept` (also UI_SEL_X_BUTTON). The pad
  (FUN_00583B10): triangle entry 16 ERROR, L2 / R2 entry 53 (then the shift / side-column toggles when allowed), the
  grid moves nothing; the side column's moves and toggle (FUN_00583938 / FUN_00583A60) entry 45. Typed characters
  press keys the same way (8 / 10 / 14 / 32 through FUN_00584668); character 27 cancels silently. The duplicate-name
  warning plays entry 48 `kAudSfx_SelectLeft` UI_NAV3_LEFT.

Ported (2026-12-08): the keyboard's sounds (`keyboard::SOUND_*`), MenuSimple's left / right on value items
(`PauseMenu::side`, MenuCareer and MenuArcade / MenuCustom / MenuCustomRaceType) and the lists' up / down sounds (`pause::take_sounds`, `GameAudio::play_menu`; `Hud_MC3_FE` while
the title / front end runs, else `Hud_MC3`), at the voice level as the HUD sounds are (the group's `Pause` volume and
the event ramps are not applied). The ported screens play no appear / disappear sounds (above). The front-end camera's moves play
`FRONT_END_TRANSITION` ("Front-end city camera").

## Front-end city camera

The menus' per-city points are the front end's 3D camera, not the race's:

- MenuSimple's tune (FUN_003810A0) reads `%s Look at` / `%s Target` for each city into +0x98 / +0xC8
  (MenuCtrlConfig's FUN_00383C38 into +0xA4 / +0xD4). FUN_00380DD0 copies the current city's pair to the front-end
  movie wrapper DAT_00617980 +0x650 (look-at) / +0x65C (eye), but only the network code calls it (vt+0xE8 at 0x378060,
  0x379F48, 0x369E98): offline an activated screen does not move the camera. FUN_003806E8 calls FUN_003230A8. Both run
  only in app state 7 (the front end), so they are unused in a race.
- FUN_003230A8 (with no menu points): eye = viewport 0's camera position (+0x34), look-at = the first hit of a ray
  from it 100 units back along its axis +0x28 (the world's ray query, vt+0x60, mask 0xF); the old look-at goes to
  DAT_006C2E28.
- FUN_00322E80 places viewport 0's camera at +0x65C looking at +0x650 (FUN_002410D8). FUN_00322618 is the
  per-frame update: with no camera path (+0x680[+0x6B0] null) it places the camera; while +0x49 is set it eases
  eye and look-at from the old values to the new over DAT_00617990 seconds by (1 − cos(πt)) / 2, hiding the movie
  (FUN_003206C0) past 0.7; with a path (+0x6AC ≥ 0) it plays the path's keys (FUN_00457BE0) at 0.033 per frame.
- The wrapper DAT_00617980 (0x840 bytes, FUN_003219B0 → constructor FUN_003211D0, released by FUN_003219E8): the
  movie +0x6B4 (FUN_00320458, 0x6C bytes); viewport 0's camera manager switches to its camera +0x70
  (FUN_0031F088) and the camera's position +0x34 starts at DAT_006C2E28; **+0x30 = 1.5** (the path's seconds),
  **+0x34 = 1.0** (the eased move's seconds), +0x6AC = 0, +0x48 = +0x49 = 0; the eight message-box records
  +0x820.. (`Msg Box Main Menu`, `… Arcade`, `… Career`, `… Options`, `… Networking`, `… Save Game Select`,
  `… Title Screen`, `… Language Select`, FUN_003665E0); the paths (FUN_003217E0); the movie quad DAT_00615708
  (FUN_00203DB8); and the per-city records, each defaulted to TL (−5, 5, 0), BR (5, −5, 0), Color (0.8, 0.5, 0.12,
  1). It registers as the tune `FeView` (FUN_0055F498 / FUN_0055F3D8; `tune/ui/en/feview.mc3feview`).
- The tune (FUN_003232C8): `Menu Transitions` f32 → +0x34 (the file: 2.015681), `City Transitions` f32 → +0x30
  (3.0), `Turbo Color` vec4 → DAT_006C2E60, then for the four city records (DAT_00619D4C + i·0x4C +0: sd, atlanta,
  detroit, tokyo) and the six backgrounds (MainMenu, Arcade, Career, Options, Network, SaveGame) `%s <bg> TL`
  vec3 (+0x50 + city·0x180 + bg·0x30), `%s <bg> BR` vec3 (+0xC), `%s <bg> Color` vec4 (+0x20). The file's
  `dlc1…` keys name no city record and are not read.
- The paths (FUN_003217E0): eleven `anim/<c>_<name>.anim` (FUN_00457258("anim", ..)), `<c>` the city record's +4
  (the shipped files: `s_`, `a_`, `d_`, `t_`), at +0x680 + 4·i: 0 `_mtoc`, 1 `_mtoa`, 2 `_mton`, 3 `_mtoo`, 4 `_mtos`, 5 `_ctom`,
  6 `_atom`, 7 `_ntom`, 8 `_otom`, 9 `_stom`, 10 `_title`; +0x6B0 picks one.
- The record's TL / BR (FUN_00322210, city < 4, background +0x3C) are the corners of the quad DAT_00615708
  (FUN_00203E28: (TL.x, TL.y, TL.z), (TL.x, BR.y, TL.z), (BR.x, TL.y, BR.z), (BR.x, BR.y, BR.z)) that the
  front end's draw (0x1A2DCC: FUN_00203EB8, the movie's draw FUN_00320F80(movie, 1), FUN_00203F78) draws the
  Flash background into, in the world; the Color (FUN_00321A28) is the menus' text colour (FUN_00346AD8 → the
  screens' +0x3E0, and screen-set +0x128 +0x8A0). FUN_00321CC0 sets the movie's prompt texts (`txtPrompt_*`).
- FUN_003224C8 (wrapper, eye, look-at) starts the eased move. It does nothing while +0x48 (a path) is set;
  otherwise the current look-at DAT_006C2E48 becomes the start DAT_006C2E28, the look-at goes to +0x650 and the
  eye to +0x65C, FUN_001A4458 moves DAT_0061443C's +8 object (+0x20) to the eye, DAT_00617990 = +0x34,
  DAT_00617988 = DAT_0061798C = 0 and +0x49 = 1. The clock is FUN_0041EBA8 (seconds): at the first frame
  DAT_00617988 = now, the start eye DAT_006C2E38 = the camera's +0x34.
- The screen changes (FUN_00339D58(fe, new): fe +0xD8 the old screen, +0xE0 the new) call FUN_00339628, which in
  app state 7 for a city < 4 starts the eased move to the new screen's tune points (the screen-set's pointer for
  the screen, +city·12 +0xC8 eye / +0x98 look-at; screens 0xC / 0x42 use +0xD4 / +0xA4): 7 / 0x19 / 0x1C / 0x1E
  not from the main menu 0x14 (those play a path), 8, 9, 0xA, 0xC, 0xD, 0xE, 0x33, 0x1A, 0x1B, 0x1F, 0x20, 0x26,
  0x27 / 0x2B / 0x2C (0x2B's points), 0x28 (0x28's, only on background 5), 0x29 (from 0x28), 0x2A, 0x2D, 0x2E,
  0x2F, 0x32, 0x39, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x41, 0x42; with screen 0x1E current or on the stack, 0x1E's
  points. The main menu 0x14 is not in the list, nor are the car select 0xB, the message box 6 and the keyboard 0x11.
  Two screens take another screen's points: the game options 0x41 MenuCheats' (as 0x32) and the credits 0x42
  MenuCtrlConfig's (as 0xC). Leaving the save select 0x28 (FUN_00339D58) clears the wrapper's +0x48, so the next path or
  move starts over a playing one.
- The message box (MenuConfirm, FUN_0034AD18): its answer goes through FUN_00339A00 only when the next screen is the
  title 0x29 (Quit Game's yes: path 4, background 5, to the save select's points +0xB0); any other answer switches at
  once (FUN_00339228), without a path.
- FUN_00339A00(fe, from, to) plays a path (+0x6B0, FUN_003224C8 to the new screen's points, FUN_00322350 with the
  background): from 0x14 to 0x19 path 1 bg 1, to 0x28 (or 6 → 0x29) path 4 bg 5, to 0x1C path 0 bg 2, to 7
  path 3 bg 3, to 0x1E path 2 bg 4; to 0x14 from 7 path 8, 0x19 path 6, 0x1C path 5, 0x1E path 7, 0x28 path 9
  (8 when the background is 3), the main menu's points, bg 0.
- The first entry (FUN_00344CD8 by DAT_00617984): 0 the main menu (path 9, bg 0), 1 arcade (path 1, bg 1),
  2 career (path 0, bg 2), 4 network (path 2, bg 4), 5 screen 0x28 (path 4, bg 5), 7 screen 0x3B (path 3, bg 3),
  other the save select 0x29 (path 10 `_title`, bg 6 → 5); FUN_00345198 runs it when no save is loaded
  (DAT_00619D5C +0x10 < 0), and sets DAT_00617984 = 7 the first time FUN_004B6940 gives −1.
- FUN_00322350 (wrapper, background) / FUN_00322308 set the background index +0x3C (6 becomes 5). FUN_00322350
  (not while +0x48) sets +0x48, restarts the path object +0x14 (vt+0x50 / +0x20 / +0x10), DAT_00617990 = +0x30,
  +0x49 = 0, +0x6AC = 0 and names the movie's next Flash file (FUN_00320698: 0 `bg_main.swf`, 1 `bg_arcade.swf`,
  2 `bg_career.swf`, 3 `bg_options.swf`, 4 `bg_network.swf`, 5 / 6 `bg_savegame.swf`), then FUN_00323908.
  FUN_00322308 (not while +0x48) only sets the index and the records (FUN_00322210) and runs FUN_00323908.
- The path (FUN_00322618 with +0x6AC ≥ 0): at key 0 it restarts the path objects and the renderer pass
  FUN_00502D98 with viewport 0's camera and the eye; each frame t = DAT_00617988 / DAT_00617990, DAT_00617988 +=
  0.033, key = trunc(t · frames) (at most frames − 1), FUN_00457BE0 evaluates that frame (no blend), the camera's
  rows are FUN_0023FEF0(values 3..5, "xyz") = FUN_00240040 (the pre-race camera's Euler rows) and its position
  values 0..2 (FUN_00458FD8). Between t 0.15 and 0.35 it loads the named Flash file once (FUN_003206C0, +0x38) and
  sets the records; from 0.75 the movie is shown again (+9 = 1, FUN_003211B8), before that hidden (+9 = 0). Past
  the last key +0x48 / +0x38 clear and FUN_00322E80 places the camera at the points.
- The eased move (FUN_00322618 with +0x49): eye and look-at from the start values to +0x65C / +0x650 by
  (1 − cos πt) / 2, t = (now − start) / DAT_00617990; past 0.7 FUN_003206C0 loads a named Flash file (if any);
  past 1 the camera is placed at the points and +0x49 clears.
- FUN_00322210 sets the record's quad and colour (above). With no path at +0x680[+0x6B0] the camera is placed
  (FUN_00322E80) each frame.
- Per frame (FUN_00322F88, from the front end's world update FUN_001A32B0 with DAT_00617980): the first time
  FUN_00321AD8 (else FUN_00345198), the movie's FUN_00320AE8(−1, .., 1, 1), background 5 picks a label by the top
  screen (0x29 or not), the camera's +0x34 is kept at +0x668 and FUN_00322618 runs.
- Entry FUN_001A5B08 (app state 7; loading.md "Game states and the front end's entry"): states 3..8 (the race,
  the garage, the movie, the race editor) go; states 1 and 2 are unloaded when the session (DAT_00619B10) and the
  set-up (DAT_00619B14) differ in +0x10A / +0x10B / +0x10C, in whether +0x0C / +0x10 are 0, or the session's +0x108
  is set; every state when the city, time or weather (+0 / +4 / +8) differ; then the set-up is copied into the
  session (FUN_004B6DB0), the session's +0x10B = 1, +0x108 = 0, +0x10C = 1, +0x54 = 0; its loading screen is
  `transition` (type 5) when state 2 is still loaded, else `loading_generic` (type 3; type 4, legal, after the
  intro); states 0..2 load when not loaded, then state 8 (the front end); then FUN_001A9400 on state 0 and
  FUN_001A3AA8. Offline the option bytes always match (DAT_00619D70..74 are constant 1), so the front end keeps
  the city and shows `transition` unless the city, time or weather changed.
- The lens of the camera +0x70 (vtable 0x6360D0), read at the title on PCSX2 (2026-12-20): FOV +0x88 65, near +0x8C
  **0.1** (the root constructor's is 0.5), far +0x90 600.
- The clock's 0.033 is per front-end frame, two vblanks at the disc's 50 Hz (DAT_0061C4A8). On PCSX2 the title's path
  stepped every 40 ms and took 3.68 s, not the 3.0 s of `City Transitions`.
- DAT_00617990 is shared: the last path or move started sets it. The traffic's view and restart belong to key
  +0x6AC = 0.
- While a path plays, +0x4A is 1 (FUN_00322E80 clears it) and MenuSimple's events (FUN_003802C0), MenuArcade's
  (FUN_0033D2D0) and MenuCareer's (FUN_003491C0) drop cross, triangle, left and right. The lists' up and down, the title
  (FUN_00363060), the save select (FUN_0037F380) and the message box still answer.
- `Color`: FUN_00346AD8 sets the Reg Color (+0x3E0) of the controller config, results, pause menu and memory card lists
  and the keyboard's characters (+0x8A0), and Cursor (0.9, 0.9, 0.9, 0.75); FUN_00365598 does the same for the message
  box, text included. Every shipped record is (0.8, 0.5, 0.12, 1), so only the message box and the controller list
  (0.5, 0.3, 0, 1 in their tunes) look different from their tunes.
- `Turbo Color` (DAT_006C2E60) is written by the constructor and the tune and never read; the paths' blur is
  FUN_003225A0.
- The Flash file loaded at path t 0.15..0.35 cannot be seen: the movie stays hidden until 0.75.
- Sound: the city's `Ambient_*` bank loads with state 1 (FUN_001BDB10) and stays. FUN_001A32B0 adds one sound view at
  the camera with speed 0 (FUN_002169A0), so the traffic is heard from the menu's camera.
- Ported 2026-12-20 (GU-164): all of the above except the network screens (M-04). The title's lens, path length and
  end position were read live; the other screens' points come from the tunes and the code above.
- Ported 2026-12-15 (`fecam.rs`, `App::update_fe_camera`, `App::draw_title`): the front end draws the loaded city
  from the wrapper's camera, then the menus; the first screen's path (FUN_00344CD8), FUN_00339A00's paths,
  and FUN_00339628's eased moves for the screens the port maps (save select,
  title, main menu, MenuGeneral, MenuArcade / MenuCustom / MenuCustomRaceType, MenuCareer / MenuStatsDisplay).
  Checked through the control channel (Atlanta, no save): the save select shows the city behind it, Continue
  Without Saving plays `a_stom` to the main menu's points, Arcade plays `a_mtoa`, MenuCustom eases.
- **The menus are on a building** (ported 2026-12-20, `mc3_render::panel`, `App::draw_title`). The movie and the menu
  list are drawn into a 512 × 512 picture cleared to black (the 512 × 448 frame fills it, FUN_00203EB8), and the
  picture onto the record's quad in the world (FUN_00203F78): blend 0x18068 (Cs + Cd), depth test always, the outer
  1 % of the picture left out (DAT_006156E8). It shows only while the movie's +9 is set, so not before 0.75 of a path.
  The mouse is projected back onto the quad (`panel::point_at`, port-only).
- **The city lives behind the menus** (ported 2026-12-20, `App::update_fe_city`). The world update FUN_001A32B0 runs
  the signals, traffic, trains, props and pedestrians, but not the player update FUN_00511FC0. So the traffic's view 0
  stays where a path's first frame put it (0x322618: FUN_00502D98 with the destination eye and no look-ahead). That
  frame also caps the roads at 4 % (FUN_0021DD58(4)), sets the pedestrians to FUN_004B9918(3) and starts both again
  (FUN_00219D38, FUN_0045E7C8). FUN_001BE628 had set every road to FUN_004B9820(3). The screens set the views' radii
  when activated (FUN_00502D78; `fecam::traffic_radii`), by city:

  | Screen | San Diego | Atlanta | Tokyo | Detroit |
  |---|---|---|---|---|
  | title 0x29 (0x3631A0) | 85 / 245 / 320 | 75 / 125 / 160 | 120 / 149 / 195 | 50 / 99 / 105 |
  | main menu 0x14 (0x353CE4) | 105 / 155 / 170 | 125 / 175 / 210 | 55 / 85 / 170 | 114 / 155 / 160 |
  | MenuArcade 0x19 (0x33CE08) | 145 / 175 / 210 | 125 / 175 / 310 | 55 / 105 / 120 | 55 / 105 / 120 |
  | MenuCareer 0x1C (0x348F60) | 45 / 95 / 100 | 135 / 175 / 210 | 50 / 99 / 105 | 50 / 99 / 105 |
  | MenuGeneral 7 (0x35058C) | 125 / 175 / 210 | 125 / 175 / 210 | 91 / 135 / 140 | 91 / 135 / 140 |
- The first city is San Diego at midnight, clear (the session DAT_00619B10 read live at the title: city 0, time 1,
  weather 0).
- The entry's loads are ported 2026-12-15 (`App::front_end_load`, loading.md "Game states and the front end's
  entry"): after Go to Menus the race's cars are gone and the city is kept behind `transition`.

## Career map (navsys; U-04, traced 2026-12-15)

The career's map screen is not a front-end menu: it is the HUD manager's career element (+0x20, built only in
career, DAT_00619B00 = 2), `CareerHudScreen` (constructor FUN_0026D5B0 at 0x271200, vtable 0x6255A8, on the screen
base FUN_0037F5A8; destructor FUN_0026DAD0; set-up FUN_0026E3A0; update vt+0x24 FUN_0026DCD0; tune vt+0x88
FUN_0026F458; activation / deactivation FUN_0026E6D0 / FUN_0026E668). It drives the `navsys` Flash movie over the
career map element.

- **Members.** +0x120..+0x12C four selection lists (FUN_002A33F0(i), 0x1BC bytes, one per city 0..3; FUN_002A4120
  gives the selected record); +0x130 the career map (FUN_00288C78, 0x450 bytes, on the global map FUN_00287ED0,
  vtable 0x625E18; texture `hud_map_locked` for a locked city); +0x13C a text helper (FUN_0026D2E8: the selected
  record's name, description and image); +0x140 the `navTitlePS2` layout (FUN_002A15D0; the set-up loads
  `navTitlePS2_<lang>`, `tune/navtitleps2_<lang>.txt`); +0x210 the navsys movie wrapper (FUN_0028EB08, 0xD8 bytes
  on FUN_00320458, vtable 0x6264A0); +0x214 the `behindFlash` quad (FUN_00276318: centred, the screen's width ×
  300, texture `Navsys_bg`, uv −10..10); +0x218 / +0x21C / +0x220 the `raceDesc`, `movieDesc` and `tutFlagImage`
  images (FUN_00277F58 at (200, 50) from the right edge; `tutFlagImage` takes `hud_tutorial_small` outside a
  race); +0x224 the front end's pause screen; +0x228 the mode (1 cruise, 0 race, 2 closed); +0x22C a close
  countdown (−1 off); +0x230 / +0x234 the target kept on opening (location index, or a name of up to 0x32
  characters); +0x268 the shown city (DAT_00619B10 +0 at the set-up; 5 none); +0x270 the selected record's class;
  +0x274 "closed by a choice"; +0x276 the controller-lost message; +0x277 the follow prompt; +0x284 the movie list
  (FUN_0029B0A8, `tune/ps2Movies.txt` under `tune`), +0x288 / +0x28C / +0x290 the playable movies' indices, their
  count and the selected one; +0x294 the prompt box shown.
- **Opening** (Select, pad bit 0x100, in the player's input FUN_00513B58): offline, in career, not paused, with the
  race state DAT_00619DF4 +4 = 4, the app not in state 3 (replay), the pause screen's +0x44 bit 0 clear, its +0xE0
  and +0xD8 both 1 and DAT_0061442C clear: the pause screen's +0x220 = 0, then FUN_00345730 (the front end
  DAT_00617ADC): the game is paused (DAT_00619958 vt+0xC(1), the pause screen's +0x21B = 0) and, the map being
  closed (+4), for the HUD's +0x20 FUN_0026ED40(map, 1) and FUN_0026EFA8(map, 1) (the career map element's +0xB0).
  Outside career FUN_00345730 does the same but no map opens (the global map +0x1C has no opening here).
- **FUN_0026ED40(open).** Opening (the career map element's +0x28 clear): the HUD's sound FUN_00207068, +0x274 = 0,
  +0x22C = −1, the movie loaded and shown (FUN_0028EE80: FUN_003206C0, FUN_00320C10(1), FUN_003211B8(1), every
  variable sent, +0xD5 = 0). In a cruise (race type 0..2, FUN_00272F40 false): mode 1, then FUN_0026F0C8 when a
  hookman is chased (FUN_003E97A0, the follow prompt) else FUN_0026F000, and the movie `navsys_t` for the shown
  city 3 (Tokyo), else `navsys` (FUN_0028EC60(movie, mask 1, name)); in a race: mode 0, FUN_0026F108 (money,
  profile, the race type's name `FUN_0033EBD0` or `Tournament` as the race description) and `navsys_inrace` (mask
  2). Then FUN_002704B0 (the legend colours) and the pause screen pushed to 0x31 (FUN_00339D58) and activated
  (vt+0x6C(1)). Closing: the HUD's sound FUN_00207108, +0x277 = 0, mode 2, the movie's variables reset and the
  movie hidden (FUN_0028EEC8: ShowRace 1, the others 0, +0x6C = 4, FUN_00320548, +0xD5 = 1), the pause (FUN_0033B2A8)
  and its screen deactivated; the shown city back to the session's; unless +0x274 the kept target is restored
  (FUN_00289B00 by index or FUN_00289B60 by name). Both end with the map element's vt+0x40(open) and the pause
  screen's vt+0x6C(open).
- **Closing** (FUN_003457E0): Select again while paused and the controller-lost message is off and the HUD has its
  +0x20 (FUN_00513B58), or a choice (FUN_00270348). In career with the element: FUN_0026ED40(map, 0) and
  FUN_0026EFA8(map, 0); otherwise the global map (+0x1C) vt+0x40(0) and its +0xB0 = 0. Then the pause ends
  (DAT_00619958 vt+0xC(2)) and +4 = 0.
- **The movie wrapper** (FUN_0028EB08): +0xBC the mask (1 `navsys` / `navsys_t`, 2 `navsys_inrace`); +0xC0 / +0xC4
  `navFlash.scale` (1.25, 1.0714285) and +0xC8 / +0xCC `navFlash.offset` (4.5, −0.5) (tune vt FUN_00290430), which
  turn a map position into the movie's `selectionX` / `selectionY` (FUN_0028F1B8: (int)(x · scale + offset);
  the race prompt box uses (1500, 320)). The 67 variables are the table DAT_006BDEA8 (0x18 bytes each: +4 kind, +8
  mask, +0xC name; filled by FUN_00291148): kind 0 an int written (FUN_003207F8) and read back (FUN_00320A38), 1 a
  number (FUN_00320820), 2 a string (FUN_00320918, sent only through FUN_0028F0D0), 3 a colour int. A variable is
  sent only when its mask meets +0xBC.

  | # | name | kind | mask | | # | name | kind | mask |
  |---|---|---|---|---|---|---|---|---|
  | 0 | ShowRace | 0 | 1 | | 34 | txtRaceHookman | 2 | 1 |
  | 1 | SetAsTarget | 0 | 1 | | 35 | txtRaceType | 2 | 3 |
  | 2 | ViewMovie | 0 | 1 | | 36 | txtRaceDifficulty | 2 | 3 |
  | 3 | ExitNavsys | 0 | 3 | | 37 | txtRaceDescription | 2 | 3 |
  | 4 | selectionX | 0 | 1 | | 38 | txtPromptBoxYes | 2 | 1 |
  | 5 | selectionY | 0 | 1 | | 39 | txtPromptBoxNo | 2 | 1 |
  | 6 | txtPromptMovies | 2 | 1 | | 40 | BoxIsOnScreen | 0 | 1 |
  | 7 | txtPromptNavsys | 2 | 1 | | 41 | MiniBoxIsOnScreen | 0 | 1 |
  | 8 | txtPromptChangerace | 2 | 1 | | 42 | CityLocked | 0 | 1 |
  | 9 | txtPromptBack | 2 | 3 | | 43 | BoxLockedMessage | 0 | 1 |
  | 10 | txtPromptOk | 2 | 3 | | 44..48 | txtLegendChechpoint, …Next…, …NextNext…, …Lap…, …Final… | 2 | 2 |
  | 11 | txtPromptL1R1 | 2 | 1 | | 49 | nocontroller | 0 | 3 |
  | 12 | txtPromptSetastarget | 2 | 1 | | 50 | txt_nocontroller | 2 | 3 |
  | 13 | txtLegendYou | 2 | 3 | | 51 | txt_MovieType | 2 | 1 |
  | 14 | txtLegendRacers | 2 | 3 | | 52 | colorYou | 3 | 3 |
  | 15 | txtLegendMovers | 2 | 1 | | 53 | colorRacers | 3 | 3 |
  | 16 | txtLegendGarage | 2 | 1 | | 54..58 | colorChechpoint, colorNext…, colorNextNext…, colorLap…, colorFinal… | 3 | 2 |
  | 17 | txtLegendCityRacers | 2 | 1 | | 59 | ShowTriangle | 0 | 1 |
  | 18 | txtLegendCityRacers_T | 2 | 1 | | 60 | updatecolor | 0 | 3 |
  | 19 | txtLegendClubRaces | 2 | 1 | | 61 | txtMiniBoxLine1 | 2 | 1 |
  | 20 | txtLegendTournaments | 2 | 1 | | 62 | txtMiniBoxLine2 | 2 | 1 |
  | 21 | txtLegendTournamentsClass | 2 | 1 | | 63 | txtLegendPolice | 2 | 3 |
  | 22 | txtLegendTournamentsVehicle | 2 | 1 | | 64 | SwitchCityRaces | 0 | 1 |
  | 23 | txtLegendTournamentsUnavailable | 2 | 1 | | 65 | txt_progress | 2 | 1 |
  | 24 | txtCar_text | 2 | 3 | | 66 | txt_progressnumber | 0 | 1 |
  | 25 | txtMoney_text | 2 | 3 | | | | | |
  | 26 | txt_city | 2 | 3 | | | | | |
  | 27 | txtCash_text | 2 | 3 | | | | | |
  | 28 | txtProfile_name | 2 | 3 | | | | | |
  | 29 | txtRaceName | 2 | 3 | | | | | |
  | 30..33 | txtRacePrize, txtRacePrize2, txtRacePrize2Brand, txtRacePrizeTitle | 2 | 3 | | | | | |

- **Fixed texts** (FUN_002904A0, when the mask changes), string ids looked up in the table 0x6BE860: 6 `Play
  Tutorial?`, 7 `Nav System`, 8 `ChangeRace`, 9 `Back`, 10 `Enter`, 11 `ChangeCities`, 12 `Set race as
  destination?`, 13 `You`, 14 `Racers`, 15 `Movers`, 16 `NVGarage`, 17 `City_Races`, 18 `City_Races_Tokyo`, 19
  `Club_Races`, 20 `Tournament`, 21 `TournamentClassSpecific`, 22 `TournamentTypeSpecific`, 23
  `TournamentNotQualified`, 24 `Car:`, 25 `Cash:`, 33 `Prize:`, 38 `Yes`, 39 `No`, 44..48 `Checkpoint`,
  `NextCheckPoint`, `NextNextCheckPoint`, `LapCheckPoint`, `finalCheckPoint`, 50 `Controller_0_Disconnect`, 63
  `Cop`, 65 `ProgressTokyo`; 26..32, 34..37, 51, 61, 62 are emptied. Set at the opening: 26 `txt_city` the shown
  city's name (the city record DAT_00619D4C + city · 0x4C, +0, looked up; FUN_0026F7D0), 27 `txtCash_text` the
  money (FUN_003240B0 of the knowledge base +0xAC0, FUN_0026F738), 28 `txtProfile_name` the player's car config's
  profile name (set-up +0x120 + 0xF5; empty without one, FUN_0026F780).
- **The movie's step** (FUN_0028ECB8, each update while shown): for the first four frames (+0x6C) every variable is
  sent again (FUN_0028FF50) and `ShowRace` written; after that `ShowRace` is read into +0x70 (+0xD0 marks a change,
  +0xD1 suppresses one), then `ViewMovie` → +0x74, `SetAsTarget` → +0x78, `ExitNavsys` → +0x7C, `BoxIsOnScreen` →
  +0x88 (+0xD2 / +0xD3 mark a change with `ShowRace` 1 / 2, FUN_00290380 / FUN_00290390), `MiniBoxIsOnScreen` → +0x8C (+0xD4), and the
  movie is stepped (FUN_00320AE8(0.033, 1, 1)). The movie's own ActionScript reads the pad.
  The port passes 0.033 s per movie update. On close it keeps the hidden wrapper in `Game::hidden_navsys`
  for the same mask, preserving the four resends and race `ShowRace` 1. Replacing Game drops the wrapper.
  Opening still loads a new Flash player.
- **The update** (FUN_0026DCD0): the screen base's update; the map element's vt+0x38; while shown with no close
  countdown, the movie's step and FUN_0026DF08 (cruise) / FUN_0026DDE8 (race); with the countdown, each frame
  FUN_0050B088 on player 0's car and at −1 FUN_00270348(1) (the kept target restored, +0x274 = 1, closed by
  FUN_003457E0). Not shown with a movie chosen (DAT_00615BD8 ≠ −1): FUN_00270A08 (the map's FUN_0028A0F0, reopened
  by FUN_00345730, `ShowRace` 2, the movie list's position restored, FUN_002701C0).
- **FUN_0026DF08 (cruise).** The images' draws; the controller-lost message (+0x276 from the pause screen's +0x21E:
  FUN_0028F6D8 `Controller_<n>_Disconnect`, cleared by cross); then: `SetAsTarget` → the selected record becomes
  the target (FUN_00289B00 by its location index +0xA, or FUN_00289B60 by its name +0xC) and the map closes
  (FUN_00270348(0)); `ViewMovie` = 2 → FUN_002703C8 (the selected movie `%s` or `%s/%s` of the list entry set as the
  session's race name, FUN_004BE918, and the app events 8 and 0x10: the movie plays) and +0x22C = 2; `ExitNavsys`
  → +0x22C = 2; else FUN_0026F1A8 (the pause screen's input queries 6..9, FUN_00421258, and the pad's 4 / 8 bits:
  the cities cycle (+0x268 + 1 or + 2) mod 3, the selection steps through FUN_002A3F98 / FUN_002A3FC0, the movies
  through FUN_0026EC50 / FUN_0026ECC8) and the map's vt+0x38. A changed `BoxIsOnScreen` draws `raceDesc`, or
  `movieDesc` / `tutFlagImage`; `MiniBoxIsOnScreen` sets +0x275; a changed `ShowRace` (not 2): at 0 with the shown
  city locked (the map's vt+0xB0) the selection goes off the movie (1500, 320) and `CityLocked` = 1; with the follow
  prompt the prompt clears, the hookman target is dropped (FUN_003E9878), the selection refilled (FUN_002A3E90),
  `ShowTriangle` 1 and FUN_0026F660; then FUN_0026F8B8 (the selection's texts); on `ShowRace` 2 FUN_002701C0 (the
  movie panel). FUN_0026F7D0 (a city shown) does the same lock test: locked → off the movie and `CityLocked` 1,
  else `CityLocked` 0 and FUN_0026F8B8; then `txt_city`.
- **FUN_0026F8B8 (the selection).** For the selected record (FUN_00270910): the text helper's name and image, the
  `selectionX` / `selectionY` from its map position (record +0x28 / +0x2C), `txtRaceName` (+4); the race's type
  name (FUN_0033EBD0) or `Tournament` (record +0x30 = 0xD) as the description; the prompt box (+0x294): 3 `Change
  city to race?` (another city), 2 `Change car in garage?` (a class / group restricted race the car is not in), 1
  `Set race as destination?`, 4 `Set garage as destination?` (+0x30 = 0xE), 5 `Set movers as destination?` (0xF),
  7 / 8 `Continue Follow?` / `Continue meet me there?` (the follow prompt); the prize lines (`Prize:` and the
  reward); the type line `nv_cityRaceMiniBoxMsg` / `nv_tokyoRaceMiniBoxMsg` (+0x30 = 10 / 11), `nv_%s` /
  `nv_cc_%s` / `nv_cc_group_%s` of the class (0x619A40) or group (0x619A70) names joined by `%s / %s` in
  `txtMiniBoxLine1` / `Line2`.
- **Drawing (FUN_0026E7E0).** The normal path draws the behindFlash quad (0x26E9D8), the career
  map (vt+0x30 at 0x26EA14), the movie (0x26EA1C), any panel images and the title (0x26EB44).
  The controller-lost branch skips the map. FUN_0026F458 registers the quad. The in-game English
  `careerhud.ui` replaces its defaults with centre (256,230), size (512,340), UVs -10 to 10.
  FUN_002A3238 starts the localized title at the screen origin, full size, white. FUN_0029DE90
  composes parent-relative position and size and multiplies RGBA down the item tree. The four
  renderable children each have their own texture and UVs.
- **City viewport.** FUN_00289DE8 supplies the ps2map prefix. FUN_00289030 registers each city's
  scale, posX/Y and opacity in the 0x30-byte records at +0xD0, with san_diego for city zero.
  FUN_00289848 installs those values around FUN_002885F8. FUN_00287FE8 sets a square viewport.
  FUN_0028A028 and FUN_00282470 use the city bounds in hud.md. Increasing world X goes right,
  increasing Z goes down, so the top edge samples V=1 (FUN_0027D3F8). The global checkpoint
  pass (FUN_0027FED0, a3=1, 0x280144..0x280228) adds unpassed ordered checkpoints before the
  highlighted pair. Rivals and the player's triangle follow using the global map's zoom values.
- **2026-12-16 (GU-166).** `navsys_draw.rs` and `navsys_layout.rs` load the current city's map,
  background and localized title. `Hud::career_icons` shares the race data with the local HUD.
- **2026-12-17 (GU-166, U-04, G-01).** A running career cruise without a race clock has implicit
  state 4. Select pauses it. `nav_events.rs` uses the same offers as cruise beacons, live hookman
  positions, tournament markers and the map tune's garagePos and moverPos. The D-pad steps through
  each city's list. L1/R1 cycle the three mainland cities. Tokyo stays separate. Locked cities use `hud_map_<city>_locked` and
  `hud_map_locked` at the tune's lockOffset. Neither preview accepts a destination.
- `nav_menu.rs` projects the selected point into Flash coordinates. The panel updates both the live
  strings and the wrapper's resend buffers. The shipped navsys movie needs BoxLockedMessage zero
  for local destinations. Cross, Up, Cross sets SetAsTarget. With the lock flag set the same inputs
  dismiss the panel. The map closes on acceptance. Reopening matches the open race UID, or kind and
  position for static destinations. The cruise tracks a moving rival and drops a vanished rival,
  closed offer or target on entering the pick clock. Existing follow guidance takes precedence.
- **2026-12-18 (GU-166).** FUN_0026F0C8 opens directly on the active UID with ShowTriangle
  cleared. FUN_00290248 forces ShowRace 1 and suppresses the initial change. The original movie's
  Up then Cross sets SetAsTarget and resumes the existing challenge. Cross on No returns ShowRace
  to zero. FUN_0026DF08 then drops the challenge and rebuilds the current selection. FUN_003E9878
  resets active drivers via FUN_003FE4D0 and clears the followed, raced and arrival fields. The PC
  also removes obsolete challenge messages on cancellation to prevent a previous rival's name
  appearing during a new challenge. This does not run the player's loss reset.
  Native check with a disposable profile: declined Vanessa and selected Carlos without reloading.
  Confirmed both PCH Sprint and Freeway Haul on separate runs.
- Interim details include the checkpoint sprite on the local map, event glyphs and lock placement. Controller
  loss, sound parity and live PCSX2 comparison remain open.
- **The lists (traced and ported 2026-12-20, `nav_events::collect`).** FUN_002A3E90 fills a city's list on each opening:
  - The map locations of that city (FUN_002A3630, from the HUD's six vectors): kind 4 a running tournament (type
    0xD), 5 the movers (0xF), 6 a garage (0xE). FUN_00289308 names them (`GARAGE_SD`, `MOVERS_SD`, … with `_DESC`);
    FUN_00288EA0 always adds the four garages, San Diego's and Atlanta's movers once Atlanta's `C` rule passes
    (FUN_004D42E8(1)) and Detroit's once its own does.
  - The open races (FUN_002A3830). One without a club: a hookman's shows at his car (type 9; FUN_00270F68), in another
    city at the race's start; with no car out, or while another challenge runs and he idles, it is a city race
    (type 10, or 11 in Tokyo before `TokyoRacesComplete`) at its start. A club race of the driven car's class always
    shows (type = the class). The other classes whose side quest is unlocked (FUN_004D4310) come after, in turns
    (the first race of each class, then the second, …), each only when no record stands within 25 m (+0x20 = 625,
    FUN_002A4368).
  - The list is sorted by world x, then z (FUN_002A4060 / FUN_002A3FE8). It opens on the city's garage
    (FUN_0026F660; Tokyo's on its first record) or the kept target (FUN_0026F4E0).
- **The panel (FUN_0026F8B8, ported 2026-12-20, `Navsys::event_panel`).** `txtRaceName` the `CM_` name,
  `txtRaceHookman` the hookman, `txtRaceType` the race type, `txtRaceDifficulty` always empty (FUN_0026D4E0),
  `txtRaceDescription` (FUN_00270700) `<hookman>_desc_<races beaten>`, `sidequest_<class>_desc_<beaten>` or
  `filler_race_desc_<uid % 5>` (`tokyo_race_desc_…`), a location's its own. The prize line is dropped below 0, and at 0
  without a reward; the two rewards go to `txtRacePrize2` / `…Brand`. The mini box: a city race `nv_cityRaceMiniBoxMsg`
  over `name / prize`; a hookman his name over the same; a club `nv_<class>` over `prize / nv_cc_<class>`; a tournament
  its short name over `prize / ` its class, group (`nv_cc_group_<g>`) or reward; a location its name alone.
- **The map icons (traced and ported 2026-12-20, `Hud::nav_events`).** FUN_002885F8 on the career map element
  (vtable 0x625E18) draws the open races (FUN_00280648, kb order), then the locations (FUN_0027D768: tournaments,
  then garages and movers) and the destination last (FUN_002813A8 via FUN_00289F60). City races are checkpoint
  circles at FillerScale on RegularHeightBkgColor; a race with a hookman is his triangle (FUN_0027FCA0 / FUN_0027FE20:
  outline × RacerIconBkgZoomMultiplier, then CruisingHookColor at CruisingHookScale) on his car, or before he is out
  at the start turned by (x − z / 2) degrees (FUN_00280600); Tokyo's races before `TokyoRacesComplete` are
  `icon_diamond`, club races `icon_star` (the car's class in its class colour, others `nonCurrentSQ`) at
  SideQuestZoom; tournaments `icon_trophy` (a class restriction in `TournTypeRest…`, a group one in
  `TournClassRest…`, `…WrongCar` unless both the car's group and class pass), garages `icon_garage`, movers
  `icon_warehouse` (FUN_0027D100 loads the five; FUN_00283A98 draws a world-aligned square of half size 1.5 · scale).
  Only the destination (DAT_00615C1C for an open race, the kb's target name for a location, FUN_0028AAA8) pulses:
  colour and size go from the plain to the `…Selected` / `…Max` values by sin(t · ActiveCheckpointBlinkSpeedModifier)
  · 0.5 + 0.5 (FUN_0028A190 / FUN_0028A200). The cursor itself is only the movie's box. Inferred: garages before
  movers (categories 4 and 5 hold one of each); a hookman idling while another challenge runs is not
  drawn (FUN_003FE6B8; ported, `nav_events.rs`).
- **Sounds (traced 2026-12-20).** The element's three sound objects (FUN_0026D4E0 at 0x26D76C: FUN_00449AF8 on the
  `common.txt` entries DAT_006B50C0 +0xC0 `SelectLeft` → +0x278, +0xC8 `SelectRight` → +0x27C, +0xB0
  `ScreenDisappear` → +0x280, all bound to the manager's +0x38, group 10 `Pause`) are stopped (vt+0x20) and started
  (vt+0x10): the previous / next record (FUN_0026EB70 / FUN_0026EBE0) and clip (FUN_0026EC50 / FUN_0026ECC8) play
  left / right, L1 (city + 2) left and R1 (city + 1) right (FUN_0026F1A8), and closing without a choice (+0x274
  clear, 0x26EF34) plays `UI_SCREEN_DISAPPEAR` (`UI_NAV3_LEFT`, `UI_NAV4_RIGHT`, `UI_SCREEN_DISAPPEAR` in the race's
  `Hud_MC3` bank). Ported (`NavsysScreen::sounds`). Opening also calls FUN_00207068 on the sound manager
  (DAT_00619318): the second stream channel's player (+0x0C → +0x14) is paused (vt+0x18 FUN_0044A578, state 3) and
  every other live voice (list DAT_00619328) but the two stream players is stopped (vt+0x20 FUN_0044A4D8); closing
  (FUN_00207108) resumes that player (vt+0x1C FUN_0044A5E0). Decompiled 2026-12-20: all of it runs only when the
  manager's byte +4 is set, which is always: the boot FUN_001A12D0 builds the manager with FUN_00205E50(1), and
  FUN_00447C48 stores that 1 at +4 and starts the sound system. The voices live on the list DAT_00619328, linked
  through +0x38. The two kept players belong to the manager's stream slots +0x08 and +0x0C. Both are built empty
  (FUN_00207140 / FUN_00207248 → FUN_00205538(−1)), and FUN_00205740 picks the slot by channel: 0 and 2 go to +0x08
  (the music: FUN_001AD2A0 and the song pickers FUN_001AD7B8 / FUN_001AD8E8 use 0), 1 to +0x0C (the one-off streams:
  the garage drive-out FUN_00332090 and FUN_003ED2A8 use 1). FUN_00205A78 finds a slot by the same rule. So opening
  the map keeps the music (or walla) playing, pauses the channel 1 stream (the speech lines, `Speech::current`) and
  stops every other live voice. Ported 2026-12-20: `GameAudio::map_open` / `map_close` (`Audio::stop_all_except`,
  `pause`, `resume`), called by `App::navsys_open` and the close. The map pauses the game (FUN_00345730's request 1 →
  FUN_001A73D0), which holds every voice outside group 10 `Pause` and lets none start (audio.md "The pause"): the
  kept music and the stopped loops are silent until the close, and the loops' owners start theirs again after it.
  Ported with the pause (`GameAudio::set_paused`).
- **Opening on an announced race (traced and ported 2026-12-20).** FUN_0026F5C8 (from FUN_0026F000) shows the
  indicator's city (`hudIndicator` +0x8C; 5 the shown one) and selects the record whose name (+0) matches the
  indicator's +0x88 (FUN_002A4210, FUN_00435F40) when +0x88 is set. FUN_0027AAF0(indicator, args) sets +0x84 = args
  +0, +0x8C = args +4 and copies the string at args +8 to +0x88 only when +0x84 ≠ 0; the indicator's update
  (FUN_0027AF50) leaves the held state 3 only when +0x84 ≠ 0 (then +0x84 = 0), and clears +0x88 at the end of the
  way out. The race announcement (FUN_003E6980) passes the race object +0x13B4: +0x13B8 the race's city, +0x13BC the
  `CM_<race>` text of a hookman's race; the tournament (FUN_004A7B60) its task +0x104 (+0x108 the city, +0x10C the
  name). Resolved 2026-12-20 from the exe: the career cruise's race is the find_hook class (FUN_003E5398, 0x1490
  bytes), whose constructor calls FUN_0027B3D0(+0x13B4, 1) (0x3E54DC: +0x13B4 = 1, +0x13B8 = 5, +0x13BC = ""), and
  FUN_003E6980 fills +0x13B8 with the race's city and +0x13BC with the race's `CM_<race>` text (format 0x660D06 through
  the string table; for an announcement without a race, `CC_new_race_available` and the word as built). The tournament
  task's +0x104 is set to 2 the same way (FUN_004A7008, 0x4A70BC). The single-byte stores found before belong to the
  flag-race class (FUN_003E0988, 0x1400 bytes), whose set-up FUN_003E0C90 zeroes +0x13B4..+0x13B9. So the word is
  never 0 here: the prompt leaves its hold after `timeLimit` (as the port draws it), and +0x88 stays set from the
  prompt's start (FUN_0027AAF0) to the end of its way out (FUN_0027AF50 state 4).
  On every opening FUN_0026F4E0 / FUN_0026F660 first try FUN_0026F5C8: while +0x88 is set, the shown city becomes the
  indicator's +0x8C (unless 5) and the list record whose name +0 equals +0x88 (FUN_002A4210 → FUN_00435F40) is
  selected; on a match FUN_0027AE58 frees +0x88 and FUN_0027ABC0 takes the prompt down at once (+0xE0 = 0, state 1,
  +0x84 = 0), and the kept target and the garage default are skipped for that city. The port's race records carry the
  same `CM_<race>` text as their name. Ported: `Game::map_targets` (each announcement's city and record name, the
  tournament's from `NameShort`), `Hud::map_prompt_holder` (the latest started announcement while `prompt_state` is
  not at rest), `Menu::select_announced`, and `App::navsys_open` showing that city (the movie chosen by it, as the
  game chooses it after the set-up) and dropping the taken announcements from the prompt. On a match in another city
  FUN_0026F4E0's loop puts every other city of 0..2 on FUN_00289CD0's record, the city's garage (the career map's
  records 0..3, named by FUN_00289308: `sd_garage`, `atl_garage`, `det_garage`, `tok_garage`), so the session's city
  leaves its kept target; ported in `Menu::select_announced`.
- **The picture** is +0x270, an index into `raceinfotextures.txt`: the record's type (0..6 the clubs, 10, 11, 13, 14,
  15), a class tournament's class, or for a hookman the texture `hookmanImageMap.txt` gives (FUN_0028D7B8).
- **The question** +0x294: 3 `Change city to race?` (another city) and 2 `Change car in garage?` (the class differs,
  or without a class the group) are notices: `OK` alone and `BoxLockedMessage` 1 (FUN_00290D80), so the movie never
  sets `SetAsTarget` and no destination is made. The port's earlier routing through the movers and the garage was an
  invention and is gone (2026-12-20).
- Circle opens the clip list. Left and Right cycle entries. Cross opens Play, default No. Up and
  Cross play the clip. See movies.md. The PC retains the paused map during playback. The selected
  index and screen survive a skip. Career completion and Tokyo completion use separate percentage
  fields. The exact rounding of the integer readout needs reference comparison.
- FUN_0026E7E0 draws panel art over Flash, with the centre, size and tint in careerhud.ui: `raceDesc` with a record's
  box (`ShowRace` 1), `movieDesc` and over it `tutFlagImage` with a clip's (`ShowRace` 2). There is no per-clip test:
  the flag image's texture is `hud_tutorial_small` (set on opening in a cruise, 0x26E59C; 34 × 34 at (170, 89), the
  title strip's icon) and both restart their 0.5 s effect when the clip box changes (FUN_00290428, 0x26E198). Ported
  2026-12-20 (`panel_images`), the fade 2026-12-22: the effect FUN_00277CA0 raises the alpha from 0 to 1 over the 0.5 s
  (`NavsysScreen::panel_alpha`). Not compared as images.
- PC: no controller-lost message (+0x276, `nocontroller` / `txt_nocontroller` from the pause screen's +0x21E,
  FUN_0028F6D8 `Controller_<n>_Disconnect`), as the port has no controller-lost pause (GU-150): the keyboard always
  plays.
- Hidden PAL check on a copy of a campaign save. See
  `python -B tools/nav_smoke.py <profile.json>` for the required starting conditions. The check
  uses input through the map, lists the city's records and drives into the garage. The control state's
  `navigation` object exposes the current city, open map panel and active destination.
- Ported 2026-12-15 (`navsys.rs`, `App::navsys_open` / `navsys_update`, GU-166): Select in a career cruise or race
  opens the movie over the paused game with the fixed and opening texts and the legend colours (FUN_002704B0,
  FUN_0028EFE8; in a race FUN_002705A0's next two checkpoints), steps it with pad 0's keys, and closes on
  `ExitNavsys` (two frames later) or Select. See the drawing update above for the remaining work.

The `ds_` / `ms_` / `ps_` / `vs_<car>` packs named by U-04 are not car-select cards: they are the garage's
installation movies. FUN_00335140 (the garage update), when the garage movie (+0x18) sets `gotoinstallation` = 1 on
menu 0x56 (+0x1B0) with no camera move, idle tour or save message, keeps the shown level (+0x490 → +0x780) and
names `vs_<car>.swf` for sub-menu (+0x1B4) 0x59, `ps_` for 0x5A, `ms_` for 0x5B and `ds_` for 0x6F (the car name at
+0x7D0, FUN_00320698), loads it (FUN_00320548) and writes `gotoinstallation` 0 back.

## Menu lists: scroll arrows and held buttons (2026-12-22)

**Scroll arrows** (GU-196). Every menu list owns two 32 × 32 images, `ui_arrowup` and `ui_arrowdown` (FUN_005864B0). On the
active list (+0x3C0 cleared by FUN_00587A80) FUN_0058AB58 shows the first while rows are hidden above and the second while
rows are hidden below, at the list's position plus the tune's `UpArrowXOffset` / `YOffset` and `DownArrowXOffset` /
`YOffset` (0 when absent). Hiding waits 0.1 s (FUN_0058B5B0); the draw FUN_0058B750 does not use that value as an alpha.
Ported as `PauseMenu::arrows`, without the 0.1 s wait; seen on the controller settings' list.

**Held buttons** (GU-188). FUN_004209E0 sets a first repeat after 0.5 s, further ones every 0.15 s and a stick threshold of
0.7; FUN_00421408 decides a button's repeat and FUN_00421798 turns the left stick into the four directions. The repeat flag
(DAT_007142E0) is 1 for all twelve buttons and nothing found clears it. Ported as `input::MenuRepeat` for the front end,
the career map and the pause menu.

Measured on PCSX2 (2026-12-22, a San Diego race paused, the readers read over PINE): repeats 0.52 s after the press and
then every 0.16 s, the settings rounded up to frames; the stick byte 255 repeats like the button and 214 does nothing.
A button held while the pause menu opens: the list has its own reader, which takes up / down as pressed at once and
repeats after 0.5 s; the menu's reader was reset (FUN_004210F0 stamps every button as down since then), so cross picks
Continue Race 0.52 s after opening. Ported; the career map takes the same rule by inference (its reader is reset by the
same function). PC only: a keyboard key held while a menu opens waits for its release, as the accelerator key is also up.

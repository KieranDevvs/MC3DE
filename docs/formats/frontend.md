# Front-end menus (U-01, G-09; traced 2026-12-06, in progress)

The menus are game code drawing over Flash backgrounds: each screen is a menu class (base FUN_00581110 / FUN_005810F0
for the per-frame update, events through vt+0x10) that lays out its text from a `.ui` tune and drives a Flash movie
through `_global` variables (docs/formats/flash.md). The `.ui` files (`tune/ui/<lang>/*.ui`, `tune/ui/ingame/<lang>/*.ui`;
1,116) are ordinary tunes of layout values only, e.g. `menupause.ui`: `ScreenX` 210, `ScreenY` 130, `TextZoom` 0.72,
`RowHeight` 23, the keyboard positions, and per-city camera look-at / target points; `racepausemenu.ui`: the
`MenuHeading` text colour, shadow, motion blur and slide-in / slide-out timings.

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
- Pause toggling (FUN_0033B2A8, MenuPause event −0x3FFFF447): the pause manager DAT_00619958 goes to state 2 when
  its +9 is set, else to 4 when +8 is (vt+0x0C), then FUN_0033B390. The confirm screen (state 6) answers with
  FUN_0033BA88 (no: back) / FUN_0033BAF0 (yes: runs the pending action +0xFC — 1..3 save / quit, 5 restart, 6 / 7
  …, 0x14 / 0x15 the lobby / replay, 0x24 / 0x25 / 0x26 …).

Open: the list class FUN_0033F550 (layout, highlight, colours), the action records' dispatch (FUN_0042A618 /
FUN_0042A5E0 bind a handler and an action code), who sets the race-flags bytes (DAT_00617ADC +0x98), the event
codes' pad mapping, the text draw from the `.ui` layout, and the `_global` values the game sets for `pause.swf`.

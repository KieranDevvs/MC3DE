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

Open: the list class FUN_0033F550 and its items (labels, string ids, sliders), the event codes' pad mapping, the
pause actions (FUN_0033BA88 / FUN_0033BAF0 / FUN_0033B2A8: resume, restart, quit, options), the text draw from the
`.ui` layout, and the `_global` values the game sets for `pause.swf`.

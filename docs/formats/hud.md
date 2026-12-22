# HUD (`tune/hud/dynamic/*`, `texture/hud_*.tex`)

## Frame and placement

- The game renders to a **512x448** frame: Game_Main calls FUN_004B6AB0, which sets the display mode
  `DAT_00619DFC = 2` (FUN_004BF408), and FUN_004BF418 maps mode 0/1/2 to 640x480 / 640x448 / 512x448 (frame size
  in `DAT_0070E510/514`). HUD coordinates and sizes are pixels of that frame.
- `tune/hud/dynamic_hires` is used instead of `tune/hud/dynamic` when the frame is larger than 1024x768
  (FUN_00272C18); the PAL disc has no such folder.
- Each element's tune is `<name>_<players>_player_game-player_<n>.<class>` (FUN_00278FE8, `"%s_%d_player_game-
  player_%d"`), registering `PosX` (+0x20) and `PosY` (+0x24) (FUN_00279410).
- Position (FUN_00279378): anchor + (PosX, PosY). The anchor (FUN_00272880) is resolved inside the viewport's safe
  area, from the record `anchor.<name>..X/Y` in `hud_<players>_player_game-player_<n>.hudhud` (0x2719BC: players =
  DAT_00619B10 +0x50, n = the player's viewport slot, record +0x128 + i · 0x2C). The safe area is 1/20 of the frame
  in from the frame's edges and the frame's middle where the slot borders another view: one player the whole frame;
  two players stacked (slot 0 top half, 1 bottom); three or four in quarters (slots 0..3 left to right, top to
  bottom). The disc has anchor files for one and two players only (`hud_1_…_0`, `hud_2_…_0`, `hud_2_…_1`), though
  the element tunes exist for 3 and 4.
- Every element keeps the player count at +0x2C: its views tune is `<name>_views_<count>` (3 reads `_4`), and the
  nitro, slipstream and mirror constructors take the shared tune's `SinglePlayer.` block for a count of 1, else
  `MultiPlayer.` (0x28AD50, 0x28C254, 0x292B20). Ported: `hud::Slot`.

  ```
  FUN_00272D20(rec{frac, min, max}, lo, hi):
    span = hi - lo
    v = max(int(span * frac), min);  v = min(v, span - min)
    v = frac < 0.5 ? min(v, max) : max(v, span - max)
    return lo + v
  ```

## HUD manager and anchors

The HUD manager (constructor at 0x2710B0) allocates the elements into its fields and the setup sequence at
0x271A00..0x271C14 calls each element's vt+0x48 setup with its anchor index (a3). The index names a hudHud record
via the table at 0x615BE8: 0 speedometer, 1 localMap, 2 globalMap, 3 rearviewMirror, 4 leftStatsGrp,
5 rightStatsGrp, 6 chat, 7 notify, 8 origin, 9 careerMap.

| Manager field | Element (constructor) | Anchor |
|---|---|---|
| +0x28 | speedometer (FUN_00294278) | 0 |
| +0x2C | tachometer (FUN_002988D0, setup FUN_00298A78 called directly) | 0 |
| +0x18, +0x30, +0x60 | (FUN_00285FD0 / FUN_00299B80 / FUN_0028BB48) | 1 |
| +0x1C | (FUN_00287ED0) | 2 |
| +0x24 | (FUN_00292A60) | 3 |
| +0x48, +0x4C, +0x54, +0x5C, +0x64 | | 4 |
| +0x58 | | 5 |
| +0x20 / +0x38 / +0x68 / +0x70 | | 9 / 8 / 6 / 7 |

Every element by its constructor (the manager constructor FUN_002710B0, traced 2026-12-07): +0x0C / +0x10 the arrows
(FUN_0029BEC8), +0x14 FUN_0028A288 (the location list, 0x48 bytes), +0x18 local map, +0x1C global map (FUN_00287ED0),
+0x20 career map (only in career), +0x24 mirror, +0x28 speedometer, +0x2C tachometer, +0x30 ability bar, +0x34 gear,
+0x38 the indicator (FUN_0027A7D8, built only when the race type is not 0..2, FUN_00272F40), +0x3C damage meter
(FUN_00275068), +0x40 slipstream bar (FUN_0028C1B0), +0x44 nitro bar (FUN_0028ACB0), +0x48 timer (FUN_0028E020), +0x4C
clock (FUN_002742F8), +0x50 splash manager (FUN_002955D0), +0x54 rank (FUN_002919F0), +0x58 lap counter
(FUN_0027B3E8), +0x5C drop counter (FUN_002780D8), +0x60 the powerup element (FUN_0028BB48, vtable 0x626290, shared
tune `powerup` FUN_0028C0A8; G-10), +0x64 the flag element (FUN_002794A0, vtable 0x625B60, shared tune `flag`
FUN_00279A68; see "Flag element"), +0x68 chat (FUN_00272F68, network), +0x6C FUN_0028D270 (one byte, not
drawn), +0x70 the network notifications (FUN_0028B678, vtable 0x626238: draw FUN_0028B980 only in pause state 2 with
FUN_00346180, four icons `network_friendInvitation`, `network_gameinvitation`, `network_message`,
`network_clubinvitation` faded in / out over 20 frames by the flags DAT_0061497C..F that the network code
FUN_001E6434 sets; M-03).
- The indicator (`hudIndicator`, vtable 0x625CB0; tune `indicator_<n>_player_game-player_<slot>.hudindicator`
  FUN_0027B130: `sizeX/Y`, `ActivePosX/Y`, `ActiveSizeX/Y`, `transTimeLimit`, `startAlpha`, `endAlpha`, `timeLimit`,
  `delayLimit`, `timeMultiplier`, the `selectOn` image box) slides the texture `hud_messageOn_<name>` (FUN_0027A9F8,
  the name from FUN_002BDCB8) from its rest box (PosX −89) to the active box over `transTimeLimit`, holds it
  `timeLimit`, and slides it back (update FUN_0027AF50, states 1..4 on the race step; draw FUN_0027AE98). Its only
  starter FUN_0027AAF0 is a member-function pointer at 0x660D28 among the career challenge strings
  (`CC_new_race_available`, `CC_RaceToRaceStart_*`): a career message (X-13).
  Traced and ported 2026-12-20 (`hud::MapPrompt`; the image reads "Press Select", the career map's button): built
  only in career with a session type 0..2 (0x2712CC), anchor 8 `origin`, drawn after the splashes (0x272604).
  FUN_003E6BF8 hands the callback to splash 28, and the splash manager runs it when that splash first reaches the
  head of its channel (FUN_00296390, entry +8), so a queued announcement restarts the prompt as it comes up. The
  callers are the race announcements (FUN_003E6980) and the tournament's (FUN_004A7B60); the missed one-shot
  race's splash has no prompt. FUN_0027AAF0 zeroes the delay and hold clocks: from rest → state 1 (`delayLimit`
  0.2 s), 2 in (`transTimeLimit` 0.5 s), 3 held (`timeLimit` 5 s), 4 out; a start in state 4 goes back to 2 with
  the slide's clock at 1 − t. The box is the linear mix of the two (FUN_0027ADA8, FUN_0028A200), centred at its
  position, white, normal blend.

Per-frame draw (0x272478..0x27266C, each element's vt+0x30): after FUN_0052F678 and the +0x90 branch (FUN_0029C2D0
on +0x0C / +0x10), the damage meter +0x3C, then +0x24, then +0x40, +0x44, +0x48, +0x4C, +0x54, +0x58, +0x5C,
tachometer +0x2C, +0x30, gear +0x34, speedometer +0x28, +0x60, +0x64, local map +0x18, then +0x50 (FUN_00296390),
+0x38 (if set), +0x1C, and +0x68 / +0x70 (+0x68 only when FUN_004B7218).

## Flag element (hudFlag, manager +0x64, vtable 0x625B60; traced and ported 2026-12-14)

- Constructor FUN_002794A0 (0x70 bytes on the element base FUN_00278F48): the shared tune object DAT_00625B54
  (0x50 bytes, FUN_00279A68, `flag.hudflagshared`, fields FUN_00279B28: `RedColor` +0x30, `BlueColor` +0x40,
  `FlagTexData` +0x10 and `DetonatorTexData` +0x20 (Segment_Width / Height / X / Y; defaults 64, 64, 0, 0)) built
  by the first and counted (DAT_00625B58); +0x58 = 1 (`ScreenScale`, FUN_00279A18 with the base's PosX / PosY,
  FUN_00279410), +0x54 / +0x5C = 0.
- Setup FUN_002795C8 (from the manager setup at 0x271BE8, anchor 4 `leftStatsGrp`, tune
  `flag_<n>_player_game-player_<slot>`): the base setup FUN_00278FE8, the holder +0x54 = the player's vehicle +0x44,
  the texture +0x50 = `hud_turbo_nitrobars`; when found, the segment +0x60 = `DetonatorTexData`, or `FlagTexData`
  with a race (DAT_00618AE0 +4), and +0x29 = 1. Position +0x10 / +0x14 = anchor + PosX / PosY (FUN_00279378).
- vt+0x34 FUN_002795C0 clears the fade +0x5C; vt+0x3C FUN_00279670 the element colour +0x40 (bytes / 255: the HUD
  colour); vt+0x40 FUN_002790D0 the shown flag +0x28 (the HUD on / off pass at 0x272AE4).
- Draw FUN_00279738 (vt+0x30, after the powerup element +0x60 and before the local map): only while shown; the
  fade +0x5C moves by the race state's step (DAT_00619DB8 +0x10) up to 1 while the holder's +0x31 is set (capture
  the flag's carrier, tag's it car), else down to 0 (from above 0 only). With the fade above 0: the colour is the
  element colour, or with a team session (DAT_00619B10 +0x24) `RedColor` when the player is race +0x132C's carrier
  and `BlueColor` when +0x1330's, its alpha × the fade; z test 1, no z write, alpha test on, FUN_0052ECB8(0, 0x80);
  FUN_0052AFB0(x, y, x + (int)(ScreenScale · W), y + (int)(ScreenScale · H), u X, v Y + H, u X + W, v Y, colour
  packed with RGB halved). Ported as `hud::FlagHud` (with the team colours since 2026-12-14).

## Powerup icons (hudPowerup, vtable 0x626290)

Traced and ported 2026-12-22 (`hud::PowerupHud`, `PowerupFades`), checked against PCSX2 (GU-162).

- Constructor FUN_0028BB48: the shared tune DAT_00626284 (`powerup.hudpowerupshared`: `RegularColor` +0x10,
  `InvertedColor` +0x20). Setup FUN_0028BC80 from 0x271BC8, anchor 1 `localMap`: +0x34 = the player's holder. Instance
  tune (FUN_0028BFE8): PosX / PosY, `ScreenSize` +0x38, `ActivePosX` / `ActivePosY` +0x54 / +0x58, resolved to +0x4C / +0x50 by
  FUN_0028BF80. vt+0x34 FUN_0028BC68 clears the fades.
- Draw FUN_0028BCD8 (only while shown, +0x28), by the race state's step DAT_00619DB8 +0x10: the held type (holder +0x3C) fades in
  on +0x3C up to 1, and with none out as the last type +0x44; the running type (the shot's FUN_002DB480, else the
  effect's FUN_002DB4A0) likewise on +0x40 with +0x48. The held icon draws at Pos in RegularColor, the running one at
  ActivePos in InvertedColor, alphas × the fades. While the held icon fades out and both show the same type, the
  running one stands at Active + (Pos − Active) × the held fade, truncated, so it slides out of the held place.
- FUN_00555350(x, y, size, type, colour): the texture DAT_00715CD0[type] (`hud_pu_<icon>`), whole, V reversed, z test
  always, no z write, FUN_0052ECB8(0, 0x80).

## Speedometer (hudSpeedometer, vtable 0x626690)

- Setup FUN_00294448: the car (+0x440) → transmission (+0x14) → data (+4) → `High` (+0xC, mph) picks the dial
  `hud_speed_1` (High ≤ 175, k = 1/175), `hud_speed_2` (≤ 200, 1/200) or `hud_speed_3` (1/250). Shared tune
  `speedometer.huddamageshared` (`speedometer_garage` in the garage), scale `speedometer_views_<n>`.
- Shared fields (FUN_002951E0 / FUN_00295300): Speed_Center_X/Y +0x48/+0x4C, ZeroSpeedAngle +0x50, MaxSpeedAngle
  +0x54, RegularColor +0x10, TexData (+0x20): Segment_Speed_{Witdth,Height,X,Y}, Segment_Needle_{...},
  Needle_Center_Of_Rotation_X/Y (the game's spelling "Witdth").
- Draw FUN_002947E8: the dial is one sprite at Pos with the speed segment's size × Scaling, its V running from the
  segment's bottom to its top (the textures are stored upside down). The needle quad is the needle segment relative
  to its centre of rotation, × Scaling, rotated by
  `ZeroSpeedAngle + min(car+0xB0 · 2.237 · k, 1) · |MaxSpeedAngle − ZeroSpeedAngle|` degrees (clockwise on screen),
  placed at Pos + Speed_Center × Scaling and tinted RegularColor.

The engine (hud.rs) lays the HUD out in the 512x448 frame and stretches it to the window, as the PS2 output is
stretched to the display.

## Damage meter (manager +0x3C; setup FUN_00275210, draw FUN_002753E8, segment FUN_00275768)

- Instance `damagemeter_<p>_player_game-player_<n>.huddamage` (PosX/PosY, anchor 0), shared
  `damagemeter.huddamageshared` (object at DAT_0062588C, registration FUN_00275D90: BlinkThreshold +0x10, BlinkRate
  +0x14, FirstPiePieceStartAngle +0x18, PiePieceAngle +0x1C, RegularColor +0x20, DialTexture +0x30: Segment_Witdth,
  Segment_Height, Segment_X, Segment_Y, Center_X, Center_Y), scale `damagemeter_views_<n>` (DAT_00625898 +0x10; no
  `_views_1` file exists, so one player keeps the constructor's 1.0, FUN_00276010). Texture `hud_damage_ring` (32×16).
- f = min(damage object +0x24 / vehDamage MaxDamage, 1) of the viewport's player car (+0x24 is set with +0x28 by the
  result handler FUN_002D49D8). Alpha a = RegularColor.a below BlinkThreshold, else
  |(RegularColor.a − 0.2)·sin(clock·f·BlinkRate)| + 0.2 (clock DAT_0070E524). Eleven segments i = 0..10 at angle
  FirstPiePieceStartAngle + i·PiePieceAngle (degrees), colour RegularColor with alpha a when i / 11 < f, else 0.
- A segment (FUN_00275768) is one quad strip: positions (X + H, Y), (X + H, Y + W), (X, Y), (X, Y + W) × scale with
  UVs (X + W, Y + H), (X, Y + H), (X + W, Y), (X, Y) / texture size (W / H / X / Y the DialTexture Segment fields),
  transformed by T(−Center·scale) · R(angle) · T(Pos) (FUN_0023F838 rows (c, s, 0), (−s, c, 0)). Normal alpha blend.
  Ported (`hud.rs` `DamageRing`).

## Nitro bar (hudNitro, manager +0x44, vtable 0x626188; setup FUN_0028AE88, draw FUN_0028B018)

- Instance `nitro_<p>_player_game-player_<n>.hudnitro` (PosX/PosY, anchor 0), shared `nitro.hudnitroshared` (the
  `SinglePlayer.` block at shared +0x10 for one view, `MultiPlayer.` at +0x28: W, H, X, Y, BarOffsetFromBottom O,
  BarActualHeightInPixels B), view scale `nitro_views_<n>` (+0x10; no `_views_1`, so 1.0 from FUN_0028B5E8),
  texture `hud_turbo_nitrobars` (256×256: three arcs and two icons; the single-player region is the third arc).
- Drawn when car +0x14C bit 3 is clear and the nitro (car +0x180) has held a charge (+0x0E > 0): f = min(+0x12, 5),
  plus the burn +0x1C while firing (+0x20). One sprite (FUN_0052AFB0): x Pos.x .. Pos.x + W, y Pos.y + (O − f·B)·s ..
  Pos.y + O·s, u X .. X + W, v Y + O + f·B .. Y + O. Bytes +0x30 / +0x31 track the last count for a flash (no draw).
- Colour: the element colour +0x40, set through vt+0x3C (FUN_0028AF50: bytes / 255) by the manager's colour pass
  FUN_00271E30 for every element: the HUD colour, the car config's `HudColor` (+0xAB) entry of the decal.pck root
  +0x84 colour list (FUN_002CC400), or for −1 the colour wheel FUN_00326D88(HudCustomX, HudCustomY, 1, clamp) with
  alpha HudCustomA / 100 · 0.5 + 0.5; team races override it (with DAT_00619B00 = 1 and session +0x24, by the
  player's team +0x30: red 0.7 / 0.3 / 0.3, blue 0.21 / 0.35 / 0.75). DAT_00619B00 = 1 is an arcade race's (FUN_0033E850
  for every type but roam 0) and a network race's, so an offline team race (battle or paint with teams) takes the
  team colour; career (2) and the race editor (4) keep the HUD colour (corrected 2026-12-14, frontend.md "Go to
  Menus"; GU-147). The
  alpha goes to the element as (a·255 + 1) >> 1 and to the sprite halved again. Ported (`hud.rs` `NitroBar`).

## Slipstream bar (hudSSTurbo, manager +0x40, vtable 0x626328; setup FUN_0028C3B0, update FUN_0028C6C8, draw FUN_0028CA18)

- Instance `slipstreamturbo_<p>_player_game-player_<n>.hudssturbo` (PosX/PosY; anchor 0, the setup call at 0x271AEC),
  shared `slipstreamturbo.hudssturboshared` (FUN_0028CF00: +0x30 `LowerHighlightThreshold`, +0x34
  `UpperHighlightThreshold`, +0x10 `HighlightTurboColor`, +0x20 `HighlightBurnoutColor`, the `SinglePlayer.` block at
  +0x38 and `MultiPlayer.` at +0x58, FUN_0028D008: +0 W, +4 H, +8 background X, +0xC background Y, +0x10 bar X,
  +0x14 bar Y, +0x18 `BarOffsetFromBottom` O, +0x1C `BarActualHeightInPixels` B), view scale
  `slipstreamturbo_views_<n>` (none on the disc; 1.0 from FUN_0028D1E0), texture `hud_turbo_nitrobars`, and two
  looping sounds (+0x54 / +0x58, sound manager +0xE4 / +0xE8 of DAT_006B50C0).
- Update: with the car's slipstream turbo (car +0x184) and the burnout car +0x150 = 0, the value +0x68 = its charge
  +0x24 and the fill +0x70 = ⌊B · value⌋; while it can fire (FUN_002E14D0) and the map overlay (manager +0x20 → +0x130
  → +0x28, FUN_0026EFE0) is not shown, the blink +0x6C = min(1, (cos(DAT_0070E524 · 15) + 1) · 0.35 + 0.3) and the
  full sound +0x58 starts at value ≥ 1, else +0x6C = 1 and that sound stops; between 0.1 and 1 the charge sound
  +0x54 plays at volume value (·0.5 while falling) and pitch 2·value + 1. Without a slipstream turbo, or with the
  burnout non-zero, value = +0x150 when the launch byte car +0x14E > 0 (set to 1 at "go", 0x2DE91C), else 0.
- Draw (when shown, +0x28; the show override FUN_0028C5B8 stops the sounds on hide): t = 0 when value < Lower, 1
  when Upper − Lower ≤ 0, else min(1, (value − Lower) / (Upper − Lower)); the colour = the element colour (+0x40,
  the HUD colour) · (1 − t) + `HighlightTurboColor` (`HighlightBurnoutColor` when car +0x150 ≠ 0) · t, its alpha ×
  +0x6C. Two sprites (FUN_0052AFB0): the background in 0x26FFFFFF, x Pos.x .. + W, y Pos.y .. + H·s, texels
  (BgX, BgY + H) .. (BgX + W, BgY); the bar, y Pos.y + (O + B − f)·s .. Pos.y + (O + B)·s, texels (X, O + Y + f) ..
  (X + W, O + Y). Both thresholds are 1.0 on the disc, so the bar turns red only when full.
- 2026-12-18 (U-05). FUN_0028CA18 passes increasing U and decreasing V to FUN_0052AFB0
  for both sprites. The PC right-hand meter previously reversed both axes. With the 350Z in
  sd_dawn_clear, matched 960×720 captures after 30 frames differ only within x 823..901,
  y 172..512. At 100 frames with `--script "2:1:0:h"` the full red burnout fill follows the
  outer curve beside the tachometer. The left ability bar and nitro sprite are unchanged.
- The two sounds are `tune/audio/common.txt` entries 57 / 58: `kAudSfx_SSTMeter` `HUD_SST_METER` and
  `kAudSfx_SSTMeter_Full` `HUD_SST_FULL_ALERT` (bank `Hud_MC3`, mix group 6, manager +0x28).
- Ported (`hud.rs` `TurboBar`, the sounds `GameAudio::slipstream_meter`); with the burnout non-zero the bar shows it
  while the burnout state car +0x14E > 0 (vehicle-arcade.md "Burnout").

## Ability bar (hudZoneMeter, manager +0x30, vtable 0x626A18 (the constructor FUN_00299B80's store; vt+0x34 FUN_00299F80 stops its loops); setup FUN_00299DE0, draw FUN_0029A6E0)

- Instance `zonebar_<p>_player_game-player_<n>.hudzonemeter` (PosX/PosY, anchor 1 = localMap); shared object
  DAT_006269FC built by FUN_0029AC80 under the name `slipstreamturbo` (0x646931), so `slipstreamturbo.hudzonemetershared`
  (FUN_0029AD18: `ZoneBarColorActive` +0x10, `FlashRate` +0x20 (default 6), `ZoneBarTexData` +0x24: W, H, Background
  X / Y, TurboBar X / Y, Canister X / Y, BarOffsetFromBottom +0x20, BarActualHeightInPixels +0x24; `ZoneBarColor` is
  not registered); views `ZoneBar_views_<n>` (+0x10; no `_views_1`); texture `hud_turbo_nitrobars`.
- Drawn when not FUN_004B7218, one local player, visible and the ability index (player +0x11C) in 0..2. Three sprites
  (FUN_0052AFB0, x Pos.x .. Pos.x + W·s, V flipped like the other dials): the background (texels Background .. + W × H,
  colour 0x26FFFFFF); the fill ⌊B · clamp(player +0xF8, 0, 1)⌋ pixels: y Pos.y + (O + B − fill)·s .. Pos.y + (O + B)·s,
  v TurboBar.y + O + fill .. TurboBar.y + O; when the tune's `MaxAvailableCharges` (player +0x1DC) > 0 the canisters
  (min(charges +0xF4, 5), plus the value +0xFC while active) · H / 5 pixels the same way from Canister. Fill and
  canisters use the element colour +0x40 (the HUD colour), or while active (+0x118 == 3) `ZoneBarColorActive` with
  alpha A·(cos(clock·FlashRate) + 1)·0.35 + 0.3, packed rgb ×255 and alpha (a·255 + 1) >> 1. Ported (`hud.rs`
  `ZoneBar`).

## Tachometer (hudDamage; setup FUN_00298A78, draw FUN_00298E28)

- Instance tune `tachometer_<p>_player_game-player_<n>.huddamage` (PosX/PosY), shared `tachometer.huddamageshared`
  (object built by FUN_002996E0 with the name "tachometer": Tach_Center_X/Y, ZeroRpmAngle, MaxRpmAngle,
  RegularTachColor, TexData.Segment_Tach_* / Segment_Needle_* / Needle_Center_Of_Rotation_*), scale
  `tachometer_views_<n>.huddamagesharednumviewports` (0.79 for one view). `tachometerm.huddamageshared` is not loaded
  by this path.
- Dial by the engine's max RPM (FUN_00262830 = engine +0x40 ωmax · 9.549296): ≤ 7000 `hud_tac_1`, ≤ 9000
  `hud_tac_2`, ≤ 10000 `hud_tac_4`, else `hud_tac_3`; when the car's vehicle class entry (table DAT_006E0170,
  stride 0x1C, index car +0x4C → +4) has +8 == 6, 12000 is used instead (FUN_004B21C0).
  - FUN_004B1430 builds the table from `tune/vehicle/vehicle.lst` (`Vehicle { Name … Class … }`).
  - It maps `Class` through the name table at 0x619A40: culture 0, suv 1, performance 2, luxury 3, muscle 4,
    chopper 5, sportbike 6, dirtbike 7, atv 8, copcar 9, copbike 10.
  - So the override applies to the six SPORTBIKE vehicles: Ducati 999R / SS1000, Aprilia Mille, Ninja, Monster
    SR4 and the DUB Ducati.
- Needle: Zero + (ω/ωmax)·|Max − Zero| (ω = engine +0x08, FUN_002628F8), not clamped; otherwise drawn as the
  speedometer.

## Gear indicator (hudGear; constructor FUN_00279CE8 at manager +0x34, anchor 0; setup FUN_00279E78, draw FUN_0027A030)

- Instance `gear_<p>_player_game-player_<n>.hudgear`: PosX/PosY and NumberPosX/NumberPosY (+0x34/+0x38,
  FUN_0027A478). Shared `gear.hudgearshared` (FUN_0027A580): RedlineColor +0x30, LightTex (+0x10) and NumberTex
  (+0x20) segments `{Segment_Width, Segment_Height, Segment_X, Segment_Y}`; scale `gear_views_<n>`: Scaling +0x10,
  NumberScaling +0x14. Texture `hud_tac_1` (the tachometer's first dial texture).
- Light: one sprite at Pos, size `(int)(LightTex · Scaling + 0.5)`, V flipped. The redline test
  (ω ≥ FUN_00262818) selects the same texture on every branch, so RedlineColor has no effect here.
- Digit: gear = transmission +0x14 (0 R, 1 N, 2.. first..); cell offset (columns of NumberTex width, rows of its
  height going up the stored texture): 0-3 → (g, 0), 4-7 → (g − 4, −1), 8 → (3, −2), others (0, 0). Drawn at
  **anchor** + NumberPos (not Pos + NumberPos), size `(int)(NumberTex · NumberScaling)`, V flipped.

## Local map (hudMapLocal, vtable 0x625FB0; constructor FUN_00285FD0 at manager +0x18, anchor 1 "localMap")

- Tunes: `map_<p>_player_game-player_<n>.hudmaplocal` (PosX/PosY, MapScreenSize +0x40 (FUN_00284CF8), MapPivotShift
  +0x4D0 (default (0, 3.5))); shared `map.hudmaplocalshared` (FUN_00287A50): MapZoomClose/Medium/Far +0x10/+0x14/
  +0x18, MapZoomAutoClose/AutoFar +0x1C/+0x20, icon zooms +0x24..+0x30, BorderRadius +0x34, BorderScale +0x38,
  Lower/UpperZoomThreshold +0x3C/+0x40, AutoZoomSmoothing +0x44, BackgoundColor +0x48, RegularBorderColor +0x60,
  cop/team border colours +0x70..+0xB0, TexData +0xC0 (Witdth, Height, Segment_Border_X/Y, Segment_Mask_X/Y).
- Textures: `hud_map_damage` (border ring, mask disk, icons) and the city map `hud_map_<city>` (texture manager
  FUN_0028D328; `_locked` variants when locked, which the local map never is: vt+0x54 returns 1).
- City map rectangle (FUN_002854F0 from FUN_002580B0, city index 0 sd, 1 atlanta, 2 detroit, 3 tokyo; table at
  0x4B7618): sd x −1160..1680 z −1240..1800, atlanta x −1360..1080 z −1360..1160, detroit x −1800..1480
  z −1400..1720 (built into FUN_002580B0); tokyo (index 3) from the loaded city root: min +0x238, max +0x244 (x, y, z), i.e.
  x −1920..1640, z −1360..1360 in every Tokyo variant (exported as the city glTF's `extras.mc3.cityBounds`).
- Zoom (0x2864AC) by the player controller's map mode C +0x48 (constructor FUN_0050C9E0: 3): 0 Close, 1 Medium, 2 Far, 3 auto:
  `f = clamp((speed_mph − Lower) / (Upper − Lower), 0, 1)`, `zoom = (AutoFar·f + AutoClose·(1 − f))·(1 − Smoothing)
  + zoom·Smoothing` per draw.
- View (vt+0x78 FUN_002868C8): camera matrix Zoom·R(heading)·Rx(π/2)·S·T(car) with S = diag(size/width, 1,
  size/depth), used through the rigid inverse FUN_002434A0, i.e. for d = world − car:
  `x = zoom·(fz·sW·dx − fx·sD·dz)`, `y = zoom·(fx·sW·dx + fz·sD·dz)` in an orthographic viewport ±size/2 at Pos.
  (fx, fz) is the car matrix's row 2 (+Z, the car's rear: the car sim drives along −Z). The projection
  FUN_00531418(left −s/2, right s/2, top s/2, bottom −s/2) with the viewport's negative y scale puts view +y **down**
  the screen, so the car's front is up (the mini map rotation option off, options +0x2B0 ≠ 0 via FUN_004BDA08, uses
  (0, 1): −Z, the map's north, up; the player's icon then turns with the car; ported as `minimap_rotation`). The border's "N"
  knob then reads upright, as the other HUD textures stored upside down.
- Draw (FUN_00286D78 then FUN_00286368): clear the viewport; the border ring (half size size·BorderScale/2, normal
  blend, colour RegularBorderColor × 1.0) and the mask disk (half size size/2, written to frame alpha only), both
  through the 2D transform rows (fz, −fx), (fx, fz) plus MapPivotShift (FUN_0052E5E0 installs it as the camera
  matrix); FUN_00286368 then reloads the map's view (map +0x50, FUN_0052E160 at 0x28668C) for the background fill
  and the map quad
  (world rectangle at y = 0, UVs (x0, z1) → (0, 0) .. (x1, z0) → (1, 1)) with ALPHA_1 mode 9, i.e. limited to the
  mask; then the icon passes (FUN_0027D768 kinds 0..5, FUN_0027E7A8, FUN_0027FED0, FUN_00282A10, FUN_0027F160).
- Player icon (FUN_0027F160 → FUN_0027F708 → FUN_00283148): an untextured triangle (0, 0, −1.1), (∓0.7, 0, 1.1) in
  the car's frame, scaled by `scale / (zoom·size)` times the map extent so that it is `scale` frame pixels per unit at
  any zoom (FUN_00240970 scales the matrix columns, each basis row's world x / y / z, by width·k, 0 and depth·k, which the
  view's size/width and size/depth undo, so the icon is isotropic on screen): first the outline in RacerOutlineColor
  (`map.hudmapsharedalltypes` +0x90) at PlayerTriangleZoom (+0x28, vt+0x88) × RacerIconBkgZoomMultiplier (+0x1C),
  then the icon in PlayerColor (+0x20) at PlayerTriangleZoom; normal blend, not masked.
- Checkpoint icons (FUN_0027FED0(map, view, player, 0), after the racers and before the player's icon). Ordered
  races (FUN_004B9ED0 and the type not 21 / 22: 7, 8, 9, 19): the second-next checkpoint (racer +0x30 next + 1;
  with racer +0x14 laps remaining < 2 only while < count, else modulo the count) in SecondNext (+0x3C0), or the
  last-checkpoint colour when next + 2 = count; then the next one (+0x30 modulo the count) in Active (+0x380), or the
  last-checkpoint colour when next + 1 = count, both its colours' alpha × |sin(t · ActiveCheckpointBlinkSpeedModifier
  (+0x14))| · 0.5 + 0.5, t = the system clock object DAT_00618CB4 +0x160 (FUN_0041EBA8: seconds, the ms counter
  FUN_00398C30 / 1000 summed by FUN_0041E3B0). The last-checkpoint colour is Last (+0x3A0) with laps remaining < 2,
  else LastLap (+0x3B0). With a3 ≠ 0 the other unpassed checkpoints are drawn first in Inactive (+0x390); the
  local map passes 0. Unordered races (FUN_004B9F08: 4..6) and types 16 / 18 (and 13 while race +0x12C4 = −1):
  every checkpoint whose racer +0x48 bit is clear, Active or the last-checkpoint colour for the last; type 20 calls
  FUN_00282610; type 1 FUN_00280648; other types draw none; nothing when racer +0 is set. Per icon FUN_00283048:
  vt+0x9C moves the position (checkpoint +0x110) onto the map edge, then FUN_002835E8 draws the background (scale ×
  CheckpointIconBkgZoomMultiplier +0x10; RegularHeightBkgColor +0x3D0, or DifferentHeightBkgColor +0x3E0 when
  checkpoint +0x130 `Type Different` is set) and the icon: a world-aligned square (1, −1), (1, 1), (−1, −1), (−1, 1)
  scaled by CircleZoom (vt+0x8C) · 1.5 / (viewport +0x44 · +0x40) × the map extent (FUN_00240970, as the player's
  icon), UVs CheckpointTexDef (bytes +0x3F8..+0x3FB: Left, Bottom, Width, Height, /256: u Left + Width → Left,
  v Bottom + Height → Bottom), colour × vt+0x60 (1.0), normal blend.

- Map edge FUN_00286B48(map, point, car, out) (vt+0x9C): the view record (table 0x6BDE20 + map +0x94 · 0x20,
  FUN_002854F0: +0 x0, +4 x1, +8 width W, +0xC 1/W, +0x10 z0, +0x14 z1, +0x18 depth D, +0x1C 1/D); d = point − car;
  ρ = BorderRadius (shared +0x34) · (MapScreenSize (+0x40) / TexData.Segment_Witdth (shared +0xC0)) · (W /
  MapScreenSize) / zoom (+0x44). When dx² + (dz·W/D)² ≥ ρ² the point becomes car + d·ρ / √(dx² + (dz·W/D)²) (y = 0),
  i.e. on screen the circle of radius MapScreenSize · BorderRadius / Segment_Witdth (52.91 / 128 of the size).

- The other icon passes (traced 2026-12-07; draw order in FUN_00286368: racers FUN_0027F208, locations 0 and 1,
  other local players FUN_0027E7A8, locations 2, checkpoints FUN_0027FED0, locations 3, flags FUN_00282A10,
  locations 4 and 5, then the player):
  - Locations FUN_0027D768(map, category, …): the entries of category c in the player's location list (player
    +0x70 HUD manager → +0x14; six vectors of record pointers, capacities 4, 8, 15, 4, 3, 2 from the table
    0x644988, constructor FUN_0028A288, add FUN_0028A570 which picks the category by FUN_0028A800 from the record's
    kind +0x0D and flags +0x10 when not given) whose record +0x0E matches the map's +0x94 view; the record's kind
    selects the icon (0 FUN_0027DCE8, 1 FUN_0027E018, 2..4 in career a crew / club colour pair from DAT_00625DFC
    +0x1B0..+0x240 by record +0x4C / +0x50, else FUN_0027E270 by the flag bits, 5 the +0x170 / +0x180 colours),
    blinking (|sin(t · +0x14)| · 0.5 + 0.5) when the record's name matches the target (FUN_0028AAA8). Only two
    writers fill the list: the career map element (vtable 0x625E18, constructor FUN_00288C78, its vt+0x38
    FUN_00288EA0 adds its seven 0x54-byte records +0x190..+0x388, two gated by the unlock FUN_004D42E8(…, 1) and one
    by (…, 2), only while FUN_001A3A50 is false: not paused, a race manager, and session DAT_00619D5C +0x10 < 0 (no
    race chosen) or +0x24 = 7), and the Tournament tasks in the cruise (vtable 0x6338E8, constructor FUN_004A7008;
    the update FUN_004A7B60 adds record +0x78, filled by the activation FUN_004A7400; progress.md "Tournament
    task"). So in a chosen race of any other type the list is empty
    and these passes draw nothing; the icons belong with free roam / career (G-01, X-13).
  - Other local players FUN_0027E7A8: every player of DAT_0061B1E0 but this one (split-screen, U-06), through
    FUN_0027F708(…, 0, 1, 0) in the racer colour (+0x40), or by team (+0x70 / +0x80) when FUN_004BE048 and session
    +0x24 — the racers' icon (outline, then the colour, moved onto the map's edge), in player order; a player whose
    powerup is Stealth (FUN_002DB4A0 = 4) is skipped, and FUN_0027F208 skips an AI racer in Stealth the same way (ported
    2026-12-22). Ported (`hud_sprites` appends them to the racers; the team
    colours for paint, race.md "Paint").
  - Flags FUN_00282A10(map, the view's heading (fx, fz) from vt+0x78, the car matrix): race types 10, 11 and 15
    only (capture the flag, trial, bomb tag; race class 0x62FFE8). First the **bases** (2026-12-14: these are the
    bases, not the flags as noted before): race +0x134C (one base, race +0x1398 < 2) or +0x1358 / +0x1364 (two, in
    TeamRedIconColor +0x70 / TeamBlueIconColor +0x80 at full alpha), one base in LastCheckpointColor (+0x3A0) with
    its alpha × (|sin(DAT_0070E524 · FlagBlinkSpeedModifier +0x18)| · 0.4 + 0.6), through FUN_00283048 like a
    checkpoint (CircleZoom, background RegularHeightBkgColor +0x3D0, CheckpointTexDef). Then the **flags** on the
    ground (+0x12D0 for one flag at +0x1304; with two, +0x12D1 / +0x12D2 at +0x1310 / +0x131C) through
    FUN_00282828(map, matrix, heading, car, type = 10, k): the colour FlagColor (+0xA0; TeamRed / TeamBlue for k = 1
    / 2) toward ActiveCheckointColor (+0x380) by s = |sin(DAT_0070E524 · +0x18)| (all four channels), the matrix's
    z row = (fx, 0, fz), moved onto the map's edge (vt+0x9C), then FUN_002835E8(FlagZoom (vt+0x90 = shared +0x30),
    …, FlagTexDef +0x3F4..+0x3F7) without a background. FUN_002835E8 builds the icon's rows from the matrix's z row
    (x = (z.z, 0, −z.x), y = up, z = (z.x, 0, z.z)), so with the heading as z row the flag's square stays upright on
    the screen. The sub-objects +0x3F0..+0x400 are BombTexDef, FlagTexDef, CheckpointTexDef, RacerTexDef and
    TournamentTexDef in file order. Ported 2026-12-14 (`hud::CtfMap`, flag mode 0).
- No GPS route: the local map's passes do not run the road-graph route planner (roadgraph.md "Route planning", whose
  callers are the AI). The only road-graph use in the HUD code (0x270000..0x29FFFF) is FUN_0027EAC0 (from 0x27EF04):
  markers for a list at DAT_006C2D20 (u8 count, then per entry a u8 position along an edge ×1/255 and a u16 edge,
  placed by FUN_00501EB8), coloured from the HUD colours DAT_00625DFC +0x390 / +0x3A0 / +0x3C0 for the middle, last
  and first entries (switched by DAT_006C2DE2 ≥ 2): the race's checkpoint list (race.md "Random races", generator
  FUN_003167B0), not a computed route.

## 3D arrow (hudArrow, vtable 0x626B10; constructor FUN_0029BEC8, setup FUN_0029C040, draw FUN_0029C2D0)

- The HUD manager constructor (0x2710B0) builds two: +0x0C and +0x10; the setup FUN_00271988 runs FUN_0029C040(arrow,
  player, 0) on +0x0C (model `hud_arrow_04x_h`, tune `arrow_<players>_player_<slot>`) and (…, 1) on +0x10
  (`hud_arrow_classic_04x_h`, `arrow_classic_<players>_player_<slot>`; players = session +0x50, slot = session
  +0x128 + player · 0x2C). Both bind the library texture `hud_arrowcolor` to every texture slot of the model
  (FUN_001ED2F0(name, 0, 0x112), the model's +4 list) and load `hud_glow` (+0x28); the colour list +0x30 holds the
  texture's CLUT with alpha (a + 1) >> 1. Each gets its own viewport (FUN_0052A358) with FUN_005311F0(40, 0, 0.5,
  10): vertical FOV 40°, the view's aspect, near 0.5, far 10.
- When (the HUD manager draw FUN_002721E8, from the player update at 0x511F00): nothing in-race draws unless
  manager +0x98; app state DAT_00619958 +4 = 6 with +9 clear draws only the +0x1C element; +4 = 3 (replay playback), the pause
  (+9) or race state DAT_00619DB8 +4 = 8, 10 or 11 draws only the splash/score parts (FUN_00296390(+0x50, 0), the
  +0x1C / +0x20 path when DAT_00619B00 = 2, the network +0x68 element and +0x70); networked with pause +8 likewise;
  states 7 / 9 only toggle +0x50 (and draw +0x68 when networked); states 1 / 2 only FUN_00296390(+0x50, 1). Every
  other state resets the HUD state (FUN_0052F678), draws the arrow, then the elements +0x3C, +0x24, +0x40..+0x4C,
  +0x54..+0x5C, +0x2C..+0x34, +0x28, +0x60, +0x64, +0x18, +0x38, +0x1C and +0x70 (vt+0x30 each).
- Which one draws (0x272480, first in the HUD draw): manager +0x90 = 0 → +0x0C, 1 → +0x10, else none. The
  constructor sets 1; each player update FUN_00511FC0 stores the profile's option (options 0x6E0398 +0x2A0 + 4 ·
  profile +0x18, FUN_002721E0), reset to 1 by FUN_004BC790; the options screen (0x352620) names 0 `CM_Arrow_Middle`,
  1 `CM_Arrow_Classic`, other `CM_Arrow_Off`.
- Tune (FUN_0029CB10; names registered with spaces, which registration drops): `Offset Scaling X` +0x18, `Offset
  Scaling Y` +0x1C, `Scale` +0x20 (defaults 1.0), `AmbientLight` +0x430 (0.5), `Light1Diffuse` +0x440 (1),
  `Light1Dir` +0x450 (1), `GlowZoom` +0x45C (1), `GlowPos` +0x460 (0). Classic, one player: offsets (0.829, 0.125),
  scale 0.06175; Middle: (0, 0.625), 0.0717.
- Draw FUN_0029C2D0 (when the tune is loaded, +0x0C, and the model is, +0x14): the race (DAT_00618AE0 +4) vt+0xF0
  with the player (+0x10) gives the target, or nothing is drawn (in the app state 6 the target is the
  camera position − (0, 0, 100)); race type 22 draws nothing. For the checkpoint classes vt+0xF0 is FUN_003F40C8
  (frenzy FUN_003F84F0 calls it): no point without checkpoints; else racer (+0x98 + 0xA4 · i) +0x30's checkpoint
  modulo the count, or the last when racer +0 is set or +0x30 < 0; the point is the checkpoint's +0x110.
  The camera rows (scratchpad 0x70000610 x, 0x620 y, 0x630 z backward, 0x640 position) give
  p = pos − 2.4·z + `OffsetY`·y; a matrix at p + `OffsetX`·x is built and discarded, the drawn one is at
  p − `OffsetX`·x: rows from FUN_002410D8(target − point) (z = −normalised, x = normalise(z.z, 0, −z.x), y = z × x),
  scaled by `Scale` (FUN_002408F8). The viewport takes the main view's rectangle and the main camera matrix
  (FUN_00530F30, FUN_0052E160 with the copied rows); depth is cleared (FUN_0052A3F8(1.0, 2, …)), the glow (if
  `hud_glow` loaded; it never is: the name is on no part of the disc, so FUN_00521ED0 returns the sentinel
  DAT_006F4864) is drawn first as a quad (GlowPos.x ± GlowZoom, GlowPos.y ± GlowZoom, −10) in the identity view
  0x6BBBD0 with z test 1, no z write; then the arrow with z test 2 and z write, light 1 = type 3 with
  `Light1Diffuse` along the normalised `Light1Dir`, the colour FUN_0052F890(`AmbientLight` × 255, alpha 0x80), blending
  off (FUN_0052EBF0(0)), the model's materials' textures = +0x2C, FUN_001EB948.
- **Lighting (traced 2026-12-07).** The model is loaded by FUN_0029C040 with FUN_001ED2F0(name, 0, 0x112) →
  FUN_001ED248 → FUN_001EBB28(model, path, name, flags 0, 0x112): flags bit 0x10 is clear, so every packet's chain
  (FUN_001EDB10) ends with MSCAL 0 (bit 0x10 would make it 0x0E, an entry the resident microcode traps on). The
  HUD draws under the immediate-mode microcode (descriptor 0x61C2B8: program 18 at 0, program 20 at 0x3E8; vu1.md
  "Program 18"); FUN_001EB948 uploads each material's texture state and its colour block to mem 42 / 43 (UNPACK
  V4-32 at 0x2A) and kicks MSCAL 0x3E8 before the packet. The batches carry normals and FUN_0052E8A0(1) sets the
  draw-state lighting bit 4, so program 18 takes its lit path (0x27D): per vertex, colour = min(mem 31 + Σ_k
  max(n · L_k, 0) · mem 28+k, 1) × mem 42 × 128 (`miniw`), alpha the same with every `.w` = 1, so 128; the texture is
  modulated by it. mem 42 is the material object FUN_00527960 fills, (1, 1, 1, 1): the `.mod`'s `ambient` /
  `diffuse` / `specular` are read into locals and dropped. L_k are the uploaded (negated) light directions taken to
  object space by the model matrix rows (mem 12..14), which carry `Scale`, so each dot is `Scale` × n_world ·
  −dir_k with the unit `.mod` normals (packed as n × 0.992 bytes or n × 0.99997 shorts with a ROW offset the
  program subtracts). The lights: the HUD manager draw resets the immediate state first (FUN_0052F678): ambient
  0x3F3F3F, light 0 = 0x6F6120 (FUN_0052DF48 at boot: colour (1, 1, 1, 1)) along (0.49999, −0.70711, 0.49999),
  lights 1 and 2 black along (0, −1, 0); the arrow then sets light 1 (FUN_0052E998(1): `Light1Diffuse` along the
  normalised `Light1Dir`) and the ambient FUN_0052F890(`AmbientLight` × 255 truncated) = that / 255 at mem 31. The
  one-player tunes have `AmbientLight` 1, so the sum is clamped to 1 everywhere and the arrow is its texture; the
  2–4 player tunes have 0.5 (127 / 255) plus `Scale` (0.06..0.1) × the two lights' dots.
- Port: `hud::ArrowTune`, `hud::arrow_target`, `hud::arrow_matrix`, drawn as a renderer overlay model with its own
  projection over the scene (cleared depth), before the 2D HUD; the `hud_arrow` setting is the option (default
  Classic). It draws opaque (`Pass::Opaque`): the half alpha FUN_002790E8 gives its
  palette (confirmed in PCSX2's memory, 2026-12-22) has no effect with blending off. Its materials are rig-lit (`Layer::Rig`, scale 1) with `hud::arrow_rig` as the overlay pass's rig
  (`Frame::overlay_rig`): the lights' colours pre-multiplied by `Scale`.

## HUD tune field reference (F-92)

Every component registers `PosX` s32 +0x20 / `PosY` s32 +0x24 through the shared base FUN_00279410, then its own
fields. The table maps each tune file type to the registration functions whose registered names match its keys
(several shared names such as `Scaling` match more than one class, so a row can list candidates; from a scan of every
field-registration call, `scratch/regsites.py` / `scratch/hudregs.py`) and lists their fields.

| File type | Registration functions |
|---|---|
| `.hudarrow` | FUN_0029cb10 |
| `.hudchatboxshared` | FUN_002741c8 |
| `.huddamage` | base only |
| `.huddamageshared` | FUN_00275d90, FUN_0028c140 |
| `.huddamagesharedm` | FUN_00275d90 |
| `.huddamagesharednumviewports` | FUN_00276050, FUN_0027a768 |
| `.huddropcounter` | base only |
| `.huddropcountershared` | FUN_00275d90, FUN_0028c140 |
| `.huddropcountersharednumviewports` | FUN_00274ff8 |
| `.hudflag` | FUN_00279a18 |
| `.hudflagshared` | FUN_00279b28 |
| `.hudgear` | FUN_0027a478 |
| `.hudgearshared` | FUN_0027a580 |
| `.hudgearsharednumviewports` | FUN_0027a768, FUN_00276050 |
| `.hudhud` | not found by the key scan |
| `.hudindicator` | FUN_0027b130, FUN_0028bfe8 |
| `.hudlapcounter` | FUN_0027caf0 |
| `.hudlapcountershared` | FUN_0027cc28, FUN_002928f0 |
| `.hudlapcountersharednumviewports` | FUN_00274ff8 |
| `.hudmapglobal` | FUN_00284cf8 |
| `.hudmapglobalcareer` | not found by the key scan |
| `.hudmapglobalshared` | FUN_00288b88, FUN_00287a50 |
| `.hudmaplocal` | FUN_00284cf8 |
| `.hudmaplocalshared` | FUN_00287a50, FUN_00288b88 |
| `.hudmapsharedalltypes` | FUN_00285590, FUN_00293df0 |
| `.hudnitro` | base only |
| `.hudnitroshared` | not found by the key scan |
| `.hudnitrosharedm` | not found by the key scan |
| `.hudnitrosharednumviewports` | FUN_00276050, FUN_0027a768 |
| `.hudpowerup` | FUN_0028bfe8, FUN_0027b130 |
| `.hudpowerupshared` | FUN_0028c140, FUN_00275d90 |
| `.hudrankdisplay` | base only |
| `.hudrankdisplayshared` | FUN_0027cc28, FUN_002928f0, FUN_00275d90 |
| `.hudrankdisplaysharednumviewports` | FUN_00274ff8 |
| `.hudrearviewmirror` | base only |
| `.hudrearviewmirrorshared` | FUN_00293df0, FUN_00285590 |
| `.hudspeedometer` | base only |
| `.hudspeedometershared` | FUN_00275d90, FUN_0028c140 |
| `.hudspeedometersharednumviewports` | FUN_00276050, FUN_0027a768 |
| `.hudsplashdynamictext` | FUN_00297608 |
| `.hudsplashimage` | not found by the key scan |
| `.hudsplashtext` | not found by the key scan |
| `.hudsplashtranslatedtext` | FUN_00297608 |
| `.hudssturbo` | base only |
| `.hudssturboshared` | FUN_0028cf00, FUN_0028e988 |
| `.hudssturbosharednumviewports` | FUN_00276050, FUN_0027a768 |
| `.hudturningindicator` | not found by the key scan |
| `.hudturningindicatorshared` | not found by the key scan |
| `.hudzonemeter` | base only |
| `.hudzonemetershared` | FUN_0029ad18 |
| `.hudzonemetersharednumviewports` | FUN_00276050, FUN_0027a768 |
| `.mchudclock` | base only |
| `.mchudclockshared` | FUN_00275d90, FUN_0028c140 |
| `.mchudclocksharednumviewports` | FUN_00274ff8 |
| `.mchudtimer` | base only |
| `.mchudtimershared` | FUN_0028e988, FUN_0028cf00, FUN_00275d90 |
| `.mchudtimersharednumviewports` | FUN_00274ff8 |
| `.mcpopupmgr` | FUN_0029cb10 |
| `.txt` | not found by the key scan |

- **FUN_0029cb10**: `Offset Scaling X` f32 +0x18; `Offset Scaling Y` f32 +0x1c; `Scale` f32 +0x20; `AmbientLight` vec3 +0x430; `Light1Diffuse` vec4 +0x440; `Light1Dir` vec3 +0x450; `GlowZoom` f32 +0x45c; `GlowPos` vec2 +0x460
- **FUN_002741c8**: `Left` s32 +0x1c; `Right` s32 +0x20; `Top` s32 +0x14; `Bottom` s32 +0x18; `FadeInLength` f32 +0x24; `OnLength` f32 +0x28; `FadeOutLength` f32 +0x2c; `ScrollRate` f32 +0x30
- **FUN_00275d90**: `BlinkThreshold` f32 +0x10; `BlinkRate` f32 +0x14; `FirstPiePieceStartAngle` f32 +0x18; `PiePieceAngle` f32 +0x1c; `RegularColor` vec4 +0x20; sub-object at +0x30 (FUN_00275ea0): `<name>.Segment_Witdth`, `<name>.Segment_Height`, `<name>.Segment_X`, `<name>.Segment_Y`, `<name>.Center_X`, `<name>.Center_Y`
- **FUN_00276050**: `Scaling` f32 +0x10
- **FUN_00274ff8**: `DescScale` f32 +0x10; `MainScale` f32 +0x14
- **FUN_00279a18**: `ScreenScale` f32 +0x58
- **FUN_00279b28**: `RedColor` vec4 +0x30; `BlueColor` vec4 +0x40; sub-object at +0x10 (FUN_00279be0): `<name>.Segment_Width`, `<name>.Segment_Height`, `<name>.Segment_X`, `<name>.Segment_Y`; sub-object at +0x20 (FUN_00279be0): `<name>.Segment_Width`, `<name>.Segment_Height`, `<name>.Segment_X`, `<name>.Segment_Y`
- **FUN_0027a478**: `NumberPosX` s32 +0x34; `NumberPosY` s32 +0x38
- **FUN_0027a580**: `RedlineColor` vec4 +0x30; sub-object at +0x10 (FUN_0027a618): `<name>.Segment_Width`, `<name>.Segment_Height`, `<name>.Segment_X`, `<name>.Segment_Y`; sub-object at +0x20 (FUN_0027a618): `<name>.Segment_Width`, `<name>.Segment_Height`, `<name>.Segment_X`, `<name>.Segment_Y`
- **FUN_0027a768**: `Scaling` f32 +0x10; `NumberScaling` f32 +0x14
- **FUN_0027b130**: `sizeX` s32 iVar1 + 0x4c; `sizeY` s32 iVar1 + 0x50; `ActivePosX` s32 iVar1 + 0x60; `ActivePosY` s32 iVar1 + 100; `ActiveSizeX` s32 iVar1 + 0x68; `ActiveSizeY` s32 iVar1 + 0x6c; `transTimeLimit` f32 iVar1 + 0x74; `startAlpha` f32 iVar1 + 0x7c; `endAlpha` f32 iVar1 + 0x80; `timeLimit` f32 iVar1 + 0x3c; `delayLimit` f32 iVar1 + 0x44; `timeMultiplier` f32 iVar1 + 0x48
- **FUN_0027caf0**: `SecondXPos` s32 +0xb0; `SecondYPos` s32 +0xb4
- **FUN_0027cc28**: `OtherColor` vec4 +0x10; `OffsetX` s32 +0x20; `OffsetY` s32 +0x24; `PulseRate` f32 +0x28
- **FUN_00284cf8**: `MapScreenSize` s32 +0x40
- **FUN_00288b88**: `StandardOpacity` f32 +0x10; `TriangleZoom` f32 +0x14; `PlayerTriangleZoom` f32 +0x18; `CircleZoom` f32 +0x1c; `FlagZoom` f32 +0x20; `BackgoundColor` vec4 +0x30
- **FUN_00287a50**: `MapZoomClose` f32 +0x10; `MapMedium` f32 +0x14; `MapZoomFar` f32 +0x18; `MapZoomAutoClose` f32 +0x1c; `MapZoomAutoFar` f32 +0x20; `TriangleZoom` f32 +0x24; `PlayerTriangleZoom` f32 +0x28; `CircleZoom` f32 +0x2c; `FlagZoom` f32 +0x30; `BorderRadius` f32 +0x34; `BorderScale` f32 +0x38; `LowerZoomThreshold` f32 +0x3c; `UpperZoomThreshold` f32 +0x40; `AutoZoomSmoothing` f32 +0x44; `BackgoundColor` vec3 +0x48; `RegularBorderColor` vec4 +0x60; `CopWarningBorderColor1` vec4 +0x70; `CopWarningBorderColor2` vec4 +0x80; `CopWarningBlinkSpeedModifier` f32 +0x90; `TeamRedBorderColor` vec4 +0xa0; `TeamBlueBorderColor` vec4 +0xb0; sub-object at +0xc0 (FUN_00287d60): `<name>.Segment_Witdth`, `<name>.Segment_Height`, `<name>.Segment_Border_X`, `<name>.Segment_Border_Y`, `<name>.Segment_Mask_X`, `<name>.Segment_Mask_Y`
- **FUN_00285590**: `CheckpointIconBkgZoomMultiplier` f32 +0x10; `ActiveCheckpointBlinkSpeedModifier` f32 +0x14; `FlagBlinkSpeedModifier` f32 +0x18; `RacerIconBkgZoomMultiplier` f32 +0x1c; `PlayerColor` vec4 +0x20; `OtherHumansColor` vec4 +0x30; `OpponentColor` vec4 +0x40; `CopColor1` vec4 +0x50; `CopColor2` vec4 +0x60; `TeamRedIconColor` vec4 +0x70; `TeamBlueIconColor` vec4 +0x80; `RacerOutlineColor` vec4 +0x90; `FlagColor` vec4 +0xa0; `IconNameColor` vec4 +0xb0; `CruisingHookScale` f32 +0xc0; `CruisingHookScaleMax` f32 +0xc4; `CruisingHookColor` vec4 +0xd0; `CruisingHookColorSelected` vec4 +0xe0; `FillerScale` f32 +0xf0; `FillerScaleMax` f32 +0xf4; `FillerColor` vec4 +0x100; `FillerColorSelected` vec4 +0x110; `TokyoRaceColor` vec4 +0x120; `TokyoRaceSelectedColor` vec4 +0x130; `GarageIconScale` f32 +0x140; `GarageIconScaleMax` f32 +0x144; `GarageColor` vec4 +0x150; `GarageColorSelected` vec4 +0x160; `MoverIconScale` f32 +0x170; `MoverIconScaleMax` f32 +0x174; `MoverColor` vec4 +0x180; `MoverColorSelected` vec4 +400; `TournIconScale` f32 +0x1a0; `TournIconScaleMax` f32 +0x1a4; `TournColor` vec4 +0x1b0; `TournColorSelected` vec4 +0x1c0; `TournTypeRestColor` vec4 +0x1d0; `TournTypeRestColorSelected` vec4 +0x1e0; `TournTypeRestColorWrongCar` vec4 +0x1f0; `TournTypeRestColorWrongCarSelected` vec4 +0x200; `TournClassRestColor` vec4 +0x210; `TournClassRestColorSelected` vec4 +0x220; `TournClassRestColorWrongCar` vec4 +0x230; `TournClassRestColorWrongCarSelected` vec4 +0x240; `SideQuestZoom` f32 +0x250; `SideQuestZoomMax` f32 +0x254; `CultureClassColor` vec4 +0x260; `CultureClassColorSel` vec4 +0x2d0; `SUVClassColor` vec4 +0x270; `SUVClassColorSel` vec4 +0x2e0; `PerfClassColor` vec4 +0x280; `PerfClassColorSel` vec4 +0x2f0; `LuxuryClassColor` vec4 +0x290; `LuxuryClassColorSel` vec4 +0x300; `MuscleClassColor` vec4 +0x2a0; `MuscleClassColorSel` vec4 +0x310; `ChopperClassColor` vec4 +0x2b0; `ChopperClassColorSel` vec4 +800; `SportBikeColor` vec4 +0x2c0; `SportBikeColorSel` vec4 +0x330; `nonCurrentSQ` vec4 +0x340; `nonCurrentSQSelected` vec4 +0x350; `ActiveCheckointColor` vec4 +0x380; `InactiveCheckointColor` vec4 +0x390; `LastCheckpointColor` vec4 +0x3a0; `LastLapCheckpointColor` vec4 +0x3b0; `SecondNextCheckointColor` vec4 +0x3c0; `RegularHeightBkgColor` vec4 +0x3d0; `DifferentHeightBkgColor` vec4 +0x3e0; sub-object at +0x3f0 (FUN_00285ec8): `<name>.Left`, `<name>.Bottom`, `<name>.Width`, `<name>.Height`; sub-object at +0x3f4 (FUN_00285ec8): `<name>.Left`, `<name>.Bottom`, `<name>.Width`, `<name>.Height`; sub-object at +0x3f8 (FUN_00285ec8): `<name>.Left`, `<name>.Bottom`, `<name>.Width`, `<name>.Height`; sub-object at +0x3fc (FUN_00285ec8): `<name>.Left`, `<name>.Bottom`, `<name>.Width`, `<name>.Height`; sub-object at +0x400 (FUN_00285ec8): `<name>.Left`, `<name>.Bottom`, `<name>.Width`, `<name>.Height`
- **FUN_0028bfe8**: `ScreenSize` s32 +0x38; `ActivePosX` s32 +0x54; `ActivePosY` s32 +0x58
- **FUN_0028c140**: `RegularColor` vec4 +0x10; `InvertedColor` vec4 +0x20
- **FUN_00293df0**: `FieldOfView` f32 +0x10; `HeadlightsScaleFactor` f32 +0x1c; `HeadlightsNearClippingDist` f32 +0x14; `FarClippingPlane` f32 +0x18; `YAxisScaleFactor` f32 +0x20; `RegularHeadlightColor` vec4 +0x60; `CopColor1` vec4 +0x70; `CopColor2` vec4 +0x80; sub-object at +0x30 (FUN_00293fb0): `<name>.Segment_Witdth`, `<name>.Segment_Height`, `<name>.Segment_Frame_X`, `<name>.Segment_Frame_Y`, `<name>.Segment_Mask_X`, `<name>.Segment_Mask_Y`; sub-object at +0x48 (FUN_00293fb0): `<name>.Segment_Witdth`, `<name>.Segment_Height`, `<name>.Segment_Frame_X`, `<name>.Segment_Frame_Y`, `<name>.Segment_Mask_X`, `<name>.Segment_Mask_Y`
- **FUN_00297608**: `BlendColor` vec4 +0x30
- **FUN_0028cf00**: `LowerHighlightThreshold` f32 +0x30; `UpperHighlightThreshold` f32 +0x34; `HighlightTurboColor` vec4 +0x10; `HighlightBurnoutColor` vec4 +0x20; sub-object at +0x38 (FUN_0028d008): `<name>.Segment_Witdth`, `<name>.Segment_Height`, `<name>.Segment_Background_X`, `<name>.Segment_Background_Y`, `<name>.Segment_TurboBar_X`, `<name>.Segment_TurboBar_Y`, `<name>.BarActualHeightInPixels`, `<name>.BarOffsetFromBottom`; sub-object at +0x58 (FUN_0028d008): `<name>.Segment_Witdth`, `<name>.Segment_Height`, `<name>.Segment_Background_X`, `<name>.Segment_Background_Y`, `<name>.Segment_TurboBar_X`, `<name>.Segment_TurboBar_Y`, `<name>.BarActualHeightInPixels`, `<name>.BarOffsetFromBottom`
- **FUN_0028e988**: `LowerHighlightThreshold` f32 +0x30; `UpperHighlightThreshold` f32 +0x34; `ExtraTimeFadeOutStart` f32 +0x38; `ExtraTimeFadeOutDone` f32 +0x3c; `RunningOutOfTimeColor` vec4 +0x10; `ExtraTimeColor` vec4 +0x20
- **FUN_0029ad18**: `ZoneBarColorActive` vec4 +0x10; `FlashRate` f32 +0x20; sub-object at +0x24 (FUN_0029add8): `<name>.Segment_Witdth`, `<name>.Segment_Height`, `<name>.Segment_Background_X`, `<name>.Segment_Background_Y`, `<name>.Segment_TurboBar_X`, `<name>.Segment_TurboBar_Y`, `<name>.Segment_Canister_X`, `<name>.Segment_Canister_Y`, `<name>.BarActualHeightInPixels`, `<name>.BarOffsetFromBottom`
- **FUN_002928f0**: `OtherColor` vec4 +0x10; `OffsetX` s32 +0x20; `OffsetY` s32 +0x24; `PulseRate` f32 +0x28

### Remaining HUD tune types

- `.hudhud` (`hudHud`, per player layout): `anchor.<name>..X|Y.RelativePosBetweenTwoSides` f32 +0 /
  `.MinDistToSide` s32 +4 / `.MaxDistToCloserSide` s32 +8 per anchor axis (FUN_00272DA0; anchors above).
- `.hudsplashimage` / `.hudsplashtext` / `.hudsplashtranslatedtext` / `.hudsplashdynamictext`: an `anim` block
  (FUN_00297F98): `AnimStartOffset` +0x3C, `AnimLength` +0x40, `Height` +0x44 (f32), and four ramps `FadeIn` +0x0C,
  `FadeOut` +0x18, `ScaleIn` +0x24, `ScaleOut` +0x30, each `StartValue` +0, `EndValue` +4, `AnimLength` +8
  (FUN_00297B28); plus `BlendColor` (FUN_00297608) for the text types.
- `.hudnitroshared` (`hudNitroShared`): `SinglePlayer.` / `MultiPlayer.` blocks (FUN_0028B478): `Segment_Width` +0,
  `Segment_Height` +4, `Segment_NitrBar_X` +8, `Segment_NitroBar_Y` +0xC, `BarOffsetFromBottom` +0x10,
  `BarActualHeightInPixels` +0x14 (s32; note the code's own spellings). The `.hudnitrosharedm` variant's
  `Segment_Background_X/Y` keys are not registered and are ignored.
- `.hudturningindicator` / `.hudturningindicatorshared`: their keys (`left_primary_arrow…`, `FadeInAngle`, …) do not
  occur in the executable: these files are not read.
- `tune/hud/hookmanImageMap.txt` (`HookmanImageMapper`, FUN_0028D5D0): `hookmen_count n`, then n × `ImageEntry
  <texture> <k> <hookman name>…` (texture resolved by FUN_0028DE80; up to k hookman names per entry) — the career map
  illustrations per hookman. `raceinfotextures.txt` (`num_textures:` / `num_movieTextures:` lists of `navsys_…`
  textures) belongs to the navigation screens (X-16); its reader is not located by direct address.

## Lap counter (hudLapCounter, update FUN_0027C7A8, draw FUN_0027B860)

Tunes: `tune/hud/dynamic/lap_counter_<n>_player_game-player_<i>.hudlapcounter` (`PosX`, `PosY`, `SecondXPos`,
`SecondYPos`) and the shared `lapcounter.hudlapcountershared` (`OtherColor`, `OffsetX` −177, `OffsetY` −28,
`PulseRate` 15). Fonts `spaceout-bold` (+0x90) and `fe_font_01_pal` (+0x94); strings through the localisation table
(FUN_002BE4C0 on 0x6BE860).
- Setup FUN_0027B5A8: +0x98 = race laps (+0x664), current lap +0xA0 = +0xA4 = 1, best lap +0xBC = −1, the lap-time
  history +0xC0..+0xD0 cleared, +0xD4 = the number of history rows (1; for race type 21 the lap count capped at 5),
  +0x9C = shown (cleared for race types 0..3, 10, 11, 15, 18, and for others with one lap; type 21 always shown).
- Update FUN_0027C7A8: +0xA0 = laps − (racer +0x14 − 1) while laps remain; a new lap shifts the history (+0xC0 ←
  …) and starts the pulse +0xE4 = π; +0xC0 = the race clock − the lap start (racer +0x18) while racing, else the
  last lap time (+0x20); +0xDC / +0xE0 = the racer's best lap (+0x60 of the record) and a 3 s show timer when it
  changes.
- Draw (normal races): the running lap time (FUN_0027C3E0: `%c%i:%02i:%02i` minutes:seconds:hundredths, sign
  `+`/`-` when signed, green (0.2, 1, 0) for negative / red (1, 0, 0.2) for positive deltas, capped at 99:59:99),
  then `LAP` in `spaceout-bold` at (+0x10, +0x14), the lap number `%d` in `fe_font_01_pal` with the element colour
  (+0x40..+0x4C) scaled by the pulse, and ` /%d` (laps) offset by the shared `OffsetX` / `OffsetY` plus the
  previous text's width; then the best-lap flash (+0xDC for +0xE0 s): FUN_0027C3E0(+0xDC, alpha min(+0xE0, 1), …,
  signed) one line below the lap time, so +0xDC is shown as a signed delta (green below 0, red above). Then, when
  +0xD8 is set (cleared on use), splash 15 (the dynamic text) gets string 0x643C01 formatted with a 3-character
  prefix (0x643BFE) and is queued unless already up; when +0xD9 is set (cleared) and a lap is counted (+0xA4 > 0), it
  gets string 0x643C1D formatted with `%s%s` and the racer's best lap (race record +0xBC of racer +0x0C, 0xA4 bytes)
  as `%d:%02d:%02d` (capped at 99:59:99). The update FUN_0027C7A8 writes them (traced 2026-12-06): +0xDC = the
  racer record's +0x60 (race +0x98 + racer · 0xA4), restarting +0xE0 = 3 s when it changes (and +0xDA, the record's
  byte +0, is clear), else +0xE0 −= 1/60 down to 0; +0xD8 = 1 on the frame the lap shown (+0xA0) reaches the race's
  laps (+0x98) and differs from the last (+0xA4), outside race type 21 (the final-lap message); +0xD9 = 1 when the
  racer's best lap (record +0x24) changes, outside type 21 (the best-lap message). Record +0x60 is the split delta
  (race.md "Circuit lap"), written only by the autocross class (type 21), so the flash shows only there. Splash 15
  is `splash_hookman_wide` (dynamic text, channel 0, 100 characters, `smallspace`, no sound; FUN_00295830). The two
  messages are ported ("Final Lap" / "Best Lap:  m:ss:hh", `main.rs` `lap_text`). Race type 21 (autocross) draws `LAP TIMES`
  and a list of +0xD4 rows instead, each the lap time history entry coloured green when it beat the race record
  (race +0x12E0) and red otherwise, the newest row pulsing (scale 0.75..1 by +0xE4/π).
- Placement: the element is created at manager +0x58 (FUN_0027B3E8, vtable 0x625D48, setup slot +0x48 =
  FUN_0027B5A8) and set up with anchor 5 (`rightStatsGrp`, table 0x615BE8). Its keys: `PosX` / `PosY` → +0x20 /
  +0x24 (FUN_00279410), `SecondXPos` / `SecondYPos` → +0xB0 / +0xB4 (FUN_0027CAF0); FUN_0027CA88 resolves +0xA8 /
  +0xAC = anchor (FUN_00272880 → FUN_00272D20) + the second position. Shared keys (FUN_0027CC28): `OtherColor`
  +0x10, `OffsetX` +0x20, `OffsetY` +0x24, `PulseRate` +0x28; views (`lap_counter_views_<n>`): `DescScale`
  +0x10, `MainScale` +0x14. The text is drawn through a text box at element +0x50 (FUN_002BB7C8; FUN_0027C9F8
  sets +0x60 = 300, +0x68 = 200 and flag bits 0x83 cleared, 4 set) by FUN_002BC8A0, measured by FUN_002BD9F0.
  In the shipped single-player layout `rightStatsGrp` resolves to the left (x 0.14 → 89) while `PosX` is −152,
  and the base positioning FUN_00279378 (vtable +0x20 chain) sets +0x10 / +0x14 = anchor + (PosX, PosY), i.e.
  about (−63, 64) in the 512 × 448 frame; the box (+0x1C / +0x20 the character range, +0x24 the monospace cell,
  +0x38 the colour, bit 7 of +0 monospace) right-aligns the text in its width 200 ("HUD text boxes"). The lap
  number's colour +0x40..+0x4C is the HUD colour (vt+0x3C, as every element).
- Placement: the manager setup (0x271A50..0x271C14) passes anchor 4 (`leftStatsGrp`) to the elements at +0x48
  (mcHudTimer), +0x4C (mcHudClock), +0x54 (rank display), +0x5C and +0x64, and 5 (`rightStatsGrp`) only to the lap
  counter at +0x58 (FUN_0027B3E8, tune name `lap_counter`); the anchor slots follow the name table 0x615BE8
  (FUN_00272C58). Text reaches the screen in frame pixels (FUN_0052B1E8 adds DAT_0070E5B8 = 2048 − W/2, FUN_00528F50,
  as the sprite path FUN_0052A6B8), but through the element's text box, which right-aligns it: see "HUD text boxes".
  With FUN_0027C9F8's box (width 200, right) the `LAP` text at +0x10 = 89 − 152 ends at x 137. Ported (`hud.rs`
  `RaceText`): the lap time, `LAP`, the lap and ` /laps`, and type 21's `LAP TIMES` list with the split flash
  (2026-12-06, `RaceText::draw_lap_times`). The views file is loaded by the setup FUN_0027B5A8 as
  `lap_counter_views_%d` with the player count (4 for 3), and `lap_counter_views_1` exists (DescScale 0.455,
  MainScale 1.005), so the single-player lap counter uses those, not the constructor's 0.5 / 1.0.
- Type 21 exactly (FUN_0027B860 / FUN_0027C3E0, traced 2026-12-06): `LAP TIMES` (OtherColor, DescScale) at (+0xA8,
  +0xAC + 12), then +0xD4 rows: row i shows history[shown − i − 1] (lap order; an index outside 0..shown draws 0 in
  OtherColor at alpha 0.4), green (0.2, 1, 0) when at or below the target or showing the same time, else red (1, 0,
  0.2), alpha 0.4; with p = +0xE4 / π, the previous lap (index 1, or every row once finished) at MainScale · (0.75 +
  0.25p) blended toward the element colour by p, the running lap (index 0) at MainScale · (1 − 0.25p) by 1 − p, the
  rest at MainScale · 0.75. FUN_0027C3E0(t, alpha, scale, …, signed, colour): `%c%i:%02i:%02i` of |t| (99:59:99 cap)
  with a space, or `+` / `-` when signed (`%c%2i:%02i` under a minute), in the given colour (signed: green below 0,
  red otherwise) with alpha × the alpha argument; it returns the measured height. The flash (+0xE0 > 0) follows the
  rows at their last height counted twice, signed, alpha min(+0xE0, 1), MainScale.

## Splashes (splash manager `splashscrmgr`, HUD manager +0x50)

- Constructor FUN_00295830: 30 splashes at +0x0C.. (+0x84 = enabled, +0x88 = a y offset, 0x32 with two local players
  on one machine). 0..3: image splashes (vtable 0x626878, FUN_00297170) `msg_1`, `msg_2`, `msg_3` and `msg_go` (or
  `msg_go_es` / `_fr` / `_de` / `_it` / `_jp` by the language DAT_00619AF8 = 1 / 2 / 3 / 4 / 6) with the tunes
  `splash_start_1` / `_2` / `_3` / `_go` (`.hudsplashimage`), channel 0, each with a sound object (+0x40) from the
  HUD sound table DAT_006B50C0 (+0xEC for the digits, +0xF0 for GO). 4.. are text splashes (FUN_002977C8 /
  FUN_00297658 with the font `smallspace`: target time, lose the cops, time changed, win / lose, finished, hookman,
  flag messages, pickup, prepare, win race, music, team flags, elimination, race announcement, collectable).
- Queue FUN_00296758(mgr, index, text, simultaneous), only while the manager is enabled (+0x84): the channel record is
  mgr + 0x8C + channel·0xAC (channel = splash +0x10): ten 0x10-byte entries (splash, its vt+0x38 value, a text copy,
  the simultaneous byte), +0xA0 the tail, +0xA4 the slot before the head, +0xA8 the count. A splash not yet in the
  ring (FUN_00296B00 scans the count entries after +0xA4) is reset (vt+0x34); one already there is added again
  without a reset. When the ring is full (FUN_00296A20: count = 10) its oldest entry is dropped (+0xA4 advanced,
  count − 1, vt+0x3C on it). Then the entry is added at the advanced tail (FUN_00296C98, copying the text). Per frame FUN_00296390 runs each channel:
  the head entry's update (vt+0x28 → the animation's FUN_00297CB0) and, while it is not finished, its draw (vt+0x2C);
  a finished entry is popped (vt+0x3C, vt+0x34) and the next starts; entries flagged simultaneous run together.
- Animation (vtable 0x626760, constructor FUN_00297C00, keys FUN_00297F98): FadeIn +0x0C, FadeOut +0x18, ScaleIn
  +0x24, ScaleOut +0x30 (start, end, length; constructor 0.1, 1, 1), AnimStartOffset +0x3C (0), AnimLength +0x40 (3),
  Height +0x44 (0.5), time +8, played +0x48. Update: time += the race state's step (+0x10) unless paused; finished
  once time ≥ length + offset. u = time − offset: past 0.1 (DAT_00615C3C) the sound plays once; u < 0 → alpha 0,
  scale 1; else alpha = FadeIn's ramp up to its length, FadeOut's ramp after length − its length, FadeIn's end
  between; the scale likewise with ScaleIn / ScaleOut. The position is (viewport x + w / 2, viewport y + h · Height)
  (DAT_0070E50C +0x16C..; with more than one player and Height < 0.272 the height becomes 0.272).
- Image draw FUN_00297260: the texture's own size (+0x88 / +0x8A) × the scale, centred there (+ the manager's y
  offset), corners truncated to whole pixels, UVs (0, H) → (W, 0) (the HUD textures are stored upside down), colour
  (1, 1, 1) with alpha (a·255 + 1) >> 1 of 0x80, normal blend (FUN_00296FB8). The y offset reaches the image draw as its third argument
  (FUN_00296390 passes +0x88 to every splash's vt+0x2C); the constructor sets it to 50 when FUN_004B7138 (the local
  player count) is 2 and FUN_004B7218 (network) is clear (0x29632C..0x296350). The text draw FUN_002978E0 does not
  read it. Each local player's HUD has its own manager, and the countdown FUN_003ED650 queues its splashes on every
  local player's.
- The sound objects (FUN_00449AF8 on a DAT_006B50C0 entry, group = the sound manager's +0x28, FUN_0044A868): the
  table is `tune/audio/common.txt`'s `Name` lines in order (FUN_002044F8), so +0xEC / +0xF0 are entries 59 / 60,
  `kAudSfx_TimeCountdown` HUD_COUNTDOWN and `kAudSfx_TimeGo` HUD_COUNTDOWN_GO, in the HUD bank `Hud_MC3`
  (FUN_00207248; `Hud_MC3_LM` when DAT_00619B10 +0x108 is set). FUN_00449AF8 constructs the object in place (the
  splash's own +0x40 / +0x44), so each local player's HUD manager has its own voices: FUN_00297090 stops (vt+0x20)
  and plays (vt+0x10) only that splash's, and a message queued on every HUD (the countdown) plays once per HUD.
- Text splashes: the base FUN_002974C0 (vtable 0x626830, a text box at +0x50); the dynamic text class (vtable
  0x6267A0, FUN_002977C8: text buffer +0x90 of n characters, font +0x94 with FUN_002BDB20(font, 1), text set by
  FUN_00296B80 (bytes) / FUN_00296BA8 (wide)) and the translated text class (vtable 0x6267E8, FUN_00297658: a string
  id resolved through FUN_002BE850, drawn by FUN_002BE880). The registration FUN_00297608 adds `BlendColor` +0x30.
  Draw FUN_002978E0: FUN_00297500 sets the box (origin 0, width / height the frame, flags bit 1 only, colour
  +0x30..+0x3C packed with alpha (a·255 + 1) >> 1, scale +0x20); measure; box width = measured width − 1, flag 1
  (centred); draw from (x − w / 2, y − h / 2). The animation writes +0x3C (the fade) and +0x20 (the scale) and keeps
  the colour's RGB. The mover animation (vtable 0x626740, FUN_00298110 / update FUN_00298210, keys FUN_00298658:
  `MoveToPositionLength` +0x44, `MoveToTimerLength` +0x48, `SrcOffsetX/Y` +0x4C / +0x50, `DestOffsetX/Y` +0x54 /
  +0x58) slides in from the source offset (sin ease) and out to the destination offset (cos ease). Exactly
  (FUN_00298210, traced 2026-12-06): t += the race state's step unless paused; done at t ≥ `AnimLength` +0x40 (no
  start offset); fade / scale as the standard ramps; centre (viewport x + w/2, viewport y + h · `Height` +0x3C);
  while t < `MoveToPositionLength` the position is centre + src · (1 − sin(u·π/2)), u = t / that; after `AnimLength`
  − `MoveToTimerLength` it is centre + dest · (1 − cos(u·π/2)) (u ≥ 1 → dest); the splash's sound 0 (+0x40) plays on
  the first update (t ≤ FadeIn length / 2) and sound 1 (+0x44) on entering a move phase. Splash 8 is the mover
  `splash_time_changed` (10 characters, sounds 29 / 30 HUD_TIME_ADD_APPEAR / _DISAPPEAR), queued by FUN_003F4B40
  with `%i` (local timed races) or `+%i` (global) for a whole-second bonus > 0 while the racer has not finished.
  Ported (`Mover`, splash 8); each text splash now takes its own `BlendColor`. No shipped `.rac` uses a timed race
  type (the 1,856 files: cp_ordered 854, hookman_cruise 226, tag 182, paint 144, capture_the_flag 142, follow 80,
  cp_unordered 80, frenzy 72, ordered_track 24, autocross 24, roam 18, bomb_tag 6), so the splash needs a session
  that sets a timed type; it was not seen on screen.
- Result splashes (FUN_003F4D10, one machine): won (race vtable +0x140) → 9 `rw_1_pl` (`hud_lost_cops_and_won` for
  type 16; none with race +0x12D1); else → 10: racer +3 clear → 27 `hud_lose_on_elimination`; racer +1 set →
  `hud_arrested`; finish time 0 → `hud_time_up`; type 16 → 22 `hud_brought_cops_and_lost`; else (race +0x12D1
  clear) the place (racer +0x10): `rw_2_pl`, `rw_3_pl`, or `rw_gre4_pl` formatted with it (FUN_00435D68). Splash 9
  and 10 sounds: DAT_006B50C0 +0x84 / +0x80 = entries 33 / 32, HUD_YOU_WIN / HUD_YOU_LOSE.
- The splashes by manager index (FUN_00295830; the third constructor argument is the channel, tunes in
  `tune/hud/dynamic/<name>.hudsplash{image,dynamictext}`): 0..3 the countdown images; 4 `splash_target_time` (mover,
  channel 1, 40 characters); 5 / 6 `hud_lose_cops` and 7 `hud_lost_cops` (the translated class, tune
  `splash_start_lose_cops`, sounds +0x58 / +0x38 / +0x3C; queued for the cop race, type 16, at GO (FUN_003EDF18) and
  by its class update 0x3F94C8, unless 5 / 6 / 7 is already in the ring, FUN_00296A50); 8 `splash_time_changed`;
  9 / 10 `splash_player_winlose`; 11..13 `splash_player_finished` (channel 1, sound +100 `HUD_PLAYER_FINISHED`; 11 ported 2026-12-22, race.md "Finished message"); 14 `splash_hookman`;
  15 `splash_hookman_wide` (the lap counter); 16 / 17 `splash_hookman_timer` (channels 1 / 0); 18..20
  `splash_flagmsg_big` (movers, sounds +0x44 / +0x4C / +0x48); 21 `splash_pickup` (FUN_002DBE58, powerups); 22
  `splash_prepare` (mover, sound +0x68: `Prepare_To_Race`, `CC_RaceToRaceStart_won` / `_lost`, career race
  challenges FUN_003E7950..); 23 `splash_winrace`; 24 `splash_music` (channel 2, 100 characters); 25 / 26
  `splash_flagmsg_team` / `_blue` (movers, channel 1); 27 `splash_lastman_elimination` (FUN_003F8BA0); 28
  `splash_race_announcement` (mover; `CC_one_shot_race_missed`, FUN_003E60D0 / FUN_003E6BF8); 29
  `splash_collectable` (FUN_00397EC8).
- Channels: FUN_00296390 runs channels 0, 1, 2 in turn each frame, each with its own ring, so splashes on different
  channels show together. Its second argument is the draw flag (vt+0x2C's fourth, FUN_002978E0 draws the text only
  when it is set): the HUD passes 0 or 1 by its state (DAT_00619958 +4; e.g. 0x2725FC passes state ≠ 3), and channel
  2 draws also when that state is 3. FUN_00296968(mgr, index) empties the splash's channel (every entry dropped with
  vt+0x3C, the ring reset); the song title (24) and `splash_winrace` (23) queuers call it first.
- Song titles (FUN_001ADA78, from FUN_001AD628 (the next random song) and FUN_001AD7B8 (MUSIC_UP / MUSIC_DOWN)
  unless the music manager's +7 is set, which only the race-over handler FUN_001AD350 does): with the player's HUD
  present, the playing list's path for the index (FUN_001AD9A0 → the playlist's vt+0x18; nothing when the stream
  object exists and its volume, vt+0x28, is below 0.0001) has its first `\` (else its first `/`) made `_`, then
  its next `\` made `_` (else the text cut at the next `/`), and that id's string (e.g.
  `music_Dancehall_BeenieMan_Dude`: "Dude" / "by Beenie Man feat. Ms. Thing" on two lines) goes to splash 24; index −1
  gives `music_Off` ("Music Off"). All 113 songs of `sd.play` have their id in `mcstrings01`. Without the HUD (the
  front end) the string goes to the front end's music widget DAT_006179B0 (FUN_00335BC8) instead.
- Ported (`hud.rs` `Splashes`, `splash_spans`, `splash_channel`, `splash_sounds`; `sound::title_id`): the four
  countdown images and the result splashes 9 / 10 with their sounds, splashes 8 and 15, and the song title 24 on
  channel 2, each channel replayed apart from the queue times; the other text splashes are open (GU-61).

## Rear-view mirror (hudRearViewMirror, anchor 3 `rearviewMirror`, vtable 0x626598)

- Setup FUN_00292CA0: tune `mirror_<n>_player_game-player_<i>.hudrearviewmirror` (PosX −113, PosY −2 → about
  (143, 394): bottom centre), views `mirror_views_<n>` (FUN_00294120: scale +0x10 = 1.0; no `_1`), textures
  `hud_rvmirrors` (+0x38 and +0x3C), `hud_rvmirror_lights` (+0x40), `hud_rvmirror_light` (+0x44), a viewport
  (FUN_0052A358 → +0x34) set by FUN_00293C08: perspective FUN_005311F0(FieldOfView (degrees, full vertical), W / H,
  0.1, FarClippingPlane) and the rectangle (Pos, W · scale, H · scale). +0x51 = 1 unless one player and (no AI racers
  or the session's race type is 0 or 1). Shared `mirror.hudrearviewmirrorshared` (FUN_00293DF0): FieldOfView +0x10,
  HeadlightsNearClippingDist +0x14, FarClippingPlane +0x18, HeadlightsScaleFactor +0x1C, YAxisScaleFactor +0x20,
  RegularHeadlightColor +0x60, CopColor1 +0x70, CopColor2 +0x80, the `SinglePlayer.` / `MultiPlayer.` segments
  (+0x30 / +0x48: W, H, Frame X / Y, Mask X / Y).
- Draw FUN_00292E30 (when +0x28 and +0x29): nothing when the player's mirror option (FUN_004BD9E0: options 0x6E0398
  +0x298[player], reset to 2 by FUN_004BC790) is 1, or 2 with +0x51 clear. The frame sprite (Frame X / Y, normal
  blend, v flipped), then the mask sprite (Mask X / Y) with FUN_0052ECB8(0xE) (GS 0xA8: Cs · FIX) and only alpha
  written (FUN_0052EF40(0, 1)), then in the mirror viewport with FUN_0052ECB8(0xB) (GS 0x58: Cs · Ad + Cd) the
  lights: the camera at the player car's position (y × YAxisScaleFactor) with rows (−f.z, 0, f.x), (0, 1, 0),
  (f.x, 0, f.z), f the car's −z row in x / z normalised: it looks backwards, mirrored. FUN_002933F0 for each AI
  racer (DAT_00618B68, 0x470-byte records, unless hidden (+0x78 vt+0x34: the racer path's byte +0x1C4, 0x5C8170, set by its vt+0x4C FUN_00414C40 (from each racer update
  FUN_00403450) once the racer's race record (race +0x5B8 + path +0x1C0 · 0x60) +0 is set, i.e. once finished;
  always 0 for the cop path, 0x5C7BF8) or its car state is 4, the Stealth powerup, abilities.md): kind 0, or for a cop (+0x84 = 3) in pursuit (path
  vt+0x30 ≠ 0, else kind 0) with the siren on 1 / 2 by the siren timers (+0x29C +0x38 / +0x3C), + 3 for a vehicle type 2
  (FUN_002C31D8: +0x3814); FUN_00293658 likewise for the other local players. FUN_00293828: kinds 0 / 3 closer than
  HeadlightsNearClippingDist (x / z) are skipped; the car's matrix rows × HeadlightsScaleFactor (FUN_002408F8),
  y × YAxisScaleFactor; the quad (1, −0.5, 0), (1, 0.5, 0), (−1, −0.5, 0), (−1, 0.5, 0) with UVs (0, 0), (0, 1),
  (1, 0), (1, 1), texture `hud_rvmirror_lights` (kinds 0..2) or `hud_rvmirror_light` (3..5), colour Regular / Cop1 /
  Cop2 (RGB halved to 0x80, alpha (a·255 + 1) >> 1). The strip goes through FUN_00530200: MSCAL 2 (program 18's
  matrix set-up) and MSCAL 0 (its batch, 0x5F → 0x213), then program 20, whose clipper (0xA1, 0x24F) cuts every
  triangle that crosses the frustum (corrected 2026-12-20: VU program 2, which drops such geometry, is another
  drawer's). Ported (`hud.rs` `Mirror`, GU-62).

## HUD text boxes

FUN_002BC8A0(x, y, sx, sy, font, text, box, measure, …) with a box (element +0x50: flags +0, origin +4 / +8, +0x10,
+0x14, width +0x18, scale +0x30 / +0x34, colour +0x38): the pen starts at (box +4 + 0.499, box +8 + 0.499) from
(x − h, y − h), h = 0.5 unless the font's +0x60 is set (FUN_002BDB20); sizes are × the box scale. Each glyph's pen x
is kept in 1/16 pixels; a line's width is the last glyph's whole pen x + scale · (w + b) (glyph bytes +6, +9). Flag
4 shifts every glyph of a line by (width +0x18 − line width), else flag 1 by half that (right / centred); flag 8 wraps
at +0x18 (back to +0x14). The measure FUN_002BD9F0 runs the same pass with `measure` = 1 and returns box +0x28 = the
widest line's right end after the shift and +0x2C = (last line y + font +0x38 + font +0x3C) · sy + sy. The HUD
elements' boxes: timer FUN_0028E830 (width 140, right), clock FUN_00274E58 then its draw (250, centred), rank display
FUN_002927D8 (140, right), lap counter FUN_0027C9F8 (200, right). Ported in `font.rs` (`Font::layout_box`).

## Rank display (hudRankDisplay, manager +0x54, vtable 0x6264D0: setup FUN_00291B78, draw FUN_00291D78)

- Anchor 4, `rank_display_<n>_player_game-player_<i>.hudrankdisplay` (PosX −128, PosY 24), shared
  `rankdisplay.hudrankdisplayshared` (OtherColor +0x10, OffsetX +0x20, OffsetY +0x24, PulseRate +0x28), views
  `rank_display_views_<n>` (constructor FUN_002929A0: DescScale 0.5, MainScale 1.0; no `_1` file). Fonts
  `spaceout-bold` (+0x90) and `fe_font_01_pal` (+0x94).
- +0x98 the racer count: in single player (FUN_004B7218() = 0) DAT_0070E584 +0x28 once; otherwise the active local
  players; with DAT_00619B10 +0x46 race +0x12E4. Nothing for race types 0..3, or with one racer.
- Checkpoint races (FUN_004B9E98: 4..9, 19, 21, 22), not 21: `POS` (OtherColor, DescScale) at the position; the place
  (racer +0x10, `%d`, fe_font_01_pal, the element colour) below it at MainScale, + sin(DAT_00615C34) · 0.5 while that
  phase is ≥ 0 (a place change sets it to 0; each draw adds PulseRate · 0.01; at π it becomes −1; it starts at −1);
  ` /%d` (the count, OtherColor, DescScale) at + (OffsetX, its own height + OffsetY). Type 17 (destroy) draws `DES`,
  FUN_003E04E0 and ` /%d` (count − 1). Ported but type 17.
- The place comes from FUN_003DBD20 (race.md "Live place").

## Drop counter (hudDropCounter, manager +0x5C, anchor 4 `leftStatsGrp`, vtable 0x625A58)

- Setup FUN_00278258 (vt+0x48): views `drop_counter_views_<n>` (the clock's views class 0x625830, constructor
  FUN_00274FA8: DescScale 0.45, MainScale 1.0; no `_1` file), font `spaceout-bold`, the label by race type: 20 paint
  `Painted`, 13 tag / 18 frenzy `Points`, else `Drops` (string lookups FUN_002BE4C0). `drop_counter_<n>_player_game-
  player_<i>.huddropcounter` PosX −146, PosY 22; `dropcounter.huddropcountershared` RegularColor.
- Draw FUN_002783D0: only for race types 10, 11, 13, 15, 18, 20. The value is the racer's score (+0x40), or the team's
  with session +0x24. The box FUN_00278DA0: width +0x68 = 200, flag 4 (right). The label (DescScale), then the number
  (MainScale): `%d/%d` with race vt+0x104 (frenzy: the target +0x13E4), or `%d/%s` (0x643411) with the character 0x221E (∞) when vt+0x104 is 0;
  paint shows both teams, tag's network game the leader. Colour: the element colour. **The shared pen** (corrected
  2026-12-14; the earlier note drew every text at the element position): the texts go through the one box +0x50,
  whose pen +0x54 / +0x58 is zeroed before the label only. The box constructor FUN_002BB7C8 sets the flags 0xF02 and
  FUN_00278DA0 keeps 0x100 (& 0xFFFFFF7C | 4 = 0xF04), so after each text FUN_002BC8A0 writes the pen back as x 0,
  y (int)(y + 0.499) + the font's line height (+0x28): the label on line 0, the number on line 1 and paint's other
  team on line 2. A glyph's position is scale · (pen + its offsets) from the element position (−0.5), so each line
  sits at its own text's scale · the pen; the right alignment shifts by 200 − the line's end, which includes the
  pen's x, so x does not move. Ported (`hud.rs` `RaceText::draw_points`, frenzy, tag, capture the flag, paint).

## Race timer and clock (mcHudTimer manager +0x48, mcHudClock +0x4C)

- Both anchor 4 (`leftStatsGrp`), tunes `timer_<n>_player_game-player_<i>.mchudtimer` / `.mchudclock` (PosX, PosY;
  single player (−66, −5) / (−139, −4) → about (342, 33) / (269, 34)), the font `spaceout-bold` (FUN_002BB830
  0x6452CB / 0x643011), text `%i:%02i:%02i` = minutes, seconds % 60, hundredths % 100 (each truncated; 99:59:99 from
  100 minutes) at the element position +0x10 / +0x14. The views objects `timer_views_<n>` (n = player count, 3 → 4;
  there is no `_1`) keep their constructor values for one player: the timer's (FUN_0028EA78) +0x10 = 1.0, the
  clock's (FUN_00274FA8) DescScale +0x10 = 0.45, MainScale +0x14 = 1.0. The element colour +0x40 is the HUD colour
  (vt+0x3C FUN_0028E2B8 / FUN_00274D88: bytes / 255, as the nitro bar). The text colour +0x88 packs the colour with
  alpha ((a·255) + 1) >> 1 of 0x80. FUN_002BDB20(font, k) sets the font's +0x60 (k = 0: draw from x − 0.5,
  y − 0.5); the timer's setup passes 1, the clock's (later) 0.
- Timer (vtable 0x6263F0: setup FUN_0028E1B8, draw FUN_0028E380): only while the race is timed (+0x690). The value
  is the racer's time left (+8), 0:00:00 below 0.01. Colour: RunningOutOfTimeColor (`timer.mchudtimershared`
  +0x10) at or below LowerHighlightThreshold (+0x30), blending to the element colour at UpperHighlightThreshold
  (+0x34). When racer +4 is 1 (set by each time bonus, 0x3F4004; cleared for every local player's racer, race +0x5BC list,
  at the start of each race update FUN_003F4AC0 by FUN_003DD108, so it lasts the bonus frame) the flash clock +0x98
  restarts; it adds the frame
  step (DAT_00619DB8 +0x10) unless paused, and below ExtraTimeFadeOutDone (+0x3C) the colour is ExtraTimeColor
  (+0x20), fading back to the timer colour from ExtraTimeFadeOutStart (+0x38).
- Clock (vtable 0x6257E0: setup FUN_00274480, draw FUN_002745E8): not in timed races nor types 0..3. The value is
  the race clock (race state +0xC), or the racer's finish time (+0xC) once racer +0 is set, 0:00:00 below 1e−8, in
  the element colour at MainScale. Type 13 shows race +0x12DC − the clock while race +0x12C4 is −1 (else −clock),
  hidden at ≤ 0; type 21 shows `TARGET TIME` (race +0x12E0) and, when FUN_004B7138() = 1, `PERSONAL BEST`
  (+0x12E4), labels in the clock shared RegularColor at DescScale. Exactly (FUN_002745E8, traced 2026-12-06): both
  fonts `spaceout-bold` (FUN_00274480); `TARGET TIME` (RegularColor of `clock.mchudclockshared`, DescScale) at the
  position, then, when the personal best is above 0, the target (element colour, MainScale), `PERSONAL BEST` and the
  personal best, else the target, each line below the last by its measured height (the box centred, as the clock's).
  Ported (`hud.rs` `RaceTimers`; type 13 with the tag race, race.md "Tag", 2026-12-14).

## Textures in the HUD colour (traced 2026-12-22)

FUN_00271E30 also recolours textures (FUN_002790E8): a palette entry whose green is above both red and blue by at least
0x11 becomes HUD colour · green / 255, its alpha scaled the same way. It is applied to the speedometer (FUN_002950C0),
tachometer (FUN_00298E00), gear badge (FUN_0027A450), local map ring (FUN_00286340) and direction arrows
(FUN_0029C2A8). Arcade team sessions use (0.7, 0.3, 0.3) for team 1 and (0.21, 0.35, 0.75) for team 2. Ported:
`hud::tint_green`; a race render agrees with a PCSX2 capture (arrow, speedometer, badge and ring in the car's colour).

## Local map ring (FUN_00286D78, traced 2026-12-22)

In this order: tag's bands (race.md); while a cop in state 6 or 7 targets this player and its car is free
(FUN_00284CD0, FUN_00401598), or with two flags while an enemy carries the player's team's flag (FUN_003E2B28), a blink
between `CopWarningBorderColor1` and `2` by |sin(clock · `CopWarningBlinkSpeedModifier`)|; in paint and team flag
modes the team's border colour; else `RegularBorderColor`. The alpha is always the regular one. `LocalMap::border`.

## Mirror with several players (traced 2026-12-22)

With two or more local players the Auto setting shows the mirror (FUN_00292CA0 sets +0x51), and FUN_00293658 draws the
other local players' headlights in it unless they hold Stealth.

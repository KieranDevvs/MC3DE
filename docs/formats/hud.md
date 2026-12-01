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
  area, 1/20 of the frame in from each side for one player (other layouts use half the frame for split screen),
  from the record `anchor.<name>..X/Y` in `hud_<players>_player_game-player_<n>.hudhud`:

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

## Tachometer (hudDamage; setup FUN_00298A78, draw FUN_00298E28)

- Instance tune `tachometer_<p>_player_game-player_<n>.huddamage` (PosX/PosY), shared `tachometer.huddamageshared`
  (object built by FUN_002996E0 with the name "tachometer": Tach_Center_X/Y, ZeroRpmAngle, MaxRpmAngle,
  RegularTachColor, TexData.Segment_Tach_* / Segment_Needle_* / Needle_Center_Of_Rotation_*), scale
  `tachometer_views_<n>.huddamagesharednumviewports` (0.79 for one view). `tachometerm.huddamageshared` is not loaded
  by this path.
- Dial by the engine's max RPM (FUN_00262830 = engine +0x40 ωmax · 9.549296): ≤ 7000 `hud_tac_1`, ≤ 9000
  `hud_tac_2`, ≤ 10000 `hud_tac_4`, else `hud_tac_3`; when the car's vehicle class entry (table DAT_006E0170,
  stride 0x1C, index car +0x4C → +4) has +8 == 6, 12000 is used instead (FUN_004B21C0).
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
  z −1400..1720; tokyo from the city manager +0x238..+0x24C.
- Zoom (FUN_00286368) by the player's map mode: 0 Close, 1 Medium, 2 Far, 3 auto:
  `f = clamp((speed_mph − Lower) / (Upper − Lower), 0, 1)`, `zoom = (AutoFar·f + AutoClose·(1 − f))·(1 − Smoothing)
  + zoom·Smoothing` per draw.
- View (vt+0x78 FUN_002868C8): camera matrix Zoom·R(heading)·Rx(π/2)·S·T(car) with S = diag(size/width, 1,
  size/depth), used through the rigid inverse FUN_002434A0, i.e. for d = world − car:
  `x = zoom·(fz·sW·dx − fx·sD·dz)`, `y = zoom·(fx·sW·dx + fz·sD·dz)` in an orthographic viewport ±size/2 at Pos.
  (fx, fz) is the car matrix's row 2 (+Z, the car's rear: the car sim drives along −Z). The projection
  FUN_00531418(left −s/2, right s/2, top s/2, bottom −s/2) with the viewport's negative y scale puts view +y **down**
  the screen, so the car's front is up (a north-up option uses (0, 1): −Z, the map's north, up). The border's "N"
  knob then reads upright, as the other HUD textures stored upside down.
- Draw (FUN_00286D78 then FUN_00286368): clear the viewport; the border ring (half size size·BorderScale/2, normal
  blend, colour RegularBorderColor × 1.0) and the mask disk (half size size/2, written to frame alpha only), both
  through the 2D transform rows (fz, −fx), (fx, fz) plus MapPivotShift; then the background fill and the map quad
  (world rectangle at y = 0, UVs (x0, z1) → (0, 0) .. (x1, z0) → (1, 1)) with ALPHA_1 mode 9, i.e. limited to the
  mask; then the icon passes (FUN_0027D768 kinds 0..5, FUN_0027E7A8, FUN_0027FED0, FUN_00282A10, FUN_0027F160).
- Player icon (FUN_0027F160 → FUN_0027F708 → FUN_00283148): an untextured triangle (0, 0, −1.1), (∓0.7, 0, 1.1) in
  the car's frame, scaled by `scale / (zoom·size)` times the map extent so that it is `scale` frame pixels per unit at
  any zoom (FUN_00240970 scales the matrix columns by width·k and depth·k): first the outline in RacerOutlineColor
  (`map.hudmapsharedalltypes` +0x90) at PlayerTriangleZoom (+0x28, vt+0x88) × RacerIconBkgZoomMultiplier (+0x1C),
  then the icon in PlayerColor (+0x20) at PlayerTriangleZoom; normal blend, not masked.

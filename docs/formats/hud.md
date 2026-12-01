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

## Speedometer (hudSpeedometer, vtable 0x626698)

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

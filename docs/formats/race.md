# Races (`tune/race/<city>/<type>/<difficulty>/*.rac`, `.rinf`)

Status: **partial** (F-70). The `.rac` parser is traced; field meanings are filled in as their consumers are traced.

## `.rac` (parser FUN_003D49D0, keys at 0x65FBC0..0x65FE4C)

Text, `Key values` per line. Header keys, in parser order: `RaceType`, `RaceStartTime`, `ActualHookman`,
`BreakinHookman`, `NumOfLaps`, `RaceDensity`, `RacePreAudio`, `RaceDurAudio`, `BeforeCountDownLength`
(race-state DAT_00619DB8 +0x18), `CountDownLength` (+0x1C), `FinishedLength` (+0x20), `DontShowCountdown`
(+0x24 = !present), `AudioDelayCountdown` (+0x25), `CameraTransition` (`EndOfPreRaceCamera` 0 / `CountDownStart` 1 /
a third value 2; anything else hangs the parser), `FollowMaxDistance`, `FollowCountdown`, `RaceSpecificParams`.
The race start writes reset point 0 (world +0x784) from `PlayerPosDir` (or the `MultiPlayer` entry with more than
one player): the position and heading atan2(−dx, −dz) (FUN_0041CC00), and the car is placed there as at any reset.
Ported: `mc3_assets::race` (every shipped `.rac` parses), the engine's `--race`.
Then a loop over sections: `numopponents` (FUN_003D6E88), `numHelicopters`, `numcheckpoints` (FUN_003D5E38),
`numBangers`, `numControlledAmbients`, `numControlledTrains`, `PlayerPosDir` (two vec3: position, direction),
`MultiPlayer { PosDir ... }`, `NumShortcut` (FUN_003D8288), `NumTriggers`, `NumTimerTriggers`, `numWeatherNodes`,
`NumAmbientRoads`, `NumPedestrianRoads` (unsupported: hangs), `NumClosedRoads`, `NumPowerUps`,
`numControlledModelTypes`, `NumPreRaceCameras`, `CutSceneList`, `FinishingGrid`, `numSounds`, `numAutoCopNodes`,
`RoadBlockData`.

### Checkpoints (FUN_003D5E38; 0x140-byte records)

`Checkpoint x y z a b c d [Arrow e n] [Type Normal|Different] [RespawnAllowed n]`:

| Value | Stored at | Use (traced so far) |
|---|---|---|
| x y z | +0x110 (and the matrix +0x10..+0x3C, identity rotation) | position |
| a | +0x120 | copied into the marker state by the race draw FUN_003CB6E8 |
| b | +0x124, +0x44 | radius of the marker's visibility test (FUN_003CB6E8) |
| c | +0x11C, +0x40 | marker height: the visibility test spans y .. y + c/2·k |
| d | +0x00 | |
| Arrow e n | +0x128 (float), +0x12C (int) | no reader found (2026-12-14: the only float load at +0x128 in the race and marker code, 0x3CC72C in FUN_003CB6E8, is the marker's +0xB4, a pointer to its own record, set by the race load at 0x3D60D4 (0x3DA688 writes a car's +0xB4, its slot); the word loads at +0x12C there are other objects' or vtable slot +0x12C calls), so the shipped values (10 in 7,607 checkpoints, 3..15 in the rest, n always 0) change nothing |
| Type | +0x130: 0 Normal, 1 Different | |
| RespawnAllowed n | +0x131 (default 1) | |

Defaults (constructor loop): +0x44 = +0xEC = +0xF0 = 5.0, +0xE8 = 1.0, +0xF4 = 10.0, +0xF8 = 3.

The checkpoint object at +0x10 (constructor FUN_003C9670, methods 0x3C9600..0x3CA400) holds the marker: matrix
+0x10..+0x3C (position at +0x34), height +0x40 (c), radius +0x44 (b), the next checkpoint's object +0x48 (linked by
FUN_003DA000 after parsing), marker style +0x64/+0x68 (one of 14 marker tunes loaded by FUN_003C9758 into
DAT_007141B0; style 9 for race type 0x14, else 0), 8 marker part states +0x74.. with timers +0x94.. (FUN_003C9D80:
state 1 ramps at 10/s then becomes 3, state 2 ramps at 4/s then 0), defaults +0x6C = 5.0, +0x70 = 300.0, +0xF4 =
0.3. FUN_003C9E30 drops the marker onto the ground with a vertical ray (±1 m around its y): on a hit its matrix
+0xC0 gets up = the hit normal, x = up × (1, 0, 0), z = x × up (identity on a miss), keeping the marker position;
the disc draw sets it as the model matrix (ported, `markers::ground_rows`). The race draw
FUN_003CB6E8 culls the marker with a sphere of radius b over the height c/2 and fades it between 255 and 275 m from
the camera (65025..75625 m²). The pass test is below ("Checkpoint passing").

### Race clock (race state DAT_00619DB8, ported: `race::RaceClock`)

The race state (0x3C bytes, FUN_003ECA38, vtable 0x6304D8) has the state +4, a timer +8, the clock +0xC (0 at "go",
negative before), `BeforeCountDownLength` +0x18 and `CountDownLength` +0x1C (race setup FUN_003D3A68 defaults 0.5
and 3.0; the `.rac` values replace them), `DontShowCountdown` +0x24 and `AudioDelayCountdown` +0x25. The update
FUN_003ECB40 takes dt (DAT_00618E20, or the EE Count delta in one mode), and the state setter FUN_003ED980 runs
each state's enter function and zeroes +0x10.
- State 2 (pre-race) enter FUN_003EDB50: +0x18 = max(+0x18, the pre-race cameras' longest animation (vtable
  +0xD8 FUN_003DF158 → FUN_003F1A38: frames / 30)) and, unless FUN_003DF1D0, max with the intro cutscene's length
  (FUN_003DF628: the cutscene manager's +0x14 = FUN_00312000, the frame count of the cast's first `CAMERA` data
  entry, / 30); timer 0; with `AudioDelayCountdown` the countdown is at least 0.5; clock = −(+0x18 + +0x1C).
  Update FUN_003ED320: timer += dt, clock = min(clock + dt, −countdown); once timer ≥ +0x18 (and no cutscene or
  camera is still playing) → state 3.
  The skip FUN_003ED2A8: each frame with the controller's bit 0x400 (triangle or start newly pressed, controls.md), or
  always with two or more local players: timer = +0x18, the speech channel stopped (FUN_00205A78(…, 1, 0)), the
  pre-race cameras to their last frame (vt+0xCC FUN_003DEF98 → FUN_003F0F38), an intro cutscene to its next bookmark
  (FUN_003DF690 → FUN_00311F40, cutscenes.md) and the racers along a `PreRacePath` (FUN_00402390 → FUN_003FA750; no
  shipped race has one). Its guard +0x2A is only ever cleared. Ported 2026-12-20 (`RaceClock::skip_pre_race`,
  `PreRaceCamera::skip`, `Cutscene::skip`); on the keyboard POPUP_BACK, PAUSE and Escape stand for the two buttons.
- Pre-race camera player (race +0x730, class vtable 0x6305E0 on a root camera: FOV +0x88 = 40, near 0.5, far 600;
  ported as `race::PreRaceCamera`): FUN_003F0ED0 starts it (+0x1A0 = 1, entry times 0); FUN_003DF068 (race
  vtable +0xD0, from the state 2 update) runs FUN_003F17A8 per player: for each entry not past frames − 1
  (FUN_003F07D0), FUN_003F1000 samples time t (in frames) — frame trunc(t) through FUN_003F13D0, whose 3-tap
  position filter has the weights (0, 1, 0) (FUN_003F05F8 → FUN_003F05D0, normalised), with the rotation from the
  frame's Euler angles as a quaternion; when frame trunc(t) + 1 exists within 1 m and 20° (2·acos|q0·q1|) the
  position is lerped and the rotation slerped by the fraction; the result goes back to Euler angles (FUN_003F0598)
  → the camera matrix (FUN_00240040, position), times the placement +0x160 when the entry has `Transform`
  (FUN_003F1950: identity turned about y by atan2(−dx, −dz), at `PosDir`); then t += dt·30 (FUN_003F0888, not
  while paused). When every entry is done the player's state becomes 2.
- State 3 (countdown) enter FUN_003EDD08: timer 0, clock = −countdown (with `AudioDelayCountdown`, −(the speech
  length − 1.2) when that is longer); event 0xC at clock −3. Update FUN_003ED650: clock += dt; at timer > 0.5
  FUN_0051A700(…, 1, 1); crossing −3 / −2 / −1 the countdown graphics: FUN_00296758(player +0x70 (the HUD manager) → +0x50, clip 2 / 1 / 0,
  0, 0) when race state +0x24 is set (no `DontShowCountdown`), which queues that image splash (`msg_3` / `msg_2` /
  `msg_1`, hud.md "Splashes"); crossing 0 → state 4, whose enter FUN_003EDF18 queues splash 3 (`msg_go`) unless the
  session's race type is 0 (or 16: splash 5, `hud_lose_cops`). Ported (`main.rs`, `hud.rs` `Splashes`).
- Racer finish FUN_003F4D10 (race vtable +0x6C, from the lap handler): marks the racer (+0x12C8 bit, +0x00 = 1,
  finished count +0x12C0), puts a local player's car in the finish mode (FUN_0051B918(player, 4), vehicle-arcade.md)
  and resets player +0xEC (FUN_00510200), shows the result message (won: vtable +0x140 FUN_003F3440; the place
  strings `rw_2_pl` / `rw_3_pl` / a formatted place), and sets the race state to 6 when every local player has
  finished, else 5. State 6 counts its timer and after 3.1 s goes to 10 when the session's race type (DAT_00619B10
  +0x18) is below 3 (FUN_003ECB18), else to 7. State 7 enter FUN_003EE598: input off and car mode 4 for every car,
  then race vtable +0x100(1) (the results); its update moves to 8 after 3.1 s only for race types 1, 3 and 16, so
  the other races wait for the results screen to set the next state. State 8 goes to 9 unless +0x30; state 9 enter
  FUN_003EE668 (one local player): FUN_003DD5F0, race vtable +0xE0 and the outro cutscene FUN_003DF7B0 (the
  `FinishingCutScene` at +0x6F4 / +0x700, which also resets the traffic, peds and opponents), then state 10 / 11.
  Ported: states 6 and 7 (`RaceClock`) and the results screen (below); the outro trigger is open.
- The results screen (traced 2026-12-08): state 7's enter (FUN_003EE598) sets front end +0x21C from the player's
  racer byte +0xF5 and, with race +0x31 clear (only ever cleared, 0x3ECA74 / 0x3ED288; set, state 8 at once), calls
  race vt+0x100(1) outside the replay (app state 3). Every race class's is FUN_003DE270 offline (FUN_003F5810 calls
  it when offline or racer +0x98 is set): nothing for the session types 1, 3, 16, else FUN_00345600, which with no
  screen up (FUN_00338FF0) and the screen not 0x25 opens front-end screen 3 (FUN_0033A188; the menu at front end
  +0x40, MenuResults FUN_0035CBC8, vtable 0x62A628; +0x44 is MenuRewards FUN_0035E2A0, built only in career, +0x48
  MenuRaceOver FUN_0035A620), or calls its vt+0xE4 when it is already screen 3. The activation FUN_0035CD00 sets the
  movie's `highlightOff` 1, the heading `ResultsScreen` (FUN_00346FD8) and FUN_0035D208 → FUN_0035D850 fills the
  pause list: for the types that are not team / score types (FUN_004B9F28) the racers FUN_0035D530 / FUN_0035D270
  put in order (offline every finished racer, +0; key the finish time +0x0C, 1e6 − it when timed out +2; each goes
  before the first entry with a larger key that FUN_0035CB18 does not show as the same time, else at the end; the
  first two also set the local players' +0xF5 highlight), one row each: the name (record +0x58 vt+0x18, FUN_0035D618)
  and `hud_busted` (+1), the time `%i:%02i:%02i` (minutes capped: 99:59:99), `hud_eliminated` (session +0x46) /
  `hud_time_up` for a time ≤ 1 or timed out, else `hud_incomplete`. The team / score types list scores (`%5d`, by
  team with session +0x24). Last comes `Accept` (the pointer-to-member at 0x6572B8 → FUN_0035E220): the screen's
  vt+0xE0(1), the movie's `transition` 1 (FUN_003207F8) and race state 8. Ported (`App::race_results`,
  `race::results_order` / `result_value`, `pause::Action::Accept`): the finish-order rows and Accept in
  `ResultsList` (front end +0xEC: FUN_0033C3F8 adds a row, FUN_0033C458 / FUN_0033C488 set columns 2 / 3) laid
  out by `resultslist.ui`, with `PauseMenuList` hidden; MenuResults' events (FUN_0035CFC8) drop triangle
  (−0x3FFFF447). The score lists (traced 2026-12-14, FUN_0035D850's second branch): the vehicle list's racers in
  list order (with several local players, FUN_004B7218 ≠ 0, the local players only, FUN_0051A060), each its name
  (FUN_0035D618) and `%5d` of racer +0x40; with session +0x24 FUN_0035D6D0(row, team) first adds a heading row,
  `red_team` (team 1) / `blue_team` (team 2) with `%5d` of the team's +0x5C4 + 0x30·team, and only that team's
  racers (vehicle +0x30) follow it, team 1 then team 2. The row byte MenuResults +0x22E[row] (cleared by
  FUN_0035CC70) is the heading's team, and in the time list 4 for a local player's racer (index below FUN_004B7138);
  the list's row colour FUN_003401A8, while MenuResults is active (+0x44 bit 0, FUN_00427B80), puts in place of
  Cursor Color (1, 0.68, 0, 1) for 4, (0.3, 0.5, 0.95, 1) for 2 and (0.8, 0.3, 0.19, 1) for 1. Ported 2026-12-14
  (`App::race_results`, `pause::results_row_color`). FUN_0035D270's flags (race +0xF5 + 0xA4·i = local player i's
  racer record +0x5D, the won flag) are rewritten by the order (the local player first in the list 1, one pushed
  from first 0), but nothing reads +0x5D offline after state 7's enter (checked 2026-12-14: the byte loads at racer
  +0x5D / race +0xF5 in the race code are state 6's report FUN_003EE308 (0x3EE37C), the statistics FUN_003DDC70
  (0x3DDF58) and state 7's enter (0x3EE610), all before the list is filled), so the port leaves them. Not ported:
  the update FUN_0035D0B0's network branch (M-04) and the racer-out flag (no single-player writer, GU-60).
- State 4 (racing) enter FUN_003EDF18: input on (FUN_0051A700(…, 1, 1)), car mode 0 (FUN_0051A7A8(…, 0) →
  FUN_002DD890), event 8, clock 0, race vtable +0x38, per-player start calls; update: clock += dt. Later states
  5..11 handle the finish and results.
- Holding the cars: state 2 / 3 enter call FUN_0051A700(…, 0, 1) (FUN_00514240: player +0x78 = 1, input off) and
  FUN_0051A7A8(…, 1) (FUN_002DD890: car +0x15C = 1, the start-line burnout mode, and FUN_00510200 on player
  +0xEC); the countdown turns input back on once its timer passes 0.5 s (FUN_0051A700(…, 1, 1)). Player +0x78 set means FUN_00513B58
  (the player's per-frame input) skips FUN_00517638, the control update that writes the car's inputs.
- The race manager update FUN_003EAFA0 calls the race's vtable +0x3C and +0x40 (the update with the checkpoint
  tests) every frame unless paused (DAT_00619958 +9), in every race state.

### Checkpoint passing (ported: `mc3::race`)

The race update FUN_003F4AC0 picks the test by race type (+0x10): FUN_004B9F08 (types 4..6) → the unordered test
FUN_003F4310 (+ FUN_003F47D8); FUN_004B9ED0 (7, 8, 9, 19, 21, 22) or type 17 / 18 → the ordered test FUN_003F4180
(+ FUN_003F4590); other types test no checkpoints there. Both loop over the local players (FUN_004B7138) with the
car's matrix position (FUN_0051B808 → +0x34) and the racer records (race +0x98, 0xA4 bytes each).

- Hit FUN_003DC4A0 (via FUN_003DC3A8 / FUN_003DC3E8: height c +0x11C, radius b +0x124, position +0x110, and
  whether it is the last checkpoint): d² = the horizontal (x, z) distance², written out; hit when d² ≤ (b + 0.9 +
  e)² and −1 < car.y − cp.y < c, with e = 4.5 for a non-last checkpoint when the caller's flag is set (the race
  updates pass 0).
- Ordered: the racer's next checkpoint (+0x30, u16, 0xFFFF none) is tested when < 64, not yet passed (bits +0x48)
  and not in the second bit set +0x50; then FUN_003F49A0 sets next = the passed count (+0x44) with its d² at +0x34,
  or 0xFFFF / 0 when all are passed, and calls vtable +0x50 (the marker change). Next starts at 0xFFFF
  (FUN_003D1508), so the first update only sets it.
- Unordered: checkpoints 0..n−2 while fewer than n−1 are passed (+0x44 or +0x45), otherwise only n−1; after a hit
  that leaves n−1 passed the loop also reaches n−1 in the same update. The nearest untested one (smallest d²)
  becomes next (FUN_003F4A38).
- Pass FUN_003F3DC8(time, race, checkpoint, racer) (vtable +0x78): ignored when already passed; +0x2C = time (the
  race clock DAT_00619DB8 +0xC), the bit is set and +0x44 counted, event 0x15 (FUN_001A4660); when the count
  equals the checkpoint count (race +0x24) the lap handler (vtable +0x138) runs, otherwise the HUD's checkpoint
  message. Then the time bonus (checkpoint +0x00 `d`, FUN_003F4B40 / racer +8) and, for `RespawnAllowed`
  checkpoints (+0x131, default 1; no shipped race sets `RespawnAllowed`) with a player in that slot, the player
  car's respawn point moves there: FUN_005611D8 stores the checkpoint position (+0x110) at car +0x80..+0x88, and the
  angles car +0x8C..+0x94 = (0, the car matrix's yaw from FUN_0023FB18 with order "zxy" (0x661EB0), 0), which
  FUN_0051B618 / FUN_002DCFD8 use to place the car on a reset. FUN_002DCFD8 (place the car at +0x80 / +0x8C) has two callers: the
  player reset FUN_00513758 (player vtable 0x634AC8 slot +0x24; no static call site found, so it is reached
  indirectly) and FUN_0051B618 / FUN_0051B718 (the reset-point placement, also used by the opponents' reset
  FUN_0051B790 → FUN_00402F08). FUN_003DC558 lays out the multi-player start grid (2.5 m across, 6 m back per row).
- Racer won flag +0x5D (race vtable +0x140; base FUN_003F3440 for the checkpoint classes 0x630770 / destroy 0x62FEA0 /
  cops 0x630C68, circuit FUN_003F29D0, frenzy FUN_003F83C8): set by the lap handler FUN_003F3608 when the racer
  finishes. Base, per racer slot (race +0x98 + slot · 0xA4): race type 16 returns +0x5D as it is; otherwise +3 clear
  (set to 1 by the racer init FUN_003D1508; cleared by elimination) loses, +0x5D already set wins, +1 set (out of the
  race) loses, a timed race (FUN_003F33D0 / vt+0x134) with time left +8 = 0 loses; then any other local player
  (DAT_0061B1E0 +0x28 slots) with +0x5D loses; then on one machine (FUN_004B7218 = 0) it wins only when race +0x12C4
  = 0, the count of finished opponents (the opponents' lap handler FUN_003F3878 adds 1 as each finishes, then
  vtable +0x70). It is not a place number. Ported (`RaceProgress::base_won`, traced 2026-12-07).
- Results ranking FUN_003F26C8 (race end): racers without a finish time get 599 (+0x24, also +0x0C) and the finish
  mode (FUN_002DD890(car, 4)). Each racer in the list +0x15D0 then gets place +0x10 = 1 + the number of racers with
  a smaller +0x24. An equal time counts as ahead only for a racer earlier in the list whose entry is not the same
  (FUN_0035CB18). The live in-race place (racer +0x10), which the HUD's `hudRankDisplay` shows and FUN_003DC158 reads,
  is written by FUN_003DBD20 (see "Live place").
- Live place FUN_003DBD20 (from the race updates FUN_003F32C0 before FUN_003DC158, and 0x3DD8FC / 0x3E0C6C): every
  racer of the list +0x5BC (count DAT_0070E584 +0x28) starts at place 1, the team records +0x5C0.. at 1. For the team
  / score types (FUN_004B9F28: 10..15, 18, 20) each pair compares the score +0x40 (the smaller one +1). Otherwise
  each pair (a listed before b) of racers in the race (the racer's object +0x58 vt+0x10 = 0, or a local slot
  DAT_0061B1E0 +8 set, or finished) gives the one behind +1: a racer with +1 set; else a timed-out one (+2; both
  timed out: b behind when its +0x0C ≤ a's); else, both finished, the later finish time (a behind only when b's is
  smaller); else more laps remaining (+0x14); else, laps equal, the unfinished one; else the larger distance remaining
  (+0x38: a behind only when larger). A racer not in the race gets 10. With DAT_00619B10 +0x24 the three teams are
  ranked by +0x5C4. Ported (`race::rank`, the player first, then the opponents; the score types by
  `race::rank_by_score`: a strictly smaller score +1, ties unchanged).
- Circuit lap FUN_003F24C0(time, race, racer) (traced 2026-12-06): with laps remaining (+0x14) ≥ 1: lap time +0x20 =
  time − +0x18, best lap +0x24 = min (or the first). When the racer's split table (race +0x134C + racer · 0x50, one f32
  per checkpoint, written as checkpoints are passed) is set (entry 0 > 0) and its best lap beats the best splits'
  last entry (race +0x12FC [count − 1]) or FUN_0035CB18 holds: outside session mode 2 (DAT_00619B00) the best splits
  become this lap's (the last entry = the best lap); in mode 2 the race is cut short (+0x664 −= remaining − 1,
  remaining = 1). The split table is then cleared to −1, the one-player best lap race +0x12E4 = min with +0x24 (one
  local player, DAT_0061B1E0 +0x28 = 1), and the base lap FUN_003F3608 runs. Ported for autocross, the
  only class with splits (`mc3::autocross`; the career's early end 2026-12-22).
  The splits are written by FUN_003F26C8 (the circuit race's vtable slot at 0x630664, which also gives every
  non-local racer the 599 finish of the results): for each local player with k = passed count (+0x44) − 1 < 20 and
  split k unset (< 0), split k = the last pass time (+0x2C) − the lap start (+0x18) and racer +0x60 = split k − the
  best split k (race +0x12FC [k]), the delta the HUD's lap counter flashes. The slot is race vtable +0x3C, which
  the race manager FUN_003EAFA0 calls every unpaused frame before the update (+0x40); the vtable 0x630628 is the
  class FUN_003E9E30 builds for race type 21 (autocross, FUN_003F1B28), so splits and the flash exist only there
  (the class also gives non-local racers the 599 finish at once and ranks by best lap +0x24).
- Lap FUN_003F3608 (base; circuit FUN_003F24C0, others FUN_003F7F30 / FUN_003F8980 wrap it): nothing when laps
  remaining (+0x14) < 1; lap time +0x20 = time − lap start (+0x18), remaining − 1, lap start = time, best lap
  +0x24 (−1 = none) kept; with laps left the lap progress resets (FUN_003D15B0: next 0, counts 0, both bit sets
  cleared) and vtable +0x50 runs, else the racer finishes (+0x0C = time, +0 = 1 at 0x3F38F4, position +0x5D from
  vtable +0x140, vtable +0x6C). The time-out FUN_003DE548 sets +2 = 1, +0x5D = 0, +8 = 0, runs vtable +0x6C and sets
  +0 = 1, so racer +0 is the finished flag either way. Racer reset FUN_003D1590: +0x14 = race laps (+0x664), +8 = race +0x668.
- Laps (+0x664): `NumOfLaps` (the parser FUN_003D49D0 at 0x3D4B64), replaced by the byte DAT_00619D84 (= DAT_00619D78
  +0x0C) when that is non-zero; its only writer (0x1B49C0) copies byte +23 of a front-end settings record, so it is 0
  unless a menu sets it. The setup FUN_003D3A68 first sets +0x664 = byte 0x6C2DE2 (the random-race generator's
  record +0xDA) and +0x668 = 0. Race classes then rewrite it (traced 2026-12-06, ported since with each class): the circuit lap handler
  FUN_003F24C0 (laps − its argument + 1 at 0x3F25D0), FUN_003F7640 (3 when byte +0x13EE is set, else 0x7FFFFFFF:
  endless), and FUN_003F8728 (the racer count − 1, kept at +0x12E4, both decremented later: an elimination count).
  Owners (2026-12-06): FUN_003F24C0 is the autocross class's slot +0x138 (vtable 0x630628), FUN_003F7640 the frenzy
  class's slot +0x30 (type 18, vtable 0x6309D8, constructor FUN_003F74A0), FUN_003F8728 the Last Man Out class's
  slot +0x30 (vtable 0x630B20, types 7 / 22 with session +0x46; "Last Man Out" below). Frenzy, autocross and Last
  Man Out are ported (`frenzy`, `autocross`, `lastman`).
- The HUD lap counter (FUN_0027C7A8) shows lap = laps − (remaining − 1).
- Time bonus (in the pass handler): for "local" timed races (FUN_003F33D0: types 5 and 8) FUN_003F4B40 shows the
  checkpoint's `d` (+0x00) as `%i` and, while the racer has not finished, sets the racer's time +8 = d; for "global"
  ones (vtable +0x134 FUN_003F33F8: types 6, 9 and 17) it shows `+%i` and adds d to +8. The racer's +8 starts at
  race +0x668 = `RaceStartTime` (FUN_003D1590). The countdown is FUN_003DE380, which the race manager runs right after
  the race update (FUN_003EAFA0): while the race is timed (race +0x690, set by FUN_003F3100 for local or global types)
  and the race state is 4 or 5, each local player's +8 −= the step (race state +0x10), with event 0xD (the countdown
  voice, 5·k) whenever it crosses a multiple of 5; at ≤ 0 an unfinished racer times out (race vtable +0x12C
  FUN_003DE548: +2 = 1, +0x5D = 0, +8 = 0, then the finish vtable +0x6C), a finished one is held at 0; AI opponents
  count down too (clamped at 0). Ported in `race::RaceProgress` (`tick_time`).
- The AI opponents (DAT_00618B68, 0x60-byte records at race +0x5B8) run the same tests with the wide flag set
  (e = 4.5 for non-last checkpoints): unordered FUN_003F47D8, ordered FUN_003F4590. Both let an
  opponent that respawned miss checkpoints (opponent-ai.md "Missed checkpoints"; ported 2026-12-22).

Random races (packed checkpoints DAT_006C2D20, 6 bytes each, set by FUN_003161F0 from FUN_003D3A68): a = byte 5,
b = a + a/3 (a + 5 when a ≥ 15), c = byte 6, position from the road graph (byte 4 / 255 along road ushort 2,
FUN_00501EB8), +0x128 = 5.0. So b, the marker radius, follows a, which reads as a road half-width.
The list is DAT_006C2D20: byte 0 the count, then 6-byte entries from +2 (u16 edge, u8 position × 1/255, u8 a, u8 c,
…). Its generator FUN_003167B0: the first entry is the setup's edge / position (+0x1C / +0x1E) or, with +0x18 set, a
random edge (rand() % edge count, from the shared seed DAT_006D5558) and position (rand() % 256), re-drawn while the
edge's road is the railway (kind 3) with no links; a = 25, c = 150. Each later entry walks rand % (hi − lo + 1) + lo
road hops (2..4, or 4..8 with +0x17) from the previous entry's edge (race type 4, DAT_006C2D1D: from the first
entry's edge with twice the hops). Per hop: start at a random link of the current road (rand % links) and scan on
cyclically past links equal to the current, previous or second previous road; a found link that is not the railway
becomes the current road (shifting that history, which carries across entries) and a random one of its edges
(rand % edges) the entry's edge. Then a random position (rand % 256). Ported as `RoadGraph::random_race`. The HUD's
local map draws these entries as markers (FUN_0027EAC0, hud.md).

Leads for the progress logic (not yet followed): `NumOfLaps` is stored at race +0x664 (readers: race setup
FUN_003D3A68, the race editor FUN_003F8728/FUN_003F9008, FUN_003D1508, FUN_003F24C0, the HUD at 0x27B5A8/0x27C7A8);
AI routes get their own lap count through FUN_00407C88 (+0x14 laps, +0x16 laps − 1). The HUD lap counter
(hudLapCounter, draw FUN_0027B860, tunes `lap_counter_*`, fonts spaceout-bold / fe_font) draws from its own state
(+0x98/+0xA0 lap values, per-lap times +0xC0..) and the race manager at +0xE8 (+0x12E0), filled by an event path
still to trace.

### Finished message and checkpoint sound (traced and ported 2026-12-22)

- **Checkpoint sound** FUN_003F3DC8: a passed checkpoint that does not complete a lap plays `HUD_WAYPOINT`, except in race
  types 21 and 22, whose class set-up FUN_003F3100 sets +0x12D0 (`race::checkpoint_sounds`).
- **Finished message** FUN_003F4C20: `%s %s` of the racer's name and `PL_Finished` as splash 11 on the local players' HUDs, with
  `HUD_PLAYER_FINISHED`. An AI racer's finish (FUN_003F5568) shows it to all, a local player's finish or time-out
  (FUN_003F4D10) to the others; not in Last Man Out nor in race states 7, 10 and 11 (`finished_message`).
- FUN_003F5568 ends by testing the race end at once, so the results do not wait for the next frame (`clock.results_due`).

## `.rinf` (FUN_004BE080 → FUN_004BE178)

Loaded from `tune/race/<city>` by the race's name. Keyword matching is case-insensitive (FUN_00432850), so the
files' `City`/`Time`/… match the reader's lower-case keys.

```
City atlanta
Time midnight
Weather clear
RaceType autocross
AmbientDensity 0.000000
PedDensity 0.000000
ForcedCar Default
StartBeaconPosition -413.228821 0.017578 -612.910156
OpponentCount 1
NumLaps 3
CutSceneBitMask 0
NonCopetitorCarTypes 0 { }
CopCarTypes 0 { }
```

This reader keeps only four values: city → +0x00 (index into the 6-entry city table at DAT_00619D4C, 0x4C bytes
each), time → +0x04 (`dawn`, `midnight`, `dusk` = 0, 1, 2; table 0x619B48), weather → +0x08 (`clear`, `cloudy`,
`rainy`; 0x619B58), race type → +0x18 (23 names at 0x619C20, below). `AmbientDensity`, `PedDensity`, `ForcedCar`
and `StartBeaconPosition` are read when present and dropped; the rest of the file is not read. It then sets +0x47
= 0xFF, +0x48 = 0, +0x14 = 1, and +0x1C = 1 for race types 10, 11, 15 and 20. An unknown name hangs the game
(debug trap loop).

Race types: 0 `roam`, 1 `find_hook`, 2 `hookman_cruise`, 3 `follow`, 4 `cp_unordered`, 5 `cp_unordered_time_local`,
6 `cp_unordered_time_global`, 7 `cp_ordered`, 8 `cp_ordered_time_local`, 9 `cp_ordered_time_global`,
10 `capture_the_flag`, 11 `trial`, 12 `survival`, 13 `tag`, 14 `keepaway`, 15 `bomb_tag`, 16 `lose_the_cops`,
17 `destroy`, 18 `frenzy`, 19 `last_man_out`, 20 `paint`, 21 `autocross`, 22 `ordered_track`.

### Race classes (FUN_003E9E30, by the session's race type DAT_00619B10 +0x18)

| Types | Constructor (size) | Vtable | vt+0xF0 (a point for a player) |
|---|---|---|---|
| 0 roam, 2 hookman_cruise, 3 follow | FUN_003EC978 (0x12C0) | 0x6303A0 | FUN_003DEF50: none |
| 1 find_hook | FUN_003E5398 (0x1490) | 0x630120 | FUN_003E8050 |
| 4..6, 8, 9 (and 7 / 22 without session +0x46) | FUN_003F3100 (0x12E0) | 0x630770 | FUN_003F40C8: the next checkpoint |
| 7 cp_ordered / 22 ordered_track with session +0x46 | FUN_003F8678 (0x12F0) on FUN_003F3100 | 0x630B20 | FUN_003F40C8 |
| 10 capture_the_flag, 11 trial, 15 bomb_tag | FUN_003E0988 (0x1400) | 0x62FFE8 | FUN_003E43D0 (see "Capture the flag") |
| 13 tag | FUN_003CE208 (0x1350) | 0x62FB90 | FUN_003CFFF0 (see "Tag") |
| 16 lose_the_cops | FUN_003F9128 (0x1310) on FUN_003F3100 | 0x630C68 | FUN_003F40C8 |
| 17 destroy | FUN_003E04A8 (0x1310) on FUN_003F3100 | 0x62FEA0 | FUN_003E0808: the nearest racer |
| 18 frenzy | FUN_003F74A0 (0x1DF0) on FUN_003F3100 | 0x6309D8 | FUN_003F84F0 → FUN_003F40C8 |
| 20 paint | FUN_003EB138 (0x12E0) | 0x630268 | FUN_003EC7F0 (see "Paint") |
| 21 autocross | FUN_003F1B28 (0x15E0) on FUN_003F3100 | 0x630628 | FUN_003F2B50: none |

Shipped `.rac` files by `RaceType` (checked 2026-12-14 over `tune/race`): cp_ordered 426, hookman_cruise 113, tag 91,
paint 72, capture_the_flag 71, cp_unordered 40, follow 40, frenzy 36, autocross 12, ordered_track 12, roam 9,
bomb_tag 3. No race file has the types find_hook (the career cruise, which loads none, "Career cruise"), the timed
checkpoint variants 5 / 6 / 8 / 9, trial, survival, keepaway, lose_the_cops, destroy or last_man_out (Last Man Out
runs as an option of the ordered types), so the classes reached only by those types (lose_the_cops 0x630C68, destroy
0x62FEA0 with its eliminations +0x1300) have no shipped race to port against (G-02).

### Frenzy (type 18, class 0x6309D8; traced and ported 2026-12-06, `mc3::frenzy`)

Overrides of the checkpoint class: +0x30 setup FUN_003F7640, +0x34 / +0x38 FUN_003F7818 / FUN_003F7838 (both
FUN_003DEDF8: vt+0x9C, and vt+0xA0 on a network game; +0x38 also FUN_003F8510 per player and +0x13EC = 1), +0x3C
FUN_003F32C0, +0x40 the update FUN_003F78D0, +0x6C the finish FUN_003F8118, +0x104 0x5C7B98 (the target +0x13E4),
+0x128 `RaceSpecificParams` FUN_003F8560, +0x134 FUN_003F78A8 (1: "global" time bonuses), +0x138 the lap handler
FUN_003F7F30, +0x140 won FUN_003F83C8, +0xF0 FUN_003F84F0 (the next checkpoint), +0x15C FUN_003DE5A8.
- The game: the player's car is held at full throttle and fires a forced nitro every 15 s; passing traffic cars
  scores; the race ends when the score reaches the target, or when the time (`RaceStartTime`, plus each checkpoint's
  `d`) runs out.
- `RaceSpecificParams` (`InitialAmbientsPassedGoal`, `FinalAmbientsPassedGoal`, `AmbientsGoalIncrement`,
  `InitialPlayerLives`): FUN_003F8560 reads the four integers and drops them.
- Constructor FUN_003F74A0: per player (8 records of 0x20 bytes at +0x12E4) a 20-entry list and +0x1C = 40.0; +0x12E0
  = 15.0 (the timer's restart); +0x13E8 a sound object (HUD sound table DAT_006B50C0 +0x88).
- Setup FUN_003F7640: FUN_0021DD58(traffic, 10): traffic manager +0x17C = 10 and FUN_00502C40: DAT_0061B174 = 10
  (30 by default, an int), whose FUN_00502BB8 (also run by every density apply) lowers each road's +0x20 above
  DAT_0061B174 / 100 to it (FUN_00504210 → FUN_005041F0): the roads are capped at 0.1 cars per metre; race +0x66C = 0.015 and vt+0xC4 (FUN_003D8678, the density
  apply: every road +0x20 = 0.015 cars per metre; audio.md "Audio options"); laps +0x664 = 3 when +0x13EE is set,
  else 0x7FFFFFFF (endless; nothing sets +0x13EE); +0x690 (timed) = race +0x668 (`RaceStartTime`) > 0 (every
  shipped frenzy race: 4..1000 s); per player FUN_003F8510, car +0x16C = 9, the counters cleared (the nitro timer
  0); +0x13E4 = session +0x2C (unless +0x13EE). The session value comes from FUN_0033EB28, the race set-up both the
  arcade (0x33E40C) and the career (0x34C720) menus call: +0x2C = 100 for frenzy (500 for tag, 60 for paint, else 3).
- FUN_003F8510 → FUN_002F5C90(…, vehicle, 1): car +0x16C = 9 (the input overrides: bit 1 brake 0, bit 8 throttle 1;
  vehicle-arcade.md) and, with DAT_0061624E (the unlimited-nitro flag) set for the call (and cleared after it), FUN_002DABC0(car +0x180): the nitro
  fires when FUN_002DAB28 allows it (not firing; the flag, so the frenzy's NITRO lock and an empty nitro do not stop it, or (car +0x14C bit 3 clear and a charge left); the car in
  free driving, vt+0x34; not stuck, FUN_002DA4C8), spending a charge even below 0 (FUN_002DA940).
- Update FUN_003F78D0 (every frame, every state) → per player FUN_003F7A48 (unless finished): the 40 pass memories
  (timers +0x13F0 + 0xA0·i, ids +0x1530) count down by dt; over the car's grid window (FUN_004FF1D8: its cell, one
  further in x / z when the z row's component ≥ −0.1, one back when ≤ 0.1) each traffic car (grid type 2) is tested
  with the car's z row against its matrix position (now) and its physics instance's (car +0x68 → +0x44: the
  collider's last matrix, saved from the instance matrix by FUN_004DB108 at the start of each physics step in the
  collider update FUN_004DADB8, vt+0xC, unless +0x8A is set; so the position before the latest step): behind now and ahead before, not remembered → +1, remembered 2 s (slot 0 when free, else the first free);
  ahead now and behind before, remembered → −1, forgotten. The net goes to the count +0x12F0 and through vt+0xB8
  (FUN_003DD030: racer +0x40 += net, not below 0; team score too) to the score; then FUN_003F7FC0: with time left,
  the score reaching a non-zero target finishes the racer (won by FUN_003F83C8); unless finished, the timer +0x12F4
  counts down: at 0 FUN_003F8510 and 15 s again; below 1 s an armed warning (+0x13EC) becomes due (+0x13ED); at
  1 s or more an unarmed one is armed with the sound +0x13E8 (HUD table entry 34, `kAudSfx_NitroAlert`
  HUD_NITRO_ALERT) stopped (vt+0x20); FUN_003F78D0 plays a due one (vt+0x10) after the players: the warning a second
  before each forced nitro.
  FUN_003F73A0 drops list entries farther than +0x1C (40 m) from an always-empty list. Finished players get FUN_003F8200 once: time left ≤ 0
  → splash 10 `hud_time_up`; won → 9 `hud_you_win`; a tie (several players) → 9 `hud_tie`; else 10 `hud_you_lose`.
- Finish FUN_003F8118 (from FUN_003F7FC0 and the time-out FUN_003DE548): won = FUN_003F83C8, finished, the count
  +0x12C0 up, car mode 4 and the ability reset for a player, FUN_003F8358 (race state 5, or 6 with the sound once
  every player is done).
- Lap handler FUN_003F7F30: on a lap (not the finish) +0x66C += 0.01, at most 1, and vt+0xC4; then FUN_003F3608.
- Won FUN_003F83C8: one player: the target non-zero and reached; several: the highest score (ties cleared).
- HUD: the drop counter (hud.md "Drop counter") shows `Points` and score / target.
- Ported (`mc3::frenzy`, `Car::force_nitro`, `Car::input_override`, `CityTraffic::road_density`, the drop counter);
  FUN_003F73A0's list is always empty (the constructor frees it again at once), so its 40 m prune does nothing; the
  pass test's earlier position is the body's at the start of the latest physics step (`prev_pose`).

The roam / hookman_cruise / follow class (0x6303A0) overrides only +0x8, +0x30 (FUN_003EC9F8), +0x3C
(FUN_003EC9D8) and +0xEC (FUN_003ECA18), and those three just call the base race's FUN_003DEAB8 / FUN_003DE5C8 /
FUN_003D2CF0 (the base vtable 0x62FCE8, FUN_003D1EB0); its slots past +0x13C are the race state's vtable 0x6304D8.
So these three types have no race-class behaviour of their own (traced 2026-12-06). `FollowMaxDistance` is race
+0x688 (200 by the race reset, 0x3D27D0; `Race::follow_max_distance`) and `FollowCountdown` +0x68C (5) (the parser at 0x3D4EF4 / 0x3D4F24; also set at 0x3D27D0 and 0x3D3D14). The only
reader of either is FUN_003E8A64 in the find_hook class's range: per racer, when the race linked at +0x1330 + 4·i is
of type 1, the racer's path gets +0x1DC = FollowMaxDistance² and +0x1E0 = 7.5, then a path mode (FUN_003FE710 0 /
2, or with FUN_003FE728 a 5 m point from the session's table). `FollowCountdown` is never read. Following a car is
part of the career's find-the-hook cruising (X-13), not of the follow race class.

Types 12 `survival`, 14 `keepaway` and 19 `last_man_out` build no race object (the switch has no case). The other
constructors start from FUN_003D1EB0(race, type). The port's races run the checkpoint behaviour; the shipped `.rac`
files use roam 9, find_hook 0, hookman_cruise 113, follow 40, the checkpoint types 466 + 12, capture_the_flag 71,
tag 91, bomb_tag 3, frenzy 36, paint 72 and autocross 12 (G-02).

The full set of fields is read from the `.locinf` race blocks by FUN_004B8148 (F-75): race type +0x00, ambient /
ped density +0x04 / +0x08 (through FUN_004B97E0), weather +0x0C (u8), time +0x0D (u8), total cars +0x0E =
opponents + non-competitors + cops, `OpponentCount` +0x0F (default 0), `NumLaps` +0x10 (default 1),
`StartBeaconPosition` +0x14 (default (50, 0, 0)), `CutSceneBitMask` +0x27 (default 0), then each
`NonCopetitorCarTypes` / `CopCarTypes` name resolved to a car index (FUN_004B2A90) and added with flag 0 / 1
(FUN_004B9B00). Counts in the shipped `.rinf` files: all 927 have the first nine keys, 923 `NumLaps`, 913 the car
type lists, 265 `CutSceneBitMask`, 14 `CopCount` (not a key either reader knows).

### Last Man Out (types 7 / 22 with session +0x46, class 0x630B20; traced and ported 2026-12-08, `mc3::lastman`)

The set-up's Last Man Out byte (+0x46, MenuCustomRaceType's `RO_LastManOut`) is copied to the session DAT_00619B10
+0x46 (FUN_004B6E50 / FUN_004B6FF0). FUN_003E9E30 then builds FUN_003F8678 (0x12F0 bytes on the checkpoint class
FUN_003F3100) for `cp_ordered` and `ordered_track`: +0x12E0 a lap flag, +0x12E4 the racers still in. Its slots
against 0x630770: +0x30 FUN_003F8728, +0x40 FUN_003F86D8, +0x4C FUN_003F9008, +0x6C FUN_003F89E0 (the base finish
FUN_003F4D10), +0x138 FUN_003F8980, +0x13C FUN_003F8A00.

- Set-up FUN_003F8728 (after the base FUN_003F3220): +0x12E0 = 0, +0x12E4 = the racer count (DAT_0070E584 +0x28),
  laps +0x664 = the count − 1 (online, each absent local slot takes one off both), at least 1; every racer's laps
  remaining +0x14 = the laps and each racer's AI route takes them (FUN_00407C88). FUN_003F8898 then restores every
  racer's collision groups (FUN_002F38C0) and sets them to −1 (car +0x18 → +4 +0x14 and car +4 +0xBC: everything).
  Ported as the race's laps (`lastman::laps`), from which the racers and routes are built.
- Lap handlers: the local players' FUN_003F8980 (after the base FUN_003F3608) and the opponents' FUN_003F8A00 (after
  FUN_003F3878) set +0x12E0 when the racer is still in (+3; the first also needs +0x14 ≥ 0).
- Update FUN_003F86D8: the base update FUN_003F4AC0, then FUN_003F8A50, then +0x12E0 = 0. FUN_003F8A50 (only with
  the flag): the first active racer with the most laps remaining (FUN_003DFC90) is eliminated when no other active
  racer has that count (FUN_003DFE80) and the count is not 0; then FUN_003F8EF0 eliminates every active racer whose
  laps remaining exceed the leader's (FUN_003DFD88, the first active racer with the fewest, taken before these) by
  more than 1. When more than one went in all, every active racer's +0x14 drops by the number less one (cut so the
  leader keeps at least 1; each racer floored at 1). `lastman::eliminate`.
- Elimination FUN_003F8BA0 (racer i, when its vehicle DAT_0070E584[i] exists): +3 = 0; every other local player
  present (on one machine all of them) gets splash 27 (`splash_lastman_elimination`) with `Opponent Eliminated`
  (`%s Eliminated`) formatted with the racer's name (record vt+0x18); +0 = 0, +2 = 1, +0x0C = the race clock
  (DAT_00619DB8 [3]). An AI racer (record vt+0x10 = 0): the finish mode FUN_002DD890(car, 4), race vt+0x70
  (FUN_003F5568, which shows nothing with +0x46 set), +0 = 1. A local player: +0x5D = 0, the finish vt+0x6C
  (FUN_003F4D10: on one machine splash 27 with `hud_lose_on_elimination`, as +3 is clear), +0 = 1; when every local
  player then has +0 set, on one machine, the race state goes to 6 (if not already) and nothing more happens. Then
  FUN_003F8E98: FUN_002DADE8 resets the car's control state (when car +0x44 is set) and FUN_002F3860 makes it a
  ghost (the old groups saved, both set to 0x800, car flags +0x281 = 1 / +0x139 = 0); +0x12E4 −= 1.
- FUN_003F9008 (vt+0x4C, a local slot leaving): online only (DAT_00619D5C +0x10 ≥ 0): +0x12E4 and the laps −1, and
  while the leader has more than 1 lap left each active local player's +0x14 −1; then the base FUN_003DEE48. Not
  ported (no network play).
- HUD: the place display FUN_00291D78 shows +0x12E4 as the total. The post-race results list FUN_0035D850 shows a
  racer that finished with a time ≤ 1 or timed out (+2) as `hud_eliminated` instead of `hud_time_up` (0x35DC38). The racer record's +3 clear makes the base won test lose (race.md "Racer won flag").
- Racer names (record vt+0x18): the local players' records 0x62FE50 return their inline +0x64, the opponents'
  0x62FE30 their +0x5C, set through vt+0x14 (FUN_003D1740, a copy of the wide string). FUN_003DD2D0 names the
  opponents after the racers are set up: online from FUN_003DF9E8's ids, career ones by FUN_004AB348's list, and
  offline any still unnamed one takes `Opponent_%02d` (Tokyo, session +0 = 3: `OpponentTokyo_%02d` below 30, else
  `Opponent_%02d` of k − 30) for k = seed % 61, stepping k = (k + 1) % 61 past a text an earlier racer has (the
  local players, then the opponents before it, FUN_00435F40). The seed is the car's index in the vehicle table
  (FUN_004AF820 → FUN_004B2A90 on the `.rac` record's car, −1 if absent) or, when the set-up slot has a name
  (FUN_004BE8D0), its hash FUN_00578818 (Jenkins' one-at-a-time, A..Z lowered, `\` as `/`). `race::opponent_name`,
  `race::name_hash`.
- Port: an eliminated car gets `vehicle::ghost_groups` (meets the city bounds and the static props, typed 0x800, and nothing else; GU-91), finishes with the
  finish steering, and is ranked as timed out at the elimination time.

### Tag (type 13, class 0x62FB90; traced and ported 2026-12-14, `mc3::tag`)

Constructor FUN_003CE208 (0x1350 bytes on the base FUN_003D1EB0): +0x12C4 = −1 (the it racer), +0x12DC = 60 (the
meeting time), +0x12E0 = 3 (the scoring period), +0x12E8..+0x12F4 = 30, 75, 120, FLT_MAX (the distance bands),
+0x12F8..+0x1304 = 10, 5, 3, 0 (a chaser's points by band), +0x1310..+0x134C four RGBA colours (0.8, 0.1, 0.1,
0.4), (0.1, 0.1, 0.8, 0.33), (0.1, 0.8, 0.1, 0.25), (0.8, 0.8, 0.8, 0) (the local map's border, below), +0x12D0 =
session +0x2C (FUN_0033EB28: 500 for tag), +0x12C0 / +0x12C1 / +0x12C8 = 0. Slots against the base 0x62FCE8: +0x30
set-up FUN_003CE390, +0x34 FUN_003CE538 (empty), +0x3C FUN_003CE5F0, +0x40 update FUN_003CE720, +0x8C FUN_003CFCF0,
+0xAC FUN_003CF440, +0xB0 FUN_003CF538, +0xB4 FUN_003CEC18, +0xB8 FUN_003CF858, +0xEC FUN_003CF348, +0xF0
FUN_003CFFF0, +0x104 FUN_005C6C80 (+0x12D0), +0x11C FUN_003CE540, +0x128 `RaceSpecificParams` FUN_003D0258
(`GoalScore` → +0x12D0; no shipped tag race has the block), +0x130 FUN_003CFCB8 (the network `nTAG` record). Every
shipped tag race (91) has one checkpoint, `RaceStartTime` 0 and opponents with empty routes.

- Set-up FUN_003CE390 (after FUN_003DEAB8): +0x12C4 = −1; per vehicle (DAT_0070E584) score 0 (FUN_003DD0C0),
  arrival time +0x12D4[i] = FLT_MAX, racer +0x30 = 0 (the meeting point is its checkpoint), holder +0x38 = 0, and
  +0x12CC counts the racers present (offline all); +0x12C0 = 0, +0x12DC = 60, the timer +0x12E4 = 0, +0x12C8 = 0,
  +0x12D0 = session +0x2C; each local player's HUD clock and timer (HUD manager +0x4C / +0x48) hidden (vt+0x40(0)).
  FUN_003CF348 (vt+0xEC, after FUN_003D2CF0) sizes +0x12D4 to the racer count and sets +0x12C1 = session +0x24 ≠ 0.
- Update FUN_003CE720 (after the base FUN_003DD108), unless +0x12C0: without an it FUN_003CE908, else FUN_003CF5B8 and
  the end test (FUN_003CE868: a limit ≥ 1 reached by some racer's score, or the team scores +0x5F4 / +0x624 with
  +0x12C1; or a timed race's player 0 out of time) → FUN_003CFBA0. Then per local player: no it and no arrival time
  → FUN_003CEF10 (when racer +0x48 bit 0 is set: the marker part state +0x84[p] = 2 with its timer 0 when the
  marker has its look, FUN_003CA188; bit 0 cleared, +0x44 − 1, +0x30 = 0), else FUN_003CEFD8 (when bit 0 is clear:
  state 1 unless 3, bit 0 set, +0x44 + 1, +0x30 = −1).
- The meeting FUN_003CE908: in time = race clock ≤ +0x12DC. Each racer without an arrival time whose car passes the
  checkpoint-0 test (FUN_003DC3A8 with the matrix position; wide = the vehicle's vt+0x20 = 0, moot for the last
  checkpoint) arrives: +0x12C8 + 1, its time = the clock. When +0x12C8 ≥ +0x12CC − 1 or not in time, and no it,
  FUN_003CF0B8 picks the it racer (offline: everyone arrived → FUN_003CF210, the largest arrival time above 0 and
  below FLT_MAX, else the last racer; otherwise FUN_003CF120, from the simulation LCG's draw (DAT_006D5550) % count
  onwards, wrapping, the first without an arrival time) and vt+0xB4 FUN_003CEC18 makes it it: +0x12C4, its holder
  +0x31 = 1 with the cooldown +0x34 = 3 (FUN_002DBD58), every arrival time FLT_MAX, every holder +0x38 = 1, the
  message FUN_003CED40. Then each local player's HUD clock and timer are shown while in time and the clock ≥ 0, else
  hidden; once there is an it this no longer runs, and the clock's value (below) is not above 0.
- Scoring FUN_003CF5B8: the timer −= dt; at or below 0 it gains +0x12E0 and every racer but the it scores (offline)
  its band's points (FUN_003CF698: FUN_003CFAA8 = the first band whose square exceeds the squared 3-D distance to
  the it car, 3 without one; points +0x12F8[band] when not 0), then the it car (FUN_003CF760) (int)(r + 0.5) for r =
  FUN_003CF940, the mean over the other racers of 0 / 0 / 1 / 3 by band, when r ≠ 0. Scores go through vt+0xB8
  FUN_003CF858: += n, not below 0 nor (limit > 0) above the limit; with +0x12C1 the team's score likewise
  (FUN_003DD0F0).
- The end FUN_003CFBA0 (offline): +0x12C0 = 1, every vehicle's finish mode (FUN_002DD890(car, 4)) and racer +0 = 1
  (the finish time +0x0C stays the racer init's 0), race state 6. State 6's enter reports the result with racer
  +0x5D still clear, then vt+0x8C FUN_003CFCF0: without teams the first racer with the highest score (racer 0 when
  all are 0) wins: each local player's +0x5D = it is that racer, and splash 9 `hud_you_win` or 10 `hud_you_lose`
  on its HUD; with teams (+0x12C1) team 1 when +0x5F4 ≥ the limit, else team 2 when +0x624 ≥ the limit, else 0:
  each local player's +0x5D = its team (+0x30) is that team, splash 9 `TIE` (0), 9 `hud_you_win` or 10
  `hud_you_lose` (with no limit, 0, team 1 always wins). vt+0xB8's team part: the team's score += n − (limit − sum)
  when the limit cut the racer's sum (so n plus the overshoot), else n, kept within 0 and the limit (FUN_003DD0F0).
- The hand-on: the contact callback FUN_002D2CC8 (0x2D3D7C, unless this car's damage is at MaxDamage) calls
  FUN_002DBAC0(holder, the other racer's index) for each pair: when the other has a holder, this holder has +0x31
  set, its cooldown +0x34 ≤ 0 and its applied powerup is neither Stealth (4) nor Shield (6), race vt+0xAC
  FUN_003CF440(this, other): offline, the other's applied powerup neither 4 nor 6 → vt+0xB0 FUN_003CF538: this
  holder's +0x31 cleared, the other's set with its 3 s cooldown (FUN_002DBD70), +0x12C4 = other, FUN_003CED40. The
  holder update FUN_002DAEC8 counts +0x34 down by dt while above 0.
- The message FUN_003CED40: splash 19 (`splash_flagmsg_big`, a mover, sound entry 19 HUD_FLAG_PICKUP) on every
  local player's HUD: `GM_IT_You` ("You Are \", the table's text) for the it player, else offline `GM_IT_%d` with +0x12C4 + 1.
- vt+0xF0 FUN_003CFFF0 (cops' relocation, the HUD arrow): nothing with one racer; for the it player the nearest
  other racer not in Stealth (squared 3-D distance below FLT_MAX), else nothing; without an it checkpoint 0's
  +0x110; else the it car unless in Stealth.
- HUD: the clock (FUN_002745E8) shows +0x12DC − the clock while +0x12C4 = −1, else −clock, nothing at or below 0;
  the drop counter `Points` with the score and the limit (vt+0x104); the local map draws checkpoint 0 while
  +0x12C4 = −1 and racer +0x48 bit 0 is clear (FUN_0027FED0, as the unordered races); the map border
  (FUN_00286D78) in a tag race with an it: the it player's by r (above 2 the colour +0x1320, above 0 +0x1330, else
  RegularBorderColor), another player's by its band (below 3: +0x1310 + 0x10·band), each with RegularBorderColor's
  alpha (+0x6C). The constructor's alphas are the distance discs' (corrected 2026-12-22): FUN_002840B8, from
  FUN_00282E68, draws an eight-sided disc for each band round the it car, largest first, unless it holds Stealth, on
  the local map (where the ring's mask replaces the alpha: opaque) and the paused map (with the alpha). `hud::disc_quads`. The world icons: slot +0x11C FUN_003CE540 replaces the racers'
  icons with the `ctf_flag` (type 3, colour 0) over the it car, its immune flag = cooldown > 0 (GU-145).
- The IT handicap (session +0x34): every racer but the it gets 0.0025 of extra drag (aero +0x28, vehicle-physics.md
  "Aero"); ported 2026-12-20. The AI: GU-145.
- Ported (`mc3::tag`, `vehicle_list`, `Car::racer_contacts`, `RaceProgress::set_meeting`): the rules above for the
  vehicle list (the player, the other local players, the competing AI racers), the it message, the result splashes,
  the clock, points, map icon and border, the arrow and the cops' point; the world icons are left out in tag.

### Capture the flag, trial and bomb tag (types 10 / 11 / 15, class 0x62FFE8; traced 2026-12-14)

Constructor FUN_003E0988 (0x1400 bytes on FUN_003D1EB0 with the session's type): +0x139C = 1 (0 for bomb tag, type
15: the bomb branches below), +0x139D / +0x139E = 0; by session +0x28 (the flag mode; FUN_0033EB28's set-up writes
0) the flag count +0x1394 and base count +0x1398: mode 1 → 1 / 2, mode 2 → 2 / 2, else 1 / 1; +0x12C8 / +0x12CC = 0,
+0x1388 = 62500 (250²), the message texts +0x13C4 (7, for the player concerned) and +0x13E0 (7, for the others)
from the table 0x6607E0: `flag_you_pickup`, `flag_you_return`, `flag_you_drop`, `flag_you_swap`, `flag_you_pickup`,
`flag_you_return`, `detonator_you_destroyed` / `flag_other_*` likewise and `detonator_other_destroyed`. Slots against
0x62FCE8: +0x30 set-up FUN_003E0C90, +0x34 FUN_003E0E48, +0x3C FUN_003E0C60 (FUN_003DBD20 then the base), +0x40
update FUN_003E2E58, +0x4C FUN_003E36D0 (network, then the base), +0x58 FUN_003E0EC8 (the race load), +0x8C
FUN_003E3C10, +0xA8 draw FUN_003E4918, +0xAC FUN_003E3808, +0xB0 FUN_003E3970, +0xB4 FUN_003E3120, +0xEC
FUN_003E0EF0, +0xF0 FUN_003E43D0, +0x100 FUN_003E3E98, +0x104 FUN_005C7950 (+0x13A0), +0x11C FUN_003E4810. Every
shipped capture-the-flag race (71) has no checkpoints, `RaceStartTime` 0, 7 opponents with empty routes and pairs
of `Flag` / `FlagReturn` pickup records (abilities.md "Pickup records"; their type bits are empty, so the pickup
manager never hands them out).

- The spawn table (vt+0xEC FUN_003E0EF0, before the base FUN_003D2CF0): over the race's pickup records (race +0x80,
  in file order; with DAT_00618B68's count set a `DisableInAIGame` record is skipped) each `Flag` adds a 0x48-byte
  entry (+0x138C the count, +0x1390 the table) with its position at +0x00 / +0x18 / +0x24 / +0x3C, and a following
  `FlagReturn` writes its position to that entry's +0x0C / +0x24 / +0x30 (the entries from the last `Flag` on; when
  no `FlagReturn` follows the last `Flag`, from entry 0). With flag mode 1 each entry's +0x3C becomes the flag of
  FUN_003E18F8's entry: among the others whose flag is ≥ 150 m (x / z) from this entry's return, the one whose
  distance to this flag is closest to this flag-to-return distance. +0x12C0 (teams) = session +0x24 ≠ 0 unless
  DAT_00618AE0 +4 → +0x10 is 0xE. Per vehicle: two copies of its matrix (+0x12C8 / +0x12CC, 0x30 each), bomb tag's
  damage +0x44 = 1 for a bike (FUN_002C31D8; it is 1 already), holder +0x31 = 0. Then FUN_003E1758(race, 0).
- FUN_003E1758(race, s) places the flags at entry s (+0x1384 = s): for each flag k (0..2; with mode 2 only the
  first time, +0x139E, or a flag without a carrier) the ground timer +0x12E0[k] = 360, the re-pick block +0x12EC[k] =
  0 and its racer +0x12F8[k] = none, the carry time +0x12D4[k] = 0, +0x1340[k] = entry + 0x0C·k, the flag at that
  point (+0x1304 + 0x0C·k), no carrier (+0x1328[k] / +0x1334[k] = 0), on the ground (+0x12D0[k] = 1), +0x13B4[k] = 0;
  then (mode 0, or the first time) +0x139E = 1 and the bases: +0x134C = entry +0x24 (its return), +0x1358 = +0x30,
  +0x1364 = +0x3C.
- The next spawn FUN_003E1AB0 (offline; mode 2 after the first: the same entry): the racer index +0x1380 moves on
  (wrapping) to the next vehicle with a racer; among the other entries, those whose flag (x / z) is farther than
  250 m from that car are counted (and the farthest kept); with any, the simulation LCG (DAT_006D5550 × 0x343FD +
  0x269EC3, (seed >> 16) & 0x7FFF) mod the count picks one of them in table order, else the farthest. FUN_003E1688
  (offline) = FUN_003E1758(race, FUN_003E1AB0).
- Set-up FUN_003E0C90: race +0x668 = session +0x30 · 60 (the set-up's 10: 600 s) with +0x690 = it > 0 (timed), the
  base FUN_003DEAB8 (ported 2026-12-14 with MenuCustomRaceType's time limit, `--time-limit`; paint's FUN_003EB1A0
  likewise), per flag the fields above and +0x13B4 / +0x13B7 cleared, +0x139E = 0, the pickup radius +0x1374
  = 15, the height +0x1378 = 300, the draw sizes +0x1370 / +0x137C = 6, +0x1380 / +0x1384 = 0, the limit +0x13A0 =
  session +0x2C (3), +0x13A4 / +0x13AC = 9999, +0x13A8 / +0x13B0 = −1, over +0x12C1 = 0; capture the flag and trial
  clear every vehicle's damage modes (FUN_002D2888(damage, 0xFF)). vt+0x34 FUN_003E0E48 (after FUN_003DEDF8),
  offline: FUN_003E1688 for flags 2, 1, 0 (three new spawns, three LCG draws when entries qualify).
- Update FUN_003E2E58 (after FUN_003DD108), unless over: FUN_003E2250 (a countdown +0x12C4 that only the network sets;
  its one store is 0 at 0x3E2FC8); with bases, FUN_003E22D8 for flag 0 (or 2 then 1): a flag on the ground counts
  +0x12E0 down by dt and below 0 moves to a new spawn (FUN_003E1688) and the update ends; else the re-pick block
  +0x12EC counts down, at or below 0 freeing +0x12F8. Then (offline FUN_003E2930) for each vehicle the pickup
  FUN_003E26F8 and the carry FUN_003E23C8 (one flag; with two, flags 2 / 1 for those on the ground), then per vehicle
  FUN_003E2B60, then a timed race whose player-0 racer time (+8) is at or below 0 ends (FUN_003E3000).
- Pickup FUN_003E26F8: a flag on the ground, the vehicle's holder without +0x31 and FUN_003E1E00: (two flags: not
  the team's own flag at its base) the racer is not the blocked +0x12F8[k], its car (x / z) within +0x1374 (15 m) of
  the flag and its y above flag y − 0.5 and below flag y + +0x1378 (300) → vt+0xB4 FUN_003E3120: the holder's +0x31 =
  1 with the 3 s cooldown (FUN_002DBD58), off the ground, +0x12F8 = none, carrier +0x1328 = the vehicle, +0x1334 =
  its team (0 without teams), message 0.
- Carry FUN_003E23C8 (the carrier): the flag moves to the car's position, the carry time +0x12D4 += dt; a wrecked car
  (car +0x15C bit 1, FUN_003E2A48) drops it: FUN_003E3258(…, 0); else at the base (FUN_003E1D28: base +0x134C +
  0x0C·team, x / z within +0x1374 and the flag's y above base y − 0.5 and below base y + +0x1378) it is delivered:
  FUN_003E3258(…, 1); else (capture the flag / trial, the carrier's shot type FUN_002DB480 (holder +0x78, not the
  applied FUN_002DB4A0) neither 4 nor 6) the first other vehicle whose shot type is 4 within √2 m (squared 3-D
  distance below 2) of the flag takes it (vt+0xAC) while the carrier's cooldown is out.
- FUN_003E3258(race, vehicle, k, delivered): dropped (0): ground timer 360, carry time 0, re-pick block 2 s for this
  racer, back on the ground at its spawn point (+0x1340[k]), no carrier, message 2. Delivered (1): the racer scores 1
  (vt+0xB8, with one flag or another team's), the block for the racer, and with a limit (+0x13A0 ≠ 0) reached by its
  score (+0x40; with teams the team's +0x5C4 + 0x30·team) every racer +0 = 1 and the end FUN_003E3000; message 1
  (5 for bomb tag) unless over; then a new spawn (FUN_003E1688). Both: the holder's +0x31 cleared (FUN_002DBD88) and
  its damage mode 1 cleared (FUN_002D2888).
- Steal: vt+0xAC FUN_003E3808(a, b), capture the flag / trial only: k = the flag a carries; when b has no flag,
  offline vt+0xB0 FUN_003E3970: a's +0x31 cleared, b's set with the 3 s cooldown (FUN_002DBD70), the carry time kept
  for the same team else 0, carrier b, message 3. The contact path (FUN_002DBAC0, as tag's) calls vt+0xAC too.
- FUN_003E2B60 per vehicle: bomb tag gives the carrier the damage mode 1 (FUN_002D2860, impact × 4.8 / × 10) and
  clears it on the others (when the damage object's static impact scale +0x10 is above 0); then, with the car in free driving (vt+0x34) and
  FUN_0025F918(car) = car +0x18, once the car is more than 10 m (3-D) from its saved matrix (+0x12CC) the older copy
  (+0x12C8) takes it and becomes the car's respawn point (FUN_005611D8 with the position, Euler "zxy" yaw only) and
  +0x12CC takes the car's matrix.
- The end FUN_003E3000 (offline): +0x12C1 = 1, every vehicle's finish mode and racer +0 = 1, state 6. vt+0x8C
  FUN_003E3C10: FUN_003E3A90(race, 1): the highest score +0x40 and its ties, each vehicle's finish mode, every racer's
  +0x5D / +1 cleared, then +0x5D = 1 for the tied local players; without teams each local player: splash 10
  `hud_you_lose` when not set, else 9 `hud_you_win` (one winner) or `TIE`.
- Messages FUN_003E3EE8(race, vehicle i, m, k), every local player: for player i splash (0x660818)[m] = 19, 18, 20,
  19, 19, 18, 18 with the text +0x13C4[m]; for the others splash 20 with `%s %d %s` (`Player`, i + 1, the text
  +0x13E0[m]) for a local player, `%s %s` (the racer's driver name) for an AI one. Splashes 18..20 are
  `splash_flagmsg_big` with the sounds entries 17 HUD_FLAG_DELIVERED, 19 HUD_FLAG_PICKUP, 18 HUD_FLAG_LOST. With
  teams also 25 / 26 with the team texts.
- vt+0xF0 FUN_003E43D0: player 0's vehicle carrying (holder +0x31): no base → none, one → +0x134C, else its team's;
  not carrying, without teams or one flag: the flag +0x1304; else, while its own team's flag (+0x1328 + 4 · team) has
  no carrier or one of its own team, the other team's flag (team 2 → flag 1 +0x1310, else flag 2 +0x131C), else its
  own flag (none while that carrier is in Stealth).
- Teams and flag modes (traced 2026-12-14): the vehicles' teams are vehicle +0x30. FUN_003E1E00 refuses a racer its
  own team's flag (two flags) while that flag is within √2 m (3-D) of its base; the carry FUN_003E23C8 delivers at
  base k, or with two bases at the carrier's team's base. FUN_003E3258 delivered: with one flag or another team's,
  vt+0xB8 FUN_003DD030 scores 1 (racer +0x40, and with session +0x24 the team's +0x5C4 + 0x30 · team, both not below
  0), the limit is tested against the team's score with +0x12C0, message 1 / 5 and a new spawn; the team's own flag
  goes back to its spawn point without a point, message or new spawn. FUN_003E1758 places flag k at entry +0x0C · k
  (mode 2, once placed, only the flags without a carrier; FUN_003E1AB0 then keeps the entry) and the bases from entry
  +0x24 / +0x30 / +0x3C every time in mode 0, else once (+0x139E, which the set-up clears after the constructor's
  placing). The steal FUN_003E3970 keeps the carry time for the same racer or team. FUN_003E3EE8 adds, with
  +0x12C0 and a message other than 2 / 6, splash 25 (the racer's team 1) or 26 with `red_team_has_flag` /
  `red_team_has_blue_flag` / `red_team_recovered_flag` (taken: 0, 3, 4; mode 2 by flag) or `HUD_for_red_team` /
  `red_team_returned_red_flag` (delivered), and the blue ones likewise. FUN_003E3C10's team branch: team 1 wins with
  +0x5F4 > +0x624, team 2 with less, else `TIE`; `hud_you_win` (9) for the player's team (player +0x30), else
  `hud_you_lose` (10). Ported 2026-12-14 (`mc3::ctf`).
- Draw FUN_003E4918 (race vt+0xA8, from the view draw at 0x511D68 after the glow lists; after FUN_003DD010, the
  pickups): each flag on the ground FUN_003CA320(+0x1378, +0x1370, the flag, 1, 1, k) (one flag: k = 0; two: 1, 2)
  and each base FUN_003CA320(…, the base, 0, 1, i) (one base: 0; two: 1, 2), then, with +0x139C clear (bomb tag
  only; the earlier note said capture the flag / trial), FUN_003E4A90 per flag: a bar 3 m over the carrier
  (+0x1328 + 4·k; not the viewer's own car (player +0x5D = DAT_0061B1E0 +4 and +0x5E clear), nor in Stealth,
  FUN_002DB4A0 = 4): texture DAT_006F4864, FUN_0052ECB8(0, 0x80), z test 2, no z write, model matrix 0x6BBB70;
  two 4-vertex strips along the camera rows (0x70000610 right, 0x70000620 up × 0.1): red 0x8000007F over ±right,
  then green 0x80007F00 from the left edge over right · 2(1 − damage +0x24 / MaxDamage) (0 when MaxDamage <
  damage); then FUN_0052F5A8(0).
- FUN_003CA320(h, size, p, flag, _, k, a6 = 0, a7 = 0) (only with the marker system on, DAT_00618A94): the style
  (DAT_007141B0) 5 `ctfpickupcp` for a flag, else by k: 0 `ctfdropoffcp` (6), 1 `redcp` (7), 2 `bluecp` (8, or 1
  `activecp` when DAT_00619B00 is 4). With a6 = 0 the flares as the marker draw's (the billboard frame at p, h =
  clamp(300, 0, 350): `checkpoint_flare` (cpScaleX, cpScaleY, cpScaleX) and `checkpoint_flaretop` (cpScaleX, h/43,
  cpScaleX) raised by `m_topHeight`·h/43, colour `m_smoke1Color` (+0x30), DAT_70000098 = 0x80FFFFFF, no culls,
  fade or occluder tests), then FUN_00255458(1, 1, 4, the raised y, mcGlow, the flare top's matrix,
  `m_lightGlowColor` (+0x20), 0, flags 0x12, queue 0xC0): FUN_00255458 fills a FUN_00250770 record (size → +0x70 /
  +0x74, the next three → +0x80 / +0x84 / +0x88, the matrix's rows and position, the colour in all four slots,
  +0xA4 / +0xA7 the last two bytes, +0x98 / +0x9C = 1, +0xA5 / +0xA6 = 0, DAT_00615B14 = 300 for the call), faces it
  (FUN_002541B0) and calls FUN_00251AA8(mcGlow, record, 0xC0, 1), whose flag-0x10 path adds only the road
  reflection entry and returns (0x251D28). A flag also gets the spinning `ctf_flag` (DAT_00711C0C): the identity
  scaled by `m_iconScale` (+0x94), raised by `m_iconHeight` (+0x98), turned about y by −2t (FUN_0023F2D0, the game
  clock DAT_0070E524), drawn under the defaults (FUN_002A4EF0, FUN_002A4DE0(0, 0)) in `m_iconColor` (+0xA0) × 1.
  With a7 = 0 the ground discs, additive (FUN_0052ECB8(2, 0x80)) on texture DAT_006F4864, the model matrix
  identity rows at p: a 33-vertex fan at local y 0.1 (centre `m_innerDiscColor1`, the circle table × size
  `m_innerDiscColor2`), then a 64-vertex strip from size (`m_outerDiscColor1`) to 1.5·size (`m_outerDiscColor2`),
  each colour with its own alpha as PS2 halves. World icons vt+0x11C FUN_003E4810: every AI racer and local player (the viewer's own
  only while carrying) through FUN_002FF480(car, colour, type, `Player #%d`, …): a carrier type 3 (`ctf_flag`) with
  immune = its cooldown > 0 (capture the flag / trial), else type 1; colour 1, 0 for a carrier (teams: 3 / 4).
- Ported (2026-12-14, `mc3::ctf`, GU-146): flag mode 0 without teams on one machine: the spawn table, the three
  placings at the load, the update (ground timer, re-pick block, pickup, carry, the wreck's drop, delivery and the
  limit, the shot-type steal, the time limit through racer +8), the bump hand-on, the end, vt+0x8C's splashes, the
  messages (splashes 18..20 and their sounds), the arrow and the cops' point, `Drops` with the score and limit;
  FUN_003E2B60 (bomb tag's carrier damage mode, the 10 m respawn copies; FUN_0025F918 = the number of wheels whose
  +0x171 contact byte is set, so "every wheel down"), skipped in a frame whose ground timer moved the flag.
  The draw (2026-12-14, `ctf::column_discs` / `column_flag` / `carrier_bar`): the flag and base columns with their
  flares, reflections, discs and the flag icon, and bomb tag's carrier bar.

### Paint (type 20, class 0x630268; traced and ported 2026-12-14, `mc3::paint`)

Constructor FUN_003EB138 (0x12E0 bytes on FUN_003D1EB0(race, 0x14)): +0x12C0 the checkpoint records (0x18 bytes
each, count +0x12C4 / capacity +0x12C6), +0x12CC = 100, +0x12D0 = 3.0, +0x12D4 = −1. Slots against 0x62FCE8: +0x08
FUN_005C7970 (frees +0x12C0), +0x30 set-up FUN_003EB1A0, +0x3C FUN_003EB728 (the base, then vt+0x124), +0x40 update
FUN_003EB760, +0x74 FUN_003EC050 / +0x78 FUN_003EC0A8 (the paint calls with the player's team, FUN_00514528 +0x30;
+0x78 also event 0x15), +0x8C FUN_003EC670, +0xEC FUN_003EB558 (sizes the records to the checkpoint count +0x24:
each +0 team 0, +4 −1.0, +8 0, +0x0C..+0x0E cleared, +0x10 −1, +0x14 −1.0), +0xF0 FUN_003EC7F0, +0x104 FUN_005C79C8
(+0x12CC), +0x11C FUN_003EB2E0. The session set-up FUN_0033EB28 gives paint two teams (+0x24 = 2), the limit +0x2C =
60 and power-ups on; every shipped paint race (72) is a team race.

- Set-up FUN_003EB1A0: race +0x668 = session +0x30 · 60 with +0x690 (timed); the base FUN_003DEAB8; +0x12C8 /
  +0x12C9 = 0; every record reset as above; +0x12CC = the record count · session +0x2C / 100 (60 % of the
  checkpoints), +0x12D4 = −1.
- Update FUN_003EB760 (unless +0x12C9): the base FUN_003DD108; FUN_003EB7A8 counts each record's timer +8 down to 0
  and, when it reaches 0.0001, sets the checkpoint's +0x101 and clears +0x100; FUN_003EB8A0: the AI racers
  (FUN_003EB948: an AI racer whose team (list entry +0x40) differs from a record's team, passing that checkpoint
  wide (FUN_003DC3A8(…, 1)) and allowed by FUN_003EC018, paints it, FUN_003EBAB0) and the local players
  (FUN_003EBB30: FUN_003DC3A8(…, 0), FUN_003EBCA8); then, after a paint (+0x12C8), with the end delay +0x12D4 > 0 or
  a timed race's player-0 time out, FUN_003EC140: the team with the most records (team 0, unpainted, excluded;
  a tie keeps the lower team) wins once it holds +0x12CC records, or at the time-out; then FUN_003EC460 (each local
  player's +0x5D = its team is the winner) and FUN_003EC500 (the end, untraced), else +0x12D4 = −1.
- A paint FUN_003EBDB8(time, race, k, racer, team): with session +0x34 set and the record already painted the
  record is cleared (team 0, racer −1), else it takes the team and racer; the record's time +4; the checkpoint's
  look +0x78 = 7 (team 1), 8 (team 2), else 9, with +0x74 = DAT_007141B0[look]; FUN_003EC2D8 recounts each racer's
  score (FUN_003DD0C0, the records it painted) and the three teams' (FUN_003DD0F0); +0x12C8 = 1. FUN_003EBF58 is the
  repaint gate (the record's time against +0x12D0 / +0x12D4).
- vt+0x8C FUN_003EC670: the winner team (+0x5F4 > +0x624 → 1, < → 2, else 0), FUN_003EC460, and each local player:
  `TIE`, `hud_you_win` (its team) or `hud_you_lose` (splash 9 / 10).
- vt+0xF0 FUN_003EC7F0: the nearest checkpoint (3-D) whose record's team is not the player's team, none without.
- World icons FUN_003EB2E0: the AI racers (with session +0x10D) and the other local players by team (colour 3 for team
  1, else 1).
- Teams. A local player's team is player +0x30 (the player object FUN_00514528 / FUN_0051A050 returns), written by
  the player list's constructor FUN_00519900 from FUN_00519B78 over the active players (FUN_00519A98): each session
  player record's wish (+0x114 + i·0x2C +0x20: 2, 1, else none) and the team mode +0x24. Mode 0 puts every player in
  team 0; mode 1 wants every player on the side the wishes favour (team 2 on a tie); mode 3 fills each side up to its
  share; other modes take the shares FUN_00519E88(n) = ((n + (n & 1)·((n & 2) >> 1)) / 2 for team 1, (n + (n & 1)·
  ((~n & 2) >> 1)) / 2 for team 2), swapped toward the favoured side. Each player then moves: a team-1 wish over
  team 1's share goes to 2, a team-2 wish over team 2's goes to 1, no wish takes 2 while it is under its share, else 1
  while that is. An AI racer's team is its list entry +0x40 (DAT_00618B68, 0x470 each), written by FUN_00401D70
  (0x401EC8..0x401F3C) from the set-up's mode DAT_00619B14 +0x24: mode 1 → 2 while i + the local count is below half
  of the local count + the racer count, else 1; mode 0 → 1; otherwise 1 for an odd i + the local count, else 2. A
  racer built from the race's cop records (a cop car's record while they last) keeps the constructor's 0. Every
  shipped paint race has 7 opponents and no cops: with one player and the default mode 2 the player and opponents
  1, 3, 5 are team 2, opponents 0, 2, 4, 6 team 1.
  Offline no player has a wish (traced 2026-12-20). The three sessions (DAT_00619B10 / B14 / B18) are 992-byte heap
  blocks (FUN_004B6A38), which the allocator fills with 0xCD (FUN_003AFDF0); the record's constructor FUN_004BD800 and
  reset FUN_004BD8E0 leave +0x20 alone, and the copies FUN_004BD840 and FUN_004B6E50 only pass it between sessions.
  The only stores of a value are the network's (0x1B2B4C a zero, 0x1B4AC8, 0x1B63E4 / 0x1B6448), found by scanning
  every function that indexes the records. 0xCDCDCDCD is neither 1 nor 2, so FUN_00519B78 takes it as none.
- Helpers. FUN_003EC018 (the AI gate) and FUN_003EC050 (vt+0x74, the player gate) call the repaint gate FUN_003EBF58
  with the racer's team; FUN_003EBAB0 (the AI paint) and FUN_003EC0A8 (vt+0x78, the player paint, then event 0x15
  for the player) call FUN_003EBDB8 with the painter (the local count + the AI index, or the player index) and its
  team. FUN_003EBCA8 offline runs vt+0x74 then vt+0x78; online the host's paint goes through the network session's
  vt+0xD8 (once per 2 s, record +0x14). FUN_003EBF18 starts the paint's blink: record +8 = +0x12D0 (3 s), the
  checkpoint's marker +0xF0 = 1 (blinking) and +0xF8 = 0. The gate FUN_003EBF58(time, k, team): past the record's
  time, only with its blink over (≤ 0.0001) and another team's; at or before it, only within +0x12D0 before; either
  way not in the second before the end delay +0x12D4. FUN_003EB7A8 ends a blink by showing the marker steadily
  (+0xF1 = 1, +0xF0 = 0). The end FUN_003EC500: every vehicle-list car's finish mode (FUN_002DD890(car, 4)) and racer
  +0 = 1, every marker shown and steady, +0x12C9 = 1 and race state 6 (online the session's vt+0x130(6)).
  FUN_003EC140 passes its winner to FUN_003EC460.
- Looks: 7 `redcp`, 8 `bluecp`, 9 `greencp` (the style names at 0x618A98, "Checkpoint looks"): team 1 is red, team 2
  blue, as the drop counter's colours (FUN_002783D0: the other team's `%d/%d` in 0x4C4CB2 for team 1, 0xBF5935 for
  team 2, R | G << 8 | B << 16).
- HUD (FUN_002783D0, type 20): `Painted`, the player's team score and the need (vt+0x104 FUN_005C79C8), then the
  other team's score in its colour; for paint and tag the value keeps DescScale (the box's scale is set to MainScale
  only for the other types).
- Ported (2026-12-14, `mc3::paint`, GU-147): one machine, teams by FUN_00519B78 / FUN_00401D70 (mode 2, no wishes),
  the records, the gate, the AI and player paints, the blink and looks, the recount, the end and the time-out,
  vt+0x8C's splashes, vt+0xF0 (the HUD arrow and the cops), the drop counter's values; the drawing: the world icons
  FUN_003EB2E0 (AI racers by list entry +0x40, the other local players by +0x30: colour 3 for team 1, else 1), the
  local map's checkpoints FUN_00282610 (from FUN_0027FED0 at 0x2805C0 after the racer's finished test: every
  checkpoint not in the racer's passed bits, colour by look 7 (1, 0, 0), 8 (0, 0, 1), 9 (0, 1, 0), else white, alpha
  1, background RegularHeight / DifferentHeight by +0x130, through FUN_00283048 with no pulse), the map's racer
  icons by team (FUN_0027F208 for types 10, 11, 15, 20 with session +0x24: TeamRedIconColor +0x70 for team 1, else
  TeamBlueIconColor +0x80; FUN_0027E7A8 likewise by player +0x30 with FUN_004BE048, which is 1 for type 20). The
  HUD colour's team override (FUN_00271E30: with DAT_00619B00 = 1 and session +0x24, team 1 (0.7, 0.3, 0.3), team
  2 (0.21, 0.35, 0.75), the alpha kept) applies to arcade and network team races (DAT_00619B00 = 1: FUN_0033E850 for
  every arcade type but roam, FUN_001B4890 online), not career (2) or the race editor (4). Ported (`hud_sprites`). The three-team ranking (FUN_003DBD20's team places) has no reader (G-02), so it is not kept.

## `.autox` (FUN_003F1CC0)

Autocross target times, `tune/race/<city>/autox/<difficulty>/<race>.autox`, one line per car:

```
vp_350z_04 0 2 11.133163 23.732971
vp_350z_04 100 2 9.933182 22.032997
```

`<car> <level> <count> <times…>`: the car name is resolved to its index (FUN_004B2A90; unknown names are skipped),
level 0 fills the car's first set and any other value (the files use 100) the second; each time goes through
FUN_005509B8. Storage: world +0x12F0, 0xA0 bytes per car (DAT_006E0174 cars), first set at +0x00 and second at
+0x50, up to 20 floats each, all preset to 120.0. When a level-100 line has fewer values than `count` and its last
value is not 120, the first 0x50 bytes are copied over the second set before the remaining values are filled.

**Autocross (type 21; traced and ported 2026-12-06, `mc3::autocross`, GU-67).** The autocross class (vtable
0x630628, constructor FUN_003F1B28 on the checkpoint base) starts with target time +0x12E0 = 999.0 and personal best
+0x12E4 = 0. Its own slots against the base 0x630770: +0x30 FUN_003F23A8 (start), +0x3C FUN_003F26C8 (splits and the
slots' ranking, every unpaused frame before the update), +0x40 FUN_003F2980 (the base update), +0x54 FUN_003F1CC0
(the `.rac` loader + `.autox`), +0x5C / +0x60 the racer list +0x15D0 / its count (slots + local players), +0xEC
FUN_003F20F0 (set-up at load, FUN_001A9C38), +0xF0 none, +0xF8 the results object (vtable 0x6308B8), +0x138 the lap
FUN_003F24C0, +0x140 the won flag FUN_003F29D0.
- No opponents: the `.rac` opponent parser FUN_003D6E88 sets the race's opponent count +0x18 = 0 for type 0x15, so
  the `Opponent` records (one per shipped autocross race) never spawn and FUN_003D8A88 counts the player alone.
- Loader FUN_003F1CC0: FUN_003D36E8 (the base `.rac` read), then race +0x12D1 = 1 (FUN_003F5808: no won / place
  result splash, FUN_003F4D10), the tables (each car's first `+0x24` entries of both sets = 120.0), the slots
  FUN_003F2B88, and `tune/race/<race>.autox` (0x661C20 `tune/race/%s`, extension `autox`): see `.autox` above for the
  line format. A short level-100 line (fewer values than its count) whose first set's entry count − 1 is not 120
  gets the first set copied over the second after its values are read; the entries still missing are then 180.0
  (the first set from the first missing index, the second one index lower, never index 0).
- Slots FUN_003F2B88: count +0x12F4 = min(session +0x40, 8); +0x40 is FUN_0034B3A8's: 6 for a single-player session of
  type 0x15 (3 / 4 / 5 for the networked ones). Each slot's car is the session slot's (FUN_004BE838: +0x274 +
  0x2C·j), or rand() % the car count on the simulation stream DAT_006D5550 when −1, which every arcade slot is
  (FUN_0034B510 clears all eight: car −1, flag 0, name, skill 0; the career fills them from its race record,
  FUN_004CD2B0). The slot's name is the car table name through the string table (`%s`, 0x661AED). The vehicle
  table DAT_006E0170 is `vehicle.lst`'s `Vehicle` blocks in order (94 cars, read live 2026-12-06).
- FUN_003F23A8 (reset): in a single-player session (DAT_00619B00 = 1, DAT_0061B1E0 +0x28 = 1) +0x12E4 = the
  profile value under key format 0x661C33 with the race id +0x12B4 (vt+0x34 has / vt+0x30 get), else 0; the split
  lists +0x1398.. (8 × 20 floats, 0x50 apart) are reset to −1.
- FUN_003F2D28 (the target, with +0x12E8 = −1, +0x12ED = 0): for each opponent slot j < +0x12F4:
  - car c = session slot j's car (FUN_004BE838: session +0x274 + 0x2C·j; negative → the session's car name
    +0x120 + 0xDF resolved, FUN_004AF820 → FUN_004B2A90);
  - skill p = the slot's byte +0x29C (FUN_004BE870) when its flag +0x278 (FUN_004BE900) is set, else
    rand() % 101 on the simulation stream DAT_006D5550;
  - one more draw r = (rand() & 0x7FFF) / 32768;
  - for each split k < +0x24: t_k = (lo_k + (hi_k − lo_k) · p / 100 + (k / n) · (r − 0.5)) · s. Here lo / hi are car
    c's `.autox` sets (world +0x12F0, 0xA0 per car, the second at +0x50), n = +0x24, and s = 1.1 when session +8 = 2,
    else 1.05;
  - the slot's times go to +0x12F8 + 0x5C·j. The smallest last split becomes the target +0x12E0, its slot +0x12E8
    and its splits +0x12FC.
  - Then every other slot's splits are scaled by 1 + 0.01 · (the number of slots with a smaller last split).
- FUN_003F24C0 (a racer's lap): the lap time = clock − lap start (+0x18 of the racer's 0xA4 record at +0x98); it
  updates the best lap (+0x24) and, when it beats the stored splits or FUN_0035CB18 holds, copies the current
  splits into +0x12FC (outside session type 2). The personal best +0x12E4 takes a lap below it in a one-player
  race.
- The set-up FUN_003F20F0 (vt+0xEC): every non-local racer finished with 600.0; the splits +0x134C.. and the best
  splits +0x12FC.. 599.0; FUN_003F2D28; the racer list +0x15D0 = the local players' records, then one 0x60-byte record
  per slot with best lap (+0x24) and finish (+0x0C) = its last split and its name. In FUN_003F2D28 the slot's car
  comes from FUN_004BE838 again, still −1 in arcade, so FUN_004AF820 resolves the session's car name +0x120: every
  slot draws its times from the **player's** car's rows (the random cars only name them). The session's +8 is the
  weather (`.rinf` reader; the arcade record byte +0x0C in FUN_004BE370), so s = 1.1 in rain.
- Start FUN_003F23A8 (vt+0x30, after the set-up): the personal best from the profile (`r:TI` + the race id), else 0,
  and the splits −1.
- The port names the player through FUN_003D1388 even without physical opponents. FUN_003F29D0's
  finishing place against the timed slots feeds the finish message, stats and tournament scoring.
  The physical grid cannot supply this rank. For the tournament list, equal displayed times favour
  the earlier racer (FUN_003F26C8). The personal best uses the active profile (pc-save.md).
- PC verification with exported PAL assets: `python -B tools/autocross_smoke.py --slow-loss` uses
  a hidden, muted Beachcross race (San Diego id 0x3F), a disposable profile and checkpoint teleports.
  It checks the results row, the saved best lap, restart and process reload. The slow variant also
  waits before each checkpoint to check last place and retention of the faster time. This tests
  race state, not driving or handling. Autocross control state exposes `place`, `target` and
  `personal_best` in seconds for the two times.
- In career (FUN_004CD2B0 fills the session slots: car, the flag +0x278 and byte +0x29C = the record opponent's
  upgrade), FUN_003F2D28 draws each slot's times from its own car's rows with p = that byte (no rand() for p).
  The mediator (`autocross`, vtable 0x6308B8) career vt+0x34 FUN_003F7140 steps the race record's difficulty once
  (+0x07) through vt+0x0C: d = +0x14 · ((r − ((r − f) + 1)) + 1), r = +0x10 / +0x14, f = FUN_003F71E0(r): over the
  racer list's count − 1 slots, s_j = FUN_003F69B0 = (`AiCORangeEnd` +0x0F − `AiCORangeStart` +0x10) / 100 · 0.4
  of slot car +0x58, p_j = FUN_004BE870 (+0x29C, signed, no flag test); for s_j > 0, q = (r − 1) · 100 / s_j ±
  0.5 (+ when q ≥ 0), v = clamp(trunc(q) + p_j, 0, 100), w = (v − p_j) · s_j / 100; f = 1 + the largest w above 0
  (1 with no slot). FUN_003F2B58 stores v at slot +0x54, which nothing reads. Ported 2026-12-14
  (`Autocross::career_step` / `career_difficulty`, `set_target`'s session slots; applied at the race swap with the
  checkpoint mediator's write).
- FUN_003F26C8 also gives every racer of +0x15D0 its results place (1 + the racers with a smaller +0x24, ties per
  FUN_0035CB18 for earlier entries) and then runs the base FUN_003F32C0, whose live place FUN_003DBD20 rewrites the
  local players' (1 for one player); the rank display skips type 21.
- The results screen reads the racers through vt+0x5C / +0x60, so it lists the racer list +0x15D0: the player and
  the slots' records (finished, their last split, the car's name), in finish-time order (FUN_0035D530). Ported
  2026-12-14 (`Autocross::slot_times` / `names` in `App::race_results`; checked on `atl_autox_easy_uptown_race01`:
  the six slots by car name with their times).
- Won FUN_003F29D0 (vt+0x140, at the finish): place 1 + the slots whose last split is below the racer's best lap
  (not counting one FUN_0035CB18 shows the same); every slot record is marked finished; the racer's finish time
  +0x0C = its best lap; won at place 1 (+0xF5 already set: won).
- HUD: the clock shows `TARGET TIME` and the target, or with a personal best above 0 (one local player) the target,
  `PERSONAL BEST` and the personal best; the lap counter shows `LAP TIMES` and the lap-time list with the split
  flash (hud.md).

## `.reset` (FUN_003D59E0, `tune/city/<city>.reset`)

```
2
-152.3 0.2 88.0 270 Garage
0 0 0 0 Origin
```

A count, then `x y z heading name` per point (heading in degrees, reduced by 360 while above 360, stored in
radians; name up to 31 characters): positions/headings at world +0x784 (16 bytes each), names +0x788, count
+0x78C. Without a file: two zeroed points. Point 0 ("Garage") is where FUN_003D2CF0 → FUN_003DC558 places the
player's car when the world starts. With several local players (the player list DAT_0061B1E0, entries whose +0x26 is
clear, counted first), offline and outside the race editor, player k (in list order) starts at the point moved by
`((k & 1) − 0.5) · 2.5` m along (cos h, 0, −sin h) and `(k >> 1) · 6` m along (sin h, 0, cos h). That gives two
columns, with rows going back from the point (the car faces (−sin h, 0, −cos h)). A single player stays on the
point. A user race (session +0x48: the arcade's, the editor's) uses fixed layouts for 2..8 players instead
(0x3DC6F8's switch; `a` across, `b` along as above, k the player's index): 2: a = (k − 0.5)·3, b = 0; 3..4: a =
((k & 1) − 0.5)·3, b = ((k >> 1) − 0.5)·6; 5: a = (k % 3 − 1)·3 (+1.5 for k > 2), b = (k / 3 − 0.5)·6; 6: the same
without the shift; 7: a = −1.5 for k 0 / 3, +1.5 for 2 / 5, else 0, and b = −3 for k 0 / 2, +3 for 3 / 5, −6 for 1,
+6 for 6, 0 for 4; 8: a = (k % 3 − 1)·3 (+0.5 for k > 5), b = (k / 3 − 1)·6. In a network game (+0x108) with enough opponents, players after the first take the
first opponent's `PosDir`, and the opponents' places shift down one. No shipped `.rac` has a `MultiPlayer` block. Engine: `grid_offset`,
`--players N`. race setup code rewrites point 0 (FUN_003D3A68, FUN_003D49D0, FUN_003DFA68).
FUN_0051B618 places a car at (position, heading): it shifts it along the rotated local z by
`bound+0x1C × 0.5 - bound+0x28` and sets the yaw. FUN_0051B718 then writes the car's position (+0x80) and Euler
angles (0, heading, 0) (+0x8C) and calls FUN_002DCFD8. That function casts a ray (mask 0x800) from y + 1 down to
y − 3. On a hit, the position becomes the hit point. The orientation becomes the basis made from the hit normal
and the forward (0, 0, 1) rotated by the heading (FUN_00244F20), converted to Euler angles by FUN_0023FB18 with
order "zxy". Engine: `mc3_assets::reset`, used for the spawn with that height rule (GU-19).

Only point 0 is ever read: the array's readers are the loader, the free (0x3D2C74), FUN_003DC558 (point 0) and the
race setups writing point 0 (0x3D43D4, 0x3D55F0, 0x3DFBAC). Points 1+ (e.g. San Diego's OceanBeach, Airport, Hills,
Downtown, Origin) are unused by the game; some lie above empty space (Hills has no collision under it).

## Race editor layout: `tune/raceeditor/editor.parfileio` (fields FUN_0031AD88)

The only race-editor data on the disc: text layout for the editor's menus. Registered names contain spaces, which
the tune registry removes (tune.md), so they match the file's keys: `Text Scale` → `TextScale` f32 +0x4C,
`Line Height` int +0x54, `Help Text Scale` f32 +0x50, `X Pos` int +0x44, `Y Pos` int +0x48, `RaceInfoHeight` int
+0x3C, `RaceInfo Y` int +0x40, `Text Color` vec4 +0x60. Shipped values: 0.54, 20, 0.73, 54, 100, 0, 81,
(1, 0.788, 0.359, 1). They replace the constructor's values (`userraces::EditorLayout`). User races are saved to and loaded from the memory card (`SaveRaceEditorData` /
`LoadRaceEditorData`, X-21 / X-22).

## User races (the race editor's records, `file01`)

75 records of 0xDC bytes at 0x6BEC8E (after the 6-byte `file01` header: u16 5, u16 0xDC, u16 1; savegame.md), 15 per
city page (record = page · 15 + slot, FUN_0031A978), and the editor's working copy at 0x6C2D08 (the 76th record, not
saved). The editor edits the working copy; saving a slot copies all 0xDC bytes into it (FUN_0031A978, the type first
put right: 7, 4 and 0x14 are kept, any other becomes 7) and writes the file (`SaveRaceEditorData`, FUN_001B0C20,
when a save is loaded, +0x293E0; else FUN_0033B2A8); picking a slot copies it into the working copy
(FUN_0031A370(page, slot), DAT_00616465 = slot).

| Offset | Size | Field |
|---|---|---|
| +0x00 | 18 | the name (C string) |
| +0x12 | u8 | the city (DAT_00619B10's city: 0 SD, 1 ATL, 2 DET, 3 TOK) → setup [0] |
| +0x13 | u8 | time of day 0..2 (FUN_0034F668 cycles mod 3; labels FUN_0034B980) → setup [1] |
| +0x14 | u8 | weather 0..2 (FUN_0034F6C8 mod 3; 2 shows `RO_Snow` in Detroit, else `RO_Rain`; labels FUN_0034B900) → setup [2]; values above 2 are reset to 1 / 0 by the menu (FUN_0034F728) |
| +0x15 | u8 | race type: 7 (ordered, or circuit with laps), 4 (unordered) or 0x14; FUN_0034F578 cycles 7 → 4 → 0x14, and 0x14 forces one lap; any other value becomes 7 → setup [6], race +0x10 (0 with fewer than two checkpoints) |
| +0x16 | u8 | traffic 0..3 (FUN_0034F608 mod 4; labels FUN_0034BA50) → setup [3] (+0x0C, the traffic density choice) |
| +0x17 | u8 | pedestrians (default 3, not edited by the editor menu) → setup [4] (+0x10, the pedestrian density choice) |
| +0x18 | u8 | the checkpoint count (a checkpoint is added only while it is below 0x1F) |
| +0x1A | 32 × 6 | checkpoints: u16 road edge (DAT_0061B170 +0x3C + 0x14 · edge), u8 position along the edge (/ 255, FUN_00501EB8), u8 a (the half-width: marker radius a + a/3, or a + 5 from 15), u8 c (the marker height), u8 unused |
| +0xDA | u8 | laps (FUN_0034F478 steps through 1, 2, 3, 4, 5, 10, 15, 20, 30, 50, 75, 99, table 0x654A54) → race +0x664 `NumOfLaps` unless DAT_00619D84 overrides; 0 becomes 1 |

The marker labels in the editor (FUN_00318B58) are `S` on the first checkpoint (`S-F` with more than one lap), `F` on
the last of a one-lap race (not type 0x14), and the index (`%d`) otherwise. New checkpoints take a = 25, c = 150
(FUN_003167B0); removing the last sets its edge to 10000, position 0x80. The defaults (FUN_00315D00): records
0..59 are named `<city> <n>` (`SD `, `ATL `, `DET `, `TOK ` with n = 0..14, `%s%d`) with the city 0..3 by group of
15, records 60..74 `N <n>` (n = 1..15) with city 0; every record has time 1, weather 0, type 7, traffic 2,
pedestrians 3, no checkpoints and one lap. The working copy is named `0o0o0o0o0`. Clearing all (FUN_0031AEB8) zeroes
each record except one lap. Ported as `userraces::UserRaces`.

### Racing a user race (FUN_003D3A68)

The race load FUN_003E9FF0 runs FUN_003D3A68 for a session with a user race (+0x48) on the working copy; ported as
`userraces::to_race` (`mc3 --user-race FILE:N`, the record's city / time / weather scene and its traffic and
pedestrian options as the set-up's [0..4]):

- Online only (DAT_00619D5C +0x10 ≥ 0 and ≠ +0x18): a working copy that differs (FUN_00432CE8) from slot
  60 + DAT_006E0668 (the `N <n>` records) is copied there and the index steps 0..14 (FUN_004BBCE0(0x6E0398, …)).
- Race +0x10 (the type) = working +0x15 with two checkpoints or more, else 0; race state +0x18 = 0.5, +0x1C = 3.0;
  +0x668 (`RaceStartTime`) = 0; +0x664 = +0xDA laps, or DAT_00619D84 when non-zero; +0x684 = 1, +0x688 = 200.0,
  +0x68C = 5.0; the `RacePreAudio` bytes +0x678..+0x67D = 0, 0, 0, 0, 1, 0 and `RaceDurAudio` +0x67E..+0x684 = 1
  (the `.rac` keys FUN_003D49D0 reads into those bytes at 0x3D4C1C..0x3D4D58); then vt+0xC4 and vt+0xC8, and the
  shortcuts +0x4C are freed (count 0).
- Opponents +0x18 = min(session +0x40, 4), 0 in a network game (FUN_004B7218). Ported (`userraces::to_race`, below).
- With two checkpoints or more (and DAT_00616466 clear) reset point 0 (race +0x784) is entry 0's road point
  (FUN_00501EB8) with heading atan2(−x, −z) (FUN_0041CC00) of a direction d: FUN_00506AD0(routing, r0, r1) gives the
  second road of the expanded route (FUN_00505B48 → FUN_005060A8, 20) from entry 0's road to entry 1's (r1 itself
  when they are the same). With none, or r0 itself, d = (p1.x − p0.x, −p0.y, p1.z − p0.z) normalised (0x3D432C
  stores 0 at y before subtracting p0.y). Else r0's edges are scanned in order, and for each the next road's edges,
  for an edge leaving the start vertex, then the end vertex (vertex +0x18 the first edge leaving it, +0x1A the
  count): d is the tangent (+0x0C, not normalised) of the vertex found (the edge's other vertex only when the two
  coincide); none found gives the straight d. Fewer than two checkpoints: the origin, heading of (0, 0).
- Checkpoints +0x24 = count − 1, or count with more than one lap; 0x140-byte records built like the `.rac`'s
  (FUN_003C9670, the defaults), then FUN_003161F0(record k, entry k + 1) — with laps the last record takes entry 0
  (the start is the finish): +0x120 a, +0x124 = +0x44 b (a + a/3, or a + 5 from 15), +0x11C = +0x40 c, +0x128 5.0,
  +0x130 0 (Normal), the matrix at the entry's point dropped by FUN_003C9E30, +0x00 0. +0x131 (`RespawnAllowed`) is
  not written and keeps the heap's fill 0xCD (FUN_003AFDF0; the fill flag DAT_00618D3C is set once, by App_Main at
  0x1A0E0C), so it counts as set: the player respawns at the last checkpoint. FUN_003DA000 links them.
- Each opponent i: a racer (FUN_003D1060) with its car from the session's slot (FUN_004BE838 on DAT_00619B10, else
  DAT_00619B14, else the default name 0x65FBA9), the slot's paint / config (FUN_004BE900 / FUN_004BE8D0 /
  FUN_004BE870), placed at p0 + FUN_003D3878(d, i): with d = (x, y, z), offsets 4·(x − z, 2y, z + x),
  4·(x + z, 2y, z − x), 4·(−x + z, 2y, −z − x), 4·(−x − z, 2y, −z + x) for i = 0..3; y from a ray (mask by
  DAT_00619EEC vt+0x60) from y + 3 to y − 3, the hit's y + 1 on a hit; heading atan2(−x, −z); flags +1 = 1, +2..+7
  = 0, +0x10 = 0; bytes +0x5C / +0x5D / +0x61 = 0xFB / 0xFC / 0xFC when the profile's FUN_004D4930 / FUN_004D4908 /
  FUN_004D4958 are set (never used, traced 2026-12-20: only FUN_003FC768 takes a record's +0x58..+0x61, to path
  +0x1A0..+0x1A9, and FUN_00402700 calls it for the racer path alone (0x4028E0), not for the user-race path of
  0x402874). The ray passes nothing left out, type and include masks −1 and list mask 1 (0x3D4714..0x3D4760): the
  static list, so the city and the static props, not the other cars (shadows.md "The query"). The records come from FUN_003D1060 → FUN_003D1148 (throttle limit +0x0C 1, the rubber band
  +0x14..+0x34 −1, the personality bytes +0x58..+0x61 −1, +9 = 1 a competitor, no route) and take no mask (the
  session's +0x3D4 is the `.rac` parser's). Ported 2026-12-14 (`userraces::to_race` / `grid_offset` /
  `DEFAULT_CAR`, the ray and the slot's config in the opponent load; MenuCustom's opponents and the mediator's slots
  from the arcade, `--opponents N,M` from the command line; GU-159). The arcade's mediator set-up FUN_004CD108 takes the
  race index −1 for a user race (its own test of set-up +0x48 at 0x4CD168, not FUN_004BE668, which would give the
  slot byte +0x47), so it finds no race record.
- Their path (traced 2026-12-14, opponent-ai.md "Racer creation and path classes"): with session +0x48 every racer
  gets the user-race path FUN_00415CF8 (vtable 0x6314E8, racer +0x84 = 7) on the base FUN_003F99E8: the target
  object at +0x1D4 (FUN_004FE1E0, its vtable 0x631448 at +0x1E0, the checkpoint at +0x1E4, its index +0x1E8 = −1),
  +0x1C8 = +0x1D0 = +0x1C4 = 0, +0x1C1 = 0, the ordered flag +0x1C0 = 1, then the reset FUN_00415EB0: the base reset
  FUN_003F9E78, +0x1D0 = 0, +0x94 = +0x24 = +0x88 = 1.0, behaviour 5 (the chase, FUN_003FC3D8(path, 5, 0)), +0x10 =
  FUN_0040B910(+0x190) and its planner flags FUN_0040B940(1) / B958(0) / B950(0), +0x1C1 = 0, +0x1E4 = 0, +0x1E8 =
  −1, +0x1C4 = 0. The set-up vt+0x0C FUN_00415DF0: +0x1C8 the race (DAT_00618AE0 +4), +0x1CC the racer's 0x60-byte
  checkpoint record (race +0x5B8 + i · 0x60 for its place i in the racer list DAT_00618B68, stride 0x470), +0x1C0 =
  0 for race types 4..6 (unordered) else 1, then vt+0x10(1). Each frame vt+0x44 FUN_00416150: with no target, or
  when the racer's +0x170 → +0xC vt+0x30 reports so, FUN_00415F48 picks one; else every 20 s of race clock
  (DAT_00619DB8 +0xC past +0x1C4 + 20) FUN_003FB8C0 and +0x1C4 = the clock; then FUN_003FC940 (the personality
  reactions). FUN_00415F48: the record's next checkpoint (+0x30) when ≥ 0; else the first not passed (bits +0x48)
  when ordered, or the nearest not passed to the car (squared 3-D, from FLT_MAX DAT_00663DA0) when unordered; none
  sets +0x1C1 (done); a pick sets +0x1D0 = the target object. The target (vtable 0x631448): vt+0x0C FUN_00414328 the
  identity rows (DAT_006BBB70) at the checkpoint's position +0x110..+0x118, vt+0x10 FUN_004143F8 zero velocity,
  vt+0x14 FUN_00414440 (r, r) = the checkpoint's +0x120 (a) returning 0.5, vt+0x18 FUN_00414430 the range +0x120.
  So the racers chase (behaviour 5, opponent-ai.md) each checkpoint in turn, reached within a. The frame's test
  (traced 2026-12-14) is the current behaviour's (+0x170, its vtable at +0xC) vt+0x30, FUN_005C7ED8: its bytes
  +0x158 and +4 both set, which the chase's goal FUN_0040BD20 sets together (0x40BFD8 / 0x40BFE0, after the planner's
  FUN_0040E9F0) once the xz distance is within the target's vt+0x18 range, so an arrival picks the next checkpoint.
  FUN_003FB8C0 is FUN_003FD9D8(path, 2), the nitro request (path +0x132 = 2, opponent-ai.md; race.md
  "Racer events"): a user race's opponents ask for nitro every 20 s of race clock while chasing. FUN_0040BA58 (the
  chase's waypoint mode) does nothing while the x-z distance is below the target's range or below 1 + 79·k m.
  Ported (`userraces::RacerAi` on `hookman::PointChase`, driven like the hookman's point chase; a new plan clears
  the done flags).

FUN_0031AB48 (the arcade's race type −1 and the editor) accepts the working copy with 2..=32 checkpoints when one lies
more than 40 m (straight) from the first (`userraces::raceable`). Without a road graph (DAT_0061B170 = 0) the count
alone decides. The graph's constructor FUN_00501568 sets the pointer and its destructor FUN_00501620 clears it
(0x501774). The front end holds one: its load FUN_001BE628 walks the graph's roads and its camera path FUN_00322618
reads it, both without a null test. So the arcade measures on the graph of the city behind the menus, also for another
city's record, whose edge numbers then mean other roads (`userraces::raceable_in_menus`). An edge past the loaded
graph's end reads beyond the array in the game; the port accepts the race then (no defined result to port).

### The editor's editing mode (traced 2026-12-14)

The editor object (its fields below as e+…) edits the working copy's packed checkpoints DAT_006C2D20 in the city,
with a cursor on the road graph and the player's camera (player +0x6C → +0x70) above it. Ported: the edits
(`userraces::Editor`: add, remove, step, nearest, height, width), the pad update (`Editor::update`), the cursor move
(`cursor_move`), the snap and camera (`snap`, `RoadGraph::nearest_edge_3d`), the constructor (`Editor::start`),
the 3-D draw and labels as lists (`draw_list`, `label`); not yet the panel, the select map or a host app state. Its pad update
FUN_00318360 (called from the game loop at 0x1A3558 / 0x1A3580) reads the newly pressed buttons of pad DAT_00619B08
(`(DAT_006BB588 ^ DAT_006BB57C) & DAT_006BB57C`, movies.md's bits) and draws the label 0x64C414 (FUN_003207F8):

- R2 / L2: the next / previous song (audio events 0x23 / 0x22, audio.md), unless the front end's screen +0x128 has
  +0x44 bit 0; both first FUN_00272BF8(player HUD, 1).
- L3: toggles the move flag DAT_0061646C (from clear it first selects the nearest checkpoint, FUN_00316370).
- With e+0x10 set the update goes to the sub-menu FUN_003181E8 instead. Else, unless DAT_00619958 +9 or the pause
  (FUN_00338FF0) holds: no checkpoints clears the selection (e+0x1A = −1); a running message (HUD +0x50 slot 0x17
  while e+0x14) is closed when FUN_00296A50 reports it done (e+0x14 = e+0x15 = 0). Then the cursor moves
  (FUN_00317480) and snaps (FUN_003179B0), and:
  - R1 / L1 (8 / 4): the next / previous checkpoint (FUN_00317ED0(e, 0 / 1), wrapping; from no selection the first
    for both), or with no selection the nearest (FUN_00316370); sound DAT_006B50C0 +0xC8 / +0xC0.
  - cross (0x40): adds the cursor's checkpoint (FUN_00317348) unless the move flag is set (then it clears it).
  - circle (0x20), with checkpoints: removes the selected one (FUN_003171E0).
  - triangle (0x10): toggles the view e+0x13 (0 overhead, 1 close) and sets the camera blend DAT_00616464; sound
    +0xB8.
  - up / down (0x1000 / 0x4000): the cursor's height c e+0x20 += 5 while below 200 / −= 5 while above 15, copied to
    the selected checkpoint's byte 6; sound +0xC8.
  - left / right (0x8000 / 0x2000): the width a e+0x1F −= 1 from 4 / += 1 below 25, copied to byte 5; sound +0xC8.
  - select (0x100): e+0x15 = 1 and toggles e+0x16 (sound +0xD4); square (0x80) with e+0x16 clear toggles e+0x15
    (the map; when it clears, the HUD +0x1C vt+0x40(1)).
- FUN_00317348 (add): below 0x1F checkpoints the cursor's edge / position / a / c (e+0x1C, +0x1E, +0x1F, +0x20)
  become entry `count`, selected, count + 1 (sound +0xAC); at 0x1F a HUD message (slot 0x18, string 0x64C397)
  when HUD +0x50 +0x84 is set.
- FUN_003171E0 (remove; no selection first takes the nearest): the last entry is overwritten with edge 10000,
  position 0x80, a 25, c 150; any other is removed by shifting the later ones down; then selection −1, count − 1
  (sound +0xB0).
- FUN_00317ED0 (step): the selection ± 1 wrapping over the count; the cursor takes the entry's fields and point
  (e+0x24 and the snapped e+0x30); the camera jumps there when more than 100 m away (view 1, or view 0 with e+0x15).
- FUN_00316370 (nearest): from the selected entry's distance (10000 without one), the entries within that + 0.1 m
  of the cursor e+0x24, in order; with a selection the first such entry after it is taken at once; else the last
  nearer one (with a selection and none after it, the first found). The camera jump and the cursor as in the step.
- FUN_00317480 (cursor move): the speed is 75, or 400 when the player's camera +0x1C +0x28 is set; each stick byte
  (pad +0x1C0 block: +0x546 / +0x547 the right stick x / y, +0x544 / +0x545 the left) maps to (b − 127.5) / 127.5
  clamped to ±1, shaped by FUN_0058EF38(v, 0.3) and × speed × DAT_00618E20 (the frame step). View 0: the cursor
  x += right x, z += right y. View 1 adds the left stick: the camera turns (FUN_0023F1A0) by the left y in degrees
  (undone when the camera's +0x2C axis leaves ±0.75), moves the cursor along the camera's +0x28.. axis by the right y
  (× 0.25 at speed 400) and turns about y (FUN_0023F088) by −(right x + left x) / 40 (/ 160 at speed 400). The
  cursor goes back to the snapped point when it is more than 20 m from it in view 1 or no stick passes ±0.5; else
  without the move flag the selection clears.
- FUN_003179B0 (snap): the query is (cursor x, the last snapped y e+0x34, cursor z); the nearest edge to it
  (FUN_00501BD8 in view 0, FUN_00501880 in view 1; none or out of range does nothing), its parameter FUN_00502410
  (= FUN_005021D8) → the snapped point e+0x30 (FUN_00501EB8), e+0x1C the edge, e+0x1E the parameter × 255; with
  the move flag and a selection the entry takes them. The camera (a 4 × 3 at camera +0x10: rows +0x10 / +0x1C /
  +0x28, position +0x34) eases 0.1 of the way to (snap.x, snap.y + 70, snap.z + 3) in view 0 (e+0x34 += 3), or to
  (snap.x, snap.y + 4, snap.z) in view 1 (then kept 0.5 m above the road point of e+0x30). With DAT_00616464 its rows
  blend by FUN_00241918(k, cam, cam, target): view 0 k = new y / (road y + 70) toward the rows stored at
  0x317B94.. ((0.5, 0, 0), (0, 0, −0.7), (0, 0.7, 0), not orthonormal); view 1 k = 1 − (new y − (road y + 4)) /
  (road y + 70) toward FUN_0023F0C0's Rx(k · π/2 − π/2) (FUN_0023F738: rows (1, 0, 0), (0, c, s), (0, −s, c)); k ≥
  0.99 ends the blend instead. Then FUN_00502D98(50, graph, 0, camera) (traffic view 0 at the camera, +8 = 50).
- FUN_00241918(t, out, in, target): quaternions of both (FUN_00243A00: the branch by the largest of the trace and
  the diagonal, FUN_0041D800 with ties to the earlier), `in`'s negated when their dot is negative, FUN_002436B8's
  slerp (θ = acos |dot| (FUN_0041CB50), `in` when sin θ = 0, else sin((1 − t)θ) / sin θ, sin(tθ) / sin θ, then
  normalised), back to rows (FUN_002406D8), the translation lerped by t.
- FUN_00501880 is FUN_00501BD8 in 3-D: y joins the end tests' dot products and an edge only wins when the query's y
  is within its vertices' y range ± 3.1 (`RoadGraph::nearest_edge_3d`). Both start from FLT_MAX (DAT_0066DECC /
  DAT_0066DEC8).
- FUN_00316DA0 (random, from 0x359F80): the seed DAT_006D5558 = DAT_00618E3C, FUN_00317178, then a count by
  e+0x19: 1 → rand % 9 + 2, 2 → % 11 + 10, 3 → % 11 + 20, else % 23 + 8; type 7 uses the generator FUN_003167B0
  (`RoadGraph::random_race`), others random edges (rand % edge count, graph +0x38) and positions (rand % 256), the
  first from e+0x1C / +0x1E unless e+0x18; every entry a = 25, c = 150; selection −1 and the HUD message slot 0x17
  (string 0x64C38A).
- FUN_0031A7A8(e, slot) (load, from 0x35C110): slot (page DAT_00619B10's city · 15 + slot) → working copy,
  DAT_00616465 = slot, message 0x64C5D2. FUN_0031A978 (save, from 0x359FBC) as above.
- FUN_00315FE0 (race it, from 0x1A62C4 / 0x35A044): the arcade session (FUN_004BFB50; DAT_0061B178 = 0) with +0x47
  the slot, +0x48 = 1, the race name 0x64C18F, FUN_00315B48 unless DAT_00616467; +0x0C / +0x10 the record's traffic
  / pedestrians; +0x18 the type (0 with fewer than two checkpoints unless DAT_00616466; a type other than 7 / 4 /
  0x14 becomes 7; laps 0 become 1); DAT_00619B00 = 1; players +0x4C = +0x50 = 1, +0x54 = 0; the player's car from
  the garage slot DAT_006F2CF2 (DAT_006E0900, or the showroom DAT_006E2778 with DAT_006F2CF0); paint (0x14) has no
  opponents (+0x40 = 0); +0x34 = 0, +0x3C = 1, +0x2C = 100, +0x1C = 0, +0x30 = 0, +0x124 = the pad, +0x128 =
  +0x12C = 0.

### The editor object, its draw and its app state (traced 2026-12-14)

- The app states are named by the table 0x619960 (Invalid 0, Boot 1, Game 2, Replay 3, Movie 4, Garage 5,
  RaceEditor 6, MC3Frontend 7, Quit 8) and the app requests (DAT_00619958 vt+0x0C(n)) by 0x619988: None 0,
  PauseSimulation, ResumeSimulation, PauseLocally, ResumeLocally, FastForward, LoadRace 6, ResetRace, FadeToBlack,
  KillRace, KillAmbients, KillConditions, KillCPVs, KillCity, StartReplay, EndReplay, StartMovie, EndMovie,
  LoadGarage 18, KillGarage, KillFrontend, LoadRaceEditor 21 (0x15), LoadMC3Frontend, LoadCarViewer, ChangeLanguage,
  QuitApplication. The race-editor state's vtable 0x6239C0: enter FUN_001AA730 (loads `mcstrings04` and
  `mcloadstrings`, strings.md; creates the editor FUN_0031ACE0 at its end, then FUN_0024ADE0(10)), exit FUN_001AA868
  (destroys it, FUN_0031AD18 → vt+8(3)), its update FUN_001A3530 (from 0x1A2490): the editor's pad update
  FUN_00318360, the players FUN_0051A100, the world FUN_003EAFA0, and unless DAT_00619958 +9 the rest of the game
  loop's updates (the road graph FUN_00502CD0, traffic, the city).
- Requests for LoadRaceEditor: the pause's Exit to Race Editor FUN_00358318 (after FUN_00339200; career
  DAT_00619B00 = 2 first FUN_004BFD60(DAT_00619E00, 5); offline FUN_00315B40 unless session +0x48, and
  DAT_00619DB8 vt+0x0C(4) unless the app state is 7; online DAT_00619D5C vt+0x1C(1); then set-up +0x108 = 0 and
  +0x54 = 0); loading a race of another city (FUN_0031A598 at 0x31A774 with the received race's city, and the load
  screen's FUN_0035C0E8, which for the session's city loads in place with FUN_0031A7A8 and otherwise sets the
  set-up's city DAT_00619B14 +0, picks the record FUN_0031A370 and reloads the editor there; ported as
  `App::editor_in_city`).
- FUN_0031A598(e, n): the network slot n (record 60 + n, 0x6C201E) → the working copy, DAT_00616465 = n; in the
  session's city the HUD message slot 0x17 (FUN_00296968 / FUN_00296BA8 with `RaceLoaded` / FUN_00296758) and
  e+0x14 = e+0x15 = 1, e+0x16 = 0; else the set-up's city = the record's and LoadRaceEditor.
- The editor object (0xC0 bytes, DAT_00616468, vtable 0x6284B0, built on FUN_0055F268, the tune base; the
  constructor ends by loading `raceeditor\editor` over its layout, FUN_0031AD58 → FUN_0055F3D8, "Race editor layout"): FUN_00315810 sets e+0xB0 the label style FUN_003EEB58 at scale 1.3, a = 25, c
  = 150, e+0x10 = 0, the cursor's points (e+0x24, e+0x30) at the page city's first `.loc` record's start beacon
  (city record DAT_00619D4C + city · 0x4C → +0x20 → +0x14), the close view (e+0x13 = 1) with the map (e+0x15 = 1),
  edge 0, position 0, e+0x14 = e+0x16 = e+0x12 = e+0x19 = 0, selection −1, DAT_00616465 = DAT_00616467 = 0; the
  panel's layout e+0x3C 50, +0x40 90, +0x44 70, +0x48 70, +0x4C 1.0 (text scale), +0x50 0.8, +0x54 20 (line step),
  colour +0x60..+0x6C (0.7, 0.5, 0.14, 1.0), the working copy's city (+0x12) = the page city, e+0x70 the font
  `smallspace`, e+0x80.. an identity 3 × 4, e+0x0C the `pause.swf` movie (FUN_00320458; ShowBar per frame) and e+0xB4
  the sound player FUN_00449B58 (DAT_00619318 +0x28, volume 1.0) that FUN_00318AF0 plays through.
  (`Editor::start`.)
- FUN_00318ED8, the 3-D draw (renderer 0x511E98; nothing while DAT_00619958 +9): overhead, the cursor's discs
  FUN_003CA320(c, a, snapped + (0, 3, 0), 0, 1, 0, a6 1, a7 0); each entry whose rank FUN_00318948 (1 + the earlier
  entries within 0.1 m of its point) is 1, or the last: FUN_003CA320(c, a, point, 0, 1, k, …) with k 1 for the last
  entry with laps ≤ 1 and for entry 0 with laps > 1, else 2; close view a6 = 0 / a7 = 1 (flares), overhead 1 / 0
  (discs). Labels FUN_00318B58 for every entry but the selection in order, then the selection's. The editor runs
  with DAT_00619B00 = 4 (app state 6's enter FUN_001A6050, below), so k 2 draws `activecp` (FUN_003CA320 picks
  DAT_007141B4 for k 2 in mode 4, else DAT_007141D0 `bluecp`; k 1 DAT_007141CC `redcp`; else DAT_007141C8
  `ctfdropoffcp`). FUN_003CA320's flare height is its argument h (`checkpoint_flare_short` scaled (sx, h, sx) below
  56, else the flare and the top at clamp(h, 0, 350) / 43) and its discs run from `size` to 1.5 · `size`.
  Ported (`Game::editor_markers` in the instance slots the load makes, `userraces::CHECKPOINTS` + 1; the labels
  in `world_label_layers` through `worldlabel::editor_text`; none while EditorPause holds the simulation paused).
- App state 6's enter (manager state 6 = FUN_001A6050 by the jump table 0x6386A0; request LoadRaceEditor 0x15 →
  FUN_001A7C28 → FUN_001A55D0(6)): the session from DAT_00619B14 (its city's lock FUN_004D42A8 clears the city to 0),
  its race name the city record's (+0x18, FUN_004B7A98), game states 0..2 torn down (the city kept when the set-up
  matches the session's), the loading screen FUN_001AA9E8(0, 0, 1), then DAT_00616466 = 1 and FUN_00315FE0 (the
  editor's session is a user race with the working copy; with DAT_00616466 the type is kept below two
  checkpoints), DAT_00619B00 = 4 (0x1A62E0), the set-up's car (+0x120) from the showroom's first record 0x6E2778
  (FUN_004AE0A8), the session's per-race fields reset, game states 3 and 6 reloaded, DAT_00616466 = 0, the player
  HUD's FUN_00272A28(…, 0), state 0 started again and the race state set to 1.
- FUN_00318B58(e, i): `S` (laps < 2) or `S-F` in (0.25, 1, 0.675) for entry 0, `F` in (1, 0.2, 0) for the last
  with laps 1 — neither for type 0x14 — else `%d` of i in (0.436, 0.285, 1); the selection (1, 0.79, 0.36), or
  (0.9, 0.5, 0.9) with the move flag; drawn by FUN_003EFB88(range, e+0xB0, colour, point + (0, 4, 0), offset,
  text) with range 70 / offset (0, −0.2 − rank · 0.05) in the close view, 110 / (0, −rank · 0.05) overhead.
- FUN_003EFB88: the point projected (FUN_00531678); drawn only with 0 < 1/w < 1 and GS x, y within 1024..3071, z
  within 0..4095; the screen point plus offset × (frame width, height) (DAT_0070E510 / 514), the text at its y − 15
  (FUN_002BC8A0 with the style's scale and font), alpha ((1 − clamp((d − range/2) / (range/2), 0, 1)) · 255 + 1) / 2
  with d the camera's distance (DAT_70000640..). (`userraces::EditorLabel`.)
- FUN_00319840, the panel (renderer 0x511F34): nothing while DAT_00619958 +9, the front end's screen +0x128 has
  +0x44 bit 0, or e+0x10. With e+0x16 (select's help view) FUN_00319140 draws instead. Else, with the map shown
  (e+0x15): the movie's `showMenus` (set once: `darkenIt` 0, `showMenus` 1, `colorBase` 0x1E4680, `colorRim`
  0xE4E4E4, `colorMenuHighlight` / `colorTitle` 0xFFB000, `alphaBase` 40, `alphaRim` 95), `sectionName` = the race
  type's name (FUN_0033EBD0(type, laps)), `offSetX` (e+0x44 − 30) · 640 / W, `offSetY` (e+0x40 − 3) · 480 / H,
  `targetMenuHeight` e+0x3C, `targetMenuWidth` 700, `highlightOff` 1; texts in `smallspace` at scale e+0x4C in
  colour e+0x60: `RE_Current_CP` + the selection (`-` without one) at (70, 84), `RE_Help_Help` at (70, 104),
  `RE_Radius` + a at (0, 84) and `RE_Height` + c at (0, 104) (the text record's box W − 70 by H, format word 2 for
  the first two and 4 for these; FUN_002BB7C8's flags are not traced), then the first
  entry on a railway road (edge +0x10 → road kind 3) shows `RACE_HAS_CP_ON_RAILROAD` at (0, H − 85); else, the last
  road read (the last entry's, or the cursor's with none) being a railway shows `NO_AI_ON_RAILROAD` (box flags 9:
  centred and wrapped, +0x14 = 95, +0x18 = W − 95). The movie is drawn without a step (FUN_00320F80(…, 0)); the pad
  update FUN_00318360 sets its `ShowBar` 0 first and steps it (FUN_00320AE8(movie, 1, 1, dt −1): the frame step,
  `system` `ps2`) after the song keys. As `pause.swf`'s first step initialises `showMenus` to 1 before the first
  draw, the set-once colours never run. Ported (`Editor::panel_texts`, `userraces::panel_globals`,
  `editor_panel_layers`; the box flags as hud.md's, flags 9 through `Font::layout_centre_wrap`).
- FUN_00319140, select's view (e+0x16; traced 2026-12-14, not a map): the same set-once globals, `sectionName`
  `Show_Help`, `offSetX` as the panel's, `offSetY` (e+0x48 − 2) · 480 / H, `targetMenuHeight` e+0x54 · 18,
  `targetMenuWidth` 700, `highlightOff` 1, the movie drawn (FUN_00320F80(…, 0)); then ten texts through one box
  (flags 0x50A, origin (0, 0), +0x18 = W − 2 · e+0x44, box scales +0x30 = e+0x50 (0.8) / +0x34 = 0.9, colour
  0xCCCCCC with alpha e+0x6C) at (e+0x44, e+0x48) at scale e+0x50 in e+0x70: `RE_Help_Help`, `RE_Help_Toggle_Map`,
  `RE_Help_Delete_CP`, `RE_Help_Place_CP`, `RE_Help_Camera`, `RE_Help_Menu`, `RE_Help_Mod_CP_Value`,
  `RE_Help_Select_Dif_CP`, `RE_Help_CP_Rad_Ht`, `RE_Help_Grab_CP`, the box's y origin +8 raised by 7 after each.
  FUN_002BC8A0 multiplies its scales by the box's +0x30 / +0x34, starts the pen at the box's +4 / +8 (+0x14 when
  wrapping out of range) and afterwards writes it back: with flag 0x100 x 0 and y (int)(pen y) + the font's +0x28,
  else the pen. FUN_002BC8A0 never reads bit 0x400. Flag 8 wraps at +0x18 on the scaled x, new lines from +0x14 =
  0. Ported (`userraces::help_globals`, `HELP_TEXTS`, `Font::layout_pen`).
- FUN_003181E8 (the frame while e+0x10): polls the save manager (FUN_001AE720(DAT_006144F0)); nothing while it
  runs; on 0 e+0x10 = 0, the pause closes (FUN_0033B2A8), the front end +0xF8 vt+0xA8(1) and the HUD is shown again
  (FUN_00272BF8(hud, 1), FUN_00272A28(hud, 0)); the card errors −20..−9 set the front end's +0x21A to 1, 0 (−19), 3,
  5, 2, 4, 6, or 7 for −13..−9, and open the card-error screen (FUN_003466E0), as race state 10's save does
  (savegame.md). So e+0x10 is "saving".

### The editor's menus (traced 2026-12-14)

The front end's menu set (FUN_00341DA8) builds the editor's screens with the race editor's set (its second argument
set, the third clear), each on MenuSimple (FUN_0037F5A8) with the overrides activation +0xDC, deactivation +0xE0
(FUN_00380250), items +0xE4, update +0x24 (the heading FUN_00346FD8 while shown) and for some events +0x1C; the screen
switch FUN_00339D58(n) takes them from the front-end manager:

| Screen | Field | Class (constructor, vtable) | Heading |
|---|---|---|---|
| 0x0F | +0x38 | MenuRaceEditor (FUN_00359DC8, 0x62A0D8) | `EditorPause` (0x656928), list title `Pause Menu` |
| 0x10 | +0x3C | MenuGenRandom (FUN_00350C78, 0x629638) | `RandomRace`, title `Generate Random Race` |
| 0x16 / 0x17 | +0x4C | MenuReSaveSlot (FUN_0035C5E0, 0x62A518); FUN_00339228 sets the front end's +0xE8 = 0 for 0x16 (load), 1 for 0x17 (save) | `LoadScreen` / `SaveScreen` |
| 0x18 | +0x50 | MenuRecentSlot (FUN_0035B9D8, 0x62A2F8), with a help box `online_help` (360 × 600) showing `Explain_what_online_means` | `RecentRaces` |
| 0x1D | +0x70 | MenuEditorRaceOptions (FUN_0034F230, 0x629308) | `OptionsScreen`, title `RE_RACE_OPTIONS` |
| 0x3F | +0xE4 | MenuRECityChange (FUN_0035BF98, 0x62A408) | `LoadRace` |
| 0x40 | +0xE0 | MenuRacename (FUN_0034ED38, 0x6291F8): the name keyboard | (frontend.md "Keyboards") |

- Opening it: in app state 6 the game loop's start test (FUN_003EA310) runs FUN_00318118 for a newly pressed start
  (0x800) while the simulation runs: unless the front end is busy (its vt+0xB4) or a screen is up, e+0x16 = 0, the
  front end's +0x220 = 0, screen 0x0F through FUN_0033A188, FUN_0033A588, the front end's vt+0x6C(1) / vt+0xD4(1),
  then app request 1 (PauseSimulation); with a screen up it runs FUN_0033A6B8 instead. While paused, start with the
  front end's +0x21B set and FUN_003180C8 (the screen shown: its vt+0xD8(1)) closes the pause (FUN_0033B2A8). The
  main menu's `GE_EXIT_TO_RE` and the race pause's Exit to Race Editor both ask MenuConfirm 9
  (`PM_AreYouSureExitToEditor_Warn` from a race below state 6, else `PM_AreYouSureExitToEditor`), whose yes is
  FUN_00358318 (above).
- EditorPause's items (FUN_0035A140, `PauseMenuList`; the front end's +0x21B = 1, +0x220 = 0): `ContinueEditing`
  (FUN_0033B2A8, the pause toggle); `LoadRace` (screen 0x3F); `RE_LOADRECENTSLOT` (0x18); `RE_SAVE_RACE` with a save
  loaded (DAT_006144F0 +0x293E0), else `RE_STORE_RACE_TO_SLOT` (both screen 0x17); `RE_RACE_OPTIONS` (0x1D);
  `RE_CLEAR_RACE` (MenuConfirm 0x10); `RE_GEN_RANDOM` (0x10) unless the type is 0x14; `RE_TEST_RACE` (screen 0x0B,
  the vehicle select), disabled (list flag 1) when FUN_0031AB48 refuses the working copy or the type is 0x14;
  `GE_EXIT_TO_MC3FE` (FUN_0035A110: MenuConfirm 10).
- EditorPause's activation FUN_00359E68: MenuSimple's FUN_00380018, the items (vt+0xE4, FUN_0035A140), the heading
  (FUN_00346FD8 `EditorPause`), FUN_005861F8(list, 16) (at most 16 rows shown). Back from a screen over it
  (FUN_0033A270(fe, 0): the stack popped, FUN_00339D58 with the screen under, which for an inactive screen runs
  FUN_00339228: its activation vt+0xDC(1) and the push) activates it again, so the list is rebuilt from the
  current state (ported: `App::editor_pause_reactivate`).
- MenuConfirm's questions (FUN_0033B580) and yes actions (FUN_0033BAF0): 10 `PM_ExitNoSave` → FUN_0033BF48(fe, 0)
  (offline: DAT_00617984 = 1, the arcade entry, unless DAT_00619B00 is 4, then 0; app request 0x16
  LoadMC3Frontend); 0x0D `PM_AreYouSureLoadRace` → FUN_0035C0E8 on MenuRECityChange (above: its city and slot);
  0x0E `PM_AreYouSureLoadRecent` → FUN_0031A598(e, front end +0xF5); 0x0F `PM_AreYouSureSaveRace` → the keyboard's
  text (FUN_00586110 of keyboard +0x23C, 0x14) copied into the working name (18 bytes, FUN_00432E48), then
  FUN_00359F98: FUN_0031A978(e, front end +0xF4) and FUN_0031A480(slot) (the stored record back into the working
  copy, DAT_00616465 = slot); 0x10 `PM_AreYouSureClearChecks` → FUN_00317178; 0x11 `PM_AreYouSureCreateRandom` →
  FUN_00316DA0.
- FUN_00317178 (clear): every entry gets edge 10000, position 0x80, a 25, c 150; the selection e+0x1A = 0xFFFF (none)
  and the count 0. FUN_00315B48 (the race start's reset unless DAT_00616467): laps 1, pedestrians 3, type 7, no
  checkpoints, weather 0, time 1, traffic 1. FUN_00315B40 is empty.
- MenuRECityChange (`LoadRace`): activation takes +0x120 = the session's city, +0x124 = DAT_00616465. Items
  (FUN_0035C298): `CM_<city>` (the city record's name, DAT_00619D4C + city · 0x4C) as a value item stepping the city
  mod 4 over the unlocked cities (FUN_0035C158, FUN_004D42A8) when FUN_00380AC0(screen, 0) finds more than one
  unlocked city with races (city record +0x14 > 0), else a blank disabled row (0x6D5588) with the label; the record
  name of page +0x120 slot +0x124 as a value item (FUN_0035C1F8: the slot mod 15); `LoadRace` (MenuConfirm 0x0D);
  `BackToPauseMenu` (FUN_0033A270(fe, 0)) only outside app states 6 and 7.
- MenuRecentSlot (`RecentRaces`): `Continue` (MenuConfirm 0x0E), disabled unless the record 60 + front end +0xF5's
  city (+0x12) is unlocked (FUN_004D42A8) and is the session's; the record's name as a value item (FUN_0035BD20:
  +0xF5 ± 1, 0 after 14 and 14 before 0).
- MenuReSaveSlot: items (FUN_0035C908): a disabled title row `RE_SaveToSlot` (save) or `RE_LoadFromSlot`, then the
  name of record (session city · 15 + front end +0xF4) as a value item (FUN_0035C7C0: +0xF4 ± 1 wrapping as above).
  Events (FUN_0035C820): cross on a save screen → screen 0x40 (the name keyboard), on a load screen MenuConfirm
  0x0D; triangle back (FUN_0033A270(fe, 0)).
- MenuRacename (screen 0x40): the activation FUN_0034EDF8 sets the keyboard's text (FUN_00584438) to the nickname
  (DAT_006E088C), shows the keyboard (FUN_00339090), the front end's +0x124 vt+0x94(110, 95), the keyboard (+0x128)
  +0x78 = 0x7D, +0x7C = 0x9B, +0x84 = −11, +0x88 = −21, +0x8C = 30, +0x90 = 1.1, +0x8AC = 0.8, +0x890..+0x898 = 0.6,
  a 17-character limit (FUN_005861F8(0x11)), +0x52 = 1, +0x4D = +0x53 = 0, +0x54 = 1, and then its text to the
  slot's record name; accept
  (FUN_0034F110) as frontend.md "Keyboards" (the duplicate check FUN_00315F40 over the page's 15 names, skipping
  the slot; strcmp FUN_00432EC8, so case counts; MenuConfirm 0x0F); cancel back unless the screen state is 0x13.
  The activation sets no heading text (the heading's +0xC4 keeps the last keyboard screen's; the constructor
  FUN_00581348 starts it at `ChatKeyboard_Heading`) and does not reset the cursor. Ported as
  `NameKeyboard::for_racename` / `App::editor_keyboard` (no heading text, the cursor reset; GU-157).
- MenuEditorRaceOptions (FUN_0034F728): working weather / time above 2 put back (time 1, weather 0), then value items:
  the type (FUN_0034F578, label FUN_0034F3E0(type)); unless the type is 0x14 the laps (`RO_Lap_Limit` with `%d`,
  FUN_0034F478); the time (FUN_0034F668, FUN_0034B980); the weather (FUN_0034F6C8: weather 2 is `RO_Snow` in
  Detroit (+0x12 = 2), else `RO_Rain`; others FUN_0034B900); the traffic (FUN_0034F608, FUN_0034BA50). (The field
  table above.)
- MenuGenRandom (FUN_00350F18; the front end's +0x21B = 0): `Create The Race` (MenuConfirm 0x11); the count by e+0x19
  (FUN_00350E28: mod 4) `NumCheckpoints:Random` / `NumCheckpoints: 2-10` / `NumCheckpoints: 10-20` /
  `NumCheckpoints: 20-30` (a 4 would read `NumCheckpoints: 30-40`, 5+ `NumCheckpoints: 40-60`; the step never
  reaches them); `Random Spacing: Small` / `Big` by e+0x17 (FUN_00350E88 toggles); `StartPoint: CurrentSpot` /
  `StartPoint: Random` by e+0x18 (FUN_00350ED0 toggles); `Cancel` (back). These labels are looked up in the string
  table like the others (FUN_002BE4C0).
- The vehicle select (MenuVehicle's items FUN_00363A40, screen 0x0B, `Vehicle Select`) in app state 6 ends with
  `CM_RestartNewCar` bound to MenuRaceEditor's FUN_00359FE0 (record 0x657E60): the sound manager's vt+0x10, the
  front end's vt+0xD8(1), DAT_00616467 = 1, FUN_00315FE0 (above), then the set-up's time / weather (DAT_00619B14 +4 /
  +8) from working +0x13 / +0x14, DAT_00619DB1 = 1, +0x40 = 4 with FUN_004CD108(…, 4, 0), +0x46 = 0, DAT_00619D80 =
  DAT_00619D7C = −1, DAT_00619D8C = DAT_00619D88 = 4, DAT_00619D84 = the laps (+0xDA), and app requests 8
  (FadeToBlack) and 6 (LoadRace).

Ported (`userraces`): the screens' items and value steps (`EditorScreen`, `editor_items`, `editor_step`,
`options_fix`), the questions (`confirm_question`), the duplicate-name test (`name_free`), the clear
(`Editor::clear`), the random race (`Editor::random`, its seed and steps local and stored back into the shared seed)
and the reset (`UserRace::reset`). Hosted (`EditorLive`, `mc3 <scene> --car <car> --race-editor`, GU-157): the
editor in the city with the camera it moves, `Editor::update` on pad 0 each frame, start opening EditorPause with
its screens over it (the screens' `.ui` files are the classes' names: `menuraceeditor.ui`, `menugenrandom.ui`,
`menuresaveslot.ui`, `menurecentslot.ui`, `menueditorraceoptions.ui`, `menurecitychange.ui`, ingame), the value
items, MenuConfirm's yes actions, and the save into the profile (`Save::user_races`); MenuConfirm 9's yes from the
main menu and the race pause enters it (`App::enter_race_editor`).

The host, traced 2026-12-20:

- After MenuConfirm's yes FUN_0033BAF0 ends in FUN_0033BA28, a switch on the question's id: 0x0D, 0x0E, 0x10 and
  0x11 (load, recent slot, clear, random race) call FUN_0033B1B0, which hides every screen and unpauses: editing
  goes on. The pad's last word (DAT_006BB588) is kept while paused, so the confirming press is not new to the editor.
- The player's car: FUN_00511258 builds one for every local player, here the showroom's first record (0x6E2778,
  copied to the set-up's +0x120 by FUN_001A6050). With DAT_00616466 set FUN_003D3A68 leaves reset point 0 at the
  world's origin with heading 0, so the car stands at (0, 0, 0), dropped by the reset's ray.
- The camera +0x70 (FUN_005A27A0): FOV 65, near 0.1, far 600, as in the front end.
- Messages: a load in the session's city (FUN_0031A7A8, FUN_0031A598) shows `RaceLoaded` and the random race
  `Race Created` in splash 0x17 (`splash_winrace`, 50 characters, no sound); a 32nd checkpoint shows
  `RE_MAX_CHECKPOINTS_PLACED` in splash 0x18 (`splash_music`). Each empties the splash's channel first. While 0x17 is
  queued (FUN_00296A50) the panel stays up; then e+0x14 = e+0x15 = 0 and it hides.
- FUN_002721E8 in app state 6, unpaused, draws the splashes and the global map (HUD +0x1C) only.
- Sounds: FUN_00318AF0 plays `<HUD bank>:<name>` (`Hud_MC3`) on a player in mix group 6: the table DAT_006B50C0's
  entries 43 UI_SCREEN_APPEAR, 44 UI_SCREEN_DISAPPEAR, 46 UI_NAV2_DOWN, 48 UI_NAV3_LEFT, 50 UI_NAV4_RIGHT and 53
  UI_SEL_X_BUTTON (`userraces::editor_sound`).
- The random race's seed DAT_00618E3C counts the frames since the boot (zeroed by FUN_00433328, counted by
  FUN_00433440).
- The name keyboard is the front end's one object: MenuRacename sets neither its heading text nor its cursor, so both
  are what the last keyboard screen left.

The rest, traced 2026-12-20:

- The camera is a new player's +0x70 (FUN_005A27A0 on the root FUN_0031EC58): no turn, at the world's origin, and
  nothing else writes it before the first snap, so the editor opens easing from the origin to the cursor.
- In app state 6 FUN_0051A100 runs FUN_005128D8 for player 0 in place of the players' updates, so the control map's
  MUSIC_UP / MUSIC_DOWN are not read: the songs are R2 (audio event 0x23, next) and L2 (0x22, previous). The lock
  bit (front end +0x128 +0x44 bit 0) is the keyboard being up, which only happens while paused.
- The global map (HUD +0x1C, vtable 0x625ED0, draw FUN_002885F8, shown byte +0x28 through vt+0x40): FUN_005128D8 shows
  it every frame while e+0x15 is 0 and hides it otherwise, so square swaps the panel and the map. The cursor is fast
  (400) while it is shown. Its square is `map_1_player_game-player_0.hudmapglobal` (−160, 40, 325) from the HUD
  anchor `globalMap`. The full-screen fill has `BackgoundColor`'s alpha 0 and shows nothing; the city's map is drawn
  at 0.55 in this state (else `StandardOpacity`). The location lists are cleared each frame (FUN_00271C30 →
  FUN_0028A4E8) and only the career fills them; there are no racers and FUN_0027F160 skips the player.
- FUN_0027FED0 goes to FUN_0027EED8 in state 6. First FUN_0027EAC0: each checkpoint's dot at CircleZoom over its
  RegularHeightBkgColor ring, the first in SecondNextCheckointColor (LastCheckpointColor with laps ≥ 2), the last in
  LastCheckpointColor (InactiveCheckointColor with laps ≥ 2), the others inactive; then the snapped point e+0x30 in
  ActiveCheckointColor, both its colours' alpha × (|sin(DAT_0070E524 · ActiveCheckpointBlinkSpeedModifier)| · 0.5 +
  0.5). Then the cursor e+0x24: `ui_re_select` (map +0x3C) at zoom 10, its colour red · k + white · (1 − k), k =
  |sin(DAT_0070E524 · FlagBlinkSpeedModifier)|; a plain triangle without the texture. Both points are first clamped,
  in place, to the city map's world rectangle (`Editor::keep_on_map`, `Hud::editor_map`).

The vehicle select and its `CM_RestartNewCar` are ported (frontend.md "Vehicle select"; FUN_00315FE0's type rule is
if / else: below two checkpoints type 0 unless DAT_00616466, else a type other than 7 / 4 / 0x14 becomes 7).

Leads: the vtable 0x628360.. (methods
0x315028..0x315660).

## Checkpoint looks: `tune/checkpoint/*.mccp` (14 files, `mcCP`, fields FUN_003CDC28)

`m_topHeight` +0x10, `m_cpScaleX` +0x14, `m_cpScaleY` +0x18, `m_lightGlowColor` vec4 +0x20, `m_smoke1Color` vec4
+0x30, `m_smoke2Color` vec4 +0x40, `m_innerDiscColor1` vec4 +0x50, `m_innerDiscColor2` vec4 +0x60,
`m_outerDiscColor1` vec4 +0x70, `m_outerDiscColor2` vec4 +0x80, `m_smokeRate` +0x90, `m_iconScale` +0x94,
`m_iconHeight` +0x98, `m_iconColor` vec4 +0xA0. The files' `m_lineStartColor` and `m_lightColor` are not
registered (ignored), and e.g. `cp.mccp` lists `m_outerDiscColor1` twice where `m_outerDiscColor2` was meant, so
those keep the constructor's values. Files: activecp, bluecp, cp, ctfdropoffcp, ctfpickupcp, fillercp, finalcp,
finallapcp, greencp, redcp and others (the 14 styles of the marker, FUN_003C9758).

## Marker assets (FUN_003C9758)

The race-marker loader (called from 0x1AA210) loads six `.type` models with the asset path `fx/<name>` and stores
them: `checkpoint_arrow` → DAT_00711C00, `ctf_flag` → DAT_00711C0C, `fx_opponent_icon` → DAT_00711C04, then (with
FUN_002A4DE0(1, 0)) `checkpoint_flare` → DAT_00618A84, `checkpoint_flaretop` → DAT_00618A88 and
`checkpoint_flare_short` → DAT_00618A8C. It fills a 32-entry circle table at DAT_006D4D30 (DAT_00618A90 = 32): entry
k = (1, 0, 0) turned about y by 2π·k/31 (FUN_00244F20), used for the marker discs, and loads the 14 `mcCP` style
tunes (`tune/checkpoint/<name>.mccp`, names from the table at 0x618A98) into DAT_007141B0. `mc3de setup` exports the six
models to `<data>/<name>.glb`.

### Marker draw (FUN_003CB6E8, per checkpoint marker and player view)

Render state (R-08, traced 2026-12-13): after the culls the draw turns the immediate-mode fog off (FUN_0052EE00(0)),
copies the defaults (FUN_002A4EF0) and flushes them, then sets fogblend 0 (state 2), lighting by DAT_00615D04,
alphablend 1, basecolor and state 14 (the part alpha) before the models. So the flares' templates (`cp_flarebg`,
`cp_flaretop`: blendset normal, alphafunc less, alpharef 0, failalpha rgbaonly, colorwrite rgb) blend every texel
without depth and unfogged (`Pass::MarkerFlare`), the arrow's pass 1 (`blendset add` = Cs + Cd, alphafunc always,
cull none) adds with depth (`Pass::MarkerAdd`) and its stripe pass (Cs·As + Cd, cull back, rgb) is
`Pass::MarkerStripe`, all unfogged.

Marker fields used (checkpoint record +0x10 = marker): position +0x24..+0x2C (= marker +9..+0xB as floats of
`pfVar15`), radius b +0x44 (pf[0x11] ... read as pf[0x1B] after the copy below), height c +0x40, style tune +0x64
(pf[0x19]), part states +0x74.. / timers +0x94.. (FUN_003CA0D0(k): state 1 → 1 − timer, 2 → timer, else 1).
- Skips: the marker system off (DAT_00618A94), a marker not shown (+0xF1 clear, 0x3CB738: the blink's off phase,
  FUN_003CA098 flips +0xF1 every +0xF4 = 0.3 s while +0xF0 is set; FUN_003C9C98 sets +0xF1 = 1); part state 3 (hidden) is turned into 1
  (fade in) for race types 16 / 20, and for the racer's current checkpoint (FUN_003CA138) or the last one in an
  unordered race on its last lap, unless DAT_00618A95 forces drawing.
- Cull: the segment from the base to base + (0, c/2·k, 0) against the view frustum with radius b
  (FUN_00243470 on the two plane sets 0x70000790 / 0x700007D0). Distance fade f from the camera: 1 within 255 m,
  1 − (d² − 65025)/10600 out to 275 m, 0 beyond.
- Pulse: DAT_00618AD4 moves by style `m_smokeRate` (+0x90)·dt and reverses (DAT_00618AD8) outside (0, 2]. Nothing
  reads it (2026-12-14): its only loads (0x3CBBF4, 0x3CBC18, 0x3CBC2C) are this update's, and no address of it is
  built anywhere else, so it changes nothing on screen.
- Look (FUN_003CA188(marker, racer), called at 0x3CBBB0 before the style is read; traced 2026-12-21, ported
  `markers::pick_look`): a part fading out (state 1) keeps its look; else the last checkpoint (marker +0xB4, which the
  race load sets to the record itself at 0x3D60D4, against the last record) is `finalcp` (2) when the racer's laps
  remaining (block +0x14 = race +4 → +0xAC + 0xA4·racer) are below 2, else `finallapcp` (3), except in paint (type
  20); unordered races (types 4..6) are `unorderedcp` (4); otherwise types 20 and 1 keep marker +0x68 and the rest
  are `cp` (0, +0x68 cleared); then the racer's current checkpoint (block +0x30, as FUN_003CA138) is `activecp` (1).
  The result is stored at +0x68 / +0x64. So an ordered race's next checkpoint is drawn in `activecp`'s orange
  (`m_smoke1Color` (0.71, 0.49, 0.22, 0.67)), the others in `cp`'s faint purple (alpha 0.18), as the PS2 frame of the
  rival_icons state shows (an orange column at checkpoint 0 of sd_drag_easy_firstrace_race01, 305 m away).
- Billboard frame: z = the horizontal direction from the marker to the camera, y = up, at the marker position.
- Flare: alpha = part alpha k, colour `m_smoke1Color` (+0x30); h = clamp(c, 0, 350). If h < 56 the short flare
  (`checkpoint_flare_short`) is drawn scaled (cpScaleX, c, cpScaleX); otherwise `checkpoint_flare` scaled
  (cpScaleX +0x14, cpScaleY +0x18, cpScaleX) and `checkpoint_flaretop` scaled (cpScaleX, h/43, cpScaleX), raised by
  `m_topHeight` (+0x10)·h/43.
- "Smoke": each frame FUN_00255458 at the marker plus a random 0..0.1 along its x row, colour
  `m_innerDiscColor1`·3 (+0x50) through FUN_00245410, size 0.4 + 0.2·rand. FUN_00255458 is not a particle emitter:
  it fills a glow record on the stack (FUN_00250770; the position and the camera distance, the colour, sizes, flags)
  and draws it at once through the glow-object draw FUN_002541B0 / FUN_00251AA8 (the one the car lights use, R-15),
  with DAT_00615B14 set to 300 for the call (2026-12-06). The marker's call (FUN_003CB6E8, read from the listing of
  FUN_00255458): f12 = 0.4 + 0.2·rand (the simulation-free seed DAT_006D5558) → record +0x70 and +0x74, f13 = f14 = 1
  → +0x80 / +0x84, f15 = marker word +0x28 → +0x88, a0 = mcGlow (DAT_00615B10), a1 = the marker's billboard matrix
  with the jittered position (rows → +0x40.., position → +0x64; distance to mcGlow +0xD4.. → +0xA0), a2 = the colour
  `m_innerDiscColor1`·3 with alpha 1 (FUN_00245410 clamps it; all four record colours), a3 = 0 → +0xA4 (not
  directional), t0 = 3 → +0xA7 (glow flags 1 | 2: the star quad pass and the soft point-sprite pass), t1 = 0xC0 → the
  queue flags of FUN_00251AA8(mcGlow, record, 0xC0, 1) (0x80 queue, 0x40 also FUN_002514F0); +0xA5 / +0xA6 = 0,
  +0x9C / +0x98 = 1.
- Icon (`checkpoint_arrow`): drawn unless the race type is 21 / 22, or type 1 outside unordered races, or this is
  the last checkpoint (no next marker, marker +0x38 = 0) of the final lap; at the marker position (+0x128 of a
  linked CTF object added to y): pointing at the next checkpoint (marker +0x38 is the next checkpoint's marker, set by
  FUN_003DA000; the last one aims at checkpoint 0 (z = direction to it, FUN_002410D8) and spun by the game
  time (−t, or −6t / −4t for unordered races)); scaled by
  `m_iconScale` (+0x94) (half for linked objects); occluder-tested (FUN_0039E8E0, radius 2.2); colour `m_iconColor`
  (+0xA0..+0xAC) × alpha min(a, 1) (1 when not linked) × f. Before the model the draw sets up immediate-mode state
  that the model never uses (2026-12-14): blend preset FUN_0052ECB8(0xB or 7, 0x80), texgen FUN_0052E678(0, 2, 0,
  0, 0), the colour FUN_0052F5A8, and a texture matrix FUN_0052E808(0, M) (`UNPACK` 0x6C040010: VU mem 16..19), M =
  the identity (FUN_00242968) with rows 0..2 × 0.25 and row 3 = (0, frac(0.2·t), 0, 0), t the game clock
  DAT_0070E524. The model draw then binds each pass of `checkpoint_arrow.shadert` through FUN_002B1BA0 (0x2B2078,
  a0 = pass record + 8), and both passes have a texture-matrix container (record +0x14: pass 1 `scales` / `scalet`
  / `slides` / `slidet` 0.5, pass 2 `scales` 1 and the `slides` written `sine`, a sawtooth). For a pass with a container FUN_002AF440
  always ends in FUN_002AE128 (0x2AF740), which uploads that pass's matrix to the same VU mem 16..19 before its
  vertices. So the 0.25 / 0.2·t matrix is overwritten before any arrow vertex reads it and is never seen. The
  template's commented-out `scales constant 0.25` and `slides waveform -1.0 sine 0.2` lines look like the same
  scroll, later moved into the shader. FUN_0052E678(0, 0, 0, 0, 0) turns the texgen off again before the discs.
- Discs (when f > 0.003 and the base sphere passes the occluder test): at y + 0.1 around the marker, a 33-vertex
  fan (FUN_00530200(5, …)): centre `m_innerDiscColor1` (+0x50) with alpha (a + k)·f, rim (circle table × b)
  `m_innerDiscColor2` (+0x60) with alpha a·k·f; then a 64-vertex strip (FUN_00530200(4, …)) from radius b
  (`m_outerDiscColor1` +0x70, alpha a·k·f) out to radius e (`m_outerDiscColor2` +0x80, alpha a·k·f), e = marker
  +0x34 or a linked object's +0x124. Colours are written as (rgb / 2, (a·255 + 1) / 2) PS2 halves.

## World icons

The race draw FUN_003DB608 runs the race's slot +0x11C, then the checkpoint markers (FUN_003CB6E0) and the +0x24
entries. Slot +0x11C is FUN_003DB3E8 for roam (0x6303A0), the checkpoint classes (0x630770, Last Man Out 0x630B20,
cops 0x630C68, frenzy 0x6309D8, autocross 0x630628), destroy (0x62FEA0) and 0x62FCE8; find_hook FUN_003E9620 (the
hooked racer, +0x12C8 / +0x12CC), paint FUN_003EB2E0 (colour 3 for team 1, else 1), tag FUN_003CE540 (the `ctf_flag`
over the racer +0x12C4, always drawn) and capture the flag's FUN_003E4810 → FUN_003E4580 have their own.

- FUN_003DB3E8 (view player p): only when the player exists and its HUD manager's +0x98 is set (the HUD on,
  FUN_00272BF8). With session +0x10D (set from DAT_00619D73 = 1 on the offline paths; FUN_00401D70 builds no AI
  racers without it), each AI racer (DAT_00618B68, 0x470 each) whose car +0x139 is set (cleared for a ghost,
  FUN_002F3860): colour 2 when its path +0x18 ≠ −1 (a type-1 record's race vt+0x68, or in career (DAT_00619B00 = 2)
  racer 0's offered race +5, its hookman), else 1 when racer +0x40 = 1, else 0. Racer +0x40 is the team
  (FUN_00401D70 from the session's team mode +0x24: 0 → 1 for every racer; 1 → 2 for the first half; else
  alternating 2 / 1); the race's cop records keep the constructor's 0. Then offline (DAT_00619D5C +0x10 < 0) every
  other local player: colour 0, or with a team session (DAT_00619B10 +0x24) 1, or 3 for team 1. Every icon is type 1.
- Capture the flag FUN_003E4810 (with the HUD on): fog and z write off, then FUN_003E4580(race, i, 1) for each AI
  racer whose list entry +9 is set and FUN_003E4580(race, i, 0) for each local player. FUN_003E4580: the viewer's own
  car (DAT_0061B1E0 +4) only while its holder +0x31 is set; a carrier (+0x1328 / +0x132C / +0x1330) is type 3, immune
  = +0x139C (not bomb tag) and holder +0x34 > 0, pulse = FUN_003E2B28(race, the viewer's team) (teams only: that
  team's flag +0x1334 held by another team); any other racer type 1, no pulse or immune. Colour without teams 1, 0
  while the holder's +0x31 is set; with teams 4, 3 for team 1 (with session +0x28 = 2: 4 for the third flag's
  carrier, 3 for the second's). `always` = type 3. The name (`Player #%d` offline) is not read by FUN_002FF480.
- Tag FUN_003CE540 (with the HUD on, race +0x12C4 ≠ −1): FUN_002FF480(the it car, 0, 3, none, 0, holder +0x34 > 0, 1).
- FUN_002FF480(car, colour, type, name, pulse, immune, always): drawn when `always` or DAT_00616330 (0 while
  paused: the pause state's session start FUN_001A3AA8(…, 1); 1 otherwise) and car +0x139. The model is
  DAT_00711C00[type] (FUN_003C9758: 0 `checkpoint_arrow`, 1 `fx_opponent_icon`, 3 `ctf_flag`). With d the distance
  from the eye (DAT_70000640) to the car (+0xC4):
  - type 1 fades its alpha in over 25..100 m and out over 200..300 m;
  - the matrix: the identity turned about y by −t (FUN_0023F088, t = DAT_0070E524), scaled by
    FUN_001C7F08(d, tan(camera +0x19C · 0.01745 / 2), 300, a, b) + c (= d · k · (a + (b − a) · clamp(d / 600)) + c;
    type 1 a = 0.03, b = 0.02, c = 0.25, else 0.015, 0.01, 0.9) × car +0x28C, at the car's position lifted by car
    +0x288 + the bound's AABB max y (FUN_0025D950 +0x18) + 0.125. Car +0x288 / +0x28C (/ +0x290) are 1 from the car
    constructor's FUN_002F0BE8 and never written again;
  - the colour `m_iconColor<colour>` (`mcIconGlobal`, small-tunes.md; the constructor 0x2F0CB8 sets all five to
    (0.15, 0.95, 0.9, 1), then colour 1 to (0.95, 0.1, 0.2, 1), the flash colour (0.628, 0.109, 0.628, 1), its rate
    5.06 and the immune rate 40); `pulse` mixes in `m_flagFlashColor` (+0x100) by sin(2t · `m_flagFlashRate` +0x110)
    / 2 + 1/2, but not with `immune`, which instead scales all four channels by sin(t · `m_flagImmuneFlashRate`
    +0x114) / 2 + 1/2; the alpha × the fade;
  - state: DAT_70000080 = the colour (alpha (a·255 + 1) >> 1), blend 0x10048 (Cs·As + Cd), ZTST 1, or 2 when player
    0's icon option (options +0x2B8, DAT_006E0650) is 1 (`CM_Icon_Mode_Transparency_Off`, the default); the caller
    turns the per-vertex fog (FUN_0052EE00(0)) and the z write (FUN_0052EE80(0)) off. The model is drawn through
    the renderer DAT_00711C00[type] vt+0x20.

`ctf_flag`'s template `flag_icon.shadert` binds `fx_ctf_flag_noise`, `_scanlines`, `_stripe` and `none`, and its passes set
their own blends over the draw's (texture matrix: city.md "Shader waveforms"; t the game clock):

| Pass | Texture matrix | `basecolor` | Blend | Writes |
|---|---|---|---|---|
| 0 noise | 4 u + frac(8.52435 t), 4 v + frac(−13.73 t) | the draw's | normal | rgba |
| 1 scanlines | 4 u + frac(t), v (`waveform 0.05 0 linear 0 0 time`: function name `0`, so a sawtooth of rate 0 plus the clock) | 0 0 0 64 | Cd·As + Cd | rgb |
| 2 stripe | 0.75 u + frac(−t), v | 0 0 0 128 | normal | rgb |
| 3 none | | 255 255 255 192 | normal | a |

Ported 2026-12-20 (`icons::flag_scene`, `Pass::Flag`) for the icons and the flag columns (FUN_003CA320, under the defaults:
z test 2 and z write).

Ported (`icons`, 2026-12-08; the type-3 icons of capture the flag and tag, their pulse and immune flashes and sizes
2026-12-14): FUN_003DB3E8's icons over the AI racers (cops colour 0, the rest 1: no team modes)
and the other local players (colour 0), hidden while paused or with the HUD off and for Last Man Out's ghosts
(`Car::ghost`); `fx_opponent_icon` lit through its distance-scaled matrix (texture `none`, white; the rig dots keep the scale, so the sum saturates: GU-94, closed 2026-12-21); the depth test is chosen at the load. Colour 2
(career hookmen, `icons::racer_color`, 2026-12-22) and each split-screen view's own set are ported too.

## Cruise race offers: `tune/race/careercruise.race` (`race`, fields FUN_003E9A18)

`RaceActivationRadius` +0x1394 (35 m), `BeaconGlowRadius` +0x1398 (8 m), `MinDelayForFirstRaceActivation` /
`MaxDelayForFirstRaceActivation` +0x12E0 / +0x12E4, `MinDelayForRaceActivation` / `Max…` +0x12E8 / +0x12EC,
`MinDelayForOneShotRace` / `Max…` +0x12F0 / +0x12F4, `MinDelayForRaceActivationAfterOneShotRace` +0x12F8,
`MinDelayForRaceActivationAfterFollow` +0x12FC, `OneShotMinSecondsPerKilometerCareerStart` +0x1300,
`OneShotMinSecondsPerKilometerCareerComplete` +0x1304, `OneShotRoundUpTime` s32 +0x1308, `OneShotMinTime` +0x130C,
`OneShotPutAsideDuration` s32 +0x1310 (f32 unless noted).

### Career cruise: the race offers and the pick (class 0x630120, traced 2026-12-08)

The career's cruise entry FUN_004C0270 writes the set-up block DAT_00619B14 with +0x00 = the city and +0x18 = 1, so
the cruise session builds the `find_hook` class (FUN_003E9E30 → constructor FUN_003E5398, named `careercruise`;
+0x1390 = the knowledge base, the career +0x0C). FUN_003E5620 allocates 16 checkpoints (+0x24 = 16, +0x28); the
set-up FUN_003E6D08 clears +0x12C0 and FUN_003E6DE0 gives each a height +0x11C of 300 and the radius +0x124 =
`RaceActivationRadius` (the beacon +0x44 = `BeaconGlowRadius`).

The update vt+0x3C FUN_003E5B48 (every unpaused frame) walks the open races (+0xA58, FUN_004C7CF8, 0x4C bytes) of the
session's city (record +0x04 = DAT_00619B10 +0): FUN_003E8848 looks the race's hookman (+0x05) up in the race's
hookman cars (+0x134C, count +0x136C; −1 when the race has none or no car has it). Without one, a side quest of
another vehicle class (+0x06 ≥ 0 and ≠ the player car's class, DAT_006E0170 + vehicle · 0x1C + 8) is skipped, and
with no hookman chased (+0x12C8 / +0x12CC = −1) the race takes the next checkpoint (FUN_003E62F0: at the start
beacon of its `.loc` record, DAT_00619D4C + city · 0x4C → +0x20 + race · 0x30 → +0x14; the marker kind +0x78 = 12,
13 in Tokyo unless FUN_004C89C8, 10 for side quests, 7 for hookmen, each with its icon DAT_007141xx) and is shown
(FUN_003E64A8). FUN_003DC418 tests it only while the player's car +0x13E (HEADLIGHTS held, FUN_002F7608) is set:
FUN_003DC4A0 with the car's position (FUN_0051B808 +0x24), wide 0. The first hit, once +0x12C0 is set, picks the
race: FUN_003E7EA8(`Prepare_To_Race`) (car mode 4, the finish mode, FUN_0051A7A8; event 0x21; racer +0x5D and +0x00
= 1; splash 22 `splash_prepare` with the text; race state 6), FUN_004C0010 (the career's race picked: root state 4
with the race's uid), FUN_003DDC70(0) (type 1: only the trip meters' flush) and race +0x0D. When no marker held a
flash, +0x12C0 is set (so a flash held at the load picks nothing). The remaining checkpoints are hidden
(FUN_003E6560). Race state 6 then goes to 10 (the save) and 11 (the career's update and leave → the race).

**Activations.** Before the markers, unless the race was picked or FUN_003E97A0 holds (a hookman chased, +0x12C8 /
+0x12CC, or a hookman car in one of its states), FUN_003E67B0: with no one-shot race running (+0x1314) and
+0x12DC clear, once the game time DAT_0070E524 passes +0x12D8, FUN_003E6848(2) picks the put-aside race (+0xA64,
0x50 bytes) of purpose type 2 (+0x4C; the flow puts hookman races aside with priority 10, fillers 5, one-shot races
1) with the highest priority (+0x4D, the last of equals; `top <= p`), Tokyo's in a Tokyo session and the other
cities' elsewhere; none → +0x12DC = 1 (no more activations). FUN_004C7F50 reopens it (appended to the open list).
A one-shot race (+0x24 bit 2) then runs FUN_003E5FA0 (its timed run to the start; on failure FUN_003E6160 puts it
aside again with purpose 3 and `MinWonRaces` = the won count +0xA70 + `OneShotPutAsideDuration`); any other is
announced (FUN_003E6980): without a hookman splash 28 `splash_race_announcement` (mover, 60 characters, channel 0,
no sound) with `CC_new_race_available`; a hookman's raises event 0x34 (city, hookman) and shows
`CC_looking_for_a_challenger` with the hookman's translated name (city record +0x2C), prefixed by `<city>_colon` and
a line break (wide format "%s
%s", 0x660CFA) when the race is in another city, and its `CM_<name>` line goes to
+0x13BC. Then FUN_003E6628(race, 0) draws the next activation: now + min + r · (max − min), r = the knowledge base's
MSVC draw (seed +0xAE4) / 32768, with the one-shot range (+0x12F0 / +0x12F4) when the next candidate is a one-shot race
of the session's city, else the activation range (+0x12E8 / +0x12EC); the set-up's call (param 1) uses the first
range (+0x12E0 / +0x12E4). Constructor defaults: 8 / 12, 15 / 45, 180 / 240.

**The point vt+0xF0 FUN_003E8050** (traced 2026-12-14; the HUD arrow and the cops' destination): with +0x12C8 ≥ 0
the followed car's position (racer list DAT_00618B68 +8 + 0x470 · +0x12C8 → +0x24 → +0x18, +0x34..+0x3C); else with
+0x12CC ≥ 0 the start beacon of the raced car's race (FUN_003E88A0: the hookman car table +0x1350 + 0xC · k, a race
uid, FUN_004C7CD8 → the open race FUN_004C7CF8; its `.loc` record DAT_00619D4C + city · 0x4C → +0x20 + race · 0x30,
+0x14..+0x1C); else the map waypoint DAT_00615C1C when ≥ 0 (FUN_00281200: FUN_00281240 re-finds the open race
matching the start block in the session's city (FUN_00281358: uid +0x38, hookman +0x3C, city +0x34) unless
DAT_00615C20 = 1 or the named start +0x40 resolves, clearing the name when none matches; FUN_003E89A0: the race's
hookman car's position (FUN_003E8848) or its start beacon); else the knowledge base's named start +0x40 found in the
player's map location list (FUN_0028A718 → FUN_0028A630 over six lists, FUN_00432EC8 name compare; position
+0x38..+0x40); else none. The waypoint and the name are set by the career map screen (FUN_00289B00(index) /
FUN_00289B60(name), callers 0x26DB08.. in the map menu) and by the map elements' update FUN_0027D2F0 / FUN_00289A30
(career, cruise race states 4..6, vtables 0x625EBC / 0x625F74 / 0x626054 / 0x626134): while +0x12C8 or +0x12CC is set
the waypoint follows that car's race (FUN_003E88A0) with the start block (FUN_004C7A40); the loss clears both
(FUN_00281578). Ported (`find_hook_point`: the arrow in the cruise, the map, the cops' destination). The
destination chosen on the map is `nav_target`; since 2026-12-22 it also steers the cops' respawn, holds back a one-shot race
(FUN_003E5FA0 below), and a one-shot race that starts becomes it (`track_nav_target`).

**One-shot races** (traced 2026-12-08). FUN_003E5FA0(race, open index) sets the timed flag +0x690 = 1 and +0x1314 =
the race's uid; when vt+0xF0 (FUN_003E8050: a point to go to — a hookman chased +0x12C8 or followed +0x12CC, the map
waypoint DAT_00615C1C (FUN_00281200), or the knowledge base's named start +0x40 found by FUN_0028A718) is 0 and the
race is in the session's city, player 0's racer time (+0xA0, the base class's per-player block +0x98 + p · 0xA4,
+8) = FUN_003E61E0(car position FUN_0051B808 +0x24, the start beacon), the start block is set (FUN_004C7A40) and it
returns 1 (the race is announced as above); else FUN_003E6160 and 0 (no announcement). FUN_003E61E0: f =
(order − first) / (last − first) with the knowledge base's career order +0xABD and the career-order table's first
(FUN_004C9238, +0x14 → +0) and last (FUN_004C9248, the entry at +0x1C) orders; spk = `…CareerStart` + (`…Complete`
− `…Start`) · f; t = (int)(spk · (|dx| + |dy|) / 1000 / `OneShotRoundUpTime`) · round + round (the first two
components, as the code reads them), max(`OneShotMinTime`, t) (max.s). FUN_003E6160 puts the open race (by uid,
FUN_004C7CD8 → FUN_004C7E08) aside with purpose 3 (FUN_004CA640, +0x4C) and `MinWonRaces` (FUN_004CA660, +0x4E, a
byte) = `NumberOfWonRaces` + `OneShotPutAsideDuration`, and clears +0x1314 and +0x690. While one runs FUN_003E67B0
activates nothing and FUN_003E6628 keeps the next activation at least now + the time left +
`MinDelayForRaceActivationAfterOneShotRace`. The base countdown FUN_003DE380 (the time bonus notes above) takes the
time down in race states 4 / 5; at ≤ 0 vt+0x12C = FUN_003E99C8 runs FUN_003E60D0(0, 0) and zeroes the time.
FUN_003E60D0(made, quiet): unless made, `CC_one_shot_race_missed` (splash 28, unless quiet) and FUN_003E6160; then
+0x690 and +0x1314 cleared. A pick while one runs calls it after the marker loop with (1, 0) when the picked race
is the one-shot race, else (0, 1). The HUD timer shows the time while +0x690 is set (hud.md "Race timer").
Constructor defaults (0x3E5438..): `…AfterOneShotRace` 3, `…AfterFollow` 3, per km 35 / 25, round 5, min 10,
put-aside 3; the shipped file has 5, 10.07, 80 / 45, 5, 15, 3.

Ported (`mc3::cruise`, `App::cruise_offers`; live 2026-12-08: a flash in Tokyo picked race 0x6, saved, and the
career loaded `ordered_easy04_chopsuey_race02`; with only purpose-4 races put aside the activations stop at the first
draw, 13 s in). The one-shot run is ported (`Cruise::start_one_shot` / `tick` / `end_one_shot`, the HUD timer as
race type 1; vt+0xF0 is 0 there, activations running only with no hookman chased and the waypoint / named start
coming from the career map screen, U-04; event 0xD's countdown voice is not posted, as
in the races). The hookman cars are ported (`cruise::hookman_cars`, `mc3::hookman`; traced below, "the hookman
cars"): they load and patrol their cruise route; the update FUN_003FDDD8 (the 40 m sweep FUN_0040FBC8 and the 5 s
contact time, the flash test, states 1..6, the follow countdown), the behaviours 5 (to a point) and 1 (the follow
route), the class outcomes FUN_003E6F90 with their texts (splash 14 `splash_hookman`, 16 / 17
`splash_hookman_timer`), the picks FUN_003E7C08 / FUN_003E7950 / FUN_003E7D40, the markers by FUN_003E8848 and the
activations held while FUN_003E97A0 holds (GU-106 lists what is not as the game; by unit test, not checked live).
FUN_003E97A0
(a hookman chased or a hookman car in states 1..6; earlier notes called it "the cop check", but it reads no cop) is
ported as `Hookmen::busy` at all its race-side callers (the activations FUN_003E67B0, the update FUN_003E5B48, the
labels FUN_003E91B8, the hookman car update FUN_003FDDD8 at 0x3FDF20 and the Tournament task 0x4A7C0C / 0x4A7D7C /
0x4A852C); its other callers are the career map's `navsys` opening FUN_0026ED40 (from the pause, 0x3457BC /
0x345834: busy → FUN_0026F0C8) and the map elements 0x280840 / 0x28172C, which wait on the career map (U-04). The
update's FUN_003E6CB0 (after the activations, traced 2026-12-14, ported): `AnnounceRace` (knowledge base +0xC8E,
set by the tasks 0x4AB7E0 / 0x4AC02C, read only by the save FUN_004C7318 at 0x4C7760) is cleared while the race is
not picked (+0x0D) and FUN_003E97A0 does not hold. Events 0x21 (FUN_003E7EA8), 0x1B (FUN_003E7C08) and 0x1C
(FUN_003E7D40) post nothing audible: FUN_001A4660 sends them to the speech dispatcher FUN_001A4C18 alone (0x1B / 0x21
with both arguments cleared, 0x1C with the first), whose switch has no case for them, and not to the music events
FUN_001A4AD8 (audio.md "Speech triggers").

**Native stationary race launch (2026-12-17, GU-154 / GU-166).** The map, world markers and flash
pick use `career_offers` after KB activation (FUN_003E5B48 / FUN_003E8848). Each pass looks up
only eligible starts and skips missing or non-finite coordinates before allocating a slot.
The PC control-channel check used a disposable post-win profile with one open race reassigned to
San Diego for coverage. Select, Cross, Up, Cross targeted Gaslamp Quarter. The test moved the
car to (947, 1, 730) facing heading 0 to check the flare, discs and label, then to (947, 0.5, 705).
Circle picked UID 6 once. After the pre-race camera the clock ran on lap 1/2. Select showed the
same Gaslamp Quarter circuit and $500 prize. This checks pickup and handoff independently of
natural unlock order and driving the approach.

**The offers' markers** (traced 2026-12-14, G-04; ported 2026-12-14, `cruise::place_marks`, GU-154). The class's 16 checkpoints (FUN_003E5620: +0x24 =
16, a 0x1410-byte block of 0x140-byte records from +0x28, each with its marker object at record +0x10 built by
FUN_003C9670 and dropped onto the ground, FUN_003C9E30) are reset by the set-up FUN_003E6DE0 (from FUN_003E6D08):
for the local player (FUN_004B7248) each record's bit in the player block's hidden set (+0x98 + p · 0xA4, bits at
+0x48, count +0x44) is set and its part state (record +0x84 + p · 4) becomes 1 (fading out) unless 3, timer +0xA4 + p
· 4 = 0; record +0x120 = 3.3, +0x124 = `RaceActivationRadius`, the marker's radius b (record +0x44) =
`BeaconGlowRadius`, its height c (+0x40) and record +0x11C = 300, +0xC8 = 0, +0xC4 = the record itself. Each update's
marker loop gives the k-th shown race checkpoint k: FUN_003E62F0(class, open race, k) puts the matrix at the start
beacon (identity rows, +0x34..+0x3C = the `.loc` record's +0x14..+0x1C; FUN_003C9E30 again) and the look +0x78 / style
+0x74 (= DAT_007141B0[look]): with a hookman (+0x05 ≠ −1) 7 (+0x74 = DAT_007141CC); a side quest (+0x06 bit 7 clear)
10 (DAT_007141D8); otherwise 12 (DAT_007141E0), or 13 (DAT_007141E4) for a Tokyo race (city 3) while FUN_004C89C8 is
0; the record's +0x1370 + 2k slot = the race's uid. FUN_003E64A8(k) shows it: when its hidden bit is set, the bit
is cleared, the count lowered and the part state set to 2 (fading in, timer 0). After the loop FUN_003E6560 hides
each remaining checkpoint (bit set, count raised, state 1 unless 3, timer 0) and clears its uid slot. The race draw
vt+0x118 FUN_003DB608 then runs vt+0x11C and FUN_003DEF58 → the marker draw FUN_003CB6E8 for each of the +0x24
records (above, "Marker draw"), with these looks' `mcCP` styles. The race type the draw reads (race +0x10) is 1: FUN_003E5398 calls the
base constructor FUN_003D1EB0(race, 1), which stores its second argument at +0x10 (0x3D2078). The player's current
checkpoint (player block +0x30, s16, read by FUN_003CA138 against record + cp · 0x140 + 0x10) is −1 throughout:
the block's reset FUN_003D1508 (vt 0x62FE50 +0x2C, also from +0x0C FUN_003D1658 at construction) writes −1, and
no code of the base class (0x3D1400..0x3E5398) or of this class (0x3E5398..0x3E9B00) writes the field (only the
checkpoint classes from 0x3F3100 do). So FUN_003CA138 is 0 and, the type being neither 16 / 20 nor unordered (4..6),
a hidden marker (state 3) is never faded back in by the draw; and the arrow is skipped (not unordered, type 1). The
constructor FUN_003C9670 leaves all eight part states at 3 after FUN_003C9C98, and the reset's FUN_003C9C98 (from
FUN_003DEAB8, called by the set-up FUN_003E6D08) and FUN_003E6DE0 keep a 3, so a marker never shown stays hidden.
The parts step in vt+0x124 FUN_003DFF78 (FUN_003CA058 for each record) after the marker loop, in every unpaused
update, also after the pick.

### Career cruise: the hookman cars (traced 2026-12-08)

**Loading.** The cruise's load FUN_003E9FF0 (session type 1) runs vt+0xC4 / vt+0xC8, then FUN_003E81F8: FUN_003E83C8
for every open race and then every put-aside race of purpose 2 (FUN_004CA648, +0x4C), then race +0x2C = n records of
0x90 bytes (FUN_003D1060) and +0x5B8 = n of 0x60 (FUN_003D1690), n = +0x18. Then vt+0xF4 (FUN_003DFA68, the
city's player start), the cops / traffic hooks and FUN_003E5620 (the 16 markers, then the cars' records).
The set-up's race name +0x68 (cleared by FUN_004C0270) is never read for type 1: FUN_003E9FF0 takes the `.rac` by
name (vt+0x54) only for the other types. FUN_003DFA68 (the base slot +0xF4 of every race class, traced 2026-12-08)
opens `tune/race/<the city's first roam race>.rac` (FUN_004B7A98: the first city record +0x20 entry of type 0;
`*_cruise_easy_cruise_race01`) and reads only `PlayerPosDir` (race +0x784: the position and the heading
atan2(−d.x, −d.z)), `NumPreRaceCameras` (FUN_003D8EE0) and `numBangers` (FUN_003D6240: the race props, the city's
R* logos among them), stopping when none is next. Ported (`Tables::cruise_race`, `Args::cruise_base`: the career
cruise's start and bangers; the pre-race cameras are not used by the port's cruise).
FUN_003E83C8(race): only a race of the session's city, while fewer than 3 cars are loaded (vt+0x64 FUN_003E99F8 =
+0x18), with a hookman-cruise linkage (FUN_004C9E38(race, 0) ≠ −1; FUN_004B8928 gives the race's linkage bytes):
a new 0x12C0-byte race (FUN_003EC978, the roam / hookman_cruise / follow class 0x6303A0) at +0x1318 + 4·k loads the
city's race name (city record +0x18, by the slot) through vt+0x54 (FUN_003D36E8) with the cruise as parent, which
clears +0x12C1; with the race's flag +0x24 bit 0 a second at +0x1330 + 4·k loads the follow slot (the linkage's
byte +1), clearing +0x12C2. Each load keeps its first opponent record's +0x50 (route) at +0x1324 / +0x133C + 4·k.
A failed load frees both; else {k, `HookmanIdx` +0x05, uid} goes to +0x1348 + 12·m (count +0x136C) and +0x18 += 1.
The shipped hookman-cruise `.rac` files (`RaceType hookman_cruise`, e.g. `atlanta/follow/…_patrol.rac`) hold one
opponent with a looping `Route` and `FollowMaxDistance` 200, `FollowCountdown` 5.

FUN_003E5620, for each car k: the follow race's first record (when that race has one opponent, +0x18 = 1) is copied
to +0x2C + k·0x90 (+0x133C = its route), then the cruise race's over it (FUN_003E8718 sets the car; +0x1324 its
route); the record gets type +0x00 = 1, +0x50 = the cruise route, +0x54 = the follow route, +0x08 = k. When neither
+0x12C1 nor +0x12C2 was cleared (no load succeeded), +0x18 = 0. FUN_003E8718: the hookman's entry is the city
record +0x34 + hookman · 12 (vt+0x68 FUN_003E9A00 = +0x134C + k·12); its vehicle byte +5 (≥ 0) becomes the
record's car (FUN_004AF7B0 on +0x6C), its carcfg (FUN_004BB5A8) is applied (FUN_004AFE60) and its upgrade level is
FUN_004B1FB0(vehicle, the career order +0xABD, 1) · 100 (FUN_004ADD20), as the career's opponents.

**The hookman driver** (record type 1 → FUN_003FDB60, vtable 0x630E28; opponent-ai.md "Racer creation"): the base
FUN_003F99E8, then +0x1D4 = record +0x50 (the cruise route), +0x1D8 = +0x54 (the follow route), path type +8 = 2,
+0x1DC = 40000, +0x1E0 = 5, the state +0x1CC = 0, the target +0x1C8 = 0, +0x1C4 = 0, +0x1C0 / +0x1D0 / +0x274 = 0.
Its reset FUN_003FE530 (and FUN_003FE4D0, which first runs FUN_003FE500: the vehicle record's (racer +0x24, FUN_002C2DC8) embedded object +0x1C (vtable 0x6276A0) vt+0xC, the owner re-apply FUN_002C2FF0, vehicle-physics.md "Performance upgrades"): target 0, the global flash latch DAT_00618B1C = 1, +0x1D0 = 0,
+0x1C4 = 0, +0x274 = 0, FUN_003FA048, headlights off (FUN_002F7608(car, 0)), the contact time +0x270 = 0, the
current route +0x10 = the cruise route (else the follow route), state 0, behaviour 4 when the route's +6 is set
else 0, path +0x118 = 0, both behaviours reset. The update FUN_003FDDD8 (every frame):
- The sweep +0x250 turns about the car (FUN_0040FC50: radii 40 m and rate 3 rad/s, set by the path's vt+0xC
  FUN_003FDCE8, which the racer set-up FUN_00402700 calls at 0x402BC8). The contact time +0x270 −= the step (≥ 0);
  a cop car inside the sweep's sight (FUN_0040FE70 over the cop list DAT_007141E8, count DAT_00618B50) sets 5 s.
- State 0 (no target): for each local player whose car is not wrecked (+0x15C bit 1, set only by the damage
  response FUN_002D49D8 through FUN_002DD890(car, 2)), while the cruise holds no chase
  (FUN_003E97A0 = 0) and the player's racer has neither won (+0x5D) nor finished (+0x98): within 50 m in xz
  (DAT_00618B14) and 5 m in y (DAT_00618B18), with the car's headlights held (+0x13E) or +0x274, and the latch set:
  the latch is cleared and FUN_002DF9A0 re-applies the car's locks; unless the contact time runs, the player
  becomes the target, path +0x118 = 1 and by the mode +0x1E4: 1 (race to start) the chase behaviour +0x190 aims at
  the point +0x224 (FUN_0040B928(1), B950(0), B958(0)), +0x10 = its route, behaviour 5, state 4; 0 (follow) +0x10 =
  the follow route (reset), +0x1C4 = +0x1E0 and, with a cruise route, a drive to the follow route's first node
  (FUN_00408AA0, radius its +0x18; behaviour 5, state 1), else the follow route on +0x180 (FUN_0040CB18, behaviour
  1, state 2); 2 → state 6.
- States 1 → 2 when +0x1C0 or the behaviour reports done (vt+0x30): the follow route on +0x180, behaviour 1; 2 → 3
  when done; 4 → 5 (behaviour 0) when done.
- Following (states 1..3, FUN_003FE6A8): with d the xz distance to the target, beyond √+0x1DC the countdown
  +0x1C4 −= the step and below 0 the follower is lost (+0x1D0 = 1; the latch set again, FUN_002DF9A0 once); inside,
  +0x1C4 = +0x1E0; +0x1C = d. Racing to the start (4, 5, FUN_003FE718): +0x1C = the target's xz distance to the
  point − its own.

The cruise's set-up vt+0xEC (FUN_003E8A64) gives each car its mode from its race (FUN_003E8900, the open or put-aside
record by uid): with a follow race of one opponent +0x1E0 = 7.5 and +0x1DC = `FollowMaxDistance`²; flag bit 0 →
mode 0; bit 1 → mode 1 with the point = the race's start beacon (session city record +0x20 + race · 0x30 + 0x14)
and 5 (FUN_003FE728: +0x224.., +0x230 / +0x234); neither → mode 2 (FUN_004C9E38(race, 1) must exist).

**Native rival checks (2026-12-18, GU-153 / GU-166).** The San Diego post-win test profile
loads Vanessa (UID 13, follow) and Carlos (UID 12, race to start). The control channel positioned
the player near each AI car and at the finish for handoff checks. The drivers ran their own paths.
Vanessa went 0 → 1 → 2 → 3. Falling behind triggered CatchUp and Warning. Regaining range
produced KeepUp and reaching her after the route ended produced FollowMade and a race countdown.
In a separate run, remaining outside range through warnings 5 to 1 produced Lost, cleared
the waypoint and allowed another challenge immediately. Carlos was patrolling at about 18 m/s before the flash, then entered state 4. The arrow and
minimap target his race start. Entering the red marker before him triggered the won branch
without a second flash and loaded sd_ordered_easy_freeway_race01. These checks isolate the
state changes from player driving skill. They do not establish AI parity across the city.

A separate control test changed only the race index of UID 12 in a disposable profile from
7 to 45, retaining Carlos's patrol. He drove from roughly 34 m out to within 1 m of the
Jumps Galore beacon. State 4 → 5 produced HookmanThere once, then player entry registered
lost and loaded sd_ordered_med_jumpsgalore_race02 through race GO. This isolates the rival-first
handoff. Carlos used to stop
on the normal Freeway Haul approach near (−270, −837) or (−303, −855) in XZ: a planner error, fixed 2026-12-22
(opponent-ai.md "A race to the start that stops"). He now drives from his patrol to the start in about 70 s (state 5).

**The cruise's handling** (vt+0x40 FUN_003E6F90, every unpaused frame after vt+0x3C and the racers, before the
countdown FUN_003DE380): over the cars of path type 2: following (1..3) → f = the car; when its route is done (path
vt+0x34) and the player is within 28 m (xz² < 784) → made = f; else when the countdown runs (FUN_003FE6C8: +0x1C4 <
+0x1E0) the warning w = (int)(+0x1C4 / 1.5) + 1 for that car; when lost (+0x1D0) → lost = the car. Racing to the
start (4, 5) → r = the car; done → made = r. State 6 → made = picked = the car. Then:
- A follow made (f, made) → FUN_003E7C08 (unless picked, +0x0D): car mode 4 (FUN_0051A7A8), event 0x1B, racer +0 /
  +0x5D = 1, +0xC = the clock, the race picked (FUN_004C0010 with the car's uid), +0x0D, `Prepare_To_Race` (splash
  22), race state 6.
- Else, unpicked and in race state < 6: lost → FUN_003E7B08 (the player's car reset: FUN_002DA428, FUN_002ED800,
  FUN_002DC110, the HUD FUN_00272690; `hud_you_lost`; event 0x1A; the car's driver reset FUN_003FE4D0; FUN_00281578;
  the next activation at least now + `MinDelayForRaceActivationAfterFollow`), no chase; a new follow (f, +0x12C8 =
  −1) → FUN_003E7770 (a one-shot race ended quietly, FUN_003E60D0(0, 1); the race reopened if put aside,
  FUN_003E7A98; `hud_follow` with the hookman's name; car mode 0; events 0x17 (racer +0x70) and 0x34 (city,
  hookman)); no warning but one was up (+0x12D0 ≠ 0) → `hud_keep_up`, event 0x19; a first warning → +0x12D0 = w,
  `hud_catch_up`, event 0x18; a changed one → +0x12D0 = w, the number (`%d`, 0x660D2C). Otherwise: a new race to
  the start (r, +0x12CC = −1) → FUN_003E7860 (as FUN_003E7770 with `hud_race_to_race_start` and event 0x1E, +0x1484
  = 0); the hookman there first (made = r) → once (+0x1484): event 0x1D and its car in mode 4 (FUN_002DD890);
  without r, a state-6 car → FUN_003E7950 (the race reopened, racer +0x5D, the race picked, `Prepare_To_Race`,
  state 6).
- +0x12C8 = f (or −1 when lost), +0x12CC = r, +0x12D0 = 0 without a warning.
The texts are +0x139C[i] (constructor, 0x660C68: `hud_follow`, `hud_you_lost`, `hud_catch_up`, none, `hud_keep_up`,
`hud_race_to_race_start`); FUN_003E7610 shows them as splash 0xE, the warnings as 0x10 / 0x11 by +0x12D0's parity;
`hud_follow` / `hud_race_to_race_start` format the hookman's translated name (city record +0x2C by the car's +0x18).
A race to the start ends at its marker: FUN_003E5B48 shows only the chased car's race (+0x12CC) and, when the
player enters it (FUN_003DC3A8, no flash needed), FUN_003E7D40(uid, won = the hookman's route not done): car mode 4,
event 0x1C, racer +0 / +0x5D, the race picked, `CC_RaceToRaceStart_won` / `_lost` (splash 22), state 6.

### World labels: FUN_003EED00 (traced 2026-12-14)

PC rendering adjustment (2026-12-17). The traced five-unit offsets below overlap with the exported
smallspace glyphs at 960×720. The renderer expands baseline spacing to at least the scaled font
line height and keeps the prompt anchored where space allows. This is a readability adjustment,
pending PS2 visual comparison. The exported mcstrings02 keys for FUN_0050B218 use spaces.
The local-table test checks both bindings in en, es, fr, de and it when available.

The race draw FUN_003DB350 (in race states 4 and 5) calls vt+0x110 then vt+0x10C, before the HUD's draw
(FUN_002721E8 at 0x511F00). The label FUN_003EED00(radius, style, colour, marker, player, variant, offset, line 1..4)
draws up to four lines at a world point (ported, `worldlabel.rs`):
- Style FUN_003EEB58 (race +0x30, made by the base constructor FUN_003D1EB0): scale 0.5, the font `smallspace` and
  an orthographic camera over its own viewport (FUN_00531418, near −1, far 1), so its lines are in frame pixels.
- The marker goes through the view camera (FUN_00531678 with the translation as the world matrix; 0x70000710 =
  world · view · camera +0x10 · the screen matrix +0x50, FUN_0052E4E0). The screen matrix FUN_00530F30: +0x50 = W/2,
  +0x64 = −H/2, +0x80 / +0x84 = 2048 (DAT_0070E5B8 = 2048 − W/2 plus W/2; DAT_0061C390 / 394 = 0). Drawn only for
  0 < 1/w < 1, 1024 < x, y < 3071 and 0 < z < 4095. z = 65535 · (1 − depth) (+0x78 / +0x88 = ∓DAT_0070E5C0 / 2, 65535 for
  the 16-bit Z buffer, 0x527D2C), so the last test hides a label within about 16 near planes of the camera: 8 m with a
  chase camera (near 0.5), 1.6 m with the POV (0.1).
- x, y += the offset × (W, H) (DAT_0070E510 / 514). Variant 0 (centred, box flags (&~6) | 1): y = min(y, 1875).
  Variant 1 (right, (&~3) | 4): x = max(min(x, 2295), widest + 1800), y = max(min(y, 2213), 1850). Frame pixel = GS −
  2048 + size / 2. The box (FUN_002BB7C8) gets width +0x18 = 0.
- Fades: head = 1 − clamp01((camera distance − 75) / 25), mid = 1 − clamp01((camera distance − 50) / 25), prompt =
  1 − clamp01((player distance − 0.8 r) / 0.2 r); the camera is DAT_70000640. Alphas ((f · 255 & 0xFF) + 1) >> 1.
- Text (FUN_002BC8A0, scale 0.5): line 1 at y − 15 in 0xCCCCCC with the head alpha; with mid > 0.03 lines 2 and 3 at
  y − 10 and y − 5 in the colour's bytes (× 255, not halved) with the mid alpha; with prompt > 0.003 line 4 at y in
  0xCCCCCC with the prompt alpha.
- Lines (white texture DAT_006F4864; FUN_00530200 type 2): colour = the colour's bytes & 0xFE halved, the head alpha.
  f0 = x + 2.5 (variant 0) or x + 5, at y + 5; L = line 1's width + 5, variant 0 f0 += L / 2. The underline (f0 − L) →
  f0; variant 1 then a leader to the projected point: straight when f0 < its x, else down 55 first.
- The colour 0x6D4EF0 is copied each draw by FUN_003DB350 from the front end's pause list (DAT_00617ADC +0xC → +0xF0
  → +0x3E0, `RegColor`). The front end is built again on `tune/ui/ingame` for a race (frontend.md), so it is that folder's
  `pausemenulist.ui` of the language: 0.5 0.3 0, German 0.413 0.489 0.613.

Callers: the cruise's FUN_003E91B8 (vt+0x110; ported, `worldlabel::cruise_labels`): while the race state is below 5
and FUN_003E97A0 does not hold, a label per shown checkpoint (+0xE0 + player · 0xA4 hidden bits, uid +0x1370) at its
+0x110 with the radius +0x1394, variant 0, offset 0: line 1 a filler's (FUN_004C9D40) `nv_tokyoRaceMiniBoxMsg` (Tokyo
while FUN_004C89C8, `TokyoRacesComplete`, is clear) or `nv_cityRaceMiniBoxMsg`, a side quest's `nv_<class>` (record
+0x06, the names 0x619A40), any other race no label; line 2 `CM_<race>`; line 3 L"%s / %s" (0x660D62) of FUN_0033EBD0's
type name and the prize (FUN_003240B0); line 4 `circle to begin` when FUN_0050B218 finds HEADLIGHTS (map action 16) on
(DVC 6, KEY 0x20), else `flash to begin`. The hookman cars' labels FUN_003E8D98 (vt+0x10C; ported, `worldlabel::hookman_label`,
GU-153): with the view's car +0x70 → +0x98 (its HUD manager's on flag) and the session's +0x10D set, per racer below
race +0x18 whose car is not a ghost (+0x24 → +8 → +0x139) and whose driver +0x78 has path type +8 = 2 (the hookman
driver) in state +0x1CC = 0 (FUN_003FE6B8, cruising with no target): at the car's matrix translation raised by its
bound's AABB max y (FUN_0025D950 +0x18) + 0.25, radius DAT_00618B14 (50), the style +0x30, variant 1, offset
(−0.15, −0.3); from its race (FUN_003E8900, by uid) the hookman's name (city record +0x2C), `CM_<race>`, L"%s / %s"
(0x660D62) of the type name and the prize (record +0x28, truncated) and the prompt. FUN_003E8900 first
tries the open UID (FUN_003E88A0), then put-aside (FUN_003E88D0). A double miss spins forever
in the executable. PC skips the orphaned label. The
Tournament task's start label FUN_004A84D0 (vtable 0x6338E8 vt+0x28, from the race's vt+0x48 FUN_003DEA60; ported,
`worldlabel::tournament_label`): in the cruise with a marker (+0x18) and FUN_003E97A0 clear, at the marker +0x24 for
the player's car with the radius +0x1394, the task's style +0x1C, variant 0, offset (0, −0.3); line 1 the `NameLong`
text, line 2 empty (0x6683D2), line 3 the prize (FUN_003240B0) as `%s` or with a `Reward` `%s / %s` and the reward's
text, line 4 the prompt as above (progress.md "Tournament task"). The base class's
vt+0x10C FUN_003DAEC0 (network names) is M-03's.

## `.srac` (3 files, `tune/race/detroit/`)

Each holds only `NumShortcut 0`: the shortcut section of the `.rac` format on its own.

## `.rac` opponents (`numopponents`, FUN_003D6E88)

Records of 0x90 bytes (plus 0x60-byte AI state, FUN_003D1060 / FUN_003D1690). Per `Opponent { … }`:

- `CarType <vp>` (car index FUN_004B2A90), `PosDir x y z dx dy dz` (heading from atan2(-dx, -dz)), then optional keys
  in this order: `DisabledAtStart`, `RemoveAtEnd`, `RespawnCop`, `CopBehaveRam`, `CopBehaveNudge`, `CopBehaveBlock`,
  `CopBehaveAlongside`, `AttackPlayersOnly`, `InitialSpeed`, `NonCompetitorAI`, `ThrottleLimit`, `ModValue`.
  `DisabledAtStart` → +1 (inverted), `RemoveAtEnd` read and dropped; only when the session's +0x108 (network) is
  clear: `RespawnCop` +2, `CopBehaveRam` +4, `CopBehaveNudge` +5, `CopBehaveBlock` +6, `CopBehaveAlongside` +7,
  `AttackPlayersOnly` +3 (each the integer ≠ 0). FUN_00402700 hands +2, +3, +7, +6, +5, +4 to the cop path
  FUN_00411000 as +0x1C4..+0x1C9 (opponent-ai.md "Cop path"); `CopKeys` in the port.
- `[NumUsedRubberBand n]` then `RubberBand { [RubberBandMinDist] [RubberBandMaxDist] [RubberBandMinThrottle]
  [RubberBandBehindMaxThrottle] [RubberBandMinSpeed] [RubberBandBehindMinDist] [RubberBandBehindMaxDist]
  [OutsideTrafficThresholdSpeed] [OutsideTrafficPenalty] }`.
- `numPersonality n` + `Personality { … }` (FUN_003D7B30), bytes on the opponent: `AvoidSST` +0x5B, `UseSST` +0x5C,
  `RamsPlayer` +0x58, `FishtailPlayer` +0x59, `BlockPlayer` +0x5A, `AttackCops` +0x5E; `UseBadPowerups`, `UseNitro`,
  `UseGoodPowerups` and `UseBurnoutStart` are read and dropped (the latter sets +0x61 = 0xFC); `UseEarlyStart` f32
  +0x64. These keys are nested in the `Personality` block, and the port reads them there (`Opponent::early_start`,
  `rams_player`; until 2026-12-07 it read them from the opponent block and always got 0).
- `[NumCarAiInfo n]` + `CarAiInfo { … }` (FUN_003D7910), f32 on the record: `TurnConst` +0x70,
  `HandbrakeEarlyTime` +0x74, `HandbrakeSteerMultiplier` +0x78, `MaxBrakeDeceleration` +0x7C, `SteerScalar` +0x80,
  `CarFrictionHandling` +0x84, `FrictionMultiplier` +0x88, `SlidingFrictionFactor` +0x8C.
- `Route { … }` (FUN_00408050 on the AI route object +0x50): `[RedoStartCutOnLap n]`, `[NumOfLaps n]` (the route's
  lap count is then set from the race's, race +0x664), `numWaypoints n` and n × `Waypoint <intersection> <int> f f f
  f` (0x58-byte records; the first number is an intersection id: the shipped values match the ids in `.override`,
  whose reader drops them, so how the route resolves them is still to trace),
  `numEdges n` and n × `edge <from> <to> <weight> <flag>` (waypoint indices, -1 = start / end).
- then `[PreRacePath …]` (FUN_003D1238).
- Shipped data that does not fit the city (found 2026-12-22 by racing every event, `mc3 --race-check`): six Tokyo races
  (`bridgestobabylon_race01`, `cruisindahood_race01`, `highroad`, `rotsaruck`, `spicyroll`, `handroll`) name
  intersection ids that the shipped `tokyo` road graph gives to other places, so their rivals drive to the wrong
  crossings and get stuck. Bridges to Babylon, Spicy Roll and Hand Roll were run on the PS2 too (PCSX2): no rival
  finishes there either (0 of 5 each), stopping at the same places as the port's. Nothing is changed in the port.
  `ordered_easy06_air_race01`'s one rival stops after 12 of 23 checkpoints at (-1579, 33) on the PS2, (-1575, 42) in the
  port. Atlanta's `atl_ordered_med_fearless_race01` has a shortcut (36 to 137) whose nodes go straight from (219, 426) to
  (26, 424), across a sunken road's wall and a building: rivals that draw it stop at the wall until the stall respawn.

## Shortcuts (`NumShortcut`, FUN_003D8288; also the whole of `.srac`)

`Shortcut { SourceIntersection i DestinationIntersection j numShortcutNodes n` then n lines `x y z width int f f f`
`}` (0x18-byte entries at race +0x4C, count +0x50): a hand-made path between two intersections (-1 = race start /
end).

## Other `.rac` sections (grammar)

Section → parser (FUN_003D49D0 dispatch) and the shape of its data. Numeric columns not named by a keyword are listed
as they appear; their meaning is with the race logic (X-12) unless a key names them.

| Key (files using it, non-zero) | Parser | Data |
|---|---|---|
| `numHelicopters` (0) | FUN_003D6D18 | unused by the shipped races |
| `numBangers n` (109) | FUN_003D6240 | n lines `<prop model> x y z dx dy dz f f "s" "s" "s" "s"` (race props, e.g. autocross cones `a_prop_autox_…`) |
| `numControlledAmbients n` (239) | FUN_003D65D8 | `ControlledAmbient { PosDir p d  Properties <va vehicle> i i i i f f i MotionPathType <StartToEndPath>  NumAmbientPathNode m  m × (x y z dx dy dz f) }`: see "Controlled ambients" |
| `numControlledTrains n` (101) | FUN_003D6970 | `ControlledTrain { PosDir p d  Properties <speed> }`: see "Controlled trains" |
| `NumTriggers n` (280) | FUN_005A59B8 | `Trigger { Line x0 y0 z0 x1 y1 z1 i \| Circle x y z r  TriggerBy { PlayerTriggered i OpponentTriggered i [ResetProp i] }  Randomness f MinTriggered i MaxTriggered i  NumTriggerEvent k  k × Event i i i f f f  LapsActive { n l… } }`: see "Triggers" |
| `NumTimerTriggers n` (245) | FUN_005A5AF8 | as `Trigger` with `Timer t` in place of the shape and without `TriggerBy`: see "Triggers" |
| `numWeatherNodes` (0) | FUN_003D5C88 | `Weather` / `Properties` with `Fog` / `Rain` areas, `Circle` / `Ellipse` shapes (unused by the shipped races) |
| `NumAmbientRoads n` (309) | FUN_003D87D0 | `AmbientRoads { n × (road f) }` (per-road traffic density) |
| `NumPedestrianRoads` (0) | — | hangs the parser (debug trap) |
| `NumClosedRoads n` (269) | FUN_003D89A0 | `ClosedRoads { n × road }` |
| `NumPowerUps n` (243) | FUN_005525C0 (race +0x80) | `PowerUp { Position p  Radius f f  Height f  PickupType Powerup\|Flag\|FlagReturn  ResetOnLap i  MysteryPowerUp i  DisableInAIGame i  SpawnInterval f  NumPowerUpTypes k { k powerup names } }` (names as in `weapons.mcpowerupmgr`, abilities.md "Pickup records"); `mc3_assets::race::PowerUp` |
| `numControlledModelTypes` (0) | inline | unused |
| `NumPreRaceCameras n` (266) | FUN_003D8EE0 | `CameraNode { PosDir p d  ExpectNumRacers  NumAnimations k { k × (<anim> <racers> Transform) } }` and `FinishingCameraNode { … }` (FUN_003D9000: with `ExpectNumRacers`, the entries whose `<racers>` equal the racer count are stored (the last wins) at race +0x694 / +0x6D4 with the normalised direction (negated for the finishing node); without an intro cutscene the race start (FUN_003D49D0) builds the pre-race camera player at +0x730 from it, loading `anim/<anim>.anim` (FUN_003F0C90 → FUN_00457258("anim", name)); its length frames / 30 stretches the pre-race; ported as `race::CameraNode`) |
| `CutSceneList` (175) | FUN_003D8BA0 | `{ numCutSceneNodes k  CutScene <id> { filename <racers> <cutscene> …  Pos p  EndPos p … }  FinishingCutScene … }`: per node the entry whose `<racers>` equals the race's racer count (FUN_003D8A88: the local players of DAT_00619B10 +0x4C whose byte +0x13A is 0 — the front end FUN_00321778 sets 1 player with the byte 1, and press start FUN_001B2480 clears it, plus the opponents whose car's vehicle class is not 9 `copcar`; no matching entry, no cutscene); placed at `Pos`, facing normalize(`EndPos` − `Pos`) (negated for `FinishingCutScene`), cutscenes.md |
| `FinishingGrid n` (235) | FUN_003D9220 | `{ n × RacerData x y z dx dy dz }` (finish positions per rank) |
| `numSounds n` (5) | FUN_003D93D8 | `<name> x y z dx dy dz inner outer f <bank:sound> f i`: race sound emitters, see "Race sound emitters" |
| `numAutoCopNodes n` (167) | FUN_003D9E78 | n × `CopImmune x y z radius` (race +0x44 count, +0x48 0x10-byte records: the centre and radius², each registered by FUN_004019F8 in the list DAT_00714240 that FUN_00401A38 checks; `Race::cop_immune`) |
| `RoadBlockData` (0) | FUN_003D9788 | `maxRoadblockOpponentCops …` (unused by the shipped races) |

The road numbers in `AmbientRoads` / `ClosedRoads` are the graph's (traced 2026-12-22): FUN_003D87D0 and FUN_003D89A0 look
each up in the loaded road graph (roadgraph.md). An ambient road's density is its value (traffic.md); a closed road
gets density 0 and FUN_005044C0 closes its edges, which the AI graph reads too. Ported: `traffic::apply_race_roads`.

## Race sound emitters (`numSounds`, traced 2026-12-14)

FUN_003D93D8 reads the count into race +0x3C and, offline (FUN_004B7218), builds that many 0xA8-byte objects at
+0x40 (FUN_0058C0C8, vtable 0x6358B8: the base FUN_0044F900 (vtable 0x632B20), an area voice at +0x18 (FUN_0058B9F0,
vtable 0x6358D8, FUN_0044B0C8 with an area list +0x74 / count +0x78), +0x94..+0xA4 = 0); online the lines are read and
dropped and the count is set to 0. Per line: a name (dropped), the position, a direction (dropped), the inner and
outer radii, a float (dropped), the sound name, a float and an int (both dropped). The object gets one name slot
(FUN_0044F490(obj, 1, 0)), one area entry (FUN_0058BDE8: centre, inner, inner², outer, outer², 0x1C bytes), the
voice's group `Ambient Effects` (manager +0x2C, FUN_0058C528), the name (FUN_0058C1E8: a `Playlist:` name loads that
`.play` into +0x94, others are kept as the slot's string) and flags +0x98 |= 8; a `Stream:` or `Playlist:` name is
also passed to FUN_0058C548 with the manager's +0x78. The shipped data: five Detroit races (`dt_drag_med_trainjump_race02`,
`dt_ordered_easy_downtown_race01`, `…_muscledrift_race01`, `…_speed_race01`, `dt_ordered_med_cityrace_race03`)
each hold one `FountainAudio` at about (−42.9, 0.15, 220.1), radii about 18.4..21.5 / 21.4..24.5, `PROP_D:FOUNTAIN`.

**They never sound in the shipped game.** The only start is FUN_0058C290 (flags |= 1, the area volume FUN_0058BB88
from the nearest listener, then the name played on the voice, or a playlist pick on sound manager channel 1), reached
from trigger event kind 53 (vtable 0x636458: fire FUN_005A6EE8 and FUN_005A6F88, each through FUN_003DD2A0(race,
index)), and no shipped `.rac` holds an event 53 (the kinds used: 0..13, 16, 22). The object's update vt+0x10
FUN_0058C378 (the flags' state machine: bit 1 playing → area volume, stop below 0.005; bit 2 restart; bit 3 idle, timer
0; none: a timer +0xA4 that re-arms between +0x9C and +0xA0 with a shared rand() draw) has no caller: the only code
that walks race +0x40 is the load, the destructor FUN_003D2890 (vt+0x08), the race reset FUN_003DD1B8 (each
FUN_0058C1A8: voice stopped, flags and timer 0, a playlist's +0x10 = 1) and FUN_003DD2A0. So the port reads nothing
of them (the `numSounds` block is skipped by the race parser).

## Controlled ambients (`numControlledAmbients`, traced 2026-12-07)

FUN_003D65D8 reads n records into race +0x720 (0xB8 bytes each, count +0x724, vtable 0x62FCC8, constructor
FUN_003D02C8); in a network session (DAT_00619B10 +0x108, FUN_004B7218) it skips the blocks. A record
(FUN_003D04F0): `ControlledAmbient {`, `PosDir` position (+0x00) and direction (+0x0C), then `Properties`
(FUN_003D06B8):

| Token | Record | Use |
|---|---|---|
| `<va vehicle>` | +0x18 (100 bytes) | the traffic model; with the next two integers (> 0) FUN_0021B1C8 may replace it (below) |
| integer 3 (> 0) | +0x7C (default 1) | the car stays where it is (FUN_00230268, with the flags below) |
| integer 4 (> 0) | +0x7D (default 1) | the slot waits in state 2 until started (FUN_002304C8) |
| float, float | +0x88, +0x8C | e.g. 20, 8.5 / 0 |
| integer 5 (> 0) | +0x7E (default 1) | |
| `MotionPathType` + `LoopPath` / `ToAndFroPath` / `StartToEndPath` | +0xB0 = 1 / 2 / 0 (FUN_003D0F38) | |
| `Wrecked`, `Parked`, `OnFire`, `pedAvoidance` | +0x81, +0x82, +0x83, +0x84 | optional words |

The two integers after the name pick the vehicle (FUN_0021B1C8 → FUN_00230C60, traced 2026-12-07) from the city's
density list (traffic manager +0x38, `tune/traffic/<city>/<city>_<time>.density`: +0x18 / +0x1C = the rows before
the `Large` / `Small` marker lines, FUN_00231688): neither set keeps the name (the row of that name, FUN_002309E0);
the first alone draws a row from [Large, Small) (FUN_00230B10), the second alone from [Small, rows) (FUN_00230BC0),
both from [Large, rows) (FUN_00230A70), each one step of the shared seed DAT_006D5550, ((x >> 16) & 0x7FFF) % the
range size; the row's name is copied over the record's. The shipped races set the second on 12,224 records, the
first on 820 and both on 47 (most of them `va_civic_sh`, so a random small car). `OnFire` is read only by
FUN_00230268 (the car stays still); nothing else reads +0x83.

then `NumAmbientPathNode m` (FUN_003D0868), optionally `HasPathHeightOffset`, and m lines `x y z dx dy dz f`
(+0xA0 positions, +0xA8 directions, +0x98 the floats; `HeightOffset h` per line into +0x90 with the key). With one
node, `PosDir` replaces it. The shipped races hold 16,660 records (all `StartToEndPath`, none with height offsets):
3,315 `Parked`, 60 `Wrecked`, 4 `OnFire`; 4,761 stay still.

The race start hands them to the traffic manager (FUN_0021A678, from 0x3D36A8 / 0x3E5AB8 / 0x3E5B08): each gets a
0x30-byte slot (+0x00 the traffic car, +0x04 the record, +0x08 the state) and a pooled car (FUN_00219A38: model by
name, FUN_00224230, car +0xB4 = the slot, +0xD0 = 1). The slot reset FUN_00230440 places the car (FUN_00223F08 from
the record), enters state 1 and, for `Wrecked`, disables it (FUN_0022A838: speed +0xEC = 0, +0x157 = 127, so
FUN_00226BD0 turns its hazards on). The state machine FUN_00230330: 1 → 2 (wait, +0x7D) or 3; 3 → 4 (two or more
nodes) or 6; 6 → 9 when the car stays still (FUN_00230268: +0x7C, `Wrecked`, `Parked` or `OnFire`), else car +0xD0
= 0 and 7 (drive); 7 → 8 (FUN_00230570). Read by `mc3_assets::race::ControlledAmbient`.

The scripted cars live in the manager's second car array and are ticked by the traffic scheduler FUN_0022EBA0 like
the pooled ones (FUN_0021C240's second call, cursors manager +0x94 / +0x98): levels 0–1 every frame, level 2 and
levels 3–4 in round-robin groups. A standing wrecked car's tick (FUN_0022E8F0 → FUN_00226EE0) runs the hazards
FUN_00226BD0 while its level is below 4. A car whose slot has not started it (+0xB8 = 0, set
by the reset FUN_002306D8) stands: its first tick (FUN_00226C80 with +0xD0 = 1 → FUN_002258F0) zeroes the placement's
speed (DAT_006B9EBC × 4) and FUN_002261F0 moves nothing; later ticks take FUN_00226EE0 (stopped). The engine places
every record (`CityTraffic::add_scripted`, GU-72): the car at the record's point − direction · pool +0x298
(FUN_00224418), drawn with its pool's model (a model that is not one of the variant's pools is loaded for it), with
hazards for `Wrecked` and no tail lights for `Parked`. The race triggers (below) take records out, put them back and
start them.

A start (FUN_002304C8, or the slot step FUN_00230610 in state 4, which every slot runs each manager update from
FUN_0021C3B0) stores the trigger's value (the triggering car's speed |v|, FUN_00561070; 0 from the reset's timers) in
slot +0x28 and calls FUN_00226AA8(value, car): path cursor reset (FUN_0022E608: cur 0, next 1), +0xFC = 0, a cubic
FUN_0022A590 from the point +0xD4 / heading +0xE0 to node 0, +0xB8 = 1, with record +0x8C ≠ 0 the record speed +0x88
= value × +0x8C (+0x7E = 1), speed +0xEC = the node speed (FUN_003D0FA8: +0x88 when +0x7E, else +0x98[cur]) and the
rate +0x100 ×= 60 / 30; then slot state 5. FUN_0022A590 is a Hermite cubic: L = |p0 − p1|, tangent T0 = d0 · 0.5L,
or, when d0 · d1 < −0.7071, d1 turned by 2.356 rad and scaled 0.707L; T1 = d1 · L (d1 not normalised). The path car's
tick (FUN_0022E8F0 → FUN_00226C80, at any level) brakes for obstacles (FUN_00225450 / 648 / 750, +0x159), sets the
speed (FUN_002258F0: towards the node speed at +2.68224 m/s² below it − 0.44704, capped at 44.704, or −1.78816 m/s²
above it; FUN_00223D40 = 1 for a path car) and drives (FUN_002261F0): t += speed · dt · rate; at t ≥ 1 the cursor
advances (FUN_0022E620: `StartToEndPath` cur + 1, `LoopPath` wraps, `ToAndFroPath` turns at the ends) and a new cubic
runs to the next node; under 1 m a step the heading trails the tangent (k = min(s · rate · (tangent · heading),
2·axle − 1) − 2·axle), else it is the unit tangent; rate = 1 / |tangent|. When the path is done (`StartToEndPath`,
cur ≥ count) +0xB8 = 0 and the slot step enters state 6 → 7 (or 9 when it stays still), car +0xD0 = 0, then 8 with
the hand-over to the road traffic: FUN_002305A0 takes the edge nearest the car within 10 m in its routing cell
(FUN_005053A0, a copy of FUN_005051A0) and FUN_002243A8 puts the car on it (+0x108; FUN_0022A338: the car's length
off and back onto the edge, the next edge FUN_00224D70 with +0xB4 set, so flag-0x2 edges are allowed, or, with
none, FUN_0022A828: speed 0 and +0x15A = 1; a cubic from the point / heading to the edge's end vertex and its
tangent; speed = edge +0x04 × 0.1; +0x100 = +0xFC = 0, so FUN_00225C98's first step moves it 0 m, keeps its
heading and stores the tangent's rate). From then on FUN_0022E8F0 drives it as a pool car
(FUN_00226C80's road branch, speed coefficient pool +0x8C, FUN_00223D40) when it has an edge, a next edge and
+0x15A clear, else FUN_00226C28 holds it (speed 0); FUN_0022EA50 takes a car with +0xD0 ≠ 1 out once it is outside
every view's circle 2 (circle 1 with +0x15A). The lane-change decision FUN_0021D268 also runs on them (FUN_0021C240's
second call, over this list with its own round-robin cursor; only cars on a road edge, +0x108, qualify). Ported in
`CityTraffic` (`Scripted`, `hand_over`, the first step's hold `LaneChange::hold`, `scripted_lane_decisions`, GU-72); the per-car speed offset +0xC8 comes from the
array's growth (FUN_00219A38 at the race start, FUN_0021A678: when full it is rebuilt 8 larger, each new slot's
constructor FUN_002234A8 drawing +0xC8 from the shared seed, the old slots copied over by FUN_005BA658), with the
seed's state interim (GU-72).

## Triggers (`NumTriggers` / `NumTimerTriggers`, traced 2026-12-07)

The race's trigger manager is embedded at race +0x5C (vtable 0x636288, constructor FUN_005A56B0): the positional
triggers at +0x08 (`NumTriggers`, the parser FUN_003D49D0 at 0x3D5208 → FUN_005A59B8), the timer triggers at +0x10
(`NumTimerTriggers`, 0x3D5230 → FUN_005A5AF8) and the active list at +0x18. Both read n blocks through FUN_005A4790:
`Trigger {` then `Line` (FUN_005A48B8: 0x54-byte object, vtable 0x636228), `Circle` (FUN_005A4928: 0x48, vtable
0x6362B8) or `Timer` (FUN_005A49B0: 0x3C, vtable 0x636318); the object's parse (vt+0x2C FUN_005A3740) reads the shape
(vt+0x48), `TriggerBy` (vt+0x4C FUN_005A37E0), `Randomness` (vt+0x50 FUN_005A3AF8), the events (vt+0x44 FUN_005A3BB8
→ FUN_005A4E28) and `LapsActive` (vt+0x54 FUN_005A3908). Read by `mc3_assets::race::Trigger`; the shipped races
hold 16,972 `Line`, 54 `Circle` and 2,302 `Timer` triggers (every timer one in a `NumTimerTriggers` list).

| Part | Fields | Notes |
|---|---|---|
| `Line a b flag` | +0x38, +0x44, +0x50 = flag ≠ 0 (FUN_005A5118) | |
| `Circle c r` | +0x3C centre, +0x38 radius (FUN_005A6570) | |
| `Timer t` | +0x38 (FUN_005A67A0) | read by nothing else; the timer test (vt+0x18 FUN_005A67D8) returns 1 |
| `PlayerTriggered p` | +0x11 = p > 0 | default 1 (FUN_005A34C0) |
| `OpponentTriggered o` | +0x14 | default −2 (none); −1 any opponent; o ≥ 0 is mapped to the session's racer index (FUN_004BE780: the set bits of DAT_00619B10 +0x3D4 below o), or −2 when bit o is clear |
| `ResetProp r` | +0x18 | −1 without it |
| `Randomness f` / `MinTriggered a` / `MaxTriggered b` | +0x1C / +0x20 / +0x24 | defaults 1, −1, −1 |
| `NumTriggerEvent k` + k `Event kind index mode delay f2 f3` | the event list +0x04 | FUN_005A4E28 reads three integers and three floats, FUN_005A4B18 builds the event, FUN_005A4B00 sets its +0x00 = mode and +0x04 = delay |
| `LapsActive { n l… }` | n bytes at +0x30 | read by nothing else in the trigger code |

**Events** (0x18 bytes, 0x20 for kinds 10 and 22; +0x08 the time, +0x0C done, +0x10 the kind's vtable, +0x14 the
index): kind 10 (vtable 0x6363B0; 12,766 shipped) the controlled ambient slot index + +0x18 (+0x18 = the count of
scripted cars before this race's records, FUN_005A43E8 via race vt+0x98 FUN_003DEF78 when it is above 0, from
FUN_0021A678; 0 for one race), 11 (0x636110), 12 (0x6364C8, 184), 16 (0x6363E8, 10,263; racer `index` mapped like
`OpponentTriggered`, 999 when absent: the fire FUN_005A6C58 acts on that racer's path), 22 (0x636490, 2,436; the signal
controller FUN_00501818(index) (graph +0x4C, 0x38 each), +0x18 = (int)f2, +0x1C = f3; skipped in a network session:
the fire FUN_005A6FE8 forces the controller, see "Signal events"), 41 (FUN_005A6E18), 48 (0x636378) and 53 (0x636458). An event's
methods: vt+0x0C fire, +0x10 tick(clock), +0x14 arm, +0x18 disarm, +0x24 activate(racer, add clock), +0x28
prepare(state). For kind 10: arm FUN_005A6A98 runs the slot reset FUN_00230440 (the car placed again); disarm
FUN_005A6B00 → FUN_00230498 takes a car in the world (+0xB9) out (FUN_00223DA0); activate FUN_005A6A60 keeps the
racer at +0x1C; the fire FUN_005A68C0, when the session's +0x0C and +0x10B are set (the session constructor FUN_004BDDE0 sets +0x0C = 4 and +0x10B
= DAT_00619D71, 1 in the executable's data; FUN_001A5B08, the setup that sets DAT_00619B00 = 3, stores +0x10B = 1;
the engine runs with these defaults, so both hold), starts the slot: FUN_002304C8(racer, slot) stores the racer in the slot's +0x28 and from state 2
goes to 3 and, on reaching 4, starts the path (FUN_00226AA8(racer, car)) and state 5. The tick: kinds 10, 12, 22,
41 and 48 fire once +0x08 < the clock; kinds 11, 16 and 53 (FUN_005A3430 / FUN_005A6D40 / FUN_005A6F30) subtract
the clock (DAT_00619DB8 +0x0C, the value FUN_005A3C10 passes) from +0x08 each tick and fire at ≤ 0.

**Reset** (race vt+0x9C FUN_003DEEE8 → FUN_005A5960): each trigger of both lists is prepared (vt+0x30 FUN_005A4368):
FUN_005A3DB8 draws r from the simulation seed DAT_006D5550; when `Randomness` ≤ r every event is disarmed and the
trigger is off (state 0); otherwise it is armed (state 1), every event disarmed, and the chosen list (+0x28) built:
with `MinTriggered` and `MaxTriggered` both negative all events, else (a negative or too large min becomes 0, a
negative or too large max becomes k − 1, both stored) count = rand % (max − min + 1) + min events — all when
count = k, else distinct picks, the first rand % k and each next (last + rand % (k − 1) + 1) % k, skipping repeats.
The chosen events are armed, then each gets vt+0x28 with the state (kind 10's FUN_005A6998: done, +0x08 = +0x04).
Then the active list is emptied and every timer trigger not in it is fired with racer 0 and the clock not added
(FUN_005A6040) and added. So a record named by a trigger appears only when its trigger passes the roll and picks it.

**Update** (FUN_003DD188 → FUN_005A5BD0, the race's per-frame update): for each local player's car (FUN_005A5E68)
the armed triggers with +0x11 are tested, then for each opponent i (FUN_005A5D80) the armed ones whose +0x14 is −1
or i; the tests (vt+0x18) use the car's position before the physics step (car +0x68 → +0x44) and now (+0x18 →
+0x34): `Line` FUN_005A5188 — the step's (x, z) segment crosses the line's (FUN_0023D688: FUN_0023D720's parameters
both in [0, 1]; the cross product below 1e-5 with the flag, or within ±1e-5, misses), `Circle` FUN_005A6600 — inside
the radius now and outside it before. A hit fires the trigger (vt+0x28 FUN_005A3D18: state 1 → 2, each chosen
event activated with the racer and +0x08 = delay + clock) and adds it to the active list. FUN_005A5C78 then runs
each active trigger (vt+0x24 FUN_005A3C10): in state 2 each chosen event not done ticks; once all are done (at once
when not in state 2) it goes to state 3 (vt+0x38; +0x10, which would send it back to 1 through vt+0x3C, is only ever
cleared) and leaves the list. An AI racer's lap (its lap handler FUN_003F3878, indexed by AI racer, → FUN_005A6348, at each lap and
the finish, with the laps left after it; the players' lap handler FUN_003F3608 does not call it) prepares a positional trigger again (vt+0x1C FUN_005A4480 → FUN_005A44D0, then vt+0x30) when its
+0x14 is the racer, `ResetProp` is −2 or the laps left + 1 (−1: never), and FUN_005A4570 holds: every chosen event's
type (vt+0x2C: kind 10 → 0, 22 → 2, 16 → 3, 12 → 6) is 3 and its mode (+0x00) is 4, i.e. the trigger only asks for
nitro (vacuously true with none chosen). The shipped `ResetProp` is −2 everywhere (11,757 triggers, nearly all with
`OpponentTriggered` 0..7), so each opponent's nitro triggers re-arm every lap. The give-up reset FUN_00403118 (with the
car's racer number +0x5D) re-prepares the same way without the `ResetProp` test (FUN_005A63F8 → FUN_005A4520) and stores
the car's nitro charges (+0x180 → +0x12) minus that count in path +0x2C. Nothing reads it (2026-12-07): the path reset FUN_003FA048 (vt+0x20, run just before
the store) zeroes it; no slot of the base or racer path vtables (0x630DB0 / 0x631470) nor any of their direct callees
loads +0x2C from the path, and the store at 0x4031A4 is the only access through a racer's +0x78 in the executable. Ported
(`Triggers::lap` / `give_up`, for the opponents' laps and give-ups). Before the race, unless DAT_00619B10
+0x45 is set, FUN_005A6480 (0x3D3600) sets `Randomness` 0 on a trigger with two or more kind-10 events whose record's
vehicle name contains `va_cop` (vt+0x1C FUN_005A6B68; FUN_005A4628 also needs two or more events). The session
constructor FUN_004BDDE0 sets +0x45 to 100 (next to +0x44 = 100); the only other writer of the session's byte is the
career's set-up copy FUN_004CD2B0 (0, or 1 / 2 from the race record's cop bits; FUN_004BDB00 copies it), so the rule
runs in career races without cops (corrected 2026-12-08; the shipped `va_cop` ambients never take the density
registration, so their names stand). Ported (the trigger list's `Randomness` before `Triggers::new`).

**Garage doors** (FUN_003D2CF0 at 0x3D3460, traced 2026-12-14). When the racers are made, offline (FUN_004B7218),
with one local player (session +0x50) and not in the race editor (+0x48), every library prop whose type name holds
`anim_garagedoor` (FUN_00432F10, in class order 0..0x1C) gets a destination: the session city (*DAT_00619B10, the
`career::CITIES` index) when it is 3 or more, else the nearest in x / z (strictly, the first of equals) of the city's
three points DAT_0065FB50 (x, z for destinations 0..2: San Diego (379.6, −86.2), (92.1, 405.8), (92.1, 417.6);
Atlanta (−785.6, −162.6), (310.19, 146.7), (−773.39, −163.7); Detroit (−1263.2, −329.4), (−1278.3, −329.4),
(−153.8, −80.7)) to its matrix origin (vt+0x24 +0x24 / +0x2C). When the destination's `C` rule passes (FUN_004D42E8)
and the local player's car config (DAT_00619B14 +0x120 + player · 0x2C) has +0xDE (a garage slot's copy) or the
destination is the session city, two triggers join the positional list (FUN_005A5A10 on race +0x5C):
- FUN_003F0178 (0x58 bytes, vtable 0x630518): a `Line` from the prop's position (vt+0x0C) − its x row (vt+0x24) ×
  its radius (vt+0x14) to + that, flag 0, +0x10 = 1 (repeat), player-triggered, opponent 0, randomness 1, no events,
  the city at +0x54. Its fire FUN_003F0328 (base fire, then): to the session city enters the garage (FUN_00353F38, then
  FUN_00334F68 unless DAT_006179B5) outside the career, or in it when DAT_00618AE0 +4 → +0x10 is 1; else in the career (DAT_00619B00 = 2) moves to
  that city (FUN_004C0940 / FUN_004C0930(3) / FUN_004BFB88, `Changing_City`), else with one local player and race type
  0 sets the set-up's city and restarts (vt+0x0C(6) on DAT_00619958). In detail (traced 2026-12-14): the garage
  entry FUN_00353F38 = in career FUN_004C05C8 (root state 7), FUN_004BFD60(root, 6), FUN_003DFFF8 (empty, with
  `Racers at end of race (ChooseGarage)`), FUN_004BFB88, FUN_004C00D0(root, 0); outside it app state 0x12. FUN_00334F68
  (unless DAT_006179B4) stores DAT_00619B00 in DAT_0070E568. The move to a city copies DAT_006619C8's 16-byte entry
  (by destination: sd (112.3, 0.1, 422.3, 51.0), atlanta (−778.1, 0.1, −184.8, 184.0), detroit (−1284.3, 0.1,
  −320.4, 313.6)) into the root's knowledge base +0x20..+0x2C (`CruiseStartData`), then FUN_004C0940(root, city),
  FUN_004C0930(root, 3), FUN_004BFB88; with race +0x10 = 1 (the cruise) FUN_003E7EA8(race, `Changing_City`). The arcade
  restart clears the set-up's race name +0x68 (FUN_004BE760 → FUN_00432E08 on +0x68), so the reload's FUN_003E9FF0
  finds no name (strlen 0, not the editor) and returns 0, which its caller FUN_001A9C38 (0x1A9E38) ignores: the
  session runs a roam race with nothing loaded: the car on the `.reset` file's point 0 and the race state's lengths
  of the race before (nothing resets DAT_00619DB8 +0x18 / +0x1C / +0x24; GU-144). Outside the career the garage (request 0x12, FUN_001A6470) keeps the
  session mode (an arcade race's 1, roam's 0) in DAT_0070E568, and its exit FUN_00332220 then requests 6 (3, entered
  from the front end, requests 0x16 instead; 2 is the career's path): the race's set-up
  reloads with the session's car config now the garage's shown one. The +0xDE flag is set in every garage slot
  (writers: the purchases FUN_00333D28 / FUN_00334E80 and the reward FUN_0032EE98 set 1, the reset FUN_004ADC38
  clears, the copy FUN_004ADD90 keeps), so the other cities' lines exist whenever the car comes from the garage.
  Ported (`App::garage_line`, `App::arcade_garage`, `Args::garage_slot`; GU-144).
  The career cruise lacks RaceProgress. It now builds the same unlocked doors independently and
  checks each simulated movement segment. The 20 m circle moves the prop and its collider. The line
  enters state 7 for the local garage or the type 1 finish clock for travel. The career root
  enters the destination cruise before the save point. The old driving crumb cannot overwrite
  the incoming start during the finish. The city tag still belongs to the last driving crumb.
- FUN_003EFF68 (0x48 bytes, vtable 0x630578 on the `Circle` 0x6362B8): radius 20 at the prop's position, the same
  flags; its test (vt+0x18 FUN_003F0108) runs the circle test only with one local player (FUN_004B7138) and race
  type (session +0x18) 0 or 1. One event (0x20 bytes, vtable 0x636148; +0x14 = −1, +0x18 the prop, +0x1C = 1):
  activate FUN_005A5030 (the base), prepare vt+0x28 FUN_005A3350 (FUN_0038D730(prop, 2, 0), +0x1C = 1, done, +0x08 =
  +0x04), fire vt+0x0C FUN_005A3168 (FUN_0038D730(prop, 4, 0), +0x1C = 0), tick vt+0x10 FUN_005A31E0(clock): d =
  +0x08 − clock; d ≤ −10: with no player (DAT_0061B1E0 +8 = 0) or the first player's car (FUN_00514528(0)) more
  than 20 m (3-D) from the prop's position, prepare (the door closes, the event done); else with +0x1C and d ≤ 0 fire.
  So the door opens as the car enters the circle and closes 10 s later once the car is 20 m away; the trigger, done,
  is armed again (vt+0x3C FUN_005E9130: state 1).
Both take a roll at each reset (one draw each, after the race's own positional triggers and before the timer list).
Ported (`Triggers::add_garage_door`, `GarageDoor`, `garage_destination`; the line's fire, `App::garage_line`).

**Career set-up fields** (FUN_004CD2B0, traced 2026-12-08). The career's race entry writes into the set-up block,
which FUN_004BDB00 copies to the session DAT_00619B10: the slots (car, config, upgrade) and the racer mask +0x3D4
(the record's opponents past the slot count cleared, its cop opponents FUN_004B9C10 set or cleared by the record's
+0x24 bit 0x10), +0x45 the cops (0 / 1 / several), +0x40 the slot count for autocross or a race without a record
(else 100; at most 5 in the rain, +8 = 2), +0x20 the starter (record +0x24 bit 0x08) and +0x44 the AI nitro level
(FUN_004CDB58). The copy is traced (2026-12-14): the career's race entry FUN_004C03B0 (dispatched at 0x4BFC78)
passes *DAT_00619B14 (0x4C03E8) as FUN_004CD2B0's block, and app state 5 (FUN_001A6470, at 0x1A6558 / 0x1A6630)
runs FUN_004B6CE8, which zeroes B14 +0x108 / +0x10B / +0x10C, sets +0x4C = +0x50 = 1 and player record 0's +0x26 = 1,
+0x10 / +0x14 / +0x18 = 0, then FUN_004BDB00(B10, B14) and B10 +0x54 = 0, then sets B14 +0x10B..+0x10E from
DAT_00619D71..74 again (all 1) and clears +0x13A (checked 2026-12-15, U-03). FUN_004BDB00 copies +0x00..+0x54 (with
+0x40 / +0x44 / +0x45), the eight player records +0x114 (FUN_004BD840) and the eight opponent slots +0x274 + j·0x2C
through FUN_004BEA30 (car +0x00, flag +0x04 = +0x278, config name +0x05, byte +0x28 = +0x29C), +0x3D4 and +0x3DC;
so the race's reads of B10's slots (FUN_004BE838 / FUN_004BE900 / FUN_004BE870 from FUN_003F2D28, which loads
DAT_00619B10 at 0x3F2D68) see FUN_004CD2B0's values, as the port's `Career::session` → `Args` hand-over assumes.
The session constructor FUN_004BDDE0's defaults: +0x0C / +0x10 = 4, +0x20 = 1, +0x40 = 100, +0x44 /
+0x45 = 100. Readers: +0x20 picks the race's intro (FUN_003D49D0 at 0x3D56B8: with a starter and an intro
cutscene +0x6CC the cutscene, else the pre-race camera +0x6AC; FUN_003D2CF0 also streams one more character slot
with it); +0x45 clamps `maxRoadblockOpponentCops` (FUN_003D9788; no shipped race sets it) and gates the `va_cop`
rule above; +0x40 is the autocross slot count (FUN_003F2B88); +0x0C / +0x10 the traffic and ped levels (traffic.md).
+0x44 is read by the racers' creation FUN_003D2CF0 (0x3D3028, the session pointer kept at sp+0xF0): for each
racer of the list DAT_00618B68 (+8, 0x470-byte records, the car at +0x24) with a nitro (car +4 → +0x180) its cap
+0x10 = the level, and the race setup's car reset (FUN_002DA428) fills the charges to min(cap, NitrosMax); so in
career the AI racers carry 1..3 nitros (or their own NitrosMax from the fourth limit, 100), outside career 100
(found 2026-12-08 by a scan for byte loads at +0x44 in the functions loading DAT_00619B10). Ported
(`Args::starter`, `session_cops`, `session_nitros`, `autocross_cars`, `traffic`).

**Cruise start** (traced 2026-12-14). The knowledge base's `CruiseStartData` (+0x20..+0x33: x, y, z, yaw in degrees,
the city; FUN_004C9808 resets it to 0, 0, 0, 0, 5) has two writers: the garage line's city move (FUN_003F0328,
+0x20..+0x2C only) and the player's crumb FUN_00514080. The player update FUN_00511FC0 runs the crumb in the career
(DAT_00619B00 = 2) while the car is in free driving (car vt+0x34) with every wheel on the ground (FUN_0025F918, the
wheels' +0x171, equal to car +0x18): when the controller's +0x40..+0x48 (the car instance matrix's translation from the
previous frame, FUN_00513EF0) is more than 10 m from the crumb +0xA0..+0xA8, the crumb (when +0xB0 is set) goes to
+0x20..+0x2C with the yaw +0xAC and FUN_004C7A38 puts the session's city (*DAT_00619B10) at +0x30; then the crumb is
+0x40..+0x4C and +0xB0 = 1. FUN_00513EF0's yaw: the car's z row (x +0x18, z +0x20) normalised in xz, acos of z ·
57.295776 (0 at ≥ 1, 180 at ≤ −1), 360 − that for x < 0. The player reset FUN_00513758 (every play-state start,
FUN_001A3AA8 → FUN_0051A618, and the grids FUN_003DD5F0 / FUN_003E1F88) clears the crumb and, in the career with
session race type 1 (the cruise, FUN_004C0270: B14 +0 = the city, +0x18 = 1), when +0x30 is not 5 and equals the
set-up's city (*DAT_00619B14), stores (+0x20, +0x24, +0x28) as the car's respawn (FUN_005611D8), the angles (0, +0x2C
· 0.017453292, 0), drops it (FUN_002DCFD8: ray y + 1 → y − 3, ground-aligned) and resets the car (vt+0x0C), with no
reset-point shift. The saved block is the career save's `CruiseStartData`. Ported (`cruise::crumb_step`,
`start_from`, `App::cruise_crumb`, `Args::cruise_start`; GU-148).

The native career smoke test places the Scion at two points 12.37 m apart before the Rites of Passage
finish trigger. Crossing the 10 m threshold stores the earlier point. Teleporting straight from the
previous checkpoint can leave that point hundreds of metres back. The check decodes the saved
`CruiseStartData` as four little-endian floats and a city ID, checks the requested yaw against the
one-decimal load log, and compares the settled car with the save (0.5 m horizontally and 3 degrees
after ground alignment). The native model origin is the chassis translation (`Car::pose`).
This covers ordinary race-to-cruise progression without replay.

**Signal events (kind 22, traced 2026-12-07).** The fire FUN_005A6FE8: with the event's mode (+0x00) 0 and a
controller whose +0x26 is not −1 (a group controller of 2..4 signals, as it stands before the reset) FUN_00507328,
with mode 0 on a single controller or mode 1 FUN_005072A0, other modes nothing. Both reset the controller
(FUN_005071B0: +0x10 = 1, timer −1000, green / amber +0x14 / +0x18 from +0x1C / +0x20, +0x08 = 0, +0x26 = 1 for 2..4
signals else −1, every signal green, FUN_00507D58) and store the third float as the timer +0x0C, a negative one
also setting the green time +0x14 to −1, which FUN_005073F8 treats as held. FUN_005072A0 sets +0x08 to f2 (an index),
+0x26 to 0 unless −1 (FUN_00506FE8; the update's single-approach branch runs for +0x26 < 1) and the signal at that
index green, the others red (FUN_00507950). FUN_00507328 finds signal number f2 in the group list (+0x28; the count
when absent) and sets +0x26 = 1 for positions 0..1, else 2, with the group update's green / red (FUN_00507790).
The shipped events: 2,402 with mode 0 (f2 a signal number), 13 with mode 1, 21 with −1; f3 = −1 (held) in 2,359.
The update's hold FUN_00507AF8 (a car near a drawbridge signal) is in roadgraph.md, ported.

**Controlled trains (`numControlledTrains`, kind 12, traced 2026-12-07).** FUN_003D6970 reads n records into race
+0x728 (0x1C bytes, count +0x72C; constructor FUN_003EE880: train −1, speed 20). The reader FUN_003EE8F0 takes
`PosDir` (+0x04 the position) and `Properties` (FUN_003EE9B8: +0x14 the speed), then FUN_003EEA08 claims a train of
the traffic manager's list (+0x11C, trains.md): the first whose +0x2C is clear (FUN_0022F4B8, which sets it; the
traffic reset FUN_00219D38 → FUN_0022F3A0 → FUN_00231948 (run by the session start FUN_001A3AA8, which every
play state's enter calls after a race load, before FUN_001A3E70 runs the race's vt+0x34 FUN_003DEDF8 → vt+0x9C
reset, so each parse claims with none outstanding and the reset places the trains after they went back) clears it and puts every train back at its `.train`
`Position`, direction 1, `Speed`), so record k takes train k. With a track, +0x10 = the record direction · (to − from
of the nearest track edge, FUN_0022F8F0) ≥ 0; otherwise the record's train is −1. The shipped files have 1, 2 or 4
records; Detroit has 1 train, San Diego 2, Tokyo 4, Atlanta none. Kind 12's index is the record (184 events, indices
0..3); its fire FUN_005A70F0 and its prepare FUN_005A71D0 (on the reset's chosen events) call FUN_0022F410 →
FUN_00231E48(speed, train, position, direction) with the record's speed (fire) or 0 (prepare): the train's top speed
(+0x24, follower +0x0C) = speed, FUN_00231D98 places it at the position (FUN_00233BB0, trains.md "Placement", with the
direction in follower +0x1C, speed 0, the acceleration back to its rate, running), its segments are registered
again (FUN_002138C8) and follower +0x08 / +0x0C = speed. So a prepared train waits at the record, stopped, until the
event fires, and then runs at once at the record's speed.

**Racer events (kind 16, traced 2026-12-07).** 10,263 shipped (mode 4 in 10,182, −1 in 81; indices 0..7). The
fire FUN_005A6C58 takes AI racer `index` (DAT_00618B68, 0x470 each; racer i is `Opponent` record i, FUN_003DCD98
placing racer i at record i's `PosDir`; the trigger tests FUN_005A5D80 walk the same list; FUN_005A6C40 gives none past the racer count)
and its path (+0x78), by the path's type (+0x08): a cop path (FUN_00411000, type 1) with mode 3 runs FUN_00411498,
else FUN_00411458 (state 3, forced behaviour 4); a race path (types 2 / 3: a record's path 2, the race path 0x631470
3) with mode 4 calls FUN_003FB8C0 → FUN_003FD9D8(path, 2), path +0x132 = 2 (the nitro request; FUN_003FD9D8 sets it
outside career, DAT_00619B00 ≠ 2, or with the career unlock FUN_004D4908), else forced behaviour 1 (FUN_003FC3D8(path, 1, 0): the current behaviour's leave, the route entered, FUN_0040CB40
clearing its +4; 15 shipped events, mode −1, on race paths in San Diego races); other types behaviour 0. The shipped
modes are 4 (10,182) and −1 (81, 66 of them on cops). The prepare
FUN_005A6D98 parks a cop path (FUN_004113E0: state 0, behaviour 0). The request reaches the driver through
FUN_004032A8 (driver +0x11A = max(+0x11A, +0x132), +0x132 cleared), and FUN_00417300 fires it (flag 8 →
FUN_002DABC0) on the first frame with |steer| ≤ 0.05 and throttle ≥ 0.99, else marks +0x12C = 0.33 with the position
(+0x130) on the first frame and drops it once the car is 150 m (22,500 m²) from there.

Ported (`mc3::triggers`, 2026-12-07): the parse, the reset with the roll and the picks on the shared seed, the
player's and the opponents' tests (each car's latest physics step: the position saved at the step's start, car +0x68 → +0x44, to now), the active list and the event timing;
kind 10 removes, re-places and starts the records' cars (`CityTraffic::ambient_action`); kind 22 forces the signal
controllers (`CityTraffic::force_signal`); kind 12 places the controlled trains (`CityTrains::claim` / `force`,
main.rs `train_action`); kind 16 parks / patrols the cop racers (`CopAi::trigger_park` /
`trigger_patrol`) and asks the race paths for the nitro (`OpponentCar::path_nitro`, main.rs `racer_action`; a race
path's other modes re-enter the route, behaviour 1, leaving the ram's behaviour 6; no shipped event has mode 3,
so FUN_00411498 (a cop's state 6 / 8 by its +0x1D0) is not ported). Kinds 11, 41, 48 and 53 are used by no shipped race (the
events are kinds 10, 12, 16 and 22 only) and are not ported. Kind 10's prepare with state 0 (car vt+0x88 and FUN_00223810) would be
reached only on a lap re-prepare, which needs every chosen event to be kind 16, so it never runs. The `va_cop`
rule runs only in a network session (above) and is not ported. In
atl_ordered_easy_fourfifths_race01, 151 of the 184 records are in the world after the reset (one run).

## Race props ("bangers") in `.rac`

`numBangers n` is followed by n lines of `<prop type name> x y z  dx dy dz  f1 f2  "" "" "" ""`. For example, in
`atl_autox_easy_uptown_race01.rac`: `a_prop_autox_easy_uptown_r01a_x -416.014 3.100 -664.242  1 0 0  5 0`.

The names are prop types in the race's layout pack `resources/prop/<variant>_a_prop_autox_<…>_r01.pck`. Its root
holds a u16 count / capacity at 0x84 and an array of type pointers at 0x80. Each type's mesh (type +0xB4) is local
to the placement. `ModelLoader.LoadProp` exports the types.

**Loading (FUN_003D6240, traced 2026-12-07).** The count goes to race +0x71C. The props are made only offline with
the option byte DAT_00619D70 set (initialised data, 1) and no prop set yet (FUN_003928F8 +8; FUN_00392010 then makes
one with room for the count), or in a network race of type 22. Per line: the name (64 bytes), the position, the
direction; f1, f2 and the four strings are read and dropped. The matrix is the identity turned by −atan2(dz, dx)
about y (FUN_0023F0F8 → FUN_0023F7B8: x row (cos a, 0, −sin a), y row (0, 1, 0), z row (sin a, 0, cos a)),
orthonormalised (FUN_002416B0), at the position: the x row is the horizontal direction. A `prop_autox` name first
loads the race's layout pack `$/resources/prop/<city>_<time>_<weather>_<name less its last 3 characters>`
(FUN_00393C80). FUN_00392068 → FUN_003939B0 looks the type up among the loaded ones (FUN_00392928); a missing
`prop_race` type loads its own pack `…_<name>` (FUN_00394788), any other missing name hangs (the five such names in
the shipped races, `d_prop_fwy_trailer_01x`, `s_prop_fire_01x`, `s_prop_cone_01x`, `a_prop_flashing_barrier_01x`,
`s_prop_flashing_sawhorse_01x`, are city library types). The instance's class is the type's +0x4D (FUN_00392D48's
switch: 9 / 10 the inline-matrix props, …); vt+0x34 (FUN_00387A38 → FUN_0038D4E8: the type by name, +8 = flags,
vt+0x64 FUN_0038F510 makes the light records from the type's definitions through the matrix (FUN_00259938: flags 5,
| 2 when the shared rand % 50 is 0; FUN_00259608 adds each to the light grid), vt+0x54 the matrix); vt+0x38(0)
(FUN_0038D588); then the parser calls vt+0x50 (FUN_00388318: FUN_0038D608 files it in the prop manager's cell lists
and sets the enabled bit +8 bit 7, then the level entry as an inactive object, state 2). Ported
(`mc3_assets::race::Banger`, `Game::load_bangers`): drawn from `<scene>/props/<stem>_<pack>.glb` (the tool exports
every race prop pack) and, when lit, added to the prop glows. The library-type names resolve in the variant's city
library: FUN_00392928 → FUN_00392B18 → FUN_0024A588 walks the name list at (manager +4) +8 (DAT_00617F68, the library
root), which holds the library's types; the engine places the meshes of the library's first instance of that type
(`prop::library_instance`, the city scene's `#prop<class>.<index>@` nodes) through the race matrix (in the
midnight-clear libraries the Detroit trailers are class 5, the San Diego fire class 2, its cone class 9, the
barriers and sawhorses class 10). Their light records also go into the
light grid (FUN_00259608, linked at the head of the cell; `LightGrid::add`). **Bodies.** vt+0x38 (FUN_0038D588) first calls vt+0x5C, the
level entry: the kinds 5 / 6 (most layout props, barriers, arches, ramps, trailers; vtables 0x62D4C0 / 0x62D3E0) have
FUN_00390A08 (level vt+0x84: a static object, as the library's class 19), and 9 / 10 (cones, sawhorses) FUN_00388230
(level vt+0x88(obj, 0, 0xF): inactive), which vt+0x50 FUN_00388318 then sets up as the library's are. Kinds 5 / 6's
vt+0x50 is FUN_0038D608 alone. The bodies use the type's archetype (type +0xBC, as the library's): the tool writes
`props/<pack>_physics.json` per race prop pack (`mc3de racepropphysics`, `PropPhysics.ReadPack`), and the engine makes
one body per banger (`Game::load_race_props`, `Props::from_json`; kinds 5 / 6 never activate). Their contact
effects (FUN_003911F0) do nothing on the disc: no kind 5 / 6 type has an effects object (city.md "Prop effects").

**R* logos** (`a_prop_race_rstar`, kind 13, 12 per city in the three `*_cruise_easy_cruise_race01.rac`). Class 13
(FUN_00397C10, 0x80 bytes, vtables 0x62DDE8 / 0x62DD48) numbers each logo from a running counter (+0x70, the bit).
vt+0x50 FUN_00397CB8 runs FUN_00388318 and then disables the logo (+8 bit 7 cleared, vt+0x60(1)) outside career
(DAT_00619B00 ≠ 2) or when its bit is set in the profile's city word (DAT_00619E00 +0x0C → +0xAD4 + 4 · city,
DAT_00619B10 +0). vt+0x44 FUN_003980C0 turns its matrix about y by the frame step (FUN_0023F0F8(DAT_00618E20): one
radian a second; FUN_0023E810 multiplies M · R on the row-vector rows, so the axes turn about the world y) before the
moved-prop follow. The archetype is kind 3 with mass 0.001 (activation 30 · √0.001 ≈
0.95 N·s). When the level activates it (FUN_004EAFA0 after FUN_004DE3A0 calls the sub-object's vt+0x74), its
vt+0x74 FUN_00397EC8 collects it, on every activation (a logo its sleep object put back and hit again too): FUN_004C9468 sets the bit and records `cCOL` (city, count) and `gCOL` (total;
FUN_004C9550 counts the bits), FUN_00397D58 plays the effect (FUN_001D5410) and a sound (`%s:%s` on the sound
bank, DAT_006B50C0 +0x98), and the player's HUD shows message 0x1D: `Flag_Vinyls_Unlocked` at 12 logos,
`Rockstar_Plates_Unlocked` at 24, `More_Riders_Unlocked` at 36 (cities 0–2 summed), else `splash_collected %d of
%d` (the city's count of 12); then the base FUN_00388FB0 (with no local player within 150 m it disables the logo,
city.md "Prop activation"). FUN_004C9468 sets the bit and records the statistics only when the bit was clear. Splash 29 is `splash_collectable` (FUN_00295830:
channel 0, 30 characters, the standard animation, no sound); the sound is common.txt entry 38 `kAudSfx_RockstarLogo`
(ROCKSTAR_ICON) on the sound manager's front-end voice (FUN_00207610). The archetype's +0x92 = 1 does not hold the
logo: the post-solve FUN_003889D0 hands back only classes 9..12 / 23..26 (type +0x4D). The port places them in career
when the bit is clear (`Game::load_bangers`, `Args::career_logos`), spins them (`Props::spin_logos`) and collects
them on activation (`Props::take_logos` → `kb.collect`, the sound and the splash); interims in GU-105.


## Career results (FUN_003DDBB8, traced 2026-12-08)

The race state setter FUN_003ED980's enters: 1 FUN_003EDB00, 2 FUN_003EDB50, 3 FUN_003EDD08, 4 FUN_003EDF18,
5 FUN_003EE300, 6 FUN_003EE308. State 6 (every local player done) clears +8, posts audio event 10 (FUN_001A4660)
and, with the pause manager DAT_00619958 +4 ≠ 3 (not the replay), runs FUN_003DD8A8 and then
FUN_003DDBB8(race, the player's slot +0xF5 = racer +0x5D (won) is clear): the result 0 (won) or 1. For the race types
15, 10, 11, 13 and 20 the network player's slot is then marked (+0x98 = 1) and race vt+0x8C runs.

FUN_003DDBB8(race, e), outside the replay: in career (DAT_00619B00 = 2) the career's event FUN_004BFD60(e) when
race +0x0D is clear or e > 1; then the statistics FUN_003DDC70 (career, one machine: e 0 `kWIN`, 1 `kTRS` plus
`k2ND` / `k3RD` by the place, 3 `kTRS`; then per local player `nFIN`, the race record vt+0x130 and the places'
`n2ND` / `n3RD` / `nWIN`); the first report sets the career's changed byte (+0x20) and race +0x0D. Its other
callers: the career Restart FUN_00358088 (e 3, then FUN_004BFB88 and FUN_004C00D0) and race state 10's save poll
with no network player (e 5). The confirm screen FUN_0033BAF0's pending actions call FUN_00357F08 (event 3 directly,
then the restart FUN_00357E70) and FUN_00357D68 (event 4, FUN_004BFB88, FUN_004C00D0: back to cruising); the garage
item's FUN_00353F38 sends 6 and the Change Vehicle return FUN_00363878 2 (both with the update and the leave), and
FUN_00358318 sends 5. Race state 11 runs the update and the leave once for the cruise types 1 / 3.

FUN_0033B580's questions for these choices: 0x14 `StartCruise_Warn` before race state 6, else `StartCruise`; 0x0C
`PM_AreYouSureExitToGarage_Warn` before state 6 with the pause manager outside state 7, else
`PM_AreYouSureExitToGarage`; 0x15 `PM_ShowReplayConfirm`. FUN_00353F38 first puts the root in its garage state
(FUN_004C05C8); outside career it switches the pause manager to 0x12, and FUN_00357D68 runs the arcade's roam restart.

FUN_00357F08 (case 0x15, the pause's Instant Replay with `PM_ShowReplayConfirm`): in career the event 3 through
FUN_004BFD60 alone (no statistics, race +0x0D untouched), the pause object's +0x21C cleared, then FUN_00357E70: the
pause hooks, FUN_00207CE0, race vt+0xD8(1) and the pause manager's request 0xE (state 3, the replay; X-22).

Ported (`App::race_result`, `career_leave_race`, `pause_replay`): the state-6 report with the player's won flag
(`Game::player_won`, set at the finish from the won test) in every mode, the career Restart, and the pause's Look
For Other Races (event 4) and Go to Garage (event 6) behind their questions. Live: Look For Other Races in
CareerStart's race gives the race again (the task asks for it). The score passed with the result is the race's
mediator's (opponent-ai.md "The score"). The Change Vehicle return and the
non-career branches are open (G-04).

### Race-over states 8..11 (FUN_003ECB40, traced 2026-12-08)

The race is not paused in these states or in 7 (traced 2026-12-20, GU-104): the screens' openers FUN_00345600 (3,
results), FUN_003456B0 (4, rewards) and FUN_003465D0 (5, race over) only switch the front end's screen, so
DAT_00619958 +9 stays clear, FUN_003EAFA0 goes on and the racers drive on, the players' input off since state 7's enter
(FUN_0051A700(…, 0, 1), car mode 4). State 7's update zeroes its timer each 3.1 s and calls race vt+0x100 (FUN_003F5810
→ FUN_003DE270 → FUN_00345600), which with screen 3 up calls MenuResults vt+0xE4: the list is filled anew, with
the racers finished since. Ported: `App::race_runs_behind`, `RaceClock::results_due`.

State 8 goes to 9 unless race state +0x30 is set (only ever cleared: the constructor 0x3ED278 and 0x3ECA70). State 9
enter FUN_003EE668: FUN_003DD9B8; offline with fewer than 2 players FUN_003DD5F0, race vt+0xE0 and the outro
FUN_003DF7B0; then, when the front-end manager (DAT_00617ADC +0x0C) has its MenuRewards object +0x44 (FUN_00341DA8 builds it only
in career) and FUN_0035E4C0 holds (no screen FUN_00338FF0, the pause request front end +0x21E (FUN_003458B0)
clear, not the replay, race state +0x32 set, FUN_0035E488 clear, offline), FUN_003456B0 (front-end screen 4), else
state 10 (11 online). State 10 enter FUN_003EE418 is the save point (pc-save.md); its update (+0x0C / +0x08 += dt,
FUN_003ED608) waits while the save runs (+0x14, polled with FUN_001AE720, whose result sets the front end's
+0x21A message), then with +0x26 clear calls the pause object's (front end +0x0C → +0x0C, RacePauseMenu) vt+0xD8(1)
(FUN_0033A470: the pause list +0xF0 hidden, vt+0xA8) and goes to 11; with +0x26 set it reports
FUN_003DDBB8(race, 5) offline (online: the network session's vt+0x1C(1 or 2)) and switches the pause manager to 8,
then 0x16 (the front end). State 11 enter FUN_003EE760: input off, car mode 4, the `Race Over` / `Replay Over`
message outside the session types 1 / 3. Its update for the session types 1 / 3 (`find_hook`, `follow`): with +0x26
clear the career's update and leave (FUN_004BFB88, FUN_004C00D0(…, 0)) once (+0x38), with it set the pause manager's
8 and 0x16; other types only count the clock.

**The race-over menu (state 11's enter, traced 2026-12-14; ported, `replay::menu_items`, `App::open_race_over_menu`, GU-152).** FUN_003EE760 (input off, car mode
4, +0x14 = 0), outside the pause manager's state 6: timer 0, then FUN_003465D0(front end, `Replay Over`) in the replay
(state 3) or `Race Over` for session types other than 1 / 3. FUN_003465D0 offline opens front-end screen 5
(FUN_0033A188 when the screen is 1, else FUN_00339D58), whose list FUN_0035A9C0 builds (the replay's own state-3
items are `replay::menu_items`). Outside the replay it fires audio event 9 and FUN_00207588, then offline (race flags
DAT_00617ADC +0x98, the pause object +0x21C = state 7's copy of the player's won byte +0xF5):
- in career with +0x21C or flag +6: first FUN_0035B5F8 (the current race's hookman, knowledge base FUN_004C8328 /
  FUN_004C8358 record +4 / +5, not yet beaten (FUN_004C8D78): `ContinueWithHookman` with the hookman's name,
  handler FUN_003596B8) and FUN_0035B778 (a side quest's race (+6 ≥ 0) with another open race of its class in that
  city: `ContinueWithSideQuest` with `SQ_<class>`, handler FUN_00359748), then an item with the flags' label (+0;
  `LookForOtherRaces` when either of those added one), handler FUN_003597D8; else flag +5 → `RestartRace`
  (FUN_00358088; in network mode 2 without DAT_00614921 flag +5 is cleared first);
- flag +7 → `RestartTournament` (FUN_0033B480(7)); outside that career branch, outside career and the editor
  `NextRace` (FUN_00358418(1)); flag +0x0D outside the editor → `InstantReplay` (FUN_00357E70); in career with
  +0x21C clear and flag +4 → `StartCruise` (FUN_0033B480(0x14));
- `CM_Options` (FUN_00339D58(7)); in career flag +0x0B → `SD_Garage` (FUN_0033B480(0x0C)), else flag +5 →
  `CM_ChangeVehicle` (FUN_00339D58(0x0B)); an editor session's `GE_EXIT_TO_RE`; flag +0x0C outside the editor →
  `GE_EXIT_TO_MC3FE` (FUN_0033B480(0x16)).
FUN_003597D8 (the label item, so a tournament's `ContinueTournament`): the pause hooks (DAT_00619318 vt+0x10), the list
hidden (vt+0xA8), FUN_003DFFF8 (empty, `Racers at end of race (DoMoveToNextRace)`), the career's update FUN_004BFB88
and leave FUN_004C00D0(root, 0): no career event, so the flow task's step (FUN_004A87E8) picks the next race.
FUN_003596B8 / FUN_00359748 (the hookman's / side quest's items) first put the root in state 4 (FUN_004C0930) with
the uid (FUN_004C0960) of the last run race's hookman's open race, else its put-aside one (FUN_004C09F8, which spins
forever with neither), or of the first open, then put-aside, race of its side-quest class in its city (FUN_004C0AE0,
0 none). The port checks for a matching offer before showing Continue. Both actions reopen a deferred
record before setting the root uid because race setup resolves open records. A missing offer at selection
returns to cruise instead of reusing the previous race. FUN_0035B5F8 / FUN_0035B778 test only with no task in flow control (FUN_004D3328: task manager +0x74 = −1)
and the last run race's history record; the hookman item's text is `ContinueWithHookman` with the hookman's name
(the city record's +0x2C list), the side quest's `ContinueWithSideQuest` with `SQ_<class>`. The flags' label +0 is
the constructor FUN_0037DF28's `ContinueTokyoChallenge` in Tokyo (session +0 = 3), else `ContinueCareer`, unless a
tournament set it. The activation FUN_0035A6A0 heads the list `RaceOverScreen` (`Replay` in the replay) and
MenuRaceOver's events (FUN_003802C0) drop triangle and select on screen 5. Start: frontend.md "Start and triangle". `RestartTournament` (FUN_0033B480(7)) asks
FUN_0033B580's default question (`PM_AreYouSure_Warn` before race state 6 outside the pause manager's state 7, else
`PM_AreYouSure`); its yes (FUN_0033BAF0 case 7, as 6) is MenuPause's restart FUN_00358088.

Race state +0x26 is cleared by state 4's enter and set by Go to Menus in career (FUN_0033BF48, offline): it sends the
career event 5 and leaves (FUN_004C00D0(…, 1)), clears session +0x18 and resets the session's race name
(FUN_004BE760 to the city list's first), sets +0x26 and race state 10, and DAT_00617984 = 2, so the front end enters
at MenuCareer (screen 0x1C; the career or Tokyo heading by DAT_00617AEC). Online, or with DAT_00617AD0, the other
branches set 10 / +0x26 with DAT_00617984 = 4.

**The race pay (FUN_003DD8A8, state 6's enter, traced 2026-12-08; ported, `Career::pay_race`).** Once (race +0x0E),
in career, outside the replay: FUN_003DBD20 ranks the racers (+0x10 places), then FUN_004CED58(rewards, vehicles −
players + 1, the player's place racer +0xA8): with a current race (FUN_004C7D28) whose `PrizeMoney` +0x28 is not
negative the prize for the place (FUN_004CE920, truncated) goes to the rewards object +0xAC (non-zero sets the career's
changed byte +0x20), and the place to +0x15C; FUN_004CEE10 writes the rewards screen's title +0xB0 (progress.md
"Prize money"); the money +0xAC0 += the prize and `k$CE` records it (mode 0). The race set-up's FUN_004CECD0 clears
+0xAC, +0x15C (−1) and the found list.

Race state +0x32 is set at the race state's construction and FUN_003ED278 when DAT_00619B00 = 2 (career), so
FUN_0035E4C0 can only hold in career, and FUN_0035E488 (session race type 0..3 or 16) rules it out for the types
that reach state 9 on their own (state 7 → 8 for 1, 3, 16).

**The finishing grid (FUN_003DD5F0, state 9).** With the race's `FinishingGrid` (FUN_003D9220: race +0x714 the
count n from the header, +0x718 n entries of 0x30 bytes: row 0 = d × up, row 1 = up (0, 1, 0), row 2 = d =
−direction, row 3 = the position, for each `RacerData x y z dx dy dz`; FUN_003E03C8(i) = entry i), for each vehicle i
< min(n, vehicle count DAT_0070E584 +0x28) with a controller (+0x14) whose car's special-mode bit 0 (+0x15C) is
clear: the vehicle's reset point +0x20..+0x2C is set to the entry's position and the "zxy" yaw (FUN_0023FB18:
atan2(m[6], m[8]) = atan2(−dx, −dz)), the controller's +0x34 = 1, vt+0x24(1) resets it there (AI racers
FUN_00402F08 → FUN_0051B790: FUN_0051B718 stores the point as the car's respawn +0x80 / +0x8C, FUN_002DCFD8 drops
it onto the ground (ray y + 1 → y − 3, mask 0x800, ground-aligned), the controller's reset moves the car; then the
driver state is cleared), with the nitro charges (car +0x180 +0x12) kept across the reset and the held powerup
given back (FUN_002DB538(+0x44, its saved +0x3C, 0, 0)): FUN_0051B790 runs the owner's reset (vtable 0x6276A0 +0xC,
FUN_002C2FF0), whose FUN_002DADB8 → FUN_002DADE8 ends the running effect and any seeking shot and empties the holder, so the
give succeeds and shows a local player's pickup notice (FUN_002DBE58) again (corrected 2026-12-22; the note of 2026-12-08
called it a no-op); the reset point is put back, car +8 +0x13C = 1, and the car goes
to special mode 4 (FUN_002DD890) unless already. Then 60 times: the world step FUN_004F2630(DAT_0070E518) and each
car's FUN_002C3338 (vehicle-physics.md "Per-frame order"). The skip bit +0x15C bit 0 is the start-line mode.
Ported (`Race::finish_spot`, `Game::place_on_finishing_grid`): the placement with the charges kept and the 60-step
settle, and the finish mode (the car reset FUN_002DC140 clears +0x15C and +0x17C; FUN_002DD890(car, 4) sets +0x17C =
−1 when the steering input +0x6C < 0, else 1); the powerup is GU-98. The outro FUN_003DF7B0 (race +0x70C, the `FinishingCutScene`
picked for the racer count) plays nothing in the shipped data: no `*_eor_*` cutscene has a `cast.ian`, the only
path path FUN_0026CC48 loads (cutscenes.md). With the cutscene manager (below) and an entry picked its resets still run: the traffic is
cleared (FUN_0021DC60: every car in use despawned, the spawner walk FUN_00219658 back to cursor and pass 0, the
areas' pools re-picked by FUN_002195D8) and FUN_00402170 resets cops whose record +9 is clear (`NonCompetitorAI`)
with FUN_004111B0(…, 0), state 1; also the props (FUN_003920C8), FUN_0038D330 and the peds. Traced 2026-12-14: the
props' reset FUN_003920C8 (also from the play start 0x1A3C78 and the finishing camera FUN_003DF2B8) sets the library
DAT_00617F68's +0x90 = 22500 and +0x8C = the square of DAT_0065BDB0[min(local players, 4) − 1], runs vt+0x50 on the
race props' list (+8, FUN_00393DF0, forward; corrected 2026-12-21, it had read "library list") and then on the city
library's 0x1D type lists (+4, FUN_00392C88: class 28 down to 0, each list from its last element; it then resets the
16-entry part pool FUN_00394010) and clears +0x0C..+0x8B. vt+0x50 FUN_00388318 files the prop again (FUN_0038D608:
the cells, +8 bit 7 set), builds its placement from the packed instance (FUN_00388480: x +0x64, y = +0x62 · 0.01 − 200,
z +0x68, the angles of +0x6C) and sets it (vt+0x54), puts it back in the level inactive (state 2; an active record
1 / 5 removed first), frees its made parts (FUN_0038B7F0) and sets +0x2F = 0; the logo's FUN_00397CB8 then disables
a collected logo again; class 9's (the breakable window's) vtable 0x62CB88 has this vt+0x50 too, so a shattered
window draws whole again (its draw FUN_001C4E70 reads the prop's +0x2F; `Windows::reset`). FUN_0038D330 clears
DAT_006237B0's +0x3C (0x2000 bytes) and +0x2C (16 bytes): the prop manager's four views' collection lists (512
pointers each) and their counts, which FUN_0038CE88 (in the last collection?) and FUN_0038CEF0 (the collected props'
walk) read (glow.md; `PropGlows::clear_collected`). The racers'
hand-over FUN_003DF6D8(race, 0), run only with the cutscene manager (FUN_0026CC38 = DAT_00615BC8, present whether or
not the scene loaded), sets every local player's camera +0x1C to the manager's camera (+4) and cuts to it
(FUN_005188F0 → FUN_0031F088; car model +0x13C = 1 unless +0x48); FUN_003DF6D8(race, 1) (from FUN_003DF450) does the
same through +0x18 (FUN_005188A8). It runs after race vt+0xE0 (FUN_003EE668). Ported (`Game::race_outro`, `CityTraffic::clear`,
`CopAi::reset_idle`, `Props::reset_all`, `PropGlows::clear_collected` and `Peds::reset` (peds.md "The race-end
reset") from the outro and the finishing camera; the hand-over `Game::outro_hand_over`). The hand-over's camera
(traced 2026-12-14): the manager (FUN_0026CB98, made by the `.rac` parser at 0x3D56FC when the session has a starter
(+0x20) and the race an intro (+0x6CC), offline, and freed with the race at 0x3D2C78) builds it with FUN_0026D0D0 →
FUN_0031EC58: rows +0x10..+0x3C identity with the position 0, `BlendTime` +0x80 1.2, `BlendGoal` +0x84 1, `CameraFOV` +0x88 65, `CameraNear` +0x8C 0.5, `CameraFar`
+0x90 600; vtable 0x625568 has the root's slots with stubs at +0x2C / +0x30 (FUN_005BBDB8). The only writer of its
rows and FOV is the scene camera callback FUN_0026C550, which acts while the manager is active (+0x18); the outro's
FUN_0026D0B8 clears +0x18 / +0x19 / +0x1A and FUN_0026CFE8 sets +0x18 only after a load with the ok byte, so without
`cast.ian` the camera keeps the constructor's (or the `racestart_13l_puffy` intro's last frame, the same manager).
FUN_003DF6D8 first runs FUN_0026CEA8 (+0x1A / +0x1C cleared, the scene's FUN_00312158: the actors reset, the events
undone and their start run, time 0). The intro's FUN_003DF4D8 does the same through +0x18, but the intro state then
sees FUN_003DF5A8 = 0 (manager inactive) and goes on to the pre-race camera.

**Which camera shows after the hand-over (traced 2026-12-20, GU-149).** The whole outro FUN_003DF7B0 needs the manager
(0x3DF7C8), which exists only for a starter's race with an intro; with an outro picked too the race builds no finishing
camera (0x3D5704), so the two never meet: without a manager the finishing camera runs the same resets. State 9 is
entered from the state object's update FUN_003ECB40 (vt+0x10, App_UpdateInput), before the players' update
FUN_0051A100 of the same frame, whose FUN_00511FC0 → FUN_00515C80 → FUN_00517808 decides:
- state ≥ 9 with player camera +0x20 (the finishing camera): a cut to it every frame, so it stays the view;
- state 10 / 11 without one: view 12 (Over) unless +0x2A0 is 12 already, a cut to the cinematic camera. The results'
  Accept sets state 8 from a pad event (FUN_00346920, after the players' update), so state 8 is over before the
  players see it and +0x2A0 is still 11: the cut happens before anything is drawn from the manager's camera;
- state 9 itself (held only while the career's rewards screen is up): neither branch; only the racing triggers
  (views 0..9) could cut away, so the manager's camera stays the view: the world origin, looking along −z, FOV 65 (or the
  `racestart_13l_puffy` intro's last frame). FUN_003456B0, the screen's activation FUN_0035E568 and the state's
  update (FUN_003ED608 → FUN_003DF270 / FUN_003DF5A8) do not touch the view.
So the first career race (`sd_drag_easy_firstrace_race01`) shows the city's origin at ground level, half under the
ground, behind its Rewards page. It looks like an oversight (the scenes it was made for lack their `cast.ian`), and it
is what the executable does; not compared with the running PS2 game (no pad input through PINE). Ported
(`Game::camera_matrices`); the racing triggers in this state are not (they need speed, the player's input, an air
ride left on or clear air under a car just placed on the finishing grid).

**The career's post-race rewards (FUN_003DD9B8).** The race set-up FUN_003DEAB8 (outside the replay) clears race
+0x0D..+0x0F and calls FUN_004CECD0 on the prize object (root +0x14): FUN_004D7860 refreshes its reward states
+0x6C (every unique (type, id) of the unlocking rules, `IsUnlocked(type, id, 1)`), FUN_004D77F0 copies them to
+0x70, and the found count +0xA8, +0xAC, +0x15C (−1) and the ten paid flags +0x9C.. are cleared. State 9's
FUN_003DD9B8 (once, +0x0F; career, not the replay) runs FUN_004CF118: FUN_004CF148 refreshes +0x6C and walks the
entries that differ from +0x70 (FUN_004D7900) and are now on (FUN_004D7980); those of type 0 (generic) name an
`IndividualRewards` item through the generic name (FUN_004D56A8, a lower_bound over the items sorted by unlocking id
+0x30 and FUN_00432EC8's equality), at most ten (an eleventh loops forever) into +0x74. Per item by its subtype
(+0x14): 1 (vehicle) FUN_0032EDE8(`ConfigFile`, `CashValue`, 0) adds the car (customisation.md; the paid flag +0x9C
+ i = not added) and `k$CE` is recorded (mode 0, the cash value); 2 parts, 3 paint, 4 performance mark the speech
event: 0x2F with a performance reward, else 0x30 with parts, else 0x31 with paint, else 0x32 (also with none).

Ported (`App::race_over_states`, `go_to_menus`, `career_menus`, `race_state_9`, `race_rewards`,
`Career::snapshot_rewards` / `new_rewards`, `career::RewardItem`): states 8 → 9 → 10 → 11, state 9's rewards, state
11's career update and leave, and the career's Go to Menus (live: CareerStart's race → save, result 5,
MenuCareer), FUN_003DD5F0 (the finishing grid, below). The finishing camera (traced 2026-12-14): the race start
FUN_003D49D0 (0x3D585C) builds a second camera player at race +0x738 (count +0x73C) from the `FinishingCameraNode`
entry for the racer count (+0x6D4, its direction negated), unless the session has a starter (+0x20) and the race
picked both an intro (+0x6CC) and an outro (+0x70C); vt+0xE0 FUN_003DF2B8 (state 9) with one: FUN_003DF3C0 attaches
it to every local player's camera (FUN_00518878), FUN_003F0ED0 starts it, and the outro's resets run (props
FUN_003920C8, FUN_0038D330, traffic FUN_0021DC60, peds FUN_0045E7C8, cops FUN_00402170); states 9, 10 and 11 (11 not
for the session types 1 / 3) run FUN_003ED608: vt+0xDC FUN_003DF270 advances it (FUN_003F17A8) and, once it is done
or absent, the outro's update FUN_003DF8E8. Ported 2026-12-14 (`Game::finish_cam` / `finishing_camera`, the
pre-race camera's player; checked on `atl_blitz_easy_thereandback_race01`: `EOR_04_8` for 8 racers). Races with a
`FinishingCutScene` reach state 9 through the results screen's Accept. Not ported: front-end screen 4 (unreachable for
the types that get here). The speech events, the front end's vt+0xD8 and the save are (`race_rewards`, `race_over_states`). The rewards are
not seen live (no follow race reachable from the test profile).

### Race-end statistics (FUN_003DDC70, traced 2026-12-08)

FUN_003DDC70(race, e) returns in the replay or when race +0x0D is set (so only the first report records). In career
(DAT_00619B00 = 2) with race type ≠ 1 (race +0x10): e 0 counts `kWIN`; e 1 `k2ND` / `k3RD` by the player slot's
place (racer +0x10), then `kTRS`; e 3 `kTRS` (FUN_004BEEF0: Int 1, Add, sId 0). Then for each player slot of
DAT_0061B1E0 (+0x28 slots) that is local (FUN_00513718: always offline): the network-only `nFIN` / vt+0x130 /
`n2ND` / `n3RD` / `nWIN` / `o:TI`; a slot whose won flag (+0x5D) is set, outside race type 1 and the race editor
(session +0x48), counts `vWIN` (sId the car's vehicle index, car +0x4C → +4) and `gWIN`; with the race id (+0x12B4)
≥ 0, outside the editor, a type with times (FUN_004B9E98: 4..9, 19, 21, 22) and the slot finished (+0x00): `r:TI`
(Min, sId the race id) = the time (autocross 21: the best lap +0x24, else the finish time +0x0C), and when the
distance (autocross: the best lap's trip distance +0x28, else the trip meter's) is over 0.01, `rASP` (Max) =
distance · 3600 / time; then FUN_00514358 flushes the slot's trip meter. Last, the career's changed byte (+0x20) is set.

The race id (set at 0x3D5614): FUN_004BE668(session) gives the race's `.loc` index (−1 in a race-editor session);
when ≥ 0 and the city < 4, −1 if the type checks laps (FUN_004B9ED0: 7, 8, 9, 19, 21, 22) and the `.loc` entry's laps
(+0x10) differ from the race's (+0x664), else (city << 12) | index (FUN_001A8588; the stats screen's `race_of`).

The trip meter (class 0x635F88, 0x30 bytes): FUN_0050C910 creates one for a player's car (car +0x2C); the car update
FUN_002C35F8 ticks it (FUN_0059F9E0): +0x0C = |body velocity (+0x40..+0x48)| × 2.237 (mph), +0x14 += +0x0C · dt /
3600 (miles), +0x24 = the top speed, plus the 0–60 / 0–120 timers (+0x18 / +0x1C, thresholds +0x28 = 60 / +0x2C =
120) and a timer +0x20 while car +0x74 > 0 (none read by the port). The lap handler FUN_003F3608 keeps the trip
distance at each lap start (racer +0x1C, init 0) and a new best lap's distance (+0x28 = trip − +0x1C, init −1).
FUN_00514358 (a local player, car +0x5E clear) adds the distance to `ckDS` (sId the session's city), `vDST` (sId the
vehicle), `gkDS` and `nkDS`, a top speed over 10 to `gvTS` (Max), the play time DAT_00614438 / 3600 to `ghTP` (then
cleared), and clears the meter (FUN_0059F9B8: +0x08..+0x24). Besides the race end it runs from the player reset
FUN_00513758 (vtable slot, no static caller) and the player's teardown FUN_00511588.

Ported (`racestats`, `Game::race_stats` / `flush_trips`): the counts, the wins, the time records and the trip
meter (the player's and the other local players'), flushed at the race end and when the next world replaces the
game; the race id from the race's `.loc` entry (live: Atlanta's `atl_circuit_easy_bucktown_race01` is 0x100B); each
local player's won flag as its finish set it. The player reset's flush has no port caller.

### GU-152 first career win and reload

Run `python tools/career_smoke.py` after a release build with the PAL
assets and movies exported. It runs hidden and muted, using a temporary
save and settings file. It buys the Scion, then visits the ten ordered
checkpoints via the control channel. This covers progression, not driving
physics or AI route completion. First place in Rites of Passage led to
Results, Rewards and Race Over. Continue Career played Tutorial/Tnavsys,
then entered San Diego cruise with rivals. The test skips the movies.
On reload the Career menu offered Continue Career and Garage. Verify
both balances against the actual prize (FUN_004CE6F8, progress.md).
Observed $500 and $700 awards on separate runs with $6,000 after purchase.
Hookman, side quest and tournament choices remain separate checks.

## Driving the game over PINE (2026-12-22)

PINE has no controller command, but the game's pad reader can be made to take its buttons from memory. Per pad
(0x6BB400 + 0x1C0 · pad: state +0x174, 4 = connected; button word +0x17C, previous +0x188) the reader builds the word from
the libpad bytes at 0x238728..0x238744 and stores it at 0x238750. Writing `lw v0, 0x1BC(s0)` (0x8E0201BC) over the
`andi` at 0x238744 (0x3042FFFF) makes it the word at +0x1BC (0x6BB5BC for pad 0, otherwise unused there). Bits: L2 1, R2 2, L1 4,
R1 8, triangle 0x10, circle 0x20, cross 0x40, square 0x80, select 0x100, L3 0x200, R3 0x400, start 0x800, up 0x1000,
right 0x2000, down 0x4000, left 0x8000. PCSX2 picks the code write up at once. Press edges come from the previous word, so a
press lasts at least a frame (0.12 s used) with a gap after it. The left stick: `lbu v0, 0x1BE(s0)` (0x920201BE) at 0x238428 (X) and
`lbu v0, 0x1BF(s0)` (0x920201BF) at 0x23843C (Y) take its bytes from the same word's upper half (127 centre); the button read is then
`lhu` (0x960201BC). A save state taken afterwards
keeps the patch. Observed driving the pause menu, the arcade menus into a race, and L3 / cross in the race.

**Any race on demand** (2026-12-22): from a San Diego race's pause menu, press Next Race while writing the race's `.loc`
name over +0x68 of the three set-ups (the pointers at DAT_00619B10 / B14 / B18). Another city needs the pending set-up's +0 changed as the load
starts, not before (the menu writes it): a stub that stores the city index into *(DAT_00619B14) and jumps on to
FUN_0052A2B0, written at 0x81000 (unused memory; not into the loader's space at 0x1004C0) and called in place of the
`jal 0x52A2B0` at 0x1A67CC in the race load FUN_001A6798. Who has finished: race = *(DAT_00618AE0 + 4), records *(race +
0x5B8) + 0x60 · racer, byte +0; the clock is *(DAT_00619DB8) + 0xC.

# Instant Replay (X-22 / K-05, traced 2026-12-13)

Decompiles: ghidra/out/rpl.c .. rpl6.c (not in git). Static reading only, nothing run in PCSX2.

## 0. Summary

The replay is **not a pose recording**. It is a deterministic re-simulation: during the race the game logs every
input that feeds the simulation (frame step, time-warp, each human player's quantised controls, plus a position
check every 30 frames) into a 128 KiB byte stream; state 3 reloads the race with the recorded seed and feeds the
same bytes back in place of the pads. There is no interpolation, no rewind and no seek. Time control is pause
(X), frame advance (Circle) and restart; a "FastForward" request (5) exists but nothing posts it.

## 1. Objects

**Replay object** R = DAT_00614514, 0x40 bytes, vtable 0x623DD0. Ctor FUN_001BAD78, made by FUN_001BAE50
(race load FUN_001A9C38 at 0x1AA270), freed by FUN_001BAE88 (vt+8 = FUN_001BADF0).
- +0x04..+0x0B: one byte per car slot (8): the car controller's vt+0x10 value saved at playback start, given back
  through vt+0x0C at the end (FUN_001BB0B8 / FUN_001BAEC8). Playback sets each to 0 (input owner off, (inference)).
- +0x0C: the recorder S (below), 0x2C bytes.
- +0x38: replay ended (set by FUN_001BAEC8, cleared by FUN_001BB0B8).
- +0x39: give the buffer back on the next App_PostDraw (set by FUN_001BB1B0 at front-end enter FUN_001A5B08).
- +0x3C: font `smallspace` (FUN_002BB830(0x63B933)).

**Recorder** S = R+0x0C, vtable 0x623EE8, ctor FUN_001BEBB0:
- +0x04 byte: show the replay help text (ctor 1; set 1 at playback start; Square toggles, FUN_001BF1F0).
- +0x08: the recorded simulation seed.
- +0x10: frame counter for the position check (0..29).
- +0x14 byte: desync detected.
- +0x18: stream handle (8 bytes: {&S+0x20, cursor}).
- +0x1C / +0x20: buffer base = app DAT_00614430 +0x24; +0x24 capacity = 0x20000 (FUN_001A3EC8); +0x28 length.
- Globals: DAT_00614540 = replay paused, DAT_00614541 = frame-advance pending.

**Buffer.** FUN_001A3ED8(app, 0) (record start) calls FUN_00245970, which frees the streamer FUN_002458xx's chunk
buffers; FUN_001A3ED8(app, 1) (FUN_001BF068, front end) gives the same 0x20000 bytes back to it as
min(8, 0x20000/0x8000) = 4 chunks of 0x8000 (FUN_00245850). Which streamer this is (CD / music) is unverified.
Memory stream: write FUN_00436088 / FUN_00436128 (fails, returns -1, when len + n > cap, so bytes past
128 KiB are silently dropped), read FUN_00436018 / FUN_004360F8 (-1 past the end), tell FUN_00436198,
length FUN_00436178, cap FUN_00436188, rewind FUN_00436160, "not at cap" FUN_004361B0.

## 2. Recording

Start: app state 2 enter FUN_001A5700 → FUN_001BB188 → FUN_001BED30:
FUN_001A3ED8(app,0); length = 0; FUN_0042FCF8(1, 0x0F, or 0x1F when session +0x50 == 2); FUN_00430398(handle)
writes the magic `RPY1` (mode 1; mode 0 would be `RPY0`), clears the 32-byte packet DAT_007154D8; then
DAT_006D5550 = rand-step(DAT_006D5550) & 0x7FFF, stored at S+8.

Byte stream core (FUN_0042FEA8 write, FUN_0042FDB8 read, DAT_0070E51C = handle, DAT_0070E520 = 1 playing back):
- A frame packet of DAT_00618DF8 bytes (15 one player / 31 two players) at DAT_007154D8; DAT_00618DE0 = cursor.
- Mode 1 (used): a write stores the byte and sets bit i of the change mask DAT_00618E00 when it differs from the
  previous frame's byte i. Bytes past the packet size go raw to the stream.
- End of packet (FUN_004300B0): if the mask equals the previous mask (DAT_00618E04) the frame is a repeat: the
  count byte at DAT_00618E10[DAT_00618E18] (+1) is bumped (inserted with a memmove the first time, and the
  mask's top bit 0x80 set in its first byte); else the mask is written big-endian, 1..4 bytes
  (bytes written for size > 0x1E, > 0x16, > 0x0E, always), with DAT_00618E18 = (size+1)/8 mask bytes.
  Then the changed bytes, in index order.
- Read (FUN_004305D0 at frame start): when the repeat counter DAT_00618E08 < 1 read the mask; if bit `size` is set
  read the repeat count byte; then read the changed bytes into the packet. Reads past the packet come raw.
- Frame end FUN_004308B8: recording flushes and counts frames (DAT_00618DE8, only while the buffer is not at
  capacity); playback counts DAT_00618DEC and returns 0 (stream closed) when it reaches DAT_00618DE8.

What one frame writes, in order (each u32 big-endian through FUN_00430350, u16 FUN_00430318):
1. App_UpdateWorld 0x1A3780: u16 time warp clamp01(DAT_00614434)·65535 → DAT_00618E50 = u16/65535.
2. Frame step FUN_00433440: with DAT_00618E4C and DAT_00618E4D set, u16 clamp01(step)·65535; with E4C set and E4D
   clear a u32 float; with E4C clear a u32 of step × warp. (Which flags are live on PS2: see overview.md.)
3. Each human car's controls FUN_0050F2C8 (skipped online, FUN_004B7218): u8 C+0x0C (throttle), u8 C+0x10
   (brake), u8 C+0x14 (handbrake) as (int)(v·255); s8 C+0x18 (steer) (int)(v·127); u8 C+0x54 (gear flags);
   u32 C+0x28 (flags); s8 C+0x20, s8 C+0x24 (·127) = 11 bytes. The car gets the quantised values back, so live
   play drives on the same numbers as the replay. FUN_0059ECF8 is the same writer for another controller class
   (it also passes +0x2C low byte to FUN_002674F0) (class unverified).
   Reader: FUN_0050F098 (same order, applies to car +0x6C..+0x7C and calls FUN_002DDB10 / FUN_00267128 etc.).
4. Every 30th frame (S+0x10 > 0x1D) FUN_001BEE80 writes the player car's position (car +0x68 → +0x0C →
   +0x84/+0x88/+0x8C, 3 × u32 floats) for player FUN_004B7248 (session +0x3D8 when +0x108 is set, else 0).
1 player: 2 + 2 + 11 = 15 bytes = the packet size; the 12-byte check goes raw.

Per-frame hooks: App_UpdateInput 0x1A28A8 → FUN_001BAFA8 (state ≠ 6): FUN_001BEE40 (frame start read) and the
replay pad controls FUN_001BF200; App_PostDraw 0x1A2938 (states 2/3) → FUN_001BB040 → FUN_001BEE80 (frame end).

Capacity: 0x20000 bytes. When full, writes fail and are dropped; recording continues silently; the frame
counter stops (FUN_004361B0 = 0 at exactly cap). So a long race replays only its first part (inference: the end is
then hit by the frame count). Bytes per frame are small (often 1-3 for an unchanged repeat frame).

Replay availability: race flags +0x09 / +0x0D (frontend.md "View Replay"); tuning in the pause clears +0x0D
(`PM_NoReplayUntilRestart`).

## 3. Playback (app state 3)

Entry: Instant Replay yes FUN_00357E70 (or Restart Replay FUN_00357FF8): close the menu, race vt+0xD8(1),
career: event 3 `Racers before start of replay`, request 0xE → FUN_001A7868 → vt+0x20(3) → FUN_001A5918:
+9 = +8 = 0, FUN_001A6798(app, 0) (reload the race world, keeping assets), +4 = 3, FUN_00343F88,
FUN_001BB0B8: S seed → DAT_006D5550; if not paused request 2; FUN_00430470 opens the stream for reading (checks
`RPY1`), DAT_0070E520 = 1; per car save controller byte and set it 0. Then FUN_001A3AA8(app, 1) (session start for
the replay), music restart (DAT_00619B10 +0x48 clear), state-3 loop = state 2 plus a frame-rate limit.

During playback each recorded read replaces the live value (pads ignored by the car writers since FUN_0042FEA8
only writes when not playing; the readers return stream bytes). No interpolation: one recorded frame = one
simulated frame, same step.

Desync: every 30 frames FUN_001BEE80 compares the replayed car position with the recorded floats; any
difference sets S+0x14 and pauses (FUN_001BF170(0,0)); the next frame FUN_001BEE40 returns false and
FUN_001BAFA8 ends the replay (FUN_001BAEC8).

Controls (FUN_001BF200; only while playing, pad state > 3, not desynced, not ended (R+0x38), per local pad
0x6BB400 + n·0x1C0, press edge of +0x17C against +0x188):
- 0x20 Circle `REPLAY_Circle` "Frame Advance": FUN_001BF0A0: DAT_00614541 = 1, FUN_00207C70(audio), if paused
  FUN_001BF170(1,0) (resume one frame); FUN_001BEE80 re-pauses (FUN_001BF128) at the frame end.
- 0x40 Cross `REPLAY_X` "Start/Stop Replay": FUN_001BF0E8 toggles pause (FUN_001BF128 → request 1 /
  FUN_001BF170(0,0) → request 2), only when front end +0x44 bit 0 is clear (no menu).
- 0x80 Square `REPLAY_RemoveText` "Toggle Text": FUN_001BF1F0 toggles S+4.
- 0x10 Triangle `REPLAY_Triangle` "Change Camera": read by the director, FUN_0051D7D8 (below).
- Start opens the `Replay` pause menu (FUN_003EA310 near 0x3EA77C: FUN_003465D0(fe, "Replay") + FUN_001BF128).
HUD: FUN_001BB1E0 (Game_Loop 0x1A2D34) draws the four strings stacked with font R+0x3C when S+4 is set, pad
state > 3, the player HUD's splash 0x18 is not showing and front end +0xD8 == 1. The normal HUD draws no elements
in state 3 (FUN_002721E8), splashes channel 2 only (hud.md). Race finish events are not reported in state 3
(FUN_003F4D10 returns early; race.md).

Pause (requests 1 / 2): FUN_001A73D0 pauses cars (controller vt+0x30(1)), cameras (FUN_00516980), audio vt+0x0C,
app +9 = 1; FUN_001A74C8 undoes it. App_UpdateWorld skips the step/warp reads while +9 is set, so a paused replay
consumes no stream bytes.

Fast forward: request 5 `FastForward` (name table 0x619988 + 4·code) sets app +10 in state 3 only (FUN_001A76A0),
an extra update pass per frame; no code posts it (overview.md). Request names: 0xE `StartReplay`, 0xF
`EndReplay`.

End of the replay, three ways, all FUN_001BAEC8 (R+0x38 = 1, FUN_003465D0(fe, "EndReplay") opens the menu,
request 0xF (→ request 1, pause), car controller bytes restored):
- the race reaches race state 6 and 3.1 s pass (FUN_003ECB40 case 6, state 3, not paused);
- the stream is exhausted (FUN_004308B8 → 0, from FUN_001BEE80 / FUN_001BB040);
- desync (above).
Replay menu (FUN_0035A9C0, heading `Replay` FUN_00346FD8(0x656B3C)): `ContinueReplay` (only while not ended;
FUN_00357F68: resume to the saved pause state, close menu) or, when ended, the label `EndReplay`; then
`RestartReplay` (FUN_00357FF8: request 0xE again); then the common items from `CM_Options` on (the state-3 guards
drop Garage / tuning). Handler table: {handler, name} at 0x656B70.. (0x357F68 ContinueReplay, 0x357FF8
RestartReplay, 0x358088 RestartRace, 0x358418 NextRace, 0x3597D8 LookForOtherRaces, 0x33B480 RestartTournament,
0x357E70 InstantReplay). The menu update FUN_0035A8F8 auto-restarts an ended replay after 20 s idle
(+0x140 > 20.0 → FUN_00357FF8): the replay loops. Leaving: Restart Race FUN_00358088 (request 6 → state 2) or the
front end; front-end enter FUN_001A5B08 → FUN_001BB1B0 → next App_PostDraw FUN_001BF068 returns the buffer
(the recording is then gone).

## 4. Camera director in the replay (player +0x44, selector +0xFC)

FUN_00516730 (player camera update) → FUN_0051BD30: state 3 → FUN_0051BF28 → FUN_0051D5E8 → FUN_0051D608(dt, sel);
else FUN_0051D2F8 + FUN_0051BDC0. Pause hook FUN_0051BD88 → FUN_0051D708 in state 3 (not decompiled).

Selector (FUN_0051D070, 0x200 bytes, vtable 0x634CF8), fields:
- +0x04 orbit allowed this replay (0/1), +0x08 orbits done, +0x0C player index, +0x10 shots taken, +0x14 road
  node near the car (FUN_005053A0, radius 5.0), +0x18 finish shot active, +0x19 finish recorded, +0x1A orbit
  active, +0x1B paused by director, +0x1C car flag FUN_00263588, +0x28 = 1 Triangle pressed this frame,
  +0x2C player, +0x30 the shot camera (FUN_00508EA0, 0x150 bytes), +0x40.. shot description (copied into the
  camera by FUN_00509160; +0xA8 = camera mode, +0x8C, +0xAC), +0x130 timing block (FUN_0051ED10):
  +0x130 1600.0, +0x134 9.0 (min dist², 3 m), +0x138 min shot time, +0x13C max shot time, +0x140 2.5, +0x144 2.0,
  +0x148 0.3 (max occluded time), +0x14C occluded time, +0x150 shot time (advances only when car speed +0xB0 >
  1.38 and dt > 0), +0x154 visible, +0x158 60.0, +0x15C 200.0, +0x160 3, +0x164 preset cursor 0..7,
  +0x168 orbit direction; +0x170 finish gate record, +0x174 finish time, +0x180..+0x1AC car matrix snapshots,
  +0x1E0 shot deck.
- DAT_0061B1E8 orbit cooldown (s, decremented by player 0's selector), DAT_0061B1EC selectors built,
  DAT_0061B1F0 (cleared after an orbit; its setter not found).

Reset FUN_0051BBF8 → FUN_0051E888: if DAT_0061B1EC < 5 (or DAT_0061B1F0 clear): +4 toggles off if it was on,
else +4 = 1 when rand (DAT_006D5558) > 0.75 (p = 0.25); with DAT_0061B1EC ≥ 5 and DAT_0061B1F0 set, +4 = 1.
Clears car-model +0x184 +0x4C in state 3, reshuffles the deck (FUN_00520570), picks the first shot
(FUN_0051E1C0).

Deck (FUN_005206C8): 11 entries {type, uses}: types 0,1,2,3,4,5,6,6,6,6 and entry 10 = 0 (zero-filled when
allocated; unverified for a reused deck). FUN_00520570 zeroes uses, swaps each entry with a rand()%11 one,
starts at a rand()%11 cursor. FUN_00520638 steps the cursor (wraps). FUN_00520670 counts a use.

Per frame FUN_0051D608: road node; FUN_0051ECC0 shot timers; FUN_0051E838 visibility (camera to car ≤ 100 m,
two ray tests); FUN_0051D878:
1. FUN_0051D780: Triangle → +0x28 = 1 (FUN_0051D7D8, pad bit 0x10 edge, front end +0xD8 == 1).
2. Finish shot: if +0x19 and FUN_0051DCA8 (race type +0x10 ≠ 0x15; t = finish time − race clock
   DAT_00619DB8 +0x0C; t < 2.5 and shot time ≥ min, or t < 2.0): FUN_0051DD38 places the camera by the finish gate
   (+0x170 +0x110.. + 1 m, ray-tested) and, with p = 0.25 (rand < 0.25) and the two points ≥ √3 apart, a dolly
   (mode 2) between them, else a fixed look-at (mode 1). Held until the car is occluded (FUN_0051E540).
3. Else, orbit: when not orbiting and cooldown < 0.001: FUN_0051DB50 (if +8 < +4): probe clear height 12..47 m
   (step 5) above the car (FUN_00520438), mode 7 orbit (FUN_005083F0, turn 0.0333/frame FUN_0050A770,
   direction toggled each time), **pauses the replay** (FUN_0051E4D8 → FUN_001BF128): a frozen-time orbit. It ends
   when shot time > max (FUN_0051E518): cooldown = +0x13C, resume (FUN_0051E4F8 → FUN_001BF170(0)).
4. Else cut when FUN_0051E5F8: (camera within 3 m and mode not 4/5) or shot time ≥ min with the car out of the
   shot camera's radius (FUN_005090D8: dist² < +0x24 = 18225 = 135² unless mode 4/5), or shot time > max, or
   occluded > 0.3 s. Triangle (+0x28 == 1) or the car flag forces a chase cut: mode 1 at the camera position
   (+30 m height when the flag is set).
5. Next shot FUN_0051E1C0 (first shot of a replay must be type 0 or 3):
   - 0/1/2 trackside FUN_0051F2F8: a road-segment dolly (FUN_0051F8D8 → FUN_0051F950, road types 1/5, random
     pair of nodes) or a side position left/right of the car (FUN_0051F630, distance +0x158, back +0x15C, random
     height 0..1 m), chosen by steering sign; mode 2.
   - 3 chase FUN_0051FCA8: behind the car at +0x158 rotated ±(5..10)° (random sign p 0.5), +4 m up; mode 1.
   - 4 crane FUN_0051FEB0: over a road node (FUN_0051FF18) or ahead of the car at 1..3 × (random) offset
     (FUN_005200D8); mode 6.
   - 5 car-mounted: mode 4 (FUN_0050A558: camera at the car matrix + offsets).
   - 6 preset FUN_0051E748: car-relative offsets from DAT_006F43B0[+0x164] (8 × 0x18 bytes, BSS, filled at run
     time: source not found), side flip p 0.5; mode 5 (FUN_00509450, FOV 60).
   +0x8C = 1 + rand[0,1) (1.0 for mode 5). Shot min/max (FUN_0051E118): modes 0/3/5 2.3 / 2.65 s; 1/4 2.0 / 3.0 s;
   others 2.5 / 3.0 s; after Triangle 3.3 / 7.0 s.
Camera update FUN_00509AB0 (+0x98 mode): 0 probe above, 1 look-at with distance smoothing (rate 20.0),
2 dolly (rate 7.5), 4 car-mounted, 5 preset, 6 crane, 7 orbit. Car-mounted modes set car model +0x13C = 0.

Not traced: how the shot camera (+0x30, its +0x0C target camera) is made the active camera in state 3, and
which of the director's +0xB8 free / +0xF8 `replay_chase1` / +0xF4 POV cameras it drives (FUN_00509008,
FUN_0051D708, FUN_00516980 / FUN_005169F0 open).

## 5. Photo mode / race editor

- Photo mode: no `photo` / `snapshot` string in the executable or the English string tables. Not present.
- Race editor: present (checklist G-07): `mcMenuRaceEditor`, `MenuEditorRaceOptions`, `EditorPause`,
  `LoadRaceEditor` (app request name), `raceeditor\editor`, memory card `SaveRaceEditorData` /
  `LoadRaceEditorData`, `PM_AreYouSureExitToEditor`. The pause menu hides View Replay when racing from the editor.

## 6. Ported (2026-12-13)

`engine/crates/mc3/src/replay.rs`, `Game::run_frame`, `App::start_replay` / `replay_update` / `end_replay`; interims
GU-122.

- Recording (§2): every race records from its load (`Recorder::start_recording` after the seed step
  `engine_sound::replay_reseed`, FUN_001BED30). `Game::run_frame` writes the frame's u16 warp and step, then
  the player's and each local player's 11 control bytes. The car drives on the dequantised values while recording
  as well, so the recorded and the replayed race see the same inputs. Frames under the pause are not recorded. The
  stream is the mode-1 coder: the `RPY1` magic, the change mask with its repeat count, and the 0x20000 cap with
  its silent drop. Every 30 frames it writes, and on playback compares exactly, the player chassis's centre of
  mass.
- Determinism: `mc3 --replay-check N` and `tests/replay.rs` record N frames of a headless race (variable dt,
  throttle, steering, handbrake, nitro), reload it with the recorded seeds and replay the stream. The 30-frame
  checks match and every racer ends at the recorded position. This was checked for 6000 frames of
  `atl_circuit_easy_cityloop_race01` and for Detroit circuit / blitz / autocross races (2000..3000 frames).
  Getting there needed two fixes:
  - The traffic bodies are kept in key order (`TrafficBodies::bodies`, a BTreeMap).
  - The reload starts from the simulation and `rand()` seeds that the recorded load started from (GU-122).
  `MC3_REPLAY_TRACE=1` adds a per-frame comparison of the seeds and every Rapier body.
- Playback (§3), as traced:
  - Instant Replay's yes or Restart Replay is request 0xE: the race reloads behind the restart loading screen
    with the recorded seed, then the stream opens for reading.
  - Each frame reads the warp, the step and the controls in place of the pads.
  - The pad controls: Cross pauses / resumes, Circle advances one frame, Square toggles the help text, Triangle
    sets the director's +0x28. Start opens the `Replay` menu (FUN_0035A9C0's items, `replay::menu_items`).
  - The `REPLAY_*` help lines are drawn at the traced place, scale and colour, hidden while the song title
    (splash 0x18) shows. The HUD draws no elements and channel 2 splashes only.
  - FUN_003F4D10 in state 3 skips the result splash and race state 6.
  - The three ends: race state 6 + 3.1 s, the stream end, and a desync. Each opens the ended menu (no
    ContinueReplay). That menu restarts the replay after 20 s without input.
  - ContinueReplay and RestartReplay are wired. The front end discards the recording.
  - A replay adds no statistics and no play time, and the career root is not reset by its reload.
- Director (§4), partly ported (`replay::Director`):
  - The deck FUN_005206C8 / FUN_005207F0 / FUN_00520570 / FUN_00520638 / FUN_00520670.
  - The orbit chance FUN_0051E888.
  - The first-shot rule and the type → mode map of FUN_0051E1C0, with the +0x8C draw.
  - The shot times FUN_0051E118, the timers FUN_0051ECC0 and the cut test FUN_0051E5F8.
  - Triangle's chase cut.
  - It runs on the shared `rand()` each replay frame. The view stays the chase camera, because how a shot camera
    becomes the view is not traced. The shots' placement, the finish shot and the orbit are not ported (GU-122).
- Photo mode does not exist (§5). The race editor is G-07.

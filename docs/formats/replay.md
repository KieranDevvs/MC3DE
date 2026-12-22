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
A packet covers one frame: 0.04 s in play (read live 2026-12-22, San Diego CTF, PAL). The engine draws more frames a second,
so it lets the capacity grow in proportion (PC-only, `Recorder::stretch`).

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
  It never closes it (frontend.md "Start and triangle"); `ContinueReplay` does.
HUD: FUN_001BB1E0 (Game_Loop 0x1A2D34) draws the four strings stacked with font R+0x3C when S+4 is set, pad
state > 3, the player HUD's splash 0x18 is not showing and front end +0xD8 == 1 (screen 1: no menu object in FUN_00339D58,
so no screen up). The normal HUD draws no elements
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
FUN_00357F68: resume to the saved pause state, close menu) or, when ended, the label `EndReplay` (passed to FUN_00339020, an empty function: the heading stays `Replay`); then
`RestartReplay` (FUN_00357FF8: request 0xE again); then the common items from `CM_Options` on (the state-3 guards
drop Garage / tuning). Handler table: {handler, name} at 0x656B70.. (0x357F68 ContinueReplay, 0x357FF8
RestartReplay, 0x358088 RestartRace, 0x358418 NextRace, 0x3597D8 LookForOtherRaces, 0x33B480 RestartTournament,
0x357E70 InstantReplay). The menu update FUN_0035A8F8 auto-restarts an ended replay after 20 s idle
(+0x140 > 20.0 → FUN_00357FF8): the replay loops. Leaving: Restart Race FUN_00358088 (request 6 → state 2) or the
front end; front-end enter FUN_001A5B08 → FUN_001BB1B0 → next App_PostDraw FUN_001BF068 returns the buffer
(the recording is then gone).

## 4. Camera director in the replay (player +0x44, selector +0xFC)

FUN_00516730 (player camera update) → FUN_0051BD30: state 3 → FUN_0051BF28 → FUN_0051D5E8 → FUN_0051D608(world
step DAT_00618E20, sel); else FUN_0051D2F8 (the finish recorder) + FUN_0051BDC0. While the world is paused in state 3,
the pause hook FUN_00516AD8 → FUN_0051BD88 → FUN_0051BF50 → FUN_0051D708 runs instead: when orbiting (+0x1A, or
+0x24, which is only ever cleared) FUN_0051D608(1/30) then FUN_0051ECA0(1/30) (the timers again, moving), else
FUN_0051D608(0).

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
  DAT_0061B1F0 (1 in the executable's data, cleared when an orbit starts at 0x51DC84; no setter). DAT_0061B1EC is
  counted up by every selector built (0x51D1E0: one per player's director, FUN_00514A88, at every race load).

Reset FUN_0051BBF8 → FUN_0051E888: if DAT_0061B1EC < 5 (or DAT_0061B1F0 clear): +4 toggles off if it was on,
else +4 = 1 when rand (DAT_006D5558) > 0.75 (p = 0.25); with DAT_0061B1EC ≥ 5 and DAT_0061B1F0 set, +4 = 1.
Clears car +0x184 +0x4C (a byte of the slipstream turbo object, no reader found; GU-122) in state 3, reshuffles the deck (FUN_00520570), picks the first shot
(FUN_0051E1C0).

Deck (FUN_005206C8): 11 entries {type, uses}: types 0,1,2,3,4,5,6,6,6,6 and entry 10 = 0 (zero-filled when
allocated; unverified for a reused deck). FUN_00520570 zeroes uses, swaps each entry with a rand()%11 one,
starts at a rand()%11 cursor. FUN_00520638 steps the cursor (wraps). FUN_00520670 counts a use.

Per frame FUN_0051D608(dt): +0x14 = the road (+0x10) of the edge FUN_005053A0 finds within 5 m of the car
(FUN_005051A0, height tolerance DAT_0061B17C = 10; 0xFFFF none); the timers FUN_0051ECC0 (shot time += dt when
the car's speed > 1.38 and dt > 1e-6; occluded time = 0 if visible, else += the world step); FUN_0051E838(dt): the
shot camera's update FUN_00509AB0(dt, cam, +0x18), then +0x154 = FUN_0051EAB8(camera eye); then FUN_0051D878:
1. With the front end's +0x21E clear, FUN_0051D780: in race state > 3, FUN_0051D7D8 sets +0x28 = 0, then 1 on a
   Triangle (pad 0x10) press edge with front end +0xD8 == 1. +0x28 is cleared while orbiting.
2. Finish shot: with +0x19 and +0x18 clear and FUN_0051DCA8 (race type +0x10 ≠ 0x15; t = finish time − race clock
   DAT_00619DB8 +0x0C; t < 2.5 (+0x140) with shot time ≥ min, or t < 2.0 (+0x144)): +0x18 = 1, FUN_0051DD38,
   FUN_0051E838(step). FUN_0051DD38, from the finish record: A = the car's finish position + 2 × its y row
   (lean state, arcade +0x12, 0), else + 0.5 × y + (0, 1, 0); a 1 m sphere test (vt+0x68, car excluded) pushes A out
   by the hit's normal × depth; B = a 1 m sphere swept from A to the last checkpoint (+0x110) + 1 m;
   D = swept from B + 1 m down to B; E = swept from D to the finish position + (2, 0.3 × Arrow (+0x128), 2). With
   rand < 0.25 and |D − E|² > 3, a dolly D → E (mode 2), else a look-at from B (mode 1); FUN_0051EA58.
3. With the finish shot up, the cut is FUN_0051E540(sel, 0) (the camera embedded, car included): the finish
   shot holds until then. Else:
   - not orbiting: player 0's selector runs the cooldown DAT_0061B1E8 down by the step; the cut test FUN_0051E5F8;
   - orbiting, past the shot's maximum (FUN_0051E518): cooldown = max, orbiting off, the replay resumed
     (FUN_0051E4F8: +0x1B = 0, FUN_001BF170(0)), a cut back (below);
   - then, not orbiting with cooldown < 0.001: FUN_0051DB50, the orbit (below).
4. The car flag +0x1C = FUN_00263588 (car +0x0C bit 0, in a fluid) when the app is not paused. With +0x28 clear and
   the flag clear, nothing more happens while orbiting or without a cut / embedded camera. Otherwise:
   - the flag set, or the orbit just ended: a look-at cut (+0x40 = 0xFFFF, +0x160 = 3, zoom on, mode 1, factor 1)
     from the camera's eye, or 30 m above the car with the flag (+0x121); FUN_0051EA58;
   - else, the camera not embedded: the next shot FUN_0051E1C0;
   - else mode 4 (car-mounted), FUN_0051EA58.
   Then FUN_0051E838(step). Triangle therefore takes the next shot with the long times (3.3 / 7.0 s); it is not a
   chase cut.

Cut test FUN_0051E5F8: embedded = FUN_0051E540(sel, 1); cut when the camera is within 3 m (+0x134 = 9.0) of the car
and the shot is not mode 4 / 5; else from the minimum time when the car is outside the shot camera's radius
(FUN_005090D8: |camera target − the manager's current camera position|² < cam +0x24; +0x24 is 135² (0x468E6200),
0 for camera modes 4 / 5, so those cut at their minimum); and after the maximum. Result: occluded > 0.3 s or cut.
FUN_0051E540(sel, skipCar): outside modes 4 and 2, a 0.25 m (DAT_0061B194) sphere at the camera (vt+0x68, mask
0x110C, lists 0xB). Visibility FUN_0051EAB8(P): the car's position + half its bound's top within 100 m of P, and
segments (vt+0x60, mask 0x500, lists 5, car excluded) both ways clear. The mask 0x110C and lists 0xB are data
(DAT_0061B1A8 / DAT_0061B1AC), shared with the sweeps FUN_0050A9F8 / FUN_0050AA30 and the finish shot FUN_0051DD38;
the orbit's clear test FUN_00520438 passes mask 0x100 and lists 9 with the car skipped. Met by type: 0x110C the city
(0x900), the big static props (0x910), the racers (8 / 4) and the traffic (0x1280; only physical ones are in the
active list); 0x500 the city, 0x910 and the movable props (0x400, at rest in the inactive list); 0x100 the city and
0x910. Ported as `ReplayLevel::seen` (main.rs).

Next shot FUN_0051E1C0: up to 11 tries, each the deck's next entry (a replay's first shot steps on to a type 0 or 3,
at most 11 more steps), placed:
- 0/1/2 trackside FUN_0051F2F8 into the dolly +0x50, mode 2. With the dolly over 100 m, FUN_00508B80 starts the
  camera 0.5 (car's fraction 0.2..0.8) or 0.1 from the car's fraction, on the far side, sliding in at 6.7056 m/s.
  - On a road of kind 1 or 5 (FUN_0051F8D8; kind 3 skipped first), FUN_0051F950: the road's signal controller (graph
    +0x50, FUN_00503E70: each controller at the road whose centre (+0x08) is nearest its signals' mean, FUN_005070A8)
    with 2+ signals gives a dolly between signal rand % n and the next, each end 1 m in, unless either signal has
    state bit 0x20; otherwise FUN_0051FBC8: the road's longest edge (FUN_00504598) 4 m up. Kept if FUN_0051F068
    passes.
  - Else FUN_0051F630 on each side of the car's flattened x row: from the car + 0.3 m, 1 m spheres swept 60 m
    (+0x158) out beside the car and beside the point 200 m (+0x15C) along −z (each with rand / 32768 m of height),
    the far end a 0.25 m sphere swept from the near one. FUN_0051F068 checks each: not within 5 m of its start;
    shrunk to 0.25 m sweeps from its middle; the camera level with the car (FUN_00508C48(0)) and raised by
    FUN_00508D68 must see the car. |steer| (car +0x6C) > 0.05 drops the side it turns from (steer < 0 the +x side);
    of two the longer wins (the second on a tie).
- 3 chase FUN_0051FCC8: from the car + 1 m, its z row turned ±(5°..10°) about y (rand, then the sign at p 0.5,
  FUN_00244F20), 60 m along −z (ahead of the car) and 4 m up, a 1 m sphere swept there; mode 1.
- 4 crane FUN_0051FEB0, mode 6: FUN_0051FF18 over the road's centre at its longest edge's mean height + 4 m, the
  radius the length of the edge nearest there (unbounded search) up to 20 m, the height what a 1 m sphere swept up
  by the crane's current height reaches (so it only shrinks within a session; FUN_0051D070 starts it at 35 / 5);
  else FUN_005200D8 from the car moved 1..3 m (rand) along its x row and 4 m up, a 1 m sphere swept 40 m along −z,
  the crane at the middle (radius half the reach, at least 12 m).
- 5 car-mounted: mode 4.
- 6 preset FUN_0051E748: DAT_006F43B0[+0x164] (the cursor then steps, wrapping after 7), side flip at p 0.5;
  mode 5. The table is filled by the static initialiser FUN_0051EE10 (car frame, side, forward, height in half
  extents, yaw, pitch in degrees): 0: 0, 2.5, 1.45, 2.0, 25, −5; 1: 0, 0, −1.6, 3.3, 180, −20; 2: 0, 1.4, 1.45, 1.4,
  9, 7; 3: 0, 1.4, −1.4, 1.6, 150, 0; 4: 1, 1.65, 0.1, 1.4, 9, 0; 5: 1, 1.75, −0.2, 1.0, 20, 0; 6: 0, 1.4, 1.3, 1.0,
  15, 5; 7: 0, 1.1, 1.4, 4.4, 10, −25.
A placed try starts the shot (FUN_0051EA58) and updates the camera (FUN_0051E838(0)); it is kept when the camera
is car-mounted, or sees the car and is not embedded. After the tries: mode 5 gets factor 1 and no zoom, others zoom
with factor 1 + rand / 32768. Kept: FUN_0051EA58 and the deck entry used; none kept: mode 4 only (the camera stays
on its last try). Shots +0x10 counts up either way.
FUN_0051EA58: the shot times FUN_0051E118 (modes 0/3/5 2.3 / 2.65 s; 1/4 2.0 / 3.0 s; others 2.5 / 3.0 s; after
Triangle 3.3 / 7.0 s), the shot copied into the camera (FUN_00509160, skipped when both are mode 4: car model
+0x184 +0x4C = mode 4/5, the traffic draw distance DAT_006B7BC4 = 200 (0x509394), mode 4 FOV 60, the camera moved to +0x44, the radius), the timers cleared.

Orbit FUN_0051DB50: +0x1A = 1; if orbits (+8) < allowed (+4): FUN_00520438 tests spheres (vt+0x68, mask 0x100,
lists 9) of radius 12, 17 .. 47 m round the car + 1 m; the radius is the last clear one before the first hit (none
when 12 m hits: no orbit, +0x1A = 0). The orbit centre is the car + 1 m, the camera starts at + (r, 0, 0), its speed
r·π / (2·r / v) (v the car's speed), direction +0x168 (toggled); mode 7, no zoom, FUN_0051EA58; the replay paused
(+0x1B = 1, FUN_001BF128); orbits + 1; DAT_0061B1F0 = 0. While paused the pause hook steps it on 1/30 s, and the
shot time gains 1/30 s from FUN_0051D608 (the car still has its speed) and 1/30 s from FUN_0051ECA0: the orbit ends
past its 3.0 s maximum, after 46 frames.

Reset FUN_0051E888 (above) also clears +0x18, +0x1C and resets the description (FUN_00508D98) and timers; the
finish record (+0x19) and the crane's size are kept.

Shot camera (selector +0x30, FUN_00508EA0) and the view. Every mode drives this one camera; its +0x0C is a root
camera (FUN_005A2690 → FUN_0031EC58: near 0.5, far 600, FOV at +0x88). Its update FUN_00509AB0 cuts the camera
manager to it (FUN_0031F088, no blend) whenever the manager's current camera is not it and FUN_005099E8 allows
(race state ≥ 4, or neither the intro FUN_003DEFF0 nor a cutscene FUN_0026CC38 holds the view); FUN_00509008 (from
FUN_0051D2A8) cuts once at player creation. It sets car model +0x13C = 0 (the body hidden) in mode 4. The
director's +0xB8 free, +0xF8 `replay_chase1` and +0xF4 POV cameras are only constructed, destroyed and reset
(FUN_0051BA88 / FUN_0051B9F0 / FUN_0051BBF8): no shot drives them. There is no hand-back while state 3 runs: the
player camera reset FUN_005173C0 (from the race reset FUN_003DE5C8, FUN_003E1F88, the wreck recovery FUN_002C35F8
and the player reset FUN_00513758) cuts back to the player camera (FUN_00517490(−1, p, 4)) and resets the director,
so Restart Race's reload restores the player camera. Ported for the replay start, player 1's wreck / wipeout
recovery and the finishing grid (`Game::replay_director_reset`, 2026-12-20). FUN_00516980 / FUN_005169F0 (the pause / unpause) only clear
or apply the player camera's pending switch.
Target (+0x18, FUN_00509AB0 0x509ADC..0x509BBC, before the mode switch): the car's position (car matrix +0x34);
with a bike rider (car +0x20) whose crash ragdoll is up (rider +0x11C, set only by FUN_002EA4C0 and cleared by
FUN_002EADE0), a pose (+0xB0) and the shot not 30 m above (camera +0x111 = the shot's +0xE1), it moves to the mean of
the car and the pose's root bone (world matrix 0, +8 → +0x24), on y the mean of the car's height and the higher of
the two (`max.s`). Ported 2026-12-21 (`replay::shot_target`, `Car::rider_root`).
Modes (target as above; T = target + 1.5 × the bound's height):
- 1 look-at: P = the eye (30 m above T with +0x121); the distance to T is taken at the shot's first update (goal
  20) and stepped by FUN_0050A4A8 each unpaused frame (inside the goal + 0.7 (1 − d/goal)², outside − 0.7 ((d −
  goal)/(25 − goal))²); the finish shot holds P.
- 2 dolly: the dolly tracks the car (FUN_00508C48: snapped, or sliding at its speed), its point raised by FUN_00508D68
  (max(7 − horizontal distance, 2) inside 7 m, else 2), then as mode 1 with goal 7.5.
- 4 car-mounted (FUN_0050A558): the car's position + 2 half heights up its y row − 0.4 half lengths along its z row,
  the car's rows.
- 5 preset (FUN_00509450): in the car's frame (+0x91) or its flattened heading, the offsets in half extents (side
  sign flipped with +0x90), the rows turned by the yaw about y (sign flipped too), then the pitch about the turned
  x; FOV 60.
- 6 crane (FUN_00508718): the car's x-z offset from the centre (clamped to the radius) through the crane frame
  (+0xF0, a turn by π about y), on a dome of the crane's height while inside the radius; a 1 m sphere swept from the
  car + 0.5 y row + 1.5 m stops it, and a hit holds the camera there; it looks at T.
- 7 orbit (FUN_0050A770): turned by 0.13 (DAT_0061B1A4) × speed × 1/30 / radius about the centre each update,
  looking at the car.
FOV FUN_0050A7E8: zooming, (0.05 d + 90 / (0.2345 d + 1) + 1.7 sin(d / 12) + 0.3 (105 − min(d, 120))) / factor,
clamped 6..75 (d the distance to the car), else 60 / factor. Look FUN_005098D8: the eye nudged 0.001 off a level
target on x and z, rows by FUN_002410D8 (z = −the direction, x = (z.z, 0, −z.x) normalised, y = z × x).

Finish recorder FUN_0051D2F8 (outside state 3, unpaused frames): with the player's racer finished, not out or timed
out, and its finish time ≥ 3 s, the first such frame (race with checkpoints) keeps the finish time (+0x174), the car
matrix (+0x180..) and the last checkpoint (+0x170); otherwise +0x19 is cleared.

The K-05 headless check ran Atlanta City Loop in the 350Z for 1,800 frames. All 60 position checks
passed with zero final drift across nine cars. Its seven shots included no orbit, so the frozen-time
orbit is checked separately by `the_orbit_freezes_time_for_its_maximum`.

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
  - PC-only: the port's R-key reset is recorded in the action flags' top bit (0x80000000, `replay::flags::RESET_PC`)
    and replays with the controls (GU-122, 2026-12-21). The game has no reset input; camera, music and the AI driver
    stay live and unrecorded.
- Director (§4), ported (`replay::Director`, `replay::ShotCamera`; `Game::replay_camera_update` /
  `replay_record_finish` / `camera_matrices`):
  - The deck, the orbit chance and reset FUN_0051E888, the frame FUN_0051D608 with its road search, timers,
    visibility and cut rules FUN_0051D878 / FUN_0051E5F8 / FUN_0051E540 / FUN_0051EAB8, and Triangle as traced
    (the next shot on the long times).
  - Every placement of FUN_0051E1C0 with its fail path: the trackside dollies (intersection signals, longest
    edge, both sides), chase, crane (road and fallback), car-mounted and the eight presets (FUN_0051EE10).
  - The shot camera's modes 1, 2, 4, 5, 6 and 7, its FOV and look-at; it is the replay's view (after the
    pre-race camera and cutscenes, as FUN_005099E8), and mode 4 hides the car's body and exhaust.
  - The finish recorder (each recorded race frame) and the finish shot; the frozen-time orbit, which pauses the
    replay (`App::replay_orbit`) and runs on the pause hook's 1/30 s.
  - The director lives in the `Recorder`, so it survives the replay's reload with its finish record, orbit bit,
    preset cursor and crane, as the game's player objects do.
  - `--replay-check` now runs the director each replayed frame: its `rand()` draws leave the re-simulation exact
    (3000 frames, zero drift).
- Photo mode does not exist (§5). The race editor is G-07.

FUN_0050A970(fov, camera) sets the camera's FOV (+0x88); when it changes, the traffic draw distance DAT_006B7BC4 =
DAT_006157D0 (200) + (DAT_0061B19C (75) − fov) / 75 · 150, and the traffic manager's squared distances +0x148..+0x154
= (s · 50)², (s · 100)², (s · 200)², (s · 225)² with s = 2.5 − (75 − fov) / 75 (FUN_0021DDA8; the traffic reset
FUN_00219D38 puts s = 1 and the draw distance 200 back, 0x229A28). Ported for the draw distance
(`ShotCamera::traffic_draw`, 2026-12-20); no reader of +0x148..+0x154 was found (the update levels read
+0x158..+0x164, traffic.md; the traffic code's +0x148 loads are on the cars).

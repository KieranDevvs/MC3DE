# Opponent racers (AI-03), traced from SLES_537.17

## Race loop

**FUN_00402248** runs every frame over the racer list `{count, ?, racers (0x470 bytes each), cursor}`.

- In race states 2 and 3 (pre-race and countdown; DAT_00619DB8 +4), a racer whose start time (+0x7C) is below the race clock (+0xC) is released: FUN_002DD890(car, 0) clears car +0x15C, and the racer update FUN_00403450 runs.
- A racer that is not yet due runs the hold FUN_004031D0 instead. It copies the path goal and takes the driver's target speed from the path's +0xE4 / +0xE8.
  The speed is FUN_00403450's scaling (`scaled_speed`) applied to the transmission tune's `High` (FUN_002DCE90(car)
  = car +0xB4, the car-sim tune; +0x60 the transmission data, +0x0C High, the raw mph value), by the path's scale
  +0xE4 and floor +0xE8. A cop path's vt+0x18 FUN_004112F8 runs FUN_003FA660 (the hold below) in states 0 / 1, the
  full path frame FUN_003FA988 (the behaviour's goal, no pursuit step) in states 3 / 8, and in state 9 FUN_003FA988
  then FUN_00411418 (to state 1) once the behaviour is done or the clock passes −0.1.
  The race path's vt+0x18 FUN_00414B28 runs, unless the current behaviour is the pre-race path (+0x184, chosen by the
  path reset FUN_004149D0 when path +0x14 ≠ 0), the hold FUN_003FA660 (ported, `prerace.rs`):
  1. FUN_003FB670: the goal is the car itself, scale and floor 0 (target speed 0).
  2. FUN_003FA3E8, the wiggle +0x15D (to the driver's +0x11D; FUN_00417218, first in every driver update
     FUN_00417300, turns it into the hydraulics' demo modes, vehicle-setup.md "Hydraulics"): after
     clock −2.5 it is −1; before, the wait +0x148 (FUN_003F9688: 0.5 + 9.5r, +10 when a second draw < 0.6) runs
     out into a wiggle of +0x144 = 0.8 + 2.2r seconds (FUN_003F9768) with the value r mod 3 (FUN_003F97F0).
  3. FUN_003FA318, the launch +0x134: set while the clock is past +0x168 (−2.6 + 0.8r, drawn by the path reset
     FUN_003F9E78 after FUN_003FA048), outside career (DAT_00619B00 ≠ 2) or with the unlock 0x13 (FUN_004D4958);
     DAT_006D4F20 is only ever cleared.
  4. FUN_003FA4E8, the revs (until clock −1): after the wait +0x154 (FUN_003F9858: 0.25 + 0.25r), and only when no
     other racer is revving (DAT_00618AF8), a curve of `tune/audio/prerace/prerace.data` (FUN_003F9928: random the
     first time, then the next, DAT_00618B10) plays for its length (its last piece's end x, FUN_002049C0); the
     throttle +0x150 is the curve at the elapsed time.
  5. Stop +0x15C: cleared by the launch (which also zeroes +0x150); set with throttle 1 within 1.25 s of the racer's
     start time +0x7C, else while revving. A wiggle (+0x15D ≠ −1) clears the stop, the launch and the throttle.
  FUN_004032A8 hands launch / stop / throttle to the driver (+0x11C / +0x11E / +0x124). FUN_00417300's forced modes:
  launch (outside career or with the car's +0x14C bit 2) throttle 1, handbrake 1, brake 0, steer +0x128 (path +0x138,
  0 from the reset), gear 2 (first); stop: brake 1, handbrake 0, steer 0, throttle +0x124, gear 1 (neutral), both
  through FUN_002674F0 with the gearbox +0x1C zeroed. Otherwise FUN_00417C10 brakes at the goal. A normal frame
  (FUN_003FA988) clears +0x134, +0x15C and +0x150.
- In every other state, the racer update runs.
- A finished racer stops (corrected 2026-12-22; this had read "there is no finish test"): the race path (vtable
  0x631470) latches +0x1C4 in vt+0x4C FUN_00414C40 once its race record's finished byte (+0) is set, vt+0x34
  FUN_005C8170 returns it, and on the next step vt+0x44 FUN_00414BF0 → FUN_003FC3D8(path, 0, 0) makes behaviour 0
  current (vtable 0x6310C0; its goal FUN_0040CEB8 is the car itself, speed 0). FUN_003FA988 then ends in FUN_003FB2B8:
  driver +0x13C = 1 with the steer +0x140, so FUN_00417C10 ends with brake 1, handbrake 1 and that steer: full lock
  away from the nearest player within 30 m (FUN_003FB0A8), else the nearest racer within 15 m (FUN_003FAE50), both only
  above −15 m along the car's forward, else the sign of the current steer. The reset FUN_004149D0 clears the latch.
  Observed in PCSX2 (rival_icons, San Diego): the switch comes at the line and the car stands about 15 m on.
  Ported: `OpponentCar::finished`, `ai_driver::finish_steer`. The opponents' lap handler FUN_003F3878 counts it (race +0x12C4) and calls race vt+0x70 (base FUN_005C7230 empty; the class slot FUN_003F5568 queries the route FUN_004089D0 without using it, shows the players the "finished" message FUN_003F4C20 and may end the race through vt+0x100).
  A user race's path has its own flag, +0x1C1 (FUN_005C8178: no target left); the cop, hookman, flag, tag and paint
  paths' slots return 0, so those racers drive on.
  Behaviour 0 has no stall test (that is the race route's vt+0x1C, FUN_0040E178), so a finished racer is not respawned.
- Grip: FUN_00402E30 gives every AI car its tune's +0x1C (0.7) as the wheels' grip scale (car +0x144; players 1.0), so
  a surface grip g acts as g + 0.3 · (1 − g). It also scales the static and sliding friction (+0x20, +0x24), which the
  race reset's tune blend (FUN_00402038 → FUN_002C2FF0) overwrites before the start (read, not measured). Ported: `Car::grip`.
- `CarAiInfo` in a race's opponent (FUN_003D7910, FUN_00402700) replaces the AI tune's fields where its value is ≥ 0:
  TurnConst, HandbrakeEarlyTime, HandbrakeSteerMultiplier, MaxBrakeDeceleration, SteerScalar, CarFrictionHandling,
  FrictionMultiplier, SlidingFrictionFactor. 73 opponents in 11 Detroit races have it. Ported: `AiTune::apply_info`.
- The cursor +0xC cycles over the racers.

### Rivals that do not finish

Found by running every race (`mc3 --race-check`, G-11) and compared with the PS2 game under PCSX2 on 2026-12-22, five
rivals each, the player parked at the start:

- A route ends at its last intersection, which can lie some 20 m before the finish checkpoint. The window is then empty,
  the path has no goal and the racer brakes (FUN_003FB670): the leaders roll over the line, later ones slowed by the
  cars round the last waypoint (FUN_003FBC90) can stop short of it. Iguana (`ordered_easy04_iguana_race01`): on the PS2
  three finish and two stop at (899, -968) and (898, -965); the port's stop at (898, -968) and (898, -965).
- A racer facing back along its road picks a turn to one side, then the other, and weaves the wrong way at about 15 m/s
  without completing the turn. Haul (`ordered_easy04_haul_race01`): the five PS2 rivals, each turned round by writing
  its body's rotation near (-1050, 22), wove back along the road, most until the stall respawn (FUN_0040E2B8) put them at
  the second waypoint, (-1333, -122), past the last checkpoint, and none finished. The port's do it after a crash there.
- The stall respawn waits while a player is within 150 m of the racer or of its second waypoint, so a rival stuck near a
  parked player stays stuck. One respawned beside a waypoint it must reach first (its stop flag) can stay there.
- A racer that rejoins its route past a checkpoint gets no credit for it and its route runs out with a lap to go.

## Racer update FUN_00403450

Racer fields:

| Field | Meaning |
| --- | --- |
| +0x24 | the vehicle record: +0 the AI driver, +4 the car, +0x18 the car's matrix |
| +0x74 | the mode object |
| +0x78 | the path object (vtable); its +0xA8 is the goal record, +0xE4 / +0xE8 the speed scale / floor |
| +0x98 | the racer's copy of the goal record |
| +0xD4 / +0xD8 | the target-speed scale and floor |
| +0xDC | velocity |
| +0xEC | smoothed heading |

1. Below the city's kill height (DAT_0061B170 +0x58 → +4: the routing grid's min y (roadgraph.md "Routing"), minus
   10 (0x4034A4)), the path's vt+0x40 (respawn, FUN_004193F0's placement) runs instead. Ported. The player code
   reads no such height (the only load of routing +0x04 is here).
2. Velocity and heading:
   - Velocity +0xDC = (matrix position − previous) · DAT_00618E28, and +0xE8 is its length.
   - Heading +0xEC is the car's −z row, levelled, turned by −(car +0x6C)·π/4 (FUN_00244F20), then moved 1 % toward the velocity.
3. Bookkeeping:
   - mode update (FUN_0040F3E8);
   - lap counting (FUN_004033A0: the path's segment +0x160 changes);
   - the obstacle grid (FUN_004FF8F0).
4. Mode 0 (normal):
   - The path advances (vt+0x44, +0x14, +0x48) and its goal is copied (FUN_004033E0).
   - Obstacles are collected and sorted (FUN_00406028): up to 24 grid members within a speed-scaled sweep (FUN_004FE270).
   - The curve FUN_00418870 from the car to the goal gives a start direction and 12 points (+0x104).
   - The target speed is FUN_00404778 of that start direction.
   - Unless the path is special (FUN_003FC560), the goal may be moved round obstacles (FUN_00404FE8). The speed then becomes min(√(v² + 1.78816·moved), FUN_00404778 of the new curve).
   - Then speed = v·(+0xD4). It is (+0xD8) instead when +0xD4 ≤ 0, or when +0xD8 < v and v·(+0xD4) < +0xD8.
   - The blocked test FUN_00403938 sets goal +0x29 (ported, `ai_driver::blocked`). With the racer moving at least 20, it checks
     the active players (FUN_00514528 for each DAT_0061B1E0 slot) and the other racers (DAT_00618B68) that move at least 20,
     lie within 10 m and head within acos(0.8) of it. In the other car's frame (u = −its z row in x/z, side axis (−u.z, u.x)),
     the racer's offset and the unit relative velocity go to FUN_0023A3A8, which gives the distance of the other car from
     the line of relative motion and the unit normal toward it. Blocked when that distance is at most 3, the normal's side
     component has the opposite sign to the world x of the raw relative velocity and |side / that x| ≤ 1, and the normal's
     forward component is not positive. The test does not tell ahead from behind.
5. Other modes (FUN_00403FE0):
   - mode 1: FUN_004042F8;
   - mode 2: the goal is 5 m behind the car;
   - modes 3 / 4: the car is re-oriented;
   - otherwise the goal is the car itself, with target speed 0.
6. **FUN_004032A8(speed, racer, goal)** hands the goal and speed to the AI driver (FUN_004171E0: goal → driver +0x38, speed → +0x74). It also passes the path's flags:

   | Flag | Meaning |
   | --- | --- |
   | +0x119 | nitro |
   | +0x11A | turbo |
   | +0x11B | not traced |
   | +0x11C | launch |
   | +0x11E | stop |
   | +0x11F, +0x120 | this rider wheelies / tucks when riding straight (path +0x15F / +0x15E, FUN_003FDA50 from +0x160; ported 2026-12-22) |
   | +0x124, +0x128 | values for the forced modes |
   | +0x11D | the pre-race wiggle (path +0x15D by FUN_004032A8, −1 from the reset 0x416E58; FUN_00417218) |

   The throttle cap +0x114 = path +0x28 when that is ≥ 0.

**Corner speed FUN_00404778:**
- θ = acos(min(|ĥ·t|, 0.99999)), where ĥ is the car's levelled z row and t is the curve's start direction.
- R = |18 / θ| / 5.34.
- v = coefficient · √R · 0.44704 (FUN_00404700). The coefficient is AI tune +0x04, or 0.5 when that is ≤ 0.
- v is at most 111.76 m/s. When the goal copy's +0xB8 (goal record +0x20) is positive, it is also at most
  FUN_00404648(|+0xBC|, +0xB8): u = coef·√|+0xBC|·0.44704, a = tune +0x10 (≤ 0 → 0.5), the larger root x of
  x² + (u / (a/2))·x − +0xB8 / (a/2) = 0 (FUN_0041D170), giving u + a·x. FUN_00404648 is also called for +0xB4 when
  +0xB0 > 0.001, but its result is discarded (checked in the disassembly).
- For the navigator path the goal record is reset every frame (FUN_003FA290 → FUN_003FDAE8 / FUN_0040FA90: +0x18 = −1,
  +0x1C = 0, +0x20 = −1, +0x24 = 0, +0x3C = 1, +0x40 = 0). The navigator's own goal record (main spline +0xFC) gets
  +0x18 / +0x1C from FUN_0040A018 and +0x20 / +0x24 from FUN_004092B8 (second spline, below; its own reset there is
  +0x20 = −1, +0x24 = 0), and FUN_0040FAF8 copies the whole record (+0x00..+0x38) to the path's goal each frame, so
  the braking cap applies while the second spline's plan holds (corrected 2026-12-06). The spline's look-ahead
  +0x128..+0x134 (FUN_0040A2F8) is the goal record's +0x2C..+0x38 (the record is at spline +0xFC): the road
  direction and length the driver's handbrake turn and the slipstream decision read (corrected 2026-12-06; ported,
  `Corridor::look_ahead`).

**Boosts (traced 2026-12-06).** Every frame the racer's vt+0x44 (FUN_00414BF0 → FUN_003FC940) ends with the path's
vt+0x64; for the race path (0x631470) that is FUN_00415C70: with the car's slipstream turbo able to fire (FUN_002E14D0)
and no request pending (+0x131), FUN_003FD740 sets +0x131 = 1 when the racer's speed (+0xE8) is at least 26.8224 m/s,
the goal's road length (+0xE0 = goal +0x38) at least 1, the car's z row against the road direction (+0xD4 = goal
+0x2C) below −0.98, and the road length plus, when goal +0x20 ≥ 0, |goal +0x24| / 10 over 200. FUN_004032A8 moves it to
the driver (+0x119 = 1, path +0x131 = 0); the driver (FUN_00417300, 0x4174DC) sets flag 4 when |steer +0x18| ≤ 0.01
and throttle +0x0C ≥ 0.99 (the `SST` unlock checked only in game mode 2) and clears +0x119 either way; flag 4 fires
FUN_002E1560. The nitro has the same chain through path +0x132 → driver +0x11A (a count, kept as the maximum) with
|steer| ≤ 0.05, a 150 m distance check (+0x12C / +0x130) and flag 8 → FUN_002DABC0, and its one live setter is the race
trigger kind 16 with mode 4 (FUN_005A6C58 → FUN_003FB8C0 → FUN_003FD9D8(path, 2), race.md "Racer events"); the path's
vt+0x68 (FUN_003FD850) and action 5 of FUN_003FD030 have no caller, and the record's `UseNitro` is read and dropped
(race.md). So opponents fire nitro only where a race trigger asks (2026-12-07; this corrects the earlier "never"). The path reset FUN_003FA048 clears +0x131 / +0x132. The opponents' slipstream turbos
charge by drafting like the player's (FUN_002E0CA8 per vehicle). Ported (main.rs `OpponentCar::drive`, the
opponents' `Car::nitro_step`).

**Curve FUN_00418870(from, to, dir):**
- L = |to − from| and n = (to − from)/L.
- For L > 1, the end tangent is T = dir · (k·e·e^−k + 0.25) · 1.25 · L, with k = 0.02 L.
- With a = −2L·n + T and b = 3L·n − T, the curve is P(s) = a s³ + b s². So P(1) = to − from and P'(1) = T.
- Outputs:
  - the start direction, normalise((0.01 a + b)·10⁻⁴);
  - the points, from + P(i/11) + (0, 0.5, 0);
  - optionally the tangents, normalise(3s² a + 2s b).

## Obstacle avoidance (FUN_00406028 / FUN_00404FE8, traced 2026-12-06)

Racer fields: +0x88 the car bound's radius, +0x8C its square, +0x90 half its width, +0x94 half its length (the
bound's AABB, FUN_0025D950 at 0x402D14); +0x10 the racer's own grid object (vtable 0x630EE8 at +0x1C, set at 0x402694: type 1 (vt+0x20 0x5C7D88), the
player car's matrix / velocity / bound slots 0x5E5C40 / 0x51B848 / 0x51B8A8 / 0x51B860; FUN_0051B790 builds it); +0xDC the velocity,
+0xE8 its length, +0xEC the smoothed heading; +0x104 the curve's 12 points and +0x194 its 12 unit directions
(FUN_00418870); +0x224 / +0x228 the candidates (≤ 24) and +0x288 their times (slot i is written only when FUN_004FE270's sweep reaches a time, so an unwritten slot keeps its last value; the constructor FUN_00402420 leaves it as heap memory, taken as 0 in the port, which persists the slots per racer); +0x2E8 / +0x2EC the obstacles (≤ 9)
and +0x34C their times; +0x3AC / +0x3B0 / +0x410 a truck's two boxes. Grid objects (traffic.md "Other grid objects"):
vt+0x0C the matrix (rows +0x18.. the z row, +0x24 the position), vt+0x10 the velocity, vt+0x14 the radius (writing
half width, half length), vt+0x18 a radius, vt+0x20 the type (0 a player, 2 a traffic car, 4 skipped, 5 a train).

**Collection FUN_00406028** (each racer update in mode 0, after the goal copy):
- Sweep S = (+0xE8 + 1) · 2 (DAT_00618B84) · the heading +0x194 (the curve's first direction); with |S| < 1 nothing.
  The sweep length L = clamp(|S|, 20, 80), unit s = S / |S|; the origin F = the car position − z row · +0x94 (the
  front); G = the goal (path +0xA8).
- The grid DAT_0061B164 (FUN_004FEAC0, set up by FUN_004FEB48 from 0x1BDB48 with the city root's (DAT_00615B40)
  +0x250 / +0x25C box widened to include its bounds +0x238 / +0x244 (the minimum of the minima, the maximum of the
  maxima, so the bounds in every city: Atlanta's +0x250 box (−1210, −870.5)..(610, 946.1) lies inside (−1320, −1360)..
  (1200, 1080)), then grown by 20 m along its x / z diagonal at both ends): +0 columns, +4 rows, +8
  cells, +0xC / +0x10 the minimum x / z, +0x14 / +0x18 the maximum, +0x1C the cell heads; a position's cell
  (FUN_004FEE50) is trunc((x − min x) / 20) + columns · trunc((z − min z) / 20), 0xFFFF outside.
- Candidates: the 3 × 3 cells (FUN_004FF5B0: the racer's cell ± 1, shifted toward the heading's sign by ±0.5) of the
  grid DAT_0061B164, skipping the racer itself, the cop path's target (path vt+0x30) and type 4, kept when
  FUN_004FE270(L, 10, obj, F, s, +0xDC) holds; at most 24.
- FUN_00406E78 merges overlapping candidates (FUN_00406760 with margin 1: centres within the summed vt+0x18 radii + 2,
  then the box overlap FUN_0023D898 on the boxes grown by 2·margin) into one box object (0x6D5290, FUN_00406968:
  the union of the boxes in the frame of the car's heading). The box (one object, 0x6D5290, vtable 0x630EA0, type 7:
  half width +0x40, half length +0x44, vt+0x14 / vt+0x18 radius √(hw² + hl²), velocity 0) is re-initialised per group,
  so with several groups every group's slot shows the last group's box; its centre has y = 0 (FUN_00244770 of the
  x / z centre). The grown extents: in the frame f = unit(−z row of the car) (x / z), s = (−f.z, f.x), each member at
  its time adds ±(|z·f|·hl + |x·f|·hw) along f and ±(|z·s|·hl + |x·s|·hw) along s around its offset from the centre.
  Merged members are removed, the last candidate moved into each hole. The players' vt+0x18 is the bound radius
  (0x51B860), like vt+0x14's.
- With two or more, they are sorted by distance from the car (FUN_00430DA0 with FUN_00405F20), and at most 10 kept.
- Obstacles: for each candidate (position c, velocity u) with |G − c| ≥ 4: with r = +0xDC − u, it is considered when
  r · +0xDC ≥ −0.1 and |F − c| ≤ 2·|r|. Then t from FUN_004FE270(L, +0x90 + 0.4 (DAT_00618B7C), obj, F, s, +0xDC,
  &t). Without the navigator's flag (spline +0xF8, set each frame by FUN_0040A2F8) the test must hit; with it the
  test's result is ignored and the object's point at t (c + t·u) must lie within its vt+0x14 radius + 1 of the
  curve (|FUN_00404E78| ≤ r + 1). A type-2 traffic car with a trailer (+0xF8) whose z row is within 0.4 of
  perpendicular to s becomes two boxes once (FUN_00407258: the cab (vt+0x14 half width, 3.95) 2.3 m back, the trailer
  (vt+0x14 half width, 2.6) at its bound's centre + 0.1 up); otherwise the object itself is added with its t. At
  most 9 obstacles.

**Sweep test FUN_004FE270(L, w, obj, P, s, v, &t)** (in the plane): c = |s · obj.z| clamped to [0, 1], k = √(1 − c²);
(r, hw, hl) = obj vt+0x14; e = c·hl + k·hw (the box's extent along s); d = obj.pos − P; closing speed u = (v · d −
obj.v · d) / |d|; none when u ≤ 0. t = clamp((|d| − 2.5) / u, 0, 1); d' = d + t·obj.v (x / z); none when |d'.y| > 5
or d'·s < 1 − e; hit when |d'| ≤ e + L and |d'.z·s.x − d'.x·s.z| ≤ w + c·hw + k·hl.

**Corners FUN_004FE670(t, w, obj, s, A, B, C, D)**: with c, k, hw, hl as above, a = (c·hl + k·hw)·s and b = (w + c·hw
+ k·hl)·n, n = (−s.z, 0, s.x); from the position at t (position + t·velocity): A = −a − b, B = +a − b (the −n side,
near and far), C = −a + b, D = +a + b (the +n side).

**Goal choice FUN_00404FE8** (when there are obstacles): for each obstacle i, the corners with the curve direction
at the obstacle's nearest curve point (FUN_00404B48) and margin +0x90 + 0.3 (DAT_00618B78) into the tables
0x6D50A8 / 0x6D5120 / 0x6D5198 / 0x6D5210 (two per side); FUN_00404BD8 (−n side) / FUN_00404D28 (+n side)
replace a side's near point by its far point when the near point is within 1 m of the car, behind the car along
the car → far direction u, or on the wrong side of that line (u × (near − car) < 0.1, resp. > −0.1); a far point then
within √3 of the car is first moved to the car + 3 · the heading. Then, best = FLT_MAX, for each obstacle i and side
(0 left, 1 right): the side's near point p and far point q; skipped unless p is ahead (heading · (p − car) > 0) and
q is more than 3 m away. Penalties: the corridor's wall distance (vt+0x18 FUN_005AB230: with two or more cells left, FUN_005B14B8 on the
current cell, then with three or more on the next; 0 in neither. FUN_005B14B8(p, A, B, C, D) with left points A /
B and right points C / D of cells i / i+1: p must lie between the cross lines (A, C) and (B, D) (FUN_005B13D0); the
nearer wall line's distance (FUN_005B1618), negative when p is not on the other wall's side of it) below 2
(DAT_00618B8C) · 0.5 (DAT_00618B88) and the
curve offset FUN_00404E78(p) beyond 1 (DAT_00618B94) · 0.5 (DAT_00618B90). If p is on the far side of the curve
(by the curve direction at its nearest point) and the straight segment car → that curve point is clear
(FUN_004076D8 with width +0x90 + 0.4), p is replaced by that curve point. Then, if the segment car → p is clear (the
other obstacles, FUN_004076D8), FUN_00405888 scores the route from p.
- **FUN_00405888(cost, racer, from, dir, i, p, q, left)**: skipped when p is behind dir; d = unit(p − from) (dir
  when tiny, FUN_00404AB8); cost += |dir × d| (the turn); stop when cost exceeds best. When the segment p → the goal
  is blocked (FUN_004076D8) and the recursion depth DAT_006D547C ≤ 3, it recurses through the later obstacles j > i
  ahead of p on the same side pairs (the per-pair clear flags 0x6D5488 cache the tests: bits 1 / 2 / 4 for the left
  pass, 0x10 / 0x20 / 0x40 for the right); otherwise cost += |d × unit(goal − q)| (+ 1 when blocked) and, when
  below best, best = cost and the chosen point = the first p (0x6D5078).
- With a chosen point, the goal (racer +0x98) becomes it and its direction (+0xA4) the curve direction at its
  nearest curve point.

**Segment test FUN_004076D8(w, racer, A, B, skip)**: the first obstacle (other than `skip`) for which
FUN_004FE270(|B − A|, w, obj, A, unit(B − A), racer +0xDC) holds, else none.

## Racer creation and path classes (FUN_00402700)

FUN_00402700(racer, slot, record) builds the vehicle record (FUN_004161F0 / FUN_00416250), places the car
(FUN_0051B618 with the record's `PosDir` +0x40), creates the mode object +0x74 (FUN_0040F350) and picks the path
object +0x78 by the race type (DAT_00618AE0 +4 → +0x10) and the record's type byte +0x00:

| Condition | Constructor | Path vtable | racer +0x84 |
| --- | --- | --- | --- |
| race type 15 | FUN_0040FED0 | 0x631240 | 5 |
| race type 10 / 11 | FUN_004131B8 | 0x631358 | 4 |
| race type 20 | FUN_00414460 | 0x6313D0 | 6 |
| session flag DAT_00619B10 +0x48 (a user race; race.md "Racing a user race") | FUN_00415CF8 | 0x6314E8 | 7 |
| record type 0 (a racer) | FUN_00414918 (+ FUN_003FC768: the personality bytes +0x58..) | 0x631470 | 1 |
| record type 1 | FUN_003FDB60 | 0x630E28 | 1 |
| record type 2 (a cop car, FUN_004B2178) | FUN_00411000 | 0x6312E0 | 3 |
| otherwise | FUN_003F99E8 (the base) | 0x630DB0 | 0 |

The opponent parser FUN_003D6E88 sets the type byte to 0, or 2 when the car is a cop car (and, in a session with
DAT_00619B10 +0x14 = 0, drops such records; observed live (PCSX2 over PINE, `tools/pine.py`): both session objects
hold +0x14 = 1 at the front end, so cops are on by default; the session reset FUN_004BDDE0 stores the 1 at
0x4BDE48). Record type 0 racers also take their start time +0x7C from the
record's `UseEarlyStart` (+0x64; the record constructor 0x3D11B4 sets 0, the parser stores the key's float at
0x3D7E10, the path set-up copies it at 0x4028F8; ported, `Opponent::early_start`). FUN_004B2178 is true for vehicle classes 9 and 10 (the vehicle table DAT_006E0170,
0x1C-byte entries, class at +8).

**Cop path** (FUN_00411000, vtable 0x6312E0): the reset FUN_004111B0 sets +0x24 / +0x88 / +0x94 = 1, the state
+0x1C0 = 1 with behaviour 0 (with its argument non-zero and racer +0x72 set: 3 with behaviour 4; 9 with behaviour 2
when +0x14, the `PreRacePath`, is set) and clears the pursuit target +0x218. Racer +0x72 is the `.rac` record +1
(FUN_00402700 at 0x402D10): set unless `DisabledAtStart` ≥ 1. The race start resets every racer through
FUN_00402038 → vt+0x24 (0x5C7D90 → FUN_00402F08(…, 1)), so an enabled cop starts in state 3 patrolling (behaviour
4); FUN_00402170 (the pre-race camera start FUN_003DF2B4 and the outro FUN_003DF7B0) resets cop cars without
record +9 (`NonCompetitorAI` given) with 0, i.e. state 1. Behaviour 4's point (path vt+0x28 = FUN_004124D0 → in
state 3 FUN_0040DEA8) is the centre of the cop's route-walk node's intersection (FUN_00408AA0, y 0); its enter
FUN_0040DCE0 first steps the walk (FUN_00408AE0). Its running test FUN_0040DF10: within 10 m of the lane's end
vertex, none out ends it; a stop vertex still ahead along the racer heading +0xEC (FUN_003FC4F0) waits; else
FUN_00504BE8 takes the single edge out or the one with the fewest route hops to the point (none outside the routing
bounds, which ends it). The update FUN_004112F8 runs FUN_003FA660 in states 0 / 1 (the
navigator flag cleared and the hold flags +0x15C / +0x150 only, no route or plan), FUN_003FA988 in states 3 / 8, and in
state 9 FUN_003FA988 then FUN_00411418 once the behaviour reports done or the race clock passes −0.1. FUN_00412538
sets the watch radius (+0x224 / +0x228: DAT_00618BC8 in states 0 / 1, DAT_00618BD0 in 2 / 3, 0 / DAT_00618BCC in
4..6) and FUN_00411570 moves a cop with a target into pursuit (state 4 beyond 0.75·DAT_00618BD4, else 6). Ported:
states 0 / 1 as a parked car (GU-63), held before its start time by the pre-race hold (`prerace.rs`; the reset's
second FUN_003FA048 redraws the hold's waits, keeping the launch time).

**Cop pursuit states** (FUN_00411570, the cop's vt+0x44 per frame, nothing in states 8 / 9; constants DAT_00618BD4..
BF8 = 300, 30, 1, 1000, 20, 500, 1.3, 2.0, 0.075, 30): FUN_00412538 (the watch, below) first. Without a target (+0x218)
only state 2 acts: unless +0x1C4 (`RespawnCop`) and FUN_00412CA0 succeeds, when every player is at least
DAT_00618BE8 = 500 m away (xz) the racer's vt+0x24(…, 1) (0x5C7D90 → FUN_00402F08, the racer reset) clears the racer's
state and runs the path reset FUN_004111B0(…, 1): the cop goes back to state 1 / behaviour 0 where it stands (nothing
moves the car; ported as `CopAi::new`). With a target, b = the target car is not in free driving (car +0x15C neither 0 nor
bit 8), s = its powerup is Stealth (4); d = the xz distance:
- 0..3: unless b, → 6 when d ≤ 225 (0.75·300), else 4; behaviour 5 (FUN_003FC380(…, 5, 0)), +0x10 = FUN_0040B910 of
  behaviour +0x190, +0x220 = 0.
- 4: b, s, d > 1000 or +0x220 > 20 → give up (FUN_00411520: no target, state 2, behaviour 3); d < 150 → 6.
- 5: b, s, or d > 300 with +0x220 > 10 → give up; d < 225 → 6.
- 6: b or s → give up; d > 300 → give up (audio event 0x2A first when the target's vt+0x20 is 0, the player); when
  d ≤ 30, or the target lies in a cone around the cop's velocity (FUN_003FC4B8; FUN_0041C790(DAT_00618BF8 / 180) ≤
  the xz dot of its unit vector and the unit direction — FUN_0041C790 is a cosine of radians (range reduction by π,
  the 1/6!, 1/8!, 1/10! series), so the bound is cos(0.1667) = 0.986, about 9.5°, not 30°), state 7 with behaviour 6 and flags: bit 7 from FUN_004014A0 (the target's wanted record), 0x20
  (0x40 when that is 0), and one of 0x100 (an AI racer target, vt+0x20 = 1 — 0 is a player; or the first tactic),
  0x10, 4 or 1 (the latter without bit 7) picked from the cop's tactic bytes +0x1C6..+0x1C9 (`.rac`
  `CopBehaveAlongside` / `Block` / `Nudge` / `Ram`, race.md) by a draw from the simulation LCG (DAT_006D5550, drawn
  only when the count +0x1CC is 2 or more) % +0x1CC, the n-th set byte (`cop::engage_flags`); for a player
  target the events 0x29 and 0x2C (an AI racer with path type 2: 0x2D). After 5 s (+0x220) with FUN_00400F98 true:
  FUN_00412B78, +0x220 = 0.
- 7: s → give up; b → give up unless FUN_004014A0 is 0, there are fewer than two players (DAT_0061B1E0 +0x28) and
  FUN_0051A050(…, 0) differs from the target (+0x218), which holds. d ≤ 30: the
  target's speed (vt+0x10) below 1 → stay in 7, behaviour 6 with flags 0x24 (else nothing). d > 30 with the target's
  vt+0x20 = 0: inside the cone (as
  above): |car +0x6C| > 0.075 → nothing, else FUN_0057C108 on the cop's body — it sets the body's linear velocity
  (+0x40) and momentum (+0x28 = velocity × mass +0x00), not an impulse — to the normalised half
  vector of its unit velocity and the target direction, of size the target's speed × (1.3 + (2.0 − 1.3)·clamp((d − 30)/30,
  0, 1)); otherwise back to 6 with behaviour 5.
State 9 (the start hold) goes to 1 (FUN_00411418, behaviour 0) once its behaviour reports done or the race clock
passes −0.1; state 3 enters from FUN_00411458 (behaviour 4). The cop path update FUN_00412310 also turns the siren and
lights on in states 6 and 7 (audio.md "Siren"). The behaviours 3..6 the states select and the helpers FUN_004014A0 /
FUN_00400F98 / FUN_00412B78 / FUN_00412CA0 are traced below. Ported in `mc3::cop` and run per step by `CopAi::step`
(`main.rs`): the watch, offence, the transitions (`transition`, `state7`), the helpers (`engagers_before`,
`room_for_cop`) and behaviours 0, 3, 5 and 6 (checklist GU-63 lists what is still interim).

Behaviour selection: FUN_003FC380(path, i, flags) switches only when behaviour i is not already current
(FUN_003FC308), through FUN_003FC3D8 (FUN_003FC420, then +0x174 = i, +0x178 = flags). Behaviour 5 (+0x190, the chase;
constructor FUN_0040B788 on the base FUN_00418F40, vtable 0x631040: +0x08 0x40B818, +0x0C FUN_0040B888 reset, +0x10 /
+0x14 FUN_0040B840 / FUN_0040B878 start / stop (its planner FUN_0040EA88, the path's +0x16C flag), +0x18 FUN_0040BD20
the goal, +0x1C FUN_0040BA58, then base slots 0x4193F0, 0x5C7EC8.., 0x4198F0) owns a route planner +0x154 (a 0x1B8-byte
FUN_0040E830 object). Its goal FUN_0040BD20: no target (owner vt+0x30) → done; the target's heading is its velocity
(vt+0x10) normalised, or its −z row below 1 m/s; with +0x15A clear the behaviour is done (planner FUN_0040E9F0) once
the xz distance is within the target's vt+0x18 range; when +0x159 is set, the target lies within 15° of its own
heading (dot > 0.965926) and the xz distance is below clamp(v² / 21.45792, 1, 80), the goal point is the target's
position led along its heading by −dot·d·v / (v + speed/4) with a 5 % sideways offset, the speed term d / 80 and the
heading the target's. Otherwise, within 80 m: the goal is the target's position, the direction the unit vector to it,
speed factor 1. Beyond 80 m: a remembered goal (+0x15C..+0x170; none when all zero; cleared once the car is within
4 m of it, 3-D) with its direction and speed factor max(0.5, its direction · the car's z row in x-z — FUN_003FC4D8 is
the car matrix +0x28, the z row, not the forward); else, with two or more window waypoints (+0x14 count, +0x18 /
+0x3C, FUN_00244770 mode 1: (x, 0, z)), the first point and the unit direction to the second, the speed factor left
at the caller's 0 (FUN_003FA988); else the edge under the car (FUN_005051A0(DAT_00663418 = FLT_MAX, routing, car)
with DAT_0061B17C = 3 temporarily: only the routing cell holding the car, index (int)(p − min) / (int)cell, its roads'
edges as segments FUN_005027E8; `RoadGraph::nearest_edge_in_cell`): FUN_00506718 takes the roads nearest the car and
the target (FUN_00505750 with DAT_0066E05C = FLT_MAX) and plans with FUN_00506458 (20; `RoadGraph::plan_route_fixed`:
the plan without a heading, then the start road's first link that is neither of the plan's first two put in front
when the plan does not start at the start road, and the end road's first link other than the second-to-last
appended); with fewer than two roads the goal is the edge's midpoint with the direction u to the target; else, when
the edge's unit direction is within 45° (x-z dot > 0.707107) of the x-z direction between the first two roads'
centres (road +0x08), the edge's end vertex and its direction, else its start vertex with the unit direction from
the end back to it; the goal is remembered and the speed factor is max(0.5, direction · z row). Without an edge:
the target, direction u, factor 1. Ported (`cop::chase_fallback`). vt+0x1C (FUN_0040BA58) is the waypoint
mode: no target → done; nothing while the target is within its vt+0x18 range or within
1 + 79·clamp((v·2.2369 − 10) / 90, 0, 1) m (80 m from 100 mph; v the cop's speed, FUN_003FC4C8); else
FUN_0040B960 replans, and with a planned route (+0x188 and +0x18A set) the base window advance (vt+0x34,
FUN_004198F0) runs and, when the window is not done, up to six waypoints (plus the last passed one, +0x114 / +0x118)
go into the path's list with speed scale 1, as the race-route behaviour does.

Chase replan FUN_0040B960: FUN_0040EBD8(planner, the cop's position, its reversed forward, the target's position)
stores them (+0x164 / +0x17C / +0x170), takes the start road FUN_00505750(8 m, the cop's position) with
DAT_0061B17C = 3 → +0x188 (checked by FUN_0040EAC0) and the end road FUN_00505750(DAT_00663670, the target's
position) → +0x18A, and returns whether the end road changed; +0x161 = 0 when the heading is not zero (FUN_0040B960
passes the car's reversed forward, so always: the hookman's FUN_0040B928(1) at the race-to-start never reaches a
plan; the other byte read at 0x40B920 is padding between functions). On a change
the remembered goal is cleared and FUN_0040ED98 plans (FUN_00506800 with the heading, or FUN_00506458 without; 20
intersections into +0x18C, `RoadGraph::plan_route`); with a plan FUN_00408410 builds the planner's route object
(+0x15C, FUN_00407AC0 with 20 nodes): node i = intersection i, its speed scale and speed 1, each linked to the next
(through a race shortcut found by FUN_003DBCD8 when +0x1B4 is set), one lap; FUN_00407D80 resets its walk, the
behaviour's +4 / +0x158 are cleared and FUN_004191B0(behaviour, 1, 1) restarts the window (its only caller with the
third argument set): FUN_004190F8 empties the window and the planner's vt+0x0C FUN_0040EEF8 resets it (FUN_0041A178)
and plans the first node (vt+0x20 FUN_0040F040 with 1); then the window fills (FUN_00419368 until it takes none, at
most 7) under a first-plan test: each take that leaves two or more waypoints drops the first (FUN_00419C30) when the
car's x / z (FUN_003FC4A0) lies farther than max(r0 + 4, r1 + 4) from the segment between the first two
(FUN_0023A648), and the first take that does not ends the test. When the test never ended, every waypoint left is
dropped too, so the window comes out empty when the car is near no segment of the plan, and always for a plan of one
intersection (`AiRoute::chase_fill`). FUN_0040BA58 then runs the path's vt+0x34 FUN_0040E1B8 (vtable 0x631178),
whose window update FUN_004198F0 sets +4 on an empty window, and returns not +4: with an empty window the chase
drives by FUN_0040BD20 (the remembered goal, the edge goals) until a replan. Otherwise the route is driven like a
`.rac` route (`ai_route`: the walk, planner, window and navigator). The engage behaviour 6 (FUN_0040A470 on the
base FUN_00418F08, vtable 0x630F98: +0x0C FUN_0040A4E0 reset, +0x10 FUN_0040A508 enter, +0x18 FUN_0040A5B0 the
goal): enter sets the lead +0x14 = 1, or with flag 0x10 a random 5..15 m (the simulation LCG). The goal (target t,
its heading h = its velocity normalised, or its −z row below 1 m/s; u = the unit xz direction to it, d = the xz
distance) by the flags +8 from state 7:
- 0x60 (when within √200 m): below 10 m/s for a player target audio event 0x25, else 0x26 (for path type 1 only).
- 0x114 (0x100 a player, 0x10 random lead, 4): g = t + h·lead/2; the side term k = −(h · the cop's forward), or
  +(h · forward) when (h.z·u.x − h.x·u.z) > 0; p = (h.z, 0, −h.x). When the target comes toward the cop (h · u < 0):
  with 4 speed 0; else with 0x100 speed 0 and g += 2·k·p; else speed 0.1 with the target's speed as the floor. When it
  moves away: g += 2·k·p, speed 1. Then g += h·50 (without 0x10) or h·lead/2 again (with it); the direction is h.
- 8: FUN_00415438(…, 0) — a cut-off point; with the race's behaviour 1 goal available (path type 3), the goal is
  t + 10·n + 3·s (n the unit direction from the cop to that goal, s its perpendicular on the target's side), speed 1,
  floor 111.76 m/s; +0x10 = not FUN_00415438.
- 2: FUN_00414FC8(…, 1), the same with 8·n + 2·s.
  The two tests (cop position / velocity, target position / velocity; FUN_00415438 called with 0, FUN_00414FC8 with
  1, which skips its random gate) say whether the cop is alongside for a side-swipe: the target's speed at least
  17.88 m/s (40 mph), |cos| of the two velocities at least 0.935 (also above 0.77 / 0.8 when the cop moves toward the
  target's far side), the speed ratio target / cop within 0.95 (0.7 for FUN_00414FC8) .. 1.3, and the target ahead
  along the cop's velocity by 0.5..4 m (−3..0.5 m) and to the side by 0.5..3 m (0.5..5 m); the behaviour's +0x10 is
  the opposite (set while not alongside).
- 1: the goal is t + its velocity (one second ahead), the direction the target's −z, speed 1 unless the cop runs
  against it (u · h < −0.1: 0).
- otherwise: only when the cop is ahead-facing the target (−h · forward < −0.1), the behaviour 5 lead (t led along h
  by its speed, 5 % sideways), speed min(1, distance / 5).
Behaviours 3 and 4 (the cop's give-up and state-3 cruise; FUN_0040CF88 / FUN_0040DCA8 on the base FUN_00418F08,
vtables 0x6310F8 / 0x631138, +0x10 the lane, a road-graph segment): enter picks the lane — 3: FUN_0040CFE8, the
segment under the car (FUN_00501BD8) or, among its road's segments (road +0x2C, count +4) without flag 2 (+0x12),
the one whose start node is nearest; 4: FUN_0040DCE0, among those the segment of the end nodes' links (node +0x18,
count +0x1A) with the fewest route hops to the route's next point (path vt+0x28; FUN_00504D48: the nearest road to
the point, unbounded, then the best plan's length from the segment's road, 0 with no plan, FLT_MAX outside the
routing bounds; below 999999, else the lane is 0xFFFF). The goal FUN_0040D140
(both; done when vt+0x34 says so): the lane's end node; beyond 7.5 m (DAT_00618BA0) the point 7.5 m toward it
projected onto the lane (FUN_00502410 → FUN_00501EB8 position, FUN_005020E0 x-z direction), else the node with its
direction (pulled back by the car's +0x94 + 2 m on a stop node, node +0x1B bit 0). Speed (m/s, the fifth argument,
which FUN_003FA988 stores as the floor +0xE8; the fourth, the scale +0xE4, is set to 0, so the driver's target is the
floor, FUN_00403450): max(min(the edge's +4 · 0.1 + 1.34112, 30 mph), 45 mph) (DAT_00618BA8 / BAC; min.s then
max.s at 0x40D690 / 0x40D698), so always 45 mph; on a stop node nearer than 60 m: 0 within 15 m, else half of
min(45, edge +4 · 0.1) mph. Then the nearest car of the path's neighbour list (+0x224 count, +0x228) ahead within 25 m (5 + 20) and
inside the lane (|cross| < its half extents mixed by heading + the car's +0x90 + 1) makes the goal the point behind it
(its length + the car's +0x94 + 5 m), projected onto the lane, at its speed (0 when it faces the other way).

Ported (GU-63, `cop.rs`). The watch leaves out a local player in Stealth but not an AI racer (FUN_00412538's two loops;
`Candidate::watched`).

Pursuit helpers (the cops are listed at 0x7141E8, count DAT_00618B50; DAT_00618B54 = 3 cops per target; the wanted
table 0x6D4F50, count DAT_00618B58):
- FUN_004014A0(target, cop): how many cops listed before this one are in state 7 on the same target with their car
  in free driving (FUN_003FC520 → vehicle record +4 → car vt+0x34 = 0x5BE2E0: car +0x15C == 0, controls.md) — its
  parity is state 7's flag bit 7, its zero the "first engager" test.
- FUN_00400F98(target): the cops in states 4, 6 or 7 on the target with their car in free driving (FUN_00400FC0)
  are fewer than 3. The watch's player / racer test (vt+0x34) and FUN_00412BC0's are the same car test.
- FUN_00412B78(cop): when the target has a live wanted record (FUN_00401458), FUN_00400E80 calls for backup: audio event
  0x27 for a player target (vt+0x20 = 0), then the listed cops other than the caller, in order, for which FUN_00412400
  holds (state ≠ 1 and the x-z distance to the target below DAT_00618BE0 = 1000 m) are offered the record by
  FUN_00412BC0 until DAT_00618B54 = 3 are on it (the caller counted): true when the cop already chases the record's
  car; else, when its +0x21C is below the record's level, it is not in state 7 and its car is live (vt+0x34), it
  takes +0x218 / +0x21C = the record (audio event 0x28 for a player target) and counts. Ported (`cop::Wanted`,
  `CopAi::take_backup`, `backup_candidates`).
- FUN_00412CA0(cop) (state 2 with +0x1C4, before the reset): picks a player at random (the simulation LCG
  DAT_006D5550 when there are two or more; FUN_004B7138 the count). When the cop is 300 m or more from it (3-D) and
  the race's vt+0xF0(race, player, &point) gives a point (checkpoint races FUN_003F40C8 / frenzy FUN_003F84F0: the
  player's next checkpoint (+0x110 of the 0x140-byte checkpoint, index +0x30 mod the count), the last one once its
  racer has finished; autocross FUN_003F2B50 and the roam / hookman_cruise / follow class FUN_003DEF50: none, so
  cops never relocate in free roam; the destroy class FUN_003E0808: the nearest racer (squared 3-D distance below FLT_MAX)
  whose race +0x1300 byte is clear and not in Stealth (powerup 4) to player 0, over the racer list DAT_00618B68 +8
  (stride 0x470) whose entry 0 is player 0 itself, so one player gets their own position; find_hook FUN_003E8050, paint
  FUN_003EC7F0 not traced; tag FUN_003CFFF0 race.md "Tag"; capture_the_flag / trial / bomb_tag FUN_003E43D0 race.md
  "Capture the flag, trial and bomb tag"; race.md "Race classes"), FUN_00506BE8 routes from the player's road to that point's road (FUN_00505750 with
  DAT_0066E07C = FLT_MAX, FUN_00505B48 with the player's position and forward −z, 20, then FUN_005060A8's full road
  list). From the second road on, each road that is not an intersection (kind 1 / 5): its edges in order, the first
  whose start vertex is within 300 m of the player and end vertex beyond (3-D) and outside every `CopImmune` circle
  (FUN_00401A38: x-z distance² against radius²) gives the spot: the matrix with the end vertex as position and the
  z row the unit vector from it to the start vertex (FUN_002416B0), placed by FUN_003FC5B0 with zero velocity (the
  collision instance moved by vt+0x0C); then +0x218 = the player, FUN_00411520 (give up), +0x220 = 0, and it returns
  1. Ported (`cop::relocation_spot`, `RoadGraph::route_roads` / `expand_route`; one player, so no draw).

**Cop watch** (FUN_00412538, every frame before the state switch; constants from the exe's data, traced 2026-12-06):
- The watch record +0x224: +0x00 the sweep radius, +0x04 the sight radius, +0x08 the sweep rate +0x22C = 2.0
  (DAT_00618BC4), +0x0C the sweep angle, +0x10 a frame count, +0x14..+0x1C the sight point. States 0 / 1: both
  radii 50 (DAT_00618BC8); 2 / 3: 70 (DAT_00618BD0); 4..6: 0 / 20 (DAT_00618BCC). In states 0..3 the centre is the
  cop's position minus 25 (half DAT_00618BC8) along its matrix z row (+0x18..+0x20 of FUN_003FC500); in 4..6 the
  pursuit target's position, or the cop's minus 20·z when the target is 45 m (2·20 + 5) or more away.
- FUN_0040FC70 advances the angle by rate·(1/60) (DAT_00618E20, wrapped at 2π) and puts the sight point at
  (r sin a, 0, −r |cos a|) in the cop's frame (every 128th frame at (0, 0, r)), then offsets it by the centre.
- Candidates (up to 8, +0x1D8 pairs): each player (DAT_0061B1E0 list, FUN_00514528) whose car vt+0x34 holds, whose
  powerup (FUN_002DB4A0, abilities.md) is not 4 (Stealth) and whose position is within the sight radius of the sight point in x / z
  (FUN_0040FE70); unless +0x1C5, each AI racer record (DAT_00618B68, 0x470 bytes, its +0x84 ≠ 3) the same way.
  Racer +0x84 is the path kind FUN_00402700 stores: 1 for a racer (0x4028E8), 3 for a cop (0x4029E8; 6 / 7 for the
  special paths at 0x402850 / 0x402880), so cops never watch other cops.
- With no target (+0x218 = 0) the candidates are taken in order: one whose offence (FUN_004010D8) beats +0x21C
  becomes the target with +0x21C = that offence and is recorded in the wanted table (FUN_004013B8: 16 pairs at
  0x6D4F50, keeping the higher level per car); otherwise one whose wanted record's level beats +0x21C becomes the
  target with +0x21C = its current offence. +0x218 / +0x21C are a (car, level) pair: FUN_00411520 clears both. +0x220
  counts up with a target (1/60 per frame), else (after the selection) 0.
- **Offence FUN_004010D8:** the car's road segment (FUN_00501BD8 on DAT_0061B170; none → 0). Above 100 mph
  (DAT_00618B60 · 0.44704) → 3 (4 for a racer, byte +4). Above 60 mph (DAT_00618B5C) → 1 (2 for a racer). Otherwise
  by the segment's kind (its +0x10 index → FUN_005017E8, byte +1): kinds 0 / 4 offend (1 / 2) when within 10 of the
  segment line (FUN_00502438) and heading along the sum of its two node vectors (+0x0C / +0x14, 0x1C-byte nodes),
  kind 3 when within 10; anything else 0.

All path classes share FUN_003FA988 as vt+0x14 (the per-frame update, below); the racer type uses FUN_00414BF0 as
vt+0x44 (FUN_003FC3D8 when vt+0x34, then FUN_003FC940) and FUN_00414B28 as the hold (vt+0x18). The base constructor
FUN_003F99E8 allocates the navigator +0xA4 (0xB28 bytes, FUN_00408D20), the waypoint list +0xA0 (0x104 bytes) and
nine behaviour objects +0x17C..+0x19C (FUN_0040CE78, FUN_0040E0E0, FUN_0040E500, FUN_0040CF88, FUN_0040DCA8,
FUN_0040B788, FUN_0040A470, FUN_0040B738, FUN_0040B490); the current behaviour +0x170 starts as the first. Not traced
yet: the navigator and the behaviours (the goal itself).

**Path settings from the record** (FUN_00402700; each one falls back to a default when the record's value is
negative, which is its reset value, FUN_003D1148):

| Path | Record (`.rac` key) | Default |
| --- | --- | --- |
| +0x24 | +0x0C `ThrottleLimit` (FUN_003FA2D8) | 1 (the record's reset value) |
| +0x7C | +0x20 `RubberBandMinSpeed` (mph · 0.44704) | DAT_00662840 = 223.69 |
| +0x80 / +0x84 | +0x14 / +0x18 `RubberBandMinDist` / `MaxDist` | 10000 / 11000 |
| +0x88 | +0x1C `RubberBandMinThrottle` | 0.7 |
| +0x8C / +0x90 | +0x24 / +0x28 `RubberBandBehindMinDist` / `MaxDist` | 10000 / 11000 |
| +0x94 | +0x2C `RubberBandBehindMaxThrottle` | 1 |
| +0x98 | +0x30 `OutsideTrafficThresholdSpeed` | 1 |
| +0x9C | +0x34 `OutsideTrafficPenalty` | (kept) |

The `RubberBand` block is read only when `NumUsedRubberBand` is non-zero. A difficulty preset (FUN_003F6018, through
FUN_004CFE50 when one is found) can rewrite these and the race's ahead / behind tables (+0x744 / +0x764, eight
floats each, FUN_003DC378 / FUN_003DC390). The base race constructor zeroes both tables (0x3D2140), and those two
setters have no other caller, so they are 0 without a preset (below).

### The flag, bomb and paint racers (traced and ported 2026-12-20, `mc3::flag_ai`)

The race type picks these path classes before the record's type is looked at. Each resets to behaviour 5 (the chase,
FUN_003FC3D8(path, 5, 0); path +0x10 = its planner's route object) and holds the race at +0x1C0 and a target object at
+0x1C4 (vt+0x30 0x5C8120 and its kin return it). Each update ends with the personality reactions FUN_003FC940.
FUN_00403450 resets only path types 2 / 3 in place when the recovery monitor gives up, so not these or the user race's.

**Capture the flag / trial** (10 / 11; FUN_004131B8, vtable 0x631358, path +8 = 4; init FUN_00413278, reset
FUN_004132C8, update vt+0x44 FUN_00413958). "The point" is the path's own target object +0x1D0 (FUN_0041C310, vtable
0x6312B8) with its position at +0x204, zero rows and velocity, range 0.5.

- One flag (race +0x1394 < 2). Carrying (holder +0x31): the point at the base (race +0x134C, or + 0xC · team when
  session +0x28 ≠ 0), behaviour 5. The flag on the ground (+0x12D0): the point at the flag (+0x1304), behaviour 5. Else
  the carrier (+0x1328): with teams (+0x12C0) and a carrier of its own team, FUN_00413438's rival; otherwise the point at
  the carrier's position, left where it was while the carrier has Stealth (FUN_002DB4A0 = 4). Then FUN_00413360.
- FUN_00413438: over the vehicle list (DAT_0070E584), leaving out Stealth and its own team: the first, or the first later
  one within 100 m (3-D).
- FUN_00413360: the target within 50 m (3-D): behaviour 6 with flags 1 (engage: the target's position one second ahead,
  at full speed for the point, whose heading is zero), else 5.
- Two flags, FUN_00413598 (own = the slot of its team, other = the other). Carrying: the point at base own. Both flags
  on the ground: its own when that is the nearer and more than √40 m from its base, else the other, the behaviour left as
  it is. Own on the ground, the other carried: that carrier unless in Stealth, then FUN_00413438, then FUN_00413360. Own
  carried: when the carrier is of its team, or FUN_00413B38 counts more than one (the flag racers, of its team with
  teams, whose target stands exactly at the carrier and whose distance to it is below 10,000 and below this racer's
  *squared* distance): the other flag when on the ground (behaviour 5), else FUN_00413438; otherwise the point at the
  carrier as above, behaviour 5; then FUN_00413360.
- vt+0x48 FUN_00413D90, after the goal: the way out, +0x220 its time, +0x224 its point, +0x230 looking for a ramp. With
  none running: the target within 50 m (x-z), more than 2.5 m above and steeper than 0.5 starts it for 6 s with +0x230;
  else a recovery give-up (FUN_0040F760) for 17 s. At the start (each frame without +0x230) 13 rays at k · 2π/13, (cos,
  sin) in (x, z), run from the car to 150 m out 1 m higher (vt+0x60, list mask 0xF); the longest gives the point, a hit
  on a normal y of 0.5..0.91 counting as 300 − its distance with +0x230. The goal is cleared (FUN_003FDAE8: speed scale
  1, floor 0) and set to the point, direction the unit vector to it.

**Bomb tag** (15; FUN_0040FED0, 0x631240, +8 = 5; reset FUN_0040FFC8, update FUN_004105B8, two flags FUN_00410328, way
out FUN_00410A68, the same). Differences: the base always + 0xC · team (0 without teams); with one flag the point is set
to the carrier before its Stealth is tested, so it always follows; a carrier of its own team then gives a rival
(FUN_004101C8). With two flags: its own flag whenever both are on the ground; own on the ground and the other carried:
that carrier or a rival; own carried: the carrier (in Stealth the point, looked up every 2 s, +0x220), and with teams,
more than one chaser (FUN_00410810, which now counts this racer too) and the other flag on the ground, that flag.
FUN_00410090 is FUN_00413360 with a nitro request (FUN_003FB8C0) when the target lies within 0.1 rad of the car's
velocity. No shipped bomb tag race has AI racers.

**Paint** (20; FUN_00414460, 0x6313D0, +8 = 6; reset FUN_00414580, update FUN_00414838; no way out, vt+0x48 empty). The
chase runs with its lead off and its done test on (as the user race's) at a target object (vtable 0x631448) on
checkpoint +0x1DC, range its +0x120 (a). The target is dropped once its record has the racer's team. Without one, or
when FUN_003EB4C8(record, team, 0) says it is open and unclaimed again, FUN_004145F8 takes the nearest checkpoint that
is open (not of its team, blink ≤ 0.0001) and unclaimed, else the nearest open one, and claims it (FUN_003EB538: record
+0x0C + team = 1). FUN_003EBDB8, the paint, clears all three claims.

### Push back into the corridor (path vt+0x4C FUN_003FB490 → FUN_003FB6F8; traced and ported 2026-12-20)

The last step of FUN_00403450's normal update, after the driver's inputs and in a recovery mode too. It needs path +0x16C
(1 from behaviour 5's enter FUN_0040B840, 0 from its exit FUN_0040B878; the bomb tag and paint updates store there
whether the car's nitro +0x180 → +0x20 is clear) and the navigator's flag +0xF8, so it acts on chasing cars on a
planned route only. Above 5 m/s (DAT_00618AFC), with the car o = −(path +0x30) in (0, 4] m outside the corridor's wall
(DAT_00618B00 / B04):

- n = corridor vt+0x1C (FUN_005AB530): the normal of the current cell's left wall line when the car is past it (vt+0x20
  with the wall drawn on two cell lengths), else of the right one, unit, turned toward the middle of the next cell's
  edge; none past neither.
- e = −(v · n) − 2 (x-z); only for e > 0 the body gets the acceleration n · min(FUN_005B2580(o, 0, 4, 9.8,
  DAT_00618B08 · 9.8 = 117.6), 0.75 · e / dt) (FUN_0057AFB0).

## Difficulty presets

Traced 2026-12-07; ported (`mc3::difficulty`, `mc3_assets::rubberbanding`).

- **The mediator.** The race set-up (0x3D32D8, outside network play) stores race vt+0xF8's object at race +0x12B0
  and runs its vt+0x28 (the tune load); in career (DAT_00619B00 = 2) it then runs FUN_004C01F8 and the mediator's
  vt+0x34 (the dynamic difficulty). The race start FUN_003DEAB8 (0x3DEC78, outside network play) runs its vt+0x30,
  the apply. By race class (vt+0xF8):
  - the checkpoint classes (0x630770, 0x630B20, 0x630C68, 0x62FEA0, 0x6309D8: types 4..9, 16, 17, 18, 22):
    FUN_003F33A8 → FUN_003F6CA8, `checkpoint` (vtable 0x630900, tune `checkpoint.mediator`); vt+0x30 FUN_003F6D40 =
    FUN_003F6018(this, +0x40, +0x44). Its key +0x40 = FUN_003F68A0 and flow +0x44 = 2 outside career; in career the
    key is the current career race's +0x25 and the flow FUN_004CFDF8's (0 / 1 / 2 by the race's kind).
  - find_hook (0x630120, type 1): FUN_003E5F78 → FUN_003F6B88, `hookmen` (vtable 0x630948); vt+0x30 FUN_003F6BD0 =
    FUN_003F6018(this, the profile's career order +0xABD (vt+0x3C), flow 3). No shipped race has type 1.
  - autocross (0x630628): FUN_003F29A0 → FUN_003F70A8, `autocross` (vtable 0x6308B8), whose vt+0x30 FUN_003F7138
    returns.
  - every other class: FUN_003D3640, a bare 16-byte tune object, whose vt+0x30 does nothing.
- **The key outside career** (FUN_003F68A0 → FUN_004C3330(career +0x24, session +0x120, the player's car config)):
  the config's vehicle-list entry (FUN_004AF820; none → the profile's +0xABD) with `AiCORangeStart` s (+0x10, s16,
  default 0) and `AiCORangeEnd` e (+0x0F, u8, default 0xFF), and the config's upgrade u = max(+0xDC, 0) / 100 (s8,
  set with +0xDD by FUN_004ADD20; the config reset stores −1, 0x4ADCB8): s < e → min(floor(s + (e − s + 1)·u), e),
  else max(ceil(s + (e − s − 1)·u), e); then at least 0. A stock car (upgrade unset) keys at max(s, 0).
  The arcade field selection and race preset both take the selected garage slot's signed rating.
  A showroom choice or a legacy slot without a rating supplies -1.
- **In career** (traced 2026-12-08): the key is the current race record's `CareerOrder` (+0x25, FUN_004C7D28 the
  current open race) and the flow FUN_004CFDF8's: `SideQuestIdx` (+0x06) set → 1; else a task's race (`TaskType`
  +0x1E, FUN_004C9E28) or a hookman's (+0x05 ≠ −1) → 0 (`MainFlow`); else 2 (`FillerRaces`). After FUN_003F6308,
  FUN_003F6018 runs FUN_003F6418 (below). The set-up's vt+0x34 (checkpoint FUN_003F6D60) sets the record's difficulty
  once and the throttle scale +0x3C through FUN_003F65B8 / FUN_003F6628 / FUN_003F68F8, which also re-level the AI
  opponents' upgrades: open as GU-95. The mediator tune's loader FUN_003F69F8 reads `SpeedToDifficultyFudgeFactor`
  +0x10, `RubberBandingDifficultyIncreaseMapping` +0x14, `…DecreaseMapping` +0x18, `LowestAllowedRubberBanding`
  +0x1C, `HighestAllowedRubberBanding` +0x20, `LowestAheadMultiplier` +0x24, `LowestBehindMultiplier` +0x28,
  `LowestMaxThrottleMultiplier` +0x2C, `FailSafeFadeInStart` +0x30, `FailSafeFadeInDuration` +0x34,
  `FailSafeFadeInStartLowerCap` +0x38 (defaults FUN_003F5F50: 1, 1.5, 1, 0.3, 0.8, 0.9, 0.85, 0.95, 2, 2, 3; +0x3C
  0.5); the checkpoint class adds `MinDistanceAheadForNoPenalty` +0x48 (FUN_003F7058). FUN_003F6418: lo =
  max(`TargetRetryScore` × +0x30, +0x38), t = clamp((`RetryScore` − lo) / (`TargetRetryScore` × +0x34), 0, 1);
  `MinThrottle` ← × (1 + (+0x24 − 1)·t), `BehindMaxThrottle` with +0x28, `ThrottleLimit` with +0x2C. Ported
  (`difficulty::career_preset`).
- **The score** (traced 2026-12-08): the mediator is also the career's score object: the set-up (offline, career)
  stores it at the root's +0x1C (FUN_004C01F8). The career's first event after a race (FUN_004BFD60: root state 4,
  the last event −1) sets its +0x0C to the result (FUN_004CA9B8) and FUN_004C24D8 adds its vt+0x38 to the race's
  `RetryScore`. vt+0x38: the base FUN_004CA940 (the bare object and autocross) 1 → 1, 3 → 0.8, else 0; hookmen
  FUN_005C7AA0 = DAT_0066C9A8 = 0; checkpoint FUN_003F6DE0: a place factor f = 0.6 / 0.8 / 0.9 for the player's place
  (racer +0x10) 1 / 2 / 3 unless it equals the racer count (DAT_0070E584 +0x28), else 1; e 1 → f (× DAT_0066C9AC =
  1); e 0 → with +0x48 (`MinDistanceAheadForNoPenalty`, 250) > 0, 0.6 · (1 − clamp(n / +0x48, 0, 1)), n the smallest
  |path +0x1C| over the AI racers (FUN_003F6FD8, from 1e8; FLT_MAX once no player races, so a finished win scores
  0); e 3 → f · clamp((race clock + 5) / 25, 0, 1) · 0.9 when the clock (race state +0x0C) is ≥ 0, else 0; others 0.
  Ported (`difficulty::Mediator::score`, `App::race_score`).
- **The lookup** FUN_004CFE50(table session +0x18, key, flow): the flow's records (+0x0C + flow × 0x0C, 0x6C bytes,
  sorted by their u8 career order); none → nothing applied. The lower bound b (first record whose key is not below
  the key, comparator FUN_004D09B0) past the end gives the last record, at the start the first; otherwise each of the
  26 floats is blended from the previous record a by (key − a) / (b − a).
- **FUN_003F6308** scales `ThrottleLimit`, `MinThrottle` and `BehindMaxThrottle` by 2 × mediator +0x3C, clamped to
  0..1. +0x3C is 0.5 from the base constructor FUN_003F5F50 and is rewritten only by FUN_003F68F8 (from FUN_003F65B8,
  the career's vt+0x34 paths FUN_003F6D60 / FUN_003F6C10), so outside career it is a clamp. In career FUN_003F6418
  then fades the three toward × `LowestAheadMultiplier` / `LowestBehindMultiplier` / `LowestMaxThrottleMultiplier`
  by the profile's retries (FUN_004C9998, `FailSafeFadeIn*`).
- **FUN_003F6018** writes, for each AI racer (FUN_003D9FE0 of them, racer list DAT_00618B68 → +0x78 the path):
  `ThrottleLimit` → path +0x24 (FUN_003FA2D8) as it is; `MinSpeed` +0x7C, `MinDist` +0x80, `MaxDist` +0x84,
  `MinThrottle` +0x88, `BehindMinDist` +0x8C, `BehindMaxDist` +0x90, `BehindMaxThrottle` +0x94,
  `OutsideTrafficThresholdSpeed` +0x98, each its default (DAT_00662828..) when negative; `OutsideTrafficPenalty`
  +0x9C only when not negative; the racer's race record +0x0C..+0x34 gets the same values. Then the race's +0x744[i]
  = `AheadDistOffsets`[i] and +0x764[i] = `BehindDistOffsets`[i].
- The shipped `FillerRaces` has career orders 1 and 200 (throttle limit 0.75 → 0.95, min throttle 0.6, ahead window
  20..65 m, behind 5 → 0..15 m, min speed 60 → 80 mph), so every shipped checkpoint race outside career runs with a
  preset, which replaces the `.rac` record's rubber band.
- **The outside-traffic penalty** FUN_003FB4B0 (FUN_003FA988 step 4, after the rubber band): with the lead +0x1C (d,
  without the place offsets) above −(view 0's circle 2 radius: the traffic graph's view regions DAT_0061B170 +0x5C,
  FUN_004FFFE0(0) +4 → +0x20; 350 m by default, traffic.md "Spawn road lists") and the car's speed (+0xB0) at least
  0.44704 · the transmission's `High` (mph; car +0x14 → +4 → +0xC) · +0x98, the cap +0x28 ·= +0x9C when the car's
  (x, z) (FUN_0051B808's matrix) is inside no local player's circle 2 (region vt+0x1C 0x501260: distance² ≤ r²).
  The path's set-up stores +0x9C = 1 (0x3FA274), so a record without a value changes nothing. Ported
  (`RubberBand::outside_traffic`, the player's view centred 1.5 s of travel ahead, `traffic::view_centre`; only the
  player's view is tested, as the traffic port has one view).

## Behaviours and route following (FUN_003FA988, path vt+0x14)

The path keeps nine behaviour objects in slots +0x17C + 4·i. FUN_003FC308(i) returns slot i, and FUN_003FC420 /
FUN_003FC3D8(path, i, arg) switches the current one (+0x170): the old one's vt+0x14 (leave) runs, the new one's
+8 = arg, then its vt+0x10 (enter) runs, and +0x174 / +0x178 = i / arg.

| i | Slot | Constructor | Behaviour vtable | Role (from use) |
| --- | --- | --- | --- | --- |
| 0 | +0x17C | FUN_0040CE78 | 0x6310C0 | stop: the goal is the car itself, speed 0 (vt+0x18 FUN_0040CEB8) |
| 1 | +0x180 | FUN_0040E0E0 (base FUN_0040C978) | 0x631178 | the race route (vt+0x1C FUN_0040E178) |
| 2 | +0x184 | FUN_0040E500 | 0x6311B8 | the `PreRacePath` (record +0x68, FUN_003D1238; no shipped race has one) |
| 3 | +0x188 | FUN_0040CF88 | 0x6310F8 | |
| 4 | +0x18C | FUN_0040DCA8 | 0x631138 | |
| 5 | +0x190 | FUN_0040B788 | 0x631040 | |
| 6 | +0x194 | FUN_0040A470 | 0x630F98 | |
| 7 | +0x198 | FUN_0040B738 | 0x631008 | |
| 8 | +0x19C | FUN_0040B490 | 0x630FD0 | |

At the start (the hold FUN_00414B28: with the current behaviour the pre-race one, once it reports done or the clock
passes −0.1) the racer switches to behaviour 1, path +4 = 1. FUN_003FD030(arg, path, k, …) is the timed switch by
action k (jump table 0x6628B0: k 0/1 → behaviour 6 with arg 2 / 8, 2 → 7 with 16, 3 / 6 → 8 / 6 with 0, 4 → +0x131 = 1,
5 → FUN_003FD9D8(path, 1), 7 / 8 → +0x133 = 1 / −1, 9 → FUN_003FCF28(4.0)); +0x1AC = k (11 = none, FUN_003FCEF0
restores behaviour +0x174 when the timer +0x1B0 runs out or vt+0x2C reports done). The racer's vt+0x44
(FUN_00414BF0 → FUN_003FC940) runs the personality reactions (`RamsPlayer` …, bytes +0x1A0..+0x1A7: −2 players, −3 /
−5 / a racer index for opponents, within 50 m; path vt+0x50..+0x60), vt+0x64 (FUN_00415C70: the slipstream turbo,
FUN_003FD740), FUN_003FD2A0 (stuck: action 7 after FUN_003FD130's 0.75..30 s test) and vt+0x6C (FUN_003FD8F8:
action 9 below 10 m/s in certain cases).

**Per-frame update FUN_003FA988:**
1. Unless +0x130 is set, only when the racer may run (FUN_00402388); the +0x13C timer.
2. Navigator flag cleared (navigator +0xB00 → +0xF8 = 0), goal record +0xA8 reset (FUN_003FA290).
3. With a current behaviour: its vt+0x1C(waypoints +0xA0, &speed) fills the waypoint list.
   - True: the speed scale +0xE4 = that speed (the race route, vt+0x1C FUN_0040E178 → FUN_0040CB68, writes 1.0 whenever it fills the list) (·0.75 when the car's powerup, FUN_002DB4A0, is 5: Disruptor), +0xE8 = 0; the
     navigator FUN_003FB968 steers through the waypoints. With a route (+0x10, FUN_004089D0) and conditions on the
     navigator (+0xB0A, +0x384, +4 ≤ 3), FUN_003FBC90 moves the goal sideways clear of cars near the last waypoint.
   - False: vt+0x18(&goal, &dir, &speed, &floor) may give the goal directly; otherwise FUN_003FB670 sets the goal
     to the car (speed 0).
4. The rubber band (below), the global throttle scale FUN_003FB618 (DAT_00619B0C), FUN_003FB4B0 (+0x28 ·= +0x9C,
   the outside-traffic penalty, when off the road network above +0x98 · the engine's top speed), FUN_003FDA50.
5. When the navigator ran, +0x30 = its spline's vt+0x18 value; at ≥ 0.5, with the wheels in contact, +0x34 = 1 and
   +0x40..+0x6C / +0x70 / +0x78 copy its reference frame and direction.
6. +0xEC = the goal (FUN_003FB6D8); vt+0x34 → FUN_003FB2B8.

**Race route behaviour (1):** vt+0x1C = FUN_0040CB68 then FUN_0040E2B8. FUN_0040CB68 runs vt+0x34 (FUN_0040E1B8 →
FUN_004198F0) and, unless done (+4), copies up to six waypoints (+0x18, 0x24 bytes each, count +0x14; plus the
last passed one +0x118 when +0x114 is set; each advance FUN_00419C30 copies the window's first waypoint to
+0x118, sets +0x114 = 1 and stamps +0x13C with the clock; the reset at 0x41913C clears +0x114) into the path's list +0xA0 (count +0x28, entries from +0x2C) with speed
scale 1. FUN_004198F0 drops reached waypoints from the front (FUN_00419C30; reached when within the waypoint's
radius +0x10 in x / z, or for the first when the car passed the segment to the second, FUN_0023A648) and refills the
window up to seven from the route planner +0x10 (FUN_00419368 → FUN_0041A8E0, then planner vt+0x10). FUN_0040E2B8
is the stall respawn: with +0x158 set, after the first advance (+0x13C ≥ 0, the race clock stamped by
FUN_00419C30 on every advance), once the clock passes +0x13C + the timeout +0x15C with two or more waypoints in the
window, the racer respawns unless a player is within 150 m (DAT_00618BC0 = 22500) of the racer or of the second
waypoint; the count +0x160 goes up, path +0x34 = 0, path vt+0x40 (FUN_003FC588 → the behaviour's vt+0x20,
FUN_004193F0) runs and +0x13C = the clock. The timeout (FUN_0040E1B8, set on each advance or while negative) is
clamp(0.09 (DAT_00618BB4) · the distance to the first waypoint, 8, 35) s, or 100000 with an empty window.
FUN_004193F0 places the car (FUN_003FC5B0 → FUN_002DD2B8) at the first waypoint (one in the window, identity
orientation), the second facing away from the first (two), or the second facing the third (more), on the ground
found by a ray from 100 m down to −30 m (the waypoint's y = 0 without a hit), 1 m above it; with path +0x34 set it
uses the matrix stored at path +0x40 instead (and clears +0x34). FUN_003FC5B0 places the car with FUN_002DD2B8, moves
its collision instance (collision vt+0x94) and sets the linear velocity (zero); the AI driver is not reset.

**Reset point** (car +0x80, the angles +0x8C): FUN_004198F0 also moves it. On each advance, before the last waypoint
goes and with a passed waypoint kept (+0x114) that is an intersection (its kind +0x21 = 0, 0x419B5C), unless the path is a hookman's (type 2): the point takes the one stored at
+0x144 (FUN_005611D8, y 0; the angles 0 through FUN_005611F8) when +0x140 is set, then +0x144 = the last passed one
and +0x140 = 1. So it is the intersection before the last one passed, which on a route of long shortcuts can be a
kilometre or more back. The car goes
there, as it is (no look for the ground), when a wreck ends in fluid and when the recovery monitor gives up (both
FUN_0025D978). Checked on the PS2 (Sumida Bridges, 2026-12-22): each racer's point went from its grid place to the first
waypoint (496.1, 0, −465.0) between 8.1 and 9.4 s, and the sunk ones came back there. In Super Joy
(`ordered_easy02_superjoy_race01`) it moved three times in 250 s: (16, 260) at 21.5 s, (−580, 500) at 74 s, (−1761, −342) at 171 s. Until 2026-12-22 the port left the car
where it was in both cases.

**Missed checkpoints:** FUN_004033A0 adds 1 to racer +0x100 when the route's respawn count +0x160 (kept at racer +0xFC)
changes. In an ordered race (FUN_003F4590) a racer hits any checkpoint at most +0x100 past its next one; the ones between
count as passed (FUN_003F3A40) and +0x100 goes to 0. In an unordered race (FUN_003F47D8, FUN_003F3B28) the last checkpoint
opens once at most +0xFC others are missing, and taking it passes them all (FUN_003F3B70).
`RaceProgress::opponent_ordered` / `opponent_unordered`.

The route planner (0x160 bytes, FUN_0040EEA8 on the base FUN_00419FC0, vtable 0x631218 at +0x158) holds the `.rac`
`Route` (record +0x50, FUN_00408050) and is not traced yet.

**Route walk** (the `.rac` `Route`, record +0x50; FUN_00408050 reads it into a 0x30-byte object with n + 2 nodes
of 0x58 bytes):
- Node fields: +0x00 the intersection (a road index), +0x02 the flag, +0x04 / +0x08 two floats, +0x0C the scale
  (value · 0.01, or 1 below 0.01), +0x10 the speed (mph · 0.44704, or 1 below 0.01), +0x14 the edge count, and from
  +0x18 up to eight edges of (f32 weight, s16 flag, u16 target).
- Edges from −1 start at node n; edges to −1 end at node n + 1. The route's laps (+0x14) are replaced by the race's.
- Reset FUN_00407D80: the current node is n when that has edges, else node 0; laps left (+0x16) = laps − 1.
- Next FUN_00408AE0: r is a draw from the shared LCG (DAT_00618B98 = −1, so the draw is used).
  - A node with no edges, or with laps left and only an edge to the end, starts the next lap: laps left − 1, then
    the start node's single target, or else node 0. When node 0 is the same intersection as the current node, the
    choice is made again from node 0.
  - Otherwise the edge is chosen by subtracting the weights from r until r ≤ 0, or the last edge is taken.
  - The taken edge's flag is the index of a race `Shortcut`, −1 for none.

**Route planner** (FUN_0040F040 → FUN_0041A258 → FUN_0041B3F0):
- Each route step produces segments (0x2C bytes): the shortcut (type 2) when the edge had a flag; the road linking
  the previous intersection to this one when there is one; then the intersection itself.
- The linking road is FUN_00506D00: the roads linked to the first intersection whose own links include the second
  (at most eight); the planner's vt+0x14 (0x5C8268) takes the first.
- Segments (0x2C bytes at planner + i · 0x2C: +0x00 the ring start, +0x02 the count, +0x03 the cursor, +0x05 the
  type, 1 road / 2 shortcut, +0x10 the road) run to +0x138; +0x134 is the current one. The slots +0x140 (three) hold
  each planned step's intersection segment and +0x13C their count. FUN_0040F040 (planner vt+0x20) emits the current
  node on its first call, then walks on (FUN_00408AE0) while slot +0x148 is −1 (FUN_0041A698) and the walk has more
  (FUN_004089D0: a current node with edges, or laps left). The window's take FUN_00419368 reads the current
  segment's waypoint at its cursor (FUN_0041A8E0), then calls planner vt+0x10 FUN_0040EF70: plan (vt+0x20 with 0),
  then step the cursor (FUN_0041A948 → FUN_00419F78, moving through exhausted segments by FUN_0041A6C8). Entering a
  road segment whose road is an intersection (kind 1 / 5) or missing shifts (FUN_0041A768): the segments before slot
  1 go, the slots move down, the last becomes −1, so the next take plans one more step. A new step's segments are
  emitted from the previous slot + 1 (its first flagged when following an intersection).
- The walk starts on the route's start node when it has edges (FUN_00407D80). A start / end node has road −1, so
  FUN_00408A00 gives no road and the step is roadless (FUN_00419E98: a segment with no waypoints). With two slots
  filled (+0x13C == 2), FUN_0041A258 skips a roadless segment 0 (FUN_0041A6C8 + FUN_00419F78, twice when needed), so
  the cursor starts on the next step's first waypoint. The end node is roadless too: FUN_0041A258 first appends the
  taken edge's shortcut segment (FUN_00419EC8), then the roadless one, so an edge to the end with a shortcut (the run
  back to the finish on most circuits) is driven. (Fixed 2026-12-22: the port had dropped that shortcut, and on the
  last lap the racers stopped at the last intersection.) Of the shipped races' 3801 routes, 780 start on an edged node.

**Lap shortcut** (FUN_004086A0, from the race set-up 0x3D554C, laps > 1 only):
- The lap's last node is the last of 0..n with no edges or whose first edge leads to the end node (n + 1); the lap's
  first node is the start's first-edge target, else node 0.
- With `RedoStartCutOnLap` and a start with edges: the last node's first-edge flag and the start's first-edge flag
  when the last node leads to the end, else (the start's flag, −1). Otherwise (the last node's flag, −1) when it
  leads to the end, else none.
- FUN_003DB6B0 joins the two shortcuts' nodes into a new race shortcut (source the first's, destination the
  second's) and stores its index at route +0x08; FUN_00408AE0 returns it as the edge flag on wrapping to the next lap.
  The shipped races hold 159 such cuts, all on `RedoStartCutOnLap` routes, none with a −1 first shortcut.
- Each segment emits waypoints into a 200-entry ring (+0x154) through FUN_0041A9C8. A waypoint within 8 m of the
  previous one is dropped. One more than 1000 m away first gets a midpoint, with radius the smaller of the two, the
  previous one's scale and speed, and the new one's kind.
- Intersection (road kind 1 / 5, FUN_0041B5A8; waypoint kind 0, the route node's +2 as its stop flag, set on 23 of the
  shipped nodes): one waypoint at the road's centre +0x08, with radius and half width
  road +0x18 / +0x1C and direction road +0x10 / +0x14 (FUN_00419DC8 copies road +0x08..+0x1C into the slot, and
  FUN_0040F210 copies those 24 bytes into the waypoint). The road constructor FUN_00504090 sets the
  direction to (1, 0) and the file record (FUN_005042F8) has none, but the city's `.override` (locations.md) replaces
  centre, direction and radii of most intersections (corrected 2026-12-22; the port had used the graph's radii, 45 m
  where the game has 19, and cut corners past checkpoints). Checked: all 382 San Diego roads equal the game's memory.
- Road (kind 0 / 4, FUN_0041C098 → FUN_0041BC90 → FUN_0041B760):
  - The junction sets are the vertices shared by an edge of the previous road and an edge of this one, and likewise
    with the next road (FUN_0041B0D0: vertex 0 excluded, at most 12).
  - The road's vertices are flagged (vertex +0x1B bit 4, FUN_0041ABF0). Lanes are walked depth-first along
    outgoing edges through flagged vertices (FUN_0041B248, at most 32 deep): from each entry vertex to the exit set,
    and from each exit vertex to the entry set, reversed.
  - For each step of the shortest lanes, one waypoint at the average of those lanes' vertices. Its radius is
    max(5, spread / 2 + 5), where spread is the diagonal of their x / z bounds; it gets the route node's scale and
    speed and kind 1.
- Shortcut (FUN_0041B648): nodes 1.. of the `Shortcut` (FUN_003D17F0: +0x04 x, +0x08 z, +0x0C width = the radius,
  +0x00 the stop flag, +0x18 scale), kind 2.

**Waypoint record** (0x24 bytes, reset FUN_0040F318): +0x00 x, +0x04 z, +0x08 / +0x0C the direction (x, z), +0x10 the
reach radius, +0x14 the half width, +0x18 (1.0), +0x20 a stop flag (ends the reach scan), +0x21 the kind (2 =
widened; others narrowed by 0.75).

**Navigator** (0xB28 bytes, FUN_00408D20, vtable 0x630F80, a corridor class FUN_005A8B18): FUN_003FB968 sets
the speed scale (FUN_003FA2E0), then FUN_00408FE0(speed, AI tune +0x08, navigator, position, direction, vehicle,
waypoints). On a new waypoint list FUN_004097B8 builds the corridor: for each waypoint the two edge points at ±w
across the bisector of the legs in and out (w from the half width +0x14, the width +0x10 and the turn, −0.75 unless
kind 2; the first widened by min(0.3 w, 1)), stored by FUN_005A8CD0 in 0x10-byte cells. The car's cell is found by
point-in-quad tests (FUN_005A8F70 / FUN_005A9088 / FUN_005A9260); the spline object +0xB00 (0x138 bytes,
FUN_005B3EB0, vtable 0x630F48) plans through it (vt+0x2C), and its result goal (+0xFC) becomes the path's goal
+0xA8 with +0xE4 = path +4. Up to three nearby players and racers (midpoints, FUN_00409640) push the spline apart
by 0.18 / d within 6 m (FUN_004092B8 → vt+0x1C). FUN_004092B8 (traced 2026-12-06): clears the goal record's +0x11C /
+0x120 (−1, 0), runs the plan (spline +0x58 vt+0x18); without a plan (+4 ≠ 1) FUN_0040A3D8; with the second spline
+0xB04 active (+0x24) it plans that too (+0xB08 done, +0xB09 = its +4 = 1) and then sets +0x11C = the distance between
the two splines' positions and +0x120 = FUN_005B3C40's value. With a plan, each stored midpoint p (+0xB10, count
+0xB0C) at d = max(|pos − p| (x / z), 1.75) < 6 adds unit(pos − p) · 0.18 / d; the average goes to vt+0x1C =
FUN_005B3D50(7.0, −1.0, spline, push), which (with k = spline +0x18 when its argument ≤ 0) calls the corridor's
vt+0x7C(radius +0x14, k, 7.0, 10.0, corridor, …, the side point +0x28 / +0x34 / +0x08, push) and, when that gives a
new radius, rebuilds the goal (vt+0x28 FUN_0040A0C0). The corridor's vt+0x7C is FUN_005B0900 (2026-12-06, partly): it rebuilds
the arc goal (FUN_005B23F0) and, when the goal is inside the corridor (a branch flag the decompile loses), moves it
by the push projected on the goal's normal, its length L limited against the nearer wall (vt+0x28 / vt+0x2C at the
goal, and at the goal + 0.01 along the push): with w the wall distance and a = 7.0, when w ≤ a + L the move becomes
(w > a: w − a, L − (w − a), f = 1; else f = w / a) d + (f − expf(logf(f) − L / a)) · a (FUN_0041D060 / FUN_0041CE18 =
logf / expf); outside, the goal moves 0.7 · L along the push. The new radius is the circle through the moved point
tangent to the heading (FUN_005B2BE0, ahead only). Its arguments (Ghidra's listing, `tools/ghidra/scripts/ListingAt.java`, which
decodes the `ldl` / `ldr` copies): f12 radius, f13 k, f14 7.0, f15 10.0; a0 the corridor, a1 / a2 / a3 the outputs
(goal record, radius, k = f13), t0 the position, t1 the direction, t2 the side point, t3 the push. The branch is
FUN_005A8E78 on the current cell (inside: the wall-limited move; outside: the 0.7 move, only with current cell 0
and FUN_005A9088 true: the point behind cell 0's start line, on the side away from cell 1). The midpoints:
FUN_003FB968 resets the list (FUN_00409638) and adds each local player's midpoint with this car and every other
racer's position (DAT_00618B68), FUN_00409640 keeping the three nearest (the farthest by x / z replaced when the new
one is nearer, compared in 3-D). Ported (`NavView::side_push`, `main.rs` drive). A second spline +0xB04 handles leaving the corridor (+0x384,
+0xB0A). Not traced yet: the corridor and spline classes (0x5A8000..0x5B4000).

**Second spline +0xB04 (traced and ported 2026-12-06; GU-54).** It plans the corner *beyond* the corridor's
current reach and is what makes a racer brake for it:
- Set up by FUN_00408FE0. A new waypoint list runs FUN_00408F28, which clears +0xB08, +0xB09 and +0xB0A, sets +0x384
  and resets both splines (vt+0x0C FUN_00409FE8 → FUN_005B3F18 → FUN_005B3990, which clears the active flag +0x24).
  While +0x384 holds, the first frame the car is inside its current cell (FUN_005A8E78) runs the main corridor's
  vt+0x88 and clears +0x384; +0xB0A = whether vt+0x88 found a start. Before that frame, an active second spline is
  reset again. So nothing is planned from an earlier list's corner (corrected 2026-12-22; the notes had the object
  kept across lists).
- vt+0x88 (FUN_005AEA98, `spline::second_start`): vt+0x78 (FUN_005AFE98, snapped to the midline) gives the corner's
  edge point and side, else none. Cell i = the segment nearest that point (FUN_005A9260), + 1 past half way
  (FUN_005A93F8 > 0.5); none unless 0 < i < count − 1. With E(k) cell k's edge point on that side (the second with
  the side flag, else the first), d1 = unit(E(i − 1) − E(i)) (back along the edge: 0x5AEB94 / 0x5AEBEC) and d2 =
  unit(E(i + 1) − E(i)), each (1, 0) below 1e−12; the direction is unit(d2 − d1), so forward along the edge, halfway
  between its two segments (corrected 2026-12-22: d1's sign was reversed, which faced the plan across the road). The point is the edge point moved min(0.1·w, 0.5) toward cell i's other
  edge point, w = the cell's width.
- The second spline then starts there (vt+0x2C = FUN_005B4028 → FUN_005B3A48: position (x, 0, z), direction, speed
  +0x40 = 0, two-wheel 0, +0x24 = 1, radius +0x14 = 0). Its cell is FUN_005A9260 of the point (+1 past half way),
  and FUN_005B3B78 gives it that cell and frame.
- FUN_004092B8 after the main plan resets the goal's +0x20 = −1 and +0x24 = 0. With a main plan (+4 = 1) and the
  second spline active, it plans that too, once per list (+0xB08, set only then; +0xB09 = its +4 = 1). While +0xB08 and +0xB09
  hold, even without a main plan, the goal gets +0x20 = the distance between the two splines' positions and +0x24
  = the second spline's radius. Both positions are (x, 0, z), so the distance is the x / z distance; the radius
  comes from FUN_005B3C40, which returns +0x08 (side point), +0x14 (radius) and +0x18.
- FUN_00404778 then caps the target speed at FUN_00404648(|+0x24|, +0x20) = u + a·x with u = coef·√r·0.44704. That
  is the speed from which slowing at a reaches the corner speed in the distance: v² = u² + 2·a·d
  (`ai_driver::brake_speed`).
- Without a main plan (+4 ≠ 1), FUN_0040A3D8 takes the goal from the corridor's vt+0x90 (FUN_005B0DC0, read from its
  instruction listing 2026-12-06; `spline::fallback_goal`) into the goal record: the point → +0xFC (FUN_0040FBB0),
  the direction → +0x108 / +0x110 with +0x10C = 0.
  - M1 = the middle of cell current + 1 (corridor +0xC the current cell, +8 the count), b = mid(current) − M1, w =
    cell current + 1's width.
  - The point: FUN_005B12C0(k, car point, M1, b) with k = w/2 · 0.70710677 − 1.5 (negative → 0). With u =
    unit(b.z, −b.x), it is the closest point to the car (FUN_00239DE8 / FUN_00239EA8, clamped to the ends) on the
    cross segment M1 − k·u → M1 + k·u.
  - The direction: 0.45 · unit(mid(current + 2) − M1) ((1, 0) below 1e−12); with fewer than three cells from the
    current one, 0.45 · −unit(b). Its length stays 0.45 in the goal record.
  - The function also turns a normal of b toward cell current + 1's edge vector (first − second, negated without
    +0x389) but never reads it.
- Corridor orientation (resolved 2026-12-06). The corridor's vt+0x08 (FUN_005AB120) runs on each new list. It
  copies the navigator's cells (vt+0x0C of its cell array +4, with the navigator still in a1) and orients them
  (FUN_005A9780), then sets its cell and frame (vt+0x10).
  - FUN_005A9600 is true with fewer than two cells, or when n·second(0) ≤ n·first(0), where n = (d.z, −d.x) and
    d is the first segment's midpoint step.
  - Otherwise every cell's two edge points swap (FUN_005A8CD0 both sides).
  - So the first edge lies on n's side (+x for travel along +z), where the funnel (FUN_005A9C28) narrows from.
    FUN_004097B8 alone builds it on the other side.
  - Before this was ported, the funnel's bounds crossed on its first step and it found no corner: no second
    spline, no target arcs. With it, the Bucktown racers' second spline starts at each list, and the cap counts
    down to each corner (`Corridor::orient`).
- Checked against the PS2 (PCSX2, 2026-12-22; Super Joy, ordered_easy02_superjoy_race01, five SRT-4 rivals at upgrade
  0.01, midnight, clear). 142 second plans were read with their inputs (the corridor +0x744's cells, the spline's
  position +0x28, direction +0x34, cell +0x44) and results (+0x14, the candidates +0x5F..+0xD8). The port's `plan` gives
  the same radius within 2 % for 139; the other three are each the first reading after a list change, and other
  readings at the same places agree. This found that the plan's own queries of the turn side (vt+0x44 / vt+0x48)
  must read +0x388 after the vt+0x0C update at its start (73 of 142 agreed before), and the three corrections above.
  Driving the race in the port then gives the same radius at 90 of the 92 starts both games used.
- Effect: every racer had braked for a corner that was not there (a planned radius of 8..35 m where the game has
  60..3000 m). With the same cars the port's five racers pass (−1777, −334) at 77..80 s (PS2 68..79 s; 83..85 s
  before) and (186, −964) at 145..149 s (PS2 130..145 s in two runs; 158..162 s before).

**Powerup use** (corrected and ported 2026-12-08, `powerups::ai_roll` / `ai_stuck`, `Game::ai_powerups`). The racer
step FUN_003FC940 (its param the path object; +0xC the racer) works on the vehicle record's powerup holder (+0x44;
abilities.md "Powerup holder": +0x3C the held type, 16 = none, the per-type objects DAT_00618ADC +0xC [type] with +0
the type and +0xC `Shootable`):
- Past 5 s of race clock (race state +0xC), for each local player (FUN_004B7138 count, FUN_00514528(i)) and then each
  AI racer other than itself (DAT_00618B68, stride 0x470) within 50 m in x / z whose holder's effect is not Stealth
  (FUN_002DB4A0 ≠ 4): after the reactions (vt+0x50..+0x60), unless the race is a team one (racer +0x84 == 3 or
  DAT_00619B10 +0x24) and the car is on the racer's team (other +0x30 / +0x40 == racer +0x40), FUN_003FD6C0 runs while
  no action is pending (path +0x133 == 0): FUN_003FD3F0 → < 0 action 7, > 0 action 8 (FUN_003FD030(0, path, a, car)).
- FUN_003FD3F0 needs the holder able to fire (a held type, no shot +0x78, no effect +0x80) and the timer +0x164 at
  least 0.75 s. FUN_003FD2F8(car position (matrix +0x34), racer velocity +0xDC, the other's position): with the
  velocity's x / z unit vector, 0 unless the other is less than 10 m along and 4 m across; −1 ahead (along ≥ 0), 1
  behind. The chance:
  - 0 for 0 or a type that is not `Shootable`; ahead 2.5 % (0 below 1.5 s); behind 5 %;
  - Ice / Reverse Steering (1 / 2): 0 while −(car z row (matrix +0x28) · path +0xD4, the goal's road direction) >
    0.98, except Ice at 5 % with the driver's brake (+0x10) at least 0.98;
  - Stealth / Shield / Pulse (4 / 6 / 11): 5 %;
  - Go (9): 0 unless behind.
  A draw of DAT_006D5550 below a positive chance returns the side, else 0.
- Then the stuck test FUN_003FD2A0 (with +0x133 still 0) → FUN_003FD130: while the holder can fire, +0x164 += dt;
  from 0.75 s, past 30 s → action 7, else a 5 % draw for a type neither `Shootable` nor Stealth / Shield.
- Actions 7 / 8 set +0x133 = 1 / −1. In the same racer update FUN_004032A8 hands it to the driver (+0x11B through
  FUN_003FB948, which clears +0x133 and the timer); the driver FUN_00417300 sets flag 0x10 (and 0x20 when negative)
  and calls FUN_002DB6A0(holder, (flags >> 5) & 1): action 7 fires forward, 8 backwards.
- The team test is ported (2026-12-22: `powerups.rs`). The port runs the use after all the
  racers' steps of a physics step, so the draws interleave with the other racers' differently.

**Recovery** (the mode object, racer +0x74; ported 2026-12-07, `recovery.rs`):
- FUN_0040F3E8 runs each frame. Fields: +4 candidate, +8 mode, +0xC mode time, +0x10 candidate time, +0x14 count,
  +0x18 logged, +0x1C times[4], +0x2C positions[4], +0x5C gave up.
- A running mode ends (FUN_0040F6E0) after 2 s for modes 1 / 2, or once the y row's y is at least 0.5 for modes
  3 / 4. Otherwise the candidate (FUN_0040F428) is:
  - 3, or 4 with the steer negative: flipped (y row's y < cos 75°) below 3 mph in x / z;
  - 1: throttle above 0.1 in a forward gear, under 3 mph forward, handbrake below 0.95;
  - 2: throttle above 0.1 in reverse, under 3 mph backward;
  - else 0.
- A candidate held for more than 1.5 s becomes the mode and is logged with its clock and position.
- Career cruise (2026-12-18). FUN_0040F798 only logs a running mode after three seconds.
  With no RaceProgress, the PC driver used zero for every frame, so a stuck rival could repeat
  recovery indefinitely with an empty log. Use the unpaused game clock in this implicit running
  state. Normal races retain their race clock. This enables the existing reset in place, without
  moving an AI car forward on its route or granting it arrival.
- More than three logged modes set the give-up flag. FUN_0040F818 also has a 15 s window test, but its subtraction
  is the wrong way round (0x40F8D4), so it never holds.
- The racer update FUN_00403450 for path types 2 / 3 checks give-up first (FUN_0040F760). If it is set,
  FUN_00403118 runs and the frame ends:
  - the car reset FUN_0025D978, which moves it to its reset point;
  - the path's vt+0x20, FUN_00414A88. While the route is the current behaviour, FUN_0040CA58 restarts it:
    1. FUN_00407EA8 moves the walk to the nearest of the last 10 walked nodes (route +0x18, pushed by FUN_00407E58 in
       each advance FUN_00408AE0). It does not give a lap back when the walk is moved back over the route's end, so a
       racer that gives up just past the line counts one lap too many in its walk and runs out of route before the
       finish. That is the game's own; the port does the same (seen on the San Diego bay race).
    2. FUN_0041A178 resets the planner, and planner vt+0x20 FUN_0040F040(1) replans.
    3. FUN_004191B0 refills the window.
  - FUN_003FA048 re-arms the racer;
  - FUN_003FCF28(4.0) starts the burnout launch: +0x13C = 4, +0x134 = 1, +0x138 = |1 + r·z| ·
    sign(z.z·r.x − z.x·r.z) · 10, with r the road direction and z the car's z row.
- In a mode other than 0, FUN_00403FE0 builds the goal (default: the car's position with direction zero, speed 0):
  - mode 1 (FUN_004042F8):
    - with the spline flag set, the nearest midline point (corridor vt+0x24, FUN_005AB9D0) + road·4, direction
      road·0.45;
    - else with |steer| < 0.05, pos + z·5;
    - else a yaw nudge (FUN_004044A0) of −steer·|steer|·1.5·dt, negated in reverse; a forward gear is set to 2.
  - mode 2: pos − z·5;
  - modes 3 / 4: the matrix rebuilt upright and raised 0.3 m.
- The launch (driver flag +0x11C, FUN_00417300) gives throttle 1, handbrake 1, brake 0 and steer +0x128 (not
  clamped). It sets state 2 and forces gear 2, and returns before the turbo request +0x119. FUN_003FA988 ticks
  +0x13C and clears the launch when the burnout reaches 1 or the timer runs out.
- vt+0x6C, FUN_003FD8F8, starts the same launch as action 9 when all of these hold: speed < 10, burnout state < 2,
  burnout < 0.8, the spline flag set and the wall distance +0x30 > 0. FUN_003FA988 writes +0x30 as −8, then as the
  corridor's vt+0x18 at the car when the flag is set. In the simulations this gives the AI's burnout start: about
  0.3 s of retriggering until the burnout reaches 0.8.

**Ram** (`RamsPlayer` −2, vt+0x50 FUN_00415360; ported 2026-12-07):
- Runs from clock 5 when the player is within 50 m.
- The gate FUN_00414FC8 needs:
  - at least 1.5 s since the shared last-ram clock DAT_00618BFC (0 at load);
  - one LCG draw, whose test never fails;
  - `cop::alongside`, wide.
- On success: action 0, timer 0.3, then FUN_003FC420(path, 6, 2), which is behaviour 6 with flags 2 (FUN_0040A5B0).
  Its done byte +0x10 is !alongside, which behaviour 6's vt+0x2C (0x5C7E20) returns. The route's vt+0x2C (0x5C8250)
  returns 0.
- The goal is target + 8·u_r + 2·n, where u_r is the race route's direct goal direction (FUN_0040CC98, the window's
  first waypoint; its vt+0x34 FUN_0040E1B8 advances the window) and n is the perpendicular turned toward the
  target. Speed scale 1, floor 111.76.
- The action ends when vt+0x2C reports done, or (action 11) when its timer runs out.
- The target must be at least 17.88 m/s, so an idle player is never rammed.

**Corridor and spline classes** (0x5AA938..0x5B6000: 81 functions; port pending, GU-54):
- The navigator holds two corridors at +0x388 / +0x744 (FUN_005AA938; vtable 0x636518, secondary 0x636500). Each
  keeps 0x10-byte cells of two edge points (left x / z, right x / z, FUN_005A8CD0) from +0x10, the cell count at
  +0x08 and the current cell at +0x0C. Side flags are +0x387 / +0x389; +0x398.. / +0x3A4.. / +0x3B0.. hold frames.
- The corridor frame FUN_005AA990 (secondary vtable 0x636500 +0x10, as the cell changes; FUN_005A8CC0 first): from
  the midpoints m0..m3 of the current and next cells (fewer than three: the last repeated), +0x3A4 = m0 − m1,
  +0x3B0 = b = its unit vector ((1, 0, 0) when tiny), e = unit(m2 − m1), f = unit(m3 − m2) with four or more cells;
  +0x398 = n = (−b.z, 0, b.x) turned so that n · e ≥ 0; +0x387 = n.z·(−b.x) + n.x·b.z > 0 (n flipped); +0x389 =
  (cell 1's first edge point) · n < m1 · n; +0x38C = −b · e; with four or more cells +0x390 = f · v ≥ 0 (v = (−e.z,
  e.x) turned toward b, or toward n when e and b are within 0.01 of parallel) and +0x394 = f · e. Ported
  (`corridor::Frame`).
- The splines are at +0xB00 / +0xB04 (FUN_005B3EB0; vtable 0x630F48 over the base 0x636710 / 0x636740), each with
  its corridor at +0.

Wall circle fit FUN_005B19D0(out centre, out radius, out touch, a, b, pos, dir, side, require_hit (stack; the wall
tests pass 1)): the ray pos → pos + 500·dir must cross the wall segment (b → a with `side` clear, a → b with it set,
FUN_0023D688 → FUN_0023D720 oriented: only a positive cross product) when required. The answer is the circle tangent
to the heading and the wall line (FUN_005B1778: when dir · n < −0.05, n the wall normal toward the car; p the
heading's perpendicular turned along the wall, h = (pos − a)·n, r = h / (1 − p·n), centre pos + r·p, r negated when p
was flipped, touch pos + |r|·p − |r|·n), replaced by the circle through b tangent to the heading (FUN_005B2BE0, b
ahead: r = |b − pos|² / (2·(b − pos)·(−dir.z, dir.x))) when b lies on the other side of the wall normal (−(b−a).z,
(b−a).x) from the car than the radial at b; a circle through b turning to the `side` fails the fit. Ported
(`spline::wall_fit` and helpers).

Wall bounds (corridor vt+0x54, FUN_005ACCE8(k = 1/150, corridor, &+0xCC, &+0xD0, &+0xC4, &+0xC8, pos, dir)): nothing
with fewer than two cells left or unless the car heads along the leg (−b·dir > 0.7). The walls run from the current
cell's edge extended back one cell (2·P0 − P1) to the next cell's, 10 % in from the edge (P the first edge pair
unless +0x389). Terms, summed as curvature: the wall circle fits (FUN_005B19D0 on the Q wall with side = !+0x387,
then the P wall with side = +0x387; both write one radius slot, so a tangent radius stays even when the fit then
fails; held to |r| ≥ 1/k) as 1.25/r; centring, when the car is more than half the cell width from its midpoint,
0.5·u·k with u = max(1 − min(t, 1 − t)/⅓, 0) > 0.1 (t its share across, by the distances to the walls'
lines, FUN_0023A340), toward the middle; heading, clamp((1 − (b·dir)²)/0.1, −1, 1)·k signed by the turn side. The
sum is clamped to ±k; the radius 1/sum goes to +0xC4/+0xC8 when positive (+0xCC/+0xD0 when +0x387), to
+0xCC/+0xD0 when negative (+0xC4/+0xC8 when +0x387). Ported (`spline::wall_bounds`).

Funnel FUN_005A9C28(cells, &point, &kind, &index, &side, p): from the cell holding p (FUN_005A91D8 →
FUN_005A8E78, two triangles through FUN_0023D2F0; the next one when p is 99 % along it, FUN_005A93F8) and at least two
cells from the end, the reference direction is the direction to the next cell's midpoint turned by the mean of the
signed angles (FUN_005A9830 over FUN_0058F8B0's acos) to its two edge points (FUN_005A98A8). Stepping the first-edge
points (left bound, raised) and second-edge points (right bound, lowered) in turn by distance, when a new bound
crosses the other side's the result is where the ray along the crossed bound meets the opposite edge (FUN_005A9A20 →
FUN_005A9938, a stretched ray against the segment; both crossed: the nearer of the rays walked back along the edges,
FUN_005A9AD0). Kinds: 1 / 3 for a left-bound crossing (3 at the edge's last point), 2 / 4 for a right-bound one, 5
when the ray misses (the edge point instead); with the walked rays missing it fails with kind 5. Ported
(`spline::funnel` and helpers).

Target arcs (corridor vt+0x70, FUN_005AF020; the plan passes the spline's +0x7C / +0x84 / +0x80 / +0x90, +0x5F /
+0x64 / +0x60 / +0x70, +0xB0 / +0xB8 / +0xB4, a temporary, then the position +0x28 and direction +0x34): nothing
until +0x386 (set by vt+0x0C FUN_005AEF20 once the funnel from the car gives a corner of kind 1..4; +0x388 = +0x387
xor that corner being on the turn side). The beyond-corner chain: FUN_005AFD10 (the funnel from the midline cross
point, then vt+0x78 FUN_005AFE98 from its corner) → FUN_005B0068, whose result is the corner's edge point moved 100 m
outward across the lane and r = 100 (its other computations are overwritten). Arc 1 starts from the twin circles
(FUN_005B36F0, which reports success without a positive root, leaving zeros) from the car toward that edge point, then
takes tighter segment fits (FUN_005AA640) cell by cell on the outer edges; arc 2 takes tighter fits on the inner edges
up to arc 1's touching point; the walk ends when arc 1 stops meeting the next cross edge (FUN_005B25B0). Arc 1 →
+0x7C; arc 2 → +0x5F, and +0xB0 too when its curvature's sign is against the turn. Ported (`spline::target_arcs`,
`TurnState`, `beyond_corner`).

Side fits (corridor vt+0x4C, FUN_005AC1A0(speed, corridor, &a flag, &a radius, &a centre, &b flag, &b radius, &b
centre, pos, dir, extend)): with three or more cells left; S the +0x389-flagged edge, O the other, walls from 2·X0 − X1
to X1. vt+0x50 (FUN_005AC8F0: the wall-distance radius from vt+0x58 FUN_005AD5F8 and the near / past flags from
vt+0x20 FUN_005AB8F8); b = the O-wall fit (FUN_005B19D0, hit required, side !+0x387), else when past O that radius at
pos + r·(−dir.z, dir.x); a likewise on S. With `extend` and not past O, a tighter fit on O1 → O2 (FUN_005AA640); not
past S, on S1 → S2. Signs against ±1 by +0x389 drop a circle; with both, the smaller |radius| stays. The plan calls it
twice: with `extend` 0 into temporaries (step 4 below), and with 1 into +0xB0 / +0xB4 / +0xB8 (a) and +0x9C / +0xA0 /
+0xA4 (b). Ported (`spline::side_fits`, `wall_distance_radius`, `wall_radius`, `beyond_line`).

Bend circle (corridor vt+0x5C, FUN_005AD728(corridor, &radius, &centre, &touch, pos, dir); the plan's +0x7C flag
and +0x80 / +0x84 / +0x90): with A = O(current + 1) (O the edge without the +0x389 flag), when pos is on the turn
side of A → O2 the wall fit on 3·A − 2·O2 → O2 (outputs kept even on failure); then over the next legs (up to five)
the fits on Q → 3·P − 2·Q, blended into a found one by clamp((150 − |A − Q|)/100, 0, 1) when tighter, the centre then
pos + r·(−dir.z, dir.x); on a leg the car is not on the turn side of, only the first leg with +0x390 clear and
|+0x394| < 0.7 retries on 3·A − 2·S2 → S2. Next-edge arc (vt+0x60, FUN_005AF8A0, with the +0x7C flag and the +0x90
point; the plan's +0x5F / +0x60 / +0x64): without the flag the circle through the next cell's S point (FUN_005B2BE0);
with it the tightest segment fit along the S edge points from the current cell to the point's cell, the last cut at
its position (FUN_005ADF28 / FUN_005AA7F8). Ported (`spline::bend_circle`, `next_edge_arc`).

Strategies (all through vt+0x28 with the speed cap and k = 5): FUN_005B4D50 (a, b, c) picks by the order of the
curvatures 1/a, 1/b, 1/c (the turn negative when 1/b ≤ 0, or by vt+0x44 with +0x5E): c; the tighter of f and c or of
f and b; the blend FUN_005B4540; FUN_005B54C8 (c, or f with c's sign and smaller); or none. FUN_005B50B0 (a, b): the
blend when b is tighter than a in the turn's direction, else b (d when d turns the other way or is tighter) unless f
is tighter. The blend FUN_005B4540 starts from b (or the twin circles from the car to the cross edge point +0xE8 when
tighter, held to |b|/2.7), mixes toward a heading radius h = −R·(1.2, or 2.4 two-wheeled)·(1 + (clamp(vt+0x38, 100,
300) − 100)/200), scaled when the heading away from the turn's wall (vt+0x30 / vt+0x34 by vt+0x48) is under 0.175
by lerp(1.5 → 3 over 0 → −0.1, or 1.5 → 1 over 0 → 0.05 (f16 = 1.0 from the earlier clamp)) / clamp(wall distance
(vt+0x2C / vt+0x28) / min(vt+0x3C/3, 10), 0.1, 1); by f = min(lerp(|+0xE8 − b centre| − |b| over 0..1.5), (a/b − 1)/
0.5), held to a, blended toward c, then replaced by d or (f > 0.9) e when tighter. Corridor queries: vt+0x28 / 0x2C
the distances to the O / S wall lines, vt+0x30 / 0x34 the heading away from the S / O wall, vt+0x38 the distance to
S(current + 1), vt+0x3C half the next cell's width, vt+0x40 0.5, vt+0x44 ±1 by +0x388, vt+0x48 +0x388 ≠ +0x387.
FUN_005AA570 (the plan's +0xD4 / +0xDC / +0xD8 / +0xE8 / +0xF4) is vt+0x78 unsnapped. Ported (`spline::both`,
`second_choice`, `blend`, `NavView`, `Slots`). +0xE8 is only written when the cross point is found, so other frames
read the last one found; FUN_005B3F18 zeroes it at construction and at the spline's reset vt+0x0C (FUN_00409FE8),
which the nav reset FUN_00408F28 runs on each new waypoint list (FUN_00408FE0) and on re-arming (FUN_003FA048); ported
(`TurnState::cross_edge`, 2026-12-07).

Plan FUN_005B55F8 as ported (`spline::plan`): vt+0x0C (the turn state), nothing unless three or more cells remain
(vt+0x8C); the slots cleared (FUN_005B5538); the cross point (FUN_005AA570); the wall bounds (vt+0x54, k = 1/150);
the target arcs (vt+0x70 → +0x5E). With the arcs: a dropped when its touching point (+0x70) is within 1.5 m (2.25 m²)
of the car; with a and b, c = the unextended side fit (vt+0x4C, extend 0) whose radius has the turn sign (vt+0x44),
a's first. Otherwise +0x5E = 0, vt+0x6C (0) into +0x5C, the extended side fits (a → d +0xB0.., b → c +0x9C..), the
bend circle (vt+0x5C → b) and the next-edge arc through b's touching point (vt+0x60 → a). Then +4 = 2 and
FUN_005B5DC0. The wall fallback FUN_005B53D0: vt+0x68 (FUN_005AE738: +0x3B0 · dir > 0) then vt+0x64 (FUN_005AE150 at
22.4: of the two circles pos ∓ 22.4·unit(−dir.z, dir.x), the one clearing the S / O walls more by their extremes
along the wall normals, FUN_005B1468) gives ±9.142857. Not ported: the look-ahead distances +0x1C / +0x20 (half the
cross radius / the twin circles' t, and vt+0x38 / the distance to their touching point), which FUN_0040A018 copies
into the goal record +0x114 / +0x118; they do not change the racer's speed (the corner speed discards that limit).

Per-frame flow (traced 2026-12-06):
1. The navigator FUN_00408FE0(speed, AI tune +0x08, navigator, position, direction, vehicle, waypoints): on a new
   waypoint list (its byte +0 set) it clears +0xB08, sets +0x384 and rebuilds the corridor (FUN_00408F28,
   FUN_004097B8). Otherwise it keeps the current cell +0x380 while the car is in it (FUN_005A8F70) or within 10 of it
   (FUN_005A9088), else finds the cell again (FUN_005A9260 on the car's x / z). Then the spline +0xB00's vt+0x2C
   (FUN_005B4028 → FUN_005B3A48) stores the position (+0x28), the levelled unit direction (+0x34), the speed (+0x40),
   the cell (+0x44), two zero vectors (+0x48 / +0x50) and +0x5D = the two-wheeler flag (FUN_002C31D8), clears the
   state (+4 / +8 / +0xC / +0x10 / +0x14 / +0x18) and sets +0x24 = 1. On a new list FUN_005B3B78 gives the corridor
   the cell (corridor vt+0x08). FUN_0040A2F8(AI tune +0x08, spline) asks the corridor (vt+0x74 FUN_005B0500, with the
   speed) for a look-ahead direction and distance, stored at spline +0x128..+0x134: the direction to the next cell's
   midpoint and the distance, or, when fewer than three cells remain or the time to the next midpoint (the
   position's projection on the direction minus half the cell width, ÷ the speed) exceeds the tune value, the
   direction from the current to the next cell's midpoint and the projection. Spline +0xF8 = 1. With +0x384 the
   leaving-corridor test (FUN_005A8E78, corridor vt+0x88) may set up the second spline +0xB04 (+0xB0A).
2. The path's update FUN_003FA988 then runs the spline's plan vt+0x18 (FUN_005B55F8, below) and reads +0x30 from it
   (step 5); the plan's curvature becomes the goal through vt+0x28 (FUN_0040A0C0 → FUN_005B23F0 / FUN_0040A018) in
   the goal record +0xFC, which the path copies to its goal +0xA8.
3. The decompiled set for the port (corridor vt+0x0C / 0x38 / 0x44 / 0x4C / 0x54 / 0x5C / 0x60 / 0x6C / 0x70 /
   0x78 / 0x8C, the strategies, FUN_005B23F0, FUN_0040A018, FUN_0040A270, FUN_005B19D0, FUN_005B36F0; 48 functions,
   ~3,500 lines) is `ghidra/out/navall.c` (not committed).

Spline methods:

| Slot | Function | Role |
| --- | --- | --- |
| vt+0x2C | FUN_005B4028 → FUN_005B3A48 | stores the position (+0x28), the levelled unit direction (+0x34), the speed (+0x40) and +0x44 / +0x48 / +0x50 |
| vt+0x18 | FUN_005B55F8 | the per-frame plan (below) |
| vt+0x1C | FUN_005B3D50 | the side push from nearby cars |
| vt+0x28 | FUN_0040A0C0 | turns a curvature into the goal (FUN_005B23F0) |

**Plan FUN_005B55F8:**
1. The corridor's current cell (vt+0x0C) and whether it is valid (vt+0x8C).
2. The car's cross point and width in the current cell (FUN_005AA570 → vt+0x78 FUN_005AFE98). FUN_005AFE98 finds the
   cell (FUN_005A9260) and interpolates the cell midpoints (FUN_005A93F8).
3. The distance to the next cell's edge midpoint (vt+0x38 FUN_005AC078).
4. The wall curvature limits ahead (vt+0x54 FUN_005ACCE8, with the constant 0.006666… = 1/150 as the minimum
   radius's reciprocal):
   - it uses the side frames and the cells' 10 % / 90 % points;
   - circle fits FUN_005B19D0 on each wall give the turn needed to stay inside;
   - a centring term applies when the car is off the midline by more than half the cell width;
   - a heading term applies when the car's direction differs from the cell's by more than 0.7.
   It returns a left and a right curvature bound.
5. Corridor slots vt+0x70 (FUN_005AF020), vt+0x4C (FUN_005AC1A0), vt+0x44 (FUN_005AEFE0), vt+0x5C (FUN_005AD728),
   vt+0x60 (FUN_005AF8A0) and vt+0x6C, plus the circle / line intersection FUN_005B36F0, pick a target arc.
6. FUN_005B5DC0 chooses between seven arc strategies (FUN_005B4CF0, FUN_005B4D50, FUN_005B50B0, FUN_005B52A0,
   FUN_005B5320, FUN_005B5358, FUN_005B53D0) by the flags +0x5F / +0x7C / +0x9C / +0xB0.
7. The chosen value is a signed turning **radius** (corrected 2026-12-06). vt+0x28 FUN_0040A0C0(r, k, spline, cap)
   with `cap` pushes |r| out to at least 16 m, 8 m below 26.8224 m/s or 5.333 m below 17.8816 m/s (FUN_0040A270;
   speed +0x40). FUN_005B23F0 places the goal on the circle of radius |r| through the car, the centre to the side
   sign(r)·(−dir.z, dir.x), after an arc of min(π·|r|, 18) (so θ = arc / |r| ≤ π): goal = pos + |r| sin θ·dir −
   |r|(cos θ − 1)·n, tangent sin θ·n + cos θ·dir. FUN_0040A018 stores the tangent (+0x108), the goal (+0xFC), +0x114 /
   +0x118 = +0x20 / +0x1C, and FUN_005B3C78 the side point (+8), state +4 = 1, +0x14 = r, +0x18 = k.
8. The strategy choice FUN_005B5DC0 over the candidate slots (flag, radius) +0x5F / +0x60, +0x7C / +0x80, +0x9C /
   +0xA0, +0xB0 / +0xB4, +0xC4 / +0xC8, +0xCC / +0xD0 (cleared by FUN_005B5538): +0x9C, +0x7C and +0x5F →
   FUN_005B4D50; +0x7C and +0x5F → FUN_005B50B0; +0x9C and +0x5F → +0xA0 (FUN_005B5320); +0xB0 and +0x5F → +0xC8 when
   +0xC4 and |+0xC8| ≤ |+0xB4|, else +0xB4 (FUN_005B5358); +0x9C and +0x7C → +0x80 when |1/+0xA0| < |1/+0x80|, else
   +0xA0 (FUN_005B52A0); +0x5F → +0xD0 (+0xCC), else +0xC8 (+0xC4), else 10000 (FUN_005B4CF0); +0x7C → none; else
   FUN_005B53D0 (corridor vt+0x68, then vt+0x64 at 22.4: a ±9.142857 radius, uncapped), else +0xA0 / +0xB4. All
   capped (cap = 1) with k = 5. Ported: `spline.rs` (`capped_radius`, `arc_goal`, `choose`); the corridor tests
   that fill the slots, FUN_005B4D50 / FUN_005B50B0 and FUN_005B53D0's corridor calls are next (GU-54).

## Rubber band

**Lead FUN_003DC158** (race, per frame, unless the race type is FUN_004B9F28's):
- p = the smallest racer progress +0x10 over the active local players;
- for each AI racer: n = clamp(|its +0x10 − p|, 1, 8);
- d = the minimum over the active, unfinished (record +0 = 0) players of (player +0x38 − racer +0x38), starting from
  FLT_MAX;
- path +0x1C = d;
- path +0x20 = d + race +0x764[n − 1] when p < the racer's +0x10, else d − race +0x744[n − 1].

So d > 0 means the racer leads.

Only the checkpoint classes run it: FUN_003F32C0 is the vt+0x3C of 0x630770 and is called from those of 0x630B20,
0x630C68, 0x62FEA0, 0x6309D8 and 0x630628. In the career cruise, free roam, the flag, tag and paint races and
(FUN_004B9F28) frenzy, +0x20 keeps the path reset's 0 (FUN_003FA048), so the cap is the throttle limit; a hookman's +0x1C is
its own (race.md "The hookman driver"). Ported 2026-12-22 (`race::has_leads`): the port had given every racer without a
race an endless lead, which held a cruise rival at the preset's least throttle, about 19.6 m/s. Live, the driver with
the record's default rubber band does 34..48 m/s from (−285, −694) to the start; the port's Carlos now 33..50.

**Distance remaining FUN_003F5870** (race vtable, per racer record):
- A finished record (+0 set) with a next checkpoint gets 0.
- Otherwise, when the next checkpoint changed or +0x38 < 0, +0x3C is recomputed as:
  - ordered races: the sum of the x / z checkpoint legs from the next checkpoint to the last (FUN_003F5AA8);
  - unordered races: FUN_003F5B58 (traced 2026-12-07): the checkpoints not passed (bits +0x48; the second set +0x50
    is written only in network play, FUN_003F3CD0) among 0..n−2 (0..n−1 when the next is the last); none → 0, one
    that is the last → 0; else a greedy tour from the next checkpoint (taken out of the list): n−1 times the nearest
    remaining one (x / z distance², strictly below, from FLT_MAX; the picked entry swapped with the list's last),
    summing the x / z legs, then, unless the next is the last, the leg to the last checkpoint;
  - otherwise 0;
  - plus max(laps left − 1, 0) · race +0x12CC, the lap length, set by the checkpoint class's set-up FUN_003F3220
    (every class built on it calls it) for a fresh racer at checkpoint 0: FUN_004B9ED0's types (7, 8, 9, 19, 21,
    22) FUN_003F5AA8 from checkpoint 0, FUN_004B9F08's (4..6) FUN_003F5B58 with nothing passed, others 0.
  Ported (`RaceProgress::update_remaining`, `unordered_tour`, `lap_length`).
- Then +0x38 = +0x3C + √(+0x34).

**Throttle cap** (FUN_003FA988, path +0x28 → driver +0x114 through FUN_004032A8):
- With T = +0x24 and the racer's speed (+0xE8) above +0x7C:
  - leading (d > 0): cap = min(T, T + (+0x88 − T)·u), with u = clamp((d − +0x80) / (+0x84 − +0x80), 0, 1);
  - trailing: cap = min(1, T + (+0x94 − T)·u), with u = clamp((−+0x8C − d) / (+0x90 − +0x8C), 0, 1).
- Otherwise the cap is 1.

## AI driver (vtable 0x631590)

The constructor FUN_00416D38 sets +0x30 (the vehicle record) and +0x34 (the car).

The reset FUN_00416DC8 sets:

| Field | Reset value |
| --- | --- |
| state +0x2C | 1 |
| throttle +0x0C | 0 |
| brake +0x10 | 0 |
| handbrake +0x14 | 1 |
| steer +0x18 | 0 |
| timer +0x108 | 0 |
| timer +0x10C | 1.666 |
| slide +0x110 | 0 |
| throttle cap +0x114 | 1 |
| +0x118 (steering exponent on) | 1 |
| +0x144 | 1 |

**Update FUN_00417300:**
1. The forced modes come first:
   - +0x11C: throttle 1, handbrake 1, steer +0x128, state 2.
   - +0x11E: brake 1, throttle +0x124, state 1.
2. Otherwise FUN_00417C10 runs.
3. On a state change the gear is set by FUN_0025F998(car, state − 1): −1 selects reverse (FUN_00267468), 1 selects first (FUN_002674A8).
4. The car inputs are written: +0x70 = min(throttle, cap), +0x6C = steer, +0x78 = handbrake, +0x74 = brake.
5. A blocked goal (+0x61) gives throttle 0 and brake 0.5.
6. The nitro / turbo flags fire FUN_002E1560 / FUN_002DABC0 at full throttle, when steering is ≤ 0.01 (0.05 for the second).
7. For cars (not bikes), the slide +0x110 decays toward 0 at DAT_00618C08 = 2 per second.

**Collision slide** (driver vt+0x14 FUN_00416EB8, traced 2026-12-07): the owner's contact callback (owner vtable
0x6276A0 slot +0x14, FUN_002C5308) calls the driver (owner +0) for every contact with the other instance; its early
exit (the other bound's vt+0x58 nonzero and the car's +0x44 above 10) never fires, as every bound type's vt+0x58 is
FUN_005CD9A0 (returns 0). The handler needs the car's speed (+0xB0) above 25 and the other archetype's type flag 8
(+0x10; set only by the player-car set-up at 0x50C06C through FUN_004D8EC8, while the AI's set-up sets 4 at
0x416798), so only the player's car counts. With the summed contact impulse (FUN_004A3B30(contacts, other, 0, 0, −1),
contacts flagged as forces scaled by the frame step) and s = |impulse · the racer's x row| (x / z): it goes on when
s > 3000 or the slide is already above 0.05; for cars the player's position must lie more than 1 m ahead along the
racer's z row (x / z), and s must exceed DAT_00618C10 = 1300. The slide then rises toward 1 at (clamp((speed −
40.2336) / 40.2336, 0, 1) + 1) · DAT_00618C04 = 10 per second (× 5 for bikes, whose rider is thrown above 0.5 by
FUN_002DD890(·, 8), ported 2026-12-22). Ported: `Driver::collide`, called after each physics step from the contact
impulse with the player's chassis (`OpponentCar::slide_contact`).

**FUN_00417C10** uses these inputs:
- speed = |position change| · DAT_00618E28;
- vz = velocity · z row;
- d = |goal − position|;
- g = the xz part of (goal − position)/d.

S is the steering curve FUN_00417B28, described after the cases. The cases:

- **d < 1:** brake 1. Below 8.9408 m/s, state 1.
- **Goal inside the turning circles** (FUN_00418C90 false), or +0x10C ≤ 0.666: +0x144 = 1.1.
  - Still rolling forward (vz ≤ −0.44704): steer = S(asin(−(g.z·z.x − g.x·z.z))), state 2 → 1, brake 1.
  - Otherwise: steer = S(asin(g.z·z.x − g.x·z.z)). In state 0 both timers grow; in any other state the state becomes 0 and the timers restart. Throttle is 0.5 once +0x108 > 0.
- **Otherwise (normal driving):** +0x144 = 1 and state 2. The timer +0x108 restarts on entering state 2 and grows after that.
  - Rolling back faster than 0.89408 m/s: brake 1.
  - Otherwise the curve to the goal (points → +0x78) gives t, and steer = S(asin(−(t.z·z.x − t.x·z.z))).
  - With the target speed v: stop² = v² + 20·0.89408·d and go² = v² + 2·0.89408·d (DAT_00618C24 / C20).
    - Above √stop²: brake = clamp((speed − √stop²)·0.2, 0, 1), or 1 when stop² ≤ 0.
    - Below √go², once +0x108 > 0: throttle = 1 when go² ≤ 0 or v > 24.5872, else clamp((√go² − speed)·0.666, 0, 1).
    - Between the two: coast.
  - Handbrake turn: steer ·= tune +0x0C (clamped), handbrake 1, brake 0. All of these must hold:
    - not a bike;
    - speed > 31.2928;
    - goal +0x38 > 10;
    - |z · goal +0x2C| < 0.91;
    - the steer's sign is against the turn still to make;
    - |steer| > 0.1.

**S = FUN_00417B28**(speed, θ, 1, tune, +0x118):
1. min(tune +0x14 · |θ|, 1).
2. Above 13.4112 m/s, raised to the power tune +0x18 (FUN_0041CF50 pow).
3. Given the sign of θ.
4. Multiplied by a factor that goes from 0.7 to 1.5 as speed goes from 20 to 85 m/s (FUN_005B2580).

**Rate limits** (DAT_00618C30..C44):
- Steering at ≥ 27 m/s moves toward the target at 4 per second when easing off (steer·(steer − target) < 0), else at 6 per second. Below 27 m/s it is set directly.
- With the slide > 0.1, steering returns to 0 at 5 per second. Above 0.5, car +8 → +4 = 0.7.
- Brake rises at 2 and falls at 30 per second; handbrake moves at 10, throttle at 35.
- +0x13C forces brake 1, handbrake 1, steer +0x140.

**Turning circles FUN_00418C90:**
- w = the rear wheel's longitudinal position (car +0xDC → +0xF8).
- r = (3 + 0.1·car +0xB0)·(+0x144), and o = √(r² − w²).
- p = goal − position − z·w (xz).
- Goal ahead (p·z < 0): reachable when it is outside both circles of radius r centred at ±x·o.
- Goal behind: reachable when |p| > r + o.

The globals DAT_00618C04..C50 are constants (nothing writes them):

| Address | Value |
| --- | --- |
| C04 | 10 |
| C08 | 2 |
| C0C | 0.7 |
| C10 | 1300 |
| C14 | 3 |
| C18 | 0.1 |
| C1C | 1.1 |
| C20 | 2 |
| C24 | 20 |
| C28 | 1 |
| C2C | 0.95 |
| C30 | 4 |
| C34 | 6 |
| C38 | 2 |
| C3C | 30 |
| C40 | 10 |
| C44 | 35 |
| C48 | 0 (off) |
| C4C | 0 (off; would scale throttle by steering) |
| C50 | 0 (off; would scale brake by steering) |

## AI tune (car-sim tune +0x90)

The block has tag 0x7A2540 and ten floats at +0x04..+0x28. Its keywords are not matched to offsets, so the fields are exported as `A04`..`A28`.

| Offset | Meaning | 350Z | Jetta |
| --- | --- | --- | --- |
| +0x04 | corner speed coefficient | 14 | 16 |
| +0x08 | not traced | 0 | 0 |
| +0x0C | handbrake-turn steering scale | 1 | 1 |
| +0x10 | FUN_00404648's rate | 20 | 15 |
| +0x14 | steering gain | 16 | 15.5 |
| +0x18 | steering exponent | 1 | 1 |
| +0x1C | not traced | 0.7 | 0.7 |
| +0x20 | not traced | 1.1 | 1.1 |
| +0x24 | not traced | 0.85 | 0.85 |
| +0x28 | bike steering threshold | 0.5 | 0.5 |

The global AI tune `tune/ai/global` is not shipped in ASSETS.DAT. Its keywords are `PassingMargin`, `ObstructionMargin`, `MaxRecursion`, `MinTurnSpeed`, `MaxTurnSpeed` and `MaxLinearSpeed`.

Engine: `engine/crates/mc3/src/ai_driver.rs`. The racer's goal is still an interim (GU-54).

## A race to the start that stops (traced offline 2026-12-21, settled live 2026-12-22, G-01)

Carlos (San Diego, UID 12, race to the Freeway Haul start) stood still in the port in state 4 near (−270, −837) or
(−303, −855) in x-z. That was the port's error: its chase plan left out FUN_00506800's two fix-ups (roadgraph.md "Route
planning"), so a trip within one road planned the single road 144, whose window FUN_004191B0 empties. (The note of
2026-12-21 took the stop for the game's own.)

Live (PCSX2, `rival_icons` state; the game's own driver FUN_003FDB60 built on an opponent with the start's point,
radius 5 and state 4's calls; placed by FUN_0051B618, which shifts the car along its heading):

| Car at (x, z) | Facing | Start road | Plan |
| --- | --- | --- | --- |
| −270, −836.48 | −z | 144 | 144, 36 |
| −270, −838.63 | +z | 155 | 36, 144 |
| −268.87, −837.5 | −x | 155 | 36, 144 |
| −271, −837.5 | +x | 144 | 144, 36 |
| −303, −856 | +z | 149 | 146, 144, 36 |

The port's planner gives the same (test `a_race_to_the_start_plans_as_the_game`). Eight placements were run on the PS2 (−270, −837.5
and −303, −855, each at headings 0, ±π/2 and π). One was run for long enough and reached the start (−270, heading 0);
six were cut off after 9 s, still driving at 19..41 m/s; one stood still: facing −x beside road 155, its two-road plan
emptied behind it, so that stop is the game's. The car also reached the start from (−552, −274) and (−375, −552).


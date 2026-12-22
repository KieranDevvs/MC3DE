# Road graph (`city/<city>/<city>_city.aib`)

The city's road network: a graph of vertices joined by directed curved edges, grouped into named roads. Loaded at
world load (FUN_003D3A68) into a new graph object (constructor FUN_00501568, vtable 0x6349A0) whose pointer is kept
in **DAT_0061B170**; FUN_005032A0 → FUN_00503790 reads the file. Trains (trains.md), race checkpoint placement
(race.md, FUN_00501EB8) and the AI use it.

(`<city>.graph` is a different file: a text pedestrian/sidewalk polygon graph with `GraphNode` types `sidewalk`,
`corner`, `alcove`, `wall`; not covered here.)

## File

`TSV1`, then chunks until the end of the file: `u16 tag`, `u32 size`, `size` bytes (FUN_005B86F8). FUN_00503790
dispatches tags 0x4100..0x410D through the jump table at 0x66DFC0; other tags (the shipped files also have
0x4202..0x4205) are skipped.

| Tag | Contents | Into |
|---|---|---|
| 0x410C | bounds: min vec3, max vec3 (24 bytes) | stack (not kept) |
| 0x4100 | five s16 counts: vertices, edges, roads, 0x24-byte records, 0x38-byte records; allocates the arrays | +0x30, +0x38, +0x28, +0x40, +0x48 |
| 0x4108 | name (32 bytes, e.g. `detroit`) and a u32 flags word (the constructor's default 1; 1 in Atlanta, Detroit and San Diego, 0 in Tokyo; bit 0 sets the physical traffic cars' steer sign, traffic.md) | +0x04, +0x24 |
| 0x4101 | vertices, 28 bytes each (below) | array +0x34 |
| 0x4109 | edges, 19 bytes + 1 pad byte each (below) | array +0x3C (0x14 each) |
| 0x4103 / 0x4107 | one road each (version 1 / 2, read alike, FUN_005042F8) | array +0x2C (0x34 each) |
| 0x410D (also 0x410A, 0x410B) | one traffic signal each (FUN_00508058, version 4 / 2 / 3; below) | array +0x44 (0x24 each) |
| 0x4105 | one signal controller each (FUN_00506F28; below) | array +0x4C (0x38 each) |
| 0x4106 | empty; FUN_00504E40 then reads the 0x4200..0x4205 chunks that follow (routing, below) | object +0x58 |
| 0x4102, 0x4104 | ignored | |

Then FUN_005026A0 and FUN_00503E70 run post-load passes.

Counts in the shipped files:

| City | Vertices | Edges | Roads | 0x24 records | 0x38 records |
|---|---|---|---|---|---|
| atlanta | 4396 | 4713 | 395 | 345 | 101 |
| detroit | 3253 | 3541 | 459 | 354 | 113 |
| sd | 3525 | 3766 | 382 | 256 | 81 |
| tokyo | 3990 | 4354 | 717 | 361 | 112 |

### Vertex (0x1C)

| Offset | Type | Field |
|---|---|---|
| +0x00 | vec3 | position |
| +0x0C | vec3 | tangent direction (unit) |
| +0x18 | u16 | first outgoing edge |
| +0x1A | u8 | outgoing edge count (0 = dead end) |
| +0x1B | u8 | flags |

### Edge (0x14 in memory; 19 bytes + 1 skipped in the file)

| Offset | Type | Field |
|---|---|---|
| +0x00 | u16 | start vertex |
| +0x02 | u16 | end vertex |
| +0x04 | u16 | the speed in 0.1 m/s (traffic target speed, FUN_00223C80; traffic.md "Cruise"): every freeway edge 290 (29 m/s = 65 mph), ordinary road edges mostly 201 (45 mph), turning edges inside intersections lower (Atlanta: 122-125); 44..290 overall |
| +0x06 | u16 | 0 in every shipped edge; at run time the traffic count × 10 (the spawner requires +0x06 × 0.1 < length × road +0x20, traffic.md) |
| +0x08 | s16 | length in decimetres (× 0.1 = metres) |
| +0x0A | u16 | 40 in every shipped edge: the lane width × 10 (traffic lane changes probe +0x0A × 0.1 = 4.0 m to the side, FUN_0021D678; traffic.md "Lane changes") |
| +0x0C | u16 | the adjacent lane on the left: an edge ~5 m away running the same way (0xFFFF = none) |
| +0x0E | u16 | the adjacent lane on the right (0xFFFF = none); the two links are mutual for 86% of links |
| +0x10 | u16 | road |
| +0x12 | u8 | flags (0, 1, 16 and 17 in the data): **0x01** the edge is evaluated in x-z only, y = 0 (FUN_00501FE8 instead of FUN_00501EB8; the traffic look-ahead, the lane-change landing); **0x10** traffic keeps to the edge (no lane changes, FUN_0021D268) and looks ahead on its own copy of the curve (FUN_00224FC8 / FUN_0022A848); **0x02** (no spawn, skipped unless car +0xB4) and **0x20** (never entered, FUN_00224D70) are run-time flags, unset in the files (traffic.md) |

An edge is a cubic Hermite curve between its vertices with the vertex tangents scaled by the edge length L
(FUN_00502A38): `p(t) = ((a t + b) t + T0 L) t + P0` with `a = 2 P0 - 2 P1 + T0 L + T1 L` and
`b = -3 P0 + 3 P1 - 2 T0 L - T1 L` (evaluated by FUN_00234008). The nearest curve parameter to a point
(FUN_005021D8) samples t in steps of 10 / L, then refines three times with 0.4 × the step over ± 2 steps around
the best sample.

The next edge along a path is the end vertex's first outgoing edge (FUN_00501840).

### Road (0x34 in memory)

File record (FUN_005042F8): `s16 n`, name (`n + 1` bytes, with its zero), `u8 kind` → +0x01, the road's centre (x, z) → +0x08 (it matches the centroid of the road's edge starts),
`f32` → +0x18 (copied to +0x1C; both and the centre and direction are replaced for the intersections of the city's `.override`, locations.md), `s16 count` → +0x04 (byte) then that many u16 edge indices → +0x2C, `s16 count`
→ +0x03 (byte) then that many u16 linked-road indices → +0x30. +0x20 is set to 0.08 (FUN_005041F0). The constructor FUN_00504090 (run on every slot of the
array, graph +0x2C) zeroes the record except +0x00 = 0xFF and +0x10 = 1.0: +0x10 / +0x14 = (1, 0) is the direction an
intersection waypoint takes (opponent-ai.md), not read from this file but from the `.override`. +0x00 is
looked up from the name's first two `_`-separated parts in a table (FUN_00504668 → FUN_004B79C0; 0 when not
found).

Road kinds in the shipped files: 0, 1, 4, 5 and 3. Kind 3 is the railway: one road per city that has trains
(`d_dt_rr_root000`, `s_dt_rr_root000`, `t_wharf_rr_root000`; Atlanta has none).

Engine: `mc3_assets::roadgraph::RoadGraph` reads the vertices, edges and roads and evaluates the curves.

## Traffic signals (0x24 in memory)

File record (FUN_00508058): vec3 position → +0x00; s16 name length and the name (empty in every shipped record);
u16 intersection road (read into a stack temporary and dropped; the shipped values are the controller's
intersection); u8 count → +0x0D and that many u16 vertices → +0x10; version 4: u8 count → +0x1C and u16 vertices →
+0x18 (empty everywhere); u8 → +0x0C, the light state (4 everywhere); version ≥ 3, with the prop manager present
(FUN_003928F8): s16 count (low byte → +0x1D) of {s16 length, name, vec3}, each spawned as a prop by FUN_00392620
into +0x20 (`a_prop_trafltsngl_01x`, `a_prop_trafltdbl_01x`, … at the light's position).

The vertices are the starts of the intersection road's edges from the signal's approach (1 to 4 lanes). The state
setter FUN_00507EC0 writes state | (old & 0x30) to +0x0C (0x10 alone keeps only bit 0x10; its 19 callers pass
1, 2, 4 or 8, so with the files' 4 the bits 0x10 / 0x20 are never set, though the replay's dolly tests 0x20) and flags each vertex held
(FUN_00502658) while the state has a bit of 0x0B: 1 red, 2 amber, 4 green, 8 red while another approach shows amber;
then the ped crossings (+0x18, FUN_0045E150 with bit 4) and each prop at +0x20 gets FUN_0038D730(prop, 4 / 3 / 2 / 5
for green / amber / red / bit 8, 1) (city.md "Prop states"; ported, `CityTraffic::take_signal_sets`). The props are
FUN_00392620's finds at the load (city.md): all 391 in Detroit, 240 in San Diego are found in the library.

| City | Signals | Vertex count 1 / 2 / 3 / 4 / 0 |
|---|---|---|
| atlanta | 345 | 89 / 233 / 22 / 0 / 1 |
| detroit | 354 | 113 / 184 / 36 / 18 / 3 |
| sd | 256 | 69 / 150 / 35 / 0 / 2 |
| tokyo | 361 | 76 / 206 / 68 / 0 / 11 |

## Signal controllers (0x38 in memory)

File record (FUN_00506F28): s16 n → +0x00, n u16 signal indices → +0x04, f32 green → +0x14 (copied to +0x1C), f32
amber → +0x18 (copied to +0x20); FUN_00507A48 clears +0x30 / +0x34 and finds the first signal's road object. A
controller's signals are the approaches of one intersection (true for all 407). Shipped: 1-5 signals, green /
amber 10 / 2.5 s (Detroit also 20 / 5 four times and 10 / 10 once).

Update: FUN_00502CD0, the graph's per-frame update (called from the game loops at 0x1A331C / 0x1A35AC /
0x1A3978), runs FUN_005073F8(DAT_00618E20 = 1/60 s) on every controller. FUN_005073F8 counts the timer at +0x0C
down; when it runs out (unless the green time is −1, or FUN_00507AF8 holds it) it switches stage, flag +0x10 telling
which stage ends:
- Mode +0x26 = −1, used with 1 or 5 signals (FUN_00507000 / FUN_00507A18): one approach at a time. Green ends: the
  current signal (+0x08) goes amber (2), the others 8, timer = amber. Amber ends: the index advances (wrapping), that
  signal goes green (4), the others red (1), timer = green.
- Mode 1 / 2, set at reset for 2-4 signals: the approaches go in two groups, signals 0 and 1 against the rest (with
  2 signals, 0 against 1). Green ends: the green group goes amber (2) and the other 8, timer = amber. Amber ends:
  the mode flips (FUN_00507790 makes the other group green (4), the first red (1)), timer = green.
FUN_00507000 copies the 2–4 signals to +0x28.. in file order and sets mode +0x26 = 1 (−1 otherwise); FUN_00507790(mode)
makes, for mode 1, the first group (signal 0 with two signals, else signals 0 and 1) green (4) and the rest red (1),
and the reverse for mode 2, so the first group starts green and its green ends first (the reset's flag). FUN_005071B0 resets a controller: flag set, timer −1000 (so the first update switches at once), timers from the
copies, phase 0, +0x24 = the road nearest the signals' mean position (FUN_005070A8), mode as above. A scripted event
(class with FUN_005A6FE8 at 0x63649C) forces a phase with FUN_005072A0 (signal index and time) or, in pair mode,
FUN_00507328 (the group containing a given signal).

The hold FUN_00507AF8: FUN_00507A48 keeps the props of the first of the controller's signals (in order) that has any
whose type name holds `drawbridge` (FUN_005082A8, string 0x66E0F4; up to two) at +0x30 / +0x34; a light does not
change (the timer runs on below 0) while any object found by DAT_0061B164's 3×3-cell lookup around such a prop's
sphere centre (vt+0x10) lies within its radius (vt+0x14 squared) in x / z (the object's vt+0x0C matrix +0x24 / +0x2C).
Only Detroit's four drawbridge crossings (8 `d_prop_drawbridge_01x`, radius 17.34 < the 20 m cell, with train-crossing
gates, 20 s / 5 s) have one. Ported (`CityTraffic::bridges`, `PropGlows::bridges`).

Light props in the signals: Atlanta `a_prop_trafltsngl_01x` 286, `_dbl_` 38, `_hang_` 20; Detroit `d_prop_trafltsngl`
179, `traflthang` 120, `trafltdbl` 44, `trainxing_gate` 16, `trainxing` 16, `trafltww` 8, `drawbridge` 8; San Diego
`trafltsngl` 129, `trafltdbl` 102, `signstop` 9; Tokyo `t_prop_trafficlight_01x` 355, `_03x` 6.

## Routing (object +0x58)

| Tag | Contents |
|---|---|
| 0x4200 / 0x4205 | min vec3, max vec3, centre vec3, i32 cell size (50), u16 width, u16 height (44 bytes) |
| 0x4203 | u32 cells (= width × height), u16 first index per cell → +0x2C, u8 count per cell → +0x34, u32 list length → +0x3C, u16 roads → +0x40 (FUN_00504DC8) |
| 0x4202 | u32 n: the intersections, which are exactly roads 0..n−1 (all the `_int_` roads, kinds 1 and 5) |
| 0x4204 | n × n u16: [from·n + to] = the next intersection towards `to` (itself on the diagonal) |

A point's cell (FUN_00504A70) is ⌊(x − min.x) / size⌋ + width · ⌊(z − min.z) / size⌋ (−1 outside); FUN_00504B38
copies that cell's roads. Following the next-hop table reaches every intersection from every other in all four
cities (Atlanta 154, Detroit 185, San Diego 148, Tokyo 277; grids 46×47, 55×43, 50×46, 67×46).

Engine: `RoadGraph::signals`, `controllers` and `routing` (`Routing::roads_near`, `next`, `route`).

### Route planning (FUN_00505B48)

The planner between two roads (graph object DAT_0061B170). Its wrappers and their users: FUN_00506800 /
FUN_00506458 from FUN_0040ED98, an opponent's route (20 intersections into its +0x18C, from road +0x188 to +0x18A,
heading +0x17C / +0x164; then FUN_00408410 / FUN_00407D80 build the driving path; the region's tunes are the AI's
`Personality`, `RubberBand…`); FUN_00506458 also via FUN_00506718 from FUN_0040BD20; FUN_00506BE8 from FUN_00412CA0,
which picks a random player car (FUN_004B7138 count, the shared simulation LCG) 300 m or more away and routes from
it toward the race's point for it; FUN_00506AD0 from the world load FUN_003D3A68; FUN_005063E8 from FUN_00504D48, the route-hop measure of the cop cruise lane pick FUN_0040DCE0 (opponent-ai.md, behaviours 3 / 4: inside the routing bounds, the nearest road to a point with no radius limit, then FUN_00506320 = the best plan's length, 0 with none; FLT_MAX outside or with no road). No HUD code
calls it, so the GPS display does not route through this planner. All planner wrappers' callers (traced 2026-12-02): FUN_00506458 from the opponent AI (0x40EE0C) and 0x5067B8; FUN_00506800 from 0x40EE40; FUN_00506BE8 from 0x412E6C (opponents); FUN_00506AD0 from the network random-race set-up FUN_003D3A68 (only when session +0x108 is set); FUN_00506320 from 0x50642C. an end that is an intersection road (kind 1 or 5) is used as it is; otherwise each of
the road's links (+0x30, count +0x03) that is an intersection is tried, every start / end pair going through
FUN_005059A8: follow the next-hop table from the start until the end or the buffer length (an 0xFFFF hop drops the
pair), and keep the path if its length is below the best so far (the caller's initial best, then strict). With a
heading (position, direction) and a non-intersection start, a start intersection whose centre (road +0x08) lies
ahead (x/z dot product above 0.707107) scores 2 less, any other 2 more. Ported as `RoadGraph::plan_route`.

FUN_00506458 (no heading) and FUN_00506800 (with one) then extend the plan, and always report success (2026-12-22):
- when it does not begin at the start road, the start road's first link that is neither of its first two roads goes in front;
- when its end intersection is not the end road and the list has room, the end road's first link that is neither that
  intersection nor the list's second-to-last road (its only one for a list of one) is appended.
So a trip within one road runs along both its intersections. Ported as `RoadGraph::plan_route_fixed`; the chase
(FUN_0040ED98: cops, hookmen, the flag, bomb, paint and user racers) had used the bare plan until then.

### Full road list (FUN_005060A8) and the cop relocation route (FUN_00506BE8)

FUN_005060A8(graph, start, end, plan, out, n) turns a plan of intersections into the roads to drive: the start
road unless it is the plan's first; then each planned road, and after an intersection with a next one the road linking
them — none when the intersection's first link is the next; else its links in order, the first whose own links include
the next is added, the scan stopping without one at a link that is the next itself; no links, or the scan running out,
fail (0). The end road follows when it differs from the plan's last; at most n − 1 roads. FUN_00506BE8(routing, from,
heading, to, out, n) takes the nearest roads to both points (FUN_00505750, radius DAT_0066E07C = FLT_MAX), plans with
the heading (FUN_00505B48) and expands the best plan; its one caller is the cop relocation FUN_00412CA0
(opponent-ai.md). Ported as `RoadGraph::expand_route` / `route_roads`.

### Nearest road (FUN_00505750)

FUN_00505750(radius, routing, p, include rail) finds the road with an edge nearest to p: a square-ring search over
the routing grid around the cell ((p − min + cell / 2) / cell), ring k the 2k × 2k cells from (−k, −k), stopping
after ring k once the best distance is within k · cell or after ring 4. FUN_005055A0 offers each cell's roads (the
current best and, unless asked, railways skipped) and FUN_005027E8 measures every edge as the straight segment between
its vertices (x-z distance to an end or the line, only when the height is within the global DAT_0061B17C, which the
AI callers set to 3 around the call). Users: the cop chase (FUN_0040EBD8: 8 m around the cop, unbounded around the
target). Ported as `RoadGraph::nearest_road` / `segment_distance`.

## Intersection overrides

With the graph, FUN_005032F0 reads `tune/race/<city>.override`: ellipse / circle footprints matched to roads
(locations.md). Traced further 2026-12-22: FUN_00503440 parses an entry, FUN_00503598 finds the road it covers and
FUN_00504430 replaces that road's centre (+0x08), direction (+0x10), radius (+0x18) and half width (+0x1C), which the
opponents' waypoints use (opponent-ai.md). Ported: `roadgraph::apply_overrides`, with a synthetic test.

## Open

The readers of edge +0x04 (speed-like), +0x06, +0x0A and the flags, road +0x18, the planner's callers, signal +0x18 (empty in the
data), and the AI's use of the graph, lanes and routing (X-11).

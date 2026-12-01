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
| 0x4108 | name (32 bytes, e.g. `detroit`) and a u32 | +0x04, +0x24 |
| 0x4101 | vertices, 28 bytes each (below) | array +0x34 |
| 0x4109 | edges, 19 bytes + 1 pad byte each (below) | array +0x3C (0x14 each) |
| 0x4103 / 0x4107 | one road each (version 1 / 2, read alike, FUN_005042F8) | array +0x2C (0x34 each) |
| 0x410D (also 0x410A, 0x410B) | one 0x24-byte record each (FUN_00508058, version 4 / 2 / 3) | array +0x44 |
| 0x4105 | one 0x38-byte record each (FUN_00506F28) | array +0x4C |
| 0x4106 | FUN_00504E40 on the object at +0x58 | |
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
| +0x04, +0x06 | u16 × 2 | not used by the code traced so far |
| +0x08 | s16 | length in decimetres (× 0.1 = metres) |
| +0x0A..+0x0F | u16 × 3 | not used by the code traced so far |
| +0x10 | u16 | road |
| +0x12 | u8 | flags |

An edge is a cubic Hermite curve between its vertices with the vertex tangents scaled by the edge length L
(FUN_00502A38): `p(t) = ((a t + b) t + T0 L) t + P0` with `a = 2 P0 - 2 P1 + T0 L + T1 L` and
`b = -3 P0 + 3 P1 - 2 T0 L - T1 L` (evaluated by FUN_00234008). The nearest curve parameter to a point
(FUN_005021D8) samples t in steps of 10 / L, then refines three times with 0.4 × the step over ± 2 steps around
the best sample.

The next edge along a path is the end vertex's first outgoing edge (FUN_00501840).

### Road (0x34 in memory)

File record (FUN_005042F8): `s16 n`, name (`n + 1` bytes, with its zero), `u8 kind` → +0x01, 8 bytes → +0x08,
`f32` → +0x18 (copied to +0x1C), `s16 count` → +0x04 (byte) then that many u16 edge indices → +0x2C, `s16 count`
→ +0x03 (byte) then that many u16 linked-road indices → +0x30. +0x20 is set to 0.08 (FUN_005041F0). +0x00 is
looked up from the name's first two `_`-separated parts in a table (FUN_00504668 → FUN_004B79C0; 0 when not
found).

Road kinds in the shipped files: 0, 1, 4, 5 and 3. Kind 3 is the railway: one road per city that has trains
(`d_dt_rr_root000`, `s_dt_rr_root000`, `t_wharf_rr_root000`; Atlanta has none).

Engine: `mc3_assets::roadgraph::RoadGraph` reads the vertices, edges and roads and evaluates the curves.

## Intersection overrides

With the graph, FUN_005032F0 reads `tune/race/<city>.override`: ellipse / circle footprints matched to roads
(locations.md).

## Open

The 0x24 and 0x38 records, chunk 0x4106, edge fields +0x04..+0x06 and +0x0A..+0x0F, road +0x08 and +0x18, and the
AI's use of the graph (F-38, X-xx AI).

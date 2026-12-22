# Pedestrians (F-21)

## Data

| What | Where | Doc |
|---|---|---|
| Models, skeletons, per-city pedestrian set | `resources/city/<city>_peds.pck` (memory image, ~670 KB) | below |
| Animations | `ped/anim/*.anim` (114, ANI1, 69 channels for the pedestrian skeleton) | anim.md |
| Ragdolls | `tune/creature/{ped,mped01,fped01,p_fstarter}.rag` | ragdoll.md |
| Ragdoll body / surface | `tune/phys/ped_ragdoll.phys`, `physicslib/ragdoll.physicst` | ragdoll.md |
| Sidewalk graph | `city/<city>/<city>.graph` (text `GraphNode` sidewalk / corner / alcove / wall) | roadgraph.md |
| Reaction speech | ped pools at 0x63B028 (drastic / high / slight / ambient_hit) | audio.md |

`creature` in the checklist's wording is this ragdoll folder; there are no animals.

## `<city>_peds.pck`

Loaded by FUN_0045DE68 (`$/resources/city/%s_peds`, only when DAT_00619B10 + 0x10F is set), fixed up by
FUN_0045EDD8 → FUN_005A08B0: the root (file 0x80) is the pedestrian manager (vtable 0x632C10 after fixup), with
+0x1C a pointer, sub-objects fixed up at +0x24 (FUN_00469F20), +0x60 (FUN_004663A0), +0x88 (FUN_00463268), +0x98
(FUN_004651B8), +0xE4 (FUN_00464750), an array of 0x0C-byte records at +0xF0 (count u16 +0xF4, FUN_00501518 each)
and +0xE0 → FUN_00466798. It contains the pedestrian skeletons as 0x44-byte bone records (22 bones from
`mped01_root` / `fped01…`, see anim.md) and the models `mped01`, `mped02`, `fped01`, `fped02` with their textures.
The sub-objects' roles (model set, spawner, sidewalk data, animation set) are the pedestrian system (X-11) and are
not traced further yet. The +0xE0 object is the pedestrians' renderer: mask 8, slot 8 in all four packs (traced
2026-12-21). So they draw in scene pass 8 after the city's decal slots. Its begin FUN_00466598 sets cull 2 and the
lighting, and its draw FUN_00466768 walks its object list. The port draws them there (`Site::Pass8(8)`, models.md
"Frame draw sites").

The pedestrian bodies are skinned meshes in the riders' format (`PedModel`, decoded 2026-12-13). Each mesh
container is { type word, 0x116, u32 batch count, → u16 batch shader table, → list of { → batch, u16, u16 } }; the
riders' container has 0x122 there, and the type word differs per pack (0x793130 in `sd_peds`, 0x7A1718 in
`tokyo_peds`). A batch is { → batch + 0x10, u16 qword count, … } followed by the riders' `MSCAL 8` VIF chain
(F-19 `RiderModel`): V4-16 positions × 2⁻¹⁴ at base + 0x56, V2-16 UVs at + 0x2C, V4-8 weights and bones at + 0x80,
V3-8 normals with the ADC bit at + 2. The only difference is that each packet's two header words (flags 0x38800000,
vertex count) are unpacked as S-32 rather than V4-32. Each container is owned by a 0xC0-byte record (+0x9C → it;
the records run from file 0x4AFA0 in `sd_peds`, with float 1.761 / 0.35 and a radius at +0xAC).

Every city ships 12 meshes, four bodies × three detail levels of falling vertex count (San Diego: 611 / 399 / 229,
649 / 367 / 226, 634 / 361 / 224, 601 / 360 / 229), 132 packets in all for San Diego (one per `MSCAL 8`). Bones
index the 22-bone pedestrian skeleton, weights sum to 1, and the bodies stand about 1.84 m tall. The bodies
(`PedModel.ReadBodies`): a body table { → list, u16 4, u16 4 } lists four entries { 1, → …, → name, → previous
entry } named `<CTY>mped01`, `mped02`, `fped01`, `fped02` (CTY = ATL / DET / SAN / TOK); the 0x7A0318 object at
entry + 0x28 has +0x0C → a list whose +0x10.. holds three LOD entries { 0x10000, type, → LOD record }, and an LOD
record starts with → the mesh container (then 1, 1, → …, f32 radius). In every city the bodies own the 12 meshes in
file order (mped01 = meshes 0..2, …, fped02 = 9..11), highest detail first. Each entry is preceded by a u16 table of
22 bone indices and its texture names (`SANmped02b1.tex`); the skeleton: type +0x38 → the skeleton instance, +0 → { u16 22, u16 3, …, +8 → the
0x44-byte bone records } (`PedBody.Bones`). `mc3de peds <ASSETS.DAT> <dir>` writes every body × LOD as skinned glTF
in bind pose with look 0's textures (`<city>_<body>_lodN.glb`, via `PedBody.ToRiderModel` and `RiderGltf`).

Textures (`PedModel.ReadTextures`): each body has eight, `<CTY><body>a1..a4.tex` and `b1..b4.tex`, 32 per city.
They are city texture objects (CityTextures layout, resident levels) whose type word is 0x793638 (0x7A1C20 in
Tokyo) and whose +0x78 points at the name. The pack also holds 96 texture bindings (24 per body) { type 0x7933F8 in
`sd_peds`, 0x1CD02, → name, → texture object } that name the `a` and `b` textures in alternating order (e.g. file
0x5A800). Each mesh has two batches (batch shader table 0 / 1). The `a` textures are faces and the `b` ones clothing sheets (shirt and trousers; viewed for San Diego mped01
a1..b4). By the bones they weight (anim.md's order), batch 0 is the
head and bare arms (San Diego mesh 0: 212 of 326 vertices on `head` (4), the rest on the neck, elbows, wrists and
index bones) and batch 1 the clothed body (root, spine, clavicles, shoulders, pelvis and legs). In `sd_peds`
mped01's 24 bindings are each referenced (at node + 0x1C) by a 0xC0-byte node that also points (+0x08) at one of
the 0x1A0-byte objects of type 0x7A0258 (file 0x45E60 + 0x1A0·k, k = 12, 14, 16, 19..25, 27..33, 35..41), in the
order a1, a1, a1, b1, (a2 b2), (a2 b3), (a2 b4), b1, (a3 b2), (a3 b3), (a3 b4), b1, (a4 b2), (a4 b3), (a4 b4) —
consistent with a 4 × 4 grid of a / b variants, though that is not proven; mped02's bindings are referenced from
differently laid-out structures (e.g. file 0x546F8). So the 0x1A0 objects may be per-variant materials rather than
pedestrians (the "instance" reading of +0x60 below is unconfirmed). The textures per batch come from the body's LOD group (type
+0x34): +0x04 u8 16 sets, +0x08 → 16 × 16-byte { type 0x7932D0, → slot list, u16 2, u16 2, … }, each slot { type 0x793210, 0,
→ texture object or binding }, one per shader: set k = (`a`(k/4+1), `b`(k%4+1)), or `b` first in Atlanta mped02
and Detroit fped02, whose head batch is shader 1; the head batch always takes `a` (`PedBody.Looks`). Extra small
batches of bare skin (Detroit mped01's hands, San Diego fped01's legs) take `a` too; the variant is picked by index (no texture-name format string exists), by the look
counter below (GU-116 for the mapping).

Spawning and the look (2026-12-13). The spawner FUN_00469750 walks its candidate polygons (below, "Spawning") and for each one that may
spawn: picks the type round-robin with FUN_00469EB8 (spawner +0x28 cycles over the type list's u16 count at
(pool +0x18) +4) and bumps that type's byte counter (spawner +0x34)[type], which wraps after 15, so each type
steps through 16 looks in turn; takes a free instance from the pool (FUN_00465AF8: the stack +0x10 / u16 count
+0x14, binding the type with FUN_0045FDE0, instance +0x20 / +0xC8 = type); chooses, by `rand` (seed DAT_006D5550)
% 101 < 41, entry 4 rather than 0 of a list (FUN_00462C30, first entry whose +4 matches); stores the type's counter
at instance +0x199; and starts it (FUN_0045F538). The start draws a size: with chance ≤ 0.4 (rand / 32768) the
scale +0x15C is 1.1 + 0.35 · rand / 32768, else 1.0, passed to FUN_004633C8 with 1.0. The instance update
FUN_00460350 draws through FUN_0046ACE0(type, +0xBC, +0x199): with type +0x2C set it loads the type's light block
(+0x30, into DAT_006D4C70..) and calls vfunc +0x28 of (type +0x2C) +4 + 0x20 three times (i = 0..2) with
(…, type +0x38, i, LOD +0xBC, look +0x199), else vfunc +0x28 of type +0x34 once. So the look index 0..15 reaches
the model draw; it picks material set k (below). The type records (kind 1, next at +0x0C) are skipped by the +0xE0 list walker FUN_0024AE08, and their
+0x2C is 0 in the file, so the draw takes the +0x34 LOD group (type word 0x792FD0). The body entries are fixed by
FUN_0046AF38 (each entry of the pool's +0x18 list, FUN_0046B710; vtable 0x632D68 at entry +0x28, skeleton +0x38 by
FUN_0058ED60), which gives the LOD group vtable 0x626C60 (FUN_002A6760: relocates the 16-byte sets, marks +6 |=
0x8000). Its slot +0x28, FUN_002A64D8 (group, 0, skeleton, 0, LOD, look), picks the LOD (FUN_002A7DC0, with set
min(LOD >> 2, count − 1)), uploads the skinning matrices (FUN_0058EBC0) and draws set **min(look, count − 1)**
through FUN_002A7EF8: look k draws material set k (GU-116, closed).

## Walk mesh (the pack root, 2026-12-13)

The root's first 0x24 bytes are the pedestrians' walk mesh (`PedWalkMesh`; fixed with the pack by FUN_005A08B0):

| Field | Meaning |
|---|---|
| +0x00 → / u16 +0x04 | vertices, vec3 (12 bytes) |
| +0x08 → / u16 +0x0C | polygons, 0x28 bytes |
| +0x10 → / u16 +0x14 | portal edges, 6 bytes { u16 a, u16 b, u16 polygon across } |
| +0x1C → / u16 +0x20 | per polygon 3 bytes { count, cap, max (s8) }, one per polygon (FUN_0045E180) |

A polygon holds u16 vertex indices at +0x00 (up to 8; count u8 +0x20), u16 portal-edge indices at +0x10 (count u8
+0x21), the kind u8 +0x22, an enabled byte +0x23 (1 everywhere) and an f32 +0x24, the polygon's weight: FUN_0045E180(density)
sets each polygon's cap (the table's second byte) to (int)(x + 0.75) with x = clamp(weight · density, 0, 127), or to
the third byte when that is not negative and below x (a negative result stores 0). Its callers: the race parse's
vt+0xC4 FUN_003D8678 (traffic.md "Race density"), the front end's city camera (0x322BE8) and FUN_0045E3C8 (with
FUN_004B9918(3) = 0.01389). Every shipped pack's caps equal FUN_0045E180(0.01389) with its third bytes (all 4189
polygons checked, 2026-12-14); the third byte is 0..6 there (Detroit has 21 at −1) and the race-end reset stores
0xFF, so after it the caps are (int)(x + 0.75) alone (`Peds::apply_density`). Each shared edge is stored twice, and the edge a polygon lists names the
polygon across it. Counts (vertices / polygons / edges): San Diego 2293 / 1178 / 2166, Atlanta 931 / 491 / 872,
Detroit 2671 / 1436 / 2840, Tokyo 2015 / 1084 / 2064. Polygons have 3 to 8 vertices, lie on the sidewalks
(y −7 .. 14), and kinds 0 and 2 dominate (San Diego 832 / 272, with 5 of kind 3 and 69 of kind 4; Tokyo only 0 and
2). In the 3-byte table the first byte counts the pedestrians on the polygon (the walker steering FUN_00466B10 lowers
the old polygon's, FUN_00467388, never below 0, and raises the new one's, FUN_00467348; the reset FUN_0045E7C8 zeroes
it and sets the third byte). It is 0 in the file and the cap is 0..3 (Detroit has 13 records { 0, 1, 255 }).

### Spawning (2026-12-13)

The ped manager's update FUN_0045E880 runs only while root +0xFC and +0xFD are both set (1 in every file): the
spawner FUN_00469700 (inline at root +0x24), then FUN_00464018 (root +0xE4) and FUN_00465060 (root +0x98, +0xE4,
+0x88). The spawner (fixed by FUN_00469F20):

| Field | Meaning |
|---|---|
| +0x04 → | the zone object (vtable 0x634958, fixed by FUN_00500CB0): +0x04 / +0x06 u16 polygon cursor / end, +0x08 → the walk mesh, +0x0C → the candidate list { → u16 polygon indices, u16 count, u16 capacity (grows by 8, FUN_00500A30) }, +0x1C polygons tested per update (10), +0x20 → root +0xF0 (the view zones) |
| +0x08 → | the walk mesh (the root) |
| +0x0C → | root +0x60, the instance pool |
| +0x10 → | root +0x98, the active list |
| +0x14 → | root +0x88 |
| +0x18 | a range cursor over the candidate list { total, step +0x1C = 20, start +0x20, end +0x24 } (FUN_00590EE0 / FUN_00590F10 / FUN_00590EA8) |
| +0x28 | the type round robin (FUN_00469EB8) |
| +0x2C / +0x30 | spawned count / limit (root +0x54: FUN_0045E3B0 stores min(n, 50): 50 with one view, 10 when DAT_00619B10 +0x50 ≥ 2) |
| +0x34 → | per-type look counters |

Each update (FUN_00469700, when the pool exists):

1. **Zones** (FUN_00500930): up to 10 polygons from the cursor; a polygon whose bounding circle (FUN_005A0A68: the
   centre of its vertices' bounding box, radius half the box's diagonal) touches circle 1 of any view zone
   (vt+0x10 FUN_00501160) joins the candidate list.
2. **Despawn** (FUN_00469A90): each active pedestrian not driven by a cutscene (FUN_0045F918) whose x / z (+0x114 /
   +0x11C) lies outside circle 2 of every view zone (vt+0x20 FUN_005012B8) is freed (FUN_0045F720, back to the pool
   by FUN_00465BE8); a spawned one (its +0xD4 → +0x18 ≠ −1) lowers the spawned count.
3. **Spawn** (FUN_00469750): over the window of candidates, while the count is below the limit, the pool has a free
   instance and the active list has room: a candidate polygon with +0x23 set, kind 0 or ≥ 4 (FUN_00469CA0:
   kind − 1 > 2) and count < cap gets up to four tries (FUN_00469CB0) at a point: FUN_005A0710 starts at vertex 0
   and for each further vertex lerps towards it by rand / 32768 (the pedestrian seed DAT_006D5550). FUN_00469D60
   accepts it when it lies inside circle 1 and outside circle 0 of some view zone (vt+0x24 FUN_00501310, through
   FUN_00500BF0) and no object in its object-grid cell (FUN_004FEE28 / FUN_004FEF10 on DAT_0061B164) is nearer than
   its radius (vt+0x18) + 4 m (DAT_00667380 = 2.0 plus the argument 2.0), measured in 3-D. The grid's members are the
   player and opponent cars (radius: the car bound's), traffic cars (pool +0x270), train segments (half length) and
   the pedestrians themselves (grid vtable 0x632C80, type 4, radius 0.5 = DAT_00667384). Then the type, look and instance as below.
**The new pedestrian** (FUN_0045F990 / FUN_0045F708 / FUN_0045F538): its matrix +0xF0..+0x11C is the identity
at the point (+0x114), the velocity +0x120 and its copies +0x12C / +0x138 are zero / the point, and its home and
current polygon ((+0xD4) +0x18 / +0x1A) is the candidate. The start draws the rate +0x15C (below; every read of it feeds the clip controller FUN_004633C8, so it is a playback rate, not a body scale), sets state
+0xB8 = 2 and starts the animation slot chosen by the spawner: index 4 with chance 41/101 (rand % 101 < 41), else
index 0. The type's +0x40 → its **animation group** in root +0x88 (FUN_00463268: { → 16-byte slots, u16 count,
…, name `mped01` / `fped01` }, two groups, one per creatureanimgroup entry); a slot is { → clip, u32 index, u8
Transformed, u8 Loop, u8 Lateral, type 0x7A0350 }, and FUN_00462C30 takes the first slot with the index (else slot
0). The 23 slots follow the `.cal` rows in order (their flag bytes match the Transformed / Loop / Lateral columns
row for row, e.g. `idle` and the five standing clips have Transformed 0, the two lateral spins Lateral 1), with
indices 0..14 for rows 0..14 and then 16, 17, 15, 20, 21, 18, 19, 22, so index 0 is `walk` and index 4 `idle`: a
spawned pedestrian stands idle 41 % of the time and otherwise walks. An instance with +0xC0 = 0 that starts idle also calls
FUN_004638A0(+0xE0, 0); a +0xC0 = 1 instance sets (+0xD0) +0x44 |= 0x80.

4. **Restart** (FUN_00469A30): once the polygon walk has ended and the candidate window has caught up, the
   candidate list is cleared and the walk starts again (FUN_005008F0).

**View zones** (root +0xF0 → 12-byte circle sets { vtable 0x634968, → three circles { x, z, r }, f32 }, count u16
+0xF4; empty in the file). FUN_0045E548 (from the game setup, 0x1AA0D4) makes one per view (FUN_00500D78). Each
frame, 0x1A3670 calls FUN_0045E938(manager, view, matrix, speed) for each player, with the car's speed (car +0xB0)
or 0 when it has none and the matrix of FUN_0051B808 (the car instance's, else the camera's). FUN_00501018 resets
the set to fixed circles (FUN_00500F18; the speed is stored at +8 but not used): circle 0 (0, 0) r 60, circle 1
(0, −56.25) r 150, circle 2 (0, −56.25) r 206.25. FUN_00501080 then moves each into the world: x' = x·m0 + z·m6 + m9,
z' = x·m2 + z·m8 + m11. Forward is −z (vehicle-arcade.md), so circles 1 and 2 centre 56.25 m ahead of the car. So
pedestrians appear between 60 m from the car and 150 m from the point ahead, and vanish beyond 206.25 m from it.
(DAT_0061B170, vtable 0x6349A0, keeps a separate family of these sets: FUN_004FFB80 at its +0x5C, radii 175 / 275 /
350 (FUN_00500E50), circles 1 / 2 placed 1.5 · d behind the view's origin along −z by FUN_00500EA8, updated by
FUN_00502D98 from 0x511FBC (d = car speed, else 50) and other callers; it is not the pedestrians'.)

**Engine** (2026-12-13): `mc3_assets::peds::PedPack` reads the mesh, the spawner's constants and the types;
`mc3::peds::Peds` runs the steps above once per 60 Hz game step on the shared
seed DAT_006D5550 (`engine_sound::Lcg`), with one view zone per player: the car's instance matrix, or the fly camera
without a car. Each pedestrian is skinned on the CPU from its slot's clip frame (the pack's own clip, anim.md "Pedestrian clips":
the stored s16 values posed through the sine table in FUN_005B6E90's order, at int(frame)) with a
Transformed clip's root x / z set to 0, which is what FUN_00460350's offset (FUN_00463460) amounts to, and drawn at its
position, unless its LOD (FUN_004608C8: the squared x / z distance to the camera against DAT_006D9110 / 6D910C /
6D9108 = 6400 / 196 / 196, set at 0x461F78; 3 beyond 80 m, 2 beyond 14 m, else 0, so 1 never) is 3, which
FUN_00460350 does not draw. The drawn LODs 0 and 2 both reach the LOD group as level min(LOD >> 2, count − 1) = 0, which
FUN_002A7DC0 draws when resident (else the nearest resident level below, then above): the most detailed mesh.
The pool (2026-12-21, `Peds::pool` / `free`): FUN_00465868 resets the 50 instances in order (FUN_0045F350; its
FUN_00463888(timer, 1) sets the perception 1 and the last pick −1, FUN_004638A0(timer, 1) walk mode and, through
FUN_00463DF0, a time 10 + 5 · rand / 32768: one seed draw per instance) and pushes each on the free list, a stack:
FUN_00465AF8 takes the last entry, FUN_00465BE8 appends a freed one (FUN_00466398, called first, is empty). It runs
at the session start (FUN_001A3AA8 0x1A3BDC → FUN_0045E7C8) and the race-end reset, so the first pedestrian is
instance 49. The start FUN_0045F538 resets only +0x158, the walker (FUN_00467850: its points, +0x2C..+0x34, +0x48),
+0xB8, the rate +0x15C and the clip (FUN_004633C8 / FUN_004633B0: rates, slot, frame 0; not the queue +0x08), the
idle timer for an idle start, +0x150, +0x160, +0x190 and +0x154 bit 3; the leave FUN_0045F720 only the grid, the
walker's polygon and +0x44 bit 0x80. A reused instance therefore keeps its timer object, reaction object, +0x154
bit 1, +0x18D, +0x191, +0x192, clip queue, the return point's flag (walker +0x44 bit 5; the point +0x38 becomes the
new position) and the fence state +0xC4 (the kind FUN_00467138 found, stored through the pointer FUN_00460168 passes: 3 a
fence, 4 an alcove; 8 after FUN_0045F350 0x45F514, the refusal 0x4602A0 and the clear 0x461180, which lowers
DAT_006194A0 when it was 3). Interims: GU-118.

### The light rig (traced 2026-12-21, GU-127)

The draw FUN_00460350 returns for +0x154 bit 5 or a LOD +0xBC above 2 (bit 6, FUN_0045F918, or +0xC0 = 1 force LOD
0), then needs the sphere (x, y + 1, z) radius 2 (DAT_00667380) at +0x114 in the camera's frustum (FUN_00531C20 on
DAT_0070E50C; a cutscene-driven instance goes on regardless, undrawn) and not occluded (FUN_0039E8E0). Past those
tests, without bit 6, it takes FUN_00463460's root offset (a Transformed slot's root x, 0, z at int(frame) through
FUN_005B7388, else 0), turns it by the matrix rows +0xF0.. as a row vector and subtracts it from the translation: the
skeleton's world matrix and the rig point. With bit 6 both are the translation. Then FUN_0045FC40 recomputes the rig
(+0x30) at that point only when (+0x19A ≠ 0 and LOD ≠ 2) or +0x154 bit 3, and clears bit 3; otherwise the uploaded
rig (DAT_00615D08 = FUN_002AE2F8) is the last one. So a walker beyond 14 m (LOD 2) keeps the rig of its first drawn
frame or of its last slice within 14 m.

The flags: +0x19A is the update slice ("Update slices"), written only there (0x4609C0) and by FUN_0045F350 (0,
0x45F500). +0x154 bit 3 is set only by the start FUN_0045F538 (0x45F6EC), so a spawned walker's first drawn frame
refreshes; it is cleared by the draw (0x460630) and by FUN_0045F350's clear of +0x154. Bits 4, 6 and 7 are set
together by FUN_0045FA50(inst, 1) (through the mask setter FUN_0045F868), from the cutscene instance makers
FUN_00465CD0 / FUN_00465DB0 and from FUN_0045F350 itself when bit 6 or 7 was set before its clear, so a cutscene
instance keeps them; FUN_0045FA50(inst, 0) (from FUN_0026C8E0, which also queues the idle clip on each of its
entities, and the re-placer FUN_0045EC18) clears 4 and 6 and sets +0x198 = 1. Bit 4 makes FUN_00460988 skip the
instance. This prevents recurring slice refreshes, but **does not prevent the first refresh**.
The session re-placement FUN_0045E7C8 calls FUN_0045ED50 at 0x45E864 after resetting the pool.
With +0xFD set, FUN_0045EC18 restarts both the +0x68 array (0x45EC94) and pool entries 0 through
+0x7C inclusive (0x45ED04). Both call FUN_0045F538, which registers the embedded node at +0x14
(0x45F6CC) and sets bit 3 at 0x45F6EC. FUN_0045FA50 sets flags through OR, preserving bit 3.
The cutscene draw forces LOD 0 at 0x460388, bypasses frustum rejection at 0x460498 but still checks
the occluder at 0x4604AC. It skips the walking root offset at 0x460530. Thus 0x460624 refreshes the
rig at the actor translation with three lights on first draw, then clears bit 3. The port caches that rig
per placed actor. Game::reset_peds invalidates that sample on re-placement, including when
the ambient walker simulation is disabled. A loaded outro replaces the cast before this reset.
The shipped finishing scenes lack cast.ian, so that branch needs an overlay to exercise.

The registration path is FUN_0024A1F8 then FUN_0024A478 and FUN_0024AFE0. The type enters its
renderer's list through FUN_0024B108. Slot 8 calls FUN_0024A668 at 0x466770. The type table
0x632D68 +0x10 calls FUN_0024B158, which follows +0x18 then +4, dispatching each node's vt+0x18.
Table 0x632C58 +0x18 gives the thunk at 0x5CD718 that subtracts 0x14 and calls FUN_00460350.
Thus the re-placed cast uses the pedestrian draw site, including starters.

Ported: `Ped::slice` (+0x19A, set per update), `Ped::relight` (bit 3, set at spawn), `Ped::rig` and `Ped::light`
(`rig_due`), the point `peds::rig_point`; main.rs `sync` runs the frustum and occluder tests with this frame's
camera and occluders (now built before the pedestrians) and refreshes the placed cast's rig as above.
At ENDSCENE the listener FUN_0026C8E0 calls FUN_0045FA50(actor, 0), then FUN_0045FD20(actor, 4, 0)
(0x26C934..50). The 4 is a clip index, idle in the walker groups. Both rates are 1 (0x45FD78..88).
FUN_00462C30 looks up that slot on the type's group. A different clip starts immediately, since the last
argument is zero (FUN_00463420 calls FUN_004633B0, resetting time and clearing the pending clip).
An already active idle keeps its phase and drops the pending clip (0x45FDC0..C4).
Race starters use the dedicated second pool (FUN_00465DB0 calls FUN_0045F778 with 1 at 0x465EC0).
The cutscene draw saves the world root Z row and translation at +0x12C and +0x138 (0x4606E0..7A8).
Subtract the local animated root height (FUN_00458C88 writes skeleton +4's translation at 0x458D60..84,
read at 0x460738..44), then snap heights within 0.0001 of zero to zero. FUN_0045FA50 clears the
vertical facing component and reverses the vector for type 1 (0x45FB38..68). FUN_0045F990 installs
that position and facing. Type 1 keeps LOD zero at 0x46038C but now takes the normal frustum test.

FUN_0045E880 calls FUN_00469700, which calls FUN_00469A90 at 0x469724. Its second loop
(0x469BB8..0x469C6C) walks pool +8, count +0xC, stride 0x1A0.
Bit 6 skips the test. Otherwise it tests x and z against circle 2 for every view (vt+0x20,
FUN_005012B8). Only outside all views does it call FUN_0045F720 (0x469C5C), leaving the grid and
disabling the draw node (0x45F760). No timer, free-list push or spawn-count change. The earlier
loop handles ordinary walkers. The second update list at root +0xC0 is root +0x98 plus 0x28
(0x4650E4). It advances the idle after bit 4 clears (0x4609B0, 0x460B54).

The port uses `cutscene::StarterIdle` and `Zone::retains` for the rendered starter cast. It derives the
root from the final scene sample, including headless runs without intermediate draws. The hardware
uses the last drawn pose, which may differ if an end event is skipped or the actor was occluded.
The port retires the renderer model on removal and keeps starter bookkeeping separate from
walker slots. Mid-session reuse (2026-12-21) has three paths:
- Starter allocation (0x45EA94) sets index zero at 0x465DE8. Even the existing-array branch
  (0x465DF4) calls FUN_0045F778 at 0x465EC0 before binding. Its 0x45F848 calls FUN_0045F350,
  resetting the rig at +0x30 (0x45F38C, 0x45F3B4), flags and slice. No old sample survives.
  The first refresh comes from the subsequent start, not the bind.
- A recycled walker keeps its animation state and gets bit 3 on start. The pool test frees lit
  walkers, respawns in the same session and checks a reused slot at LOD 2 twice.
- Non-starter cast allocation (0x45EACC) uses FUN_00465CD0, advancing +0x1C and binding
  without that reset (0x465D34..50). Non-rider cast assets are still outside the port.

Headless check with `detroit_dawn_clear`, `--cutscene racestart_13l_puffy_2c_1`,
`--cutscene-at 0,300,0,0,0,-1 --simulate 955` (isolated above the level). The starter released at
(-0.500, 300.000, 10.242) and was visible in idle with `--cam 0,301,15,0,0`. With the camera
500 m farther along X the same actor retired immediately after release.

### Walking (traced 2026-12-13, X-11)

Each instance's update FUN_00460988 (unless +0x154 & 0x10) runs the activity level FUN_004607E8 (below), the reaction state machine
FUN_00460F20 (the sub-object +0x168: FUN_00461760 resets it to states +0x174 = +0x17C = 5, the default; 0..4 are
reactions dispatched by FUN_00461A98), then FUN_00460AF8: the clip clock FUN_004634F8 returns the root delta (a
Transformed clip's root at int(new frame) − at int(old frame), or − at frame 0 after a loop; zero otherwise), turned
into the world by the matrix FUN_002410D8(m, −facing) builds from the facing +0x120 (z row = the facing normalised,
x row = (z.z, 0, −z.x) normalised, y = z × x): step = dx · x row + dz · z row. The walker (+0xD0; set up by
FUN_00467850 from FUN_0045F538 with → position +0x114 and → facing +0x120, arrival radius² +0x4C = 0.35, then the
behaviour's first steering and facing = normalise(target − position)) then runs FUN_00468140: within the arrival
radius of its target it takes the target's height and arrives (FUN_00469350: radius² 0.35 again, and with no flags
the behaviour's vt+0x10), else it moves by the step; in states 5 / 5 (+0x174 and +0x17C; +0x17C is the running
reaction's kind, back to 5 when the reaction ends, FUN_00461D10 from FUN_00461A98's state 4, or is reset,
FUN_00461760) on the main target (+0x44 bit 1 clear) a nonzero step bends the facing toward the current target's
direction by π/2 per second per component (FUN_002447F8). There is no stored direction: FUN_00467A28 writes the
facing itself through walker +0x0C. Last, the instance's matrix is rebuilt from the
facing and the instance re-enters the object grid (FUN_004FF8F0).

The walk-mesh behaviour (+0xD4, vtable 0x632D28; its siblings 0x632D08 follows a point list, 0x632D48 is the base)
keeps the current and next polygons (+0x18 / +0x1A). Its vt+0x10 FUN_00466B10(behaviour, first): unless first, the
current polygon's count goes down (FUN_00467388, not below 0); a disabled next polygon only rolls FUN_0045FB80 (the
stop: rand % 101 ≤ 15 (DAT_006194A4) in state 5 → the idle clip) and ends; kind 2 rolls it too; kind 1 sets +0x191.
Then the next polygon becomes current, and the target is picked on a portal edge: a random edge (rand % edge count)
whose polygon across is not the one just left, not of kind 3 / 4 (FUN_005A0C78) and enabled, else the first such edge
in order; the target = vertex a + (b − a) · (0.1 + 0.8 · rand / 32768) and the next polygon is the one across; with
no such edge, a random point in the current polygon (FUN_005A0710) and the next polygon unchanged. The new current
polygon's count goes up (FUN_00467348). Its vt+0x14 FUN_00466A18 leaves the current polygon (a despawn, through
FUN_0045F720 → FUN_00468110).

**Stopping and idling.** The idle timer object (+0xE0; stored in the pack in mode 1, perception 1, a time drawn)
has a mode [0], a perception state [1], the ped [2], a time [3]. FUN_004638A0(obj, 0) enters idle mode (time 0, then
FUN_00463DF0: a new time 10 + 5 · rand / 32768 s); the spawn does so for an idle start of a walk-mesh instance
(+0xC0 = 0, as every stored instance), and FUN_0045FB80 does so when its stop roll succeeds, after FUN_0045FD20(ped,
4, 1): the clip controller's rates (+0x10, +0x14, +0x18) all 1 and the idle clip queued at +0x08 behind the playing
clip (FUN_00463420), which the clock takes over at its wrap (FUN_004634F8 flags the end with a zero root delta,
FUN_00463780 makes the queued clip current at rate +0x18). Each frame before moving, FUN_00460F20 → FUN_004638C8
runs the timer in idle mode: at 0 a new time is drawn, FUN_0045FD20(ped, 0, 0) restarts the walk (rates +0x15C,
+0x15C, 1; the walk clip from frame 0 via FUN_004633B0 unless already playing, the queue cleared) and the mode
becomes 1. So idlers walk off after 10–15 s, and a walker crossing a kind 2 polygon stops 16 times in 101 and idles
for 10–15 s.

Ported (`mc3::peds`, the default walk, the stop and the idle timer); interims (the reactions, pool reuse, the
avoidance, the ground ray) in GU-118.

Sub-objects traced so far:

- +0x60 (FUN_004663A0): two arrays of **0x1A0-byte pedestrian instances** (pointer +0x00 / count u16 +0x04 and
  +0x08 / +0x0C, each fixed by FUN_00461D88), a pointer array +0x10 (count u16 +0x14) and +0x18 → FUN_0046B710. An
  instance (vtables 0x632CA8 / 0x632C80 / 0x632C58) embeds an object light rig at +0x30 (cleared with FUN_002A68F0 /
  FUN_002A69E0, city.md "Object light rig"), sub-objects at +0xD0 (FUN_00469460, five pointers), +0xD8
  (FUN_004637F0), +0xDC (FUN_00465688), +0xE0 (FUN_00463E90), +0xD4 (FUN_004693F8: type 1 / 2 → FUN_00469550 /
  FUN_00469588), pointers +0xC8 / +0xCC / +0x158 / +0x164, and +0x168 FUN_00461D50; +0xC0 = 0 / 1 picks one of
  two constant pairs (0x66739C / 0x6673A4, likely male / female).
- +0x24 (FUN_00469F20): six pointers and +0x04 → FUN_00500CB0 (vtable 0x634958 object).
- +0x88 (FUN_00463268): two arrays of 0x28-byte records (FUN_004631E8).
- +0x98 (FUN_004651B8): the instance lists (2026-12-13): +0x04 and +0x28 two lists { → instance pointers, u16 count,
  a range cursor at +0x08 { total, step, start, end } (FUN_00590E38 / EA8 / EE0 / F10) }, +0x20 → 10 × 0x1C-byte lists
  (FUN_00465148, vtable 0x632C40), +0x44 → the obstacle table (root +0xDC, 20 × 8 bytes). In every file the first list
  has count / total 50, step 10, window 0..10, entries 0 (filled at run time); the second is empty.

### Update slices (2026-12-13)

FUN_00465060 (after the obstacle refill and FUN_0045FA40) updates both lists with FUN_00464A48: each entry i in list
order gets FUN_00460988(…, flag), flag = 1 for i in the cursor's window (start ≤ i ≤ end, start advancing per flagged
entry), else 0; afterwards the window advances (FUN_00590EA8) while start < total, else resets to 0..step
(FUN_00590E38). FUN_00460988 skips an instance with +0x154 bit 4, else stores the flag at +0x19A, then runs the
reaction FUN_00460F20, the move FUN_00460AF8 (whose avoidance needs +0x19A), the clock and the LOD. So with 50 entries
and step 10 the windows are 0..10, 11..20, 21..30, 31..40, 41..49: each walker's avoidance runs one update in five.
The list is emptied by the reset (FUN_00464D18 → FUN_004648C0: count 0, the window reset, the stored total 50
kept), a spawn appends (FUN_00464E58 → FUN_004648F0) and the despawn removes through FUN_004649D0: the last entry
takes the freed place (and is tested next), then total = the count (FUN_00590EE0, resetting a start past it) and
the end is recomputed (FUN_00590F10). Ported (`Peds::slices`, `Range::take` / `next`; the engine's pedestrian list
keeps the game's order).

### The race-end reset (FUN_0045E7C8 / FUN_0045EB20, traced 2026-12-14; ported, `Peds::reset`, G-04 / GU-149)

The race outro FUN_003DF7B0 resets the pedestrians. FUN_0045E7C8 (root +0xFC and +0xFD set): the spawner FUN_00469658
(+0x2C / +0x28 = 0, the zone object FUN_005007E0, the candidate range FUN_00590E38 then FUN_00590E60(…, 0, 20)); the
instance pool FUN_00465868 (root +0x60: the free list +0x10 emptied, every instance of the first array (+0x00, count
u16 +0x04, 0x1A0 bytes each) reset by FUN_0045F350(inst, 0) and put back on the free list when FUN_0045F918 says it is
not live, every instance of the second array (+0x08, count +0x0C) reset with FUN_0045F350(inst, 1), which keeps its
placed matrix (+0x114.. from +0x138.., +0x120.. from +0x12C..); DAT_006194A8 = 0); root +0x88 FUN_00462C68 (each
0x28-byte record of both arrays: FUN_0046B938 on each 0x10-byte entry of its list); root +0xE4 FUN_00463FB8 (each
0x3C-byte record cleared by FUN_0046A028, its +0 = DAT_00619850); the lists FUN_00464D18 (root +0x98: the active list
and the ten lists emptied, the obstacle table's 20 records set to (0, 100000.0), the lists re-sized with
DAT_006672B4 / 6672BC / 6672B8, the list +0x28 sized by the pool's +0x0C and emptied); FUN_005A0708 (empty); the
polygons' 3-byte records (root +0x1C, count u16 +0x20) set to { 0, …, 0xFF }; then FUN_0045ED50 → FUN_0045EC18 (with
+0xFD): each of the root's +0x68 instances (count u16 +0x6C) re-placed (FUN_0045F720, FUN_0045F538 with the look
FUN_00462C30(its type +0xC8 → +0x40, 4), FUN_0045FA50(…, 1)) and appended to the list +0xC0 (FUN_004648F0), and the
first +0x7C + 1 instances of the pool likewise re-placed, taken from the pool (FUN_00465B68) and appended to the
active list (FUN_00464E58). FUN_0045EB20 (with +0xFC): the list +0xC0 re-sized to +0x6C and emptied.

The roles (2026-12-14, from the four packs and the code): root +0x60..+0x6F is the pool object itself (+0x60 the
first array, 50 instances; **+0x68 its second array, the placed instances, count u16 +0x6C = 0 in every pack**);
root **+0x7C is −1 in every pack**, so FUN_0045EC18's second loop (+0x7C + 1 = 0 instances, signed test) does not run
either, and the reset re-places nothing. Root +0x88 is the animation groups (+0x88 → 2 groups, u16 +0x8C), whose
FUN_00462B98 resets each slot's clip object (no state the port keeps: its clips are static). Root +0xE4 is the threat
set FUN_00464018 fills per frame (stored empty: → 0, count 0); FUN_0046A028 clears each 0x3C-byte record. In
FUN_0045F350 the sub-resets run before the instance's +0x154 is cleared, and FUN_00465868 asks FUN_0045F918 (+0x154
bit 6, the cutscene flag) after it, so every pooled instance returns to the free list. FUN_0045F350 itself: the
matrix the identity at the origin (or, with 1, the stored placement +0x138 / +0x12C), the velocity and its copies
zero, LOD +0xBC = 5, state +0xB8 = 3, the reaction machine FUN_00461760 back to states 5 / 5 with its slots 0x18,
the idle timer FUN_00463888(…, 1) / FUN_004638A0(…, 1) (walk mode), the rate +0x15C = 1, +0x160 = −1, +0xC4 = 8,
+0x190..+0x192 / +0x19A = 0, then FUN_0045F720 (out of the object grid, the walker's leave FUN_00468110). The
zone object FUN_005007E0: cursor +0x04 = 0, end +0x06 = the walk mesh's polygon count, the candidate list (+0x0C =
its storage +0x14, count +0x10 = 0, each entry's +4 zeroed). The active list FUN_00464D18: FUN_004648C0 (count 0,
window reset), the obstacle table (0, 100000.0) × 20, FUN_00464770(list, DAT_006672B4 = 50, DAT_006672BC = 10)
(the window's total 50, step 10, reset), the ten lists FUN_00464770(…, DAT_006672B8 = 5, 0), the list +0x28 sized by
the pool's +0x0C. Not touched: the look counters (spawner +0x34) and the fence count DAT_006194A0.

Ported (`Peds::reset`, from `Game::race_outro` and `Game::finishing_camera`): the pedestrians freed, the spawner's
round robin, count, zone walk, candidates and candidate range (0, 20), the window (50, 10), the obstacle table,
DAT_006194A8 and the polygon counts. The session start FUN_001A3AA8 (0x1A3BDC) runs the same reset; the port loads
a fresh `Peds` there.

### Avoidance (traced 2026-12-13, X-11; ported, `Peds::avoid`)

The move FUN_00460AF8 stores the step as the instance's velocity +0x144 (vtable 0x632C80 vt+0x10) and runs the
walker's avoidance FUN_004683F0 before the step when the activity level +0xB8 is below 2, the reaction
state is 5, the step is longer than 1 mm and DAT_006194AC (1) and +0x19A are set; +0x19A is the update slice flag (below, "Update slices"); each such walker raises
DAT_006194A8.

- **Activity level** (+0xB8, FUN_004607E8, before the move; corrected 2026-12-22, `peds::activity`): FUN_00464608 gives
  the nearest local player's car by x / z distance² and its speed +0xB0 · 2.2369. 2 beyond 30 m (DAT_006D9100 900) or
  at 80 mph (DAT_00619498) or more, 1 beyond 14 m (DAT_006D9104 196), else 0. It is not the draw's LOD +0xBC
  (FUN_004608C8, the camera's distance), which the port took it for: the walkers then moved with the camera, and as they
  draw on the simulation's seed, a replay under the director's camera left the recording. Live (PCSX2, San Diego CTF):
  a replay with DAT_006D9108 / 6D910C set to 10⁶ has the same walkers and seed as one without. The ground probe
  (+0x18D) needs level 0 and the slice +0x19A (0x460E68..0x460E84). 
- **Head turn** (`peds::HeadTurn`, traced, ported and read live 2026-12-22, GU-186): FUN_004607E8 zeroes the look object's (+0xDC)
  +0x0C, then at level 0 in a reaction (+0x174 not 5) of kind 3 (alert) or 4 (a stopped car; +0x17C ≥ 3) points it at
  the car's position. The draw FUN_00460350, once the bones are posed in the world, runs FUN_00465458(look, +0x150 the
  time since the last draw) at level 0 (0x4606B8): without a position nothing; else the direction from bone +0x04 (the
  model's +0x3C → u16 +0x38: 4, `head`, in all 304 exported pedestrian models) to the car, normalised, or the bone's own z row
  when the yaw between them lies in 90..270° (FUN_00465340 / FUN_004653F0); +0x10, zero after a reset, approaches it at
  DAT_00619844 = π per second on each component (FUN_002447F8), and the bone's rotation becomes FUN_002410D8's of +0x10,
  its place kept. Live (San Diego CTF, walkers 9 and 34 with the car passing): +0x10 moves by 0.052 a frame and the
  head's z row is its unit vector.
- **Obstacle table** (root +0xDC → 20 × {object, f32 distance²}, stored empty as (0, 100000.0)): FUN_00465060 refills it
  (FUN_00464E78) only when DAT_006194A8 is positive (DAT_006194AD = 1), then zeroes the count (FUN_0045FA40) before the
  instances update. The refill queries the level (DAT_00619EEC, vtable 0x6274B8 vt+0xC8 / vt+0xCC) with a sphere of
  √DAT_006D9100 = 30 m (900, set at 0x461F78) at player 0's car and mask 0x0E (bit 1 the active records +0x40, bit 2 the inactive +0x50, bit
  3 the state-3 table; not bit 0, the static table +0x34), keeping the first 20 type-4 objects (vt+0x0C FUN_005C2B98:
  the prop instances) whose position +0x34 lies within 30 m.
- **Query order** (FUN_004E68E8 / FUN_004E6A40 / FUN_004E6608; ported, `peds::table_order`, GU-118): the 50 m grid
  cells of the box centre ± 30 (+0x78, no margin), rows of z outer, x inner; in each cell the active list A, the
  inactive list, the state-3 table and the active list B (empty outside the step), each newest first (every link is
  at the head). An object's cell is that of its bound's sphere centre +0x20 through its matrix (FUN_004E0980 →
  FUN_0046BCD0; the radius +0x38 only matters beyond the grid's edge). The session start's re-grid FUN_002C1268
  re-adds every object sorted by address, so an inactive cell list runs from the highest address down: the
  library's instances in reverse (class, index) order, the race props (allocated after the library) ahead of them.
  The reset FUN_00388318 re-lists a prop inactive at its cell's head (the race props' list forward, then the library
  from its last class and instance down, FUN_003920C8); an activation within the step goes to list B and, at the
  step's end (FUN_004E7218, over the active records' array +0x98), to A's head, a deferred sleep to the inactive
  list's head; an activation before the step (a tyre's push from the car update) goes straight to A's head; an
  active record whose cell changed is re-linked at its new cell's head (FUN_004E4840). The array keeps a record's
  entry after its free; the next iteration (FUN_004E4B58) replaces it with the last entry, and a freed record is
  reused last-in first-out (`props::Records`). The pedestrians query after the world step (FUN_001A3784: the step
  at 0x1A38C8, the pedestrians at 0x1A399C), so list B is empty for them. A prop that leaves the level (broken,
  disabled, a window's hand-back) is not found by a refill, but a table that holds it still reads it (the pointer
  stays until the refill). A break part is a pool entry (city.md "Break parts"): a table holding one reads the part
  the entry holds now, after a recycle the new one. An entry freed by a props reset has its archetype released,
  and FUN_00468D60 would read the bound pointer at address 0x0C (0x3C1A8001 in PCSX2's memory on the San Diego save
  state, a kernel instruction word) and fault on its odd address; only the signal reset FUN_00507D58 →
  FUN_00388318 frees parts without a pedestrian reset, so a knocked traffic light put back mid-race would do it. The
  port leaves such an entry out (PC-only). The traffic's records share the level's array and free list (traffic.md
  "Physical traffic cars"), so a vehicle's activation moves the props' record numbers as in the game; the table
  keeps only props.
- **Members** (FUN_00468ED0): the object grid's 3 × 3 cells round the walker; each member less than 3 m above it with
  gap = distance² − (0.5 + radius)² (vt+0x18) below the best so far (from FLT_MAX) and in the path (FUN_00469198 with
  its radius) is the blocker. Velocities (vt+0x10): cars and traffic their body's +0x40 (0x51B848, 0x22AB50), train
  segments 1.2 × speed along −z, pedestrians +0x144.
- **Props** (FUN_00468D60): each table object with gap = distance² − size² below 36 (then the best so far) and in the
  path, size = the larger x / z extent of its bound's box (instance +4 → archetype +0x0C → bound +0x08..+0x1C).
- **In the path** (FUN_00469198): 0 ≤ t = (p − position) · facing ≤ 6 and |(p − position) − t · facing| < 1.1 · 0.5 +
  size; the lateral vector is kept for the detour's side.
- **Choice** (FUN_00468808): the nearer surface (distance − size or radius, 10000 when absent). A prop: detour with
  clearance max(2 · size, 6). A member: when it is at a lower address than the walker (member ≤ walker + 4) or ahead (velocity · facing > 0)
  and moving (|velocity| > 0.01), the walker only stops behind one ahead within 0.75 m (FUN_0045FD20(ped, 4, 0): idle
  now; (ped, 0, 1): the walk queued at the scale); otherwise detour with clearance max(2 · radius, 6). A distance of
  1 mm or less does nothing; a failed detour or a blocker nearer than 0.75 m idles the walker (FUN_0045FD20(ped, 4, 0),
  +0x191 = 0, +0x154 bit 1 cleared). The pedestrians (pool instances in `<city>_peds.pck`'s image, loaded at
  0x1BDC24 before `<city>_traffic.pck` at 0x1BDDF4 / 0x1BDE14 and the race's racers) lie below every other member,
  so the cars, traffic and trains count as higher (an inference from that order; in the San Diego save state the
  object grid DAT_0061B164 holds the 50 pedestrians at 0x013698E4..0x0136E884, 6 train segments at
  0x0167FF04..0x01680624, 116 traffic cars at 0x016C8CA0..0x017181D0, 5 opponents at 0x017C0800..0x017C19C0 and the
  player at 0x0199AF90). Ported (`Peds::avoid`).
- **Detour** (FUN_004684C8): turn the facing about y by a = ∓π/8 · clamp(1 − distance / clearance, 0, 1) (FUN_0023F7B8
  rows (cos a, 0, −sin a), (0, 1, 0), (sin a, 0, cos a); minus when facing.z · lateral.x − facing.x · lateral.z ≥ 0);
  the point 2 m along it must lie in the current polygon (FUN_00466A68 → FUN_0023CA40, crossings on the +z ray). Then
  while the current target is farther than √arrive² from the blocker it becomes the temporary target (FUN_00467AE8:
  +0x44 |= 2 | 0x40, the facing snapped to it), else the walker arrives (FUN_00469350).
- **Back** (FUN_00467D20): reaching the temporary target restores the main one without snapping the facing (0x40); the
  walker turns only while on the main target (+0x44 bit 1 clear, FUN_00468140).

### Reactions (traced 2026-12-13, X-11; ported, `peds::Threat` / `React`)

Pedestrians react to the players' cars only. Each frame FUN_00464040 builds one threat record per player car faster
than 0.5 m/s (+0xB0): position, x / z velocity direction and speed, the slide 1 − |dir · z row|, a π/8 cone and the
turn (steer beyond ±0.2 at 11 m/s). FUN_00464298 alerts the pedestrians in the 3 × 3 grid cells round it that
FUN_0046A1A0 accepts. FUN_0046A1A0 (offset = ped − car on x / z; k = clamp((mph − 50) / 80, 0, 1); R = 25 → 70,
r1 = 10 → 70, r2 = 7 → 12; widths w = 0.6 and w' = 1.2, 0.2 and 0.5 for two-wheelers, each widened by 2.5 × the slide):

| Case | Kind | Clip (slot index: `.cal` row) |
| --- | --- | --- |
| a stopped car within 8 m, ped on its polygon | 4 | pointing / squat / look / yell (20 / 21 / 18 / 19, not the last), then idle |
| behind the car, or beyond R | none | |
| off the path (lateral ≥ w'), outside the π/8 cone | none | |
| off the path, inside the cone, beyond r2 | 3 | alert (22), facing the car |
| off the path, inside the cone, within r2 | 2 | avoidLateralSpinRight (16; on the other side the next index, 17, SpinLeft) or avoidHop (14) |
| on the path beyond r1 | 3 | alert (22) |
| on the path within r1, lateral < w | 0 | avoidRun (13) |
| on the path within r1, lateral ≥ w | 1 | avoidRun (13) |

The perception (ped +0xE0) goes 2 → 3 (assess the nearest car each frame) → 4 (none) → 1 once no car is within
8.5 m. A reaction starts only from the idle reaction state 5: slots (2, a, b, c) played in states 0..3 (0x18 skipped),
state 2 held until the threat is gone. Kinds 0..2 first try the nearest closed edge of the polygon (across kind 3, a
fence: 8 / 9 / 10, at most 4 pedestrians and 69 % of the time; kind 4, an alcove: 5 / 6 / 7), run to its nearest point
(ahead, within 14 m), else probe along the escape and then its reverse (a hit on either: run to the hit and play the
pancake, 11 / 12 / 12); a dive turns the ground ray on. Afterwards the walker walks back to where the reaction began.

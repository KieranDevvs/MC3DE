# City geometry — `resources/city/<city>_<time>_<weather>.pck`

Resident city files in ASSETS.DAT (~8 MB each; also `_fog.pck` and `_bnd.pck` variants). Same memory-image
family as car definitions (word 0 = address of file offset 0x80). Code: `ModelLoader.LoadCity`;
viewer path `resources/city/<file>.pck:city`.

Atlanta (midnight, clear): **1,353 meshes, 10,893 VU batches** (all decoded since 2026-12-08; 7,920 before the packet-record fix below);
651 placed instances render a coherent city.

## Instances

City instance objects, vtable `0x0079FF88`:

```
+0x00 vtable
+0x04 float x, y, z     instance centre (world metres); mesh vertices are relative to it
+0x10 float radius      bounding radius
+0x14 ...               pointers; the first pointer that is a mesh header is the highest-detail mesh
```

## Mesh format differences from cars

- Batch header: `UNPACK S-32 x2` (unsigned) to VU **0x9E** / 0x1C5 (`PckMesh.IsBatchHeader`).
- Per-vertex streams relative to the header address: **+2** V4-8 (normal/light: X bit 0 = ADC, W = index
  into a colour table at VU 896), **+0x32** UVs (V2-16, or V4-16 = UV + second UV set), **+0x62** positions.
- Pre-lit through the colour table ("Colour table" below; `CityColourTable`, R-14). A vertex's index comes from one
  of three places:
  - the +2 stream's W byte;
  - one index for the whole batch: the +2 stream sent as masked V3-8 with STMASK 0x40404040, so W is filled from
    STROW's fourth word (the mesh compiler FUN_002AB0C0 does this when every colour is equal);
  - the mesh's **baked light sets** (below), for batches without a +2 stream.
- Mesh header: u16 material count +0x08, u16 **light-set count** +0x0A (read as a flag until 2026-12-20), pointer to
  the sets +0x14.
- **Light sets** (2026-12-20). The table holds one pointer per set, to materialCount × { ptr sizes, ptr streams }:
  sizes = { u32 packetCount, u32 vertexCount per packet }, streams = one pointer per packet to one colour-table index
  byte per vertex (written by FUN_002AA728, fixed up by FUN_002A9CC8 / FUN_002A9DF0 / FUN_002AA5E8). FUN_002A9A38
  draws a mesh with a chosen set; FUN_002A98C8 draws the meshes that carry their own indices. A 0x79FF88 instance
  draws set 0 (FUN_0024BDA8 → FUN_0024C330); a placement draws the set in its record's +0x1C, its number among the
  placements of its definition (FUN_00256E30 → FUN_00256FB8). In San Diego 377 of 378 definition meshes have exactly
  as many sets as placements, the other one more. Until 2026-12-20 the export left these vertices white: about 70 %
  of each city, so walls were evenly bright and lit windows did not stand out.
- **A stream can arrive in pieces.** The compiler packs each one the smallest way (FUN_002AAC28): runs of 8-bit deltas
  (STMOD 2 from a STROW start) at their own VU addresses, broken by single 16-bit vectors. `PckMesh` therefore fills a
  copy of VU memory and reads the finished batch from it. Reading one unpack at a time lost the UVs of 14 San Diego
  parts (the green roof edges of the towers) and the normals, strip flags and index of the masked batches.
- Material list entries may point at packet records **or directly at the VIF stream**. Packet records are
  **8 bytes** `{ ptr VIF stream, u16 qwc, u16 vertex count }`, exactly as many as the entry's count (car meshes
  have one record per material, padded to 16 bytes with 0xCD fill, which is why a 16-byte stride looked right).
  Until 2026-12-08 the reader stepped 16 bytes, so city materials kept only every other packet and stopped at
  the first non-pointer: 2,948 of Atlanta's 10,893 VU batches (27 %) were never decoded, the bulk of F-32's
  missing ground (the collision footprint with nothing drawn fell from 21 % to 3.6 %). Every batch of all four
  cities is now reached.
- Renderer: VU1 programs **0 and 14** (both take ADC from bit 0 of the +2 vector's X, like cars).
- Batches without a +2 upload (UV-only layouts) carry the ADC flag in **bit 0 of U**, for both V2-16 and
  V4-16 UVs (accepted when the batch starts with an ADC pair, as every strip does). This removed the long
  sliver triangles: Atlanta 123,676 -> 91,818 triangles; triangles > 6x the batch's median vertex spacing
  12,994 -> ~1,000 (mostly genuine long road/wall spans).

## City root (`City_Fixup`, traced 2026-12-13)

The resident city `.pck` root (file 0x80) is the city manager itself: `City_Fixup` (FUN_00259110) sets its vtable
0x625228 and fixes each field in place; the destructor is FUN_00257268, the per-frame update FUN_00257668. Values
are Atlanta dawn clear's.

| Offset | Field | Fixup / reader |
|---|---|---|
| +0x00 | vtable (file: root tag 0x7A0138) | set to 0x625228 |
| +0x04 | byte: loaded (1) | set by the fixup |
| +0x08 / +0x0C | count (18) / the 18 material variant tables (0x10 each, tag 0x7A1FB8) | TexDict_Fixup each; published as DAT_0070FA44 ("Textures and materials") |
| +0x10 | the sky hat's material table (12 entries) | TexDict_Fixup |
| +0x14 / +0x18 | count (7) / the zone records (0x14 bytes, FUN_0025D4A0): +0x00 → the district's name, a C string (resolved 2026-12-13; the packer placed each string just before a texture object): Atlanta `bh dt fwy lf mt ug we`, Detroit `dt fwy hp rr wf ws`, San Diego `be dt fwy hl ml pk`, Tokyo `asakusa ginza imperial shibuya shinjuku wharf`, so the zone records are the city's districts; only the fixup's loop walks the records by index, and no run-time reader of the name was found, +0x04 / +0x08 count / array of 0x1C-byte instance grid records (FUN_0024C548), +0x0C / +0x10 count / array of 0x60-byte placements (FUN_002571D0). Atlanta: 651 instances and 3,608 placements over the 7 | "Placed instances" |
| +0x1C | the potentially-visible-set object (FUN_0025B988): +0x00 instance count (651), +0x04 placement count (3,608), +0x08 / +0x0C pointer arrays to every instance / placement, +0x10 / +0x14 per-cell pointers (cell index FUN_0025B120, below root +0x268 cells) to { f32, run lists }, +0x18 byte: has cells. Per view (two; FUN_0025A460 resets them, with the view distances 650 / 1100, or 500 / 900 in split screen) FUN_0025A550 decodes the camera cell's lists (u16 entries: index & 0x3FFF, a run of (entry >> 14) + 1; bit 15 of the count merges the cell below) into visible lists: instances at +0x84 + view · 0x640 (count +0x64 + view · 4), placements at +0x1024 + view · 12000 (count +0x74 + …), and two more (+0x6C / +0x7C). The draws FUN_0024BAA8 (instances) / FUN_00256A60 (placements) walk them for the current view (root +0x1A0); "Visibility" below | R-06 (ported) |
| +0x20 / +0x24 / +0x28 | byte 1: use the PVS (the draws above test `+0x1C ≠ 0 && +0x20`) / f32 150.0: without the PVS, FUN_0024C1F0 draws a grid record's object only within 150 + its radius of the camera / byte: 0, set to 1 in game mode 5 (FUN_002575F0, which also resets the PVS) | |
| +0x2C / +0x30 | the destination / source colour tables (256 vec4 each) | FUN_00257720 recolours; DAT_0070FA40 ("Colour table") |
| +0x40..+0x18F | the embedded lighting parFileIO (vtable 0x6252D8, FUN_0025D320 → FUN_0055F268; `fog_*`, `m_globalLightMod` +0x128, …) | "Fog", "Lighting" |
| +0x190 | the sky hat / lightning object (DAT_00625224) | FUN_0025C948; updated by FUN_0025BD50 each frame |
| +0x194 | the instance grid owner (tag 0x79FFE8, 4,260 cells; DAT_00625094, refcounted at +0x1C by each grid record) | FUN_0024C4D8 |
| +0x198 | the placement grid owner (tag 0x7A00F0; DAT_0062518C) | FUN_00257160 |
| +0x19C | runtime: the camera's block (`+0x24..` the block bounds) | "Light grid" |
| +0x1CC / +0x1D0 | runtime objects (+0x1CC: a list of 0x18-byte entries updated by FUN_0058C7D8 each frame, FUN_0058C760 on unload) | — |
| +0x1D4..+0x224 | 21 texture references fixed through the texture dictionary class (DAT_0070E56C vt+0x24); Atlanta fills 5 (four 0x7A2320 texture objects, one 0x7A20E0 binding); released by refcount (+6). Atlanta / Detroit fill 0..4, San Diego 0..11, Tokyo 0 only. Atlanta midnight's: 0 a 256 × 256 PSMT8 skyline silhouette over a glow, referenced only from the root and read by nothing (no +0x1D4 load or base outside City_Fixup and the destructor, the registers after all 172 DAT_00615B40 loads followed; 2026-12-13): it is kept resident and never drawn; 1 and 2 128 × 128 PSMT4 grey noise and 3 a 64 × 64 PSMT8 strip of colour swatches, also bound by 276 / 158 / 31 0x7A20E0 bindings elsewhere in the pack (so the array keeps the city's shared textures resident); 4 the `none` binding. The bindings' owners
(2026-12-13): 1 and 2 are the detail shaders' (0x7B22B8) grains in their detail slot (+0xC); 3 is the base of the
class-2 `hdr_object` (template 5) and `double_sided_hdr_object` (7) shaders and a few single-texture ones, the colour
strip their `basecolor` tints; San Diego's 5..11 are base textures of single-texture, detail and `doublesided`
shaders (12..24 bindings each). Entry 0, the skyline, has no binding in any pack: only run-time code can use it. No code reads an entry individually through DAT_00615B40 or the manager's vtable 0x625228 methods (2026-12-13) | roles open |
| +0x228 | the streamed texture table (FUN_002BA660: +0x00 count pair 838 / 838, four pointer arrays; DAT_0070FA48): FUN_002B88FC looks a streamed level up in it by the texture's 11-bit index (+0x88 bits 21..31) | "Textures" |
| +0x22C / +0x230 / +0x234 | i32 −999 / −999 / byte 0 | the same in all 36 variants, +0x234's other three bytes 0xCD (the PC packer's uninitialised-heap fill: padding); no reader in the game (scanned: every DAT_00615B40 load with its register followed 60 instructions, the city code 0x240000..0x262000 and the manager's vtable 0x625228 methods); the port ignores them |
| +0x238 / +0x244 | the city bounds min / max (x, y, z) | FUN_002580B0 |

## Visibility (PVS, traced 2026-12-13, R-06)

The instance and placement draws (FUN_0024BAA8 / FUN_00256A60) draw only the current view's lists when the root's
PVS (+0x1C) is set and its switch +0x20 is 1 (every variant), else every grid record within root +0x24 (150 m) +
its radius of the camera (FUN_0024A668 → FUN_0024C1F0). The lists are rebuilt each frame per view by FUN_0025A550
(called from the city draw at 0x25BFDC with the view root +0x1A0 and the camera block's position). The PVS object
(fixup FUN_0025B988; Atlanta midnight clear values):

| Offset | Field |
|---|---|
| +0x00 / +0x04 | instance (651) / placement (3,608) counts |
| +0x08 / +0x0C | pointers to every instance grid record (vtable 0x6250C0: vt+0x10 the instance object's centre +0x2C, vt+0x14 the record's radius +0x18) / placement record (0x6251B8: world centre +0x50, radius +0x18); no null entries in the packs |
| +0x10 | per cell (root +0x268 of them) a 12-byte member record: s16 instance count, s16 placement count, → s16 instance indices, → s16 placement indices (the fallback walk's) |
| +0x14 | per cell → { f32 height, u16 instance run count (bit 15: a delta), u16 placement run count, the run words } or null; a run word is a first index (& 0x3FFF) and (word >> 14) more. Atlanta has 2,158 lists (970 deltas), Detroit 2,209, San Diego 2,391, Tokyo 2,691 |
| +0x18 | byte 1: has cells |
| +0x1C.. | run time per view (two): the disc table (+0x1C), its row count (+0x24), the radius it was built for (+0x2C, 10 in the packs), the fallback flag (+0x34 byte), the radius blend (+0x38, 0; no writer found), visible lists (+0x64 count / +0x84 instances (400), +0x74 / +0x1024 placements (3,000), +0x6C / +0xD04 and +0x7C / +0x6DE4 a second set, below) |
| +0x40 / +0x4C | bytes 1 / 1: the height gate / use the PVS |
| +0x44 / +0x48 | 650 / 1100: the fallback radius's bounds (FUN_0025A460, run only in game mode 5, sets 500 / 900 in split screen) |
| +0x60 | 10: the height margin |
| +0x7104 / +0x7108 | 800 / 800: each view's fallback radius |
| +0x710C / +0x7110 | 34 / 40 ms: FUN_0025AFF8(rate) sets 17 · 60 / rate and 20 · 60 / rate (FUN_001A7000 at 0x1A70D4: rate 30 when app +0x40 is 1 or the step mode +0x58 is 2, as in a race; 20 for step mode 3; else 60) |
| +0x7114 | per view, the radius rule's frame counter |
| +0x711C / +0x7120 | 40 / 10: the radius's shrink / grow steps |

FUN_0025A550(pvs, view, camera):

- Camera outside the city bounds (FUN_00258D38: root +0x238 < x < +0x244 and +0x240 < z < +0x24C): return, the lists
  are kept from the last frame.
- Its cell (FUN_00257C10: ⌊x / 40⌋ − root +0x274, ⌊z / 40⌋ − +0x278; DAT_00615B44 = 40) and the cell's list
  (FUN_0025B168 → FUN_0025B120: index z · width + x for 0 ≤ x ≤ width and 0 ≤ z ≤ height, both bounds inclusive,
  then index < +0x268; height −9999 and no list otherwise). No list when the camera is higher than the cell's height
  + 10 and +0x40 is set, or when +0x4C is 0.
- FUN_0025B200 clears the view's lists (and the members' +9 view bits).
- **PVS path** (a list with any runs): the instance runs are expanded into a buffer; a delta cell's are then merged
  with the x − 1 neighbour's (read with its counts unmasked; no delta's neighbour is a delta in any city): each
  neighbour index is looked for by a forward scan of the own (ascending) entries; a match marks the own entry 0xFFFF
  and drops the neighbour's, anything else is appended. So a delta list is the symmetric difference with its
  neighbour (the data agrees: 965 of Atlanta's 970 delta lists share entries with their neighbour). Each entry
  other than 0xFFFF is listed when its sphere passes FUN_0039C830 (the six planes of the culling context's view
  frustum, built by FUN_00531A18 as FUN_005318D0 builds the camera's: left, right, near, bottom, top, far; a
  plane distance above the radius culls) and the occluders (FUN_0039E8E0). The placements the same. Then the
  view's fallback radius = +0x48 + (+0x44 − +0x48) · +0x38 (1100) and the counter 0.
- **Fallback** (no list, or one with no runs): the disc FUN_0025B3A8(radius) (rebuilt when the radius changes): n =
  min((int)(2 · radius / 40) − 1, 100) rows, row k at dz = k − (n − 1) / 2 with half width (int)(√(radius² −
  (40 · dz)²) / 40) cells (both stored as bytes). FUN_0025B4F8 walks the rows, each cell x from −half to +half: its
  centre (FUN_00257D20: ((x + origin) · 40 + 20, 0, …)) with radius 40 · 0.70711 is tested against the 0x70000790
  matrix only (left, right and near: VCLIP with the "+" mask 0x555 after `ctc2 0`), and the occluders only when
  DAT_006BDA75 is set (cleared at 0x39BFDC, never set). A passing cell's members are added by FUN_0025B718 (index
  z · width + x, 0 ≤ index < +0x268): each not yet flagged for the view, while the instance count is below 399 (it
  breaks at 399), when FUN_0024A258 passes (FUN_00531C20: the camera's six planes; and the occluders), flagged;
  placements the same up to 3,000. Then the radius follows the measured frame time DAT_00618E58 (EE timer, s) ·
  1000: above +0x7110 the counter counts up and from the fifth such frame each shrinks the radius by +0x711C (not
  below +0x44); below +0x710C the counter counts down and when it reaches 0 (or was 0) it restarts at 10 and grows
  the radius by +0x7120 (not above +0x48); in between nothing changes, the counter
  included. A race frame is two 50 Hz vblanks, 40 ms, exactly the slow threshold, and FUN_00433440 stores the raw
  timer difference (counts · 3.390842e-9 s), so about every other frame lies above it and the radius always shrinks
  to +0x44. Measured on PCSX2 (2026-12-20, the title screen's live Atlanta with its traffic, read over PINE): 500 frames of 39.74..40.16 ms,
  240 above 40; thresholds 34.000 / 40.000, bounds 650 / 1100. With +0x4C cleared in memory to force
  the fallback, the radius went 1100 → 650 in 33 frames (1.5 s; the first six ran 42..68 ms), the counter counting
  late frames only, and stayed; the PVS path set it back to 1100. Ported as `CityVis::advance`: a 25 Hz clock of real
  time whose every other frame is late (PCSX2 has no pattern in the order; the port's is fixed).
- With DAT_700005A0 set, each listed object is also tested against a second frustum (view + 1, or 3 for view 1) with
  |depth| < 100 into a second set (≤ 50 instances, ≤ 100 placements), drawn in pass 8 through vt+0x24 when root
  +0x1D0 is set (FUN_00563C58). Traced and ported 2026-12-20
  (`cityvis::EnvView`, `CityVis::env_mask`; GU-126):
  - The frustum is the car environment map's: the view draw (0x1A1F24 sets DAT_700005A0 = 1, 0x1A1F40 clears it
    without city +0x1D0 or a car) puts it 1 m above the view's car, along the line to the camera (FUN_002410D8), with
    the manager's camera +0x3C and its own occluder set (FUN_0039E818 for view + 1).
  - vt+0x24 (instances 0x24BF98, placements 0x256DD0) takes the mesh FUN_0024C970(object +0x2C, LOD 1, k 0), else LOD
    0's: no pack of any city has a LOD 1 k 0 mesh, so it is always slot +0x14 (buildings, facades, markings); roads,
    signs and trees are not reflected. FUN_00563998 queues it (placements first, then instances, at most 0x80 entries of 0x50 bytes: mesh, light set,
    matrix, record, distance to the car, material table) when its sphere also passes the +0x3C camera.
    FUN_00563C58 sets DAT_006BE588 = manager +0xC = 1 around the draw, so textures with a thumbnail always use it.
    The fallback path leaves both lists empty (FUN_0025B200 clears their counts).
  - The export marks these parts `extras.mc3.reflected`.
- **Props' fade colour** (FUN_0038C520, traced 2026-12-20): every mesh pass sets the base colour DAT_70000080 = 0xFFFFFF
  with an alpha from the prop's mesh fade byte b (+0x203C; 0 = skipped) and the pass: a = 255 in passes 2, 4 and 0x40
  and 0 in the others while b ≥ 0x40; below, a = 4b in passes 2, 4 and 0x40 and 255 − 4b in the others; alpha =
  (a + 1) >> 1. So only the last quarter of the fade
  shows. Pass 0x20 blends (Cd − Cs)·As + Cs, where the inverted alpha makes 0 opaque. Ported 2026-12-20:
  `propglow::mesh_strength`, `Renderer::set_view_fades`.

- **Draw order** (traced 2026-12-20). In each pass FUN_00256A60 walks the view's placement list (slot 2), then
  FUN_0024BAA8 its instance list (slot 3), both first to last (the placements last to first in pass 0x20, where
  neither FUN_00256FB8 nor FUN_0024C330 draws anything), then FUN_0038C520 the collected props (slot 4) last to first.
  Each object draws its mesh for the pass with all its materials before the next object (in pass 8 the +0x14 mesh,
  then the +0x20 one). So the PVS's index order, not distance, decides which of two overlapping trees blends over the
  other. Ported 2026-12-20: `CityVis::ranks`, `PropGlows::meshes`, `Renderer::set_view_order`.

Ported: `mc3_assets::pvs` reads the object and grid, `mc3::cityvis` runs FUN_0025A550 per view (two; the views'
draw masks go to the renderer, `Renderer::set_view_mask`), the exporter tags each city part with its object
(`extras.mc3.pvs`: kind 0 instance / 1 placement, index). GU-124.

## Placed instances (shared buildings, roads, trees)

Besides the `0x79FF88` instances (world-space bounding centre, LOD meshes at `+0x14..+0x24`), most of the city is
**placed instances** of shared definitions:

```
placement (0x60-byte record, FUN_002571D0; the tag 0x7A00B8 is its run-time vtable at record +0x10, so offsets
           here are from the tag; 3,608 in Atlanta)
  -0x04 -> definition (record +0x0C; the draw FUN_00256E30 passes it to FUN_00256FB8)
  +0x08 f32 radius   +0x0C u32 index of this placement for its definition
  +0x10 3x3 rotation, rows (row-vector convention)   +0x34 translation: the 4x3 matrix at record +0x20, uploaded
        alone as four V3-32 rows (FUN_002ADAF8)
  +0x40 world bounding centre (= local centre * R + T; vt+0x10 returns record +0x50)
  +0x5C is the NEXT record's definition pointer, not this one's
definition: an instance object whose vtable (tag 0x7A0090) is at +0x28 (FUN_0024C138), followed by
  +0x04 local bounding centre, +0x10 radius, +0x14.. LOD meshes, +0x48 name ("a_inst_low_60s_03x")
```

231 definitions; all 3,608 placements resolve this way in all four cities (Detroit 5,156, San Diego 5,008, Tokyo
7,688) and their local centre through the matrix lands on the record's world centre (error < 0.0002 m). Definition
meshes are in definition space, already around the local centre (bounding-box middle = local centre), so a
placement draws its meshes through the matrix alone; `0x79FF88` instance meshes are centre-relative and drawn
translated by the centre (vt+0x18 returns +0x2C, FUN_0024BDA8). Until 2026-12-08 the exporter read the
definition at +0x5C (1,953 of Atlanta's placements took their neighbour's definition, 7 none) and added the local
centre a second time (a median 14.5 m shift): that, not missing data, was most of F-32's missing ground (the
Atlanta footprint with collision but nothing drawn fell from 34 % to 21 %).
Every one of the 1,353 mesh headers is referenced from one of these two instance types.

## Textures (decoded) and materials

Solved via the game's per-level texture accessor (`FUN_002b7cd0`), which reads a texture object's
**per-level stream pointers**: `{ resolved, offset, ref }` at `+0x48 + 12*level`, level count byte at
`+0x86`, TEX0 at `+0x10`; texel data = resolved + **0x90** (a slot-style header precedes each texture).

- Resident levels (`ref` pack bits 0): `resolved` points inside the city .pck (18 in Atlanta).
- Streamed levels (all `ref` pack = 123, the runtime index of the city pack): data = city `.ppf` slot
  `ref & 0x7FFFFF` + `offset` + 0x90. Up to four textures per slot (offsets 0, 0x4100, 0x8200, 0xC300...).
- Texels: PSMT8/PSMT4 swizzled as PSMCT32 (same as vehicle packs), CLUT (32-bit, CSM1) after this level's
  indices. The object's "total" covers the whole mip chain; level 0 needs only indices + CLUT.
- Atlanta: 3,061 texture objects, **3,049 decode** (`mc3de citytex`). Level 0 decodes correctly for every texture
  (checked against level 1 with `mc3de citytex --all-levels` in all four cities). Only level ≥ 1 of small PSMT4
  textures was scrambled; every level decodes now (F-05, 2026-12-07): the level word +0x08 is the upload (bits
  0..4 log2 width, 5..9 log2 height, 10..15 format), FUN_002B7ED8 writes each level at fresh blocks in that format
  with buffer width ⌈w / 64⌉ and samples it with TEX0's TBW (`Gs.ReadT4AfterUpload`); the smallest levels are
  uploaded in their own format, so their texels are linear.

**Materials** (`CityMaterials.cs`):

- City header `+0x88` = 18 material tables, `+0x8C` -> first table header (tag `0x007A1FB8`:
  `{ tag, ptr entries, u16 count = 1,329, u16 capacity }`). The 18 tables are **material variants**: every
  instance and placement record chooses one with its byte +0x0A (tag −6 from the 0x79FFB0 / 0x7A00B8 tags); the
  draws FUN_0024C330 / FUN_00256FB8 pass root +0x0C + byte × 0x10 to FUN_002A9A38, which takes
  entries[material ID] with no fallback. They differ from table 0 in 250..520 of Atlanta's 1,329 entries (other
  facade, sign and billboard textures) and all 18 are used (Atlanta instances 0..17, placements 0..17). City
  root **+0x10** is a 19th table (12 entries in Atlanta), the sky hat's: FUN_0025C1E8 draws the sky with it
  (FUN_002A98C8(mesh, root +0x10)). Until 2026-12-08 the exporter took every material from the first table that
  had an entry, so the sky showed city textures (foliage, grass, a stone wall, water) and records drew table 0's
  variant.
- A city mesh's `+0x0C` points at **u16 material IDs** (global, 0..1,328) — unlike cars, no leading word.
- Shader objects are small and **packed back to back** (an earlier reading of "texture pointers at a 12-byte
  stride" was neighbouring 12-byte shaders). Layouts by type tag, Atlanta counts over the 18 tables:

  | Tag | Count | Layout | Meaning |
  |---|---|---|---|
  | `0x007A1EF8` | 1,951 | `{ tag, 0, tex }` | single texture |
  | `0x007A1FC8` | 533 | `{ tag, flags, tex [, rgba f32 x4] }` | class 2, template (flags >> 15) & 0x7F: `0x2430002` = 6 `doublesided`; `0x3428002` = 5 `hdr_object` with `basecolor` = the RGBA (0..255; tint rgb / 255, alpha ((a + 1) >> 1) / 128) |
  | `0x007B2318` | 1,151 | `{ tag, 0x7808010, base, layer, rgba f32 x4 }` | **window**: base alpha (0/255) masks the panes (RGB black); the layer (lit interiors) uses the mesh's **second UV set** (V4-16 `zw`; distinct from `xy` in 643/687 materials), tinted |
  | `0x007B22B8` | 434 | `{ tag, 0x7020011, base, detail, su, sv }` | **detail**: a shared 128x128 PSMT4 alpha-only grain (RGB 0, alpha 0-30) tiled `su x sv` (2-16) over the base UVs, blended `Cd * (1 - As)` |
  | `0x007B21F8` | 18 | `{ tag, 0x14, tex, rate f32, frames u8, textures }` | **animated sign** `city_texanimation` (corrected 2026-12-22: class 0x14 of shader manager 3, vtable 0x635B10, not the car's brake glow): FUN_00597958 binds frame (int)(rate · clock) mod frames. Ported (GU-189): `CityShader.Frames`, exported as `extras.mc3 = { kind: "frames", frameRate, frames }` |
  | `0x007A1F58` | 18 | named (`water.shader`, `road_reflector.shader`) | special |

  Texture fields point at a texture object or a binding (`0x007A20E0`, texture at `+0x0C`).
- The passes are spelled out in `shaderlib/city/*.shadert` (see `docs/engine/overview.md`): `city_window`
  pass 2 = window texture at texsrc 1 x `WindowTint`, blend `destalpha one` (additive through the base's
  alpha); `city_window_daytime` pass 2 = reflection env-map (`texgen reflect`, VU `city_reflect_ci`) added
  the same way; `city_road` pass 2 = detail scaled `scales/scalet`, normal blend; `city_facade` writes alpha.
- Viewer (`CityShaderBake`): detail is baked exactly (tiled into an upscaled base, max 512 px). Windows are
  **approximate**: panes get the layer's mean colour x tint, since WPF can't sample a second UV set per
  pixel. The port's renderer should sample the layer at `Uv2` through the base alpha mask.
## Textures (earlier notes)

City textures are the TEXTURE.DAT `.ppf` packs, whose slots are raw GS memory images with no objects.
Their descriptors are **city texture objects** in the resident file (type tag `0x007A2320`, ~9,000 TEX0
values in Atlanta, mostly PSMT8/PSMT4 16-128 px):

```
+0x00 type tag 0x007A2320
+0x04 u8 ?, u8 ?, u16 (e.g. 0x0115)            candidate slot number
+0x08 u32 level-0 upload word (e.g. 0xA6)       log2 w (bits 0..4), log2 h (5..9), format (10..15), FUN_002B7ED8
+0x0C u16 index bytes/256, u16 total bytes/256
+0x10 u64 TEX0 level 0 (TBP0 = 0, assigned at runtime)
+0x18 u32 level-1 id, u16/u16 sizes, +0x20 u64 TEX0 level 1 (next mip)
```

Settled (2026-12-07, F-05): the "id" is each level's upload word (log2 width, log2 height, upload format), and
each level is its own GS upload at fresh blocks (FUN_002B7ED8), read through a GS local-memory emulation
(`Gs.ReadT4AfterUpload`); see "Texels" above.

## Type tags are not code addresses

The "vtable" words at the start of serialised objects (0x0079xxxx-0x007Bxxxx: meshes, shaders, texture
bindings, city instances...) lie **beyond the main executable's loaded image** (which ends at 0x715D3C), and
no other code module on the disc is loaded there (`preploadorder.exe` in ASSETS.DAT is a Windows PE build
tool). They are type tags written by the PC-side packing tool, mapped to the game's own classes by the
loader at runtime. To find a class's code in Ghidra, locate the loader's type registry rather than
cross-referencing the tag values.

## Collision (`<city>_bnd.pck`)

Pck version 9, root fixup `FUN_002C2988`; a Rockstar physics-library layout (instances -> archetypes -> bounds,
bound type byte at `+4` dispatched by `FUN_0046CB28`). Reader: `src/MC3DE.Formats/Physics/CityBounds.cs`;
export: `mc3de collision <archive> atlanta out.glb`.

```
root  +0x00 u32 vertex count, +0x04 polygon count, +0x0C -> level
level +0x00 / +0x04 -> instance, +0x08 -> instance[0x40] array, +0x0C count, +0x10 -> bound collection
instance +0x04 -> archetype; archetype +0x0C -> bound
bound +0x04 u8 type, +0x08 AABB min, +0x14 max, +0x4C vertex count, +0x50 polygon count,
      +0x68 -> f32[3] vertices, +0x6C -> polygons, +0x70 -> u32 material list (global ids)
polygon (32 bytes): f32 normal[3], f32 area (low byte = material index), u16 vertex[4] (vertex[3] == 0 ->
         triangle), u16 neighbour[4]
```

**Surfaces.** The low byte of a polygon's area word indexes the bound's material list, whose entries index
the material manager's array DAT_00618880. Its constructor FUN_003A9528 → FUN_003A3B08 makes `default` itself in slot
0 (count 1); FUN_003A9628 then loads `physicslib/physicslist.txt` in order (29 names: alley, cobblestone, death,
default, dirt, ... wood), giving each new name the next slot. A known name's file is dropped: FUN_003A9628 refills only a
material still called `_default` (0x3A96E4), and slot 0 is called `default` (FUN_003A30A8), so it keeps the
constructor's values (FUN_003A8FB0: friction 1, elasticity 0.1, no particles) whatever `default.physicst` says (elasticity
0, `ptxindex` 4). An inline `mtl <name>` block in a bound goes through FUN_003A9748, which also returns a known name's
material unread: every `.bnd` on the disc names `default` (56 blocks) or `ragdoll` (1). So the ids are
0 default, 1 alley, 2 cobblestone, 3 death, then 4 dirt on as in the file; out of range is slot 0 (FUN_003A3FD8).
(Until 2026-12-20 the file's order was taken as the ids, which swapped the first four: San Diego's sea was `default`
and its brick plazas, one under a race checkpoint, `death`. `PhysicsMaterials`, `Surfaces::load`.) The list length is not
stored next to it (+0x74 = 0x18 in both Atlanta bounds, which hold 15 and 13 ids); the largest polygon index bounds
it. Checked on Atlanta: `wall` polygons have mean |n.y| 0.16, `road`/`sidewalk`/`grass` 0.99-1.0. Atlanta's main
bound: wall 8,413, sidewalk 3,915, grass 3,245, road 2,852, dirt 1,105, cobblestone 580, interior 476, fwy 337, ...
The collision export names each mesh `<bnd>#type<T>#surface=<name>`.

The surface files (`physicslib/<name>.physicst`) are read by FUN_003A3668 (base: `elasticity:` +0x2C,
`friction:` +0x28) and FUN_003A9088 (SURFACE: `drag:` +0x34, `width:` +0x38, `height:` +0x3C, `depth:` +0x40,
`ptxindex:` +0x44/+0x46, `ptxthreshold:` +0x48/+0x4C, `SndFx:` +0x50). The car wheel copies them in FUN_002687B0
(vehicle-physics.md "Surface").

Atlanta: type 9 = the whole drivable city (25,395 vertices, 21,617 polygons -> 33,511 triangles); buildings are
hollow walled blocks. Type 10 = a small low mesh (191 vertices, 98 quads; near y = 0..7). All four cities hold exactly
these two bounds (one type 9, one type 10) and no other bound types.
## Render passes and GS state (alpha test, blending)

The city draw loop (`FUN_0024A810`) walks render passes as a bitmask (1, 2, 4 ... 0x800) and, per pass, calls
every registered renderer (18-slot registry `DAT_00615B08`, filled with `FUN_0024A770(slot, renderer)`). The city
registers an instance renderer (slot 3, 0x10A4 objects) and a placement renderer (slot 2, 0xE19 placements),
both with pass mask 0x4E. Their begin method (`FUN_00256268`) writes the render-state block in scratchpad
(`0x70000060..`), which `FUN_002AD1D8` turns into GS registers. The object draws (FUN_0024C330 instances,
FUN_00256FB8 placements) pick the mesh by pass through FUN_0024C970(object +0x2C, LOD, k) = the pointer at object
+0x3C + k·4 + LOD·0x14 (falling back to the other LOD), i.e. tag +0x14 + k·4 (traced 2026-12-14 from the listing):

| Slot | k | Content | Pass | `ALPHA_1` | `TEST_1` | Other |
|---|---|---|---|---|---|---|
| +0x14 | 0 | buildings, facades, markings | 0x8 (first) | 0x0A: Cs | ALWAYS | `ABE` off, constant alpha 0, z write |
| +0x18 | 1 | roads, ground | 0x2 | 0x0A: Cs (no blend) | ALWAYS | z write, As written |
| +0x1C | 2 | reflected objects (mirrored lamp / sign glows) | 0x4 (LOD 0 only, FUN_002A98C8) | 0x48: Cs*As + Cd (additive) | ALWAYS | no z write; into phase 4's target (glow.md "Phase 4"), base colour `m_reflectedObjectColorMod` |
| +0x20 | 3 | signs, glows, road reflectors | 0x8 (second, FUN_002A98C8) | 0x0A: Cs | ALWAYS | `ABE` off, constant alpha 0, z write |
| +0x24 | 4 | trees, foliage | 0x40 | 0x44: (Cs - Cd)*As + Cd | GREATER `DAT_00615B3C` | AFAIL = RGB only |

Until 2026-12-14 this table (and the exporter) put +0x14 in pass 2, +0x1C in pass 8 and +0x20 in pass 4, read from
the slots' contents rather than the draw: the buildings then wrote alpha 0x80 before phase 4, which added the whole
mirrored sky to them and fed the frame-buffer glow (white, washed-out lower storeys), and the signs in +0x20 went into
the reflection target, drawn without the city's depth (ghost facades over the buildings).

Render-state block slots decoded so far: `0x60` cull (2/1, flipped for reflections), `0x68` PRMODE FGE (fog),
`0x6C` blend set (index -> `ALPHA_1`, or `0x100xx` = raw value `xx`), `0x70` ATST, `0x74` AREF (0..255,
-> (v + (v >> 7)) >> 1), `0x78` z test, `0x7C` z write (0 -> `ZBUF.ZMSK`), `0x84` colour mask, `0x8C` PRMODE ABE
(blend enable), `0x90` AFAIL, `0x94` PRMODE IIP, `0x80`/`0x98` constant colours, `0x10C` dirty mask. The city
default (`FUN_0024ABC0`) is ATST GREATER, AREF 0x6E (-> 0x37 = 0.43), blend set 0; the blend pass's reference
`DAT_00615B3C` is 0xCC (static, never written; read at 0x24B9CC / 0x256984), i.e. AREF 102 = 0.80.

The engine follows this exactly per placed part (`extras.mc3.pass` in the glTF, `mc3_assets::Pass`), in the
game's pass order, emulating AFAIL = RGB only with two draws (texels above AREF write depth, the rest do not).
Some road decals have colour in alpha-0 texels: drawn in the opaque/decal passes, that colour is visible.
## Sky, fog and variants

- Sky hat: object `0x007A0148` (4-byte aligned; tag shifted like the others in Tokyo) `{ tag, +4 -> "skyhat",
  +0x0C u32 count (2), +0x10 -> mesh[count] }`; a dome of radius ~100 m and height ~43 m, drawn around the camera
  (renderer slot 0). `skyhat_<city>_<time>_<weather>.parfileio` gives `m_clearColor`, lightning (weather.md),
  `offset` and `layer0..7`. In the game object (pack object = game +0x24): +0x30 mesh count, +0x34 / +0x38 meshes,
  +0x54 layer angles and +0x74 `layerN` speeds (FUN_0025BD50 adds speed × 1/60 per frame, wrapping at 360), +0xE4
  `offset`. The draw (FUN_0025C1E8) places the mesh at the camera + `offset`, rotated by layer 0's angle (degrees),
  and uses the **first mesh only** for the main view (FUN_0025BF50), whose constant colour is object +0x100 (pack
  object +0xDC) = **(1, 1, 1, 0.5)** in all 36 packs: GS alpha 0x40, so the sky blends at half. Its vertex colour is a
  constant V4-8 row at +128 (110 in San Diego midnight clear, 132 in Atlanta dusk clear), scaled by 1 / 255 in the VU
  program and not by 1 / 128 (corrected 2026-12-20: the sky was drawn about 2.5 times too bright; a PCSX2 capture of
  the title reads 12.6 / 12.5 / 10.5, the port 15.2 / 14.5 / 13.6 after it). The second mesh is the reflection sky
  (0x561EDC mirrored, 0x56354C). In rainy variants the constant colour is (0.5 + 0.5 × flash) × 255. Every pack
  has angles and speeds 0 and every skyhat file `offset` 0, so the sky is static. The export emits the first mesh
  as pass `sky` and the second (pack +0x14) as `skyreflect`, which only the car environment map draws (vu1.md "The
  environment map").
- Water (`water.shadert`, named class-1 shader 0x7A1F58 with the template name at +0x28; 7 in Atlanta, 10 Detroit,
  23 San Diego, 54 Tokyo meshes): the record holds the compiled passes (+0x1C pass 1's texture-matrix container,
  +0x24 → the next pass record: texture slot +0x08, container +0x14, next +0x1C), matching the template's PS2
  section. Pass 1: colorwrite a, scales / scalet 0.25, slidet sawtooth 1·frac(0.04 t) + 0.5 (destination alpha
  only). Passes 2 and 3: alphablend, ps2blend Cs Cd As Cd, colorwrite rgb, basecolor (255, 255, 255, 200), scales /
  scalet 0.5, slides ±frac(0.013 t) + 0.5, slidet frac(0.023 t) + 0.5 (wrapped into [0, 1] by FUN_002AF440), cull
  none; no alpha test of their own, so the slot's defaults (NOTEQUAL 0, failing texels discarded, z write, fog).
  The engine draws pass 1 first, alpha and depth only (`fs_water_alpha`, GU-128). The remaining
  two blends share one RGB fragment. Each pass independently rejects a zero alpha byte before
  writing depth. Thus a nonzero first pass can occlude later geometry even when both RGB layers
  are transparent. The first layer alone supplies frame alpha to the glow pass (glow.md).
- Specular (`city_specular.shadert`, named class-1 shader; one record each in Atlanta, Detroit and San Diego, none in
  Tokyo): pass 1 the base texture (slot +0x10) at basecolor 127 (vertex colour × 127 / 255), colorwrite rgb, fog;
  pass 2 (+0x24 → the next pass record: state +0x00, texture slot +0x08 = the SpecularMap, container +0x14 with
  scales / scalet 0.75 and slides / slidet 0.5) runs `city_reflect_ci` (vu1.md: s, t = 0.75 · (clip x, y / w +
  clip-space normal x, y) + 0.5), blended (Cs − 0)·As + Cd, no fog, basecolor (255, 255, 255, 100): specularity 200
  → (200 + 1) >> 1. The compiled state bytes carry both colours (`c8 7f 7f 7f 00` and `c8 ff ff ff 64`). The engine
  draws both passes in one fragment (scene.wgsl kind 4, the reflection added after the fog). The class-2 template 2
  `city_window_daytime` (the same reflection over windows) is used by no city pack: every window shader (0x7B2318,
  flags 0x7808010) runs template 1 `city_window`.
- Road reflectors (`shaderlib/city/road_reflector.shadert`, named class-1 shader; 37 records across the four
  midnight-clear cities; parts in mesh slots +0x14 / +0x20, i.e. pass 8: Atlanta 31, Detroit 270, San Diego 47): the record's
  +0x2C is the mask of render states the material sets, 0x339 = cull, blend, alphafunc, alpharef, basecolor and
  colorwrite (the template's list), and +0x08 → a compiled state block whose fourth word is the base colour
  (0x80FFFFFF or 0x40FFFFFF: white, alpha 1 or 0.5). The template's `ps2blend 0 0 As Cs 0` is Cs (overwrite) and
  `alphafunc always`, so these meshes replace the colour behind them instead of adding; depth write and fog are
  the slot's (pass 8: z write) and `colorwrite rgba` writes As. The engine draws them in Pass::Overwrite (no blend,
  z write, As) in the decal step (until 2026-12-14: no z write, in the additive step).
  (The reflector studs use `shaderlib/road_reflector.shadert`, a normal blend; reflectors.md.)
- Class-2 templates (tag 0x7A1FC8, template (flags >> 15) & 0x7F; `ModelLoader.TemplatePass`): FUN_002B3B30 applies
  the template's states over the slot's and restores exactly the template's state mask afterwards. Slot states
  (FUN_00256268, after the defaults reset; AFAIL KEEP unless set): opaque (pass 2) ABE 1, ALPHA 0x0A (Cs), ATST
  ALWAYS, z write; additive (4) ABE 1, 0x48, ALWAYS, no z write; decal (8) ABE 0, ALWAYS, z write; blend (0x40)
  blend set 0 (normal), GREATER AREF 0xCC, AFAIL 3 (RGB only). Templates 5 `hdr_object`, 6 `doublesided`, 7
  `double_sided_hdr_object` set blendset normal, alpharef 45 (AREF 22) and GREATER (5 also alphablend 1), so in
  the opaque / additive slots they blend normally with texels at alpha ≤ 22 / 128 discarded (z write per slot),
  in the decal slot 6 / 7 alpha-test without blending and 5 blends, and in the blend slot the pass / fail pair
  uses AREF 22. Template 3 `city_window_cutout`: ps2blend Cd Cs As Cs ((Cd − Cs)·As + Cs), alpharef 250
  (AREF 125), LESS, failalpha RGB only (every texel draws colour, only those below 125 write depth); it sets no
  alphablend, so in the decal slot (ABE 0; Detroit 1 part, San Diego 3) it writes Cs (Pass::TemplateCutoutDecal), and
  in the blend slot it draws among that slot's meshes (Pass::TemplateCutoutBlend). Template 8 `doublesided_prop`
  (Tokyo: 26 blend-slot parts, 2 opaque) sets only cull none, which every slot already has (the defaults' cull 0), so it
  draws as the slot; no sky mesh has a template material in any of the four cities. The template materials draw among
  their slot's meshes in mesh order (the renderer draws a slot's passes as one group, per model in primitive order).
  **Props (GU-183, 2026-12-21).** A prop material bound to template 5, 6 or 7 does the same to the prop begin's states
  (FUN_002B3B30): normal blend, GREATER AREF 22, its own `basecolor` (the tint, alpha 0x80), so no distance fade, and
  6 `colorwrite rgb`. Counted over the dawn and midnight clear libraries of the four cities: about 4,950 uses of 5, 404
  of 7 and 4 of 6 in pass 0x20, 172 of 6 in pass 0x40; the garage libraries have 8 of 5, 8 of 6 and 2 of 5 on a
  `reflect` mesh. They are the lit signs and tubes, and with As written they feed the frame-buffer glow. Until then the
  port drew them as plain props: untinted, frame alpha 0. Exported as `extras.mc3.states` plus the tint
  (`ModelLoader.PropTemplate`), drawn by `Pass::PropTemplate` / `PropTemplateAlpha` in the props' own steps
  (`prop_template_pass`). Template 8 only sets cull none, which props have already.
  Counts per slot: the exporter's "class-2 template materials by slot" warning (Tokyo dawn clear since the slot
  correction of 2026-12-14: 5,028 hdr_object parts in the decal slots +0x14 / +0x20, 1 in the additive slot +0x1C).
- `tune/<city>_<time>_<weather>.gma` (36 + 4 `_garage`, 768 bytes): three 256-byte ramps (R, G, B; e.g. sd dusk
  clear starts 0, 0, 1, 2, 3, 5 … and ends at 255): per-variant gamma / colour lookup tables. The executable
  contains no `gma` string at all, so the PS2 game never reads them (likely for another platform's build).
- `<city>_<time>_<weather>.parfileio`: `fog_color`, `fog_start`, `fog_end`, `fog_clamp`, ambient/directional
  light, glow/flare, reflection and road-shine settings, and a Brightness/Hue/Saturation/Value colour filter.
- Streamed texture packs: every variant streams from `<city>_midnight_<weather>.ppf`. Level_Load (0x1A8E70) formats
  `$/resources/city/%s_midnight_%s` from the city and weather only and opens it as stream pack 123 (FUN_0042E8D8 →
  FUN_0042CC80, extension `ppf`). The dawn/dusk files are never streamed: most are missing or stubs, and Tokyo's
  (5.9 MB each, against 62 MB for midnight) hold only a subset (`ModelLoader.CityTexturePack`).
- Streaming (F-39, traced 2026-12-13): only texture levels stream. The texture bind (vt+0x2C FUN_002B8718) works by
  the mode DAT_00615FEC: 3 (the default) binds as is; the city instance / placement draws (FUN_0024B2B0 and its twin,
  and FUN_003071FC) set 2 and restore 3, FUN_0026E7E0 sets 0 (nothing writes 1). Mode 2: when the level index +0x86 is
  below the draw's level DAT_006BE810 (FUN_002B6FF0: round(log2(x · DAT_00615FE8)), DAT_00615FE8 = 1) or the drawn
  object's byte DAT_006BE588 is set, a texture with a thumbnail (+0x88 bits 21..31, an index into the city root's
  +0x228 table) draws it; otherwise the level's stream entry (+0x3C + 12 · +0x86) is requested (FUN_0042CC30, priority
  3) when not loaded and marked used when it is, and a request that fails also falls back to the thumbnail (or no
  texture). Mode 0 only falls back, never requests. The +0x228 table (FUN_002BA660 relocates its four arrays) holds
  per texture 0x80 bytes of 4-bit texels (16 × 16) and a 0x40-byte CLUT (16 colours), which FUN_002BA1F0 uploads once
  per frame (stamped with the frame counter DAT_700005C0) through GIF packets. Layout (decoded 2026-12-13): root +0x228 → { +0x00 u16 count, u16
  count (838 / 838 in Atlanta midnight), +0x04 → texels (0x80 bytes each: 16 rows of 16 4-bit indices, low nibble
  first), +0x08 → CLUTs (0x40 bytes each: 16 RGBA colours, alpha 0..128), +0x0C → per-entry frame stamps, +0x10 →
  per-entry u16 upload addresses }. A texture's index (+0x88 bits 21..31) is 1-based (FUN_002BA1F0 subtracts 1; 0 =
  none); Atlanta's 3,061 texture objects use 822 distinct indices (18 none).
- Tokyo (added in Remix) was packed by a later tool build: every type tag is 0x488 higher (city root 0x007A05C0,
  textures 0x007A27A8 as in the vehicle packs). `CityTags.Delta` derives the offset from the root tag.
### Fog (FUN_00257D78 → FUN_002AE4F8)

Each frame the city manager sets the fog from its parFileIO (manager +0x40): colour = `fog_color` + 0.1 × the
lightning flash (FUN_0025BFF8 on the lightning object at manager +0x190: for 0.2356 s after a strike,
(cos(40 t) · 0.5 + 0.5) × its strength), clamped to [0, 1]; start = `fog_start`, end = `fog_end`, clamp =
`fog_clamp` (each lerped towards the `indoor_*` values with weight 0, i.e. not). FUN_002AE4F8 writes the colour to
GS FOGCOL (register 0x3D) and uploads to VU memory 0x20: end, 255 / (start − end), (1 − clamp) × 255 and
(1 − threshold) × 255 with threshold 0. So the per-vertex GS fog value is F = clamp((d − end) × 255 / (start − end),
(1 − fog_clamp) × 255, 255): no fog before `fog_start`, linear to `fog_end`, and at most `fog_clamp` fog. A second
mode (FUN_00257D78 with a non-zero flag) uses start × (1 − flash), end × `lightfog_scale` and clamp 1. FUN_00256268 sets
PRMODE FGE = 1 for all city passes (block slot 0x70000068), additive ones included: the GS fogs the source colour
before blending, so additive lights fade towards FOGCOL × As rather than to black.

## Global lighting and colour filter (F-40)

### `city/<city>/<time>_<weather>/global_lighting.gt`

Loaded by FUN_00258DC8 (called from FUN_00257898, the variant switch, with `"city/%s/%s_%s"`) into the city
manager `DAT_00615B40`:

```
ambient {
	color: r g b                      -> +0x1A4..+0x1AC
}
directional {
	color: r g b                      -> +0x1B0..+0x1B8
	direction: x y z                  -> +0x1BC..+0x1C4 (normalised after loading)
}
```

- Blocks may repeat; for each kind the **brightest** colour (largest squared length) wins, and a directional
  block's `direction` is kept only with the colour that won.
- Without the file all nine floats are 0.1. A block name other than `ambient`/`directional` hangs the loader
  (debug trap), so the files hold only those two.
- No consumer: no code reads +0x1A4..+0x1C4 through `DAT_00615B40` (every function that references the global), and the
  only float loads at those offsets anywhere in the executable belong to other objects (0x1DA58C a fade array,
  0x215B08 audio, 0x1F62E4 a particle record; searched 2026-12-02). The values are loaded and never used; the lit
  objects take their light from the light rig below.

### Object light rig (FUN_00258750)

Dynamic objects are lit by a rig of three lights plus ambient, built by FUN_00258750(intensity, city manager
DAT_00615B40, rig, position, n) (rig cleared by FUN_002A68F0 / FUN_002A69E0: directions +0x00 / +0x0C / +0x18,
per-light weights +0x48.., colours +0x54 / +0x60 / +0x6C, ambient +0x78). The inputs are the variant's `parFileIO`
(embedded at manager +0x40; registration 0x25CC40.., offsets below are parFileIO-relative) and the city's point
lights:

- **Slots 0 and 1, point lights**: the light grid (DAT_0070FA4C, created by FUN_00259460 with `fx_glowstar` /
  `fx_glowcone` / `fxltglow` sprites; cells manager +0x26C × +0x270, origin +0x274 / +0x278; a position's cell is (floor(x / 40) − +0x274,
  floor(z / 40) − +0x278), index row × +0x26C + column, −1 outside (FUN_00257C78 / FUN_00257B98; cell size
  DAT_00615B44 = 40.0, initialised data). No code writes the grid fields: the manager is the root (0x80) of the
  variant's `resources/city/<city>_<time>_<weather>.pck` (Level_Load 0x1A8FD0, FUN_0042E7C0 type 0x43, stored to
  DAT_00615B40 at 0x1A8FE0), so they are file data, the same in every variant of a city: +0x268 cells = columns ×
  rows, +0x26C columns, +0x270 rows, +0x274 / +0x278 origin. San Diego 71 × 63, origin (−29, −30) cells; Atlanta
  64 × 62, (−33, −34); Detroit 96 × 75, (−58, −35); Tokyo 90 × 69, (−48, −34) (`mc3::propglow::Grid::read`). The 3 × 3 search only needs cell columns / rows, so `mc3::lightrig` buckets lights by ⌊x/40⌋, ⌊z/40⌋.) is searched in the
  3 × 3 cells around the position (FUN_00258B90 → FUN_00259668) for the n (≥ 2) strongest active lights (flag
  +0x22 bit 0), strength = FUN_00259B80: 0 beyond the light's squared range (def +0xAC), else
  pow(1 − d / range (def +0x14), min(def +0x10, 50)) when that is above 0.001; then two selection-sort passes
  (FUN_00259838). The selection is not a plain "n strongest": with w = 1 − strength, lights are visited row by
  row, column by column, each cell's list newest-first; the list fills in visit order, and once full every light
  with w ≤ the threshold replaces slot r, after which r becomes the last slot whose w exceeds the newcomer's (the
  threshold that slot's w); while filling, r stays 0 and the threshold 1e6. The sort's min index restarts at 0
  each pass, so a pass that finds nothing below w[i] swaps i with slot 0 (e.g. two lights found in order
  strong, weak end up weak, strong). `mc3::lightrig` reproduces all of this. Each filled slot (FUN_00259E88) gets the unit direction from the light to the position and the
  colour def +0x30.. × pow(1 − min(d_xz, range) / range, def +0x10) × manager +0x168 (= parFileIO +0x128 `m_globalLightMod`), clamped to [0, 1]; an empty
  slot is black with direction (0, 1, 0).
- **Ambient**: `mAmbientLight` (+0xA0) plus, for each found light at or above the position's height,
  clamp(1 − d² / `mAmbientTweakRadius`², 0, 1) × `mAmbientTweakConstant` × (def +0x10 / 50) × the light's
  colour; times the intensity, clamped to 1.
- **Slot 2, the sun** (FUN_00258A88): direction = −(1, 0, 0) rotated by `mDirectionalElevation` then
  `mDirectionalRot` (degrees; FUN_0025D1E0), colour = `mDirectionalLightColor` (+0xB0) × intensity, clamped to
  [0, 1].

`parFileIO` fields (type, offset): `fog_color` vec3 +0x0C, `fog_start` +0x18, `fog_end` +0x1C, `fog_threshold`
+0x20, `fog_clamp` +0x24, `lightfog_scale` +0x28, `indoor_fog_color` vec3 +0x2C, `indoor_fog_start` +0x38,
`indoor_fog_end` +0x3C, `indoor_fog_threshold` +0x40, `indoor_fog_clamp` +0x44, `mAmbientTweakConstant` +0x48,
`mAmbientTweakRadius` +0x4C, `mAmbientVehicleModifier` +0x50, `refl_bk_color` vec4 +0x60, `refl_dist` +0x70,
`light_glow_intensity` +0x78, `light_glow_size` +0x7C, `flare_on` bool +0x80, `flare_intensiry` +0x84,
`flare_size` +0x88, `flare_distance` +0x8C, `mAmbientLight` vec4 +0xA0, `mDirectionalLightColor` vec4 +0xB0,
`mDirectionalRot` +0xC0, `mDirectionalElevation` +0xC4, `m_skylightRot` +0xCC, `m_skylightElevation` +0xD0,
`m_drawSkylightPos` bool +0xD4, `m_skylightColor` vec4 +0xE0, `m_useSkylight` bool +0xF0, `m_staticLightYOffset`
+0xF4, `m_staticLightColor` vec3 +0xF8, `m_ambientScale` +0x104, `m_roadShiniess` +0x108,
`m_reflectedObjectColorMod` vec4 +0x110, `m_reflectionWidthMod` +0x120, `m_reflectionHeightMod` +0x124,
`m_globalLightMod` +0x128, `mLightAttenuation` +0x12C, `mLightFalloff` +0x130, `Brightness` +0x134, `Hue` +0x138,
`Saturation` +0x13C, `Value` +0x140 (all f32 unless noted).

### Player car rig (FUN_002FB3B0, traced 2026-12-13)

Every racer's car has its own (2026-12-20: `OpponentCar::rig`, drawn as an instance rig). The player car is not lit by FUN_00258750 (that is the traffic cars' FUN_0022AEC8 and the debris). Its car update
FUN_002FC880 (0x2FC86C / 0x2FC960) calls FUN_002FB3B0 each frame, or FUN_002FAFB8 in the garage (app state
DAT_00619958 +4 = 5); the draw FUN_002FD818 adds the static light FUN_002FB1B8 (0x2FE578) unless DAT_00619B00 = 5.
Ported: `lightrig::CarRig` (update on the game step), `CarRig::with_static_light` (the draw), `lightrig::garage_rig`.

- **Reset** FUN_002A69E0: every slot direction (0, −1, 0), colour 0, ambient 0.25.
- **Gather** FUN_00258608(1.0, manager, rig, &light, car +0xC4, 10): FUN_00258B90 lists the ten strongest point lights
  (3 × 3 cells, the first two sorted; the first is returned); the manager's tweak constant / radius (+0x88 / +0x8C,
  parFileIO +0x48 / +0x4C) are overwritten with 0.1 / 20, so after the first player update every rig, FUN_00258750's
  too, uses those; FUN_00258200 sums clamp(1 − d² / 20², 0, 1) × 0.1 × colour over lights at or above the car, each
  channel capped at 0.4 (no `intensity / 50` factor, unlike FUN_00258750), and `mAmbientLight` is added; FUN_00258A88(1.0)
  puts the sun (FUN_0025D1E0's travel direction, `mDirectionalLightColor` clamped) in slot 2.
- **Slot 0**: FUN_00259C68's light-to-car direction eased into car +0x2AC by FUN_002FAB58(0.25); colour FUN_00259D10
  (the eased copy at +0x2B8 is overwritten with the raw colour). Nothing found leaves the slot reset.
- **FUN_002FAB58(k, kept, target)**: |dot| < 0.001 → the target; else FUN_002FA9C8 rotates the kept direction by
  −k · acos(dot) about target × kept (FUN_0023F578, right-handed; a zero axis is taken as z), i.e. a k-fraction turn
  towards the target, normalised.
- **Slot 2 by time** (DAT_00619B10 +4, the time names at 0x619B48: dawn, midnight, dusk): at midnight FUN_002FADA8
  takes the strongest headlight on the car: the traffic cars (type 2) of the object grid DAT_0061B164 in the 5 × 5
  cells around the car's (FUN_004FF070 reach 2) and the vehicle list DAT_0070E584's other cars; FUN_002FAC58 gives
  the direction source → car and the strength (1 − clamp(d / 50, 0, 1)) × clamp(dot(direction, −source z row), 0, 1);
  found: direction eased into +0x2E4 by 0.1, colour s² grey; none: +0x2E4 = −(car z row), colour 0. Otherwise the
  world probe (DAT_00619EEC +0x18 vt+0x60, same arguments as the ground probe) from 0.5 m above the car to car − 75 ×
  the sun's travel direction sets +0x1C8; +0x1CC eases towards 0 on a hit, 1 otherwise, by 3 · dt, and scales the
  sun's colour.
- **Finish**: FUN_001D7B18 lifts the ambient by DAT_006146F8 = 0 (no writer: no change); the three slot colours ×
  0.5; ambient × `m_ambientScale` (root +0x144) × 0.5 (0.5 when car +0x280); cloaked (+0x281): slots black, ambient
  0.5.
- **Static light** FUN_002FB1B8 (not when +0x280 / +0x281): slot 1 direction −normalize(normalize(camera − car) +
  (0, `m_staticLightYOffset`, 0)), colour `m_staticLightColor` (root +0x134 / +0x138), after the halving.
- **Car +0x280** is only cleared (0x2F6778), so the skylight gather FUN_002583C8 (below) never runs. Setup
  (0x2F647C..0x2F66C0): +0x2AC = (0, 1, 0), +0x2E4 = (0, 0, 1), +0x1CC = 1.
- **Garage** FUN_002FAFB8 (front end DAT_006179B0; `garageShared` at +0x8C8): ambient `AmbientColor` (+0x954); slot
  0 vector FUN_00338958 = camera (+0xC → +0x34) + (0, 2, 0) − the car (+0x714[+0x72C] → +4 → +0x80), colour
  `LightColor` (+0x95C); slot 1 vector (0, 2, 0.6) (+0x93C), colour 0.5 grey (+0x948), both set by the constructor
  FUN_00324DC8; slot 2 vector (1, 1, 1), black; FUN_002A6A80 makes each direction −normalize(vector); everything
  × 0.5. `Light Intensity` (+0x958) has no reader here.

### Skylight (FUN_002583C8, traced 2026-12-13, R-13)

The skylight fields are read only by FUN_002583C8(k, manager, rig, &light, p, n), which the player car update
FUN_002FB3B0 calls instead of FUN_00258608 when car +0x280 is set (0x2FB3FC); +0x280 is only cleared, so it never
runs. With `m_useSkylight` (manager +0x130 = parFileIO +0xF0) it would put the sky in slot 0: direction FUN_0025D280 =
−(1, 0, 0) rotated by `m_skylightElevation` then `m_skylightRot` (degrees × 0.017453; FUN_0025D1E0's rotation
order, negated), colour `m_skylightColor` (+0x120) × k, no point light, ambient `mAmbientLight`, the sun in slot 2;
without it, the point-light gather of FUN_00258608 (tweak 0.1 / 20, FUN_00258200 + `mAmbientLight`, the sun). Every
shipped `parFileIO` (80 variants) has `m_useSkylight 0` and `m_drawSkylightPos 0`; no other reader of +0xCC / +0xD0 /
+0xE0 / +0xF0 (parFileIO offsets) through the lighting block was found. So the skylight never lights anything, and
the engine does not model it.

### Colour table (Hue / Saturation / Value)

The city root's +0x30 points at 256 source colours (vec4) and +0x2C at 256 destination colours. City_Fixup and
the variant reload FUN_00257898 call FUN_00257720, which for each entry converts RGB to HSV (FUN_00244BD0), scales
H, S and V by the variant's `Hue`, `Saturation` and `Value` (parFileIO +0x138 / +0x13C / +0x140; the lighting block
sits at env +0x40, read through DAT_00615B40 +0x178..+0x180), clamps each to ≤ 1, converts back (FUN_00244CE8),
lifts c·(1 − k) + k with k = DAT_006146F8 (0.0 in the image, no writer, so no change) and stores the destination
(alpha copied). City_Fixup publishes the destination as DAT_0070FA40 with a dirty flag DAT_0070FA3C; the mesh draw
FUN_002A98C8 then uploads it (FUN_002ACF48: 256 quads to VU memory DAT_00615D98 = 0x300, when DAT_00615D00 = 1,
never written; DAT_00615E18 = 1 splits it into two 128-quad halves), and FUN_002ACE18 picks a colour's nearest
entry (4-D distance over the table) in the mesh code FUN_002AB0C0. The city renderers re-upload the root's +0x2C
table (dirty flag set, then FUN_002ACF48) right before drawing: slots 2 / 3 at 0x24B334, 0x2562EC and the props at
0x38BEFC. The exported city colours are direct V4-8 RGBA (+ an attribute byte), not indices. VU memory 768+ is
shared: program 0 reads 4-quad blocks at 768 + a per-vertex index (vertex w) and combines them like a 3 × 4
transform, and car programs read a 16-entry .w scale at 792 + (attribute & 0xF) (mesh-pck.md). Programs 6
(`noise_cn_lighttexgen_dc`, at 0xA4) and 14 (`city_reflect_ci`, at 0xB4) do the same as program 0: vi8 = the
position's w word, then rows 768..771 + vi8 transform the position and normal. No program has been found
reading 768+ one quad per colour index. The table's contents are real colours (Atlanta midnight: entry 0
(0.369, 0.369, 0.369, 0), 24 (0.922, 0.812, 0.667, 1), 255 white; +0x2C and +0x30 are identical in the file). Resolved: the city's own batches carry the index in the +2 vector's W byte, and programs 0 / 14 load
896 + W (0x12F: `lq.xyzw vf16, 896(vi10)`), multiply by mem 42 and convert with `ftoi0`; with the default base
colour 0x80FFFFFF and DAT_70000114 = 1 (scale 128 / 255, FUN_002AD1D8) mem 42 = (128, 128, 128, 128), so the vertex
colour is the table entry in PS2 units. The upload puts entries 0..127 at 896 and 128..255 at 768 (DAT_00615E18 = 1),
and the +2 vector is unpacked signed (V4-8), so 896 + W addresses entry W for every W (W = 255 → −1 → 895 = entry 255). In Atlanta 20,390 vertices carry an index, none in the
alpha-0 entries 0..7; 255 (white) is the most common. The prop draw uploads the city object's table too.
`Brightness` (+0x134) is the present copy's level (glow.md "Display output"; corrected 2026-12-22).

The point lights come from object light definitions (0xB0 bytes each: exponent +0x10, range +0x14, colour +0x30,
squared range +0xAC), instantiated per placed object by FUN_0038F510 (count at type +0x97, definitions at +0xB0;
called from the object-type constructors around 0x5C32E8..0x5C55E8) and added to the grid with FUN_00259608.

The definitions belong to **prop templates**. The text loader FUN_00395410 (prop-type vtable 0x62DC80 slot +0x2C;
files opened from a `props` folder) reads `prop_template <name> { proptype_index: proptype: [numlods: lod n { alpha
| reflect | ground … }] [sphere: x y z r] numlights: n [hasleds: b] [randomscaley: b] [islit: b] light i { name:
[type: flashing | directional …] color: r g b glow: r g b cone: a b c flare: a b c reflection: a b c matrix: 4 × vec3 }
… [numstates: n state i { name: lights n { … } }] numparts: n part i { name: offset: type: default | flashing | glass
… } }` (each light → FUN_00595A60 into its 0xB0-byte definition; count → type +0x97, `hasleds` +0x98,
`randomscaley` +0x99, sphere +0xA4). No `prop_template` text is on the disc (not in ASSETS.DAT plainly, nor in the
extracted tree): the shipped game loads the types already built, as memory images in the prop packs
(`resources/prop/*.pck`, header word 0 = load address of file offset 0x80, pointers rebased as `ptr − word0 + 0x80`;
FUN_003950A8 / 0x3951C0 are only the prop type's constructor / destructor). In a pack, a prop type is found by the
pointer to its name at type +0x08 (e.g. `a_prop_race_flare_01x`: type at 0x90, one light); the light count is the
byte at +0x97 and +0xB0 points to the 0xB0-byte definitions. The definition is a tune object (vtable 0x635A60, constructor FUN_005958E8, registration FUN_00595B18; on
the disc it comes pre-built inside the pack): `type` s32 +0x0C, `intensity` f32 +0x10 (the strength exponent and
ambient weight above; default 50), range f32 +0x14 (not a tune key: always the constructor's 20), two vec3 from the
template's `matrix:` +0x18 / +0x24 (FUN_00595A60; the position and, presumably, the direction), `color` vec4 +0x30,
`glow_color` +0x40, `cone_color` +0x50, `flare_color` +0x60, `reflection_color` +0x70, `draw_glow` bool +0x81,
`draw_cone` +0x82, `draw_flare` +0x83, `decay_rate` +0x84 (100), `spot_angle` +0x88 (180), `spot_dropoff` +0x8C
(1), `glow_offset` +0x90, `cone_size` +0x94 (2), `cone_intensity` +0x98 (1), `cone_offset` +0x9C, `flare_offset`
+0xA0, `flare_size` +0xA4 (1); after loading +0xAC = range² (FUN_00595DA8). The example flare has intensity 50,
range 20, +0x18 = (0.16, −0.02, 0), colour (1, 0.8, 0.8). Instances (FUN_00259938, 0x24 bytes): definition +0x1C,
grid cell +0x20, flags +0x22 = 5 (bit 0 active), plus bit 1 with probability 1/50 (rand % 50 == 0); FUN_00259A10
places it. The single-prop packs (585 of the 702 in `resources/prop`: word 0x80 → the
type; 144 have lights, 531 lights, all intensity 50 / range 20) are read by `mc3_assets::prop::PropType`.

The other 117 are the city libraries `resources/prop/<city>_<time>_<weather>[_garage]_props.pck`, loaded by
FUN_00391DC0 (`$/resources/prop/%s_%s_%s_props`, `_garage_props` in the garage) and fixed up by FUN_00394240: root
at 0x80 (vtable 0x62DC90): +0x04 → a block of 16 × 0x80 records (FUN_00394698), +0x08 → a placement manager
(FUN_0038F3A8; +0x28 an array of one pointer per light-grid cell, manager +0x268 cells), +0x0C → texture
dictionary, then 29 class lists: count s32 at +0x10 + 4k and pointer array at +0x84 + 4k, each element fixed up by
the per-class jump table 0x65BA70 (FUN_0038F118). The elements are placed instances (e.g. class 0: 0x20 bytes:
next / prev links +0x00 / +0x04, flags +0x08, +0x0C → an object whose word 0 looks like the `proptype_index` (0x62)
and word 1 → the +0x08 manager, vtable +0x10, …). Instance +0x0C is the **prop type**, stored inline in the
library with the single-pack layout (`proptype_index` +0x00, name +0x08, light count +0x97, definitions +0xB0).

**Placed instances (Atlanta midnight clear: 7,124 in 8 classes).** Every element begins with { next +0x00, prev
+0x04, flags +0x08, prop type +0x0C (the type's name at +0x08, its mesh at +0xB4) }. Per class:

| Class | Count | Stride | Placement |
|---|---|---|---|
| 0 | 1,323 | 0x20 | +0x10 tag 0x007A8A90, +0x14 → { position vec3, unit quaternion (x, y, z, w) at +0x0C (identity in the sample) }; e.g. `a_prop_glow_sm_ylw_x`, `a_prop_light_flashing_sm_red_01x` |
| 1 | 127 | 0x30 | +0x10 tag 0x007A92A8, position inline at +0x14, then 0x00000000 / 0x80000000 / 0 (a rotation, all zero here) |
| 2 | 1,124 | 0x40 | +0x10 tag 0x007A91D8, position at +0x14, then (0, 0.76, 0) at +0x20 (a rotation), +0x2C / +0x34 pointers |
| 9 | 2,653 | 0x70 | +0x10 tag 0x007A8088 → object, +0x20 tag 0x007A7FE0 → object, +0x28 u32 index, +0x30 a 3 × 3 rotation (−0.707, 0, 0.707 …) |
| 10 | 1,886 | 0x70 | as class 9 (tags 0x007A7F68 / 0x007A7EC0) |
| 16, 19, 23 | 1, 3, 7 | –, 0xB0, 0xC0 | own layouts (tags 0x007A90E8, 0x007A8848 / 0x007A87D8, 0x007A7E48 / 0x007A7DA0) |

The per-class fixups are the jump table at 0x65BA70 (FUN_0038F118). Each class's vt+0x24 returns its world matrix:

- classes 1, 2, 15 and 16 (FUN_003977C0): the rotation from the XYZ Euler angles at +0x20 (FUN_00240040, row vectors
  (cy·cz, cy·sz, −sy), (sx·sy·cz − cx·sz, sx·sy·sz + cx·cz, sx·cy), (cx·sy·cz + sx·sz, cx·sy·sz − sx·cz, cx·cy); the
  sin/cos helper FUN_0041C688 returns the cosines first), plus the position at +0x14;
- classes 9, 10, 11, 23, 24 (0x5C32C0) and 5, 19, 20 (0x5C4300): a 4 × 3 matrix inline at +0x30 (the vtables
  FUN_00392D48 installs at +0x10: class 5 0x62D4C0, 11 0x62C748, 20 0x62D220, 24 0x62C858; class 15's 0x62DBA0 uses
  FUN_003977C0 like 1 / 2 / 16); every placed class with a mesh draws through FUN_0038EC00 (vt+0x18);
- class 0 (FUN_00391A70): built from its first active light record. Its types have no mesh.

**Prop passes.** The prop template parser FUN_00395410 (keys `lod`, `alpha`, `reflect`, `ground`) stores three
lod flags in the prop type: +0x94 alpha, +0x95 reflect, +0x96 ground. The per-prop draw FUN_00396DA8 (called by the
class vt FUN_0038EC00 with the pass) draws the type's mesh (+0xB4) in pass 0x40 for alpha, 4 for reflect, 2 for
ground and 0x20 when none is set (no shipped type sets more than one flag: of 276 444 placed props in every
library, 50 436 are `alpha`, 36 `reflect` and 36 `ground`, the last two only in the `_garage_props` libraries, where
each garage has a mirrored copy of its room under the floor, `reflect`, and the mostly transparent floor over it,
`ground`). The export labels them `prop` (alpha), `propreflect`, `propground` and `propdefault` (none); the engine
draws `propground` in the opaque step and `propreflect` with the additive slot in phase 4 (into the reflection
target when the phase has one; glow.md "Phase 4"), 2026-12-20; lit types (+0x97 lights) also draw glows in pass 4 (FUN_0025A1A8) and lights in
pass 0x200 (FUN_00259FA0). +0x99 animates the matrix's second row scale. The begin FUN_0038BE98 sets blend set 0,
ATST GREATER, AREF 0x2D for passes 2, 4 and 0x40, a raw ALPHA 0x01 with ATST ALWAYS for passes 8 and 0x20 (both branch
to 0x38C2A4; corrected 2026-12-20), and only fog for the rest.
A flare card type (every material `city_flarebg` / `city_flarelightmap`) follows the same flags: the export labels its
instances `card` (none, pass 0x20), `cardalpha` (`alpha`, pass 0x40) or `cardreflect` (`reflect` / `ground`), and the
engine draws them in those slots (`Pass::Card` / `CardAlpha` / `CardReflect`). In every city export every card
type is `alpha` (San Diego 566 placed cards, Atlanta 163), so they draw after the city's blend slot.

**Garage light maps (GU-167, 2026-12-21).** The 36 `_garage_props` libraries' room and floor use two named (class 1)
templates, `garage_lightmap_subtract.shadert` and `garage_lightmap_subtract_reflectingground.shadert` (floor). Both
are two passes with ALWAYS and lighting none: pass 1 overwrites with the base texture on UV0 (`ps2blend 0 0 As Cs 0`),
pass 2 lays the light map (UV1; the second pass record +0x24 → texture slot +0x08) with `blendset lightmap` = ALPHA
0x81 = (Cd − Cs) · As, `colorwrite rgb`. So the light map darkens: result = max(base − map, 0) × map alpha. Pass 1's
basecolor alpha is 0 for the room (it writes alpha 0, so it feeds no glow) and 255 for the floor, which keeps the base
texture's alpha for phase 4's reflection. Exported as `extras.mc3.kind = "garageLightmap"` (tint.w = 1 on the floor),
drawn in one pass by scene.wgsl `garage_lightmap`. Compared with PCSX2's software renderer (the supplied Buy Vehicles
state, San Diego midnight, frame read from GS memory): walls, door and the floor clear of the car are within 5 to 9 %
of the PS2 (before: the floor was the clear colour). See customisation.md "The garage against the software frame".

### The parked car (GU-182, 2026-12-22)

The garages of Atlanta, San Diego and Tokyo park a project car on the `garage_car_*` templates, and Tokyo's street
libraries (`tokyo_*_props`, class 1 #14) hold a copy; Detroit has none. They are named (class 1) shaders, except
`garage_car_chrome`, whose class is tag 0x7B2198 (one texture, in the +0x10 slot). The pass records chain by +0x24
(first) then +0x1C, each with its texture slot at +0x08. The reflection's `__envmap__` is a 256 × 256 image in the
library, not the car's live map. Traced from the display list of a San Diego midnight garage in PCSX2 (0x134CE0..0x135A00)
and the templates:

| Template | Passes as drawn (ALPHA / TEST / mem 42) | Port mode (`extras.mc3.tint[0]`) |
|---|---|---|
| `default_shiny` | base, `lighting dir` (0x44, GEQUAL 16 `rgbaonly`, 128); reflection, decal (0x58 = Cs · Ad + Cd, ALWAYS, no z write) | 0, lit |
| `carpaint` | base, lit; texture %1, unlit (0x44, GEQUAL 16); reflection as above | 0 |
| `chrome` | reflection, modulate (0x0A, ALWAYS, colour 255, alpha 0) | 1 |
| `colored_glass` | base (0x44, alpha 0: depth only); reflection, decal (0x44, GEQUAL 63 `rgbonly`) | 2 |
| `rubber` | base (0x0A, alpha 0); reflection (0x58): added by the 0 pass 1 left, so nothing | 3 |
| `lit_textured` | base, lit (0x44, `colorwrite rgb`, AREF 0) | 4, lit |

- **One draw each.** `carpaint`'s texture %1 has alpha 0x80 throughout and every parked car vertex has alpha 0 or 0x80, so
  its pass 2 always replaces pass 1. Mode 0 goes through the premultiplied GEQUAL pair, which adds both passes by the
  same alpha and clamps once. The frame alpha left is the reflection's (× the vertex alpha for `rubber`), 0 for `chrome`,
  the frame's own for `lit_textured` and for `colored_glass` below 63.
- **Microcode.** The passes name `builtin`, so they run VU program 0. Its texgen branch (0x124..0x18E) is (u, v) = 0.2 ·
  clip.xy + n_c.xy through the texture matrix (scale and slide 0.5), colour the colour table's × mem 42. The texgen test
  comes before the lighting one, so `chrome`'s `lighting dir` does nothing.
- **The light.** Program 0's lit branch (0x2E2) is colour = min(Σ max(n · d, 0) · c + ambient, 1) × the table's colour,
  with the normal bytes read raw (`itof0`, no 1/128). The prop draw uploads no rig, so mem 24..31 hold the last one of
  the previous frame: the immediate mode's default (hud.md; ambient 63 / 255, white along (0.49999, −0.70711, 0.49999)),
  not scaled for raw bytes and not turned into the prop's space. The sum saturates: 1 on a vertex that faces the
  light, 63 / 255 on one that does not. It depends on nothing but the normal, so the exporter stores it in the second
  UV set (`CityMaterials.ParkedCarLight`).
- **In a race** the last rig is the HUD arrow's. The one-player tunes' ambient of 1 makes the factor 1 (VU1 memory of two
  race saves); `camera.view.y` carries that for Tokyo's street copy. Inference: in 2 to 4 player races, whose arrow
  ambient is 0.5, the port keeps the default light.
- **Check.** Port against PCSX2's software renderer from the same camera (Buy Vehicles, San Diego midnight; only the
  parked car's lower edge is clear of the HUD): bumper 1.06 / 1.05 / 1.17 of the PS2's mean RGB, wheels 0.91 / 0.95 /
  1.12; the jack and creeper board beside it, 0.98 to 1.02. The Atlanta and Tokyo cars were not compared.

The library's shared material table is at root +0x0C (`ModelLoader.LoadPropLibrary`; the city export appends it).

The **lights are pre-built**: each lit instance points to its 0x24-byte light instances (fixed up by FUN_00390610 →
FUN_0025A368 and added to the light grid there): world position +0x00, next in cell +0x0C, definition +0x1C, cell
s16 +0x20, flags +0x22 (5 = active). The pointer sits at a per-class offset (from the class fixups in the jump
table 0x65BA70): class 0 +0x14 (glow cards), 2 +0x2C (lights), 9 / 10 / 23 / 24 +0x18 (the base FUN_0038B840;
street and traffic lights are class 10), 16 +0x80 (crane), 20 +0xB0 (buoys). City definitions vary in intensity
(1, 50, 0, 1.9, 2.3…; range always 20). `mc3_assets::prop::library_lights` reads them: all 117 libraries,
241,938 placed lights over every city / time / weather variant.

### Prop physics

A prop type's `+0xBC` points to its physics archetype (0 for lights, glows, cards and other non-colliding types):

```
archetype +0x00 u32 kind (1; 3 for street lights, poles, trees), +0x04 tag 0x7B08E0 / 0x7A24B8, +0x0C -> bound,
          +0x10 type flags 0x402, +0x14 include flags 0xFFFFFFFF, +0x1C mass, +0x20 1 / mass,
          +0x24 angular inertia (vec3), +0x30 its inverse, +0x3C gravity scale 2.0 (FUN_004DB7C8)
          kind 3 also: +0x90 s16 30, +0x92 s16 (1: trees and `breakwin`), +0x94 f32 (0.2 lights, -1 trees)
bound     +0x04 u8 type (switch FUN_0046CB28), +0x07 CG flag, +0x08 AABB min, +0x14 max, +0x20 centroid offset (the level's cell point, FUN_004E0980 → FUN_0046BCD0),
          +0x2C CG offset (the body point when +0x07 is set, else the origin: FUN_004DAE98; the archetype inertia is
          about it, e.g. the trash can's box about its base; non-zero on 10 of Atlanta's 69 archetypes),
          +0x38 radius
  type 1  capsule (FUN_0047AA98): +0x4C radius, +0x50 cylinder length along Y, +0x54 material (global id)
  type 2  box (FUN_0046D808): the polygon layout with 8 vertices and 6 quads inline (+0x80 / +0xE0); +0x70 = size
  type 3  polygon geometry (FUN_004789B8; text GEOMETRY → FUN_00478790, vtable 0x633010): the polygon layout of the
          city bounds (tag 0x7AF330), collided polygon by polygon (vt+0x6C FUN_00491AD0, vt+0x68 FUN_00492230)
  type 16 composite (FUN_004785F8): +0x4C u16 count, +0x50 flags (bit 2: fix up the children), +0x54 -> bound*[n],
          +0x5C -> 4 x 3 row-vector matrices (48 bytes) placing each child; +0x60 / +0x64 point to the same array
```

Checks: a capsule's AABB half-height is length / 2 + radius (street light `a_prop_stlt_02x`: 0.15 / 7.0, the child
at y 3.5 so the composite spans 0 – 7.15); a composite's AABB is the union of its placed children; the capsules'
material 14 is `prop` in `physicslist.txt`. Atlanta midnight: 69 archetypes on 4,549 placed instances; e.g. trash
can 50 (inertia 18.7, 4.08, 18.7), vending machine 100, bus stop 150, street lights 50 – 100. Most are a composite
holding one capsule or box. `mc3de propphysics` (and `mc3de world`, per variant) writes
`<variant>_props_physics.json` (geometry shapes with their vertices and polygons; `composite` marks a type-16 bound;
`centre` the bound's +0x20, the point the level lists the prop's cell by, GU-118); `mc3::props` turns it into bodies,
type 3 as its hull only when the polygons close around a convex solid, else as their triangles (GU-82).

Level entries (vt+0x5C, called by vt+0x38 FUN_0038D588): classes 9 / 10 / 11 / 23 / 24 FUN_00388230 (level
vt+0x88(obj, 0, 0xF), inactive), 5 / 6 / 19 / 20 FUN_00390A08 (level vt+0x84, static), 1 / 2 / 15 / 16 FUN_0038D8C0
(no level object: clears the enabled bit and unfiles the prop, FUN_0038D040; none of their types has an archetype).

**Prop sounds (traced 2026-12-07; the activation sound ported).** A prop type's six pointers +0x34..+0x48 lead to
0x20-byte records (tag 0x007A8240, fixup FUN_00390780: vtable 0x62CD28; +0x04 → an embedded voice, +0x08 volume,
+0x0C a speed threshold, +0x10 / +0x14 near / far, +0x18 exponent, +0x1C → the `bank:sound` name, e.g.
`Impacts_1:PLANTER_CRASH` for Atlanta's `a_prop_planter_01x`, stored after its voice), and each record's voice is
fixed up in place by FUN_0044C388 (vtable 0x632858, tag 0x007AEB30; FUN_0044AFC0 clears its sound +0x04, and its
pending name +0x1C is 0 on the disc; FUN_0044C388 clears +0x6D). The type fixup FUN_003972E0 then runs FUN_003971F8,
which for every record with a voice and a name calls FUN_00390498 (when the bank registry DAT_0070E588 exists): the
voice's sound becomes FUN_00449A48(registry, name), the `bank:sound` lookup over the loaded banks' tables (vt+0x2C;
0 when not loaded, which leaves the voice silent), then FUN_0044BC80(near, far) (near max(near, 0.25) and far, or
when far < near only far = 8 · near), FUN_0044A638(volume) (clamped to 0..1, kept when within 0.005),
FUN_0044BCD8(exponent) (used, +0x6D = 1, only when it differs from the voice's +0x64 by more than 0.005, else the
default exponent DAT_00619348 = 2; on the disc every record matches its voice, so all use 2) and pitch 1. The
text loader FUN_00396AE8 does the same for a type read from text. The slot-0 names on the disc are all in
`Impacts_1` / `Impacts_2`, which the sound manager loads at boot (FUN_002064F8 → FUN_00207D40: `Impacts_1`,
`Impacts_2`), so they resolve; 2,232 of the 6,858 types have a voice in the first record, 981 in the second,
27 / 36 / 1,296 / 909 in the others (`PROP_<city>` names, e.g. `PROP_A:FOUNTAIN`, sit in slot 3). When a prop
activates (FUN_00388FB0 → FUN_003887D8) the first record's voice is stopped if playing (vt+0x20), moved to the prop
(its matrix +0x24, FUN_0044BD40), put in the sound manager's group +0x24, i.e. group 5 `Impacts` (FUN_0044A868),
played (vt+0x10), and the type's +0x4C is set to 1 (it is 0 for every type on the disc and nothing else sets it).
From then on FUN_003889D0 (the contact list's post-solve callback vt+0x4C, after each step's contact resolution)
plays the second record's voice (+0x38, when not playing, at the prop; no stop) when the list's summed impulse on
the prop (FUN_004A3B30 over FUN_004A2D60, N·s) reaches the record's threshold +0x0C (300 or 1000 for most types,
1 for six), only when neither contact body's archetype TypeFlags (FUN_004A1B28 / FUN_004A1B60 → phInst +4 →
+0x10) is exactly 4 or 8: 8 is the player car's (set-up 0x50C06C), 4 the AI cars' (0x416798; opponent-ai.md
"Collision slide"); props carry 0x402 / 0x2 and the traffic `.phys` 641 / 4736. So a knocked prop sounds on the
ground and other props, not on cars. For a whole prop the +0x48 path needs +0x4C values 2..4, which nothing sets; the
loose break parts use it (below). When one body of the contact is the world, FUN_00388678 also sets the voice's pitch to
1.5 − 0.5 · min(1, (J − 1000) / 1000), J the impulse, so harder hits sound lower. Ported: `PropPhysics.ReadSounds` exports the bound records with the
archetype (`sounds`), `Props` queues the activation sound (`take_sounds`) and `GameAudio::play_prop` plays it, one
voice per type, at gain (1 − (d − near) / (far − near))^e × `Impacts.Volume` (0.69) × the SFX option, updated each
frame from the nearest listener; `Props::contact_sounds` adds the second record's sound after each step.

**Loose parts' sounds and range (traced and ported 2026-12-22, GU-195).** A break part counts its hits, contacts with the
two car types excepted (FUN_0038B2E0). The first impulse to reach the second record's threshold plays that voice when it
is idle; each of the next three to reach the +0x48 record's threshold restarts that record's voice at a lower volume,
and later hits are silent. FUN_0038B510 moves both voices with the part (`Body::part_sounds`). Each frame FUN_00394190
returns to the pool the oldest part that is more than 200 m (in x / z) from every player (`Props::free_far_part`).

**Sleep (traced 2026-12-07).** Every active level record (0x2C0 bytes at level +0x40) holds a sleep object at
+0x270 (vtable 0x6348F0: update vt+0x0C FUN_004F27F0, reset vt+0x10 FUN_004F2748; bound to the body by FUN_004F26F8
when the record is made, FUN_004E6DD8 / FUN_004E6F98). The world (DAT_0070E518, init 0x4E9670 sets +0x0C = 1)
steps each substep (FUN_004F2630) through its vtable 0x6348C8: vt+0x10 FUN_004E9820 updates the sleep objects, then
pre-updates every record without one or awake (instance vt+0x0C FUN_004DADB8: the integration, body vt+0x24
FUN_005792E0 → vt+0x28 FUN_00579870, which adds force · dt + impulse to the momentum and clears both (FUN_0057C610);
then gravity, FUN_004DB7C8, and damping, FUN_004DB818, add the next step's forces); vt+0x14 FUN_004E9B50 is the
collision phase, whose contact solver adds each contact's impulse and its moment to the bodies (instance vt+0x24 →
body vt+0x30 FUN_0057ACD0: +0xA8 / +0xB4); vt+0x18 FUN_004F24E8 applies the push (body vt+0x2C FUN_0057A4B8) and
syncs the matrices. So the sleep test sees the velocity after the last integration plus the forces and contact
impulses the next one would add; a frozen body gets neither integration nor pre-update. Body fields used: +0x00
mass, +0x04 1 / mass, +0x08 inertia, +0x40 velocity, +0x4C spin, +0x60 matrix (position +0x84), +0x90 force, +0xA8
linear impulse, +0xC0 / +0xD8 push terms, +0xF0 a second force. The push (+0xC0) is a position shift: the integration
FUN_00579870 adds it to the position +0x84, and its tail FUN_0057C610 adds it to +0xD8 and zeroes it; FUN_005792E0
then copies +0xD8 to +0xE4 and zeroes it, so at the sleep test +0xD8 is 0. For props nothing writes a push (every
other store to +0xC0 zeroes it or copies a whole body), so the push terms are 0. The traffic cars' wheels do
(traffic.md "Wheels"). The multi-pass branch of FUN_004E9820 (DAT_00619F28) never runs: its
only writer, 0x4F405C, stores 0.
States 1 awake, 0 frozen, 2 asleep. Each update, with DAT_00619EFC = 0.005 (squared speed) and DAT_00619F00 = 0.006
(squared spin):
- awake, every 26th step (+0x48 counts to DAT_00619F10 = 25; DAT_00619F0C = 1 enables it): the stillness test
  FUN_004F2C50 (|ω|² ≤ 17.5² · 0.006, |v + push · DAT_00618E28|² ≤ 10² · 0.005 (DAT_00618E28 = 1/60, a factor), the
  step's impulse alone (+0xA8 / mass) adding at most that to |v|²,
  the centre of mass moved less than 0.03 · √0.005 and the rotation 2 · acos|q·q₀| less than 0.04 · √0.006 per step
  since the stored pose) freezes at once; otherwise the pose is stored again;
- a step is moving when |ω|² > 0.006 and the running spin sum passes 1.8 · 0.006 (the sum restarts from ω), or
  likewise the predicted velocity v + (push +0xC0 + +0xD8) · DAT_00618E28 (1/60) against 0.005 (the running sum too), or when this step's force and
  impulse (FUN_0057C060: (force + +0xF0) · dt + impulse) would raise |v|² by more than 0.005; a step below a
  threshold resets that sum to the current value;
- a quiet awake step counts +0x08; at DAT_00619F04 = 15 the body freezes (FUN_004F27B8: state 0, +0x0C = 0, body
  vt+0x14 FUN_00578B50 zeroes momentum, velocity and spin and clears the forces); a moving awake step clears both
  counters;
- a quiet frozen step clears the forces (FUN_00578BB0) and counts +0x0C; at DAT_00619F08 = 120 the state is 2; a
  moving frozen step resets the object (awake, pose stored).
State 2 makes the level put the record back to inactive (vt+0xEC FUN_004E6CE0, state 2 in the +0x50 records; inside
the update, level +9 set by vt+0x40, it is deferred, +0x13, to the end of the integration's vt+0x44 FUN_004E7218)
and call the object's vt+0x54 (empty for props, FUN_005E4FD8), unless the record's +0x12 is set: the prop
activation FUN_004EACC0 → FUN_004EB558 passes 0 (FUN_004DF4A8 never writes it). So a knocked prop that settles
freezes after 15 quiet steps, goes inactive 120 steps later, and the next hit past its threshold activates it again,
replaying its activation sound.

A frozen record stays active (state 1) in the level, so FUN_004E0098 still returns its body. The contact solver's
effective mass (FUN_004DD080 → FUN_004DCFB8 → FUN_004ED790) then uses its body vt+0x3C (FUN_0057B5A0: 1 / mass
plus the inverse inertia about the contact point); only an object without a record gets the zero matrix
(FUN_004DF318). A frozen prop is solved like a resting body: its impulses pile up in +0xA8 / +0xB4, it is not
moved, and the next sleep test wakes it with them. It runs no collision query of its own (FUN_004E9B50 skips it)
unless its sleep object's +0x10 is set. The prop's level-object vt+0x50 (FUN_00389FD0 / FUN_0038B658, called when
the record is made, FUN_004E6DD8 / FUN_004E6F98, after the bind cleared it) sets it when the bound's AABB
(+0x08..+0x20) is wider than 0.8 on every axis (FUN_00389F38). Then it queries with mask 8. The query's mask bits
pick the level's cell lists: 1 statics (→ FUN_004EA9F8), 2 active records, 4 inactive (→ FUN_004EA4D8), 8 active
objects (→ FUN_004EA768); the usual mask is 0xFD. It keeps only partners whose matrix an instance drives
(FUN_004DF048). So ordinary frozen props meet only the movers that query them (cars, awake props). Big ones also
meet frozen props, never the city or inactive props.

Ported: `props::Sleep`, `Props::pre_step`, `Props::hold`.
- A frozen prop is a dynamic Rapier body with gravity scale 0 and no forces. `hold` puts it back at its frozen pose
  at rest after each step. Its collision groups (`frozen_groups`, `queries_frozen` from the export) let it meet
  only cars and awake props, plus frozen ones when it is big.
- The sleep test uses velocity and spin 0 for a frozen prop, with a change of its contact impulses / mass. An awake
  prop's change is (mass · gravity scale · g + damping) · dt plus its contact impulses, / mass.
- The impulses are the Rapier step's (V-01, as in GU-51).
- On waking, a body takes those impulses as its velocity and spin.

**Prop damping (traced 2026-12-07).** The pack loader makes an archetype by its kind (+0x00; FUN_002BF490): 3 → the
prop class (vtable 0x6273B8, FUN_002BF4D0, derived from `DAMP`), else FUN_004D98A0: 1 → `PHYS` (0x6343E8), 2 → `DAMP`
(0x634398). vt+0x48 is 0 for `PHYS` and 1 for the other two, and then the collider's FUN_004DB818 adds drag after
each integration. It reads the `DAMP` terms (bounds-text.md: linearC, linearV, linearV2, angularC, angularV,
angularV2 at +0x40..+0x7C, each present by its flag +0x88..+0x8D). The body's velocity (and then its spin) is turned
into the body frame (x). The term starts at 0 (DAT_006BBC20) and adds |x|·x·V2, x·V and ±C (+C when x > 0, else
−C), each when present. Where |x| < |term|·dt, that axis takes x / dt instead. The linear term × −mass is added as
a force (FUN_0057A728), the angular term × −inertia (body +0x08) as a torque (FUN_0057AC30), both turned back into
the world frame. On the disc most break-part archetypes (kind 2) set linearC 0.2, angularC 0.1 and angularV2 about
0.5 (0.3..0.7 per axis on some). Some whole props are damped too: San Diego's cone (all four terms 0.3), Detroit's
flashing barrel (C 0.4, V2 0.1, angular C 0.3, angular V2 0.4), linearC-only kind-2 types, and one Detroit kind-3
type. Ported: `PropPhysics.ReadDamping` → the archetype's `damping`, `props::Damping`
(set as the body's force and torque before each step).

**Prop effects (type +0x5C; traced 2026-12-07; ported 2026-12-14 in `propfx.rs` but for the explosion and FUN_0038D9C0's own parts, W-04).** A prop type's +0x5C points to an effects object:
+0x64 + 4·i the effect entries (count +0x84), +0x88 the main entry, +0x8C flags. An entry (a particle emitter
definition) holds +0x50 the sprite, +0x64 / +0x70 two vec3s (velocity and its variation), +0x163 a lit flag,
+0x164 "scale the count by the hit", +0x168 the impulse threshold, +0x16C a brightness floor, +0x170 a disabled flag,
+0x178 the local position, +0x188 the count (divided among the views by FUN_00397250 when above 2), and vt+0x48.
- **Users.** The contact post callback FUN_003911F0 (through the thunk 0x5C3D00 in the sub-object vtables 0x62D450,
  0x62D370, 0x62D0D0, 0x62CFC8, 0x62D290, 0x62D1B0, 0x62CEC0, 0x62CDB8: classes 5, 6, 7, 8, 19, 20, 21, 22, from the
  factory FUN_00392D48's table at 0x65BE50) takes the contact list's impulse (FUN_004A3B30), h = min(|J|² / 100000,
  1): with flag bit 0 it emits the main entry's count fragments (FUN_001D4ED0, the 512-record ring DAT_00694E58)
  at its position through the prop's matrix and plays the type's slot-3 voice (+0x40, FUN_0038E968) when |J| passes
  +0x168, and each other entry past its threshold runs FUN_00390AE8 (a shared-pool spray, FUN_001F4288, tinted by
  the two strongest point lights when lit). **On the disc no class 5 – 8 / 19 – 22 instance has an effects object**
  (every library and race pack; the objects are on class 1 / 2 / 9 / 10 types only: 152 library types, e.g.
  `a_prop_phone_01x`, `a_prop_alpha_tree_02x`, and the race flares and `d_prop_race_snowman_01x`), so FUN_003911F0
  never does anything and the port leaves it out.
- **Where they are used**: the class 9 / 10 activation FUN_00388FB0 (and FUN_00387F18, FUN_0038A0B8 / FUN_0038A838,
  FUN_0038AD30 / FUN_0038AD98; the class 1 / 2 users at FUN_0038D9C0 / FUN_0038E050 / FUN_0038E720 are not
  traced): flag bit 1 a camera shake (FUN_001C2430(0.2, 4, 30000, the prop's matrix, 7, −1, 0)), bit 0 the main
  entry's fragments (FUN_001D5410) and the slot-3 voice, bit 4 a spray lit by the object light rig (FUN_00258750 →
  FUN_001F1780 with pool DAT_00614638 +0x38), then each entry through FUN_0038A0B8.
- **The entry** (fixup FUN_00390748, tag 0x7A8250) is a `ptx` params block (particles.md, the same offsets: `Life`
  +0x50 .. `BlendSet` +0x13C; texture +0x150 the city's shared sheet DAT_00617F70) followed by: +0x160 frame flag
  (the prop matrix, else the identity at the instance's packed origin x +0x64, y u16 +0x62 · 0.01 − 200, z +0x68),
  +0x161 repeat while active (up to +0x184 seconds since the activation, 0 = no limit), +0x162 add the striking
  body's velocity, +0x163 lit, +0x164 scale by hit, +0x168 threshold, +0x16C tint floor, +0x170 emit every frame
  while drawn, +0x178 local point, +0x188 count (float). Flags +0x8C: bit 0 main sparks, bit 1 explosion
  (FUN_001C2430: a type-7 explosion-pool object with a blast sphere FUN_002BF9F0(30000, 1, 20, 160) 5 m below the
  prop, sound DAT_006145F4 and the update FUN_001C27B8, F-17's pool; ported, `explosion.rs`), bit 2 the shared pool's settle flag
  around each spawn, bit 4 the main entry as a paper spray. On the disc: street and traffic lights bit 0 (repeating
  for 1.75 s), gas pumps bit 1, hydrants and the cola fountain bit 2 (hydrants repeating for 10.1 s at the packed
  origin), newspaper stands, the ATM and pay boxes bit 4; the fountains, steam, fires, splashes and race flares emit
  every frame (+0x170).
- **Lit tint** (FUN_0038A0B8; FUN_0038E050 with a 1.4 factor): `mAmbientLight` plus, for the two lights FUN_00258B90
  finds at the point, colour · min(1, 1 − d² / `mAmbientTweakRadius`²) · `mAmbientTweakConstant` · 0.02 when
  positive; clamped at 1 per channel, then t + (1 − t) · floor; birth and death rgb are multiplied by it for the
  spawn (alpha kept).
- **Per frame** (FUN_0038CEF0's vt+0x44 for each collected prop, not types 15..29): FUN_0038D9C0, whose vt+0x3C runs
  the +0x170 entries (class 9.. FUN_0038A028 → FUN_0038A0B8; class 1 / 2 FUN_0038E050: the instance matrix, no hit
  scaling) and, with bit 0 and the main entry's +0x170, vt+0x40 (FUN_0038AD30 → FUN_0038AD98(1)); then for an
  activated class 9.. prop (state +0x2F set) FUN_00387F18's tail: the +0x161 entries through FUN_0038A0B8 until
  FUN_00388620 (clock − stamp / 30, mod 2180) reaches +0x184 (then FUN_0038E9D8 stops the slot-3 voice), with bit 4
  and the main +0x161 FUN_0038A838 (one paper each int(30 / (count · dt · 30)) clock frames, grey 0.5, the body's
  point velocity · dt added), with bit 0 and the main +0x161 FUN_0038AD98(0.5).
- **FUN_0038D9C0's own parts** (traced 2026-12-14; f12 and a1 from FUN_00392190 at 0x3924A0 / 0x3924D4: the first
  local player's car speed +0x14 → +4 → +0xB0 (0 without a vehicle) and its position FUN_0051B808 +0x24, the car's
  matrix or else the camera's), in order: (1) the class vt+0x48 animation object (FUN_0038FA30, when the vtable
  has one; "Prop animation" below); (2) the **whoosh-by**: the type's slot-4 record (+0x44 → +4, its voice) when
  the voice is finished (+0x6C = 1, its state after the fixup FUN_0044C388), the session has one local player
  (DAT_00619B10 +0x50 = 1), the player's point is within the voice's near distance (+0x54) of the prop's position
  (vt+0x0C: the matrix translation +0x54 for the inline-matrix classes, +0x14 for 1 / 2) in x / z only, and speed ×
  2.2369 is at least the record's +0x0C (mph): moved to the matrix translation (FUN_0044BD40), put in sound-manager
  group +0x44 = 13 `Prop Whoosh Bys` (FUN_0044A868) and played (vt+0x10). On the disc the street, traffic and
  freeway lights (`Impacts_2:STLIGHT_WSHBY` / `TRAFFLIGHT_WSHBY`), trees and telephone poles (`PHONEPOLE_WSHBY`),
  bus stops, trash cans, dumpsters, mailboxes and hydrants (`OBJ_WHOOSHBY1`..`5`) have one, 80 or 100 mph within
  4 m; (3) FUN_0038EA20, the **ambient voice** (slot 2, +0x3C): within its near distance in x / z it is moved to
  the prop and, when finished, played in group +0x24 = 5 `Impacts` (Atlanta's `a_prop_cokefountain_02x`,
  `PROP_A:FOUNTAIN`, near 30); (4) the **light trails** ("Light trails" below) when the type has lights and
  `hasleds` (+0x98); (5) vt+0x3C / vt+0x40 as above. Ported (`propfx::voices`, `GameAudio::play_prop` with the
  group by slot): the records are read with the library (`mc3_assets::prop::Extras`), one voice per type.
- **The main entry's sparks** (FUN_0038AD98 at 0x38B184; FUN_0038E720 at 0x38E924 likewise; traced 2026-12-13):
  FUN_001D4ED0(life = entry +0x50, floor = the prop matrix's translation y (vt+0x24 → +0x28), size = entry vt+0x48's
  output, count FUN_00397250(int(+0x188 · h)), from = the entry's local position +0x178 through the prop's matrix
  (the body's, +0x14 → +8 → +0x30.., when it has one), to = from − the body's velocity at that point (vt+0x20 /
  FUN_004DB650, else DAT_006BBC20..28) × DAT_00618E20, velocity +0x64, spread +0x70, colours (1, 1, 1, 1) → (1, 1, 1,
  0)). So the effects' sparks are `mc3::sparks` (particles.md "Sparks"); the sprays go to the shared pool
  (`particles::SharedPool`) and the roadside debris' paper system.

**Light trails (pool DAT_00614640; traced 2026-12-14).** Lit types with `hasleds` (+0x98) leave screen-space
streaks behind their lights. The pool (0x4460 bytes, FUN_001D0068 → FUN_001CFD88): +0x00..+0x1C the rate factors
(1, 2.331, 1, 1, 1, 1, 0.8, 1), +0x20 an orthographic camera (−1..1, 0.01..1000), +0x24 / +0x28 the screen-step
fade 0.02 / 0.223, +0x2C / +0x30 the depth fade 20 / 115 (also the range), +0x34 a clear flag (1), +0x38 the
64 × 64 visibility target (`led`), +0x3C `backbuffer` (the frame), +0x40[32] busy bytes, +0x60 + 0x220 · i 32 trails
(FUN_001D0638: 32 points of 0x2C bytes, +0x10 / +0x14 the depth fade, +0x18 the 64 × 64 target, +0x1C its column 0
and +0x20 its row 2 · i, +0x24 the screen texture, +0x28 `veryblack`, +0x2C `none`, +0x5C.. the colour, +0x68 the alpha, +0x70 a break flag, +0x78
the queued points, +0x218 their count). FUN_001D02D0 fills the alpha table DAT_00694700[256]. Per prop
(FUN_0038D9C0, view of the camera FUN_00257240): beyond +0x30 (115 m) of the camera every light's trail is released
(FUN_001D0140, class vt+0x58(i, 0)); else for each light instance (vt+0x2C) with flags bit 3 (its glow queued last
frame) and bit 0, the point P = definition +0x18 through the matrix, raised by +0xA0 (`flare_offset`): without a
trail (vt+0x30), when FUN_0039C9C0 (the view's planes) holds the 0.5 m sphere with |depth| < 115 and FUN_0039E8E0
does not occlude it, a trail is taken (FUN_001D00D8; the prop is listed in the manager's 32 slots +0x0C by
FUN_00392568, and FUN_00392190 releases the trails of a listed prop no longer collected) with colour = `flare_color`
(+0x60..+0x6C) and +0x40 = −1; with one whose live count +0x3C is 0, it is released when the sphere leaves the
frustum or is occluded (the sample then flagged). Then FUN_001D0E48 queues P. Update FUN_001D0190 (from the app
update): each trail's fade rates (+0x00..+0x0C = rates · 2.331), alpha +0x68 = 1, depth fade 20 / 115, and
FUN_001D2000: unless the player camera's +0x6C → +0x5C (set at the end of the player camera update FUN_00515C80 when
the camera manager's mode +0x10 is 4, i.e. FUN_0031F088 cut this frame; the manager update FUN_0031F1C8 clears it),
every point's rgba falls by rate · DAT_00618E54 (to 0 below 3 / 255), counting the points with alpha and no break
(+0x3C); with it the whole trail is reset (FUN_001D21E0: rgba (0, 1, 1, 0), queue empty, +0x70 = 1). The update also
sets +0x68 = 1 every frame, so the taken `flare_color` alpha lasts until the first update. The alpha table
FUN_001D02D0: entry i (x = i / 255) = Σ exp(−((x + c) a)²) b over (a, b, c) = (5.287, 1, −0.991), (1.847, 0.21,
−0.76), clamped to 0..1 after each term, entry 0 = 0 (FUN_0041CE18 is `expf`). FUN_00392190 (App_UpdateWorld) first
sweeps the manager's 32 listed props: one with no trail alive (FUN_0038EC30) that the last collection did not keep
(FUN_0038CE88) has its trails released (FUN_0038ECC0) and leaves the list; FUN_001D0190 runs after it. The draw runs
only with one local player (DAT_00619B10 +0x50 = 1), like the sun. Draw FUN_001D0420 (view draw 0x511D08): the first time, the 64 × 64 target is
cleared; then per busy trail FUN_001D0878: each queued point through FUN_001D0EA0 (projected with the view; moved 1 m
toward the camera; off screen (w < 0 or |ndc| > 0.99) breaks the trail; when it moved more than a pixel on screen
(|Δndc| > 2 / 512 or 2 / 448):
an alpha-only quad of 0.01 · w along the camera rows at the point with ZTST ALWAYS (`veryblack`, colour 0x7F7F00)
and, unless clipped, again with ZTST GEQUAL (`none`, 0x8000007F), then the frame's pixel under the point copied into
the 64 × 64 target at (head + column, row) (FUN_0052AFB0, blend 0xE overwrite), and the new head point: ndc, depth,
a screen-space side vector from the step, colour = the trail's, alpha = +0x68 · (1 − clamp((|Δx| − 0.02) / 0.203)),
zero on a break or a flagged sample); then the strip: 2 · n vertices around the ring from the head, ±0.025 · the
side vector, colour halved with the alpha DAT_00694700[a] · (1 − clamp((depth − 20) / 95)), uv = ((k + column + 0.5)
/ W, (row ± 0.5 + 1) / H) on the 64 × 64 target, additive (FUN_0052ECB8(2)), ZTST ALWAYS, no z write, no fog, with
the orthographic camera. So a streak is only drawn over the samples where the light was in front of the scene.
The point's depth is −clip z of the GL projection (FUN_005311F0), the side vector the normalised step (Δx, Δy,
Δdepth) × (x, y, depth − 10), normalised and turned to y ≥ 0. The `led` clear is the white texture's sprite with
colour 0x00FFFFFF (RGB 0xFE, alpha 0); the copies write alpha only. Both textures come from the dictionary's vt+0x14
FUN_002B9CC8 → FUN_002B9070: TEX1 0x121 (bilinear), CLAMP 0 (repeat). The copy's UV is a whole texel (FUN_0052AFB0: x <<
4), so it averages the four frame pixels around that corner, and row 0's strip reaches the empty row 63. The strip is
clipped at the orthographic camera's near / far (FUN_00531418). Ported (`lighttrail.rs`, `mc3_render::trails`).

**Breakable windows (DAT_006145F8; traced 2026-12-14).** A prop type with +0x60 (only `a_prop_breakwin_02x`, class 9,
no mesh: +0xB4 = 0) has a window: +0x00..+0x2C a local frame (identity at (0, 1.5, 0)), +0x30 its texture
(`a_prop_window`, in the library pack), +0x34 / +0x38 the width / height (4 × 3), +0x3C / +0x40 10 / 10, +0x44 /
+0x48 the u / v scale (1 / 1). The manager (FUN_001C2D70, 8 bytes): +0 a list of window objects, +4 an emitter
(FUN_001D9980(`tune/vehicle/ambientWindowGlass`, 96), texture `fx_ambient_glass`). Each instance's fixup
(FUN_0038B8A8) adds a 0x60-byte object (FUN_001C2E98 → FUN_001C3198): +0x00..+0x2C the prop's matrix with y + 1.5,
+0x30 a slot, +0x34 its colour (0x807F7F7F, FUN_001C66B8 at each library load), +0x54 the prop, +0x5C the next.
Activation (FUN_00388FB0, any contact): the striking body's velocity × 0.8 and the window's world frame W = +0x60 ×
the prop's matrix; with a contact list: +0x38 = the contact point (list +0x2C) in W, +0x48 = the velocity in W,
+0x44 = 1.5; without one +0x38 = +0x48 = 0, +0x44 = 0.5; against a blast sphere (bound type 0x0E of a type-11
object) +0x38 = 0, +0x48 = 17 · (1 − d / 20)⁺ away from the blast, in W, +0x44 = 5. Then FUN_001C3290 shatters it
into slot DAT_006145FC (+0x30; 0..3, round robin) with the LCG DAT_0068B9A8 (seed · 0x343FD + 0x269EC3, u = ((seed
>> 16) & 0x7FFF) / 32768), w = |+0x34|, h = |+0x38| of the definition, I = +0x38 of the object: for each edge of the
pane in turn (0x1C3358 the top (−w/2, h/2) → (w/2, h/2), 0x1C3A0C the bottom (−w/2, −h/2) → (w/2, −h/2), 0x1C40B0
the left (−w/2, −h/2) → (−w/2, h/2), 0x1C4758 the right (w/2, −h/2) → (w/2, h/2)), for each ring r = 0..5 the strip between the edge points at
r / 6 and (r + 1) / 6 (z 0): P₀, Q₀ those two; then k = 1..7: k = 4 puts P = Q = I, else P_k = P_{k−1} + (I −
P_{k−1}) · 2u₁ · k / 8 and Q_k = Q_{k−1} + (I − Q_{k−1}) · 2u₂ · k / 8 (two draws, P's first; past k = 4 the points
stay at I), and each step k writes one shard record (0x6C bytes at DAT_00679E28 + slot · 0x46E0 + i · 0x6C): +0x00
the centre c = ¼ (P_{k−1} + Q_{k−1} + P_k + Q_k), +0x18 / +0x24 / +0x30 / +0x3C the corners P_{k−1}, Q_{k−1}, P_k,
Q_k less c, +0x48..+0x64 their uv ((x + w/2) / w · +0x44, (y + h/2) / h · +0x48). DAT_0070E590[slot] = the count
(4 · 6 · 7 = 168) and DAT_0070E5A0[slot] = 255 (the burst). Draw FUN_001C2FC0 (view draw 0x511BCC) runs
FUN_001C4E70 per window: unbroken (prop +0x2F = 0), when the sphere at the object's translation of radius w/2 + h/2
is in the view (FUN_00531B68) at depth ≤ 220 and not occluded (FUN_0039E8E0): a triangle strip of the definition's
texture, colour +0x34, the corners (−w/2, −h/2), (−w/2, h/2), (w/2, −h/2), (w/2, h/2) through the object's matrix
with uv (0, 0), (0, +0x48), (+0x44, 0), (+0x44, +0x48), normal blend (0, 0x80), FUN_0052EF40(1, 0). Broken: while
the burst byte is set, FUN_001C64B0 (glass from the manager's emitter, above); for t = FUN_00388620 (the time since
the activation) ≤ 3 s, with FUN_0052EF40(1, 1), each shard i: the seed = int(i · x · y · z) (the object's
translation) · 0x343FD + 0x269EC3, d² = |c − I|², r = +0x44: d² < r² flies at once: angle = u₀ · 10 · t about
local x (FUN_0023F088), offset ((+0x48 + (2u₁ − 1) · 5) · t, (+0x4C + (u₂ − ½) · 20) · t − 9.8 t², (+0x50 + (2u₃ −
1) · 5) · t); else after the delay (d² − r²) / w²: τ = t − delay, offset ((u₁ − ½) τ, (u₂ − ½) τ − 9.8 τ², (u₃ −
½) τ), no turn; before it the shard stays. The shard matrix (the turn, at c + offset) times the object's matrix
(FUN_0023E2B8) places the corners; two triangles (P₀, Q₀, P₁), (Q₀, Q₁, P₁) (FUN_00530200(3, 6)) drawn twice: the
window texture with colour +0x34 and normal blend, then DAT_006F4864 with blend preset 7 and grey g = 1 − m₁₁⁴ (the
placed shard's row 1 y): rgb = g / 2 halved into the GS 0..128 range, alpha g. The state FUN_001C2FC0 sets: ZTST
GEQUAL, z write, lighting off, fog on, AREF 100 (FUN_0052EEE0, raw), ATST 5 GEQUAL, AFAIL 3 RGB only, blend 0, and
around the windows the LCG steps once (seed = seed · 0x343FD + 0x269EC3) and is reset to (that seed >> 16) & 0x7FFF
after them; DAT_0068B9A8 starts at 1 (the static initialiser 0x1C66C8), and only the window code uses it. The texture
`a_prop_window` is an engine texture object (FUN_0052C838: TEX0 +0x40, CLUT record +0x90, image record +0x94 with its
texels at +8, swizzled when its u16 +0x30 is 0x0101), in Atlanta's library a 64 × 64 PSMT4 pane: a 2-texel black
frame (alpha 0x80) around glass (RGB 0x43, 0x45, 0x4F, alpha 0x24). FUN_001C64B0's burst: the emitter's `Velocity` (+0x64) =
(+0x48, +0x4C + 1, +0x50), `PositionVar` (+0x58) = (|w| / 2, |h| / 2, 0), its position the object's translation, n =
clamp(int(|w| · |h| · burst / 255 · 1.5 · 46), 1, 50) through vt+0x1C (FUN_001F49A8) with the object's matrix, then
burst −= int(dt · 50 · 30), clamped to 0..255. Ported (`breakwin.rs`, W-04; the texture through `mc3de
propwindows`).

**Prop animation (traced 2026-12-14).** FUN_0038D9C0 first runs the class vt+0x48 object (classes 16, 19, 20, 23,
24; their instances +0x30 / +0x40 / +0x60 / +0x70 / +0x80) through FUN_0038FA30: with a track (+0x40), +0x34 +=
dt · +0x30 (a loop flag +0x4A wraps it, else it stops at 1 with +0x49 set and its voice +0x44 stopped), the track
FUN_00394C68 at +0x34 + +0x38 gives a rotation (Euler, +0x04) and a translation (+0x10) applied to the base
frame (+0x00..+0x2C) and set as the prop's matrix (vt+0x54); the voice follows. Classes 15..29 are not in
FUN_0038CEF0's walk: FUN_00392190 runs their vt+0x44 from its own loop over class lists 15..28 (0x392378..0x3924BC,
by distance). The object's offset per vtable (FUN_00392D48): 0x62DB30 / 0x62DBA0 (classes 15 / 16) +0x30, 0x62D220 / 0x62D300
(19 / 20) +0x60, 0x62C858 / 0x62C968 (23 / 24) +0x70, and two more return +0x40 (0x62D8F8 / 0x62D990) and +0x90
(0x62C3A0 / 0x62C4D8), for classes the shipped libraries do not place; classes 9..12 return 0. Its fields: +0x00..+0x2C the base frame, +0x30 the rate, +0x34 the time, +0x38 the
phase offset, +0x3C the output key (0x1C bytes), +0x40 the track, +0x44 the voice, +0x48 / +0x49 / +0x4A flags
(+0x49 stopped, +0x4A loop). The states: FUN_0038D730(prop, state, reset) takes the type's +0x64 + 4 · state track
(FUN_0038FCF0: rate = the track's +0x00, loop = its +0x05; when stopped (+0x49) the time is 0 and the output key 0,
else FUN_00394E68(track, output) gives the time, not traced further) or, without one, the +0x7C + 4 · state
sound alone (FUN_0038FE18), or neither (FUN_0038FEC8: loop off, voice stopped); the voice (vt+0x28 with the sound
record, FUN_0044BD40 at +0x24, FUN_0044A868, vt+0x10 play) restarts with each. The level entry FUN_0038D588 →
FUN_0038D6B8 (FUN_0038F9A8: stopped, rate 0.1, no track) → FUN_0038D730(prop, 0, 0) starts state 0; the signal
groups' FUN_00507EC0 sets states 2 / 3 / 4 / 5 on their props by their light bits, FUN_005A3168 state 4. The track
FUN_00394C68(t, track, out): a one-key track, t ≤ 0, and t ≥ 1 with the loop flag give key 0, t ≥ 1 without it the
last key; else t · the last key's time falls in key 0's segment unless past key 1, then in the segment ending at the
first key ≥ it, and both triples (Euler angles +0x04, translation +0x10) are interpolated. FUN_0041C688's sin / cos
take an angle beyond ±3.15 as its 16-bit binary angle. The loop's gate: a prop whose type has a state-0 track
runs vt+0x44 only while its sphere centre (vt+0x10, FUN_0038EDE0) is nearer the first player's vehicle (FUN_0051B808
+0x24) than min(type +0x9C + radius (vt+0x14 → type vt+0x1C), 300), that sum quartered with two or more local
players; the others always. vt+0x54 (FUN_005C4260 / FUN_005C3220: the 4 × 3 matrix at +0x30; FUN_003978B8 for
15 / 16: FUN_0038EF00 then Euler angles +0x20 and position +0x14) files the prop again and places its lights
(FUN_0038EF00), not its collider. The shipped state-0 tracks: Atlanta's crane, gas sign and Coke sign, Detroit's gas
sign, rail crane and crane, San Diego's gas sign, Belmont coaster, carousel, SeaWorld ride, crane and buoys; the
garage doors, drawbridges and train-crossing gates only have tracks for later states. Ported (`propanim.rs`,
`PropGlows::animate`).

**Prop states (traced 2026-12-14).** FUN_0038D730(prop, state, reset), in full: with `reset` FUN_0038D6B8(prop, 0)
first: FUN_0038EB58 turns every light off (vt+0x2C(i) → FUN_00259B60(light, 0): flags +0x22 & ~5), FUN_0038F9A8(anim, 0)
(running (+0x49 clear): FUN_0038FEC8, the loop flag cleared and the voice stopped; stopped: loop 0, rate 0.1, time 0,
track 0) and FUN_0038D730(prop, 0, 0). Then the animation part above (FUN_0038FCF0 / FUN_0038FE18 / FUN_0038FEC8; a
state with only a sound keeps the running track) and the light part: FUN_00397140(type, state, 5 taken as 2) finds the
type's light record (+0x54, count +0x4E, 0x0C bytes: +0x00 the state, +0x04 a count, +0x05.. light indices) and turns
each listed light below the type's count (FUN_0038EDA0: +0x97) on (FUN_00259B60(light, 1): | 5). FUN_00394E68(track,
key), the time where a running object continues on its new track: for each segment i, FUN_00394B70 projects the key
onto it (FUN_0023A6B8 → FUN_0023A788: f = d · (key − k_i) / d · d with d = k_(i+1) − k_i, 0 when that is ≤ 0, 1 when
d · d ≤ it), by the translations or, when the key's translation is zero, the Euler angles; the first f strictly
between 0 and 1 gives t_i / T + (t_(i+1) / T − t_i / T) · f (T the last key's time), else the last f (0 or 1; 0 for one
key). FUN_0038FA30 at an unlooped end also stops the voice unless its `.td` flag is set (FUN_0044AA28) and the object's
+0x48 is clear (FUN_0038F7F8: +0x48 = the type name lacks `trainxing_gate_01x`, 0x65BB1D), and moves the voice to the new
origin. The level entry (vt+0x38 = FUN_0038D588 in every class vtable) also sets state 0's lights: the packs hold the
result (in all four midnight libraries every one of the 21,433 lit instances' flags equal the entry's), and their
animation objects hold FUN_0038F7F8's values (stopped, rate 0.1, time 0, no track).
- The voice (+0x44, FUN_0038F7F8): FUN_0044B0C8 (vtable 0x632858), flag 8 (+0x70), volume and pitch 1 (FUN_0044A638 /
  FUN_0044A6A8), near 50 / far 200 (FUN_0044BC80), group DAT_00619318 +0x24 (5 `Impacts`); vt+0x28 FUN_00449EA8 takes a
  `bank:sound` name: the type's +0x7C + 4 · state is a name pointer (`PROP_D:TRAINXING_GATE_01X_RED`, …), and a name its
  bank lacks keeps the voice silent (FUN_00449EA8 returns 1 with the name copied). The banks hold few: Detroit
  `PROP_D.td` the gate's `_RED` / `_R2G` (flag 1), the drawbridge's `_RED` / `_R2G` (0), the garage door's `_GRN` /
  `_RED` (1), `HPPRESS_01X_DEF`, `HPROBOTARM_01X_DEF`, `RRCRANE_01X_DEF`, `CRANE_01X_DEF` (0); `PROP_A` / `PROP_S` the
  garage door's two.
- Who sets states: the level entry (0); the traffic signals' FUN_00507EC0(signal, bits) on each of the signal's props
  (+0x20, count +0x1D) with reset: bit 4 (green) → 4, 2 (amber) → 3, 1 (red) → 2, 8 (red while another approach is
  amber) → 5, none → nothing (roadgraph.md "Traffic signals"); its callers FUN_005073F8 (the stage switch),
  FUN_00507790 / FUN_00507950 (the groups and a forced approach) and FUN_00507D58 (each signal at a controller reset
  FUN_005071B0: state 4, then each prop's vt+0x50 — FUN_00388318 for classes 9 / 10 / 23 / 24, the light prop handed
  back to the level (ported for a race's signal events, `Props::reset_where`), FUN_0038D608 for 19 / 20, filed again); the garage doors' trigger event (vtable 0x636148,
  race.md "Garage doors"): FUN_005A3168 state 4 (open), FUN_005A3350 state 2 (close), both without reset; and the
  trigger event kind 11 (vtable 0x636110: FUN_005A33D0 sets state 1 on the race prop FUN_003925A8(index); no shipped
  race has one). The shipped records (Atlanta): the single traffic light (class 10) lights 1 / 2 / 3 at states 2 / 3 / 4
  and light 0 at 0, the double (10) lights 3 + 6 / 2 + 5 / 1 + 4 and 0 at 0, the hanging one (class 2, no state-0
  record) 0 / 1 / 2; `d_prop_trainxing_01x` and the gate their lamps at 2 (and 5); the gate's
  arm turns 0 → 1.309 about z at state 2 (rate 0.5) and back at 4 (0.7); the drawbridge (Detroit, eight, two per
  crossing) holds 100 of 150 key time then rises to −0.288 about x at 2 (rate 0.3) and comes down at 5 (0.4); the
  garage door rises 2.427 at 4 and drops at 2 (rate 0.6).
  GU-144: class 19 fixed bodies now take the same animation displacement from rest as the mesh.
  With a static collider the Scion stopped at X 94.24 in front of the visibly open San Diego to
  Atlanta door. With the animated pose it crossed the X 91.92 line and loaded Atlanta.
- FUN_00392620(manager, name, position), the signal's prop: the type by name (FUN_00392B18 → FUN_0024A588), then among
  its class list (type +0x4D) the instance whose matrix origin (vt+0x24 +0x24 / +0x2C) is nearest in x / z below
  1e7 squared (FUN_00393480), then the race props (manager +8, FUN_00393E58) with the same running best, whose result
  replaces the first when that list exists.
Ported (`propanim.rs`: `State::set` / `reset_to`, `time_of`, `set_lights`, `signal_prop_state`, the voices as
`props::ANIM_SLOT` sound events; `PropGlows::bind_signals` / `set_signal` / `set_state`; `GameAudio::play_prop`).

Collision callbacks (prop instance sub-object at +0x20, vtables 0x62CAE8 class 9 / 0x62C9D8 class 10, and the same
entries in 0x62C6A8 class 11, 0x62C8C8 class 23, 0x62C7B8 class 24; entries 18 – 20 call FUN_003888C0 / FUN_003889D0
/ FUN_00389FD0 on the instance; classes 5 / 19 / 20, vtables 0x62D450 / 0x62D290 / 0x62D1B0, have no pre-process, a
post callback FUN_003911F0 driven by the type's +0x5C part object, and no third; see "Prop effects" below):
- FUN_003888C0 (contact pre-process): while the instance state +0x2F is 0 and the archetype is kind 3 with
  +0x94 ≥ 0, writes +0x94 into each contact of the list (count at list +0x00, 0x80-byte contacts from +0x0C, the
  value at contact +0x40, the contact's combined elasticity, see below). The contact list holds up to 0x40 contacts
  (FUN_004A1E78 adds one, then FUN_004A1F88): FUN_005A8380 fills +0x00..+0x08 a vec3, +0x0C / +0x10 two words,
  +0x14 / +0x20 two points, +0x2C the normal, +0x38 a float (the depth), and zeroes +0x3C, +0x40, +0x44 / +0x45 (then set from the caller's two bytes), +0x48.. (then the caller's vec3) and +0x54..+0x7C
  (+0x54 the stored impulse that FUN_004A2D60 reads, flagged by the byte +0x44 of the list-relative layout). Before that, when DAT_00617F50 is set and the
  other object's type (vt+0x0C) is not 4, it clears list +0x20B8 or +0x20BC, whichever side that object is.
- Contact materials (the pair-listener vtable 0x6348C8: vt+0x1C FUN_004EACC0 per contact list): FUN_004DD248 first
  combines the two sides' materials (FUN_004DCD90, the `.physicst` base: friction +0x28, elasticity +0x2C) into each
  contact as +0x3C = max(0, μA · μB) and +0x40 = min(1, eA · eB); then vt+0x20 FUN_004F2318 calls each object's
  pre-process callback (vt+0x48, object 1 then object 2: FUN_003888C0 for props), then the solve. The friction
  anchors (0xB0 bytes, FUN_004F4070) copy +0x3C to anchor +0x48, the μ of the friction clamp |tangent| ≤ μ · normal
  in FUN_004F44C8, and +0x40 to anchor +0x4C. So a street light's +0x94 (0.2) replaces the product of the car's and
  `prop.physicst`'s (0) elasticity, and the trees' −1 leaves it. Afterwards vt+0x0C FUN_004F2440 calls the objects'
  vt+0x4C (FUN_003889D0 below). The port: every material collider multiplies (props `props.rs`, `ContactHooks`;
  city surfaces `World::apply_surfaces`; the car chassis with its bound material).
- Prop activation (the prop vtable 0x62CAE8: vt+0x68 FUN_00388F00, vt+0x6C FUN_00388FA0 = 0, vt+0x70
  FUN_00388880, vt+0x8C returns 0): an inactive object is a static collider in the level. FUN_00388880 calls
  FUN_004DF520 unless the online-session flag DAT_00617F50 is set (FUN_001A3AA0: the network object DAT_00619D5C
  +0x10 ≥ 0, its local slot, −1 offline). FUN_004DF520 takes the threshold T from vt+0x68 (vt+0x6C when the
  object's level state is 1 or 5): K · √mass with K = archetype s16 +0x90 for kind 3 (30; 250 on the gas pumps) or
  DAT_006160A4 (30, never written), and the mass from the archetype class vt+0x24 (`lwc1 $f0,0x1C(a0)`). It sums the
  pair's contact impulses (FUN_004A3B30 over FUN_004A2D60) and, past T, returns true with T / |J|. FUN_004EACC0 then
  drops the activated side from the pair (list +0x20C0 / +0x20B8 or +0x20C4 / +0x20BC), activates it and solves the
  pair again (FUN_004EAFA0 → FUN_004DE3A0 (which calls the object's sub-object vt+0x74: for classes 9..12 / 23..26
  the thunk 0x5C2C60 → FUN_00388FB0, the base activation; when the type's +0x60 is clear it first asks FUN_0038EFD0
  for a local player (DAT_00619B10's slots with a vehicle) whose car is within √(DAT_00617F68 +0x90) in x / z,
  22500 = 150² from FUN_003920C8, and with none it disables the object instead: +8 bit 7 cleared, DAT_006C31A0 += 1,
  state +0x2F = 2, out of the prop manager's cells (DAT_00619EEC +0x18 vt+0x1C) and the level (FUN_004DFC80), no
  active record, no sound or effects; on the disc only `a_prop_breakwin_02x` has a +0x60, a local frame; ported,
  `Props::activate`), which applies the pair's stored contact impulses × T / |J| to both
  sides, → FUN_004EB360). Level states (DAT_00619EEC +0x20, a byte per instance id): 1 / 5 active (FUN_004E0098
  returns the 0x2C0-byte record at level +0x40, body at +0x14), 2 inactive (+0x50 records; FUN_004EB558 activates
  only these, through the object's vt+0x60: FUN_004DF4A8 for classes 9 / 10, which returns the object only when
  its threshold is ~0, and FUN_004DF310 for class 19, the garage doors, which always does), 0 / 3 the +0x34 / +0x60
  tables (state 3 is set only by vt+0x80 FUN_004E3D98, called only by the re-grid FUN_002C1268 for records
  already there, so the +0x60 table stays empty in play). Classes 9 / 10 / 23 enter the level through FUN_00388318 → level vt+0x88 FUN_004E39C8 (state 2); class 19
  (the garage doors; vtable 0x62D290, no vt+0x68..+0x70, vt+0x24 / vt+0x28 return 0) through vt+0x5C FUN_00390A08 →
  level vt+0x84 FUN_004E3918 (state 0, static), so it is never activated. Level vtable 0x6274B8 (object at
  DAT_00619EEC, built by FUN_002BFDE0 in FUN_002C25C4): vt+0x20 FUN_004E2288 remove (state 6), vt+0x28
  FUN_004E4A18 reset (re-lists a record whose cell changed), vt+0x84 / vt+0x88 add static / inactive, vt+0x38 /
  vt+0x3C FUN_004E4B28 / FUN_004E4B58 the active records in the array +0x98's order (appended by FUN_004E29B0 when
  the record's bit +0x9C is clear, a freed record's entry left until an iteration meets it and puts the last entry
  in its place), vt+0x40 FUN_004E9530 / vt+0x44 FUN_004E7218 the step's start and end, vt+0x54 FUN_004E6C88
  deactivate (vt+0xEC: freed at once outside the step, deferred by +0x13 within it), vt+0x78 FUN_004E3A90 add active,
  vt+0x1C FUN_004E2210 leave (→ vt+0x20), vt+0xD0 → vt+0x104 FUN_004E6DD8 activate (a record from cell 0's free
  list, a stack: FUN_004E1EE0 pops, FUN_004E24D8 pushes; its last argument is stored at record +0x12). vt+0xD0
  FUN_004E71B0 acts only on an object whose record is in state 2 (→ vt+0x104) or 3 (→ vt+0x100); vt+0xEC refuses an
  in-step deactivation of a +0x12 record (returns 0) and otherwise sets +0x13; FUN_004E24D8 clears both at the free.
  A deferred record stays active to the step's end: the contact handler FUN_004EB558 treats an object with a state
  1 / 5 record (FUN_004E0098) as active, so nothing reactivates it, and FUN_004E9820 integrates only records whose
  sleep state is 1 (or that have no sleep object), so it stays where it froze. FUN_004E7218 moves a state-5 (list B)
  record to list A without reading +0x13, so one deferred in the step it entered is freed at the next step's end.
  The records are shared with the traffic's vehicles (vt+0xD0(…, 1): +0x12 set) and loose parts (traffic.md
  "Physical traffic cars", "Loose parts"). Ported as `props::Records`, shared by the city's and the race's props
  and the traffic (GU-118). Each grid cell (level +0xE8, 10 bytes) heads five lists, each linked at
  the head (newest first); the order a query meets them is peds.md "Avoidance" (GU-118).
- FUN_003889D0 (after a hit): for prop types with +0x4D (the class) in 9 – 12 or 23 – 26 that are active, the
  instance breaks into its parts (see "Break parts" below); types with +0x4C set play the break
  effects past the speed at (type +0x38 / +0x48) +0x0C. Finally a kind-3 archetype with +0x92 == 1 sets its state
  +0x2F = 2, clears +8 bit 7 and leaves the level (vt+0x20 FUN_004E2288: unlinked, its active record freed, state 6,
  id −1), so a hit tree or window is out of the level and the picture until the props' reset adds it again (vt+0x88;
  corrected 2026-12-21 and 2026-12-22, it had read "handed back as inactive", so trees stayed solid; `Props::hand_back`).
  Observed in PCSX2 (San Diego, the capture-the-flag state, 2026-12-22; the player's Jetta placed 12 m from the
  `s_prop_alpha_tree_01x` at (−947.3, 194.2) and set to 25 m/s): it passes the trunk at 20.1 → 18.8 m/s and drives on,
  the tree is gone from the picture, and a second pass over the spot meets nothing.

**Break parts (traced and ported 2026-12-07).** A class 9 / 10 / 11 / 23 / 24 instance holds its parts at +0x14
(0x10-byte entries, count byte +0x2E): +0x00 → a prop type of its own (`<type>_breakpart01`, …, with its model),
+0x04 → that part's physics archetype (e.g. the planter's: mass 50), +0x08 the spawned instance (0 on the disc),
+0x0C 0x7A7668. Over all 36 variants' packs: 0 parts on 23,634 class-9 instances, 1 on 39,708, 2 on 11,925, 3 on 2,304, 5 on
531; classes 10 / 11 / 24 mostly 1 or 2 (the planter 1, the bench 2, the table 3).
Part i's offset is *(type +0x58)[i] → +0x04: type +0x58 points at an array of pointers to { name pointer (the part
type's name), vec3 offset } (vt+0x7C FUN_00389EB8 returns identity rotation with that translation), so it sits at the
parent's matrix moved by the offset in the parent's frame (type +0x50 holds the part count, equal to +0x2E in every
instance). All 2,340 part entries over the 36 libraries have offset 0 and name their entry's part type: the part
models are in the parent's frame. In the post-solve
callback FUN_003889D0, while the instance is active (FUN_004E0098 finds its record):
- when the other object is a car (vt+0x0C 8) owned by a local player (+0x5E clear) and FUN_00513718 passes, the
  statistics `gHPR` and `nHPR` are recorded (DAT_00619DF8 vt+0x24; ported, `racestats`);
- with parts (+0x2E ≠ 0): the list's summed impulse on the prop (FUN_004A3B30) and its torque about the body's
  centre of mass (FUN_004DEC28) go to the body's linear / angular impulse (FUN_0057AC80 / FUN_0057AF60) and are
  applied at once (FUN_00579418: momentum += impulse, velocity = momentum / mass, the spin likewise); the impulse
  FUN_004A2F68 also accumulates at instance +0x54; each part is made (FUN_0038B760: FUN_00394078 creates an instance
  of the part's type with the part's archetype, FUN_004DEF50, parent +0x70, placed by vt+0x54 from the parent's
  matrix), its +0x74 cleared, its +0x08 bit 7 set (enabled), its phInst flag 0x10 set (FUN_004DEFB8); the parent's
  bit 7 is cleared and FUN_004DF788 splits it: each part's phInst gets the parent matrix × the part offset
  (FUN_0023E2B8), is added to the level as active (level vt+0x78) with the parent's velocity at its point, v + ω ×
  (p − centre of mass), and spin ω (FUN_004DFA48 / FUN_004DFB78), and the parent leaves the level (vt+0x1C). The
  parts are made from the library's 16 × 0x80 part pool (library +4, FUN_00394010), shared by the city and race
  props: FUN_00394010 links the 16 entries into the free list in index order (head +4, tail +8; the used list's
  oldest at +0xC, newest +0x10); FUN_00394078 takes the free list's head or, with none free, first recycles the used
  list's head (FUN_003940F8 → FUN_0038B5F0: unfiled from the manager, removed from the level with vt+0x20, entry +0xC
  = 0 and its archetype released, FUN_004DEF50(entry +0x20, 0)), and a freed entry joins the free list's tail.
  FUN_003889D0 makes all of the prop's parts before FUN_004DF788 adds any to the level, so a recycled part's record
  is free (on top of the free stack) when the new parts enter. Within the step each part goes to list B in the part
  order, the parent's record freed after them (GU-118). The pedestrians' obstacle table keeps an entry's phInst,
  so a stale table reads whatever part the entry holds now (peds.md "Avoidance").
So a knocked bench, planter or table is replaced, in the step it is first hit while active, by its break parts
flying with its velocity. The parts' types are ordinary prop types (sounds, archetypes), placed by the parent.
The velocity point (FUN_004DFB78): r = the part phInst's matrix position (+0x34..) − the parent's centre of mass
(FUN_0046BE30 into FUN_004DFA48), v = parent v (+0x40) + ω × r, set with FUN_0057C108, spin ω (+0x4C) with FUN_0057C1D8.
The torque FUN_004DEC28 sums (contact point − body +0x84 (the centre of mass)) × the point's impulse over the list.
Port: `PropPhysics.ReadLibrary` → each body's `parts`; `ModelLoader.LoadPropLibrary` draws part j as
`…#prop<class>.<index>~<j>@…`; `mc3::props::Props::break_parts`.

### `tune/effects/<city>_<time>_<weather>.mccolorfilter`

An `mcColorFilter` tune object (vtable 0x6241E0) built once by FUN_001DD868 (stored in `DAT_0061475C`) and loaded
by the variant name `"%s_%s_%s"`. Fields (FUN_001DDB78): `color_r` +0x30, `color_g` +0x31, `color_b` +0x32,
`color_a` +0x33 (u8), `m_drawFilter` +0x34 (bool). Constructor defaults: RGB 255, alpha 0, draw 1, so a variant
without a file draws nothing.

Draw (FUN_001DD9E0, render layer 12): only when `m_drawFilter` and `color_a > 5`. One untextured full-screen sprite
(0,0 to the frame size) with colour `r | g<<8 | b<<16 | ((a + 1) >> 1) << 24`, i.e. GS alpha 0..128; `ALPHA_1` mode 0
= 0x44, `(Cs - Cd) * As + Cd`; Z write off (`ZBUF.ZMSK`); frame alpha masked (FUN_0052EF40(1, 0)), restored after.
Its renderer mask is 0x80 (slot 12), so it draws in the scene loop's pass 0x80, after the city and the traffic and before the
cars' pass 0x100 (glow.md "Sense of speed"); the engine draws it (`fs_color_filter`) just before the car bodies' step
(since 2026-12-13, R-16; before that after every step).

## Texture names `none` / `nonresident`

The texture dictionary's lookup (vtable 0x6271B8, slot +0x0C = FUN_002B9B88) creates a texture object on a miss
(FUN_002B7038). It does not load `none` or `nonresident` from disk: `nonresident` becomes an 8 × 8 black texture
(alpha 0x80) and `none`, like any name whose load fails, an 8 × 8 solid white one (255, 255, 255, alpha 0x80). Shader
texture parameters a `.type` leaves unset are looked up as `none` (FUN_002AFC18), so such passes draw with white.

## Compiled render states (pass records)

A compiled shader's passes are **pass records** chained from shader +0x08: { +0x00 → state stream, +0x04 byte: an
index into the table DAT_0070FA70 (GS register 0x700000A0), +0x08 texture slot, +0x14 texture-matrix container,
+0x1C → next pass record }, so the first pass's texture slot is shader +0x10, its container +0x1C and the second pass
+0x24 (water, `city_specular`). The template compiler writes each state with FUN_002B04B0(ctx, id, value):
`[id][value]` for values below 256, else `[id | 0xC0][value, 4 bytes LE]`; 0xFF ends the stream. FUN_002B1F40
replays it (any of bits 0xC0 set → the 4-byte form) into the GS state shadow DAT_70000060[id] with a dirty bit per
state, then applies the pass's texture and container (FUN_002B1BA0). `basecolor r g b a` (parser 0x2B17E0) is state
8 = r | g << 8 | b << 16 | ((a + 1) >> 1) << 24, i.e. DAT_70000080, the colour the city programs read as mem 42.

City and prop shaders belong to shader manager 3, so class 0x13 (light, smoke, fire and fountain cards) is drawn by
FUN_005971C0 (vtable 0x635B68), not by the car caliper's FUN_003B94E8 (corrected 2026-12-22). Every card stream has a
basecolor, so the card's tint is its compiled template colour (Atlanta: e.g. `c8 f0 f0 f0 36`, `c8 ff ff ff 4b`,
`c8 cc 3f 3f 66`).

**Turning cards (traced and ported 2026-12-22, GU-189).** FUN_005971C0 turns a mesh without light sets (every shipped
card) to the camera. The instance keeps its y axis and its position; with d the unit vector from the position to the
camera, x = unit(d × y) and z = unit(x × y). Two things vary by position (x, z): the clock the waveforms read runs
(x + z) · 2.4333334 s ahead, and when (int)(1269 x) + (int)(1031 z) is even the x axis is negated (with the cull side
swapped), so about half the cards are mirrored. Ported in the vertex stage (`card_model` in scene.wgsl; the reflection map
turns them to its own camera), for materials exported with `extras.mc3.billboard`; cards draw without culling, so the swap
has no counterpart. Seen in Atlanta renders: smoke and light beams that were edge-on from the side now face the
camera.

## Shader waveforms (`scales` / `scalet` / `slides` / `slidet`)

The `.shadert` parser (FUN_002B0AC0) reads each of these as a 0x18-byte record (FUN_002AEB80): `constant v` gives
type 5 with v at [4]; `waveform [inverse] <linear|sawtooth|sin|triangle|square> a b c d e` gives [0] = a, [1..4] =
b..e, the type byte +0x14 (linear 0, sawtooth 1, sin 2, triangle 3, square 4; sawtooth also for any other name: the compare FUN_00432850 ignores case but
takes the whole word, so `checkpoint_arrow.shadert`'s `sine` is a sawtooth and its stripe scrolls steadily, frac(t + 0.5); the
port drew a sine until 2026-12-20) and
the inverse flag +0x15. The evaluator FUN_002AEE00(record, params, params2) returns [4] for type 5; otherwise each
field is a number, or, when its bits fail the float test (& 0xFF800000 = 0), a parameter reference (bit 0x100: the
material's parameter array [& 0xFF], else the second array [& 0xF]). With p = [1] · [2] + [3]: type 0 keeps p,
other types take f = p − floor(p) and give sin(2π f) (2), the triangle 2f / 2(1 − f) (3) or f ≥ [4] ? 1 : 0 with
offset 0 (4); inverse gives 1 − x; the result is [0] · x + [4]. A record with [0] = 0 is therefore the constant [4].

The second array is DAT_0070E528 (FUN_002B1F40's callers pass it); its [0] is the game clock DAT_0070E524 in
seconds, copied there every frame (0x1A3870). The clock is zeroed at boot (0x4333D0) and advanced by the frame time
in FUN_00433440. FUN_002AF440 builds the texture matrix from the container { +0 disabled, +4 `scales`, +8 `slides`,
+0x0C `scalet`, +0x10 `slidet`, +0x14 rotation }: rotation × 2π about (0.5, 0.5), then the scales (about the
centre only on an axis without a slide: 0.5 − scale / 2),
then `slides` / `slidet` added to the U / V translation, each wrapped into [0, 1]. Light cards (0x7B2258, +0x1C)
use only linear `slides` with [2] = the clock, so their U scrolls at [0] · [1] texture widths per second.

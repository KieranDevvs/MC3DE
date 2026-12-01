# City occluders (`city/<city>/<city>.occlude`, F-37)

Text file loaded by `mcOccluderSystem` (FUN_0039EDF0 `LoadDataset`, FUN_0039ED00 `LoadDynamicGeomDataset`; reader
FUN_0039EED0 → FUN_0039F6A8 header, FUN_0039F308 geoms, FUN_0039F1C8 primitives). Lines starting with `;` are the
exporter's scene paths (`;|occluders|boxOccluders|box2 [0]`, `;|occluders|planeOccluders|plane_45 [0]`).

```
version: 3                      (anything else: the file is rejected)
num_geoms: n                    convex occluders, 0x24-byte records (FUN_0039F008)
num_primitives: m               flat polygons, 0x20-byte records (FUN_0039EF58)
n × geom:
  verts: k                      (k ≤ 255)
  activate: a                   s32 → record +0x1C
  sphere: x y z r               bounding sphere → +0x00
  k × (x y z)                   vertices (FUN_0039D498), array +0x14, count byte +0x21
  edges: e   e × (i j)          vertex pairs (FUN_0039D4C8)
  faces: f   f × {
    faceIndices: c   ignoreFace: b   c × vertex index
    edgeIndices: c   c × edge index }
m × primitive:
  verts: k   activate: a (→ +0x18)   k × (x y z)
```

After loading, FUN_0039CF90 records for each face edge whether it runs with or against the edge's stored direction;
FUN_0039F7A8 walks a set of edges (a bit mask) into a closed loop, the silhouette from which the occlusion planes are
built at run time. Counts: San Diego 430 box geoms + 4 planes; all four cities parse (`mc3_assets::occlude`).

The run-time test FUN_0039E8E0(radius, frustum, centre) is "occluded": for each active occluder's plane set (frustum
+0x8A0 count, sets of 0x220 bytes at +0x8B0 with a count at +0x9BC), a sphere is occluded when it is on the inner
side (distance ≤ −radius) of the occluder's front plane and of every silhouette plane; a VU0 microprogram does the
same when DAT_0061857E is set. How the planes are built per frame and what `activate` controls are not traced yet.

## Run time (outline)

- FUN_0039FF30 projects a point through the camera's view-projection (camera record via FUN_0039D678, rows at
  +0x140..+0x17C) to GS screen space: x' = x / w · scale + offset − 1792, y' = (y / w · scale + offset − 1824) / 2
  (the 2048-centred GS window, half-height field), flagging points with |z| > w as clipped.
- FUN_0039FBA8 keeps per-scanline span lists (depth-sorted `{depth, x0, x1, next}` nodes from a pool) and returns
  how many pixels of a new span are newly covered: a screen-space coverage estimate used to rank occluders.
- FUN_003A00E0 gathers, for each frustum (count at +0x8A0 of the culling context, up to 0x1100 bytes each), the
  selected occluders' plane sets (front plane +0x9B0, then +0x9BC planes of 16 bytes at +0x8B0 per 0x220-byte
  set), copies them into the VU0 data buffer DAT_006CBCE0 and DMAs them (VIF0) to VU0, where the microprogram run
  by FUN_0039E8E0 tests spheres against them.

The occlusion test only removes objects that are hidden anyway, so it changes nothing visible; in the engine it would
only matter for performance and for the roadside-debris spawner's occluder test (GU-26, no rail is treated as
occluded). The engine does not run it.

## `<city>_pvs.aib` (not read)

Despite the name, `city/<city>/<city>_pvs.aib` is not visibility data: it is a second, much denser road graph in
the same TSV1 chunk format as `<city>_city.aib` (roadgraph.md; same tags 0x410C, 0x4100, 0x4108, 0x4101, 0x4109,
0x4107…; San Diego 22,394 vertices against 3,525). The game never opens it: the only `.aib` name it builds is
`%s_city` (strings at 0x66DF4A.., the road graph loader), and no string contains `_pvs`. It is an unused export.

## `activate` and occluder selection (FUN_0039DC38)

`activate` is read as a float activation distance (geom +0x1C). An occluder is considered for the current frustum
only when the camera's horizontal (xz) distance to its sphere centre is at most
(activate, or 40 when activate ≤ 1) × 2.49 (DAT_00618584, initialised data) + the sphere radius; at most 8 occluders
are kept per frustum (+0x8A0 < 8). The occluder is skipped when its sphere fails the camera test FUN_0039EBC0. Its
planes: every face that faces the camera (camera − face vertex · face normal ≥ 0) adds its plane (FUN_0039D6D0)
and toggles its edges in a mask; the edges left set once (silhouette edges, unless both ends are clipped,
mask 0x555) each add a plane through the camera and that edge, oriented by the face winding. Primitives (flat
polygons) use their own +0x18 the same way.

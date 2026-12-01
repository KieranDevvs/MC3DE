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

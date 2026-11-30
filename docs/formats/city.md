# City geometry — `resources/city/<city>_<time>_<weather>.pck`

Resident city files in ASSETS.DAT (~8 MB each; also `_fog.pck` and `_bnd.pck` variants). Same memory-image
family as car definitions (word 0 = address of file offset 0x80). Code: `ModelLoader.LoadCity`;
viewer path `resources/city/<file>.pck:city`.

Atlanta (midnight, clear): **1,353 meshes, 7,920 VU batches, 247,538 vertices, 207,424 triangles**;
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
- No per-vertex colours (pre-lit via the +2 W index).
- Mesh header material count is a **u16** (the upper u16 is a flag set on most city meshes).
- Material list entries may point at packet records **or directly at the VIF stream**; packet-record lists
  can be shorter than their count (the first stream follows them). Read records while they point at a batch.
- Renderer: VU1 programs **0 and 14** (both take ADC from bit 0 of the +2 vector's X, like cars).
- Batches without a +2 upload (UV-only layouts) get that data from earlier in the packet; treated as one strip
  for now. Bridges there are coplanar and not visible at city scale.

## Textures

City textures are the TEXTURE.DAT `.ppf` packs, whose slots are raw GS memory images with no objects. The
TEX0 values that address them are expected in these resident files (shader/material objects); not decoded yet,
so the city renders untextured.

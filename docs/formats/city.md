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

## Textures (not decoded yet)

City textures are the TEXTURE.DAT `.ppf` packs, whose slots are raw GS memory images with no objects.
Their descriptors are **city texture objects** in the resident file (type tag `0x007A2320`, ~9,000 TEX0
values in Atlanta, mostly PSMT8/PSMT4 16-128 px):

```
+0x00 type tag 0x007A2320
+0x04 u8 ?, u8 ?, u16 (e.g. 0x0115)            candidate slot number
+0x08 u32 level-0 id (e.g. 0xA6)               candidate GS block offset in the slot
+0x0C u16 index bytes/256, u16 total bytes/256
+0x10 u64 TEX0 level 0 (TBP0 = 0, assigned at runtime)
+0x18 u32 level-1 id, u16/u16 sizes, +0x20 u64 TEX0 level 1 (next mip)
```

Reading the slot's bytes after the 0x90 header as individually swizzled textures, at offset 0 or at
id x 256, gives noise: the slot is one GS upload, so textures must be read through a **GS local-memory
emulation** (write the slot as PSMCT32 at a base block, read PSMT4/PSMT8 at TBP with TBW). That and the
exact upload parameters (likely in the 0x90-byte slot header: bytes at +0x0D, +0x14) are the next step.

## Type tags are not code addresses

The "vtable" words at the start of serialised objects (0x0079xxxx-0x007Bxxxx: meshes, shaders, texture
bindings, city instances...) lie **beyond the main executable's loaded image** (which ends at 0x715D3C), and
no other code module on the disc is loaded there (`preploadorder.exe` in ASSETS.DAT is a Windows PE build
tool). They are type tags written by the PC-side packing tool, mapped to the game's own classes by the
loader at runtime. To find a class's code in Ghidra, locate the loader's type registry rather than
cross-referencing the tag values.

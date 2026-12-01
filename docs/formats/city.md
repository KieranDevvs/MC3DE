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
- Batches without a +2 upload (UV-only layouts) carry the ADC flag in **bit 0 of U**, for both V2-16 and
  V4-16 UVs (accepted when the batch starts with an ADC pair, as every strip does). This removed the long
  sliver triangles: Atlanta 123,676 -> 91,818 triangles; triangles > 6x the batch's median vertex spacing
  12,994 -> ~1,000 (mostly genuine long road/wall spans).

## Placed instances (shared buildings, roads, trees)

Besides the `0x79FF88` instances (world-space bounding centre, LOD meshes at `+0x14..+0x24`), most of the city is
**placed instances** of shared definitions:

```
placement (tag 0x7A00B8, 0x60 bytes; 3,608 in Atlanta)
  +0x08 f32 radius   +0x0C u32 index of this placement for its definition
  +0x10 3x3 rotation, rows (row-vector convention)   +0x34 translation
  +0x40 world bounding centre (= local centre * R + T)   +0x50/+0x54 links   +0x5C -> definition
definition: header, then (normally at +0x28) an object tag 0x7A0090:
  +0x04 local bounding centre, +0x10 radius, +0x14.. LOD meshes, +0x48 name ("a_inst_low_60s_03x")
```

231 definitions, 3,601 resolvable placements; mesh vertices are relative to the definition's local centre.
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
- Atlanta: 3,061 texture objects, **3,049 decode** (`mc3de citytex`). A minority of multi-level textures
  are partly scrambled (likely mips sharing one GS upload block); not yet handled.

**Materials** (`CityMaterials.cs`):

- City header `+0x88` = 18 material tables, `+0x8C` -> first table header (tag `0x007A1FB8`:
  `{ tag, ptr entries, u16 count = 1,329, u16 capacity }`). The 18 tables are parallel arrays indexed by
  material ID; each material has entries in only some (variants/partitions, not passes).
- A city mesh's `+0x0C` points at **u16 material IDs** (global, 0..1,328) — unlike cars, no leading word.
- Shader objects are small and **packed back to back** (an earlier reading of "texture pointers at a 12-byte
  stride" was neighbouring 12-byte shaders). Layouts by type tag, Atlanta counts over the 18 tables:

  | Tag | Count | Layout | Meaning |
  |---|---|---|---|
  | `0x007A1EF8` | 1,951 | `{ tag, 0, tex }` | single texture |
  | `0x007A1FC8` | 533 | `{ tag, flags, tex [, rgba f32 x4, tex2] }` | flags `0x2430002` = 12 bytes; `0x3428002` adds a tint |
  | `0x007B2318` | 1,151 | `{ tag, 0x7808010, base, layer, rgba f32 x4 }` | **window**: base alpha (0/255) masks the panes (RGB black); the layer (lit interiors) uses the mesh's **second UV set** (V4-16 `zw`; distinct from `xy` in 643/687 materials), tinted |
  | `0x007B22B8` | 434 | `{ tag, 0x7020011, base, detail, su, sv }` | **detail**: a shared 128x128 PSMT4 alpha-only grain (RGB 0, alpha 0-30) tiled `su x sv` (2-16) over the base UVs, blended `Cd * (1 - As)` |
  | `0x007B21F8` | 18 | `{ tag, 0x14, tex, f32 }` | unknown |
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

## Collision (`<city>_bnd.pck`)

Pck version 9, root fixup `FUN_002C2988`; a Rockstar physics-library layout (instances -> archetypes -> bounds,
bound type byte at `+4` dispatched by `FUN_0046CB28`). Reader: `src/MC3DE.Formats/Physics/CityBounds.cs`;
export: `mc3de collision <archive> atlanta out.glb`.

```
root  +0x00 u32 vertex count, +0x04 polygon count, +0x0C -> level
level +0x00 / +0x04 -> instance, +0x08 -> instance[0x40] array, +0x0C count, +0x10 -> bound collection
instance +0x04 -> archetype; archetype +0x0C -> bound
bound +0x04 u8 type, +0x08 AABB min, +0x14 max, +0x4C vertex count, +0x50 polygon count,
      +0x68 -> f32[3] vertices, +0x6C -> polygons, +0x70 -> per-polygon extra (surface/material? not decoded)
polygon (32 bytes): f32 normal[3], f32 area, u16 vertex[4] (vertex[3] == 0 -> triangle), u16 neighbour[4]
```

Atlanta: type 9 = the whole drivable city (25,395 vertices, 21,617 polygons -> 33,511 triangles); buildings are
hollow walled blocks. Type 10 = a small low mesh (191 vertices, 98 quads; near y = 0..7).
## Render state (alpha test and blending)

Single-texture city shaders only bind their texture (`0x2AFDF0`); the GS state comes from the city draw
setup `FUN_0024ABC0`, which writes the engine's render-state block in scratchpad (`0x70000060..`), turned into
GS registers by `FUN_002AD1D8`:

| State | Value | GS register |
|---|---|---|
| `0x70` alpha test function | 6 | `TEST_1.ATST` = GREATER (ATE = 1, AFAIL = KEEP) |
| `0x74` alpha reference | 0x6E | `TEST_1.AREF` = (v + (v >> 7)) >> 1 = **0x37** (55/128 = 0.43) |
| `0x6C` blend set | 0 | `ALPHA_1` = 0x44: (Cs - Cd) * As + Cd (normal alpha blending) |
| `0x60` cull | 2 / 1 | flipped for mirrored draws (reflections) |
| `0x84` colour mask | 7 | RGB written |

So texels with alpha <= 0.43 are not drawn and the rest blend by alpha. Some road decals have colour (e.g.
yellow) in alpha-0 texels; that colour is never visible on the PS2. Other render-state slots seen:
`0x68`, `0x78`, `0x7C`, `0x88`, `0x8C`, `0x90` (z test/write, AFAIL), `0x80`/`0x98` constant colours,
`0x10C` dirty mask. Layered shaders (window, detail) set their own per-pass state (see the `.shadert` templates).
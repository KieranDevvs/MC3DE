# `*.mesh.pck` — compiled PS2 mesh (car parts)

Player cars are `vp_<car>.dat` in ASSETS.DAT. Each is itself a **`Dave` archive** (opened from memory)
containing `*.mesh.pck` parts: every body panel, bumper, hood, scoop, blower, exhaust and decal variant,
usually at three LODs (`lv0/lv1/lv2`), plus `vp_<car>.pck` / `vp_<car>_o.pck` (car definition, not yet
decoded). 94 packages, **4,135 meshes, 52,803 VU batches, all parse**. Code: `src/MC3DE.Formats/Models/PckMesh.cs`.

Status: **geometry fully decoded** (vertices, materials, strip connectivity). Textures/shader slots
and part assembly come from the car definition `vp_<car>.pck`, not yet decoded.

## File layout

The file is a memory image with absolute pointers. The word at 0x00 is the address that corresponds to
file offset 0x80; rebase every pointer as `ptr - word0 + 0x80`. Unused bytes are `0xCD` (uninitialised
memory in the PC-side build tool).

```
0x00 u32 baseAddress
0x0C u32 bodySize            bytes from 0x80 to the end of the last VIF stream
0x80 mesh header
  +0x08 u16 materialCount
  +0x0A u16 lightSetCount    city meshes; with +0x14, city.md "Light sets"
  +0x0C ptr shaderTable      materialCount x u16 shader index (into the car's shader list), from +0
                             (corrected 2026-12-02: the export read from +4, shifting every car material by two
                             slots; e.g. the 350Z's `neonglow.mesh` table is `02 00 CD CD`: shader 2, `drop_shadow`)
  +0x10 ptr materialList     materialCount x { ptr packets, u16 packetCount, pad }   (8 bytes)
packet                       { ptr vifStream, u16 quadwords, u16 vertexCount, pad }  (16 bytes)
```

## VIF stream (one batch per `MSCAL`)

Batches of up to ~42 vertices, double-buffered in VU1 memory (addresses 0x98 / 0x1C5).

| VIF command | Content |
|---|---|
| `UNPACK V4-32` x2 | header: `[0].x` = position scale (e.g. 2^-13, 2^-15); `[1].x` = vertex count; other lanes unknown (bounds?) |
| `UNPACK V3-16` | positions, signed 16-bit x scale (metres; car origin at its centre) |
| `UNPACK V2-16` | UVs, signed 16-bit / 4096 (wrap/tile freely; low bit always 0) |
| `STROW` + `STMOD 2` + `UNPACK V2-8` | alternative UVs: signed 8-bit deltas accumulated from the row register |
| `UNPACK V4-8` (unsigned) | colour RGB (0x80 = 1.0; the sky's 0xFF = 1.0, city.md "Sky, fog and variants") + a 4-bit per-vertex attribute (values 0-15, **not** alpha, **not** strip flags) |
| `STCYCL CL=1,WL=n` + `STMASK` + masked `UNPACK V4-8` | constant per-batch colour filled from the row register |
| `UNPACK V3-8` | normals, signed 8-bit; **bit 0 of X = strip ADC flag** |
| `ITOP`, `MSCAL 6` | run VU1 microprogram at address 6 |

## How vertices form triangles (solved)

Each batch holds several triangle strips. **The lowest bit of each vertex's 8-bit normal X is the GS ADC
("don't draw") flag**: a vertex with it set does not complete a triangle. Every strip starts with two
ADC vertices; `i == i-2` duplicates turn a strip. Winding alternates by the vertex's index in the **batch**, not
the strip (the mesh programs' back-face cull, vu1.md "Back-face cull"): the triangle ending at an odd batch vertex is
emitted swapped, so a strip starting at an odd vertex keeps the game's front faces (`PckMesh.StripTriangles`; the
350Z's bumper and tail-light strips, R-08).

Found by disassembling the VU1 microprogram (`tools/vu/vudis.py`). The mesh renderers are programs
1, 6-13 and 15-17 (they all read the batch at offsets +2 normals, +0x2C UVs, +0x56 positions,
+0x80 colours); programs 6/7/8/15 share the `MSCAL 6` entry (`b 0x129`). In program 6's vertex loop:

```
lq.xyz   vf20, 2(vi7)        ; raw normal (V3-8, signed ints)
mtir     vi10, vf20x         ; normal.x as an integer
iand     vi10, vi10, vi3     ; vi3 = 1  -> low bit
isub     vi10, vi0, vi10     ; 0 or -1
iand     vi10, vi10, vi6     ; vi6 = 0x8000
mfir.w   vf24, vi10          ; -> W bit 15 of the GIF XYZ = ADC
```

Verified exactly on a known case (three hexagonal valve caps in one batch: ADC on vertices 0, 1, 9, 10,
18, 19) and visually on the Corvette rear bumper (clean, no bridging slivers). Earlier measurements had
ruled out the colour attribute byte and position/UV low bits; normals were the one field not tested.

The colour attribute byte (0-15) is masked with `0xF` and used as an index into a 16-entry table at
VU address 792 (`lq.w vf2, 792(vi7)`), which scales the vertex colour; likely a per-vertex lighting
or reflectivity class.

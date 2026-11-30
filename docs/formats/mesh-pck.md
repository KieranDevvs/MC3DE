# `*.mesh.pck` — compiled PS2 mesh (car parts)

Player cars are `vp_<car>.dat` in ASSETS.DAT. Each is itself a **`Dave` archive** (opened from memory)
containing `*.mesh.pck` parts: every body panel, bumper, hood, scoop, blower, exhaust and decal variant,
usually at three LODs (`lv0/lv1/lv2`), plus `vp_<car>.pck` / `vp_<car>_o.pck` (car definition, not yet
decoded). 94 packages, **4,135 meshes, 52,803 VU batches, all parse**. Code: `src/MC3DE.Formats/Models/PckMesh.cs`.

Status: **vertices fully decoded; triangle connectivity incomplete** (see the last section).

## File layout

The file is a memory image with absolute pointers. The word at 0x00 is the address that corresponds to
file offset 0x80; rebase every pointer as `ptr - word0 + 0x80`. Unused bytes are `0xCD` (uninitialised
memory in the PC-side build tool).

```
0x00 u32 baseAddress
0x0C u32 bodySize            bytes from 0x80 to the end of the last VIF stream
0x80 mesh header
  +0x08 u32 materialCount
  +0x0C ptr shaderTable      u32 0, then materialCount x u16 shader index (into the car's shader list)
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
| `UNPACK V4-8` (unsigned) | colour RGB (0x80 = 1.0) + a 4-bit per-vertex attribute (values 0-15, **not** alpha, **not** strip flags) |
| `STCYCL CL=1,WL=n` + `STMASK` + masked `UNPACK V4-8` | constant per-batch colour filled from the row register |
| `UNPACK V3-8` | normals, signed 8-bit |
| `ITOP`, `MSCAL 6` | run VU1 microprogram at address 6 |

## Open: how vertices form triangles

Each batch reads as a triangle strip (consecutive triples, alternating winding; `i == i-2` duplicates
turn the strip). But a batch holds **several** strips, and treating it as one produces long bridging
slivers (e.g. three separate hexagonal valve caps in one 26-vertex batch with no duplicates between them).

Ruled out, measured over all 24k triangles of the Corvette:
- the colour attribute byte (any bit, on vertices i-2..i+1, or changes in value) — no correlation;
- the low bits of positions or UVs — no correlation;
- backface culling of bridges — removes only ~6% of them.

So the restart rule is in the VU1 microprogram run by `MSCAL 6` (in the executable's `.vutext` / DVP
overlay sections). Next step: write a VU1 microcode disassembler and read that program. The graphics
phase of the port must reimplement these programs anyway.

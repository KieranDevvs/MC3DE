# Text meshes: `model/*.mod` and `model/*.em` (F-24)

The `model/` folder (45 files; `geometry/` is empty on the disc) holds small hand-exported meshes: HUD arrows and
checkpoint icons, chunks, the helicopter, rockets, tracers, spheres, the shared headlight, shields. Both formats are
text, read by the game's token reader.

## `.mod` (39 files; header FUN_001EBF70, packets FUN_001EEC00; parser `MC3DE.Formats.Models.AgeMod`)

```
version: 1.10                  (2.00 also accepted)
verts: n  normals: n  colors: n  tex1s: n  tex2s: n  tangents: n  materials: n  adjuncts: n  primitives: n
matrices: n  [reskins: n]      (reskins read only for version >= 10 in the game's numbering)
v x y z / n x y z / c r g b a / t1 u v / t2 u v          one line each, in that order
mtl name { packets: p  primitives: n  textures: t  illum: emit | diffuse  ambient: r g b  diffuse: r g b
           specular: r g b  texture: i "name"  attributes: k (name bool|int|float|vector value…) }   × materials
packet adjuncts primitives matrices [reskins] {                                  × each material's packets, in order
  adj v n c t1 t2 m           (indices into the lists, -1 = none; m a matrix / byte value)
  [reskin a b weight x y z]   (skinned packets)
  tri i j k | str n i… | stp n i…   (adjunct indices)
  mtx i j …                   (the packet's matrix indices)
}
mtxv n / mtxn n               (trailing counts)
```

- All `mtl` blocks come first, then the packets of each material in material order.
- `tri` is one triangle; `str` and `stp` are both read as triangle strips (the game marks the first two vertices of
  every strip with the GS ADC no-draw bit, 0x8000).
- Colours are 0..1 in the file; the game stores r, g, b × 128 and alpha × 255 halved (PS2 scale).
- The vertex format follows the counts: normals present → lit, more than one colour → per-vertex colours, tex1s /
  tex2s → one or two UV sets (flags 0x12 / 0x42 / 0x100 / 0x200).
- Material attributes recognised by name: `draworder`, `shininess`.
- The material's `ambient` / `diffuse` / `specular` are read and dropped: each material's colour block (VU mem 42 /
  43 at draw, FUN_001EB948) is a fresh FUN_00527960 default, (1, 1, 1, 1) and 0 (hud.md "3D arrow" lighting).

## `.em` (5 files: `bound`, `bikeshadow(_x)`, `carshadow_x`, `ridershadow_x`; parser FUN_0031B4C8)

```
version: 100   verts: n  tris: n  edges: n  optimized: 0|1
v x y z m                    × verts (m: 0 in every file, presumably a matrix index)
tri i j k
e a b c d                    × edges (vertex pair and the two adjacent triangles)
```

Closed edge-connected meshes: the shadow / bound volumes (`carshadow_x`, `bikeshadow_x`, `ridershadow_x`, `bound`),
the edges with their two faces as a shadow-volume extruder needs. Parsed by `MC3DE.Formats.Models.EdgeMesh`.

`ModelLoader.Load("model/x.mod")` turns a `.mod` into a model (one vertex per adjunct, one material group per
`mtl`, textures resolved by name), so `mc3de gltf <ASSETS.DAT> model/heli.mod out.glb` exports it; textures named
after city-resident ones (`l_shared_*` on the helicopter) are not found by name.

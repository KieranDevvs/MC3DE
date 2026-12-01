# Vehicle shadows (R-17)

The cars have **no drop-shadow mesh** of their own: the only flat mesh in a car pack is `neonglow.mesh`, the neon
underglow (7 vertices at y 0). Shadows come from shared files loaded by FUN_00566A70 together with the shadow
texture `vehicle/shared_texture/vp_shadow.tex`:

| File | Content |
|---|---|
| `model/bound.mod` + `model/bound.em` | a generic car hull, 26 vertices / 48 triangles (about 1.7 m × 1.2 m × 3.9 m) |
| `model/carshadow_x.em` | the same hull shape, smaller (about 1.3 m × 1.0 m × 3.0 m) |
| `model/bikeshadow.em`, `model/bikeshadow_x.em` | bike hulls |
| `model/ridershadow_x.em` | the rider |

## `.em` edge meshes

Plain text, parsed at 0x31B4E8 (keywords `version:`, `verts:`, `tris:`, `edges:`, `optimized:`, `v`, `tri`, `e`,
strings at 0x64C63B..0x64C652):

```
version: 100
verts: 26
tris: 48
edges: 57
optimized: 1

v x y z flag          (verts lines; model space, y up, cars face −z; flag 0 in the shipped files)
tri a b c             (tris lines; vertex indices)
e v0 v1 t0 t1         (edges lines; the edge's two vertices and the two triangles sharing it)
```

Loading: FUN_00566A70 keeps `model/bound` and `model/bikeshadow` as edge meshes in DAT_00715D10 / DAT_00715D14
(FUN_0031B060) and the texture `vp_shadow` in DAT_00715D18; FUN_00566B30 releases them. Other models carry their
own hull: the `.mod` reader FUN_002A5420 loads an optional edge mesh (FUN_0031B0D0) into model +0x6C (e.g. the
`*_em.mod` / `*.em` pairs in `model/`: checkpoint flags, arrows, bombs). The code that draws these hulls is not
found yet: no other function reads DAT_00715D10..18 directly, and the only direct calls into the edge-mesh code
(0x31B000..0x31D200) come from the loaders and the parser FUN_0031B4C8 itself, so drawing goes through the
edge-mesh object's virtual functions, reached from the car / model objects.

A closed hull with an edge → triangle adjacency table is the input of a **stencil shadow volume**: the silhouette
edges (one adjacent triangle facing the light, the other away) are extruded away from the light. So the PS2 car
shadow is most likely a shadow volume of this hull, not a projected quad; `shaderlib/drop_shadow.shadert`
(texture modulate, colorwrite rgb) and `vp_shadow.tex` may be the darkening pass. Not yet traced: the light
direction, the extrusion length, how the hull is scaled to each car (both hulls are generic), and the stencil / GS
state of the passes.

Lead: the car draw FUN_002FD818 ends (0x2FF3AC / 0x2FF430, also in POV where the model passes are skipped) with
FUN_001D7888(car +0x308, matrix, priority), which inserts the object into a list sorted by priority at
DAT_006146BC. What that list draws is not traced yet.

# Models — `.type`, `.mesh`, `.skel`

Text formats left over from the PC/Xbox-side asset pipeline (shared by every platform build), found in
ASSETS.DAT under `fx/` (effects, pickups, novelty heads) and `vehicle/va_*` (ambient traffic). All
65 `.type` models and 341 `.mesh` files load. Implemented in `src/MC3DE.Formats/Models/`.

Player cars are **not** in this form; they are the binary `vp_*.dat` packages (see `vehicle-package.md`).

## Syntax

All three use the same token syntax (`AgeText.cs`): whitespace-separated tokens, `{ }` groups,
`"quoted strings"`. Line breaks are not significant.

## `.type` — model definition

```
Version: 103
shadinggroup { shadinggroup { Count 1  Shaders n { <shader>.shadert <k> <arg1> ... <argk>  ... } } }
lodgroup { mesh {
    high <n> <mesh> <bone> ... <switchDistance>
    med  ...   low ...   vlow none <distance>
    center x y z   radius r } }
bound { bound bound.bnd }
skel { skel <name>.skel }          (vehicles)
bonetag { <tag> <boneIndex> ... }  (attachment points: wheels, light glows, shadow)
```

- A mesh material named `#k` uses shader slot `k`.
- Shader arguments are mostly texture names, but can also be `none`, engine placeholders such as
  `__envmap__`, or numeric parameters. Some texture names omit `.tex`.
- Texture lookup: the model's `texture/` folder, then the global `texture/` folder, then any folder
  (e.g. `vehicle/shared_texture/texture`).
- Mesh names in `.type` can differ in case from the archive (`whl0_H.mesh` vs `whl0_h.mesh`).

## `.mesh` — geometry

```
{ Skinned 0  PosSkin 0
  Pos  n { x y z ... }          positions
  Nrm  n { x y z ... }          normals
  Cpv  n { r g b a ... }        vertex colours (0..1; 0.5 = neutral, PS2-style)
  Tex0 n { u v ... }            UVs (no flip needed)
  Tex1 n { ... }                second UV set (unused so far)
  Adj  n { P i N i C0 i T0 i ... }   one entry per vertex: indices into the pools above
  Mtl  n { { Name "#k" Priority p  Prim m { { Type TRISTRIP|TRISTRIP2 Priority p Idx c { ... } } } } }
  Offset 0 }
```

- Primitives are triangle strips over `Adj` vertices. Repeated indices join strips (degenerates).
- `TRISTRIP2` (about a third of primitives) is a strip that starts with the opposite winding (traced
  2026-12-07, GU-69). The type names are the table 0x622FE8 (POINTS, LINES, TRIANGLES, TRISTRIP = 3, TRISTRIP2 = 4,
  QUADS, POLYGON; FUN_0055B9D0). FUN_00558280 converts one into the other without changing the triangles: TRISTRIP
  `[a, b, c, …]` becomes TRISTRIP2 `[a, a, b, c, …]`, and a TRISTRIP2 whose first two indices repeat loses one.
  The strip packer FUN_00558DC0 (strips only; it splits long strips with FUN_00558658, which flips the type when a
  piece takes an odd count) fills each VU batch with a running vertex count and wants type 3 at an even count and
  type 4 at an odd one, converting a strip of the other type with FUN_00558280 when none fits. The VU's back-face
  parity runs from the batch start (vu1.md "Back-face cull"), so a TRISTRIP's first triangle is on the even parity
  and a TRISTRIP2's on the odd one, as `Mesh.cs` expands them.
- No skinned meshes exist on the disc (`Skinned` is always 0); vehicles move parts by bones.

## `.skel` — skeleton

```
Version: 104
NumBones n
bone0 <name> { offset x y z  euler x y z  transX transY transZ rotX rotY rotZ scaleX scaleY scaleZ
    bone1 <child> { ... } }
```

Model space = the chain of parent offsets (rotations are all zero in sampled files; assumed radians,
X then Y then Z). Wheels sit on bones 4-7 at their axle positions.

## Tools

- `mc3de models game/ASSETS.DAT out/models [--lod high|med|low|vlow]` exports OBJ + MTL + PNG.
- Viewer **Models** tab: orbit view, LOD switch, untextured toggle. `MC3DE.Viewer --model <path.type>`
  opens straight onto a model.

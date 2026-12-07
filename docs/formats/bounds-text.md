# Text bounds (`.bnd`)

46 files, version 1.10: the traffic vehicles' `vehicle/va_*/bound/bound.bnd` (boxes), the 18-wheelers'
`compositebound.bnd` (three boxes each), `fx/agro_chunk*/bound/bound.bnd` (geometry) and
`tune/rider/rider_ragdoll.bnd` (a composite of 12 capsules). Parsed by `mc3_assets::bnd`; every file on the disc
reads (data test `every_bnd_parses`).

The game's readers switch on `type:` with one keyword table per type (strings at 0x667930..0x667AB0):

| Type | Keywords | Notes |
|---|---|---|
| `box` | `size`, `centroid`, `cg`, `materials` | FUN_0046D8A0 → FUN_0046DB00: the 8 corners are centroid + (±0.5, ±0.5, ±0.5) × size, in the order +++, −++, −−+, +−+, ++−, −+−, −−−, +−− (table 0x6D9138) |
| `hotdog` | `length`, `radius`, `centroid`, `cg`, `materials` | a capsule |
| `geometry` | `verts`, `centroid`, `cg`, `materials`, `edges`, `polys`, `readedgenormals`, `v`, `vertexmaterial`, `vertedgematerial`, `edge`, `quad`, `tri` | FUN_00479BD0: `tri a b c m e0 e1 e2`, `quad a b c d m e0 e1 e2 e3` (vertex indices, material, one edge value per side); any other polygon keyword is fatal. The object is the type-3 polygon bound (GEOMETRY → FUN_00478790, vtable 0x633010), collided polygon by polygon |
| `composite` | `numBounds`, `centroid`, `cg`, `materials`, `bound`, `name`, `matrix`, `position` | each `bound: n` is followed by a full nested bound and its `matrix:` (three rotation rows and a position row) |

Materials are `materials: n` followed by n blocks `type: BASE` / `mtl <name> { elasticity: … friction: … }` (the
physicslib surface syntax); geometry files list the blocks after the vertices.

## Physics archetypes (`.phys`)

36 files, version 100 (`tune/phys/<vehicle>_bound.phys` for the traffic vehicles, `ped.phys`, `ped_ragdoll.phys`,
`tune/rider/*.phys`). Parsed by `mc3_assets::phys`; every file on the disc reads. Keyword table 0x66D4C0..0x66D5A0:
- FUN_004D8B20: `version:`, `type:` (`PHYS` or `DAMP`), `boundsource:` (`file <name>` or `local { … }`),
  `TypeFlags:` +0x10, `IncludeFlags:` +0x14, `PropertyFlags:` +0x18 (u16).
- FUN_004D9020: `mass:` +0x1C, else `density:` (mass = bound volume (vt+0x5C) × density × 1000), else the volume ×
  DAT_00619EE0 × 1000; +0x20 = 1 / mass. `angInertia:` +0x24, else `inertiaBox:` (mass / 12 · (y² + z², x² + z²,
  x² + y²)), else the bound's inertia (vt+0x60) × `inertiaScale:`. `gravityFactor:` +0x3C.
- FUN_004D95B8 (type `DAMP`): `damping { linearC linearV linearV2 angularC angularV angularV2 }`, vec3s at
  +0x40 / +0x4C / +0x58 / +0x64 / +0x70 / +0x7C with present flags +0x88..+0x8D.

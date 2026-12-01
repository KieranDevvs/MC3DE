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
| `geometry` | `verts`, `centroid`, `cg`, `materials`, `edges`, `polys`, `readedgenormals`, `v`, `vertexmaterial`, `vertedgematerial`, `edge`, `quad`, `tri` | FUN_00479BD0: `tri a b c m e0 e1 e2`, `quad a b c d m e0 e1 e2 e3` (vertex indices, material, one edge value per side); any other polygon keyword is fatal |
| `composite` | `numBounds`, `centroid`, `cg`, `materials`, `bound`, `name`, `matrix`, `position` | each `bound: n` is followed by a full nested bound and its `matrix:` (three rotation rows and a position row) |

Materials are `materials: n` followed by n blocks `type: BASE` / `mtl <name> { elasticity: … friction: … }` (the
physicslib surface syntax); geometry files list the blocks after the vertices.

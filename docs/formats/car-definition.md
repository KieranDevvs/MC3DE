# Cars — definitions, garage files and streamed parts

How a player car is put together on disc. Code: `CarDefinition.cs`, `ModelLoader.LoadCar`,
`mc3de car <archive> <vp_x.dat | path.pck>`.

## Files per car

| File | Where | Content |
|---|---|---|
| `vp_<car>.dat` | ASSETS.DAT root | `Dave` archive: the race-time car |
| &nbsp;&nbsp;`vp_<car>.pck` | inside it | car definition: serialised object graph incl. embedded body meshes |
| &nbsp;&nbsp;`vp_<car>_o.pck` | inside it | same layout, smaller (likely the opponent/AI variant) |
| &nbsp;&nbsp;`*.mesh.pck` | inside it | customisation parts (bumpers, hoods, scoops, exhausts...), see `mesh-pck.md` |
| `vp_<car>_g.pck` | `resources/vehicle/vp_<car>/` | **garage** version: ~130 embedded meshes incl. engine bay and every hood/body variant |

Shared vehicle resources in `resources/vehicle/` are `pf05` streamed packs: `rim.ppf`, `tire.ppf`,
`brake.ppf`, `exhaust.ppf`, `shared_tex.ppf`, `rider.ppf`, `decal.ppf`/`decal_g.ppf` (+ resident
`decal.pck`/`decal_g.pck`). Wheels come from these, not from the car package.

## Car definition (`vp_<car>.pck`)

A memory image (word 0 = address of file offset 0x80) holding **serialised C++ objects**. Each object
starts with its **vtable address** in the game (0x007xxxxx), which identifies its type; 95 types occur in
the Corvette. Known so far:

| Vtable | Count (Corvette) | Meaning |
|---|---|---|
| `0x007A0F98` | 11 | compiled mesh header (same layout as `*.mesh.pck` at 0x80) |
| `0x007A1260` | 49 | shader texture binding `{vtable, u8 2, u16 1, ptr name, ptr texture}` (also what the named node records point at; not a transform) |
| others | | bounding box (0x413C0), physics/tuning (0x49850: 1550 = mass in kg, 4.58 = length m), ... |

- Header at 0x80: flag, 0x2C, pointer to the car object (0xD0, which names the car), then pointers into
  the file's tail (tuning, physics and other objects).
- Root +0xC points at a box object: min (vec3) at +0x08, max at +0x14, centre at +0x20. FUN_0051B618 places a car
  shifted along its rotated local z by max.z / 2 − centre.z (350Z 1.004 m; `CarDefinition.ReadSpawnShift`).
- **Car record** (~0x3B00): variant names (`default`, `blower2`, ...), then three **LOD descriptor
  pointers** followed by switch distances ending in 9999.0 (`CarDefinition.FindLodDescriptors`; found at
  ~0x3B80 in every car sampled). Embedded meshes before the 2nd descriptor are LOD 0.
- **The car record is a compiled `lodgroup`** (the `.type` text loader FUN_002A7B50 / FUN_002A7978 fills the same
  layout, models.md):
  - L+0x00..0x0C: mesh pointers for `high`, `med`, `low`, `vlow` (0 = `none`).
  - L+0x10..0x1C: their switch distances.
  - L+0x30: centre (vec3); L+0x3C: radius.
  - The 350Z's record (tag 0x007A9420 at file 0x3B70, L = +0x10) has three meshes, no `vlow`, distances
    20 / 40 / 20 / 9999, centre (0, 0, −0.058) and radius 3.0.
- **LOD selection** (`.type` vtable 0x626C54, method FUN_002A6018):
  - The centre is transformed by the object matrix. FUN_00531710 tests the sphere against the view frustum (the
    near/far planes at +0x13C / +0x140 and the four side planes of the view object) and returns the view depth
    d = −z (view matrix 0x70000650).
  - Not visible → level 3. Otherwise d' = d − radius; the level is 0, raised while it is below 3 and d' >
    dist[level] (dist[0], then dist[1], dist[2]). dist[3] (9999) is never read.
  - So for the 350Z: high to 20 m, med to 40 m, then level 3 (`vlow`, no mesh), because dist[2] (20) < 40.
  - Draw (generic `.type` vtable 0x626C60 +0x24, FUN_002A6468 → FUN_002A80B8 → FUN_002A7DC0):
    - If the requested level's mesh is null, it draws nothing (−1). So a `vlow none` level 3 hides the model.
    - If the mesh is there but not ready (vt+0x14), it uses the nearest ready level: first higher detail, then
      lower.
  - The on-demand subclass (vtable 0x62E4C0, constructors FUN_003B1740 / FUN_003B1768; select still
    FUN_002A6018 at +0x2C) overrides the draw with FUN_003B1F20. It first raises the level while that mesh
    reports no data (vt+0x18(0) == 0) and the level is below 3, then draws as above.
  - Survey of all 94 `vp_*.pck` records:
    - No car has a `vlow` mesh.
    - The distances vary wildly: 0.92 m (Saleen S7), 1.75 / 7.0 / 1.75 (Cadillac Sixteen), 400 / 800 / 400 (H2),
      and 9999 everywhere (Gallardo, SL500).
    - The usual pattern is a / 2a / a.
    - Taken literally with FUN_002A6018, several cars would never draw their high mesh. So the car path does
      not use these raw distances this way.
  - **The car path** (resolved 2026-12-02): the car draw FUN_002FD818 rewrites the lodgroup's distances every frame
    from the vehicle model object (root +0x88) +0x3878 (`CarDefinition.ReadLodDistances`; 30, 50, 100, 110 for all 94
    cars), so the raw record distances above are never used: dist[0] = D0 · f and dist[i] = Di · f · k for i = 1..3,
    with f = 1, or 0.4 / s when the current viewport's horizontal frustum slope s (DAT_0070E50C +0x144 =
    tan(vertical FOV / 2) · aspect, set with +0x148 = tan(vertical FOV / 2) by FUN_005311F0) is below 0.4, and
    k = 2·(1 − |v · z|) + 1
    (v the unit vector from the car (+0xC4) to the camera position 0x70000054, z the car's +Z row +0xB8): 1 seen
    end-on, up to 3 seen side-on. The model draws (vt+0x20 → FUN_003B1D88 → FUN_002A7EF8) pick the level with
    FUN_002A7DC0 as above, so with d' = view depth − radius: high to 30 m, med to 50·k m, low to 100·k m, then
    level 3 (no `vlow` mesh) hides the car. The shadow pass (FUN_003035D0) draws level 0. Ported: the car export
    writes every level's meshes (descriptors 1 and 2 posed on their bones; `extras.mc3.lod` per part, wheels
    untagged) and the rule (`extras.mc3.lodRule`: D0..D3, centre, radius), and the engine draws only the picked
    level's parts each frame (`vehicle::lod_level`).
- **Nodes**: ~107 records of 0x18 bytes `{ ptr name, u32 index, u32 0, ptr data, char name[8] }`; the name pointer
  points at the record's own +0x10 when the name fits in 8 bytes, longer names live elsewhere (so a few records
  are followed by their name). In the 350Z: `arm_l0..r1` (indices 3-6), `axle_l0` 8, `whl_l0` 9, `axle_r0` 10,
  `whl_r0` 11, `axle_l1` 12, `whl_l1` 13, `axle_r1` 14, `whl_r1` 15, `drop_shadow` 16, `trunk0` 17,
  `glow_thirdbrakelight` 18, kit slots `spoiler0..19` (20-39), `hood0..`. The data pointer leads to a vtable
  0x007A1260 object (a texture binding), so the bone rest transforms are elsewhere (F-15 open).
- **Skeleton** (traced 2026-12-02; `CarDefinition.ReadSkeleton`): the compiled type record's +0x68 (lodgroup L + 0x58)
  points at `{ u16 bones, u16, u16, u16, ptr bones }` (350Z: 250 bones at file 0x1521D0); the model setup FUN_0021F98C
  loads the car's on-demand `.type` (FUN_003B1768 / FUN_003B18F0, the `vehicle/%s` asset path) into M +0x2A4 and builds
  the pose M +0x2A8 (FUN_0058E470(count)), initialised by FUN_0058E740 from these bones. Bone (0x44 bytes): +0x00 vec3
  the sum of the offsets down the chain (rotations not applied; true for all bones of every car), +0x0C → name,
  +0x14 / +0x18 bone pointers (they look like child / sibling links; not read by the code traced), +0x1C → parent (0 for the root), +0x20 vec3 offset from the parent, +0x2C vec3
  Euler rotation (radians), +0x38 u16 index, +0x40 → per-bone data on some bones (wheels, hood). The pose's local
  matrix is FUN_00240040(+0x2C) with translation +0x20; FUN_00240040 gives rows (cy·cz, cy·sz, −sy),
  (sx·sy·cz − cx·sz, sx·sy·sz + cx·cz, sx·cy), (cx·sy·cz + sx·sz, cx·sy·sz − sx·cz, cx·cy) (cosines from FUN_0041C688's
  first output). 350Z bones: `vroot` 0, `Suspension` 1, `Arm_Front_L/R`, `Arm_Rear_L/R` 2-5 (rotated ±π/2 about y),
  `wheels` 6, `axl_0` 7 / `whl_0` 8 … `axl_3` 13 / `whl_3` 14, `neon` 15 (at the origin), `trunkbone` 16, `thirdbrake`
  17, `splr_bone` 18 and the kit parts. The named node records above (`drop_shadow` 16, `whl_l0` 9, `axle_l0` 8,
  `trunk0` 17, `glow_thirdbrakelight` 18, …) are bone tags with index = bone + 1: so `drop_shadow` is bone `neon`,
  whose mesh is `neonglow.mesh` (the drop-shadow quad, shadows.md). Mesh names carry their bone path
  (`vroot_trunkbone_trunk_lod_trunk_h.mesh`, `vroot_Suspension_Arm_Front_L_Front_L.mesh`).
- **Mesh → bone.** A LOD descriptor (tag 0x7A0EF0) is `{ u16 2, u16 meshes, tag, ptr mesh headers, ptr names, ptr bone
  indices }`, one u32 bone per mesh (`CarDefinition.MeshBones`; 350Z LOD 0: 118 meshes, the arms on bones 2-5,
  `neonglow.mesh` on 15, the trunk on 16, the stock spoiler on 19; the M / L shells on 0). Bone-bound meshes are
  modelled in their bone's space; the export now places them with the rest pose (`CarDefinition.RestPose`: local =
  FUN_00240040(rotation) with the offset as translation, composed as local · parent), which puts the 350Z's arms
  between the car's centre and each wheel and its rear hatch (glass, wiper, badges) in place. An entry whose mesh
  pointer is null is a package part loaded from its own `.mesh.pck` (bound by name): the list goes on after it. Until
  2026-12-14 `MeshBones` / `MeshNames` stopped at the first null entry, so a LOD 0 list with package parts before
  its trunk (the Lancer: 21 spoilers, then the trunk at entries 26..28 on bone 16; the IS300 likewise) left the
  trunk unbound, below the body's floor, and hidden as a "suspension part": the trunk lid drew as a black hole.
- **Wheel mounts**: four 0x1C-byte records `{ u32, u32, u32, f32 x, y, z, u32 }` in wheel order front-left,
  front-right, rear-left, rear-right (350Z at 0x57D4: (7, 8, 2, −0.766, 0.324, −1.315, 1), (9, 10, 3, …, 2),
  (11, 12, 4, …, 3), (13, 14, 5, …, 1)); cars with `axle0..3` names carry a name pointer after the position. These
  are what `FindWheelPositions` / `FindWheelBlock` read and what the wheel setup copies into wheel +0xF0 (vehicle-
  setup.md §2). The three leading integers match skeleton bones: the axle bone, the wheel bone and the suspension
  arm (350Z: `axl_0` 7, `whl_0` 8, `Arm_Front_L` 2, … `axl_3` 13, `whl_3` 14, `Arm_Rear_R` 5; the node records'
  indices are bone + 1); no reader of them is traced, nor of the last integer.
- LOD 0 of the Corvette: body (19 materials, car space), glass (2 meshes), a small 2-material piece,
  the drop-shadow quad (flat), and bone-local pieces (pop-up headlights x2, rear axle) that need the
  skeleton to place.
- The 0x6000-0x15000 region is 16-bit tables (likely collision/damage data), not textures.
- No texture names or GS upload packets: shaders take textures as runtime parameters (`texture %0`).

## Streamed `pf05` slots hold geometry too

`tire.ppf` contains 844 VIF mesh batches, `shared_tex.ppf` 85, `brake.ppf` 54. A slot is a 0x90-byte
header, then data (texture block and/or VIF batches at the tail). **Nothing inside a slot points at its
batches**, so the mesh headers must live in a resident `.pck` whose packet pointers are fixed up into the
slot when it streams in (the executable lists the extensions `pck ppf ppmap ptags` together).

## Shaders and materials

- A material's shader index selects an entry in the **shader table**: a header object (vtable `0x007A1138`:
  `{ vtable, ptr entries, u16 count, u16 capacity }`) pointing at an array of shader pointers
  (26 for the Corvette). `CarDefinition.ReadShaderTable`.
- Each **shader instance** has its own vtable per template and a pointer to the template name
  (`carpaint.shadert`, `chrome.shadert`, `car_window.shadert`, `rubber.shadert`, `emissive_taillight.shadert`,
  `licenseplate.shadert`, ...) at **+0x28**. A few entries point at container objects (multi-pass
  combinations); the first shader instance after the container gives their template.
- **Texture bindings** are separate objects (vtable `0x007A1260`), one per texture parameter: named
  textures (`vp_shadow`, `fx_carbon_fiber`, `exh_01`, `vp_<car>_trim`) or runtime slots filled by the game
  (`__envmap__`, `__decal__`, `__logo__`, `__metalflake__`, `__licenseplate__`, `__specular__`).
- A shader instance's **+0x10** points at its binding array; its leading entries are texture bindings
  `{ vtable 0x007A1260, u8 2, u16 1, ptr name, ptr texture }` (tag shifted by the pack's tag set).
  `CarDefinition.ReadShaderTableFull` reads each shader's first named texture. The texture pointer is either a
  runtime address (0x016Dxxxx: the shared car textures, `vehicle/shared_texture/texture/<name>.tex` on the disc —
  taillight `tl1elgte_NN`, `grill_NN`, `fog_light_NN`, `suspension_00`, `fx_carbon_fiber`, `vp_shadow`; the export
  binds these) or one of the car pack's own **texture objects** (tag 0x007A14A0, the city texture class 0x007A2320
  in the car tag set): `vp_<car>_trim` (a 256 × 256 PSMT8 atlas of badges, lamps, grilles and the engine bay; 128 × 128
  in the `_o` pack), `window` and `noalpha` (8 × 8 PSMT4). Layout as the city texture objects (TEX0 +0x10, level
  slots `{ pointer, offset, handle }` at +0x48, level count +0x86) with the **name pointer at +0x78**; the handles
  are 0, so the image fixup FUN_002BA7E0 keeps the pointers and the texels lie in the pack after the 0x90-byte
  header the slot points at (indices swizzled as PSMCT32, CLUT after them). The binding fixup FUN_002B6DC0 asks the
  texture library for the name first (FUN_002B66F0), which only knows the shared car textures, so these resolve to
  the pack's own. `CarDefinition.ReadPackTextures`; `mc3de car <archive> <vp>.dat --textures <dir>` exports them.
  The car loader binds the trim atlas; `window` (white, alpha 255) and `noalpha` (white, alpha 0) are flat masks.
  `colored_glass` instances (class 0x0E) tint `window` with their own colour, floats at +0x50..+0x5C written as
  `basecolor` by FUN_003B73B8 (`CarDefinition.ReadGlassColours`; the 350Z's taillight lens is translucent red);
  `car_window` (class 0x0D) takes `basecolor` from the registry's `tintR..A` (0.25, 0.285, 0.25, 0.5) over the
  library's `none` texture, which FUN_002B7038 builds as an opaque white 8 × 8 PSMT4 image (all 16 palette entries
  (255, 255, 255, 0x80); `nonresident` is black). Registry values: nodes `{ next, ptr name, f32 value }`
  (`CarDefinition.ReadRegistryValue`). Each shader instance's first-pass state list is at +8 (bytes `id value … FF`,
  4-byte values when `id & 0xC0`; state 8 = `basecolor` with the template arguments substituted, alpha halved;
  `CarDefinition.ReadShaderStates`). `none` makes the library
  return its texture DAT_0070E5FC (GU-12).
- Player cars are mostly **colour-driven**: `carpaint` takes the paint colour and metal-flake/decal/env maps
  at runtime; the executable has colour parameters such as `trim_color_r/g/b/a`. The viewer colours each
  material by template (`CarDefinition.PreviewColour`, default red paint).

## Wheels

- Wheel centres: named `axleN` records (position = 3 floats 12 bytes before the record's name pointer), or
  the four-triplet wheel block (stride 28). Found for all 79 four-wheel cars; bikes have two wheels.
- Tyres and rims are **shared, normalised meshes** in `tire.ppf` / `rim.ppf` slots (tyres: radius 0.5,
  width ~0.5), chosen and sized per car by the stock customisation config
  `tune/vehicle/customdata/<car>.carcfg` (text `CarCfg { Key value }`; `<car>_<n>` / `_dub` are presets;
  suffix 0 = front axle, 1 = rear):

  | Key | Meaning |
  |---|---|
  | `RimSize0/1` | rim size 12-28 (`rim_12`..`rim_28`; diameter (RimSize + 3) · 0.0254 m, DAT_00669A10) |
  | `TireMdlIdx` | tyre model 0-10 (`bfghrch_blk/wo/rl/wl/ww/ws`, `falken_blk`, `nitto_blk`, `pirelli_blk/wo/ws`) |
  | `TireProfile0/1` | sidewall 0-7; `tire.ppf` slot = `TireMdlIdx * 8 + TireProfile` (inner/outer radius 0.42 .. 0.83) |
  | `TireWidth0/1` | width index 0-8 → 0.195 + 0.02n m (DAT_00619A18 via FUN_004AFAB0; UI names `tw_195`..`tw_355` at 0x669BD8, "195 mm Tire Width"...; 350Z 1/2 = 215/235 mm) |
  | `RimMdlIdx` | rim model = index among the **non-empty** `rim.ppf` slots (e.g. 136 -> slot 143) |

  The car parts draw (FUN_00304278) draws, per wheel, the tyre (model +0xC4 / +0xC8) with the wheel matrix
  (scaled (2·width, diameter, diameter), see "Tyre size"), the rim (model +0xCC) with the same matrix after its two
  radial rows are multiplied by the profile's rim-to-tyre ratio (FUN_002CA708 → DAT_00669840; 0x3046EC left,
  0x30591C right), and the brake (+0xD0) scaled by min(rim inches, cap) × 0.0254. The rim meshes are normalised like
  the tyres (radius 0.5, width 0.5, centred), so the rim shares the tyre's centre and width and its diameter is
  diameter × ratio = (`RimSize` + 3) × 0.0254 (DAT_00669A10). The export does this for cars. On bikes (+0xE4 set) the same draw multiplies the joint's x row by 0.89 × 4v for tyre
  and rim (v = +0x24 of the object at record +0x40 of model +0xDC → +8, by the wheel's bone index; model = pack root
  +0x08) and the rim's radial rows by 0.85 (chopper, class 5) or 0.7, constants the car setup stores at vehicle
  +0x11D0..+0x11D8 (0x2C59E8).
- **Wheel bones** (traced 2026-12-14, R-19; `mc3::wheel_pose`). The model setup FUN_0021F988 builds wheel records
  (0x1C bytes: +0x00 the spin record index, +0x04 the axle bone, +0x08 the wheel bone, the bone of the `whl_l%d` /
  `whl_r%d` tag) and the render model lists them at M+0x3824 (the left wheels, front first) and M+0x3844 (the
  right ones); M+0x3810 / +0x3814 hold all of
  them and the count. Each frame the car update FUN_002FC880 runs FUN_002F8580, which for every record takes the
  car simulation's wheel (left: car-sim +0xD8 front / +0xDC rear, right: +0xE0 / +0xE4) and writes the pose
  (render object +0xD0, locals at +4, 0x40 each):
  - **Axle bone** = the wheel frame +0x10..+0x3C (vehicle-setup.md §3 placement, then vehicle-physics.md step 9's
    offsets) × the inverse of the car's matrix +0xA0, so in car space; for a front wheel its z row is first lerped
    towards the body's z row by geometry +0x2C (render object +0x314, the pack's `Geometry` G2C, 0.2 on the 350Z),
    so a steered wheel is drawn turned less; the rows are then scaled by (2 · tyre width, diameter, diameter)
    (render object +0x1E4.. front / +0x1F0.. rear, from vehicle +0x12D4 / +0x12D8, +0x12CC / +0x12D0); with the
    wheel-arch top f = geometry +0x0C (front) / +0x10 (rear) positive, d = f − FUN_00268418(wheel) − radius +0x10C,
    and d < 0 moves the position d along the frame's row 1; the position moves along the normalised row 0 by the
    tyre offset o (vehicle +0x12DC / +0x12E0: FUN_00301398 = geometry +0x1C / +0x20 − width / 2 when that half
    width is non-zero and below width / 2, else 0; the carcfg's `TireOffset` value the setup passes in $f13 is never
    read): left −o, right +o, so a tyre wider than the arch is pulled in; last the matrix turns about its own z
    (FUN_0023F3F0, on the already scaled rows) by c = `Camber0` (front, vehicle +0x12EC) or, when the rear tune's
    CamberLimit is not −1, `Camber1` (+0x12F0), in degrees × 0.01745, plus the wheel's +0x164, and by −c on the
    right. Negative cambers (the shipped −2.5 / −1) lean both tops inward.
  - **Wheel bone** = the identity turned about x by the spin angle +0x13C (FUN_0023F0C0), and on the right then
    about y by π (FUN_0023F2D0); its world is the axle's × it.
  - (Bikes, model +0xE4 set: the scale goes on the wheel bone instead and the arch push is two-sided; V-09.)
  - **Spinners** (ported 2026-12-14, `mc3::car_bones::Spinner`): the record's spin entry (render object +0x134 +
    0x10 · index: +0x00 rate, +0x04 angle, +0x0C target) gets target = wheel spin +0x188 · dt · 0.9, negated on the
    right; then for every record of M+0x3810 the rate moves towards a target above 0.001 in magnitude by dt · 0.05
    (only while short of it), decays by rate · 0.1 · dt, is clamped to ±3π · dt, and the angle adds it, less its
    truncated turns (angle − (int)(angle / 2π) · 2π). Flag +0x16B (set by the configuration apply FUN_002C6678,
    0x2C681C, when it sets the rims on a car with a render object; cleared by the constructor and FUN_002F94C8) sets
    the rates to −1.5π · dt on the left and +1.5π · dt on the right once, after the step (0x2F93A8). The race set-ups
    (FUN_0050B920, FUN_00416250, FUN_0050B708) apply the configuration a second time with everything on (a2 = 1) once
    the render object exists, so each car gets one kick at its first update. The parts draw FUN_00304278 hands the rim's
    lodgroup draw two consecutive matrices: the wheel bone's (rim-scaled) and the axle bone turned about x by the
    spinner angle (FUN_0023F1A0; on the right after turning about y by π, FUN_0023F2D0), its rows 1 and 2 × the same
    profile ratio. The lodgroup draw FUN_002A7EF8 loads each sub-mesh's matrix by its mesh header's byte +6 (× 0x30,
    FUN_002ADAF8): rim sub-meshes with byte +6 = 1 are the spinner insert. In `rim.ppf` the lodgroup is the slot's tag
    0x7AA728 object (+0x10.. the high / medium / low mesh lists { u16 0, u16 count, tag 0x7A2228, ptr headers }); eight
    rims have a matrix-1 sub-mesh on every level (slots 25, 26, 27, 28, 30, 31, 33, 37). The export writes a rim's
    level-0 matrix-0 sub-meshes as the rim and its matrix-1 ones as `rim.ppf#N@spinner` (placed like the rim); the
    engine draws the latter with the axle × the spinner turn. FUN_002F78A0 takes |target| of the left rear record
    (M+0x3828) and writes it at the short index M+0xC2 of the model's +0x2C array; M+0xC2 is −1 on every car and set
    only on the bikes and choppers (V-09).

  The parts draw FUN_00304278 reads the posed world matrices (render object +0xD0 → +8, 0x30 each): the tyre and
  the rim on the wheel bone (the rim's two radial rows × the profile ratio), the brake caliper on a copy of the axle
  bone with rows 1 and 2 normalised then × min(rim inches, cap) × 0.0254 (row 0 keeps the 2 · width scale, and is negated on the
  right at 0x305994: the caliper is mirrored, the tyre and rim are only turned). The export places the wheel parts the
  same way at the rest pose (mount, unturned); the engine moves them by posed × rest⁻¹
  (`Car::instance_transforms_with`). Render +0xA0 is the body matrix FUN_002DA1C0 copies just before FUN_002FC880.

- **Brake discs and calipers** (GU-169; traced and ported 2026-12-20). A `brake.ppf` model 0..3 is a car's caliper
  (`brake_caliper`) and its disc (`brake_rotor`, one quad facing −x); the right wheels draw it mirrored, rim matrix ×
  diag(1, 1, −1), and still show its outer face (GU-200, below); 4..17 are the bikes' discs (`bike_brake_rotor` for the ring,
  `bike_brake_rotor_no_glow` for the carrier; the D-Lux's also has two `chrome` parts). Every mesh of the slot is drawn.
  - `brake_caliper` (class 0x13, vtable 0x62F5D0, draw FUN_003B94E8): `basecolor` = `caliperR..A` (FUN_002F7A98 from car
    +0x1350), mem 53 = (0.8, 1, 1, 1). Pass 1 the lit texture, opaque; pass 2 adds `fx_rider_vinyl_dot` at
    3 · (0.8 · clip.xy + n_c.xy) + 0.5 by the texture's alpha, unlit.
  - The discs: pass 1 writes the texture's alpha, pass 2 lays `__specular__` by it through program 6 at
    0.5 · (0.8 · clip.xy + n_c.xy) + 0.5, rig-lit, `modulate2x`. `_no_glow` (vtable 0x62EC88, draw FUN_003BA408) takes
    its instance's own colour and ambient lift (+0x50..+0x5C, constructor FUN_003BA2F0; defaults 1, 1, 1, 0.2; 0.25 each
    on the 999R). `CarDefinition.RotorColour`. `brake_rotor` (class 0x14, vtable 0x62F578, draw FUN_003B9848) and `bike_brake_rotor`
    (vtable 0x62ECE0, draw FUN_003B9E40) take t = `brakeTemp`: lift t², `basecolor` from white to (1, 0.6, 0.5) at 0.5,
    then to (1, 0.8, 0.6) on a car and (1, 1, 0.4) on a bike. The bike's has a third pass: the texture itself, lit the
    same, over the chrome by its alpha · t.
  - The bike classes are built by the rims' constructor FUN_003BD2B8, so their image also blurs with the spin (`_b1` /
    `_b2` past π / 8 and π / 2; vu1.md "Rim level and spin blur"), always on level 0.
  - `brakeTemp` is render object +0x158 (FUN_002F82D8, once an update; FUN_002F7830 hands it over): with the brake (car
    +0x74) above 0.001 and k = clamp(speed · 2.237 / 60, 0, 1) above 0.1 it grows by 0.01 · brake · k (+0x15C), 1 past
    0.99; otherwise it falls by 0.003 (+0x160), 0 below 0.01 (both rates set at 0x2F6570). The port runs them per 40 ms, the PAL race frame
    (PC choice, as the rims' blur). `vehicle::brake_temp`, `BrakeShader::glow`, `Renderer::set_brake_temp`.
  - **The right wheels' discs** (GU-200, PCSX2 2026-12-22). `brake_rotor`'s pass 1 is `cull back` and its quad's winding reverses
    in the mirrored matrix, yet the disc shows on both sides. Live, the vector unit gets the same state word 0xCA for the plain
    and the mirrored disc; cull 0 changes no pixel on either side and cull 1 removes both. What makes up for the mirroring is
    not found (not in the draw FUN_002A7EF8 / FUN_002A98C8, the state flush FUN_002AD1D8 or the cull walk at 0x4E5). The engine
    draws the mirrored brakes, disc and caliper, from a copy wound the other way (`Scene::wind_mirrored_brakes`).
  - The rims' back plate (`wheel_inner`, 147 entries) binds `none` with `basecolor` (0, 0, 0): a black disc behind the
    spokes. Exports before 2026-12-20 laid the rim's atlas on it.

- **Other bone writers** (traced and ported 2026-12-14, R-19; `mc3::car_bones`). The pose object (FUN_0058E470,
  vtable 0x635938: +4 locals 0x40 each, +8 worlds 0x30 each, +0xC the root matrix, +0x10 the parent table) is rebuilt
  by vt+0x10 / vt+0x14 (FUN_0058E8E8 / FUN_0058EA28): world[0] = local[0] · root, world[i] = local[i] · world[parent],
  with the root the car matrix render +0xA0 (FUN_002FC880 stores it at +0xC first), so the worlds are in world space.
  The car update FUN_002FC880 writes, in order: the wheels (above); the exhaust tips FUN_002FC288; the pop-ups
  FUN_002FBA60; the aero FUN_002FBBB0; the blower kit FUN_002FA328; the trunk FUN_002FA600; then the effect call
  FUN_002F8280 → FUN_002ED6C8 (the exhaust outlets read the worlds, still the previous frame's); then the rebuild and
  FUN_002FC628. M is the vehicle model object (pack root +0x08); the car object is render +0x304.
  - **Exhaust tips** FUN_002FC288, only without the side exhaust (car +0x11EC `UseSideExhaust` 0): for k = 0, 1 the
    bone M+0x2E94 + 8 · `RearBumperIdx` (+0x118C) + 4k; f = the mean of the zone dents FUN_002C7730(car, 6 / 7 / 8);
    P = M+0xE8 + 0x18 · bumper + 0xC · k (the bone's rest offset); A / B = the bone data's +0x18 / +0x24 (M+0xDC →
    +8, 0x44 per bone, +0x40 → object; without one the statics 0x708258 / 0x708268, which the static initialiser at 0x58DA38 zeroes); per
    component the target is A when |P − B| < |P − A|, else B (the farther corner), and the local position = P +
    (target − P) · f. So a dented rear pushes the tips to their bound's far side.
  - **Pop-up headlights** FUN_002FBA60: target = M+0x3640 while the lights flag render +0x1C0 is set (the constructor
    sets it; only the garage writes it: 0 each update in state +0x734 = 0 at 0x338498,
    1 when the drive-out starts, FUN_00332090), else 0; with the angle +0x198 more than 0.03 from it
    the rate +0x1A8 += (sign · 1.5 − rate) · 0.5, else += (0 − rate) · 0.5; angle += rate · dt; each of the four
    bones M+0x2DD4 (−1 none) has its local turned about x by rate · dt (FUN_0023F1A0), so it sits at rest · Rx(angle).
    M+0x3640: Charger 69, GTO 68, Lancer and Super Hemi π, Corvette 63 2.6885, Corvette 68 0.8378, Corvette Z06 and
    Diablo 0.698, Esprit 0.653, F355 0.611; the Saleen's is 0.
  - **Aero parts** FUN_002FBBB0: d = min((damage / MaxDamage − 0.5) / 0.3, 1) (−0.5 / 0.3 without a damage object);
    raised = speed +0xB0 · 2.237 > 90 (mph), in the garage (DAT_00619B00 = 5) the garage's flag DAT_006179B0 +0x7C0
    instead (0 at first, 0x324F5C; FUN_003375C0 flips it every 5 s, timer +0x7C4, and holds it 1 in its drive-out states
    +0x734 = 2 and 3); target = 1, or with render +0x131 0.5
    unless the brake +0x74 is above 0.5; 0 when not raised. Each part i < 5 − (int)(max(d, 0) · 5) with a bone
    M+0x2DC0[i]: the blend +0x1AC[i] += dt · (target − blend); local = the matrix M+0x3720 + 0x30i turned about its
    own x, y, z (FUN_0023F1A0 / F2D0 / F3F0) by M+0x36A0 + 0xCi · blend, its position lerped to M+0x36DC + 0xCi by
    the blend. A wrecked car's parts stop where they are. Render +0x131 is set by the car setup FUN_002F6BF8 only for
    `vp_slr_mclaren_04` (stricmp FUN_00432850). Cars: Cien (`splr` and four flaps), Gallardo, Gemballa, ME 4-12,
    Murciélago (`popup_spoilers0..4`), SLR (`spoiler`). The reset FUN_002F7530 zeroes the blends.
  - **Blower kit** FUN_002FA328, kit = car +0x1200 (`BlowerIdx` − 1; −1 none): the root bone M+0x2CDC[kit] gets the
    identity turned about z by the engine's vibration angle (+0x10 → +0x28) · 0.5 (FUN_0023F130), its position kept;
    the valve +0x1D0 moves towards the throttle +0x70 when more than 0.01 away, by at most 10 · dt; the valve bone
    M+0x2D3C[kit] gets the matrix M+0x31C0 + 0x30 · kit turned about its own row 0 by valve · π/2 (FUN_0023F088, an
    axis-angle rotation FUN_0023F578 → FUN_0023F8B8 applied on the left).
  - **Trunk** FUN_002FA600: the spring runs when zone 9 is drawn (car +0x2709) and damage > MaxDamage · 0.5: with p the
    trunk bone's (M+0x2D9C) world position, vy the body's velocity at p (rigid body +0x1AC vt+0x40), k = min((vy −
    +0x12C) · +0x120, 0.03), +0x12C = vy; rate +0x124 = clamp(rate + (max(k, 0) − angle) · +0x11C, ±+0x118); angle
    +0x128 += rate, and below 0 it is 0 with rate = −rate · 0.25 (the constructor FUN_002F63C0: +0x118 = 0.2, +0x11C =
    0.08, +0x120 = −0.5; the reset FUN_002F7530 zeroes the angle and rate). The local is always render +0x250 ·
    Rx(−angle), +0x250 the trunk's local FUN_002F94C8 captured (at construction the rest); the hood bone
    M+0x2C7C[car +0x11F8] gets its captured +0x220 · Rx(0), i.e. stays.
  - **Tip shake** FUN_002FC628, after the rebuild: each tip bone's world (or with the side exhaust the bone
    M+0x2F54[`ExhaustSide`]) moves along its own row 0 by the vibration angle · 0.25; its children keep theirs.
  - **Neon shadow** M+0x2DA0 (FUN_002FC880 0x2FCD1C, on the bikes and some cars, e.g. the 350Z's bone 15): after
    FUN_002F7F80 the bone's world is the render object's ground frame +0xE0 and its local +0xE0 · car⁻¹ (FUN_00240B20,
    FUN_0023E2B8), before the rebuild. The draw clears the bone's bit in its draw mask (0x2FE714..); no exported
    part sits on it.
  - **Handlebars** M+0x2DAC (the car draw FUN_002FD818 0x2FDF00..): with a rider (owner +0x20) and DAT_00619958 +9
    clear, the bone's world turns in place about its own z by −FUN_002EB110(rider) (FUN_0023F3F0), after the
    rebuild, so the bones under it keep theirs.
  - **Fork** M+0x2DA4 (FUN_002FD818 0x2FDE4C): the bone's world is the first wheel part's +0x10 matrix (car sim
    +0x34 [0]). The wheel parts (class 0x625438, FUN_00263BB0) are built by FUN_002DC910 for each wheel record M+0x3824
    / +0x3844 / +0x3828 / +0x3848 with a bone (+0xC ≥ 0): the bikes' fork and rear fork, the cars' suspension arms
    (the 350Z's bones 2..5); FUN_002C2FF0 sets parts 1..3's +0x44 = x · +0x48 + 1 (FUN_00263F00). The part update
    vt+0x10 FUN_00263F20 (V-09's note) has no caller found (the vtable slot 0x625448 is the only word holding it; a
    register-flow scan of the indirect calls through vt+0x10 finds none on these parts, V-09), so the port leaves
    these bones at rest.

  The export writes `neonShadow`, `fork`, `handlebars` and `wheelParts` ([record 0..3, bone]) in `boneRig`.

  The export writes the skeleton (`extras.mc3.skeleton`: [parent, rows x, y, z, position] per bone), these tables
  (`extras.mc3.boneRig`), each part's bone (`extras.mc3.bone`) and each outlet's (`extras.mc3.exhaustBones`); the
  package's `.mesh.pck` files are modelled in their bone's space too and placed on its rest (the 350Z's hoods on
  `hd_*` under `hood`). The engine moves a bone's parts by posed world × rest world⁻¹ and reads the outlets from the
  posed worlds.
- Rim batches use an `UNPACK S-32` header (`[scale, runtime address]`) instead of `V4-32`; otherwise the
  same compiled-mesh format.
- Without a config, the rim slot whose texture names contain the car ID (e.g. `whld_rm_cobalt_05_M`) is used.
- `mc3de slots <archive> <ppf>` lists a pack's slots with mesh counts, shape ratios and texture names.
## Status

- Viewer `vp_<car>.dat:car`: LOD 0 body + glass + stock parts (`_stk_`/`stock`), untextured. Shadow quad
  and bone-local meshes are hidden until the skeleton is decoded.
- Next: the slot-binding code (pack/slot handles in the streaming system) to tie resident headers to
  streamed batches; that unlocks wheels, city geometry and all `.ppf` textures.

## `.carcfg` fields (`CarCfg`, registration FUN_004AFF60; all u8 unless noted)

| Field(s) | Offset |
|---|---|
| `Camber0`, `Camber1` (f32) | +0x08, +0x0C |
| `TireOffset0/1`, `RideHeight0/1`, `TireWidth0/1`, `RimSize0/1`, `TireProfile0/1` | +0x10/11, +0x12/13, +0x14/15, +0x16/17, +0x18/19 |
| `RimMdlIdx`, `TireMdlIdx`, `BikeTireMdlIdx`, `BrakeMdlIdx` | +0x1C..+0x1F |
| `FrontBumperIdx`, `RearBumperIdx`, `SideSkirtIdx`, `BodyIdx`, `SpoilerIdx`, `HoodIdx`, `CarbonFiberHood` | +0x20..+0x26 |
| `BlowerIdx`, `WheelieBarIdx`, `OneShotKitIdx`, `BrushGuardIdx`, `FrontGrillIdx`, `TaillightGeomIdx`, `RiderIdx`, `TaillightMaterialIdx` | +0x27..+0x2E |
| `ExhaustRear`, `UseSideExhaust`, `ExhaustSide` | +0x2F, +0x30, +0x31 |
| `letter 1`..`letter 7` (licence plate characters; the files' `letter1` match because spaces are dropped) | +0x32..+0x38 |
| `LicenseBG` | +0x3A |
| `PaintType`, `PaintPreset` | +0x3B, +0x3C |
| `PaintColorX<i>`, `PaintColorY<i>`, `PaintColorA<i>` for i = 0..4 | +0x3D + 3i, +0x3E + 3i, +0x3F + 3i |
| `ColorShift<i>`, i = 0..4 | +0x4C + i |
| `NumGradients` | +0x51 |
| `EngineState0..6`, `TransState0..1`, `SuspensionState0..1`, `BrakeState0`, `TireState0`, `HydraulicsState0..1` (performance upgrades) | +0x52.., +0x59.., +0x5B.., +0x5D, +0x5E, +0x5F.. |
| `UseCustomLogosFront`, `UseCustomLogosRear` (bool) | +0x61, +0x62 |
| `CustomFrontMsg1..8`, `CustomRearMsg1..8` | +0x63..+0x6A, +0x6B..+0x72 |
| `Logos` (s16 × 14) | +0x74 |
| `Vinyl` (s16) | +0x90 |
| `CustomWindowFontFront`, `CustomWindowFontRear` | both registered at +0x92: the rear value overwrites the front one |
| `UseDefaultVinylColor`, `VinylColorA`, `VinylColorB`, `NeonFlashRate`, `UseChromeDecals`, `ChromeDecalColorIdx`, `DecalColorIdx`, `WindowTintIdx`, `NeonIdx` | +0x9C..+0xA4 |
| `Chrome Color`, `Rim Chrome color`, `Exhaust Chrome Color`, `Rim Insert Color`, `Nitrous Color`, `Caliper Color`, `Hud Color` | +0xA5..+0xAB |
| `VinylColorAX/AY/AAlpha`, `VinylColorBX/BY/BAlpha` | +0xAC..+0xB1 |
| `<Part>Custom{X,Y,A}` for ChromeDecal, NormalDecal, Chrome, Rim, Exhaust, RimInsert, Nitrous, Caliper, WindowTint, Neon, Hud | +0xB2..+0xD2 (three bytes each, in that order) |
| `TypeName` (string, the `vp_` car) | +0xDF |
| `ProfileName1..13` (characters) | +0xF5..+0x101 |

**The stored configuration** (0x104 bytes, `carconfig`): the constructor FUN_004ADBC0 sets, besides zeroes: the cambers
−2.5 / −1, `RimSize0/1` 16, `TireProfile0/1` 0xFF (the best fit), `UseSideExhaust` 1, a random plate (FUN_004AD720:
one extra draw of the shared `rand`, then four letters `rand % 26` and three digits `rand % 10 | 0x20` from
`ABCDEFGHIJKLMNOPQRSTUVWXYZ *@&+ 0123456789`, 0x6689E5), `LicenseBG` 5, `NumGradients` 3, `UseDefaultVinylColor` 1,
`VinylColorB` 2, `ChromeDecalColorIdx` / `DecalColorIdx` 1, `Nitrous Color` 1, `Hud Color` 0xFF, the vinyl colour
alphas 0x50 with B at (0x80, 0x80), the custom colours (0x80, 0x80, 0x50) except WindowTint (10, 255, 50), Neon (0x80,
0x80, 100) and Hud (0x5B, 0x2E, 0x53), +0xD3..+0xD5 = 100, +0xDC / +0xDD = 0xFF and both names `blank`. A `.carcfg`
read (FUN_004AFEC0) sets +4 = 0x3FFF. The profile keeps the image FUN_004ADD90 copies: every field above, +4 = 0x3FFF,
and not +0..+3 (the object's vtable) nor the gaps +0x95..+0x97, +0xD6 / +0xD7, +0x102 / +0x103 (0 in the zeroed
options). Integers are parsed whole and keep their low byte (`TireProfile0 -1` is 0xFF); `UseCustomLogosFront` /
`Rear` are bools (type 1), `Vinyl` and the 14 `Logos` s16, the cambers floats, `TypeName` a 0x16-byte string.

How the colour bytes (X, Y, A) become paint colours (R-11) and how the `…State` bytes select upgrades
(vehicle-setup.md) is not traced here; the descriptions in brackets come from the field names.

## Tyre size (GU-09)

The car setup (0x2C6764..0x2C6854) stores per axle, from the carcfg:
- width (vehicle +0x12D4 front / +0x12CC rear) = DAT_00619A18[TireWidth] (FUN_004AFAB0): 0.195, 0.215, ...,
  0.355 m;
- the profile (+0x11B8 / +0x11BC) = TireProfile, or, when it is −1, the profile whose rim/diameter ratio best fits
  the wheel diameter (FUN_004AF8C0 / FUN_004AF900; no shipped carcfg uses −1);
- the diameter (+0x12D8 / +0x12D0) = FUN_004AF978(RimSize, profile) = DAT_00669A10[RimSize − 12] /
  DAT_00669840[profile], i.e. the rim diameter over the profile's rim-to-tyre ratio; the rim table (beside the UI
  names `rim_12`..`rim_28`) starts at 0.381 m, so the rim is (RimSize + 3) · 0.0254 m (corrected 2026-12-06; the
  export used RimSize · 0.0254 before) (ratios 0.4155,
  0.4758, 0.5389, 0.6, 0.66, 0.725, 0.782, 0.83; the tire.ppf slots' inner / outer ratios).

The native scene loader draws untagged `resources/vehicle/tire.ppf#` nodes from
`ModelLoader.LoadSlot` with the opaque model pass. The PS2 block in `shaderlib/tire.shadert`
uses `alphafunc always` and `ps2blend 0 0 As Cs 0`. Treating the low texture alpha as coverage
left the 350Z rim exposed in garage view 5. Explicit pass tags still take precedence.
Since 2026-12-22 the export tags tyres (`extras.mc3.tyre`) and the class's two passes and blurred looks are drawn
(vu1.md "The tyre class"); untagged nodes are those of older exports.

The car draw (0x2F864C) scales the tyre model by (2 · width, diameter, diameter): the tire.ppf models are 0.5 m
wide and 1 m across, so the tyre's inner opening lands exactly on the rim (350Z 18" with profile 6: 0.585 m
across; with the corrected rim table 0.682 m). `CarConfig.TyreWidth` / `TyreDiameter`, used by `ModelLoader` for the car's tyres. FUN_00301398 uses the
width for a wheel-arch clearance offset (half the width beyond the car part's +0x314 → +0x1C / +0x20 limits).

### Bikes (V-09)

- Wheel positions for the export: the model object's wheel records +0x3824 (front) / +0x3828 (rear), each one's
  +0x10..+0x18 (FUN_002DC5B8; Aprilia front (0, 0.286, −0.716), rear (0, 0.308, 0.716)); the records' names vary
  (`whl_front`, `wheel_front`, `whl0`, …), so they are not looked up by name (V-11); `CarDefinition.FindBikeWheels`,
  tyre slot `CarConfig.BikeTyreSlot`.
- Wheels in the game: the bike skeletons have only the left bone array, `whl_l0` (front) and `whl_l1` (rear) (FUN_0021F988),
  so the wheel creation FUN_002DC5B8 fills whl0 (car +0xD8) from M+0x3824 and whl2 (+0xDC) from M+0x3828; whl1 / whl3
  stay empty and the wheel count M+0x3814 is 2. The bone records have the same layout as the cars' `axleN` records
  (position 12 bytes before the name pointer).
- Tyres: the catalog's `biketires` list (customwheels.txt: `whl_tire_streetbike_a`..`e`, `whl_tire_chopper_a`..`e`)
  is tire.ppf slots 88..97, chosen by BikeTireMdlIdx (carcfg +0x1E; part getter FUN_004AF280 case 7 with the bike
  flag reads list +0x30). Their models are normalised like the car tyres (radius 0.5, width 0.57); the street-bike
  tyres have inner / outer 0.69, the chopper ones 0.85.
- Rims: the bike rims are in the `rims` list (`whl_rm_aprilia_mille_04`, `whl_rm_ducati_*`, ...) like the cars'.
- Size: the car draw (0x2F85F0) takes the (2·width, diameter, diameter) path only when the draw object's +0x14 → +0xE4
  byte is 0. +0x14 is the vehicle model object (the one holding the wheel bones +0x3824 / +0x3828 and the exhaust
  tables), stored in the car pack, and +0xE4 is 1 exactly on the two-wheelers. Then the draw copies the scales the
  setup FUN_002F6BF8 stored at +0x1FC.. / +0x208.. into +0x1E4 / +0x1F0 with x = 1: front (1, 2·y, 2·y), rear
  (1, 2·y, 2·y), y = the wheel bone's rest-matrix element 10 (its height), so the tyre's radius is the hub height at
  the tyre model's own width. The shipped bike carcfgs' TireWidth / RimSize / TireProfile do not size bike tyres.
- Physics on two wheels (found 2026-12-14): the bike arcade object's update FUN_00309070 (vehicle-arcade.md §6), which
  the arcade set-up builds for a two-wheeler in place of the vehCarSim one, holds the roll with a spring-damper about
  the contact line toward a steering / lateral-acceleration lean (its branch D) and reads the bike-only Arcade fields.
  Ported (`carsim::bike`); the search below predates it. Earlier: nothing found so far keeps a bike upright on the ground. The owner update has only the
  fall / recover state machine (vehicle-physics.md); the car arcade FUN_002D53E0 levels the roll only in the air
  (H) and runs its two-wheel lean only with four wheels; owner +0x48's update FUN_002E1A98 is an empty function (the owner update's Zone handling blend reads it,
  abilities.md);
  the Turn* / Lean* names at 0x6499A6.. belong to the upgrade-blend tune (FUN_002E1D60 / FUN_002E1AE8 lerp the
  arcade and wheel values between the stock and max sets). The bikes' Arcade blocks carry the fields the car arcade
  never reads (`LeanFactor` +0x44, `LeanAngle` +0x48, `LeanAngleMax` +0x4C, `WheelieRate` +0x78, `NosieAngle` +0x70,
  ...), so a bike path elsewhere reads them; not found yet (only FUN_002D5360 / FUN_002D53E0 / the owner update call
  the tune getter FUN_002D5338, so it reads V +4 directly). Ruled out since: FUN_002D8200 and FUN_002E16CC (they
  read those offsets but only lerp the stock / max tunes), the rider tune (`tune/rider`: rider.rag / ragdoll bound and
  phys, the fall ragdoll), and the physics-side callers of the bike test FUN_002C31D8 (FUN_002C34B0 scales a
  per-record value by 0.33 when up y ≥ 0.9, FUN_002D06A0 / FUN_002D41E8 / FUN_002E0B20 are contact / AI
  selection). The "rider" object of the fall state machine (owner +0x10) is a 76-byte object built at 0x50C1B0
  (FUN_002D29B0, then FUN_002D2A50(obj, owner, pack root +0x20 → its tune)); it times the fall and recovery, it does
  not balance. A scan (2026-12-02) for functions reading at least four of the bike-only arcade offsets +0x44 /
  +0x48 / +0x4C / +0x70 / +0x78 as floats finds, in the vehicle range, FUN_002C4BE8 (audio), FUN_002D53E0 /
  FUN_002D8200 / FUN_002E16CC (known), FUN_002EE8B8 / FUN_002EEED0 (known, vehicle-physics.md) and the unidentified
  FUN_002E5BC0 (samples animation frames, FUN_00457BE0 ×20: the rider's pose), FUN_002EA4C0 (spawns the rider
  ragdoll: a down ray, copies the bike matrix to a new body at +0x190, FUN_00444410, an orthonormalised frame) and
  FUN_002F4788 (render states, FUN_0052E…; draw code). None of them balances the bike. The vehicle-model side caller (0x2F81FC in FUN_002F7F80) only adds 0.05 to a draw value
  (0.0025 for a car, not a bike, in the garage) at +0x108, nothing physical. Completed 2026-12-13: every caller of FUN_002C31D8 is classified (0x1B9E04 /
  0x2933EC / 0x293658 the HUD and map icons' bike / car kinds, 0x1BBE38 the push that parts overlapping racers after
  the world step (ellipsoids (0.85, 0.6, 1.65), a bike's (0.3, 0.5, 0.9); the port leaves that to Rapier's contacts), 0x2E3C08 the carcfg wheel set-up (only cars
  get FUN_002DFCD8's hull lowering), the rest front end, audio and AI), and so is every inline two-wheel test in
  0x250000..0x320000 (a car +0x18 or M+0x3814 load compared with 2): 0x2DCB38 (FUN_002DC910: points the first ragdoll's
  +0xFC direction), 0x2DDE20 (the start line, ported), 0x2F0310 (FUN_002EFD98: effects). None balances a bike. Also ruled out (2026-12-13): the bound hull (the
  Ducati's 11 vertices span x ±0.284 with its two lowest at x ≈ 0, y 0.300, on the centreline, so it cannot prop
  the bike; the 350Z-sized `Size` box, 2.05 m wide, feeds only the inertia ratio), the wheels (tyre centres at x = 0,
  y 0.30, z −0.73 / +0.67), the inertia (`InertiaBox` 2.61 × 2.75 × 4.42, an ordinary box; no zero store to the
  body's inverse-inertia diagonal +0x14..+0x1C in the vehicle setup ranges 0x2C0000..0x2E8000, 0x416000..0x418000,
  0x50A000..0x50E000, 0x578000..0x57D000), and the owner update FUN_002C35F8's three bike tests (the fall, the
  arcade steering-limit write skipped for bikes, its +0x64 flag). The engine refuses a two-tyre scene (`Car::new`).
  Next lead: observe a bike's roll live (PCSX2, a bike race) to tell whether the body rolls at all.
- Pack root objects (tags): +0x30 vehCamShake (0x7A1CA8), +0x34 / +0x38 the stock / max car-sim tunes (0x7A1BB8),
  +0x3C / +0x40 the stock / max arcade tunes (0x7A1AF0), +0x44 the driver tune (0x7A1C78), +0x48 (0x7A2590); bikes
  also have +0x4C (0x7A1CD8), all zero in the file (runtime state).


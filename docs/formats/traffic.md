# Traffic and pedestrians (`tune/traffic`, `tune/ped`)

## Density: `tune/traffic/<city>/<city>_<time>.density` (FUN_00230DE8, from the world loader FUN_0021A9F8)

```
City	atlanta
Time	Midnight

Pool_Size	a_bh	a_dt	a_fwy	a_lf	a_mt	a_ug	a_we

va_18wheeler_sh	0	0	0	0	0	0	0	0
...
Large
va_deliverytruck_a	3	3	3	3	3	3	3	3
va_citybus_a	3	3	3	3	3	3	3	3
Small
va_odessey_sh	15	15	15	15	15	15	15	15
```

The file is opened twice (path `tune/traffic/<city>`, name `"%s_%s"` = city and time, extension `density`;
FUN_00230D20):

1. **Count pass** (FUN_00231688): reads the header (FUN_002313D8), then every remaining line; `Large` stores the
   number of vehicle lines so far at +0x18, `Small` at +0x1C, any other line counts as a vehicle. FUN_00230F08 then
   allocates one weight array per area (8-byte entries at +0x08, count +0x0C).
2. **Read pass**: header again: `City <name>` → +0x10 (city index, FUN_004B9320), `Time <name>` → +0x14
   (FUN_004B9438), `Pool_Size` followed by the city's area names, read as fixed keywords from the city record
   (count at city +0x0C, name pointers at city +0x10). Then per vehicle (skipping `Large` / `Small`,
   FUN_00231510): the vehicle name (up to 100 characters) → record +0x04, the pool size (integer) → record +0x00
   (0x68-byte records), then one float weight per area → area[a][vehicle].
3. **Normalise** (FUN_00231628 → FUN_00230810): each area's weights are divided by their sum (when the sum is
   positive), giving per-area probabilities.

Read by `mc3_assets::traffic::Density` (all 12 city files). Every density vehicle has a `.vehicle` tune except
Tokyo's `va_bus_t` (pool 3). The game reads a tune at run time only for a race's own vehicles; the manager is packed (below), and
Tokyo's packed `va_bus_t` pool (array index 11) holds its tune fields, e.g. `SpeedCoeff` 1.0 at pool +0x8C (+0x8C
matches the tune files elsewhere: `va_odessey_sh` 0.9). The pool array is root +0x30 with a u16 count at +0x34,
indexed by density row (null for pool size 0); the pool's name pointer is at +0x30.

Columns are therefore `pool size` + one weight per area (7 areas in Atlanta: `a_bh`, `a_dt`, `a_fwy`, `a_lf`,
`a_mt`, `a_ug`, `a_we`). Vehicles listed before `Large` are present with zero weights (special vehicles: cops,
ambulances, trucks used by other systems).

## Ambient vehicle tune: `tune/traffic/<va>.vehicle` (fields FUN_00221BC0)

A `vehicle` tune per traffic vehicle. Fields (all f32 unless noted): `CenterOfSim` +0x68, `CenterOfGravity` +0x6C,
`TireGrip` +0x70, `SuspensionTension` +0x74, `SuspensionDamping` +0x78, `SuspensionTravel` +0x7C, `TireTension`
+0x80, `TireDamping` +0x84, `TireStretch` +0x88, `SpeedCoeff` +0x8C, `ImpulseLimit` +0x90, `CollideFriction` +0x94,
`CollideElasticity` +0x98, `DrawDistance` +0x1F8, `BodyColorTune` 8 × vec3 +0x1FC. Sound blocks `SoundDrive`
(+0x9C), `SoundWhoosh` (+0xD8), `SoundMusic` (+0x114, plus `SoundMusicChance` +0x18C), `SoundSqueal` (+0x150),
each `{ SoundName (string, 32) Flag (int) MinVelocity MaxVelocity InnerRadius OuterRadius Volume {…} Pitch {…} }`
(Volume / Pitch are curve objects registered by their own class: `MinX MaxX MinY MaxY Series0 { X0 Y0 … }`).
Then `SoundHornLoop` (string) +0x190, `SoundHornVolume` +0x1B0, `SoundHornInnerRadius` +0x1B4,
`SoundHornOuterRadius` +0x1B8, `SoundHornRolloff` +0x1BC, `SoundSkid` (string) +0x1C0, `SoundSkidPitchScale`
+0x1E0, `SoundSkidPitchMin` +0x1E4, `SoundSkidPitchMax` +0x1E8, `SoundSkidVolumeScale` +0x1EC,
`SoundSkidVolumeMin` +0x1F0, `SoundSkidVolumeMax` +0x1F4, and an `ImpactSound` block (when +0x6AC is set,
FUN_0044EC80; the audImpact layout in audio.md).

Every one of the 41 files sets every field, except `va_mailtruck_sh`, which has no `DrawDistance`: the constructor
(0x21ECC0) zeroes +0x1F8. `SoundMusicChance` is written inside the `SoundMusic` block. Read by
`mc3_assets::traffic::VehicleTune` (test: all 41 parse).

## Window panes and chunks: `tune/traffic/<va>.mcambientwindow` (fields FUN_00220F90)

`m_numWindows` (int) +0x34, `m_numChunks` (int) +0x38, `m_forceChunkColor` (bool) +0x14, `m_chunkColor` (vec4)
+0x20; four windows (0x60 bytes each in the array at +0x0C): `m_windows_<i>_pos` vec3 +0x40, `_width` +0x00,
`_height` +0x04, `_rot` vec3 +0x4C; four chunks (0x50 bytes each, array +0x10): `m_chunks_<i>_mdlidx` int +0x48,
`_pos` vec3 +0x30, `_rot` vec3 +0x3C. The constructor (0x220DD0) sets no windows or chunks, `m_forceChunkColor` 0,
`m_chunkColor` (1, 1, 1, 1), each window 1 × 1 at the origin and each chunk model 0 at the origin; 2 of the 16 files
have no chunk fields and 3 no chunk colour. Read by `mc3_assets::traffic::AmbientWindows`. The object is the traffic
model's +0x2F0 (constructor 0x220DD0, vtable 0x624E50, loaded by the model's name in the set-up FUN_0021F98C);
FUN_00221248 builds each window's matrix at +0x10 (FUN_00240040 rows of `_rot`, translation `_pos`) and each chunk's
at +0x00. The windows are the panes the damage glass sprays from (FUN_00229018, below); FUN_002213C0 is a debug
draw of the panes (w × h grey quads) and chunks (models DAT_00615840[mdlidx]) behind the object's +0x30 flag.

## Loose parts (traced and ported 2026-12-14, `traffic_parts.rs`; R-20)

The `.mcambientwindow` chunks are the parts an Agro-hit car carries and sheds (14 of the 16 files have 2..4).
- **Set-up (FUN_0022D070).** DAT_00615840[0..3] = the models `$/fx/agro_chunk0`, `1`, `2`, `2` (the name table
  at 0x6407C8 repeats `agro_chunk2`), indexed by `m_chunks_<i>_mdlidx`. One archetype: FUN_004DA038(DAT_00619EE0,
  dictionary, agro_chunk0's bound, "agro_chunk0_bound", 1, 1), a kind-1 phys archetype (FUN_004D8F48: gravity
  factor +0x3C = DAT_00619EE4) whose mass and inertia FUN_004DA3B0 takes from the geometry bound (FUN_003A7D08: mass
  = volume × density × 1000, inertia the diagonal of the polyhedron's second moments about the bound's +0x2C, here
  the box centre = its `cg`, not diagonalised). The physics world's set-up FUN_002C25C4 sets DAT_00619EE0 = 0.15 and
  DAT_00619EE4 = 2 (0x2C2654 / 0x2C2658), so the 0.3542 × 0.5682 × 1.4917 m box weighs 45.0 kg. Then 32 records at
  0x6B9EE0 (0x60 each): a phInst of the archetype (FUN_004DEEA0) added to the level inactive (level vt+0x88(record,
  0, 0xF)) and reset (FUN_00228A78: matrix +0x10..+0x3C the identity DAT_006BBB70, level vt+0x54 and vt+0x90,
  +0x40 owner, +0x44 / +0x48, view bytes +0x50 / +0x51 and the detached flag +0x52 cleared). FUN_0022D6A8 resets
  them all at unload, and DAT_00615850 = 0.
- **Given (FUN_00228E00(car)).** For each chunk i < `m_numChunks` (pool +0x328): the slot's old record (car
  +0x168 + 4i, −1 none) is deactivated (level vt+0x54 FUN_004E6C88: an active object, state 1 / 5, goes inactive
  through vt+0xEC); record DAT_00615850 gets owner = car, +0x4C = i, +0x52 = 0, matrix = the chunk's local matrix
  (pool +0x300 + 0x50·i, FUN_00221248's rows of `_rot` and `_pos`), level vt+0x54; the slot takes it and
  DAT_00615850 advances, wrapping past 0x1F. The record's previous owner keeps its index. Called by the contact
  callback (above) past 3000 N·s when the other body is a traffic car with its damage byte negative (an Agro-struck
  car), this car's byte is not negative and its first slot is −1, and by FUN_00229310 on a strike (bits 0x80).
- **Thrown (FUN_00228B90(car, record)).** Unless +0x52 is set: matrix = the chunk's local matrix (the car's pool,
  index +0x4C) × the car matrix +0x40 (FUN_0023E2B8); the velocity is the vehicle body's at the matrix's position
  (vehicle +0x24C vt+0x40 on +0xA0) and its spin vehicle +0xEC, or with no vehicle the graph velocity FUN_0022AAE0
  and no spin; level vt+0xD0 (FUN_004E71B0: activates an inactive object), FUN_0057C108 / FUN_0057C1D8 set the
  body's velocities; +0x52 = 1; returns 1. The contact callback walks the four slots and stops at the first
  record that comes off. An active part is a level object like a prop: its sleep object puts it back to inactive
  where it rests.
- **Released.** FUN_00223DA0 (the car leaves the world; from FUN_00224A60, FUN_00223B10, the scripted slot reset
  FUN_00223F08 and FUN_00230498) deactivates each slot's record (level vt+0x54) and clears the slot; the record keeps
  its matrix and flag, an inactive object where it lay, until the ring gives it out again. The manager reset
  FUN_00223810 → FUN_00229A50 also writes the identity matrix first.
- **Drawn (FUN_0022AEC8 pass 0x20, after the car's body at 0x22C4B0, also for a car culled itself).** Per chunk i
  with a record whose view byte (+0x50 + view) is clear: once per car the car's light rig (DAT_00615D08 on +0x1A0);
  GS base colour `BodyColorTune`[+0x178] × 0.8 × 255 per channel with alpha 0x80, or with `m_forceChunkColor` the
  `m_chunkColor` × 255 with alpha ((a · 255) + 1) >> 1; the record's matrix (× the car matrix +0x40 while +0x52 is
  clear); DAT_00615840[mdlidx] vt+0x20 with the pool's parameters; the base colour back to 0x80FFFFFF. Pass 1 sets
  an attached record's view byte to the car's and tests a thrown one's sphere (its matrix position, radius 2) like a
  car's (frustum, the car's draw distance FUN_00229C00, occluders; GU-113). `ambient_chunk.shadert`: `lighting
  dir`, `texcombine modulate`, `blendset normal`, alpha > 0, colour rgb.

- **Woken (traced 2026-12-20).** The records are plain phInsts (FUN_00228A50 → FUN_004DEE28, vtable 0x6344D8, 0x68
  bytes). For a pair with an inactive side (level state 2) FUN_004EACC0 → FUN_004EB558 asks the object's vt+0x60 and
  activates what it returns (level vt+0x104 FUN_004E6DD8); the base's FUN_004DF310 returns the object itself, always.
  So the first contact of any moving body, or of a blast, wakes a part at rest, and the step is solved with it. (The
  impulse threshold FUN_004DF520 and vt+0x68 / vt+0x6C belong to the next class, 0x634548: the props and cars.)
- **Level grid (traced 2026-12-20).** The level lists each object in one x / z cell of 50 m (FUN_002C25C4 →
  FUN_004E1188(50, the city's box ± 50)), that of its bound centre (FUN_004E0980 → FUN_004E07F8; list 2 is always
  searched, 3 is outside the grid, 1 holds objects sorted later), and a query walks the cells within its radius + the
  margin +0xE0 (the largest bound radius seen, at most half a cell, FUN_004E3610; FUN_004E8E58). FUN_00228E00
  writes the new matrix and calls only vt+0x54, which re-lists nothing for an inactive record (the reset FUN_00228A78
  also calls vt+0x90): a record given out again after lying somewhere is listed there while its matrix is a chunk's,
  near the world's origin, so nothing meets it unless it lay in one of the four cells about the origin.
- **Given out again while active.** The contact callback runs between level vt+0x40 (FUN_004E9820) and vt+0x44
  (FUN_004E7218, after the integration FUN_004F24E8), so the deactivation waits for the end (+0x13). An awake
  record's matrix is by then its body's again, and its new car draws it at car × that pose; a frozen one, which is
  not integrated, keeps the chunk's matrix.
- **Flags and material.** The archetype is the constructor's (FUN_004D8A28 → FUN_004D8A70): TypeFlags DAT_00619ED4 = 1,
  IncludeFlags DAT_00619ED8 = −1, so it meets everything. Its bound's inline `mtl default { 0.5 / 0.1 }` is not used:
  the name is the material manager's slot 0 (city.md "Surfaces"), friction 1, elasticity 0.1.
- **Rig.** The draw refreshes the car's rig (0x22B778..0x22B7F4) when the car's view byte or that of any of its four
  records is clear, at the car's position.

Ported: `traffic_parts::PartRing` (the records, FUN_00228E00 / FUN_00228B90 / FUN_00223DA0), `PartBodies` (the 32
records as Rapier bodies: fixed when inactive, dynamic with the props' sleep object when thrown or woken, their
colliders off while the grid lists them elsewhere; the bound's box, 45.0 kg, gravity 2), `CityTraffic::contact`'s
knock / strike / throw, `CityTraffic::part_draws` / `rig_cars`, and the draw in main.rs (`agro_chunk0..2.glb`,
exported by setup with agro_chunk0's bound, lit by each car's rig). Closed as GU-134.

## Pedestrian animation lists (`tune/ped/<city>/`)

- `.cal` (FUN_00462110; a missing file hangs the game): a header line, then one row per animation: type name
  (resolved by FUN_00462068 to the animation slot: `walk`, `fastWalk`, `run`, `dive`, `idle`, …), animation file,
  then `Transformed`, `Loop`, `Lateral` as words; each flag is set when the word is not `no` (FUN_00462BF8).
- `.cagl` (FUN_00462608): `AnimationGroup` then one `.cal` name per line, each loaded in turn (FUN_00462018).
- Shipped (5 cities incl. `test2`, parsed by `MC3DE.Formats.Animation.PedAnimList`): `creatureanimgroup.cagl` →
  `mped01`, `fped01` (23 rows each, all clips 69-channel pedestrian animations); `racestarter.cagl` /
  `racestarter_m.cagl` → `racestarter_fped01` / `racestarter_mped01` (8 rows, all clips 105-channel: the race
  starters use the rider skeleton). 48 of the 114 `ped/anim` clips appear in no list.

## `carspacing.carspacing`

`CarSpacing { spacing … CameraOffsetScale … }`: neither the class nor its field names occur in the executable,
so the game does not read this file.

## Models

The traffic and special vehicles are `vehicle/va_<x>/va_<x>.type` models (42 with the trains and the tram): a
`shadinggroup` of ambient shaders (`ambient_shadow`, `ambient_wheel`, `ambient_body`, `ambient_emissive_*`,
`lit_textured_damage_noHDR`), a single `high` LOD of wheel meshes plus the shell(s), a bound and a skeleton. Setup
exports each as `out/engine/<va>.glb` with its bound. The shells' vertex colours are (0.5, 0.5, 0.5, 0) and
`ambient_body` (`cpv_distort_vtx_dc`, lighting dir, alphafunc always, colorwrite rgba) is VU program 15, which has
no morph stage and reads no vertex colour (vu1.md): the template's "deform by cpv info" comment notwithstanding, the
traffic bodies do not deform (R-20); their damage shows as the loose parts below. Its
`ps2blend Cd Cs 0 As 0` parses (operands fall back to Cs / As when unmatched, FUN_002AFFE0) to (Cd − Cs)·As + Cs,
and As is mem 42.w, the base colour's alpha (0 unless the car is fading; the shells' vertex alpha, 0 or 0.0039, is
not read), so the body is drawn opaque (R-08). The four
Tokyo shells (`va_bus_t`, `va_cargotruck_t`, `va_cop_t`, `va_taxi_t`) each have one vertex of alpha 1, which keeps
them out of the exporter's opaque part, so they go out with the template's states (`[3, 0x10001], [4, 1], [5, 0],
[9, 15]`). Since program 15 reads no vertex colour that vertex changes nothing, and since 2026-12-21 the engine
resolves those states, as any (Cd − Cs)·As + Cs / ALWAYS / depth-write state, to `Pass::BaseColor` like the other
shells (`gs::RenderState::pass`, GU-125); before, they drew in the default pass, whose GREATER 0x37 test drops every
texel of a base alpha 0 (an opaque car).

**Program-15 colour (traced and ported 2026-12-21, GU-125).** `ambient_body`, `ambient_emissive_brakelight` and
`lit_textured_damage_noHDR` all run program 15: colour ftoi0(min(S, 1) × mem 42), alpha ftoi0(mem 42.w), S the car's
own rig +0x1A0 (uploaded through DAT_00615D08 before its model draw, 0x22B7E8) and no vertex colour (vu1.md "Colour
and alpha, exactly"). Before this the port drew them with the shells' vertex colours, cpv data near (0.5, 0.5, 0.5, 0):
the bodies at about the paint × the texel without the rig, and the brake lenses (a normal blend, ALWAYS) at As ≈ 0,
so not at all. Now the exporter marks those materials (`extras.mc3.vu15`), and each drawn car's instances take its rig
(`CityTraffic::instance_rigs`, at most `mc3_render::OBJECT_RIGS` = 128 object rigs a frame with the opponents', the
trains' and the loose parts'; past that a car falls back to the frame's car rig). The lens draws as its texel under the
rig, with the texel's alpha; `lit_textured_damage_noHDR` (the undercarriage) writes frame alpha 0. The first drawn
car's lens block before its body (models.md "Material render states") draws with As = 0, depth only (ported
2026-12-21: `#vu15#prebody`, `traffic::pre_body_car`, `Renderer::set_pre_body`; GU-125). `ambient_wheel` and `default` (program 1's lit branch) and `ambient_chrome` /
`emissive_headlight` / `emissive_taillight` (programs 6 and 10) are not rig-lit in the traffic draw yet either.

**Paint and draw distance (traced 2026-12-13, GU-113 / GU-114).** `ambient_body` is shader class 0x2E: its
parameters `ambientBodyColorR/G/B/A` become the GS base colour (FUN_003B8BD8: R·255, G·255, B·255, ((int)(A·255) +
1) >> 1). The traffic draw FUN_0022AEC8 (pass 1, per car and view) writes them each draw (FUN_0021F8E8): the pool's
`BodyColorTune`[car +0x178] and the fade f. The index is the car start's random byte % 8 (pool cars, 0x21BBBC) or
rand % 8 in the scripted slot reset FUN_00223F08, both on the traffic LCG DAT_006D5550. The car is drawn only when
its sphere (+0x64, pool radius +0x270) is in the frustum (FUN_0039C5C0, which also gives the view depth |z|), within
the draw distance FUN_00229C00 (DAT_006B7BC4 = DAT_006157D0, 200 m in play, doubled behind the front end; a moving
scripted car adds `DrawDistance` +0x1F8 and min(255, (1 − |n · heading|) · (`DrawDistance` + 200)), FUN_00229420)
and not occluded (FUN_0039E8E0); otherwise nothing of it is drawn (its lamps are queued earlier, gated on their own).
The fade byte +0xBF is 0xFF to 0.75·D and falls to 0 at D; below 0x40 it gives f = (255 − 4·b) / 255, so the body
fades out over the last 1/16 of D. Ported (`CityTraffic::instance_cars`, the renderer's base-colour materials and
`Pass::BaseColor`, main.rs).

## Lamps (traced 2026-12-06)

The pool set-up FUN_0021F98C looks the model's tags up (FUN_0021F888: the tag hash table at model +0x2A4 → +0x80, as
FUN_00302418 for cars) and copies the bones' pose matrices (model +0x2A8 → +4, 0x40 bytes each, the first 0x30) into
the pool: `glow_headlight0/1` → +0x3F0 (flag +0x570 bit 0), `glow_taillight0/1` → +0x450 (bit 1), `glow_side0` /
`glow_side2` → +0x4B0 (bit 2, the left indicators), `glow_side1` / `glow_side3` → +0x510 (bit 3, the right ones), and
`glow_coplight0..3` → +0x580 (0x30 each, count +0x680, bit 4), each turned about y (FUN_0023F0F8) by 0, π/2, π, 3π/2
(DAT_00640260) and coloured by the bone name's suffix: `_r` (1, 0.1, 0.1, 1), `_y` (1, 1, 0.2, 1), else (0.3, 0.3, 1,
1) (+0x640..). The car draw FUN_0022AEC8 (per car and view) emits them through the glow manager when the car is
visible (bVar4: the frustum test FUN_0039C5C0 and, inside the fade range, the occluder test FUN_0039E8E0) and nearer
than 500 m (queue flag 0x80, | 0x40 when the occluder test failed; mcGlow +0xAC = 1):
- indicators: with car +0x152 bit 0, bit 1 the left pair, bit 2 the right pair, FUN_002560A8(DAT_00615814, …);
- unless the car's +0xB4 → +4 → +0x82 is set: the tail lights +0x450 (bit 1), through FUN_00255868 (`m_tailLight…
  Ambient`: colour 0 = star +0x240, colour 1 = glow +0x230 with alpha × +0xAC, sizes +0x1D8 / +0x1DC, +0xA8 0.01,
  flags 3) or, with +0x152 bit 3 (braking), FUN_00255A38 (the brake ambient colours +0x290 / +0x280, sizes +0x1E0 /
  +0x1E4, +0xA8 0.02), both directional at the car's matrix (car +0x40) × the light's;
- the headlights +0x3F0 (bit 0) through FUN_00255640 with the car's headlight colour index +0x17A (0 with
  probability 0.6, else 1..3; mcGlow +0x190 + 16·index, the manager's defaults: the files' `m_ambientHeadlightColors_<n>`
  are not read), sizes `m_headLightStarSizeAmbient` / `…GlowSizeAmbient`;
- the beacons (bit 4): FUN_00255458(1.0, 0, 0, 0, manager, light × Ry(clock · 15) × car, colour, 1, 3, flag).
Details (2026-12-06): the indicators FUN_002560A8 take colour DAT_006B9D50 = (0.8, 0.6, 0.1, 1) (set at the traffic
init 0x22DBE0) and size DAT_00615814 = 0.35; the headlight tints at mcGlow +0x190 are the manager constructor's (1,
0.9, 0.85), (0.69, 0.69, 1), (0.55, 0.55, 0.42), (1, 1, 1), with sizes × 0.75, +0xA8 0.04 and the facing cut 0.4; the
tail / brake records use +0xA8 0.01 / 0.02. **+0x152** (FUN_00226650(car, braking), from the driving step with the
braking flag of FUN_00225750): +0x154 counts the frames braking in a row up to 8 and bit 3 is set at 8; bits 1 / 2
follow the lane change (+0x158 = 2 / 3); while changing lanes the blink counter +0x153 adds DAT_006157C8 = (int)(frame
dt · 750) (FUN_0021C4A0) and bit 0 toggles each time it passes 255 (FUN_0021DBC8). FUN_00226BD0 sets bits 1 and 2
(hazards, the same blink) for a car whose damage +0x157 reached 127 and whose update level is below 4. The `.type`
models' tags are their `bonetag` block (bone index into the `.skel`); the exporter writes the `glow_*` ones under
`extras.mc3.exhaust` with a `<tag>_<letter>` key for a suffixed bone name. Ported (`glow::TrafficLamps`,
`CityTraffic::lamp_cars`, `traffic.rs` lamp state) with the occluder half of the gate: the car's sphere is its
position (vt+0x10 of the car's +0x10 object, vtable 0x624F20 → 0x5BB170 = car +0x64, the translation of the 3×4 matrix
at +0x40) with the pool's radius +0x270 (vt+0x14, 0x5BB178); the frustum half FUN_0039C5C0 only removes lamps that are
off screen anyway, and the mirror view's flag 0x40 is not used. Ported 2026-12-07 for the races' standing controlled ambients (GU-72): the hazards and the +0xB4 → +4 → +0x82 skip. Both come from
the race's controlled ambients (race.md "Controlled ambients"): car +0xB4 is the scripted slot, its +4 the record,
whose +0x82 is `Parked` (a parked car shows no tail lights), and a `Wrecked` record's slot reset sets +0x157 = 127
(FUN_0022A838), which turns the hazards on.

## Traffic manager set-up (traced 2026-12-02)

FUN_0021A9F8 builds the traffic manager:
- a 0x28-byte helper (FUN_0022EEE0 / FUN_0022F020) at +0x11C, FUN_00216678 → +0x124, FUN_0021C1A0;
- **FUN_0021AC08 loads the density** into the embedded object at manager +0x38 and makes one vehicle pool per row
  with a positive pool size: a 0x6C0-byte pool (constructor FUN_0021E7D0) filled by FUN_0021F810(pool, name, pool
  size) (name copied to pool +0x2C, the model / tune loaded by FUN_0021F728, the instances by FUN_00220B10 and
  FUN_0021F988); the pools go in the array at +0x30 (count +0x34), and +300 sums the pool sizes. A rowless density
  makes a single pool of 300 `va_civic_sh` (string 0x6400E5);
- when traffic is enabled (`DAT_0061B170 + 0x38` ≠ 0; otherwise +300 = 0), one 0x230-byte **vehicle slot** per pooled
  vehicle (constructor FUN_002234A8; array +0x130), each bound to its pool by FUN_00224230(slot, pool, 0, index);
- FUN_002195D0(+0xAC, byte +0x44), FUN_0021DBE8, and +0x13C = total / 30 + 1.

**Named picks.** FUN_00230980(density, large, small, out name) picks a row with the simulation LCG DAT_006D5550
(`(seed >> 16) & 0x7FFF`, uniform, the area weights unused): both flags → [`Large` start, count); large only →
[`Large` start, `Small` start or count); small only → [`Small` start, count); neither → the row whose name matches
`out`. Its manager wrapper FUN_0021B1C8 is called once, from 0x3D0840 (flags from a tune). FUN_0021C8E8 (pushing
nearby traffic away from the player, using car +0x1F4..+0x228) is the Roar ability, not the spawner.

**The manager is packed data.** Its vtable 0x624D08 (slot +0x10 = the set-up above) and the fixup FUN_0021E090
(rebasing +0x0C, +0x30, +0x11C..+0x128, the pool array and the 0x230-byte slots at +0x130) show that the object is
the root of `resources/city/<city>_traffic.pck` (tag 0x79FC60; Tokyo 0xB7EF40 with its packer offset). Its fields in
all four cities: +0x60 10.0 (f32, metres per spawn position, below), +0x64 25, **+0x68 1000, +0x6C 56, +0x70 76,
+0x74 50, +0x78 40, +0x7C 30** (the active-car limits), +0x9C 2 (spawn attempts per frame), +0xA0 25, +0xA4 50.0 (f32);
+0x44 = the area count (Atlanta 7, Detroit 6, San Diego 6, Tokyo 1); +300 (pool total) Atlanta 51, Detroit 51,
San Diego 48, Tokyo 33; +0x13C 2.

## Per-frame spawning (traced 2026-12-02)

**FUN_0021C4A0** (per frame; skipped when +0x144 is set or there are no pooled cars): sets +0x80 = 0, +0x84 = the
pool total and +0x88 = half of it, then FUN_0021C240 (twice, over the slot array and the +0x20 list) and
FUN_0021C3B0 count / update the active cars. The limit is +0x68 + 4 × (DAT_00619B10 +0x50 − 1) (+0x70 + … when
DAT_00619B10 +0x08 = 2), or +0x78 (+0x7C) when FUN_004B7218 is true. While +0x80 is below it, FUN_0021B6C8 runs
with the attempt count +100 (= +0x9C, copied after each frame).

**FUN_0021B6C8** walks the road list of the graph's +0x5C object (+0x18, count +0x1C) from the cursor +0xAC (up
to +0xB0 + 1 roads per call). Per road: **FUN_0021AFE0** picks the pool, then **FUN_0021B980** tries to place a car.

**Pool pick FUN_0021B070(manager, area = road byte +0x00, pool count):** for each pool with weight
w = density weight[area][pool] > 0 (FUN_00230CE8; 1.0 when no density is loaded), the score is
w − (pool +0x5C → +6 − +4) / +0x80 (that type's share of the active cars); the best score above −FLT_MAX wins if
FUN_00220BB8 says the pool has a free car. Otherwise FUN_0021AFE0 takes the pool with the most free cars (+4).

**Road placement FUN_0021B980(manager, pool, road, flag):** rejects roads whose +0x28 − +0x24 is under twice
the player's +0x268; starts at a random edge of the road (`rand % (edges + 1)`, LCG DAT_006D5550) or the stored
+0xC0 / +0xBC, and walks the road's edges (+0x2C): skips edges with flag bit 2 (+0x12); on road kinds 4 / 5
skips edges with a left lane but no right lane; requires **edge +0x06 × 0.1 < edge length (+0x08 × 0.1) ×
road +0x20** (0.08 per metre, FUN_005041F0: edge +0x06 is a run-time car count × 10, 0 in the file). FUN_0021BC88
then picks a curve parameter between 0.1 and 0.9 (narrowed to 0.5 when the ends are seen by the views), stepping
by (0.9 − 0.1) / (length / +0x60 + 1) from a random start, and FUN_0021B308 places the car; FUN_0021C6B0 starts it
with a random byte (`rand % 256`).

**Positions FUN_0021BC88:** when the view test is on (FUN_0021B6C8's flag: the pass's attempts +100 differ from
+0xA0; the pack sets +100 = +0xA0 = 25, so the first pass places up to 25 cars anywhere on the listed roads and the
later passes, +100 = +0x9C = 2, test), the edge's points at t = 0, 1 and 0.5 are tested against every view: a point
counts when it is outside circle 0 (vt+0x20) and inside circle 2 (vt+0x1C); the t = 0 point outside circle 2 moves the
range's start to 0.5, the t = 1 point its end to 0.5; no counted point fails the edge. The parameter starts at
max(rand, start), and up to n = min(length / +0x60 + 1, +0x1A0 = 10) positions are tried, each step adding
(end − start) / n and wrapping past the end to the start. Ported.
**Clearance FUN_0021B308(t, manager, edge, pool):** the point and tangent at t on the edge (FUN_00501EB8 /
FUN_005020E0), then the 3 × 3 cells of the object grid DAT_0061B164 around it (FUN_004FEE28 / FUN_004FEF40); for each
object: traffic (type 2) on the same edge (+0x108) is measured along the edge ((+0xFC − t) / +0x100), traffic whose
other edge (+0x10C) is this one by straight-line distance to its position, other traffic by the swept test
FUN_0023D898 (radius pool +0x268 + manager +0xA4), anything else by straight-line distance; the spot is rejected
when a distance is below pool +0x270 + the object's radius (its +0x20 vt+0x14) + manager +0xA4 (50.0). The swept test FUN_0023D898(a, b, c, d, P, dir, Q, side) is a 2-D rectangle
overlap (corners of each inside the other, then the edges, FUN_0023D3C8) of a box at P with half extents a / 2 along
dir and b / 2 across and one at Q with c / 2 along `side` and d / 2 across; the caller passes a = pool +0x268 +
manager +0xA4, b = pool +0x264 and (c, d) = the object's (e1, e0) = (half length along its forward +0x18, half width), all halved again. A traffic car
behind the spawn point on the same edge always blocks it (the signed distance is negative). Ported.
**Start FUN_0021C6B0(t, manager, slot, pool, edge, random byte):** takes a free car of the pool
(FUN_00220BB8(pool +0x5C, slot)), and FUN_00224748(t, car, edge, byte) puts it on the edge; returns its index
(FUN_0022D970) or −1.

**Car start FUN_00224748(t, car, edge, byte)** (fields of the 0x230-byte traffic car): +0x108 = the edge; the next
edge (+0x10C) is chosen by FUN_00224D70 (start refused when there is none); +0x17A = 0 with probability 0.6, else
1 + `rand % 3` (both from the shared rand DAT_006D5558); FUN_00223A90 / FUN_00224FC8 set up the car for the edge and
pool; +0xFC = t, +0xD4 / +0xE0 = the point and tangent at t (FUN_0022A940), +0x100 = 1 / |tangent| (so t advances by
distance × +0x100 / length), +0xE0 normalised; FUN_00224418 builds the pose: forward (+0x58) = −tangent, side / up
from it, position (+0x64) = the point − tangent × pool +0x298; the car goes into the object grid (FUN_004FF8F0) and
the pool's in-use list (FUN_00220D10); flags cleared, +0xCC = the clock DAT_0070E524, **+0x178 = byte % 8** (one of
the eight `BodyColorTune` colours), +0xC4 = 0, +0xEC = DAT_006B9EBC × 4, then FUN_00224A38.

**Next edge FUN_00224D70:** among the end vertex's outgoing edges (FUN_00501840), skipping flag 0x20 (and flag 0x2
unless car +0xB4 is set), the one with the highest **free capacity** length × 0.1 × road +0x20 (FUN_005041C8) −
edge +0x06 × 0.1 (threshold −FLT_MAX, the first of equals); a single outgoing edge is taken as is; when all are
skipped, the shared seed DAT_006D5550 steps once and the first usable one in order is taken, else the last one tried
(traced 2026-12-07). A refused edge (flag 0x20, or 0x2 without +0xB4) as the car's own edge gives none, so it cannot
start a car.

**Per-frame update.** FUN_0021C240 (twice per frame, over the slot array and the +0x20 list) runs FUN_0021D268 on a
round-robin share (+0xA8 × count) of the cars, FUN_0021C8E8 (Roar), and FUN_0022EBA0: cars with update level
+0xBD < 2 tick every frame; level 2 and levels 3–4 tick in two round-robin groups, at most manager +0x84 (the pool total)
and +0x88 (half of it) cars per frame (0x21C544: FUN_0021C4A0 passes them as FUN_0021C240's stack arguments, which
the wrapper FUN_0022E8C8 hands on as FUN_0022EBA0's 8th / 9th; the cursor becomes one past the last car ticked), each with its own elapsed time (clock − +0xCC). The level (FUN_00224358 →
FUN_0021B1E8) is the band of the car's minimum squared x-z distance to the views (graph +0x5C list) against four
thresholds at DAT_006157C4 +8 → +0x158 / +0x15C / +0x160 / +0x164 (0 nearest .. 4).

**Tick FUN_0022E8F0(dt, ?, car):** +0x148 set → FUN_00226FD8; a car on the graph (edge +0x108, or +0xD0 = 1, or
+0xF8) that can drive (next edge known, not +0x15A, +0x157 < 0x7F) runs FUN_00226EE0 while its speed +0xEC is below
0.1 and FUN_00226C80 otherwise; others FUN_00226C28; then FUN_0022EA50 and the object-grid update.
**Driving step FUN_00226C80(dt, car):** FUN_00227E70; look-ahead FUN_00225450 (obstacle distance and type), the
target speed FUN_00225648, the speed update FUN_00225750(…, +0xC4); the wheel phase +0x14C advances by
speed × dt × pool +0x278 (mod 128) unless flag 0x8 of +0x152; on the graph FUN_00225A08 / FUN_00225C98 move along
the edge (and onto the next) and FUN_00226650 poses the car (+0xD0 = 1: FUN_002258F0 / FUN_002261F0); then
FUN_002276F0 / FUN_00227938 and the sound / render handle (+0x38).

**Driving constants.** The traffic init at 0x22DB30 copies static values (0x6157EC..0x61580C, mph in m/s) to the
globals the driving code reads: DAT_006B9EB0 = 3.0 (gap margin, m), 6B9EB4 = 1.0, 6B9EB8 = 0.2, **6B9EBC = 0.22352
(0.5 mph: speeds below it become 0; a new car starts at 4 × this = 0.894 m/s)**, 6B9EC0 = 44.704 (100 mph),
6B9EC4 = 2.68224 (6 mph/s), **6B9EC8 = −1.78816 (−4 mph/s) and 6B9ECC = −35.7632 (−80 mph/s)**; 0x6157F8 = 20.0 is
not copied there. Derived: DAT_006B7BC8 = −0.5 · 44.704 / −35.7632 = 0.625, DAT_006B7BC0 = 2 √12.7333.
**Braking FUN_00225750(d², dt, car, obstacle):** with an obstacle (+0xC4) of radius r (its vt+0x14) at squared
distance d², a near car (level ≤ 1) within (pool +0x270 + r)² first asks FUN_002297B8 whether to ignore it; otherwise
flag +0x159 = 1, and for a moving car the free gap g = √d² − pool +0x270 − r − 3.0 gives the deceleration
a = −v² / (2 g) when g > 1, else −35.7632; a below −1.78816 is applied (clamped at −35.7632, braking flag set):
v += a · dt, and v < 0.22352 → 0. Gentler decelerations are left to the cruise control below.

**Cruise FUN_00225A08(dt, car, braking flag)** (when the braking step set no flag +0x159): off intersections (road
kind not 1 / 5), when the edge's end vertex, or the next edge's end vertex on the same road, has flag bit 0 (+0x1B),
the car stops at it: gap = x-z distance to the vertex − pool +0x260 − 1.0; when 0 < gap < 20.0 (0x6157F8) and
a = −v² / (2 gap) ≥ −35.7632, v += a · dt (below 0.22352 → 0). Otherwise **target speed** T = (FUN_00223C80) ·
(FUN_00223D40): the edge speed lerped to the next edge's by t, **edge +0x04 × 0.1 m/s** (ordinary roads 20.1 m/s =
45 mph, freeways 29.0 = 65 mph), plus the car's +0xC8 × 10 − 5 (+0xC8 is drawn once per slot in its constructor,
`rand / 32768` from DAT_006D5550, so ±5 m/s per car), times the pool's **`SpeedCoeff`** (+0x8C of the `.vehicle`
tune; 1 when car +0xD0 = 1). Below T − 0.44704 (1 mph) the car accelerates at 2.68224 m/s² up to 44.704; above T it
slows at 1.78816 m/s² (not below 0).
**Advance FUN_00225C98(dt, car):** a stopped car (or one off the graph) sets +0xBE; else t (+0xFC) += v · dt · +0x100.
At t ≥ 1: in a lane change (+0x158 = 2 / 3) the remainder continues on the new lane (scaled by +0x140 / its length,
plus +0x104); otherwise the car moves to the next edge (+0x10C; remainder × +0x140 / its length), picks the one after
(FUN_00224D70) and re-attaches (FUN_00223A90 / FUN_00224FC8); with no next edge it leaves the edge (FUN_002239F0) and
is removed (FUN_0022A828). Then the point and tangent at t are re-evaluated, the heading (+0xE0) is normalise(new point − (old point + old heading · k)) with k = min(dist · old +0x100 ·
(new unit tangent · old heading), L − 1) − L and L = 2 · pool +0x298 (once when towing, +0xF8): a trailing point (ported), and
the turn angle (clamped to ±π/4) × 20.3718 & 0x7F is the wheel steer index +0x150. The transition of a lane change is a cubic of the same kind, so its step takes the same trailing heading and
steer index. **Car pose (FUN_0022AEC8's draw, param 0x20; traced 2026-12-07).** DAT_006B7790 holds 128 (sin, cos)
pairs of i · π / 64 (FUN_002233A0). When the car's view depth +0x160 (|z| of FUN_0039C5C0) is below 75 m
(DAT_006157D4) or it is towed (+0xF8): the root matrix leans by l = speed · sin(+0x150) clamped to ±3,
i = (int)(1.25 l) & 0x7F, rows (C, −S, 0) (S, C, 0) (0, 0, 1) with S = 0.4 sin i, C = 1 − 0.4 (1 − cos i), before
the car matrix (none while +0x150 = 0 or with a physics body +0x148); then the first +0x334 / 2 bones of the left
(`whl_lK`, +0x338) and right (`whl_rK`, +0x34C) wheel lists (FUN_0021F988, K = 0..4) turn about x by the phase
+0x14C (rows (1, 0, 0) (0, c, −s) (0, s, c)), the first of each list also about y by +0x150 (rows (c, 0, −s)
(0, 1, 0) (s, 0, c), FUN_0023E810 multiplying it after the spin), before the bone's matrix. Ported in
`CityTraffic::instance_transforms`. **Node masks (traced 2026-12-21, GU-125).** The near car draws its pose +0xB0
with the node mask +0x2B8 (0x22C454); a far one (75 m or more, no trailer) draws the car matrix alone with +0x2C8
(0x22C484). The pool constructor FUN_0021E7D0 sets the 28 bits of +0x2B8, +0x2C0 and +0x2C8 and clears +0x2B0. The set-up
FUN_0021F988 then clears from +0x2C8 the bone of every `whl_l%d` / `whl_r%d` tag it finds (0x6401F8 / 0x640200,
K = 0..4). It also moves the `drop_shadow` bone out of +0x2B8 / +0x2C8 into +0x2B0, the mask of pass 0x10. FUN_002A7EF8 skips
a sub-mesh whose bone bit (sub-mesh +6) is clear, so **a far traffic car draws no wheels**. Every packed pool of
the four `<city>_traffic.pck` files holds the same masks, for example `va_deliverytruck_a` +0x2B0 0x4, +0x2B8 0xFFFFFFB,
+0x2C8 0xFFFFF0B, and `va_civic_sh` 0x80 / 0xFFFFF7F / 0xFFFFF07. Every other mesh of the 39 road models is on
bone 0, so the single matrix covers it. The 18-wheelers' trailers are on their own bone but always draw near. Ported
2026-12-21: `far_hidden_nodes` and `posed_node` (unit tested); before this change the far wheels drew at rest. **Obstacle FUN_00225648:** keeps the previous obstacle (+0xC4) while FUN_002251B0 still accepts it
(and it is not type 4), else scans the 3 × 3 grid cells for the first object FUN_002251B0 accepts.

**Limits.** DAT_00619B10 is the session: +0x50 the local player count, +0x108 the network-game flag
(FUN_004B7218, audio.md / camera.md), +0x08 a mode (2 selects the +0x70 / +0x7C entries; not identified). So the
active-car limit is 1000 with one player (in effect the pools, 33–51 cars) and 56 with two; 76 / 50 in mode 2;
40 (30 in mode 2) in network games. The race-options density names (`RO_Traffic_Density_*`, FUN_0034BA50) map
0 None, 1 Low, 2 Medium, 3 High, 4 Default; `.rinf` race files carry `AmbientDensity` (parsed at 0x4B8244).

**Race density (traced 2026-12-08).** The race load FUN_003E9FF0 first sets the cap DAT_0061B174 = 4 (5 in a network
session; FUN_0021DD58 → FUN_00502C40, which also runs FUN_00502BB8); the static is 30, the front end's city camera
FUN_00322618 sets 4 too, and frenzy's set-up 10. FUN_00502BB8 lowers each road's +0x20 to cap / 100 when it exceeds
it by more than 0.001 (FUN_00504210). The race constructor FUN_003D1EB0 sets race +0x66C = 0.666 and +0x670 =
FUN_004B9918(3); the `.rac` key `RaceDensity a b` (all 925 shipped races; 25 / 25 and 2 / 2 the most common) sets
+0x66C = FUN_004B97E0(a) (a / 100 for 0 <= a < 100, else 1) and +0x670 = 0 when b is 0, else FUN_004B9918(4).
After the header keys the parser runs vt+0xC8 (FUN_003D8608: each road's edges lose flag 2 unless flag 0x20,
FUN_00504528) and vt+0xC4 (FUN_003D8678): every road's +0x20 = +0x66C, or FUN_004B9820(session +0x0C) when that is
not 4 and the race type is neither autocross 21 nor frenzy 18, then the cap; the peds (FUN_0045E180, `Peds::apply_density`) get
+0x670, or FUN_004B9918(session +0x10) when that is not 4 and the type is not autocross (`traffic::race_ped_density`;
the arcade's +0x10 is `Arcade::ped_option`, the career's the set-up's 4 / 0). FUN_004B9820: 0 → 0, 1 / 4 → 0.01,
2 → 0.02, 3 → 0.04; FUN_004B9918: 0 → 0, 1 → 0.006945, 2 → 0.010415, 3 / 4 → 0.01389. So a regular race's roads
end at min(level, 0.04): 25 % races at 0.04, 2 % races at 0.02. `AmbientRoads` (FUN_003D87D0, parsed later) then
sets its roads to (value / 100) · [0, 0.5, 1, 1.5, 1][session +0x0C] (0x6601E0), capped at FUN_004B9820(option)
unless the option is 4 (5.0), none for option 0; `ClosedRoads` (FUN_003D89A0) sets 0. Entering the front end
(FUN_001BE628) sets every road to FUN_004B9820(3). An arcade race's set-up has the option from MenuCustom or, for
its default, the level of the race record's `AmbientDensity` (frontend.md "MenuCustom"). Ported: `traffic::race_road_density` (`Game::road_density`) and, from 2026-12-22,
the per-road values (`Traffic::apply_race_roads`); open: the peds, the network cap 5.

Two traffic cars in contact have their contact normals flattened as a racer's and a traffic car's are (their own
callback FUN_00227E78; damage.md): `props::ContactHooks`.

## Occupancy (traced 2026-12-02)

FUN_00223A90 (a car joins an edge) adds the car's length 2 · pool +0x268 × 10 to **edge +0x06 (decimetres)** and
the length to **road +0x24** (FUN_00504250); FUN_002239F0 (it leaves) subtracts both, the edge value not below 0
(FUN_00504260). Road +0x28 = the sum of the road's edge lengths × road +0x20 (0.08), recomputed by FUN_00504288 when
+0x20 is set (FUN_005041F0). So the spawner's tests are lengths: a road takes a car only while +0x28 − +0x24 ≥ the
car's length, an edge only while its occupied metres < length × 0.08, and the next edge (FUN_00224D70) is the one
with the most free metres. Ported. On edges with flag 0x10 the look-ahead point is on the car's own cubic (+0x110 ..
+0x13C, FUN_0022A848; FUN_0022A8D0 keeps y for flag 1), the same storage as the lane-change transition: FUN_00224FC8 (called whenever a car takes an edge) copies the edge's own Hermite there with +0x140 = the edge length, so the point is on the edge at t' and the carry-over at an edge's end is (t − 1) · L / the next edge's length.

## Lane changes (traced 2026-12-02)

**Decision FUN_0021D268** (on the manager's round-robin share, +0xA8 = 0.1 of the cars per frame): a car on the
graph (edge +0x108 set, or +0xD0 = 1, or +0xF8 set; checked 2026-12-07: the activation FUN_00229C78 never clears
+0x108 and a stuck or wrecked return keeps it, so physical, stuck and wrecked cars qualify; a change a physical car
starts survives its return, since FUN_00229FC8 / FUN_0022A338 leave +0x158 (written only by the spawns 0x224160 /
0x2249A0, the change's start 0x21AF54 and its end 0x225D18): the attach curve's end then takes the advance's
lane-change branch (FUN_00225C98: +0x158 = 0, t = +0x104 + the remainder · +0x140 / the edge's length) instead of
moving on to the next edge, and its indicator stays lit meanwhile; a car on an attach curve with +0x158 = 0 (a
returned or handed-over car) decides too, from that curve's point +0xD4, parameter +0xFC and +0x100, which
FUN_0022A338 zeroes until the curve's first step) with update level < 3, on an edge without flag 0x10 that has a left (+0x0C) or right (+0x0E) lane, probes
40 m ahead along its heading; FUN_0021D878(80², …) returns an object blocking that point (or none). The car must
change when it is blocked, or when the road is kind 4 / 5 and the edge has a left lane but no right one (a merge).
Then the target parameter is t' = t + (30 + 20 · rand + SpeedFactor · v · manager +0x198 (0.333)) · +0x100 (rand from
DAT_006D5550); only when t' < 1, and for a blocker only when the car's velocity² exceeds the blocker's by at least
100, the left lane is tried (+π/2, edge +0x0C) and then the right (−π/2, +0x0E).
**Attempt FUN_0021D678(angle, t', …):** the probe point is the car's position + the heading rotated by the angle
(FUN_00244F20) × the edge's **+0x0A × 0.1 = 4.0 m (the lane width)**; FUN_00501BD8 finds the edge nearest that
point; FUN_0021D878((6 · pool +0x270)², …) must find nothing there (the target edge and the next one from its end
vertex); then FUN_0021AF18 sets **+0x158 = 2 (left) or 3 (right)** and counts the change (manager +0x110), and
FUN_0022A428 leaves the old edge, takes the new one, picks its next edge (FUN_00224D70; none → the car is removed),
builds a transition from the car's point / heading to the new edge's point and tangent at t' (FUN_0022A590), and
sets +0x104 = t', +0xFC = 0. While +0x158 is 2 / 3 the advance (FUN_00225C98) runs along the transition (scaled by
+0x140) and lands on the new edge at +0x104. **Transition FUN_0022A590:** a cubic Hermite from the car's point P0 (+0x110) to the new edge's point P1 at t', with
L = |P0 − P1| (+0x140); the start tangent is the heading × 0.5 L, or, when heading · the new tangent < −0.7071, the new
tangent rotated by 2.356 rad (FUN_00244F20) × 0.707 L; the end tangent is the new tangent × L; coefficients +0x128 /
+0x134 as for the edges. **Clearance FUN_0021D878(r², manager, car, point, edge, next):** a traffic car (type 2) other
than the asker within r of the point blocks when its chain (edge, next edge, then the single exit of each end vertex,
5 entries) shares an edge with the chain of (edge, next). Ported in `mc3::traffic`, with the nearest-edge search FUN_00501BD8
(`RoadGraph::nearest_edge`: the routing cell's roads, at most 32; each edge as the straight segment between its
vertices, distance to the end vertex beyond either end, else the x-z cross product with (end − start) / the stored
length).

## Update levels (traced 2026-12-02)

DAT_006157C4 is a 12-byte holder (constructor FUN_0021DE70) whose +8 is the traffic manager (the game loops call
FUN_0021C4A0 on it), so FUN_0021B1E8's thresholds are the packed manager's **+0x158..+0x164 = 2500, 10000, 40000,
50625** (squared metres: 50, 100, 200, 225 m; all four cities), against the minimum squared x-z distance to the views'
positions: level 0 below 50 m … 4 beyond 225 m. Manager +0xA8 = 0.1 (the share of cars FUN_0021D268 visits per frame)
and +0x13C = total / 30 + 1 at load (2 in the pack). FUN_0022EBA0 ticks levels 0–1 every frame and levels 2 and 3–4 in
two round-robin groups (cursors +0x8C / +0x90) with per-frame limits.

## Views (traced 2026-12-13)

The graph's +0x5C object has 8 view regions; their count +0x14 is the local player count: FUN_00519900 (the players'
set-up) creates the players and calls FUN_00502CC0(graph, FUN_004B7138()) (+0x5C → +0x14 = DAT_00619B10 +0x4C), and
each player's update sets view `player +116`, its index (stored at 0x511308), from its own car. Every traffic test
runs over those views: the update level is the band of the minimum distance to the views' positions (FUN_0021B1E8);
the full rebuild lists a road whose circle overlaps circle 0 of any view (FUN_005004E0: vt+0x18 false for one);
FUN_00500618 sets each view's flag from its own player's nearest road (FUN_00514528(i), skipped when
FUN_0051A060(DAT_0061B1E0, i) is false) and FUN_00500218 tests a road against each view whose flag matches the road's
kind, listing it when it overlaps circle 1 of one of them; FUN_0021BC88 counts each end / middle point that is outside
circle 0 of every view once per view whose circle 2 holds it (a view missing the t = 0 or t = 1 point narrows the
range), fails the edge with no count, and, unless all 3 × views points counted on an edge without flag 0x10, tests each
position too: outside every circle 0 and inside some circle 2, running the clearance FUN_0021B308 once per such view
(the `iVar6 == 2 && count == 0` branch to 0.25..0.75 is unreachable, the count having just been raised); the despawn
FUN_0022EA50 takes a car out only outside circle 2 of every view. Ported (`TrafficView`, `CityTraffic::tick`).

## Obstacles (traced 2026-12-02)

**FUN_00226730** (look-ahead point): s = max(5, DAT_006B9ED0 · v), DAT_006B9ED0 = DAT_006B7BC8 = 0.625 (set at
0x22DCF0); t' = t + s · +0x100; within the edge (t' ≤ 1) and without edge flag 0x10 the point is +0xD4 + s · heading
(+0xE0); flag 0x10 hands over to FUN_0022A848 (flag 1 clear) / FUN_0022A8D0; past the end the point is on the next edge
(or, during a lane change, +0x108) at (t' − 1) · +0x140 / that edge's length (+ +0x104), clamped to 1 (FUN_00501EB8,
or FUN_00501FE8 for edges with flag 1). Cars with +0xD0 = 1 aim at their +0xB4 object's point.
**FUN_00226730 for a path car** (2026-12-13): with +0xD0 = 1 and a slot record +0xB4 whose path cursor (+0x0C) is
not done (FUN_0022E770: a `StartToEndPath` cursor +4 at or past the record's node count +0xA4; other motions never
end), the point is the car's position + s towards the cursor's node (FUN_0022E700: record +0xA0 + 12 · cursor), else
the position + s along the heading +0xE0. Ported for the race's controlled ambients (`tick_scripted`).
**FUN_00225450** (look-ahead): the direction is normalised in 3-D (FUN_00226730's point − the car's position +0xD4); the
corridor half-width w = pool +0x264 + 0.2 (DAT_006B9EB8); the range L = 3.0 + pool +0x260 + v² / (2 · 35.7632) + 5,
capped at 40, and the grid is searched along the direction (FUN_004FF1D8 beyond 20 m, else FUN_004FF370 around the
car). **FUN_00225648** keeps the last obstacle (+0xC4) while still accepted, else takes the accepted object with the
smallest distance, starting from L². **FUN_002251B0(w, car, dir, object, best):** objects of type 3 are ignored (type
4 only counts with car +0xB4's +4 → +0x84 set); the object must be within 5 m in height, ahead (f = (dx, dz) · dir > 0)
with f² < best, and laterally within w + |dir · side| · e0 + |dir × side| · e1, where the object's +0x18 axis
is its forward and (radius, e0, e1) come from its vt+0x14 (traffic car 0x5BB238: e0 = +0x264 half width, e1 = +0x268
half length, returns +0x270); then best = f².
The braking step uses that f and the radius.

**Traffic cars** (vtable 0x624F48): vt+0x0C 0x5BB220 (the matrix at +0x40), vt+0x10 FUN_0022AB50 (the body's velocity
when +0x148 is set, else heading +0xE0 × speed +0xEC), vt+0x14 0x5BB238, vt+0x18 0x5BB228 (the pool's +0x270),
vt+0x20 0x5BB268 (type 2).

**The player car** is a grid object of type 0 (its +0x0C vtable 0x634AC8: vt+0x20 0x5E5BD0 returns 0) whose
vt+0x14 (0x51B8A8) returns the car bound's radius (+0x38) and writes (AABB max x, AABB max z), i.e. half width and
half length, from FUN_0025D950 (radius 1 without a vehicle). Ported: the bound's max and radius are exported in
`vehicles/<vp>.physics.json` (350Z: 0.905, 2.130, radius 2.259) and the traffic sees the player car as an obstacle
and in the spawn clearance.

**Other grid objects.** FUN_004FF8F0 also inserts the **train segments** (FUN_00213538; the grid object is the segment's
+0x14 sub-object, its vtable 0x624BA8 at segment +0x20): vt+0x20 = 0x5BA500 returns **type 5**, so traffic treats
trains as obstacles (only type 3 is skipped, type 4 conditionally); vt+0x14 → FUN_002148C0 writes (train type +0xF4,
train type +0xF0) and returns the segment's radius (vt+0x14 of segment +0x10). The objects inserted at 0x4036BC
(FUN_00403450, in the opponent-AI code beside the opponent route set-up FUN_0040ED98: **opponent racers**) and at
0x45F6DC / 0x460ACC (FUN_0045F538 / FUN_00460988, in the pedestrian code of peds.md: **pedestrians**) are the other
grid members. The segment's radius slot (vtable 0x624BD0 +0x14 = 0x5BA5C0)
returns segment +0x3C, the half length; the train type's +0xF4 / +0xF0 are half the bound's x / z extents (trains.md),
so a carriage is (half width, half length, radius = half length). Trains are ported as traffic obstacles; opponents and
pedestrians will join when they are ported (AI-03, AI-05).

## Spawn road lists (the graph's +0x5C object, traced 2026-12-02)

The object (constructor FUN_004FFB80, vtable 0x634930) holds 8 **view regions** at +0x10 (0xC each, constructor
FUN_00500D78, vtable 0x634968; count +0x14) and one road list per view at +0x18 (8 bytes: pointer, u16 count,
u16 capacity 100). A region owns 3 circles {x, z, r} (+4 → 36 bytes); its vt+0x18 (0x501200) returns 1 when a
circle of radius R at (x, z) lies outside circle i ((r_i + R)² < distance²), vt+0x14 (0x501190) tests a point
against circle i shrunk by R, vt+0x1C (0x501260) a point inside circle i, and vt+0x10 (0x501160) = "overlaps
circle 1". The list is rebuilt incrementally: FUN_00500930 walks the roads from the cursor +4 to the count +6, at
most +0x1C per call, and FUN_00500B10 adds a road when its **bounding circle** (FUN_005A0A68: the box of the road's
points, centre (x, z), radius half the box diagonal) overlaps circle 1 of any view (FUN_00500A30 appends the road).
That incremental walk (FUN_00500930 / FUN_00500B10) is **not the traffic's**: its only caller is the pedestrian
manager (FUN_00469700, from FUN_0045E880), on its own instance of the class, which is packed data (the fixups
FUN_00469450.. rebase its pointers), and its +0 holds the per-road shape records (0x28 bytes: up to 16 u16 point
indices, the count at +0x20, into a vec3 array, FUN_005A09C8 / FUN_005A0A68). The graph's own instance
(FUN_004FFB80(obj, 0) at 0x501600) has +0 = 0, which FUN_00500070 / FUN_00500218 read as a filter mode, and only one
list (list 0, +0x18, grown by 8 when full, FUN_00500348). Its vtable 0x634930: vt+0xC FUN_005004E0, the **full
rebuild** (the list emptied, then every road of kind 0 / 4 / 5 whose bounding circle, road +0x08 centre and +0x18
radius, overlaps circle 0 of a view); vt+0x10 FUN_005000B0 → vt+0x18 FUN_005000D8, the **incremental scan**, run on
even counts of the graph update's counter +0x60 (FUN_00502CD0, after the signals): vt+0x14 FUN_00500618 sets each
view's flag +4+i (the player car's nearest road, FUN_00505750 with radius FLT_MAX DAT_0066DE88, is of kind 4 / 5; the
grid's cell count +0x30 must be non-zero); the scan restarts when its cursor +0x28 has passed the last road; then up
to +0x30 = 14 roads (tested ones) from the cursor: a road of kind 0 / 4 / 5 (FUN_00500070) is tested against a view
only when its kind matches the view's flag (vt+0x1C FUN_00500218), the test being the region's vt+8 → vt+0x10: the
road's bounding circle overlaps circle 1; a hit is listed when it has room (FUN_00504150: road +0x28 − +0x24 ≥ 2.75,
or, with +0x24 = 0, the accumulator DAT_0061B190 gathers +0x28 and lists the road each time it reaches 2.75). FUN_004FFF60 restarts the scan (+0x28 = 0, +0x2C + 1, the lists cleared by FUN_00500430); FUN_004FFF40 reports a
pass complete once +0x28 reaches the graph's +0x28. **The spawner FUN_0021B6C8(manager, count +100, +100 = +0xA0)**
runs the full rebuild when its flag is set (the first pass), returns while the list is empty (FUN_00500030), then
walks the list from its cursor (+0xAC) to at most cursor + +0xB0 (3) + 1, while it has placed fewer than the count
(each road: FUN_0021AFE0's pool, FUN_0021B980's placement, the area's pool noted at +0xC8 + 4 · area; the per-call
limit +0x108 = 60 against +0xB8, which is zeroed and never counted, never stops it; the step flags DAT_00640118 are
all 1); the cursor becomes the furthest road reached. When the scan's pass is complete, a walk that has reached the
list's end starts over (FUN_00219710: cursor 0, +0xB4 + 1), and with +0xB4 > 0 the walk starts over again (+0xB4 = 1)
and so does the scan (FUN_004FFF60). Ported (`traffic::spawn`, `scan_roads`, `rebuild_list`). FUN_0021B1E8's
update levels measure the distance to the views' positions. The radii come from FUN_00500E88(r0, r1, r2): defaults (FUN_00500E50) 175 / 275 / 350 m, an alternate preset (FUN_00500F18) 60 / 150 / 206.25 with circles 1 / 2 at z −56.25; FUN_00500FB0 stores region +8 and re-centres circles 1 / 2 at z = −1.5 × +8 (0x61B16C) (a look-ahead); the traffic manager zeroes a view's radii at 0x21DD38. **Despawn FUN_0022EA50:** a car (not +0xD0 = 1, FUN_0024A1B8 true) outside circle 2 (circle 1 when +0x15A) of every view is removed (FUN_0021DB68). Each circle's local (x, z) is placed by the view's 4 × 3 matrix (FUN_00501080: x · row 0 + z · row 2 +
translation), so circles 1 / 2 are 1.5 · +8 ahead (local −z). The per-frame update FUN_00502D98 → FUN_004FFFF8 sets
view 0 with +8 = 50 (0x317EA4, also 0x5122C0; 75 m ahead). FUN_00502D78 → FUN_004FFE88 sets every view's radii:
145 / 175 / 210, 125 / 175 / 310 or 55 / 105 / 120 at 0x33CE34.. (by the session's city index when a mode's +4 is 7),
45 / 95 / 100 and 135 / 175 / 210 at 0x348F9C / 0x348FCC. The player's update (0x512274..0x5122C0) puts the player object in
the grid and sets view `player +116` with the car's matrix (FUN_0051B808) and +8 = the vehicle's speed (+0x14 → +4 →
+0xB0, m/s; 50 without a vehicle), so the spawn / despawn circles lie 1.5 s of travel ahead of the car. The presets are set from frontend menus (the arcade / host-game screen 0x33CB00: 145 / 175 / 210, 125 / 175 / 310
or 55 / 105 / 120 by the session's first field; the career screen 0x348EA8: 45 / 95 / 100 or 135 / 175 / 210), only
while DAT_00619968 +4 = 7. The graph's reset FUN_005026A0 (from the game-loop set-up FUN_001A3AA8) resets every
signal controller (FUN_005071B0) and every view to the defaults (FUN_004FFF90 → FUN_004FFE28 → FUN_00500E50), so a
session starts with 175 / 275 / 350 m.

## Pool sizes (FUN_0021F988, traced 2026-12-02)

The pool (0x6C0 bytes) is the `vehicle` tune object (fields +0x68..+0x25C as listed above) plus run-time data. Its
category +0x294 comes from the name (FUN_0021F728): `bus` 1, `taxi` 2, `truck` 3, `ambulance` 4, `fire` 5,
`18wheeler` 6, else 0. FUN_0021F988 builds the instances and, from the collision bound's box (bound +0x08 min,
+0x14 max, via +0x698): +0x25C = max z, **+0x260 = −min z** (the front overhang; cars face −z), +0x264 = half width,
**+0x268 = half length**, +0x26C = height, +0x274 / **+0x270 = √(half length² + half width²)** (the radius used by
the spawn clearance and the braking gap); category 6 with a trailer: +0x270 × 1.5, +0x25C × 2.5. The bone
tags `whl_l0..4` / `whl_r0..4` (FUN_0021F888 looks the name up in the `.type`'s `bonetag` block, type +0x80; corrected
2026-12-14: every traffic model has them, e.g. `va_cop_a`'s `whl_l0 3` is its bone `whl_0`) fill +0x36C..: the left
list's bones at +0x36C + 0x18·k, the right's at +0x378 + 0x18·k (L0, R0, L1, R1, …; the bone matrix's translation
+0x24), +0x334 counting both; **+0x298 = −z of the first** (the offset from the curve point back to the model
origin) and +0x278 = 128 / (2π · its y) when that is non-zero (the wheel phase per metre). The packed civic's wheels
are its tags' bones. **The game runs this set-up only for a race's controlled ambients** (FUN_0021A678 →
FUN_0021A510: per density row used by its records, a pool FUN_0021E7D0 + FUN_0021F810(pool, name, 0) when the row has
none, the instances FUN_00220B10, and FUN_0021F988(pool, count) when +0x60 is clear; ported 2026-12-14,
`TrafficModel::load(…, runtime)`, with the archetype and FUN_00222498 below). For the density's own pools the traffic start (0x1BDDF4..) creates
the holder (FUN_0021DE00), loads `<city>_traffic.pck` with `Pck_LoadFile` and its fixup only (FUN_0021DF38 →
FUN_0021E280 → FUN_0021E090), and nothing calls the manager's vt+0x10 (FUN_0021A9F8, the density / tune reader:
the packer's path). The packed pools hold every field: e.g. `va_civic_sh` +0x298 = 1.362, +0x278 = 66.42, wheels
+0x36C = (∓0.726, 0.307, −1.362), (∓0.73, 0.307, 1.368). The port reads +0x8C / +0x298 / +0x278 from the pack
(`mc3_assets::traffic::packed_pools`).

## Engine

`mc3::traffic::CityTraffic` loads the variant's density, the pooled `va_*` models, bounds and tunes, runs the signal
cycle and the spawner / driving above at 60 Hz around the player car (or the fly camera), and draws each pool as one
model with a slot per car. Interim choices: GU-38.

## Open

Session +0x08, how the race density option / `AmbientDensity` scale the spawner, the per-frame driving (speed, lane
changes, signals, avoidance; DAT_006B9EBC; the slot state machine FUN_00230330: states 1 → 2 / 3, 3 → 4 / 6,
6 → 7 / 9), the engine port of the spawner (AI-02) and the ped system (X-11); `va_bus_t`'s missing tune; the ambient shaders'
rendering (R-13).

## Traffic sounds (traced and ported 2026-12-07, `traffic_sound.rs`; A-05 / AI-02)

The traffic's voices live in six slots of the sound manager DAT_006157C0 (0xA0 bytes, vtable 0x624CA8; made by
FUN_00216678 → FUN_002166F0 at the traffic set-up, freed by FUN_002166B0): +4 the view count, +8 two view entries
(0x28 bytes: +4 the listener (camera) position, +0x10 the player car's position, +0x1C its velocity; FUN_002169A0
adds one per local player from the player update, 0x5122CC / 0x512A90), +0xC the six slots (0x54 bytes,
FUN_00214C88, vtable 0x624CB8), +0x18 a separate voice for the nearest entry of the list +0x1C (+0x9C entries; not
traced further).

- **Per frame (FUN_00216DB8, from the traffic update 0x21C684).** Every slot with a car updates (FUN_00215070). Then,
  per view, the object grid around the listener (FUN_004FEE28 / FUN_004FF758: the 3 × 3 cells about it) gives up to
  32 traffic objects (type 2) not already in a slot (FUN_00216AA8), sorted by squared distance to the listener
  (FUN_00431C70, comparator 0x216D60). The slots are then filled in order: a free slot takes the next candidate
  (FUN_00215F40); a slot whose car is quiet (FUN_00216600: its horn and skid voices idle and no impact playing) gives
  way to a candidate nearer than its car (FUN_00215E70 stops its voices, then FUN_00215F40). Each slot keeps the view
  nearest its car (+8, FUN_002173E0). The loop ends after 6 slots or once 3 slots were filled or found quiet (s6 at
  0x21720C / 0x21725C, the test at 0x217398): while the first three slots hold quiet cars the later ones are not
  reached, so their views stay clear and the next update lets their cars go once their horn and drive are idle. The
  grid window (FUN_004FF758) is the listener's cell ± 1, one more toward the view velocity's dominant axis (−x below
  −0.7071, else +x above 0.7071, else −z below −0.7071, else +z, so +z at rest), the low ends clamped at 0 and, only
  when the low end was not clamped, the high end at the grid's last column / row (not ported: no traffic there).
  Out of the grid no candidates come, but a slot keeps its car object (a pooled car that leaves and is placed again
  stays in its slot). The contact callback past 1000 N·s or struck (FUN_00216AD8) and the damage bits
  (FUN_00229310 → FUN_00216BE0, +0x14 = 1, not read by the slot code) bind an unslotted car to the first free slot
  with its nearest view.
- **Binding a car (FUN_00215F40(slot, car)).** The old voices are freed. Outside game mode 3, from the car's pool
  (`.vehicle`, the names prefixed with the city's sound bank, `%s:%s` at 0x63FFAE, FUN_00208448), each 3-D voice
  (FUN_0044B008, 0x74 bytes) gets the block's inner / outer radius (FUN_0044BC80), volume (FUN_0044A638), position
  (FUN_0044BD40), flags +0x70 |= 8 (the horn |= 0x108), the group DAT_00619318 +0x30 (FUN_0044A868) and a rolloff
  (FUN_00215EF8 → FUN_0044BCD8; 1.0 in mode 3):
  `SoundHornLoop` (+0x190) at slot +0x48: radii +0x1B4 / +0x1B8, volume +0x1B0, pitch 0.7 + 0.4 · rand (DAT_006D5558),
  rolloff +0x1BC; `SoundDrive` (+0x9C) at +0x38: radii +0xC8 / +0xCC, volume 1, rolloff 2, its `Volume` / `Pitch`
  curves (+0xD0 / +0xD4) into the slot's curve holders +0x1C / +0x18; `SoundSkid` (+0x1C0, no bank prefix) at +0x4C
  with the drive's radii; `SoundWhoosh` (+0xD8) at +0x40: radii +0x104 / +0x108, rolloff 3.5, curves +0x10C / +0x110
  → +0x24 / +0x20; `SoundMusic` (+0x114) at +0x3C only when rand ≤ `SoundMusicChance` (+0x18C): radii +0x140 /
  +0x144, rolloff 2, curves +0x148 / +0x14C → +0x28 / +0x2C; `SoundSqueal` (+0x150) at +0x44: radii +0x17C / +0x180,
  rolloff 4, curves +0x184 / +0x188 → +0x30 / +0x34. Each block's `Flag`, `MinVelocity`, `MaxVelocity` sit at its
  start + 0x20 / +0x24 / +0x28 (drive +0xBC / +0xC0 / +0xC4).
- **Curves** (FUN_00204930 holders over the packed curve blocks): each valid `SeriesK` is one quadratic through its
  three points (segment 0x24 bytes: X0, Y0, X1, Y1, X2, Y2 and the coefficients a, b, c, e.g. `va_civic_sh`'s drive
  volume −0.5051 / 1.0051 / 0.5 through (0, 0.5), (0.45, 0.85), (1, 1)); the value at t is the first segment with
  t ≤ X2 (FUN_00204AA8), a t² + b t + c, or 1 past them all (FUN_00204BE8). Pitch is that value (FUN_00204A20);
  volume is it rescaled by the block's Y range and clamped to 0..1 (FUN_00204A40 → FUN_00204A80); every shipped
  block has MinX / MinY 0 and MaxX / MaxY 1.
- **Slot update (FUN_00215070).** A slot whose car left (+8 cleared by the manager) stops once its horn and drive are
  idle. Otherwise, in order:
  - **Horn (FUN_00215798)**, not for a parked scripted car (FUN_002239C8: car +0xB4 → +4 → +0x82): when the view's
    player car moves faster than 30 m/s, the car lies ahead along its z row (d = car − player in x / z, d · z > 0 and
    (d · z)² > 0.9604 · |d|² · |z|²) and within the lateral reach |d × v̂| < |v̂ · z| · e.x + (1 − |v̂ · z|) · e.y + 20
    (e the car's extents, instance vt+0x14), the horn timer +0xC is set to 2 s. While it runs it counts down by dt
    with the voice at the car; at 0 the voice stops; when just set and the voice is idle it starts (radii, volume).
  - **Skid (FUN_00215B70)**: a physical car with a skidding wheel (+0x10 of a wheel object) and body speed v > 1 m/s
    plays it with volume `SoundSkidVolumeMin` + (`Max` − `Min`) · min(1, v · `SoundSkidVolumeScale`) and pitch
    `SoundSkidPitchMin` + (`Max` − `Min`) · min(1, v · `SoundSkidPitchScale`) (+0x1E0..+0x1F4); otherwise it stops.
  - **Drive, music, whoosh, squeal (FUN_00215138)**: at the car; a wrecked (+0x157 ≥ 0x7F) or stuck (+0x15A) car
    stops its drive and skid and the slot's other voices (FUN_00214FC8). For drive, music and squeal, t =
    (mph − `MinVelocity`) / (`MaxVelocity` − `MinVelocity`) clamped, with mph = 2.2369 × the car's speed +0xEC when
    the block's `Flag` is set, else the view's player car speed; volume and pitch from the block's curves; drive and
    music start (if idle) unless parked; squeal plays while its volume > 0.005 and stops otherwise. The whoosh's t =
    1 − (250 − |2.2369 · |player velocity − car velocity||) / 250, clamped (the closing speed in mph over 250), sets
    its volume (its pitch curve is not used) and starts it; without a view it stops.
  - **Impact (FUN_00215D90)**: the slot's impact voice +0x50 (the pool's audImpact +0x6B0, struck by the contact
    callback, hit(3 · j)) is placed at the car and updated (vt+0x10); once done (vt+0x1C false) the slot lets it go.
- DAT_006157B8..BD (one byte per voice: drive, music, whoosh, squeal, skid, horn) disable a voice's start; nothing
  sets them (debug).
- **Port** (`traffic_sound.rs`, `GameAudio::update_traffic`): the slots, binding, the horn, skid, drive, music,
  whoosh and squeal from the packed pools (`PoolSounds`; the tune files give the same curves, but Tokyo's `va_bus_t`
  has no tune and no voice names), played in group 8 `Traffic` (`Traffic.Volume` × the SFX option) at the nearest
  listener with each voice's radii and rolloff, Doppler (flag 8; the horn's 0x100 × 0.125) and the pan re-sent each
  frame. A view per local player (at most two): the camera, the car's position and body velocity. The impact: the
  pool's audImpact (+0x6B0, pack tag 0x7AED60; its data +0x04 as the car packs': `ExplodeSound` +0x04, `ScrapeSound`
  +0x24, three 0x34-byte tiers via +0x44, the tune's `ImpactSound` block) is one runtime per pool shared by its cars
  (`impact_sound::ImpactSound`); FUN_00214F48 stores it in the slot (+0x50, kept when the slot binds another car) and
  strikes it with 3 · j, not scraping (vt+0x18 FUN_0044E628(force, obj, scraping)); its still-playing test (vt+0x1C
  FUN_0044EA90) is "a tier voice has a sound", which the port reads back from the audio (so with the audio off a
  slot lets its impact go the frame after it played). Its voices were fixed up by FUN_0044AFC0 into the default group
  DAT_0061932C, the `Default` group FUN_002064F8 makes (category 0, SFX; not one of the mix-event groups), so they play
  at `Default.Volume` × the SFX option with the tier's near / far and the default rolloff 2.
- **Emergency vehicles' siren** (the manager's +0x18 voice; traced, checked and ported 2026-12-22, `traffic_sound::Siren`).
  FUN_00209A80's siren (audio.md "Siren": `Sirens_Helicopt:SIREN`, the bank loaded with every city, FUN_001BDB10), in the
  `Traffic` group. Its data (+0x14) is packed the same in the four cities: volume 1, `ReverbClosest` 0.2, `ReverbFurthest`
  0.8, distances 30 / 125; flags 0x108, rolloff 2.
  - A car's set-up FUN_00223810 puts it on the list +0x1C (count +0x9C, FUN_00216A40) when its pool has police lights
    (+0x680, the `glow_coplight` tags; 0 in every packed pool, so only a race's own vehicles), it is not `Parked`, and the
    pool's name contains neither `va_flat` nor `va_life` (0x6406F4 / 0x6406FC). Cars never leave the list until FUN_00216CD0.
  - FUN_00216DB8: while the voice's gain (+0x60) is below 0.005, +0x10 becomes the listed car nearest the first view, the
    held one kept unless another is nearer; the voice is switched on and follows that car.
  - 137 shipped races place such a car. Read from PCSX2 memory in three races (5 listed cars, 2 parked ones not listed; the
    nearest held; the voice on with these values); the sound itself was not compared by ear.
- **Voices of a race's own vehicles** (ported 2026-12-22): a pool built at run time reads its `.vehicle` file (FUN_0021F988 →
  FUN_0055F3D8) and makes its audImpact (+0x6B0), so these cars have drive, horn, skid and impact voices like the packed ones
  (in PCSX2's memory `va_cop_s` holds `A_VEH_MUSCLE`). `VehicleTune::pool_sounds`; a test compares the files with every packed
  pool of the four cities.

## Physical traffic cars (traced 2026-12-07; V-07)

A traffic car is a level instance (its +0x30 sub-object, vtable 0x624E78, which carries an offset word at +8, so its
slots sit 8 above the prop class's: +0x68 = FUN_004DF4A8, +0x78 = FUN_004DF520 the impulse-threshold test, +0x7C =
0x5BB120). While it drives on the graph it has no body (+0x148 = 0) and the car's matrix is set from the graph.

- **Becoming physical.** The level's contact code (0x4E8970, 0x4EB0D8) asks an inactive object for its bodies
  through vt+0x7C (the prop class's vt+0x74; base 0x4DF698 → FUN_004DF6C8, which hands back the instance itself).
  The traffic car's 0x5BB120 → FUN_00229988: FUN_004DFC80, +0x15B = 0 (the velocity getter FUN_00217A88's
  Roar flag: when set, below 4.47 m/s the velocity becomes forward × −4.47 with FUN_00229418(11.175), below 22.35 m/s
  FUN_00229418(speed + 11.175); its only setter is Roar's traffic push, 0x21CBAC), then FUN_00229C78; on success it returns
  its +0x30 (and the trailer's +0x150 when +0xF8 is set). FUN_00229C78 (nothing when +0x148 is set already): a
  physics vehicle from the pool DAT_006157C4 +8 (FUN_0021C160 → FUN_00219110 on +0x128; none free → stays
  kinematic), set up by FUN_00217BC8 and stored at +0x148; with a trailer (+0xF8) a second one (FUN_00217F00 /
  FUN_00218380, the hitch through FUN_002642C8 at the two models' hitch points, the trailer's +0x90..+0x98 from its
  bones' mean, +0xD8.. / +0x118.. from the model's +0x698 → +0x10..+0x18). A pool exhausted on the trailer returns
  the first vehicle (FUN_0021C180). The pool holds 16 vehicles of 0x2D0 bytes (FUN_00218F68 at 0x21C1CC, or the
  packed pool fixed up by FUN_002193A0 at 0x21E184), so at most 16 cab or trailer bodies are physical at once
  (ported 2026-12-21: `traffic_body::VEHICLES`).
- **The level records** (traced and ported 2026-12-21, GU-118; city.md "The level's records"). The cab's vehicle
  (FUN_00217BC8, or FUN_00217F00 for an 18-wheeler) and then the trailer's (FUN_00218380, after adding its phInst
  inactive with vt+0x88) take active records through vt+0xD0(level, index, vehicle, 1), so record +0x12 = 1 and the
  level refuses an in-step deactivation of them. They share the level's record array and free list with the props
  and the loose parts. The return to the graph (FUN_00229FC8, from the tick in the traffic's update, which runs after
  the world step) frees the cab's record (vt+0x54, FUN_00217E90) and removes the trailer (vt+0x20, FUN_002187D8,
  through FUN_00218310); a car leaving the world (FUN_00223DA0) first frees its loose parts' records (vt+0x54, slots
  0..3), then its vehicles', then removes the car (vt+0x20). The port's traffic tick runs before its step's end, so
  `TrafficBodies::release` queues the frees for it (`Records::leave_after_step`) and the leaving car's frees run
  before the next substep (`PartEvent::Release` / `Left`).
- **Traffic against traffic** (FUN_00225750, the braking step): a near car (level ≤ 1) within (pool +0x270 + r)² of
  its obstacle first runs FUN_002297B8: only for a type-2 obstacle (another traffic car) without a body or with
  body state +0x260 of 0 / 2, on the graph (+0x38 ≠ −1); the two cars' bounds are tested as a pair (FUN_004DC6F0 /
  FUN_004DD178 into 0x6B7C20); when they touch, the car whose vt+0x90 value is smaller (or the obstacle) is made
  physical (FUN_00229C78), the pair is given to the physics world (DAT_0070E518 +0x30 vt+0x1C) and the braking is
  skipped. Decompiled (2026-12-13), FUN_002297B8(car, obstacle): obstacle vt+0x20 must be 2; its car o =
  vt+0x1C − 0x30; a physical o (+0x148) whose vehicle state +0x260 is neither 0 nor 2 → 0; o off the graph (+0x38 =
  −1) → 0; the pair object 0x6B7C20 is set from (car + 0x30, o's vt+0x1C) by FUN_004DC6F0 and FUN_004DD178(pair, 1)
  must report contact, else 0; when o is not physical the car whose +0x30 vt+0x90 is smaller is activated
  (FUN_00229C78; the braking car first clears its +0x15B), a failed activation → 0. The +0x30 sub-object's vtable
  is 0x624E80 (set by the car constructors at 0x2234E4 / 0x22D9E8, beside 0x624F48 at +0x0C and 0x624F20 at
  +0x20), whose vt+0x90 is 0x4DFD68, returning 0.0: between two traffic cars the test is never true, so the
  obstacle o is the one made physical; then FUN_004DC840(pair, o's
  vehicle +0x148, o + 0x30) and the physics world's vt+0x1C (DAT_0070E518 +0x30) takes the pair; → 1 (the caller then
  skips the braking). Ported 2026-12-13 (`CityTraffic::traffic_touch`, `traffic_body::bounds_touch`, the
  activation in the physics block before the step) for pool-car and controlled-ambient obstacles (GU-119: the
  scripted cars have bodies too, slot = the pool's slot count + k; a path car's return FUN_00229FC8 takes the body's
  pose, and FUN_0022A828 (+0xEC = 0, +0x15A = 1) when it moved over 6.5 m or turned round; it never runs FUN_0022A278). FUN_00214900 does the same for objects of type 6 around another object (FUN_00213CE0, 10 m grid query).
- **Set-up FUN_00217BC8(vehicle, car):** +0x90 = the car; FUN_002293F8(car, 0); the rigid body at +0xA0
  (FUN_00578AA0) with mass and inertia from the car model's physics interface (+0x34 → +4: vt+0x24 / +0x28 / +0x2C
  / +0x30, FUN_00579208); its pose from the car (FUN_00217A88 → FUN_0057C108); +0x260 the vehicle state object
  (FUN_004F26F8); +0x2B0 = 0; one wheel per model wheel (model +0x144 → +0x334; FUN_0022DD70 into +0x94, 0x14 each)
  and, for the first four, a suspension record (FUN_004528C8, +0x2B8, 0x54 each); the instance bound to the body
  (FUN_004DA6A0); the matrix +0x20..+0x4C from the instance; a car not in the level (+0x38 = −1) is added
  (level vt+0x88, mask 0xF), and one not active (level state 1 / 5) is activated (level vt+0xD0).
- **Physical tick FUN_00226FD8(dt, car)** (FUN_0022E8F0 while +0x148 is set): FUN_00227E70; the lane-change flags;
  with body state 2 and the car upright (+0x50, the matrix's up.y, > 0.7), when not +0x15A and +0x157 > 0x7E, flags
  |= 6 and FUN_00229FC8 (back to the graph); the car matrix +0x80..+0xAC = the body's; +0xD4.. the position; when
  body +0x2B0 > 0.75 FUN_002293F8(car, 1) and FUN_00229418(0, car); the speed +0xEC follows the body speed at
  ±10 m/s² (0 below 1 m/s; −0.3 m/s² more when upside down); the wheel phase +0x14C and spin +0x14E from the body's
  velocity along its axis × pool +0x278; the steer index +0x150 from body +0x2B0 (≤ 0.75: × 0.5235, else 0.5235 −
  (x − 0.75) · 0.43625); with Roar's side +0xBA set, −base × that side and nothing more (0x227434..0x227468), else negated when the road
  graph's flags (DAT_0061B170 +0x24, chunk 0x4108) have bit 0 (Atlanta, Detroit, San Diego; not Tokyo) and
  then plus 0.75 · the turn from +0xE0 to the body's −z (0x227434..0x2274AC); clamped ±π/4, × 20.37 mod 128; the trailer hitch (FUN_002646B8); +0x156 → FUN_00229018,
  +0x155 → FUN_00228758; with the particle library's frame flag (*DAT_00614704) set, the tyre smoke (particles.md
  "Traffic tyre smoke").
- **Wheels (FUN_002188B0, the vehicle's secondary vt+0x10 at +0x8C, once per physics step).** Only while the car's
  up.y (+0x50) > 0 (or with a trailer). For each wheel i < n (model +0x334) whose wheel object's +0x11 is clear: the
  point p = x·right + z·back + position from the model's wheel position (+0x36C + 0xC·i; its y is ignored); a ray from
  p + up·0.5 to p − up·(travel + 0.05) (travel = pool +0x7C `SuspensionTravel`), all of them cast in one batch against
  the level (DAT_00619EEC +0x18 vt+0x64, the car's instance excluded; results 0x2C bytes each at 0x6B7548: hit flag,
  point, normal). Each wheel then runs FUN_0022DD90(wheel, result, p, front = i < 2, trailer side); the first four
  wheels' skid trails FUN_004528E0 follow (rendering). Finally +0x2B0 += dt (the time physical, read by the tick).
- **One wheel (FUN_0022DD90).** The wheel object (0x14 bytes, FUN_0022DD70): body, car, compression x (+0x08), tyre
  stretch s (+0x0C), skid flag (+0x10). Without a hit: x −= up.y · dt while x > 0, skid 0. With a hit at point h,
  normal n:
  - v = the body's velocity at h (body vt+0x40 FUN_0057B868: linvel + ω × (h − com)); a front wheel removes v's
    component along its rolling direction (DAT_006B7790[+0x150]: local (sin, 0, cos) to world), a rear wheel adds
    back · speed (+0xEC); u = (v × n) × n = −(v's part along the ground).
  - x' = up · (h − p); ẋ = (x' − x) / dt (0 when x was 0); F = (up · n) · (k · x' + c · ẋ) with k = pool +0x280,
    c = +0x284; f = n · F, and f.y += W / n_wheels (FUN_00224BA8; pool +0x27C = W, the static weight).
  - Without a trailer f goes to the body's force accumulator (FUN_0057A8A0, +0x90) and (h − origin + up · up.y ·
    pool +0x2A0) × f to its torque accumulator (FUN_0057AC30, +0x9C); the origin is the car's matrix position, not
    the centre of mass. A trailer side applies f at h + up · model +0x370 (FUN_0057A778).
  - x' > travel: the body's push vector (+0xC0, vt+0x34 FUN_0057B428 → FUN_002450F0: adds d unless the push already
    covers it, else its uncovered part) gets n · (x' − travel). The override never calls the base FUN_004DB030,
    but the body's own integration (FUN_005792E0 → FUN_00579870 / FUN_0057C610, each substep's pre-update) moves
    the position by the push and clears it, and the sleep test before it counts push / 60 in its predicted velocity
    (city.md "Sleep"). Ported: `traffic_body` translates the body by the push and passes it to the sleep test.
  - s' = |u| · dt; past ±`TireStretch` (+0x88) it is held at ±`TireGrip` (+0x70) · stretch and the skid flag set;
    the tyre force (up.y · (k_t · s' − (s' − s) / dt · c_t)) · û (k_t = +0x288, c_t = +0x28C) at h (FUN_0057A778).
  - x is held to ±travel.
- **A run-time pool's archetype** (FUN_0021F988 → FUN_004DA038(DAT_00619EE0, dictionary, model +0x78, name +
  `_BOUND`, 1, 1)): FUN_004D8748 loads `<name>_BOUND.phys` (the `tune/phys/<model>_bound.phys` files: mass and
  `angInertia` given, the constructor FUN_004D8F48's gravity factor DAT_00619EE4 = 2); without one, kind 1 from the
  bound (FUN_004DA3B0: a box's mass FUN_003A7B70 = x · y · z · 0.15 · 1000 and inertia FUN_003A7B90 = m / 12 · (y² +
  z², x² + z², x² + y²); a composite from its children's volume; the models without a file, the ambulances,
  `va_cargotruck_t`, `va_cranetruck_sh`, `va_firetruck_sh`, `va_military_s`, all have a box). +0x694 archetypes
  (the pool size for category 6, else 1), copies of the first. Ported: `pool_archetype`, `mc3_assets::traffic::
  pool_physics`.
- **The pool's derived constants** (FUN_00222498, run for the run-time pools; the packed pools hold them):
  W = +0x27C = mass · gravity · 9.8 from the model's archetype (model +0x698 → +0 → vt+0x24 / vt+0x38: the
  packed archetype's +0x1C mass and +0x3C gravity, `va_civic_sh` 897.1 kg × 2.0); L = W / n_wheels; k = +0x280 =
  `SuspensionTension` · L / travel; c = +0x284 = 2 · `SuspensionDamping` · √(k · L); k_t = +0x288 = 2 · `TireTension`
  · L / `TireStretch`; c_t = +0x28C = 2 · `TireDamping` · √(k_t · L); **+0x290 = `ImpulseLimit`²** (the activation
  threshold's square: the instance's vt+0x70 0x5BB0D8 reads it, so the threshold is `ImpulseLimit`, 2000 N·s on every
  shipped tune); +0x29C = `CenterOfGravity` · h and +0x2A0 = `CenterOfSim` · h with h the bound's centroid y (bound
  +0x24; the box bound `vehicle/<va>/bound/bound.bnd`, `va_civic_sh` 0.8749); the bound's centre of gravity is set to
  (0, +0x29C, 0) (bound vt+0x28). The archetype's +0x24..+0x2C hold the angular inertia (civic 1501 / 1625 / 1196).
- **Rigid body and gravity.** The vehicle is a level record (base FUN_004DA640; secondary vtable 0x624CD8 at +0x8C:
  +0x10 the wheels above, +0x1C FUN_004DB7C8 the archetype's gravity, mass · gravity · −9.8 on the force y, as the
  player's). Its body (+0xA0, vtable 0x6352A8) integrates the accumulated force, torque and push.
- **Sleep and the return.** The state object +0x260 is the props' sleep object (vtable 0x6348F0; city.md "Sleep"):
  1 awake, 0 frozen, 2 asleep. In the tick FUN_00226FD8, state 2 with up.y > 0.7 returns the car to the graph
  (FUN_00229FC8; the damage byte +0x157 ≥ 0x7F or +0x15A only add the hazard flags |= 6 first); state 0 upright only
  sets those flags. FUN_00229FC8: the vehicle goes back to the pool (FUN_00217E90; with a trailer FUN_00218310,
  FUN_002187D8 and FUN_002644F8), speed +0xEC = 0, FUN_00227D60 / FUN_00227C50, the level re-sorts the instance
  (level vt+0x54 with +0x38); the heading +0xE0 = −(matrix z row), the curve point +0xD4 = position + heading · pool
  +0x298; when the point moved more than 6.5 m (42.25 squared) or the new heading · old heading > 0.45 the edge is
  found again (+0x10C = 0, FUN_0022A828), else, with +0xD0 clear, FUN_0022A278. The second test is z · old heading
  > 0.45, i.e. new heading · old heading < −0.45: a car turned round by more than about 117°.
- **Contact callback (instance vt+0x54 FUN_00227FC8, per contact pair after the solve).** An 18-wheeler (category
  6) scales the pair's impulses by 0.45 against a type-11 object (a blast); its trailer's own callback FUN_0021E450
  (vtable 0x624D34 +0x50, type 7) only scales them by 0.25 (both ported, `TrafficBodies::blast`). With the damage byte +0x157 not negative: against
  a player car (type 8, owner +0x5E clear) in Agro's active state (player +0x11C = 1, +0x118 = 3) the strike flag is
  set; against any local player car (type 8, +0x5E clear) with +0x157 = 0, Agro or not, FUN_00513718 passing, the
  statistic `gHTR` is recorded (FUN_004BF040 with the key at 0x640708, mode 0, 1; ported, `stats`); against another traffic
  car (type 6) whose damage byte is negative (an Agro'd car) the "knock parts" flag. A static car returns unless
  struck by Agro, which first makes it physical (FUN_0021DC08: level state 2 → FUN_00229C78). Upside down (up.y < 0)
  FUN_00228730. j = |the pair's summed impulse| (FUN_004A3B30): past 10000 N·s 25 body chunks (FUN_001BF9F8, particles.md "Body chunks"; ported) and the
  body-bit emitter DAT_00615838 (`tune/vehicle/ambientBodyChunk`, texture `fx_ambient_body_chunk`) in the body colour (pool +0x1FC + 0xC · +0x178, or +0x310 with +0x304 set) at the
  contact (traced 2026-12-13, FUN_00227FC8 0x228454..): the colour is `BodyColorTune`[+0x178] with alpha 1, or with
  the `.mcambientwindow`'s `m_forceChunkColor` (pool +0x2F0 + 0x14 = +0x304) its `m_chunkColor` (+0x310..+0x31C);
  each channel × clamp01(0.75 · (car +0x1F4 + +0x200 + +0x20C) + +0x218) for r (g: +0x1F8 / +0x204 / +0x210 + +0x21C;
  b: +0x1FC / +0x208 / +0x214 + +0x220: three light colours and an ambient); it becomes the ptx's ColorBirth and
  ColorDeath (+0xB0 / +0xC0), the emitter goes to the contact point (FUN_004A3168) and 25 spawn (vt+0x18, unrotated).
  The car +0x1F4..+0x220 values are its object light rig at +0x1A0 (city.md "Object light rig": colours +0x54 /
  +0x60 / +0x6C, ambient +0x78), filled by the traffic draw FUN_0022AEC8 (0x22B7E8, only for a car it draws):
  FUN_00258750(manager DAT_00615B40, rig car +0x1A0, position car +0x64, n = 3, intensity manager +0x90 =
  `mAmbientVehicleModifier`), with the tweak constant / radius 0.1 / 20 after the first player update (`lightrig`
  `LightGrid::rig`). The colour index +0x178 is the car start's last argument % 8: the spawner at 0x21BBBC draws it
  from the simulation LCG DAT_006D5550 as rand % 256 (s6 = 256 at 0x21BAA8), after the position search FUN_0021BC88,
  and passes it through FUN_0021C6B0 (t0) to FUN_00224748 (a2). Ported: the draw and car `colour`; the body bits
  (`TrafficModel::bit_colours` from the packed pool's +0x1FC / +0x304 / +0x310, `CityTraffic::bit_colour`, the
  emitter in main.rs; the rig as the draw left it, `CityTraffic::set_rig_scale`, GU-113 for the draw's cull).
  Unless the other body is the car's own trailer: past 1000 N·s or struck, (past 3000 N·s the first
  part still on comes off, FUN_00228B90, and a knocked car not yet struck and without parts is given them,
  FUN_00228E00; "Loose parts" below) the
  impact voice (FUN_00216AD8: one of six 3-D slots DAT_006157C0 bound to the car, FUN_00214F48 → the pool's
  audImpact +0x6B0, vtable 0x632A80, hit(3 · j)) and the damage bits FUN_00229310(car, bits): 0x80 struck, else
  0x7F past 40000, 0x40 past 30000, 0x20 past 20000, 0x10 past 10000, 8 past 5000, 2 past 3000, else 4; at or
  below 1000 N·s only bit 0. FUN_00229310 ors them in, holds the byte at 0x80 when the sum passes it and from 0x10 up
  sets 0x10 with +0x156 = 0xFF (FUN_00228730, the window glass); 0x80 also drops every part and sets +0x155 = 0xFF.
  (Its first test, byte < 0x10 and > 0x7E, can never pass.) The strike flag needs +0x157 not negative, so a car is
  struck once (it is left at 0x90). Only the constructor and the manager reset (FUN_00219D38 → FUN_00223810 →
  FUN_002235C0) clear +0x155 / +0x156, not a car start. In the physical tick:
  - FUN_00229018 (+0x156 ≠ 0) emits from each window-glass point of the pool (+0x2FC, 0x60 each, count +0x324) into
    the glass emitter DAT_00615834 (`tune/vehicle/ambientWindowGlass`, texture `fx_ambient_glass`), clamp(int(point +0 · +4 · DAT_00615858 · DAT_0061585C · +0x156 / 255), 1, 50) particles,
    then lowers +0x156 by 25;
  - FUN_00228758 (+0x155 ≠ 0) throws int(+0x155 / 255 · 12.5) body chunks (particles.md "Body chunks") and as many
    sparks (FUN_001D4ED0), then lowers +0x155 by 7.
  Ported: the bytes, the decay, the chunk burst and the sparks (particles.md "Sparks"); the window glass too. The traffic emitters (built at 0x22D2F4..0x22D3B4, FUN_001D9980 with 256 particles):
  DAT_00615830 `ambientTireSmoke`, DAT_00615834 `ambientWindowGlass` / `fx_ambient_glass`, DAT_00615838
  `ambientBodyChunk` / `fx_ambient_body_chunk`. The glass's points are the model's `.mcambientwindow` panes (the model +0x144 → tune +0x2F0: +0x2FC = its window
  array +0x0C, +0x324 = `m_numWindows` +0x34). Per window: the world matrix window × car (FUN_0023E2B8), the ptx's
  PositionVar = (w, h, 0) and Velocity = the inverse-turned (graph velocity + 1 up), then FUN_001F49A8 (emitter
  vt+0x1C) turns PositionVar / Velocity / VelocityVar by the 3 × 3 and spawns at the window centre: clamp(int(w · h ·
  46 · 0.4 · +0x156 / 255), 1, 50) particles (DAT_00615858 / DAT_0061585C are constants). Ported: `GlassBurst`,
  `particles::Emitter::spawn_rotated`, drawn with `fx_ambient_glass` (BlendSet 0). Then
  FUN_001D4628 (−100000, the pair, …). A car at +0x157 ≥ 0x7F no longer drives (FUN_0022E8F0) nor rejoins the graph
  (FUN_0022A278); one rejoining with any damage does so at speed 0 (FUN_0022A338).
- **Lamps.** The physical tick keeps a lane change's indicator bit (+0x158 2 / 3 → +0x152 bit 1 / 2), toggles bit 0
  when the blink counter +0x153 wraps (FUN_0021DBC8), and sets the hazards (|= 6) on a frozen or asleep car upright
  that cannot drive (+0x15A or +0x157 ≥ 0x7F); it never clears +0x152. Back on the graph such a car goes through
  FUN_00226C28 each tick (+0x152 &= 1, speed 0), so it shows only the blink bit there (ported: `physical_tick`,
  `drive`).
- **The pool of vehicles** (FUN_00219110): a free list (+4 head, +8 tail) and a used list (+0xC / +0x10) linked
  through vehicle +0x2BC / +0x2C0 (free) and +0x2C4 / +0x2C8 (used); FUN_0021C160 takes one. It holds 16
  (FUN_00218F68; ported, `traffic_body::VEHICLES`).
- **Destructor** (vt+8 FUN_002179B0): frees the four trails and the wheels, resets the sleep object's vtable, the body
  (FUN_00578A70) and the record base.
- **Trailers** (traced and ported 2026-12-14, `traffic_body`, `traffic::follow_trailer`). FUN_00224230 gives a
  pool category 6 car a trailer (FUN_0021E508, 0x1B0 bytes, car +0xF8), with trailer +0xC4 = 0.4 as the trailer's
  share of the mass.
  - **The matrix +0x160.** The placement FUN_00224418 sets it to the car's matrix. On the graph, FUN_00226C80
    calls FUN_00227938 after the pose FUN_002276F0, except for a wrecked car or one removed by FUN_00225C98:
    - a = 2 · pool +0x298;
    - d = the car's position − (the trailer's position + a · its z row);
    - z = −d̂;
    - x = d̂ × the car's up row (normalised only when 0 < |x|² < 1; (1, 0, 0) at 0);
    - y = z × x;
    - the position is the car's.
  - **The static car.** FUN_00227C50 sets the composite bound's children 1.. to trailer × car⁻¹, so the trailer
    collides with the car while it has no vehicle.
  - **The cab** (FUN_00217F00). Bound: the composite's child 0. Mass × 0.6. Inertia: the child box's (FUN_0046DFD8),
    clamped by FUN_003A77A0, which raises each component below a twentieth of the largest. CG: the child's centroid
    x / z with y = pool +0x29C. Wheels i < (n − 2) / 2 + 2; the rest are flagged +0x11.
  - **The trailer** (FUN_00218380). Bound: children 1.. with identity matrices (DAT_006BBB70). Mass × 0.4. Inertia:
    FUN_00476478's sum of each child's box plus m_i · the parallel-axis terms about the CG, clamped. CG: child 1's
    centroid x / z, y = +0x29C. The remaining wheels, on the trailer's matrix. Its body starts at +0x160 with the
    cab body's velocity. Its level object is trailer +0x150 (type 7), whose instance +0x40 is the car.
  - **The hitch** (vehicle-setup.md §5.6): A is the cab, B the trailer, both anchors at the model origin.
  - **Wheels and loads.** Both vehicles' wheels run while upright or not. Each spring force is applied at hit +
    up · model +0x370. The static loads (FUN_00224BA8), with k = (n − 2) / 2:
    - the cab's wheels: g · m_cab · 9.8 / (k + 2);
    - the cab's rear wheels, in addition: g · 0.5 · m_trl · 9.8 / k;
    - the trailer's wheels: g · 0.5 · m_trl · 9.8 / (n − k − 2).
  - **Contacts.** The car's contact callback FUN_00227FC8 zeroes the pair with its own trailer. An Agro strike on the
    car or its trailer pushes the cab, then the trailer (FUN_002C4BE8 argument 6) unless the strike ring holds it:
    the player's velocity plus the cab's impulse over the trailer's mass.
  - **The draw** (FUN_0022AEC8).
    - The bone tagged `trailer` (model +0x364) gets the local matrix trailer × car⁻¹.
    - A car with a trailer is always drawn as a near one.
    - Each wheel's compression is the cab's plus the trailer vehicle's.
    - The tail lights (+0x450) take the trailer's matrix, both their glow and their road reflection.
  - **The avoidance** (FUN_00407258, `avoid::truck_split`) splits a towing car that crosses a racer's sweep into a
    cab box and a trailer box. The trailer box's centre is +0x160 × the midpoint of the model's wheels 8 / 9 (pool
    +0x3CC / +0x3D8, z + 0.1).
  - **The release** (FUN_00229FC8), in order: FUN_00218310 puts child 0 back; FUN_002187D8 removes the trailer
    object and frees its vehicle; FUN_002644F8 resets the hitch; then FUN_00227C50.
- Not traced: the level-side caller at 0x4E8970 / 0x4EB0D8 beyond the shared prop path (city.md "Activation"),
  FUN_00227D60, FUN_0022A278.
- **Contact material (found 2026-12-20, GU-168).** The pool's set-up FUN_0021F988 (0x220868) makes a material of its
  own (pool +0x69C, named after the pool) with `CollideFriction` / `CollideElasticity` (+0x94 / +0x98; 0.25 / 0.4 in
  all the tunes), adds it to the manager and gives its id to the bounds. The packed pools keep that id from the
  packer (box +0x1A0: 29, 30, … in pool order, after the 29 names of `physicslist.txt`), and their fixup
  (0x223128..0x223208) restores the pointers but neither adds the material nor binds it. So the box's id meets
  whatever the running game put in those slots. Three places add a material (manager vt+0x14): the run-time pools, the
  car packs (FUN_002E4800) and the list. A race's load FUN_001A9C38 runs them in this order, each taking the first free
  slot (FUN_003A4010):
  1. 0x1A9E38 FUN_003E9FF0 → race vt+0xBC FUN_003D3668 → FUN_0021A678 → FUN_0021A510: the controlled ambients' run-time
     pools, by density row.
  2. 0x1AA000 FUN_00401D70: the AI cars in racer order. FUN_002E4288 loads a type once for all of them (shared flag 1,
     FUN_00416510), so they share one material, and the last car of the type to run FUN_002DF0C8 sets it each step.
  3. 0x1AA064 FUN_00519ED8: each local player's car, its own (flag 0, FUN_0050BC48).

  The unload FUN_003A40D0 nulls a slot and leaves the count, so FUN_003A3FD8 returns null for an id in a freed slot and
  the contact's friction and elasticity are 0 (FUN_004DD248 at 0x4DD2E8); an id past the count gives slot 0 (1 / 0.1).
  The manager belongs to game state 0 (FUN_002C2988 at 0x1A936C), so a smaller race after a larger one in the same city
  and time meets freed slots. The garage holds one car, or two once the car was changed (FUN_00325A20 loads the next
  beside it). A packed pool's own removal (0x21F688) looks its material up by pointer and finds none. Ported: `matslots`,
  `TrafficBodies::set_materials`.

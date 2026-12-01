# Particle emitters (`.ptx`, 40 files)

`tune/effects/*.ptx` (ground leaves/trash, prop debris: bench splinters, coins, dumpster, mail, newspaper, snow,
trash bags, wood) and `tune/vehicle/*.ptx` (tyre smoke, body chunks, window glass, bullets, water, engine fire /
smoke / sparks, exhaust backfire / nitro / smoke, explosions, missiles, mist, rain, Roar, water trail).

A `ptx` tune (`type: a`; params vtable 0x624098, field registration FUN_001EFD40):

| Field | Type | Offset |
|---|---|---|
| `RotatePtx` | bool | +0x4C |
| `Life`, `LifeVar` | f32 | +0x50, +0x54 |
| `PositionVar` | vec3 | +0x58 |
| `Velocity` | vec3 | +0x64 |
| `VelocityVar` | vec3 | +0x70 |
| `VelocityDamping` | vec3 | +0x7C |
| `StartTextureTile`, `EndTextureTile` | s16 | +0x88, +0x8A |
| `RadiusBirth` | vec2 | +0x98 |
| `RadiusDeathPercent` | f32 | +0xA0 |
| `radiusChangeRate` | f32 | +0xA4 |
| `useDeathPercent` | bool | +0xA8 |
| `Gravity` | f32 | +0xAC |
| `ColorBirth`, `ColorDeath` | vec4 | +0xB0, +0xC0 |
| `RotateSpeed` | f32 | +0xD0 |
| `ColorRamp` | s32 | +0xD4 |
| `Type` | s32 | +0xD8 |
| `FrameRate` | f32 | +0xDC |
| `Freq`, `FreqVar` | vec3 | +0xE0, +0xEC |
| `RadiusVar` | f32 | +0xF8 |
| `RotateVar` | f32 | +0xFC |
| `cycleFrames` | bool | +0x100 |
| `m_fadeInTime` | f32 | +0x104 |
| `Rate` | f32 | +0x10C |
| `NumInitialParticles` | s32 | +0x110 |
| `TextureName` | string | +0x114 |
| `BlendSet` | s32 | +0x13C |
| `ColorMod` | bool | +0x140 |
| `MinShadowClamp` | f32 | +0x144 |

The parameter set-up code is at 0x1EF7F0..0x1F0F30 (constructor and defaults around FUN_001EF980, texture /
blend-set binding writing +0x13C at 0x1F0644..0x1F07FC). The emitter / particle update and draw that consume these
fields are not traced yet (X-19, R-18); until then the meaning of `Type`, `ColorRamp`, `Freq` and the texture tile
range is only what the names say.

## Runtime leads (not yet traced in full)

- FUN_001F1780 initialises a particle from an emitter's params: copies `PositionVar` (+0x58), `Velocity` (+0x64),
  `VelocityVar` (+0x70), `Life` / `LifeVar` (+0x50 / +0x54), `StartTextureTile` / `EndTextureTile` (as bytes) and
  +0x7C into the particle record, then randomises it (FUN_001F1608).
- FUN_001F3170 draws an emitter's particles as GS packets in batches of at most 32; the texture tile animates from
  the start tile by `(age / life) × params+0x8C` when `cycleFrames` (+0x100) is set and start ≠ end, wrapping
  within the tile range when params+0x90 is 0 (+0x8C / +0x90 are derived at load, not file fields).
- FUN_001F6230 is a per-car emitter (8 slots, table DAT_00614A28; e.g. exhaust): it accumulates
  `rate × 1/60` per frame and spawns the whole part (FUN_00451C88), spreading positions along the frame's motion.

## Roadside debris: blowing trash and leaves (`<city>_trash.ait`)

A per-city manager (FUN_001CE108, created by FUN_001CE4D8 into DAT_00614638) kicks up paper / leaf quads along
road rails. It owns:

- two `ptx` tunes, `tune/effects/ground_particle_trash_<c>` (+0x30) and `ground_particle_leaves_<c>` (+0x34),
  `<c>` = the city name's first letter (`s`, `a`, `d`; there is no `_t` set, and Tokyo's rail file is empty);
- one **paper system** (0xC0 bytes, FUN_001F0DC8; a pool of 64 particles of 0x100 bytes, FUN_001F1398) textured
  with `city/<city>/texture/<c>_shared_particle` cut into 8 × 8 tiles (FUN_001F11B0 / FUN_001F1230; tile *i* =
  column *i* mod 8, row *i* / 8). Its tune would come from `tune/effects/trash.fx` (registry `fx`, FUN_001F10C0),
  which the disc does not have, so the constructor defaults and the hard-coded overrides below apply.

### Rails (FUN_001CE558)

`city/<city>/<city>_trash.ait` uses the road-reflector grammar (reflectors.md; only `Nodes` and the first `Rails`
block are read). Per node: `Position`, `Normal`, and a lit colour (initially 0x80808080). Per rail (8 bytes):
start / end node (12 bits each), bit 0x1000 = `Color yellow` (selects the **leaves** tune; anything else selects
**trash**), bit 0x2000 = the end normals' dot is in (0.01, 0.99) (FUN_001CEA40), `LaneWidth` as a byte
`(int)(w / 10 × 255)`, `SpeedLimit` as a byte `(int)(s × 255)` (used as a density), and one byte of spawn carry.

Node colours (FUN_001CEBE8): the city light grid (DAT_00615B40, FUN_00258750) is sampled at the node and the colour
is 0.15 × (three directional terms) + 0.4 × (the fourth); every node at load, then one node per frame round-robin.

### Spawning (FUN_001CEED0, update pass 1)

Skipped while paused (DAT_00619958 + 9) and when DAT_00619B10 + 0x50 = 2. For each rail with ends A, B:
length L = |B − A|, midpoint M, width W = width byte / 256 × 10, density D = density byte / 256. The rail is
skipped unless the player car's distance to M minus L/2 is under 200 and the rail's sphere (M, W/2) passes the
camera test (FUN_0039E8E0). Then a frame is built from the rail direction z and x = z × up.

- **Kicked up by cars**: for every car within L/2 of M whose position, in the rail frame, has x < W/2 and z < L/2
  and whose speed is above 0.05 mph (speed × 2.237): k = clamp((mph − 50) / 60, 0, 1); the tune's `Velocity` is
  temporarily (0, 5k, 0) and `PositionVar` (1.5, 0, 1.5); with probability 0.75 · D · k one particle spawns at the
  car's position, coloured by the nearer node.
- **Ambient**: n = L · W · D · dt · 0.015 + carry (carry kept in the rail's byte as the fraction × 255); ⌊n⌋
  particles spawn at M + x̂ · (u − ½) · W + ẑ · (v − ½) · L (u, v uniform), with the nearer node's colour.

### Paper particle (spawn FUN_001F1780 → FUN_001F1B00, update FUN_001F2450, draw FUN_001F2A90)

From the selected `ptx` at spawn: size (half-extents) = `RadiusBirth`, `PositionVar`, `Velocity`, `VelocityVar`,
`Life` / `LifeVar`, tile range `StartTextureTile`..`EndTextureTile`, damping = `VelocityDamping.x`. From the
paper system: Gravity −4.175, WindForce 6.117, TorqueDampen 0.065, RandFactor 19.415, WiggleRate 2.354,
WiggleAmount 0.605, AirDirection (0, 1, 0) (constructor 0x1F0DC8 sets Gravity −4.175, WindForce 8.082,
TorqueDampen 0.217, RandFactor 19.415, size (0.1, 0.2), the rest 0; FUN_001CE108 then overrides WindForce,
TorqueDampen, WiggleRate, WiggleAmount, size (0.5, 0.5), tiles 16..18, life 5 ± 2.5 — the last three are replaced
per spawn by the `ptx`).

Spawn: centre = P + `PositionVar` ⊙ (r, r, r) (r uniform in [−1, 1]) plus a second uniform jitter in
[−`PositionVar`, +`PositionVar`] per axis; orientation = identity rotated by angle r about the axis (r, 0, r); four
corners at local (∓sx, ±sy, 0) in the order (−sx, sy), (sx, sy), (−sx, −sy), (sx, −sy), each with its own wiggle
phase uniform in [−3.14, 3.14] and velocity `Velocity` + uniform [−`VelocityVar`, +`VelocityVar`]; 1/life =
1 / max(0, `Life` + uniform [−`LifeVar`, +`LifeVar`]); tile = start + rand mod (end − start + 1); colour = the
node colour × 255. All randoms are the game LCG (DAT_006D5558).

Update (FUN_001F18A0, per frame dt): age += dt / life; the particle is freed when age > 1. Otherwise for each
corner, with n the quad normal (matrix row 2):

    v.y  += Gravity · dt
    lift  = WindForce · (−n · AirDirection)
    v    += dt · (lift · (−n) + uniform[−RandFactor, RandFactor]³)
    v    -= v · damping · dt

then torque τ = Σ (corner − centre) × v; angular velocity ω += dt · TorqueDampen · τ (never damped); the matrix is
rotated by ω.x about X, ω.y about Y, ω.z about Z (FUN_0023F088); centre += dt · ¼ Σ v, with centre.y clamped to at
least 0.25; each corner's phase += WiggleRate · dt and its world position = M · local + centre.

Draw (pass 8; FUN_001F1A58): a 4-vertex strip per particle, vertex = corner with z += sin(phase) · WiggleAmount,
UVs of its tile (u0,v0), (u1,v0), (u0,v1), (u1,v1), colour = c/2 · (1 + max(0, matrix row 1 . y)) with alpha 0x80
(PS2 full), texture = the shared particle sheet.

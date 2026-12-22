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
fields are traced below; `Type`, `ColorRamp`, `Freq` / `FreqVar` and `MinShadowClamp` are not read by the update
or draw paths found so far.

## Emitter runtime (X-19)

The `ptx` object's virtual getters (vtable 0x6243D0; the cached loader FUN_001EFC68 shares one object per name):

| Slot | Function | Returns |
|---|---|---|
| +0x2C | 0x5B9A38 | acceleration (0, `Gravity`, 0) |
| +0x34 | 0x5B9A58 | `VelocityDamping` (vec3 pointer) |
| +0x38 | 0x5B9A60 | `RadiusBirth` (vec2 pointer) |
| +0x40 | FUN_005B9A88 (i) | rotation: `Life` × (1 − i / 128) × `RotateSpeed` |
| +0x44 / +0x48 | 0x5B9AC0 (t) / 0x5B9B20 (i, t = i / 128) | radius: `RadiusBirth` + (`RadiusBirth` × `RadiusDeathPercent` − `RadiusBirth`) × t |
| +0x4C | 0x5B9B98 (t) | colour (below), packed |
| +0x50 | 0x5B9E20 (i) | +0x4C at t = i / 128 |

**Colour at t** (0x5B9B98): with f = `m_fadeInTime`: if f > 0 and t < f, the colour is `ColorBirth` with alpha
`ColorBirth.a` × t / f; if f > 0 and t ≥ f, lerp(`ColorBirth`, `ColorDeath`, (t − f) / (1 − f)); otherwise
lerp(`ColorBirth`, `ColorDeath`, t). It is packed as bytes ×255, alpha (a + 1) >> 1, then rgb halved (PS2 0x80 = 1.0).

### Per-emitter particles (instance, records of 0x2C)

Record: free-list links (+0/+2), position +4, velocity +0x10, 1/life +0x1C, age +0x20, rotation +0x24, tile +0x28.
The emitter holds its params at +0x10, a position at +0x1C and a system velocity at +0x28; FUN_001F5AD0 builds the
pool.

- **Spawn** (FUN_001F4528, through FUN_001F4C40): life = `Life` + uniform[−`LifeVar`, `LifeVar`] (made positive;
  if exactly 0, `LifeVar` / 2); position = emitter position + uniform[−`PositionVar`, +`PositionVar`] per axis;
  velocity = `Velocity` + uniform[−`VelocityVar`, +`VelocityVar`] + the system velocity; rotation =
  uniform[−`RotateVar`, +`RotateVar`]; tile = `StartTextureTile` + rand mod (end − start + 1) unless the
  tile-sequence flag (params +0x90) is set, then the start tile. The constructor (FUN_001EF7F0, 0x1EF8BC) clears
  +0x90 and sets +0x8C = 30.0; no tune key (the FUN_001EFD40 registrations) and no other ptx code writes either, so
  spawns always pick a random tile and +0x8C is a fixed 30 tiles per second. The live count is capped by
  `NumInitialParticles` (+0x110) and the pool size; params +0x4D (no tune key sets it) would recycle the oldest.
  FUN_001F49A8 (emitter vt+0x1C) spawns with `PositionVar`, `Velocity` and `VelocityVar` first rotated by a 3 × 3
  matrix (v' = Σ vᵢ · rowᵢ), restoring them after (`Emitter::spawn_rotated`).
- **Update** (FUN_001F50C8, per frame dt): if `Rate` ≠ 0, carry += `Rate` × dt and ⌊carry⌋ particles spawn (the
  fraction is kept). Per particle: age += dt / life; freed when age > 1; otherwise v += (0, `Gravity`, 0) · dt,
  v *= (1 − `VelocityDamping` · dt) per axis, p += v · dt.
- **Draw** (FUN_001F5470 state set-up with `BlendSet` (+0x13C) as the alpha mode and the texture at +0x150;
  FUN_001F5770 batches of up to 32 sprites): per particle i = ⌊age × 128⌋; tile = the stored tile, or with
  `cycleFrames` and start ≠ end: start + (end − start) × age, wrapped into the range; radius = slot +0x48 (i) when
  `useDeathPercent` (+0xA8) else `RadiusBirth` + `radiusChangeRate` × dt × age × life; rotation index
  r = −(rotation × age × 128) wrapped into [0, 128), angle = slot +0x40 (r); colour = slot +0x50 (i).

### Shared particle pool (records of 0x34)

A ring buffer (FUN_001F2FE0) used by world effects: position +0, velocity +0xC, 1/life +0x18, age +0x1C,
rotation +0x20, params +0x24, packed birth / death colours +0x28 / +0x2C, tile +0x30, settle flag +0x31. The props'
pool DAT_00617F6C is made at 0x392738 with 256 records, its texture +0x2C the city's shared particle sheet
DAT_00617F70 in 8 × 8 tiles (+0x30), and is listed in the particle library DAT_00614704 (updated and drawn once a
frame). Ported as `particles::SharedPool` (W-04): colours packed as (int)(c · 255) & 0xFF per rgb byte and
((int)(a · 255) & 0xFF + 1) >> 1 for alpha; the settling cars are the vehicle list DAT_0070E584 (players, then the
competing AI racers); the draw list 0 uses FUN_0052ECB8(0, 0x80), list 1 preset 2 (additive), the rotation index
−(rotation · age · 128) wrapped into [0, 128), list 0's radius `RadiusBirth` + `radiusChangeRate` · dt unless
`useDeathPercent`.

- **Spawn** (FUN_001F3D10; FUN_001F4288 rotates `PositionVar` / `Velocity` / `VelocityVar` by a matrix first):
  as above but without a system velocity, writing the next ring slot (oldest overwritten).
- **Update** (FUN_001F3800): age += dt / life; live particles with the settle flag that are within 3 m
  (horizontally) of a car and between its height and 1 m above stop if moving up and are put at the car's height;
  then gravity, damping and integration as above. Particles are split into two draw lists by `BlendSet` = 2.
- **Draw** (FUN_001F3170, batches of 32): tile with `cycleFrames` and start ≠ end = stored tile + seconds alive ×
  30 (+0x8C), wrapped into the range (+0x90 is always 0); the same radius / rotation rules (radius change without
  the age factor), colour
  = per-channel lerp of the packed birth and death colours by age (FUN_001F2E28).

FUN_001F6230 is a per-car emitter (8 slots, table DAT_00614A28; e.g. exhaust): it accumulates `rate × 1/60` per
frame and spawns the whole part (FUN_00451C88), spreading positions along the frame's motion.

## Car exhaust effect (car +0x214; per frame FUN_002ED6C8 → FUN_002ED808; traced 2026-12-02)

Four `ptx` emitters on the effect object: +0x2C exhaust smoke, +0x30 backfire flame, +0x34 nitro (`tune/vehicle/
exhaustNitro`), +0x38 nitro puff (`tune/vehicle/exhaustNitroPuff`) (names at 0x64A744 / 0x64A75E). The outlets are the
car's exhaust bone matrices (car +0xD0 skeleton +8, 0x30 bytes each; indices from the vehicle model's tables, GU-34),
each a 3×3 rotation + position in car space. The choice (FUN_002ED808, traced 2026-12-06): when the model's variant
count (+0x3194) plus its first side list count (+0x1710[0]) is 0, the pair +0x1590 (`carexhaust0/1`); else, with the
side exhaust off (customisation +0x11EC, carcfg `UseSideExhaust`, copied only when the model's +0x3198 is non-zero),
the rear bumper's pair at +0x2E94 + 8·`RearBumperIdx` (no fallback when both are −1); else side list
+0x2970 + 16·`ExhaustSide` (+0x11E8) with +0x1710[side] outlets (≤ 4). Three cars have side lists (Bel Air, Corvette
'68 and its `_o`). The exporter writes the lists as `side<s>_exhaust<k>` and the counts as `extras.mc3.exhaustRule`
(`exhaust::ExhaustFx::outlets_for`). A spawn moves the emitter to car matrix × outlet position (+0x64), turns
its velocity (+0x70) into the outlet's frame, calls the emitter's spawn vt+0x18(count) and restores both.

- **Smoke** (+0x2C): carry +0x74 += dt·30 · (1 − min(|body v| / 5, 1)) · rand/32768; each time it passes 1 (minus 1)
  one particle per outlet. So the smoke fades out above 5 m/s.
- **Backfire flame** (+0x30): after the smoke, the lift-off meter +0x7C rises by ratio·dt·+0x84 (ratio = engine
  torque / torque at OptRPM) or falls by +0x80·dt (both 1.0), clamped to 0..1; at ≥ 0.9 with ratio < −0.5 one rand()
  is drawn against the car-sim tune +0xC0; a hit (or the flag +0x90) with the timer +0x78 at or below 0 empties the
  meter, sets the timer to 1 and sets vehAudio +0x16 (the backfire pop, audio.md). Then, while the timer is not 0,
  ⌊timer·30·dt·30⌋ particles per outlet, the timer losing 9·dt per outlet, in the same frame
  (`engine_sound::FlameTrigger`, `ExhaustFx::update`).
- **Nitro** (+0x34): while +0x92 or +0x93, the intensity +0x88 = 1; while it is > 0, ⌊(intensity·5)·dt·30⌋
  particles per outlet with the emitter colour (+0xB0) = the effect's colour argument (param 2 of FUN_002ED6C8: the
  nitrous colour), then intensity −= 4.5·dt (clamped 0..1). +0x93 is the garage's preview (0x331414 sets it while
  menu item 58 is up, 0x331438 clears it).
- **Nitro puff** (+0x38): +0x91 sets the puff +0x8C = 1 and clears; while it is > 0, ⌊(puff·30)·dt·30⌋ particles
  per outlet, then puff −= 9·dt.

The nitro (car +0x180, abilities.md) drives +0x92 / +0x91 through its owner (nitro +8 → +8 the render object, whose
+0x9C must be set, which it always is ("Fresh memory") → +0x214): FUN_002ED7D0 (+0x92 = 1, then FUN_002ED7F0: +0x91 = 1) from the
fire FUN_002DA940(obj, 1) (every in-race fire, FUN_002DABC0; the garage's call at 0x337EC4 passes 0 and skips it);
FUN_002ED800 (+0x92 = 0) from FUN_002DA900, which the burn's end FUN_002DA8B8 follows with FUN_002ED7F0 (the end
puff) and which the vehicle update FUN_002DDBD8 runs alone every frame the car is out of free driving (0x2DE054,
with the slipstream turbo's FUN_002E12D8; then, at 0x2DE08C, a firing nitro forces throttle +0x70 = 1). The
nitro's reset FUN_002DA428 does not touch the effect; the lost hookman follow FUN_003E7B08 resets the player's
nitro and calls FUN_002ED800 itself. Ported: `carsim::nitro::NitroFx` (the calls since the last frame) applied by
`ExhaustFx::apply`.

**Reset** (FUN_002ED0B8; the car render object's vt+0x0C FUN_002F7530 calls it last, after +0x30C / +0x310 = 0, the
skid object +0x29C FUN_0030EF50, the trail +0x284 FUN_00566EB8, +0x124 / +0x128 = 0, FUN_002FA600 and +0x1AC..
+0x1BC = 0): vt+0x14 on +0x14 (and, with +0x95, +0x0C / +0x18 / +0x10), +0x1C, +0x20, +0x24, +0x2C, +0x30, +0x34,
+0x38, +0x28 — FUN_001F4F88 for the emitter instances (vtable 0x624428): every live particle freed (y + 1000), the
live count +0x14 and +8 zeroed, the spawn carry +0x18 kept. Then one draw of the LCG DAT_006D5558: +0x94 = (bit 16
of the seed clear), the engine-smoke bone choice below; +0x96 / +0x93 / +0x92 / +0x91 / +0x90 / +0x97 = 0, +0x88 /
+0x8C / +0x7C / +0x78 = 0. The smoke carry +0x74, the engine smoke's timer +0x6C and carry +0x64 stay. The
constructor (FUN_002ECDE8) does not write +0x94, so it starts as 0xCD, the second bone ("Fresh memory"). The render reset runs from the owner reset FUN_0059AE78 (the
lost hookman car, race.md). Ported: `ExhaustFx::reset` (and
`clear_shared` for every other car's backfire and engine smoke, which are the library's one instance each).

The rest of FUN_002ED6C8: with the particle library's frame flag (DAT_00614704 byte +0) FUN_002EF7C0 and FUN_002EEED0,
then FUN_002EE8B8 (all three "Water" below), FUN_002EFD98 ("Damaged-engine smoke"), then +0x96 → +0x97 = 0xFF and,
while +0x97 is set, FUN_002F0880(effect, car +0xA0, model +0x315C): the window glass of +0x28 (the library's +0x48)
per window of the car's list (+0xC, 0x60-byte records, count +0x14) exactly as the traffic's (traffic.md, the count
clamp(int(w · h · +0x97 / 255 · 0.8 · 46), 1, 50), at the window's world centre less one step of the body velocity,
Velocity = (body velocity + (0, 1, 0)) turned into the window's frame), +0x97 then falling by 50 · 30 · dt (clamped
0..255). No store in the exe sets +0x96 (the constructor 0x2ECFB8, the reset 0x2ED214 and this update 0x2ED784 all
write 0; nothing else stores to +0x96 / +0x97 but 0x2F0BD4, the decay), so FUN_002F0880 never runs; not ported. The effect is built (FUN_002ECDE8) by the car setup FUN_002F6BF8 (0x2F6DC4), whose callers are the player
setup (0x50C13C) and the AI racer setup (0x416838), and updated by each car's update FUN_002FC880 → FUN_002F8280: so the
player, every local player and every AI racer / cop have one, traffic none. Ported (`build_exhaust`, `OpponentCar::exhaust`,
each by its own carcfg); an AI car's flame trigger fires its vehAudio +0x16 (its backfire pop, audio.md). Every car-effect emitter uses `fx_carparticles_4x4` (4 × 4 tiles; FUN_002ED250 →
FUN_001EFAB8(emitter, texture, 4, 4)); `exhaustNitro` has `BlendSet` 2 (FUN_0052ECB8(2): additive). The outlet
tags are named node records `{ ptr name, bone + 1, ptr }` in the car's geometry pack (350Z: `b0_exhaust0/1` → bones
114 / 115 `exst0/1` at (±0.40, 0.257, 2.098), turned π about y; the exporter writes every tag's rest frame to
`extras.mc3.exhaust`). Smoke and flames turn only the tune's Velocity (+0x64) into the outlet frame and add the
body velocity; the nitro emitters also turn VelocityVar (+0x70). Ported: all four emitters (`exhaust.rs`; GU-53),
the flame count per outlet now taken from the car's outlets for the backfire timer too. The colour argument of FUN_002ED6C8 is
car +0x304 → +0x1340 (FUN_002C6648), set at 0x2C70EC..0x2C7164 from the runtime customisation byte +13
(`NitrousColor`): −1 → FUN_00326D88(byte +40, +41, 1, unclamped) with alpha byte +42 / 100 (`NitrousCustomX/Y/A`),
else that entry of the decal.pck root +0x80 list (FUN_002CC410); it becomes the nitro emitter's `ColorBirth` RGB.

## Damaged-engine smoke (FUN_002EFD98, per frame from FUN_002ED6C8)

The per-car effect object (constructor 0x2ECF80) holds emitter instances of the car-effects library (FUN_002ED250,
DAT_006162C0): +0x2C exhaust smoke, +0x30 backfire (library +0x58), +0x34 nitro, +0x38 nitro puff, +0x1C engine fire
(library +0x4C), +0x20 engine smoke (+0x50), +0x24 engine sparks (+0x54), +0x28 (+0x48). Engine smoke: on while the
damage object's +0x24 is above 0.6363636 × MaxDamage (the 0.8181818 branch only calls FUN_00263588, the
"in fluid" getter car +0x0C & 1, and drops its result) and its +0x46 is clear; then the timer +0x6C (3.0 from DAT_006162C4) falls by dt, wraps from below −3.5 (DAT_006162C8) back
to 3.0, and smoke only spawns while it is ≥ 0 (3 s on, 3.5 s off). Count per frame: f = max(speed·dt / max(the engine fire's
RadiusBirth.x, 0.05), 1) (effect +0x1C's params vt+0x38 at 0x2EFFE8: `engineFire`'s 0.18, not the smoke's 0.09),
⌊f⌋ plus a carried fraction (+0x64); below 5, the tune's Life is scaled by (5 − f); the
tune's Velocity gets the body velocity added; the particles spawn at the engine bone `engine_smk_<k>` (model table
+0x3154 / +0x3158, the second when effect byte +0x94 is non-zero (0x2F0484); −1 → car +0xC4
+ (0, 2, 0); all 94 packs have both indices, but only 42 name the bones `engine_smk_0` / `_1`, so the export reads the
table since 2026-12-22: before, the other 52 had no smoke), stepped back along the frame's motion.
**Fire branch** (traced 2026-12-13): on when the `trythisathome` flag DAT_00619D64 is set (read for an offline local
player (owner +0x5E clear) or the player numbered DAT_00619D5C +0x10; otherwise FUN_004BD938 on the player's
record, DAT_00619B10 + 0x114 + 0x2C · index: online its byte +0x24, offline the flag again) and the
car-sim's wheel count (+0x18) is 2: a two-wheeler. It forces the smoke on and, with FUN_002D1C28(owner +0xC, on)
(the cheat's audio loop, audio.md), spawns the fire (+0x1C, `engineFire`): int(max(speed · dt · 15, 1)) plus the
carry +0x68, its Life (+0x50) = (1 − clamp(speed · dt / 2, 0, 1)) · 0.5 + 0.039 for the frame, and one spark
(+0x24, `engineSparks`) when speed · dt > 1; all three emitters' Velocity get the body velocity. Their Their point is the
rider's (owner +0x20, FUN_002E9058: its +0xE0 frame, the `head` bone) translation + 0.15 × its second row (y; +0xC..+0x14
of the 3 × 4 matrix), less one step of the body velocity, when the rider's +0xD8 is set, else the origin. The smoke
emitter's light (params +0x160 position = that point + one step + (0, 0.43, 0), +0x16C colour (c, 0.398 c, 0.211 c) with
c = 1 − clamp((⌊f⌋ − 1) / 4, 0, 1) while the fire is on, else 0, +0x178 = 0.75; the library writes (1, 0.399, 0.212) at
FUN_002ED250) is therefore dark for every car. The smoke's draw FUN_001D9BD8 draws each puff in the tune's first tile
and, while the light's colour is longer than 0.01, a second time over it: the last tile, unturned, in the light's colour
(not halved), its alpha half the birth alpha × (1 − distance / 0.75), clamped. The library's names
(FUN_002ED250): +0x14 `waterTrail`, +0x18 `rainParticle` (class FUN_001F0C08), +0x1C `mistParticle`, +0x20
`shallowWaterParticle`, +0x24 `deepWaterParticle`, +0x28 `engineSmoke`, +0x2C `engineFire`, +0x30 `engineSparks`,
+0x34..+0x40 the exhaust's four; instances +0x48 (of DAT_006145F8 +4 → +0x10, 0x60), +0x4C fire (0x20), +0x50 smoke
(vtable 0x624078, 0x60), +0x54 sparks (0x20), +0x58 backfire (0x40).
Ported: the smoke (`exhaust::EngineSmoke`, both bones, +0x94 set by the reset, the count by the fire's radius) and, since
2026-12-22, the fire branch with the light (GU-190; not the loop, which is silent: audio.md "Cheat-only bike loop").

## Fresh memory (2026-12-20)

The allocator (FUN_003B1480 → FUN_003AFDF0) fills what it returns through FUN_0042E6A0 while DAT_00618D3C is set, and
Game_Main sets it before anything else (0x1A0E0C); DAT_00618D3D is 0, so the fill is the word DAT_00618D38 =
0xCDCDCDCD (as a float −4.3e8). Fields no constructor writes therefore start at it:

- the exhaust effect's +0x94 (the engine-smoke bone) is non-zero until the first reset;
- the wake ring's slots lie 4.3e8 m away until written, out of sight;
- the car render object's +0x9C: neither constructor (FUN_002F63C0, FUN_002F6BF8) nor any store found in the
  executable writes it, so the nitro's test of it (FUN_002DA8B8, 0x2DA900, 0x2DA940) always passes.

## Particle library (DAT_00614704; traced 2026-12-13)

A 0x408-byte object (FUN_001D9480 at load, 0x1C7D74; freed by FUN_001D94B0): byte +0 a frame flag, +4 up to 256
emitter instances, +0x404 their count. FUN_001D9980 / FUN_001D9A20 (name, pool size) each build one instance
(FUN_001F2D70, vtable 0x624428) and list it; the traffic emitters (0x22D2F4..0x22D3B4) and the car-effects library
(DAT_006162C0) come from it. The update FUN_001D97E0 (App_Update 0x1A39C8, just before the sparks' FUN_001D5878):
k = (60 when DAT_00618E28 = 1 / step > 45, else 30) / 30, × 3 offline (FUN_004B7218 = 0) when player 0's car's
vehicle class passes FUN_004B2030 (the Zone predicate, abilities.md) and its first word's +0x28 has bit 0x1000
(the controller word: below); the frame counter DAT_00614708 += 1, DAT_0061470C = counter mod k and the flag = (that is 0); then
every listed instance's vt+0x10. So at 60 Hz the flag is set every 2nd frame (every 6th under the Zone condition).
Bit 0x1000 is turned over by every ability press (FUN_0050E578, 0x50E644: IN_ZONE when no held power-up can fire,
offline, one local player, car in free driving), also one the ability cannot answer, and cleared with 0x800 by
FUN_0050E558, which Zone's state 0 calls (FUN_005110E0, 0x511150). So Zone slows the gated effects to every 6th frame.
Ported: `particles::LibraryFlag`, stepped once per 1/60 s game step before the sparks; `ability::Gauge::pressed`.
It gates the traffic tyre smoke and the car effect's FUN_002EF7C0 / FUN_002EEED0 below, and the wheel surface
particles' owner +0x40 vt+0x14 in the owner update (vehicle-physics.md); traffic.md's "debug wheel lines" at the
same test are the traffic tyre smoke.

## Traffic tyre smoke (DAT_00615830 `ambientTireSmoke`; traced and ported 2026-12-13)

In the traffic physical tick FUN_00226FD8 after the glass and the strike burst (0x227538..0x2276C4): the emitter's
params +0x104 (`m_fadeInTime`) = 0.1, then, with the library's frame flag set, for each of the first four wheels
whose wheel object's skid flag (+0x10, body +0x94 + 0x14·i; traffic.md "One wheel") is set: the emitter position
(+0x1C) = the model's wheel position (+0x144 → +0x36C + 0xC·i) through the car's matrix (+0x40.., rows +0x40 /
+0x4C / +0x58, translation +0x64), its system velocity (+0x28) = 0.3 × the body's velocity at that point
(FUN_004DB650), and one particle (vt+0x18). The emitter is built with 256 particles (0x22D2F4, FUN_001D9980) on
`fx_smoke_particle` as a single tile (FUN_001EFAB8(.., 1, 1)); the tune's `BlendSet` is 0. Ported:
`TrafficBodies::tyre_smoke` (the frame as the body's pose, the point velocity linvel + ω × (p − com)), drawn like the
glass on a normal-blend layer.

## Water (car effect +0x95; traced and ported 2026-12-14)

The effect's water parts run only with +0x95 set (FUN_002ECDE8's fourth argument: the car setup FUN_002F6BF8's
seventh, t2 → s0, passed at 0x2F6DBC). The AI racer set-up (0x41683C) passes 0; the player set-up (0x50C140) passes 1
when FUN_004B7248() equals the player's index (+0x5D) or the game is offline (FUN_004B7218() = 0): so every local
player's car offline, which also builds the wakes +4 / +8 (two 0x1F0-byte FUN_001DA1E8(library +0x14)
objects) and the emitters +0x18 (library +0x18, 0x80), +0x0C (+0x20, 0x100) and +0x10 (+0x24, 0x80); +0x14
(+0x1C, 0x80) is built always. FUN_002EE800 then fills 128 (x, y) pairs at the +0x18 params +0x160: x = 0.86 i/128,
y = 0.6 (5 (t³ − 2t² + t) − 5 (t³ − t²)) = 3t(1 − t), t = i / 128. The constructor also sets +0x3C = 1.0 and
+0x40 = 0.8 (the splash velocity's weights) and zeroes the per-wheel carries +0x44.. / +0x54... So the emitters are:
+0x14 `mistParticle` (every car with the effect), +0x18 `rainParticle`, +0x0C `shallowWaterParticle`, +0x10
`deepWaterParticle`, all on `fx_carparticles_4x4` (4 × 4) with BlendSet 0; the wakes' `waterTrail` is bound to
`fx_trailparticle` as one tile (FUN_002ED250: FUN_001EFAB8(.., 1, 1)), BlendSet 0.

**`rainParticle` params** (FUN_001F0C08, cached by name in 0x6B0A38 like FUN_001EFC68): a 0x1960-byte ptx params
object (base FUN_001EF7F0) with the getter vtable 0x624378 and, after the tune is read, FUN_001F0850 filling 128
records of 0x30 bytes at +0x160 for t = i / 128: +0 the radius (`RadiusBirth` + (`RadiusBirth` × `RadiusDeathPercent`
− `RadiusBirth`) t), +8 the packed colour (lerp(`ColorBirth`, `ColorDeath`, t) packed as 0x5B9B98 packs it; with
`ColorRamp` (+0xD4) set, birth → death over the first 64 and back over the rest; `m_fadeInTime` is not read), +0xC
the acceleration (0, `Gravity`, 0), +0x18 `VelocityDamping`, +0x24 the rotation `Life` (1 − t) `RotateSpeed` and its
two trigonometric values (FUN_0041C8B0 / FUN_0041C790). The vtable differs from 0x6243D0 only in the slots that read
the table: +0x28 / +0x2C (0x5B9ED0 (t) / 0x5B9F18 (i)) the acceleration, +0x30 / +0x34 (0x5B9F48 / 0x5B9F70) a
pointer to the damping, +0x38 (0x5BA028) a pointer to record 0's radius, +0x44 / +0x48 (0x5B9F88 / 0x5B9FC0) the
radius, +0x4C / +0x50 (0x5B9FE8 / 0x5BA010) the colour, each at record ⌊t · 128⌋ or i (+8 0x5B9EB0 is the
destructor). The emitter's spawn, update and draw are the plain ones ("Emitter runtime"). On the disc
(`rainparticle.ptx`: ColorRamp 0, no fade-in, Gravity −0.0235, damping 0) only the radius differs from the base
class, and FUN_002EE800 overwrites it: the drop grows to 0.86 wide while its height rises to 0.75 and falls back.
Ported: `Emitter::radius_table` (`water::rain_radius_table`).

**Wake object** (FUN_001DA1E8, vtable 0x624028 at +0x1E8: +8 the destructor 0x1DA320, +0x0C 0x1DA398 empty, +0x10
FUN_001DA3A0): +0 an emitter instance of its params (library +0x14 `waterTrail`, 240 particles, FUN_001D9A20), a ring
of four frames (+0x40 + 0x30·k the 3 × 4 matrices, +0x150 + 0xC·k the positions, index +0x1E0), +0x1E4 a spawn carry,
and fields the update writes but no code reads: +0x110 a tune object (vtable 0x624040, FUN_001DA168: +0x11C 1, +0x120
/ +0x124 3, +0x130.. colour (1, 1, 1, 1), +0x140.. rate (0, 0, 0, −1)), the pairs +0x180 (zeroed on insert, growing by
3 · dt) and the colours +0x1A0 (rgb 1, alpha 1 when wet else 0, then + rate · dt, clamped at 0). The constructor's
loops construct nothing (the ring is the allocator's fill until written). **Update** FUN_001DA3A0(k, matrix, wet): the
matrix into the ring slot +0x1E0 with its position y + 0.4, the index advanced (mod 4); the params' Velocity (+0x64)
and VelocityVar (+0x70) scaled by k; while wet, n = int(2k) plus the carry (its fraction kept), and for each ring
slot from the newest back, n particles at the slot's position, each through vt+0x1C (FUN_001F49A8) with the slot's
rows; then Velocity / VelocityVar restored. So a wake is a burst of `waterTrail` particles at the last four frames'
wheel positions, thrown along the wheel side's x row.

- **Wakes** (FUN_002EE8B8, every frame, with +0x95): k = clamp((speed +0xB0 − 3) / 10, 0, 1); the left wake (+4)
  gets FUN_001DA3A0(k, the car's rows with row 0 negated and the front-left wheel's (+0xD8) +0x34 position, wet),
  the right (+8) the car's rows and the front-right wheel's (+0xE0, else +0xD8) position; wet = that wheel on the
  ground (+0x171) on a surface (+0x138) whose `ptxindex` (+0x44 / +0x46) has a 6, and the library flag. Then vt+0x0C
  on both (empty). Then the **deep burst** (+0x10), when the car is in fluid (FUN_00263588) or the front-left wheel
  is on the ground on a splash surface and the front-right wheel exists (0x2EE948 loads its +0x171 and does not
  test it): n = max((|1.05 vy| − 0.5) · 3, 0) plus the static carry DAT_006162CC (every car's), at most 10, particles
  with the params' Velocity (+0x64, not restored) = (1.05 vx, 4, 1.05 vz) at the car's position (+0xC4), v the body
  velocity (body +0x40).
- **Wheel splashes** (FUN_002EF7C0, with the library flag): per wheel of [+0xD8, +0xDC, +0xE0 (else +0xD8), +0xE4
  (else +0xDC)], wet when it has a surface, is on the ground and either DAT_00623088 (the view's rain object, built
  only in the `rainy` weather, weather.md) is set or the surface's `ptxindex` has a 6; a surface without a 6 whose
  `SndFx` (+0x50, read as s16) is 2 or 3 (`interior`, `interior_small`, `alley`, `snow_reverb`) is never
  wet. With a = speed / 75: wet above 10 m/s, b = a / 4; wet at or below 10 m/s with the wheel's slip (+0x168) above
  0.2, a = b = 1; otherwise a = b = 0. The carries +0x44 + 4i += max(min(b, 10), 0) and +0x54 + 4i +=
  max(min(0.75 a, 10), 0), each divided by the local player count (DAT_00619B10 +0x50); a carry above 1 spawns its
  integer part. The splashes (+0x18, only with +0x95): Velocity = +0x40 (0.8) × the body velocity + +0x3C (1.0) ×
  the wheel's +0x10 (its axle row); the mist (+0x14, every car with the effect): Velocity = 0.5 × the body velocity;
  the j-th of n at the wheel's +0x34 − v·dt + v·dt·j / n (vt+0x18, one at a time). (vt+0x38 of the mist's params is
  called and its result dropped.) So in the rain every car throws mist off its wheels, and a local player's car
  also the rain splashes; on water both at any speed.
- **Spray** (FUN_002EEED0, with the library flag and +0x95): +0x0C (`shallowWaterParticle`), k = clamp((speed −
  10) / 25, 0, 1), n = int(k) plus the static carry DAT_006162D0 (every car's), at most 10; velocity A = v + (row 1 −
  row 0) · 4k, B = v + (row 0 + row 1) · 4k (the car's rows); for i < n, one particle (Velocity overwritten) at each
  of +0xDC and +0xD8 with A and +0xE4 (else +0xDC) and +0xE0 (else +0xD8) with B, each only when that wheel is on the
  ground on a splash surface, at its +0x34 + v·dt·i / k. (The +0x18 emitter's position is set to the car's and its
  vt+0x38 called twice, unused.)

The effect's reset FUN_002ED0B8 frees +0x14 and, with +0x95, +0x0C / +0x18 / +0x10; not the wakes, the carries or
the statics. Ported: `mc3::water` (`WaterFx`: the mist for the player, every AI racer and every local player; the
rest for the player and the local players; the statics as `SharedCarry`; wheel +0x10 / +0x34 as `CarSim::step`'s
steered x row and `rot · hub + pos`; the four ptx emitters drawn with the exhaust smoke on `fx_carparticles_4x4`, the
wakes on `fx_trailparticle`, both normal blend; interims GU-132). In Tokyo (whose collision has a `water` surface at
y −4.1 and `sewer` under the roads) a car driven on the water (`--spawn -192,-278,0`) throws the wakes from 3 m/s and
the mist and spray above 10 m/s.

## Body chunks (manager DAT_0061458C; traced 2026-12-07)

Small rigid pieces thrown by impacts. The manager (made by FUN_001BF740, 3 × 0x2FC0 + 0x10 bytes) holds three
ring buffers at +0x10 + 0x2FC0·k (constructor FUN_001BFB00; vtable 0x623EF8 at buffer +0x2FB8: +8 update
FUN_001C0020, +0xC draw FUN_001C0128). FUN_001BF7A8 loads one model per buffer, `model/chunk%d` (k = 0..2) through
the `.mod` loader FUN_0031D490, into buffer +0 (from Level_Load via FUN_001C7CE8, after the city pack). All three
are tiny bits (5 to 20 cm) naming the texture `l_roads_fwy_wall04_x`, which no archive holds and no city registers.
The lookup misses and gives the solid white fallback, and the disc's `conditionlog.txt` logs it as not found.

A buffer has 127 records in two arrays:
- the draw array at +0x10 + 0x20·i: +0x10 the orientation quaternion, +0x20 the position;
- the state array at +0x1000 + 0x40·i: +0 the velocity, +0x10 the spin quaternion, +0x20 a float no reader uses,
  +0x24 the seconds left.

+0x2FB0 is the write index (wraps at 127) and +0x2FB4 the count alive after the last update. The constructor sets
the orientation and spin to (1, 0, 0, 0) and the rest to 0.

- **Emit** FUN_001BF9F8(manager, count, position, velocity, spread, mask, life, a, b) splits `count` by integer
  division over the buffers whose bit is set in `mask` (bits 0..2). Then FUN_001BFC30 runs per chunk:
  - three rand() draws (DAT_006D5558, each (r >> 16 & 0x7FFF) / 32768) give an axis in the positive octant,
    normalised by VU0 (VRSQRT);
  - spin = orientation = (0.14 · axis, 0.99);
  - the record gets the position, and velocity + spread · (2r − 1) per axis (three more draws: x, y, z);
  - +0x20 = a + b and +0x24 = life.
- **Update** FUN_001C0020(dt), once per buffer from FUN_001BF8B0 with the constant 1/60 (DAT_00618E20). App_Update
  calls it at 0x1A390C, right after FUN_0051A100, and at 0x1A31C8 on another path. For every record, life −= dt:
  - at or below 0, the position becomes (0, −1000, 0);
  - otherwise velocity.y += −9.8 · dt, then position += velocity · dt, and the orientation becomes the Hamilton
    product orientation · spin, once per call and not normalised (|q|² shrinks by about 0.03 % a step). VU0 does
    this with VMUL / VOPMULA / VMADDA / VOPMSUB.
- **Reset** FUN_001BF920 (from 0x1A3CBC): every life 0 (FUN_001BFC00).
- **Draw** FUN_001BF960 sets its render state and the colour FUN_0052F5A8(0x80404040). That uploads VU mem 42 =
  bytes / 255 with alpha / 128, i.e. 0x40 0x40 0x40 0x80 on the GS: the texture × 0.5 under modulate. Then each
  buffer's FUN_001C0128, skipped while +0x2FB4 is 0:
  - binds the model's texture, uploads its vertex list to VU mem 110 and all 127 draw records to mem 0x300;
  - runs VU1 program 2 (va 0x5EF9B4, `tools/vu/vudis.py dis … 2`). Per record it builds the quaternion's matrix
    from √2·q: row 0 = (1 − 2(y² + z²), 2(xy − wz), 2(xz + wy)), row 1 = (2(xy + wz), 1 − 2(x² + z²), 2(yz − wx)),
    row 2 = (2(xz − wy), 2(yz + wx), 1 − 2(x² + y²));
  - maps model axis i to row i (world = Rᵀ · v + position), projects, and writes every vertex with the constant
    colour. There is no lighting, and the `.mod`'s own vertex colours (0.5 / 0.25) are unused;
  - spent records are drawn too, at y −1000.

Callers:

| Caller | Count | Mask | Velocity | Spread | Life | a + b |
|---|---|---|---|---|---|---|
| Traffic contact callback FUN_00227FC8, 0x2282D8, j > 10000 N·s | 25 | 7 | car graph velocity (FUN_0022AAE0: heading +0xE0 × speed +0xEC) + (0, 9, 0) | (7, 7, 7) | 1.5 | 2 |
| Traffic strike burst FUN_00228758 (physical tick while +0x155 ≠ 0), 0x2288B0 | int(+0x155 / 255 · 12.5) | 7 | car graph velocity × 1.5 + (0, 6, 0) | (8, 6, 8) | 1.5 | 2 |
| 0x1C1AD8 and 0x1C1C48 (the explosion code) | 64 | 7 | | | | |
| The car damage code, 0x2D34BC | | 7 | | | 2 | |

The traffic hit's position is the contacts' mean point FUN_004A3168, the mean of each contact's two points. The
strike burst's is the car's matrix position + up × 0.75. The
other callers' remaining arguments are not traced.

The draw runs from the view draw, not the scene loop: FUN_001BF960 (0x511BB8, right after the city draw FUN_00257A78)
sets fog and lighting off, depth test 2, z write 1, blend preset 14 and the constant colour 0x80404040, then calls each
buffer's vt+0xC (traced 2026-12-21; the port draws the chunks there, `Site::AfterScene`, models.md "Frame draw sites").

Ported (`chunks.rs`): emit, update (one 1/60 step per 1/60 s of real time, which is the game's step at 60 Hz),
reset, the traffic hit, the strike burst, and the draw. The draw shows `chunk0..2.glb` instances posed by `chunks::transform` at
colour 0.5 with the vertex colours replaced by 1, untextured (white), as the game's (GU-81).

## Sparks (`fx_spark`; ring DAT_00694E58; traced 2026-12-13)

FUN_001D4ED0(a1, a2, a3, count, from, to, velocity, spread, colour A, colour B) writes `count` records into a ring
of 512 0x40-byte records at DAT_00694E58 (next slot DAT_006146A8, wrapping at 0x200). Users: a damaged traffic
car's `+0x155` burst (FUN_00228758, as many fragments as body chunks, traffic.md) and the prop contact post callback
FUN_003911F0 (never active on the disc, city.md); four call sites in all. Record k (f = k / count, s = DAT_00618E20
· DAT_0061469C, the game step 1/60 × 1.0 by default):

| Offset | Value |
|---|---|
| +0x00 | 1 (active) |
| +0x04 | 0: the age (the reset FUN_001D53C8 sets +0x04 and +0x08 of all 512 records to 1.0 and the slot to 0) |
| +0x08 | a1: the lifetime |
| +0x0C | a2: the floor height (the update bounces below it) |
| +0x10..+0x18 | position: from + (to − from) · f + velocity · f · s (spread along the segment and one step's travel) |
| +0x1C..+0x24 | velocity + (2r − 1) · spread per axis, r = the LCG DAT_006D5558 (× 0x343FD + 0x269EC3, bits 16..30 / 32768) drawn three times |
| +0x28 / +0x2C / +0x30 | the draw's cached screen x / y, cleared |
| +0x34 | a3: the sprite size |
| +0x38 / +0x3C | colour A / B as packed RGBA (each float × 255) |

FUN_001D53C0, called after each record, is empty. The init (0x1D6360) loads the texture `fx_spark` (FUN_00521ED0 →
DAT_00614694) and sets the gravity DAT_0069CE58..60 = (0, −9.8, 0) (also at 0x1D6444).

**Update** (FUN_001D5878, per frame; s as above): each of the 512 records ages by s; while age < lifetime: v += g · s,
v −= 0.03 · v, pos += v · s (with the new v), and the record joins the draw list DAT_0069CE68 (count DAT_006146A4).
Below the floor (+0x0C) the y is set to floor + 0.001 and, when falling, it bounces: r = 0.4 + 0.4 · rand (the same
LCG), vx, vz ×= r · 30 · DAT_00618E20 and vy = −vy · r · 30 · DAT_00618E20 (r / 2 at 60 Hz). Then DAT_00614698 = 1
and the frame counter DAT_006146A0 += 1.

**Draw** (FUN_001D5B08): `fx_spark` bound (blend preset 2, alpha 0x80), each listed record through the matrix
DAT_700006D0.. (FUN_0052E4E0: the camera DAT_0070E50C's projection +0x10 · the view 0x70000650 · the model
0x700005D0, here the identity at 0x6BBB70; FUN_005311F0 builds +0x10 as a GL projection: 1 / (tan(fov / 2) ·
aspect), 1 / tan(fov / 2), −(far + near) / (far − near), −1, −2 far near / (far − near); so x / w, y / w are in
−1..1 and w is the view depth); clip w ≤ 0.5 drops it (record +0 = 1), else it is kept (bit 1). In batches of 32 sprites
(FUN_0031EA20), per spark: with one local player (DAT_00619B10 +0x50 < 2; the flag
is (count < 2) ^ 1 and 0 takes the streak), a streak: the screen position of pos (pos − v · s /
DAT_00618E50 is computed but unused) against the cached +0x28 / +0x2C (a first draw, +0 bit 0, takes no delta), length L =
clamp(5 · |Δscreen| · w, −200, 200), angle atan2(Δy, Δx) folded to [0, π), brightness b = (max(0, 1 − 0.1 L) +
0.15) · 0.85, × 2 (w − 0.5) when w ≤ 1; colour FUN_001D43F0(age / life, b, colour A, colour B); the sprite
(vu1.md "Sprite program 4", one tile: FUN_0031E7D8(1); q0 the position with tile 0, q1 the colour, rx = size / 2 +
size · L, ry = size / 2 and the angle, so the streak runs along the turned view right). In split-screen: an unstretched sprite of the size
with colour FUN_001D4518(t, colour A, colour B), t = age / life in both modes (f12 at 0x1D5EEC).
The blends: each byte b of A and B becomes the float 1 + b / 256 (b in mantissa bits 15..22), the channel is
A + t · (B − A), and the result's mantissa bits 15..22 are the byte again (floor of 256 · (x − 1)); FUN_001D43F0 also
takes the alpha as ((lerp − 1) · brightness + 1), i.e. the lerped alpha byte × b, FUN_001D4518 leaves it. Ported:
`mc3::sparks` (emit, update, `Sparks::sprites`), drawn through `exhaust::billboards` on an additive layer
(`fx_spark`), and emitted by a struck traffic car's burst (FUN_00228758: life 2, floor −100000, size 0.1, count =
the chunk count, from the burst point to one 1/15 s step of the graph velocity × 1.5, moving at it + 3.5 up, spread
(2.5, 3, 2.5), colours (1, 1, 0.7, 1) → (1, 0.3, 0.1, 1)). The other emitters are the prop contact callback
(FUN_003911F0, never active on the disc) and the call sites 0x38B184 / 0x38E924 (city.md).

**Scatter** (FUN_001D5410(life, floor, size, count, from, velocity, spread, colour A, colour B)): nothing while
DAT_00614698 is set (the update FUN_001D5878 sets it, the draw FUN_001D5B08 clears it at 0x1D5C64, so an emit
between a frame's update and its draw is dropped). Record k (f = k / count) as FUN_001D4ED0's but at from +
velocity · f · s, with velocity + (2r − 1) · spread (draws x, y, z), +0x00 = 1 and the screen cache +0x28..+0x30
left. Callers: the R* logo's collection FUN_00397D58 (life 2, floor = the logo matrix's translation y (vt+0x24 →
+0x28), size 0.25, 500, from the translation (+0x24), velocity (0, 5, 0), spread (15, 2, 15), colours (0.8, 0.8,
1, 1) → (0.8, 0.5, 0.5, 0); then its sound, race.md); the contact sparks below (the car's contact callback
0x2D3788 / 0x2D3B28, the traffic's FUN_001D4628 0x1D4B94 / 0x1D4E68); the Shield's per-frame glow FUN_002F3E80
(0x2F4060: life 3, floor −100000, size 0.25, 100 sparks at the damage object's contact point +0x38.. through the car
matrix, moving at (0, 5, 0) (the body velocity × 0), spread (5, 5, 5), (0.2, 0.2, 1, 1) → (0.2, 0.2, 1, 0), when
min(damage +0x34 / 10000, 1) ≥ 0.9) and its deflection rings' draw FUN_002F50B8 (0x2F5724: each live ring of the 8
draws a lightning bolt FUN_001D2CD8, and a deflection's (+0xE0 set) at age fraction t also throws int(15 k²) sparks,
k = clamp(0.5 − t, 0, 1), life 1, floor −100000, size 0.25), abilities.md;
the powerup shot's draw FUN_002F1868 → FUN_002F1360 (0x2F17EC: with the target not in Shield (holder +0x80 type ≠ 6),
int((1 − 5 t) · 50 · 30 · dt) sparks, life 1, floor −10000, size 0.25, at the shot's end, moving at the target's
velocity + 7 up, spread (7, 5, 7), the bolt's colours); the explosion's FUN_001C1938 (0x1C1AAC / 0x1C1C1C: while
its +0x44 is below 0.5, two calls of int(dt · 1500) sparks of life 2 + rand, floor −1000, size = its +0x38, at its
+0x24 + (0, 3 · +0x44, 0), moving at (0, 20, 0) with spread (30, 20, 30), the second call both × +0x38, white (1, 1,
1, 1) → (1, 1, 1, 0), each with 64 body chunks FUN_001BF9F8(3, 0, 0, …, mask 7)); and the props' fragments (FUN_00388FB0
0x389310, city.md "Prop effects"). Ported: `Sparks::scatter` with the flag (`Sparks::updated`), emitted for the R*
logo where the race props report it (GU-132) and for the contact sparks. The explosion's are (`explosion.rs`, F-17,
2026-12-14); the Shield's glow and rings are (2026-12-14, G-10: their spread (1, 1, 1) and colours (0.2, 0.2, 1,
1) → (0.2, 0.2, 1, 0) from the disassembly at 0x2F56F8..0x2F5728); the shot's owner is not ported (its draw: G-10),
nor are the props' effects objects (W-04).

## Lightning bolts (FUN_001D2CD8; traced and ported 2026-12-14, `bolt.rs`)

FUN_001D2CD8(front f12, width f13, a a0, b a1, matrix a2, near a3, far t0, depth t1, seed t2, branches t3; on the
stack: bend, jitter scale, jitter-ends byte, flag byte), shared by the Shield's rings (FUN_002F50B8) and the shot's
draw (FUN_002F1360). Globals: the flag DAT_00614684, the colours DAT_00694E10 / E20, the half width DAT_00614670 =
width · 0.2, the amplitude DAT_0061466C = |a − b| · 0.3, the level DAT_00614664 = 0, the point count DAT_00614668 = 0,
the jitter scale DAT_00694E40.., the normaliser DAT_00614678 = |a − b|² / 2 (a and b before the matrix), the bend
turned by the matrix (no translation) DAT_00694E30.., the depth DAT_00614660, the front DAT_0061467C and the seed
DAT_00694E00 (its own LCG: x · 0x343FD + 0x269EC3, ((x >> 16) & 0x7FFF) / 32768). Then FUN_001D2248(a · M, b · M)
and b · M appended (DAT_00694B00.., 12 bytes a point, room for 64):

- FUN_001D2248(p, q): the amplitude halves; past the depth p is appended (the amplitude restored); else the midpoint,
  + the bend at level 1 when the flag is clear, + (2r − 1) · amplitude · scale on x, y, z (three draws), and both
  halves at level + 1, then the amplitude doubles and the level drops. So depth d gives 2^d + 1 points.
- FUN_001D2B28: DAT_00614674 = the front. FUN_001D2B40(i, n): point i's colour lerp(near, far, t), t = |P_i − (P_0 +
  (P_{n−1} − P_0) · front)|² / the normaliser kept to [0, 1].
- FUN_001D2590 (with points): texture DAT_00614680 = `fx_lightning` (FUN_001D2538 → FUN_00521ED0), the matrix
  0x6BBB70; two strips (FUN_00530200(4, 2n)) of P_i ± the camera's y row (0x70000620) · half width, then ± its x
  row (0x70000610), UVs (0, 0) / (1, 1), the colour rgb · 255 with the low bit cleared and halved, alpha
  ((int)(a · 255) & 0xFF) + 1 >> 1. The blend and tests are the caller's (the rings: FUN_0052ECB8(2, 0x80) additive,
  ZMSK 1).
- Branches: per branch a draw picks point j = int(r · (n − 1)) and its colour; then per branch the end b · M, + the
  bend when the flag (still) is set, + (2r − 1) · the amplitude per axis when the jitter-ends byte is set, and a
  recursive FUN_001D2CD8(0, 1, P_j, end, identity, its colour, far, depth − 1, int(r · 65535), branches − 1, bend 0,
  the same jitter scale and byte, flag 0). The recursion rewrites the globals, so later branches see the flag clear,
  the bend 0, the last call's amplitude and its generator's state, as ported.

## Contact sparks (FUN_002D2CC8 / FUN_001D4628; traced and ported 2026-12-13)

Two contact callbacks scatter sparks (FUN_001D5410) at each contact point of a pair (contact +0x20, stride 0x80; the
count split by integer division over the pair's contacts, *n*), with v the own body's velocity at the first
contact's own point (its vt+0x40) and v′ the other body's there (0 without one):

- **Roof sparks**: min(int |v|, 25) / n per point, floor = point y − 2 v.y · dt (dt = DAT_00618E20), moving at v +
  (0, 3, 0).
- **Scrape sparks**, when the relative velocity scrapes (over 5 m/s, its cosine with the contacts' summed normal
  inside ±0.6, ±0.7 for a normal with y > 0.5): one LCG draw (a multiple of 10 doubles the spread), then min(int(|
  |v|² − |v′|² | · k / 100), 50) / n per point from point − 2 · 0.8 v · dt, moving at 0.8 v.

The car's (FUN_002D2CC8, every racer; 0x2D35D4..0x2D3B28) come before the `ontheroad` return and only above 30 N·s
(|summed impulse|); the callback's head returns once the damage +0x24 reaches MaxDamage. The roof sparks need the car
matrix's up row y below 0.1. The relative velocity is the two bodies' entity +0x40 velocities. The vehDamage tune
(registration 0x2D4FA8) gives SparkStartColor +0x40 / SparkEndColor +0x50 (colours A / B), SparkVelVar +0x60 (the
scrape spread), RoofSparkVelVar +0x6C (the roof spread), SparkLifeTime +0x78, SparkEmitMod +0x7C (k), SparkSize +0x80
(and BottomOutCap +0x84, an int no reader of this path uses); every car has (0.8, 0.7, 0.5, 1) → (0.8, 0.7, 0.5, 0),
(1, 6, 1), (2, 0, 2), 1, 1, 0.205. The scrape floor is the first wheel of the car's list (+0x1C) on the ground
(+0x171): its centre's y (+0xE8), else −100000; the roof floor as above. A contact is skipped while the holder's shot
(owner +0x44, FUN_002DB480: +0x78 → its type) is a Shield (6), which the shipped tune never fires as a shot (`Shootable
0`).

The traffic's (FUN_001D4628(−100000, pair, …), the end of FUN_00227FC8 at 0x2286EC, for every pair but the one
with the car's trailer hitch +0xF8 → +0xC0): nothing when the first contact's point is over 300 m from the eye
(DAT_70000640); the roof sparks when the car matrix's up row y (+0x50) is below 0.3; the relative velocity is the
graph velocity (FUN_0022AAE0) less the other body's; constants life 1, size 0.2, (0.8, 0.7, 0.5, 1) → (0.8, 0.7, 0.5,
0), roof spread (2, 2, 2), scrape spread (1, 6, 1), k = 6, scrape floor −100000.

**Contact record** (list +0x0C + 0x80 · i): +0x20 / +0x2C the point on the pair's first / second instance, +0x38 the
normal, +0x44 the depth. The position push FUN_004DDAD0 gives the first instance +n · depth and the second −n · depth,
and the impulse sums (FUN_004A2D60) negate for the second, so n pushes the first. Both callbacks sum the normals and
normalise the sum (0x2D34D0.., 0x1D4834..; the first contact's when the sum is under 0.001) without turning it to the
own side, which matters only to the 0.7 limit (n.y > 0.5). The pair's first object is the one with the higher bound type byte (+4; FUN_004DC5D0, and FUN_004DC660
against a placed bound): the city's 9 / 10 and a composite prop's 16 come before a car's 3, a car before a capsule or
box (1 / 2); a traffic car is a box and an
18-wheeler's trailer a composite. Equal types: an active object before an inactive one (FUN_004EA1C8 → FUN_004DC7C0),
and of two active ones the first the broad phase meets. That sweep (FUN_004E5118, level vt+0xAC, once a step) sorts
the active objects by bounding sphere centre − radius along one axis (+0xF0) and calls each pair the lower first. It
counts the pairs whose spheres do not meet as the axis's misses (+0xFC + 4 · axis; the other two lose 1/32 a step)
and reorders the axes +0xF0 / +0xF4 / +0xF8 by them, starting at x, y, z with none (0x4E0FD8). So on the ground n
points down and the limit stays 0.6.

Ported: `sparks::contact_normal` / `pair_normal` with `World::other_is_first` (`vehicle::Sweep`; the spheres are the Rapier shapes'), `sparks::ContactRule` (`roof`, `scrape`, `scraping`, `TRAFFIC_CONTACT`), `Car::collide` (the racers'),
`traffic_body::contact_sparks` with `TrafficBodies::spark_pairs` (GU-132).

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

Node colours (FUN_001CEBE8): the object light rig (city.md, "Object light rig") is built at the node and the
colour is 0.15 × (the three light colours) + 0.4 × ambient; every node at load, then one node per frame round-robin.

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

Ported as `mc3::debris::RoadsideDebris` (the pause / DAT_00619B10 + 0x50 = 2 skip is left to the caller).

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

## Wheel surface particles (`ptxindex`, `.asbirthrule`)

A surface's `ptxindex: a b` (physicst +0x44 / +0x46, vehicle-physics.md) picks one of eight birth rules loaded by
FUN_001F5C80 into DAT_00614A28 from `tune/effects/<name>.asbirthrule` (both callers pass no suffix, so the
`x_*.asbirthrule` variants are not read by this path):

| Index | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|---|---|---|
| Rule | `dirt` | `dust` | `grass` | `leaf` | `smoke` | `snow` | `splash` | `rock` |

Index 6 is never emitted here: water uses the splash path in FUN_002EE8B8 (vehicle-physics.md). Indices ≥ 8 are
ignored.

**Trigger** (FUN_001F6128, per wheel, from the system's vt+0x14 FUN_001F6070, which also sets the culling sphere:
radius 20 at the car's position; the owner update runs it only while the particle library's frame flag is set, so
every 2nd frame at 60 Hz): slot `a` emits when the wheel's slip (+0x168) ≥ `ptxthreshold.x`; slot `b`
emits when slip > 0 and the suspension travel clamped to [−TravelExtent, TravelLimit] (FUN_002683F0), divided by
SuspensionLimit (0 when the travel is negative), is ≥ `ptxthreshold.y`.

**Emission** (FUN_001F6230(manager, wheel, index, slot)):

- load factor s from the wheel's normal load N (+0x154), preload p (+0x114) and spring k (+0x1A8):
  s = N / p × 0.25 + 0.25 when N < p, else min(1, (N − p) / (k × SuspensionLimit) × 0.5 + 0.5);
- velocity, in the contact frame (lateral +0xC0, normal +0xCC, longitudinal +0xD8):
  lateral = v_lat + clamp(v_lat, ±V.x), normal = v_n + clamp(|ω| r, ±V.y), longitudinal = −v_long +
  clamp(−v_slip, ±V.z), with v_lat / v_long / v_n = wheel +0xA4 / +0xA8 / +0xAC, v_slip = +0xB0, ω = +0x188,
  r = +0x10C and V the rule's `Velocity`;
- the rule's `Position` = wheel centre (+0xE4) − 2 dt × velocity, plus s × `Radius` in y; `Radius` × s;
- count: carry[slot] += s × `InitialBlast` × dt (manager +0x8C / +0x90), ⌊carry⌋ particles spawn one by one
  (FUN_00451C88), the position advancing by velocity × dt / n between them; the rule's `Velocity` and `Radius` are
  restored afterwards.

`asBirthRule` fields (registration 0x450D68; defaults FUN_00450510: Gravity −9.8, Life / Mass / Radius / Drag 1,
Intensity 1, Color 0xFFFFFFFF, the rest 0): `Position` vec3 +0x0C, `PositionVar` +0x18, `Velocity` +0x24,
`VelocityVar` +0x30, `Life` f32 +0x3C, `LifeVar` +0x40, `Mass` +0x44, `MassVar` +0x48, `Radius` +0x4C,
`RadiusVar` +0x50, `DRadius` +0x54, `DRadiusVar` +0x58, `Drag` +0x5C, `DragVar` +0x60, `Damp` +0x64, `DampVar`
+0x68, `SpewRate` +0x6C, `SpewTimeLimit` +0x70, `Gravity` +0x74, `Height` +0x78, `Intensity` +0x7C, `Color` s32
+0x80 (packed RGBA), `DAlpha` s32 +0x84, `DAlphaVar` +0x88, `DRotation` +0x8C, `DRotationVar` +0x90,
`TexFrameStart` +0x94, `TexFrameEnd` +0x98, `InitialBlast` +0x9C, `BirthFlags` +0xA0. 

### Birth-rule particle system (FUN_00451368 pool, FUN_00450628 birth, FUN_00451648 update, FUN_00451E50 draw)

The wheel system (FUN_001F5E50) is a pool of 128 particles on the texture `ptx_wheel` (DAT_00614A00) cut into
32 × 32-pixel tiles (FUN_00451368(…, 0x80, width / 32, height / 32, 4, 0)). Arrays per particle: a 0x2C record
(velocity +0, life left +0x0C, 1/mass +0x10, drag +0x14, bounce damp +0x18, gravity +0x1C, radius rate +0x20,
alpha rate s8 +0x24, rotation rate s8 +0x25, frame range +0x26 / +0x27, RGBA +0x28), 8 bytes (flags = `BirthFlags`,
ground height = `Height`), 16 bytes (position, radius), 2 bytes (rotation, frame) and the packed colour.

**Birth** (every "Var" is a full width: value + Var × (r − 0.5), r = rand / 32768): velocity = `Velocity` ±,
1/mass = 1 / (`Mass` ±), life = `Life` ±, drag = `Drag` ±, damp = `Damp` ±, frame = `TexFrameStart` when
`BirthFlags` & 4 else random in `TexFrameStart`..`TexFrameEnd`, radius = `Radius` ±, position = `Position` ±
`PositionVar` (then transformed by the system's matrix at +0x38 when set, FUN_00451C88), RGBA = `Color` bytes
(each rgb × the system intensity +0x60 in FUN_00451C88), gravity = `Gravity`, radius rate = `DRadius` ±, alpha rate =
`DAlpha` ±, rotation 0, rotation rate = `DRotation` ±; an optional birth callback (rule +0xA4). FUN_00451C88 caps
the count at the pool size.

**Update** (per frame dt, k = 60 dt): the system clock (+0x50) advances; while it is under `SpewTimeLimit` (or the
limit is 0), `SpewRate` × dt × a distance factor (FUN_00451530: the distance from `Position` to the nearest of the
listed viewpoints at DAT_006D6F10 mapped from 50 to 1000 m onto DAT_00715518..DAT_0071551C; FUN_00451158 sets
both ends to 1.0 and the list count to 0 and nothing else writes them, so the factor is always 1) particles spawn, the
fraction carried. Per particle: life −= dt; removed (swapped with the last) when life ≤ 0, y < −50 or the packed
alpha is 0. Otherwise with w = v + the system wind (+0x70):

    f    = −|w| · drag
    v.x += dt · w.x · f;  v.y += dt · (w.y · f + gravity);  v.z += dt · w.z · f
    p   += dt · v

then alpha += alpha rate · k (stops at 0, only while alpha ≠ 0), rotation += rotation rate · k, radius += radius
rate · k. Flags: **8** — below the ground height the particle is put on it and stopped (velocity, gravity and life
zeroed, so it dies next frame); **2** — when y < height + radius it is put at the height and, if falling, bounces
(v.x, v.z × damp, v.y = −v.y × damp); **4** — the frame steps once per frame through the range,
frame = (frame − start + 1) mod (end − start) + start.

The wheel system's alpha mode (+0x54) is only ever 0 (0x4505D4 / 0x451208), i.e. FUN_0052ECB8(0): normal blend.
**Texture (corrected 2026-12-02):** the player setup at 0x50C8A8 builds the system (vtable 0x624490) and calls its
slot +0x10 (FUN_001F5F70) with the car-effects library's (DAT_006162C0) +8 entry, FUN_00392908 = DAT_00617F70: the
city's shared particle sheet `<c>_shared_particle` (sd / atlanta / detroit / tokyo by the session's city, loaded at
0x3927A0), cut into 32 × 32-pixel tiles. The name `ptx_wheel` (0x63E58B, FUN_001F5E50) is only the fallback when no
texture is passed (it is not on the disc and would resolve to the renderer's fallback DAT_006F4864, FUN_00529118:
8 × 8 texels of (255, 255, 255, 0x80)). The default surface (FUN_003A8FB0, 0x3A9020..0x3A9038) has `ptxindex`
−1 / −1 and `ptxthreshold` 0.25 / 0.5. The AI racer set-up builds one per racer the same way (0x416AA4, same
sheet). The owner's re-apply FUN_002C2FF0 resets it (owner +0x40 vt+0x18 FUN_001F5E10 at 0x2C3108, after FUN_0059AE78,
the render object's and the audio's resets and the skid trails'), run for the lost hookman car.
Ported (`wheel_fx.rs`, one per racer: `OpponentCar::wheel_fx`, reset in `Outcome::Lost`; GU-53 for the sprite shape, rotation as rotation /
256 of a turn).

**Draw** (FUN_00451E50): skipped when the system has a culling sphere (centre +0x40, radius +0x3C > 0.0001) that
fails the camera test; alpha mode +0x54, the texture, then the VU sprite drawer FUN_0052CD60 with the position /
radius, rotation / frame and colour arrays. +0x5C clear turns a GS state off around the draw (FUN_0052E8A0(0)).

## Tyre tracks (skid trails; traced and ported 2026-12-13, R-08)

- **Manager** (FUN_004532E0, built at load by FUN_001C7CE8 with 0xBC entries): DAT_006193E8 → { +0 the trail
  pointer array, +4 u16 capacity, +6 u16 count }; DAT_006193DC = 0x400, the most points one trail draws. Every
  trail constructed (FUN_00452600) registers itself. Textures (FUN_004526A8): DAT_00715528[0] = DAT_006F4864,
  [1] = `tire_track` (FUN_00521ED0).
- **Per car** (FUN_0050C628): one 0x54-byte trail per wheel (vehicle +0x18 wheels, +0x1C the wheel list) at car
  +0x3C, each initialised by FUN_00452780(wheel +0x110 width, trail, wheel + 0x10, 32): +0 ring mask 31, +4 head,
  +8 tail, +0x0C half width 1.2 · w, +0x10 1 / w, +0x14 32 points of 0x20 bytes (left xyz, right xyz, texture,
  v), +0x18 the current texture index, +0x1C.. the last position, +0x28 the last direction, +0x34 / +0x40 the
  pending end pair, +0x4C the segment counter, +0x50 / +0x51 flags. FUN_004528C8 (reset) clears head, tail,
  +0x18 and +0x50.
- **Feed** (FUN_002C34B0 per wheel): on when wheel +0x168 > 0.51, the wheel's surface record +0x138 is set, its
  +0x44 is not 6, its +0x40 is 0 and it is not the car's +0x58; bikes (wheel count +0x3814 = 2) use width · 0.33
  and need +0x168 ≥ 0.9. The point is the contact +0xE4 / +0xE8 + 0.1 / +0xEC, the up vector the wheel's +0xCC.
- **Update** (FUN_004528E0(trail, p, n, on)): off clears +0x18 and the flags. Otherwise a move under 0.33 m is
  ignored; the direction d = Δ / |Δ| and the side s = d × n give the pair p ± 1.2 w · s. A new run pushes the
  pending pair (v 0) and the first pair (v = |Δ| / w); a step within 2 m whose direction is within 0.99 (dot) of
  the last, with the same texture, moves the head pair instead of adding; else a new pair is pushed (v = |Δ| / w).
  After 35 pushed pairs the run restarts from the newest pair. The ring drops its oldest pair (and the run break
  after it) when full.
- **Draw** (FUN_00453440, called by the city draw at 0x257B78 right after the scene loop FUN_0024A810): states
  FUN_0052EEE0(1), FUN_0052EBF0(1), blend preset 0 (FUN_0052ECB8: ALPHA 0x44, (Cs − Cd)·As + Cd), z method 2
  (FUN_0052EC98), z write off (FUN_0052EE80(0): ZMSK 1), FUN_0052E8A0(0), matrix 0x6F61A0, FUN_0052EC30(1),
  restored afterwards. Per trail (FUN_00452F10), the newest min(count, 0x400) pairs, split into strips (prim 4) at
  pairs with v = 0, newest first: vertices (left, u 0) and (right, u 1) with v the pair's, colour white with alpha
  (1 − f²) · 128, f running 0 → 1 over the trail in steps of 1 / (count − 1) (not reset per strip).
- The owner +0x58 the feed compares with is FUN_003A9600(`prop`) (stored at 0x2C2E78): wheels on the `prop`
  material lay no track. The surface's +0x40 is `depth:` and +0x44 its first `ptxindex:` (6 = splash).
- Ported (`tyre_tracks.rs`): `Track` is the record (ring, update, strips), `CarTracks` one per wheel in `CarSim`
  (wheel +0x110 = `Wheel::half_width`, +0x168 `skid`, +0xE4 `centre`, +0xCC `normal`, the surface test
  `Wheel::surface_tracks` set by FUN_002687B0's surface update and kept out of contact), fed after the arcade
  controller each physics step (the owner update order) and cleared by the car reset; every racer car's tracks are
  drawn as one normal-blend, no-depth-write dynamic layer with `tire_track`, the colour word's RGB 0xFF taken as
  255 / 128.

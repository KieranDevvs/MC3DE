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

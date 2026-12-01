# Weather (F-42)

## Rain: `tune/effects/<city>_<time>_rainy.mcrain` (`mcRain`)

Fields on the rain object (FUN_00566700): `m_color` vec4 +0x10, `m_emitRate` +0x30, `m_emitRadius` +0x34,
`m_emitSpeed` +0x142C, `m_randVel` vec3 +0x1430, `m_emitRand` vec3 +0x143C, `m_gustRate` s32 +0x144C,
`m_gustWidth` +0x1450, `m_windDir` +0x145C, `m_windStrength` +0x1460, `m_gustStrength` +0x1468, `m_splashYScale`
+0x1484, `m_splashRate` +0x1488, `m_splashStartSize` +0x148C, `m_splashEndSize` +0x1490, `m_splashSizeRate` +0x1494,
`m_splashAlphaRate` +0x1498, `m_splashStartAlpha` +0x14A0, `m_cameraVelocityMax` +0x14A8, `m_moveForward` +0x14AC,
`m_active` bool +0x14CC, `m_length` +0x14D0 (f32 unless noted).

It then registers (FUN_00564790) fields that live in **shared statics** (one set for all rain objects):
`m_maxParticles` s32 0x623044, `m_life` 0x623048, `m_particleSize` 0x623054, `m_sizeRate1` 0x623058,
`m_sizeRate2` 0x62305C, `m_startAlpha` 0x623060, `m_endAlpha` 0x623064, `m_dropSize` 0x623068, `m_dropAlpha`
0x62306C, `m_dropRandVel` 0x623070, `m_emitMod` 0x623074, `m_dropAlphaRate` 0x623078.

## Snow: `tune/weather/snow/<city>_<time>.snow` (FUN_00569B50, from FUN_00511258)

A `Key= value` file read from `$/tune/weather/snow` (extension `snow`). Defaults before reading: 4 (+0x8C), one
cube, texture name `snowflake` (+0x114). When the first token is `SnowStorm`, the keys are read in this fixed order
(FUN_004348D0 expects each; `WindPower=` and `SkewScaler=` are optional):

`NumCubes=` (read; the cube count stays 1), `On=` (+0x148 = value is 1), `Amount=` (28 is turned into 20),
`Stride=` (+0x8C), `XVarence=`, `ZVarence=`, `BirthHeightMod=` (+0x90), `BirthHeightVar=`, `DeathHeightMod=`
(+0x94), `Velocity=` vec3, `VelocityVar=` vec3, `Flutter=`, `[WindPower=]` (+0x68), `Gravity=` (+0x80), `Wind=`
vec3 (+0x50), `ExpDampening=` (+0x84), `ProjectMe=` (+0x98), `ThresholdX=` (+0x134), `ThresholdZ=` (+0x138), `Size=`
(+0xF4), `[SkewScaler=]` (+0xF8, default 0), `S1=` (+0xFC), `S2=` (+0x100), `C1=` (+0x108), `C2=` (+0x10C), `T=`
(+0x104), `Color=` vec4 (+0xD0), `Texture=` name (+0x114, up to 20 characters). XVarence, ZVarence, BirthHeightVar,
Velocity, VelocityVar and Flutter are copied into each cube record (+0x04 + …).

## Particle fog: `tune/particlefog/<city>/<time>_<weather>/`

The tune folders exist on the disc (all 36 variants) but are empty. The particle fog itself ships pre-built in
**`resources/city/<city>_<time>_<weather>_fog.pck`** (one per variant, ~90 KB), loaded by FUN_001D3708
(`$/resources/city/%s_%s_%s_fog`, when DAT_00619B10 + 0x10F is set) into DAT_00614688 and fixed up by FUN_001D41A0
(memory image, pointers rebased as in the other packs):

- root (file 0x80): +0x00 → texture pointer array (count u16 +0x04, each fixed by FUN_0052C838; San Diego: 1),
  +0x08 → volume pointer array (count s32 +0x10; San Diego dusk clear: 52), +0x14 max draw distance (500), +0x18
  loaded flag;
- volume (a `pfog` tune object, vtable 0x623F88, FUN_001D42C8; fields FUN_001D3560): `m_alpha` +0x0C,
  `m_particleSize` +0x14, `m_additive` bool +0x20, `m_litFog` bool +0x22, `m_fogTint` vec3 +0x24, `m_emissive`
  +0x30, `m_fogNear` +0x34, `m_fogFar` +0x38; centre +0x64, bounding box +0x70 / +0x80, radii +0x90 / +0x98,
  enabled +0xA0, culled +0xA1, particle count +0xAC (64), particles +0xB4 (0x18 each: position, packed colour
  +0x0C, view depth +0x10, next +0x14), +0xB8 the depth-sorted list head (San Diego: alpha 0.112, size 22.2,
  tint (0.93, 0.94, 1.0), emissive 0.76, near 15.2, far 75);
- per frame (FUN_001D3E98): a volume is culled when disabled, when the camera's horizontal distance to its
  centre minus the larger radius is beyond the root's max distance, when its box is outside the view (FUN_0039C400)
  or when it is occluded (FUN_0039E8E0). Otherwise (FUN_001D3B50) each particle's view depth d gives the alpha:
  `m_alpha` × (d − near) / (far − near) between near and far; `m_alpha` from far to max − 50; fading to 0 over the
  last 50 m before max; none nearer than near. Particles with alpha ≥ 0.006 that are not occluded get colour alpha
  = alpha × 127 and are inserted into the front-to-back list by depth.
- draw (FUN_001D3FC8): texture = root textures[volume +0xA4]; blend mode 0 (ALPHA 0x44, normal) or 2 (0x48,
  additive) by `m_additive`; then the sprite drawer FUN_0052D098 gets one camera-facing sprite per listed particle,
  nearest first: position, radius `m_particleSize`, rotation 0, tile 0, the particle's packed colour with the alpha
  above. `m_fogTint`, `m_emissive` and `m_litFog` are not read by the update or the draw. FUN_0052D098 only uploads the sprite
  arrays (positions / radii, rotation / tile, colours) to VU1 and runs the microprogram at 0x0C; its first argument
  is the tile grid (1 × 1 here, UV table DAT_0061C450[n]).
- texture: the pack's one texture object (file 0x1200 in San Diego: a GS upload chain, TEX0_1 0x2000000599304000 =
  PSMT8 64 × 64 with a CT32 CLUT) carries the name `fx_particlefog_particle` (file 0x16B0) and is bound by name
  through the texture dictionary (FUN_0052C838), i.e. it is `texture/fx_particlefog_particle.tex` (64 × 64 PA8).

## Wind

`tune/vehicle/*.audwind` is the wind sound (audio, F-104 / A-05); the rain's wind is `m_windDir` /
`m_windStrength` / gusts above.

Drawing rain and snow is R-16.

## Lightning flash (sky object, `skyhat_<variant>.parfileio`)

The sky hat object (manager +0x190) carries the lightning: `m_clearColor` vec3 +0xB0, `m_lightningStrength` +0xBC,
`m_boltDirection` / `1` / `2` +0xC0..+0xC8, `m_boltTop` +0xCC, `m_boltBottom` +0xD0, `m_boltDist` +0xD4,
`m_glowColor` vec3 +0xD8, `offset` vec3 +0xE4 (registration around 0x25C800), plus run-time state: strike time
+0x9C and active flag +0xA8 (cleared by the constructor).

- Flash (FUN_0025BFF8): 0 when not active; otherwise f = `m_lightningStrength` × (cos(40 t) · 0.5 + 0.5) for
  t = now (DAT_0070E524) − strike time < 0.2356 s (3π/40, a quarter period), and 0 after; it also returns the glow
  `m_glowColor` × f.
- Clear colour (FUN_0025C0C0): `m_clearColor` + 0.5 f per channel, capped at 1 (only while active).
- Fog colour (FUN_00257D78): `fog_color` + 0.1 f per channel, clamped to [0, 1] (city.md, Fog).
- **Never triggered:** the only write of the active flag +0xA8 is the clear in FUN_0025BD40 (a reset that also zeroes
  +0xA0 / +0xA4), and no code in the sky object range (0x25A000..0x25D000) stores the strike time +0x9C, so f is
  always 0 in the shipped game.

The object is the sky hat itself (manager +0x190, fixed up by FUN_0025C948, global DAT_00625224; FUN_0025BD50
rotates its layers each frame at 1/60 s). FUN_0025BD40 clears the strike (+0xA8 = 0, +0xA0 = +0xA4 = 0; called
from the city manager reset at 0x257614). What starts a strike (writes +0x9C / +0xA8 = 1) is not found: no sky
vtable method (0x625268 / 0x625238 / 0x625288) and no leaf store writes them, and DAT_00625224 has no readers;
every variant's skyhat has the bolt fields, rainy or not. The engine draws no lightning.

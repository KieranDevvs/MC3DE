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

**Only splashes are drawn.** No code reads `m_emitRate`, `m_emitSpeed`, `m_randVel`, `m_emitRand`, `m_length` or any
of the shared statics (no load of 0x623044..0x623078 in the executable): the game has no falling drops.

Constructor (FUN_00564960) defaults: `m_color` (0.75, 0.75, 0.75, 0.16), `m_emitRadius` 10, `m_gustRate` 25,
`m_windDir` 0, `m_windStrength` 14, `m_gustStrength` 20, `m_splashYScale` 0.5, `m_splashRate` 15,
`m_splashStartSize` 0, `m_splashEndSize` 1.07, `m_splashSizeRate` 0.23, `m_splashAlphaRate` −0.2,
`m_splashStartAlpha` 0.155, `m_cameraVelocityMax` 100, `m_moveForward` 15, splashes on (+0x1480) and textured
(+0x1481) with `fx_splash` (+0x14C4). `m_active` = the session weather is `rainy` (string 0x6741C6); then the
tune `<city>_<time>_<weather>` is read (the shipped files set none of the splash size / alpha / y-scale /
camera fields except those listed in them). Each view gets its own object (FUN_00511258, view +0x84). The
constructor also loads the sound bank `rain` and makes the loop `rain:rain` (+0x1424).

**Update** (FUN_00564F30, from FUN_00512600 every frame unless DAT_00619B00 = 5; nothing when not active):
- Input: the camera (view +0x6C → +8 → +0x30: rows +0x10 / +0x1C / +0x28, position +0x34) and a ground frame
  `F`: with a target car (view +0x14) its draw object's +0xE0 (FUN_002F7F80, neon's ground frame) and +0x14A4 =
  its speed +0xB0; without one, a probe from the camera + 0.5 to − 30 in y gives x = n × camera z, z = x × n at
  the hit + 0.05 (miss: the camera's rows, y −10), and +0x14A4 = 0.
- Centre: camera − 5 · z − z · `m_moveForward` · (+0x14A4 / `m_cameraVelocityMax`), its y not below the camera's.
- Cover (+0x14C0, skipped in app state 7): while a vertical segment centre + 20 ↔ centre hits (either direction),
  step the centre by −z · `m_emitRadius`; the fourth hit sets cover. Otherwise cover is set when the segment
  camera ↔ centre hits. Any step or cover blocks this frame's emission. +0x1474 = the centre (also the snow's).
- Surface: a probe from the centre 20 m down; on a hit the splash frame is x = n × F.z, up = n, z = x × n at the hit
  point (else x, y, z axes at the centre); emission needs the hit and n.y ≥ 0.9.
- Wind: the statics DAT_00705830 (current) / DAT_00705838 (target) start at `m_windDir` once per game. A `rand()`
  divisible by `m_gustRate` starts a gust: target = `m_windDir` + (2u − 1) · `m_gustStrength` (u = a second draw /
  32768). current += (target − current) · 0.07 (+0x146C). Wind +0x20 = (`m_windStrength`, 0, 0) turned about y by
  current degrees (FUN_00244F20).
- Sound: +0x1428 += frame time in the open, −= under cover, clamped to [0, 1]; the loop's volume is
  +0x1428 · 0.15 + 0.1.
- Splashes (FUN_00566240): when emitting, n = `m_splashRate` / local players · 30 · dt records (at least one) at the
  frame origin + x · a + z · b, a, b = (2u − 1) · `m_emitRadius` (two `rand()` draws each), size
  `m_splashStartSize`, alpha `m_splashStartAlpha`, round-robin over 255 (+0x149C). Then every record: alpha =
  clamp(alpha + `m_splashAlphaRate` · dt, 0, 1), position += the wind · dt · 0.25 in the splash frame, size +=
  (`m_splashEndSize` − size) · `m_splashSizeRate` (per update, not scaled by dt).

**Draw** (FUN_00564DF0 at 0x511C9C, after the glow lists, before the sparks): normal blend (FUN_0052ECB8(0, 0x80)),
ZTST GEQUAL, no z write, identity world, `fx_splash`, ATST always; FUN_00565DE8 sends all 255 records in batches of
32 to sprite program 4 (MSCAL 2, vu1.md): q0 = (x, y + size · `m_splashYScale`, z, tile 0), q1 = (colour, size,
size · `m_splashYScale`, angle 0), colour = `m_color` RGB · 255 as bytes with alpha ((a · 255) + 1) / 2: a quad
standing on the splash point, ± size along the view's right and ± size · `m_splashYScale` along its up.

Ported: `mc3::rain` (interims GU-129).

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

Drawing snow is R-16.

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

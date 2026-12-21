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

**Only splashes are drawn by this object.** No code reads `m_emitRate`, `m_emitSpeed`, `m_randVel`, `m_emitRand`,
`m_length` or any of the shared statics (no load of 0x623044..0x623078 in the executable). The falling rain the game
shows is the "snow" object below (`mcsheetrain` streaks; snowflakes in Detroit).

Constructor (FUN_00564960) defaults: `m_color` (0.75, 0.75, 0.75, 0.16), `m_emitRadius` 10, `m_gustRate` 25,
`m_windDir` 0, `m_windStrength` 14, `m_gustStrength` 20, `m_splashYScale` 0.5, `m_splashRate` 15,
`m_splashStartSize` 0, `m_splashEndSize` 1.07, `m_splashSizeRate` 0.23, `m_splashAlphaRate` −0.2,
`m_splashStartAlpha` 0.155, `m_cameraVelocityMax` 100, `m_moveForward` 15, splashes on (+0x1480) and textured
(+0x1481) with `fx_splash` (+0x14C4). `m_active` = the session weather is `rainy` (string 0x6741C6); then the
tune `<city>_<time>_<weather>` is read (the shipped files set none of the splash size / alpha / y-scale /
camera fields except those listed in them). Each view gets its own object (FUN_00511258, view +0x84), built (with the
snow object) only when the session weather (+8) is 2, `rainy` (0x511320); its pointer is the static DAT_00623088
(cleared by the destructor at 0x564CA0), which the car effect's wheel splashes test (particles.md "Water"). The
constructor also loads the sound bank `rain` (FUN_002081A8 on the sound manager) and makes the loop `rain:rain`
(+0x1424, FUN_00449AF8) in the manager's +0x2C group (FUN_0044A868: group 7 `Ambient Effects`, audio.md "Mix
events"), when the weather is `rainy`. **BANKS.DAT has no `rain.bnk`** (its 283 banks hold no name containing "rain"
but `IOP_Train`), so the loop the update drives plays nothing in the shipped game; the engine drives it the same way
(`GameAudio::rain_loop`), and the missing bank leaves it silent too. FUN_00511258 clears splashes-on (+0x1480) in
Detroit (session city 2), so Detroit shows no splashes.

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
- Sound (0x565AD0..0x565B98, after the wind): when the loop is not playing (vt+0x50), FUN_0044A738(loop, 2.0) (its
  pan) and vt+0x10 (start); +0x1428 (0 from the constructor) += frame time in the open, −= under cover, clamped to
  [0, 1]; FUN_0044A638 sets the loop's volume to +0x1428 · 0.15 + 0.1.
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

Two conditions on the way (traced 2026-12-20): emission also needs the bound under the centre to have polygons (its
vt+0x54; none on a sphere or capsule, 0x5656B0..0x565724), and the splashes are fogged, since the glow lists' draw before
them (FUN_001D9558) turns the VU fog bit on at 0x1D961C and does not restore it.

Ported: `mc3::rain` (GU-129).

## Snow: `tune/weather/snow/<city>_<time>.snow` (FUN_00569B50, from FUN_00511258)

**This object is the game's falling precipitation, in every city.** FUN_00511258 builds it (view +0x88: 0x1B0
bytes, constructor FUN_00568640, then the loader) beside the rain object whenever the session weather (DAT_00619B10
+8) is `rainy` and FUN_00569AB8 finds the file (all 12 exist). Then, by the session city (DAT_00619B10 +0, the city
table sd, atlanta, detroit, tokyo): **Detroit (2)** clears the rain object's splashes-on +0x1480; **every other city**
clears the snow's byte +0, which selects the quad path. The files agree: Detroit's (`Amount= 500`, `Stride= 4`,
`Size= 0.031`, `Gravity= -0.036`, `Texture= snowflake`) is snow; Atlanta, San Diego and Tokyo share one file
(`Amount= 28` → 20, `Stride= 3`, `Size= 1.271`, `SkewScaler= 0.139`, `Gravity= 0.08`, `Wind=` y −0.32,
`Texture= mcsheetrain`), which is rain streaks. `On=` (+0x148) is written by the constructor (0) and the loader and
read by nothing: none of the six other byte loads at +0x148 in the executable (0x1D8958, 0x234F78, 0x235444,
0x347A40, 0x366958, 0x421250) is on this object.

A `Key= value` file read from `$/tune/weather/snow` (extension `snow`). Defaults before reading: 4 (+0x8C), one
cube, texture name `snowflake` (+0x114). When the first token is `SnowStorm`, the keys are read in this fixed order
(FUN_004348D0 expects each; `WindPower=` and `SkewScaler=` are optional):

`NumCubes=` (read; the cube count +0x4C stays 1), `On=` (+0x148 = value is 1), `Amount=` (28 is turned into 20;
4000 without the header), `Stride=` (+0x8C), `XVarence=`, `ZVarence=`, `BirthHeightMod=` (+0x90), `BirthHeightVar=`,
`DeathHeightMod=` (+0x94), `Velocity=` vec3, `VelocityVar=` vec3, `Flutter=`, `[WindPower=]` (+0x68), `Gravity=`
(+0x80), `Wind=` vec3 (+0x50), `ExpDampening=` (+0x84), `ProjectMe=` (+0x98, not read again), `ThresholdX=` (+0x134),
`ThresholdZ=` (+0x138), `Size=` (+0xF4), `[SkewScaler=]` (+0xF8, default 0), `S1=` (+0xFC), `S2=` (+0x100), `C1=`
(+0x108), `C2=` (+0x10C), `T=` (+0x104), `Color=` vec4 (+0xD0), `Texture=` name (+0x114, up to 20 characters;
FUN_00521ED0 → +0x110). The S / C / T fields are not read by the update or the draw.

- **Cube** (+0x04, 0x48 bytes; FUN_00567D08 defaults): +0x00 / +0x08 the respawn centre x / z (never set: 0),
  +0x0C velocity (`Velocity=`), +0x18 `VelocityVar=`, +0x24 `XVarence=`, +0x28 `ZVarence=`, +0x2C birth height
  (5), +0x30 `BirthHeightVar=`, +0x34 death height (−5), +0x38 count, +0x3C `Flutter=`, +0x40 the particles
  (0x18 bytes: position, velocity), +0x44 the owner. FUN_00567DC8(cube, Amount) spawns every particle (last first).
- **Spawn / respawn** (shared rand DAT_006D5558, r = (seed >> 16 & 0x7FFF) / 32768, each value r · (hi − lo) + lo):
  x in centre.x ± `XVarence`, z in centre.z ± `ZVarence`, y in birth ± `BirthHeightVar` (draws in that order), then
  the velocity = cube velocity + a value in [cube velocity − `VelocityVar`, cube velocity + `VelocityVar`] per axis
  (x, y, z): the cube velocity counts twice.
- **Grid** (+0xB0 entries of 0x10: cube pointer, x, y = 0, z; +0xB4 the list, +0x130 = `Stride`²): entry (row, col)
  at (−`XVarence` · (Stride − 1) + col · +0x9C, −`XVarence` · (Stride − 1) + row · +0xA0) (both start from
  `XVarence`), +0x9C = 2 · `XVarence`, +0xA0 = 2 · `ZVarence`; every entry points at the one cube, so each entry
  draws the same particles at its own offset.
- **Update** FUN_005688E0 (from FUN_00512600 after the rain's update, which copies the rain centre +0x1474 into
  +0xA4): the gusts FUN_00568A18 (dt = the frame time DAT_00618E20): +0x5C −= dt; at or below 0 a new gust: +0x5C =
  2r + 1, +0x60 = 4r + 2, +0x64 = 1 / +0x60 (the wind is not touched that update); otherwise +0x60 = max(+0x60 − dt,
  0) and the wind's x +0x50 = ± `WindPower` · +0x60 · +0x64, negative when rand() % 101 < 20 (constructor: +0x5C 10,
  +0x60 / +0x64 0). Then for the cube: velocity +0x0C = the wind +0x50 (so `Velocity=` only seeds the first spawn)
  and FUN_00568118(dt): per particle, last first: v.x += a value in ±`Flutter`, v.z likewise, v.y += `Gravity`, v +=
  the cube velocity, v.x and v.z × `ExpDampening`, p += dt · v; below the death height or above birth +
  `BirthHeightVar` it respawns.
- **Draw** FUN_00568BF0 (0x511CC0, right after the rain's draw and before the sparks; skipped when DAT_00619B00 = 5
  or the rain object is under cover, +0x14C0): the centre +0x13C = +0xA4. The first draw (+0x88, set by the
  constructor and again by the player reset FUN_00513758 through FUN_005688D0) moves every grid entry by centre − +0x74 (FUN_005695A8; +0x74 = centre), sets birth = centre.y +
  `BirthHeightMod` and death = centre.y + `DeathHeightMod` and runs FUN_00568118(0.1) 500 times. Every draw then
  rotates the grid while the centre is beyond the threshold from +0x74: FUN_00569690 (centre.x < +0x74 −
  `ThresholdX`: each row's last entry moves Stride · +0x9C back in x and to the row's front; +0x74 −= +0x9C),
  FUN_005697A0 (the mirror: first entries forward, to the back), FUN_00569898 / FUN_005699A8 (the same for the last /
  first row in z with +0xA0 and +0x7C), and sets birth / death from the centre again. Render state: matrix
  0x6F61A0, lighting off (FUN_0052E8A0(0)), z write off (FUN_0052EE80(0)), fog off (FUN_0052EE00(0)),
  FUN_0052EC30(1), normal blend FUN_0052ECB8(0, 0x80); the depth test is the rain draw's (GEQUAL). Per grid entry
  whose sphere (entry x, centre.y, entry z; radius `XVarence` + 5) passes FUN_00531710 against the view (DAT_0070E50C),
  every particle at (entry x, 0, entry z) + its position, with the colour +0xF0 = RGB (int)(c · 255) bytes, alpha
  ((int)(a · 255) + 1) >> 1:
  - byte +0 clear (not Detroit): texture +0x110, batches of 12 through FUN_00530200(3, n · 6): per particle six
    vertices a, b, c, c, b, d with R = the camera's right row (scratchpad 0x70000610) · `Size`, U = its up row
    (0x70000620) · `Size`, s = (−v.x · `SkewScaler`, −v.y · `SkewScaler`, 0): a = p − R − U (UV 0, 0), b = p + R − U
    (1, 0), c = p − R + U + s (0, 1), d = p + R + U + s (1, 1): a streak whose top trails along the velocity.
  - byte +0 set (Detroit): texture +0x110 bound as a sprite texture, FUN_0052D098(1, …) in batches of 110 with
    position p, radius `Size`, rotation / tile 0 and colour +0xF0: program 21 (vu1.md) halves the RGB, and the
    square has half-size `Size` (31 mm for Detroit's 0.031; the 0.25 of the corner table is undone by the sprite
    matrix's ×4 guard band, vu1.md) along the view's right / up.

Ported: `mc3::snow` (GU-129).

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
  That microprogram is sprite program 21 (vu1.md): 0x0051 `loi 0.5` / 0x0052 `muli.xyz vf28, vf28` halve the
  colour's RGB (not its alpha) before `ftoi0`, so the GS gets each RGB byte halved, truncated (checked 2026-12-13,
  R-16; `particlefog::sprite_color`).
- texture: the pack's one texture object (file 0x1200 in San Diego: a GS upload chain, TEX0_1 0x2000000599304000 =
  PSMT8 64 × 64 with a CT32 CLUT) carries the name `fx_particlefog_particle` (file 0x16B0) and is bound by name
  through the texture dictionary (FUN_0052C838), i.e. it is `texture/fx_particlefog_particle.tex` (64 × 64 PA8).

## Wind

`tune/vehicle/*.audwind` is the wind sound (audio, F-104 / A-05); the rain's wind is `m_windDir` /
`m_windStrength` / gusts above.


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

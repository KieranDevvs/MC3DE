# Small tune classes

Text tunes (`type: a` + `<class> { field value … }`) whose fields are registered with FUN_0055F7C0 (types: 1 bool,
5 int, 6 f32, 8 vec3, 9 vec4). Offsets are in the class object.

## `glowCondition` (`tune/effects/<city>_<weather>.glowcondition`, 13 files; FUN_0024CC98)

| Field | Type | Offset |
|---|---|---|
| `softGlowScale` | f32 | +0x30 |
| `softGlowMultiply` | vec4 | +0x20 |
| `starScale` | f32 | +0x60 |
| `starMultiply` | vec4 | +0x50 |
| `coneScale` | f32 | +0x90 |
| `coneMultiply` | vec4 | +0x80 |
| `stripeScale` | f32 | +0xC0 |
| `stripeMultiply` | vec4 | +0xB0 |

Per-weather scales and colour multipliers of the four light-glow sprite kinds (soft glow, star, cone, stripe); R-12 /
R-15.

## `mcSpotlight` (`tune/vehicle/default.mcspotlight`; FUN_001D6600)

| Field | Type | Offset |
|---|---|---|
| `colorr`, `colorg`, `colorb` | f32 | +0x10, +0x14, +0x18 |
| `brightness` | f32 | +0x1C |
| `xscale`, `yscale`, `zscale` | f32 | +0x20, +0x24, +0x28 |
| `xOffset`, `yOffset`, `zOffset` | f32 | +0x2C, +0x30, +0x34 |
| `m_hiBeamYScale` | f32 | +0x38 |
| `sharpness` | f32 | +0x40 |
| `falloff` | f32 | +0x44 |
| `m_aimTweak` | f32 | +0x48 |
| `m_hiBeamTweak` | f32 | +0x54 |

The headlight projection (R-12).

## `mcSenseOfSpeed` (`tune/vehicle/default.mcsenseofspeed`; FUN_001DC8A0)

| Field | Type | Offset |
|---|---|---|
| `m_sstBlurScale` | f32 | +0x30 |
| `m_sstBlurAlpha` | f32 | +0x34 |
| `m_agroColor` | vec3 | +0x70 |
| `m_zoneColor` | vec3 | +0x7C |
| `g_motionBlurFadeStart` | f32 | global 0x614840 |
| `g_motionBlurFadeEnd` | f32 | global 0x614844 |

The slipstream (`sst`) blur and the Agro / Zone ability tints, plus the motion-blur fade range (R-16).

## `mcIconGlobal` (`tune/vehicle/globaliconparams.mciconglobal`; FUN_002F0ED8)

Five indexed sets (names formatted with `%d`, i = 0..4): `m_laserStartColor<i>` vec4 +0x10 + 0x10·i,
`m_laserEndColor<i>` vec4 +0x60 + 0x10·i, `m_iconColor<i>` vec4 +0xB0 + 0x10·i; then `m_flagFlashColor` vec4 +0x100,
`m_flagFlashRate` f32 +0x110, `m_flagImmuneFlashRate` f32 +0x114. The over-car player icons and their laser lines
(multiplayer / race markers).

## Not read

- `tune/navanimcurs.hudanimatingcursor` (`hudAnimatingCursor { movingArrow.timeLimit … }`): neither the class
  name nor its field names occur in the executable.

# Special abilities and powerups (F-63)

## `tune/vehicle/{agro,roar,zone}.specialability` (`specialAbility`, fields FUN_0050FC98)

| Field | Type | Offset |
|---|---|---|
| `MaxAvailableCharges` | s32 | +0x0C |
| `SpecialAbilityIncreaseRate` | f32 | +0x10 |
| `SpecialAbilityDecreaseRate` | f32 | +0x14 |
| `SpecialAbilityDecreaseRateWhenActive` | f32 | +0x18 |
| `RequiredDelayTime` | f32 | +0x1C |
| `ThresholdSpeed` | f32 | +0x20 |
| `ThresholdDist` | f32 | +0x24 |
| `Force` | vec3 | +0x28 |
| `StrikeTorque` | vec3 | +0x34 |
| `StrikeTorqueVariant` | vec3 | +0x40 |
| `ShakeTime` | f32 | +0x4C |
| `ShakeScale` | f32 | +0x50 |
| `PlayerAccel` | f32 | +0x54 |
| `SpeedAndForceScale` | f32 | +0x58 |
| `DelayBetweenAgroStrikes` | f32 | +0x5C |
| `ScaleAgroBasedOnSpeed` | bool | +0x60 |
| `ImpactAffectsTraffic` | bool | +0x61 |
| `ImpactAffectsPlayer` | bool | +0x62 |
| `RandomSide` | bool | +0x63 |
| `AgroFeedback` | bool | +0x64 |
| `DecreaseWhenSlow` | bool | +0x65 |
| `TimeWarpStart` | f32 | +0x68 |
| `MaxTimeWarpDuration` | f32 | +0x6C |
| `PropStrikeIncrease` | f32 | +0x70 |
| `AmbientStrikeIncrease` | f32 | +0x74 |
| `PedStrikeIncrease` | f32 | +0x78 |
| `OpponentStrikeIncrease` | f32 | +0x7C |
| `ActiveIncreaseMultiplier` | f32 | +0x80 |
| `MinGaugeThreshold` | f32 | +0x84 |
| `FovOffset` | f32 | +0x88 |
| `DistScale` | f32 | +0x8C |
| `InTime` | f32 | +0x90 |
| `OutTime` | f32 | +0x94 |

The object embeds a `timeWarper` at +0x98 whose fields (FUN_0051C4D0) are registered into the same list, so the
files' `m_rSlowMotionDuration`, `m_rSlowMotionTimeWarp`, `m_rRiseScaleTimeWarp`, `m_rFallScaleTimeWarp` land at
+0x98 + 0x0C / 0x10 / 0x14 / 0x18.

## `tune/vehicle/{explosion,lookback}.timewarper` (`timeWarper`, FUN_0051C4D0)

`m_rSlowMotionDuration` +0x0C, `m_rSlowMotionTimeWarp` +0x10, `m_rRiseScaleTimeWarp` +0x14,
`m_rFallScaleTimeWarp` +0x18 (f32): the slow-motion effect for explosions and the look-back.

## Powerups (arcade): `tune/powerup/`

- `weapons.mcpowerupmgr` (`mcPowerUpMgr`): one nested block per powerup (Nitro, Ice, ReverseSteer, SwapPosition,
  StealthMode, Disrupter, Shield, Quad, Bouncy, Go, Stop, Teleport, Decoy, Guns, Missile), each read by
  FUN_002F2BB8 (from FUN_003CE178): `ActiveTime` f32 +0x08, `ActivateOnBump` bool +0x04, `Shootable` bool +0x0C,
  `ShootTime` f32 +0x10, `ShootRange` f32 +0x14, `DrawIcon` bool +0x1C, and a nested `SoundEffects` object with
  strings (32 bytes each) `PlayerStart` +0x1D, `PlayerFiring` +0x3D, `PlayerEnd` +0x5D, `TargetHit` +0x7D,
  `TargetEnd` +0x9D (bank:sound names, `""` = none).
- `powerup_<name>.mcpowerup` (`mcPowerup`, FUN_00553388): the pickup's look: scales `m_sphereScale` +0x0C,
  `m_glowScale` +0x10, `m_iconScale` +0x14, `m_powerupScale` +0x18, `m_groundGlowScale` +0x1C, `m_powerupWidth`
  +0x20, `m_rotRate` +0x24; heights `m_sphereHeight` +0x28, `m_glowHeight` +0x2C, `m_iconHeight` +0x30,
  `m_powerupHeight` +0x34; colours (vec4) `m_glowColor` +0x40, `m_sphereColor` +0x50, `m_iconColor` +0x60,
  `m_powerupColor` +0x70, `m_groundGlowColor1` +0x80, `m_groundGlowColor2` +0x90, `m_lightningColor1` +0xA0,
  `m_lightningColor2` +0xB0. (Four files, nitro, shield, stealthmode and teleport, head the block `parFileIO`; the reader skips the
  class-name token (tune.md), so they load the same; they have no lightning colours, which keep their defaults.)

Behaviour (gauge fill, strikes, time warp, powerup effects) is X-10.

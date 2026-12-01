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

## Run-time object (car +0x180; X-10)

The player-vehicle setup builds it at 0x50BF38: FUN_002DA4B0(obj, owner +0xE8 short, owner, tune = setup arg +0x50 →
+0x80), stored at car +0x180. Fields: +0x04 tune, +0x08 owner, +0x0C id (short), +0x0E maximum charges, +0x10,
+0x12 **charges** (s16), +0x14, +0x20 busy byte.

- Can fire (FUN_002DA558): charges +0x12 > 0 or the flag DAT_0061624E (an unlimited-charges switch), FUN_002DA4C8 false
  and +0x20 clear. The NITRO action uses it as the second choice when the nitrous (car +0x184) cannot fire and the
  nitrous object's +0x28 is clear (controls.md §3: flag 0x8), whose consumer FUN_002DABC0 activates it with
  FUN_002DA940(obj, 1); activation spends one charge (0x2DA9B4).
- Charges are reset to 0 by the reset at 0x2DA3E8, set (capped by +0x0E) at 0x2DA45C / 0x2DA4A0, and gain one at
  0x2DB598 in **FUN_002DB538, the powerup pickup**: type 0 adds one ability charge (when below +0x0E); the other
  types (≠ 0x10) start the powerup with that index from the list DAT_00618ADC +0x0C (vt+0x10 of its object), keeping
  the pickup position in +0x40.. and the type in +0x3C. So charges come from picking up powerups, not from a meter
  over time. Not traced yet: the `*StrikeIncrease` fields' use while an ability is active, the three abilities'
  effects (Agro strike force / torque, Roar push, Zone time warp).

## Which ability a car gets

The vehicle setup at 0x51038C asks three predicates of the car's vehicle-class entry (DAT_006E0170, stride 0x1C, built
from `tune/vehicle/vehicle.lst`; +0x08 the class index, hud.md) and loads the first that holds into the ability
object (+0xE4, through FUN_0050FC20) with its index at +0x30:

| Predicate | Holds when (DAT_00619ACC = −1, the default) | Tune | Index |
|---|---|---|---|
| FUN_004B2030 | `ForceITZ` set (entry +0x0E ≠ 0), or class ∈ {culture 0, performance 2, sportbike 6} | `vehicle\zone` | 0 |
| FUN_004B2080 | class ∈ {suv 1, luxury 3, copcar 9} and `ForceITZ` not set | `vehicle\agro` | 1 |
| FUN_004B20D8 | class ∈ {muscle 4, chopper 5} | `vehicle\roar` | 2 |

The predicates are tried in that order, so a `ForceITZ` car always gets Zone; classes 7 (dirtbike), 8 (atv) and 10
(copbike) without `ForceITZ` get none of the three. The cheat codes `allin` / `dfens` / `Rjnr` set DAT_00619ACC to 0 / 1 / 2, making only that predicate hold for
every car (cheats.md). FUN_0050FC20 loads the tune and, when the `hyperagro` cheat flag DAT_0061B1B8 is set and
DAT_00619B00 ≠ 2, overrides `Force` = (800, 800, −6000) and `PlayerAccel` = 50. Entry fields (FUN_004B22C8, one `Vehicle { … }` block each): `Name`, `Class` → +0x08 (index in the
0x619A40 table), `Manufacturer` → +0x0C (index in the `Manufacturer` list), `UIOrder` → +0x12 (−1 when absent),
`AiCORangeStart` / `AiCORangeEnd` (defaults 0 / 0xFF), `PerformanceBase` → +0x15, `PerformanceFull` → +0x18,
`Group` → +0x04, `TurboCharged` → +0x0D, `ForceITZ` (flag) → +0x0E = 1, `SpecialEdition` (flag) → +0x14 = 1. Three
LUXURY cars set `ForceITZ` (`vp_sc430_04`, `vp_sl500_04`, `vp_sl55_amg_04`), so they get Zone.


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
- The powerup list DAT_00618ADC +0x0C (FUN_003CDEA0, 15 slots of 0x3C bytes): objects built by FUN_002F1060(obj,
  name) with their kind at +0: 0 `+1 Nitro` (FUN_002F2D80), 1 `Ice`, 2 `Reverse Steering`, 3 `Swap Position`,
  4 `Stealth`, 5 `Disruptor`, 6 (FUN_002F39D8, 0x1C4 bytes; `Shield` by the name table's order), 7 `Quad Damage`,
  8 `Bouncy`, 9 `Go`, 10 `Stop`, 11 `Pulse`, 12 `Decoy`. The car's move object (vehicle record +0x44) points at the
  active one (+0x80, set by FUN_002DB2D0 when its vt+0x14 accepts the car); FUN_002DB4A0 returns its kind, or 16
  with none. So the AI / HUD tests "move state 4" mean the Stealth powerup and "5" the Disruptor.
- `powerup_<name>.mcpowerup` (`mcPowerup`, FUN_00553388): the pickup's look: scales `m_sphereScale` +0x0C,
  `m_glowScale` +0x10, `m_iconScale` +0x14, `m_powerupScale` +0x18, `m_groundGlowScale` +0x1C, `m_powerupWidth`
  +0x20, `m_rotRate` +0x24; heights `m_sphereHeight` +0x28, `m_glowHeight` +0x2C, `m_iconHeight` +0x30,
  `m_powerupHeight` +0x34; colours (vec4) `m_glowColor` +0x40, `m_sphereColor` +0x50, `m_iconColor` +0x60,
  `m_powerupColor` +0x70, `m_groundGlowColor1` +0x80, `m_groundGlowColor2` +0x90, `m_lightningColor1` +0xA0,
  `m_lightningColor2` +0xB0. (Four files, nitro, shield, stealthmode and teleport, head the block `parFileIO`; the reader skips the
  class-name token (tune.md), so they load the same; they have no lightning colours, which keep their defaults.)

### Pickup records (traced 2026-12-08)

The race's powerup list (race +0x80, loaded by FUN_005525C0 from `NumPowerUps n`; 0x4C-byte records, constructor
FUN_00551CA8 / defaults FUN_00551D88; reader FUN_00552DF0 → FUN_00552EA0 + FUN_005530A8; `mc3_assets::race::PowerUp`):
+0 `PickupType` (0x622FB8: 0 `Powerup`, 1 `Flag`, 2 `FlagReturn`, 3 `Respawn`; another word loops forever), +4
`ResetOnLap` (default 1), +6 `MysteryPowerUp`, +7 `DisableInAIGame` (both optional), +8 `SpawnInterval` (default −1),
+0x0C the current type (0x10 none), +0x10 the state, +0x14 a timer, +0x1C `Position`, +0x28 `Height`, `Radius a b`:
a → +0x34 (default 1), b → +0x2C with b² at +0x30 (default 2), +0x38 the type bits (+0x3C one word, +0x3E 15 types),
+0x48 the state vtable (0x634D90). `NumPowerUpTypes k` lists k names of the table 0x622F28 (`Nitro`, `Ice`,
`ReverseSteer`, `SwapPosition`, `StealthMode`, `Disrupter`, `Shield`, `Quad`, `Bouncy`, `Go`, `Stop`, `Teleport`,
`Decoy`, `Guns`, `Missile`); each sets its index's bit except `Decoy` → bit 1, `Bouncy` → bit 11 and `SwapPosition`,
which clears bit 3; a count that differs from the names found loops forever. A `Powerup` record is kept only when
the session's power-ups option (+0x1C: the set-up default 1 for tag and paint, MenuCustom's toggle, frontend.md) is
on. The shipped races hold 29,740 records (28,286 `Powerup`, 727 `Flag`, 727 `FlagReturn`) in the blitz, capture the
flag, detonate, paint and tag races.

- Pickup (FUN_00551500, offline): with the record in state 1 and its trigger test (state vt+0x10) passing for the
  car, the LCG DAT_006D5550 (× 0x343FD + 0x269EC3) draws r = (seed >> 16) & 0x7FFF and FUN_005518C8 hands the record's
  type (+0x0C) to the car's holder (FUN_002DB538, vehicle +0x14 +0x44, with the position +0x1C), then FUN_00552188
  draws the next type: from r mod 15 the first set bit going round (0x10 with none); FUN_005520F8 restarts the
  timer and sets state 0, or 3 (gone) with a negative `SpawnInterval`.
- FUN_002DB538 (the holder): type 0 (`+1 Nitro`) adds a nitro charge (car +0x180 +0x12) below its cap +0x0E; another
  type is taken only while the holder is empty (+0x3C = 0x10) unless forced (argument 3): the powerup object (list
  DAT_00618ADC +0x0C) is offered the car (vt+0x10), and the holder keeps the type (+0x3C), the position (+0x40..) and
  +0x4C = 1 (0 when the object is instant, +5 clear, or the holder's +0x78 is set).

- Run time (traced and ported 2026-12-08, `mc3::pickups`). The race load (FUN_003D49D0 → FUN_00550F00) reads the
  records, then FUN_00550FA0(manager, swap, nitro) files each at the head of the list of its 2 × 2 block of 40 m cells
  (FUN_00257C10 on the city manager DAT_00615B40: ⌊x / 40⌋ − +0x274, ⌊z / 40⌋ − +0x278; manager +0x10 = (cells
  +0x268 + 3) >> 2 lists, +0x14 = (columns +0x26C + 1) >> 1 a row; the link is record +0x44) and clears type bits
  12..14 always, 3 (`SwapPosition`) unless swap (two players, no opponents, race +0x18 = 0, offline, race type 10
  or 11) and 0 (`+1 Nitro`) unless nitro (reward 12 `NITRO` unlocked, FUN_004D4708 with default 1, or online).
  The defaults FUN_00551D88 leave every record in state 1 with no type (+0x0C = 0x10); the race start FUN_003DEAB8
  → race vt+0xA4 FUN_003DCFF0 → FUN_00550E90 gives record i the type drawn from i (FUN_00551D50 → FUN_00552188),
  state 1 and the timer +0x14 = clock DAT_0070E524 + interval +0x18 (FUN_00552230 sets +0x08 and +0x18).
- The race update FUN_003DD188 (after the triggers FUN_005A5BD0) runs FUN_00551188 offline: each local player
  (FUN_005512B0), then each opponent from the last (FUN_00551680; DAT_0070E584 +0x28 of them), then every record's
  vt+0x0C FUN_00551F58 (FUN_00551240): state 0 → 1 when the timer is up (FUN_00551C60: timer ≤ clock), state 2 →
  timer restarted and state 0. Per car: nothing when its nitro is full (car +0x180: +0x0E ≤ +0x12) and its holder
  (vehicle +0x44) has a type; else the records in the blocks (row − 1..row) × (col − 1..col) around the block of
  (x + 40, z + 40), each list from its head, skipping a record whose type is not 0 while the holder is full, of type
  0 while the nitro is full, and with +5 set for a racer whose record (+0x14 < 2) has +0x44 set (+5 is set only on
  the records a race builds along its checkpoints, FUN_005527A0, not on the `.rac` ones). The first record taken
  (FUN_00551500) ends the car's turn. Its test FUN_00551FF8 (state vt+0x10): the car's position now (vehicle +0x18
  → +0x34..) has y within [record y − 1, record y + `Height`] and lies inside the second radius in (x, z) (squared,
  +0x30), and the position before the physics step (vehicle +4 → +0x68 → +0x44) lay outside it.
- A race with the option on and no records of its own (+0x88 = 0) builds them along its checkpoints instead (ported,
  `Pickups::along`): the load set-up slot +0xEC of the checkpoint classes (FUN_003F3308: types 4..9, 16, 17, 18, 22,
  and autocross 21 through FUN_003F20F0) and of paint (FUN_003EB558) → FUN_00550F58 → FUN_005527A0, then
  FUN_00550FA0(manager, 0, nitro). Per checkpoint (race +0x28, 0x140 bytes, count +0x24): n = clamp(⌊w / 3⌋, 1, 5)
  with w = b (+0x124) − 3, less 3 more when w ≥ 3; an even n loses one in an ordered race (FUN_004B9ED0: types 7, 8,
  9, 19, 21, 22) whose `Arrow` value (+0x128) is below 9.5. Ordered: (dx, dz) = the unit way to the next checkpoint
  (the last one's: to the previous), record k at + (dz, −dx) · 6 · t, t from 0x6737E0 (n = 1: 0; 2: ±0.5; 3: 0, ±1;
  4: ±0.5, ±1.5; 5: 0, ±1, ±2). Unordered: + 6 · (x, z) from 0x673848 (1: 0; 2: (0.5, −0.5), (−0.5, 0.5); 3: (1, 0),
  (0.707, 0.707), (−0.707, 0.707); 4 and 5: the four diagonals at 1.1 / 1.4 and, for 5, the centre). The world's ray
  query (DAT_00619EEC +0x18 vt+0x60 FUN_004E76D0: the list mask 0xF takes all four object lists, FUN_004E4ED0 gets type and include masks −1 with nothing excluded, so any body, cars too) from 2 m above to 2 m below must hit; the record goes to the hit point (result
  +4..) with radius 3.5 (+0x34), second radius 4 (+0x2C), `Height` = c (+0x11C), `PickupType` 0, `ResetOnLap` 1,
  `SpawnInterval` 2, the types 0, 1, 2, 4..7, 9..11 and +5 set on the last checkpoint's. +5 makes a racer whose record
  (race +0x98 + slot · 0xA4 for a player, the AI racer's for an opponent) has laps left +0x14 < 2 and passed count
  byte +0x44 ≠ 0 skip the record. Live (atl_ordered_easy_alf_race02, `--powerups on`): 114 records, taken by the
  player and the AI racers, back 2 s later. The drawn pickup is under "Draw" below. The notice FUN_002DBE58(holder,
  type), from FUN_002DB538 when a charge is added or a type taken (a car without nitro takes the record silently):
  for a holder whose player index (+8) is one of DAT_0061B1E0's players with a HUD (+0x70 → +0x50), splash 21
  `splash_pickup` (manager +0x60: dynamic text, channel 0, 50 characters, standard animation, no sound) gets the
  powerup object's string (DAT_00618ADC +0x0C [type] +0xC4 → +8: FUN_002BE4C0 of the name the constructor passes,
  `+1 Nitro`, `Ice`, `Reverse Steering`, `Swap Position`, `Stealth`, `Disruptor`, `Shield`, `Quad Damage`, `Bouncy`,
  `Go`, `Stop`, `Pulse`, `Decoy`) and is queued, then the object's vt+0x38 FUN_002F11A8 plays its `PlayerStart`
  sound (+0x1D, from `weapons.mcpowerupmgr` block 0x622F28[type], FUN_003CE178 → FUN_002F2BB8;
  `Powerups:PWRUP_ACQUIRE` for every type) on its emitter (+0xC0, sound manager +0x28: group 6). Ported
  (`pickups::NAMES` / `BLOCKS`, `Taken::notice`; live: "Quad Damage" on taking pickup 112 of
  atl_tag_easy_long_map01). The held types' effects are below. `ResetOnLap` (+4) is written (the reader, the defaults, FUN_005527A0) and never read: the manager's
  functions do not test it and the one outside user of the records, the flag set-up FUN_003E0EF0 (through
  FUN_00551170), reads +0 and +7. The holder (vehicle +0x44) is emptied (FUN_002DADE8: +0x3C = 0x10, its timers and
  effect fields cleared) by the wreck recovery's flag-2 end (FUN_002C35F8) and a Last Man Out elimination
  (FUN_003F8E98); the port empties `Game::held` at both.

- **Draw** (traced and ported 2026-12-08, G-10: `pickups::draw`, drawn per view after the markers). Resources (FUN_00553618 at the level load 0x1AA1B4, freed by
  FUN_005538D8 at 0x1AA36C): textures `hud_pu_bubble` (DAT_00622FCC), `hud_pu_bkgrnd_glow` (DAT_00622FD0), the model
  `hud_powerup` (DAT_00622FD4), the `fx/powerup_icecube` / `fx/powerup_shield` effects, and per type (15) a tune
  object (0xC0 bytes, FUN_00553218 defaults) loaded from `tune/powerup/powerup_<name>.mcpowerup` (names 0x622F28,
  parFileIO keys by FUN_00553388) and the icon texture `hud_pu_<icon>` (icons 0x622F70: `Nitro`, `Ice`, `left`,
  `Swap`, `StealthMode`, `Disrupter`, `Shield`, `Quad`, `Bouncy`, `Go`, `Stop`, `impulse`, `Decoy`, `machineGun`,
  `Missle`). Tune offsets: +0x0C `m_sphereScale`, +0x10 `m_glowScale`, +0x14 `m_iconScale`, +0x18 `m_powerupScale`,
  +0x1C `m_groundGlowScale`, +0x20 `m_powerupWidth`, +0x24 `m_rotRate`, +0x28 `m_sphereHeight`, +0x2C
  `m_glowHeight`, +0x30 `m_iconHeight`, +0x34 `m_powerupHeight`, colours (4 floats) +0x40 `m_glowColor`, +0x50
  `m_sphereColor`, +0x60 `m_iconColor`, +0x70 `m_powerupColor`, +0x80 / +0x90 `m_groundGlowColor1` / `2`, +0xA0 /
  +0xB0 `m_lightningColor1` / `2`.
- Per view, FUN_00551970 (manager vt) walks the grid blocks within ±2 (±4 when session +0x50 = 1, back to 2 when
  FUN_00258088 holds) of the block of the camera (city manager +0x19C → +0x24.. + (40, 0, 40)) and calls each state-1
  record's vt+0x18 FUN_00552258 (skipping +5 records for a racer on its last lap, as the pickup does). A record with a
  type below 15 probes once (+0x41) down from its position by 1.3 × `Height` (the world ray query, mask 0xF) and keeps
  the hit as "grounded" (+0x40), then FUN_00553A20(0, 1, identity at the position, type, grounded): fade a =
  clamp(2 · (1 − d / 250), 0, 1) with d the camera distance (DAT_70000640..), then
  1. FUN_00554990: `hud_pu_bkgrnd_glow` on a camera-facing quad (the view's right DAT_70000610.. and up
     DAT_70000620.. × `m_glowScale`), centre + y `m_glowHeight`, colour `m_glowColor` with alpha × a;
  2. FUN_00553D70: at + y `m_iconHeight`, a matrix turned to face the camera (FUN_002410D8), the model `hud_powerup`
     scaled by `m_iconScale` tinted `m_iconColor` (alpha × a); then scaled by `m_powerupScale`, moved `m_powerupWidth`
     towards the camera, the icon `hud_pu_<icon>` on the quad (±1, ±1) in `m_powerupColor`;
  3. FUN_00554450: `hud_pu_bubble` on a camera-facing quad × `m_sphereScale` at + y `m_sphereHeight`, colour
     `m_sphereColor`;
  4. grounded only, FUN_00554F18: an untextured fan (33 vertices) at the position: centre (0, 0.1, 0) in
     `m_groundGlowColor1`, a ring of 32 points (DAT_00705698: the unit x axis turned about y by 2π·i/31) ×
     `m_groundGlowScale` at y 0.1 in `m_groundGlowColor2`, alpha × a.
  Colours go to the GS halved (rgb / 2, (alpha · 255 + 1) / 2). Blend: FUN_0052ECB8(2) before the glow writes ALPHA
  0x48 (additive); FUN_00553D70 sets FUN_0052ECB8(0) = 0x44 (normal blend), which stays for the icon, the bubble and
  the fan. The model's draw is wrapped in FUN_0052EE80(1) / (0): ZBUF (0x4E + context) ZMSK = !argument (vu1.md
  "Program 20"), so the model writes depth and the billboards do not. The rest of its state (traced 2026-12-08):
  FUN_00551970 sets lighting off, alpha test on (FUN_0052EBF0(1)), z test 2 and no z write; FUN_00553A20 lighting
  off (FUN_0052E8A0(0)) and fog off (FUN_0052EE00(0)); FUN_001EB948 draws under that immediate-mode state. Ported as
  `Pass::Unfogged` (unfogged, normal blend, depth write). The alpha test's function and reference are not set on
  this path but inherited from the player draw: its reset at 0x511AE0 (FUN_0052F678) leaves ATST 7 NOTEQUAL / AREF 0
  and FUN_001CCFE8 (via FUN_001CD4B0) ATST 5 GREATER / AREF 0; either way texels with alpha above 0 pass (GU-101). The port's view range is ±4 with one local player and ±2 otherwise (FUN_00258088's byte is 0 in
  every shipped city pack).

- **Powerup holder** (traced 2026-12-08, G-10; `mc3::powerups`). The per-type objects DAT_00618ADC +0x0C (FUN_003CDEA0;
  vtables 0x627EC0 Nitro .. 0x627BC0 Decoy, base 0x627F00) carry +0 the type, +4 `ActivateOnBump`, +5 (1 for Nitro
  only: FUN_002DB538's immediate use, never reached since type 0 returns first), +8 `ActiveTime` (10), +0x0C
  `Shootable` (constructors: Ice, Reverse Steering, Disruptor, Quad, Bouncy, Go, Stop), +0x10 `ShootTime` (5), +0x14
  `ShootRange` (20), +0x18 the search box 1.0 (no key), +0x1C `DrawIcon`, +0x1D.. the five `SoundEffects` names (32
  bytes each: `PlayerStart`, `PlayerFiring`, `PlayerEnd`, `TargetHit`, `TargetEnd`), loaded from
  `weapons.mcpowerupmgr` block 0x622F28[type] by FUN_003CE178 → FUN_002F2BB8. Slots: vt+0x14 start (1 for all), +0x18
  end, +0x1C shot start (1), +0x20 shot end (empty), +0x24 seek FUN_002F11F0, +0x28 per frame, +0x2C..+0x34 draws.
  - Fire: the controller's FUN_0050E578 sets flag 0x10 on an IN_ZONE press when FUN_002DB4C0 holds (a held type, no
    shot +0x78, no effect +0x80, car vt+0x34 free); FUN_0050CE60 calls FUN_002DB6A0(holder, flag 0x20 = LOOKBACK) →
    FUN_002DB190: not shootable → FUN_002DB250 → FUN_002DB2D0 (offline): vt+0x14, effect +0x80 for `ActiveTime`
    (+0x10), `TargetHit` on the vehicle's voice +0x48 (FUN_002D1BE8); shootable → vt+0x1C, shot +0x78 with +0x7C = 1,
    +0x14 = `ShootTime`, +0x30 backwards; then `PlayerFiring` on voice +0x48 (FUN_002D1AE0) and +0x3C = 0x10.
  - Update FUN_002DAEC8 (the vehicle update at 0x2C3734): a shot counts down and ends (FUN_002DB350: `PlayerEnd` on
    voice +0x4C through FUN_002D1B50, which stops +0x48 unless its +0x6C byte is 1: the voice class FUN_0044B0C8
    (vtable 0x632858) sets +0x6C when a sound has finished or been stopped (vt+0x20 FUN_0044BBE8 releases the voice and
    sets it; FUN_0044B8D8 sets it as an unflagged sound falls silent), so only a playing voice is stopped); while seeking vt+0x24 FUN_002F11F0
    searches without a target (FUN_002DB758: the players, then the AI racers, other than the shooter, through
    FUN_002DB8F8: a target not in Stealth whose position in the shooter's frame has |x|, |y| ≤ +0x18 gives −z, sign
    flipped for a backwards shot; the smallest in (0, ShootRange)), and with one, after 0.25 s, hits (FUN_002F1288 →
    FUN_002DBCF8: the shot ends; FUN_002DB6E0 on the target: Shield → FUN_002F3B38, Stealth → nothing, else its effect
    ends and FUN_002DB2D0 applies the type). An effect counts down with vt+0x28 each frame and ends at 0 (FUN_002DB3F8:
    vt+0x18, `TargetEnd` on +0x4C). The rest (+0x34, +0x4C, +0x60, +0x74) are timers of the draws.
  - Reset FUN_002DADE8: the effect and the shot end, then every field is cleared.
  - Effects: Nitro +0x10 FUN_002F2DC8 adds a charge (unused, see +5); Ice FUN_002F2E58 / 2E70 override flags car
    +0x16C = 0x80 / 0 (the wheels' grip / 10, vehicle-physics.md "Grip scale"); Reverse Steering 0x40 (steer negated);
    Stop 2 (full brake); Go FUN_002F5C90: 9 and the nitro fired with the unlimited flag; Shield FUN_002F5A68 / 5AB0 the
    damage object's mode 2 (× 0) and +400 = 1 (per frame FUN_002F3E80, draw FUN_002F4788, deflection FUN_002F3B38;
    traced 2026-12-08, draw state only: the deflection writes a ring record (8 slots +0xCC.., 0x18 bytes: the
    direction from the car to the shot, y + 0.5, renormalised, into the car's frame, +0xDC = 2.5, +0xE0 = 1) and adds
    2 to the glow +0x190; per frame the glow adds min(damage +0x34 / 10000, 1) (an impact ≥ 0.9 of that also
    sprays FUN_001D5410 sparks at the damage object's contact point), a hit above 0.1 records a ring at most every
    0.25 s, the glow decays by +0x19C · dt and is clamped to [0.1, 1], and each ring's age +0xD8 counts up);
    **Shield's draw** (traced 2026-12-14): the constructor FUN_002F39D8 (0x1C4 bytes, sub-vtable 0x627D40 at +0xC8)
    sets the eight ring records +0xCC.. to direction (0, 0, 1), age +0xD8 = 100, length +0xDC = 1, deflection byte
    +0xE0 = 0, and +0x18C (the next ring) 0, +0x190 (the glow) 0.1, +0x198 −0.033 (0xBD072B02), +0x19C 1.8 (the glow's
    decay rate), +0x1A0 0.313, +0x1A4 0.113, +0x1A8 1, +0x1AC 0, +0x1B0 3, +0x1B4 4 (int), +0x1B8 0.8, +0x1BC 0.7,
    +0x1C0 1.358; the start FUN_002F5A68 sets the glow to 1. The glow FUN_002F3E80 and FUN_002F3B38 are above (a
    hit's ring: +0xD8 = 0, +0xDC = the impact, +0xE0 = 0, the direction the damage object's contact point +0x38..
    normalised (car frame); a deflection's: +0xDC = 2.5, +0xE0 = 1, the direction from the car to the shot with y
    + 0.5, renormalised and turned into the car's frame by the inverse of its rotation (FUN_00240E80); +0x194 the
    clock at the last ring). The draw FUN_002F4788(this, owner): the place p = the instance's (owner +0x18) matrix ×
    its bound's (instance +4 → +0xC) centroid +0x20.. when the bound's byte +6 is set, else the matrix position
    (FUN_0046BD48); s = |the car bound's AABB max z (FUN_0025D950(owner +4) +0x1C)|; the local matrix L = the car's
    rotation rows × (s · 0.8, s · 0.7, s · 1.358) (+0x1B8..+0x1C0), no translation; the bubble's matrix = rotY(t) ×
    L (FUN_0023F0F8 / FUN_0023F7B8, t the clock DAT_0070E524, so it turns about the car's y at 1 rad/s) at p. A first
    matrix with rotY(−0.35 t) is built and overwritten unused. g = clamp(glow, 0, 1). The view is copied into the
    256 × 256 `__metalflake__` texture DAT_00616220 as Stealth's (FUN_002F4550: target DAT_0061462C, vt+0x70, the
    viewport DAT_0070E50C +0x16C..+0x178 into (0, 0, 256, 256) by FUN_002AE670, vt+0x74, the viewport restored);
    then a light rig as Roar's ring (FUN_002A68F0 / FUN_002A69E0 / PTR_FUN_00615D08, direction (0, −1, 0) words);
    VU1 0x35 = (0.5 sin(t · +0x1B0) + 0.5 lerped from +0x1AC to +0x1A8, 0, +0x1A4 + (+0x1A0 − +0x1A4) · g, 1)
    (FUN_003B5FF0; FUN_0041C8B0 is the sine), the GS colour DAT_70000080 = (0.25 + 0.35 g, 0.25 + 0.35 g, 1) with
    alpha ((int)(g · 255) + 1) >> 1, 0x34 = (0, 1, 0, 0) and sixteen (0, 0, 1, 0) at 0x318.. (FUN_002F42E0), 0x33 =
    +0x198 · glow (FUN_002F4250, −0.033 · glow); the render states before the model (0x2F4F2C..0x2F4FE8, the
    scratchpad block, models.md "Material render states"): blend set 0, depthfunc 2, depthwrite 1, cull 0 (the
    depthwrite 0 at 0x2F4C20 and FUN_002F4550's 0 are the copy's); the model DAT_00622FDC vt+0x20(0, matrix, 0, 0, 0,
    0). The material draw `distort` vt+0x28 FUN_003C39C0 → FUN_003C3A60(.., 0) sets state 8 to 0x80FFFFFF and replays
    `distort.shadert`'s stream (FUN_002B2118: `lighting dir`, `depthfunc closerequal` = 2, `blendset normal`,
    `colorwrite rgba`, `alphafunc always`) before the flush, so the colour above never reaches the GS: the bubble draws
    with base colour 0x80FFFFFF, normal blend, ZTST GEQUAL and depth written (traced 2026-12-21). FUN_002F4550's copy
    writes RGB only (state 9 = 7, blend 5 overwrite, depthfunc 1); the texture's alpha is the car paint render's 0x80
    (FUN_002CE830's alpha-only `none` sprite, customisation.md), so the copy passes are opaque (As = 1). That model is `fx/powerup_shield` / `powerup_shield` (FUN_003B1768, set up at
    0x553738 beside `hud_powerup` and Ice's `fx/powerup_icecube`): `pSphere3.mesh` (radius 1) with
    `distort.shadert 3 __metalflake__ fx_no_alpha fx_shield_tex.tex`, so the cloak's three passes with the shield
    texture in the env-map pass. Then FUN_00526D00(0x61C2B8) and the rings FUN_002F50B8(this, owner, L) (state:
    FUN_0052ECB8(2, 0x80), FUN_0052EE80(0), FUN_0052EC98(2), FUN_0052E8A0(0), FUN_0052EF40(1, 1), FUN_0052EEC0(1),
    FUN_0052EC30(1), restored after; no fog setter, so the immediate-mode fog bit FUN_0052EE00 is the last setter's in
    the view draw: on from the particle library FUN_001D9558 at 0x511C74, off again after it by the snow, the
    live explosion draw, live sparks, an accepted light-trail point, the sun or a drawn pickup; GU-162).
    `BoltState` starts fogged per view (0x1D961C). Snow's gate at 0x511CA4..CC0 suffices even without
    flakes (0x568E48). The explosion switch precedes the sprites (0x1C2D40), sparks require a live count
    (0x1D5C78) and subpixel trail moves skip the switch (0x1D1294..A4). The sun must pass its colour
    checks (0x250038), and a pickup must actually draw (FUN_00553A20). The bolt uses the unfogged
    additive pipeline if any switch ran. For the ring draw, each record with age a < length l, f = a / l, from the direction d (car
    frame): a hit's ring (+0xE0 = 0) draws a lightning bolt FUN_001D2CD8(f, 1, d, d', L, colours (0.25, 0.25, 1, 1)
    → (0.25, 0.25, 1, 0), depth 4, a rand, 2 branches; bend (0, 2, 0), jitter (1, 1, 1), bytes 0 / 0) to a random unit
    d' (draws 2r − 1, r, 2r − 1, normalised; the seed a fourth draw & 0x7FFF); a deflection's throws
    int(15 k²) sparks, k = clamp(1 − f − 0.5, 0, 1), at d · L (L has no translation), moving at the unit d scaled by
    6 + 3r through the car's rotation × (1 − f) (+ 2 + 2 on y) + the body velocity (owner +4 → +0x68 → +0xC +0x40..)
    × 0.8, spread (1, 1, 1), colours (0.2, 0.2, 1, 1) → (0.2, 0.2, 1, 0), and a bolt FUN_001D2CD8(f, 1, 1.6 d, d',
    the instance matrix, the hit's colours, 5, a rand, 3; bend (0, 2, 0), jitter (1, 1, 1), bytes 1 / 1) to a random d'
    (6r − 3, r, 6r − 3, normalised). L's translation is zeroed (0x2F4A68..0x2F4A70, f4 = 0 from 0x2F4858) and FUN_001D2590
    draws through the matrix 0x6BBB70, so the hit's bolt (through L) and the deflection's sparks (from d · L) are
    placed about the world's origin, not the car (checked 2026-12-14; ported as the game does). The bolt (FUN_001D2CD8) is a recursive midpoint subdivision
    (FUN_001D2248 / FUN_001D2B28 / FUN_001D2590, branches by FUN_001D2B40, its own LCG DAT_00694E00), shared with the
    shot's draw; traced and ported 2026-12-14 (particles.md "Lightning bolts", `bolt.rs`). The deflection FUN_002F3B38
    (this, a1, target): a1 is the shooter car instance's +0x34 (FUN_002DB6E0 from FUN_002DBCF8 with the shooter's holder
    +4), so the direction is from the target car to the shooter car; the record written is the next one whatever it
    holds. Ported 2026-12-14 (GU-162): the glow FUN_002F3E80 (`ShieldFx::tick`, as the
    Shield's vt+0x28: one object for every car, the glow decaying by glow · 1.8 · dt), its start, and the bubble
    (`ShieldFx::bubble`, `mc3_render::Distort`; the export `powerup_shield.glb` and the car bound's centroid
    `Bound.Centroid`; since 2026-12-21 over its own copy at the holder draw's point after the pickups, with its rings'
    bolts after it, `Renderer::set_effects`, and base colour 0x80FFFFFF with depth written); the decompile's rig is three directions (0, 1, 0), colours 0, ambient 0.5
    (the cloak's lit colour). The damage object's +0x34 is the response's raw impact (|impulse| less its upward part,
    before the scale; 0x2D43CC) and +0x38.. the pair's first contact point on the car's own side (pair +0x20 / +0x2C,
    0x2D2E18) turned into the car's frame (0x2D4368..). +0x34 is zeroed by FUN_002D4E40, which the owner update
    FUN_002C35F8 calls after the holder update FUN_002DAEC8 (0x2C3734), so the Shield's tick reads the frame's last
    impact first.
    Quad mode 0x10 (× 16); Stealth FUN_002F3860 / 38C0 the ghost (race.md, Last Man Out) with +0x281 flickering
    while less than 1 s is left (FUN_002F37B0, rand < time left); the flag is the cloaked draw (traced 2026-12-08; ported as `Car::cloaked` / `Renderer::set_cloak`, GU-103): the car's
    light setup FUN_002FB1B8 is skipped and FUN_002FB3B0 zeroes the three light colours with ambient 0.5, the
    headlight / shadow draws FUN_002FD4A8 and FUN_002FC880's lit material are skipped (FUN_002F79E8(.., 0), colour
    0.25), and the body draw FUN_002FD818 copies the viewport (DAT_0070E50C +0x16C..+0x178) into a 256 × 256 area
    (FUN_0052EF00 / FUN_0052AFB0, depth write off) and draws with the vehicle model object's shaders +0x386C
    (`distort.shadert`, VU1 program 16 `distort_dc`, vu1.md: the screen position pushed along the normal) for the
    body and +0x3870 (`rider_stealth.shadert`) for the rider, in place of the normal ones (traced 2026-12-21, GU-103:
    the override DAT_00615D80 makes the model draw FUN_002A98C8 draw every batch through it, so the wheel models
    FUN_00304278 draws through FUN_003B23C8 are cloaked with the body, and the rider's head with the rider;
    `rider_stealth` is one `skinned_fresnel` pass of `__envmap__` under the cloak's mem 53 (0.4, 0, 0.2, 1), alpha
    ⌊clamp(n_c.w + 1, 0, 0.2) · 128⌋ / 128, normal blend, depth written). Only the viewer's own car draws cloaked: the
    draw flag (0x2FD8C4..0x2FD92C) is cleared by +0x281 for every car but the viewer's (owner +0x5E clear, +0x5D =
    DAT_0061B1E0 +4), and passes 0x100 (body 0x2FDC40, rider 0x2FEF5C) and 0x400 (lamps FUN_0030FE30) test it; the drop
    shadow FUN_003035D0 and the neon strips also need +0x281 clear (0x2FDB2C); pass 4's light and neon reflections are
    drawn regardless. So another racer in Stealth, or a Last Man Out ghost, is invisible but for its road reflections
    (`powerups::cloak_draw`); Disruptor FUN_002F3950 / 3988 the player's
    FUN_00514528 object +0x80 = 1 / 0; Bouncy FUN_002F5BD0 / 5C18 vehicle +0x50 → +0x54 / +0x58 → +0x5C = 0.01 (the
    old values kept); Swap Position FUN_002F34C0 (at the end) trades the rigid body's orientation and position (+0x60..+0x8C),
    velocity (+0x40, FUN_0057C108 with the momentum) and spin (+0x4C, FUN_0057C1D8 with the angular momentum) with
    the vehicle list DAT_0070E584's entry 1 (+4 → +0x14; the list, FUN_0051B290, holds the player slots of
    DAT_0061B1E0 (+0x28 of them, 1 offline) and then the AI racers whose record +9 is set: no `NonCompetitorAI`, not a
    cop), so offline the first competitor racer; the two FUN_001C6A08 calls are empty. No pickup draws it (the key
    clears bit 3);
    Pulse (vtable 0x627C00: vt+0x14 FUN_002F5DF8, vt+0x18 FUN_002F5FC8 empty, vt+0x28 FUN_002F5ED0; constructor
    0x2F5D68: +0xCC 150000, +0xD0 0, +0xD4 40, +0xD8 50, +0xDC 80, +0xE0 −0.1, `ShootRange` 50, not shootable) starts
    a blast at the car's position raised by +0xE0 (FUN_002BF9F0, kept in holder +0x20) and an explosion
    (FUN_001C2430(0.4, 4, 0, the car's matrix, 8, −1, car), +0xE4); each frame both follow the car. The blast
    (FUN_002BF9F0(strength S, m, r0, r1, rate)): a free slot of the 12-slot pool DAT_006160A8 (instance type 11,
    vtable 0x627418, FUN_002BF510; +0x9C busy) is added to the physics world (DAT_00619EEC +0x18 vt+0x88, list mask
    0xF), with a sphere bound at +0x50 (vtable 0x633750, type 0xE, FUN_0049F7A8): radius +0x38 = r0 (40), +0x5C = S,
    +0x60 = r1 (50), +0x64 = rate (80 m/s), +0x68 = m when positive (else 1), +0x6C growing, +0x74 the time left
    (r1 − r0) / rate = 0.125 s, +0x78 the strength's per-frame factor 1, +0x8C mode 1. The pool update FUN_002BF8F0
    (once a frame) → FUN_0049F990: the time runs down, S ·= +0x78, and at < 0 (or S = 0) the blast leaves the world
    (FUN_004E9718); while growing the radius += rate · dt up to r1. Against another bound the sphere records force
    contacts (FUN_004A1E78, the force at contact +0x48): for a sphere of radius R at distance d from the centre
    (FUN_004A00A8), and for each end of a capsule within r + R (FUN_004A0368), with D² = max(d², R², m²), F =
    S·π·(R² − (D² − R² − r²)² / 4D²) for r < D, else S·π·R²(1 − R²/D²), along the line between the centres. The solver
    applies these force contacts as forces on the other body and a car's hull takes the polygon test FUN_004A07C0
    (damage.md "Blasts", 2026-12-14). Ported 2026-12-14 (`powerup_effect` / `powerup_tick`, `powerups::PULSE`): the
    blast (harmful 0, so it pushes and never damages; no `weapons.mcpowerupmgr` block, so the constructor's values)
    and the flag-8 explosion with the car as its owner, both moved to the car each frame of the effect by vt+0x28
    (FUN_002BFC98: an identity matrix at the raised position; the object's matrix +0x00..+0x2C); the blast's u16 +0xA
    takes the car instance's +0xA (reset flags only). Its own car is spared: the car's contact callback FUN_002C4418
    (vt+0x4C) zeroes the pair's contact count when the holder's active type FUN_002DB4A0 is 11 and the other object is
    the holder's blast (+0x20) (0x2C4460..0x2C4480; the centre is below the hull, so its underside would be lit).
    Ported 2026-12-22 (`Car::blast_forces`' `own`). Live (PCSX2, San Diego CTF): the car keeps its motion, parked and
    at 12 m/s, and a parked Hummer H3T (3100 kg) 6 m to the side leaves at 23.7 m/s, as S · A · cos on its hull's
    4.33 m² side for 0.125 s gives;
    Decoy nothing. Bouncy's fields: owner +0x50 is the car tune (FUN_002DFE50), +0x54 / +0x58 its WheelFront /
    WheelRear data, +0x5C SuspensionDampCoef, read only when the springs are rebuilt (FUN_00267D60's damper
    c = 2·D·√(k·p)). The Disruptor's player flag +0x80 is read by the player draw FUN_00511DC0.. (0x511E84): set, it
    draws the overlay object DAT_00614610 (FUN_001C70A8 → FUN_001C70E0; traced 2026-12-14 below); an
    AI racer's (+0x5E set) is left alone and its route speed is scaled by 0.75 (FUN_003FA988 reads the holder).
  - **The Disruptor's overlay** (traced 2026-12-14): built once by FUN_001C7038 (0xA0 bytes, FUN_001C6D28, from
    0x1AA1BC): +0 the texture `fx_disrupter_plasma` (FUN_00521ED0), +4 0, byte +8 0, byte +9 1 (FUN_001C70A8 draws
    FUN_001C70E0 when set, else FUN_001C7CE0, not traced), +0xC −0.011, +0x10 −3.237 (the distance along the camera
    z), +0x14 / +0x18 2.33 / 2.33 (the sphere's x / y scales), +0x1C / +0x20 1.653 / 1.26 (the quads' x / y scales),
    +0x24 1.9, +0x28 0.425; three layers: colours +0x30.. (0.681, 0, 0, 1), (0.534, 0.342, 0, 1), (0, 0.527, 0.237,
    1) (the third corrected 2026-12-22 from the live object), U rates +0x60.. (0.08, 0.14, 0.4), V rates +0x6C.. (0.15, 0.2, 0.159) (DAT_0063C868..), offsets +0x78.. /
    +0x84.. 0, U-sine bytes +0x90.. (0, 1, 0), V-sine bytes +0x93.. (0, 0, 1). The draw FUN_001C70E0 (cull off
    ZTST ALWAYS FUN_0052EC98(1), fog off FUN_0052EE00(0), lighting off FUN_0052E8A0(0)): with the camera rows x / y / z and position from the scratch
    camera (0x70000030..0x7000005C), the centre c = position + z · (+0x10) (3.237 m ahead), f = (+0x24 − 1) · ((the
    view's angle DAT_0070E50C +0x19C − 40) / 30) + 1; FUN_001DCCF8(+0x28, the player's slot) writes (0.5, 0.5, 0.5,
    0.425) into the per-view blur table DAT_00614738, read only by the dead per-view blur FUN_001DCD90 (R-16); the quad
    matrix rows x · (+0x1C · f), y · (+0x20 · f), z at c, with x × 2 (two local players, DAT_00619B10 +0x50 = 2,
    frame width DAT_0070E510 ≠ 720), × 2.6 (two players, width 720) or × 1.3 (one player, width 720); texture +0,
    blend FUN_0052ECB8(2, 0x80), no depth write (ZMSK 1, left by the pickup draw FUN_00551970, 0x511D68). Drawn in
    the race and its pause (App_UpdateWorld skips the step FUN_00433440 there, so DAT_00618E20 keeps its last value and
    the layers scroll on); in the Instant Replay (DAT_00619958 +4 = 3) only when FUN_00514A30(player +0x6C) holds, an
    on-board shot (glow.md "FUN_001DC108"; traced 2026-12-20): per
    layer i the offsets u += U rate · dt · 0.25, v += V rate · dt · 0.25, each kept to its fraction; s = sin(2π u)
    when the U-sine byte is set, else u (t likewise); a strip of four vertices (−1, −1), (−1, 1), (1, −1), (1, 1)
    (z 0) with UV (s, t) + (0 / 1, 0 / 1) and the colour (rgb · 255 halved, alpha (a · 255 + 1) >> 1), FUN_0052F058(0)
    around them (GS register 0x46 COLCLAMP = 0, then 1: each layer's sum keeps its low byte, so bright pixels wrap round;
    2026-12-22). Then the view is copied into `__metalflake__` (DAT_00616220 through DAT_0061462C, FUN_0052AFB0 0, 0,
    256, 256 from the frame W × H, blend 0xE) and, with one local player, the Shield's sphere DAT_00622FDC is drawn
    in front of the camera: rows x · (+0x14 · f), y · (+0x18 · f), z (unscaled) at c, turned about its y by
    DAT_00614614 (+= dt, kept in [0, 2π); FUN_0023F2D0 turns the x and z rows: x' = x cos a − z sin a, z' = x sin a +
    z cos a), Roar's light rig, VU1 0x33 = +0xC (−0.011), 0x34 / 0x318.. as the Shield, 0x35 =
    (1, 0, 0, 1), and the render states (0x1C79D8..0x1C7AB0) depthfunc 1 (ALWAYS), depthwrite 1, basecolor 0x80FFFFFF and
    blend set 5 (DAT_7000006C: state 3, FUN_002AD1D8's overwrite 0x80_000000A8, not a depth test), material 0x614618;
    then FUN_00526D00(0x61C2B8). The material draw (FUN_003C3A60, as the Shield's) replaces the blend and the test with
    the template's `blendset normal` and `depthfunc closerequal`, so the sphere blends normally, tests GEQUAL and writes
    depth; the copy (FUN_0052EF40(1, 0)) writes RGB only (traced 2026-12-21).
    Ported 2026-12-14: the three quads (`powerups::DisruptorOverlay`, a `DynKind::AdditiveAlways` layer); the sphere
    2026-12-14 (`DisruptorOverlay::sphere`, the Shield's model through `mc3_render::Distort` with word 0x33 −0.011 and
    0x35 (1, 0, 0, 1), so its third pass adds nothing; GU-162). Since 2026-12-21 both are drawn from the effect list
    (`Renderer::set_effects`) after the holders' draws: the quads, then the sphere's own copy of the frame so far, then
    the sphere with depth written.
  - **The shot draw** (traced and ported 2026-12-14, `powerups::ShotDraw`): FUN_002F1868(type, owner, backward), from
    the holder draw while a shot runs. The colours are the type's tune object DAT_00711BC0[kind] (the
    `powerup_<name>.mcpowerup` record) `m_lightningColor1` / `2` (+0xA0 / +0xB0; FUN_00553218's defaults (0.85, 0.85,
    0.95, 1) / (0.25, 0.25, 0.95, 0)). State: additive FUN_0052ECB8(2, 0x80), ZMSK 1 FUN_0052EE80(0), depth test
    FUN_0052EC98(2), lighting off. Without a target (holder +0x28 null): two bolts FUN_001D2CD8 through the shooter
    instance's matrix from (0, 0.5, 0) to (2 e0 + 5, 0, −ShootRange) and (−2 e1 − 5, 0, −ShootRange) (+ShootRange
    backward), front 0.5, width 1, colour 1 with its alpha halved → colour 2, depth 5, three branches, bends (−7, 0, 0) /
    (7, 0, 0), jitter (1, 0.5, 1), bytes 0 / 1 (0x2F1C90..0x2F1DEC), seeds DAT_006162E4 and × 10000; then unless
    DAT_00619958 +9 is set, DAT_006162E4 = (int) DAT_006162E8, DAT_006162E8 += DAT_006162EC (1) and e0 / e1
    (DAT_006162F0 / F4, 0.3245 / 0.2342 in the image) take two shared draws. With a target: FUN_002F1360(holder
    +0x2C, type, the shooter's matrix with its position − its z row + (0, 0.5, 0), the target's position + its y row
    × 0.5, 1, the target body's velocity, the target in Shield): two bolts (matrix 0x6BBB70) from that position to the
    target point, front held × 5, colour 1 → colour 2 (the defaults (0.85, 0.85, 0.95, 1) / (0.25, 0.25, 0.95, 0.5)
    replaced), depth 5, three branches, bends ±3 (−d.z, 0, d.x) with d the unit direction from the target point to
    the start (0x2F1584 / 0x2F1624), jitter (1, 1, 1), bytes 0 / 0, seeds DAT_006162D8 and × 10000, then DAT_006162D8
    = (int) DAT_006162DC, DAT_006162DC += DAT_006162E0 (1) unless paused; and unless the target is in Shield,
    int((1 − front) · 50 · 30 · dt) sparks (particles.md "Sparks"). Ice's effect draw FUN_002F2E80 (vt slot of the Ice
    object): `fx/powerup_icecube` (DAT_00622FD8; `distort.shadert 3 __metalflake__ fx_icecube.tex __envmap__`) under
    the car's rows × (|AABB max x · 2.2|, |max y| (× time left / 2.5 below 2.5 s), |max z · 2.2|) at its position,
    culled by FUN_00531710 and an occlusion test FUN_0039E8E0(|max| · 1.2); the view copy FUN_002F4550, ZMSK 1, a rig
    (directions (0.707, −0.707, 0), (0, 1, 0), (0, 1, 0), colours 0.25 / 0 / 0, ambient 0.25), word 0x33 = Ice +0xCC,
    word 0x35 = (0.5, 0.2, 0.7, 1), the model's vt+0x20 with (0.2, 0.2, 0.9, 0.2) as its second argument. The Ice
    object (constructor 0x2F2E00, vtable 0x627E80: vt+0x14 / +0x18 FUN_002F2E58 / 2E70, the draws 0x627EAC FUN_002F1868
    and 0x627EB0 FUN_002F2E80) has +0xC8 the vtable, byte +0xC 1 and +0xCC −0.035 (0xBD0F5C29). The rig's colour slots
    are at +0x54 / +0x60 / +0x6C and the ambient at +0x78 (the Shield's 0.5 likewise). Ported 2026-12-14 (GU-162).
  - The AI's use: opponent-ai.md "Powerup use" (FUN_003FD3F0 / FUN_003FD130, fired through the driver's flags).
    Ported: the holder, the sounds, Ice, Reverse Steering, Stop, Go, Shield's and Quad's damage modes, Stealth's
    ghost and its +0x281 (the cloaked draw and FUN_002F37B0's flicker, checked against the disassembly 2026-12-14:
    with the effect's time left t < 1, +0x281 = (rand × 2⁻¹⁵ < t), nothing at t ≥ 1), Bouncy, the Disruptor on the AI,
    Swap Position, Pulse, the AI's use. The Disruptor's overlay quads, the
    Shield's glow, bubble, deflection and rings, the shot draw and Ice's cube (2026-12-14, GU-162). `ActivateOnBump` (+4) has no
    reader found (a scan of the loads through the type table DAT_00618ADC +0xC).
  - **Bump transfer** (traced 2026-12-08; G-02): holder +0x31 marks the race's "it" (tag) or flag carrier (capture
    the flag), +0x34 a cooldown counted down by the update FUN_002DAEC8. FUN_002DBD58 / FUN_002DBD70 set +0x31 = 1
    and +0x34 = 3 s, FUN_002DBD88 clears +0x31. Tag: FUN_003CEC20 makes the vehicle list's racer it (race +0x12C4)
    and sets every racer's holder +0x38; capture the flag: FUN_003E3120 (taken), FUN_003E3258 (dropped / returned,
    FUN_002DBD88 and the damage mode 1 cleared, FUN_002D2888). On a car contact (0x2D3D7C) FUN_002DBAC0(holder, the
    other car's index, 0x80 set for an AI racer, mapped past the player slots) runs when the other car has a holder,
    this holder has +0x31 and its cooldown is out and its effect is neither Shield nor Stealth: race vt+0xAC(this
    index, other index): tag FUN_003CF538 and capture the flag FUN_003E3970 move +0x31 to the other car (its 3 s
    cooldown), set race +0x12C4 or the carrier, and update the HUD (FUN_003CED40 / FUN_003E3EE8). Tag's is ported
    (race.md "Tag", `mc3::tag`). FUN_002DBC10 (from
    0x1B5ED8 and itself) ends a shot and forces a held type (FUN_002DB538 argument 3).

Behaviour (gauge fill, strikes, time warp) is X-10.

### An active effect's arcs and an ended one's icon (traced 2026-12-22, GU-191)

FUN_002DBD90 (each session player's holder, then the AI racers') draws a running effect through its type's vt+0x30 and
one that ended less than 1 s ago through vt+0x34. Ice and Shield have draws of their own (above); every other type uses:

- **vt+0x30, FUN_002F1F18** (FUN_002F39B8 only calls it): nothing without `DrawIcon` (0 for Nitro, StealthMode, Shield
  and Teleport). The type's icon, FUN_00553A20 with 0.5 taken from its height and scale 0.25, stands at holder +0x68:
  the car's position when its *previous* effect ended (FUN_002DB3E0), or the world origin before one has. So it is
  not on the car, and is seen only near that spot. Then, where vt+0xC is 1 (all but Stealth and Pulse), two lightning
  bolts FUN_001D2CD8 through the car's matrix, each between two random unit points drawn afresh each frame. They
  share a front, DAT_006162F8, + 4 · dt; past 2 it returns to 0 with new bends (random state 0x6BEAA8). Their seeds
  DAT_00616300 start at 0x933 and 0x21E2 and rise by 1 a draw; depth 5, 2 branches, jitter (1, 1, 1) at the ends too, colours
  `m_lightningColor1` → `m_lightningColor2`.
- **vt+0x34, FUN_002F29F8**: the same icon at the same point (now where this effect ended), its scale 0.25 · the time
  left of the second.

The holder's draw for a held, unfired powerup (+0x78 with +0x7C = 0) and the branches on +0x4C / +0x50 are never
reached. Port: `powerups::EffectArcs`, `powerups::icons`, `Holder::{position, ended, end_point}`; test
`an_effect_draws_arcs_and_leaves_its_icon`. Seen in a run: Quad's and the Disruptor's arcs. One difference: the
bolts' fog switch is one per view, so a shot's bolts drawn before the first icon are unfogged with those after it.

## Run-time object (car +0x180; X-10)

The player-vehicle setup builds it at 0x50BF38: FUN_002DA4B0(obj, owner +0xE8 short, owner, tune = setup arg +0x50 →
+0x80), stored at car +0x180. Fields: +0x04 tune, +0x08 owner, +0x0C id (short), +0x0E maximum charges, +0x10,
+0x12 **charges** (s16), +0x14, +0x20 busy byte.

- Can fire (FUN_002DA558): charges +0x12 > 0 or the flag DAT_0061624E (set only around frenzy's forced fire FUN_002F5C90, which sets it, calls FUN_002DABC0 and clears it; its reset path 0x2F5CD8 clears it too), FUN_002DA4C8 false
  and +0x20 clear. The NITRO action uses it as the second choice when the nitrous (car +0x184) cannot fire and the
  nitrous object's +0x28 is clear (controls.md §3: flag 0x8), whose consumer FUN_002DABC0 activates it with
  FUN_002DA940(obj, 1); activation spends one charge (0x2DA9B4).
- Charges are reset to 0 by the reset at 0x2DA3E8, set (capped by +0x0E) at 0x2DA45C / 0x2DA4A0, and gain one at
  0x2DB598 in **FUN_002DB538, the powerup pickup**: type 0 adds one ability charge (when below +0x0E); the other
  types (≠ 0x10) start the powerup with that index from the list DAT_00618ADC +0x0C (vt+0x10 of its object), keeping
  the pickup position in +0x40.. and the type in +0x3C. So charges come from picking up powerups, not from a meter
  over time. Not traced yet: the `*StrikeIncrease` fields' use while an ability is active, the three abilities'
  effects (Agro strike force / torque, Roar push, Zone time warp).

**Correction (2026-12-02): this object is the nitro, not a special ability.** Its class is `vehZone` (type name at
0x6493F3), its activation plays the speech events `gNIT` / `nNIT` (0x6493FB / 0x649400, from FUN_002DA940) and the
keywords next to them are its tune: `NitrosMax`, `NitroBoostExp`, `NitroBoostAmount`, `NitroBoostTime`, `NitroFOV`,
`FovOutTime`, `FovInTime` (0x649405..0x649451). From their use in FUN_002DA5C0: T+0x04 the boost exponent, T+0x08
the boost amount, T+0x0C the boost time, T+0x10 the FOV, T+0x14 / T+0x18 the FOV in / out times (which name goes
with which offset is not confirmed: the registration was not found by string references), and +0x0E the charge cap
(NitrosMax). The value +0x18 is the chase camera's FOV add (FUN_0051C7D0 adds car +0x180 → +0x18 to the FOV). No
`tune/` file holds these keywords: the tune is the car-sim tune's +0x80 sub-object (pack root +0xB4 / +0xB8 → +0x80;
the setup's argument +0x50 is the car's blended car-sim tune, FUN_002E2290 lerping the sub-tunes too). 350Z stock:
NitrosMax 1 (s16 at +0x00), exponent 2, amount 50, time 2.5 s, FOV 30, +0x14 1, +0x18 2; fully upgraded: 3 charges.
All 94 car packs have one. The reset FUN_002DA428 (car reset FUN_002DC090, race setup 0x3E7B40) fills the charges
to min(+0x10 = 100, NitrosMax); each lap tops them up to that, never down (FUN_002DA470: a local player's lap FUN_003F3608, all but the last; an AI racer's
FUN_003F3878, every one, and its give-up reset FUN_00403118; corrected 2026-12-22, it had read "race checkpoints"). The push's last factor FUN_0025FA00 is
the gear sign (transmission gear > 1 → 1, neutral → 0, reverse → −1). Ported: `carsim::nitro` (exported as `Nitro`
in the physics JSON; NITRO fires it; the chase camera adds its FOV value).
The car +0x184 object (vehicle-physics.md "Nitrous", charged only by drafting) matches the HUD's `slipstreamturbo`
bar: it is the slipstream turbo, and FUN_0051C7D0 adds its +0x14 to the FOV and scales the follow distance by its
+0x18.

**Per-frame update (FUN_002DA5C0, traced 2026-12-02).** With its tune T (object +0x04): while active (+0x20) the
timer +0x1C falls by dt / T+0x0C from 1 (set by the activation FUN_002DA940, which also clears the nitrous object's
+0x44 and spends a charge); at 0, or when FUN_002DA4C8 holds (the car's sim vt+0x38 ≤ 0 and its up row y < 0.1:
stopped and on its side), FUN_002DA8B8 ends it (+0x20 / +0x1C cleared, then FUN_002ED7F0 / FUN_002ED800 on the
owner +8 → +0x214 effect object). Each active frame pushes the car body (FUN_0057AFB0 on body +0x68 → +0x0C) with
−(timer ^ T+0x04)·T+0x08 × mass (car +0x70) × (wheels on the ground FUN_0025F918 / wheel count +0x18) × FUN_0025FA00
along the car matrix's third row (+0x28..+0x30). The value +0x18 (read by the player's camera, player +0x6C → +8)
moves towards T+0x10 at T+0x10 / T+0x14 per second while active and back to +0x14 at T+0x10 / T+0x18 per second
otherwise. The tune class behind T (setup arg +0x50 → +0x80) is not identified yet.

**HUD (`hudZoneMeter`; corrected 2026-12-02).** DAT_00619318 is the sound / speech manager (audio.md), so the
setup FUN_00299DE0 and the update FUN_0029A630 (one player, not FUN_004B7218) play sounds, not clips: by player
+0x11C (Zone 0 / Agro 1 / Roar 2) the loops `Hud_In_The_Zone` / `Hud_Agro` / `Hud_Roar` (FUN_002081A8) and, on
entering and leaving the active state (+0x118 == 3; Agro / Roar also need +0xFC > 0), two streams named from
DAT_006B50C0 entries (FUN_00449B58 objects +0x54 / +0x58) with FUN_00206880 / FUN_002068D8 on the manager. The bar
itself is drawn by FUN_0029A6E0 (hud.md "Ability bar"; ported). The sound names are `tune/audio/common.txt` entries (FUN_002044F8 builds
DAT_006B50C0 from its `Name … SFX …` lines in file order): Zone START / LOOP / END = entries 65 / 64 / 63 (`ZONE_*`),
Agro 2 / 1 / 0 (`AGRO_*`), Roar 37 / 36 / 35 (`ROAR_*`), played as `<bank>:<SFX>`; FUN_002081A8 only loads the bank.
On entering the active state START and LOOP play and FUN_00206880(manager, index) starts the mix event at
manager +0x48[index] (FUN_0020A1F0, unless it is already in state 0 / 1); on leaving LOOP stops, END plays and
FUN_002068D8 ends it (FUN_0020A200, when in state 0). The three events are built by the sound manager constructor
FUN_00205EE0 (FUN_00209D30) as `InTheZone`, `Agro`, `Roar` (+0x48 / +0x4C / +0x50): the mix events of
`tune/audio/mix/inthezone|agro|roar.audeventdata` (audio.md), which ramp mix groups' volume and pitch in and out
(e.g. `InTheZone` group 0 volume 1 → 0.1 → 0.02 over its in curve). `Hud_Roar` has no `ROAR_LOOP` sound.
Ported: the three sounds (`GameAudio`, sound.rs); the mix events are not (A-08, GU-52).

## Gauge (player +0xEC; traced 2026-12-02, ported `mc3::ability`)

The vehicle setup FUN_005102C8 is called on player +0xEC (0x511490), so the ability component is player +0xEC with
its `specialAbility` tune at component +0xE4 (field +k at component +0xE4 + k) and the index at +0x30 (the HUD's
player +0x11C); player +0x118 is its state +0x2C and +0xFC its value +0x10. Fields: +0x08 charges, +0x0C the shown
value, +0x10 the value (fill towards the next charge), +0x14 hold-off, +0x18 Agro's timer, +0x1C rate, +0x20 / +0x24
the camera FOV offset / distance scale, +0x28 active blend, +0x2C state (0 idle, 1 filling, 2 draining, 3 active),
+0x34 a `timeWarper`, +0x5C the charge sound (0x5102F0: FUN_00449AF8 on the `common.txt` entry at DAT_006B50C0 +
0xD8 (FUN_00204878), bound with FUN_0044A868; its vt+0x10 plays it when a charge is gained): entry 54,
`kAudSfx_SpecialAbility` HUD_SPECIAL_ABILITY, as `Hud_MC3:HUD_SPECIAL_ABILITY` (the HUD bank DAT_006B5178 is
`Hud_MC3`, or `Hud_MC3_LM` with several local players, FUN_00207248). Ported (`Gauge::charge_sound`).

- **States** (FUN_005110E0): 1 rate = IncreaseRate, 2 = DecreaseRate, 3 = DecreaseRateWhenActive (Zone starts its
  time warper; Agro FUN_002D2860(…, 4) and FUN_005145B8(1, player +0x6C); Roar FUN_0057B018(PlayerAccel, car
  +0x68 → +0x0C) when the car has a body: `PlayerAccel` (30 in `roar.specialability`) × Ix about the body's x axis
  into the torque accumulator +0x9C, a one-step pitch kick that lifts the front (ported 2026-12-07, `roar_push`)); 0 rate 0 and the value back to the shown value (Zone stops the warper and calls FUN_0050E558;
  Agro FUN_002D2888(…, 4) and FUN_005145D8).
- **Roar's push** FUN_0021C8E8 (traced 2026-12-07; the traffic update FUN_0021C240 calls it each frame): with Roar
  active (player +0x11C = 2, +0x118 = 3), r = ThresholdDist (+0x1F4) × the active blend (+0x114); a sphere query of
  r + 10 around the player car (FUN_0051B808: its matrix, z row +0x18, position +0x24). Each object of type 8 other
  than the player's own vehicle, or type 6 (traffic), no more than 5 m behind (−z · the x-z offset > −5) and within r
  (3-D): a vehicle not in the ring (FUN_0050F948, as Agro's) gets s = −1 when its body's ω.y (+0x50) is negative,
  else 1, a mass-scaled force (FUN_0057AFB0) of s·Force.x along its x row + Force.z along its z row, FUN_0057B000
  with Force.y (the world-y force), one draw u on DAT_006D5550 with k = 2u − 1, t = (StrikeTorque + k ·
  StrikeTorqueVariant) × SpeedAndForceScale and the inertia-scaled torques FUN_0057B0E8(s·t.y),
  FUN_0057B018(s·t.x), FUN_0057B080(−s·t.z) about its y / x / z rows. Traffic (type 6, car = object − 0x30;
  traced and ported 2026-12-14): bVar1 = its pool category +0x294 ∈ {0, 2, 3}; with no vehicle (+0x148 = 0) +0x15B = 1
  and FUN_0021C7A0(manager, car, player position, −z row of the car's matrix): offset = player − car position, dir =
  −z turned by FUN_00244F20(−π/2) (x' = z · sin θ + x · cos θ, z' = z · cos θ − x · sin θ), t = 1 when the road
  graph's flags (DAT_0061B170 +0x24) have bit 0, else −1, side +0xBA = −1 when t < offset · dir, else 1; then
  FUN_0021DC08 (level state 2 → FUN_00229C78, whose set-up takes FUN_00217A88's velocity: with +0x15B, below 4.47 m/s
  the z row × −4.47 and speed 11.175, below 22.35 m/s speed |v| + 11.175); still no vehicle → next object. With a
  vehicle and speed +0xEC over 10 and its body (vehicle +0xA0) not in the ring: for bVar1 the same forces with +0xBA
  in place of s, one draw, and torques t = StrikeTorque + k · StrikeTorqueVariant with **no** SpeedAndForceScale
  (0x21CD5C..0x21CE60; only the racers' branch multiplies by +0x228), × +0xBA; any category counts for the rumble.
  Any push with `AgroFeedback`, for a local human player, rumbles (FUN_0045AB80 100 on a wheel, else vt+0x24(7)).
  Ported (`Gauge::roar_push` for the racers, `Gauge::roar_traffic_push` and `CityTraffic::roar_side` for the
  traffic, main.rs). The query's order: the level's 50 m grid cells row by row (z, then x), in each the active
  records, then the inactive objects (FUN_004E6A40, FUN_004E6608; lists are filled at the head); ported by cell and
  kind (`roar_cell`). A push on a frozen car wakes it (city.md "Sleep").
- **Roar's shockwave** (FUN_00510B98 → FUN_001C2430(f12 0.4, f13 3.0, f14 0, car +0x14 → +0x18 + 0x10 the matrix,
  8, −1, owner)): FUN_001C2430 takes a free object of the 8-slot explosion pool DAT_006145C8 (+0x48 busy), copies
  the matrix, stores 0.4 / 3.0 / 8 / the owner (+0x38 / +0x34 / +0x3C / +0x30) and starts its sound emitter
  DAT_006145F4; only a positive strength (f14) adds a physics force sphere (FUN_002BF9F0), so Roar's has none.
  The explosion pool is F-17's.
- **Agro's strike mode** (traced 2026-12-07): FUN_002D2860(damage, 4) sets bit 4 of the damage object's modes +0x4A
  (FUN_002D2888 clears it) and FUN_002D28B8 recomputes its impact scales +0x10 (against anything but a racer) / +0x14 (against a racer's car):
  1 each, 0 with bit 4, × 0 with bit 8, × 4.8 / × 10 with bit 1, × 0 with bit 2, × 16 with bit 0x10; the reset
  FUN_002D2A68 clears the modes and sets both to 1. So an active Agro car takes no collision damage.
  FUN_005145B8(1.0, camera) runs the camFX `Rumble` block continuously at scale 1 (FUN_00519488(1.0, camfx, 1)) and
  FUN_005145D8 sets that block's state (+0x16C = block 1 +0xA4) to 0. Ported: `Health::set_mode`, the camfx `RUMBLE`
  block (`Gauge::agro_mode`, main.rs).
- **Transitions** (FUN_00510D88, not while active): Zone / Roar: speed (car +0xB0) above ThresholdSpeed → 1, else a
  value > 0 → 2. Agro (filled by strikes only): with a value > 0, speed ≥ ThresholdSpeed or `DecreaseWhenSlow` clear →
  0, else 2. Then an empty value (≤ 1e-5) with +0x18 = 0, a negative rate and a state ≠ 0 → 0.
- **Update** (FUN_00510500, dt = DAT_00618E20; the blends use DAT_00618E54): blend += dt / InTime while active, else
  −= dt / OutTime (0..1), written to the car owner's +0x48 (component +4 → +0x14 → +0x48: +8 blend, +4 state 3; the Zone handling object below). Zone: the warper
  update; its falling state ends an active Zone. Agro: active with the value at or below MinGaugeThreshold holds it
  there (with MinGaugeThreshold 0 the +0x18 timer starts at MaxTimeWarpDuration + TimeWarpStart; below
  |MaxTimeWarpDuration − TimeWarpStart| the warper starts; at 0 the value empties and the rate is −1e-5). Roar: an
  empty value ends any state; active, the car matrix is copied to the shockwave object (+0x00); otherwise the rate is
  min(IncreaseRate, 1) while drifting forward (−v·z > 1, |v·x| > ThresholdSpeed, no start-line burnout, over 51 % of
  the wheels down, owner +0x24 → +0x2C clear), else 0. Then, outside the hold-off: the transitions; below the charge
  cap the value grows by rate·dt; at 1 a charge is gained (value 0); the shown value follows when not active; the
  camera values are FovOffset·(1 − cos(blend·π))/2 and (DistScale − 1)·(1 − cos(blend·π))/2 + 1. The player's
  camera update (0x51656C) copies them into the POV camera's +0x154 / +0x158 while it is current; only the FOV
  offset is used (camera.md).
- **Activation** (IN_ZONE press, 0x513BF0 → FUN_00510D10; only with one local player — 0x513BE8 branches past it
  when DAT_00619B10 +0x50 ≠ 1 — and not in a network game, FUN_004B7218): active → state 0 (value back
  to shown); else, when the camera blend is 0, FUN_00510B98: with a charge, spend it, value 1, state 3 (speech
  events by ability); Roar also flags the effect (+0x214 +0x90), spawns the shockwave (FUN_001C2430(0.4, 3, …)) and
  sets the hold-off (FUN_005110D0: +0x14 = RequiredDelayTime). Back in the button's handler (0x513C80) a Roar now
  active shakes the camera, FUN_005145E8(`ShakeTime`, `ShakeScale`). The view goes to the ability's own camera
  (camera.md "Ability camera"). Both ported 2026-12-22.
- **Strikes** (FUN_00510F80 via FUN_00511F78 from the contact callback at 0x2C4BA8): outside the hold-off, below the
  cap and not active: hold-off = RequiredDelayTime, then value += increase × min(speed / ThresholdSpeed, 1) with the
  increase by the struck object's type (4 / 5 PropStrikeIncrease, 6 / 7 AmbientStrikeIncrease, 8
  OpponentStrikeIncrease, 10 PedStrikeIncrease); the shown value follows.
- **Contact callback** FUN_002C4720 (the car's vt+0x48, slot 0x627678; the pair listener's vt+0x20 FUN_004F2318
  calls it for both objects of every contact list before the solve, so once per physics step while touching). First,
  for every racer (0x2C47C4, before the AI return): when the other object is traffic (6 / 7) or a racer (8) with
  this car as the pair's object 1, the pair's normals flatten by f = 1 − |upA.y · upB.y| (the y of each side's matrix
  y row, list +0x2040 / +0x2044 → +0x20): y' = y · f, x and z × √((1 − y'²) / (1 − y²)) when 1 − y² > 0, nothing
  when f ≥ 1 (`props::flatten_normal`). It then returns for an AI-owned car (owner +0x5E). The other object's type is its vt+0x0C (the city props: 4,
  FUN_005C2B98 in vtables 0x62CAE8 / 0x62C9D8). Zone (kind 0) while not active: touching traffic (6 / 7) subtracts
  AmbientStrikeIncrease (player +0x244), a type-4 prop PropStrikeIncrease (+0x240) from the value, clamped to 0..1,
  and the shown value follows. Agro (kind 1) active against traffic or a racer (the other archetype's TypeFlags
  +0x10 & 0xC, argument 5): when both sides have level records (an active object; a traffic car without an archetype
  flag uses the car's trailer +0xF8, a type 7 its instance +0x40) the strike forces FUN_002C4BE8 (`Force`,
  `StrikeTorque`, `StrikeTorqueVariant`, `RandomSide`, `ScaleAgroBasedOnSpeed`), and with `ImpactAffectsPlayer`
  (+0x232) clear FUN_004A3AC8(pair, 1) whatever the records. Props (type 4) are neither pushed nor ghosted. Then any
  Agro contact with an object strikes (FUN_00511F78 with its type). Ported: `Gauge::contact`, per physics step for
  the player's car against props (4), traffic bodies (6) and opponents (8); peds are never physics objects (no
  object's vt+0x0C returns 10).
- **Strike push** FUN_002C4BE8(car, player body, struck body, contact, active, trailer) (traced 2026-12-07): skipped
  when the struck object is in the player's ring +0x14C (FUN_0050F948: 16 (object, time) slots, cursor +0x80; an
  entry older than `DelayBetweenAgroStrikes` (tune +0x5C) or from the future is cleared, a live one for the same
  object skips, else the object is recorded at the clock DAT_0070E524). k = min(speed / ThresholdSpeed, 1)
  (FUN_00510F28). For an active body (argument 5 = 1): spin = (StrikeTorque.x, ±StrikeTorque.y, StrikeTorque.z) +
  three draws r·2V − V of `StrikeTorqueVariant` on the simulation seed DAT_006D5550, the y sign negated when the
  struck body's ω.y (+0x50) is negative; the force (Force.x, Force.y, 0). For traffic (argument 5 = 0): no spin, the
  force z = Force.z − max(speed − ThresholdSpeed, 1)·SpeedAndForceScale, and with `RandomSide` an odd draw flips
  Force.x. With `ScaleAgroBasedOnSpeed` the force, spin and shake scale take × k. The struck body's
  velocity becomes the player body's (FUN_0057C108), then the impulse m/30 · (the force along the player body's
  rows) goes to its linear-impulse term +0xA8 (FUN_0057AC80; the step adds it to the momentum) and I_world · spin
  (FUN_0057B448 builds Rᵀ·diag(I)·R) to the angular one +0xB4 (FUN_0057AF60): Δv = force/30, Δω = spin in world
  axes, capped at the body's 4π (FUN_0057C2B8). The player's hit sound takes the impulse (FUN_002D1860(|J|, …)); a
  trailer (traffic argument 6, not in the ring) gets the same velocity and impulse. Then the camera shake
  FUN_005145E8(ShakeTime, ShakeScale), FUN_0057AFB0(player body, −PlayerAccel · its z row) (an acceleration),
  with `AgroFeedback` for a local human player the rumble (FUN_0045AB80 255 on a force-feedback wheel, else the
  vibration object's vt+0x24(3)), and the statistic `gAGH` (the recorder DAT_00619DF8; ported, `stats`). With
  `ImpactAffectsPlayer` clear the callback then gives every contact of the pair a fixed zero impulse
  (FUN_004A3AC8(pair, 1): +0x50 = 1, +0x54.. = DAT_006BBC20 = 0), so the player drives through the struck body.
  Ported (`Gauge::strike_push`, main.rs; the suppression in `props::ContactHooks`): for opponents and physical
  traffic cars and an 18-wheeler's trailer (`Gauge::trailer_push`). It runs between two of Rapier's steps, which
  comes to the same as before the game's solve: both integrate it with the next solve's impulses (GU-139).
- **Reset** (FUN_00510200; the player setup and the racer finish FUN_003F4D10): charges 0, state 0, the shown value,
  value, rate, hold-off, Agro timer, blend and FOV offset 0, distance scale 1, the warper re-initialised (FUN_0051C150),
  the +0xD8 table and +0xE0 cleared, the charge-up object stopped. Ported (`Gauge::reset`, called on the player's
  finish).
- **timeWarper** (+0x34; FUN_0051C150 init, FUN_0051C190 start, FUN_0051C208 stop, FUN_0051C278 update): [0] state
  (0 rising, 1 falling, 2 off, 3 held), [1] enabled (one local player), [5] scale. Start: from 1.0 to
  `m_rSlowMotionTimeWarp` at `m_rRiseScaleTimeWarp`; stop: back to the base at `m_rFallScaleTimeWarp`; update: scale =
  from + (to − from)·sin(blend·π/2), elapsed past `m_rSlowMotionDuration` stops a held warp, a finished blend moves
  rising → held, falling → off.

**Time scale.** The player update FUN_00511FC0 runs the gauge (FUN_00511F98 → FUN_00510500), updates two more
warpers (player +0x284 and +0x2C8, initialised with the component by FUN_00513758) and sets DAT_00614434 = min(player
+0x134 = the ability warper's scale, +0x298, +0x2DC). The next frame App_UpdateWorld sets DAT_00618E50 =
clamp(DAT_00614434, 0, 1) in 1/65535 steps (recorded for replays by FUN_00430318) and the frame step FUN_00433440
makes DAT_00618E54 the real frame time and DAT_00618E20 / the game clock DAT_0070E524 advance by DAT_00618E54 ×
DAT_00618E50. So an active Zone slows the whole game to `m_rSlowMotionTimeWarp` (0.239) while its gauge, draining by
the slowed step, lasts about four times longer in real time. Ported: the engine scales its step (clock and physics)
the same way; the look-back and the explosion warpers are ported (the latter starts only with a car damaged out by a blast, F-17).

In a race the step mode is FUN_001A7288 (app vt+0x1C, through FUN_001A71C8 from app state 7) → FUN_001A7000: no
fixed step (DAT_00618E30 = 0), the real frame time clamped to [1e−4, 1/25 s] (1/20 with DAT_00619B14 +0x50 ≥ 2) and
quantised to 1/65535 s (recorded for replays), the world step that × the warp, clamped the same (`game_step`; read
live over PINE: E30 0, E34 0.04, E38 1e−4). The sounds (FUN_0029A018 Zone, FUN_0029A1C8 Agro, FUN_0029A398 Roar)
start START + LOOP and the mix event on entering the active state (+0x118 = 3, +0x11C the kind; Agro / Roar only
with +0xFC > 0) and stop LOOP, play END and release the mix event only on leaving it.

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

## Zone handling (owner +0x48)

The player set-up FUN_0050BDF8 builds a 12-byte object at the car owner's +0x48 (0x50BF88: constructor 0x2E1A30 →
reset FUN_002E1A88, +0 = the owner by 0x2E1A80; update FUN_002E1A98 is empty; destructor 0x2E1A58). FUN_00510500
writes +8 = the ability's active blend (component +0x28) and +4 = (state = 3) each frame; nothing reads +4. The reset
FUN_002E1A88 (+4 = +8 = 0) runs from the owner re-apply FUN_002C2FF0 (0x2C3158) and both recoveries (wreck 0x2C3C34,
wipeout 0x2C3D2C).

The owner update FUN_002C35F8 (0x2C4140..) offline (DAT_00619D5C +0x10 < 0), when the player's ability is Zone
(component +0x30 = 0) in state 3: FUN_002E1AE8(blend, pack root +0x44, owner) moves the live tunes a fraction `blend`
of the way to the pack's Zone handling block (tag 0x7A1C78, registration FUN_002E1D60 in the vtable 0x627980; its
type-name slot returns `tune/vehicle`, no class name), then a four-wheeler in a two-wheel lean (arcade V +0x12 ≠ 0)
gets the arcade tune's LeanSteerLimit (+0x68) as its front SteeringLimit, and the car config's re-apply bit (+4 |=
0x80) is set. Otherwise that bit re-blends everything from the pack (FUN_002E2290, FUN_002E2300 for a per-part car,
FUN_002E01F8, the hydraulics' FUN_002D9A00 when on, FUN_002E3C08) and the lean's SteeringLimit follows. Online, an
active Zone returns before all of this.

| Block | Keyword | Target (owner +0x50 = the car tune, +0x54 = the arcade tune) |
|---|---|---|
| +0x0C | CenterOfMass | car tune +0x18 (copied); then car +0x5C = (car +0x5C x, y, z) (FUN_002DDB98, no new loads) |
| +0x18 | SSSValue | car tune +0x94 (`W94`, the steering factor at speed) |
| +0x1C / +0x20 | StaticFric / SlidingFric | both wheel tunes' +0x68 / +0x6C |
| +0x24 / +0x28 | OptSlipPercent / SteeringLimit | the front wheel tune's +0x64 / +0x24 |
| +0x2C | TurnBias | arcade +0x40 (only when > 0) |
| +0x30..+0x3C | TurnFactor, TurnTorque, TurnLimit, TurnDamp | arcade +0x30, +0x0C (Turn), +0x38, +0x3C |
| +0x40..+0x50 | LeanFactor, LeanTorque, LeanLimit, LeanDamp, LeanRate | arcade +0x44, +0x28 (Lean), +0x54, +0x58, +0x50 (each only when > 0) |

Each target becomes x + (k − x) · blend once per owner update, so a held blend closes in geometrically. Ported:
`carsim::zone_handling`, `Car::zone_handling_step`; exported as the physics file's `ZoneHandling`.

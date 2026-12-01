# Chase camera (`camTrackCS`, traced from SLES_537.17)

Per-car chase cameras are `tune/camera/<car>_chase<n>.camtrackcs` (and `_reverse`). The tune object *is* the
camera: `camTrackCS` (vtable 0x634CC4, registration FUN_0051CA40) derives from a base tracking camera whose
per-frame update is FUN_00591C30 (range 0x590800-0x595E00). Decompiles: `ghidra/out/camcs.c`,
`ghidra/out/camtrack.c` (git-ignored).

## Fields (FUN_0051CA40; type 5 = int, 6 = float, 8 = vec3)

| Field | Offset | Field | Offset |
|---|---|---|---|
| BlendTime | +0x80 | MinAppYPos | +0x194 |
| BlendGoal | +0x84 | MaxAppYPos | +0x198 |
| ApproachOn (int) | +0xAC | MinSpeed | +0x19C |
| AppAppOn (int) | +0xB0 | MaxSpeed | +0x1A0 |
| AppRot | +0xB4 | AppInc | +0x1A4 |
| AppXRot | +0xB8 | AppDec | +0x1A8 |
| AppApp | +0xC4 | DriftDelay | +0x1AC |
| AppRotMin | +0xC8 | VertOffset | +0x1B0 |
| AppPosMin | +0xCC | SteerOn (int) | +0x1B8 |
| LookAbove | +0xD0 | SteerMin | +0x1BC |
| TrackTo (vec3) | +0xA0 | SteerAmt | +0x1C0 |
| LookAt | +0xE0 | HillMin | +0x1C4 |
| Offset (vec3) | +0x164 | HillMax | +0x1C8 |
| CollideType (int) | +0x170 | HillLerp | +0x1CC |
| CollideHeight | +0x178 | ReverseOn (int) | +0x144 |
| CollideMinDist | +0x17C | RevDelay | +0x1D0 |
| MinMaxOn (int) | +0x180 | RevOnApp | +0x1D4 |
| TrackBreak (int) | +0x184 | RevOffApp | +0x1D8 |
| MinAppXZPos | +0x18C | JoltDuration | +0x14C |
| MaxAppXZPos | +0x190 | JoltAmplitude | +0x148 |
| SSSpeedMin / Max | +0x270 / +0x274 | SSFovMin / Max | +0x278 / +0x27C |
| SSDistScale | +0x280 | SSDistMin / Max | +0x284 / +0x288 |
| SSFilter | +0x28C | | |

Other camera fields seen: +0x88 FOV (deg), +0xD8 / +0xDC the base's far / near follow distances, +0x140 the
target (vehicle owner; +4 = car), +0x154 FOV offset, +0x158 distance scale, +0x290 smoothed speed.

## Sense of speed (FUN_0051C7D0, the camTrackCS per-frame slot)

```
v   = car+0xB0 (speed), or 0 while the transmission is in reverse (trans +0x14 == 0)
s   = SSFilter·v + (1 − SSFilter)·s                         (per frame, not dt-scaled)   s = +0x290
t   = 0 below SSSpeedMin, 1 above SSSpeedMax, else (s − Min)/(Max − Min)
k   = (1 − cos(π·t)) / 2                                     (FUN_0041C790 = cos)
FOV (+0x88)  = SSFovMin + (SSFovMax − SSFovMin)·k + (+0x154)
d   = (SSDistScale − 1)·k + 1
+0xD8 = SSDistMax·d·(+0x158);  +0xDC = SSDistMin·d·(+0x158)
(zone / powerup modifiers at target +0x184 / +0x180 add to the FOV and scale d; not used in free driving)
flag 0x200 = (s < 22.352 m/s (50 mph)) or DAT_00619958+9; then the base update FUN_00591C30.
```
So SSDistMin and SSDistMax are not lerped by speed: they are the base tracker's near and far follow distances,
both shrunk by SSDistScale as speed rises. FUN_0051C710 (post-load) fills SSDistMin/Max from the base's
+0xDC/+0xD8 when they are 0. FUN_0051C770 (activation) sets FOV = SSFovMin and seeds s with the current speed.

## Base tracker update FUN_00591C30

Order: FUN_00591E68 (reverse and airborne state), FUN_00592158 (hill pitch), FUN_00592320 (approach; not yet
traced), FUN_005A1780, then FUN_00593380 (min/max clamp, when MinMaxOn), FUN_00593620 (collision, when
CollideType), vtable +0x3C, and a pending snapshot copy (+0x160 → +0x10..+0x3C).

**FUN_00591E68:**
- +0x220 = car steer (car +0x6C), +0x224 = speed (car +0xB0).
- ReverseOn == 1: in reverse gear, a timer +0x230 counts while throttle (car +0x70) ≥ 0.05; past RevDelay it
  turns the camera round (+0x22C = 1, direction +0x234 = ±1 by steer > 0.1). Handbrake (car +0x78) > 0.5
  clears +0xC0. Leaving reverse with +0x22C set snaps the yaw (+0x1DC → +0x14) to ±π and clears it.
  ReverseOn == −1 keeps it turned.
- Airborne: more than 51 % of the wheels off the ground (car vt+0x30 vs wheel count +0x18) for 0.1 s sets +0x1E8;
  0.1 s back down clears it. +0x1EC (no-follow) = speed² > 2.25e6 and not airborne, or TrackBreak == 1 with
  +0x70 → +0x10 < 0.35, or TrackBreak == 2.

**FUN_00592158 (hill):** with HillLerp > 0 and HillMin < HillMax: g = mean of the contacted wheels' +0xDC
(contact normal z, i.e. the slope along the car), negated when the camera is turned round (or Offset.z < 0);
a = asin(min(0.9, HillMin·g)) downhill or asin(min(0.9, HillMax·g)) uphill (FUN_0041CAD0); pitch +0x208 =
(1 − L)·+0x208 ± L·a with L = HillLerp (halved when DAT_0061C31C == 1).

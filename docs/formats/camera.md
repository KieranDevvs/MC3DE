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
(car modifiers: the slipstream turbo car +0x184 adds its +0x14 to the FOV and multiplies d by its +0x18; the nitro
 car +0x180 (`vehZone`) adds its +0x18 to the FOV; abilities.md "Run-time object")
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

**FUN_00592320 (goal):** with a target matrix M (+0x70: rows +0x00/+0x0C/+0x18, position +0x24):
- Look-at +0xE4 = M·(TrackTo.x, MO.y, TrackTo.z) (negated x/z while turned round), then y += TrackTo.y − MO.y +
  VertOffset, where MO.y = car +0x54 (ModelOffset.y). In fluid the look-at stays above the surface + CollideHeight.
- Direction f = M row 2 (car z); after > 0.5 s airborne at > 10 m/s, f = −velocity direction instead.
- r = normalise(up × f) (up = DAT_006BBC40 = (0,1,0)); goal position +0x114 = look-at + r·Offset.x +
  Offset.y·up − (r × up)·Offset.z (Offset = +0x164). +0xF0 = look-at matrix from the goal to the look-at
  (FUN_002410D8). ApproachOn with the airborne/no-follow flags sets +0x1F0/+0x1EC (snap).
- Reverse turn (ReverseOn == 1): yaw +0x1DC→+0x14 moves toward ±π (turned) at RevOnApp/s or back to 0 at
  RevOffApp/s; the hill pitch +0x208 flips sign across the turn. The goal is rotated about the look-at by
  −(pitch +0x18 + hill + +0x1B4) about r and by the yaw about up (FUN_0023F510).
- **Goal probe** (the function's end; CollideHeight +0x178 > 0: 0.5 by default, 0.2 for the wipeout camera), only with
  the manual zoom, yaw and pitch (+0x1DC → +0x10 / +0x14 / +0x18) all 0: against the static list alone (list mask
  & 0xF1) with the types 0x300, the own car skipped. A sphere of radius h at the look-at L (vt+0x68) that hits gives the
  normal n, e = h, x = h; else the sphere swept from L to the goal (vt+0x6C): a miss ends it, a hit gives e = the
  remaining distance, x = the whole one. a = 2·atan2(e·(n·r), x) kept to ±π/4 (r = up × the goal matrix's z row),
  b = atan2(e·(n·up), x). The goal is turned about L by −b/2 about r, then by a about up, and only then kept at or above
  L's height; the goal's angles are the turned matrix's, from before that limit. Ported 2026-12-20
  (`goal_probe_turn`).

**FUN_00593168 (approach rates, when AppAppOn):** u = clamp01((speed − MinSpeed)/(MaxSpeed − MinSpeed));
target XZ rate = MaxAppXZPos + (MinAppXZPos − MaxAppXZPos)·u (MinAppXZPos when following is broken), the
MaxAppXZPos value while the goal yaw +0x1DC → +0x14 is non-zero, ×aero scale (car +8 → +4) below 1, and with
ReverseOn 0 in reverse gear (trans +0x14 == 0) RevAppXZPos +0x188 over all of these (camTrack constructor
FUN_005917F8: 20; no chase tune sets it); +0xC0 moves toward it at AppInc/s (rising) or AppDec/s (falling); +0xBC
(Y rate) = MinAppYPos + (MaxAppYPos − MinAppYPos)·u. The no-follow / snap flags +0x1EC / +0x1F0 never set with the
shipped tunes (TrackBreak 0 everywhere; +0x1F0 is only written with +0x1EC, 0x592874..0x5928A8). Ported (2026-12-13):
the yaw and reverse rules (`ChaseCamera::update`, `ChaseTune::rev_app_xz`; the cinematic views copy RevAppXZPos, the
wipeout camera's is 1).

**Smoothing FUN_005A1780 → FUN_005A1840 (ApproachOn and +0xD4 == 0; otherwise the goal is copied):**
- The goal's matrix is copied as it is, with no distance limits or approach; the rates (FUN_00593168) are stepped before
  it and the approach states stay. (Ported 2026-12-20; before, the limits ran on the first update too.)
- Position x, z approach the goal at rate +0xC0, y at +0xBC (FUN_005A2370(goal, AppPosMin, 0, k·rate, …,
  state +0x12C..+0x134)), k = FUN_0031EF80().
- With +0xD8 (the far distance) ≠ 0, FUN_005A2088 adjusts the distance.
- Rotation: the current (+0x10) and goal (+0xF0) matrices go to Euler angles (FUN_0023FB18, order 0x67691C),
  unwrapped to within π; LookAt (+0xE0) blends the goal angles toward the angles that look from the current
  position at the look-at; then each angle approaches at AppRot (+0xB4; AppXRot +0xB8 for the first axis when
  non-zero) with minimum AppRotMin (+0xC8); FUN_0023FEF0 rebuilds the matrix.
- vtable +0x3C (FUN_00591060): the jolt. While the timer +0x150 > 0: r = rand()/32768,
  c = cos(πr) (1 at r ≤ 0, −1 at r ≥ 1), and the camera position +0x34 moves by −c · (+0x150 / JoltDuration) ·
  JoltAmplitude along the goal's x row (+0xF0); the timer drops by 1/60 to 0. Nothing starts it in play: the only
  writes of +0x150 in the camera classes are zeroes (constructor 0x590F90, activations 0x5913B0 / 0x591C08), and the
  one setter (0x591058, falling into FUN_00591060) has no caller or table reference. JoltDuration / JoltAmplitude are
  read elsewhere only by the special cameras (e.g. 0x515E50 passes them to the camFX shake FUN_005194C8). So the
  jolt is inert for the chase, reverse and POV cameras. `POVJitterAmp` (+0x17C) has no reader in the camera classes
  either (the +0x17C writes in FUN_00514668 are on the special camera of slot 16).

**Helpers:**
- FUN_005A2370(target, min, max, rate, cam, &cur, &vel): err = |target − cur|; step = err²/min inside `min`,
  capped at `max` when non-zero; with AppAppOn, vel += (step − vel)·AppApp (reset to 0 if it went negative) and
  step = vel; cur moves toward target by step·rate without overshooting. So rates are per-second gains on the error.
- FUN_0031EF80 = the object's dt: the game step DAT_00618E20, or with byte +0x98 (`IgnoreTimeWarp`) set the real frame
  time DAT_00618E54. Its callers are the smoothing (0x5A186C) and the transition's countdown (0x31F584); the approach
  rates (0x593190) always take the game step, the collision's pull (0x594500, 0x5945EC) always the real time. Set on
  the wipeout camera (0x514E64), the transition object (player +0xC, 0x5150D8) and the camera at player +0x60
  (0x514948); of the tunes only `zone.camtrackcs` has it. So in slow motion a transition keeps its real length.
  Ported (`ChaseCamera::unwarped`, the step loop's `real_step`). The game updates a camera once a frame, also in slow
  motion; the port's slowed step stands for 1 / warp frames, so the per-frame filters run that often
  (`ChaseCamera::frames`).
- FUN_005A2088: if |pos − look-at| > far (+0xD8) it is set to far; then if < near (+0xDC) it is set to near.
- Euler order 0x67691C = "zxy": FUN_0023FB18 gives (asin(−z.y), atan2(z.x, z.z), atan2(x.y, y.y)) of the matrix
  rows; index 0 (pitch) approaches at AppXRot, 1 (yaw) and 2 (roll) at AppRot.
- FUN_002410D8(M, d): z = −d normalised, x = normalise(z.z, 0, −z.x), y = z × x (the camera looks down −z).
- FUN_0023F510(a, M, axis): M ·= axis-angle rotation by a (right-handed, row-vector form as FUN_0023F7B8).
- Base constructor FUN_00591200: approach rates +0xBC = +0xC0 = 30, +0x80 BlendTime 1.2, ApproachOn = AppAppOn = 1.

**Collision FUN_00593620 (CollideType 1 or 3):** the rendered matrix +0x40 is the tracked one (+0x10) with its
position pulled toward the look-at:
- radius = viewport(+0x78) +0x13C · |(+0x144, +0x148)| (near distance times the frustum slopes) + +0x174;
- a sphere test at the look-at (collision vt+0x68); if it hits with a facing normal the fraction is 0, otherwise a
  swept sphere from the look-at to the camera (vt+0x6C) gives the fraction of the hit when the normal faces the
  camera direction (and marks +0x238 bit 0);
- with a hit, d = fraction·distance, at least CollideMinDist; +0x23C eases to d by 0.3 per frame when moving in
  (or with MinAppXZPos ≤ 0), otherwise at MinAppXZPos/s; with no hit after one, it eases back to the full
  distance the same way and clears the state once there;
- type 3 (the pause camera) finds which way the camera may turn. With a = up × direction and b = direction × a, the main
  hit's normal n sets +0x238 bit 8 (n·a < −0.001) or 0x10 (> 0.001) and bit 2 (n·b > 0.001) or 4 (< −0.001), each pair
  exclusive. With the fraction in 0..1 (so only on a hit), four more sweeps along the same path, radius less 0.1, by the type
  masks 0x800 (the city and the static props), 0x1000 (moving traffic), 0xC (cars) and 0x10 (the static props) each
  add their own facing hit's bits (kept in 0x400, 0x800, 0x2000, 0x1000), so a corner blocks both ways. Bit 0x20 is set
  when the hit is nearer than CollideMinDist; only then do the bits limit the stick ("Pause camera").
Type 2 only flags a hit at the camera's own position.

## Port (engine/crates/mc3/src/camera.rs)

ChaseCamera follows the traced free-driving path: sense of speed, hill pitch, goal, approach rates, position and
angle smoothing and the near/far distance limit, once per physics step. Collision type 1 is ported with a Rapier sphere sweep
(World::camera_sweep).

**Collision masks** (traced 2026-12-20): every player camera has the type mask 0x300 (+0x264; the POV's push-out +0x19C) and
list mask 0xF, so the collision meets the city (0x900), the static props longer than 1 m across the ground (0x910,
FUN_003908F8) and the traffic (0x281 / 0x1280), standing or moving, but not small static props (0x810), movable props
(0x402 / 0x400), cars (8 / 4) or a physical 18-wheeler (1). FUN_00593620 tests a sphere at the look-at first (a hit whose
normal faces against the camera's direction, n·d < −1e−5, gives fraction 0), then the sweep, whose hit must face the
same way. Ported (`GROUP_CAMERA`, `World::camera_sphere` / `camera_sweep`, `CameraProbe`).

**Object reuse** (traced 2026-12-20): the game has one object per slot; an activation (FUN_00591B50) resets the snap,
jolt, collision and hill-camera fields but leaves the approach rates and states, the hill pitch +0x208 and the goal yaw.
Ported: `CameraState`, kept per player and slot.

The reverse turn-round, the airborne velocity direction, the fluid's look-at height (2026-12-22) and the zone / powerup FOV
terms are ported too; MinMax is 0 in every tune. +0x154 (FOV offset) = 0 and +0x158 (distance scale) = 1 are set by the
base reset at 0x591048. The player's camera update writes them each frame (0x51656C, traced 2026-12-06): with camera
index 0 (the POV) current, slot 0's +0x154 / +0x158 = the special ability's (player +0xEC) +0x20 / +0x24 (the POV
update FUN_0051AFD8 adds +0x154 to its FOV and never reads +0x158; ported for the POV); otherwise, when player +0x52
is 1 and the vehicle record's (player +0 → +0x14 → +0) +0x1C is set, the current camera's +0x1B0 / +0x1B4 get
−(+0x10 → +0x14 or +0x10) · that value and −(+0x10 → +0x1C or +0x18) · it (by its sign), else both 0. Traced
2026-12-08: player +0x52 is the hill camera option, (player +0 → +0x14) the vehicle owner, whose +0 is the player
controller C, so the value v is C+0x1C (controls.md §1.6, the left stick's Y past 0.8); player +0x10 is the camFX,
whose +0x10..+0x1C are `CamRiseUp` / `CamRiseDn` / `CamPitchUp` / `CamPitchDn` (0.75, 0, 10°, 5° from FUN_00518938;
`default.camfx` sets none). For v > 0 (stick down) +0x1B0 = −RiseDn · v, +0x1B4 = −PitchDn · v, else −RiseUp · v and
−PitchUp · v; with the option off both are 0. +0x1B0 is the chase camera's VertOffset (the look-at's lift, line 38 of
FUN_00592320; every chase tune has 0) and +0x1B4 is added to the goal's pitch with the hill pitch +0x208. Ported
(`vehicle::hill_term`, `Car::hill_cam` / `hill_look`, `CameraInput::hill`, `CamFx::rise_pitch`).

## Projection (FOV is vertical)

The camera FOV (degrees) reaches the viewport's perspective setup FUN_005311F0(fov, aspect, near, far, viewport):
`t = tan(fov · π/360)` (FUN_0041C9E8 = sin/cos), matrix `[0][0] = 1 / (t · aspect)`, `[1][1] = 1 / t`, depth
`-(far + near)/(far - near)` and `-2·far·near/(far - near)`, so the FOV is **vertical**. With aspect 0 the viewport's
+0x134 is used, set by FUN_00530F30 to `DAT_0061C318 · width / height` of the viewport, and FUN_00527DE0 (the
widescreen option, flag at 0x715A34) sets `DAT_0061C318 = (16/9 or 4/3) · DAT_0070E5F8 / DAT_0070E5F4` (frame
height / width), so the aspect is the display's: widescreen keeps the vertical FOV and widens the horizontal one.
The engine does the same with the window's aspect (camera.rs `perspective_rh`).

The tracker constructors override the root values: FUN_005917F8 (camTrack base) sets FOV +0x88 = 60, near +0x8C =
1.0, far +0x90 = 1600; FUN_00591200 (POV base) FOV 60, near 3.0, far 1600. The chase tunes set no CameraNear /
CameraFar, the `_reverse` tunes set 0.5 / 1600 and the POV tunes 0.1 / 1600, but the post-loads override the near
plane: FUN_00591B30 (FUN_0051C710 calls it for camTrackCS) sets 0.5, so chase1..4 use 0.5 and 1600 (corrected
2026-12-20: the port had 1.0), and the POV's sets 0.1. FUN_00591B30 also copies MaxAppXZPos / MaxAppYPos into the approach
rates +0xC0 / +0xBC, so a camera starts from those and not the constructor's 30. Ported: `ChaseTune::camera_near` / `camera_far` in the projection and the
collision sweep radius.

Camera root constructor FUN_0031EC58: FOV +0x88 = 65, near +0x8C = 0.5, far +0x90 = 600, aspect +0x94 = 0 (use
the viewport's); FUN_0031EE38 passes them to FUN_005311F0 when the camera has a viewport (+0x78). camTrack's
constructor FUN_005917F8 sets CollideType 1, CollideFudge (+0x174) 0.1, CollideHeight 0.5. The collision radius is
therefore `0.5 · |(tan(fov/2)·aspect, tan(fov/2))| + CollideFudge` (ported).

## Split-screen viewports

The player camera's setup FUN_00515408 creates its viewport (FUN_0052A358) and places it by the session's layout
DAT_00619B10 +0x54 and the player's index (+0x14 of the player record), with FUN_00530F30(0, 1.0, viewport, x, y,
w, h) in frame pixels (W × H = DAT_0070E510 / DAT_0070E514):

| Layout | Player 0 | Player 1 | Player 2 | Player 3 |
| --- | --- | --- | --- | --- |
| 0 | (0, 0, W, H) | – | – | – |
| 1 | (0, 0, W/2, H) | (W/2, 0, W/2, H) | – | – |
| 2 | (0, 0, W, H/2) | (0, H/2, W, H/2) | – | – |
| 3 | (0, 0, W/2, H/2) | (W/2, 0, W/2, H/2) | (0, H/2, W/2, H/2) | (W/2, H/2, W/2, H/2) |

A player outside the layout gets no rectangle. FUN_00530F30 sets the viewport's aspect +0x134 to DAT_0061C318 · w / h
(see "Projection"), so a half-width view keeps the vertical FOV. The setup also gives the viewport a far plane by
layout (2000 for 0, 800 for 1 and 2, 500 for 3, near 0.25), but the camera's own near / far replace it whenever
FUN_0031EE38 applies the camera's projection. Ported: `mc3_render::split_viewport`, `Renderer::render_views`.

Clearing: each player's render (FUN_005116C0, 0x511890 / 0x5118B8) clears only its own viewport, FUN_0052A3F8(1.0,
3, colour) on the current camera's rectangle (+0x16C..+0x178; the whole frame only with no camera), with the sky's
clear colour (FUN_0025C0C0), or DAT_0061C4B0 when there is no sky (DAT_00615B40 null). The race frame's start,
FUN_0052D708, clears the frame only for a non-zero argument, and all three main-loop calls (0x1A24C8, 0x1A2610,
0x1A2738) pass 0. So with three players the fourth quarter is never cleared or drawn by the game: it keeps whatever
the display buffer held. The port fills a split layout's target black first, then each view's rectangle with that
view's clear colour.

## Other camera tunes (F-52)

Registration chain of the camera classes: FUN_0031EE70 (all cameras: `BlendTime` +0x80, `BlendGoal` +0x84,
`CameraFOV` +0x88, `CameraNear` +0x8C, `CameraFar` +0x90, `IgnoreTimeWarp` bool +0x98) → FUN_005A24A0 (approach
cameras: `TrackTo` vec3 +0xA0, `ApproachOn` int +0xAC, `AppAppOn` int +0xB0, `AppRot` +0xB4, `AppXRot` +0xB8,
`AppYPos` +0xBC, `AppXZPos` +0xC0, `AppApp` +0xC4, `AppRotMin` +0xC8, `AppPosMin` +0xCC, `LookAbove` +0xD0,
`MaxDist` +0xD8, `MinDist` +0xDC, `LookAt` +0xE0) → the class's own fields (camTrackCS above).

### POV camera: `tune/camera/<car>_pov.campovcs` (94 files, `camPovCS`)

FUN_0051B178 registers `SSFov` +0x1B8, `PitchFactor` +0x1B0, `PitchRate` +0x1B4 (on the POV object) and calls
FUN_005916D0, which adds (after the two base registrations above) `Offset` vec3 +0x164, `ReverseOffset` vec3 +0x170,
`Pitch` +0x190, `POVJitterAmp` +0x17C, `JoltDuration` +0x14C, `JoltAmplitude` +0x148, `CollideRadius` +0x198
(f32 unless noted).

**Class:** vtable 0x634BB8 (constructor FUN_0051AEF8 over the POV base FUN_00591350 / vtable 0x6359D0, itself over
FUN_00590FA8 / 0x635988); slots: registration +0x14 FUN_0051B178, post-load +0x18 FUN_0051AF28, activation +0x2C
FUN_0051AFD0, update +0x30 FUN_0051AFD8. The base constructor FUN_00591200 sets the sphere mask +0x19C = 0xFFFFFFFF and
the byte +0x1A0 = 15.

**Post-load FUN_0051AF28:** FUN_005917E0 sets the near plane +0x8C = 0.1 (CameraNear is overridden); SSFov = 0 takes
the camera FOV +0x88; Offset.z (+0x16C) is clamped between the first and the last wheel's static mount z (+0xF8).

**Update FUN_0051AFD8** (owner = +0x140, car = owner +4):
```
if arcade controller (owner +0x28) and its +0x10 (s16) != 0:
    s = asin(mean +0xDC of the wheels in contact (+0x171))          (FUN_0041CAD0 = asin)
    s = min(s, 30°);  p = asin(car matrix z.y)                       (+0x70 → +0x1C)
    target = p + (max(s, −30°) − p) · PitchFactor
else target = 0
Pitch +0x190 approaches target at PitchRate rad/s (·DAT_00618E20 = 1/60), stopping on it; PitchRate ≤ 0 sets it.
FOV +0x88 = SSFov (+ zone +0x184 → +0x14, + powerup +0x180 → +0x18) + +0x154
then FUN_005913C8: FUN_00591408, vtable +0x3C (jolt), clear +0xD4.
```
Arcade +0x10 is never written by the ported arcade code (vehicle-arcade.md §3), so in free driving the target is 0.

**FUN_00591408 (POV base):**
- goal +0xF0 = identity with position Offset (+0x164; ReverseOffset +0x170 while looking back, +0x144 == −1),
  multiplied by the target matrix +0x70 (FUN_0023E2B8): the position is car · Offset, the axes the car's;
- if the pitch (negated looking back) ≠ 0, the goal's rotation part is turned about its own x row by it
  (FUN_0023F088 = FUN_0023F578 axis-angle, right-handed, then FUN_0023E810, 3 × 3 only); then the yaw (+0x18C, or
  π − +0x18C looking back; +0x194 overrides when ≠ 0) about its y row;
- look-at +0xE4 = car · TrackTo (+0xA0);
- FUN_005A1780: with ApproachOn = 0 (all 94 shipped tunes) the goal is copied;
- collision: a sphere of CollideRadius (+0x198) at the camera position (+0x34) through the collision system
  vt+0x68 (mask +0x19C, the car's own instance skipped); on a hit the position moves by depth · (n.x, |n.y|, n.z).

**Car body:** selecting index 0 clears the player car's +0x13C (FUN_00517490; other indices set 1). The car draw
FUN_002FD818 reads it (0x2FD8C4) into a flag that, when 0 for the viewing player, skips the body passes
(0x2FDC40 → 0x2FEF48). The skipped range 0x2FDC48..0x2FEF48 holds the model draws (FUN_002A4EF0, FUN_002ADC28, the
paint renderer); the common tail from 0x2FEF48 still runs: occlusion test (FUN_0039E8E0), fog (FUN_00257D78), light
state, and FUN_001D7888, which inserts car +0x308 with a matrix and a priority into the sorted list DAT_006146BC (not
traced; a lead for the shadow draw, shadows.md).

### Camera effects: `tune/camera/default.camfx` (`camFX`, registration at 0x519520, vtable entry 0x634B3C)

Top level (f32): `CamRotRate` +0x0C, `CamRiseUp` +0x10, `CamRiseDn` +0x14, `CamPitchUp` +0x18, `CamPitchDn` +0x1C.
Three nested blocks of 0xA8 bytes (constructor FUN_00518938, block defaults FUN_005189F8): `Shake` +0x20, `Rumble`
+0xC8, `DrivingRumble` +0x170. Block layout: `CarRotAmp` +0x00, `CarRotFreq` +0x0C, `CarRotRandom` +0x18, phase
+0x24; `RotAmp` +0x30, `RotFreq` +0x3C, `RotRandom` +0x48, phase +0x54; `TranAmp` +0x60, `TranFreq` +0x6C,
`TranRandom` +0x78, phase +0x84; timer +0x90, `Magnitude` +0x94, scale +0x98, rotation / translation rates +0x9C /
+0xA0, state +0xA4 (0 off, 1 timed, 2 continuous). Defaults: frequencies 50 (car rot), (35, 50, 40) (rot),
(35, 50, 41) (tran), RotAmp (0, 0, 0.02), TranAmp (0.2, 0.15, 0.2), Magnitude 3, scale 2, rates 1.

**Apply FUN_00518DD8(camfx, camera matrix, car position)**, once per frame from the player update (0x5168FC) on
the current camera's +0x10 matrix (manager +0x30; during a transition that is the transition camera, FUN_0031F308,
whose matrix FUN_0031F508 rebuilds from the two cameras every frame), when:
- car +0x15C bit 2 is clear: car +0x15C holds the special-mode flags (FUN_002DD890 sets / FUN_002DD860 clears them;
  reset to 0 at 0x2DBF54 / 0x2DC164); bit 2 is set only from game-state code (0x3CFC50, 0x3DD7EC, 0x3E061C, 0x3E30B8,
  0x3E3B64, 0x3EC56C, 0x3F818C), and free driving keeps the flags 0 (controls.md: car vt+0x34 = `car+0x15C == 0`);
- player +0x51 is set;
- not (player +0xEC object +0x30 == 0 and its +0x2C == 3): the object (FUN_005100F0) starts with +0x2C = 0 and
  +0x30 = −1. Per block: a timed block counts its timer down by 1/60 and turns off at 0;
k = Magnitude · scale · timer; if k ≠ 0, FUN_00518B88 runs three oscillators (phase += rate · (1/60) · freq;
out = (sin(phase) · amp + (2r − 1) · random) · k, one `rand()` per axis):
- c (car rotation, rate 1), r (rotation, rate +0x9C), t (translation, rate +0xA0);
- with c ≠ 0 and the camera more than √0.02 m from the car: a frame looking from the camera at the car
  (FUN_002410D8) is turned by c.x about its own x (FUN_0023F1A0), c.z about its own z (FUN_0023F3F0) and c.y about
  world y (FUN_0023F0F8); the camera moves to car − distance · that frame's z row, and the camera's rows turn by c.y
  about world y, −c.z about their z and −c.x about their x (the camera orbits the car);
- then camera = E(r, t) · camera (FUN_0023E2B8), E from FUN_00240040 (rows (cy·cz, cy·sz, −sy),
  (sx·sy·cz − cx·sz, sx·sy·sz + cx·cz, sx·cy), (cx·sy·cz + sx·sz, cx·sy·sz − sx·cz, cx·cy)) with position t: the
  camera turns in its own frame and moves along its own axes.

The change stays in the camera's matrix, so a chase camera smooths from it on the next frame; after a collision hit
(+0x7C) the rendered +0x40 matrix was computed before the effects.

**Who drives the blocks:**
- `DrivingRumble`: every frame the player update (0x516460..0x516564, inside FUN_00515C80, skipped while car +0x15C
  has bit 2 or 8) calls FUN_00519488(camfx, 2, k) (state 2,
  timer 1, rates 1) with, when player +0x51 is set (options +0x288 = 1 or 3; the reset sets 1),
  u = clamp01(speed / (Trans `High` mph · 0.44704)) and the car's rumble values (scale, low, high) from its pack
  (owner +0x4C is the pack root, 0x50BC2C; root +0x30 is the pack's `vehCamShake` object: `MagnitudeMultiplier`
  +0x0C, `DrivingRumbleThresholdSpeedPct` +0x10, `DrivingRumbleMaxShakeSpeedPct` +0x14 (names at 0x649AFE..); 350Z 1.0 / 0.8 / 0.9; 83 of 94
  cars use low 0.8, 11 use 0.75): k = 0 for u ≤ low, else clamp01((u − low) / (high − low))² · scale; k = 0 while the
  airtime (car vt+0x38) exceeds 0.1. Skipped when DAT_006199F0 +4 == 3: DAT_006199F0 is the top-level game state
  machine (constructor FUN_001A5180, states 1..8 set by FUN_001A55D0); state 2 runs the game (FUN_001A5700 →
  FUN_001A6798(1)), state 3 is the Instant Replay (FUN_001A5918 → FUN_001A6798(0)).
- `Shake`: FUN_005194C8(duration, scale, camfx) starts a timed shake, replacing a weaker one; called through
  FUN_005145E8 by the special cameras (0x515E60, with their JoltDuration / JoltAmplitude) and by the slipstream turbo's
  fire FUN_002E12F0 for the local player (0.5 s, 0.78; ported), and by the jolt of a racer's contact callback
  FUN_002D2CC8 on a player's car (damage.md "Jolt"; ported), and by the ability button when it starts Roar (0x513C30..
  0x513C80: kind 2 and state 3, the tune's `ShakeTime` / `ShakeScale`; ported 2026-12-22).
- `Rumble`: FUN_00519488(camfx, 1, 1.0) from an event handler (0x511214, FUN_005145B8); not in free driving.

Each local player has its own camFX, run by its own player update (split-screen: `local_camfx`, M-01).
Ported as `camfx.rs` (`CamFx::apply`, `driving_rumble_scale`), `ChaseCamera::apply_fx` and, during a transition,
on the blended view (main.rs); the car's rumble values
are exported as `extras.mc3.drivingRumble` (`CarDefinition.ReadDrivingRumble`).

## LOOKBACK (FUN_00515900, K-01)

Called with the player and the LOOKBACK (action 10) state. Player fields: +0x08 the camera manager, +0x24.. the
camera slots (+0x24 + 4·i = slot 9 + i: POV, chase1..4), +0x38 the reverse camera (`%s_reverse`, slot 14), +0x48 the
camera index. It returns at once while slot 16 (+0x40) is current or in a transition (FUN_0031F308 ≠ 0) or the cinematic
camera (+0x4C) shows a view ≥ 8 (+0x2A0),
or with an index above 4. FUN_0031F308(manager, cam) is 1 when the camera is current (−1 inside a transition).
- **Held:** index 0 (POV): POV +0x144 = −1 and +0xD4 = 1 (look back with ReverseOffset, yaw π, snap). Otherwise,
  unless the reverse camera is already current: when player +0x50 == 1 and the car's vt+0x38 (airtime) > 0 the
  reverse camera's +0x1DC → +0x14 gets a random yaw ±(22.5° + 45°·r) (LCG DAT_006D5558 · 0x343FD + 0x269EC3),
  else +0x1DC → +0x10..+0x1C are zeroed; then a cut to the reverse camera (FUN_0031F088). Player +0x50 =
  (options 0x6E0398 +0x288[player] − 1) < 2 (0x515094, via FUN_004BD9A0); the options reset FUN_004BC790 sets
  +0x288 = 1, so the random yaw is on. FUN_00592320 turns the reverse camera's goal about the look-at by that yaw
  about up (FUN_0023F510; with ReverseOn 0, as in all 94 `_reverse` tunes, it stays as set).
- **Released:** with the special ability active (player +0x118 == 3, 0x515B50) and the reverse camera current, a cut to
  the ability's camera +0x3C ("Ability camera"); POV: +0x144 = 0 and +0xD4 = 1;
  otherwise, when the reverse camera is current, its +0x1DC fields are zeroed and the view cuts back to slot 9 +
  index. Both paths call FUN_0051C208(player +0x284) when FUN_004B7218() == 0 and DAT_00619B10 +0x50 == 1. Player
  +0x284 is the slow-motion controller (constructor FUN_0051C100; tune fields `m_rSlowMotionDuration` +0xC,
  `m_rSlowMotionTimeWarp` +0x10, `m_rRiseScaleTimeWarp` +0x14, `m_rFallScaleTimeWarp` +0x18, defaults 2, 0.239, 2.009,
  3.009 from FUN_0051C430): FUN_0051C190 starts slow motion (only from the special-camera path at 0x515E3C),
  FUN_0051C208 eases the time warp from its current value back to 1 at the fall rate (sin ease, FUN_0051C2C8). In
  free driving the warp is already 1, so the call has no effect.
- **While looking back** (FUN_00515C80, the reverse camera current): CAM_PAN_LEFT / RIGHT (22 / 23) turn its yaw
  +0x1DC → +0x14 by ±2·dt (real frame time) and CAM_PAN_UP / DOWN (24 / 25) its pitch +0x18 by ±1.25·dt, clamped to
  0..1.2566. With one local player and no network session, the car airborne over 0.25 s (vt+0x38) and player +0x50
  set, a non-zero yaw or pitch starts the slow motion FUN_0051C190(player +0x284) (`lookback.timewarper`: 0.3 for
  1 s); airtime ≤ 0 stops it. The POV looking back turns its yaw +0x18C by +2·dt for LEFT and −2·dt for RIGHT (0x516258; the
  view's yaw is π − +0x18C), zeroed while it looks forward (0x516854). Ported (`Game::lookback_warp`, `ChaseCamera::pan`);
  the shipped keyboard map binds no CAM_PAN.
- **The reverse camera is a plain tracker** (built at 0x514DAC by FUN_005917F8, not the camTrackCS constructor; read live
  2026-12-22: BlendTime 1.2 kept, no SS* slot): its FOV is the file's `CameraFOV` (50 for the Jetta) at any speed, and
  `CollideMinDist` is 0 unless set. Until 2026-12-22 the port ran it as camTrackCS (FOV 40..60 with speed).
- **A cut activates nothing.** FUN_00516730 (once a frame, 0x51212C, after the camera handler) updates (vt+0x30) the
  camera of slot 9 + index (0x516770), the reverse camera (0x5167C4) and the ability's (0x5167EC) while each is neither
  the view nor in a transition, so a cut or blend goes on from a settled camera. Only FUN_00517490 (CAM_UP, the
  resets; vt+0x2C at 0x5174E8) and the wipeout's switches (0x515D80, 0x515F8C) activate one. Ported 2026-12-22
  (`IdleCameras`; the port snapped the camera on every release before). Compared live, parked and at 20..27 m/s:
  the released view stands where it was on both.
- **Cut FUN_0031F088:** sets the manager mode +0x10 = 4 (unless a transition is involved), the current camera +0x30,
  the camera's manager / viewport (FUN_0031EDF8). FUN_0031F2A8 activates the current and transition cameras
  (vt+0x2C) and clears the mode; the base activation FUN_00591B50 sets +0xD4 = 1 (the next update copies the goal:
  a snap), clears the collision state +0x238 / +0x23C and the reverse state; camTrackCS's FUN_0051C770 also sets
  FOV = SSFovMin and seeds the smoothed speed.

**camTrackCS constructor FUN_0051C580** (over FUN_005917F8 → FUN_00590F40): the values a tune file does not set,
e.g. a chase tune without some SS* field: BlendTime 0.33, TrackTo (0, 1.5, 0.5), Offset (0, 0.2, 6),
CollideMinDist 0.5, AppXRot 8, MinAppXZPos 2.4, MaxAppXZPos 7, Min/MaxAppYPos 5, MinSpeed 1, MaxSpeed 20, AppInc 3,
AppDec 8, HillMin −0.8, HillMax 1.25, HillLerp 0.15, SSSpeedMin 15, SSSpeedMax 55, SSFovMin 40, SSFovMax 60,
SSDistScale 0.7, SSDistMin 5, SSDistMax 7, SSFilter 0.1; FUN_005917F8: BlendGoal 1, ApproachOn = AppAppOn = 1,
AppRot 60, AppApp 0.7, AppRotMin 0.01, AppPosMin 0.25, LookAt 1, CollideType 1, CollideFudge 0.1.

## Wreck camera reset (FUN_005173C0, traced 2026-12-13)

Called on player +0x6C when the car is righted (GU-64; damage.md for the two-wheeler wipeout). It clears +0x64 (byte),
+0x6C and +0x5C (byte), sets +0x78 = 5.0, re-reads the camera index +0x48 from the profile slot DAT_006F2CD8 + 12 · n
(FUN_004BEBC0; n = the player's session slot +0x18, when ≥ 0; CAM_UP writes that slot too, so it equals the index
in use), then:
- **FUN_005157A8(player, 0, −1):** when the special camera (+0x4C) is the manager's current camera (+0x30), switch
  back to slot 9 + index with that camera's blend time (+0x80, mode 3, FUN_0031F0D8) and reset the special camera
  (FUN_005213A8(1.0, +0x4C, −1)). (With a non-zero second argument the function starts special view k on +0x4C:
  FUN_005213A8 with the current camera's +0xD8, zeroing +0x1DC → +0x10..+0x1C, cutting for k = 11 / 12.)
- **FUN_005175F0(player, 0):** FUN_0051BBF8 on player +0x44 when set (with a non-zero argument it sets the car
  model's +0x13C = 1 instead).
- **FUN_00515900(player, 0):** the LOOKBACK release (below).
- **FUN_00517490(−1, player, 4):** the switch to slot 9 + index in mode 4, a cut (FUN_0031F088).
- **FUN_00518B58(player +0x10):** the camFX's three effect slots' +0x214 − 0xA8 · i words = 0 (i = 0..2).
- the camera manager's (+8) vt+0x28, and FUN_005213A8(1.0, +0x4C, −1) again.
**FUN_001C6C08 (player +0x90):** the reset flash and its sound ("Pause camera" below).
Ported 2026-12-13 (`Game::wreck_camera_reset`, called where `Car::update_wreck` rights the player's car): the
cinematic view ended, LOOKBACK released, the cut to slot 9 + index, the camFX blocks' state +0xA4 = 0 and the view
reset; with the reset flash, after a wipeout's recovery too. The manager's vt+0x28 (FUN_0031F2A8) only snaps the current
camera (its vt+0x2C) and clears the transition, as the cut does; the port makes the replay director (FUN_005175F0) afresh
at each replay. Every local player has the whole camera set (`Game::as_local` runs the same code on each one's cameras
and car).
**FUN_005213A8(scale, special, k)** (k = −1 resets; k ≥ 0 needs +0x6B4 + k set, sets it again and builds view k from the
0x50-byte record +0x2A4 + 0x50 k, scaling its offsets by `scale` for k = 0 / 1 / 6, …) is the cinematic camera's view set-up (below).

## Cinematic camera (player +0x4C, traced 2026-12-13)

A camTrackCS subclass (FUN_00520C10 at 0x514F0C: FUN_0051C580, then vtable 0x634D08; +0x14 registration FUN_005216A8,
+0x2C activation FUN_00521330 = FUN_0051C770 and the 13 enable bytes +0x6B4.. = 1, +0x30 update FUN_00521388 = the
plain camTrackCS update FUN_0051C7D0, +0x3C the jolt FUN_00591060). FUN_00514668 loads `<car>_cinematic.camtrackcs`
(15 cars ship one: aprilia_mille_04, cuevito_99, d_chingon_04, d_duc_smart_05, d_lux_05, delegance_03, ducati_999r_04,
ducati_ss1000_04, kwz_cop_98, monster_sr4_04, ninja_03, skully_01, wcc_cfl_03, wcc_eldiablo_r_03, wcc_eldiablo_st_00).
Missing file (traced 2026-12-13): FUN_00590FD0 sets the target (+0x140, +0x70) and the name, then FUN_0055F3D8 runs
the registration (vt+0x14), FUN_0055F9F8 (which reads nothing when the stream DAT_006D557C vt+0x30 fails to open) and
the post-load vt+0x18 (FUN_0051C710 for this class too, vtable 0x634D08 +0x18), so the constructor's values stand. Constructor values: BlendTime +0x80 0.7, MinAppXZPos 3.5,
MaxAppXZPos 9.5, MinSpeed 10, MaxSpeed 25, SSFov 40 / 60, SSDistScale 0.8, SSDistMin / Max 2 / 5, view +0x2A0 = −1.
**Views** (FUN_005216A8 names; 0x50-byte records +0x2A4 + 0x50 k, defaults FUN_00520920, record vtable 0x634D50):
0 Tuck, 1 Wheelie, 2 Nosie, 3 Side, 4 Burnout, 5 Air, 6 Turn, 7 Reverse, 8 Hydraulics, 9 AirRide, 10 Finish, 11 Results,
12 Over. Record fields (FUN_00520A20): +0x08 TrackTo → camera +0xA0, +0x14 Offset → +0x164, +0x20 AppXRot → +0xB8,
+0x24 RevAppXZPos → +0x188, +0x28 / +0x2C Min/MaxAppXZPos → +0x18C / +0x190, +0x30 / +0x34 Min/MaxAppYPos →
+0x194 / +0x198, +0x38 / +0x3C Min/MaxFOV → +0x278 / +0x27C, +0x40 DistScale → +0x280, +0x44 / +0x48 DistMin / Max →
+0x284 / +0x288 (+0x00 = −1 and +0x04 BlendTime have no reader found). Defaults: TrackTo (0, 1, 0.5), Offset (0, 0, 2),
AppXRot 10, Rev 10, XZ 4 / 9, Y 10 / 10, FOV 40 / 60, DistScale 0.8, Dist 2 / 5. Per view (TrackTo; Offset; DistMin /
Max): 0 (0, 1.1, 0); (0, 0.1, 0.5); 0.5 / 0.7 — 1 (0, 1.2, 0); (0, 0.16, 0.5); 1.2 / 1.3 — 2 (0, 1, 0); (2, 1, −6);
6 / 7, XZ 6 / 8 — 3 (0, 1, 0); (0, 3, 7.3); 4 / 9 — 4 (0, 1, 0); (2.5, 1.5, 8.15); |Offset| ∓ 1, XZ 0 — 5 (0, 1, 0);
(3, 5, 5); 6 / 8 — 6 (−0, 1, 0); (−0.27, 0.2, 0.9); 0.8 / 1.0 — 7 (0, 1, 0); (0, 2.5, 8); |Offset| ∓ 1, XZ 0 — 8 (0, 1,
0); (0, 1.5, 7); 6 / 8, Y 1 / 10 — 9 (0, 1.1, 0.5); (3.5, −0.5, 5); 4 / 6, AppXRot 0.01, Y 0 / 5 — 10 (0, 1, 0); (0,
2.5, 8); |Offset| ∓ 1, XZ 0, blend 0.2 — 11 (0, 1.2, 0); (0, 0.4, 5); |Offset| ∓ 1, XZ 0, blend 0 — 12 (0, 1.5, 0); (0, 1, 6);
|Offset| ∓ 1, blend 0.
**FUN_005213A8(scale, cam, k):** 0 when k = +0x2A0 or (k ≥ 0 and enable byte +0x6B4 + k is 0); k = −1 sets +0x2A0 = −1
and returns 1; otherwise copies the record, +0xD4 = 1 (snap), MinSpeed / MaxSpeed +0x19C / +0x1A0 = 2 / 10 for k = 8
else 10 / 25; the side s is the yaw rate ((car +0x68 → +0xC) angular velocity · (0, 1, 0)), −steer (car +0x6C) for
k = 3 / 12, +steer for k = 4 / 9, and s > 0 mirrors TrackTo.x and Offset.x; k = 0 / 1 / 6 scale Offset and DistMin /
Max by `scale` (FUN_005157A8 passes the current camera's +0xD8); k = 4 with car +0xD4 (+0x14 > 0) takes TrackTo.z
from its +0x18 → +0xF8; then +0x2A0 = k. **FUN_005157A8(player, 1, k)** proceeds when +0x4C is not current (or k = 11
/ 12): k = 11 / 12 cut, else +0x1DC → +0x10..+0x1C zeroed and a mode-3 blend over +0x80.
**Triggers** (FUN_00517808, the end of FUN_00515C80 at 0x516684; FUN_005213A8's only callers are FUN_005157A8 and
FUN_005173C0), gated on the player's session slot. By race state (DAT_00619DB8 +4): 5 / 6 with view < 10 and racer
+0x98 set: both time warpers stopped (FUN_0051C208 on +0x284 / +0x2C8), the view ended, the LOOKBACK released, POV
→ index 2 (cut), then view 10 Finish; ≥ 9 with player +0x20: a cut to +0x20; wrong camera current: return in
the replay (DAT_00619958 +4 = 3) or +0x40 / +0x3C / +0x38 current; state 7 (or 5 / 6 at view 11): view 11 Results with
yaw = the relative yaw + π, free look FUN_00516C18 on +0x60; states 5–8 / 10 / 11 at view ≥ 12: an orbit (yaw −=
camFX CamRotRate / 60) and view 12 Over unless the pause camera (+0x64) is on. While racing (+0x4C not current, player
+0x50 = 1, FUN_0031EE10(manager +0x38) = 0, camera index ≠ 0), the first that holds: 0 Tuck (bike, aero (car +8)
+0x14 = +0x20, no brake, speed > 10; ends when they differ or braking), 1 Wheelie (arcade s16 +0x10 > 0, wheel car
+0xD8 off the ground, speed > 10; ends at ≤ 0), 2 Nosie (bike, +0x10 < 0, wheel +0xDC off, > 10; ends at ≥ 0 with that
wheel down), 4 Burnout (controller +0x14 > 0 and car +0x150 > 0.5), 8 Hydraulics (car +0x18C with +0x10 and a press
of action 22 / 23; ends on action 11 or off), 9 AirRide (car +0x188, FUN_002CED70 ≠ 0, +0x188 +0xD ≠ 0; ends when off
or action 11 is held, which clears +0x6BD), 3 Side (not a bike, arcade s16 +0x12 ≠ 0), 6 Turn (bike, |C +0x24| >
0.75, > 10), 5 Air (airtime > 0.1 and the radius-2 sphere at body +0x34 and the segment centre → centre + 2 · (v −
(0, 2.5, 0)) both clear; ends when the 1 s segment hits past 0.5 s airborne, or on landing), 7 Reverse (bike, on the
ground, gear 0, car +0x78 ≠ 0, > 10; ends below 0.01). Views 10–12 never end on their own; the end is FUN_005157A8(…,
0, −1). While current, CAM_PAN 22 / 23 turn view 8's yaw by ∓2 / 60 (view 9's only while LOOKBACK is held).
Resolved 2026-12-13: FUN_002C31D8 = the owner's pack type (+0x4C → +8 → +0x3814) is 2 (a two-wheeler); FUN_002CED70 =
the air suspension's +0x0C (usable); FUN_0031EE10(manager +0x38) = the transition camera is the manager's current
camera (a transition running). Aero +0x14 = +0x20 is the tuck
(vehicle-physics.md "Aero").
Precise ends (FUN_00517808's switch): Tuck ends unless aero +0x14 = +0x20 and C +0x10 = 0; Turn holds while |C +0x24|
≥ 0.75, |C +0x20| ≤ 0.75, car +0x150 ≤ 0.5 and not tucked; Air holds until the segment centre → centre + v − (0, 1, 0)
hits, then ends when the airtime is over 0.5 or ≤ 0; AirRide ends when the suspension is off (+0x0D) or CAM_UP is held,
the latter also clearing its enable byte (+0x6BD), which the tail sets again whenever the suspension is off. The racing
triggers take the first view whose condition holds even when the set-up then refuses it (no fall-through).
**Ported 2026-12-13** (`cinematic.rs`, `Game::cinematic_update` / `cinematic_start` / `cinematic_end`): the load with
the constructor's values, the records (FUN_00520920 / FUN_00520C10 / FUN_00520A20), the set-up (record copy, snap,
MinSpeed / MaxSpeed, the mirroring, the k = 0 / 1 / 6 scaling, the Burnout TrackTo.z, the enable bytes), the racing
triggers and ends (Burnout, Hydraulics on a CAM_PAN press, AirRide, Side from the lean state V +0x12, Air
with probes of the static list, list mask 1), since 2026-12-20 the two-wheelers' Tuck, Wheelie, Nosie, Turn and
Reverse (the stunt state V +0x10, C +0x20 / +0x24, wheel 1 as W1), the race-end views by `RaceClock` state (Finish at 5 / 6 with the racer finished, Results at 7
with the relative yaw + π, Over with the CamRotRate orbit at 8 / 10 / 11), the mode-3 blend in over +0x80 and the end
blend back, the LOOKBACK gate (views ≥ 8) and the CAM_UP gate (FUN_00517638 ignores CAM_UP while +0x4C is current or
in a transition). Each local player has one (`Game::local_cinematic`). Before Results the yaw comes from the cinematic
camera's own matrix, the constructed identity (FUN_0031EC58) when it was never the view.

## Wipeout camera (slot 16, player +0x40)

**Object** (traced 2026-12-13): a plain base tracker, not camTrackCS: the player set-up allocates 0x270 bytes and
runs FUN_005917F8 (vtable 0x635A18: +0x14 registration FUN_00594B40, +0x18 post-load FUN_00591B30, +0x2C activation
FUN_00591B50, +0x30 update FUN_00591C30, +0x3C the jolt FUN_00591060), so there is no sense-of-speed slot: the FOV
+0x88 and the far / near distances +0xD8 / +0xDC stay as set. The set-up (0x514E44..0x514F10) then writes +0x264
(collision mask) = 0x300, byte +0x98 = 1, FOV 40, TrackTo (0, 0.65, 0), Offset (0, 3, 7.5), far / near 8 / 7,
+0x188 = 10, MinAppXZPos 0, MaxAppXZPos 5, MinSpeed 5, MaxSpeed 10, JoltAmplitude +0x148 0.6, JoltDuration +0x14C 0.5.
FUN_00514668 loads `<class>_wipeout` with the vehicle class name (table 0x619A40: culture, suv, performance, luxury,
muscle, chopper, sportbike, dirtbike), which ships for no class; the post-load FUN_00591B30 sets CameraNear +0x8C = 0.5
and seeds the approach rates +0xBC / +0xC0 from MaxAppYPos / MaxAppXZPos (5 / 5); then FUN_00514668 overrides +0x188 = 1,
MaxAppXZPos = 1, MinAppYPos = 1, MaxAppYPos = 2, CollideHeight 0.2, CollideMinDist 0.5. The rest are FUN_005917F8's:
BlendTime 1.2, AppRot 60, AppXRot 10, AppApp 0.7, AppRotMin 0.01, AppPosMin 0.25, LookAt 1, CollideType 1,
CollideFudge 0.1, AppInc 5, AppDec 10, HillMin / HillMax / HillLerp −0.8 / 1.25 / 0.1, ReverseOn 0.

**Switch** (FUN_00515C80, 0x515CA0..0x515E78, before everything else in the handler): with car +0x15C bit 8 (wipeout)
or bit 2 (wreck), unless FUN_0031F308(manager, +0x40) ≠ 0 (current or in a transition) or in the replay (DAT_00619958 +4 =
3): the target +0x70 is the rider's matrix (owner +0x20 +0x40) for a two-wheeler (FUN_002C31D8) with a rider (owner
+0x20), not damaged out (owner +0x10 +0x46 = 0) and not in fluid (FUN_00263588), else the body's (car +0x68 → +0xC,
+0x60: its rotation rows and the centre of mass +0x84, not the model matrix the chase cameras track); vt+0x2C
activates it; ReverseOn +0x144 = 0; a cut (FUN_0031F088) and car model +0x13C = 1 at camera index 0 or with +0x46 set,
else FUN_0031F0D8(0.5, …, mode 3). With +0x46 set: FUN_0051C190(player +0x2C8) offline (FUN_004B7218 = 0) with one local
player (DAT_00619B10 +0x50 = 1), +0x144 = −1 and FUN_005145E8(JoltDuration, JoltAmplitude, owner +0x6C) → FUN_005194C8 on
the player's camFX (+0x10), with no CamShake test. The handler then skips to FUN_00517808, so while either mode is set
the LOOKBACK pans, the DrivingRumble update (0x516460) and the hill-camera writes (+0x1B0 / +0x1B4) do not run; with the
camera current (or in a transition) FUN_00517808 returns at its camera test, FUN_00515900 (LOOKBACK, run every frame
by FUN_00517638 with the button's state) returns at once and CAM_UP is ignored.
**ReverseOn −1** (the damaged-out case): FUN_00591E68 sets +0x22C = 1 every update, so FUN_00592158 negates the slope,
FUN_00592320 negates TrackTo.x / z, sets the yaw +0x1DC → +0x14 = π and the pitch +0x18 + h − 2h = +0x18 − h: the
camera looks at the car from the front. ReverseOn 0 leaves the yaw as it is.
**End:** with both modes clear and the manager's current camera +0x30 = +0x40 (0x515CE8): the camera of slot 9 + index
is activated and cut to, car model +0x13C = (index ≠ 0) and FUN_0051C208(player +0x284). Usually the wreck recovery's
FUN_005173C0 has already cut back (its FUN_00517490(−1, …, 4)); the race end's POV → chase2 cut (FUN_00517808) also
replaces it.
**Explosion slow motion** (player +0x2C8, FUN_0051C4A0(…, "vehicle\explosion") at 0x5114BC, `explosion.timewarper`:
2.5 s at 0.151, rise 3, fall 5): FUN_0051C190 rises to the warp, the player update FUN_00511FC0 steps it and DAT_00614434
takes the smallest of the three warps; held past its duration it falls back by itself; FUN_00517808 stops it at the
race end; its state drives the `Explosion` mix event (0x5166A4, audio.md).
**Ported 2026-12-13** (`wipeout.rs`, `ChaseCamera::plain` / `turned`, `Game::wipeout_update`, every local player):
the tune (constructor, set-up, post-load and FUN_00514668 values), the trigger on the wreck / wipeout modes, the cut /
0.5 s blend, the body target (Rapier centre of mass), the end cut with the look-back warper eased out, the gates
(LOOKBACK, CAM_UP, the cinematic triggers, the DrivingRumble update), +0x13C (the calipers), the damaged-out branch
(ReverseOn −1, the jolt shake, the explosion warper with the time scale and the `Explosion` mix event), for the player
and the other local players. Owner +0x46 is set by a blast's explode result (F-17, damage.md "Blasts", `Car::blast_hit`); the rider
target needs bikes (F-19). (The replay's shot camera has its own rider target: the mean of the car and the thrown rider's root bone,
replay.md §4 "Target", ported 2026-12-21.) Since 2026-12-20 (GU-121) the object's rates, states and yaw carry over between switches, a
switch during another transition waits for its end, the smoothing runs on real time (+0x98) and the camera blended from
keeps its last hill-camera terms. Not compared with the running PS2 game.

## Ability camera (slot 15, player +0x3C, traced and ported 2026-12-22)

While Zone, Agro or Roar is active the view is the ability's own camera: a plain base tracker (FUN_005917F8, built at
0x514FB0) on `tune/camera/{zone,agro,roar}.camtrackcs` (0x514984..0x5149D4: the name from the table DAT_0061B1C0 by the
kind, player +0x11C; none for −1). `CameraFOV` is 30 / 60 / 50. For Agro the collision mask +0x264 is 0, so nothing pulls
it in.

- **In** (FUN_00515C80, 0x515E70..0x515ED0): camera index ≠ 0, the ability's state (player +0x118) 3, and neither this
  camera nor the reverse camera the view or in a transition: a mode-3 blend over `InTime` (player +0x260).
- **Out** (0x515ED8..0x515F40): index ≠ 0, state ≠ 3, this camera the view or in a transition and the reverse camera not:
  a blend to slot 9 + index over `OutTime` (+0x264), asked for again every frame, so the transition's end cuts to it.
- The frames that switch skip the rest of the handler (the DrivingRumble update with it). FUN_00517808 returns while it
  is current. The wreck / wipeout modes come first.
- Out of view it is updated without collision (vt+0x40 sets CollideType 0 for the update) and +0x7C, +0x238 and +0x23C are
  cleared (0x5167FC..0x516844).
- **Order** (FUN_00511FC0): gauge 0x512010, camera handler 0x512058, the button 0x512070, the cameras and the shake
  0x51212C. So a press reaches the handler one frame later, with the shake already on the old camera; the ability running
  out reaches it at once.

Ported (`ChaseCamera::ability`, `Game::ability_camera_update`). Compared with the running game (PCSX2, San Diego Beach
CTF, Jetta, parked and from 17..24 m/s, the kind's camera and ability tunes written into the objects because the car's own
kind was −1 at load): the FOV through both blends, the position (Roar parked 2.10 m up and 6.21 m behind, then 1.67 / 6.10;
Agro 4.13 / 4.38) and look-back during Agro agree, within the shake's and the sampling's scatter.

## Pause camera (player +0x60, traced 2026-12-20)

A camTrackCS (FUN_0051C580 at 0x514F54) the right stick turns round the car while the game is paused, the menu hidden.

**Set-up** (0x514F48..0x514FAC): collision mask +0x264 = 0x300, TrackTo (0, 0.65, 0), Offset (0, 1, 5), CollideMinDist
+0x17C = 3.5. FUN_00514668 loads `tune/camera/<class>_pause.camtrackcs` (0x66EF58 `%s_pause`; eight ship: chopper, copcar,
culture, luxury, muscle, performance, sportbike, suv), then sets BlendTime 0.8, ApproachOn 0 (the goal is copied each update),
FOV min / max +0x278 / +0x27C = 40 / 50, SSSpeedMin / Max 0, CollideFudge +0x174 = 1, CollideHeight +0x178 = 1, +0x98
IgnoreTimeWarp = 1 and calls vt+0x40(3): CollideType 3.

**Call** FUN_00512C78 (from the player manager's update FUN_0051A100 while the game is paused, 0x51A2C0) → FUN_00516AD8:
outside the replay FUN_00516C18 runs, then with +0x64 = 1 and the front end in state 0x25 (FUN_003463A0) the camera manager
is updated (vt+0x2C), so the view moves though the world is stopped.

**FUN_00516C18(player):** only for the pausing player (front end +0x220 = player +0x58), one local player (DAT_00619B10 +0x50
= 1) and the front end up (FUN_00346180 = 0). Nothing while the manager's camera is +0x40 (wipeout, also in a transition),
+0x14, +0x20, +0x18 or +0x1C.
- x, y = the right stick (pad record 0x6BB540 + 0x1C0 n, +4 / +5): (byte − 127.5) · 0.007843138, clamped to ±1, dead zone
  0.3 (FUN_0058EF38: (|v| − 0.3) / 0.7); y negated. zoom = L1 − R1 pressure / 255 (+0x10, +0x11).
- With +0x64 = 0 and |x| or |y| above 0.25: a running transition is stepped until the manager settles (FUN_00320098 and
  vt+0x30, twice at most), then +0x64 = 1, +0x6C = the current camera; from the POV (+0x24) the car's +0x13C = 1 and a
  cut (FUN_0031F088), from any other a mode-3 blend over the pause camera's BlendTime 0.8; from the reverse camera (+0x38) the
  goal yaw starts at π.
- While +0x64 = 1: a press of cross, triangle, circle, square or start, or a pad record state (+0x34) of 3, puts the menu back
  (FUN_003468B8: front end out of state 0x25). Otherwise any input sends the front end to state 0x25, which has no screen
  (FUN_00346868), when FUN_003463D0 allows it: race state 3 / 4 with the pause list up and idle, or states 7, 8, 0xB with
  a results screen up and idle.
- In state 0x25: pitch +0x1DC → +0x18 += y · dt · 1.25, clamped to (−π/4, 0.4π); yaw → +0x14 += x · dt · 2; with no collision
  state (+0x238 = 0) zoom → +0x1C += z · dt · 10, clamped to ±(FOV max − min) and copied to the FOV offset +0x154. dt is the
  real frame time DAT_00618E54. The collision's side bits (+0x238 with 0x20) stop the pitch (4: no negative y, 2: no
  positive y) and the yaw (0x10: no positive x, 8: no negative x).

**Pause / unpause:** FUN_00516980 (pause, and Results' / Over's start) with +0x64 = 0 zeroes +0x6C, the goal's pitch, yaw, zoom
and the FOV offset. FUN_005169F0 (unpause) with +0x64 = 1 settles the manager, then goes back to +0x6C: the POV by a cut (+0x13C
= 0), any other by a 0.5 s mode-3 blend (+0x13C = 1); +0x64 = 0.

**Results and Over** (FUN_00517808): Results' start runs FUN_00516980 and copies its goal yaw, pitch and zoom to the pause
camera (0x517BC8), as every Over frame does while +0x64 = 0; view 11 and, once view 12 is up, view 12 call FUN_00516C18 each
frame, the race's own update moving the cameras. With +0x64 = 1 Over is not started. The finishing camera (+0x14..+0x20) blocks it.

**Race Over in a pause** (front end +0xE9, after drowning): FUN_00516C18 only adds CamRotRate · DAT_00618E20 to the wipeout
camera's goal yaw, and FUN_00516AD8 updates the manager every frame, so the wreck camera circles the car behind the menu. The
wreck recovery leaves out the reset FUN_005173C0 in that case (0x2C3C68). Ported (`Game::pause_look_update`).

**Hint texts** FUN_00518650 (the player's draw, 0x511F08), both at (18, frame height − 72), scale 0.6, colour 0xF5E6BF (blue first: pale blue), the
player's font (+0x68, `smallspace`): `hud_pause_camera` ("∆ Back") in front end state 0x25 with +0x64 = 1; `hud_skip_camera` ("∆ To Skip")
in race state 2 when the pre-race (+0x18) is longer than 2 s, outside app state 3, for the 5 s of player +0x78 (set by FUN_005173C0),
fading over its last second.

**Reset flash** (player +0x90, FUN_001C68D0; "hand of God"): FUN_001C6C08 stamps the clock and plays `kAudSfx_HandOfGod`
(HUD_HAND_OF_GOD, DAT_006B50C0 +0x34); FUN_001C6A10 (0x5116C0's draw) covers the player's view with 0xCCCCCC for 0.25 s at
alpha 0.5 + 0.5 · cos(π/2 · t / 0.25), so from opaque to half. Fired by the wreck's and the wipeout's recovery
(FUN_002C35F8 0x2C3C90 and its first part, each right after the camera reset FUN_005173C0), the stuck watch's drop (0x512474:
owner +0x24 state 4, driving freely or wrecked), the lost hookman follow FUN_003E7B08 and the grid return FUN_003E1F88.

**Port** (`ChaseCamera::pause` / `free_look`, `Game::pause_look_update` / `pause_look_end`, `World::camera_sides`): the right
stick of pad 0 over the pause list in a race (state 3 / 4) or a cruise, and over the results and race-over screens, with one
local player and no replay, cut-scene, finishing or wipeout camera. A PC pad's shoulder buttons have no pressure, so L1 / R1
zoom at full rate. The camera starts only while the list itself is up (on the PS2 the switch also happens over a
sub-screen, where it is not updated). Tried in the port through the control channel 2026-12-20; not compared with the PS2.
The hint texts (`camera_hint_sprites`) and the reset flash (`Game::start_reset_flash`) are ported; FUN_003E1F88,
the team games' return to the grid, is a network path only (its timer +0x12C4 is set by nothing offline, race.md).

## Camera director (player +0x44)

FUN_0051B938 (0x100 bytes, vtable 0x634C30, set up by FUN_0051BA88): +0xB8 a free camera (FUN_0051BF80, vtable
0x634C40) on its own matrix +0xC0, +0xF8 a camTrackCS `replay_chase1`, +0xF4 the POV camera, +0xFC a 0x200-byte shot
selector (FUN_0051D070), +0x9C / +0xA0 = 30 / 50. Each frame (FUN_00516730 → FUN_0051BD30) state 3 advances the shots
(FUN_0051D5E8), else it samples the car every +0x14 s (FUN_0051D2F8). FUN_0051BBF8 resets it (fields zeroed, +0x50 =
+0x5C = −9999, +0x14 = 2, +0x28 = 1, +0xB4 = *DAT_00618B68, +0xB8 FOV 60, the three cameras activated, +0x48 / +0x49
= 1, FUN_0051E888 re-picks the selector's mode with p = 0.25 on DAT_006D5558). The shots drive only the selector's
shot camera (+0xFC +0x30), whose update cuts the camera manager to it (FUN_0031F088, no blend); the +0xB8 / +0xF8 /
+0xF4 cameras are not used by the replay. The player camera reset FUN_005173C0 cuts back (replay.md §4, K-05).

## Camera switching and transitions (K-01)

- **Cameras per player:** FUN_00514668 loads the player's cameras into slots 9..14 as `%s_POV`, `%s_chase1`..`4`,
  `%s_reverse` (strings at 0x66EF06..), then a few extras. The active camera is slot 9 + index (player +0x48;
  FUN_00517490); index 0 (POV) also clears car model +0x13C. The index starts from the profile's camera slot
  DAT_006F2CD8 (FUN_00514A88, FUN_005173C0), which the session start fills from the default camera option (options
  +0x2A8, reset 2: chase2; frontend.md "Camera options (MenuCamera)").
- **CAM_UP** (action 11, press edge FUN_0050B3A8) in FUN_00517638: index i → i − 1, 0 wrapping to 4, clamped to 0..4;
  FUN_00514608 stores it (and in the profile slot DAT_006F2CD8 + 12·n); then FUN_00517490(−1, player, 3).
- **FUN_00517490 → FUN_0031F0D8(time, manager, camera, mode 3, 0x6D5588):** the camera manager stores the mode
  (+0x10), the time (+0x14: the new camera's +0x80 when the argument is ≤ 0) and a 20-byte descriptor (+0x18, copied
  from BSS 0x6D5588). A switch to the current camera, mode 4, or no transition camera (+0x38) cuts at once
  (FUN_0031F088). Otherwise the transition camera +0x38 blends from the old (+0xA0) to the new camera (+0xA4)
  (FUN_0031FFE0 / FUN_00320050; FUN_00320278 reverses a transition midway). A second switch while the transition
  camera is current goes to FUN_00320050(transition, camera): when the pending camera (+0xA8, 0 at the start)
  differs from the target (+0xA4) it either reverses the blend (FUN_00320278: t → 1 − t, time scaled; when the
  pending camera is the old one, +0xA0) or records the new camera as pending. So repeating a switch to the same
  target sets pending = target once and then changes nothing; the running blend continues. FUN_0031F0D8 writes the mode
  and the time to the manager in every case, so the running fraction 1 − left / time takes the new time. At the end
  FUN_00320098 makes the target current and, with a pending camera, FUN_00320230 cuts to it. While any other transition
  runs, FUN_00515C80 asks for the wipeout camera again every frame, so it comes by that cut. Ported 2026-12-20
  (`camera::switch`, `Game::cam_pending` / `local_pending`).
- **Transition (FUN_003200F8 start, FUN_0031F508 update):** at the start, +0xAC = 0, +0xB0 = the old camera's +0x84,
  +0xB4 = the time, and the matrix is the old camera's. Each frame both cameras update (vt+0x30); +0xB4 −= dt
  (FUN_0031EF80); when it reaches 0 (and +0xB0 is 1) the transition ends (FUN_00320098). The fraction
  t = 1 − remaining / time is eased by the manager's mode: 1 → 1 − cos(πt/2), 2 → sin(πt/2),
  3 → (1 − cos πt) / 2. Fields +0x88..+0x90 are lerped by the eased t; both cameras' matrices (+0x10.., or +0x40 when
  +0x7C is set) are converted to Euler angles (FUN_0023FB18, order string 0x64C835) and interpolated with ±π
  wrapping. Each camera's distance d to its tracked point (its target matrix +0x70, position +0x24..+0x2C; the car
  for the player cameras) gives a pivot d along its view ray (position − z row · d); the pivots (fStack_E0 / D0) and
  the distances are lerped, FUN_002412B8 builds the matrix from (d, angles) and the pivot is added, so the blend starts
  and ends exactly on the two cameras. Ported as `camera::blend_views`; the FOV, near and far (0x31F794..0x31F7E0)
  since 2026-12-22 (`ChaseCamera::matrices_blended`; they jumped to the new camera's before).

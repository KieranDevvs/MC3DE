# Cutscenes (`cutscene/<name>/`)

1,156 folders (race starts, end-of-race scenes, rewards, tutorials). Files: `cast.cs` and `events.cs` (396 each),
`cscamera.anim` and per-actor `.anim` (465), `.sanim` (21) and `cast.ian` (2). The loader's strings (0x64BF00..):
`$/cutscene/%s`, `%s%s.%s`, the extensions `cs`, `ian`, `anim`, `sanim`, the stage markers `Before LoadCSCastFile`,
`Before / After LoadCSAnimCurveData`, `Before / After LoadCSAnimFrameData`, and the keywords below. Playback
is traced below (camera, events, actors); the engine plays the scene clock, events and camera (`mc3::cutscene`).

## `cast.cs` (Version: 100)

```
Version: 100
Cast 14 {                         count, then one line per actor:
	ref ENTITY ATLfped02_11        `ref` / `val`, kind `ENTITY` / `LEVEL` / `LIGHTS`, name (`entity/%s`, `$/%s/%s`)
	...
}
Data {
	CAMERA CSCamera                the camera's animation (`cscamera.anim`)
	ANIM ATLfped02_11/ATLfped02_11 per actor: `<folder>/<anim>`
	...
}
```

## `events.cs` (Version: 101)

```
Version: 101
Events {
	Startup_Event CAMERA     { Anim: CSCamera }
	Startup_Event ENTITYPOS  { Entity: <name>  Position: x y z  Orientation: x y z }
	Startup_Event ENTITYANIM { Entity: <name>  Anim: <folder>/<anim> }
	Event 7.700000 SwitchCamera GENERIC { EventString: SwitchCamera }
	Event 17.266668 EndScene1 ENDSCENE { … }
}
```

Shipped usage: 396 `CAMERA`, 1,777 `ENTITYPOS` and 1,777 `ENTITYANIM` startup events; timed events `SwitchCamera`
(type `GENERIC`, 178) and `EndScene` / `EndScene1` / `EndScene2` (type `ENDSCENE`, 344). The loader also knows
`Bookmarks` and the fields `Id:`, `NumActors:`, `Visible:`, `Letterbox:`, `MarkScene:`, `ParentActor:`,
`ParentBone:`, `Offset:`, `Type:`, `Duration:`, `AudioStreamName:`, `ClipNear:` and `ClipFar:`, which the shipped
files do not use.

Audio (2026-12-13): `AudioStreamName:` belongs to the event type `AUDIOSTREAM` (registered at 0x311820 with the
factory FUN_005BED28: a 0x30-byte event, vtable 0x6283C0 at +0x0C). Its field parser FUN_003154C0 copies the name
(32 bytes) to event +0x10, and its fire FUN_00315488 marks it done (+4 = 1) and passes the name to vfunc +0x24 of
the scene's +4 object. No shipped `cast.cs` / `events.cs` (1,156 folders) has an `AUDIOSTREAM` event or any
`Audio` field, so no cutscene starts a stream and there is no audio sync to port.

## Animations (`.anim`, ANI1)

All 465 `.anim` files under `cutscene/` (the `cscamera.anim` cameras and actor animations) are `ANI1` channel
animations, read by FUN_00457A38 (which also accepts the tags `cmp`, `ani` and `ANI5`) → FUN_004574B8; parsed by
`mc3_assets::anim1` (every file's size matches its header exactly):

```
"ANI1"
u32 flags          bit 0 loop, bit 7 six extra values per frame, sign bit a vec3 after each frame
u32 frames         -> anim +4
u32 values         per frame -> anim +6 (10 or 20 in the shipped files)
f32 x3             -> anim +0x0C, +0x10, +0x14
frames x (values [+6] floats [+ vec3])   (FUN_00458840)
```

Shipped: 306 files with flags 0 and 10 values, 59 looping (flags 1) with 10, 33 with flags 0 and 20. The camera's
values are used by the cutscene camera (FUN_00313390, installed by the `CAMERA` startup event: FUN_00314C30 →
FUN_00313298 sets scene +0xC's animation and phase):
- phase += dt / (frames / 30) (30 frames per second), clamped to 0..1; FUN_003136A8 picks the frame;
- values 0..2: the position; values 3..5: XYZ Euler angles (FUN_00240040, the props' Euler builder); the matrix is
  multiplied by the scene's transform (scene +0x10BE0, FUN_0023E2B8);
- value 6 is the **focal length** (mm) and value 7 the **film aperture** (inches): the vertical field of view is
  2·atan((aperture / 2) / (focal × 0.03937)) in degrees (FUN_0041CBD8 = atan), e.g. 35 mm and 1.417 in give 54.4°
  (observed ranges 20..60 mm and 1.26..1.42 in); the camera callback (+4) receives (fov, focal, aperture);
- values 8 / 9 are unused (0xCDCDCDCD fill). The three header floats are not read here.
- the callback is FUN_0026C550 (installed at 0x26D028 when the manager creates the scene): while the manager
  (DAT_00615BC8) is active (+0x18) it copies the 4 × 3 matrix (rotation rows and position) into the manager's camera
  (+4, FUN_0026D0D0: a root camera FUN_0031EC58 — near 0.5, far 600 — whose vtable 0x625568 differs from the root's
  0x6284F8 only in stubs) and sets its FOV +0x88 = fov × 0.734867, which the projection uses as the vertical FOV.
- **Where a cutscene is placed** (scene +0x10BE0, a 3 × 4 matrix, identity at construction FUN_00311CF8): FUN_0026CD48
  (owner, position, direction) stores the position at +0x10C04 and builds the rotation with FUN_002410D8 from the
  direction (the frame z = −normalize(direction), x = normalize(z.z, 0, −z.x), y = z × x, as the paint camera's
  look-at, customisation.md). Its callers are the race's cutscene starts: FUN_003DF4D8 plays the race's intro
  cutscene (race object +0x6CC, placed at +0x6B4 with direction +0x6C0) and FUN_003DF7B0 the outro (+0x70C at
  +0x6F4 / +0x700, then it resets traffic FUN_0021DC60, peds FUN_0045E7C8 / FUN_0045EB20 and FUN_00402170). The
  race fills them from its `.rac` `CutSceneList` (FUN_003D8BA0, race.md): the `CutScene` node → +0x6B4 and the
  `FinishingCutScene` node → +0x6F4. Each node (FUN_003D8CC8) lists `filename <racers> <cutscene>` entries and takes
  the one whose racer count equals the race's (FUN_003D8A88), plus `Pos` p and `EndPos` q; FUN_003E0118 stores
  position = p, direction = normalize(q − p) and the cutscene name; the finishing node's direction is then negated
  (+0x700..+0x708). Free-roam cutscenes keep the identity.
The curve path (`.anim` curve data, FUN_00313310) advances the time by dt seconds and evaluates FUN_00313680. The 21 `.sanim` files use the tag `aniD`, which this
loader does not accept.

The `.sanim` files are not used: each of the 21 sits beside an `.anim` of the same name (racestart and test
scenes), the `sanim` string (0x64BFE9) is referenced by no code and no data pointer, and both animation loaders
(FUN_00457A38, FUN_005B65D8) accept only the tags `cmp`, `ani`, `ANI1` (and `ANI5` in the first), not `aniD`.

## Scene update and frame picking

FUN_003122B0 (once per frame, only while the animation load succeeded, +0x10C1C): a parked event (+0xB0) runs
(vtable +0x0C) and ends that update; otherwise the timed events (list +0xB8) not yet done with time ≤ the scene
time (+8) ask their blocking query (vtable +8): non-zero parks the event and returns, zero runs it. `ENDSCENE`
answers 1 (0x5BEBF0), the others 0 (0x5BEA70), so the end runs one update after its time. Then the actors update
(FUN_00314060), the camera (FUN_003132C8 → FUN_00313390, or FUN_00313310 for curve data) and time += dt
(DAT_00618E20). The start (FUN_00312158) clears the done flags, runs the startup events (+0xB4) and zeroes the time.
`ENDSCENE` execute (FUN_00315138) calls the owner's listener slot +0x14; `GENERIC` (FUN_00314AE0) passes its
`EventString:` (read by FUN_00314B18) to slot +0x10.

Frames are picked, not blended. Frame data (FUN_003136A8): one frame or phase ≤ 0 → 0, phase ≥ 1 → the last,
else x = phase · (frames − 1) and trunc(x), or the next when x − trunc(x) > 0.5. ANI1 curves (FUN_00457C38) use
frames (looping) or frames − 1, and phase ≥ 1 gives frame 0 when looping. ANI1 values are quantized at load
(FUN_00458520 → FUN_00459278): per value min and step = (max − min) / 65500 (0 below a range of 0.001), u16 codes
trunc((v − min) · 65500 / (max − min)); FUN_004591D0 reads min + step · code.

## Cast loading and `cast.ian`

FUN_00312478 (the cast loader) builds `$/cutscene/<name>/` and loads `cast.cs` (FUN_00312718), then the animations in
one of two ways chosen by its fourth argument:
- non-zero: "LoadCSAnimCurveData" (FUN_00312CA8), the per-actor `.anim` files (ANI1, above);
- zero: "LoadCSAnimFrameData" (FUN_00312B88), the cast-wide `cast.ian` (`<name>%s.ian`, read by FUN_003138A8), whose
  entries are handed to the cast's actors (+0xEBD0, stride 0x108) and the rest released.
Then `events.cs` (FUN_003129B0). Only `racestart_13l_puffy_2c_1` and `racestart_13l_puffy_3c_1` ship a `cast.ian`
(identical, 75,095 bytes).

Callers: the scene interface (scene +0x10C20) is read at three places (0x26CCE0, 0x26CFA4, 0x311620); only
FUN_0026CC48 calls the loader (slot +0x10), with `(scene, name, DAT_006163C8, 0, 1)`: the fourth argument is 0
(`daddu a3,zero,zero` at 0x26CCF8), so it always takes the `cast.ian` path. FUN_0026CED8 calls slot +0x0C (the actor
loop, FUN_00312408) and FUN_003115E8 releases the scene list (slot +8 with 3). FUN_0026CC48 itself is called only by
FUN_003DF450, which loads up to two names (its object +0x6CC and +0x70C, each when non-null) and then clears byte
+0x1B of the scene. So, from these call sites, a cutscene without `cast.ian` fails its animation load (the +0x0C1C
ok byte is cleared) and the per-actor `.anim` path (LoadCSAnimCurveData) is not reached; whether another, indirect
caller passes non-zero is not ruled out. Ruled out 2026-12-13: the loader FUN_00312478 sits only in the scene
interface vtable 0x6282A0 (slots +8 FUN_00311E48, +0x0C FUN_00312408, +0x10 FUN_00312478; installed only by the
scene constructor / destructor at 0x311D1C / 0x311E64), LoadCSAnimCurveData FUN_00312CA8 is called only from the
loader (0x312598) and has no data reference, and FUN_0026CC48 has no other caller or reference. So none of the 465
`.anim` files is loaded by the shipped game, and only the two `racestart_13l_puffy` scenes animate (GU-117). The
camera update FUN_00313390 reads values 0..7 of a frame whatever the value count, so a 20-value camera's values
8..19 (0, 0, −0.037, 0, 0, 0 and fill in `eor_02`) are never read. With the load failed, the manager's start FUN_0026CFE8 neither activates the manager (+0x18) nor
starts the scene, and the scene update FUN_003122B0 is gated on the same ok byte (+0x10C1C): the scene is skipped.

`ianD` (FUN_003138A8 → FUN_00313AA8; `mc3_assets::anim1::parse_ian`, which decodes the shipped files to their exact
length): `"ianD"`, u32 actors (2), u32 frames (465), u32 values per frame (115), u32 fixed-point shift (18), one u32
value count per actor (10 = the camera, 105 = the actor), one u32 file offset per frame, then the frames. A frame is a
2-bit code per value (four per byte, low bits first), then per value: 3 = a new i32, 2 = an i16 delta, 1 = an i8
delta, 0 = unchanged; deltas are multiplied by the play direction, and the value is the integer / 2^shift. Each actor
reads its slice of the frame (FUN_003137B0 / FUN_00313568 objects at +0x0C offsets), so the camera's 10 values have
the `.anim` camera layout (35 mm focal length, 1.26 in aperture, the fill words decoding to −8192).

Actors (2026-12-13): an actor update FUN_00314560 either poses its own animation object (+0x40 clear:
FUN_00458C88 with the frame, then the object's vt+0x10) or, for `cast.ian` actors (+0x40 set), hands the frame to the
cutscene client (scene +4 = DAT_006163C8, created by FUN_0026C660, vtable 0x625518 at +0x0C): slot +0x34
FUN_005BBD90 → FUN_0045F890(entity +0x58, frame values, actor +0x10) stores the values pointer at entity +0x158 and
the 12-float matrix at +0xF0..+0x11C. The entity is a pedestrian instance made by slot +0x30 FUN_0026C778 →
FUN_0045E968 (the ped manager, DAT_00619494; it hangs unless the manager's +0xFC / +0xFD are set): a name containing
`starter` loads the `racestarter` animation group (`racestarter_m` when the name contains `_m`) and creates the
instance with FUN_00465DB0; other names take the part before `_` as the body type (FUN_00465CD0). The instance's draw FUN_00460350, cutscene-driven (+0x154 bit 6, FUN_0045F918), points the skeleton's world
matrix (+0x0C) at the 12 floats at +0xF0 and poses it with FUN_00458C88(+0x158, skeleton, 1): the fast path's
rotations from value 3 on and the root position from values 0..2 (FUN_00458FD8). The engine draws the starter's
`rider.ppf` slot this way (`mc3::cutscene::Cutscene::actors`, `CutsceneActor` in main.rs).
On ENDSCENE the rendered race starters switch to their city's male or female CAL idle row.
The group names come from FUN_0045E968. Read `tune/ped/<city>/racestarter_{m,f}ped01.cal`
and the named ANI1 in `ped/anim`. Each shipped idle loops without transformed or lateral motion.
The model stays in slot 8 until outside every player's outer pedestrian circle (peds.md,
FUN_00469A90). An unavailable idle is logged and the actor hidden on release.
A starter's type is a rider type (traced 2026-12-21, GU-174): FUN_0046B228 builds `racestarter_mped01` / `_fped01`
(vtable 0x632D68, slot +0x20 FUN_0046A990 → FUN_0046AA18), whose rider branch looks the entity name + `_0` up in the
formatted rider names (FUN_002CAB68 → the `decal.pck` record of that slot) and keeps the record's model at +0x2C and
record +0x10 at +0x30. The instance draw FUN_0046ACE0 copies the record to the shader-class globals as the bike rider
draw FUN_002E97A8 does and calls the same class draws, except that `rider_chrome`'s colour (DAT_006D4CC0) stays the
record's +0x80 (1, 1, 1, 0.25 for slots 56..69) instead of a car's chrome. The engine passes the record and that
colour (`RiderInputs`), so a starter draws both passes like a bike's rider. The pedestrian begin
overrides state 8 to white with zero alpha before the first batch (vu1.md, Starter cloth).

## Events (registry FUN_003116F0)

Each event type is registered with a factory (FUN_003119E0): `CAMERA` 0x5BEAC8, `ENTITYANIM` 0x5BEB18, `ENTITYPOS`
0x5BEB60, `SETVISIBILITY` 0x5BEE10, `MODIFYSCENE` 0x5BEE58, `ENDSCENE` 0x5BEBF8, `EMITPARTICLES` 0x5BEC38, `GENERIC`
0x5BEA88, `FADEIN` 0x5BEC98, `FADEOUT` 0x5BECE0, and three more (0x5BEDC8, 0x5BED28, 0x5BED68). Event objects keep a
"done" byte at +4 that the execute method (vtable +0x0C) sets; vtable +0x10 reads the event's fields.
- `CAMERA` (vtable 0x628468): read `Anim:` (the cast's camera animation, FUN_00312EA8 kind 2) and an optional
  value stored at scene +0x10BCC; execute FUN_00314C30 → FUN_00313298: scene camera (+0x0C) animation = it, phase 0.
- `ENTITYPOS` (vtable 0x628438): read `Entity:` (FUN_00312DF8), `Position:` → +0x44 (the matrix's position row) and
  `Orientation:` (a vec3 read by the tokenizer's vt+0x60) → FUN_00240040 → the matrix at +0x20 (identity first);
  execute FUN_00314D68: matrix × scene transform (+0x10BE0) → the actor's vt+0x24 (set its matrix).
- `ENTITYANIM` (vtable 0x628450): read `Entity:` and `Anim:` (FUN_00312EA8 kind 1); execute FUN_00314C60: the
  actor's vt+0x20(anim) starts it.
`cast.cs` loading (FUN_00312718): `Version:`, then `Cast n { … }` fills n cast entries (scene +0x86C8, 400 bytes each,
count +0xC4) through FUN_00313EE0: `ref` (1) or `val` (0) at +0, the kind looked up by FUN_00313D80 in the table at
0x616450 (only `ENTITY` = 0 and `LEVEL` = 1; any other word hangs the game, so `LIGHTS` cannot be used here), the
name at +0x0C (and, for `val` without a match, a second word at +0x8C), then the entry's own loader (vtable +0x18C,
slot +0x0C). `Data { … }` entries go to scene +0xC8 (0x10C bytes each, count +0xC0) through their vtable's slot +0x0C;
`Bookmarks n { … }` reads n integers (as floats) into scene +0x10C18 (count +0x10C10) and FUN_003126A0. They are the
skip points, in frames: FUN_00311F40 takes the next one (+0x10C14) and, unless the scene is already past it, sets the
scene time +8 to bookmark / 30 and every phase to bookmark / the camera's frames (FUN_00312238). 178 of the 396 casts
have them; without one the skip does nothing to the scene. Ported (`Cutscene::skip`), unit-tested only: the races whose
scenes have bookmarks list 8 or 9 opponents and scenes for 2 to 6 racers.
Cast entries (FUN_00313E08, vtable 0x628320) create their object (+8) through the table DAT_00711C10[kind · 2 + ref]
(filled by FUN_003116F0): only `ENTITY` has real creators — FUN_00314720 (`val`: a new actor that loads the entity,
FUN_00314170) and FUN_00314758 (`ref`: a new actor with +0x40 = 1 bound to an object already in the world, looked up
by name through the scene world's vt+0x30 → +0x58); every other combination gets a stub, so `LEVEL` entries create
nothing.

Actors (0x60 bytes, FUN_003140F0, vtable 0x6282D0; matrix at +0x10, ref flag +0x40, visible +0x41, model +0x44,
frame +0x48, skeleton +0x4C, animation +0x50, phase +0x54):
- update FUN_00314560: phase += dt / (frames / 30), clamped to 0..1, and FUN_003136A8 picks the frame (+0x48), as for
  the camera; a loaded actor applies it to its skeleton (FUN_00458C88, then the skeleton's update), a `ref` actor
  hands it to the world's vt+0x34 with its matrix;
- draw FUN_003146C8: visible, non-`ref` actors through the world's vt+0x2C (model, skeleton, matrix).
So actor `.anim` frames are skeleton poses. FUN_00458C88(frame, skeleton, flag) maps a frame's values onto the
bones (skeleton definition: u16 bone count, byte 2 = the number of translation values, u16 at +4, byte 3; bone records
of 0x44 bytes with a flag word at +0x10; pose matrices of 0x40 bytes, Euler angles kept at +0x30):
- general case: a translation stream starts at value 0 and a rotation stream at value = byte 2. Bone by bone, flags
  0x80 / 0x100 / 0x200 take the translation x / y / z (into the pose matrix's +0x24 / +0x28 / +0x2C) from the
  translation stream, flag 1 takes all three rotations, otherwise flags 2 / 4 / 8 take rotation x / y / z (missing
  axes 0) from the rotation stream; the matrix is built from the XYZ Euler angles by FUN_00240040;
- fast case (byte 2 = 3, byte 3 = 0, u16 at +4 = 3 × bones): 3 values, then 3 Euler angles per bone; with the flag,
  the root position comes from FUN_00458FD8 (into bone 0's +0x24..+0x2C).

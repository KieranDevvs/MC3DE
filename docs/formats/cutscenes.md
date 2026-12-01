# Cutscenes (`cutscene/<name>/`)

1,156 folders (race starts, end-of-race scenes, rewards, tutorials). Files: `cast.cs` and `events.cs` (396 each),
`cscamera.anim` and per-actor `.anim` (465), `.sanim` (21) and `cast.ian` (2). The loader's strings (0x64BF00..):
`$/cutscene/%s`, `%s%s.%s`, the extensions `cs`, `ian`, `anim`, `sanim`, the stage markers `Before LoadCSCastFile`,
`Before / After LoadCSAnimCurveData`, `Before / After LoadCSAnimFrameData`, and the keywords below. Playback
(timing, camera switching, actor animation, audio sync) is not traced yet (F-51).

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

Shipped: 306 files with flags 0 and 10 values, 59 looping (flags 1) with 10, 33 with flags 0 and 20. Observed
ranges over every 10-value `cscamera.anim` (not yet tied to the player's code): values 0..2 within ±19 m (a position
in the scene's frame), value 3 in ±π, value 4 in ±π/2, value 5 in ±π (three Euler angles; the ±π/2 one looks like
pitch), value 6 in 20..60 (35 typical; likely the vertical field of view in degrees), value 7 in 1.26..1.42, and
values 8 / 9 always 0xCDCDCDCD (unused fill). The three header floats (e.g. 0.518, −0.360, −13.349 in
`atl_eor_02`) are not traced either. The 21 `.sanim` files use the tag `aniD`, which this
loader does not accept.

The `.sanim` files are not used: each of the 21 sits beside an `.anim` of the same name (racestart and test
scenes), the `sanim` string (0x64BFE9) is referenced by no code and no data pointer, and both animation loaders
(FUN_00457A38, FUN_005B65D8) accept only the tags `cmp`, `ani`, `ANI1` (and `ANI5` in the first), not `aniD`.

## Cast loading and `cast.ian`

FUN_00312478 (the cast loader) builds `$/cutscene/<name>/` and loads `cast.cs` (FUN_00312718), then the animations in
one of two ways chosen by its fourth argument:
- non-zero: "LoadCSAnimCurveData" (FUN_00312CA8), the per-actor `.anim` files (ANI1, above);
- zero: "LoadCSAnimFrameData" (FUN_00312B88), the cast-wide `cast.ian` (`<name>%s.ian`, read by FUN_003138A8), whose
  entries are handed to the cast's actors (+0xEBD0, stride 0x108) and the rest released.
Then `events.cs` (FUN_003129B0). Only `racestart_13l_puffy_2c_1` and `racestart_13l_puffy_3c_1` ship a `cast.ian`
(identical, 75,095 bytes: tag `ianD`, then u32 2, 465 (0x1D1), 115 (0x73), 18, 10, 105, followed by an increasing
offset table). The `ianD` body (FUN_003138A8) and which callers pass zero are not traced.

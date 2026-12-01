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

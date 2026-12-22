# PCSX2 comparison checklist (T-08)

Use one row per matched scene. Start with the same disc revision, language, progress, car,
upgrades, camera, city, weather and event. Record the PCSX2 version, renderer, aspect ratio,
deinterlacing and speed. Record the native commit and settings. For the initial visual pass
use 4:3 and `ps2_look` with default effects and shadows. Use disposable saves for purchases.

Align clips at the named cue. Keep the originals with audio and compare the same elapsed
times after the cue. Record timing differences in milliseconds and note any input or traffic
differences. Use a second attempt for a mismatch that may depend on random traffic.
Native golden images (T-05) only measure regression against earlier native frames.

## Capture queue

Each unchecked row needs a paired comparison. Check a row once its evidence is logged,
including a linked issue for any mismatch. A blocked attempt stays unchecked.

| Checked | Area and task | Start cue and action | Compare |
|---|---|---|---|
| [ ] | Front end GU-164 GU-165 | Title accepted, open Career then Purchase a Vehicle | City flyover path, transition length, first interactive garage frame |
| [ ] | Showroom GU-167 | Scion tC appears, select rear view 2 and cycle paint | Letterbox, tyre contact, wall brightness, reflections and price |
| [ ] | Garage C-05 | Apply a rim and paint, exit and reload | Car appearance, installed parts and cash delta |
| [ ] | Map GU-166 | Open San Diego map, select Gaslamp Quarter and return | Cursor position, legend, route and HUD arrow |
| [ ] | Cruise GU-154 | Flash a nearby rival while an offer is visible | Marker fade, label removal and follow prompt |
| [ ] | Tournament GU-150 GU-151 | First SDAutoX announcement, enter and finish a round | Narration count, beacon, results then standings and player highlight |
| [ ] | Race HUD G-11 | City Loop countdown ends, cross first gate | Speed, right bar fill direction, position and gate change |
| [x] | Handling V-04 | Stock Jetta (`vp_jetta_03`), full throttle, brake, slalom and handbrake turn from fixed spots (2026-12-22) | Times, speeds and paths: vehicle-physics.md "Measured against the PS2" |
| [ ] | Weather GU-129 | Rainy Tokyo dusk, pan past a lit road | Streak angle, spray, wet reflections and rain volume |
| [ ] | Lighting GU-94 GU-128 | Follow a rival in Atlanta at dawn and midnight | Icon tint, lamp halos and clipping |
| [ ] | Replay GU-122 | Select replay after a finish | First cut, finish camera and return to menu |
| [ ] | Movies GU-163 | Start T180 with subtitles off | First forced cue, line breaks, timing and fade |
| [ ] | Audio A-08 | Activate Zone with music playing | Music ducking, engine balance and recovery time |
| [ ] | Split screen M-01 | Launch a two-player race, pause from pad two | Viewports, HUD ownership, pause focus and both cameras on resume |

The existing Scion rear-view finding in [customisation](formats/customisation.md) gives a
starting angle. Lighting and transitions still need paired footage.

## Evidence entry

Copy this block per run. Link local clips by path and timestamp. Keep game footage out of Git.

- Task, date, tester and outcome (match / mismatch / blocked)
- Disc, emulator settings, native commit and settings
- Save state, vehicle, event and input sequence
- PCSX2 clip and cue time, native clip and cue time
- Observed differences, repeat result and [follow-up task](port-checklist.md)

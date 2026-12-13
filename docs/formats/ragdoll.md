# Ragdolls: `tune/creature/*.rag`, `tune/rider/rider.rag` (+ optional `.flex`) (F-53)

Five files: the pedestrians' `ped.rag`, `mped01.rag`, `fped01.rag`, `p_fstarter.rag` (60 lines each) and the
bike rider's `tune/rider/rider.rag` (12 links: 7 ball and 5 elbow joints, nothing fixed, `icsBone: root`). Read by FUN_00446958 (opened
with extension `rag`; the companion `flex` file is optional), bone names resolved against the creature's skeleton
(FUN_0058DEC8 → bone index at bone +0x38).

```
flex:      f                      global joint flex
damping:   f
[update:   sim | …]               "sim" switches the whole ragdoll to simulated update
[icsBone:  bone]                  inverse-kinematics root (default: the first fixed bone) → +0x60
[icsOffset: x y z]                → +0x54 (with an identity matrix at +0x30)
numLinks:  n                      articulated links (FUN_0057D100)
[numFixed: n  fixedBones: bone × n]   bones kept on the animation (+0x64 / +0x68)
bound: i  type: none | ball | elbow   × the creature's bound count (below); `none` is a root bound
  none:   offset: x y z   initOrient: x y z
  ball:   link: i  [anchorBone: bone]  [numBones: n  bones: bone × n]  parent: i
          (without anchorBone the first `bones:` name is the anchor, the other n − 1 the members)
          initOrient: x y z  centOrient: x y z  angleLimit: f  inertia: f  [flex: f]  [update: sim]
          → ball joint FUN_0057D2C0 (cone limit angleLimit about centOrient)
  elbow:  link: i  [anchorBone]  [numBones / bones]  parent: i  initAngle: f  centAngle: f  angleLimit: f
          inertia: f  [flex: f]  [update: sim]
          → hinge joint FUN_0057D458
```

Bound count (2026-12-13): the loop runs over u16 +0x4E of the ragdoll's +0 → +0x0C object (FUN_00446948), not
`numLinks`, which only sizes the articulated body (FUN_0057D100); a `none` bound must have no `link:` (a non-ball /
non-elbow type with a link makes the load return 0). The pedestrians' files have numLinks 4 and five bounds (the
root `none` + 4 balls); the rider's has numLinks 12 and twelve bounds, no root bound, with the anchors taken from
`bones:` (bound 0: anchor `root`, members `spine_01 pelvis`). Parsed by `MC3DE.Formats.Physics.Ragdoll`; no `.flex`
file ships.

The shipped files use 4 links (ball joints for both legs and both arms, anchored at the hips / shoulders, e.g.
`anchorBone: hip_l`, `bones: knee_l ankle_l`, `angleLimit: 0.3`, `inertia: 0.3`) and fix the spine, pelvis,
neck, head and clavicles (`numFixed: 8`).

Optional `.flex` file: `numsets: n`, then per set `name: s  [defaultflex: f]  linkflex: i f …` (named flex sets
selectable at run time).

Related data: the body mass and damping in `tune/phys/ped_ragdoll.phys` (`mass: 25`, `damping { linearC linearV
angularC angularV angularV2 }`), the contact surface `physicslib/ragdoll.physicst` (friction 0.4, elasticity 0),
and the rider's `tune/rider/rider_ragdoll.phys` / `.bnd`. The articulated-body simulation itself (FUN_0057D100..)
belongs to the collision / AI work (X-09, X-11).

Use (2026-12-13): only the rider's ragdoll is ever loaded. FUN_00446958's only call chain is FUN_004464B0 ←
FUN_00445650 ← FUN_00445780 ← the rider setup FUN_002E5898 (`tune/rider`), and no string in the exe holds `creature`
or `ped_ragdoll`, so the four `tune/creature` files and `tune/phys/ped_ragdoll.phys` are unused on the disc.

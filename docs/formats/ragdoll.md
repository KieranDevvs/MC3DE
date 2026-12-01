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
bound: i  type: none | ball | elbow   × (numLinks + 1); bound 0 is the root (type none)
  none:   offset: x y z   initOrient: x y z
  ball:   link: i  [anchorBone: bone]  [numBones: n  bones: bone × n]  parent: i
          initOrient: x y z  centOrient: x y z  angleLimit: f  inertia: f  [flex: f]  [update: sim]
          → ball joint FUN_0057D2C0 (cone limit angleLimit about centOrient)
  elbow:  link: i  [anchorBone]  [numBones / bones]  parent: i  initAngle: f  centAngle: f  angleLimit: f
          inertia: f  [flex: f]  [update: sim]  [offset: x y z]  [initOrient: x y z]
          → hinge joint FUN_0057D458
```

The shipped files use 4 links (ball joints for both legs and both arms, anchored at the hips / shoulders, e.g.
`anchorBone: hip_l`, `bones: knee_l ankle_l`, `angleLimit: 0.3`, `inertia: 0.3`) and fix the spine, pelvis,
neck, head and clavicles (`numFixed: 8`).

Optional `.flex` file: `numsets: n`, then per set `name: s  [defaultflex: f]  linkflex: i f …` (named flex sets
selectable at run time).

Related data: the body mass and damping in `tune/phys/ped_ragdoll.phys` (`mass: 25`, `damping { linearC linearV
angularC angularV angularV2 }`), the contact surface `physicslib/ragdoll.physicst` (friction 0.4, elasticity 0),
and the rider's `tune/rider/rider_ragdoll.phys` / `.bnd`. The articulated-body simulation itself (FUN_0057D100..)
belongs to the collision / AI work (X-09, X-11).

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

## How the loader uses the fields (traced 2026-12-14, V-09)

- Ball (`type: ball`): FUN_0057D2C0(angleLimit, (length + radius) / 2, radius, `inertia:`, the bound's `flex:` or
  the global one, the global `damping:`, …, centOrient, initOrient, parent). Both orientations are rotation vectors
  (FUN_002438E0 → quaternions at joint +0x3C / +0x4C); joint +0x2C / +0x30 = cos / sin(angleLimit / 2), +0x34 /
  +0x38 the same of angleLimit / 4; +0x10 = 1 / (((length + radius) / 2) · (inertia + 1)), +0x1C = (2 · radius)².
- Elbow (`type: elbow`): FUN_0057D458(angleLimit, centAngle, initAngle, then as the ball); the rest local is a turn
  of initAngle about x.
- The bound's hotdog (from the `.bnd`, in bound order) has its centroid moved by (0, (length + radius) / 2, 0); a
  linked bound's composite matrix is the link's rest frame (each joint's rest local after its parent's).
- `update: sim` picks the link mode 0x7080D0, otherwise the composite mode 0x708110.
- Against the skeleton (FUN_00446570, the rider's posed by `rider_stand` frame 0): each bound record's 3 × 3 is the
  composite matrix · the anchor's rest world ᵀ, its translation 0; type +0x30 = the ics bone's rest world ᵀ, +0x54
  `icsOffset:`.

## In the game

The rider's ragdoll starts at the last frame of an eject state (FUN_002EA4C0) with the root link held, and nothing
the game runs during a crash frees it (port-checklist V-09). So the articulated simulation never runs: the bounds
follow the playing fly / loop clip on one rigid body (`rider_ragdoll.phys`: mass 100 and its damping; FUN_002E5898's
material, friction 0.5 and elasticity 0.05), launched along the eject clip's root travel and eased upright each frame.
Ported as `ragdoll.rs`.

- The archetype's angular inertia (+0x24): `rider_ragdoll.phys` gives none, so its loader (FUN_004D9020, the bound
  already at +0xC) takes the composite's FUN_004763E0 with the mass: density = mass ÷ Σ the hotdogs' volumes
  r²π(length + 4r/3) (FUN_005CDC80), and per hotdog its own inertia FUN_003A7A48 (m_i / 3 · (l³/4 + r·l² + 2.25·l·r²
  + 1.6·r³) / (l + 4r/3) about x and z, m_i / 2 · r²(l + 1.0667r) / (l + 4r/3) about y) plus m_i times the
  parallel-axis terms of its cg (its `cg:`, else a non-zero `centroid:`) + its position; then each component is
  raised to a twentieth of the largest (FUN_004D92D8 → FUN_003A77A0). FUN_002E5898 recomputes it only when it is
  zero, which it never is. The composite's own cg is 0, so the holder sits at the ics frame.
- Collision: type 0x2000 (FUN_002E5898, archetype +0x10), include all (the default). Every archetype but an
  eliminated Last Man Out car includes 0x2000, so the ragdoll meets the city, props, traffic and cars, its own bike
  included.

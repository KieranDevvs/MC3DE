# Pedestrians (F-21)

## Data

| What | Where | Doc |
|---|---|---|
| Models, skeletons, per-city pedestrian set | `resources/city/<city>_peds.pck` (memory image, ~670 KB) | below |
| Animations | `ped/anim/*.anim` (114, ANI1, 69 channels for the pedestrian skeleton) | anim.md |
| Ragdolls | `tune/creature/{ped,mped01,fped01,p_fstarter}.rag` | ragdoll.md |
| Ragdoll body / surface | `tune/phys/ped_ragdoll.phys`, `physicslib/ragdoll.physicst` | ragdoll.md |
| Sidewalk graph | `city/<city>/<city>.graph` (text `GraphNode` sidewalk / corner / alcove / wall) | roadgraph.md |
| Reaction speech | ped pools at 0x63B028 (drastic / high / slight / ambient_hit) | audio.md |

`creature` in the checklist's wording is this ragdoll folder; there are no animals.

## `<city>_peds.pck`

Loaded by FUN_0045DE68 (`$/resources/city/%s_peds`, only when DAT_00619B10 + 0x10F is set), fixed up by
FUN_0045EDD8 → FUN_005A08B0: the root (file 0x80) is the pedestrian manager (vtable 0x632C10 after fixup), with
+0x1C a pointer, sub-objects fixed up at +0x24 (FUN_00469F20), +0x60 (FUN_004663A0), +0x88 (FUN_00463268), +0x98
(FUN_004651B8), +0xE4 (FUN_00464750), an array of 0x0C-byte records at +0xF0 (count u16 +0xF4, FUN_00501518 each)
and +0xE0 → FUN_00466798. It contains the pedestrian skeletons as 0x44-byte bone records (22 bones from
`mped01_root` / `fped01…`, see anim.md) and the models `mped01`, `mped02`, `fped01`, `fped02` with their textures.
The sub-objects' roles (model set, spawner, sidewalk data, animation set) are the pedestrian system (X-11) and are
not traced further yet.

The pedestrian bodies are not in the standard compiled-mesh format: `PckMesh.FindEmbedded` finds only 12 tiny or
empty meshes in `sd_peds.pck` (nothing drawable), so the skinned body meshes use another layout (sub-object +0x24
FUN_00469F20 or +0x60 FUN_004663A0 are the likely owners). Not decoded yet. The VIF data is the riders' skinned
packet stream all the same: `sd_peds.pck` holds 132 `MSCAL 8` codes (file 0x5DBCC..0xA32E4; rider slot 0: 56), the program the riders'
+2 / +44 / +86 / +128 packets call (vu1.md, F-19 RiderModel), but no 0x7A22A0 batch object (the riders' container,
{ tag, 0x122, count, … }) — and no pack pointer resolves into the 0x400 bytes before the first one, so the packets are reached
through another container, still to find (2026-12-13).

Sub-objects traced so far:

- +0x60 (FUN_004663A0): two arrays of **0x1A0-byte pedestrian instances** (pointer +0x00 / count u16 +0x04 and
  +0x08 / +0x0C, each fixed by FUN_00461D88), a pointer array +0x10 (count u16 +0x14) and +0x18 → FUN_0046B710. An
  instance (vtables 0x632CA8 / 0x632C80 / 0x632C58) embeds an object light rig at +0x30 (cleared with FUN_002A68F0 /
  FUN_002A69E0, city.md "Object light rig"), sub-objects at +0xD0 (FUN_00469460, five pointers), +0xD8
  (FUN_004637F0), +0xDC (FUN_00465688), +0xE0 (FUN_00463E90), +0xD4 (FUN_004693F8: type 1 / 2 → FUN_00469550 /
  FUN_00469588), pointers +0xC8 / +0xCC / +0x158 / +0x164, and +0x168 FUN_00461D50; +0xC0 = 0 / 1 picks one of
  two constant pairs (0x66739C / 0x6673A4, likely male / female).
- +0x24 (FUN_00469F20): six pointers and +0x04 → FUN_00500CB0 (vtable 0x634958 object).
- +0x88 (FUN_00463268): two arrays of 0x28-byte records (FUN_004631E8).
- +0x98 (FUN_004651B8): 0x1C-byte records (FUN_00465148).

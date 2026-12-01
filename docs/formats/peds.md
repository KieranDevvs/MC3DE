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
FUN_00469F20 or +0x60 FUN_004663A0 are the likely owners). Not decoded yet.

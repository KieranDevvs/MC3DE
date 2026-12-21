# Animation: `.anim` (1,597 files) (F-50)

Loader FUN_00457A38 opens `<name>.anim` and switches on the first word: `cmp\0` (FUN_00457380, compressed), `ani\0`
(header only), `ANI1` (FUN_004574B8), `ANI5` (FUN_00457800). Every shipped `.anim` is **ANI1**
(`MC3DE.Formats.Animation.Anim`, all 1,597 read and match their size exactly):

```
0x00  "ANI1"
0x04  u32 flags      bit 0 loop (→ anim +0x08 bit 0), bit 7: 6 extra values per frame, bit 31: a vec3 per frame
0x08  u32 frames     → anim +0x04
0x0C  u32 channels   → anim +0x06
0x10  f32 ×3         → anim +0x0C..+0x14
0x1C  frames × { f32 × (channels [+6]) [vec3] }      frame-major (FUN_00458840 per frame)
```

The loader then packs the frames into its run-time form (FUN_00458520 → FUN_00459278). Shipped variants (flags,
channels → files): (1, 10) 1,040; (0, 10) 322; (0, 69) 82 (pedestrians, `ped/anim`: 3 + 22 × 3); (0, 20) 63;
(1, 6) 57; (0, 105) 33.

**Channels map onto the skeleton's degrees of freedom.** The `.skel` text (version 104; parser FUN_0058CF68, `bone
name { offset x y z  euler … <dof tokens> child bones … }`) lists per bone the tokens `rotX` (flag 0x02 / 0x10),
`rotY` (0x04 / 0x20), `rotZ` (0x08 / 0x40), `transX` (0x80 / 0x400), `transY` (0x100 / 0x800), `transZ`, each
optionally followed by `lock` / `limit rotmin rotmax` (FUN_0058CDD0); each unlocked rotation / translation adds one
animation channel (count at bone +0x3E); `scaleX/Y/Z` are read and ignored, `visibility` sets flag 0x2000. A bone
whose flags end as 0x0E (all three rotations) becomes 0x0F. The pedestrians' 69 channels fit 3 root translations
plus 22 bones × 3 rotations. Channel order: bones in skeleton order (depth first, as listed), and inside a bone
the fixed flag order **transX, transY, transZ, rotX, rotY, rotZ** (only those present) — FUN_0058E118, which pairs
`…_l` / `…_r` bones for mirroring, counts the channels between two bones in exactly that order to store their channel
offset difference (bone +0x3A) and partner index (+0x3C).

Where the skeletons are, and a check of the mapping: the skeletons are compiled into the packs as arrays of 0x44-byte
bone records (the run-time bone of FUN_0058CF68): name pointer +0x0C, DOF flags u16 +0x10, a child / parent pointer
+0x18, offset vec3 +0x20, euler +0x2C, index u16 +0x38, mirror partner u8 +0x3C (0xFF none), translation channels
u8 +0x3D, rotation channels u8 +0x3E.

- Pedestrians, `resources/city/<city>_peds.pck` (e.g. San Diego file 0x4DD40): 22 bones — `mped01_root` (flags
  0x238E: 3 translations + 3 rotations), spine_01, spine_02, neck, head, clavicle / shoulder / elbow / wrist / index01
  × l / r (partners 5↔10 … 9↔14), pelvis, hip / knee / ankle × l / r (16↔19 …), each 0x200E (3 rotations): 3 + 66
  = **69 channels**, the pedestrian animations' count.
- Rider, `resources/vehicle/rider.ppf`: 70 copies of a 34-bone skeleton with **105 channels**, the rider
  animations' count.

Root motion (FUN_00456E60): channels 0–2 are the root position; when the header's first / third float
(+0x0C / +0x14) is at least 0.01 the x / z motion is extracted per frame into a delta table (anim +0x20) instead of
moving the root.

## Compiled clips in packs (tag 0x7AE048; `MC3DE.Formats.Animation.PackClip`)

The bike packs (`vp_<bike>_g.pck`, 12 of them) carry the rider's 42 clips as sampled objects; pointers are stored
addresses (file = stored − word 0 + 0x80). Clip: +0x04 u16 frames, +0x06 u16 channels, +0x08 u16 flags (bit 12: a
curve clip, evaluated per channel by FUN_00458198; none ship), +0x18 → sampled data, +0x24 → name. Sampled data
(FUN_004591D0, via FUN_00457BE0): u16 channels, u8 tracks, → u8 map[channels] (0xFF = constant), → f32 base[],
→ f32 scale[], → u16 data[frames][tracks]; value = base + scale · data[frame · tracks + map], written for the clip's own channel count only (FUN_00457BE0
passes −1, so the loop ends at data +0x00; eldiablo_r's 102-channel `impact_legflail` leaves the last bone as it was). The pack root (file
0x80) +0x4C → the clip table (tag 0x7A1CD8): 17 request clips then 41 state clips (F-19, port-checklist).

Posing (FUN_00458C88, fast path when the skeleton has 3 translation channels and 3 rotations on every bone): bone
i's Euler angles are channels 3 + 3i.., the root's position channels 0..2 (bone instances are 0x40 bytes: 3 × 3
rotation, translation +0x24, Euler +0x30). FUN_00240040 builds the rotation from cos / sin (FUN_0041C688, VU0) as
rows (cy·cz, cy·sz, −sy), (sx·sy·cz − cx·sz, sx·sy·sz + cx·cz, sx·cy), (cx·sy·cz + sx·sz, cx·sy·sz − sx·cz, cx·cy),
for row vectors; model = local · parent. Checked visually: `steer_med` on the rider skeleton is the crouched riding
pose (forward −z). Otherwise each bone reads its present translation then rotation channels in flag order.

## Pedestrian clips in the city ped packs (traced 2026-12-21; `mc3_assets::peds::PedClipData`)

`resources/city/<city>_peds.pck` root +0x88 → the animation groups (0x28 bytes each, count u16 +0x8C: → slots,
u16 count, the name at +8, `mped01` / `fped01`); a slot is 16 bytes { → clip, u32 index, u8 Transformed, u8 Loop, u8
Lateral, type 0x7A0350 } (peds.md). The clip is neither ANI1 nor the bike packs' sampled form:

```
+0x00 u16 frames   +0x02 u16 channels (69)   +0x04 f32 the root's travel, first → last frame
+0x08 → frames × { u16 stored, u16 capacity, → s16 values }
+0x1C → u8 per channel: at 3t, triplet t's first value in the frame's array
+0x20 → bit per channel: set, the value is stored (and the triplet's next stored value follows); clear, 0
```

FUN_005B7228 reads triplet t (channels 3t..3t+2) of a frame that way. Triplet 0 is the root position, s16 · 50 / 32767
(FUN_005B7388, the root delta; FUN_005B6E90's literal 0.0015259255); triplet k + 1 is bone k's x, y, z rotation as
an angle in 65536ths of a turn (FUN_005B61D0 stores `(short)(v · 32767 / π)`). Every value checked is the `.cal`
row's ANI1 value truncated that way (the San Diego walk, `sdmped01_walk01`). The draw FUN_00460350 → FUN_005B6090
(clip, skeleton, int(frame): no blending between frames) → FUN_005B6E90 builds each bone's local matrix from a sine
table DAT_007085A8 (FUN_005B7528 at startup: 641 entries, sin(i · π / 256)), indexed by the angle's top 9 bits and
interpolated by its low 7 bits / 128 (cosine 128 entries on), as rows (cy·cz, sz, −cz·sy), (sx·sy − cx·sz·cy, cx·cz,
cx·sz·sy + sx·cy), (sx·sz·cy + cx·sy, −sx·cz, cx·cy − sx·sz·sy): Rx · Rz · Ry for row vectors, not the ANI1 posing
order Rx · Ry · Rz of FUN_00240040. Only the root bone takes a translation (triplet 0). A cutscene-driven
pedestrian (+0x154 bit 0, FUN_0045F918) is posed from an ANI1-style clip +0x158 by FUN_00458C88 instead.

## `.sanim` (21 files, `cutscene/*/cscamera.sanim`)

The cutscene script's `CAMERA` command (0x3125D0 → FUN_00312B88, extension `sanim`) streams the camera through
FUN_003138A8; the stream object (FUN_003111A0 / FUN_00311480) is a plain ring buffer (no compression). Layout
(`MC3DE.Formats.Animation.SAnim`, all 21 decode and match their `cscamera.anim` twins on the 8 used channels; the
last two are unset 0xCDCDCDCD filler in the `.anim`):

```
"aniD"  u32 frames  u32 values (10)  u32 shift (18)  u32 frameOffset[frames]
frame (FUN_00313AA8): ceil(values / 4) code bytes, 2 bits per value, low bits first; then per value:
      0 unchanged, 1 s8 delta, 2 s16 delta, 3 absolute s32 (deltas × the play direction ±1)
value = int / 2^shift
```

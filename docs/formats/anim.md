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
(1, 6) 57; (0, 105) 33. What each channel drives depends on the animated object's skeleton (F-15 / F-53) and is not
traced yet.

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

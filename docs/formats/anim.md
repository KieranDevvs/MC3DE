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

The cutscene script's `CAMERA` command (0x3125D0 → FUN_00312B88, path built with the extension `sanim`) streams the
camera through FUN_003138A8, which reads via its own stream object (FUN_003111A0 open, FUN_00311480 read): magic,
a count n, then u32 channels (+0x10), u32 (+0x14), u32 (+0x28) and n per-frame u32 values feeding 0x14-byte
channel blocks (FUN_00458700), followed by streamed frame data (FUN_00311560 seeks past the header). The files
start `aniD` (e.g. 475, 10, 18, then rising offsets 0x77C, 0x7A7, …); the stream layer (likely compression) is not
traced, so they are not decoded. Each cutscene folder also carries `cscamera.anim` (ANI1) with the same frame and
channel counts (e.g. 475 × 10), readable now.

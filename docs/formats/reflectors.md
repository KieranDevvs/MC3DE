# Road reflectors (`city/<city>/<city>_reflector.ait`)

Small reflective road studs drawn along lane lines near the camera. The manager (0xB0 bytes, constructor
FUN_001DA940, vtable 0x624100, global DAT_00614710) is created by FUN_001DAB28 and loads the file in FUN_001DABA8
(`$/city/%s`, `%s_reflector.ait`, reader name `roadreflectors`). Atlanta's file is empty (0 nodes, 0 rails).

## File

```
Nodes 641
{
Node 0
	{
		Position -711.718079	-7.150001	499.999878
		Normal 0.000330	0.000000	-1.000000
	}
...
}
Rails 434
{
Rail 0
	{
PedRail 0
Color white
NoTraffic 0
LaneWidth 4.000000
SpeedLimit 0.000000
Road d_fwy_rd_root000
StartNode 0
EndNode 1
	}
...
}
Roads 1 { ... }   (not read)
```

Nodes (0x20 bytes each, array +0x9C, count +0x24): position +0x00, normal +0x10 (the road direction). Rails
(0x20 bytes, array +0xA0, count +0x28): midpoint +0x00, half the straight node distance +0x0C, start node (12 bits)
+0x10, end node (12 bits) +0x12. `PedRail`, `NoTraffic`, `LaneWidth`, `SpeedLimit` and `Road` are read and
discarded. Flags in the start-node word: 0x1000 = colour is not `white`; 0x2000 = curved, set when the end normals'
dot product is in (0.01, 0.99) (FUN_001DB1C8); 0x4000 = the ends' heights differ by more than 0.1 (FUN_001DB2E0;
not used by the draw).

The stud model is `fx/fx_reflector` (`reflector.mesh`, shader `road_reflector.shadert`: lighting none, texture
modulate, normal blend `Cs Cd As Cd`, alpharef 0).

## Manager settings (constructor defaults; nothing overrides them)

| Offset | Value | Use |
|---|---|---|
| +0x40 | 0.42, 0.42, 0.42, 1 | `white` stud colour |
| +0x50 | 0.42, 0.172, 0.053, 1 | other (`yellow`) stud colour |
| +0x78 | 200 | stud draw range (m) |
| +0x84 | 0.14 | base scale |
| +0x90 | 4.0 | brightness when facing the camera |
| +0x94, +0x98 | 0.016, 0.006 | distance scale factor near / at 400 m |
| +0x8C | per frame | minimum brightness |
| +0x80 | per frame | tan(fov / 2), fov from the camera (+0x19C, degrees) |

## Draw (vtable +0x14 = FUN_001DBD08 → FUN_001DB4A8 per rail)

Skipped when the game mode (DAT_00619B10 + 0x50) is 2. Per rail:

- minimum brightness = clamp(mean(mAmbientLight.rgb) × 1.5, 0, 1): the city variant's parFileIO `mAmbientLight`
  (the parFileIO object is embedded at +0x40 of the city manager DAT_00615B40, so +0xE0 is parFileIO +0xA0);
- skip the rail when |camera - midpoint|² - half² ≥ 40000 or it fails the frustum test (radius = half-length);
- n = (int)(length / 20) studs at t = i / n, i = 0..n-1: on the straight segment, or on curved rails on the Hermite
  curve with the node normals × length as tangents (FUN_001DB370);
- per stud within 200 m that passes the frustum test (radius 0.3): with d the distance and f = max(0, dot(normalised
  stud - camera, start normal)), brightness = min + (4 - min) × f; colour bytes = clamp(colour × brightness, 0, 1) ×
  255 for rgb and ((int)(alpha × (1 - clamp(d / 200)) × 255) + 1) >> 1 for alpha (0..128);
- matrix rows x = (n.z, 0, -n.x), y = (0, 1, 0), z = n (start node normal), all scaled by
  0.14 + d × tan(fov / 2) × (0.016 + (0.006 - 0.016) × clamp(d / 400)), at the stud position.

- **Frustum test** (COP2 macro code at 0x1DB5CC..0x1DB62C, decoded by hand): `lqc2` the point vf8 = (x, y, z, w)
  with w = the test radius term, and the two 4 × 4 matrices at 0x70000790 (vf4..vf7) and 0x700007D0; vf12 =
  M0 · (x, y, z, 1) and vf13 = M1 · (x, y, z, 1) (`vmulax / vmadday / vmaddaz / vmaddw`); `vclipw.xyz` vf12, vf8w
  and vf13, vf8w; the clip flags (`cfc2` vi18) are then masked: the point passes when |row · p| ≤ w for each of the
  six rows used. So the test is six plane-pair slabs of half-width w, not a sphere test; it equals the engine's
  sphere-vs-frustum test only if those rows are unit plane normals centred on the frustum, which depends on how the
  viewport set-up (FUN_0052E1C0 / FUN_0052E4E0, from the viewport's +0x10 / +0x50 matrices) fills 0x790 / 0x7D0 —
  not traced (GU-23).

Engine: `mc3_assets::reflector` reads the file, `mc3::reflectors` places the studs each frame (GU-23).

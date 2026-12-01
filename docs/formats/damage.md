# Car damage zones (`.damage`)

79 files, `tune/vehicle/customdata/<car>/<car>.damage`, one per car (bikes included). Read by the car constructor
FUN_002C55A0 (keywords at 0x648390: `damage`, `damagefile`, `num_zones`, `zone`, `num_subzones`, `zonebounds`,
`num_window_zones`); parsed by `mc3_assets::damage` (every file on the disc reads). Lines starting with `;` are
comments.

```
num_zones 16                      -> car +0x1830
zone 0                            (index, read and ignored)
num_subzones 3                    -> zone record +0 (0xAC-byte records from +0x1834)
0 1 0                             face normal        } k sub-zones,
0.25044 0.5   0.500256 0.9258     UV min, UV max     } 7 words each
...
zonebounds
zone 0
-1 0 -2.1658   0 0.9988 -0.908   box min, box max -> records 0x40 bytes from +0x2300; the reader adds the
                                  centre, the radius (half the diagonal) and its square
...
num_window_zones 5                -> +0x2720
zone 0 / num_subzones / sub-zones as above; each window sub-zone also gets a UV transform (0, 0, 1, 1)
```

The 350Z: 16 body zones (front, sides, rear … each split by face direction) and 5 window zones; the UV rectangles
lie in a 0..1 damage-texture space. How hits select zones and what the UV regions draw (dents, scratches, broken
glass) is the damage model, F-17 / R-20.

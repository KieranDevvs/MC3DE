# Tune files ("type: a")

Every tune object (`camTrackCS`, `hudSpeedometer`, `mcColorFilter`, `CarCfg`, `vehCarSim`, …) is loaded by the
same machinery (0x55F200..0x560400). The game's classes **register their fields**, then a reader fills them.

## Field registry (FUN_0055F7C0)

`register(obj, type, name, ptr, count, notify)` appends a 0x58-byte field record to the object's list (64 inline,
then heap): `+0 type`, `+4 u16 count` (elements), `+6 u16` element size for strings, `+8 name` (spaces removed,
at most 63 characters), `+0x48 ptr` (destination), `+0x4C notify` (when non-zero, FUN_0042A698(notify, 0) runs
after the field is read), `+0x50 next`. Names may be dotted (`TexData.Segment_Speed_X`): nested structures
register their fields with a `"%s.Field"` prefix in the parent's list.

| Type | Read as | Size |
|---|---|---|
| 0 | string token, into a buffer of the element size (+6) | n bytes |
| 1 | bool: integer ≠ 0 | 1 |
| 2 | s8 (integer) | 1 |
| 3 | u8 (integer) | 1 |
| 4 | s16 (integer) | 2 |
| 5 | s32 (integer) | 4 |
| 6 | float | 4 |
| 7 | vec2 | 8 |
| 8 | vec3 | 12 |
| 9 | vec4 (colours) | 16 |
| 10 | nested object: its own registry, read recursively (FUN_0055F738 creates one) | |

Each field reads `count` elements in sequence.

## Loading (FUN_0055F318 / FUN_0055F3D8)

The object's name (`+4`, default `"default"`) and its folder (vt+0x24, e.g. `tune/camera`) give the file
`<folder>/<name>.<ext>`; the file starts with `type: a` (text) or `type: b` (binary, reader FUN_00560118; no
shipped tune uses it). vt+0x14 registers the fields, the reader fills them, vt+0x18 runs after loading.

## Text reader (FUN_0055FC78)

Whitespace-separated tokens. Loop:
- an empty token (end of file) or `}` ends the current object; `{` is skipped (the class name line
  `camTrackCS {` reads as the token `camTrackCS`, unknown, then `{`);
- otherwise the token is looked up among the registered names with a **case-sensitive** `strcmp`
  (PTR 0x623008 → FUN_00432EC8); a match reads its values as above (type 10 recurses);
- an unknown name skips the rest of its line (FUN_004343C8), or, when the next token is `{`, the whole balanced
  `{ … }` block.

So field order does not matter, unknown fields are ignored, and fields missing from a file keep the values the
class's constructor set. There are no comments in the format (no shipped tune has any).

The engine's `mc3_assets::tune::Tune` follows these rules for reading (flattened `Outer.Inner` keys, case-sensitive
lookup, defaults supplied by the caller).

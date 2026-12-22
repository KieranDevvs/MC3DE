# Cheat codes

The options screen `CM_Cheat_Codes` (FUN_0034A7A0) shows the on-screen keyboard (`KeyboardShown`, `txtR2Prompt`) and
passes the entered text to **FUN_0034A4B0**. That function encodes the text with FUN_0034A438 and compares the
result (FUN_00432EC8, `strcmp`) with sixteen encoded strings at 0x653ADC..0x653B63. A match returns −1 (accepted),
no match 0. The screen is ported (frontend.md "Cheat codes (MenuCheats)"); the debug console's `cheat <code>` also
applies a code.

## Encoding (FUN_0034A438)

For character i (0-based) of the entered text: v = c + 0x45 + i; out = 'A' + (v − 0x41) mod 58 (or '{' + … when
v < 0x41, which no printable input reaches). So the stored form is 'A' + (c + 4 + i) mod 58, and decoding picks
the input character in that residue class (all codes decode to lower-case letters except the first letter of one).

## Codes and their effects

| Stored | Code | Effect in FUN_0034A4B0 |
|---|---|---|
| `CAnrIHzH` | `roadtrip` | DAT_00619B1C = DAT_00619B1D = 1 |
| `nDBGHsFMGNMU` | `crosscountry` | same as `roadtrip` |
| `FDooCIGJtQG` | `urbansprawl` | same as `roadtrip` |
| `sKCsGqxJH` | `hyperagro` | DAT_0061B1B8 = 1 |
| `orrBH` | `dfens` | DAT_00619ACC = 1 |
| `lxywC` | `allin` | DAT_00619ACC = 0 |
| `]vAF` | `Rjnr` (first letter upper-case: 'R' is the only printable input for ']') | DAT_00619ACC = 2 |
| `zzGvtHFsw` | `ontheroad` | DAT_0061624D = 1 |
| `CuzpJA` | `rimbuk` | (DAT_00619E00 +0x0C) +0xAC0 −= 1 while > 0 |
| `vGoAxH` | `kubmir` | (DAT_00619E00 +0x0C) +0xAC0 += 1 while ≤ 99999 |
| `EDLHwyJsMBJIB` | `trythisathome` | toggles DAT_00619D64: the two-wheeler fire/smoke effect (particles.md "Damaged-engine smoke") and its loop, which has no sample (audio.md "Cheat-only bike loop") |
| `rqGvtquB` | `getheadj` | DAT_00619D68 = 0 |
| `rqGvtquC` | `getheadk` | DAT_00619D68 = 1 |
| `rqGvtquD` | `getheadl` | DAT_00619D68 = 2 |
| `rqGvtquE` | `getheadm` | DAT_00619D68 = 3 |
| `xpxHyH` | `mdktjr` | DAT_0061489E = 1 |

## In the engine

`mc3::cheats` holds the encoding, the sixteen stored strings and the globals. The debug console's `cheat <code>`
stands in for the options screen; the case of the code counts. The effects the engine has the systems for are
applied:
- `ontheroad`: `Car::collide` returns at once.
- `allin` / `dfens` / `Rjnr`: the ability is reloaded with the forced kind (`Kind::for_class`).
- `hyperagro`: the ability is reloaded with the Force / PlayerAccel override.

The others set their flag only: the arcade unlocks wait on the arcade setup (G-06), money on the profile (S-01),
the bike fire effect and the novelty heads on the riders (F-19), and the code entry screen on the options menu
(U-03, S-04).

## What the globals do

- **DAT_00619B1C / DAT_00619B1D** (`roadtrip`, `crosscountry`, `urbansprawl`): FUN_004D43B0 returns "available" at
  once when 1C is set, and FUN_004D42A8 skips its FUN_004D7500(…, 5, …) check when 1D is set: the unlock tests of
  the career items (FUN_004D43B0 compares the item's byte +0x11 with progress counters, e.g. +0xABD). The flags
  are read nowhere else (the only loads are 0x4D42B0 and 0x4D43CC), and both tests serve the **arcade** city and
  race choosers (resolved 2026-12-07):
  - FUN_004D42A8(career, city) is "the city is unlocked": `IsUnlocked(5 = C, city, default 1)` (progress.md). Its
    callers: the arcade setup's entry FUN_0033CB00 (`CM_Arcade`) and its resets FUN_001A6050 / FUN_00345090 (back
    to city 0 when the chosen city is locked), the city cyclers FUN_0033D9E8 / FUN_0035C158 (step over locked cities
    and cities with no races, of the first four), FUN_00380AC0 ("more than one city is unlocked") and FUN_0035BD80
    (the `Continue` prompt). With 1D set every city counts as unlocked.
  - FUN_004D43B0(career, city, race) is "this `.loc` race is available": the city test, then the race record's
    career order (+0x11): below 10 (below 2 in city 3) it is available; otherwise FUN_004D4378 must pass, and then
    order 0xFF, the career order (+0xABD ≥ order + 40, or ≥ 200; city 3 instead FUN_004C9648 ≥ 100) or the race
    counts (FUN_004C7C88 + FUN_004C8220 < FUN_004C8988) make it available. Its callers are the arcade setup FUN_0033CB00 and the race chooser FUN_0033D6F8.
    FUN_004D4378 is `IsUnlocked(RACE_C, city << 16 | race, 1)`; FUN_004C9648 is min(Tokyo filler wins +0xA74 + 12,
    `NumTokyoRaces` +0xC94) · 100 / `NumTokyoRaces`; the counts are the open (+0xA58) and put-aside (+0xA64) records of
    that (city, race) against the long-term race info u16 +0x5A + (city · 0xA0 + race) · 2. Ported:
    `career::race_available`, which Next Race uses with a fresh profile (so Atlanta and Detroit, locked by their `C`
    rows, and the career-ordered races from 10 up need the cheat).
    With 1C set every race is available.

  So the three codes open every city and every race in arcade mode (G-06); they do not touch the career.
- **DAT_0061B1B8** (`hyperagro`): FUN_0050FC20 (special-ability tune load) overrides `Force` = (800, 800, −6000) and
  `PlayerAccel` = 50 unless DAT_00619B00 = 2 (abilities.md).
- **DAT_00619ACC** (`allin` 0, `dfens` 1, `Rjnr` 2; default −1): forces every car's special ability to Zone, Agro or
  Roar (abilities.md "Which ability a car gets").
- **DAT_0061624D** (`ontheroad`): **no damage** (identified 2026-12-07). It is read once, in FUN_002D2CC8, the
  vehicle damage object's contact callback (vtable 0x631658 slot +0x0C, damage.md). When it is set (and not in
  DAT_00619B00 = 2 with a network session, FUN_004B7218), the test at 0x2D3EF4 branches to the exit (0x2D3F2C →
  0x2D41A0). That comes after the contact's particles (FUN_001D5410), impact / scrape sounds (FUN_002D1860) and pad
  effects (FUN_0045A9D8 / FUN_0045AB80), but before the damage response
  FUN_002D41E8 (the impact, wreck and their pad effects) and the zone pass at 0x2D3F38.. (dents, the paint scratches
  FUN_002C7958 over customisation +0x1830). So the car still sparks and sounds on contact but takes no damage.
- **+0xAC0** (`rimbuk` −1, `kubmir` +1, clamped 0..100000) on the profile object at DAT_00619E00 +0x0C: the
  player's money. The front-end info panel (0x1AC174) formats it (FUN_003240B0) into the `MyMoney` field right after
  `ClassClubName`; the garage/shop code (0x32D984.., 0x333C30..) reads and writes the same field.
- **DAT_00619D68** (`getheadj..m` = 0..3; default −1): FUN_002E53E8 stores it in the rider/driver object's +0xD4
  (the per-network-player value from FUN_004BD970 is replaced by it for local players); the same function builds
  `$/rider/%s` paths. FUN_002E53E8 then uses +0xD4 (when not −1) to pick +0xD0 = entry +0xD4 of the list at
  (DAT_006160CC +0x3C) → +0x00, beside +0xCC = the rider record (0xC0 bytes each, list +0x40, index from the profile
  +0x1214). The archive has six head props (`fx/head_bunnyears`, `head_happy_face`, `head_pumpkin`, `head_skull`,
  `head_snowman`, `head_space_helmet`). The list at root +0x3C has four 0x10-byte stream records (vtable 0x7A2CA8,
  offset 0) whose handles 0x3800011..0x3800014 are pack 7 slots 17..20. FUN_002CADB0 numbers the shared vehicle
  packs as it loads them: decal 1, exhaust 2, tire 3, brake 4, rim 5, rider 6, shared_tex 7, so these are
  `shared_tex.ppf` slots 17..20, each a one-mesh resource that names its head:

  | Code | DAT_00619D68 | Slot | Resource names |
  |---|---|---|---|
  | `getheadj` | 0 | 17 | `fx_happyface` (with `__envmap__`) |
  | `getheadk` | 1 | 18 | `head_pumpkin` |
  | `getheadl` | 2 | 19 | `head_bunnyears` |
  | `getheadm` | 3 | 20 | `head_snowman` |

  The skull and space helmet props are not reachable by a code. FUN_004BD970 returns DAT_00619D68 itself
  (0x4BD970: `lw v0, 0x619D68`), so every rider takes the head, the opponents' included.

  The slots' shaders (read with the car pack readers, `CarDefinition.ReadShaderBindings` / `ReadShaderStates` /
  `ChromeSetup`; `PpfPack.SlotBase` finds slots 19 and 20, which carry no named entries, by their model block at 0x900
  / 0xB00 with the model vtable 0x007AA728 at +0x20):

  | Slot | Templates (texture %0, second layer) |
  |---|---|
  | 17 | `default_shiny` (`fx_happyface`, `__envmap__`; basecolor 0x80FFFFFF) |
  | 18 | `default_shiny` (`head_pumpkin`, `fx_rider_vinyl_dot`); `chrome` (`none`) with its own arguments (0.8, 0.8, 0.25, lift 1): the glowing face |
  | 19 | `lit_textured` (`head_bunnyears`; program 15) |
  | 20 | `lit_textured` (`head_snowman`; program 15) |

  The snowman's batches carry morph vectors at +128 (208 distinct); the other heads' +128 is (255, 255, 255, 255) or
  (127..128, …, 255), zone 15. The draw (FUN_002E97A8 after the body, 0x2E9C94..0x2E9D54): FUN_003B2248 makes the
  entry resident, then the model's vt+0x20(model, rider +0x114, rider +0xE0, sweep 0..6, LOD +0x17C, 0, 0) — +0xE0
  being the copy of the `head` bone's world matrix the pose update FUN_002E5BC0 makes at its end (0x2E8D5C..0x2E8DF4)
  before, for a head whose DAT_00649EB4 byte is set (FUN_002E9060: 1, 1, 0, 1, 1), it scales the `head` bone by 0
  (FUN_002408F8) and then each child (+0x18, siblings +0x14) and each child's child by 0 with the translation set to the
  head's (+0x104..+0x10C) — two levels, not the whole subtree. The snowman first adds the frame time DAT_00618E20 to
  +0x180 (zeroed by the reset FUN_002E4CF0) and calls FUN_002F4410(clamp(+0x180 / 60, 0, 1)): its melt. The other
  heads draw under the morph table the bike's own draw left (FUN_002FD2E8 at 0x2FD7A4 in FUN_002FD4A8, restored after
  the parts draw at 0x306C34; nothing else writes it before the rider draw at 0x2FF1BC): the bike's dents.

  **Ported 2026-12-21** (F-19): `mc3de heads` / `setup` export `heads/head_0..3.glb` (`ModelLoader.LoadCar(headsOnly)`,
  `HeadPart`); the engine draws the head at the rider's `head` bone under the rider rig (`draw_head`), collapses the
  rider's own head (`rider::hide_head`), melts the snowman on the CPU (`rider::melt`) and gives the others the bike's
  dent table. The pumpkin's `default_shiny` pass 2 lays its texture where the others lay the map
  (`RigPasses::Shiny { texture }`). `--cheat CODE` (PC-only, for checks) applies a code at load. Checked by unit tests
  and the four heads rendered on the 999R (front and back, the snowman at 4 s and 70 s), not compared with the PS2
  game.
- **DAT_0061489E** (`mdktjr`): FUN_003750A8 builds the online news URL
  `http://online.rockstargames.com/mc3/<x>/news[_preview].txt`; the flag adds `_preview`. Online services are out
  of scope for the PC port.
- **DAT_00619D64** (`trythisathome`): see the table above.

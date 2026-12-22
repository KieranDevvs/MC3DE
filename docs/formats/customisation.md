# Customisation data (F-78)

## Catalogues: `tune/vehicle/customdata/*.txt` (FUN_004B4918)

One loader (called from FUN_001A9C38 and FUN_00324DC8) reads all the name lists from `$/tune/vehicle/customdata`
(extension `txt`). Each file is a set of named sections `<section> { … }`, one name per line (lines read with
FUN_00434220; blank lines skipped), appended to string lists:

| File | Sections read (in order) |
|---|---|
| `windowTextures` | the class sections of table 0x619AD8 — read only for the first entry, `all` |
| `logoTextures` | `big`, `logos`, `fonts` |
| `decalTextures` | `all`, `sports`, `suv`, `muscle`, `sportbike`, `chopper`, `paintjobs` (table 0x619AD8) |
| `customwheels` | `tires`, `biketires`, `rims`, `brakes` |
| `shared_vehicle_textures` | `textures` |
| `customexhausts` | `exhausts` |
| `customriders` | `riders` (`<name> <count>`, names formatted `"%s_%d"`) |
| `paintjobs/paintjoblist` | paint types `Gloss`, `Metallic`, `ColorShift`, `Pearlescent`, `Matte`, `Enamel` (`<type> <count> { names }`) |

`paintjobs/miscpartcolors.txt` (`WindowTint`, `Neon` lists) and `customplates.txt` (`plates { <state>_<n> {
background font textoffset x y numletters n } … }`, read by the `customPlates` code) follow the same block style;
their readers are separate and not traced here.

## Per-car custom data: `tune/vehicle/customdata/<vp>/default.mccarcustom` (`mcCarCustom`, FUN_002CB588)

Fields on the car object: `m_hasLeftBrakeRotors_0/1` bool +0x12F4 / +0x12F5, `m_hasRightBrakeRotors_0/1` bool
+0x12F6 / +0x12F7, `m_brakeRotorSizes_0/1` f32 +0x12F8 / +0x12FC, `m_hasXenonHeadlights` bool +0x11ED. The constructor (0x2C5888) sets
every rotor and 10.0.

The rotor fields serve the bikes only (traced and ported 2026-12-20, GU-169): the parts draw's two-wheeler loop
(FUN_00304278, 0x305F9C) draws the `brake.ppf` model of `BrakeMdlIdx` (4..17 are the bikes' discs) with the wheel bone's
matrix, so it spins: rows normalised, rows 1 and 2 × size · 0.0254 (the size is in inches), row 0 × vehicle +0x11D8 =
0.89. The right disc (+0x12F6 + wheel) sits at +v along the bone's row 0 (v = the bone data's +0x24, the tyre's
half-width input), the left one (+0x12F4 + wheel) is a copy at −v with row 0 × 0.89 once more and no mirroring. Like
the calipers it is drawn only on the viewing player's vehicle. Four-wheelers keep the caliper rule
(car-definition.md). `ModelLoader.BikeRotors`.

## Licence plates (`__licenseplate__`, `mc3_assets::plate`)

`customplates.txt` (FUN_002CA7F0) fills the plate style table at 0x70FC40 (0x4C bytes each, file order: +0x00
`textoffset` x, +0x04 y, +0x08 `numletters`, +0x0C `background` name, +0x2C `font` name) and two name lists, the
backgrounds (0x7118C0, count DAT_006160C0) and the fonts of styles with letters (0x711A40, DAT_006160C4), each name
once in order of first use. decal.pck root +0x1C (80) and +0x20 (63) hold the matching images: stream records
(vtable 0x7AA6F8) into `decal.ppf`, the resource object (+0x20) pointing (+4) at a texture object in the city
layout (tag 0x7A27A8), PSMT8, linear rows stored bottom row first, CLUT in CSM1 order (+0x84 = 1).

The car's `.carcfg` gives `LicenseBG` (the style index, → car +0x117C) and `letter1..7` (ASCII), each turned into a
glyph by FUN_002C8DB8: its position in `ABCDEFGHIJKLMNOPQRSTUVWXYZ *@&+ 0123456789` (0x6483E0), else 26 (space); the
font sheets are 256 × 128, 16 × 32 cells, glyph g at row g >> 4, column g & 15 counted from row 0.

The customisation resource FUN_002C55A0 creates the plate (+0x1810) as a 128 × 64 PSMT8 image with an all-0xFF
CLUT; FUN_002C8DF8 composes it in two steps (state +0x3215: 1, then 2): the background's indices and CLUT are
copied in, then for letter i < `numletters` its 16 × 32 cell goes to x = `textoffset x` + 16·i (DAT_0064840C = 16),
rows `textoffset y`.. counted from the plate's last row (the font's likewise from its last), each texel copied when
its CLUT alpha is above 0x3F. The car fixup FUN_003073AC installs it as the texture library's +0xC
(FUN_003B5EE8), which the `__licenseplate__` binding resolves to (FUN_003B5C50).

The logo image (+0x180C, `__logo__`) is 8 × 8 and transparent unless the resource's +0x1220 flag is set (the
constructor's fourth argument: 1 for the player's vehicles FUN_0050B708 / 0x50B9A0 unless the vehicle class is a bike,
FUN_004B2188 = classes 5, 6, 7, 10; 0 for the racers' vehicles FUN_00416250); then 128 or 256 square (game mode 5),
drawn by FUN_002C966C (`mc3_assets::plate::car_logos`, ported 2026-12-07).

The `logoTextures` lists are decal.pck root +0x14 `big` (134), +0x10 `logos` (89) and +0x18 the window fonts (13):
arrays of texture objects resident in the pck (tag 0x7A27A8, name +0x78, TEX0 +0x10, level 0 at +0x4C offset / +0x50
handle into `decal.ppf`, CSM1 CLUT at the last level's data + 0x90 + u16 +0x80 × 16). `big` images are 128 × 64,
`logos` 64 × 32, the fonts 256 × 128; all 236 logo images share one CLUT (entries 0 and 126 have alpha 0).

FUN_002C966C draws 14 strips. Strip i takes logo `Logos[i]` (carcfg s16 × 14 +0x74 → car +0x10F8, s32 each) from
`big` for i < 2 (128 × 16) and from `logos` otherwise (64 × 16), copies the logo's whole CLUT over the image's and
then the strip: source texel (x, H − 1 − y) → image (x0 + x, 127 − (y0 + y)), y < 16, with (x0, y0) = (0, 0),
(0, 16), then (0 | 63, 32 + 16k) for k = 0..4 and (0 | 63, 111) (doubled in mode 5). A strip is redrawn only when its
logo differs from the cache +0x1130 (initialised to −1 by FUN_002C55A0, so the first run draws all 14); a logo whose
texture is not resident yet makes the function return 0 (retry). `UseCustomLogosFront` / `Rear` (+0x61 / +0x62 →
+0x10B4 / +0x10B5) replace strips 0–1 with text from the fonts (+0x10B8 + 32·i: eight glyph indices, ≥ 0x24 blank,
centred by the per-font widths at 0x6199F8): ported 2026-12-20, "Custom window lettering".

Stock carcfgs mostly have `Logos` 0 (`dcl_blank_lg` / `_sm`, all index 126: transparent); 14 choose logos (the 300C,
Charger and Magnum DUB, Eclipse presets, SL55, `vp_ext_03`, the Saleen's `Logos 118` = `dcl_mftr_saleen_lg`, …).

## Garage

- `tune/garage/<vp>.mcgarage` (`mcGarage`, the front end's +0x4D8; FUN_00338B48): per view v of the 22 in the
  table at 0x6179D0 (Front Bumper, Side Panel, Rear Bumper, Spoiler, Hood, Tires, Front Window, Rear Window, Door
  Decals, Vinyl, Car Overview, License Plate, Rear Panel, Front Wheels, All Wheels, Exhaust, Wheelie Bar, Middle
  Panel, Tail Lights, Side Exhaust, Side Badges, Rear Badges) the keys `%s Camera` (+0x0C + 12 · v) and `Look %s`
  (+0x114 + 12 · v), the registry dropping the spaces; view 10 (Car Overview) is skipped, so it keeps the shared
  overview. Ported (`garage::Views`).
- `tune/garage/garage.garageshared` (`garageShared`, FUN_00338C48): `OverviewSpot` vec3 +0x4C, `OverviewLookatSpot`
  vec3 +0x58, `CarSpot<city>` vec3 and `CarAngle<city>` f32 per city (where the car stands in each city's garage),
  `Ambient Color` +0x8C, `Light Intensity` +0x90, `Light Color` +0x94, `Camera Transition Time` +0x64,
  `CameraFOV` +0x68 (f32; spaces in names are dropped by the registry). The object is the front end's +0x8C8
  (FUN_00324010 in the front-end constructor FUN_00324DC8: vtable 0x628650, +0x68 and +0x70 = 40, byte +0x98 = 0);
  the keys `CarSpot%s` / `CarAngle%s` take the city records' names (DAT_00619D4C, 0x4C bytes each: sd, atlanta,
  detroit, tokyo), the spots at +0x0C + 12 · city and the angles at +0x3C + 4 · city. FUN_00325B38 turns the car
  (FUN_00244F20) by the session city's angle less the first city's. Ported (`garage::Shared`).
- **Camera move times** (2026-12-20). Every call of the camera move FUN_00326228(time, garage, view, …) passes a
  constant, and none reads `Camera Transition Time` +0x64 (0.3 in the data; parsed by the port, unused): 0.6 s
  (0x3F19999A) for the menu views (FUN_0032D4B8 at 0x32D4F0 / 0x32D7B0 / 0x32D7D4), the drive-out (0x3320B8),
  FUN_00333198 (0x333724, 0x33396C) and FUN_003375C0 (0x338454); 0.3 s and 3.0 s in the idle tour FUN_00336690;
  0.03 s (0x3CF5C28F) to the overview at the front end's construction (FUN_00324DC8, 0x325694) and in FUN_003375C0
  (0x337AE4, behind the pause flag +9 and +0x1C). The port's moves use the same 0.6, 0.3 and 3.0 s. For the 0.03 s
  moves: FUN_00326228 starts every move from the camera
  object's current eye (garage +0xC, +0x34..+0x3C, stored relative to the car spot +0x8D4 + 12 · city) and target
  (+0xA4..+0xAC), returns at once when the view is already the current one (+0x4D4) unless forced, and sets the time
  +0x92C; at the construction the move is followed at once by
  FUN_00326588, which puts the eye on the overview and the move's start (+0x790) and end (+0x79C, also +0x774) on
  the same overview target, so it runs from the overview to itself: a snap, as the port's `GarageCamera::new`. The other
  0.03 s move, in FUN_003375C0 (0x337AE4), runs when the movie at garage +0x14 is up (its +4 set and its +9 set) and
  the garage's byte +0x1C is set. It is forced (FUN_00326228's last argument 1), so it re-centres the overview even
  when that is already the view, and it comes with the movie's `Fortune` / `updatemoney` and the prompts `PR_Accept` /
  `PR_Back` (`txtPrompt_accept` / `txtPrompt_back`, FUN_00323A08 / FUN_00320918). +0x1C is set to 1 only by the front end's
  constructor (0x324F74) and cleared right after the move (0x337B74), so this is a one-shot on the first update with
  the movie up, while the camera still stands on the overview the constructor snapped it to: again the overview to
  itself, which the port's start on the overview matches (traced 2026-12-20). It would differ only if the overview
  were turned before the movie is up, which the trace does not show happening.
- **Where the garage runs.** The career's garage (root state 7, from `SD_Garage` FUN_003498C8 or the pause's Go to
  Garage) leaves through FUN_004C00D0's request 0x12: app state 5 (FUN_001A6470) sets DAT_00619B00 = 5, shows
  loading screen 1, tears down and reloads game states 0..2 (only 1..2 when state 0 is still loaded, after
  FUN_001A9898(…, 1, 9)) and then state 4, the front end (vtable 0x623E80: enter FUN_001BE2B0 loads the string set
  8 `mcstrings08`, the music and sounds (`Garage`, FUN_00207700), the 0xC0-byte FUN_003B5108 object and the front
  end FUN_003259A8 → FUN_00324DC8; leave FUN_001BE4C8). The front-end constructor loads the current garage car (the
  garage slot DAT_006E08FD, or the showroom record when DAT_006179B5) into the player vehicle, places the camera
  from `OverviewSpot` / `OverviewLookatSpot` and steps the car's physics 60 times to settle it (FUN_002C3338).
  Leaving the garage (FUN_00332220, after the save point FUN_00332578): DAT_006E08FD = the front end's slot +0x731;
  in career, with no car in the slot or a cop car (FUN_002C31A0 → FUN_004B2178, class 9 / 10), DAT_00617984 = 2,
  career event 5, the career city (knowledge base +0x50) made current, the update and the leave → MenuCareer; with
  a car, the session race reset (set-up +0x13 / +0x14 = 1, DAT_006F2CF0 = 0, DAT_006F2CF2 = the slot, the garage
  camera career +0x20..+0x2C per city), the update and the leave → the career's next state; outside career
  request 0x16 when the front end was entered from state 3, else 6 (back to the race). Ported: career state 7
  loads the career city's variant with `--garage` (`career_garage`) and the exit is `garage_exit`; outside
  career `arcade_garage` does the same for a race or the main menu. No garage code tests the session mode: cars, parts
  and test drives are sold there too. A race's showroom car (DAT_006179B5) opens the movie's showroom on its own row
  (FUN_003375C0 at 0x3377A8, FUN_00337230; `selected2`, `fromtestdrive`), and the exit hands the shown car to the race
  (traced and ported 2026-12-20, GU-144). The save point before it is ported (`garage_save_point`, pc-save.md).
- **Car and camera** (FUN_00325BB8, FUN_00326588): the car's body goes to `CarSpot<city>` (FUN_005611D8) with the
  euler (0, `CarAngle<city>`, 0) (+0x8C..+0x94). The camera (the car's camera object, front end +0xC) is an orbit
  camera: target +0x79C, distance +0xA4, yaw +0xA8, −pitch +0xAC, FOV +0x88 = `CameraFOV`. Its 22 views are
  camera points +0x4E4 + 12 · v and look-at points +0x5EC + 12 · v, given in the first city's frame (each point is
  turned by FUN_00325B38 / FUN_00325B78, x' = z sin a + x cos a, z' = z cos a − x sin a with a = CarAngle[city] −
  CarAngle[sd], and added to the car spot); the constructor fills all 22 with the 350Z's `Vinyl` pair, the car's
  `.mcgarage` (FUN_00325A20) the part views, and view 10 is the overview (`OverviewSpot` / `OverviewLookatSpot`
  copied to +0x55C / +0x664). FUN_00326228(time, v) starts a move to view v over `time` (+0x700 / +0x704 the start
  and end clock); FUN_00332B58 eases it with (1 − cos πt) / 2, the distance through 5.5 m when the yaw turns more
  than 90°. The move's time is the caller's (the menus pass 0.6, 0.3, 3 or
  0.03 s); the FOV goes from the camera's to `CameraFOV`. Ported: the overview (`mc3 <city> --car <vp> --garage`,
  the car settled on the garage floor; shot-checked in sd and atlanta), the views and the moves
  (`garage::GarageCamera`: the orbit kept as the target-to-eye heading and elevation, which interpolate as the
  game's eulers do; `--garage-view N` ends a move to view N, shot-checked Rear Bumper and Front Wheels). The garage's props: FUN_00391DC0 loads
  `<variant>_garage_props` in place of the street library when DAT_00619B00 = 5 (city.md); the tool's `world` export
  writes it as `<variant>_garage_props.glb` with the city's colour table, and `--garage` drops the street props
  (`…_props.pck#prop…`) and adds it (`garage_props`), with no race HUD (the garage is the front end's game state
  4). Shot-checked in atlanta and sd (12 / 9 garage props for
  10202 / 9627 street ones): the banners, rims, tool chests and the DUB shop's project car; the floor shows the
  library's mirrored copy through it, as the props' render states are not traced (GU-29). The light grid (the car's lights and
  the paint's reflections), the props' glows and the debris light nodes read the garage library there
  (`Game::prop_library`), and the bodies are the garage library's (`<variant>_garage_props_physics.json`, written by
  the `world` export as the street library's are; in all 36 variants it has no archetypes and no bodies, the
  garage props being class 1 / 2 parts, which make none, city.md). Not ported: the garage's front-end screens that
  drive the moves (C-01).
- **Camera control** (FUN_00337180 each frame unless the save message is up, +0x734: FUN_00336690, Start's app
  event 0x23, then FUN_00332B58 while a move is on, +0x708, and the camera's vt+0x30). The camera's angles are the
  eulers `zxy` (FUN_0023FB18) of the look-at matrix (FUN_002410D8, its z row the target-to-eye direction): +0xA8 =
  atan2(d.x, d.z) and +0xAC = −asin(−d.y) = asin(d.y), the port's heading and elevation exactly. FUN_00336690 reads
  player 0's pad: the right stick (+0x544 / +0x545 through the dead zone FUN_0058EF38(v, 0.35)), the L1 / R1
  pressure (+0x550 / +0x551, z = R1 − L1, 0 while the movie's `boxisonscreen`) and the button word. L3 (0x200)
  moves to the overview in 0.3 s (at the overview, FUN_0032D4B8 picks the menu's view). The zoom +0x938 −= 3z a
  frame within [25, 65] (15 on a bike, FUN_002C31D8) and the camera's FOV is it plus 5 % of the way to +0x930. The
  heading += x · dt · 3.5, wrapped to ±π at the overview, else within 1.1 of the view's heading +0x7B4
  (FUN_00325FF0). The elevation += y · dt · 2.5, at most 0.44, within [−π/10 (0 at views 6 / 7 or in a move),
  0.94], kept at its last value when the view's look-at y (+0x5F0, unplaced) + sin(elevation) · distance ≤ the car
  body's y + 0.12, and −0.05 once under −0.03. Idle tour (+0xA09): 15 s without input (the timer DAT_006179C8 zeroed
  by any) and the hydraulics off (car +4 → +0x18C → +0x10) start it with a 3 s move to the overview; then, with no
  move on, the timer counts twice a frame and past 3.8 moves on to the next of views 0, 2, 4, 3, 13, 10 (0x651568,
  DAT_006179CC) in 3 s; any input moves to the overview in 0.3 s with +0xA08 set, which keeps the angles during the
  move (FUN_00332B58 then lerps only the target and the distance). A move resets the zoom to +0x930
  (FUN_00326228) and FUN_00332B58 lerps the FOV from +0x934 to the live +0x938. Ported (`GarageCamera::control`,
  `App::garage_camera`; unit test `garage_camera_control_like_fun_00336690`); the menu-picked views
  (FUN_0032D4B8) are under "Menu views" below, and +0x780 stays the constructor's 5.

## Performance upgrades (`mc3::garage`)

**Levels.** A car config holds 15 level bytes +0x52..+0x60, the carcfg's `EngineState0..6`, `TransState0..1`,
`SuspensionState0..1`, `BrakeState0`, `TireState0`, `HydraulicsState0..1`. The garage addresses them as (category,
item): 0 power = exhaust, headers, intake, turbo, engine, computer, nitrous (+0x52); 1 transmission = clutch, gear
kits (+0x59); 2 chassis = suspension, sway bars (+0x5B); 3 brakes (+0x5D); 4 tires (+0x5E); 5 air suspension,
hydraulics (+0x5F). FUN_004AE568 reads one (200 past category 5); FUN_004AE470 writes one and sets config +4 bit 0x80
(the car re-applies its config). Writing a non-zero air-suspension level also sets the profile's airbag pattern
(options +0x55E, FUN_004BBD10).

**Prices** are the car's front-end pack `flash/ms_vp_<car>.pck`: ActionScript arrays `ExhaustUpgradePrice`,
`HeadersUpgradePrice`, `IntakeUpgradePrice`, `TurboUpgradePrice`, `EngineUpgradePrice`, `ComputerUpgradePrice`,
`NitrousUpgradePrice`, `ClutchUpgradePrice`, `GearKitsUpgradePrice`, `SuspensionUpgradePrice`,
`SwayBarsUpgradePrice`, `BrakesUpgradePrice`, `TiresUpgradePrice`, set by the movie's first frame, element *level*
a string `"$<n>.00"` (the 350Z: exhaust $480 / $1008, nitrous $2520 / $5292, tires $1440 / $3024 / $4320). The game
reads the length (FUN_00320940, `length`; no list → the part is `ST_Unavailable`) and an element (FUN_003209C0), and
parses it with `sscanf("$%d.00")`. The price of taking an item to a level (FUN_0032E2C0) is that element when the
list exists, the car is below the level and the money (knowledge base +0xAC0) covers it; else 0. The pack also
holds `AirbagPrice` / `HydraulicsPrice` and the names / brands / status arrays its menus show.

**The profile's car records** (options +0x845C, one 0x1BC record per vehicle-list entry (94: the region ends at +0x12920); the record of a car is vehicle · 0x1BC + 0x6E87F4
with the vehicle from FUN_004AF820): +4 the money spent on the car, then one bit set per part slot. The bits record
the parts owned: FUN_004AEE60(record, slot, bit, …) sets one and adds the price to +4 when it was clear. A slot's
set starts at FUN_004AF158's offset and holds FUN_004AF0D8's bit count (jump table 0x668CD0); slots ≥ 0x24 (count) or
≥ 0x34 (offset) and the slots below have none. The slot ids are the part slots of the config getter FUN_004AF280
(config, slot, index, flag), and a part's bit is its index in the slot's name list (FUN_004B5AB8 over DAT_00619AD0,
built by FUN_004B2BC8):

| Slot | Offset | Bits | Part (config field read by FUN_004AF280) |
|---|---|---|---|
| 1 | +0x08 | 136 | `Logos` (+0x74, s16 × 14, list +0x08) |
| 2 | +0x19 | 96 | `Logos` from the third (+0x78, list +0x10) |
| 6 | +0x25 | 2640 | `Vinyl` (+0x90, s16) |
| 0x23 | +0x16F | 45 | performance parts (below) |
| 8 | +0x175 | 200 | `RimMdlIdx` (+0x1C) |
| 0xB | +0x18E | 24 | `FrontBumperIdx` (+0x20) |
| 0xC | +0x191 | 24 | `RearBumperIdx` (+0x21) |
| 0xD | +0x194 | 24 | `SideSkirtIdx` (+0x22) |
| 0xE | +0x197 | 24 | `HoodIdx` (+0x25) |
| 0x10 | +0x19A | 24 | `BlowerIdx` (+0x27) |
| 0x11 | +0x19D | 24 | `SpoilerIdx` (+0x24) |
| 0x13 | +0x1A0 | 24 | `TaillightGeomIdx` (+0x2C) |
| 0x15 | +0x1A3 | 8 | `BodyIdx` (+0x23) |
| 0x1B | +0x1A4 | 8 | `WheelieBarIdx` (+0x28) |
| 0x1C | +0x1A5 | 8 | `OneShotKitIdx` (+0x29) |
| 0x1D | +0x1A6 | 8 | `BrushGuardIdx` (+0x2A) |
| 0xA | +0x1A7 | 80 | exhaust (`ExhaustRear` +0x2F, or `ExhaustSide` +0x31 when `UseSideExhaust`) |
| 0x1E | +0x1B1 | 24 | `FrontGrillIdx` (+0x2B) |
| 7 | +0x1B4 | 16 | tyres (`TireMdlIdx` +0x1D, `BikeTireMdlIdx` +0x1E) |
| 0 | +0x1B6 | 32 | single parts with no list (below) |

+0x1BA..+0x1BB is padding; +0 is not written by the conversion or the setters traced. The visual-part menus
(FUN_00327D08, menu id garage +0x46C = slot) set the shown part's bit in its slot; parts the getter has no list for
set a set-0 bit instead: menu 0xF (`CarbonFiberHood`) bit 0xE, 0x17 (the plate letters) 0x11, 0x22 (neon, index ≥ 2)
0x12, 0x24 0x13, 0x25 0x14, 3 (`CustomWindowFont`) 0x17, 0x31 / 0x32 and the rest 0x15; menu 5 (`PaintPreset`) sets
none. A hood (menu 0xE) with a blower (index b > 0) takes bit hood-count + (b − 2) mod (blower-count / 3), the
counts being the lists' u16 at DAT_00619AD0 +0x84 / +0x94. The garage update (FUN_003375C0) also sets set-0 bits
0x15 and 0x16 in its screen-state 0x6E branch (its +0x480 ≥ 1, +0x4B0 = 0). Records saved before the 0x1BC layout (0x124 bytes at options +0x6AF8) are
converted by FUN_004AEC58: +4 and +8..+0x18 copy; slot 2 starts empty; the vinyl set takes the old 1420 bits; the
old +0xD7..+0x11D copy field by field to +0x16F..+0x1B9.

The performance parts bought are bit set 0x23, bit = base + 3 · item + level with bases 0, 0x15, 0x1B, 0x21, 0x24,
0x28 by category (FUN_00327950).

**Purchase** (FUN_0032D920(category, item, level, price, preview)): the level is written; a part whose bit is clear
costs its price; unless previewing, a new part marks the config's part-change word +0xD8 (FUN_00327B28: in the
performance menu, garage +0x780 = 3, power item i → 0x200000 << i, clutch 0x20000000, gear kits 0x40000000,
suspension 0x10000000, sway bars 0x80000000, brakes 0x4000, tires 0x2000, air suspension 0x10000, hydraulics
0x20000; other menus by +0x46C), sets its bit, adds the price to the record's +4 and marks the profile changed
(DAT_006F2CBC).

**Auto Upgrade** (FUN_0032E710(preview, message), the Flash flag `autoupgrade`): the car's group (vehicle record +4,
`vehicle.lst` `Group` A–D) gives the highest level: 3 / 2 / 1 as `PERF (group, level)` is unlocked (FUN_004D46D0,
type 9, id (group << 16) + level; a group outside A–D 0; the unlock cheat DAT_00619B22 3). Then categories 5, 0, 2,
4, 3, 1 each buy one part (FUN_0032E510: category 5 is the nitrous, power item 6; category 0 its items 0..5; for
each item tires try level 3 when the maximum is 3, anything tries level 2 when the maximum is above 1, then level 1;
the first price found is bought), repeated until a whole round buys nothing. A preview counts and prices it
(`AutoUpgradeVerify`: "%s %d %s $%d.00?" with `partsFor`; `NoAutoUpgradeAvailable` when none) and restores the
money and the config (+4 = 0x81). A real run shows `AutoUpgradeDone` "%s $%d.00" with the cost and `Fortune`, and
for a car (model +0x3814 ≠ 2) sets the brake model slot 9 by the brake level: `brake_plain`, `brake_drilled`,
`brake_slotdrill` (the menu's own level change does the same, FUN_00330A70 / FUN_00331EC8).

**Single parts, visual parts and paint** are sold by the shop movies themselves (`ds_` / `ms_` / `ps_` /
`vs_vp_<car>.pck`): their ActionScript charges the price, lowers its `Fortune` text and sets `updateMoney` = 1. The
garage update (FUN_003375C0) then reads `Fortune` with `sscanf("$%d")` (0 when missing), adds the drop to the car
record's spent money (FUN_00337328: old money − new) and takes the new money, clears the movie's `updatemoney` and
shows `Fortune` on the HUD movie (`garage::update_money`). The menu browses levels through FUN_004AE470
(FUN_00330A70); when the movie sets `gotoinstallation` (or `ColorpickerPurchased`) the part is recorded
(FUN_00327D08): in the performance menu its change bit and its bit at base + 3 · item + the car's current level,
category 5 using the item for the level (`Shop::installed`); the other menus set visual-part bits in sets 0 / 1 by
the part's kind (C-03).

**Garage slots and dealership** (`garage::Garage`): the car slots are options +0x568 (30 × 0x104, count
DAT_006E08FC, current DAT_006E08FD), each a car config known by its vehicle name (+0xDF, which also picks the car
record) and its profile name (+0xF5, 12 characters, FUN_004AF750); several slots may hold the same car. The
showroom's purchase is the garage's `readytoduplicate` action (FUN_00333D28, garage mode 5) after the movie charged
the price (`updateMoney`): the shown config is saved to its slot (FUN_004ADD90), copied to a new last slot
(+0xDE = 1) named from the movie's `selected1..12` letters (FUN_00334D00) and rated (+0xDC, FUN_0032F578:
(6 · `EngineHP` + `AngDamp` + `ShiftTime` + 33 · tire level + 50 · gear-kit level + `BrakeCoef`) / 11 from the
`vehMods` stats, `garage::rating`), and becomes current. `readytorename` renames the listed slot and the shown car;
`DeleteProfile` removes a slot (FUN_004BB6A0: later slots move down, the last is named `blank`, current 0).
Selling (`readytosell`) clears the record (FUN_004AEF78: +8..+0x1BA), pays `(int)((float)spent · 0.8f)`, zeroes
spent, removes every slot of that car from the last down and selects slot 0. Race rewards of type 1 (FUN_003DD9B8)
grant a car through FUN_0032EDE8 → FUN_0032EE98: `<name>.carcfg` on a default config; a car already owned or a
full garage (30) pays the reward's value instead, else the next slot takes it and the record's spent money becomes
the value. The car classes are `vehicle.lst`'s `Class` (`hud::vehicle_classes`, the name table 0x619A40).

## Body parts (F-18, traced 2026-12-13)

A car package holds every aftermarket part as its own node in the car model (`vroot_bmpf_bone_bumf11_…`,
`vroot_hood_hd7_…`, `vroot_ss_bone_ss3_…`, `vroot_tail_lights_tl10_…`, plus the stock `*_stk_<car>` ones); no exe
string names a part, so the choice is by index, not by name.

- **Selection.** The car object keeps the selected index per slot from the `.carcfg` part record (FUN_002C6678
  0x2C6A08..): +0x20 `FrontBumperIdx` → +0x1184, +0x21 `RearBumperIdx` → +0x118C, +0x22 `SideSkirtIdx` → +0x1194,
  +0x23 `BodyIdx` → +0x11E0, +0x24 `SpoilerIdx` → +0x11F0, +0x25 `HoodIdx` → +0x11F8, +0x26 `CarbonFiberHood` → byte
  +0x11FC, +0x27 `BlowerIdx` − 1 → +0x1200, +0x28 `WheelieBarIdx` → +0x11A8, +0x29 `OneShotKitIdx` → +0x11A4, +0x2A
  `BrushGuardIdx` → +0x119C, +0x2B `FrontGrillIdx` → +0x11A0, +0x2C `TaillightGeomIdx` → +0x12BC, +0x2E
  `TaillightMaterialIdx` → +0x1210, +0x2F `ExhaustRear` → +0x11E4, +0x30 `UseSideExhaust` → byte +0x11EC, +0x31
  `ExhaustSide` → +0x11E8.
- **Per-slot node tables.** They are file data: the render object is the vehicle model object (pack root +0x08 of
  `vp_<car>.pck`), which holds, per slot, 24 model node indices, one per part index: +0x2AFC front bumpers (count +0x3174), +0x2B5C rear bumpers (+0x3178), +0x2BBC
  (+0x317C), +0x2C1C (+0x3180), +0x2C7C (+0x3184), +0x2CDC (+0x3188), +0x2DD4 (+0x318C), +0x2E34 taillights (+0x3190),
  +0x2E94, +0x2F54 (+0x3198), +0x2FB4 (+0x31A0), +0x2FD4 (+0x31A4), +0x3034 (+0x31A8), +0x3094 (+0x31AC), +0x30F4
  (+0x31B0). Entry −1 or 0: no part at that index. FUN_00302CC0 registers each list's node names (node record 0x44
  bytes, name at +0xC, model +0xDC → +8) with the garage catalogue DAT_00619AD0 (FUN_004B60C8.. one per slot type),
  plus the fixed names `normal_hood`, `carbon_hood`, `mscp_stk`, `normal_taillights`, `carbon_taillights`,
  `chrome_taillights`.
- **The draw mask.** FUN_00302478(render object, out, car) lists every node of the model (count model +0x328)
  except the unselected parts: for part index i (0..23) and each slot, the slot's node at i is hidden unless i is
  the car's selected index for that slot. The car draws only the listed nodes. Its slot order and car fields:
  +0x2AFC front bumper (+0x1184), +0x2B5C rear bumper (+0x118C), +0x2BBC side skirt (+0x1194), +0x2C7C hood
  (+0x11F8), +0x2C1C spoiler (+0x11F0), +0x2CDC blower (+0x1200), +0x2E34 taillights (+0x12BC), +0x2FD4 brush guard
  (+0x119C), +0x3034 front grill (+0x11A0), +0x30F4 wheelie bar (+0x11A8), +0x2F54 side exhaust (+0x11E8), and
  +0x2E94 two entries per rear bumper (its exhaust tags `bumr<n>_ext0/1`, no meshes). Index 0 is the stock part
  (`*_stk_<car>`). The 350Z: 21 front / rear bumpers, skirts and spoilers, 11 hoods and taillights.
- **Ported (2026-12-13).** `CarDefinition.ReadParts` reads the tables; the exporter writes every part mesh, tagged with
  the key and index of each table node on its bone's parent chain (`extras.mc3.parts`: a part nested in another, e.g. a grill under the stock hood, carries
  both); the engine hides a part unless the car's `.carcfg` selects every tag (`Car::select_parts`), for the player,
  the opponents and the split-screen players. Checked with the 350Z's `vp_350z_04_1` / `_7` configs (lip and
  full-carbon spoilers, rear bumpers, taillights). The rig materials whose blend writes Cs whatever the alpha
  (`black_matte`, `carbon_fiber`: `ps2blend 0 0 As Cs 0`, alphafunc always) now draw opaque
  (`extras.mc3.opaque`), which the carbon wing needed.
- **Blowers and pop-up headlights (ported 2026-12-13).** The blower table +0x2CDC (the `mscp_*` kit roots: on the
  Bel Air 0 `mscp_stk`, 1..5 the five kits at `lv0`, 6..10 at `lv1`, 11..15 at `lv2`, each its own index) is indexed
  by car +0x1200 = `BlowerIdx` − 1, so BlowerIdx 0 shows none; +0x2D3C holds each kit's `valve` node at the same
  index (nested, so it hides with its kit). The export tags the blower files (`vroot_blowers_…_mscp_<kit>_…`) like
  the other parts. The pop-up headlight bones, table +0x2DD4 (4 entries: `hl_rotate`, `hlbone_0/1`, …), are always
  set in the selected set by FUN_002F94C8, which also hands each to the car's animator (FUN_00308230 kind 0xC): the
  export draws their meshes untagged at the rest pose (GU-109; before, they were dropped as unmatched). Checked: the
  Bel Air's `_7` (blower scoop through the hood) and the Charger 69 (closed headlight doors).
- **Camera volumes (traced 2026-12-13, R-27).** Model +0x3888 points at { +4 count, +8 records }; a record (0x10
  bytes, FUN_00307E80 makes the car's per-record state at render object +0x74, 8 bytes each: +0 flags, +4 the bound node,
  −1 none) has +4 a plane count, +8 the planes (32 bytes apart: normal xyz, d) and +0xC a kind. FUN_002F94C8 binds the
  selected node of six slots by kind (FUN_00308230): front bumper 14, rear bumper 15, side skirt 16, hood 17,
  taillights 13, the pop-up headlight bones 12. Each car update (FUN_002FC880 0x2FD22C) moves view 0's camera
  position (camera record +0x1F4, FUN_0039D678) into car space and FUN_00308030 sets flag byte 0 when it is outside
  any plane (n · p − d < 0, FUN_00308358). The draw (FUN_002FD818 0x2FE5A0..0x2FE65C) clears, for this draw only, the
  bit of every bound node whose flag is clear (in the selected set +0x24 if it is there, else +0x1C) and restores it
  after. Kinds in the 94 cars: 18 / 19 / 20 / 21 in 79, 17 in 72, 14 in 55, 15 in 53, 13 in 41, 0 in 39, 16 in 32,
  12 in 17. A point is inside when n · p ≥ d for every plane (8 floats per plane: normal, d, two zeros, two pad
  words). On the 350Z the hood (17) and front bumper (14) volumes cover the low front of the car (y below ≈ 0.9,
  inside the sides), where a bumper camera sits. The export writes them as `extras.mc3.cameraVolumes` ([kind, n.x,
  n.y, n.z, d, …]) with `popupBound` (the last +0x2DD4 entry not −1, which stays bound to kind 12), and the engine
  hides the six bound slots' parts while the eye is inside (`Car::hide_inside`, R-27). Kinds 18..21 gate the
  wheels `whl_l0`, `whl_l1`, `whl_r0`, `whl_r1` (model +0x3824 / +0x3828 / +0x3844 / +0x3848, FUN_00304278's
  arguments 7..10); the export writes their bone positions as `volumeWheels`.
- **Mudflaps and louvers** are not slots of their own: their meshes sit under the one-shot kits and front grills
  (tagged `OneShotKitIdx` / `FrontGrillIdx`); `MudFlaps` / `Louvers` in the exe are garage menu names.
- **Files without a table node in their name (GU-110, 2026-12-13).** Each mesh sits in a LOD descriptor on a bone
  (a model node); a file whose name holds no table node takes the table nodes on its mesh's bone chain
  (`CarDefinition.MeshLodBones`, with the descriptor's LOD level): the 300C's `lonsht1_dub_300c` / `_m` are body
  variant 1's (`body_chpd_300c`), the Ducati Smart's `ext_h` / `ext_m` and the Lux's `exhaust_h` / `exhaust_m` the side
  exhaust's index 0. Every car's files now have an owner. The garage changing parts at runtime is C-05.

- **Body variants (`BodyIdx`, ported 2026-12-13).** The body table is model +0x2FB4 (8 entries; the chopped-top
  `vroot_body_*` lodgroups, none on the 350Z). The parts draw FUN_00304278 draws the lodgroup twice per pass with
  two car node bitsets (set = drawn), which FUN_002F94C8 fills: car +0x1C (passed as param 13) holds every node but
  the part nodes of all slots, body included; car +0x24 (param 14) holds the selected part of each slot, the body's
  being table[car +0x11E0 = `BodyIdx`]. At LOD levels 0 and 1 the selected body's bit is cleared for the second
  draw and the node drawn alone (FUN_003B1DF0), then set back. So a body variant masks like any part: ported as the
  `BodyIdx` slot (`CarDefinition.PartSlots`). Its LOD levels are separate files (GU-108). Checked: the Bel Air's
  `vp_belair_57_11` (a chopped top) against its stock config.

- **One-shot kits and the side exhaust (ported 2026-12-13).** FUN_002F94C8 masks two more slots the same way: the
  one-shot kits, table +0x3094 by car +0x11A4 (`OneShotKitIdx`), and the side exhaust (+0x2F54 by car +0x11E8,
  `ExhaustSide`) only when car +0x11EC (`UseSideExhaust`) is set, else every side exhaust is hidden
  (`Car::select_parts`).

## Switch shaders (the carbon hood and taillight casing; ported 2026-12-13)

`CarbonFiberHood` and `TaillightMaterialIdx` pick a material, not a mesh (the catalogue names `normal_hood` /
`carbon_hood` and `normal_taillights` / `carbon_taillights` / `chrome_taillights`, FUN_00302CC0). The car pack's
shader table holds a switch shader for each: class 0x22 (FUN_003B6158: sub-shaders `carpaint`, `carbon_fiber` with
`fx_carbon_fiber`; variable `HoodShaderIdx`) and class 0x23 (FUN_003B6318: `carpaint_novinyl`, `carbon_fiber`,
`chrome`; `TaillightCasingShaderIdx`). A switch keeps its sub-shaders at +0x30 (count +0x38) and the car variable
index at +0x3C; its draw (FUN_003B62E0 / FUN_003B64F0 → FUN_003B6120) runs sub-shader [variables[+0x3C]]. The car
update FUN_002FC880 writes the variables through the model object's parameter indices (pack root +0x08 → +0x72 the
hood's, FUN_002F7BA0: `CarbonFiberHood` == 1; +0x74 the casing's, FUN_002F7BC8: car +0x1210 = `TaillightMaterialIdx`;
the 350Z's are 31 and 40, the switches' +0x3C). Port: `CarDefinition.ShaderTableObjects` resolves a switch entry to
sub-shader 0 and appends the others after the table (the export had found sub-shader 0 by scanning past the switch);
the exporter splits each car-pack mesh's switch materials into one copy per sub-shader, tagged like a body part
(`CarbonFiberHood` 0 / 1, `TaillightMaterialIdx` 0..2), so `Car::select_parts` picks them. Checked: the 350Z's
`vp_350z_04_7` (carbon hood) in the garage view and `_3` (chrome casings).

## Not customisation

`tune/audio/city/<city>.colors` (`ColorTable { NumColors n RGB r g b … }`) sits with `.walladata` /
`.citywallatune` in the audio folder: an audio colour table, tracked with the audio items.

## Paint values (`resources/vehicle/decal.pck`, `decal_g.pck`)

Each paint name of `paintjoblist.txt` (plus per-car defaults such as `ciendefault`) is a packed **`mcCarPaintJob`**
tune in `decal.pck`. There are 76 objects, tag 0x007A2CE8, 0x48 bytes each. FUN_002CBE30 registers the fields
(FUN_002CBCE0 copies them):

| Offset | Field | Type |
|---|---|---|
| +0x04 | name pointer | |
| +0x14 | second array, 8 × 0x10 (copied, not registered) | |
| +0x18 | `m_numGradients` (2 in the shipped paints) | int |
| +0x1C | pointer to 8 × { `m_startPos%d` int +0, `m_color%d` vec3 +4 } (stride 0x10) | |
| +0x20 | `m_paintType` | int |
| +0x24 | `m_metallicPaintHilightScale` (1.25 / 0.837 / 1.4) | f32 |
| +0x28 | `m_gradientHighlightSize` (8) | int |
| +0x2C | `m_paintColor1`: yellowgloss (0.355, 0.316, 0.059), bluegloss (0.039, 0.059, 0.226) | vec3 |
| +0x38 | `m_mShift` | vec3 |
| +0x44 / +0x45 | `m_additiveHilight` / `m_additivePaint` | byte |

How the paint is drawn:

- FUN_002CD0E0 creates a 256 × 256 32-bit texture called `paint` (texture library vt+0x14) and registers it under
  the shader input name `__metalflake__` (FUN_002B66A0). It also looks up `none`.
- FUN_002CE830 renders the paint job into that texture. It uses an orthographic −1..1 view
  (FUN_00530F30 / FUN_00531418) with the view matrix negated, and binds the paint target (vt+0x70 / +0x74).
  - It clears through the `none` texture and draws the paint-type textures from the table DAT_006BE8F0 / 0x6BE8F4
    indexed by `m_paintType`.
  - FUN_002CE570 then draws the gradients and highlight.
  - FUN_002F4550 copies a screen rectangle into the target in another path.
- The car's `carpaint` shader (PS2 microcode `carpaint_3pass_dc`: texgen reflect, modulate2x) samples that
  texture as an environment map. So a paint is a rendered reflection ramp, not a flat colour.

**Paint-type table** (0x6BE8E0, 6 × 0x20 bytes, filled by the mcCarPaintJob constructor FUN_002CBA38). It is
indexed by `m_paintType`. Rows +0x10 / +0x14 are copied to the paint renderer (+8 / +0xC), and +0x18 is the inset of
the centred sprite FUN_002CE570 draws (256 / 2 − 2 × inset … 256 − that):

| Type | +0x00..+0x0C | +0x10 | +0x14 | +0x18 inset |
|---|---|---|---|---|
| 0 | 0.44, 0.55, 2, 1.35 | 2.75 | 1 | 96 |
| 1 | 0.44, 0.55, 2, 1.35 | 1.38 | 1 | 26 |
| 2 | 0.44, 0.55, 2, 1.35 | 2 | 1 | 96 |
| 3 | 0.44, 0.55, 2, 1.35 | 1.38 | 1 | 26 |
| 4 | 0.44, 0, 0.024, 1 | 2 | 0.5 | 52 |
| 5 | 0.44, 0.15, 0.725, 1 | 2 | 0.2 | 0 |

Rows +0x00..+0x0C are the carpaint shader's parameters (traced 2026-12-21, GU-126): each frame the car update
FUN_002FC880 (0x2FCA74..0x2FCA94) passes row 0x6BE8E0 + 0x20 · `m_paintType` (car config +0x124C) to FUN_002F78C8,
which writes (row[0], row[1] · 0.5, row[2] · 0.5, row[3] · 0.5) as (CarPaintEnvScale, FresnelMin, FresnelMax,
FresnelScale) into the car's parameter array over the pack's registry defaults (vu1.md "`carpaint_3pass_dc`"). The
values above were read from the gu128_onoff save's EE memory; its Jetta (type 1) uploads mem 53 = (0.44, 0.275, 1,
0.675). Port: `paint::CARPAINT_ROWS`, `paint::carpaint_params`.

The six groups of `paintjoblist.txt`, in file order, are Gloss, Metallic, ColorShift, Pearlescent, Matte and Enamel.
Whether that order is `m_paintType` is not confirmed.

**FUN_002CE570** draws into the paint texture:

1. The renderer's current texture as a centred sprite (FUN_0052AFB0). Its blend comes from `m_additiveHilight`
   (ALPHA preset 2, additive, when set; else 0, normal).
2. With the blend from `m_additivePaint`, and when its last argument is set, the nearest city lights:
   - FUN_00258B90 finds up to 10 lights around the camera / car point;
   - FUN_002CDE70 draws each one with colour (1, 1, 1) through the camera matrix (FUN_00242A60);
   - then FUN_002CD848 draws each of the caller's extra light records (0x18 bytes each).

**Where the colours come from.**
- The car-draw function FUN_002FD818 calls FUN_002CD310(renderer = obj+0x300, texture = obj+0x2A4, paint job =
  car config +0x122C). It then sets renderer +0x14 = obj+0x2A8 and calls FUN_002CE830.
- FUN_002CD310 = FUN_002CD530(renderer, texture, FUN_002CC2A0(paint job, &count), count):
  - FUN_002CC2A0 builds the gradient stops in the job's +0x14 array (count at +0x10), switching on `m_paintType`:

    | Type | Gradient |
    |---|---|
    | 0, 5 | FUN_002CC210(`m_paintColor1`): a solid colour |
    | 1 | FUN_002CC018(`m_metallicPaintHilightScale`, `m_paintColor1`, `m_mShift`, `m_gradientHighlightSize`) |
    | 2 | the tune's own stops (`m_numGradients` × {`m_startPos`, `m_color`}) copied |
    | 3 | FUN_002CC160(`m_paintColor1`, `m_mShift`, size) |
    | 4 | FUN_002CC018(scale, colour, `m_mShift`, 0) |

  - FUN_002CD530 rewrites the texture's 256-entry palette (CLUT at texture +0x3C / +0x80 / +0x86). For each index
    i, FUN_002CD2C0 finds the stop k with start_k ≤ i, and t = (i / 255 − start_k / 256) / ((start_{k+1} −
    start_k) / 256). The colour is lerp(colour_k, colour_{k+1}, t), each channel clamped to [0, 1] and × 255. The
    alpha is (1 − i / 255) · 128.
  - Indices without a stop get 0x80FFFF00. When the texture's +0x84 flag is set, the index takes the CSM1
    swizzle (bits 3 and 4 swapped).

**Gradient builders.** FUN_002CC2A0 first zeroes the job's +0x28, so stop 0 sits at index 0. Every builder makes
two stops: stop 0 at index 0, and stop 1 at index 255 with colour `m_paintColor1`. Stop 0's colour is:

- types 0 / 5 (FUN_002CC210): 0.85 × `m_paintColor1`;
- types 1 / 4 (FUN_002CC018): normalise(`m_paintColor1`) × `m_metallicPaintHilightScale`, each channel capped
  at 1;
- type 3 (FUN_002CC160): `m_mShift`, each channel capped at 1;
- type 2: the tune's own stops.

FUN_002CD2C0 returns the first stop k with start_k ≤ i ≤ start_{k+1}.

**Base image** (FUN_002F6E80 region of the car-draw setup; obj+0x2A4 = obj+0x2A8):
- A 64 × 64 8-bit indexed image (FUN_00523138(64, 64, 5, 0)), with its CLUT first filled with 0xFF bytes.
- FUN_002CD360 writes each pixel as index = 255 · clamp(√((|w/2 − x| / (w/2))² + (|h/2 − y| / (h/2))²), 0, 1):
  a radial ramp, 0 at the centre and 255 at the edge (and beyond, in the corners).
- With the palette above, the sprite is stop 0's colour, opaque (alpha 128), at the centre, and fades to
  `m_paintColor1` at alpha 0 at the rim.
- FUN_002CE570 draws it centred in the 256² paint target. First the target is cleared by drawing the `none`
  texture over it (ALPHA preset 0xE).
- `carpaint_3pass_dc` samples the target as a reflection (sphere) map with modulate2x.

**Paint types in the data.** `m_paintType` per job: 0 × 16 (the Gloss group), 1 × 22 (Metallic, plus `orangegloss`),
2 × 7 (ColorShift), 3 × 8 (Pearlescent, plus `whitegloss`), 4 × 12 (Matte), 5 × 11 (Enamel). Every job has
`m_additivePaint` 1, and `m_additiveHilight` 0 except the pearls `redgreenpearl` and `tealorangeprl` (1).

The sprite rectangle is (x0, y0, x1, y1) = (128 − 2·inset, same, 256 − x0, same): centred, inset 96 → −64..320,
26 → 76..180, 52 → 24..232.

**Open questions:**
- Enamel (type 5, inset 0) gets an empty rectangle, so its colour must come from the clear or from the material.
- The clear draws the `none` texture over the target with ALPHA preset 0xE. `none` is a real name in the texture
  manager:
  - its lookup (FUN_003B5C50) special-cases only `__static_envmap__`, `__rider_skin_specular__`, `__metalflake__`,
    `__decal__`, `__logo__` and `__licenseplate__`;
  - everything else goes to FUN_002B9B88 → FUN_002B7038, which skips loading an image for `none` and
    `nonresident`.
  - So the clear draws with an image-less texture, and its result depends on how the GS binding treats that
    (vt+0x2C), which is not traced.
- How `carpaint_3pass_dc` combines the map with the lit vertex colour (modulate2x) is inside the VU1 microcode.

These block a faithful port.

**The target's set-up in FUN_002CE830 (traced 2026-12-02).** The immediate-mode blend FUN_0052ECB8(preset, fix)
maps presets to GS ALPHA values: 0 0x44 (Cs − Cd)·As + Cd, 1 0x01, 2 0x48 Cs·As + Cd (additive), 3 0x88, 4 0x02,
5 0x89, 6 0x8A, 7 0x80_00000068, 8 / 0x10 fix<<32 | 0x68, 9 0x54, 0xA 0x11, 0xB 0x58, 0xC 0x09, 0xD 0x80_00000062,
**0xE 0x80_000000A8 = Cs · FIX/128 with FIX 0x80 (overwrite)**, 0xF fix<<32 | 0x64, 0x11 0x08, 0x12 0x52, 0x13 0x81.
(The shader state 3 "blend set" is a different, 7-entry table in FUN_002AD1D8: 0 0x44, 1 0x80_00000068,
2 0x80_00000062, 3 0x81, 4 0x58, 5 0x80_000000A8, 6 0x54; with bit 0x10000 the value is the raw ALPHA low byte plus
FIX from bits 8..15.) The frame-buffer mask FUN_0052EF40(rgb, alpha) sets FBMSK 0xFFFFFF unless `rgb`, | 0xFF000000
unless `alpha`. The sequence:
1. the paint camera (orthographic −1..1, view negated) and the paint target bound (renderer vt+0x70);
2. preset 0xE (overwrite), the `none` texture bound, FBMSK(0, 1): **alpha only**, then a full-target sprite
   FUN_0052AFB0(0, 0, w, h, …) with colour 0x80000000 (RGB 0, alpha 0x80; the sprite halves RGB unless its last
   flag is set) — so the "clear" sets the target's alpha to 0x80 and leaves its RGB as it was;
3. FBMSK(1, 0): RGB written, alpha kept; when the renderer's byte +1 is set, the renderer's texture (+0x14, the base
   ramp image) is drawn over the whole target with the same sprite call (still preset 0xE);
4. preset 2 (additive), then FUN_002CE570 (the centred base sprite and the lights, above).
The paint renderer (car obj +0x300, built by FUN_002CD000 from the car setup at 0x2F6644) has byte +0 = 1 (the
city lights are drawn) and byte +1 = 1 (step 3 runs); nothing else writes them, so every car paint does both. The
sprite routine FUN_0052AFB0 sends PRIM sprite with UV and two XYZF2 and sets PRMODE (FUN_0052F2E0: TME from
DAT_00715C95, FST from its own flag); its vertex colour is RGB 0, alpha 0x80. Still open: the texture function (TEX0
TFX) the texture bind (vt+0x2C) uses for the base image in step 3: with modulate the target RGB would be black before
step 4 (and enamel, whose step-4 sprite is empty, black); with decal it is the ramp stretched over the target. Leads checked: the texture class (vtable 0x627280, from FUN_002B7038)
has vt+0x2C = 0x2B8718, which only handles residency (streaming state, the 12-byte entries at +0x3C), not TEX0; the
immediate-mode register writer FUN_0052F238 is never called with TEX0_1 (6) or TEX0_2 (7), so TEX0 comes from the
texture upload path, not traced.

**Resolved (2026-12-02): the texture function and the sprite colours.**
- Every texture of the class 0x627280 (both the `none` texture and the paint's base image: the library's
  vt+0x10 FUN_002B9C90 → FUN_002B73A8 → FUN_002B7448) has its per-level TEX0 built in FUN_002B7448 as
  TBW << 14 | PSM << 20 | TW << 26 | TH << 30 | 0x2000_0004_0000_0000: **TCC = 1 (RGBA), TFX = 0 (MODULATE)**,
  CLD = 1. So a textured sprite is texture × vertex colour / 128 (alpha likewise).
- Step 3's sprite (0x2CEBE8) passes colour 0x80FFFFFF (halved to RGB 0x7F, alpha 0x80) and **all four UV
  arguments 0** (t0..t3), so it fills the target with texel (0, 0) of the base ramp: the corner, index 255, i.e.
  `m_paintColor1` (× 127/128). Step 2 had set the target alpha to 0x80; step 3 writes RGB only.
- FUN_002CE570's centred sprite (0x2CE6E8) uses UVs 0..(width, height) of the bound base image and the colour
  grey = renderer +0x20 × 255 (halved to 0x7F) with alpha ((renderer +0x1C × 255) + 1) >> 1; the renderer
  constructor FUN_002CD000 sets +0x1C = 0.5 and +0x20 = 1.0 and nothing else writes them, so the vertex colour is
  (0x7F, 0x7F, 0x7F, 0x40). With MODULATE the sprite is the ramp colour at alpha ramp_alpha × 0.5 (stop 0's colour
  at 0.5 in the centre, fading to 0 at the rim), drawn with `m_additiveHilight`'s preset (0, normal blend (Cs − Cd)·As + Cd,
  for all but two pearls, which add Cs·As + Cd).
- The map's alpha (checked 2026-12-21, GU-126): step 2's 0x80 at every pixel. FUN_0052EF40(1, 0) at 0x2CEBAC stays in
  force through step 3, FUN_002CE570's centred sprite and the lights (FUN_002CDE70 / FUN_002CD848 set no FBMSK; the
  only FUN_0052EF40 calls in 0x2C0000..0x2D0000 are 0x2CE904 (1, 0), 0x2CEB6C (0, 1) and 0x2CEBAC (1, 0)), so no
  sprite writes alpha, and carpaint's pass 1 samples As = 0x80 (`paint::paint_map` keeps it).
- So the paint map before the lights is: `m_paintColor1` everywhere, with the centred sprite blending in up to 50 %
  of the gradient's stop-0 colour (the highlight) towards the middle. Enamel (inset 0, an empty sprite) is the flat
  `m_paintColor1`. Then, with `m_additivePaint` (1 for every job: additive), the nearby city lights are added.

**Runtime path (observed 2026-12-21, PCSX2).** The vehicle update FUN_002DA1C0 copies each car's body matrix to its
render object +0xA0..+0xCC and calls FUN_002FBF40, which applies the configuration (FUN_002C6678) to render object
+0x304, the object that holds the paint fields below. In a San Diego race the player's object read PaintType 1,
PaintPreset 17, `m_paintColor1` (0.05, 0.0078, 0.0078), as the stock `vp_jetta_03.carcfg` gives.

**Selection (0x2C6BF0..0x2C6D90, FUN_002C8C90; ported in `mc3_assets::paint`).** The car embeds its job at
+0x122C. `PaintType` (cfg +0x3B) → car +0x1218 and the job's `m_paintType`; `PaintPreset` (+0x3C, signed) → car
+0x121C. A preset ≥ 0 copies job `groups[type][preset]` (FUN_002CBCE0; both clamped, type 0..6, preset to the
group's count − 1) from the six arrays at decal.pck root +0x48..+0x5C (counts at root +0x60..+0x74: 16, 22, 7, 7,
12, 12; FUN_002CC4A0 / FUN_002CBA10). Preset −1 (255) keeps the constructor's job (FUN_002CBA38: colour (0.3, 0, 0),
highlight scale 1.25, size 8, three stops, `m_additivePaint` 1) and sets `m_paintColor1` = colour wheel
(`PaintColorX0`, `Y0`, value −1); type 2: `NumGradients` stops, stop k = (`ColorShift<k>`, wheel(`X<k>`, `Y<k>`,
−1)); type 3: `m_mShift` = wheel(`X1`, `Y1`, −1); type 1: `m_metallicPaintHilightScale` = `PaintColorA0` / 80.
The paint target size DAT_00616224 / 28 is 256 × 256 (FUN_002CD0E0); the base image's TEX1 has MMAG = 1 (bilinear).

**The reflected lights (FUN_002CDE70, traced 2026-12-02).** FUN_002CE570 asks the light grid for up to 10 lights
around the car (FUN_00258B90(manager, renderer +4 → the car matrix's translation, list, 10, 0): no final sort) and,
for each, with P the car, L the light, C the camera (FUN_00242A60's 3 × 4 copy, translation +0x24):
h = normalize(normalize(L − P) + normalize(C − P)); the frame of FUN_002410D8(P − C) (z = −normalize(P − C),
x = normalize(z.z, 0, −z.x) (or (−z.y, 0, 0) when z is vertical), y = z × x) gives h' = normalize(h·x, h·y, h·z);
the quad's centre is (−h'.x·(1 − |h·x|)·2, h'.y·(1 − |h·z|)·2), half size renderer +8 × 0.3; colour (0x7F, 0x7F,
0x7F) with alpha (((renderer +0xC × (1 − clamp(|P − L| / 25, 0, 1))) · 255) + 1) >> 1; UVs (1, 1), (0, 1), (0, 0),
(1, 0) over the corners (−,−), (+,−), (+,+), (−,+) of the still-bound base ramp image. Renderer +8 / +0xC are the
paint-type table's +0x10 / +0x14 (2.75 / 1, 1.375 / 1, 2 / 1, 1.375 / 1, 2 / 0.5, 2 / 0.2). The blend is
`m_additivePaint`'s (additive for every job). Ported as `mc3_assets::paint::{light_spot, add_lights}`, redrawn each
frame. The paint camera: viewport FUN_00530F30 (y scale −h/2), projection FUN_00531418(−1, 1, −1, 1) with its x and
y rows negated (0x2CE970), so pixel x = (1 − X) / 2 · 256, y = (1 + Y) / 2 · 256 (GU-41).

So the paint is a reflection map of a base sprite plus reflected city lights, redrawn as the car moves. How the
renderer's texture (+0x14) gets the paint colours and gradients (`m_color%d` / `m_startPos%d`) is the next step
(R-11, GU-12).

## Opponent configs (FUN_003D6E88 → FUN_003D7760) and presets

- **Default first:** the `.rac` opponent parser FUN_003D6E88 gives each `Opponent` a default carcfg (0x3D701C:
  FUN_004ADBC0, TypeName from `CarType` through FUN_004AF7B0). `ModValue` sets its upgrade blend +0xDD
  (FUN_004ADD20).
- **Then the file:** unless the race type (+0x10) is 1 find_hook, 2 hookman_cruise or 3 follow, it calls
  FUN_003D7760. For each racer (0x90 bytes at race +0x2C) that function loads a carcfg onto the object with
  FUN_004AFE60(cfg, name), which reads `tune/vehicle/customdata/<name>.carcfg` (FUN_004AFEC0) and is non-zero when
  the file loads. The name is chosen in this order:
  1. When the session's racer setup has a name (DAT_00619B10 +0x274 + i·0x2C: flag +0x278, name +0x279, FUN_004BE900
     / FUN_004BE8D0), that name (for a competitor, +9).
  2. Otherwise `"%s/%02d_%s"`: the race's tune name after its last `\`, the racer's number from 1, and the
     TypeName.
  3. Otherwise the TypeName alone, `<vp>.carcfg`.

  A failed load keeps the default, which still paints the car: type 0, preset 0 of `paintjobs` and the constructor's
  other values (car-definition.md "The stored configuration"; `default_carcfg`, 2026-12-20. Before, such a racer kept the
  export's placeholder red). For competitors with a setup name, FUN_004ADD20 then applies the setup's byte
  +0x29C. The shipped carcfgs all sit directly in `customdata` (1,086 files), so step 2 never matches. Every opponent
  whose car has a stock `<vp>.carcfg` (50 cars, the cop Impalas included) drives with that file's paint, plate,
  vinyl, wheels and part kits; +0xDD is not a file field, so `ModValue` survives the load.
- **Presets `<vp>_<n>`:** they are named only through racer setup +0x279. FUN_004CD2B0 copies a race-setup
  record into the session:
  - +0x26 holds the racer count, capped at 5 in rain (set-up +8 = 2); +0x34 holds 8 entries of 3 bytes (car index, preset, …).
  - For each used entry it sets the car (+0x274, FUN_004BE7F0) and the name FUN_004C9F30 builds:
    `"%s_%d"`(vehicle list name, preset + 1), or `"%s"` of a saved custom car for a negative index (FUN_004C9E78).
  - FUN_004BE850 stores the entry's third byte at +0x29C, and FUN_004BE8E8 sets the flag +0x278.
  - FUN_004ACDA8 copies the entries between records.
  
  The records belong to the custom / arcade race setup (G-06).
- **Hookman presets `hookman_<city>_<series>_<n>_part_<m>`:** they are named by the city locations file's Hookman
  blocks (`CarConfig` → record +0x08, locations.md). The find_hook race class (type 1, FUN_003E8718, called per racer)
  takes the session city's hookman record:
  - the car index (+5) through FUN_004AF7B0;
  - the `CarConfig` name (FUN_004BB5A8), loaded with FUN_004AFE60;
  - the upgrade FUN_004ADD20(FUN_004B1FB0(car, session +0xABD, 1) · 100).

  No shipped `.rac` is of type 1: the career builds these races (G-04).
- **`_dub` configs:** five `definitions.rewards` vehicle rewards (`SubType vehicle`, `ConfigFile` +0x1C, progress.md)
  name `<vp>_dub`. The other 24 vehicle rewards name the car's stock `<vp>` (G-05).
- **Career garage:** the save reset FUN_004BD148 builds one carcfg per vehicle-list entry (DAT_006E0170, count
  DAT_006E0174) from the stock `<vp>.carcfg` (FUN_004AFE60) into save +0x23E0 (0x104 each). The first 30 also get a
  copy named 0x66BAFD at +0x568, the 30 configuration records of savegame.md.
- **Engine:** the opponent spawn loads, outside race types 1..3, the set-up slot's name (`--opponent-slots`, the
  arcade's `Mediator::arcade_setup` and the career session's slots: `<vp>_<n>` presets and the find_hook races'
  hookman configs) when its file exists, else `<vp>.carcfg`; a find_hook hookman car its record's `CarConfig`; a user
  race's racer only its slot's name. It applies the file as the player's (`apply_car_paint`,
  `WheelSettings::from_carcfg`, the light kits), else `WheelSettings::opponent_default`, and the slot's upgrade.
  A vehicle reward adds its car to the garage with the reward's `ConfigFile` as the slot's config (the `_dub`
  ones), and the player's car loads the current slot's config (`App::career_car`, the arcade's garage pick), else the
  stock `<vp>.carcfg`. Checked 2026-12-14 headless on `atl_circuit_easy_bucktown_race01` with
  `--opponent-slots "0x3;vp_350z_04:vp_350z_04_3:0.5;vp_350z_04:vp_350z_04_dub:0"`: opponent 0 loads
  `vp_350z_04_3` with upgrade 0.5, opponent 1 (no such `_dub` file) the stock `vp_350z_04`. The save reset's
  per-vehicle configuration records (FUN_004BD148) are the saved per-car configs, C-05.


### Garage movie bridge (2026-12-16, GU-167)

`garage_movie.rs` runs `toplevel.pck` over the existing garage camera. The ActionScript sets
`choice1=2`, `choice2=3` and `gotoinstallation=1` for Customize Vehicle > Performance Shop
(FUN_00335140, sub-menu 0x5B). Load `ms_<vp>.pck` and let the timeline handle the carousel,
brands and Yes / No prompt. Its edit fields consume the scalar `Names` resolved from the selected
id in the movie arrays. `exitmenus` returns to the Performance Shop entry in Customize Vehicle. Triangle, Up, Cross there sets `exittofe`
and reaches the existing garage save point. Start remains a shortcut.

The shop's status arrays have 4 on the installed level, 3 on an owned alternative, 2 on sale.
Zero prevents purchase in the 350Z probe. Use the PERF group cap and the car record to seed these.
The movie's Power order starts with Turbo, while the config stores it at byte index 3.
On installation, require one unambiguous changed indicator, an eligible level and the exact
post-sale Fortune before writing money, ownership, spent, rating and the active slot. Physics
uses the saved configuration on the next load. The headless 350Z test runs the actual pack,
including rejection for cap zero and inconsistent cash. Other vehicles still need live checks.

Native check (960x720, disposable Test profile): San Diego race > pause > garage, 350Z group B,
CurrentCareerOrder 80 (unlockingrules.csv PERF b 1). Engine > Turbo > Level 1, confirm, leave
the shop and confirm exit. Returned to the race. Saved $21,100 from $22,000, slot parts[3] = 1,
changed_bits = 0x01000000, rating 5, model spent 900 and perf_owned = 0x400.

### Performance Shop Auto Upgrade (GU-167, 2026-12-16)

The final UpgradeTypesNames entry of ms_vp_350z_04 is autoupgrade. With the shop running
standalone, Cross plays its sound without opening a prompt. Handle that selection in the
host. For the path above the arc, the movie copies ShopName and NamesLevel1/2 on entry
to the next level. Write each localised id's text before passing Cross to the player.

The career shop runs the FUN_0032E710 purchase loop on copies of the slot, ownership and
wallet, gating the level-one fallback when the PERF cap is zero. Default to No. On Yes
recompute and compare count and cost before using the single-part slot and rating write.
Use the existing reset_confirmation.ui list, translated prompts and a temporary PC dim
layer pending a reference comparison. The garage exit save point remains unchanged.

Native 960x720 check, disposable San Diego 350Z at CurrentCareerOrder 80, $22,000:
No then reopen quoted the same 13 parts for $14,100. Yes installed all thirteen, then
another attempt quoted zero. Start returned to the race. On disk the first thirteen
levels were 1, the last two 0, rating 47, spent $14,100 and balance $7,900.

### Garage HUD and menu return (2026-12-16, GU-167)

The separate garage.pck player draws behind the selection movie. Its texture cache is local to
that pack. In a 350Z movie probe Select (0x100) toggled ShowHelp on and off. The player moves
txtHelp into view. Help ids come from the SLES Help_* strings near the MenuGarage bindings
(Show_Help at file offset 0x4B153C). Mapping to selection ids is inferred. Level and brand
choices use the parent part. Fortune changes need updateMoney: the probe retained $22,000
after a Fortune-only change and rendered $21,100 with updateMoney set. On successful sales
refresh status and current levels, clear the installation request (FUN_00335140) and keep
the active movie. Rejected sales reload the shop to discard its tentative changes.
The 350Z pack reasserted boxisonscreen and hidehelp one frame after clearing both on a
turbo sale. Clear them while back on the post-sale part list (choice1 1..3, choice2 zero).
This workaround is provisional for other packs. Test the flags for 30 movie updates.

On shop exit, seed toplevel.pck with fromshop=1, selected1=2 and selected2=3. The pack sets
choice1=2 and scrolls to the Performance Shop. Cross reopens it. PR_HideMenus assigns R3
(0x400). The port toggles visibility and suspends movie input while hidden. R1/L1 zoom is
zero while boxisonscreen is set or a host Auto Upgrade confirmation is active.

### Manage Vehicles, showroom and body parts (2026-12-17, GU-167)

toplevel.pck drives the carousel. choice1=1 looks up Profilename by selected2 minus one.
That array needs vehicle ids for the class display. The title combines the car and version names.
Cross opens the host list using the existing confirmation UI. Up and Down select the action.
Enter a version name on the keyboard or use Right to add a letter, Up/Down to cycle and Left
to erase. Cross accepts and Triangle cancels. The 12-character cap is FUN_004AF750.
Only additional versions can be deleted. A confirmed sale applies FUN_00333D28 to every
version and pays 80 percent of recorded spending. The port keeps at least one model.
Garage-to-garage loads carry the current in-memory save so pending changes survive a switch.

choice1=3 uses ShowRoomNames and ShowRoomPrice at the same index. The career checks VP
rules, model availability, garage capacity, prior ownership and balance before charging.
The car name supplies the initial version name. The host uses a temporary garage load for
browsing. The selected slot is unchanged until Load or Buy is confirmed. The delay is the
game's 0.5 s hold (FUN_00333A48, "Drive-out"); the confirmation layout is provisional. See the follow-up below for test drives and camera transitions.

vs_<vehicle>.pck handles Body Upgrades. Match each named row against whole tokens in the
exported high-detail node paths and the matching mc3.parts key. Never use a movie row as
a mesh index. For example, front bumper row 1 on the 350Z names bumf15_bmx_uad473,
FrontBumperIdx 10. Unmapped options cannot be purchased. The initial movie status 2
permits purchase, owned parts use 3 and installed parts 4. Career-specific visual locks
beyond the pack status need tracing. The host checks the changed installed row and exact
Fortune debit, updates the model's spent record and applies the selection through
Car::select_parts. Light groups are rebuilt on scene load.

Native checks used disposable Test saves at career order 80. Bought the Scion for $16,000,
duplicated, renamed, deleted a version, loaded and sold the original for $12,800. Started
at $22,000 and exited to the race with $18,800 and just the original 350Z. In a separate
run, cancelled a rear bumper preview, then bought front and rear bumpers, side skirts
and a spoiler for $220, $199, $200 and $200. The save recorded [8,14,12,6], $819 spent
and $21,181 remaining. Other vehicles need individual verification.

### Part menus (FUN_0032BDD0, 2026-12-20)

FUN_0032BDD0 (jump table 0x64F690) maps a menu to its movie arrays (`BodyUpgrade<arrays>Names` / `Status` /
`Price`) and catalogue slot. FUN_003318F8 previews a row by name through FUN_004AE0C8.

| Menu | Arrays | Slot | Config field | Record bits |
|---|---|---|---|---|
| Wheelie Bar | WheelieBar | 0x1B | `WheelieBarIdx` | +0x1A4 |
| Chop Top | ChopTop | 0x15 | `BodyIdx` | +0x1A3 |
| OneShotKit / MudFlaps | OneShotKit / MudFlap | 0x1C | `OneShotKitIdx` | +0x1A5 |
| BrushGuard | BrushGuard | 0x1D | `BrushGuardIdx` | +0x1A6 |
| FrontGrill / Louvers | FrontGrill / Louvers | 0x1E | `FrontGrillIdx` | +0x1B1 |
| Exhaust | ExhaustTips | 0x0A | below | +0x1A7 |
| Hoods, row 2 | HoodMaterial | 0x0F | `CarbonFiberHood` | set 0 bit 0x0E |
| Tail Lights, row 2 | TaillightsMaterial | 0x14 | `TaillightMaterialIdx` | set 0 bits 0x1A / 0x10 / 0x0F |

Set 0 starts at +0x1B6; the taillight bits are for normal, carbon and chrome (FUN_00327D08). An exhaust index below
the `customexhausts` count (64) is a rear tip (`ExhaustRear`, `UseSideExhaust` 0). From there on it is side exhaust
index − count (`UseSideExhaust` 1), in the record too (FUN_004AE5E0 case 10).

Port (`garage_movie/body.rs`): all of these open, preview, sell and save. A row whose part is not in the car's model is
disabled: a few d_ cars' movies name another car's parts, and three of them (GT750, H3T, Super Hemi) list rear tips
though their models have no rear outlets. Row 0 of the Exhaust menu is taken as the car's own, free part. The lists open on the
fitted row ("The row a list opens on").

Checked live on a throw-away career with a Bel Air '57: wheelie bar 1 ($450) and side exhaust `mrext2` ($100) were
previewed, bought and saved ($22,000 to $21,450, record bytes 0x1A4 = 3 and 0x1AF = 0x81), and the stock bar
read Purchased after a reload. Every other menu is checked against the movies and models only, not live, and nothing
was compared with the PS2 game.

A part may be built from another's mesh: the GTO's `mbumf9_rkstrsd_gto70` holds `mbumf8_rkstrsd_gto70_geo1`. Reading
the part from the file name gave 22 such files on 10 cars a second index, so the engine never drew them and the shop shut
their rows; 14 shipped `.carcfg` presets use one (`vp_gto_70_9`: bumper 9). The mesh's bone, from the LOD descriptors,
decides it since 2026-12-20; it agrees with the name for every other part file of the 93 vehicles.

Three parts on sale have a table entry but no mesh: `ssplr5_rkstrsd_g5` (G500, G55) and `msplr1_rkstrsd_z81` ('81 Z28), each a
spoiler that draws nothing. The export lists such entries (`extras.mc3.emptyParts`) so that the rows sell. A test
resolves every row the shops can reach on all 93 vehicles; the GT750, H3T and Super Hemi lists that name other cars' parts
cannot be reached, as their first menu holds only Wheels.

### The row a list opens on (2026-12-20)

FUN_00331670 reads the movie's `selected1..7` into +0x48C and raises three flags for the deepest list `d` (+0x448 menus
entered): B9 when `selected<d+1>` changed, B7 / B8 when the menu was left or entered (DAT_006179B7..B9). On any of them
FUN_003311A8 sets `selected<d+2>`, the list behind the highlighted row, to 1, and FUN_003312D0 (0x331648) calls
FUN_0032A710, which puts it on the fitted part: the first row whose name equals FUN_004AF280's for the slot (a scoop,
slot 0xE, compares without its last two characters), else 1. Inside a part list nothing is set, so the cursor is free.

Port: `body::open_on_fitted`, for the Visual Shop's parts, hood and taillight lists, rims, tyres, riders and bike
materials; the fitted row is the one with status 4. The Paint Shop, the wheel dimensions and the Detail Shop are ported
too (below).
FUN_004AF280(config, slot, index, alt), decompiled 2026-12-20 (a jump table of 51 cases, slots 0..0x32 plus 0x33): each
slot returns the fitted entry's name from the parts tables DAT_00619AD0. Slot 1 the table +0x08 at the config's
short +0x74 + 2 · index; slot 2 the table +0x10 at short +0x74 + 2 · (index + 2); 3 +0x18 by byte +0x92; 4 +0x120 by
+0x3B; 5 `custom` when +0x3C is −1, none unless index = +0x3B, else the table +0x128's row index at +0x3C; 6 +0x20 by
short +0x90; 7 +0x28 by +0x1D (alt: +0x30 by +0x1E); 8 +0x38 by +0x1C; 9 +0x40 by +0x1F; 10 +0x48 by +0x2F (with +0x30
set and the table +0xE4 non-empty, +0xE0 by +0x31); 0xB +0x68 by +0x20; 0xC +0x70 by +0x21; 0x10 by +0x27 (none below
0); 0x11 +0x98 by +0x24; 0x13 +0xA8 by +0x2C (and +0x50 by +0x2D on the other path); 0x14 +0xB0 by +0x2E; 0x15 +0xB8 by
+0x23; 0x16 +0x60 by +0x3A; 0x17 the config's own string at +0x32 + index; 0x1C +0xD0 by +0x29; 0x1D +0xC0 by +0x2A;
0x1E +0xC8 by +0x2B; the colours 0x21, 0x22, 0x26..0x2E and 0x33 return `custom` when their config byte (+0xA3,
+0xA4, +0xA6, +0xA8, +0xAA, +0xA7, +0xA9, +0x9D / +0x9E by index, +0xA2 or +0xA1 by +0xA0, +0xA5, +0xAB) is −1, else
the palette's name (tables +0x130..+0x178); 0x2D the table +0x140 by +0xA0. Slots without a case (0x12, 0x20, 0x23,
0x31, 0x32 and above 0x33) return none, and FUN_0032A710 opens those lists on row 1. (Corrected 2026-12-20: an earlier
reading cut off at case 0x21 and listed 0x28..0x2E as without a case.)

The menu ids are the order FUN_003243F8 adds 146 names to the garage's table +0x73C (FUN_00324280; FUN_0032BD28 finds
a name's id). The Paint Shop's, with the slot their case of FUN_0032BDD0 stores: `Paint` 0x0E slot 4 (the types),
`Gloss` 0x30 .. `ColorShift` 0x32 and the other types slot 5, `Windows tinting` 0x0F slot 0x21, `Color` 0x40 (neon)
0x22, `Rim color` 0x37 0x26, `Insert Color` 0x43 0x27, `Calipers Color` 0x38 0x28, `Exhaust Color` 0x39 0x29,
`Nitrous Color` 0x3A 0x2A, `Trim` 0x3F 0x2E, `Hud` 0x77 0x33; `Neon` 0x10 and `Rims Color` 0x42 store none (their
sub-menus open on row 1). Others: `Rim Size` 0x28 slot 0x18, `Badges_Sides` 0x61 / `Badges_Rear` 0x62 slot 2.

Port, Paint Shop (2026-12-20): `paint::Catalog::open_on_fitted` / `fitted_row`. When the highlighted top row or the
row of Paint, Rims Color or Neon changes, the list behind it is put on the fitted entry (the same match as the rows'
status 4), else row 1: the types on the fitted type (`custom_paint[0]` is +0x3B for a custom paint), a type's colours
only for the fitted type, any type's `custom` row for a custom paint. Unit test `fitted_rows_read_4`. Not run in the
garage yet, and not compared with the PS2 game.

Wheel dimensions (2026-12-20): `Rim Size` 0x28, `Tire Profile` 0x29, `Tire Width` 0x2A and `Ride Height` 0x2D store
slots 0x18, 0x19, 0x1A and 0x1F; FUN_003312D0 gives them index 0 when the branch above (+0x1F0, depth 1) is
`Front-Rear Dimensions` 0x25 or `Front Dimensions` 0x26, else 1. FUN_004AF280 then names the config's +0x16 (rim;
the table +0xE8 − 0x30 makes it `rim_<inches>`), +0x18 (profile; −1 reads entry 4, `Profile_4`), +0x14 (width) or
+0x12 (ride height) of that axle. The branches 0x25..0x27 store no slot. Port: `body::dimension_row`, through
`open_on_fitted` with the shown car's `Fitment::dimensions` (+0x10..+0x19); checked on every vehicle's movie by
`every_shop_row_resolves` (Rear Dimensions → Rim Size opens on the rear rim).

Detail Shop (2026-12-20). The slots FUN_0032BDD0 stores for its menus: `States` 0x21 slot 0x16 (FUN_004AF280: the
table +0x60 by the config's +0x3A, the plate style), `Letters` 0x22 slot 0x17 (the config's own text +0x32), the
vinyl categories `Checkers` 0x64 .. `Fullbody` 0x6D, `Flags` 0x90, `VinylManufacturer` 0x91 and `specificdecals`
0x82 slot 6 (the table +0x20 by short +0x90, the vinyl), `Vinyl_Color` 0x3B slot 0x2B (index the row − 2: +0x9D or
+0x9E), the decal colours 0x3D / 0x3E slot 0x2C, `Sides slot 1..10` 0x15..0x1E and `Badges_Sides` / `Badges_Rear`
0x61 / 0x62 slot 2 (index the row − 1, or 10 and 11), `CustomDecalsFonts` 0x7A slot 3, `Parts` 0x81 slot 1;
`Licence Plate`, `Decals`, `Vinyls`, `Vinyl_Style` 0x72, `Vinyl_Color2` 0x3C and `Manufacturer` 0x80 store none.
Port: `detail::Catalog::open_on_fitted` puts the plate styles and a vinyl category's list on their status-4 row
(`sync_rows`' fitted style and vinyl) and the categories on row 1; unit test
`plate_styles_and_vinyls_open_on_the_fitted_row` on the 350Z's movie. The decal colours (slot 0x2C) both open on the
fitted finish's name (FUN_004AF280: the chrome table +0x150 by +0xA1 when +0xA0 is set, else +0x158 by +0xA2,
`custom` for −1), so a chrome finish leaves the normal list on row 1 unless the names agree;
`Catalog::fitted_decal_color` from `Body::decal_finish` or the car's config, same test. `Vinyl_Color` (row 2 of
`VinylChoiceNames`, index 0) opens the vinyl colours on channel A's fitted colour: FUN_004AF280 slot 0x2B reads +0x9D
in the table +0x160, which is pack root +0x84 (the port's `VINYL_COLORS`; the calipers' slot 0x28 reads the same table
and the port's caliper list is root +0x84 too), `custom` for −1; the `default` row is never matched, as +0x9C is not
read. `Catalog::fitted_vinyl_color` from `Body::vinyl_colors` or `VinylColorA` / `B`; same test. The logo strips
(`logos::behind` / `fitted_row`): `Badges_Sides` / `Badges_Rear` open on strips 12 / 13, `Sides slot N` on strip N + 1,
and under `Front Window` / `Rear Window` both `Manufacturer` and `Parts` on strip 0 / 1 (FUN_004AF280 slots 1 / 2: the
`big` or `logos` name of logotextures.txt at the strip's short, +0x74 + 2 · strip; a negative index reads none).
`CustomDecalsFonts` (0x7A, slot 3: the table +0x18 by the font +0x92) opens the fonts on the fitted font
(`lettering::fonts_behind` / `font_row`, the names `sync_fonts` matches). Unit test
`logo_lists_open_on_the_strips_fitted_logo` on the 350Z's movie. Every list FUN_003312D0 positions is now ported.
FUN_003312D0's call (decompiled 2026-12-20): the slot is FUN_0032BDD0's for the deepest menu's id (FUN_0032BD28 of
the menu record +0x1C8 + depth · 0x28), the list +0x3E4, and the index by that id: 0x2D gives 0 when the sub-menu's
id is 0x25 or 0x26, else 1; 0x30..0x35 FUN_004B5AB8(parts, 4, menu record); 0x3B the depth's `selected` − 2; 0x61
10; 0x62 11; 0x80 / 0x81 0 for sub-id 0x13, 1 for 0x14; others 0. At depth 0 it runs only for top menus 0x0E,
0x0F, 0x10, 0x38..0x3A, 0x3F, 0x42, 0x48, 0x49, 0x77, 0x78 and 0x83, and only when the row changed or +0x4A4 is set.
Checked live: a Viper saved with Davin rims opens Rims on them (Installed) and moves off and back; Tires likewise. Not
compared with the PS2 game.

### Bike menus: riders and muffler material (2026-12-20)

A bike movie's first list is Rider, Wheels and, on aprilia_mille_04, ducati_ss1000_04, kwz_cop_98, monster_sr4_04 and
ninja_03, Exhaust_material.

- Exhaust_material (menu 131, 0x32C780) is the Tail Lights material: same arrays, slot 0x14, `TaillightMaterialIdx`
  and record bits. FUN_0032A098 marks slot 0x14 bought from those bits alone, so material 0 is not free by itself.
- Rider (menu 120) lists twelve groups, `RiderNames`. FUN_00329870 opens a group (status 1, else 5) by the GENERIC rule
  `Rider_<group>` (format 0x64E0D4). Each group's outfits are `Rider<group>Names` / `Status` / `Price`, all $0.
- An outfit's index is its place in `customriders` (`<name>_<n>`, 70 names), slot 0x30, `RiderIdx` (+0x2D).
  FUN_0032A098 writes 1 for the open ones and 5 for the rest, never fitted or bought. Slot 0x30 has no record bits.

Port: `garage_movie/body.rs`; the highlighted rider is loaded onto the shown bike (`App::show_rider`).

Checked live on a throw-away career with a Ninja ZX-12R: `cjrider_0` replaced the stock rider for $0, the second Gomez
outfit read Locked, the carbon muffler was previewed and bought for $100 ($20,010 to $19,910), and the save held
`RiderIdx` 0, `TaillightMaterialIdx` 1. The other bikes were not opened, and nothing was compared with the PS2 game.

### Custom window lettering (2026-12-20)

`CustomFrontMsg1..8` (+0x63), `CustomRearMsg1..8` (+0x6B) and the font (+0x92, for both windows) are read by the car
setup at 0x2C6B6C..0x2C6BC8 into car +0x10B8 / +0x10D8 (one word per letter) and +0x1168 / +0x116C (font). Config +0x61
and +0x62 (`UseCustomLogosFront` / `Rear`) go to car +0x10B4 / +0x10B5 and switch each window from its decal to the
lettering. Letters are 0..25 for A to Z, 26..35 for 1 to 9 and 0, 36 for a blank.

FUN_002C9670 writes the lettering into the car's decal sheet in place of window decal 0 / 1, a 128 x 16 area at (0, 0) /
(0, 16), all doubled in the garage (DAT_00619B00 = 5). The area is cleared to the font sheet's first texel. Letters of
0x24 or more are blanks; leading and trailing ones are dropped and the rest is centred by the font's letter width
(DAT_006199F8, a byte per font, 16 for all 13). Letter n is cell (n mod columns, n / columns) of the font's sheet,
columns = sheet width / letter width, 16 high, rows counted from the sheet's last row. The font sheet is entry `font` of
decal.pck root +0x18 (256 x 128). Each strip drawn brings its palette, so the last strip's stays: `dcl_font_graffittitreat`
alone has another palette than the decals, in decal.pck but not in decal_g.pck.

Detail Shop, Decals, Decals_Windows, window, `custom_decal`:

- The movie takes the row's $200 from Fortune on entry and never gives it back. Record set 0 bit 0x15 makes the row read
  3 afterwards (FUN_00328528); FUN_00327D08 sets it for the letters' slots 0x31 (front) / 0x32 (rear), and bit 0x17 for
  the font's slot 3.
- `CustomDecalsLetters`: FUN_0032B0F0 switches the window to lettering. FUN_00326B40 hands the eight letters to the movie
  as `DecalsSlot1..8` when the slot (`selected6`) changes, else takes the movie's letter of that slot.
- `CustomDecalsFonts` reads 6 until the window has lettering (FUN_00328158). Both decal colours read 6 while the car has
  no window lettering, window decal or side decal.
- Leaving without installing (FUN_003318F8) puts the window's switch and the font back, but not the letters.
- Fitting a window decal (FUN_004AE5E0 slot 1) switches that window's lettering off.

FUN_0032B5F8 fills the title line: `namesLevel1..5` are the names of the entered menus.

Port: `mc3_assets::plate::car_logos` and `garage_movie/lettering.rs`, saved as `lettering` in the native slot and in the
config bytes above. The garage draws the 128 x 128 sheet of the streets, not the doubled one. The purchase is recorded
when the movie debits it.

Checked live on a throw-away career with a 350Z: lettering bought for $200 ($19,889 to $19,689), typed on the rear
window, the Orbit font fitted for $0, and all of it drawn again after a reload. A cancelled edit left the window bare.
The front window, other cars and a race were not checked live, and nothing was compared with the PS2 game.

### Rear exhaust tips (2026-12-20)

`resources/vehicle/exhaust.ppf` holds 64 one-mesh models in the order of the `customexhausts` names. FUN_002FC838
(0x2FD0B0) puts entry car +0x11E4 (`ExhaustRear`) into model object +0xD4, and the parts draw FUN_00304278 draws it
before the wheels, only while car +0x11EC (`UseSideExhaust`) is 0. It stands at the two bones +0x2E94 + 8 · rear
bumper, entry −1 drawing nothing. The second copy's x row is negated, a mirrored tip. Cull: 2 (back) for the first
copy and 1 (front) for the mirrored one (traced 2026-12-21), so both show their outer faces; the engine draws the
second as a winding-reversed copy with back faces culled.

- Materials: `chrome` and `black_matte`, with `aa_chrome` on 29 and 33. Tip 61's chrome binds `__specular__`.
- Colour: FUN_00302A68 looks up the tip's own `chrome_color_r..a` slots, and FUN_002F7E10 writes `ExhaustChromeColor`
  there and into the body's `side_exhaust_chrome_color_r..a`.
- Port: `mc3de exhausts` (a setup step) writes `exhausts/exhausts.glb`; `mc3::exhaust_tips` mounts the fitted tip on
  the player's and opponents' cars, or all 64 in the garage, where the config picks the one shown. The engine's shake
  (FUN_002FC288, car_bones.rs) moves them.

Checked live on a throw-away career with a 350Z: the stock tip drew at both outlets, `ext02_kng_m61150` was
previewed and bought for $121 ($20,010 to $19,889), and the save held `ExhaustRear` 1 with record bits 1 and 5. Not
checked live: other cars, and exhaust colours on a tip. Nothing was compared with the PS2 game.

### Hood scoops (2026-12-20)

The Hoods, Style list of 14 cars ends with five scoop kits, named `mscp_<kit>_lv` without the size digit. Every one
of those cars lists 11 hoods and 17 `BlowerIdx` entries: none, `mscp_stk`, then the five kits at `lv0`, `lv1`, `lv2`.

- **Fitting** (FUN_0032AC58): a row starting `mscp` sets the hood to the first name starting `mhd1` (FUN_004B5A20,
  entry 1, which has no row of its own) and `BlowerIdx` to the row's name + the turbo level (FUN_004AE568 category 0
  part 3). Any other hood sets `BlowerIdx` 0. The label is the same name + level (FUN_0032B5F8).
- **Turbo** (FUN_0032D7F0, every frame in the Turbo menu and under Auto Upgrade): the last digit of the fitted kit's
  name becomes the shown car's turbo level, so the scoop grows with the highlighted row. Levels past 2 change nothing.
- **Record**: bit hood-count + (b - 2) mod (blower-count / 3) of the hood slot, as above. One purchase covers all sizes.

Port: `garage_movie/body.rs` `ScoopRule`, `garage::scoop_level`. Auto Upgrade resizes the scoop when installed, not
while its summary is open (the port asks in a dialog). Checked live on a throw-away Bel Air '57 career: the third kit
cost $800, a level 1 turbo $640, and the save held hood 1, blower 9, hood bit 13 and $20,010.

### Which rows are open (FUN_0032A098, FUN_00329B20, 2026-12-20)

The movies' status arrays are samples. Entering a visual list writes every row: 4 fitted, 3 bought, 5 shut, else 2
(plates 1). The open rows are the first (int)(length x share):

| List | Share |
|---|---|
| Body parts | 1.0 once the GENERIC rule `<class><part>` is won, else 0.8 |
| Plates | 1.0 with `RockstarPlates`, else 0.8 |
| Vinyls of a car | 1.0 with `<group>_Vinyls`, else 0. A bike's list is always open |
| Rims of a car | by the number of `Rims0..8` won, from 1: 0.32, 0.42, 0.51, 0.57, 0.67, 0.72, 0.78, 0.91, 1.0 |
| Rims, chopper / sport bike | `ChopperRims0..2`: 0.33, 0.67, 1.0 / `SportBikeRims0..1`: 0.53, 1.0 |
| Rider skins | 0.35, 0.70, 1.0 with none, one, two of `Rider_Skins1..2` |
| Every other list | 1.0 |

`<class>` is FUN_00324D38's name for the vehicle class: `Culture`, `SUV_Truck`, `High_End_Culture`, `Luxury_Sedan`,
`Classic_Muscle`, `Chopper`, `Sport_Bike`, `Specialty`. `<part>`: `frontbumper`, `rearbumper`, `skirt`, `spoiler`,
`hood`, `taillight`, `frontgrill` (louvers too), `exhaust`. A name the career data does not register counts as won
(FUN_004D4260). With no rim rule won every test is missed and the whole list opens. DAT_00619B22 opens all rows,
but nothing sets it (2026-12-20): its byte is 0 in the executable's data segment (0x1A0000, file size 0x4D7074), the
only references are the seven reads (FUN_00328CC8, FUN_00329870, FUN_003299C8, FUN_0032A098, FUN_0032E710,
FUN_00335620 and 0x32900C), and no byte, halfword or wider store reaches 0x619B22; the cheat handler FUN_0034A4B0
writes DAT_00619B1C / 1D beside it, not it. So in the retail game the override is always off, and the port has none.

Port: `garage_movie/unlocks.rs`. Without a career every row is open.

### Showroom, camera and shop follow-up (GU-167, 2026-12-17)

The supplied PCSX2 Buy Vehicles state contains a rear view of a silver Scion tC.
The embedded screenshot shows $16,000, $22,000 cash, Class D / Tuners, 13.6, 20.7
and 25.7. The captured EE byte at 0x619B22 is zero. That only establishes the
inactive case. No evidence connects this override to the city unlock cheats.
The snapshot establishes one pose, not camera motion or the initial orientation.

Bind mainMenu to G_MainMenu (0x650DC8/0x650DD3). Reconstruct NamesLevel1 from
the committed TopLevelNames row. Seed selected1 and NamesLevel1 before the
first update on fromtestdrive because the sprite caches the heading. Native
Scion test drive returned to Buy Vehicles, row 1, with $22,000 unchanged.
The movie owns ShowroomPerf and ShowroomClass. DisplayPerformance and
updateperformance are written at 0x335424 and 0x33543C. Check the displayed
values separately from the movie's temporary floats. Native Scion capture
matches the heading, price, class, acceleration and speed. Handling shows
25.8 rather than 25.7. The manufacturer badge, colour prompt, lighting,
letterboxing and camera pose differ. The native run used a disposable
career at a different progression point.

Showroom sprite 327 defaults to purchase. Down selects a test drive. The
testdrive branch at 0x335880 calls FUN_003389F8. The native host temporarily
sets aside the career, profile, garage arguments, play time and stats while
loading the shown model for a free drive. Pause resumes or returns to the
remembered selected2 via fromtestdrive. The two host dialogs and free-drive
setup are provisional. A native SRT-4 run returned to the same showroom row.
After leaving the garage, the disposable profile still held one 350Z and $21,181.

### Menu views (FUN_0032D4B8, 2026-12-20)

The garage keeps a stack of entered menus: depth +0x448, ids +0x1B0 + 4i, names +0x1C8 + 0x28i. An id is the place
of the menu's name in the list FUN_00324010 fills (FUN_0032BD28 looks a name up), and the names are the rows of the
shop movies' own arrays. With no menu entered the view is the overview (10). Otherwise the top menu picks it:

| View | Menus |
|---|---|
| 10 | Upgrade Type, Vinyls, Paint, Windows tinting, Chop Top, Airbags, Hydraulics, Gloss, Metallic, ColorShift, Pearlescent, Matte, Trim, Hud, OneShotKit |
| 11 | Licence Plate, States, Letters |
| 0 / 2 | Front Bumper, BrushGuard, FrontGrill / Rear Bumpers |
| 1 / 3 | Side Parts, MudFlaps / Spoiler, Rider |
| 4 / 18 | Hoods, AirScoops, Hood_Material, Hood_Style / Tail Lights, Taillight_Material, Taillight_Style |
| 15 or 19 | Exhaust, Exhaust Color, Nitrous Color, Exhaust_material |
| 16 | Wheelie Bar |
| 6 / 7 | Front Window / Rear Window, Louvers |
| 8 / 17 / 12 | Sides slot 1..4 / 5..7 / 8..10 |
| 13 | Rims, Tires, Front Dimensions, Rim color, Calipers Color, Insert Color, Tires_Type, Brake; Rims Color only from the overview (+0x4D4 = 10) |
| 14 / 5 | Front-Rear Dimensions / Rear Dimensions, Ride Height Rear |
| 20 / 21 | Badges_Sides / Badges_Rear |

Any other menu keeps the current view. The exhaust menus take 19 (Side Exhaust) when the fitted exhaust's name starts
with `mext` (FUN_0032D478: FUN_004AF280 part 10 against 0x64F8D8, four characters), else 15. With `UseSideExhaust` that
name is the model's side exhaust node `ExhaustSide` (FUN_00302CC0 registers them): `mext..` are the side pipes,
`mrext..` the rear ones, and no name in `customexhausts` starts so. The Exhaust menu alone also looks again when its
highlighted row (`selected3`) changes. Ported: `garage_movie::views`, tested against the shop movies' arrays. A silent
Impala '64 run checked Rims (13). The exhaust menus are not yet open in the port (GU-167).

### Suspension previews (FUN_00330E90, FUN_00330F98, 2026-12-20)

Highlighting a part row writes its level into the shown car's config (FUN_00330A70 → FUN_004AE470), so the car has the
part while it is shown. Both functions run each garage frame, two menus deep (Chassis, then the part; the row is
`selected3`, +0x494):

- **Airbags**: on the frame a row is picked, and while `arc_increment` is 1, the air suspension is switched off
  (FUN_002CF280). Once settled the row's name picks the pattern from catalogue list 0x24, its index − 1 (the movie's
  order differs: `ab_none`, `ab_same`, `ab_r2l`, `ab_l2r`, `ab_f2b`, `ab_b2f`), which goes to the options +0x55E, and
  FUN_002CF420 shows it. In every other menu it is off.
- **Hydraulics**, second row: on entering it the car is raised (FUN_002D9C88) and the clock DAT_006179C0 is 0;
  nothing up to 0.1 s; demo mode 3, raised again as it starts, to 0.5 s; mode 0 to 1 s; mode 1 from then on. In every
  other menu mode 0 and lowered (FUN_002D9C50).

Ported: `garage_movie::suspension::Demo`, `Car::preview_suspension`; the pattern is kept with the profile's options
(`airbag_pattern`). The port flips only the parts' usable flags for the preview, not the whole config. A silent
Impala '64 run: body height 0.19 m, 0.47 m as the hydraulics row is entered, about 0.39 m leaning corner to corner
after, back to 0.19 m on the first row; 0.07 m with `ab_same` and `ab_r2l`. Not compared with the PS2 game.

### Part menus

FUN_0032D4B8 dispatches by committed choice changes (0x331874), with a 0.6 s
move to the part view. L3 can restore that view from overview. The supported
body slots now include HoodIdx and TaillightGeomIdx. Storage for these styles
is separate so earlier four-slot native profiles still load. The 350Z movie
accepted hood and tail light rows for $300 and $79 respectively.

Chassis uses Airbag and Hydraulics price/status rows. Impala movie checks
charged $1,400 and $1,850. Nonzero air patterns share ownership, independent
of hydraulics. Treating priced unowned demo rows as purchasable is interim.
Vehicle unlocks and global pattern behaviour still need reference checks.

For ps_ movies, resolve free paint names through decal.pck groups, preview
the map and restore it on cancellation. For ds_ movies, match free state
backgrounds by customplates.txt name and keep the existing letters. Native
slot body fields paint and plate persist the group/preset and file index.
These extensions do not add PS2 save conversion. On a disposable 350Z,
cancelling yellowgloss restored the original finish. Installing bluegloss
and alaska_1, reloading the garage and taking the SRT-4 test drive preserved
paint [0,3], plate 0 and the same balance on exit.

### Scion reference and component colours (GU-167, 2026-12-17)

The supplied PCSX2 Buy Vehicles frame is 640 by 480 with a central picture
about 360 lines high. Two saved transforms put the eye at (379.944, 1.309,
-101.283), with camera Z (0.090, 0.147, -0.985). Subtracting CarSpotsd gives
the Scion RearBumperCamera. The target agrees with LookRearBumper. Use view 2
on entering Buy Vehicles and after each model load. This is a reference pose.
The save cannot establish whether it was reached by entering, orbiting or
an idle move. Keep L3 and free orbit. Wrap the yaw difference before clamping
to avoid a sideways snap on the first control step after crossing minus pi.

EE 0x14A79C4 holds 0.129996, 998.8740, 0.680715, consistent with the existing
garageShared ambient, intensity and light colour. Four muted rear-view renders
of sd_midnight_clear isolated the white clipping to framebuffer glow. Disabling
prop glows alone did not resolve it. The port skipped the frame-buffer glow inside the garage until 2026-12-20,
when it was traced and the skip removed: the garage reloads game states 0..2 before its front end (app state 5,
"Where the garage runs"), and state 2's load FUN_001BE078 reads the session's `hdrparam0` glow params
(FUN_001C9120, glow.md), so the glow is set up in the garage too; and it is drawn there: the app's frame
FUN_001A2998 calls the views' draw FUN_0051A4C8 (0x1A2AF4) whenever the player list DAT_0061B1E0 exists, the garage's
front-end constructor FUN_00324DC8 creates that list (FUN_00519888 at 0x324FD8; its destructor FUN_003257A8 frees it,
FUN_005198C0 at 0x325868), and the view draw FUN_005116C0 runs the chain (FUN_001CD4B0 at 0x511C18) with one local
player (glow.md "When it runs"). So the game's garage has the frame-buffer glow, and the port's skip contradicts the
code. It was added because the port's glow clipped the car white against the PCSX2 picture, which points at the
glow's inputs (the frame alpha the materials write, GU-128) rather than at the pass; keep the skip until those match,
then drop it and compare again. Tried 2026-12-20 with the cars' `colorwrite rgb` draws keeping the frame alpha
(glow.md): the plate and taillight halos are gone, but the garage with the glow on (sd_midnight_clear, the 350Z, view
2) still showed a strong orange halo over the car's lower rear and a blue-white glow on the floor under it. Its
source was the garage library's room: each garage is a mirrored copy of the room under the floor (prop flag
`reflect`, pass 4) and a mostly transparent floor (`ground`, pass 2; its texture alpha is 3..26 of 128, so with the
prop begin's GREATER 0x2D test most of it does not draw), and the export had put both in the `alpha` pass after the
city, so the mirrored room's full alpha reached the glow. Drawn in their own passes (city.md "Prop passes": the
mirror into phase 4's reflection target, the floor in the opaque phase), the halos are gone and the glow is on in
the garage as in the game. The
floor's own light maps are drawn since 2026-12-21 (city.md "Garage light maps"). The car itself is not mirrored into the target: the car renderer's pass 4
(FUN_002FD818 → FUN_00310BE8, glow.md "Cars") adds only its lights' reflections, which the port draws. The car's own rig there is traced (`lightrig::garage_rig`). How close the picture is now: "The garage against the software
frame" below. The Scion badge and Change Color
prompt now appear. The handling readout now matches 25.7 (flash.md, showroom number formatting).

Buttons 332 and 333 set ShoulderInput. Feed key 52 locally for R2. Keep the
stock stat arrays when activating oktobuy because the timeline otherwise
switches to sample bars. FUN_003341F8 selects the preset sequence by group
and vehicle, using 0x650AE8 and overrides. The caller at 0x33484C consumes
the direction and clears the input. R2 on the stock Scion changed metallic
18 to 19. A native test drive and return retained blackmetallic, $22,000 and
row 1. Buying it then saved [1,19] with $6,000 left.

The native body colours store named list indices for rim chrome, rim inserts,
calipers, neon, nitrous and HUD. Match by name because the movie and decal
tables have different orders. The 350Z test saved red calipers as 2. A separate
run installed neon_white for $250 and vnyl_modern_01 for $1,000, taking the
disposable balance from $21,181 to $19,931. The saved colours included neon 1
and vinyl 348. Check the exact movie debit before updating spent and cash.
Other finishes still need checks across vehicles, including installed and
repurchase status. These optional fields are native only.

For Detail Shop use the all block in decaltextures.txt (2,569 names, matching
the count in decal.pck). Prefer a vehicle-specific suffix, otherwise use the
base name. Check the info and clean image before charging, then render with
default vinyl colours. Vehicle-specific fallback order remains provisional.

### The garage against the software frame (2026-12-21, GU-167)

The supplied Buy Vehicles state (San Diego midnight, stock Scion) was run for 0.25 s in PCSX2's software renderer and
saved. The 512 × 448 frame at FBP 64 was read from GS memory and compared with the port at the same camera, region by
region (port / PS2, mean of RGB):

| Region | Ratio |
|---|---|
| Floor clear of the car | 1.02 to 1.05 |
| Walls | 1.02 to 1.08 |
| Door | 1.02 to 1.05 |
| Bumper / boot lid | 1.10 / 1.16 |
| Tyres | 1.06 to 1.11 (1.27 to 1.33 before the whole-byte modulate, GU-184) |
| Tail lamps | 1.27 to 1.65 (2.0 to 2.3 before the lens fix) |

What made the difference: the light maps, the drop shadow, the trim lift of 0, `colored_glass`'s ALWAYS test (GU-172)
and the lights flag, which the garage holds at 0 while the car stands (FUN_00332090 sets it on the drive-out). Still
unexplained: the flat reflector in the tail lamp reads (97, 40, 40) against (72, 15, 13), a whiter reflection than the
PS2 adds. The environment map itself matches: mean RGB (84, 83, 78) against (82, 81, 76), with the same scenery at the
same place (vu1.md "The environment map").

### Plate lettering in the Detail Shop

In ds_vp_350z_04, choice1 = 1 and choice2 = 2 open Letters. The movie owns horizontal
position (selected3, 1..7) and vertical character selection (selected4, 1..41 from
LicencePlatesLettersNames). The host restores the character row on each position change.
The timeline refreshes txtslot1..7 on update, so both slot1 and slot2 text layers receive
the edited bytes afterwards. Changes rebuild the plate through car_plate and update the
player's __licenseplate__ texture. Back restores the loaded texture. Confirm sends
gotoinstallation, checked against Fortune before saving the slot and set 0 bit 0x11
(FUN_00327D08, menu 0x17). The shipped rows tested were free.

Native 350Z career check with a disposable profile: preview 7EJE542, cancel back to
4DJE542, then confirm 4EKE542. The text on the car matched both menu layers and the
balance stayed at $21,181.

### Detail Shop image decals and badges

FUN_004AF280 slots 1 and 2 index the signed halfwords from config +0x74 and +0x78.
The supplied Scion showroom state had the same 134 big and 89 small entries, in order,
at DAT_00619AD0 +8/+0x10 as logotextures.txt. Resolve movie rows by name and check the
packed texture before composing all fourteen strips through FUN_002C966C's layout.
The 350Z trunk uses the right half of the lowest UV band for masked chrome and the shell
uses the left, confirming rear badge 13 and side badge 12. Windows use 0 and 1.
Side positions 1..10 use 2..11 in menu order. Verify the ordering on other models.

On a disposable native 350Z, installing a front window design wrote index 1 and cost
$200. In another session Back restored the unmarked door. Installing side design 2
and rear badge 75 preserved both strips, reducing $21,181 to $20,881. Views 6, 7, 8,
20 and 21 use the corresponding mcGarage entries. Custom lettering has its own section ("Custom window
lettering").

### Window tint

FUN_002C6678 resolves WindowTintIdx (+0xA3) through FUN_002CC420 (decal.pck +0x8C).
The five windowcolors entries correspond to default, black, red, blue and green.
255 selects FUN_00326D88(x,y,1,out,0) with alpha / 100 at +0xCA..+0xCC.
FUN_002FC880 copies +0x13A0 through FUN_002F7A18 to the intact car window registry.
Apply the byte and half-alpha scale of FUN_003B7AE8 only to the window rig.
This replaces the static export tint. The broken-glass and special +0x281 branches
are separate. A disposable 350Z previewed black and red, cancelled to stock,
then installed blue for $0 and saved index 3. See the custom picker below.

The local Tokyo street reference was refreshed after reviewing the darker rear glass.
The 350Z preset uses wt_default (0.088, 0.088, 0.088, 0.45). Of 14,188 pixels over
threshold, 10,123 were in the rear glass rectangle (519,415)..(760,490).

## GU-167 decal finishes

The Detail Shop uses the opaque (+0x88) and chrome (+0x7C) tables. Resolve the movie name before indexing the texture palette. Chrome copper, for example, has different positions in the two lists. Only car_decal logo materials take this finish. Badge chrome stays separate. The masked reflection uses car_decal_chrome.shadert parameters with the existing environment pass. Exact PS2 reflection parity remains open.

On a copied 350Z profile the red Standard and gold Chrome selections both installed at zero cost. The saved Chrome index was 7 and the balance stayed at $20,981.


### Custom tint and decal pickers

The vehicle movie owns the cursor and confirmation boxes. Read Color1X, Color1Y
and ColorA as bytes. The Color Shop raises ColorPickerPurchased on entering the
editor. Detail Shop debits Fortune and enters choice3 without raising the flag.
Check the pending price against the new balance before updating the car record.
Cancel restores the installed colour and keeps the purchased editor. A second
confirmation installs index 255 at no extra cost.

On the 350Z a $1,000 tint purchase left $20,181. Cancel, reopen and install
saved [105, 56, 65] at the same balance.

### Exhaust and trim colours, and the Paint Shop's rows (2026-12-20)

Nine menus exist (Paint, Windows tinting, Rims Color, Calipers Color, Exhaust Color, Neon, Nitrous Color, Trim, Hud) and
each movie's `UpgradeTypesNames` leaves out the ones its vehicle lacks: 26 of the 93 have the 350Z's eight, 49 have all
nine, the bikes have no calipers and the choppers no glass either. `choice1` is the row in that list, so the menu has to
be found by name, as the game does (FUN_0032BD28). The port took the 350Z's row numbers for every vehicle until this
date, which sold or refused the wrong colours on the others.

| Menu | Name id | Part slot (FUN_004AE5E0) | Index | Custom wheel (FUN_003274A0) | Picker bit (FUN_00327D08) |
|---|---|---|---|---|---|
| Exhaust Color | 0x39 | 0x29 | +0xA7 | +0xBE | 9 |
| Trim | 0x3F | 0x2E | +0xA5 (`ChromeColor`) | +0xB8 | 12 |

Both index the rims' `chromecolors` (FUN_004B5AB8: catalogue +0x150 for slots 0x26, 0x29 and 0x2E). Their wheel keeps
the picker's intensity, as glass, the rims and the HUD do; every other wheel stores 100 (FUN_003271E8). Named colours are
free and the custom one costs $1,000 once. The nitrous names are the catalogue's own (FUN_004AFAC8: `nbc_default`, white,
red, orange, pink, purple, blue, sky, green, lemon, yellow), so `nbc_default` is index 0.

Port: `garage_movie/paint.rs` (`menu`), saved as `chrome` and `custom_chrome` in [trim, exhaust] order and in the config
bytes above; the preview is `WheelPart::Chrome` / `Exhaust`. Checked live on a throw-away Bel Air: gold trim and a blue
exhaust for $0, still there after a reload, then a custom trim for $1,000 (wheel 88, 48, 64; record byte 0x1B7 = 0x10).
The movies of a car, a bike and a chopper are tested for their row order. Not compared with the PS2 game.

A round trip of a filled config through the saved slot (2026-12-20) keeps every field of carconfig.rs that the car uses;
what it drops are wheel positions of colours that are not custom and the finish of the decals' other kind.

### Component colour editors

The same ColorPickerPurchased path applies to rims, rim inserts, calipers,
neon, nitrous and HUD. Keep the vehicle movie status gate, including locked
inserts. Use the custom row by name and the price from the vehicle pack.
Reload the purchased flags when entering the shop. The movie draws the wheel
and the installed car uses the result after the garage reload. For wheel previews keep the loaded uniform for each rim, insert and brake
material. The active row overrides only its part, using the same channel
conversion as a reload. Leaving the row writes the installed values back.
350Z live check: silver to red, cancel to silver, then install bronze.
The stock 350Z movie disables inserts. A vehicle with inserts still needs
a live preview check.

### Neon in the Color Shop

Load the two neon textures in the garage even when the car starts with none.
Preview the current colour using the driving geometry and remove both
dynamic layers for None. On the 350Z the white and red previews changed
the light under the sill, Back removed it, and installation cost $250.
The packs shut the Flashing row (status 6). FUN_00328158 opens it, status 1, while the Neon menu is up and the config's
`NeonIdx` (+0xA4) is not 0. Its rows are the rates 0..5 (`nflash_none`, `_default`, `_1` to `_4`, the table at 0x669920),
free, written to `NeonFlashRate` (+0x9F, part slot 0x2F). Its price box stays blank and its label follows `selected2`,
the row above, in every pack: the movie's own slip. Ported 2026-12-20; checked live on a 350Z: shut without neon, open
once red neon was bought for $250, and rate 5 saved.

The shop also marks the rows of the list being opened, as FUN_0032A098 does for every part slot: 4 ("Installed") for the
fitted colour, 3 for a bought custom editor, else 2. A fitted custom paint marks `custom` in all five paint groups
(FUN_004AF280 part 5 gives no group for it), and the movie opens a marked editor without charging.

### Custom body paint

Resolve Matte, Gloss, Metallic, Pearlescent and ColorShift to PaintType
4, 0, 1, 3 and 2. The purchase bits follow movie order (FUN_00327D08).
Use ColorA for the metallic highlight. FUN_003271E8 passes 100 for the
other paints, calipers, inserts, nitrous, neon and normal decals. It takes
ColorA for glass, HUD, rim chrome and chrome decals.

At 0x328C04 the game reads maxchoicecolor. FUN_004AE158 sets the gradient
count and spaces stops by integer 255 / (count - 1), with the last at 255.
The loop at 0x328C24 writes wheel i to count - 1 - i. Pearlescent uses two
wheels in their original order. Previews use the same PaintJob decoder as
an installed custom save. Check other vehicles and PS2 lighting separately.

### A bike's Detail Shop (2026-12-20)

A bike's movie lists Licence Plate and Vinyls only, so the port finds the first list's rows by name (it took Vinyls as
row 4 before, which shut them on 14 bikes). Their one category, `specificdecals`, has the arrays `SpecialVynilNames` /
`Status` / `Price` (0x64E33C, 0x64EDBC) and is entered with `choice3` 1 at once. FUN_0032B5F8 shows a space (0x64CF74)
for every vinyl's name, on cars too. The `kwz_cop_98` movie lists Checkers without arrays and spells one colour `yelow`,
which is no colour of the list: both rows stay shut.

Checked live on a Ninja: `vnyl_modern_22_ninja_03` bought for $1,000, drawn and saved. Tests resolve every vinyl and
plate of the 93 movies. Not compared with the PS2 game.

### Vinyl colour editor

The Detail Shop uses ColorVynilsNames. FUN_0032B404 through 0x32B524
assigns the named first channel and pairs white with white, black with
black, red with yellow, blue with red, green with blue, yellow with green.
Default restores the design palette. Custom reads Color1X/Y/A then
Color2X/Y/A. Flash key 50 is L2. Key 52 is R2 while the picker owns input.
Recolour the clean image on changes and restore the installed image on
cancel. The current garage camera can obscure the side graphic.

350Z Modern 01 resolved to design 348. Red and yellow saved indices 2 and 9.
The $500 editor reopened as Purchased at $19,481. A second installation
saved both custom triples [64,39,100] and [64,88,100] without a debit.

### Applying saved dimensions

Use the same saved slot when loading the player tune, selecting mesh groups
and choosing the rear bumper for exhaust outlets. WheelSettings uses the
FUN_004AF978 diameter rules. Resize tyres and rims around their own centres
from the stock vehicle dimensions, as on the existing opponent path.
Preserving model selectors does not yet swap rim, brake or tyre models.

### Wheel dimension menus

Visual Shop uses WheelUpgradesNames to select both, front or rear axles.
Resolve WheelDimensionNames against the movie rows. FUN_004AE5E0 cases
24, 25, 26 and 31 write RimSize, TireProfile, TireWidth and RideHeight
per axle. Name tables at 0x6699C8, 0x669820, 0x669BD8 and 0x669B08
explain the stored values. The rim case adds 12 to its table index.
Support free entries and respect disabled rows. The All Wheels camera
is interim. The preview resizes wheel geometry. Ride height and physics
change on install through the car reload.

350Z offscreen check: 15 to 20 inch preview, 20 saved on both axles.
Rear Dimensions then saved height 7 with front 0. Balance stayed $21,181.
Paid variants and the front-only branch need further vehicle checks.

### Swappable rims

The shared rim.ppf library contains 183 nonempty slots. Use the index in
customwheels.txt rims, ignoring semicolon comments. Index 136 is the
350Z stock wheel (physical slot 143). Use matrix 0 for the rim and 1
for the spinner insert (FUN_00304278). There are eight inserts in the
export. Mount on the stock axle transforms before the vehicle groups
wheel and spinner meshes. Missing files leave installed stock meshes
available and disable the corresponding shop purchase.

Shop price and status come from RimsPrice and RimsStatus. Record group
8 starts at +0x175, with one bit per RimMdlIdx. Vehicle versions use the
shared ownership bits but store their installed model at +0x1C. The Visual Shop uses a temporary rim override when selected3 changes
within Rims. Keep the installed model in the slot for cancellation and
consume the override after loading. The confirmation box keeps the current
preview. The shared purchase path alone writes ownership and money.

Hidden 350Z check with a copied career save: preview Creed (87), back out,
then select again and buy. Balance stayed at $21,181 until confirmation
and fell to $20,701. Each change reloads the garage scene, so seamless
switching remains. Checked live 2026-12-20: a Ninja's `whl_rm_pm_eldrdo` ($140) and the Davin Revolution 4.2 with its
insert on a Viper (through the save; the career still locks it).

### Tyre designs

Resolve TiresNames against the tires group in vehicle/customdata/customwheels.txt.
The Visual Shop movie places Falken second, but its zero-based TireMdlIdx
is 6. Prices and availability come from TiresPrice and TiresStatus. Store
the model in the slot at +0x1D and ownership in record group 7 at
+0x1B4 + (model >> 3), bit (model & 7).

CarConfig.TyreSlot selects tire.ppf model * 8 + profile per axle. Slots
0..87 cover eleven designs and eight profiles. As in the stock exporter
(draw 0x2F864C), centre each mesh before applying width and diameter.
Use the stock rim hub to avoid carrying the old tyre centre offset into
the new design. Keep the stock tyre set if either axle fails to load.

Bikes (2026-12-20): FUN_004B5AB8 slot 7 looks a name up in `tires`, then in `biketires` (five street and five chopper
tyres), and FUN_004AE5E0 slot 7 writes the index to both `TireMdlIdx` (+0x1D) and `BikeTireMdlIdx` (+0x1E). The fitted
name on a bike comes from +0x1E (FUN_004AF280 slot 7) and the record bits are the cars'. Both wheels use tire.ppf slot
88 + index. Checked live on a Ninja: `whl_tire_streetbike_b` bought for $125 and saved. Not compared with the PS2 game.

Wheels is the only row of the Visual Shop on 27 vehicles (Viper, SLR, Murcielago, ...) and the second on the rest, so the
port finds the menu by its name. Until 2026-12-20 it took row 2, and those 27 could change nothing. Checked live on a
Viper: Oxygene rims bought for $600 and saved. The camera stays on the wheel while a preview loads.

Hidden 350Z check, profile 6 on both axles: Red Line selected slot 22.
Back restored the stock wheels and $21,181 balance. Confirming on re-entry
installed the design for $125, leaving $21,056 and model 2 in the save.
A separate Falken purchase selected slot 54, saving model 6. The two saves recorded ownership at +0x1B4 with masks 0x04 and 0x40 respectively.

### First showroom entry

Career BuyACar uses CareerContinue. On state 7 with no garage slots, use
showroom record 0 (FUN_003496C8, DAT_006F2CF0 = 1, DAT_006179B5 = 1,
see frontend.md). Resolve ShowRoomNames[0] before loading the garage so
the camera and toplevel.pck have a car. Reuse the movie's showroom entry
at selected2 = 1. This is a host adaptation. Returning test drives retain
their own row. The preview has no owned slot until confirmation.

Hidden release verification with disposable profiles: first entry after
skipping Sgameint and repeat entry with an empty saved garage both showed
the Scion tC at $16,000 with $22,000 available. Buying it opened the
garage at slot 0 with $6,000. The initial run lacked Tcustom. After restoring it,
the first showroom preview was loading the same stock car twice. Reuse the
loaded first model when the slot is empty and there is no other preview
or test-drive colour. This avoids losing Accept during a second transition.

## Drive-out (FUN_00332090 and FUN_003375C0's states, traced and ported 2026-12-20)

The garage's vehicle state is +0x734 (0 idle). +0x714[+0x72C] is the shown car's record (+4 its car sim, +8 its render
object). In state 0 the render object's lights flag +0x1C0 is written 0 each update, so pop-up headlights stay down.

- **Start** FUN_00332090, from a held confirmation (FUN_00333A48: timer +0x7CC past 0.5) or FUN_00335140 (0x3352C0):
  FUN_00326228(0.6, garage, 10, 1) starts a camera move of +0x92C = 0.6 s; the end time +0x738 = clock DAT_0070E524 +
  +0x92C; car-sim throttle +0x70 = 1 and handbrake +0x78 = 1; state 2; the stream `Stream:garage/%s` by the car's
  class name (DAT_00619A40) plays; render +0x1C0 = 1; the movie's `oktobuy` = 0.
- **State 2** (burn-out): the aero flag +0x7C0 = 1, throttle and handbrake held at 1. At the end time: end = clock + 0.65,
  nitro (car sim +0x180) +0x12 = 2 and FUN_002DA940(nitro, 0), handbrake 0, state 3.
- **State 3** (leaving under nitro): aero 1, throttle 1. At the end time DAT_006179C4 = 0 and state 4.
- **State 4** waits (DAT_006179C4 += dt) on FUN_003373B0, which is the controller check, not a load: the pad slot of
  FUN_004B71D0(0); after more than 16 frames with its state DAT_006BB574[slot · 0x70] not 4 (connected) it sets the lost
  flag +0x1C8B (count +0x1C87), and a reconnection clears both and reapplies the menu view (FUN_0032D4B8(…, 1)). So
  the car leaves and the next one follows at once unless the pad is out (traced 2026-12-20; the PC has no such pause,
  GU-150). **State 5** places the car, swaps the two car records
  (+0x72C ^= 1) and loads the next car's configuration. The new car starts 2 m up and is stepped 60 times, then
  FUN_00326228(0.6, garage, 10, 1) brings the camera back to the overview; state 0.

It runs whenever the shown car changes: a row held for more than 0.5 s (FUN_00333A48), leaving the showroom, a delete
or a sale. Buying the shown car keeps it (FUN_00334E80 starts none). Cameras: state 2 runs only the move to the overview
(FUN_00332B58); state 3 (FUN_00326430) leaves the eye and closes the target 15 % a frame on the point 1 m over the car.
While +0x734 is not 0 the movie's rows are shut (FUN_00335068).

Port: `garage::DriveOut`, `GarageCamera::follow`, `Car::garage_nitro`, `App::preview_vehicle`. Accept and Back are
ignored during it, and the row selected at its end is the one loaded. The leaving car's
`garage/<class>` stream plays in the speech slot, in mix group 2 (`Player Car`) without the beep (FUN_002058B0 then
FUN_00205A20(mgr, 1, 2); `Speech::garage_drive_out`); audio exported before 2026-12-20 lacks its name. Since 2026-12-21 the next car loads in the
background (`App::begin_background_load`): the whole game load runs on its thread with a copy of the city
(`Game::clone_city`) while the garage keeps updating and drawing. Once loaded it swaps in through the quiet load's
path, with no loading screen and no state teardown, and keeps the city's model, as the game swaps the car in place in
state 5. A load in another world still takes the loading screen. Interim (port-only): a car is a whole game load
rather than the game's car-only swap, so shared state the load touches (the `rand()` draws) may interleave with the
running garage's. Checked 2026-12-21 through the control channel in a disposable career (showroom, Scion → Eclipse):
the drive-out, the background load and the swap within a second, the city kept, no loading screen in the frames. Seen live in San Diego (Bel Air, Scion tC); not compared with the PS2 game.


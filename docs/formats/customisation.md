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
+0x12F6 / +0x12F7, `m_brakeRotorSizes_0/1` f32 +0x12F8 / +0x12FC, `m_hasXenonHeadlights` bool +0x11ED.

## Garage

- `tune/garage/<vp>.mcgarage` (`mcGarage`): per-car camera positions for each customisation view, pairs
  `Look<Part>` / `<Part>Camera` (vec3, car space): FrontBumper, SidePanel, RearBumper, Spoiler, Hood, Tires,
  FrontWindow, RearWindow, DoorDecals, Vinyl, LicensePlate, RearPanel, FrontWheels, AllWheels, … (the names are
  built at run time; registration not traced).
- `tune/garage/garage.garageshared` (`garageShared`, FUN_00338C48): `OverviewSpot` vec3 +0x4C, `OverviewLookatSpot`
  vec3 +0x58, `CarSpot<city>` vec3 and `CarAngle<city>` f32 per city (where the car stands in each city's garage),
  `Ambient Color` +0x8C, `Light Intensity` +0x90, `Light Color` +0x94, `Camera Transition Time` +0x64,
  `CameraFOV` +0x68 (f32; spaces in names are dropped by the registry).

## Prices

Performance-upgrade prices (`ExhaustUpgradePrice`, `HeadersUpgradePrice`, … `TiresUpgradePrice`) and part names
(`NamesNitrous`, `NamesGearKits`, …) are keys in each car's front-end pack `flash/ms_vp_<car>.pck` (read by the
garage UI, FUN_0032DD20 / FUN_0032E2C0): decoding them belongs to the Flash packs (F-90 / X-15). Reward cash values
are in `definitions.rewards` (progress.md).

## Not customisation

`tune/audio/city/<city>.colors` (`ColorTable { NumColors n RGB r g b … }`) sits with `.walladata` /
`.citywallatune` in the audio folder: an audio colour table, tracked with the audio items.

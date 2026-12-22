# Engine map — boot, main loop, resource loading

Findings from the PAL executable `SLES_537.17` (one PT_LOAD at `0x1A0000`, image + BSS end `0x715D3C`).
Addresses are EE virtual addresses. Names we assign are in `docs/engine/symbols.csv` and applied to the
local Ghidra project with `tools/ghidra/apply-names.ps1`. No decompiled code is kept in the repo.

## Boot

| Address | Name | What it does |
|---|---|---|
| `0x1A0008` | `entry` | crt0: clears BSS `0x677080..0x715D3C`, sets up the thread/heap (`0x1A01F8` = argument block), calls `main` |
| `0x398320` | `main` | clears the scratchpad (`0x70000000`, 16 KB), stores argc/argv, calls `App_Main` |
| `0x1A0CF0` | `App_Main` | memory arena (`0x3AFBA0`: size-class pools 8..64 bytes) and allocator hooks, args, then `Game_Main` |
| `0x1A0DB0` | `Game_Main` | init (below), `Game_Loop`, shutdown |

`Game_Main` init order (selected): IOP modules (`ioprp280.img`, DNAS), file system with mounts
`cdrom0:\assets.dat` and `cdrom0:\texture.dat` (a dev path `T:\mc3\assets` remains), language (`flash`/`flashj`),
`Resource_InitManagers` (`0x3B2F30`), render/GS setup, app object (`0x1A1148`, 0x2C bytes),
`App_Init` (`0x1A12D0`), then `Game_Loop`.

## Main loop — `Game_Loop` (`0x1A23A8`)

A state machine on the app state object (`DAT_00619958`, created by FUN_001A5180, vtable 0x623808; field `+4` =
state). **Requests:** vt+0x0C queues a request code (1..0x19) in a 10-entry ring (+0x0C.., read index +0x38, count
+0x3C); vt+0x10 (FUN_001A5340, called each frame at the top of the loop) drains it, dispatching each code to its
handler (1 → FUN_001A73D0 when in state 2/3/6, 2 → FUN_001A74C8, 3 → FUN_001A7590 in state 2/3, 4 → FUN_001A7670,
5 → FUN_001A76A0, 6/7 → FUN_001A76C0, 8 → FUN_001A5048, 9 → FUN_001A76E8, 0xA..0x19 → FUN_001A7790..FUN_001A7C80;
0 and 0xC hang). Handlers enter a **state** through FUN_001A55D0(state), which runs the state's enter function and
stores the state:

| State | Enter | Per frame in `Game_Loop` | Confirmed behaviour |
|---|---|---|---|
| 1 | FUN_001A56D0 | nothing | idle / between states |
| 2 | FUN_001A5700 | `App_UpdateInput`, `App_UpdateStub`, `App_UpdateWorld`, `App_Draw`, `App_PostDraw`, catch-up steps (+10) | world, entered with FUN_001A3AA8(app, 0): live play, free roam and races alike; requests 6 LoadRace / 7 ResetRace (FUN_001A76C0; the arcade's GO, Restart, Next Race, the garage's way back); its enter reloads what changed (FUN_001A6798) and starts the replay recorder (FUN_001BB188) |
| 3 | FUN_001A5918 | as 2, plus a frame-rate limit (sleeps the rest of the step) | **replay playback** (corrected 2026-12-07): entered with FUN_001A3AA8(app, 1) and the race session (DAT_00617ADC); its enter FUN_001BB0B8 restores the recorded seed (FUN_001BECA0) and the players' recorded input; the HUD draws no elements in it (FUN_002721E8) |
| 4 | FUN_001A5A28 | the movie object (FUN_00364748) plays; requests 0x11 when it reports done (+0x405) | PSS movie playback (`cdrom1:/video/%s`, `mpeg.Play()` logs) |
| 5 | FUN_001A6470 | FUN_001A3148: world/cars/city update without input, then draw | **post-race / transition**: requested (0x12) by the race-end path ("Racers at end of race (ChooseGarage)", FUN_00353F38) and by the career code after a movie (0x4C0158); no input |
| 6 | FUN_001A6050 | `App_UpdateInput` + FUN_001A3530: input, race manager (DAT_00618AE0), city, then draw | **the race editor** (corrected 2026-12-14): requested (0x15 LoadRaceEditor, FUN_001A7C28) by front-end code (0x31A778, 0x358384, 0x35C138); its enter sets up the editor's user race (FUN_00315FE0) with DAT_00619B00 = 4 and compares the requested city/time/weather with the loaded one |
| 7 | FUN_001A5B08 | FUN_001A32B0: car + city update and a bounding box around the car (FUN_0044BDE0), then draw | **front end**: request 0x16 follows the boot movies (0x11 handler: rockstar → sdlogo → mc3intro → 0x16); the menus with the player's car shown (0x14 also enters it) |
| 8 | FUN_001A6760 | not handled by `Game_Loop` (its default branch hangs) | selects front-end screen 0 (request 0x19, from 0x3F18F0); unused on PS2 as a loop state |

- Frame time from the EE `Count` register at 294.912 MHz (`3.390842e-09` s per tick); fades and timers use
  1/30 s steps (`0.033333335`).
- `App_UpdateInput` (`0x1A28A8`): pad manager (`DAT_00619DB8`) poll; race session update (`DAT_00614514`).
- `App_UpdateWorld` (`0x1A3780`): audio volume, then (when not paused) the subsystem updates — world, cars,
  traffic, peds, particles, camera, city (`FUN_00257668(city)`), HUD.
- `App_Draw` (`0x1A2998`): fades, screen overlays, front end/garage/HUD draws, frame counter.

## Level loading — `Level_Load` (`0x1A8E70`)

Builds `$/resources/city/<city>_<time>_<weather>` (tables at `0x619B48` / `0x619B58`), loads the city
`.pck` with `Pck_Load(path, 0x43, &base, &size)` and fixes it up with `City_Fixup` (`0x259440`), then the
boundary file `<city>_bnd` (`Pck_Load(..., 9, ...)`, fixup `0x2C2988`), props, traffic and so on.
The streamed texture pack (`.ppf`) is opened alongside with stream index `0x7B` (= 123, the pack number
seen in city texture stream refs).

## Resource files: load in place, fix up by class

`Pck_Load` (`0x430CA8`) reads a 0x80-byte header `{ u32 base, u32 version, u32 1, u32 size, ... }`, checks
the version against the caller's (city 0x43, boundary 9), allocates `size` bytes (0x80-aligned) and reads
the file. Nothing is relocated yet.

The caller pushes a **fixup context** `{ loaded, delta = loaded - base, size, previous }` onto a global
stack (`DAT_0070E570`) and calls the root class's **fixup constructor** `Class_Fixup(obj, ctx)`. Each
fixup constructor:

1. writes the real vtable over the first word (the file's "type tag" there is a placeholder from the
   packing tool, e.g. `0x007A1EF8`; it never appears in the executable);
2. adds `ctx.delta` to each non-null pointer field;
3. calls the fixup constructors of embedded/pointed-to objects whose class is known statically;
4. hands **polymorphic** pointer fields to a fixup manager.

### Fixup managers — `Resource_InitManagers` (`0x3B2F30`)

`DAT_00618938` points at eight managers created at boot; the active ones are also cached in globals while
a file is being fixed up:

| Slot | Constructor | Vtable | Role (as used) |
|---|---|---|---|
| 0 | `0x2A8680` | `0x626D80` | **base resource manager** (`DAT_0070E578`): vt+0x0C FUN_002A86C8 loads a resource by name, vt+0x10 FUN_002A9E78 relocates a pointer and fixes the object up (FUN_002A9CC8); manager 5 derives from it |
| 1 | `0x2AF8F0` | `0x626DD8` | **simple shaders + texture dictionaries** (`DAT_00615E48`, used by the city fixup): vt+0x14 FUN_002AF998 switches on `+4 & 0x7F`: 0 = `Shader_FixupSimple`, 1 = `Shader_FixupLayered`, 2 = FUN_002B5B08 (the city **tint** shaders, tag 0x007A1FC8, ID 2); vt+0x18 = `TexDict_Fixup` |
| 2 | `0x2BA110` | | the **texture library** (`DAT_0070E56C`): vt+0x0C looks a texture up by name (`vp_shadow.tex`, `fx_car_neon_glow`), FUN_002B66F0 resolves bindings, FUN_002B5E20 makes runtime textures |
| 3 | `0x2AF768` | `0x635CB0` | a second **shader-class table** (same base as 1): vt+0x14 FUN_00597E28 dispatches IDs below 21 through a jump table (base fixup `0x2AFED0`); vt+0x18 = `TexDict_Fixup` |
| 4 | `0x596240` | `0x635C70` | polymorphic **texture references**: vfn `+0x24` = `0x2BA6C8` (named `Geometry_FixupPoly` in the symbols; it is not geometry), switch on byte `+4`: 0 = image (vtable 0x627280; four 12-byte level slots at +0x48, data pointer +0x78, level count +0x86); 1 = no fixup; 2 = **named binding** (vtable 0x627040: `+8` name, `+0xC` texture, resolved through the texture library; the packed tag 0x007A1260 objects); 3 = **runtime texture** (vtable 0x626FC8: a binding whose texture is made by FUN_002B5E20 from the u16 pair at +0x10, e.g. the car trim texture) |
| 5 | `0x3B3568` | `0x62E510` | **on-demand file references** (`DAT_0061893C`, derives from 0): vt+0x0C FUN_003B35E8 loads `<dir>/<name>` with `Pck_LoadFile(…, 0x16)` when its bitset allows the index (special name `__wheelMod__` uses the given path), pushes a fixup context and fixes the file up (FUN_002A9DD0); otherwise falls back to the base loader |
| 6 | `0x3B37C0` | `0x62E528` | polymorphic **shaders**: vfn `+0x14` = `0x3B47B0`, switch on `u32 +4 & 0x7F` |
| 7 | `0x3B5C28` | | VU1 microcode registry (`FUN_002AEA70(name, program)`) |

### Shader classes (type ID = `u32 +4 & 0x7F`)

The real dispatch key is the **type-ID byte at `+4`**, not the tag word. `Shader_FixupPoly` maps 62 IDs to a
base fixup (`0x2AFED0` simple, `0x2B29B8` layered, `0x3C3D08` / `0x3C3D80` / `0x3C3DE8` / `0x3C3E50` /
`0x3C3EC8` variants) and a vtable. City examples:

| ID | Seen as (`+4`) | Base fixup | Vtable | Template (by pass layout) |
|---|---|---|---|---|
| 0x00 | `0x00000000` | `0x2AFED0` | base | single texture (`city_facade`-style) |
| 0x02 | `0x02430002` / `0x03428002` | not in the manager-6 switch; fixed up by **manager 1** (ID 2 → FUN_002B5B08) | | tint |
| 0x10 | `0x07808010` | `0x2B29B8` | `0x62F310` | `city_window` (base + window layer on texsrc 1) |
| 0x11 | `0x07020011` | `0x2B29B8` | `0x62F2B8` | `city_road` (base + scaled detail layer) |
| 0x14 | `0x00000014` | `0x2B29B8` | `0x62F578` | |

The upper bits of `+4` are per-instance flags (pass count, layer layout).

**IDs are implementation classes, not templates.** Shader instances in car, garage, prop, fx and model packs keep
the template name at +0x28 next to the type byte at +4, which gives the mapping below (scanned: every `vp_*` pack,
props, fx, models, geometry, peds, riders, Atlanta midnight). Several templates share a class (ID 1 is the generic
single-pass lit class; 0x10 serves both `chrome` and `city_window`, two-layer classes). The `Shader_FixupPoly` switch
(0x3B47B0) handles exactly 62 IDs: 0, 1, 0x04-0x15, 0x18-0x40, 0x42.

| ID | Templates seen with it |
|---|---|
| 0x00 | city single-texture shaders (`city_facade`-style) |
| 0x01 | black_matte, city_specular, city_specular_prop, garage_car_*, garage_lightmap_subtract*, lit_textured_damage, moon, rider_stealth, road_reflector, water, wheel_inner |
| 0x04 | carpaint |
| 0x06 / 0x07 | car_decal / car_decal_chrome |
| 0x08 | emissive_taillight, player_taillight |
| 0x09 | emissive_brakelight, player_brakelight |
| 0x0A | emissive_thirdbrakelight |
| 0x0B | emissive_reverselight, player_reverselight |
| 0x0C | emissive_headlight |
| 0x0D | car_window |
| 0x0E | colored_glass |
| 0x0F | drop_shadow |
| 0x10 | chrome, city_window |
| 0x11 | exhaust_chrome, city_road |
| 0x12 | masked_chrome |
| 0x13 | city_flarebg, city_flarelightmap (city and props: manager 3, vtable 0x635B68, draw FUN_005971C0, GU-189: city.md "Turning cards") |
| 0x14 | city_texanimation (manager 3, vtable 0x635B10, bind FUN_00597958, GU-189) |
| 0x19 | more_chrome_wheel_hi_lod |
| 0x20 | default_shiny |
| 0x21 | carbon_fiber |
| 0x24 | rubber |
| 0x25 / 0x26 | emissive_coplight_pass1 / _pass2 |
| 0x28 / 0x29 | aa_trim / aa_chrome |
| 0x2A | lit_textured |
| 0x2C | lit_textured_bike_forks |
| 0x36 | rider_chrome |
| 0x3D | distort |
| 0x3E | carpaint_novinyl |
| 0x40 | sprocket |
| 0x42 | licenseplate |

City shader instances carry only the ID (no template pointer). A census of every `resources/city/*.pck` (all four
cities x nine variants, the 18 material tables each) finds only six (type tag, ID) pairs: 0x7A1EF8 / 0 (single
texture, 71,010), 0x7A1FC8 / 2 (tint; ID 2 is not in the manager-6 switch, manager 1 fixes these up, 33,624),
0x7B2318 / 0x10 (window, 45,162), 0x7B22B8 / 0x11 (detail, 12,735), 0x7A1F58 / 1 (named water / road reflector,
666) and 0x7B21F8 / 0x14 (369). So **no shipped data** (cars, garages, props, fx, models, geometry, peds, riders,
decals, cities) uses 0x05, 0x15, 0x18, 0x1A-0x1F, 0x22, 0x23, 0x27, 0x2B, 0x2D-0x35, 0x37-0x3C or 0x3F: the
executable keeps cases for shader classes the disc never instantiates.

### Shader templates — `shaderlib/*.shadert`

The executable names a template library, `$/shaderlib` (145 `.shadert` text files in ASSETS.DAT, city ones
in `shaderlib/city/`). Each lists its inputs and, per platform (`#if PS2` / `#else`), its passes:
`texture %n`, `texsrc` (UV set), `texgen` (passthru / reflect), `texcombine`, `ps2blend A B C D FIX`
(`(A - B) * C + D`), `d3dblend`, `basecolor`, `alphablend`, `colorwrite`, `ps2microcode <VU program>`.
They are the authoritative description of how each material renders, for both PS2 and the PC/Xbox build.
City examples are summarised in `docs/formats/city.md`.

## Next

- Map the car/physics update called from `App_UpdateWorld` and the pad manager (input mapping for the port).
- Follow `City_Fixup` fields to name the remaining city structures (`+0x0C` instance table, `+0x10`, `+0x18`).

## Frame time and randomness (X-24)

**Frame step (FUN_00433440, once per frame):** measured = (Count − last) · 3.390842e-09 s (EE Count at 294.912 MHz).
With the quantise flag DAT_00618E4E (off by default) it is rounded up to 1/60, 1/30, 1/20 or 1/15 s. It is clamped
to [DAT_00618E38 = 0.0001, DAT_00618E34 = 0.1] and scaled by DAT_00618E50 (1.0). The simulation step
DAT_00618E20 is that value, except that it is capped at the fixed step DAT_00618E30 = 1/60 s (a shorter frame keeps
its own length and sets DAT_00618E40); the state-2/3 main loop then runs one extra App_UpdateInput /
App_UpdateStub / App_UpdateWorld / App_PostDraw pass (no App_Draw) when the byte DAT_00619958 +10 is set, which takes
its own frame step from FUN_00433440 again (Game_Loop 0x1A23A8; traced 2026-12-06). Only app request 5 sets that byte (FUN_001A5340 →
FUN_001A76A0, state 3 only) and no code posts a constant 5 through the app's vt+0x0C (FUN_001A5278; request 4
clears it), so on the PS2 the extra pass does not run: one world update per frame, a slow frame simply runs slow. Game time
DAT_0070E524 accumulates the step, DAT_00618E28 = 1/step, and DAT_00618E3C counts frames. When the replay flags
are set, the step is recorded (FUN_00430350) or played back (FUN_0042FE60) so replays reproduce the same steps
(DAT_00618E4D stores it as a 16-bit fraction of a second). The engine's 60 Hz fixed-step accumulator (E-04) gives
the same 1/60 s steps.

**Random numbers:** one generator, the MSVC `rand()` LCG `seed = seed·0x343FD + 0x269EC3`,
value `(seed >> 16) & 0x7FFF`, inlined everywhere, on two independent seed words:

| Seed | Used by |
|---|---|
| DAT_006D5550 | simulation and sound: engine vibration jitter (0x262F64), wheel surface bumps (0x268860), car wrapper (0x2C4CDC..), audio warble, effects (56 readers) |
| DAT_006D5558 | `rand()`: load-screen clip (0x1AC3D0), race and menu choices (67 readers) |

Both start at 0 (BSS) and FUN at 0x41D5A4 resets both to 1. The random-race generator seeds DAT_006D5558 with the
frame counter DAT_00618E3C (0x316DC4), so a generated race follows from the frame it was made on; nothing seeds
from a clock. The replay recorder replaces DAT_006D5550: FUN_001BED30 sets it to one of its own steps, `(step >> 16) & 0x7FFF`,
and stores that as the replay's seed; FUN_001BECA0 restores it for playback (from FUN_001BB0B8, the play state 3
enter FUN_001A5918). Every race load creates the recorder (FUN_001A9C38 at 0x1AA270 → FUN_001BAE50 → DAT_00614514),
and the play state 2 enter FUN_001A5700 starts it (FUN_001BB188) before the session start FUN_001A3AA8, so each race
starts from a 15-bit reseed (ported: `engine_sound::replay_reseed`). The engine keeps the two streams separate, each one global
as in the game and starting at 1 (`engine_sound::Lcg::default()` for the simulation stream, `sound::GameRand::shared()`
for `rand()`); private seeds (`Lcg::new`, `GameRand::new`) are for tests and the load-screen pick.

Request codes → states (handlers FUN_001A73D0..FUN_001A7C80): 0x0E → 3; 0x10 → 4 (movie); 0x11 → after a movie:
next of rockstar / sdlogo / mc3intro, then 0x16; 0x12 → 5; 0x14, 0x16 → 7; 0x15 → 6; 0x19 → 8; 6, 7 → 2;
9 / 0xA / 0xB / 0xD → front-end screen 3 / 1 / 2 / 0 then state 2; 0x0F re-requests 1; 1-5 pause/resume flags
(+8 .. +10) and car/audio pause; 0x13 closes screen 4 and continues by game mode (DAT_00619B00).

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

A state machine on the app state object (`DAT_00619958`, field `+4` = state, vtable `+0x0C` = SetState):

| State | Meaning (guessed from the calls; to confirm) | Per frame |
|---|---|---|
| 1 | idle / transition | nothing |
| 2, 3 | in game (3 = race, frame-timed) | `App_UpdateInput`, `App_UpdateStub`, `App_UpdateWorld`, then `App_Draw`, `App_PostDraw`; optional catch-up sub-steps |
| 4 | ? (switches to state 0x11 when its object finishes) | |
| 5 | likely front end | front-end update + draw |
| 6, 7 | likely garage / showroom screens | update + draw |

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
| 0 | `0x2A8680` | | |
| 1 | `0x2AF8F0` | `0x626DD8` | |
| 2 | `0x2BA110` | | |
| 3 | `0x2AF768` | `0x635CB0` | texture-ish objects (`DAT_00615E48` in city fixup) |
| 4 | `0x596240` | `0x635C70` | polymorphic **geometry** objects: vfn `+0x24` = `0x2BA6C8`, switch on byte `+4` (0..3) |
| 5 | `0x3B3568` | `0x62E510` | |
| 6 | `0x3B37C0` | `0x62E528` | polymorphic **shaders**: vfn `+0x14` = `0x3B47B0`, switch on `u32 +4 & 0x7F` |
| 7 | `0x3B5C28` | | VU1 microcode registry (`FUN_002AEA70(name, program)`) |

### Shader classes (type ID = `u32 +4 & 0x7F`)

The real dispatch key is the **type-ID byte at `+4`**, not the tag word. `Shader_FixupPoly` maps 62 IDs to a
base fixup (`0x2AFED0` simple, `0x2B29B8` layered, `0x3C3D08` / `0x3C3D80` / `0x3C3DE8` / `0x3C3E50` /
`0x3C3EC8` variants) and a vtable. City examples:

| ID | Seen as (`+4`) | Base fixup | Vtable | Template (by pass layout) |
|---|---|---|---|---|
| 0x00 | `0x00000000` | `0x2AFED0` | base | single texture (`city_facade`-style) |
| (0x02) | `0x02430002` / `0x03428002` | not in the shader switch (cases 2/3 hang); likely fixed up by manager 4 (byte 2 -> `0x2B6DC0`) | | |
| 0x10 | `0x07808010` | `0x2B29B8` | `0x62F310` | `city_window` (base + window layer on texsrc 1) |
| 0x11 | `0x07020011` | `0x2B29B8` | `0x62F2B8` | `city_road` (base + scaled detail layer) |
| 0x14 | `0x00000014` | `0x2B29B8` | `0x62F578` | |

The upper bits of `+4` are per-instance flags (pass count, layer layout).

### Shader templates — `shaderlib/*.shadert`

The executable names a template library, `$/shaderlib` (145 `.shadert` text files in ASSETS.DAT, city ones
in `shaderlib/city/`). Each lists its inputs and, per platform (`#if PS2` / `#else`), its passes:
`texture %n`, `texsrc` (UV set), `texgen` (passthru / reflect), `texcombine`, `ps2blend A B C D FIX`
(`(A - B) * C + D`), `d3dblend`, `basecolor`, `alphablend`, `colorwrite`, `ps2microcode <VU program>`.
They are the authoritative description of how each material renders, for both PS2 and the PC/Xbox build.
City examples are summarised in `docs/formats/city.md`.

## Next

- Name the shader IDs from the templates (match pass layouts and microcode names to classes).
- Map the car/physics update called from `App_UpdateWorld` and the pad manager (input mapping for the port).
- Follow `City_Fixup` fields to name the remaining city structures (`+0x0C` instance table, `+0x10`, `+0x18`).

## Frame time and randomness (X-24)

**Frame step (FUN_00433440, once per frame):** measured = (Count − last) · 3.390842e-09 s (EE Count at 294.912 MHz).
With the quantise flag DAT_00618E4E (off by default) it is rounded up to 1/60, 1/30, 1/20 or 1/15 s. It is clamped
to [DAT_00618E38 = 0.0001, DAT_00618E34 = 0.1] and scaled by DAT_00618E50 (1.0). The simulation step
DAT_00618E20 is that value, except that it is capped at the fixed step DAT_00618E30 = 1/60 s (a shorter frame keeps
its own length and sets DAT_00618E40); the state-2/3 main loop adds catch-up sub-steps for the remainder. Game time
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
from a clock. The engine keeps the two streams separate (`engine_sound::Lcg` for the simulation stream,
`sound::GameRand` for `rand()`).

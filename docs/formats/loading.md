# Streaming and loading screens (E-05 scope, traced 2026-12-13)

Read-only scoping, 2026-12-13. Decompiles in `ghidra/out/e05_*.c` (stream, mgr, lvl, pool, ls, ls2, ls3, ab138).

## 1. Streaming in the game

### The stream manager ("pager")

There are no streaming zones, sections or distance rings for the city. F-39 (city.md "Streaming") already shows
that everything is resident in the city `.pck` except texture levels. The generic resource streamer below pages
64 KB-class slots of `.ppf` packs on demand at bind time.

| Piece | Address | What it does |
|---|---|---|
| Manager singleton | DAT_0070E574 (0x2104 bytes; creator 0x42E9A0 → FUN_0042AF78) | Constructor makes two semaphores and starts the **reader thread** FUN_0042B618 → FUN_0042B818 (FUN_00398B38 = CreateThread + StartThread, 0x2000 stack, priority 7). |
| Pack table | DAT_00714CC0[pack] | Open stream packs. FUN_0042CC80(path, pack) reads the `pf05` header and index (FUN_0042CFE0: count, per-slot sector / size words at +0x10, loaded-slot pointers at +0x0C). Level_Load (0x1A8E70) opens `<city>_midnight_<weather>.ppf` as pack 123 through FUN_0042E8D8. Other opens: 0x28D444, 0x2CAE08.. (car packs, 7 calls). |
| Request | FUN_0042CC30(ref) → FUN_0042CA40(weight f12, pack, priority, ref) | If the slot is loaded (and its flag 0x400 is clear), it fixes up the reference (`*ref = slot + offset`), stamps the slot with the frame counter DAT_00618D04 and returns 1. Otherwise it queues once per frame via FUN_0042AAA8 and returns 0. The caller then draws the fallback, which for city textures is the 16 × 16 thumbnail. The callers load the weight and priority from the globals DAT_00618D1C / DAT_00618D18. Untraced: who sets those globals. A set DAT_00618D08 bit 0 lowers the priority by 2. |
| Request queue | DAT_00714358 count, entries of 12 bytes at 0x714360 | At most **200 requests per frame**; FUN_0042AAA8 drops the rest silently. |
| Per-frame pump | FUN_0042EA10 → FUN_0042B178 | Called from Game_Loop 0x1A23A8 (through 0x52D678) and from 0x2CB148, 0x2E53E8, 0x2E93C0, 0x324DC8, 0x3D2CF0 and 0x46AA18. Order of work: (1) re-sort each pool's free slots by age (FUN_0042B040); a slot unused for **≥ 2 frames** can be reclaimed (LRU). (2) FUN_0042ABA0 drains the queue into 8 priority lists ordered by weight, picks a pool by slot size (FUN_0042B7E8 / FUN_0042B728) and binds a slot (FUN_0042C090). (3) Requests that were not re-requested this frame are dropped from the read lists (counters DAT_00618D20 / D24 / D28). (4) DAT_00618D04++. |
| Reader thread | FUN_0042B818 | Loops while DAT_006D59C0 == 0. Each pass takes **one** pending slot, by priority list and then by seek cost. The cost is ((sector − head) / 14000)² / weight, and any gap over 14000 sectors costs 2. The pass reads that slot with FUN_0042B640 (FUN_00432090 async read of `(w >> 19 & 0x1FFE)` KB at sector `w & 0x7FFFF`, then a semaphore wait) and moves the head. With nothing pending it sleeps FUN_00398C10(10). |
| City texture pool | FUN_001A9400 (game state 0 start) → 0x42EA40 → FUN_0042C990 / FUN_0042C570 | Slots of 0x11000 bytes: **100 slots (~6.8 MB)**, keeping 0x57800 bytes of heap free. The race editor's test drive (DAT_00619B00 = 3) gets 80 slots and keeps 2 MB free. The pool shrinks if the heap is short. Torn down by FUN_001A9488 (flush pack 123, 0x42E918; remove the pool, 0x42E978). |

**Per-frame budget.** There is no byte or time budget. The limits are:
- the 200-request cap;
- one slot read at a time on a priority-7 thread, paced by the DVD (seek-ordered);
- the pool size.

**Distances and look-ahead.** There are none. A request happens only when a draw binds the texture this frame,
and nothing pre-fetches along the route. The only distance rule is the draw's mip level (FUN_002B6FF0 /
FUN_002B6508, GU-111). It picks the thumbnail without requesting once L ≥ level count, i.e. 24 / 12 / 6 m past the
bounding sphere for 3 / 2 / 1-level textures, so far textures are never streamed at all.

**Other users of the same streamer** (the FUN_0042CC30 / FUN_0042AE70 callers):

| Callers | Owner |
|---|---|
| 0x2A61A0, 0x2A72C8, 0x2A74.., 0x2A76.. | ? (untraced) |
| 0x2B7CD0 / 0x2B80.. / 0x2B87.. / 0x2B8C.. | Texture-level accessors and the bind FUN_002B8718 |
| 0x2CB7C0 | Car palette |
| 0x320C10 | Flash movie textures |
| 0x3B2248 .. 0x3B29xx | Model streaming, e.g. the rider and car model +0xCC. In the garage the rims are hidden until streamed. |
| 0x481428 / 0x483E00 | ? (untraced) |

The vinyl damaged variant (vinyl.md) and the `decal.pck` rider stream records (checklist ~l.1991) also go through
it. The port loads all of these up front.

**Streamed audio.** STREAMS.DAT music and speech stream on the IOP (AUDVAG; stream commands 0x2000.., audio.md).
Movies (VIDEO/*.pss) stream too. The engine reads each RSTM whole on a worker thread (sound.rs:1216 music and
1331 speech, `mc3_audio::load_rstm`), and movies whole. The load-screen clip is a whole `.raw` file read in
FUN_001AC3D0.

### The port today

| Load path | Engine behaviour |
|---|---|
| Game start / race / career / garage | `Loading::start` (main.rs:9844) shows the Flash loading movie and runs `Game::load` on `std::thread::spawn` (main.rs:9911, mpsc). `draw_loading` (main.rs:12481) polls it, sets `StartOfTransitionOut` = 1 and finishes on `EndOfTransitionOut` = 1. |
| What loads | `Game::load_scene` loads the whole city glTF (all texture levels and thumbnails), collision, props and the rest; W-01 measures ~1.2 s. Nothing streams. |
| Restart / Next Race / replay / career race / garage | Each runs `Loading::start(…, restart = true)` and reloads the **whole** `Game`. The game tears down states 0..2 and reloads only 3 and 6, keeping the city and its stream pool. |
| Free-roam variant hotkeys | Synchronous reload, a ~1.2 s stall. This is dev-only: the game has no runtime time or weather switch (W-03). |
| Audio | Music and speech RSTMs are loaded on threads. There is no rayon. |
| Thumbnail rule | GU-111 is ported (PS2 look only): the distance thumbnail switch is the same as the game's. |

**Is a port-side streamer needed?** Not for parity.
- Streaming exists only because of the PS2's 32 MB of RAM and the DVD.
- The only player-visible effect is texture **pop-in**: the 16 × 16 thumbnail shows while a slot is in flight
  or after LRU eviction, which shows most when driving fast or turning the camera.
- That pop-in is a hardware latency artefact. It is not a designed rule; the designed distance rule (GU-111) is
  already ported.
- No geometry LOD, no pop-in distance and no draw distance is tied to the pager.

A background loader is already in place for load screens. A streamer would only shorten PC load times, which are
already ~1 s. P-07 (asset container for streaming) can close as "not needed".

## 2. Loading screens

**Mechanism** (traced here; frontend.md "Loading screens" covers the pick and the globals):

- **Start.** FUN_001AA9E8(net?, type, flag) builds a 0x4040-byte loader:
  - FUN_001AAE98 creates the clip object +0x4008 (FUN_001AC298 / FUN_001AC3D0) when type ∉ {3, 4, 5} and the game
    is offline (FUN_004B7218 = 0).
  - It loads the `smallspace` font and string tables, then builds the movie +0x4014 (FUN_001AB090 / FUN_001AB138).
  - FUN_001AAD68 starts the **loading-screen thread** FUN_001AAB10 → FUN_001AAB40 (0x4000 stack, priority 2) while
    the main thread does the load.
- **Thread loop.** Until FUN_001AAC20 is true, the thread calls FUN_001AACD8 each pass. That function steps the
  movie by a **fixed 1/30 s** (FUN_001AC250 → FUN_00320AE8(0.0333…)) and draws it (FUN_0052EC98(1)).
- **End of load.** Two calls end the load:
  - FUN_001AADD8 (from 0x1A9C38 at 0x1AA134, and from 0x1BE2B0) sets +0x4004 (so FUN_001AC1E8 sets
    `StartOfTransitionOut` = 1) and starts a **1.0 s** clip fade (FUN_001AC3A8(1.0)).
  - FUN_001AAE30 (from 0x1AA968) does the same with a **0.5 s** fade (FUN_001AB028 → FUN_001AC3A8(0.5)), then
    blocks on both semaphores.
- **Fade.** FUN_001AC590 adds 0.033 to the fade's elapsed time each pass and sets the volume to
  base × (1 − t / T). The base volume is the sound manager's vt+0x28, untraced.
- **Minimum display time.** The screen ends only when the clip has faded out **and** the movie has set
  `EndOfTransitionOut` = 1. There is no fixed minimum time; the minimum is the fade plus the movie's
  transition-out length after loading ends.
- **Types and callers:**

| Type | Caller | Screen |
|---|---|---|
| 0 | Restart, FUN_001A6050 | generic |
| 1 | Garage, FUN_001A6470 (two calls) | garage |
| 2 | Race, FUN_001A6798 | arcade / network / career |
| 3 | Front-end enter FUN_001A5B08, when game state 2's vt+0x0C is 0 | generic city load |
| 4 | Front-end enter FUN_001A5B08, legal flags 0x619B06 / 0x619B07 | legal |
| 5 | FUN_001A5B08 otherwise, and app state 4's enter FUN_001A5A28 (unless 0x619B07) | `transition.pck` |

- **Garage screen (type 1, traced here).** The movie is `loadscreen_garage_<letter>`, mode 0 `garage`.
  `NameOfGarage` (+0x128) is a literal English name by city index: 0 "Six-One-Nine Customs", 1 "Apone Team Racing",
  2 "Vince's", 3 "Speedway" (strings 0x6392DB / 0x6392C1 / 0x6392D3 / 0x6392F0). It is not looked up.
- **Tips.** Each of the 204 loading packs carries the same 3-entry English `TipsList` array in its own
  ActionScript (`tips`, `currentTips`, `posTips`). No game code sets them, and they are not localised. The
  engine's Flash player runs that script as is. The 200-frame render of `loading_generic_a` showed no tip text,
  so whether a tip is ever visible needs a PCSX2 look.
- **Progress bar and spinner.** `spinningStar`, `panelloader` and the counter (146 in the render) are movie-side
  animation. The game sets no progress value, so there is no real progress bar to port.

**What the engine shows today:**

| Load | Engine |
|---|---|
| Arcade race (`--race`) | `loadscreen_arcade_<l><n>` with all globals |
| Career race | `loadscreen_career_*` (`career_pack`, `CareerTexts`, `App::career_load_screen`) |
| Restart / Next Race / replay | generic |
| Garage | generic (**should be `loadscreen_garage_<l>` + NameOfGarage, mode 0**) |
| Boot after `--intro` | legal |
| Load-screen clip | played only on the first start when no movies are played (main.rs:15683, `game_audio(…, true)`), at full volume, never faded or stopped. Restart, garage and race reloads play none. |
| Movie step | wall-clock dt, not the game's fixed 1/30 s per thread pass |

Note: U-08's text still lists the career screens as open, but frontend.md and GU-95 say they are ported. U-08
needs its note refreshed.

## 3. Gaps (port tasks)

| # | Task | Status | Start from |
|---|---|---|---|
| 1 | Garage loading screen: `loadscreen_garage_<l>`, mode 0, `NameOfGarage` by city | traced | FUN_001AB138 case 1, FUN_001A6470 |
| 2 | Load-screen clip on every offline type 0 / 1 / 2 load (not 3 / 4 / 5); 1.0 s linear fade once loaded; screen ends when fade done and `EndOfTransitionOut`; clip stopped at the end | traced (base volume vt+0x28 untraced) | FUN_001AAE98, FUN_001AC3D0, FUN_001AC590, FUN_001AAC20, FUN_001AADD8 |
| 3 | Movie step: fixed 1/30 s per loading-thread pass; the pass rate (FUN_0052EC98(1), vsync?) is untraced; PCSX2 timing check | partly traced | FUN_001AACD8, FUN_001AC250, FUN_0052EC98 |
| 4 | Restart reload scope (keep the city, reload states 3 and 6 only): a PC load-time optimisation, not visible beyond the screen's length | traced (frontend.md "Pause") | FUN_001A6050, FUN_001A9780 / FUN_001A97D8 |
| 5 | Front-end loads, type 3 (generic, the front end's city) and type 5 (`transition.pck`) | traced (pick); waits on U-03 | FUN_001A5B08, FUN_001A5A28 |
| 6 | Tips visibility (the `TipsList` script) checked in PCSX2 | untraced (behaviour lives in the movie) | `loading_generic_a.pck` ActionScript |
| 7 | Network loading screens `loading_network_<l><NN>` | traced (pick); out of scope while network is hidden | FUN_001AB138 case 2 |
| 8 | Free-roam variant switch through the background loader (no stall) | port-only nicety | main.rs W-01 hotkeys |
| 9 | Texture streaming latency / LRU pop-in emulation | traced (above); **recommend not porting** | FUN_0042CA40, FUN_0042B178, FUN_0042B818, FUN_001A9400 |
| 10 | Who sets the request weight / priority globals DAT_00618D1C / D18; the untraced streamer callers (0x2A61A0.., 0x481428, 0x483E00) | untraced; only needed for task 9 | the FUN_0042CC30 callers listed above |

### Decisions for the user

- **Emulate streaming pop-in (task 9)?** Recommended no. Treat W-02 as satisfied by the resident load plus the
  GU-111 distance rule, and close P-07 as "no package format needed".
- **Restart reload scope (task 4)?** Keep the whole-`Game` reload (simpler; loads take ~1 s) or match the game's
  partial reload.
- **Tips (task 6).** If PCSX2 shows tips, they are English-only on the PAL disc. Port them as is, or localise them?
- **Movie pacing (task 3).** Use the PS2's fixed 1/30 s per pass (the animation speed depends on the refresh rate)
  or wall time?

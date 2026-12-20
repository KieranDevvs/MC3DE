# Streaming and loading screens (E-05 scope, traced 2026-12-13)

Scoped 2026-12-13; ported the same day (section 4). Decompiles in `ghidra/out/e05_*.c` (stream, mgr, lvl, pool, ls,
ls2, ls3, ab138, pace, rate, reload).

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
| City texture pool | FUN_001A9400 (game state 0 start) → 0x42EA40 → FUN_0042C990 / FUN_0042C570 | Slots of 0x11000 bytes: **100 slots (~6.8 MB)**, keeping 0x57800 bytes of heap free. The front end's mode (DAT_00619B00 = 3, set by its enter FUN_001A5B08) gets 80 slots and keeps 2 MB free. The pool shrinks if the heap is short. Torn down by FUN_001A9488 (flush pack 123, 0x42E918; remove the pool, 0x42E978). |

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
| Game start / race / career / garage | `Loading::start` shows the Flash loading movie and runs `Game::load_keeping` on `std::thread::spawn` (mpsc). `draw_loading` polls it and runs the loading thread's passes (section 4). |
| What loads | `Game::load_scene` loads the whole city glTF (all texture levels and thumbnails), collision, props and the rest; W-01 measures ~1.2 s. Nothing streams. |
| Restart / Next Race / replay / career race / garage | `App::begin_loading` reloads the `Game` behind the screen, keeping the city scene and its uploaded model when the load is in the same world, as the game keeps state 0 (section 4). |
| Free-roam variant hotkeys | The scene loads on a worker thread (`App::start_switch` / `poll_switch`) and is applied when it arrives; a city change still loads its collision on the main thread. Dev-only: the game has no runtime time or weather switch (W-03). |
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
- **Frame buffers** (traced 2026-12-20). No pass clears the frame: FUN_005295E8 sends the drawing environment,
  FUN_0052EC98(1) sets the depth test to always, and only the movie's shapes are drawn. The display has two buffers
  (DAT_0061C39D = 1, index DAT_00715A38 & 1), each holding its own last picture and getting every other pass.
  `transition` has only black shapes: its script picks one of four wipes (`random(4)`, the frames of sprite 21) and the
  shapes pile up over the last picture until it is black. Seen on PCSX2 at the title's idle replay: dark rings close
  over the title. Ported as `pages.rs`.
- **End of load.** Two calls end the load:
  - FUN_001AADD8 (from the race state's load FUN_001A9C38 at 0x1AA134, and from the garage state's enter 0x1BE2B0)
    sets +0x4004 (so FUN_001AC1E8 sets `StartOfTransitionOut` = 1) and starts a **1.0 s** clip fade
    (FUN_001AC3A8(1.0)). A restart reloads the race state too, so it also takes this path.
  - FUN_001AAE30, from the loader's destructor FUN_001AA968 (FUN_001AAAB8 at the end of FUN_001A6050 / FUN_001A6470 / FUN_001A5700
    and in the next states' enters), sets +0x4010 and waits: the thread asks for a **0.5 s** fade
    (FUN_001AC3A8(0.5), which replaces only a fade not yet stepped), stops the clip once the fade is done and
    signals; the destructor then frees the clip and waits for the thread to end (the movie's transition out).
- **Fade.** FUN_001AC590 adds 0.033 to the fade's elapsed time each pass and sets the volume to
  base × (1 − t / T); a 1.0 s fade takes 31 passes (30 × 0.033 < 1). The base volume (traced 2026-12-13) is read
  once when the clip is made: the sound manager DAT_00619318's group 0 (+0x10, `Music`), vtable 0x624778, vt+0x28 =
  FUN_00208678: the group's level +0x10 (FUN_0044DD28; the tune's `Volume`, `volumegroup.mix` `Music.Volume`, or 0
  while muted on pause, +0x23 / +0x20) × the option copy at 0x6F2CC0 for the group's category +0x30 (2, Music).
  FUN_003A15B8 then writes base × fade straight to the voice, so no later group or mix change moves the clip. The
  pause screens' ways out (FUN_00357E70, FUN_00357FF8) resume the sound manager (vt+0x10) first, so a Restart reads
  the live level.
- **Stream** (traced 2026-12-20). FUN_003A15C0(voice, stream, 0, 0, 24000): the two zeros are format flags (16-bit,
  mono), not loop flags. The buffer is the file's length rounded up to 512 bytes, the rest zero; its class (vtable
  0x62DE58) always reports the whole size as readable (FUN_003A2270) and wraps its read position there (FUN_003A22F8),
  so the clip loops for the whole load.
- **Pass rate** (traced 2026-12-13). Each pass draws through the frame start FUN_005295E8, which waits on
  DAT_006F48A4 until DAT_0061C31C vblanks have passed since the previous frame start (the vblank handler 0x5280B0
  counts DAT_006F48B0 down and signals). DAT_0061C31C is the app's step mode +0x58, set by FUN_001A7000: 2 in the
  race mode FUN_001A7288 (app vt+0x1C; FUN_001A6798 sets it before its loader, states 1 and 7 on entry) and in
  FUN_001A71F0 (state 4), 1 in the garage's FUN_001A7150 (FUN_001A6470, after its states load). The refresh is
  DAT_0061C4A8: 50 on the PAL disc (FUN_0052D4C0: the boot path names `SLES`, so DAT_0061C4A4 = 1), else 60. So a
  load runs 25 passes a second (the garage 50 after its states load) and the movie plays at 25 × 1/30 = 0.83 × its
  own speed, provided a pass's work fits in its two vblanks. It does: PCSX2 (2026-12-20, read over PINE every 0.2 s:
  the loader DAT_006144BC, the frame count DAT_00715A38, the vblank count DAT_006F4860) showed 5 passes per 10 vblanks
  in every sample of the three front-end loads of a boot without input (211 passes in 422 vblanks, then 52 and 270
  passes), apart from the first 0.4 s to 0.6 s of the last two, before their first full rate. DAT_0061C31C was 2. A race load (type 2) was not
  measured: it needs pad input, and runs the same thread and frame start.
- **Minimum display time.** The screen ends only when the clip has faded out **and** the movie has set
  `EndOfTransitionOut` = 1. There is no fixed minimum time; the minimum is the fade plus the movie's
  transition-out length after loading ends.
- **Types and callers:**

| Type | Caller | Screen |
|---|---|---|
| 0 | The race editor's load, app state 6 FUN_001A6050 | generic |
| 1 | Garage, FUN_001A6470 (two calls) | garage |
| 2 | Race or cruise, FUN_001A6798 (LoadRace: app state 2; Restart / Next Race when a state 0..3 reloads) | arcade / network / career |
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

- **Loading indicator (port-only, 2026-12-20).** The loading screens show only their own movies. `transition`
  also shows the `CF_WaitWhileLoading` text once its wipe has covered the picture and the load still runs. The one added symbol is the intro's
  (`movie::spinner`, below).
- **Boot load (port-only order, 2026-12-20).** The game loads after the boot movies, so its legal screen fades in
  during the load and out after it. The port loads under the movies. The legal screen then got
  `StartOfTransitionOut` on its first pass and ran its whole exit unseen, some 8 s of black with the placeholder
  game's race music. Now the legal screen starts when `mc3intro` ends or is skipped, plays in full and leads to the
  title, as on the PS2; start / cross, a key or a click ends it early (port-only). The intro cannot be skipped while
  the load runs and shows a ring of dots in the corner until then. The title's 30 s idle replay goes the same way:
  intro, legal screen, title.
- **Window frames (port, fixed 2026-12-20).** A movie's end used to take a swapchain image and drop it unshown. Vulkan
  does not get such an image back, so after both logos had played out none was left: every frame of `mc3intro` waited
  1 s and drew nothing while its sound went on. Skipping the logos hid it. A frame is now taken only when it will be
  shown (`GameFrame` logs an error otherwise), and a timeout makes a new swapchain.
- **GPU upload (port).** The city's model is uploaded on its own thread (`App::poll_loading`,
  `mc3_render::ModelBuilder`). On the drawing thread it stopped the picture for 0.2 to 0.3 s at every city load.

**What the engine shows today:**

| Load | Engine |
|---|---|
| Arcade race (`--race`) | `loadscreen_arcade_<l><n>` with all globals |
| Career race | `loadscreen_career_*` (`career_pack`, `CareerTexts`, `App::career_load_screen`) |
| Restart / Next Race / replay | generic |
| Garage | `loadscreen_garage_<l>`, mode 0, `NameOfGarage` (ported 2026-12-13) |
| Boot after the boot movies (the default start), and the title's replay | legal, skippable |
| Load-screen clip | every type 0 / 1 / 2 load (ported 2026-12-13, section 4) |
| Movie step | 1/30 s per pass at the PAL pass rate (ported 2026-12-13) |

U-08's note was refreshed 2026-12-13: the career screens are ported (frontend.md "Loading screens", GU-95).

### Game states and the front end's entry (traced 2026-12-15)

**Game states.** The state manager DAT_006144B0 (0x4F0 bytes, constructor FUN_001A9540 from FUN_001A96E8; FUN_001A9770(m,
n) = state n at +4 + 4n) holds nine slots. Each state's vtable has vt+0x0C loaded (FUN_005B9080: byte +4), vt+0x10
load and vt+0x14 unload; FUN_001A9780 / FUN_001A97D8 bracket a load (FUN_001A9780 also resets the career root,
FUN_004C0898), FUN_001A9828 / FUN_001A9850 an unload. FUN_001A9898(m, from, skip) unloads every loaded state from 8
down to `from`, except `skip` (9: none).

| State | Constructor, vtable | Load / unload | Holds |
|---|---|---|---|
| 0 | FUN_001A8E00, 0x6238F8 | FUN_001A8E70 / FUN_001A91C0 | the city (level load) |
| 1 | FUN_001BDAA0, 0x623E08 | FUN_001BDB10 / FUN_001BDE70 | the city's world: the object grid DAT_0061B164 (FUN_004FEAC0), the city's props (the folder `city` and the city's name pushed on the file system, FUN_003928F8 → FUN_00391DC0; when session +0x10A or DAT_00619B00 = 3), the road graph DAT_0061B170 (FUN_00501568 / FUN_005032A0, when not a network session (+0x108) or DAT_00619B00 = 3), `fx_smoke_particle`, the city's sounds (when +0x10B), the traffic holder and `<city>_traffic.pck` (FUN_0021DE00 / FUN_0021DF38) |
| 2 | FUN_001BE018, 0x623E40 | FUN_001BE078 / FUN_001BE1D8 | the time and weather: the light set-up FUN_0024D778 and FUN_001C9120 by the session's time / weather names, the rain (weather 2) |
| 3 | FUN_001A9BD8 | | the race |
| 4 | FUN_001BE250, 0x623E78 | FUN_001BE2B0 / FUN_001BE4C8 | the garage's front end (customisation.md) |
| 5 | FUN_001A9960 | | the movie (app state 4) |
| 6 | FUN_001AA6D0 | | the race editor |
| 7 | none | | |
| 8 | FUN_001BE5C8, 0x623EB0 | FUN_001BE628 / FUN_001BE9A0 | the front end: `mcstrings01` (`_pal` × 5 on the PAL disc), `smallspace`, the wrapper FUN_003219B0, the screens FUN_00344B98, the `front-end` music; its unload frees the city texture pool (FUN_001A9488 on state 0) |

**Race load FUN_001A6798(app, n)** (app states 2, n = 1, and 3, the Instant Replay, n = 0; traced 2026-12-20). It
compares the session DAT_00619B10 (what is loaded) with the set-up DAT_00619B14, for n = 0 with the session itself:
- State 0 reloads on another city (+0x00), time or weather (+0x04, +0x08), +0x50, +0x10E or the 16 bytes at +0x58.
- State 1: with state 0; on +0x10A, +0x10B, +0x108 or +0x10C; when traffic (+0x0C) or pedestrians (+0x10) change
  between none and any; after the garage (DAT_00619B00 = 5).
- State 2: with state 1.
- State 3: with state 2; on another race name (+0x68), type (+0x18), user-race slot (+0x47), player count (+0x4C) or,
  per local player, vehicle (car +0xDF), garage-slot flag (+0xDE) or config name (+0xF5); from app state 6 (the race
  editor); always for a type 1 session (the career cruise: Restart Cruise) with n = 1.
- Each state also loads when it is not loaded. Laps, opponents and tuning are not compared.
States 4..8 are always unloaded (FUN_001A9898(m, 3, 3)). The loading screen FUN_001AA9E8(0, 2, 0) is made only when a
state 0..3 is to reload; otherwise the last picture stays up and the race starts over at once. FUN_001A9780, which
resets the career root, runs per state loaded, so not for an unchanged session. Ported as `session_key` / `session_unchanged` (the race,
user race, players, traffic / pedestrians, car, scene) and `Loading::quiet`; the +0x58, +0x50 and +0x10A.. fields have
no counterpart in the port.

**Front-end entry FUN_001A5B08 (app state 7).** In order:
1. The replay buffer is given back (FUN_001BB1B0, when a replay object exists) and states 3..8 are unloaded
   (FUN_001A9898(m, 3, 9)): the race, the garage, a movie, the race editor and the old front end go.
2. DAT_0061442D = 1, DAT_00619B00 = 3, DAT_0061442C = 0, the step mode (app vt+0x1C(1)), app +4 = 7; a network
   session's FUN_003AC958.
3. Offline, a set-up (DAT_00619B14) of race type 15 becomes 10.
4. States 1 and 2 are unloaded (when loaded) if the session (DAT_00619B10, what is loaded) and the set-up differ in:
   +0x10B, +0x10C, +0x10A, whether +0x0C (traffic) is 0, whether +0x10 (pedestrians) is 0, or the session's +0x108
   (network) is set.
5. If the session's city, time or weather (+0x00 / +0x04 / +0x08) differs from the set-up's, every state is unloaded
   (FUN_001A9898(m, 0, 9)). The earlier test does not count here (checked in the disassembly at 0x1A5D74).
6. FUN_004B6DB0: the set-up is copied into the session (FUN_004BDB00: +0x00..+0x54, the player and opponent
   records; not the bytes +0x108..+0x10E) and, offline, the set-up's +0x10A..+0x10E are set from DAT_00619D70..74.
   Then the session's +0x10B = 1, +0x108 = 0, +0x10C = 1, +0x54 = 0.
7. The loading screen (FUN_001AA9E8(0, type, 1)): type 4 (legal) with 0x619B06 or 0x619B07 set; else type 5
   (`transition`) when state 2 is still loaded; else type 3 (`loading_generic_<letter>`).
8. States 0, 1 and 2 are loaded when not loaded, then state 8 always; the loading screen ends (FUN_001AAAB8), the
   city texture pool is made (FUN_001A9400: 80 slots in mode 3), FUN_001A3AA8(app, 0), FUN_003AC538(net, 3, session
   +0x3C = 1), FUN_00206880(audio, 5).

The race options DAT_00619D70..74 are all 1 in the executable's data and nothing writes them (no store to
0x619D70..74 in the disassembly); the session constructor FUN_004BDDE0 sets +0x10A..+0x10E from them, and so does
the garage's FUN_004B6CE8 for +0x10B..+0x10E after zeroing them. So offline the bytes always match, the traffic and
pedestrian levels are the set-up's own (copied at every load), and step 4 never unloads: the front end keeps states
0..2 whenever the city, time and weather are unchanged, and shows `transition` over the load of state 8. Leaving a
race (Go to Menus, Quit This Run, the career's race end), the garage or the race editor for the front end therefore
shows `transition`; `loading_generic` shows only when nothing is loaded (the first entry after the boot movies) or the
city, time or weather changed; the legal screen after the intro movies (U-02).

App state 4 (a movie, FUN_001A5A28) unloads states 3..8, shows type 5 unless 0x619B07, restores DAT_00619B00 from
DAT_0070E568 when it is 5 and the showroom flag DAT_006179B5 is clear, and loads state 5 (the movie). 0x619B07 is 1 in
the data and cleared only by the title menu (0x362F74), so only the boot movies go without. The screen is ended at once
(FUN_001AAAB8), so `StartOfTransitionOut` is 1 from the first pass: PCSX2 (2026-12-20, the title's 30 s idle replay)
had the loader up for frames 3409 to 3463 and 6495 to 6549, 54 passes each time. Ported as `App::draw_movie_wipe`.

**What the entry leaves** (traced 2026-12-20). FUN_001A3AA8(app, 0) resets the music and audio objects (FUN_001A43E8),
the traffic (FUN_00219D38), the pedestrians (FUN_0045E7C8), the object grid (FUN_004FFA30), the road graph
(FUN_005026A0), the city's props to their placements (FUN_003920C8), the prop manager (FUN_0038D330) and the explosions
(FUN_001C2AF8). State 8's load then puts every road and the pedestrians at level 3 (FUN_004B9820, FUN_004B9918) and
starts the `front-end` music. So a race without traffic still has traffic behind the menus afterwards.

`transition.pck` (FUN_001AB138 case 5): mode 4 (`generic`) with the same `_global` values as the generic screen
(FUN_001AA9E8's first argument is 0); `$/flash/transition` missing falls back to `loading_generic_<letter>` as every
type does.

## 3. Gaps (port tasks)

| # | Task | Status | Start from |
|---|---|---|---|
| 1 | Garage loading screen: `loadscreen_garage_<l>`, mode 0, `NameOfGarage` by city | ported | FUN_001AB138 case 1, FUN_001A6470 |
| 2 | Load-screen clip on every offline type 0 / 1 / 2 load (not 3 / 4 / 5); 1.0 s fade once loaded; screen ends when fade done and `EndOfTransitionOut`; clip stopped at the end | ported | FUN_001AAE98, FUN_001AC3D0, FUN_001AC590, FUN_001AAC20, FUN_001AADD8 |
| 3 | Movie step: fixed 1/30 s per loading-thread pass at DAT_0061C31C vblanks of 50 Hz | ported (rate checked on PCSX2) | FUN_001AACD8, FUN_001AC250, FUN_005295E8, FUN_001A7000 |
| 4 | Restart reload scope (FUN_001A6798: keep what is unchanged, unload states 4..8) | ported ("Race load" above) | FUN_001A6798, FUN_001A6050, FUN_001A6470 |
| 5 | Front-end loads, type 3 (generic, the front end's city) and type 5 (`transition.pck`) | ported (`App::front_end_load`, type 5 `LoadType::Transition`, the movie's `App::draw_movie_wipe`) | FUN_001A5B08, FUN_001A5A28 |
| 6 | Tips visibility (the `TipsList` script) | left to the movie's own script, as the game does | `loading_generic_a.pck` ActionScript |
| 7 | Network loading screens `loading_network_<l><NN>` | traced (pick); out of scope while network is hidden (M-03) | FUN_001AB138 case 2 |
| 8 | Free-roam variant switch through the background loader (no stall) | ported (port-only) | main.rs W-01 hotkeys |
| 9 | Texture streaming latency / LRU pop-in emulation | traced (above); **not ported** (decided 2026-12-13) | FUN_0042CA40, FUN_0042B178, FUN_0042B818, FUN_001A9400 |
| 10 | Who sets the request weight / priority globals DAT_00618D1C / D18; the untraced streamer callers (0x2A61A0.., 0x481428, 0x483E00) | untraced; only needed for task 9 | the FUN_0042CC30 callers listed above |

### Decisions (2026-12-13)

- **Streaming pop-in (task 9): not emulated.** The texture-level streamer is PS2 memory management; the port loads
  every level up front and the designed distance rule (GU-111) is ported. W-02 is satisfied by that. P-07 (an asset
  container for streaming) stays the user's decision.
- **Restart reload scope (task 4): the game's partial reload**, for the city (section 4).
- **Tips (task 6):** they live in each movie's own script and play as the movie plays them.
- **Movie pacing (task 3):** the game's fixed 1/30 s per pass at the traced pass rate.

## 4. Ported (2026-12-13)

- **Types** (`loadscreen::LoadType`, `Loading::start`): legal 4; a pause Restart / Next Race 0; a `--garage` load 1;
  a load with a race 2 (arcade or career pack); a race load of an unchanged session, the Instant Replay's too, has no screen;
  a cruise (no race, a car) is app state 2 too, so also 2: with no current race record (FUN_004C7D28 = 0) the career's
  shows `loadscreen_career_filler_<letter>NN`, the arcade's an arcade pack; otherwise 3 (a city without a car,
  port-only); the front end's entry 5 or 3 (below).
- **Garage screen:** `loadscreen_garage_<letter>` (the generic pack when missing, the mode kept), mode 0 `garage`,
  `NameOfGarage` = `loadscreen::garage_name` by the city's index (`career::CITIES`). Checked with `mc3
  out/engine/atlanta_midnight_clear.glb --flash loadscreen_garage_a --flash-frames 120 --flash-global
  "NameOfGarage=Apone Team Racing" --shot x.png --mute`: the name shows under the city line. A windowed `--garage`
  load logs `loading screen loadscreen_garage_s`.
- **Clip** (`GameAudio::play_loadscreen`, `Loading::clip`): made for types 0..2 on the running audio. It is picked
  with the shared `rand()` before the movie's pick (FUN_001AAE98's order; the boot keeps a clock seed) and loops
  in no group (`Group::Own`) at the Music group's level read once (`Audio::music_level`), the traced base. Once loaded, `ClipFade`
  runs FUN_001AC590's 1.0 s fade (0.033 a pass); the pass that finds it done stops the clip (FUN_001AC368).
- **Passes** (`draw_loading`, `loadscreen::passes_due`): wall time is spent in whole passes of
  `LOADING_VBLANKS` / 50 s (`GARAGE_VBLANKS` once a garage load has loaded), at most 8 a frame. Each pass is
  FUN_001AAC20 (the clip test and fade step, then `StartOfTransitionOut` once loaded and the `EndOfTransitionOut`
  test) and FUN_001AACD8's movie step of `PASS_STEP` (1/30 s). The screen ends on the first pass that finds the
  game loaded, the clip stopped and the transition out done.
- **City kept** (`Game::take_city`, `load_keeping`, `city_key`, `city_kept`): FUN_001A6050, FUN_001A6798 and
  FUN_001A6470 keep game state 0 when the set-up's city, time and weather are unchanged. A load from the running game
  (`App::begin_loading`) whose scene file and garage flag match the loaded city moves the city scene into the load;
  the old game is neither drawn nor updated behind the screen. The new game takes over the uploaded model (`upload`
  resets its instances to the scene's, or to the hidden break parts). A windowed `--race` Restart logs
  `atlanta_dawn_clear.glb (kept) … (0.0s)`. This also stops each restart from adding another city model to the
  renderer. A variant switch clears the key.
- **Front end's entry** (2026-12-15, `App::front_end`, `front_end_load`, `front_end_args`): entering the front end
  from a game with a race, a player car, the garage or the race editor loads the set-up's city with none of them
  (as the default start loads) behind `transition` when the city, time and weather are the loaded ones (the city
  scene kept), else `loading_generic`; the menus show when the screen ends. The session's save goes on with the
  new game.
- **Variant hotkeys:** `App::start_switch` loads the scene on a worker thread; `poll_switch` applies it
  (`Game::switch_to`). The console's `city` / `time` / `weather` still switch at once. Neither runs while a load is
  in progress.

# Split-screen and network (X-23 scope, traced 2026-12-13)

Read-only scoping, 2026-12-13. Decompiles: ghidra/out/x23a.c .. x23h.c (not in git).


X-23 as written bundles four things: split-screen (really M-01's remainder), network (M-02 decided: port as-is,
revisit after; M-03 done: hidden; M-04 after the port), GU-67's 599 / 600 for non-local racers, and GU-60's racer +1
writer. Recommendation at the end.

## 0. Session objects (new findings)

- FUN_004B6A38 allocates three 992-byte set-up objects of one class (ctor FUN_004BDA78):
  DAT_00619B14 (the session's set-up), DAT_00619B10 (the live session), DAT_00619B18 (the front end's edit copy).
  FUN_004BDB00(dst, src) copies one into another.
- Fields: +0x4C racers / player-record count, +0x50 local player count, +0x54 viewport layout, +0x40 opponents,
  +0x108 network-game flag (FUN_004B7218), +0x114 + i·0x2C the eight player records (+0x10 controller index,
  +0x14 / +0x18 indices, +0x26 "not joined" byte), +0x120 + i·0x2C the players' car configs, +0x3D8 local net id
  (FUN_004B7248).
- **Layout writer found** (M-01 said "not found"): FUN_0034C870 (MenuCustom's GO, the race set-up commit) on
  DAT_00619B18: for each player i < +0x4C: record +0x18 = i, +0x26 = 0; **+0x54 = 0 for one player, 2 for two
  players (halves stacked)**; any other count spins forever (an assert). With ≥2 players the opponents +0x40 are
  capped at 3. Records 0 / 1: +0x10 / +0x14 = 0 / 1 (player 1 on pad index 1). Then FUN_004B6BD8(B14, B18) commits
  the set-up and applies both players' car configs (DAT_006F2CF0[i] garage/showroom, DAT_006F2CF2[i] slot), and app
  state 6 is requested. FUN_004B6DB0 later copies B14 → B10 (the live session) on the app-state transitions
  (0x1A0F84, 0x1A5DC0, 0x1A6158, 0x1A62EC, 0x1A6D94). The port's guess (layout 2 for two players) is confirmed;
  layouts 1 and 3 have no writer (3/4 players unreachable on the disc).
- Career / free roam: FUN_004B6CE8 forces +0x4C = +0x50 = 1 and B10 +0x54 = 0; FUN_004B6AF0 (new session) +0x50 = 1,
  +0x54 = 0. Split-screen is arcade-only.
- Network: the session packet FUN_001B4890 sets B14 +0x50 = 1, +0x54 = 0. **Online / LAN is never split-screen.**

## 1. Split-screen (2 local players)

### What the game does differently (traced, with status in the port)

| Area | Game behaviour | Doc | Port |
| --- | --- | --- | --- |
| Players item | MenuArcade `CM_<n>_Players` FUN_0033DF48: offline cycles 1 .. min(2, max(pads in state 4 at DAT_006BB574 stride 0x1C0 ×4, Logitech wheels FUN_00459E50 on DAT_00619408)); writes B18 +0x4C = +0x50 = n, records' +0x10 = i | frontend.md "Arcade" (line 303), this doc | ported 2026-12-21 (`frontend::step_players`; the gilrs pads, the keyboard counting as player 1's controller when none is connected, a PC choice; MenuCustomRaceType's GO carries the count into the race) |
| Car pick, player 2 | per-player car row FUN_0033E520 → FUN_00348018(player), labels `P%d Owned:` / `P%d Stock:`; FUN_004B6BD8 applies both configs | frontend.md "Arcade" | ported 2026-12-21: `CarSelect` holds player 2's choice and `local_cars` carries it to the race (`Args::local_cars`, `local_car`); `--players` alone still spawns copies of player 1's car |
| Layout | B10 +0x54 = 2, halves stacked | camera.md "Split-screen viewports", this doc | ported (`split_layout`, `split_viewport`, `render_views`) |
| Opponents | capped at 3 (FUN_0034B3A8 / FUN_0034C870) | frontend.md "Race options" | ported (`max_opponents`) |
| Start grid | FUN_003DC558 two columns | race.md "Reset points" | ported |
| HUD | per-slot tunes, splash queue per HUD, map shows other local players, mirror off | hud.md, U-06 | ported |
| Cameras | one chase camera + camFX per player, CAM_UP / LOOKBACK per pad, wreck reset | camera.md | ported except: players 2..n have no cinematic camera (camera.md / checklist line 1019) |
| Time warpers | look-back and ability warpers disabled (FUN_0051C150 enabled flag) | abilities.md 435, camera.md 333 | ported |
| Abilities | IN_ZONE only with +0x50 = 1 (0x513BE8); `Hud_MC3_LM` gauge sound | abilities.md 344 / 390 | ported |
| Audio | listener per local camera (FUN_0044BDE0, nearest), no turbo/shift/backfire/suspension/wind for any car (FUN_002CFB40), vehAudio +0x11 | audio.md 157 / 347 / 571 | ported |
| Traffic | one view per player; active-car limit 56 | traffic.md "Views", "Limits" | ported |
| Peds | limit 10 with ≥2 views; one ped view per player | peds.md 123 / 160 | ported (`Peds::new(views)`) |
| Glow / prop glow | buffers per player, caps 350 / n, prop draw distance halved | glow.md 298, 398 | ported |
| Sparks | unstretched in split screen | particles.md 256 | ported (`spark_streaks`) |
| Pickups | view range ±2 | abilities.md 159 / 183 | ported |
| Frame step | clamp max 1/20 s with B14 +0x50 ≥ 2 (else 1/25) | abilities.md "In a race the step mode" | ported 2026-12-21: FUN_001A7288 sets the step mode's rate +0x50 = 25.0, or 20.0 with DAT_00619B14 +0x50 ≥ 2, and FUN_001A7000 makes DAT_00618E34 = 1 / rate (`max_step`) |
| World icons | per-view icon sets | race.md "World icons" (line 650) | ported 2026-12-21: each view builds its own set from its own eye (the icon model has one masked copy set per view); the `ctf_flag` too |
| Replay | packet 0x1F bytes with +0x50 == 2 (FUN_0042FCF8), both cars' controls FUN_0050F2C8 | replay.md §2 / §3 | replay itself is X-22 (open) |
| Damage / wreck | +0x50 < 2 gates (damage.md 53 / 176), stats per local player | damage.md | ported |
| Save point | only with one local player | pc-save.md 51 | ported |
| Swap pickup | `SwapPosition` refused with two players and no opponents | abilities.md 102 | ported (main.rs 3116) |
| Racer names | `Player %d` for every player when +0x50 ≠ 1 | frontend.md 462 | ported |

### Gaps (prioritised)

1. ~~Front end → race with two players~~ (done 2026-12-21). FUN_0033DF48 offline: n = +0x4C + dir; the
   controllers = max(pads in state 4 at DAT_006BB574 stride 0x1C0 over four ports, Logitech wheels FUN_00459E50 on
   DAT_006D8F84 / DAT_006D9044), capped at 2; one controller keeps 1, two wrap n into 1..2 ((n − 1) mod 2 + 1), none
   leaves n unwrapped (the port counts the keyboard, so never none); +0x4C = +0x50 = n and the records' +0x124 +
   0x2C·i = i (controller i). The GO copies it to the race (`args.players`).
2. ~~Player 2's own car~~ (done 2026-12-21). Port: `CarSelect` starts player 2 on garage slot 0 for a loaded save with
   garage cars, else showroom 0, steps it on its own row, and `CarSelect::local_cars` gives the race its model, slot
   config, body and performance; `local_car` prepares it as the player's car is (tyres and rims, exhaust tip, carcfg
   with the slot's parts and colours, paint and vinyl, upgrade-levelled physics), and the spawn loop uses it in place of
   player 1's copy. PC-only check flag: `--local-car <glb>` (a stock showroom car for players 2..). Verified by a
   two-player Atlanta render (player 1 vp_350z_04, player 2 vp_charger_69): the bottom view follows the Charger with its
   own paint and plate; the top view matched the copy run. Trace notes: The per-player choice is the byte DAT_006F2CF0 + p (0 a
   garage slot, 1 a showroom car) and the u16 DAT_006F2CF2 + 2p (the index); FUN_00348018 indexes them so
   (0x3480B4..0x3480DC, 0x348100..0x348110). They are BSS (past the file's 0x677074) and outside the saved options
   structure (0x6E0398 .. 0x6F2CBC), so not saved; FUN_00577980 (the profile reset: a new save FUN_0037EBC8, Continue
   Without Saving FUN_0037E230 / FUN_0037E5A0, MenuConfirm's yes 0x26 FUN_0033BAF0, and FUN_005750C0 at 0x575360)
   sets both players to showroom index 0 (0x5779C8..0x5779D8). Loading an existing save (state 3, FUN_00577368 →
   FUN_005771D0 / FUN_00577930 / FUN_001B07C0) does not call it — FUN_005750C0's call (0x575360) is one of the save
   manager's message-box answers — so after a boot-time load player 2 stays on the BSS zero: garage slot 0. A new
   save has no garage cars yet (inference: the career gives the first), so the port can take "a saved profile with
   garage cars" for the load case and showroom 0 otherwise. The arcade items already take one car row per player
   (`ArcadeSetup::items`, `Action::ArcadeCar(i)`); what is left is `CarSelect` holding player 2's choice and the
   race loading player 2's car from it (as the opponents load a vehicle + config, plus a garage slot's body,
   performance and vinyl). The race start's copy (traced): FUN_004B6BD8(set-up) runs FUN_004BDB00, then for players
   0 and 1 copies (FUN_004AE0A8) the chosen record — garage DAT_006E0900 + index · 0x104 when DAT_006F2CF0 + p is 0,
   else showroom DAT_006E2778 + index · 0x104 — into the record the set-up's +0x120 + p · 0x2C points at, unless that
   record's name (+0xF5) is at least 6 characters starting `blank` (0x66A051). Spawn player 2 from car config +0x120 + 0x2C (its garage slot or showroom car,
   paint, parts, tune, vinyl, ability) instead of cloning player 1's (main.rs 3030..3066). Docs: frontend.md
   "Arcade" car select; customisation.md 290 (split-screen players' configs). The ability is one kind per session
   (player 0's, FUN_005102C8), and nobody activates it in split-screen anyway.
3. ~~Pad assignment / control maps~~ (done 2026-12-21). The game puts player i on controller index i (record
   +0x10, written by FUN_0033DF48 / FUN_0034C870) and gives each player its own live map 0x6F40D8 + p·0x140, copied
   from the profile's +p·0x140 (controls.md §4.5; both default to the `.maps` list's first preset, FUN_004BD0A8).
   MenuCtrlConfig edits the map of its player +0x104 (0 in the front end, else the pausing player, front end
   +0x220). Port: gamepad n is player n + 1 (player 1 also has the keyboard and mouse); player 2 has its own map
   (`Input::set_pad2_map`, `settings.pad2_bindings` = options +0x140, saved with the profile), the in-race controls
   screen edits the pausing player's (`CtrlConfig::for_player`), and player 2's controller takes its own press edges
   (SHIFT_UP / SHIFT_DOWN when its map binds them, held for the next simulation step as player 1's; MUSIC_UP /
   MUSIC_DOWN; CAM_UP / pans as before). IN_ZONE is player 1's alone and refused in split-screen anyway (0x513BE8).
   Rumble for pad 2 stays I-04's (FUN_0045D8B0 for wheels out of scope). Verified by build, tests (profile options
   round trip with both maps) and golden; no second physical pad was driven here.
4. ~~Frame-step cap 1/20 with two players~~ (done 2026-12-21, `max_step`).
5. ~~Per-view world icons~~ (done 2026-12-21). FUN_003DB3E8 runs per view player p (race.md "World icons"): the AI
   racers, then every other local player — so a view never shows its own car's icon, and player 1's car carries one
   in the others' views. The port gives `fx_opponent_icon` one slot set per view (opponents + 1 slots, masked to its
   view by `set_view_mask`), each filled from that view's eye (distance fade and scale) and viewer. The `ctf_flag` model
   (capture the flag / tag, FUN_003E4810 / FUN_003E4580 per view player) has a set per view too (3 carrier slots and
   the column flags, GU-176). Verified by a two-player render: player 2's
   view shows the icon over player 1's car ahead.
6. ~~Cinematic camera for players 2..n~~ (done 2026-12-20: `Game::local_cinematic`, swapped in by `as_local`;
   checklist X-02's resolved note).
7. ~~Pause / results with two players~~ (done 2026-12-21). The race manager's start test
   FUN_003EA310 loops over every local player (FUN_004B7138), reading the newly pressed 0x800 on that player's pad
   (FUN_004B71D0; a Logitech wheel's button through FUN_00459E50): not paused it calls FUN_003460A0(front end,
   player) (0x3EAA74, a1 = the loop index s6), which stores the player in the pause object's +0x220 before opening
   it; paused, start resumes only when +0x21B is set and `(char)+0x220` equals the player. The front end's option
   screens read the per-profile options of player +0x220 (frontend.md 742 / 803 / 853). Port: `App::toggle_pause_by`
   (player 1's keyboard / pad 0 and players 2..'s pads), `paused_by`. FUN_001B2480 (session +0x3DC) is the network
   packet handler FUN_001B2150's, not the local pause. Results: the finish-order list already puts every local
   player's row in colour 4 and autocross gives player 2 its best-lap finish (gap 8); arcade has no rewards. The menus'
   reader (FUN_00421550) ors every port its mask +0x48 enables, 0x33331 (all four) by default; only MenuDisconnect
   (FUN_0034E578) narrows it to front end +0x220's controller. So any pad moves the pause menus (`update_pause`,
   `Input::menu_pad_buttons` for the title menus; GU-177).
8. ~~Split-screen autocross~~ (done 2026-12-21). FUN_003F26C8 writes splits and the delta for **each** local player
   (race +0x134C + racer·0x50, racer +0x60); the best splits (+0x12FC) and the target are the race's. The port keeps
   players 2..'s tables in `Autocross::others` and swaps one in (`swap_local`) for that player's split, lap
   (FUN_003F24C0) and finish place (FUN_003F29D0); each HUD flashes its own player's delta. The personal best
   (+0x12E4) stays player 1's and is 0 with two players (the reset reads it only with one local player). Verified by
   the unit test `each_local_player_keeps_its_own_splits` and a two-player autocross render (both HUDs show the lap
   times and target).
9. **Replay with two players** (format traced and ported with X-22: 31-byte packets, every local player's controls
   written after player 1's, `replay::packet_size`). Open, found 2026-12-21: the two-player replay desyncs. `mc3
   atlanta_midnight_clear --car vp_350z_04 --players 2 --race <atl_autox_easy_uptown_race01.rac> --replay-check 600
   --throttle 1 --mute` reports a desync at frame 179 (player 1's y 0.6223892 recorded, 0.62238944 replayed: one ulp)
   and the stream not at its end; the same run with one player has no desync and ends the stream. Same with or
   without `--local-car`. Narrowed 2026-12-21 with `MC3_REPLAY_TRACE` (bodies compared per frame): both
   loads end on the same seeds; the shared seed differs from frame 0 in one- and two-player runs alike (the
   director's reset draws only in playback, harmless). With the director given a private seed the only difference
   is player 1's chassis (body 0) linear velocity at frame 178, by about 3e-9 m/s while it is still held on the start
   line; no other body differs. So some non-body state that player 2's presence feeds into player 1's car step
   differs between the recording and the replay's reset (candidates: the replay reset's handling of the local
   racers' car simulation state, or a per-frame value computed from all cars, such as the slipstream).
10. Players 3 / 4: unreachable on the disc (FUN_0034C870 asserts, anchor files only for 1 / 2). `--players 3/4`
    stays a debug option; no task.

## 2. Network

### What is in the exe

- **Stack**: Sony ENT_SMAP / DEV9 / inet (sendto, recvfrom, gethostbyname), network configuration through ezNetCnf
  (`c:\soft\mc35\src\net2\libezcnf.cpp`, `libezctl.cpp`; `EZNETCNF.IRX`, `NETGUI`, `NTGUIDVD.ELF` on the disc),
  DNAS 2 authentication (`sceDNAS2InitNoHDD`, `sceDNAS2AuthNetStart`, `cdrom0:\dnas.rel`, `DNAS280.IMG`), GameSpy
  SDKs: presence / buddies `gpcm.gamespy.com` / `gpsp.gamespy.com`, server list `%s.master.gamespy.com` and
  `%s.available.gamespy.com` (game name `mclub3ps2`, version 3.00, keys `hostname`, `protover`, `numplayers`,
  `maxplayers`, `haspass`, city / type / hook / race / team / tod / weather / powerups / cars filters), NAT
  negotiation `natneg1/2.gamespy.com`, stats and clans over HTTP `gamestats.gamespy.com/mclub3ps2/...`, `MC3://`
  rich-presence URLs, `http://online.rockstargames.com/mc3/`.
- **Session layer** ("net2", Rockstar): the network object DAT_00619D5C (0x98 bytes, FUN_001B1BB0 → ctor
  FUN_001B1B20, vtable 0x623A68 over a base class FUN_003AB290 whose methods are 0x3AB000..0x3AE268, about 100
  functions). Fields: +0x08 slot count (≤ 8), +0x10 local slot (−1 offline: every "online" test in the docs is
  `+0x10 ≥ 0`), +0x14 occupied-slot mask, +0x18 host slot, +0x24 state, vt+0x24 → a big state block (+0x4188 racer
  count, +0x41F8 a mode flag). Per-frame FUN_001B1C98 (vt slot) → FUN_003ACA48; peer events FUN_001B28C8 (slot
  leaving: re-numbers the session's player records) and FUN_001B2CF0 (host / peer joined / left / ejected /
  connection lost messages `host_%s_joined`, `peer_%s_joined`, `host_ejected_me`, `host_connection_lost` ...;
  `host_selected_next_race` / `_restart` / `_frontend`).
- **Session flow** (screen names from the exe): main menu `CM_Networking` (needs DEV9.IRX) → MenuNetworkSelect
  (`LAN_Play` / online, `Network_Configuration`) → ezNetCnf config → DNAS (`DNAS_Authenticating`, `DNAS_Eula`) →
  MenuNetworkUsername / GameSpy login (`GP_InitializingNetwork`) → MenuNetworkHostJoin (`Host Game`, `Join Game`,
  `Search Host By Name`) → MenuNetworkFilter / MenuNetworkHostSelect (master server query) →
  MenuNetworkNatNegotiation → MenuNetworkWaiting / NetLobbyList / NetLobbyChatBox (chat keyboard, ping icons,
  `OKforLobby`) → NetworkArcade / NetworkCustom / NetworkCustomRaceType (host picks the race) → race → pause
  `ReturnToLobby` / `Community`, MenuNetworkStats. Also friends, clans, recent players, GameSpyMessages.
- **Race set-up packet** (FUN_001B4890, host → peers): bytes +0x0A city, +0x0B, +0x0C, +0x0D race type, +0x0E user
  race slot (−1 none), +0x0F racer count, +0x10..+0x17 options (time / weather / teams / opponents / densities),
  +0x18 flag bits (powerups, ..., bit 7 → vt+0x98), +0x1A s16, +0x1C race name (or the user race's), +0x5C..+0x63
  one byte per slot (team = & 3, bit 2 = not joined), +0x64 → vt+0x9C. Writes B14; local player count 1, layout 0;
  DAT_00619B00 = 1.
- **In-race sync**: input-based. FUN_0050F3E0 (each player object, only when +0x108): the local player packs a
  12-byte record at player +0x68: u32 flags (+0x68, top byte = pickup slot + 1), throttle / brake / handbrake u8
  /255, steer s8 /127, gear u8, two s8 axes, gear flags s8 (controls.md §7); a remote player's car is driven from
  the received record, the local one from its own quantised copy. Whether state (position / velocity) corrections
  are also sent is **not traced** (start: the base class's send / receive methods 0x3AB000..0x3AE268, the
  player-object sender around FUN_0050F3E0's +0x74 "fresh" byte, and the race vt slots used online: vt+0x4C
  FUN_003F9008 / FUN_003F5990, vt+0xA0 FUN_003DEF08).
- Online-only game rules already noted in docs: traffic limit 40 / 30 (traffic.md "Limits"), props frozen against
  non-type-4 objects (DAT_00617F50, city.md 732), laps and racer count when a slot leaves (race.md vt+0x4C), team
  modes, `n` stat keys (damage.md 149), network placement of the grid (race.md 499), random-race set-up
  FUN_003D3A68 (session +0x108, AI-06), the remote player's audio group (audio.md 584).

### What a PC port can reproduce

- **Online as shipped: no.** Sony's DNAS servers and GameSpy's master / NAT / presence services (closed 2014) are
  gone. Community re-implementations (e.g. OpenSpy) exist but are third-party services; the PC
  port would not use DNAS at all.
- **LAN between two instances: feasible in principle.** The race itself is peer-to-peer over UDP with the input
  record above; the host sends the set-up packet. A port could keep the game's own message layer (host / peers,
  set-up packet, input records, join / leave / host-selected events) over its own UDP sockets and a LAN discovery
  broadcast, skipping DNAS, ezNetCnf and GameSpy. Not traced yet: whether the PS2 LAN path itself skips DNAS /
  GameSpy (start: MenuNetworkSelect `mcNetworkSelect`, the `LAN_Play` action, then which init the LAN branch calls),
  the net2 wire format (message ids, headers, reliability, tick / frame sync), and whether the simulation is
  lockstep-deterministic or corrected. Because the port's physics (Rapier, f32 on x86) will not be bit-identical to
  the PS2's, a pure input-lockstep model would desync between two PCs unless both run the port (identical builds
  are deterministic only if the port itself is deterministic across machines).
- Estimated size: large (front-end screens ≈ 15 menus, the session layer ≈ 100 functions, race online rules
  scattered across ~20 sites, plus a transport). It is M-04's scope, after the port.

### Decision for the user

M-02 already decided "port as-is, revisit networking after the port". The open question to frame now:

> When networking is revisited (M-04), which target?
> (a) none: network stays hidden (current state, matches a console without a network adapter);
> (b) LAN / direct-IP play between two copies of the PC port, reusing the game's session and input-record
>     design but a new transport, no DNAS / GameSpy / clans / stats;
> (c) (b) plus internet play through a relay or a community GameSpy replacement (third-party dependency).
> And: should X-23 be closed now by moving its network half to M-04 and its split-screen half to M-01?

## 3. GU-60 and GU-67

- **GU-67 (autocross 599 / 600 for non-local racers)**: FUN_003F20F0 gives every non-local racer 600 at set-up
  and FUN_003F26C8 599 in the results. Offline autocross has no opponents (FUN_0034B3A8 / race.md "Autocross"),
  and split-screen players are local, so a non-local racer exists only in a network game (remote players).
  Close by: (1) recording that the path is network-only and moving it to M-04; (2) moving the real split-screen
  remainder, per-local-player splits / deltas / best lap in `autocross.rs`, to M-01 (gap 8 above).
- **GU-60 (racer +1, out / arrested)**: the exe-wide byte-store search (2026-12-06) found no single-player
  writer; rechecked here: 0x3AB900 is the net session's +0x71 (FUN_003AB8D8, a ctor), not a racer. Not covered by
  that search: stores of a register value or wider stores (sh / sw at racer +0) and block copies into the racer
  records (e.g. a network race-state message). The online race hooks found here (vt+0x4C FUN_003F9008 / FUN_003F5990,
  base FUN_003DEE48, vt+0xA0 FUN_003DEF08, vt+0x9C FUN_003DEEE8) do not write +1. To close: (1) a disassembly scan
  for `sh` / `sw` / `sd` to offset 0 of racer records (race +0x98 + slot·0xA4 and the +0x5BC list) and for
  memcpy-like calls (FUN_00432xxx copy routines) whose destination is a racer record; (2) if none, close as
  "network-only or dead", with the port's behaviour (never set) unchanged. Either way it is an M-04 item.

## Recommendation for X-23

Close X-23 by redistribution: split-screen remainder → M-01 (gaps 1..8), network → M-04 (with the decision above),
GU-67's non-local finishes and GU-60's writer → M-04 notes. Also fix M-01's line "The layout's writer was not found"
(it is FUN_0034C870).

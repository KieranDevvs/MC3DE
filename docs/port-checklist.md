# MC3DE — PC port checklist

The complete list of work between today and a full native PC port of *Midnight Club 3: DUB Edition Remix*
(PAL SLES-53717). Tick items (`[x]`) in the same commit that completes them. Every item has an ID (e.g.
`R-12`) so commits, docs and issues can reference it.

- `[x]` done and verified (tests, a screenshot or a documented finding)
- `[ ]` not done; `(partial: ...)` notes what exists so far
- Progress per section: `./tools/port-progress.ps1` (counts the boxes in this file). The overall count below is
  kept current by `./tools/port-progress.ps1 -Update` in the same commit as any tick; a test fails when it is stale

**Progress: 450 / 458 items checked (98%)**

**Definition of "complete port":** a player with their own disc runs one setup step, then plays the whole
game natively on Windows (and ideally Linux): every city, every race and career mode, all cars and
customisation, the full front end, HUD, audio, music, cutscenes and videos, saves, split-screen, and PC
controls, at any resolution and frame rate, with no PS2 code or emulation at runtime.

**Architecture (decided):** Rust engine (`engine/`, wgpu: Vulkan/DX12/Metal/GL); .NET tooling (`src/`) reads the
disc and exports engine assets. No game data or decompiled game code in the repository.

## Known guesses to replace

Rule (2026-12-01): nothing is guessed. Every behaviour and constant is reversed from the executable or data. The
values below are interim placeholders that keep the engine runnable; each must be traced and replaced.

- [x] GU-01 Engine sound: replaced by the traced model (sample RPM ranges, crossfade, curves, warble, boost, shift gains)
- [x] GU-02 Engine sound: `.td` index -> SBlk sound -> tone grains decoded (`.mc3bank` v2 sound table)
- [x] GU-13 SCREAM mixing (audio.md "SCREAM voice volume and pan"): traced and ported: SCREAM.IRX 0xE4A8 multiplies
      the sound, tone and play volumes linearly (258·v1·v3/127 · v2/127, 32766 at 127/127/127) and adds their pans
      into a table (0x111DC, 16383·(cos, sin)(k/2°), angle = pan + 90, `mc3_audio::pan_gains`), and the register
      conversion 0xEDD0 squares each side for volume groups below 15 (all bank sounds: groups 0 / 12 / 13), the
      caller halving it to the 0x3FFF full scale. With the EE's √v (FUN_003C89F0) the amplitude is
      v · (s_sound · s_tone)² with pan gains cos² / sin² (0.5 each at centre); the SPU2 path adds no attenuation (SNDSCRM init: core 0 / core 1 MVOL 0x3FFF, core 1
      AVOL 0x7FFF, effect returns 0; SCREAM's group-16 master setter, export 13, is never called by SNDSCRM, which
      sets only groups 0 / 12 / 13), so the mixer master is 1.0 (was 0.8). SNDSCRM's group volumes stay at unity:
      only its command 0x100A sets them ((x + 5000)·1024 / 5000 for groups 0 / 12 / 13) and no EE code sends
      0x100A. Output mode is 0 at init (AUDVAG 0xF48; the sound mode option changes it, GU-89), whose rear half negates the
      smaller side on a new voice and keeps it negated (3 shipped tones pan behind: 180° ×2, 207°); ported in
      `pan_gains`. The sign smoothing for a voice whose pan moves between front and back (0xE600..0xE6E8) needs
      positional panning, which belongs to X-18
- [x] GU-14 Engine-sound inputs traced: warble gate = car wheel count (car +0x18) ≥ 4 and owner +0x5E == 0 (0 for
      the player: the player setup writes 0 at 0x50BCF0, the other vehicle setup 1 at 0x4164B0); rev gate = the
      wrapper's vtable +0x38 = airtime car +0x154; boost ratio = engine boost timer +0x1C / BoostDuration (data +0x20)
      (was rpm / max rpm); exhaust load = |torque| / torque at OptRPM (FUN_002D0B20); gears 0 R / 1 N / 2.. forward
- [x] GU-15 Cars without a vehAudio record: none. The vp_d_x packs (tags +0x1308) and the SL500 / SL55 AMG packs
      (tags +0x200) use other packer builds' tag sets; with them all 94 cars export vehAudio, the car-sim tune and
      the collision bound (VehicleAudio.TagDeltas)
- [x] GU-03 RPM source: the ported car simulation drives every car (all 94 have a car-sim tune), and the engine
      sound reads its engine speed, load and gear directly. The interim road-speed coupling remains only as a fallback
      for a car without an exported tune. (Whether custom rims change the wheel radius at runtime belongs to the
      upgrades, GU-06.)
- [x] GU-04 Skid (audWheel), surface (drive loops, surface skid samples) and collision (audImpact) models traced and
      ported; with the car simulation the wheel inputs are the traced ones (skid +0x168, suspension velocity,
      contact, surface sound id and SndFx). Resolved 2026-12-07: (1) the burnout amount (car +0x150, the ported
      start-line and burnout steps, GU-17) now reaches the tyre model (audWheel +0x50) for the player and the
      opponents. (2) The fluid flag (buoyancy car +0x0C bit 0) is set by the world contact handler FUN_001BB508 (the
      only caller of the buoyancy vt+0x18, at 0x1BB5AC): when the pair's first contact material has `depth` ≥ 1
      (FUN_001BBB20; of the 29 physicslib surfaces only `death`, on 580 city polygons) and the car is not yet in
      fluid, the level = the contacts' mean point (FUN_004A3168); it is cleared by the buoyancy vt+0x10 in the wreck
      recovery (owner update FUN_002C35F8, 0x2C3B94). Ported: `Car::fluid_contacts` / `Car::in_fluid`, and the tyre
      surface sound forces id 6 while it is set. The handler's other effects (the wreck it forces, the HUD message
      and sound) are damage behaviour, moved to F-17. (3) The collision sound's velocities: the world step
      FUN_004F2630 (world DAT_0070E518, class 0x6348C8) runs per substep FUN_004E9820 (instance pre-updates),
      FUN_004E9B50 (collision: pairs built in its 0x2170-byte stack context, resolved by FUN_004EACC0, which
      accumulates impulses and calls each side's handler vt+0x4C through FUN_004F2440; FUN_005BDCB8 forwards it to the
      listener's +0x14, the car's FUN_0041C420 → FUN_002D2CC8) and only then FUN_004F24E8 (each instance's body step
      +0x10, integration). So the callback reads the velocities before the step's integration, as the port does
      (relative velocity before the Rapier step, impulses after it). The audImpact fade scale +0x34 is 0 (only the
      constructor writes it, 0x44E108), as ported. (4) The callback's other branches belong to their items: damage
      F-17 (ported in `Car::collide`), crew speech A-07, rumble I-04, sparks R-18.
- [x] GU-05 Music: songs now come from the default channel's cruise playlist (`sd.play`, 113 songs) with the game's
      pick rule and the Music group level from `volumegroup.mix` (0.64). The engine's mixer master is now 1.0 (GU-13: the SPU2 masters are
      at full scale). The game's options are SFX / Voice / Music / Player Vehicle floats 0..1 at
      SFX DAT_006E066C, Voice 0670, Music 0674, Player Vehicle 0678
      (labels from FUN_00384390), defaults traced in the options reset FUN_004BC790: SFX 0.8, Voice 1.0, Music 1.0,
      Player Vehicle 0.6, each clamped and rounded to tenths by FUN_004BD288. (Corrected 2026-12-14: FUN_003D8678 is
      the race's density apply, not the volumes: DAT_0061B170 is the road graph (FUN_005041F0 its roads' cars per
      metre) and FUN_0045E180 the pedestrians' caps, with the session levels FUN_004B9820 / FUN_004B9918;
      traffic.md "Race density".) Each sound's volume getter FUN_00208678 multiplies by
      option[category] (the copy at 0x6F2CC0 made by FUN_004BBE80); FUN_00205EE0 gives "Player Car" / "Player Car
      Impact" category 3, "Speech" 1, "Music" 2, and the rest 0. The engine applies the defaults: player-car sounds
      × 0.6, music × 1.0. SFX has no engine consumer yet; music draws from the shared `rand()` seed, GU-35). Resolved
      2026-12-07: the channel DAT_006144D0 (static 5) is changed only by the options spinner FUN_001AD8E8 (from the
      widget callback FUN_00384338, vtable 0x65B50C), which wraps it over the six channels, stops the song and takes
      the channel's race list; DAT_006144CC is only ever written 0 (0x1AD928 / 0x1AD940), so the random pick always
      applies. Ported as the `music_channel` setting (`--music-channel`; the menu itself is S-04). The race-over
      switch: audio event 10 is sent by race state 6's enter FUN_003EE308 (corrected 2026-12-14 from the Tournament
      task's update FUN_004A7B60, which sends it again in state 8, audio.md), so it needs no results screen;
      FUN_001AD350 then plays a `transitions` stinger, takes the won / lost race-over list
      by the place FUN_001A4DC8 (racers with time ≤ the player's, unfinished 999999; `race::finish_place`), sets +7
      (no more titles) and starts `PostRace` (event 4); the session reset FUN_001A43E8 → FUN_001AD2A0 at each race
      load stops the song, turns `PostRace` off at once (FUN_0020A1E0) and restores the race list. Ported
      (`GameAudio::race_over`, `music_race_start`); checked live: the Rap channel loads its 29-song list and plays.
      The race-over path is covered by unit tests only (no scripted race finish). The channel's persistence belongs
      to the profile (S-01)
- [x] GU-06 Vehicle handling: the game's car simulation (carsim) now drives cars that have a physics tune: input step,
      wheel probes, suspension, bristle tyres, drivetrain with limited slip, engine/clutch/shifts, automatic gearbox,
      aero, and the body's own velocity step (implicit suspension damping FUN_0057AA18 → FUN_00579E10 including
      its + sign on the linear coupling, speed limits 500 m/s and 4π rad/s; Rapier then only moves and collides
      the body), engine reaction torque, axle anti-roll bars (FUN_0026C190; the tune constructor (0x2612E0 /
      0x2E0038) always allocates both axle blocks with the defaults 2.5 / 0.25 (FUN_0026C488), and FUN_0025E568
      creates each axle whenever both wheels of its pair exist, so a car without an Axle block gets default axles,
      as carsim does), the wrapper's kinematics (airtime car +0x154, aero scale WCC/WD0; and the bound friction/elasticity
      blend: owner +0x18 is the phInst, whose matrix starts at +0x10 (FUN_004DB030), so +0x20 is the body's up y;
      friction (BoundFriction − 1)·g + 1, elasticity (BoundElasticity − 0.25)·g + 0.25 with g = max(up y, 0), WD4
      elasticity while airborne > 0.25 s or aero scale > 1, set on the chassis collider each frame; WD0 also
      applies while upside down). Arcade layer ported (rest:
      GU-17). Surfaces ported (city polygon material → physicslib surface → wheel grip, drag, bump, sink;
      every physicslib file loads as a SURFACE whatever its `type:` line, FUN_003A9628). Upgrades: the blend level carcfg +0xDD starts at 0xFF (−1) in the carcfg reset FUN_004ADC38, so t = max(0, −1 / 100)
      = 0 and an un-upgraded car uses the stock tunes, as the port does; its other writers are the race-opponent
      `ModValue` (FUN_003D6E88 via setter FUN_004ADD20), the AI performance scaling (0x3F67E4) and front-end copies
      (0x3D48D0, 0x3D78C0, 0x3E87F8), so upgraded blends belong to V-10 / C-04. Custom rims and tyres do not
      change the physics wheel: the wheel reset FUN_00267A80 sets the radius +0x10C from the tune's WheelFront /
      WheelBack +0x04 (vehicle-setup.md §2.7), while the carcfg sizes only the drawn tyre (car-definition.md "Tyre
      size"). Gravity traced: the collider's vt+0x1C (FUN_004DB7C8, vtables 0x6344A8 / 0x624CD8) adds
      mass · scale · −9.8 to the body's force accumulator +0x94 (FUN_0057B000), the one the car forces use, with
      the scale from archetype +0x3C (getter vt+0x38 FUN_005E4E50, setter vt+0x44 FUN_005E4E20 ← BoundGravity),
      as carsim does.
      All 94 cars have a car-sim tune (GU-03), so the Rapier ray-cast fallback for tune-less cars is never used
      for game cars
- [x] GU-16 carsim interim choices (all resolved 2026-12-06): the axle
      anti-roll (FUN_0026C190) runs after the tyres. No caller was found: the only reference is the axle vtable
      slot 0x62550C (+0x14), no jal targets it, and no loop over the car's axle list (+0x28 / +0x2C) or load of
      car +0xF0 / +0xF4 calls slot +0x14 (only setup +0x0C, reset +0x10 and the destructor). Re-checked 2026-12-01: FUN_0026C190's address appears only at 0x62550C; no other vtable shares the axle's slots (0x26BDB8 / 0x26BE60 / 0x26BE10 occur once each); the slot +0x14 calls in the car-sim range 0x25D000–0x26E000 act on other components or refcounted objects; and every +0x14 call on an object loaded from +0xF0 / +0xF4 elsewhere is in UI code (0x34E800..0x37D294) or FUN_005BF380, which walks +0x130..+0xEC of an object whose vtable sits at 0x628968, not the car sim. So it never runs on
      the PS2, and the port no longer applies it (resolved 2026-12-06: with and without it all 94 cars' garage launches
      (scratch/allcars.sh), the straight-line test and a hard 350Z turn at 90 km/h were identical to 0.01; only the golden
      `atlanta_drive_4s` frame moved, the car 0.1 m further along after 4 s, so its reference was refreshed; `axle_roll` is kept
      for reference). Resolved: the steer sign (A(0) from
      the DualShock LX byte, 0 = left, so steer is positive right; FUN_0023F7B8 turns the wheels accordingly), the
      per-frame order (dispatcher FUN_002C3338), the force point (traced wheel centre), the moment reference
      (origin + R·CenterOfMass), the chassis collider (the car's type-3 hull bound
      from its main pack, as a convex hull in model space; bound.vt+0x28(ModelOffset) is traced: FUN_0046BCA8 stores
      it as the bound's CG offset, and FUN_004DAE98 places the instance at body − R·offset, so the geometry stays in
      model space and the rigid body (pivot, velocity and gravity point) is at ModelOffset (z = axle midpoint);
      the arcade pivots use r = P − body position; `CarSim::cg_offset` is that pivot and Rapier's centre of mass. The
      tyre / damper moments are taken about the instance position + R·CenterOfMass, as FUN_00269E48 computes the arm
      (wheel centre − owner +0x18 → +0x34 − R·CoM; FUN_0057AC30 only sums the torque), corrected 2026-12-02 (GU-47):
      the earlier pivot + R·CoM reference put the wheels about 0.5 m under it and rolled cars over in hard slides. With
      it, all 79 four-wheel player cars drive upright from the Atlanta garage spawn at full throttle (2 s: 40..116
      km/h, roll ≤ 0.07); the S7, Hummer, Yukon and Fleetline are slowed by impacts at the first crossing (traffic,
      e.g. 58 kN·s for the Hummer at 1.67 s), not by a stall.
      On flat ground at full throttle the cars drift slightly off a straight line (at most 0.03 rad in 3 s,
      `vehicle::straight_line_tests`, run with --ignored); the drift grows with wheelspin (about 0.006 rad at 0.8
      throttle) and does not change without the engine reaction torque, surfaces, axles, hull or arcade layer, and
      the wheel mounts are mirror-symmetric, so it is rounding-level asymmetry amplified by wheelspin, not a
      missing per-side term. In the Atlanta garage spawn drive (scratch/allcars.sh) the G35, Viper and Fleetline
      catch the nearby wall),
      the wheel mounts (the vehicle skeleton's wheel bone positions, the same records the
      tyre export uses; slot → bone order from the game's naming: the vehicle-model builder FUN_0021F988 fills a
      left array with `whl_l%d` and a right array with `whl_r%d` bone records (0x1C bytes, bone index +8, position
      +0x10), and the skeletons name whl_l0 / whl_r0 front and whl_l1 / whl_r1 rear, so whl0 = left front, whl1 =
      right front, whl2 = left rear, whl3 = right rear, as carsim orders them; the player model's M+0x3824 /
      +0x3844 need no store: they are two 8-pointer arrays in the car pack itself, relocated by the model fixup
      FUN_003073B0 (each non-null entry += the pack base), so the left / right wheel records come straight from the data)
- [x] GU-17 Arcade layer: ported turn assist, Spin180/Reverse180, brake-drift, drift thrust, airtime and the
      two-wheel lean (stunt button WEIGHT_XFER, controls.md §3), and air control (H: the player car's vtable is the
      wrapper's 0x6278F8, whose +0x38 returns the airtime car +0x154, so H runs with the stunt button held after
      0.1 s airborne; obj4 +0x5E (q) is 0 for the player car, see GU-14); burnout-only branches are inactive in free driving. The
      lean's end test car +0x68 → +0x10 → +0x10 < 0 is traced (collider → matrix → up y: upside down) and ported.
      The pre-race burnout mode (car +0x15C bit 0) is part of the race start: only FUN_002DDBD8 ramps car +0x150,
      and only in that mode with RPM > OptRPM while the countdown (DAT_00619DB8 +0xC) is above −1; otherwise it
      zeroes +0x150 / +0x14E / +0x14F, so in free driving the burnout branches are inactive exactly as in the port.
      The mode moves to G-02 (race start); the burnout-only branches A1 and G are ported. Resolved: the brake-drift's controller steer in+0x18 (V+0x18 = owner +0, the controller,
      stored at 0x50C33C) is C+0x18, which the controller copies to car +0x6C each frame (controls.md step 16), so
      the port's car steer is the same value outside the wrapper's special modes (car +0x15C flags)
- [x] GU-18 Player controller (docs/formats/controls.md): pedals, reverse, steering shaping (speed scale, SteerRate,
      DriftRate) and handbrake ramp follow the traced code with each car's driver tune (pack root +0x98); flag Q
      (FUN_002C31D8) traced: wheel count == 2, i.e. bikes, false for cars; steering option g (DAT_006E0660) traced:
      the Steering Sensitivity menu option (FUN_0034FF80 shows round(10 g)), stepped by 0.1 in −1..1 (FUN_0034FD70 →
      setter FUN_004BBDA8, options +0x2C8 of 0x6E0398), default 0 (options reset FUN_004BC790); settings
      `steering_sensitivity` −10..10; the gearbox mode is a setting (I-03); arcade stick Y (axis 1, air pitch): the PC
      keyboard map binds STEER_AXIS_UP_DN to (0, 0), so A(1) is digital 0 on the keyboard. On a pad it is the left
      stick through the PS2 map (DVC 9 KEY 1, up = negative). The action XOR mask byte is 0: only the binding
      constructor FUN_0050AF78 writes it (it zeroes all four bytes of the 40 actions), and nothing in the
      controller code writes it again
- [x] GU-07 Chase camera: the traced camTrackCS path is ported (docs/formats/camera.md: sense of speed, hill pitch,
      goal incl. the airborne velocity direction, approach rates, position/angle smoothing, near/far limit,
      collision). ReverseOn and MinMaxOn are 0 in all 496 shipped tunes, so those stages never run. The base reset
      (0x591048) sets +0x154 FOV offset = 0 and +0x158 distance scale = 1, and the constructor FUN_005917F8 / reset
      0x591C18 zero +0x1B4 (no other writers). The FOV is vertical with the display aspect (FUN_005311F0 /
      FUN_00527DE0, camera.md "Projection"). Near / far planes: the camera's own +0x8C / +0x90 (FUN_005917F8: 1.0 /
      1600 for chase1..4; reverse tunes 0.5 / 1600; POV 0.1 / 1600), also used for the collision sweep radius
      (near · |(tan·aspect, tan)| + CollideFudge). The jolt is inert in play (its timer +0x150 is never started for
      these cameras, camera.md)
- [x] GU-08 Fog (now traced, city.md: FUN_00257D78 / FUN_002AE4F8): linear from `fog_start` to `fog_end`, capped at
      `fog_clamp` (the earlier 1 − clamp scale was wrong); every city pass has PRMODE FGE (FUN_00256268), so additive
      lights are fogged towards the fog colour before blending (engine fixed). The fog distance is now the view depth (clip w), as VU program 14
      and program 0 compute it (vu1.md "City fog"). The lightning flash added to the fog colour (FUN_0025BFF8) is
      always 0 in the shipped game: the sky hat's active flag +0xA8 is only ever cleared (FUN_0025BD40, the reset)
      and nothing stores a strike time at +0x9C (weather.md "Lightning flash"), so leaving it out is exact
- [x] GU-09 Tyre width: traced (car-definition.md "Tyre size"): width = 0.195 + 0.02n m (DAT_00619A18, the `tw_195`..
      `tw_355` names), diameter = rim diameter / profile ratio (FUN_004AF978), and the car draw scales the tyre model
      by (2 · width, diameter, diameter) (0x2F864C); `CarConfig.TyreWidth` / `TyreDiameter` in the car export
- [x] GU-10 City blend-pass alpha reference `DAT_00615B3C` = 0xCC in the image (no writer; read at 0x24B9CC and
      0x256984), i.e. AREF 102 of 128 for the foliage pass 0x40
- [x] GU-11 Window layer bake in the WPF viewer: the invented mean-colour layer is gone. WPF 3D meshes carry one
      UV set and take no custom shaders, so the layer (sampled at the second UVs, × tint × base alpha) cannot be
      drawn there; the viewer's baked city now keeps the window shader's base pass only (opaque: the base alpha
      is the pane mask) and reports the omitted layers in its warnings. The engine draws the layer exactly from
      the unbaked export
- [x] GU-19 Free-roam spawn: the car starts at the city's first `.reset` point ("Garage", position and heading, as
      FUN_003DC558 places a single player; F-72). The height is traced: FUN_0051B618 keeps the file's y and
      FUN_002DCFD8 casts a ray from y + 1 to y − 3, putting the car's origin on the hit point (else the file's y), so
      the engine's +0.6 m is gone. On that hit the car is aligned to the ground normal as the game does
      (`vehicle::ground_aligned`: right = n × forward(heading), forward = right × n; the game round-trips it through
      Euler angles, FUN_0023FB18 "zxy"). Resolved:
      - (resolved: the local-z shift `obj+0x1C × 0.5 − obj+0x28` uses obj = *(car pack root+0xC), a box with max
        at +0x14 and centre at +0x20, so max.z / 2 − centre.z: 1.004 m for the 350Z. The exporter writes it as
        `extras.mc3.spawnShift` (CarDefinition.ReadSpawnShift), and the spawn applies it before the ground ray.
        Cars exported before this have no value and use 0 until re-exported.)
      - moved: the rewrites of reset point 0 by race starts (FUN_003D3A68 / FUN_003D49D0 / FUN_003DFA68) go to G-02,
        and the career's saved `CruiseStartData` (career +0x20; FUN_004C6A08 / FUN_004C7318 are the career profile's
        load/save serializers) to G-04 / S-01; without a race or a career save the game starts free roam at reset
        point 0, as the port does
- [x] GU-20 HUD: the tachometer's vehicle-class-6 override is applied (max RPM 12000 when the car's class is
      `sportbike`: FUN_004B21C0 on DAT_006E0170, built by FUN_004B1430 from `tune/vehicle/vehicle.lst` with the class
      name table 0x619A40; `hud::vehicle_classes`). The per-frame draw order is traced: each element's vt+0x30 draw,
      in the manager's list at 0x2724D4..0x27266C, runs … tachometer +0x2C, +0x30, gear +0x34, speedometer +0x28,
      +0x60, +0x64, local map +0x18 …, and the engine draws them in that order
- [x] GU-21 Local map: the zoom mode is the player controller's C +0x48 (the map reads *(*(P +0x14)) +0x48 at
      0x2864AC with P from FUN_00514528, P +0x14 the owner and owner +0 the controller); the controller constructor
      FUN_0050C9E0 sets it to 3 (auto) at 0x50CA7C, so the engine's auto zoom is the traced default; no code that
      changes it in play was found (no MAP_ZOOM_IN / OUT press-edge reader; options +0x2B0, getter FUN_004BDA08,
      default 0, selects the map's heading-rotation path at 0x283B18 / 0x2869BC); zoom smoothing applied at
      the game's 60 Hz per-draw rate (s^(60·dt), hud.rs); the 2D border/mask transform does
      not reach the map quad (traced: FUN_0052E5E0 loads it as the camera matrix for the border draw FUN_00286D78,
      and FUN_00286368 reloads the map's own view, map +0x50, with FUN_0052E160 at 0x28668C before the quad and
      icon draws FUN_0027D3F8 / FUN_00282E68); Tokyo's rectangle is now read (FUN_002580B0 index 3: the
      city root's +0x238 min / +0x244 max, x −1920..1640, z −1360..1360, exported as `extras.mc3.cityBounds`); icons
      other than the player arrow (checkpoints, garages, opponents, cops) come from the career location list
      (FUN_0028A7E0, F-75) and race state, so they move to U-05
- [x] GU-22 Trains: the body (`train.shadert`; Detroit `body.mesh`, Tokyo / SD `main.mesh`, chosen by mesh name since
      the export does not carry per-primitive shader indices) now uses a Train pass: the diffuse where its alpha
      passes GREATER `alpharef 5` (AREF (5 + (5 >> 7)) >> 1 = 2 of 128; was 5 of 128 until R-08) (pass 3: ps2blend 0 0 As Cs = Cs, failalpha depthonly) and the pass-1 base colour
      22,22,22 elsewhere (the .type gives `none` for textures %1 and %2). The base colour scale is traced: the
      `.shadert` parser (0x2B17D4) stores `basecolor` R, G, B as raw bytes and A as (a + 1) >> 1 and emits them as the
      primitive colour (FUN_002B04B0(ctx, 8, rgba)); an untextured pass writes that colour as is, so 22,22,22 is
      22/255. The PS2 section of `train.shadert` has three passes: (1) texture %1, alpharef 127 GREATER, failalpha
      rgbonly, basecolor 22,22,22,127 (alpha 64, so the test fails and only RGB is written, no depth); (2) texture
      %2, texgen reflect, `ps2blend Cs Cd As Cd`, basecolor 255,255,255,127, alpharef 127 / rgbonly; (3) texture
      %0 (the diffuse), lighting dir, `ps2blend 0 0 As Cs` (= Cs), alpharef 5 GREATER, failalpha depthonly. The
      `.shadert` parser (FUN_002B0AC0) resolves texture names through the texture dictionary DAT_0070E56C vt+0x0C;
      `%n` parameters are bound per material instance; a parameter the .type leaves unset is looked up by the name
      "none" (FUN_002AFC18 → DAT_0070E56C vt+0x0C into the pass +0x08), and the dictionary lookup (vt+0x0C =
      FUN_002B9B88, vtable 0x6271B8) creates a texture object FUN_002B7038(name) on a miss, which special-cases the
      names: `none` (and any failed load) becomes an 8 × 8 solid white texture (255,255,255, alpha 0x80) and
      `nonresident` a black one (0,0,0, alpha 0x80). So passes 1 and 2 draw with a white texture: GS modulate
      gives pass 1 the colour 255·22 >> 7 = 43 and alpha 0x80·64 >> 7 = 64, pass 2 white with alpha 64.
      `alpharef` is stored raw as render state 5 (0x2B11E4 → FUN_002B04B0(ctx, 5, v)); the pass's state stream
      (id, value) is decoded by FUN_002B1F40 into DAT_70000060[id], so state 5 is the render-state AREF slot
      +0x74, converted to GS as (v + (v >> 7)) >> 1 (city.md): 127 → 63. With alpha 64 both white-textured passes
      pass the test and blend 50 % (blendset normal / Cs Cd As Cd), the first over the background. `lighting` is render state 1 (none 0 / dir 1 / point 2, 0x2B1250..);
      pass 1 has no `lighting` line, so it keeps the current state 1. The defaults table 0x615D10 (copied in by
      FUN_002A4EF0, which the scene renderer calls per object for some slots) has state 1 = 0 (none), but between
      passes and materials the array DAT_70000060 persists, so pass 1 can inherit `dir` from the previous train
      car's pass 3. The trains are scene slot 6 (FUN_0022FF80, mask 0x20, vtable 0x624F78: begin FUN_0022FFD8, draw FUN_0024A668
      walking the node list, each train segment's draw FUN_00213DD0); the scene renderer resets the defaults
      (FUN_002A4EF0) once before slot 6, and nothing on the segment draw path calls it, so state 1 carries over
      between cars and materials: pass 1 runs with the lighting the previous pass left (`dir` after any train
      pass 3), `none` only for the first draw of the slot. Not yet traced: the VU lighting result for a lit base
      colour, so the engine keeps its opaque 22/255 base. Interim:
      the reflection pass (texgen reflect with texture %2 = none) is
      not drawn; the interior / ads / people meshes (`train_inside` / `train_people`: alpharef 5, failalpha
      depthonly; `train_ads`: alpha always, rgb only) and `train_shadow` are drawn opaque (R-08/R-09); a `type: box` bound's box as centroid ± size / 2 is now traced (the reader
      FUN_0046D8A0 → FUN_0046DB00 makes the 8 vertices centroid + corner[i] × size; the static initialiser at
      0x475160 fills the corner table 0x6D9138 with (±0.5, ±0.5, ±0.5) in the order +++, −++, −−+, +−+, ++−, −+−,
      −−−, +−−); train cars are render-interpolated (W-05). Moved: the lit, blended passes 1 / 2 (white
      `none` textures, directional lighting carried over between cars, the VU lit colour = clamped light dots ×
      material colour; vu1.md) to R-13, the interior / ads / people / shadow meshes to R-08, and the train cars'
      render interpolation to W-05; the engine's opaque 22/255 base stays until R-13
- [x] GU-23 Road reflectors: resolved: the PS2 frustum tests (COP2 `vclipw.xyz` of M · p against w for the
      matrices at 0x70000790 / 0x700007D0, w from the rail half-length / 0.3) are sphere-vs-frustum tests against
      the camera's own six planes (FUN_005318D0 builds the matrices from the viewport's unit plane normals and the
      view matrix; the flag mask culls on any row > w; reflectors.md "Frustum test"), which is what the engine
      does with the same FOV / aspect / near / far. The per-draw colour register DAT_70000080 is render state 8, the slot `basecolor` writes
      (`road_reflector.shadert` has `lighting none` and its basecolor commented out, so the per-stud value is the
      material colour); every vertex colour of `fx_reflector` is neutral (1.0 = 0x80), so whether the program
      multiplies it into the vertex colour or uses it alone, the stud colour is the register, applied by texture
      modulate on the GS scale (byte / 128), as the engine does
      (DAT_70000080) applied as a per-instance multiplier on the model's vertex colour. Resolved: tan(fov / 2) — the
      game reads the viewport's +0x19C, which FUN_005311F0 stores from the same FOV it builds the projection from,
      and the engine takes 1 / proj[1][1] of the projection built from the traced camera FOV, so it is the same value
- [x] GU-24 Particles (`mc3::particles`): the `ptx` tile-sequence flag (params +0x90) — resolved: only the
      constructor writes it (0), so spawns always pick a random tile in StartTextureTile..EndTextureTile
- [x] GU-25 Paper debris (`mc3::particles::PaperSystem`): the spawn matrix 0x6BBB70 is the identity (the static
      initialiser at 0x242898, called by 0x242948, writes the 4×3 identity at 0x6BBB70 and 0x6BBBA0). The general
      axis-angle rotation is traced: the wrapper ending at 0x23F730 normalises the axis (rsqrt) and calls
      FUN_0023F8B8, which builds the Rodrigues matrix with rows (t·x² + c, t·xy + s·z, t·xz − s·y), … (t = 1 − c).
      Applied to the rows (v·M), that is glam's `from_axis_angle(axis.normalize(), a) · row`, as ported
- [x] GU-26 Roadside debris in the engine: the draw states are the traced ones (TEST ATE / GREATER / AREF 5 / AFAIL
      FB_ONLY, ZTST GEQUAL, Z write on, ALPHA 0x44, frame alpha masked; FUN_0052E678(0, …) = VU lighting off, which
      the engine's unlit vertex colours already match). The rail frustum test FUN_00531710 (camera near / far
      +0x13C / +0x140 and four side planes +0x14C..+0x168) uses the chase camera's view-projection, built from the
      game camera's near / far / FOV (GU-27), and the occluder test FUN_0039E8E0 is ported (`mc3::occlusion`, occlusion.md). Fog (resolved below): the fog switch is
      traced (FUN_0052EE00 sets bit 0x8 of the draw-state word, which VU program 20 tests for per-vertex fog with the
      mem 32 parameters, vu1.md), but the debris draw (FUN_001CEED0's state set-up) does not call it, so it inherits
      the previous drawer's setting, which is not traced: FUN_001CEED0 is slot +0x14 of the manager's vtable
      (0x623F48; the manager DAT_00614638 from FUN_001CE4D8) and calls the paper draw FUN_001F1A58 → FUN_001F2A90
      itself, so the manager runs from a per-pass list of scene objects in registration order; the frame's update
      block at 0x1A3C78.. (FUN_003920C8, FUN_0038D330, FUN_001F14F8) is the update phase, not the draw. The scene
      renderer FUN_0024A810 runs pass bits 1, 2, 4, 8, … and, per pass, slots 0..N of DAT_00615B08 (one object per
      slot, set by FUN_0024A770) whose mask (+0) has the bit, calling vt+0x0C / +0x14 / +0x10; slots ≥ 7 except 8
      first switch to the render context 0x61C2B8 (FUN_00526D00; no init function, so fog is untouched). The debris
      manager is slot 0xB with mask 8 (pass 8). Fixed slots: 1 FUN_001DA940, 4 FUN_0038BD68 (city props), 6
      FUN_0022FF80, 10 FUN_003071A0 (mask 0x594, not pass 8), 12 FUN_001DD868, 13 FUN_001C7CE8, 14 FUN_001DBEC0;
      the slots of seven pack-loaded objects (FUN_00222BF0, FUN_00230170, FUN_0024C4D8, FUN_00257160, FUN_0025C948,
      FUN_0038F3A8, FUN_00466798) come from their data. Fog setter census (FUN_0052EE00): 33 calls set 0; set 1 at
      0x1C2710 (then 0 again), 0x1CCEE0 (slot 14's draw, after the debris), and in the state-default sequences
      0x1C303C (no caller found) and 0x1D961C (frame level, from 0x511C74); 0x1CD46C / 0x3210E4 pass variables. Resolved:
      pass 4 ends, when DAT_00615B10 is set (the object FUN_0024CE10 creates at game init, 0x1A90FC), with
      FUN_00253F48, which sets the fog bit off; pass 8 then runs slot 1 (FUN_001DA940, draw FUN_001DBD08 →
      FUN_001DB4A8 / FUN_001DB370), slot 2 (city +0x198, vtable 0x6251E8: FUN_00256268 / FUN_00256A60) and slot 3
      (city +0x194, vtable 0x6250F0: FUN_0024B2B0 / FUN_0024BAA8; city root slots read from the pack with the file
      offset p − 0x6800000 + 0x80), none of which calls FUN_0052EE00 (nor do the other data-slot classes' code
      ranges), so the debris draws with fog off; the engine's debris layers use `vs_unfogged`
- [x] GU-27 Particle fog in the engine (`mc3::particlefog`): sprites are view-aligned squares of half-size
      `m_particleSize` at the centre's depth (corrected 2026-12-21 from 0.25 ×, the guard band, vu1.md), now traced (VU1 program 21, the sprite microprogram started by
      MSCAL 0x0C: clip-space corner offsets from the table FUN_0052C998 builds, ±0.25 × the projection scales × w;
      vu1.md); the blend mode (0 / 2) and the UVs (tile-grid table DAT_0061C450[n], 1 × 1 here) are traced. The volume box
      test uses the chase camera's view-projection, whose near / far / FOV are the game camera's (CameraNear 1.0,
      CameraFar 1600, ChaseCamera::matrices), so its planes are the game's apart from the PC aspect ratio (PC-01);
      the occluder tests (FUN_0039E8E0, volume and particle) are ported (`mc3::occlusion`, occlusion.md)
- [x] GU-28 Movie skip: the rule is traced (FUN_00364A90, `mc3::movie::should_skip`): pad word changes, the strncmp
      name rules, the 0.5 s and 4 s limits, and boot flag 0x619B07 (1 in the data, cleared by the front-end
      constructor FUN_00362F10). Gamepads use the traced pad word (`Input::pad_buttons`). The keyboard follows the
      game's own PC map (`pc_controls_keyboard_only.map`): PAUSE keys (P) are start, POPUP_SELECT keys (Enter) are
      cross, and other mapped keys are plain pad changes (`Input::movie_key`). Volume is 1.0 (FUN_003A0630).
- [x] GU-29 City props (F-22): the prop renderer's begin FUN_0038BE98 is traced.
      - Passes 2 / 4 / 0x40: blend set 0 (normal), ATST GREATER, AREF 0x2D (22/128), fog on. The engine draws props
        in its own `Pass::Prop` (`fs_prop_pass`) after the city's blend slot (pass 0x40, R-08).
      - Pass 8: raw ALPHA 0x01, ATST ALWAYS, AREF 0.
      - The pass of each prop's mesh is traced (FUN_00396DA8, the per-prop draw): the template parser FUN_00395410
        stores the lod flags `alpha` +0x94, `reflect` +0x95 and `ground` +0x96 in the prop type, and the mesh draws
        in pass 0x40 when alpha, 4 when reflect, 2 when ground, and 0x20 when none is set (lights: pass 4 glows and
        0x200 via the type's light count +0x97). Atlanta midnight (decoded classes): 1,726 placed instances with `alpha`
        (163 of them flare cards), 4,075 flagless; no library type sets reflect or ground.
      - Frame order traced (FUN_0024A810): FUN_0024ABC0 sets the default state once (ATST GREATER, AREF 0x6E,
        blend set 0, z test 2, z write 1, cull 2, colour mask 7); then passes 1, 2, 4 … 0x800 in increasing
        order, and in each pass every registered renderer (slot table DAT_00615B08, 18 slots, FUN_0024A770)
        whose mask (+0) has the pass bit runs begin vt+0xC, draw vt+0x14, end vt+0x10 in slot order.
        FUN_00526D00 between them only switches the VU program, so the GS state carries over. The prop
        renderer is slot 4 with mask 0x66 (passes 2, 4, 0x20, 0x40; pass 8 never reaches it).
      - Still interim: pass 0x20 (most props) gets no blend / alpha-test setup in its begin. Corrected: it does not
        inherit from earlier renderers. The scene renderer calls FUN_002A4EF0 before every object in slots 0 and
        2..6 (slot 4 included) in every pass, which copies the render-state defaults table 0x615D10 into
        DAT_70000060 (and forces a full resend). The state ids, from the `.shadert` keywords (FUN_002B0AC0 →
        FUN_002B04B0): 0 cull, 1 lighting, 2 fogblend, 3 blend set, 4 alphafunc (GS ATST codes: never 0, less 2,
        equal 4, …, notequal 7), 5 alpharef, 6 depthfunc, 7 depthwrite, 8 basecolor, 9 colorwrite, 10
        destalphatest, 11 alphablend, 12 failalpha, 13 smoothshade. Table values: cull 0, lighting 0 (none),
        fogblend 0, blend set 0 (normal), alphafunc 7 (NOTEQUAL) with alpharef 0, depthfunc 2, depthwrite 1,
        basecolor 0x80FFFFFF, colorwrite 0xF, destalphatest 0, alphablend 1, failalpha 0, smoothshade 1. So a
        pass-0x20 prop draws with these, overridden by whatever its material's shader stream sets (the
        once-per-frame FUN_0024ABC0 values, ATST GREATER / AREF 0x6E, do not survive to slot 4). Decoded:
        fogblend is GS PRMODE FGE (state apply FUN_002AD1D8 packs id 13 << 3 | id 2 << 5 | id 11 << 6 into
        PRMODE 0x1B) and the prop begin sets id 2 = 1 unconditionally before its per-pass switch, so pass 0x20 is
        fogged; failalpha 0 is `keep` (keep / rgbaonly / depthonly / rgbonly = 0..3). Ported: flagless prop types
        export as `propdefault` (`Pass::PropDefault`, `fs_prop_default`: alpha ≠ 0 passes, failing texels dropped,
        normal blend, z write, fog), drawn before the flagged props; flagged props keep the begin's pass-2/4/0x40
        states (`Pass::Prop`). State changes made by individual material classes belong to R-09 / F-34
      - Corrected 2026-12-20 (GU-124): pass 0x20 does have a set-up. The begin branches at 0x38C01C to 0x38C2A4, pass
        8's: raw ALPHA 0x01 = (Cd − Cs)·As + Cs, ATST ALWAYS. With FUN_0038C520's inverted base alpha an unfaded prop
        has As 0: opaque, no texel dropped, and frame alpha 0, so it no longer feeds the glow. Ported
        (`vs_prop_default`, `fs_base_color`).
- [x] GU-34 Exhaust outlets per car: the exhaust effect (FUN_002ED808) takes 9·dt off the flame timer per exhaust
      outlet. The outlet tables are precompiled in each car pack's vehicle model object (found by its wheel count
      +0x3814; e.g. the 350Z's at file 0x20D0): `carexhaust0/1` bone indices +0x1590, per rear-bumper variant pairs
      +0x2E94 (b<n>_exhaust0/1, picked by carcfg `RearBumperIdx` +0x21 → model +0x118C at 0x2C6A1C), side lists
      +0x2970 with counts +0x1710 (picked by `UseSideExhaust` +0x30 / `ExhaustSide` +0x31), variant count +0x3194;
      the name strings at 0x64AE71 / 0x64AE7F have no code reference (the packer resolved them). With each car's
      default carcfg every one of the 94 cars has at least one outlet (75 have 2, 19 have 1), and with n ≥ 1 the
      flame timer reaches 0 within 1/9 s while the emptied lift-off meter needs about 0.9 s to refill, so the
      engine's fixed 1 gives the game's pop timing for every car
- [x] GU-35 Shared rand(): the game draws from one seed (DAT_006D5558: the exhaust smoke puff and backfire draw in
      FUN_002ED808, the music pick, the load-screen clip, …). Done: the engine's music, sound effects, debris and
      camera effects now draw from one global seed (`GameRand::shared()`), and the simulation / sound stream
      DAT_006D5550 (engine warble and vibration, surface bumps) is one global for all cars (`Lcg::default()`), both
      starting at 1 as the static initialiser 0x41D598 sets them (all other stores are inlined LCG steps, except the
      random-race generator's frame-counter seed and the replay recorder's save / restore, overview.md). Interim:
      the load-screen clip pick keeps a private seed from the wall clock, because the frontend's per-frame draws
      that advance the seed before the first load are not ported; drawn from the shared seed it would be the same
      clip every launch. The sequence also differs wherever an unported system would have drawn. Closed 2026-12-07:
      every non-test draw in the engine now goes through the shared seed (`GameRand::shared`: music, speech,
      traffic, debris, camera effects, exhaust and wheel effects; `GameRand::new` remains only in unit tests and
      the load-screen clip), and the opponent / cop AI's draws, which kept a private copy of the simulation stream
      DAT_006D5550 starting at 0, now step the global one (`Lcg::default()`). The clip is a deliberate stand-in: on the PS2 the seed at the first load depends on
      how many frames the player spent in the front end (its per-frame draws), so the pick varies with the
      player's timing; the wall-clock seed gives the same per-launch variation. Each unported system that draws
      (front end, replay, random races) takes the shared seed as it is ported, under its own item
- [x] GU-38 Traffic port interim values (`mc3::traffic`), closed 2026-12-07. Traced and ported: the pool sizes
      (traffic.md "Pool sizes"); the pools' run-time fields from the packed manager (`<city>_traffic.pck`, which the
      game loads without running the density set-up: SpeedCoeff +0x8C, the axle offset +0x298, the wheel phase
      +0x278; `traffic::packed_pools`; Tokyo's tune-less va_bus_t takes its pool's SpeedCoeff 1.0), so the
      18-wheeler trailer scaling never applies to ambient traffic; the spawn road list (traffic.md "Spawn road
      lists"): the per-road point records belong to the pedestrian manager's own packed instance (FUN_00469700), not
      the traffic's; the traffic's list is the graph's +0x5C object's, rebuilt on the first pass from the roads
      whose bounding circle overlaps view circle 0 (FUN_005004E0) and extended every other frame by the incremental
      scan (FUN_005000D8: 14 roads a call, circle 1, the highway flag from the player's nearest road, the room test
      FUN_00504150), walked by the spawner four roads a call from its cursor (FUN_0021B6C8) — replacing the routing
      cells within 275 m and the random start road the port used; the default view radii (FUN_00500E50: 175 / 275 /
      350 m; the session start FUN_001A3AA8 → FUN_005026A0 resets every view to them, so the front-end presets
      FUN_00502D78 do not apply to a fresh session) with circles 1 / 2 centred 1.5 × the player car's speed ahead
      (50 without a car; the fly camera stands in without a car); obstacle search (FUN_00225450 / FUN_002251B0) at
      traffic, the player car, train carriages and opponent racers; spawn clearance (FUN_0021B308 / FUN_0023D898) and
      the view test (FUN_0021BC88); update levels (50 / 100 / 200 / 225 m) and the round-robin groups. The
      pedestrians, the grid's other members, come with AI-05. Checked: the goldens' Atlanta drive shows traffic on
      the road ahead with the traced list
- [x] GU-39 Shared car textures (F-07), closed 2026-12-07: the cars draw the images the game streams from
      `shared_tex.ppf` slots 0-16; the port binds the same-named plain `.tex` files from
      `vehicle/shared_texture/texture/`. The slot images are not compressed: each slot holds image blocks (0x90-byte
      header with the block length at +0x0C, then indices and CLUT), described by the decal pack's 29 registered
      texture objects (which the car packs point at), placed by a first-fit packing of the registry order; the
      `psx2icon/shared_tex.xbpmap` sizes that suggested compression are the Xbox layout (DXT1 + 256) (ppf.md "Vehicle
      pack slots"). All 27 `.tex` twins equal their slot images pixel for pixel once read as BGRA, which they are
      (tex.md): the C# `Texture.ToRgba` had read every `.tex` palette as RGBA, so every exported `.tex` image had red
      and blue exchanged (e.g. the tl1elgte tail lights rendered blue). Fixed in `ToRgba` and re-exported; test
      `Shared_texture_slots_hold_the_tex_twins`. The two images without a twin (`wingswest_logo_00`,
      `sinal_light_00`) are used by no model
- [x] GU-40 Car paint shader parameters: traced. The car packs serialise the carpaint parameter registry as nodes
      {next, name pointer, value} (FUN_002B3290 builds them, 12 bytes; FUN_002B31E8 finds a name's slot); in every one
      of the 94 car packs the four nodes hold CarPaintEnvScale 0, FresnelMin 0.2, FresnelMax 0.9, FresnelScale 0.99,
      the class defaults (FUN_003B6790), and no code sets them by name (the car-side copies of the names at 0x64B0F5..
      are unreferenced), so the engine's defaults are the game's values. (An earlier reading took the bytes before
      each name as its value; the node's name pointer shows they belong to the previous node.)
- [x] GU-41 Car paint map axes: traced. FUN_002CE830 sets the paint camera with FUN_00530F30 (viewport over the
      256 × 256 target: x scale +w/2, y scale −h/2, so pixel y = (1 − y_ndc) / 2 · h) and FUN_00531418(−1, 1, −1, 1, …)
      (an orthographic projection that is the identity on −1..1), then negates the projection's x and y rows
      (0x2CE970..0x2CEA4C: the quads at camera +0x10 and +0x20), so x_ndc = −X and y_ndc = −Y: pixel x =
      (1 − X) / 2 · 256 and y = (1 + Y) / 2 · 256, the mapping `mc3_assets::paint::add_lights` uses.
- [x] GU-42 Car paint lighting: traced and applied. Carpaint batches' V4-8 stream at header +128 is the damage morph
      data (dent vector biased by 127.5, zone in w's low 4 bits), not a colour. The program's colour is the `lighting
      dir` rig: FUN_002AE2F8(rig) → mem 28..31 (colours, ambient), FUN_002ADC28(model matrix) → mem 24..26 (directions in
      model space / 128), so per vertex clamp(Σ max(0, −d_k · n_world) · colour_k + ambient, ≤ 1) × mem 42; mem 42 =
      basecolor × instance colour × 1.0 because the shader bind FUN_002B1BA0 (from the carpaint vtable +0x28,
      FUN_003B6DC8) writes the template's `texcombine` (modulate2x = 2) into state 0x2D, so a neutral car gets 0xFF =
      255 / 128. The player car's rig is FUN_00258750(`mAmbientVehicleModifier` (manager +0x90 = parFileIO +0x50),
      manager, rig, car, 3) (0x22B7E8). The engine computes it each frame (`Frame::car_rig`) and lights the carpaint
      passes per vertex with it (scene.wgsl); the old vertex-colour × 2 stand-in remains only without a city light grid.
- [x] GU-53 Exhaust nitro sprites (all resolved 2026-12-06) (`exhaust.rs`, R-18): the emitters, outlets, spawn counts and texture are traced;
      the VU sprite program 4 is traced (vu1.md "Sprite program 4", 2026-12-06): each sprite is a camera-facing
      quad of ±radius.x × ±radius.y in world units turned by its angle in the view plane, as drawn (the tyre particles' VU drawer
      FUN_0052CD60 likewise, with ±radius and rotation / 256 of a turn); the colour slot (+0x10 of the sprite) is GS-halved as
      drawn (confirmed 2026-12-06: FUN_001F5770 takes it from the ptx vt+0x50 → 0x5B9B98, which packs bytes ×255, alpha
      (a + 1) >> 1 and halves the RGB, particles.md); side exhausts (`UseSideExhaust`) are now selected as FUN_002ED808 does (resolved 2026-12-06: the model's
      variant / side tables, particles.md "Car exhaust effect"); the
      flame trigger runs inside the effect's update after the smoke, as FUN_002ED808 orders it (resolved 2026-12-06:
      `engine_sound::FlameTrigger` stepped by `ExhaustFx::update`, the flames spawn the same frame, the effect flags
      vehAudio +0x16 for the backfire voices, and the audio side no longer draws its own rand(); in the POV view the whole
      effect update is skipped, FUN_002ED6C8).
- [x] GU-55 Positional pan modes (A-01, `sound::listener_pan`): resolved: no code sets voice +0x70's mode bits
      (only 0x108, the Doppler flags, FUN_0044F0B8), so every positional voice uses mode 0, as ported. The listener
      record (FUN_0044BDE0, from the player update FUN_00511FC0) is the camera object's matrix: x row = the camera's
      right, pan origin = position + 2·z (2 m behind), distance origin = position − z (1 m ahead); ported for the
      chase / fly camera. The stream-handle pan path (FUN_003C9280) waits on positioned streams
- [x] GU-58 Race timer and clock (`hud.rs` `RaceTimers`, U-05): traced and ported (hud.md "Race timer and clock").
      Resolved 2026-12-06: racer +4 (the time-bonus flag the timer's flash reads) is cleared at the start of each race
      update (FUN_003F4AC0 → FUN_003DD108), a one-frame pulse, which `Racer::bonuses` (each bonus restarts the flash
      once) reproduces. The autocross (21) clock is drawn (2026-12-06: `TARGET TIME`, the target and, with a personal
      best, `PERSONAL BEST`; the class is ported, GU-67). Closed 2026-12-07: the one piece left, the clock's value in tag
      races (type 13: race +0x12DC / +0x12C4), comes with the tag race class, which is G-02's (the flash clock adds the race state's step +0x10, FUN_003ECB40: the clock's dt, 0 when
      paused, as ported 2026-12-06)
- [x] GU-61 HUD splashes (`hud.rs` `Splashes`, U-05): closed 2026-12-07. The splash manager, animation, image and
      text draws, channels 0..2, the ring (`splash_spans`), the splash sounds, the countdown images (`msg_go_<lang>`),
      splashes 8, 15, 24 and the result splashes 9 / 10 are ported (hud.md "Splashes"). Settled: the animation step
      (the race state's step DAT_00618E20, 0 while paused) is the port's game clock; all 42 queue calls
      (FUN_00296758) pass simultaneous = 0; the race-over songs show no title (GU-05's `quiet`); won is the base test
      FUN_003F3440 (race.md "Racer won flag": one player wins when no opponent finished first, the opponents' lap
      handler FUN_003F3878 counting them at race +0x12C4, and a timed race needs time left; `RaceProgress::base_won`).
      Moved to their items: the HUD's draw flag (pause state 3, the replay, draws channel 2 only) to X-22; the cop
      race splashes 5..7 (the translated-text class's only users), 22 and the result's elimination / arrested
      branches to G-02; the other feature splashes (hookman 14 / 16 / 17, flags 18..20 / 25 / 26, pickups 21,
      collectables 29, finished 11..13, target time 4, career 22 / 28) to G-02 / G-05 / G-10 / X-23.
- [x] GU-68 Pause menu (`mc3::pause`, G-09): closed 2026-12-07. Traced and ported (frontend.md "Pause", "The list
      class"): the offline item list, the `PauseMenuList` / `menupause.ui` layout, the heading, the close, the Reg /
      Cursor colours with the pulse and the move fade, the previous selection's fade-back (+0x300 per group, copied
      from the selection by FUN_0058B370 before each move; FUN_003401A8 gives it 1 − move without the pulse), the
      selected row's zoom (0.01 a draw: the game's fixed 1/60 s frame), wrap, squeeze and the `pause.swf` globals.
      Moved to their items: Next Race's availability (FUN_004D43B0, the career progress) to X-13; DAT_00617AE0's
      front-end setters to U-03; the actions that open screens to G-09's list; the port's no-race free roam (race
      type 0, state 0; the game always runs a roam race) to G-01; Restart's reload scope (the game reloads only the
      session's states 3 and 6 after tearing down 0..2; the port reloads the whole `Game` and keeps the old race's
      sounds until the swap) to E-05.
- [x] GU-67 Autocross races (`mc3::autocross`, G-02): closed 2026-12-07. Traced and ported 2026-12-06 (race.md
      "Autocross": no opponents, the `.autox` tables, six slots with random cars, the target from the player's car's
      rows and the weather, splits and deltas, the best splits, the won flag from the best lap, no result splash; the
      HUD's `TARGET TIME` clock and `LAP TIMES` list with the split flash). Checked headless on
      `atl_autox_easy_uptown_race01` (Lancer, midnight clear): no opponent, target 23.47 s (inside the Lancer's rows
      22.13..24.63 × 1.05 ± the jitter), the list and the clock drawn. Settled: the slot draws step the shared
      stream DAT_006D5550, whose state differs only where unported systems would have drawn (GU-35). Moved to their
      items: the career's slot records (FUN_004CD2B0) to X-13; the personal best (restored from the active profile) to
      S-01; the slots' results ranking (+0x15D0 places) and the results object (vt+0xF8) to G-03; the non-local
      racers' 599 / 600 finishes to X-23; a driven lap through the splits, flash and finish (unit-tested only) to
      G-11.
- [x] GU-66 Frenzy races (`mc3::frenzy`, G-02): traced and ported (race.md "Frenzy": the full-throttle override,
      the forced nitro every 15 s, the traffic passes in the grid window, the score / target 100, the timed end, the
      density ramp, the finish splash, the drop counter `Points` score/target). Checked headless on
      `atl_frenzy_easy_freeway_race01` (2026-12-06): no throttle input, the car floored by the override, a 6 s
      checkpoint bonus, three passes, a forced nitro, time out at 18 s; the HUD shows `0/100`. Also ported 2026-12-06:
      the warning sound a second before each nitro (+0x13EC / +0x13ED, HUD_NITRO_ALERT) and FUN_0021DD58(traffic, 10)'s
      road density cap 0.1 (DAT_0061B174 / 100, `frenzy::DENSITY_CAP`); FUN_003F73A0's 40 m list is always empty
      (FUN_003F74A0 allocates each player's 20-entry list and frees it again at once, counts 0; nothing adds to it),
      so it does nothing (resolved 2026-12-06). Closed 2026-12-07: the physics instance's position (car +0x68 →
      +0x44) is the collider's last matrix, saved by FUN_004DB108 at the start of each physics step (collider update
      FUN_004DADB8); the pass test now takes the body's position before the latest step (`prev_pose`).
- [x] GU-65 Air-suspension pattern (`carsim::airride`, V-05): resolved 2026-12-06: DAT_006E08F6 is the options
      struct 0x6E0398 +0x55E, reset to 0 (`ab_same`) by FUN_004BC790 and set only by the garage's airbag menu
      (FUN_00330E90 → FUN_004BBD10); all patterns (0, 1..4 pair sequences, 255 none) are ported, the default 0 used
      (vehicle-setup.md "Air suspension").
- [x] GU-64 Wreck recovery resets (`Car::update_wreck`, F-17): mapped and ported: the engine reset (car +0x0C
      vt+0x10 = FUN_00262740), the arcade reset (owner +0x28 vt+0x10 = FUN_002D5360), the nitro reset (charges kept)
      and from the car reset FUN_002DC140 the mode word, the airtime (+0x154), the COM back to the tune's
      (FUN_002DDB98(car, tune +0x18)) and the aero scale (car +8 → +4) = 1 (`CarSim::car_reset`), and (2026-12-06)
      the slipstream turbo (+0x184, FUN_002E0870, `Slipstream::reset`; its byte +0x20 has no ported field), the air
      suspension (+0x188, FUN_002CED28, `AirRide::reset`) and the hydraulics (+0x18C, FUN_002D8BF8,
      `Hydraulics::reset`; +0x14 has no ported field). Closed 2026-12-07: the rest
      either changes nothing in the port or resets an object the port does not have, now noted with that object's
      item. No change: the wheels' vt+0x0C (FUN_00267B90: +0x108, FUN_00268A68 and the static loads from the
      restored COM, which is the tune's, as the port's once-computed loads; checked 2026-12-06) and car +0x148 (the
      drive-wheel speed, rewritten each step). The recovery's notifications (owner update at 0x2C3CC8..0x2C3D2C,
      offsets read from the code): owner +0x20 vt+0x0C (the bike rider FUN_002E4AE0, bikes only) → V-09; owner +0x24
      vt+0x14 (class 0x628210 on base FUN_0059EF10: the stuck watch, update FUN_0030DFE8 with states 0..4 against
      the body position +0x84 and its tune's radii / times; corrected 2026-12-14: vt+0x14 is its reset FUN_0030DF78,
      time / state / retrigger time 0, and vt+0x18 FUN_0030DFB0 the latch) → V-08, ported (damage.md "Stuck watch"); owner +0x48 FUN_002E1A88 (zeroes +4 / +8; its update FUN_002E1A98 is empty) → V-09, ported (abilities.md "Zone
      handling": the owner update's Zone handling blend reads its +8); owner
      +0x44 FUN_002DADE8 (the powerup holder: type +0x3C = 0x10 none, timers and the held effects cleared) → G-10;
      the player's FUN_005173C0 (player +0x6C, the camera controller: +0x78 = 5, the camera choice +0x48 from the
      session, FUN_00517490(−1, 4) re-selection) and FUN_001C6C08 (player +0x90) → X-17; car +0x170..+0x178 (the
      take-off point) and FUN_0025FA30(car, 1, 1) (car +0xC0 |= 1, the wheel probes' static table) → V-07, ported
      2026-12-14 (`CarSim::takeoff`, `Car::probe_static`).
- [x] GU-63 Cop records in races (`main.rs` `OpponentCar.cop_ai`, `mc3::cop`, AI-03): a `.rac` opponent whose car
      is of vehicle class 9 / 10 (FUN_004B2178) is a cop record (type 2, path class FUN_00411000, vtable 0x6312E0),
      left out of the live ranking (FUN_003D8A88). Ported and wired (`CopAi::step` per physics step, before the AI
      drive): the watch and offence test (FUN_00412538 / FUN_004010D8), the pursuit states (FUN_00411570, state 7's
      velocity set FUN_0057C108, give-up FUN_00411520), the `.rac` cop keys and state 6's tactic flags, behaviours 0
      (stop), 3 (cruise lanes FUN_0040CFE8 / FUN_0040DAE8, goal FUN_0040D140), 5 (the chase: direct goal FUN_0040BD20,
      the planner FUN_0040B960 / FUN_0040ED98 / FUN_00408410 driven as an `ai_route` route beyond FUN_0040BA58's
      range) and 6 (engage FUN_0040A5B0 / FUN_0040A508), the driver's speed scale / floor (`ai_driver::scaled_speed`)
      and the lights in states 6 / 7. Checked headless on `atl_blitz_easy_thereandback_race01` (player spawned past
      the cop): spot at ~130 km/h, states 6 ↔ 7 with tactic flags 0x44 / 0x41 / 0x50, give-up on the player's wreck,
      cruise at 45 mph, re-spot and a routed chase. The session's cop flag DAT_00619B10 +0x14 (records dropped when
      0) is taken as set: observed live in PCSX2 over PINE (2026-12-06), both session objects hold +0x14 = 1 at the
      front end; a mode that clears it is not found (2026-12-06: the session type's constructor zeroes +0x14 at
      0x4BD90C, so a later write sets the 1; the word stores at +0x14 near the session code are copies between the
      two objects (0x4BD88C, 0x4B7124) or a stray unreachable instruction (0x4B6BD0); a byte or block write is not
      found). Also ported 2026-12-06: the target's level +0x21C (copied with
      +0x218 from the selection or a wanted record), the shared wanted table (FUN_004013B8 / FUN_00401458,
      `cop::Wanted`), the cops seeing each other in FUN_004014A0 / FUN_00400F98 and the backup call FUN_00412B78 →
      FUN_00400E80 / FUN_00412400 (1000 m, DAT_00618BE0) / FUN_00412BC0; state 2's reset to the watch state beyond
      500 m (FUN_00402F08 → FUN_004111B0, in place) and the `RespawnCop` relocation FUN_00412CA0 (the race's
      vt+0xF0 point: the next checkpoint, none in autocross; `CopImmune` circles; `cop::relocation_spot`). The race classes' vt+0xF0 is followed by
      type (race.md "Race classes": roam / hookman_cruise / follow and autocross give none, so no relocation in free
      roam); destroy's nearest racer (FUN_003E0808: entry 0 of the racer list is player 0 itself, so one player gets
      their own position while their +0x1300 byte is clear) is ported 2026-12-07;
      the chase's goal beyond 80 m (FUN_0040BD20: the remembered goal, the window points, the edge under the cop with
      FUN_005051A0 / FUN_00506718 / FUN_00506458, `cop::chase_fallback`); the start state: the race start's racer
      reset FUN_00402038 → FUN_00402F08(…, 1) → FUN_004111B0(…, 1) starts a cop whose racer +0x72 (`.rac` record +1:
      `DisabledAtStart` < 1, 76 of the 261 cop records) is set in state 3 with behaviour 4, patrolling its own
      `Route` (FUN_0040DCE0's walk step and lane toward the node's intersection centre, FUN_0040DF10 /
      FUN_00504BE8 at each lane end, `cop::cruise4_advance`); the start hold (state 9, +0x14 = the `PreRacePath`)
      never applies (no shipped race has one); cops never target cops: FUN_00402700 sets racer +0x84 = 3 for a cop
      record (0x4029DC / 0x4029E8; 1 for a racer, 0x4028E8) and the watch skips +0x84 = 3; and FUN_00402170's re-reset to state 1 only touches cop records with
      `NonCompetitorAI`, which none has. Observed: `sd_circuit_easy_balboa_race01`'s enabled cop faces away from its
      first lane and the AI driver, driving forward to turn, sticks against the kerb (the shared driver's turning,
      AI-03). The backup is handed out inside the caller's step (2026-12-06); the helpers' "running" test is the cop car's
      vt+0x34 (0x5BE2E0, car +0x15C == 0: no car mode), as is the watch's live test (2026-12-06). The cop radio
      events 0x25..0x2A are raised and played (A-07), and behaviour 6 stops within √200 m of a target below 10 m/s
      (FUN_0040A5B0 returns no goal); the AI cops' siren plays in states 6 / 7 (FUN_002D1AC8, Opponent Car group,
      2026-12-06). Closed 2026-12-07; moved to their items: the powerups (Stealth / Disruptor) to G-10, the arrest
      that sets racer +1 (`hud_arrested`) to GU-60, the unported race classes' vt+0xF0 points (find_hook,
      capture_the_flag / trial / bomb_tag, tag, paint) and destroy's eliminations (+0x1300) to G-02.
- [x] GU-62 Rear-view mirror (`hud.rs` `Mirror`, U-05 / R-21): traced (hud.md "Rear-view mirror") and ported for the
      AI racers and cops: kind 0, or for a cop in pursuit (FUN_002933F0: path vt+0x30 = FUN_00412510, the target in
      states 4..7) 1 / 2 by its light object's left / right flash level (car +8 → +0x29C +0x38 / +0x3C, `CarLights::flash`,
      ported 2026-12-06), + 3 for a two-wheeler. Closed 2026-12-07: the mirror option (0 always, 1 never, 2 the default rule) is the
      `rear_mirror` setting at its reset value 2 (the options screen that sets it is S-04); the hidden test (path vt+0x34: the racer
      path's byte +0x1C4, 0x5C8170, set by vt+0x4C FUN_00414C40 from every racer update once the racer's record +0
      (finished) is set; 0 for the cop path, 0x5C7BF8) is ported as "finished racers are not drawn"; the car state 4
      test (FUN_002DB4A0 = 4: the Stealth powerup, abilities.md) never holds without powerups (G-10); the two-wheeler test (FUN_002C31D8: the model's wheel count M+0x3814 = 2,
      car-definition.md "Bikes") is the car's wheel count (`Car::wheel_count`, resolved 2026-12-06); a quad across the mirror's frustum
      is cut to it (corrected 2026-12-20: the immediate microcode, programs 18 and 20, clips each triangle; until then it was
      dropped whole, read from VU program 2, which this drawer does not run);
      the light pass's GS states need no modelling (resolved 2026-12-06: FUN_00292E30 sets ZTST 1 = ALWAYS
      (FUN_0052EC98, TEST bits 17-18 through FUN_0052F360), z write off (FUN_0052EE80(0): ZBUF.ZMSK), alpha test on
      (FUN_0052EBF0) with ATST 1 = ALWAYS (FUN_0052EEC0), so nothing is rejected, as the HUD sprites draw)
- [x] GU-59 Lap counter placement (U-05): resolved: the text is right-aligned in the element's text box (flag 4,
      width +0x18 = 200, FUN_0027C9F8; hud.md "HUD text boxes"), so `LAP` ends at x 137
- [x] GU-60 Rank display and lap counter (`hud.rs` `RaceText`, `race::rank`, U-05): traced and ported (hud.md "Rank
      display", "Lap counter"; race.md "Live place"). Closed 2026-12-07. Settled: racer +1 (the arrested flag: the result splash FUN_003F4D10 shows `hud_arrested` for it; cleared at
      creation 0x3D9E10; no writer in the race, path or racer code (searched 2026-12-06: 0x3C0000..0x420000 byte
      stores at +1 are waypoint / checkpoint records; widened 2026-12-06 to the whole exe: the only `sb` of a 1 to +1
      outside that range are 0x1FFB84 / 0x3AB900 / 0x4AD70C (constructors) and 0x5779D0 (a front-end state), and the
      cop path (FUN_00411570, FUN_00412310, FUN_004113C0, FUN_00412510, FUN_004124D0) sets nothing on the target, so
      no single-player writer exists; any writer belongs to the network modes, X-23) is never set, so every racer is in
      the race; the score types (FUN_004B9F28) rank by the strictly larger score +0x40 (`race::rank_by_score`,
      ported 2026-12-07: the player's frenzy score, the AI racers' 0, which no ported class writes); the
      racer count is 1 + the opponents not of class 9 (`copcar`, FUN_003D8A88); the destroy (17) rank, not drawn, and the three-team ranking (+0x5C4 with
      DAT_00619B10 +0x24) go with those classes (G-02) (the
      autocross (21) lap list and its split flash are drawn since 2026-12-06, and the lap counter takes its scales from
      `lap_counter_views_1`, 0.455 / 1.005); the lap counter's "Final Lap" / "Best Lap:" messages (splash 15)
      are ported (2026-12-06); the labels and result messages come from the merged English `_pal` string
      tables (`strings.rs`: the states load sets 01 / 02 / 04 / 08 into 0x6BE860 per language, strings.md; the
      lookup order across sets does not matter: one hash container per language, and the 1,365 ids shared
      between sets have identical text, resolved 2026-12-06)
- [x] GU-57 Local map checkpoint icons (`hud.rs`, U-05): FUN_0027FED0 / FUN_00283048 are traced and ported (hud.md
      "Checkpoint icons"). Closed 2026-12-07. Settled: racer +0 (no icons when set) is the
      racer's finished flag (resolved 2026-12-06: set with the finish time +0x0C at 0x3F38F4 / 0x3D1A20 and by the
      time-out FUN_003DE548, as `Racer::finished`); the icons of type 13 (tag, drawn only while race +0x12C4 is −1)
      and type 20 (paint, FUN_00282610) go with those classes (G-02); the pulse uses the system clock +0x160 as real seconds since the engine started (ported 2026-12-06:
      `HudInput::system_clock`, the game's ms counter / 1000 summed from boot, so it runs through pauses and the Zone's
      time warp; the phase from boot depends on how long the PS2 ran before the race, so it cannot be matched)
- [x] GU-56 Local map racer icons (`hud.rs`, U-05): the racer pass FUN_0027F208 → FUN_0027F708(…, 0, 1, 0) is traced
      (TriangleZoom vt+0x84, the RacerOutlineColor outline × RacerIconBkgZoomMultiplier, then OpponentColor, the
      triangle in the racer's frame). A racer or checkpoint outside the map is moved onto FUN_00286B48's edge, on screen the circle of radius
      MapScreenSize · BorderRadius / TexData.Segment_Witdth around the car (resolved 2026-12-06: map +0x40 / +0x44 are
      MapScreenSize / the zoom, the shared +0xC0 the TexData width, the view record FUN_002854F0 width / 1/depth).
      The icon scale is isotropic as ported (resolved 2026-12-06: FUN_00283148 / FUN_002835E8 scale the matrix
      columns by (W·k, 0, D·k), FUN_00240970, which the view's size/W and size/D undo: k·size on both axes); cop opponents (path type 3) are drawn only in pursuit (path vt+0x30 = 0x412510, the target +0x218 in states
      4..7; then FUN_00283148 straight from the car's matrix at TriangleZoom (vt+0x84) in CopColor2 +0x60: no outline and
      not moved onto the map's edge, unlike the racers' FUN_0027F708(…, 0, 1, 0) clamped path), so watching cops draw
      none (ported 2026-12-06, the pursuit icon too). Closed 2026-12-07: the team colours (TeamRed / TeamBlue +0x70
      / +0x80 by racer +0x40, with the session's team flag DAT_00619B10 +0x24) go with the team race modes (G-02)
- [x] GU-54 Opponent racers (`main.rs`, `ai_driver.rs`, AI-03; closed 2026-12-07: every interim below is ported, resolved
      as the game's behaviour, documented as a divergence, or re-homed to G-06, G-10, GU-30, AI-03 or C-06):
      the `.rac` opponents spawn through the traced reset
      placement (resolved 2026-12-07: the lap length +0x12CC from FUN_003F3220 and the unordered distance FUN_003F5B58,
      `RaceProgress::lap_length` / `unordered_tour`; the lead tables race +0x744 / +0x764 are zeroed by the base race
      constructor at 0x3D2140 and written only by the difficulty preset FUN_003F6018 through FUN_003DC378 /
      FUN_003DC390, so 0 until the difficulty system is ported, re-homed to AI-03; their index, the live place +0x10, is
      tracked); the AI driver (FUN_00417300 / FUN_00417C10), corner speed (FUN_00404778), curve (FUN_00418870),
      the AI checkpoint tests (wide flag), distance remaining (FUN_003F5870) and the rubber band (FUN_003DC158 lead,
      FUN_003FA988 throttle cap from the `.rac` `ThrottleLimit` / `RubberBand`) are ported (opponent-ai.md).
      An opponent's carcfg starts default-constructed (0x3D701C: FUN_004ADBC0, then FUN_004AF7B0 writes only its
      TypeName; RimSize 16, TireProfile −1 → the profile nearest the model's wheel, TireWidth 0, RideHeight 0, no
      upgrades). Corrected 2026-12-07 (customisation.md "Opponent configs"): for every race type but find_hook,
      hookman_cruise and follow, FUN_003D7760 then loads the stock `<vp>.carcfg` onto it, so most opponents drive their
      stock wheels, paint, plate, vinyl and part kits (ported); the default (`WheelSettings::opponent_default`, with
      `Car::rescale_wheels` from the export's stock-carcfg sizing) stays only in those three types or for a car without
      a `.carcfg`. No brakes are drawn on opponents, as in the game:
      FUN_00304278 draws model +0xD0 only for the viewing local player's car (F-18).
      The route walk, route planner (intersections, linking roads lane by lane, shortcuts) and the route behaviour's
      waypoint window are ported (`ai_route.rs`). The navigator's spline plan (FUN_005B55F8 and its corridor tests and
      strategies, `spline.rs`) now gives the goal on its arc (2026-12-06), the corridor rebuilt per waypoint list;
      documented divergence: the window's first waypoint (at the car's height) is the goal without a corridor (fewer than
      two waypoints) or a cell after the current one, where the game reads a stale slot (the plan's own fallback,
      vt+0x90, is ported below); the plan's look-ahead distances (+0x1C / +0x20, copied into the goal record
      +0x114 / +0x118 by FUN_0040A018) have no effect (traced 2026-12-06: the corner speed discards their limit; the goal record's +0x20 / +0x24 braking
      limit comes from the second spline instead, below — with it, opponent 0's Bucktown speeds fall from max 46.3 /
      p90 43.3 / median 36.3 m/s to 42.7 / 38.9 / 27.7 over the first ~320 s; it now stalls instead after hitting
      a sidewalk tree at 34 m/s at (−162, 402) on the start straight (a player car driven along x = −162 from z = 470
      stops against its trunk at (−161.5, 402.1)), the same class as the tree stalls below; the stall respawn stays
      held there for the rest of the run because the idle simulated player at the start (−153, 208) is within 150 m
      of the racer's next waypoint (FUN_0040E2B8, as ported)), the second spline +0xB04 and its braking cap are ported (FUN_00408FE0 / FUN_005AEA98 / FUN_004092B8 /
      FUN_005B3C40 / FUN_00404648, `spline::second_start`, `ai_driver::brake_speed`, 2026-12-06), with the corridor's orientation (FUN_005AB120 → FUN_005A9780 / FUN_005A9600: the
      first edge swapped onto the funnel's side, resolved 2026-12-06; without it the funnel found no corner); the no-plan goal (FUN_0040A3D8 → corridor vt+0x90 FUN_005B0DC0, `spline::fallback_goal`) is ported (2026-12-06); the side push from
      nearby cars is ported (FUN_003FB968 / FUN_00409640 / FUN_004092B8 / FUN_005B3D50 / corridor vt+0x7C FUN_005B0900,
      `NavView::side_push`, 2026-12-06; FUN_0041D060 = logf: its range reduction uses ln 2, 0x3F317218) (+0x114, whether the last passed waypoint heads the list, is set with +0x118 = the
      dropped waypoint by each advance FUN_00419C30 and cleared by the reset 0x41913C, as ported, resolved 2026-12-06); the
      planner keeps three route steps planned in segments (the slots +0x140, shifted on entering an intersection
      segment by FUN_0041A6C8 / FUN_0041A768 and replanned by the window's next take, planner vt+0x10 FUN_0040EF70;
      ported 2026-12-07; over 3000 Bucktown frames 20 respawns against 24 with the old 32-waypoint queue, opponent 0
      now stalls after a lap at (−130, 121), within 150 m of the idle player, the same class as below); the lap shortcut (`RedoStartCutOnLap`,
      FUN_004086A0 / FUN_003DB6B0, route +0x08) and the walk's start on an edged start node (a roadless step,
      FUN_00419E98, skipped by FUN_0041A258) are ported 2026-12-07 (Detroit Brickyard's opponents had no route
      before; the wheel bump's remainder is now exact, as the PS2's round-toward-zero never leaves it below 0); the other
      behaviours are ported 2026-12-07 (stop: FUN_003FB670, the car itself at speed 0, also past the route's end;
      personality: the `RamsPlayer` ram, opponent-ai.md "Ram"; recovery and give-up: the mode object FUN_0040F3E8,
      FUN_00403FE0 and FUN_00403118 with the route restart FUN_0040CA58 and the burnout launch, opponent-ai.md
      "Recovery", `recovery.rs`; stuck: FUN_003FD2A0 fires a held powerup, re-homed to G-10; the pre-race path, behaviour 2 / cop state 9, needs a `PreRacePath` record (+0x68, handed to the path constructors as path +0x14), which no shipped `.rac` or `.srac` has, so it never runs, checked 2026-12-07); obstacle avoidance ported 2026-12-06 (`avoid.rs`: FUN_00406028 / FUN_004FE270 / FUN_004FE670 /
      FUN_004076D8 / FUN_00404FE8 / FUN_00405888, opponent-ai.md "Obstacle avoidance"; Bucktown respawns 27 → 22 over
      6200 frames) with interims: the grid's members are the player, the opponents, the traffic cars (type 2, velocity
      heading × speed as vt+0x10 FUN_0022AB50 gives (+0xE0 · +0xEC; a car with a physics body +0x148, not ported,
      returns the body's), resolved 2026-12-06; 22 → 19 respawns) and the trains (velocity 1.2 · speed along the carriage's z row, FUN_00233AD8, ported
      2026-12-06); the
      opponents' grid objects are type 1 (racer +0x10, vtable 0x630EE8: vt+0x20 0x5C7D88 returns 1, the rest the player
      car's, resolved 2026-12-06), the grid origin follows FUN_004FEB48 (the union of the root's +0x250 box and its
      bounds, i.e. the bounds, grown 20 m along the diagonal; `avoid::grid_origin`, resolved 2026-12-06), overlapping candidates are merged (FUN_00406E78, ported 2026-12-06; the time slots +0x288 persist per
      racer, 2026-12-07, starting at 0 where the game's are uninitialised heap memory, a documented divergence),
      the truck split (FUN_00407258) needs a towing car (+0xF8), which pooled ambient traffic never is (GU-38); the
      scripted 18-wheelers are, and it is ported with their trailers (2026-12-14, V-07, `avoid::truck_split`), the wall penalty is ported (corridor vt+0x18 FUN_005AB230 / FUN_005B14B8,
      `spline::corridor_wall_distance`, 2026-12-06), the racer heading
      +0xEC is ported (`avoid::racer_heading`, 2026-12-06), and a time slot the sweep did not write keeps its value;
      the stuck reaction FUN_003FD3F0 is the powerup use, idle without powerups (G-10); the remaining Bucktown stalls
      (diagnosed 2026-12-06 over 11000 frames, 22 respawns) are racers hitting fixed sidewalk trees
      (`a_prop_alpha_tree_01x` / `_02x` 2–3 m from the stall points (−580, 363), (−468, 476), (−165, −38), (−614,
      −111)) and something solid on the straight at (−599, −479) (no prop within 9 m; street lights 9 / 13 m off):
      props are not grid members in the game, so the avoidance cannot help. Traced further: at (−580, 363) the route
      runs along road 178 (4 edges, two lanes each way, straight from (−606, 337) to (−507, 437)); FUN_0041B760 averages
      the lanes of both directions, so the game's own waypoints follow the centre line, where the median trees stand
      (`a_prop_alpha_tree_01x` at (−578.6, 364.6), 0.6 m off it; a 0.2 m trunk). Corrected 2026-12-22: the stalls
      were from the trees. A tree hit past its threshold leaves the level (FUN_003889D0, GU-30), so the game's racers
      drive through them; the port had kept them solid (the give-up recovery backs a stalled racer out and relaunches it) (the blocked test FUN_00403938 is ported, 2026-12-07); the +0xD4 / +0xD8 speed scale is 1 / 0 for the race route (its vt+0x1C FUN_0040E178 → FUN_0040CB68 writes 1.0; resolved 2026-12-07, the Disruptor ·0.75 re-homed to G-10); stalls at a few Bucktown spots from the interim goal (diagnosed 2026-12-06: e.g. racers aiming at the window's
      first waypoint (−507, 437) from about 100 m away fail the turn near (−580, 365), spin at full lock and miss the
      ~9 s timeout, 0.09 s per metre), which the ported stall respawn (FUN_0040E2B8 /
      FUN_004193F0) resolves out of the player's sight (placed by FUN_002DD2B8, `Car::place_on_ground`, through FUN_003FC5B0, which
      also zeroes the velocity and leaves the AI driver as it is, 2026-12-06); the start time +0x7C is the record's
      `UseEarlyStart` (+0x64, default 0; ported 2026-12-07, one shipped race uses −2; read from the `Personality` block,
      where the port had missed it until 2026-12-07); cop-car records (type 2) stay parked in their watch state (GU-63) and are
      always kept (the drop when DAT_00619B10 +0x14 = 0 is not applied: the session field is 1 at the front end, observed
      live; its writer is not found, re-homed to G-06 with the race setup); a held racer runs the pre-race hold (FUN_003FA660: wiggle, revs from `prerace.data`, launch, stop; ported 2026-12-07, `prerace.rs`, with the launch's career test taken as passed like the `SST` unlock), its pre-race path behaviour (+0x184, when path +0x14 ≠ 0) never applies (no shipped `PreRacePath`), and the wiggle's hydraulics bounce (driver +0x11D → FUN_00417218 on car +0x18C, the hydraulics object the AI
      setup also builds at 0x416660) is re-homed to V-05; a held cop runs the same hold in its states 0 / 1 (the cop path's vt+0x18 FUN_004112F8; its reset FUN_004111B0 runs FUN_003F9E78 and then FUN_003FA048 again; ported 2026-12-07), in states 3 / 8 it drives its behaviour's goal (FUN_003FA988 runs the path frame; FUN_004031D0 copies the goal and scales the transmission tune's `High` by the goal's +0xE4 / +0xE8; no pursuit step, avoidance or corner speed; ported 2026-12-07, `CopAi::held_step`); state 9 needs a `PreRacePath` (none shipped); a finished racer stops with a handbrake skid (corrected and ported 2026-12-22: the race path's +0x1C4 latch puts behaviour 0 in place, opponent-ai.md; this had read "keeps driving"); the `ModValue`
      tune blend is ported (the stock carcfg the opponent loads keeps it: +0xDD is not a file field; preset carcfgs re-homed to C-06); the slipstream turbo use is ported (the nitro never fires in this
      build, opponent-ai.md "Boosts"), the forced modes are the pre-race hold above, and the collision slide (driver
      vt+0x14 FUN_00416EB8: only a side hit from the player's car ahead, type flag 8) is ported 2026-12-07.
- [x] GU-52 Ability gauge timing (`mc3::ability`, X-10; closed 2026-12-07): the update runs once per rendered frame
      (App_UpdateWorld calls FUN_0051A100 → each player's FUN_00511FC0, which runs the gauge. Corrected 2026-12-07:
      0x1A3884 is the paused / no-physics path; while driving the call is at 0x1A3900, after the physics world step
      FUN_004F2630 at 0x1A38C8, so the port's before-the-steps order was GU-79, closed). The
      catch-up pass without a draw (DAT_00619958 +10, Game_Loop 0x1A23A8) is never set in practice (only app request 5,
      FUN_001A5340 → FUN_001A76A0, sets it, and every constant post of 4 or 5 is a 4, the clear), so the game runs one
      world update per frame. The frame step is traced (resolved 2026-12-07): the race's app state 7 (FUN_001A5B08 →
      FUN_001A71C8 → app vt+0x1C FUN_001A7288 → FUN_001A7000) selects the variable step: no fixed step (DAT_00618E30 =
      0 through FUN_004339B8(0)), the real frame time DAT_00618E54 clamped to [1e−4, 1/25] (1/20 with
      DAT_00619B14 +0x50 ≥ 2) and quantised to 1/65535 s (the replay-recorded u16), and the world step DAT_00618E20 =
      that × the warp DAT_00618E50, clamped the same; read live over PINE at the front end (E30 0, E34 0.04, E38 1e−4).
      The 1/60 s the port used was the data default of DAT_00618E30, which this mode replaces. Ported (`game_step`): the
      clock, the gauge and the per-frame logic run on it, so a frame over 1/25 s runs slow as in the game; the physics
      keeps its fixed 1/60 s steps (E-04) on the unquantised step. The look-back warper (+0x284,
      `lookback.timewarper`) is ported (2026-12-06: FUN_00515C80 starts it while the reverse camera is current, the
      car airborne over 0.25 s and the reverse yaw / pitch set, stops it on landing and on release; CAM_PAN_UP / DOWN,
      which would set the pitch, are not bound on the keyboard); the explosion warper (+0x2C8, and with it the
      warper's mix event 8 at 0x5166C8) starts when the damage object's +0x46 state is set, only by an explode
      result from a blast object (the explosion pool, damage.md), re-homed to F-17; the camera values go to the POV
      camera only (0x51656C: its +0x154 FOV offset, ported 2026-12-06; its +0x158 is never read, and the chase cameras
      do not get them); the HUD sounds and their mix events (`InTheZone` / `Agro` / `Roar`, FUN_00206880 /
      FUN_002068D8 = `MixEvent::start` / `stop`) are ported (A-08): FUN_0029A018 / FUN_0029A1C8 / FUN_0029A398
      start them on entering the active state (player +0x118 = 3 with +0x11C the kind), Agro and Roar only with the
      value +0xFC above 0, and stop them only on leaving it (corrected 2026-12-07: the port stopped Agro / Roar when
      the value reached 0); Agro's timer and Roar's drift test use the engine body's velocity and the ported wheel
      contacts.
- [x] GU-51 Collision damage inputs (`Car::collide`, F-17; closed 2026-12-07): the game's callback (FUN_004EACC0 →
      vt+0x4C, inside the world step's contact resolution FUN_004E9B50, before the integration FUN_004F24E8; GU-07)
      reads the impulse the resolution accumulated and the velocities from before integration. With Rapier as the solver
      (V-01) the port reads the pair impulse after the step and, since 2026-12-07, every velocity from before it
      (`World::snapshot` / `linvel_before` / `point_velocity_before`: the relative velocity and the scratch's
      contact-point speeds, also for the collision sound; they had read the other body's velocity after the step).
      The upward-part exclusion follows the owner +0x28 record, the arcade controller (+0x12 the lean state, ported
      with its WeightxferThreshold end; +0x10 never written but by its reset, so 0, resolved 2026-12-06) (argument 7
      is set only for blast objects, type 11, which need the unported explosions and powerups: always clear in the
      port, resolved 2026-12-06, damage.md). The scale (FUN_002D4DF8) is object +0x14 against a
      racer's car (flags +4 → +0x10 & 0xC), else object +0x10 (corrected 2026-12-22: it had been the other body's mass ×
      +0x14 for every dynamic body, which wrecked a car at a light hit; damage.md); the only non-fixed prop
      archetypes with mass 0 are the animated garage doors (`*_prop_anim_garagedoor_01x`, 27 variants), which the port
      counts as static (scale 1); the game never activates them: class 19 registers as a static level object
      (state 0, FUN_004E3918; GU-30, resolved 2026-12-07).
      The window check runs after each contact instead of once per frame (the same result: the dents only grow
      and a window's break is flagged once, `Zones::check_windows`).
- [x] GU-50 Neon underglow placement (`neon.rs`, R-12): resolved 2026-12-02. The routine's matrix +0xE0 and input
      +0x110 are the car draw object's ground frame (FUN_002F7F80): a probe from the car's position + 0.5 down to
      − 3.0, up = the hit normal, at the hit point + 0.05, +0x110 = the hit fraction (miss: hidden, 1.0); the port
      casts the same ray (the car skipped). The blend FUN_0052ECB8(2, 0x80) is preset 2, additive (the port had
      normal blend); FUN_0052EF40(1, 1) is the frame-buffer write mask (RGB and alpha written), not a depth state
- [x] GU-69 Text-mesh strip winding (`Mesh.cs`, models.md; resolved 2026-12-07): `.mesh` primitives are `TRISTRIP`
      (type 3) or `TRISTRIP2` (type 4, table 0x622FE8). FUN_00558280 converts between them by adding or dropping a
      leading duplicate index, and the strip packer FUN_00558DC0 places type 3 at even and type 4 at odd vertex
      offsets of each VU batch (converting when needed), while the VU's cull parity runs from the batch start
      (vu1.md "Back-face cull"). So `TRISTRIP2` is a strip whose first triangle has the opposite winding, as `Mesh.cs`
      expands it, and the checkpoint arrow's stripe pass (`cull back`, GU-48) culls the right side.
- [x] GU-70 PC mouse map button bits (`input.rs` window events, I-02) (closed 2026-12-07): `pc_controls_mouse.map`
      binds GAS / BRAKE / HANDBRAKE to bits 1 / 2 / 4 of the mouse button word 0x70F440 (DVC 3). The PS2 executable
      never writes the mouse block, but its control-name table at 0x66B3AC names them: `mouseLeft` kind 3 code 1,
      `mouseRight` 3 / 2, `mouseMiddle` 3 / 4 (controls.md 4.2), the order the engine uses.
- [x] GU-73 HUD 3D arrow (`hud.rs` `ArrowTune` / `arrow_matrix` / `arrow_rig`, renderer overlay pass, U-05): placement,
      target, tune, model, own projection and depth clear are traced (hud.md "3D arrow", 2026-12-07). Closed
      2026-12-07 with the lighting (hud.md "Lighting", vu1.md "Program 18"): the model loads with flags 0
      (FUN_001ED2F0 → FUN_001ED248 → FUN_001EBB28(…, 0, 0x112)), so its packets end with MSCAL 0, not 0x0E (flag
      bit 0x10; the resident immediate-mode overlay, descriptor 0x61C2B8 = program 18 at 0 + program 20 at 0x3E8,
      traps there: T-bit stubs with TE1 set, "TRAP … wrong ucode overlay?"); program 18's lit path (0x27D) gives
      colour = min(mem 31 + Σ max(n · −dir, 0) · mem 28..30, 1) × mem 42, mem 42 = the default material
      FUN_00527960 (1, 1, 1, 1) (the `.mod`'s ambient / diffuse are read and dropped), each dot × the model matrix's
      `Scale`; the lights are the HUD reset FUN_0052F678's (light 0 white along (0.5, −0.707, 0.5), light 2 black)
      plus the arrow's light 1 and ambient. The port draws the arrow rig-lit with that rig (`hud::arrow_rig`,
      `Frame::overlay_rig`): the one-player tunes (ambient 1) give the texture × 1 exactly. The glow
      quad is settled (2026-12-07): `hud_glow` is on no part of the disc (no `texture/hud_glow.tex` in ASSETS.DAT, no
      texture object of that name in any extracted pack), so FUN_00521ED0 returns the missing sentinel DAT_006F4864
      and FUN_0029C2D0 skips the quad, as the port does. The HUD visibility gate is settled
      (2026-12-07, hud.md "Which one draws"): the arrow is drawn only when the race has a point, the pause menu is
      down and the race state is none of 1, 2, 7..11, as the port now does (`Game::hud_paused`), and the 2D
      elements follow the same gate (`HudInput::elements_hidden`; the splashes hidden while paused and in states
      7..11, `splashes_hidden`, taking the session as single-player DAT_00619B00 = 1 for states 7 / 9; pause states
      3 / 6's music-channel and global-map paths are not ported). The other race classes' vt+0xF0 points
      (find_hook, team types, tag, destroy, paint) are not ported, so those races show none.
- [x] GU-72 Race controlled ambients (`traffic.rs` `add_scripted`, AI-02): every record's car is placed at its slot
      reset's pose and stands (exact for the 4,761 that stay still, FUN_00230268, and for every car until its slot
      starts it: +0xB8 = 0 zeroes the speed, FUN_002258F0, and FUN_002261F0 does not move it; traced 2026-12-07),
      with its lamps (wrecked: hazards below level 4; parked: no tail lights; no brake lights, FUN_00227E70 is empty).
      The race triggers are ported (`triggers.rs`, race.md "Triggers", 2026-12-07): the reset's `Randomness` roll and
      `Min/MaxTriggered` picks take records out and put the chosen ones back (FUN_005A3DB8), and the timer / Line /
      Circle triggers start them (FUN_002304C8) after their event delays; the kind-10 fire's session guards +0x0C / +0x10B
      hold with the session defaults (FUN_004BDDE0: 4 and DAT_00619D71 = 1; the front-end settings that may change
      them are not ported); each racer's test step runs from its position at the start of its latest physics step
      (car +0x68 → +0x44, `trigger_prev`, 2026-12-07). The path drive is ported
      (2026-12-07, race.md "Controlled ambients"): slot states 1 → 9 (FUN_00230330 / FUN_00230610), the start
      FUN_00226AA8 with the trigger's value (the triggering car's speed), the Hermite cubics FUN_0022A590, the drive
      FUN_002261F0, the path speed FUN_002258F0 and the obstacle braking, at any level (FUN_0022E8F0). The hand-over to the road
      traffic at the path's end is ported too (state 7 → 8, FUN_002305A0 / FUN_002243A8 / FUN_0022A338, then the pool
      cars' road drive with the first update's hold, +0x100 = 0, FUN_00226C28's hold and FUN_0022EA50's removal;
      2026-12-07). The handed-over car's speed offset
      +0xC8 is drawn as the game draws it (FUN_00219A38 rebuilds the array 8 larger when full, FUN_002234A8 drawing
      once per new slot from the shared seed and FUN_005BA658 copying the old slots' values; 2026-12-07). The race
      start reseeds the simulation stream (closed 2026-12-07): the play state's enter FUN_001A5700 starts the replay
      recorder (FUN_001BB188 → FUN_001BED30, seed = `(step >> 16) & 0x7FFF`), which every race load creates
      (FUN_001A9C38 → FUN_001BAE50), before the session start and the trigger reset (`engine_sound::replay_reseed`).
      The 15-bit value it steps from is the stream after every draw since boot (front end, load, the pools'
      FUN_00224230), which differs wherever an unported system would have drawn, the category GU-35 accepts. The lane-change decision runs on the handed-over cars too (FUN_0021C240's
      second call over the scripted list, its own cursor; `scripted_lane_decisions`, 2026-12-07). The two registration integers pick the vehicle from the
      density list's `Large` / `Small` ranges (FUN_0021B1C8, `traffic::registered_vehicle`, 2026-12-07; the draws are taken when the engine adds the
      records, after its pool cars' constructor draws, where the game draws during the race parse: both before the
      race start's reseed, so only the pre-reseed stream, already history-dependent, differs); `OnFire` has no effect beyond staying still. The steer index +0x150 is ported with the traffic car pose (AI-02). Kind 22 (the signal controllers) is ported (2026-12-07, race.md "Signal events"), and kind 16 (race.md
      "Racer events": cop park / patrol, the opponents' nitro request and its FUN_00417300 firing; a race path's other modes re-enter
      the route, behaviour 1 (FUN_003FC3D8, leaving the ram's behaviour 6); mode 3, FUN_00411498, is in no shipped
      event; the nitro request's gate (FUN_003FD9D8: only in career, DAT_00619B00 = 2, the unlock FUN_004D4908) passes
      outside career, where the engine's races run; AI racer i is the race's `Opponent` record i, FUN_003DCD98, which is the engine's
      opponent i, the engine skipping a record only when its car model is missing), and kind 12 (race.md "Controlled
      trains": record k claims train k and is placed stopped at the reset, at its speed when fired; the session start
      FUN_001A3AA8 runs the traffic reset FUN_00219D38 (claims cleared, every train back at its `.train` position,
      FUN_00231948) and then FUN_001A3E70 the race's vt+0x34 → vt+0x9C trigger reset, after every race load, so the
      parse always claims with none outstanding and the engine's fresh trains before its race reset are the same; traced 2026-12-07). The lap and give-up re-prepares
      are ported (`Triggers::lap` / `give_up`: FUN_003F3878 is the AI racers' lap handler, indexed by AI racer, and the
      only caller of FUN_005A6348, so the players' laps (FUN_003F3608) re-prepare nothing; traced 2026-12-07; the
      give-up's path +0x2C count has no reader and is not kept, race.md "Triggers"). Kinds 11, 41, 48 and 53 are used by no shipped race. The `va_cop` rule runs when the session's
      cops byte +0x45 is clear: a career race without cops (FUN_004CD2B0 writes it from the race record; the session
      constructor FUN_004BDDE0's 100 elsewhere); ported 2026-12-08 (race.md "Triggers").
- [x] GU-74 Display dither matrix (`post.wgsl` `ps2_texel`, R-23): the present copies the 32-bit frame into the 16-bit
      display buffer with DTHE 1, so the GS adds DIMX before truncating to 5 bits. The game never writes DIMX (GS
      register 0x44: no call of the register writer FUN_0052F238 with it, no static GIF packet), so its value is the
      one the BIOS / kernel leaves; PCSX2's GSDrawingEnvironment::Reset zeroes it, which the port follows (a plain
      truncation). The real hardware's value after boot is not known.
      Searched again 2026-12-07: no `li rX, 0x44` followed by an `sd` of it in the executable outside two VU1 packet
      builders (0x3B88E8, 0x3C267C: VU tokens 10 / 68 / 88 / 66, not GS addresses), and the game never resets the GS
      itself (no CSR bit-9 write; FUN_00537AF8 is the VIF1 / GIF path reset, VIF codes at 0x61F860; the display init
      at 0x528D5C clears PMODE only). The PAL BIOS images 1.20 / 1.60 / 2.00 (KERNEL plain code) hold no such store
      and no static A+D packet addressing 0x44; their browser code (inside OSDSYS) is compressed and not searched. No
      public source gives the GS's power-on or reset DIMX. So nothing in software sets it; the value is the GS's
      reset state, which only a real-hardware capture can give (T-08). The port keeps 0 (no dither offset).
      Closed 2026-12-07 by decision: no real PS2 is available, so PCSX2 is the reference (its GS reset zeroes DIMX);
      the port's plain truncation matches it. Reopen only if a hardware capture shows a non-zero reset matrix.
- [x] GU-76 Three-player fourth quarter (`split_views`, M-01): with three local players the layout is the quarters
      (3), and the port leaves the fourth to the first view's clear colour. What the game draws there is not traced.
      (closed 2026-12-07: nothing. Each player's render clears only its own viewport (FUN_005116C0 →
      FUN_0052A3F8) and the race frame's start FUN_0052D708 is always called with 0 (no whole-frame clear), so the
      game leaves the quarter as the display buffer held it. The port clears a split target black and fills each
      view's rectangle with its own clear colour (`Renderer::render_views`); camera.md "Split-screen viewports")
- [x] GU-75 Loading screen `MyMoney` (`loadscreen.rs`, U-08): FUN_001AB138 formats the profile's money
      (DAT_00619E00 +0x0C → +0xAC0) with FUN_003240B0 (`$%d`, `$%d,%03d`, `$%d,%03d,%03d`), and every loading movie
      reads it. Resolved 2026-12-07: a new profile's money is traced. The constructor FUN_004C5B78 zeroes +0xAC0, sets
      `MoneyAtCareerStart` +0xAC4 = 30000, loads `tune/progress/tune.knowledgebase` (FUN_0055F498 "tune" →
      FUN_004C96A8; 22000 on the disc), and its career reset FUN_004C6538 (also run for a new career by FUN_004BF768)
      copies +0xAC4 into +0xAC0. The engine, without a saved profile (S-01), shows that new profile's `$22,000`
      (`loadscreen::career_start_money`).
- [x] GU-78 Active props' sleep inputs (`props.rs` `Sleep` / `Props::pre_step` / `Props::hold`, W-04; closed
      2026-12-07): the game's sleep object (record +0x270, FUN_004F27F0; city.md "Sleep") is ported: 15 quiet steps
      (or the 25-step stillness test) freeze the body, 120 quiet frozen steps put it back to inactive, motion wakes it.
      Traced:
      - the push terms are always 0;
      - the sleep test runs before each substep's integration, so its velocity change is the forces since the last
        integration (gravity and damping, which are added after it) × dt plus the last collision phase's contact
        impulses, / mass;
      - a frozen body's velocity and spin stay 0 and its change is the impulses alone;
      - a frozen record stays active in the level, so the contact solver weighs it with its own mass and inertia
        (FUN_004DCFB8 → body vt+0x3C; only a record-less object gets the zero matrix, FUN_004DF318). It has no
        collision query of its own unless its bound is wider than 0.8 on every axis (FUN_00389F38 via the prop's
        vt+0x50; then mask 8, the active objects).

      Ported: the test's change, prop damping (FUN_004DB818, city.md "Prop damping"; most break parts and a few
      props), and the waking body's spin. A frozen prop is a dynamic body with no gravity, held at its frozen pose
      after each step (`Props::hold`), in its own collision groups (`frozen_groups`). As in GU-51, the impulses are
      the Rapier step's (V-01: Rapier solves contacts inside its step, where the game collides at the integrated
      pose).
- [x] GU-77 Prop light glows' collection (`propglow.rs`, R-15): the cell walk, the cell lists (pre-built in the
      library's prop manager, `mc3_assets::prop::Library`) and the 512-prop cap are ported (2026-12-07, glow.md
      "Prop light glows"), and the glow queue's per-view caps (350 / the local player count entries, 500 far
      sprites; `glow::push`). The sources queue in the game's order (traffic latest
      started first, props, cars in their build order reversed, markers; glow.md "FUN_00251AA8 in detail").
      The view depth is |z| as the game's (FUN_0039C5C0's w row, made absolute); moved props follow their bodies and
      are re-filed (FUN_0038CEF0 → FUN_0038EF00, `PropGlows::follow`). Race props are filed and collected like the library's
      (`PropGlows::add`). Closed 2026-12-07: the follow's caller is placed (App_UpdateWorld 0x1A38E4 → FUN_00392190
      → FUN_0038CEF0 at 0x3924D4, after the physics world step 0x1A38C8 and before the draw's collection, the port's
      order); the grid (columns, rows +0x270, origin) is the city pck root's data (city.md "Object light rig"), read by
      `propglow::Grid::read` instead of the per-city table.
- [x] GU-71 Pad vibration timing (`rumble.rs`, I-04): the object's update (vt+0x2C, FUN_005A10F0) has no direct
      call site in the executable (it is reached through a virtual call not found statically), so the port runs it
      once per 60 Hz physics step while driving, after the car's events; the PS2 calls it once per game frame at an
      unknown point. The motors are switched off while the pause menu is up and in the fly camera; what the PS2 pad
      does during its pause is not traced. Searched (2026-12-07): the base constructor FUN_00560680 does not
      register the object in a list; the indirect `jalr` sites through vt+0x2C at 0x2057F8 / 0x2059D8 / 0x206C44
      (sound manager), FUN_002CE830 (paint renderer), 0x515D84, 0x3DECD8 / 0x3DED10, 0x4C4370 (passes f12, which the
      update does not read) and 0x3C3824 belong to other classes; a live PCSX2 breakpoint on FUN_005A10F0 is the
      remaining route.
      Closed 2026-12-07 by a PCSX2 breakpoint on FUN_005A10F0 in an arcade San Diego cruise; its call stack is
      App_UpdateWorld 0x1A3900 → FUN_0051A100 (its tail, 0x51A460: the object manager FUN_00560D80()'s vt+0x18) →
      FUN_002DA1C0 (vtable 0x627880) → FUN_0059BE80 (each of the manager's object lists in turn; the vibration objects
      are list +0x6C / +0x70, vt+0x2C at 0x59C2FC; object 0x01804670, vtable 0x635FE0). App_UpdateWorld takes that
      path when FUN_001A3A50 is false (not paused, a race manager, no chosen race or race type 7): after the physics
      world step (0x1A38C8), the AI (0x1A38D4), the props (0x1A38E4) and 0x2BF8E0 / 0x2BF8F0, once a frame. Otherwise
      (paused, no race manager, a chosen race of another type) it calls FUN_0051A100 at 0x1A3884 with no physics, so
      the update also runs while paused (FUN_005A10F0 then switches the motors off through the player's pause byte).
      The port now runs it once a frame after the steps, on the frame's game step (`main.rs`).
- [x] GU-81 Body chunk texture (`chunks.rs`, R-18; closed 2026-12-07): the chunk models name the city-resident-looking
      `l_roads_fwy_wall04_x`. Level_Load (0x1A8E70) loads them (0x1A9088 FUN_001C7CE8 → FUN_001BF7A8) after the city
      pack, but no archive holds that texture and the city packs register no texture names. So the dictionary lookup
      FUN_002B9B88 misses, its load fails, and the object is the 8 × 8 solid white one (city.md "Texture names").
      The disc's own `conditionlog.txt` logs "Texture 'l_roads_fwy_wall04_x' not found" right after
      `::OPEN::(model/chunk0.mod)` on every level load. The chunks draw white × 0.5, as ported.
- [x] GU-80 Physical traffic interim choices (`traffic_body.rs`, `traffic.rs`, V-07; closed 2026-12-07, the unported
      parts of the contact callback re-homed to F-17, R-18 and R-20, and the props' type-3 hulls split off as GU-82).
      Resolved 2026-12-07:
      - The wheels' push (body +0xC0, FUN_002450F0) is applied by the body's own integration (FUN_005792E0 →
        FUN_00579870 adds it to the position; FUN_0057C610 clears it). The sleep test counts it as push × 1/60
        (DAT_00618E28) in its predicted velocity. Both are ported, as is the long test's impulse check.
      - The graph's +0x24 is chunk 0x4108's flags word, 0 in Tokyo, and the steer sign follows it.
      - An Agro strike's activation uses the car's velocity, as the game's. The velocity getter FUN_00217A88 lifts it
        only with +0x15B set, and the only store of 1 is Roar's traffic push (0x21CBAC in FUN_0021C8E8). That push
        takes player 0's ability (FUN_00514528(0)), which is one kind for the session (vehicle setup FUN_005102C8),
        and nobody activates an ability in split-screen. Clears: the car start FUN_00224748, the next-edge pick
        FUN_00224D70 (also on rejoining, through FUN_0022A338), FUN_00229988, FUN_002297B8, FUN_002235C0 and
        FUN_00223F08.
      - The impact voice and the body chunks of the contact callback are ported (traffic.md "Traffic sounds",
        particles.md "Body chunks"), as are the strike gate (damage byte not negative), the smoke / burst bytes
        +0x156 / +0x155 with their decay, and the struck car's chunk burst (FUN_00228758).
      - The "Agro hint" is the statistic `gHTR` (FUN_004BF040 with the key at 0x640708, after FUN_00513718), not a HUD
        hint; it moves to X-13 with the other statistics.
      - Bounds (6 of 42 not boxes): the two 18-wheeler composites hold boxes only, placed as cuboids (exact). A
        `type: geometry` file builds the type-3 polygon bound (GEOMETRY → FUN_00478790, type byte 3, vtable 0x633010),
        whose tests walk its polygons one by one (vt+0x6C FUN_00491AD0, vt+0x68 FUN_00492230); city.md's "convex
        hull" name for type 3 was wrong. A closed convex polygon set is its hull (the same surface); the train and
        tram (open boxes, no bottom) and the concave flatbed and snowplow (by up to 0.53 m) are their polygons as
        triangles in a compound (`traffic_body::geometry`; Rapier collides no moving trimesh with the city's; the
        open-shell rule from GU-82).
      Re-homed: the 18-wheeler's 0.45 impulse scale against type-11 objects (blast objects) → F-17; the parts
      (FUN_00228B90, FUN_00228E00) → R-20; the body bits (DAT_00615838, `ambientBodyChunk`), the window glass (FUN_00229018 →
      DAT_00615834, `ambientWindowGlass`) and the strike burst's sparks (FUN_001D4ED0, ported) → R-18.
- [x] GU-113 The traffic body bits' light scale (X-09; opened and closed 2026-12-13): the bits read the car's object
      rig (+0x1A0) as the draw FUN_0022AEC8 last left it. Pass 1 per car and view: FUN_0039C5C0 tests the car's sphere
      (+0x64, pool radius +0x270) against the frustum and returns its view depth (the plane set's w row, −z; |·| kept
      at car +0x160); the byte car +0x15C + view is 1 (not drawn) when FUN_00229C00 < that depth or the sphere is
      outside, else the occluders FUN_0039E8E0 decide. FUN_00229C00 = DAT_006B7BC4 (copied from DAT_006157D0 = 200 at
      0x229A40 / 0x22DB80; the front end's entry FUN_001BE628 doubles it, saved in DAT_0061453C, its leave restores
      it at 0x1BEB24) for a car without a scripted slot (+0xB4) or one that stays still (FUN_00230268); a scripted
      car adds the pool's `DrawDistance` (+0x1F8) and the byte +0xBB + view, which FUN_00229420 sets each draw to
      min(255, (1 − |n · tangent +0xE0|) · (DrawDistance + base)), n the unit vector from the road point +0xD4 to the
      camera (0x70000054). The rig (0x22B7E8) runs when the car's byte is 0 in some active view, or any of its four
      dropped parts (+0x168, records 0x6B9EE0 + 0x60·k written by the part drops FUN_00228B90 / FUN_00228E00; flag
      +0x52, matrix +0x10..+0x3C) passes the same test with radius 2 (the depth through VU0 at 0x22B658..0x22B6B4).
      Ported: the car's rig scale (`CityTraffic::set_rig_scale` / `bit_colour`, refreshed in `sync` for pooled cars,
      which have no scripted slot, at 200 m; the reset rig's 0.25 until a car is first drawn). The parts' half
      waits on the part drops (X-09).
- [x] GU-114 Traffic bodies' paint and draw distance (found and closed 2026-12-13 with GU-113): FUN_0022AEC8 draws a
      traffic car only while its byte (GU-113) is 0 in some view; after posing it calls FUN_0021F8E8(f, pool, car
      +0x178), which writes `BodyColorTune`[+0x178] and f into the model's parameter values (pool +0x2AC) at the slots
      the pool set-up (0x22098C..0x220A2C) found by name with FUN_002B31E8: `ambientBodyColorR` / `G` / `B` / `A`.
      Those belong to `ambient_body`, shader class 0x2E (vtable 0x62F788; setup FUN_003B8A98 registers them with
      defaults 1, 0, 0, 1), whose draw setup FUN_003B8BD8 makes the GS base colour (state 8) = (R·255, G·255, B·255,
      ((int)(A·255) + 1) >> 1). Scripted cars draw their index in the slot reset FUN_00223F08 (rand % 8 on the
      traffic LCG, 0x224170..0x2241BC). Ported: the exporter gives `ambient_body` materials their own key
      (`extras.mc3.kind` = basecolor); the renderer takes the instance colour there only (flags bit 8; the model's
      other materials ignore it, bit 9); `CityTraffic::instance_cars` gives each car's gate (draw distance with
      the scripted byte FUN_00229420) and base colour; main.rs hides cars past the draw distance, outside the
      frustum or occluded and paints the rest; `Scripted::place` draws the index. The fade's band is GU-115.
- [x] GU-115 The traffic bodies' fade (GU-114; opened and closed 2026-12-13): FUN_0022AEC8 sets the byte car +0xBF + view to
      0xFF up to 0.75·D, (D − depth) · 255 / (0.25·D) beyond (0 when culled or occluded), and FUN_0021F8E8 gets f =
      (255 − 4·b) / 255 for b < 0x40, else 0: the `ambientBodyColorA`, so As = f × the texture alpha and
      `ambient_body`'s (Cd − Cs)·As + Cs fades the body out over the last 1/16 of D (187.5..200 m in play). The
      engine draws `ambient_body` opaque (Pass::Opaque) until the cull. Close by drawing those materials blended
      while f > 0. Engine notes: the pass is per node, not per instance, so a fading car needs its body drawn in a
      blended pass (result Cs·(1 − As) + Cd·As, As = texture alpha × f: an inverted source alpha) while the
      others stay opaque, e.g. a second instance buffer for the fading cars, or the opaque pass skipping them.
      Ported: `ambient_body` primitives of opaque nodes draw in `Pass::BaseColor` right after the opaque step
      (pipeline `inverse` = (Cd − Cs)·As + Cs, z write, `fs_base_color`), with As = the texture alpha × the instance
      alpha (no vertex alpha: program 15 takes none); main.rs gives each car ((int)(f·255) + 1) >> 1 / 128.
- [x] GU-116 Pedestrian look → textures (F-21; opened 2026-12-13): the spawner gives each pedestrian a look
      0..15 (a per-type counter, peds.md) that reaches the model draw (vfunc +0x28 of the type's +0x34 LOD group,
      class not yet found), and each body has four face textures `a1..a4` (batch 0, head and arms) and four clothing
      sheets `b1..b4` (the clothed body; checked by eye on San Diego mped01). The LOD group holds 16 material sets
      (+0x04 count, +0x08 → { type, → slots, u16 2, u16 2 }), set k = (a(k/4+1), b(k%4+1)) per shader (or b-first,
      Atlanta mped02 / Detroit fped02, whose head batch is shader 1), read by `PedBody.Looks`. Closed 2026-12-13:
      look k draws set k. The body entries are fixed by FUN_0046AF38 (via the pool's +0x18 list, FUN_0046B710),
      which gives the +0x34 LOD group vtable 0x626C60 (FUN_002A6760); its slot +0x28 FUN_002A64D8 is called as
      (group, 0, skeleton, 0, LOD, look) and draws set min(look, count − 1) (16-byte set records, `look << 4` into
      +0x08) through FUN_002A7EF8, so with 16 sets look k is set k, as `PedBody.Looks` / `ToRiderModel` use.
- [x] GU-117 Cutscenes without `cast.ian` (F-51; opened 2026-12-13): the game loads a cutscene's animation only
      from `cast.ian` (the per-actor `.anim` path is unreachable, cutscenes.md), which only the two
      `racestart_13l_puffy` scenes ship; for every other scene the load fails (the +0x0C1C ok byte cleared). What
      the game then shows: nothing — traced 2026-12-13, the cutscene manager's start FUN_0026CFE8 activates the
      manager (+0x18 = 1, the camera hand-over through the callback FUN_0026C550) and starts the scene only when the
      ok byte (scene +0x10C1C) is set, and the scene update FUN_003122B0 does nothing without it; so a scene
      without `cast.ian` is skipped and the race keeps its own camera. Closed: the engine already does this — the race
      intro loads with `Cutscene::load(dir, false)` (main.rs, the FUN_003DF450 path), which fails without
      `cast.ian` and logs "not played", keeping the race camera; the `.anim` curve path is used only by the
      `--cutscene NAME` viewer (a dev aid for the unused data, not game behaviour).
- [x] GU-119 Traffic against a controlled ambient (`traffic.rs`, AI-02; opened and closed 2026-12-13): the game's
      FUN_002297B8 treats a race's controlled ambient like any traffic car (type 2, its render handle +0x38 set by the
      per-car update both arrays share, the same vehicle activation FUN_00229C78). The engine's scripted cars now have
      their bodies (`body_cars`: slot = the pool's slot count + k, as `sound_cars` keys them), so they collide, are
      made physical by impulse, Agro or a touching braking car, run the physical tick (FUN_0022E8F0 runs only that for
      a car with a vehicle; the despawn skips path cars) and come back through FUN_00229FC8 (`return_scripted`: a
      handed-over car as a pool car in a borrowed slot; a path car posed at the body, refused by FUN_0022A828 when it
      moved over 6.5 m or turned round, which its path drive ignores until the hand-over); their lamps follow the body.
- [x] GU-168 The traffic cars' contact material (V-07, `matslots.rs`, `TrafficBodies::set_materials`; found and closed
      2026-12-20; traffic.md "Contact material"). The port gave their boxes the bound file's inline 0.5 / 0.1, which the
      game never uses. A run-time pool has its own 0.25 / 0.4. A packed pool's box holds the packer's id (29 + its place),
      which finds the race's slots: the run-time pools, one per AI car type, the local players' cars; a slot freed since
      the city was loaded gives 0 / 0, an id past the count slot 0 (1 / 0.1). AI cars of one type now share their
      material too. Checked: the packs' ids in all four cities, unit tests of the order, the freed slots and the shared
      type, and the slots logged in a race (2 pools, 3 cars) and the cruise. Not compared with the running PS2 game.
- [x] GU-171 `aa_trim`'s ambient lift (opened and closed 2026-12-20, corrected 2026-12-21). FUN_002FC880 (0x2FCF24..
      0x2FCF4C) writes `trim_color` through FUN_002F7C98 as (0.9, 0.9, 0.9) with the fourth float, the lift, a constant 0
      (`sw zero` at 0x2F7D04). The earlier reading took it for the shadow colour's alpha, which goes to `shadowA`
      (GU-131), and lit the trim lines too brightly. `trim_lift` is removed and `aa_trim` is lit by the rig alone. Checked
      against the Buy Vehicles save (customisation.md "The garage against the software frame").
- [x] GU-178 The display's two-circuit merge (R-23; opened and resolved 2026-12-21, from GU-128). R-23 says "no interlace filter to
      port", but the display set-up FUN_00529BC8 (the only writer of PMODE, SMODE2, DISPFB1/2, DISPLAY1/2 and BGCOLOR;
      called from FUN_0052A1A8 at 0x52A238 with the env at 0x715A40, or 0x715A40 + 40 × (DAT_00715A38 & 1)) builds
      PMODE from the env's: with DAT_0061C3A0 < 1 and DAT_00715A2C = 1.0 (the fade level), DAT_0061C3A4 = 0 gives
      EN1 only with ALP 0xFF (no merge), DAT_0061C3A4 ≠ 0 gives EN1 + EN2, MMOD, ALP = DAT_0061C3AC; DAT_00715A2C < 1
      gives EN1 blended with BGCOLOR at ALP = DAT_00715A2C × 255 (a fade). With DAT_0061C380 = 2 (neither 1 nor 3)
      circuit 2 reads the same buffer one line down (DISPFB2 DBY + 1, DISPLAY2 DH − 1, DX + DAT_0061C3A8). Observed in
      the rival_icons race (RAM dump): DAT_00715A2C 1.0, DAT_0061C3A4 1, DAT_0061C3AC 128, DAT_0061C380 2,
      DAT_0061C3A8 2, so if the registers were last set with these, the screen is a 50 / 50 merge of each line with the
      next, shifted 2 clocks right (DISPLAY MAGH 4: about 0.4 pixel at 640 wide); a vertical soften, mean unchanged (so
      not GU-128's brightness). Open: FUN_0052A1A8 calls the set-up only in the first two frames (DAT_00715A38 < 2) or
      with DAT_0061C39D set (0 in the dump), so which switches the live registers were set with is not shown (PINE does
      not map 0x12000000; the GS registers read 0). Next: the writers of DAT_0061C3A4 / DAT_0061C39D, then port the
      merge under the PS2 look if it is on. PCSX2's default "PCRTC anti-blur" may hide it, so PCSX2 is no reference.
      Further: the executable's initial data has DAT_0061C3A4 = 1, DAT_0061C3AC = 0x80, DAT_0061C380 = 2,
      DAT_0061C3A8 = 2 and DAT_0061C39D = 1 (FUN_00527E3C clears the last at 0x528040; DAT_0061C3A4's only writer,
      FUN_00528C9C at 0x528F44, clears it only when DAT_0061C380 = 0). So every call the set-up makes uses the
      merging branch whenever the fade level is 1. The frame flip FUN_005280BC also rewrites DISPFB1 / DISPFB2 every
      frame (0x528220..0x528238): it reads CSR FIELD (0x12001000 bit 0x2000) and either sets DISPFB2's DBY to
      DISPFB1's + 1, or adds DAT_0061C388 / 2 to both and 1 more to DISPFB2's, so circuit 2 stays one line below
      circuit 1 per field. The env's SMODE2 is 1 (INT 1, FFMD 0: field mode). Together this is the interlaced flicker
      merge: each shown line is the 50 / 50 mix of two adjacent frame lines (DAT_0061C384 / DAT_0061C388 read 512 / 512
      in the dump). Still to show: the fade level and the present hook at the set-up's last call, to be
      sure the merge branch (not EN1 alone) set PMODE.
      The fade level DAT_00715A2C is a lerp (0x527B1C..0x527B44: DAT_00715A20 + (DAT_00715A24 − DAT_00715A20) ×
      DAT_00715A1C) and sits in .bss (the one load segment ends at file size 0x4D7074, va 0x677074), so it is 0 until
      that runs. The set-up's request flag 0x6F487D is set only by FUN_005295EC (0x529634) and cleared by FUN_005290E8;
      FUN_0052A1A8 then runs the set-up only while DAT_0061C39D ≠ 0 or in the first two frames, and otherwise clears the
      request and calls FUN_0042A930(0x6F66D0) instead. So PMODE keeps the value of the last early call; which branch
      that was depends on the boot order of the fade update and FUN_00527E3C (which clears DAT_0061C39D), not yet traced.
      Resolved from the PCSX2 save state itself: its "PCSX2 Internal Structures.dat" (zstd; Windows' tar extracts it)
      holds the GS privileged registers as the game left them in the rival_icons race: PMODE 0x8067 (EN1 + EN2, CRTMD 1,
      MMOD, AMOD, ALP 0x80), SMODE2 1, DISPFB1 0x11000 (FBP 0, FBW 8, PSMCT16, DBY 0), DISPFB2 0x80000011000 (DBY 1),
      DISPLAY1 0x1FF9FF02048290 (DX 656, DY 72, MAGH 4, DW 2559, DH 511), DISPLAY2 0x1FE9FF02048292 (DX + 2, DH − 1),
      BGCOLOR 0. So the merge is on in play. Ported under the PS2 look (post.wgsl `ps2_display`): each texel of the
      quantised 16-bit copy is circuit 1 × 128 / 255 + circuit 2 × 127 / 255, circuit 2 being the texel one line down,
      0.4 pixel right (2 clocks at 5 a pixel; inference: taken as a linear mix of the two neighbouring texels).
      Verified: a PS2-look shot of the matched San Diego view renders with the merge and nothing else changed; the
      goldens do not use the PS2 look. Not compared line for line with PCSX2, whose PCRTC anti-blur option may undo
      the offset.
- [x] GU-177 The pause menu's controller in split-screen (M-01; opened and resolved 2026-12-21). The menus' pad
      reader hudKeyboardInput (FUN_004208C8, update FUN_00420EE8 → FUN_00421550) ors the buttons of every port its
      mask +0x48 enables, 0x33331 by default (DAT_00618CE8; FUN_0034E8D0 restores it). Only MenuDisconnect's
      activation FUN_0034E578 narrows it to the controller of the player in front end +0x220 (0x70 · 16^port, −1 →
      all). So any pad moves the pause menus; the start that resumes is still the pausing player's (FUN_003EA310).
      Port: `update_pause` ors pads 2..4 in (their start to `toggle_pause_by`), the title menus read
      `Input::menu_pad_buttons`. Verified by build, tests and golden; no second physical pad was driven here.
- [x] GU-176 The capture-the-flag / tag flag icon in split-screen (M-01; opened and resolved 2026-12-21: the
      `ctf_flag` model now has one masked set per view, its carriers from that view's eye and viewer, the column flags
      in every set; verified by a two-player capture-the-flag run). FUN_003E4810 /
      FUN_003E4580 run per view player like FUN_003DB3E8 (the viewer's own car only while it carries); the port's
      `ctf_flag` model has one instance set, built for player 1's view (its eye and own car), so player 2's view shows
      player 1's view's flag icons. Remaining: per-view sets as `fx_opponent_icon` has (multiplayer.md "Gaps" 5).
- [x] GU-175 Player 2's car in split-screen (M-01; opened 2026-12-21; resolved 2026-12-21: player 2 keeps its own
      choice — garage slot 0 after a loaded save with garage cars, showroom 0 otherwise — and races that car, set up as
      the player's; verified by a two-player render with a different car for player 2, multiplayer.md "Gaps" 2). The race spawns every extra local player in a
      copy of player 1's car (model, paint, tune). The game gives each player its own choice (DAT_006F2CF0 + p, index
      DAT_006F2CF2 + 2p; showroom 0 after the profile reset FUN_00577980) and copies it into the set-up's +0x120 +
      0x2C·p. Remaining: the arcade's per-player car row, the load path's initial value and FUN_004B6BD8's copy
      (multiplayer.md "Gaps" 2).
- [x] GU-174 Cutscene actors' shader passes (F-51; opened 2026-12-21 with F-19's rider passes). A cutscene actor is a
      pedestrian instance (FUN_0045E968) drawn by FUN_00460350 through program 1's skinned entry; whether that draw
      runs the rider shader classes' draws (vt+0x28: the record colours, mem 53, the reflection scale) and the
      templates' program-9 second passes is not traced. Interim: the engine draws a cutscene actor's first pass alone,
      with the template's basecolor (`skinned_actor` without `RiderInputs`). To resolve: trace FUN_00460350's batch
      draw and port what it runs. Narrowed 2026-12-21: after the rig hook (PTR_FUN_00615D08) FUN_00460350 draws the
      mesh by FUN_00458C88(ped +0x158, model +0x38, 1) when FUN_0045F918 is set, else FUN_005B6090(the animation's
      first frame, model +0x38, its count), then calls the model's vt+0x28 → +0x10; whether either reaches the shader
      classes' vt+0x28 draws is the next step. Both are the pose builders (anim.md: FUN_00458C88 → FUN_00240040 per
      bone; FUN_005B6090 → FUN_005B6E90), so the mesh draw is that last call, through (model +0x38) +0x28 → +0x10:
      its target and whether it dispatches the shader classes are next. Per peds.md the instance draw is
      FUN_0046ACE0 → the LOD group's slot +0x28 FUN_002A64D8 → FUN_002A7EF8 (material set min(look, count − 1)),
      which calls each set entry's (+4) +0x18 by `jalr` (0x2A7F6C, 0x2A7F84, 0x2A7FAC, 0x2A7FF8) and FUN_002ADAF8;
      whether (+4) +0x18 is a shader class's draw (vt+0x28) is the open point. Resolved 2026-12-21: (+4) +0x18 only
      fetches entry i; each entry is drawn by FUN_002A98C8, which calls every batch's shader class draw (vt+0x28, or the
      override DAT_00615D80's). But a race starter's type takes the other branch of FUN_0046ACE0: FUN_0046B228 builds
      it (`racestarter_mped01` / `_fped01`) through vtable 0x632D68 slot +0x20 FUN_0046A990 → FUN_0046AA18, whose
      rider branch sets type +0x2C = the record's model and +0x30 = record +0x10, the record being FUN_002CAB68(name +
      `_0`): the 0xC0-byte `decal.pck` record at the name's place in the formatted rider names (DAT_00619AD0 +0x50), so
      `cutscene::rider_slot`'s slot. FUN_0046ACE0 then copies it to DAT_006D4C70.. / DAT_00618990.. field for field
      as the bike's FUN_002E97A8 does and calls the same three class draws ((+0x2C) +4 +0x20, vt+0x28). The one
      difference: the bike overwrites DAT_006D4CC0..CC with the car's chrome (FUN_002C6628), the starter keeps its
      record's +0x80..+0x8C, which `rider_chrome` reads (0x3C05E0); the starters' records hold (1, 1, 1, 0.25)
      (slots 56..69). DAT_00615FEC = 2 around the draw is the texture-streaming bind mode (city.md), not a shading
      input. Ported: `load_cutscene_actors` gives each actor its slot's record (`read_rider_record`) and that chrome,
      so its materials draw both class passes (`skinned_actor` with `RiderInputs`), and the actor draw lifts
      `rider_chrome`'s ambient as the bike's does. Verified by eye (`--cutscene racestart_13l_puffy_2c_1 --cutscene-at
      271.694,0,-720.654,-5,0,0` in detroit_dawn_clear, before / after at 60 and 150 frames): the starter's trousers
      lose the pale first-pass-only band and show the dark cloth with its detail map; the jacket gains its sheen. The
      goldens have no cutscene (8/8 unchanged).
- [x] GU-173 The car shader classes' reflection scale (R-11; opened 2026-12-21, found with F-19). FUN_003B5F50(lod,
      texture-matrix record), which sets a layer's `scales` / `scalet` to lod · (0.35 + 0.65 · (fov − 25) / 40), is
      called by 36 class draws (0x3B6DC8 … 0x3C3520), the car classes' included (e.g. `default_shiny_rim`'s
      FUN_003BB378). The engine draws the car classes' texgen passes at their templates' constant scales, which match
      the game only at a 65° view. The riders' classes are ported (`mc3_render::rider::fov_factor`). To resolve: read
      each car class's lod (its call's first argument) and scale those passes by the view's factor.
      Traced 2026-12-21: FUN_003B5F50 writes its result into the record's `scales` / `scalet` waveforms (+4 / +0xC → a = 0,
      e = lod · factor, type 0) only where the template defines them, then rebuilds the matrix (FUN_002AF178). fov is the
      viewport's +0x19C, the camera's vertical FOV that FUN_005311F0 stores, so 40..60 in the chase tunes (SSFovMin /
      SSFovMax: 399 tunes 40 / 60): a factor of 0.59..0.92. The compiled records hold 0.5 (1 on `carpaint`, `car_window`,
      `aa_trim`'s +0x1C), so the port's 0.5 equals the game only at about 34°. Lod and layer per class draw (template factory
      FUN_003B3800 → vtable +0x28; DAT_00618988 = 1.0, no writer): lod 1 on instance +0x1C (the first layer's matrix) for
      `carpaint` (FUN_003B6DC8), `chrome` (FUN_003BC570), `exhaust_chrome` (FUN_003BCAE8), `aa_chrome` (FUN_003BBB88),
      `more_chrome_wheel_hi_lod` / `_aa` / `tex_overlay_` / `subtract_` (FUN_003BDC50), the emissive and player lights
      (FUN_003C0DE8, FUN_003C1440, FUN_003C1AB0, FUN_003C2838); lod 1 on the second layer's matrix ((+0x24) +0x14) for
      `masked_chrome` (FUN_003BD0C8), `default_shiny` / `default_shiny_rim(_no_alpha)` (FUN_003BB378), `more_chrome_wheel`
      (FUN_003BE4D0), `brake_rotor` (FUN_003B9C08), `bike_brake_rotor(_no_glow)` (FUN_003BA1C8 / FUN_003BA408), `sprocket`
      (FUN_003BA780), the third brake lights (FUN_003C2060) and the cop lights (FUN_003C2D48, FUN_003C3520); `tire`
      (FUN_003BF000) lod 0.5 on +0x1C. No call: `car_decal`, `drop_shadow`, `brake_caliper`, the base renderer's
      templates, `lit_textured*`, `ambient_body`, `licenseplate`, `hood`, `train`, `distort`; Through helpers
      (mapped the same day): `colored_glass` (draw FUN_003B7690 → FUN_003B7600, lod 1 on the second layer), `rubber`
      (FUN_003B81B0, 0x3B826C: lod 1, second layer), `aa_trim` (setup vt+0x3C FUN_003BB5B8: lod 1 on +0x1C),
      `car_window` (factory → FUN_003B7760, vtable 0x62F7E0, draw FUN_003B7FC8: lod 1 on +0x1C),
      `carbon_fiber` (vtable 0x62F368, draw FUN_003B8430: lod 1 on +0x1C); `carpaint_novinyl` (FUN_003B6FF0, only
      FUN_003B5FF0) makes no call and keeps its compiled 0.5. Vtable 0x62F418 (draw FUN_003BB020, lod 1 on the second
      layer) is no car template's. Ported 2026-12-21 (engine side, no re-export): `mc3_assets::Material::fov_lod` names the classes by template;
      the material upload writes −lod as the texgen scale of their rig / masked / shiny / rubber layers and scene.wgsl
      `texgen_scale` makes it lod × `camera.view.x` (`rider::fov_factor` of the frame's vertical FOV, set every frame by
      `frame_from`); the sites with the scale written in take the factor directly: `car_window`'s pass 2 (compiled 1),
      `colored_glass`'s pass 2, the emissive lights' pass 2 and carpaint's pass 1 (its first layer, compiled 1). Test
      `fov_scaled_classes_are_named_by_their_template`; goldens within tolerance, the car scenes moving by up to 0.8 % of
      pixels on the car's reflections. The chrome vinyl (`Renderer::set_decal_color`'s 0.5) is
      right as it is: it is `car_decal`'s (`Material::is_decal`), whose class draw FUN_003BACE0 makes no call.
      Carbon fibre's passes 2 / 3 too (2026-12-21; inference: the instance's only
      texture-matrix record is +0x1C, compiled 0.5, the scale those passes cite; the golden cars carry no carbon, so the
      images are unchanged). Carpaint's pass 3 too (resolved 2026-12-21): program 13 runs both texgen sets through the one
      texture matrix at VU mem 16..18 and its three passes share the coordinates (vu1.md "`carpaint_3pass_dc`"), so
      pass 3 reads the +0x1C record the class rescales; the three garage goldens were re-stored one at a time after
      checking that every changed pixel lies on the car (the paint's reflection, up to 1.67 % of pixels). `tire` (lod 0.5) is drawn since
      2026-12-22 (vu1.md "The tyre class").
- [x] GU-172 Car shaders' undrawn second passes (R-11; opened 2026-12-20, found while closing GU-12). The engine
      draws only the first pass of these templates' two (shaderlib, PS2 section), so the layer the second lays over the
      car is missing:
      - `colored_glass` (program 7 twice; 142 instances in the 94 packs): the second pass layer binds `__envmap__`.
      - (Ported 2026-12-20: `default_shiny`, on nearly every car's trim. The template factory FUN_003B3800 builds it on
        class 0x62F3C0 (0x3B3E3C), the rims' `default_shiny_rim`: draw FUN_003BB378, mem 53 = DAT_00618960 =
        (0.8, 0.2, 0.8, 1). Its pass 2 (program 7, the second layer's `__envmap__`, basecolor 64 64 64 127 under
        `modulate`, `ps2blend Cs 0 Ad Cd`) is the rim's "add" pass, `RigPasses::Shiny`.)
      - (Ported 2026-12-20: `rubber`, class 0x62F520 (0x3B3F30). Its draw FUN_003B81B0 uploads mem 53 = (0, 0.8, 1, 1)
        itself; pass 2 (program 7, `lighting none`, texgen scale / slide 0.5, the second layer's `__specular__`,
        `modulate`, basecolor 127 127 127 255, `blendset normal`) lays the map × 63 / 128 over pass 1 by its alpha ×
        ⌊128 · clamp(n_c.w + 1, 0.8, 1)⌋ / 128: `Model.Rubber` → `extras.mc3.rubber` → `RigPasses::Rubber`, scene.wgsl
        flags bit 24, `envmap::rubber_pass` (test `rubber_lays_the_map_by_its_fresnel_alpha`). The instance colour is
        taken as neutral, as for every rig-lit first pass. Rubber instances without a second layer draw one pass.)
      - (Ported 2026-12-20: `colored_glass`, class 0x62F838. Its setup FUN_003B73B8 writes `basecolor` (state 8) = the
        glass colour for pass 1 and uploads mem 53 = DAT_00618970 = (0.9, 0.123, 1, 1.5), which nothing writes. Pass 2
        is a fresh pass (vu1.md "Inherited pass state": `modulate`, `texgen` from its own line) that sets its own
        basecolor 255, neutral, so mem 42 = (128, 128, 128, 128). It lays the second layer's `__envmap__` × 1 over pass 1
        by its alpha × ⌊128 · clamp((n_c.w + 1) · 1.5, 0.123, 1)⌋ / 128 at 0.5 · (0.9 · clip.xy + n_c.xy) + 0.5,
        normal-blended; `alphafunc greaterequal` 127 with `failalpha rgbonly` keeps the colour write and drops only alpha
        and depth. `Model.GlassMap` → `extras.mc3.glassMap` → `RigPasses::GlassMap`, scene.wgsl flags bit 26,
        `envmap::glass_alpha`.)
      **Closed 2026-12-20.** Every listed template's second pass is drawn. The one interim, the emissive lights' pass
      2 needing mem 40.x bit 0 from the car draw, is carbon fibre's and is recorded under GU-126. Verified by the unit
      tests named above, the 94 re-exported cars, cargo / dotnet tests and the 8 goldens (the drive shot's rear lights
      compared by eye with the previous baseline); not compared with the PS2 game.
      - (Ported 2026-12-20: the emissive lights, `emissive_headlight` / `_brakelight` / `_taillight` / `_reverselight`
        and `player_taillight`. These are one pass of program 10 `specular2_dc` binding (lens, `__envmap__`); the factory
        FUN_003B3800 builds them on classes 0x62E758 / 0x62E808 / 0x62E8B8 (taillight and player_taillight) / 0x62E860.
        Each setup (FUN_003C2200 / FUN_003C15F0 / FUN_003C0980 / FUN_003C0FA0) uploads mem 52 = (127, 127, 127, 255),
        mem 53 = DAT_00618960 = (0.8, 0.2, 0.8, 1) and texture 1's registers (ALPHA 0x44, FRAME alpha masked), and
        writes `basecolor` from its `*_on` registry switches, which no pack sets (the car
        update writes them by index, below). Off: the headlight white with alpha (0 + 1) >> 1 = 0, so its lens
        pass is transparent; the brake and reverse lights grey 127 with alpha 0x80; the taillight 0x80FFFFFF. Pass 2 lays
        the map at 0.5 · (0.8 · clip.xy + n_c.xy) + 0.5 × 127 / 128 by its alpha × ⌊255 · clamp(n_c.w + 1, 0.2, 0.8)⌋ /
        128. `ModelLoader.EmissiveBasecolor`, `Model.Emissive` → `extras.mc3.emissive` → `RigPasses::Emissive`, scene.wgsl
        flags bit 25, `envmap::emissive_alpha`. Interim, as for carbon fibre (GU-126): program 10 draws pass 2 only with
        mem 40.x bit 0, which the class does not upload (the car draw's x = 3 / 2 / 0 by LOD and vinyl flag), and the
        port draws it on every car. The lit states are ported below.)
      - (Ported 2026-12-20: `emissive_thirdbrakelight`, class 0x62E7B0 (FUN_003B3800 at 0x3B3A58), 58 instances. Its
        setup FUN_003C1E28 writes `basecolor` grey (int)((`thirdbrake_on` · 0.25 + 0.5) · 255) = 127 with alpha 0x80 and
        mem 53 = DAT_00618960 = (0.8, 0.2, 0.8, 1); pass 1 is program 15, rig-lit; pass 2 (program 7, `lighting none`,
        the second layer's `__envmap__`, `modulate`, its own basecolor 255, `blendset normal`) is
        `default_shiny_rim_no_alpha`'s pass, so it is drawn as `RigPasses::Shiny { no_alpha }`.)
      - (Corrected 2026-12-21: the lights do light. FUN_002FC880 writes the lights, brake, high-beam, reverse and cop
        levels into the registry copy through the body record's index table (+0x2C), so no name is referenced; vu1.md "The
        car's light levels" has the setters and each class's colour and lift. Ported for `emissive_*`, `player_*`,
        `emissive_coplight_pass1` / `_pass2`, `colored_glass` modes 1 / 2 and `chrome headlight`: `Model.Lights` →
        `extras.mc3.light` → `LightLens`, `Renderer::set_car_lights`, for the player and the opponents. The factory gives
        the `player_*` light templates the `emissive_*` classes, so 51 materials drawn at twice their brightness now take
        127. `emissive_coplightbar` is in no exported pack. Unit tests `light_lenses_follow_the_class_setups`,
        `the_lights_flag_drives_the_first_fade`; the lights-on colours are from the exe, not compared with PCSX2.)
      - (Corrected 2026-12-21: `colored_glass`'s first pass draws under ALWAYS, as the save's TEST 0x51103 shows. The port
        tested it against 55 / 128 and dropped the lens, which left a bright disc behind the tail lamps. `colored_glass`,
        `rubber`, the third brake light and the cop lenses export their pass-1 states. The cop lens's pass 1 uses
        `colored_glass`'s fold, whose frame-alpha rule (GEQUAL 63) is not its own `alphafunc always`.)
      Each needs its class setup (mem 53, basecolor, blend) traced from the template and the class's vt+0x3C, as done
      for `carpaint_novinyl` (GU-12) and `masked_chrome` (vu1.md). Counts from a probe of every car pack's shader
      bindings (`CarDefinition.ReadShaderBindings` / `SecondLayerTextures`).
- [x] GU-167 Garage movies (C-01 / C-05 / U-04, garage_movie.rs; opened 2026-12-16, closed 2026-12-22). The top level and
      the four shops run on the shipped movies, which own every list, prompt, answer and the name editor; the engine is
      their host (customisation.md "The garage movies"). No interim choice is left in `garage_movie/`:
      - 2026-12-16 to 12-21: the shops, the views (FUN_0032D4B8), the opened rows (FUN_0032A710), the locks
        (FUN_0032A098), the suspension previews, the drive-out, the room's prop passes, light maps and glow.
      - 2026-12-22: the host dialogs replaced by the movie's (`vehicles.rs`); every list's row statuses; the performance
        figures and bars (`stats.rs`); the Select help by the five shops' functions (`help.rs`); numbers cut, not rounded;
        the display brightness; the car paint, windows, tyres and own-colour rims (vu1.md, R-11).
      - Verified: movie-driven tests on the shipped packs; live garage states (names, statuses, help text, figures); the
        same garage view against the PS2's software frame, mean error 15.56 → 9.67 of 255; purchases, sales, renames, test
        drive and every way out run in the port.
      - Not measured: what makes up the remaining 9.67. The wheel dimensions' fit test is its own entry, GU-199.
- [x] GU-166 The career map screen (U-04, `navsys.rs`, `App::navsys_open` / `navsys_update`; opened 2026-12-15;
      frontend.md "Career map (navsys)"). Interim: Select in a career cruise or race (race state 4) opens the
      `navsys` / `navsys_t` / `navsys_inrace` movie over the paused game with its fixed texts, the city, cash and
      profile name and the legend colours, the movie reading the pad; `ExitNavsys` closes it after the two-frame
      countdown and Select at once. 2026-12-16: the current city map, behindFlash background, localized
      navTitlePS2 title and global checkpoint, racer and player markers are drawn (FUN_0026E7E0, FUN_00289848).
      2026-12-17: career cruise without RaceProgress opens the map. Cycle destinations with the D-pad
      and mainland cities with L1/R1. Local race offers, moving rivals, tournaments, garage and movers
      use world positions. The movie confirms a local target for the minimap and direction arrow.
      Locked cities show the locked map and padlock. Unlocked cities support routing through Movers.
      2026-12-18: opening during a rival challenge asks whether to continue. No restores the
      cruise list and releases the driver. Yes resumes the chase. Native checks in frontend.md.
      Race and movie panels draw illustrations and thumbnails. Circle opens
      the task-filtered archive, with playback and return to the selected clip (frontend.md).
      2026-12-20: the lists (contents, 25 m rule, order, first selection), the panel's texts, the pictures with the
      hookmen's portraits and the questions are the game's (FUN_002A3E90, FUN_0026F8B8; frontend.md "The lists").
      The invented routing through the movers and the garage is removed: another city or a wrong car only gives the
      game's notice. Checked live through the control channel on a San Diego save (`tools/nav_smoke.py`).
      The map's icons are the game's textures, sizes, colours and destination pulse (FUN_002885F8; frontend.md
      "The map icons"). 2026-12-20: tutFlagImage drawn; PC: no controller-lost message (no such pause, GU-150). 2026-12-20: the opening on an announced event is ported (frontend.md "Opening on an
      announced race": the find_hook race's +0x13B4 is 1 and the tournament task's +0x104 2, so the map shows the
      announced city, selects its record and takes the prompt down). After a match in another city the session's city goes
      back to its garage (FUN_0026F4E0's loop, FUN_00289CD0 = the city's garage record), as ported (the map's sounds: 2026-12-20, FUN_00207068's stop is ported, `GameAudio::map_open` /
      `map_close`, and the game's pause holds every voice outside group 10 `Pause` while the map, the pause menu or
      the paused replay is up, `GameAudio::set_paused`, audio.md "The pause"; the movies' audio stays out of it, as in the game,
      where it reaches the SPU2 through libsdr and not the sound manager; frontend.md "Sounds").
      2026-12-16: the HUD retains the hidden wrapper
      for the same game and mask (race reopen keeps `ShowRace` 1); each movie update advances 0.033 s.
      The Flash player is loaded on each opening, as the game's FUN_0026ED40 → FUN_0028EE80 loads the movie each time.
      **Closed 2026-12-20**: every interim is resolved from the exe (the lists, panel, icons, questions, sounds and
      pause, and the opening on an announced event above). Verified by unit tests, the control-channel and native
      checks below and the cargo / dotnet tests and goldens; not compared with PCSX2, which needs pad input. Seen 2026-12-15 through the control channel (a new
      career with one car, the first San Diego race): Select shows `navsys_inrace` with San Diego, Vehicle: Zed,
      Cash: $22,000 and the legend's colours; triangle (`ExitNavsys`) and Select close it.
      2026-12-16 native check (960x720, first San Diego race): upright NAV SYSTEM title, city streets,
      player and rival arrows, ordered course and finish marker. Select closed and reopened the map,
      triangle returned to the race. 2026-12-17 native check at 960x720:
      Rites of Passage shows $1,100 and the race type. A disposable post-win San Diego career
      showed Bishop and Vanessa, restored Vanessa after confirmation and accepted the garage as a
      replacement. Atlanta was locked. Pending comparison with PCSX2.
- [x] GU-165 The front end's entry load (U-03, `App::front_end_load`, `front_end_args`, `pages.rs`; opened 2026-12-15,
      resolved 2026-12-20 from the exe and PCSX2; loading.md "Game states and the front end's entry", "Frame buffers").
      Nothing of a race survives behind the menus: the entry ends with FUN_001A3AA8(app, 0), which resets the traffic,
      pedestrians, props, object grid, road graph and music, so the port's rebuild gives the same. The loading thread
      never clears the frame, so `transition`'s black shapes wipe the last picture away in two alternating buffers;
      every movie after the boot ones has the same wipe first (54 passes, twice on PCSX2). Verified: unit test, the
      title's idle replay next to PCSX2 frames, and a control-channel walk (arcade cruise, Go to Menus): the wipe both
      ways, traffic and pedestrians back at the menus' own levels, the front-end music restarted (log; not listened
      to). Not compared live: the return from a race on PCSX2, which needs a pad. Port-only: the wait text once the
      wipe has covered the picture and the load still runs.
- [x] GU-164 The front-end city camera (U-03, `fecam.rs`, `App::update_fe_camera`; opened 2026-12-15, resolved
      2026-12-20 from the exe and PCSX2; frontend.md "Front-end city camera"). The lens is FOV 65, near 0.1, far 600 and
      the path clock steps 0.033 per 40 ms frame, both read at the title on PCSX2 (3.68 s a path). The options' screens
      ease to their own points (the game options to MenuCheats', the credits to MenuCtrlConfig's); FUN_00380DD0, which
      the port ran on every screen change, is network only. Quit Game's yes flies to the save select's points, no
      stays. Menus ignore cross, triangle, left and right during a path (+0x4A). FeView's Color is on the lists, the
      message box and the keyboard. Traffic, trains and props are heard from the menu's camera (FUN_002169A0). `Turbo
      Color` is never read, and the background swap is never visible. Verified: unit tests, and a control-channel walk
      through the title, save select, main menu, career, stats, options, game and HUD options, arcade and Quit Game
      (screens, the logged moves, the traffic's voices starting; not listened to). The points of the screens past the
      title come from the tunes and the code, not from a live read, which needs a pad. The network screens are M-04's.
- [x] GU-163 Movie subtitles (K-03, `subtitle.rs`, `subtitle_sprites`, `Font::load`; opened 2026-12-14, resolved
      2026-12-20 from the exe; movies.md "Movie subtitles"). Fresh subtitle objects per movie equal the game's: the movie
      state is entered once per movie, and the boot trio has no subtitle files. A start time with ':' (none in the 524
      files) is read as FUN_005A0070 reads it, its end repeating the start. `bigstencil`'s missing ninth page draws with
      the renderer's white default texture (FUN_00522618 / FUN_005226D0); its symbols U+2206, U+2297 and U+3007 cannot
      occur in subtitles, whose text is widened bytes. The 512 × 448 frame fills the 4:3 picture, as everything 2D does.
      Found on the way and ported: Tokyo's own tutorial movies (FUN_001A99C0, `movie::tokyo_tutorial`). Not compared
      with a running game (pad input); the comparison stays listed in pcsx2-parity.md.
- [x] GU-162 The Shield's bubble (G-10, `powerups::ShieldFx`, `mc3_render::Distort`; opened 2026-12-14; abilities.md
      "Shield's draw", "The Disruptor's overlay"). Resolved 2026-12-21 from the exe (static; unit tests
      `effect_list_order`, `shield_glow_and_bubble`): (1) the Disruptor's sphere takes its own copy after its quads:
      FUN_001C70E0 binds `__metalflake__` (vt+0x70, 0x1C7880), RGB only (FUN_0052EF40(1, 0)), preset 0xE, ZMSK 1, and
      FUN_0052AFB0 sprites the whole frame (UV 0..DAT_0070E510 × DAT_0070E514) over 0..256 (0x1C78F4), vt+0x74
      after; ported as the effect list (`Renderer::set_effects`, `DistortSite::Effect`, `effect_list`: a copy of the
      frame so far before each listed model, drawn after the pickups' model), the quads now drawn from it too, after the
      pickups' model as at 0x511EC0. (2) DAT_7000006C is render state 3 (blend set), not a depth test: FUN_002AD1D8
      maps 5 to ALPHA 0x80_000000A8 (overwrite). The sphere's writes (0x1C79D8..0x1C7AB0) are state 6 (depthfunc) 1,
      7 (depthwrite) 1, 8 0x80FFFFFF, 3 = 5; the material draw `distort` vt+0x28 FUN_003C39C0 → FUN_003C3A60(.., 0)
      sets state 8 to 0x80FFFFFF and replays `distort.shadert`'s stream (FUN_002B2118 → FUN_002B1F40: `blendset
      normal`, `depthfunc closerequal` = 2 by FUN_002AFFE0's list never / always / closerequal / closer, `alphafunc
      always`, `colorwrite rgba`) before the flush, so the sphere blends normally, tests GEQUAL (the Shield's test, as
      taken) and writes depth (ported; it was off). (3) The Shield's bubble takes its own copy at its own point
      (FUN_002F4550 in FUN_002F4788, from the holder draws FUN_002DBD90 at 0x511DC0 / 0x511E24 after the pickups):
      ported. Its draw states (0x2F4F2C..0x2F4FE8): blend 0, depthfunc 2, depthwrite 1, cull 0 (the depthwrite 0 at
      0x2F4C20 is the copy's), so depth is written (ported; Ice's cube likewise, 0x2F3188). The glow colour written to
      state 8 at 0x2F4EF8 is replaced by FUN_003C3A60's 0x80FFFFFF: the bubble draws with base colour 0x80FFFFFF
      (ported; it took the glow colour). The copy's alpha: the three copies write RGB only (FUN_002F4550 state 9 = 7;
      FUN_001C70E0 and FUN_002FD818 FBMSK(1, 0)) and the only alpha writer of `__metalflake__` is the car paint
      render's alpha-only `none` sprite (FUN_002CE830 step 2, alpha 0x80; called from FUN_002FD818 at 0x2FE13C, no branch
      around it), so the texel alpha is 0x80 and As = 1 (inference: the paint render has run and nothing else writes
      that VRAM). With a = 1 the two copy passes (same texture, STQ and colour) give the copy itself, so the fold
      1 − (1 − a)² is exact (bar the GS's 8-bit rounding). (4) The rings' bolts draw at the bubble's point: each
      holder has its own shot and rings layers in the effect list (shot bolts, cube or bubble, rings' bolts), the
      shared rand drawn in that order (shot, then rings). Bolt fog now follows the view. FUN_002F50B8 sets none, so the
      immediate-mode fog bit (FUN_0052EE00, DAT_00715CA4 bit 3) is the last setter's in the view draw: the particle
      library FUN_001D9558 (0x511C74) sets it on unconditionally (0x1D961C); after it these set it off when they run:
      the snow's draw (0x568E48), the explosions' FUN_001C2700 (on, then off), the sparks FUN_001D5B08 (only with live
      sparks, 0x1D5C78), the light trails' FUN_001D0EA0 per queued point, the sun (0x250038, after its colour tests),
      each drawn pickup's FUN_00553A20. BoltState selects the additive pipeline per view.
      The holder order (resolved 2026-12-21): 0x511D80..0x511DDC draws the session players by index, then
      0x511DE0..0x511E3C the list DAT_00618B68 from entry 0 up (0x470 bytes each, holder +0x24), and entry i is the race
      file's `Opponent` record i (FUN_003DCD98, race.md "Racer events"), the order the port adds its racers in. The port
      had split screen's player 2 after the AI racers; it now draws second. Ice's cube (FUN_002F2E80, `mc3_render::Distort` with
      `model_uv_pass`): the rig's lit colour (one direction, clamped at 1, ×2
      for modulate2x) is applied to the copy and `fx_icecube` passes in world space. Settled 2026-12-20:
      the owner update FUN_002C35F8 runs the holders (0x2C3734) before the damage object's FUN_002D4E40, so the glow reads
      the frame's last impact and +0x34 is zeroed after it (the port zeroed it per physics step, losing hits); +0x38 is the
      pair's first contact on the car's own side (0x2D2E18); AI cars' contacts fill both as the player's; Ice's view and
      occlusion tests are ported; the model draw's second argument is the shader parameter array, which `distort`
      (FUN_003C3A60 → FUN_002B2118) never reads; DAT_00619958 +9 is the game's pause flag (race.md). Closed
      2026-12-22 by a live check on PCSX2 (software renderer, San Diego capture the flag "Beach Map", midnight, 1 player;
      the pad word forced over PINE, race.md "Driving the game over PINE"; types written to holder +0x3C and fired
      with L3) against the port's own run of the race: the bubble (size, place, distortion decaying after the start),
      Ice's cube, seeking and locked bolts with the target's sparks, and a ring record written by hand (a deflection's bolt
      by the bubble; a plain hit's ring draws nothing near the car, as the world's-origin reading has it) look the same,
      by eye; the bolts are random per frame. Three faults found and fixed: (a) the Disruptor's third colour is (0,
      0.527, 0.237) (read at object +0x50), not (0.527, 0.237, 0); (b) FUN_0052F058 sets GS COLCLAMP (register 0x46),
      0 around the Disruptor's quads and nowhere else, so their sums wrap past 255 (`DynKind::AdditiveWrap`, unit test
      `unclamped_additive_wraps`); (c) the HUD's powerup element (hudPowerup, manager +0x60) was not ported (hud.md; unit
      test `powerup_icons_fade_and_slide`). In widescreen the overlay leaves bars at the sides on the PS2 too (checked
      with DAT_0061C318 = 14/9). The sparks of a deflection were not seen: they are placed at the world's origin.
- [x] GU-161 The Disruptor's overlay (G-10, `powerups::DisruptorOverlay`; opened 2026-12-14, resolved 2026-12-20 from
      the exe; abilities.md "The Disruptor's overlay"). The quads write no depth: the pickup draw just before them
      (FUN_00551970, and each item's FUN_00553D70) leaves FUN_0052EE80(0), and nothing between turns it on again. The
      angle +0x19C is the projection's vertical angle in degrees (FUN_005311F0), as taken. The frame is 512 wide, so no
      720 widening. The gate was misread: app state 3 is the Instant Replay, not the pause, so the overlay is drawn in
      the pause, still scrolling, and in the replay during on-board shots only (`Game::screen_effects`,
      `replay::Director::on_board`, with a test). The overlay's colours were not compared with a running game.
- [x] GU-160 Blast interims (F-17, `explosion.rs`, `Car::blast_forces` / `blast_hit`; opened 2026-12-14; damage.md
      "Blasts"). Closed 2026-12-22 against the running PS2 game (PCSX2 over PINE; San Diego CTF, the Jetta). (1) The
      force law: every blast runs in mode 1 (+0x8C = 1, 0x2BFB90, read live), where the port had mode 0: the gas pump
      throws the car at 11.0 m/s, 3.7 m up (port now 10.8 m/s, 3.6 m; it stayed on the ground before). (2) Pulse no
      longer throws its own car (FUN_002C4418 drops that pair's contacts, 0x2C4460; live: unmoved). (3) Roar's smoke
      offset read live: 0 dry and in the rain, the camera's (up.y, up.z, 0) after a flare drawn before it, ported
      (`explosion::stale_translation`; a second view's is inferred). (4) Roar's ring and smoke compared by eye at five
      times: alike. Tests `a_blast_pushes_the_face_away_along_its_normal`, `a_pulse_spares_its_own_car`,
      `roar_shockwave_ring_and_smoke`, `the_sphere_and_capsule_forces_take_the_spheres_meeting_circle`. Not compared
      live: the forces on props and traffic (the same code and mode). History: The blasts reach the racers' hulls (player and opponents), the props (`Props::blast`) and the
      traffic (`TrafficBodies::blast`) and the thrown loose parts (`PartBodies::blast`, 2026-12-14; a frozen record takes no
      force, as a frozen prop); the peds are no physics objects (damage.md "The peds and the loose parts"). The traffic (2026-12-14): as the props,
      taken before the step (after the bodies' pre-step, so an 18-wheeler's hitch step does not see the force); a
      traffic text bound's polygons take FUN_003A8380's normal and area word with the polygon's material byte; the blast pair runs the contact callback FUN_00227FC8 (2026-12-20: damage bits, parts, sounds, the
      chunks and bits past 10000 N·s; a cab × 0.45, a trailer × 0.25, FUN_0021E450). The props (2026-12-14): their forces and activation are taken before
      the step from the poses at its start (the game's pair handler runs in the collision step); a composite (type-16) archetype's children each meet the blast as their own shape (FUN_00478058 tests every child whose bounding sphere the blast's overlaps); a box's quads are rebuilt from the
      extent of its exported inline vertices (corner · size + centroid, FUN_0046DB00, so the extent is the size); a
      hull exported before its stored normals and area words (`normals` / `areas`, the props JSON before the next
      world export) takes FUN_003A8380's normal and area with no material byte; a frozen prop, traffic car,
      trailer or loose part takes the force in its next sleep test, which wakes it or clears it (FUN_0057C060 /
      FUN_00578BB0; ported 2026-12-20, it was ignored before); a prop activated by a blast plays its activation's
      effects with the striking velocity 0 (the blast has no active record, so no body). The force is the step's user force on the chassis, which the car sim integrates
      (`CarSim::integrate`), computed before the car update from the pose at the step's start (the game applies the
      contacts' forces in the pair handler FUN_004DDE20 during the collision step). The racers' blast callback is
      settled (2026-12-20, damage.md "The racers' callback"): damage by distance (it had used the raw push), the impact
      and explosion sounds, the scrape's rumble and the rider's handler are ported; no zone or spark follows from
      it, and the jolt is only for a player's car. The pools update once a physics step with its dt, as the game's
      frame (FUN_002BF8F0 / FUN_001C2CB0 at 0x1A38F4 / 0x1A3914, not while paused: App_UpdateWorld leaves at 0x1A387C);
      the objects run with the game step DAT_00618E20 (ported 2026-12-20, the real frame time before).
      The explosion draws (2026-12-20, damage.md "Explosion draws"): each pool object's fireball, flare and ring are
      drawn in that order, object by object, without fog (FUN_001C2D10 / FUN_001C2700); Roar's ring follows its car
      while Roar is active (FUN_00510500); flag 2's spark count follows the game step; the smoke spawns once per local
      view. The shared voice restarts as vt+0x10 FUN_0044B1B0 does; its bank is `Hud_MC3_LM` only in a network game
      (FUN_004B7218, M-04). The fireballs' 64 · 8 `rand()` draws are taken at the port's world load (the game's
      FUN_001C2B28 runs in its race load). The paused smoke (2026-12-21, damage.md "The smoke while paused",
      `SmokeDraws`): the draw runs every frame (0x1A2AF4, no pause test; only the front end skips it at 0x511CD8), so a
      draw with no tick since the last spawns the smoke at the unchanged clock; each spawn's angle draw now precedes
      the emitter's own draws on the shared seed (the loop at 0x1C0B70); verified by `roar_smoke_paused_draws` and the
      unchanged goldens. Left, in flag 8's smoke FUN_001C0698: FUN_0023F578 never writes the turn's translation words
      (sp+0x104..0x10C, × the radius 30u), taken as 0. Traced 2026-12-21 (damage.md "The smoke's stale translation"):
      nothing in FUN_001C0698 writes them, so they hold the entry stack at FUN_005116C0's sp − 0x14C..−0x144, whose last
      writer depends on the running game: an earlier flag-4 pool object's flare (FUN_001C1190), the rain and splashes,
      the particle library's emitter draws (GS helpers' register spills), callbacks, a live DAT_00714230 entry's point
      (FUN_00400330) or the glow lists' pointers (FUN_00252520: denormal, 0 to the FPU), and a second view the first's
      leftovers. Not static; it needs a read of the running game with Roar started (pad input). Pulse (G-10, 2026-12-14): the blast's u16 +0xA copy of the car instance's +0xA (FUN_002F5DF8) is the instance flags, whose bit 0 only marks what the level's reset removes (FUN_004E1448), so the blast meets its own car too (its centre 0.1 m below the car's origin lies inside the hull, where no face is lit; wrong, see (2)); the two `Fx::Tick` moves run where the port handles the holders' requests (FUN_002DAEC8 in the owners' update, 0x1A3900, after the blast pool's: the moves touch only the centre and the update only time and radius, so the order does not matter, and a new blast meets the next step at its first radius in both). 
- [x] GU-159 A user race's opponents (G-07, `userraces::to_race` / `RacerAi`, `Arcade::race_setup`; opened 2026-12-14;
      race.md "Racing a user race"). Closed 2026-12-20, its three interims traced: FUN_004CD108 gives the mediator the
      race index −1 for a user race itself (as ported); the personality bytes +0x5C / +0x5D / +0x61 never reach a
      user race's path (FUN_003FC768's one call is the racer path's, 0x4028E0), so nothing is missing; the height ray
      has list mask 1, the static list alone, now `World::segment_probe` (it could hit a car before). Not compared
      with the running PS2 game (no pad input through PINE). History: In a
      run (`--user-race scratch/file01_test:0 --opponents 3,0`, sd) the racer ahead-left of the start reaches its
      checkpoints, while the two right of the start do not reach checkpoint 0. Traced (2026-12-14): their chase plans
      one intersection (road 228 to road 228 gives intersection 98, ~430 m ahead; the racer on intersection 94 gives
      94 behind it). The port dropped such a route (`AiRoute::new`'s ended walk) and fell back to the road vertex
      under the player's car, where they parked; FUN_0040ED98 keeps a route of any length (FUN_00408410), and
      FUN_0040BA58 uses the window only with both roads found and the behaviour not done (+4), as now ported
      (`AiRoute::planned`, `PointChase::drive`). The window's first fill is traced (2026-12-14, opponent-ai.md
      "Chase replan"): FUN_004191B0(…, 1, 1) drops each first waypoint while the car is farther than
      max(r0 + 4, r1 + 4) from the first segment, and all of them when it never comes near one, so a one-intersection
      plan's window is empty, FUN_0040E1B8's update sets +4 and FUN_0040BA58 leaves the chase to FUN_0040BD20; ported
      (`AiRoute::chase_fill`, the cop's behaviour 5 now also reads +4). In the run (`mc3 sd --car vp_SRT4_04
      --user-race scratch/file01_test:0 --opponents 3,0`; without the positional scene the racers fell through the
      ground) all three racers now drive by FUN_0040BD20: the ahead-left one reaches checkpoints 0 and 1 and then
      follows edge goals west, away from checkpoint 2; the two right of the start stay near their grid spots, as
      FUN_00506718's plan from road 228 to road 228 has fewer than two intersections, so the goal is the midpoint of
      the edge under the car. Unseen on the PS2: whether the game's racers hold there too (the goal drive
      FUN_003FA988 at an edge midpoint) and a cop chase with an empty first window (no cop chase came up in a run of
      `sd_cruise_easy_cruise_race01`).
- [x] GU-158 Restart / Next Race reload scope (E-05 / G-07, `session_key`, `Loading::quiet`; opened 2026-12-14, resolved
      2026-12-20 from the exe; loading.md "Race load"). FUN_001A6798 unloads states 4..8 (garage, movie, race editor,
      front end), reloads states 0..3 only when the set-up changed what they hold, and shows the loading screen only
      then. So a Restart of the same race with the same car, and the Instant Replay, show none; a career cruise always does. Ported: the port still
      builds the race anew (about a second) but keeps the last picture up; another race, car, city, time, weather or
      player count, the garage and the race editor load behind the screen. Checked in a hidden run (Atlanta circuit):
      Restart 1 s without a screen, Next Race with one. Not compared with a running game.
- [x] GU-157 The race editor's host (G-07, `EditorLive`, `App::race_editor_frame` / `editor_select` /
      `editor_confirm`, `mc3 <city scene> --car <car> --race-editor`; opened 2026-12-14, resolved 2026-12-20 from the
      exe; race.md "The editor's menus" and "The host"). The showroom's first car at the world's origin, the camera's
      lens and its first pose (the origin), the sounds, the messages, the pause closing after a load, clear or random
      race, the boot's frame count as the random seed, the locked cities, the name keyboard's kept heading and cursor.
      The panel's layout is `raceeditor/editor.parfileio` (the constructor's values had been used, so the texts
      overlapped); select's help view FUN_00319140; the global map while the panel is hidden, with the checkpoints, the
      snapped point and the cursor, and the fast cursor with it; R2 / L2 step the songs. A press that closed the pause
      also placed a checkpoint; fixed. FUN_0033BF48's front-end entry is the port's front end. Checked in hidden runs:
      the car's ground in all four cities, and in San Diego the panel, the help, the map before and after a random
      race, a clear and the sounds' names. Not compared with PCSX2 (pad input); the songs were not listened to.
- [x] GU-156 The arcade's user races (type −1) and the road graph (G-07, `ArcadeLists::user_race`,
      `frontend::walk_user_races`; opened 2026-12-14, resolved 2026-12-20 from the exe). The front end holds a road
      graph (FUN_001BE628 and FUN_00322618 use DAT_0061B170 without a null test; only the graph's destructor
      FUN_00501620 clears it), so FUN_0031AB48's 40 m test applies in the arcade, measured on the city behind the menus:
      ported as `userraces::raceable_in_menus`, with a unit test (race.md). The start: FUN_0033E298 skips the named
      race's load for a user race and takes the record's time, weather, traffic, pedestrians and type, and FUN_0033E630
      keeps MenuCustom's choices over them; the port already did this (frontend.md "Arcade").
- [x] GU-155 A user race's checkpoints' `RespawnAllowed` (G-07, `userraces::to_race`; opened 2026-12-14, resolved
      2026-12-20 from the exe). Neither the construction loop in FUN_003D3A68 nor FUN_003161F0 writes checkpoint +0x131,
      but the heap does: FUN_003AFDF0 fills each new block with DAT_00618D38 = 0xCDCDCDCD while DAT_00618D3C is set, its
      one writer (App_Main, 0x1A0E0C) sets it at boot, and the allocator hook DAT_006D59CC is only ever pushed as 0 or
      restored. The same fill was read live in PCSX2 (locations.md). So the byte is 0xCD, which FUN_003F3DC8 tests
      against 0: respawning at the last checkpoint is allowed, as the port has it (asserted in `user_race_set_up`).
- [x] GU-154 The cruise offers' markers (G-04, `cruise::look` / `Mark` / `place_marks`, `App::cruise_markers`; opened
      2026-12-14; race.md "The offers' markers"). No interims: the 16 markers start hidden (FUN_003C9670's state 3),
      each shown offer's marker sits at its start beacon in look 7 / 10 / 12 / 13, the rest fade out, and the draw is
      the race markers' with the outer disc radius `BeaconGlowRadius`, no arrow (race type 1) and no fade-back of a
      hidden marker (player block +0x30 stays −1); the tournaments' start markers follow in look 11 (GU-150).
      2026-12-17 stationary race launch verified in native San Diego with a disposable profile and
      control-channel positioning. Gaslamp Quarter showed a flare, discs, four readable lines and
      the localized Circle prompt. The flash launched the selected $500 two-lap circuit. Map,
      labels and markers share offer filtering. PC line spacing expands to avoid glyph overlap
      (race.md "World labels"). 2026-12-18: redcp visible on Freeway Haul entry. 2026-12-20, closed: a career
      saved by the rival-chain test with the first tournaments open, driven through the control channel in San Diego:
      sideracecp (Unbeatable Street Racers, two starts) and tournamentcp (City Tournament) show with the inner disc
      colours of their `.mccp` files; flashing the rival Carlos cut the offers from 9 to 1 and the side quest's
      marker was gone. The fade itself is covered by the unit test; tokyoracecp was not seen, nor was anything
      compared with a running game.
- [x] GU-153 Rival car world labels (G-04, race.md "World labels", closed 2026-12-18).
      Native San Diego at 960x720 displayed the leader, name, race, type, prize and bound Circle
      prompt for Vanessa (PCH Sprint, $500) and moving Carlos (Freeway Haul, $700). Their labels
      disappeared on challenge. FUN_003E8900 checks open then put-aside records and loops indefinitely
      on a missing UID. PC omits that invalid label. PC line spacing is documented under GU-154.
- [x] GU-152 The race-over menu (G-04, `replay::menu_items`, `App::open_race_over_menu`, `Career::continue_hookman` /
      `continue_side_quest` / `continue_with_hookman` / `continue_with_side_quest`; opened 2026-12-14, closed
      2026-12-20; race.md "The race-over menu", frontend.md "Start and triangle"). The open points: the pause object's
      +0x21C has no value at construction (FUN_00338E58 clears its neighbours and skips it); state 7's enter writes it
      before every race-over menu, so it only matters for a replay's list after the reload, where the port keeps it
      clear. Start does nothing on the menu, its option screens or a question (FUN_003EA310, +0x21B), nor on the replay's
      list; on the plain pause list it resumes, and so does triangle (that was missing), and it opens the pause in race
      states 3..5 only (the port opened it in any). `RestartTournament` asks `PM_AreYouSure_Warn` only outside app
      state 7 before race state 6. PC only: an item without a matching offer is hidden (the game would spin).
      Checked in the game through the control channel with career saves: a tournament (Accept pages, options, restart
      question, replay and its list, Continue to the second race, Restart to the first), a side quest (Continue loads its
      next race), a San Diego rival (Continue, its reward movie, then the rival's race) and a lost race; the first career
      win by `tools/career_smoke.py`. Found on the way: a reward that is not a vehicle asked for the movie `reward_`
      and the rewards screen never ended; the movie's name is the `UnlockingId` (`Page::of`). Not compared with the
      running PS2 game.
- [x] GU-151 The tournaments' races (G-04, `Career::tournament_race` / `tournament_score` / `tournament_standings`,
      `App::tournament_activate` / `tournament_frame` / `open_tour_page`; opened 2026-12-14, resolved 2026-12-20 from
      the exe; progress.md "In its races"). The activation is the end of the race state's load (FUN_001A9C38 at
      0x1AA15C), so a replay or a quiet restart does not run it. The task itself sets the racer count to the names it
      defines, autocross's slots included, so the count never passes the list and no name is read past it. Autocross
      is ranked every unpaused frame before the update (FUN_003F26C8), and the tasks score before the live places are
      written (FUN_003F32C0), so the player scores by time. `Accept` counts only while the list is shown and at rest;
      the standings then replace the results in the same open screen (ported; it closed and reopened before). The font
      is `smallspace` and the pause object's +0x21C is `Game::won_menu`, as they were. PC: no
      `Controller_<n>_Disconnect` pause, since the keyboard always plays. Verified: unit tests (scoring, prize, series
      end) and a live run of SDAutoX's first race by checkpoint teleports (8 rows, player amber, both pages, the
      race-over menu). Not compared on PCSX2, which needs a pad.
- [x] GU-150 The tournaments in the cruise (G-04, `TaskMgr::activate_cruise` / `cruise_update` / `cruise_labels`,
      `worldlabel::tournament_label`; opened 2026-12-14; progress.md "Tournament task", "In the cruise"). Interims:
      the activation runs at the cruise's first update rather than at the game state's build (nothing reads the
      marker before), and only the cruise's load builds the narrator pool (the game's speech set-up builds it at
      every load, but only the cruise's announcement plays it); the marker (FUN_003C9670's look 11) is drawn since
      2026-12-14 (FUN_004A84D0 → FUN_003CB6E8 after the offers' 16, `TaskMgr::cruise_markers`, stepped by
      FUN_003CA058 in the update while FUN_003E97A0 is clear; the instance slots are the running tournament tasks
      counted at the cruise's load, `tournament_count`); the map record
      +0x78 (FUN_0028A570) and the announcement's map callback FUN_0027AAF0 wait on the career map (U-04); event
      0x21 is not posted (as for the race picks). Live check pending: a career cruise in San Diego with the
      `SDAutoX` tournament unlocked shows `TournamentAnnouncement` once with the narrator line, the label at the
      first autocross race's start, and a flash there starts the series (`Prepare_For_Tournament`).
      Settled 2026-12-20: the two timing differences have no visible or audible effect (above); the map record is
      ported (`nav_events`, GU-166's screen); event 0x21 plays nothing (audio.md); the callback FUN_0027AAF0 is the
      HUD's "Press Select" prompt, ported as `hud::MapPrompt` (hud.md "The indicator"). Seen in a hidden run of a
      San Diego career with the first tournaments open: each tournament announced once, the prompt in, held and
      out, the map's Tournament entries, the start label, and the flash → `Prepare_For_Tournament` → the
      Tournaments tutorial. Not compared with the running PS2 game (no pad input through PINE).
- [x] GU-149 The race end's resets (G-04, `Props::reset_all`, `Peds::reset`, `PropGlows::clear_collected`,
      `Windows::reset`, `Game::race_outro` / `finishing_camera`; opened 2026-12-14; race.md "The finishing grid").
      Ported: the props' reset FUN_003920C8 at the outro and the finishing camera; 2026-12-14: the peds' reset
      FUN_0045E7C8 (peds.md "The race-end reset": every pedestrian freed, the spawner restarted; the placed
      instances root +0x68 / +0x6C and root +0x7C are 0 / −1 in every pack, so FUN_0045EC18 re-places none and
      FUN_0045EB20 empties an empty list), FUN_0038D330's tables (the prop manager's four views' collection lists
      and counts, read by FUN_0038CE88 / FUN_0038CEF0) and the breakable windows (class 9's vt+0x50 is FUN_00388318,
      whose +0x2F = 0 the window draw reads).
      Closed 2026-12-20 (race.md "Which camera shows after the hand-over"): the racers' hand-over FUN_003DF6D8(race, 0)
      cuts to the cutscene manager's camera, and the players' update re-cuts in the same frame, to the finishing
      camera (every frame from state 9) or in state 10 to the cinematic camera's view 12; only while the career's
      rewards hold state 9 does the manager's camera stay the view (the world origin, FOV 65). Ported
      (`Game::outro_hand_over`, `manager_view`), with the outro and its resets only with a manager (0x3DF7C8). The racing
      camera triggers in that state are not ported (race.md). Verified live on the career's first race (tools/career_smoke.py's
      steps): results, the origin view behind Rewards, the orbit behind Race Over; at the race end 24 pedestrians → 0
      and three windows marked broken → whole. Not compared with the running PS2 game (no pad input through PINE).
- [x] GU-148 The career cruise's start from `CruiseStartData` (G-04, `cruise::crumb_step` / `start_from`, `App::cruise_crumb`;
      opened 2026-12-14; race.md "Cruise start"). Interims: the crumb's +0x40..+0x4C before the first frame is taken
      as nothing to test (the controller's constructor value is not traced; a zero vector gives the same no-op); the
      crumb is not kept while a replay plays (whether FUN_00511FC0 runs in app state 3 is not traced); the position
      is the car body's translation (the game's car instance matrix, vehicle +0x18 → +0x34, the model origin). Verified in native San Diego with tools/career_smoke.py. After Rites of Passage, the
      return uses the previous grounded sample, saved city and yaw. The 10 m threshold is a sampling
      distance, not a fixed offset. Replay and PS2 constructor behaviour remain unverified.
- [x] GU-147 Paint interims (G-02, `mc3::paint`; opened 2026-12-14; race.md "Paint"):
      Closed 2026-12-20: the one open value is traced and the port had it right; none of it was compared with the
      running PS2 game (no pad input through PINE).
      - The local players' team wishes (session player record +0x114 + i·0x2C +0x20, read by FUN_00519B78): offline
        nothing writes them, and the sessions' heap blocks hold the allocator's 0xCD fill, neither 1 nor 2, so no
        wish (race.md "Paint"), which with one player gives team 2 in both offline team modes, as ported.
      - The team mode: MenuCustomRaceType's Balanced (2, the default) and Cooperative (1) both reach the race
        (`--team-mode`, `battle.teams`), with the neutral option +0x34 (`--flag-option`).
      - The HUD colour's team override (FUN_00271E30) needs DAT_00619B00 = 1, which an arcade race has (MenuCustom's
        GO FUN_0034C870 → FUN_0033E850: 1 for every type but roam; corrected 2026-12-14, the earlier "app state 6,
        4" was the race editor's) and the network set-up too: ported (`hud_sprites`, the player's team from
        `paint::player_teams`), not in career (2).
      - Not ported: the three-team ranking (FUN_003DBD20 with session +0x24: team place +0x5C0 + 0x30·team from 1,
        +1 per team with a higher score +0x5C4); nothing the port draws reads it.
      - The drop counter's three texts (label, own team, other team) share the text box's pen (box +4 / +8, which
        FUN_002BC8A0 writes back after each text; flag 0x100 starts a new line): ported 2026-12-14 (lines 0, 1, 2,
        hud.md "Drop counter"). Event 0x15 (a local player's paint, FUN_003EC0A8) has no sound in the port, as for a checkpoint.
      - The AI racers have no paint code of their own beyond the wide pass test: the shipped races' routes are empty
        (`numWaypoints 0`), so the port's opponents have nothing to head for.
      - The FUN_003DE380 time-out (no message) is the port's `tick_time` without its finish events, as capture the
        flag's; the class update ends the race on the next frame.
- [x] GU-146 Capture the flag interims (G-02, `mc3::ctf`; opened 2026-12-14, closed 2026-12-20; race.md "Capture the flag, trial and
      bomb tag"):
      - Drawn since 2026-12-14: the flag and base columns (FUN_003E4918 → FUN_003CA320: the marker flares in
        `m_smoke1Color`, the discs of radius 6 / 9, the spinning `ctf_flag`, the `m_lightGlowColor` road reflection),
        bomb tag's carrier bar (FUN_003E4A90) and the world icons (FUN_003E4810, `icons::ctf_icon`). The column's
        `ctf_flag` draws `flag_icon.shadert`'s passes under the defaults' depth state since 2026-12-20 (GU-145). Resolved
        2026-12-20: the columns' reflections are drawn by the next view draw, as the game's queue does; the bar's
        FUN_0052ECB8(0, 0x80) is GS alpha 0x44, the normal blend the port draws it with. Not compared with PCSX2 (a
        column and the bar over a carrier), which needs a pad. The loading screen's frames, drawn before the race's
        class exists, stopped every race of types 10 / 11 / 15 with a panic (the column slots had no transforms): fixed.
      - The local map's bases and flags (FUN_00282A10 / FUN_00282828) and the HUD flag element (manager +0x64,
        FUN_002794A0 / FUN_00279738) are drawn since 2026-12-14 (`hud::CtfMap`, `hud::FlagHud`; hud.md "Flag
        element"), with their team colours (TeamRed / TeamBlue, `RedColor` / `BlueColor`).
      - Bomb tag (15, 3 shipped races): the set-up's damage +0x44 = 1 has no effect (resolved 2026-12-20): it is
        for bikes alone (FUN_002C31D8), and the byte is 1 from the constructor (0x2D29FC) with no other store; its
        rules run as capture the flag's without the steal, with message 5. (The respawn point FUN_003E2B60 and bomb
        tag's carrier damage mode 1 are ported, 2026-12-14: `Ctf::track` / `Ctf::bomb_mode`; FUN_0025F918 counts the
        wheels on the ground, wheel +0x171.)
      - (Resolved 2026-12-20.) The heavy flag (session +0x34, `RO_HeavyFlag_On`, on by FUN_0033EB28's default; its other
        reader is paint's neutral mode, 0x3EBE18): the carrier (holder +0x31 set, +0x38 clear) gets 0.0025 on aero
        +0x28, added to the drag by FUN_0030C028 (vehicle-physics.md "Aero"). Ported (`CarSim::extra_drag`), not
        watched in a race.
      - Flag modes 1 / 2 and the team branches are ported since 2026-12-14 (`Ctf::new`'s mode and teams, from
        MenuCustomRaceType or `--flag-mode` / `--team-mode`: FUN_003E18F8's pairing, the three flag slots and bases,
        FUN_003E1E00's own-flag rule, the team scores FUN_003DD030, the team limit, the steal's team carry time, the
        team splashes 25 / 26 with FUN_003E3EE8's texts, vt+0x8C's team result, vt+0xF0's team points, the base
        columns `redcp` / `bluecp`, the map's team colours and the drop counter's team score). Resolved
        2026-12-20: every entry of a shipped race has its `FlagReturn`, so what an entry without one holds at +0x0C /
        +0x30 never shows; the AI racers' teams follow the racer list's index as FUN_00401D70 does. The network paths are not
        ported (M-04). A basewar race with balanced teams was not compared with PCSX2, which needs a pad.
      - (Resolved 2026-12-20.) The AI racers play: race types 10 / 11, 15 and 20 have path classes of their own
        (0x631358, 0x631240, 0x6313D0; an earlier note here said no AI reads the flag, which was wrong). Traced and
        ported as `mc3::flag_ai`, opponent-ai.md "The flag, bomb and paint racers". Simulated in Atlanta: the racers
        pick the flag up, take it from each other and bring it to the base (Downtown, four returns in 300 s), and
        paint racers spread over the checkpoints. No shipped bomb tag race has AI racers, so that class is covered by
        unit tests alone. The way out's rays start
        inside the racer's own car, whose bound a ray from inside does not meet (vehicle-physics.md "What a wheel
        stands on"), so leaving it out is the same.
      - The FUN_003DE380 time-out of a capture-the-flag racer (vt+0x12C FUN_003DE548: racer +2 / +0, no message)
        is the port's `tick_time` without its finish events; the race ends on the next frame's class update, as the
        game's (FUN_003EAFA0 runs the class update, then FUN_003DE380).
- [x] GU-145 Tag race interims (G-02, `mc3::tag`; opened 2026-12-14; race.md "Tag"):
      Closed 2026-12-20: every open value is traced and ported; none of it was compared with the running PS2 game (no
      pad input through PINE).
      - (Resolved 2026-12-20.) The `ctf_flag` world icon draws `flag_icon.shadert`'s four passes (`icons::flag_scene`,
        `Pass::Flag`; race.md "World icons"): the sliding noise, the scanlines, the dark stripe and the frame's alpha.
        Watched on a flag column in Atlanta (the same model); the columns' own depth state is in too (GU-146).
      - (Resolved 2026-12-20.) The IT handicap (session +0x34, `RO_ITHandicap_On`; off by tag's set-up default): every
        racer but the it gets 0.0025 on aero +0x28, which FUN_0030C028 adds to the drag. The earlier "past the object"
        reading took the base aero; cars have the wrapper's 0x2C-byte one (vehicle-physics.md "Aero"). Ported
        (`CarSim::extra_drag`), not watched in a tag race.
      - Team sessions (+0x12C1 = session +0x24) are ported since 2026-12-14 (`Tag::with_teams`: FUN_003CF858's team
        scores through FUN_003DD0F0, FUN_003CE868's team limit test, FUN_003CFCF0's team branch, the drop counter's
        team score; the map's racer icons keep their colours, FUN_0027F208's team colours being for types 10, 11, 15
        and 20 only). As in the game the result names team 1 whenever its score reached
        the limit, so with no limit (0) team 1 always wins.
      - (Resolved 2026-12-20.) The AI racers have no tag behaviour of their own (no AI code reads race +0x12C4, holder
        +0x31 or +0x38; the ordinary path class 0x631470). The shipped races give them empty routes, so the route
        behaviour's window is empty and done, its direct goal FUN_0040CC98 gives none and FUN_003FB670 makes the goal
        the car itself at speed 0: they stay where they start. The port already did that (its log said otherwise).
      - (Resolved 2026-12-20.) The drop counter without a limit (vt+0x104 = 0) is `%d/%s` (0x643411) with the character
        0x221E: `0/∞` (`hud::points_text`; seen in an Atlanta tag race with `--point-limit 0`).
      - Online-only parts not ported: the network it pick (DAT_00619D5C vt+0xE4), scoring (vt+0x120), the racer
        count's absent slots, `GM_IT_%s` with the player's name, the `nTAG` record (vt+0x130 FUN_003CFCB8).
- [x] GU-144 Garage line interims (G-01, `App::garage_line`; opened 2026-12-14, closed 2026-12-20; race.md
      "Garage doors"):
      - Outside the career the session city's line (and the pause's Go to Garage) loads the garage (FUN_00353F38's
        request 0x12, `App::arcade_garage`) over the race's scene with the garage's current slot's car, and its exit
        (FUN_00332220 with DAT_0070E568 = 1, the arcade race's session mode) reloads the race's set-up (request 6) with
        that slot's car. DAT_0070E568 is
        `garage_return` (none: the front end's exit 0x16).
      - The roam race's city change clears the race name (resolved 2026-12-20). FUN_003E9FF0 then runs only
        FUN_003D59E0, so the new city has a type 0 race as its constructor made it: no racers, the car on point 0 of
        the city's `.reset`, the roads at the race cap, the garage lines live, and the pre-race and countdown lengths
        of the race before (the race state DAT_00619DB8 is one object for the whole program, FUN_003ECAD8 from
        App_Init, and no load resets +0x18 / +0x1C / +0x24). Ported as an empty `Args::race` (`empty_roam`,
        `Args::race_lengths`). Checked hidden: started in the three cities, and driven through San Diego's door to
        Atlanta on a profile edited to open it, where Restart now stays in Atlanta (it went back to the race before).
      - The car config's +0xDE (the other cities' lines, traced 2026-12-14): every garage slot has it (its writers are
        the purchases FUN_00333D28 / FUN_00334E80 and the reward FUN_0032EE98, setting 1; the reset FUN_004ADC38,
        clearing; the copy FUN_004ADD90, keeping), so the port's player config has it when taken from a slot
        (`Args::garage_slot`) and the PS2 export writes 1 in every slot. A showroom car's config (DAT_006E2778) is taken
        as clear: the purchases copy the new slot (flag set) back into the shown config and the sale (0x333FAC)
        clears it, but the port keeps no per-vehicle config and its showroom purchase is not wired (C-02). Its other
        readers are not ported: FUN_00334690 (the garage's random paint for a shown car without it, C-02),
        FUN_003475C8 / FUN_003790B0 (online, M-04) and FUN_001A6798's car compare (the port reloads everything,
        E-05).
      - (Resolved 2026-12-20.) DAT_0070E568's readers are the garage's exit FUN_00332220 and the two leavings of app
        state 5 (FUN_001A5A28, FUN_001A6798: DAT_00619B00 back from 5 to it unless DAT_006179B5). `garage_return`
        does both.
      - (Resolved 2026-12-20.) The garage outside the career with a showroom car. DAT_006179B5 is set with
        DAT_006F2CF0 (the race's car is a showroom one: FUN_0034C870), by a test drive (0x3358B4) and by the career's
        start without a car (FUN_003496C8); the front end's entries clear it. The garage's constructor FUN_00324DC8
        then shows the showroom config (DAT_006E2778) of the set-up car's own vehicle, garage slots or not, with
        DAT_006179B4 = 1 and DAT_006179B6 = 100, and FUN_003375C0 (0x3377A8) steers the movie to the showroom on that
        vehicle (DAT_006179B6 its row) and clears DAT_006179B5. With it clear and no slots it shows showroom record 69
        (0x6E6D8C) and sets all three the same way (not reachable: the main menu offers the garage only with cars,
        and a race's garage car needs a slot); else the current slot DAT_006E08FD. Back at the top level the current
        slot's car replaces a showroom one (FUN_00335140); with no slots the shown car stays and FUN_00332220 puts it
        in the race's set-up. Nothing in the garage (0x320000..0x33A000) tests the session mode, so cars, parts and
        test drives are sold outside the career too, on the profile's money and unlocks; the port refused that until
        now. Ported (`App::arcade_garage`, `restore_showroom`, `preview_vehicle`, `reload_garage`). Checked in hidden
        runs on disposable profiles from a San Diego cruise race in a Supra: with two slots the showroom opens on it,
        Back brings the slot's 350Z and the race goes on with that; with none a browsed Elise stays and drives out;
        a Scion tC bought for $16,000 left $4,010 in the save. A test drive went
        out, back to the showroom and on to the race.
      - Found with it: after `IO_ContinueNoSave` the port had no profile, so no car could be bought, in the career
        either. The game keeps its profile in memory (0x6E0398): now `Save::unsaved`, never written (`Game::saved`).
        Checked hidden: the career's first car bought without a save, no file made.
      - The `CruiseStartData` written for the new city is kept in the knowledge base (and saved) but the port's
        cruise does not start from it. Its reader (traced 2026-12-14) is the player controller's reset FUN_00513758:
        in the career with session race type 1 and knowledge base +0x30 not 5 and equal to the set-up's city
        (*DAT_00619B14), the car's reset point becomes (+0x20, +0x24, +0x28) with yaw +0x2C° (FUN_005611D8,
        +0x90 = yaw · 0.017453292), it is dropped onto the ground (FUN_002DCFD8) and reset (vt+0x0C). +0x30 is set
        to 5 by FUN_004C9808 and read back by the career load. Corrected 2026-12-14 (G-04): the player's crumb
        FUN_00514080 (FUN_004C7A38 at 0x514148) writes +0x30 = the session's city with +0x20..+0x2C, so the gate passes
        in the city the car last drove in; ported, race.md "Cruise start", GU-148. A city move leaves +0x30 at the old
        city, so the new city's cruise starts at its base race's `PlayerPosDir` unless a crumb is written there.
      - (Resolved 2026-12-20.) In the career cruise the `Changing_City` finish reports event 0, as a tournament's
        marker does (`garage_line`; unit test of the career side, not watched in a run). FUN_003E7EA8 sets the
        racer's +0x5D (race +0xF5) before state 6, whose FUN_003EE308 runs FUN_003DD8A8 (the score FUN_004CED58 / FUN_004CEE10 / FUN_004CF0D0 added to the knowledge
        base +0xAC0, once, race +0x0E) and FUN_003DDBB8(race, 0): with race +0x0D unset, FUN_004BFD60(root, 0) in root
        state 3 (the tasks' event FUN_004D3660, the percentages) and the save flag +0x20.
      - Career cruise now runs the garage lines without RaceProgress. Class 19 colliders follow the
        door animation. Checked in hidden native runs with a Scion tC through San Diego garage entry
        and exit, San Diego to Atlanta and Atlanta to Detroit. Not compared with PCSX2, which needs a pad.
- [x] GU-143 City walla interims (W-06, `walla.rs`, `stream_slot.rs`, `GameAudio::update_streams`; opened 2026-12-14,
      closed 2026-12-20; audio.md "City walla"):
      - The music and the walla share the manager's one stream slot, with its rules for who has the voice, the options'
        tests and the volume call. The queued stream follows without a gap.
      - "Busy" is the voice's started flag. +0x75 is the pause, +0x72 online only, and the list call on +0x78 / +0x7C
        only looks names up.
      - The constructor's draw comes before the race load's, and a kept city keeps its walla.
      - In the menus the walla follows the camera (it was taken as colour 0 at full volume).
      - Off the map: only San Diego's sea bed, where the game reads stray memory and the port colour 0.
      - Checked on PCSX2 by writing the Music option to 0: a playing song keeps the voice, after a reset the walla has
        it, and the menus' flight keeps it silent until 100 m from its end. The port starts it the same way, in the
        menus and the career cruise. Read from memory on PCSX2, not listened to; the radio stepped off with the pad was
        not tried (the same test FUN_00208090).
      - Found with it: option changes did not reach the mixer groups until the audio was built again.
- [x] GU-142 Prop effects interims (W-04, `propfx.rs`; opened 2026-12-14, closed 2026-12-20; traced in the executable,
      no point compared with PCSX2):
      - The striking body's velocity (FUN_00388FB0) is that of the pair's other object: the callback gets one contact
        list per pair, so the port's first pair past the threshold is the game's.
      - The packed origin is ported (`prop::packed_origin`: classes 9 / 10 / 11 / 23 / 24, y = u16((y + 200) · 100) ·
        0.01 − 200, FUN_00387A38), for the library's and the race's props.
      - The effects, animations and voices run with the game step DAT_00618E20 and not while paused: App_UpdateWorld
        leaves at 0x1A387C before FUN_00392190 and the blasts; the light trails' update runs there too (0x1A38A8),
        with the real frame time DAT_00618E54 (1e-4..1/25). The particles' frame time was the real one as well: fixed.
      - A prop without a body plays its slot-3 voice from the library's record (no class 1 / 2 effect prop on the disc
        has one).
      - Windows: the contact's +0x2C is the point on the prop (FUN_004A3168; the queried level object is side B); the
        hand-back runs inside the contact resolution FUN_004E9B50, before the integration, so the active pose never
        reaches the matrix; the view draw turns ATE on (0x511AE8); no race data names `a_prop_breakwin_02x`. The panes
        draw at 0x511BCC, after the scene loop and the tracks and before the glow; their glass burst belongs to the
        particle library's list.
      - Layer order (found with it): the birth-rule systems (FUN_00452460, 0x511C68: the wheels') and the particle
        library DAT_00614704 (FUN_001D9558, 0x511C74: the props' pool, window glass, traffic smoke / glass / chunks,
        Roar's smoke, every car's smoke, flames and water) draw after the frame glow, the fog and the glow lists, the
        explosions before the sparks. The port drew them before the glow: the layers now follow FUN_005116C0's calls.
        Within the library's list the port draws by kind, not car by car.
      - Light trails: the `led` target and `backbuffer` are FUN_002B9070 textures (dictionary vt+0x14 FUN_002B9CC8):
        TEX1 0x121 bilinear, CLAMP 0 repeat (the port clamped, which widened the first row's strip). The copy's whole-
        texel UV therefore averages four frame pixels (ported). Each point's quads and copy run in sequence, so its own
        quads decide; the strip is clipped at the orthographic camera's 0.01 / 1000 (ported); FUN_0039C9C0's depth is
        the view's −z; a replay shot change moves the same camera (FUN_00509AB0 cuts only when it is not the current
        one), so it does not reset the trails. The frame alpha the quads leave is not written: the glow has read it by
        then and the sun's test writes its own.
      - Prop animation: the classes 15 / 16 keep rows where the game keeps Euler angles (FUN_003978B8 / FUN_003977C0),
        equal up to rounding.
      - Prop states: offline the graph (FUN_005032A0 at 0x1BDD18) loads before any race's prop list (manager +8) exists,
        so the library's search stands. The graph's update FUN_00502CD0 (0x1A3978) comes after the animations: ported,
        the port was one frame early. A signal event (kind 22) puts the controller's knocked light props back
        (FUN_00507D58 → FUN_00388318): ported (`Props::reset_where`). The garage doors' +0xDE and the career cruise's
        doors were ported with GU-144.
      - Found with it: after any prop reset the lights of a knocked prop stayed where it had fallen
        (`PropGlows::to_rest`), and a lit race prop's lights never followed its body.
- [x] GU-141 Bike interims (V-09; opened 2026-12-14, closed 2026-12-20; no point compared with PCSX2):
      - Settled 2026-12-20: the balance's lateral acceleration (FUN_0057BF70(0)) reads the force +0x90 with the gravity
        in it (FUN_004DADB8 integrates, clears and adds the gravity again before the car's forces), as does the cars'
        wheelie assist (0x2D7090): `CarSim::force_so_far`.
      - Settled 2026-12-20: the reverse push (FUN_004DC380) also calls the instance's vt+0x3C with F · dt, which is the
        empty 0x4DF180 in every phInst class's table, so the force alone is all of it.
      - The balance's filter takes DAT_0061C31C = 2 (the driving step mode, 0.1); the garage's mode 1 (0.05) never runs
        a bike update in the port.
      - The crash ragdoll (2026-12-14, `ragdoll.rs`): the body is a Rapier dynamic body (mass 100, centre at the holder,
        rotations locked against Rapier's contacts) with the twelve capsules as density-0 colliders re-placed each frame;
        a wheel on it pushes it at the point (FUN_0057A778) and turns it through its angular momentum (FUN_00579870's
        path with +0x1A0 clear). Settled 2026-12-20: the body keeps its own velocity, changed by the gravity and the
        damping (FUN_004DB818, `linearC` 1) alone, since the held root's contact entry FUN_0057E2B0 applies no impulse
        and the push FUN_0057E6F0 moves the position only: on the ground it slides on, 1 m/s² slower a second, and
        its fall ends at 8.9 m/s, so it does not sink through (`Ragdoll::pre_step`; Rapier's contacts push it out
        without friction, so a car it hits feels none either). The upright step and the capsules' move run once a
        frame after the bike update. The start's sound
        (rider +0x178 vt+0x28 with FUN_00204878(DAT_006B50C0 + 0x14)) is `common.txt` entry 5 `kAudSfx_BikeRiderEject`
        = `no_sfx`, so the throw is silent in the game too. The articulated step FUN_004449B8 /
        FUN_0057D930 and the joint classes are not ported: only the contact handler's ragdoll branch frees the root,
        and FUN_002C5308 never calls the handler during a crash (V-09); not compared with PCSX2.
      - The fork bone (M+0x2DA4) stays at rest: its wheel-part update FUN_00263F20 has no caller found (V-09, 2026-12-14:
        only 0x625448 in vtable 0x625438 holds it, and no indirect call through vt+0x10 reaches the parts at car +0x34
        / +0xF8..+0x11C), so on the static evidence the game's rests too; not compared with PCSX2.
      - Settled 2026-12-20: a clip frame is 40 ms of game time in every mode (one race update, two garage updates,
        round(1 / warp) in slow motion), so the port counts time (`rider::CLIP_RATE`) and plays at the game's speed at
        any frame rate, between clip frames interpolated (PC only).
      - The request pose's scratch buffers (FUN_00459070: not cleared, the stack's old values) start at 0; only
        eldiablo_r's 102-channel impact_legflail leaves channels unwritten.
      - Settled 2026-12-20: the rider's contact impulse (FUN_002E9D98's sum, FUN_004A3B30) is the Rapier pair's total
        impulse on the bike, taken once per physics step after the solve: the engine decision V-01, as GU-51 settled
        for the damage response of the same callback (FUN_002C5308).
      - Settled 2026-12-20: the Zone handling's end. The chain FUN_002E2290 / FUN_002E2300 / FUN_002E01F8 / FUN_002E3C08
        blends every tune from the pack and the carcfg again. Of what it writes, only FUN_002E1AE8's fields and the
        hydraulics' differ from the load, and the port puts those back: W94, the arcade tune, both wheel tunes (with
        the carcfg's sizes, grip and the air suspension's × 0.66 SteeringLimit) and the centre of mass with its drop
        and new loads (`hydraulics_reapply`). One blend a frame with the ability's blend of that frame, as the game's.
      - Settled 2026-12-20: the ground frame's lift is 0.0025 for a car in the garage (`neon::ground_lift`).
      - The draw: the opponents' cars and riders take their own car's rig (FUN_002FB3B0 per car, 2026-12-20) and the replay
        its × 0.333 LOD distance; the player's rider hides with the car body (POV, the replay's
        hidden-car shots), and FUN_0039E8E0's sphere test (+0x64, radius 1.5) is the renderer's culling.
- [x] GU-140 Stuck watch interims (V-08; opened 2026-12-14; settled 2026-12-20 from the executable, damage.md "Stuck
      watch"; unit tests, not compared with the running game):
      - The start: the level's state byte is 1 / 5 only for active objects (0 static, 2 inactive, 6 free), and the pair
        handler activates a struck object before the callback; "not dynamic" in the port is the same test.
      - The drop's sphere test: the per-bound tests (vt+0x70) are traced. Boxes, capsules and convex solids are the
        exact contact; a polygon bound (the city, open or concave props and traffic bounds) takes the polygon nearest
        the centre and pushes out of its front even from behind (FUN_0048B9C8 / FUN_002390A8): ported in
        `World::sphere_contact_with`, so the cameras' push-out has it too. The −0.1 start depth has no effect.
      - The 18-wheelers: a physical cab and trailer have archetypes of the default type 1, so the 0x1000 probe passes
        them; ported (`TrafficBodies::handles_typed`).
      - Kept: the rotation for a z row exactly along world up (the game's matrix is degenerate), and one step per frame
        on the frame's game time (the game: one per update).
- [x] GU-139 Collision interims (V-07; opened 2026-12-14, closed 2026-12-20):
      - (Resolved 2026-12-20.) The wheel probes meet every list (mask 15), so a woken prop, a physical traffic car or
        another racer holds a wheel, moves its contact velocity and takes the tyre force back (vehicle-physics.md "What
        a wheel stands on", `wheel_probe`, `Ground`, `WheelPush`). Watched in a 150 s Atlanta flag race: 191 wheel steps
        on 50 / 100 kg props and 1.2 to 1.4 t cars. A push that wakes a resting prop was not seen in play (unit test).
        Traced since: a probe that starts inside a body looks past it, as ported (the box's exit face fails
        FUN_00472A60's test, a capsule gives nothing by FUN_0047BFA8, FUN_0023BF40 meets a polygon from its front
        only). The wiped-out riders' bodies (type 0x2000) are met too, now ported, with the contact velocity held to
        ±20 an axis (FUN_0057E1D8). A static 18-wheeler's trailer does give its cab's velocity: it is part of the
        cab's composite until FUN_00218380 adds its own level object.
      - (Resolved 2026-12-20: the same.) Agro's push is set before the game's solve and after the port's. The pair's
        own contacts are given no impulse either way (`ImpactAffectsPlayer` 0), and what the game sets before a solve
        is integrated with that solve's impulses in the next step, as Rapier does with what is set between two steps.
        The solver does not read the forces (FUN_0057C060's one caller is the sleep test).
      - (Resolved 2026-12-20: as the game.) Agro's push and the Zone drain run only for the player car: FUN_002C4720
        returns for an AI-owned car (owner +0x5E) after the normal flattening, and the abilities need a single local
        player.
      - (Resolved 2026-12-20.) Roar's push takes the sphere query's order: the 50 m grid cells row by row, in each the
        active objects before the inactive ones (FUN_004E6A40, FUN_004E6608). Ported (`roar_cell`). Of two cars of one
        kind in one cell the game takes the last to enter first; the port keeps the racers' and the slots' order,
        which only swaps which of two random draws each gets.
      - (Resolved 2026-12-20.) A push on a frozen or asleep traffic car wakes it when its force would move it (the
        sleep test FUN_004F27F0 counts force · dt through FUN_0057C060), else it is cleared (FUN_00578BB0). The port
        dropped them all. In three simulated Atlanta races 6 of 28 pushes met such a car.
      - (Resolved 2026-12-20.) The hitch reads the last contacts as force (60 J, FUN_0057BF70) against the velocity
        before them. Ported for the normal impulses; the friction's stay in the velocity, as Rapier leaves them.
      - (Resolved 2026-12-20: the same.) The position fix's push moves the trailer before the step, the game's in the
        integration (FUN_00579870), so both collide at the moved pose.
      - (Resolved 2026-12-20.) An 18-wheeler's wheel rays skip its car object alone (+0x30), no longer its trailer.
      - (Resolved 2026-12-20.) The trailer's own contact callback FUN_0021E450 only scales a blast's contacts by 0.25
        (type-11 pairs): ported in `TrafficBodies::blast`. Nothing else is in it, so the trailer's contacts feed none of
        the car's callback paths, as in the port.

- [x] GU-138 Hydraulics map (V-05, controls.md 4.4.1). Each local pad switches independently and returns to
      the current profile bindings. Tested all four slots and concurrent toggles. PC keyboard and mouse retain
      their supplied bindings (WHEEL_* unbound, toggle raises and settles the car).
- [x] GU-137 Global reverb interims (A-08; opened 2026-12-14):
      - The SPU2 runs its reverb at half rate behind a down-sampling filter on the input and an up-sampling one on
        the output; the port holds the input across each output frame and the output between half-rate samples, with
        no filter. Take PCSX2's filters (`ReverbDownsample` / `ReverbUpsample`) as the hardware reference.
      - The effect's input and return are taken at the dry mix's level (core 0 → core 1 through AVOL 0x7FFF, MVOL
        0x3FFF and the user volumes not modelled per core); compare a tunnel's tail with PCSX2.
      - SCREAM steals a busy voice by priority (+0x1A) and age when its range is full (0xC9E8); the port does not:
        a tone with no free voice plays as a core-1 voice (wet only with its tone bit). Each mixer voice holds its
        SPU2 voice until it ends, as SCREAM frees it at the envelope's end.
      Settled 2026-12-20 (audio.md "Global reverb"): the 39-tap filters on both sides of the effect as PCSX2 runs
      them (`reverb::FIR`); the levels are unity from the registers AUDVAG 0x1170 writes (both cores' MVOL 0x3FFF =
      full, AVOL 0x7FFF), which is what the port had; the stealing of 0xC9E8 with the tones' priorities
      (`Mixer::allocate`, `.mc3bank` 7). Verified by tests; a tunnel's tail was not listened to against PCSX2.
- [x] GU-136 Career speech (A-07, closed 2026-12-16). FUN_001B9B34 and FUN_001BA780 read the active
      slot's change word and signed rating. The upgrade event clears the word once on the running configuration
      and its matching save slot. Offline tests cover the bit threshold, one-shot delivery and duplicate slots.
      FUN_001A4DC8 at 0x1A4F54 and 0x1A4F94 reads race +0x99 + i * 0xA4, i.e. racer +1, the arrested byte
      already settled by GU-60 (cleared at 0x3D9E10, no offline setter). It suppresses losses after the win test.
- [x] GU-135 2D layer interims (R-24; opened 2026-12-14, closed 2026-12-20; tex.md "Sampling state of loaded `.tex` files"):
      - The HUD sprites' and fonts' filter and wrap are the game's. Bilinear sprites and Flash shapes are sampled half a GS
        pixel before the pixel's centre, as FUN_0052AFB0's whole coordinates and the GS's sample point give.
      - The bilinear filter's 1/16 weights and the line rule (one GS pixel thick; `gs_line`) are taken from PCSX2's
        software renderer source, the agreed reference for hardware-only values. The two end pixels' diamond rule of a
        line is not kept.
      - World labels: the colour is always the ingame `pausemenulist.ui`'s. The depth is the GS's, so a label hides
        within about 16 near planes of the camera (race.md "World labels").
      Verified: unit tests (line coverage, label depth); in the port, the HUD, pause menu, main menu, PS2 look, and two
      cruise labels with their underline in San Diego, hidden with the car on the marker. No picture was compared with
      PCSX2's output.
- [x] GU-134 Traffic loose-part interims (R-20; opened 2026-12-14, closed 2026-12-20; traffic.md "Loose parts"):
      - Lit by the car's rig +0x1A0 (`Layer::Rig`, the GS base colour as its tint, an object rig per car), and the rig is
        refreshed for a car of which only a thrown part shows (0x22B778).
      - A part at rest wakes at any contact or blast: the plain phInst's vt+0x60 FUN_004DF310 always returns the object
        (`PartBodies::activate`; the note that it never wakes was wrong).
      - The level's 50 m grid lists a record given out again where it last lay, so the port turns its colliders off
        there (`cells`); one given out while it flies keeps its body's pose.
      - The sleep test is the props' (GU-78, closed); TypeFlags 1 and IncludeFlags −1, as the props' groups.
      - Friction 1 / elasticity 0.1: `mtl default` is the manager's slot 0, which `default.physicst` does not
        change (city.md "Surfaces"; also fixed in `Surfaces::load`).
      - Instances for every slot of 51 + 206 cars (the data's largest counts).
      Checked: five new tests, and a race with a temporary strike trigger (attached and thrown parts shaded, a part at
      rest moved by the player's car). Not compared with the running PS2 game. The traffic cars' own material is GU-168.
- [x] GU-133 Wheel-bone interims (R-19; opened 2026-12-14, closed 2026-12-20): the wheel bones are ported as car-definition.md "Wheel
      bones" traces them (`mc3::wheel_pose`, `Car::instance_transforms_with`), with these interims:
      - (Resolved 2026-12-20, traced.) Render +0xA0 is the body's matrix, copied by FUN_002DA1C0 (0x2DA210..0x2DA290)
        after the physics steps and right before each car's FUN_002FC880 (0x2DA294), so the axle frame × its inverse is
        the wheel in car space, as the engine builds it. The engine's interpolated chassis is the PC's own.
      - (Resolved 2026-12-20, checked in a Gallardo's export.) The right-hand tyre, rim and spinner are turned by π
        about y, not mirrored; the caliper is mirrored, as FUN_00304278 negates its row 0 (0x305994). The caliper's
        row 0 is 2 · tyre width, rows 1 and 2 min(rim inches, cap) · 0.0254. Cars need exporting again.
      - (Resolved 2026-12-20.) The tyre's rest scale in the export is the engine's (2 · width, diameter, diameter) on all 79
        cars (test `exported_tyres_have_the_carcfgs_scale`). The test found the export taking +Z for the front: the 38
        vehicles with different front and rear settings had their tyre, rim and caliper sizes swapped since 2026-11-30.
        The front is −Z (the headlight tags). Cars need exporting again.
      - (Resolved 2026-12-20.) The spinner inserts are exported in the rim's four looks and picked with it (GU-112).
      - (Resolved 2026-12-20, traced.) The +0x16B kick: the race set-ups (FUN_0050B920 at 0x50BA30, FUN_00416250 at
        0x416388, FUN_0050B708 at 0x50B80C) apply the whole configuration again once the render object exists, so every
        car's first update kicks its spinners (`Car::spinner_kick`).
      - (Resolved 2026-12-20, traced.) The other bone writers pose once per frame after the exhaust effect, as
        FUN_002FC880 does. The stored worlds are in world space and a frame old when the exhaust outlets (0x2ED938), the
        engine smoke (0x2F04A4) and the trunk spring's velocity sample (0x2FA6A0) read them; the engine had put last
        frame's bones on this frame's car matrix and now keeps the old matrix (`Car::bone_pose`).
      - (Resolved 2026-12-20, seen on a Gallardo and a Corvette Z06, not against PCSX2.) The garage's aero flag flips
        every 5 s (`car_bones::GarageAero`) and its lights flag keeps the pop-ups down. The showroom's
        drive-out (lights on, aero up) is ported (GU-167).
      - (Resolved 2026-12-20, traced.) FUN_002F94C8's capture of the trunk and hood locals (render +0x250 / +0x220,
        0x2FA1B4..0x2FA2E8) runs when a configuration was applied (car +0x1814), before that update poses any bone. In a
        race that is the first update, in the garage the car has no damage to swing the trunk, so it holds the rest
        locals the engine keeps.
- [x] GU-132 Particle interims (R-18; opened 2026-12-13): the nitro's exhaust calls, the effect's reset, the
      R* logo's scatter and the contact sparks are ported as particles.md "Car exhaust effect" / "Sparks" / "Contact
      sparks" trace them, with these interims:
      - (Resolved 2026-12-20, particles.md "Fresh memory" and "Particle library".) The allocator fills with 0xCD, which
        settles render +0x9C (always set), the engine-smoke bone before the first reset (the second) and the wake ring's
        unwritten slots; one car's reset clears every car's backfire and engine smoke; the frame flag's 0x1000 bit is the
        ability press, ×3 in Zone; FUN_0055F3D8 is the tune loader (tune.md). With it, a press that fires a power-up, or comes
        outside free driving, no longer toggles the ability (0x50E5C0..0x50E63C). Unit tested, not watched live.
      - (Resolved 2026-12-20.) The emitters' stepping order: every shipped vehicle particle has `Rate` 0, so the update
        draws nothing and its place in the step does not show. A `rainParticle` (life 0.699996, no variance) never
        has an age of exactly 1 at a 1/60 or 1/30 s step. The R* logo's vt+0x24 (0x5C32C0) is its own matrix +0x30, and it
        does not move before it activates. The scrape tests use the contacts' averaged normal (sound, damage, sparks).
      - (Closed 2026-12-20.) A contact pair's first object is traced and ported (particles.md "Contact record",
        `World::other_is_first`): bound type, then active before inactive, then the broad phase's sweep. The prop export
        marks composites (`composite`; older exports lack it and take the prop's own shape type). The last notes are the
        game's own behaviour: the traffic sparks' range test uses the step's camera (DAT_70000640), the tyre smoke the
        body's pose and point velocity (vt+0x40: linvel + ω × (p − com)). Verified by unit tests and the traced code,
        not watched live.
- [x] GU-131 Drop-shadow interims (R-17; opened 2026-12-13, resolved 2026-12-21): the traffic cars' drop shadow is ported
      as shadows.md "Traffic drop shadow" traces it (`traffic::ShadowProbe`, `drop_shadow_matrix`,
      `CityTraffic::drop_shadows`), and the player's and opponents' as "Car drop shadow" does:
      - (Resolved 2026-12-21: the car update writes `shadowR..A` by index (FUN_002F7B20 from 0x2FCE64..0x2FCEE8) as black
        with alpha 1 − the ground probe's hit fraction, × 0.75 outside the garage, and poses the quad's bone from the ground
        frame (0x2FCD14..0x2FCDD8). Two PCSX2 saves agree: mem 42 alpha 108 in the garage, 82 / 80 / 83 on the road.
        Ported as `mc3::drop_shadow`; the quad is told apart by its `drop_shadow` template, as 7 cars name its mesh
        otherwise. Tests `Drop_shadow_quad_is_kept_apart_from_the_body` and `drop_shadow`'s own; seen in the garage and
        street renders.)
      - (Resolved 2026-12-20: the traffic probe's query is FUN_004E76D0 with no object left out, every type, and list
        mask 1, the static list alone: the city mesh and the static props, never cars, traffic or knockable props
        (shadows.md). Ported as `World::segment_probe`, unit tested.)
      - (Resolved 2026-12-20: the traffic shadows draw in their own pass 0x10 step before every traffic and train body,
        `Renderer::set_pass_0x10`. Checked by rendering one street with the shadow setting on and off.)
- [x] GU-130 Sense-of-speed interims (R-16; opened 2026-12-13, resolved 2026-12-20): all read from the executable
      (glow.md "Sense of speed"); not compared with a running PS2 game.
      - The depth remap is exact: the two sprite lists FUN_001DDC70 builds (0x69FC00 / 0x6A3C00) and FUN_001DF3D0's
        8-pixel shifted copy were run through the GS page layout (Z16S, the format of the packet's ZBUF, against CT32):
        each of a page's 64 x 64 pixels is written once, from its own depth, so +0x30 = CLUT[Z16 >> 8] per pixel.
      - FUN_001C9C78 is ported: the traffic cars (at most 8, within 40 m, above 10 mph) and trains (at most 4) moving
        with the player write their weight over the source's alpha, without a depth test (`sos::Mover`,
        `senseofspeed::MoverLists`); checked live in the career cruise (a traffic car listed at alpha 67..88).
      - The front end's branch is ported (`SenseOfSpeed::front_end`, `FeCamera::blur_weight`): the camera paths between
        the menu screens are blurred; seen live from the start screen to the Career screen.
      - App state 3 is the Instant Replay, not the pause: the effect is drawn in the pause with the factor +0x44
        (0.66), and in the replay during on-board shots only (`Game::screen_effects`).
      - PC only, no PS2 counterpart: at other sizes than 512 x 448 the source reads the mean of the scene pixels a PS2
        pixel covers and the depth at its centre; with MSAA the depth's sample 0 and the resolved frame (the cloak's
        with a cloaked car) are read. Since GU-181 the depth is the frame's Depth16Unorm, and the shader takes Z = 65534 −
        the stored value (`zbuf::stored_z`).
- [x] GU-129 Rain interims (R-16; opened 2026-12-13, resolved 2026-12-20; weather.md "Rain" / "Snow"). Closed by static
      trace, unit tests and renders of one and two views; not compared with a running PS2 game:
      - The world probe (DAT_00619EEC +0x18 vt+0x60 with 0, −1, −1, 1) meets the static list only: the city mesh and
        the static props. The port also hit traffic and knockable props.
      - The polygon: a hit sets the splash frame, but emission also needs the bound hit to have polygons (vt+0x54: 1 for
        types 2, 3, 9, 10, 0 for spheres, capsules and type 13; a composite asks the part hit). `World::surface_probe`.
      - The target car's ground frame on a miss: FUN_002F7F80 copies the car's whole matrix (+0xA0) to +0xE0 before it
        probes, and a miss changes only y, so the car's own z row is right (this note had it wrong).
      - One object per view (FUN_00511258, view +0x84 / +0x88): ported, each drawn in its own view
        (`Renderer::set_layer_view`).
      - Fog: the splashes are fogged (FUN_001D9558, the glow lists before them, turns fog on at 0x1D961C and restores
        every other state) and the layer already was. The falling rain and snow are not (FUN_0052EE00(0) at 0x568E48),
        but the port fogged them: fixed (`DynKind::BlendUnfogged`).
      - The quad path's clip: FUN_00530200 sends MSCAL 2 (matrices) and MSCAL 0 (program 18's batch, then program 20),
        whose clipper (0xA1, 0x24F) cuts each triangle to the frustum, as the engine does. The sphere test FUN_00531710
        is against the same planes, so it drops only what is off screen.
      - Fly mode is the port's own and has no collision world: nothing is emitted there.
      - Detroit's flakes are as small as the trace gives them (half-size 0.031 m, program 21; vu1.md's guard band).
- [x] GU-179 Point-sprite sizes of the glow passes (opened 2026-12-21, from GU-128): the port draws the soft glow
      (pass 1) as a camera-facing quad of ± the size in world units and the fixed flare (pass 3, `fx_glowstar`) at a
      quarter of that, while the code sends both through the same batcher (FUN_0052D098, VU1 program 21, w = +0x344 ×
      `softGlowScale` / +0x340 × `starScale`, 0x252904..0x2529DC / 0x253830..0x25389C) and vu1.md reads the program's
      half-size as 0.25 × w. Evidence: against the PS2's own frame (rival_icons state, the freeway lamp 52 m away, whose
      queued entry was read live: star 3.15, soft 2.10, alphas 0.82), the halo fits the soft glow at ± the size
      (half-size about 26 px) and the flare at a quarter (radial means within a few levels from 0 to 20 px, e.g. r 4
      (98, 85, 83) against (98, 84, 89)). Not traced: what makes pass 1 four times larger than pass 3 on screen
      (its packet's rotation / tile words at mem 112, its UV quad, or another scale); the cone (pass 4) and the far
      sprites (pass 5) keep ± the size, unchecked.
      Traced 2026-12-21 (delegated): the passes send identical sprite data. Passes 1 and 3 copy xyz from +0x334..
      (y + +0x360 / +0x35C) and store w = +0x344 × softGlowScale (0x2529DC) / +0x340 × starScale (0x253910) with no
      other factor; both write rotation 0 and tile 0 at mem 112 (`sb zero`, 0x252A64 / 0x252A70, 0x253998 /
      0x2539A4); both call FUN_0052D098(1, ..), which uploads tile 1's UV quad DAT_0061C450[1] = 0x6F5AE0 =
      (0.05, 0.05, 0.95, 0.95) and runs MSCAL 2 then 0x0C; FUN_0052CA90 before every pass reloads program 21 and
      re-uploads the corner table only when the camera changes (the −0.25 constant at 0x52C9E8). So by the code every
      point-sprite pass (1, 3, 4 and 5) has half-size 0.25 × w. Tried in the port the same day: all four at 0.25 × w
      with the inset UVs leaves the lamp halo far too small (r 4 (51, 42, 40) against the PS2's (98, 84, 89); nearly
      the sky by r 8) and fails atlanta_midnight_fly, so it was not kept. The contradiction stands: either the PS2's
      wide halo is another draw (the frame-buffer glow, GU-128, is the likeliest; the soft sprite would then be
      ± 0.53 m) and the port's soft glow is too large while its frame glow is too weak, or the program-21 reading is
      off by 4 for some passes. Next: compare the PS2 frame with its frame-buffer glow phases (glow.md "Pass
      chain"), e.g. the alpha the lamp writes and the blurred layers, against the port's `fbglow` around the lamp.
      Checked the same day (delegated, from the software-renderer GS dump and EE memory): the frame-buffer glow cannot
      make the halo. Its tune (glow object 0x1224610, block +0xE0): `m_minLevels` 0.212 (threshold 54), `m_useFbAlpha`
      1, `m_horizAlpha` 0.135, 19 taps over ±9 texels of the 128 × 128 buffer (±36 px across on screen), gain about
      1.09 per pass; the frame alpha around the lamp is 0..10, so the lamp contributes nothing, and even with its alpha
      forced to 0x80 a simulation of the chain adds only 12..17 levels at 4 px with a slow fall-off (2..3 at 24 px),
      against the PS2 halo's 71 / 11 at 4 / 16 px. The blurred layers themselves were overwritten by later uploads.
      The port's `fbglow` follows the same chain. So the halo is the soft point sprite after all, and the 0.25 × w
      reading of program 21 is the likelier thing that is off for pass 1 (or for all passes, with the flare's
      measured quarter then needing another cause).
      Settled the same day from the save state's VU1 and EE memory: the corner table's px, py are the camera's
      unscaled projection (camera +0x10 / +0x24, the pair cache at 0x6F5AD0 holds (2.0606, 2.7475), 1 / tan 20° for the
      40° view), while the matrix program 21 transforms the centre with (mem 4..7) is a quarter of it (rows 0.515 /
      0.687) and the viewport (mem 8 = 1024, −896) four times the screen: a ×4 guard band. So every program-21 sprite
      has half-size 1.0 × w (vu1.md corrected), and the soft glow at ± its size is right. The port's other users of
      the 0.25 reading were corrected with it: the particle fog (GU-27), the snow sprites (Detroit) and the explosion
      fireballs. What remains open here is pass 3 alone: at its traced size (± w) the flare makes the lamp about 1.6×
      too bright (r 4 (147, 126, 136) against (98, 84, 89)), so it stays drawn at a quarter (glow.rs) until the cause is
      found; its texture (GS-resident, identical), its colour inputs (read live) and the sprite size are all ruled out.
      Pass 4 and 5 use ± w; the tile UV inset (0.05..0.95 for FUN_0052D098(1, ..)) is not applied, unchecked.
      Goldens: tokyo_water, atlanta_drive_4s and detroit_garage_street changed, all in the particle fog (the haze
      sprites four times wider), re-stored; in the matched San Diego view the larger haze brings the sky from
      (34, 30, 21) to (38, 33, 24) against the PS2's (37, 32, 23) and the far street from (36, 31, 27) to (42, 37, 32)
      against (41, 35, 31).
      The flare is drawn on the PS2, only weaker: with pass 3 left out the port's lamp centre reads (165, 160, 157)
      against the PS2's (191, 187, 210) (at a quarter size (221, 208, 219); at r 2..20 all three agree within a few
      levels). Pass 3 differs from pass 1 only in its texture bind (FUN_0052C508 with the `fx_glowstar` object +0x13C;
      FUN_005268F8 at 0x2536F8 is a DMA flush when the packet buffer is full), so the next places to look are that
      texture object's TEX0 / TEX1 words (TFX, TCC, mip or LOD settings) and the condition's live `starScale` /
      `starMultiply`. Read from the save the same day: the texture objects' TEX0 (object +0x40) agree in every mode bit:
      `fx_hlight_glow` 0x2003A025_DD309D05 (TBP 0x1D05, 128 × 128) and `fx_glowstar` 0x2003AA25_99305D55 (TBP 0x1D55,
      64 × 64) are both PSMT8, TCC 1, TFX 0 (modulate), CLUT CSM1 loaded (CLD 1), so the bind is ruled out too. San
      Diego's conditions differ only in their alphas (midnight clear star 1.0 × (1, 1, 1, 0.53), foggy (…, 0.63)),
      which the live read already matched. The blend is the same too: FUN_0052ECB8(2, 0x80) at 0x252610 writes ALPHA
      0x48 (Cs · As + Cd) for every sprite pass, which the port's `icon` pipeline (`fs_additive`, SrcAlpha / One)
      matches, and the port clamps texture × vertex colour to 1 before blending (`fogged`), as the GS modulate clamps
      at 255. No difference between pass 1 and pass 3 is left in the static path; a live GS read of the flare's draw
      (its RGBAQ and the sprite's XYZ2 corners) would settle it.
      Resolved 2026-12-21, without a live read. The flare's 0.25 is not the guard band: program 21's ×4 guard band
      (camera +0x194 / +0x198, FUN_0052E1C0) cancels the corner table's 0.25 for every pass alike (FUN_0052CA90 keys
      the table on the bound camera +0x10 / +0x24, unchanged between passes 1 and 3 of FUN_00252520), so pass 3 is
      ± w = +0x340 × `starScale` as traced. The brightness gap has a traced cause: program 21 halves the RGB
      (`vudis.py dis … 21`: 0x51 `loi 0.5`, 0x52 `muli.xyz vf28, vf28`, 0x6F `ftoi0`, alpha untouched), which glow.md's
      2026-12-21 "not halved" reading (the EE side only, 0x2529E0 / 0x25391C / 0x253C78 / 0x251C80) missed; the
      port's `gs_sprite` therefore drew passes 1, 3, 4 and 5 at twice the GS colour, and the quarter-size flare
      offset half of that excess. Also traced and ported: the sprite UVs. FUN_0052D098(1, ..) / FUN_0052CD60(1, ..)
      upload tile set 1 = (0.05, 0.05, 0.95, 0.95) (0x6F5AE0, FUN_0052C8E0), every glow pass writes tile and rotation
      0 (far sprites too, FUN_00251AA8 bytes +0x1AC0 / +0x1AC1), and 0x4B..0x77 put (u0, v0) at corner A, (u1, v0) at
      B, (u0, v1) at −B, (u1, v1) at −A; with px, py > 0 and the viewport's y scale −896, A is the bottom left on
      screen, so the texture's v0 row is at the bottom. `glow::gs_sprite` now halves the RGB (as `env_glow` and
      `particlefog::sprite_color`), `glow::glowstar` draws ± w, and `glow::quad` takes the inset, flipped UVs (unit
      test `point_sprites_take_program_21s_halved_rgb_and_full_size`). Verified against the PS2's own draw buffer
      (software-renderer GS dump of rival_icons, lamp head at (241, 101); the port's parked-racer shot at 640 × 480
      scaled to 512 × 448, squares of half-size r about each image's peak), PS2 / port: r 0 (225, 218, 240) / (219,
      215, 238); r 2 (174, 167, 186) / (181, 173, 190); r 4 (136, 124, 135) / (139, 127, 137); r 6 (108, 95, 102) /
      (111, 98, 104); r 12 (71, 58, 60) / (75, 62, 63); r 20 (50, 40, 39) / (55, 45, 44) (the previous build: r 0
      (249, 239, 250), r 2 (184, 171, 177)). Goldens: all 8 within tolerance, not re-stored; against the same build
      without the change every glow scene moved and only in the glow sprites (pixels changed / off by more than 24 in
      any channel): atlanta_midnight_fly 228k / 1,762, atlanta_dawn_fly 226k / 645, tokyo_water 42k / 29,
      atlanta_drive_4s 105k / 349, detroit_garage_street 397k / 1,614, sd_garage_street 53k / 12, tokyo_garage_street
      249k / 1,780, tokyo_dusk_rainy_fly unchanged. The cone's flipped texture (`fx_glowcone` is brighter in its lower
      rows) is not separately visible in a PS2 frame yet (`coneMultiply` alpha 0.04 at San Diego midnight).
- [x] GU-128 Frame-buffer glow interims (R-15; opened 2026-12-13): the chain FUN_001CD4E8 is drawn as glow.md "Pass
      chain" traces it (`mc3_render::fbglow`, fbglow.wgsl; one view only), with these choices, closed 2026-12-20 with the last two traced (the changed images not compared with the PS2 game):
      - Closed 2026-12-21: every choice below is resolved: the glow against the PS2's own buffers, the GS rounding, the
        sun's state, and the frame alpha of every draw before the glow (riders, trains, pedestrians, debris and the
        `opaque` parts included; the particles draw after it). The entry keeps the working notes, dead ends included.
      - A PCSX2 comparison (tried 2026-12-21 with GU-94's night state `rival_icons.p2s`, sd_midnight_clear): PCSX2's
        game picture is x 10..1057, y 62..656 of its 1066 × 705 window (the PS2 frame stretched to 16:9), so the port
        is rendered at 640 × 480 and stretched to match. Teleporting the player each frame leaves the chase camera
        pitched and offset, and PCSX2's trails a moving car, so no matched frame yet; whole-frame region means are not
        comparable until the views match (a camera placement command, or a PCSX2 state with the car at rest).
        Matched the same day: in that state the player coasts to rest at (−679.88, 0.02, −252.95), heading −77.7
        (atan2 of the z row), by 4.7 s, and by 9.8 s every racer is over 430 m ahead (no icons). One `tp` there and 120
        frames for the camera give PCSX2's view (lamp, hotel, bridge in place; only traffic and a smoke column differ).
        Region means (PCSX2 picture vs the port at 640 × 480 stretched to 1048 × 594, glow on / off): sky top
        (33, 29, 26) vs (26, 23, 21) / same; sky beside the lamp (57, 46, 45) vs (42, 39, 43) / same; the lamp head
        (115, 100, 103) vs (84, 84, 103) / same; hotel facade (37, 36, 32) vs (25, 25, 22) / same; road ahead
        (54, 51, 53) vs (48, 45, 46) / (46, 44, 47); near road (25, 18, 18) vs (25, 21, 22) / (26, 22, 23). So the
        port's glow adds at most 2 levels in this view, and PCSX2 is 1.3..1.5× brighter in the mid-tones but equal in
        the dark near road. Not yet attributed: the PS2's glow would not lift the hotel either if its walls write
        alpha 0 (phase 8, above) and the lamp glows are drawn after 0x511C18; other candidates are the city's
        light (vertex colour tables at night) and the sky hat. Next: PCSX2's frame alpha / a GS dump of this frame,
        or the colour of one known city vertex in both. Ruled out the same day: the colour filter (no
        `sd_midnight_clear.mccolorfilter`; the constructor's alpha 0 draws nothing), the colour table's HSV scaling
        (applied at export, `CityColourTable.Apply`, Value 0.949 / Saturation 0.79 / Hue 1.0 from the parfileio) and
        PCSX2's own post-processing (portable PCSX2.ini: ShadeBoost false, TVShader 0; FXAA and CAS sharpening on,
        which move edges, not region means). The port's `ps2_look` (512 × 448) path reads a little darker still (sky
        top (24, 18, 17), hotel (21, 21, 18), lamp (77, 77, 95)), so the output path is not the cause either.
        The sky away from every light (picture rows 30..50, x 160..960 in 40-pixel bins) is flat in both: PCSX2
        (27..31, 25..28, 23..26), the port (19..25, 18..23, 17..22), about 1.3× and the same across the row, so it is
        the sky hat's own level, not the glow (which falls off from the lights). This conflicts with the 2026-12-20
        correction of the sky's vertex colour to 110 / 255 (city.md "Sky hat", from a title-screen capture where PCSX2
        read darker than the port). Corrected reading: the main view's hat draws with blend set 5 (Cs, ABE on; the
        0x40 alpha only reaches the frame alpha, `SKY_ALPHA`), so the sky pixel is texel × 110 / 255 × the base scale
        alone, and PCSX2's level needs about 0.57 (1.3 × 0.43): neither 110 / 255 nor 110 / 128 (0.86). Not changed on
        one capture: next, the hat's texel under this view (its UVs) and the title capture's variant, to see which
        capture the trace fits, and whether a later full-frame step lifts the sky (frame alpha 0x40 into the glow's
        step 2 halves it, below the 54 threshold, so not the glow).
        A HUD check in the same frames points to a global factor: the timer's gold digits (the HUD colour, the same
        hue in both) read median (168, 118, 6) in PCSX2 and (132, 93, 5) in the port, 1.27×, the sky's ratio; the white
        `POS` label saturates in both. The font (`spaceout-bold`, white texels up to 253) is drawn MODULATE with the
        box's colour bytes (`text_color`), so the GS gives texel × colour >> 7 (about twice the colour for a white
        texel). Next: the Jetta's `HudColor` bytes (decal.pck root +0x84 entry) to see which side's 2D path is off;
        if it is the port's, the same factor may run through every layer (the display path), not the sky or glow.
        Read the same day: vp_jetta_03.carcfg `HudColor 11` = decal.pck root +0x84 (`calipercolors`) entry 11
        `hud_orange` (255, 179, 0, 255). Neither draws the digits' core at that colour: PCSX2 peaks at (172, 121, 9),
        about 0.65 of it, the port at (133, 94, 5), 0.52. The port's 0.52 is its text alpha: `element_color` halves
        the alpha to 0x80 / 255 and `text_color` halves that again to 0x40 / 0x80 = 0.5, so the digits blend at half
        over the dark ground (255 × 0.5 + ~10). So the HUD's 1.27× is a text-alpha question (whether the box colour's
        alpha is halved once or twice on the PS2, a HUD item, not GU-128) and not proof of a global display gain; the
        sky's 1.3× stands on its own.
        Contrast-stretched, PCSX2's sky in that frame is smooth grey-green with the clouds almost gone, the port's
        a purple-tinted cloud texture: PCSX2's is lifted and flattened, as by a mix toward a grey. San Diego midnight's
        fog (`fog_color` (0.162, 0.138, 0.130) = (41, 35, 33), `fog_clamp` 0.52, end 767.8 m) at its clamp would give
        (32, 28, 26) from the port's (22, 20, 19), near PCSX2's (29, 27, 24), and the near road (fog ≈ 0) would stay
        equal, as measured; the hotel facade lifts likewise. But the sky renderer's begin FUN_0025BDD8 sets fog +0x68 =
        0 and the dome is ~100 m away (fog 0.13 if it were on), so the trace does not give this: a lead, not a fix.
        Next: whether anything after the scene (or the sky's VU program with fog off) mixes toward the fog colour,
        e.g. the GS FOGCOL with FGE left on from the city draw. The begin FUN_0025BDD8 (0x25BDD8..0x25BEBC) calls
        FUN_002A4DE0(0, 0), then sets the state-replay slots 0x70000068 = 0 (dirty bit 0x4 of 0x7000010C) and
        0x7000007C = 0 (bit 0x80), and 0x70000064 = DAT_00615D04 (0 if negative, bit 0x2); city.md reads slot 0x68 as
        the fog. Still to show: that slot 0x68 is the same switch as the VU fog bit (draw-state word bit 0x8,
        FUN_0052EE00) the city programs test; if it is not, the sky keeps whatever fog bit the last draw left.
        Answered: they are separate, and the fog lead is ruled out. Slot 0x70000068 is the GS PRMODE FGE the state
        replay writes (city.md: FUN_00256268 sets it to 1 for every city pass); FUN_0052EE00 sets bit 0x8 of
        DAT_00715CA4 (0x52EE1C / 0x52EE38), the flag word program 20 reads for its per-vertex fog value (vu1.md). With
        FGE 0 the GS does not fog the hat whatever w holds, so PCSX2's grey sky is not the fog. Left: the hat's texel
        and its texture filtering (PCSX2's flat look could be a coarser mip level; the mean would not change), and
        what lifts it. The hat (sd_midnight_clear.glb node 8208, pass `sky`) has five materials: four 256 × 128 cloud
        textures (pck mat0@dcd38, mat1@dcdf0, mat2@e53a0, mat3@ed9a0; means (59, 50, 46), (60, 51, 45), (52, 44, 38),
        (51, 42, 37), std 18..21 in R) and a flat 16 × 16 grey mat4@f5fa0 (35, 34, 32). The port's sky (22, 20, 19) is
        the clouds × 110 / 255 as traced; PCSX2's flat (29, 27, 24) fits neither cloud scale (× 110 / 128 would be
        about (47, 40, 36)) but does fit the flat grey × 110 / 128 = (30, 29, 28), and its flatness fits a solid
        texture. Next: which of the hat's submeshes covers the top of this view on the PS2 (draw order / UVs / the
        first-mesh-only rule) against the port, and whether the 110 / 255 holds for that layer.
        Ruled out at once: the five share one 214-vertex buffer and split its triangles: the clouds are four azimuth
        quarters (40 triangles each, elevation 2..42°, centres −123°, −33°, 57°, 132°) and the grey is the cap (18
        triangles, 51..75°), outside this view. So PCSX2 shows the clouds there too, at about 0.53..0.57 × their mean
        and with their detail gone (std near 0 where the texture's is 10..21), as a far coarser mip level or a
        blurred sample would give; the port shows them at 0.43 (110 / 255) with full detail. Next: the hat's mip
        levels / LOD (TEX1 L, K, MXL) and the texture's CLUT on the PS2 against the export. The texture objects carry
        their own mip chains (city.md: +0x18 level-1 upload word, +0x20 its TEX0, each level a separate upload) and the
        batch state sets TEX1 / MIPTBP1 per texture (vu1.md); the export keeps level 0 only. If the hat's TEX1 picks a
        coarse level (K / L), the PS2 samples a small, pre-built level, which would remove the detail and could also
        move the mean (the levels are separate images): read the hat's levels (mat0@dcd38..) and their TEX1.
        Ruled out: in sd_midnight_clear.pck the material at 0xDCD38 (tag 0x7A1EF8) holds its texture object at
        0xDCD50 (tag 0x7A2320): upload word 0xC7, index 0x80 / total 0x84 (× 256 bytes: level 0 and its CLUT only),
        level-1 id 0, so the hat has no mip chain to fall to. PCSX2's flat, lifted sky is still unexplained; left to
        try: a GS dump of this frame (PCSX2's GS debugger) to read the hat's draw directly. Blocked like pad input:
        PCSX2 2.8.2 has no command-line GS dump (`-help`: no such switch), only the hotkey / menu, which needs window
        input this setup cannot send (the computer-use grant cannot name the portable PCSX2; PINE has no such call).
        Another route tried 2026-12-21: the save state's own GS.bin (zstd; Windows' tar extracts it: a 509-byte header
        and the 4 MB local memory) should hold the frame. Under the hardware renderer it does not: the display buffer
        (FBP 0) is all zero and the draw buffer (FBP 64, from 0x80000) one flat (22, 20, 21), the frame staying on the
        GPU. A state saved under PCSX2's software renderer would carry the real buffers (and so the PS2's own pixel
        values, free of PCSX2's output path); switching the renderer is a change to the user's PCSX2 settings, so it
        waits for the user.
        Done without touching the user's install: PCSX2's `-datapath` pointed at a scratch folder (its `PCSX2`
        subfolder holding a copy of the inis with `Renderer = 13`, software, and the BIOS), the rival_icons state loaded,
        5 s run, a state saved over PINE. Its GS.bin is a 425-byte header and the 4 MB local memory (offset found by the
        image's smoothness and the tail light's channel order); the 512 × 448 PSMCT32 draw buffer at FBP 64 decodes
        cleanly with `Gs.AddressCt32`'s tables, the 16-bit display buffer (FBP 0) too. Region means, 4:3 frame scaled to
        the capture (PCSX2 hardware window / PS2 draw buffer / port): sky top (33, 29, 26) / (27, 23, 20) / (26, 23, 21);
        hotel (37, 36, 32) / (28, 28, 25) / (25, 25, 22); road ahead (54, 51, 53) / (40, 38, 39) / (48, 45, 46); road
        near (25, 18, 18) / (17, 13, 13) / (25, 21, 22); boot lid (50, 44, 43) / (45, 41, 40) / (35, 32, 32); rear
        panel (47, 21, 21) / (39, 16, 16) / (29, 15, 15). So the mid-tone "lift" was PCSX2's hardware output, not the
        game: the PS2's own sky and hotel match the port within 1..3 levels, and the sky question is closed. Left,
        against the PS2's frame: the car body is about 1.3× the port's, and the road ahead / near are darker on the
        PS2 (0.83× / 0.65×). The frames are 5 s apart in game time and the camera differs a little, so the next step
        is a port shot timed to this state and region checks on fixed surfaces (road texture, kerb).
        The saved state's player is at the same rest pose ((−679.88, 0.02, −252.95), −77.7°, from its eeMemory.bin), so
        the parked-racer port shot is the matching set-up. Against the PS2 buffer in the 512 × 448 frame: sky (23, 21,
        19) both, exact; hotel (29, 28, 25) vs (25, 25, 22). The car and the near road do not line up: the PS2's chase
        camera sits closer and lower (the car fills more of the frame, the parked car straight ahead) than the port's
        after `tp`, so those regions compare different surfaces. A fair car / road check needs the PS2's camera pose
        (readable from the state) and a control command to set the port's camera, not yet written.
        Checked: the PS2's eye in that state is (−685.88, 1.68, −251.62) (78 copies in EE memory, 6.15 m behind the car,
        1.66 m up) and the port's (control `state` `player.eye`) (−685.84, 1.68, −251.65), within 4 cm. So the eye
        matches and the framing difference is the aim or the projection: the car spans the same width in both 512 ×
        448 frames (about 190 pixels) but the PS2's runs from the roof at y ≈ 215 to the bumper at ≈ 400 and the
        port's from ≈ 250 to ≈ 420 (the horizon about level in both). Next: the PS2's look-at / view matrix and its
        projection (vertical scale) from the state against the port's.
        The port's view there (control `state` `look` / `fovy`, unprojected from the last view-projection): direction
        (0.977, 0.0016, −0.213), level (0.09°), vertical field of view 40.0°. In the PS2 state an orthonormal matrix
        with the same eye sits at EE 0x19F314 (rows x (0.216, 0, 0.976), y (0.255, 0.965, −0.057), z (−0.942, 0.262,
        0.209): looking along −z, 15.2° down), but it is not shown to be the render view: the far rail / horizon sits
        at about the same row in both frames, which a 15° difference in pitch would move by well over 100 pixels.
        Still to find: the PS2's actual view and projection (the matrix the city draw uploads to VU1).
        Correction (2026-12-21): the framing does match. Cross-correlating row-brightness gradients between the PS2
        draw buffer and the port's parked-racer shot (scaled to 512 × 448) gives a shift of 0 rows for the far bridge
        and buildings, the car (roof to bumper) and the lamp post; the "car lower in the port" reading was by eye and
        wrong, so the view needs no change and the 0x19F314 matrix is not used. Region means at that alignment, PS2 /
        port (ratio of sums): car body box (48, 26, 25) / (53, 28, 27) 0.92; boot (34, 13, 12) / (28, 15, 15) 1.03;
        lower body (28, 9, 9) / (40, 15, 15) 0.65; road left (43, 41, 39) / (47, 45, 45) 0.89; road right 0.89; sky
        (23, 20, 19) / (23, 21, 19) 0.99; buildings (29, 29, 26) / (25, 25, 23) 1.16. So the earlier "PS2 car 1.3×"
        came from misaligned regions; against the PS2's own frame the scene agrees within about ±15 % with no single
        global factor. The largest gap left is the car's lower body (port brighter: its lower panels and the shadowed
        sill), a car-shading detail for GU-126 / GU-127 rather than this glow entry.
        The glow itself, against the PS2 frame: the street lamp head at (241, 101) of the 512 × 448 frame; means in
        squares of half-size r, PS2 / port (glow on): r 2 (174, 167, 186) / (129, 133, 161); r 6 (108, 95, 102) /
        (84, 84, 103); r 12 (71, 58, 60) / (55, 53, 63); r 20 (50, 40, 39) / (42, 38, 42); r 30 (40, 32, 30) / (36, 31,
        32). So the PS2's halo is brighter and warmer (red above blue out to r 20, where the port's stays blue-white)
        and wider, while the sky beyond (r 30 → background) meets. This is the open part of this entry: the halo's
        colour and spread (the lamp's own sprite / flare colour, or the glow's tint and blur), to trace next against
        glow.md "Pass chain" and the lamp's light-flare definition.
        The same buffer's alpha (byte 3 of the PSMCT32 draw buffer, the glow's source weight with useFbAlpha) as saved,
        i.e. after the frame's passes: around the lamp head r 2 / 6 / 12 / 20 / 30 average 7.3 / 4.9 / 16.8 / 21.7 /
        24.1; sky 0.8, hotel 8.2, road 48.2, car 7.8. So by the time of the save the lamp head carries almost no alpha
        (the glow chain's later phases may have rewritten it, glow.md); it does not by itself show the halo's source.
        The lamp halo's own sprite (glow.md "soft glow", FUN_00259FA0 → FUN_00252300 → FUN_00252520 pass 1, texture
        `fx_hlight_glow`): the port follows the colour steps (`propglow::record`, `glow::queue`); in
        sd_midnight_clear_props.pck nearly every street-light type has `glow_color` (1, 1, 1, 1), the tune's
        `softGlowMultiply` is white, and the warm colours are the flare colours (s_prop_light_01x (1, 0.86, 0.44), 03x
        (1, 0.62, 0.18); 02x is blue (0.58, 0.62, 1.0)). So the halo's warmth points at the flare / star passes or the
        `fx_hlight_glow` texture, not the soft glow's colour. Its size is GU-48's interim (`glow::soft` draws ± size where
        vu1.md's program 21 reads a half-size of 0.25 × w), which would make the PS2's sprite smaller, against the wider
        PS2 halo here; the w scale of FUN_0052D098 is unresolved. Next: which prop type this lamp is, and the flare pass.
        The lamp is prop #6874 `s_prop_stltfwy_dbl_01x` (a double freeway light; the ray through pixel (241, 101) passes
        0.27 m from its light 1 at (−636.41, 11.82, −264.15), 52 m out; nothing else within 6 m). Light 1: colour (0.84,
        0.70, 1.0), glow_color white, cone_color (1, 0.8, 1), flare_color (0.64, 0.70, 1.0), glow / cone / flare all
        drawn, flare_size 2.1, flare_offset 0.1. Its flare (glow.md pass 3, `fx_glowstar`, colour 0 = flare_color ×
        `starMultiply` × intensity) is blue-white, and the port draws it that way (`propglow::record`, `glow::glowstar`).
        So neither the soft glow nor the flare tints this halo warm; left: the textures' own colours (`fx_hlight_glow`,
        `fx_glowstar`) and the cone (cone_color (1, 0.8, 1)), and the frame-buffer glow's spread around it.
        Checked: `fx_hlight_glow` (128², mean (12, 12, 16), centre (121, 121, 126)), `fx_glowstar` (64², centre (225,
        234, 245)) and `fx_glowcone` (64², alpha-weighted (79, 83, 88)) are all neutral to blue, and the port samples
        their RGB (additive dynamic layers, scene.wgsl `shade`). The cone (FUN_00252520 pass 4, colour 2 = cone_color ×
        `coneMultiply`) adds little: sd_midnight_clear.glowcondition has `coneMultiply` alpha 0.04, and cone_color has
        red equal to blue. So no prop-glow input is warm; the PS2's warm, wider halo has to come from elsewhere: the
        frame-buffer glow over the lamp's surroundings (the light's own `color` (0.84, 0.70, 1.0) is not warm either)
        or something drawn near the lamp in the PS2 frame but not the port's. Next: compare the PS2 buffer and the
        port around the lamp in a wider window for a warm source (a sign, the sodium-coloured smoke column).
        Found (2026-12-21): the orange column beside the lamps in the PS2 frame (x 300..318) is the race's next
        checkpoint (checkpoint 0 at (−381.5, 0, −288.5), 305 m away, on the pixel the view puts it at), drawn in
        `activecp`; the port drew every race checkpoint in `cp` (faint purple) because the per-frame look pick
        FUN_003CA188 was not ported. Ported now (race.md "Marker draw", `markers::pick_look`); the column then reads
        (78, 64, 56) in the port against (99, 75, 55). The left lamp head's halo is unchanged by it (r 6 (84, 84,
        103) against the PS2's (108, 95, 102)), so that gap stays open here.
        The lamp halo traced further (2026-12-21): per-pass toggles in the port (a local build) give, at 4 px from the
        head, soft glow (24, 23, 27), the fixed flare `fx_glowstar` (19, 22, 43), cone 0, the rest ~10. The PS2's
        halo excess over the sky (71, 61, 69) fits 2.15 × the port's soft glow with almost no flare (and a warm
        remainder in red, about +9). The 2 × is traced: the point-sprite passes write c · 255 without halving
        (glow.md, then ported as `glow::gs_sprite`; atlanta_drive_4s re-stored, its lamp and car-lamp glows brighter;
        corrected 2026-12-21 in GU-179: program 21 halves the RGB again, so the sprites draw at c · 127 / 128).
        The PS2's soft halo also fits a half-size of about 26 px = 2.2 m at 52 m, i.e. ± the size (+0x344 ×
        `softGlowScale` = 2.1 × 1.125), which supports GU-48's world-unit reading over vu1.md's 0.25 × w. Still open:
        why the PS2 shows little of this lamp's flare (the record FUN_00252300 sets flag 1 from `draw_flare`, colour 0
        = `flare_color` × the fade, size +0x70 = city +0xC8 × `flare_size`, fixed; pass 3 binds `fx_glowstar`
        +0x13C), so the port's halo is now bluer and brighter than the PS2's at r 4 ((123, 126, 168) against
        (98, 84, 89)).
        Checked for a code cause (2026-12-21, a delegated trace): none found. FUN_00396DA8 calls FUN_00259FA0 per light
        (gated by the instance byte +8, light flags +0x22 bit 2 and the flashing cosine); `flare_on`, `flare_intensiry`
        and `flare_distance` (parfile +0x80 / +0x84 / +0x8C, registered by FUN_0025CC10) are not read on this path;
        pass 3 reads `starMultiply` (block +0x50) and `starScale` (+0x60) at 0x253830..0x25386C, shares the other
        passes' render state, and needs only +0xA7 bit 1 and +0xA6 (0x2537C8..0x2537DC); FUN_002541B0 leaves
        intensity 1 for a non-directional light. So the code predicts a flare of alpha about 0.83 × 0.58 ≈ 0.45 and
        half-size 3.15. Left to check: how the P8 `fx_glowstar` (64 × 64, CLUT) and the `fx_hlight_glow` texels and
        their CLUT alpha reach the GS against the export, or a live PINE read of this lamp's queued entry (mcGlow
        +0x2D0 + 0xB0·n: colour 0, +0x340, +0x36C) and the frame block.
        Correction (2026-12-21): the "neutral to blue" texture colours above came from stale exports. Every
        out/png texture dated from 2026-11-30, before `Texture.ToRgba` began reading the .tex palettes as BGRA
        (d6bd2b8a, 2026-12-07), so the loose PNGs the engine loads (the glow, envmap backdrop, neon, shadow and
        smoke textures, main.rs) had red and blue swapped. Re-exported with `MC3DE.Tool textures` (README): the true
        centres are `fx_glowstar` (245, 234, 225) and `fx_hlight_glow` (126, 121, 121), slightly warm. Both palettes
        hold alpha 255 (FUN_00524870 scales it to 0x80), so As is the vertex alpha on the PS2 as in the port. With the
        fresh exports the lamp halo's hue matches the PS2 (r 4: (147, 126, 136) against (98, 84, 89)); the port is
        about 1.6× brighter there, which is the flare's share still to explain. Golden scenes 8/8 ok unchanged.
        (Re-run the export after any texture-conversion change; out/ is not versioned.)
        Live read (2026-12-21, PINE, rival_icons state; mcGlow = 0x12AEE90, view 0 holding 45..46 entries each read):
        the lamp's head is entry 24 at (−636.89, 11.72, −264.03) (moved 0.5 m to the eye), d +0x370 = 51.99:
        colour 0 (0.64, 0.70, 1.0, 0.8235), colour 1 (1, 1, 1, 0.8235), colour 2 (1, 0.8, 1, 0.8235), star +0x340
        3.15, soft +0x344 2.10, cone +0x34C 5.0, raises +0x35C 0.1 / +0x364 −2.2, size scale +0x368 1.30 (= 0.025 · d),
        intensity 1.0, bytes +0x374..+0x377 = 00 00 01 0B (fixed, flags star + soft + cone). The conditions (manager
        +0x10 foggy 0x12C57C0, +0x14 bright, +0x18 midnight 0x12C56E0; weights +0x1C 0.5, +0x20 0) blend to soft
        (1, 1, 1, 0.366) × 1.125, star (1, 1, 1, 0.555) × 1.0, cone alpha 0.145 (the built block is a temporary, not
        found in memory). These are the port's inputs exactly, so the PS2 queues the same flare (alpha ≈ 0.46,
        ± 3.15 m) that the port draws; the gap is in how pass 3 reaches the screen (the `fx_glowstar` texels as the
        GS reads the P8 / CLUT, or the sprite's on-screen size), still to find.
        Settled the same day: the GS-resident `fx_glowstar` (CLUT at block 0x1D51, CSM1 order, alpha 0x80; texels PSMT8
        at 0x1D55 in the software-renderer GS dump) equals the export pixel for pixel, so the texture is not it; drawn
        at a quarter of its size, the port's flare matches the PS2 halo across r 0..20 (interim GU-179; resolved the
        same day: program 21's RGB halving, the flare at ± w and the inset UVs, within 3..5 levels at r 0..20). The halo now
        matches; what remains of this entry is the frame-buffer glow comparison itself.
        Rechecked B3 of the Astra handoff against the software GS frame (glow.md). The pre-GU-179
        disagreement is obsolete. The current r 4 mean is (140, 127, 137), PS2 (136, 124, 135).
        Resolved 2026-12-21 (the chain against the PS2's own buffers, glow.md "GS rounding and the check against the
        PS2"): the same state under the software renderer (`-datapath scratch/pcsx2sw`), saved over PINE with the view
        draw's calls after 0x511C18 (0x511C30..0x511D68) replaced by nops so the frame and the work buffers keep the
        chain's result, the glow switched by glow object +0xC6 (FUN_001CD4E8's gate, 0x1CD51C) and its parameter block's
        `m_useFbAlpha` (+0x30) / `m_minLevels` (+0x10..+0x18) written to make it draw. With the shipped values this
        frame's glow is empty on the PS2 (+0x1C all zero) as the model predicts, so this view's "the port adds at most 2
        levels" was right. With `m_useFbAlpha` 0 / `m_minLevels` 0: the +8 copy (TBP 0x2120) matches the model on 99.3 %
        of its intact texels; +0x1C (TBP 0x1D20) computed from the PS2's own +8 matches on every texel with intact
        sources (320 / 960); the frame's gain over a glow-off save matches the composite of the saved +0x1C on 70 % /
        87 % of the stable pixels against a save-to-save floor of 84 % / 97 %. Two port changes came out of it: the GS
        bilinear (next item) and the vertical blur's trimming (FUN_001C8608 draws a tap with x < 0 over all 128 rows
        with V past the buffer into the clamp, where FUN_001C8318 trims across; read from the packets 0x690080 /
        0x68CE00 in EE memory; `fbglow::tap_covers`). Tests `gs_bilinear_floors_each_4_bit_step`,
        `vertical_taps_above_the_centre_run_into_the_clamp`. Golden scenes against a build without the change (all
        darker, glow areas only): tokyo_garage_street 102,982 pixels changed (1,925 by more than 8, max 14),
        tokyo_dusk_rainy_fly 62,033 (max 10), detroit_garage_street 58,414 (max 10), the other five 18,526..75,899 (max
        2..3); 8/8 ok, not re-stored. (With the patch the frame alpha after the composite read 0x80 everywhere, unlike
        the unpatched saves; not relied on, as nothing after the glow is compared here.)
      - The same matched frame shows the player's Jetta from behind: PCSX2's paint reads brighter and redder (boot
        lid (50, 44, 43) vs the port's (35, 32, 32); rear panel (47, 21, 21) vs (29, 15, 15)) with its camera a little
        closer. Not a fair paint check yet: the port loaded the stock `vp_jetta_03`, while the state's car may carry
        the save's own paint (its carcfg); read the car's paint colour through PINE before comparing (GU-126 / GU-42).
        A RAM dump of the state (0x100000..0x2000000) holds no text config: `PaintType` only as the executable's
        keywords (0x64E086, 0x64E958, 0x66922E) and `vp_jetta_03` as file names (59 hits), so the paint must be read
        from the parsed car config (customisation.md `m_paintColor1`, paint type) once its runtime offsets are traced.
        The offsets are known (customisation.md "Selection": car +0x1218 type, +0x121C preset, job +0x122C with
        `m_paintColor1` at job +0x2C), but the player object's +0x14 (0x19A23F0 in the dump) is not that car: its
        +0x1218 reads 0x7E7E7E7E. Next: the object that embeds the job (the car model / customisation object the
        player's car points to).
        Found (live, rival_icons state 5 s after load, RAM 0x100000..0x2000000 over PINE): the vehicle update
        FUN_002DA1C0 copies each car's body matrix to its render object +0xA0..+0xCC, then FUN_002FBF40 calls the
        configuration apply FUN_002C6678 on render object +0x304. The player's render object 0x199E600 (+0xC4 =
        (−679.88, 0.02, −252.95), the car's position) points to 0x199B2B0: PaintType 1, PaintPreset 17, `m_paintColor1`
        (0.05, 0.0078, 0.0078). The stock `vp_jetta_03.carcfg` the port loads has the same type 1 / preset 17, and the
        port resolves it to the same colour (`paint::tests::stock_jetta_paint_matches_pcsx2`). So the paint is the
        same and PCSX2's brighter, redder body is in the shading (lights, reflection, paint map), not the choice.
        The same dump has the player's rig on the render object (city.md "car rig"): slot 0 direction +0x2AC (0.765,
        −0.206, 0.611), colour +0x2B8 (0.167, 0.166, 0.175); slot 2 (midnight: FUN_002FADA8's strongest headlight)
        direction +0x2E4 (−0.98, 0, 0.199), colour +0x2F0 0.82 grey (s = 0.906). The source is found in the dump: a car
        at (−675.34, 0.02, −253.87), 4.68 m ahead of the player, nose to nose (its z row (0.967, 0, −0.253), heading
        104.7°; dot with the direction 0.998), giving (1 − 4.68 / 50) × 0.998 = 0.905; the white car ahead in
        PCSX2's frame. The five listed racers are 370..500 m away. The port has that term (`lightrig::headlight`), but its traffic is not the PS2's (the two
        frames show different cars ahead), so a body-colour match needs the same nearby cars; the car is not a clean
        check of the shading until then. Tried 2026-12-21: `tp-racer 0` to that pose (and 0.8 m further back) with
        the player `tp`'d to its rest pose; the AI racer drives into the player both times (smoke, a crumpled body),
        so the shot is not usable. Needs a parked car (a still traffic car or a racer held in place), which the
        control channel does not offer yet. Added `tp-racer i x,y,z,h park` (port tool: the racer braked, no AI goal):
        with the racer parked at the PS2's pose the player's rear is unchanged ((29, 15, 15) rear panel, (29, 26, 27)
        boot lid against PCSX2's (47, 21, 21) / (50, 44, 43)). That is expected: slot 2 points at the car's nose, so the
        rear faces away from it. The headlight does not explain the rear; slot 0 does light it on the PS2 (light-to-car
        (0.765, −0.206, 0.611), so −d · n ≈ 0.62 on the rear normal, × 0.167 grey). Next: the port's slot 0 and
        ambient for the player at this pose against those.
        Compared (the control `state` now reports the player rig): at the same pose, with the parked racer, the port's
        slot 0 direction is (0.765, −0.2056, 0.6103) against the PS2's (0.7647, −0.2056, 0.6107), slot 2's
        (−0.9804, −0.0105, 0.197) against (−0.98, −0.0002, 0.1991). The render object's +0x2B8 / +0x2F0 hold the
        colours before FUN_002FB3B0's halving: the port's before halving are 0.162 / 0.1614 / 0.1702 (slot 0) and
        0.8205 (slot 2) against the PS2's 0.1667 / 0.1661 / 0.1752 and 0.8205: slot 2 exact, slot 0 within 3 %. So
        the rig's inputs match and the body's 1.6× (rear panel 47 vs 29) is not the rig; it is in line with the
        mid-tone lift the sky, hotel and lamps show, which points at one global step after the scene (or the halving
        itself, which the VU upload would show; its colours are not in EE memory, only the directions at 0x6BE4F8).
      - Frame alpha (the source weight with `m_useFbAlpha`, 19 of 39 files): the port writes each draw's own As where
        the GS writes As (blending never touches it; the clear writes 0, the sky hat and single-texture city / prop
        draws their texel × vertex alpha, `city_window` its base texture's alpha, `city_road` its grain's, the decal
        slot 0, the blend slots' failing texels keep it; since 2026-12-13 phase 4's alpha sprite, glow.md "Phase 4":
        alpha ≥ 0x80 takes the mirrored reflection sky's). Phase 4's target (since 2026-12-13, R-16, glow.md "Phase
        4"): its camera (512 / 448 wider in x), depth (its own, cleared) and colour sprite are traced and ported; it
        holds the clear, the mirrored sky, the city's additive slot (writing As) and the road reflection list. Not
        drawn into it: the props' `reflect` meshes (FUN_00396DA8; the export keeps no prop lod flags, GU-125) and the
        pack-loaded renderers with bit 4. The road reflection list (since 2026-12-13 with the props', traffic's, car
        lights' and neon's entries, glow.md "The road reflection list"): the car draw's per-view flag +0x40 + 4·view
        (resolved 2026-12-21: = !FUN_0039B840 at 0x2F6328..0x2F6340, the bound's AABB × DAT_0061631C = 1.1 through
        the car's matrix culled when all corners lie outside one frustum plane or inside one occluder set's planes,
        threshold DAT_0065C8C4 = −0.0; `OccluderView::box_culled`, so a car the view does not see adds no entries); a traffic group the model lacks adds
        nothing (the game passes a null light array with count 2 to FUN_00255EE0, reading address 0); the port has no
        trailers, so the tail lights always take the car's matrix; the car lights' ground frame is the port's ray
        probe (FUN_002F7F80, as the neon's). Checked 2026-12-13:
        of the 702 prop libraries only the garage ones hold a `reflect` type (one instance each; none in the city
        libraries), and the pack renderer records (+0x00 mask, +0x20 index) give the sky hat 0x2 and the city's
        instance renderer 0x4E (Atlanta 0xFA9F0), so no mirrored city is drawn into the target: below the horizon it
        holds the mirrored sky. Corrected 2026-12-14 (the user's Tokyo / Atlanta race screenshots: pale ghost
        facades and white street-level bands): the conclusion that the white lower storeys were the traced exe result
        was wrong. The draws FUN_0024C330 / FUN_00256FB8 pick the city mesh by pass (city.md "Render passes"): phase 2
        draws only slot +0x18 (roads, ground), the buildings (+0x14) and signs (+0x20) draw in phase 8 with alpha 0,
        after phase 4, and phase 4's additive slot is +0x1C (the reflected objects). The exporter had +0x14 in phase 2,
        +0x1C in 8 and +0x20 in 4, so the walls wrote 0x80 under phase 4's colour sprite and the glow, and the signs
        were drawn into the target without the city's depth. The alpha reading below holds for what phase 2 draws.
        The walls' frame alpha 0x80 is confirmed: program 0 (0x12F..0x13D) stores the
        colour-table entry × mem 42 in all four channels, mem 42.w is the base colour's alpha unscaled (0x80), every
        Atlanta opaque vertex has table alpha 1.0, and all 3,059 Atlanta / 3,229 Detroit city textures are PSMT8 / PSMT4
        with TCC 1, TFX modulate and a CT32 CLUT (no TEXA); the colour sprite's RGBAQ (0x80808080), the target's clear
        and the mirrored sky's colour carry no `m_roadShiniess` or other factor (R-16's note), except the rainy sky
        hat's base colour (ported). Draws whose colour mask leaves the frame alpha: on the non-city
        models' passes (`colorwrite rgb`: carpaint and the car materials after it, number plates, any `.type` state
        with rgb) and the city's template 6 `doublesided` they keep it (`Batch::rgb_only`, glow.md, 2026-12-20 / 21);
        and `city_specular` (both passes). Per-pass alpha (2026-12-21, glow.md "Frame alpha", scene.wgsl `gs_alpha` /
        `gs_keep`): the water writes pass 1's As (`colorwrite a`; passes 2 / 3 `rgb`; pipelines `water` RGB +
        `water_alpha`); `car_window`, the emissive lights, `masked_chrome` and `colored_glass` draw their colour
        rgb-only and then the GS's last alpha-writing pass's As in an alpha-only draw (`Batch::frame_alpha`,
        `fs_frame_alpha`); carbon fibre writes pass 3's As; the unblended `ps2blend 0 0 As Cs` passes (`opaque` car
        parts, `fs_type_source`, `fs_type_cutout`) their As, not 1. Unit test
        `folded_car_passes_take_the_alpha_only_draw`; goldens: tokyo_water's water glow (mean diff 1.16, the glow now
        weighted by pass 1's quarter-scale texel alpha, mottled where the folded alpha was the ripples),
        detroit / sd_garage_street's car (0.04 / +0.03, the glow over the body and glass a little weaker), the rest
        unchanged against the same build without the change; not re-stored.
        Resolved 2026-12-21: the other `colorwrite a` templates and the shiny folds. The texgen branches of programs 6
        and 17 output alpha ftoi0(min(rig.w, 1) · mem 42.w) with rig.w = mem 31.w = 1 (vu1.md "Alpha lane of the
        texgen branches"), and every class draw sets basecolor alpha 0x80 except `bike_brake_rotor`'s (by the
        temperature). Each template's last pass is `colorwrite rgba` under a test every texel passes, so the frame
        keeps: `more_chrome_wheel`, `car_decal_chrome` (class 7, FUN_003BB020), `brake_rotor`, `bike_brake_rotor_no_glow`,
        `sprocket` and masked_chrome the map texel's alpha; the rims' `tex_overlay` its pass 1's (the same); the
        `bike_brake_rotor` pass 3's As; `default_shiny(_rim)` / `_no_alpha` the map's alpha × ⌊64 · F⌋ / 128 or
        ⌊128 · F⌋ / 128 (glow.md "Frame alpha"). All take the alpha-only draw whatever the batch's pass and leftover
        mask (`frame_alpha`, scene.wgsl, `envmap::masked_frame_alpha` / `shiny_frame_alpha`; unit tests
        `masked_and_shiny_last_passes_leave_the_maps_alpha`, `folded_car_passes_take_the_alpha_only_draw`). The 8
        goldens are byte-identical to the same build without the change (no rim, disc or shiny part in their
        glow); a garage side view (detroit, `--garage --garage-view 1`) changes 16,205 px by at most 18 levels, all
        darker, a smooth patch of the glow under the front rim (its frame alpha now the specular map's), no edges.
        Checked against PCSX2 (gu128_onoff `x_off`, the GS frame at page 0x800): the player Jetta's badge writes 48,
        the map's intensity alpha, over the whole quad. `bike_brake_rotor`'s mem 42.w also
        scales its pass 1 alpha, so a cold ring lays no chrome: confirmed on PCSX2 and ported 2026-12-22 (GU-200, vu1.md).
        Material audit (glow.md): 94 vehicle files, all 86 windows and 522 emissive lights resolve to
        ALWAYS and 688 opaque rig materials to TypeOpaque. All 198 lit_textured materials mask alpha
        even on FB_ONLY. Five missing state lists use the named PS2 template's first-pass states.
        Water now writes pass 1 alpha and depth before the RGB passes, each testing whole-byte As.
        Rider folds use the last alpha-writing layer. Particle systems draw after 0x511C18 and cannot
        affect the glow input. GPU byte tests and eight goldens passed. Only tokyo_water changed,
        by at most two levels per channel from quantising the water blend factors.
        Debris preserves alpha, trains write the last passing As, ped.shadert clears alpha and the pumpkin head
        takes its own texture's shiny pass (glow.md). With the view's map not drawn the folded passes keep pass 1's (the port leaves pass 2 out).
        The port's frame holds alpha up to 0x80 (8-bit unorm, 1.0 = 0x80), and the PS2's never goes above it: the largest
        alpha in the draw buffer (block 0x800) of the 15 software-renderer saves that hold a frame, garage and race, is
        exactly 0x80 (checked 2026-12-21).
      - A scene that is not 512 × 448 (any but the PS2 look) is copied as the PS2 frame would be: each PS2 pixel is
        the mean of the scene pixels it covers, and the composite maps the scene's pixel centres onto the PS2 frame's.
      - Resolved 2026-12-21: the GS's bilinear weights and per-step byte rounding. PCSX2's software renderer (the
        agreed reference) samples at 1 / 16 texel and blends a + ((b − a) · f >> 4) along u, then along v, floored:
        that model reproduces the PS2's +8 and +0x1C exactly (above), where a float bilinear rounded to the nearest
        byte (as the port's GPU sampling was) matched 24..95 %. Ported to every chain sprite (fbglow.wgsl `texel`, the copy from a scene of
        another size, phase 4's two sprites) and the sun's chain (sun.wgsl `src_alpha_bilinear`, `fs_sun_copy`);
        `fbglow::gs_lerp` / `gs_bilinear` mirror it.
      - Draw order around the glow: the glow lists, sparks, particle fog and the race's vt+0xA8 draw (the pickups)
        are traced to the view draw after 0x511C18 and drawn after it; (resolved 2026-12-21) the tyre smoke, traffic glass,
        window glass and body bits are particle-library emitters (FUN_001D9980; emitter vtable 0x624428, draw vt+0x0C
        FUN_001F5470), drawn by the library draw FUN_001D9558 at 0x511C74, after the glow, as the port's layers now
        are; the debris strips (FUN_001F1A58) are drawn by the renderer FUN_001CEED0 (vtable 0x623F4C, its only
        caller 0x1CFD28) in the scene loop's pass 8, before the glow, as the port's `debris_layer` is.
      - The sun (since 2026-12-13, glow.md "Sun", `mc3_render::sun`): the immediate renderer's alpha test state its
        draws inherit is not traced (ATE / ATST / AREF / AFAIL as the draws before 0x511D48 leave them; FUN_001D0878,
        run by FUN_001D0420 at 0x511D08, turns ATE on without restoring it, with ATST as the last FUN_0052EEC0 left
        it): the port draws them untested. Narrowed 2026-12-21: FUN_001D0878 sets ATE 1 (FUN_0052EBF0(1)), depth
        test 1 and no z write (FUN_0052EE80(0)) and restores none; the view draw sets ATST 1 (GS ALWAYS,
        FUN_0052F360 packs DAT_0070E5AC raw) only around its clear (0x511828, restored at 0x511898); most of the 54
        FUN_0052EEC0 callers save and restore DAT_0070E5AC (e.g. FUN_001D0420 0x1D0554, FUN_001D9558 0x1D9600,
        FUN_001F5470 0x1F5514), so the value at the sun is the last unrestored setter's. The unrestored ones in the view
        draw's path: the scene loop's debris renderer FUN_001CEED0 (6) and FUN_005641E8 (6, from FUN_0024A810),
        0x511AE0 FUN_0052F678 (7) after the city draw, then the glow copy FUN_001C9398 (1, from FUN_001CD4E8 at
        0x511C18, one view only); after the glow only savers run (the library FUN_001D9558, the trails
        FUN_001D0420) ; FUN_001D7BA0 (ATST = DAT_0069E394) is reached from FUN_001D7690 ← FUN_001D6478, a renderer
        callback (vtable 0x623FC0 +0xC, laid out as the debris renderer's 0x623F4C; it runs FUN_001D7690 when the
        race DAT_00618AE0 exists), so it draws in the scene loop, before the glow. So with one view the sun inherits
        the glow copy's ATST 1 (ALWAYS), i.e. untested, as the port draws it (resolved 2026-12-21). Resolved
        2026-12-21 for every view count: the view draw calls the sun (0x511D48) only under the same test as the glow
        (0x511D14..0x511D18: local player count DAT_00619B10 +0x50 = 1), so with two views no sun is drawn and the
        0x511AE0 value is never inherited; the port likewise draws the sun only for a single view
        (`Renderer::draw_view`, `frame.sun.filter(|_| single && viewport.is_none())`). Its depth tests take the port's depth buffer as the GS's: the sky hat
        writes no depth there (resolved 2026-12-21: the scene loop FUN_0024A810 calls each renderer's vt+0xC begin, vt+0x14 draw
        and vt+0x10 end (0x24AA10..0x24AA38); the sky renderer's vtable 0x625268 has begin FUN_0025BDD8 (z write
        +0x7C = 0 at 0x25BE94, fog +0x68 = 0), draw FUN_0025BF50 (blend set 5, then FUN_0025C1E8 at 0x25BFBC, which
        sets no z state) and end FUN_0025BEC0 (z write 1, cull 2), so the main view's sky writes no depth, as the
        port draws it; with the dome's ~100 m
        depth written, the sun at far − 20 would always fail GEQUAL). The rectangle is the port's view-projection
        mapped onto (0, 0, 512, 448), and the copy reads PS2 frame pixels as the glow's copy does (the mean of the
        scene pixels each covers), with rows past 447 (+0x2BC is 512 × 512 to the GS: TH = log2 ⌈448⌉) read as the
        last row. The far plane is the projection's (the camera's far × the PC draw-distance setting, which moves
        and so resizes the sun). The road reflection joins the list of the frame it is made in (the game's lands in
        the next frame's, FUN_00253F48 having drawn and emptied the list in pass 4).
- [x] GU-127 Rim chrome interims (R-13; opened 2026-12-13): the rims' chrome classes are drawn as vu1.md
      "`light_texgen_dc`" traces them (program 17's texgen, the class draw's lift and colour, the carcfg's
      `RimChromecolor` through FUN_002FC880 / FUN_002F7D10), with these choices, closed 2026-12-20 with the last two traced (the changed images not compared with the PS2 game):
      - Checked 2026-12-21 against GU-180 (the ×4 guard band in program 17's and the other texgens) and GU-179 (program
        21): GU-180 moves the rims' texgen coordinates but resolves none of the choices below; GU-179 touches no rim,
        pedestrian or train draw.
      - Closed 2026-12-22 with the rim-specific evidence: the running game's rims drawn through
        `more_chrome_wheel_hi_lod_aa`'s class draw go out with the trim's PRMODE 0xB8 (models.md "AA1 edge
        anti-aliasing"), whose coverage was already compared. (Resolved 2026-12-21: the body `default_shiny`'s fold, below.)
      - Resolved 2026-12-20: the spin-blur pick and the rim's level (GU-112).
      - Drawn since 2026-12-13: `more_chrome_wheel` over `__specular__` (144 instances: pass 2 lays the 64 × 64 copy,
        `extras.mc3.maskedMap`, flags bit 17), `davin_speed_reflector_insert` (program 1's lit branch with `basecolor`
        from the carcfg's `RimInsertColor`, below), `wheel_inner` / `wheel_floating_poly` / `single_pass_wheel`
        (program 1; `wheel_floating_poly` and `single_pass_wheel` are one pass); since 2026-12-13 also
        `tex_overlay_chrome_wheel_hi_lod`, `default_shiny_rim(_no_alpha)` and the bikes' `sprocket` (vu1.md "Inherited pass
        state" and the three paragraphs after it). (Resolved 2026-12-21: `default_shiny_rim`'s fold, below.) (Resolved
        2026-12-21: `default_shiny_rim`'s Ad. Pass 1 (program 11's lit branch 0x172..0x1AE, `colorwrite rgba`) sends the
        alpha lane min(rig.w, 1) × mem 42.w, with mem 28..30.w = 0 and mem 31.w = 1 (FUN_002AE2F8) and mem 42.w = 0x80
        (basecolor alpha 255 → (255 + 1) >> 1), so As = (At · 128) >> 7 = At; AFAIL FB_ONLY (`failalpha rgbaonly`)
        writes RGBA where the GEQUAL test fails, so the frame holds At everywhere pass 1 draws, and FBA_1 is never set.
        The CLUTs of all 145 `default_shiny_rim` %0 textures in `rim.ppf` peak at exactly 0x80, so Ad ≤ 1 and the
        port's a₁ is the GS's Ad exactly.) (Resolved 2026-12-21: the no-map fallback is unreachable in the game. The
        pass loop FUN_0024A810 runs a pass when its bit is in DAT_00615B0C, a static 0x07FF whose only writer,
        FUN_001A9C38 at 0x1AA2A4..0x1AA2BC, toggles only the pass-4 bit (value 4), so pass 8 runs in every view before passes 0x20,
        0x100 and 0x400; its begin FUN_00562730 (0x24A95C) and end FUN_00562F68 (0x24AB58) run whenever the city
        manager's +0x1D0 is set, which 0x257984..0x2579A8 creates with the city when it is null (FUN_003B1480(0x28F0) →
        FUN_00561378 → FUN_00561540), and the loop reads DAT_00615B40 +0x1D0 without a null test of the manager
        (0x24A94C). So every car and train draw follows its view's map. The port draws the map whenever a city or the
        garage is loaded (main.rs `frame_from`); the pass-1-texture fallback (and the trains' left-out pass 2) runs
        only with no city loaded, a PC-only case. Inference: an allocation failure at FUN_003B1480 is not considered.)
      - Resolved 2026-12-21: `sprocket`'s UV set. Its draw FUN_003BA780 reads `sprocketSpeed` from the draw's variable
        array (param 3) at the index its constructor FUN_003BA6F8 stores at +0x30 (FUN_002B3290 registers the name with
        default 0 in the template's registry list +0xC, FUN_002B31E8 returns its position), and sets pass 1's layer byte
        +0x21 = 1 (texsrc 1) only above π / 8. Writers of such arrays go through indices resolved by name (e.g. FUN_003027F0
        → FUN_002F7D10 for `rim_chrome_color_r..a`). Of FUN_002B31E8's 123 call sites, 23 pass an immediate string and
        the other 100 are the shader library's own constructors (0x3B6158..0x3C3878, names held in saved registers), the
        registration FUN_002B3290 and the template parser's FUN_002AEAB0 (a pass parameter naming a variable: a reader).
        The only referenced copy of the string, 0x65E214, is used by the constructor alone (0x3BA72C); the copy at
        0x64B330 sits in a block of unreferenced duplicates (`CoplightRFlasher`, `DistortEnvScale`, … whose used copies
        are at 0x65E511 / 0x65E595). In the data the name occurs only in the 14 bikes' `_g.pck` (and their `.dat`
        copies), as the serialised registry entry. So nothing writes it: the value stays 0 and pass 1 always takes the
        first UV set, as ported. Inference: a writer by position (no name lookup) was not found and is not expected.
      - Resolved 2026-12-21: `sprocket`'s pass-1 alpha. Pass 1 (program 1's lit branch, basecolor 0x80FFFFFF, mem 42.w =
        128) writes the texel alpha × ftoi0(byte · I · 128) >> 7; every `sprocket` vertex of the 14 exported bikes holds
        +128 alpha byte 255 (`_DENT`.w), so C = 127 and a full texel leaves 127 of 128. Ported: `MaterialParams.mask_alpha`
        = `envmap::sprocket_alpha_byte(255)` for the `sprocket` template, scene.wgsl flags bit 14 then writes
        ⌊At · C / 128⌋ / 128 (`envmap::sprocket_alpha`); test `sprocket_pass_1_alpha_drops_ftoi0s_step`. No golden shows a
        bike.
      - Checked 2026-12-21, the folded passes' clamp: the port's target is Rgba8Unorm, so a fold's fragment is clamped
        to [0, 1] once before the hardware blend, where the GS clamps (COLCLAMP) after each pass. For a normal blend over
        a normal blend with every operand in [0, 1] (`more_chrome_wheel` / `sprocket`'s map by Ad, `tex_overlay`'s
        texture over the clamped chrome, `default_shiny_rim_no_alpha`, the trains' pass 2) neither clamp ever cuts, and
        c₁a₁(1 − a₂) + e·a₂ + Cd(1 − a₁)(1 − a₂) is the same both ways, so those folds differ only by the GS's 8-bit
        rounding of the intermediate frame colour (at most 1 / 255 a pass). The exception is `default_shiny_rim`
        (`ps2blend Cs 0 Ad Cd` added over pass 1's normal blend): the GS gives min(c₁a₁ + Cd(1 − a₁) + e·k·a₁, 1), the port
        min(c₁ + e·k, 1)·a₁ + Cd(1 − a₁), lower where c₁ + e·k > 1 and a₁ < 1. That happens: of the 117 `default_shiny_rim`
        pass-1 textures in the exports, 324,489 of 475,200 texels have alpha below 0x80 (80,667 at or above the alpharef
        32). Resolved 2026-12-21 (vu1.md "`default_shiny_rim` / `_no_alpha`"): the GEQUAL pipelines (`Pass::
        TypeBlendGequal`, the rim pass's states `[3, 0] [4, 5] [5, 32] [12, 1]`) now blend premultiplied (One,
        OneMinusSrcAlpha) with the fragment forming Cs·As (scene.wgsl `gequal_out`), which for an operand in [0, 1] is
        the normal blend unchanged, and for `default_shiny(_rim)` sends (fog(c₁) + fog(e·k))·a₁: blended,
        min(min(X, 1) + Y, 1) = min(X + Y, 1), the GS's sum. Pass 2's fog: program 11's shared tail (0x1F0..0x214) writes
        F = clamp((w − mem 32.x) · mem 32.y, mem 32.z, mem 32.w) into each vertex's XYZF when mem 34.x bit 3 (state 2 <<
        3) is set, and in the gu128_onoff `x_off` save's DMA list (`scratch/gu126lo/x_off_car.txt`) the Jetta's
        `default_shiny` trim (the same states as `default_shiny_rim`) draws pass 1 with TEST 0x5110B, ALPHA 0x44, m34
        0xCA and pass 2 (0x113E1C / 0x11461C) with TEST 0x51103, ALPHA 0x58 (Cs·Ad + Cd), ZBUF ZMSK, m34 0xF8 and
        PRMODE 0x78 (FGE): both passes are fogged, so the term is fogged on its own before the add, as ported. Verified by
        the test `shiny_rims_add_or_blend_the_map` (the GS's two passes against the premultiplied fragment), the cargo
        suite and the goldens: all 8 pixel-identical to the previous build (the 350Z's `lit_textured` on the same
        pipelines unchanged), and local Jetta / Cien garage renders identical: `default_shiny_rim` is the same
        40-triangle inner barrel in all 77 car exports that use it, culled and hidden from these views. Resolved
        2026-12-21, the body's `default_shiny`: it drew through `Pass::Default` (the exporter wrote states only for
        single-pass templates), i.e. the city's GREATER 55 / 128 test with the single clamp. The exporter
        (`ModelLoader.LoadCar`) now writes its pass-1 instance list as for `default_shiny_rim` (`[3, 0] [4, 5] [5, 32]
        [9, 15] [12, 1]`, matching the save's Jetta trim pass 1 TEST 0x5110B, ALPHA 0x44, FRAME FBMSK 0), so it resolves
        to `Pass::TypeBlendGequal` before and after a carpaint and draws both passes through `gequal_out` (pass 2's
        TEST 0x51103 / ALPHA 0x58 / ZMSK / PRMODE 0x78 / m34 0xF8 as above). No other two-pass car template adds by Ad
        over a normal-blended pass 1 in the exports (`chrome_wheel` would, unused). 124 materials in 91 car exports
        re-exported (only `extras.mc3.states` added). Verified by `Overlay_and_shiny_rims_are_keyed_on_their_texture`
        (the 350Z's body and rim lists), gs.rs `car_materials_resolve_over_the_sweep_states_culled`, the suites and the
        goldens: the three garage scenes differ from the previous build on about 450 pixels by 1 / 255 (the
        premultiplied blend's rounding), `atlanta_drive_4s` on 338 pixels, 23 of them by more than 10 (at most 42),
        a strip along the 350Z's rear trim where texels between 16 and 55 / 128 (1,366 of the trim texture's 65,536)
        now pass and write depth and the 14,263 below 16 blend without it, as the GS's AREF 16 / FB_ONLY test draws
        them; a local Jetta garage render differs on 682 pixels by 1 / 255. Not compared with PCSX2's image. `more_chrome_wheel` pass 1's vertex
        alpha is taken as 0x80, as masked_chrome's (checked 2026-12-21: pass 1 runs the base renderer, whose alpha is
        the +128 alpha byte / 255, and every `more_chrome_wheel`, `default_shiny_rim` and `_no_alpha` vertex in
        `rim.ppf`'s level-0 meshes holds 255, so the factor is 1 as taken, less `ftoi0`'s step listed below).
      - `more_chrome_wheel_hi_lod_aa`'s anti-aliasing (FUN_002AD160(1, 1, 0, 0)): ported 2026-12-21 as a coverage edge
        draw (models.md "AA1 edge anti-aliasing", shared with GU-126's `aa_trim` / `aa_chrome`). Traced: FUN_002AD160
        stores TME << 4 | AA1 << 7 | FST << 8 | CTXT << 9 in DAT_00615E20 (here 0x90) and marks state 0x800 dirty; the
        state flush FUN_002AD1D8 (0x2AD450..0x2AD5B0) uploads GS register 0x1B (PRMODE) = that | IIP << 3 | FGE << 5 |
        ABE << 6 to VU1 mem 0x2D / 0x2F (CTXT ORed in), and PRMODE is in force because the defaults FUN_0052F678 send
        PRMODECONT (0x1A) = 0 (0x52F80C). So the 7 `_aa` instances (5 unflagged, 2 flagged) draw with AA1 on (alpha test
        ALWAYS, ALPHA (Cs − Cd)·As + Cd, ABE 0, z write, `colorwrite rgb`), and FUN_003BDFF0 then turns it off
        (FUN_002AD160(1, 0, 0, 0)). The port (`Material::aa1`, `Batch::aa1`, scene.wgsl `vs_aa1_edge` / `fs_aa1_edge`):
        each AA1 triangle's expanded edge draw follows its own interior. Corner coverage uses a single
        major-axis step with both other half-plane tests, top-left ownership and GS seven-bit quantisation
        (models.md). Eye crossings now clip before division, preserving either a triangle or a quad.
        Verified by the triangle order and GPU tests (mc3/tests/aa1.rs). All eight goldens pass.
        Direct PCSX2 x_off Jetta comparison (models.md): 6,365/6,365 coverage samples matched independent
        software stepping. 315/345 scanlines had their strongest nearby RGB change at a coverage transition.
        The three AA1 draws are trim; the rim class was checked 2026-12-22 (above). Sharp tips now enclose all 1,486 nonzero trim samples (models.md).
        Checked 2026-12-21 against GU-126's
        carpaint leftover (bce98037): it does not reach the rim classes. The wheel parts draw before the body's first
        carpaint (the `x_off` save: the exhaust and wheel draws precede 0x10E2BC), each car starts from the defaults
        (FUN_002CE830's FUN_002A4EF0 at 0x2CEC98) and each tyre's FUN_003BF000 restores them; the chrome rim templates
        set their own alpha test (`_aa` / hi_lod / `tex_overlay` / `more_chrome_wheel` ALWAYS, `default_shiny_rim`
        GEQUAL 32) and the others draw under the defaults' NOTEQUAL 0. The port keeps the defaults for the wheel
        models (`after_carpaint` excludes them), as the game.
      - The rims take their car's rig, as every car's materials do (each opponent its own since 2026-12-20).
      - Resolved 2026-12-21: the instances' own colour arguments. The constructor FUN_003BDA28 (class 0x19; 0x1A / 0x1B
        alike) sets flag +0x40 = 1 and parses arguments [1..4] into +0x30..+0x3C when the template has five or more,
        else flag 0; FUN_003BE2A8 / FUN_003BE4D0 (`more_chrome_wheel`, 0x18) keep them at +0x50..+0x5C with flag
        +0x60. The draws FUN_003BDC50 / FUN_003BE4D0 then use the instance's colour and lift and read the registered
        `rim_chrome_color_r..a` (where FUN_002F7D10 puts the carcfg's `RimChromecolor`) only when the flag is clear. In
        `rim.ppf` (per slot, through `PpfPack`) 500 instances are flagged, 74 with a colour other than the default
        (1, 1, 1, 0.2) (e.g. (0.25, 0.25, 0.25, 0.25), (0.62, 0.06, 0.11, 0.2)). Ported: `CarDefinition.RimOwnColour`;
        the exporter keys each flagged instance with its colour (`~own(...)`, `extras.mc3.rimColour`, not in
        `Model.RimChrome`) and the engine sets it once at load (`mc3-assets` `rim_own`), so the car's colour reaches
        only unflagged rims, as in the game (the 350Z's own stock rim is flagged, with the default). Test
        `Rim_chrome_instances_with_their_own_colour_keep_it`; 94 cars and the rims re-exported, goldens unchanged.
        Cars without a carcfg keep the class default on unflagged rims. `davin_speed_reflector_insert` has no own
        colour: its constructor FUN_003BD698 (class 0x1D) registers `rim_insert_color_r..a` (1, 0.1, 0.1, 1) and stores
        their indices at +0x50..+0x53 (r, g, b, a; the strings are registered r, b, g, a), parsing no arguments, and its
        draw FUN_003BD7E0 always packs the registered values, so the car's `RimInsertColor` reaches every insert, as
        the port draws it.
      - The base renderer (VU program 1, vu1.md "Program 1"; ported 2026-12-13 for `wheel_inner`, `wheel_floating_poly`,
        `single_pass_wheel`): its lit colour takes the +128 alpha byte / 255 into the alpha, which the renderer now
        reads from `_DENT`.w (every rim vertex of those templates holds 255, test
        `Base_renderer_rim_templates_are_lit_by_program_1`). Resolved 2026-12-21, `ftoi0`'s dropped step (I = 0x3B807FED
        = 1/255 · (1 − 2.4e-5): a step is lost only where the product is a whole number of PS2 units, e.g. a 255 byte
        under a saturated rig and mem 42 = 128 gives 127.997 → 127): scene.wgsl flags bit 15 now runs `fs_train`'s
        integer chain, ⌊min(rig, 1) · q · mem 42⌋ with q = byte · I, then the GS's (T · C) >> 7 with the texel alpha of
        0x80 (`lighting::builtin_lit_bytes` / `gs_modulate`), so a white vertex and texel give 253 with alpha 127 of 0x80
        (test `base_renderer_car_templates_drop_ftoi0s_step`). The `tinted` variant (flags bit 6) keeps the float path.
        Goldens unchanged to the logged precision.
        `davin_speed_reflector_insert` (2026-12-13): the car update FUN_002FC880 writes car +0x1330 (FUN_002C6640)
        through FUN_002F7D90 into the rim's `rim_insert_color_r..a` (indices resolved at render object +0xA4..+0xAA by
        FUN_003027F0); the colour apply FUN_002C6678 (0x2C7070..0x2C70E8) fills +0x1330 from `RimInsertColor` into
        `wheelinserts` (root +0x80, FUN_002CC410) or, for −1, the colour wheel at (`RimInsertCustomX`, `Y`, 1) with
        alpha `RimInsertCustomA` / 100 (`vinyl::rim_insert_color`, `Material::set_rim_insert`). No shipped carcfg's
        rim uses the template, so no exported car carries it yet.
      - The pedestrians (program 1's skinned entry, ported 2026-12-13: their own rig, FUN_0045FC40, baked into the
        skinned vertex colour). Resolved 2026-12-21 (peds.md "The light rig"): FUN_00460350 samples the rig at the
        matrix translation less the clip's root offset (FUN_00463460: a Transformed clip's root x, 0, z at int(frame))
        turned by the matrix rows, skipped for bit 6 (FUN_0045F918), and recomputes it only past the frustum
        (FUN_00531C20, sphere (x, y + 1, z) r 2) and occluder (FUN_0039E8E0) tests when (+0x19A ≠ 0 and LOD ≠ 2) or
        +0x154 bit 3, clearing bit 3. +0x19A is the update slice (FUN_00460988, reset 0 by FUN_0045F350); bit 3 is
        set only by the start FUN_0045F538 (0x45F6EC) and cleared by the draw (0x460630) and FUN_0045F350's clear;
        bits 4 / 6 / 7 are set by FUN_0045FA50(…, 1) (actors from FUN_00465CD0 / FUN_00465DB0, kept across
        FUN_0045F350) and 4 / 6 cleared by FUN_0045FA50(…, 0) (FUN_0026C8E0, FUN_0045EC18). Ported (`Ped::light`,
        `peds::rig_point` / `rig_due`, main.rs `sync`); verified by tracing and unit tests, not live. A re-placed actor
        refreshes its rig on first draw via bit 3 even with +0x19A clear (0x45EC94, 0x45ED04,
        0x45F6EC, 0x460624). See peds.md. Starter rebinds clear the rig, re-placement invalidates the cache and walker reuse is tested. Ported FUN_0026C8E0 for race starters. Its caller,
        traced statically 2026-12-21: it is vt+0x14 of the cutscene singleton (vtable 0x625518 at object +0xC, built by
        FUN_0026C628 → FUN_0026C660, stored at DAT_006163C8; base FUN_003116F0 registers the event factories by name:
        `CAMERA`, `ENTITYANIM`, `ENTITYPOS`, `SETVISIBILITY`, `MODIFYSCENE`, `ENDSCENE`, …), called by FUN_00315138, vt+0xC
        of the `ENDSCENE` event (factory FUN_005BEBF8, vtable 0x628420), which sets the event's +4 and calls its owner's
        vt+0x14. So at a scene's `ENDSCENE` each actor (+0x10 list, count +0x14) gets FUN_0045FA50(actor, 0) and
        FUN_0045FD20(actor, 4, 0); slot 4 starts idle immediately at rate 1 (peds.md). The starter remains until
        outside every player zone's circle 2 (0x469BB8..0x469C6C). The two-pool distinction, animated
        root and facing are detailed in peds.md. Tests cover the four cities, both groups and split views.
        The cutscene actors (ported 2026-12-13): a `cast.ian`
        actor is a pedestrian instance; its `rider.ppf` body's colour scale is each template's first-pass mem 42
        (`cutscene::first_pass_lit_scale`). Starter cloth inherits white with zero alpha at
        pedestrian begin (0x4666D0), full alpha after the first class draw (vu1.md, all 14 slots tested). The bike riders (traced 2026-12-13: the car draw FUN_002FD818 copies the car's uploaded rig,
        slot 1 × 0.75, ambient × 5 clamped, `lightrig::rider_rig`) are drawn under it for the player's bike (2026-12-14,
        main.rs `draw_rider`); the opponents' riders under their own car's rig (2026-12-20).
      - The trains (ported 2026-12-13, vu1.md "The trains": each car lit by its own FUN_00258750(1.0, …, 3) rig as an
        instance rig, `Renderer::set_object_rigs`; passes 3 and 1 on program 1's lit branch in one normal-blended
        fragment, `fs_train` / `lighting::train_body`). Pass 2 (ported 2026-12-13): the `train.shadert` class draw
        FUN_003B6558 binds the environment map and uploads mem 53 = (0.4, 0.5, 1, 1.5) itself (vu1.md "The trains"),
        folded over pass 1 in `fs_train`; with no map drawn the pass is left out (a PC-only case since 2026-12-21: the
        game's pass 8 draws the map in every view before pass 0x20, the no-map point above). The fold's single clamp is
        exact for this normal-over-normal pair up to the GS's 8-bit rounding of pass 1's frame colour (the clamp check
        above). Resolved 2026-12-21, the factory call: 0x62E528 is a factory vtable (+8 destructor 0x5C5D08, +0xC create
        by name FUN_003B3800, +0x10 FUN_003B4718, +0x14 placement fixup FUN_003B47B0, +0x18 FUN_003B50E8), built only by
        FUN_003B37C0 (base FUN_002AF768), which FUN_003B2F30 stores at shader system +0x18 (DAT_00618938, set by
        FUN_003B2EF8). The current factory is DAT_00615E48; the template loaders call its +0xC (0x2A5854 / 0x2A5D24, the
        `ShadingGroup` parser FUN_002A5698) and the model fixup FUN_002A6760 its +0x18 → FUN_002B35B0 → +0x14. The retail
        world load FUN_001BDB10 sets DAT_00615E48 = DAT_00618938 +0x18 around FUN_0021DF38 (0x1BDDFC..0x1BDE28), whose
        placed world FUN_0021E280 → FUN_0021E090 fixes the train manager at world +0x11C (FUN_0022F508 → FUN_00233108
        → each 0x100-byte type FUN_002300A8 → its model +0x30, FUN_002A6760). FUN_003B47B0's jump table 0x65DAB0 sends
        class id 63 (instance +4 & 0x7F; the class's bucket 0x3F) to FUN_002B29B8 and vtable 0x62F9A0 (0x3B5040), and
        FUN_003B3800 builds the same vtable for the name `train.shadert` (0x65DA6E, referenced only there). The
        only other store of 0x62F9A0 is 0x5C5F78 (its destructor). So the train material is the `train.shadert`
        class through factory +0x18, as ported (the text build path FUN_0021A9F8 → FUN_0022FC50 is world vtable
        0x624D08's +0x10, not called by FUN_0021DF38). The instance colour (state 0x0E) is the defaults table 0x615D10's
        0x80FFFFFF (reset once before slot 6). (Resolved 2026-12-21: the lamps' glows (FUN_002546B8, run first when
        +0x71) write no state 0x0E: FUN_002546B8 only faces and queues glow records (FUN_00250770, FUN_002541B0,
        FUN_00251AA8 → FUN_002514F0, with FUN_00240E80 / FUN_002410D8 maths) and none of them touches the scratchpad
        state block (no 0x7000xxxx access in the decompiles at depth 2) or draws; the glow passes draw the records
        later, so the train's state 0x0E stays 0x80FFFFFF, as ported.)
- [x] GU-185 The special ability's camera, warm cameras and the reverse camera's class (F-52, K-01, X-07; opened and
      resolved 2026-12-22, from GU-160's Roar comparison; camera.md "Ability camera", "LOOKBACK"). Missing in the port:
      the view's switch to `zone` / `agro` / `roar.camtrackcs` while the ability is active (0x515E70..0x515F40), Roar's
      camera shake (0x513C80) and the FOV, near and far easing in a transition (0x31F794). Wrong: the reverse camera ran
      as camTrackCS (it is a plain tracker, 0x514DAC: FOV 50, not 40..60), and a look-back's release, the cinematic
      view's end and a pending switch snapped the camera (FUN_00516730 keeps it updating out of view). All ported and
      compared with the running PS2 game (PCSX2) for the three abilities and look-back.
- [x] GU-184 The unlit draws' whole-byte modulate (R-01, R-06; opened and resolved 2026-12-21, from GU-126). The GS
      multiplies whole bytes: the bilinear texel and the vertex colour each lose their fraction, then (T · C) >> 7. The
      port multiplied floats and rounded once, about two levels brighter in mid tones. scene.wgsl `gs_modulate` now
      does it for every unlit single-texture draw, and the garage light map's (Cd − Cs) · As >> 7 likewise. Found by
      comparing the garage's reflection map with the PS2's (vu1.md "The environment map"): the mean absolute difference
      fell from 8.5 to 4.2 levels together with the half-pixel move, and the garage's walls, door and tyres moved closer
      too (customisation.md). GPU test `modulate_drops_the_fractions_as_the_gs`. The layered city shaders (window,
      detail, road) keep their float second pass.
- [x] GU-183 The props' class-2 templates (R-06, R-15; opened and resolved 2026-12-21, from GU-126): prop materials bound
      to `hdr_object`, `doublesided` or `double_sided_hdr_object` (about 5,500 uses in eight libraries: lit signs, light
      tubes) take the template's states and `basecolor` over the prop begin's (city.md "Class-2 templates"). They were
      drawn untinted and wrote frame alpha 0, so they never fed the glow. Verified by
      `Template_props_carry_their_states_and_tint` (local data), `template_props_leave_the_prop_begins_states` and the
      garage map comparison, where the tubes read alpha 0x80 on the same pixels as the PS2. The street scenes were not
      compared with a running PS2 game.
- [x] GU-182 The garage libraries' parked car (`garage_car_*` templates; opened 2026-12-21, resolved 2026-12-22, from GU-167). The garage prop
      libraries bind a parked project car to `garage_car_carpaint`, `_default_shiny`, `_colored_glass`, `_rubber`,
      `_lit_textured` (13 material uses in a midnight and dawn sample of the garages). The port draws their first texture
      only. Their second passes (`texgen reflect` over texture %1, added by the frame alpha) and their own `basecolor`
      were not ported, and `garage_car_chrome` (class tag 0x7B2198) drew untextured.
      Ported from the PS2's display list and VU program 0 (city.md "The parked car"): the reflections, the chrome, the
      glass, each template's tests and last frame alpha, and the leftover default light the lit passes run with.
      Verified against PCSX2's software renderer in San Diego's garage (bumper within 5 to 17 % per channel), by
      `Garage_cars_carry_their_reflections_and_light`, `Parked_car_light_saturates` and `garage_car_modes`.
      Tokyo's street copy in a 2 to 4 player race keeps the default light (inference).
- [x] GU-181 The frame's 16-bit Z buffer (R-01; opened and resolved 2026-12-21, from GU-126; vu1.md "The frame's Z
      buffer"). On the PS2 the game's main frame depth is 16-bit, like the env map's. The port drew it in
      `Depth32Float`, so surfaces that tie on the PS2 sorted by exact depth. That affects near-coplanar signs and
      rails at distance, silhouette rims and the GEQUAL marks of the sun and the light trails.
      Traced (static):
      - FUN_00527C38 allocates 16 Z bits beside the 32-bit draw buffer, and DAT_0070E5C0 = 65535.
      - FUN_0052A8A8 builds ZBUF with ZBP DAT_0070E5EC and PSM 0x3A (PSMZ16S).
      - FUN_002AD1D8 always sets ZTE, and ZTST takes state 0x78 (ALWAYS or GEQUAL). ZMSK is set from state 0x7C.
      - Every FUN_0052FA68 call passes a 0.0 depth bias.
      - FUN_005311F0's GL-style projection through FUN_00530F30's ∓65535 / 2 viewport (mem 8.z / 9.z ∓2047.97 via
        FUN_0052E1C0) gives Z = ⌊65535 · (1 − depth)⌋.
      Confirmed from the gu128_onoff PCSX2 saves (EE and GS memory; see vu1.md):
      - ZBUF = 0x3A0000B0.
      - The HUD camera's viewport is ∓32767.5.
      - The Z at block 0xB0 × 32 decodes coherently only as PSMZ16S, as the HUD arrow's Z over its chevron.
      - The scene's own Z is not in any save: the arrow's draw clears depth first.
      Ported (`mc3_render::zbuf`):
      - `DEPTH_FORMAT` = Depth16Unorm.
      - Every main-view matrix goes through `zbuf::frame_depth`: scene, sky, overlay, phase 4, sun, sense-of-speed
        movers. It takes half a Z step towards the near plane, so stored = 65534 − Z and LessEqual is GEQUAL with
        ties.
      - sos.wgsl reads Z = 65534 − stored.
      - trails.wgsl tests ⌊65535 · depth⌋ ≤ stored (`trails::marked`).
      - The env map keeps `envmap::gs_depth` and now shares `gs_z` / `unorm16`.
      Checked against the same buffer, with nothing else to change:
      - The city decal and opaque slots (ALWAYS).
      - Shadows and particles (GEQUAL, no z write).
      - The glow and the distort copies, which only re-attach the depth.
      - The sky: untested in the main view, at 0.99999 · w.
      - The overlay pass, which clears its depth as FUN_0052A3F8 does.
      Unit tests:
      - `zbuf`: stored values against ⌊65535 · (1 − depth)⌋ for three near / far pairs; ties in one step; the far
        plane kept.
      - `sos`: the shader's Z against the depth weight.
      - `trails`: the mark against GEQUAL.
      Verified: cargo and dotnet suites pass, and all 8 goldens pass (not re-stored). Against renders of the same tree
      with the change reverted (pixels changed / > 24):
      - atlanta_midnight_fly 3908 / 348
      - atlanta_dawn_fly 3366 / 274
      - tokyo_dusk_rainy_fly 1390 / 88
      - tokyo_water 6996 / 1175
      - atlanta_drive_4s 6849 / 374
      - detroit_garage_street 1671 / 362
      - sd_garage_street 2006 / 284
      - tokyo_garage_street 1789 / 347
      The changed pixels are all depth ties: the distant bridge rail in tokyo_water now z-fights with the deck, a
      sign's edge ties with its wall in Detroit, and distant building silhouettes change by a pixel. The rims are
      inferred to be the AA1 edge draws.
      Remaining, below one Z step:
      - The VU's per-vertex Z truncation before the GS interpolates.
      - The GPU's float-to-unorm tolerance.
      PC only: MSAA keeps depth per sample.
- [x] GU-126 Car environment map interims (`mc3_render::envmap`, `Renderer::draw_env_map`, R-11; opened 2026-12-13):
      the map is ported as vu1.md "The environment map" traces it (the camera from the view's car back at the eye,
      the intensity alpha, the sky hat's second mesh, the backdrop) and carpaint's pass 3 and the cloak's env pass
      sample it, with these choices, closed 2026-12-20 with the last two traced (the changed images not compared with the PS2 game):
      - Checked 2026-12-21 against GU-180 (7aa6b558, the ×4 guard band in every VU1 texgen) and GU-179 (580ca2d3,
        program 21's halved RGB): GU-180 moves the coordinates every class below samples the map at (clip.xy and
        n_c.xy × 0.25 in `scene_vertex`) but changes no pass, alpha or depth choice listed here; GU-179 makes
        `glow::gs_sprite` halve the RGB as `glow::env_glow` already did, so the glows' bullet and the sprite path now
        agree (both program 21, vu1.md "Program 21") and the map's glows are unchanged.
      - (Resolved 2026-12-20: pass 8's city objects are drawn (FUN_00563C58): the building slot +0x14 of the view's
        second visibility lists, within 100 m, at most 0x80 objects, with their textures' thumbnails, into a depth target
        the sky is tested against; only with one local player. Needs cities exported since then: the parts carry
        `extras.mc3.reflected`, and without it nothing is reflected. Verified by the unit test of the lists and by
        the garage goldens, re-stored for it; not compared with a running PS2 game.)
      - Not drawn into it: the garage props (FUN_00563C58 in game state 5: the 0x1D groups of FUN_003925D0, passes 2
        and 0x20; traced 2026-12-21: after the city lists, for each group g < 0x1D and each of its FUN_00392600(g)
        entries k, the object FUN_003925D0(mgr, g, k) (the list at mgr +4, +0x84 + 4g) gets (+0x10 vtable)+0x18 with
        pass 2, then with 0x20, under the states set for the city objects; the entries are the prop
        library's placed instances (DAT_00617F68 root +4, the group lists at +0x84; class vtables such as 0x62D4C0 /
        0x62D3E0), whose slot +0x18 is FUN_0038EC00 → FUN_00396DA8(type, prop, pass, +8 & 0x3F): the type's mesh in
        its lod-flag pass only (2 `ground`, 0x20 unflagged). FUN_00396DA8 sets no GS state and the prop renderer's
        begin FUN_0038BE98 / fade FUN_0038C520 do not run, so the props draw under FUN_00563C58's states: base colour
        0x00FFFFFF, ALPHA 0x0A (Cs) with ABE off, ATST always, z GEQUAL with z write, every placed prop (no frustum
        test): the garage floor (`ground`, texture alpha 3..26) is drawn solid into the map. Ported 2026-12-21
        (`Renderer` env steps `PropGround` / `PropDefault` with `fs_decal`, the garage props added to the env mask in
        the garage): the chrome and paint in the garage now reflect the room and its grey floor (texture RGB about
        (135, 132, 122)), so the rims are much brighter than before (an empty, dark map); the goldens have no garage
        interior. Not compared with PCSX2).
      - (Resolved 2026-12-21: the map's depth is the game's 16-bit Z, and the sky hat is tested with its own depth.
        FUN_00561540 makes `EnvMap Depth` with 0x10 bits per pixel. A PCSX2 save (scratch rival_icons state, the
        software renderer's GS dump, a midnight race with one local player) holds it at TBP 0x39C0 as PSMZ16S (the only
        one of the four 16-bit layouts that decodes coherently) beside the colour at 0x3BC0, and both map cameras'
        mem 8.z / 9.z = ∓2047.97: GS Z = ⌊65535 · (1 − depth)⌋, with DAT_0070E5C0 = 65535 for a 16-bit display
        (FUN_00527C38) and FUN_00530F30's ∓DAT_0070E5C0 / 2 · 1/16; the colour's alpha is 48 wherever only the intensity
        sprite wrote, as ported. The sky hat's second mesh (FUN_0025C1E8: ZTST GEQUAL, z write off) is drawn from its own
        geometry (radius about 101 m, 43 m high) at the map camera: in the save 143 city pixels at Z 153..205 near the
        horizon carry the sky's As (27..34) instead of 48, so the hat, nearer there, was drawn over them; the port drew
        it at the far plane, behind every object. Ported: `envmap::DEPTH_FORMAT` (`Depth16Unorm`), `envmap::gs_depth`
        on both of the map's matrices (half a Z step added, so the stored round(65535 · depth) is 65535 − the GS Z and
        LessEqual compares as GEQUAL, ties included) and scene.wgsl `vs_env_sky` (the true depth; the main view's
        `vs_sky` keeps the far plane, the sky being drawn first and untested there); vu1.md "The environment map",
        Depth. Verified by unit tests (`the_map_depth_compares_as_the_ps2s_16_bit_z`: 30000+ distances to 150 m, ties)
        and the goldens against renders of the same tree with each part reverted: the 16-bit depth alone changes
        atlanta_drive_4s by 323 px (179 over 24, where the car reflects surfaces that now tie), the garage scenes by
        74..180 px (max 8..19); the sky's depth changes detroit_garage_street by 16,730 px (max 78, darker: the hat now
        covers the reflected buildings beyond it), sd_garage_street 6,978 (brighter), tokyo_garage_street 3,552,
        atlanta_drive_4s 506; the fly scenes are identical. detroit_garage_street now exceeds the golden mean (2.10 with
        these, 1.75 before; not re-stored). Within one Z step two differences remain: the VU truncates each vertex's Z
        before the GS interpolates it (the port interpolates the exact depth), and the GPU's float-to-unorm conversion
        is exact only to its API's tolerance. Found in passing: the frame's own depth buffer is 16-bit too (the same
        global; glow.md "Sense of speed"), while the port's main depth was `Depth32Float`; resolved as GU-181.)
      - (Resolved 2026-12-21: the glows are drawn into it. FUN_005641E8 → FUN_00254130 draws mcGlow's flag-0x40 list
        (+0x2CC, FUN_002514F0) through program 21 in an orthographic −1..1 frame with the projection's x and y negated:
        a glow lands at map NDC (−x, −y), half-size `size`, `fx_envmap_glow` mirrored left to right, colour RGB halved,
        Cs·As + Cd, the alpha written only above AREF 0x20 (AFAIL RGB_ONLY); only with one local player. The flag-0x40
        queues were traced: prop lights, car lamps and markers always (0xC0), traffic lamps only within half their draw
        distance of the environment camera and not hidden by its occluders; the list is drawn in pass 8, so the
        later passes' glows show the next frame (vu1.md "The environment map", Glows). `envmap::glow_triangles`,
        `glow::EnvGlows` / `env_glow` / `push_env`, `Renderer::set_env_glows`, scene.wgsl `fs_env_glow` /
        `fs_env_glow_alpha`. Verified by unit tests (the half-vector placement, fade and caps; the sprite corners, UVs
        and mirroring). The goldens do not show them: a `--shot` renders one frame, whose map has only that frame's
        traffic lamps in the list (none qualify there); identical with the list emptied. A temporary two-frame render
        of `atlanta_drive_4s` (not kept) drew 28 glows into the map, visible in the paint's reflection. Not compared
        with PCSX2.)
      - (Resolved 2026-12-21: the backdrop repeats, as the port samples it. FUN_00562F68 binds it through the texture
        object (+0x34 → the current-texture slot, vtable +0x2C at 0x5636B4), whose CLAMP_1 FUN_0052BDD0 builds from
        the flags word +0x8C; the six `fx_static_envmap_*` files have `flags2` 0, and none of FUN_0052C758's 16
        callers clamps them (the HUD and fonts change the filter, 0x24E230 ors 0x60000, 0x1D6928 / 0x1DC9B4 /
        0x5292A0 act on render targets FUN_0052C008 makes, 0x52BA6C / 0x52BCF8 are the load paths). Tex.md
        "Sampling state".)
      - (Resolved 2026-12-21: the Fresnel alpha is interpolated affinely. GS vertices are screen positions and RGBAQ
        is interpolated linearly across them (only STQ carries Q), so scene.wgsl's `fresnel` varying is
        `@interpolate(linear)`; it also carries `car_window`'s, carbon fibre's and the emissive lights' pass alphas,
        likewise RGBAQ. Verified by the goldens, each scene against a build without it: the three garage scenes and
        the drive change only on the car (about 1000 to 2800 pixels, nearly all by 1 level, two or three by up to 66
        where the alpha crosses a test), within tolerance; the fly scenes are identical. The other vertex colours stay
        perspective-correct.)
      - (Resolved 2026-12-21: pass 1's As is 1, so the carpaint draw is opaque under its normal blend, as drawn. The
        paint map's alpha is 0x80 at every pixel: FUN_002CE830 writes it alone with the `none` sprite (FUN_0052EF40(0,
        1) at 0x2CEB6C, colour 0x80000000, preset 0xE), then FUN_0052EF40(1, 0) at 0x2CEBAC masks the alpha (FBMSK
        0xFF000000) for the fill, FUN_002CE570's centred ramp sprite and the lights (FUN_002CDE70 / FUN_002CD848);
        the only FBMSK writers in 0x2C0000..0x2D0000 are those two and 0x2CE904 (also (1, 0), before them). The
        vertex alpha is mem 42.w = 0x80 (the template sets no `basecolor`; GU-42's neutral 0x80FFFFFF, the rig's w
        row 1 clamped, × 128 exactly through `ftoi0`), so As = 0x80 · 0x80 >> 7 = 0x80. Unit test
        `paint_map_alpha_stays_0x80_under_the_sprites_and_lights`; customisation.md "Resolved".)
      - The chrome classes' colours are the pack registry's (`chrome_color_*`, `side_exhaust_chrome_color_*`, the
        class defaults the packs hold) or the instance's own: the car's per-frame update FUN_002FC880 writes registry
        slots through setters (FUN_002F76B8 slot +0x94 from car +0x29C +0x38, FUN_002F78A0 slot +0x96, …). Traced
        since: FUN_002F7D10 writes car +0x1310 (`RimChromecolor`) into the rim model's `rim_chrome_color_*` (drawn,
        GU-127), FUN_002F7E10 car +0x1320 (`ExhaustChromeColor`) into the +0xD4 model's `chrome_color_*` (FUN_00302A64,
        render object +0x94..+0x9A) and +0x8C..+0x92, FUN_002F7F00 car +0x1300 (`ChromeColor`) into render object
        +0x84..+0x8A of the body array. Resolved 2026-12-20: no code looks these names up, the pack's model object holds
        the slots already (+0x7C `trim_color_*`, +0x84 `chrome_color_*`, +0x8C `side_exhaust_chrome_color_*`; every
        pack, test `Chrome_slots_carry_their_texgen`), so the body and exhaust chrome take the car's colours and lift
        (`Material::set_body_chrome`; the pack's green exhaust default is never seen). Trim lift: GU-171 (closed). `headlights_on` is written each
        frame by index (corrected 2026-12-21, GU-172), so `chrome headlight` lifts with the lights.
      - `aa_chrome`'s and `aa_trim`'s anti-aliasing: ported 2026-12-21 as GU-127's coverage edge draw (models.md "AA1
        edge anti-aliasing"; `Material::aa1`, `Batch::aa1`, scene.wgsl `vs_aa1_edge` / `fs_aa1_edge_source`, which keeps
        the NOTEQUAL 0 test on the fragment's own alpha). Both draw setups (FUN_003BB620 at 0x3BB658, FUN_003BBB88 at
        0x3BBBE0) test the byte DAT_00618980. It is 1 in the executable's data and nothing writes it, so AA1 is always on
        for them. FUN_0052FA68(DAT_00618984) sets the viewport's depth offset (0x70E604 → FUN_00531540: VU1 mem 9.z +=
        16 × it). DAT_00618984 is 0.0, so no bias, and the earlier value comes back after. Verified as GU-127's entry
        (unit tests; the car goldens change only along the trim and chrome edges, within tolerance). Its interims are
        listed there.
        Traced 2026-12-21: FUN_002AD160(a, b, c, d) stores a<<4 | b<<7 | c<<8 | d<<9 in DAT_00615E20, which the state
        flush FUN_002AD1D8 (0x2AD468) ors with IIP<<3, FGE<<5 and ABE<<6: the GS PRMODE bits TME, AA1, FST and CTXT. So
        (1, 1, 0, 0) is texturing with AA1 (GS edge anti-aliasing) on; (1, 0, 0, 0) after the draw turns it off.
        Callers: 0x3BB620, 0x3BBB88 and FUN_003BDFF0 (`more_chrome_wheel_hi_lod_aa`), plus 0x2AE670. PCSX2, the reference
        (source read 2026-12-21: GSRendererSW.cpp / GSDrawScanline.cpp in full, GSRendererHW.cpp in part), does draw
        it on triangles when the draw is not opaque: the software renderer grows the bounding box by a pixel, gives
        interior pixels alpha 0x80 and edge pixels their coverage (`sel.aa1`, `sel.edge`), and writes no z on the
        edges; the hardware one has `PS_AA1::TRIANGLE` modes. The three classes (`aa_trim`, `aa_chrome`,
        `more_chrome_wheel_hi_lod_aa`) set `alphablend off`, `depthwrite on`, `depthfunc closerequal` and the blend
        Cs Cd As Cd (their comments: "required for anti-aliasing to work"). Checked in the source (GSState.cpp
        `IsOpaque` returns false for AA1; `IsCoverageAlpha` for triangles; GSDrawScanline.cpp `CDrawScanline`'s `sel.aa1` and AlphaBlend blocks: with
        `aa1` and ABE 0 the alpha is replaced by the coverage, 0x80 inside, and the ALPHA-register blend still runs):
        on PCSX2 these draws are opaque inside and blend their edge pixels into the frame by coverage, without z there.
      - The rims' chrome (`more_chrome_wheel_hi_lod`, program 17): traced and drawn since 2026-12-13 (vu1.md
        "`light_texgen_dc`"); its interims are GU-127.
      - `car_window`'s second pass (vu1.md "`specular2_dc`", drawn since 2026-12-13): its vertex alpha ⌊255 · F⌋ is
        interpolated affinely since 2026-12-21 (the PS2's RGBAQ), and the two passes are folded into one normal-blended
        fragment; the frame alpha they write (`colorwrite rgba`, `alphafunc always`) is pass 2's As, written since
        2026-12-21 by an alpha-only draw after the folded colour (GU-128, `Batch::frame_alpha`); with no map drawn,
        pass 1's.
        Program 10's third pass (mem 40.x bit 1) is set up but never kicked (traced: 41.w = 2 ends at 0x436), so it is
        not drawn.
      - (Resolved 2026-12-21: carbon fibre's passes follow mem 40.x. Program 12 draws pass 2 only with bit 0 and
        passes 2 / 3 only when x & 3 ≠ 0; the class uploads none, so the last writer counts. Traced every UNPACK to
        mem 40 (0x6C014028): the car draw FUN_002FD818 (0x2FE3C0, 0x2FEBF0), carpaint's setup (DAT_0061632C), the
        window's setup and draw and the tyre's setup and draw (3). The pass-0x100 upload (0x2FEBEC): neither a cop
        (FUN_002C31A0) nor the vinyl flag +0x1221 gives 2 at level 0, else 0; otherwise 3 at level 0, below 2 in a
        network game (FUN_004B7218) or below 3 for a cop, else 0; the level from the camera's distance to the car's
        +0xC4 (inference: its position) against the lodgroup's rewritten distances. FUN_00304278 draws the wheels
        before the body, so carbon gets the car's x only after a carpaint that follows the last tyre, else 3
        (vu1.md "`carbon_fiber_dc`"). `envmap::car_mem40` / `mem40_level` / `carbon_mem40`, `Car::mem40_level`,
        `Renderer::set_car_mem40` (per car per frame, from the batch order: inference, as `rgb_only`). Verified by unit
        tests (the rule, the level and the batch walk) and the goldens, unchanged by it (the golden car is the player's at level 0, x = 3 either way).
        Resolved 2026-12-21: the first upload (0x2FE3BC..0x2FE4F8) is the simple rule (level 0: 3 with +0x1221, else
        2; past level 0: 0; no cop or network test) at the same level, and it never reaches a car draw: between it and
        0x2FEBEC the function only aims the rig (FUN_002FB1B8 stores, outside the garage), uploads it (the hook
        DAT_00615D08 = FUN_002AE2F8) and the fog (FUN_00257D78 → FUN_002AE4F8, mem 0x20), the cloak's frame copy
        (sprite FUN_0052AFB0 and mem 0x33), the extra planes (mem 832 / 833) and the clip planes (0x6BEB80), and the only
        UNPACKs to mem 40 in the executable are the seven listed above (`ori …, 0x4028` at 0x2FE3C0, 0x2FEBF0, 0x3B6C44,
        0x3B7C64, 0x3B80C0, 0x3BEC9C, 0x3BF174), so the port's use of the pass-0x100 value is exact. The network
        branch (FUN_004B7218, session +0x108) is out of scope while M-04 is deferred: the port has no network
        session, so `network` is passed false; reopen with M-04. The specular pass's Ad: pass 1 writes its As with
        `alphafunc always` and `colorwrite rgba` wherever its z test passes, and passes 2 and 3 are the same
        triangles at the same z, so Ad at a pass-2 pixel is that fragment's own pass-1 As (where an earlier triangle
        of the batch is hidden by a later one, its pass 2 fails the same z test), as the port folds it; the one
        difference is two triangles of one batch at exactly equal z (inference, not checked live). The emissive
        lights (GU-172) are ported to the same rule: their setups (FUN_003C2200 / FUN_003C15F0 / FUN_003C0980 /
        FUN_003C0FA0) upload no mem 40 and they draw in bucket 0 of pass 0x100, so program 10 kicks pass 2 (0x39A)
        only for x & 1, i.e. with carbon fibre's x (`envmap::specular2_pass2`; their texgen.z joins
        `Renderer::set_car_mem40`, scene.wgsl flags bit 25). An opponent without a vinyl at level 0 (x = 2) and every
        car past level 0 now draws the lights' pass 1 alone unless a tyre drew after the last carpaint; the player's
        car at level 0 (x = 3) is unchanged. Unit test `emissive_lights_lay_the_map_only_with_mem40_bit_0`; the 8
        goldens pass and are byte-identical to renders of the same build with the condition removed (each golden car is
        the player's at level 0); not compared with PCSX2.
      - `masked_chrome` (vu1.md "`masked_chrome`", drawn since 2026-12-13): the two passes are one fragment of pass 2's
        colour with As = pass 1's At, normal-blended with z written; pass 2's own As (`colorwrite rgba`, `alphafunc
        always`) is written by an alpha-only draw (GU-128). (Resolved 2026-12-21: pass 1's holes take Ad = 0, the frame
        colour kept. The template sets no alpha test, so pass 1 runs with the one left in the state block, and carpaint's
        draw FUN_003B6DC8 leaves its list's ALWAYS (it restores nothing, only invalidates states 3, 4 and 9). The body's
        `masked_chrome` (bucket 1) draws after its carpaint (bucket 0), so pass 1 writes At = 0 at the holes and pass 2
        (ALPHA 0x54) blends there by 0. Verified in the gu128_onoff save `x_off` (PCSX2 software renderer; DMA list in
        EE memory 0x100000..0x180000): the Jetta's `masked_chrome` pass 1 (FRAME FBMSK 0x00FFFFFF) is sent TEST 0x50003
        (ALWAYS) after the carpaint, then pass 2 ALPHA 0x54 with the map (TEX0 TBP 0x3BC0); the frame alpha reads 48,
        pass 2's As, over the whole badge quad. The destination-alpha draw tried earlier, which put a textured rectangle on
        the 350Z's rear in detroit_garage_street, is not the PS2's and stays removed. The body alpha it would have used is
        carpaint's pass 3, below.) (Resolved 2026-12-21: a masked template drawn before the car's first carpaint inherits
        the car defaults, not the previous car's leftover: the paint map FUN_002CE830 ends in FUN_002A4EF0 at 0x2CEC98
        before every car's parts draw, and the tyre draw FUN_003BF000 restores the defaults it copies. None needs them:
        the wheel parts' masked templates set their pass 1's test themselves (shaderlib texts) and `masked_chrome` is
        bucket 1 in every pack, after the carpaint; vu1.md "`masked_chrome`".)
      - (Resolved 2026-12-21: the car body's frame alpha. Carpaint's state list is `01 01 06 02 03 00 09 0F 04 01`
        (lighting dir, depthfunc 2, blend set 0, colorwrite rgba, alphafunc always) in every car pack's `carpaint.shadert`
        instance (pass record at shader +8, its +0; read from the save's EE memory and the packs), not `01 01 03 00 09 07`
        (that is `colored_glass`'s / `licenseplate`'s). The save's DMA list shows each of the Jetta's 14 carpaint uploads
        (UNPACK 0x6C0C4300) after ALPHA 0x44, TEST 0x50003, FRAME 0x80040 (FBMSK 0). So each pass writes As and pass 3's
        stays: (At · ⌊128 · F⌋) >> 7. The body's flat per-surface values are that term: 13 = 48 · 35 >> 7 (the map's
        backdrop alpha, F = FresnelMin 0.275) where the body faces the view, 4..9 over the map's road alpha. The 0.275 is
        the paint type's: the car update FUN_002FC880 writes the paint-type row 0x6BE8E0 + 0x20 · `m_paintType` through
        FUN_002F78C8 as (row[0], row[1] / 2, row[2] / 2, row[3] / 2) over the registry defaults (0, 0.2, 0.9, 0.99); the
        Jetta (type 1) uploads mem 53 = (0.44, 0.275, 1, 0.675). Ported: `gs::CARPAINT_STATES`, `paint::carpaint_params`
        (main.rs `apply_car_paint`), `envmap::paint_frame_alpha` and scene.wgsl kind 5 through `Batch::frame_alpha`.
        Verified by unit tests (`carpaint_draws_normal_blend_always_culled`, `carpaint_leftovers`,
        `carpaint_leaves_the_maps_alpha_by_its_fresnel`, `carpaint_params_halve_the_rows_fresnel_terms`,
        `carpaint_leaves_its_own_colorwrite_for_the_rest_of_the_body`) and a local render of the Jetta (detroit_midnight_
        clear, dynamic layers off: they draw over the car with their own alpha, GU-128) reading 13 on the lower body and 48
        on the badge, as the save. The parameters also change the paint's colour (pass 1's texgen by EnvScale 0.44, pass
        3's opacity): detroit / sd / tokyo_garage_street fail against their stored baselines on the 350Z's body (85,374 /
        85,567 / 85,656 pixels changed, up to 80 / 68 / 111 levels; darker, flatter paint, no change outside the car),
        atlanta_drive_4s changes 48,618 pixels and passes; not re-stored, the body not compared with a PCSX2 frame yet.)
      - (Resolved 2026-12-21: carpaint's left-over ALWAYS reaches the later pass-0x100 materials that set no alpha
        test. A material's draw restores the values it saved, so the ALWAYS survives materials with a test of their
        own; each car starts from the defaults (the paint map's FUN_002A4EF0, above), and a tyre's draw restores them.
        Checked draw by draw in the gu128_onoff `x_off` save's DMA list (EE 0x10C0CC..0x1176FC, the Jetta's pass 0x100;
        `scratch/gu126lo/walk.py` / `car.py`, not committed): TEST 0x5000F at the car's start and at each tyre, 0x50003
        at every carpaint and for every later draw without a test of its own (`masked_chrome` pass 1 resent 0x50003
        after `lit_textured`'s 0x5110B; `aa_trim`'s three AA1 draws, PRMODE 0xB8, ATST ALWAYS); 0x5000F never comes back
        before the car's last draw. Ported: `Material::pass_after_carpaint` (resolved over the base with
        `gs::CARPAINT_STATES`) taken by the renderer for the pass-0x100 batches after the car's first carpaint batch
        (`after_carpaint`): `aa_trim` / `aa_chrome` write every texel (`TypeOpaque`, the AA1 edges untested),
        `licenseplate` and the sweep-0 keys without a test (two cars' `lit_textured_damage`, the body `drop_shadow`
        keys, the Ninja's `wheel_inner`) blend every texel with depth when they follow it. Verified by unit tests
        (`carpaint_leftovers`, `the_x_off_saves_test_registers_decode_as_the_states`,
        `swept_materials_and_wheel_parts_take_the_cull`, `carpaint_leaves_its_alpha_test_for_the_rest_of_the_pass`)
        and the goldens, all within tolerance and pixel-identical to a build without it (in the 350Z's detroit
        scene 21 plate, 11 `aa_chrome` and 7 `aa_trim` batches change pass; no visible texel of theirs has As = 0,
        inference); local Jetta and Eclipse garage renders likewise identical. The batch order stands for the game's
        walk order within a sweep (inference, as `rgb_only`).)
      - Resolved 2026-12-21, the whole-map comparison with PCSX2: the San Diego midnight garage's map, read from the
        software renderer's GS memory, against the port's (vu1.md "The environment map", "Compared with PCSX2"). Same
        scenery at the same place, mean RGB (84, 83, 78) against (82, 81, 76). It gave three corrections: the intensity
        sprite skips pixels whose alpha is 0x80 (TEST 0x34003, DATE 1 / DATM 0), the map is sampled at whole pixels, and
        the whole-byte modulate (GU-184). Not compared: a race's map (no save puts the port's car and camera in the same
        place) and the sub-step depth differences, which are below one Z step.
- [x] GU-125 `.type` material state interims (`mc3_assets::gs`, R-08; opened 2026-12-13): the traffic and train
      materials draw with their templates' first-pass states over their renderer's (models.md "Material render
      states"), with these choices, closed 2026-12-20 with the last two traced (the changed images not compared with the PS2 game):
      - GU-180 (texgen guard band) and GU-179 (program 21's halved RGB, the glow sprites) were checked against this note
        on 2026-12-21: neither touches a render state, pass or draw order listed here, so neither resolves or changes
        any part.
      - Base colour: the traffic begin sets basecolor 0x00FFFFFF (alpha 0) and only `ambient_body`'s draw leaves
        0x80FFFFFF behind, so on the PS2 the materials the first traffic car draws before its body (wheels set their
        own; `ambient_shadow` does not) have As = 0 that frame. The port draws every car with base alpha 0x80, as all
        later cars see it.
        (Traced 2026-12-21, models.md "Material render states". The window is the first car in the renderer list
        (FUN_0024A668) whose view byte is clear. It ends at its first `ambient_body` (FUN_003B8D00), at an
        `emissive_headlight` (the class draw FUN_003C2838 ends in FUN_003C28F8: 0x80FFFFFF), or at a loose part's draw
        (0x22C568, even for a culled car). The shadow is not in it: it draws in pass 0x10 (+0x2B0), whose begin leaves
        0x80FFFFFF. `ambient_wheel` (`basecolor 255 255 255 255`) and `lit_textured_damage_noHDR` (`… 0`) set their own
        and restore it. A mesh's materials draw in `.mesh` order: FUN_002A8F50 builds the shader list that way and
        FUN_002A98C8 walks it. Sub-meshes draw in `lodgroup` order (FUN_002A7EF8). Walking the 39 road models' `.type` /
        `.mesh` files in that order, with the near and far node masks, leaves one material in the window:
        `ambient_emissive_brakelight` (a plain template; the class factory has no name for it). It is the shell's first
        material, before the body, in `va_civic_sh`, `va_cop_a`, `va_cop_s`, `va_explorer_sh`, `va_lifeguard_s` and
        `va_taxi_a` / `_d` / `_s`; `va_civic_sh`'s second brake block comes after the body. On the PS2 that block
        blends with As = 0 under ALWAYS with z write: it writes depth only, and the body drawn after it fails the z
        test there. Evaluated 2026-12-21.)
        (Resolved 2026-12-21: the pre-body window. (1) The exporter walks a `.type` model's parts and materials in the
        draw order above and gives a program-15 material drawn before the first `ambient_body` / `emissive_headlight`
        with no `basecolor` line its own key (`#vu15#prebody`, `Model.PreBody`, `extras.mc3.preBody`); a mesh is split
        into parts by runs of consecutive materials of one signature instead of by grouping, so `va_civic_sh`'s
        shell is three parts (pre-body brake block; body and undercarriage; second brake block) in `.mesh` order. Of
        the 42 `va_*` models exactly the eight above get one such key, and no other in-window material occurs (no
        warning). (2) The window car is picked each frame (`traffic::pre_body_car`): the drawn car with the latest
        list stamp, unless a loose part of a car before it in the list was drawn (each drawn part's draw writes
        0x80FFFFFF to the basecolor slot 0x70000098 at 0x22C7C4, after 0x22C568). `Renderer::set_pre_body` marks its
        nodes, and the draw binds an alternative group with mem 42 alpha 0 (`pre_body_params`) for those slots of a
        `pre_body` material. No new instance attribute (locations 14 / 15 are the AA1 edges'). (3) Within a pass-0x20
        model the batches already draw in primitive order whatever their pass (`GpuModel::ordered`), so the window car's
        depth-only block is drawn before its body and before its model's other cars; the PS2 draws it before every
        car, the port after the traffic models drawn before its model (the cross-model interim below). Unit tests
        `Signature_runs_keep_the_mesh_order`, `Traffic_pre_body_window_is_the_first_brake_block` (local data),
        `program_15_type_materials_carry_their_mem_42`, `pre_body_window_draws_at_mem_42_alpha_0`,
        `pre_body_window_is_the_first_drawn_car_unless_a_part_drew_before_it`. 18 of the 42 `va_*` models re-exported
        into out/engine (the mesh-order parts; local data). Goldens pass; against the previous build and export only
        `atlanta_drive_4s` differs, 14 px: 3 px (1 over 24) at x 984..987, y 366..367 from the mesh-order parts (old
        engine with the new export), and 11 px (all over 24, up to 146) at x 1061..1073, y 362..364, where the
        rightmost car ahead, the window car, loses its red lens texels: the body fails the z test there and what
        was drawn behind it shows through, as on the GS. Repeatable on a second run. Not compared with a running PS2
        game.)
        (Resolved 2026-12-21: the program-15 colour, a gap found the same day. VU program 15 (vu1.md "Colour and alpha,
        exactly", vu15.dis 0xB0..0xF7) writes ftoi0(min(S, 1) × mem 42) with alpha ftoi0(mem 42.w): S.w = 1 from mem
        31.w, and the +128 quad is only the bone weights. The port drew the traffic's three program-15 templates
        (`ambient_body`, `ambient_emissive_brakelight`, `lit_textured_damage_noHDR`) with the shells' vertex colours
        instead (cpv data near (0.5, 0.5, 0.5, 0)), so the brake lenses blended at As ≈ 0, i.e. not at all, and the
        bodies were not rig-lit. The exporter now marks them (`Model.Program15`, `extras.mc3.vu15` = mem 42 before the
        instance colour; the lenses and the undercarriage get a `#vu15` key, as `emissive_headlight` shares the shells'
        texture), the engine drops the vertex colour and draws ftoi0(min(rig, 1) × mem 42) through the GS modulate
        (scene.wgsl flags bit 2), and each drawn car takes its own rig +0x1A0 (`CityTraffic::instance_rigs`;
        `OBJECT_RIGS` 64 → 128). The 42 `va_*` models were re-exported into out/engine. Unit tests
        `Program_15_scale_is_mem_42_before_the_instance_colour`, `Traffic_program_15_materials_are_marked` (local data),
        `program_15_takes_no_vertex_colour`, `program_15_type_materials_carry_their_mem_42`. Goldens: against the same
        build with the previous export, only `atlanta_drive_4s` differs, 280 px (94 over 24) in x 972..1073, y 360..368:
        the three cars ahead show their red lens texels and rig-lit bodies; repeatable on a second run.
        `detroit_garage_street` fails the golden tolerance (mean 2.13) with and without this change and with the
        2026-12-13 export, so not from it. Not compared with a running PS2 game.)
        (Resolved 2026-12-21: the far node mask. A car at view depth 75 m or more without a trailer draws with
        +0x2C8 (0x22C484), from which FUN_0021F988 clears every `whl_l%d` / `whl_r%d` bone: on the PS2 a far car has no
        wheels. The port drew them at rest. The masks of every packed pool in the four `<city>_traffic.pck` files agree
        (`va_deliverytruck_a` +0x2C8 0xFFFFF0B). Ported as `far_hidden_nodes` / `posed_node`, traffic.md "Node masks".
        Unit tests `far_mask_leaves_out_every_tagged_wheel_bone`, `far_cars_draw_without_wheels`, and
        `a_model_without_a_packed_pool_gets_a_run_time_pool` on local data. The goldens pass. Against renders of the
        same build with the change reverted, only `atlanta_drive_4s` differs: 46 px in rows 366..371, where the three far
        cars ahead lose their wheels. That difference repeats exactly on a second run. Not compared with a running PS2 game.)
      - Multi-pass templates (`train.shadert` aside, which has Pass::Train) and states the engine has no pass for
        (another cutout reference, culled blends, AFAIL FB_ONLY, `add` / `sub` sets) keep the model's default pass
        (normal blend, alpha test GREATER 0x37). A scan of every exported `.glb`'s `extras.mc3.states` (2026-12-21:
        10 node lists, 15 material lists) found one shipped list without a pass: the four Tokyo shells' `ambient_body`
        (`va_bus_t`, `va_cargotruck_t`, `va_cop_t`, `va_taxi_t`: `[3, 0x10001], [4, 1], [5, 0], [9, 15]`); every
        other traffic, train and car list resolves. The remaining unmodelled states occur only in multi-pass templates.
        (Resolved 2026-12-21: (Cd − Cs)·As + Cs, the `ps2blend Cd Cs 0 As 0` that the template parser FUN_002B0AC0
        compiles to raw ALPHA 0x01, under ALWAYS with z write and no cull, resolves to `Pass::BaseColor`
        (`gs::RenderState::pass`; culled it stays the default pass, since BaseColor has no culled pipeline). Those shells
        have one vertex of alpha 1, so the exporter's `IsOpaque` left them out of the opaque part the other shells take
        to BaseColor. VU program 15 reads no vertex colour (traffic.md "Models"), so As is the base colour's alpha (the
        traffic fade, 0 = opaque), and the default pass's GREATER 0x37 test dropped the whole body. Unit tests
        `traffic_materials_resolve_over_the_pass_0x20_begin`. Before / after render: Tokyo midnight, 350Z at 60 frames,
        `--cam -190,40,88,1.57,-0.7`. The far bus drew only its wheels and lamps before and draws its painted body now.
        The eight goldens are pixel-identical with and without the change, because none shows a Tokyo shell. Not
        compared with a running PS2 game.)
        (Resolved 2026-12-21 for the traffic and the trains: of the templates their 42 `.type` files name, only
        `train.shadert` has a `nextpass` before `#else`, and it has `Pass::Train`. So no traffic or train material
        falls to the default pass for being multi-pass. The multi-pass templates of the other `.type` models
        (`checkpoint_arrow`, `cp_flaretop`, `colored_glass`, `default_shiny`, `flag_icon`, `rider_helmet_shiny`,
        `roar_shockwave`) are outside this note's traffic and train scope.)
      - Frame alpha: `colorwrite rgb` is modelled (`Batch::rgb_only`), and since 2026-12-21 the unblended passes'
        As (`train_people` / `train_inside`, `aa_trim` / `aa_chrome`, written as 1 before) and the folded car passes
        listed under GU-128. The `lit_textured` template masks alpha even under FB_ONLY (state 9 = 7).
        The other templates that write only alpha, or alpha last, were resolved 2026-12-21 under GU-128 (`car_decal_chrome`,
        the discs, `sprocket`, `default_shiny`, riders, trains, debris).
      - Order: the scene's passes as FUN_0024A810 runs them: pass 0x20 (after the city's additive and decal slots)
        the flagless props (slot 4), the traffic (slot 5) and the trains (slot 6) (`Renderer::set_pass_0x20`); pass
        0x40 the city's blend slot, then the props with `alpha` (slot 4); the cars' passes 0x100 and 0x400 (slot 10,
        models.md "Car draw sweeps") after them. The flare cards draw by their prop type's lod flags
        (2026-12-20: the export writes `card` / `cardalpha` / `cardreflect`): none with the flagless props in pass
        0x20, `alpha` with the `alpha` props after the city blend slot, `reflect` / `ground` before the additive slot
        (pass 2 and 4 are not told apart there); every card type in the data is `alpha`.
        (Resolved 2026-12-21: the non-city models' sites, models.md "Frame draw sites". The registry was read from the
        constructors and every shipped pack (slots 0..14 and their masks). Ported as `mc3_render::Site`: the studs in
        pass 8 slot 1 before the city's decal slots, the pedestrians in pass 8 slot 8 after them, each rider and its
        head after its bike's body in the pass-0x100 step (FUN_002E97A8 from 0x2FF1BC; `rider_order`, unit tested),
        the body chunks after the scene loop (0x511BB8), and the traffic parts in pass 0x20 at slot 5. The eight
        golden scenes are pixel-identical before and after, because none shows these models in an order-sensitive
        overlap. Not compared with a running PS2 game.)
        (Resolved 2026-12-21: the cars' pass 4 and 0x80 draws and the 0x100 / 0x400 slots. Pass 4 only queues
        reflection sprites, already in the game's order. Pass 0x80's FUN_001D7888 queues car +0x308 (FUN_001D6810)
        for slot 13's FUN_001D7690 / FUN_001D8698, after the colour filter (12) and before the sense of speed (14).
        That effect is not traced and not drawn (R-17 lead, shadows.md). As registered, no renderer but slot 10 has
        bit 0x100 or 0x400.)
        Resolved across traffic models: FUN_0022AEC8 body then parts by descending insertion stamp,
        including independently visible parts. The first brake block keeps the existing pre-body mask.
        The re-placed cast joins pass 8 slot 8 (0x45F6CC, 0x5CD718, peds.md).
        Within slot 8 the pedestrian types' order was traced 2026-12-22 (newest type first, FUN_0024B108) and cannot be
        seen: every pedestrian draws opaque with depth (models.md). Shield and Ice use the post-pickup list (GU-162).
      - Cars: the wheel models (tyre, rim, caliper: no sweep) draw unculled and batched by mesh before the body,
        not wheel by wheel through the sweeps with FUN_00304278's cull 2 (traced 2026-12-21: its eleventh argument is the
        constant 1 from FUN_002FD818 at 0x2FE700, so cull 2 always; the same flag skips a wheel's rim and caliper when
        its x row faces away from the camera, vu1.md "Rim level and spin blur". Ported 2026-12-21: the tyre, rim and
        brake parts take their resolved cull (`Scene::resolve_material_states`, `is_culled_part`; unit test, goldens
        unchanged). The exhaust tips too (FUN_00304278's first loop: copy 0 cull 2, the mirrored copy 1 cull 1, drawn by
        the engine as a winding-reversed copy with back faces culled, which keeps the same faces; `exhaust_tips::place`,
        its test checks the reversal). The rim / caliper skip was already ported under R-28,
        `Vehicle::cull_inner_rims`);
        the model +0xD4, drawn first, is the rear exhaust tip (drawn since 2026-12-20, with the same gap). A multi-pass template (no exported states)
        draws culled in the default pass whatever its passes' own `cull` (only `sprocket`, a bike template, sets one).
      - Cars: a material key whose shader instances disagree, or that mixes single- and multi-pass templates, keeps
        the default pass; carpaint (and its states' effect on the materials after it, none on any resolved pass) is
        R-11's.
      - Order: the markers' passes draw after the scene loop as the race's vt+0x118 does (0x511BF4), after the body
        chunks. The studs' slot is resolved above (pass 8 slot 1, no longer with the pickups). Resolved: debris in pass 8 slot 11,
        then the remaining pre-glow layers before markers and icons. Tested with synthetic interleaved
        models, layer routing and eight native goldens (models.md).
- [x] GU-124 City visibility interims (`cityvis.rs`, `PropGlows::meshes`, R-06; opened 2026-12-13): the PVS, its
      fallback and the props' mesh collection are ported (city.md "Visibility", glow.md "Prop light glows"), with
      these choices, closed 2026-12-20 with the last two traced (the changed images not compared with the PS2 game):
      - (Resolved 2026-12-20: the fallback radius's frame time. The race's 40 ms frames measure a hair above or below
        the slow threshold of 40, about half each, so without a cell list the radius shrinks from 1100 to 650 in
        1.5 s; the port had kept it. Seen on PCSX2 in the title screen's live city with the PVS switched off in memory;
        ported as `CityVis::advance`, unit tested. City.md "Visibility".)
      - (Resolved 2026-12-20: views 3 and 4 are PC only. The disc's split screen is one or two players, any other count
        asserts, so the PVS's two view slots are all the game needs.)
      - (Resolved 2026-12-20: nothing to port for the car's own occluder. FUN_002F6BF8 loads it at 0x2F7120 from
        `resources/vehicle/<car>/`, extension `occlude`, and the disc's only four `.occlude` files are the cities', so
        car model +0x70 stays 0 and FUN_002F6028 offers nothing.)
      - (Resolved 2026-12-20: the second list set, the car environment map's view, is ported with its draw:
        `cityvis::EnvView` / `env_mask`, `Renderer::set_env_mask`; city.md "Visibility", GU-126.)
      - (Resolved 2026-12-20: the props' distance fade is drawn. `Renderer::set_view_fades` carries each prop's base
        alpha per view: `Pass::Prop` multiplies by it, `Pass::PropDefault` takes the inverted one, so the last quarter
        of the fade dissolves the prop. This also corrected pass 0x20's state, see GU-29. Verified by the unit test
        `mesh_strength` and the goldens; not compared with a running PS2 game. The race props, their own models, are
        not masked or faded. The cards inside mixed meshes keep their own alpha as in the game: all 54 such types
        of the disc's prop libraries tint them, and all draw in pass 0x40.)
      - (Resolved 2026-12-20: the draw order. Each pass walks the visible placements, then the instances, then the
        props last to first, every object whole; the port drew mesh by mesh. `Renderer::set_view_order`, unit tested;
        before / after images differ only where palm fronds and foliage overlap. City.md "Visibility".)
- [x] GU-123 Loading-screen interims (`loadscreen.rs`, `Loading`, `App::begin_loading` / `draw_loading`, E-05;
      opened 2026-12-13, closed 2026-12-20; loading.md "Stream", "Pass rate", "Ported"):
      - Clip volume: the Music level is read once when the clip is made and the voice is in no group after that.
      - Clip stream: FUN_003A15C0's 0 / 0 are format flags, and the buffer wraps at its padded size, so the clip
        loops until it has faded out (it played once before). Unit-tested; not heard in a game run.
      - Pass rate: 2 vblanks a pass, measured on PCSX2 over a boot's three front-end loads. The race load was not
        measured (pad input), but it is the same thread and frame start.
      - Cruise: app state 2, so a type 2 load with a clip: the career's filler pack, the arcade's arcade pack.
        Checked live (`loadscreen_career_filler_s02`).
      - Kept city: states 1 and 2 kept or reloaded look the same, because every entry to app state 2 runs FUN_001A3AA8,
        which puts the props, windows and made parts back (FUN_003920C8) and resets traffic, peds and cops. Garage
        props in the port's city scene only cost a reload. The difference is load time alone.
- [x] GU-199 The wheel dimensions' greyed rows (Visual Shop, Wheels, the Dimensions menus; opened and closed 2026-12-22, found
      by the function audit). Sizes that do not fit are status `6`: FUN_0032A098 → FUN_00329430 → FUN_002C7478 → FUN_004AF9B0,
      with the rear limits and the suspension rule (customisation.md "Row statuses"). Verified by unit tests, a test that
      every four-wheeled car's factory wheels fit, and the 350Z's list in the running port (15" to 20"). Not compared
      with a live PS2 list.
- [x] GU-186 A scared walker's head turn (X-11, `peds::HeadTurn`; opened and closed 2026-12-22, found while tracing
      FUN_004607E8): an alert walker, or one beside a stopped car, within 14 m turns its head to the player's car. Traced, ported and
      read live (peds.md "Head turn"); test `a_scared_head_turns_to_the_car`. Not compared as images.
- [ ] GU-187 Function audit, ported part (opened 2026-12-22; `docs/function-coverage.md`, `docs/engine/functions.csv`): every
      function of the executable was decompiled and given a verdict. Many "ported" and "replaced" verdicts rest on the
      function's purpose and callers, not on a line-by-line comparison. Missing behaviour found and ported: intersection
      overrides and per-road race densities / closed roads (roadgraph.md, race.md), finished racers stopping, AI grip and
      `CarAiInfo` (opponent-ai.md), the climb limit FUN_001BBB80, the light trails' speed factor FUN_005124B8, HUD-coloured
      textures, the map ring's warnings and team colours, tag's distance discs, the split-screen mirror (hud.md, race.md), a
      bump counting as a flash (FUN_003E73C8) and flattened normals between traffic cars (FUN_00227E78). Unit-tested in
      part; the HUD colour agrees with a PCSX2 capture. With several players the trails keep the front end's factor 5
      (inference). Seen in renders: the tag discs and ring; finished circuit racers brake from 35 m/s to a stop. Golden
      renders: the four fly scenes pass; the four car scenes differ by the recoloured HUD, and the 4 s drive also by a few
      centimetres because the overrides change the traffic (isolated by switching them off). On the garage streets the exhaust
      tips also move by about a pixel: the engine vibration draws from the seed all cars share (DAT_006D5550), so other
      traffic shifts it (inferred from the code, not isolated). Joined with
      main (G-11) 2026-12-22: `atlanta_drive_4s` differs from the reference stored there because the cars settle before
      the start (GU-194) and a contact lowers the centre of mass (GU-198); with both switched off the car ends within 0.1 m
      of main's place. Eight whole races (`--race-check 600`) finish at least as many rivals as on main. Open: store
      the new references on merging; the rest was not compared with the running PS2 game.
- [x] GU-188 Menu input (opened and closed 2026-12-22): a held button repeats after 0.5 s, then every 0.15 s (FUN_004209E0,
      FUN_00421408), the left stick past 0.7 moves the cursor (FUN_00421798), and what is held while a menu opens counts
      (FUN_004210F0). `input::MenuRepeat`, frontend.md "Menu lists"; test `held_menu_buttons_repeat`; timing, stick and held
      buttons measured on PCSX2 in the pause menu.
- [x] GU-189 City cards and signs (opened and closed 2026-12-22): `city_flarebg` / `city_flarelightmap` cards turn about
      their Y axis to the camera, scroll out of step and are mirrored by position (FUN_005971C0; `card_model`);
      `city_texanimation` signs change frame (FUN_00597958; `CityMotion::Frames`). Corrects GU-31 / F-34 / R-09, which gave
      these classes the car's shaders or called the signs unused. City.md "Turning cards". Seen in Atlanta renders before and
      after; not compared with the PS2 picture. The city models must be exported again (`mc3de world`): older exports draw as
      before. Tests `an_animated_sign_steps_through_its_frames`, `City_signs_and_cards_carry_their_motion`.
- [x] GU-190 `trythisathome`, the burning rider (opened and closed 2026-12-22): fire, sparks, smoke and the light on the
      smoke (FUN_002EFD98, FUN_001D9BD8; particles.md "Damaged-engine smoke", `exhaust::EngineSmoke`). Its loop has no sample
      in any car pack, so the game plays nothing (audio.md). Test `engine_smoke_counts_by_the_fire_radius`; seen on a Ducati
      standing, riding and stopped; not compared with the PS2 picture. Two faults found on the way:
      - Riders were not drawn since 7b23ab3e (GU-125): the car-body step lacked the opaque pass. Fixed and seen on two bikes.
      - 52 of the 94 vehicles, every two-wheeler among them, never smoked when damaged, because the export looked the smoke
        bones up by name and not in the pack's table. Test `Every_car_has_two_engine_smoke_bones`. The car models must be
        exported again (`mc3de setup`); older exports stay without smoke and fire on those vehicles.
- [x] GU-191 Powerups (opened and closed 2026-12-22): the active one's two lightning arcs and its small icon where the
      car's previous effect ended (FUN_002F1F18, FUN_002F39B8) and the ended one's shrinking icon (FUN_002F29F8).
      Abilities.md "An active effect's arcs and an ended one's icon". Test `an_effect_draws_arcs_and_leaves_its_icon`;
      the arcs seen in a run, not compared with the PS2's picture. Viewing it showed the HUD arrow missing since
      b60f337b coloured its texture: it draws with blending off (FUN_0052EBF0 is PRMODE's ABE), as PCSX2 shows.
- [x] GU-192 Car paint map (opened 2026-12-22 by the function audit, closed 2026-12-22 by fa7151dc): the reflection
      blended in before the trim (FUN_00303880, `paint.wgsl`) and the key light's spot (FUN_002CD848, `direction_spot`), for
      every car. Checked by reading the code against both functions; that commit compared the garage view with the PS2's
      software frame.
- [x] GU-193 The player's headlight cone (opened and closed 2026-12-22; FUN_001D7888, FUN_001D7690, FUN_001D8698; R-12): it
      lights the road ahead, as PCSX2 shows with its flag on and off. Glow.md "Headlight cone". Tests in `headlight_cone.rs`,
      `headlight.rs` and `Every_car_has_the_same_headlight_cone`; the mask's shape, steps and strength compared with the
      PS2's GS memory. The cars must be exported again (`mc3de setup`); older exports draw no cone.
- [x] GU-194 Texture detail bias (opened and closed 2026-12-22; FUN_002B64D0, FUN_002B8718): −3.5 with one player, 0.5 in
      split screen, added to every city-class texture's TEX1 K. The PS2 look (R-23) used the stored −4, so it went to
      blurrier levels from 23 m; now K = −7.5 / −3.5 as a PCSX2 save's bound TEX1 shows, the vehicle classes with their own
      register packets keeping −4. The enhanced look keeps the GPU's choice (PC-only). Tex.md "Detail bias". Test
      `the_detail_bias_keeps_textures_sharp_for_one_player`.
- [x] GU-195 Break parts and props (opened and closed 2026-12-22): impact and bounce sounds (FUN_0038B2E0, FUN_0038B510), a
      knocked prop's pitch by force (FUN_00388678), the oldest part beyond 200 m freed (FUN_00394190). City.md "Loose parts'
      sounds and range". Test `a_broken_part_clatters_three_times_and_is_freed_far_away`; not listened to in a run.
- [x] GU-196 Small screen effects (opened and closed 2026-12-22): scroll arrows on long lists (FUN_0058AB58; seen on the
      controller settings' list), the career map picture's 0.5 s fade (FUN_00290428, FUN_00277CA0) and the 0.5 s music fade
      when leaving a race (FUN_001AD3F8, FUN_001A5048). Frontend.md "Menu lists", audio.md. Tests
      `scroll_arrows_stand_where_rows_are_hidden`, `the_music_fades_when_a_race_is_left`; the picture's fade was traced and
      not seen in a run.
- [x] GU-197 Garage remainder (opened and closed 2026-12-22): the Hud menu's colour preview, speedometer and clock
      (FUN_00323B20, FUN_003388D8; seen in renders), the rider confirmation text CF_Use_Rider (FUN_00335CA0), the song title in
      the garage's music widget (FUN_00335BC8), `CityUnlocked` (FUN_0032FF68), `CurrentTaillight` (FUN_003302D0) and
      ColorShift_reward also opening Pearlescent (FUN_00329128). Customisation.md "The Hud menu's preview". The texts,
      title and movie values were not seen on screen. Closed earlier by fa7151dc: the other paint type locks, the help
      texts and the plate Letters row.
- [x] GU-200 Second pass of the function audit (opened and closed 2026-12-22): the port's own notes, unread fields and
      uncalled code against the executable. Ported or corrected:
      - Opponents: air control sticks, stunts, wheelies and tucks, riders thrown by a hard slide, the give-up reset's nitro
        (opponent-ai.md, vehicle-arcade.md); powerup teams; the turbo's shake and sounds; Stealth against cops, map and mirror.
      - Race: checkpoint sound, finished message and immediate results (race.md); the hold while the cars settle; the held
        powerup given back on the finishing grid; nitro topped up on each lap; the career autocross's early end; the one-shot
        race's announcement, its place on the map as the destination and its wait while another is chosen; the cops' respawn
        ahead of the chosen destination; the statistics gNIT, gSST, gBRN, gHOP, gHPR, gm2W, gZON, gAGR, gROR.
      - Garage: the shown car takes the highlighted brakes; an upgrade's description under the manufacturer's box
        (customisation.md); the front-end camera's `FRONT_END_TRANSITION`.
      - Drawing: right-hand brake discs, missing on every four-wheeled car (car-definition.md); a bike's brake ring fades in
        with heat (vu1.md); hookman map icons; the chase camera over fluid.
      - Sound: a moving pan keeps its polarity (audio.md); the vehicles a race places have their engine, horn, skid and impact
        voices, and the police cars, ambulances and fire trucks among them share a siren (traffic.md).
      Verified by unit tests; against PCSX2 pictures for the discs, the ring and the brake menu with a purchase, and
      its memory for the siren. The
      opponents' stunts, the race messages and sounds and the pan were not compared live. The brake models need the shared
      data's `rims` export run again.
- [x] GU-198 Unsettled functions (closed 2026-12-22): FUN_002DCF20 lowers the centre of mass on every contact (caller
      found and rule measured in PCSX2, vehicle-physics.md), FUN_001A3D50 settles the cars for 60 steps at session start,
      FUN_0031A308 keeps or drops a user race on returning to the front end (frontend.md; unit tests only, not driven
      through the menus). Buoyancy (FUN_0030C6B8, FUN_0030C638, FUN_0030C668 and FUN_002635C8) came with G-11's work on
      main (`carsim/buoyancy.rs`, vehicle-physics.md "Fluid", compared on PCSX2 there) and was read against the functions
      again when the branches were joined. It needs the cars' `Fluid` block from a new `mc3de audio` export.
- [x] GU-122 Instant Replay interims (`replay.rs`, `Game::run_frame`, `App::start_replay` / `replay_update`, X-22;
      opened 2026-12-13, closed 2026-12-22: every point below is resolved, or PC-only and marked so): the recorder, the stream, the playback, its controls, menus and ends are ported
      (replay.md "Ported"), with these interim choices:
      - Inputs:
        - The controls are quantised from the engine's `Controls` (`replay::write_controls`). Stick X is written as 0,
          because the port's steering is the stick and is written as the steer byte. Nitro held is bit 0x8 and
          hydraulics held is bit 0x8000.
        - The engine-only inputs pass through live while recording and are not in the stream: camera, music and the AI driver.
          Traced 2026-12-21: the game has no reset input. Its car resets are all automatic and replay with the
          simulation: the wreck / wipeout recovery FUN_002C35F8, the stuck watch's drop (0x512474), the lost hookman
          follow FUN_003E7B08 and the grid return FUN_003E1F88 (camera.md "Reset flash"); the controller record
          (FUN_0050F2C8, C+0x28 flags) has no reset bit. The R key (`input.rs`, `Controls::reset`, vehicle.rs
          `Car::update`) is PC-only. Resolved 2026-12-21 (Kieran's call: record it): the
          reset is recorded in the action flags' top bit `replay::flags::RESET_PC` = 0x80000000 (PC-only; the game's
          C+0x28 bits are 0x1..0x800000) and replays. `--replay-check 1200` now presses R at frame 700 and stays exact
          (no desync, zero drift); with the bit not recorded it desyncs at frame 719.
        - The keyboard drives the replay with POPUP_SELECT as Cross and POPUP_BACK as Triangle. Circle and Square
          are pad-only.
      - Seeds and reload:
        - The game restores only the recorded simulation seed (+0x08) and reloads the race world with
          FUN_001A6798(app, 0). The port reloads the game (`Game::load`, the city kept, E-05) behind that load's
          race loading screen (type 2).
          Because the engine's load draws on both seeds, the reload first restores the simulation and `rand()`
          seeds (DAT_006D5550 / DAT_006D5558) that the recorded load started from (`replay::Seeds`). It then puts
          back the recorded seed after its own seed step.
        - (Resolved 2026-12-20: the reload builds the race from the career's current state, as the game's does. An R*
          logo's bit is set in the profile when it is collected (FUN_004C9468), and every build of the race world
          disables a logo whose bit is set (vt+0x50 FUN_00397CB8), so the game's reload FUN_001A6798 leaves it out of
          the replay too; race.md "R* logos".)
      - Audio: the determinism checks run muted. The engine sounds' draws on DAT_006D5550 while unmuted are not
        checked for an effect on the simulation. Narrowed 2026-12-21: `--replay-check` is headless (`Game` only) and
        builds no engine sounds, so running it unmuted (done: atlanta autocross, 900 frames, in sync) proves nothing.
        The draws are made on the main thread by `sound.rs` `EngineSound::update` (the voice sets' updates through
        the shared `Lcg`, engine_sound.rs `VehicleEngineSound::update`), driven by the drive state and the frame's
        `dt`; the drive state replays exactly, so the open question is whether the sound's `dt` in playback is the
        recorded step or the real frame time (a different draw count would shift the seed the car simulation also
        draws from). Answered from the code the same day: the app passes the
        sound the wall-clock frame time (`App::update`, `let dt = (now - self.last)…min(0.1)`), live and in playback.
        The voice sets draw once per update (engine_sound.rs: the RPM warble, modes 1 / 2, and each layer's volume
        warble when its volume is not 0), so the count follows the rendered frames (one per replay packet) but the
        volume draws depend on `dt`-smoothed values; a playback at a different frame rate can draw a different number
        of times and shift the seed the car simulation shares. Traced: the game's vehAudio update FUN_002D0CF8
        (the caller of FUN_002D14B8) reads its step from DAT_00618E20, the world step (0x2D0D94), which the replay
        reproduces. Ported the same day: the car sounds (the player's, the AI's and
        the other local players') now take the frame's world step (`Game::stepped` / `step`, the recorded step in
        playback; a frame without a tick keeps the frame time), so their draws follow the replayed steps. (Resolved 2026-12-22, recorded and replayed in the app with the
        sounds running at volume 0: two faults showed, both fixed. The car sounds were not rebuilt by a race load
        (audio.md, `GameAudio::cars_loaded`), and the walkers' gate read the camera instead of the nearest player's car
        (peds.md "Avoidance", activity level). 16 random 20 s drives in the San Diego CTF race then replayed with no
        desync, against 5 of 24 failing before. Nine PCSX2 replays had none either.)
      - (Resolved 2026-12-22: frame rate. The engine records one packet per rendered frame, so the 128 KiB filled
        sooner than on the PS2, which writes one each 0.04 s (read live: the step DAT_00618E20 at its cap DAT_00618E34).
        PC-only: the capacity now grows with the frame rate (`Recorder::stretch`), so the stream lasts as long as the
        game's; the cap still drops silently.)
      - (Resolved 2026-12-20: race end. FUN_003ECB40 case 6 offline (DAT_00619D5C +0x10 < 0; ≥ 0 is online) calls
        FUN_001BAEC8 every frame from 3.1 s while the pause manager is in state 3 and not paused (+9), so the replay
        ends there; the timer keeps counting, but the end opens the menu and pauses. The port holds the clock in
        state 6 at 3.1 s and ends the replay the same frame, which looks the same.)
      - Menu:
        - (Resolved 2026-12-20: the ended menu keeps the `Replay` heading in the game too. FUN_00339020, called with
          the `EndReplay` label, is an empty function (0x339020 `jr ra`), so nothing changes the heading.)
        - (Resolved 2026-12-20: the help text's front end +0xD8 == 1 is "no screen up": the screen switch
          FUN_00339D58 maps screen 1 to no menu object (its default case), as the port takes it; the font R+0x3C is
          `smallspace` (FUN_002BB830(0x63B933), replay.md), which the port uses.)
      - Director (replay.md §4):
        - (Resolved 2026-12-20: DAT_0061B1EC counts the selectors built in the session, one per player at every
          race load including the replay's reload (FUN_0051D070 0x51D1E0; nothing counts down), and DAT_0061B1F0 is 1
          in the executable's data and only cleared when an orbit starts (0x51DC84). `replay::SELECTORS` /
          `ORBIT_FLAG` carry both across loads; from the fifth selector on, an orbit is allowed at every reset
          until the first orbit of the session.)
        - The director is reset at the replay start (the reload's race reset) and, since 2026-12-20, at player 1's
          wreck and wipeout recovery (`Game::replay_director_reset`, live and replayed, with its `rand()` draws;
          `--replay-check 3000` still exact), and at the finishing grid, where the player's reset FUN_00513758 runs
          FUN_005173C0 outside app states 5 / 7 (0x5138F8; `place_on_finishing_grid`). The grid return FUN_003E1F88
          is a network path only (camera.md). The player reset's other work runs there too (the trip flush, the
          crumb, the ability component, both time warpers, the time scale, the reset flash stopped by FUN_001C69F0 on
          +0x90, and the view's precipitation re-armed by FUN_005688D0 on +0x88: its first-draw byte +0x88 = 1,
          `Snow::first`, weather.md). The HUD reset (+0x70, FUN_00272690) runs there too, as the port's cruise lost-hookman reset does (splashes, bar loops,
          map zoom). Car +0x184 +0x4C = 1 needs nothing: a byte of the slipstream turbo object, 1 from its constructor
          (0x2E0804) and this reset (0x513988), written by the director's shots (FUN_00509160 0x5093B8: 1 in shot
          modes 4 / 5, else 0; 0x50A534) and its reset (0x51EA24: 0 in state 3). No reader was found (not in the
          turbo's own functions FUN_002E08B0 / 0B20 / 0CA8 / 12D8 / 12F0 / 14D0 / 1560, nor through any car +0x184
          load), so it has no effect to port. (The director's car flag FUN_00263588 is another bit: +0x0C bit 0.)
        - The level queries are Rapier's (`ReplayLevel`), the player chassis skipped where the game skips the car.
          (Resolved 2026-12-21: the object lists and type masks are modelled, `ReplayLevel::seen`. The probe mask
          DAT_0061B1A8 = 0x110C on the lists DAT_0061B1AC = 0xB serves the sweeps FUN_0050A9F8 / FUN_0050AA30, the
          finish shot FUN_0051DD38 and the embed test FUN_0051E540: the city, the static props over 1 m (0x910), the
          racers (8 / 4) and the physical traffic (0x1280; not a hitched 18-wheeler, typed 1, nor a static car, in the
          inactive list). The visibility segments FUN_0051EAB8 (0x500, lists 5): the city, the 0x910 props and the
          movable props at rest (0x400). The orbit's clear test FUN_00520438 (0x100, lists 9, 0x5204DC): the city and
          the 0x910 props. The sweeps now meet the racers, which the old `exclude_dynamic` sweep missed.) The crash
          ragdoll counts in none, as traced: its archetype is typed 0x2000 (FUN_002E5898, archetype +0x10;
          ragdoll.md "Collision"), which meets none of 0x110C, 0x500 and 0x100. The state-3 list (bit 3, level
          +0x60, per-cell head +4, count +0x5A) is empty in play, as the port has it: its only adder is vt+0x80
          FUN_004E3D98 (the only store of state 3 in the level code, 0x4E3E14), called only from the re-grid
          FUN_002C1268 (0x2C23C4), which re-adds the records already in that list (no direct call, both level
          vtables 0x6274B8 / 0x6346F8 share it; found by scanning every `lw r,128(vtable)` + `jalr r` after a vtable
          load, so a call through another path is not ruled out). A sphere hit's push-out uses the deepest contact.
        - (Resolved 2026-12-20: while the replay is paused the world step DAT_00618E20 keeps its last value, since
          App_UpdateWorld skips FUN_00433440 when the pause manager's +9 is set (0x1A37BC); the director now reads it
          so, where the port took 0, so the occluded time runs on while an orbit is paused.)
        - (Resolved 2026-12-20: signal state bit 0x20 is never set. The state setter FUN_00507EC0 only carries an old
          0x20 forward, its 19 callers pass 1, 2, 4 or 8, and every shipped signal's file state is 4.) The camera's fly-to (+0x12C) is never set
          in this path. (Resolved 2026-12-21: the bike rider's target averaging. FUN_00509AB0 0x509ADC..0x509BBC
          takes the shot camera's target +0x18..+0x20 from the car's matrix, then, with a rider (car +0x20), its
          crash ragdoll instance (rider +0x11C, stored only by the launch FUN_002EA4C0 at 0x2EA518 and cleared by the
          drop FUN_002EADE0 at 0x2EAE28), its pose (+0xB0, FUN_0058E470) and the camera's +0x111 (the shot's 30 m
          above flag) clear, averages it with the pose's first world matrix's translation (+8 → +0x24, the root
          bone): x and z the mean, y the mean of the car's and `max.s` of the two. The cut radius test, the look-at
          lift and the zoom (FUN_0050A7E8 reads +0x18) all follow. `replay::shot_target`, `Car::rider_root` (the
          root's channels 0..2 at the ragdoll's body as the rider is drawn); unit tested
          (`a_thrown_riders_point_pulls_the_target`). Not seen in a replay: the port has no bike in a recorded race
          to check against.) FUN_0050A970's
          side effects (2026-12-20): the traffic draw distance DAT_006B7BC4 = 200 + 150 · (75 − FOV) / 75 at every FOV
          change, back to 200 at each shot copy (0x509394) and the traffic reset, is ported (`ShotCamera::traffic_draw`
          → `Game::traffic_draw`); the traffic manager's squared distances +0x148..+0x154 (FUN_0021DDA8, scale
          2.5 − (75 − FOV) / 75, 1 at the reset FUN_00219D38) need nothing: they are not the update-level bands (FUN_0021B1E8 reads +0x158..+0x164,
          the same initial values), and no float load of +0x148..+0x154 in the traffic code (0x210000..0x23FFFF) is on
          the manager (the word loads at +0x148 there are the cars' physics bodies). The car +0x184 +0x4C
          byte has no reader (above).
        - (Resolved 2026-12-20: the shot camera's projection. It is a root camera (FUN_005A2690 → FUN_0031EC58: near
          0.5, far 600, aspect from the viewport) projected through FUN_0031EE38 → FUN_005311F0 like every camera,
          with the FOV vertical (tan(fov / 2) on y, × aspect on x; camera.md), which is what the port draws.)
- [x] GU-121 Wipeout camera interims (`wipeout.rs`, `Game::wipeout_update` / `local_wipeout_update`, X-17; opened
      2026-12-13): the wipeout camera (player +0x40, slot 16) is ported (camera.md "Wipeout camera"), with these
      interim choices:
      - Each switch builds a fresh tracker with the post-load approach rates (5 / 5) and yaw 0; the game reuses its one
        object, so its rates, smoothing state and the yaw a damaged-out switch left at π (ReverseOn 0 leaves the yaw
        as it is) carry over to the next switch.
      - A switch while another transition runs starts a new blend from the current camera, as the port's other
        switches do (FUN_0031F0D8's pending / reverse logic, FUN_00320050, is not modelled).
      - The collision sweep tests every collider but the car's own body, as for the chase cameras (the camera's mask
        +0x264 = 0x300 is not mapped), and the CollideHeight (0.2) goal probe of FUN_00592320 is not ported for any
        camera; byte +0x98 = 1 has no traced reader.
      - The hill-camera writes (+0x1B0 / +0x1B4 on slot 9 + index) that FUN_00515C80 skips while the car is wrecked
        are still computed each step for the camera blended from (`CameraInput::hill`).
      Closed 2026-12-20 from the exe (camera.md "Goal probe", "Collision masks", "Object reuse", FUN_0031EF80, "Camera
      switching and transitions"), for every player camera:
      - The state FUN_00591B50 leaves is kept per player and slot (`CameraState`); the first update copies the goal.
      - FUN_0031F0D8 / FUN_00320050's pending and reversed transitions (`camera::switch`).
      - The type mask 0x300 (`GROUP_CAMERA`), FUN_00593620's facing tests and the CollideHeight goal probe.
      - Byte +0x98 is `IgnoreTimeWarp`, read by FUN_0031EF80: the wipeout camera's smoothing and the transitions run on
        real time, as does every camera's collision pull.
      - The hill-camera terms stay as last written (`ChaseCamera::hill_add`).
      - Found on the way: the post-load FUN_00591B30 sets the near plane 0.5 and the first approach rates for the chase
        cameras too.
      Verified by unit tests and a muted run (chase cameras, a switch during a transition); the wipeout in play and the
      slow motion were not compared with the PS2 game.
- [x] GU-120 Cinematic camera and wreck camera reset interims (`cinematic.rs`, `Game::cinematic_update`,
      `Game::wreck_camera_reset`, X-17; opened 2026-12-13, closed 2026-12-20): the views, their set-up FUN_005213A8 and the triggers
      FUN_00517808 are ported (camera.md "Cinematic camera"), with these interim choices:
      - (Resolved 2026-12-20.) The two-wheelers' views run: Tuck from the aero's tucked drag, Wheelie / Nosie from the
        stunt state V +0x10, Turn and Reverse from C +0x20 / +0x24 and wheel 1 (W1). Checked on the
        999R (`--simulate`): Tuck and Turn watched, Wheelie starts; Nosie and Reverse not seen.
      - (Resolved 2026-12-20.) Air (5)'s probes pass the list mask 1, the static list (shadows.md): the port tests the
        city mesh and the static props only. FUN_003A2F50 is the zeroed result record, not a mask.
      - (Resolved by GU-121.) A start resumes the camera's saved state (`SLOT_CINEMATIC`), as the game's one object does.
      - (Resolved 2026-12-20.) Results (11) takes the yaw of the cinematic camera's own matrix relative to the car, the
        constructed identity (FUN_0031EC58) when it has never been the view.
      - (Resolved 2026-12-20.) The pause camera (player +0x60, `<class>_pause.camtrackcs`): the right stick turns a camera
        round the car while paused and on the results screens, L1 / R1 zoom, the menu hidden until a button press
        (camera.md "Pause camera").
      - (Resolved 2026-12-20.) CAM_PAN turns the Hydraulics view, AirRide's with LOOKBACK held, and the reverse and POV
        look-back views (FUN_00515C80; `ChaseCamera::pan`). The second time warper +0x2C8 is the explosion's, stopped
        at the finish. No trigger can hold while the pre-race camera is the view: state 2 has the input off and the
        car held (race.md).
      - (Resolved 2026-12-20.) Player +0x20, cut to in race states ≥ 9, is the finishing camera (FUN_00518878), ported
        (`Game::finishing_camera`).
      - (Resolved 2026-12-20.) The hint texts (FUN_00518650) and the pre-race skip they name (triangle or start, always
        in split-screen; race.md "State 2"), the reset flash (player +0x90), the camera reset after a wipeout, and the
        wreck camera circling behind Race Over after drowning (camera.md "Pause camera").
      - (Resolved 2026-12-20.) The team games' return to the grid FUN_003E1F88 runs only off +0x12C4, which nothing sets
        offline (M-04).
      - (Resolved 2026-12-20.) Local players 2..4 have the cinematic camera, the wipeout camera and the whole reset
        FUN_005173C0 (`Game::as_local`); the manager's vt+0x28 and the director's reset change nothing in the port.
      Verified: unit tests (triggers, set-up, pans, skip); in the port, live: the pause camera, results free look, the
      skip and hints, the flash, Race Over after drowning, and two players' wreck and results cameras. Not compared
      with the PS2 (it needs pad input).
- [x] GU-118 Pedestrian interims (F-21; opened 2026-12-13): the engine's pedestrians (`peds`, `load_peds`) spawn,
      despawn and animate as traced (peds.md "Spawning"), with these interim choices:
      - (Ported 2026-12-13, peds.md "Walking".) Walkers walk the mesh in the default reaction state 5 with the
        walk-mesh behaviour. (The reactions are ported, below.) (Resolved 2026-12-21: the pool's instance identity. FUN_00465868 resets the 50 instances in order (FUN_0045F350: one
        seed draw each for the idle time; the last pick −1) and pushes them on the free list, a stack (FUN_00465AF8 takes
        the last, FUN_00465BE8 appends), at the session start (0x1A3BDC) and the race-end reset. Neither the start
        FUN_0045F538 nor the leave FUN_0045F720 touches the timer object, the reaction object +0x168, +0x154 bit 1,
        +0x18D / +0x191 / +0x192 or the clip queue +0x08, so a reused instance keeps them: `Peds::pool` / `free`,
        `Instance::keep`. The return point is walker +0x38 with flag +0x44 bit 5 (FUN_004679E8):
        the walker start rewrites the point with the new position and keeps the flag, so `back` carries over as the
        spawn position. The walker's direction (resolved 2026-12-21): FUN_00467A28 writes the facing through walker
        +0x0C and stores nothing else, and FUN_00468140 turns only in states 5 / 5 towards the current target, so
        the port's `heading` is gone; the port also now returns +0x17C to 5 at a reaction's end (FUN_00461D10) and
        reset (FUN_00461760), which it had left at the last kind. The fence flag (resolved 2026-12-21) is ped +0xC4: 3 in a fence reaction, 8 otherwise; the only
        writes are the reset (0x45F514, 8), the refusal (0x4602A0, 8) and the reaction's clear (0x461180: 3 → the
        count DAT_006194A0 lowered, floored at 0, then 8), so it too carries over to a reused instance. The 3 is written
        through a pointer: FUN_00460168 passes &ped +0xC4 to FUN_00467138, the walk-mesh search, which stores the
        found polygon's kind (3 a fence, 4 an alcove), and FUN_004601E8 then reacts by it; a refusal sets 8, so
        +0xC4 is 3 exactly while an accepted fence reaction runs, as the port's flag.) the walker's avoidance FUN_004683F0
        is ported (`Peds::avoid`, peds.md "Avoidance") (resolved 2026-12-13: only for the active list's update window,
        +0x19A, peds.md "Update slices", with the list's append / swap-remove order) with these interims: (resolved 2026-12-21: the obstacle table's
        order, `peds::table_order`. FUN_00464E78 sets the query sphere (+0x6C.. player 0's car, +0x78 = 30, no margin,
        mask +0x68 = 0x0E) and FUN_004E68E8 / FUN_004E6A40 walk the grid cells of the box ± 30, z (+0x10A) outer and x
        (+0x108) inner, clamped; FUN_004E6608 runs each cell record (level +0xE8, 10 bytes, index ix · (nz + 1) + iz + 4,
        FUN_004E07F8) as active list A ([0], bit 1), inactive ([1], bit 2), static ([4], bit 0, not in the mask),
        state-3 ([2], bit 3, empty in play) and active list B ([3], bit 1). Every link is at the list's head
        (FUN_004E29B0, FUN_004E2E20, FUN_004E24D8), so a cell runs newest first. An object's cell is its bound's sphere
        centre +0x20 through the instance matrix (resolved 2026-12-21: FUN_004E0980 → FUN_0046BCD0 adds 32 to the
        bound pointer and loads the unaligned quad there, `mtsab a0, 0` / `qfsrv`, so not +0x2C; the matrix is the
        packed 4 × 3 at instance +0x10, position +0x34). The radius +0x38 goes to FUN_004E07F8 only for the edge test
        (cell 3 beyond the grid by more than it, else clamped), and the grid is the city's box ± 50, so it never
        applies to a prop. Verified on the San Diego race save state (`rival_icons.p2s`, 0:07 into the race): all 3,869
        listed objects sit in the cell of bound +0x20 (3,863 for +0x2C, 3,854 for the origin). The export now carries
        +0x20 as `centre` (`PropArchetype.Centre`); an older export falls back to the box's centre, which equals +0x20
        on 2,349 of the disc's 2,367 library archetypes. 50 m cells from floor(min / 50) · 50, so `props::level_cell`
        is the global floor. Load order (resolved 2026-12-21): the session start's re-grid FUN_002C1268 (0x1A3CF8, after
        the props' reset at 0x1A3C78) removes every level object, frees the records in order (so the free list's head
        is the last), sorts the objects by address (FUN_00431C70 with FUN_002C0E90: pointer, then +4, then the flag
        byte) and adds them again (inactive vt+0x88, static vt+0x84, active vt+0x78), so each inactive cell list runs
        from the highest address down. The library's instances lie in (class, index) order in all 72 `_props.pck`
        libraries on the disc (the library fixup FUN_00394240 walks classes 0..28 in element order), which is the
        export's order; in the save state 877 inactive cells run strictly descending, none ascending, and the 14 mixed
        ones are the free cell and cells with later traffic cars. The race props (FUN_003D6240 → FUN_00392068 →
        FUN_003939B0, stored at their line index in the manager's +8 list) were above the library in that state: one
        observation, taken as their allocation after it. The reset (resolved 2026-12-21): FUN_003920C8 runs the race
        props' list +8 forward (FUN_00393DF0), then the library +4 (FUN_00392C88: class lists 28 → 0, each from its
        last element), then frees the 16-part pool (FUN_00394010); race.md had +8 / +4 swapped. `Props::reset_all` /
        `reset_library` in that order. The props enter inactive through the reset FUN_00388318 (vt+0x88 FUN_004E39C8
        when not yet listed; else vt+0x54 FUN_004E6C88 → vt+0xEC FUN_004E6CE0 for an active one, then vt+0x28
        FUN_004E4A18 → FUN_004E48A0, re-linked only when its cell changed); an activation in the step (+9, vt+0x40
        FUN_004E9530 at each substep's start in FUN_004E9820) goes to list B; the step's end vt+0x44 FUN_004E7218 (the
        end of FUN_004F24E8) runs the active records in the array +0x98's order: a deferred sleep (+0x13) freed and
        inactive at its cell's head, a list-B record to A's head (FUN_004E27C0 + FUN_004E29B0), then FUN_004E4840
        re-links one whose cell changed. The array (resolved 2026-12-21, `props::Records`): FUN_004E29B0 appends a
        record's index when its bitmap bit (+0x9C) is clear; nothing removes it at the free (FUN_004E24D8 pushes the
        record on cell 0's free list, a stack that FUN_004E1EE0 pops); the iteration FUN_004E4B58, meeting a freed
        record (cell < 2), clears its bit and moves the last entry into its place. A tyre's push (FUN_004F1E88 from the
        car update) activates before the step, so straight into list A; a contact pair or blast (FUN_004EACC0) in it.
        Verified on the save state's array [95, 94, 93, 92, 91, 90, 87, 88, 85, 86, 83, 84] (six racers, then a
        newsstand's parts after three breaks, the free head 89), which the model reproduces (unit test). Break parts
        (resolved 2026-12-21): FUN_003889D0 → FUN_004DF788 adds each part with vt+0x78 in the part order (list B in the
        step), then the parent leaves (vt+0x1C FUN_004E2210 → vt+0x20 FUN_004E2288); each part takes an entry of the
        library's 16-part pool (FUN_00394078), recycling the oldest in use when full (FUN_003940F8 → FUN_0038B5F0:
        unfiled and removed with vt+0x20), shared by the city and race props. The window hand-back (resolved
        2026-12-21): the tail of FUN_003889D0 for a kind-3 archetype with +0x92 = 1 sets +0x2F = 2, clears +8 bit 7 and
        calls vt+0x20 FUN_004E2288, a removal (record freed at once, state 6, id −1), not an inactive link: the window
        is out of the level until the reset adds it again (vt+0x88); the port had kept it as an inactive collider. The
        disabled path (FUN_00388FB0, no player within 150 m) leaves the level too (vt+0x1C). The ped update (resolved
        2026-12-21): FUN_001A3784 runs the world step at 0x1A38C8 and the pedestrians (FUN_001A3670 → FUN_0045E880 →
        FUN_00465060) at 0x1A399C after it, so the query runs outside the step and list B is empty, as the port has
        it. The traffic's records (resolved 2026-12-21, `TrafficBodies` / `PartBodies` on the props' level): a car made
        physical (FUN_00229C78) takes its cab's record (FUN_00217BC8, or FUN_00217F00 for an 18-wheeler's cab) and then
        its trailer's (FUN_00218380, which first adds the trailer's phInst inactive, vt+0x88), each through vt+0xD0(…,
        vehicle, 1) → vt+0x104 FUN_004E6DD8, which stores the last argument at record +0x12; FUN_004E6CE0 refuses an
        in-step deactivation of a +0x12 record (it returns 0), so a vehicle's record is never deferred. The vehicles
        come from a pool of 16 (FUN_00218F68, the packed pool's fixup FUN_002193A0 at 0x21E184; FUN_0021C160 →
        FUN_00219110 takes the free head): with none free the car stays static and takes no record, and an 18-wheeler
        short of a trailer vehicle gives the cab's back (FUN_0021C180); the port had no limit (`traffic_body::VEHICLES`).
        The return to the graph (FUN_00229FC8 from the tick FUN_00226FD8, in the traffic's update FUN_0021C4A0 →
        FUN_0021C240 → FUN_0022E8C8 → FUN_0022EBA0, which App_UpdateWorld FUN_001A3780 runs after the world,
        FUN_004F2630) frees the cab's record with vt+0x54 (FUN_00217E90) and removes the trailer's object with vt+0x20
        (FUN_002187D8), outside the step; the port's tick runs before its step's end, so those frees wait for it
        (`Records::leave_after_step`). A car leaving the world (FUN_00223DA0, also the traffic's update) frees its loose
        parts' records (vt+0x54, slot order), then its vehicles' (`PartEvent::Release` / `Left`, done before the next
        substep's start). A loose part takes a record when thrown (FUN_00228B90: vt+0xD0(…, 0, 0)) or woken by a contact
        (FUN_004EB558 → vt+0x60 FUN_004DF310 → vt+0x104, +0x12 clear) and gives it back as a prop does. A deactivated
        record in the step (resolved 2026-12-21): FUN_004EB558 first looks the object's active record up
        (FUN_004E0098: state 1 or 5) and treats a found one as active, and vt+0xD0 FUN_004E71B0 acts only on states 2 /
        3, so nothing reactivates a deferred record; the sleep pass (FUN_004E9820, after vt+0x40) only sets +0x13, the
        record stays in the solve unintegrated (its sleep state 2; the integration loop takes state 1 or no sleep
        object) and the step's end frees it. The port had made the body inactive at once and let a hit reactivate it
        (`undefer`, gone): now it stays frozen and active until `Props::settle_with` / `PartBodies::ended`. FUN_004E7218
        moves a state-5 record to list A without reading +0x13, so one deferred in the step it entered is freed at the
        next step's end (`a_record_deferred_in_list_b_is_freed_at_the_next_step_end`). The break part pool (resolved
        2026-12-21): FUN_00394010 links the 16 entries into the free list in index order; FUN_00394078 takes the free
        head (with none, FUN_003940F8 recycles the used list's head, the oldest), FUN_003940F8 appends a freed entry to
        the free tail, and FUN_0038B760 makes all of a prop's parts (so a recycled part's record is freed, vt+0x20 in
        FUN_0038B5F0) before FUN_004DF788 adds any to the level; the port had freed the recycled record after the new
        parts entered. The table keeps the entry's phInst (entry +0x20), so a recycled entry reads its new part
        (`props::part_entry_id`). An entry a reset frees (FUN_00388318 → FUN_0038B7F0, e.g. a knocked traffic light, class 10
        `a_prop_trafltsngl_01x` / `a_prop_trafltdbl_01x`, all 323 Atlanta instances with break parts, put back by a
        signal reset FUN_00507D58 mid-race with no pedestrian reset) has its archetype released (FUN_0038B5F0 → FUN_004DEF50(entry +0x20, 0)): FUN_00468D60 would
        read the bound pointer at address 0x0C, which holds 0x3C1A8001 (a `lui k0, 0x8001` of the kernel's TLB-refill
        handler, read with PINE on the San Diego save state), and then load the box floats from 0x3C1A8009.., odd
        and unmapped addresses: an address error on the EE. The full resets do not reach it (0x1A3AA8 resets the pedestrians and their
        table at 0x1A3BDC; the outros 0x3DF2B8 / 0x3DF7B0 after the props, 0x3DF348 / 0x3DF884; the port's
        `reset_props` / `reset_peds` likewise). The port leaves such a record out of the walker's view (PC-only; the
        game would fault). A member's "lower
        address" test (member ≤ own + 4, which skips the facing test for moving members) compares pedestrians by pool
        instance (exact since 2026-12-21) and counts the cars, traffic and trains as higher (resolved 2026-12-21, an
        inference from the load order checked on one state: the instances lie in `<city>_peds.pck`'s image, loaded
        by FUN_001BDB10 at 0x1BDC24 before `<city>_traffic.pck` at 0x1BDDF4 / 0x1BDE14, whose image holds the traffic
        cars and the train manager, and the race's racers load later; in the San Diego save state the object grid
        DAT_0061B164 holds the 50 pedestrian entries at 0x013698E4..0x0136E884, the 6 train segments at
        0x0167FF04..0x01680624, 116 traffic cars at 0x016C8CA0..0x017181D0, 5 opponents at 0x017C0800..0x017C19C0 and the
        player at 0x0199AF90); (resolved 2026-12-21: a broken, disabled or handed-back prop stays in a table that took
        it until the next refill, as the game keeps the object pointer: the table holds the props' identities and reads
        each where it is, `TableProp::listed` keeping it out of a refill); (resolved: a walker idled by a failed
        detour stays idle until a restart, as in the game: FUN_0045FD20 never changes the timer mode, and its only
        walk-clip callers are the reaction slots FUN_00461BC0 (0x461BCC), the reaction end FUN_00461698 (0x4616B8, skipped
        once after the hurry +0x192), the idle-mode timer (0x463D80, mode 0) and the avoidance's queued walk (0x468D20),
        all ported). Reactions, traced
        and ported 2026-12-13 (`peds::Threat` / `React`, `Peds::respond`): FUN_00460F20 skips an instance with +0x154 bit 0, runs the timer object's perception
        FUN_004638C8 (ped +0xE0: +0x00 idle mode, +0x04 perception, +0x08 the ped, +0x0C time, +0x10 the last pick) into a
        stimulus {+0x00 clip slot or −1, +0x04 "none" flag, +0x08 vec3, +0x14 vec3, +0x20 fired, +0x21 timed out, +0x24
        wanted state (5), +0x28 flag, +0x29 cleared}, then picks the reaction state +0x17C and calls the state's handler
        through the instance's handler table (+0x28 / +0x2A / +0x2C). Perception: 2 (alert) becomes 3; 3 evaluates the
        threat list (FUN_00464438 → FUN_00464540 picks a record, FUN_0046A1A0 tests it): no threat → 4; a threat sets the
        wanted state and a clip by its kind (0 → DAT_00619820, 1 → DAT_00619818, 2 → DAT_00619810[rand % 2], 3 →
        DAT_00619828, 4 → DAT_00619830[rand % 4, not the last pick] while its time runs, each drawing the seed once); 4
        waits until no threat is within DAT_00619808 (FUN_004644A0), then clears and returns to 1 with a new time. Alert
        (FUN_00463DD0: mode 2 unless 3) comes only from FUN_00460330 ← FUN_004643A0 (FUN_0046A1A0 passes for that ped) ←
        FUN_00464298, which walks the 3 × 3 grid cells round a threat (FUN_004FF5B0 along its velocity when its speed +4 >
        0) for type-4 members (pedestrians). The threat records (0x3C bytes, ped root list built by FUN_00464040 per
        player of DAT_0061B1E0 +0x28): speed +0x04 (the car's +0xB0), +0x38 / +0x39 / +0x3A (two-wheeler, FUN_002C31D8) /
        +0x3B flags, the car +0x0C, its velocity +0x14..; FUN_0046A1A0 ranges from DAT_00619854.. lerped by (mph − 50) /
        80. So pedestrians react to the players' cars only. FUN_0046A1A0(threat, ped, out) (traced): out = {+0x00 / +0x04 time
        to reach, +0x08 time, +0x0C escape vector, +0x18 −offset, +0x24 kind, +0x28 side}; offset = ped − car on x / z
        only; widths w = 0.6 / 0.2 (DAT_00619864 / 68, the latter for two-wheelers +0x3A), w' = 1.2 / 0.5 (6C / 70); with
        k = clamp((speed · 2.2369 − 50) / 80, 0, 1) (+0x3B clear; else k's start values) the ranges R = 25 → 70
        (54 / 5C), r1 = 10 → 70 (58 / 60), r2 = 7 → 12 (7C / 80); beyond R → none. side = (offset.z · dir.x − offset.x ·
        dir.z ≥ 0). A car slower than 0.001: within 8 m (74) and FUN_0045F938(ped) clear → kind 4 (escape = −offset),
        else none. Else along = offset · dir must be ≥ 0; lateral = offset − along · dir; time = |offset| / speed; escape
        = lateral (or, under 1 mm, dir turned ∓π/2 by side, FUN_00244950); +0x00 = +0x04 = |lateral| / speed; when
        |lateral| ≥ w' + (3.5 · w' − w') · +0x08 (DAT_00619878) or |offset| ≥ R: none if acos(along / |offset|) ≥ +0x00, or
        |offset| ≥ R; kind 3 (escape −offset) when |offset| ≥ r2, else kind 2. Otherwise kind 3 (escape −offset) when
        |offset| ≥ r1, else 0 when |lateral| < w + (3.5 · w − w) · +0x08, else 1 (w here, w' in the path test above:
        corrected 2026-12-13 from the decompile); kind 3 returns, a +0x39 threat
        returns, and a turning threat (+0x10 = 1 / 2) flips the escape by side and +0x38. FUN_00464040 (partly): one
        record per player with a car (+0x14) faster than 0.5 (+0xB0): +0x3A two-wheeler, +0x3B (player +0x11C = 0 and
        +0x118 = 3), +0x10 turn = 1 when +0x6C > 0.2 and +0xB0 ≥ 11, 2 when < −0.2 and ≥ 11, else 0; +0x39 from the
        player table +0x5BC; +0x38 = (car +4 → +0x14 → +0x14 = 0); the body velocity +0x40.. Clips (DAT_00619810..3C,
        anim slots): kind 0 → 13, 1 → 13, 2 → 16 / 14, 3 → 22, 4 → 20 / 21 / 18 / 19; DAT_00619808 = 8.5 m (calm-down
        range). FUN_00464040's tail: FUN_0046A088(π/8 (DAT_00619840), record, the car instance
        (FUN_0051B808), the body velocity, turn) sets +0x10 = turn, +0x14 = the velocity's x / z unit direction (y = 0),
        +0x04 = its x / z speed, +0x08 = 1 − min(|dir · the instance's z row (+0x18..+0x20)|, 1) (the slide), +0x0C the
        instance, +0x00 = π/8 clamped to 0.349..π (DAT_0061984C / 50), then FUN_00464298 alerts the pedestrians round it.
        FUN_00464540: the record whose car is nearest the ped (from DAT_006674E0, index 0 when none is nearer).
        FUN_0045F938: true when the ped's (x, z) is outside its walk-mesh polygon (FUN_00466A68), so a stopped car's
        kind 4 needs the ped inside it. The reaction state object (ped +0x168: +0x00 the ped, +0x04 → a clip slot per
        state (count u16 +0x08; 0x18 = none), +0x0C state, +0x10 a done flag, +0x14 the wanted state, +0x18 a vec3, +0x24 /
        +0x25 flags; FUN_00461760 resets: state and wanted 5, every slot 0x18, +0x10 = 1). Entering a state
        (FUN_00461B28): 0..3 skip forward past slots of 0x18 and play the slot (FUN_00461BC0); 4 / 5 play nothing. Each
        update (FUN_00461A98): 0 → 1 once FUN_0045FE90 (walker FUN_00467A80) passes or the walker is off a temporary
        target; 1 → 2 once the clip finishes (FUN_0045FEB0 → FUN_004637B0), snapping the facing to +0x18 first when +0x24
        is set (FUN_00467A28); 2 → 3 once +0x10 is set; 3 → 4 once the clip finishes; 4 → 5: +0x25 = 0, wanted 5, and
        FUN_00461698 (the walk again, FUN_0045FD20(ped, 0, 0), unless +0x192, which it clears; the walker resumes,
        FUN_00467F20). The handler (+0x28..+0x2C, a member-function pointer {s16 this delta, s16 vtable index (−1
        = plain), function}): the pack holds stale build-time values (0, −1, 0x53B040, not an entry); the instance fixup
        FUN_00461D88 (and the start, by +0xC0) sets it from DAT_0066739C = {0, −1, FUN_004610B0} for the walk-mesh
        instances (+0xC0 = 0) or DAT_006673A4 = {0, −1, FUN_00461198} for the point-list ones. FUN_004610B0(ped, dt,
        stimulus): a fired stimulus (+0x20) while the reaction state is 5 sets the wanted state +0x17C = the stimulus's
        +0x24 and runs FUN_00461260 (kinds 0..2), FUN_004615A0 (3) or FUN_00461630 (4, with dt); then a cleared stimulus
        (+0x29, perception back to 1) calls FUN_00461CA0(+0x168) and sets +0xC4 = 8 (from 3, DAT_006194A0 −1, not below
        0). Per kind (traced): FUN_00461CA0 sets the done flag +0x10. Kind 4 (FUN_00461630):
        +0x154 bit 1 set (the walker skipped), the facing to the stimulus's +0x08 (FUN_00467A28, no snap flag), slots
        (clip, 4) from state 1 (FUN_00461A30). Kind 3 (FUN_004615A0): with +0x191 and the walker's +0x44 bit 0, +0x192 = 1
        and slots (1, 1) with flag 1; else the facing to +0x08 and slots (clip, 0x18). Kinds 0..2 (FUN_00461260), unless
        the clip is already playing: a sound (FUN_001A4660(DAT_0061443C, 0x24, FUN_004B7248(), 0, female = type +0x48 =
        1)); FUN_00460168 (a point-list escape through the behaviour, FUN_00467138 / FUN_004601E8) may take over; else
        FUN_0045FED0 ray-tests (FUN_0045EF30, 0.1, DAT_006194BC / C0) from 1.5 m up along the escape and then its
        reverse for the clip's +4 length + 5 m: both blocked → FUN_00460118 (slots 11 / 12 / 12 via FUN_004619A0 at the
        point) and stop; otherwise the escape normalised, and by the clip's +10 flag either the facing to it (+0x18C =
        0) or +0x18C = 1, +0x180 = the escape, the facing to the stimulus's +0x14 and, without its +0x28 side flag, the
        next clip (+1); then +0x18D = 1 (the ground ray on) and slots (clip, 0x18) with flag 2. Helpers (traced): FUN_00461A30(sm, a, b, c) runs only
        in state 5: +0x10 = 0, the four slots = (2, a, b, c) (FUN_004617E0; animation slot indices), then state 1;
        FUN_004619A0(sm, point, a, b, c) likewise from state 0 after FUN_0045FE68(ped, point, 1) (a walker target). So
        kinds 0..2 play the reaction clip, skip state 2 (0x18) and play slot 2 once (state 3) before walking on; kind 4
        plays its clip, then slot 4 (idle) until the done flag (the threat gone), then slot 0 (the walk) once; kind 3
        plays its clip then the walk (or, in the +0x191 case, slot 1 twice); the blocked dive walks to the point
        (state 0 waits until within DAT_006194C4 = 0.55 m of the target on x / z, FUN_00467A80) then plays 11, 12, 12. A state
        plays its slot through FUN_00461BC0 = FUN_0045FD20(ped, slot, 0); a clip is finished (FUN_004637B0) when its
        frame count ≤ frame + rate. FUN_00467F20 (the walker resumes): arrive² 0.35, flags 1 (0x21 with bit 5, the
        target +0x38), bit 7 kept, the target pointer back to the main target and the direction and facing snapped to
        it. FUN_0045EF30(0.1, out, from, to, DAT_006194BC = 0x100, DAT_006194C0 = 0x0B): the
        level's swept probe (DAT_00619EEC +0x18 vt+0x6C, radius 0.1, type mask 0x100, list byte 0x0B) from → to; a hit
        counts unless the hit object's +0x2C ≤ 0.01 with the contact's +0x14 ≥ 0.001 (FUN_004DEFE8); out = the hit
        point, else the end. FUN_0045FE68(ped, point, 1) = FUN_00467AE8(walker, point, 1, 0): FUN_004679E8 (keeps the
        current target, flag 4) and a temporary target without the 0x40 keep-facing flag. The dive's +0x18C flag and +0x180
        escape vector are written (FUN_00461260, and +0x188 at 0x4613E8) but no load of +0x180..+0x18C exists in the
        pedestrian code (0x45C000..0x46AFFF, by disassembly), so the dive moves by its clip's root motion along the facing
        FUN_00461260 set. FUN_004679E8: with +0x44 bit 5 clear, sets it and saves the position at
        +0x38 (the return point FUN_00467F20 heads back to). FUN_00460168 (not a point list): the walk-mesh behaviour's
        FUN_00467138 finds the current polygon's portal edge nearest (FUN_0023A648, below DAT_006675D0) the escape
        whose polygon across has a kind FUN_00467328 accepts, then FUN_004601E8(ped, escape, kind, a, b) may take over the
        dive. The sound: audio event 0x24 (FUN_001A4660 → FUN_001A4C18 → FUN_001BA158 on the event manager's +0x10):
        when player 0's car speed (+0xB0) lies between DAT_00614504 = 10 and DAT_00614508 = 125 mph (× 0.44704), a speech line
        from the table at +0x38 (+4 above DAT_0061450C = 85 mph, +0x20 for a female pedestrian) through FUN_001BABF8 (not
        while +8 / +9 / +0x100, and only once the cooldown +0xF8 has passed 2.0; then reset). FUN_00467328 =
        FUN_005A0C68 (the across polygon's kind is 3 or 4, the closed kinds); DAT_006675D0 = FLT_MAX. FUN_004601E8(ped,
        escape, kind, a, b): kind 3 → rand % 101 < 31 or more than 3 already doing it (DAT_006194A0) → none, +0xC4 = 8;
        else DAT_006194A0 += 1 and slots 8 / 9 / 10; kind 4 → the walker's arrive² = DAT_0061949C (0) and slots 5 / 6 /
        7; both through FUN_00461808: the point on the edge a → b nearest the ped (FUN_00239DE8; a itself for a degenerate
        edge) must lie ahead along the escape (dot > 0) and within √DAT_006D9114 = 14 m (196, set at 0x461F78), then
        FUN_004619A0 walks there and plays the three slots. FUN_0023A648(a, ab, p) = the squared distance from p (the behaviour's +0x0C, the ped's
        position) to its nearest point on the segment a → a + ab (FUN_00239DE8), so FUN_00467138 takes the closed-kind
        portal edge nearest the pedestrian. The speech table (resolved 2026-12-13): FUN_001B95B8, at the speech set-up FUN_001B9778,
        builds the pickers from the format table 0x63B028 (`city/%s/ped/` + `ped_male_drastic`, `ped_male_high`,
        `ped_male_slight`, `ambient_hit`; `ped_female_drastic`, `ped_female_high`, `ped_female_slight`), each with a plain
        and a `_quick` picker (+4, suffix 0x63B730), male at +0x38, female at +0x58; event 0x24 reads only the drastic
        pair; no `_quick` playlist ships, so a failed load leaves that slot 0 and FUN_001BABF8 does nothing. The event is
        raised by the dive handler FUN_00461260 with the type's +0x48 == 1 (female: 1 on every `fped` type); FUN_001BABF8
        runs on channel 1 (+0xFC) with gap 2.0. Each picker is a random-line playlist (FUN_00209430 / FUN_00209270, the
        engine's `Playlist`) streaming `speech\<line>`. Ported as `GameAudio::ped_speech` (`Speech::ped`). Interims of the port: a local opponent's Zone flag is false (no gauge for it here) and +0xB0 is the engine's signed forward speed (resolved: FUN_00464040 makes a record
        for every player, its velocity zero at +0xB0 ≤ 0.5, so a stopped car is a kind 4 threat; +0x39 is the racer's +0x00
        finished flag through the race's +0x5BC list; +0x3B is the Zone ability active, player +0x11C = ability index 0 and
        +0x118 = state 3, abilities.md; +0x38 is the gear 0, reverse: sim +4 → transmission +0x14 → gear +0x14); (resolved: the alert's 3 × 3 cell block leans along a moving car's direction, FUN_004FF5B0: per axis c − 2..c
        below −0.5, c..c + 2 above 0.5, else centred; a stopped car's is centred, FUN_004FEF40); FUN_0045EF30 is a 0.1 m sphere swept through the city
        collision mesh (its list mask 0x0B: FUN_004E03B8 makes list i bit i, so lists 0 static, 1 active and 3 state-3;
        its type mask 0x100 is tested on the object definition's +0x10 type flags by FUN_004E4ED0, and props 0x402 / 0x2,
        cars 0xC and traffic 0x281 lack it while the level geometry has it, as the ground probe's mask 0x100 finds the
        ground; no other 0x100 object is known); the hit is the sphere's centre; resolved: a hit
        counts unless the surface material, FUN_004DEFE8 = the bound's vt+0x44 material or the default DAT_00618878, has
        elasticity +0x2C ≤ 0.01 and the contact normal's y +0x14 ≥ 0.001, ported on the collider's restitution) and FUN_0045F0A0's ground probe is the world's ray query (DAT_00619EEC +0x18 vt+0x60 =
        FUN_004E76D0) with list mask 1, the static list, and type mask 0x100: the city mesh, as ported; (resolved:
        the clip object's +4 float, read by FUN_0045FED0, is the root's 3-D travel first → last frame, 0 for untransformed
        clips: atlanta's packed values 1.785 / 2.949 / 3.458 / 4.271 / 0.753 / 0.415 … equal the ANI1 roots'); (resolved: FUN_0045FED0 probes the escape, then only when clear its
        reverse, and FUN_00460118 runs on a hit of either, at that hit; the clip slots are loaded at the packs' slot
        indices, `peds::SLOT_INDEX`, not the `.cal` row order); (resolved: the walker's +0x44 bit 0 is "heading for the main
        target", set at the start, 0x46783C, the return, 0x467D74, and the resume, 0x467F64, and cleared by a temporary
        target, FUN_00467AE8's mask −2; +0x191 is set on entering a kind 1 polygon, FUN_00466B10 at 0x466BBC, and cleared by the
        avoidance's idle stop, 0x468CD0, and a kind 4 reset; with it an alert plays the fast walk three times, +0x192,
        and the end skips the walk switch; the alert's FUN_00467A28 flag is 0, so it saves no return point; FUN_00460F20
        reads the timed-out flag +0x21: a fired, timed-out stimulus of the running kind +0x17C, or a fired one of lower
        kind while a kind ≥ 3 reaction runs, resets the reaction (FUN_00461760; for kind 4 also +0x191 and +0x154 bit 1)
        without the handler; after the handler a cleared stimulus ends a kind 4's +0x154 bit 1; FUN_00467A28(walker, v, flag) always sets the
        facing, its flag only saves the return point through FUN_004679E8: the dives (kinds 0..2) save it, kinds 3 and 4 not); (resolved: the avoidance
        detours save no return point, as ported: FUN_004684C8 calls FUN_00467AE8 with a2 = 0, which skips FUN_004679E8;
        the reactions' FUN_0045FE68 passes 1). The ground ray FUN_0045F0A0 needs +0x18D: 0 in every stored instance and
        set only by a dive (FUN_00461260; the store at 0x4AED1C is the save's car-record conversion), so a walker keeps
        its height between targets and takes each target's height on arrival, and a dived one at LOD 0 follows the
        ground.
      - (Resolved, exact.) Looks: `mc3de peds` also exports detail level 0 in each of the 16 looks
        (`<city>_<body>_look<k>.glb`) and the engine draws look min(look, count − 1). The detail level is exact: the LOD
        (FUN_004608C8, `peds::lod`: 0 within 14 m of the camera on x / z, 2 to 80 m, 3 beyond and not drawn, 1 never)
        reaches the LOD group as min(LOD >> 2, count − 1) = 0 for every drawn LOD, and FUN_002A7DC0 draws that level
        (else the nearest resident level below, then above), so the game draws the LOD 0 meshes, as the engine does.
      - (Resolved, exact.) The spawn point's object-grid clearance (FUN_00469D60, `Peds::clear`): no member of the
        point's own 20 m cell (FUN_004FEE28 / FUN_004FEF10) within its vt+0x18 radius + 2.0 (DAT_00667380) + 2.0 in
        3-D. The members (FUN_004FF8F0's callers) and their vt+0x18: the player and opponent cars (0x51B860: the
        bound's radius, 1 without one), traffic cars (0x22E8F0 / 0x2240E4 / 0x224934; 0x5BB228: pool +0x270), train
        segments (FUN_00213538; their half length) and pedestrians (FUN_0045F538 / FUN_00460988; vtable 0x632C80,
        type 4, 0.5 = DAT_00667384).
      - (Resolved, exact.) A polygon's spawn count counts the pedestrians on it (`Peds::counts`): the steering
        FUN_00466B10 lowers the old polygon's (FUN_00467388, not below 0) and raises the new one's (FUN_00467348), a
        despawn leaves its polygon (FUN_0045F720 → behaviour vt+0x14), and the reset FUN_0045E7C8 zeroes them.
      - (Resolved 2026-12-21, exact.) The clip frames: the game draws the pack's own slot clips (anim.md "Pedestrian
        clips"), the ANI1 values truncated to s16, posed by FUN_005B6E90 through the sine table DAT_007085A8 in the
        order Rx · Rz · Ry, and the clip record's stored root travel (+4). The port read the ANI1 files as floats and
        posed them in the ANI1 order. Now `PedPack::groups` reads the slots and clips, the draw builds each bone's
        rotation with `peds::bone_rotation` (the table, interpolated as the game does) and the root is
        s16 · 50 / 32767. Verified: the San Diego walk's first frame against the file (`san_diego_pack_parses`), the
        rotation against Rx · Rz · Ry (`bone_rotation_is_x_then_z_then_y`), golden unchanged (no pedestrian in shot).
      - (Resolved, exact.) The "size scale" +0x15C is a playback rate: every read of it (0x45F664, 0x45FD54, 0x45FD6C)
        passes it to FUN_004633C8, the clip controller's rates, and the draw does not scale the body.
      Closed 2026-12-21: the last guesses (the traffic's records, a record deferred in the step, a reset-freed break
      part in a stale table, the members' address order) are resolved above. Verified statically (the level, vehicle
      pool, part pool and traffic release paths decompiled), by a PINE read of the San Diego save state (address 0x0C's
      word and the object grid's addresses by vtable), and by unit tests (`the_part_pool_recycles_its_oldest_part`,
      `a_recycled_part_leaves_the_level_before_the_new_parts_enter`, `the_traffic_vehicles_records_share_the_free_list`,
      `a_record_deferred_in_list_b_is_freed_at_the_next_step_end`,
      `a_prop_its_sleep_deactivated_stays_active_until_the_step_end`, `the_walkers_table_keeps_a_part_entry_not_the_part`,
      `the_records_take_active_records_from_the_shared_level`,
      `physical_cars_take_level_records_and_the_vehicle_pool_runs_out`); golden 8/8 ok. A loose part given back to
      its car in a contact callback keeps its record to the step's end in both; the game integrates it once more in
      that step and the port, whose callbacks follow its solve, fixes it at once; the ring sets its pose from the car
      either way (an inference). The members' order rests on the load order and one save state; reopen if another
      state shows a non-pedestrian member below a pedestrian. The stale-table skip is a PC-only deviation (the game
      would take an address error).
- [x] GU-112 The rim draw's type and spin constants (R-28; opened 2026-12-13): FUN_00304278 passes the rim mesh's
      virtual draw (FUN_003B23C8 → resource +0x20, vt +0x20) a type, 0 when the wheel spins at most π/8 per frame and
      the camera is within 7 + 7 · (D − 0.305) / 0.406 m, else 1, and writes |spin| to the wheel shaders' constants
      (FUN_003033A0). The port draws every rim the same way and ignores the constants. Open: what types 0 / 1 and
      the constants change; the class's vtable is filled at runtime (BSS 0x7Axxxx), so it needs a live read of the
      rim object at model +0xCC → +4 → +0x20 in a race (blocked: PCSX2 has no pad input here). Traced 2026-12-13: one
      reader of the spin is `more_chrome_wheel`'s texture pick FUN_003BD4E8 (`rimSpeed` against π / 8 and π / 2, the
      `_m` / `_m_b1` / `_m_b2` textures; vu1.md "`light_texgen_dc`", GU-127).
      Unblocked and traced 2026-12-20 (vu1.md "Rim level and spin blur"): the class is the static vtable 0x62E4C0, so no
      live read is needed. The type is the lodgroup level: a wheel turning faster than π / 8 a frame, or past ~12 m,
      draws the rim's level-1 mesh, whose mask texture steps `_m` → `_m_b1` → `_m_b2` at π / 8 and π / 2. Closed
      2026-12-20: the four looks are exported and picked per wheel (`vehicle::rim_look`). On the way: the vehicle packs'
      textures were read by a size code taken for an image id, so most rim faces, small tyre textures and 37 calipers
      drew the wrong image or none (ppf.md "Which image an object draws"), and the car's facing test no longer drops a
      bike's rims (their loop has none). Seen from the side at rest and at speed on a car and a bike; not compared with
      the PS2 game. The bikes' brake discs are GU-169.
- [x] GU-170 The chasing racers' push off the walls (opened and closed 2026-12-20; path vt+0x4C FUN_003FB6F8,
      opponent-ai.md "Push back into the corridor"): traced and ported (`spline::wall_push`, `corridor_inward`) for the
      cops' chase, the user races' racers, the hookman's drive to a point and the flag, bomb tag and paint racers. Unit
      tested and seen acting in a simulated flag race; not compared with the PS2 game.
- [x] GU-169 The brake discs and calipers (GU-112; opened and closed 2026-12-20). The bikes' discs are placed and spun as
      the parts draw's two-wheeler loop does (FUN_00304278, 0x305F9C; customisation.md "Per-car custom data"), the cars'
      discs are drawn at all (only the caliper mesh was exported), and every brake shader is its own class: the caliper's
      colour and dot highlight, the discs' masked chrome, their glow by `brakeTemp` and the bikes' spin blur
      (car-definition.md "Brake discs and calipers"). On the way the rims' `wheel_inner` back plate, which was painted
      with the rim's atlas, became the black disc it is. Verified: the draws, constructors and rates read from the
      executable, tests `Rim_chrome…` (CarTests), `brakes_heat_with_speed_and_cool`, `brake_glow_follows_the_temperature`,
      and by eye on the 350Z and the Ducati 999R with the temperature forced to 0, 0.5 and 1, and the
      999R's blur at speed. Not checked: the glow building up while braking in a drive, and the PS2 picture. The game
      draws a bike's far disc before the rim and the near one after the tyre, and culls the discs' back faces in pass 1;
      the port leaves both to the depth test.
- [x] GU-111 City textures always at full detail (F-39; opened 2026-12-13): the engine keeps every texture level
      resident and lets the GPU pick mip levels, while the game's mode-2 bind (FUN_002B8718) draws a texture's 16 × 16
      thumbnail (city root +0x228) when its level index +0x86 is below the draw's level DAT_006BE810 (FUN_002B6FF0:
      round(log2(x · DAT_00615FE8 = 1)), a vt slot of three draw classes at 0x6271D8 / 0x62E568 / 0x635C90) or, with
      DAT_006BE588 set (a byte of the drawn city object, set around FUN_0024A810), whenever it has one. Traced
      2026-12-13: FUN_002B6FF0 is slot +0x20 of the texture dictionary class (vtable 0x6271B8, two header words; also
      0x62E548 / 0x635C70 share it), called on DAT_0070E56C by the two city draws: FUN_0024BDA8 (the 0x79FF88
      instances, 0x24BE74) and FUN_00256E30 (placements, 0x256F10) pass x = max(0, |centre · M| − radius), M the view matrix
      at 0x70000650 (car-definition.md, reflectors.md; FUN_00243470 multiplies the centre with w = 1 on VU0), so x is
      the distance from the camera to the bounding sphere, and FUN_0024BA50 / FUN_00256A08
      reset it with 0 (0x24BA6C / 0x256A24). FUN_002B6508 makes the level L = max(0, ⌊log2 x⌋ − 1 + [mantissa ≥ 1.5]).
      +0x86 is the file's level count (the runtime builder FUN_002B7448 writes it only for car / customisation
      textures). Atlanta midnight: 3,061 texture objects, 2,832 with 3 levels, 30 with 2, 199 with 1; 3,043 have a
      thumbnail index. So in a settled frame a 3-level texture draws its 16 × 16 thumbnail once L ≥ 4, i.e. x ≥ 24 m
      past the object's bounding sphere (2-level from 12 m, 1-level from 6 m), with no streaming involved. The thumbnails decode
      cleanly (city.md "+0x228 layout"; a grid of Atlanta's first 64 shows walls, signs and windows). They share the
      exported level-0 images' row order (396 Atlanta textures with a thumbnail against their level 0 box-filtered to 16 × 16: 388
      closer unflipped, median mean difference 6 / 255 against 23 flipped). `CityThumbnails` (MC3DE.Formats) reads
      them, a texture's index and its level count. Port plan: the city export (ModelLoader
      ~0x910, `RawTexture` / `TextureFor`) writes each base texture with its game mip levels (`RgbaLevels`), baked with
      its layers under `BakeCityLayers`; GPU mip selection follows screen derivatives, not the game's object distance,
      so the export needs per material a second, thumbnail-based texture (the base's thumbnail, baked with the same
      layers) and the base's level count, and the renderer a per-instance switch to that variant by the instance's
      bounding-sphere distance (L ≥ count + 1). The export has no per-instance sphere yet (`ModelPart` carries none):
      it must write the game's, placement +0x08 radius / +0x40 world centre and the 0x79FF88 instances' (FUN_0024BDA8 is
      slot +0x18 of the record class whose vtable 0x6250C0 sits at record +0x10, set by FUN_0024BC08 / 0x24C564; its
      vt+0x14 FUN_005BB8F0 returns record +0x18, i.e. tag +0x08, the radius as for placements, and vt+0xC FUN_0024A318
      follows record +0x0C to the instance object and returns its vt+0x18, +0x2C: the city.md "Instances" centre
      +0x04 counted from that object's tag at +0x28); the placement draw FUN_00256E30 (slot +0x18 of vtable 0x6251B8,
      set at record +0x10 by FUN_002571D0) takes the same radius (its vt+0x14 is FUN_005BB8F0 too) around record +0x50,
      tag +0x40, the world centre), not one derived from the meshes. Exported since 2026-12-13: `ModelPart.Sphere` → node
      extras `mc3.sphere` [x, y, z, r] on every instance and placement part (Atlanta midnight: 5,508 of 15,711 nodes;
      the rest are props and the sky). The switch is per texture (FUN_002B8718 checks each texture's own +0x86
      against the object's level), so each city glTF texture carries `extras.mc3.thumb` (the 16 × 16 image) and
      `levelCount` (Atlanta midnight: 658 of 736 textures; counts 3 / 2 / 1 = 607 / 5 / 46, always the mip count
      + 1). Ported 2026-12-13: mc3-assets reads `thumb` /
      `levelCount` (TextureData) and `sphere` (Instance); mc3-render builds, per city material, bind groups with
      the base's, the layer's or both thumbnails and, per drawn batch, splits the instances into runs by state, each
      texture taking its thumbnail when its level count < `draw_level`(|sphere centre − camera| − radius), the
      FUN_002B6508 rule (unit-tested: 24 / 12 / 6 m for 3 / 2 / 1 levels). Like the game's own mip levels (F-05) it
      applies with the PS2 look only, so the default look and the goldens are unchanged; Atlanta midnight's golden
      fly view with `--ps2-look` changes 10.6 % of pixels (distant facades and road). City .glb files exported
      before this commit carry no thumbnails or spheres and draw as before. Open: porting (export the thumbnails per texture with the level count, and in the engine switch a city
      instance's textures to the thumbnails by that distance), and checking the result against PCSX2 where it can
      be reached.
- [x] GU-110 Car part files with no model node (F-18; opened and closed 2026-12-13): the game draws meshes through
      the LOD descriptors, each mesh on a bone (a model node), and the draw mask hides a node with its slot; so a part
      file belongs to the table nodes on its mesh's bone chain. `lonsht1_dub_300c` / `_m` hang on `body_chpd_300c`
      (body table +0x2FB4 index 1, `BodyIdx` 1), the Ducati Smart's `ext_h` / `ext_m` on `exhaust` and the Lux's
      `exhaust_h` / `exhaust_m` on `exhaust_bone` (side-exhaust table +0x2F54 index 0). The export falls back to the
      bone chain when a file's name holds no table node (`CarDefinition.MeshLodBones`, which also gives the LOD
      level); after a re-export of the 94 cars no file is left without an owner (257 before). 2026-12-20: the bone chain
      decides for every file, the name only where no descriptor lists it (22 parts built from another's mesh had two
      indices and were never drawn; customisation.md "Part menus").
- [x] GU-109 The pop-up headlights' pose (F-18; opened and closed 2026-12-13): FUN_00308230 is no animator. It binds
      a node to the record of a given kind in the model's camera volumes (model +0x3888), and the car draw hides the
      node while the camera is inside that volume (R-27). Nothing moves the headlight bones, so the rest pose the
      export draws is the game's (closed doors, checked on the Charger 69).
- [x] GU-108 A car part file's LOD level from its node name (F-18; opened and closed 2026-12-13): the level is
      that of the LOD descriptor listing the file's mesh (`CarDefinition.MeshLodBones`: descriptors 0 / 1 / 2 of
      `FindLodDescriptors`); the name rule (`_mlod_` / `_llod_`) stays only for a file no descriptor lists. The
      descriptors corrected 17 `_m` files in 9 cars (e.g. the GT750's stock hood, taillights and spoiler, the Magnum's,
      the El Camino's) that the name rule had drawn at level 0 over their high-detail meshes.
- [x] GU-107 The death surface's contact test (F-17; opened 2026-12-13, closed 2026-12-20): the question came from a
      wrong material order. The manager makes `default` itself in slot 0 (FUN_003A9528 → FUN_003A3B08) before it reads
      `physicslist.txt` (FUN_003A9628), so the ids are 0 default, 1 alley, 2 cobblestone, 3 death, 4 dirt on; the port
      took the file's order and so exchanged the first four. Tokyo's reset point 0 is on cobblestone, and the sea and
      harbours are the `death` polygons. Fixed in the export (`PhysicsMaterials`, city.md "Surfaces") and in
      `Surfaces::load`, the 5 mm tolerance removed. Checked: a data test (San Diego's largest polygon is `death`), a
      plot of San Diego's surfaces, checkpoint 10 of `sd_ordered_easy_freeway_race01` (it wrecked the car before) and
      the golden `tokyo_garage_street`, re-stored because the car had sunk to its body there. Needs a re-export.
- [x] GU-106 The career cruise's hookman cars (G-04; opened 2026-12-08): ported from the trace (race.md "Career
      cruise: the hookman cars"): loaded from the open and purpose-2 put-aside races with a cruise race name (at
      most 3, the follow race required with flag bit 0, exactly one opponent), with the hookman record's car,
      config and upgrade; the driver's update, flash test, states 1..6 and behaviours 4 / 5 / 1, and the class's
      outcomes, texts and picks; their preset is the hookmen mediator FUN_003F6B88's vt+0x30 (flow 3 at the career
      order) scaled by its vt+0x34 FUN_003F6C10 (ratio = the career difficulty, flow 1 in Tokyo, over the career
      order's; `hookmen.mediator` re-levels the hookman cars' upgrades and sets the rubber-band scale, FUN_003F65B8;
      ported 2026-12-08, checked live: ratio 0.924, levels 0 / 0 / 29, scale 0.459) and, with a current career race,
      the fail-safe fade (FUN_003F6418). The point drive's planner flag +0x161 (FUN_0040B928: 1 racing to the start, 0 to the
      follow route) has no effect (resolved 2026-12-08): its one reader FUN_0040ED98 runs only from the replan
      FUN_0040B960 right after FUN_0040EBD8, which clears it for the car's reversed forward (|h|² > 0.01, always), so
      every plan takes the heading (FUN_00506800), as the port's `ChasePlanner::replan` does (0x40B920 is padding).
      Not as the game: +0x1C0 (state 1's other
      exit, and FUN_003FDD78's stop outside states 1 / 2) is never set in the traced code and is left out; the
      player's car +0x15C bit 1 is the wreck (resolved 2026-12-13: FUN_002DD890(car, 2) is called only by the damage
      response FUN_002D49D8, so the hookman ignores a wrecked player, not one in the start-line or finish mode); FUN_002DF9A0 on the flashing / lost player's car is ported (2026-12-13: the car's ability locks recomputed
      with the loaded race's type, `HookmanAi::relock`); the
      lost player's car reset FUN_002ED800 (it only clears the nitro particle emitter's +0x92, particles.md; re-homed
      to R-18 2026-12-13),
      (the HUD reset FUN_00272690 is ported 2026-12-13: the local map's vt+0x34
      FUN_00286840 sets its zoom +0x44 to the shared tune's value for the map zoom mode (+0x10 `MapZoomClose`, +0x14
      `MapMedium`, +0x18 `MapZoomFar`, +0x1C `MapZoomAutoClose`; the port's auto mode: `HudInput::map_zoom_reset`); the
      global map's (0x5BC3D8 → vt+0x40(0) = FUN_002790D0, its shown byte +0x28 = 0) hides an overlay the port lacks; the splash flush
      FUN_00296610, every channel's ring released and the 30 splashes reset before `hud_you_lost`; the gauges' vt+0x34,
      by the vtables the constructors store: the ability bar 0x626A18 → FUN_00299F80 and the slipstream bar →
      FUN_0028C528 stop their two loops (`GameAudio::hud_reset`), the speedometer, tachometer, gear, indicator, damage
      meter, nitro bar, mirror and network element share the no-op 0x5BC0E8 and the timer, clock, rank, drop counter,
      flag and chat ones are no-ops too, the lap counter's FUN_0027C748 (lap 1, best −1) acts on an element not shown
      in race types 0..3 and the powerup element's (+0x3C / +0x40 / +0x48 = 0) on one the port lacks; as are FUN_002DC110, the damage object's reset owner +0x10 vt+0x0C = FUN_002D2A68
      (damage 0, every zone like new), the nitro refill FUN_002DA428
      and FUN_00281578, the map waypoint −1 and the start block cleared then named "" in the session's city), the lost
      hookman car's own reset FUN_003FE500 (its vehicle record's (FUN_003FC520: racer +0x24, FUN_002C2DC8) embedded +0x1C vt+0xC, the owner re-apply FUN_002C2FF0: the tunes re-blended by carcfg +0xDD, the car's parts reset; resolved 2026-12-08, not ported) (its body, decompiled 2026-12-13, owner o = the car record: with
      cfg = o +0x64, t = max(0, (s8) cfg +0xDD / 100), cfg +4 bit 7 cleared, FUN_002E2290(t, o +0x4C, o) and, when
      cfg +0xDD = −1, FUN_002E2300(o +0x4C, o); FUN_002E01F8(o +0x50, cfg, (o +8) +0x304); FUN_002C31F0(o, (o +8)
      +0x304); FUN_0059AE78(o); vt+0x0C on o +8 and o +0x0C; FUN_004528C8 on each of the o +0x38 0x54-byte records at
      o +0x3C; o +0x40 vt+0x18; FUN_0059F9B8 / FUN_002DADB8 / FUN_002E1A88 for o +0x2C / +0x44 / +0x48 when present;
      FUN_002E3C08(o +0x4C, o) around FUN_0025D978(o +4); o +0x5C = 0. Mapped 2026-12-13: the tune / wheel / centre-of-mass
      part (FUN_002E2290, FUN_002E01F8, FUN_002E3C08, with the config's hydraulics bit 0x80 cleared) is the port's
      `Car::hydraulics_reapply(false)` (carsim/car.rs); FUN_0025D978 is the car reset (vehicle-physics.md vt+0x0C:
      inputs, speed and velocity cleared); FUN_0059F9B8 clears the meter; FUN_002E1A88 zeroes owner +0x48's +4 / +8.
      Ported 2026-12-13 (`cruise_hookmen`, `Outcome::Lost`): that re-apply, the car reset (twice in the game) with the
      body's velocities zeroed, and from FUN_0059AE78 (read from the disassembly; Ghidra's listing is shifted by the
      branch-likely delay slots) the damage reset (owner +0x10 vt+0x0C, skipped while the owner byte +0x34 is set: only
      the base constructor FUN_0059AD58 and FUN_0059AE78 itself write it, both 0) and the arcade reset (owner +0x28
      vt+0x10 = FUN_002D5360). FUN_0059AE78's others: owner +0 vt+0x0C, +0x24 vt+0x14 (the stuck watch's reset
      FUN_0030DF78, V-08; a hookman is an AI car, which has no watch), +0x20 vt+0x0C (rider, V-09), +0x2C FUN_0059F9B8 (zeroes +0x08..+0x24), +0x30 FUN_002644F8, +0x34 = 0.
      FUN_002C31F0 rebuilds the axle factors from the model (unchanged values); FUN_002DADB8 (owner +0x44) is
      FUN_002DADE8 plus +0x34 = 0 / +0x31 = 0 (G-10). Identified 2026-12-13 from the set-up builders (0x50BD68..0x50C90C): owner +0 is the
      driver, for the hookman the AI driver (vtable 0x631590), whose vt+0x0C FUN_00416DC8 is ported (`Driver::reset`);
      +8 the car's render object (FUN_002F63C0, vtable 0x627F98; vt+0x0C FUN_002F7530: +0x30C / +0x310 = 0, the skid
      object +0x29C FUN_0030EF50, +0x124 / +0x128 = 0, FUN_002FA600, +0x1AC..+0x1BC = 0, the effects +0x214
      FUN_002ED0B8), not traced further; +0x0C the car's audio (FUN_002CF530 / setup FUN_002CFB40, vtable 0x6277A0;
      vt+0x0C FUN_002D0508 resets its voices: +0x78 vt+0x14, +0x7C vt+0x20, +0x74 / +0x50 / +0x54 / +0x58 / +0x5C /
      +0x64 vt+0x24, +0x60 vt+0x14, FUN_002EC800 / FUN_00308CD0 / FUN_00307D00 on +0x68 / +0x6C / +0x70, +0x48 / +0x4C
      vt+0x20, +0x44 = −1, +0x18 / +0x1C / +0x28 / +0x2C = 0, +0x30 = 2, +0x15 / +0x17 = 0), not traced further;
      +0x30 the trailer hitch (FUN_002644F8, traffic.md); +0x40 the wheel surface particles (FUN_001F5BF0, vtable
      0x624490, built at 0x50C8A8; vt+0x18 FUN_001F5E10 zeroes +0x8C / +0x90 and runs FUN_00451498(+8)) → R-18;
      +0x3C the 0x54-byte suspension records (FUN_004528C8 zeroes +4, +8, +0x18, +0x50). The 0x54-byte records +0x3C
      are the wheels' skid trails (one per wheel, built at 0x50C628 with FUN_00452600 into the trail manager
      DAT_006193E8, fed each frame by FUN_002C34B0 → FUN_004528A0 / FUN_004528E0; traffic.md), not in the port.
      Closed 2026-12-13: what remains acts on objects the port does not have, now noted with their items: the render
      object's reset FUN_002F7530 → R-18, the audio reset FUN_002D0508 → A-05, the skid trails → R-08, the surface
      particles → R-18, the hitch (traffic trailers) → V-08 with the owner's other resets) and the audio events are resolved (2026-12-13: FUN_001A4660 sends 0x17..0x1E to the music
      situations FUN_001A4AD8, whose table 0x6382B0 gives all eight the shared no-op 0x1A4C0C, and the speech switch
      FUN_001A4C18 has no case for them, so on the disc they do nothing; 0x34 (city, hookman) is FUN_001BA4D0: the
      speech manager's 12-byte list +0x10 (count +0x0C) of {city, hookman, pool} picks the hookman's pool, played by
      FUN_001BABF8(1.0, 0.5) after the mix event FUN_00206880(7) unless the speech volume (DAT_00619318 +0x14 → +0x0C)
      is 0; the list is built by FUN_001B91F8 at the speech set-up FUN_001B9778 (career, offline, race type 1) from
      the open races of the session's city and the put-aside races of purpose 2 with a hookman, the pool
      `narrator/prerace_<hookman name>` (`SUV_1_part_1` → `prerace_suv_1_part_1.play`); ported as
      `GameAudio::load_hookman_speech` / `hookman_speech`, raised at the hookman race announcement and the follow /
      race-to-start outcomes); behaviour 1
      takes the follow race's own shortcuts. Checked live 2026-12-08 (the ctest profile through `--input-script`:
      Continue, the garage left, CareerStart's race won with `win`, the results and rewards, then Look For Other
      Races: `Tnavsys` and the San Diego cruise): three hookman cars load (two put-aside, one open race) with their
      configs and upgrades; the one whose patrol race has a route (`…freeway_race01_patrol`, 6 waypoints) drives it
      at 18 m/s and the two with empty routes stand (behaviour 0) as state 0 has them. This found two port bugs,
      fixed: the cruise race index was sign-extended (the game zero-extends the linkage byte, progress.md) and
      `.loc` names with folders were not found. The flash, follow and race-to-start were then driven live
      (2026-12-08, the script's `tp:` beside the standing hookman car and Circle held): race to start → state 4,
      the drive to the start beacon, state 5 / `HookmanThere`, and the player there loads its race; follow → states
      1 → 2 along the follow race's shortcut, the warnings, state 3 at the route's end and `Lost` with the player
      left behind. This found three more port bugs, fixed: the contact time is set by a cop car in the sweep's sight
      (the cop list DAT_007141E8), not by the player, which had blocked every flash; the hookman's sweep turns at
      3 rad/s (its vt+0xC FUN_003FDCE8, run by the racer set-up at 0x402BC8), not the cops' 2; and behaviour 1's
      done is the flag FUN_004198F0 sets when a drive step leaves the window empty (`AiRoute::done`), not an empty
      window at creation, which had ended a two-waypoint follow route on its first frame.
- [x] GU-105 The R* logos' interims (G-05; opened 2026-12-08, closed 2026-12-08): ported from the trace (race.md "R*
      logos"): placed in career when the city word's bit is clear, spinning, collected on activation with the splash
      and sound. Resolved: a logo collects on every activation, as the game's vt+0x74 runs again for a logo its sleep
      object put back (FUN_004C9468 leaves a set bit and its statistics alone; the effect, sound and splash replay);
      the base activation's player-distance check is ported for every prop (FUN_0038EFD0: no local player car within
      150 m in x / z, DAT_00617F68 +0x90 = 22500 from FUN_003920C8, disables the prop instead, unless its type's
      +0x60 is set, on the disc only `a_prop_breakwin_02x`; city.md "Prop activation", `Props::activate`); the turn is
      M · R on the row-vector rows (FUN_0023E810), i.e. about the world y (`Props::spin_logos`). The effect
      FUN_001D5410 is re-homed to R-18. Checked live 2026-12-08 (`--input-script "2:cruise:1"` and `tp:` onto two
      Atlanta logos, muted): "1 of 12", then "2 of 12". This found a port bug, fixed: the collection ran inside the
      audio block, so with `--mute` no logo was collected.
- [x] GU-104 The rewards screen's interims (G-04; opened 2026-12-08, closed 2026-12-20; frontend.md "Rewards
      screen", race.md "Race-over states 8..11", flash.md "Keys"):
      - The race goes on behind the results (state 7), tournament (8), rewards (9) and race-over (11) screens: their
        openers (FUN_00345600, FUN_003456B0, FUN_003465D0) make no pause request, and FUN_003ECB40 counts on. The port
        froze it. Ported (`App::race_runs_behind`), with the list filled anew every 3.1 s of state 7
        (`RaceClock::results_due`), the input off through states 8..11 and the finishing camera moving behind the rewards.
      - The stale `Accept` cannot run: MenuResults' deactivation FUN_0035CF20 calls the list's vt+0xA8 (FUN_00587E50 in
        all six list classes), which puts the blank record DAT_006D5588 (BSS, no writer: type 0) in all 20 records.
      - The focused-instance Enter never fires: only a button without a key condition takes the focus (FUN_0020FBB0),
        and all 24,342 scripted buttons of the 767 movies have one; the other two have no script. The pressure-byte
        slots only fill the d-pad's again.
      - The career difficulty's slot j is AI car j's own record: FUN_0051B290 skips records with +9 clear (the cop
        classes, FUN_004B2178; no file has `NonCompetitorAI`), and cops come last in all 684 races with opponents.
      Checked in the game: rivals' times joining the list, the moving finish camera, a tournament's two pages with
      stable points, the race-over menu. Not compared with the running PS2 game.
- [x] GU-103 Stealth's cloaked draw (G-10; opened 2026-12-08): ported from the trace (abilities.md, vu1.md
      `distort_dc`): `Renderer::set_cloak` ends the scene pass after the non-city models, copies the view into a
      256 × 256 texture and draws the cloaked model's batches with s = 0.5 u + 0.5, t = −0.5 v + 0.5 (u, v = clip.xy /
      w − 0.045 · n_c.xy in the port's clip space), repeating and bilinear (`vs_cloak` / `fs_cloak`); the env-map pass
      (`__envmap__`, colour (1, 1, 1, clamp(n_c.w + 1, 0, 0.2) × 1) × mem 42, the mem 792 `.z` being 1 from every
      writer) over the port's environment map (R-11, GU-126) in `fs_cloak`. No fog on the draw. Program 16 rewrites the
      final pass RGB with mem 42 times one (vu1.md).
      2026-12-21 (GU-162): the copy's alpha is traced, not the frame's: the cloak's copy (0x2FE7FC..0x2FE868) writes
      RGB only (FBMSK(1, 0)), as the Shield's / Ice's FUN_002F4550 (state 9 = 7) and the Disruptor's do, and the
      texture's alpha is the car paint render's 0x80 (FUN_002CE830 step 2 at 0x2FE13C, before the copy in the same car
      draw), so opaque is exact.
      Resolved 2026-12-21 (static; unit tests `the_distort_copy_spans_the_screen_once`,
      `only_the_viewers_cloaked_car_is_drawn`, `stealth_is_one_neutral_pass_under_the_cloaks_mem53`,
      `the_stealth_rider_material_is_a_single_envmap_pass`):
      - The ×4 tiling. The PS2's clip matrix carries the camera's ×4 guard band: FUN_0052E1C0 (the camera bind, one
        UNPACK of 8 quads to VU1 mem 0) uploads mem 4..7 as the view-projection with its x and y columns × camera
        +0x198 = 0.25 (FUN_00242B08 with diag(+0x198, +0x198, 1, 1); 0.25 / 4 set by the camera constructor at
        0x530E6C..0x530E74), which the rival_icons save state read for program 21 (vu1.md), and every car program's
        mem 20..23 is mem 4..7 × the model. So `distort_dc`'s 4u spans −1..1 over the screen and its STQ maps the
        screen onto the copy exactly once (it is the copy's own viewport, FUN_0052AFB0's 0..256 sprite); the port's
        clip space has no guard band, so its STQ is 0.5 · (u, −v) + 0.5 (`mc3_render::distort_copy_st`). The second
        set (the env-map pass) takes the same quarter: 0.125 · (0.4 · clip.xy + n_c.xy) + 0.5. The Shield's bubble,
        Ice's cube and the Disruptor's sphere draw through the same shader.
      - The wheels. The override DAT_00615D80 (vehicle +0x386C, set at 0x2FE7B0, cleared at 0x2FEE94) brackets
        FUN_00304278, whose wheel models draw through FUN_003B23C8 → the model's vt+0x20 (FUN_002A63F8 / FUN_003B1D88 of vtables 0x626C60 / 0x62E4C0) →
        FUN_002A7EF8 → FUN_002A98C8, which with the override set draws every batch with its material draw instead
        (only in its own pass bucket, so once). So the wheels are cloaked with the body, as the port's one car model
        (rims and tyres mounted into it) already drew them.
      - Who is drawn. FUN_002FD818's draw flag (0x2FD8C4..0x2FD92C) is set unless the car is the viewer's (owner +0x5E
        clear, +0x5D = DAT_0061B1E0 +4) in the POV view; +0x281 clears it for every car but the viewer's. Pass 0x100
        (0x2FDC40: body; 0x2FEF5C: rider) and pass 0x400 (FUN_0030FE30's lamps; the drop shadow FUN_003035D0 and the
        neon strips also need +0x281 clear, 0x2FDB2C) test it; pass 4's light and neon reflections do not. So another
        racer in Stealth (or a Last Man Out ghost) is not drawn at all; only the viewer's own cloaked car shows the
        distortion. Ported (`powerups::cloak_draw`): opponents' cloaked models, riders and lamps hidden, their road
        reflections kept; the player's neon strips off while cloaked.
      - The rider. Around the rider's vt+0x14 (0x2FF098..0x2FF1C8) the override is vehicle +0x3870,
        `rider_stealth.shadert` (class 1): one `skinned_fresnel` pass, `texgen reflect` with scales / slides 0.5,
        `modulate2x`, normal blend, depth written, no basecolor, texture `__envmap__` (all 94 vehicle packs). The base
        class uploads no mem 53, so it draws under the cloak's (0.4, 0, 0.2, 1) from 0x2FE758: the environment map at
        alpha ⌊clamp(n_c.w + 1, 0, 0.2) · 128⌋ / 128. The head (drawn inside the rider's draw) takes it too. Ported
        (`rider::stealth`, `Renderer::set_rider_stealth`, `HeadDraw::stealth`): every batch once with the
        `translucent` pipeline in the rider's place after its bike; nothing where the view drew no environment map.
      Fog resolved statically: 0x2FE88C resets state 2 to zero, skipping program 16's fog loop
      (0xE0..0xE3, vu1.md). The other texgens' guard band is GU-180. A PCSX2 capture of a Stealth car
      would confirm the look; Stealth needs pad input to trigger.
- [x] GU-180 The ×4 guard band in the other VU1 texgens (opened 2026-12-21, from GU-103): the camera bind
      FUN_0052E1C0 scales the clip matrix's x / y columns by camera +0x198 = 0.25 (constructor 0x530E6C..74), so
      every texgen that reads clip.xy or n_c.xy (programs 6, 7, 9, 10, 13, 14, 17) works in that scaled space. Only
      `distort_dc` (GU-103) is corrected. The port's other texgens (the car chrome and trim, the riders' passes
      including the stealth rider, the city's `texgen reflect`, the train's reflection) take its unscaled clip space,
      which would be a 4× larger spread if each program's texgen reads the scaled value with no compensating
      constant. Each program's texgen constants must be checked against the scale before changing any of them.
      Resolved 2026-12-21 (static; vu1.md "The guard band in the texgens"): programs 6 (0x160..0x1AD), 7, 9, 10, 11,
      12, 13 (0xA5..0xD9), 14 (0x115..0x166) and 17 build mem 20..23 = mem 4..7 × the model (0x0C..0x21, no other
      factor) and take clip.xy and n_c.xy from it; none has a compensating constant (their `loi` values are 16, 1/128,
      1/255, 127.5, 0.5, 0.2, ±1 and the point lights' 0x5F3759DF; only program 16 has ±4); mem 53.x scales only the clip
      term against the normal term, so it cannot compensate; the texture matrix mem 16..19 is uploaded by FUN_002AE128
      as FUN_002AF440 / FUN_002AF178 build it, without a ×4. So every one of them was 4× too spread in the port. Fixed
      at one place: `scene_vertex` stores `clip_xy` / `clip_n.xy` × `GUARD_BAND` (0.25), n_c.w untouched, so the car
      chrome / trim / masked chrome, carpaint passes 1 and 3, `carpaint_novinyl`, window, carbon, shiny, rubber,
      coloured glass, emissive lights, the riders (the stealth rider included), the city's `texgen reflect` and the
      train's reflection all take the PS2's coordinates; the cloak's `vs_cloak` / `fs_cloak` were re-expressed in that
      space (unchanged output: `distort_copy_st` still holds). Verified: cargo and dotnet suites pass; golden: the three
      garage scenes and atlanta_drive_4s move on the car only (rendered again with the factor at 1 they return to the
      references but for differences that predate this change: the Tokyo sign lamps, 916 pixels, and atlanta_midnight_fly's
      7364, which pass). References not re-stored. A PCSX2 capture of a car close up would confirm the look.
- [x] GU-94 The racers' world icons' colour (`icons`, S-04; opened 2026-12-08): `fx_opponent_icon` has no texture
      (its `.type` binds none to `default.shadert`'s %0, `texcombine decal`, `lighting dir`), so the port draws it
      untextured and lit, the rig's sum × mem 42 (`Layer::Rig { tinted }`), with the car's object rig as the rig in
      effect at the race draw (FUN_003DB608 sets none of its own). Replace with PCSX2's look of the icons (their
      colour over a racer ahead at night and by day). Blocked until PCSX2 can be driven into a race (the computer-use grant cannot name the
      portable PCSX2; PINE has no pad input). Static side answered 2026-12-13: the template-name factory FUN_003B3800
      tests `default.shadert` first and builds a 12-byte class-0 shader (FUN_002AFAA0: FUN_002AEA00(obj, 0), vtable
      0x626E70), the city single-texture class, not the named class 1. Its begin vt+0x3C FUN_002AFDF0 replays the
      render states (FUN_002AD1D8 → mem 42) and uploads only the per-model light directions (FUN_002ADC28); it never
      calls FUN_002AE1D0 or FUN_002AE2F8, so the colours are the last rig uploaded, as the port assumes (the car's
      object rig). `none` is the white 8 × 8 texture and every TEX0 is MODULATE (customisation.md), so `texcombine
      decal` does not make the GS ignore the lit colour: it is only shader byte +18 (vu1.md), whose effect is GU-42's
      open question. What is left is the look itself. 2026-12-21: a supplied PCSX2 state (a San Diego night race,
      6th of 6, standing still; loaded with `-statefile`) shows no racer ahead in view, only the checkpoint flare and
      the minimap blips, in a capture 10 s after loading; captured from the first frame instead (the state runs on with no
      input), the racers ahead are in view at 0:07.30: four icons over the cars 100+ m ahead, inverted cones of flat
      periwinkle blue, the pixels with B > 150 and B > G + 40 averaging RGB (119, 138, 239), 95th percentile (157, 210,
      255), the tips paler where the frame-buffer glow adds; little shading across a cone. Against the tune:
      `m_iconColor0` (0.13, 0.53, 1.0), `m_iconColor1` (0.19, 0.29, 0.97). Next: render the port's icons in the same
      view and compare. `--simulate` counts physics steps; with 1500 steps (25 s) on sd_circuit_easy_balboa_race01
      the racers have left the view, so a view with them 100 m ahead is still to find (e.g. a step count between,
      or a camera placed behind them). Untried for new PCSX2 states: playing back an authored PCSX2 input recording.
      2026-12-21: at 1000 steps the port shows the racers' icons ~100 m ahead. Same pixel test in the icon region:
      PCSX2 median RGB (123, 139, 255), R/B 0.50, G/B 0.57; the port median (103, 111, 190), R/B
      0.53, G/B 0.57. The hue matches (the colour slot and tint are right); the port is about 3/4 as bright, but its
      shot is a different place on another race with tyre smoke over the icons, so brightness is not settled: it needs
      the same place and lighting (the rig at the icon) in both. The state's player car (PINE: list *0x61B1E0 =
      0x0199AAF0, player *(list + 8) = 0x0199AF90, car player +0x14 = 0x019A23F0, its matrix at car +0x450: x row
      (0.213, 0, 0.977), forward row (−0.977, 0, 0.213), position (−679.88, 0.017, −252.95)) stands near Balboa Park,
      San Diego, 6th of 6. `--spawn " -679.88,-252.95,-1.356"` (heading atan2 of the forward row's x, z) gives the
      port the same view as PCSX2 at 0:24 (the bridge, lamp and tower), so the reading and the heading convention
      hold. But the car coasts after the load: that position was read ~4 s in, while the icon frame is at 0:07.30
      (by the HOTEL sign), so the read must be taken in the first frame (pause or read at once) and the racers'
      positions read too to place them in the port. Read at once on load (memory is restored before the first frame
      shows): the player at (−749.04, 0.01, −237.53); only player 0 is in the list's slots, so the racers are elsewhere.
      A heap scan (0x1000000..0x2000000) for a rotation + position finds six matrix pairs 0xB0 apart at
      0x12AF1A0..0x12AF930, 55..250 m ahead along the road and heading the same way (inferred: the racers' cars).
      Placing racers at given spots needs a port debug option that does not exist yet, so this route stops here; the
      brightness question may be settled statically instead (the icon's rig light sum × the colour).
      2026-12-21: the control channel's `tp-racer i x,y,z,h` now places opponent i (checked on
      sd_circuit_easy_balboa_race01). Next: read the six racers' matrices at the state's first frame (PINE, no pad
      input needed), place the player and racers there, and compare the icons in the same view.
      2026-12-21, read live (PINE, `rival_icons.p2s` loaded with `-statefile`, 1.8 s after load, race clock 0:08.62,
      one icon in view at about (547, 320) of the 1066 × 705 window over the white car ahead): the heap matrices at
      0x12AF1A0 are not the racers. The racer list DAT_00618B68 (count 5 at +0, array +8, 0x470 each) → racer +0x24 →
      +0x18 holds each car's 3 × 3 rows at +0x10 and position at +0x34 (race.md): 0: (-419.20, -0.05, -295.92) forward (-1.00, -0.09); 1: (-457.13, 0.56, -302.15) forward (-0.94, -0.29); 2: (-475.20, 2.33, -289.29) forward (-0.99, 0.07); 3: (-472.62, 1.99, -302.26) forward (-0.99, 0.01); 4: (-530.96, 6.93, -282.72) forward (-1.00, 0.06). The player (list
      *0x61B1E0 +8 → +0x14 → +0x450) stands at (−681.34, 0.00, −252.63), forward (−0.98, 0.22), driving the VW Jetta.
      Next: place them with `tp` / `tp-racer` (heading atan2 of the forward x, z) in the port's night San Diego with
      the same car and compare the icon pixels. A first try (2026-12-21) on sd_circuit_easy_balboa_race01 with
      vp_jetta_03 is not comparable: that race has 8 racers where the state's has 6 (5 in its list plus the player), the
      placement ran during the countdown (12 s after the control channel came up) and the camera ended under a
      structure. Still to do: read the state's race (its name or uid through PINE), start that race in the port, place
      the cars after the countdown, and let the chase camera settle before the shot.
      Found 2026-12-21: no race path is kept in RAM, but `sd_drag_easy_firstrace_race01` (the career's first race,
      start (−830.1, −226.1) facing +x) runs down this road through both of the state's player spots, so it is taken
      as the state's race (inference). In the port (`--race sd_drag_easy_firstrace_race01 --car vp_jetta_03`, placed
      once the race state is 4): `tp -681.34,0,-252.63,-77.3` (the heading atan2 of the z row's x, z) gives PCSX2's
      bridge view, and the negated heading faces the hotel, so the racers take atan2 of their z rows as well (0: −95.4,
      1: −107.0, 2: −85.7, 3: −89.4, 4: −86.8). Placed just after GO the racers' icons were not yet in view; next take
      the shot once the camera has settled with the racers ahead, then compare the icon pixels.
      Compared 2026-12-21 (placed 3 s after GO, shot 60 frames later, 1066 × 705 both): one icon in view in each, at
      (547, 320) in PCSX2 and (557, 293) in the port. Pixels with B > 150 and B > G + 40 in a 44-pixel box: PCSX2 median
      (116, 131, 255), R/B 0.45, G/B 0.51 (148 px); the port (63, 66, 166), R/B 0.38, G/B 0.40 (115 px). So in the same
      place and light the port's icon is about 0.65 as bright and less washed toward white: the interim (rig sum ×
      mem 42, `Layer::Rig { tinted }`) is too dark. Candidates, not yet settled: `texcombine decal` / shader byte +18
      (GU-42) leaving the colour unlit, and the frame-buffer glow over the icon. Port shot: scratch-only.
      Ruled out the same day: the template parser FUN_002B0AC0 maps `texcombine` through FUN_002AFFE0 as modulate 1,
      decal 0, modulate2x 2 (0x2B0C74..0x2B0CA4, into shader byte +18), and FUN_002AD1D8 scales mem 42 by 1 only when
      state 0x2D is exactly 2 (0x2ADA04, else 0x3F008081 = 128 / 255). So `decal` takes the same 128 / 255 as
      modulate, as the port's `lighting::mem42` already does. Left: the rig in effect at the icon draw (the port
      uses the car's object rig) and the frame-buffer glow over the icon; R and G differ by 1.8 to 2.0×, B saturates in
      PCSX2. FUN_003DB608 has no direct caller: it is a virtual draw, its address stored in five race-class vtables
      (0x62FCA8, 0x62FE00, 0x62FFB8, 0x630100, 0x630238), so its rig is whatever the frame's last rig upload before the
      race draw was (not necessarily the player car's). Next: find the slot's caller in the frame and the last
      FUN_002AE2F8 before it.
      Followed 2026-12-21: the slot is vt+0x118 in all five vtables (bases 0x62FB90.., 8-byte header), called from the
      view draw FUN_005116C0 at 0x511BF4 (glow.md's draw order), right after the body chunks (0x511BB8 FUN_001BF960),
      FUN_0052EE80 (0x511BC0) and the breakable windows (0x511BCC FUN_001C2FC0). FUN_002AE2F8 has no direct `jal` (it
      runs through the hook DAT_00615D08) and copies the uploaded 0x80-byte rig to 0x6BE4F8; FUN_002AE1D0 (46 direct
      callers) re-uploads the saved colours with another ambient. Sampled live from the icon state (PINE, 88 786 reads
      of 0x6BE4F8 over 4 s): every rig had colour 0 black or near (≤ 0.05), colour 1 (0.5, 0.5, 0.5) and colour 2
      from 0.01 to 0.23 grey, ambient about 0.03; which one is current at 0x511BF4 cannot be told from sampling. Still
      to do: the last FUN_002AE2F8 / FUN_002AE1D0 before 0x511BF4 (the three draws above when they have something to
      draw, else the end of the city draw), or PCSX2's VU1 mem 28..31 read at the icon draw.
      Bound from the data (2026-12-21): the racers' colour slot 1 is `m_iconColor1` (0.188, 0.287, 0.966)
      (globaliconparams.mciconglobal), so mem 42 = (48, 73, 246) × 128 / 255 = (24, 37, 123) and the untextured draw
      (`texcombine decal`, no texture bound) can write at most that with S ≤ 1. PCSX2's (116, 131, 255) and the port's
      (63, 66, 166) are both above it, so most of both comes from the frame glow FUN_001CD4B0 at 0x511C18, right after
      the race draw: sd_midnight_clear_hdrparam0 has `m_useFbAlpha 1`, `m_minLevels` 0.212, and the icon's
      `blendset normal` writes As = 0x80 (colour alpha 1.0) into frame alpha, so the glow takes the icon at full
      weight. The glow adds about 1.9× more in PCSX2, consistent with a brighter icon before the glow (a larger S,
      the rig question above) rather than a different glow; to separate the two, read the port's icon pixel before
      the glow pass, and PCSX2's with the glow off if its GS dump or a frame before 0x511C18 can be had.
      Port without the glow (`effects_quality` 0, same placement): the icon was partly behind a racer that had moved
      on, its blue pixels median (65, 64, 145), so the port's own draw is already above the (24, 37, 123) bound. PCSX2's
      hue rules out the icon colour scaled and clipped: (0.195, 0.297, 1) · x clipped at 255 with R 116 needs G ≈ 177,
      not 131, so something paler than `m_iconColor1` is added to the icon in PCSX2 too. Next: a still placement (racers
      held, or the shot right after `tp-racer`), the port's icon colour read in the shader against the bound, and
      the source of the pale component (the glow's `m_minLevels` subtraction and `m_addSmooth`, or fog).
      Corrected the same day: the pale component is the background. FUN_002FF480 draws the icon additively (blend
      0x10048, (Cs − 0)·As + Cd, race.md), as the port does, so PCSX2's (116, 131, 255) over its dark brown background
      (about (50, 35, 30)) is about the full icon colour (48, 73, 246) at S ≈ 1, and PCSX2's cone is one flat colour;
      the port's (63, 66, 166) over a similar background is S ≈ 0.3..0.5 with visible shading. The "(24, 37, 123)"
      bound above holds only if the GS draws the icon with texturing off; with a texture bound under MODULATE it
      doubles, so it is not settled. Nothing between the city draw and the icon uploads a rig: FUN_002FF480 (calls:
      FUN_002AD1D8, FUN_002ADC28, the renderer vt+0x20), FUN_003DB3E8, FUN_003DB608, the body chunks FUN_001BF960,
      FUN_0052EE80 and the windows FUN_001C2FC0 call neither FUN_002AE2F8 nor FUN_002AE1D0, and the chrome classes
      restore the ambient after their passes (vu1.md). Still open: the last rig the city draw leaves (pedestrians,
      FUN_00460350's hook, come after the cars?) and whether the icon's GS draw has TME set (texture %0 empty).
      Settled 2026-12-21: an unset %0 binds the texture `none` (FUN_002AFC18 looks up the name at 0x647783; city.md:
      an 8 × 8 white texture), so the icon is textured MODULATE and the (24, 37, 123) bound above was wrong: it is
      S × the full colour, the port's scale. The flat, full colour in PCSX2 comes from FUN_002FF480's own
      FUN_002ADC28(0x70000000) (0x2FF9C8, when state byte 0x70000130 is set): the light directions are −d_k · r_j / 128
      over the icon matrix's rows, which carry its distance scale (about 2.9 at 200 m), so the dots grow by it and the
      sum clamps at 1. The port renormalised the world normal; scene.wgsl now takes the model matrix's normal as is for
      the rig dots (no change for the unscaled cars: goldens 8 / 8 ok). In the same placement the icon is now (78, 86,
      230) (was (63, 66, 166)) against PCSX2's (116, 131, 255). Left: the rest of that gap (the background under the
      additive icon and the glow differ between the two frames: the racers had moved on).
      Less the background next to each icon (additive), PCSX2's icon adds (58, 88, ≥ 217) over (58, 43, 38) and the
      port's (41, 57, 200) over (37, 29, 30); the port's icon is now flat (B 229..236 over its pixels), as PCSX2's is,
      so the remaining 0.7× is outside the rig: PCSX2's exceeds the full colour (48, 73, 246) by about 1.2× (its glow
      over a brighter background), and the port's is below it by the alpha fade (type 1 fades over 200..300 m; its
      racers had driven on for 60 frames, PCSX2's nearest, racer 4, was 153 m away). A same-distance shot needs the
      racers held still while the chase camera settles (a shot 2 frames after `tp` shows the camera still behind the
      car); the control channel cannot freeze the AI yet. Left: that comparison, and the glow over the background
      (GU-128).
      Closed 2026-12-21: with the racers held at the state's positions (`tp-racer` every 5 frames for 70 frames while
      the chase camera settled, the shot one frame after the last), the port's icon adds (52, 76, ≥ 227) over its
      background (36, 29, 28) against PCSX2's (58, 88, ≥ 217) over (58, 43, 38): both flat, blue saturated in both,
      129 against 148 pixels, R and G within 10..14 %. That remainder follows the backgrounds (PCSX2's is brighter under
      the same street, and feeds its glow), which are the city lighting and GU-128's glow, not the icon. Verified
      against PCSX2 (the agreed reference) at night; not compared by day.
      Correction (same day): the player spot used, (−681.34, −252.63), was read 3.7 s after the load, not at the
      racers' 1.8 s sample; re-read together (PINE, 10 samples 0.56 s apart, the replay deterministic: the racers'
      positions repeat between runs) the player was at (−711.61, −245.89), forward (−0.98, 0.22), at 1.82 s, coasting
      to a stop at (−679.9, −252.9) by 4.7 s. So the two views differ by 30 m of the player and the camera, and the
      close stands on the icon itself (flat, saturated blue, added colour within 10..14 % in R and G), not on an
      identical frame. With the port's glow off the same icon reads (59, 60, 136) against (88, 105, 255) with it.
- [x] GU-95 The career's dynamic difficulty at the race set-up (`difficulty::career_preset`, G-04; opened
      2026-12-08): the checkpoint mediator's vt+0x34 FUN_003F6D60 sets the current race record's difficulty
      (+0x10 / +0x14 ratio through FUN_003F65B8, once, +0x07) and FUN_003F68F8 writes the throttle scale +0x3C
      (((x − 1)·k + 1)/2 clamped to `LowestAllowedRubberBanding`..`HighestAllowedRubberBanding`, k the
      `RubberBandingDifficultyIncreaseMapping` / `DecreaseMapping`), where x comes from FUN_003F6628, which also
      re-levels every AI opponent's config upgrade (FUN_004ADD20) from the ratio, `SpeedToDifficultyFudgeFactor` ×
      (the car's +0x4C → +0x38 / +0x34 → +0x60 → +0xC values' difference) / 150 and the vehicle's AiCO range
      position (FUN_004B1FB0). Those car values are not mapped, so career races keep the scale 0.5 and the
      opponents' upgrades as the mediator's slots set them. Replace by tracing car +0x4C's +0x34 / +0x38.
      (Closed 2026-12-08: the car values are the car-sim tunes' transmission `High` (+0x60 the transmission data,
      +0x0C High, raw mph; opponent-ai.md), car +0x4C → +0x34 / +0x38 the stock / fully upgraded tunes. The load
      now runs FUN_003F65B8 for a career checkpoint race (`dyndiff::Mediator::apply` with each opponent's
      `<vp>.physics.json` Max − Stock `High` and AiCORange at the career key): the levels replace the slots'
      upgrades, the scale replaces 0.5 in `career_preset`, and the realised ratio × the default difficulty goes to
      the race record once (+0x07).)
- [x] GU-102 A powerup voice's +0x6C byte (G-10; opened and closed 2026-12-08): FUN_002D1B50 stops the vehicle's
      voice +0x48 before playing on +0x4C unless that voice's +0x6C byte is 1. The voice class FUN_0044B0C8 (vtable
      0x632858) sets +0x6C when the sound has finished or been stopped (vt+0x20 FUN_0044BBE8, FUN_0044B8D8), so the
      test only skips stopping a voice that is already silent; the port's unconditional stop is the same.
- [x] GU-101 The pickup model's render state (G-10; opened and closed 2026-12-08): FUN_0052EE80 is ZBUF.ZMSK (depth
      write on for the model), and the draw is unlit, unfogged, normal blend, z test 2, alpha test on (abilities.md
      "Draw"). The alpha test's ATST / AREF are inherited: the player draw resets the immediate state at 0x511AE0
      (FUN_0052F678: ATST 7 NOTEQUAL, AREF 0), and FUN_001CD4B0 (0x511C18, session +0x50 == 1) → FUN_001CCFE8 sets
      ATST 5 GREATER, AREF 0 without restoring; the other draws before race vt+0xA8 (0x511D64; FUN_001C2FC0,
      FUN_001D9558, FUN_001D0420, FUN_001D0EA0) save and restore. Both leave "alpha above 0 passes". Ported as the
      `unfogged` pipeline (fs_translucent's alpha > 0 test, normal blend, depth write, no fog). The font vtable calls
      inside race vt+0x118 (FUN_003DB608 / FUN_003CB6E8) were not followed; both call the same reset.
- [x] GU-100 The checkpoint pickups' ground probe filter (G-10; opened and closed 2026-12-08): FUN_005527A0 keeps a
      record only where the world's ray query (level vtable 0x6274B8 +0x60 FUN_004E76D0, arguments 0, −1, −1, 0xF)
      from 2 m above to 2 m below hits. The low byte of the last argument picks the object lists (FUN_004E03B8 bits; 0xF:
      all four) and the broad phase FUN_004E5A58 passes the others to the per-object test (+0x114 FUN_004E4ED0):
      nothing excluded (0), type mask −1, include mask −1. So every body counts, the cars too; the port's probe casts
      against everything.
- [x] GU-99 The power-ups option's value for the race types MenuArcade's defaults leave alone (G-10; opened and
      closed 2026-12-08): FUN_0033EB28 sets set-up +0x1C only for tag 13 / paint 20 (1) and frenzy 18 / autocross /
      track 21 / 22 (0); the `.rinf` reader FUN_004BE178 sets it to 1 for 10, 11, 15 and 20 on every race record it
      reads. The port takes that rule as the default for the other types (`--powerups` absent; MenuCustom's toggle
      starts from it) — conservative: only the battle types have `.rac` pickups. Closed as the documented reading.
- [x] GU-98 The race end's finishing grid (G-04; opened 2026-12-08, closed 2026-12-08): FUN_003DD5F0 (race state 9) resets each racer
      not in the start-line mode onto its `FinishingGrid` place and settles the cars with 60 world steps each
      followed by the vehicles' FUN_002C3338 (ported, `Game::place_on_finishing_grid`; the port's steps run the
      contact hooks alone, without the props' activation re-solve or the traffic bodies). The car reset clears the
      modes (FUN_002DC140: +0x15C, +0x17C = 0) and FUN_002DD890(car, 4) sets the finish mode with +0x17C = the sign
      of the steering input +0x6C (ported). The held powerup re-applied (FUN_002DB538 with vehicle +0x44 +0x3C):
      the holder is ported (`Game::held`, kept across the reset), and the re-apply only restarts the held type's
      effect, which is G-10's (no effect is ported). Closed; the effect restart moved to G-10.
- [x] GU-97 The results screen's look and pause key (G-04; opened 2026-12-08, closed 2026-12-08): the rows go to
      `ResultsList` (front end +0xEC, FUN_00341DA8: 4 columns, 14 rows; FUN_0033C3F8 adds them, FUN_0033C458 sets
      column 2, FUN_0033C488 column 3), laid out by `resultslist.ui` (`ResultsList.PosX` 80, column 2 width 200
      left, column 3 width 181 right), with `PauseMenuList` hidden; PAUSE (event −0x3FFFF447) is dropped by
      MenuResults' event handler FUN_0035CFC8, so the screen stays up.
- [x] GU-96 The other local players' won flag at the race end (M-01; opened 2026-12-08): racer +0x5D is set by the
      lap handler's vt+0x140 test per racer, but the port computes it for the player only (`Game::player_won`), so
      the other local players' finish splash takes it as clear and FUN_003DDC70 records no `vWIN` / `gWIN` for them
      (`Game::race_stats`). Replace by running the won test (race.md "Racer won flag") for each local racer.
      (Closed 2026-12-08: the local racers' finish already runs the won test, the base FUN_003F3440 with the
      race's own result; only their time-out passes it clear, as the game's time-out loses. `OpponentCar::won` keeps
      it for the statistics.)
- [x] GU-93 The in-race message box's layout (`Paused::open_confirm` over the pause list, U-03; opened and closed
      2026-12-08). In a race the front end is built again on `tune/ui/ingame` (FUN_00344B98, called from 0x1AA058).
      The background switches that apply FeView records (FUN_00322350 / FUN_00322308) are all in front-end code, so
      the box keeps the ingame `reset_confirmation.ui`:
      - description at 80, 152, 388 × 120, scale 0.69 × 0.71;
      - list at 60, 227, rows 30, zoom 0.81, column 418 wide with OffsetY −11.
      MenuConfirm's update (FUN_003657D0) moves the list under the text only in app state 7. In a race it feeds
      `pause.swf`: `offSetX` = description x − 20, `offSetY` = y, `highlightOffsetY` 87, `targetMenuHeight` =
      the description's height (+0xC4), `targetMenuWidth` 640. While screen 6 is up, the list's own feed
      (FUN_0033F6D8) stops after `menuLineHeight`. `ConfirmLook::race_globals`; the headless shot (`--race <r> --pause
      --confirm`) shows the panel under the box. Not compared with a PCSX2 capture.
- [x] GU-92 The IOP sound server's command map (audio.md "SCREAM voice volume and pan"; opened and closed 2026-12-08): the game
      loads `audvag` (FUN_0056A440 with the sound manager's 4, FUN_002064F8 → FUN_004478D8 → FUN_003C7D80; RPC
      0xBCFF, AUDVAG's id), not `sndscrm` (0xBCF1), but the commands in audio.md (0x100A group volumes, 0x4002 play,
      0x4005 stop, 0x400C pan, the 0x4006 rescale) were read from SNDSCRM's dispatch. AUDVAG's ranges differ (0x1000:
      25 cases against 23, so the output mode is 0x1012 there and 0x1013 in SNDSCRM; 0x2000: 24 against 18; 0x4002: 14
      in both), so each of those commands is to be re-read in AUDVAG; the engine keeps what SNDSCRM gave.
      2026-12-08: the 0x4002 range is the same in both (the same 14 cases in the same order; 0x4007..0x4009, 0x400B
      and 0x400C go to the do-nothing default in both, so the pan command 0x400C is still a no-op). In the 0x1000
      range the group volume handler (groups 0 / 12 / 13, (x + 5000)·1024 / 5000) is AUDVAG's 0x100D (SNDSCRM's
      0x100A), and the EE does send it (FUN_003C8348, (v − 1)·5000), but only v = 0 and 1: 0 with the global mute
      FUN_00207C70 (around loads, FUN_001BF0A0, and the exit to the configurator) and the shutdown FUN_003C7EC8, 1
      with the unmute FUN_00207CE0 (race start FUN_003DEAB8, FUN_001AA2F8, front-end screens) and the sound
      start-up, so the group volumes are unity in play as the engine has them. The 0x2000 stream range: the EE's
      senders (FUN_003C9028 .. FUN_003C95F0) match AUDVAG's cases by their word counts; 0x200A (stream volume,
      0x58F8) is (x + 5000)·127 / 5000 as audio.md has it; 0x200C (the stream pan FUN_003C9280: handle, L·16383,
      R·16383; 0x59A4) is refused unless AUDVAG's last mode command is 32, and the stream volume write (0x3F94)
      multiplies by that pair / 16383 only in surround, the pair starting at 11585 / 11585 for every stream (0x2FB0).
      So in stereo and mono streams play unpanned at full level (the engine's `CENTRE`), and in surround at 0.707
      per side (`mc3_audio::stream_gains`, for music and speech; the load-screen clips' and movies' audio paths are
      not traced, so they stay at `CENTRE`); a positioned stream's surround pan is not ported (the engine plays no
      positioned streams). Closed.
- [x] GU-91 Last Man Out ghost contacts (`vehicle::ghost_groups`, U-03; opened and closed 2026-12-08): an eliminated
      car's archetype IncludeFlags (+0x14; the archetype's TypeFlags is +0x10, both read by FUN_004D8B20 from
      `TypeFlags:` / `IncludeFlags:`, defaults 1 / all from DAT_00619ED4 / DAT_00619ED8) and the car's +4 +0xBC become
      0x800 (FUN_002F3860). A contact pair needs each side's include to meet the other's type (the broad phase
      FUN_004E5118; the ray filter FUN_004E4ED0 tests type & mask and include & mask). Typed 0x800: the city bounds
      (0x900, include all, all four `<city>_bnd.pck`) and the static props (classes 5 / 6 / 19 / 20: vt+0xA4
      FUN_003908F8 sets type 0x10 | 0x800, | 0x100 when wider than 1 m). Not: cars (player 8, AI 4), traffic (the
      `.phys` 0x281 / 0x1280, else 1), movable props (0x402, | 0x400) — so a ghost meets the city and the static props
      only, other ghosts included out. Ported: `GROUP_STATIC_PROP`, `ghost_groups`.
- [x] GU-90 Controller screen's unmapped-row marker (`CtrlConfig::rebuild`, S-04; closed 2026-12-08): FUN_00383140
      puts the front-end core's +0x14 (DAT_00617ADC, set by FUN_00341DA8 to DAT_006F4864, the renderer's default
      texture) in column 0 (the image column: width 1, `ImageScale` 1.01, `OffsetY` 5, `ImgColor` 0.5 0 0.01) of
      each unmapped row (FUN_005885D0). Every image cell starts as that texture (FUN_005882C8), and the list's image
      draw FUN_0058A4E0 (from the row draw FUN_00589858) skips a cell holding it: nothing is drawn, so the rows look
      like the others and only set the screen's +0x8C (the triangle's `MB_ConfirmUnmappedControls`). The list's
      `AltColor` (slot 3, +0x410, read as `Alt Color` by FUN_0033FCD8) is not used for them either. Closed as ported.
- [x] GU-89 Sound mode output (the `sound_mode` setting, S-04; opened 2026-12-08, closed 2026-12-08): MenuAudio's
      `CM_Stereo` / `CM_Surround` / `CM_Mono` line stores options +0x2E4 (FUN_004BBEC8), and the sound manager update
      FUN_00206DB8 sends 0x1E / 0x20 / 0x1D (0 / 1 / 2; 3 → 0x1F, else 0x1C, both refused) through FUN_00447DC8 →
      command 0x1012 when it differs from its +0x80 (0 from the constructor FUN_00205EE0). AUDVAG's case 18 (0x12AC):
      29 → SCREAM export 15 (output mode 0x1196C) = 1, mono, both sides the full volume; 30 → mode 2 and export 95(0)
      (the cos / sin table 0x111DC, no rear inversion), stereo; 32 → mode 0 and export 95(1), the linear table 0x114AC
      ((16383, 182·k) / (182·(180 − k), 16383)) with the rear inversion, surround (Pro Logic style). AUDVAG's init
      (0xF48) sets mode 0 with the cos / sin table, which an untouched stereo setting keeps. Ported:
      `mc3_audio::set_output_mode` / `pan_gains_in`, `settings::sync_sound_mode`; the PC output stays two channels.
- [x] GU-88 MenuConfirm's message box description scale (`frontend::ConfirmLook`, U-03; closed 2026-12-08): the
      front-end background switch (FUN_00323908 → FUN_00366248) applies FeView's `MsgBox<Name>` record after the box's
      init (0.8) and tune (ScaleX): TextZoom sets the description's scale and the list's zoom, with PosY, RowHeight,
      VerticalOffset and HighlightYOffset; the main menu's (`MsgBoxMainMenu`) is applied, `ConfirmLook::apply_record`
- [x] GU-87 Arcade help button (`update_arcade`, U-03; closed 2026-12-08): each menu sets its own pad reader's
      slots (FUN_00421318 on its hudKeyboardInput, menu +0x50); MenuArcade's (FUN_0033C918) puts slot 8 on select
      (0x100) and registers −0x3FFFF416, so the help is on select as the engine has it (MenuSimple's FUN_0037FD78 and
      MenuCtrlConfig's FUN_00381B48 put slot 8 on circle, MenuSaveGameSelect FUN_0037E188 slot 9 on square)
- [x] GU-86 Save slot city and percentage (`save::Save` `city` / `percent`, S-01; closed 2026-12-08): the card scan's
      entry writer FUN_001AFC88 copies the save file's byte 0x12929 (the career's `CurrentCareerCity`) to +0x34 and
      byte 0x12928 (the career's overall percentage +0x60, truncated) to +0x38; a new career's are 0 / 0, which the
      engine writes; `Save::set_slot` stores them the same way for the career's save points
- [x] GU-85 Air suspension depths of an upgraded car (`carsim::upgrade`, V-10; closed 2026-12-08): the car part at
      car +8 → +0x314 is the pack root +0xA4 body geometry (tag 0x7A22F0, model constructor FUN_002F6BF8), now exported
      by offset as `Geometry`; `CarSim::new` rebuilds `R04` / `R0C` from it, the carcfg tyre diameters and the stock
      `SuspensionOffset` (`upgrade::air_depths`, vehicle-physics.md "Performance upgrades")
- [x] GU-84 Race vehicle demand without the key (`career::race_rec`, X-13; closed 2026-12-08): the record
      constructor FUN_004B9A08 never writes +0x24..+0x26 and the heap fills new blocks with DAT_00618D38 =
      0xCDCDCDCD (FUN_003AFDF0 → FUN_0042E6A0); a PCSX2 read of all four cities' records (DAT_00619D4C) gave CD CD CD
      on every race without a demand (`career::FILL`). The same read showed the `.loc` keys are taken only in the
      order `DifficultyModifier`, `VehicleDemand`, `Purpose` (two Detroit braced demands after `Purpose` are ignored,
      six modifiers likewise); `parse_loc` now follows it (locations.md).
- [x] GU-83 Task conditions of the unlocker (`career::Unlocker`, X-13; closed 2026-12-08): a task condition
      (FUN_004D3C38) holds when the registry's retired list +0x68 has the (type, instance) — filled by FUN_004D3050
      when a task retires and by the profile load — or the running task's vt+0x3C reports it done (CareerStart past
      its last race, GoToGarage requested, a tournament won); `taskmgr::TaskMgr::condition`, synced into
      `Profile::retired_tasks` after every task change (progress.md "Task manager").
- [x] GU-82 Props' type-3 bounds (`props.rs` `collider`, W-04; closed 2026-12-07): the prop physics JSON
      (`mc3de propphysics` / `racepropphysics`) now carries each geometry shape's polygons, and type 3 uses
      `traffic_body::geometry`: the hull only for a closed convex polygon set (every edge shared by two polygons,
      every vertex behind every plane), else the polygons' triangles, as the game collides them polygon by polygon
      (GU-80). City props: 9 type-3 shapes; the Detroit drawbridge is concave and the three garage doors are single
      flat quads (before, a zero-thickness hull). Race props: 2,295 type-3 shapes, 1,980 of them concave (the
      autocross pieces) and others open shells, all hulls before. Box bounds (type 2) stay their corners' hull
      (exact). Re-export the JSON (README) to pick the polygons up; files without them keep the vertices' hull.
- [x] GU-79 Player update order (`main.rs`, X-10; closed 2026-12-07): in the driving path the game's FUN_0051A100
      runs at 0x1A3900, after the physics world step (GU-71's call stack). Within it the players' updates
      (FUN_00511FC0 at 0x51A34C: the gauge FUN_00510500 at 0x511FA8, the warpers, the look-back FUN_00515C80 at
      0x512058) come first; its tail (0x51A460) runs the object manager FUN_00560D80 vt+0x18 = FUN_002DA1C0 (the
      vehicle manager, vtable 0x627880; vt+0xC FUN_002DA090 → FUN_0059B4E0 adds each vehicle to list +4 / +8), which
      calls FUN_0059BE80: the vibration list (+0x6C, vt+0x2C) and, last, the loop over list +4 calling each entry's
      owner (+0x1C, vtable 0x6276A0) vt+0x10 = FUN_002C35F8, whose damage vt+0x10 = FUN_002D4E40 is the wreck delay /
      recovery. The traffic update's Roar push (FUN_0021C8E8 from FUN_0021C240, called by FUN_0021C4A0 at 0x1A3994)
      comes after FUN_0051A100. Ported: once a frame after the steps, the players' block, then the pad vibration,
      then `update_wreck` (player and local players), then the Roar push; their forces and the time scale are taken
      by the next frame. FUN_002C3338 (earlier named as the lead) is a reset sequence (the members' vt+0x14), not the
      per-frame update.
- [x] GU-48 Checkpoint marker colours (closed 2026-12-07; the arrow's strip winding moved to GU-69): the flares are traced: their templates (`cp_flarebg`, `cp_flaretop`) comment
      `basecolor` out, so mem 42 = state 8 (DAT_70000080 = `m_smoke1Color`) × state 0x0E (DAT_70000098, alpha = the
      part alpha), rgb × 255/256 × 128/255 (`modulate`), alpha a8·k8 >> 7 (`markers::mem42`); the default style's
      smoke colour is dark and faint by data. Still interim: the arrow's two passes (`checkpoint_arrow.shadert`:
      pass 1 additive reflect-mapped with state 8 = `m_iconColor`, pass 2 the stripe texture `fx_cparrow_stripe` with `basecolor 255
      255 255 255`, `ps2blend Cs 0 As Cd` = Cs·As + Cd (additive by the texel alpha), rgb written, back faces culled, s
      scrolled by `slides waveform 1.0 sine 1.0`) are drawn by the engine as two models: pass 1 as before (the envmap
      texture, the icon colour, not reflect-mapped), and pass 2 ported 2026-12-06 (the arrow model with
      `fx_cparrow_stripe` swapped in, white, `Pass::Additive`, U = fract(sin(2π·fract(t)) + 0.5) through the new
      material sine slide, flag bit 4); pass 2 now has its own state (2026-12-06, `Pass::AdditiveCulled`: Cs·As + Cd,
      back faces culled, depth write on, rgb only, as the shader's `cull back` / `colorwrite rgb` and the defaults'
      depthwrite 1). The VU's back-face test is traced (2026-12-07, vu1.md "Back-face cull"): `cull none / front / back` = 0 / 1 / 2
      (FUN_002B0AC0), packed by the render-state flush FUN_002AD1DC through the table 0x615E30 (0, 0x80, 0xC0) into
      the state word at VU mem 34.x; with bit 0x80 the program sets each strip vertex's ADC bit from the sign of the
      screen-space cross product, its parity flipping every vertex from the batch start, and with `back` (bit 0x40) a
      batch's even triangles survive only when counter-clockwise on screen (GS y down), i.e. front = CCW as in glTF,
      so `Pass::AdditiveCulled` culls the glTF clockwise side. Whether the arrow's strips keep that parity depends on
      how its `.mesh` TRISTRIP / TRISTRIP2 lists become VU batches (GU-69). The pass was not checked on screen (2026-12-06:
      the Bucktown race with `--script "18.2:1:0;2.8:-1:0" --simulate 1260 --shot` stops the player 56 m short of
      checkpoint 0 at (−168, 7, −77): no arrow (type 1 draws none, as ported) and no visible flares or disc. The
      band across the road and the patches at the frame bottom appear without a race too (`--spawn -156.5,-20.7,0`),
      so they are city rendering faults, not markers. `cp.mccp` makes the ported parts nearly invisible by data:
      `m_smoke1Color` (0.079, 0, 0.092, 0.18) for the flares, inner disc alpha 0, outer disc (0, 0.33, 1, 0.24).  The
      marker "smoke" is a glow, now ported (`glow.rs`, 2026-12-06): one glow per drawn marker per frame
      (FUN_00255458: billboard position + rand·0.1 along x, size 0.4 + 0.2·rand, min(`m_innerDiscColor1`·3, 1), flags 3)
      through FUN_002541B0 / FUN_00251AA8 and the soft-glow, star and far-sprite passes with the variant's
      `glowCondition` blend; the point sprites are world-size camera-facing quads (GU-53's sprite program); the star
      rotation is right-handed about the camera's z row (scratchpad 0x70000630, the backward axis; FUN_0023F8B8 builds a
      row-vector axis-angle matrix), turning right toward up, as ported (resolved 2026-12-07); the entry size scale
      +0x368 is written at 0x2521D4 and read by no pass of FUN_00252520 (resolved 2026-12-07). Rechecked on screen: at 56 m the flare shows as a thin white column
      and the outer disc as a blue tint on the road; the glow is a few pixels at that range, as its traced size gives.
      The arrow (and its stripe pass) is not drawn in this type-1 race, so it stays unchecked) The flare height and inner disc radius are marker +0x70 / +0x6C, 300 / 5 from the constructor
      (0x3C9730 / 0x3C9734, the only stores in the checkpoint class's methods 0x3C9600..0x3CA400; resolved 2026-12-07). The discs now use the marker's ground-dropped matrix +0xC0
      (FUN_003C9E30: a ±1 m probe, up = the ground normal, x = up × X, at the marker position; ported,
      `markers::ground_rows`). The discs' vertex colours are traced
      ((c·255 & 0xFE) / 2, alpha (a·255 + 1) / 2) and drawn with normal blend. The icon takes `m_iconColor` the same way (black at 0.36 alpha in `cp.mccp`, so
      it is nearly invisible)
- [x] GU-47 Finish slide rolls the car: resolved 2026-12-02 (the tyre / damper moment reference, GU-16, is now the
      traced instance position + R·CoM; the 350Z's full-lock handbrake slide from 95 km/h and the finish slide now spin
      flat, roll < 0.1 rad). Before: the finish mode (car +0x15C bit 2, ported from FUN_002DDBD8: full brake, no
      throttle, handbrake = forward speed / speed, full steering lock in the finish steering's sign) rolls the
      350Z over from 92 km/h in the engine (a one-checkpoint test race on Detroit's `dt_circuit_hard_allin` start).
      The inputs are traced, and the same happens with the pad (full lock, handbrake and brake from 95 km/h on the
      same road, `--script "3.2:1:0;6:-1:1:h"`): 12° of roll within 0.3 s, then the hull scrapes the road and the
      car trips. So it is the car sim's roll response to a locked-rear slide, not the finish mode; whether the PS2
      keeps the car upright there (tyre, roll damping or the arcade layer) needs a comparison with the game
- [x] GU-46 Pre-race camera as the view: resolved 2026-12-02. The pre-race start (race vtable +0xD4 FUN_003DF0F0 →
      FUN_003DF1E0 → FUN_00518830) makes it each player's camera; it plays in the pre-race and stays the view until
      the `CameraTransition` point (race +0x740: 0 `EndOfPreRaceCamera` (924 races), its end, in the state 2
      update; 1 `CountDownStart`, FUN_003EDD08; 2 `Go`, FUN_003EDF18), where FUN_00517490(2.0, view, 3) blends to
      the player's camera over 2 s (mode 3; BlendGoal 1). The later per-frame FUN_00517490 calls
      do not cut the running blend: the manager's current camera is then the transition camera, so FUN_0031F0D8
      calls FUN_00320050, which only records the same target as pending (+0xA8); the blend lerps FOV, near and far
      from (40, 0.5, 600) by the eased t (FUN_0031F508). All ported
- [x] GU-45 Race clock (closed 2026-12-07; the two dependent pieces re-homed to A-07 and X-13): the pre-race / countdown / racing clock is traced and ported (`race::RaceClock`, race.md
      "Race clock"), including the pre-race camera's length (the `CameraNode` entry for the racer count,
      `anim/<name>.anim` frames / 30, used when there is no intro cutscene; its playback is ported, GU-46). `AudioDelayCountdown`'s speech-length countdown waits on the race speech (only
      `dt_ordered_easy_downtown_race01` sets the flag; its other effect, a countdown of at least 0.5 s, cannot change that
      race's 3.0 s; re-homed to A-07), and the start-line mode's +0x14C bit 2 (`BO`, the burnout start locked) comes
      from the career unlocks (FUN_002DF9A0 → FUN_004D4788), clear like the other ability bits until the career is
      ported (re-homed to X-13). Also ported: the player's input-off flag (FUN_0051A700 → FUN_00514240:
      player +0x78; while set FUN_00513B58 skips the control update FUN_00517638, so the pad writes nothing; set in
      the pre-race, cleared once the countdown's timer passes 0.5 s; `Car::input_off`). Ported: the start-line mode (car +0x15C bit 0, `Car::start_line`,
      vehicle-arcade.md "Start-line mode": neutral and full brake, or first gear with the handbrake for a launch, the
      burnout ramp at the tune's +0xAC = 2.5/s), held from the pre-race to "go". The checkpoint tests run
      every unpaused frame in every state (FUN_003EAFA0 → race vtable +0x40), as ported
- [x] GU-44 Racer count for one player: resolved 2026-12-02. FUN_003D8A88 counts the local players (DAT_00619B10
      +0x4C) whose byte +0x13A (player stride 0x2C from +0x114, so player +0x26) is 0, plus the opponents not of
      vehicle class 9 (`copcar`). The front end's view setup FUN_003211D0 (`FeView`) calls FUN_00321778: player count
      1, player 0's byte = 1 (not joined), +0x3D8 = 0; the press-start handler FUN_001B2480 stores the controller
      index (+0x3DC) and clears that player's byte (DAT_00619B14 instead in mode 7). One joined player is therefore
      one racer, as `race::racer_count` counts
- [x] GU-43 Cutscene camera near / far: resolved 2026-12-02. The scene camera's callback is FUN_0026C550 (stored at
      0x26D028): it copies the 4 × 3 matrix into the cutscene manager's camera (DAT_00615BC8 +4, a root camera
      FUN_0031EC58 with near 0.5 and far 600; its vtable 0x625568 overrides only stubs) and sets FOV +0x88 =
      fov × 0.734867. The engine uses those (`cutscene::CAMERA_*`)
- [x] GU-37 Reflect texgen V sign: resolved 2026-12-02. Program 14's clip space is mem 4..7 × 12..15, the same
      view-projection program 21 offsets in clip xy by the projection's [0][0] / [1][1] (corner table, vu1.md); the
      projection FUN_005311F0 is GL-style with [1][1] = +1 / tan (camera.md), so clip y is up as in the engine's NDC and
      the flip to GS screen rows is in the mem 8 / 9 screen mapping. Texture t grows downward in both (the export keeps
      the PS2 row order), so the engine uses the formula unchanged
- [x] GU-36 SCREAM stop and child-sound details: resolved 2026-12-01. The EE's sound stop (FUN_0044CFC8 → command
      0x4005, FUN_003C8990) reaches SNDSCRM 0x50BC → SCREAM export 24 (0x94F0) → StopSound 0xB068(handler, 1, 0):
      not immediate, so the on-stop section runs or the voices release (as ported; 0x4004 is export 23, continue).
      Child sounds (0x5300 → 0x3600, flags 0x7C) play at the grain's volume × the parent's handler volume, take the
      parent's pan (the grain's pan is stored at +0x0E and unused), bend and registers; ported.
- [x] GU-33 Bike tyre size: resolved: the draw object's +0x14 is the vehicle model object M from the car pack, and
      its +0xE4 byte is pack data, 1 on the 15 two-wheelers and 0 on the 79 cars; with it set, the setup FUN_002F6BF8
      stores the scales (1, 2·y, 2·y), y = the wheel bone's rest height (whl_front from M+0x3824, whl_rear from
      M+0x3828, bone matrix element 10), which the draw (0x2F85F0) uses for the front / rear tyre: the tyre's radius
      is the hub height at the model's own width (the export does this; e.g. the Aprilia 0.573 / 0.617). The setup
      then copies the rear bone's rest matrix over the front one's (FUN_002F6BF8, after the front scale), not
      followed further. Bike rims and widths traced (the
      per-wheel matrices in FUN_002F8580): with +0xE4 set, the camber (+0x12EC / +0x12F0) and the tyre offset
      (+0x12DC / +0x12E0) are forced to 0 and the (1, 2y, 2y) scale multiplies the wheel bone's spin matrix (the
      rotation by the wheel angle +0x13C) instead of the wheel frame as on cars; the right-side array M+0x3844 is
      empty on bikes. The car setup (0x2C6764..0x2C6960) stores no rim size beside the tyre fields
      (+0x12CC..+0x12D8 width / diameter, +0x12DC / +0x12E0 tyre offsets from `TireOffset` via FUN_00301398,
      +0x12E4 / +0x12E8 from the wheel bones' positions). Traced for cars: the parts draw FUN_00304278 draws the rim
      (model +0xCC) with the tyre's wheel matrix after scaling its two radial rows by the profile ratio
      (FUN_002CA708; car-definition.md), so it is centred in the tyre at the tyre's width; the export does this for
      the 79 cars. The bike branch of that draw (+0xE4 set, from 0x30584C): the
      wheel's joint matrix (already (1, 2y, 2y) from FUN_002F8580) gets its x row × (vehicle +0x11D8 = 0.89) × 4·v
      for both the tyre (+0xC4 / +0xC8) and the rim (+0xCC), and the rim's radial rows × vehicle +0x11D4 = 0.85
      for choppers (vehicle class 5, FUN_004B21D0 on model +0x3818) or +0x11D0 = 0.7 otherwise (constants set by
      the car setup at 0x2C59E8; they match the chopper / street-bike tyres' inner / outer ratios), so the bike rim
      fills the tyre's opening. v = +0x24 of the object at record +0x40 of model +0xDC → +8 (0x44-byte records by the
      wheel's bone index; the model is pack root +0x08), read by `CarDefinition.ReadBikeWheelWidths` (Aprilia front
      0.08, rear 0.11). The export now builds bike tyres and rims this way (the bike list is front, rear; class from
      `vehicle.lst`)
- [x] GU-32 Camera effects (K-02) gate conditions, traced (camera.md "Camera effects"): car +0x15C bit 2 (special
      modes, 0 in free driving), DAT_006199F0 +4 == 3 (the game state machine's pause), the player +0xEC object
      (+0x2C 0 / +0x30 −1 at start); during a transition the effects apply to the blended transition camera
- [x] GU-31 Light-card shader 0x007B2258 (light cards, smoke columns, fire; found by the golden renders: they were
      exported untextured and drawn as dark quads): its base texture is taken from the +0x10 slot record's +0
      (the card gradient, e.g. the light cone of s_prop_light_card_01x; `CityMaterials.CardTag`). The other fields
      (+0x08 → a 16-byte header with an embedded tint shader holding a second texture, +0x1C UV parameters) are not
      traced. Its class ID (+0x04 = 0x13) is `city_flarebg` / `city_flarelightmap`, whose PS2 template gives the
      draw state now used (`Pass::Card`): blendset normal, colorwrite rgb, alphafunc less with alpharef 0 and
      failalpha rgbaonly, i.e. every texel writes colour and none writes depth. UV scrolling (slides / slidet
      waveforms %1 / %2) is ported (below). Still interim: the template's tint (basecolor %3..%6) is not applied. Traced so far: class
      0x13's vtable 0x62F5D0 (set by Shader_FixupPoly case 0x13 after Shader_FixupLayered) is shared with the car
      caliper shader: its constructor FUN_003B9398 registers `caliperR/G/B/A` (defaults 1, 0.1, 0.1, 1) and keeps
      their parameter indices in bytes +0x30..+0x33, and its draw FUN_003B94E8 sets the GS constant colour
      (0x70000080) from the runtime parameter array at those indices (alpha (a·255 + 1) / 2). In packed prop
      shaders those bytes hold the inline template name instead (`city…`: 0x63 0x69 0x74 0x79, checked in the
      Atlanta midnight props, so slots 99 / 105 / 116 / 121), and the parameter registry (FUN_002B3290 /
      FUN_002B31E8) is a per-shader-type list, so those slots lie past any 4-entry caliper list. The draw is vtable
      slot +0x3C, called by the wrappers FUN_002AFC88 / FUN_002AFCF0 with the caller's parameter array as a1 and
      0x70E528 as a2; the prop renderer reaches them through function pointers, not followed. So the flare's
      effective tint depends on that runtime array and is not determinable statically; +0x1C points at two waveform records
      ({0, 1.0, 0x200}) that look like the slides / slidet scrolls; the waveform evaluator is traced (city.md "Shader
      waveforms": 0x200 is a parameter reference, and an amplitude [0] of 0 makes the result the constant [4]), and
      the records are decoded: +0x1C is the parser's 6-pointer container (+0x04 `scales`, +0x08 `slides`, +0x10
      `slidet`, +0x14 rotation ×2π, per FUN_002B0AC0 / FUN_002AF440), and every card record is `linear` with
      [1] = 1.0, [2] = parameter ref 0x200 (the second array's index 0), [3] = [4] = 0, so each value is a·P with
      a = [0]: `slidet` a = 0 everywhere, `slides` a = 0, 0.1, 0.15, 0.4 or 1.6. P is DAT_0070E528[0], the game
      clock DAT_0070E524 in seconds (zeroed at 0x4333D0, advanced by the frame time in FUN_00433440, copied at
      0x1A3870; FUN_002B1F40's callers pass 0x70E528), and FUN_002AF440 adds the values to the texture matrix's
      U / V translation, wrapped into [0, 1]. Ported: `CityMaterials.CardScroll` exports a·b per card (cards that
      share a texture but scroll differently get their own material key), `extras.mc3.uvScroll` carries it, and
      scene.wgsl samples the base at uv0 + fract(scroll · clock) with the engine's accumulated frame-time clock.
      Tokyo's prop cards do not scroll. The sign arrows and ocean planes use the named class 0x7A1F58 with the same
      +0x10 texture slot and are textured the same way. Resolved 2026-12-02: the tint is the template's compiled `basecolor` (city.md
      "Compiled render states": +0x08 is the first pass record, not a tint shader; the state stream's state 8 is
      replayed by FUN_002B1F40 after FUN_003B94E8's parameter-array write, so it always wins). Ported:
      `CityMaterials.StateBaseColor`, exported as the card material's colour factor (r / 255, g / 255, b / 255,
      A / 128)
- [x] GU-30 Prop physics (W-04): resolved 2026-12-07. The archetypes, bounds and placements are read from the data. Ported (resolved
      2026-12-07, city.md "Contact materials" / "Prop activation"):
      - activation: an inactive prop is a static level object (state 2), a fixed body solid for every object,
        AI cars and debris included;
        FUN_004EACC0 asks each object of a contact pair (prop vt+0x70 FUN_00388880 → FUN_004DF520) and activates it
        when the pair's summed contact impulse exceeds K · √mass (K from vt+0x68 FUN_00388F00: archetype +0x90 on
        kind 3, 250 on the gas pumps, otherwise the constant DAT_006160A4 = 30), then solves the step again with it
        dynamic (FUN_004EB360); the port re-runs the Rapier step from the saved dynamic bodies (`props::saved`,
        `Props::activate`). Trees and `breakwin` (+0x92 = 1) leave the level after the hit that activates them
        (FUN_003889D0; the trees corrected 2026-12-22 against PCSX2, they had stayed fixed: city.md). The online-session flag DAT_00617F50 (network object DAT_00619D5C +0x10 ≥ 0, the local
        slot) that freezes props against non-type-4 objects never applies offline;
      - contact materials: FUN_004DD248 combines a pair as friction max(0, μA · μB) and elasticity min(1, eA · eB)
        (contact +0x3C / +0x40); every material collider multiplies (props with `prop.physicst` 1 / 0, the city
        surfaces through `World::apply_surfaces`, wall 0.5 / 0.2, the car chassis with its bound material), and
        FUN_003888C0's +0x94 (0.2 on lights) replaces the elasticity of their contacts (`props::ContactHooks`). A
        350Z (BoundFriction 0.15) now slides on walls at μ 0.075 where the averaged interim gave 0.575 (observed: after
        a 192 km/h head-on hit at full throttle the nose rides up the wall and rests pitched ~33°; not compared with
        the game yet);
      - gravity is the archetype's +0x3C scale (2.0, FUN_004DB7C8).
      - centre of mass (resolved 2026-12-07): the body sits at the placement + R · (bound +0x2C when its flag +7
        is set, else 0) (FUN_004DAE98, as for the car's bound), and the archetype inertia is about that point (the
        trash can's 18.7 / 4.08 / 18.7 is its 50 kg box about the base), so most props pivot at their base and
        gravity (×2) acts there; the port had used the +0x20 centroid.
      - box bounds (type 2) carry one material id at +0x1A0 (vt+0x44 / vt+0x4C → vt+0x30 0x5CDA90 →
        FUN_003A3FD8; resolved 2026-12-07): `prop` on every shipped box, exported as the shape's `surface`.
      - level states (resolved 2026-12-07): the level's per-object state byte (DAT_00619EEC +0x20, by instance id)
        is 1 or 5 for active objects (FUN_004E0098 returns their 0x2C0-byte record at level +0x40, body at +0x14), 2
        for inactive ones (+0x50 records; FUN_004EB558 activates only state 2), 0 / 3 for the +0x34 / +0x60 tables;
        so the zero threshold of vt+0x6C (states 1 / 5) only meets props that are already active;
      - the re-solve (resolved 2026-12-07): FUN_004DE3A0 applies each of the pair's stored contact impulses scaled by
        T / |J| to both sides, then FUN_004EB360 solves the pair again with the prop active; the port re-runs the
        whole Rapier step with the prop dynamic, which ends in the same relative normal velocity for the props'
        inelastic contacts (kinematic trains get one zero-motion step then).
      - the garage doors (resolved 2026-12-07): classes 9, 10 and 23 register through their vt+0x5C / reset
        FUN_00388318 → level vt+0x88 FUN_004E39C8 as state 2 (inactive), but class 19 (vtable 0x62D290 / 0x62D300,
        only the `*_prop_anim_garagedoor_01x` doors) registers through vt+0x5C FUN_00390A08 → level vt+0x84
        FUN_004E3918 as state 0, the static table, which its reset keeps and FUN_004EB558 never activates. So the
        doors (mass 0, or 1.4e-6 with 1 / mass 704,635 in Atlanta) never move and count as static for the car's
        collision damage (GU-51); the port keeps class-19 bodies fixed (`stays`; the earlier mass ≤ 0 test missed
        Atlanta's doors).
      Known divergence: the activation re-run moves kinematic trains zero distance for that one step.
- [x] GU-12 Car runtime textures shown as preview colours (template-name heuristics, `CarDefinition.PreviewColour`).
      The paint itself is ported (R-11: paint jobs, the `__metalflake__` map with its reflected lights, the vinyl
      `__decal__`), and every lit template is now coloured by the rig (R-13). **Resolved 2026-12-07: the car's own
      textures.** `vp_<car>_trim` (rubber, the emissive lights, trim parts), `window` and `noalpha` are resident in the
      car pack: texture objects (tag 0x007A14A0 = the city class 0x007A2320 in the car tag set) laid out like the city
      ones, name pointer +0x78; the image fixup FUN_002BA7E0 keeps a level slot's pointer when its handle (slot +8)
      has no pack bits, which holds for all of them (handle 0), and the texels follow the 0x90-byte header the slot
      points at (PSMT8 swizzled as PSMCT32, CLUT after the indices). The word 0x8000030E read earlier as a stream
      handle is +0x7C, beside the name, not a level slot. A binding uses the pack's texture unless the texture library
      holds the name (FUN_002B6DC0 → FUN_002B66F0: dictionaries 0x6BE790 / 0x6BE778, filled only with the shared car
      textures by FUN_002CADB0 and the library's own runtime textures). `CarDefinition.ReadPackTextures`, the car
      loader binds them (all 94 cars; names vary: `vp_hummer_trim`, the G55 uses `vp_g500_03_trim`, the Z06's is
      `vp_corvettez06_03`), `mc3de car … --textures <dir>` exports them, test `Car_packs_hold_their_trim_texture`.
      The shader table is now read for every car (its tag is matched in the pack's tag set: the `vp_d_*` cars and
      SL500/SL55 had fallen back to the by-order heuristic). A texture bound by several templates gets a material key
      per template (so each keeps its first pass, R-13; the glTF writes the image once). The glass colour is traced
      (2026-12-07): `colored_glass` (shader class 0x0E, vtable 0x62F838) keeps its template call's colour as floats at
      instance +0x50..+0x5C (argument / 2 / 255, FUN_003B7160), and its draw setup (vt+0x3C FUN_003B73B8) writes them
      as state 8 (`basecolor`): r, g, b = (int)(f·255), a = ((int)(a·255) + 1) >> 1; its `window` texture is the
      pack's flat white mask, so the lens is that colour × the rig (the 350Z's taillight lens (127, 5, 5, 125),
      its headlight glass (5, 5, 5, 100)). `CarDefinition.ReadGlassColours`; the loader binds `window` for these
      instances with a key per shader and their colour as the first pass's `basecolor` (test
      `Colored_glass_instances_carry_their_colour`). The +0x40 light mode (1 headlight, 2 brakelight) raises the
      rig ambient by the registry's `coloredglass_headlightval` / `_brakelightval` (default 0) when those lights
      are on (ported 2026-12-21, GU-172). `car_window` (class 0x0D, vtable 0x62F7E0,
      FUN_003C3DE8) sets `basecolor` from the car registry's `tintR..A` (class defaults 0.25, 0.285, 0.25, 0.5 in
      every pack with a car_window, FUN_003B7820 / FUN_003B7AE8) and binds the library's `none` texture
      (`car_window_blank_dmg` when `WindowsBroken`). **`none` traced (2026-12-07):** FUN_002B9B88 → FUN_002B7038 builds
      the library's texture of that name (and of any name that fails to load) as an 8 × 8 PSMT4 image with index 0
      everywhere and all 16 palette entries (255, 255, 255, 0x80): opaque white (`nonresident` gets black). The
      loader binds it white for the rig-lit templates (`car_window`: rig × the registry tint
      (`CarDefinition.ReadWindowTint` / `ReadRegistryValue`), 50 % alpha; `black_matte`), and every instance's
      first-pass state list (instance +8, FUN_002B1F40 format) now supplies its own `basecolor` (state 8, the
      template arguments substituted: `black_matte`'s `tint` 0 → black; `CarDefinition.ReadShaderStates`; test
      `Window_tint_and_instance_states`). The windows' pass-2 Fresnel env map (`WinFresnel*`) is drawn since R-13
      with the car's own values (vu1.md "A car's windows"). **Texture objects in the arrays (2026-12-07):** a shader instance's texture array (+0x10) holds
      by-name bindings (0x007A1260) or the pack's resident texture objects themselves (tag 0x007A14A0, name +0x78):
      the H2's rubber points at `vp_h2_03_trim`, most `colored_glass` at `window`, `distort` at `noalpha`;
      `CarDefinition.ReadShaderBindings` reads both, which textured every rubber / default_shiny / lit_textured /
      colored_glass / emissive instance that had fallen back (test extended). **Still a preview colour (all 94 cars
      probed): only instances whose bindings are all runtime slots**, resolved by the library lookup FUN_003B5C50
      (`__static_envmap__` → `fx_static_envmap_{day,night}.tex` by DAT_00619B10 +4; `__rider_skin_specular__` →
      library +0x1C; `__metalflake__` → DAT_00616220; `__decal__` / `__logo__` / `__licenseplate__` → library +0x10
      / +8 / +0xC; any other name by FUN_002B9B88):
      - `__decal__`, `__logo__`, `__licenseplate__`: per-car images the customisation resource FUN_002C55A0 creates
        (+0x1808 / +0x180C / +0x1810, PSMT8) and the car fixup FUN_003073AC installs through FUN_003B5E28 /
        FUN_003B5E88 / FUN_003B5EE8 (cleared by FUN_00302264). The logo is 8 × 8 all-zero (transparent) unless
        resource +0x1220 is set (then 128 or 256 square, drawn by FUN_002C966C, not yet read): `masked_chrome` /
        `car_decal` instances with only `__logo__` (car_decal ×177, masked_chrome ×223 material uses). The plate is
        128 × 64 with an all-0xFF palette, composed by FUN_002C8DF8: the background image chosen from the
        DAT_006160CC +0x1C table by FUN_002CA778 (clamped 0..0x5F; plate style table 0x70FC40, stride 0x4C:
        +0 x, +4 y, +8 glyph count) and 16 × 32 glyphs from the +0x20 font table for the text bytes at +0x1172
        (`licenseplate` ×123). **Plate ported (2026-12-07):** `mc3_assets::plate` composes it exactly (customisation.md
        "Licence plates"; the stock 350Z's California `4DJE542`), the export tags the template's material
        `extras.mc3.slot` (now for every runtime-slot-only key: `Model.Slots`, the first slot) and the engine binds
        the car's plate (tests in `plate.rs`). **Blank logos ported:** FUN_002C966C copies each strip's whole CLUT
        and indices from the chosen logo; logo 0 (`dcl_blank_lg` / `_sm`) uses only index 126 and it and entry 0 have
        alpha 0, so with every `Logos` 0 and no `UseCustomLogos*` (all stock configs) the image is fully transparent:
        the engine binds a transparent texture (`plate::car_logos`; the 350Z's empty rear-window and bumper logo
        spots vanish). **Chosen logos ported (2026-12-07):** FUN_002C966C's 14 strips from the `big` / `logos` texture
        objects resident in decal.pck (`plate::car_logos`, customisation.md; 14 stock carcfgs choose logos, e.g. the
        Saleen's `dcl_mftr_saleen_lg`; test `logo_strips_follow_the_carcfg`). Only the custom logo text
        (`UseCustomLogosFront` / `Rear`, the font path) keeps the preview colour: no shipped carcfg sets it.
      - `__envmap__` (chrome / aa_chrome / exhaust_chrome / more_chrome_wheel_hi_lod): the 256 × 256 render target
        of FUN_00561540, traced and drawn (2026-12-13, vu1.md "The environment map", R-11; carpaint's pass 3 uses
        it); `chrome` / `aa_chrome` / `exhaust_chrome` sample it through program 6's texgen (R-11, vu1.md table).
      - `__specular__` (chrome / aa_chrome / exhaust_chrome ×85): a 64 × 64 32-bit target `specular` (FUN_003B5214)
        redrawn by FUN_003B53A8 in pass 0x100 (orthographic −1..1, view negated, blend preset 0xE) from DAT_00615B40
        +0x1D0 → +0x28, the env-map manager's colour target: the map reduced, × 127 / 128 in RGB. Ported (R-11,
        2026-12-13, vu1.md "Program 6's batch entry").
      - `__metalflake__` outside carpaint (`aa_trim` ×257, `carpaint_novinyl`): DAT_00616220, with `aa_trim`'s
        registry tint `trim_color_r..a` (default 1, FUN_003BB414 → instance +0x30..+0x33). **Ported (2026-12-07):**
        both draw it through VU program 6's texgen loop (0x160..0x1AD), (s, t) = scale · (mem 53.x · clip.xy + the
        normal's clip xy) + slide, mem 53 from the class's draw setup (`aa_trim` FUN_003BB620: 0.439 and the rig ambient
        lifted by `trim_color_a`; `carpaint_novinyl` FUN_003B6FF0: CarPaintEnvScale), vu1.md "Program 6's batch entry".
        `CarDefinition.MetalflakeTexgen` / `ReadTrimTint`, exported as `extras.mc3.texgen`; the engine binds the paint
        map there (`Layer::Rig { texgen }`, scene.wgsl flags bit 5); test `Metalflake_slots_carry_their_texgen`.
        **`carpaint_novinyl`'s pass 2 ported (2026-12-20):** %1 is not a runtime slot: each instance's second pass layer
        (instance +0x24) holds `__envmap__` as the pack compiled it, in all 24 packs that have the class (the taillight
        casings' switch sub-shader 0 and the bikes' paint; masked_chrome's pattern). Program 7 (`lighting none`,
        pass 1's texgen, `modulate2x`, basecolor 255, normal blend) lays the map × 255 / 128 over pass 1 by its alpha ×
        ⌊128 · F⌋ / 128, F = clamp((n_c.w + 1) · 0.99, 0.2, 0.9): the class setup FUN_003B6FF0 → FUN_003B5FF0 uploads
        mem 53 = the registry's (CarPaintEnvScale, FresnelMin, FresnelMax, FresnelScale) unhalved, defaults
        (0, 0.2, 0.9, 0.99) from FUN_003B6EA8, which no pack overrides. `Model.PaintFresnel` → `extras.mc3.paintFresnel`
        → `RigPasses::PaintFresnel`, scene.wgsl flags bit 23, `envmap::paint_fresnel` (test
        `novinyl_paint_takes_the_map_by_its_fresnel_alpha`).
      - `carpaint` itself: its passes are drawn by the engine (R-11); only the export's base colour is the preview.
      Bindings naming `none` keep the white `none` path; `wheel_inner`'s are lit by their own black basecolor (GU-169).
      **Closed 2026-12-20.** No runtime slot is drawn with a preview colour in the engine: the plate, logos and custom
      window lettering (customisation.md "Custom window lettering", `plate::car_logos`), `__envmap__`, `__specular__`
      and `__metalflake__` are all bound, and `carpaint_novinyl`'s pass 2 is drawn. The preview colours remain only as
      the export's 1 × 1 placeholders for other glTF viewers (PC-only). Verified by the unit tests named above, the 24
      re-exported packs carrying `paintFresnel`, cargo / dotnet tests and the 8 goldens (no visible change at their
      distance); not compared with the PS2 game. The other car templates' undrawn second passes are GU-172.

## Done: Hear the Game

Engine audio: decoded PS-ADPCM sound banks and music streams, the car's engine sound from its `.td` table,
skids, impacts, gear shifts and in-game music, with the STREAMS.DAT name hash solved. Items: P-04, A-01..A-06,
F-103, F-105 (partial where the game's own rules are not yet traced).

## Done: The Complete World

All four cities (Atlanta, Detroit, San Diego, Tokyo) rendered completely, with sky, fog and the nine
time-of-day/weather variants, switchable at runtime. Items: F-32, R-05, F-35, F-41, R-14, W-01. **Reached**;
leftovers tracked in their items: water shader (R-09), colour filter and lighting (R-14); the black blocks of F-32 were the exporter (closed).

## Done: Drive in Atlanta

Free-roam Atlanta with the complete city, a player car on the city collision, keyboard/gamepad driving and
the game's chase camera. **Status: playable first version reached** (drive the 350Z around Atlanta); remaining
for the milestone moved to The Complete World (F-32 ground patches). Items: F-32, F-36, F-61 (partial), R-05 (Atlanta), I-01, V-01, V-03, K-01.
The physics model starts simple (V-02 parity comes from X-08 later).

---

## 1. Disc, archives and asset pipeline (`P`)

- [x] P-01 Extract the dual-layer PS2 ISO (layer 1 ISO9660 at L0-16)
- [x] P-02 DAVE/Dave archives: 6-bit packed names, prefix sharing, raw DEFLATE (ASSETS, TEXTURE, BANKS)
- [x] P-03 Hash archive (STREAMS.DAT) entries readable
- [x] P-04 STREAMS.DAT name hash function found (FUN_004F9298 over the path + ".rsm") and names recovered from the
      playlists: 1,762 of 2,213 (all music, ambiences, engine revs; 451 speech streams unnamed)
- [x] P-05 Inventory every file type in ASSETS.DAT with decode status (generated table in `docs/formats/`):
      `mc3de inventory` -> `docs/formats/inventory.md` (248 types, 23 with a reader or traced layout)
- [x] P-06 One-step setup: `mc3de setup <iso>` that validates the disc (SLES-53717 hash), extracts and exports
      all engine assets into a game folder (`Ps2Iso` + `DiscCheck`; runs world, audio, strings and every car glTF
      into `out/engine`; extraction resumes)
- [x] P-07 Engine asset container format decided beyond single `.glb` files (packages/indices for streaming)
      (decided, 2026-12-13, the user's call: keep loose `.glb` files. The engine loads a whole city at once and the PC
      holds it, so per-city packages with an index wait until load time or memory calls for streaming)
- [x] P-08 Export is deterministic and incremental (re-run only what changed) (deterministic: a second full `world`
      export into another folder is byte-identical (76 files). Incremental: `ExportStamps` (`.export-stamps.json` per
      output folder; stamp = tool build module ids + the archives' sizes and timestamps) skips `world` variants and
      collision, `setup`'s model exports (cars, trains, reflector) and its whole-command steps (`audio`, `strings`,
      `hud`, `screens`, the `extract` filters) when up to date; `--force` re-exports. Measured: `setup` 86 s after a
      tool rebuild, 0.9 s on the next run)
- [x] P-09 Support NTSC-U (SLUS) / other regions, or explicitly reject them with a message (rejected: every
      address and layout is reversed from SLES_537.17, so `DiscCheck` names the region found and stops)
- [x] P-10 Export runs in a reasonable time for the whole disc (progress reporting, parallelism): measured on
      the dev machine, world 55 s (36 variants), audio 4 s, strings and each of the 94 cars under 1 s; the whole
      setup export step took 69 s; setup prints per-file, per-variant and per-car progress. Parallelism not needed
      (archives are read through one seekable stream each, so it would need one reader per worker)

## 2. Asset formats — decode and export (`F`)

### Textures and images
- [x] F-01 `.tex` (1,718): palettised formats, mips, PNG export
- [x] F-02 pf05 `.ppf` vehicle packs: slot headers, PSMT8/PSMT4 swizzle, CSM1 CLUT, PS2 alpha
- [x] F-03 City streamed textures (TEXTURE.DAT `.ppf` + per-level stream pointers), 3,061 in Atlanta
- [x] F-04 Multi-level city textures with scrambled mips: level 0 is correct everywhere. `mc3de citytex --all-levels`
      compares each level 1 with level 0 box-downscaled over the four cities' midnight variants (Atlanta 2,862,
      Tokyo 3,845, Detroit 3,157, San Diego 2,641; median mean difference 2.9/255). The outliers are either bright
      signs (content) or **level 1 of small PSMT4 textures (16×16, 32×32)**, which mis-decode because those mips share a
      GS upload block; that only affects exporting PS2 mips (F-05), since the engine uses level 0
- [x] F-05 Mipmaps exported for all textures (or generated) and used by the engine: the engine generates them (R-07),
      and the PS2's own levels now decode exactly (closed 2026-12-07): the city upload FUN_002B7ED8 sends each level
      to fresh GS blocks as the image its level word +0x08 names (log2 width, log2 height, format: PSMCT32 for most,
      the texture's own PSMT4 / PSMT8 for the smallest, which are therefore linear), with buffer width ⌈w / 64⌉, and
      samples it with the TEX0's TBW; `Gs.ReadT4AfterUpload` emulates that GS local memory (PSMCT32 block / column
      tables, the PSMT4 page table derived from the level-0 unswizzle; test `GsMemoryTests`), and `CityTextures.Find`
      returns every level (`mc3de citytex --all-levels`). Every level against its parent box-downscaled (Atlanta
      midnight, 3,868 pairs): median 0.8..6.5 / 255 by size; the 16 × 16 PSMT4 levels that were scrambled (37.3) now
      3.9. TEX1's L / K are traced (R-23). The city exports carry them and the PS2 look uses them (R-23).
- [x] F-06 `.fonttex` (24) font textures and glyph metrics decoded with the loader (FUN_002BC048) and
      draw semantics: header fields, glyph offsets and the `_NNs` outline pages (docs/formats/strings.md)
- [x] F-07 `texture/` folder and `vehicle/shared_texture`, `shared_stripes` (vinyls, decals) decoded (partial: every `.tex`
      (1,718, incl. `texture/`) converts; `resources/vehicle/decal.ppf` gives 143 textures from its slots' object
      areas; `shared_tex.ppf` only 4 of 21 slots: slots 0-16 hold texel data without an object area, laid out by
      `psx2icon/shared_tex.xbpmap` (slot, offset, name, size); the same images are plain `.tex` files in
      `vehicle/shared_texture/texture/`, which the car export now binds by name; vinyl artwork packs are Flash `.pck` files (F-90).
      Census of the 42 xbpmap entries:
      - 4 are byte-identical to their `.tex` texels;
      - 23 have a `.tex` twin whose bytes differ (the slot copy is presumably GS-swizzled);
      - 13 are `head_*` FX head entries whose textures live under `fx/`;
      - `wingswest_logo_00` (288 bytes) and `sinal_light_00` exist only in the slots, but no model references them (their
        names appear only in `shared_vehicle_textures.txt`, the xbpmap and the decal.pck registry), so nothing draws them.
      The port draws every referenced shared image from its `.tex` twin; whether the 23 differing slot copies are the
      same images is GU-39)
- [x] F-08 `psx2icon` memory-card icon (only for a faithful "save icon" look; optional): `.psi` model + RLE
      texture and `icon.sys` (Ps2Icon / Ps2IconSys, psx2icon.md); the game builds its own icon.sys (FUN_001AE1C8)

### Models and geometry
- [x] F-10 Text models `.type` / `.mesh` / `.skel` (65 models; fx, traffic cars)
- [x] F-11 Compiled VIF meshes (`*.mesh.pck`, embedded car bodies, city meshes, rims, tyres)
- [x] F-12 Strip ADC flags (car normals; city +2 vector; bit 0 of U in V2-16/V4-16)
- [x] F-13 Car definition: shader table, texture bindings, LOD descriptors, mesh names, wheel positions
- [x] F-14 Stock wheels from `.carcfg` (tyre model/profile/width, rim model/size)
- [x] F-15 Car skeleton / bone hierarchy (suspension arms, axles, pop-up lights, doors, hoods)
      (partial: node records decoded (car-definition.md: names and indices incl. `drop_shadow` 16), and the skeleton
      itself (type record +0x68: 0x44-byte bones with parent, offset, Euler rotation; `CarDefinition.ReadSkeleton`,
      tested on every car; the node records are bone tags with index = bone + 1), the mesh → bone binding (the LOD
      descriptor's bone array, `CarDefinition.MeshBones`) and the rest pose, which the car export now applies (arms,
      trunk / hatch placed instead of hidden); animating the bones in the engine (wheels, suspension, trunk) is R-19)
- [x] F-16 Car LOD 1..n meshes and their switch distances (partial: the car record is a compiled `lodgroup`
      (4 mesh pointers, 4 distances, centre, radius) and the generic selector FUN_002A6018 is traced
      (car-definition.md); the car path is traced: the car draw rewrites the distances each frame from the model's
      30 / 50 / 100 / 110 (all 94 cars), scaled by FOV and a view-angle factor 1..3, and level 3 (no `vlow`) hides
      the car (car-definition.md "LOD selection"); the med / low meshes are exported (`extras.mc3.lod`, rule in
      `extras.mc3.lodRule`) and the engine switches levels each frame by the traced rule (`vehicle::lod_level`))
      Corrected 2026-12-20: only the player's car picked a level; the opponents drew all three on top of each other (boxy
      wheel wells, no tail lights). They now pick theirs as the player's car does (the same draw, FUN_002FD818).
- [x] F-17 Car damage model (closed 2026-12-14; Pulse's blast is G-10's, interims GU-160) (`.damage`, 79 files; deformation, detachable parts, `huddamage`; MC3 has no detachable
      parts, 2026-12-13: no exe string names one, and the 94 race-time car packages' meshes are only the shell, the
      trunk / spoiler bones, the suspension arms and axles, and the bikes' forks, swing arms and handlebars) (from GU-80: a traffic
      18-wheeler's contact callback scales the pair's impulses by 0.45 against a type-11 (blast) object, traffic.md
      "Contact callback"; from GU-52: an explode result, damage object +0x46, starts the player's explosion
      time warper +0x2C8 and its mix event 8, 0x5166C8; it needs a blast from the explosion pool; from V-06: Roar's shockwave is an explosion-pool
      object, FUN_001C2430(0.4, 3, 0, car matrix, 8, −1, owner), abilities.md) (partial: the `.damage`
      zone files are traced and parsed (damage.md, `mc3_assets::damage`: body zones with face-normal / UV sub-zones and
      bounds, window zones). The damage model is traced and ported (`mc3::carsim::damage`, damage.md "Damage model"):
      zone selection from collision contact points, the hit spread table, the 0.75 scratch draw threshold, window
      breaking and full-damage groups. The zone copy writes the damaged vinyl (decal.pck root +8, parallel
      to the clean vinyls at +0xC; both decoded, vinyl.md) into the car's vinyl texture, so drawing damage needs the
      vinyl drawn on the body (R-11).
      Deformation is traced: the carpaint VU program adds per-vertex morph offsets (+86) × the dent of the vertex's zone
      (+128.w & 0xF) × 1.25 / 255 (FUN_002FD2E8 → VU mem 792, damage.md "Deformation"); exported (`_DENT`) and
      drawn for the carpaint and `specular2_dc` parts. The collision response FUN_002D41E8 and its vehDamage tune
      (pack root +0xA0) are ported (`Health`, `Car::collide`, damage.md "Collision damage") and dent the player car's
      zones from its contacts (GU-51). The wreck is ported (`Car::wreck` / `Car::update_wreck`: entry past FatalBlow
      at MaxDamage, the forced brake and steering, DamageOutDelay in real time, then repair and righting in place;
      in fluid the car is not righted). The `death`-surface handler FUN_001BB508 is ported (2026-12-13, damage.md
      "Death surfaces": the death blow, the player's splash 10 `Rust_Mod_Applied` / `hud_you_lose` and
      `Impacts_2:SPLASH`, and the in-fluid recovery: the player's Race Over pause through FUN_003460A0 with the pause
      object's +0xE9, else FUN_0025D978 in place; GU-107 for the contact test), for the player and the local players
      (the AI cars' damage path is ported too, 2026-12-13: the AI damage class 0x631658's callback FUN_0041C420
      calls FUN_002D2CC8, so every racer takes damage, dents, wrecks, wipes out and recovers like the player's; the screen object's vt+0x0C / vt+0x14 around its +0xE9 are the
      shared reference count's add 0x5E82D8 and release 0x4260C8, resolved 2026-12-13; the in-fluid recovery's DAT_00619958 vt+0x0C(1)
      is FUN_001A5278, which queues app state 1 in the manager's 10-entry request ring (+0x0C.., head +0x2C, count
      +0x30; not while state 8 is queued), whose enter FUN_001A56D0 selects the race step (FUN_001A71C8) and sets +4 =
      1: the race keeps running, as in the port; the `gDIP` stat is counted for the local players); the zone texture copy (ported 2026-12-13, damage.md "Drawing": FUN_002C8858's sub-zone rectangles from the damaged
      vinyl into the car's vinyl texture each car update, the clean vinyl back on a reset; `--dent` queues every zone
      as a dev check; the +0x1223 skip flag is FUN_002C55A0's argument 7, the bike-class test FUN_004B2188 from both
      the player's and the racers' vehicle setups, forced on with the cop flags: bikes and cops never draw damage
      into their vinyl, and the engine loads no bikes yet, F-19), the wreck's stat records (ported 2026-12-14: `gOUT` / `nOUT` at a local player's wreck, from the contact, blast and death-surface responses, and `gWIP` / `nWIP` at a wipeout, 0x2D4A3C.. / 0x2D4CF8.., FUN_004BF040(record, key, Add, 1), `Car::stat_counts`) and its rider throw (bikes, F-19), the explosion path (2026-12-13: it needs a blast, argument 7, and blasts come only from the
      Pulse powerup's pool FUN_002BF9F0, itself open under the powerups item with the solver's use of a force contact;
      so it waits for Pulse; 2026-12-14: not only Pulse: FUN_001C2430 with a strength (the gas pumps' flag bit 1) starts one too. Traced (damage.md "Blasts"): the explosion pool's object (+0x40 = 5, freed past 20 = 4 · 5 of +0x44 += dt · rate), the blast's parameters and per-frame growth, the sphere's pair tests by bound type (a car's type-3 hull: FUN_004A07C0's per-polygon force with FUN_002390A8's nearest feature), and the solver's force contacts (left out of the collision solve, applied as −F on the car at the world point, counted as F · dt in the impulse sums the damage callback reads); ported 2026-12-14: `explosion.rs`, the gas pumps' explosions, the forces on the racers' hulls and the blast pair's response with its wreck and explode results (`Car::blast_forces` / `blast_hit`, +0x46 for the wipeout camera), GU-160; flag 2's sparks and chunks (FUN_001C1938) and Roar's shockwave object are ported too; the explosion's draws (2026-12-14, damage.md "Explosion draws": the fireball FUN_001C1F58 / FUN_001C2278 and the flare FUN_001C1190, which is all flag 4's "light" is) and its sound (`Hud_MC3:EXPLOSION`, group 5, 50 / 250 m) are ported; left: Pulse's blast (G-10; flag 8's draw FUN_001C0698 ported 2026-12-14: the ring `fx_shockwave_roar_2` and the roarPtx smoke, `Explosion::shockwave_ring` / `shockwave_smoke`, damage.md "Explosion draws", GU-160; the peds ruled out 2026-12-14: no physics objects, the pedestrian code only queries the level; the loose parts ported 2026-12-14: `PartBodies::blast` / `unblast`, only a thrown record, a plain phInst never activating, damage.md "The peds and the loose parts"; the
      traffic ported 2026-12-14: `traffic_body::blast_parts`, `TrafficBodies::blast` / `unblast`, ×0.45 on an
      18-wheeler's cab; the props ported 2026-12-14: `explosion::Target` / `forces` / `BoxQuads`, `Props::blast` / `unblast`, the window's blast case in
      `breakwin::hit`; GU-160); 2026-12-14 traced (damage.md "The other pair tests"): the sphere FUN_004A00A8, the capsule FUN_004A0368, the box through FUN_004A07C0 on its inline quads (corner table DAT_006D9138, indices 0x667840, FUN_003A8380's normal and area), the contact layout, the pair handler's order (threshold, callbacks, then FUN_004DDE20's forces, so the 18-wheeler's 0.45 scales the applied force) and the window's blast case; the walkers are no physics objects (2026-12-14, above)) from R-18 2026-12-13: the explosion pool's per-frame FUN_001C1938 (from 0x1C2850) throws
      sparks and 64 body chunks twice a frame while its +0x44 is below 0.5, particles.md "Sparks", to port with the
      pool; from W-04 2026-12-14: the prop effects' flag bit 1 (the gas pumps, city.md "Prop effects"): FUN_00388FB0 →
      FUN_001C2430(0.2, 4, 30000, the prop's matrix, 7, −1, 0), a type-7 explosion-pool object: +0x38 0.2 (scale),
      +0x34 4 (rate), +0x3C flags 7, +0x30 no owner, the matrix copied to the object and its sound emitter, which is
      moved there (FUN_0044BD40), put in group 5 (manager +0x24) and played; the strength 30000 adds the blast sphere
      FUN_002BF9F0 5 m below the matrix origin. Each frame FUN_001C27B8: +0x44 += dt · +0x34, and past +0x40 · 4 the
      object is freed (+0x48 = 0), else FUN_001C0470 (empty), flag 1 the fireball FUN_001C1F58 (+0x4C: a
      Hermite-shaped growth of +0x9CC from +0x44 / +0x40 and DAT_006145BC / DAT_006145C0, × 5, each puff's colour
      from the ramp DAT_00679A28 and alpha fading after +0x40, the puffs turned by FUN_00244F90 / FUN_00244F20, size
      +0x9CC · +0x38), flag 4 the light FUN_001C1830 (+0x54: intensity t / 0.15 rising, then falling to 0 at t = 1.2
      with t = +0x44 / +0x40, radius 50 · intensity · +0x38) and flag 2 the sparks and chunks FUN_001C1938 (+0x58,
      particles.md "Sparks"); flag 8 FUN_001C0690 is empty; its draw FUN_001C0698 is traced and ported 2026-12-14) (the wipeout is ported 2026-12-13, damage.md "Wipeout", tests only until bikes load), the jolt (ported 2026-12-13, damage.md "Jolt": a racer's hard
      hit on a player's car shakes that player's camera), dents for every car (ported 2026-12-13: each car's draw uploads its own table, a slot per
      car model); the `huddamage` damage meter is ported, hud.md "Damage meter"; from A-08: the `Explosion` mix event follows the player's +0x2C8 slow-motion
      warper, `GameAudio::explosion_warp`, which has to be fed once the special cameras / blasts that run the warper
      are ported, audio.md "Event slots")
- [x] F-18 All aftermarket parts (`mscp_*` engine kits, bumpers, skirts, spoilers, hoods, exhausts, mirrors...)
      (the brake calipers are ported: FUN_00304278 draws model +0xD0 (the `brake.ppf` model of `BrakeMdlIdx`, carcfg
      +0x1F; the `brakes` list maps like the rims, by index among the non-empty slots: cars 1 / 3 / 5 / 7) per wheel at
      the axle bone (steered, not spun), scaled uniformly by min(RimSize, cap) × 0.0254 with the cap by the brake model
      (model +0x11C8 = BrakeMdlIdx: 0 → front 15 / rear 13, 1 and 2 → 17 / 15, 3 → 19 / 17), only for the viewing local
      player's own car outside the POV camera (0x2FEDE4..: owner +0x5E = 0, the camera's player, car +0x13C ≠ 0), in
      the caliper colour vehicle +0x1350 (0x2C72A0: `CaliperColor` ≥ 0 → `calipercolors` [it], 255 → the colour wheel
      (CaliperCustomX, CaliperCustomY, 1, 0) with alpha CaliperCustomA / 100; FUN_002F7A98 writes it into the brake
      shader's caliperR/G/B/A indices that FUN_00302960 found); export `ModelLoader.LoadBrake`, engine
      `Car::show_brakes` and the caliper material colour; body parts ported 2026-12-13, customisation.md "Body parts": the model object's per-slot node tables
      and the draw mask FUN_00302478, by each car's carcfg (bumpers, skirts, spoilers, hoods, taillights, grills,
      brush guards, wheelie bars, side exhausts); open: blowers / engine kits, body variants, one-shot kits,
      mudflaps, pop-up headlights, louvers, runtime garage changes; the carbon hood and taillight casing materials
      are ported, customisation.md "Switch shaders"; the body variants too, `BodyIdx` over table +0x2FB4, GU-108; the one-shot kits, `OneShotKitIdx` over table
      +0x3094; the side exhaust also needs `UseSideExhaust`, car +0x11EC; the blowers, `BlowerIdx` − 1 over table
      +0x2CDC, and the pop-up headlights, table +0x2DD4 always drawn at rest, GU-109; mudflaps and louvers are inside
      the one-shot kits and grills; closed 2026-12-13 with GU-108..110 open and the garage's live changes under C-05)
- [x] F-19 Bikes and choppers (two-wheel assembly, `rider/` models and shared rider animations) (from V-05: the bikes'
      wheelies / stoppies, the bike arcade object FUN_00308F60 (vtable 0x628100, update FUN_00309070, flags 0x180000)
      the two-wheelers get in place of vehCarSim's, vehicle-arcade.md "Bitmask summary") (from G-12: the
      novelty head `Cheats::head` → `shared_tex.ppf` slots 17..20, and the bike fire toggle `Cheats::bike_fire`, cheats.md, with its sound, the vehAudio +0x7C bike loop (from A-05, audio.md "Cheat-only bike loop"); traced 2026-12-13: the rider model. FUN_002E53E8 (the rider object's setup) takes record [profile +0x1214]
      (×0xC0) of the list at `decal.pck`'s root +0x40 (two levels of pointer), whose +0x00 → a pair of stream records
      { tag 0x7AA718 / 0x7AA6C8, loaded pointer, block offset, handle }. A handle is pack (bits 23+) and slot (low 23
      bits) into the pack table DAT_00714CC0, filled by FUN_002CADB0: 1 `decal` (`decal_g` when DAT_00619B00 = 5),
      2 `exhaust`, 3 `tire`, 4 `brake`, 5 `rim`, 6 `rider`, 7 `shared_tex` (`$/resources/vehicle/%s`); FUN_0042CC30 →
      FUN_0042CA40 sets loaded = the streamed slot + block offset, or queues the slot (FUN_0042AAA8). In `decal.pck`
      (base 0x6800000) the rider stream records run from 0x682F520 (rider slot 0) in 0x50-byte steps, held by 0xC0-byte
      records 0x6806120 + 0xC0·n (n = slot 0..69; the list base is root +0x40 → 0x6805D88 → 0x6806120, settled
      2026-12-14 from FUN_002E91B0; record n's +0 → the model's 0x7AA718 record, +4 → its three cloth records); block offset 0x4500 for slots 0..4, 0xEBE0..0x121E0 for the rest. FUN_003B2248 then
      fixes the block up once: FUN_003B2AD0 → FUN_003B2B18 on block + 0x20 with delta = (block + 0x20) − block +0 (the
      block's stored address), so a stored pointer A is at slot offset A − (block +0) + block offset + 0x20 (for
      slot 0: A − 0x682D830 + 0x4520 = A − 0x6829310). FUN_003B2B18 runs the base fixup FUN_002A6760, sets vtable 0x62E4C0 (the tags have no
      code references; they are pack tags shifted by the packer build), and fixes +0x78 with FUN_0046CB28 (a switch on
      that object's byte +4: 0 FUN_0049DC18, 1 FUN_0047AA98, 2 FUN_0046D808, 3 FUN_004789B8, 9 FUN_004812D8, 10
      FUN_00494190, 11 FUN_00484558, 13 FUN_0049D9D0, 16 FUN_004785F8) and +0x80 with FUN_003B2BF0 (two arrays
      relocated by FUN_0042E448 with element fixups 0x3B2BB8 / 0x3B2BE8, then a cleared runtime list); both are 0 on
      rider slot 0. Rider slot 0 (`rider.ppf` entry 0x2600020: 0x13000 bytes at 0x10000): +0x0000 a 0x90-byte header
      and 0x4500 bytes of textures; the model block at +0x4500 = { stored address 0x682D830, …, +0x0C size 0xDA00 },
      its object at +0x4520 (tag 0x7AA728): +0x04 1, +0x08 → +0x5080 the shader list { tag 0x7A2440, → 5 pointers,
      u16 5 / 5 } (instance +0x04 the class, +0x28 → the template name, +0x10 → its texture bindings: tag 0x7A2568
      { tag, u16, → name, → texture }; slot 0: `rider_skin`, `rider_cloth`, `rider_chrome`, `rider_leathers`,
      `rider_helmet_shiny`; the batch object's +0x0C u16 table gives each batch's shader, 0 1 1 2 3 2 4; each shader's
      `%0` is the first entry of its texture list: a texture object in the slot (slot 0's skin: the atlas
      `vp_cj_01_x` at +0x5120; slot 6's visor its own 8 × 8), a binding to one, or a binding to a shared runtime
      texture (`__envmap__` for chrome / the astronaut visor; the other bindings name `fx_rider_skin_specular`,
      `fx_rider_vinyl_dot`)), +0x10 → +0x5A30 the mesh container, +0x20 four 9999.0, +0x40 the bounding
      sphere (−0.0003, −0.157, −0.026, r 0.936), +0x68 → +0x45B0 the skeleton (+0x08 → the 34 bone records inline at
      +0x20, +0x10 the count): 0x44-byte run-time bones (anim.md) with +0x00 the model-space bind position, +0x14 next
      sibling, +0x18 first child, +0x1C parent; `root` (DOF 0x238E), `spine_01..03`, `neck`, `head`, `visor`,
      `hair_01/02`, clavicle / shoulder / elbow / wrist / thumb / index_middle01..02 × l / r, `jacket_l/r`, `pelvis`,
      hip / knee / ankle / toe × l / r (mirror partners at +0x3C); every euler is 0, so the bind pose is the summed
      offsets (checked on all 70 slots), and 3 + 34 × 3 = the 105 channels. The mesh container's
      +0x10 = { tag 0x7A22A0, 0x122, 7 batches, → +0x5A58 (a u16 table), → +0x5A80 } and +0x5A80 is 7 × { → batch,
      u16 1, u16 n } (n = 116, 116, 80, 1124, 2364, 1124, 80; batches at +0x5AD0, +0xAE00, +0xCBA0, +0xF440, +0xF5D0,
      +0x11360, +0x115F0). Caution: the container's +0x0C points at that batch object, which is not always at +0x10
      (slot 32: +0x18). A batch is { → batch + 0x10, u16 qword count of the chain, u16 ×3 } then a VIF chain at +0x10: `UNPACK V4-32` ×2 to VU
      0x98 (a header: 0x38800000, three floats, the vertex count), then the vertex streams. Batch 0 (+0x5AE0..+0xAE00) is a plain VIF
      chain of packets double-buffered at VU 0x98 / 0x1C5, each { `UNPACK V4-32` ×2 to base (header: 2⁻¹⁴ =
      0x38800000, three floats, then { n, 0, float, n }), `V4-16` ×n to base + 0x56, `V4-16` ×n to base + 0x2C,
      unsigned `V4-8` ×n to base + 0x80, `V3-8` ×n to base + 2, `ITOP base`, `MSCAL 8` } with n ≤ 42 (some packets
      fill a stream with `STROW` + `STMOD 2` instead). Read from the data only (VU program 8 not disassembled yet):
      base + 0x56 = position xyz in 2⁻¹⁴ units with w = the first bone's matrix address (bone × 4: 72, 76, …);
      base + 0x2C = UV in 1/4096 units (z / w 0 except on some `STROW`-filled packets); base + 0x80 = { w1, w2, bone 2
      × 4, bone 3 × 4 } with the third weight the remainder of 128 (w = 0 when that is ≈ 0); base + 2 = the normal ×
      127. Checked on rider slot 0: 7 batches, 56 packets, 2,014 vertices, all within the bounding sphere (farthest
      0.9377 against r 0.936, so no offset is applied to positions), y from −1.088 to 0.778, bone addresses ≤ 132
      (34 bones). Topology: triangle strips with the ADC bit in bit 0 of the normal's
      x (as the car packs, PckMesh.cs; vu1.md programs 13 / 15 read the same +2 / +44 / +86 / +128 layout); every
      packet opens with two ADC vertices, giving 1,790 triangles (edges median 0.05, max 0.28) that render as a
      standing figure in bind pose (checked 2026-12-13 with a software raster of slot 0). All 70 slots decode
      the same way (model block at +0x4500, slots 6..8 +0x4680; 2..9 batches; 118,953 vertices, 100,567 triangles;
      every packet opens with two ADC vertices; bone addresses ≤ 132); only slots 24..26 have a vertex (a foot)
      0.023 outside the stored sphere (r 1.045). Read by `RiderModel.cs` (mesh, skeleton, per-batch shader and `%0` texture) and exported by
      `mc3de riders <ASSETS.DAT> <dir>` (`RiderGltf.cs`: rider_NN.glb, skinned glTF in bind pose, joints = the bones,
      one material per shader with extras mc3.shader / mc3.texture; not yet part of setup or drawn by the engine)
      (RiderModelTests: all 70 slots; UVs also
      arrive as V2-16, single V4-32 quads (slot 12) and STROW + STMOD 2 byte deltas, and wrap past 1). Each slot also
      has two or three 0x7AA6C8 stream records near its end
      (slot 0: +0x11F00, +0x123E0, +0x12890), not read yet. The first `rider_skin`
      pass names no `ps2microcode` (the base renderer); the second is `skinned_fresnel` (program 9). Earlier notes reading the skeleton as the model and a VIF code at +0x54D4 were wrong. Animations (2026-12-13): the 33 files with 105 channels are one
      rider clip, `rider/shared_anim/rider_stand.anim` (10 frames; the archive lists it 17 times), and the race
      starters' 32 (`ped/anim/{atl,det,san}starter_*`: walk, run, look, countdown, pancake, …), so the starters are
      drawn on the rider skeleton. `tune/rider` holds the crash ragdoll (`rider.rag`, `rider_ragdoll.bnd` / `.phys`).
      FUN_002E5BC0 (1,198 lines) is the rider's per-frame state machine: it streams the model (FUN_003B2248), keeps an
      idle timer at +0x198 (+= DAT_00618E20 while the bike is stopped, speed +0xB0 below 4.47, cleared otherwise) and
      after 10 s picks a random idle state 2..5 (the LCG DAT_006D5558, FUN_002E5AC8(rider, state, …)); states 10 /
      +0xB4 / +0xB6 are the other modes. FUN_002E5BC0's calls to FUN_002E5AC8: state 0 (mode 2) when the bike stops,
      the random 2..5 idles, −1 (none), and a translation of the vehicle's animation request (+0xB4 / +0xB6) into
      rider states, e.g. requests 0x0D / 0x0E / 0x0F / 0x10 → 0x15 / 0x16 / 0x17 / 0x18 and 0x1B / 0x1C / 0x1D →
      0x20 / 0x21 / 0x22 (decompile lines ~680..950; also 0x10 → 0x18, else 0x19; 0x1D → 0x22, else 0x23;
      and from states 0x15 / 0x16 / 0x17 / 0x18 / 0x19 → 0x24 / 0x25 / 0x26 / 0x27 / 0x28 with mode 2), plus 1 and 9 in
      the stopped / moving branch near line 200. When no second request is pending (+0xB6 = −1), request +0xB4 below
      0x11 dispatches through the jump table at 0x649E70 (0x2E6214, 0x2E62D4, 0x2E63B0, 0x2E66B8, 0x2E6968, 0x2E6B40,
      0x2E6BE4, 0x2E6C4C, 8 / 9 0x2E6CF0, 10 0x2E7164, 11..13 0x2E7198, 14 0x2E7330, 15 / 16 0x2E7220), which Ghidra
      does not follow. The cases are the request transition machine, not the clip map: each sets the next request
      (+0xB6) and a blend time (f0, stored at +0x1A8 for some) and rejoins at 0x2E7184 / 0x2E7188; case 0: f20 < −1
      → request 10 (3.0); else bike +0x150 > 0, +0x70 > 0.1, +0x78 > 0 and ((+0x14) +0x14) ≠ 0 → request 7 (2.0); else
      f20 > 2 → request 1 (+0x1A8 = 2.0). f20 = −(velocity · bike axis) (0x2E5DEC), f24 / f23 / f22 / s1 = rider
      +0xAC input +0x18 / +0x24 / +0x20 / +0x28 (s1 bits 0x01, 0x20 used). Case 1: as case 0's request 7 (3.0); f20 > 5
      → 2 (2.0); f20 ≤ 1 → 0 (3.0, 0x2E7178); else s1 & 0x20 → 8 if f24 > 0.1 else 9 (3.0). Case 2 (0x2E63B0; bike = rider +0xA4, B(x) = bike +x, V = bike
      vfunc +0x38, B14C = u16 bike +0x14C bit 0): if s1 & 1: [¬B14C ∧ V > 0.25 ∧ f22 < −0.5 → 15 (2.0)]; [¬B14C ∧ V >
      0.25 ∧ f22 > 0.5 → 16 (2.0)]; [B(0x70) > 0 ∧ |f23| ≤ 0.5 ∧ f22 < −0.5 ∧ f20 > 20 → 4 (2.0)]; [B(0x70) > 0 ∧ |f23|
      ≤ 0.5 ∧ f22 > 0.5 → 6 (3.0)]; [B(0x74) > 0 ∧ |f23| ≤ 0.5 ∧ f22 < 0.5 → 5 (5.0)]; then V > 0.25 → 14 (2.0); f20 >
      20 ∧ B(0x70) > 0 ∧ B(0x74) = 0 → 3 (2.0); f20 ≤ 5 → 1 (2.0); s1 & 0x20 → 8 if f24 > 0.1 else 9 (4.0). The value
      in brackets goes to rider +0x1A8 at 0x2E745C, and these cases set +0x1A0 = 2.5 (cases 0 / 1: 5.0 at 0x2E7188).
      Case 3 (0x2E66B8): if s1 & 1: the same 15 / 16 tests, then [B(0x74) > 0 ∧ |f23| ≤ 0.5 ∧ f22 < 0.5 → 5 (5.0)],
      [B(0x70) > 0 ∧ |f23| ≤ 0.5 ∧ f22 > 0.5 → 6 (3.0)], [B(0x70) > 0 ∧ |f23| ≤ 0.5 ∧ f22 < −0.5 ∧ f20 > 20 → 4 (3.0)];
      then V > 0.25 → 14 (2.0); B(0x70) = 0 ∧ B(0x74) > 0 → 2 (0); f20 ≤ 15 → 2 (2.0).
      Case 4 (0x2E6968; exit sets +0x1A0 = 2.0): rider +0x50 < 0.5 → no change; (s1 & 0x21) = 0x20 → 8 if f24 > 0.1
      else 9 (4.0); s1 & 1: the 15 / 16 tests (2.0); V > 0.25 → 14 (2.0); unless s1 & 1 ∧ V ≤ 0.25 ∧ f22 ≤ −0.5 ∧ f20 >
      20, → 3 (2.0).
      Case 5 (0x2E6B40): f20 < 1 → 0 (3.0); B(0x74) = 0 → 1 if f20 ≤ 15 else 2 (3.0). Case 6 (0x2E6BE4): → 2 (3.0)
      unless s1 & 1 ∧ |f23| ≤ 0.99 ∧ f22 ≥ −0.5 ∧ B(0x70) ≠ 0. Case 7 (burnout, 0x2E6C4C): once B(0x78) ≤ 0, B(0x150)
      ≤ 0, ((bike +0x14) +0x14) = 0 or B(0xCC) > 0: f20 < 1 → 0 (5.0), else 2 (2.0). (Cases 4..7 exit with
      +0x1A0 = 2.0.)
      Cases 8 / 9 (lookright pair, 0x2E6CF0): with s1 & 0x20 held: request 9 ∧ rider +0x19C > 0.45 → 8 (3.0); request
      8 ∧ +0x19C < −0.45 → 9 (3.0); ((bike +0x14) +0x14) = 0 ∧ f20 < −1 → 10 (3.0); B(0x150) > 0 ∧ B(0x70) > 0.1 ∧
      B(0x78) > 0 ∧ ((bike +0x14) +0x14) ≠ 0 → 7 (2.0); then case 2's s1 & 1 block (15 / 16 / 4 / 6 / 5); V > 0.25 →
      14 (2.0); f20 > 20 ∧ B(0x70) > 0 ∧ B(0x74) = 0 → 3 (2.0); f20 ≤ 5 → 1 (2.0). Released: f20 > 20 ∧ B(0x70) > 0 ∧
      B(0x74) = 0 → 3 (5.0), else 1 if f20 ≤ 5 else 2 (5.0, via 0x2E7374).
      Case 10 (steer_reverse, 0x2E7164): ((bike +0x14) +0x14) ≠ 0 → 0 (3.0); +0x1A0 = 5.0. Cases 11..13 (forward,
      right pair, 0x2E7198): f20 > 20 ∧ B(0x70) > 0 ∧ B(0x74) = 0 → 3 (2.0); else 2 if f20 > 5 else 1 (2.0). Case 14
      (standup, 0x2E7330): V ≤ 0 → 4 if f20 > 5 else 1 (5.0); else s1 & 1 ∧ ¬B14C ∧ V > 0.25: f22 < −0.5 → 15, f22 >
      0.5 → 16 (1.0). Cases 15 / 16 (standup leans, 0x2E7220): ¬(s1 & 1) or V ≤ 0 → [f20 > 20 ∧ B(0x70) > 0 ∧ B(0x74) =
      0 → 4 (5.0); else 2 if f20 > 5 else 1 (5.0)]; else case 14's 15 / 16 tests (1.0). Cases 8..16 exit with +0x1A0 =
      2.5 (0x2E7460) unless noted. All 17 request cases are now transcribed. Names: B = the car sim (vehicle-physics.md
      / vehicle-setup.md): +0x70 throttle, +0x74 brake, +0x78 handbrake, +0x150 burnout, +0xCC the hold brake, +0x14C
      flags, (+0x14) +0x14 the transmission's gear (0 → the reverse requests), V = vt+0x38 the airtime; the rider's
      input (+0xAC, FUN_00416B00's v +0) has the driver controller's layout (controls.md §1 / §3): f24 = +0x18 steer,
      f22 = +0x20 stick Y, f23 = +0x24 stick X, s1 = +0x28 action flags (0x1 WEIGHT_XFER, the lean button; 0x20
      LOOKBACK). So e.g. lean + stick Y < −0.5 / > 0.5 in the air (V > 0.25) → standup_forward / _backward, lean +
      stick Y > 0.5 with throttle → wheelie, look-back → lookright 8 / 9 by the steer sign (stick directions not
      checked against the pad). Rider +0x19C (decompile lines ~294..356) is a value in
      [−1, 1] moved each frame toward a target by at most +0x1A0 · DAT_00618E20 (so the cases' +0x1A0 = 2.0 / 2.5 /
      5.0 is that approach rate); the target is 0.5 · steer (input +0x18), or 0.5 · (sign(x) + x) of the stick X (input +0x24) when f20 > 2 and
      that stick is off centre, then corrected by
      ((FUN_0025D910(bike) +0x28) +0x20) / (FUN_00308FC0(…) +0x9C) − 0.5 and clamped, and left alone when
      DAT_00619B00 = 5; it is then used with the request clip (FUN_002E5B90 right after). Still unnamed: rider +0x50
      (case 4; the only store in 0x2E4AE0..0x2EB000 is 1.0 at 0x2E4F50, in an initialiser after FUN_0055F268, so the
      writer that drops it below 0.5 is elsewhere). The per-request value is a crossfade rate: while a next
      request is pending (+0xB6 ≠ −1) rider +0x1A4 rises by +0x1A8 · DAT_00618E20 a frame (set to 1 at once when
      +0x1A8 ≤ 0), and at 1 the pending request becomes current (+0xB4 = +0xB6, +0xB6 = −1, +0x1A4 = 0); meanwhile
      FUN_004587C8 blends the current and pending request poses by +0x1A4 (lines ~541..586, endpoints below 0.01 /
      above 0.99 taken whole). So the cases' (2.0) / (3.0) / (5.0) are fades lasting 1/2, 1/3 and 1/5 s
      (DAT_00618E20 is the frame time, engine/overview.md); +0x19C's approach rates are likewise per second.
      The ambient branch (decompile lines ~140..200, outside a request): idle timer +0x198 > 10 s → random state 2..5
      (garage idles) and the timer is reset; else the first of state 7 when the transmission's time since a shift
      ((bike +0x14) +0x1C) < 0.1, state 8 when the brake (B 0x74) > 0, state 9 when the handbrake (B 0x78) > 0 —
      each only if its T slot holds a clip, and slots 7..9 are empty in every pack, so these never play; then with
      the idle timer at 0 the cloth state by speed f42: > 44.7 → 0x14 (cloth_fast), > 22.35 → 0x13 (med), > 4.47
      → 0x12 (slow) (100 / 50 / 10 mph in m/s), else none; with the timer running and request 0 → state 1
      (idle_sit).
      Transcribed with scratch/casetrace.py (a symbolic pass over the disassembly; check reused registers by hand).
      Clip lookup: FUN_002E5B90(rider, r) = (rider +0xA0) +4 +4r and FUN_002E5BA8(rider, s) = (rider +0xA0) +0x48 +4s,
      so one table T holds 17 request clips then the state clips (T +4 + 4·(17 + s)). The requests match the bike pack's
      first 17 clips in stored order (0 steer_stop, 1 slow, 2 med, 3 fast, 4 duck, 5 brake, 6 wheelie, 7 burnout,
      8 / 9 lookright ×2, 10 steer_reverse, 11 forward, 12 / 13 right ×2, 14 standup, 15 _forward, 16 _backward): case
      0 picks 10 when rolling backwards, 7 (burnout) when held still under throttle, 1 above 2 m/s, case 1 picks 2
      above 5, and the paired 8 / 9 are chosen by the sign of f24; with the pack order the random idle states 2..5
      land on garageidle1..4 (T index 19..22). T is stored in the pack itself (below), so the
      clip-name patterns at 0x649ED3.. (no references in code, data or Ghidra's project) are unused. All 12 bike packs (aprilia_mille, cuevito,
      delegance, ducati_999r / ss1000, kwz_cop, monster_sr4, ninja, skully, wcc_cfl / eldiablo_r / eldiablo_st)
      hold the same 42 clips in the same order; the doubled lookright / right / impact_armright / fly_right /
      loop_right entries are byte copies apart from their own internal pointers (1, 4 and 10 differing words of
      the first 350).
      **T = the pack's clip table** (PackClip.ReadTable): pack root (file 0x80) +0x4C → an object tagged 0x7A1CD8
      with 58 clip pointers (17 requests + 41 states; the rider's +0xA0 is this pointer via vehicle +0x8C = the pack
      root, FUN_00416B00), identical in all 12 packs, as pack clip indices: requests 0..16 → clips 0..16; states 0
      reverse, 1 idle_sit, 2..5 garageidle1..4, 6 reset, 7..9 empty (the exe's idle_leanback / _turnright / _flipoff),
      10 / 11 impact_armright (second copy first), 12 impact_legflail, 13..17 eject_over / front / back / right / left,
      18..20 empty (the streamed cloth blocks), 21..25 rider_fly_over / front / back / right / right(2nd), 26..35
      empty, 36..40 clips 37..41 (fly_right 3rd copy, loop_front, loop_back, loop_right ×2). The translations at decompile lines ~680..950 act on the current state (+0xBA), not a
      request, and only once the playing clip reaches its last frame (+0xC4 = frames − 1) with a ragdoll (+0x11C)
      present: states 0x0D..0x11 → 0x15..0x19 (mode 1), 0x15..0x19 → 0x24..0x28 (mode 2, at the last frame), and
      0x1A..0x1E → 0x1F..0x23 (mode 1, once the ragdoll's +0x40 / +0x4C vectors are below √5). So the state enum
      holds groups of five, an entry clip followed by a held one, matching the five-direction eject (over, front,
      back, right, left) → `rider_fly_…` → `rider_loop_…` chain; the pack stores only over / front / back / right
      for fly and loop (left reusing right), which T's slots bear out (states 0x1A..0x23 are empty in
      every pack, so that chain plays nothing). FUN_002E5AC8(rider, state, mode) stores the state at +0xBA and starts a
      clip through FUN_002E5A98 (clip +0xC0, frame +0xC4 = 0, or the last frame when mode 3 (backwards), mode +0xC8):
      states 0x12..0x14 play the three streamed 0x7AA6C8 blocks (stream records at rider +0x184 / +0x188 / +0x18C),
      any other state the clip at (rider +0xA0) + 0x48 + 4 · state. So the rider clips are compiled into the packs,
      not `.anim` files: slot 0's three blocks are `cjrider_cloth_slow` / `_med` / `_fast` (object tag 0x7AF350,
      +0x04 u16 frames 16 / 10 / 8, +0x06 u16 105 channels, → name), the cloth flap per speed, in the PackClip
      layout with pointers stored − (block's first word − (block + 0x20)) (RiderModel.ClothBlocks / ReadCloth): 41
      slots (`<rider>_cloth_slow` / `_med` / `_fast`, 16 / 10 / 8 frames, `maryrider_cloth_fast` 10, the 32 starters'
      `<CITY>starterNN_<f|m>_cloth_…`) decode, all 105 channels and finite; the other 29 (slots 3..8, 36..55,
      67..69) hold empty placeholders (frames 0, channels 0, no data, 0x50-byte blocks), so those riders' cloth
      states play nothing. Rider +0xA0 is FUN_002E53E8's second argument, passed by its two
      callers (0x416B94 and 0x50C49C, after a 0x1D0-byte allocation and FUN_002E4AE0) as ((s2 +0x4C) +0x4C), an
      object of the vehicle, so the clip table at its +0x48 belongs to the bike, not to `decal.pck`. The clips
      are in the bike packs: 12 `vp_<bike>/<bike>_g.pck` (e.g. `vp_ducati_999r_04`, `vp_aprilia_mille_04`,
      `vp_kwz_cop_98`, the chopper `vp_cuevito_99`) name theirs `vp_<bike>_<clip>`: `idle_sit`,
      `steer_slow` / `_med` / `_fast` / `_right` / `_forward` / `_brake` / `_burnout` / `_wheelie` / `_duck` /
      `_lookright` / `_reverse` / `_stop` / `_standup` (+ `_forward` / `_backward`), `reverse`, `eject_back` /
      `_front` / `_left` / `_right` / `_over`, `impact_armright` / `_legflail`, `garageidle1..4` (the random idle
      states 2..5 after 10 s) and `reset` (`base`, `mods`, `trim` are not clips). FUN_00416B00 (the caller at 0x416B94)
      allocates the 0x1D0-byte rider (FUN_002E4AE0), gets the vehicle record v = FUN_005A14C0(x) = x +0x40, and calls
      FUN_002E53E8(rider, (v +0x4C) +0x4C, v +4, v +0, (arg +0x4C) +0x1C, (v +8) +0x304, arg, 0x6BBBA0), storing
      the rider at v +0x20; the second argument is the clip owner (+0x48 table). A bike's clips are objects tagged
      0x7AE048 (`vp_ducati_999r_04_g.pck`: 42) = { tag, u16 frames, u16 105 channels, …, +0x18 → sampled data, +0x24 → name }; T (above) lists them; the exe also holds unused name patterns at
      0x649EDC.. are, in order, `%s_steer_stop`, `_steer_slow`, `_med`, `_fast`, `_duck`, `_brake`, `_wheelie`,
      `_burnout`, `_lookright`, `_reverse`, `_forward`, `_right`, `_standup`, `_standup_forward`, `_standup_backward`,
      `%s_reverse`, `%s_idle_sit`, `%s_garageidle%d`, `%s_idle_leanback`, `_idle_turnright`, `_idle_flipoff`,
      `%s_reset`, `%s_impact_armright`, `_legflail`, `%s_eject_over`, `_front`, `_back`, `_right`, `_left` (no
      `addiu` immediate reaches 0x649ED3.. (`rider/%s` onward) and no data word holds their addresses, checked
      2026-12-13; the nearest code references stop at 0x649ED8 / 0x649EDB, unrelated data: the table is stored in the pack, T above). The Ducati pack stores its 42 clips in that same order (frames): steer_stop 5, slow / med /
      fast / duck / brake / wheelie / burnout 6, lookright 6 ×2, reverse 11, forward 6, right 6 ×2, standup /
      _forward / _backward 6, reverse 27, idle_sit 60, garageidle1..4 140 / 145 / 70 / 70, reset 18, impact_armright
      15 ×2, impact_legflail 5, eject_over / front / back / right / left 3, then the airborne `rider_fly_over` /
      `_front` / `_back` / `_right` ×3 (24) and `rider_loop_front` / `_back` / `_right` ×2 (23–24); the doubled
      `…right` entries stand where a left variant would be (mirrored, bone +0x3C partners). The +0x48 state slots start at T index 17 (T above), so states 2..5 are the garage idles.
      FUN_002E5898 (from the rider setup) only builds the crash ragdoll
      (`tune/rider`, FUN_00445780) posed from `rider_stand`. Clip format (PackClip.cs, sampler FUN_004591D0 via
      FUN_00457BE0): pointers are stored addresses (file = stored − word 0 + 0x80); +0x08 u16 flags, bit 12 = curve clip
      (FUN_00458198, none in the packs); data = { u16 channels, u8 tracks, → u8 map[channels] (0xFF constant),
      → f32 base[], → f32 scale[], → u16 frames × tracks }, value = base + scale · data[frame · tracks + map]; all 504
      clips decode, every track used by exactly one channel, values finite (|v| < 8.5, root translation largest);
      channel counts are 105 except e.g. eldiablo_r's impact_legflail (102). Posing: PackClip.Pose (FUN_00458C88 / FUN_00240040, anim.md); the one 102-channel
      clip (eldiablo_r impact_legflail) is sampled only over its own channels (FUN_004591D0 loops to the clip's count)
      while the pose reads 105, so toe_r keeps the previous clip's values (PackClip.SampleInto). Setup exports the 70 riders (`mc3de setup` step `riders` →
      out/engine/riders/rider_NN.glb). The engine's skinned path (2026-12-13): `mc3_assets::skin` reads a glb's skin
      (joints, offsets, inverse binds, JOINTS_0 / WEIGHTS_0), poses it from channels as FUN_00458C88's fast path
      (`PackClip.Pose`: root position + FUN_00240040 Euler per bone) and skins on the CPU; `Renderer::update_vertices`
      rewrites a primitive's vertices (test: the San Diego mped01's rest channels give back the bind pose, a walk frame
      stands upright). Nothing draws a character with it yet; the rider draw needs a bike to sit on, so it waits on the two-wheel
      vehicles. Open: the rider pose on the bike (FUN_002E5BC0's remaining states), the shaders' second passes (`skinned_fresnel`,
      `texgen reflect`, (Cs − Cd)·As + Cd: the texture alpha weights it), the head swap, and the two-wheel vehicles
      themselves. First passes (2026-12-13): every rider template but `rider_visor_normal` / `rider_stealth` /
      the helmets, and `ped.shadert`, starts `ps2blend 0 0 As Cs 0` + `alphafunc always`, an opaque overwrite
      (`cutscene::first_pass_opaque`); the engine draws such a character in `Pass::Opaque` (the starter's jacket
      had shown see-through under the default blend). Second passes: every template declares only input 0, so their
      `texture %1` / `%2` are the instance's further bindings, and the only runtime slots `rider.ppf` names are
      `__envmap__` (43 occurrences) and `__specular__` (8): the riders' Fresnel pass reflects the car env-map target
      and its reduced copy, so it waits on the env-map pass like GU-12 (a live GS capture of frame phase 4). Head swap (traced 2026-12-13): FUN_002E9310 loads +0xD0 = entry
      +0xD4 of the list at (DAT_006160CC +0x3C) → +0 when +0xD4 ≠ −1 and +0x1B6 is set; the rider draw FUN_002E97A8
      then (+0xD4 ≠ −1, +0xD0 loaded) draws the head resource's model ((+0xD0) +4) +0x20 through its vt+0x20(model,
      rider +0x114, rider +0xE0, pass 0..6, rider +0x17C, 0, 0); the snowman (+0xD4 = 3) first advances a clock +0x180
      by the frame time and calls FUN_002F4410(min(clock / 60, 1)). +0xE0 (traced): the `head` bone's world matrix —
      FUN_002E53E8 sets +0xD8 = the skeleton's bone named `head` (FUN_0058DEC8, string 0x649E51), and the rider update
      FUN_002E5BC0 copies that bone's 0x30-byte matrix ((+0xB0) +8, index bone +0x38) to +0xE0..+0x10C, calling
      FUN_002E9060 first when a novelty head is set. FUN_002E9060 = the byte [+0xD4] of the table 0x649EB4 (1, 1, 0, 1, 1): when set, FUN_002E5BC0
      collapses the rider's own head — FUN_002408F8(0, matrix) on the `head` bone and two levels under it (child
      +0x18, sibling +0x14; settled 2026-12-21 from 0x2E8DF8..0x2E8EE0), each moved to the head's position — so the happy face, pumpkin and snowman replace the
      head and the bunny ears (2) sit on it. FUN_002F4410(t) uploads VU1 mem 0x34 = (0, 1, 0, 0) and the 16-entry
      morph table at 0x318 (mem 792, damage.md "Deformation") = (0, 0, 1, t / 255) each: the snowman draws through
      the morph stage with every zone's weight rising over 60 s (its melt). Ported 2026-12-21 (cheats.md
      "DAT_00619D68").
      **Ported 2026-12-14** (`rider.rs`, `mc3_assets::packclip`): the bike pack's clips and table T
      (`packclip::read_all` / `read_table`), the rider set-up for every two-wheeler (`rider_setup`: the carcfg's
      `RiderIdx`, else the constructor's 0; decal.pck root +0x40 record i streams `rider.ppf` slot i, handles
      0x3000000 + i, so the model is `riders/rider_NN.glb`), the reset FUN_002E4CF0 (the `reset` state clip), the
      update FUN_002E5BC0 without a ragdoll (the idle timer, the ambient states, all 17 request cases with their fades
      and lean rates, the cross-fade, the lean target with the wobble correction, the request pose sampled at the lean
      and mirrored by FUN_002E90A8 / FUN_00458908 (the rider bones' flags 0x238E / 0x200E and +0x3C pairs, asserted
      over the 70 slots in RiderModelTests), the state clip over it (garage idles 2..5 replacing, the others through
      FUN_00458B80's 0.001 triplet test, FUN_002E9150's whole-pose mirror), the frame step with DAT_00616258 =
      round(1 / warp) under a slow motion, else 2 in the garage's step mode 1 and 1 in a race), the throw
      FUN_002EAE58 (wreck and wipeout along the summed contact impulse with y ≥ 0, the tip-over without one), the
      contact handler FUN_002E9D98 from the owner callback FUN_002C5308 (car vt+0x34 test; impact requests above
      700, the prop states against type flags & 2 = `GROUP_PROP`), the resets in both recoveries, and the draw
      (FUN_002E97A8 LOD by distance, drawn below 3; pose at the bike's matrix; the player's under `rider_rig`).
      Left: the head swap (G-12 cheat), the second passes (GU-12), the crash ragdoll and the cloth (V-09 / GU-141),
      the bike fire (R-18).) Status 2026-12-21: the ragdoll, cloth and bike fire are in (`ragdoll.rs`, `rider.rs`;
      GU-141, R-18 closed); the riders' second passes are in (2026-12-21: every rider shader class's draw, both passes
      folded into one fragment, `mc3_render::rider`, vu1.md "`skinned_fresnel` (program 9) and the rider shader
      classes"; checked by unit tests and riders 0, 9 and 24 rendered on the 999R, not compared with the PS2 game);
      the head swap is in (2026-12-21: `heads/head_N.glb`, `draw_head`, `rider::hide_head` / `melt`, cheats.md
      "DAT_00619D68"; the four heads rendered on the 999R front and back, the snowman melted at 70 s). Closed
      2026-12-21; the cutscene actors' passes (GU-174) and the car classes' fov scale (GU-173) followed on their own (both closed
      2026-12-21).
- [x] F-20 Traffic/special vehicles (`vehicle/va_*`: cops, buses, trucks, trains, trams) and `.vehicle` files:
      all 42 `va_*` `.type` models export (setup: `out/engine/<va>.glb` with bounds), and `mc3_assets::traffic` reads
      the 41 `.vehicle` tunes, 16 `.mcambientwindow` files and 12 city `.density` files (constructor defaults for the
      absent fields traced, traffic.md). Their use (spawner AI-02) and the ambient shaders' lit, deforming draw
      (R-13 / R-20) are separate items; Tokyo's `va_bus_t` has no tune (traffic.md "Open")
- [x] F-21 Pedestrians (`ped/`, `ped/anim`, `.psi`?) and creatures (`tune/creature`) (done 2026-12-13; data map in
      peds.md: `<city>_peds.pck` loader / fixup and skeletons, `ped/anim` (anim.md), `tune/creature` = ragdolls
      (ragdoll.md); `.psi` is the memory-card icon (F-08), not pedestrians. The bodies are decoded (`PedModel`: the riders' skinned
      MSCAL 8 packets in 0x116 containers, 12 meshes per city = 4 bodies × 3 LODs). Bodies named by pointer (mped01, mped02, fped01, fped02 × 3 LODs, `ReadBodies`). Textures read (8 per body, `ReadTextures`). The 16 looks per body are material sets (face `a` × clothing `b`, `PedBody.Looks`; look → set
      GU-116), the skeleton is read (`PedBody.Bones`, 22 bones), and `mc3de peds` (also in setup) exports every body ×
      LOD as skinned glTF in look 0 (out/engine/peds/<city>_<body>_lodN.glb). The pack root is the walk mesh (2026-12-13, `PedWalkMesh`, peds.md "Walk mesh":
      vertices, 3..8-sided polygons with kind / cap, portal edges naming the polygon across), and the spawner's
      spawning is traced (peds.md "Spawning": the spawner inline at root +0x24, candidate polygons by circle against
      the view zones, the point pick, despawn, the 50 / 10 limit; the view zones are three circles per player in the
      car's frame, r 60 at the car and r 150 / 206.25 about 56.25 m ahead). The start is traced (identity facing at the point, idle 41 % / walk
      otherwise, from the type's animation group in root +0x88). Ported 2026-12-13 (`mc3::peds`, `mc3_assets::peds`, `load_peds`):
      the spawner on the 60 Hz step with one view zone per player, the clocks, and the skinned draw with the root
      motion cancelled (FUN_00460350), opaque (`ped.shadert`); walking along the mesh (X-11's default walk, 2026-12-13);
      interims in GU-118; the reactions are ported (X-11); root +0xE4 is the threat records' holder (FUN_00464750; its
      update FUN_00464018 runs FUN_00464040 while +8 is set, ported), +0x98 the instance lists with their update
      slices (peds.md "Update slices", ported). Creatures (resolved 2026-12-13): `tune/creature/*.rag` and
      `tune/phys/ped_ragdoll.phys` are never loaded: no string in the exe holds `creature` or `ped_ragdoll`, and the
      ragdoll loader FUN_00446958's only chain (FUN_004464B0 ← FUN_00445650 ← FUN_00445780) starts at the rider setup
      FUN_002E5898 (`tune/rider`, F-19), so the pedestrians never ragdoll; their remaining interims are GU-118)
- [x] F-22 Props (`resources/prop/*.pck`: race props, garage props, per time/weather variants) (partial: prop
      types and their lights read (`mc3_assets::prop`, city.md). Geometry: a single-prop pack's root word 0x80 → the
      prop type, and type +0xB4 → its compiled mesh (object tag 0x007A1E18; 504 of the 630 single-prop packs).
      `ModelLoader.Load("resources/prop/<pack>.pck:prop")` / `mc3de gltf` export it (e.g. the race arch, 244
      vertices). The 126 autocross layout packs hold 13–26 meshes of placed props, and 9 packs have none
      (the variants of `a_prop_race_med_twister_r02_x`, unused; W-04). The six 0x007A8240 records per type are small parameter blocks
      (1, 1, 10, 40, 2), not LODs. Materials resolve like the city's (mesh +0x0C → u16 material IDs at root +8; type
      +0xB8 → a 0x007A1FB8 material table of city-style shaders; textures resident), so props export textured. The 126 race layout
      packs (`*_a_prop_autox_*`) have root u16 count = capacity at 0x84 and 0x80 → an array of prop types. Each
      type's mesh is local (centred), and the race's `.rac` places it: `numBangers n`, then per prop `name x y z
      dx dy dz f f "" "" "" ""`, e.g. `a_prop_autox_easy_uptown_r01a_x -416.0 3.1 -664.2 1 0 0 5 0`. `:prop`
      exports every type as a part. City prop libraries are decoded and drawn: `<library>.pck:props`
      (`ModelLoader.LoadPropLibrary`) places every instance of classes 1 / 2 / 16 (XYZ Euler at +0x20 via FUN_00240040,
      position +0x14) and 9 / 10 / 19 / 23 (4 × 3 matrix at +0x30), from the class vt+0x24 getters. The textures come from the
      library's shared material table (root +0x0C; Tokyo's tags are shifted by 0x488). Atlanta midnight clear: 5,710
      props, e.g. street lights, telephone poles, trees, benches, mailboxes. The city export now appends its
      variant's library, so the engine shows them. Interaction and race placement moved to W-04 / V-07 / X-12)
- [x] F-23 FX models (`fx/*`: checkpoint arrows/flares, powerup shield/icecube, shockwave, head models): all 23
      `fx/*.type` models load and export (`mc3de models --filter fx/`, `mc3de gltf`). That is 12–760 faces each:
      agro chunks, checkpoint arrow / flares, CTF flag, headlight cones, opponent icon, reflector stud, shockwaves,
      the six novelty heads and the powerup shield / icecube, with 18 textures. Using them belongs to their features
      (checkpoints G-03, powerups G-10, abilities V-06, headlights R-12)
- [x] F-24 `geometry/` and `model/` folders identified and decoded: `geometry/` is empty on the disc; `model/*.mod`
      text meshes decoded and parsed (`AgeMod`, all 39; `ModelLoader.Load("model/x.mod")` / `mc3de gltf` export
      them), `.em` shadow / bound volumes parsed (`EdgeMesh`, all 5); mod.md. Using them in the engine belongs to
      their features (HUD arrows X-16, helicopter X-11, shadows R-)
- [x] F-25 Glow / flare / starfield objects (`.mcglow` 54, `.mcstarfield` 54, `.mcfbglowparams` 39): all three read by
      `mc3_assets::glow` (every shipped file; keys and arities checked). The starfield is a packed object (vtable
      0x6252A8, fixup FUN_0025CB20) hanging off the sky hat (+0x94) with its stars inline; `.mcstarfield` sets
      `m_sizeMod` +0x17C4 / `m_colorMod` +0x17D0 (FUN_0025CAA0), and it is never drawn (no draw method, no other reader
      of sky +0x94 or +0x17C0..+0x17D0). `.mcglow` holds the sun and car-light star / glow sizes and colours (glow.md;
      drawing R-12 / R-15), `.mcfbglowparams` the frame-buffer glow (glow.md, R-15). The street-light parFileIO fields
      (`light_glow_intensity` +0x78 .. `flare_distance` +0x8C) have no reader found: no load at manager +0xB8..+0xCC
      after the city-manager global, nor at +0x78..+0x8C in the light-grid code (0x258000..0x25A400; its +0x80 byte
      reads are the light definition's flag)

### City (four cities: Atlanta, Detroit, San Diego, Tokyo)
- [x] F-30 City resident `.pck`: mesh headers, instance table (651 instances in Atlanta), material tables
- [x] F-31 City shaders parsed per type: simple, window (UV2 layer), detail (tiled alpha grain)
- [x] F-32 City geometry not referenced by the instance table (2026-12-08: most of the missing ground was the
      exporter's placement reading, not missing data: a 0x7A00B8 tag is the record's vtable at record +0x10, so the
      definition is at tag −4 (tag +0x5C is the next record's), and definition meshes are already in definition space,
      so the matrix alone places them (FUN_00256E30 / FUN_002ADAF8); the exporter took the neighbour's definition for
      1,953 of Atlanta's 3,608 placements (7 unresolved) and added the local centre twice (median 14.5 m). Fixed (city.md
      "Placed instances"): Atlanta's collision footprint with nothing drawn over it fell from 34 % to 21 %, the
      Bucktown start straight from 23 % to 11 %, and the Bucktown roads and junctions are continuous. Then the mesh
      reader: packet records are 8 bytes, not 16, so 27 % of the city's VU batches were never decoded (city.md
      "Mesh format differences from cars"); fixed, every batch of the four cities decodes and the footprint gap fell to 3.6 % (road 3 %,
      freeway 10 %). Closed 2026-12-08: the rest is data. Of the remaining gap 73 cells (of 91,115) are kerb slivers of one
      or two 2 m cells; the larger patches (40..320 cells) are block interiors and courtyards enclosed by buildings,
      seen only from above (top-down renders at x −823, −1078, −670, −559, 230, −112, −592, −466), and the only two
      meshes no record draws are the reflection sky dome 0xFA3A0 and a 2 m object, so nothing in the pack would
      cover them. What is left otherwise looked like water with no surface mesh (the area at
      x 473..749, z −895..−769 with only a collision floor at y 0, the strip east of the freeway), but it is not water (checked 2026-12-08). The "lake" at x 473..749 is the courtyard of an apartment block ringed by
      four- and five-storey placements, and east of the freeway lies off-limits ground behind the sound wall; no
      mesh in the pack covers either (every batch decodes, every record resolves), so they stay as the data has
      them. Found on the way and fixed: the 18 city material tables are per-record variants (byte +0x0A) and the sky
      hat has its own table at root +0x10 (city.md "Materials"), so the sky now shows its own night sky and
      skyline and buildings their variant textures; city V3-8 positions delta-coded under STMOD 2 decode. Earlier notes: all five mesh slots of `0x79FF88`
      instances and `0x7A0090` placement definitions are drawn (1,350 of 1,353 meshes; they are geometry layers per
      pass, not LODs); Atlanta shows ground, parks, markings, foliage and lights. Some block interiors still black. Example found by
      the golden drive: the road surface around (300..310, ·, 100..125) near the Atlanta garage is missing (collision
      is there; the clear colour shows through), which exposes an upside-down skyscraper below the road, i.e. the
      city's mirrored reflection geometry. Every embedded mesh of the resident pack is drawn except two
      (0xFA3A0, a 100 m dome: the second sky-hat mesh; 0x4D2490, 20 vertices), and the `.ppf` packs carry no geometry (F-39):
      the renderer culls nothing (`cull_mode: None`). The ground tiles there are 30 m squares (instance 0x4C2090
      covers x 280..310, z 125..155) and no instance or placement covers x 280..310, z 95..125 at all; the scan finds
      every 0x79FF88 / 0x7A00B8 tag at any 4-byte alignment, and the 7 unresolved placements (null or 0x7A0090-less
      definitions) are elsewhere in the city. So the resident data has no ground for that tile; nor does the garage
      library (`atlanta_midnight_clear_garage_props.pck`: 12 class-1 parts, the garage interior at x 310..330,
      z 129..155). Open: where the game gets it (or whether the PS2 shows the hole too). The
      mirrored skyline is ordinary geometry in the decal slot (+0x1C, pass 8) far below the streets (e.g. meshes
      0x57E2F0 / 0x586140, y −208 / −279 to −17), normally hidden by the road through the depth test, so it needs no
      separate pass; it only shows through the missing tile). A larger case (2026-12-06): around the Bucktown start
      straight (x −200..−130, z 20..−60) whole lots and road stretches show the clear colour (it follows the time of
      day: olive at midnight, mauve at dusk; `--cam -156,60,0,0,-1.2`), with their decals (lane lines, the "HOTEL
      ROSS" lettering) and props drawn on nothing; no exported mesh at ground height (y 4..9) covers (−156, 0) or
      (−156, −20), while the collision there is solid. The car-level view shows it as a band across the road and
      patches below the horizon (GU-48's on-screen check). Ruled out (2026-12-06): every 0x79FF88 / 0x7A00B8 /
      0x7A0090 tag is 8-aligned (the exporter's 8-byte scans miss none); all 1,350 slot pointers of instances and
      definitions reach mesh headers with 1..64 materials (none dropped by the header heuristic); no flat 30 m tile is
      misplaced (the 82 in the city sit at plausible heights) and no mesh lies outside the city bounds but the sea /
      edge pieces. So the missing ground is not in the city pack's mesh structures at all; the instance slots hold
      no stream handles (3,060 null, 1,350 addresses), and City_Fixup's resource references (root +0x1D4 and the 20
      words from +0x1D8, resolved through DAT_00618938 +0x10 vt+0x24) are 5 texture objects (tag 0x7A2320); and
      the batch decoder loses no block: of the Atlanta pack's VU batches 10,850 carry V3-16 positions at header +0x62
      (decoded), only 26 V3-8, one V3-32 and 16 none, far too few for whole blocks. Open as above)
- [x] F-33 All city structures named via `City_Fixup` (`docs/engine/overview.md`): every root field mapped
      (traced 2026-12-13: city.md "City root", every field City_Fixup touches with its fixup and role; +0x1C is the
      city's PVS, +0x20 its switch, +0x24 the 150 m draw radius without it; the zone record's +0x00 is its district name (resolved
      2026-12-13, city.md; the records are the districts, e.g. Tokyo's `asakusa` … `wharf`); open:
      the roles of the 21 texture references +0x1D4..+0x224 (2026-12-13: resolved for 1..21 in city.md, the city's
      shared textures (detail grains, the `hdr_object` colour strip, shared bases) and `none`; open: entry 0, a
      skyline-over-glow image no binding references, whose run-time reader is not found: no `lw …, 0x1D4` in the exe
      outside City_Fixup / the destructor has the city root as its base, 2026-12-13, so a reader would index the
      array or copy the pointer), and +0x22C / +0x230 /
      +0x234, for which no reader was found (the manager's own vtable methods scanned too; identical in all 36
      variants, +0x234 a zero byte and packer padding)). Closed 2026-12-13: these four have no reader in the game —
      beyond the scans above, the only `addiu …, 0x1D4` in the city code (0x240000..0x262000) is City_Fixup's own
      (0x2591B4), and following the register after each of the 172 loads of the city manager DAT_00615B40 (60
      instructions, moves tracked) finds no +0x1D4 load or base and no +0x22C / +0x230 / +0x234 access; the port
      ignores them (city.md))
- [x] F-34 Remaining city shader types: `0x007A1FC8` is class 2, template-driven: template (flags >> 15) & 0x7F from
      the table FUN_002B43E8 fills (0 city_facade … 5 hdr_object, 6 doublesided, 7 double_sided_hdr_object,
      8 doublesided_prop); `hdr_object`'s `basecolor %1..%4` tint is exported as the material colour factor
      (`CityMaterials.TemplateTint`). `0x007B21F8` is class 0x14 (vtable 0x62F578), the brake-glow shader: setup
      FUN_003B9780 registers `brakeTemp` (default 0) in slot byte +0x30, and the draw FUN_003B9848 sets the base colour
      from it (white at 0, then towards (1, 0.6, 0.5) and (1, 0.8, 0.6)) and uploads the light set with the ambient
      lerped by brakeTemp² (FUN_002AE1D0, R-13); in packed city shaders the slot points into the caller's runtime array
      (as for the light cards, GU-31), and at the registered 0 it is a plain textured draw, as exported. `water`
      (city.md "Water": the named class-1 shader `water.shadert`, passes 2 / 3 ported in one fragment, Pass::Water;
      pass 1 writes destination alpha only and is not drawn). City `road_reflector` (city.md "Road reflectors": state
      mask +0x2C = 0x339, overwrite, Pass::Overwrite). Texture scroll: `city_texscroll_doublesided` (SD, slidet 1.5 / s,
      via the +0x1C container like the light cards); `city_texscroll` is used by no city pack. Light shafts: the
      additive mesh slot (+0x20, city.md pass table), ported; the `city_lightshaft` template is referenced by no
      exported asset. Flare light maps: the class 0x13 cards (`city_flarebg` / `city_flarelightmap`, GU-31).
      Moved: `city_specular` (base at basecolor 127 plus an additive `city_reflect_ci` env-map reflection, alpha %2;
      27 named instances) to R-10; class 2's own render states (hdr_object alphablend / alpharef 45, doublesided
      cull none / colorwrite rgb) to R-08
- [x] F-35 Time-of-day/weather variants: dawn/dusk/midnight x clear/cloudy/rainy, plus `_fog` files (all
      36 variants export (`mc3de world`) and switch; per-variant fog/sky applied; `_fog` packs = pre-built particle-fog volumes, format,
      fading and draw traced (weather.md). The texture is `fx_particlefog_particle`; read (`mc3_assets::fogpack`, all 36 packs) and drawn
      in the engine (`mc3::particlefog`, GU-27). Audit 2026-12-13 of the
      variant parFileIO (`<city>_<time>_<weather>.parfileio`, 41 keys, embedded at city root +0x40, city.md "City
      root"): the engine reads fog colour / start / end / clamp, the ambient tweak radius / constant, the vehicle
      modifier, `mAmbientLight`, the directional rotation / elevation / colour, `light_glow_size`, `flare_size`,
      road shine and reflection width / height, `m_globalLightMod`; the export applies Hue / Saturation / Value.
      `fog_threshold` and the `indoor_*` set have no effect (FUN_00257D78 uses threshold 0 and lerps to indoor with
      weight 0); `Brightness` is the present copy's level (corrected 2026-12-22, glow.md "Display output"). The eight sites that take the parFileIO's address (DAT_00615B40 + 0x40:
      0x1DB4FC, 0x251BD8, 0x25245C, 0x25779C, 0x2FB790 → FUN_0025D1E0 the light direction, 0x38A3D0, 0x38E2AC,
      0x390D84) read only ported fields (+0xA0 ambient, +0xC0 / +0xC4 direction, +0x88 flare size, +0x48 / +0x4C the
      ambient tweak, +0x120 reflection width, +0x138 Hue). Found since (root offset = field + 0x40):
      `lightfog_scale` has no effect (all five FUN_00257D78 callers pass mode 0); `refl_bk_color` is the no-sky
      clear colour (FUN_00257A78, glow.md); `m_reflectedObjectColorMod` scales the city's additive slot (the
      instance / placement draws' pass 4 base colour, 0x24B520 / 0x2564D8: rgb × 255 / 128; ported 2026-12-13,
      `additive_slot_color`, `Scene::scale_pass_colors`); `m_ambientScale`, `m_staticLightYOffset` and
      `m_staticLightColor` belong to the player car's own rig FUN_002FB3B0 / FUN_002FB1B8 (and the garage's
      FUN_002FAFB8), ported 2026-12-13 (city.md "Player car rig", `lightrig::CarRig`): the engine had lit the player
      car with the traffic rig FUN_00258750. No reader (by direct root loads, functions given the root, the eight
      address sites, and the name strings, referenced only by the registration FUN_0025CC10): `refl_dist`,
      `light_glow_intensity`, `flare_on` / `flare_intensiry` / `flare_distance`, the skylight set,
      `mLightAttenuation`, `mLightFalloff`. Every parFileIO key is accounted for. Rain and snow drawing is R-16; their files are read, F-42)
- [x] F-36 City boundary/collision `_bnd` (version 9) and `.bnd` (46) (polygon-soup bounds (types 9/10)
      decoded and exported for all four cities with per-polygon surfaces; the 46 text `.bnd` files (traffic-vehicle
      boxes, agro chunks, the rider ragdoll, the 18-wheelers' composites) are parsed by `mc3_assets::bnd`
      (bounds-text.md: box, hotdog, geometry, composite, from the readers' keyword tables). Every city `_bnd` holds
      exactly two bounds, one of type 9 and one of type 10 (checked in all four), so the city collision is complete;
      using the traffic bounds belongs to F-20)
- [x] F-37 Visibility: `.occlude` occluders traced and parsed (`mc3_assets::occlude`, occlusion.md: format,
      activation distance, silhouette planes, run-time outline); `<city>_pvs.aib` is an unused road graph the game
      never opens. Running the occlusion test in the engine is performance-only (nothing visible changes) and is
      deferred to R-06 (culling)
- [x] F-38 Road network / navigation graph (`.graph`), AI tables (`.ait`, `.aib`), `.map`, `.density`: the road graph
      `<city>_city.aib` decoded and read by the engine (roadgraph.md, `mc3_assets::roadgraph`): vertices,
      Hermite-curve edges, roads, traffic signals (0x24) and controllers (0x38, the green / amber cycle and the pair
      groups traced), the routing block (a 50 m road grid and an intersection next-hop table, every pair routable),
      lane links (+0x0C left, +0x0E right), the road centre (+0x08), the route planner (`RoadGraph::plan_route`) and the
      nearest-edge search; edge +0x04 = speed in 0.1 m/s, +0x06 = run-time occupied length (dm), +0x0A = lane width ×
      10, flags 0x01 (x-z evaluation) / 0x10 (no lane changes) with 0x02 / 0x20 set at run time; road +0x18 (copied to
      +0x1C) has no reader found (loads after the road accessor FUN_005017E8 and in the graph code searched); used by
      the traffic (AI-02). `<city>.graph` = the pedestrian sidewalk graph, read by `mc3_assets::sidewalk` (all four
      cities); the `.ait` files = reflector / trash rails (ported); `.map` = controller maps (controls.md); `.density` =
      traffic spawn weights (`mc3_assets::traffic`)
- [x] F-39 City streaming layout (what is resident vs streamed; zones; `.cagl`, `.rel`?) (closed 2026-12-13,
      city.md "Streaming"): everything but texture levels is resident in the city `.pck` (meshes, instances,
      placements, PVS, lights, texture objects with 18 resident levels in Atlanta; collision in `_bnd`); only texture
      levels stream, from `<city>_midnight_<weather>.ppf` (pack 123), requested at bind time (FUN_002B8718 → FUN_0042CC30,
      priority 3) in the city's instance / placement draws (mode DAT_00615FEC = 2), with the texture's 16 × 16 4-bit
      thumbnail (city root +0x228, 838 entries, uploaded by FUN_002BA1F0) drawn until the level arrives. There are no
      streaming zones (the city's cells are the PVS, F-33). `.cagl` is the creature animation group list
      (traffic.md), `.rel` is the DNAS network-authentication module (not part of the city). The engine loads every
      level up front; the distance thumbnail rule is GU-111.)
- [x] F-40 Global lighting (`global_lighting.gt`, `.gt` 36), HDR tune (`tune/hdr`), colour filters (`.mccolorfilter`):
      `.mccolorfilter` traced and drawn by the engine; `global_lighting.gt` parsed (city.md) and shown unused (no reader
      of the loaded values anywhere in the executable); the object light rig (parFileIO ambient / sun + the two
      strongest city point lights, FUN_00258750) and all parFileIO field offsets traced (city.md), the placed point
      lights read (`mc3_assets::prop`) and the rig ported (`mc3::lightrig`); applying it to car / prop shading is R-13;
      `tune/hdr/*.mcfbglowparams` frame-buffer glow is R-15 (glow.md)
- [x] F-41 Sky domes (`skyhat_*.parfileio`), per-city/time `.parfileio` (246) and `.gma` scene settings: sky hat
      traced (city.md: layer angles / speeds, `offset`, first mesh for the main view, second for reflections;
      static in every variant; the export emits only the main mesh); `.parfileio` fields mapped (city.md) and read
      by the engine; `.gma` are RGB gamma ramps the PS2 game never reads (no `gma` string in the executable)
- [x] F-42 Weather: rain (`.mcrain`), snow (`.snow`), particle fog (`tune/particlefog`), ambient wind: rain and
      snow readers traced (weather.md); the particle fog folders are empty on the disc; wind sound is F-104;
      drawing is R-16
- [x] F-43 Trains/trams (`.train`, `.traintype`) and their tracks: tracks built from the road graph's railway
      roads, placement, run/brake/wait/reverse movement and car poses ported (`mc3::trains`, trains.md); train
      sounds stay with A-05, materials with GU-22
- [x] F-44 Reflectors and street-light flares (`<city>_reflector.ait`, `.mcspotlight`): road reflectors traced and
      drawn (reflectors.md, `mc3::reflectors`, GU-23). Re-scoped: `.mcspotlight` is the car headlight spotlight tune
      (`tune/vehicle/default.mcspotlight`, hi-beam fields) → R-12; street-light glows/flares are the city glow objects
      and parFileIO `light_glow_*` / `flare_*` settings → F-25 / R-15

### Animation and cutscenes
- [x] F-50 `.anim` (1,597) and `.sanim` (21) skeletal animation: `.anim` = ANI1 frame-major channels (`Anim`, all
      1,597), `.sanim` = delta-coded fixed-point camera stream (`SAnim`, all 21, matching their `.anim` twins);
      channels = the skeleton's unlocked DOFs, bone order, trans X/Y/Z then rot X/Y/Z per bone; compiled bone records
      decoded and the pedestrian (22 bones, 69 ch) and rider (34 bones, 105 ch) skeletons match; root motion and
      mirroring traced (anim.md). The player (euler composition, interpolation) is ported with the features that
      animate: pedestrians X-11, rider F-19, cutscenes F-51
- [x] F-51 Cutscenes (`cutscene/`, ~1,150 folders): cameras, actors, timing, audio sync (`.cs`, `.play`?) (partial: the
      `cast.cs` / `events.cs` structure and the loader's keywords are documented, cutscenes.md; the 465 `.anim` files are ANI1
      channel animations parsed by `mc3_assets::anim1`; the 21 `.sanim` (`aniD`) duplicates are unused; the per-actor `.anim`
      path is never reached, so no `.anim` is loaded and only the two scenes with `cast.ian` animate (GU-117; 2026-12-13: FUN_0026CC48's only callers are FUN_003DF450's two calls, 0x3DF488 intro
      race +0x6B4 / 0x3DF4AC outro +0x6F4, no data reference to it, and it always passes the constant 0 to the scene
      loader, vfunc +0x10 of object +0x10C20, which then loads `cast.ian`, decoded by `parse_ian`); the channels: the camera's 10 (position, Euler, focal length, aperture,
      2 unused) and the actor's 105 (rider pose: 3 root + 34 bones × 3 Euler); the engine's
      playback (the camera, actor, event and skeleton-pose logic is traced, cutscenes.md; the scene placement: race
      object +0x6B4 / +0x6C0 (intro) or +0x6F4 / +0x700 (outro) via FUN_0026CD48, filled from the `.rac`
      `CutSceneList`: the entry for the race's racer count, at `Pos` facing `EndPos`),
      (audio sync: none, no shipped cutscene has an `AUDIOSTREAM` event, cutscenes.md "Audio"); ported: `mc3_assets::cutscene` parses every `cast.cs` / `events.cs`, `mc3::cutscene` plays the scene
      clock, events (startup, timed, the parked `ENDSCENE`, `GENERIC` strings) and the camera (cast.ian frames or the
      quantized ANI1 curves, nearest frame, placement), `--cutscene NAME --cutscene-at p,d`, and the race intro
      (`--race`); actors (2026-12-13: the only animated scenes' one actor is the race starter
      `DETstarter02_m` (`cast.cs`: `ref ENTITY DETstarter02_m`, `ANIM DETstarter02_m/DETstarter02_m`), and its 105
      `cast.ian` values per frame match the riders' 105-channel layout, 3 root + 34 bones × 3 Euler, `PackClip.Pose`;
      the starter is rider slot 62 of `rider.ppf` (its name is in that slot only; `customriders.txt` lists the 70
      slots' riders in order, counts 3 + 6 + 9 × 3 + 5 × 4 + 14 × 1, the 14 `<CTY>starter..` last), so its model,
      34-bone skeleton and pose are `RiderModel` / `PackClip.Pose` and it exports as `rider_62.glb`; drawn with the engine's
      skinned path (F-19). Traced 2026-12-13: the cast.ian actor is a pedestrian-system instance —
      the cutscene client (DAT_006163C8, vtable 0x625518 at +0x0C) creates it in slot +0x30 FUN_0026C778 through the
      ped manager's FUN_0045E968 (a name with `starter`: the `racestarter` / `racestarter_m` animation groups, then
      FUN_00465DB0), and each frame (actor update FUN_00314560, +0x40 set) slot +0x34 FUN_005BBD90 → FUN_0045F890
      stores the frame's values at instance +0x158 and the actor's 3 × 4 matrix (+0x10) at +0xF0..+0x11C; the instance
      draw FUN_00460350 (cutscene-driven, +0x154 bit 6) points the skeleton's world matrix (+0x0C) at +0xF0 and poses
      with FUN_00458C88(+0x158, skeleton, 1): root = values 0..2 (FUN_00458FD8), rotations from value 3. Ported:
      `Cutscene::actors` (ENTITYPOS matrix × the scene transform, ENTITYANIM phase; `place` re-runs the startup
      events, as the game places before starting), `cutscene::rider_slot`, and the engine loads `riders/rider_NN.glb`
      and poses / skins / places it each frame (`CutsceneActor`; checked by eye: `--cutscene racestart_13l_puffy_2c_1
      --cutscene-at 271.694,0,-720.654,-5,0,0` in Detroit shows the starter walking at the race spot). Its
      second shader passes are drawn since GU-174); the camera's clip planes and FOV
      scale, GU-43)
- [x] F-52 Camera tracks (`.camtrackcs` 496: chase cams per car), POV cams (`.campovcs` 94), `tune/camera`:
      chase (ported), POV and `camfx` field registrations traced (camera.md); POV / shake behaviour is X-17
- [x] F-53 Rider and ped animation sets, ragdoll setup (`ped_ragdoll.phys`, `.rag`) (partial: `.rag` / `.flex`
      grammar and the related phys / surface files traced, ragdoll.md. Rider animation sets: done under F-19 —
      `PackClip` reads each bike pack's 42 sampled clips (tag 0x7AE048), the 58-entry request / state table (17
      request + 41 state clips, identical in the 12 packs) and the three streamed cloth clips per rider slot
      (`RiderModel.ReadCloth`), with posing by `PackClip.Pose` (anim.md "Compiled clips in packs"). Pedestrian
      animation sets: the `tune/ped/<city>/` `.cagl` groups and `.cal` lists (traffic.md), read by
      `PedAnimList`: per city `creatureanimgroup` → mped01 / fped01 (23 slots each, every clip a 69-channel
      `ped/anim` file) and `racestarter` / `racestarter_m` → 8 slots of 105-channel clips (the starters are rider
      slots, F-51); 48 of the 114 `ped/anim` files are in no list. Ragdolls: the five `.rag` files parsed by
      `Ragdoll` (bound count from the creature object, anchors from `bones:` when no `anchorBone:`, ragdoll.md);
      no `.flex` ships; `ped_ragdoll.phys` parses with `mc3_assets::phys` (F-60). The articulated simulation is
      X-09 / X-11)

### Physics data
- [x] F-60 Vehicle physics tune (`tune/vehicle/*.vehicle`, `.phys` 36, `physicslib/*.physicst` 29 surfaces): the
      `physicst` surfaces are read and used by the car sim; the only `.vehicle` files are the 41 traffic tunes
      (`tune/traffic`, read by `mc3_assets::traffic`, F-20; the player cars' physics come from their packs,
      vehicle-physics.md); the `.phys` archetypes (`tune/phys` 35, `tune/rider` 17) all parse with `mc3_assets::phys`
- [x] F-61 Vehicle bounds (`*_bound.phys`) and collision shapes: player cars' type-3 hull bounds read from their
      main packs (all 67) and used as the chassis collider; the traffic vehicles' text bounds (`va_*/bound/*.bnd`:
      boxes, the 18-wheelers' composites) and physics archetypes (`tune/phys/*_bound.phys`: mass, angInertia, flags,
      damping) are parsed by `mc3_assets::bnd` / `mc3_assets::phys` (all files on the disc); using them is F-20
- [x] F-62 Surface types and their sound/particle links (`.sndsurfacesoundlistentry`): surface fields incl.
      ptxindex/ptxthreshold/SndFx traced (vehicle-physics.md); sound links done (A-05); particle indices 0..7 →
      `tune/effects/{dirt,dust,grass,leaf,smoke,snow,splash,rock}.asbirthrule`, trigger and emission traced
      (particles.md); index 6 = water splash path; the birth-rule particle simulation itself is X-19
- [x] F-63 Special abilities (`.specialability`: Agro, Roar, Zone) and powerups (`.mcpowerup`, `tune/powerup`):
      all fields traced incl. the embedded time warper and `.timewarper` (abilities.md); behaviour is X-10

### Gameplay data
- [x] F-70 Race definitions (`.rac` 925, `.srac`, `tune/race/*.race`), checkpoints (`tune/checkpoint`): the `.rac`
      parser and every section's grammar, checkpoints, opponents / routes / AI info, shortcuts, `.mccp`,
      `careercruise.race`, `.srac` documented (race.md); column meanings of triggers, props, ambients and the pass
      test belong to the race logic (X-12)
- [x] F-71 Race playback/ghost or AI path data (`.play` 1,366?) identified: the 1,366 `.play` files are audio
      playlists (`num_songs:` lists, audio.md); no ghost data exists (no `ghost` string in the executable, replays are
      recorded at run time, X-22); AI paths are the `Route` / `CarAiInfo` blocks inside each `.rac` (F-70)
- [x] F-72 Race info (`.rinf` 927), autocross (`.autox`), resets (`.reset`): all three readers traced (race.md);
      `.reset` parsed by the engine and used for the spawn; using race info and autocross times waits on race logic
      (X-12); the full race record comes from `.locinf` (F-75)
- [x] F-73 Career progression (`tune/progress/*.progress`, `flow.progress`, `.mediator`, rewards, rubber-banding,
      dynamic difficulty): every file's reader traced (progress.md); the career logic using them is X-13, rubber
      banding at run time X-11
- [x] F-74 Unlock/condition files (`*unlocked`, `100percent*`, side quests, clubs, tutorials, `.conditions`):
      `tune.conditions` (cruise time-of-day / weather), `unlockingrules.csv` (type tables, OR-of-AND evaluation,
      condition tests), `tune.sidequests` and the task scripts (Tournament / TokyoTournament clubs, CareerStart,
      Movie announcements and tutorials incl. `100percent*`, CruiseInGivenCity) traced (progress.md); running the
      career with them is X-13
- [x] F-75 Locations (`.loc`, `.locinf`, `.override`) — garages, shops, race starts: readers traced
      (locations.md): per-city race lists with purpose / vehicle-demand weights and the `.locinf` race records, race
      linkages, Hookman encounters, career order; `.override` = road-graph intersection ellipses. Garage and race
      start placement: `.reset` (race.md); shops/garages as map locations come with the career flow (X-13)
- [x] F-76 Traffic tune (`tune/traffic`, `carspacing`), ped tune (`tune/ped`): `.density`, ambient `.vehicle`,
      `.mcambientwindow`, ped `.cal` / `.cagl` readers traced (traffic.md); `carspacing` has no reader in the game;
      using them is the traffic/ped AI (X-11)
- [x] F-77 Race editor data (`tune/raceeditor`): one layout tune, `editor.parfileio` (race.md); the editor itself is
      X-22, saved races X-21
- [x] F-78 Customisation tables (`.mccarcustom` 84, `.mcgarage` 96, `.colors`, paint/vinyl/rim/neon catalogues,
      prices): catalogues, `.mccarcustom`, garage tunes traced (customisation.md). Re-scoped: upgrade prices live
      in `flash/ms_vp_*.pck` (F-90); `.colors` is an audio colour table (A-05 / F-104)
- [x] F-79 Stock car config (`.carcfg` 1,086 incl. presets) — wheel fields decoded
- [x] F-80 All remaining `.carcfg` fields (paint, vinyls, parts, neon, hydraulics, performance upgrades): every
      registered field and offset (car-definition.md); note `CustomWindowFontFront/Rear` share one byte

### UI and text
- [x] F-90 Front-end packs (`flash/*.pck`: `bg_*`, `garage`, `legal_*`, `toplevel`, `transition`, rewards,
      per-car `ds_/ms_/ps_/vs_` cards) — format identified (Flash/SWF-like?) and rendered
      (finding: each pack is a serialised object-graph image (same layout as other `.pck`, stage 640x480 in the root)
      of a converted Flash movie (`bg_main.swf`, `pause.swf`, … named in the executable) with ActionScript names and
      UI strings; there is no embedded SWF, so the game runs its own Flash player over these objects (X-15);
      2026-12-06: the object model is traced from the fixups FUN_0020B860 / FUN_0020EBE0 / FUN_00213320
      (docs/formats/flash.md: the root with its stage, frame rate and character table, eight character kinds —
      shape, sprite, button-like, bitmap, font, static text, edit text — and five frame-record kinds — place object,
      place with clip actions, remove, do action — with their vtables and pointer layouts, checked over the
      packs). Also traced 2026-12-06: the place-object fields, the shape command stream with its fill / line / gradient
      styles, the colour transform, and the bitmaps, which `FlashPack` / `mc3de flash` decode (all 35,279 of the 767
      packs: PSMT8 swizzled, PSMT4 linear); static previews of frames (`FlashRaster`: shapes with solid, gradient
      and bitmap fills, nested sprites, matrices, colour transforms, fonts and static text, with the swizzled / linear
      texel rule of the image record +0x30; `legal_en` renders in full; buttons and edit text traced and previewed,
      2026-12-06; the ActionScript VM's opcodes, value types and script sources traced and every script disassembled by
      `FlashScript`, with the 1,003 `_global` members of the game ↔ movie interface counted; the clip properties,
      methods and the world / colour update FUN_0020D3D0 traced; a preview player, `FlashPlayer`, runs the scripts:
      `legal_en` settles on the stage after 60 frames; the movie step and timeline rules traced and followed,
      FUN_0020AC80 / FUN_0020D210 / FUN_0020F9C8 / FUN_0020C140; the engine has its own reader,
      `mc3_assets::flash`: characters, frames, place records, textures and font pages, 2026-12-06; and its own
      player, `mc3::flash`: the timeline step, the VM and the draw of shapes, text, buttons and edit text as triangle
      batches for the 2D layer, `UiLayer::draw_triangles`; the top-level helpers Math / Array / Color / Sound
      traced and provided, FUN_0020DA88; Sound's start / stop drive the game's single front-end voice, ported).
      Closed 2026-12-13: the format is identified, decoded and rendered in both the tooling and the engine; the
      engine-side `_global` values each screen reads and writes are the front end's work, moved to U-01)
- [x] F-91 `.ui` (1,116) screen definitions (2026-12-07, frontend.md "`.ui` files"): all are `type: a` layout tunes
      (root `ui`, 169 key names), read by the menu container `raceMenuBase` from `tune/ui[/ingame]/<lang>/<name>.ui`
      with an English fallback (FUN_0041E240); the front end ships English layouts only, the in-race folders six
      languages; `xbox/`, `xboxws/` are unused on the PS2. Engine: `tune::ui_path`. What each screen does with its
      keys is the front-end work (X-15, U-01..U-09)
- [x] F-92 HUD component tunes (`.hud*`, `.mchud*`: speedometer, map, lap counter, rank, nitro, gear, damage,
      rear-view mirror, splash texts) incl. split-screen `*sharednumviewports` variants: every type's registration
      mapped (hud.md); speedometer, tachometer, gear and local map drawn (hud.rs); `.hudturningindicator*` and the
      `.hudnitrosharedm` background keys are not read by the game; drawing the other components is X-16
- [x] F-93 String tables (`.strtbl` 9) and per-language text (`navtitle*_{en,de,fr,es,it,jp}.txt`), `.csv` (526): `.strtbl`
      decoded and exported per language; navtitle files are localised UI layouts and the csv files plain text, both
      described in docs/formats/strings.md (their use: F-92 HUD layouts, F-94 subtitles, F-74 unlock rules)
- [x] F-94 Subtitles (`tune/subtitle`): 524 csv tracks parsed as FUN_005A0070 does (timing, control rows,
      five languages, thought flag; docs/formats/strings.md). Drawing them belongs to the HUD/cutscene work
- [x] F-95 Fonts (`fonts/`, `.fonttex`) incl. Japanese glyphs: the 24 fonts are decoded (F-06); Japanese would load
      from `fontsj` (language 6, 0x4B7278), which the PAL disc does not contain, so there are no Japanese glyphs to port

### Audio
- [x] F-100 RSTM streams (2,213; mono/stereo PS-ADPCM)
- [x] F-101 SBlk v3 sound banks (283 banks, 3,361 sounds, per-sound rates)
- [x] F-102 Bank sound/grain semantics beyond tones: the SCREAM grain sequencer (240 Hz ticks, every handler of the
      table at 0x10E88, R250 rand, register / random tone fields, pitch bend ranges) is traced (audio.md "SCREAM grain
      sequencer") and ported (`mc3_audio::scream`, bank export v5 with grain programs, LFO records and tone ADSR; stops and child sounds, GU-36)
- [x] F-103 Engine sound tables (`.td` 284 per car) and how RPM/load map to samples/pitch: `.td` = names → bank sound
      index + a keep-alive-when-silent flag (FUN_004481C0, audio.md); the band RPMs (Min/Max/Mid) and crossfade come
      from the vehAudio samples and are ported (`engine_sound`, FUN_002EBB20)
- [x] F-104 Audio tune files: `.audwheel`, `.audbackfire`, `.audbigair`, `.audhorn`, `.audsiren`, `.audimpact`,
      `.audwind`, `.audfire`, `.audpowerup`, `.audeventdata`, `.xmix`/`.mix`, `tune/audio`: all readers traced
      (audio.md); `.audsiren`, `.audpowerup` and `.xmix` are not read by the game; the backfire files'
      `BackfiretriggerRPM` key never matches; behaviour is A-05 / X-18
- [x] F-105 Music: radio stations / playlists (DUB soundtrack), stream name mapping: names mapped (P-04); channels,
      per-channel race / race-over / race-over-lose playlists, front end / garage / race editor lists and the song pick
      rule traced (audio.md) and ported for cruise (`sound::Playlist`, GU-05)
- [x] F-106 Speech: crew/opponent/cop chatter selection rules: the garage / results pools, cop / heli / ped /
      pre-race / narrator pools and the event → pool dispatch (FUN_001A4C18) traced (audio.md); raising the events
      belongs to X-11 / X-12 / X-13
- [x] F-107 Load-screen audio (`audio/loadscreen`): 16-bit mono PCM at 24 kHz, picked by rand() % 18 + 1 (loader
      0x1AC3D0, docs/formats/audio.md) and played while the city loads; its volume call is not traced (full volume)

### Video
- [x] F-110 PSS movies (`VIDEO/`: Rockstar, intro, SD logo, tutorials, story, rewards) — MPEG-2 + ADPCM demux:
      `Imaging/Pss.cs` + `mc3de movies` (MPEG-2 ES + the game's IMA ADPCM decode, FUN_003A2350, 48 kHz stereo WAV;
      optional ffmpeg `.mkv` mux); playback in the engine is K-04
- [x] F-111 In-game texture movies (`tune/texmovie`, `.ipu` 18), movie lists (`ps2movies.txt`, `.movie`): the movie
      list and `.movie` tunes are described, and the 18 IPU stills decode exactly as the game's IDEC path
      (`Imaging/Ipu.cs`, `mc3de screens`, docs/formats/movies.md)

## 3. Executable reverse engineering (`X`)

Map behaviour well enough to reimplement it; names go in `docs/engine/symbols.csv`.

- [x] X-01 Boot path, `Game_Main`, `Game_Loop` state machine, frame timing
- [x] X-02 Resource loading: `Pck_Load`, fixup context, per-class fixup constructors, fixup managers
- [x] X-03 Shader class registry (62 type IDs -> base fixup + vtable); `shaderlib` templates located
- [x] X-04 VU1 microcode disassembly tooling; mesh renderer programs identified
- [x] X-05 Main-loop states 1-7 confirmed and named (front end, garage, race, network, loading...): request queue
      and states 1-8 traced (overview.md): 1 idle, 2 world (free driving and front-end screens over it), 3 race,
      4 PSS movie, 5 post-race / transition, 6 world (re)load from the front end, 7 front end with the car, 8 front-end
      screen 0 (not a loop state)
- [x] X-06 Shader type IDs mapped to `.shadert` templates (all 62): IDs are shader classes shared by several
      templates; 33 mapped from instances naming their template, the city census adds the city classes, and the
      other 29 are instantiated by no shipped data (overview.md "Shader classes")
- [x] X-07 Geometry/other polymorphic classes (manager 4 byte 0-3, managers 0/1/2/5/7): all eight fixup managers
      have their role (overview.md): 0 base resource loader, 1 simple shaders (IDs 0-2, incl. city tint) + texture
      dictionaries, 2 texture library, 3 second shader-class table, 4 texture references (classes 0-3: image, none,
      named binding, runtime texture; not geometry), 5 on-demand file references, 6 shaders (62 classes), 7 VU
      microcode
- [x] X-08 Car physics: integration step, tyre model, suspension, drivetrain, gears, aero, nitrous, damage
      (closed 2026-12-13 by audit: all traced, vehicle-physics.md / vehicle-arcade.md / vehicle-setup.md, and ported in
      `mc3::carsim` with no open interim, GU-06 / GU-16 / GU-17 / V-02 closed; the body step's position and
      orientation update (x += dt·v, R rotated by dt·ω, FUN_0057A318) is Rapier's own integration of the velocities
      carsim sets, the implicit damper solve FUN_00579E10 is carsim's; nitrous X-10 / V-05, damage F-17)
- [x] X-09 Collision: world vs car, car vs car, car vs props/peds; response and damage (closed 2026-12-13; the
      collision work itself is tracked under V-07 (contacts) and V-08 (damage), where its remaining pieces live:
      peds, cops, the controlled ambients, trailers, the contact callback's parts and the player's type-6 paths).
      Done here: the impact sparks (`fx_spark`, FUN_001D4ED0; update FUN_001D5878, draw FUN_001D5B08, particles.md
      "Sparks"; `mc3::sparks`, with the struck traffic car's burst; the other spark call sites are the prop effects',
      W-04, city.md); the traffic window glass (the `.mcambientwindow` panes, FUN_00229018 → FUN_001F49A8;
      `GlassBurst`, `Emitter::spawn_rotated`); the body bits (DAT_00615838: light scale from the car's object rig,
      colour index the start's rand % 256, traffic.md; drawn with that rig, GU-113); the impact voice (a hit past
      1000 N·s or a strike binds the car to a traffic sound slot, FUN_00216AD8 / FUN_00216BE0, and strikes the
      pool's audImpact, vtable 0x632A80, built by FUN_0044EE60; ported under A-05, `traffic_sound::bind_contact`;
      the player's own by FUN_0044E0D8 from 0x2CF5E0, `sound::CollisionSound`). No part drops: MC3 has no
      detachable parts (F-17).)
- [x] X-10 Special abilities (Agro, Roar, Zone), slipstream, hydraulics, burnouts, two-wheel driving (done
      2026-12-07): the gauge (player +0xEC: fill by speed / drift / strikes, charges, IN_ZONE activation, time warper,
      camera blend; `mc3::ability`, abilities.md "Gauge", GU-52) with Zone's time warp on the game step, the
      abilities' effects (V-06), the ability bar (hud.md) and its HUD sounds (START / LOOP / END, `GameAudio`; the
      mix events, A-08) and the charge sound (component +0x5C: `Hud_MC3:HUD_SPECIAL_ABILITY`, `common.txt` entry
      54, when a charge is gained); the nitro `vehZone` (car +0x180, `carsim::nitro`), the slipstream turbo (+0x184,
      `carsim::slipstream`), hydraulics and air ride (`carsim::hydraulics` / `airride`), burnouts and two-wheel
      driving (the arcade controller's lean; vehicle-arcade.md). Re-homed: the nitro's charges from powerup pickups
      (FUN_002DB538 type 0) → G-10)
- [x] X-11 AI: opponent driving (racing line, rubber-banding, catch-up), traffic, cops/pursuit, peds (the parts are tracked
      as AI-02 traffic (done 2026-12-13, interim GU-119), AI-03 opponents (done), AI-04 cops (done) and AI-05 peds (done 2026-12-13, interims GU-118))
- [x] X-12 Race logic: checkpoints, laps, positions, finish, resets, wrong-way, out-of-bounds (started: the random-race
      checkpoint generator FUN_003167B0 is traced and ported (`RoadGraph::random_race`, race.md "Random races"); every
      shipped `.rac` is read by `mc3_assets::race` (block tree, header, player start, checkpoints, opponents, cutscene
      list) and `--race NAME` starts the player at `PlayerPosDir` (reset point 0, heading atan2(−dx, −dz)) and plays
      the intro cutscene for the racer count; checkpoint passing (ordered / unordered tests, the hit test, pass,
      laps, finish) is traced and ported (`mc3::race`, race.md "Checkpoint passing"); the timed races' clock (time bonus
      per checkpoint, the countdown and the time-out) is ported; the checkpoint respawn point (a `RespawnAllowed` checkpoint, every
      shipped one, stores car +0x80 / +0x8C, used by the engine's reset) is ported; the player reset FUN_00513758 (player
      vtable 0x634AC8 at object +0xC, slot +0x24) is called only by the race-start placements FUN_003DD5F0 /
      FUN_003E1F88 (each player moved to its grid matrix, reset, then given back its matrix and gear) and by the
      all-players reset FUN_0051A618 (from 0x1A3B64): a search of every `lw +0xC` / `lw +0x24` / `jalr` call site (16)
      finds no other caller, so MC3 has no in-play reset trigger for the player (2026-12-06); the checkpoint markers' fade states and flare
      models, ground discs and arrow icon are ported (`markers.rs`; the smoke is the glow, GU-48; the icon's UV
      scroll is overwritten by the arrow's own pass matrices, G-03; the occluder tests of the icon and discs are ported, occlusion.md); the HUD and positions are ported (hud.md); the race-type lap overrides are traced (race.md "Laps": the menu byte DAT_00619D84, the setup default 0x6C2DE2,
      FUN_003F24C0 / FUN_003F7640 / FUN_003F8728, the autocross, frenzy and (likely) last-man-out classes,
      2026-12-06), not ported with those classes; MC3 has no wrong-way warning
      (no string, HUD element or test in the executable, 2026-12-06); out-of-bounds: the AI racers respawn below the
      routing grid's min y − 10 (FUN_00403450, ported), the player code has no such test; the racer finish FUN_003F4D10 is
      ported for the player: the finish mode (vehicle-arcade.md) and race state 6; closed 2026-12-06: the class lap
      overrides of the shipped race types are ported with their classes (frenzy GU-66, autocross GU-67), and
      last_man_out (FUN_003F8728) has no shipped race; the remaining race classes are tracked by G-02)
- [x] X-13 Career/progression state machine, unlock conditions, money/rewards (from AI-03: in career the race
      mediators key their difficulty preset by the career race's +0x25 and flow FUN_004CFDF8, and the mediator's vt+0x34
      (FUN_003F6D60 / FUN_003F6C10 → FUN_003F65B8 / FUN_003F68F8, `checkpoint.mediator` / `hookmen.mediator`) sets its
      +0x3C dynamic scale and the AI cars' upgrades; FUN_003F6418's fail-safe fade; opponent-ai.md "Difficulty
      presets") (from V-06: Agro's `gAGH` hit statistic through the recorder
      DAT_00619DF8; from GU-80: the traffic contact callback's `gHTR` statistic, FUN_004BF040 key 0x640708, for a
      local player's contact with an undamaged car; autocross slots from the career's slot records FUN_004CD2B0 (the
      port uses the arcade session's: car −1, skill flag clear; GU-67)
      (2026-12-07: the ability-lock bits car +0x14C are traced and ported, `vehicle::locks` / `Car::locks`: set once
      at car set-up by FUN_002DF9A0 / FUN_002DFAE0; the shipped rules unlock all five at `CO_MIN 1`, which a fresh
      profile has, so the port sets only the frenzy / autocross NITRO lock and the cop path's SST lock; every reader
      honours them but the rider-pose ones (F-19); vehicle-arcade.md; the unlocker is ported, `career`: the CSV rows
      (`mc3_assets::unlock`), the `.loc` hookmen and career order (`parse_loc_career`), every id converter, the
      generic-rule and task registries, `IsUnlocked` and its condition tests over a fresh profile, and FUN_002DF9A0's
      player / AI branches from it (`career::player_locks` / `ai_locks`); progress.md; task conditions GU-83; also
      ported: the cruise time-of-day / weather advance, `career::Conditions`, the prize money, `career::Rewards`, and
      Next Race's availability FUN_004D43B0, `career::race_available`, over a fresh profile; the statistics recorder DAT_00619DF8, `stats`, with `gAGH` and `gHTR` recorded; the Tournament task's
      scripts, sequence, scoring, win test, prize and events, `tasks` (progress.md "Tournament task"), not yet run
      by a career flow; the dynamic difficulty, `dyndiff` (progress.md "Dynamic difficulty"), waiting for the
      knowledge base's race records to feed it; the knowledge base, `kb`, and the flow, `flow`; the task manager, its
      scheduler, flow control, save / load and the task classes with the root's update, `taskmgr` (progress.md
      "Task manager"; the mediator's race setups the tasks ask for are `taskmgr::Effect::SetupRaces`, still to
      run); the root's reset, update, events, race booking and percentages, `career_root` (progress.md "Career
      root"; `kSKL` not yet recorded))
      Closed 2026-12-08: the race mediator, `mediator` (progress.md "Race mediator": the flows' bases, cops and
      starter, the memory budget, the vehicle selector's opponent pick, presets, upgrade levels, the nitro level and
      the set-up block FUN_004CD2B0, autocross slots included), run by the root's race entry and by the tasks' race
      set-ups; `kSKL` recorded; the career's save / load (FUN_004BFB10 / FUN_004BF990 with the older-save import),
      `Career::save` / `load_save` as a field stream with a round-trip test; savegame.md's record fields completed.
      The career logic is engine code with tests; re-homed: driving it from the game (the race session reading the
      set-up block, results into `event`, the cruise / race entries; G-04 / G-05), the stream's bytes on a memory
      card (X-21) and the career menus (X-15). The demand bytes of a race without `VehicleDemand` were GU-84 (closed).
- [x] X-14 Garage/customisation logic and pricing (2026-12-08: `garage` (customisation.md "Performance upgrades"):
      the carcfg level bytes and their setter, the pack's price arrays (read by running the `ms_vp_<car>` movie's
      first frame), the profile car record's spent money and parts bits, the purchase FUN_0032D920 and Auto Upgrade
      FUN_0032E710 with the group's unlocked level; the vehicle table's `Group`. Single parts, visual parts and paint
      are priced and charged by the shop movies' ActionScript, which hand the money back through `Fortune` /
      `updateMoney` (FUN_003375C0 / FUN_00337328, `update_money`); a menu install records the part (FUN_00327D08,
      `Shop::installed`); the garage's sell money (FUN_00333D28, `Garage`). Moved on: the
      menus' screens and flags to X-15 / U-03, the visual-part records (sets 0 / 1) to C-03, the dealership's
      screens and car classes to C-02)
- [x] X-15 Front-end/UI engine (how `flash/*.pck` and `.ui` are interpreted) (done 2026-12-13; started 2026-12-06: the packs are loaded in place
      and fixed up by FUN_0020B840 / FUN_0020B860, the player's code at about 0x205000..0x214000; object model in
      docs/formats/flash.md; 2026-12-07: the player's last taken rules traced and fixed in both players (`flash.rs`,
      `FlashPlayer`): children in ascending depth (FUN_0020C900 / FUN_0020C8C8), a place at an occupied depth keeps
      the clip and swaps its character (FUN_0020C0E8, rewinding a sprite past its frame count), clip events run from
      the place record, also for a modify and during frame jumps (FUN_00212F10 is its record's vt+0x10 too), the
      variable lookup's own members → top-level table → `_global` order (FUN_0020C540), edit text's `_width` /
      `_height` (unused by the packs), and the screen scale DAT_0070F1B0 / B4 = viewport size / stage max, equal to
      the port's stretch for every pack's 640 × 480 stage. The interpreter is complete; what each screen's game code
      writes to and reads from `_global` is screen logic, tracked by the screen items: frontend.md covers 20 of the
      menu set's screens, and the rest (Reset_Confirmation, MenuIGTune, MenuModeSelect, MenuVehicle, MenuVideo,
      MenuSaveMessage, MenuRaceOver, MenuResults, MenuRacename, MenuRaceEditor, MenuGenRandom, MenuConfirm and the
      network screens) belong to U-01 / U-03 / U-04 / U-08)
- [x] X-16 HUD drawing and mini-map/GPS route planning (done 2026-12-13; started: the road-graph route planner FUN_00505B48 is traced
      and ported (`RoadGraph::plan_route`, roadgraph.md "Route planning"), but its callers are the AI (opponent
      routes, a player-chasing route) and the world load, not the HUD; the PS2 HUD draws no GPS route at all, only
      the race's checkpoint markers on the local map (FUN_0027EAC0 over the checkpoint list DAT_006C2D20, filled by
      the random-race generator FUN_003167B0; hud.md, race.md); the HUD drawing is U-05's (closed 2026-12-07 with every in-race element drawn and every HUD
      manager element identified; the ones left belong to their modes: the powerup G-10, the flags of types 10 / 11 /
      15, chat and network M-03, the career indicator and maps X-13) and U-06's split-screen variants (closed))
- [x] X-17 Cameras: chase/POV/replay/cutscene camera code (wreck recovery, GU-64: the player's camera reset FUN_005173C0 on player +0x6C when
      the car was righted, and FUN_001C6C08 on player +0x90) (2026-12-13: chase / POV are K-01, cutscenes F-51,
      replays K-05; FUN_005173C0 and its callees are traced, camera.md "Wreck camera reset": a cut back to the chosen
      camera, the lookback released, the camFX slots cleared, and the cinematic camera (+0x4C) reset; the cinematic
      camera (13 trick / finish views, `<car>_cinematic`), the wipeout camera (slot 16) and the camera director (+0x44,
      K-05) are traced, camera.md; 2026-12-13: the cinematic camera (`cinematic.rs`: the `<car>_cinematic` load,
      constructor values for the 79 cars without the file, the 13 view records, the set-up FUN_005213A8, the triggers
      and ends FUN_00517808 for cars, the race-end Finish / Results / Over views) and the wreck reset FUN_005173C0
      (`Game::wreck_camera_reset`) are ported (GU-120); 2026-12-13: the wipeout camera (slot 16, `wipeout.rs`:
      the plain tracker with its set-up values, the switch on the wreck / wipeout modes, the cut / 0.5 s blend, the body
      target, the end cut, the damaged-out branch with ReverseOn −1, the jolt shake and the explosion slow motion
      player +0x2C8) is ported, interims GU-121; left elsewhere: the camera director (+0x44, K-05) and FUN_001C6C08
      (player +0x90, GU-120))
- [x] X-18 Audio engine (A-01 through A-08 complete). Includes spatial playback, engine synthesis,
      effects, music, speech and mixing. Verified zone ducking and recovery and turbo gain tests.
      Speech differences remain in GU-136.
- [x] X-19 Particles (`.ptx` 40) and effects (smoke, sparks, glass, rain, nitrous flames) (`ptx` fields
      traced (particles.md); the roadside debris system (`<city>_trash.ait` rails, paper quads: spawn, wind /
      torque update, draw) traced (particles.md) and the rail width / density bytes read (mc3-assets reflector.rs);
      the `ptx` emitter runtime (spawn, update, colour / radius / rotation over life, both pools) traced and the
      per-emitter simulation ported (`mc3::particles`); the birth-rule (`.asbirthrule`) system's birth / update /
      draw traced (particles.md) and its birth / spew / update ported (`mc3::particles`); the roadside paper system's spawn / update / quad ported (`mc3::particles`, GU-25); the rail spawner
      (car kick-up, ambient carry, node colours from the light rig) ported (`mc3::debris`) and drawn in the engine
      (dynamic-quad layer in mc3-render, `<c>_shared_particle` texture, GU-26); the particle drawing and the effect
      triggers are tracked as R-18 (smoke, sparks, glass, nitrous, backfire, water) and R-16 (rain, snow, fog, sense of
      speed), both complete. Remaining differences in GU-129 and GU-132.)
- [x] X-20 Time of day, weather, lighting and post effects (F-35, F-40, F-42, W-01, W-03 and R-13
      through R-16 complete). Glow tests and dawn, midnight and rainy dusk goldens passed.
      Remaining glow and precipitation differences tracked in GU-128 and GU-129.
- [x] X-21 Save data layout (memory card) and options (from X-13: `Career::save` / `load_save` give the career stream as typed
      fields in order; X-21 encodes them with the writers' sizes) (started: the memory-card job queue, CreateSavegame / SaveCareerData
      submissions, the libmc calls, the save directory names (`BESLES-53717<name>`), the files (`<dir>` = the
      101,076-byte career buffer: header, the options structure, the `XJ97` career stream with its field order and
      record classes; `file01` = the race editor's 75 user races; `icon.sys`; loading, the header check and the import
      of older 67,836-byte saves; the options structure's block map) are in savegame.md; 2026-12-08: the career
      stream's binary form is ported (`careerstream`: every writer's size and alignment, strings as C strings, the
      hookmen's wider `City` / `HookmanIdx`; `encode` and `Fields::from_stream` round-trip a real career,
      `a_career_survives_the_binary_stream`); the 0x1BC car records are decoded (customisation.md: +4 spent, one
      owned-part bit set per FUN_004AF280 part slot, the 0x124 → 0x1BC conversion; `CarRecord::to_bytes` /
      `from_bytes`); the two 0x140-byte blocks are the players' saved control maps (controls.md §4.5); the user-race records
      of `file01` are decoded (race.md "User races": the 0xC0 body is 32 six-byte checkpoints; +0xDA the laps;
      `userraces::UserRaces` encodes / decodes the file); the options reset and the stored 0x104 configuration are
      decoded and encoded (`ps2save::default_options`, `carconfig`, `ps2save::career_file`); `mc3 --profile NAME
      --export-ps2-save DIR` writes a profile as the card folder `BESLES-53717<name>` (the career file, `file01`,
      `icon.sys` built as FUN_001AE1C8 / FUN_00235E80 do with the Shift-JIS widening FUN_00237C28, `iconview.ico`),
      pc-save.md "PS2 export"; the region holds 94 configurations and car records (one per `vehicle.lst` entry), not
      69 (the old-save import's count). Loading an export in PCSX2 is not checked: the menus cannot be driven there
      (as S-02).)
- [x] X-22 Replays and photo mode (if present), race editor (traced, replay.md). 2026-12-13: the Instant Replay
      is ported (replay.md "Ported").
      - What is ported:
        - The input recorder with the mode-1 stream (`RPY1`, the mask / repeat coder, the 0x20000 cap).
        - Re-simulation from the recorded seed, with the 30-frame position check and the desync end. The cars
          drive on the quantised inputs live.
        - Request 0xE from Instant Replay's yes and from Restart Replay.
        - The Cross / Circle / Square / Triangle / Start controls and the `REPLAY_*` help text.
        - The HUD's state-3 rules (no elements, splash channel 2 only; hud.md "Splashes", GU-61).
        - FUN_003F4D10's state-3 return.
        - The three ends, the `Replay` menu (ContinueReplay / RestartReplay) and the 20 s idle restart.
        - The recording discarded on leaving for the front end.
        - The camera director: deck, cut rules, every shot placement, the finish shot, the frozen-time orbit and
          the shot camera as the view (replay.md §4 / §6).
      - Determinism: `tests/replay.rs` (`mc3 --replay-check`) records and replays a headless race with zero drift.
      - Interims: GU-122.
      - Photo mode is not present in the game (replay.md §5).
      - The race editor is G-07.
- [ ] X-23 Split-screen and network (DNAS online, LAN) code paths (autocross gives non-local racers the 599 / 600 finishes, GU-67) (racer +1, the out / arrested flag: no single-player writer, GU-60) (scoped
      2026-12-13, multiplayer.md: the split-screen parts are tracked as M-01 (the front end's two-player choice,
      player 2's own car, per-player controls, the 1/20 s step cap, per-view world icons, player 2's cinematic
      camera, pause / results for player 2, split-screen autocross, two-player replays); the network parts
      (DNAS / GameSpy / net2, input-based sync; GU-67's non-local finishes and GU-60's writer search) as M-04)
- [x] X-24 Random number generation and other determinism-relevant details: one MSVC LCG on two seed words
      (0x6D5550 simulation/sound, 0x6D5558 rand()), reset to 1 at 0x41D5A4, random races seeded from the frame
      counter; frame step FUN_00433440 capped at 1/60 s with replay record/playback (docs/engine/overview.md)
- [x] X-25 Text/tune file parser (`AgeText`/"type: a" format) generic rules for all tune types: field registry
      FUN_0055F7C0 (types 0 string .. 9 vec4, 10 nested), text reader FUN_0055FC78 (case-sensitive names, unknown
      fields skipped by line or block, missing fields keep constructor defaults), docs/formats/tune.md

## 4. Engine — platform layer (`E`)

- [x] E-01 Rust workspace (`mc3-assets`, `mc3-render`, `mc3`)
- [x] E-02 Window, event loop (winit), multi-API GPU device (wgpu: Vulkan, DX12, GL verified; Metal untested)
- [x] E-03 Offscreen render-to-PNG (`--shot`) for automated visual checks
- [x] E-04 Fixed-timestep simulation loop (30/60 Hz sim, decoupled render, interpolation): 60 Hz physics
      accumulator; rendering blends the chassis pose (lerp/slerp) and the chase camera between the last two steps
      by accumulator / step
- [x] E-05 Asset streaming / background loading (threads), loading screens
      (findings: the game's loading screens are Flash packs `flash/loading_generic_<city letter>.pck` etc. chosen by
      FUN_001AB138; the `.ipu` city stills are unreferenced; 2026-12-06: the engine loads the game on a worker thread
      behind the city's loading movie (`Loading`: `loading_generic_<letter>` from the city table 0x66A458,
      `showMenus` / `system` / `lang` set as FUN_001AB138 / FUN_00320AE8 do, then the transition handshake
      FUN_001AC1E8 / FUN_001AAB40); the arcade (2026-12-07) and career (2026-12-08) screens, U-08.
      Closed 2026-12-13 (loading.md, sections 3 and 4):
      - Streaming: not emulated (decided 2026-12-13). The texture-level streamer is PS2 memory management; the port
        loads every level up front and GU-111's thumbnail rule is ported (W-02). P-07 is the user's decision.
      - The garage's screen `loadscreen_garage_<letter>`, mode 0, `NameOfGarage` by city (FUN_001AB138 case 1).
      - The load-screen clip on every offline race editor, garage and race load (types 0..2; never 3 / 4 / 5), at the
        traced base volume (the Music group's level × the Music option, FUN_00208678), faded over 1.0 s once loaded
        (FUN_001AADD8; the destructor's 0.5 s fade replaces only an unstepped one) and stopped; the screen ends when
        the fade is done and the movie's transition out has ended (FUN_001AAC20).
      - The movie's fixed 1/30 s per loading-thread pass, one pass per DAT_0061C31C vblanks at the PAL disc's 50 Hz
        (FUN_005295E8, FUN_001A7000: 2, the garage 1 once loaded).
      - The game's partial reload: a load in the same world keeps the city (game state 0; FUN_001A6050 / FUN_001A6798
        / FUN_001A6470), its scene and uploaded model (`Game::take_city`); Restart, Next Race, the replay, career
        and arcade races and the garage all load through `App::begin_loading`.
      - The replay's reload is a race load (type 2, FUN_001A5918 → FUN_001A6798).
      - Tips live in each movie's own script and play as the movie plays them.
      - Port-only: the free-roam variant hotkeys load on a worker thread (`App::start_switch`).
      - The front end's own loads (types 3 / 5, `transition.pck`) wait on U-03, whose front end loads nothing yet.
      - Interims: GU-123.)
- [x] E-06 Virtual file system over exported assets; configurable game-data path (`data.rs`: `--data`, `MC3_DATA` or
      the nearest `out/engine`; scene/car/collision by short name; tune folder beside it. Plain folders, no
      package format yet: P-07)
- [x] E-07 Settings file (resolution, window mode, graphics, audio, controls) with in-game options (partial:
      `settings.json` in the user config folder (settings.rs): resolution, windowed/borderless, v-sync, backend,
      master/music/effects volume, mute, MSAA / render scale / FXAA, manual gearbox, pad scheme (a / b / c), steering
      sensitivity, and `key_bindings` (action → winit key names, replacing that action's keys from
      `pc_controls_keyboard_only.map`; unknown actions or keys are logged); written with defaults on first run.
      In-game: the game's own option screens (S-04) and the port's PC Options screen (2026-12-08, U-09: resolution,
      window mode, v-sync, MSAA, FXAA, render scale, PS2 look, draw / car detail distance, HUD aspect, mouse steering,
      manual gearbox; applied at each step since 2026-12-22, saved on back). The backend, the user volume sliders and the
      keyboard bindings stay file-only (the game's Audio Options set its own volumes))
- [x] E-08 Logging, crash reports, panic handling (env_logger with `RUST_LOG`; panic hook logs and writes
      `mc3-crash.txt` with a backtrace beside the executable)
- [x] E-09 Debug overlay/console (fps, stats, toggles, teleport, time/weather switch) (partial: F3 overlay with fps,
      car state and audio in the game font (`--overlay` for shots); city/time/weather keys 1-4/T/Y exist; teleports: F5 cycles the car through the city's `.reset` points, F6 drops it
      below the fly camera (`Car::teleport`: ray from y + 1 to y − 3 as the spawn placement, else from 300 m;
      ground-aligned, at rest); `--reset-point N` starts at reset point N (headless check). San Diego's OceanBeach
      (y 18.8; collision below it at −3.7) and Hills (y 22; no collision under it) points drop the car, but the game
      never uses points after 0: every reader of the array (world +0x784) is the loader FUN_003D59E0, the free at
      0x3D2C74, the start placement FUN_003DC558 (point 0, "Garage") or race setup rewriting point 0 (0x3D43D4,
      0x3D55F0, 0x3DFBAC), so points 1+ are unused data that only the engine's debug teleports visit. Console: backquote opens a command
      line in the overlay font (console.rs): `city <name> [time] [weather]`, `time`, `weather`, `tp x y z [heading]`,
      `reset n`, `music next|toggle`, `overlay`, `help`; keys go to the line while it is open)
- [ ] E-10 Linux build and test; macOS optional (deferred, 2026-12-13: the user's call — Windows is the MVP and
      cross-platform comes later, so this waits until they pick it up again; partial, 2026-12-02: from Windows, `cargo check --release --target
      x86_64-unknown-linux-gnu -p mc3-assets -p mc3-render` passes; `mc3` / `mc3-audio` stop in `alsa-sys`'s build
      script (cpal's ALSA backend needs the ALSA development package / a Linux sysroot), so the full build and the
      tests need a Linux machine (`libasound2-dev` / `alsa-lib-devel`, plus Vulkan for wgpu). The code has no
      Windows-only paths: settings use `$XDG_CONFIG_HOME` / `~/.config`, game paths split on `\` and `/`; with that build, `tools/release.py`
      gets a `linux-x64` target (D-03): `-r linux-x64` for the tool and a `play.sh`)
- [x] E-11 Entity/scene model for game objects (ECS or equivalent) chosen and documented (`docs/engine/runtime-model.md`:
      owned per-kind subsystems under `Game`, handles into Rapier and renderer models, fixed frame order; no ECS, as the
      game itself uses typed managers and update lists)
- [x] E-12 Scripting/data-driven layer for tune files (generic `AgeText` loader in Rust or pre-exported JSON):
      Rust loader `mc3_assets::tune::Tune` reads the game's "type: a" files with the reader's rules (tune.md:
      case-sensitive keys, nested blocks flattened, unknown keys ignored, defaults from the caller); used by the
      chase camera, environment / colour filter, HUD, control map, sound and car-sim tunes (block files such as `.train`,
      `.reset`, `.ait` have their own token readers). "type: b" (binary) has no
      shipped files

## 5. Engine — rendering (`R`)

- [x] R-01 Scene rendering from glTF: instancing, per-material bind groups, depth, no culling (PS2 parity)
- [x] R-02 City window layer (second UV set, additive through base alpha) — exact
- [x] R-03 City road detail layer (tiled alpha grain) — exact
- [x] R-04 Fly camera
- [x] R-05 Render whole cities (all geometry from F-32), all four cities: Atlanta, Detroit, San Diego and Tokyo
      export and render (Tokyo uses packer tags +0x488, handled by `CityTags.Delta`); water planes now textured through the named shader's +0x10 texture slot (their reflection and animation are R-09); untextured city materials: Atlanta / Detroit / San Diego 0, Tokyo 5. The Tokyo 5 are named bindings `none` (e.g. material 257): FUN_002B66F0 maps the name `none` to DAT_0070E5FC, which FUN_002B5CF0 sets from the texture library lookup of `none` (FUN_002B9B88 → FUN_002B7038 loads it by name); no `none` texture exists in ASSETS.DAT or TEXTURE.DAT; the load (FUN_002B7038) then builds an 8 × 8 PSMT4 image with an all-white palette (alpha 0x80), so `none` is opaque white (traced 2026-12-07, GU-12): `CityMaterials.NoneTexture`, and every Tokyo variant now exports 0 untextured materials
- [x] R-06 Frustum culling, LOD selection, PVS/occlusion (F-37), draw-call batching (closed 2026-12-13; interims
      GU-124). **City PVS** (city.md "Visibility"): FUN_0025A550 per view (`mc3::cityvis`, `mc3_assets::pvs`): the
      camera's 40 m cell's run lists (delta cells merged with their x − 1 neighbour: the symmetric difference), each
      instance / placement kept when its sphere is inside the six frustum planes (FUN_0039C830) and not occluded; with
      no list the fallback disc of cells (radius 800 from the pack, 1100 after a PVS frame; left / right / near cell
      test, ≤ 399 instances / 3,000 placements) and its frame-time radius rule; outside the city bounds the lists are
      kept; the session start's reset FUN_0025A460 (height gate off, 650 / 1100 or 500 / 900 split) is applied. The
      exporter tags each city part with its PVS object (`extras.mc3.pvs`); the renderer draws a model's instances
      through a per-view mask (`Renderer::set_view_mask`). **Props**: the city model draws a library prop's parts only
      when the view's collection (FUN_0038C520 / FUN_0038CB68, already ported for the glows) keeps it with a mesh fade
      above 0 (d < 0.75 D; glow.md). **Occluders**: the static geoms as before; the `.occlude` primitives are offered
      by nobody (never used); the car's own occluder (FUN_002F6028, camera within 5.5 m) is GU-124. **LOD**: the city
      has none (the five mesh slots are passes; textures switch to thumbnails, GU-111); props have one mesh (+0xB4);
      the cars' LOD (F-16, level 3 = not drawn off screen), traffic's draw distance and fade (GU-113 / GU-114) and the
      peds' LOD (FUN_004608C8) were ported with their systems. **Batching** (port-side, not parity): instances of one
      mesh in one pass are one instanced draw, split into runs of drawn instances; each batch keeps its world box and
      is skipped outside the frustum. Goldens: `tokyo_dusk_rainy_fly` re-stored (its camera's cell has no list, so the
      800 m fallback disc drops the far skyline); the rest within tolerance. 4K bench (350Z, 200 frames): Atlanta
      midnight 581 of 9,468 batches, frame 2.48 ms; Tokyo midnight 1,179 of 13,155, 2.39 ms
- [x] R-07 Texture mipmaps and anisotropic filtering (mip chain generated on upload, 2x2 box filter; trilinear,
      16x anisotropic sampler)
- [x] R-08 Alpha cutout and alpha-blended materials (foliage, fences, glass, decals) with correct sorting (from GU-106:
      the cars' skid trails, owner +0x3C, one per wheel in the manager DAT_006193E8, FUN_004528A0 / FUN_004528E0 per
      frame and FUN_004528C8 on reset, not ported); the trains'
      `train_inside` / `train_people` (alpharef 5, failalpha depthonly), `train_ads` and `train_shadow` meshes (GU-22)
      (**city exact**: per-pass GS state from the city renderers (opaque, additive, decal, blend with
      AFAIL RGB) applied per mesh slot in the game's pass order. Then: the car / prop / fx shader states and the city class-2
      templates' own states (from F-34: `hdr_object` alphablend 1 / alpharef 45 GREATER / colorwrite rgba,
      `doublesided` cull none / colorwrite rgb / alpharef 45 GREATER), blend-pass AREF `DAT_00615B3C` traced). Class-2
      scope (export warning "class-2 template materials by slot"): every city has hundreds to thousands of parts, e.g.
      Tokyo t5 `hdr_object` 4,518 in the additive slot, 506 opaque; t6 `doublesided` 922 opaque, 753 blend. FUN_002B3B30
      saves and restores exactly the template's state mask (template +8), so a template's states replace the slot's:
      t5 / t6 / t7 make every slot blend normally with alpha test GREATER 22 / 128 (alpharef 45); t5 sets alphablend 1
      and colorwrite rgba, t6 colorwrite rgb and cull none. Ported (city.md "Class-2 templates"): the slot states
      traced in FUN_00256268 and the per-slot passes Template{Opaque, Additive, Decal, DecalBlend, Blend, Cutout};
      e.g. Atlanta's overpass railings now cut out and Tokyo's signs no longer add.
      `.type` models (traffic, trains, fx): a material whose template's single PS2 pass is `alphafunc always` with a
      ps2blend that reduces to Cs (`TemplateStates`, operand fallback as FUN_002AFFE0; `ambient_body` (Cd − Cs)·As + Cs
      with vertex alpha ≤ 1/128) draws in Pass::Opaque, split from the mesh's other materials. **Renderer states
      traced (2026-12-13, models.md "Material render states")**: the state ids / keyword values of the template parser
      FUN_002B0AC0, the defaults table 0x615D10 and who restores it (the scene loop before slots 0, 2..6, 8; the car
      draw per car), the material draws saving and restoring exactly their template's mask (FUN_002B3B30 /
      FUN_002B2158 / FUN_002B2418), the traffic renderer (pack root +0x120: slot 5, mask 0x34, begin FUN_00222860;
      cars drawn in pass 0x20 over ATST ALWAYS and raw ALPHA 0x01) and the trains (slot 6, the defaults). Ported: the
      exporter writes each single-pass template's state stream (`extras.mc3.states`, `TemplateStates.States`) and
      `mc3_assets::gs::RenderState` resolves it over the renderer's state into Pass::TypeBlend / TypeBlendNoZ /
      TypeBlendAlways / TypeBlendAlwaysNoZ / TypeCutout / TypeCutoutDepth (the trains' `train_inside` (AFAIL ZB_ONLY,
      cull back), `train_people`, `train_shadow`; the traffic's wheels, shadows and lamp lenses); the train body's
      diffuse test is AREF 2 (`alpharef 5`), not 5. Cars (models.md "Material render states"): each material's
      pack instance list (`CarDefinition.ReadShaderStates`) exported as `extras.mc3.states` and resolved over
      FUN_002FD4A8's per-car defaults (`RenderState::CARS`; carpaint's leftover states 1 / 3 / 9 change no resolved
      pass), new passes TypeSource (`aa_trim` / `aa_chrome`), TypeBlendGequal (`lit_textured`, AREF 16 with its
      FB_ONLY fail) and TypeOpaque; the renderer draws a step's passes as one group in each model's primitive order,
      so these materials, and the city's class-2 template materials, draw among their model's / slot's other meshes;
      city_window_cutout gets its own blend-slot and decal-slot passes (the decal slot's ABE 0: Cs); template 8 and the
      sky slot are exact as the slot. The traffic and trains draw in pass 0x20 (slots 5, 6) after the city's
      additive and decal slots. Skid trails traced and ported (particles.md "Tyre tracks", `tyre_tracks.rs`: the ring
      per wheel, the feed FUN_002C34B0, the update FUN_004528E0, the draw FUN_00453440 after the scene loop).
      The fx models' own draws: the markers (FUN_003CB6E8: defaults, fog off; flares blend every texel without
      depth, the arrow's passes add with depth: Pass::MarkerFlare / MarkerAdd / MarkerStripe), the reflector studs
      (FUN_001DBD08: defaults, unfogged: Pass::Unfogged), the world icons and pickups (already traced, GU-94 /
      GU-101); `ctf_flag` is not drawn by the port (no capture-the-flag mode yet). **Car draw sweeps traced and
      ported (models.md "Car draw sweeps")**: the body lodgroup's material draw FUN_002A98C8 draws a material only in
      the sweep of its shader's draw bucket (instance +4 bits 7..11; `drawbucket`); FUN_00304278 draws the wheels and
      the body sweeps 0..4 in pass 0x100, FUN_003033E8 the glass sweeps 5 / 6 (`car_window`, the decal switch) in
      pass 0x400, all with cull back. Exported as `extras.mc3.sweep`; the engine draws the cars after the city's
      blend slot, by sweep, glass last, with back-culled pipelines (`RenderState::CARS` cull 2, `pass_and_cull`); the
      strip winding follows the batch's vertex parity as the mesh programs' cull does (`PckMesh.StripTriangles`), so
      the culled 350Z is whole and its rear window shows the cabin (garage-street goldens re-stored). The flagless
      props draw in pass 0x20 before the traffic, the props with `alpha` after the city's blend slot. Interims GU-125.)
- [x] R-09 All city shader types (F-34): water, reflectors, scrolling/animated textures, light shafts, specular:
      water, road reflectors, texture scroll, the light-shaft slot and the light cards (with their compiled tint,
      GU-31) per F-34; `city_specular` with R-10. `city_lightshaft` is a template no exported asset references;
      `city_texanimation` and the cards' turning came with GU-189
- [x] R-10 Daytime window reflections and `city_specular`: no city pack uses template 2 `city_window_daytime`
      (every window shader runs template 1 `city_window`, already ported), so the reflection is `city_specular` only
      (one named shader each in Atlanta, Detroit and San Diego; city.md "Specular"). Its texgen is reversed from VU
      program 14's reflect loop (vu1.md: 0.75 · (clip x, y / w + clip-space normal x, y) + 0.5) and ported: the
      exporter emits kind `specular` (SpecularMap from the second pass record, tint 127 / 255 and 100 / 128), and
      scene.wgsl draws base × 127 / 255 plus the reflection × As after the fog (pass 2 fogblend 0); V sign GU-37
- [x] R-11 Car paint (`carpaint`, 3-pass, metal flake, fresnel env-map), chrome, glass, decals, vinyls, carbon fibre (done 2026-12-13:
      every class's passes are traced and drawn; what remains is GU-126's / GU-12's documented interims and the rims
      (program 17's texgen, R-13) and the phase-4 wet-road composite (R-16). History: the vinyl
      images are decoded, `mc3_assets::vinyl` / vinyl.md: all 2,569 clean vinyls (RLE, FUN_003B2890) and 2,276 damaged
      variants from `decal.pck` + `decal.ppf`, the per-vinyl info (default colours), the colour lists
      (`calipercolors` for the vinyl colours), the palette recolour FUN_002CA068 (`vinyl::recolour`) and
      the custom-colour wheel FUN_00326D88 (`vinyl::color_wheel`). The vinyl is drawn on the body:
      car exports tag `carpaint` materials (`extras.mc3.kind`), and `mc3 --car … --vinyl N` binds the recoloured vinyl
      (default colours) as carpaint pass 2 (`__decal__`: model UVs, modulate2x with the lit colour, blended by its
      alpha; scene.wgsl kind 5). The car's `.carcfg` vinyl and colours apply by default (`vinyl::CarVinyl`;
      the stock configs all use the transparent vinyl 0, presets such as `--carcfg vp_350z_04_8` carry vinyls with
      custom wheel colours). The paint itself (pass 1 metal-flake
      map, pass 3 Fresnel env map; carpaint is still the GU-12 preview colour; the paint map's composition is now
      fully traced, customisation.md "Resolved": flat `m_paintColor1`, the centred ramp sprite at half alpha, then the
      additive city lights; `mc3_assets::paint` reads the 76 jobs, selects the car's from `PaintType` / `PaintPreset`
      (or custom wheel colours) and builds the map without the lights. The engine draws it: carpaint pass 1 samples
      the map at the program-13 texgen (0.2 · clip.xy, plus the clip-space normal's xy, slide 0.5; corrected 2026-12-22 from CarPaintEnvScale), modulate2x
      with the lit colour (scene.wgsl kind 5; the stock 350Z is `coppermetallic`; parameters: the class defaults, GU-40).
      The reflected city lights are drawn into the map each frame (FUN_002CDE70: the light-camera half-vector spot,
      sized and faded by the paint type's table values, the nearest 10 lights of the light grid; axes traced, GU-41;
      `Renderer::update_texture`). **The pass-3 Fresnel env map (2026-12-13):** the environment map `__envmap__` is traced
      (vu1.md "The environment map": rebuilt for each view in pass 8 from a 100° / 140° camera above the view's car
      looking back at the eye, turned half round: the intensity alpha, the sky hat's second mesh, the heading-scrolled
      `fx_static_envmap_*` backdrop) and ported (`mc3_render::envmap`, `Renderer::draw_env_map`; the exporter emits the
      second skyhat mesh as `CityPass.SkyReflect`, all city variants re-exported); carpaint pass 3 lays it over the
      paint at 0.2 · clip.xy + n_c.xy + 0.5 with As = its alpha × the per-vertex Fresnel term (scene.wgsl kind 5). The
      carpaint states are ported: the class's list `01 01 03 00 09 07` over the sweep's (`gs::CARPAINT_STATES`:
      normal blend, NOTEQUAL 0, z write, culled → `Pass::TypeBlend`). Interims GU-126. Goldens re-stored for the
      paint's reflection: atlanta_drive_4s, detroit / sd / tokyo_garage_street. The phase-4 use of the same
      target (the wet-road reflection layer composited by the frame's alpha) is R-16's. **Chrome (2026-12-13):** the
      classes traced from the template factory (vu1.md "Program 6's batch entry": `chrome` mem 53.x 0.8, `aa_chrome`
      0.2, `exhaust_chrome` 0.8, their registry / own colours and ambient lifts) and `__specular__` (the map reduced to
      64 × 64 in pass 0x100, FUN_003B53A8); `CarDefinition.ChromeSetup` exports the texgen and colour per instance
      setup (test `Chrome_slots_carry_their_texgen`, every car re-exported) and the engine samples the map or its copy
      there (flags bits 10 / 11). `more_chrome_wheel_hi_lod` (rims, program 17) is GU-126. **Glass (2026-12-13):**
      program 10's passes traced (vu1.md "`specular2_dc`"): `car_window` draws pass 1 (`none` × tint) and pass 2, the
      environment map at 1 · (`WinFresnelEnvScale` · clip.xy + n_c.xy) + 0.5 × 127 / 128 with As = texel alpha ×
      ⌊255 · F⌋ / 128 (mem 53 = (EnvScale, Min / 2, Max / 2, Scale)), normal blend; its pass 3 is never kicked. The
      export tags the window key (`extras.mc3.fresnel`, test `Window_keys_carry_the_fresnel_pass`, every car
      re-exported) and scene.wgsl (flags bit 12) folds both passes into one fragment (`envmap::window_alpha`,
      `envmap::fold_normal`); golden sd_garage_street re-stored for the rear window's reflection. **Masked chrome (2026-12-13):** pass 2's `texture %1` is `__envmap__` in every instance's
      second pass layer (the pack's own data; FUN_002B0338's lookup is not needed); pass 1 writes texture %0's alpha
      only, pass 2 lays the map × the lifted rig × the chrome colour over the frame by it (ALPHA 0x54). Exported as
      `extras.mc3.masked` (test `Masked_chrome_keys_carry_the_envmap_pass`; `CarDefinition.ChromeSetup` now reads a
      table entry's instance as `ReadShaderBindings` finds it, which changed no other material), drawn by scene.wgsl
      flags bit 14 (`envmap::masked_pass`). Left to their items: rims (program 17's texgen, R-13) and the phase-4
      wet-road composite (R-16). Decals (`car_decal` / `__logo__` done, GU-12). **Carbon fibre (2026-12-13):** program 12
      traced (vu1.md "`carbon_fiber_dc`"): the texture at (UV · mem 52.x − mem 52.y) lit × 255 / 128 writing Cs and its
      alpha (ALPHA 0x0A), `__specular__` at 0.5 · (0.2 · clip.xy + n_c.xy) + 0.5 × (90, 90, 50) / 128 added by that frame
      alpha (ALPHA 0x58), `__envmap__` at 0.5 · (0.8 · clip.xy + n_c.xy) + 0.5 × 127 / 128 by As = texel alpha ×
      ⌊128 · clamp(n_c.w + 1, 0.1, 0.8)⌋ / 128 (ALPHA 0x44); the export tags carbon keys with mem 52 (1 or 20 in the packs,
      `extras.mc3.carbon`, test `Carbon_keys_carry_the_uv_scale`, every car re-exported), scene.wgsl flags bit 13
      (`envmap::carbon_passes`, `carbon_alpha`). The carpaint doc's mem 40 bit 0 reading was inverted and is corrected
      (pass 2 needs it set).)
- [x] R-12 Car lights: headlights (cones, flares), tail/brake/reverse lights, cop light bars, neon underglow
      (closed 2026-12-07: no car or traffic lamp has a cone. The glow record's cone bit (+0xA7 & 8, drawn by pass 4
      with `fx_glowcone`) is set only by FUN_00252300 from a prop light's `draw_cone` (+0x82), the prop light glows
      (now under R-15); every car / traffic emitter writes 3, 7, 0x22, 0x23, 0x27 or the queue flag | 7.)
      (the neon underglow is ported (`neon.rs`: `neoncolors` / custom colour, pulse, the four strips and the
      centre quad; placement GU-50); the light flares FUN_00310BE8 (four groups of `glow_*` bones, colours, fades, sizes; glow.md "Car light
      flares") and the neon underglow FUN_002FFD08 (shadows.md) are traced; the lamp glows FUN_0030FE30 are traced
      and ported for the player's car and the opponents (glow.md "The lamp glows": headlights with the xenon colour,
      HEADLIGHTS high beams, fog, tail / brake / third brake, reverse and side lights; 2026-12-06), with the cop
      lights (beacons by bone-name colour, flashing high-beam halves and flashers; HEADLIGHTS toggles them on a cop
      car; the AI cops switch them on in pursuit states 6 / 7 through FUN_00412310, ported 2026-12-06 with GU-63). The traffic cars' lamps are ported (traffic.md "Lamps": headlight tints,
      tail / brake, lane-change indicators, beacons; the `va_` models' bone tags exported). The opponents' part kits
      come from the `.carcfg` they load (corrected 2026-12-07; 0 with the default carcfg, FUN_004AD6B8 / FUN_004AD688; GU-54). The traffic lamps' occluder gate is ported (occlusion.md). The hazards are ported for
      the races' wrecked controlled ambients and parked ones drop their tail lights (2026-12-07, GU-72). Open: the
      traffic lamps' headlight cones (none: FUN_00255640 writes flags 7, FUN_00255868 / FUN_00255A38 3, the
      beacons 3, the indicators FUN_002560A8 the queue flag | 7);
      the reverse level follows the transmission's reverse gear (the vehicle's transmission +0x14 → gear +0x14 = 0,
      settled 2026-12-07 from the HUD gear digit and FUN_002ECA08, which read the same field); the car skeleton is decoded, F-15)
- [x] R-13 Dynamic lighting: vertex lighting for cars/peds, light-texgen, point lights at night (partial: the `lighting
      dir` upload is traced and the player car's carpaint is lit by its rig, GU-42; program 15 `cpv_distort_vtx_dc`, the
      `lit_textured` / chrome / trim program, is two-bone skinned with the same rig lighting and no vertex colour (its
      +128 stream is skin weights), vu1.md; car materials used only by templates of any named program 6–17 except carpaint (all colour with the rig × mem 42, vu1.md) (the template's first
      `ps2microcode` in its PS2 section) are exported as `extras.mc3.kind = "rig"` (`Model.RigLit`) and lit by the rig
      in the engine: colour = texture × rig × the first pass's mem 42 scale (basecolor / 128 for `texcombine modulate2x`,
      / 255 otherwise, decal included), alpha = texture × ((basecolor a + 1) >> 1) / 128 (`extras.mc3.litScale`); every player car re-exported; the template names now parse without stray prefix bytes (CarDefinition); still open:
      the car parts' skinning (program 15's bone quads; settled as far as it can be statically 2026-12-13: every car-part
      position unpack (all templates in vp_350z_04 / vp_belair_57 / vp_gallardo_04) is `UNPACK` 0x69 V3-16 to +86
      with STMOD 0, CL/WL 1/1 and no mask bit, so +86.w is the VIF's W fill; PCSX2 (the hardware reference) unpacks V3
      with the V4 logic, so W is the stream's next element: the next vertex's X (sign-extended), the last vertex's the
      bytes after the data, zeroed by its alignment rule when the data ends on a source quadword boundary. The +128
      stream is the row register for every vertex (STROW (0x7F, 0x7F, 0x7F, 0 or 1), mask 0x55555555, WL = n): w0 =
      127 / 128 on the first bone and the second bone 127 (VU 895..898). So the first bone is VU (768 + that X) mod 1024,
      a data-dependent address; what lies there is runtime VU1 memory, a PCSX2 read at a car-part draw, which needs
      pad input to reach (no save states; PINE has no pad input). Blocked on that; parts stay rigid as exported)). Done 2026-12-13: the trains' reflection pass (`train.shadert` pass 2: the
      class draw FUN_003B6558 binds the environment map and uploads mem 53 = (0.4, 0.5, 1, 1.5); `fs_train`,
      `lighting::train_reflection_alpha`; GU-127). Done 2026-12-13: the rims' `tex_overlay_chrome_wheel_hi_lod` (a later pass keeps the earlier passes'
      render states but starts with microcode 0, passthru / texsrc 0 and `modulate`, FUN_002B1F40 / FUN_002B1AF0; so
      pass 2 is program 1's unlit branch: the texture × the inherited rim colour × 128 / 255 over the chrome,
      `extras.mc3.rimOverlay`), `default_shiny_rim(_no_alpha)` (FUN_003BB378, mem 53 = (0.8, 0.2, 0.8, 1); program 11's
      lit branch then its texgen, program 7's: `extras.mc3.shiny`) and `sprocket` (vtable 0x62ED38, FUN_003BA780:
      masked chrome lit by program 6, `extras.mc3.maskedLit`) (vu1.md "Inherited pass state"; GU-127 interims; all 94
      car glbs re-exported); mem 42 keeps the stored basecolor under the neutral instance colour (FUN_002AD1D8
      0x2AD974; the trains' pass 1 is 22 · 128 / 255, not 21, pass 3 128, `set_rim_insert` and the cutscene scales
      unscaled by 255 / 256). Done 2026-12-13: the trains are lit per car (FUN_00213DD0's own
      FUN_00258750(1.0, …, 3) rig as an instance rig index, `Renderer::set_object_rigs` / `set_instances_rigged`;
      passes 3 and 1 on program 1's lit branch with its traced byte steps: I = 0x3B807FED, so a white vertex gives
      alpha 63 / colour 127, `fs_train`, `lighting::train_body`, vu1.md "The trains"); the `cpv` materials take the
      +128 alpha byte (`_DENT`.w); program 7's texgen colour is (1, 1, 1, F) × mem 42 with no rig (vu1.md "Program 7's
      texgen", `lighting::texgen7_colour`), so `masked_chrome`'s pass 2 no longer multiplies by the lifted rig (scene.wgsl
      flags bit 16; the rims' program-17 pass keeps it). Done 2026-12-13: the riders' and cutscene actors' rigs: the
      bike rider's is the car's uploaded rig with slot 1 × 0.75 and the ambient × 5 clamped (FUN_002FD818 at
      0x2FEF48, `lightrig::rider_rig`; no bike rider is drawn yet), a `cast.ian` actor's is the pedestrians'
      FUN_0045FC40 (it is a pedestrian instance), baked into its skinned colour × each template's first-pass mem 42
      (`cutscene::first_pass_lit_scale`; vu1.md "Program 1"; GU-127). Done 2026-12-13: the rims' `more_chrome_wheel`
      over `__specular__` (its second layer, `extras.mc3.maskedMap`) and `davin_speed_reflector_insert` (program 1
      lit, `basecolor` from the carcfg's `RimInsertColor` via FUN_002C6678 / FUN_002F7D90, `vinyl::rim_insert_color`,
      `extras.mc3.rimInsert`; GU-127). Done 2026-12-13: the point-light paths (program 1 0x524,
      6 0x4AF, 17 0x35A) are never selected (no `lighting point` in any `.shadert`; state 1 is only ever set to
      min(·, DAT_00615D04 = 1)) and `headlights_on` has no runtime writer, so night lighting is the rig's alone
      (vu1.md "The point-light branch is never selected"); the skylight (FUN_002583C8) only runs with car +0x280,
      which is never set, and every `parFileIO` has `m_useSkylight 0` (city.md "Skylight"); the body `ChromeColor`
      slots' names stay unresolved (no lookup stores to +0x84..+0x8A, GU-126). Done 2026-12-13: program 17 (`light_texgen_dc`) is traced and the rims' chrome is drawn
      with it, coloured by the carcfg's `RimChromecolor` as the car update FUN_002FC880 writes it (vu1.md
      "`light_texgen_dc`"; GU-127 interims; all 94 car glbs re-exported). Done 2026-12-13: the base renderer is VU program 1
      (FUN_002A4DE0(0, 0) for the car, train and pedestrian draws); its `lighting dir` branch (0x25C) colours min(rig, 1)
      × the vertex colour / 255 × mem 42 and is drawn for the rims' `wheel_inner` / `wheel_floating_poly` /
      `single_pass_wheel` (`builtin:dir`, `extras.mc3.cpv`, flags bit 15, `mc3_render::lighting`); `texcombine` is only
      state 0x2D (the mem 42 scale; TEX0 is always MODULATE), so `decal` passes are lit as `modulate` (vu1.md "Program 1";
      GU-127 interims; all 94 car glbs re-exported); the pedestrians are lit by their own rig (FUN_0045FC40:
      FUN_00258750(0.399, …, 3 − LOD), ambient × 0.999) through program 1's skinned entry (MSCAL 8: min(rig, 1) ×
      mem 42, the normal by the first bone), baked into their skinned vertex colour (`lightrig::ped_rig`,
      `Skin::skin_lit`; GU-127))
- [x] R-14 Sky dome, fog (per time/weather), time-of-day colour grading (F-40/41) (sky hat meshes drawn
      around the camera; distance fog and clear colour from `<variant>.parfileio` / `skyhat_<variant>.parfileio`.
      Fog is traced (GU-08: linear, capped at fog_clamp). Hue / Saturation / Value are not a screen filter: they
      recolour the city's 256-entry colour table at load (FUN_00257720, city.md "Colour table"), which pre-lights
      city and prop vertices (VU programs 0 / 14: colour = table[+2 W] × mem 42 = 128); now exported per variant
      (`CityColourTable`, vertex COLOR_0). Sky: the layer speeds `layer0..7` and `offset` are 0 in all 90 skyhat
      files and every pack's angles are 0, so the dome is static (city.md "Sky hat"), as drawn. The per-variant
      mcColorFilter is drawn (F-40); the `.gma` ramps are never read by the PS2 executable (no `gma` string).
      Moved: the ambient / directional / skylight parameters to R-13; `Brightness` (+0x134) is read by the
      present copy (corrected 2026-12-22, glow.md "Display output"; FUN_00255068's +0x174 read, from the car-light code at 0x3107AC, is on a glow object; R-15))
- [x] R-15 Glow/bloom, light flares, starfield (`.mcglow`, `.mcfbglowparams`, `.mcstarfield`) (2026-12-13: the
      frame-buffer glow is ported (`mc3_render::fbglow`, fbglow.wgsl, glow.md "Pass chain"): `hdrparam0` only
      (FUN_001C9120), 128 × 128 work buffers (+0xD8 = 0x80), drawn for one view only (0x511C18 tests the player count)
      after the colour filter and before the particle fog, glow lists, sparks and pickups; the frame alpha it reads
      is written per the traced sources (clear 0, `city_window`'s base alpha, `city_road`'s grain, decal 0, AFAIL
      RGB); interims GU-128 (the cars', trains', particles' and colour-masked passes' alpha, off-PS2 resolutions).
      All 8 goldens re-stored for it (every golden is one view; the bloom, and the frame alpha it reads).
      Phase 4's alpha sprite (FUN_00561F18: alpha only, destination alpha test 0xC000) puts the mirrored reflection
      sky's alpha over every frame alpha ≥ 0x80, which removed the walls' blowout; goldens re-stored again for it.
      Starfield: never drawn (F-25, glow.md "Starfield"). The sun (FUN_0024FFB0 at 0x511D48, one view only; glow.md
      "Sun") is ported (`mc3_render::sun`, sun.wgsl): position from `m_sunElevation` / `m_sunRot` at the far plane − 20,
      the occlusion quads into the frame alpha, FUN_0024DEC8's copy and `m_numDownSamples` halvings in mcGlow +0xA4,
      the halo (`m_sunSize1` · f, Cs·Ad + Cd) and the billboard (`m_sunSize2`, additive, depth-tested), drawn after the
      sparks and before the pickups; its road reflection joins the car lights' list (hidden until R-16). Interims in
      GU-128 (the inherited alpha test, the sky's depth, the far plane). Goldens: only tokyo_dusk_rainy_fly changed
      (its halo over the street, within tolerance), re-stored.
      Older leads: the class-2
      `hdr_object` materials write framebuffer alpha (colorwrite rgba) and now draw normal-blended with alpha test
      GREATER 22 (R-08), so low-alpha light quads (e.g. Tokyo's canopy lights) are discarded in the base pass and
      feed the frame-buffer glow through their alpha; lead: FUN_00255068,
      called from the car-light code at 0x3107AC / 0x31089C / 0x31098C, lerps glow-object fields +0x170 / +0x174 /
      +0x180 / +0x184 and draws through FUN_002541B0 / FUN_00251AA8; the checkpoint markers' "smoke" is the same glow draw,
      through FUN_00255458, race.md "Marker draw"; the glow record, queue (FUN_00251AA8), the frame's glowCondition
      blend and passes 1 / 2 / 5 are ported for the markers in `glow.rs`, 2026-12-06; mcGlow +0x2B4 = tan(fov/2), set
      each frame by FUN_00255C08 from the camera's +0x19C degrees; the car lights' road reflections (FUN_00255CD8 →
      FUN_00253F48, program 4) are ported for the fog / brake / side groups with the carcfg kits (`glow::CarLights`,
      2026-12-06) but sit below the road and stay hidden until the reflective road pass is ported; headlights wait on
      the lights colour +0xC0)
      (2026-12-07: the prop light glows are ported, `mc3::propglow`, glow.md "Prop light glows": the prop
      collection's fade and culling, FUN_00259FA0 / FUN_00252300 per light with flashing, and passes 3 (`fx_glowstar`)
      and 4 (`fx_glowcone`); GU-77 closed; their road reflections (FUN_0025A1A8) wait with the car lights' on R-16)
- [x] R-16 Rain, wet roads, snow, particle fog; motion blur / sense-of-speed effect (`.mcsenseofspeed`)
      (**2026-12-13: the wet-road reflection is ported** (glow.md "Phase 4"): phase 4's target is drawn with the view
      camera reset to the 256 × 256 viewport (FUN_002B9DF8 → FUN_00530F30: aspect DAT_0061C318 · 1, so clip x × 512 /
      448, `fbglow::phase4_camera`), its own cleared depth, the mirrored sky, the city's additive slot and the road
      reflection list (the car lights' and the sun's, `Renderer::set_reflection`), and FUN_00561F18's colour sprite adds
      it to the frame weighted by the frame alpha (ALPHA 0x58, AFAIL RGB only: `fbglow::phase4_color`, fs_glow_phase4);
      with more than one local player phase 4 (and so the additive slot and the list) is not drawn. All 8 goldens
      re-stored for it: the additive slot's lamps, shafts and Tokyo's `hdr_object` signs now reach the frame only
      through the sprite (× the frame alpha, at 256 × 256), and surfaces with frame alpha 0x80 (walls, panes) take the
      mirrored reflection dome in full below the horizon, which brightens the dawn / dusk facades strongly (Tokyo dusk
      rainy saturated until the sky fix below): what the traced chain gives (wall As = texel 0x80 × vertex 0x80);
      worth a PCSX2 capture when one is possible. Checked 2026-12-13 for a scale on the added colour: sprite 1's
      RGBAQ is the constant 0x80FFFFFF on the stack (0x562140..0x562150, FUN_002AE670's tenth argument), which it
      halves to 0x80808080 (DAT_70000114 ≠ 2): neutral under modulate; `m_roadShiniess` (city manager +0x148) is
      read only by FUN_00255CD8 (0x255E50, 0x25601C: the car lights' reflection records), not by the sprite, the
      target's clear (env +0x28E0, 0) or the sky's colour (FUN_00561A50 passes (1, 1, 1, 1): 0x98 = 0x80FFFFFF, base
      0x80 = 0x80FFFFFF, fog state 0x88 = 0). The one scale found is in the sky draw itself: **FUN_0025C1E8 sets the
      base colour 0x80 to v·0x010101 | 0x80000000, v = (int)((flash · 0.5 + 0.5) · 255) when the weather (session
      +0x8; "clear", "cloudy", "rainy" at 0x619B58) is 2**, so a rainy sky hat (main view, phase 4's mirrored sky and
      the car environment map) is drawn at 127 / 255 in RGB (the flash is always 0, GU-08). Ported
      (`mc3_render::sky_base_scale`, `Frame::sky_base`, vs_sky); only tokyo_dusk_rainy_fly changed (re-stored: its
      sky shows its clouds and the walls take the darker mirrored sky instead of saturating). In clear and cloudy
      variants every link is neutral, so Atlanta dawn's white lower storeys stay as the traced result pending a PCSX2
      capture. Particle fog: already ported under F-35 / GU-27 (`mc3::particlefog`); since 2026-12-13 it is
      drawn only with one local player, as the view draw calls FUN_001D38B0 (0x511C30) behind the +0x50 = 1 test.
      **Rain splashes ported 2026-12-13** (`mc3::rain`, weather.md "Rain", interims GU-129): the rain object draws only
      its 255 splash records (the falling drops' fields `m_emitRate` .. and the shared statics are written and never
      read; the suppression spheres FUN_00564D18 only set +0x1470, which nothing reads; the four corner probes only
      feed FUN_00566070, whose results are dropped). The update FUN_00564F30 (from FUN_00512600) places the centre,
      the cover test, the wind and FUN_00566240's emission; the draw is sprite program 4's MSCAL 2 quad (vu1.md),
      normal blend, `fx_splash`, after the glow lists and before the sparks. **Falling rain and snow ported
      2026-12-13** (`mc3::snow`, weather.md "Snow"): the "snow" object (view +0x88) is the game's falling
      precipitation in every city. FUN_00511258 builds it with the rain object whenever the weather is `rainy`, then
      clears the rain's splashes-on +0x1480 in Detroit (session city 2) and the snow's sprite byte +0 everywhere else;
      the files agree (Detroit: 500 `snowflake` sprites per cube, Stride 4; the other cities share one file: 20
      `mcsheetrain` streaks, Stride 3, `SkewScaler` 0.139). `On=` (+0x148) is read by nothing. Traced and ported: the
      update FUN_005688E0 (gusts FUN_00568A18, particle step FUN_00568118, spawn FUN_00567DC8), the draw's grid
      (first-draw recentre FUN_005695A8 with 500 pre-warm steps of 0.1 s, the row / column rotations FUN_00569690 /
      0x7A0 / 0x898 / 0x9A8, birth / death from the rain centre), the per-cube sphere test and both paths (quads with the
      top corners skewed by −v · `SkewScaler`; program-21 sprites of half-size `Size` (0.25 · `Size` before 2026-12-21, vu1.md) with RGB halved); drawn
      right after the splashes, not while the rain object is under cover. Goldens: only tokyo_dusk_rainy_fly changed
      (its streaks; fly mode has no cover probes), re-stored. **Rain loop sound ported 2026-12-13**
      (`Rain::loop_level`, `GameAudio::rain_loop`): +0x1428 eased by the frame time to 1 in the open and 0 under cover,
      volume +0x1428 · 0.15 + 0.1, group 7 `Ambient Effects` (manager +0x2C); BANKS.DAT has no `rain.bnk`, so the loop
      is silent in the shipped game and in the engine alike. **Sense of speed / motion blur** (traced 2026-12-13): `g_motionBlurFadeStart` / `End` (0x614840 /
      0x614844) are read only by FUN_001DF1A0(clut, shift), which fills a 256-entry CLUT (FUN_0052FC50, uploaded by
      FUN_0052FF80): entry j takes v = (j << shift) & 0xFF where (−2 · shift) & 0xFF & j is 0, else 255, and stores
      clamp((v / 255 − start) / (end − start), 0, 1) · 255 in all four bytes. **Wrong, corrected 2026-12-22 (it is
      the live present copy with the city's brightness, glow.md "Display output"):** the per-view blur of FUN_001DD580 is
      dead: it is the frame's post hook (FUN_00528B78, set in the state enters at 0x1A5894 / 0x1A5A04 / 0x1A6734
      while DAT_00614440 is set), but FUN_001DCD90 returns at once for every view because FUN_001DC9A8 sets
      DAT_00614758 and zeroes the per-view camera table DAT_00614750, whose setter FUN_001DCCE0 has no caller; its
      jittered copy also needs a bit of DAT_00614759, which is only ever cleared (0x1DCB50). The live effect is
      **FUN_001DC108** (from 0x5B97E0; the `mcSenseOfSpeed` object, fields FUN_001DC8A0): one local player, not in
      the garage; the target car's speed +0xB0 · 2.237 (mph) against +0x38 / +0x3C as a clamped weight, raised to the
      Agro / Zone blends (+0x64 eased by 1 / +0x5C or 1 / +0x60 per second; `m_agroColor` / `m_zoneColor` mixed from
      0.55 into the glow object's +0x320 / +0x32C) and the slipstream weight (+0x184 +0x24: `m_sstBlurScale` ·
      shaped, `m_sstBlurAlpha`); it sets the glow object's (DAT_0061462C) +0x344 / +0x348 and +0xD4 and calls
      FUN_001CA438(weight, alpha, 0, glow). FUN_001CA438 (drawn when +0x348 · weight ≥ 0.001 and +0xC8): with +0xD4
      clear a 256 × 256 copy and FUN_001C9230 / FUN_001C92E0 / FUN_001C9928; with +0xD4 set the CLUT ramp
      FUN_001DF1A0(+0x50, +0x38) and a hand-built GS packet (FUN_00526BE8 / FUN_00526C70 registers 0x356, 0x350,
      0x45, 0x46, 0x3F ..) that reads the depth buffer through the CLUT. **Traced further 2026-12-13** (glow.md "Sense
      of speed"): the defaults (FUN_001DBEC0: +0x38 / +0x3C = 20 / 120 mph, +0x48..+0x60; the glow object's +0x320 /
      +0x32C colours, 5 layers, step 0.014, alpha 0.3, +0xC7 / +0xC8 / +0xC9 set), FUN_001DC108's Zone / slipstream /
      Agro / plain-speed branches (FUN_001C96D0 projects the car + 200 m along its velocity as the plain blur's centre),
      and FUN_001CA438's frame copy into the 256 × 256 +0x24 and its zoom layers (outer / inner corner sets stepped
      i · +0x344 · f towards / away from the centre, colour lerp(+0x32C, +0x320, 1 − w), alpha +0x348 · w · (1 −
      {0.2 .. 1.0}[i − 1]) as GS sprites with +0xC7 set). **Sense of speed ported 2026-12-13** (`mc3::senseofspeed`,
      `mc3_render::sos`, glow.md "Sense of speed", GU-130): the plain-speed packet remaps the Z16 buffer's
      high byte through the fade CLUT (PSMT8H pages, FUN_001E08E8 / FUN_001DE458 / FUN_001DF3D0) into +0x30, which
      becomes +0x24's alpha through +0x34 (frame RGB, depth alpha) and a 256 × 256 copy, so near surfaces (to about
      50 m with the chase camera) blur and the far city and sky do not; the other paths' alpha is FUN_001C9928's
      Gouraud fan (edge-weighted). The slot (mask 0x80, slot 14) draws after the colour filter (slot 12) and before
      the cars' pass 0x100, so the player's and opponents' cars stay sharp; the engine now draws the colour filter
      there too. FUN_004B2030 is the Zone class test, player +0x114 the gauge's active blend, FUN_003225A0 a front-end
      transition weight. Particle fog checked: program 21 halves the sprite RGB, now applied
      (`particlefog::sprite_color`). Golden atlanta_drive_4s re-stored (the blur at 75 mph). **Road reflection list completed 2026-12-13**
      (glow.md "The road reflection list", interims GU-128): the props' pass 4 (FUN_00396DA8 → FUN_0025A1A8 →
      FUN_00255EE0(2, 10, the prop origin's y, 0): each drawn light's `reflection_color`, directional by its definition;
      `PropGlows::reflections`), the traffic's pass 4 (FUN_0022AEC8: indicators, tail / brake and headlights with t 0 /
      0.15 / 1 and the colours DAT_006B9D20..50 from 0x22DBB8, over the lowest wheel point; `TrafficLamps::reflections`)
      and the car renderer's (FUN_003071F8 / FUN_003072A0 only swap its draw lists; FUN_002FD818 pass 4 runs
      FUN_00310BE8, now with the headlights in lights +0xC0, for the player and every opponent, and the neon's
      FUN_002FFD08 mode 4: four side reflections 2 / 8 in the neon colour × 0.75; `CarLights::reflections`,
      `neon::reflections`). FUN_00251AA8's caps (the glow entries full at pass 4, 500 a frame), the order (sun, props,
      traffic, cars) and FUN_002541B0's 0.5 m move towards the eye are modelled. Golden atlanta_drive_4s re-stored (the
      street lamps' streaks on the road, the brake streak moved). Left: interims GU-128 / GU-129 and the
      white walls pending a PCSX2 capture.)
      (lead 2026-12-06 for the reflective roads: the car lights' road reflections (glow.md) and the mirrored skyline
      (F-32) both sit below the road and are depth-tested, so the game must show the space under the road through a
      reflection pass; FUN_00561A50 clears with the colour at +0x28E0 (FUN_0052A3F8), sets a render-state block and
      draws the reflection sky (FUN_0025C1E8 mode 1, the skyhat's second mesh); the frame's pass order around it, and
      how the road blends over the mirrored world (`m_roadShiniess`), are the next trace. Followed: its only caller
      FUN_00562318 saves the camera matrices (scratchpad 0x70000030..5C), copies the camera object (0x1A8 bytes) into
      its own view (+0x3C) and renders it through the render manager (DAT_0070E56C vt+0x18) into its targets +0x28 /
      +0x2C before the sky: a render-to-texture sub-view, most likely the car environment map, not the road. So the
      road's view of the mirrored world is still to find, e.g. from the decal-slot pass 8 draw (ALPHA 0x01): city.md's
      pass table gives that slot blending off with constant alpha 0 (destination alpha 0 written) and the state block's
      cull slot flips "for reflections", which points to a destination-alpha composite in a later pass, not traced)
- [x] R-17 Drop shadows and car shadows (findings: the only flat mesh in a car pack is `neonglow.mesh` (the neon
      underglow, 7 vertices at y 0, R-12), not a shadow, so the drop shadow is not part of the car model. FUN_00566A70
      loads the shared `vehicle/shared_texture/vp_shadow.tex` with `model/bound` (`bound.mod`: a generic 38-vertex car
      shape, y 0.34..1.27, plus `bound.em`) and `model/bikeshadow` (`carshadow_x.em` also exists), so the shadow is
      built at runtime from those; `shaderlib/drop_shadow.shadert` (texture modulate, colorwrite rgb) draws it.
      The `.em` files are text edge meshes (closed hulls with edge → triangle adjacency, parser 0x31B4E8;
      docs/formats/shadows.md), but no code draws them. The car's ground shadow is traced instead (shadows.md "Car drop
      shadow"): the `drop_shadow` node is placed on the ground under the car each frame (FUN_0022AEC8: down ray cast,
      ground normal, ground + 0.05), and the flat 7-vertex `neonglow.mesh` quad is its geometry: its material is the car's
      `drop_shadow` shader (read once the mesh shader table was fixed to start at +0, mesh-pck.md; that fix also
      corrected every car's material assignment, which was two slots off) with `vp_shadow`, constant colour shadowRGBA,
      optional additive. Open: the runtime shadowRGBA / isAdditive values (and the node binding, F-15). (2026-12-07: the
      draw's array is a copy of the pack registry (FUN_00302B3C / FUN_002B3568), no code writes the shadow names, every
      pack holds (1, 0, 0, 1, additive 0), and `vp_shadow` and the quad colours are white, so the static path gives an
      opaque red shadow; the base renderer's colour (R-13) or the node binding must differ: a live GS read decides,
      shadows.md. The quad stays hidden meanwhile.) The neon underglow (FUN_002FFD08) is traced separately (R-12).
      FUN_00566EC8 is a 32-segment trail effect, not the shadow. Closed 2026-12-13 (shadows.md "Car drop shadow" and
      "Traffic drop shadow"): FUN_0022AEC8 is the traffic draw, not the player car's, and the binding is read: the car
      record's node mask +0x381C (350Z: a 250-bit set holding only bit 15) draws exactly `neonglow.mesh` (LOD 0, bone
      15), the bone the `drop_shadow` tag (16 = bone + 1) names. The colour was re-derived through program 1 (the
      template's `lighting none` → the unlit 0x1B6 branch: the +128 bytes (255) · 1/255 × mem 42 = (128, 0, 0, 128),
      the neutral instance colour, `texcombine modulate`), the class draw (FUN_003B9160 → FUN_003B8F90 with the
      parameter copy, indices 0..4 = `shadowR..isAdditive`, no index writer), FBMSK 0xFF000000 and the normal blend:
      an opaque red quad, which was wrong: the values are written by index, black (resolved and drawn 2026-12-21,
      GU-131). Ported: the traffic shadow, FUN_0022AEC8's pass 0x10 (cars pass 1 drew within 60 m: the cached ground
      probe from +0.25 to −3, the node at the ground frame + 0.05, `traffic::ShadowProbe`, `drop_shadow_matrix`,
      `CityTraffic::drop_shadows`; `ambient_shadow` with the black `vp_shadow_ambient`). The `.em` hulls stay undrawn
      (no code draws them); no pedestrian or prop has a drop shadow (no other model names a shadow template; the
      trains' `train_shadow` is part of their port))
- [x] R-18 Particles (smoke, tyre smoke, sparks, glass, nitrous, backfire, water) (started: the body chunks thrown
      by traffic hits, `chunks.rs`; the car exhaust effect's smoke, backfire-flame, nitro and nitro-puff emitters at
      the exhaust outlets, `exhaust.rs`, GU-53; the tyre surface particles (`ptxindex` birth rules) on the city's
      shared particle sheet, `wheel_fx.rs`; the damaged-engine smoke at `engine_smk_0/1`; the sparks, `mc3::sparks`;
      the traffic window glass (FUN_00229018 → DAT_00615834 `ambientWindowGlass`, `GlassBurst`) and contact body
      bits (DAT_00615838 `ambientBodyChunk`), traffic.md "Contact callback". 2026-12-13: the nitro flames' flags as
      the game sets them (FUN_002DA940 → FUN_002ED7D0, the burn's end FUN_002DA8B8 → FUN_002ED800 + FUN_002ED7F0,
      FUN_002DA900 alone every frame out of free driving with the slipstream turbo's FUN_002E12D8, the reset
      FUN_002DA428 leaving the effect alone, FUN_003E7B08's FUN_002ED800 on the player's car; `Nitro::fx`,
      `ExhaustFx::apply`) and the nitro's full throttle (0x2DE08C); the effect's reset FUN_002ED0B8 (from the render
      object's reset FUN_002F7530, run for the lost hookman car; `ExhaustFx::reset`, with the engine-smoke bone's LCG
      draw +0x94); the wheel surface particles' reset FUN_001F5E10 (`WheelFx::reset`, no caller yet); the R* logo's
      scatter FUN_001D5410 from FUN_00397D58 (`Sparks::scatter`, 500 sparks; particles.md "Sparks"); the particle
      library's frame flag (FUN_001D97E0, `particles::LibraryFlag`), which now gates the wheel surface particles'
      triggers (every 2nd frame, as the owner update runs them); the traffic tyre smoke (DAT_00615830
      `ambientTireSmoke`, the physical tick 0x227538..0x2276C4, `TrafficBodies::tyre_smoke`); interims GU-132).
      2026-12-13 (second sitting): the contact sparks (particles.md "Contact sparks": the racers' contact callback
      FUN_002D2CC8 at 0x2D3788 / 0x2D3B28 with the vehDamage tune's Spark fields, now exported, `Car::collide`; the
      traffic's FUN_001D4628 at 0x1D4B94 / 0x1D4E68, `traffic_body::contact_sparks`); the other FUN_001D5410 callers
      read and re-homed to their unported owners (the Shield's 0x2F4060 / 0x2F5724 and the shot draw's 0x2F17EC → G-10,
      the explosion pool's 0x1C1AAC / 0x1C1C1C → F-17, the props' fragments 0x389310 and FUN_001D4ED0's 0x38B184 /
      0x38E924 / 0x391588 → W-04); FUN_002EFD98's fire branch is the `trythisathome` two-wheeler fire (→ V-09), its
      light dark for every car, and the smoke's count now divides by `engineFire`'s RadiusBirth (0.18) as the game
      reads it; FUN_002F0880 (the car's window glass) never runs (nothing sets effect +0x96); the effect's +0x95 is
      the player set-up's (offline local players); the wheel surface particles are built for every racer and reset by
      the lost hookman's owner re-apply (FUN_002C2FF0 0x2C3108, `OpponentCar::wheel_fx`).
      2026-12-14: the effect's water and wet-road parts (particles.md "Water", `mc3::water`): the `rainParticle`
      params class FUN_001F0C08 (vtable 0x624378: the radius / colour / acceleration / damping getters read the
      128-record table FUN_001F0850 builds at +0x160, whose radii FUN_002EE800 overwrites; `Emitter::radius_table`),
      the wake object FUN_001DA1E8 (vtable 0x624028: a `waterTrail` emitter spawned through FUN_001F49A8 at a ring of
      the last four frames' wheel positions; its colours and ribbon pairs are written and never read, vt+0x0C is
      empty), the wakes FUN_002EE8B8 with the deep burst, the wheel splashes FUN_002EF7C0 (wet on water, or anywhere
      but the SndFx 2 / 3 surfaces while the rain object DAT_00623088 exists, i.e. in the `rainy` weather) and the
      spray FUN_002EEED0; the mist for every racer, the rest for the local players (+0x95), the statics
      DAT_006162CC / DAT_006162D0 shared. Checked in Tokyo on its `water` surface (y −4.1). Interims GU-132.
- [x] R-19 Skinned meshes (riders, peds, cutscene actors) and car skeleton animation (suspension, wheels spin/steer)
      (closed 2026-12-14. Done elsewhere: the pedestrians' skinning and animation are F-21 / X-11 / AI-05 (`mc3::peds`,
      the skinned draw FUN_00460350, interims GU-118); the cutscene actors are F-51 (`CutsceneActor`: a `cast.ian`
      actor is a ped instance posed by FUN_00458C88); the riders' models, clips and posing are F-19 (`RiderModel`,
      `PackClip.Pose`) and drawing them needs a running bike, V-09. The car skeleton is F-15 (bones, rest pose, mesh →
      bone). Ported 2026-12-14: the wheel bones (car-definition.md "Wheel bones", `mc3::wheel_pose`): FUN_002F8580's
      axle bone (the sim's wheel frame in car space, the front z row's lean-back by geometry G2C, the tyre scale, the
      wheel-arch push by G0C / G10, the tyre offset FUN_00301398 from G1C / G20, the carcfg `Camber0/1` × 0.01745 +
      the wheel's +0x164, turned about z) and wheel bone (spin +0x13C about x, π about y on the right), with the sim's
      wheel frame it reads: FUN_00268D60's steering pivot +0x108 (FUN_00267B90; also now the probe origin and force
      point), FUN_00269E48's camber +0x164 and its visual offsets (−0.1·clamp(d_lat), travel − squash)
      (`Wheel::frame`, vehicle-physics.md steps 8 / 9); the suspension arms have no writer (they keep the rest pose).
      Interims GU-133. Ported 2026-12-14 (second sitting): the spinner inserts (FUN_002F8580's tail on render +0x134;
      the rim's second matrix in FUN_00304278, the axle turned by FUN_0023F1A0, π about y first on the right; the
      lodgroup draw FUN_002A7EF8 picks a sub-mesh's matrix by its header byte +6, so the export writes the rim's
      matrix-1 sub-meshes as `rim.ppf#N@spinner`, eight rims) and the other bone writers of the car update
      FUN_002FC880 (car-definition.md "Other bone writers", `mc3::car_bones`): the exhaust tips FUN_002FC288 /
      FUN_002FC628, the blower kit FUN_002FA328, the trunk spring FUN_002FA600, the pop-up headlights FUN_002FBA60,
      the moving aero parts FUN_002FBBB0, the pose rebuild (FUN_0058E8E8 / FUN_0058EA28), with the engine's vibration
      angle (0x262EA0..; its reaction torque now −AngInertia · f, the delay-slot multiply) they read; the export
      writes the skeleton, the tables and each part's bone, places the package's `.mesh.pck` parts on their bone's
      rest (the hoods were at the origin) and the car lights and exhaust outlets follow the posed bones. Left for
      V-09: FUN_002F78A0 (M+0xC2 is −1 on every car, set only on the bikes and choppers) and the bike bones M+0x2DA0
      / +0x2DA4 / +0x2DAC (FUN_002FC880, FUN_002FD818))
- [x] R-20 Damage deformation and detached parts (from GU-80: a traffic car's parts, the first off past 3000 N·s
      FUN_00228B90 and all of them when knocked or struck FUN_00228E00, traffic.md "Contact callback") (closed
      2026-12-14. Audit: the player / opponent damage is F-17's and ported there: the carpaint / `specular2_dc` dents
      (FUN_002FD2E8, `_DENT`), the damaged-vinyl zone copy (FUN_002C8858) and window breaking; race cars have no
      detachable parts (F-17). Traffic bodies do not deform: `ambient_body` is program 15, with no morph stage
      (vu1.md); traffic.md's old "deform by cpv info" reading is corrected. The traffic parts are traced and ported
      (traffic.md "Loose parts", `traffic_parts.rs`): the `.mcambientwindow` chunks, models `agro_chunk0`, `1`, `2`,
      `2` (DAT_00615840, FUN_0022D070), one archetype from agro_chunk0's geometry bound (FUN_004DA038 →
      FUN_003A7D08: density DAT_00619EE0 = 0.15 × 1000, gravity factor DAT_00619EE4 = 2, both from FUN_002C25C4;
      45.0 kg), 32 level records at 0x6B9EE0 in a ring (DAT_00615850); FUN_00228E00 gives a car a record per chunk
      (on a strike, FUN_00229310 bits 0x80, and past 3000 N·s when knocked by a struck car without parts yet),
      FUN_00228B90 throws the first one still on past 3000 N·s at the car's point velocity and spin (level vt+0xD0,
      FUN_0057C108 / FUN_0057C1D8), FUN_00223DA0 releases a leaving car's slots (level vt+0x54 → inactive where it
      lies); FUN_0022AEC8 draws each at its record's matrix (× the car's while attached) in the body colour × 0.8
      (or the forced chunk colour), an attached one with its car, a thrown one by its own 2 m sphere. Engine:
      `PartRing`, `PartBodies` (fixed when inactive, dynamic with the props' sleep object when thrown),
      `CityTraffic::contact` (now told whether the other body is a struck car, `TrafficBodies::contacts`' fifth
      field), `CityTraffic::part_draws`, the draw in main.rs; setup exports `agro_chunk0..2.glb` and agro_chunk0's
      bound. The manager reset FUN_00223810 → FUN_00229A50 has no engine path yet (no manager reset is ported).
      Interims GU-134, closed)
- [x] R-21 Rear-view mirror render, split-screen viewports (2 players) (closed 2026-12-07: the mirror is GU-62 /
      hud.md "Rear-view mirror". The viewports are traced from the player camera's setup FUN_00515408: the session's
      DAT_00619B10 +0x54 picks the layout (0 the whole frame, 1 halves side by side, 2 halves one above the other, 3
      quarters), the player index (+0x14 of its record) the rectangle (FUN_00530F30(…, x, y, w, h)), and each
      viewport's aspect is the display's × w / h, so the vertical FOV is kept (camera.md "Split-screen viewports").
      `mc3_render::split_viewport`, `Renderer::render_views` (each view's scene and overlay passes in its rectangle;
      each view's clear colour fills its rectangle, the rest is black, GU-76), `--split MODE` draws a shot in a layout. The second player's
      car, camera and input are M-01 / I-05, its HUD variants U-06)
- [x] R-22 Render scale, MSAA/FXAA, widescreen FOV, uncapped frame rate, V-sync options (partial: v-sync on/off
      (off = uncapped frame rate), resolution, MSAA 1/2/4/8 (`msaa`, `--msaa`; more: PC-07; DLSS: PC-08), render scale 0.25..2 (`render_scale`) and FXAA (`fxaa`) through
      a post pass (post.wgsl), all in settings.json (E-07); widescreen: the game keeps the vertical FOV and uses the
      display aspect (16:9 option, FUN_00527DE0), which the engine does with any window aspect)
- [x] R-23 PS2 look parity mode vs enhanced mode (filtering, resolution of effects) (closed 2026-12-07: `ps2_look`
      in settings.json / `--ps2-look` renders the 3D scene at the game's own 512 × 448 frame (FUN_004BF418 display
      mode 2, hud.md) and stretches it to the window as the HUD is, with MSAA / FXAA / render scale off
      (`Settings::fixed_scene_size`, `Renderer::fixed_size`). Texture filtering traced: every packed texture object's
      TEX1 (+0x88 / +0x8C; Atlanta's 3,061, decal.pck's 265, the car packs') is MMAG 1, MMIN 4, L 0, K −4.0, LCM 0,
      MXL = levels − 1, as FUN_002B7448 builds for run-time textures (MMIN 5 there when DAT_00615FE0): bilinear
      within the nearest mip, so the PS2 look samples bilinear / nearest mip without anisotropy
      (`Renderer::use_ps2_filtering`). The GS's level choice is ported (2026-12-07): Q = 1 / clip w (vu1.md), so
      with LCM 0, L 0, K −4 (and since GU-194 the detail bias) the LOD is log2(view depth) + K, and the nearest-mip filter takes round(LOD) clamped to
      [0, MXL] (the reference: PCSX2's GSDrawScanline adds 0.5 and truncates); scene.wgsl samples the base texture at
      that level under the PS2 look (`camera.time.y`, the clip w as a varying). The stored PS2 mips (2026-12-07: the city exports carry them, texture `extras.mc3.mips` → `TextureData::mips`, and
      the PS2 look uploads exactly those levels, TEX1 MXL = levels − 1, in place of the generated chain; Atlanta
      midnight: 976 of 1,112 textures). The layer textures take the same GS level (2026-12-07, every scene.wgsl sample
      goes through `gs_sample`). The frame (traced 2026-12-07): FUN_00527c38(512, 448, 0x20, 0x10, 0) makes a
      PSMCT32 draw buffer with a 16-bit Z, so drawing needs no dithering (FUN_005295E8 sets DTHE only for a 16-bit
      draw buffer); the present FUN_005282E0 copies it in 32-pixel strips into the 16-bit display buffer with DTHE 1
      (DIMX: GU-74), so each channel is truncated to 5 bits, then draws a black line over the top row and the left
      column (FUN_0052A6B8, 0x80000000). post.wgsl does both under the PS2 look (`PostUniform::ps2`). DAT_00715A01 is
      0, so the display is frame mode at full height (FUN_00527e38); the display's two-circuit line merge is ported
      (2026-12-21, GU-178: post.wgsl `ps2_display`). The HUD and the
      pause screen are drawn into the same 512 x 448 frame before the post pass (`Renderer::render_with`), filling it
      as on the PS2, so they go through the 16-bit copy too; the debug overlay and console stay over the window. The
      dither matrix's value remains GU-74)
- [x] R-24 2D renderer for UI/HUD (sprites, text, vector shapes if the front end needs them) (sprite layer
      `mc3-render/src/ui.rs` and the game fonts with the traced glyph layout (`font.rs`; `mc3de strings` exports
      `strings/fonts/<font>.json` + page PNGs). Outline pages (`_NNs`, black + alpha) drawn first over the same glyph
      rectangles, as FUN_002BC8A0's two passes. Monospace mode (cell = widest w + b, glyphs centred) and the
      blank/backspace rules ported. 2026-12-14 audit of every immediate primitive (FUN_00530200 callers by type; every
      type the executable passes, 1..5, is now drawn; interims GU-135):
      - Flash (X-15's player): the shape draw FUN_0020F1B8 (fills, gradients, bitmap fills) was ported; its strokes
        are FUN_0020F050's capped 6-vertex fans, and Flash textures take their own CLAMP_1 / TEX1_1 (repeat,
        bilinear; flash.md "Texture sampling"). The vector glyph outline FUN_00210480 is unreached: every static-text
        run and edit text of the 756 packs has a font page of its height.
      - Triangles, strips and fans (prim 3 / 4 / 5) the 2D layer draws; the HUD's (the map icons FUN_00283148) are
        U-05's and drawn.
      - GS lines (prim 1) and line strips (prim 2): `UiPrim::Lines` / `LineStrip` on `UiTriangles` (one-pixel wgpu
        line lists / strips, no AA1). Their user, the world label FUN_003EED00, is ported (`worldlabel.rs`, race.md
        "World labels") with the cruise's race labels FUN_003E91B8 drawn before the HUD; by unit test, not checked
        live (no profile with open races). Its other callers are content, re-homed: the hookman cars' labels
        FUN_003E8D98 and the Tournament task's start label FUN_004A84D0 to G-04, the network names FUN_003DAEC0 to
        M-03.
      - FUN_00502DC0 (App_Draw 0x1A2ED0 in app state DAT_00619958 +4 = 6: the road graph DAT_0061B170's roads within
        150 of the camera as GS lines, colour 0x722A18 in state 6) is unreachable: it returns at once while the byte
        DAT_0061B178 is 0 (0x502DFC). The byte starts as 1 and its only writes are zero: FUN_00315FE0 (0x316018, the
        race editor's user-race set-up) and FUN_003389F8 (0x338A38). State 6's enter FUN_001A6050 always calls
        FUN_00315FE0, and FUN_001A55D0 sets +4 = 6 only after the enter, so the draw never runs (state 6 is the race
        editor's session, G-07). Nothing to port.
      - No other line draws: the prim 1 / 2 calls are FUN_00210480 (above), FUN_003EED00 (0x3EF5E8, 0x3EF74C,
        0x3EF9C4), FUN_00502DC0, FUN_00530670 / FUN_00530958 (no callers, no references) and FUN_005B4108 (vt+0x24 of
        the opponent AI's spline vtables 0x630F5C / 0x636754, opponent-ai.md; a world draw, not UI).)
- [x] R-25 Video playback surface (F-110): `UiLayer::add_dynamic_texture` / `update_texture`; frames drawn 4:3 on black
- [x] R-27 Car parts hidden while the camera is inside them (opened and closed 2026-12-13, customisation.md "Camera
      volumes"): the model's +0x3888 list of convex volumes (94 cars). FUN_002F94C8 binds six kinds to the selected
      node of a slot (front bumper 14, rear bumper 15, side skirt 16, hood 17, taillights 13, pop-up headlights 12: it
      binds every +0x2DD4 entry not −1 to the one kind-12 record, so the last stays bound); no other code binds, and
      kind 0 is never read. Each car update (FUN_002FC880 0x2FD22C) tests view 0's camera position in car space
      against each volume (FUN_00308030; outside when n · p − d < 0 for any plane), and the draw FUN_002FD818
      (0x2FE5A0..) leaves out a bound node, with the nodes under it, while its volume holds the camera. The draw also
      reads kinds 18..21 (FUN_00308178 at 0x2FE69C..) and passes them as FUN_00304278's arguments 7..10 (t2, t3, sp+0,
      sp+8 at 0x2FEE74; arguments 11 and 12 are the constant 1 at sp+440 and the brake flag): the first wheel loop
      walks model +0x3824 / +0x3828 (`whl_l0` / `whl_l1`) and draws entry k only when kind 18 + k's flag is set (the
      camera outside), the second +0x3844 / +0x3848 (`whl_r0` / `whl_r1`) with kinds 20 / 21. In the garage
      (DAT_00619B00 = 5) the four flags are cleared while the rim is not resident yet (render object +0x168, set by
      FUN_002C6678 and cleared once FUN_003027F0 finds model +0xCC streamed); the port loads it up front. The volumes
      are where a part cannot be seen from (the 350Z's hood volume lies below hood level, the rear bumper's ahead of
      the rear end, each wheel's on the far side of the car above 0.55 m), so ordinary views are unchanged. Ported:
      the export writes `extras.mc3.cameraVolumes`, `popupBound` and `volumeWheels` (CarDefinition.ReadCameraVolumes
      / ReadVolumeWheels) and tags the pop-up files with their entry; `Car::hide_inside` hides the bound slots' parts
      (all 43 rear-bumper exhaust nodes sit under their bumper node) and the gated wheels (tyre, rim, brake) for the
      player and opponents. Checked with the eye placed inside the 350Z (the five slot volumes holding a point in the
      body, the four wheel kinds landing on their wheels); goldens unchanged.
- [x] R-28 The wheel rim draw (opened and closed 2026-12-13 from R-27): FUN_00304278's rim type, traced. The render object's
      joint record (+0x134, 0x10 bytes by bone) +0xC holds the spin per frame ω · dt · 0.9 (wheel +0x188,
      DAT_00618E20; FUN_002F8580 0x2F8BCC / 0x2F9164), also written to the wheel shaders' constants (FUN_003033A0,
      slots +0x78 / +0x7A). Type 0 when |spin| ≤ π/8 and the camera is within 7 + 7 · (D − 0.305) / 0.406 m of the
      wheel (D = vehicle +0x12D8 × FUN_002CA708's ratio), else 1 (the code's type 2 needs a distance both ≤ and >
      that, so never). Then a facing test (0x304F40.. and 0x305B60.., both loops alike):
      q = wheel centre + normalise(row1 × row2) · 0.3 (DAT_00616348) for loop entry 0 (the front wheels `whl_l0` /
      `whl_r0`), the centre itself for entry 1 ($f21 = 0 at 0x3047A8); v = normalise(q − camera) dotted with row 0
      (unnormalised: the tyre's x row, 2 · width long) below −0.05 gives type 3 (argument 11 is always 1). Row 0 points
      inward on both sides (the joints carry no rotation; the car update turns the right ones by π, 0x2F9128), so a
      wheel seen from the car's inner side skips its rim (+0xCC) and brake (+0xD0). Ported (`Car::cull_inner_rims`,
      the tyre instance's x row, which the export's mirror also points inward): in the chase view it drops the rear
      rims, which the tyres hide there anyway (goldens unchanged). Otherwise the type is the 5th argument of the rim
      mesh's virtual draw (FUN_003B23C8 → resource +0x20, vt +0x20). DAT_70000060 = 2 for the wheel passes
      (argument 11). What the mesh draw does with types 0 / 1 (and the spin shader
      constants) is GU-112. Traffic cars take no camera volumes or facing test in the game either: they are drawn by
      the traffic draw FUN_0022AEC8, and none of the model +0x3888 readers (0x2F6070..0x307760) is on that path.
- [ ] R-26 Performance target: 60+ fps at 4K on mid-range GPUs; GPU memory budget (finding 2026-12-07, T-09: on an
      RTX 4080 SUPER the 4K scene pass takes 0.59 ms of GPU time in a 4.4 ms frame, so the frame cost is CPU-side draw
      submission; open: a run on a mid-range GPU and the memory budget) (2026-12-14: the GPU memory budget is
      measured: `--bench N` ends with wgpu's allocator report (`Device::generate_allocator_report`, gpu-allocator on
      Vulkan / DX12): bytes allocated, bytes reserved in memory blocks, and the allocations grouped by label (the mesh
      vertex / index buffers, the material uniforms and the scene textures are now labelled). It also splits the frame's
      CPU time into the sync, the render's encode + submit and the GPU wait. RTX 4080 SUPER, Vulkan, 350Z at the garage
      after 30 frames, 3840×2160, MSAA 1, 200 frames, report taken with the bench target and render targets alive:
      Atlanta midnight 466.9 MiB allocated / 832 MiB reserved (mesh vertices 272.7 MiB in 9,534 buffers, scene textures
      52.4 MiB in 824, mesh indices 4.4 MiB, UI textures 4.8 MiB, four 4K targets of 31.9 MiB: depth, scene colour,
      phase 4 alpha, the output); Detroit midnight 425.7 / 832; San Diego dawn 436.8 / 832; Tokyo midnight 433.0 / 832.
      Atlanta at 1920×1080: 373.2 / 576 MiB; at 4K with MSAA 4 (the worst case the settings allow here): 723.7 /
      1,088 MiB (MSAA colour and depth 127.5 MiB each, plus a 31.9 MiB cloak resolve). DX12 (`--backend dx12`) needs
      far more for the same Atlanta 4K scene: 2,044 MiB allocated / 2,944 MiB reserved, because every small buffer
      takes a 64 KiB placement (mesh vertices 675.8 MiB, mesh indices 595.9 MiB, material uniforms 270.8 MiB plus
      wgpu's 270.8 MiB of sampler index buffers, one per material bind group), and its frame is slower (6.72 ms mean
      against 3.79 ms on Vulkan). Budget on Vulkan: about 0.5 GiB allocated and 0.85 GiB reserved at 4K, 1.1 GiB with
      MSAA 4, so a 4 GB card holds it; on DX12 about 3 GiB reserved, which a 4 GB card does not hold comfortably
      (pooling the per-primitive buffers would fix it; not done). CPU side (Atlanta 4K, Vulkan, 3.79 ms frame): sync
      1.22 ms, render encode + submit 0.98 ms, GPU wait 1.36 ms (scene pass 0.17 ms + post 0.035 ms by timestamps),
      simulation 0.22 ms. A timer split of the sync put 0.67 ms in the player car's block, almost all of it the per-frame
      paint-map lights (`paint::add_lights`, 0.49 ms for 10 spots); a float palette lookup there saved only 0.05 ms, so
      no submission change was made: no clear low-risk win was found and the images stay as they were. Still open:
      the run on a mid-range GPU, which needs the user's hardware (this machine has only the RTX 4080 SUPER); not
      ticked until that run shows 60+ fps at 4K)

## 6. Engine — audio (`A`)

- [x] A-01 Audio backend (cpal or equivalent), mixer, voices, 3D positioning, doppler (partial: cpal mixer with
      volume/pitch/pan/loops and music/effects groups; engine voices use the game's distance attenuation and Doppler;
      the positional pan is traced (audio.md "Positional voices"): the player car's sounds start with the listener-
      relative pan (FUN_0044B270 mode 0, FUN_003C8838's trunc(p · 90) degrees through SCREAM's pan law) and keep it, as
      SNDSCRM ignores pan updates (0x400C is a no-op); listener record traced (GU-55); other positioned sources (traffic, trains,
      opponents) wait on their sounds (A-05))
- [x] A-02 PS-ADPCM playback of RSTM music/speech (decoded in a background thread, mono and stereo)
- [x] A-03 Sound-bank playback (one-shots and loops with PS-ADPCM loop points, per-sound rates) via `.mc3bank`
- [x] A-04 Engine sound model per car (F-103), gear shifts, turbo/blow-off, backfire (the game's Engine/Exhaust
      model is traced and ported (docs/formats/audio.md) with distance attenuation, Doppler and the Player Car group;
      inputs come from the ported car simulation (GU-03/GU-14); backfire pops ported (exhaust-flame trigger from engine
      braking after a full lift-off meter, per-car chance car-sim +0xC0; audio.md "Backfire") and gear-change
      sounds (audGearshift, audio.md "Gear shifts") and the turbo layer (audio.md "Turbo", also the game's only
      blower/turbo sound) ported. `EngineRevSound` and `RevTimeMin/Max` have no reader; vehAudio +0x48 / +0x4C are the
      special-ability voices (A-05) and the +0x40 sequence never starts (audio.md "Unused vehAudio parts"). The upgrade
      tiers follow the carcfg's level bytes since 2026-12-08 (`engine_sound::AudioLevels`, audio.md "Data"))
- [x] A-05 Tyres/surfaces, wind, impacts, sirens, horns, big-air, powerups, trains (F-104, trains.md) (from GU-106:
      the lost hookman car's owner reset runs its vehAudio's vt+0x0C FUN_002D0508, every voice reset, GU-106's notes) (partial: tyre skids, chirps
      and suspension bumps (audWheel), surface drive loops and surface skid samples from the city collision's
      surfaces, impacts (audImpact), wind (audWind, vehAudio +0x20: linear in |velocity| between MinSpeed and MaxSpeed),
      horn (audHorn hold/release; only the four cop packs name a sample, audio.md "Horn"); siren (cop packs: the horn press
      toggles it, audio.md "Siren"; its reverb send, the sound manager's global reverb, moved to A-08). `audBigAir`: no
      runtime user found (audio.md "Cheat-only bike loop"); the opponents' engine / exhaust / turbo, tyre and impact
      sounds play in the Opponent Car group (3) from their own car sims and contacts (the AI's vehicle audio
      object has +0x10 set, FUN_002CF530(obj, 1, 1, 0), so FUN_002CFB40 gives its impact object the car's group),
      attenuated, Doppler-shifted and panned; AI cars never sound the horn, and an AI cop's siren follows its
      pursuit states 6 / 7 (FUN_00412310, audio.md "Siren"), which wait on the cop pursuit (GU-63), so the parked
      cops are silent as in the game; the traffic's six sound slots (drive, music, whoosh, squeal, horn, skid;
      traffic.md "Traffic sounds", `traffic_sound.rs`, 2026-12-07) and their pools' impact voices; the powerups'
      sounds are ported with G-10 (the five `SoundEffects` on each car's two powerup voices, group 12, and the
      pickup's `PWRUP_ACQUIRE`, abilities.md "Powerup holder" / "Pickup records"); trains ported 2026-12-14
      (trains.md "Sounds": each segment's `Audio` / `HornAudio` voice, FUN_00214680 / FUN_00214710, renamed to
      `<Ambient bank>:<name>` at each placement by FUN_00213900, radii from the file through FUN_0044BC80, flag 8
      Doppler, group 8 `Traffic`, played each frame when stopped by FUN_00213C08 at the segment's position; the
      `Audio` pitch 0.5 + speed / 70 from each move, FUN_00233A70 → FUN_00214840; `CityTrains::voices`,
      `GameAudio::update_trains`; trains.md's old note that FUN_00233AD8 feeds the sounds was wrong: it sets the
      grid velocity); the burnout release chirp (vehAudio +0x17 latch in FUN_002D10F0, audWheel +0x46 → the chirp
      voice, audio.md "Tyre sounds", `WheelSound::release_chirp`) and the vehAudio reset FUN_002D0508 for the lost
      hookman (audio.md "Reset", `CarAudio::reset` / `GameAudio::reset_racer`) ported 2026-12-14; closed 2026-12-14:
      the bike loop is silent in the game (GU-190), the siren's reverb send with A-08)
- [x] A-06 Music: radio stations/playlists, track skipping, front-end music (random in-game tracks; MUSIC_UP /
      MUSIC_DOWN step through the list in order with the 0.33 s guard and the silent −1 state, audio.md "Situations";
      the channel selection (options and in-race spinners), the race-over stinger and won / lost lists; closed
      2026-12-08: the front end plays `frontend` (music events 2 / 3, audio.md "Front-end, garage and race-editor
      music"); the garage (event 0 / 1) and race-editor (event 6) lists are ported and start with C-01 / G-07)
- [x] A-07 Speech: crew/opponents/cops/tutorial voice-overs with subtitles (from GU-45: the race's `AudioDelayCountdown` holds the
      countdown for the start speech's length, ignored until the race speech is ported; partial, 2026-12-06: the cop radio —
      the speech manager's cop pools, FUN_001BABF8's gaps and FUN_001B9B34's busy / timers / pending lines, raised by
      the cop pursuit, `sound::Speech`; audio.md "Speech triggers"; and the pre-race chatter, event 7) (closed
      2026-12-14, audio.md "Speech triggers": FUN_001BABF8's second argument is the line's start delay in the sound
      manager's speech slot, with the `Hud_MC3:TWO_WAY_BEEP` radio beep 0.2 s before a delayed line; the pre-race
      chatter's test is the career root's left state FUN_004C0928 ≠ 3 and its FUN_00205A20(manager, 1, 13) puts that
      line in group 13 at the SFX volume; the career's garage pools FUN_001B89B0, the reward events 0x2F..0x31 and the
      race result 0x32 from FUN_003DD9B8, the update's upgrade / can-upgrade lines and the Race Over pause's event 9 are
      ported, interims in GU-136; `AudioDelayCountdown` needs nothing: the speech length, event 0x0B FUN_001BA140, is
      always 0. Not speech of this item: the game's speech has no subtitles (the `tune/subtitle` tracks are the movies',
      L-03) and the tutorials are movies (G-08, K-04); event 0x1F has no raiser; the Tournament announcement's narrator
      line (event 0x35) moved to G-04 with the Tournament task)
- [x] A-08 Mixing/ducking rules, volume settings (music/sfx/speech), surround output (finding 2026-12-02: the sound manager
      FUN_00205EE0 builds named mix events (FUN_00209D30) driven by `tune/audio/mix/*.audeventdata` curves; the
      abilities start / end `InTheZone`, `Agro`, `Roar`; the events' files, curves, state machine and per-group
      factors are traced and ported, `mc3::audio_mix`, audio.md "Mix events"; the mixer now has the 14 groups and
      the ability events run (player car 2, impacts 11, HUD 6, music 0) and `PreRace` runs with the opponents
      (held before the start → on, racing → off); PostRace is ported with the race-over music (GU-05); Frontend
      (2026-12-08) with the port's front end, ducking the traffic group, and Garage's start / stop wait for C-01
      (`GameAudio::garage_sounds`), the race editor's Frontend start for G-07; Speech's stop runs with the speech
      update, its start waits on the career speech handlers (A-07, `speech_mix_start`); Explosion follows the player's
      +0x2C8 slow-motion warper (`explosion_warp`), which waits on the special cameras / blasts (F-17); audio.md
      "Event slots"; open: those triggers and the remaining groups' sounds; from A-05: the global reverb, which the
      siren requests through FUN_00207FF0 (channel 4, kept unless below the stored +0x98 level) and the manager's
      update applies at 0x206EDC (flag 1: FUN_0044AF60(+0x8C depth), flag 2: FUN_003C8510(1, +0x90 type, 0, 0)),
      audio.md "Siren") (2026-12-14: the Speech start runs with A-07's handlers; the volume options, their categories
      and the stereo / surround / mono output modes were already ported (audio.md "Audio options", "SCREAM voice
      volume and pan"); the global reverb is traced, audio.md "Global reverb": the player's surface SndFx picks a
      preset (0x615718: room 0.86, studio A 0.32, studio C 0.59) each frame at level 2, the siren's request loses to
      it, the depth goes to core 0's effect return (IOP 0x100E) and the type to core 1 (0x100F), and the smoothed
      depth to the Player Car / Car Impacts / Impacts / Traffic groups' +0x18 (flag 4); open: the voices' effect
      routing from that flag, AUDVAG's apply 0x7414 and libsd's presets, and a mixer reverb checked against PCSX2;
      the Garage (C-01), race-editor Frontend (G-07) and Explosion (F-17) triggers) (2026-12-14, ticked: the reverb
      is ported, audio.md "Global reverb": the requests, the race set-up FUN_002079F0 and the manager's depth /
      type commands (`audio_reverb::GlobalReverb`, the players' tyre SndFx at level 2 and the siren's request); the
      IOP side read from AUDVAG / SCREAM / LIBSD.IRX: AUDVAG runs with `R`, so core 0's output and the core-1 voices
      with their tone's +0x0E bit 1 feed core 1's effect, set by `sceSdSetEffectAttr` from libsd's ten presets (room,
      studio A / B / C, hall, ...; LIBSD 0x4A90) with EVOL = depth; the per-voice send (flag 4 → command 0x400E) is
      a no-op in AUDVAG and streams stay dry; `.mc3bank` 6 carries the sound group and tone flags, the mixer
      allocates SCREAM's voice ranges (`mc3_audio::voice_range`) and runs the SPU2 reverb (`mc3_audio::reverb`);
      interims in GU-137. Moved: the Garage mix event's start / stop to C-01, the race editor's Frontend start to
      G-07, the Explosion event's trigger to F-17; the other groups' sounds stay with the items that own them)

## 7. Engine — input and controls (`I`)

- [x] I-01 Keyboard, mouse, gamepad (XInput/SDL-style), steering wheel input (keyboard through the game's PC map,
      gilrs gamepads through the PS2 pad map, mouse steering through `pc_controls_mouse.map`; the menus by keyboard,
      mouse and pad since U-09 / I-06 / PC-05. Wheels, conservative decision 2026-12-08: the PC wheel / pad maps bind
      devices 10..12 that the PS2 poll has no case for, so their addressing cannot be traced; a wheel is read as the
      gamepad gilrs presents (steering on the left stick X, pedals bindable when they are stick axes; triggers not
      read); force feedback stays out (I-04); controls.md "Steering wheels")
- [x] I-02 Control maps from the game's own files (incl. unused `pc_controls_*.map`: keyboard, mouse, pad, wheel)
      (2026-12-07; controls.md 4.2.2): the keyboard map drives every driving action, camera, music, pause and the
      movie skip; gamepads use the PS2 pad maps A/B/C (I-03); `pc_controls_mouse.map` is evaluated through the poll's
      DVC 1 / 3 cases (cursor x × 1/frame width steers, mouse buttons GAS / BRAKE / HANDBRAKE) with settings
      `mouse_steering` (off by default: the PS2 game names only `psx2_controls`, never the PC maps). Decision: the PC
      pad and wheel maps (`pc_controls_pad` / `_wheel`) stay unused. They bind DVC 10, 11 and 12, which have no case in
      the PS2 poll FUN_00234D08 (it reads 0 for them), so their meaning is not in this executable; gamepads and wheels
      that gilrs reports go through the PS2 pad maps instead. Mouse button bits 2 / 4: GU-70.
- [x] I-03 Automatic/manual transmission control schemes (A/B/C/manual from `psx2_controls_*`):
      - Gamepads go through the chosen PS2 map (settings `pad_scheme` a/b/c, default A, the first entry in
        psx2_controls.maps). `controlmap::PadMap` evaluates DVC 6/7/9 as the poll FUN_00234D08 and A(i)
        FUN_0050B2A0 do (controls.md 4.2). x = GAS − BRAKE − REDUNDANT_GAS, steer = STEER_AXIS.
      - Manual is selected when both SHIFT_UP and SHIFT_DOWN are bound (flag 0x4, FUN_0050B260). The PS2 maps
        never bind them, so settings `manual_transmission` stands in, default automatic.
      - The keyboard map's E / Q press edges call FUN_00267128 / FUN_002671A8 after the car write, and are kept
        while automatic (controls.md 2.4).
- [x] I-04 Rebinding UI, dead zones, sensitivity, force feedback/rumble (partial: dead zones and sensitivity follow the
      traced controller code: analog bindings dz 0.1 (FUN_0050B2A0), pedals dz 0.4, steering dz min(0.2, 0.2 − 0.15 g)
      and |s|^(2 − g) with the `steering_sensitivity` setting g, stick Y dz 0.4 (vehicle.rs, controls.md); the pad
      scheme is a setting. Pad vibration (2026-12-07, controls.md 6.1, `rumble.rs`): the game's vibration object and
      its eleven effect sequences are traced and ported (car triggers: skids, bump stop / suspension, surfaces, engine
      below idle, fluid; events: damage impacts, wreck, nitro and slipstream turbo), output to the first gilrs gamepad
      with force feedback (small motor on the weak motor, large on the strong), setting `vibration` (the game's
      `CM_Feedback`, on by default). Closed 2026-12-08: the rebinding UIs are the game's controller screen (S-04,
      front end and pause) and the port's Keyboard Config (U-09); every event effect is wired: the impact 1, the
      contact scrape 2 (FUN_002D2CC8's scrape branch, the call at 0x2D3C94, before the `ontheroad` return), the
      nitro / slipstream 3, the fluid entry 3 (FUN_001BB508), the wreck and Roar's push 7. Conservative choice: the
      force-feedback wheel path (FUN_0045D8B0 / FUN_0045AB80 / FUN_0045A9D8, taken instead of the pad effects when
      the player's controller is a Logitech wheel) is not ported, as gilrs gives wheels no force model; GU-71)
- [x] I-05 Two local players' input (split-screen) (2026-12-07: with `--players N` player k + 1 drives from gamepad k
      (gilrs order; player 1 keeps the keyboard and mouse too) through the same PS2 pad map, `Input::pad_controls`.
      Decision: the pad-to-player assignment follows the PS2's port order; the press-edge actions (shifts, camera,
      IN_ZONE, music) stay player 1's, CAM_UP excepted (the psx2 maps bind it to triangle, so the engine's old
      triangle debug reset is gone; R still resets). Rumble still drives only the first pad, I-04)
- [x] I-06 Menu navigation by keyboard/mouse/pad with correct button prompts per device
      - Pad: the traced pad word.
      - Keyboard: the game's PC map POPUP / PAUSE keys (`Input::menu_keys`; frontend.md "PC keyboard and mouse").
      - Mouse: hover, left click, right click and the wheel on the front end and the pause list (U-09).
      - Prompts (conservative decision, 2026-12-08): the PS2 pad glyphs for every device. The data has no PC prompt
        set (the PC control maps only; no keyboard glyphs, strings or images), and inventing one would be a guess;
        the keyboard's keys per action are shown on the Keyboard Config screen.

## 8. Vehicles and physics (`V`)

- [x] V-01 Physics engine decision: **Rapier** for rigid bodies and collision (city triangle mesh); its ray-cast
      vehicle is the interim handling model, replaced by the game's own model from X-08 (V-02)
- [x] V-02 Car dynamics reimplemented from X-08: engine torque curves, gears, clutch, differential, tyres, grip
      (the game's car simulation, `carsim`: engine / clutch / automatic gearbox, drivetrain with limited slip,
      bristle tyres, aero, the body's velocity step, the arcade layer; per car from its physics tune; open items
      live in GU-06 / GU-16 / GU-17; upgrades are V-10, bikes V-09)
- [x] V-03 Suspension and wheel contact on city collision (F-36): the ported wheel probes (FUN_0025FEB8), suspension
      (FUN_00269148 / FUN_00268440) and surfaces (physicslib, per polygon material) on every city's collision mesh,
      with each car's own wheel tune (vehicle-physics.md); bikes' extra probes are traced but bikes are not run (V-09)
- [x] V-04 Handling parity tests against the PS2 (acceleration times, top speed, drift behaviour)
      (closed 2026-12-22, vehicle-physics.md "Measured against the PS2": the stock Jetta with the same inputs on PCSX2, driven
      over PINE, and in the port, both at the 1/60 s step. 0-60 mph 3.52 s on both, 0-100 8.65 / 8.68 s, the quarter mile
      11.86 s at 49.8 m/s on both, 0.14 m/s RMS over 14 s; braking, a slalom and a handbrake turn within input timing. No
      constant needed changing. The PAL game steps 0.04 s, which makes its launch 0.16 s slower to 5 m/s; the port keeps
      1/60 (E-04). Not measured: the terminal speed (no straight is long enough), bikes and other classes)
- [x] V-05 Nitrous, slipstream, burnout, wheelies/stoppies (bikes), two-wheel driving, hydraulics (started: the
      nitro is car +0x180 (`vehZone`, tune = car-sim tune +0x80, NitrosMax charges refilled by the car reset) and is
      ported (`carsim::nitro`: NITRO fires a charge, the push along the car for NitroBoostTime, the chase camera's
      FOV add; abilities.md "Run-time object"; its HUD bar and the HUD colour are ported, hud.md "Nitro bar"); the car +0x184 object traced in vehicle-physics.md "Nitrous" is the
      slipstream turbo, which charges only by drafting another vehicle (FUN_002E0B20); it is ported for the player
      (`carsim::slipstream`: drafting the opponents, charge / hold / drain, NITRO arbitration with the nitro, the push
      and the camera values; vehicle-physics.md "Nitrous"), and the opponents' use (they draft, charge and
      fire it; opponent-ai.md "Boosts") and its trail on the model (vehicle-physics.md "Nitrous");
      two-wheel driving is the ported arcade lean (GU-17); the hydraulics (car +0x18C) are ported (`carsim::hydraulics`: toggle, per-wheel
      raise / drop / latch, the on-state suspension and the RISE / DROP sounds; vehicle-setup.md §2.7.1 "Hydraulics",
      audio.md "Suspension"; open: the demo modes (also the AI pre-race wiggle, from GU-54: FUN_00417218 sets demo
      mode 0 / 1 / 2 by the driver's +0x11D when the hydraulics are usable, carcfg +0x60, which the default carcfg
      constructor FUN_004ADBC0 does not write), the HUD side), the air suspension (car +0x188: parked levelling,
      its sounds, the 0.66 front steering limit and the airbag patterns; vehicle-setup.md "Air suspension"), with the carcfg wheel settings they sit on (ported for the player: tyre radius / width,
      ride height, the centre-of-mass drop); the burnout (hold throttle and handbrake, release to
      launch; the start-line burnout carries into the race start) is ported with its all-wheel-drive switch,
      vehicle-arcade.md "Burnout"; the wrapper's shift block and boost refill replace the core's boost rule,
      vehicle-arcade.md "Shift block and boost") (2026-12-14, ticked: the hydraulics' demo modes 1..5 (FUN_002D9800's
      patterns FUN_002D8C80..FUN_002D91C8, `Hydraulics::set_mode`) and the AI pre-race wiggle (FUN_00417218 at the
      start of every AI driver update: the wiggle → mode 2 / 1, else mode 0 and back to the base; AI cars build both
      the hydraulics (0x416660) and the air suspension (0x416654), which now step for opponents too); the "HUD side"
      FUN_0050CD28 is the controller's map switch: on, the live map becomes FUN_004BA430's hydraulics map (the
      WHEEL_* buttons on L1 / R1 / L2 / R2, D-pad down HYDRAULICS), off, the profile's map comes back (controls.md
      "The hydraulics map"; `controlmap::hydraulics_bindings`, `Input::set_hydraulics_map`, the wheel press / release
      edges into hyd +0x18..; GU-138); the car wheelie, arcade branch E, is ported: FUN_0050C280 / FUN_00416BB8 set
      flag 0x100000 for a car without a wheelie bar (`WheelieBarIdx` < 1), the AI also losing Spin180 / Reverse180
      (0x10000) (`Arcade::wheelie`, vehicle-arcade.md §2.7). Moved: the bikes' wheelies / stoppies (their arcade
      object FUN_00308F60, update FUN_00309070) to F-19; the garage / movie demo-mode callers (0x331098..) to C-01)
- [x] V-06 Special abilities: Agro, Roar, Zone (time slow) (done 2026-12-07; `mc3::ability`, abilities.md): the gauge,
      activation and Zone's time warp; Roar's activation pitch push (FUN_0057B018) and its per-frame push on the other
      vehicles while active (FUN_0021C8E8: ThresholdDist × blend, ahead of −5 m, forces / torques along the struck
      car's axes, the DelayBetweenAgroStrikes ring, rumble 7); Agro's strike mode (damage mode 4, FUN_002D28B8; the
      camFX `Rumble` block); the contact callback FUN_002C4720 (Zone's drain, Agro strikes, per physics step);
      Agro's strike push on active bodies (FUN_002C4BE8) and the ImpactAffectsPlayer contact suppression
      (FUN_004A3AC8, `props::ContactHooks`). Re-homed: the traffic paths (Agro's traffic push with RandomSide /
      SpeedAndForceScale, Roar's FUN_0021C7A0, Zone's AmbientStrikeIncrease drain, ambient strikes) → V-07's
      traffic bodies; Roar's shockwave effect (FUN_001C2430(0.4, 3, strength 0, car matrix, type 8, −1, owner):
      an explosion-pool object, DAT_006145C8, no force sphere since the strength is 0) → F-17's explosion pool;
      the `gAGH` statistic → X-13)
- [x] V-07 Collisions with world, traffic, props, peds (no injuries), cops (done 2026-12-14; the car's hull bound against
      the city collision, library props as bodies (W-04, GU-30), the pool traffic cars (`traffic_body`, traffic.md
      "Physical traffic cars", 2026-12-07); 2026-12-14: the contact callback FUN_002C4720 for every racer flattens
      its pairs' normals against traffic (types 6 / 7) and other racers (type 8, once per pair: f = 1 − |upA.y ·
      upB.y|, `props::flatten_normal`); the player's type-6 paths: Zone's AmbientStrikeIncrease drain, Agro's ambient
      strikes, Agro's ghosting of racers and traffic only (bVar3 = types 6 / 7 or TypeFlags & 0xC; props, type 4,
      are neither pushed nor ghosted, which the port did before) and its traffic push FUN_002C4BE8 argument 5 = 0
      (no turn, Force.z − max(speed − ThresholdSpeed, 1) · SpeedAndForceScale, `RandomSide` one draw, odd negates x)
      on a physical traffic car; the wheel probes' static table (FUN_0025FA30, car +0xC0 bit 0: cleared on entering
      fluid at 0x1BB760, set by the car reset FUN_002DC140); the take-off point car +0x170..+0x178 and the landing
      statistics gsAT / gsJT / gmJD / nsAT / nsJT / nmJD (FUN_002DF0C8, past 0.5 s airborne, the player only). Peds
      closed: no level object's type getter (vt+0x0C) returns 10, so peds are never physics
      objects; they dodge (X-11) and PedStrikeIncrease is 0.0 in every tune. Cops closed: race cops are opponents
      (type 8, GU-63) and collide as racers. The contact callback's parts / effects / sounds are R-20 / F-17 / R-18
      (GU-80). GU-139 holds the interims. 2026-12-14 (second): Roar's traffic branch ported (abilities.md "Roar's
      push"): a car in reach without a vehicle gets +0x15B and FUN_0021C7A0's side +0xBA (`CityTraffic::roar_side`) and
      is made physical (FUN_0021DC08) with FUN_00217A88's Roar velocity (`traffic_body::roar_velocity`, the speed
      through `set_physical`); one with a vehicle over 10 m/s, not in the ring (keyed on its body), is pushed when its
      pool category (+0x294, FUN_0021F728, `mc3_assets::traffic::pool_category`, the packed pools' own) is 0 / 2 / 3,
      with torques not scaled by SpeedAndForceScale (0x21CD5C..0x21CE60; the earlier note had them scaled); any push
      rumbles. +0xBA / +0x15B are cleared at a car start, a placement, by the impulse activation (FUN_00229988), for
      FUN_002297B8's braking car and by FUN_00224D70 on a stuck car that finds an edge; the physical tick's steer is
      −base · side with +0xBA set (0x227434..0x227468). The scripted cars of models without a packed pool now have
      run-time pools with physics (FUN_0021A510 → FUN_0021F988 / FUN_00222498, `TrafficModel::load(…, runtime)`,
      traffic.md "Pool sizes"): the wheels are the `whl_l%d` / `whl_r%d` bone *tags* (every traffic model has them;
      the earlier reading of bone names, which only three models match, is corrected, and with it the axle +0x298 and
      the wheel phase of the scripted models), the archetype the `tune/phys/<model>_bound.phys` file or the box bound's
      mass and inertia, gravity factor 2, the 18-wheeler's radius × 1.5. 2026-12-14 (third): trailers ported
      (traffic.md "Physical traffic cars" → Trailers, vehicle-setup.md §5.6):
      - the trailer matrix: FUN_00224418 sets it at the placement, and the driving step drags it behind the car
        (FUN_00227938);
      - a static 18-wheeler's trailer children follow that matrix (FUN_00227C50);
      - the split into a cab and a trailer vehicle (FUN_00217F00 / FUN_00218380), with masses 0.6 / 0.4, the box and
        parallel-axis inertias FUN_0046DFD8 / FUN_00476478, the clamp FUN_003A77A0, and the hitched static loads
        FUN_00224BA8;
      - the hitch: FUN_002642C8 / FUN_0057C890, the joint step FUN_002646B8 with its limits FUN_002655B8, the limit
        impulses FUN_00265CE8 and the position fix FUN_0057B150; DAT_006BBC20..60 were read from the static
        initialiser at 0x2451C0;
      - the release FUN_00218310 / FUN_002187D8 / FUN_002644F8;
      - the type-7 contact (a struck trailer is the car's, through its instance +0x40), and the car's own pair
        dropped (FUN_00227FC8);
      - Agro's push on the trailer (FUN_002C4BE8 argument 6, its own strike-ring key);
      - the draw of the `trailer` bone's subtree at trailer × car⁻¹, with near forced and the compressions summed
        (FUN_0022AEC8);
      - the tail lights' glow and reflections at the trailer matrix;
      - the avoidance's truck split FUN_00407258 (`avoid::truck_split`: pool +0x3CC / +0x3D8 are model wheels 8 / 9;
        the records' vtable is 0x630EA0, type 7).
      GU-139 holds the new interims.
- [x] V-08 Damage (visual and handling where applicable), resets (from GU-106: the owner reset FUN_0059AE78's trailer
      hitch +0x30 FUN_002644F8 and position watch +0x24 vt+0x14; wreck recovery, GU-64: owner +0x24's position watch, class 0x628210, update
      FUN_0030DFE8, reset by its vt+0x14 FUN_0030DFB0; not ported). Closed 2026-12-14: the damage model, its visual
      (zones, dents, scratches, windows, vinyl) and its handling (the wreck and wipeout modes; damage changes nothing
      else in the car's handling) were ported earlier (damage.md); the explosion path stays with F-17. The position
      watch is the stuck watch (vehStuck), traced and ported (`carsim::stuck`, damage.md "Stuck watch"): its tune
      exported (`Stuck`, root +0x94 tag 0x7A25C8), built for the local players' cars only, started by the contact
      callback against inactive instances, stepped by the manager's list +0x54 (the turn on the spot, the righting
      drop with its push-out probes; packed traffic archetypes typed 0x1280, `PoolPhysics::type_flags`), reset by the
      wreck and wipeout recoveries; vt+0x14 is its reset FUN_0030DF78 and vt+0x18 FUN_0030DFB0 the latch (GU-64 /
      GU-106 corrected). The hitch: owner +0x30 is zeroed by the owner constructor (0x59AD8C) and never written again
      (hitches, vtable 0x625450, constructor FUN_002641F8, are built only by traffic at 0x21E528 / 0x21E6F8 and stored
      at trailer +0x00), so FUN_0059AE78's FUN_002644F8 (0x59AF5C) and the owner update's FUN_002646B8 (0x59AFA8) never
      run for a racer; the traffic hitch is V-07's (`traffic_body::Hitch`). The manager reset FUN_0059BAD8 and the
      owner reset reach a player's watch only at a race (re)start, where the port builds the cars anew. Interims GU-140 (settled 2026-12-20).
- [x] V-09 Bikes/choppers physics and rider animation/ragdoll (started: the bike wheel's extra fore/aft probes
      along the round tyre profile are traced, vehicle-setup.md §2.8: the nearest of the five probes (remapped t)
      is the wheel's contact, the second contact is inert (DAT_00615BC0 = 0); the fall / recover state machine is
      traced (vehicle-physics.md); the bike wheels (whl_l0 / whl_l1 bones) and tyres (tire.ppf 88..97) are located
      (car-definition.md "Bikes"); the export now places a bike's two wheels at its `whl_front` / `whl_rear` nodes
      with the `biketires` tyre (GU-33 for the size). 2026-12-14: what keeps a two-wheeler upright is the bike arcade
      object FUN_00308F60 / FUN_00309070 (vehicle-arcade.md §6), which the arcade set-up builds for a two-wheeler in
      place of the vehCarSim one: its branch D springs the roll about the contact line toward a lean from the front
      steer angle and the filtered lateral acceleration. Ported with the whole update (the turn servo, the brake
      drift and burnout spin, Spin180 / Reverse180 and the brake wobble, the drift thrust, the balance, the wheelie
      and stoppie with their boost and the gmWL / nmWL distance, the air control, the reverse push) and its reset
      FUN_00308FE8 (`carsim::bike`, `Arcade::new_bike`), and the bike wheels' extra probes (`CarSim::extra_probes`);
      `Car::new` takes two tyres, so bikes now load and ride (`--car vp_ducati_999r_04`: upright to 241 km/h, leaning
      into a turn). Interims GU-141. 2026-12-14: the rider object is ported without its ragdoll (`rider.rs`, F-19's
      note: set-up, reset, pose machine, throw at the wreck / wipeout / tip-over, contact handler, both recoveries'
      reset, the draw). 2026-12-14: the cloth states 0x12..0x14 are ported: the writer of rider +0x184..+0x18C is
      FUN_002E91B0 (the model's stream-in, once rider +0x1B5 is set: with FUN_002E93C0 done it stores the three stream
      records of the rider record [profile +0x1214] +4, then restarts with no clip); `decal.pck` root +0x40 → 0x6805D88
      → the record list 0x6806120 (0xC0 bytes each), record i's +0 the model's stream record and +4 → three 0x7AA6C8
      records (block offsets ascending: slow / med / fast) of `rider.ppf` slot i (handle 0x3000000 + i, checked on
      records 0..69); FUN_002E5AC8 plays the block's clip at +0x20 when FUN_003B29A8 finds it streamed in
      (`packclip::read_cloth`, `Clips::with_cloth`, loaded by the rider set-up); a placeholder block's clip has no
      frames, so its state ends in the update that starts it (the frame step's last frame is −1). Left: the crash
      ragdoll FUN_002EA4C0 (FUN_00445780 from `tune/rider` posed from `rider_stand`, the fly / loop states
      0x15..0x28 and the ragdoll's contact branch of FUN_002E9D98; traced so far, 2026-12-14, below) and the fork
      bone M+0x2DA4 (car-definition.md "Other bone writers": FUN_002FD818 0x2FDE4C copies the first wheel part's
      +0x10; FUN_002DC910 builds a part, class 0x625438, per wheel record M+0x3824 / +0x3844 / +0x3828 / +0x3848 with
      a bone, and FUN_00263DC0 binds it: +4 the wrapper, +0x40 the wheel, +8 the bone's matrix, +0x48 = 1 / (bone row
      +0x18 · (wheel +0xF0 − bone +0x24)), type +0x4C = 1 when |row y| ≥ 0.5, else 2 for a wheel whose tyre +0x24 > 0
      with |wheel +0xF0 x| < 0.1, else 0; the update vt+0x10 FUN_00263F20: f = FUN_00268418(wheel) (`Wheel::height`)
      less min(wheel +0x10C · 0.05 · +0x154 / +0x114, +0x10C · 0.2) when positive; type 1: bone +0x1C = f · +0x48 + 1;
      types 0 / 2: bone +0x1C = f · +0x48 and +0x18 = sign · +0x44 when +0x44 > 0; type 2 then turns the bone's
      matrix about unit(wheel +0xF0 − bone +0x24) by −wheel +0x14C (FUN_0023F168) before FUN_0023E2B8 puts it in the
      instance's frame; FUN_002DC910's tail sets a two-wheeler's front wheel +0xFC = that axis when part 0 is type 2;
      no caller of vt+0x10 is found: not the car vtable 0x6252F0's slots, the car reset FUN_0025D978 (vt+0x0C, empty
      0x263C80, over +0x34), the HUD FUN_00271988 or the manager FUN_0059BAD8; the same parts are the cars'
      suspension arms, R-19's "no writer". Searched further 2026-12-14 (scratch/alldis.txt and the image's data):
      the only word holding 0x263F20 is the vtable slot 0x625448 (vtable 0x625438: +8 FUN_00263C28, +0xC 0x263C80,
      +0x10 FUN_00263F20), no other vtable copies it, and only the constructor FUN_00263BB0 (0x263BB8 / 0x263C2C)
      forms 0x625438; the parts are built only by FUN_002DC910 (bike vtable 0x627938 +0x20) and FUN_0025E6A8 (the
      shock / arm / shaft parts, FUN_00263C88) and held only at car +0x34 (count +0x30) and +0xF8..+0x11C; a
      register-flow scan of every `jalr` / indirect `jr` whose target is loaded from vt+0x10 finds none whose
      object comes from those fields, from a +0x34 element (indexed, unrolled or pointer-stepped) or from a
      thin wrapper taking the part as its argument. What touches the parts: FUN_00263F00 (from FUN_002C31F0 /
      FUN_002C2FF0) sets +0x44 = x · +0x48 + 1, car vt+0x60 FUN_00260EA8 shifts each part's +0x10 matrix by a
      translation, the reset calls vt+0x0C (empty) and the draw copies part 0's +0x10 to the fork. So the fork keeps
      its rest pose in the port; a live read (part 0 +0x10 over a bike ride in PCSX2) would settle whether anything
      updates it, but the emulator's menus cannot be driven from here. 2026-12-14: owner +0x48 is the Zone handling blend (abilities.md "Zone
      handling", `carsim::zone_handling`, exported as `ZoneHandling`; its reset FUN_002E1A88 runs in both
      recoveries, GU-64); the arcade blend FUN_002D8200 → FUN_0059D6E0 also blends Turn .. Wheelie (the port's
      `blend_tune` kept them stock); the neon shadow M+0x2DA0 and the handlebars M+0x2DAC are exported and posed
      (`car_bones::Bones::update`) (from R-18 2026-12-13: the `trythisathome` fire of a two-wheeler,
      FUN_002EFD98's fire branch, particles.md "Damaged-engine smoke": its fire / sparks / smoke at the rider's frame
      (owner +0x20 → FUN_002E9058), ported 2026-12-22, GU-190). The crash ragdoll, traced 2026-12-14 (not
      ported: its own articulated-body code is ~250 functions, 0x443E40..0x446958, 0x57C060..0x581F68 and the
      link / joint classes 0x1E6108..0x1EDB10; decompiles ghidra/out/rag1..3.c):
      - Start, FUN_002EA4C0 (from the rider update at an eject state 0xD..0x11's last frame, once per crash: rider
        +0x120 the ragdoll type from FUN_002E5898, +0x11C the instance): FUN_00445E58(DAT_00619310, type, 0x7FFF)
        takes an instance from the pool; the point = the type's icsOffset (+0x54..+0x5C) through the skeleton's
        world of bone [type +0x60] (rider +0xB0 → +8), moved by the world probe vt+0x68 (1.0, the point, rider
        +0x190 excluded, −1, −1, 1) when it hits; rider +0x190 gets the bike's rotation and that point;
        FUN_00444410 poses the links from the skeleton; collider +0x1F0 = 0; the root link's matrix is
        re-orthonormalised (identity when degenerate); FUN_004DEF50 binds it; instance vt+0x44(2.3); the velocity =
        (the playing clip's root translation at its last frame − at frame 0, FUN_00457BE0 / FUN_00458FD8) · 30 /
        (frames − 1, or frames with flag bit 0) (× 0.5 in step mode 1), x / z × bike +0x20 and y × +0x10, turned
        into the bike frame, plus the body's point velocity at the root (FUN_004DB650), y raised to ≥ 1, × the
        root link's mass → the impulse FUN_0057AC80; rider +0xC = (instance +4) +0x10, +0x1B8..+0x1C0 = (0, 1,
        0); the rider's sound +0x178 vt+0x28(FUN_00204878(DAT_006B50C0 + 0x14)) and vt+0x10.
      - The instance (FUN_00443E40): +0 the type, +4 the physics instance, +8 the matrix holder, +0x10 the
        articulated collider (0x210 bytes, FUN_0057D6A8: the car collider FUN_005788D0 with vtable 0x635388;
        +0x1B0 the body FUN_0057D100 (+0 joints, +4 per-link modes, +0x10 bound → link map, +0x14 links), +0x1B4
        the 0xB0-byte link states FUN_001E8E58, +0x1F0 on, +0x1F1 / +0x1F2 frozen, +499 the root is free,
        +0x204 15.0, +0x208 10, +0x20C 5), +0x14 the composite bound (`rider_ragdoll.bnd`), +0x18 / +0x1C a
        matrix per bound (current, previous: FUN_00445328).
      - Joints (FUN_00446958 from `rider.rag`, ragdoll.md): ball FUN_0057D2C0 (0x5C bytes, FUN_001E92F0; +0x3C /
        +0x4C the initOrient / centOrient quaternions FUN_002438E0), elbow FUN_0057D458 (0x44 bytes,
        FUN_001EA708; +0x3C / +0x40 two angles); both FUN_0057D588: the link's mode DAT_007080D0 (argument 11 = 1)
        else DAT_00708110; joint +0x1C = (2a)² of its float argument 3, +4..+0xC a vector, +0x14 / +0x18 two
        values, +0 the joint at argument 12 (≥ 0); which `.rag` fields feed them is FUN_00446958's, not read yet. The modes (static init FUN_0057E780): 0x708110 = {0x7080C8,
        0x7080D0, 0x7080D8, 0x7080F0 = FUN_005806B8(0.1, 0.2, 2, 3, 0, 0x7080E0)}, 0x708128 = {0x7080D0,
        0x7080E0}; FUN_0057DF68(1) switches every link to 0x708128 (frozen).
      - The step FUN_004449B8 (the instance update): the animated links' targets from the skeleton, then
        FUN_0057D930(dt): −9.8 · (body +8, 1.0) · dt when the root is free; a link whose parent is frozen
        (+0x88) is frozen through its mode's vt+0x14; with the root fixed and the link not frozen the joint's
        vt+0x34 drives it to the skeleton's target, else the joint's vt+0x10 (with its mode) steps it, its
        result summed into +0x1F8; FUN_0057DF68(0) at the end when +0x1F1 was set. Mode functions seen:
        FUN_0057E9A0 (a quaternion PD FUN_003A61C0(0.5, 1 / dt) on a frozen link, Δω capped at 20) and
        FUN_0057EC60 (a hinge-angle PD FUN_003A6100 when more than 0.1 off); then
        FUN_00444BB0 writes the link frames back and FUN_00444FD8 poses the skeleton from them (FUN_0058ECC8,
        FUN_00240FC8, FUN_0058C8B0).
      - Contacts: the collider's impulse entry FUN_0057E2B0 counts +0x1FC, adds |r × J|² to +0x1F8 and hands
        the impulse to the link of the struck bound (map +0x10) through its joint's vt+0x14, else the rigid
        FUN_0057ACD0; the force entry FUN_0057E610, the point velocity FUN_0057E1D8 (each axis clamped to ±20).
      - The rider with a ragdoll (FUN_002E5BC0's ragdoll branch): the instance's matrix from the body
        (vt+0x60 / vt+0x40), the collider's vt+0x20 update; with the root not free, +0x1B8 eased toward
        0x6BBC40 (FUN_002447F8(1.0, dt)) and the root link's y row toward +0x1B8 at 2.5 (re-orthonormalised);
        fly 0x15..0x19 → loop 0x24..0x28 (mode 2) at the last frame; 0x1A..0x1E → 0x1F..0x23 (mode 1) at the
        last frame once the root link's +0x40 and +0x4C vectors are both below √5. The drop FUN_002EADE0
        (FUN_00444E90, FUN_004440B8(0, 1), FUN_00444058(0), +0x11C = 0) runs in the reset.
      Traced 2026-12-14 (second pass) and ported as the game runs it (`ragdoll.rs`, ragdoll.md "In the game"):
      - What runs: FUN_002C5308 calls the rider's contact handler (vt+0x1C, only word 0x627A74) only while car vt+0x34
        reports no mode, and every throw comes with one (the wreck's 2, the wipeout's 8) that lasts until the recovery
        resets the rider (the drop). So the handler's ragdoll branch (0x2E9E2C..: DAT_006162BC = 1, never written;
        collider +0x1F0 = 1 and FUN_004440B8(inst, 1, 0) freeing the root, +0x1B8 = the contact normal when its y >
        0.5, then the tumble states 0x1A..0x1E) is not reached, the root stays held (+499 = 0; FUN_0057DC40 is its only
        writer, from FUN_004440B8), FUN_002E5BC0 takes FUN_00445188 / FUN_00444DC8 (the links driven to the
        skeleton) and not FUN_004449B8, and the collider's contact entry FUN_0057E2B0 applies nothing (+0x1F0 was
        cleared by FUN_002EA4C0, +499 is 0): the body is one rigid instance whose spin stays 0 (the launch is a
        linear impulse FUN_0057AC80, the damping of a zero spin is zero), turned only by the upright step.
      - The type (FUN_002E5898): rider +0x120 = FUN_00445780(DAT_00619310, `rider`, rider +0xBC); the skeleton
        posed by `rider/shared_anim/rider_stand` frame 0 with the root's position (FUN_00458C88(…, 1)), then
        FUN_00446570: each bound's composite matrix (the loader's: the link's rest frame, the joint's vt+0x20 =
        rest local (ball FUN_002406D8 of +0x4C, elbow FUN_0023F8B8 of +0x40 about x) after its parent's,
        FUN_001E90C0) becomes the record's 3 × 3 FUN_0023ECA8(child, the anchor's rest world) (translation 0) and
        then rec · the anchor's rest world; the record's members copy their rest locals; a linked joint's position
        +4..+0xC = the bound's rest position in its parent link's frame (vt+0x20), else in the world; type +0x30 =
        the skeleton's parent rotation (none here) · the ics bone's rest world ᵀ (FUN_0023EB30), +0x54 `icsOffset:`.
        Then the material: friction 0.5 and elasticity 0.05 (FUN_003A3240 / FUN_003A3248 on rider +0x124, bound
        vt+0x38) and instance +0x10 = 0x2000. Loader FUN_00446958's arguments: ball FUN_0057D2C0(angleLimit,
        (length + radius) / 2, radius, inertia, the bound's `flex:` or the global one, the global damping, body, link,
        bound, centOrient, initOrient, 0, `update: sim`, parent), elbow FUN_0057D458(angleLimit, centAngle,
        initAngle, then as the ball); the hotdog's centroid moves by (0, (length + radius) / 2, 0) (vt+0x20);
        the mode 0x7080D0 with `update: sim`, else 0x708110.
      - The holder (FUN_00444410(inst, skeleton, rider +0x190, 1, 1)): type +0x30 · the ics bone's world,
        re-orthonormalised (FUN_002416B0), less R · the composite's cg (0); FUN_004DA6A0 puts the instance in the
        level; the skeleton's root is re-parented to it (skeleton +0xC = holder, root local = world · holder⁻¹:
        the rest rotation, position 0). The probe before it (vt+0x68(1.0, ics point, rider +0x190, −1, −1, 1),
        result FUN_003A2F50: +0x10 a direction, +0x20 a distance) moves only rider +0x190, which FUN_00444410
        overwrites. The rider's tune (rider +4 = pack root +0x1C, tag 0x7A1DC0, from FUN_002E53E8's fifth argument
        through FUN_0059C558): +0x10 the launch's y scale (0.5 on the Ducati), +0x20 its x / z scale (1.0).
      - Each frame with the instance (FUN_002E5BC0 0x2E8580..): the instance's matrix from the body, the collider's
        vt+0x20; with the root held +0x1B8 approaches DAT_006BBC40 = (0, 1, 0) (FUN_002447F8(1.0, DAT_00618E20)) and
        the body's y row approaches +0x1B8 at 2.5 per second per component, then x = normalise(y × z), z =
        normalise(x × y), the position kept; a fly state at its last frame → its loop state (mode 2); the state clip
        alone is sampled (FUN_00457BE0, interpolated by the sub-frame when DAT_00616258 > 1), FUN_002E9150, posed
        with FUN_00458C88(…, 0) (the root's position not written); then the frame step; then, the root held,
        FUN_00445188 (each bound = rec · the bone's world · holder⁻¹) and FUN_00444DC8.
      - Joint solvers (vtables ball 0x6242D0, elbow 0x624290, base 0x624310; slots +0x10 the step via the mode,
        +0x14 an impulse, +0x18 the limit, +0x1C its set-up, +0x20 the rest frame after the parent's, +0x24 the
        rest local, +0x28 ω, +0x34 the drive to the skeleton's target) and the modes (0x7080C8 FUN_0057E9A0 /
        FUN_0057EC60 frozen PD, 0x7080D0 FUN_0057EF20 / FUN_0057F4A8 integrators, 0x7080D8 FUN_0057F8B0 /
        FUN_0057FBF0 cone / hinge limits, 0x7080E0 / 0x7080F0) are named, not ported (the free root never happens).
      Closed 2026-12-14 (live PCSX2 check pending: rider +0x11C → +0x10 +499 during a bike crash, and part 0 +0x10
      for the fork M+0x2DA4, both settled in GU-141 with their evidence):
      - FUN_002E5898's fill-in is the archetype's angular inertia, not a centre of mass: archetype vt+0x2C is
        0x5E4E40 (returns +0x24) in the DAMP vtable 0x634398 (and the PHYS one 0x6343E8), vt+0x40 FUN_004D92D8 sets
        +0x24 (each component raised to a twentieth of the largest, FUN_003A77A0) and its inverses +0x30. The
        archetype comes from FUN_004D9EE0, which loads `rider_ragdoll.bnd` (FUN_0047E058) and hands it to the `.phys`
        reader (FUN_004DA038 → FUN_004D8748 → FUN_004D8838 → vt+0x18 FUN_004D95B8 → FUN_004D9020 → FUN_004D8B20
        storing the bound at +0xC first), so with no `angInertia:` the load already takes the composite's vt+0x60
        FUN_004763E0 (density = mass ÷ the children's volumes; FUN_00476478 sums each hotdog's FUN_003A7A48 inertia and
        its parallel-axis term about the composite's cg) and the fill-in never finds it zero. Ported:
        `ragdoll::archetype_inertia` on the body. The holder's cg (bound +0x2C) is exactly 0: the composite
        constructor FUN_00475550 / FUN_0046B9D0 zeroes it, its reader FUN_00475838 sets it only from `cg:` or a
        non-zero `centroid:` (byte +6, FUN_0046BC48), the file has neither at the top, and FUN_00475E10 writes only
        the box and radius. GU-141's cg interim removed.
      - The collision flags: FUN_002E5898 writes archetype +0x10 (type) = 0x2000; no `IncludeFlags:`, so the
        include is FUN_004D8A70's DAT_00619ED8 = 0xFFFFFFFF (never written). The broad phase FUN_004E5118 pairs two
        instances when each include meets the other's type, and its callback FUN_004E9D98 filters nothing more. Every
        other archetype includes 0x2000 (the props' packed 0x315C / 0x311C / all, traffic's all / 0xFFFFFFBF, the
        city's all, the cars' FUN_004D8F48 default all; FUN_004D8EF0 clears only 0x40 / 0x80 elsewhere) but an
        eliminated Last Man Out car (0x800). Ported: `ragdoll::rider_groups` (all but `GROUP_GHOST`, its own bike
        included) and the ragdoll as a frozen prop's mover. GU-141's group interim removed.
- [x] V-10 Performance upgrades affecting physics (engine, tyres, nitrous, suspension, etc.) (2026-12-08: a carcfg
      whose blend level +0xDD stays −1 (the player's; every shipped opponent sets `ModValue`) is tuned per part by
      FUN_002E2300: the pack's `vehMods` rows (root +0xC8, now exported as `Mods`) turn the levels +0x52..+0x5E into
      per-stat percentages that lerp named stock / max tune fields (`carsim::upgrade`, `CarPhysics::load_upgraded`,
      vehicle-physics.md "Performance upgrades"); the player car loads its carcfg's levels. The earlier finding that
      the levels had no physics reader is superseded (FUN_002E2300 reads them as blocks from +0x52); GU-85 closed)
- [x] V-11 All ~90 player vehicles drivable (cars, SUVs, bikes, choppers) incl. DUB editions (partial: batch test
      (`scratch`-style run of every `vp_*.dat`: export, then 2 s full throttle from the Atlanta garage spawn):
      94 player vehicles; 79 drive with carsim (e.g. Viper 94 km/h, Zonda 116 km/h after 2 s); the 15 two-wheelers
      (Aprilia, Ducatis, Ninja, choppers incl. the WCC and DUB ones, the KWZ cop bike) do not start: the export finds
      no 4-tyre layout and bikes are not ported (V-09). With the traced CG pivot and moment reference (GU-16) the
      S7, Hummer and Yukon drive through; the G35, Viper and Fleetline catch the wall end at x ≈ 310, z ≈ 156 near
      that spawn (the drive is sensitive to small heading changes)) (closed 2026-12-14: rerun of all 94 `vp_*` with
      bikes ported (V-09), 2 s full throttle from the Atlanta midnight garage spawn with traffic: every vehicle loads
      and drives; the 79 four-wheelers reach 64..130 km/h (the Hummer and Monte Carlo 60 km/h at 1.5 s, then stop on
      the wall end at z ≈ 157 as above), the 15 two-wheelers 97..111 km/h upright. Three of them (`vp_cuevito_99`,
      `vp_delegance_03`, `vp_wcc_cfl_03`) had exported with no tyres: the tool found a bike's wheels by the record
      names `whl_front` / `whl_rear`, which those models name `wheel_front`, `whl0` or not at all. The game's wheel
      creation FUN_002DC5B8 takes them from the vehicle model object (pack root +0x08): +0x3814 the wheel count (2),
      +0x3824 whl0 (front) and +0x3828 whl2 (rear), each record's +0x10..+0x18 the centre (wheel +0xF0) and +0x14
      the wheel's +0x10C; `CarDefinition.FindBikeWheels` now reads those (the named records sat up to 0.3 mm off them,
      e.g. the Aprilia's front y 0.2865 vs 0.2862), and the data test asserts 79 cars + 15 two-wheelers)

## 9. World (`W`)

- [x] W-01 City loading per city/time/weather; switching at runtime (free roam: hotkeys reload the variant's glTF,
      environment and, when driving, collision; ~1.2 s synchronous load. Garage/race flows come with G/C items)
      Fixed defect (found by T-05): Tokyo dawn/dusk rendered 3,071 materials untextured because the export used
      their own 5.9 MB `.ppf` packs; Level_Load (0x1A8E70) always streams `<city>_midnight_<weather>.ppf` as
      pack 123 (FUN_0042E8D8 → FUN_0042CC80), and the export now does too (6,962 textured / 30 untextured)
- [x] W-02 City streaming while driving (resident + streamed sections, texture streaming from `.ppf`) (closed
      2026-12-13, loading.md "Streaming in the game": the city has no streamed sections, only texture levels stream,
      through a generic pager that exists for the PS2's 32 MB and the DVD. Decided not to emulate it: the port keeps
      the whole city resident with every texture level, and the designed distance rule, the thumbnail switch, is
      ported (GU-111); the pager's pop-in is a hardware latency, not a rule. P-07 is the user's decision.)
- [x] W-03 Day/night cycle or per-race fixed time; weather states (closed 2026-12-07: per-race fixed time. The world
      is one `<city>_<time>_<weather>` pack set (overview.md): the time and weather live in the session's race set-up
      (+0x04 / +0x08, from the `.rinf` reader FUN_004BE178 or the `.locinf` record FUN_004BE370), and changing them is
      a world reload (LoadRace's FUN_001A6798 compares the requested city / time / weather with the loaded ones),
      so the lighting does not change during play. `--race` now loads the world its `.rinf` names
      (`mc3_assets::race::parse_world`, `race_world_scene`; e.g. `atl_autox_med_iceturn_race01` → atlanta_dawn_clear),
      Next Race its `.locinf` variant, and the console's `city` / `time` / `weather` switch worlds. The weather's
      effects (rain, wet roads) are R-16, the per-variant fog / sky F-35)
- [x] W-04 Props (race props, destructibles, garage props) placed and interactive (done 2026-12-14: city libraries placed
      and drawn (F-22). Prop physics read (city.md "Prop physics", `PropPhysics`, `mc3::props`): each library prop
      with an archetype (classes 9 / 10 / 19 / 23: furniture, lights, poles, trees, signs; 4,549 in Atlanta midnight)
      is a static body until a contact pair's impulse passes K · √mass, then dynamic with the archetype's mass and
      inertia about its CG point and its capsule / box / hull / composite bound (GU-30, resolved), and its render
      instance follows the body. Open:
      - the prop sounds (city.md "Prop sounds"): the activation sound is ported (2026-12-07: the record's +0x1C name
        is bound after the fixup by FUN_003971F8 → FUN_00390498 to the loaded bank sound, `Impacts_1` / `_2` loaded at
        boot; `PropPhysics.ReadSounds` → the archetype JSON's `sounds`, `Props::take_sounds`,
        `GameAudio::play_prop`, one voice per type in group 5 `Impacts`). The second record's contact sound is
        ported too (`Props::contact_sounds`: the pair's summed impulse past the record's threshold, not against a car,
        TypeFlags 8 the player / 4 the AI, opponent-ai.md). Settled props freeze and go back to inactive as the game's
        sleep objects do (`Props::pre_step`, GU-78), so a second hit activates them again. The break parts are ported (2026-12-07, city.md "Break parts"): the tool exports each body's parts
        (`PropPart`: the part's archetype from instance +0x14 entry +0x04 and the offset *(type +0x58)[j] +0x04, zero
        in all 2,340 part entries of the 36 libraries) and draws each as the city instance `#prop<c>.<i>~<j>@`, and
        `Props::break_parts` (after the post-solve contact sounds) replaces an active prop with a contact list by its
        parts: the list's impulse and torque applied once more, the parts dynamic at the parent's matrix × offset
        with v + ω × (origin − com) and ω, the parent removed and hidden, the parts shown (the `gHPR` / `nHPR`
        statistics wait for the recorder, X-13);
      - the race bangers from `.rac`: placed and drawn (race.md "Race props", `Game::load_bangers`, the tool's
        `props/<pack>.glb` exports), lit ones glow; the five names that are city library types (`d_prop_fwy_trailer_01x`, …) are placed from the
        library's first instance of the type (`prop::library_instance`; the export now also draws library classes 5 /
        11 / 15 / 20 / 24, whose matrices FUN_00392D48's vtables give); the library bodies now include classes 11 / 24
        (their collision sub-object vtables 0x62C6A8 / 0x62C7B8 have 9 / 10 / 23's callbacks); the race props now have
        bodies (kinds 5 / 6 static through vt+0x5C FUN_00390A08, 9 / 10 inactive through FUN_00388230; race.md "Race
        props"); the library's classes 5 / 20 are static bodies like
        19 (the same vt+0x5C FUN_00390A08); resolved 2026-12-07: the class 5 – 8 / 19 – 22 contact effects
        (FUN_003911F0) do nothing on the disc, since no such instance's type has an effects object (+0x5C; city.md
        "Prop effects"); open: the effects objects of the class 9 / 10 types (152 library types, the race flares and
        snowman) at activation (FUN_00388FB0: camera shake, fragments FUN_001D5410, the slot-3 voice, the lit spray,
        the entries' FUN_0038A0B8), which wait for the fragment / particle drawing (R-18; 2026-12-13: the fragments are
        `Sparks::scatter` / `Sparks::emit`, drawable now: FUN_00388FB0's at 0x389310 and FUN_001D4ED0's at 0x38B184 /
        0x38E924 / 0x391588 need only the effects objects loaded), and the class 1 / 2 users
        (FUN_0038D9C0 / FUN_0038E050, not traced); resolved: the R* logos (kind 13) are disabled outside career (FUN_00397CB8, race.md "R* logos"); the engine
        places them in career and collects them (G-05, GU-105);
        resolved: class 15 has no bodies (its vt+0x5C, like 1 / 2 / 16's, is FUN_0038D8C0, which only clears the
        enabled bit and unfiles the prop (FUN_0038D040), no level object; and none of the 60,489 class 1 / 2 / 15 /
        16 library instances has an archetype); the race props' lights now go into the light grid
        (FUN_00259608 at the cell's head, `LightGrid::add`), so they light the cars' rig and paint;
      - the garage libraries (`_garage_props`: they load with `:props` (Atlanta: 12 class-1 parts, the garage
        interior beside the garage door); drawn in the garage in place of the street props, C-01);
      - resolved 2026-12-07: the single-prop packs without a mesh are the 9 variants of
        `a_prop_race_med_twister_r02_x` (type +0xB4 = 0, no lights), which no race places (`a_prop_race_cone_01x`'s
        type is named as its pack, so the old note was wrong). Over all 238 banger names in the `.rac` files, every
        one resolves to an exported part or a city library instance except `d_prop_race_fire_01x`
        (`detroit_cruise_easy_cruise_accidentscene`) and `s_prop_race_easy_dt_r02_x` (`sd_circuit_easy_downtowncross_race02`),
        whose packs are not in the data (the game's FUN_003939B0 would hang on them); neither race is named in any
        string table (`mcloadstrings` lists the playable ones), so both are unused, and the engine warns and skips
        them
      - traced 2026-12-14 (not ported; the item's remaining work): the activation's effects (FUN_00388FB0, after the
        state / timer set-up FUN_003887D8 / FUN_0038EB58, state +0x2F = 1, +0x2C = DAT_0070E524 · 30), each gated by
        the effects object's flags +0x8C: bit 1 the camera shake FUN_001C2430(0.2, 4, 30000, the prop matrix, 7, −1,
        0) (the explosion pool DAT_006145C8, abilities.md); bit 0 the main entry's (+0x88) fragments FUN_001D5410
        (life +0x50, floor the matrix's y, size entry vt+0x48, count +0x188, from +0x178 through the matrix, velocity
        +0x64, spread +0x70, colours (1, 1, 1, 1) → (1, 1, 1, 0)) and the slot-3 voice FUN_0038E968 at that point; a
        type with +0x60 (only `a_prop_breakwin_02x`) takes a DAT_006145F8 object (FUN_001C2E68 / FUN_001C3290) at
        matrix · +0x60 with the striking body's velocity × 0.8 (+0x44 = 1.5), none without a contact list (0.5), or
        a radial push (17 · (1 − d / 20) away from a type-0xB object, +0x44 = 5) when the other side's bound type
        +4 is 0x0E; bit 4 the main entry as a paper spray FUN_001F1780(DAT_00614638 +0x38, count +0x188) at +0x178
        through the matrix, its colour from the object light rig (FUN_002A68F0 / FUN_002A69E0 / FUN_00258750: 0.15
        of each of three lights + 0.4 of the fourth) and, with entry +0x162 set, the contact velocity added to the
        entry's +0x64 for the call. Then every entry i < +0x84 runs FUN_0038A0B8(1.0, prop, i) (velocity likewise
        added when +0x162): its frame is the prop matrix when +0x160 is set, else the identity at the instance's
        packed position (+0x62 · 0.01 − 200, +0x64, +0x68); count = +0x188 (× the hit when +0x164) through
        FUN_00397250; the slot-3 voice at +0x178 through the frame; with +0x163 the colours +0xB0 / +0xC0 tinted
        by the two nearest point lights (FUN_00258B90: (1 − d² / range²) · +0x88 · 0.02 each, the ambient +0xE0
        first, clamped, then lifted toward 1 by the floor +0x16C) for the call; flags bit 2 sets the shared pool's
        (FUN_003971D8) +0x34 around FUN_001F4288(pool, from, count, frame, entry) (particles.md "Spawn"). The class
        1 / 2 users are slots of all 20 prop class vtables (0x62C2A4.. / 0x62CC34..: FUN_0038E050 and
        FUN_0038E720; FUN_0038D9C0 in 11 of them and from FUN_00387F18 / FUN_00390A08): FUN_0038E050 is
        FUN_0038A0B8's loop for the class 1 / 2 types (every entry through FUN_001F4288 at the instance matrix, lit
        the same way, with the voice); FUN_0038D9C0 drives the type's light / glow objects (+0x44 → +4, the
        DAT_00614640 flare pool FUN_001D00D8 / FUN_001D0140 / FUN_001D0E48 per light point vt+0x2C / vt+0x30 / vt+0x58,
        added within the pool's +0x30 of view 0 when FUN_0039C9C0 / FUN_0039E8E0 pass (not traced), all released
        beyond it) and, while DAT_00619B10 +0x50 is 1, a hit at ≥ (+0x44) +0xC mph (speed × 2.2369) within the
        sound object's +0x54 in x / z places and plays it (FUN_0044BD40 / FUN_0044A868, vt+0x10).
      - ported 2026-12-14 (`propfx.rs`, `particles::SharedPool`, `mc3_assets::prop::Effects`): the effects objects are
        read from the packs (type +0x5C: entries +0x64.., count +0x84, main +0x88, flags +0x8C; each entry a `ptx`
        block plus +0x160..+0x188, city.md "Prop effects"; 157 types in the four cities' libraries), bound to the
        library bodies by (class, index) with the instance's packed origin and to the race props by banger. The
        activation runs bit 0 (the main entry's sparks through `Sparks::scatter` and the slot-3 voice), bit 4 (the
        paper spray into the roadside debris' paper system, coloured by the object rig) and every entry through
        FUN_0038A0B8 (frame, count through FUN_00397250, the lit tint, the settle flag) into the shared pool
        DAT_00617F6C (FUN_001F2FE0's 256-record ring: spawn FUN_001F3D10, the frame turn FUN_001F4288, the update
        FUN_001F3800 with its settling on the vehicle list's cars, the two draw lists of FUN_001F3170 on the shared
        sheet's 8 × 8 tiles, particles.md "Shared particle pool"). Each frame the props FUN_0038CEF0 follows run their
        vt+0x44's effects: the +0x170 entries (FUN_0038A028 / FUN_0038E050 with its 1.4 light factor and the matrix
        frame; the fountains, steam, fires and race flares), FUN_0038AD30's sparks, and for an activated class 9..
        prop FUN_00387F18's tail (the +0x161 entries until their +0x184 seconds pass, then FUN_0038E9D8 stops the
        voice; FUN_0038A838's paper; FUN_0038AD98's sparks along the body's travel). Interims in GU-142. Flag bit 1
        (FUN_001C2430's type-7 explosion-pool object) moved to F-17 with its trace (2026-12-14): it needs the
        explosion pool's draw and the blast sphere's force contacts, both F-17's / Pulse's.
      - ported 2026-12-14 (city.md "FUN_0038D9C0's own parts"; `propfx::voices`): the slot-4 whoosh-by (group 13
        `Prop Whoosh Bys`, one local player, within the voice's near distance in x / z, the player's speed in mph at
        least the record's +0x0C) and the slot-2 ambient voice (FUN_0038EA20, group 5), heard from the first local
        player's car (FUN_0051B808), one voice per type.
      - ported 2026-12-14 (`breakwin.rs`, `mc3_assets::prop::library_windows`, `mc3de propwindows`): the breakable
        window's DAT_006145F8 objects. The exporter decodes the engine texture object (FUN_0052C838's layout, shared
        with the Flash bitmaps as `EngineTexture`) at the type's +0x60 → +0x30 (`a_prop_window`: Atlanta / Detroit /
        San Diego a 64 × 64 PSMT4 pane with a 2-texel black frame and glass of alpha 0x24, Tokyo its own) as
        `<library>_window.png`; the engine places a window per placed instance (the prop's matrix + 1.5 m), draws the
        pane (sphere in view at depth ≤ 220, not occluded; ATST GEQUAL AREF 100, AFAIL RGB only, fogged, z written),
        and on the activation (FUN_00388FB0's +0x60 part: velocity × 0.8 and the contact point in the window's frame,
        radius 1.5) shatters it with the windows' own LCG DAT_0068B9A8 (seeded 1 at 0x1C66C8, stepped once a draw)
        into 168 shards in one of four slots, draws them for 3 s (both passes, blend preset 7 = Cs + Cd for the
        second) and bursts `ambientWindowGlass` (96, `fx_ambient_glass`) from the manager's emitter. The window's
        archetype (kind 3, +0x92 = 1) is handed back inactive after each activation (FUN_003889D0, `Props::hand_back`),
        so a car drives through, re-shattering it each step it touches the pane. Interims in GU-142.
      - ported 2026-12-14 (`lighttrail.rs`, `mc3_render::trails`): the light trails, pool DAT_00614640 (city.md
        "Light trails"): the lights of `hasleds` types take one of 32 trails when seen (FUN_0038D9C0), queue their
        point each frame, the listed props' trails are swept with the collection (FUN_00392190), the points fade
        (FUN_001D0190 / FUN_001D2000, reset on a camera cut), and the view draw (one local player) turns the queue
        into head points with their copies into the 64 × 64 `led` target and draws each busy trail as an additive
        strip (FUN_001D0420 / FUN_001D0878 / FUN_001D0EA0). Interims in GU-142.
      - ported 2026-12-14 (`propanim.rs`, `PropGlows::animate`): the class 15..28 loop of FUN_00392190 (0x392378,
        the range gate from the first player's car) and the animation objects' state-0 tracks (the cranes, gas and
        Coke signs, buoys, the San Diego rides; city.md "Prop animation"): FUN_0038FA30 with the track evaluator
        FUN_00394C68 moves the city instances, the lights' glows and their light trails. Interims in GU-142.
      - ported 2026-12-14 (city.md "Prop states", roadgraph.md "Traffic signals", race.md "Garage doors";
        `propanim.rs`, `PropGlows::bind_signals` / `set_signal` / `set_state`, `CityTraffic::take_signal_sets` /
        `bridges`, `Triggers::add_garage_door`): FUN_0038D730's states after 0 and the animation voices. The signals'
        props are found at the load (FUN_00392620: 391 of 391 in Detroit) and every FUN_00507EC0 sets theirs (green 4,
        amber 3, red 2, red-hold 5, with reset): the traffic lights' lamps (the type's light records +0x54, FUN_00397140
        / FUN_00259B60), the crossing gates' arms and lamps and the drawbridges' tracks, a running object continuing
        from its current key on the new track (FUN_00394E68); the drawbridge hold FUN_00507AF8 keeps a controller's
        lights while a car is on a bridge. The garage doors (FUN_003D2CF0's FUN_003EFF68 circle and event: open on
        entering 20 m, close 10 s later once the car is 20 m off) with their FUN_003F0178 line (its fire, the garage
        entry / city change, is G-01's). Each animation object's voice (+0x44: near 50, far 200, group 5) plays the
        state's `bank:sound` from the base origin, follows the moving origin and stops at an unlooped end (a crossing
        gate's flagged sound plays on). Interims in GU-142.
- [x] W-05 Trains/trams moving on tracks (incl. render interpolation of the train cars between physics steps, GU-22):
      the trains run at the game's 60 Hz step (trains.md, `trains.rs`), and each car's draw matrix is now blended
      between its previous and current step by the step accumulator (position lerped, rotation slerped)
- [x] W-06 Ambient life: peds, creatures, ambient wind/fx (done 2026-12-14: the pedestrians are AI-05 / F-21 (done); the
      creatures are never loaded (F-21: `tune/creature` has no reader); the wind is the rain's (R-16, `mc3::rain`),
      the cars' wind sound (A-05) and the paper debris (GU-25). 2026-12-14: the city walla (audio.md "City walla":
      the ambience streams by map colour, speed fade and tunnel lists while the radio is off) is ported, `mc3::walla`,
      interims GU-143. The race files' `numSounds` emitters (five Detroit races' `FountainAudio`) are built but never
      sound: their only start is trigger event kind 53, which no shipped race uses, and their update has no caller
      (race.md "Race sound emitters"); the `Ambient_<letter>` banks are the traffic cars' sounds (traffic.md
      "Traffic sounds", ported))

## 10. AI (`AI`)

- [x] AI-01 Road network/navigation from `.graph`/`.ait`/`.aib`: the `<city>_city.aib` road graph is decoded and drives
      the engine's navigation (`mc3_assets::roadgraph`: curves, lanes, signals, routing and `plan_route`, the nearest-edge
      search; used by the traffic (AI-02), the trains and the route planner); the `.ait` files are the reflector and
      trash rails (reflectors.md, particles.md, ported); `<city>.graph` is the pedestrian sidewalk graph (vertex /
      normal arrays, 491 `GraphNode` polygons of type sidewalk / corner / alcove / wall with their `Connection` edges
      and one user float each in Atlanta) and goes with the pedestrians (AI-05; its reader is not located: the keyword
      strings at 0x6672C4.. have no direct references). Remaining road-graph fields: F-38
- [x] AI-02 Traffic spawning, density, lane following, reactions (done 2026-12-13; traced (traffic.md) and ported
      in `mc3::traffic`: pools per density row with each `.vehicle` `SpeedCoeff`, the road area from the name prefix,
      the area-weighted pool pick, edge placement (flags, kinds 4 / 5, 0.08 cars per metre, positions every 10 m,
      50 m clearance), the car start (2 mph, ±5 m/s per slot), the next edge by free capacity, cruise to the edge
      speed (6 / −4 mph/s, 100 mph cap), stops at held vertices, braking −v² / 2g with the 3 m margin, edge advance;
      the signal cycle (FUN_005073F8) holds the stop vertices; the car pose (2026-12-07, traffic.md "Car pose": the
      wheel phase +0x14C, the steer index +0x150 from the drive steps, the body lean and the wheel spin / steer
      within 75 m of view depth; the lane change's step takes the trailing heading too). lane changes ported (traffic.md "Lane changes": decision, clearance, transition curve); traffic against traffic
      (FUN_002297B8 from the braking step) is ported 2026-12-13 (traffic.md "Traffic against traffic": the bound pair
      test, the obstacle made physical, the braking skipped; `traffic_touch`, `traffic_body::bounds_touch`); the same
      test with a race's controlled ambient as the obstacle is GU-119; the update levels and every view test take one
      view per local player (2026-12-13, traffic.md "Views": FUN_00519900 → FUN_00502CC0 with the local player
      count, the levels' minimum distance, the scan's per-view highway flag, the full rebuild's circle 0, FUN_0021BC88's
      per-view counts and per-position test, the despawn outside every view; `TrafficView`); FUN_002251B0 (the obstacle test) is
      ported in `obstacle_brake`, and GU-38 is closed)
      (2026-12-07: the races' controlled ambients (16,660 scripted traffic cars: parked, wrecked with hazards, on fire,
      or driving node paths) are traced and parsed, race.md "Controlled ambients", `race::ControlledAmbient`; their
      placement, triggers, slot state machine FUN_00230330 / FUN_00230610, path drive and hand-over to the road traffic
      are ported, GU-72, closed; 2026-12-13: their look-ahead towards the path cursor's node, traffic.md)
- [x] AI-03 Opponent racers: racing lines, checkpoints, shortcuts, rubber-banding, difficulty (closed 2026-12-07;
      the career and custom-race parts of the difficulty key are re-homed to X-13 and G-06)
      (progress: the race's `Opponent` entries spawn on the grid as car-sim cars with their own models and are
      driven by the ported AI driver toward the checkpoints, opponent-ai.md, GU-54; rubber band ported; the
      behaviours, waypoint window and navigator are traced in outline (opponent-ai.md); the route walk, planner and
      window are ported; the corridor (FUN_004097B8 cells, FUN_005A9260 / FUN_005A93F8 / FUN_005A8F70 lookups) is
      ported in `corridor.rs` and drives through the spline plan FUN_005B55F8 (`spline.rs`, see the opponents item
      above); intersection waypoints take the
      direction (1, 0): road +0x10 / +0x14, copied by FUN_00419DC8 / FUN_0040F210, is set to (1, 0) by the road
      constructor FUN_00504090 and never read from the file (FUN_005042F8), resolved 2026-12-07) (difficulty
      presets ported 2026-12-07, opponent-ai.md "Difficulty presets": the race start's checkpoint mediator applies
      `definitions.rubberbanding`'s `FillerRaces` preset, keyed by the player car's `AiCORangeStart`, over every AI
      racer's rubber band and the race's lead offset tables, `mc3::difficulty`; the career keys and flows and its
      dynamic difficulty (mediator vt+0x34) moved to X-13, the custom race's upgrade level in the key to G-06; the
      outside-traffic penalty FUN_003FB4B0 is ported 2026-12-07, `RubberBand::outside_traffic`)
- [x] AI-04 Cops: pursuit, roadblocks, busted/escape logic (2026-12-06: the pursuit is ported, `mc3::cop`, GU-63;
      roadblocks do not exist in single player: the only trace is the speech event 0x2B (`cop_barricade`), and no
      FUN_001A4660 call in the exe raises it (every call's event id read, the three register cases are 0, 11 and 22);
      busted: the racer's arrested flag +1 has no single-player writer (GU-60); escape: a pursuit ends by the give-up
      FUN_00411520 (with `loses_player` beyond 300 m), ported, and the `lose_the_cops` race type (16) has no shipped
      `.rac` file (the shipped types: cp_ordered 426, hookman_cruise 113, tag 91, paint 72, capture_the_flag 71,
      follow 40, cp_unordered 40, frenzy 36, ordered_track 12, autocross 12, roam 9, bomb_tag 3))
- [x] AI-05 Peds: walking, dodging cars (done 2026-12-13: the walk along the walk mesh, the avoidance with its update
      slices, and the reactions to the players' cars (alerts, dives, fences, alcoves, pancakes, the stopped-car look,
      the dive's speech) are traced and ported, peds.md "Walking" / "Avoidance" / "Update slices" / "Reactions";
      `mc3::peds`; the remaining modelling interims are GU-118)
- [x] AI-06 GPS/route finder for the HUD map and in-world arrows: the PS2 game has no GPS route (hud.md "No GPS
      route"); the road-graph route planner (FUN_00505B48, ported as `RoadGraph::plan_route`) is reached only from the
      opponent AI (0x40EE0C / 0x40EE40 / 0x412E6C) and the network random-race set-up FUN_003D3A68 (session +0x108,
      0x3D3EB8); the in-world arrows are the race checkpoints' `Arrow e n` data (race.md, G-03), and the
      `.hudturningindicator` files are never read

## 11. Gameplay (`G`)

- [x] G-01 Free roam (cruise) in each city (closed 2026-12-22, last paragraph; 2026-12-06: free roam is the `RaceType roam` (type 0) races
      `tune/race/<city>/cruise/easy/*_cruise_race01.rac`; FUN_00402700 gives roam no special path class (only types
      10 / 11, 15 and 20 and the session +0x48 flag do), so their racers and cops take the ordinary paths, which the
      port runs: `--race atl_cruise_easy_cruise_race01` starts with the seven crew cars parked round the player (empty
      routes: no window, no goal), `sd_cruise_easy_cruise_race01` with a watching cop and a patrolling one (state 3 /
      behaviour 4: with the cruise speed fixed to the floor +0xE8 (2026-12-06; it was taken as the scale, a 945 m/s
      target) it drives its lane at 45 mph, then takes the 90° turn at (632, 247) at that flat speed — the floor
      skips the corner speed — and runs wide into the kerb at (622, 217): driver / physics parity, AI-03). Open: the cruise race
      offers (`careercruise.race`, career X-13), the `FollowMaxDistance` / `FollowCountdown` follow races, peds
      (AI-05), the roam race class's own vtable behaviour, the garage lines' fire (race.md "Garage doors":
      FUN_003F0328, entering the city's garage or moving to another city; 2026-12-14: ported (the career's garage
      entry during the cruise, its move to another city with `Changing_City`, the roam race's reload in the new city;
      2026-12-14: the garage outside the career and the slots' +0xDE for the other cities' lines, GU-144));
      the port's free roam without a `.rac` pauses as race type 0, state 0, a
      port-only mode: the game always runs a roam race (GU-68)
      (2026-12-18: San Diego rival challenges, race.md "Native rival checks". Follow made and
      lost, cancellation, new challenge and both arrival orders checked with control positioning
      and a separate test pairing for rival-first. Carlos could stop before the
      Freeway Haul beacon near XZ (−270, −837): fixed 2026-12-22, below.)
      (2026-12-17: career cruise map destinations and HUD guidance, GU-166, frontend.md)
      (2026-12-22, closed: the PS2's own hookman driver, run live, does not stop there (opponent-ai.md "A race to the
      start that stops"). Two port errors: the chase plan lacked FUN_00506800's two added roads (it also served the cops
      and the flag and user racers), and racers outside the checkpoint races had an endless lead, so the rubber band held rivals at about
      19.6 m/s. Carlos now reaches the start,
      at 33..50 m/s over the last 360 m. The other points left open above: the offers are X-13's, the
      follow races are the career rivals (race.md "Native rival checks"), the peds AI-05's, and the roam class has no
      behaviour of its own (race.md: its overrides only call the base). Each city's roam race driven for 12 s:
      crews parked, traffic, map and HUD; Detroit's and San Diego's patrolling cops at 18..20 m/s.)
- [x] G-02 Race types: ordered, unordered, circuit, autocross, frenzy, tournaments, club races, track races,
      side quests, capture the flag (the race splashes each type queues, hud.md "Splashes": cop race 5..7 with the
      translated-text class, 22 `hud_brought_cops_and_lost`, the result's elimination 27 / `hud_arrested` branches,
      flags 18..20 / 25 / 26, hookman 14 / 16 / 17, target time 4; GU-61), tag (type 13, 91 shipped races: its class's race +0x12DC / +0x12C4 also feed
      the HUD clock's value, hud.md "Race timer and clock", and the map's checkpoint icons, which it hides while
      +0x12C4 is not −1) (and any others found in F-70; the race classes by type are mapped, race.md
      "Race classes"; frenzy is traced and ported, race.md "Frenzy", `mc3::frenzy`, 2026-12-06, GU-66; autocross too,
      race.md "Autocross", `mc3::autocross`, 2026-12-06, GU-67; tag too, race.md "Tag", `mc3::tag`, 2026-12-14, with
      its clock, points, map icon / border, it message, bump hand-on and `ctf_flag` world icon, GU-145; capture the flag / trial / bomb tag
      traced, race.md "Capture the flag, trial and bomb tag", and its rules and world icons ported, `mc3::ctf`, 2026-12-14, GU-146;
      paint traced and ported, race.md "Paint", `mc3::paint`, 2026-12-14, with its teams (FUN_00519B78 /
      FUN_00401D70), looks, blink, end, splashes, arrow / cops' point and drop counter, GU-147). Done: the start countdown and the pre-race burnout mode (car +0x15C bit 0, FUN_002DDBD8 ramping car +0x150 by
      car-tune +0xAC · dt; vehicle-arcade.md §2.1 / §5) are ported (X-12 / GU-45, d65e9e7), with the arcade branches
      that read it (A1 burnout yaw, G burnout wobble, the A2 / A3 / C / F burnout gates, `Arcade::burnout`; E, the
      wheelie, with V-05); the race starts' rewrites of reset point 0 (GU-19): FUN_003D49D0's `PlayerPosDir` (the
      race's start, `spawn_point`'s `race_start`) and FUN_003DFA68's (the career cruise's base race, `cruise_base`)
      are ported; FUN_003D3A68's (0x3D43D4) is the user race's set-up (FUN_003E9FF0 calls it only with session
      +0x48: the race editor's working copy 0x6C2D08 and its packed checkpoints DAT_006C2D20), so it moves to G-07.
      Closed 2026-12-14: find_hook's point FUN_003E8050 is ported (the followed hookman car, the raced car's start
      beacon; the map waypoint and the named start are the career map screen's, U-04); capture the flag's flag modes
      and team sessions and tag's team sessions are ported (GU-145, GU-146); the three-team ranking (FUN_003DBD20's
      team places +0x5C0 + 0x30·team, teams 1 and 2 by +0x5C4) has no reader (the only uses of race +0x5C0.. are the
      constructor 0x3D1F50, the destructor 0x3D26B0, the reset 0x3DEBCC, the place pass itself and the score add
      0x3DD098; no load at +0x5F0 / +0x620), so it has nothing to show; destroy (17, eliminations +0x1300) and
      lose_the_cops (16, its splashes 5..7 and 22) have no shipped race (race.md "Race classes"), the arrested
      branch needs racer +1, which no single-player code sets (GU-60), and splash 4 (`splash_target_time`) has no
      queue call (none of the 42 FUN_00296758 calls passes index 4); tournaments, club races and side quests are
      career events running the types above (G-04). Live checks stay in GU-145 / GU-146 / GU-147.
      Earlier notes: the cop relocation point vt+0xF0 (V-05, GU-63) of find_hook FUN_003E8050 (capture_the_flag / trial /
      bomb_tag FUN_003E43D0, tag FUN_003CFFF0 and paint FUN_003EC7F0 are ported with their classes); destroy's
      eliminations, race +0x1300, which FUN_003E0808 skips (destroy and lose_the_cops have no shipped race, race.md
      "Race classes", 2026-12-14: nothing to port against) (the local map's checkpoint icons for tag, while race +0x12C4 is −1, and paint,
      FUN_00282610, GU-57); team sessions (DAT_00619B10 +0x24: the local map's TeamRed / TeamBlue racer icons,
      the three-team ranking +0x5C4; GU-56, GU-60) (from G-10, 2026-12-08: the bump transfer of tag's "it" and capture
      the flag's carrier through the holder's +0x31 / +0x34, abilities.md "Bump transfer": FUN_002DBAC0 from the
      contact handler → race vt+0xAC, tag FUN_003CF538, capture the flag FUN_003E3970)
- [x] G-03 Checkpoints (visual flares/arrows), lap counting, positions, finish screen (autocross: the slots' results ranking, +0x15D0 places, and the results
      object vt+0xF8, race.md "Autocross", GU-67) (2026-12-14: the results screen's score lists for the team / score
      types, with the team headings, and its row colours (local players' rows, team headings) are ported, race.md
      "The results screen"; autocross's results list the slots' records of +0x15D0, race.md "Autocross"; the
      finishing camera, race vt+0xE0 / +0xDC from the `FinishingCameraNode`, plays in race states 9..11, race.md
      "Race-over states". Corrected: race vt+0xF8 is not a results object but the race's mediator (`autocross`,
      FUN_003F70A8, vtable 0x6308B8, a subclass of the checkpoint mediator's base FUN_003F5F50); its vt+0x30 does
      nothing and its career vt+0x34 FUN_003F7140 sets the career race record's difficulty once (+0x07: +0x14 ·
      FUN_003F71E0(+0x10 / +0x14) through the record's +0x18 vt+0x0C), which goes with GU-95's career difficulty
      (G-04). The slots' places +0x10 (FUN_003F26C8) follow the same finish-time order the results list sorts by.
      Closed 2026-12-14: the markers' "smoke" is the glow, ported 2026-12-06 (GU-48, `glow.rs`); the smoke pulse
      DAT_00618AD4 (`m_smokeRate`) has no reader; the icon's 0.25 / 0.2·t texture matrix is overwritten by the arrow
      passes' own containers (FUN_002B1BA0 → FUN_002AF440 → FUN_002AE128, VU mem 16..19) before any vertex reads it,
      race.md "Marker draw". Out of reach and not blocking: the results update FUN_0035D0B0's network branch (M-04,
      deferred) and the racer-out flag (no single-player writer, GU-60), race.md "The results screen".)
- [x] G-04 Career mode: crews/clubs, rivals, city unlocks (Atlanta -> San Diego -> Detroit -> Tokyo), world champ;
      the free-roam start from the saved `CruiseStartData` (career +0x20, serializers FUN_004C6A08 / FUN_004C7318;
      GU-19) (from X-13: drive `career_root::Career` from the game: the cruise and race entries, the race session reading
      `Career::session` (DAT_00619B14) for its opponents, cops, starter and autocross slots, the results into
      `Career::event`, `teardown` after movies and races, and the play time for `ghTP`) (2026-12-08: MenuCareer's
      Continue drives the root, frontend.md "Career menu": the movies it asks for play and report `movie_done`, its
      race loads from `Career::session`'s race, time, weather and racer slots, its cruise loads the city; tested by
      `continue_plays_the_start_movies_then_the_first_race` and a live run to CareerStart's race. The results: race
      state 6's enter FUN_003EE308 reports the player's won flag (+0x5D: 0 won, else 1) through FUN_003DDBB8 (once,
      race +0x0D; the career marked changed), the career pause list is the career's (`Context::career`), and its
      Restart (FUN_00358088) reports 3, updates, leaves and reloads the race (live). Race states 10 / 11 after the
      save are ported (11 updates and leaves the career for `find_hook` / `follow`), and the career's Go to Menus
      (event 5, state 10 with +0x26, then FUN_003DDBB8(5) and MenuCareer; live). State 9's enter is ported with the
      career's post-race rewards (FUN_003DD9B8: reward cars to the garage, `k$CE`; race.md "Race-over states"); its
      results screen (MenuResults, screen 3) opens at state 7 and its Accept moves checkpoint races on to state 8
      (race.md "The results screen"; live with a forced finish), and state 9 puts the racers on the `FinishingGrid`
      (FUN_003DD5F0; live: 8 racers, the player at entry 0; GU-98), then the rewards screen (MenuRewards, screen 4;
      frontend.md "Rewards screen": the summary with the race's title, place, prize and money, a page per reward
      found, each left with cross through the Flash key table, flash.md "Keys"; then state 10; GU-104; shot-checked
      both pages); state 6's enter pays the race's prize by place into the money with `k$CE` and writes the title
      (FUN_003DD8A8, `Career::pay_race`, race.md "Race-over states"). State 9's outro
      FUN_003DF7B0 is ported (`Game::race_outro`: the `FinishingCutScene` for the racer count is tried, failing as
      the intros do without a `cast.ian`; the traffic cleared, FUN_0021DC60, and the `NonCompetitorAI` cops idled,
      FUN_00402170; the props' reset FUN_003920C8 is ported, `Props::reset_all`, with the breakable windows; the
      prop collection's clear FUN_0038D330 and the peds' FUN_0045E7C8 / FUN_0045EB20 are ported, `Peds::reset`,
      peds.md "The race-end reset"; the racers' hand-over FUN_003DF6D8, GU-149, closed). Open: (the pause's Look For Other Races, event 4, Go to Garage, event
      6, and Instant Replay's FUN_00357F08, event 3 with the replay itself on X-22, are ported, live; the root's
      teardown FUN_001A9780 runs at every load that replaces the game), the
      session's nitro level +0x44 is ported (FUN_004CDB58, read by the racers' creation FUN_003D2CF0 as the AI
      racers' nitro cap, `session_nitros`; the cops byte, the starter, the traffic level and the autocross slots are
      ported too, race.md "Career set-up fields")
      (the career race's checkpoint preset is ported, opponent-ai.md "In career"; its dynamic scale and the opponents' re-levelled upgrades are ported,
      GU-95; the career loading screen is ported, frontend.md "Loading screens"), the cruise's hookman
      cars (the `find_hook` class's offers, headlight pick, race activations with their announcements and the
      one-shot races' timed run with its miss and HUD timer are ported, race.md "Career cruise"; live, the one-shot
      run by unit test only; the hookman cars, their flash, follow, race-to-start and pick states and the class
      outcomes FUN_003E6F90 are ported by unit test, GU-106), the garage (7) state loads the garage and its exit returns to the career (C-01, customisation.md "Where the garage runs"; its screens open there; the city menu state 1 is MenuCareer, ported, frontend.md "Career menu"); the save is written back at
      the race-end save point with the career's changed flag (pc-save.md, `a_won_career_survives_the_save`); the
      race-end statistics FUN_003DDC70 and the trip meter are ported in every mode, race.md "Race-end statistics"; the
      score object root +0x1C is the race's mediator, whose vt+0x38 by the result goes to `RetryScore`,
      opponent-ai.md "The score")
      (from A-07, 2026-12-14: the Tournament task FUN_004A7B60 raises audio event 0x35 with its announcement, the
      narrator pool +0xE0 `narrator/<+0xE4>` (FUN_001B88B8, the name at speech +0xE4 not traced; FUN_001B8938: after
      the `Speech` mix event, gap −1, delay 0.75), audio.md "Speech triggers")
      (from R-24, 2026-12-14: the world labels' other callers, race.md "World labels": the hookman cars' labels
      FUN_003E8D98 (2026-12-14: ported, `worldlabel::hookman_label`, GU-153: the HUD on, not a ghost, the hookman
      driver cruising with no target) and the Tournament task's start label FUN_004A84D0 (ported with GU-150).)
      (from G-03, 2026-12-14: career autocross: the slots' times from their own cars and the session byte +0x29C,
      and the autocross mediator's vt+0x34 FUN_003F7140 difficulty step are ported, race.md "Autocross"; the
      set-up block B14 → session B10 copy they rely on is traced, FUN_004B6CE8 → FUN_004BDB00 / FUN_004BEA30 at app
      state 5, race.md "Career set-up fields")
      (2026-12-14: the free-roam start from `CruiseStartData` is ported: the player's crumb FUN_00514080 keeps it
      (with the session city at +0x30) and the player reset FUN_00513758 starts the career cruise there when +0x30 is
      the set-up's city, race.md "Cruise start", GU-148)
      (2026-12-14: the tournaments in the cruise are ported: the task manager's activation / update / draw fan-outs
      FUN_004D3458 / FUN_004D3508 / FUN_004D3560 reach the Tournament task's cruise branches, its start marker at the
      first race's start for a matching car, the announcement with the narrator line (event 0x35), the start label
      FUN_004A84D0 and the flash start into root state 6, progress.md "Tournament task", GU-150. Then open, traced in
      progress.md "In its races" and ported in the next note: the task's race branches: the activation with flow control (the race flags, the
      race state's +0x30 / +0x31 / +0x32, `TournamentInput`, `TournamentResultsMenu`, the racers' names), the update's
      scoring FUN_004A9420 / FUN_004A9570, the prize FUN_004A9908 and the results menu's steps +0xF0 holding race
      state 8, and the draw's menu; until then a tournament's races score nothing)
      (2026-12-14: the tournaments' races are ported: the activation with flow control (the racers named, the race
      flags, race state +0x30 / +0x31 / +0x32, the root's holds), the scoring FUN_004A9420 / FUN_004A9570, the prize
      FUN_004A9908 on the rewards screen, the series' end (`kTOU`, the percentages, the flow's generation), the
      `TournamentResultsMenu` pages on race state 8's hold, progress.md "In its races", GU-151)
      (2026-12-14: the race-over menu is ported: race state 11's enter opens the `Race Over` list FUN_0035A9C0 (screen
      5, `RaceOverScreen`) for the session types other than 1 / 3, with its career branch (+0x21C, race state 7's
      copy of the won byte, or flag +6): `ContinueWithHookman` (FUN_003596B8), `ContinueWithSideQuest`
      (FUN_00359748) and the flags' label (`ContinueCareer` / `ContinueTokyoChallenge` / `ContinueTournament`,
      FUN_003597D8: the career's update and leave), so a tournament goes on to its next race; its `InstantReplay`
      (FUN_00357E70) and the rest of the list; `RestartTournament` asks `PM_AreYouSure` (FUN_0033B580's case 7) and
      its yes is MenuPause's restart FUN_00358088 (event 3 starts the series again); race.md "The race-over menu",
      GU-152)
      (2026-12-14: the race end's resets are ported: the peds' FUN_0045E7C8 (`Peds::reset`), the prop collection's
      FUN_0038D330 and the breakable windows with their props, GU-149. The item's headings map onto ported parts:
      the clubs are the `TokyoTournament` instances (`TKChopperClub` … `TKTunerClub`, `TKAClass1` … `TKDClass1`, the
      Tournament class, GU-150 / GU-151; `Club_Races` / `Clubs` in the exe are the map legend, U-04, and the network
      clans, M-04); the rivals are the hookmen (the flow's hookmen, X-13; the cruise's hookman cars, GU-106); the city
      unlocks are the unlocker's `C` rewards (X-13, read by MenuCareer and the city lists, `career::city_unlocked`)
      with `CruiseInGivenCity` / `MovieInNewCity` / `Movie *Unlocked` tasks (taskmgr); the world championship is the
      hookman `WorldChamp_1` (parts 1..5 in `unlockingrules.csv`) with `Movie WorldChampUnlocked` / `WorldChampBeaten`,
      and the loading screens' `worldchamp` game (+0x18 = 4) is never set by FUN_001AB138; the side quests are the
      flow's (X-13) with the race-over menu's `ContinueWithSideQuest` (GU-152). (2026-12-14: FUN_003E97A0 is
      `Hookmen::busy` at every race-side caller (its map callers FUN_0026ED40 and 0x280840 / 0x28172C wait on U-04);
      the update's `AnnounceRace` clear FUN_003E6CB0 is ported; events 0x21 / 0x1B / 0x1C reach only FUN_001A4C18,
      which has no case for them, so they play nothing; race.md "Career cruise", audio.md "Speech triggers")
      (2026-12-14: the cruise offers' markers are ported: FUN_003E62F0 / FUN_003E64A8 / FUN_003E6560 and the parts'
      step vt+0x124, drawn by the race markers' FUN_003CB6E8 path in 16 slots; the race type is 1 (FUN_003E5398 →
      FUN_003D1EB0(race, 1) → +0x10) and the player's current checkpoint stays −1, so no arrow and no fade-back,
      race.md "The offers' markers", GU-154)
      (closed 2026-12-14: every part the item names is ported: the career flow and its states (X-13), the cruise's
      offers, markers, activations, one-shot races and hookman cars, the tournaments in the cruise and their races,
      the race end's states, menus, rewards and resets, and the free-roam start; what is left is interim with live
      checks pending (GU-104, GU-148..GU-152, GU-154) or waits on the career map (U-04:
      full location records and named starts. Rival continuation and cancellation verified 2026-12-18))
- [x] G-05 Money, rewards (`.rewards`), car unlocks (group A-D), R* logo collectables, 100% tracking (closed
      2026-12-08: the prize and rewards below; the car unlocks are the unlocker's `VP` / `VP_ARCADE` rewards
      (`career::Unlocker`, progress.md); the percentages FUN_004C0C80 (`k%AG` / `k%AF` / `k%AE`) feed the `PC` / `TP`
      conditions that start the `100percentcareer` / `100percenttokyo` movie tasks; the logos' interims are GU-105) (the logos'
      placement, spin, activation and collection are traced: race.md "R* logos"; they need the career mode and profile)
      (2026-12-08: the race prize by place is paid at race state 6 and the individual rewards found go to the garage
      or money at state 9 and are shown on the rewards screen, G-04; the R* logos are placed in career
      when their bit is clear, spin, and are collected on activation: `kb.collect`, ROCKSTAR_ICON and splash 29
      `splash_collectable`, GU-105)
- [x] G-06 Arcade mode: quick race, custom race setup (`racesetup`), arcade unlocks (from AI-03: the difficulty
      preset's key reads the selected garage slot's signed rating +0xDC (FUN_004C3330, C-05, 2026-12-16);
      an unset rating falls back to -1, treated as zero) (2026-12-14: the pedestrians' density
      FUN_0045E180 and MenuCustom's opponent-car step FUN_0034B598 ported) (from G-12: the unlock cheats'
      DAT_00619B1C / 1D, `Cheats::unlock`, bypass FUN_004D43B0 / FUN_004D42A8 in the city and race choosers, cheats.md)
      (from GU-54: the opponent parser FUN_003D6E88 drops cop-car records when the session's DAT_00619B10 +0x14 = 0;
      the field is 1 at the front end (observed live) and its writer is not found, so the port keeps every cop)
      (closed 2026-12-14: MenuArcade, MenuCustom and MenuCustomRaceType with the race set-up, the opponents, the
      densities (traffic and now the pedestrians), the opponent car and the unlocks are ported (frontend.md "Race
      options"). GU-54's writer found: the session reset FUN_004BDDE0 stores +0x14 = 1 (0x4BDE48), the live value,
      so keeping every cop is the game's offline behaviour. Moved on: the config rating +0xDC the arcade key reads
      → C-05 (per-car configs); MenuCustom's power-ups option (set-up +0x1C) already
      turns the race's pickups on / off (`--powerups`, the pickup set-up); the powerups themselves are G-10.)
- [x] G-07 Race editor (from A-08: the race editor's start of the `Frontend` mix event, audio.md "Event slots", runs
      with the editor) (from G-02, 2026-12-14: the user race's set-up FUN_003D3A68, run by the race load FUN_003E9FF0 only with
      session +0x48, works on the working copy 0x6C2D08 and rewrites reset point 0 from its packed checkpoints
      DAT_006C2D20 at 0x3D43D4: the road-graph point of entry 0 (FUN_00501EB8), heading toward entry 1)
      (2026-12-14: racing a user race is traced and ported, race.md "Racing a user race": `userraces::to_race` /
      `raceable`, `mc3 --user-race FILE:N`; the record picks the scene and traffic / pedestrians. Pieces left:
      the opponents (FUN_003D3878 grid traced, their routes not), the editor's start grid for 2..8 local players
      (race.md "Reset points"), the menu MenuRaceEditor FUN_00359DC8 and its screens (`mcMenuRaceEditor`,
      `MenuEditorRaceOptions`, `EditorPause`), the editing mode FUN_00315D00..FUN_0031AEB8 (checkpoint placement
      FUN_003167B0, labels FUN_00318B58), saving / loading `file01` with the PC save, the arcade's type −1, the pause's
      Exit to Race Editor and the editor loading screen)
      (2026-12-14: the editing mode is traced, race.md "The editor's editing mode": the pad update FUN_00318360 with
      every button's action, add / remove / step / nearest, the cursor's stick move and road snap, the camera, the
      random fill FUN_00316DA0, load / save and the race start FUN_00315FE0; not traced: the editor object's
      constructor, draw and labels, its sub-menu FUN_003181E8, the menu screens and the app state that loads it) (2026-12-14: the edits are ported, `userraces::Editor`; the pad
      update, cursor move, road snap and camera too, `Editor::update` / `cursor_move` / `snap`, the snap's 3-D search
      FUN_00501880 as `RoadGraph::nearest_edge_3d`) (2026-12-14: the editor object, its draw, panel, saving
      sub-menu and app state (RaceEditor 6, request LoadRaceEditor 21) are traced, race.md "The editor object, its
      draw and its app state"; the constructor and the 3-D draw / labels are ported as `Editor::start` /
      `draw_list`; no app state hosts the editor yet) (2026-12-14: the user races are kept in the PC save,
      `Save::user_races` (pc-save.md), with the editor's save / pick FUN_0031A978 / FUN_0031A370 as
      `UserRaces::store` / `pick`; the PS2 export writes them as `file01` and the import reads it) (2026-12-14: the
      arcade's type −1 is ported: FUN_0033DBB0 / FUN_0033DDE0 / FUN_0033D6F8's user-race walk over the city page's
      15 records (`ArcadeSetup::user`, `walk_user_races`), the items `GE_EXIT_TO_RE` and the record's name, and the
      start racing the profile's record (no opponents yet)) (2026-12-14: the opponents' path is traced, race.md
      "Racing a user race": the user-race path FUN_00415CF8 chases (behaviour 5) each checkpoint picked by
      FUN_00415F48, the target object 0x631448 at its position with range a) (2026-12-14: the editor's menus are
      traced, race.md "The editor's menus": EditorPause's items and every screen they open (load / recent / save
      slots, the name keyboard, race options, random race, the vehicle select's `CM_RestartNewCar` test race),
      MenuConfirm's questions 9..0x11 and their yes actions, start opening the pause in app state 6, the clear
      FUN_00317178 and the reset FUN_00315B48; ported as `userraces::editor_items` / `editor_step` and hosted,
      `--race-editor`, GU-157: the editor's frame, EditorPause and its screens, the confirms and the save; the
      entries from the main menu and the pause) (2026-12-14: the opponents' frame test is traced, race.md "Racing a
      user race": the chase's arrival (vt+0x30 FUN_005C7ED8) picks the next checkpoint, every 20 s the nitro request
      FUN_003FB8C0; their port through the chase in cop.rs is left) (2026-12-14: the opponents are ported:
      min(session +0x40, 4) racers on FUN_003D3878's grid with the session's slot cars, each on the user-race path
      (`userraces::RacerAi`: the pick FUN_00415F48, the 20 s nitro request, behaviour 5 through
      `hookman::PointChase`); GU-159) (2026-12-14: the editor's 3-D draw is hosted:
      `draw_list` through FUN_003CA320's flares, discs and light-glow reflections in 33 instance slots made at the
      editor's load, `activecp` for k 2 as app state 6 runs with DAT_00619B00 = 4 (FUN_001A6050, race.md), and the
      labels FUN_003EFB88 over the view) (2026-12-14: a user race's start grid for 2..8 local players is ported,
      FUN_003DC558's session +0x48 layouts, race.md "Reset points", `grid_offset`) (2026-12-14: the name keyboard
      MenuRacename (screen 0x40) is hosted: the save slot's cross opens it on the record's name, accept checks the
      page's other names (FUN_00315F40, the duplicate warning) and asks MenuConfirm 0x0F, whose yes stores the typed
      name; GU-157) (2026-12-14: the right-hand racers' stall is traced to one-intersection chase plans, which
      FUN_0040ED98 keeps as a one-node route; ported, their window's fill left open, GU-159) (2026-12-14: the window's
      first fill FUN_004191B0(…, 1, 1) is traced and ported, `AiRoute::chase_fill`: a car near no segment of its plan
      gets an empty window and drives by FUN_0040BD20; the racers' remaining stalls are FUN_0040BD20's edge goals,
      GU-159. Ticked: the editor, its menus, saves and the user races with opponents are hosted; Select's help list
      FUN_00319140 is ported under GU-157, the racers' live behaviour in GU-159)
- [x] G-08 Tutorials and first-use prompts (nitro, hydraulics, motorcycle, burnout, customization, nav...)
      (closed 2026-12-08: the Remix tutorials are movies, not in-race prompts. The executable's only `Tutorial`
      strings are the task names (`OrderedTutorial`, `CustomizationTutorial`), the task flag `AnnounceTutorial`
      (progress.md), the knowledge-base bytes `AutoXTutorialPlayed` +0xC8F / `TournamentTutorialPlayed` +0xC90 (the
      `Tutorial/Tautocro` / `Tutorial/Ttourna` sequence entries skipped once seen, FUN_004A8E60) and the texture
      `hud_tutorial_small` (a navsys map image the HUD set-up FUN_0026E3A0 binds outside Tokyo, not a prompt). The
      tutorial movies are `video/TUTORIAL/*.pss` (K-04 plays them) with `tune/subtitle/tutorial/*.csv`, started by
      the career's `Movie` tasks (`taskdata/movie.*tutorial`: burnout, customization, movers, usercam, sst,
      moviefirstordered) through FUN_004C0540, `taskmgr::Root::movie` → `Effect::Movie`, which the career's Continue
      now plays (G-04). Moved on: the movie tasks' triggers that read the player's car while cruising (`World::car`)
      go with G-04's cruise, the subtitles to L-03.)
- [x] G-09 Pause menu, restart, quit, retries: closed 2026-12-07. Traced (frontend.md "Pause", "The list class"):
      RacePauseMenu FUN_00338E58 with its `pause.swf` handshake, MenuPause's pad events FUN_00357960, the item list
      FUN_00358BF0 with every entry's label and condition, the race-flags object, the list class and the action
      records. Ported (`mc3::pause`, GU-68): P / start opens the menu over the frozen race with the movie fed its
      `_global` values and the heading; Continue resumes (the panel stays 0.3 s); Restart and Race Over's Restart
      reload the race behind the loading screen (request 6 LoadRace, app state 2); Next Race walks the city's `.loc` list for
      the next race of the type (FUN_00358418 / FUN_0033D6F8) and reloads with its time / weather. The remaining
      entries open front-end screens and belong to those items: Go to Menus / Quit This Run → U-03, Options → S-04 /
      U-09, Change Vehicle → U-04, Garage → C-01, View Replay → X-22 / K-05, Exit to Race Editor → G-07, Look For
      Other Races and Restart Tournament → G-04 (until then they log). "Retries" in the offline game are Restart;
      career retries are G-04.
- [x] G-10 Powerups (party/arcade modes: shield, icecube, etc.) if present in Remix single player (from X-10: the nitro's charges (car +0x180 +0x12) come from powerup pickups, FUN_002DB538 type 0,
      abilities.md "Run-time object"; wreck recovery, GU-64: owner +0x44's reset FUN_002DADE8 clears the held powerup,
      +0x3C = 0x10) (cops, GU-63: the watch skips a target in Stealth, powerup 4, and the Disruptor, 5) (AI speed, GU-54: FUN_003FA988 scales a racer's target speed by 0.75 while it holds the Disruptor, holder +0x80 type 5) (AI use, from GU-54: the racers' stuck test FUN_003FD2A0 / FUN_003FD3F0 fires a held powerup as action 7 / 8,
      opponent-ai.md "Powerup use"; the ram reaction skips a player in Stealth, ported 2026-12-08; neither runs without
      powerups)
      (started 2026-12-08: powerups exist offline, in arcade's tag / paint / capture the flag / blitz / detonate races
      with the set-up's power-ups option, abilities.md "Pickup records"; the `.rac` `PowerUp` records are parsed,
      `mc3_assets::race::PowerUp`; the pickup runtime is ported (`mc3::pickups`: the type mask, the grid, the race
      start's draw, the per-car pickup with its trigger test, the respawn timer, `+1 Nitro` charges and the holder's
      type; `--powerups on|off`, MenuCustom's toggle; live: the player takes pickup 112 of atl_tag_easy_long_map01,
      type 7; the holder is emptied by FUN_002DADE8 at the wreck recovery and a Last Man Out elimination;
      `ResetOnLap` (+4) has no reader; a race without records builds them along its checkpoints, FUN_005527A0,
      `Pickups::along`, live on atl_ordered_easy_alf_race02; GU-100 closed; the pickups are drawn, abilities.md "Draw", `pickups::draw`, the model exported as
      `hud_powerup.glb`, checked in a --shot of atl_tag_easy_long_map01, GU-101; the holder's notice FUN_002DBE58,
      splash 21 with the powerup's string and its `PlayerStart` sound, abilities.md "Pickup records"; the holder,
      abilities.md "Powerup holder", `mc3::powerups`: IN_ZONE fires (LOOKBACK backwards), the seeking shot and its
      hit, the timed effect and its end, the five sounds, the reset; Ice (with the wheels' grip scale), Reverse
      Steering, Stop, Go, Shield's and Quad's damage modes, Stealth's ghost, Bouncy, the Disruptor's AI slow-down;
      GU-102 closed; the AI's use, opponent-ai.md "Powerup use", live on atl_ordered_hard_cemetarygates_race01
      with `--powerups on`; its team test is not ported, the port having no race teams; Swap Position, with the
      record's `NonCompetitorAI` (+9) parsed for the vehicle list, unreachable from pickups; Pulse's blast traced,
      abilities.md: the growing sphere bound and its force law); Pulse ported 2026-12-14 (abilities.md, `powerups::PULSE`, `powerup_effect` / `powerup_tick`, GU-160); open (the contact handler's FUN_002DBAC0 is the tag / capture the flag bump
      transfer, moved to G-02, and `ActivateOnBump` (+4) has no reader in a scan of the type table's loads),
      the Disruptor's screen overlay (traced and its three quads ported 2026-12-14, `powerups::DisruptorOverlay`, GU-161; its sphere 2026-12-14, GU-162) and the draws (the Shield's bubble (traced 2026-12-14, abilities.md "Shield's draw"; its glow and bubble ported 2026-12-14, `powerups::ShieldFx`, `mc3_render::Distort`, GU-162) FUN_002F4788 with its deflection rings
      FUN_002F3B38 / glow FUN_002F3E80 (ported 2026-12-14 with the rings FUN_002F50B8 and the bolt FUN_001D2CD8, `bolt.rs`, GU-162), which are draw state only, Stealth's +0x281, the cloaked draw, traced in abilities.md: a 256 × 256 frame-buffer copy drawn through the vehicle model object's `distort.shadert` (+0x386C, VU1 `distort_dc`, its texgen traced in vu1.md) and the rider's `rider_stealth.shadert` (+0x3870); its passes and mem 51 (−0.045, DAT_00616320) traced; the pass registers change only the texture (class 0x3D FUN_003C3A60): the screen copy `__metalflake__` (DAT_00616220, 256 × 256), the pack's inline texture, `__envmap__`; the copy is a render into that texture (vt+0x70 / +0x74) and the cloak's mem 53 is (0.4, 0, 0.2, 1); texture 1 is the pack's `noalpha` (alpha 0: its pass changes nothing); ported (`Renderer::set_cloak`, the flicker in `powerup_step`, Last Man Out's ghost cloaked too; GU-103 for its interim parts); the shot and effect draws; from R-18 2026-12-13: their sparks (FUN_001D5410, `Sparks::scatter` ported): the Shield glow's spray at a ≥ 0.9 impact (0x2F4060), the deflection rings' (0x2F5724) and the shot draw FUN_002F1868 → FUN_002F1360's at the target (0x2F17EC), particles.md "Sparks"); the
      held powerup's restart on the finishing grid (from GU-98; corrected 2026-12-22: not a no-op, FUN_0051B790 →
      FUN_002C2FF0 → FUN_002DADB8 ends the running effect and the held type is given back with its notice, ported in
      `place_on_finishing_grid`; not watched on the PS2)). Closed
      2026-12-14: the Shield's glow, bubble, deflection and rings, the lightning bolt (`bolt.rs`), the shot draw, Ice's
      cube and the Disruptor's sphere ported (GU-161, GU-162 for the interims and the pending live checks); the bump
      transfer stays with G-02.
- [x] G-11 Gameplay parity tests: complete every race in career and arcade (autocross: drive a lap through the splits, the delta flash and the
      finish, unit-tested only so far, GU-67). Closed 2026-12-22. `mc3 --race <name> --race-check 600` runs a race without
      a window: a player's car taken through the checkpoints, seven rivals with the player parked, and a player's car
      driven by the rivals' AI. All 460 shipped races start, run and end without an error. Outside Cruise (no finish)
      2419 of 2596 rivals finish and the driven car finishes 371 of the 379 races; a run differs from the next, as the
      rivals draw their routes at random. The rivals that do not finish were followed to a cause: the six Tokyo races
      with other intersections' ids and Atlanta's Fearless shortcut through a wall (race.md), rivals that stop where
      their route ends just before the line, and spun rivals that weave back along the road until the stall respawn
      puts them past the last checkpoint (opponent-ai.md "Rivals that do not finish"). The PS2 game (PCSX2)
      stops its rivals at the same places in the five Tokyo races where they stop by themselves (Bridges to Babylon,
      Spicy Roll, Hand Roll, Air, Iguana), and in Haul once they are turned round by hand; in Go Fish all five finish
      there, against 4 or 7 of 7 in two runs of the port. The other cities' races cannot be forced on it. Fixed on the way: trees knocked out for the rivals, the last
      lap's route, finished rivals stopping (and no longer put back on the road), intersection sizes, the random route
      choice, sinking in deep water, the rivals' reset point, checkpoint credit after a respawn, the second spline's
      direction. Autocross: `tools/autocross_smoke.py` drives the lap. A career played to 100 %:
      `career_root`'s test. `tools/career_smoke.py` and `tools/arcade_smoke.py` go through the menus
- [x] G-12 Cheat codes: the `CM_Cheat_Codes` entry, the encoding and all sixteen codes are decoded with the
      globals they set and their consumers (cheats.md): `roadtrip` / `crosscountry` / `urbansprawl` open every city
      and race in the arcade choosers (resolved 2026-12-07), `hyperagro`, the forced abilities, `ontheroad` (no
      damage), money, the bike fire, the novelty heads (`shared_tex.ppf` slots 17..20: happy face, pumpkin, bunny
      ears, snowman) and the news preview URL. Ported as `mc3::cheats` with the console's `cheat <code>`; ontheroad,
      the forced abilities and hyperagro take effect. The remaining effects moved to their systems: the arcade
      unlocks to G-06, money to S-01, the heads and bike fire to F-19, the entry screen to U-03

## 12. Garage and customisation (`C`)

- [x] C-01 Garage scene (`<city>_garage.gma`) and showroom cameras (`.mcgarage` look/camera points)
      (2026-12-08: the garage is app state 5 over the front end's game state 4, customisation.md "Where the garage
      runs"; `garage.garageshared` is ported, `garage::Shared` with the per-city turn FUN_00325B38; the car's place
      and the overview camera are ported, `--garage`, shot-checked in sd and atlanta, customisation.md "Car and
      camera". The `.mcgarage` views and the camera moves FUN_00326228 / FUN_00332B58 are ported, `garage::Views` /
      `GarageCamera`, `--garage-view`. The `_garage_props` library replaces the street props in the garage
      (FUN_00391DC0; exported per variant, `--garage`) and the race HUD is off there. Its lights, glows and prop bodies come from the garage
      library there. Career state 7 loads the garage (`career_garage`) and the exit FUN_00332220 is ported
      (`garage_exit`: the cop / no-car return to MenuCareer, else the career's next state), Start leaving it until
      the screens are ported; the exit's save point FUN_00332578 is ported (`garage_save_point`, pc-save.md). The camera's
      pad control and idle tour FUN_00336690 are ported (`GarageCamera::control`, customisation.md "Camera control").
      2026-12-16: the garage root and Performance Shop run over the scene. The movie's exittofe reaches
      the save point. The views through FUN_0032D4B8 are ported since 2026-12-20;
      remaining actions are open (GU-167))
      (from S-03: leaving the garage is a save point, FUN_00332578: the current slot's config copied, the options
      marked changed, then the save with MenuSaveMessage; from A-06 / A-08: the garage music list and mix event are
      ported, `GameAudio::music_garage` / `garage_sounds`, and since 2026-12-20 start and stop with the port's garage,
      `App::sync_menu_music`: offline test, and the list seen loading on a silent live entry. From V-05: the garage's
      hydraulics demo, FUN_00330F98, is ported, 2026-12-20.) Closed 2026-12-22 with GU-167: the room is within 3 to 7 % of the
      PS2's software frame and the car's materials follow the traced shaders (customisation.md "The garage against the
      software frame")
- [x] C-02 Dealerships: buy/sell cars, car classes (2026-12-08: `garage::Garage` slots with profile names; buying is
      the movie's charge plus `readytoduplicate` (FUN_00333D28) with the rating FUN_0032F578 (`garage::rating`),
      rename / `DeleteProfile` (FUN_004BB6A0), selling at 80 %; reward cars FUN_003DD9B8 → FUN_0032EE98 (`add`);
      classes from `vehicle.lst` (`hud::vehicle_classes`). Moved on: the dealer and garage screens to X-15 / U-04)
- [x] C-03 Body parts, rims (incl. spinners), tyres, paint (colours, metallic, pearl), vinyls, decals, neon,
      window tint, license plate, interior, hydraulics, audio systems (DUB)
      (2026-12-17: Visual Shop front and rear bumpers, side skirts and spoilers, GU-167.)
      GU-167 Standard and Chrome named decal colours, preview and install (customisation.md).
      GU-167 custom paint purchase, wheel previews and install across the five vehicle movie groups.
      GU-152 / S-01 / U-04 Career menu unlocks, saved payout, vehicle selection and direct garage entry.
      GU-167 Refresh garage ownership before GoToGarage steps, allowing CareerStart to reach SD race 1.
      GU-163 / GU-167 restored tutorial playback in the local export and avoided a duplicate first-car load.
      GU-167 Career BuyACar opens the showroom with record zero when the garage is empty.
      GU-167 car and bike tyre design previews, purchases, per-axle mesh selection and saved ownership; the Wheels menu
      on the 27 vehicles whose Visual Shop has no other row (customisation.md "Tyre designs").
      GU-167 Visual Shop rim preview and cancellation on the 350Z (customisation.md).
      GU-167 Visual Shop rim purchases, per-model access, mounted inserts and rim export.
      GU-167 wheel dimensions and ride height per axle. 350Z front/rear and rear only checked.
      GU-167 per-slot wheel dimensions, camber and accessory bytes, selected bumper exhaust origins.
      GU-167 vinyl colour pairs, two custom channels, L2/R2 opacity, previews and shared editor unlock.
      GU-167 live control testing can run with --hidden (engine/README.md).
      GU-167 neon colour preview, cancellation and pulse rate save conversion. The Flashing menu opens with neon
      fitted, and the Paint Shop marks what is installed (customisation.md "Neon in the Color Shop").
      GU-167 component colour editors and per-model unlocks. Live rim and caliper previews.
      GU-167 named and custom window tints and decal colours, preview, purchase and save (customisation.md).
      GU-167 showroom stat text matches all three Scion values (FUN_0020E800, flash.md).
      GU-167 window and side decals, badges, previews and purchase records (customisation.md).
      GU-167 the airbag patterns and hydraulics play on the shown car (customisation.md "Suspension previews").
      GU-167 ten more part menus preview, sell and save (customisation.md "Part menus"), and the rear
      exhaust tips draw, preview, sell and save ("Rear exhaust tips").
      GU-167 hood scoops, sized by the turbo, and the career's share of open rows (body parts, rims, vinyls, plates;
      customisation.md "Hood scoops", "Which rows are open").
      GU-167 Detail Shop plate letters: seven slots, live preview, cancel and install verified on the 350Z.
      GU-167 custom window lettering, eight letters and thirteen fonts (customisation.md).
      GU-167 the bikes' rider and muffler material menus (customisation.md "Bike menus") and vinyls ("A bike's Detail
      Shop").
      Closed 2026-12-20: tests resolve every row the Visual, Paint and Detail Shops can reach on the 93 vehicles to its
      part, rim, tyre, colour, vinyl or plate. Purchases from many of the menus, not all, were made live on four vehicles.
      "Interior" and "audio systems" are not in the game: no row of the 372 shop movies and no string of the executable
      names them. The shops' presentation and the comparison with the PS2 game stay open under GU-167.
      C-03 / C-05: untagged tyre meshes now draw solid rubber in the native scene loader (car-definition.md).
- [x] C-04 Performance upgrades and tuning (2026-12-08: buying and recording parts, prices and Auto Upgrade are X-14's
      `garage`; their physics V-10's `carsim::upgrade`; the carcfg's wheel settings (camber, ride height, tyres) were
      ported before, `carsim::carcfg`)
- [x] C-05 Applying customisation to rendering and physics; saving per-car configs
      (partial 2026-12-16: per-slot installed performance, career and arcade player physics, wheel flags and
      engine audio, garage exit and PS2 save conversion, GU-136 speech and both arcade difficulty consumers
      of FUN_004C3330. See pc-save.md. 2026-12-17: four body overrides in slot, rendering and PS2 conversion.
      PS2 conversion also carries hood and taillight geometry, plate background, preset paint, vinyl
      design, custom paint and vinyl colours and six component colours (pc-save.md, 350Z CLI round trip).
      Six body ownership masks and vinyl purchases shared across versions. Plate text survives
      conversion and feeds the renderer. Other visual purchase bytes preserved.
      2026-12-20: blower combinations done (customisation.md "Hood scoops"). Rear exhaust
      tips done too (customisation.md "Rear exhaust tips"). The rider menu and the
      bikes' muffler material are done (customisation.md "Bike menus"). The custom lettering on the
      front and rear windows draws, sells and saves (customisation.md "Custom window lettering"). The
      exhaust and trim colours sell and save too (customisation.md "Exhaust and trim colours"). Closed on a round
      trip that keeps every config field the car uses. Menus still shut are C-03's and GU-167's.)
- [x] C-06 Preset configs (`.carcfg _1.._20`, `_dub`) for arcade/AI cars (partial 2026-12-07, customisation.md
      "Opponent configs"): the `.rac` opponents load their stock `<vp>.carcfg` (FUN_003D7760, ported with paint, plate,
      vinyl, wheels and part kits). The numbered presets are named only by race-setup records (8 racers × (car, preset,
      …) at record +0x34; FUN_004CD2B0 → FUN_004C9F30 `"%s_%d"`(car, preset + 1) → racer setup +0x279), which the
      custom / arcade race setup fills. The `hookman_*` presets are the find_hook race's hookman car (FUN_003E8718,
      from the city Hookman record's `CarConfig`), the `_dub` ones five vehicle rewards' `ConfigFile`; the career save
      reset FUN_004BD148 fills the garage from the stock files. Closed 2026-12-14: with G-04 / G-05 / G-06 done every
      user applies them: the arcade's and career's set-up slots name the `<vp>_<n>` presets and hookman configs, the
      find_hook racers take their record's `CarConfig`, the `_dub` rewards' `ConfigFile` becomes the garage slot's
      config that the player's car loads; checked headless, customisation.md "Opponent configs" "Engine". The save
      reset's per-vehicle records are C-05's saved per-car configs)

## 13. Front end, UI and HUD (`U`)

- [x] U-01 UI runtime able to show the original front-end packs (F-90) or a faithful reimplementation (closed
      2026-12-14: every non-network screen of the menu set is ported or, MenuVideo, never opened; the network
      screens are deferred with M-04 (multiplayer.md); partial notes:
      2026-12-06: the Flash packs play and draw in the engine, mc3::flash; the menu framework's classes are mapped,
      docs/formats/frontend.md, FUN_00341DA8; the menus themselves are not ported; from F-90: the game-side `_global`
      values each screen reads and writes, 1,003 members over the 767 packs, flash.md; 2026-12-14: of the menu set's
      screens, Reset_Confirmation (MenuConfirm's box), MenuIGTune, MenuSaveMessage (traced; a PC save has no card
      wait, pc-save.md), MenuRaceOver, MenuResults, MenuRacename, MenuRaceEditor and MenuGenRandom are ported with
      their items; MenuVehicle (screen 0x0B) ported with the editor's `CM_RestartNewCar` test race, frontend.md
      "Vehicle select"; MenuVideo (0x0A) is never opened by the PS2 code, frontend.md "MenuVideo"; the network
      screens wait for M-04)
- [x] U-02 Boot flow: legal screens (per language), Rockstar/intro movies, title screen (closed 2026-12-07: the legal screens are Flash packs `flash/legal_<lang>[_x].pck` (FUN_001AB138,
      `legal_%s`), so they wait for the Flash UI runtime U-01 / X-15; `--intro` plays
      ROCKSTAR, SDLOGO, MC3INTRO in the boot order; 2026-12-06: the engine's Flash player draws them, `mc3 <scene>
      --flash legal_en --shot x.png` renders the legal screen in full. Traced: `legal_%s` (with the language code when
      the PAL byte DAT_0061C4A4 is set, else `legal`) is case 4 of the loading-screen builder FUN_001AB138, reached
      only through FUN_001AA9E8's type argument (the loading screen's transition: FUN_001AC1E8 sets
      `_global.StartOfTransitionOut` = 1 once loading ends (+0x4004, FUN_001AADD8 / FUN_001AAE30) and waits for the
      movie's `EndOfTransitionOut` = 1, FUN_001AAB40). **Boot order traced 2026-12-07:** the front end's enter
      FUN_001A5B08 (app state 7, after the boot movies' request 0x16) calls FUN_001AA9E8(0, 4, 1) when the byte
      0x619B07 (1 in the executable's data, cleared by the first front-end screen FUN_00362F10) or 0x619B06 (set by
      FUN_003632D0 when the menus replay `mc3intro`) is set: the type 4 sits in the branch's delay slot at 0x1A5E1C,
      which the earlier search missed. So the legal screen is the front end's first loading screen, after rockstar →
      sdlogo → mc3intro; the PAL disc shows `legal_<lang>` (DAT_0061C4A4 set); the `_x` packs and plain `legal` /
      `legal_x` are not named on this path. Ported: after `--intro` the first load shows `legal_<lang>` in place of
      the city's loading screen (`Loading::start`), as the engine has no front end yet (U-03). **Title screen**
      (frontend.md "Title screen"): MenuTitleScreen (screen 0x29) on `bg_savegame.swf` with `PressStart` = the
      `Press_Start` string; ported as the screen after the legal load (`Title`): start / cross enter the game in
      place of the save game select (screen 0x28, U-03 / S-01), 30 s idle replays `mc3intro`. `--flash bg_savegame
      --flash-global PressStart=…` renders it headless)
      PC boot override: one key, mouse click or pad press skips both studio logos. Verified with
      injected Enter and Triangle during rockstar and Space during sdlogo (movies.md).
- [x] U-03 Main menu: career, arcade, network (replace or hide), options, save/load (the pause menu's Go to Menus /
      Quit This Run land here: FUN_0033B480(0x16) / FUN_003582A0, frontend.md "Pause"); DAT_00617AE0, the front-end mode that keeps frenzy / autocross out of Next Race, is set to 1 / 2 only on the
      network paths (traced 2026-12-08: FUN_00371C78 = 1 and FUN_00371B98 = 2 in the network screens, FUN_00345198's
      invite branch = 2 behind DAT_00614944, which only the invite handler FUN_0036CCD0 sets), so offline its static 0
      is exact (frontend.md "Next Race"); set-up +0x38 is the online vehicle filter, unused offline (frontend.md);
      from G-12: the options screen's `CM_Cheat_Codes` entry (ported 2026-12-08 as MenuCheats, S-04; the console's
      `cheat <code>` stays)
      (started 2026-12-08: the main menu MenuModeSelect (screen 0x14) is traced and ported, `frontend`: its items,
      layout and `bg_main.swf` feed after the title screen; the pause's Go to Menus lands on it (its MenuConfirm
      question and yes ported, and the box's in-race layout, GU-93, frontend.md "Pause"); the network entry is hidden (M-03); `SD_Garage` shows
      with the loaded save's garage cars (DAT_006E08FC, `Game::main_menu_context`; its confirm's yes ported 2026-12-20, U-04); Career / Tokyo
      open MenuCareer and Arcade MenuArcade, Options MenuGeneral (screen 7, `frontend::options_items`; its linked
      screens are S-04's, all ported 2026-12-08); MenuConfirm
      (screen 6) and its message box ported (Quit Game's yes returns to the title; GU-88); MenuArcade (0x19) traced and ported,
      `frontend::ArcadeSetup`: city / race type / race over the `.loc` lists; MenuCustom (0x1A) ported,
      `frontend::CustomOptions`, its time / weather and traffic applied (traffic.md "Race density": a race's roads
      take its `RaceDensity` or the option, capped at 0.04), cross loads the race, its opponent count applied (the session
      mask FUN_004CD2B0, `race::opponent_mask`: the `.rac` competitors past the count do not load) and its cars
      (FUN_004CD108 through the career mediator, `Mediator::arcade_setup`: the picks or MenuCustom's opponent car,
      their presets and upgrades, and the cops drawn; FUN_003D7760 swaps them in); open: its pedestrian option (no
      peds, F-21); MenuCustomRaceType (0x1B) ported for regular races, `frontend::RaceTypeOptions`,
      its lap override applied, and its battle options (`frontend::BattleOptions`); Last Man Out ported (`lastman`,
      race.md "Last Man Out": the racer count − 1 laps, the eliminations each lap, the ghosted cars, splash 27 and
      the opponents' names, `race::opponent_name`; the eliminated player's banner checked in a headless run, the
      ghosts' contacts GU-91, closed); the limit +0x2C sets frenzy's target (`--point-limit`, checked on the HUD); open: the
      other battle options in the race (the battle and paint classes, G-02; since 2026-12-14 the cross copies the teams,
      the flag mode, the time limit and the flag option to the race, `--team-mode` / `--flag-mode` / `--time-limit` /
      `--flag-option`: the time limit and paint's team mode apply, capture the flag's and tag's teams and flag modes
      wait on G-02); MenuCareer (0x1C) ported, `CareerMenu`, its garage from the profile's save (S-01) and its follow-on screens: MenuNickname (0x3E) ported (`update_nickname`, the save's nickname, the player's racer name FUN_003D1388), MenuStatsDisplay (0x39) ported (`statsscreen`, `StatsMenu`; the statistics are kept in the save, S-01), the dealership and garage not ported; open: the front-end city camera behind the menus (the menus' per-city
      `%s Look at` / `%s Target`, FUN_00322618, frontend.md "Front-end city camera"; ported 2026-12-15, `fecam`: the
      city drawn behind the menus from the screens' points, the eased moves, the main menu's paths, interims GU-164;
      traced 2026-12-15: the entry
      FUN_001A5B08's reloads, the per-frame FUN_00322F88 / FUN_00322618, the eased move FUN_003224C8 over wrapper
      +0x34 seconds by (1 − cos πt) / 2 with the movie hidden past 0.7, the background path FUN_00322350 (+0x30
      seconds, 0.033 a frame) and the lighting FUN_00322210 (+0x50 + city·0x180 + background·0x30)); the help box is ported, `frontend::HelpBox`; the arcade car select is ported, `frontend::CarLists`,
      over the showroom: garage slots need the save game, S-01; the menu lists' up / down sounds play (frontend.md "Menu
      sounds", bank `Hud_MC3_FE`); the keyboard's sounds and MenuSimple's value left / right play; the ported screens
      play no appear / disappear sounds: their lists show and hide instantly, and only network / stats screens call
      the appear / disappear virtuals, frontend.md "Menu sounds"); the front end's own loading screens (E-05,
      loading.md "Loading screens"): entering the front end (app state 7, FUN_001A5B08) shows `loading_generic_<letter>`
      (type 3) when game state 2 is not loaded, else `transition.pck` (type 5), and app state 4 (FUN_001A5A28) shows
      `transition.pck` too, neither with a clip; traced 2026-12-15 (loading.md "Game states and the front end's
      entry"): the entry unloads states 3..8, keeps states 0..2 (city, city world and traffic pack, time / weather)
      unless the set-up changed them, and offline shows `transition` whenever the city, time and weather are
      unchanged; ported 2026-12-15 (`App::front_end_load`): Go to Menus, the career's race end, the garage and the
      race editor reload the front end's world behind `transition` (type 5) with the city kept, or
      `loading_generic` (type 3) when the city changed; GU-165)
      (closed 2026-12-15: what stays open belongs to other items: MenuCustom's pedestrians to F-21, the battle
      options in the race to G-02, the dealership and garage screens to U-04 / C-01, the network screens to M-04;
      the load's look settled in GU-165)
- [x] U-04 Car select cards (per-car `ds_/ms_/ps_/vs_` packs), garage UI, map screen
      (traced 2026-12-15, frontend.md "Career map (navsys)": the map screen is the career HUD element
      `CareerHudScreen` (FUN_0026D5B0, HUD manager +0x20) opened by Select in a career cruise or race
      (FUN_00513B58 → FUN_00345730 / FUN_003457E0), driving the `navsys` / `navsys_t` / `navsys_inrace` movie through
      the 67-variable table DAT_006BDEA8; the `ds_ / ms_ / ps_ / vs_<car>` packs are the garage's installation
      movies loaded by FUN_00335140 for garage sub-menus 0x6F / 0x5B / 0x5A / 0x59, not car-select cards;
      2026-12-15 the map screen's movie is ported, `navsys.rs`, opened and closed by Select with its texts and
      legend colours, GU-166; 2026-12-16 the city map and race markers, background and title are drawn.
      2026-12-17: local target selection, city previews and panel texts, GU-166.
      Map routes via Movers and garage, completion percentage, panel illustrations and replay archive
      are live. Remaining detail and reference checks are tracked under GU-166.)
      (closed 2026-12-20: the four pack kinds load from their garage sub-menus, the garage runs from the career, the
      race pause and now the main menu (MenuModeSelect's yes FUN_00353F38, request 0x12; checked live: in with the
      current car, saved on the way out, back at the main menu), and the map screen is live. What stays open is
      detail: the map's under GU-166, the garage's under GU-167)
      (2026-12-16: garage root, exit and Performance Shop, GU-167, customisation.md)
      (from G-07, 2026-12-14: the vehicle select in app state 6 (MenuVehicle, screen 0x0B) ends with
      `CM_RestartNewCar`, the race editor's test race FUN_00359FE0, race.md "The editor's menus"; ported 2026-12-14
      with the vehicle select, frontend.md "Vehicle select")
- [x] U-05 In-race HUD: speedometer, tachometer, gear, nitro, special meter, mini-map (its icons other than the
      player arrow: checkpoints, garages, opponents, cops from the location list FUN_0028A7E0 and race state; GU-21;
      the opponents' icons are drawn, GU-56; the checkpoint icons FUN_0027FED0 are drawn, GU-57; the location passes FUN_0027D768 draw nothing in a chosen race of the ported types, their list being filled only in free roam and find_hook races, G-01 / X-13; the other local players' FUN_0027E7A8 icons are drawn with M-01; the flags FUN_00282A10 belong to the unported types 10 / 11 / 15; hud.md, traced 2026-12-07), lap/position (the lap counter and rank display are drawn, GU-60), timers (the race timer and clock are drawn, GU-58),
      damage, rear-view mirror (drawn: the other racers' headlights, GU-62), splash texts (the countdown image splashes are drawn, GU-61), zone meter;
      the 3D arrow (hudArrow, manager +0x0C / +0x10 by the `CM_Arrow_*` option, default Classic) is drawn (hud.md "3D arrow", GU-73); `.hudturningindicator(shared)` is read by nothing (no turning indicators); every manager element is identified (hud.md "HUD manager and anchors", 2026-12-07): the
      powerup (+0x60, G-10), flag (+0x64, types 10 / 11 / 15), chat and network notifications (+0x68 / +0x70, M-03), the
      career indicator (+0x38, X-13) and career map (+0x20) belong to unported modes, and the global map (+0x1C,
      FUN_00287ED0) is drawn only outside live play: alone in app state 6 (the world reload behind the loading
      screen, U-08) and in career's results path (DAT_00619B00 = 2, X-13); closed 2026-12-07 with every in-race element
      drawn (the arrow's lighting stays GU-73); the slipstream turbo bar (hudSSTurbo, manager +0x40) is drawn (hud.md "Slipstream bar", with its charge / full sounds)
      (2026-12-18: corrected the horizontal sampling of the right-hand slipstream and burnout
      meter, FUN_0028CA18. Empty and full captures checked, hud.md "Slipstream bar".)
- [x] U-06 Split-screen HUD variants (closed 2026-12-07: every HUD tune is named by the local player count and the
      player's viewport slot (`<name>_<players>_player_game-player_<slot>`, the anchors `hud_<players>_…`), the
      views tunes by the count (3 reads `_4`), the nitro / slipstream / mirror shared blocks are `SinglePlayer` for
      one player else `MultiPlayer`, and the anchors resolve in the slot's safe area (FUN_00272880: two players
      stacked, three or four in quarters); hud.md "Frame and placement", `hud::Slot`, test in
      `speedometer_anchor_resolves_like_fun_00272d20`. `--split MODE` draws a HUD per viewport from its slot's tunes.
      The disc has anchor files for one and two players only, so a 3- or 4-player HUD loads no anchored elements;
      the local split screen is two players (M-01). Each HUD's car data is the second player's once M-01 adds one)
- [x] U-07 Reward/unlock screens, credits (`credits.csv`), knowledge base (closed 2026-12-08: the reward and unlock
      screens are MenuRewards' pages, `reward01_<lang>` then one `reward_<name>` per individual reward, including the
      ability, rider, vinyl, rims and `zoneunlocked` / `roarunlocked` / `agrounlocked` ones (frontend.md "Rewards
      screen", GU-104); the credits are MenuCredits rolling `bg_options`' `allcredits_PAL` (frontend.md "Credits"):
      the PS2 executable never names `credits.csv` (no string; the file ships beside the tunes unused); the knowledge
      base is the career's profile store (`kb.rs`, progress.md). `CityUnlocked` is a global the garage's help code
      sets on its movie (0x33029C), C-01 / U-04.)
- [x] U-08 Loading screens with tips (partial, 2026-12-06: the generic city loading screens play in the engine
      while the game loads, E-05; 2026-12-07: a `--race` load plays one of the city's arcade movies
      `loadscreen_arcade_<letter><rand() % 5 + 1>` with FUN_001AB138's `_global` values (City, Mode, ModeID, Game,
      GameID, Racetype, RacetypeID, NameOfRace and the career fields' constructor defaults; `loadscreen.rs`,
      frontend.md "Loading screens"); Restart / Next Race load as a race (type 2, FUN_001A6798, GU-158; corrected
      2026-12-14: type 0 is the race editor's load, FUN_001A6050). The career screens
      (`loadscreen_career_*`) are ported (2026-12-08, frontend.md "Loading screens", GU-95), and the garage's
      (`loadscreen_garage_*`, `NameOfGarage`, 2026-12-13, E-05); the tips are each movie's own script, played as
      the movie plays them (E-05). The front end's own loads (types 3 / 5) ported 2026-12-15 with U-03, GU-165.
      Closed 2026-12-15: every offline type (0..5) is ported; the network screens (`loading_network_*`, type 2 with
      session +0x108) need a network session and go with M-04; the movie's `transition` (app state 4) is
      ported with GU-165)
- [x] U-09 Mouse support in menus, PC-friendly options screens (graphics, controls)
      - Mouse in menus: ported (2026-12-08; `mouse_menu`, `PauseMenu::row_at`; frontend.md "PC keyboard and mouse").
        Hover selects, a left click is cross, a right click triangle; a hover-picked row pins the
        list's scroll, and the wheel steps the selection.
      - Value rows by mouse: a left click on a value row's left / right half steps it (`PauseMenu::click_side`).
      - PC options screen (2026-12-08): MenuGeneral's port line `PC Options` (screen 0xF0) with the graphics,
        HUD aspect, mouse steering and gearbox settings (frontend.md "PC keyboard and mouse"). Since
        2026-12-22 each step applies without a restart (`App::apply_pc_option`; every line stepped in the running
        game, the window's size read back from Windows for the resolution and window mode).
      - Keyboard rebinding (2026-12-08): MenuGeneral's port line `Keyboard Config` (screen 0xF1) on the controller
        screen's layout: `Load: PC Default`, then each PC map action with its keys; cross waits for a key (Escape
        cancels), square / Delete clears, triangle saves `key_bindings` (`App::update_key_config`).
      - Live check (2026-12-08): the windowed game driven by `--input-script` through the window's own handlers
        (the user's desktop not touched): title → save select by keys, right click back, mouse into the main menu,
        Options, PC Options (MSAA stepped by both halves), the wheel to Keyboard Config, a key captured and cleared,
        and the race pause by hover and click. It found the centred list scrolling a hovered row away from the
        cursor (fixed by the pin). OS-level input (a real mouse) is the same winit events.
- [x] U-11 PC-only: keyboard mappings in the options, and keyboard keys in place of the pad's buttons (2026-12-22, asked
      for by Kieran; frontend.md "PC keyboard and mouse")
      - `Keyboard Mappings` stands under `Controller Mappings` in the front end's options and the pause menu's: 40
        actions for driving and the menus, saved in `key_bindings`. The keys the port had fixed in code are bindings.
      - While the keyboard is in use every button prompt shows the bound key as a picture of a key: text in the five
        languages, the movies' button pictures and plates, the HUD's map prompt, the race markers and the subtitles.
      - Checked in the running game (driven over `--control`): both options screens, a key captured, kept after a
        restart; main menu, arcade, cheat codes, garage, colour shop, nav system, race editor and its help, race
        marker and map prompt (English and German; the prompt forced by a throwaway build, as no save at hand
        announces a race); pad to keyboard and back. By unit test only: the subtitles' button names, the other
        languages, the vinyl editor's pictures.
      - The tutorials' films show a pad on film, which stays.

## 14. Cameras, cutscenes and video (`K`)

- [x] K-01 Chase cameras per car (`.camtrackcs` chase1-4, reverse), bumper/POV cameras (`.campovcs`) (camera.md):
      chase1..4 follow the traced camTrackCS update with collision (its own open values: GU-07). Switching:
      FUN_00514668 loads slots 9..14 as POV, chase1..4, reverse; FUN_00517490 uses slot 9 + index (player +0x48); a
      CAM_UP press (FUN_00517638) moves the index i → i − 1 with 0 wrapping to 4 (chase1 → POV → chase4 → 3 → 2). The
      transition (`camera::blend_views`, FUN_0031F508) blends over the new camera's BlendTime with mode 3 easing
      scaled by the old camera's BlendGoal, angles lerped with ±π wrapping, pivoting on each camera's view ray at its
      distance to the car (exact at both ends); the old camera keeps updating. The POV camera (FUN_0051AFD8 →
      FUN_00591408): car · Offset (Offset.z within the wheel mounts) on the car's axes turned by the pitch +0x190
      (target 0 in free driving), FOV SSFov, near 0.1, CollideRadius sphere push-out; index 0 clears car +0x13C, which
      makes the car draw FUN_002FD818 skip the model passes 0x2FDC48..0x2FEF48 (the engine hides the car model; the
      tail still sets light / fog state and queues car +0x308 into the sorted list DAT_006146BC via FUN_001D7888, a
      lead for R-17). LOOKBACK (FUN_00515900): the POV looks back (ReverseOffset, yaw π) or the view cuts to the
      `_reverse` camera (random ±22.5..67.5° yaw while airborne, player +0x50 from options +0x288 = 1); release cuts
      back and re-activates the kept camera (FUN_00591B50 snap). Missing tune fields take the camTrackCS constructor
      values (FUN_0051C580). The jolt, POVJitterAmp and the slow-motion reset FUN_0051C208 are inert in free driving.
- [x] K-02 Camera effects (`camfx`), shake, speed FOV (camera.md "Camera effects"): the camFX blocks and their
      apply FUN_00518DD8 are ported (`camfx.rs`); in free driving the DrivingRumble block runs every frame with the
      speed-based scale from the car pack's rumble values (exported as `drivingRumble`), applied to the active camera
      (a chase camera smooths from the shaken state; roll added to the chase camera, approaching 0 at AppRot). The
      timed Shake start (FUN_005194C8) is ported for the special cameras; Rumble only starts from an event handler.
      The speed FOV is the chase cameras' sense of speed (K-01). Gate conditions: GU-32
- [x] K-03 Story cutscenes played in-engine with audio and subtitles (2026-12-14: the story / tutorial / reward
      scenes are PSS movies (K-04; the `cutscene/` scenes are race starts, cutscenes.md, and carry no audio). Their
      subtitles are traced, movies.md "Movie subtitles": two subtitle objects per movie (`<name>` in `minidub`,
      centred, white / pale-blue thought; `<name>_h` in `bigstencil`, left, orange), `_tut` files when the
      subtitles option is off, the language column map, the clock and line stepping, the box from the files'
      `position` / `size`. Ported 2026-12-14: `subtitle.rs` loads both files per movie (`_tut` with the option
      off) and the movie draw lays the current line out in the object's font and box over the picture; checked in a
      windowed run of `story/sgameint` with the option on (the line centred and wrapped in `minidub` at the bottom
      of the picture))
- [x] K-04 PSS video playback (intro, tutorials, story, rewards) — decode MPEG-2 or pre-convert in tooling:
      `mc3de movies <VIDEO> out/engine/movies --engine` pre-converts with ffmpeg to `.mjv` (JPEG frames) + `.wav`
      (the game's IMA decode); the engine plays them with `--movie name[,name]` / `--intro` (`mc3::movie`, GU-28)
- [x] K-05 Replays and camera (X-22, replay.md sections 4-5). Verified a 1,800-frame City Loop replay
      with zero car drift and tested frozen-time orbit separately. No selectable free camera or photo mode
      found in the PS2 game. Remaining replay differences tracked in GU-122.

## 15. Saves and options (`S`)

- [x] S-01 Save format for career/garage/options (new PC format, versioned)
      GU-67 Autocross personal best restored at race start, retry and profile reload. Beachcross results
      now keep the profile name and rank against timed rivals. See pc-save.md and race.md.
      2026-12-20: each profile keeps its own options (`options`: controls, camera, HUD, audio, subtitles, hotkeys,
      language), loaded and reset as FUN_001B07C0 / FUN_00577980 do and carried by the PS2 import and export
      (pc-save.md "Options").
      Closed 2026-12-20: every writer of the two changed flags (career +0x20, DAT_006F2CBC) and every caller of the
      save request FUN_001B0068 is accounted for (pc-save.md "Save points"). Ported from that audit: a garage car
      picked in a car select becomes the current slot (FUN_00347F10), the in-race tuner's grip stays with its slot
      (FUN_00353218), and loads keep the profile's unsaved changes. Checked live across two sessions. The garage
      configuration fields the car uses all round-trip. The card error boxes have no PC cause.
      (started 2026-12-08: `saves/<profile>.json` in the per-user folder, version 1, docs/formats/pc-save.md,
      `save.rs`: profile name, garage slots (car, profile name), current slot, money and the career stream's typed
      fields; `--profile NAME` loads it (or writes a new one) and MenuCareer / the arcade car select read its
      garage; the save game select (screen 0x28) lists the profiles after the title and loads the chosen one, and its
      name keyboard (screen 0x11) makes a new one; open: the slots' configuration records, options, writing from the
      game's save points, a PCSX2 look check of the keyboard; 2026-12-08: a new save whose name has a file is refused
      ; 2026-12-08: the slots keep the `.carcfg` their record came from (`config`, a reward car's) and the career and
      arcade starts load it; the profile's car records (spent money, performance bits) are saved per vehicle (`cars`),
      the reward handler filling the car's record
      with the keyboard's duplicate-name warning FUN_00586098, which the PS2 uses only for race editor names — its
      card slots need no save-name check — frontend.md "Keyboard"; the menus' `UI_*` sounds are not played, U-03;
      2026-12-08: the statistics table is in the save (`stats`, loaded with it, cleared for a new one) and the race's
      save point is ported (race state 10's enter FUN_003EE418: one local player, a save loaded, changes marked;
      pc-save.md "Save points"); 2026-12-08: the manual save (the game options' `CM_ManualSave`: the save select in
      save mode, overwrite with `PM_Overwrite` or a new name from the keyboard; an overwrite keeps the slot's
      profile name since the engine's files are named by profile, frontend.md "Save game select");
      2026-12-16: optional per-slot performance saved at garage exit and on reward creation. Two copies of
      the same model round-tripped through PS2 folders and loaded with distinct physics (pc-save.md).
      (The visual config and change tracking left open there are closed above.))
      (from G-12: `rimbuk` / `kubmir` step the profile's money +0xAC0, `Cheat::Money`)
- [x] S-02 Optional import of a PS2 memory-card save (`.ps2`/`.max`/`.psu`) into the PC format
      (2026-12-08: `mc3 --import-ps2-save <BESLES-53717name folder>` reads the card's save folder: the stamp check,
      the options' profile name, nickname, garage slots and car records, and the career stream through the career's
      own load order (`Fields::from_stream`, every byte read), into a new PC profile (pc-save.md "PS2 import"; an
      existing profile is not replaced). Decision: the container formats (`.ps2` card images, `.max`, `.psu`) are
      third-party tool formats, not the game's; the folder is taken out of them with a card tool or a PCSX2 folder
      memory card, so only the folder is read. Round-tripped with `--export-ps2-save`; no real PS2 save was available
      (none on the PCSX2 cards).)
- [x] S-03 Autosave and multiple slots
      (2026-12-08: multiple slots are the save game select's profiles (S-01); the race's save point writes
      the loaded save; the game options' `autosave_off` line sets the save manager's name to `startsaving`
      (FUN_0034FF00), shown as `autosave_on`, and a save point without a save logs `IO_JustActivatedSaving_Error`
      (pc-save.md "Save points"). The save message MenuSaveMessage (screen 0x15) is traced: it shows while the card
      write is pending, and the engine's write finishes within the save point's frame, so it is not drawn (decision,
      pc-save.md "The save message"). The garage exit's save point (FUN_00332578) moves to C-01 with the garage.)
- [x] S-04 Options: audio, controls, display, difficulty, units (mph/kmh), language
      (closed 2026-12-08: the executable's 65 `CM_` option strings hold no units, difficulty or display lines, so the
      game's option screens are all those below; the display options are the PC's, PC-03. Of the rest, the arcade
      set-up's `CM_Game_Version_Classic` / `_SE` show only in network modes (DAT_00617AE0 ≠ 0, FUN_0033ECC0), Change
      Vehicle's screen (`CM_RestartNewCar`, FUN_00363A40) is U-04, the front-end city camera is U-03, the world icons'
      colour GU-94 and their per-view sets M-01.)
      (partial 2026-12-08: the options screen MenuGeneral (screen 7) is ported from the main menu (U-03); its
      `CM_AudioOptions` link opens MenuAudio (screen 9, `Paused::audio_options`): the SFX / Music / Voice / Player
      Vehicle volumes (tenths, wrapping 0..10, FUN_00384278 etc.) and the sound mode (GU-89), kept in the settings
      file (`game_volumes`, `sound_mode`, saved on triangle) and used as the sounds' category multipliers the next
      time sounds are set up (the race's `GameAudio`); speech now takes the Voice option. In a race the pause's
      Options opens MenuGeneral with its in-race items (`frontend::race_options_items`: the tuning line while
      racing, the controller line unless the hydraulics are on; back to the pause list; frontend.md "Pause"), and
      its Audio / HUD / Camera / Game links open those screens over the pause with their in-race lines
      (`option_items`, `App::open_race_option_screen`, `--pause --options --audio-options` etc.): the leading music
      channel (FUN_00384338 → FUN_001AD8E8, `music_channel`, live), `CM_Hud_On` / `_Off` (`Game::hud_on`, reset each
      load), no default camera, no manual save; left / right step the values and back saves them. The controller
      line opens MenuCtrlConfig over the pause on the ingame `controllerconfiglist.ui` / `menuctrlconfig.ui`
      (`App::open_race_ctrl_config`, the front end's `ctrl_config_step`; leaving keeps the map and rebinds the pad,
      `--pause --options --ctrl-config`). The tuning line opens MenuIGTune (screen 0x3A, frontend.md "In-race tuner"):
      the Drift Factor / Traction / Friction Bias sliders over carcfg +0xD5 / +0xD3 / +0xD4 (`frontend::IgTune`,
      `CarSim::set_grip` re-tunes the car live), reset, test (back to the race) and exit (kept for the next loads,
      `Args::grip`; the port's save has no config bytes, so it lasts the session), `--pause --tuner`. Its test drive
      reopens it (front end +0x2C +0x120: the next pause opens the tuner unless the race is over, cleared by Exit;
      `Game::tuning`) and its list is centred (column 2's AlignmentH, list +0x58 +0x34); the ui's per-city `Lookat` /
      `Target` are the front-end city camera (U-03, frontend.md "Front-end city camera"). `CM_Hud_Options` opens
      MenuHud (screen 8, `Paused::hud_options`): the 3D arrow (`hud_arrow`, applied at the next game load), the
      rear-view mirror (`rear_mirror`), the mini map rotation (`minimap_rotation`; off keeps north up, FUN_002868C8 /
      `HudInput::north_up`) and the icon transparency (`icon_transparency`: the racers' world icons
      FUN_002FF480, ported as `icons`, race.md "World icons"; their depth test is chosen at the game load). `CM_GameOptions` opens
      MenuGameOptions (screen 0x41, `Paused::game_options`): the steering sensitivity (`steering_sensitivity`, live),
      the movie subtitles (`movie_subtitles`, for the cutscenes, K-03), the vibration (`vibration`); its
      `CM_ManualSave` opens the save list (S-01) and the autosave line switches autosave on (S-03).
      `CM_Camera_Options` opens MenuCamera (screen 0x3C, `Paused::camera_options`): the default camera
      (`default_camera`, reset 2: the player now starts on chase2, as the game's camera slot DAT_006F2CD8 gives it;
      the golden references were refreshed), the cinematic camera (`cinematic_camera`: the look-back's random yaw
      in the air), the hill camera (`hill_camera`: the left stick's Y lifts and pitches the chase camera, +0x1B0 / +0x1B4) and the camera
      shake (`camera_shake`: the camFX). `CM_LanguageSelect` opens MenuLanguage (screen 0x3B,
      `Paused::language_select`): cross on a language saves `language`, reloads the strings and rebuilds the main
      menu and options screens in it (the boot-time language select, DAT_00617BA8, only follows an OSD language the
      game lacks; the PC has no OSD language, so it is not entered: decision, frontend.md "Language select"). `CM_Cheat_Codes`
      opens MenuCheats (screen 0x32, `Paused::cheat_codes` with `NameKeyboard::for_cheats`): the on-screen keyboard
      (24 characters, punctuation and shift on), an accepted text checked by FUN_0034A4B0 (`cheats::lookup`), a
      match applied (`Game::apply_cheat`; the money codes change the loaded profile's money) with `CC_OK` for 3 s,
      no match `Sorry` for 1 s (the message box at 80, 165, scale 1.2, centred); the R2 hotkey column (five codes a bank, stored with `KB_Set` in the
      `cheat_hotkeys` setting) is in too.
      `CM_Credits` opens MenuCredits (screen 0x42, `Paused::credits`: `MenuOptionScreen` 4, `video` `pal`,
      `Showcredits` 1; the credits roll once the Flash player's member names became case-insensitive, as
      FUN_0020BEC0's). The controller screen MenuCtrlConfig (screen 0x0C) is traced (frontend.md "Controller config
      (MenuCtrlConfig)") and ported from the options screen (`CtrlConfig`, `Paused::ctrl_config`): the two-column
      `ControllerConfigList` (the centred list's visible window, FUN_0058A1B0, and moves that skip the headers),
      the presets (`MB_ConfirmResetMapping`, Accept / Cancel), the capture (`controlmap::capture`) and its rules
      (`controlmap::assign`, FUN_003834B0), square clearing an action, triangle saving `pad_bindings` (the pad map
      rebound; `MB_ConfirmUnmappedControls` first when a row is unmapped; the unmapped rows draw no marker, GU-90);
      the capture's dimmed list, a refused input's flash and the lists' scroll slide (with the extra rows and the
      scissor) are in too; frontend.md "Audio options (MenuAudio)" /
      "HUD options (MenuHud)" / "Game options (MenuGameOptions)" / "Camera options (MenuCamera)" / "Language select
      (MenuLanguage)" / "Cheat codes (MenuCheats)" / "Credits (MenuCredits)")

## 16. Multiplayer (`M`)
 (the rear-view mirror option +0x298, the `rear_mirror` setting, GU-62)
- [x] M-01 Local split-screen (2 players), all supported modes (partial 2026-12-07: open 2026-12-08: the racers' world icons are one set for every view, player 0's (race.md "World icons"); `--players N` (session +0x50)
      starts players 2..N on FUN_003DC558's start grid (race.md "Reset points": two columns 2.5 m apart, rows 6 m
      back, player 1 moved too). Each extra player is a racer in the race (`OpponentCar::local`): the player's car
      model, paint and tune, its pad's controls through the player's car path (start line, checkpoints, hydraulics,
      nitro / slipstream), and a chase camera with the player's tune. Each view is drawn in the session's layout
      (two players stacked, layout 2; three or four in quarters), each with its slot's HUD, in the window and in
      `--shot`. The rear-view mirror is off with more than one player, as FUN_00292CA0's +0x51 requires one. The
      layout's writer is FUN_0034C870 (MenuCustom's GO, multiplayer.md): set-up +0x54 = 0 with one player, 2 with
      two (stacked), and any other count asserts, so 3 or 4 players are not reachable from the disc; two players
      cap the opponents at 3 and take controller index i (2026-12-20: `--race --players 2` without `--opponents` kept all
      of the file's racers, whose second row ran into the parked players at the go; it now takes the cap too; the menu
      path always had it). Each HUD shows its own player's car (speed, revs, gear, damage,
      nitro, map position) and race record (checkpoints, laps, place); the map shows the AI racers, then the other
      local players in player order (FUN_0027E7A8: the racers' icon and colour +0x40, moved onto the map's edge). Each local player's HUD has its own splash queue (FUN_003ED650
      queues the countdown on every local player's HUD +0x50; their time bonuses and result splashes go to their
      own), drawn in its viewport (hud.md "Splashes": centre at viewport x + w/2, y + h · Height, Height ≥ 0.272
      with several players, images 50 lower with two). Their lap-counter messages (Final Lap, Best Lap) too. Their splashes play their own sounds
      (each HUD manager's splash has its own sound object, FUN_00449AF8 in place, played by FUN_00297090; the
      countdown therefore plays once per HUD). 2026-12-21: MenuArcade's `CM_<n>_Players` steps 1..min(2, controllers)
      (FUN_0033DF48, `frontend::step_players`) and the GO carries it into the race; the frame step is capped at 1/20 s
      with two players (FUN_001A7288 / FUN_001A7000, `max_step`); player 2 races its own car from its arcade row
      (FUN_004B6BD8's copy, `local_car`; GU-175 resolved); autocross keeps each local player's splits and delta
      (FUN_003F26C8, `Autocross::others`); each view draws its own world icons (FUN_003DB3E8 per view); any local player's start pauses and only that player's resumes (FUN_003EA310, +0x220;
      every pad moves the menus, GU-177); player 2 has its own pad map (options +0x140, `pad2_bindings`) and press
      edges, and the in-race controls screen edits the pausing player's. Closed 2026-12-21: every gap in multiplayer.md is done; the last, two-player
      replays, desynced because the pre-race skip was not taken in the replay (FUN_003ED320 0x3ED3C4 has no replay
      test), verified by `--replay-check 1200` in autocross and capture the flag. A second physical pad was not
      driven; pad n is the same gilrs path as pad 1 by index. (2026-12-07: each has its own camFX, the player update's
      DrivingRumble from its speed, its slipstream fire's Shake, applied to its camera or its transition view; no player activates a special ability in
      split-screen — 0x513BE8 takes the IN_ZONE press only when DAT_00619B10 +0x50 is 1 — and the look-back and
      ability time warpers are disabled with several players (FUN_0051C150's enabled flag), as now ported;
      CAM_UP from their pad steps POV / chase1..4 with the player's cut / blend (FUN_0031F0D8, FUN_0031F508); LOOKBACK looks back as the player's; their
      damage response, wreck and recovery run as the player's; each gets the finish mode on finishing or timing out
      (its own timed-race clock, FUN_003DE380 per player), and the race goes to state 6 only once every local
      player is done, FUN_003F4D10); their cars' sounds in the player's groups (0x50C7E0: Player Car for every car not a network
      game's remote player; vehAudio +0x11, set with several players, only skips the chopper turbo duck), each
      with the player's vehicle audio (`CarAudio`) from its own pad and car — with several local players the setup
      FUN_002CFB40 builds no turbo, gear shift, backfire, suspension or wind for any car, player 1's included
      (session +0x50 = 1 tests; `CarAudio::split_screen`), so engine, tyres, impacts, horn / siren and boost; and each
      its own exhaust effect (car +0x214: smoke, backfire flames, nitro; skipped while its own view is POV); each local player's camera a listener (FUN_0044BDE0 from each player update, voices on the nearest,
      FUN_0044B6E8); network-game placement)
- [x] M-02 Decision on online play: **port as-is, revisit networking after the port is complete** (2026-12-01).
      Until then the network menu entries are hidden or show "not available".
- [x] M-03 Network menus hidden/disabled cleanly (no DNAS/GameSpy calls, no dead-ends in the front end)
      (2026-12-08: the main menu's `CM_Networking` is the only way into the network screens (screen 0x1E). It needs
      App +4, which App_Init sets when `dev9.irx`, the network adapter's driver, loads (FUN_001F7350). The port has
      no PS2 network adapter, so `MainMenuContext::network` stays false and the entry is hidden as on a console
      without one. The network variants (pause `Community` / `ReturnToLobby`, the online set-up items, the lobby)
      need a network session and are not built; the engine makes no DNAS or GameSpy calls; frontend.md "Main
      menu")
- [ ] M-04 (After the port) Networking revisited: LAN/online lobby, sync model, race and powerup modes
      (deferred, 2026-12-13: the user's call — networking will be modernised later along with other new features, so
      it waits until they pick it up again)

## 17. Localisation (`L`)

- [x] L-01 English, French, German, Spanish, Italian text and UI: closed 2026-12-07. The `language` setting
      (`--language`; en / es / fr / de / it, the game's slots 0..4 and the codes of 0x616070, strings.md) picks the
      string tables (`<table>.<lang>.json`, only that slot, as the game loads it), the Flash `lang` global of the
      loading and pause movies (0x1AC190: FUN_002BDCB8(DAT_00619AF8)), the `ui/ingame/<lang>` tunes and the HUD's
      `msg_go_<lang>` splash (FUN_00295830). Checked headless with `--language de --pause` (heading "SPIEL
      PAUSIERT", the German items). Screens not ported yet take the same tables when they come (U-03 …); the
      localised legal screens and subtitles are L-03; the `reward01_<lang>` packs U-07.
- [x] L-02 Japanese (fonts, text) if present on the PAL disc: not present. The string tables carry a Japanese block
      (language 6; strings.md), but the game draws it only from `fontsj` (0x4B7278), which the PAL disc does not
      contain, and the `fonts/*.fonttex` glyph sets stop at U+3007 (strings.md "Japanese text", F-95), so the PAL build
      cannot show Japanese and there is nothing to port. Closed 2026-12-07.
- [x] L-03 Localised legal screens and subtitles (U-02, K-03, A-07). Checked the five PAL legal packs
      and story and forced tutorial cues in all five languages. Speech has no separate subtitle path.
      Movie rendering: GU-163.

## 18. PC-specific improvements (`PC`)

- [x] PC-01 Any resolution and aspect ratio (incl. ultrawide) with correct HUD layout: closed 2026-12-07. The 3D view
      takes any window size and keeps the vertical FOV, as the PS2's 16:9 option does (camera.md "Projection", R-22).
      The 2D layers (HUD, pause menu and its movie, loading screens) draw the 512 x 448 frame into `hud::frame_rect`:
      by default the frame's 4:3 display shape, centred (gauges stay round at 16:9 and 21:9; checked headless at
      2560 x 1080 with and without the pause menu); `hud_aspect` "stretch" (`--hud-aspect stretch`) spreads it over the
      window, which is what the PS2's 16:9 mode shows (FUN_00527DE0 changes only the 3D aspect factor DAT_0061C318;
      the HUD keeps frame coordinates, the only reader being FUN_0028B7D0, an icon width / DAT_0061C318 in the
      four-icon counter of vtable 0x626250's class, not ported). A PC design choice, since the PS2 had no ultrawide:
      the 4:3 default and the stretch option are both kept. Movie parts placed past the stage (the pause header bar)
      run on to the window edge.
- [x] PC-02 Uncapped/high frame rate with simulation at a fixed rate (no speed-up bugs) (vsync off =
      `AutoNoVsync`, uncapped; the car, chase camera and props step at a fixed 1/60 s with render interpolation
      (E-04); trains step at 1/60 s; engine sound, debris and particles integrate the real frame time; the
      once-per-game-frame tyre-sound and impact logic now runs from a 1/60 s accumulator (`GameAudio::frame_step`),
      and the HUD map's per-draw auto-zoom smoothing s becomes s^(60·dt), identical at 60 fps)
- [x] PC-03 Graphics options: draw distance, LOD bias, shadows, effects quality, PS2-faithful preset (
      `settings.json` has `msaa` (1 = off, as on the PS2, 2, 4 or 8), `render_scale` 0.25 – 2, `fxaa`, `vsync`, window
      mode and backend, so the defaults are the PS2-faithful look. 2026-12-07: `lod_bias` scales the traced car LOD
      switch distances (F-16) and `draw_distance` the camera tunes' far plane (`CameraFar`, 1600 m), both 0.25 – 8 with
      1 = the PS2 (`settings::set_graphics`). The settings file now also controls traffic
      drop shadows and three levels of framebuffer glow and speed blur. Defaults retain both effects and
      traffic shadows. The setting does not touch the player's and opponents' shadows (GU-131). See player-guide.md.)
- [x] PC-04 Fast loading (no disc seek emulation) (the engine reads the exported glTF / JSON / WAV files directly,
      with no disc or seek emulation: a cold start with Atlanta, its collision, a car and 4,549 prop bodies to the
      first rendered frame takes 1.7 s on an RTX 4080 SUPER machine; a city/time/weather switch ~1.2 s (W-01))
- [x] PC-05 Steam Deck / controller-only friendliness (2026-12-08: the PS2 front end is pad-driven, and the port's
      additions take the pad too: PC Options' value rows by left / right, the name keyboard. A pad-only run
      (`--input-script` pad events through the real update, frontend.md "PC keyboard and mouse") went legal screen →
      title → save select (name keyboard opened and cancelled) → main menu → Options → PC Options (window mode
      stepped) → Arcade → a Tokyo race started, driven at 37 m/s by cross → pause → Go to Menus (yes) → Quit Game
      (yes) → title. The PS2 has no exit, so triangle on the title now exits the application (a port addition; the
      PS2's Quit Game still returns to the title). On a Steam Deck the game runs as a Windows build under Proton or
      as the Linux build (E-10); the `Borderless` window mode takes the 1280 × 800 panel and the HUD keeps its 4:3
      frame (`hud_aspect`); Steam Input presents the controls as an XInput pad, which gilrs reads.)
- [x] PC-06 Mod-friendly asset overrides (optional) (2026-12-07): settings `mods` lists folders laid out like the
      exported data folder (`out/engine`); `mc3_assets::overlay` maps every engine file read (`overlay::read` /
      `read_to_string` / `resolve`: scenes, cars, tunes, maps, sounds, strings, HUD images, movies) under the scene's
      folder to the first mod folder holding the same relative path. Files are replaced, not added: folder listings
      (car lists, sound banks) read the exported folder. Checked: a mod `atlanta_midnight_clear.glb` replaces the
      exported scene
- [x] PC-07 PC-only: modern picture options, all off by default (2026-12-22, asked for by Kieran; not PS2 behaviour)
      - Texture filtering up to 16x anisotropic (`Renderer::use_anisotropy`). It was always on at 16x with no setting;
        the PS2 has none (R-23), so it is now off until chosen. MSAA also takes 2x and 8x where the GPU has them.
      - Ambient occlusion and road reflections (`mc3-render/src/enhance.rs`) read the frame's 16-bit depth after the
        scene and the cars, and are drawn before the game's own frame-buffer glow, so its lamps' glow, the light
        trails, the sun, the HUD and the 3D arrow are not touched. They leave the frame alpha (the glow's weight) alone.
        Reflections show only what is on screen, in surfaces facing up below the camera; stronger in the rainy cities.
      - Bloom and sharpening are in the post pass (post.wgsl), before the HUD. The PS2 look leaves all of them out.
      - Settings `texture_filtering`, `ambient_occlusion`, `road_reflections`, `bloom`, `sharpening`, the flags of the
        same names, and lines in PC Options that apply at once. The strengths are chosen by eye, not traced.
      - Checked: with them off and 16x filtering, the eight golden scenes are pixel-identical to the build before; the
        PS2 look's picture is the same with all of them set; each stepped in the running game, then a race; two-player
        split-screen; MSAA 2x and 8x. At 2560 x 1440 on an RTX 4080 SUPER everything at its highest with 4x MSAA took
        9.9 ms a frame against 7.2 ms (`--bench`, Tokyo in rain; runs vary by about 1 ms). Slower GPUs and other backends
        than Vulkan are not measured.
- [x] PC-08 PC-only: DLSS and DLAA, off by default (2026-12-22, asked for by Kieran; not PS2 behaviour)
      - `engine/crates/mc3-dlss` calls NVIDIA's NGX SDK 310.9.1 (DLSS 4.5's model, preset L) on Vulkan. Super
        resolution and DLAA only: frame generation and ray reconstruction are neither called, built in nor shipped.
        Without the SDK the crate is a stub; without the DLL, an RTX card or Vulkan the option reads Off. Building:
        CONTRIBUTING.md.
      - With it on, the scene is drawn at the mode's size with a sub-pixel jitter, and `motion.rs` / `motion.wgsl` give
        every pixel's motion: from the depth and both cameras for the city and sky, from both frames' matrices and
        vertices for what moves or changes shape (cars, wheels, traffic, people, props, dents). A camera cut clears the
        history. It takes the place of MSAA, FXAA and the render scale; the PS2 look leaves it out.
      - Drawn after the upscale at the output's size: the HUD, the 3D arrow, and what has no motion of its own (rain,
        snow, smoke, sparks, glass, debris, water; `Renderer::set_loose`), behind the scene's depth with a soft edge.
        Inside it, DLSS wiped out rain and left smoke trailing.
      - Setting `dlss`, `--dlss`, and a line in PC Options that applies at once. `--dlss-check N DIR` measures it.
      - Checked at 1280 x 720 against a 16-sample picture, eight frames in each of three drives (Atlanta; Tokyo in rain;
        San Diego in tyre smoke); mean error / worst 0.1 % of pixels, of 255:
- [ ] PC-09 PC-only: a browser build beside the Windows app (2026-12-22, asked for by Kieran; not PS2 behaviour) (partial:
      `tools/release_web.py`, docs/engine/browser.md. The page takes the player's disc image and plays from it: raw files
      and sound streams are read in place, models are made by the disc tool when first opened. Played in Edge from the
      real image: set-up, title, new profile, garage and car purchase, first career race with traffic and three
      opponents, pause, stats, Tokyo cruise, save kept over a reload, resizing, removing the game files. The desktop
      pictures are unchanged. Found on the way and fixed for the desktop: `setup` left out most of `out/assets` and
      `out/png`, so a new installation had no loading screens, garage screens, occluders or effect textures;
      `fs_train_alpha` had no value after `discard`, which stopped `--backend dx12`. The movies play from the image's
      `VIDEO/*.PSS` with the engine's own MPEG-2 decoder (movies.md "Playing a PSS as it is"): all 104,936 pictures
      equal ffmpeg's and all 106 soundtracks the export's; boot movies, a story scene and a captioned tutorial watched
      in Edge at 180 fps, skipping and the title's replay of the intro too. Remaining: a gamepad and
      the remembered disc image are written but not tried; busy race views fall to about 34 fps)

        | | Off (no antialiasing) | DLAA | Quality | Performance | Ultra Performance |
        |---|---|---|---|---|---|
        | Atlanta | 0.95 / 28 | 0.76 / 17 | 0.90 / 21 | 1.07 / 25 | 1.41 / 34 |
        | Rain | 0.59 / 20 | 0.56 / 12 | 0.66 / 16 | 0.76 / 20 | 0.95 / 28 |
        | Smoke | 0.29 / 27 | 0.30 / 18 | 0.39 / 26 | 0.48 / 35 | 0.64 / 50 |

        So it is not free of artefacts: the lower modes are softer, and what a moving car uncovers has no history for
        its first frames. Leading the last picture along the motion took the error between frames from 5.85 to 1.16
        (Atlanta).
      - Also checked: off, five scenes are pixel-identical to the build before (split-screen and 4x MSAA among them);
        every mode stepped in the running game, then a race; two-player split-screen; a window; a missing DLL; a build
        without the SDK. Vulkan's validation layer reports only NGX's own images in its first two frames.
      - Cost at 2560 x 1440 on an RTX 4080 SUPER (`--bench`, Tokyo in rain, 200 frames): off 7.0 ms a frame, DLAA 11.4,
        Quality 9.7, Performance 9.4, Ultra Performance 8.9. The processor is the limit there (T-09), so the modes that
        draw fewer pixels do not make the game faster on this card; slower cards are not measured.
      - `tools/release.py` packs it whenever the SDKs are there, with the option still off (Kieran, 2026-12-22: the port is
        for private use). NVIDIA's marks, which its licence asks of a build passed on, are not shown.

## 19. Tooling, testing and QA (`T`)

- [x] T-01 .NET format tests against the extracted disc (34 tests; synthetic + game-data facts)
- [x] T-02 WPF viewer for textures, models, cars, cities
- [x] T-03 glTF export (`mc3de gltf`) for cars and cities
- [x] T-04 Rust tests: asset loading, camera math, tune parsers, physics unit tests (75 engine tests: asset loading
      (glTF scenes incl. car spawn shift and Tokyo city bounds, prop libraries, reset points, fog packs, occluders,
      reflectors), camera (chase approach, collision easing), tune parsers (every exported car physics tune, surfaces,
      control maps, settings), physics (wheel grip, engine, gearbox, drivetrain, bound material blend, prop wake-up);
      data-dependent tests skip without the export, as checked in a data-free clone (T-06))
- [x] T-05 Golden-image render tests (`--shot` vs stored references, tolerance) (`tools/golden.py`: four fixed scenes
      (Atlanta midnight / dawn fly cameras, Tokyo dusk rainy, a 4 s headless drive) rendered with `--shot` and
      compared with references in the git-ignored `out/golden/ref` (game content, never committed; `--update`
      stores them): mean |diff| ≤ 2 and ≤ 1 % of pixels off by > 24. Renders are deterministic (a re-run matches
      exactly). The first Tokyo reference shows a real defect: many buildings untextured and some textures
      decoding as noise (fixed, see W-01 note; references refreshed))
- [ ] T-06 CI: build .NET + Rust on Windows and Linux, run tests that don't need game data (partial:
      `.github/workflows/ci.yml` builds the solution (Windows) or the tool and tests (Linux; the WPF viewer is
      Windows-only) and the engine with `--locked`, then runs both suites. Verified locally in a data-free clone on
      Windows: .NET 40 passed / 25 skipped, engine all passed. Open: the repository has no GitHub remote yet, so the
      workflow has not run, and the Linux build is untested)
- [x] T-07 Export coverage report: every disc file classified and exported/ignored (`tools/coverage.py` →
      `docs/coverage.md`: all 16,893 files of ASSETS.DAT and TEXTURE.DAT by extension, classed from repository
      evidence as read (tooling or engine code names it: 14,599), documented only (2,294) or unhandled (none);
      STREAMS.DAT, BANKS.DAT and VIDEO/ are read whole by `audio`, `banks` and `movies`)
- [x] T-08 [Parity checklist vs. PS2 captures](pcsx2-parity.md) per area. The checklist tracks
      paired recordings separately. Its unchecked rows still need comparison.
- [x] T-09 Performance profiling and budgets (closed 2026-12-07; `mc3 <scene> --shot x.png --bench N` renders N frames headless
      (simulation + sync + render, GPU-waited) and prints mean / p95 frame and simulation times. RTX 4080 SUPER,
      350Z at the garage, 300 frames: Atlanta midnight 10.2 ms mean / 16.6 p95 at 1080p, 10.7 / 16.5 at 4K; Tokyo
      midnight 7.4 / 16.1 at 1080p, 6.6 / 12.3 at 4K. The GPU is not the limit (4K ≈ 1080p); the 1/60 s simulation
      step cost 6.1 ms mean / 12.1 p95 in Atlanta: the bench's breakdown (trains + debris, car, physics step, chase
      camera) put it all in the Rapier step, because ~830 of the 3,809 "sleeping" prop bodies woke on their ground
      contact and kept settling. Fixed with collision groups (inactive props collide only with cars until woken,
      like the game's inactive prop instances; since 2026-12-07 inactive props are fixed bodies, GU-30): step 0.06 ms, Atlanta 3.99 ms / 251 fps at 1080p (Tokyo 3.43 ms /
      291 fps). Budget at 60 fps (16.7 ms): simulation < 1 ms, render < 8 ms, leaving the rest for audio and
      streaming. Also seen: a building-like block on the road near the Atlanta garage: a hole in the road surface
      showing the mirrored reflection geometry beneath (F-32). Per-pass GPU timings (2026-12-07): `--bench` writes
      timestamp queries around the scene and post passes (`mc3_render::GpuTimer`, when the adapter has
      `TIMESTAMP_QUERY`) and prints their means. Atlanta midnight, 350Z, 200 frames: scene pass 0.38 ms at 1080p,
      0.59 ms at 4K (frame 4.24 / 4.42 ms), PS2 look at 4K 0.31 + post 0.035 ms. So the frame is CPU-bound (5,862 draw
      calls and the per-frame sync), not GPU-bound. Profiling on a mid-range GPU is R-26)
- [ ] T-10 Full playthrough QA (career 100%, arcade, split-screen) on Windows and Linux
      (2026-12-22, what is checked on Windows, by script: the career's own records played to the end (every race of
      the four cities won, 59 / 60 / 56 / 78, and all 19 series, saved and reloaded every 25 rounds) reach 100 % career, Tokyo and overall
      (`career_root` test `a_career_played_to_the_end_reaches_100_percent`); a live career from an empty profile
      (first purchase, first race, results, rewards, cruise, save, reload: `tools/career_smoke.py`); a live arcade
      race from the menus (results, restart, replay, next race, exit: `tools/arcade_smoke.py`); an autocross
      (`tools/autocross_smoke.py`); ten race types with 1, 2 and 4 players started, driven, paused, restarted and
      left. Remaining: a person playing it through on Windows, and Linux (E-10, deferred))

## 20. Packaging, distribution and legal (`D`)

- [x] D-01 Distribution model: source + build of the engine/tools; users supply their own disc (no game data shipped).
      Decided and in place (README "Legal", P-06): the repository and its builds hold no game code or data; `mc3de
      setup <iso>` checks the user's PAL disc (SLES-53717) and extracts / exports into the git-ignored `game/` and
      `out/engine/`, which the engine finds by itself. The installer and release builds are D-02 / D-03.
- [x] D-02 Installer/launcher that runs the one-step setup (P-06) and launches the game (2026-12-07: `mc3de play
      [--iso <image>] [--game] [--out] [-- engine args]` runs `setup` when a disc is given (it resumes and skips
      up-to-date exports, P-08) and refuses with a hint when the data folder has no `atlanta_collision.glb` and no disc
      was given; then it starts the engine (beside the tool, else a development tree's `engine/target/release`, else
      PATH) with `--data <out>`. The release archive's `play.cmd` calls it. Installer: the release is an unzip-and-run
      folder, no system install)
- [x] D-03 Release builds for Windows (and Linux), versioning, changelog (2026-12-07: `python tools/release.py`
      builds `dist/mc3de-<version>-windows-x64.zip`: `mc3.exe`, a self-contained single-file `mc3de.exe` (no .NET
      install needed), `play.cmd` and the README / CHANGELOG / notices; tested by unzipping and starting a race
      render from it. One version for engine and tool (Cargo `0.1.0`, csproj `<Version>`; the script refuses a
      mismatch or a version without a `CHANGELOG.md` section), shown by `--version`. Linux: the script has no Linux
      target until the engine builds there; that build is E-10, which adds the target)
- [x] D-04 Original project code under [MIT](../LICENSE). Release archives include LICENSE and
      `THIRD_PARTY_NOTICES.md`, generated by `tools/third_party_notices.py` from `cargo metadata` and the NuGet
      cache: 352 crates (MIT / Apache-2.0 / Zlib / BSD / ISC / Unlicense options) and 5 packages (MIT, Apache-2.0).
      All four workspace crates inherit MIT. The grant excludes game content and third-party components.
- [x] D-05 Clear statement: no Rockstar code or assets in the repository or releases (README "Legal": no code or
      assets in the repository or any build/release, data extracted from the user's own disc into git-ignored
      folders, unofficial and unaffiliated, trademarks of their owners; CONTRIBUTING.md rule 1)

## 21. Documentation (`DOC`)

- [x] DOC-01 Format docs per decoded format (`docs/formats/`)
- [x] DOC-02 Engine map (`docs/engine/overview.md`, `symbols.csv`)
- [x] DOC-03 Engine README with the tooling -> engine asset contract (`engine/README.md`)
- [x] DOC-04 Player guide: setup, controls, settings, troubleshooting (`docs/player-guide.md`)
- [x] DOC-05 Contributor guide: architecture, adding a format, adding an engine system, test data rules
      (`CONTRIBUTING.md`)

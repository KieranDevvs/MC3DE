# Vehicle physics (vehCarSim), traced from SLES_537.17

Work in progress: findings are recorded here as each class is reversed. The code lives in 0x25D000-0x26D000.
Decompile it all with `./tools/ghidra/run-headless.ps1 -Script DecompileRange.java -ScriptArgs 0x25d000,0x26d000,0x261628`
(the output is git-ignored).

## Tune data (car pack, registration FUN_00261628)

The pack root has two car-sim tunes (+0xB4 stock, +0xB8 fully upgraded; tag 0x7A1BB8) and two arcade tunes
(+0xBC / +0xC0; tag 0x7A1AF0). The game blends each pair with t = max(0, (s8)carcfg +0xDD / 100) (+0xDD is 0xFF after the carcfg reset FUN_004ADC38, so such a car gets t = 0, the stock tunes, and then the per-part pass of "Performance upgrades" below; setter FUN_004ADD20, used by the race-opponent `ModValue` and the AI performance scaling) (FUN_002C2FF0 /
FUN_002C41EC → FUN_002E2290 → FUN_002E0308 and FUN_002D8200). The engine, transmission, drivetrain and axle blocks
have no tag; the wheel and aero blocks start with one. mc3de audio exports both sets to ehicles/<vp>.physics.json
(MC3DE.Formats VehiclePhysics).

**The blend** (FUN_002E2290 → FUN_002E0308 for the car-sim tune, FUN_002D8200 for the arcade tune) writes the
car's own copy as stock + (max − stock) · t, field by field:
- the car: ModelOffset, CenterOfMass (FUN_00561280) and Mass .. AirGravity, with DrivetrainType an int lerped and
  truncated (FUN_00261370);
- the wrapper: +0x94..+0xD4 lerped; +0xD8 / +0xDC copied from stock;
- whole blocks lerped: Engine (FUN_00263110), Drivetrain / Freetrain (FUN_00262470), the axles (FUN_0026C4A8), Aero
  (vt+0x0C FUN_0026BAC8), the nitro (+0x80, FUN_002DAC58; NitrosMax an s16, truncated), the slipstream turbo
  (+0x84, FUN_002E16C8), +0x88 (FUN_002CF488), +0x8C (FUN_002D9DB0) and the AI tune (+0x90, FUN_0030C4C0);
- Trans (FUN_00267618): every field, with ManualNumGears (+0x00) and MaxDownshifts (+0x1C) as ints (cvt.w.s);
- the wheels (FUN_0026AE18): +0x0C..+0x6C; Radius / HalfWidth (+0x04 / +0x08) are not blended;
- Arcade (FUN_002D8200): +0x30..+0xC0, then its tail call FUN_0059D6E0 (same arguments, 0x2D858C) blends Turn ..
  Wheelie (+0x0C..+0x2C): every field (corrected 2026-12-14; the earlier note had those five unblended).

Ported as `carsim::tune::blend_tune` (on the exported JSON). Opponents use their `.rac` `ModValue`.

| Offset | Field | Type |
|---|---|---|
| +0x24 | Mass | float |
| +0x28 | Size | vec3 |
| +0x34 | InertiaBox | vec3 |
| +0x18 | CenterOfMass | vec3 |
| +0x0C | ModelOffset | vec3 |
| +0x40 | BoundFriction | float |
| +0x44 | BoundElasticity | float |
| +0x48 | BoundGravity | float |
| +0x4C | AirGravity | float |
| +0x50 | DrivetrainType | int |
| +0x74 | Aero → FUN_0030C2E8, the car-sim wrapper's class (AngCDamp, AngVelDamp, AngVel2Damp vec3s, Down +0x2C, DragSlipstream +0x38, Drag +0x3C) | |
| +0x78 | Fluid (Damp +0x00, Current +0x08, Buoyancy +0x10, MinBuoyancy +0x14, SinkRate +0x18: "Fluid" below) | |
| +0x5C | Engine → FUN_00263208 | |
| +0x60 | Trans → FUN_00267738 | |
| +0x64 / +0x68 | Drivetrain / Freetrain → FUN_002624C0 (AngInertia, BrakeDynamicCoef, BrakeStaticCoef) | |
| +0x54 / +0x58 | WheelFront / WheelBack → FUN_0026B078 (suspension, tyre, friction fields) | |
| +0x6C / +0x70 | AxleFront / AxleBack → FUN_0026C4E0 | |


## Performance upgrades (FUN_002E2300; `carsim::upgrade`)

The owner's re-apply FUN_002C2FF0 blends the tunes at t = max(0, (s8)carcfg +0xDD / 100) and, when +0xDD is −1
(every carcfg after the reset FUN_004ADC38, so the player's; every shipped `.rac` opponent sets `ModValue` 0, 50 or
100), then calls FUN_002E2300(pack root +0x80, car, carcfg), which tunes the car per part from its upgrade levels
(carcfg +0x52..+0x5E, customisation.md "Performance upgrades").

**`vehMods`** (pack root +0xC8, tag 0x7A2590; every pack): pointers to row lists, power +0x0C (7 rows × 0x1E:
exhaust, headers, intake, turbo, engine, computer, nitrous), transmission +0x10 (2 × 0x14: clutch, gear kits),
chassis +0x14 (2 × 0x20: suspension, sway bars), brakes +0x18 (1 × 0x10), tires +0x1C (1 × 0x12). A row is s16s:
+0x00 the category, +0x02 the level count, +0x04..+0x0A the percentage at levels 0..3 (`L1Percentage` +0x06,
`L2Percentage` +0x08; defaults 0 / 50 / 100 / 100, FUN_0030C980; the tires' row 0 / 33 / 67 / 100), then the stat
weights (registrations FUN_0030CB80, FUN_0030CDE8, FUN_0030D148, FUN_0030CF88, FUN_0030D3D8):

| Category | Stats from +0x0C |
|---|---|
| power | `EngineHP`, `EngineRPM`, `GearRatios`, `Drag`, `Wheelie`, `Burnout`, `Nitro`, `Wobble`, `Backfire` |
| transmission | `ShiftTime`, `Boost`, `NumGears`, `GearRatios` |
| chassis | `Spring`, `Shock`, `Drift`, `Turn`, `SSS`, `SimCG`, `Spin`, `Axle`, `Inertia`, `AngDamp` |
| brakes | `BrakeCoef`, `HandbrakeCoef` |
| tires | `Tread`, `Sidewall`, `Compound` |

Each part adds `(short)(weight · pct[level] / 100)` to its category's stats (FUN_0030D5C8..FUN_0030D9C0 with
FUN_0030C9F8 / FUN_0030C9B0; the 350Z's power weights sum to 100 per stat except `GearRatios` 70, which the gear
kits' 30 complete). A stat moves its fields by k = sum / 100 as stock + (max − stock) · k (exported names):

- `EngineHP`: Engine `MaxHorsePower`, `AngInertia`; `EngineRPM`: `IdleRPM`, `OptRPM`, `MaxRPM`; `Drag`: the
  aero's +0x28 (0x2E2494), the base class's field that the wrapper's aero never reads, so it changes nothing ("Aero"
  below); `Wheelie`: Arcade `WheelieAngle`, `WheelieRate`, `Wheelie`, `WheelieLimit`, `WheelieDamp`,
  `WheelieBoostAcc`, `WheelieBoostDuration`; `Burnout`: `WA0`, `WA8`, `WB0` and Arcade `BurnoutRate` ..
  `BurnoutGrip`; `Wobble` (cars, model +0x3814 ≠ 2): Arcade `WobbleAmplitude`, `WobbleFrequency`; `Nitro`: Nitro
  `NitrosMax` (rounded half away from zero), `NitroBoostAmount`, `NitroBoostExp`, `NitroBoostTime`; `Backfire`:
  `WC0`.
- `ShiftTime`: Engine `GCL`, `GearChangeThrottle`, `EngageRPM`, Trans `GearChangeTime`; `Boost`: Engine `BoostHP`,
  `BoostDuration`; `NumGears`: Trans `ManualNumGears` (rounded); `GearRatios` (power + transmission sums): Trans
  `Low`, `High`, `Reverse`, `GearBias`.
- `BrakeCoef`: both wheels' `BrakeCoef` (and, on bikes, the Arcade wobble pair, which a bike never reads);
  `HandbrakeCoef`: both wheels' `HandbrakeCoef`.
- `Spring`: both wheels' `SuspensionExtent`, `SuspensionLimit`, `SuspensionFactor`; `Shock`: `SuspensionDampCoef`,
  `SuspensionDampFactor`; `Drift`: Arcade `DriftThrust`, `DriftDecay`, `Drift`; `Turn`: Arcade `Turn`, `TurnLimit`,
  `TurnDamp`; `SSS`: `W94`, `W98`, `W9C`; `SimCG`: `CenterOfMass`, `WBC`; `Spin`: Arcade `Spin180`, `Reverse180`;
  `Axle`: both axles' `TorqueCoef`; `Inertia`: `Size`, `InertiaBox`; `AngDamp`: Aero `AngCDamp`, `AngVelDamp`,
  `AngVel2Damp`.
- `Tread`: `WC8`; `Sidewall`: both wheels' `TireDispLimitLat`, `TireDispLimitLong`, `TireDampCoefLat`,
  `TireDampCoefLong`; `Compound`: `StaticFric`, `SlidingFric`, `OptimumSlipPercent`.

The hydraulics (`H04`..`H28`) and the air suspension's `R00`, `R08`, `R10`, `R14` take the upgraded tune whole;
the air suspension's `R04` / `R0C` are rebuilt as min(part +0x0C / +0x10 − r, r − (part +0x24 + part +0x30)) + the
wheel's `SuspensionOffset` as the blend left it (the stock tune's: FUN_002E01F8 writes the carcfg ride height
afterwards), with r half the tyre diameter (model +0x12D8 front / +0x12D0 rear) and part = car +8 → +0x314, the body
geometry at pack root +0xA4 (tag 0x7A22F0, given to the model constructor FUN_002F6BF8 by FUN_004167C0 / FUN_0050C098;
no registration found, exported by offset as `Geometry` `G0C`..`G30`; the 350Z: +0x0C 0.41, +0x10 0.48, +0x1C 0.13,
+0x20 0.11, +0x24 0.26, +0x30 0.01). The port does this in `CarSim::new`, which knows the diameters
(`upgrade::air_depths`). Last, both wheels' `StaticFric` / `SlidingFric` are scaled by carcfg
+0xD4 (front) / +0xD3 (rear) / 100 and Aero `AngCDamp[1]` / `AngVel2Damp[1]` by +0xD5 / 100. The reset writes 100
and the `.carcfg` text has no such keys; only the in-race tuner MenuIGTune changes them (frontend.md "In-race
tuner"), setting the config bit 0x80 so the vehicle update FUN_002C35F8 runs the tune build again
(`CarSim::set_grip`).

## Engine

Data (FUN_00263208, defaults FUN_00263098):

| Offset | Field | Default |
|---|---|---|
| +0x00 | AngInertia | 1.0 |
| +0x04 | MaxHorsePower | 500 |
| +0x08 | IdleRPM | 1000 |
| +0x0C | OptRPM | 6500 |
| +0x10 | MaxRPM | 8000 |
| +0x14 | EngageRPM | 1000 |
| +0x18 | GCL (gear-change latency, s) | 0.5 |
| +0x1C | GearChangeThrottle | 0.1 |
| +0x20 | BoostDuration | 1.0 |
| +0x24 | BoostHP | 300 |

Runtime fields (constructor FUN_002625A8, reset FUN_00262740, setup FUN_00262688):

| Offset | Meaning |
|---|---|
| +0x04 | data |
| +0x08 | ω, crankshaft speed (rad/s); RPM = ω·9.549296 |
| +0x0C | power (hp) = torque·ω/746 |
| +0x10 | torque |
| +0x14 | torque at OptRPM (computed at setup) |
| +0x18 | throttle (written from car +0x70 by the input step at 0x25FA68) |
| +0x1C | boost timer |
| +0x20 | power scale (1.0 at reset) |
| +0x28 | vibration angle |
| +0x2C | shifting flag |
| +0x2E | running flag |
| +0x30 | shift timer |
| +0x34 | drivetrain (clutch) |
| +0x38 | transmission |
| +0x3C | reaction body |

Setup-time derived values:
- +0x40 / +0x44 / +0x48: ωmax / ωopt / ωidle, which are the RPM values × 0.10471976.
- +0x4C: clutch-engage ω ramp.
- +0x50 = 1/(ωmax − ωopt)².
- +0x54 = 746/ωopt³.
- +0x58 = 1.6180339 and +0x5C = 0.6180339: golden-ratio factors.

**Horsepower** (FUN_002628A8): MaxHP. While the boost timer runs and the boost flag is clear, it is
MaxHP + BoostHP·(timer/BoostDuration).

**Torque curve** (FUN_00262910), with HP as above:
- For ω ≤ ωopt: T = throttle·HP·(746/ωopt³)·(1.618·ωopt − ω)·(0.618·ωopt + ω). At ωopt this gives HP·746/ωopt, the
  torque of HP at that speed.
- For ωopt < ω ≤ ωmax, the same expression is multiplied by (ωmax − ω)(ω + ωmax − 2ωopt)/(ωmax − ωopt)², clamped at ≥ 0.
- Above ωmax, T = 0.

**Engine braking** (FUN_00262A10): sign(ωidle − ω)·(throttle·HP·746/ωopt)·(ω/ωopt).

**Update** (FUN_00262AF0, per frame, dt = DAT_00618E20):
- **Shift:** when the transmission requests a shift (trans +0x18 ≠ 0), the engine starts a shift with timer = GCL, or
  GCL·0.25 for a downshift (request < 1). While the timer runs, the effective throttle is GearChangeThrottle. When it
  reaches 0, the shift completes (FUN_002674D8(trans, 0)). An upshift from gear > 2 also completes early once
  ω < |wheel ω · new ratio|.
- **Torque:** T = eff·curve(ω) + (1 − eff)·braking.
- **Clutch:** whether it engages depends on ω versus 0.75·ωidle and 1.25·ωidle and on the gear ratio (trans +0x24[gear]).
- **Free revving:** with the clutch disengaged, ω += T/AngInertia·dt, clamped to [0, ωmax]. Not running: ω = T = 0.
  While engaged, the drivetrain sets ω.
- **Power:** +0x0C = T·ω/746.
- **Vibration** (0x262EA0..0x262FE4; `Engine::vibrate`): f = AngInertia·T/T_opt when T_opt (+0x14) > 0, else 0; the
  angle +0x28 moves towards 0.05·f by 0.5·dt, stopping at it; while running (+0x2E) it adds r·2⁻¹⁵·0.034906585 −
  0.0174533 (±1°), r = (seed >> 16) & 0x7FFF of the shared seed DAT_006D5550 (MSVC LCG). The car update's blower kit
  and exhaust tips read it (car-definition.md "Other bone writers").
- **Reaction torque:** in neutral (gear 1) or with the trans flag set, when ω > 1.25·ωidle, FUN_0057B080(−AngInertia·f,
  body) adds a roll acceleration −AngInertia·f·Iz about the body z axis (0x26302C: the f multiply sits in the jal's
  delay slot 0x263040, so it runs; corrected 2026-12-14, earlier read as −AngInertia alone).
- **Boost:** the timer counts down and the boost ends at 0.

## Transmission

Data (FUN_00267738, defaults FUN_00267598):

| Offset | Field | Default |
|---|---|---|
| +0x00 | ManualNumGears (all gears including R and N) | 7 |
| +0x04 | Reverse (design speed, mph) | 30 |
| +0x08 | Low (mph) | 25 |
| +0x0C | High (mph) | 100 |
| +0x10 | UpshiftBias | 0.05 |
| +0x14 | DownshiftBiasMin | 0.05 |
| +0x18 | DownshiftBiasMax | 0.3 |
| +0x1C | MaxDownshifts | 8 |
| +0x20 | GearBias | 0.5 |
| +0x24 | GearChangeTime | 0.8 |

Gear numbering: 0 reverse, 1 neutral, 2.. forward.

Runtime (FUN_00266BA8 / reset FUN_00266CB0):

| Offset | Meaning |
|---|---|
| +0x04 | data |
| +0x08 | engine |
| +0x0C | car sim |
| +0x10 | mode (1 automatic) |
| +0x14 | gear (starts at 2) |
| +0x18 | shift request (+1 up, −1 down, 0 none; FUN_002674D8) |
| +0x1C | time since the last shift |
| +0x20 / +0x21 | upshift block / auto block |
| +0x24[n] | ratios |
| +0x48[n] | upshift RPM |
| +0x6C[n] | downshift RPM with throttle |
| +0x90[n] | downshift RPM off throttle |

**Ratios** (FUN_00266CD8): ratio(mph) (FUN_002670A8) = OptRPM / wheelRPM, where wheelRPM = mph·26.8224/(2π) / wheel
radius (wheel +0x10C of the first wheel, when the car has wheels).
- r[0] = −ratio(Reverse), r[1] = 0, r[2] = ratio(Low), r[n−1] = ratio(High).
- With m = n − 3 and q = (r[n−1]/r[2])^(1/m), the gears in between are r[2+k] = r[2]·q^(k − GearBias·k·(k − m)/m).

**Shift points:**
- For each forward gear i (2..n−2), with g = r[i+1]/r[i], bisect between OptRPM and min(MaxRPM, OptRPM/g) for the RPM
  where power in the current gear equals power in the next. The test is ω·T(ω) < gω·T(gω), with RPM ↔ ω via 2π/60,
  stopping at a 1 RPM bracket.
- From that RPM: up[i] = (1 − UpshiftBias)·rpm, downThrottle[i+1] = g·(1 − DownshiftBiasMin)·rpm,
  downCoast[i+1] = g·(1 − DownshiftBiasMax)·rpm. up[n−1] = MaxRPM; down[2] = 0.

**Manual shifting:** up (FUN_00267128) and down (FUN_002671A8). In automatic mode, down from a forward gear goes to
neutral (1), and from neutral to reverse (0). Changing gear (FUN_002674F0) resets the timer and sets the shift
request.

**Automatic** (FUN_00267230, automatic mode and gear > 1, unless blocked), once the time since the last shift
exceeds GearChangeTime and no shift is in progress:
- gripping = any wheel with slip (wheel +0x168) < 0.9; grounded = any wheel in contact (wheel +0x171).
- Upshift when gear < n−1, engine RPM > up[gear], grounded, gripping, and upshifts are not blocked.
- Otherwise, while gear > 2 and RPM < down[gear] (downCoast when the effective throttle is 0, else downThrottle),
  shift down, at most MaxDownshifts times. Not when airborne.
- The timer advances by dt every frame.

## Drivetrain / Freetrain (driven and undriven axles)

Data (FUN_002624C0): AngInertia +0, BrakeDynamicCoef +4, BrakeStaticCoef +8.

Runtime (FUN_00261AA8):

| Offset | Meaning |
|---|---|
| +0x04 | data |
| +0x08 | ? |
| +0x0C | engine (0 when undriven / clutch out; FUN_00261B50 / B60 engage / disengage) |
| +0x10 | transmission |
| +0x14 | wheel count (max 6, FUN_00261B68) |
| +0x18[6] | wheels |
| +0x30 | ω (axle speed) |
| +0x34 | differential split (1.0) |

**Update** (FUN_00261BA0, per frame):
1. **Brake torque:** B = 50 + Σ BrakeCoef·wheel brake input (wheel +0x140). It uses BrakeStaticCoef when ω = 0, else
   BrakeDynamicCoef.
2. **Drive torque:** D = engine torque·ratio[gear] (with an engine, a transmission and the trans +0x20 flag clear)
   − Σ wheel reaction torque (wheel +0x184).
3. **Locking:**
   - When ω = 0, the brake absorbs D: D ≥ 0 → max(D − B, 0), D < 0 → min(D + B, 0). The axle stays locked if the
     result is 0.
   - Otherwise the brake acts along sign(ω): total = B·sign(ω) + D, and it locks if |D| ≤ |B|.
4. **Inertia:** coupled to the engine, I = engine AngInertia·ratio² + 0.02; otherwise 25.0.
5. **Tyre linearisation:** each wheel is linearised by FUN_00269148(torque, wheel) → (k_i, ω_sat_i, k'_i).
6. **Limited slip:** when DAT_00615B5C (1.25) > 1 and there are 2+ wheels, the left/right split (+0x34) follows the
   wheel torque difference: split′ = split + Σ(reaction₀ − reaction₁)/(ω·(Σk + AngInertia)), per the disassembly at
   0x261F9C (Ghidra's C shows a reused variable instead of ω). It is bounded by a speed-dependent limit: 1.25 at standstill falling to 1.03
   (DAT_00615B60) at |ω| ≥ 50 (DAT_00615B64). It is smoothed by 0.9/0.1 and rescales the paired wheels'
   coefficients.
7. **Implicit step:** ω' = ω + (−total)/(I + Σk·dt)·dt, iterated. Each wheel whose saturation speed is crossed is
   removed from the stiff set, with its k replaced by k'.
8. **Stopping:** a locked axle whose ω' changes sign stops at 0.
9. **Engine coupling:**
   - The engine speed target is −ω'·ratio. Outside [0.5·ωidle, ωmax] the axle speed is clamped back to match.
   - The target is at least ωidle + (ωengage − ωidle)·throttle.
   - Engine ω moves toward the target at (torque at OptRPM / AngInertia) per second.
10. **Wheel spin:** wheel +0x188 = ω·split for the first wheel of each pair, ω/split for the second, and ω for an odd
    last wheel.

## Wheel (partial, in progress)

Field map so far. The meanings are inferred from use in FUN_00269148 and still need confirming against the other
wheel functions (FUN_00269E48, FUN_002646B8, FUN_00265CE8, FUN_00268xxx):

| Offset | Meaning |
|---|---|
| +0x04 | data (FUN_0026B078 fields; the code reads TravelLimit +0x40, TravelExtent +0x44, OptimumSlipPercent +0x64, StaticFric +0x68) |
| +0x0C | body |
| +0x10/+0x1C/+0x28 | wheel axes (up, down, lateral) |
| +0x34 | mount point |
| +0x48 | ground object |
| +0x4C | contact point |
| +0x58 | contact normal |
| +0x64 | surface |
| +0xA0 (u8) | in contact |
| +0xA4 / +0xA8 / +0xAC | contact-point velocity along the contact frame (lateral, longitudinal (negative when rolling forward), normal) |
| +0xB0 | longitudinal slip velocity = +0xA8 + radius·spin |
| +0xC0 / +0xCC / +0xD8 | contact frame (lateral axis, normal, longitudinal axis) |
| +0xE4 | wheel centre: the force point. In contact (FUN_00269148 tail, DAT_00615BA4 = 1) mount +0x34 + normal·(travel − r − squash), travel clamped to [−TravelExtent, TravelLimit], squash = min(0.2r, 0.05·r·load/preload) when positive; otherwise mount − r·(+0x1C) |
| +0x10C | radius |
| +0x124 | grip factor (scaled by DAT_00615BB0 and StaticFric) |
| +0x138 | surface pointer (audio surface id at +0x32) |
| +0x140 | brake input |
| +0x150 | suspension travel |
| +0x154 | normal load |
| +0x158 | suspension velocity |
| +0x168 | slip (audio, automatic gearbox) |
| +0x171 (u8) | contact (audio) |
| +0x184 | reaction torque on the axle |
| +0x188 | spin ω |
| +0x190 | slip ratio |
| +0x1A0 / +0x1A4 | longitudinal damping terms |

**Linearisation** (FUN_00269148(torque, wheel) → k, ω_sat, k′). It runs the contact query (FUN_0057B9C8 body point
velocity, ground velocity via the ground object) and the suspension solve (FUN_00268338 / FUN_00268280 /
FUN_00268440). The travel is clamped to [−TravelExtent, TravelLimit]. It then returns:
- k = r²·(d0 + d1·60), the stiffness of the tyre's longitudinal damping, where r is the radius;
- or a friction-limited k when the grip limit (load·grip·r²/|v_lat|/OptimumSlipPercent) is lower. Then the saturation
  speeds bracket the current spin with (1 ± OptimumSlipPercent)·(−v_lat/r).
Wheels off the ground return k = 0 and an infinite saturation speed.

### Wheel data (FUN_0026B078; defaults FUN_0026ACE0; FUN_0026AE18 lerps two sets for upgrades)

TireDispLimitLat +0x0C, TireDispLimitLong +0x10, TireDampCoefLat +0x14, TireDampCoefLong +0x18,
SurfaceDragCoefLat +0x1C, SurfaceDragCoefLong +0x20, SteeringLimit +0x24, CamberLimit +0x28, WobbleLimit +0x2C,
AxleLimit +0x30, BrakeCoef +0x34, HandbrakeCoef +0x38, SteeringOffset +0x3C, TravelLimit +0x40, TravelExtent +0x44,
SuspensionOffset +0x48, SuspensionLimit +0x4C, SuspensionExtent +0x50, SuspensionClamp +0x54, SuspensionFactor +0x58,
SuspensionDampCoef +0x5C, SuspensionDampFactor +0x60, OptimumSlipPercent +0x64, StaticFric +0x68, SlidingFric +0x6C.

### Static load and spring constants

**Preload** (FUN_00267C90(W, wheel, CoM), applied by FUN_00267D00 / FUN_00267D30, at least 1):
- Wheel longitudinal position z = wheel +0xF8, minus car +0x58 when DAT_00615BA3 is set. Lateral position x = +0xF0.
- p = W·|z + CoM.z|/(2|z|). When |x| > wheel +0x110, it is also multiplied by |x + CoM.x|/(2|x|).

**Spring** (FUN_00267D60(p)), with L = SuspensionLimit, E = SuspensionExtent, F = SuspensionFactor,
D = SuspensionDampCoef:
- +0x114 preload = p.
- +0x1A8 k = (F·E + L)·p/(E·(L + E)).
- +0x1AC k2 = (F − 1)·p/(E·(L + E))/k, the progressive term.
- +0x1B0 c = 2·D·√(k·p). With |k| ≤ 1e-6 instead: c = 0 and k2 = (F − 1)/(F·E + L).

**Tyre contact constants:** m = p/(9.8·BoundGravity), from car tune +0x48.
- +0x1A0 longitudinal stiffness = 2p/TireDispLimitLong; +0x1A4 its damping = 2·TireDampCoefLong·√(m·stiffness).
- +0x198 lateral stiffness = 2p/TireDispLimitLat; +0x19C its damping = 2·TireDampCoefLat·√(m·stiffness).

**Brakes:** +0x144 brake torque = BrakeCoef·p·r·StaticFric; +0x148 handbrake torque = HandbrakeCoef·p·r·StaticFric.

### Suspension solve (FUN_00268440(travel, w, wheel, inContact))

- Travel +0x150; airborne → −TravelExtent. Velocity +0x158 = Δtravel·60.
- Load +0x154 = p + k·x·(1 + k2·x) + c·v, with x = travel + bump·w. The bump (+0x11C) is from the surface, see below.
- **Rebound:** a negative load means the wheel unloads. Load = 0, and travel = (c·prev − TravelExtent·k·dt)/(k·dt + c).
- **Bump stop:** above SuspensionLimit the wheel hits the stop (flag +0x172). When DAT_00615BA2 is set, an extra
  ground impulse is added (FUN_0057A600·0.25·60). When DAT_00615BA1 is set, the body is pushed. The travel is clamped
  to SuspensionLimit (or −TravelExtent) and the load recomputed.
- +0x15C effective stiffness = c + k·dt/w while free.
- When DAT_00615BA0 is set, the load is capped at SuspensionClamp·p.
- Ride-height helpers: FUN_00268248 = SuspensionLimit + DAT_00615BAC; FUN_00268260 = TravelExtent + DAT_00615BA8·r.
  FUN_00268280 / FUN_00268338 give travel bounds from these.

### Surface (FUN_002687B0, the surface at wheel +0x138)

| Surface field | Wheel copy |
|---|---|
| +0x28 friction (grip) | +0x124 (forced to 1 when SurfaceDragCoefLat = 0 and +0x34 > 0) |
| +0x34 drag | +0x120 |
| +0x38 width (bump wavelength) | +0x130 |
| +0x3C height (bump amplitude) | +0x12C |
| +0x40 depth (sink) | +0x128 |

DAT_00615BB8 = 0.25. The `.physicst` field names are from the loaders (city.md "Collision").

FUN_00269148 picks the surface: +0x138 = FUN_004DEFE8(contact) (the bound's material for the hit polygon via the
bound's vt+0x44, else the default material DAT_00618878), replaced by DAT_0070FA60 when the material's class
(+0x04) is below 2. Classes: 0 BASE, 1 SOUND (constructor 0x3A37A0), 2 SURFACE (FUN_003A8FB0); FUN_003A3140 parses
`type:` as BASE → 0, SOUND → 1 for other material loaders. The surface manager's loader FUN_003A9628, however, builds
every physicslib file as a SURFACE: it constructs FUN_003A8FB0, and FUN_003A3250 reads and discards the `type:`
token before loading the block with the SURFACE reader. So the "type: BASE" files (grass, dirt, gravel, sand, snow,
water, ...) are SURFACEs with all their fields, and the fallback only applies to a missing material. A file whose
name already exists (e.g. "default", created by the manager at 0x3A9530 with friction 1, elasticity 0.1, drag 0,
width 1, height 0, depth 0) is loaded into the existing object. The surface update is skipped while the wheel is
out of contact.

- The bump phase +0x134 advances by |v|·dt·(rand + 0.618) and wraps at the wavelength, with |v| raised to the power
  1/DAT_00615BB8 above 1.
- Bump = (sin(7πu) + sin(2πu))/2·amplitude, with u = (phase/wavelength)^DAT_00615BB8. It is scaled by |v|/5 below
  5 m/s.
- With no surface: grip 1 and everything else 0.

### Grip scale (wheel +0x16C; traced 2026-12-08)

FUN_00269148, right after the surface update (0x2695CC..0x26963C): a positive grip g (+0x124) becomes
g + (1 − k)(1 − g) when the wheel's scale k (+0x16C) is below 1, else g / k; then g × DAT_00615BB0 is stored back.
The wheel constructor (0x2679E8) sets k = 1. Every frame the car's FUN_002DDBD8 (0x2DEF24..0x2DEF94) writes k into
every wheel through FUN_002DF958: car +0x140 (1.5, the wrapper constructor FUN_002DBF10) when the aero scale (car +8 →
+4) is below 1 or the car is in mode 8 (wipeout) or 2 (wreck), else 10.0 when the override flags +0x16C have bit
0x80 (the Ice powerup, FUN_002F2E58), else car +0x144 (1.0). So a landing or a wreck costs a third of the grip and Ice
nine tenths. Ported (`Wheel::grip_scale` / `scale_grip`, `Car` in vehicle.rs, with the wreck and the wipeout).

### Tyre forces (FUN_00269E48, per wheel per frame)

Contact-frame velocities (set in FUN_00269148): **v_lat** = +0xA4 along axis A (+0xC0); **v_long** = +0xA8 along axis B
(+0xD8), with the sign giving rolling; slip velocity **v_slip** = +0xB0 = v_long + r·ω.

1. **Off the ground:** contact flag +0x171 = 0 and all forces 0. Otherwise +0x171 = 1. With SuspensionDampFactor > 0
   and |normal velocity| > 0.5, a suspension damping impulse goes to the body (FUN_0057AA18).
2. **Slip ratios** (FUN_00267FC0: a/|b| clamped to ±1, 0 when a = 0):
   - s_lat (+0x18C) = v_lat/|v_long|;
   - s_long (+0x190) = v_slip/|v_long|.
3. **Grip curve** (FUN_00267EF0(s)), with o = OptimumSlipPercent and s taken as |s| (clamped to o when SlidingFric = 0):
   - μ = grip(+0x124)·StaticFric·s·(2o − s)/o² (+0x1B4 = 1/o²). This parabola peaks at StaticFric when s = o.
   - For s > o, μ = max(that, grip·SlidingFric).
   - It also returns the skid value: 0.5·s/o for s ≤ o, else 0.5 + 0.5·(s − o)/(1 − o).
4. **Bristle model:**
   - Each direction keeps a displacement: +0x178 longitudinal, +0x174 lateral.
   - Per frame it moves by v_slip·dt and v_lat·dt (FUN_00269DD0). While inside its limit it sticks: the
     displacement grows and the rate is the increment. Outside the limit it slides: the displacement relaxes toward
     the limit by 0.1·|r·ω|·dt (DAT_00615BC4) and the rate is 0.
   - Limits: μ·load·sign/k_long (or k_lat). Past the optimum slip, a direction whose increment still fits uses full
     grip. When both slips are past o, both use the smaller μ.
   - Forces: F_lat (+0x17C) = −k_lat·d_lat − c_lat·rate_lat·60; F_long (+0x180) = −k_long·d_long − c_long·rate_long·60.
5. **Friction circle:** with Fmax = load·μ, if |F| > Fmax:
   - when both directions stick (or both slips are within o), F is scaled to Fmax;
   - otherwise F = −(v_lat, v_slip)·Fmax/|v|.
6. **Outputs:**
   - Skid value +0x168: the larger of the two directions' values when both slide; the sliding one's when only one
     slides; 0 when both stick. This value feeds the audio and the automatic gearbox.
   - Axle reaction torque +0x184 = F_long·r.
7. **Surface drag**, with load' = min(load, SuspensionClamp·p) and surface factor q = +0x120:
   - D_lat = −q·SurfaceDragCoefLat·|v_lat|·v_lat·load';
   - D_long = −q·SurfaceDragCoefLong·|v_long|·v_long·load'.
   - The total force is axisA·(F_lat + D_lat) + axisB·(−F_long − D_long·(1 + sink +0x128)) + load·normal(+0xCC).
     A level object under the wheel shares it (FUN_004F2218, "What a wheel stands on").
   - It is applied at the wheel centre +0xE4 (FUN_0057A8A0), with the matching torque about the body (FUN_0057AC30).
8. **Camber and axle:**
   - Camber +0x164 = sign(x)·travel·CamberLimit, written only when CamberLimit is above −1 and not 0 (otherwise the
     reset's 0 stays; 0x26A8F8..0x26A980). Read only by the wheel draw (FUN_002F8580, car-definition.md "Wheel
     bones"); the axle FUN_0026C190, which would turn the frame by it, is never called (GU-16). `Wheel::camber`.
   - Axle angle +0x13C: with AxleLimit > 0 and in contact, it approaches the ground slope (clamped to ±AxleLimit)
     at 4 rad/s. Otherwise it is the accumulated spin angle (mod 2π). No shipped tune has AxleLimit > 0 (188 wheel
     blocks checked), so it is always the spin angle.
9. **Visual position:** the wheel frame's position +0x34 moves −0.1·clamp(d_lat +0x174, ±TireDispLimitLat)
   (FUN_0026ACC0) along row 0 (+0x10), and along row 1 (+0x1C) by travel − min(0.2r, 0.05·r·load/p) when positive
   (tyre squash), 0x26AA6C..0x26AABC. This runs for every wheel (no early return; out of contact +0x174 is 0).
   `Wheel::frame`.

**Static weight** (wheel setup ending FUN_00267D60): W = 9.8·BoundGravity·mass (car +0x68 → +0xC), with the centre
of mass at car +0x5C. +0x1B4 = 1/OptimumSlipPercent².

Constants: DAT_00615BA0..BA4 = 1, 0, 0, 0, 1 (feature flags; the wrapper sets BA3 = 1 and BA0 = 0 at runtime); BA8 = 1.414, BAC = 0.5, BB0 = 1.0, BB4 = 0.17 (flat-ground
threshold on the contact normal), BB8 = 0.25, BBC = BC0 = 0, BC4 = 0.1.

### Ground probe (FUN_0025FEB8, car-sim vtable 0x625358, called from 0x2DDBC0)

- Each wheel's contact record (+0x48) is cleared. The car's +0x13C state must be 1, otherwise FUN_002608F8 runs.
- **Main probes:** all wheels' main probe segments (wheel +0x44, 0x18 bytes: start xyz, end xyz in wheel space) go
  in one batch, along with the body matrix and CoM, to the collision system: DAT_00619EEC vtable +100, with filters
  car +0x12C / +0xBC / +0xC0.
- **Extra probes:** wheels with extra probes (car +0xC4[i] pairs) are transformed by the wheel matrix (offset by
  +0x108 when wheel +0x170 is set) and queried the same way. Each hit's t is remapped by the wheel's
  (scale, offset) pairs (+0x40) and the nearest kept.
- **Second contact:** the nearest extra hit whose normal differs from the main hit's (|1 − n·n′| > DAT_00615BC0 = 0)
  and whose t < DAT_00641F58 becomes the wheel's second contact (+0x74, 0x2C bytes).
- Contact records are 0x2C bytes: +0x00 hit, +0x10 normal, +0x1C t, …. Wheel +0xA0 = hit.
- With the car's probe radius +0x12C at 0 (its default, 0x25D640) the batch falls to FUN_004E0600, one segment test
  (level vt+0x60) per wheel. The type mask +0xBC is 0xFFFFFFFF (0x25D5BC), so every level object but the car's own
  instance counts; an eliminated racer's is 0x800.

### What a wheel stands on (traced 2026-12-20)

A segment that starts inside an object's bound does not meet it: a box gives its exit face, which FUN_00472A60 rejects
(the end must be behind the face), a capsule returns at once (FUN_0047B400 → FUN_0047BFA8), and a polygon is met from
its front only (FUN_0023BF40). A thrown rider's ragdoll (type 0x2000) is met as any body; its contact velocity is held
to ±20 an axis (FUN_0057E1D8).

Wheel +0x48 is the level instance hit, its +8 the level index (0xFFFF: not a level object).

- **Velocity** (FUN_00269148, 0x269444..0x2694CC): the contact-point velocity is the body's (FUN_0057B9C8: vt+0x40 plus
  the pending position push +0xE4) less the ground's: an active object's (level state 1 / 5, FUN_004E0098) from its
  body's vt+0x40 at the point (FUN_004DB650), any other's from the instance's vt+0x20: a driving traffic car's heading
  +0xE0 · speed +0xEC (FUN_0022A1F0), 0 for the props (FUN_004DF188). An
  18-wheeler's trailer is part of the cab's object until it is physical. The port leaves the
  +0xE4 term out, as Rapier corrects positions itself.
- **Force** (FUN_00269E48, 0x26A6E4..0x26A770): the tyre force with its surface drag, without the normal load, is
  negated and given to FUN_004F2218(own mass, level, index, force, contact point): × m₂ / (m₁ + m₂), then FUN_004F1E88.
  When that returns 1 the wheel keeps the scaled force as well; the load is added after. So an object never takes the
  load from a wheel.
- **FUN_004F1E88**: an active object takes the force at the point for the step → 1. An inactive one (state 2) with an
  activation limit above 1e-6 (its vt+0x28, 0x5E5020) takes it as the impulse F / 30: FUN_004EAFA0 compares |J| with the
  limit (vt+0x70 FUN_004DF520), activates the object past it and applies J · (1 − limit / |J|) → 0. State 0 → 0.
  State 3 (which objects hold it is not traced) compares |F · dt|² with vt+0x90 (FUN_004EBD78).

Ported: `vehicle::wheel_probe`, `carsim::car::Ground`, `Wheel::ground` / `push`, `Props::wheel_push`,
`TrafficBodies::wheel_push` (GU-139).

## Spawn / reset on ground (FUN_002DD2B8)

FUN_002DD2B8(car, matrix): callers 0x2DD6F8, 0x3DE828 and FUN_003FC5B0 (the racer respawn).

1. Ray-cast from 1 m above to 3 m below the matrix position (collision system vtable +0x60, mask 0x800).
2. Build the body frame from the hit normal n: x = normalise(n × the matrix z row), y = n, z = x × n. With no hit,
   n = DAT_006BBC40 (world up) and the position stays the matrix's.
3. Set the body point +0x84 to the hit (or the matrix position) + the car's offset (car +0x50..+0x58) in world
   axes. Ported as `Car::place_on_ground` (the body's centre of mass there).
4. Zero the velocity and angular velocity (FUN_0057C108 / FUN_0057C1D8 with the zero vector 0x6BBC20).
5. If the gear is above neutral, select first gear (2).

**Settling at the session's start** (FUN_001A3D50, from the session reset FUN_001A3AA8 at every start, restart and
replay): 60 world steps with the cars' updates run without input before the first frame, so every car stands on its springs when
the picture comes up. In a race the pre-race state is entered before (FUN_003EB068 → FUN_003ED250 → state 2, FUN_003EDB50), so the
players' cars are held in the start-line mode, also against frenzy's full throttle. Measured in the port (2026-12-22): without it the 350Z rose 0.02 m and a Ducati bounced between
0.01 and 0.07 m in the first quarter second; with it both stand still. `main.rs settle_cars`.

## Axle (FUN_0026C190, vtable 0x6254F8; AxleFront car +0xF0 = whl0+whl1, AxleBack +0xF4 = whl2+whl3)

Data (FUN_0026C4E0): TorqueCoef +0x00, DampCoef +0x04 (defaults FUN_0026C488: 2.5, 0.25). The tune constructors
(0x2612E0, 0x2E0038) allocate both blocks with the defaults before parsing, and FUN_0025E568 builds axle0 when whl0
and whl1 exist and axle1 when whl2 and whl3 exist, passing tune +0x6C / +0x70; a tune without Axle blocks gets the
defaults. Setup FUN_0026BE60:
+0x58 = TorqueCoef, +0x5C = 2·DampCoef·√TorqueCoef (0 when TorqueCoef ≤ 0).

Per frame, an anti-roll bar:
- h(w) = FUN_00268418(w) − squash: travel clamped to [−TravelExtent, TravelLimit] minus +0x118, minus
  min(0.2r, 0.05·r·load/preload) when positive. d = h(left) − h(right).
- If TorqueCoef ≠ 0 and (d > 0.01 with the left wheel in contact (+0x171), or d < −0.01 with the right wheel in
  contact): FUN_0057B080(−(d/(SuspensionExtent + SuspensionLimit)·TorqueCoef + (v_left − v_right)·(+0x5C)), body),
  a roll acceleration about the body z axis (×Iz). Limits and extents are read from the left wheel's data.
- The rest positions the visual axle (+0x10 matrix, camber via FUN_0023F088); it has no physics effect.

## Body frame and centre of mass

- The rigid body's position (+0x84) is **not** the model origin: setup step 7 passes ModelOffset to the hull
  bound's vt+0x28 (FUN_0046BCA8), which stores it as the bound's CG offset (+0x2C) and sets its flag byte +7; the
  collider then writes the instance (model) matrix as body +0x84 − R·offset (FUN_004DAE98). So the body sits at
  model origin + R·(ModelOffset.x, ModelOffset.y, axle-midpoint z), about 0.6 m up on the 350Z, and it rotates
  about that point with the InertiaBox inertia (FUN_00579280: box inertia m·(y²+z²)/12, m·(x²+z²)/12,
  m·(x²+y²)/12). Gravity acts there, and point velocities are taken about it (FUN_0057B868: v + ω × (p − +0x84)).
  The rotation is shared, so FUN_00268D60 can place wheels from the instance matrix or body +0x60.
- **Tyre moments are taken about the instance origin + R·CenterOfMass** (car +0x5C): the tyre force (FUN_00269E48:
  arm = wheel centre − instance position (owner +0x18 +0x34) − R·CoM) and the suspension damper arm. The arcade
  forces use the body position instead: FUN_0059CF50 about body +0x84 + R·CoM, and FUN_0059D0E8 with r = P − body
  +0x84. So CenterOfMass does not move the rotation pivot; it is the reference point for moments. FUN_0057A8A0 /
  FUN_0057AC30 are plain accumulators (body force +0x90, torque +0x9C), so the arm FUN_00269E48 computes is the
  whole story; the port takes the tyre and damper moments about the instance position + R·CoM (car.rs `step`).
  With the 350Z's CoM 0.21 m above the origin (ground level at rest), cornering forces make little roll moment.
- ModelOffset (car +0x50..+0x58, z replaced by the axle midpoint under DAT_00615BA3 in FUN_0025EE00 step 1) is the
  collision bound's offset (bound.vt+0x28), the spawn height (FUN_002DD2B8 sets body +0x84 = ground hit +
  ModelOffset, added in world axes) and the static-load reference (wheel z − car +0x58).
- The constructor (0x5789CC) sets max linear speed +0x20 = 500 and max angular speed +0x24 = 4π (0x41490FDB).

## Aero (FUN_0030BED0, vtable 0x628138; base FUN_0026B3C8, vtable 0x6254D0)

The car-sim wrapper (constructor FUN_002DBF10, every player and AI car: 0x50BE24, 0x416580) overrides the base's aero
factory FUN_0025DF30 with FUN_002DC4D8, which builds its own 0x2C-byte object and data class. (Corrected 2026-12-20:
these notes and the port took the base class's `Drag` +0x28 and Drag·0.001 / Down·0.001. No car uses that object.)

Data (constructor FUN_0030C0D8 over the base's FUN_0026BA28, vtable 0x628120, loader FUN_0030C2E8, stock / max blend
FUN_0030C138):

| Offset | Field |
|---|---|
| +0x04 | AngCDamp (vec3) |
| +0x10 | AngVelDamp (vec3) |
| +0x1C | AngVel2Damp (vec3) |
| +0x28 | the base's Drag: not loaded, its constructor's 0.4 in every vehicle, unread |
| +0x2C | Down: the downforce at top speed, m/s² |
| +0x38 | DragSlipstream: a tucked two-wheeler's drag (0 in the 79 vehicles that are not two-wheelers) |
| +0x3C | Drag: the deceleration at top speed, m/s² (350Z 3.9 stock / 5.1 max) |

Runtime:

| Offset | Meaning |
|---|---|
| +0x04 | scale (1.0) |
| +0x08 | data |
| +0x0C | car |
| +0x10 | flags (bit 0 enables) |
| +0x14 | the drag coefficient in use |
| +0x18 | Down · k |
| +0x1C | the controller input C, set (vt+0x1C FUN_0030BF50) only for a player's two-wheeler (FUN_0050B708, FUN_0050B920) |
| +0x20 | DragSlipstream · k |
| +0x24 | Drag · k |
| +0x28 | drag added by the battle races (below); 0 after a reset (FUN_0030BF60) |

k = 1 / (High · 0.447)² (FUN_0030BF88), High being the transmission's top speed in mph (car +0xB4 → +0x60 → +0x0C).

The update FUN_0030C028 picks +0x14 before running the base's FUN_0026B480: +0x20 with a controller whose stunt button
is held (C +0x28 bit 0) and whose stick Y (C +0x20) is below −0.5, the tuck; else +0x24; 0 after more than 0.25 s in
the air; then + (+0x28). The holder update FUN_002DAEC8 (0x2DB114..0x2DB17C) writes +0x28: 0.0025 with session +0x34
(tag's IT handicap, capture the flag's heavy flag) for a racer with exactly one of holder +0x31 (it / carrying) and
+0x38 (set on every holder once tag has its it), else 0. So the handicap slows every racer but the it, and the heavy
flag its carrier.

Each frame, with speed v = car +0xB0 and rigid body b (car +0x68 → +0xC):
- **Angular damping** (when scale > 0), per body axis i:
  - ω_i = ω (b[0x13..0x15]) · body axis i (rows b[0x18..], b[0x1B..], b[0x1E..]).
  - If |ω_i| > 0.1: τ = −sign(ω_i)·AngCDamp_i − ω_i·AngVelDamp_i − |ω_i|·ω_i·AngVel2Damp_i.
  - If |ω_i| < |τ|·dt, then τ = −ω_i·60, which stops it in one frame.
  - Below |ω_i| = 1, τ is scaled by |ω_i|. It is also multiplied by the scale.
  - Applied about axes x/y/z by FUN_0057B018 / FUN_0057B0E8 / FUN_0057B080.
- **Downforce** (v > 15): F = −(+0x18)·v²·mass·up, with mass b[0] and the up axis b[0x1B..0x1D]. It is scaled by
  grounded wheels / wheels. When some wheels are on their bump stop (FUN_0025F958), the scale is
  1 − bump-stop wheels / wheels instead. Below 1 it also takes the aero scale. Applied by FUN_0057A728.
- **Drag** (v > 10): F = −(+0x14)·v·mass·velocity (b[0x10..0x12]).

Ported (`CarSim::aero_coefs`, `CarSim::tuck`, `CarSim::extra_drag`). Vehicle data exported before 2026-12-20 holds the
unread +0x28 as `Drag` and logs a warning: export it again.

Wheel counters: FUN_0025F918 counts wheels in contact (+0x171); FUN_0025F958 counts wheels on the bump stop (+0x172).

## Fluid (car +0x0C, vtable 0x628188; base FUN_00263378, vtable 0x625410; `carsim::buoyancy`)

A car on a deadly surface (damage.md "Death surfaces") goes through it and floats a metre or two down.

| Slot | Function |
|---|---|
| +0x0C | FUN_00263570, from the set-up FUN_0025EE00: damping +0x324 = tune +0x00, lift +0x320 = tune +0x04 (0.9 in every car read on the PS2; the export has only Buoyancy, which the port uses here) |
| +0x10 | FUN_0030C638: the flag (+0x0C bit 0) cleared, the lock +0x328 = 1 s |
| +0x14 | FUN_0030C6B8, each step: the lock runs down; in fluid the forces, then lift = max(lift − SinkRate · dt, MinBuoyancy) |
| +0x18 | FUN_0030C668: with the lock at or below 0, the flag set and lift = Buoyancy |

- The points: FUN_00263480 lays a 4 × 4 × 4 grid over the bound's box (FUN_0025D950 +0x08 / +0x14).
- The forces, FUN_002635C8: each point at or below the level (+0x10) adds mass · (lift · up − damp · (v − current)), v the
  body's velocity at the point, as a force (FUN_0057A8A0) and as a torque about the car's centre of mass
  (FUN_0057AC30). The current +0x14..+0x1C was zero in every racer read. All 64 points under water make 57.6 m/s² of
  lift and a drag of 16 /s, so a car that comes in at 45 m/s stops within a fifth of a second.
- Every pack has Damp 0.25, Current 2, MinBuoyancy 0.5, SinkRate 0.2 and Buoyancy 0.9 (0.89998 to 0.899994).
- Which update calls slot +0x14 was not found in the disassembly. The port runs it after the arcade controller, before the
  body's step; the order within the step is the port's choice.
- Checked on the PS2 (Sumida Bridges, `circuit_easy01_sumidabridges_race01`, 2026-12-22): racers entered at y −11 and
  27 m/s down, sank to −12.2, rose at 2 m/s and rested at −10.97 with lift 0.9 and at −11.26 with 0.5 (level
  −10.04 / −9.96). A car whose set-up runs again each frame (the carcfg re-apply, FUN_002E3C08 at 0x2E3ED0) keeps the full lift.

## Rigid body (0x57A000-0x57C800; car +0x68 → +0xC)

Layout as read from the accessors:

| Offset | Meaning |
|---|---|
| +0x00 | mass |
| +0x04 | 1/mass |
| +0x08 / +0x0C / +0x10 | inertia diagonal (body axes) |
| +0x14 / +0x18 / +0x1C | inverse inertia diagonal |
| +0x20 | max linear speed |
| +0x24 | max angular speed |
| +0x28 | linear momentum |
| +0x34 | angular momentum |
| +0x40 | velocity = momentum/mass (FUN_0057C170 / FUN_0057C108) |
| +0x4C | angular velocity = R·I⁻¹·Rᵀ·L (FUN_0057C2B8, clamped to +0x24; FUN_0057C1D8 sets it from ω) |
| +0x60 / +0x6C / +0x78 | rotation matrix rows |
| +0x84 | position (centre of mass) |
| +0x90 | force accumulator (FUN_0057A728 / FUN_0057A8A0) |
| +0x9C | torque accumulator (FUN_0057AC30) |
| +0xA8 / +0xB4 | extra force / torque terms (FUN_0057AF60) |
| +0xC0..+0xE0 | accumulators folded at the step |
| +0xE4 | positional push-out |
| +0xF0 / +0xFC | impulse at a point: linear and r×J (FUN_0057A8F0) |
| +0x1AC | physics-instance vtable (+0x34 apply impulse, +0x40 point velocity) |

Helpers:
- FUN_0057AFB0 adds a mass-scaled force: an acceleration.
- FUN_0057B018 / B0E8 / B080 add a torque about the body's x / y / z axis, scaled by that axis's inertia: an
  angular acceleration.
- FUN_0057B000 adds a mass-scaled scalar to +0x94 (the y force).
- FUN_0057B9C8: velocity at a point, plus the push-out velocity (+0xE4·60) along the contact normal when moving into it.
- FUN_0057C558 clamps the linear speed to +0x20.
- FUN_0057C060: step impulse = (F + J_lin)·dt + extra.
- FUN_0057C610 clears the accumulators.
- **Step** (FUN_00579870(dt, body); called from 0x579C7C). In the normal path (+0x1A0 = 0), semi-implicit Euler on
  momentum:
  1. Linear momentum: p += J_lin (+0xA8), then p += dt·F (+0x90); v = p/m.
  2. Angular momentum: L += J_ang (+0xB4), then L += dt·τ (+0x9C).
  3. The speed is clamped to max (FUN_0057C558).
  4. Position: x += dt·v + push (+0xC0).
  5. ω = R·I⁻¹·Rᵀ·L, clamped to max angular speed (FUN_0057C2B8).
  6. Orientation (FUN_0057A318 / FUN_0057A560): θ = pending (+0xCC) + dt·ω. R is rotated by |θ| about θ/|θ|
     (FUN_0023F168; skipped below 1e-6), the instance re-orthonormalises (vtable +0x50), and ω is recomputed from L.
  7. The accumulators are cleared (FUN_0057C610).
- With +0x1A0 set, the step instead uses a coupled implicit solve (FUN_00579E10, inertia-tensor maths in
  FUN_0023xxxx / FUN_0024xxxx). **A free car does reach this path:** the tyre-force step's suspension damping
  (FUN_00269E48 step 1, when SuspensionDampFactor > 0 and |v_normal| > 0.5) calls **FUN_0057AA18(body, J, P, K,
  r)**. That call:
  - sets +0x1A0 = 1;
  - adds the impulse J to +0xF0 and r × J to +0xFC (r = P − position when not given), and sets +0x108 = 1;
  - accumulates the 3×3 damping matrix K = n⊗n · (+0x15C effective stiffness) · SuspensionDampFactor into
    +0x110;
  - adds Kᵀ·[r]× to +0x140 and [r]×·K·[r]× to +0x170 (via FUN_0023E810 / FUN_0023DE58 / FUN_00241478).
  FUN_00579E10 then solves velocity and angular velocity implicitly against these matrices: the suspension damper is
  integrated implicitly within the body step. With A = (I + (dt/m)·ΣK)⁻¹, D = Σ[r]×·K (+0x140),
  E = Σ −[r]×·K·[r]× (+0x170), I_w = R·I·Rᵀ and p = dt·(F + J) (FUN_00579CA0 folds the damper impulse J into F):
  - (I_w + dt·E − (dt²/m)·D·A·Dᵀ)·Δω = D·A·(−dt/m·p) + J_ang + dt·τ, solved by FUN_00241A88;
  - Δv = A·(p + dt·Dᵀ·Δω)/m. The disassembly (0x57A1E0..0x57A280) adds the coupling term; a consistent backward
    Euler would subtract it. The port follows the game.
  - v += Δv, ω += Δω, then L = I_w·ω.
  - The damper (FUN_00269E48 step 1): K = n⊗n·(+0x15C)·SuspensionDampFactor; J = n·SuspensionDampFactor·(+0x158
    suspension velocity)·dt·(+0x1A8 k) when travel < SuspensionLimit, else 0.
- Matrix helpers (verified): FUN_0023E810 a = a·b; FUN_0023EB30 a = a·bᵀ; FUN_002408F8 scale; FUN_00240A88 invert;
  FUN_0023E1C0 a += s·b; FUN_0023DE58 / FUN_0023DD30 a += b; FUN_00241478 replaces each row x by r × x.
- FUN_0057A4B8 applies a pending positional push (+0xC0) to the position and +0xD8.

## Car-sim core vtable (0x625338) and frame order

| Slot | Function |
|---|---|
| +0x08 | FUN_0025D658 (destroy) |
| +0x0C | FUN_0025D978 (reset: FUN_00561010 clears inputs and speed, the components reset, then the instance goes to the reset point car +0x80 (position) / +0x8C (angles) and the body to the velocities +0x98 / +0xA4) |
| +0x10 | FUN_00260E88 |
| +0x14 | input step (0x25FA68) |
| +0x18 | FUN_00260EA8 (applies the body push-out to wheels and attachments) |
| +0x1C | FUN_00260CB8 (wheel matrices into the model) |
| +0x20 | ground probe FUN_0025FEB8 |
| +0x64 | setup FUN_0025EE00 |

Base vehSim (vtable 0x634F38):
- FUN_00561070 sets speed +0xB0 = |v| and smooths the push-out into +0x38 (×0.8 per frame).
- FUN_00561010 resets.

**Per-frame order: FUN_002C3338(owner)** (callers 0x1A3DD0, 0x1A3E1C, 0x325760, 0x3336FC, 0x333944, 0x33842C,
0x3DD854), with car = owner +4:
1. car vt+0x10 (speed, push-out smoothing), car vt+0x14 (input step; the wrapper's FUN_002DDBD8).
2. engine (car +0x10) vt+0x14 FUN_00262AF0, transmission (car +0x14) vt+0x14 FUN_00267230, aero (car +8) vt+0x18
   FUN_0026B480.
3. FUN_00268D60 for every wheel (placement and probe segments), then car vt+0x20 (ground probe).
4. The first drivetrain of the list car +0x24 (the driven one) vt+0x14, then car +0xD4 (the free one) if present:
   FUN_00261BA0, which calls FUN_00269148 per wheel (contact, surface via wheel vt+0x18, suspension, linearisation).
5. Every wheel's vt+0x14 (FUN_00269E48 tyre forces).
6. owner +0x28 vt+0x14: the arcade controller (vtable 0x627850, created by FUN_002D52A8 and stored at
   owner +0x28 at 0x50C36C), whose slot +0x14 is FUN_002D53E0. Then owner +0x1C vt+0x10 with the owner itself:
   +0x1C is the owner's own vtable word (vtable 0x6276A0, stored by the constructor at 0x2C2DEC), and slot +0x10
   is the **owner update FUN_002C35F8**:
   - FUN_002C34B0 for each 0x54-byte record of the list owner +0x3C (count +0x38); owner +0x40 vt+0x14 when
     the particle library's frame flag (*DAT_00614704, particles.md "Particle library") is set;
   - the extra AirGravity force (below; inactive for cars);
   - owner +0x44 → FUN_0059F9E0, owner +0x48 → FUN_002DAEC8 / FUN_002E1A98 when present;
   - a rider state machine on the car's mode flags (car +0x15C, bits 2 and 8; FUN_002DD890 sets, FUN_002DD860
     clears), owner +0x10 being the damage object (corrected 2026-12-06: +0x0C its vehDamage tune, +0x24 the damage
     compared with MaxDamage +0x0C, +0x2C the out / wipeout delay; vt+0x0C FUN_002D2A68 its reset; damage.md):
     - **Fall** (neither flag set): when car vt+0x34 (car +0x15C == 0), rider +0x24 < tune +0x0C, two wheels
       (FUN_002C31D8), the body's up y (owner +0x18 → +0x20) < 0.1 and the airtime (car vt+0x38) ≤ 0, and car +0x15C
       bit 2 clear: set flag 8, call owner +0x20 vt+0x18(0) and start the timer rider +0x2C = tune +0x2C.
     - **Recover** (flag 8, timer ≤ 0): clear flag 8, notify owner +0x20 (vt+0x0C), +0x24 (vt+0x14) and +0x28
       (vt+0x10), set owner +0x5C = 1, reset the player's camera state (FUN_0051C150 on player +0x284, the +0xEC
       object) when owner +0x5E == 0; then rebuild the body upright: x = normalise(d × up), y = up = DAT_006BBC40,
       z = x × up with d = car +0x160..+0x168, rows written to body +0x60..+0x80, position (+0x84..) kept;
       FUN_002DD6E8(car) and the aero scale (car +8 → +4) = 1.
     - **Flag 2** (set elsewhere, e.g. from the game state): when the timer runs out, clear flags 2 | 8, rider vt+0x0C
       and the same notifications, owner +0x44 → FUN_002DADE8, and the same upright rebuild unless the car is in
       fluid (FUN_00263588).
     The fall needs two wheels, but flag 2 is the wreck (FUN_002D49D8), so the recovery runs for cars too. Car +0x160
     is set when a mode is entered (FUN_002DD890: the body velocity, normalised over 1, else the car's forward).

The axle (FUN_0026C190) is not called here (nor by the owner update), and no other caller was found: its only reference is the vtable slot
0x62550C, and the car's axle-list walkers (FUN_0025D658 destroy, FUN_0025D978 reset, FUN_00260EA8 push-out) use
other slots. The port runs it after the tyres (GU-16). The rigid body steps later in
the physics world.

## vehCarSim wrapper (0x2D4E00-0x2DF000)

**Wrapper vtable 0x6278F8** (the player car): +0x10 FUN_002DF0C8 kinematics, +0x14 FUN_002DDBD8 input/arcade
inputs, +0x20 FUN_002DDBB8 probe, +0x30 0x5611D0 (returns 1), +0x34 0x5BE2E0 (`car+0x15C == 0`), +0x38 0x5BE2F0
(returns car +0x154, the airtime), +0x64 FUN_002DCEA8 setup. FUN_002DCE90(car) = car +0xB4 (the car-sim tune),
FUN_002DCEA0(car) = car +4 (the owner).

**Kinematics FUN_002DF0C8** (first in the frame):
- Bound material: friction = (BoundFriction − 1)·g + 1, elasticity = (BoundElasticity − 0.25)·g + 0.25, or tune
  +0xD4 (WD4) for the elasticity only, while airtime > 0.25 or the aero scale > 1; g = max(owner +0x18 → +0x20, 0).
  Owner +0x18 is the phInst: its matrix is at +0x10 (rows of 12 bytes, copied there by the collider's FUN_004DB030),
  so +0x20 is the up row's y, i.e. how upright the car is. The values go to the bound material owner +0x4C → +0x10
  (FUN_003A3240 friction, FUN_003A3248 elasticity). `carsim::car::bound_material`.
- The centre of mass's height (car +0x60) ramps toward the tune's CenterOfMass y at 2·y per second (FUN_002DDB98; x and
  z are written back as they are). What lowers it is **every contact**: the owner's contact callback FUN_002C5308 calls the
  car's vt+0x24 (FUN_002DCF20, call at 0x2C53AC) once per instance touched, which moves the height toward 0.001 at 5·y per second.
  A car that scrapes along a wall so has its weight at ground level within 0.3 s and does not tip over; clear of it, it
  is back in half a second. The car reset FUN_002DC140 restores the tune's.
  Read live (2026-12-22, PCSX2 over PINE, San Diego cruise, the player's car, y = 0.2063, the game's step 0.04 s): the height
  moves by +0.0165 (2·y·dt) and −0.0413 (5·y·dt) a frame, and was below y for 42 % of 30 s of careless driving.
  `CarSim::ease_com_height`, `Car::owner_contacts`.
- **Airtime car +0x154:** while no wheel is in contact (FUN_0025F918) and no hitch is attached it grows by dt. On
  touching down with airtime > 0: for the player (owner +0x5E clear) above 0.5 s the statistics `gsAT` (mode 2, the
  airtime), `gsJT` (mode 0, the airtime), `gmJD` (mode 2, the x-z distance from the take-off point +0x170..+0x178
  to the phInst position owner +0x18 → +0x34..+0x3C; 0 when the take-off point is (0, 0, 0)) and the same as
  `nsAT` / `nsJT` / `nmJD` (strings 0x6496B4..0x6496CD); when it exceeded 0.25 the aero scale (car +8 → +4) = tune
  +0xCC (WCC); airtime = −1 for that frame, and the transmission's time-since-shift (+0x1C) is cleared. Otherwise
  airtime = 0 and the phInst position is stored as the take-off point (0x2DF500..0x2DF520). The car reset
  FUN_002DC140 zeroes +0x154, +0x158, +0x170..+0x17C. `CarSim::takeoff` / `landing`, main.rs records the stats.
- **Wheel-probe tables car +0xC0** (15 at 0x25D5C4): the level-table mask the ground probe FUN_0025FEB8 passes to
  the batch probe FUN_004E8040 (level vt+0x64, argument 11; also 0x2603E4 / 0x260A40): bit 0 static (city bounds,
  static props), 1 active, 2 inactive, 3 state 3. FUN_0025FA30(car, bit, on) sets / clears it: (car, 1, 0) on a
  death surface (0x1BB760), (car, 1, 1) in the car reset FUN_002DC140 (0x2DC210). `Car::probe_static`.
- car +0x158: time spent at ≤ 10 m/s with no input.
- **Aero scale:** unless in fluid (car +0xC, FUN_00263588), with the arcade controller idle (V +0x10 = V +0x12 = 0)
  and (airtime > 0.25 or up y < 0, i.e. upside down) it is set to tune +0xD0 (WD0); otherwise it returns to 1 at 2 per second. The aero
  multiplies its angular damping by the scale when ≠ 1, and its downforce by the scale when < 1.
- With burnout car +0x150 > 0: engine ω ≥ burnout·ωopt. Then the core kinematics FUN_00260E88.
- **Extra gravity** in the owner update FUN_002C35F8: FUN_0057B000(AirGravity·−9.8, body) only when car vt+0x30
  returns 0; it returns 1 (0x5611D0), so AirGravity has no effect on cars.

The wrapper drives the classes above and adds the arcade handling, whose tune is FUN_002D85A0: Turn*, Lean*,
Wheelie*, Drift*, Burnout*, Wobble*, Reverse*, Spin180/Reverse180, Yaw/Pitch/RollTorque. The main update is
FUN_002D53E0 (57 KB of C); it is documented in [vehicle-arcade.md](vehicle-arcade.md). Driver inputs (core input step at 0x25FA68,
see [vehicle-setup.md](vehicle-setup.md)): car +0x6C steer, +0x70 throttle, +0x74 brake, +0x78 handbrake. FUN_002DDBD8 (26 KB) and FUN_002DD2B8 / FUN_002DCFD8 / FUN_002DC5B8 / FUN_002DC910 are
the other large ones. Dump: DecompileRange.java 0x2d4e00,0x2df000.

(Since traced, in the sections above and vehicle-arcade.md: the arcade update FUN_002D53E0, the rigid-body integration it calls (FUN_0057A8A0 / FUN_0057AC30
force and torque accumulators, FUN_0057B080 torque), Aero (FUN_0026B480) and steering. After that:
the rest of the wheel/tyre model (FUN_00269E48 forces, FUN_002646B8, FUN_00265CE8, FUN_00268xxx
suspension) and the chassis integration (FUN_0025FEB8, FUN_0025EE00).)

## Surface files: particle and sound fields (F-62)

`physicslib/*.physicst` (parser FUN_003A9088 on top of the base FUN_003A3810; writer FUN_003A9230): `drag` +0x34,
`width` +0x38, `height` +0x3C, `depth` +0x40, **`ptxindex: a b`** two u16 particle-type indices +0x44 / +0x46,
**`ptxthreshold: x y`** two floats +0x48 / +0x4C, `SndFx` u16 +0x50 (the base parser reads `elasticity`, `friction`,
`effect`, `sound` (+0x32)). The wheel keeps its surface at +0x138. Sound: `sound` selects the
`.sndsurfacesoundlistentry` (audio.md) and `SndFx` the surface fx state. Particles: the car-effects update
FUN_002EE8B8 / FUN_002EEED0 tests either index against **6 = water**: a wheel on such a surface emits the splash
emitter (up to 10 particles a frame, count from the wheel's speed: (|v|·1.05 − 0.5)·3 with the fraction carried in
DAT_006162CC), using `tune/vehicle/shallowWaterParticle` / `deepWaterParticle`. The other indices select
the wheel birth rules (FUN_001F6128 / FUN_001F6230; particles.md, "Wheel surface particles").

## Nitrous (car +0x184; V-05)

(This object is the **slipstream turbo**, the HUD's `slipstreamturbo` bar; the nitro proper is car +0x180, `vehZone`,
abilities.md "Run-time object". The tune at "pack +0x84" is the car-sim tune's +0x84 sub-object.)

Object built by the player-vehicle setup (0x50BF74: FUN_002E08A0(obj, a1 = owner +0xE8 …, owner, tune = pack +0x84 …),
stored at car +0x184 at 0x50BF7C): +0x04 tune, +0x08 owner, +0x0C player index; state +0x10, +0x14, +0x1C, charge
+0x24 (1 = full), firing byte +0x28, available byte +0x29.

- Can fire (FUN_002E14D0): car +0x14C bit 4 clear, car vt+0x34 (car +0x15C == 0, free driving), +0x29 set, charge
  ≥ 1 and not already firing (+0x28 == 0). The NITRO action (controls.md §3) then sets flag 0x4, whose consumer
  FUN_002E1560 fires: FUN_002E12F0 sets +0x28 = 1, +0x10 = 0, charge = 1, owner +0xC → +0x44 = 1, starts the
  camera shake (FUN_005145E8 with +0x34 / +0x38) for the local player; vehAudio +0x44 = 1 plays HUD_SST_ENGAGE
  (audio.md, the +0x40 list).
- Update (FUN_002E0CA8, skipped in game state 5 and when DAT_00619B00 == 5): while firing, charge −= dt / tune +0x08
  (the burn time); at ≤ +0x40 (0) it stops (FUN_002E12D8). The push is a = −charge^(tune +0x00) · tune +0x04 ·
  throttle (car +0x70) · (wheels in contact / wheel count) along the body's z row (phInst +0x28..+0x30), applied by
  FUN_0057AFB0 as mass · a (FUN_0041CF50 is pow; corrected 2026-12-06). The rest of the update (+0x14 → tune +0x30 at |tune +0x30| /
  tune +0x28 per second, +0x1C = tune +0x3C) drives the visual / audio state.
- Existence: the setup builds the object only when owner +0xE1 is set (0x50BF44), with tune (setup arg +0x50) +0x84.
- Charge / recharge (rest of FUN_002E0CA8, when not firing and car +0x14C bit 4 clear), with r = tune +0x10 when not
  yet available, tune +0x14 when available:
  - FUN_002E0B20 looks for a vehicle to draft (it walks the vehicle list, factor from FUN_002E08B0); when it finds
    one, or +0x30 is set: charge += (1 / tune +0x0C + 1 / r) · dt · factor; at ≥ 1 the charge is 1, +0x29
    (available) = 1 and the hold timer +0x2C = tune +0x18;
  - otherwise, once the hold timer +0x2C has run out: charge −= dt / r (×11 when the speed is below tune +0x1C mph),
    and at ≤ 0 the nitrous becomes unavailable (FUN_002E12D8);
  - +0x30 is only ever cleared (constructor 0x2E0824), and the charge starts at 0 (0x2E0810).
- **Drafting (traced 2026-12-02).** FUN_002E0B20: nothing while the car's speed (car +0xB0 × 2.237 mph) is below its
  tune +0x20; otherwise the best factor over the vehicle list DAT_0070E584 (count +0x28) of the vehicles that are not
  this car, have their own slipstream object with a tune (+0x184 → +4), are not two-wheelers (FUN_002C31D8) and whose
  arcade controller (+0x28) has +0x12 = 0 (ambient traffic has no +0x184, so only players / opponents count). The
  factor FUN_002E08B0 uses the **leader's** tune L: with its speed s (mph), 0 below L+0x20, else
  min((s − L+0x20) / L+0x24, 1) when s < L+0x24 … 1; this car's position in the leader's frame (FUN_00240A88, the
  inverse matrix) must have 0 ≤ z ≤ L+0x40 and |x|, |y| ≤ L+0x48; then zn = z / L+0x40, xn = |x| / (L+0x44 +
  (L+0x48 − L+0x44)·zn), factor = (1 − zn)·(1 − xn)·speed factor. The best leader's object gets the factor at its
  +0x3C → +0x828 and this car at its +0x44; this car keeps the leader at +0x48 and the factor at +0x40.
- While firing (FUN_002E0CA8): the push as above (mass · a, with the throttle; no gear sign, unlike the nitro); the camera values +0x14 → tune+0x30 at |tune+0x30| / tune+0x28 per second, +0x18 →
  tune+0x34 at |tune+0x34 − 1| / tune+0x28, +0x1C = tune+0x3C (the chase camera adds +0x14 to the FOV and scales its
  distance by +0x18); not firing they return to 0 / 1 at the same rates over tune+0x2C and +0x1C eases to 1 over
  tune+0x38. Firing (FUN_002E12F0) also starts a camera shake with +0x34 / +0x38 (0.5 s, 0.78: FUN_005145E8 →
  FUN_005194C8 on the camFX `Shake` block, camera.md; ported), the `HUD_SST_ENGAGE` sound (vehAudio
  +0x44 = 1), the stats `gSST` / `nSST` and the rumble (FUN_0045AB80 255, or the car's +0x14 vt+0x24(3)).
- So **nitrous charges only by drafting another vehicle**; in free roam with no traffic or opponents it never
  becomes available.
- **Tune** (car-sim tune +0x84, exported by offset as `Slipstream` `S00`..`S48`; the keywords `turboBoostExp`,
  `turboBoostAmount`, `turboUseTime`, `turboRegenTime`, `turboFalloffTime`, `chargedFalloffTime`, `fovOutTime`,
  `fovInTime`, `turboFOV`, `turboDist`, `blurOffTime`, `blurStartAmount`, `stayFullTime`, `loseCHargeSpeed`, … sit
  before `vehZone` in the string table, but no code references them, so they are not matched to offsets). 350Z:
  +0x00 3, +0x04 100, +0x08 1.5 s, +0x0C 0.5, +0x10 15, +0x14 0.9, +0x18 1.2 s, +0x1C 20 mph, +0x20 20 mph,
  +0x24 100, +0x28 1, +0x2C 2, +0x30 30, +0x34 1, +0x38 0.25, +0x3C 0.25, +0x40 45, +0x44 1.75, +0x48 4.
- **Who has one**: the player (0x50BF44: owner +0xE1, FUN_0050B660's 6th argument, 0 for race types 18 frenzy and 21
  autocross at 0x511424, else 1) and every opponent (the AI setup, 0x4166C4, player index −1). The player's career
  unlock bit car +0x14C bit 4 is set by FUN_002DFAE0 unless reward 13 `SST` is unlocked (18 `AI_SST` for AI cars;
  DAT_00619B20 unlocks all). The leader's model gets the factor at its slipstream effect (vehicle model +0x284, a
  2160-byte FUN_00566C50 object linked as +0x3C by FUN_002F74B0) +0x828, which drops by 0.1 per frame without a draft.
- **Trail** (traced 2026-12-06): the model object FUN_00566C50 (0x870 bytes; FUN_002F74B0 builds it as model
  +0x284 only for a car with a slipstream turbo and links it as the turbo's +0x3C) keeps a ring of 32 car frames.
  Its update FUN_005676E8 (from the car model update, the game step) samples every 0.0333 s the car's rows and its
  position + (0, 0.8, 0) in the car's axes into ring +0x810 with radius 2, alpha 1, growth 1 and a spin rate (2r −
  1)·0.375 (shared rand), eases +0x82C toward +0x828 by (target − value)·dt (0..1), then grows each ring's radius by
  its growth·dt (decay 0), fades its alpha by dt and turns its frame about its z by spin·dt (FUN_0023F3F0). The draw
  FUN_00566EC8 (texture `fx_ssttrail_smoke` = DAT_006162C0 +0x10, FUN_002ED250; FUN_0052ECB8(2, 0x80) additive, no
  depth write) runs for the local player's own car or the car whose drafter (+0x44) is the local player with that
  player's leader (+0x48) this car, when +0x82C ≥ 2/255: with a = clamp(2·+0x82C, 0, 1) the rings from the newest
  back while alpha · a > 0.03 and in front of the camera (one more counted), at least two, give for each enabled
  slice (+0x830.. flags: 3..13 and 18..28) a strip (VU program 4) of the points rows · (r·c.x, r·c.y·0.2, 0) + p
  with c the 0.5-radius circle at 2πk/32 and 2π(k+1)/32, UV (k / 32, ring / 32), colour 0x7F7F7F, alpha (ring
  alpha · a · 255 + 1) / 2 (0 on the newest ring). +0x828 is the draft factor the drafter writes (FUN_002E0CA8) and
  falls by 0.1 per frame on the car's own turbo while it does not draft (after its hold). Ported
  (`slipstream::Trail`, drawn in main.rs).
- **Ported** (`carsim::slipstream`, `Car::nitro_step`; the opponents' use, opponent-ai.md "Boosts"): the player's turbo: drafting the opponents, charge, hold and
  drain, NITRO arbitration with the nitro, the push, and the chase / POV camera FOV and distance values, the stats
  `gSST` / `nSST`, the camera shake and the rumble; the unlock bit is taken as unlocked (X-13).

## Measured against the PS2 (V-04, 2026-12-22)

The stock Jetta (`vp_jetta_03`, 1250 kg) driven in San Diego on PCSX2 and in the port with the same inputs. PS2 side: buttons
and the left stick fed over PINE (race.md "Driving the game over PINE"), the player's body read each frame (vehicle =
[[[0x61B1E0] + 8] + 0x14], owner = [vehicle + 4], body = [[owner + 0x68] + 0xC], engine = [owner + 0x10]). Port side: the control
channel's `state` (`clock`, `sim`). Times run from the first frame whose engine throttle is on.

**The step.** The PAL race runs at DAT_00618E20 = 0.04 s (the variable step at its cap DAT_00618E34; overview.md "Frame time"); the
port's physics steps 1/60 s (E-04). The runs below have 1/60 written to DAT_00618E34, so both integrate the same step. At the PAL
step the PS2 car reaches 5 m/s in 0.56 s instead of 0.40 s and then runs parallel (0.32 m/s RMS over 0.6..5 s once shifted by the
difference): the step size, not a formula.

| Full throttle from rest, flat avenue (577.3, 925) → -z | PS2 | Port |
|---|---|---|
| 0-30 / 0-60 / 0-80 mph | 1.12 / 3.52 / 5.33 s | 1.08 / 3.52 / 5.36 s |
| 0-100 / 0-115 mph | 8.65 / 13.01 s | 8.68 / 12.97 s |
| Quarter mile | 11.86 s at 49.8 m/s | 11.86 s at 49.8 m/s |
| Distance at 14 s | 512.5 m | 512.8 m |

Speed differs by 0.14 m/s RMS over the 14 s, gear changes included. Set moving at 85 m/s in first gear (body velocity written; `speed 85`),
both shed the excess, change up and are within 0.35 m/s from 3 s to 7 s (52.5 / 52.3 m/s at 7 s). No straight in the city is long
enough for the car to stop gaining speed, so the terminal speed itself was not reached on either side.

| Other manoeuvres (from (-874, 130), 0..4.7 s) | Result |
|---|---|
| Foot brake, 30 → 20 m/s | PS2 0.63 s, 15.7 m; port 0.60 s, 15.2 m |
| Full right 1 s then full left 1 s at 20..25 m/s | paths within 2.7 m; headings within about 7° |
| Full right with the handbrake 0.6 s (drift, about 100° of turn) | paths within 2.5 m; final heading -95° and -101°; speeds within 1.6 m/s |

The inputs reach the two games up to two frames apart, which accounts for differences of this size (inference: 0.03 s at full
lock is about 2-3° of heading). Only this car was measured; bikes and the other classes were not.

# Vehicle physics (vehCarSim), traced from SLES_537.17

Work in progress: findings are recorded here as each class is reversed. The code lives in 0x25D000-0x26D000.
Decompile it all with `./tools/ghidra/run-headless.ps1 -Script DecompileRange.java -ScriptArgs 0x25d000,0x26d000,0x261628`
(the output is git-ignored).

## Tune data (car pack, registration FUN_00261628)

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
| +0x74 | Aero → FUN_0026BC60 (AngCDamp, AngVelDamp, AngVel2Damp vec3s, Drag +0x28, Down +0x2C) | |
| +0x78 | Fluid | |
| +0x5C | Engine → FUN_00263208 | |
| +0x60 | Trans → FUN_00267738 | |
| +0x64 / +0x68 | Drivetrain / Freetrain → FUN_002624C0 (AngInertia, BrakeDynamicCoef, BrakeStaticCoef) | |
| +0x54 / +0x58 | WheelFront / WheelBack → FUN_0026B078 (suspension, tyre, friction fields) | |
| +0x6C / +0x70 | AxleFront / AxleBack → FUN_0026C4E0 | |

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
| +0x18 | effective throttle |
| +0x1C | boost timer |
| +0x20 | throttle input |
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
- **Vibration:** the angle approaches 0.05·AngInertia·T/T_opt at 0.5 rad/s, plus random jitter of ±1° (MSVC LCG).
- **Reaction torque:** in neutral (gear 1) or with the trans flag set, when ω > 1.25·ωidle, a reaction torque
  −AngInertia·T goes to the body (FUN_0057B080).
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
   wheel torque difference. It is bounded by a speed-dependent limit: 1.25 at standstill falling to 1.03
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
| +0xA4 / +0xA8 / +0xAC | contact-point velocity along the contact frame (longitudinal, −lateral, normal) |
| +0xB0 | lateral slip velocity + radius·spin |
| +0xC0 / +0xCC / +0xD8 | contact frame (forward, normal, lateral) |
| +0xE4 | wheel centre |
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

Next to trace: the rest of the wheel/tyre model (FUN_00269E48 forces, FUN_002646B8, FUN_00265CE8, FUN_00268xxx
suspension) and the chassis integration (FUN_0025FEB8, FUN_0025EE00).
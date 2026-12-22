<!-- Traced from SLES_537.17 (player controller FUN_0050CE60 and helpers) by reading the Ghidra output and EE disassembly; spot-checked: reverse thresholds 4.47 / 6.705, drive state at controller +0x44. -->
<!-- Traced from SLES_537.17: FUN_0050CE60 and its helpers. Sources: ghidra/out/ctrl.c, ghidra/out/ctrl_helpers.c,
     ghidra/out/ctrl_maps.c. Every float constant below was checked in the EE disassembly (scratch/eedis.py). -->
# Player controller → car driving inputs (FUN_0050CE60)

All statements come from the code unless they are marked **(inference)**. `dt` = DAT_00618E54, whose data default is 0x3C888889 = 1/60; in a race it is the real frame time clamped to [1e−4, 1/25] (abilities.md "Time scale").
This is a different global from DAT_00618E20, but it holds the same value.

## 0. Objects and helpers

### Names

| Name | Expression | Notes |
|---|---|---|
| `C` | param_1 of FUN_0050CE60 | Player controller object, 0x80 bytes (allocated `FUN_003B1480(128)` at 0x50BDAC, constructed by FUN_0050C9E0). Its vtable holds FUN_0050CE60 (data ref 0x634AA4). |
| `veh` | `C+0x50` | Vehicle. Set by FUN_0050CBD0(C, veh). |
| `car` | `C+0x34` = `veh+4` | Car sim (wrapper vtable 0x6278F8). Set by FUN_0059DB00(C, veh+4, tune). |
| `tune` | `C+0x30` (FUN_0050CC28 returns it) | Driver tune. The caller at 0x50BDD4 passes `*( *(x+0x4C) + 0x18 )`, which is not identified. Fields used: +0x0C, +0x10, +0x18, +0x30, +0x34, +0x38. |
| `inp` | `C+0x60` | Input binding object: +0x04 = player/port index `p`, +0x08 = device, +0x0C = action byte array. |
| `pad` | `DAT_006F2CDC[p*3]` (FUN_0050AE30) | Physical pad index, or −1. |
| `A(n)` | `FUN_0050B2A0(inp, n)` | Action value (§4). |
| `Press(n)` / `Rel(n)` | FUN_0050B3A8 / FUN_0050B3E8 | Edge tests (§4). |
| `dz(x, d)` | FUN_0058EF38 | Dead zone: `x > d ? (x−d)/(1−d) : x < −d ? (x+d)/(1−d) : 0`. |
| `g` | `C+0x78` | A copy of the global float DAT_006E0660, taken every frame. `C+0x7C` (byte) = (old C+0x78 ≠ DAT_006E0660). It is the **Steering Sensitivity** option (`RO_Wheel_Sensitivity`, "Steering Sensitivity %d" = round(10 g), FUN_0034FF80): options struct 0x6E0398 +0x2C8, stepped by ±0.1 and clamped to [−1, 1] (FUN_0034FD70 → setter FUN_004BBDA8), reset to 0 by FUN_004BC790, copied from a save by FUN_004BC270. |
| `ffmode` | `C+0x64` | 1 = pad, 2 = force-feedback wheel (§6). Every comparison below is against 2 only, so any other value takes the pad path. |

### Controller object layout (C)

The vehCarSim arcade code reads `in = *(V+0x18)`, using in+0x18, +0x20, +0x24 and +0x28. These match C exactly
**(inference from the identical field use; the V+0x18 store was not traced)**. An AI controller (FUN_0059E5xx) also
calls FUN_0059DB10 and writes +0x18, so the layout looks like a shared driver base class **(inference)**.

| Off | Type | Meaning | Written to |
|---|---|---|---|
| +0x08 / +0x0A | s16 | if +0x08 = −1, return at once. If +0x0A = −1 or `inp` = 0, the controller is not driving (§7). | |
| +0x0C | f32 | throttle | car+0x70 |
| +0x10 | f32 | brake | car+0x74 |
| +0x14 | f32 | handbrake | car+0x78 |
| +0x18 | f32 | steer (final, smoothed) | car+0x6C; arcade `in+0x18` |
| +0x1C | f32 | stick-Y value (§1.6) | car+0x7C |
| +0x20 | f32 | stick Y (lean/air pitch) | arcade `in+0x20` |
| +0x24 | f32 | stick X (lean side/air yaw) | arcade `in+0x24` |
| +0x28 | u32 | action flags (§3) | arcade `in+0x28` |
| +0x2C | s16 | copy of the transmission gear `*(car+0x14)+0x14` | network packet |
| +0x30 / +0x34 | ptr | tune / car | |
| +0x44 | s32 | drive state 0..4 (§2) | |
| +0x50 | ptr | veh | |
| +0x54 | u32 | gear-select flags for FUN_002DDB10 (§2.4) | |
| +0x58 | f32 | previous frame's final steer (the lean edge test) | |
| +0x5C | s32 | player id (compared with FUN_004B7228 for the network) | |
| +0x60 | ptr | inp | |
| +0x64 | s32 | ffmode | |
| +0x68..+0x74 | | network packet (§7) | |
| +0x78 / +0x7C | f32 / u8 | g / "g changed" | |

## 1. Per-frame order and the driving values

Order inside FUN_0050CE60 (normal, non-early-out path):

1. Device selection and force feedback (§6). If `*(DAT_00619958+9) ≠ 0`, the function **returns here**: no car write,
   and no FUN_0050F3E0.
2. Force-feedback gain (if pad ≠ −1): FUN_0045D8B0(tune+0x18, ff), then FUN_0045D8B0(ff+0x9C − g·ff+0x9C·0.4, ff),
   where `ff = &DAT_006D8F80 + pad*0xC0`.
3. FUN_0050B088(inp): the per-frame input poll and lookback filtering (§4.3).
4. `C+0x54` bit 0x4 = FUN_0050B260(inp) (manual transmission, §2.4).
5. FUN_0050CDB0 (hydraulics toggle) and FUN_0050E578 (IN_ZONE) (§3).
6. Throttle and brake (§1.1, §2). 7. Gear copy to `C+0x2C`. 8. Handbrake (§1.3). 9. Steer (§1.4).
10. Flags (§3), and `vcall(*C + 0x28)(C)` (unidentified). 11. Sticks +0x20/+0x24 (§1.5). 12. car+0x7C value (§1.6).
13. SHIFT_UP / SHIFT_DOWN (§2.5), then the gear copy again. 14. Hydraulic wheel bits (§3).
15. If `car+0x15C & 0xE`, clear flag bit 0x2.
16. **If FUN_004B7218() = 0** (no network session, **(inference)**): call FUN_002DDB10(car, C+0x54), then write
    car+0x7C = C+0x1C, +0x6C = C+0x18, +0x70 = C+0x0C, +0x74 = C+0x10 and +0x78 = C+0x14. Next come the shift calls,
    FUN_0050E3F8 (hydraulics) and the flag consumers (§3). Otherwise skip straight to 17.
17. FUN_0050F3E0(C): the network path (§7). It returns immediately when there is no session.

"Inputs disabled" is `*(DAT_00619958+8) ≠ 0` **(inference: the name)**. When it is set, every `A(n)` read guarded
by it is treated as 0. That covers gas/brake, handbrake, HEADLIGHTS, LOOKBACK, NITRO, HORN, MAP and IN_ZONE. Steer
and the sticks are **not** guarded.

### 1.1 Combined pedal value `x`

```
x = 0
if !disabled:
    if pad != -1 && ffmode == 2:  x = (0 − FUN_0045DBF0(ff)) + FUN_0045DBB0(ff)   // wheel pedals: brake, gas (inference)
    x = ((x − A(4)) − A(3)) + A(2)          // A4 = REDUNDANT_..._GAS (right stick Y), A3 = BRAKE, A2 = GAS
x = dz(x, 0.4)                               // 0x3ECCCCCD
x = max(min(x, 1.0), -1.0)
if *(DAT_00619B10+0x18) == 0x12 && x < 0:  x = 0     // game mode 18: no brake and no reverse (mode not identified)
```

Digital GAS/BRAKE give exactly ±1, and dz(1, 0.4) = 1. The analog right stick goes through dz(·, 0.1) inside `A()` and
then dz(·, 0.4). It is subtracted, so a low byte (stick up on a PS2 pad, **(inference)**) gives gas.

### 1.2 Throttle and brake

These are produced from `x` by the drive state machine (§2). Before it runs: C+0x0C = 0, C+0x10 = 0 and
`C+0x54 &= ~3`.

- **If car vtable +0x34 returns 0.** Slot +0x34 = 0x5BE2E0 = `car+0x15C == 0`, so this case means car+0x15C ≠ 0
  (a special mode). The simple path is:
  - x < 0: state = 3, throttle = 0, brake = −x.
  - otherwise: state = 1, throttle = x, brake = 0.
  - Then `C+0x54 = (C+0x54 & ~2) | 1`.
- **Otherwise** FUN_0050EC10(x, C, &C+0x0C, &C+0x10, &C+0x54) runs (§2).

### 1.3 Handbrake (car+0x78)

```
h = disabled ? 0 : A(7)                                  // HANDBRAKE (digital: 0 or 1)
r = tune+0x34
if r > 0 && C+0x14 < h:  C+0x14 = min(C+0x14 + r*dt, h)  // ramp up
else:                    C+0x14 = h                      // release (or r <= 0) snaps at once
```

The "ramp down" branch in the C is unreachable: when `h ≤ current` the code has already snapped.

### 1.4 Steer (car+0x6C)

```
s = A(0)                                                  // STEER_AXIS (already dz 0.1, §4)
if pad != -1 && ffmode == 2:  s += FUN_0045DB08(ff)       // wheel angle (inference)
s = clamp(s, -1, 1)
if ffmode != 2:                                           // pad shaping
    d = min(0.2, 0.2 − g*0.75*0.2)                        // 0x3E4CCCCD, 0x3F400000
    s = dz(s, d)
    s = sign(s) * powf(|s|, 2.0 − g)                      // FUN_0041CF50 = powf; sign 0 when s == 0
s = clamp(s, -1, 1)              → this is the "target" value t (stored in C+0x18 for now)
```

**Smoothing** (`p` = the previous final steer: C+0x18 as it was at function entry):

```
if wheelActive (bVar6, §6):  out = t
else:
    k  = FUN_0059DB10(car+0xB0 /*speed*/, C)              // speed-dependent steer scale
    r1 = tune+0x38 ; r0 = tune+0x30
    if r1 > 0 && t >  0.95 && p >  k*0.9:  out = approach(p, t, r1*dt)      // 0x3F733333, 0x3F666666
    elif r1 > 0 && t < -0.95 && p < -k*0.9: out = approach(p, t, r1*dt)
    elif r0 <= 0:  out = t*k
    else:          out = approach(p, t*k, r0*dt)
out = clamp(out, -1, 1);  C+0x58 = out;  C+0x18 = out
```

`approach(a, b, s)` moves `a` by `s` toward `b` without passing it. If a == b it leaves `a` unchanged.

FUN_0059DB10(v, C), with S = tune+0x0C and F = tune+0x10:
`S == 0 → 1.0`; `v ≥ S → F`; otherwise `u = v/S`, `w = u ≤ 0 ? 0 : sin(u·π·0.5)`, and the result is `(F − 1)·w + 1`.
FUN_0041C8B0 is sin **(inference: π range reduction at its start)**. So at speed the steer is scaled down to F. Once
the player is already at about 90 % of the reduced lock and holds the stick past 0.95, the steer ramps on toward the
full unscaled target at rate tune+0x38.

### 1.5 Sticks (arcade in+0x20 / in+0x24)

These are only live while the lean button is held or the lean was triggered this frame. Otherwise both are 0:

```
if (C+0x28 & 0x81) == 0:  C+0x20 = 0; C+0x24 = 0
else:
    y = dz(A(1), 0.4)                               // STEER_AXIS_UP_DN
    if tune+0x30 > 0 && !(flags & 0x80):  C+0x20 = approach(C+0x20, y, tune+0x30*dt)  else C+0x20 = y
    x = dz(A(0), 0.2)
    if pad != -1 && ffmode == 2:  x += FUN_0045DB08(ff)
    if tune+0x30 > 0 && !(flags & 0x80):  C+0x24 = approach(C+0x24, x, tune+0x30*dt)  else C+0x24 = x
```

### 1.6 car+0x7C (C+0x1C)

```
if flags & 0x1:  C+0x1C = 0
else:
    y = dz(A(1), 0.8)                              // 0x3F4CCCCD
    t = sign(y) * sqrt(|y|)                        // sqrt.s; t = 0 when y = 0
    if tune+0x30 > 0:  C+0x1C = approach(C+0x1C, t, tune+0x30*0.5*dt)  else C+0x1C = t
```

The car's +0x7C copy is not read by the ported car code; the player update reads C+0x1C for the hill camera
(camera.md: the chase camera's lift and pitch with the stick pushed up or down). Ported as `Car::hill_look`.

## 2. Drive state machine and gear-select flags (FUN_0050EC10)

Inputs: x (above), and
- `v` = **forward speed** = −(b.vel · M[+0x28..+0x30]), where b = `*(car+0x68)+0xC` (velocity at +0x40) and
  M = `*(*(car+4)+0x18)`. This is the same expression as `fwd` in vehicle-arcade.md, so it is positive moving forward
  **(inference, as there)**.
- `|v|` = car+0xB0.
- `Q` = FUN_002C31D8(veh) = `*( *(veh+0x4C)+8 ) + 0x3814 == 2`: the vehicle has two wheels (a bike). +0x3814 is
  the wheel count of the vehicle model: the wrapper's wheel setup FUN_002DC5B8 allocates that many wheels and uses
  the bike path (one front, one rear wheel; FUN_002678A8(…, 2)) when it is 2.

State `S` = C+0x44. Locals: `thr` (→ C+0x0C) and `brk` (→ C+0x10) both start at 0. `dir` = −1 if S == 2 on entry,
else +1.

```
if |x| < 0.0001: x = 0                                      // 0x38D1B717
if car+0xB0 < 4.47 && x == 0:  S = 0                        // 0x408F0A3D (10 mph)
switch S:
 case 1 (driving forward):
    x < 0 : brk = -x; thr = 0.01; S = 3                      // 0x3C23D70A
    else  : thr = x
 case 2 (driving in reverse):
    x > 0 : thr = 0; brk = x; S = 4
    x < 0 : thr = Q ? 0.1 : -x                               // 0x3DCCCCCD; reverse throttle is a positive number
    x == 0: Q ? thr = 0.01 : (nothing)
 case 3 (braking while rolling forward):
    x > 0 : thr = x; S = 1
    x == 0: thr = 0.01
    x < 0 : T = (Q && trans.mode(*(car+0x14)+0x10) == 1) ? 2.235 : 6.705     // 0x400F0A3D / 0x40D68F5C
            if v >= T            : brk = -x; thr = 0.01          (keep braking)
            elif !Q              : brk = -x; thr = 0; S = 0      (→ reverse below)
            else (Q)             : brk = 0;  thr = 0; S = 0      (→ reverse below)
 case 4 (gas pressed while rolling backward):
    brk = 0
    x < 0 : thr = -x; S = 2
    x == 0: thr = 0.01; S = 0
    x > 0 : if !Q && v > -6.705  : thr = 0; brk = x; S = 0      // 0xC0D68F5C
            elif Q && v > -1.1175: thr = 0; brk = 0; S = 0      // 0xBF8F0A3D
            else                 : thr = 1.0; brk = x           (stays 4)
 default (0): nothing
if S == 0:  S = (x < 0) ? 2 : 1;  dir = (x < 0) ? -1 : +1
C+0x0C = thr;  C+0x10 = brk
C+0x54 = dir < 0 ? (C+0x54 & ~1) | 2  :  (C+0x54 & ~2) | 1      // (dir == 0 never happens)
```

`dir` keeps its entry value unless S ends at 0. On the frame a state changes 2 → 4 the flags still say reverse, and
on the frame it changes 4 → 2 they still say forward.

### 2.1 When the player gets reverse (exact rule)

Reverse (C+0x54 bit 0x2) is requested exactly when the state is 2. From driving forward with brake held (x < 0 after
the 0.4 dead zone):

1. Frame n: state 1 with x < 0 → state 3. The brake is applied with throttle 0.01.
2. Each following frame in state 3 with x < 0: while forward speed **v ≥ 6.705 m/s (15 mph)** it keeps braking. The
   threshold is 2.235 m/s (5 mph) only if Q is true and the transmission is automatic.
3. The first frame with v < threshold: the state resets to 0 and immediately becomes 2. That frame sends the reverse
   flag, with brk = −x (Q false) or brk = 0 (Q true), and thr = 0.
4. The next frames in state 2: thr = −x (or 0.1 if Q), brk = 0, reverse flag set.

There is no timer. From a standstill (|v| < 4.47 and x == 0, so S resets → state 1), pressing brake takes 3 frames
to reach reverse throttle (1 → 3 → 2), because v ≈ 0 < 6.705. Releasing all pedals below 4.47 m/s |speed| resets to
state 1 (forward). While reversing, pressing gas → state 4: brake = x, and once backward speed falls below 6.705 m/s
(or 1.1175 m/s if Q) → state 1 (forward). While backward speed is above that, state 4 sends **thr = 1.0 and brk = x**
with the forward flag. In the simple path (car+0x15C ≠ 0), reverse is never requested.

### 2.2 FUN_002DDB10(car, flags): what the flags do

```
if car vtable+0x34 (car+0x15C == 0):
    if flags & 2:      FUN_00267468(trans) → FUN_002674F0(trans, 0)        // select gear 0 = reverse
    elif flags & 1:    FUN_002674A8(trans): if trans+0x14 < 2 → FUN_002674F0(trans, 2)   // first, only from R/N
trans+0x10 = (flags & 4) ? 0 : 1          // 0 = manual, 1 = automatic
```

`trans` = car+0x14. FUN_002674F0 is the gear-change routine (not traced here). Bit 0x1 only pulls the car out of
reverse or neutral, so it never forces a downshift.

### 2.3 Gear-flag sources (C+0x54)

| Bit | Set by |
|---|---|
| 0x1 | forward request: the state machine (dir > 0) or the simple path |
| 0x2 | reverse request: state machine dir < 0 |
| 0x4 | `FUN_0050B260(inp)`: 1 iff the map entry `KEY` of **SHIFT_UP (5) ≠ 0 and SHIFT_DOWN (6) ≠ 0** (`DAT_006F4104` / `DAT_006F410C` + p·0x140). It is rewritten every frame. |

So the mode becomes manual exactly when the bound map gives both shift actions a nonzero KEY. In every shipped
`psx2_controls_*.map` both KEYs are 0 (even `psx2_controls_manual_a.map`, which psx2_controls.maps does not list),
so **on PS2 the transmission is always set to automatic** by this path. `xbox_controls_manual_a.map` (KEY 2/1) and the
pc maps (18/16) would select manual. The `.maps` "Transmission Auto" field is parsed into a separate index
(FUN_004BA958, +0x148), and this code does not read it.

### 2.4 Manual shifting (SHIFT_UP / SHIFT_DOWN)

```
m = (*(car+0x14)+0x10 == 1)        // read after the pedal logic, i.e. last frame's FUN_002DDB10 result
if !m:                              // not automatic
    flags = Press(5) ? flags|0x100 : Press(6) ? flags|0x200 : flags & ~0x300
// if automatic, bits 0x100/0x200 are NOT touched (they keep their previous value)
...after the car write:
if flags & 0x100:      FUN_00267128(trans)      // up
elif flags & 0x200:    FUN_002671A8(trans)      // down
```

- FUN_00267128: manual (mode 0): if gear < count−1 (`**(trans+4) − 1`), gear+1. Auto (mode 1): if gear < 2, gear+1.
- FUN_002671A8: manual: if gear ≥ 3, gear−1, so a manual downshift never goes below first. Auto: gear ≥ 2 → 1
  (neutral), gear 1 → 0 (reverse).

These calls run after FUN_002DDB10. In manual mode, FUN_002DDB10 still applies the R/first requests from §2 whenever
car+0x15C == 0, so the brake-to-reverse rule above holds in manual too.

## 3. Action flags (C+0x28 = arcade in+0x28)

| Bit | Source | Consumer (in FUN_0050CE60 after the car write) |
|---|---|---|
| 0x1 | `A(8) ≠ 0` (WEIGHT_XFER held). **This is the stunt/lean button.** | arcade (lean/air control); gates §1.5/§1.6 |
| 0x2 | `A(16) ≠ 0` (HEADLIGHTS held), cleared if disabled or `car+0x15C & 0xE` | FUN_002F7608(veh+8, bit) |
| 0x4 / 0x8 | NITRO, see below | 0x4 → FUN_002E1560(car+0x184); 0x8 → FUN_002DABC0(car+0x180) |
| 0x10 | IN_ZONE press with a usable zone (FUN_0050E578) | FUN_002DB6A0(veh+0x44, bit 0x20) |
| 0x20 | `A(10) ≠ 0` (LOOKBACK held) | second argument to FUN_002DB6A0. Also drives the lookback filter (§4.3). |
| 0x40 | `A(17) ≠ 0` (HORN held) | FUN_002D1A78(veh+0xC, bit), only when `*(DAT_00619DB8+4) < 6` and `*(DAT_00619958+9) == 0` |
| 0x80 | lean trigger edge (below) | arcade lean start |
| 0x100 / 0x200 | SHIFT_UP / SHIFT_DOWN press (manual only) | §2.4 |
| 0x400 | FUN_0050EB88: raw pad buttons newly pressed, `(DAT_006BB588 ^ DAT_006BB57C) & DAT_006BB57C & 0x810`, read straight from the pad, not through the map (triangle or start) | the pre-race skip FUN_003ED320 (race.md) |
| 0x800 / 0x1000 | FUN_0050E578 (IN_ZONE with no usable zone, when `*(DAT_00619D5C+0x10) < 0`, `*(DAT_00619B10+0x50) == 1` and car+0x15C == 0): sets 0x800 and toggles 0x1000 | not used here |
| 0x8000 | HYDRAULICS (26) press toggles it (FUN_0050CDB0), only if car+0x18C == 0 or FUN_002D8C50() ≠ 0; calls FUN_0050CD28(C, on) | FUN_0050E3F8 enables/disables hydraulics car+0x18C (+0x10) |
| 0x10000..0x80000 | Press(36..39) WHEEL_FRONT_LEFT/FRONT_RIGHT/BACK_LEFT/BACK_RIGHT (only when car+0x18C ≠ 0) | FUN_0050E3F8: hyd+0x18..+0x24 = 1 |
| 0x100000..0x800000 | Rel(36..39) | hyd+0x18..+0x24 = 2 (else 0) |
| 0x80000000 | **PC-only** (not in the game): the port's R-key reset, recorded so a replay reproduces it (`replay::flags::RESET_PC`, GU-122). The game has no reset input; its resets are automatic. | `Car::update` → `Car::reset` |

**NITRO (A(9), not disabled).** Let o4 = car+0x184 and o0 = car+0x180:
- if o4 ≠ 0 and FUN_002E14D0(o4) == 1 → set 0x4, clear 0x8;
- else if o0 ≠ 0 and FUN_002DA558(o0) and o4 ≠ 0 and `*(u8*)(o4+0x28) == 0` → set 0x8, clear 0x4;
- else the bits are left **unchanged**.

If A(9) == 0 or inputs are disabled, both are cleared. car +0x184 is the slipstream turbo (vehicle-physics.md
"Nitrous") and car +0x180 the nitro (`vehZone`, abilities.md "Run-time object"); so the nitro fires only on a car
that has a slipstream turbo which is not firing (not built for the player in frenzy and autocross). Ported
(`Car::nitro_step`).

**Lean trigger (0x80).** It is computed only when `A(8) ≠ 0`. th = 0.375 if (ffmode == 2 or wheelActive), else 0.75
(0x3EC00000 / 0x3F400000). It fires if `(t > th && C+0x58 ≤ th) || (t < −th && −th ≤ C+0x58)`, where t is the
shaped target steer (§1.4) and C+0x58 the previous frame's final steer. In words: with the lean button held, the
steer crosses past ±th.

**MAP (13).** On Press(13), not disabled and `*(DAT_00619DB8+4) < 6`: an object at `FUN_00514528(C+0x5C)+0x70 → +0x1C`
is toggled through its vtable +0x40 (with 1 if its byte +0x28 is 0, else 0). **(inference)** This is the HUD map.

## 4. Control maps → action values

### 4.1 Loading (FUN_004BA958 → FUN_004BA378 → FUN_004BA020)

- The `.maps` list (keys `Map`, `Filename`, `Name`, `Transmission`) picks a file. FUN_004BA378 opens it under
  `tune/controller`, or `userdata` when param_3 ≠ 0 and it exists there (FUN_0042A2B8), with extension `map`.
- FUN_004BA020(base, file): enters `mapping`, then `map%d` for d = 0 only (`do … while (d < 1)`). For each of the 40
  entries of the name table at 0x66B698 (`{int index, char* name}`; index i = position, listed below), it reads
  `"%s%s"(name, "_DVC")` → `base + d*0x140 + i*8`, and `name+"_KEY"` → `+4` (FUN_0055F7C0 type 5, an int).
- So the table is `int DVC, KEY` × 40 = 0x140 bytes per map, read as `DAT_006F40D8 + p*0x140`. **(inference)** The
  loader's `base` is `0x6F40D8 + p*0x140`; the caller's argument was not traced.

Action indices: 0 STEER_AXIS, 1 STEER_AXIS_UP_DN, 2 GAS, 3 BRAKE, 4 REDUNDANT_FUCKING_GAS_FOR_DESIGNERS,
5 SHIFT_UP, 6 SHIFT_DOWN, 7 HANDBRAKE, 8 WEIGHT_XFER, 9 NITRO, 10 LOOKBACK, 11 CAM_UP, 12 CAM_DOWN, 13 MAP,
14 CAM_ZOOM_IN, 15 CAM_ZOOM_OUT, 16 HEADLIGHTS, 17 HORN, 18 PAUSE, 19 TALK, 20 MUSIC_UP, 21 MUSIC_DOWN,
22..25 CAM_PAN_LEFT/RIGHT/UP/DOWN, 26 HYDRAULICS, 27..34 POPUP_*, 35 IN_ZONE, 36..39 WHEEL_FRONT_LEFT/FRONT_RIGHT/
BACK_LEFT/BACK_RIGHT.

### 4.2 Binding and polling

Each action has 4 bytes at `inp+0xC + i*4`: [0] current, [1] previous, [2] poll stamp, [3] XOR mask.

**FUN_0050B428 (bind; FUN_0050B068):** clears [0..2] of all 40 actions. For each action with (DVC, KEY) ≠ (0, 0) it
calls FUN_00234C48(device, DVC, KEY, &byte[0]). DVC 0 with KEY 0x1D/0x9D or 0x2A/0x36 binds both scancodes through
FUN_00234CA0 (PC left and right Ctrl/Shift).

**FUN_00234D08(device) (the poll, called by FUN_0050B088):** increments the stamp DAT_006BAD21. For every bound
destination not yet stamped this poll: [1] = [0], [0] = 0, stamp. Then for each binding it computes a value u in
0..255 and does `[0] = max([0], u)`. With `P = pad index (device+4)` and the pad record at `DAT_006BB540 + P*0x1C0`:

| DVC | u |
|---|---|
| **6** | `(buttons & KEY) == KEY ? 0xFF : 0`. buttons = u32 at `DAT_006BB57C + P*0x1C0` (all KEY bits must be held). |
| 7 | `(buttons & KEY) ? 0xFF : 0` (any bit) |
| 8 | byte `DAT_006BB548[P*0x1C0 + KEY]` (pressure bytes, **(inference)**) |
| **9** | KEY 0 → byte 0x6BB546, 1 → 0x6BB547, 2 → 0x6BB544, 3 → 0x6BB545 (raw stick bytes; **(inference)** LX, LY, RX, RY). KEY 4..11 → 0xFF/0 thresholds on the same sticks at ∓0.8 (4: 547 < −0.8, 5: 547 > 0.8, 6/7: 546, 8/9: 545, 10/11: 544). KEY 12/13 → combined analog from pressure pairs (548/549 and 54B/54A, ×5>>1), or from buttons 0xA000/0x5000 when byte 0x6BB578 == 0. |
| 0..5, 0xD..0xF | keyboard, mouse, wheel (FUN_0045DB08·127, pedals ·255) and wheel buttons (PC/peripheral) |

**FUN_0050B2A0 = A(i):** `t = DVC of action i` (from the map table).
- If t ∈ {9, 0xB, 1} (analog): `a = ((b0 ^ b3) − 127.5) · 0.007843138`, clamp to [−1, 1], return `dz(a, 0.1)`
  (0x3DCCCCCD).
- Otherwise (digital): return `(b0 ^ b3) >> 7`, which is 0.0 or 1.0 (so any u ≥ 128 counts as pressed).

The analog formula is applied to the byte whatever the KEY. A DVC 9 action with KEY ≥ 4 therefore reads −1.0 when
idle. No shipped PS2 map does that.

**Press(i)** (FUN_0050B3A8) = `(b0^b3) ≥ 128 && (b1^b3) < 128`. **Rel(i)** (FUN_0050B3E8) = `(b0^b3) < 128 &&
(b1^b3) ≥ 128`.

### 4.2.1 In the engine

`mc3::controlmap::PadMap` implements the poll and A(i) above for DVC 6, 7 and 9, including the KEY 4..11 stick
thresholds. `Input::pad_state` builds the button word in the traced layout from gilrs, plus the stick bytes:
0..255, with 0 = left / up. The pad map is `psx2_controls_automatic_<settings.pad_scheme>.map`.

### 4.2.2 The mouse (DVC 1..5) and the PC maps

The poll reads a mouse block at 0x70F440: +0 button word (copied from 0x70F8B0 by 0x237D90, the previous word kept
at 0x70F8B4), +4 a byte flag and +8 an int (the wheel, DVC 5), +0xC / +0x14 the cursor x / y (ints) and +0x10 /
+0x18 their scales, 1 / width and 1 / height of the display mode, set by FUN_00527C38 (0x527DCC). Nothing in the
PS2 executable stores to the block or to 0x70F8B0, so on the PS2 these devices read 0 (the code is left from the PC
build). The cases:

| DVC | u |
|---|---|
| 1 | KEY 0: `(int)(x · 1/width · 255) & 0xFF`; KEY 1 the same for y (analog in A(i)) |
| 2 | KEY 0 / 1: `0x70F438 / 0x70F43C − 0x80` |
| 3 / 4 | the button word, all KEY bits / any bit |
| 5 | if byte +4: KEY 0 `0xFF` when the int +8 ≥ 1, KEY 1 when it is < 0 |
| 0xA..0xC | no case: 0 |

The executable names only `psx2_controls` (0x66B8D7); `pc_controls.maps` (Automatic/Manual × Pad, Wheel, Mouse,
Keyboard_Only) is never loaded. `pc_controls_mouse.map` binds STEER_AXIS 1/0, GAS 3/1, BRAKE 3/2, HANDBRAKE 3/4 and
the keyboard for the rest; `pc_controls_pad` and `_wheel` bind DVC 10 (buttons), 11 (axes) and 12, which this
poll does not handle. The front end's list click tests the bit-1 press edge (0x58A9C0), so bit 1 is the primary
button.

In the engine, settings `mouse_steering` loads the mouse map as a `PadMap`: `MouseState` holds the cursor position
over the window (0..1) and the buttons (left 1, right 2, middle 4). The order is the game's own: its control-name
table at 0x66B3AC (12-byte entries: kind, code, name pointer; the names a `.map` / the controls screen use) holds
`mouse_xaxis` / `mouse_yaxis` kind 1 codes 0 / 1, `mouseLeft` kind 3 code 1, `mouseRight` 3 / 2, `mouseMiddle` 3 / 4,
`mouseXtra1..5` 3 / 0x8, 0x10, 0x12, 0x14, 0x18 and `mouseWheelUp` / `Down` kind 5 codes 0 / 1 (GU-70, closed). The
extra buttons and the wheel are bound by no shipped map, so the engine leaves them out.

Steering wheels (decision 2026-12-08, I-01). `pc_controls_wheel.map` (map1) and `pc_controls_pad.map` bind the
unreleased PC port's joystick devices: DVC 11 axes (STEER_AXIS KEY 0, STEER_AXIS_UP_DN KEY 1), DVC 10 buttons (the
wheel map's GAS 2, BRAKE 3, HANDBRAKE 7, WEIGHT_XFER 6, NITRO 5, LOOKBACK 4, HEADLIGHTS 10, HORN 11, PAUSE 12) and
DVC 12 (MAP, the music keys; a POV hat by its use). The PS2 executable's poll FUN_00234D08 has no case for DVC 10..12,
so how those numbers address a device (DirectInput button / axis / POV order, presumably) cannot be traced, and the
engine does not read them. A wheel is read like any gamepad gilrs recognises (Windows.Gaming.Input / SDL mappings):
through the PS2 pad map, so the wheel steers when its mapping puts the wheel axis on the left stick X (STEER_AXIS, DVC
9 KEY 0), and the pedals act when they land on stick axes, which the controller screen's capture can bind to GAS /
BRAKE (DVC 9, axes 0..3); pedals reported as triggers are not read (the PS2 pad has none). The force-feedback wheel
path stays out (I-04).

### 4.3 Lookback filter (in FUN_0050B088, after the poll)

If `A(10)` (LOOKBACK) ≠ 0: for every action i outside 22..25 whose (DVC, KEY) equals the binding of CAM_PAN_LEFT,
RIGHT, UP or DOWN, bytes [0..2] are zeroed. So while lookback is held, the d-pad pans the camera, and actions sharing
those buttons (MAP 4096, MUSIC_UP/DOWN, HYDRAULICS in the PS2 maps) are suppressed. Note that the HYDRAULICS press edge
is lost because [1] is zeroed too.

### 4.4 PS2 map A, for reference (psx2_controls_automatic_a.map)

STEER_AXIS 9/0 and STEER_AXIS_UP_DN 9/1 (left stick), GAS 6/64, BRAKE 6/128, REDUNDANT_GAS 9/3 (right stick Y),
HANDBRAKE 6/8, WEIGHT_XFER 6/4, NITRO 6/2, LOOKBACK 6/1, HEADLIGHTS 6/32, HORN 6/1024, HYDRAULICS 6/16384,
IN_ZONE 6/512, SHIFT_* 0/0. Map B changes HANDBRAKE to 512 and IN_ZONE to 8. Map C uses GAS 8, BRAKE 4,
HANDBRAKE 64, WEIGHT_XFER 32, NITRO 128, LOOKBACK 16 and has no REDUNDANT_GAS. The bit → physical button mapping
of `DAT_006BB57C` is ~(data[2] << 8 | data[3]) of the libpad report (movies.md: start 0x800, cross 0x40, …),
which fits these maps (GAS cross, BRAKE square, HANDBRAKE R1, HORN R3, IN_ZONE L3).

### 4.4.1 The hydraulics map (FUN_0050CD28)

A HYDRAULICS press that toggles the controller's flag 0x8000 (FUN_0050CDB0) calls FUN_0050CD28(C, on). On: the
player's live map 0x6F40D8 + p · 0x140 is cleared (FUN_004B9FA0) and filled by FUN_004BA430; off: the profile's map
is copied back (FUN_0050AEC0). Either way the controller is rebound (FUN_0050B428) and polled (FUN_0050B088). The
built-in map:

| Action | Binding |
|---|---|
| 0 STEER_AXIS / 1 STEER_AXIS_UP_DN | DVC 9 KEY 0 / 1 (left stick) |
| 2 GAS / 3 BRAKE | cross (0x40) / square (0x80) |
| 4 REDUNDANT_GAS | DVC 9 KEY 3 (right stick Y) |
| 11 CAM_UP / 13 MAP / 16 HEADLIGHTS / 17 HORN / 19 TALK | triangle / D-pad up / circle / R3 / select |
| 22 CAM_PAN_LEFT / 23 CAM_PAN_RIGHT | D-pad left / right |
| 26 HYDRAULICS / 35 IN_ZONE | D-pad down / L3 |
| 36..39 WHEEL_FRONT_LEFT / FRONT_RIGHT / BACK_LEFT / BACK_RIGHT | L1 (4) / R1 (8) / L2 (1) / R2 (2) |

Everything else is unbound while it is in use (no handbrake, nitro, shifts, look back, pause or music). The engine:
`controlmap::hydraulics_bindings`, selected independently for each local pad by `Input::set_hydraulics_map`
(GU-138). Turning it off uses the current profile, including edits made while active. The PC keyboard
and mouse keep their own maps. The supplied maps leave the four WHEEL_* actions unbound.

### 4.5 The saved maps (options +p · 0x140)

The profile (options structure 0x6E0398, savegame.md) begins with one 0x140-byte map per player, the same
`{int DVC, KEY}` × 40 layout. FUN_0050AEC0(p) copies the profile's map to the live map 0x6F40D8 + p · 0x140 (eight
words at a time). It runs when the first binding is constructed (FUN_0050AF78, guarded by DAT_0061B1B0), when a
controller is reset (FUN_0050CB68, for its player's map), from FUN_0050AE5C (which also sets 0x6F2CD8 + 12p +4 / +8)
and from the controls menu (FUN_00381B48, FUN_00381D00, FUN_00381FC8). FUN_0050AE88(p) stores the other way through
FUN_004BBBE8(options, p, live): FUN_004BA2F8 compares the 40 pairs, and only when one differs is the live map copied
into the profile and the options marked changed (FUN_004BBFE8(options, 1): +0x12924 = 1, so the profile is saved). The
controls menu calls it (FUN_00381FC8). The `.maps` loader (FUN_004BA378 → FUN_004BA020) fills separate 0x14C-byte list
entries (+0 the map; +0x140..+0x14B the entry's other fields, not traced), not the live table.

## 5. Summary: which actions feed which car value

| Car / arcade value | Actions |
|---|---|
| car+0x70 throttle, car+0x74 brake | GAS (2) − BRAKE (3) − REDUNDANT_GAS (4) [+ wheel pedals] → dz 0.4 → state machine |
| car+0x78 handbrake | HANDBRAKE (7), ramped up at tune+0x34 |
| car+0x6C steer / in+0x18 | STEER_AXIS (0) [+ wheel], pad shaping, speed scale tune+0x0C/+0x10, ramps tune+0x30/+0x38 |
| car+0x7C | STEER_AXIS_UP_DN (1), dz 0.8, sqrt, ramp tune+0x30/2; zero while WEIGHT_XFER is held |
| in+0x20 / in+0x24 | UP_DN (1) dz 0.4 / STEER_AXIS (0) dz 0.2; only while WEIGHT_XFER is held or on the lean edge |
| gear flags | brake-to-reverse state machine; manual iff SHIFT_UP and SHIFT_DOWN KEYs ≠ 0 |
| gear changes | SHIFT_UP (5) / SHIFT_DOWN (6) press edges, manual only |

## 6. Device selection (pad vs FF wheel) and wheelActive

With pad = `DAT_006F2CDC[p*3]` ≠ −1, wheel manager `W = DAT_00619408`, and
`present = W && FUN_00459E50(W, DAT_006D8F84[pad*0x30])`:

- If present and (`DAT_006D9010[pad*0xC0] ≠ 0` or ushort `+0x4E` > 0.5 or ushort `+0x50` > 0.5), relative to
  `0x6D8F80 + pad*0xC0`: **wheelActive** (bVar6) = true. If ffmode ≠ 2, then veh+0x14 vtable +0xC(0) and +0x30(1),
  and ffmode = 2.
- Otherwise, if the pad type `DAT_006BB574[pad*0x70] == 4` and (any button `DAT_006BB57C ≠ 0`, or any stick byte
  546/547/544/545 with |(b−127.5)·0.007843138| > 0.5, constant 0x3F000000), switch to the pad. If ffmode ≠ 1, a
  present wheel is released (FUN_0045DC30, byte cleared), and ffmode = 1.
- Then, if ffmode == 2: `*(u8*)ff = (DAT_006E0618[p] ≠ 0)`. If ffmode == 1: veh+0x14 vtable +0xC(DAT_006E0618[p] ≠ 0).
  DAT_006E0618 is the per-player vibration option `CM_Feedback` ("Vibration On" / "Vibration Off"): options struct
  0x6E0398 +0x280[p], set to 1 by the options reset FUN_004BC790.

For a pad-only port: wheelActive = false and ffmode ≠ 2, so the pad shaping and the smoothing apply.

### 6.1 Pad vibration (veh +0x14)

Traced 2026-12-07; ported as `engine/crates/mc3/src/rumble.rs` (all values and rules are listed there).

- **Pad side.** The pad array is 0x6BB400 + pad · 0x1C0 (init FUN_00237E08, update FUN_00238318). +0x22 / +0x23 are
  the act-direct bytes: FUN_00238818(v, pad, motor) writes motor 0 = int(clamp01(v)) and motor 1 =
  int(clamp01(v) · 255) and sets the dirty byte +0x28; the update sends them with FUN_00544488 (scePadSetActDirect)
  while the vibration flag +0x2C is set (FUN_00237FB8 sets it, and zeroes both bytes when clearing it). +0x18 is the
  actuator count.
- **Object.** The player setup FUN_0050C4C0 allocates 0x15C bytes, builds the car class (FUN_005A0CC8, vtable
  0x635FE0 over the base 0x634E68), points +0x10 at the player's pad, switches it on unless a force-feedback wheel
  is present, sets +0x04 = veh and stores it at veh +0x14. Base defaults: +0x14 = 3.0 (period cap), +0x28 = 0.1;
  the car class sets the period to 1/30 s (FUN_00560808). Methods: +0x0C on / off (FUN_005607C8), +0x10 is-on,
  +0x1C set a motor (FUN_00560850: value +0x20[m], time +0x18[m] = COP0 Count), +0x20 add a sequence to a motor
  (FUN_00560898, 8 slots per motor at +0x2C + m · 0x84: values, priorities +0x20, length +0x40, index +0x60; count
  +0xAC), +0x24 play an effect (FUN_005A0D90), +0x28 advance a motor (FUN_00560A40), +0x2C update (FUN_005A10F0 →
  FUN_00560B60), +0x30 reset (FUN_00560988). The update runs once a frame from App_UpdateWorld's FUN_0051A100
  (0x1A3900 while driving, after the physics world step; 0x1A3884 when paused): its tail calls the object manager
  FUN_00560D80()'s vt+0x18 FUN_002DA1C0 → FUN_0059BE80, which updates each object list in turn, the vibration
  objects (list +0x6C / +0x70) through vt+0x2C (0x59C2FC; PCSX2 call stack, port-checklist GU-71).
- **Effects.** FUN_005A0F28 (jump table 0x676860) fills the two motor sequences of effects 0..10 from 0x6231D8..
  0x623460. Callers: the car class's own update (0 skid, 5 bump stop / suspension velocity / engine below idle, 8 / 9
  / 10 surface `effect:` 0 / 1 / 2 above 10 m/s, 8 in fluid) and the pad branch of every force-feedback call (1 the
  damage response FUN_002D41E8 above ImpactThreshold, 1 / 2 the contact callback FUN_002D2CC8's impact and scrape
  branches, 3 the nitro FUN_002DA940, the slipstream turbo FUN_002E12EC, the death surface FUN_001BB508 and
  FUN_002C4BE4, 7 the wreck FUN_002D49D8 and Roar's traffic push FUN_0021C8E8).
- **Finished racers.** Both `play` and the update test the player's racer record byte +0 (race +0x98 + slot · 0xA4,
  set by the racer finish FUN_003F4D10) and reset the object (FUN_00560988(this, 1): motors 0) once it is set.

## 7. Not driving, network and replay

- **Not driving** (C+0x0A == −1 or inp == 0): if a network session is active and this player's id matches, run
  FUN_0050B088. Then go to FUN_0050F3E0. The car fields are not written by FUN_0050CE60.
- **FUN_0050F3E0** (network, only when FUN_004B7218() ≠ 0):
  - **Local player.** Values are quantized into the packet: throttle, brake and handbrake as bytes
    `(int)(v·255)` (+0x6C..+0x6E); steer and in+0x20/+0x24 as signed chars `(int)(v·127)` (+0x6F, +0x71, +0x72);
    gear (+0x70) = C+0x2C; gear flags (+0x73) = C+0x54. The flags are OR-accumulated into +0x68 while +0x74 is set.
    The zone counter goes in the top byte.
  - **Remote player.** C+0x28 = packet flags & 0xFFFFFF.
  - Both are then decoded (`b·0.003921569`, `c·0.007874016`) and applied exactly like §1 step 16, with
    FUN_002DDB10(car, (s8)+0x73). car+0x7C is written unquantized from C+0x1C. So in a network game the local car
    drives on quantized values.
- **FUN_0050F098** (stream/replay reader, **(inference)**, through FUN_0042FDB8/FUN_0042FE60): it reads throttle,
  brake and handbrake as `u8/255`, steer as `s8·0.007874016`, gear flags as s8, flags as u32, and +0x20/+0x24 as s8.
  It then applies them like FUN_0050F3E0, but without the DAT_00619DB8/DAT_00619958 horn guard.

## 8. Cross-check with vehicle-arcade.md

vehicle-arcade.md guesses car+0x74 = handbrake and car+0x78 = brake. The writer shows the reverse: **car+0x74 = brake
(C+0x10, state machine) and car+0x78 = handbrake (C+0x14, HANDBRAKE action)**. The arcade uses (+0x78 > 0 for
drift/Spin180/burnout yaw; +0x74 == 0 for brake-drift) fits a handbrake at +0x78. The arcade's "in" fields match C
(+0x18 steer, +0x20/+0x24 sticks, bit 0x1 = WEIGHT_XFER held, bit 0x80 = lean edge).

## 9. Open questions

1. **Q = FUN_002C31D8(veh)** (`*(*(veh+0x4C)+8)+0x3814 == 2`): resolved, the vehicle is a bike (two wheels; see
   vehicle-setup.md §2.7). It switches the reverse threshold
   (6.705 vs 2.235 m/s when automatic), the reverse throttle (−x vs a fixed 0.1) and the reverse→forward threshold
   (−6.705 vs −1.1175). No store to +0x3814 was found by an immediate-offset scan, so it is probably a struct copy.
   This must be settled before porting the reverse rule.
2. The source of `tune` (C+0x30 = `*(*(x+0x4C)+0x18)` at 0x50BDD4) and the values of +0x0C, +0x10, +0x18, +0x30,
   +0x34 and +0x38. Without them the smoothing, the handbrake ramp and the speed scale cannot be reproduced.
3. ~~DAT_006E0660 (`g`)~~: resolved, Steering Sensitivity, −1..1, default 0 (see §0).
4. Initial values of C+0x44 (drive state) and C+0x64 (ffmode) in the constructor FUN_0050C9E0 (not decompiled).
5. ~~XOR mask byte [3]~~: zeroed with the rest of the 40×4 action array by the binding constructor FUN_0050AF78
   (allocates 160 bytes at 0x50AFC0); no other writer in the controller code, so it is 0.
6. ~~Whether the map table base is `0x6F40D8 + p*0x140`~~: it is the live map (§4.5: the profile's copy is loaded
   there); FUN_004BA020 fills the `.maps` list entries instead. Which code copies a list entry to the live map for
   player p was not traced.
7. The bit layout of the pad button word DAT_006BB57C (physical button per KEY bit), and of the stick bytes
   0x6BB544..547 (RX, RY, LX, LY order inferred).
8. The meaning of car+0x7C on the car side (written from STEER_AXIS_UP_DN).
9. The NITRO consumers: car+0x184 (FUN_002E14D0/FUN_002E1560) and car+0x180 (FUN_002DA558/FUN_002DABC0). Which is
   nitrous? Also why are bits 0x4/0x8 left stale when neither condition holds?
10. The consumers of HEADLIGHTS (FUN_002F7608 on veh+8: glow.md, the high beams and the cop lights) and HORN (FUN_002D1A78 on veh+0xC) were not verified
    beyond the call. The controller vtable +0x28 call is unidentified.
11. Game mode `*(DAT_00619B10+0x18) == 0x12` (no negative pedal) and the guards `*(DAT_00619DB8+4) < 6` and
    `DAT_00619958 +8/+9` are not identified.
12. FUN_002674F0 (the gear change itself: clutch and shift timing) is not traced here.

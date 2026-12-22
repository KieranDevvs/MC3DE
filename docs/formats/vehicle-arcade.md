<!-- Traced from SLES_537.17 (FUN_002D53E0) by reading the Ghidra output and EE disassembly. Spot-checked: asinf helper, input fields. -->
# FUN_002D53E0: vehCarSim arcade-handling update

These notes come from `scratch/arcade.c` (the Ghidra C). Every float that looked ambiguous was checked against
the EE disassembly (`python scratch/eedis.py 0x2d53e0 0x2d7f80`). Where a statement is an inference, it says so.

## 0. Conventions and helper semantics

### Names used below

| Name | Expression | Notes |
|---|---|---|
| `V` | param_1 (iVar12) | the vehCarSim object |
| `T` | `FUN_002d5338(V)` | This is just `*(V+4)`, the arcade tune (FUN_002D85A0 schema). |
| `car` | `*(V+8)` | the car simulation |
| `in` | `*(V+0x18)` | Input/controller struct. The fields used are +0x18, +0x20, +0x24 and +0x28 (flags). |
| `b` | `*(car+0x68)+0xC` (pfVar2 / s5) | the rigid body |
| `cfg` | `*(car+0xB4)` (`FUN_002dce90(car)` returns `car+0xB4`) | car config object, see §3 |
| `obj4` | `*(car+4)` (`FUN_002dcea0(car)` returns `*(car+4)`) | see §3 |
| `W0` | `*(car+0xD8)`, `W1` = `*(car+0xDC)`, `W2` = `*(car+0xE0)`, `W3` = `*(car+0xE4)` | the four wheels |
| `n` | `FUN_0025f918(car)` (iVar6, s6) | Number of wheels whose +0x171 contact byte is set (verified by disassembly). |
| `N` | `car+0x18` | wheel count |
| `ratio` | `(float)n / (float)N` | contact ratio |
| `dir` | `FUN_0025fa00(car)` | From the transmission gear (`*(car+0x14)+0x14`): gear ≥ 2 → +1, gear 1 → 0, gear 0 → −1 (verified). |
| `dt` | `DAT_00618E20` | = 1/60 (0x3C888889) |
| `HZ` | `DAT_00618E28` | = 60.0 |

**Wheel roles.** The roles below are inferred from use, and the left/right assignment is uncertain:
- W1 (`+0xDC`) and W3 (`+0xE4`) are the rear pair. The wheelie pivots on them, and `W3 == 0` is tested as if a
  2-wheeled vehicle has only W0 and W1.
- W0 (`+0xD8`) and W2 (`+0xE0`) are the front pair.
- W0 and W1 are one side, and W2 and W3 are the other side. The lean code uses {W1, W0} for `V+0x12 < 0` and
  {W3, W2} for `V+0x12 > 0`.

**Wheel fields** (per the tyre-force trace): +0xA4 lateral contact velocity; +0xC0 axis paired with +0xA4 (lateral axis); +0xCC
contact normal; +0xD8 axis paired with +0xA8 (longitudinal axis), so +0xDC is that axis's **y** component; +0xE4
wheel centre; +0xF8 longitudinal position (docs: "wheel longitudinal position z = wheel +0xF8"); +0x124 grip; +0x168
skid; +0x171 contact; +0x184 axle reaction torque.

**Note:** the table in `docs/formats/vehicle-physics.md` swaps these: it calls +0xA4 longitudinal and +0xC0
forward. The wheelie code (§2.6) uses +0xC0 as the axis across the rear axle, since it substitutes the normalised
`W3.centre − W1.centre`. That supports this mapping (+0xC0 lateral). See open questions.

**Body** (`b`, from `docs/formats/vehicle-physics.md`, consistent with the accessors below):

| Offset | Meaning |
|---|---|
| `b[0]` | mass |
| `b[1]` (+4) | 1/mass |
| `b[2..4]` (+8/+0xC/+0x10) | inertia diagonal Ix, Iy, Iz |
| +0x14 | inverse inertia diagonal |
| `b[0x10..0x12]` (+0x40) | linear velocity |
| +0x4C..+0x54 | angular velocity (world) |
| `b[0x18..0x1A]` (+0x60) | rotation row R0, read here as the body x axis ("right") |
| `b[0x1B..0x1D]` (+0x6C) | row R1, the y axis ("up") |
| `b[0x1E..0x20]` (+0x78) | row R2, the z axis |
| `b[0x21..0x23]` (+0x84) | position (centre of mass) |
| +0x90 | force accumulator |
| +0x9C | torque accumulator |
| +0xA8 / +0xB4 | extra force / extra torque terms |

FUN_0059CF50 confirms that the rows are the body axes in world space: world = l.x·R0 + l.y·R1 + l.z·R2 + pos.

`fwd` (fVar26) is computed at the top as `-(b.vel · M[+0x28..+0x30])`, where `M = *(obj4 + 0x18)`. It is used
everywhere as a signed forward speed (m/s). M is probably a transform with rows at +0x10/+0x1C/+0x28. That would
make +0x28 the z axis (so forward = −z, hence the minus sign) and +0x14 R0.y, as used by the air roll. This is
**uncertain**.

### Helper functions (all checked by disassembly)

| Function | Semantics |
|---|---|
| `FUN_0057A728(b, F)` | `b+0x90 += F` (force at the COM). |
| `FUN_0057AFB0(b, a)` | `b+0x90 += b.mass·a` (an acceleration). |
| `FUN_0057AC30(b, τ)` | `b+0x9C += τ`. |
| `FUN_0057B018(s, b)` | `b+0x9C += s·Ix·R0`: angular acceleration about the body x axis (pitch). |
| `FUN_0057B0E8(s, b)` | `b+0x9C += s·Iy·R1`: about the body y axis (yaw). |
| `FUN_0057B080(s, b)` | `b+0x9C += s·Iz·R2`: about the body z axis (roll). Ghidra drops the `b` argument at the two lean-end calls, but the disassembly passes `a0 = b`. |
| `FUN_0057AF60(b, v)` | `b+0xB4 += v`, with no scaling. Per the docs, the "extra" term is added to the step impulse without dt, so it acts as an **angular impulse**. |
| `FUN_0057BF70(t, b, out)` | `out = b+0x90`, plus `t·(b+0xA8)` when t > 0. It is called here with t = 0 (f12 = 0, verified), so it reads the current accumulated force. |
| `FUN_0059CF50(V, F, P)` | Force at a world point: `b+0x90 += F`, `b+0x9C += (P − worldCOM) × F`. worldCOM = R·(car+0x5C) + pos. |
| `FUN_0059D0E8(V, τ, r)` | **Torque about a pivot.** See the steps below. |
| `FUN_0041CF50(x, y)` | powf |
| `FUN_0041C8B0` | sinf |
| `FUN_0041CAD0(x)` | **asinf**: `atan2(x, sqrt(1−x²))`, or ±π/2 when 1−x² ≤ 0 (verified). |
| `FUN_0041CC00(y, x)` | **atan2f(y, x)** (verified: the ±π/2 special cases, then y/x). |
| `FUN_003A6100(t, x0, v0, x1, v1)` | Kinematic acceleration solve. See the steps below. |
| `FUN_002DDB98(car, v)` | `car+0x5C..+0x64 = v`: sets the centre-of-mass offset. |
| `FUN_00267580(trans)` | `*(*(trans+4))`: the gear count, so `count − 1` is top gear. |

**FUN_0059D0E8(V, τ, r) steps:**
1. `τs = τ ∘ car+0x44` (component-wise, world axes).
2. `b+0x9C += τs`.
3. `M3 = FUN_003A7828(b+0x60, b+0x14)`: the world inverse-inertia tensor Rᵀ·diag(I⁻¹)·R (verified: it scales the
   rotation rows by the inverse inertia diagonal, transposes R with FUN_00240F30 and multiplies with FUN_0023E978).
4. `α = M3·τs`.
5. `b+0x90 += mass·(r × α)`.

That linear term is exactly the COM acceleration of a body spinning about the point COM + r. So every
`FUN_0059D0E8` call below is "apply angular acceleration-like torque τ, pivoting about point P", with
`r = P − b.pos`. `car+0x44` is the per-axis ratio of the body's InertiaBox inertia to the inertia of a Size box of
the same mass (vehicle-setup.md step 6; FUN_003A7B90 is the box inertia m·(y² + z²)/12, …, verified), so arcade
torques scale with how much heavier the tuned inertia is than the car's bounding box.

**FUN_003A6100(t, x0, v0, x1, v1) steps:**
- If t ≤ 1e-6 (0x358637BD), return 0.
- Otherwise let d = x1 − x0 and h = t/2.
- If (v0+v1) ≠ 0 and 0 < 2d/(v0+v1) < t, return (v1² − v0²)/(2d).
- Otherwise return 2(d − v0·h)/h².

### Driver inputs (car+0x6C..+0x78)

| Local | Field | How it is used here | Meaning (from the core input step, vehicle-setup.md §2) |
|---|---|---|---|
| — | car+0x6C | Multiplied by sign(fwd), by WheelFront SteeringLimit (`cfg+0x54→+0x24`) and by the turn tunes | **steering** |
| fVar27 (f29) | car+0x70 | Multiplies the drift thrust, the wheelie target angle and the wobble | **throttle** (written to engine +0x18) |
| fVar24 (f25) | car+0x74 | Must be 0 for brake-drift and > 0 for Spin180 | **brake** (scales the wheels' BrakeCoef torque +0x144) |
| fVar28 (f28) | car+0x78 | Must be > 0 for burnout yaw, drift, Spin180 and Reverse180; == 0 for the wheelie and wobble; the drift-thrust envelope target | **handbrake** (scales HandbrakeCoef torque +0x148) |

So the drift needs the handbrake without the brake, and Spin180 needs both.

`in+0x18` behaves as a steer value in [−1, 1] (signs pick the wheels; `1 − |x|`). `in+0x24` and `in+0x20` behave
as stick X / stick Y (air yaw / air pitch; the sign of +0x24 picks the lean side). `in+0x28` holds flags: bit 0x1
is a held modifier/stunt button and bit 0x80 triggers the lean. All of these are **uncertain** names.

## 1. Top-level outline (in order)

```
prologue:
  g     = vcall(*(*(*(car+0x68))+4), +0x38)() * -9.8      (fVar15, f27; 0xC11CCCCD = -9.8)
  n     = FUN_0025f918(car)
  in74  = car+0x74 ; in78 = car+0x78 ; in70 = car+0x70
  fwd   = -(b.vel · M[+0x28..+0x30]),  M = *(obj4+0x18)

A. if (V+0x14 & 0x20000)                       -- burnout yaw / brake-drift
     A1. burnout yaw   if T.BurnoutTurn>0 && in78>0 && car+0x150>0 && n==N
     A2. brake-drift   (taken via LAB_002d5c90) if T.BurnoutTurn<=0 || in78<=0 || car+0x150<=0
         (when BurnoutTurn>0, in78>0, burnout>0 but n!=N: neither A1 nor A2)
     A3. if car+0x150 == 0:  V+0x38 = -b.angVel.y   (b+0x50)
B. airtime / landing (always):
     if n==0: V+0x44 += DAT_00618E54            (DAT_00618E54 = 1/60 in the image)
     else if V+0x44 > 0: V+0x44 = 0; (short)V+0x48 = 30
C. if (V+0x14 & 0x20000) && T.DriftThrust>0 && car+0x150==0   -- drift thrust + axle torque damping
D. if (car+0x14C & 2) == 0 && (V+0x14 & 0x80000) && N==4    -- LEAN (two-wheel driving)
E. if (V+0x14 & 0x100000)                                     -- WHEELIE (active iff car+0x150>0 && in78==0)
F. if T.Turn > 0                                              -- yaw: Spin180 / Reverse180 (needs 0x10000) or turn assist
G. if car+0x150 > 0 && T.WobbleAmplitude != 0                 -- burnout wobble
H. if (car+0x14C & 1)==0 && (V+0x14 & 0x40000)                -- AIR CONTROL (yaw/pitch/roll)
     else return early (H is last, so the effect is only skipping H)
```

**Bitmask summary for V+0x14** (base FUN_0059CEE8 0x70001; the player's arcade set-up FUN_0050C280 adds 0x80000
and, when the car object's +0x11A8 `WheelieBarIdx` is below 1 (no wheelie bar), 0x100000, else clears it; the AI's
FUN_00416BB8 does the same and also clears 0x10000. A two-wheeler instead gets the bike arcade object FUN_00308F60
(vtable 0x628100, update FUN_00309070, flags |= 0x180000; ported, `carsim::bike`, F-19):

| Bit | Enables |
|---|---|
| 0x10000 | Spin180 / Reverse180 in place of turn assist (inside F) |
| 0x20000 | burnout yaw, brake-drift and drift thrust (A and C) |
| 0x40000 | air control (H) |
| 0x80000 | lean / two-wheel stunt (D) |
| 0x100000 | wheelie (E) |

`car+0x14C` (u16) bit 1 skips D (the jump goes straight to E). Bit 0 skips H. They are the "ability locked" bits,
set once when the car is built — the player's setup FUN_00511258 at 0x5114F4 (not in a network game, FUN_004B7218)
and the racer set-up FUN_00402700 at 0x402A38 (also 0x3FE054 / 0x3FE3BC) call FUN_002DF9A0 — from the career
unlocks (`IsUnlocked` FUN_004D7500, progress.md; all unlocked when DAT_00619B20 is set, which nothing writes):
bit 0 = reward 16 `IAC` (in-air control) locked (FUN_004D4808), bit 1 = 15 `2WD` (FUN_004D47C8), bit 2 = 14 `BO`
(burnout start, FUN_004D4788), bit 3 = 12 `NITRO` (FUN_004D4708; always set for race types 18 frenzy and 21
autocross), bit 4 = 13 `SST` (FUN_002DFAE0 → FUN_004D4748). AI cars (vehicle +0x5E) clear bits 0, 1 and 3, set
bit 2 only when `AI_BO` (0x13, FUN_004D4958) is locked with DAT_00619B00 = 2, and bit 4 from `AI_SST` (0x12,
FUN_004D4930); a racer whose path object +8 is 1 (the cop path FUN_00411000) instead just gets bit 4. The shipped
rules unlock `IAC` / `2WD` / `BO` / `NITRO` / `SST` at `CO_MIN 1`, which a fresh profile already has (its career
order starts at the lowest `.loc` CareerOrder, 1; progress.md), and have no `AI_*` rows but `AI_NITRO` (unread by
FUN_002DF9A0): so outside frenzy and autocross every bit is clear. Readers: bit 0 the air control (0x2D7CEC), the
rider pose sampler FUN_002E5BC0 and FUN_00309070; bit 1 the lean (0x2D630C); bit 2 the start line (0x2DDD40) and
the burnout (0x2DE7D8), the AI launch (0x417340); bit 3 the nitro fire test FUN_002DAB28, the HUD nitro bar
FUN_0028B018 and the AI nitro (0x4175C0); bit 4 the slipstream turbo's update FUN_002E0CA8 (0x2E0F84) and fire
test FUN_002E14D0, the AI's request (0x417500). Ported: `vehicle::locks`, `Car::locks` (frenzy / autocross NITRO,
the cop's SST) and every reader but FUN_002E5BC0 / FUN_00309070 (rider poses, F-19).

## 2. Feature branches in detail

### 2.1 A1: burnout yaw (flag 0x20000)

Gate: `T.BurnoutTurn(+0xAC) > 0 && in78 > 0 && car+0x150 > 0 && n == N` (all wheels in contact).

```
s      = car+0x150 * powf(engine.omega(+0x8) / engine.optOmega(+0x44), 0.5) * in+0x18     (fVar18)
turnK  = (dir < 0 ? T.BurnoutTurnRev(+0xB0) : T.BurnoutTurn(+0xAC))
grip   = (*(*(car+0xD0)+0x18))+0x124     -- grip of the wheel referenced by car+0xD0 → +0x18 (which wheel: uncertain)
drive  = *(cfg+0x50)                     -- int; 1 or 3 → rear pair (W1/W3), else front pair (W0/W2)
```

Wheel selection for drive ∈ {1, 3}:
- `Nsum = W1.CC + W3.CC`.
- s < 0 → use W3: P = W3.centre(+0xE4), A = W3.+0xC0, vlat = W3.+0xA4.
- s > 0 → use W1, with the same fields.
- s == 0 → the averages of W1 and W3 (P, A and vlat each ×0.5).
- Then `W1.skid(+0x168) = 0` and `W3.skid = 0`.

Wheel selection for any other drive value:
- First `s = s + s`, which doubles it. This doubled s is used everywhere below, including the lean term and the
  sign tests.
- `Nsum = W0.CC + W2.CC`.
- s > 0 → W2; s < 0 → W0; s == 0 → the averages.
- Then `W0.skid = 0` and `W2.skid = 0`.

The sign→side mapping is opposite between the two pairs: on the rear pair s > 0 picks W1, on the front pair it
picks W2.

Then:

```
Nh     = Nsum * 0.5                         (NOT normalised)
r      = P - b.pos
wN     = -(b.angVel(+0x4C..+0x54) · Nh)     (fVar23)
target = (float)dir * T.BurnoutLimit(+0xA8) * s      (fVar21)
if sign(target) != sign(V+0x38): V+0x38 = 0          (sign() returns -1/0/+1)
V+0x38 moves toward target by T.BurnoutRate(+0xA4)*dt, clamped so it does not overshoot
τ      = Nh * ( -((V+0x38 - wN) * turnK * grip * b.mass) )
FUN_0059D0E8(V, τ, r)                                 -- yaw about the normal, pivoting at the selected wheel
if T.BurnoutLean(+0xB4) != 0:  FUN_0057B080(s * T.BurnoutLean, b)   -- roll accel about R2 (×Iz)
a      = FUN_003A6100(1 - T.BurnoutGrip(+0xB8), vlat*dt, vlat, 0, 0)
         -- registers verified: f12=1-grip, f13=vlat*dt, f14=vlat, f15=0, f16=0
         -- so d = -vlat*dt, h = (1-BurnoutGrip)/2. The first branch can never be taken, since 2d/(v0+v1) = -2dt < 0.
         -- a = 2*(-vlat*dt - vlat*h)/h²     (0 if 1-BurnoutGrip <= 1e-6)
F      = A * (a * car+0x150 * b.mass)
FUN_0057A728(b, F)                                     -- lateral force at the COM
```

In the disassembly, `turnK·grip` is multiplied first into f24. Ghidra reorders this, but the product is the same.

### 2.2 A2: brake-drift yaw (flag 0x20000, LAB_002d5c90)

Gate: reached when A1's first two tests fail, then requires
`T.Drift(+0x10) > 0 && in78 > 0 && in74 == 0 && fwd > 10`.

```
sp     = (fwd < 25) ? fwd*fwd*0.04 : fwd        (0x3D23D70A = 0.04; continuous at 25)
steer  = in+0x18
if W3 == 0:  Nn = W1.CC;           P = W1.centre
else:        Nn = normalise((W1.CC + W3.CC)*0.5);  P = (W1.centre + W3.centre)*0.5
τ      = Nn * ( -(sp * in78 * steer * ratio * T.Drift * b.mass) )
FUN_0059D0E8(V, τ, P - b.pos)                   -- yaw about the rear contact normal, pivot = rear axle
```

### 2.3 A3: burnout yaw-rate reset

Still inside flag 0x20000: `if car+0x150 == 0: V+0x38 = -b.angVel.y` (b+0x50).

This seeds the ramp state with the current yaw rate, using world y, not the contact normal.

### 2.4 B: airtime and landing cooldown (unconditional)

```
if n == 0:              V+0x44 += DAT_00618E54        (1/60 initial value; separate global from DAT_00618E20)
else if V+0x44 > 0:     V+0x44 = 0;  (short)V+0x48 = 30
```

### 2.5 C: drift thrust and axle-torque damping (flag 0x20000)

Gate: `T.DriftThrust(+0x8C) > 0 && car+0x150 == 0`.

```
bk = max(in78, 0)                                  (fVar18)
envelope V+0x1C:
   if bk > V+0x1C:      V+0x1C = bk                (instant rise)
   else if bk < V+0x1C: V+0x1C -= T.DriftDecay(+0x90)*dt, clamped to >= bk
   (a rising-ramp branch exists in the C but is unreachable)
if V+0x1C > 0:
   vhat = normalise(b.vel)                          (0 vector if |v| = 0)
   c    = clamp(|vhat · R0|, 0, 1)                  (min.s/max.s, verified)
   k    = (c <= 0) ? 0 : (c >= 1) ? 1 : sinf(c * π * 0.5)
   m    = V+0x1C * T.DriftThrust * car+0x148 * ratio * k * in70 * grip
          grip = (*(*(car+0xD0)+0x18))+0x124
   if transmission.gear(+0x14) == FUN_00267580(trans) - 1:  m *= 0.5     -- top gear halves it
   FUN_0057AFB0(b, R2 * -m)                         -- acceleration along -R2 (forward if forward = -z)
for every wheel i < N:  wheel(+0x184) *= (1 - bk*0.5)                       -- axle reaction torque scaled
```

The wheel loop runs whenever the gate holds, even if `V+0x1C == 0`. The meaning of `car+0x148` is unknown. In the
wheel docs, +0x148 is handbrake torque on a *wheel*; car+0x148 is a different struct.

### 2.6 D: lean / two-wheel driving (flag 0x80000)

Gate: `(car+0x14C & 2) == 0 && (V+0x14 & 0x80000) && N == 4`.

The code copies b+0x60..+0x8C. The only value used from it is `up_y = b+0x70` (R1.y).

**Start** (all must hold):
- `(short)V+0x48 == 0`, n ≠ 0, `up_y > 0.8` (0x3F4CCCCD), car+0x150 == 0
- `in+0x28 & 0x80`
- `(short)V+0x12 == 0`

If all hold:
- If `car+0xB0 > T.LeanSpeedMin(+0x64)`:
  - Set `V+0x12 = -1` if `in+0x24 < 0`, or `+1` if `in+0x24 > 0`. When it is exactly 0, V+0x12 stays 0.
  - If V+0x12 == −1:
    - Set the COM offset (FUN_002DDB98) to `( -T.LeanCOG(+0x6C) * cfg+0x28 * 0.5, car+0x60, car+0x64 )`.
    - Apply the angular impulse `FUN_0057AF60(b, R2 * (T.LeanImpulseUp(+0x5C) * b.mass * (1/30)))`. The constant
      0x3D088889 is 0.033333335; the call is skipped if b == 0.
  - If V+0x12 == +1: the COM x is `+T.LeanCOG * cfg+0x28 * 0.5`, and the impulse is
    `R2 * (-T.LeanImpulseUp * b.mass / 30)`.
  - If V+0x12 is still 0: set `V+0x2C = 0` and skip to the roll capture.
  - For ±1, also:
    - `*( *(obj4+0x50) + 0x54 ) + 0x24 = T.LeanSteerLimit(+0x68)`. This overwrites a float in some data block,
      probably SteeringLimit (+0x24) of a wheel data block. It is **not restored** in this function.
    - `V+0x48 = 30` and `V+0x2C = 0`.
- Otherwise (speed too low): `V+0x2C = 0`.
- Roll capture (LAB_002d6648): `V+0x28 = asinf(R0.y)` (b+0x64), the current roll.

**Every frame in D:** `if (short)V+0x48 > 0: V+0x48 -= 1`.

**Active** (`V+0x12 != 0`):

1. *End A.* The lean ends unless `(in+0x28 & 1) && V+0x12 != ±99`. When it ends:
   - If n ≠ 0, apply the impulse `FUN_0057AF60(b, R2 * (∓T.LeanImpulseDn(+0x60) * b.mass / 30))`. It is
     −LeanImpulseDn for V+0x12 < 0 and + for > 0.
   - Then `V+0x12 = 0` and `V+0x48 = 10`.
2. If V+0x12 == 0 now (LAB_002d68b0):
   - Set the COM offset to `(0, car+0x60, car+0x64)`. Its x is forced to 0, not restored to the original value.
   - Set `V+0x2C = 0` and `V+0x28 = 0`, then leave D.
3. Otherwise, *end B*. It triggers if any of these holds:
   - `car+0xB0 < T.LeanSpeedMin`
   - `V+0x48 == 0 && *(*(car+0x68)+0x10)+0x10 < 0`: car +0x68 is the collider (+0 inst, +0xC body, +0x10 → the
     4 × 3 matrix FUN_004DB030 copies into the inst), and +0x10 in that matrix is the up row's y: the car is upside
     down.
   - `V+0x48 == 0 && n == 0 && V+0x44 > 1.0`
   
   When it triggers:
   - If n ≠ 0, apply `FUN_0057B080(∓T.LeanImpulseDn, b)`. This is a roll *angular acceleration* (×Iz), not an
     impulse: −LeanImpulseDn for V+0x12 == −1, otherwise +.
   - Then `V+0x12 = 0`, `V+0x48 = 10`, and go to step 2.
4. If `T.Lean(+0x28) > 0`, apply the lean torque below.

**Step 4 (lean torque).** The stats call:
- If `obj4+0x5E == 0`, call `FUN_0051a050(DAT_0061B1E0, obj4+0x5D)` and then FUN_00513718.
- If that result is non-zero, record `car+0xB0*dt` twice via FUN_004BEFD0 and `DAT_00619DF8` vtable +0x24.
- The two keys are the strings "gm2W" (0x648F7B) and "nm2W" (0x648F80).
- This is probably stats accumulation (distance on two wheels). That is **uncertain** and has no physics effect.

Hinge line (default `Nsum = (0, 1, 0)`):

| | V+0x12 < 0 | V+0x12 > 0 |
|---|---|---|
| Nsum | `W1.CC + W0.CC` (not halved) | `W3.CC + W2.CC` |
| P | `(W1.centre + W0.centre) * 0.5` | `(W3.centre + W2.centre) * 0.5` |
| ax | `(W1.centre - W0.centre) / (W1.+0xF8 - W0.+0xF8)` | `(W3.centre - W2.centre) / (W1.+0xF8 - W0.+0xF8)` |

For V+0x12 > 0 the divisor is the W1/W0 wheelbase, not W3/W2.

```
tgt   = -(float)V+0x12 * T.LeanAngle(+0x48)
V+0x28 moves toward tgt by T.LeanRate(+0x50)*dt, no overshoot
e     = asinf(R0.y) - V+0x28
de    = (V+0x2C != 0) ? (e - V+0x2C) * 60 : 0
V+0x2C = e
k     = T.Lean(+0x28)
if T.LeanLimit(+0x54) > 0:  e = clamp(e, -LeanLimit, +LeanLimit);  k = T.Lean / T.LeanLimit
sq    = (k > 0) ? sqrt(k) : 0
mag   = -(k*e + 2*T.LeanDamp(+0x58)*sq*de) * b.mass
FUN_0059D0E8(V, ax * mag, P - b.pos)          -- roll about the wheel line on the grounded side
if Nsum.y < 0.9 (0x3F666666):  V+0x12 = (V+0x12 < 0) ? -99 : 99   -- ends via End A next frame
```

### 2.7 E: wheelie (flag 0x100000)

Reached from D's exit, or directly when car+0x14C bit 1 is set.

**Inactive** (`car+0x150 <= 0 || in78 != 0`): `V+0x34 = asinf(R2.y)` (b+0x7C).

**Active** (`car+0x150 > 0 && in78 == 0`, i.e. burnout built up and then in78 released).

Axis `A` and slope `sl`:

| Rear wheels in contact | A | sl |
|---|---|---|
| W1 and W3 both (W3 ≠ 0) | `normalise(W3.centre - W1.centre)` | `(W3.+0xDC + W1.+0xDC)*0.5` |
| only W1 (or W3 == 0) | `W1.+0xC0` | `W1.+0xDC` |
| only W3 | `W3.+0xC0` | `W3.+0xDC` |
| neither | `(0,0,0)` | `0` |

Then:

```
nrm   = A × R1                         (verified: z = A.x*R1.y - A.y*R1.x, etc.)
th    = in70 * T.WheelieAngle(+0x74)
t1    = -th * atan2(car+0xB0², -g)     (g = vcall*-9.8, so -g = +9.8*scale; verified f12 = v², f13 = -g)
acc   = (b+0x90 force accumulator, via FUN_0057BF70 with t=0) * b[1](1/mass)
t2    = 0
if (acc · nrm) < 0:  t2 = atan2(acc·nrm, -g) * th
e     = (R2.y - sl) - sinf(t1*0.75 + t2*0.25)          (0x3F400000 / 0x3E800000)
de    = (e - V+0x34) * 60          -- no zero test here, unlike lean/turn
V+0x34 = e
k     = T.Wheelie(+0x2C)
if T.WheelieLimit(+0x7C) > 0:  e = clamp(e, ±WheelieLimit);  k = T.Wheelie / T.WheelieLimit
sq    = (k > 0) ? sqrt(k) : 0
mag   = (k*e + 2*T.WheelieDamp(+0x80)*sq*de) * b.mass        (positive sign, unlike lean)
P     = (W3 != 0) ? (W1.centre + W3.centre)*0.5 : W1.centre
FUN_0059D0E8(V, A * mag, P - b.pos)          -- pitch about the rear axle line, pivot at the rear axle
```

Points to note:
- `e` mixes a sine (R2.y) with a slope sine and the sine of an angle. It is a sine-space error.
- V+0x34 holds asinf(pitch) while inactive and a sine difference while active. On the first active frame, `de` is
  computed against the asin value.
- With no rear contact, A = 0, so the torque is zero, but V+0x34 still updates.
- WheelieRate (+0x78), WheelieBoostAcc (+0x94) and WheelieBoostDuration (+0x98) are **not read** in this function.
- Ported (V-05): `Arcade::wheelie`, the flag from `Arcade::set_wheelie_bar` (`Car::select_parts`).

### 2.8 F: yaw torques (gate `T.Turn(+0xC) > 0`)

Common setup. It dereferences W3 without a null check.

```
P  = (W1.centre + W3.centre)*0.5;   r = P - b.pos
Nn = normalise((W1.CC + W3.CC)*0.5)
τ  = (0,0,0)
```

The branches, in priority order:

1. **Spin180**: when `(V+0x14 & 0x10000) && in74 > 0 && in78 > 0 && car+0x150 == 0`.
   ```
   m = car+0x6C;  if |fwd| < 25: m *= |fwd|*0.04
   m = m * ratio * T.Spin180(+0x14) * b[3](Iy, body+0xC)
   V+0x24 = 0
   τ = Nn * (-m)
   ```
2. **Reverse180**: tested next, at LAB_002d7574. It needs `(V+0x14 & 0x10000) && in78 > 0`, and either
   car+0x150 == 0 or in70 == 0.
   - If none of that holds, go to turn assist.
   - If transmission gear == 0 and `fwd < -5`:
     ```
     m = -car+0x6C;  if |fwd| < 10: m *= |fwd|*0.1
     τ = Nn * ( -(m * ratio * T.Reverse180(+0x18) * Iy) )
     ```
   - In every case of this branch: `V+0x24 = 0`. τ stays zero when the gear is not reverse or `fwd >= -5`.
3. **Turn assist** (LAB_002d7688):
   - **T.TurnFactor(+0x30) <= 0 (simple):**
     ```
     m = car+0x6C * sign(fwd)            (sign: +1/0/-1)
     if |fwd| <= 0: m = 0;  else if |fwd| < 5: m *= |fwd|*0.2
     m = m * ratio * wheel[0].grip(**(car+0x1C)+0x124) * T.Turn * b.mass
     τ = Nn * (-m)
     ```
   - **T.TurnFactor > 0 (yaw-rate servo):**
     ```
     wN   = b.angVel(+0x4C) · Nn
     d    = *(cfg+0x54)            -- probably wheel data: +0x24 SteeringLimit, +0x64 OptimumSlipPercent (uncertain)
     dAng = car+0x6C * (1 - d+0x64) * d+0x24
     L    = W1.+0xF8 - W0.+0xF8     (wheelbase)
     e    = ( T.TurnFactor * ((-T.TurnBias(+0x40) * fwd * dAng) / L)
              + (1 - T.TurnFactor) * wN + V+0x20 ) - wN
     de   = (V+0x24 != 0) ? (e - V+0x24)*60 : 0
     V+0x24 = e
     k    = T.Turn
     if T.TurnLimit(+0x38) > 0:  e = clamp(e, ±TurnLimit);  k = T.Turn / T.TurnLimit
     sq   = (k > 0) ? sqrt(k) : 0
     m    = k*e + 2*T.TurnDamp(+0x3C)*sq*de
     if |fwd| < 10: m *= |fwd|*0.1
     m   *= ratio * wheel[0].grip * b.mass
     τ    = Nn * m             (no negation in this path)
     ```

Then `FUN_0059D0E8(V, τ, r)` is always called within F, even with τ = 0.

Unit oddity: Spin180 and Reverse180 scale by `Iy` (b+0xC), but turn assist, drift and burnout scale by `mass`
(b+0). All of them then pass through the same pivot-torque helper.

### 2.9 G: burnout wobble (gate `car+0x150 > 0 && T.WobbleAmplitude(+0xA0) != 0`)

```
V+0x3C += dt
V+0x3C  = (T.WobbleFrequency(+0x9C) == 0) ? 0
          : V+0x3C - (float)(int)(V+0x3C / Freq) * Freq       (truncating fmod; Freq is really a period)
if in78 == 0 && dir >= 1:
   amp = (V+0x3C <= Freq*0.5) ? T.WobbleAmplitude : -T.WobbleAmplitude     (square wave)
   w   = amp * in70 * (1 - |in+0x18|) * powf(car+0x150, 0.35)               (0x3EB33333 = 0.35)
   if fwd < 10:  w *= fwd*0.1       -- NO abs (verified): sign flips if fwd < 0
   if vcall(car vtable +0x38)() <= 0  &&  (in+0x28 & 1) == 0:
       Lat = average of W1.+0xC0 / W3.+0xC0 over rear wheels in contact (one → that one, none → 0)
       F   = Lat * (w * b.mass)
       P   = (W1.centre + W3.centre) * 0.5        (W3 not null-checked)
       FUN_0059CF50(V, F, P)                     -- lateral force at the rear-axle midpoint
```

The car vfunc +0x38 is also compared with a threshold in H, where it must exceed ~0.1. It is probably time
airborne, so here "≤ 0" would mean grounded. **Uncertain.**

### 2.10 H: air control (gate `(car+0x14C & 1) == 0 && (V+0x14 & 0x40000)`; otherwise return)

```
q    = (obj4+0x5E != 0)                          (bVar3; byte)
thr  = (q ? 0 : 0.1) * DAT_00618E50              (DAT_00618E50 = 1.0 in the image)
if (in+0x28 & 1) && vcall(car,+0x38)() > thr && (short)V+0x12 == 0 && (short)V+0x10 == 0
   && (T.Yaw(+0x1C) > 0 || T.Pitch(+0x20) > 0 || T.RollTorque(+0x24) > 0):
     y = T.Yaw, p = T.Pitch;  if !q: y *= 1/DAT_00618E50, p *= 1/DAT_00618E50
     FUN_0057B0E8(-y * in+0x24, b)               -- yaw accel about R1 (×Iy)
     FUN_0057B018( p * in+0x20, b)               -- pitch accel about R0 (×Ix)
     roll = asinf(M+0x14)                        (M = *(obj4+0x18); probably R0.y of that transform)
     d    = (roll - V+0x40) * 60;   V+0x40 = roll
     k    = T.RollTorque
     if T.RollLimit(+0x84) > 0: roll = clamp(roll, ±RollLimit); k = T.RollTorque / T.RollLimit
     sq   = (k > 0) ? sqrt(k) : 0
     t    = k*roll + 2*T.RollDamp(+0x88)*sq*d
     if q: t *= 5
     FUN_0057B080(-t, b)                         -- roll self-levelling about R2 (×Iz)
     return
else:  V+0x40 = asinf(M+0x14)
```

`q` is the AI flag: an opponent's air control starts at once and levels its roll five times as hard. Its sticks are the
driver's (FUN_00417300, 0x4177C0..0x417AAC): in the air on a navigator goal the stunt button is held, stick X follows the
steering and stick Y the nose. Ported 2026-12-22 (`air_control`, `ai_driver::sticks_and_stunts`).

The Yaw and Pitch gains are not clamped, and they ignore RollLimit. The roll derivative has no zero-guard. The
`1/DAT_00618E50` scaling applies only when `q` is false (and `thr` is 0 when `q` is true). `q` = obj4 +0x5E:
the owner constructor (0x2C2E38) clears it, the player-vehicle setup writes 0 (0x50BCF0) and the other vehicle
setup, which also creates its own arcade controller (0x416C4C), writes 1 (0x4164B0). So it marks a non-player
(AI) vehicle; for the player car q = 0.

## 3. vehCarSim (V) fields touched by this function

| Offset | Type | Access | Inferred meaning |
|---|---|---|---|
| +0x04 | ptr | R (via FUN_002D5338) | arcade tune (FUN_002D85A0 layout) |
| +0x08 | ptr | R | car simulation |
| +0x10 | s16 | R | Blocks air control when ≠ 0. Not written here; zeroed by FUN_002D5360. |
| +0x12 | s16 | R/W | Lean state: 0 off, −1/+1 leaning (side from the sign of in+0x24), −99/+99 "lost contact, end next frame". |
| +0x14 | u32 | R | Feature flags (§1). |
| +0x18 | ptr | R | Input struct: +0x18 steer, +0x20 stick Y, +0x24 stick X, +0x28 flags (bit 0 = held modifier, bit 0x80 = lean trigger). |
| +0x1C | f32 | R/W | Drift-thrust envelope (instant rise to max(in78,0), decays at DriftDecay/s). FUN_002D5360 sets it to 1.0 if DriftDecay == 0, else 0. |
| +0x20 | f32 | R | Yaw-rate offset added to the turn-assist target. Not written here; zeroed by the reset. |
| +0x24 | f32 | R/W | Turn-assist previous error; zeroed by Spin180 and Reverse180. |
| +0x28 | f32 | R/W | Lean ramped target roll angle. Set to asinf(R0.y) at the start check, 0 at lean end. |
| +0x2C | f32 | R/W | Lean previous roll error (0 = no derivative yet). |
| +0x34 | f32 | R/W | Wheelie previous error (asinf(R2.y) while inactive). |
| +0x38 | f32 | R/W | Burnout ramped yaw-rate target; = −angVel.y whenever burnout == 0 (with 0x20000 set). |
| +0x3C | f32 | R/W | Wobble phase timer (wraps at WobbleFrequency). |
| +0x40 | f32 | R/W | Air-control previous roll angle (asinf(M+0x14)). |
| +0x44 | f32 | R/W | Airtime: accumulates while n == 0, zeroed on landing. |
| +0x48 | s16 | R/W | Cooldown frames: 30 on landing (after airtime > 0) and on lean start, 10 on lean end; decremented in D only. |

Not touched by this function: +0x0C, +0x16, +0x30, +0x4A and up. The reset FUN_002D5360 also zeroes +0x30.

**Other structures written:**
- `car+0x5C..+0x64`: COM offset, via FUN_002DDB98. This is the lean COM shift; on exit x is set to 0.
- `W*.+0x168 = 0`: skid, on the burnout wheels.
- `wheel.+0x184` is scaled by `(1 − 0.5·max(in78, 0))`.
- `*(*(obj4+0x50)+0x54)+0x24 = LeanSteerLimit`.
- The body accumulators +0x90, +0x9C and +0xB4.

**Tune fields read** (all named via `tune_schema.json`): Turn +0xC, Drift +0x10, Spin180 +0x14, Reverse180 +0x18,
Yaw +0x1C, Pitch +0x20, RollTorque +0x24, Lean +0x28, Wheelie +0x2C, TurnFactor +0x30, TurnLimit +0x38, TurnDamp
+0x3C, TurnBias +0x40, LeanAngle +0x48, LeanRate +0x50, LeanLimit +0x54, LeanDamp +0x58, LeanImpulseUp +0x5C,
LeanImpulseDn +0x60, LeanSpeedMin +0x64, LeanSteerLimit +0x68, LeanCOG +0x6C, WheelieAngle +0x74, WheelieLimit +0x7C,
WheelieDamp +0x80, RollLimit +0x84, RollDamp +0x88, DriftThrust +0x8C, DriftDecay +0x90, WobbleFrequency +0x9C,
WobbleAmplitude +0xA0, BurnoutRate +0xA4, BurnoutLimit +0xA8, BurnoutTurn +0xAC, BurnoutTurnRev +0xB0, BurnoutLean
+0xB4, BurnoutGrip +0xB8.

**Tune fields not read here:** LeanFactor +0x44, LeanAngleMax +0x4C, NosieAngle +0x70, WheelieRate +0x78,
WheelieBoostAcc +0x94, WheelieBoostDuration +0x98, ReverseAcc +0xBC, ReverseLimit +0xC0. (+0x34 is not in the
schema and is not read.)

## 4. Open questions and unresolved points

1. **Driver input names** (resolved): car+0x6C steer, +0x70 throttle, +0x74 brake, +0x78 handbrake, from the core
   input step 0x25FA68 (vehicle-setup.md §2: +0x74 scales BrakeCoef, +0x78 HandbrakeCoef, +0x70 goes to engine
   +0x18). The port uses these names.
2. **in (V+0x18) fields** (resolved): V+0x18 is set from owner +0 (the player controller C) at 0x50C33C, right after
   the arcade controller is built. Its fields are the controller's (controls.md): +0x18 the final smoothed steer
   (also copied to car +0x6C), +0x20 / +0x24 the stick Y / X used for lean and air control, +0x28 the action flags.
3. **Wheel axis naming.** The user mapping (+0xA4/+0xC0 lateral, +0xA8/+0xD8 longitudinal) conflicts with the
   docs table. The wheelie code supports +0xC0 being across the axle. The wheel corner assignment (which side is
   left) is unknown.
4. **`car+0x44`** (resolved): InertiaBox inertia / Size-box inertia per axis (setup step 6). FUN_003A7828 is verified
   to be Rᵀ·diag(I⁻¹)·R with R the body's rotation rows (row vectors), i.e. the world inverse inertia.
5. **`g`** (resolved): `vcall(*(*(*(car+0x68))+4), +0x38) * -9.8` reads collider → inst → archetype, and vt+0x38
   (FUN_005E4E50) returns the archetype's gravity scale +0x3C, set from BoundGravity (vehicle-setup.md).
6. **`M = *(obj4+0x18)`** (resolved): the owner's phInst, whose matrix rows are at +0x10 / +0x1C / +0x28 with the
   position at +0x34 (FUN_004DB030 copies the collider's matrix there).
7. **The car vfunc +0x38** (resolved, §5): the wrapper's slot +0x38 (0x5BE2F0) returns the airtime car +0x154.
8. **`*(*(car+0x68)+0x10)+0x10 < 0`** in lean end B (resolved): the body's up y < 0, see end B.
9. **`car+0x148`** (resolved, §5): the drive-wheel ground speed. **`*(*(car+0xD0)+0x18)`** (resolved): car +0xD0 is
   the driven drivetrain and +0x18 its wheel array (vehicle-physics.md "Drivetrain"), so this is its first wheel.
10. **`cfg = car+0xB4`** (resolved): the car-sim tune (vehicle-physics.md table): +0x50 DrivetrainType, +0x28 Size.x
    (so the lean COM shift is LeanCOG · width / 2), +0x54 → WheelFront data, whose +0x24 is SteeringLimit and +0x64
    OptimumSlipPercent.
11. **`obj4`** (the owner): +0x5D, +0x5E (bytes) and +0x50→+0x54→+0x24 (LeanSteerLimit target).
    - Owner +0x50 is the car tune object: the owner constructor (0x2C2DC8) allocates 0xE0 bytes and builds it with
      FUN_002DFE50, which runs the base car-tune constructor FUN_002610A8 (the one that allocates the axle and
      wheel blocks) and then sets the wrapper fields (vtable 0x6278C8). Owner +0x54 is the arcade tune
      (FUN_002D7F98, 0xC4 bytes). So +0x50→+0x54→+0x24 is WheelFront.SteeringLimit of the car's tune.
    - The owner-level update at 0x2C4188 writes it too: for non-bikes (FUN_002C31D8 false) with the arcade's lean
      state V+0x12 ≠ 0, SteeringLimit = LeanSteerLimit each frame. No code restoring it was found.
12. **DAT_00618E50 / DAT_00618E54** (resolved): the frame timer. FUN_004333D0 initialises E50 = 1, E54 = E20 = 1/60,
    E28 = 60. Each frame App_UpdateWorld (0x1A3780) sets E50 = the global time scale DAT_00614434 clamped to
    [0, 1] and quantised to 1/65535, then FUN_00433440 measures the frame time E54 from the EE Count register
    (×3.390842e-9 s), rounds it up to 1/60, 1/30, 1/20 or 1/15 when the flag 0x618E4E is set, clamps it to
    [E38, E34], and sets dt E20 = E54 · E50 (or the fixed step E30 when set), clamped the same way, and E28 = 1/dt.
    So E50 is the time scale (1 in normal play, lower in slow motion) and the 0.1·E50 thresholds shrink with it.
13. **Stats calls** in the lean (FUN_0051A050 / FUN_00513718 / FUN_004BEFD0 with "gm2W"/"nm2W") are assumed to be
    non-physics.
14. **Null derefs**: F, G and parts of E/A2 dereference W3 without a check. Either all users of those features
    have 4 wheels, or the tune disables them. This is not verified.
15. **Halving inconsistency.** In D the two lean normals are summed but not halved, so the `< 0.9` test is on the
    sum of y components. In A1, Nsum is halved but not normalised. Both are exactly as the code does it, not
    decompiler artefacts (checked).
16. **Ghidra artefacts** (none changed the maths after checking):
    - The float clamp idioms `(int)x*(x<a) | (int)a*(x>=a)` are min.s/max.s.
    - The unread FUN_002DCE90 argument is `car` (delay-slot load).
    - The `FUN_003A6100` and `FUN_0041CC00` float arguments were verified from registers.
    - The FUN_0057B080 calls with a missing `b` were verified.

## 5. Inputs traced later

- **car +0x150 (burnout)** (corrected 2026-12-06): FUN_002DDBD8 ramps it on the start line (car +0x15C bit 0) and in
  free driving through the held burnout below; only the other modes (car vt+0x34 false without bit 0: finish, wreck,
  wipeout) zero it, along with +0x14E and +0x14F.
- **Burnout** (FUN_002DDBD8 0x2DE580..0x2DEEC8, run in every mode after the mode overrides; traced 2026-12-06). The
  state byte car +0x14E: −1 while the start line ramps (set there when < 1), 1 / 2 held (ramping / full), 3 after the
  release, 0 otherwise; +0x14F mirrors "a burnout happened" (1 with 1 / 2 / 3). Skipped while +0x14E < 0; the
  `BO` lock (car +0x14C bit 2) fails the hold. Each frame first: when the arcade controller is idle (none, or V +0x10 =
  V +0x12 = 0) and not (+0x150 > 0 with the handbrake on), the centre of mass z goes back to the tune's (+0x20) and
  every wheel's vt+0x0C (FUN_00267B90: the static loads from that COM) runs; trans +0x21 (auto-shift block) = 0.
  **Held** when the arcade controller is idle, the race clock (DAT_00619DB8 +0xC) > −3, throttle +0x70 > 0.1, handbrake
  +0x78 > 0, the speed +0xB0 below wrapper tune +0xA4 when the gear sign (FUN_0025FA00) is negative else +0xA0, a wheel
  on the ground (FUN_0025F918) and not (reverse on a two-wheeler): reverse or first gear (FUN_002674F0(trans, 0 / 2)),
  trans +0x21 = 1, the free drivetrain's wheels brake at FUN_0026AC98(2.0) (+0x140 = 2·preload·radius·StaticFric) and
  the driven drivetrain's at 0, +0x14E = +0x14F = 1, all-wheel-drive types 2 / 3 switch to 0 / 1 (FUN_0025EBF8 →
  FUN_0025EC18 rewires the drivetrains), the COM moves to (x, 0, tune +0xB8 · z of car +0xD8 for DrivetrainType 0 / 2,
  else car +0xDC) with the wheels' setup redone, and +0x150 += +0xAC·dt up to 1 (once at 1: +0x14E = 2 instead).
  **Released** with +0x150 > 0: +0x14E = 3 (the first time, for the player, the stats `gBRN` / `nBRN`); with no handbrake, free driving and a wheel down, the push −Σ(the driven wheels in contact's +0xD8
  longitudinal axes), normalised, × gear sign × +0xA8 × throttle × (1 − brake) × (1 − handbrake) as an acceleration
  (FUN_0057AFB0); +0x150 −= +0xB0·dt, then −= (1 − throttle)·+0xAC·dt, not below 0; at 0, +0x14E = +0x14F = 0 and
  the drivetrain type goes back to 2 / 3. The race's "go" (FUN_003EDF18 → FUN_002DD890(car, 0)) clears the mode
  word, selects first gear, zeroes trans +0x1C and sets +0x14E = 0 while keeping +0x150, so a start-line burnout
  launches the car the same way. The clutch helper at 0x2DE160 (`throttle == 0 or +0x14E ∈ {1, 2}` → FUN_00262AB8,
  the boost timer refilled to BoostDuration) also reads the state. The tail of FUN_002DDBD8: with tune +0xBC > 0 and
  the handbrake on, the COM y eases towards y + (+0xBC·y − y)·handbrake at 5·y per second (FUN_002DDB98 only).
  350Z: +0xA0 20, +0xA4 10, +0xA8 20, +0xAC 2.5, +0xB0 0.7, +0xB8 0.6, +0xBC 0.75. Ported (`Car::burnout_step`,
  `Car::go`, `CarSim::burnout_brakes`, `CarSim::set_com_and_loads`, `CarSim::set_drivetrain`, the boost refill in
  `CarSim::step_inputs`), without the stats; the `BO` lock is honoured (`Car::locks`).
- **Shift block and boost** (FUN_002DDBD8 0x2DE1DC..0x2DE284; the wrapper replaces the core input step 0x25FA68,
  whose rule — the boost cleared by brake, handbrake or no throttle — the port had used): with a shift request
  pending (trans +0x18) the boost ends (FUN_00262AE0: engine +0x1C = 0, engine +0x38 → +0x20 = 0) and upshifts are
  blocked (trans +0x20 = 1); in neutral, or reverse on a two-wheeler, they are blocked too; otherwise a block that
  ends refills the boost (FUN_00262AB8(0): engine +0x1C = BoostDuration) and clears it. The boost is also refilled
  while the throttle is 0 or the burnout state is 1 / 2. So every completed gear change and every lift gives
  BoostHP · timer / BoostDuration extra power for BoostDuration. Ported (`CarSim::step_inputs`; engine +0x38 → +0x20
  has no port counterpart).
- **Finish mode (car +0x15C bit 2)**, set by the racer finish FUN_003F4D10 → FUN_0051B918(player, 4) →
  FUN_002DD890(car, 4), which also stores +0x17C = −1 when the steering +0x6C is negative, else 1: FUN_002DDBD8 then
  sets brake +0x74 = 1, throttle +0x70 = 0, handbrake +0x78 = clamp(forward speed (−z row · velocity) / speed
  (+0xB0), 0, 1) and, for the player (+0x5E of FUN_002DCEA0's object = 0), steering +0x6C = +0x17C. Ported
  (`Car::finish_steer`).
- **Wreck / wipeout modes (car +0x15C values 2 / 8)**, set by the damage response FUN_002D49D8 (damage.md): mode 2
  forces brake 1, throttle 0, handbrake 0, steer = +0x17C; mode 8 throttle 0, brake 0.5, handbrake 0, steer eased at
  5/s (the game step DAT_00618E20 · 5) from the controller's steer towards the body's angular velocity +0x54 (world z)
  clamped to ±1 (FUN_002DDBD8, 0x2DDF74..0x2DE044); in either mode the drag scale car +8 → +4 = the car tune's +0xD0
  when that is below 1 (0x2DEED8; WD0 is 1 in every car). Ported (`Car::wreck` / `Car::wipeout`; damage.md
  "Wipeout").
- **Start-line mode (car +0x15C bit 0)**, set by the race's pre-race / countdown (FUN_0051A7A8 → FUN_002DD890(car,
  1)) and cleared at "go": after the controller has written +0x6C..+0x78, and unless car vt+0x34 is non-zero,
  FUN_002DDBD8 overrides them (decompile lines for 0x2DDD2C..0x2DDF74): without the +0x14C bit 2, when +0x70 > 0,
  +0x78 > 0 and the clock (DAT_00619DB8 +0xC) > −3 it selects first gear (FUN_002674A8) and sets +0x78 = 1;
  otherwise, when burnout +0x150 = 0, +0x78 = 0 or the clock ≤ −3, it selects neutral (FUN_00267488 → gear 1) and
  sets +0x74 = 1, else first gear, +0x70 = 0, +0x74 = 1. +0x6C = 0 unless car +0x18 == 2. Then the burnout ramp
  above (engine ω FUN_002628F8 > its tune +0x0C, clock > −1, +0x14E < 1: +0x14E = −1, +0x150 += tune +0xAC·dt ≤ 1).
  +0x6C..+0x78 are steer, throttle, brake and handbrake; the override flags car +0x16C (set by scripts, not the
  pad) force them first: 1 / 2 brake 0 / 1, 0x100 / 0x200 handbrake 0 / 1, 8 / 4 throttle 1 / 0, 0x10 / 0x20 steer
  −1 / 1, 0x40 negates steer. The rate is the car-sim tune's unregistered +0xAC (exported as `WAC`, 2.5 in every
  pack). Ported (`Car::start_line_inputs`); car +0x18 is the wheel count, so only two-wheelers keep their steering.
- **car +0x148** = −(driven drivetrain ω, car +0xD0 → +0x30) · (its first wheel's radius +0x10C): the drive-wheel
  ground speed, written at the top of FUN_002DDBD8.
- car +0x6C..+0x78 (steer, throttle, brake, handbrake) are written by the same function from the controller and
  mode flags (car +0x15C, +0x16C).
- **Air control (H) is active for the player car.** Its gate needs `vcall(car, +0x38)() > thr`. The core car sim
  (vtable 0x625338) has FUN_005E7DD0 (0.0) there, but the player car is a vehCarSim wrapper (vtable 0x6278F8), whose
  slot +0x38 is 0x5BE2F0: `return car+0x154`, the airtime kept by the wrapper's kinematics FUN_002DF0C8
  (vehicle-physics.md). So with the stunt button held, after 0.1 s in the air the stick yaws and pitches the car
  and the roll is levelled. (An earlier version of this note read the core vtable and called H inactive.)
- **Lean inputs** (controls.md §3): flag 0x1 = WEIGHT_XFER held; flag 0x80 = with it held, the shaped steer crosses
  ±0.75; in+0x24 = the steer axis with a 0.2 dead zone, ramped at SteerRate.
## 6. Bike arcade object (FUN_00308F60, update FUN_00309070)

Traced 2026-12-14 (decompile `bikearc`, checked against the disassembly 0x309070..0x30BE00). The player's and the
AI's arcade set-up (FUN_0050C280 / FUN_00416BB8) test the vehicle's catalog entry (FUN_004B2A90 → FUN_004B2188) and
build this 0x4C-byte object for a two-wheeler instead of the vehCarSim one: FUN_00308F60 (base FUN_0059CE80, vtable
0x628100), FUN_00308FC8 → FUN_0059CEE8 (V +4 the owner's arcade tune +0x54, V +8 the car, V +0xC = car +0x24 → +0, the
driven drivetrain, flags |= 0x70001), then flags |= 0x180000 (the AI also clears 0x10000) and V +0x18 = the
controller. Vtable: +0x08 FUN_00308F98 (destructor), +0x0C FUN_0059CEE8, +0x10 the reset FUN_00308FE8, +0x14 the
update FUN_00309070.

**Reset FUN_00308FE8:** +0x10, +0x12 (s16) and +0x24..+0x44 zero, +0x20 = −1, +0x1C = DriftThrust when DriftDecay = 0,
else 0.

**Fields:** +0x10 the stunt state (1 wheelie / 99 ending, −1 stoppie / −99 ending), +0x1C the drift envelope, +0x20 the
brake wobble phase (−1 idle), +0x24 the ramped lean target, +0x28 a yaw-rate offset (read only), +0x2C the turn's
previous error, +0x30 the lean's, +0x34 the filtered lateral acceleration, +0x38 the air roll's previous error, +0x3C
the stunt's boost time, +0x40 the ramped wheelie target, +0x44 the stunt's previous error, +0x48 the burnout spin's
ramped yaw rate.

Names as in §0; the wheel list car +0x1C holds [0] the front (car +0xD8) and [1] the rear (car +0xDC); wb = [1] +0xF8
− [0] +0xF8 (the mounts' z); in +0x18 steer, +0x20 stick Y, +0x24 stick X, +0x28 flags; ω = V +0xC → +0x30 (negative
rolling forward). Returns at once when car +0x15C has bit 3 or bit 1. In order:

1. **Turn** (Turn > 0 and n ≠ 0): the cars' F servo about the rear contact. nrm = the rear's +0xCC (world up when it
   is off the ground); f = fwd, or −fwd when fwd < 0 with ω ≤ 0; d = car +0x6C · (1 − WheelFront.OptimumSlipPercent)
   · SteeringLimit; target = −TurnBias · f · (d + |stick X| · 0.5 · d) / wb; e = TurnFactor · target + (1 −
   TurnFactor) · (ω_body · nrm) + V +0x28 − ω_body · nrm; de = (e − V +0x2C) · 60 (no first-frame test); k = Turn,
   e clamped and k = Turn / TurnLimit when TurnLimit > 0; m = k·e + 2·TurnDamp·√k·de, × |f| · 0.2 under 5 m/s;
   FUN_0059D0E8(nrm · m · [0] grip +0x124 · mass, rear centre − b.pos); V +0x2C = the clamped e.
2. **Flag 0x20000.** Unless (BurnoutTurn > 0, handbrake > 0, car +0x150 > 0, throttle > 0.1 and FUN_0025FA00 ≥ 1):
   the brake drift — Drift > 0, handbrake > 0, brake = 0, fwd > 10: sp = fwd² · 0.04 below 25 m/s, else fwd;
   FUN_0059D0E8(rear normal · −(sp · handbrake · in steer · n/N · Drift · mass), rear centre − b.pos). Otherwise with
   n = N the burnout spin on the front wheel: s = (engine ω / OptOmega)^0.5 · in steer; when sign(R0 · front normal)
   ≠ sign(in steer): target BurnoutLimit · s, V +0x48 zeroed on a sign change and ramped at BurnoutRate,
   FUN_0059D0E8(front normal · −((V +0x48 + ω_body · nrm) · BurnoutTurn · mass), front centre − b.pos); then always
   FUN_003A6100(1 − BurnoutGrip, v·dt, v, 0, 0) on the front's +0xA4 as a force along +0xC0 (× mass, FUN_0057A728),
   and on +0xA8 along −+0xD8 when |+0xA8| < 5. Then V +0x48 = −ω_body.y while car +0x150 = 0.
3. The front wheel's skid +0x168 = 0.
4. **Flag 0x10000** with brake or handbrake on and Spin180, Reverse180 or WobbleAmplitude > 0 (else +0x20 = −1):
   k = −Reverse180 when ω > 0, else Spin180; with brake > 0, handbrake > 0 and k ≠ 0, FUN_0059D0E8(front normal ·
   −(|v · R0| · brake · in steer · (n / N, an integer division at 0x309E48) · k · mass), front centre − b.pos). The
   wobble: +0x20 starts at 0 above 44.7 m/s and goes idle (−1) below 15.645; while ≥ 0 it advances by dt modulo
   WobbleFrequency, a = ±WobbleAmplitude by the half period, × brake (or × handbrake when the brake is 0), × (1 −
   |in steer|), × fwd · 0.1 below 10 m/s, and with the rear down and the stunt button up FUN_0059CF50(rear +0xC0 · a ·
   mass, rear centre).
5. **Flag 0x20000, DriftThrust > 0:** the envelope +0x1C rises at once to max(handbrake, 0) and falls at DriftDecay;
   while > 0, FUN_0057AFB0(R2 · −(env · DriftThrust · car +0x148 · n/N · k · throttle)) with k = sin(c · π/2) of
   c = |v̂ · R0|; every wheel's +0x184 × (1 − 0.5 · max(handbrake, 0)).
6. **Flag 0x80000, Lean > 0, n ≠ 0: the balance.** Both down: P = the contact midpoint, a = ([1] − [0] centre) / wb,
   N = the normals' mean; one down: that wheel's centre, +0xD8 and +0xCC (the rear's when it is down). With R1.y >
   −0.7: amax = LeanAngle, or LeanAngleMax with the stunt button, × 0.6 during a stunt; lat = a × N; s = speed
   +0xB0, or with handbrake, burnout and a forward gear amax = 0.5 and s = BurnoutLean · engine ω / OptOmega;
   turn = amax · atan2(s² · |in steer| · [0] +0x14C (its steer angle) · (1 − OptimumSlipPercent) / wb, 9.8 · gravity
   scale); V +0x34 = 0.9 · V +0x34 + 0.1 · (the force so far (FUN_0057BF70(0)) / mass · lat) (0.95 / 0.05 when
   DAT_0061C31C = 1, the garage's step mode); acc = atan2(V +0x34, 9.8 · gravity scale); LF = LeanFactor + (1 −
   LeanFactor) · car +0x150 while it is > 0; target = (1 − LF) · amax · acc + LF · turn; V +0x24 ramps toward it at
   LeanRate (× 1.15 with the stunt button and no stunt, × 1.4 when the target crosses zero); e = asin(R0.y) − V +0x24,
   de = (e − V +0x30) · 60; k = Lean, LeanLimit, LeanDamp as above; FUN_0059D0E8(a · −(k·e + 2·LeanDamp·√k·de) ·
   aero scale (car +8 → +4) · mass, P − b.pos). The asin of the mean lateral-axis y (0x30A7A4) is computed and
   dropped. This is what holds a bike upright: a roll spring about the contact line toward the lean the steering and
   the lateral acceleration ask for.
7. **Flag 0x100000, WheelieAngle > 0: the wheelie.** Start (V +0x10 = 0): stunt button, ω < 0, speed > 5, rear down,
   throttle > 0.1, brake 0, stick Y > 0.5: +0x10 = 1, +0x3C = WheelieBoostDuration, +0x44 = 0, +0x40 = asin(R2.y).
   State 1 ends (+0x3C = 0, +0x10 = 99) when (airtime < 0.25 without the stunt button), throttle 0, brake > 0.9, R1.y
   < −0.7, speed < 4.47 or stick Y < −0.5, or with the front down once +0x3C ≤ 0; state 99 returns to 0 with the front
   down or after 0.25 s in the air. While > 0: the statistics gmWL / nmWL (speed · dt, FUN_004BEFD0 mode 0, the
   player only); u = sin(π/2 · clamp((stick Y + 1) / 2 · throttle, 0, 1)) (0 without the stunt button), 2u − 1 (−1
   in state 99), × 0.15 when negative; target −u · WheelieAngle (−2.094 once asin(R2.y) < −1.30875), +0x40 ramped at
   WheelieRate; e = asin(R2.y) − +0x40, de = (e − +0x44) · 60 when +0x44 ≠ 0; Wheelie / WheelieLimit / WheelieDamp;
   FUN_0059D0E8(rear +0xC0 · (k·e + 2ζ√k·de) · mass, rear centre − b.pos). While +0x3C > 0: with the rear down below
   top gear FUN_0059CF50(rear +0xD8 · −WheelieBoostAcc · mass · (1 − speed · 2.237 / Trans.High), rear centre);
   +0x3C −= dt.
8. **Flag 0x100000, NosieAngle > 0: the stoppie.** Start: stunt button, front down, brake > 0, throttle < 0.1, stick Y
   < 0.1, |stick X| < 0.5: +0x10 = −1, +0x3C = WheelieBoostDuration, +0x44 = 0. State −1 ends (−99) on (airtime <
   0.25 without the button), R1.y < −0.7 or speed < 4.47, or with the rear down on stick Y > 0.9 or +0x3C ≤ 0; −99
   returns to 0 with the rear down or after 0.25 s in the air. While < 0: c = cos(π/2 · (1 − stick Y) / 2) (1 at or
   below 0, 0 at or above 1); target = brake · (1 − c) (× speed · 0.1 below 10 m/s) · NosieAngle, 2.094 once asin(R2.y)
   > 1.30875, not ramped; the same spring about the front's +0xC0 at the front centre; +0x3C −= dt.
9. **Air control** (car +0x14C bit 0 clear, flag 0x40000, the stunt button, airtime > 0, V +0x12 = V +0x10 = 0, one
   of Yaw / Pitch / RollTorque > 0): h = (R0.x, 0, R0.z) normalised; roll target = LeanAngle · atan2(f·|f| / wb, 9.8 ·
   gravity scale) with f = v · h; past 0.1 · DAT_00618E50 s of airtime FUN_0057B0E8(−Yaw · stick X), FUN_0057B018(Pitch ·
   stick Y) (each ÷ DAT_00618E50 for the player), e = asin(R0.y) − target, de = (e − +0x38) · 60, FUN_0057B080(−(k·e
   + 2·RollDamp·√k·de)) with RollTorque / RollLimit; before that +0x38 = e.
10. **Reverse:** gear 0, throttle > 0, handbrake 0, airtime < 0.25 and the rear (car +0xDC) down: c = clamp(−Trans.Reverse
   · 0.447 − fwd, ±ReverseLimit); the collider's vt+0x20 (FUN_004DC380: FUN_0057A778, a force at the point with its
   moment about b.pos, then the instance's vt+0x3C with F · dt) with rear +0xD8 · −c · ReverseAcc · mass at the rear
   centre (car +0x34 holds no trailer here; with one the force goes along M.z at the hitch midpoint).

So the bikes' Arcade fields the car object never reads are LeanFactor, LeanAngleMax, NosieAngle, WheelieRate,
WheelieBoostAcc, WheelieBoostDuration, ReverseAcc and ReverseLimit. Ported (`carsim::bike`, `Arcade::new_bike` /
`bike_update`; interims GU-141).

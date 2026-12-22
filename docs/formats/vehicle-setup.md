<!-- Traced from SLES_537.17 by reading the Ghidra output and EE disassembly; spot-checked (input stores, static flags). -->
# vehCarSim notes: FUN_0025EE00, FUN_002646B8, FUN_00265CE8 (and what the car step actually uses)

Sources: `ghidra/out/carsim_range.c`, `ghidra/out/carsim2.c`, `ghidra/out/rigid.c`, and EE disassembly
(`python scratch/eedis.py`) wherever Ghidra mangled float arguments or skipped a function. Every float-argument
call quoted below was checked against the disassembly. "Inferred" marks anything that is not read directly from code.

## 0. Corrections to the brief

1. **None of the three functions is the per-frame car step.**
   - FUN_0025EE00 is **setup**: car-sim vtable slot +0x64 (the pointer at 0x62539C). The wrapper's setup
     FUN_002DCEA8 (wrapper vtable slot +0x64, 0x62795C) calls it. It runs once after the tune is bound. It does not
     integrate anything.
   - FUN_002646B8 + FUN_002655B8 + FUN_00265CE8 are a **two-body ball joint with bend and twist limits**. It is the
     **trailer hitch** (inferred, see §5.1). FUN_002646B8 has two direct callers outside the car sim: 0x227504 and
     0x59AFA8. The second sits in a small method that first updates its +0x2C object (FUN_0059F9E0) and then its +0x30
     joint. Its neighbour at 0x59AF5C resets the joint (FUN_002644F8). The car code reads the same joint as
     owner(car+4)+0x30 and as rigid body +0x1B0 (§4.4).
2. **The per-frame order of the component updates is not in any of these functions.** Searches found no direct
   caller of the component update slots (engine 0x262AF0, drivetrain 0x261BA0, trans 0x267230, wheel 0x269E48,
   aero 0x26B480) in the decompiled files. They are only reachable through vtables, and the dispatcher was not
   found. §1 gives the vtable slot maps, which are the leads for finding it. This stays an open question (Q1).
3. **The driver-input application exists in the core, as vtable slot +0x14 at 0x25FA68.** Ghidra produced no
   function there. §2 documents it from the disassembly. It answers most of items 2 and 3. The arcade wrapper
   overrides slot +0x14 with FUN_002DDBD8, which re-implements the same steps with its own values (§2.6).
4. **Input mapping, from use:**
   - car+0x74 scales the **BrakeCoef** torque (wheel +0x144).
   - car+0x78 scales the **HandbrakeCoef** torque (wheel +0x148). Its sign picks front or rear wheels.
   - vehicle-physics.md has +0x74 as handbrake and +0x78 as brake. Going by the tune names, that is reversed.
   - car+0x70 is written to **engine +0x18**, not +0x20. FUN_00262AF0 reads +0x18 as the throttle and overwrites it
     with GearChangeThrottle during a shift. Reset FUN_00262740 sets +0x18 = 0 and +0x20 = 1.0. The torque curve
     FUN_00262910 multiplies by engine +0x20. The doc's labels for +0x18 and +0x20 look swapped.
5. **Wheel matrix:** wheel +0x10 / +0x1C / +0x28 are rows 0 / 1 / 2 of a 4x3 matrix (x, y = up, z), and +0x34 is
   its translation (§3). The doc's "(up, down, lateral)" labels are wrong.
6. **Feature flags in the static image:** DAT_00615BA0..BA4 are bytes 01 00 00 00 01, not all 1. The wrapper's
   wheel creation (carsim2.c:4710) sets **BA3 = 1** and **BA0 = 0**. It also calls FUN_0026ABD8(0.5, 1.0, 0, 0),
   so BAC = 0.5, BA8 = 1.0, BBC = 0 and BA4 = 0. FUN_0025E080 makes the same FUN_0026ABD8 call when its
   param_3 > 1. The static values (BA8 = 1.414, BA4 = 1) apply only before that.

## 1. Vtables (dispatch leads for the frame order)

**Core car sim** (vtable base 0x625338, set by FUN_0025D590 / FUN_0025D658). Slots:

| Slot | Function | Role |
|---|---|---|
| +0x08 | FUN_0025D658 | destructor |
| +0x0C | FUN_0025D978 | reset: copies tune CoM → car+0x5C..+0x64, ModelOffset → +0x50..+0x58, DrivetrainType → +0xB8; calls components' reset slot; restores body v/ω from car+0x98 / +0xA4 |
| +0x10 | FUN_00260E88 → FUN_00561070 | per-frame kinematics: car+0xB0 = \|body +0x40\| (speed); car+0x38..+0x40 = (car+0x38 + body+0xE4)·0.8 |
| +0x14 | **0x25FA68** (no Ghidra function) | **apply driver inputs** (§2) |
| +0x18 | FUN_00260EA8 | if any wheel is on its bump stop (FUN_0025F958 > 0), adds body +0xC0..+0xC8 to the instance matrix translation (owner→+0x18 +0x34) and to +0x34 of every wheel, axle (+0x2C list) and part (+0x34 list) |
| +0x1C | FUN_00260CB8 | copies wheel matrices into the model's bone array |
| +0x20 | FUN_0025FEB8 | ground probe |
| +0x3C..+0x60 | FUN_0025DCE8 body, DF30 aero, DF80 fluid(+0xC), DFF0 engine, E038 trans, E080 wheels, E4A0 drivetrains, E568 axles, E6A8 parts | construction |
| +0x64 | **FUN_0025EE00** | setup (§4) |

**Wrapper** (vtable base 0x6278F8, aligned by matching shared slots):
- +0x10 = 0x2DF0C8;
- +0x14 = **FUN_002DDBD8** (the arcade update, which includes its own input application);
- +0x18 = 0x260EA8;
- +0x1C = 0x260CB8;
- +0x20 = FUN_002DDBB8 → ground probe;
- +0x64 = FUN_002DCEA8 → FUN_0025EE00, then wrapper extras.

**Component vtables** (slot +0x08 is the destructor). Slot +0x0C is setup, +0x10 is reset and +0x14 is the
per-frame update, except for aero:

| Class | vtable | +0x0C | +0x10 | +0x14 |
|---|---|---|---|---|
| Engine | 0x6253D8 | 262688 setup | 262740 reset | **262AF0 update** |
| Drivetrain | 0x6253B8 | 261B30 | 261B38 | **261BA0 update** |
| Transmission | 0x625480 | 266CD8 ratios | 266CB0 reset | **267230 auto** |
| Wheel | 0x6254A0 | 267B90 setup | 267A80 reset | **269E48 tyre forces**; +0x18 = 2687B0 surface |
| Axle (car+0xF0/F4) | 0x6254F8 | 26BE60 | 26BE10 | 26C190 |
| Buoyancy base (corrected 2026-12-22; not a shock / arm / shaft part) | 0x625410 | 263570 | 263468 | 2635C8 |
| Aero (car+8) | 0x6254D8 | 5BBD30 | 26B450 (Drag/Down·0.001) | 26B418; **+0x18 = 26B480 update** |
| Hitch joint | 0x625450 | 2642C8 init | 5BBCE0 `return +0xB4 & 1` (broken) | 57CA18; +0x18 = 2666F8 |

**Wheel slots** (from FUN_0025E080 and the bound names):

| Wheel | Bound name | Tune |
|---|---|---|
| car+0xD8 | whl0 | WheelFront |
| car+0xE0 | whl1 | WheelFront |
| car+0xDC | whl2 | WheelBack |
| car+0xE4 | whl3 | WheelBack |
| car+0xE8 | whl4 | WheelBack |
| car+0xEC | whl5 | WheelBack |

Other car fields:
- Axles: car+0xF0 (axle0 = whl0 + whl1, AxleFront) and car+0xF4 (axle1 = whl2 + whl3, AxleBack).
- Parts: car+0xF8..+0x11C (shock0..3, arm0..3, shaft2/3).
- Drivetrains: car+0xD0 driven (tune +0x64) and car+0xD4 free (tune +0x68).
- Fluid: car+0xC (FUN_00263378 class, tune +0x78).
- Lists: +0x18/+0x1C wheels, +0x20/+0x24 drivetrains, +0x28/+0x2C axles, +0x30/+0x34 parts.
- Pairing (inferred): whl2/whl4 share their load in setup (§4.2), so they are tandem wheels on one side, and whl3/whl5
  on the other.

## 2. Driver-input application (core slot +0x14, 0x25FA68–0x25FEB4)

Inputs, as read: s = car+0x6C (steer), in70 = car+0x70, in74 = car+0x74, in78 = car+0x78. None of them is clamped
here.

### 2.1 Per-wheel steer, brake and handbrake: FUN_0026AC00(f12 = steer, f13 = b, f14 = h, a0 = wheel)
Verified from the disassembly at 0x26AC00:
```
a      = -steer * SteeringLimit(+0x24)
sgnx   = +1 if wheel+0xF0 > 0, -1 if < 0, else 0        // lateral mount x
wheel+0x140 (brake input) = b * wheel+0x144 + h * wheel+0x148
wheel+0x14C (steer angle) = a * (1 - sgnx * SteeringOffset(+0x3C) * a)
```
Here +0x144 = BrakeCoef·p·r·StaticFric and +0x148 = HandbrakeCoef·p·r·StaticFric (FUN_00267D60, carsim_range.c:6341).
So **+0x140 is a brake torque**, not a 0..1 input. The drivetrain's B = 50 + Σ coef·(+0x140) therefore multiplies a
torque by a Brake*Coef a second time. That is as coded.

SteeringOffset gives an Ackermann-like split: |angle| shrinks on one side and grows on the other. Which side is the
inner wheel is inferred from the sign conventions (Q4).

### 2.2 Calls made by the core
```
hneg = (in78 < 0) ? -in78 : 0           // front handbrake share
hpos = (in78 > 0) ?  in78 : 0           // rear handbrake share
whl0 (+0xD8): AC00( s, in74, hneg)       if present
whl1 (+0xE0): AC00( s, in74, hneg)       if present
if whl3 (+0xE4) present:
    whl2 (+0xDC): AC00(-s, in74, s > 0 ? hpos*(1 - s) : hpos)     // NB: gated on whl3, applied to whl2
    whl3 (+0xE4): AC00(-s, in74, s < 0 ? hpos*(1 + s) : hpos)
whl4 (+0xE8): AC00(-s, in74, s < 0 ? hpos*(1 + s) : hpos)   if present
whl5 (+0xEC): AC00(-s, in74, s < 0 ? hpos*(1 + s) : hpos)   if present
```
- Rear wheels get **−s**, so with a nonzero rear SteeringLimit they counter-steer.
- Handbrake by steering: the rear handbrake is reduced on whl2 for s > 0, and on whl3/4/5 for s < 0. whl4 is
  paired with whl2 in setup, yet here it uses whl3's rule. That is exactly as coded.
- **No speed-dependent steering reduction exists in the core.** The wrapper adds one (§2.6).

### 2.3 Transmission flag and the "hold" brake (car+0xCC)
```
if trans (car+0x14): trans+0x20 (u8) = 0
if in70 <= 0.01:
    if car+0xB0 (speed) < 6.705 (0x40D68F5C, about 15 mph):
        if car+0xCC == 0: car+0xCC = 0.25
        car+0xCC = car+0xCC + 0.05;  if car+0xCC > 1.0: car+0xCC = 1.0
    // else: car+0xCC unchanged
else (in70 > 0.01):  car+0xCC = 0
if car+0xCC > 0:
    for every wheel: FUN_0026AC98(car+0xCC, wheel)
    if trans: trans+0x20 = 1
```
FUN_0026AC98(k, wheel) **overwrites** wheel+0x140 = k·(+0x114 preload)·(+0x10C radius)·StaticFric(data +0x68).

So when off throttle below about 15 mph, a brake ramps from 0.30 (first frame) up to 1.0 of a "static-friction
torque", overriding the per-wheel brake and handbrake set in §2.2. It also sets trans+0x20, which the drivetrain and
engine treat as "drive disengaged". Calling this an automatic parking/holding brake is an inference.

### 2.4 Two-pedal launch (in70 > 0.95 and in74 > 0.95)
```
if in70 > 0.95 and in74 > 0.95 and trans and (gear(trans+0x14) == 2 or gear == 0):
    if drivetrain(car+0xD0)+0x14 (wheel count) == car+0x18 (all wheels driven):
        trans+0x20 = 1;  FUN_002674D8(trans, 1)       // shift request +0x18 = 1, timer +0x1C = 0
    else:
        free drivetrain (car+0xD4) wheels:   FUN_0026AC98(1.0, w)   // full brake
        driven drivetrain (car+0xD0) wheels: FUN_0026AC98(0.0, w)   // brake released
```
Calling this a burnout or brake-stand is an inference. On an all-wheel-drive car it instead fakes a shift: the engine
sees a shift request and runs its shift timer at GearChangeThrottle.

### 2.5 Engine
```
if engine (car+0x10):
    engine+0x18 = in70                                  // throttle
    if engine+0x1C (boost timer) > 0 and (in74 > 0 or in78 > 0 or in70 <= 0):
        FUN_00262AE0(engine)    // engine+0x1C = 0; (engine+0x38 trans)+0x20 = 0
```
Braking, handbraking or lifting off cancels boost. This runs last, so it also clears a trans+0x20 that §2.3 or §2.4
set in the same call.

### 2.6 Wrapper override (FUN_002DDBD8, carsim2.c:5757-5866), for comparison only (not re-verified in asm)
- The wrapper writes the car's own inputs: for example +0x74 = 0.5 or 1.0 and +0x78 = 0 in some modes
  (carsim2.c:5700-5728), and +0x70 = 1.0 when trans+0x20 is set.
- Steering: s' = car+0x6C · FUN_002DD710(|body velocity (body+0x40) · instance row 2 (+0x28)|), which is the
  speed-dependent steering reduction.
- With wheel count 2 and car+0x150 > 0: s' −= car+0x150·0.9·s'.
- It then calls AC00(s', +0x74, +0x78) for whl0 and whl1, and AC00(−s', +0x74, +0x78) for whl2..5. Per the
  decompile there is no sign split or steering modulation of the handbrake.
- Hold brake: the same ramp, but the conditions are throttle ≤ 0.05 and speed < 4.47 (10 mph).
- Launch: at 6037/6048 it uses FUN_0026AC98(2.0 / 0.0).
- vehicle-arcade.md covers the rest.

## 2.7 Wheel creation for the player car (wrapper FUN_002DC5B8, wrapper vtable +0x60)

```
M = *(owner(car+4)+0x4C) + 8        // the vehicle model
n = M+0x3814                        // wheel count (2 = bike: FUN_002C31D8 "Q")
whl0 (car+0xD8) <- M+0x3824, data = tune+0x54 (WheelFront)
whl1 (car+0xE0) <- M+0x3844 (if set), WheelFront
whl2 (car+0xDC) <- M+0x3828, data = tune+0x58 (WheelBack)
whl3 (car+0xE4) <- M+0x3848 (if set), WheelBack
for each: wheel = FUN_002678A8(alloc 0x1C0, n == 2 ? 2 : 0); FUN_00268038(wheel, car);
          wheel+0xF0..+0xF8 (static mount) = record+0x10..+0x18; wheel+0x10C = record+0x14 (y)
then DAT_00615BA3 = 1, DAT_00615BA0 = 0, FUN_0026ABD8(0.5, 1.0, 0, 0)
```
The records are skeleton bone records: +0x08 is a bone index into the model's bone array (M+0xDC, used at
0x2C68C0 / 0x2F7010) and +0x10 the bone position, with the name pointer at +0x1C. That is the layout of the
"axle0".."axle3" records the tyre export reads (CarDefinition.FindWheelPositions: position 12 bytes before the
name pointer), so the mounts are those bone positions. Which bone each slot holds follows the game's naming: FUN_0021F988 (a vehicle-model
builder) loops i = 0..4, looks up `whl_l%d` and `whl_r%d` (format strings at 0x6401F8 / 0x640200) and appends a
0x1C-byte record {+0 index, +8 bone, +0x10 position} to a left array (+0x338) and a right array (+0x34C). The car
skeletons hold whl_l0 / whl_r0 (front) and whl_l1 / whl_r1 (rear), with whl_0 (x −0.766, z −1.315 on the 350Z) on
the left of a car facing −Z. So M+0x3824.. is the left array and M+0x3844.. the right one: whl0 left front, whl1
right front, whl2 left rear, whl3 right rear. The stores to M+0x3824 themselves were not found by an immediate-offset
scan. The radius written here is replaced by the wheel reset
FUN_00267A80 (+0x10C = WheelFront/Back +0x04, +0x110 = +0x08, +0x118 = SuspensionOffset) when the car resets.

## 2.7.1 Carcfg wheel settings (FUN_002E01F8, FUN_002E3C08)

Every owner update (FUN_002C35F8, 0x2C4258) FUN_002E01F8(car tune = car +0xB4, carcfg, model) writes the car's own
front / rear wheel tunes (+0x54 / +0x58) from the customisation, axle 0 = front:
- +0x04 radius = ½ · FUN_004AF860: the tyre diameter DAT_00669A10[RimSize − 12] / DAT_00669840[TireProfile]
  (rim table: `rim_12`..`rim_28` → 0.381 .. 0.7874 m, i.e. (RimSize + 3) · 0.0254; TireProfile −1 picks the profile
  whose ratio is nearest rim / model diameter, FUN_004AF900, the first local minimum over 0..7);
- +0x08 (wheel +0x110) = DAT_00619A18[TireWidth] (0.195 .. 0.355);
- +0x48 SuspensionOffset (wheel +0x118) = DAT_00669B48[RideHeight] (`rh_0`, `rh_100`..`rh_800` = 0, −0.025 ..
  −0.15; `rh+600`..`rh+100` = 0.125 .. 0.025).

The model's wheel diameter FUN_002CA730(model, axle) = 2 · the wheel bone record's +0x14 (the bone's height; model
+0x1804 → +0x14 → +0x3824 front-left / +0x3828 rear-left), −0.3 without one.

When the carcfg changes (the wrapper's config +4 bit 0x80, cleared there), the re-apply FUN_002E2290 (tune blend),
FUN_002E01F8, FUN_002C31F0 (axle / drivetrain factors from the tyre widths and TireOffset, model +0x12CC..+0x12E0)
and then FUN_002E3C08: the hydraulics' usable flag (car +0x18C +0x0C = carcfg +0x60 `HydraulicsState1`) and the air
suspension's (+0x188 +0x0C = +0x5F `HydraulicsState0`, which also scales the front wheel tune +0x24 by 0.66); each
wheel's offset (FUN_002683D0: travel +0x150 += new − old, +0x118 = new), +0x10C = tune +0x04, +0x110 = +0x08; then
with m = the mean model diameter, c = (model +0x12D8 + +0x12D0) / 2 (the carcfg tyre diameters) and o = the mean of
the front-left and rear-left offsets: d = (c − m) / 2 + o, ×0.25 when negative, CenterOfMass.y −= d (at least 0.01),
car vt+0x64 (the COM / loads re-setup), and for cars FUN_002DFCD8(max(0, m/2 − c/2 − o)) lowers the bound hull's four
bottom vertices (car +0x190..+0x19C indices, +0x1A0..+0x1A8 limits, tune WD8 / WDC).

The hull's bottom (FUN_002DFB60 at the player / AI setup 0x50BF0C / 0x416668, cars only): from the bound's
vertices (bound +0x68, count +0x4C) the lowest y → car +0x1A0, the indices of the vertices within 0.05 of it → car
+0x190..+0x19C (4 on every car hull, 2 on the bikes'), the lowest y of the rest − 0.05 → +0x1A4 and the widest |x| of
the rest → +0x1A8. FUN_002DFCD8(p) moves each of those vertices to y' = min(+0x1A0 + WD8 + p, +0x1A4) and
x' = ±(+0x1A8 − tan(WDC) · (+0x1A4 − y')) by its side (FUN_0041C9E8 is tan), then refreshes the bound
(FUN_0047A4C8, vt+0xB8). Every pack has WD8 0.05 and WDC 0, so the hull's bottom sits 0.05 + p higher and as wide as
the body above it. FUN_002C31F0 only scales visual pieces: the shock / arm / shaft parts (car +0x30 / +0x34, built by
FUN_0025E6A8 from `shock0..3` / `arm0..3` / `shaft2..3` bones, which no vp pack has; FUN_002635C8, called at 0x30C714,
is not their update but the buoyancy's, GU-198) and the axles' +0x4C..+0x54, which FUN_0026C190 uses only for its visual axle
matrix (+0x10 / +0x28); the anti-roll torque reads the wheel tunes. So it has no effect on the port's simulation.

Ported for the player (`carsim::carcfg::WheelSettings`, applied by `CarSim::new` with the port's wheel mounts as the
bones): radius, width, offset, the COM drop and the hull bottom (`carcfg::adjust_hull`); likewise for the `.rac`
opponents with their carcfg: the stock `<vp>.carcfg` in most race types (customisation.md "Opponent configs"), else the
default one (0x3D701C: a new FUN_004ADBC0 carcfg, FUN_004AD620's wheel block: RimSize 16 / 16,
TireProfile 0xFF / 0xFF, TireWidth and RideHeight 0; FUN_004ADA88 clears the upgrade states; FUN_004AF7B0 sets only
the TypeName `%s` from the vehicle list; `WheelSettings::opponent_default`).

### Hydraulics (car +0x18C)

Built by FUN_002DCE28 for the player (0x50BF04) and for an AI car (0x416660, the AI car set-up FUN_00416558): a 0x60-byte object (FUN_002D8BA8, vtable 0x627870), +4 = the
car-sim tune +0x8C (11 floats, defaults FUN_002D9D58: +0x00 0.5, +0x04..+0x10 0, +0x14 2, +0x18 2, +0x1C 0.1,
+0x20 1, +0x24 0.5, +0x28 0.5; blended by FUN_002D9DB0), +8 = the owner. +0x0C usable, +0x10 on (the HYDRAULICS
toggle 0x8000, FUN_0050CDB0 / FUN_0050E3F8: FUN_002D9C88 on / FUN_002D9C50 off, both set the re-apply bit 0x80),
+0x14 a demo mode 1..5 (FUN_002D8C60, which also marks every wheel moving; set by the garage / movie code
0x331098.. and the AI driver's FUN_00417218 0x417260..), +0x18..+0x24 the four
wheel buttons (1 pressed, 2 released, else 0; WHEEL_FRONT_LEFT..BACK_RIGHT), +0x28..+0x34 per-wheel direction (1 up,
−1 down, 0), +0x38..+0x44 per-wheel offsets, +0x48.. timers, +0x58..+0x5B per-wheel moving flags, +0x5C.. latches.
Per step (car update 0x2DF914 → FUN_002D9800): the mode's pattern (FUN_002D8C80 / 8CA0 / 8DF0 / 8F58 / 91C8), the
buttons (FUN_002D9650), then each wheel's offset moves (FUN_002D9428, dt DAT_00618E20) toward the front / rear up
limit tune +0x04 / +0x0C, the down limit −tune +0x08 / −0x10, or the wheel tune's SuspensionOffset, at tune +0x14
(rise) / +0x18 (drop) per second. FUN_002D9650 and FUN_002D9B78 also run for a demo mode with nothing moving. While on, the re-apply uses FUN_002D9A00 instead (wheel tunes: TravelExtent =
0.8 · tune +0x1C, SuspensionExtent = +0x1C, DampCoef = 0.1 · +0x20, DampFactor = +0x20; CenterOfMass.y ×= +0x28,
.z = +0x24) and the owner update ends with FUN_002D9B78 writing the offsets into the wheels.

FUN_002D9650 per wheel (only while on or a wheel is moving): direction 0 and settled → −1 (moving); −1, settled and
the button pressed (1) → 1, latched, moving, timer = tune +0x00; 1 and settled → −1 (moving) unless latched, a
latched wheel goes down on the next press, and a release (2) within the timer clears the latch (a tap hops, a
hold stays up). Then every timer −= dt. FUN_002D9428: direction 1 rises to the up limit, −1 drops to the down
limit, 0 eases to the base (rise speed below it, drop speed above), returning whether it moved. Turning on clears the
state, takes the offsets from the wheels and sends every wheel up (FUN_002D95D8); turning off sends them back to the
base (FUN_002D9618). The WHEEL_* buttons are unbound in every shipped control map, but turning the hydraulics on
switches the player's live map to a built-in one (FUN_0050CDB0 → FUN_0050CD28 → FUN_004BA430, controls.md "The
hydraulics map") that binds them to L1 / R1 / L2 / R2; turning them off copies the profile's map back (FUN_0050AEC0).
Without a press a toggle raises the car to the up limits and settles it at the down limits.

Demo modes (FUN_002D9800's switch, before the buttons; "bounce" = direction 0 → −1, −1 at the down limit with the
named contacts (+0x171) → 1, 1 at the up limit → −1; slots 0 / 1 use the front limits, 2 / 3 the rear): 1
FUN_002D8C80 front left and rear right up, the others down; 2 FUN_002D8CA0 the fronts bounce on the front-left
contact, the rears held up; 3 FUN_002D8DF0 every wheel bounces once all are on the ground (FUN_0025F918 = +0x18);
4 FUN_002D8F58 the front pair on both front contacts, the rear pair on both rear ones; 5 FUN_002D91C8 the left pair
(front left, rear left) on both left contacts, the right pair on both right ones. The AI driver update FUN_00417300
starts with FUN_00417218: for usable hydraulics, a wiggle (driver +0x11D) of −1 sets mode 0 and FUN_002D9C50;
otherwise FUN_002D9C88 when nothing is moving (the flag +0x10 untouched, so the re-apply keeps the normal suspension)
and mode 2 for a wiggle of 0 / 1, else 1. So an AI lowrider bounces its front (or rocks diagonally) while it waits
on the start line, and the wheels sit at their base the rest of the race.

### Air suspension (car +0x188)

Built by FUN_002DCDC0 for the player (0x50BEF8..) and an AI car (0x416654): a 0x34-byte object (FUN_002CECD8, vtable 0x627760), +4 = the
car-sim tune +0x88 (6 floats, blended FUN_002CF488; every pack: +0x00..+0x0C limits 0, +0x10 / +0x14 speeds 0.1),
+8 the owner; +0x0C usable (FUN_002E3C08: carcfg +0x5F `HydraulicsState0`, which also scales the front wheel
tune's SteeringLimit +0x24 by 0.66), +0x0D on, +0x0E the pattern (DAT_006E08F6), +0x10..+0x1C per-wheel direction
(−1 raise, 1 lower, 0 back to the base), +0x20..+0x2C offsets, +0x30..+0x33 moving flags. Only `vp_d_yukon_05_3`
sets `HydraulicsState0`.

In the car update (FUN_002DF0C8 0x2DF7B4.., when usable and the game state ≠ 5): with car +0x158 (the time at
≤ 10 m/s with steer, throttle, brake and handbrake +0x6C..+0x78 all 0) above 1 s, the speed +0xB0 below 2.235 and
the hydraulics idle (off, nothing moving): FUN_002CF420 → FUN_002CF360 (car +0x14C bit 5 clear, which nothing sets;
usable; off; settled; car vt+0x34 free driving) → FUN_002CF2B0 (on, every wheel raising and moving, the pattern, the
offsets from the wheels); otherwise, when +0x158 is 0 or the hydraulics are busy, FUN_002CF280 (off, every wheel
back to the base, moving). Then FUN_002CEF38: while on or moving the pattern (0: once nothing moves every wheel
lowers; 1..4 pair sequences), and per wheel FUN_002CED80(front +0x00 / rear +0x08 up, −(+0x04 / +0x0C) down, the
wheel tune's SuspensionOffset): 0 eases to the base (+0x14 below, +0x10 above), −1 raises to up at +0x14, 1 lowers
to down at +0x10. The owner update writes the offsets into the wheels (FUN_002CF200) whenever it is usable and the
hydraulics are not active. So a parked car with the shipped tune levels its ride height to 0 at 0.1 m/s and
returns when driven off; its sounds are audio.md "Suspension" (AirRise / AirDrop).

DAT_006E08F6 (the pattern) is the options struct 0x6E0398 +0x55E (saved with the options): the options reset
FUN_004BC790 sets 0 (0x4BD040), and its only setter FUN_004BBD10 is called by the garage's airbag menu FUN_00330E90
(the chosen entry of catalog list 0x24 − 1, then FUN_002CF420 to show it) and the part setter jump table FUN_004AE470;
the part getter FUN_004AF280 names it from list +0x110 [it + 1] (`ab_none`, `ab_same`, `ab_f2b`, `ab_b2f`,
`ab_l2r`, `ab_r2l`, 0x6698C8). FUN_002CEF38's patterns: 0 (`ab_same`) lowers every wheel; 1..4 lower a first pair
when neither of its wheels is lowering, else a second (f2b front then rear, b2f rear then front, l2r left (+0x10,
+0x18) then right, r2l right then left); 255 (`ab_none`) leaves the wheels raised. Ported: `carsim::airride` (all
patterns), `Car::hydraulics_step`; the garage's Airbags menu sets and shows the pattern (customisation.md
"Suspension previews"), which is kept with the profile's options.

Ported (`carsim::hydraulics`, `Car::hydraulics_controls` / `hydraulics_step`, `CarSim::hydraulics_reapply`; tune
exported as `Hydraulics` `H00`..`H28`), with their sounds (audio.md "Suspension"), the demo modes
(`Hydraulics::set_mode` / `ai_wiggle`, `Car::ai_hydraulics`) and the hydraulics map (`controlmap::
hydraulics_bindings`, `Input::set_hydraulics_map`). The garage's demo (FUN_002D8C60 at 0x331098..) is ported too
(customisation.md "Suspension previews").

## 2.8 Bike wheels: extra probes (FUN_002678A8 mode, FUN_00268A68)

FUN_002678A8(wheel, n) stores n at wheel +0x194 (2 for a two-wheeler, else 0), allocates (2n + 1) probe records of
0x18 bytes at +0x44 (the first is the ordinary probe written by FUN_00268D60) and n 16-byte records at +0x40.
FUN_00268A68 lays out the extra probes in the wheel frame (x = 0, i.e. in the wheel plane), for i = 0..n−1 with
r = radius +0x10C, top / bottom = FUN_00268248 / FUN_00268260 and k = 0.5 (n = 1), 0.75 (n = 2), else 1:
```
z  = r · (k − i/n)                     // along the wheel: 0.75r and 0.25r for a bike
h  = r − sqrt(max(r² − z², 0))         // the round tyre profile's lift at z
t  = top, or (r − h) + r·DAT_00615BBC when that is smaller (DAT_00615BBC > 0.0001)
probe 2i+1: (0, t,  z) → (0, h − bottom,  z)
probe 2i+2: (0, t, −z) → (0, h − bottom, −z)
rec[i] = (1 − h/|−bottom − t|, h/|−bottom − t|, same pair copied to +8)
```
So a bike wheel samples its contact fore and aft along a circular profile (riding up steps), not sideways. The
ground probe FUN_0025FEB8 casts these extra probes (vehicle-physics.md "Ground probe"): their hits' t is remapped by
the +0x40 pairs, and the nearest hit whose normal differs from the main hit's becomes the wheel's second contact
(+0x74).

What matters for the ride (FUN_0025FEB8 0x260560..0x26060C): each extra hit's t becomes t·scale + offset with the
pair of its probe's record (+0x40, 8 bytes per probe), and the hit **replaces the main contact** (+0x48) when the
main probe found nothing or the remapped t is smaller. So a bike wheel's contact is the nearest of its five probes,
measured as if from the wheel's lowest point. The second contact is inert: FUN_00269148 uses it only when the main
contact's normal · body up is below DAT_00615BC0, which is 0.0 with no writer, while a negative value already
drops the contact. Cars have no extra probes (car +0xC4 counts are 0), so the port's single-contact path is exact
for them. Other +0x194 readers: the reset 0x267940 / 0x267964. (The
+0x194 read at 0x2663F0 is in the hitch joint FUN_00265CE8, §5, a different object.)

## 3. Wheel placement: FUN_00268D60(wheel) (callers 0x2C33D4, 0x59C074)

```
base = (wheel+8 != 0) ? (wheel+8 → +4 → +0x18) + 0x10 : body(wheel+0xC) + 0x60      // 4x3: 3 rows + translation
if SteeringLimit(data+0x24) == 0:
    M = identity;  T = wheel+0xF0..+0xF8
else:
    if wheel+0x100 < 1.0:  M = FUN_0023F578(angle = wheel+0x14C, axis = wheel+0xFC..+0x104)
    else:                  M = FUN_0023F7B8(angle = wheel+0x14C)          // rotation about y
    T = wheel+0xF0..+0xF8
    T.x -= wheel+0x108
    T   += wheel+0x108 * M.row0            // pivot at x - 0x108 (kingpin/hub offset: inferred)
T.y -= wheel+0x118                         // the suspension offset: ride height (carcfg) and hydraulics (§2.7.1); `Wheel::hub`
wheel+0x10 (4x3: rows +0x10,+0x1C,+0x28, T at +0x34) = FUN_0023E2B8([M|T], base)   // VU0 4x3 multiply; inferred local·base
top    = FUN_00268248(w) = SuspensionLimit(+0x4C) + DAT_00615BAC
bottom = FUN_00268260(w) = TravelExtent(+0x44) + DAT_00615BA8 * radius(+0x10C)
O = wheel+0x34 (+ wheel+0x108 * row0 if (u8)wheel+0x170)
probe(wheel+0x44 ptr)[0..2] = O + top    * row1      // written as row0*0 + top*row1 + row2*0 + O
probe[3..5]                 = O - bottom * row1
```
Helpers, verified in the disassembly:
- **FUN_0023F7B8(a, M):** c = FUN_0041C790(a) (cosf: the pair with sinf 0041C8B0), s = sinf(a).
  M rows = (c, 0, −s), (0, 1, 0), (s, 0, c).
- **FUN_0023F578(a, M, axis):**
  - a == 0 → identity.
  - An axis lying on a coordinate axis goes to the per-axis routines 0x23F838 / 0x23F7B8 / 0x23F738, with the angle
    negated for a negative axis.
  - Otherwise the axis is normalised (rsqrt) and passed to 0x23F8B8, the general axis-angle (Rodrigues) matrix: rows (t·x² + c, t·xy + s·z, t·xz − s·y),
  (t·xy − s·z, t·y² + c, t·yz + s·x), (t·xz + s·y, t·yz − s·x, t·z² + c), with c = cos a, s = sin a, t = 1 − c.
- **wheel+0xFC** is therefore the steering axis, and **+0x100** is its y component.
- The constructor (0x2679D4..0x2679E0) sets +0xFC = (0, 1, 0) and +0x108 = 0, and nothing else writes +0xFC.., so
  the steering is always FUN_0023F7B8 about y. The setup FUN_00267B90 (0x267BA0..0x267C08) sets the pivot
  +0x108 = sign(+0xF0 x)·0.5·(+0x110) when +0x110 (the lateral threshold: the tune's HalfWidth, or the tyre width
  with a carcfg) is below |x|, else 0; the constructor's +0x170 is 0, so the probe origin is +0x34 itself.
  Ported 2026-12-14 (`Wheel::setup_pivot` / `placement` / `steered_hub`, used for the probes and the force point;
  R-19).

Answer to item 4:
- +0x10/+0x1C/+0x28 are the steered wheel axes expressed in the base frame: x (axle), y (up), z.
- +0x34 is the hub position.
- +0xF0/+0xF4/+0xF8 are the static mount position in body space (x lateral, z longitudinal).
- **+0xE4** (wheel centre) is not written by any of the functions here. Per the doc it comes from FUN_00269148.
- The axes and translation at +0x10 are written only by this function. Its callers are not in the car-sim range, so
  when this runs within the frame is unknown (Q1).

## 4. FUN_0025EE00 (car-sim setup, vtable +0x64)

Order of operations (verified against the disassembly 0x25EE00–0x25F5FC):

1. **Wheelbase centre** (only when (u8)DAT_00615BA3 is nonzero and whl2 exists):
   `zf = whl0 ? whl0+0xF8 : (owner(car+4)+0x30)+0x8C;  car+0x58 = (zf + whl2+0xF8)·0.5`.
   This overwrites ModelOffset.z (car+0x58, copied from tune +0x14 by the reset) with the midpoint between the front
   and rear axles. With no whl0 (a trailer), the hitch joint's +0x8C is used as the front axle position (inferred).
   With DAT_00615BA3 clear and no whl2, it skips straight to step 2.
2. aero(car+8) slot +0x10 → FUN_0026B450 (Drag·0.001, Down·0.001).
3. fluid(car+0xC) slot +0x0C.
4. drivetrain car+0xD0 slot +0x0C, then car+0xD4 slot +0x0C (each if present).
5. `FUN_00579280(f12 = Mass(+0x24), f13..f15 = InertiaBox(+0x34..+0x3C), body)`. This sets the body's mass and
   inertia through the body vtable +0x1C, from FUN_003A7B90's box inertia (verified: m·(y² + z²)/12,
   m·(x² + z²)/12, m·(x² + y²)/12).
6. `FUN_003A7B90(Mass, Size(+0x28..+0x30), &box)`, then car+0x44..+0x4C = body+0x08..+0x10 (inertia diagonal)
   divided per axis by box. That is the ratio of the InertiaBox inertia to a Size-box inertia (both through
   FUN_003A7B90, verified).
7. bound = owner→+0x18→+4→+0xC (FUN_0025D950):
   - FUN_003A3240(BoundFriction +0x40, bound.vt+0x30(bound, bound.vt+0x2C() − 1));
   - FUN_003A3248(BoundElasticity +0x44, same element);
   - bound.vt+0x28(bound, car+0x50 ModelOffset).
   Reading these as the last material's friction and elasticity, and the bound offset, is inferred.
   The bound itself is the car's **type-3 polygon bound** in its main pack (vp_x.pck: tag 0x7AE4B0; word1 = 0x01010203;
   like every tag it is shifted by the packer build: −0x488 base set, +0x1308 vp_d_x packs (0x7AF7B8), +0x200
   SL500 / SL55 AMG), with the city bounds' layout (+0x08 AABB, +0x4C vertex count, +0x50 polygon
   count, +0x68 vertices, +0x6C 32-byte polygons, +0x70 materials; city.md "Collision"). The 350Z's: 14 vertices,
   14 faces, a convex hull from y 0.328 (axle height) to 1.304 (= Size.y) in model space. Each pack holds two
   identical copies. Read by VehicleBound.cs; exported as "Bound" in vehicles/<vp>.physics.json.
8. Physics instance inst = owner→+0x18→+4:
   - **inst.vt+0x44(f12 = BoundGravity(+0x48), inst)**: the gravity scale goes to the instance (inferred meaning);
   - inst.vt+0x3C(f12 = body mass, inst);
   - inst.vt+0x40(inst, body+0x08 inertia).
   **AirGravity (+0x4C) is not read here or anywhere in the decompiled files** (Q5).
9. engine(car+0x10) slot +0x0C (FUN_00262688 setup), then trans(car+0x14) slot +0x0C (FUN_00266CD8 ratios; uses
   the first wheel's radius).
10. If the drivetrain count car+0x20 > 0: **FUN_0025EC18** (§4.1).
11. axle0 (car+0xF0), then axle1 (+0xF4), slot +0x0C.
12. Wheel setup slot +0x0C (FUN_00267B90) in the order whl0 (D8), whl2 (DC), whl1 (E0), whl3 (E4), whl4 (E8), whl5 (EC).
    - After whl4: `p = (whl4+0x114 + whl2+0x114)·0.25`; FUN_00267D60(p, whl4); FUN_00267D60(p, whl2).
    - After whl5: `p = (whl5+0x114 + whl3+0x114)·0.25`; FUN_00267D60(p, whl5); FUN_00267D60(p, whl3).
    - Each tandem pair thus gets a quarter of their summed preloads, and their spring, damper and brake constants
      are recomputed from it.
13. **Bounds of the wheel travel** (body space). A 12-iteration empty loop at 0x25F268 has no effect. Then for each
    wheel i, with U = DAT_006BBC40..48 (BSS, written at runtime; inferred (0,1,0)):
    ```
    top_i = w+0xF0 + (FUN_00268248(w) - w+0x118)·U ;  each of x,y,z += w+0x108   // scalar added to all 3
    bot_i = w+0xF0 + (-FUN_00268260(w) - w+0x118)·U ;  each of x,y,z += w+0x108
    rmax  = max over wheels of w+0x10C (radius), starting from 0
    ```
    - `FUN_00238A30(n = 2·wheels, pts, stride 12, &A(sp+16), &B(sp+176), car+0x120, car+0x12C)`.
    - car+0x130..+0x138 = max(car+0x120 − A, B − car+0x120), per axis.
    - car+0x12C += rmax, and car+0x130/+0x134/+0x138 += rmax.
    - Inferred: FUN_00238A30 returns min A, max B, centre +0x120 and radius +0x12C, so +0x130 holds half-extents.
      Unverified.
14. If owner(car+4)+0x30 ≠ 0: **FUN_0025F600** (§4.4).

There is no gravity application, sub-stepping or per-frame state flag in this function.

### 4.1 FUN_0025EC18: drivetrain wired to engine, gearbox and wheels (verified in the disassembly)
```
D = car+0xD0 (driven), F = car+0xD4 (free)
D+0x0C = engine(car+0x10);  D+0x10 = trans(car+0x14)
if engine: FUN_00262848(engine, D)      // engine+0x34 = D, engine+0x38 = D+0x10
if trans:  FUN_00266CA0(trans, D)
D+0x14 = 0; F+0x14 = 0                  // wheel counts
if car+0x18 == 0: return
switch DrivetrainType (car+0xB8):
  0: F ← whl0, whl1;  D ← whl2, whl3, whl4, whl5          (rear drive)
  1: F ← whl2, whl3;  D ← whl0, whl1, whl4, whl5          (front drive; whl4/5 driven as coded)
  2, 3: D ← whl0, whl1, whl2, whl3, whl4, whl5            (all-wheel drive)
  other (<0 or ≥4): no wheels attached
```
FUN_00261B68(drivetrain, wheel) appends the wheel, up to 6. Missing wheels are skipped.

### 4.2 Preload sharing helper
FUN_00267D60(p, wheel) recomputes the spring, damper, tyre and brake constants from preload p. vehicle-physics.md
gives the formulas.

### 4.3 Wheel counters
- FUN_0025F918: number of wheels with (u8)+0x171 ≠ 0 (tyre contact).
- FUN_0025F958: number with (u8)+0x172 ≠ 0 (bump stop).

### 4.4 FUN_0025F600(car): trailer weight on the tractor's wheels (verified in the disassembly)
```
if car+0xD8 (whl0) != 0: return                 // only cars without front wheels (trailers: inferred)
body = car+0x68 → +0xC;  J = body+0x1B0 (joint);  if J == 0: return
g  = inst.vt+0x38()                              // inst = owner(car+4)→+0x18→+4; inferred: gravity scale
W  = (-g)·(-9.8)·body.mass · (1 - |J+0x8C - car+0x64| / (|J+0x1C| + |J+0x1C|))
T  = J+0x80 (the tractor's car sim, inferred)
M  = FUN_0025D910(T)+0x18 instance matrix (rows +0x10,+0x1C,+0x28, translation +0x34)
d  = J+0x20 (joint world point) - M.translation
p  = (row0·d, row1·d, row2·d)                    // world → tractor local
FUN_0025F7A0(W, T, p)
```
FUN_0025F7A0(W, car, p):
- If DAT_00615BA3: p −= car+0x50..+0x58 (ModelOffset).
- For each present wheel D8, DC, E0, E4, E8, EC: FUN_00267D30(W, wheel, p), which adds load per the doc's preload
  rule.
- After E8: p' = (E8+0x114 + DC+0x114)·0.25, applied to E8 and DC via FUN_00267D60.
- After EC: the same with EC and E4.

In the weight formula, J+0x1C is the joint's anchor-in-body-B z and J+0x8C is the z of the joint's +0x84 vector
(§5.1), so the bracket is a lever-arm split of the trailer weight. That reading of the meaning is inferred.

## 5. The hitch joint: FUN_002646B8 / FUN_002655B8 / FUN_00265CE8

### 5.1 Object layout
Constructor FUN_002641F8 (base FUN_0057C7D0), vtable at +0x70 = 0x625450. Floats unless noted:

| Offset | Meaning |
|---|---|
| +0x00 / +0x04 | body A / body B (rigid bodies, 0x57xxxx layout) |
| +0x08..+0x10 | anchor in A's local frame |
| +0x14..+0x1C | anchor in B's local frame |
| +0x20..+0x28 | joint world point (written each update) |
| +0x40.. | base fields (base ctor sets +0x40/+0x50/+0x60 = 1: identity 3x3 at +0x40) |
| +0x80 | 0 at construction; FUN_0025F600 reads it as the tractor car sim (inferred) |
| +0x84..+0x8C | vector, default DAT_006BBC40 (FUN_0025EE00 / FUN_0025F600 read its z) |
| +0x90..+0x98 | point in B's local frame, default DAT_006BBC50; the pivot for the position fix (§5.2 step 8) |
| +0x9C, +0xA0, +0xA4 | bend gains (k_θ, c_θ, c_dir) |
| +0xA8, +0xAC, +0xB0 | twist gains (k_φ, c_φ, f_φ) |
| +0xB4 (u8) | bit0 = broken, bit1 = limits enabled |

Init FUN_002642C8(joint, …):
- Clears bit0, calls FUN_002645F8, then base init FUN_0057C890.
- Mass-like scale:
  ```
  la = |anchorA|, lb = |anchorB|                       (each: if |.|² ≤ 1e-6 → len 1, term 0)
  ta = la·A.invMass(+4), tb = lb·B.invMass(+4)
  f  = (ta + tb > 1e-6) ? la·lb/(ta + tb) : 1
  ```
- Bend gains: +0x9C = f·12.732395, +0xA0 = f·DAT_006BDA80 (7.136497), +0xA4 = f·10.
- Twist gains:
  ```
  i  = A+0x1C + B+0x1C      (inverse inertia z, each body)
  h  = (i > 1e-6) ? 1/i : 1
  +0xA8 = 12.732395·h,  +0xAC = 7.136497·h,  +0xB0 = 10·h
  ```
- 12.732395 = 40/π and 7.136497 = 2·√(40/π): a critically damped pair (inferred intent).

FUN_002645F8 sets bit1 unless DAT_00615B7C, B80, B84 and B88 are all 0, B8C == 0, +0xB0 == 0 and B6C ≥ π. With
the shipped constants (§6), bit1 is always set.

FUN_002644F8 (reset): clears bit0, calls base FUN_0057C9A8, and recomputes the world point +0x20 = A.R·anchorA + A.pos
when A ≠ 0. Here R·v means v.x·row0 + v.y·row1 + v.z·row2, with rows at +0x60/+0x6C/+0x78 and position at +0x84.

### 5.2 FUN_002646B8(joint): per call (verified args; frame 0x310)
Bail out at once if vt+0x10 (broken bit) is set. dt = 1/60 (DAT_00618E20) and 60 = DAT_00618E28.
```
p  = joint+0x20 (previous world point);  rA = p - A.pos;  rB = p - B.pos
θ = θ̇ = φ = φ̇ = 0
1. if bit1: FUN_002655B8(joint, A.R, B.R, &θ, &θ̇, &n, &φ, &φ̇)      // §5.3; also applies spring torques
2. Predicted point accelerations from the pending accumulators:
   F_X = X.force(+0x90) + 60·X.J_lin(+0xA8)              (FUN_0057BF70(60,X))
   τ_X = X.torque(+0x9C) + 60·X.J_ang(+0xB4)             (FUN_0057BFE8(60,X))
   α_X = Iw⁻¹_X · (τ_X − ω_X × L_X)    (ω = +0x4C, L = +0x34, Iw⁻¹ from FUN_0057B530 = R·diag(+0x14..)·Rᵀ)
   a_X = F_X·X.invMass + ω_X × (ω_X × r_X) + α_X × r_X
   Δa  = a_B − a_A
3. Velocity drift term: vA, vB = point velocity at p (inst.vt+0x40(X, p, out, 0))
   Δa += (vB − vA)·(60·0.33333334)                       // = 20/s: removes the velocity error over 3 frames
4. K = K_A + K_B (inst.vt+0x3C(X, p, K, 0): point inverse-mass matrix, inferred); K⁻¹ = FUN_00240A88
   λ = K⁻¹·Δa                                            // constraint force
5. Limits (if bit1):
   bend:  if θ ≥ DAT_00615B6C (1.396 rad = 80°): jb = θ̇ + (θ − 1.396)·3; if jb ≤ 0 → jb = 0 else active
          else jb = 0
   twist: if φ > DAT_00615B70 (0.5235 = 30°):  jt = φ̇ + (φ − 0.5235)·3; if jt ≤ 0 → 0 else active
          elif φ < DAT_006BDA84 (−0.5235):     jt = φ̇ + (φ + 0.5235)·3; if jt ≥ 0 → 0 else active
          else jt = 0
   if active: FUN_00265CE8(jb, jt, joint, n, B.row2(z axis), &λ, K⁻¹, IwA⁻¹, IwB⁻¹, rA, rB, &e) (§5.4)
              if now broken (vt+0x10): return
6. Break test, only if DAT_00615B68 > 0 (it is 0 in the image, so disabled):
   if |λ + (active ? e : 0)|² > (B68·10000)²: set bit0
7. A: inst.vt+0x30(A, λ·dt, p, 0);  B: inst.vt+0x30(B, −λ·dt, p, 0)        // inferred: impulse at point
8. Position fix:
   pA = A.R·anchorA + A.pos;  pB = B.R·anchorB + B.pos;  d = pA − pB
   if |d|² > (DAT_00615B94 + 1e-6)² (B94 = 0.075):
        d *= (|d| − 0.075)/|d|                // only the excess over 7.5 cm of slack
        q  = B.R·(joint+0x90) + B.pos
        FUN_0057B150(B, &d, &pB, &q)          // inferred: rotate/move B about q so pB moves by d
        pB += d
   joint+0x20 = (pA + pB)·0.5
```

### 5.3 FUN_002655B8(joint, Ra, Rb, &θ, &θ̇, &n, &φ, &φ̇): limit geometry and spring torques
Ra, Rb = rows a0..a2 and b0..b2.
```
v = (a0·b2, a1·b2, a2·b2)          // B's z axis in A's frame;  c = v.z
τ = DAT_006BBC20 (BSS, inferred 0);  u = DAT_006BBC40 (BSS, inferred (0,1,0));  n = a1
if |c| < DAT_006BDA88 (= cos(0.05), set by FUN_00266B20):
    θ = (c ≤ −1) ? π : (c ≥ 1) ? 0 : FUN_0041CB50(c)          // acosf (inferred: it forms 1 − c²)
    if θ > 1e-5:
        k = (v.x² + v.y² > 0) ? 1/√(v.x² + v.y²) : 0
        u = (v.y·k, −v.x·k, 0);   n = u.x·a0 + u.y·a1 + 0·a2   // world bend axis
    Δω = ω_B − ω_A
    θ̇ = −(Δω·n);   φ̇ = −(Δω·b2)
    Δω⊥ = Δω + φ̇·b2;   m = Δω⊥/|Δω⊥| if |Δω⊥|² > 1e-12 else 0
    τ = n·(0.1·k_θ(+0x9C)·θ) − m·(0.1·c_dir(+0xA4)) − Δω⊥·(0.1·c_θ(+0xA0))   // 0.1 = B7C, B80, B84
// twist (always evaluated)
p̂ = (b0·n, b1·n, b2·n);   w = v × u
φ = FUN_0041D650(w·p̂, u·p̂)                                   // inferred atan2f(y, x)
if |φ| > DAT_00615B9C (0.05):
    sg = (φ̇ > 1e-5) ? 1 : (φ̇ < −1e-5) ? −1 : 0
    τ += b2·(0.1·k_φ(+0xA8)·φ + 0.1·f_φ(+0xB0)·sg + 0.1·c_φ(+0xAC)·φ̇)          // B88, B8C, B90
A.torque(+0x9C) += −τ;   B.torque += τ                          (FUN_0057AC30)
```
When the axes are within 0.05 rad of parallel or antiparallel, the bend branch is skipped. Then θ = 0, θ̇ = φ̇ = 0
(the caller's initial values), τ starts from DAT_006BBC20 and n = a1. Twist is still measured, using the default u.

### 5.4 FUN_00265CE8(jb, jt, joint, n, t, λ, K⁻¹, IA, IB, rA, rB, out): limit impulses
Matrix helpers, verified in the disassembly:
- 0x23DE58: 3x3 a += b. 0x23DD30: 4x3 a += b.
- 0x23E978(d, a, b): d = a·b.
- 0x23ECA8(d, a, b): d = a·bᵀ.
- 0x240F30: transpose in place.
- Rows are 3 floats; vectors are rows multiplied on the left.

```
PA[i] = IA[i] × rA;   PB[i] = IB[i] × rB;   S = PA + PB            (row i of I crossed with r)
E = S·K⁻¹·S + IA + IB                                               // angular effective inverse mass
hA = τA·dt + rA × (λ·dt);  hB = τB·dt − rB × (λ·dt)                 (τ_X = torque + 60·J_ang, as in §5.2)
Δ = IA·hA − IB·hB
J = 0
if |jb| > 1e-6:  d = Δ·n;  if d > 0: jb += d
                 e = nᵀEn;  k = (|e| > 1e-12) ? jb/e : e            // NB: k = e (not 0) when e ≈ 0
                 k += DAT_00615B74·k (B74 = 0);  J = n·k
if |jt| > 1e-6:  d = Δ·t;  if sign bit of jt == sign bit of d: jt += d
                 e = tᵀEt;  k = (|e| > 1e-12) ? jt/e : e
                 k += DAT_00615B78·k (B78 = 0);  J += t·k
A.J_ang(+0xB4) += −J;   B.J_ang += J                                 (FUN_0057AF60)
w   = (J·S)·60                     // w_j = Σ_i J_i S[i][j]
out = w·K⁻¹                        // out_j = Σ_i w_i K⁻¹[i][j]
A.force(+0x90) += out;   B.force += −out                             (FUN_0057A728)
```
The angular limit impulses land in the bodies' J_ang accumulators, and a linear compensation lands in the force
accumulators. The rigid-body step (FUN_00579870) integrates both. `out` is also returned, for the break test.

### 5.5 FUN_002666F8 (joint vtable +0x18), briefly
It takes (joint, body, K3x3 in/out, point). For a contact point on a body that is jointed, it subtracts the joint's
coupling from that body's point inverse-mass matrix: K −= C·(K_A + K_B)⁻¹·Cᵀ. C is built from
[e]×·R·diag(I⁻¹)·Rᵀ·[d]×ᵀ + invMass·I, where d is the joint point and e the contact point relative to the body. It
then zeroes K[9..11]. Reading this as a Schur complement for contact solving is inferred, and it is not decoded line
by line.

### 5.6 The traffic 18-wheeler's hitch (traced 2026-12-14, ported in `traffic_body::Hitch`)
- FUN_00229C78 builds it for a car with a trailer (+0xF8): FUN_002642C8(trailer, cab body, trailer body, −cab CG,
  −trailer CG). A is the cab and B the trailer. Both anchors are the model origin, so the hitch point is where the
  cab's and the trailer's origins meet. +0x90 = the mean of the trailer's model wheel positions + anchor B.
- The base init FUN_0057C890 clears the joint's state. FUN_002644F8 is called again at the release FUN_00229FC8.
- The traffic tick FUN_00226FD8 calls FUN_002646B8 once a frame while the trailer has its vehicle (trailer +0xC0).
- The body helpers it uses:
  - FUN_0057AF60 adds to J_ang (+0xB4), FUN_0057A728 to the force (+0x90), FUN_0057AC30 to the torque (+0x9C).
  - FUN_003A7828 is the world inverse inertia R·diag(+0x14..)·Rᵀ.
  - FUN_00579870 integrates position += dt·v + push (+0xC0), and the rotation by (+0xCC + dt·ω) through FUN_0057A318.
    FUN_0057C610 then clears the accumulators.
  - FUN_0057B150(B, d, p, q) writes the push +0xC0 and the rotation push +0xCC that move B's point p by d about q.
- The rest of §5.2..§5.4 holds as written. The steps marked "inferred" there are confirmed by these helpers.

## 6. Constants (static image unless noted)

| Address | Value | Use |
|---|---|---|
| DAT_00618E20 / E28 | 1/60, 60 | dt, 1/dt |
| 0x3C23D70A | 0.01 | throttle threshold (§2.3) |
| 0x40D68F5C | 6.705 | hold-brake speed (m/s) |
| 0x3E800000 / 0x3D4CCCCD | 0.25 / 0.05 | hold-brake start / ramp per frame |
| 0x3F733333 | 0.95 | launch thresholds |
| DAT_00615B68 | 0.0 | joint break force (×10000); 0 = never breaks |
| DAT_00615B6C | 1.396 | bend limit (80°) |
| DAT_00615B70 | 0.5235 | twist limit (30°); DAT_006BDA84 = −B70 (runtime, FUN_00266B20) |
| DAT_00615B74 / B78 | 0, 0 | bend/twist impulse over-relaxation |
| DAT_00615B7C..B90 | 0.1 each | spring/damper gain scales |
| DAT_00615B94 | 0.075 | positional slack (m) |
| DAT_00615B98 | 0.05 | → DAT_006BDA88 = cos(0.05) (runtime) |
| DAT_00615B9C | 0.05 | twist dead zone (rad) |
| DAT_006BDA80 | 7.136497 (0x40E45E2E, runtime) | bend/twist damping factor |
| body +0x20 / +0x24 | 111.75 / 2π | max linear / angular speed (FUN_0025DCE8) |
| DAT_006BBC20/30/40/50/60 | BSS | (0,0,0), (1,0,0), (0,1,0), (0,0,1), (1,1,1): written by the static initialiser at 0x2451C0 |

## 7. Answers to items 1–5 in short

1. **Order:** not determinable from these functions (§0.2, Q1). Within slot +0x14 the order is: wheels' steer and
   brake (§2.2) → trans flag and hold brake (§2.3) → launch (§2.4) → engine throttle and boost cancel (§2.5).
2. **Steering:** §2.1–2.2 and §3.
   - Angle +0x14C = a·(1 − sgn(x)·SteeringOffset·a), with a = −s·SteeringLimit.
   - Rear wheels use −s.
   - The axes are a rotation of that angle about the steering axis +0xFC (or about y).
   - CamberLimit, WobbleLimit and AxleLimit are not read by any function here.
   - Speed-dependent reduction exists only in the wrapper (FUN_002DD710).
3. **Throttle, brake and handbrake:**
   - Throttle: in70 → engine+0x18.
   - Brake: in74 → +0x140 via BrakeCoef torque +0x144.
   - Handbrake: in78 → +0x140 via HandbrakeCoef torque +0x148. The negative part goes to the front wheels, the
     positive part to the rear wheels with the steering cut.
   - The hold brake and launch override +0x140 with k·p·r·StaticFric.
   - How the drivetrain consumes +0x140 is in the doc (FUN_00261BA0).
4. **Wheel placement:** §3.
5. **Gravity:** BoundGravity goes to the physics archetype at setup (vt+0x44 FUN_005E4E20 stores it at +0x3C;
   getter vt+0x38 FUN_005E4E50). Each frame the collider's vt+0x1C (FUN_004DB7C8) applies it:
   FUN_0057B000(scale · −9.8, body) adds mass · scale · −9.8 to the force accumulator y (+0x94), and the trailer hitch load uses
   inst.vt+0x38. AirGravity is unused here. There is no sub-stepping in these functions. Flags:
   - car+0xCC hold-brake level;
   - trans+0x20 drive disengage;
   - joint +0xB4 bits (broken, limits enabled).

## 8. Open questions

- **Q1.** What calls the car-sim slots +0x10/+0x14/+0x18/+0x1C/+0x20 and the component update slots, and in what
  order? The rigid step FUN_00579870 is called from 0x579C7C. Trace upward from there and from 0x59AF78 (the
  joint's owner method).
- **Q2.** Answered (§5.6): A is the cab, B the trailer; the traffic's FUN_00229C78 calls FUN_002642C8 and sets
  +0x90. Who sets +0x80 / +0x84 for a player car with a trailer is still open.
- **Q3.** Partly answered (§5.6): vt+0x30 adds an impulse at a point (J_lin += J, J_ang += r × J), vt+0x3C is the
  point inverse-mass matrix, vt+0x40 the point velocity, FUN_0057B150 the position fix. Still open: vt+0x38 / +0x44
  beyond the gravity scale, FUN_0023E2B8, FUN_00238A30 and FUN_003A7B90.
- **Q4.** Sign conventions: which side is +x, so which wheel is "inner" for SteeringOffset and the handbrake split?
  Why does the core gate whl2 on whl3 and give whl4 whl3's rule? Both are as coded, not typos in these notes.
- **Q5.** Where is AirGravity (+0x4C) read? Grep the disassembly for `lwc1 …,76(` on the tune pointer.
- **Q6.** Answered: §6 (0x2451C0).
- **Q7.** The wrapper's FUN_0026AC00 calls for whl1 and whl3..5 are mangled in the decompile. Confirm their
  arguments in asm (0x2DE15C–0x2DE1D4).

## Speed-dependent steering (FUN_002DD710, wrapper)

The steer factor uses car-tune fields +0x94 (factor at speed), +0x98 (start speed) and +0x9C (end speed), with
v = |body velocity · body row 2|:
- If +0x9C ≤ 0, or v < +0x98: 1.
- If v ≥ +0x9C: +0x94.
- Otherwise: 1 + (+0x94 − 1)·sin(π/2·u), with u = (v − +0x98)/(+0x9C − +0x98).

350Z: 0.72, 5 m/s, 50 m/s. These field names are not registered in the decompiled code, so the export calls them
`W94`, `W98`, `W9C`, and so on.
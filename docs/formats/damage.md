# Car damage zones (`.damage`)

79 files, `tune/vehicle/customdata/<car>/<car>.damage`, one per car (bikes included). Read by the car constructor
FUN_002C55A0 (keywords at 0x648390: `damage`, `damagefile`, `num_zones`, `zone`, `num_subzones`, `zonebounds`,
`num_window_zones`); parsed by `mc3_assets::damage` (every file on the disc reads). Lines starting with `;` are
comments.

```
num_zones 16                      -> car +0x1830
zone 0                            (index, read and ignored)
num_subzones 3                    -> zone record +0 (0xAC-byte records from +0x1834)
0 1 0                             face normal        } k sub-zones,
0.25044 0.5   0.500256 0.9258     UV min, UV max     } 7 words each
...
zonebounds
zone 0
-1 0 -2.1658   0 0.9988 -0.908   box min, box max -> records 0x40 bytes from +0x2300; the reader adds the
                                  centre, the radius (half the diagonal) and its square
...
num_window_zones 5                -> +0x2720
zone 0 / num_subzones / sub-zones as above; each window sub-zone also gets a UV transform (0, 0, 1, 1)
```

The 350Z: 16 body zones (front, sides, rear … each split by face direction) and 5 window zones; the UV rectangles
lie in a 0..1 damage-texture space.

## Damage model (ported: `mc3::carsim::damage`)

Car state: bounds record (0x40 bytes from +0x2300) +0x18 **dent** and +0x1C **scratch** amounts (0..1), +0x20 centre,
+0x2C radius; +0x2710 + zone "queued to draw", +0x2700 + zone "drawn"; +0x31F4 + window "queued to break",
+0x31E4 + window "broken"; +0x1820 the zone being hit.

**Zone selection** (collision response FUN_002D2CC8, 0x2D3F38..0x2D4190). With `before` = object +0x28 / its type
+0x0C read before the response FUN_002D41E8 and `after` the same ratio after it, and `scratch` = |Δ(v²)| / 10000 of
the impact (0x2D39F4; 0 when that branch is not taken; the callback runs before the step's integration, so the
port takes these speeds and the relative velocity from before the Rapier step, `World::snapshot`), each contact point (contact list +0x20, stride 0x80) is
taken into car space (the inverse of the car matrix, FUN_00240B20) and every zone whose sphere holds it is hit.
The dent amount starts as `after − before`; for a zone whose dent is below `after` it becomes
`(after − dent) × (after < 0.5 ? 0.5 : after)`, and that value carries over to the next zones and points.

**Death surfaces** (FUN_001BB508, a world contact handler, vtable entry 0x623DEC): the handler always empties the pair
(count +0 = 0, 0x1BBAFC), so nothing rests on deep water: a car sinks through it (vehicle-physics.md "Fluid"; ported 2026-12-22,
the port had kept it solid). When the pair's first contact
material (FUN_004DCD90(pair, 0, 1)) has `depth` +0x40 ≥ 1 (FUN_001BBB20; only `death.physicst`) and the other side is
a vehicle (type 8) whose buoyancy (car +0x0C) is not in fluid: the level (+0x10) = the contacts' mean point
(FUN_004A3168, its y), the buoyancy vt+0x18 sets the fluid flag; then, unless the car's player is a remote one, for
one local offline player outside a pending race-over the HUD shows splash 10 with `Rust_Mod_Applied` (race types
0 / 1 / 3) or `hud_you_lose` and a HUD sound plays; FUN_0025FA30(car, 1, 0); FUN_002D2888(damage, 0xFF); the damage
object's vt+0x18(1e7) and FUN_002D41E8(damage, …, impulse (0, 1e8, 0), pair, 1, 1, −1), a wrecking blow; then,
unless the app's +8 flag or the AI flag +0x5E is set, a rumble (FUN_0045AB80, 200) or the owner +0x14 vt+0x24(3).
The wreck recovery skips the righting while in fluid (above). FUN_001BBB20 also needs the material's type +4 = 2
(`type: SURFACE`; `death` is the only SURFACE with depth ≥ 1, the water ones are BASE). The splash's sound is
"%s_2:%s" with FUN_00208400's `Impacts` and the HUD table DAT_006B50C0 +0xDC (`kAudSfx_Splash`, `SPLASH`):
`Impacts_2:SPLASH`, FUN_00207610 in the sound manager's +0x28 group; the splash's other conditions are the car's
+0x5E clear, one local player (DAT_00619B10 +0x50 < 2), not a team / score type (FUN_004B9F28), offline
(DAT_00619D5C +0x10 < 0) and the racer's record byte +0 (race +0x98 + slot · 0xA4, its finish) clear; it also
holds the front-end manager's screen object (DAT_00617ADC +0xC → +0xC; vt+0x0C 0x5E82D8 adds to its reference
count +4, vt+0x14 0x4260C8 releases it), sets its +0xE9 (race over) and releases it. The damage object's vt+0x18 is FUN_002D2B48 (offline: FUN_002D49D8 with a flagless result
whose damage is +0x28 + value · +0x10, at most MaxDamage − 1). The in-fluid recovery's player branch (0x2C3898..)
also needs DAT_00619958 +9 clear: it sets the pause object's +0xE9, calls DAT_00619958 vt+0x0C(1) (FUN_001A5278:
app state 1 queued, the race step, FUN_001A56D0) and
FUN_003460A0(front end, player), which opens the pause (as Race Over). Ported (`Car::fluid_contacts`,
`Car::update_wreck`, `Game::race_lost`) for the player and the local players.

**Collision damage** (FUN_002D41E8, the damage object's response; the car's object has vtable 0x631658 over the
base 0x6277C8, slot +0x0C the contact callback FUN_002D2CC8). The limits are the pack's **vehDamage** tune (root
+0xA0, tag 0x7A1AB8; registration 0x2D4FA8): +0x0C MaxDamage, +0x10 MedDamage, +0x14 ImpactThreshold, +0x18
WipeoutThreshold, +0x1C WeightxferThreshold, +0x20 ExplodeThreshold, +0x24 JoltThreshold, +0x28 FatalBlow, +0x2C
WipeoutDelay, +0x30 DamageOutDelay, +0x34 ExplosionDelay, +0x3C ExplodeImpulse (the 350Z: 250000, 125000, 2000,
6000, 300, 20000, 6000, 10000, 2, 3, 5, 24000). The callback passes the summed contact impulse (FUN_004A3B30) and
argument 6 = 1. The impact is |impulse|, less impulse·up when that is positive (unless the owner's +0x28 record
+0x12 / +0x10 flags are set or argument 7 is set; the owner is the damage object's +4, its +0x28 the arcade
controller vehCarSim (vehicle-arcade.md "vehCarSim fields"): +0x12 its two-wheel lean state, +0x10 the s16 that blocks
air control (zeroed by FUN_002D5360, no other writer found), so a leaning car takes the whole impulse, and above
ImpactThreshold an impact above WeightxferThreshold (tune +0x1C) sets a nonzero lean state to 99, ending the lean; argument 7 is 1 when the other instance's type (vt+0x0C) is 11, and
then a type-11 instance with its byte +0xFC clear deals no damage at all: type 11 is the blast object of vtable
0x627418 (constructor FUN_002BF510, +0xFC = 1; a 12-slot pool DAT_006160A8, FUN_002BF768), spawned by FUN_002BF9F0
from the explosion pool FUN_001C2430 and the vtable method FUN_002F5DF8 (0x627C14), so collisions with blasts are not
reduced by their upward part, traced 2026-12-06), × the vtable +0x1C scale (FUN_002D4DF8: against a racer's car, archetype type flags
+0x10 & 0xC, object +0x14 × the other car's own damage object's +0x18 (instance +0x40 → +0x10 → +0x18), else object +0x10;
the reset FUN_002D2A68 sets all three to 1 and no other writer of +0x18 was found. Corrected 2026-12-22: these notes had
taken that +0x18 for the other body's mass, for any dynamic body, so a light hit from a car filled the damage. Read from
the executable at 0x2D4DF8 and from the EE memory of a race state, where it is 1.0 on all six racers' cars of
1250 to 3800 kg) × 0.33333. Above 500
with the car upside down (up row y < −0.7) it is tripled and FUN_002C7620(zones, 4) damages zone group 4. Above
ImpactThreshold the damage (+0x28) grows by the impact (argument 6 = 0 would add MaxDamage / 50); at MaxDamage an
impact at or below FatalBlow leaves it at MaxDamage − 1, a larger one flags the wreck (+8 / +9 of the result). The
window check FUN_002C7648 runs in the object's per-frame update FUN_002D4E40, called once a frame after the physics steps by the owner update FUN_002C35F8 from the vehicle manager's last loop (FUN_0051A100 tail → FUN_002DA1C0 → FUN_0059BE80, after the pad vibration list). Ported: `carsim::damage::Health`,
`Car::collide` (exported as `Damage` in the car's physics JSON); the wreck as below (`Car::wreck`,
`Car::update_wreck`, with its stat records `gOUT` / `nOUT` and `gWIP` / `nWIP` for the local players (`Car::stat_counts`, 2026-12-14), without the siren flag); the wipeout as below ("Wipeout"); the jolt
below ("Jolt"); the explosion path with the blasts ("Blasts", `explosion.rs`, `Car::blast_forces` / `blast_hit`, GU-160).

**Result flags and their handling (traced 2026-12-06).** FUN_002D41E8 fills a result record: +0 the impact, +4 the
new damage, byte +8 *wipeout*, +9 *wreck*, +10 *explode*. Wreck: damage at MaxDamage with an impact above FatalBlow
(or argument 6 = 0); then *explode* = (the blow is a blast, argument 7) when the impact exceeds ExplodeThreshold (+0x20)
and the car is neither in fluid (FUN_00263588) nor already damaged out (+0x46). Wipeout: an impact above
WipeoutThreshold (+0x18) below MaxDamage, only for two-wheelers (FUN_002C31D8; with `NonCompetitorAI` +0x5E clear the
threshold is ×1.8 for them), also writing the model's +8 → +4 = the tune's +0xD0. Each impact also rumbles the pad
(FUN_0045AB80, impact / 30000 · 255) or calls the car's +0x14 vt+0x24(1). FUN_002D49D8 then applies it: damage +0x24 =
+0x28 = the new damage; a wreck (unless car +0x15C bit 4) records the stats `gOUT` / `nOUT` (local players; see
below),
sets car mode bit 2 (FUN_002DD890(car, 2): car +0x15C |= 2), throws the rider (owner +0x20 vt+0x18 along the pair's summed impulse FUN_004A3B30 (sp +0x60 at 0x2D3094), y raised to 0; owner +0x20 is the bike rider, a 0x1D0-byte FUN_002E4AE0 object the AI / player setup builds only for bike classes 5, 6, 7 and 10 (FUN_004B2188, 0x416B58), so nothing for cars), calls FUN_002D19F8 on the car's audio object (+0xC), rumbles 200 (or the car's +0x14
vt+0x24(7)) and sets the delay +0x2C = DamageOutDelay (+0x30); with or without bit 4 the damage +0x24 / +0x28 is
then set to MaxDamage. FUN_002D19F8 sets the siren's (vehAudio +0x78) byte +0x40 (initialised 0 by the base
constructor FUN_0044EFA8, cleared by its stop method FUN_0044F1C8; none of the siren's methods read it) and sends audio
event 0x13 (0x14 with the player index's top bit) through FUN_001A4660 to FUN_001A4C18, whose switch has no case for
either: the event does nothing in this build. An *explode* result then damages every zone (FUN_002C7818), sets +0x46 =
1 (the "damaged out" state the explosion warper and FUN_002D4E40 read), the delay = ExplosionDelay (+0x34) and the
impact object's (vehAudio +0x60) byte +0x2A (FUN_002D1A68); it needs a blast (argument 7), which only the explosion
pool spawns. A wipeout records `gWIP` / `nWIP`, sets mode bit 8 and the delay = WipeoutDelay (+0x2C).

**Blasts (traced 2026-12-14).** The explosion pool DAT_006145C8 holds 8 objects of 0x60 bytes (FUN_001C2B28:
FUN_001C29B0 allocates the parts, +0x4C fireball, +0x50, +0x54 light, +0x58 sparks, +0x5C flag 8's object (0x50 bytes, FUN_001C0478); FUN_001C2880
sets +0x40 = 5.0 (the life unit), +0x34 = 4, +0x38 = 0.125, +0x44 = 0, +0x48 = 0; one shared sound emitter
DAT_006145F4, 50 / 250 m). FUN_001C2430(scale, rate, strength, matrix, flags, owner, …) takes the first object with
+0x48 clear (none: nothing), and with strength > 0 first starts a blast at the matrix origin lowered 5 m
(FUN_002BF9F0(strength, −1, −1, −1, −1, …, harmful 1, owner)); then +0x3C flags, +0x48 = 1, +0x44 = 0, the matrix,
+0x38 scale, +0x34 rate, +0x30 owner, the emitter moved there and played. Each frame (FUN_001C2CB0 → FUN_001C27B8)
+0x44 += dt · +0x34 and past +0x40 · 4 = 20 the object is freed (5 s at rate 4); flag 4's light (FUN_001C1830) has
intensity u / 0.15 for u = +0x44 / +0x40 below 0.15, then 1 − (u − 0.15) / 1.05 to 0 at u = 1.2, radius 50 ·
intensity · scale. FUN_001C2AF8 frees all eight (the race reset). The draw FUN_001C2700 (flags 1 / 4 / 2 / 8:
FUN_001C2278, FUN_001C1190, FUN_001C1930, FUN_001C0698) is traced below ("Explosion draws").

The blast FUN_002BF9F0(S, m, r₀, r₁, rate, …, centre, harmful, owner) takes a free slot of the 12-slot pool
DAT_006160A8 (0x110 bytes from +0x10; FUN_002BF9B0), adds it to the physics world (DAT_00619EEC +0x18 vt+0x88, mask
0xF; a full world gives none) and sets its sphere bound (+0x50, type 0x0E, vtable 0x633750): centre, +0x5C = S, +0x68
= m when positive (else the constructor's 1: the distance floor), radius +0x38 = r₀ (default 1), +0x60 = r₁ (default
20), +0x64 = rate (default 160 m/s), growing +0x6C = 1, +0x78 = 1 (the strength's per-frame factor), and +0x70 = +0x74
= (r₁ − r₀) / rate, the time left (0.11875 s with the defaults); +0xFC = harmful (FUN_001C2430 passes 1), +0x100 the
owner. Pulse's (abilities.md) are S 150000, m 0 (so 1), r₀ 40, r₁ 50, rate 80. Each frame (FUN_002BF8F0 → FUN_002BF698
→ FUN_0049F990) the time left drops by dt and S ·= +0x78; below 0, or S = 0, the blast leaves the world (level vt+0x20, FUN_004E2288),
else while growing r += rate · dt, stopping at r₁ (and it is queued for the next collision phase, FUN_004E9718, below).

Against another bound the sphere's pair test goes by the other's type (FUN_0046C8D0, vt+0xA0 with type 12 handled
by the other): 0 sphere vt+0x84 (FUN_004A00A8), 1 capsule vt+0x88 (FUN_004A0368), 2 box vt+0x90 → vt+0x94, 3
polygon bound vt+0x94 (FUN_004A07C0), 4 vt+0x98 (the base's), any other none. A car's hull is type 3. Every blast
runs in **mode 1**: FUN_002BF9F0 writes +0x8C = 1 (`sw s3,140(s0)`, 0x2BFB90), read live as 1, with the direction flag
+0x88 clear (corrected 2026-12-22; these notes had taken mode 0, so the forces were some 36 times too small on a car).
FUN_004A07C0 takes the centre c into the bound's frame and, for each polygon with 0 < h < r (h = n · (c − v₀), n the
stored normal), FUN_002390A8 finds the polygon's nearest feature (2 the face, 1 an edge, 0 a vertex, 3 none within r:
skipped) with the nearest point P and depth r − |c − P|. Mode 1 (0x4A0F5C..0x4A11B0): p = the mean of the polygon's
vertices, F = max(0, S · A · n · unit(c − p)) along the polygon's normal (A the polygon's stored area word, city.md
"Collision"), applied at p in world space: it does not fall with the distance. Mode 0 (0x4A0BF8, no user found): with
D = |c − P|, q = h / D when h < D, else 1, gₖ = 1 / |c − vₖ|² and wₖ = 1 − h² gₖ over the vertices vₖ (3, or 4 when the
fourth index is not 0), F = q · A · S · Σ wₖ min(gₖ, 1 / m²) / Σ wₖ, at Σ wₖ (P + eₖ) / Σ wₖ, eₖ = vₖ − P (halved on a
face hit) shortened to length h when longer. Each becomes a force
contact (FUN_004A1E78: contact +0x44 = 1, +0x48 the force, at most 64 contacts per pair). The pair handler
FUN_004EACC0 leaves force contacts out of the collision solve (FUN_004EB360, FUN_004DE9B8, FUN_004DD908 skip +0x44)
and FUN_004DDE20 applies them as forces: +F on the blast, −F on the car at the contact's world point (+0x20) through
FUN_004DE818 → FUN_004DB690 → FUN_0057AA18 (the rigid body's force at a point), so a blast pushes a car away along
each lit face's outward normal. The impulse sums (FUN_004A2D60, used by FUN_004A3B30 and the prop threshold
FUN_004DF520) count a force contact as F · dt with dt the frame time DAT_00618E20, so the car's contact callback
FUN_002D2CC8 sees an impulse of Σ F · dt and argument 7 set (the other's type is 11).

**The other pair tests (traced 2026-12-14; ported for the props and traffic, `explosion::forces` / `Part`, `Props::blast`, `TrafficBodies::blast`).** All take the blast's centre c, radius r (+0x38), S (+0x5C)
and floor m (+0x68). In mode 1, the blasts' (above), F = S · π · (r_o² − (D² − r_o² − r²)² / 4D²) along n for r < D
(S × the area of the circle the two spheres meet in), else S · π · r_o² · (1 − r_o² / D²), never below 0 (0x4A0228,
0x4A0634); mode 0 gives S · π · r_o² / D². Each contact goes through FUN_004A1E78(list, point,
point, n, 1, 0, index, force).
- Sphere (type 0, FUN_004A00A8): r_o = the other's +0x38, its centre from its matrix (FUN_0046BCD0); no overlap test
  of its own. With d = c − centre and |d|² > 0: D² = max(|d|², r_o², m²), n = d / D (shorter than unit when |d| < D),
  the point c − r · n.
- Capsule (type 1, FUN_004A0368): r_o = +0x4C, length +0x50; the two ends p₀ = origin − y · length / 2 and p₁ = origin
  + y · length / 2 (the matrix's origin +0x24 and y row +0x0C); for each end with 0 < |c − p_k|² < (r + r_o)², the
  same contact as the sphere's with d = c − p_k, index k.
- Box (type 2): vt+0x90 FUN_004A0798 calls the sphere's own vt+0x94, FUN_004A07C0, on the box's inline polygon layout
  (+0x50 count 6, +0x68 → the 8 vertices at +0x80, +0x6C → the quads at +0xE0). FUN_0046DB00 sets vertex i = corner i
  × size + centroid from the corner table DAT_006D9138 (filled at start-up by 0x475174: (½, ½, ½), (−½, ½, ½), (−½,
  −½, ½), (½, −½, ½), (½, ½, −½), (−½, ½, −½), (−½, −½, −½), (½, −½, −½)); the quads' indices are the constant table
  0x667840: (4, 0, 3, 7), (2, 1, 5, 6), (1, 0, 4, 5), (7, 3, 2, 6), (3, 0, 1, 2), (5, 4, 7, 6). FUN_003A8380 gives
  each polygon n = unit((v₂ − v₁) × (v₀ − v₁)) (outward here) and the area word |(v₂ − v₁) × (v₀ − v₁)| / 2 (+
  |(v₀ − v₃) × (v₂ − v₃)| / 2 for a quad) with its low byte kept as the material byte (0 on a box, 0x46D784).
- Contacts: FUN_004A1E78's contacts sit at list +0x0C + 0x80 · i: +0x44 the force flag, +0x48 the force (a normal
  contact's impulse), at most 64. FUN_004A2D60 reads +0x48, × DAT_00618E20 for a force contact. FUN_004DF520 with no
  contact list (argument 2 zero) takes one contact's |+0x48|², × dt² for a force contact.
- Order in the pair handler FUN_004EACC0: the activation test (FUN_004EB648 → each side's vt+0x28 → the threshold
  FUN_004DF520 on the unscaled sums) and the re-solve FUN_004EAFA0, then the listener's vt+0x0C, each side's vt+0x4C
  (the contact callbacks, e.g. traffic FUN_00227FC8), and last FUN_004DDE20, which applies the force contacts. So an
  18-wheeler's 0.45 (FUN_00227FC8 scales list +0x54 + 0x80 · i, the contacts' +0x48, against a type-11 object)
  scales the blast's force on it and the callback's own impulse sum, not its activation.
- The breakable window's blast case (FUN_00388FB0): when the striking side's bound is type 0x0E and its object's
  type (vt+0x0C) is 11: d = |the prop's matrix origin (+0x24) − the blast object's +0x34| (its matrix origin, the
  centre: FUN_002BF9F0 writes the matrix +0x10..+0x3C), v = (prop − centre) / d · 17 · clamp(1 − d / 20, 0, 1)
  turned into W (no × 0.8), +0x38 = 0, +0x44 = 5; a 0x0E bound of another type leaves v = 0.

Ported (2026-12-14): `explosion.rs` (both pools, the blast's growth, FUN_002390A8, FUN_004A07C0's mode 1, the
object's clock and light ramp), the gas pumps' explosion (propfx flag bit 1 → `Explosions::start(0.2, 4, 30000, the
prop's origin, 7)`), the forces on the racers' hulls (`Car::blast_forces`) and the blast pair's damage response with
its wreck and explode results (`Car::blast_hit`: every zone damaged, +0x46, ExplosionDelay; the response now keeps
the upward part for a blast, argument 7); +0x46 feeds the wipeout camera's damaged-out branch. Also flag 2's sparks
and body chunks (FUN_001C1938, particles.md "Sparks": `Explosion::throws`, after the chunks' update as at 0x1A390C /
0x1A3914) and Roar's shockwave object (abilities.md, flag 8 only: it holds a pool slot and draws nothing ported).

**The racers' callback (traced and ported 2026-12-20, `Car::blast_hit`).** FUN_002D2CC8 against a blast (vt+0x0C =
11) first does what it does for any pair with a body-less other side: the impact or scrape sound and the scrape's
rumble from |Σ F · dt| > 30 and the car's speed. Then (0x2D3DA8..0x2D3EEC) a blast with +0xFC clear returns; otherwise
the impulse is replaced: its direction × clamp(1 − d / 20, 0, 1) · 3.2 · MaxDamage (tune +0x0C) · vt+0x1C, d from the
car's matrix origin (+0x34) to the blast's centre (+0x34). With the response's own × vt+0x1C · 0.33333 a gas pump (5 m
below the car) takes 0.8 of MaxDamage a step. Owner +0x100 goes to the result's +0x14. An explode result raises the
impact object's +0x2A (FUN_002D1A68), which FUN_0044E660 plays as its explosion voice. The callback's points for the
sparks and zones are the contacts' +0x20, which FUN_004A07C0 fills with FUN_002390A8's c − r · n in the hull's own
frame (only +0x2C, the force's point, is brought to the world): read as world points they lie by the city's origin, so
no zone holds one and no spark is seen; the port runs neither. The jolt needs a player's car on the other side. The
rider's handler (FUN_002C5308, vt+0x1C) gets the pair's own impulse.

**Compared with the PS2 (2026-12-22, PCSX2 over PINE).** San Diego Beach CTF, the Jetta at 18 m/s with the gas held past
the gas pump at (−874.39, 0.37, 163.30), step cap 1/60. The pump's blast read live: centre 5 m below the pump, S 30000,
radius 1 to 20 at 160 m/s, floor 1, mode 1. The car (1250 kg) takes a steady ~175 kN upward from the step the radius
reaches its underside until the blast ends, is flagged wrecked, leaves at 11.0 m/s and rises 3.7 m; the port, by the
same manoeuvre: 10.8 m/s and 3.6 m (its pitch grows a little: 7.2° at the top; the PS2's spin is −0.3 rad/s there).

**What a blast queries (traced and ported 2026-12-20).** Each update that leaves a blast alive puts it on the world's
query list (FUN_002BF698 → FUN_004E9718, world +0x28, at most 120), which the next collision phase runs with the mask
0xF (FUN_004EA080): the active records that are frozen or asleep (FUN_004EA1C8; the awake ones query the blast
themselves), then the inactive and static objects. A composite's children are tested one by one (FUN_00478058). The
force on a frozen body stays in its accumulators, as a frozen record is not integrated, until the next sleep test
(FUN_004F27F0 → FUN_0057C060) wakes it with them or clears them (FUN_00578BB0). A traffic car's pair runs its contact
callback FUN_00227FC8 after the scaling: damage bits, loose parts, sounds and, past 10000 N·s, the chunks and bits at
FUN_004A3168's mean of both sides' points, which for a polygon bound mixes hull-frame and world points (about halfway
to the city's origin); the sparks' points are all hull-frame and are not run.

**The peds and the loose parts (traced 2026-12-14).** The pedestrians are no physics objects, so no blast reaches
them: the pedestrian code (0x45D000..0x46C000, the manager, its instances and walkers) calls the level DAT_00619EEC
+0x18 only for queries, the ground ray vt+0x6C at 0x45EFE4 and the escape probe vt+0x6C at 0x4668D0 (FUN_00466860),
and the obstacle refill's sphere vt+0xC8 / vt+0xCC at 0x464F6C / 0x465028; it never adds an object (vt+0x78 active,
vt+0x84 static, vt+0x88 inactive) and calls nothing in the rigid body or level code but the surface lookup
FUN_004DEFE8. A pedestrian lives in the AI object grid DAT_0061B164 (FUN_004FF8F0), which only the avoidance reads,
and no pedestrian ragdoll is loaded (ragdoll.md). The traffic's loose parts (traffic.md "Loose parts") are plain
phInsts: FUN_0022D070's records are built by FUN_00228A50 → FUN_004DEE28 (vtable 0x6344D8). The pair handler
FUN_004EACC0 first asks an inactive side's vt+0x60 (FUN_004EB558), and theirs, FUN_004DF310, always returns the object:
any blast that meets a record through its polygon bound (FUN_004A07C0) wakes it, as any contact does, and it takes −F at
each contact in FUN_004DDE20. (Corrected 2026-12-20: vt+0x28 FUN_005E4F88 = 0 only refuses the later threshold test.) Its
contact callback vt+0x4C is the base's FUN_004DF308. Ported: `PartBodies::blast` / `unblast`.

**Explosion draws (traced and ported 2026-12-14, `Explosion::fireball` / `flare`).** FUN_001C2D10 (0x511CE0, after the
snow, before the sparks) runs FUN_001C2700 for each live object: fog off, ZTST GEQUAL (FUN_0052EC98(2)), no z write,
FUN_0052ECB8(0, 0x80) normal blend, then flag 1's fireball, flag 4's flare, flag 2's FUN_001C1930 (empty) and flag 8's
FUN_001C0698.
- **Fireball** (+0x4C, 0xA00 bytes, set up by FUN_001C1C78 at the race load): +0x9C0 = 64 puffs, +0x9C4 = 2, the matrix
  +0x990 identity, texture +0x980 `fx_explosion_particle`. Three Halton generators (FUN_001C6788(g, 1, b): value 1 / b,
  step 1 / b; FUN_001C6840 the incremental next) of bases 2, 3, 5 give each puff (u, v, w): the disc point +0 =
  √v · (cos 2πu, sin 2πu) (FUN_001C6C50), the angle +8 = 2πw, then `rand()` · 0.25 / 32768 into +0x880; +0x30C = 1,
  the bytes +0x700 / +0x701 = 0, the colour +0x780 = 0x08FFFFFF. The ramp DAT_00679A28 is `tune/effects/expl` (raw,
  0x400 bytes: 256 RGBA). Update FUN_001C1F58, with u = +0x44 / +0x40: the growth +0x9CC = 5 · (2 · (3u² − 2u³) +
  6 · (u³ − 2u² + u) + 1 · (u³ − u²)) for u ≤ 1 (DAT_006145BC = 6, DAT_006145C0 = 1, read only), else 5 · (2 + (u − 1));
  per puff the colour index (y + 1) / 2 + 1 − (2 · +0x44 + offset) / +0x40 clamped to 0..1 (× 255 into the ramp; y is
  the stack vector's y, which holds the previous puff's turned y; the first takes DAT_006BBC20's 0), alpha 127 below
  u = 1, then (1 − (u − 1)) · 127 to 0 at u = 2, packed RGB | ((a + 1) >> 1) << 24; the position: (x, y, 0) turned about
  z by −0.75 · +0x44 (FUN_00244F90), x + 1, turned about y by the angle (FUN_00244F20) into +0x300; +0x30C = +0x9CC ·
  the scale. Draw FUN_001C2278: the matrix's 3 × 3 × +0x9CC, its y offset 3 · +0x44 · +0x9C4, all 12 × the scale, then
  under the object's matrix (FUN_0023E2B8); the sprite drawer FUN_0052CD60(1, +0x300, +0x700, +0x780, 64) (VU1 program
  21, vu1.md: half-size w, RGB halved).
- **Flare** (+0x54, 0x1C bytes: +0 intensity, +4 texture `fx_hlight_glow`, +8.. the point, +0x14 half-size, +0x18 the
  object): FUN_001C1830 sets the point's y to 6 · +0x44, × the scale (x and z stay 0), and the intensity ramp above,
  +0x14 = 50 · intensity · scale. FUN_001C1190 puts the point under the object's matrix and draws a strip along the
  camera rows r (0x70000610) and u (0x70000620) of half-size +0x14: P + r − u, P + r + u, P − r − u, P − r + u, UVs
  (0, 0), (0, 1), (1, 0), (1, 1), colour 0x3F7F7F with alpha (int(intensity · 255) + 1) >> 1, FUN_0052ECB8(2, 0x80)
  additive. Nothing else reads the object: flag 4's "light" is this flare alone (no light list).
- **Sound**: one shared voice DAT_006145F4 (FUN_001C2B28: FUN_0044B008, the props' positional class, volume 1, rolloff
  2, near / far 50 / 250 m) on `common.txt` entry 11 `kAudSfx_Explosion` (DAT_006B50C0 + 0x2C, FUN_00204878's "%s:%s"
  with the HUD bank DAT_006B5178: `Hud_MC3:EXPLOSION`); FUN_001C2430 moves it to the matrix origin (FUN_0044BD40),
  puts it in group 5 `Impacts` (DAT_00619318 + 0x24) and plays it (vt+0x10 FUN_0044B1B0), for every explosion started
  (the gas pumps' and Roar's).
- **Flag 8** FUN_001C0698 (Roar's shockwave, +0x5C; traced 2026-12-14). The 0x50-byte sub-object (FUN_001C0478
  does nothing) holds → the pool object at +0x10 and its own copy of the start matrix at +0x20..+0x4C (FUN_001C2430:
  rows x +0x20, y +0x2C, z +0x38, origin +0x44); its update FUN_001C0690 is empty. Set up once by FUN_001C04C8 (race
  load): the model `$/fx/fx_shockwave_roar_2` (DAT_006145A8; `pTorus1.mesh`, centre (0, 0.4995, 0), radius 1.5, one
  shader `roar_shockwave.shadert` on `fx_roar_shockwave_pattern`: two passes, `lighting none`, alpha blend normal,
  `depthfunc closerequal`, `depthwrite 0`, `texcombine modulate`, U slid by `slides waveform 0.15 linear 1.0` and
  `−0.15`), the texture `fx_smoke_particle` (DAT_006145B8, FUN_00521ED0), the ptx `tune/vehicle/roarPtx` (DAT_006145B0,
  FUN_001EFC68; FUN_001EFAB8(ptx, texture, 1, 1), +0x4D = 0) and its emitter (DAT_006145B4 = FUN_001D9A20(the library
  DAT_00614704, ptx, 128 particles)). With u = the object's +0x44 (its clock, rate 3 for Roar, so 3 · seconds):
  - **Smoke** while u < 2: n = int(30u · 2π · 0.25 · 0.1) particles a frame (in the draw). With an owner (+0x30) the
    emitter's system velocity +0x28..+0x30 = owner +4 → +0x68 → +0xC → +0x40..+0x48. Each particle: a = (2r − 1) ·
    π/4 (r = ((seed DAT_006D5558 = seed · 0x343FD + 0x269EC3) >> 16 & 0x7FFF) / 32768), R = FUN_0023F578(a, axis
    = the object's y row +0x0C) a rotation about the car's up axis, the emitter's position +0x1C = (−z row) · R · 30u
    + the object's origin +0x24, then the emitter's vt+0x18(1) spawns one: a front quarter (±45° about the
    forward −z) of a ring of radius 30u.
  - **Ring** while u / +0x40 < 1 (u < 5, 1.67 s for Roar): the matrix rows x = unit(z × up) · 30u, y = up · (4 +
    10u), z = unit(up × x) · 30u (the z
    row flattened) with z the sub-object's z row +0x38 and up (0, 1, 0), at the object's origin + (0,
    0.5, 0); colour 0xFFFFFF with alpha (((int)((1 − u / 5) · 0.25 · 255) & 0xFF) + 1) >> 1 (DAT_70000080);
    FUN_002A68F0 / FUN_002A69E0 and PTR_FUN_00615D08 load a light rig (direction (0, −1, 0), unused by `lighting
    none`); VU1 words 0x33 = DAT_006145AC (−0.002), 0x34 = (0, 1, 0, 0), sixteen zeroed light quads at 0x318.. and 0x35
    = (0.4, 0.2, 0.5, 1.0) (FUN_002F4250, FUN_002F42E0, FUN_003B5FF0); then the model's vt+0x20(0, matrix, 0, 0, 0,
    0). The camera-facing matrix built first (the camera's inverse, rows × 15u, at the origin + 0.5 y, z row negated
    when DAT_006145A4 = 0; it is 1) gives only the origin.

Ported: each pool object's fireball sprites, flare (`Explosions::draws`) and flag 8's ring
(`Explosion::shockwave_ring`: the exported `fx_shockwave_roar_2.glb`, two passes with U slid by ±0.15 a second) in
their own layers, object by object, without fog (2026-12-20; before, one shared fogged layer each), between the snow
and the sparks; the sound (`GameAudio::play_explosion`) and the smoke (`shockwave_smoke_count` / `shockwave_smoke_at`,
the `roarPtx` emitter on `fx_smoke_particle`), spawned once per local player's view since the draw runs in each
(FUN_0051A4C8 → FUN_005116C0), each spawn's angle draw followed by the emitter's own draws on the shared seed (the loop
at 0x1C0B70; before 2026-12-21 the port drew all the angles first). Roar's update FUN_00510500 copies the car's matrix
to its object while Roar is active, so the ring follows the car.

**The smoke while paused (traced and ported 2026-12-21, `SmokeDraws`).** The draw runs every frame: FUN_001A2998 calls
the views' draw FUN_0051A4C8 at 0x1A2AF4 whenever the player list DAT_0061B1E0 exists, with no test of the pause
(DAT_00619958 +9 gates only FUN_00528BD8 / FUN_001DCCF8 at 0x1A2A88), and FUN_005116C0 skips FUN_001C2D10 at 0x511CD8 only in the front
end (DAT_00619958 +4 = 7). The update stops (App_UpdateWorld leaves at 0x1A387C), so the objects' clocks, the
particle library's update and the sparks stand still while each paused draw adds int(30u · π/20) particles a view at
the unchanged u, until the 128-particle emitter is full, and advances the shared seed. The port spawns an updated
frame's smoke in its tick right after the objects' update (the game's draw follows that frame's update) and, in a draw
with no tick since the last (the pause menu, a held replay, the editor's pause), spawns them in the draw after the
frame's particle sprites are built, so they first show in the next frame as the library's draw (0x511C74) precedes the
explosions' (0x511CE0). Verified by `roar_smoke_paused_draws` and the unchanged goldens (their shots tick before one
draw, which adds nothing).

**The smoke's stale translation (traced 2026-12-21, read live 2026-12-22).** FUN_0023F578 fills only the 3 × 3 at sp+0xE0, and
the loop reads its fourth row sp+0x104..0x10C as the translation (0x1C0C58..0x1C0C68), × 30u. Nothing in FUN_001C0698
writes those words (its callees' frames lie below it; the buffers it passes out are sp+0, +0x30, +0x70, +0xA0, +0xE0
and +0x110.. upwards), so every spawn of one call shares the value the stack held on entry: the absolute address
FUN_005116C0's sp − 0x14C..−0x144 (FUN_001C2D10's frame 0x20, FUN_001C2700's 0x10). The last writer there in the frame
depends on the running game, by a may-write scan of every static callee (scratch tool, the exe's stores relative to
each entry sp):
- an earlier pool object of the same view with flag 4: FUN_001C1190 stores its flare's floats at its sp+0x1D4..0x1DC
  (0x1C139C / 0x1C13A0 / 0x1C1370);
- else in FUN_005116C0 before 0x511CE0, latest first: the splashes FUN_00568BF0 and the rain FUN_00564DF0 (only with
  rain, weather.md; their GS packet helpers' register spills); the particle library's draw FUN_001D9558, whose
  emitters' vt+0xC FUN_001F5470 reaches the slot through the GS packet helpers' register spills (FUN_00527868 /
  FUN_00526E60 / FUN_005268F8 `sd s2` / `sd s3`), the roarPtx emitter's own draw among them once it has particles;
  the unknown callbacks behind FUN_00452460 (0x4524C4) and FUN_00526D00 (0x526D3C); the list DAT_00714230
  (count DAT_00618A64) of FUN_00401988, whose FUN_00400330 stores a live entry's point (+8..+0x10) at its sp+0x54..0x5C
  only when the entry's byte +4 is set; the glow lists' FUN_00252520, which stores the pointers manager + 0x34 / + 0x3C
  / + 0x44 at its sp+0x284..0x28C unless the manager's byte +0x120 is clear (0x252584): as floats those are denormal
  or below 1e-37, so after it alone the offset is 0 to the FPU;
- a second local view sees the first view's leftovers instead.
Read in the running game (2026-12-22, PCSX2, a hook at 0x1C0C70 storing the three words, about 69 reads a use of
Roar): dry, 9 uses in two races, parked and driving: 0 or denormals, which the FPU takes as 0; in the rain (a San Diego
race loaded with the session weather +8 held at 2, the rain object DAT_00623088 built and drawn), 5 uses, parked and
driving: 0. After the gas pump of "Compared with the PS2" exploded (its flags 7 object alive), 2 uses: (0.95, 0.30, 0)
and moving with the camera, equal to the chase camera's up axis as (up.y, up.z, 0): FUN_001C1190's sp+0x1D4 / +0x1D8 /
+0x1DC are its billboard matrix's second row's y, z and w (0x70000610 +0x14..+0x1C). So the smoke moves by up.y · 30u
along the world's x and up.z · 30u along y while a flare is drawn before it. Ported (`explosion::stale_translation`):
that after an object with flag 4 of the same view, else 0. A second view runs the same draws before its own, so it is
taken to do the same (inferred, not sampled).

**Jolt (traced 2026-12-13).** JoltThreshold (vehDamage +0x24) has one reader, the contact callback FUN_002D2CC8
(0x2D3134..0x2D3248), after the scrape and before the response: with s = |summed impulse| (FUN_004A3B30) × 0.33333
and J = Jolt + (100 − Jolt) · clamp((car speed +0xB0 − 5) / 25, 0, 1) (the 350Z: 6000 standing, 100 from 30 m/s),
s > J shakes a camera when the other instance is a racer's car (archetype type flags & 0xC, 0x2D2E88..0x2D2EBC: the
index is the other owner's +0x5D, with 0x80 when its flag is 4, the AI's) that is a player (no 0x80):
FUN_00514528(index) (FUN_0051A050 on the player list DAT_0061B1E0) gives that player; with its +0x6C object present,
that object's byte +0x51 = 1 and the game state DAT_006199F0 +4 ≠ 3 (the replay), FUN_005145E8(duration, amplitude) with
t = clamp((s − J) / 20000, 0, 1), duration = lerp(ImpactShakeDurationMin +0x1C, ImpactShakeDurationMax +0x24, t)
and amplitude = lerp(ImpactShakeAmplitudeMin +0x18, ImpactShakeAmplitudeMax +0x20, t) from the shaken player's
vehCamShake (owner +0x4C root +0x30; the field registration FUN_002E3F30 names +0x0C..+0x24; the 350Z 0.4..0.8 s,
0.2..0.4). Every racer runs FUN_002D2CC8: the player set-up (0x50C1D8) builds the damage base class (vtable 0x6277C8,
callback +0x14 FUN_002D2CC8), the AI set-up (0x416904) the derived class (constructor 0x41C3B0, vtable 0x631658),
whose callback FUN_0041C420 calls FUN_002D2CC8 and then FUN_004A3B30. So an AI car (or another local player) hitting
a player's car hard enough shakes that player's camera; the player's own hits on AI cars never do (index | 0x80).
The +0x6C object is the one whose update 0x515C80 (from 0x512058) drives the DrivingRumble, so +0x51 is the CamShake
option. Ported (`damage::jolt` / `jolt_shake`, `Car::jolts` for the player and every opponent, the shakes through
`Car::shake`; the values exported as `extras.mc3.impactShake`, `CarDefinition.ReadImpactShake`).

**Wipeout (traced 2026-12-13).** FUN_002D41E8's wipeout branch: an impact above WipeoutThreshold (+0x18) with the
new damage below MaxDamage runs it unless the damage object's byte +0x44 is set and the other instance (argument 5,
→ phInst +4 → archetype +0x10) carries type flag 4 or 8 (a racer's car: 8 the player's set-up 0x50C06C, 4 the
vehicle record set-up 0x416798; traffic sets 0x1000 at 0x22FE90); +0x44 is 1 from the base constructor (0x2D29FC)
and no other store to it was found, so racers' hits are excluded, except that a local player's (+0x5E clear)
two-wheeler hit above 1.8 × WipeoutThreshold always runs it. It sets the result's +8 (wipeout) = not a blast for a
two-wheeler (FUN_002C31D8) and, for any vehicle, the drag scale car +8 → +4 = the car tune's +0xD0 (FUN_002DCE90;
WD0, 1 in every car, which cancels a landing's WCC). FUN_002D49D8 then (no wreck, not in the finish mode bit 4)
records `gWIP` / `nWIP` (0x648D9F / 0x648DA4) for a local player, FUN_002DD890(car, 8), throws the rider (owner
+0x20 vt+0x18 along the summed impulse, y ≥ 0) and sets the delay +0x2C = WipeoutDelay (+0x2C). FUN_002DD890 for mode 8
stores +0x160 = the body velocity normalised when its length is over 1, else the negated velocity (0x2DDA30..);
with bit 2 already set the mode-2 rule runs instead. The vehicle update FUN_002C35F8 also enters mode 8 outside
every mode (car vt+0x34 = 0x5BE2E0: +0x15C == 0) for a two-wheeler with damage +0x24 below MaxDamage, lying over
(owner +0x18 up y < 0.1) and on the ground (car vt+0x38 = 0x5BE2F0, the airtime +0x154, ≤ 0): the rider thrown
(vt+0x18(0)) and the delay = WipeoutDelay. In mode 8 (not 2), once the delay has run out: FUN_002DD860(car, 8), the
rider reset (vt+0x0C), the position watch (+0x24 vt+0x14), the arcade reset (+0x28 vt+0x10), owner +0x5C = 1,
owner +0x48 FUN_002E1A88, for the player the look-back warper (FUN_0051C150) and the ability reset keeping its
charges (+0xF4) and the camera calls (+0x6C FUN_005173C0, +0x90 FUN_001C6C08), then the body rebuilt upright from
+0x160 and placed on the ground (FUN_002DD6E8; no fluid check, no repair, no engine or car reset) and the drag
scale = 1. The inputs in mode 8: vehicle-arcade.md. Ported (`Health::respond`'s `Blow` / `Response`,
`Car::collide`, `Car::update_wipeout`, `Car::wipeout`; the stuck watch's reset, "Stuck watch" below), without the
rider (V-09) and the stats (X-13); bikes do not load in the port yet, so it is exercised by tests only.

The `g…` / `n…` keys are game statistics: the recorder DAT_00619DF8 (4 bytes, vtable 0x623880, built by 0x1A7D08 /
FUN_001A7D80) takes a record from FUN_004BF040(record, key, mode, value 1); its add method (vt+0x24, FUN_001A8190)
keeps `n` keys only in network play (DAT_00619B00 = 3 or FUN_004B7218) with at least two racers, `g` keys outside
game modes 3..5 (or when FUN_004BEC38 matches 0x6387BF), `o` keys only online, and combines by the record's mode
(bits 3..5): 0 adds (FUN_004BF228), 1 keeps the smaller and 2 the larger (FUN_004BF188; a key missing from the
table at DAT_00619E00 +0xC +0xAC8, FUN_001A7E20, is simply stored), 3 replaces and 4 stores only a missing key
(FUN_004BF1E8). The wreck records use mode 0 with the integer value 1, so they count wrecks. The two-wheel distance (`gm2W` / `nm2W`,
vehicle-arcade.md) uses the same recorder. The recorder is ported (`stats::Stats`: the sorted table, the
key packing, the filters for an offline single-player session and the five modes); FUN_00513718 is true offline. It
records `gAGH` (Agro's strike push, 0x2C52B8) and `gHTR` (a player contact with an undamaged traffic car, 0x228150);
the other record sites (wrecks, wipeouts, hops, nitro, burnouts, slipstream, prop hits, two-wheel distance and the
float stats) are recorded once their results are read by the career (X-13). The per-frame FUN_002D4E40 applies a pending forced wreck (+0x45: a result with
+8 / +9 set), counts +0x1C and the delay +0x2C down by the real frame time (DAT_00618E54) and, when the delay runs out,
clears +0x46; it then runs the window check FUN_002C7648. What the modes do (FUN_002DDBD8, after the controller's inputs; vehicle-arcade.md
"Inputs traced later"): mode 2 (wreck) forces brake +0x74 = 1, throttle +0x70 = 0, handbrake +0x78 = 0 and steer
+0x6C = +0x17C; mode 8 (wipeout) throttle 0, brake 0.5, handbrake 0 and steer eased at 5/s (game step) towards a
clamped ±1 value read through car +0x68 → +0xC +0x54. With either mode the car tune's +0xD0 (when below 1) is copied
to car +8 → +4, and while that is ≥ 1 the steering assist FUN_002DF958 is skipped. Entering mode 2, FUN_002DD890 stores +0x17C = −1 when the steer +0x6C is
negative, else 1, and car +0x160 = the body velocity normalised when its length is over 1, else the negated z row of
the car matrix (the forward). **Recovery** (the vehicle update FUN_002C35F8, vehicle-physics.md): in mode 2, once
the delay +0x2C has run out, FUN_002DD860 clears modes 2 | 8, the damage object's vt+0x0C (FUN_002D2A68) resets it
(damage +0x24 / +0x28 = 0, FUN_002C7570 / FUN_002C7538: every zone's dent and scratch to 0, the drawn and window
flags cleared, so the car looks new; +0x2C, +0x46.. cleared, +0x10 / +0x14 / +0x18 = 1) and the effect, audio and
other sub-objects reset; unless the car is in fluid (FUN_00263588) its body is rebuilt upright at the same position,
x = unit(car +0x160 × up), z = x × up, and placed on the ground (FUN_002DD6E8 → FUN_002DD2B8). Then the drag
scale (car +8 → +4) = 1, the car reset FUN_002DC140 (the mode word +0x15C cleared, so start-line and finish modes
too; its sub-objects reset; +0x16C kept), the nitro reset FUN_002DA428 with the charge count +0x12 kept, the
slipstream (+0x184), hydraulics (+0x188) and +0x18C / owner +0x48 resets, and for the player the look-back warper
(player +0x284, FUN_0051C150) and the ability component (+0xEC, FUN_00510200). In fluid the car is not righted:
outside network play with one local player (and further conditions on the race and player) the game state is set
to 1 and FUN_003460A0 runs, else FUN_0025D978(car) puts it back at its reset point, car +0x80 (a player's last
respawn checkpoint, an AI racer's route: opponent-ai.md "Reset point"; else the start grid); the stat `gDIP` (0x64819D) is recorded. Ported in
`Car::update_wreck` (the engine, arcade, nitro and `CarSim::car_reset` parts; the resets of objects the port lacks are noted with their items, GU-64: the
stuck watch owner +0x24 is ported ("Stuck watch" below), the powerup holder owner +0x44 G-10, the rider V-09, owner +0x48 (abilities.md "Zone handling"), the player's
camera X-17). So a wreck holds the
car braking for DamageOutDelay, then repairs and rights it where it stopped. FUN_002DD6E8 passes the body matrix
(body +0x60), so the placement point is its position +0x84 (the port's centre of mass). +0x46 is set by the explode
result above.

**A hit** (FUN_002C7958, zone k, amounts a, b): a ×= 0.5, b ×= 0.35; zone k gains (a, b); for k in 9..12 both are
then scaled by 0x6160F0 / 0x6160F4 (0.5, 0.5); the neighbours gain a fraction (clamped to 1 like every add):

| hit | neighbours (factor; † dent only) |
|---|---|
| 0 | 2 ×0.4, 1 ×0.75 |
| 1 | 3 ×0.4, 0 ×0.75 |
| 6 | 7 ×0.6, 4 ×0.4, 8 / 13 / 14 ×0.2 |
| 7 | 6 / 8 ×0.6, 13 / 14 / 15 ×0.2 |
| 8 | 7 ×0.6, 5 ×0.4, 6 / 14 / 15 ×0.2 |
| 9 | 2 ×0.33†, 10 ×0.6, 11 ×0.4, 12 ×0.2 |
| 10 | 3 ×0.33†, 9 ×0.6, 12 ×0.4, 11 ×0.2 |
| 11 | 4 ×0.33†, 9 ×0.6, 13 / 14 ×0.4, 10 / 12 / 15 ×0.2 |
| 12 | 5 ×0.33†, 10 ×0.6, 15 / 14 ×0.4, 9 / 11 / 13 ×0.2 |
| 14 | 7 ×0.2†, 6 / 8 ×0.1†, 13 / 15 ×0.6 |

Then zones 2..5 keep a dent of at least 0x6160F8 (0.4) × that of zones 9..12, and zone k is queued to draw when its
scratch reaches 0.75 and it is not drawn yet. A car without zones queues entry 0 instead.

**Windows** (FUN_002C7648 → FUN_002C7600 / FUN_002C78F8): window r is queued to break when the dents of the zones in
row r of 0x616190 — {0 1 9 10}, {1 3 5 10 12 15}, {0 2 4 9 11 13}, {13 14 15 6 7 8}, {}, {} — sum to more than 3.
A queued break (+0x31F4 + r) is applied by FUN_002C8C70, the last step of FUN_002C87E0, for **window 0 only** (+0x31E4):
the others stay queued for good (seen live: +0x31F5..+0x31F7 left at 1 on racing cars). So a car's glass breaks once, when
zones 0, 1, 9 and 10 have taken more than 3 between them, and all its windows change together.
The car update FUN_002FC880 sets the window shader parameters from +0x13A0 / +0x13B0 when no window is broken and a
fixed set when one is (vu1.md "A car's windows"). Ported 2026-12-22: `DamageState::apply_windows`, `Windows`.

**Full damage**: FUN_002C7770 hits every undrawn zone of group +0x1824 with (1, 1), FUN_002C7818 every group; the
groups at 0x616100 are {0 1}, {1 3 5 8}, {0 2 4 6}, {6 7 8 13 14 15}, {9 10 11 12 14}, {}.

**Drawing** (FUN_002C8858, from the car update FUN_002C87E0): for each queued zone, the texels inside every
sub-zone's UV rectangle (u0·W .. (u1 + 0.5/W)·W, likewise v) are copied from the **damaged vinyl** into the car's
**vinyl texture** (+0x1808, locked through its vtable +0x60 / +0x64); a car without zones copies the whole texture.
The zone is then marked drawn. When +0x1223 or +0x1224 is set the queued zones are marked drawn without copying.
Exact rectangle (traced 2026-12-13): a zone record (0xAC bytes from +0x1834) is its sub-zone count and up to six
7-word sub-zones (normal, then u0 v0 u1 v1 at record +0x10..+0x1C); per sub-zone the columns are (int)(W·u0) onward,
(int)(W·(u1 + 0.5/W) − W·u0) of them, and the rows (int)(W·v0) onward (v0 is scaled by the width, not the height),
(int)(H·(v1 + 0.5/H) − H·v0) of them, both images indexed with the locked row stride. Without a loaded damaged
stream (FUN_003B2708 returns 0) the zone stays queued. The car update FUN_002C87E0 runs FUN_002CA498 (the clean
vinyl, only while +0x3212 is set: the reset FUN_002C7570 sets it, so a repair restores the clean vinyl),
FUN_002CA068, the logos, the plate and then this copy. +0x1223 is FUN_002C55A0's argument 7 (also forced on, with
+0x1221, by its cop arguments 8 / 9): FUN_004B2188, the bike classes 5, 6, 7, 10, in both the player's vehicle
setups (FUN_0050B708 / FUN_0050B920) and the racers' (FUN_00416250); it also halves the resource's images to 128
square. So bikes and cops never draw damage into their vinyl. Ported: `mc3_assets::vinyl::copy_damage`,
`DamageState::draw_vinyl` from `Car::update`, the draw uploading the vinyl texture when it changed.

The textures: DAT_006160CC is the root object of `$/resources/vehicle/decal.pck` (`decal_g.pck` in game mode 5),
loaded by FUN_002CADB0 with the other shared vehicle packs (`exhaust`, `tire`, `brake`, `rim`, `rider`,
`shared_tex`). Root +0x0C and +0x08 are two parallel tables of 2,569 (0xA09) vinyl records, indexed by the car's
vinyl (+0x1204, set by FUN_002C7518 from the car's customisation; +0x1228 replaces it when +0x1224, the cop flag, is
set: `vnyl_stock_tokyo_cop_01_small` / `vnyl_stock_sdcop_01_small` looked up by name, else 1416 / 2563 / 0).
Record +4 → texture, +0x20 its image (+4 palette object with 256 RGBA entries at +8, +0xC texels).
- +0x0C, the clean vinyl: FUN_002CA498 streams it in (FUN_002CB7C0), keeps its palette at car +0x13E0, writes it
  with alpha cleared into the vinyl texture's CLUT and decodes the texels into it (FUN_003B2890); FUN_002CA068
  then recolours that CLUT from the car's vinyl colours (+0x13C0.., or the record's own +0x10.. when +0x1208).
- +0x08, the damaged vinyl (streamed by FUN_003B2708): the source of the zone copy above, so damage swaps the vinyl's
  texel indices for the damaged variant's inside the hit zones, keeping the recoloured palette.

**Stuck watch (vehStuck; traced and ported 2026-12-14, `carsim::stuck`).** Owner +0x24 is not a damage object
but an unstick assist: a 0x38-byte object of class 0x628210 (base FUN_0059EF10, constructor FUN_0030DF08; vtable
+0x0C init FUN_0059EFA0, +0x10 update FUN_0030DFE8, +0x14 reset FUN_0030DF78, +0x18 start FUN_0030DFB0). Only the
player set-up (slot 0x50C218 of vtable 0x634A00) builds it, with FUN_0030DF40(watch, car = owner +4, driver = owner
+0 → +0x30, tune = set-up +0x4C → +0x14): +0x28 the car, +0x24 the rigid body (car +0x68 → +0xC: rows +0x60..,
position +0x84), +0x1C / +0x20 = PosThresh² / MoveThresh² (FUN_0059EFD0). The AI set-up has no such slot, so AI
cars have none (owner +0x24 = 0). Its tune is the pack's `vehStuck` (root +0x14, tag 0x7A25C8; registration
FUN_0030EB30 over FUN_0059F848): +0x0C `TimeThresh`, +0x10 `PosThresh`, +0x14 `MoveThresh`, +0x18 `Turn`,
+0x1C `Rotation`, +0x20 `Translation`, +0x24 `TimeFlipThresh`, +0x28 `StuckMinDropRetriggerTime`; 66 of the 94
packs hold 0.3 / 3.5 / 5 / 1.05 / 0 / 0.3 / 0.3 / 5, the rest differ in the radii, `Turn` and `Translation`
(exported as `Stuck` in `<vp>.physics.json`). The vehicle manager adds every owner's +0x24 to its list +0x54
(0x59B734) and its update FUN_0059BE80 steps that list (vt+0x10) after the arcade controllers' list +0x5C and before
the vibration list +0x6C; its reset FUN_0059BAD8, the owner reset FUN_0059AE78 and the wreck and wipeout recoveries
(0x2C37D0 / 0x2C3CE4) call the reset: time +0x0C and state +0x2C = 0 (FUN_0059EF90), retrigger time +0x34 = 0.
- **Start**: the contact callback FUN_002D2CC8's head (0x2D2D48..0x2D2DD8, after the MaxDamage return): when the
  other instance's level index (u16 +8) is 0xFFFF or its level state (DAT_00619EEC +0x20 [index]) is neither 1 nor 5
  (the city and the static or inactive objects), vt+0x18: in state 0 the body position +0x84 is latched (+0x10..+0x18)
  and the state set to 1.
- **Update** (dt = the game step DAT_00618E20; verified against the disassembly 0x30E038..0x30E768): the retrigger time
  counts down while positive; d² = |latched − body position|²; "driving" (FUN_0059F030) = gear (car +0x14 → +0x14)
  other than neutral (1) and throttle +0x70 > 0. Outside state 2, d² > MoveThresh² resets time and state. State 1:
  time += dt; then (A) d² ≤ PosThresh², time ≥ TimeThresh, driving and a wheel on the ground (FUN_0025F918, wheel
  +0x171) → state 2; (B) d² ≤ PosThresh², time ≥ TimeFlipThresh, body up row y (+0x70) < 0.5, `Translation` or
  `Rotation` non-zero and the retrigger time ≤ 0 → state 4; else, once time has reached both TimeFlipThresh and
  TimeThresh, time and state 0. State 4, not in the wipeout (car +0x15C bit 3): the **drop**: x = unit(up × the body's
  z row), y = up, z = x × up; p = the body position pushed out by FUN_0030E788, which runs the level's sphere test
  (vt+0x68 FUN_004E8408, the deepest hit, depth > −0.1, the car's own instance owner +0x18 skipped) three times from
  p: radius 2, type mask 0x1000, the active and inactive lists (6) — the traffic cars, whose packed archetypes are all
  typed 0x1280; radius 2, type 0x10, the static list (1) — the props (0x810 / 0x910); radius 1, type 0x800, static —
  the city (0x900) and the props; each hit moves p by depth along its normal, a downward normal first flattened to the
  horizontal and renormalised ((1, 0, 0) when |xz|² ≤ 1e-5). Then p.y += `Translation`, a gear above neutral → first
  (FUN_002674F0(trans, 2)), FUN_004DAD30 zeroes the body's momenta and velocities, FUN_004DAA88 sets the matrix as the
  instance's (the body point then at p + R·ModelOffset, FUN_004DA8C0), the reset, and the retrigger time =
  `StuckMinDropRetriggerTime`. `Rotation` is only tested, never applied. State 2, the **turn**: leaving MoveThresh,
  no longer driving or the handbrake (+0x78) on resets; else f = driver +0x18 (the controller's smoothed steer, + right)
  × `Turn`, negated in reverse (gear 0), and the body rows are turned about the world up (0x6BBC40) by −f · dt
  (FUN_0023F088 → FUN_0023F578 / FUN_0023F7B8, M = M × R, position +0x84 kept), so pushing into a wall with the
  steering held turns the car on the spot. State 3 is the base class's (FUN_0059F068) and never entered here.
- Port: `Car::player_setup` builds it for every local player's car, `Car::collide` starts it against a body that is
  not dynamic (below), `Car::update_stuck` steps it once a frame on the game step before the vibration and applies the turn
  (about the centre of mass) and the drop (the traffic probe takes the traffic bodies from `TrafficBodies::handles_typed`
  (0x1000), the static probes the props' and the city's groups).
- "Not active" is "not dynamic" in the port: the state byte is 0 for a static record (FUN_004E3918), 2 for an inactive
  one (FUN_004E39C8, FUN_004E2E20's +0x50 records), 1 for an active one and 5 for one activated while the level is
  updating (+9 set; FUN_004E29B0 writes both), 6 for a free slot (FUN_004E2148). The pair handler activates a struck
  object before it calls the callbacks, so a prop or traffic car knocked loose is already active there; the port's
  `activate` likewise makes the body dynamic and runs the step again before `Car::collide`, and a settled prop or a
  released traffic car is fixed or kinematic again.
- **The sphere test per bound** (traced 2026-12-20, `World::sphere_contact_with`, also the cameras'). FUN_004E8408
  takes the centre into each object's frame, runs the bound's vt+0x70 and keeps the greatest depth (+0x20, from −0.1:
  a touch of depth 0 counts, and moves nothing). Box FUN_00473040 and capsule FUN_0047B6F0: the exact contact (a
  centre inside the box leaves by the nearest face). Composite FUN_004778E8: the deepest child. Polygon bounds (type 3,
  and the city's types 9 and 10; FUN_004922E8 / FUN_004810E0 → FUN_0048B9C8): one test per polygon, FUN_002390A8, and
  the hit with the least |depth − r|, i.e. the polygon nearest the centre. A polygon is one-sided: over its face the
  normal is the polygon's and the depth r − d, d the signed plane distance, so a centre up to r behind it is pushed out
  through the front; beside an edge it counts only from the front; past a corner the direction is from the corner.
  The port tests the triangle colliders this way (a split quad put together again, a bound's surfaces as one bound).
- **The 18-wheelers.** A physical one is not met by the 0x1000 probe: its cab and trailer swap to the trailer object's
  own archetypes (+0xC8 / +0x108, FUN_00217F00 / FUN_00218380 → FUN_004DEF50), which FUN_004D8F48 → FUN_004D8A70
  builds with the default type flags (DAT_00619ED4 = 1) and nothing types later. Static on the road it has the packed
  0x1280. Ported in `TrafficBodies::handles_typed`.
- Differences kept: the port's frame length varies (PC), so the watch steps once per frame on that frame's game time,
  as the game's manager does once per update; and a body z row exactly along world up, which gives the game a
  degenerate matrix (x = 0), keeps the car's rotation.

**Deformation (traced 2026-12-02).** The player car's draw FUN_002FD2E8 uploads VU mem 792..807 (vu1.md, program 13):
entry k = (0, 0, 1, min(dent_k · 1.25, 1) / 255) for zone k (dent from FUN_002C7730). The carpaint program adds each
vertex's morph offset (input +86) × the `.w` of entry (input +128.w & 0xF) to its position, so every vertex carries
its damage zone and a dent vector, and the body deforms in proportion to the zone's dent. The offsets' scale and
the mesh streams that carry them (+86 / +128.w) are not yet exported (F-17). Export state (2026-12-02): `PckMesh`
decodes the `V4-8` stream at +128 as a vertex colour (bytes / 128, alpha forced to 1) and keeps the fourth byte (the
zone) only in `PckBatch.Flags`, which `ToMesh` drops; the engine's carpaint shader reads the vertex colour only for
its no-rig fallback and the vinyl alpha. Plan: carry the raw bytes as a `_DENT` vertex attribute (xyz = the dent
vector bytes, w = the zone byte) for carpaint parts, and in the engine add (xyz − 127.5) × min(dent_zone · 1.25, 1) /
255 to the position in model space before the instance transform, with a per-car 16-entry zone table uniform.
Ported (2026-12-02): the exporter writes `_DENT` (xyz = dent bytes, w = zone) and flags `specular2_dc` (program 10,
car windows and lights) materials `morph`; the engine morphs carpaint and those vertices in the vertex shader from
`Frame::car_dent` (min(dent·1.25, 1)/255 per zone), for the instances of the models marked with
`Renderer::set_model_dent`. FUN_002FD2E8 runs in every car's draw (FUN_002FD818 → FUN_002FD4A8 at 0x2FD7A4, for a
visible car, with the car's own render object +0x304 zones; corrected 2026-12-13), so each car deforms by its own
damage: the frame holds 16 tables, the player's in slot 0 and an opponent's in its id + 1. `--dent A` sets the
player's zones to A for checking; otherwise the zones' dents from `Car::collide` drive it (AI cars' damage is not
ported, so theirs stay 0).

The vinyl texture is 256 × 256 PSMT8 (128 × 128 when +0x1223, 8 × 8 when the car has no vinyl, +0x1221 = 0),
created by FUN_00523138 in the car constructor (0x2C5C3C / 0x2C5CE8). Not found in these functions: deformation and
detachable parts. MC3 has none: no exe string names one, and the race-time car packages (all 94 `vp_*.dat`) hold
only the shell, trunk and spoiler meshes on their bones, the suspension arms and axles, and the bikes' forks, swing
arms and handlebars; the dents are the only deformation. Traffic cars do not deform either (`ambient_body` is program 15, no morph stage); they
shed the `agro_chunk` parts instead (traffic.md "Loose parts").

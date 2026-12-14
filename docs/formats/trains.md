# Trains and trams

Detroit (People Mover), San Diego (trolley) and Tokyo (wharf line) have trains; Atlanta has none. The world loader
(FUN_0021A9F8) creates the train manager (0x28 bytes, FUN_0022EEE0) and loads `tune/city/<city>.train`
(FUN_0022F020), which first builds the tracks and loads the train types (FUN_00232270).

## Train types: `tune/city/<city>.traintype` (FUN_002323E0)

```
NumTrainTypes 1
TrainType
{
	"va_train_detroit"
}
```

Each type is a 0x100-byte record (FUN_0022FB28 / FUN_0022FC50): the vehicle `vehicle\<name>` (skeleton: up to three
bone matrices kept at +0x40), the name at +0xD0, and its `bound` object (+0x2C). Half the bound box's x and z
extents are stored at +0xF4 and +0xF0.
A `type: box` bound (Tokyo's train uses one) is read by FUN_0046D8A0 → FUN_0046DB00 as 8 vertices
centroid + corner[i] × size. The corner table 0x6D9138 is filled by the static initialiser at 0x475160 with
(±0.5, ±0.5, ±0.5) in the order +++, −++, −−+, +−+, ++−, −+−, −−−, +−−, so the box is centroid ± size / 2.

## Trains: `tune/city/<city>.train` (FUN_0022F020 → FUN_00232730)

```
NumTrains 1
Train
{
	NumTrainSegments 4
	TrackNumber 0
	TrainSegment
	{
		ModelType "va_train_detroit"
		Audio "TRAIN"
		AudioInnerRadius 20.0000
		AudioOuterRadius 110.0000
		HornAudio "TRAIN_HORN"
		HornAudioInnerRadius 20.0000
		HornAudioOuterRadius 110.0000
		ReverseDraw
	}
	...
	Properties
	{
		Position 501.4 7.1 344.3
		Speed 30.0f
	}
}
```

Keywords are read in this fixed order (FUN_00232878, FUN_002327C0). Inside a `TrainSegment` only `ModelType` is
required; each optional field is taken when the next token matches it (FUN_00434160), in the order shown.
`ModelType` names a train type (FUN_00232B58: matched against +0xD0). The audio fields go to the segment's sound
(FUN_00214680 / 147A0 / 147C8 / 14710 / 147F0 / 14818). `ReverseDraw` sets segment +0x70. The first and last
segments get +0x71 = 1. `Speed` reads like `atof` (`30.0f` = 30).

A train (0x34 bytes, FUN_00231840) holds its segments (0x80 bytes each, FUN_002133E8) and a track follower
(0x64 bytes, FUN_00233218).

## Tracks (FUN_00232CF8)

Tracks come from the road graph (roadgraph.md), not from the train files. For every road of kind 3 (railway) with
fewer than two linked roads, each of its edges whose start vertex begins a run (FUN_00232C58 / FUN_00503FD0: the
vertex has outgoing edges, and no edge of its first outgoing edge's road ends at it; with exactly one linked road,
the path from the edge must also reach that road, FUN_00232BF8) starts a track. The track follows the end
vertex's first outgoing edge until a dead end or back to the start edge (FUN_0022F700); point i's previous and
next points are i - 1 and i + 1 (16 bytes each: edge pointer, edge index, previous, next).

| City | Tracks (edges each) | Trains |
|---|---|---|
| detroit | 2 (65, 65) | 1 × 4 cars on track 0 |
| sd | 2 (44, 44) | 2 × 3 cars, tracks 0 and 1 |
| tokyo | 4 (19, 16, 16, 19) | 4 × 3 cars, tracks 0..3 |

`TrackNumber` indexes this list (FUN_002330F8).

## Placement (FUN_00231D98 → FUN_00233BB0)

`Position` is matched to the track: the point whose edge's straight segment is nearest (FUN_0022F8F0 with
FUN_005027E8: beyond an end, the horizontal distance to that end; along the segment, the horizontal distance to
the line; ± 10 m vertical tolerance, DAT_0061B17C; ties go to the later point), then the nearest curve parameter
on it (FUN_005021D8). Car 0 is placed there; each following car is placed `2 × half-length + 0.73` m
(FUN_00213BD0; half-length = segment +0x3C, half the z extent of the vehicle's bound box; 0.73 = DAT_006157A4)
further along the track, and a tail cursor `2 × half-length` past the last car.

A cursor (0x24 bytes) is the curve parameter t, dt per metre = 1 / edge length (+0x04), the curve coefficients
and the track point. Moving d metres adds `d / L` to t (FUN_00234118); past 1 (or below 0) it moves to the next
(previous) point, carrying the remainder over in metres; at the end of the track it clamps and reports it.

A race's `ControlledTrain` records claim the trains in order and its kind-12 trigger events place them again
(FUN_00231E48: the same placement with a direction and a speed; race.md "Controlled trains"; `CityTrains::force`).

## Movement (FUN_00231F70 per frame → FUN_002333C0)

Follower fields: speed +0x08, top speed +0x0C (20, then `Speed`), acceleration rate +0x10 (3 m/s²), current
acceleration +0x14, state +0x18, direction +0x1C (1 = towards the end of the track), braking target +0x20, braking
distance +0x2C (100 m), wait end time +0x30, wait time +0x34 (4 s). The clock is DAT_0070E524.

- **Running (1)**: speed += acceleration × 1/60 (a constant, DAT_00618E20), clamped to 0..top speed
  (FUN_00233D40); when the speed is at least 0.05 every cursor moves speed × 1/60 m (backwards when the direction
  is 0). When a car reaches the last edge in its direction, the end vertex of that edge (start vertex when going
  backwards) becomes the target and the state becomes **braking (2)**.
- **Braking (2)**: the lead car is the last car going forwards, the first going backwards. Within 100 m of the
  target the acceleration becomes `-v² / (2 (d - 1.5))` (stop 1.5 m short, DAT_00615864); within 3 m the state
  becomes **waiting (0)**: speed and acceleration 0, wait until now + 4 s.
- **Waiting (0)**: when the wait is over, if the lead car's track point has no neighbour in the current
  direction, the direction flips; state running (speed 0, acceleration = rate).
- A cursor running off the end of the track stops the train (speed 0, waiting).

After moving, each car's position is its cursor's point (FUN_002337B8) and its orientation has z = the direction
from the next car (the tail cursor for the last car) to this one, x horizontal, y = z × x (FUN_00233858 →
FUN_002410D8). Car models have their origin at the front and extend along -z.

`ReverseDraw` cars are drawn rotated 180° about y and moved back by twice the type's +0xF0 (the bound's full
length) so the model covers the same stretch of track (FUN_00213F88).

## Engine

`mc3_assets::train` (file parsing, bound boxes), `mc3::trains` (tracks, placement, movement, car matrices);
`mc3de setup` extracts the road graphs and train bounds and exports each train type as `<name>.glb`.

Velocity (FUN_00233AD8, each frame): every segment's collision instance (+0x24) gets +0x80 = −(its z row) · 1.2
(DAT_00615860) · speed (FUN_00214888), negated when the follower runs backwards (+0x1C clear); the segment's grid
object (vtable 0x624BA8) returns it from vt+0x10 (0x5BA490 → FUN_002148B0). Ported (`Trains::grid_objects`).

## Sounds

Each segment holds up to two 3-D voices (the class FUN_0044B008 builds, vtable 0x632858; traffic.md "Traffic
sounds" uses the same class): `Audio` → +0x2C (FUN_00214680) and `HornAudio` → +0x30 (FUN_00214710). Each setter
keeps a copy of the name (+0x34 / +0x38, FUN_004331D8), builds the voice for the bare name (which does not resolve:
the `.td` tables are keyed `<bank>:<name>`, FUN_004481C0 / FUN_004480C8), sets the radii 20 / 110 m (FUN_0044BC80),
flag 8 (+0x70, Doppler) and the sound manager's +0x30 group (FUN_0044A868), the one the traffic voices use, mix
group 8 `Traffic`. The voice keeps the class defaults: volume 1, pitch 1, rolloff 2 (DAT_00619348). The file's
`AudioInnerRadius` / `HornAudioInnerRadius` then call FUN_0044BC80 with the voice's current outer radius
(FUN_002147A0 / FUN_002147F0), the `…OuterRadius` keys with its current inner (FUN_002147C8 / FUN_00214818).
FUN_0044BC80: an outer below the inner sets the outer to 8 × the inner and leaves the inner; otherwise the inner
is at least 0.25.

Each placement (FUN_002138C8 from the train reset FUN_00231948 and from FUN_00231E48) runs FUN_00213900: the voices
are renamed (vt+0x28, FUN_00449EA8) to `%s:%s` (0x63FF6E) of FUN_00208448's bank, `Ambient_<city letter>` or
`Ambient_L` (FUN_00207C30, several local players), and the kept name. Every shipped segment names `TRAIN` and
`TRAIN_HORN`: in `Ambient_d` / `_s` / `_t` / `_L` sound 20 is one looping tone, sound 21 a sequenced loop (grains
with random gaps); both `.td` entries carry flag 1, so a silent voice keeps its sound alive.

Per frame, after the movement, FUN_00231FA0 runs FUN_00213C08 on every segment: each voice is put at the segment's
position (instance +0x34, FUN_0044BD40) and played (vt+0x10, FUN_0044B1B0) whenever its +0x6C is 1 (stopped or
never started). Every move (FUN_002335D0, also the placement's zero-length move) first runs FUN_00233A70, which
calls FUN_00214840(speed +0x08, segment) on each segment: DAT_006157A8 = speed and the `Audio` voice's pitch
(FUN_0044A6A8) = 0.5 + speed / 70 (DAT_006157AC / DAT_006157B0). The horn's pitch stays 1. A waiting train keeps
the last pitch. Ported (`CityTrains::voices`, `GameAudio::update_trains`).

Open: segment +0x71 (end cars), the rest of the per-frame segment call FUN_00213C08 (the object grid's vt+0x28,
FUN_002137B0, FUN_004FF8F0, FUN_00213CE0), collision with the player's car, and the train materials (GU-22).

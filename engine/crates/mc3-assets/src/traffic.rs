//! Traffic data (docs/formats/traffic.md): the per-vehicle tunes `tune/traffic/<va>.vehicle` (fields registered by
//! FUN_00221BC0), their lit windows `<va>.mcambientwindow` (FUN_00220F90) and the spawn weights
//! `tune/traffic/<city>/<city>_<time>.density` (FUN_00230DE8).

use crate::tune::Tune;
use anyhow::{bail, Context, Result};
use glam::Vec3;

/// A curve object of a sound block (`Volume` / `Pitch`): the axis ranges and up to four series of (x, y) points
/// (`Series<i> { X0 Y0 X1 Y1 … }`; unused series hold −1).
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub series: Vec<Vec<(f32, f32)>>,
}

/// A looping vehicle sound (`SoundDrive` +0x9C, `SoundWhoosh` +0xD8, `SoundMusic` +0x114, `SoundSqueal` +0x150).
#[derive(Clone, Debug, PartialEq)]
pub struct SoundBlock {
    pub name: String,
    pub flag: i32,
    pub min_velocity: f32,
    pub max_velocity: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub volume: Curve,
    pub pitch: Curve,
}

/// `tune/traffic/<va>.vehicle` (the `vehicle` tune; offsets in the game object in the field docs).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleTune {
    /// +0x68
    pub center_of_sim: f32,
    /// +0x6C
    pub center_of_gravity: f32,
    /// +0x70
    pub tire_grip: f32,
    /// +0x74 / +0x78 / +0x7C
    pub suspension_tension: f32,
    pub suspension_damping: f32,
    pub suspension_travel: f32,
    /// +0x80 / +0x84 / +0x88
    pub tire_tension: f32,
    pub tire_damping: f32,
    pub tire_stretch: f32,
    /// +0x8C
    pub speed_coeff: f32,
    /// +0x90
    pub impulse_limit: f32,
    /// +0x94 / +0x98
    pub collide_friction: f32,
    pub collide_elasticity: f32,
    /// +0x1F8
    pub draw_distance: f32,
    /// +0x1FC: 8 colour multipliers.
    pub body_color_tune: [Vec3; 8],
    pub sound_drive: SoundBlock,
    pub sound_whoosh: SoundBlock,
    pub sound_music: SoundBlock,
    /// +0x18C (written inside the `SoundMusic` block)
    pub sound_music_chance: f32,
    pub sound_squeal: SoundBlock,
    /// +0x190 .. +0x1BC
    pub horn_loop: String,
    pub horn_volume: f32,
    pub horn_inner_radius: f32,
    pub horn_outer_radius: f32,
    pub horn_rolloff: f32,
    /// +0x1C0 .. +0x1F4
    pub skid: String,
    pub skid_pitch_scale: f32,
    pub skid_pitch_min: f32,
    pub skid_pitch_max: f32,
    pub skid_volume_scale: f32,
    pub skid_volume_min: f32,
    pub skid_volume_max: f32,
    /// `ImpactSound`, the audImpact's data (+0x6AC).
    pub impact: Option<PoolImpact>,
}

/// An audImpact's data (its +0x04, as the car packs' and `impact.audimpact`; audio.md "Collision sounds"): +0x04
/// `ExplodeSound`, +0x24 `ScrapeSound` (inline, 0x20 bytes), +0x44 → three 0x34-byte tiers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolImpact {
    pub explode: String,
    pub scrape: String,
    pub tiers: Vec<PoolImpactTier>,
}

/// A tier: +0x00 `MinVolume`, +0x04 `MaxVolume`, +0x08 `MaxForce`, +0x0C / +0x10 `NearDistance` / `FarDistance`,
/// +0x14 `SoundName` (inline).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolImpactTier {
    pub name: String,
    pub min_volume: f32,
    pub max_volume: f32,
    pub max_force: f32,
    pub near: f32,
    pub far: f32,
}

fn num(t: &Tune, key: &str) -> Result<f32> {
    t.get(key).and_then(|v| v.first()).and_then(|s| s.trim_end_matches('f').parse().ok()).with_context(|| format!("missing or bad {key}"))
}

fn text(t: &Tune, key: &str) -> Result<String> {
    // An empty name is written `""`.
    Ok(t.get(key).and_then(|v| v.first()).with_context(|| format!("missing {key}"))?.trim_matches('"').to_owned())
}

fn curve(t: &Tune, prefix: &str) -> Result<Curve> {
    let mut series = Vec::new();
    for s in 0..4 {
        let mut points = Vec::new();
        for i in 0.. {
            let (Some(x), Some(y)) = (t.get(&format!("{prefix}.Series{s}.X{i}")), t.get(&format!("{prefix}.Series{s}.Y{i}"))) else { break };
            let x: f32 = x.first().and_then(|v| v.parse().ok()).with_context(|| format!("{prefix}.Series{s}.X{i}"))?;
            let y: f32 = y.first().and_then(|v| v.parse().ok()).with_context(|| format!("{prefix}.Series{s}.Y{i}"))?;
            points.push((x, y));
        }
        if points.is_empty() {
            break;
        }
        series.push(points);
    }
    Ok(Curve {
        min_x: num(t, &format!("{prefix}.MinX"))?,
        max_x: num(t, &format!("{prefix}.MaxX"))?,
        min_y: num(t, &format!("{prefix}.MinY"))?,
        max_y: num(t, &format!("{prefix}.MaxY"))?,
        series,
    })
}

fn sound(t: &Tune, block: &str) -> Result<SoundBlock> {
    Ok(SoundBlock {
        name: text(t, &format!("{block}.SoundName"))?,
        flag: num(t, &format!("{block}.Flag"))? as i32,
        min_velocity: num(t, &format!("{block}.MinVelocity"))?,
        max_velocity: num(t, &format!("{block}.MaxVelocity"))?,
        inner_radius: num(t, &format!("{block}.InnerRadius"))?,
        outer_radius: num(t, &format!("{block}.OuterRadius"))?,
        volume: curve(t, &format!("{block}.Volume"))?,
        pitch: curve(t, &format!("{block}.Pitch"))?,
    })
}

impl VehicleTune {
    pub fn parse(src: &str) -> Result<VehicleTune> {
        let t = Tune::parse(src);
        if t.kind != "vehicle" {
            bail!("not a vehicle tune ({})", t.kind);
        }
        let colours: Vec<f32> = t.get("BodyColorTune").context("missing BodyColorTune")?.iter().filter_map(|s| s.parse().ok()).collect();
        if colours.len() != 24 {
            bail!("BodyColorTune has {} values, expected 24", colours.len());
        }
        Ok(VehicleTune {
            center_of_sim: num(&t, "CenterOfSim")?,
            center_of_gravity: num(&t, "CenterOfGravity")?,
            tire_grip: num(&t, "TireGrip")?,
            suspension_tension: num(&t, "SuspensionTension")?,
            suspension_damping: num(&t, "SuspensionDamping")?,
            suspension_travel: num(&t, "SuspensionTravel")?,
            tire_tension: num(&t, "TireTension")?,
            tire_damping: num(&t, "TireDamping")?,
            tire_stretch: num(&t, "TireStretch")?,
            speed_coeff: num(&t, "SpeedCoeff")?,
            impulse_limit: num(&t, "ImpulseLimit")?,
            collide_friction: num(&t, "CollideFriction")?,
            collide_elasticity: num(&t, "CollideElasticity")?,
            // Absent in va_mailtruck_sh: the constructor (0x21ECC0) zeroes +0x1F8.
            draw_distance: t.f32("DrawDistance", 0.0),
            body_color_tune: std::array::from_fn(|i| Vec3::new(colours[3 * i], colours[3 * i + 1], colours[3 * i + 2])),
            sound_drive: sound(&t, "SoundDrive")?,
            sound_whoosh: sound(&t, "SoundWhoosh")?,
            sound_music: sound(&t, "SoundMusic")?,
            sound_music_chance: num(&t, "SoundMusic.SoundMusicChance")?,
            sound_squeal: sound(&t, "SoundSqueal")?,
            horn_loop: text(&t, "SoundHornLoop")?,
            horn_volume: num(&t, "SoundHornVolume")?,
            horn_inner_radius: num(&t, "SoundHornInnerRadius")?,
            horn_outer_radius: num(&t, "SoundHornOuterRadius")?,
            horn_rolloff: num(&t, "SoundHornRolloff")?,
            skid: text(&t, "SoundSkid")?,
            skid_pitch_scale: num(&t, "SoundSkidPitchScale")?,
            skid_pitch_min: num(&t, "SoundSkidPitchMin")?,
            skid_pitch_max: num(&t, "SoundSkidPitchMax")?,
            skid_volume_scale: num(&t, "SoundSkidVolumeScale")?,
            skid_volume_min: num(&t, "SoundSkidVolumeMin")?,
            skid_volume_max: num(&t, "SoundSkidVolumeMax")?,
            impact: impact(&t).ok(),
        })
    }

    /// The voices of a pool built at run time, which reads this file (FUN_0021F988 → FUN_0055F3D8); a packed pool holds
    /// the same values.
    pub fn pool_sounds(&self) -> PoolSounds {
        let curve = |c: &Curve| PackedCurve { lo: c.min_y, hi: c.max_y, segments: c.series.iter().filter_map(|s| segment(s)).collect() };
        let block = |b: &SoundBlock| PoolSoundBlock {
            name: b.name.clone(),
            flag: b.flag,
            min_velocity: b.min_velocity,
            max_velocity: b.max_velocity,
            inner_radius: b.inner_radius,
            outer_radius: b.outer_radius,
            volume: curve(&b.volume),
            pitch: curve(&b.pitch),
        };
        PoolSounds {
            drive: block(&self.sound_drive),
            whoosh: block(&self.sound_whoosh),
            music: block(&self.sound_music),
            squeal: block(&self.sound_squeal),
            music_chance: self.sound_music_chance,
            horn: self.horn_loop.clone(),
            horn_volume: self.horn_volume,
            horn_inner_radius: self.horn_inner_radius,
            horn_outer_radius: self.horn_outer_radius,
            horn_rolloff: self.horn_rolloff,
            skid: self.skid.clone(),
            skid_pitch_scale: self.skid_pitch_scale,
            skid_pitch_min: self.skid_pitch_min,
            skid_pitch_max: self.skid_pitch_max,
            skid_volume_scale: self.skid_volume_scale,
            skid_volume_min: self.skid_volume_min,
            skid_volume_max: self.skid_volume_max,
            impact: self.impact.clone(),
        }
    }
}

/// A curve's `SeriesK` as its packed segment: the quadratic through its three points; none for an unused one (−1).
fn segment(points: &[(f32, f32)]) -> Option<[f32; 9]> {
    let &[(x0, y0), (x1, y1), (x2, y2)] = points else { return None };
    if x0 < 0.0 {
        return None;
    }
    let d = (x0 - x1) * (x0 - x2) * (x1 - x2);
    if d == 0.0 {
        // Two points at one x: the packed pools hold zero coefficients.
        return Some([x0, y0, x1, y1, x2, y2, 0.0, 0.0, 0.0]);
    }
    let a = (x2 * (y1 - y0) + x1 * (y0 - y2) + x0 * (y2 - y1)) / d;
    let b = (x2 * x2 * (y0 - y1) + x1 * x1 * (y2 - y0) + x0 * x0 * (y1 - y2)) / d;
    let c = (x1 * x2 * (x1 - x2) * y0 + x2 * x0 * (x2 - x0) * y1 + x0 * x1 * (x0 - x1) * y2) / d;
    Some([x0, y0, x1, y1, x2, y2, a, b, c])
}

fn impact(t: &Tune) -> Result<PoolImpact> {
    let tier = |k: &str| -> Result<PoolImpactTier> {
        let n = |f: &str| num(t, &format!("ImpactSound.{k}.{f}"));
        Ok(PoolImpactTier { name: text(t, &format!("ImpactSound.{k}.SoundName"))?, min_volume: n("MinVolume")?, max_volume: n("MaxVolume")?, max_force: n("MaxForce")?, near: n("NearDistance")?, far: n("FarDistance")? })
    };
    Ok(PoolImpact { explode: text(t, "ImpactSound.ExplodeSound")?, scrape: text(t, "ImpactSound.ScrapeSound")?, tiers: vec![tier("Small")?, tier("Medium")?, tier("Large")?] })
}

/// A lit window quad of an ambient vehicle (`m_windows_<i>_*`, 0x60 bytes each in the array at +0x0C).
#[derive(Clone, Debug, PartialEq)]
pub struct AmbientWindowQuad {
    /// +0x40
    pub pos: Vec3,
    /// +0x00 / +0x04
    pub width: f32,
    pub height: f32,
    /// +0x4C: Euler angles (radians)
    pub rot: Vec3,
}

/// A chunk of an ambient vehicle's window set (`m_chunks_<i>_*`, 0x50 bytes each in the array at +0x10).
#[derive(Clone, Debug, PartialEq)]
pub struct AmbientWindowChunk {
    /// +0x48
    pub model_index: i32,
    /// +0x30 / +0x3C
    pub pos: Vec3,
    pub rot: Vec3,
}

/// `tune/traffic/<va>.mcambientwindow` (fields FUN_00220F90). Missing fields keep the constructor's values
/// (0x220DD0): no windows or chunks, `m_forceChunkColor` 0, `m_chunkColor` (1, 1, 1, 1), windows 1 × 1 at the
/// origin, chunks model 0 at the origin. Four slots each; only the first `m_numWindows` / `m_numChunks` are kept.
#[derive(Clone, Debug, PartialEq)]
pub struct AmbientWindows {
    pub windows: Vec<AmbientWindowQuad>,
    pub chunks: Vec<AmbientWindowChunk>,
    /// +0x14
    pub force_chunk_color: bool,
    /// +0x20
    pub chunk_color: [f32; 4],
}

impl AmbientWindows {
    pub fn parse(src: &str) -> Result<AmbientWindows> {
        let t = Tune::parse(src);
        if t.kind != "mcAmbientWindow" {
            bail!("not an mcAmbientWindow tune ({})", t.kind);
        }
        let count = |key: &str| (t.f32(key, 0.0) as i32).clamp(0, 4) as usize;
        let windows = (0..count("m_numWindows"))
            .map(|i| AmbientWindowQuad {
                pos: t.vec3(&format!("m_windows_{i}_pos"), Vec3::ZERO),
                width: t.f32(&format!("m_windows_{i}_width"), 1.0),
                height: t.f32(&format!("m_windows_{i}_height"), 1.0),
                rot: t.vec3(&format!("m_windows_{i}_rot"), Vec3::ZERO),
            })
            .collect();
        let chunks = (0..count("m_numChunks"))
            .map(|i| AmbientWindowChunk {
                model_index: t.f32(&format!("m_chunks_{i}_mdlidx"), 0.0) as i32,
                pos: t.vec3(&format!("m_chunks_{i}_pos"), Vec3::ZERO),
                rot: t.vec3(&format!("m_chunks_{i}_rot"), Vec3::ZERO),
            })
            .collect();
        let chunk_color = match t.get("m_chunkColor") {
            Some(v) if v.len() >= 4 => std::array::from_fn(|i| v[i].parse().unwrap_or(1.0)),
            _ => [1.0; 4],
        };
        Ok(AmbientWindows { windows, chunks, force_chunk_color: t.bool("m_forceChunkColor", false), chunk_color })
    }
}

/// One vehicle row of a density file: the name (+0x04), the pool size (+0x00) and, per area, the spawn probability
/// (the row's weight divided by the area's weight sum, FUN_00230810; 0 when the sum is 0).
#[derive(Clone, Debug, PartialEq)]
pub struct DensityVehicle {
    pub name: String,
    pub pool_size: i32,
    pub weights: Vec<f32>,
}

/// `tune/traffic/<city>/<city>_<time>.density`.
#[derive(Clone, Debug, PartialEq)]
pub struct Density {
    pub city: String,
    pub time: String,
    /// The city's area names, in the column order of the `Pool_Size` header.
    pub areas: Vec<String>,
    pub vehicles: Vec<DensityVehicle>,
    /// The number of vehicle rows before the `Large` marker (+0x18) and before `Small` (+0x1C).
    pub large_start: usize,
    pub small_start: usize,
}

impl Density {
    pub fn parse(src: &str) -> Result<Density> {
        let mut city = None;
        let mut time = None;
        let mut areas = None;
        let mut vehicles = Vec::new();
        let (mut large_start, mut small_start) = (0, 0);
        for line in src.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let Some(&first) = words.first() else { continue };
            match first {
                "City" => city = words.get(1).map(|s| s.to_string()),
                "Time" => time = words.get(1).map(|s| s.to_string()),
                "Pool_Size" => areas = Some(words[1..].iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                "Large" => large_start = vehicles.len(),
                "Small" => small_start = vehicles.len(),
                name => {
                    let areas = areas.as_ref().context("vehicle row before the Pool_Size header")?;
                    let pool_size: i32 = words.get(1).and_then(|s| s.parse().ok()).with_context(|| format!("{name}: pool size"))?;
                    let weights: Vec<f32> = words[2..].iter().take(areas.len()).map(|s| s.parse().unwrap_or(0.0)).collect();
                    if weights.len() != areas.len() {
                        bail!("{name}: {} weights for {} areas", weights.len(), areas.len());
                    }
                    vehicles.push(DensityVehicle { name: name.to_owned(), pool_size, weights });
                }
            }
        }
        let areas = areas.context("no Pool_Size header")?;
        for a in 0..areas.len() {
            let sum: f32 = vehicles.iter().map(|v| v.weights[a]).sum();
            if sum > 0.0 {
                for v in &mut vehicles {
                    v.weights[a] /= sum;
                }
            }
        }
        Ok(Density { city: city.context("no City line")?, time: time.context("no Time line")?, areas, vehicles, large_start, small_start })
    }
}

/// A pool of the packed traffic manager as the game runs with it.
#[derive(Clone, Debug, PartialEq)]
pub struct PackedPool {
    pub name: String,
    /// +0x1FC: `BodyColorTune`, eight colours.
    pub body_colours: [Vec3; 8],
    /// +0x1F8: `DrawDistance` (FUN_00229C00 adds it for a scripted car).
    pub draw_distance: f32,
    /// +0x304 / +0x310: the window object's `m_forceChunkColor` and `m_chunkColor`.
    pub force_chunk_colour: bool,
    pub chunk_colour: [f32; 4],
    /// Pool +0x8C, the tune's `SpeedCoeff`.
    pub speed_coeff: f32,
    /// Pool +0x298: the offset from the curve point back to the model origin (the axle).
    pub axle: f32,
    /// Pool +0x278: the wheel phase per metre.
    pub wheel_phase: f32,
    /// Pool +0x294: the category (FUN_0021F728, [`pool_category`]).
    pub category: u32,
    /// The physical car's constants (traffic.md "Physical traffic cars").
    pub physics: PoolPhysics,
    /// The traffic voices' data (traffic.md "Traffic sounds").
    pub sounds: PoolSounds,
}

/// A packed sound curve (the `Volume` / `Pitch` object a curve holder FUN_00204930 points at): +0x08 / +0x10 the
/// range the volume is rescaled by, +0x14 the segment count, +0x18 the segments (0x24 bytes: X0, Y0, X1, Y1, X2, Y2
/// and the coefficients a, b, c of the quadratic through the three points, one per valid `SeriesK` of the tune).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackedCurve {
    pub lo: f32,
    pub hi: f32,
    pub segments: Vec<[f32; 9]>,
}

impl PackedCurve {
    /// FUN_00204BE8: the first segment with t ≤ X2 (FUN_00204AA8) gives a t² + b t + c; past them all 1.
    pub fn value(&self, t: f32) -> f32 {
        match self.segments.iter().find(|s| t <= s[4]) {
            Some(s) => s[6] * t * t + s[7] * t + s[8],
            None => 1.0,
        }
    }

    /// FUN_00204A40 → FUN_00204A80: (value · hi − lo) / (hi − lo), at most 1, at least 0.
    pub fn volume(&self, t: f32) -> f32 {
        ((self.value(t) * self.hi - self.lo) / (self.hi - self.lo)).min(1.0).max(0.0)
    }
}

/// A looping traffic voice's block (`SoundDrive` +0x9C, `SoundWhoosh` +0xD8, `SoundMusic` +0x114, `SoundSqueal`
/// +0x150): the inline name (0x20 bytes), then +0x20 `Flag`, +0x24 / +0x28 `MinVelocity` / `MaxVelocity`, +0x2C /
/// +0x30 the inner / outer radius, +0x34 / +0x38 the `Volume` / `Pitch` curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolSoundBlock {
    pub name: String,
    pub flag: i32,
    pub min_velocity: f32,
    pub max_velocity: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub volume: PackedCurve,
    pub pitch: PackedCurve,
}

/// A pool's traffic voices (traffic.md "Traffic sounds").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolSounds {
    pub drive: PoolSoundBlock,
    pub whoosh: PoolSoundBlock,
    pub music: PoolSoundBlock,
    pub squeal: PoolSoundBlock,
    /// +0x18C `SoundMusicChance`.
    pub music_chance: f32,
    /// +0x190 `SoundHornLoop` (inline), +0x1B0 volume, +0x1B4 / +0x1B8 radii, +0x1BC rolloff.
    pub horn: String,
    pub horn_volume: f32,
    pub horn_inner_radius: f32,
    pub horn_outer_radius: f32,
    pub horn_rolloff: f32,
    /// +0x1C0 `SoundSkid` (inline, a full `bank:sound` name), +0x1E0.. `PitchScale`, `PitchMin`, `PitchMax`,
    /// `VolumeScale`, `VolumeMin`, `VolumeMax`.
    pub skid: String,
    pub skid_pitch_scale: f32,
    pub skid_pitch_min: f32,
    pub skid_pitch_max: f32,
    pub skid_volume_scale: f32,
    pub skid_volume_min: f32,
    pub skid_volume_max: f32,
    /// +0x6B0: the pool's audImpact (runtime vtable 0x632A80, pack tag 0x7AED60), shared by its cars.
    pub impact: Option<PoolImpact>,
}

/// FUN_0021F728: a pool's category +0x294 from its name, the first of `bus` 1, `taxi` 2, `truck` 3, `ambulance` 4,
/// `fire` 5, `18wheeler` 6 it contains (FUN_00432F10, strstr; strings 0x6401BD..0x6401DB), else 0. So
/// `va_firetruck_sh` is a truck (3).
pub fn pool_category(name: &str) -> u32 {
    ["bus", "taxi", "truck", "ambulance", "fire", "18wheeler"].iter().position(|k| name.contains(k)).map_or(0, |i| i as u32 + 1)
}

/// FUN_00222498, the derived constants of a pool built at run time (FUN_0021A510 → FUN_0021F988 for a race's
/// controlled ambients of a model without a packed pool): W = +0x27C = mass · gravity · 9.8 from the archetype
/// (vt+0x24 / vt+0x38), L = W / n_wheels (+0x334), k = +0x280 = `SuspensionTension` · L / `SuspensionTravel`, c =
/// +0x284 = 2 · `SuspensionDamping` · √(k · L), k_t = +0x288 = 2 · `TireTension` · L / `TireStretch`, c_t = +0x28C = 2 ·
/// `TireDamping` · √(k_t · L), +0x290 = `ImpulseLimit`², +0x29C / +0x2A0 = `CenterOfGravity` / `CenterOfSim` × the
/// bound's centroid y (bound +0x24). With no wheels the game divides by 0; the springs are then never read (the wheel
/// loop FUN_002188B0 runs over none), so they are left 0 here.
pub fn pool_physics(tune: &VehicleTune, wheels: Vec<[f32; 3]>, mass: f32, inertia: [f32; 3], gravity: f32, centroid_y: f32, type_flags: u32) -> PoolPhysics {
    let weight = -gravity * -9.8 * mass;
    let mut p = PoolPhysics {
        grip: tune.tire_grip,
        travel: tune.suspension_travel,
        stretch: tune.tire_stretch,
        weight,
        impulse_sq: tune.impulse_limit * tune.impulse_limit,
        cg_height: tune.center_of_gravity * centroid_y,
        sim_height: tune.center_of_sim * centroid_y,
        mass,
        inertia,
        gravity,
        type_flags,
        collide: (tune.collide_friction, tune.collide_elasticity),
        ..Default::default()
    };
    if !wheels.is_empty() {
        let load = weight / wheels.len() as f32;
        p.spring = tune.suspension_tension * weight / wheels.len() as f32 / tune.suspension_travel;
        p.damper = (tune.suspension_damping + tune.suspension_damping) * (p.spring * load).max(0.0).sqrt();
        p.tire_spring = (tune.tire_tension + tune.tire_tension) * load / tune.tire_stretch;
        p.tire_damper = (tune.tire_damping + tune.tire_damping) * (p.tire_spring * load).max(0.0).sqrt();
    }
    p.wheels = wheels;
    p
}

/// A pool's physics constants, as the packer's FUN_00222498 left them (traffic.md "Physical traffic cars").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolPhysics {
    /// +0x70 `TireGrip`, +0x7C `SuspensionTravel`, +0x88 `TireStretch`.
    pub grip: f32,
    pub travel: f32,
    pub stretch: f32,
    /// +0x27C: the static weight W = mass · gravity · 9.8 (N).
    pub weight: f32,
    /// +0x280 / +0x284: the suspension's spring and damper; +0x288 / +0x28C the tyre's.
    pub spring: f32,
    pub damper: f32,
    pub tire_spring: f32,
    pub tire_damper: f32,
    /// +0x290: `ImpulseLimit`², the activation threshold's square.
    pub impulse_sq: f32,
    /// +0x29C: the centre of gravity's height (`CenterOfGravity` · the bound's centroid y); +0x2A0 the torque lever's
    /// lift (`CenterOfSim` · the same).
    pub cg_height: f32,
    pub sim_height: f32,
    /// +0x36C..: the wheels' model positions (+0x334 of them).
    pub wheels: Vec<[f32; 3]>,
    /// The model's archetype (+0x698 → +0): +0x1C mass, +0x24..+0x2C angular inertia, +0x3C gravity scale.
    pub mass: f32,
    pub inertia: [f32; 3],
    pub gravity: f32,
    /// The archetype's +0x10 `TypeFlags` (the level probes' type masks): 0x1280 in every packed pool; a run-time
    /// pool's `.phys` value, else the archetype default 1 (DAT_00619ED4).
    pub type_flags: u32,
    /// A packed pool's material id, the packer's, in its box bound (+0x1A0): 29 + the pool's place (traffic.md "Contact
    /// material"). None for a run-time pool.
    pub material: Option<u32>,
    /// +0x94 `CollideFriction`, +0x98 `CollideElasticity`: the run-time pool's own material.
    pub collide: (f32, f32),
}

/// The packed traffic manager (`resources/city/<city>_traffic.pck`, traffic.md "The manager is packed data"): the
/// game loads it (FUN_0021DF38: `Pck_LoadFile` + the fixup FUN_0021E280) and never runs its set-up (vt+0x10,
/// FUN_0021A9F8, the density / tune reader), so the pools' fields are the run-time values. The pool array is root
/// +0x30 (u16 count +0x34), indexed by density row, null for rows with pool size 0; the name pointer is pool +0x30.
pub fn packed_pools(pck: &[u8]) -> anyhow::Result<Vec<PackedPool>> {
    use anyhow::Context;
    let u32_at = |o: usize| -> anyhow::Result<u32> { Ok(u32::from_le_bytes(pck.get(o..o + 4).context("read past the end")?.try_into()?)) };
    let base = u32_at(0)? - 0x80;
    let at = |p: u32| -> anyhow::Result<usize> { Ok(p.checked_sub(base).context("bad pointer")? as usize) };
    let arr = at(u32_at(0x80 + 0x30)?)?;
    let n = u16::from_le_bytes(pck.get(0x80 + 0x34..0x80 + 0x36).context("no pool count")?.try_into()?) as usize;
    let mut out = Vec::new();
    for k in 0..n {
        let p = u32_at(arr + 4 * k)?;
        if p == 0 {
            continue;
        }
        let p = at(p)?;
        let name_at = at(u32_at(p + 0x30)?)?;
        let t = pck.get(name_at..).context("name past the end")?;
        let name = String::from_utf8_lossy(&t[..t.iter().position(|&c| c == 0).context("unterminated name")?]).into_owned();
        let f = |o: usize| -> anyhow::Result<f32> { Ok(f32::from_bits(u32_at(p + o)?)) };
        let n = u32_at(p + 0x334)? as usize;
        anyhow::ensure!(n <= 10, "{name}: {n} wheels");
        let wheels = (0..n).map(|i| Ok([f(0x36C + 0xC * i)?, f(0x370 + 0xC * i)?, f(0x374 + 0xC * i)?])).collect::<anyhow::Result<Vec<_>>>()?;
        let arch = at(u32_at(at(u32_at(p + 0x698)?)?)?)?;
        let a = |o: usize| -> anyhow::Result<f32> { Ok(f32::from_bits(u32_at(arch + o)?)) };
        let bound = at(u32_at(arch + 0xC)?)?;
        let physics = PoolPhysics {
            grip: f(0x70)?,
            travel: f(0x7C)?,
            stretch: f(0x88)?,
            weight: f(0x27C)?,
            spring: f(0x280)?,
            damper: f(0x284)?,
            tire_spring: f(0x288)?,
            tire_damper: f(0x28C)?,
            impulse_sq: f(0x290)?,
            cg_height: f(0x29C)?,
            sim_height: f(0x2A0)?,
            wheels,
            mass: a(0x1C)?,
            inertia: [a(0x24)?, a(0x28)?, a(0x2C)?],
            gravity: a(0x3C)?,
            type_flags: u32_at(arch + 0x10)?,
            // Every packed pool's bound is a box (type +0x04 = 2, FUN_0046D808).
            material: if pck.get(bound + 4) == Some(&2) { Some(u32_at(bound + 0x1A0)?) } else { None },
            collide: (f(0x94)?, f(0x98)?),
        };
        let text_at = |o: usize| -> anyhow::Result<String> {
            let t = pck.get(o..o + 0x20).context("name past the end")?;
            Ok(String::from_utf8_lossy(&t[..t.iter().position(|&c| c == 0).unwrap_or(0x20)]).into_owned())
        };
        let inline = |o: usize| text_at(p + o);
        let impact = match u32_at(p + 0x6B0)? {
            0 => None,
            a => {
                let data = at(u32_at(at(a)? + 4)?)?;
                let tiers = at(u32_at(data + 0x44)?)?;
                let g = |o: usize| -> anyhow::Result<f32> { Ok(f32::from_bits(u32_at(o)?)) };
                let tiers = (0..3)
                    .map(|k| {
                        let t = tiers + 0x34 * k;
                        Ok(PoolImpactTier { name: text_at(t + 0x14)?, min_volume: g(t)?, max_volume: g(t + 4)?, max_force: g(t + 8)?, near: g(t + 0xC)?, far: g(t + 0x10)? })
                    })
                    .collect::<anyhow::Result<_>>()?;
                Some(PoolImpact { explode: text_at(data + 4)?, scrape: text_at(data + 0x24)?, tiers })
            }
        };
        let curve = |o: usize| -> anyhow::Result<PackedCurve> {
            let c = u32_at(p + o)?;
            if c == 0 {
                return Ok(PackedCurve::default());
            }
            let c = at(c)?;
            let g = |o: usize| -> anyhow::Result<f32> { Ok(f32::from_bits(u32_at(c + o)?)) };
            let n = u32_at(c + 0x14)? as usize;
            anyhow::ensure!(n <= 8, "{name}: curve with {n} segments");
            let segs = if n == 0 { 0 } else { at(u32_at(c + 0x18)?)? };
            let segments = (0..n).map(|k| {
                let mut s = [0.0; 9];
                for (i, v) in s.iter_mut().enumerate() {
                    *v = f32::from_bits(u32_at(segs + 0x24 * k + 4 * i)?);
                }
                Ok(s)
            });
            Ok(PackedCurve { lo: g(8)?, hi: g(0x10)?, segments: segments.collect::<anyhow::Result<_>>()? })
        };
        let block = |b: usize| -> anyhow::Result<PoolSoundBlock> {
            Ok(PoolSoundBlock {
                name: inline(b)?,
                flag: u32_at(p + b + 0x20)? as i32,
                min_velocity: f(b + 0x24)?,
                max_velocity: f(b + 0x28)?,
                inner_radius: f(b + 0x2C)?,
                outer_radius: f(b + 0x30)?,
                volume: curve(b + 0x34)?,
                pitch: curve(b + 0x38)?,
            })
        };
        let sounds = PoolSounds {
            drive: block(0x9C)?,
            whoosh: block(0xD8)?,
            music: block(0x114)?,
            squeal: block(0x150)?,
            music_chance: f(0x18C)?,
            horn: inline(0x190)?,
            horn_volume: f(0x1B0)?,
            horn_inner_radius: f(0x1B4)?,
            horn_outer_radius: f(0x1B8)?,
            horn_rolloff: f(0x1BC)?,
            skid: inline(0x1C0)?,
            skid_pitch_scale: f(0x1E0)?,
            skid_pitch_min: f(0x1E4)?,
            skid_pitch_max: f(0x1E8)?,
            skid_volume_scale: f(0x1EC)?,
            skid_volume_min: f(0x1F0)?,
            skid_volume_max: f(0x1F4)?,
            impact,
        };
        let mut body_colours = [Vec3::ZERO; 8];
        for (k, c) in body_colours.iter_mut().enumerate() {
            *c = Vec3::new(f(0x1FC + 0xC * k)?, f(0x200 + 0xC * k)?, f(0x204 + 0xC * k)?);
        }
        // The `.mcambientwindow` object at +0x2F0: +0x14 m_forceChunkColor (byte), +0x20 m_chunkColor.
        let force_chunk_colour = u32_at(p + 0x304)? & 0xFF != 0;
        let chunk_colour = [f(0x310)?, f(0x314)?, f(0x318)?, f(0x31C)?];
        out.push(PackedPool { name, speed_coeff: f(0x8C)?, axle: f(0x298)?, wheel_phase: f(0x278)?, category: u32_at(p + 0x294)?, physics, sounds, body_colours, draw_distance: f(0x1F8)?, force_chunk_colour, chunk_colour });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn traffic_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune/traffic")
    }

    /// A run-time pool's voices come from the `.vehicle` file; the packed pools show what the game makes of one.
    #[test]
    fn a_tune_gives_the_voices_its_packed_pool_holds() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        for city in ["atlanta", "detroit", "sd", "tokyo"] {
            let Ok(pck) = crate::fs::read(traffic_dir().join(format!("../../resources/city/{city}_traffic.pck"))) else { return };
            for p in packed_pools(&pck).unwrap() {
                // Tokyo's bus has no file.
                let Ok(t) = crate::fs::read(traffic_dir().join(format!("{}.vehicle", p.name))) else { continue };
                let (ours, theirs) = (VehicleTune::parse(&String::from_utf8_lossy(&t)).unwrap().pool_sounds(), &p.sounds);
                for (a, b) in [(&ours.drive, &theirs.drive), (&ours.whoosh, &theirs.whoosh), (&ours.music, &theirs.music), (&ours.squeal, &theirs.squeal)] {
                    assert_eq!((&a.name, a.flag, a.inner_radius, a.outer_radius), (&b.name, b.flag, b.inner_radius, b.outer_radius), "{city} {}", p.name);
                    for i in 0..=20 {
                        let x = i as f32 / 20.0;
                        assert!(near(a.volume.volume(x), b.volume.volume(x)) && near(a.pitch.value(x), b.pitch.value(x)), "{city} {} {} at {x}: {:?} {:?}", p.name, a.name, a.volume, b.volume);
                    }
                }
                assert_eq!((&ours.horn, &ours.skid, &ours.impact), (&theirs.horn, &theirs.skid, &theirs.impact), "{city} {}", p.name);
            }
        }
    }

    #[test]
    fn parses_density_and_normalises_per_area() {
        let d = Density::parse("City\tatlanta\t\t\nTime\tMidnight\n\nPool_Size\ta_bh\ta_dt\n\nva_cop_a\t0\t0\t0\nLarge\nva_citybus_a\t3\t3\t1\nSmall\nva_civic_sh\t20\t1\t3").unwrap();
        assert_eq!((d.city.as_str(), d.time.as_str()), ("atlanta", "Midnight"));
        assert_eq!(d.areas, ["a_bh", "a_dt"]);
        assert_eq!((d.large_start, d.small_start), (1, 2));
        assert_eq!(d.vehicles[1].pool_size, 3);
        assert_eq!(d.vehicles[1].weights, [0.75, 0.25]);
        assert_eq!(d.vehicles[2].weights, [0.25, 0.75]);
        assert_eq!(d.vehicles[0].weights, [0.0, 0.0]);
    }

    #[test]
    fn parses_ambient_windows_with_constructor_defaults() {
        let w = AmbientWindows::parse("type: a
mcAmbientWindow {
  m_numWindows 1 
  m_windows_0_pos -1.3	2.2	0.0 
  m_windows_0_width 5.0 
  m_windows_1_width 9.0 
}
").unwrap();
        assert_eq!(w.windows.len(), 1);
        assert_eq!(w.windows[0].width, 5.0);
        assert_eq!(w.windows[0].height, 1.0);
        assert!(w.chunks.is_empty() && !w.force_chunk_color);
        assert_eq!(w.chunk_color, [1.0; 4]);
        let Ok(entries) = crate::fs::read_dir(traffic_dir()) else { return };
        let mut n = 0;
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "mcambientwindow") {
                let w = AmbientWindows::parse(&String::from_utf8_lossy(&crate::overlay::read(&p).unwrap())).unwrap();
                assert!(!w.windows.is_empty(), "{}", p.display());
                n += 1;
            }
        }
        assert_eq!(n, 16);
    }

    #[test]
    fn packed_pools_carry_speed_coeff() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/resources/city/tokyo_traffic.pck");
        let Ok(pck) = crate::overlay::read(&path) else { return };
        let pools = packed_pools(&pck).unwrap();
        let names: Vec<_> = pools.iter().map(|p| (p.name.as_str(), p.speed_coeff)).collect();
        assert_eq!(names, [("va_bus_t", 1.0), ("va_civic_sh", 1.0), ("va_tacoma_sh", 1.0)]);
        // The civic's axle offset: −z of its first wheel (+0x374 = −2.177 for the delivery truck, −1.362 here).
        assert!((pools[1].axle - 1.362).abs() < 1e-3, "{}", pools[1].axle);
        // The body colours and the window object's chunk colour (+0x1FC.., +0x304 / +0x310).
        assert_eq!((pools[1].body_colours[2], pools[1].force_chunk_colour, pools[1].chunk_colour), (Vec3::new(0.75, 0.75, 0.74), false, [1.0; 4]));
        // The physics constants (traffic.md "Physical traffic cars"): W = mass · gravity · 9.8 and the springs from it.
        // The civic's voices (traffic.md "Traffic sounds"): the drive volume through (0, 0.5), (0.45, 0.85), (1, 1).
        let snd = &pools[1].sounds;
        assert_eq!((snd.drive.name.as_str(), snd.drive.flag, snd.drive.outer_radius), ("A_VEH_IMPORT", 1, 55.0));
        assert_eq!((snd.horn.as_str(), snd.skid.as_str(), snd.music.name.as_str()), ("A_VEH_IMPORT_HORN", "TireSkidsV3:HUD_SKID_CORNERING", ""));
        assert!((snd.drive.volume.volume(0.45) - 0.85).abs() < 1e-3 && snd.drive.volume.value(2.0) == 1.0);
        // The squeal's flat first segment, then the rise from 0.4.
        assert_eq!((snd.squeal.volume.segments.len(), snd.squeal.volume.volume(0.2)), (2, 0.0));
        assert!((snd.squeal.volume.volume(0.7) - 0.75).abs() < 1e-3);
        assert!(pools[0].sounds.drive.name.is_empty());
        // The civic's audImpact: the tune's `ImpactSound` block (Small 8000 N·s at 0.7..0.8, 8 / 30 m).
        let imp = snd.impact.as_ref().unwrap();
        assert_eq!((imp.explode.as_str(), imp.scrape.as_str(), imp.tiers.len()), ("Hud_MC3:EXPLOSION", "Hud_MC3:HUD_SCRAPE", 3));
        let t = &imp.tiers[0];
        assert_eq!((t.name.as_str(), t.max_force, t.min_volume, t.max_volume, t.near, t.far), ("IMPACT_SMALL", 8000.0, 0.7, 0.8, 8.0, 30.0));
        let ph = &pools[1].physics;
        assert_eq!((ph.mass.round(), ph.gravity, ph.impulse_sq, ph.wheels.len()), (897.0, 2.0, 4.0e6, 4));
        assert!((ph.weight - ph.mass * ph.gravity * 9.8).abs() < 1.0, "{}", ph.weight);
        let load = ph.weight / 4.0;
        assert!((ph.spring - load / ph.travel).abs() / ph.spring < 1e-3);
        assert!((ph.damper - 2.0 * 0.05 * (ph.spring * load).sqrt()).abs() / ph.damper < 1e-3);
        assert!((ph.wheels[0][2] + 1.362).abs() < 1e-3 && (ph.cg_height - 0.9 * 0.87486).abs() < 1e-3);
        // The run-time set-up FUN_00222498 from the civic's tune, archetype and bound centroid gives the packed constants.
        let assets = path.parent().unwrap().parent().unwrap().parent().unwrap();
        let tune = VehicleTune::parse(&String::from_utf8_lossy(&crate::overlay::read(assets.join("tune/traffic/va_civic_sh.vehicle")).unwrap())).unwrap();
        let bound = crate::bnd::parse(&crate::overlay::read_to_string(assets.join("vehicle/va_civic_sh/bound/bound.bnd")).unwrap()).unwrap();
        let rt = pool_physics(&tune, ph.wheels.clone(), ph.mass, ph.inertia, ph.gravity, bound.centroid.y, ph.type_flags);
        for (a, b) in [(rt.weight, ph.weight), (rt.spring, ph.spring), (rt.damper, ph.damper), (rt.tire_spring, ph.tire_spring), (rt.tire_damper, ph.tire_damper), (rt.impulse_sq, ph.impulse_sq), (rt.cg_height, ph.cg_height), (rt.sim_height, ph.sim_height), (rt.grip, ph.grip), (rt.travel, ph.travel), (rt.stretch, ph.stretch)] {
            assert!((a - b).abs() <= 1e-3 * b.abs().max(1.0), "{a} vs {b}: {rt:?} {ph:?}");
        }
        assert_eq!((pools[1].category, pools[0].category, pool_category("va_firetruck_sh"), pool_category("va_18wheelertanker_sh")), (0, 1, 3, 6));
        // Every city's pools read, each with wheels and a positive mass.
        for city in ["atlanta", "detroit", "sd"] {
            let path = path.with_file_name(format!("{city}_traffic.pck"));
            let pools = packed_pools(&crate::overlay::read(&path).unwrap()).unwrap();
            for (k, p) in pools.iter().enumerate() {
                // The box bound's material id, the packer's: 29 + the pool's place.
                assert_eq!((p.physics.material, p.physics.collide), (Some(29 + k as u32), (0.25, 0.4)), "{city} {}", p.name);
                assert!(!p.physics.wheels.is_empty() && p.physics.mass > 0.0 && p.physics.impulse_sq > 0.0, "{city} {}: {:?}", p.name, p.physics);
                // Every packed pool's archetype is typed 0x1280 (the stuck watch's push-out probes type 0x1000).
                assert_eq!(p.physics.type_flags, 0x1280, "{city} {}", p.name);
            }
        }
    }

    /// Every shipped `.vehicle` and `.density` file parses; every density row but Tokyo's va_bus_t names a vehicle with
    /// a tune.
    #[test]
    fn all_traffic_files_parse() {
        let dir = traffic_dir();
        let Ok(entries) = crate::fs::read_dir(&dir) else { return };
        let mut names = std::collections::HashSet::new();
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "vehicle") {
                let t = VehicleTune::parse(&String::from_utf8_lossy(&crate::overlay::read(&p).unwrap())).unwrap_or_else(|err| panic!("{}: {err:#}", p.display()));
                assert!(!t.sound_drive.name.is_empty() && !t.sound_drive.volume.series.is_empty(), "{}", p.display());
                names.insert(p.file_stem().unwrap().to_string_lossy().to_lowercase());
            }
        }
        assert_eq!(names.len(), 41);
        for city in ["atlanta", "detroit", "sd", "tokyo"] {
            for time in ["dawn", "dusk", "midnight"] {
                let p = dir.join(city).join(format!("{city}_{time}.density"));
                let d = Density::parse(&String::from_utf8_lossy(&crate::overlay::read(&p).unwrap())).unwrap_or_else(|err| panic!("{}: {err:#}", p.display()));
                assert_eq!(d.city, city);
                assert!(!d.areas.is_empty() && d.small_start >= d.large_start);
                // Tokyo's va_bus_t is the one density vehicle without a tune file (traffic.md "Open").
                for v in &d.vehicles {
                    assert!(names.contains(&v.name.to_lowercase()) || v.name == "va_bus_t", "{city}_{time}: {} has no .vehicle", v.name);
                }
                for a in 0..d.areas.len() {
                    let sum: f32 = d.vehicles.iter().map(|v| v.weights[a]).sum();
                    assert!(sum == 0.0 || (sum - 1.0).abs() < 1e-4, "{city}_{time} area {a}: {sum}");
                }
            }
        }
    }
}

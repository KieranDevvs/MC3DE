//! The car engine-sound model, ported from SLES_537.17 (see docs/formats/audio.md "Engine sound model").
//!
//! Data comes from the car pack's vehAudio record (`mc3de audio` -> `vehicles/<vp>.json`). Each car has an
//! **Engine** and an **Exhaust** sound (both of the engine-audio class) and per-upgrade-level mixing parameters.
//! Function names in comments are the game's (FUN_xxxxxxxx).
//!
//! The data structs mirror the whole record, including fields used by components not ported yet (turbo, revs).
#![allow(dead_code)]

use serde::Deserialize;

/// Frame time the game uses for its approach rates (DAT_00618e20).
pub const GAME_DT: f32 = 1.0 / 60.0;
/// Attenuation curve exponent (DAT_00619348).
const ATTENUATION_POWER: f32 = 2.0;
/// rad/s -> RPM (FUN_002628f8 and friends).
pub const RAD_PER_SEC_TO_RPM: f32 = 9.549296;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CurveSegment {
    pub end_x: f32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
}

/// Piecewise quadratic tune curve (FUN_00204xxx).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Curve {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub segments: Vec<CurveSegment>,
}

impl Curve {
    fn eval(s: &CurveSegment, x: f32) -> f32 {
        s.a * x * x + s.b * x + s.c
    }

    /// FUN_00204a00 / FUN_00204c60: raw y; past the last segment x clamps to its end. No segments -> 1.0.
    pub fn raw(&self, x: f32) -> f32 {
        match self.segments.iter().find(|s| x <= s.end_x) {
            Some(s) => Self::eval(s, x),
            None => match self.segments.last() {
                Some(s) => Self::eval(s, s.end_x),
                None => 1.0,
            },
        }
    }

    /// FUN_00204a40: clamp01((y·MaxY − MinY) / (MaxY − MinY)), where y is 1.0 past the last segment.
    pub fn norm(&self, x: f32) -> f32 {
        let y = self.segments.iter().find(|s| x <= s.end_x).map(|s| Self::eval(s, x)).unwrap_or(1.0);
        ((y * self.max_y - self.min_y) / (self.max_y - self.min_y)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EngineSample {
    /// "Bank:SOUND" (e.g. "E_350Z:IDLE_ENGINE").
    pub name: String,
    pub min_rpm: f32,
    pub max_rpm: f32,
    pub mid_rpm: f32,
}

/// Engine-audio object (pack tag 0x7A1DF0).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EngineAudio {
    pub bank: String,
    pub min_rpm_rec: f32,
    pub max_rpm_rec: f32,
    pub near_dist: f32,
    pub far_dist: f32,
    pub samples: Vec<EngineSample>,
    pub warble_min_rpm: f32,
    pub warble_max_rpm: f32,
    pub warble_min_rpm_delta: f32,
    pub warble_min_vol_delta: f32,
    pub warble_max_rpm_delta: f32,
    pub warble_max_vol_delta: f32,
    pub warble_reverse_max_rpm_delta: f32,
    pub warble_reverse_period_rate: f32,
    pub boost_mix_percent: f32,
    pub boost_mix_rate: f32,
    pub high_pitch_curve_engage_gear: i32,
    pub engine_rev_sound: String,
    pub volume_curve: Option<Curve>,
    pub pitch_curve: Option<Curve>,
    pub high_pitch_curve: Option<Curve>,
    pub up_shift_curve: Option<Curve>,
    pub down_shift_curve: Option<Curve>,
}

/// Per-level mixing parameters (pack tag 0x7A1A80).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VehicleAudioParams {
    pub exhaust_mix_boost: f32,
    pub exhaust_mix_boost_one: f32,
    pub engine_vol_default: f32,
    pub engine_max_gain: f32,
    pub engine_post_up_shift_max_gain: f32,
    pub engine_post_down_shift_max_gain: f32,
    pub turbo_approach_rate: f32,
    pub rev_time_min: f32,
    pub rev_time_max: f32,
    pub ideal_rpm_blend: f32,
    pub shift_mix_duration: f32,
    pub post_up_shift_mix_duration: f32,
    pub post_down_shift_mix_duration: f32,
    pub exhaust_idle_cutoff: f32,
    pub throttle_approach: f32,
    pub normalized_rpm_approach: f32,
    pub turbo_attenuation_pct: f32,
    pub turbo_vol_default: f32,
    pub turbo_max_gain: f32,
    pub wheelie_pitch_boost: f32,
    pub idle_rpm_mode: i32,
    pub max_rpm_mode: i32,
    pub last_gear_rpm_mode: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VehicleAudioLevel {
    pub engine: EngineAudio,
    pub exhaust: EngineAudio,
    pub params: VehicleAudioParams,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VehicleAudio {
    pub single_level: bool,
    pub rev_curve: Option<Curve>,
    pub levels: Vec<VehicleAudioLevel>,
    /// audWheel per tyre upgrade level (vehAudio +0x30[3]).
    #[serde(default)]
    pub wheels: Vec<crate::wheel_sound::WheelAudio>,
    #[serde(default)]
    pub impact: Option<crate::impact_sound::ImpactAudio>,
    /// audWind (vehAudio +0x20).
    #[serde(default)]
    pub wind: Option<WindAudio>,
    /// audBackfire per engine upgrade level (vehAudio +0x54[3]).
    #[serde(default)]
    pub backfires: Vec<BackfireAudio>,
    /// audGearshift per transmission upgrade level (vehAudio +0x48[3]).
    #[serde(default)]
    pub gearshifts: Vec<GearshiftAudio>,
    /// Turbo engine-audio objects per turbo upgrade level (vehAudio +0x60[3]).
    #[serde(default)]
    pub turbos: Vec<EngineAudio>,
    /// Record +0x10: 5 makes the turbo duck the engine and exhaust (vehAudio +0x13, set by the setup at 0x2CFF28 when
    /// +0x11 = 0, i.e. not networked and fewer than two local players).
    #[serde(default)]
    pub kind: i32,
    /// audHorn (vehAudio +0x1C); only the four cop packs name a sample.
    #[serde(default)]
    pub horn: Option<HornAudio>,
    /// Siren (vehAudio +0x24): the five cop packs.
    #[serde(default)]
    pub siren: Option<SirenAudio>,
    /// Suspension sounds (vehAudio +0x3C[3], FUN_002D24A8: none / air / hydraulics by the carcfg).
    #[serde(default)]
    pub suspension: Vec<Option<SuspensionAudio>>,
}

/// Suspension sounds (tag 0x7A2408, fields FUN_00307D98; audio.md "Suspension").
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SuspensionAudio {
    pub bank_name: String,
    pub air_rise_sound: String,
    pub air_drop_sound: String,
    pub hydraulic_rise_sound: String,
    pub hydraulic_drop_sound: String,
}

/// Horn (audHorn, vehAudio +0x1C; audio.md "Horn").
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HornAudio {
    pub bank_name: String,
    pub sample: String,
    pub volume: f32,
}

/// Siren (vehAudio +0x24; audio.md "Siren").
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SirenAudio {
    pub volume: f32,
    pub reverb_closest: f32,
    pub reverb_furthest: f32,
    pub near_dist: f32,
    pub far_dist: f32,
}

/// The siren sample: the city table at 0x615740 names it for all four cities (FUN_00209A80 picks entry *DAT_00619B10).
pub const SIREN_SAMPLE: &str = "Sirens_Helicopt:SIREN";

/// Horn and siren switching (FUN_002D1A78): returns the siren's new on-flag. A horn press (held now, not held at the
/// last call) toggles the siren, but only when the car has a horn object; the horn flag itself follows `held`.
pub fn horn_siren(held: bool, was_held: bool, has_horn: bool, siren_on: bool) -> bool {
    if has_horn && held && !was_held { !siren_on } else { siren_on }
}

/// Gear-change sounds (audGearshift, vehAudio +0x48; audio.md "Gear shifts").
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GearshiftAudio {
    pub bank_name: String,
    /// Upshifts into game gears 3..7 (entries 0..4), then downshifts into gears 6..2 (entries 5..9).
    pub shifts: Vec<GearshiftSound>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GearshiftSound {
    pub sample: String,
    pub volume: f32,
    pub delay: f32,
}

/// The gear-shift object (runtime vehAudio +0x68, FUN_002EC740): FUN_002ECA08 picks a sound on a gear change and
/// FUN_002EC890 plays it after its delay.
#[derive(Clone, Debug)]
pub struct Gearshift {
    pub data: GearshiftAudio,
    /// +0x0C delay timer, +0x10 pending entry (−1 none), +0x14 last gear (constructor 1).
    timer: f32,
    pending: i32,
    last_gear: i32,
}

impl Gearshift {
    pub fn new(data: GearshiftAudio) -> Self {
        Gearshift { data, timer: 0.0, pending: -1, last_gear: 1 }
    }

    /// FUN_002EC800 (the vehAudio reset): pending entry −1, last gear 2, timer 0, +0x18 cleared (a byte with no
    /// effect here), the voice stopped (by the caller).
    pub fn reset(&mut self) {
        self.pending = -1;
        self.last_gear = 2;
        self.timer = 0.0;
    }

    /// FUN_002ECA08: the entry for a change into `gear` (game numbering, 2 = first), or −1.
    fn entry(gear: i32, last: i32) -> i32 {
        if last < gear {
            match gear {
                3..=7 => gear - 3,
                _ => -1,
            }
        } else {
            match gear {
                2..=6 => 11 - gear,
                _ => -1,
            }
        }
    }

    /// One frame: FUN_002ECA08(gear) then FUN_002EC890. Returns (entry, volume) of a sound to start (pitch 1.0; a
    /// playing one is stopped first). The stop request (vehAudio +0x13 and throttle > DAT_00616240 = 1.0) never holds.
    pub fn step(&mut self, gear: i32, dt: f32) -> Option<(usize, f32)> {
        if gear != self.last_gear && 2 <= gear {
            self.pending = Self::entry(gear, self.last_gear);
            self.timer = match self.data.shifts.get(self.pending.max(0) as usize) {
                Some(s) if 0 <= self.pending => s.delay,
                _ => 0.0,
            };
        }
        self.last_gear = gear;
        if self.pending < 0 {
            return None;
        }
        self.timer -= dt;
        if 0.0 <= self.timer {
            return None;
        }
        let i = self.pending as usize;
        self.pending = -1;
        self.timer = 0.0;
        self.data.shifts.get(i).filter(|s| !s.sample.is_empty()).map(|s| (i, s.volume))
    }
}

/// Exhaust pop / backfire tune (audBackfire, vehAudio +0x54; audio.md "Backfire").
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BackfireAudio {
    pub bank_name: String,
    pub upshift_sound_name: String,
    pub upshift_volume_base: f32,
    pub upshift_volume_ratio: f32,
    pub downshift_sound_name: String,
    pub backfire_sound_name: String,
    pub backfire_throttle: f32,
    #[serde(rename = "BackfireTriggerRpm")]
    pub backfire_trigger_rpm: f32,
    #[serde(rename = "BackfireCutoffRpm")]
    pub backfire_cutoff_rpm: f32,
}

/// What the backfire object (FUN_00308B28) does to its two voices this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BackfireOut {
    /// Start the pop (`UpshiftSoundName`) at this volume.
    pub pop: Option<f32>,
    /// The `BackfireSoundName` voice: Some(true) start if stopped, Some(false) stop, None leave as is.
    pub drone: Option<bool>,
}

/// The exhaust-flame trigger of the car's exhaust effect (FUN_002ED808, run per frame from FUN_002ED6C8; stepped by
/// `exhaust::ExhaustFx::update` after its smoke, as the game orders it): effect +0x7C the lift-off meter, +0x78 the
/// flame timer (1 on a flame; the effect's spawn loop takes 9·dt per outlet off it).
#[derive(Clone, Copy, Debug, Default)]
pub struct FlameTrigger {
    pub meter: f32,
    pub flame: f32,
}

/// Effect +0x80 / +0x84: the meter's fall and rise rates (constructor at 0x2ECF80; no other writer).
const BACKFIRE_METER_FALL: f32 = 1.0;
const BACKFIRE_METER_RISE: f32 = 1.0;

impl FlameTrigger {
    /// One frame: `ratio` = engine torque / torque at OptRPM (engine +0x10 / +0x14, signed), `chance` = car-sim tune
    /// +0xC0, `roll` = the game's rand() (drawn only when the meter is ≥ 0.9 and the engine braking, ratio < −0.5).
    /// Returns whether a flame fired (the timer was empty): the meter empties, the timer becomes 1 and the effect
    /// sets vehAudio +0x16 for the backfire voices.
    pub fn step(&mut self, ratio: f32, chance: f32, dt: f32, roll: &mut dyn FnMut() -> u32) -> bool {
        if 0.0 < ratio {
            self.meter += ratio * dt * BACKFIRE_METER_RISE;
        } else {
            self.meter -= BACKFIRE_METER_FALL * dt;
        }
        self.meter = self.meter.clamp(0.0, 1.0);
        let fire = 0.9 <= self.meter && ratio < -0.5 && ((roll() & 0x7FFF) as f32 * (1.0 / 32768.0)) < chance;
        if fire && self.flame <= 0.0 {
            self.meter = 0.0;
            self.flame = 1.0;
            return true;
        }
        false
    }
}

/// The backfire voices (FUN_00308B28 via FUN_002D0FE0).
#[derive(Clone, Debug)]
pub struct Backfire {
    pub data: BackfireAudio,
    /// vehAudio +0x16: a flame fired since the last audio update (set by the exhaust effect).
    pub pending: bool,
}

impl Backfire {
    pub fn new(data: BackfireAudio) -> Self {
        Backfire { data, pending: false }
    }

    /// FUN_00308B28(throttle = sim +0x70, rpm = vehAudio +0x20, flag = vehAudio +0x16, voice playing state). The
    /// stop request from FUN_002D1830 needs the smoothed throttle above DAT_00616240 = 1.0, which it never reaches.
    pub fn audio_step(&mut self, throttle: f32, rpm: f32, drone_playing: bool) -> BackfireOut {
        let d = &self.data;
        let mut out = BackfireOut::default();
        if std::mem::take(&mut self.pending) {
            out.pop = Some(d.upshift_volume_ratio * d.upshift_volume_base);
        }
        let lifted = throttle < d.backfire_throttle;
        if lifted && d.backfire_trigger_rpm < rpm {
            if !drone_playing && !d.backfire_sound_name.is_empty() {
                out.drone = Some(true);
            }
        } else if drone_playing && !(lifted && d.backfire_cutoff_rpm < rpm) {
            out.drone = Some(false);
        }
        out
    }
}

/// Wind noise (audWind, vehAudio +0x20; audio.md "Wind").
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WindAudio {
    pub bank_name: String,
    pub sample: String,
    pub min_speed: f32,
    pub max_speed: f32,
    pub max_speed_volume: f32,
}

impl WindAudio {
    /// FUN_00571298: with s = |body velocity| (m/s, FUN_002D1450), the loop plays above MinSpeed at
    /// min((s − MinSpeed) / (MaxSpeed − MinSpeed), 1) · MaxSpeedVolume and stops at or below it. The `VolumeCurve`
    /// block is evaluated (FUN_0044BD40) but its result is not used.
    pub fn volume(&self, speed: f32) -> Option<f32> {
        (self.min_speed < speed).then(|| ((speed - self.min_speed) / (self.max_speed - self.min_speed)).min(1.0) * self.max_speed_volume)
    }
}

impl VehicleAudio {
    /// FUN_002d23a8: level = min(4, engine upgrade + second upgrade byte), or 0 for single-level records.
    pub fn level(&self, upgrade: usize) -> &VehicleAudioLevel {
        let i = if self.single_level { 0 } else { upgrade.min(4) };
        &self.levels[i.min(self.levels.len() - 1)]
    }
}

/// The drivetrain state the sound reads each frame (the game reads these from vehCarSim).
#[derive(Clone, Copy, Debug)]
pub struct DriveState {
    /// Engine speed in RPM (engine +0x08 rad/s × 9.549296).
    pub rpm: f32,
    /// Engine idle / optimum / max RPM (engine +0x48 / +0x40 / +0x44).
    pub idle_rpm: f32,
    pub opt_rpm: f32,
    pub max_rpm: f32,
    /// |engine +0x10| / engine +0x14 (exhaust load, FUN_002d0b20).
    pub load: f32,
    /// Throttle (sim +0x70).
    pub throttle: f32,
    /// Transmission gear in the game's numbering: 0 reverse, 1 neutral, 2.. forward (trans +0x14).
    pub gear: i32,
    /// Gear count in the same numbering (FUN_00267580).
    pub gear_count: i32,
    /// Wheelie (FUN_002c31d8 + wheel contact count): RPM × WheeliePitchBoost.
    pub wheelie: bool,
    /// Warble gate (FUN_002ebee8): the car's wheel count (car +0x18) >= 4 and owner +0x5E == 0 (0 for the player,
    /// written by the player setup at 0x50BCF0; the other vehicle setup at 0x4164B0 writes 1).
    pub warble_allowed: bool,
    /// sim +0xB0: vehicle speed in m/s (compared with 1.34112 = 3 mph in FUN_002d16b8); scales the reverse warble.
    pub sim_b0: f32,
    /// The vehicle's vtable +0x38 that gates the throttle gain (FUN_002d0838): for the player car (wrapper vtable
    /// 0x6278F8, slot 0x5BE2F0) the airtime car +0x154. <= 0 (on the ground) makes the game use gain 1.0.
    pub rev_gate: f32,
    /// Engine boost timer (engine +0x1C) and BoostDuration (engine data +0x20): FUN_002EBB20's boost ratio.
    pub boost_timer: f32,
    pub boost_duration: f32,
    /// Engine torque / torque at OptRPM, signed (engine +0x10 / +0x14): the exhaust flame's lift-off input.
    pub torque_ratio: f32,
    /// Car-sim tune +0xC0: the backfire chance per frame.
    pub backfire_chance: f32,
    /// The transmission's shift request (trans +0x18: +1 up, −1 down, 0 none), read by the tyre update's burnout
    /// latch (FUN_002D10F0, vehAudio +0x17).
    pub shift_request: i32,
}

/// The simulation/sound seed DAT_006D5550: one global for every car. Its static initialiser (0x41D598) sets it to 1;
/// only the replay recorder replaces it (FUN_001BED30 sets it to one of its own steps, `(step >> 16) & 0x7FFF`, and
/// keeps that as the replay's seed; FUN_001BECA0 restores it for playback). All other stores are inlined LCG steps.
static SIM_SEED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// The race start's reseed: the play state's enter FUN_001A5700 calls the replay recorder's start FUN_001BB188 →
/// FUN_001BED30 whenever the recorder DAT_00614514 exists, which every race load (FUN_001A9C38 at 0x1AA270,
/// FUN_001BAE50) creates; it runs before the session start FUN_001A3AA8 and the race's trigger reset. Returns the
/// new seed (the replay's).
pub fn replay_reseed() -> u32 {
    use std::sync::atomic::Ordering::Relaxed;
    let s = (SIM_SEED.load(Relaxed).wrapping_mul(0x343FD).wrapping_add(0x269EC3) >> 16) & 0x7FFF;
    SIM_SEED.store(s, Relaxed);
    s
}

/// The simulation seed DAT_006D5550 now.
pub fn sim_seed() -> u32 {
    SIM_SEED.load(std::sync::atomic::Ordering::Relaxed)
}

/// FUN_001BECA0: the replay's start puts the recorded seed back.
pub fn set_sim_seed(s: u32) {
    SIM_SEED.store(s, std::sync::atomic::Ordering::Relaxed);
}

/// The game's LCG (MSVC rand formula) on the simulation/sound seed DAT_006D5550: warble jitter, engine vibration,
/// wheel surface bumps. `sound::GameRand` is the same formula on the `rand()` seed DAT_006D5558 (overview.md).
/// The default draws from the shared seed; [`Lcg::new`] keeps a private one (tests).
#[derive(Clone, Copy, Debug, Default)]
pub struct Lcg(Option<u32>);

impl Lcg {
    pub fn new(seed: u32) -> Lcg {
        Lcg(Some(seed))
    }
    /// One step: `(seed >> 16) & 0x7FFF` (the game's `rand % n` draws on this seed).
    pub fn next(&mut self) -> u32 {
        (self.next01() * 32768.0) as u32
    }

    pub fn next01(&mut self) -> f32 {
        let step = |s: u32| s.wrapping_mul(0x343FD).wrapping_add(0x269EC3);
        let seed = match &mut self.0 {
            Some(s) => {
                *s = step(*s);
                *s
            }
            None => {
                use std::sync::atomic::Ordering::Relaxed;
                let s = step(SIM_SEED.load(Relaxed));
                SIM_SEED.store(s, Relaxed);
                s
            }
        };
        ((seed >> 16) & 0x7FFF) as f32 * 3.0517578e-05
    }
}

/// One sample's mix output: volume (0-1) and pitch (playback multiplier).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleMix {
    pub volume: f32,
    pub pitch: f32,
}

/// Runtime engine-audio instance (vtable 0x627B10; base 0x634FF0).
pub struct EngineVoiceSet {
    pub data: EngineAudio,
    /// +0x0C master volume, +0x14 pitch scale.
    pub master: f32,
    pub pitch_scale: f32,
    /// +0x1C output RPM, +0x20 normalised input.
    pub rpm: f32,
    pub x: f32,
    shift_mode: i32,
    shift_t: f32,
    boost_mix: f32,
    phase: f32,
    /// +0x68: mutes samples above the first when non-zero (setter not traced).
    pub upper_mute: f32,
    pub mix: Vec<SampleMix>,
}

impl EngineVoiceSet {
    pub fn new(data: EngineAudio) -> Self {
        let n = data.samples.len();
        EngineVoiceSet {
            data,
            master: 1.0,
            pitch_scale: 1.0,
            rpm: 0.0,
            x: 0.0,
            shift_mode: 0,
            shift_t: 0.0,
            boost_mix: 0.0,
            phase: 0.0,
            upper_mute: 0.0,
            mix: vec![SampleMix { volume: 1.0, pitch: 0.0 }; n],
        }
    }

    /// vt+0x24 FUN_002EB748 (from the vehAudio reset FUN_002D0508): +0x50 shift mode, +0x58 warble phase, +0x5C (the
    /// last throttle, not kept here), +0x60 boost mix and +0x64 shift time cleared, then FUN_0056EC00 (+0x10 = 0 and
    /// every sample voice stopped, done by the caller).
    pub fn reset(&mut self) {
        self.shift_mode = 0;
        self.phase = 0.0;
        self.boost_mix = 0.0;
        self.shift_t = 0.0;
    }

    /// FUN_002ec108.
    pub fn set_shift(&mut self, mode: i32, t: f32) {
        if mode == 3 || mode == 4 {
            self.shift_t = t;
            self.shift_mode = mode;
        } else {
            self.shift_t = 0.0;
            self.shift_mode = 0;
        }
    }

    /// FUN_002ebfc8 (vtable +0x2C), then FUN_0056ee90.
    pub fn set_input(&mut self, mut x: f32, gear: i32) {
        let d = &self.data;
        let mut s = 0.0;
        // DAT_006162bd = 1 in the shipped data.
        if self.shift_t != 0.0 {
            let curve = match self.shift_mode {
                3 => d.up_shift_curve.as_ref(),
                4 => d.down_shift_curve.as_ref(),
                _ => None,
            };
            if let Some(c) = curve.filter(|c| !c.segments.is_empty()) {
                s = c.raw(self.shift_t);
            }
        }
        let pitch = if gear < d.high_pitch_curve_engage_gear {
            d.pitch_curve.as_ref()
        } else {
            d.high_pitch_curve.as_ref().filter(|c| !c.segments.is_empty()).or(d.pitch_curve.as_ref())
        };
        if let Some(c) = pitch.filter(|c| !c.segments.is_empty()) {
            x = c.norm(x) + s;
        }
        let x = x.clamp(0.0, 1.0);
        self.x = x;
        self.rpm = x * (d.max_rpm_rec - d.min_rpm_rec) + d.min_rpm_rec;
    }

    /// FUN_002ebee8: warble mode 0 none, 1 low-RPM, 2 high-RPM, 3 reverse.
    fn warble_mode(&self, drive: &DriveState) -> i32 {
        let d = &self.data;
        if !drive.warble_allowed {
            return 0;
        }
        let r = self.rpm;
        if d.min_rpm_rec <= r && r <= d.warble_min_rpm && d.warble_min_rpm != 0.0 {
            return 1;
        }
        if d.warble_max_rpm <= r && r <= d.max_rpm_rec && d.warble_max_rpm != 0.0 {
            return 2;
        }
        if drive.gear == 0 { 3 } else { 0 }
    }

    /// FUN_002eb998 (vtable +0x3C): RPM warble.
    fn warble_rpm(&mut self, mode: i32, drive: &DriveState, rng: &mut Lcg) {
        let d = &self.data;
        if mode < 1 {
            self.phase = 0.0;
            return;
        }
        if mode == 3 {
            let s = drive.sim_b0.max(1.0);
            let amount = (1.0 / s) * d.warble_reverse_max_rpm_delta * self.phase.sin();
            self.phase += s * d.warble_reverse_period_rate;
            if self.phase > std::f32::consts::TAU {
                self.phase -= std::f32::consts::TAU;
            }
            self.rpm += amount;
        } else {
            let delta = if mode == 1 { d.warble_min_rpm_delta } else { d.warble_max_rpm_delta };
            let lo = self.rpm - delta;
            self.rpm = rng.next01() * ((self.rpm + delta) - lo) + lo;
        }
        self.rpm = self.rpm.min(d.max_rpm_rec).max(d.min_rpm_rec);
    }

    /// FUN_002ebb20 (vtable +0x34): per-sample volume and pitch.
    pub fn update(&mut self, drive: &DriveState, rng: &mut Lcg, dt: f32) {
        let mode = self.warble_mode(drive);
        self.warble_rpm(mode, drive, rng);
        let n = self.data.samples.len();
        let mut carry = 0.0f32;
        // FUN_002EBB20: ratio = engine +0x1C / data +0x20 (the boost timer over BoostDuration).
        let ratio = if drive.boost_duration != 0.0 { drive.boost_timer / drive.boost_duration } else { 0.0 };
        for i in 0..n {
            let smp = &self.data.samples[i];
            let next_min = if i + 1 < n { self.data.samples[i + 1].min_rpm } else { 100000.0 };
            let mut vol;
            let in_range = if self.rpm < smp.min_rpm { i == 0 } else { true };
            if in_range && self.rpm < smp.max_rpm {
                if i == 0 && self.rpm < smp.min_rpm {
                    self.rpm = smp.min_rpm;
                }
                if next_min <= self.rpm {
                    vol = self.master * (smp.max_rpm - self.rpm) / (smp.max_rpm - next_min);
                    carry = vol;
                } else if carry == 0.0 {
                    vol = self.master;
                } else {
                    vol = self.master - carry;
                    carry = 0.0;
                }
                self.mix[i].pitch = self.rpm / smp.mid_rpm * self.pitch_scale;
            } else {
                vol = 0.0;
            }
            if carry != 0.0 {
                carry = vol;
            }
            vol *= self.data.volume_curve.as_ref().map(|c| c.norm(self.x)).unwrap_or(1.0);
            if i > 0 && self.upper_mute != 0.0 {
                vol = 0.0;
            }
            if mode > 0 && vol != 0.0 && mode != 3 {
                let delta = if mode == 1 { self.data.warble_min_vol_delta } else { self.data.warble_max_vol_delta };
                let lo = vol - delta;
                vol = (rng.next01() * ((vol + delta) - lo) + lo).min(1.0).max(0.0);
            }
            // Boost mix: approaches BoostMixPercent; reset when a boost has just started (ratio > 0.95).
            if 0.95 < ratio {
                self.boost_mix = 0.0;
            }
            let target = self.data.boost_mix_percent;
            let step = self.data.boost_mix_rate * dt;
            if self.boost_mix < target {
                self.boost_mix = (self.boost_mix + step).min(target);
            } else if target < self.boost_mix {
                self.boost_mix = (self.boost_mix - step).max(target);
            }
            if 0.0 < vol && drive.boost_timer < drive.boost_duration - dt {
                vol = (vol + self.boost_mix * (vol + (1.0 - vol) * ratio)).min(1.0).max(0.0);
            }
            self.mix[i].volume = vol;
        }
    }
}

/// Distance attenuation (FUN_0044b270): linear fade from Near to Far, raised to the power 2.
/// The engine voices use NearDist/FarDist (FUN_0044bc80: Near below 0.25 becomes 0.25).
pub fn attenuation(distance: f32, near: f32, far: f32) -> f32 {
    let (near, far) = if far < near { (near, near * 8.0) } else { (near.max(0.25), far) };
    if distance <= near {
        1.0
    } else if far <= distance {
        0.0
    } else {
        (1.0 - (distance - near) / (far - near)).powf(ATTENUATION_POWER).clamp(0.0, 1.0)
    }
}

/// Doppler pitch for voices with flag 0x08 (FUN_0044b270): 340 / (Δdistance·60·k + 340), clamped [0.125, 4];
/// k = 2 with flag 0x20 (engine voices), 1 otherwise (tyre voices).
pub fn doppler(distance: f32, previous_distance: f32, doubled: bool) -> f32 {
    let k = 60.0 * 1.0 * if doubled { 2.0 } else { 1.0 }; // DAT_00618e28 · DAT_00619344
    (340.0 / ((distance - previous_distance) * k + 340.0)).clamp(0.125, 4.0)
}

/// vehAudio per-frame state (FUN_002d0cf8 and helpers) for the Engine/Exhaust pair.
pub struct VehicleEngineSound {
    pub audio: VehicleAudio,
    pub upgrade: usize,
    pub engine: EngineVoiceSet,
    pub exhaust: EngineVoiceSet,
    /// +0x20 engine RPM, +0x18 smoothed normalised RPM, +0x3C smoothed throttle.
    pub engine_rpm: f32,
    pub x: f32,
    throttle: f32,
    /// +0x28 shift timer, +0x2C shift state (1 up, 2 down, 3 post-up, 4 post-down), +0x30 last gear.
    shift_timer: f32,
    shift_state: i32,
    last_gear: i32,
    /// +0x34 engine gain, +0x38 exhaust gain.
    pub engine_gain: f32,
    pub exhaust_gain: f32,
    pub rng: Lcg,
    /// vehAudio +0x58 turbo (FUN_002EB580), created when its object has samples; +0x1C its smoothed input.
    pub turbo: Option<EngineVoiceSet>,
    turbo_x: f32,
    /// vehAudio +0x10 (FUN_002CF530's second argument): set for an AI car (0x416974) and a network game's remote
    /// player. It holds the engine and exhaust gains at 1 (FUN_002D0838 / FUN_002D0B20 return 1 before the shift
    /// states and the load), drops the two-wheeler pitch boost (FUN_002D06A0) and, with `hold`, sets the RPM +0x20 to 1.
    pub ai: bool,
    /// DAT_0061624C: set by FUN_002D0170 while an opponent is held before its start (on from FUN_004031D0, off from
    /// FUN_00403450).
    pub hold: bool,
    /// vehAudio +0x11: +0x10, or several local players (4 in a network game; 0x50C784..0x50C7A0); no turbo duck then
    /// (the setup sets +0x13 only with +0x11 clear, 0x2CFF38).
    pub no_duck: bool,
}

/// The vehAudio records' upgrade levels from the carcfg's level bytes +0x52..+0x60 (`garage::Upgrades::state`;
/// 0 for every record when vehAudio +0x0C, single level, is set):
/// - engine / exhaust mix (+0x6C / +0x80 / +0x94, FUN_002D22F8..FUN_002D23A8): min(4, exhaust +0x52 + engine +0x56);
/// - turbo (+0x60, FUN_002D23E8): min(2, turbo +0x55); tyres (+0x30, FUN_002D2418): min(2, tires +0x5E);
/// - backfire (+0x54, FUN_002D2448): min(2, headers +0x53); gear shift (+0x48, FUN_002D2478): min(2, gear kits +0x5A);
/// - suspension sounds (+0x3C, FUN_002D24A8): 2 with `HydraulicsState1` (+0x60), else 1 with `HydraulicsState0`, else 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioLevels {
    pub engine: usize,
    pub turbo: usize,
    pub tyres: usize,
    pub backfire: usize,
    pub gearshift: usize,
    pub suspension: usize,
}

impl AudioLevels {
    pub fn from_levels(s: &[u8; 15]) -> AudioLevels {
        let two = |b: u8| (b as usize).min(2);
        AudioLevels {
            engine: (s[0] as usize + s[4] as usize).min(4),
            turbo: two(s[3]),
            tyres: two(s[12]),
            backfire: two(s[1]),
            gearshift: two(s[8]),
            suspension: if s[14] != 0 { 2 } else { (s[13] != 0) as usize },
        }
    }

    /// The levels a record uses: all 0 for a single-level vehAudio.
    pub fn for_audio(self, audio: &VehicleAudio) -> AudioLevels {
        if audio.single_level { AudioLevels::default() } else { self }
    }
}

impl VehicleEngineSound {
    /// The engine part of the vehAudio reset FUN_002D0508: vehAudio +0x18 (smoothed normalised RPM) and +0x1C (the
    /// turbo's input) 0, +0x28 shift timer 0, +0x2C shift state 0, +0x30 last gear 2, and vt+0x24 FUN_002EB748 on the
    /// turbo (+0x58, when built), exhaust (+0x54) and engine (+0x50) sets. Their voices are stopped by the caller.
    pub fn reset(&mut self) {
        self.x = 0.0;
        self.turbo_x = 0.0;
        self.shift_timer = 0.0;
        self.shift_state = 0;
        self.last_gear = 2;
        for s in [&mut self.engine, &mut self.exhaust].into_iter().chain(self.turbo.as_mut()) {
            s.reset();
        }
    }

    pub fn new(audio: VehicleAudio, upgrade: usize) -> Self {
        Self::with_turbo(audio, upgrade, 0)
    }

    /// With the turbo record of `turbo_level` (FUN_002D23E8, [`AudioLevels`]).
    pub fn with_turbo(audio: VehicleAudio, upgrade: usize, turbo_level: usize) -> Self {
        let level = audio.level(upgrade).clone();
        let turbo = audio.turbos.get(if audio.single_level { 0 } else { turbo_level }).filter(|t| !t.samples.is_empty()).cloned().map(EngineVoiceSet::new);
        VehicleEngineSound {
            engine: EngineVoiceSet::new(level.engine),
            exhaust: EngineVoiceSet::new(level.exhaust),
            audio,
            upgrade,
            engine_rpm: 0.0,
            x: 0.0,
            throttle: 1.0,
            shift_timer: 0.0,
            shift_state: 0,
            last_gear: 2,
            engine_gain: 1.0,
            exhaust_gain: 1.0,
            rng: Lcg::default(),
            turbo,
            turbo_x: 0.0,
            ai: false,
            hold: false,
            no_duck: false,
        }
    }

    fn params(&self) -> &VehicleAudioParams {
        &self.audio.level(self.upgrade).params
    }

    fn approach(value: &mut f32, target: f32, rate: f32, dt: f32) {
        if *value < target {
            *value = (*value + rate * dt).min(target);
        } else if target < *value {
            *value = (*value - rate * dt).max(target);
        }
    }

    /// FUN_002d06a0: normalised RPM target.
    fn target(&mut self, drive: &DriveState) -> f32 {
        let p = self.params();
        let lo = if p.idle_rpm_mode != 0 { drive.idle_rpm } else { 0.0 };
        // DAT_0061623e = 1: the top gear uses LastGearRPMMode.
        let mode = if drive.gear == drive.gear_count - 1 { p.last_gear_rpm_mode } else { p.max_rpm_mode };
        let hi = match mode {
            1 => drive.opt_rpm * p.ideal_rpm_blend + drive.max_rpm * (1.0 - p.ideal_rpm_blend),
            2 => drive.opt_rpm,
            _ => drive.max_rpm,
        };
        if drive.wheelie && !self.ai {
            self.engine_rpm *= p.wheelie_pitch_boost;
        }
        ((self.engine_rpm - lo) / (hi - lo)).clamp(0.0, 1.0)
    }

    /// FUN_002d0838: engine gain, including the gear-shift state machine. All DAT_00616236..39 flags are 1.
    fn engine_gain(&mut self, drive: &DriveState, dt: f32) -> f32 {
        let p = self.params().clone();
        Self::approach(&mut self.throttle, drive.throttle, p.throttle_approach, dt);
        if self.ai {
            return 1.0;
        }
        let gear = drive.gear;
        if gear != self.last_gear && self.last_gear >= 2 && gear != 1 {
            self.shift_state = if self.last_gear < gear { 1 } else { 2 };
            self.shift_timer = p.shift_mix_duration;
        }
        self.last_gear = gear;
        if 0.0 < self.shift_timer && self.shift_state != 0 {
            self.shift_timer -= dt;
            let t = self.shift_timer;
            return match self.shift_state {
                1 => 0.0,
                2 => p.engine_max_gain,
                3 => {
                    let peak = p.engine_max_gain + (p.engine_post_up_shift_max_gain - p.engine_max_gain) * (t / p.post_up_shift_mix_duration);
                    p.engine_vol_default + (peak - p.engine_vol_default) * self.throttle
                }
                _ => {
                    let peak = p.engine_max_gain + (p.engine_post_down_shift_max_gain - p.engine_max_gain) * (t / p.post_down_shift_mix_duration);
                    p.engine_vol_default + (peak - p.engine_vol_default)
                }
            };
        }
        if self.shift_timer <= 0.0 {
            match self.shift_state {
                1 => {
                    self.shift_state = 3;
                    self.shift_timer = p.post_up_shift_mix_duration;
                }
                2 => {
                    self.shift_state = 4;
                    self.shift_timer = p.post_down_shift_mix_duration;
                }
                _ => {
                    self.shift_state = 0;
                    self.shift_timer = 0.0;
                }
            }
        }
        let base = p.engine_vol_default + (p.engine_max_gain - p.engine_vol_default) * self.throttle;
        match &self.audio.rev_curve {
            Some(c) if 0.0 < drive.rev_gate => base * c.raw(drive.rev_gate).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    /// FUN_002d0b20: exhaust gain from engine load.
    fn exhaust_gain(&self, drive: &DriveState) -> f32 {
        let p = self.params();
        if self.ai {
            return 1.0;
        }
        if self.engine_rpm < drive.idle_rpm + p.exhaust_idle_cutoff {
            return p.engine_max_gain;
        }
        let load = drive.load.clamp(0.0, 1.0);
        let g = if load < 1.0 {
            (load + p.exhaust_mix_boost) * p.engine_max_gain
        } else {
            (load * p.engine_max_gain + p.exhaust_mix_boost_one) * p.engine_max_gain
        };
        g.clamp(0.0, 1.0)
    }

    /// FUN_002d0cf8 for the Engine/Exhaust pair (turbo, backfire, wind etc. are separate components).
    pub fn update(&mut self, drive: &DriveState, dt: f32) {
        self.engine_rpm = if self.ai && self.hold { 1.0 } else { drive.rpm };
        let target = self.target(drive);
        let rate = self.params().normalized_rpm_approach;
        Self::approach(&mut self.x, target, rate, dt);
        // FUN_002d0c30: time into the post-shift phase.
        let p = self.params().clone();
        let t = match self.shift_state {
            3 => p.post_up_shift_mix_duration - self.shift_timer,
            4 => p.post_down_shift_mix_duration - self.shift_timer,
            _ => 0.0,
        };
        for set in [&mut self.engine, &mut self.exhaust] {
            set.set_shift(self.shift_state, t);
            set.set_input(self.x, drive.gear);
            set.pitch_scale = 1.0;
        }
        self.exhaust_gain = self.exhaust_gain(drive);
        self.engine_gain = self.engine_gain(drive, dt);
        let mut rng = self.rng;
        let mut duck = 1.0;
        if self.turbo.is_some() {
            // FUN_002D14B8 (DAT_0061623B = 1): the input approaches the normalised RPM at TurboApproachRate (capped
            // at 1); the gain is 0 during a shift (states 1 / 2), else
            // (TurboVolDefault + (TurboMaxGain − TurboVolDefault) · smoothed throttle) · exhaust gain.
            let target = self.x;
            Self::approach(&mut self.turbo_x, target, p.turbo_approach_rate, dt);
            self.turbo_x = self.turbo_x.min(1.0);
            let gain = if matches!(self.shift_state, 1 | 2) {
                0.0
            } else {
                (p.turbo_vol_default + (p.turbo_max_gain - p.turbo_vol_default) * self.throttle) * self.exhaust_gain
            };
            let (state, x, gear) = (self.shift_state, self.turbo_x, drive.gear);
            let turbo = self.turbo.as_mut().unwrap();
            turbo.set_shift(state, t);
            turbo.set_input(x, gear);
            turbo.pitch_scale = 1.0;
            turbo.master = gain;
            turbo.update(drive, &mut rng, dt);
            // FUN_002D0C98: 1 − level · smoothed throttle · TurboAttenuationPct, where the level (FUN_0056EE88 =
            // set +0x10) is the summed volume of its playing samples (FUN_0056ED58: those above 0.005).
            if self.audio.kind == 5 && !self.no_duck {
                let level: f32 = turbo.mix.iter().map(|m| m.volume).filter(|&v| 0.005 < v).sum();
                duck = 1.0 - level * self.throttle * p.turbo_attenuation_pct;
            }
        }
        self.engine.master = self.engine_gain * duck;
        self.exhaust.master = self.exhaust_gain * duck;
        self.engine.update(drive, &mut rng, dt);
        self.exhaust.update(drive, &mut rng, dt);
        self.rng = rng;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(segs: &[(f32, f32, f32, f32)]) -> Curve {
        Curve { min_x: 0.0, min_y: 0.0, max_x: 1.0, max_y: 1.0, segments: segs.iter().map(|&(end_x, a, b, c)| CurveSegment { end_x, a, b, c }).collect() }
    }

    #[test]
    fn curve_raw_clamps_and_norm_saturates() {
        let c = curve(&[(0.5, 0.0, 2.0, 0.0), (1.0, 0.0, 0.0, 1.0)]);
        assert_eq!(c.raw(0.25), 0.5);
        assert_eq!(c.raw(2.0), 1.0);
        assert_eq!(c.norm(0.25), 0.5);
        assert_eq!(c.norm(2.0), 1.0);
    }

    #[test]
    fn attenuation_is_squared_linear_fade() {
        assert_eq!(attenuation(3.0, 5.0, 40.0), 1.0);
        assert_eq!(attenuation(50.0, 5.0, 40.0), 0.0);
        assert!((attenuation(22.5, 5.0, 40.0) - 0.25).abs() < 1e-6);
    }

    fn sample(min: f32, max: f32, mid: f32) -> EngineSample {
        EngineSample { name: String::new(), min_rpm: min, max_rpm: max, mid_rpm: mid }
    }

    fn engine() -> EngineAudio {
        EngineAudio {
            bank: "E".into(),
            min_rpm_rec: 1000.0,
            max_rpm_rec: 4200.0,
            near_dist: 5.0,
            far_dist: 40.0,
            samples: vec![sample(800.0, 2550.0, 1970.0), sample(1970.0, 3131.0, 2420.0)],
            warble_min_rpm: 0.0,
            warble_max_rpm: 0.0,
            warble_min_rpm_delta: 0.0,
            warble_min_vol_delta: 0.0,
            warble_max_rpm_delta: 0.0,
            warble_max_vol_delta: 0.0,
            warble_reverse_max_rpm_delta: 0.0,
            warble_reverse_period_rate: 0.0,
            boost_mix_percent: 0.0,
            boost_mix_rate: 0.0,
            high_pitch_curve_engage_gear: 4,
            engine_rev_sound: String::new(),
            volume_curve: None,
            pitch_curve: None,
            high_pitch_curve: None,
            up_shift_curve: None,
            down_shift_curve: None,
        }
    }

    fn drive() -> DriveState {
        DriveState { rpm: 1000.0, idle_rpm: 1000.0, opt_rpm: 6000.0, max_rpm: 6800.0, load: 0.0, throttle: 0.0, gear: 2, gear_count: 8, wheelie: false, warble_allowed: false, sim_b0: 0.0, rev_gate: 0.0, boost_timer: 0.0, boost_duration: 1.0, torque_ratio: 0.0, backfire_chance: 0.0, shift_request: 0 }
    }

    #[test]
    fn samples_crossfade_between_next_min_and_max() {
        let mut set = EngineVoiceSet::new(engine());
        let mut rng = Lcg::new(0);
        // x such that rpm = 2260: inside sample 0's fade-out (1970..2550) and sample 1's range.
        set.set_input((2260.0 - 1000.0) / 3200.0, 2);
        set.update(&drive(), &mut rng, GAME_DT);
        let fade = (2550.0 - 2260.0) / (2550.0 - 1970.0);
        assert!((set.mix[0].volume - fade).abs() < 1e-4);
        assert!((set.mix[1].volume - (1.0 - fade)).abs() < 1e-4);
        assert!((set.mix[0].pitch - 2260.0 / 1970.0).abs() < 1e-4);
    }

    #[test]
    fn upshift_mutes_then_recovers_through_post_shift_gain() {
        let level = VehicleAudioLevel {
            engine: engine(),
            exhaust: engine(),
            params: VehicleAudioParams {
                exhaust_mix_boost: 0.15, exhaust_mix_boost_one: 0.9, engine_vol_default: 0.7, engine_max_gain: 0.93,
                engine_post_up_shift_max_gain: 0.85, engine_post_down_shift_max_gain: 0.93, turbo_approach_rate: 0.65,
                rev_time_min: 0.4, rev_time_max: 1.0, ideal_rpm_blend: 0.095, shift_mix_duration: 0.1,
                post_up_shift_mix_duration: 0.8, post_down_shift_mix_duration: 0.8, exhaust_idle_cutoff: 1000.0,
                throttle_approach: 2.0, normalized_rpm_approach: 15.0, turbo_attenuation_pct: 0.92, turbo_vol_default: 0.4,
                turbo_max_gain: 0.9, wheelie_pitch_boost: 1.75, idle_rpm_mode: 0, max_rpm_mode: 0, last_gear_rpm_mode: 1,
            },
        };
        let mut v = VehicleEngineSound::new(VehicleAudio { single_level: true, rev_curve: None, levels: vec![level], wheels: Vec::new(), impact: None, wind: None, backfires: Vec::new(), gearshifts: Vec::new(), turbos: Vec::new(), kind: 0, horn: None, siren: None, suspension: Vec::new() }, 0);
        let mut d = drive();
        v.update(&d, GAME_DT);
        d.gear = 3;
        v.update(&d, GAME_DT);
        assert_eq!(v.engine_gain, 0.0, "upshift in progress silences the engine sound");
        for _ in 0..10 {
            v.update(&d, GAME_DT);
        }
        assert_eq!(v.shift_state, 3);
    }

    #[test]
    fn ai_cars_keep_unit_gains_through_a_shift() {
        let level = VehicleAudioLevel {
            engine: engine(),
            exhaust: engine(),
            params: VehicleAudioParams {
                exhaust_mix_boost: 0.15, exhaust_mix_boost_one: 0.9, engine_vol_default: 0.7, engine_max_gain: 0.93,
                engine_post_up_shift_max_gain: 0.85, engine_post_down_shift_max_gain: 0.93, turbo_approach_rate: 0.65,
                rev_time_min: 0.4, rev_time_max: 1.0, ideal_rpm_blend: 0.095, shift_mix_duration: 0.1,
                post_up_shift_mix_duration: 0.8, post_down_shift_mix_duration: 0.8, exhaust_idle_cutoff: 1000.0,
                throttle_approach: 2.0, normalized_rpm_approach: 15.0, turbo_attenuation_pct: 0.92, turbo_vol_default: 0.4,
                turbo_max_gain: 0.9, wheelie_pitch_boost: 1.75, idle_rpm_mode: 0, max_rpm_mode: 0, last_gear_rpm_mode: 1,
            },
        };
        let mut v = VehicleEngineSound::new(VehicleAudio { single_level: true, rev_curve: None, levels: vec![level], wheels: Vec::new(), impact: None, wind: None, backfires: Vec::new(), gearshifts: Vec::new(), turbos: Vec::new(), kind: 0, horn: None, siren: None, suspension: Vec::new() }, 0);
        v.ai = true;
        let mut d = drive();
        v.update(&d, GAME_DT);
        d.gear = 3;
        v.update(&d, GAME_DT);
        assert_eq!((v.engine_gain, v.exhaust_gain, v.shift_state), (1.0, 1.0, 0));
        // Held before its start, the RPM input is 1.
        v.hold = true;
        v.update(&d, GAME_DT);
        assert_eq!(v.engine_rpm, 1.0);
    }

    #[test]
    fn turbo_follows_the_exhaust_gain_and_ducks_kind_5_engines() {
        let params = VehicleAudioParams {
            exhaust_mix_boost: 0.15, exhaust_mix_boost_one: 0.9, engine_vol_default: 0.7, engine_max_gain: 0.93,
            engine_post_up_shift_max_gain: 0.85, engine_post_down_shift_max_gain: 0.93, turbo_approach_rate: 0.65,
            rev_time_min: 0.4, rev_time_max: 1.0, ideal_rpm_blend: 0.095, shift_mix_duration: 0.1,
            post_up_shift_mix_duration: 0.8, post_down_shift_mix_duration: 0.8, exhaust_idle_cutoff: 1000.0,
            throttle_approach: 2.0, normalized_rpm_approach: 15.0, turbo_attenuation_pct: 0.5, turbo_vol_default: 0.4,
            turbo_max_gain: 0.9, wheelie_pitch_boost: 1.75, idle_rpm_mode: 0, max_rpm_mode: 0, last_gear_rpm_mode: 1,
        };
        let level = VehicleAudioLevel { engine: engine(), exhaust: engine(), params };
        let audio = |kind| VehicleAudio {
            single_level: true, rev_curve: None, levels: vec![level.clone()], wheels: Vec::new(), impact: None, wind: None,
            backfires: Vec::new(), gearshifts: Vec::new(), turbos: vec![engine()], kind, horn: None, siren: None, suspension: Vec::new(),
        };
        let mut d = drive();
        d.rpm = 3000.0;
        d.throttle = 1.0;
        let (mut plain, mut ducked) = (VehicleEngineSound::new(audio(0), 0), VehicleEngineSound::new(audio(5), 0));
        for _ in 0..30 {
            plain.update(&d, GAME_DT);
            ducked.update(&d, GAME_DT);
        }
        let t = plain.turbo.as_ref().unwrap();
        let expect = (0.4 + 0.5 * plain.throttle) * plain.exhaust_gain;
        assert!((t.master - expect).abs() < 1e-5);
        assert!(0.0 < plain.turbo_x && plain.turbo_x <= plain.x + 1e-6);
        assert_eq!(plain.engine.master, plain.engine_gain);
        let level: f32 = ducked.turbo.as_ref().unwrap().mix.iter().map(|m| m.volume).filter(|&v| 0.005 < v).sum();
        assert!(0.0 < level);
        let duck = 1.0 - level * ducked.throttle * 0.5;
        assert!((ducked.engine.master - ducked.engine_gain * duck).abs() < 1e-5);
    }
}

#[cfg(test)]
mod wind_tests {
    use super::*;

    fn backfire() -> Backfire {
        Backfire::new(BackfireAudio {
            bank_name: "Backfires".into(),
            upshift_sound_name: "Backfires:BACKFIRE".into(),
            upshift_volume_base: 0.8,
            upshift_volume_ratio: 1.0,
            downshift_sound_name: "Backfires:BACKFIRE".into(),
            backfire_sound_name: String::new(),
            backfire_throttle: 0.1,
            backfire_trigger_rpm: 1500.0,
            backfire_cutoff_rpm: 1000.0,
        })
    }

    #[test]
    fn backfire_needs_a_full_meter_then_engine_braking() {
        let dt = 1.0 / 60.0;
        let mut b = backfire();
        let mut t = FlameTrigger::default();
        let mut roll = || 0u32;
        // Engine braking with an empty meter: no draw, no flame.
        assert!(!t.step(-1.0, 1.0, dt, &mut roll));
        // Full throttle at torque ratio 1 fills the meter at 1/s.
        for _ in 0..60 {
            t.step(1.0, 1.0, dt, &mut roll);
        }
        assert!(t.meter >= 0.99);
        assert!(t.step(-1.0, 1.0, dt, &mut roll) && t.meter == 0.0 && t.flame == 1.0);
        b.pending = true;
        assert_eq!(b.audio_step(0.0, 3000.0, false), BackfireOut { pop: Some(0.8), drone: None });
        assert_eq!(b.audio_step(0.0, 3000.0, false), BackfireOut::default());
    }

    #[test]
    fn gearshift_picks_up_and_down_entries_after_the_delay() {
        let shifts = (0..10).map(|i| GearshiftSound { sample: format!("G:{i}"), volume: 0.1 * i as f32, delay: 0.04 }).collect();
        let mut g = Gearshift::new(GearshiftAudio { bank_name: "G".into(), shifts });
        let dt = 1.0 / 60.0;
        // Neutral to first: no entry for gear 2 going up.
        assert_eq!(g.step(2, dt), None);
        // Into second: entry 0 after its 0.04 s delay (decremented from the change frame on).
        assert_eq!(g.step(3, dt), None);
        assert_eq!(g.step(3, dt), None);
        assert_eq!(g.step(3, dt), Some((0, 0.0)));
        assert_eq!(g.step(3, dt), None);
        // Down into gear 2 plays entry 9; into 6 plays entry 5.
        assert_eq!(Gearshift::entry(2, 3), 9);
        assert_eq!(Gearshift::entry(6, 7), 5);
        assert_eq!(Gearshift::entry(7, 6), 4);
        assert_eq!(Gearshift::entry(8, 7), -1);
    }

    #[test]
    fn horn_press_toggles_the_siren_only_with_a_horn() {
        assert!(horn_siren(true, false, true, false));
        assert!(horn_siren(true, true, true, true), "holding does not toggle again");
        assert!(!horn_siren(true, false, true, true));
        assert!(!horn_siren(true, false, false, false), "no horn object: FUN_002D1A78 returns early");
    }

    #[test]
    fn backfire_chance_zero_never_fires() {
        let mut t = FlameTrigger { meter: 1.0, flame: 0.0 };
        assert!(!t.step(-1.0, 0.0, 1.0 / 60.0, &mut || 0));
    }

    #[test]
    fn backfire_drone_starts_on_lift_and_stops_below_cutoff() {
        let mut b = backfire();
        b.data.backfire_sound_name = "Backfires:BACKFIRE".into();
        assert_eq!(b.audio_step(0.0, 2000.0, false).drone, Some(true));
        assert_eq!(b.audio_step(0.0, 1200.0, true).drone, None);
        assert_eq!(b.audio_step(0.0, 900.0, true).drone, Some(false));
        assert_eq!(b.audio_step(0.5, 3000.0, true).drone, Some(false));
    }

    #[test]
    fn wind_is_silent_below_min_speed_and_linear_up_to_max() {
        let w = WindAudio { bank_name: "Wind".into(), sample: "Wind:WINDNOISE".into(), min_speed: 25.0, max_speed: 190.0, max_speed_volume: 1.0 };
        assert_eq!(w.volume(25.0), None);
        assert!((w.volume(107.5).unwrap() - 0.5).abs() < 1e-5);
        assert_eq!(w.volume(300.0), Some(1.0));
    }

    #[test]
    fn audio_levels_follow_the_carcfg_bytes() {
        let mut s = [0u8; 15];
        (s[0], s[4], s[3], s[12], s[1], s[8], s[13]) = (2, 3, 2, 3, 1, 2, 1);
        let l = AudioLevels::from_levels(&s);
        assert_eq!(l, AudioLevels { engine: 4, turbo: 2, tyres: 2, backfire: 1, gearshift: 2, suspension: 1 });
        s[14] = 1;
        assert_eq!(AudioLevels::from_levels(&s).suspension, 2);
    }
}

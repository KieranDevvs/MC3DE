//! MC3DE audio: PS-ADPCM decoding (sound banks and RSTM streams exported by `mc3de audio`) and a software
//! mixer on cpal (WASAPI / ALSA / CoreAudio). Voices have volume, pitch (playback-rate multiplier) and pan;
//! looping sounds restart at their PS-ADPCM loop-start frame, as on the PS2 SPU2.

use anyhow::{Context, Result, bail};
#[cfg(not(target_arch = "wasm32"))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub mod reverb;
pub mod scream;

/// Decoded PCM. Mono or interleaved stereo.
#[derive(Clone, Debug)]
pub struct Sound {
    pub pcm: Arc<[i16]>,
    pub channels: u16,
    pub rate: u32,
    /// Frame (per-channel sample index) to restart from when looping.
    pub loop_start: Option<usize>,
}

impl Sound {
    pub fn frames(&self) -> usize {
        self.pcm.len() / self.channels as usize
    }
    pub fn duration(&self) -> f32 {
        self.frames() as f32 / self.rate as f32
    }
}

/// Load-screen clips (`audio/loadscreen/<n>.raw`): headerless 16-bit signed little-endian mono PCM, played at
/// 24000 Hz by the loader at 0x1AC3D0 (FUN_003A15C0 rate argument).
pub fn load_raw_pcm(path: impl AsRef<Path>, rate: u32) -> Result<Sound> {
    let path = path.as_ref();
    let data = mc3_assets::overlay::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(looped_raw(&data, rate))
}

/// The clip as its stream buffer holds it: the size rounded up to 512 bytes, the rest zero (0x1AC3D0's
/// `size + 0x1FF & ~0x1FF` and FUN_00432960). It loops: the buffer (vtable 0x62DE58) always reports its whole size as
/// readable (FUN_003A2270) and its read position wraps there (FUN_003A22F8).
fn looped_raw(data: &[u8], rate: u32) -> Sound {
    let mut pcm: Vec<i16> = data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    pcm.resize(data.len().div_ceil(512) * 256, 0);
    Sound { pcm: pcm.into(), channels: 1, rate, loop_start: Some(0) }
}

/// 16-bit PCM WAV (the movie soundtracks written by `mc3de movies`): walks the RIFF chunks for `fmt ` and `data`.
pub fn load_wav(path: impl AsRef<Path>) -> Result<Sound> {
    let path = path.as_ref();
    let d = mc3_assets::overlay::read(path).with_context(|| format!("reading {}", path.display()))?;
    parse_wav(&d).with_context(|| format!("parsing {}", path.display()))
}

pub fn parse_wav(d: &[u8]) -> Result<Sound> {
    if d.len() < 12 || &d[..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        bail!("not a WAV file");
    }
    let (mut channels, mut rate, mut bits) = (0u16, 0u32, 0u16);
    let mut o = 12;
    while o + 8 <= d.len() {
        let id = &d[o..o + 4];
        let len = u32::from_le_bytes(d[o + 4..o + 8].try_into().unwrap()) as usize;
        let body = d.get(o + 8..o + 8 + len).context("truncated chunk")?;
        if id == b"fmt " {
            if u16::from_le_bytes([body[0], body[1]]) != 1 {
                bail!("only PCM WAV is supported");
            }
            channels = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            if bits != 16 || channels == 0 {
                bail!("only 16-bit PCM WAV is supported");
            }
            let pcm: Vec<i16> = body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            return Ok(Sound { pcm: pcm.into(), channels, rate, loop_start: None });
        }
        o += 8 + len + (len & 1);
    }
    bail!("no data chunk")
}

const FILTERS: [(i32, i32); 5] = [(0, 0), (60, 0), (115, -52), (98, -55), (122, -60)];

/// Decodes PS-ADPCM (16-byte frames: shift/filter, flags, 28 nibbles). Stops at a frame with the end flag
/// (flags bit 0). Returns the samples and the loop-start sample (flags bit 2), if any.
pub fn decode_adpcm(data: &[u8]) -> (Vec<i16>, Option<usize>) {
    let mut out = Vec::with_capacity(data.len() / 16 * 28);
    let (mut s1, mut s2) = (0i32, 0i32);
    let mut loop_start = None;
    for frame in data.chunks_exact(16) {
        let shift = (frame[0] & 0x0F) as i32;
        let filter = ((frame[0] >> 4) as usize).min(4);
        let flags = frame[1];
        if flags & 4 != 0 && loop_start.is_none() {
            loop_start = Some(out.len());
        }
        let (f0, f1) = FILTERS[filter];
        for &byte in &frame[2..] {
            for nibble in [byte & 0x0F, byte >> 4] {
                let mut s = ((nibble as i32) << 28 >> 28) << (12 - shift.min(12));
                s += (s1 * f0 + s2 * f1 + 32) >> 6;
                let s = s.clamp(-32768, 32767);
                out.push(s as i16);
                s2 = s1;
                s1 = s;
            }
        }
        if flags & 1 != 0 {
            break;
        }
    }
    (out, loop_start)
}

/// An RSTM stream (music, speech): "RSTM", 0x08 rate, 0x0C channels, 0x18 data size, 0x1C interleave
/// (16 bytes per channel), PS-ADPCM from 0x800.
pub fn load_rstm(path: impl AsRef<Path>) -> Result<Sound> {
    let path = path.as_ref();
    let data = mc3_assets::overlay::read(path).with_context(|| format!("reading {}", path.display()))?;
    if data.len() < 0x800 || &data[..4] != b"RSTM" {
        bail!("{} is not an RSTM stream", path.display());
    }
    let u32_at = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    let rate = u32_at(8);
    let channels = u32_at(12).clamp(1, 2) as u16;
    let size = (u32_at(0x18) as usize).min(data.len() - 0x800);
    let body = &data[0x800..0x800 + size];
    let pcm = if channels == 1 {
        decode_adpcm(body).0
    } else {
        // Frames alternate left/right every 16 bytes.
        let left: Vec<u8> = body.chunks_exact(32).flat_map(|c| c[..16].to_vec()).collect();
        let right: Vec<u8> = body.chunks_exact(32).flat_map(|c| c[16..].to_vec()).collect();
        let (l, _) = decode_adpcm(&left);
        let (r, _) = decode_adpcm(&right);
        l.iter().zip(r.iter()).flat_map(|(&a, &b)| [a, b]).collect()
    };
    Ok(Sound { pcm: pcm.into(), channels, rate, loop_start: None })
}

/// One tone grain of a bank sound: a sample at a volume (0-127) and pan (degrees, 0 = centre, 90 = right). A negative
/// volume or pan is resolved when the tone starts (registers, random or globals: [`scream::Sequencer`]); `bend_down`
/// / `bend_up` are the pitch-bend ranges in semitones (tone +0x08 / +0x09).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BankTone {
    pub sample: usize,
    pub volume: i32,
    pub pan: i32,
    pub bend_down: i32,
    pub bend_up: i32,
    /// The SPU2 envelope the tone keys on with.
    pub adsr: Adsr,
    /// Tone +0x0E: 0x01 sends the voice into its core's reverb (SCREAM.IRX 0xCFC8: VMIXEL / VMIXER at key-on).
    pub flags: u16,
    /// Tone +0x00: the priority a full voice range is stolen by (SCREAM.IRX 0x62BC → 0xC9E8).
    pub priority: i8,
}

impl BankTone {
    /// The tone's reverb bit (+0x0E & 1).
    pub fn reverb(&self) -> bool {
        self.flags & 1 != 0
    }
}

/// A SCREAM sound (the index a `.td` name gives): its volume (0-127), its tone grains in program order and its grain
/// program.
#[derive(Clone, Debug, PartialEq)]
pub struct BankSound {
    pub volume: u8,
    /// The sound record's byte +1: its volume group and the voice range it allocates from (SCREAM.IRX 0x40B8).
    pub group: i8,
    pub tones: Vec<BankTone>,
    pub grains: Vec<scream::Grain>,
}

impl BankSound {
    /// True when the program only starts its tones at once (every grain a tone grain with no delay, no register,
    /// random or global volume / pan): the sound is its tones played together.
    pub fn is_simple(&self) -> bool {
        self.grains.iter().all(|g| matches!(g.kind, 1 | 9) && g.delay == 0) && self.tones.iter().all(|t| t.volume >= 0 && t.pan >= 0)
    }
}

/// A sound bank exported as `.mc3bank` (version 7): "MC3B", 7, samples, sounds,
/// samples x {offset, length, rate, flags}, sounds x {volume, group, tones, tones x {sample, volume, pan, bend down,
/// bend up, ADSR1, ADSR2, flags, priority},
/// grains, grains x {type, data, delay, tone, child, volume, pan, extra}}, ADPCM data.
pub struct Bank {
    /// Decoded tone waveforms.
    pub samples: Vec<Sound>,
    /// Sounds in table order; `.td` indices refer to these.
    pub sounds: Vec<BankSound>,
}

impl Bank {
    pub fn load(path: impl AsRef<Path>) -> Result<Bank> {
        let path = path.as_ref();
        let data = mc3_assets::overlay::read(path).with_context(|| format!("reading {}", path.display()))?;
        if data.len() < 16 || &data[..4] != b"MC3B" {
            bail!("{} is not an .mc3bank", path.display());
        }
        let u32_at = |o: usize| -> Result<usize> {
            Ok(u32::from_le_bytes(data.get(o..o + 4).context("truncated .mc3bank")?.try_into().unwrap()) as usize)
        };
        if u32_at(4)? != 7 {
            bail!("{}: .mc3bank version {} (re-export with `mc3de audio`)", path.display(), u32_at(4)?);
        }
        let count = u32_at(8)?;
        let sound_count = u32_at(12)?;
        let mut pos = 16 + count * 16;
        let mut bank_sounds = Vec::with_capacity(sound_count);
        for _ in 0..sound_count {
            let (volume, group, tones) = (u32_at(pos)?, u32_at(pos + 4)? as i32, u32_at(pos + 8)?);
            pos += 12;
            let i32_at = |o: usize| -> Result<i32> { Ok(u32_at(o)? as u32 as i32) };
            let mut list = Vec::with_capacity(tones);
            for _ in 0..tones {
                list.push(BankTone {
                    sample: u32_at(pos)?,
                    volume: i32_at(pos + 4)?,
                    pan: i32_at(pos + 8)?,
                    bend_down: i32_at(pos + 12)?,
                    bend_up: i32_at(pos + 16)?,
                    adsr: Adsr { adsr1: u32_at(pos + 20)? as u16, adsr2: u32_at(pos + 24)? as u16 },
                    flags: u32_at(pos + 28)? as u16,
                    priority: i32_at(pos + 32)? as i8,
                });
                pos += 36;
            }
            let grain_count = u32_at(pos)?;
            pos += 4;
            let mut grains = Vec::with_capacity(grain_count);
            for _ in 0..grain_count {
                grains.push(scream::Grain {
                    kind: u32_at(pos)? as u8,
                    data: u32_at(pos + 4)? as u32,
                    delay: u32_at(pos + 8)? as u16,
                    tone: i32_at(pos + 12)?,
                    child: i32_at(pos + 16)?,
                    volume: i32_at(pos + 20)?,
                    pan: i32_at(pos + 24)?,
                    extra: i32_at(pos + 28)?,
                });
                pos += 32;
            }
            bank_sounds.push(BankSound { volume: volume as u8, group: group as i8, tones: list, grains });
        }
        let body = pos;
        let mut sounds = Vec::with_capacity(count);
        for i in 0..count {
            let h = 16 + i * 16;
            let u32_at = |o: usize| u32_at(o).unwrap_or(0);
            let (offset, length, rate, flags) = (u32_at(h), u32_at(h + 4), u32_at(h + 8), u32_at(h + 12));
            let start = (body + offset).min(data.len());
            let end = (start + length).min(data.len());
            let (pcm, loop_start) = decode_adpcm(&data[start..end]);
            let looping = flags & 1 != 0;
            sounds.push(Sound { pcm: pcm.into(), channels: 1, rate: rate as u32, loop_start: if looping { Some(loop_start.unwrap_or(0)) } else { None } });
        }
        Ok(Bank { samples: sounds, sounds: bank_sounds })
    }
}

/// Handle to a playing voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VoiceId(u64);

struct Voice {
    id: VoiceId,
    sound: Sound,
    /// The stream to go on with at the end ([`Audio::set_next`]).
    next: Option<Sound>,
    position: f64,
    volume: f32,
    pitch: f32,
    /// Left / right gains (see [`pan_gains`]; [`CENTRE`] for stereo streams).
    pan: [f32; 2],
    group: Group,
    /// The game's mix group (0..13, the sound manager's groups; audio.md "Mix events").
    mix: u8,
    /// The SPU2 envelope of a bank tone (none for streams).
    envelope: Option<Envelope>,
    /// Whether the voice feeds core 1's effect input (see [`Spu`]).
    wet: bool,
    /// The SPU2 voice (0..47) SCREAM allocated, if any.
    slot: Option<usize>,
    /// Paused by [`Audio::pause`]: neither advances nor sounds until [`Audio::resume`] (the voice's vt+0x18
    /// FUN_0044A578 / vt+0x1C FUN_0044A5E0).
    paused: bool,
    /// Kept out of the game's pause ([`Audio::set_pause_mask`]): the movies' audio.
    exempt: bool,
}

/// A bank tone's SCREAM voice: its sound's group (the voice range it allocates from), the tone's reverb bit and its
/// priority.
/// Streams (music, speech, movies) have none: their AUDVAG voices (44..47) are reserved with the effect bits clear
/// (0x28F4..) and their reverb command 0x200F is never sent, so they play dry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spu {
    pub group: i8,
    pub reverb: bool,
    pub priority: i8,
}

/// SCREAM's voice range for a sound group (0x11810, (0, 47) each, clamped to group 15 by 0xC9E8; AUDVAG's init 0xF48
/// sets 12 → 0..23 (core 0), 13 → 24..(47 − 4) and 15 → 44..47, with `v=4` stream voices 44..47 reserved, state 3,
/// never free).
pub fn voice_range(group: i8) -> std::ops::RangeInclusive<usize> {
    match group.clamp(0, 15) {
        12 => 0..=23,
        13 => 24..=43,
        15 => 44..=47,
        _ => 0..=47,
    }
}

/// The SPU2 voices 44..47 AUDVAG reserves for streams (export 90, `v=4`).
const STREAM_VOICES: std::ops::RangeInclusive<usize> = 44..=47;

/// Whether a voice reaches core 1's reverb: a core-0 voice (0..23) always does, its core's whole output going into
/// core 1's effect input (MMIX bits 0 / 1, SCREAM export 86 under `R`); a core-1 voice by its tone's reverb bit
/// (VMIXEL / VMIXER, 0xD1D8.. from the key-on mask 0x1198C).
pub fn routes_to_reverb(slot: usize, reverb: bool) -> bool {
    slot < 24 || reverb
}

/// A busy SPU2 voice (SCREAM's voice record 0x17E3C + v · 48): its owner, the priority (+0x1A, compared unsigned) and
/// the 240 Hz tick of its key-on (+0x1C, from 0x117EC).
#[derive(Clone, Copy, Debug)]
struct Slot {
    id: VoiceId,
    priority: u8,
    tick: u64,
}

/// An SPU2 voice envelope: the ADSR1 / ADSR2 registers SCREAM writes from the tone record (+0x0A, +0x0C; libsd
/// SetParam 0x300 / 0x400 at SCREAM.IRX 0xCF80). The envelope is the sound chip's (the PS1 SPU's, kept by the SPU2;
/// layout and stepping as documented by psx-spx "SPU ADSR"): it steps once per 48 kHz output sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adsr {
    pub adsr1: u16,
    pub adsr2: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Attack,
    Decay,
    Sustain,
    Release,
    Off,
}

#[derive(Clone, Copy, Debug)]
struct Envelope {
    adsr: Adsr,
    phase: Phase,
    level: i32,
    wait: u32,
    /// SPU samples (48 kHz) owed to the envelope by the mixer's output rate.
    owed: f64,
}

/// SPU2 output rate: the envelope steps once per sample at this rate.
const SPU_RATE: f64 = 48000.0;

impl Envelope {
    fn new(adsr: Adsr) -> Envelope {
        Envelope { adsr, phase: Phase::Attack, level: 0, wait: 0, owed: 0.0 }
    }

    /// (exponential, decrease, rate) for the phase; rate = shift << 2 | step bits.
    fn params(&self) -> (bool, bool, u32) {
        let (a1, a2) = (self.adsr.adsr1 as u32, self.adsr.adsr2 as u32);
        match self.phase {
            Phase::Attack => (a1 & 0x8000 != 0, false, (a1 >> 8) & 0x7F),
            Phase::Decay => (true, true, ((a1 >> 4) & 0xF) << 2),
            Phase::Sustain => (a2 & 0x8000 != 0, a2 & 0x4000 != 0, (a2 >> 6) & 0x7F),
            Phase::Release | Phase::Off => (a2 & 0x20 != 0, true, (a2 & 0x1F) << 2),
        }
    }

    fn sustain_level(&self) -> i32 {
        ((self.adsr.adsr1 as i32 & 0xF) + 1) * 0x800
    }

    /// One SPU sample: wait 1 << max(0, shift − 11) samples (×4 for an exponential rise above 0x6000), then add
    /// step << max(0, 11 − shift) (step +7..+4 rising, −8..−5 falling; scaled by level / 0x8000 when exponential and
    /// falling), saturating to 0..0x7FFF.
    fn tick(&mut self) {
        if self.phase == Phase::Off {
            return;
        }
        let (exp, dec, rate) = self.params();
        let shift = (rate >> 2) as i32;
        let bits = (rate & 3) as i32;
        let mut cycles = 1u32 << (shift - 11).max(0);
        let mut step = if dec { -8 + bits } else { 7 - bits } << (11 - shift).max(0);
        if exp && !dec && self.level > 0x6000 {
            cycles *= 4;
        }
        if exp && dec {
            step = step * self.level / 0x8000;
        }
        self.wait += 1;
        if self.wait < cycles {
            return;
        }
        self.wait = 0;
        self.level = (self.level + step).clamp(0, 0x7FFF);
        // The checks run in order after the step, so a full attack with a full sustain level goes straight on.
        if self.phase == Phase::Attack && self.level >= 0x7FFF {
            self.phase = Phase::Decay;
        }
        if self.phase == Phase::Decay && self.level <= self.sustain_level() {
            self.phase = Phase::Sustain;
        }
        if self.phase == Phase::Release && self.level == 0 {
            self.phase = Phase::Off;
        }
    }

    fn key_off(&mut self) {
        if self.phase != Phase::Off {
            self.phase = Phase::Release;
            self.wait = 0;
        }
    }

    /// Advances by one output frame at `output_rate`; returns the gain (level / 0x7FFF) or None once off.
    fn frame(&mut self, output_rate: f64) -> Option<f32> {
        self.owed += SPU_RATE / output_rate;
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            self.tick();
        }
        (self.phase != Phase::Off).then_some(self.level as f32 / 32767.0)
    }
}


/// Unity gain on both channels: streams (music, movies, load screens) are stereo files played as they are.
pub const CENTRE: [f32; 2] = [1.0, 1.0];

/// SCREAM's output mode (0x1196C, export 15): 1 mono, 2 stereo, 0 stereo with the rear phase inversion. AUDVAG's
/// init (0xF48) sets 0.
static OUTPUT_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// SCREAM's pan table (0x111D8, export 95): false 0x111DC (cos / sin), true 0x114AC (linear).
static LINEAR_PAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// AUDVAG's output mode command (EE command 0x1012, AUDVAG case 18 → 0x12AC): 29 → SCREAM mode 1 (mono); 30 → mode 2
/// and the cos / sin table (stereo); 32 → mode 0 and the linear table (surround); anything else is refused
/// (`Invalid output mode!`).
pub fn set_output_mode(command: u32) {
    use std::sync::atomic::Ordering::Relaxed;
    // 0x1354: the command is kept (+0x7CAC, 30 at load) whatever its value; the stream volumes read it.
    LAST_MODE_COMMAND.store(command, Relaxed);
    match command {
        29 => OUTPUT_MODE.store(1, Relaxed),
        30 => {
            OUTPUT_MODE.store(2, Relaxed);
            LINEAR_PAN.store(false, Relaxed);
        }
        32 => {
            OUTPUT_MODE.store(0, Relaxed);
            LINEAR_PAN.store(true, Relaxed);
        }
        _ => {}
    }
}

/// AUDVAG's last output mode command (+0x7CAC, 30 in its data).
static LAST_MODE_COMMAND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(30);

/// A stream's (music, speech) left / right factors. AUDVAG's stream volume write (0x3F94) multiplies each side by
/// the stream's pan pair / 16383 (+0x44 / +0x46, a negative one setting the register's phase-invert bit) only while
/// its last mode command is 32 (surround); the pair starts at 11585 / 11585 when a stream starts (0x2FB0) and only
/// the pan command 0x200C (refused unless surround) changes it. Otherwise the stream volume passes as it is.
pub fn stream_gains() -> [f32; 2] {
    if LAST_MODE_COMMAND.load(std::sync::atomic::Ordering::Relaxed) == 32 {
        [11585.0 / 16383.0; 2]
    } else {
        CENTRE
    }
}

/// SCREAM's pan law (SCREAM.IRX 0xE4A8) in the current output mode (see [`set_output_mode`]).
pub fn pan_gains(degrees: f32) -> [f32; 2] {
    use std::sync::atomic::Ordering::Relaxed;
    pan_gains_in(OUTPUT_MODE.load(Relaxed), LINEAR_PAN.load(Relaxed), degrees)
}

/// SCREAM's pan law: mode 1 (mono) gives both sides the full volume (0xE520). Otherwise the angle
/// a = (pan + 90) mod 360 in degrees (0 = centre, 90 = right) indexes a 180-entry table: 0x111DC holds
/// 16383·(cos(k/2°), sin(k/2°)), giving (left, right) = (cos(a/2), sin(a/2)) for a < 180 and
/// (sin((a − 180)/2), cos((a − 180)/2)) behind (0.707 per side at centre); 0x114AC holds (16383, 182·k) below 90,
/// (16383, 16383) at 90 and (182·(180 − k), 16383) above. Behind, mode 0 negates one side (0xE770..0xE7BC), chosen
/// from the signs of the voice's previous volumes: with both previous volumes ≥ 0 (a new voice) the smaller side
/// (left on a tie), and once negated the same side stays negated, so a fixed pan keeps its first choice. SCREAM's
/// register conversion squares these with the sign kept for bank sounds (callers square them).
pub fn pan_gains_in(mode: u8, linear: bool, degrees: f32) -> [f32; 2] {
    if mode == 1 {
        return [1.0, 1.0];
    }
    let a = (degrees + 90.0).rem_euclid(360.0);
    let (k, behind) = if a < 180.0 { (a, false) } else { (a - 180.0, true) };
    let (c, s) = if linear {
        let step = 182.0 / 16383.0;
        if k < 90.0 { (1.0, k * step) } else if k == 90.0 { (1.0, 1.0) } else { ((180.0 - k) * step, 1.0) }
    } else {
        ((k * 0.5).to_radians().cos(), (k * 0.5).to_radians().sin())
    };
    if !behind {
        return [c, s];
    }
    let [l, r] = [s, c];
    if mode == 2 {
        return [l, r];
    }
    if r < l { [l, -r] } else { [-l, r] }
}

/// A playing voice's new gains (`pan`, a new voice's of [`pan_gains`]) with the signs its previous volumes give them.
/// Behind (one side negative, 0xE770..0xE7BC): the side negated before stays so; with both negative the smaller side
/// is (left on a tie). In front (0xE5EC..0xE6E8): one negative volume gives both sides the louder one's sign; both
/// negative keep it.
pub fn carry_pan([l, r]: [f32; 2], pan: [f32; 2]) -> [f32; 2] {
    let [a, b] = pan.map(f32::abs);
    let (left, right) = (l < 0.0, r < 0.0);
    if pan.iter().any(|g| g.is_sign_negative()) {
        return match (left, right) {
            (true, false) => [-a, b],
            (false, true) => [a, -b],
            (true, true) if a < b => [a, -b],
            (true, true) => [-a, b],
            _ => pan,
        };
    }
    let louder = if r.abs() < l.abs() { left } else { right };
    if (left && right) || ((left || right) && louder) { [-a, -b] } else { pan }
}

/// Volume group (music / effects), each with its own master volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Effects,
    Music,
    /// No group: only the master level (a voice whose group level was read once, `Audio::music_level`).
    Own,
}

struct Mixer {
    voices: Vec<Voice>,
    next_id: u64,
    output_rate: f32,
    master: f32,
    music: f32,
    effects: f32,
    /// User sliders (settings), multiplied onto the game levels above: master, music, effects.
    user: [f32; 3],
    /// The mix groups' volume and pitch factors (FUN_002086E8 / FUN_00208720: volume 0..1, pitch 0..2).
    mix: [(f32, f32); 14],
    /// The SPU2's 48 voices: the playing bank tone holding each (None = free).
    slots: [Option<Slot>; 48],
    /// The mix groups the game's pause holds (bit i = group i; [`Audio::set_pause_mask`]).
    pause_mask: u16,
    /// Seconds mixed, for SCREAM's 240 Hz voice ages.
    clock: f64,
    /// Core 1's effect unit and its input this buffer (interleaved left / right per frame).
    reverb: reverb::Reverb,
    wet: Vec<f32>,
    /// 48 kHz SPU samples owed to the effect unit by the output rate.
    reverb_owed: f64,
    /// AUDVAG's core-1 record depth (0x1FEB4 / 0x1FEB8, from the depth command), applied with the next type.
    reverb_depth: i16,
}

impl Mixer {
    fn new(output_rate: f32, music: f32) -> Mixer {
        Mixer {
            voices: Vec::new(),
            next_id: 1,
            output_rate,
            master: 1.0,
            music,
            effects: 1.0,
            user: [1.0; 3],
            mix: [(1.0, 1.0); 14],
            slots: [None; 48],
            pause_mask: 0,
            clock: 0.0,
            reverb: reverb::Reverb::default(),
            wet: Vec::new(),
            reverb_owed: 0.0,
            reverb_depth: 0,
        }
    }

    /// SCREAM's allocation (0xC9E8): the first free voice of the group's range; with none, the voice of the lowest
    /// priority, the oldest of equals (the first of equal ages), is cut and taken, unless its priority is above the new
    /// tone's or at least 126. None: the tone does not play (0x40CC).
    fn allocate(&mut self, id: VoiceId, group: i8, priority: i8) -> Option<usize> {
        let range = || voice_range(group).filter(|v| !STREAM_VOICES.contains(v));
        let taken = Slot { id, priority: priority as u8, tick: (self.clock * 240.0) as u64 };
        let slot = range().find(|&v| self.slots[v].is_none()).or_else(|| {
            let (v, s) = range().filter_map(|v| Some((v, self.slots[v]?))).min_by_key(|(_, s)| (s.priority, s.tick))?;
            if (priority as i32) < s.priority as i32 || 126 <= s.priority {
                return None;
            }
            self.voices.retain(|o| o.id != s.id);
            Some(v)
        })?;
        self.slots[slot] = Some(taken);
        Some(slot)
    }

    fn free(&mut self, id: VoiceId) {
        for s in self.slots.iter_mut().filter(|s| s.is_some_and(|s| s.id == id)) {
            *s = None;
        }
    }

    /// Whether mix group `mix` is in the pause's mask.
    fn held(mask: u16, mix: u8) -> bool {
        1u16.checked_shl(mix.into()).is_some_and(|b| mask & b != 0)
    }

    fn remove(&mut self, keep: impl Fn(&Voice) -> bool) {
        let gone: Vec<VoiceId> = self.voices.iter().filter(|v| !keep(v)).map(|v| v.id).collect();
        self.voices.retain(|v| keep(v));
        for id in gone {
            self.free(id);
        }
    }

    fn mix(&mut self, out: &mut [f32], channels: usize) {
        out.iter_mut().for_each(|s| *s = 0.0);
        let frames = out.len() / channels;
        self.clock += frames as f64 / self.output_rate as f64;
        let mut wet = std::mem::take(&mut self.wet);
        wet.clear();
        wet.resize(frames * 2, 0.0);
        let mut ended = Vec::new();
        let [um, umu, ue] = self.user;
        let mixes = self.mix;
        let (master, music, effects, output_rate) = (self.master * um, self.music * umu, self.effects * ue, self.output_rate);
        let pause_mask = self.pause_mask;
        self.voices.retain_mut(|v| {
            if v.paused || (!v.exempt && Mixer::held(pause_mask, v.mix)) {
                return true;
            }
            let (mix_vol, mix_pitch) = mixes.get(v.mix as usize).copied().unwrap_or((1.0, 1.0));
            let mut step = v.sound.rate as f64 / output_rate as f64 * (v.pitch * mix_pitch) as f64;
            let mut total = v.sound.frames();
            let mut ch = v.sound.channels as usize;
            let gain = v.volume * mix_vol * master * match v.group {
                Group::Music => music,
                Group::Effects => effects,
                Group::Own => 1.0,
            };
            let (gl, gr) = (gain * v.pan[0], gain * v.pan[1]);
            for f in 0..frames {
                let env = match &mut v.envelope {
                    Some(e) => match e.frame(output_rate as f64) {
                        Some(g) => g,
                        None => {
                            ended.push(v.id);
                            return false;
                        }
                    },
                    None => 1.0,
                };
                let mut i = v.position as usize;
                if i + 1 >= total
                    && v.sound.loop_start.is_none()
                    && let Some(next) = v.next.take().filter(|n| 1 < n.frames())
                {
                    // AUDVAG's reader opens the queued file when the playing one's data runs out (0x495C..0x4A20).
                    v.sound = next;
                    v.position = 0.0;
                    i = 0;
                    step = v.sound.rate as f64 / output_rate as f64 * (v.pitch * mix_pitch) as f64;
                    total = v.sound.frames();
                    ch = v.sound.channels as usize;
                }
                if i + 1 >= total {
                    match v.sound.loop_start {
                        Some(start) if start + 1 < total => {
                            v.position = start as f64 + (v.position - (total - 1) as f64).max(0.0);
                            i = v.position as usize;
                        }
                        _ => {
                            ended.push(v.id);
                            return false;
                        }
                    }
                }
                let t = (v.position - i as f64) as f32;
                let sample = |frame: usize, c: usize| v.sound.pcm[frame * ch + c.min(ch - 1)] as f32 / 32768.0;
                let l = sample(i, 0) * (1.0 - t) + sample(i + 1, 0) * t;
                let r = sample(i, 1) * (1.0 - t) + sample(i + 1, 1) * t;
                out[f * channels] += l * gl * env;
                if channels > 1 {
                    out[f * channels + 1] += r * gr * env;
                }
                if v.wet {
                    wet[f * 2] += l * gl * env;
                    wet[f * 2 + 1] += r * gr * env;
                }
                v.position += step;
            }
            true
        });
        for id in ended {
            self.free(id);
        }
        // Core 1's effect unit at the SPU's 48 kHz, its input and output held across each output frame (PC only: an
        // output device at another rate). The levels are the hardware's: both cores' MVOL is 0x3FFF (a fixed volume is
        // stored halved, so full) and core 1's AVOL 0x7FFF (AUDVAG 0x1170), so core 0 reaches core 1 unchanged and the
        // return (× EVOL) joins the dry mix at its own level.
        let spu_step = SPU_RATE / output_rate as f64;
        for f in 0..frames {
            self.reverb_owed += spu_step;
            let input = [(wet[f * 2] * 32768.0) as i32, (wet[f * 2 + 1] * 32768.0) as i32];
            while self.reverb_owed >= 1.0 {
                self.reverb_owed -= 1.0;
                self.reverb.tick(input);
            }
            let [rl, rr] = self.reverb.output();
            out[f * channels] += rl;
            if channels > 1 {
                out[f * channels + 1] += rr;
            }
        }
        self.wet = wet;
        out.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
    }
}

/// The audio device and mixer. Cheap to clone handles are not needed: own one per game.
pub struct Audio {
    mixer: Arc<Mutex<Mixer>>,
    #[cfg(not(target_arch = "wasm32"))]
    _stream: Option<cpal::Stream>,
}

impl Audio {
    /// Opens the default output device. Without one (headless runs), returns a silent mixer.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new() -> Audio {
        let audio = Self::offline();
        let stream = Self::open(audio.mixer.clone()).map_err(|e| log::warn!("audio disabled: {e:#}")).ok();
        Audio { _stream: stream, ..audio }
    }

    /// The browser build's mixer: the page plays what [`Audio::render_page`] mixes.
    #[cfg(target_arch = "wasm32")]
    pub fn new() -> Audio {
        Self::offline()
    }

    /// Mixes the next frames of interleaved stereo for the page's output at `rate` Hz.
    #[cfg(target_arch = "wasm32")]
    pub fn render_page(&self, out: &mut [f32], rate: f32) {
        let mut m = self.mixer.lock().unwrap();
        m.output_rate = rate;
        m.mix(out, 2);
    }

    /// A mixer without an output device; mix with [`Audio::render_offline`].
    pub fn offline() -> Audio {
        let mixer = Arc::new(Mutex::new(Mixer::new(48000.0, 0.55)));
        Audio {
            mixer,
            #[cfg(not(target_arch = "wasm32"))]
            _stream: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open(mixer: Arc<Mutex<Mixer>>) -> Result<cpal::Stream> {
        let host = cpal::default_host();
        let device = host.default_output_device().context("no audio output device")?;
        let supported = device.default_output_config()?;
        let config = supported.config();
        let channels = config.channels as usize;
        mixer.lock().unwrap().output_rate = config.sample_rate as f32;
        let m = mixer.clone();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
                config,
                move |out: &mut [f32], _| m.lock().unwrap().mix(out, channels),
                |e| log::error!("audio stream: {e}"),
                None,
            )?,
            cpal::SampleFormat::I16 => {
                let mut buf = Vec::new();
                device.build_output_stream::<i16, _, _>(
                    config,
                    move |out: &mut [i16], _| {
                        buf.resize(out.len(), 0.0);
                        m.lock().unwrap().mix(&mut buf, channels);
                        for (o, s) in out.iter_mut().zip(&buf) {
                            *o = (s * 32767.0) as i16;
                        }
                    },
                    |e| log::error!("audio stream: {e}"),
                    None,
                )?
            }
            other => bail!("unsupported output sample format {other:?}"),
        };
        stream.play()?;
        log::info!("audio: {} Hz, {} channels", config.sample_rate, channels);
        Ok(stream)
    }

    pub fn play(&self, sound: &Sound, group: Group, volume: f32, pitch: f32, pan: [f32; 2]) -> VoiceId {
        self.play_with(sound, group, volume, pitch, pan, None)
    }

    /// Plays with an SPU2 envelope (bank tones): attack from 0 at key-on, release at [`Audio::key_off`].
    /// The default mix group is 0 (`Music`) for music voices and 2 (`Player Car`) for effects.
    pub fn play_with(&self, sound: &Sound, group: Group, volume: f32, pitch: f32, pan: [f32; 2], adsr: Option<Adsr>) -> VoiceId {
        self.play_mixed(sound, group, if group == Group::Music { 0 } else { 2 }, volume, pitch, pan, adsr)
    }

    /// Plays in mix group `mix` (0..13).
    #[allow(clippy::too_many_arguments)]
    pub fn play_mixed(&self, sound: &Sound, group: Group, mix: u8, volume: f32, pitch: f32, pan: [f32; 2], adsr: Option<Adsr>) -> VoiceId {
        self.play_spu(sound, group, mix, volume, pitch, pan, adsr, None)
    }

    /// Plays a bank tone on an SPU2 voice of its sound's range (`spu`; none for streams), which decides its reverb
    /// routing ([`routes_to_reverb`]). With the range full it cuts another voice or does not play at all (the id then
    /// names no voice).
    #[allow(clippy::too_many_arguments)]
    pub fn play_spu(&self, sound: &Sound, group: Group, mix: u8, volume: f32, pitch: f32, pan: [f32; 2], adsr: Option<Adsr>, spu: Option<Spu>) -> VoiceId {
        let mut m = self.mixer.lock().unwrap();
        let id = VoiceId(m.next_id);
        m.next_id += 1;
        // A group muted by the pause has volume 0, and the play FUN_0044A1E8 starts nothing below 0.005.
        if Mixer::held(m.pause_mask, mix) {
            return id;
        }
        let slot = match spu {
            Some(s) => match m.allocate(id, s.group, s.priority) {
                None => return id,
                slot => slot,
            },
            None => None,
        };
        let wet = spu.zip(slot).is_some_and(|(s, v)| routes_to_reverb(v, s.reverb));
        m.voices.push(Voice { id, sound: sound.clone(), next: None, position: 0.0, volume, pitch, pan, group, mix, envelope: adsr.map(Envelope::new), wet, slot, paused: false, exempt: false });
        id
    }

    /// The reverb depth command (EE 0x100E, FUN_0044AF60 → FUN_003C84A8): core 1's EVOL from `depth` at once
    /// (AUDVAG 0x170C → 0xE3C, which also keeps it for the next type command, → SCREAM export 18).
    pub fn set_reverb_depth(&self, depth: f32) {
        let mut m = self.mixer.lock().unwrap();
        let e = reverb::evol_from_depth(depth);
        m.reverb.evol = [e; 2];
        m.reverb_depth = e;
    }

    /// The reverb type command (EE 0x100F, FUN_003C8510(1, type, 0, 0) → AUDVAG 0xC28 / 0xCC0): core 1's effect
    /// set to the type with the kept depth, its work area cleared, enabled. Types 6..8 are refused.
    pub fn set_reverb_type(&self, mode: u32) {
        let mut m = self.mixer.lock().unwrap();
        let e = m.reverb_depth;
        m.reverb.set_type(mode, e);
    }

    /// The SPU2 voice a playing voice holds, if any (for tests and diagnostics).
    pub fn voice_slot(&self, id: VoiceId) -> Option<usize> {
        self.mixer.lock().unwrap().voices.iter().find(|v| v.id == id).and_then(|v| v.slot)
    }

    /// The mix groups' (volume, pitch) factors (the sound manager's per-frame FUN_00206980).
    pub fn set_mix(&self, mix: [(f32, f32); 14]) {
        self.mixer.lock().unwrap().mix = mix;
    }

    /// Keys a voice off: an enveloped voice enters its release and ends at level 0; any other stops.
    pub fn key_off(&self, id: VoiceId) {
        let mut m = self.mixer.lock().unwrap();
        let Some(k) = m.voices.iter().position(|v| v.id == id) else { return };
        match &mut m.voices[k].envelope {
            Some(e) => e.key_off(),
            None => {
                m.voices.remove(k);
                m.free(id);
            }
        }
    }

    /// Updates a voice's volume, pitch and pan; returns false if it has finished.
    pub fn set(&self, id: VoiceId, volume: f32, pitch: f32, pan: [f32; 2]) -> bool {
        let mut m = self.mixer.lock().unwrap();
        match m.voices.iter_mut().find(|v| v.id == id) {
            Some(v) => {
                v.pan = carry_pan(v.pan.map(|g| g * v.volume), pan);
                v.volume = volume;
                v.pitch = pitch;
                true
            }
            None => false,
        }
    }

    pub fn is_playing(&self, id: VoiceId) -> bool {
        self.mixer.lock().unwrap().voices.iter().any(|v| v.id == id)
    }

    pub fn stop(&self, id: VoiceId) {
        self.mixer.lock().unwrap().remove(|v| v.id != id);
    }

    /// The game's pause (the sound manager's vt+0x0C FUN_002074D0 → FUN_0044DF08(1) over the groups DAT_0070F198;
    /// vt+0x10 FUN_00207510 → FUN_0044DF08(0) ends it): a group with `MuteOnPause` gets volume 0 (FUN_0044DD28) and
    /// its voices hold where they are (FUN_0044DE70 sets +0x22, FUN_0044ACA0 pauses them), and no new voice starts in
    /// it. `mask`: bit i for mix group i; 0 resumes.
    pub fn set_pause_mask(&self, mask: u16) {
        self.mixer.lock().unwrap().pause_mask = mask;
    }

    /// Keeps a voice out of [`Audio::set_pause_mask`].
    pub fn exempt_from_pause(&self, id: VoiceId) {
        if let Some(v) = self.mixer.lock().unwrap().voices.iter_mut().find(|v| v.id == id) {
            v.exempt = true;
        }
    }

    /// Stops every voice but `keep` (the career map's FUN_00207068 over the voice list DAT_00619328, vt+0x20).
    pub fn stop_all_except(&self, keep: &[VoiceId]) {
        self.mixer.lock().unwrap().remove(|v| keep.contains(&v.id));
    }

    /// Pauses a voice where it is (vt+0x18 FUN_0044A578); it still counts as playing.
    pub fn pause(&self, id: VoiceId) {
        if let Some(v) = self.mixer.lock().unwrap().voices.iter_mut().find(|v| v.id == id) {
            v.paused = true;
        }
    }

    /// Resumes a paused voice (vt+0x1C FUN_0044A5E0).
    pub fn resume(&self, id: VoiceId) {
        if let Some(v) = self.mixer.lock().unwrap().voices.iter_mut().find(|v| v.id == id) {
            v.paused = false;
        }
    }

    pub fn set_group_volume(&self, group: Group, volume: f32) {
        let mut m = self.mixer.lock().unwrap();
        match group {
            Group::Music => m.music = volume,
            Group::Effects => m.effects = volume,
            Group::Own => {}
        }
    }

    /// The sound a stream voice goes on with, in the same voice and without a gap, when the playing one ends; the last
    /// one given counts (AUDVAG command 0x2014).
    pub fn set_next(&self, id: VoiceId, sound: &Sound) {
        if let Some(v) = self.mixer.lock().unwrap().voices.iter_mut().find(|v| v.id == id) {
            v.next = Some(sound.clone());
        }
    }

    /// Mix group `mix`'s volume factor.
    pub fn mix_volume(&self, mix: usize) -> f32 {
        self.mixer.lock().unwrap().mix[mix].0
    }

    /// The Music group's level without the user's slider (port-only), which the game's own tests do not know.
    pub fn music_group_level(&self) -> f32 {
        let m = self.mixer.lock().unwrap();
        m.music * m.mix[0].0
    }

    /// The Music group's level now: its volume, its mix factor and the user's slider (FUN_00208678's reading).
    pub fn music_level(&self) -> f32 {
        let m = self.mixer.lock().unwrap();
        m.music * m.user[1] * m.mix[0].0
    }

    /// User volume sliders 0..1 (master, music, effects), on top of the game's mixer levels.
    pub fn set_user_volumes(&self, master: f32, music: f32, effects: f32) {
        self.mixer.lock().unwrap().user = [master, music, effects];
    }

    /// Mixes `seconds` of audio offline (no device) into interleaved stereo f32, for tests.
    pub fn render_offline(&self, seconds: f32, rate: u32) -> Vec<f32> {
        let mut m = self.mixer.lock().unwrap();
        let saved = m.output_rate;
        m.output_rate = rate as f32;
        let mut out = vec![0.0; (seconds * rate as f32) as usize * 2];
        m.mix(&mut out, 2);
        m.output_rate = saved;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_stops_all_but_the_kept_voices_and_a_paused_one_waits() {
        let sound = |v: i16| Sound { pcm: vec![v; 100].into(), channels: 1, rate: 24000, loop_start: None };
        let a = Audio::offline();
        let kept = a.play(&sound(0x4000), Group::Effects, 1.0, 1.0, [1.0, 1.0]);
        let paused = a.play(&sound(0x2000), Group::Effects, 1.0, 1.0, [1.0, 1.0]);
        let gone = a.play(&sound(0x1000), Group::Effects, 1.0, 1.0, [1.0, 1.0]);
        a.stop_all_except(&[kept, paused]);
        a.pause(paused);
        assert!(!a.is_playing(gone));
        let out = a.render_offline(0.01, 24000);
        assert_eq!(out[0], 0.5);
        assert!(!a.is_playing(kept) && a.is_playing(paused));
        a.resume(paused);
        let out = a.render_offline(0.01, 24000);
        assert_eq!((out[0], out[196], out[200]), (0.25, 0.25, 0.0));
        assert!(!a.is_playing(paused));
    }

    #[test]
    fn the_pause_holds_its_groups_and_starts_nothing_in_them() {
        let sound = |v: i16| Sound { pcm: vec![v; 100].into(), channels: 1, rate: 24000, loop_start: None };
        let a = Audio::offline();
        let held = a.play_mixed(&sound(0x4000), Group::Effects, 2, 1.0, 1.0, [1.0, 1.0], None);
        let menu = a.play_mixed(&sound(0x2000), Group::Effects, 10, 1.0, 1.0, [1.0, 1.0], None);
        a.set_pause_mask(!(1 << 10));
        let refused = a.play_mixed(&sound(0x1000), Group::Effects, 2, 1.0, 1.0, [1.0, 1.0], None);
        assert!(!a.is_playing(refused));
        let out = a.render_offline(0.01, 24000);
        assert_eq!(out[0], 0.25);
        assert!(a.is_playing(held) && !a.is_playing(menu));
        a.set_pause_mask(0);
        let out = a.render_offline(0.01, 24000);
        assert_eq!(out[0], 0.5);
    }

    #[test]
    fn a_chained_stream_follows_without_a_gap() {
        let sound = |v: i16, n: usize, channels: u16| Sound { pcm: vec![v; n * channels as usize].into(), channels: channels as _, rate: 24000, loop_start: None };
        let a = Audio::offline();
        let id = a.play_mixed(&sound(0x2000, 100, 2), Group::Effects, 9, 1.0, 1.0, [1.0, 1.0], None);
        a.set_next(id, &sound(0x1000, 100, 1));
        a.set_next(id, &sound(0x4000, 100, 1));
        let out = a.render_offline(0.01, 24000);
        let at = |frame: usize| out[frame * 2];
        assert_eq!((at(98), at(99), at(197)), (0.25, 0.5, 0.5));
        assert_eq!(at(199), 0.0);
        assert!(!a.is_playing(id));
    }

    #[test]
    fn a_load_screen_clip_loops_at_its_padded_size_and_keeps_its_level() {
        let data: Vec<u8> = std::iter::repeat_n(0x4000i16.to_le_bytes(), 300).flatten().collect();
        let s = looped_raw(&data, 24000);
        assert_eq!((s.frames(), s.loop_start, s.pcm[299], s.pcm[300]), (512, Some(0), 0x4000, 0));
        let a = Audio::offline();
        a.set_group_volume(Group::Music, 0.5);
        assert_eq!(a.music_level(), 0.5);
        a.play_mixed(&s, Group::Own, u8::MAX, a.music_level(), 1.0, [1.0, 1.0], None);
        a.set_group_volume(Group::Music, 0.0);
        let out = a.render_offline(0.05, 24000);
        let at = |frame: usize| out[frame * 2];
        assert!((at(100) - 0.25).abs() < 1e-3, "{}", at(100));
        assert_eq!(at(400), 0.0);
        assert!((at(512 + 100) - 0.25).abs() < 1e-3, "the second time round: {}", at(612));
    }

    /// SCREAM's table entries (0x111DC): k = 0 → (16383, 0), 90 → (11584, 11584), 179 → (142, 16382), / 16383.
    /// A sound circling the listener: the side negated behind stays, and in front both take the louder side's sign.
    #[test]
    fn a_moving_pan_keeps_its_polarity() {
        assert_eq!(carry_pan([0.5, 0.5], [0.8, 0.6]), [0.8, 0.6]);
        assert_eq!(carry_pan([0.5, 0.5], [0.8, -0.6]), [0.8, -0.6]);
        assert_eq!(carry_pan([0.8, -0.6], [-0.6, 0.8]), [0.6, -0.8]);
        assert_eq!(carry_pan([-0.6, 0.8], [0.8, -0.6]), [-0.8, 0.6]);
        assert_eq!(carry_pan([0.1, -0.9], [0.2, 0.9]), [-0.2, -0.9]);
        assert_eq!(carry_pan([0.9, -0.1], [0.9, 0.2]), [0.9, 0.2]);
        assert_eq!(carry_pan([-0.2, -0.9], [0.5, 0.5]), [-0.5, -0.5]);
        assert_eq!(carry_pan([-0.2, -0.9], [-0.3, 0.8]), [0.3, -0.8]);
        assert_eq!(carry_pan([-0.9, -0.2], [0.8, -0.3]), [-0.8, 0.3]);
    }

    #[test]
    fn pan_law_matches_scream_table() {
        let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
        assert!(close(pan_gains(-90.0), [1.0, 0.0]));
        assert!(close(pan_gains(0.0), [11584.0 / 16383.0, 11584.0 / 16383.0]));
        assert!(close(pan_gains(89.0), [142.0 / 16383.0, 16382.0 / 16383.0]));
        assert!(close(pan_gains(90.0), [0.0, 1.0]));
        assert!(close(pan_gains(270.0), [1.0, 0.0]));
        // Behind: one side phase-inverted, the smaller one (left on a tie).
        assert!(close(pan_gains(180.0), [-11584.0 / 16383.0, 11584.0 / 16383.0]));
        let g = pan_gains(207.0);
        assert!(g[0] > 0.0 && g[1] < 0.0 && g[1].abs() < g[0]);
        assert!(close(pan_gains(-5.0), pan_gains(355.0)));
    }

    /// The other output modes: mono (1) is full on both sides, stereo (2) keeps the rear unnegated, and the
    /// surround table 0x114AC is linear (k = 45 → (16383, 8190), 89 → (16383, 16198), 91 → (16198, 16383)).
    #[test]
    fn output_modes_follow_scream() {
        let close = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
        assert_eq!(pan_gains_in(1, false, 37.0), [1.0, 1.0]);
        assert!(close(pan_gains_in(2, false, 180.0), [11584.0 / 16383.0, 11584.0 / 16383.0]));
        assert!(close(pan_gains_in(0, true, -45.0), [1.0, 8190.0 / 16383.0]));
        assert!(close(pan_gains_in(0, true, -1.0), [1.0, 16198.0 / 16383.0]));
        assert!(close(pan_gains_in(0, true, 0.0), [1.0, 1.0]));
        assert!(close(pan_gains_in(0, true, 1.0), [16198.0 / 16383.0, 1.0]));
        let g = pan_gains_in(0, true, 180.0);
        assert!(g[0] < 0.0 && g[1] > 0.0);
    }


    #[test]
    fn adpcm_frame_decodes_with_shift_and_end_flag() {
        // filter 0, shift 0: nibble 1 -> 4096, nibble 0xF -> -4096; end flag stops decoding.
        let mut data = vec![0u8; 32];
        data[1] = 1; // end flag on the first frame
        data[2] = 0xF1;
        let (pcm, loop_start) = decode_adpcm(&data);
        assert_eq!(pcm.len(), 28);
        assert_eq!(pcm[0], 4096);
        assert_eq!(pcm[1], -4096);
        assert_eq!(loop_start, None);
    }

    #[test]
    fn looping_voice_keeps_playing_and_one_shot_ends() {
        let audio = Audio { mixer: Arc::new(Mutex::new(Mixer::new(1000.0, 1.0))), _stream: None };
        let tone = Sound { pcm: vec![1000i16; 100].into(), channels: 1, rate: 1000, loop_start: Some(0) };
        let once = Sound { loop_start: None, ..tone.clone() };
        let a = audio.play(&tone, Group::Effects, 1.0, 1.0, CENTRE);
        let b = audio.play(&once, Group::Effects, 1.0, 1.0, CENTRE);
        let out = audio.render_offline(0.5, 1000);
        assert!(out.iter().any(|s| *s > 0.0));
        assert!(audio.is_playing(a));
        assert!(!audio.is_playing(b));
    }

    #[test]
    fn bank_tones_take_scream_voices_by_group() {
        let audio = Audio { mixer: Arc::new(Mutex::new(Mixer::new(1000.0, 1.0))), _stream: None };
        let tone = Sound { pcm: vec![1000i16; 100].into(), channels: 1, rate: 1000, loop_start: Some(0) };
        let play = |group: i8, reverb: bool| audio.play_spu(&tone, Group::Effects, 2, 1.0, 1.0, CENTRE, None, Some(Spu { group, reverb, priority: 50 }));
        let a = play(12, false);
        let b = play(13, false);
        let c = play(0, false);
        assert_eq!((audio.voice_slot(a), audio.voice_slot(b), audio.voice_slot(c)), (Some(0), Some(24), Some(1)));
        // Group 0 fills 2..23 and 25..43 next; the stream voices 44..47 are never handed out.
        let rest: Vec<VoiceId> = (0..41).map(|_| play(0, false)).collect();
        assert_eq!(audio.voice_slot(*rest.last().unwrap()), Some(43));
        // Full: the oldest of the lowest priority goes (here all of one tick: the first), a lower tone does not play.
        let spu = |priority| Some(Spu { group: 0, reverb: false, priority });
        let at = |p| audio.play_spu(&tone, Group::Effects, 2, 1.0, 1.0, CENTRE, None, spu(p));
        assert!(!audio.is_playing(at(49)) && audio.is_playing(a));
        audio.render_offline(0.1, 1000);
        let top = at(127);
        assert_eq!((audio.voice_slot(top), audio.is_playing(a)), (Some(0), false));
        assert_eq!((audio.voice_slot(at(50)), audio.is_playing(c)), (Some(1), false), "the next oldest of 50");
        let c = at(50);
        assert_eq!(audio.voice_slot(c), Some(2), "the one just started is younger");
        assert!(audio.is_playing(b) && audio.is_playing(top));
        // A stopped voice frees its SPU voice for the next tone.
        audio.stop(c);
        assert_eq!(audio.voice_slot(play(0, false)), Some(2));
        // Core 0 voices always reach the reverb, core 1 voices by the tone's bit, streams never.
        assert!(routes_to_reverb(5, false) && !routes_to_reverb(30, false) && routes_to_reverb(30, true));
    }

    #[test]
    fn reverb_adds_a_tail_after_a_tone_stops() {
        let audio = Audio { mixer: Arc::new(Mutex::new(Mixer::new(48000.0, 1.0))), _stream: None };
        let tone = Sound { pcm: vec![8000i16; 4800].into(), channels: 1, rate: 48000, loop_start: None };
        let tail = |audio: &Audio| {
            audio.play_spu(&tone, Group::Effects, 2, 1.0, 1.0, CENTRE, None, Some(Spu { group: 12, reverb: false, priority: 50 }));
            let out = audio.render_offline(0.5, 48000);
            out[48000 * 2 / 10 + 200..].iter().map(|s| s.abs()).fold(0.0f32, f32::max)
        };
        assert_eq!(tail(&audio), 0.0, "no type yet: the effect is off");
        audio.set_reverb_depth(0.86);
        audio.set_reverb_type(1);
        assert!(tail(&audio) > 0.001, "room on: the core-0 tone rings on");
    }

    #[test]
    fn envelope_attacks_sustains_and_releases() {
        // A common shipped envelope: ADSR1 0x80FF (exponential attack, rate 0: +7 << 11 per sample, every 4th sample
        // above 0x6000; sustain level full), ADSR2 0x9FC8 (sustain held: rate 0x7F; linear release, rate 8·4 = 32:
        // −8 << 3 = −64 per sample).
        let mut e = Envelope::new(Adsr { adsr1: 0x80FF, adsr2: 0x9FC8 });
        let mut n = 0;
        while e.phase == Phase::Attack {
            e.tick();
            n += 1;
        }
        assert_eq!(e.phase, Phase::Sustain);
        assert_eq!(n, 6, "14336, 28672 (> 0x6000), then one step of 4 samples to 0x7FFF");
        for _ in 0..1000 {
            e.tick();
        }
        assert_eq!(e.phase, Phase::Sustain);
        assert_eq!(e.level, 0x7FFF);
        e.key_off();
        let mut n = 0;
        while e.phase != Phase::Off {
            e.tick();
            n += 1;
        }
        assert_eq!(n, 512, "0x7FFF / 64 samples, ~10.7 ms");
    }

    #[test]
    fn exponential_attack_slows_above_0x6000() {
        // ADSR1 0xA8FF: exponential attack, shift 10, step +7 → +14 per sample, then a quarter of the rate above 0x6000.
        let mut e = Envelope::new(Adsr { adsr1: 0xA8FF, adsr2: 0x9FC8 });
        let mut n = 0;
        while e.phase == Phase::Attack {
            e.tick();
            n += 1;
        }
        // 1,756 steps to pass 0x6000 (24,584), then 585 steps of 4 samples to 0x7FFF: 4,096 samples (85 ms).
        assert_eq!(n, 1756 + 585 * 4);
    }
}

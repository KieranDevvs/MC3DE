//! The SCREAM (989snd) grain sequencer, ported from SCREAM.IRX (docs/formats/audio.md "SCREAM grain sequencer").
//!
//! A bank sound is a program of grains. Each grain waits its delay (in 1/240 s ticks, the IOP timer SCREAM sets up
//! at 0x6A18: 1,000,000 µs / 240) and then runs; the dispatcher 0x5784 calls the handler from the table at 0x10E88
//! by the grain's type byte. This module is the logic only: it emits [`Event`]s that the caller turns into voices.

use std::sync::Mutex;
use std::sync::atomic::{AtomicI8, Ordering};

/// Sequencer ticks per second (SCREAM.IRX 0x6BC8 returns 240; the timer compare is the 1 s clock / 240).
pub const TICK_RATE: u32 = 240;

/// One grain (SBlk grain table: u32 data (24 bits) | type << 24, u16 delay), with the exporter's resolved tone / child.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grain {
    pub kind: u8,
    pub data: u32,
    pub delay: u16,
    /// Tone grains (1, 9): index in the sound's tones, −1 when the waveform is missing.
    pub tone: i32,
    /// Child-sound grains (5): the sound index in the same bank, and its play volume / pan (encoded like a tone's).
    pub child: i32,
    pub volume: i32,
    pub pan: i32,
    /// LFO grains (4): the record's last word (child / volume / pan / extra hold its four words).
    pub extra: i32,
}

impl Grain {
    fn b(&self, k: u32) -> i8 {
        (self.data >> (8 * k)) as u8 as i8
    }

    /// An LFO grain's 16-byte record.
    fn lfo_record(&self) -> [u8; 16] {
        let mut r = [0u8; 16];
        for (k, w) in [self.child, self.volume, self.pan, self.extra].iter().enumerate() {
            r[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes());
        }
        r
    }
}

/// What a grain asks the voice layer to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Start tone `tone` (index in the sound's tones) at a resolved volume (0-127) and pan (0-359 degrees).
    KeyOn { tone: usize, volume: u8, pan: i32 },
    /// Key off the sound's voices (0x5784 type 0x29 → 0xD744).
    KeyOffAll,
    /// Stop the sound's voices at once (type 0x2A → 0xD8A4).
    KillAll,
    /// The sound's pitch bend changed (−32768..32767; 0x5D04 then 0x5E1C re-pitches every voice).
    Bend(i16),
    /// The LFOs changed the sound's volume / pan (0x58DC) or pitch (0x5E1C): see [`Sequencer::modulation`].
    Modulate,
    /// Start child sound `sound` of the same bank with a play volume (0-127) (type 5, 0x5300). `pan` is the grain's,
    /// which SCREAM stores (+0x0E) but does not use: the child takes the parent's pan (0x3730).
    Child { sound: usize, volume: u8, pan: i32 },
}

/// SCREAM's rand() (0x8FBC): an R250 shift-register generator over 250 u16 words, x[i] ^= x[(i + 103) mod 250].
/// The seeding routine (0x8EA8) is never called, so the state is the IRX's static table (0x10FE0, exported as
/// `scream_rand.bin`) with index 0.
pub struct R250 {
    state: [u16; 250],
    index: usize,
}

impl R250 {
    pub fn new(state: [u16; 250]) -> R250 {
        R250 { state, index: 0 }
    }

    pub fn next(&mut self) -> u16 {
        let i = self.index;
        let j = if i < 147 { i + 103 } else { i - 147 };
        self.state[i] ^= self.state[j];
        self.index = if i < 249 { i + 1 } else { 0 };
        self.state[i]
    }
}

/// The IOP-wide state the handlers share: rand() and the 32 global registers (0x10E68..0x10E87).
pub struct Globals {
    pub rand: Option<R250>,
    pub regs: [i8; 32],
}

/// Global state, shared by every sound as on the IOP.
pub static GLOBALS: Mutex<Globals> = Mutex::new(Globals { rand: None, regs: [0; 32] });

/// Installs SCREAM's rand table (`scream_rand.bin`, 250 little-endian u16).
pub fn set_rand_table(bytes: &[u8]) {
    if bytes.len() < 500 {
        return;
    }
    let mut state = [0u16; 250];
    for (k, w) in state.iter_mut().enumerate() {
        *w = u16::from_le_bytes([bytes[2 * k], bytes[2 * k + 1]]);
    }
    GLOBALS.lock().unwrap().rand = Some(R250::new(state));
}

fn rand() -> u16 {
    let mut g = GLOBALS.lock().unwrap();
    match &mut g.rand {
        Some(r) => r.next(),
        // Without the exported table (re-export with `mc3de audio`), fall back to a fixed non-zero table.
        None => {
            let mut state = [0u16; 250];
            let mut x = 1u32;
            for w in &mut state {
                x = x.wrapping_mul(0x015A_4E35).wrapping_add(1);
                *w = (x >> 16) as u16;
            }
            let mut r = R250::new(state);
            let v = r.next();
            g.rand = Some(r);
            v
        }
    }
}

/// A sound's program state shared by every play of it: rand-play's last pick and play-cycle's counter live in the
/// grain record itself (byte 2), so they carry over between plays.
pub struct Program {
    pub grains: Vec<Grain>,
    /// The sound record's volume byte (+0x00), which scales a volume LFO.
    pub sound_volume: i32,
    /// Each tone's (volume, pan) fields, resolved when it starts.
    pub tones: Vec<(i32, i32)>,
    memo: Vec<AtomicI8>,
}

impl Program {
    pub fn new(grains: Vec<Grain>, tones: Vec<(i32, i32)>) -> Program {
        let memo = grains.iter().map(|g| AtomicI8::new(g.b(2))).collect();
        Program { grains, tones, memo, sound_volume: 127 }
    }

    pub fn with_volume(mut self, volume: i32) -> Program {
        self.sound_volume = volume;
        self
    }
}

/// One of a sound's four LFOs (handler +0x54 + 0x30·k), set up by an LFO grain (type 4, 0x4464) and run every tick
/// (0x2108 → 0x1CA8) after the grains.
#[derive(Clone, Copy, Debug, Default)]
struct Lfo {
    /// Shape (+0x00): 0 none, 1 cosine, 2 square, 3 triangle, 4 saw, 5 random.
    shape: u8,
    /// Target (+0x02): 0 off, 1 volume, 2 pan, 3 pitch, 4 bend, 5 another LFO's rate, 6 another LFO's depth.
    target: u8,
    /// The LFO a target 5 / 6 acts on (+0x03).
    setting: u8,
    /// Flags (+0x04): bit 0 inverts the wave, bit 1 starts at a random phase.
    flags: u8,
    /// Depth (+0x06, 0-1024 = full) and its base (+0x08) that target 6 modulates.
    depth: u32,
    depth_base: u32,
    /// Phase (+0x0C, 27 bits used: x = phase >> 16 in 0..2047), step per half tick (+0x10) and its base (+0x14).
    phase: i32,
    step: u32,
    step_base: u32,
    /// Square duty in 0..2047 (+0x18), or the random shape's held value.
    held: i32,
    /// Random shape: which half last drew (+0x1C).
    half: i32,
    /// Output scale for the target (+0x20, 0x21A4).
    scale: i32,
    active: bool,
}

/// Effects of the LFOs on a sound (handler +0x30 volume, +0x34 pan, +0x38 bend, +0x3C pitch).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Modulation {
    /// Added to the sound's play volume (0-127 units, ≤ 0).
    pub volume: i32,
    /// Added to the pan (degrees).
    pub pan: i32,
    /// Added to the bend (clamped with it to −32768..32767).
    pub bend: i32,
    /// Added to the pitch (1/128 semitones).
    pub pitch: i32,
}

impl Lfo {
    /// The wave at x = phase >> 16 (0..2047), from the shape table at 0x10E50.
    fn wave(&mut self, x: i32) -> i32 {
        match self.shape {
            // 0x1904: a 2048-entry table at 0xFE48 that is exactly trunc(32767·cos(2πx/2048)).
            1 => (32767.0 * (std::f64::consts::TAU * x as f64 / 2048.0).cos()) as i32,
            // 0x1920: +32767 below the duty, −32767 above.
            2 => {
                if x < self.held {
                    32767
                } else {
                    -32767
                }
            }
            // 0x1940: triangle starting at 0 rising.
            3 => {
                if x < 512 {
                    x * 32767 / 512
                } else if x < 1536 {
                    32767 - (x - 512) * 32767 * 2 / 1024
                } else {
                    (x - 1536) * 32767 / 512 - 32767
                }
            }
            // 0x19BC: saw, 0 → 32767 over the first half, then −32767 → 0.
            4 => {
                if x < 1024 {
                    x * 32767 / 1023
                } else {
                    (x - 1024) * 32767 / 1024 - 32767
                }
            }
            // 0x1A14: sample and hold, a new value each half cycle.
            5 => {
                if x < 1024 {
                    if self.half == 1 {
                        self.half = 0;
                        self.held = ((rand() & 0x7FFF) as i32 - 16383) * 2;
                    }
                } else if self.half == 0 {
                    self.half = 1;
                    self.held = Self::random_low();
                }
                self.held
            }
            _ => 0,
        }
    }

    /// The second-half draw of the random shape (also its start, 0x1AAC): −(rand & 0x7FFF) · (rand & 1).
    fn random_low() -> i32 {
        let a = (rand() & 0x7FFF) as i32;
        let b = (rand() & 1) as i32;
        -a * b
    }

    /// The target's scale (0x21A4) from the depth: volume = sound volume · depth / 1024, pan = depth·45 / 256
    /// degrees, pitch = depth·381 / 64 (1/128 semitones), bend = depth·32767 / 1024; LFO targets use none.
    fn rescale(&mut self, sound_volume: i32) {
        let d = self.depth as i32;
        self.scale = match self.target {
            1 => (sound_volume * d) >> 10,
            2 => (d * 45) >> 8,
            3 => (d * 381) >> 6,
            4 => (d * 32767) >> 10,
            _ => 0,
        };
    }
}

/// LFOs running on the IOP: SCREAM keeps at most 10 in its active list (0x1C0C).
const MAX_ACTIVE_LFOS: u32 = 10;
static ACTIVE_LFOS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// One playing sound's sequencer (the handler fields +0x40 wait, +0x42 index, +0x44..+0x47 registers, +0x48 / +0x4A /
/// +0x4C block state, +0x3A bend).
#[derive(Debug)]
pub struct Sequencer {
    index: i32,
    wait: i32,
    in_block: bool,
    block_left: i32,
    block_skip: i32,
    pub regs: [i8; 4],
    pub bend: i16,
    finished: bool,
    lfos: [Lfo; 4],
    /// What the LFOs add to the sound's volume, pan, bend and pitch.
    pub modulation: Modulation,
}

impl Drop for Sequencer {
    fn drop(&mut self) {
        self.stop_lfos();
    }
}

impl Sequencer {
    /// Starts a sound (0x3600): index 0, the first grain's delay, registers from the play call (0 by default), then
    /// runs every grain that is due now.
    pub fn start(program: &Program, regs: [i8; 4], out: &mut Vec<Event>) -> Sequencer {
        Self::start_with(program, regs, 0, out)
    }

    /// Starts with a pitch bend already set (a child sound inherits its parent's: 0x5300 passes +0x3A with flag 0x20).
    pub fn start_with(program: &Program, regs: [i8; 4], bend: i16, out: &mut Vec<Event>) -> Sequencer {
        let mut s = Sequencer { index: 0, wait: 0, in_block: false, block_left: 0, block_skip: 0, regs, bend, finished: false, lfos: [Lfo::default(); 4], modulation: Modulation::default() };
        match program.grains.first() {
            None => s.finished = true,
            Some(g) => {
                s.wait = g.delay as i32;
                if s.wait == 0 {
                    s.run(program, false, out);
                }
            }
        }
        s
    }

    /// True once the sound has ended (its program ran out with no voice left, or a grain stopped it).
    /// The voices' bend: the grains' plus the LFOs', clamped (0x5E1C).
    pub fn effective_bend(&self) -> i16 {
        (self.bend as i32 + self.modulation.bend).clamp(-32768, 32767) as i16
    }

    /// Stops the sound's LFOs (0x1B44, when it ends).
    fn stop_lfos(&mut self) {
        for l in &mut self.lfos {
            if l.active {
                l.active = false;
                ACTIVE_LFOS.fetch_sub(1, Ordering::Relaxed);
            }
        }
    }

    /// Sets up LFO record `r` (0x4464) and starts it (0x1AAC).
    fn setup_lfo(&mut self, program: &Program, r: [u8; 16], out: &mut Vec<Event>) {
        let k = (r[0] & 3) as usize;
        let u16_at = |o: usize| u16::from_le_bytes([r[o], r[o + 1]]) as u32;
        let l = &mut self.lfos[k];
        l.target = r[1];
        if r[1] == 0 {
            if l.active {
                l.active = false;
                ACTIVE_LFOS.fetch_sub(1, Ordering::Relaxed);
            }
            l.shape = 0;
            return;
        }
        l.shape = r[3];
        l.setting = r[2];
        l.flags = r[8];
        l.depth = u16_at(6);
        l.depth_base = l.depth;
        l.step = u32::from_le_bytes([r[12], r[13], r[14], r[15]]);
        l.step_base = l.step;
        l.held = if l.shape == 2 { u16_at(4) as i32 } else { 0 };
        l.half = 0;
        l.phase = if l.flags & 2 != 0 { ((rand() & 0x7FF) as i32) << 16 } else { (u16_at(10) as i32) << 16 };
        if l.shape == 5 {
            l.held = Lfo::random_low();
            l.half = 1;
        }
        l.rescale(program.sound_volume);
        if !l.active {
            if ACTIVE_LFOS.load(Ordering::Relaxed) >= MAX_ACTIVE_LFOS {
                return;
            }
            ACTIVE_LFOS.fetch_add(1, Ordering::Relaxed);
            l.active = true;
        }
        self.step_lfo(k, program, out);
    }

    /// One tick of LFO k (0x1CA8): the wave at the phase before this step, inverted with flag 0, applied to its target.
    fn step_lfo(&mut self, k: usize, program: &Program, out: &mut Vec<Event>) {
        let l = &mut self.lfos[k];
        let x = l.phase >> 16;
        let mut p = l.phase.wrapping_add(l.step.wrapping_mul(2) as i32);
        if p > 0x7FF_FFFF {
            p = p.wrapping_add(0xF800_0000u32 as i32);
        }
        l.phase = p;
        let mut v = l.wave(x);
        if l.flags & 1 != 0 {
            v = -v;
        }
        let (target, scale, depth, setting) = (l.target, l.scale, l.depth, (l.setting & 3) as usize);
        let before = self.modulation;
        match target {
            1 => self.modulation.volume = ((v - 32767) * scale) >> 16,
            2 => self.modulation.pan = (scale * v) >> 15,
            3 => self.modulation.pitch = (v * scale) >> 15,
            4 => self.modulation.bend = (v * scale) >> 15,
            5 => {
                let o = &mut self.lfos[setting];
                let delta = (((o.step_base >> 8).wrapping_mul(depth) >> 10) as i32).wrapping_mul(v) >> 15;
                o.step = o.step_base.wrapping_add((delta << 8) as u32);
            }
            6 => {
                let o = &mut self.lfos[setting];
                let delta = ((o.depth_base.wrapping_mul(depth) >> 10) as i32).wrapping_mul(v) >> 15;
                o.depth = (o.depth_base as i32 + delta) as u16 as u32;
                o.rescale(program.sound_volume);
            }
            _ => {}
        }
        if self.modulation != before {
            out.push(Event::Modulate);
        }
    }

    /// The LFO pass of a tick (0x2108, after the grains in the timer routine 0xBEE0).
    fn tick_lfos(&mut self, program: &Program, out: &mut Vec<Event>) {
        for k in 0..4 {
            if self.lfos[k].active {
                self.step_lfo(k, program, out);
            }
        }
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    /// One 1/240 s tick (0x3D00): with the program done, the sound ends when no voice plays; otherwise the wait counts
    /// down and the grains that come due run. `voices` = any of the sound's voices or children still plays.
    pub fn tick(&mut self, program: &Program, voices: bool, out: &mut Vec<Event>) {
        if self.finished {
            return;
        }
        if self.index == -1 {
            if !voices {
                self.finished = true;
            }
        } else {
            self.wait -= 1;
            if self.wait <= 0 {
                self.run(program, voices, out);
            }
        }
        if self.finished {
            self.stop_lfos();
        } else {
            self.tick_lfos(program, out);
        }
    }

    /// Runs grains while they are due (0x5784, looped by its callers while the wait is 0).
    fn run(&mut self, program: &Program, mut voices: bool, out: &mut Vec<Event>) {
        while self.step(program, &mut voices, out) && self.wait <= 0 {}
    }

    /// One pass of the dispatcher (0x5784): runs grain `index`, then moves on and loads the next grain's wait.
    /// Returns false once the sound ended or ran past its last grain.
    fn step(&mut self, program: &Program, voices: &mut bool, out: &mut Vec<Event>) -> bool {
        let n = program.grains.len() as i32;
        let before = out.len();
        let ret = self.exec(program, *voices, out);
        if out[before..].iter().any(|e| matches!(e, Event::KeyOn { .. } | Event::Child { .. })) {
            *voices = true;
        }
        if out[before..].iter().any(|e| matches!(e, Event::KeyOffAll | Event::KillAll)) {
            *voices = false;
        }
        if ret < 0 {
            self.finished = true;
            return false;
        }
        if self.in_block {
            self.block_left -= 1;
            if self.block_left == 0 {
                self.index += self.block_skip;
                self.in_block = false;
            }
        }
        self.index += 1;
        if self.index > n - 1 {
            if *voices {
                self.index = -1;
            } else {
                self.finished = true;
            }
            return false;
        }
        self.wait = program.grains[self.index as usize].delay as i32 + ret;
        true
    }

    /// A stop that is not immediate (0xB068 → 0x3E00). With an on-stop marker (grain 0x2B) the sound's voices are
    /// keyed off and every grain after the marker runs at once, waits ignored; the sound then lives on while voices
    /// play (returns true). Without a marker, or with no voice left, the sound ends (false) and the caller keys its
    /// voices off into their release (0xD744).
    pub fn stop(&mut self, program: &Program, out: &mut Vec<Event>) -> bool {
        let marker = program.grains.iter().position(|g| g.kind == 0x2B);
        if let (Some(m), false) = (marker, self.finished) {
            out.push(Event::KeyOffAll);
            self.index = m as i32 + 1;
            let mut voices = false;
            if self.index < program.grains.len() as i32 {
                while self.step(program, &mut voices, out) {}
            }
            if voices && !self.finished {
                self.index = -1;
                return true;
            }
        }
        self.finished = true;
        self.stop_lfos();
        false
    }

    fn reg(&self, r: i8) -> i8 {
        if r >= 0 {
            self.regs.get(r as usize).copied().unwrap_or(0)
        } else {
            GLOBALS.lock().unwrap().regs.get((!r) as usize).copied().unwrap_or(0)
        }
    }

    fn set_reg(&mut self, r: i8, v: i8) {
        if r >= 0 {
            if let Some(x) = self.regs.get_mut(r as usize) {
                *x = v;
            }
        } else if let Some(x) = GLOBALS.lock().unwrap().regs.get_mut((!r) as usize) {
            *x = v;
        }
    }

    /// A tone's or child's volume field: ≥ 0 the value; −1..−4 register 0-3; −5 random 0-127; below, global −v − 6.
    fn field(&self, v: i32, random: impl FnOnce() -> i32) -> i32 {
        match v {
            v if v >= 0 => v,
            -4..=-1 => self.regs[(!v) as usize] as i32,
            -5 => random(),
            v => GLOBALS.lock().unwrap().regs.get((-v - 6) as usize).copied().unwrap_or(0) as i32,
        }
    }

    /// Scales a register value (−128..127) to degrees as the pan fields do: v·360/127.
    fn pan_from_reg(v: i32) -> i32 {
        v * 360 / 127
    }

    /// Finds grain `kind` with byte 0 = `id` (markers).
    fn find_marker(program: &Program, id: i8) -> Option<usize> {
        program.grains.iter().position(|g| g.kind == 0x23 && g.b(0) == id)
    }

    /// Runs grain `self.index`; returns extra ticks of wait, or −1 to end the sound.
    fn exec(&mut self, program: &Program, voices: bool, out: &mut Vec<Event>) -> i32 {
        let i = self.index as usize;
        let g = program.grains[i];
        match g.kind {
            // Tone (0x3F74): volume (the tone's, or a register / random / global; negative → 0), pan (wrapped).
            1 | 9 => {
                if let Some(&(v, p)) = usize::try_from(g.tone).ok().and_then(|t| program.tones.get(t)) {
                    let (volume, pan) = self.resolve_tone(v, p);
                    out.push(Event::KeyOn { tone: g.tone as usize, volume, pan });
                }
                0
            }
            // Child sound (0x5300): volume |v| clamped to 127; pan as given, or a register scaled to degrees, or
            // random 0-359.
            5 => {
                if g.child >= 0 {
                    let volume = self.field(g.volume, || (rand() & 0x7F) as i32).unsigned_abs().min(127) as u8;
                    let pan = if g.pan >= 0 {
                        g.pan
                    } else if g.pan == -5 {
                        (rand() % 360) as i32
                    } else {
                        Self::pan_from_reg(self.field(g.pan, || 0).abs().min(127))
                    };
                    out.push(Event::Child { sound: g.child as usize, volume, pan });
                }
                0
            }
            // Unused handler slots (0x5754: error 0x5F).
            10..=19 => -1,
            // Null, loop start, marker (no-ops).
            0x14 | 0x15 | 0x23 => 0,
            // Loop end (0x459C): back to the nearest loop start before it.
            0x16 => match program.grains[..i].iter().rposition(|x| x.kind == 0x15) {
                Some(j) => {
                    self.index = j as i32 - 1;
                    0
                }
                None => -1,
            },
            // Loop continue (0x462C): on past the next loop end.
            0x17 => match program.grains[i + 1..].iter().position(|x| x.kind == 0x16) {
                Some(j) => {
                    self.index = (i + 1 + j) as i32;
                    0
                }
                None => -1,
            },
            // Stop.
            0x18 => -1,
            // Random play (0x4714): byte 0 = options n, byte 1 = grains per option m, byte 2 = last pick (never
            // repeated). Plays option r's m grains, then skips the rest.
            0x19 => {
                if self.in_block {
                    return -1;
                }
                let n = g.b(0) as i32;
                if n == 0 {
                    return -1;
                }
                let mut r = (rand() as i32) % n;
                if r == program.memo[i].load(Ordering::Relaxed) as i32 {
                    r += 1;
                    if r == n {
                        r = 0;
                    }
                }
                program.memo[i].store(r as i8, Ordering::Relaxed);
                self.block(g.b(1) as i32, n, r);
                0
            }
            // Play cycle (0x4E90): as random play, taking the options in turn.
            0x27 => {
                if self.in_block {
                    return -1;
                }
                let n = g.b(0) as i32;
                let r = program.memo[i].load(Ordering::Relaxed) as i32;
                let next = if r + 1 == n { 0 } else { r + 1 };
                program.memo[i].store(next as i8, Ordering::Relaxed);
                self.block(g.b(1) as i32, n, r);
                0
            }
            // Random delay (0x4824): rand() % (data + 1) extra ticks.
            0x1A => (rand() as u32 % (g.data + 1)) as i32,
            // Random pitch bend (0x4870): a uniform bend in [−32768, 32766] scaled by byte 0 percent.
            0x1B => {
                let r = rand() as i32 % 32767;
                let v = r * 65535 / 32767 - 32768;
                self.bend = (v * g.b(0) as i32 / 100) as i16;
                out.push(Event::Bend(self.bend));
                0
            }
            // Pitch bend (0x4938): byte 0 as a fraction of full bend (−128 → −32768, 127 → 32767).
            0x1C => {
                let b = g.b(0) as i32;
                self.bend = if b < 0 { (b * 256) as i16 } else { (b * 32767 / 127) as i16 };
                out.push(Event::Bend(self.bend));
                0
            }
            // Pitch bend by (0x49B0): adds byte 0's bend, clamped.
            0x1D => {
                let b = g.b(0) as i32 * 32767 / 127;
                self.bend = (self.bend as i32 + b).clamp(-32768, 32767) as i16;
                out.push(Event::Bend(self.bend));
                0
            }
            // Set register (0x4A34): reg[byte 0] = byte 1.
            0x1E => {
                self.set_reg(g.b(0), g.b(1));
                0
            }
            // Set register random (0x4A70): reg[byte 0] = rand() % (byte 2 − byte 1 + 1) + byte 1.
            0x1F => {
                let span = g.b(2) as i32 - g.b(1) as i32 + 1;
                if span == 0 {
                    return 0;
                }
                let v = (rand() as i32).rem_euclid(span.abs()) * span.signum() + g.b(1) as i32;
                self.set_reg(g.b(0), v as i8);
                0
            }
            // Increment / decrement register (0x4B04 / 0x4B74), clamped to −128..127.
            0x20 => {
                let v = (self.reg(g.b(0)) as i32 + 1).min(127);
                self.set_reg(g.b(0), v as i8);
                0
            }
            0x21 => {
                let v = (self.reg(g.b(0)) as i32 - 1).max(-128);
                self.set_reg(g.b(0), v as i8);
                0
            }
            // Test register (0x4BE4): the next grain runs only if reg[byte 0] <, = or > byte 2 (byte 1 = 0, 1, 2);
            // otherwise it is skipped.
            0x22 => {
                let x = self.reg(g.b(0));
                let c = g.b(2);
                let pass = match g.b(1) {
                    0 => x < c,
                    1 => x == c,
                    2 => x > c,
                    _ => true,
                };
                if !pass {
                    self.index += 1;
                }
                0
            }
            // Go to marker (0x4CB0) / a random marker in [byte 0, byte 1] (0x4D58).
            0x24 => self.goto(program, g.b(0)),
            0x25 => {
                let span = g.b(1) as i32 - g.b(0) as i32 + 1;
                if span == 0 {
                    return -1;
                }
                let m = (rand() as i32).rem_euclid(span.abs()) * span.signum() + g.b(0) as i32;
                self.goto(program, m as i8)
            }
            // Wait for voices (0x4E54): hold this grain one tick at a time while any voice plays.
            0x26 => {
                if voices {
                    self.index -= 1;
                    1
                } else {
                    0
                }
            }
            // Add to register (0x4F5C): reg[byte 1] += byte 0, clamped.
            0x28 => {
                let v = (self.reg(g.b(1)) as i32 + g.b(0) as i32).clamp(-128, 127);
                self.set_reg(g.b(1), v as i8);
                0
            }
            0x29 => {
                out.push(Event::KeyOffAll);
                0
            }
            0x2A => {
                out.push(Event::KillAll);
                0
            }
            // On-stop marker (0x5030): reached in normal play, the program ends here; what follows runs on stop.
            0x2B => {
                self.index = program.grains.len() as i32 - 1;
                0
            }
            // Copy register (0x5050): reg[byte 1] = reg[byte 0].
            0x2C => {
                let v = self.reg(g.b(0));
                self.set_reg(g.b(1), v);
                0
            }
            // LFO setup (0x4464).
            4 => {
                self.setup_lfo(program, g.lfo_record(), out);
                0
            }
            // 0, 2 and 3 return 0; 6-8 are not used by any shipped bank.
            _ => 0,
        }
    }

    /// Enters a random-play / play-cycle block: option r of n, m grains each.
    fn block(&mut self, m: i32, n: i32, r: i32) {
        self.index += r * m;
        self.block_left = m + 1;
        self.in_block = true;
        self.block_skip = (n - 1 - r) * m;
    }

    fn goto(&mut self, program: &Program, id: i8) -> i32 {
        match Self::find_marker(program, id) {
            Some(j) => {
                self.index = j as i32 - 1;
                0
            }
            None => -1,
        }
    }

    /// Resolves a tone's volume and pan as the tone handler does (0x3F74).
    pub fn resolve_tone(&self, volume: i32, pan: i32) -> (u8, i32) {
        let v = self.field(volume, || (rand() & 0x7F) as i32).clamp(0, 127) as u8;
        let p = match pan {
            p if p >= 0 => p,
            -5 => (rand() % 360) as i32,
            p => Self::pan_from_reg(self.field(p, || 0)),
        };
        (v, p.rem_euclid(360))
    }
}

/// Pitch factor for a bend on a tone with the given ranges (0xE014: bend·range·128 / 32768 below zero, / 32767
/// above, in 1/128 semitones).
pub fn bend_factor(bend: i16, down: i32, up: i32) -> f32 {
    let b = bend as i32;
    let fine = if b < 0 { (down * b * 128) / 32768 } else { (up * b * 128) / 32767 };
    2f32.powf(fine as f32 / (128.0 * 12.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grain(kind: u8, data: u32, delay: u16) -> Grain {
        Grain { kind, data, delay, tone: -1, child: -1, volume: 0, pan: 0, extra: 0 }
    }

    fn tone(t: i32, delay: u16) -> Grain {
        Grain { kind: 1, data: 0, delay, tone: t, child: -1, volume: 0, pan: 0, extra: 0 }
    }

    fn keyons(ev: &[Event]) -> Vec<usize> {
        ev.iter().filter_map(|e| if let Event::KeyOn { tone, .. } = e { Some(*tone) } else { None }).collect()
    }

    #[test]
    fn delays_count_ticks_before_each_grain() {
        let p = Program::new(vec![tone(0, 0), tone(1, 3)], vec![(100, 0); 4]);
        let mut ev = Vec::new();
        let mut s = Sequencer::start(&p, [0; 4], &mut ev);
        assert_eq!(keyons(&ev), vec![0]);
        for _ in 0..2 {
            ev.clear();
            s.tick(&p, true, &mut ev);
            assert!(ev.is_empty());
        }
        s.tick(&p, true, &mut ev);
        assert_eq!(keyons(&ev), vec![1]);
        // Program done: the sound lasts while voices play.
        ev.clear();
        s.tick(&p, true, &mut ev);
        assert!(!s.finished());
        s.tick(&p, false, &mut ev);
        assert!(s.finished());
    }

    #[test]
    fn loop_end_returns_to_loop_start() {
        // loop start, tone 0 (2 ticks), loop end: tone 0 every 2 ticks.
        let p = Program::new(vec![grain(0x15, 0, 0), tone(0, 2), grain(0x16, 0, 0)], vec![(100, 0); 4]);
        let mut ev = Vec::new();
        let mut s = Sequencer::start(&p, [0; 4], &mut ev);
        let mut starts = 0;
        for _ in 0..10 {
            ev.clear();
            s.tick(&p, true, &mut ev);
            starts += keyons(&ev).len();
        }
        assert_eq!(starts, 5);
    }

    #[test]
    fn test_register_skips_the_next_grain() {
        // reg0 = 2; if reg0 == 2 play tone 0; if reg0 < 1 play tone 1.
        let p = Program::new(vec![grain(0x1E, 0x0200, 0), grain(0x22, 0x02_01_00, 0), tone(0, 0), grain(0x22, 0x01_00_00, 0), tone(1, 0)], vec![(100, 0); 4]);
        let mut ev = Vec::new();
        Sequencer::start(&p, [0; 4], &mut ev);
        assert_eq!(keyons(&ev), vec![0]);
    }

    #[test]
    fn random_play_runs_one_option_and_never_repeats() {
        GLOBALS.lock().unwrap().rand = Some(R250::new(std::array::from_fn(|k| (k as u16).wrapping_mul(40503) ^ 0x5A5A)));
        // 3 options of 1 grain each (tones 0, 1, 2), last pick initially 0xFF (none), then tone 3 always.
        let p = Program::new(vec![grain(0x19, 0xFF_01_03, 0), tone(0, 0), tone(1, 0), tone(2, 0), tone(3, 0)], vec![(100, 0); 4]);
        let mut last = None;
        for _ in 0..20 {
            let mut ev = Vec::new();
            Sequencer::start(&p, [0; 4], &mut ev);
            let k = keyons(&ev);
            assert_eq!(k.len(), 2, "{k:?}");
            assert_eq!(k[1], 3);
            assert!(k[0] < 3);
            assert_ne!(Some(k[0]), last);
            last = Some(k[0]);
        }
    }

    #[test]
    fn bend_ranges_scale_the_pitch() {
        assert!((bend_factor(32767, 2, 2) - 2f32.powf(2.0 / 12.0)).abs() < 1e-4);
        assert!((bend_factor(-32768, 12, 2) - 0.5).abs() < 1e-4);
        assert_eq!(bend_factor(0, 5, 5), 1.0);
    }

    #[test]
    fn r250_xors_with_the_word_103_ahead() {
        let mut state = [0u16; 250];
        state[0] = 0x1234;
        state[103] = 0x00FF;
        let mut r = R250::new(state);
        assert_eq!(r.next(), 0x12CB);
    }

    /// Against the exported banks when present (`out/engine/audio`, git-ignored): the 2,726 sounds of the 283 banks
    /// (791 with a real program) run for 10 s; every one starts a tone or child except 42 placeholders (a lone null or
    /// key-off grain) and nested random plays that drew the nested option, and every tone started exists.
    #[test]
    fn every_bank_program_runs() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/engine/audio/banks");
        let Ok(rd) = mc3_assets::fs::read_dir(&dir) else { return };
        let (mut sounds, mut sequenced, mut failed) = (0, 0, 0);
        for e in rd.flatten() {
            let bank = crate::Bank::load(e.path()).unwrap();
            for snd in &bank.sounds {
                sounds += 1;
                if snd.is_simple() {
                    continue;
                }
                sequenced += 1;
                let p = Program::new(snd.grains.clone(), snd.tones.iter().map(|t| (t.volume, t.pan)).collect());
                let mut ev = Vec::new();
                let mut s = Sequencer::start(&p, [0; 4], &mut ev);
                for _ in 0..2400 {
                    s.tick(&p, true, &mut ev);
                }
                for e in &ev {
                    if let Event::KeyOn { tone, .. } = e {
                        assert!(*tone < snd.tones.len());
                    }
                }
                if s.finished() && !ev.iter().any(|e| matches!(e, Event::KeyOn { .. } | Event::Child { .. })) {
                    // Silent: a placeholder (a lone null or key-off grain), or a random-play option that is itself a
                    // random play (SCREAM's in-block error, 0x4728, ends the sound).
                    if snd.grains.iter().all(|g| matches!(g.kind, 0x14 | 0x29)) {
                        failed += 1;
                    } else {
                        assert!(snd.grains.iter().filter(|g| g.kind == 0x19).count() >= 2, "{}: {:?}", e.path().display(), snd.grains);
                    }
                }
            }
        }
        assert_eq!((sounds, sequenced, failed), (2726, 791, 42));
    }

    #[test]
    fn volume_lfo_follows_a_triangle() {
        // LFO 0 on volume, triangle, depth 1024 (full), one cycle per 8 ticks: phase += 2·step = 2^24.
        let mut r = [0u8; 16];
        r[1] = 1;
        r[3] = 3;
        r[6..8].copy_from_slice(&1024u16.to_le_bytes());
        r[12..16].copy_from_slice(&(1u32 << 23).to_le_bytes());
        let w = |k: usize| i32::from_le_bytes(r[4 * k..4 * k + 4].try_into().unwrap());
        let lfo = Grain { kind: 4, data: 0, delay: 0, tone: -1, child: w(0), volume: w(1), pan: w(2), extra: w(3) };
        let p = Program::new(vec![lfo, tone(0, 0)], vec![(100, 0)]).with_volume(127);
        let mut ev = Vec::new();
        let mut s = Sequencer::start(&p, [0; 4], &mut ev);
        // Start evaluates x = 0 (wave 0): volume (0 − 32767)·127 >> 16 = −64.
        let mut seen = vec![s.modulation.volume];
        for _ in 0..8 {
            s.tick(&p, true, &mut ev);
            seen.push(s.modulation.volume);
        }
        // x = 256, 512 (peak: 0), 768, 1024, 1280, 1536 (trough: −127), 1792, back to 0.
        assert_eq!(seen, vec![-64, -32, 0, -32, -64, -96, -127, -96, -64]);
        assert!(ev.contains(&Event::Modulate));
    }

    #[test]
    fn cosine_table_matches_the_irx() {
        let mut l = Lfo { shape: 1, ..Lfo::default() };
        assert_eq!((l.wave(0), l.wave(1), l.wave(512), l.wave(1024)), (32767, 32766, 0, -32767));
    }

    #[test]
    fn stop_runs_the_section_after_the_on_stop_marker() {
        // tone 0 (looping, say), on-stop marker, then tone 1 (a tail) after 50 ticks: normal play never reaches it.
        let p = Program::new(vec![tone(0, 0), grain(0x2B, 0, 0), tone(1, 50)], vec![(100, 0); 2]);
        let mut ev = Vec::new();
        let mut s = Sequencer::start(&p, [0; 4], &mut ev);
        assert_eq!(keyons(&ev), vec![0]);
        ev.clear();
        s.tick(&p, true, &mut ev);
        assert!(ev.is_empty());
        assert!(s.stop(&p, &mut ev));
        assert_eq!(ev[0], Event::KeyOffAll);
        assert_eq!(keyons(&ev), vec![1]);
        // Without a marker a stop just ends the sound.
        let q = Program::new(vec![tone(0, 0)], vec![(100, 0)]);
        let mut t = Sequencer::start(&q, [0; 4], &mut ev);
        assert!(!t.stop(&q, &mut ev));
        assert!(t.finished());
    }
}

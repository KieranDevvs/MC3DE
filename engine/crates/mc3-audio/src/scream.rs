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
}

impl Grain {
    fn b(&self, k: u32) -> i8 {
        (self.data >> (8 * k)) as u8 as i8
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
    /// Start child sound `sound` of the same bank with a play volume (0-127) and pan (degrees) (type 5, 0x5300).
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
    /// Each tone's (volume, pan) fields, resolved when it starts.
    pub tones: Vec<(i32, i32)>,
    memo: Vec<AtomicI8>,
}

impl Program {
    pub fn new(grains: Vec<Grain>, tones: Vec<(i32, i32)>) -> Program {
        let memo = grains.iter().map(|g| AtomicI8::new(g.b(2))).collect();
        Program { grains, tones, memo }
    }
}

/// One playing sound's sequencer (the handler fields +0x40 wait, +0x42 index, +0x44..+0x47 registers, +0x48 / +0x4A /
/// +0x4C block state, +0x3A bend).
#[derive(Clone, Debug)]
pub struct Sequencer {
    index: i32,
    wait: i32,
    in_block: bool,
    block_left: i32,
    block_skip: i32,
    pub regs: [i8; 4],
    pub bend: i16,
    finished: bool,
}

impl Sequencer {
    /// Starts a sound (0x3600): index 0, the first grain's delay, registers from the play call (0 by default), then
    /// runs every grain that is due now.
    pub fn start(program: &Program, regs: [i8; 4], out: &mut Vec<Event>) -> Sequencer {
        let mut s = Sequencer { index: 0, wait: 0, in_block: false, block_left: 0, block_skip: 0, regs, bend: 0, finished: false };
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
            return;
        }
        self.wait -= 1;
        if self.wait <= 0 {
            self.run(program, voices, out);
        }
    }

    /// Runs grains while they are due (0x5784, looped by its callers while the wait is 0).
    fn run(&mut self, program: &Program, mut voices: bool, out: &mut Vec<Event>) {
        let n = program.grains.len() as i32;
        loop {
            let before = out.len();
            let ret = self.exec(program, voices, out);
            if out[before..].iter().any(|e| matches!(e, Event::KeyOn { .. } | Event::Child { .. })) {
                voices = true;
            }
            if out[before..].iter().any(|e| matches!(e, Event::KeyOffAll | Event::KillAll)) {
                voices = false;
            }
            if ret < 0 {
                self.finished = true;
                return;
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
                if voices {
                    self.index = -1;
                } else {
                    self.finished = true;
                }
                return;
            }
            self.wait = program.grains[self.index as usize].delay as i32 + ret;
            if self.wait > 0 {
                return;
            }
        }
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
            // 0 and 2-4 return 0 (4 = LFO setup, not ported: docs/port-checklist.md GU-36); 6-8 are not used by any
            // shipped bank.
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
        Grain { kind, data, delay, tone: -1, child: -1, volume: 0, pan: 0 }
    }

    fn tone(t: i32, delay: u16) -> Grain {
        Grain { kind: 1, data: 0, delay, tone: t, child: -1, volume: 0, pan: 0 }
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
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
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
}

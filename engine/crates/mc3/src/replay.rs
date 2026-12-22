//! The Instant Replay (X-22 / K-05; docs/formats/replay.md): an input recording re-simulated from the race's seed.
//!
//! During a race every frame logs the inputs that feed the simulation (the time warp, the frame step, each human
//! car's quantised controls, and every 30 frames the player's position as a desync check) into a 128 KiB byte
//! stream, each frame packed as a changed-byte mask plus a repeat count (FUN_0042FEA8 / FUN_004300B0). The replay
//! (pause-manager state 3) reloads the race world with the recorded seed and feeds the same bytes back in place of
//! the pads (FUN_004305D0, FUN_0042FDB8).

use crate::vehicle::Controls;
use glam::Vec3;

/// The stream's capacity (FUN_001A3EC8): the app's 0x20000-byte buffer at +0x24.
pub const CAPACITY: usize = 0x20000;
/// FUN_00430398's magic for packing mode 1 (0x66470C; mode 0 would be `RPY0`, 0x664708).
pub const MAGIC: [u8; 4] = *b"RPY1";
/// The frame packet's size (FUN_001BED30 → FUN_0042FCF8(1, n)): 15 bytes, 31 with two players (session +0x50 == 2).
pub fn packet_size(players: usize) -> usize {
    if players == 2 { 0x1F } else { 0x0F }
}

/// The memory stream (FUN_00436018 .. FUN_004361B0): {base, capacity, length} and a cursor.
#[derive(Clone, Debug, Default)]
pub struct Stream {
    data: Vec<u8>,
    cap: usize,
    cursor: usize,
}

impl Stream {
    pub fn new(cap: usize) -> Stream {
        Stream { data: Vec::new(), cap, cursor: 0 }
    }
    /// FUN_00436088: n bytes at the cursor, refused whole (nothing written) when length + n passes the capacity.
    pub fn write(&mut self, b: &[u8]) -> bool {
        if self.cap < self.data.len() + b.len() {
            return false;
        }
        let end = self.cursor + b.len();
        if self.data.len() < end {
            self.data.resize(end, 0);
        }
        self.data[self.cursor..end].copy_from_slice(b);
        self.cursor = end;
        true
    }
    /// FUN_00436018 / FUN_004360F8: one byte, −1 past the length.
    pub fn read_byte(&mut self) -> i32 {
        match self.data.get(self.cursor) {
            Some(&b) => {
                self.cursor += 1;
                b as i32
            }
            None => -1,
        }
    }
    /// FUN_00436198.
    pub fn tell(&self) -> usize {
        self.cursor
    }
    /// FUN_00436178.
    pub fn len(&self) -> usize {
        self.data.len()
    }
    #[cfg(test)]
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }
    /// FUN_004361B0: the cursor unless it stands exactly at the capacity.
    pub fn not_at_cap(&self) -> bool {
        self.cursor != self.cap
    }
    /// FUN_00436160.
    pub fn rewind(&mut self) {
        self.cursor = 0;
    }
}

/// The byte-stream packer (FUN_0042FCF8 .. FUN_004308B8, mode 1, the only mode the recorder sets): a frame packet of
/// `size` bytes (DAT_007154D8, cursor DAT_00618DE0) is sent as a big-endian change mask (DAT_00618E00) and the
/// changed bytes; a run of frames with the same mask keeps one mask, its top bit set and a run-length byte inserted
/// after it. Bytes past the packet go to the stream raw.
#[derive(Clone, Debug, Default)]
pub struct Coder {
    pub stream: Stream,
    /// DAT_0070E51C != 0 (a stream is open) and DAT_0070E520 (playing back).
    open: bool,
    playing: bool,
    /// DAT_00618DF8 and DAT_00618E18 = (size + 1) / 8.
    size: usize,
    mask_bytes: usize,
    packet: [u8; 32],
    cursor: usize,
    /// DAT_00618E00 / DAT_00618E04: this frame's and the run's mask.
    mask: u32,
    prev_mask: u32,
    /// DAT_00618E0C: the writer's run length; DAT_00618E08 the reader's frames left in the run.
    run: u32,
    repeat: i32,
    /// DAT_00618E10 / DAT_00618E14: where the run's mask was written (None when the stream was full).
    mask_at: Option<usize>,
    mask_tell: usize,
    /// DAT_00618DE8 / DAT_00618DEC: frames recorded and played.
    pub frames: u32,
    played: u32,
}

impl Coder {
    pub fn new(cap: usize) -> Coder {
        Coder { stream: Stream::new(cap), ..Default::default() }
    }

    /// FUN_0042FCF8(1, size).
    pub fn set_size(&mut self, size: usize) {
        self.size = size.min(32);
        self.mask_bytes = (size + 1) >> 3;
    }

    pub fn playing(&self) -> bool {
        self.open && self.playing
    }

    pub fn recording(&self) -> bool {
        self.open && !self.playing
    }

    /// FUN_00430560: rewinds and closes.
    pub fn close(&mut self) {
        if self.open {
            self.stream.rewind();
            self.open = false;
            self.cursor = 0;
        }
        self.playing = false;
    }

    /// FUN_00430398 (the record start; FUN_001BED30 set the length to 0 first): the magic, the packet cleared.
    pub fn open_write(&mut self) {
        self.close();
        self.stream.data.clear();
        self.stream.cursor = 0;
        self.cursor = 0;
        self.frames = 0;
        self.mask_at = None;
        self.run = 0;
        self.mask = 0;
        self.prev_mask = 0;
        self.open = true;
        self.playing = false;
        self.stream.write(&MAGIC);
        self.packet = [0; 32];
    }

    /// FUN_00430470: opens for reading when the magic matches.
    pub fn open_read(&mut self) -> bool {
        self.close();
        self.playing = true;
        self.cursor = 0;
        self.repeat = 0;
        self.played = 0;
        self.open = true;
        let magic: Vec<i32> = (0..4).map(|_| self.stream.read_byte()).collect();
        if magic.iter().zip(MAGIC).all(|(&a, b)| a == b as i32) {
            self.packet = [0; 32];
            return true;
        }
        self.stream.rewind();
        self.open = false;
        self.playing = false;
        false
    }

    fn raw(&mut self, b: u8) {
        self.stream.write(&[b]);
    }

    /// FUN_0042FEA8 in mode 1.
    pub fn write(&mut self, b: u8) {
        if !self.open {
            return;
        }
        if self.cursor < self.size {
            if b != self.packet[self.cursor] {
                self.packet[self.cursor] = b;
                self.mask |= 1 << (self.cursor & 0x1F);
            }
            self.cursor += 1;
            if self.cursor == self.size {
                self.end_packet();
            }
        } else {
            self.raw(b);
            self.cursor += 1;
        }
    }

    /// FUN_004300B0.
    fn end_packet(&mut self) {
        let changed = self.mask != self.prev_mask;
        let at_max = self.run == 0xFF;
        let first_repeat = self.run == 1 && !changed;
        let room = self.mask_at.is_some() && self.stream.not_at_cap();
        let new_mask = changed || at_max || (first_repeat && !room);
        if new_mask {
            self.mask_at = self.stream.not_at_cap().then_some(self.stream.tell());
            self.mask_tell = self.stream.tell();
            let m = self.mask;
            if 0x1E < self.size {
                self.raw((m >> 24) as u8);
            }
            if 0x16 < self.size {
                self.raw((m >> 16) as u8);
            }
            if 0x0E < self.size {
                self.raw((m >> 8) as u8);
            }
            self.raw(m as u8);
            self.run = 1;
            self.prev_mask = m;
        } else {
            if first_repeat {
                // The run's count byte goes in after the mask: the frame's bytes move up one.
                let end = self.stream.tell();
                self.raw(0);
                if let Some(at) = self.mask_at {
                    let mb = self.mask_bytes;
                    self.stream.data[at] |= 0x80;
                    let n = end - (self.mask_tell + mb);
                    self.stream.data.copy_within(at + mb..at + mb + n, at + mb + 1);
                }
            }
            self.run += 1;
            // With no mask position (the stream filled before the run) the game writes through a null pointer.
            if let Some(at) = self.mask_at {
                let i = at + self.mask_bytes;
                if i < self.stream.data.len() {
                    self.stream.data[i] = self.run as u8;
                }
            }
        }
        let mut m = self.mask;
        let mut i = 0;
        while m != 0 {
            if m & 1 != 0 {
                let b = self.packet[i];
                self.raw(b);
            }
            i += 1;
            m >>= 1;
        }
        self.mask = 0;
    }

    /// FUN_004305D0 (the frame start): the cursor to 0, and while playing the frame's mask and changed bytes.
    pub fn frame_start(&mut self) {
        self.cursor = 0;
        if !self.playing() {
            return;
        }
        if self.repeat < 1 {
            let mut m = 0u32;
            if 0x1E < self.size {
                m |= (self.stream.read_byte() as u32) << 24;
            }
            if 0x16 < self.size {
                m |= (self.stream.read_byte() as u32) << 16;
            }
            if 0x0E < self.size {
                m |= (self.stream.read_byte() as u32) << 8;
            }
            m |= self.stream.read_byte() as u32;
            let bit = 1u32 << (self.size & 0x1F);
            if m & bit == 0 {
                self.repeat = 1;
            } else {
                self.repeat = self.stream.read_byte();
                m &= !bit;
            }
            self.prev_mask = m;
        }
        let mut m = self.prev_mask;
        let mut i = 0;
        while m != 0 {
            if m & 1 != 0 {
                self.packet[i] = self.stream.read_byte() as u8;
            }
            i += 1;
            m >>= 1;
        }
        self.repeat -= 1;
        self.mask = 0;
    }

    /// FUN_004308B8 (the frame end): recording closes a short packet and counts the frame while the stream has room;
    /// playback counts and returns false (the stream closed) on the last recorded frame.
    pub fn frame_end(&mut self) -> bool {
        if !self.open {
            return true;
        }
        if !self.playing {
            if self.cursor < self.size {
                self.end_packet();
            }
            if self.stream.not_at_cap() {
                self.frames += 1;
            }
            return true;
        }
        if self.stream.not_at_cap() {
            self.played += 1;
        }
        if self.played == self.frames {
            self.close();
            return false;
        }
        true
    }

    /// FUN_0042FDB8: the packet's byte, or past the packet the stream's (−1 past its end).
    pub fn read(&mut self) -> i32 {
        let v = if self.cursor < self.size { self.packet[self.cursor] as i32 } else { self.stream.read_byte() };
        self.cursor += 1;
        v
    }

    /// FUN_00430318 / FUN_0042FE20.
    pub fn write_u16(&mut self, v: u32) {
        self.write(((v & 0xFFFF) >> 8) as u8);
        self.write(v as u8);
    }
    /// The sign-extended short FUN_0042FE20 returns, as its callers take it (`& 0xFFFF`).
    pub fn read_u16(&mut self) -> u32 {
        let a = self.read();
        let b = self.read();
        ((a & 0xFFFF).wrapping_mul(0x100).wrapping_add(b & 0xFFFF)) as u32 & 0xFFFF
    }
    /// FUN_00430350 / FUN_0042FE60.
    pub fn write_u32(&mut self, v: u32) {
        for s in [24, 16, 8, 0] {
            self.write((v >> s) as u8);
        }
    }
    pub fn read_u32(&mut self) -> u32 {
        let (a, b, c, d) = (self.read(), self.read(), self.read(), self.read());
        a.wrapping_mul(0x100_0000).wrapping_add(b.wrapping_mul(0x10000)).wrapping_add(c.wrapping_mul(0x100)).wrapping_add(d) as u32
    }
}

/// FUN_0050F020: `(char)(int)(v · 255)` and the value the car gets back, `((int)(v · 255) & 0xFF) · 0.003921569`.
pub fn quantise_unit(v: f32) -> (u8, f32) {
    let i = (v * 255.0) as i32;
    (i as u8, (i & 0xFF) as f32 * 0.003921569)
}

/// FUN_0050F058: `(char)(int)(v · 127)` and `c · 0.007874016`.
pub fn quantise_signed(v: f32) -> (u8, f32) {
    let c = (v * 127.0) as i32 as i8;
    (c as u8, c as f32 * 0.007874016)
}

/// The controller's action-flag bits (C+0x28, controls.md §3) the engine's [`Controls`] carry.
pub mod flags {
    pub const STUNT: u32 = 0x1;
    pub const HEADLIGHTS: u32 = 0x2;
    pub const NITRO: u32 = 0x8;
    pub const IN_ZONE: u32 = 0x10;
    pub const LOOKBACK: u32 = 0x20;
    pub const HORN: u32 = 0x40;
    pub const SHIFT_UP: u32 = 0x100;
    pub const SHIFT_DOWN: u32 = 0x200;
    pub const HYDRAULICS: u32 = 0x8000;
    /// PC-only (GU-122, the user's call 2026-12-21): the R-key reset (`Controls::reset`). The game has no reset input
    /// (its car resets are all automatic and replay with the simulation); the port records its PC reset here so a
    /// replay reproduces it. The top bit: the game's C+0x28 uses 0x1..0x800000 (a remote player's packet flags & 0xFFFFFF).
    pub const RESET_PC: u32 = 0x8000_0000;
    /// C+0x54 bit 0x4: manual transmission (FUN_0050B260).
    pub const MANUAL: u8 = 0x4;
}

/// One human car's 11 bytes (FUN_0050F2C8, read back by FUN_0050F098): throttle, brake, handbrake (·255), steer
/// (·127), the gear flags C+0x54, the action flags C+0x28 (u32), sticks C+0x20 / C+0x24 (·127). Interim (GU-122):
/// the engine's player controller runs inside each physics step (`Car::update_sim`), so the quantised values are its
/// inputs ([`Controls`]), not its outputs; the car drives on the quantised values live.
pub fn write_controls(coder: &mut Coder, c: &Controls) -> Controls {
    let (thr, throttle) = quantise_unit(c.throttle);
    let (brk, brake) = quantise_unit(c.brake);
    let (hb, handbrake) = quantise_unit(if c.handbrake { 1.0 } else { 0.0 });
    let (st, steer) = quantise_signed(c.steer);
    let (sy, stick_y) = quantise_signed(c.stick_y);
    let (sx, _) = quantise_signed(0.0);
    let gear = if c.manual { flags::MANUAL } else { 0 };
    let f = action_flags(c);
    coder.write(thr);
    coder.write(brk);
    coder.write(hb);
    coder.write(st);
    coder.write(gear);
    coder.write_u32(f);
    coder.write(sy);
    coder.write(sx);
    from_parts(throttle, brake, 0.5 < handbrake, steer, gear, f, stick_y, c.sensitivity)
}

/// FUN_0050F098's reads, in the same order.
pub fn read_controls(coder: &mut Coder, sensitivity: f32) -> Controls {
    let throttle = coder.read() as f32 * 0.003921569;
    let brake = coder.read() as f32 * 0.003921569;
    let handbrake = coder.read() as f32 * 0.003921569;
    let steer = coder.read() as i8 as f32 * 0.007874016;
    let gear = coder.read() as i8 as u8;
    let f = coder.read_u32();
    let stick_y = coder.read() as i8 as f32 * 0.007874016;
    let _stick_x = coder.read();
    from_parts(throttle, brake, 0.5 < handbrake, steer, gear, f, stick_y, sensitivity)
}

fn action_flags(c: &Controls) -> u32 {
    let mut f = 0;
    for (on, bit) in [
        (c.stunt, flags::STUNT),
        (c.headlights, flags::HEADLIGHTS),
        (c.nitro, flags::NITRO),
        (c.in_zone, flags::IN_ZONE),
        (c.lookback, flags::LOOKBACK),
        (c.horn, flags::HORN),
        (c.shift_up, flags::SHIFT_UP),
        (c.shift_down, flags::SHIFT_DOWN),
        (c.hydraulics, flags::HYDRAULICS),
        (c.reset, flags::RESET_PC),
    ] {
        if on {
            f |= bit;
        }
    }
    f
}

#[allow(clippy::too_many_arguments)]
fn from_parts(throttle: f32, brake: f32, handbrake: bool, steer: f32, gear: u8, f: u32, stick_y: f32, sensitivity: f32) -> Controls {
    Controls {
        throttle,
        brake,
        handbrake,
        steer,
        stick_y,
        manual: gear & flags::MANUAL != 0,
        sensitivity,
        stunt: f & flags::STUNT != 0,
        headlights: f & flags::HEADLIGHTS != 0,
        nitro: f & flags::NITRO != 0,
        in_zone: f & flags::IN_ZONE != 0,
        lookback: f & flags::LOOKBACK != 0,
        horn: f & flags::HORN != 0,
        shift_up: f & flags::SHIFT_UP != 0,
        shift_down: f & flags::SHIFT_DOWN != 0,
        hydraulics: f & flags::HYDRAULICS != 0,
        reset: f & flags::RESET_PC != 0,
        ..Default::default()
    }
}

/// The step quantisation FUN_00433440 applies with DAT_00618E4C / DAT_00618E4D set: clamp to [0, 1], (u32)(v ·
/// 65535), read back as u16 / 65535.
pub fn quantise_step(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 65535.0) as u32 & 0xFFFF
}

/// App_UpdateWorld's time warp: clamp01(DAT_00614434) · 65535.
pub fn quantise_warp(v: f32) -> u32 {
    let c = if v < 1.0 { v } else { 1.0 };
    let c = if 0.0 < c { c } else { 0.0 };
    (c * 65535.0) as u32 & 0xFFFF
}

/// What one frame end reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameEnd {
    Continue,
    /// The stream ran out (FUN_004308B8 → 0): FUN_001BAEC8.
    Exhausted,
}

/// The seeds a replay's reload needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seeds {
    /// Recorder +0x08: the simulation seed DAT_006D5550 after the record start's step (FUN_001BED30), put back by
    /// FUN_001BECA0.
    pub seed: u32,
    /// Interim (GU-122): DAT_006D5550 and the `rand()` seed DAT_006D5558 when the recorded race's load began.
    pub load_sim: u32,
    pub load_shared: u32,
}

/// The recorder S (replay object +0x0C, vtable 0x623EE8, constructor FUN_001BEBB0).
#[derive(Clone, Debug)]
pub struct Recorder {
    pub coder: Coder,
    /// +0x04: show the replay's help text (Square toggles it, FUN_001BF1F0).
    pub show_text: bool,
    /// +0x08 and the load's seeds.
    pub seeds: Seeds,
    /// +0x10: frames since the last position check.
    pub check: u32,
    /// +0x14: a position check failed.
    pub desync: bool,
    /// Where the position check last failed (frame, recorded, replayed), for the log.
    pub desync_at: Option<(u32, Vec3, Vec3)>,
    /// The player's replay director (player +0x44 → +0xFC). It outlives the replay's reload, as the game's player
    /// objects do (FUN_001A6798(app, 0) keeps them), so its finish record, orbit bit, preset cursor and crane carry
    /// over; the engine keeps it with the recording.
    pub director: Director,
    /// PC-only (`stretch`): the stream's length at the last frame and the bytes not yet added to its capacity.
    stretched: (usize, f32),
}

impl Recorder {
    pub fn new() -> Recorder {
        Recorder { coder: Coder::new(CAPACITY), show_text: true, seeds: Seeds::default(), check: 0, desync: false, desync_at: None, director: Director::default(), stretched: (0, 0.0) }
    }

    /// PC-only: the game writes a packet a frame, one every `max` seconds at its frame rate (the step cap
    /// DAT_00618E34, 1/25 s; read live), and drops what passes 128 KiB. At a higher frame rate the same drive takes more packets, so the
    /// capacity grows by the share of each frame's bytes above the game's rate, and the stream lasts as long as the
    /// game's. A frame of `max` or longer adds nothing.
    pub fn stretch(&mut self, dt: f32, max: f32) {
        let len = self.coder.stream.len();
        let bytes = len.saturating_sub(self.stretched.0) as f32 * (1.0 - dt / max).max(0.0) + self.stretched.1;
        self.coder.stream.cap += bytes as usize;
        self.stretched = (len, bytes.fract());
    }

    /// FUN_001BED30 (the play state's enter, through FUN_001BB188): the stream emptied and opened for writing in mode 1
    /// with the packet size for `players`, then the simulation seed stepped (`seed`, already done by the caller's
    /// `engine_sound::replay_reseed`) and kept.
    pub fn start_recording(&mut self, players: usize, seed: u32) {
        self.coder.set_size(packet_size(players));
        self.coder.open_write();
        self.coder.stream.cap = CAPACITY;
        self.stretched = (0, 0.0);
        self.seeds.seed = seed;
        self.desync = false;
        self.desync_at = None;
        self.check = 0;
    }

    /// FUN_001BECA0 (from FUN_001BB0B8): the caller restores the seed (`seed`) to DAT_006D5550; the counters cleared,
    /// the stream opened for reading, the text shown.
    pub fn start_playback(&mut self) -> bool {
        self.check = 0;
        self.desync = false;
        self.desync_at = None;
        let ok = self.coder.open_read();
        self.show_text = true;
        ok
    }

    /// FUN_001BEE40 (the frame start, App_UpdateInput → FUN_001BAFA8): the packet read; false once a desync was seen.
    pub fn frame_start(&mut self) -> bool {
        self.coder.frame_start();
        !self.desync
    }

    /// FUN_001BEE80 (the frame end, App_PostDraw → FUN_001BB040): every 30th frame the player car's position (car
    /// +0x68 → +0x0C → +0x84..+0x8C, three u32 floats) is written, or read and compared exactly (a difference sets
    /// +0x14); then the packer's frame end.
    pub fn frame_end(&mut self, position: Vec3) -> FrameEnd {
        self.check += 1;
        if 0x1D < self.check {
            self.check = 0;
            if self.coder.playing() {
                let r = Vec3::new(f32::from_bits(self.coder.read_u32()), f32::from_bits(self.coder.read_u32()), f32::from_bits(self.coder.read_u32()));
                if r != position {
                    self.desync = true;
                    self.desync_at.get_or_insert((self.coder.played, r, position));
                }
            } else {
                for v in [position.x, position.y, position.z] {
                    self.coder.write_u32(v.to_bits());
                }
            }
        }
        if self.coder.frame_end() { FrameEnd::Continue } else { FrameEnd::Exhausted }
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Recorder::new()
    }
}

/// The replay pad controls (FUN_001BF200: press edges of each local pad, only while playing, race state > 3, not
/// desynced and not ended).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadActions {
    /// 0x20 Circle (`REPLAY_Circle`): frame advance (FUN_001BF0A0).
    pub advance: bool,
    /// 0x40 Cross (`REPLAY_X`): pause / resume (FUN_001BF0E8), only with no menu up.
    pub toggle_pause: bool,
    /// 0x80 Square (`REPLAY_RemoveText`): the help text (FUN_001BF1F0).
    pub toggle_text: bool,
    /// 0x10 Triangle (`REPLAY_Triangle`): the director's camera change (FUN_0051D7D8).
    pub change_camera: bool,
}

pub fn pad_actions(pressed: u32) -> PadActions {
    PadActions { advance: pressed & 0x20 != 0, toggle_pause: pressed & 0x40 != 0, toggle_text: pressed & 0x80 != 0, change_camera: pressed & 0x10 != 0 }
}

/// The help text FUN_001BB1E0 draws (Game_Loop 0x1A2D34), in order, with font `smallspace` at scale (0.6, 0.6)
/// (DAT_00614518 / DAT_0061451C), x = 18 (DAT_00614520), the first line 106 above the frame's bottom (display
/// height DAT_0070E514 − DAT_00614524), lines 17 apart (DAT_00614528), colour 0x80F5E6BF (R 0xBF, G 0xE6, B 0xF5,
/// A 0x80 = opaque).
pub const HELP_LINES: [&str; 4] = ["REPLAY_Triangle", "REPLAY_Circle", "REPLAY_X", "REPLAY_RemoveText"];
pub const HELP_SCALE: f32 = 0.6;
pub const HELP_X: f32 = 18.0;
pub const HELP_FROM_BOTTOM: f32 = 106.0;
pub const HELP_STEP: f32 = 17.0;
pub const HELP_COLOUR: [f32; 4] = [0xBF as f32 / 255.0, 0xE6 as f32 / 255.0, 0xF5 as f32 / 255.0, 1.0];

/// The `EndReplay` menu's idle restart (FUN_0035A8F8: front end +0x140 > 20.0 with the replay ended).
pub const IDLE_RESTART: f32 = 20.0;
/// FUN_003ECB40 case 6: the replay ends 3.1 s into race state 6.
pub const RACE_END_WAIT: f32 = 3.1;

/// The list FUN_0035A9C0 builds, offline: the replay's (pause manager state 3; heading `Replay`, FUN_00346FD8(0x656B3C))
/// and the race-over menu (front-end screen 5, MenuRaceOver, opened by race state 11's enter FUN_003EE760 through
/// FUN_003465D0; heading `RaceOverScreen`): what it tests.
#[derive(Clone, Debug, Default)]
pub struct MenuContext {
    /// The pause manager's state 3 (DAT_00619958 +4): the replay.
    pub replay: bool,
    /// R+0x38: the replay ended (FUN_00339020(…, 0x656B5F) passes the label `EndReplay` to an empty function, so the
    /// heading stays `Replay`).
    pub ended: bool,
    /// Career (DAT_00619B00 == 2).
    pub career: bool,
    /// The pause object's +0x21C: race state 7's enter copies the player's won byte (racer +0x5D) there; a
    /// tournament's end sets it (won) or clears it (lost), the pause's Instant Replay clears it.
    pub won: bool,
    /// The race flags' label default (the constructor FUN_0037DF28: `ContinueTokyoChallenge` in Tokyo, session +0 = 3,
    /// else `ContinueCareer`).
    pub tokyo: bool,
    /// FUN_0035B5F8's `ContinueWithHookman` text (the hookman's name filled in), when it offers it.
    pub hookman: Option<String>,
    /// FUN_0035B778's `ContinueWithSideQuest` text (`SQ_<class>` filled in), when it offers it.
    pub side_quest: Option<String>,
    /// Started from the race editor (DAT_00616467).
    pub editor: bool,
    /// An editor session (session +0x48 with +0x50 < 2).
    pub editor_session: bool,
    pub flags: crate::pause::RaceFlags,
}

/// FUN_0035A9C0's offline items (labels and actions). In the replay `ContinueReplay` while not ended and
/// `RestartReplay`. Then in career with +0x21C or flag +6 the career branch: FUN_0035B5F8's `ContinueWithHookman`,
/// FUN_0035B778's `ContinueWithSideQuest` and the label item (`LookForOtherRaces` when either was added, else the
/// flags' label +0); without it flag +5 → `RestartRace`. Flag +7 → `RestartTournament`; outside the career branch,
/// career and the editor `NextRace`; outside the replay and the editor with flag +0x0D `InstantReplay`; in career
/// with +0x21C clear and flag +4 `StartCruise` (0x14); `CM_Options`; outside the replay in career with flag +0x0B
/// `SD_Garage`, else with flag +5 `CM_ChangeVehicle`; an editor session's `GE_EXIT_TO_RE`; with flag +0x0C outside
/// the editor `GE_EXIT_TO_MC3FE`.
pub fn menu_items(c: &MenuContext) -> Vec<crate::pause::Item> {
    use crate::pause::{Action, Item};
    let mut v = Vec::new();
    let mut push = |label: std::borrow::Cow<'static, str>, action| v.push(Item { label, action, value: false });
    if c.replay {
        if !c.ended {
            push("ContinueReplay".into(), Action::ContinueReplay);
        }
        push("RestartReplay".into(), Action::RestartReplay);
    }
    let career_branch = c.career && (c.won || c.flags.career_continue);
    if career_branch {
        let more = c.hookman.is_some() || c.side_quest.is_some();
        if let Some(h) = &c.hookman {
            push(h.clone().into(), Action::ContinueHookman);
        }
        if let Some(q) = &c.side_quest {
            push(q.clone().into(), Action::ContinueSideQuest);
        }
        let label = if more {
            "LookForOtherRaces"
        } else {
            c.flags.label.unwrap_or(if c.tokyo { "ContinueTokyoChallenge" } else { "ContinueCareer" })
        };
        push(label.into(), Action::ContinueLabel);
    } else if c.flags.restart {
        push("RestartRace".into(), Action::Restart);
    }
    if c.flags.restart_tournament {
        push("RestartTournament".into(), Action::RestartTournament);
    }
    if !career_branch && !c.career && !c.editor {
        push("NextRace".into(), Action::NextRace);
    }
    if !c.replay && !c.editor && c.flags.replay_ready {
        push("InstantReplay".into(), Action::ReplayNow);
    }
    if c.career && !c.won && c.flags.look_for_racers {
        push("StartCruise".into(), Action::LookForRacers);
    }
    push("CM_Options".into(), Action::Options);
    if !c.replay {
        if c.career {
            if c.flags.garage {
                push("SD_Garage".into(), Action::Garage);
            }
        } else if c.flags.restart {
            push("CM_ChangeVehicle".into(), Action::ChangeVehicle);
        }
    }
    if c.editor_session {
        push("GE_EXIT_TO_RE".into(), Action::RaceEditor);
    }
    if !c.editor && c.flags.menus {
        push("GE_EXIT_TO_MC3FE".into(), Action::Menus);
    }
    v
}

/// The director's shot deck (selector +0x1E0: entries {type, uses}, +4 count, +8 cursor, +0xC last used).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deck {
    pub entries: Vec<(u32, u32)>,
    pub cursor: usize,
    pub last: usize,
}

impl Deck {
    /// FUN_005206C8: 11 entries, types 0..6 then three more 6s; the eleventh stays as allocated (zero-filled: type 0).
    pub fn new() -> Deck {
        let mut entries = vec![(0, 0); 11];
        for (k, e) in entries.iter_mut().enumerate().take(10) {
            e.0 = (k as u32).min(6);
        }
        Deck { entries, cursor: 0, last: 0 }
    }

    /// FUN_00520570: the uses zeroed, the deck shuffled (FUN_005207F0: each entry swapped with entry rand() % 11),
    /// then the cursor and the last used at rand() % 11.
    pub fn reset(&mut self, rand: &mut impl FnMut() -> u32) {
        for e in &mut self.entries {
            e.1 = 0;
        }
        let n = self.entries.len();
        for k in 0..n {
            let j = rand() as usize % n;
            self.entries.swap(k, j);
        }
        let k = rand() as usize % n;
        (self.cursor, self.last) = (k, k);
    }

    /// FUN_00520638: the cursor stepped (wrapping) and its type.
    pub fn step(&mut self) -> u32 {
        self.cursor += 1;
        if self.entries.len() <= self.cursor {
            self.cursor = 0;
        }
        self.entries[self.cursor].0
    }

    /// FUN_00520670: the cursor's entry counted as used; the cursor moves to the entry after the last used unless
    /// that is where it is, and becomes the last used.
    pub fn use_current(&mut self) {
        self.entries[self.cursor].1 += 1;
        let next = self.last + 1;
        if next != self.cursor {
            self.cursor = if self.entries.len() <= next { 0 } else { next };
        }
        self.last = self.cursor;
    }
}

impl Default for Deck {
    fn default() -> Deck {
        Deck::new()
    }
}

/// FUN_0051E118: a shot's minimum and maximum time (+0x138 / +0x13C) by camera mode (+0xA8): modes 0, 3, 5 2.3 / 2.65 s;
/// 1, 4 2.0 / 3.0 s; the others 2.5 / 3.0 s; after Triangle (+0x28 == 1) 3.3 / 7.0 s.
pub fn shot_times(mode: u32, triangle: bool) -> (f32, f32) {
    if triangle {
        return (f32::from_bits(0x40533333), 7.0);
    }
    match mode {
        0 | 3 | 5 => (f32::from_bits(0x40133333), f32::from_bits(0x40299999)),
        1 | 4 => (2.0, 3.0),
        _ => (2.5, 3.0),
    }
}

/// +0x134: a cut when the shot camera comes within 3 m (9.0 = 3²) of the car.
pub const CUT_NEAR_SQ: f32 = 9.0;
/// +0x148: the longest the car may be hidden.
pub const MAX_OCCLUDED: f32 = 0.3;
/// The shot camera's +0x24 radius² (FUN_00509160: 0x468E6200 = 135², 0 for modes 4 / 5; FUN_005090D8).
pub const SHOT_RADIUS_SQ: f32 = 18225.0;
/// FUN_0051D608: the shot time runs while the car's speed (+0xB0) is above this.
pub const SHOT_TIME_SPEED: f32 = 1.38;
/// +0x158 / +0x15C (FUN_0051ED10): the side shot's distance and the chase shot's, and the side dolly's reach ahead.
pub const SHOT_DISTANCE: f32 = 60.0;
pub const SHOT_AHEAD: f32 = 200.0;
/// +0x140 / +0x144: the finish shot starts this long before the recorded finish (2.5 s once the shot's minimum time
/// has run, 2.0 s in any case).
pub const FINISH_LEAD: f32 = 2.5;
pub const FINISH_LEAD_MIN: f32 = 2.0;
/// FUN_0051D708: the director's step while the replay is paused for the orbit (0x3D088889 = 1/30 s).
pub const ORBIT_STEP: f32 = f32::from_bits(0x3D088889);
/// DAT_0061B194 / DAT_0061B198: the small and the large probe radius (0.25 m, 1.0 m).
pub const PROBE_SMALL: f32 = 0.25;
pub const PROBE_LARGE: f32 = 1.0;
/// DAT_0061B1A4: the orbit's turn rate scale.
pub const ORBIT_RATE: f32 = f32::from_bits(0x3E051EB8);
/// DAT_0061B19C / DAT_0061B1A0: the zoom FOV's upper and lower bound (degrees).
pub const FOV_MAX: f32 = 75.0;
pub const FOV_MIN: f32 = 6.0;
/// DAT_0061B17C (static 10.0): the road search's height tolerance outside the AI's lookups.
pub const ROAD_TOLERANCE: f32 = 10.0;
/// The shot camera's lens: a root camera (FUN_005A2690 → FUN_0031EC58: near 0.5, far 600); its FOV (+0x88) is set every
/// update (FUN_0050A7E8).
pub const SHOT_NEAR: f32 = 0.5;
pub const SHOT_FAR: f32 = 600.0;

/// The car-relative presets DAT_006F43B0 (8 × 0x18 bytes), filled by the static initialiser FUN_0051EE10: +0 side flip
/// (overwritten by each pick), +1 the car's full frame (else its heading only), +4 / +8 / +0xC the side, forward and
/// height offsets in half extents, +0x10 / +0x14 yaw and pitch in degrees.
pub const PRESETS: [Preset; 8] = [
    Preset { car_frame: false, offset: [2.5, f32::from_bits(0x3FB9999A), 2.0], yaw: 25.0, pitch: -5.0 },
    Preset { car_frame: false, offset: [0.0, f32::from_bits(0xBFCCCCCD), f32::from_bits(0x40533333)], yaw: 180.0, pitch: -20.0 },
    Preset { car_frame: false, offset: [f32::from_bits(0x3FB33333), f32::from_bits(0x3FB9999A), f32::from_bits(0x3FB33333)], yaw: 9.0, pitch: 7.0 },
    Preset { car_frame: false, offset: [f32::from_bits(0x3FB33333), f32::from_bits(0xBFB33333), f32::from_bits(0x3FCCCCCD)], yaw: 150.0, pitch: 0.0 },
    Preset { car_frame: true, offset: [f32::from_bits(0x3FD33333), f32::from_bits(0x3DCCCCCD), f32::from_bits(0x3FB33333)], yaw: 9.0, pitch: 0.0 },
    Preset { car_frame: true, offset: [1.75, f32::from_bits(0xBE4CCCCD), 1.0], yaw: 20.0, pitch: 0.0 },
    Preset { car_frame: false, offset: [f32::from_bits(0x3FB33333), f32::from_bits(0x3FA66666), 1.0], yaw: 15.0, pitch: 5.0 },
    Preset { car_frame: false, offset: [f32::from_bits(0x3F8CCCCD), f32::from_bits(0x3FB33333), f32::from_bits(0x408CCCCD)], yaw: 10.0, pitch: -25.0 },
];

/// One preset entry (DAT_006F43B0 + 0x18·k).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub car_frame: bool,
    pub offset: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

/// The car as the director reads it: the vehicle (selector +0x2C) matrix (+0x18 → rows +0x10 / +0x1C / +0x28,
/// position +0x34), its car's speed (+4 → +0xB0) and steering (+4 → +0x6C), the fluid flag (+0x0C → +0x0C bit 0,
/// FUN_00263588), the arcade controller's lean state (+0x28 → +0x12), the bound's AABB (FUN_0025D950 +0x08 / +0x14)
/// and the bike rider's point ([`Self::rider`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarView {
    pub pos: Vec3,
    pub rows: [Vec3; 3],
    pub speed: f32,
    pub steer: f32,
    pub in_fluid: bool,
    pub lean: bool,
    pub bound_min: Vec3,
    pub bound_max: Vec3,
    /// The bike rider's root bone in the world while the rider has its crash ragdoll (car +0x20 → rider, its instance
    /// +0x11C set, its pose +0xB0 → the first world matrix (+8) → translation +0x24), else None (FUN_00509AB0).
    pub rider: Option<Vec3>,
}

impl CarView {
    /// FUN_0046BFB0's half extents of the bound's AABB.
    pub fn half(&self) -> Vec3 {
        (self.bound_max - self.bound_min) * 0.5
    }
    /// The look-at lift (FUN_00509AB0: (AABB max y − min y) × 1.5).
    pub fn lift(&self) -> f32 {
        (self.bound_max.y - self.bound_min.y) * 1.5
    }
}

/// The level's queries the director makes (DAT_00619EEC +0x18), the player car excluded where the game passes it.
/// Each meets the objects whose type flags meet its mask, in the object lists it names (list i is bit i: 0 static,
/// 1 active, 2 inactive, 3 the state-3 records).
pub trait Scene {
    /// vt+0x68 with the probe mask DAT_0061B1A8 = 0x110C on the lists DAT_0061B1AC = 0xB (the camera's embed test
    /// FUN_0051E540, the finish shot FUN_0051DD38): a sphere's deepest overlap (the normal out of the surface, the
    /// depth), if any.
    fn sphere(&self, centre: Vec3, radius: f32, skip_car: bool) -> Option<(Vec3, f32)>;
    /// vt+0x6C with the same mask and lists (FUN_0050A9F8 / FUN_0050AA30): a swept sphere from `from` to `to`; the
    /// fraction of the move at the first hit.
    fn sweep(&self, radius: f32, from: Vec3, to: Vec3) -> Option<f32>;
    /// vt+0x60 with mask 0x500 on the lists 5 (the visibility test FUN_0051EAB8, the car skipped): whether the
    /// segment hits anything.
    fn segment(&self, from: Vec3, to: Vec3) -> bool;
    /// vt+0x68 with mask 0x100 on the lists 9, the car skipped (the orbit's clear test FUN_00520438, 0x5204DC):
    /// whether the sphere overlaps anything.
    fn fixed_sphere(&self, centre: Vec3, radius: f32) -> bool {
        self.sphere(centre, radius, true).is_some()
    }
}

/// One director call's inputs.
pub struct Frame<'a> {
    pub car: CarView,
    pub scene: &'a dyn Scene,
    pub graph: Option<&'a mc3_assets::roadgraph::RoadGraph>,
    /// The world step DAT_00618E20.
    pub step: f32,
    /// App +9: the world is paused (the replay's pause).
    pub paused: bool,
    /// The race state (DAT_00619DB8 +4), its clock (+0x0C) and the race type (race +0x10).
    pub race_state: i32,
    pub clock: f32,
    pub race_type: usize,
}

/// FUN_0050AA68 (FUN_0050A9F8 with DAT_0061B198, FUN_0050AA30 with DAT_0061B194): a sphere of `radius` swept from
/// `from` to `to`; where it stops (the hit point + radius × the normal: the sphere's centre at the hit) or `to`.
pub fn sweep_to(scene: &dyn Scene, radius: f32, from: Vec3, to: Vec3) -> (Vec3, bool) {
    match scene.sweep(radius, from, to) {
        Some(t) => (from + (to - from) * t, true),
        None => (to, false),
    }
}

/// FUN_0050A4A8(goal, d): the look-at distance's step toward `goal` (inside it up by 0.7 (1 − d/goal)², outside down by
/// 0.7 ((d − goal) / (25 − goal))²).
pub fn approach(goal: f32, d: f32) -> f32 {
    let f = if d < goal {
        let f = 1.0 - d / goal;
        f * f * -0.7
    } else {
        let f = (d - goal) / (25.0 - goal);
        f * f * 0.7
    };
    d - f
}

/// FUN_0050A7E8 with +0x9C set: the FOV by the distance d to the car, (0.05 d + (75 + 15) / (0.2345 d + 1) +
/// 1.7 sin(d / 12) + 0.3 (105 − min(d, 120))) / the shot's factor (+0x7C), clamped to 6..75 degrees.
pub fn zoom_fov(d: f32, factor: f32) -> f32 {
    let f = (d * 0.05 + (FOV_MAX + 15.0) / (d * 0.2345 + 1.0) + (d / 12.0).sin() * 1.7 + (105.0 - d.min(120.0)) * 0.3) / factor;
    let f = if f < FOV_MAX { f } else { FOV_MAX };
    if FOV_MIN < f { f } else { FOV_MIN }
}

/// FUN_002410D8(M, d): the rows of a camera looking along `d` (z = −d normalised, x = normalise(z.z, 0, −z.x),
/// y = z × x).
pub fn look_rows(d: Vec3) -> [Vec3; 3] {
    let z = -d.normalize_or_zero();
    let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
    [x, z.cross(x), z]
}

/// The dolly (shot +0x10, FUN_005089D0 / FUN_00508A28 / FUN_00508B38): a segment the camera slides along to stay
/// level with the car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dolly {
    /// +0x00 the unit direction, +0x0C its length.
    pub dir: Vec3,
    pub len: f32,
    /// +0x10 the camera's fraction along it, +0x14 the car's.
    pub p: f32,
    pub goal: f32,
    /// +0x18: the start's projection on the direction.
    pub offset: f32,
    /// +0x1C the height above the segment (2.0) and +0x24 the distance (7.0) inside which it grows (FUN_00508D68).
    pub lift: f32,
    pub near: f32,
    /// +0x28 the camera is level with the car, +0x29 it slides to it (FUN_00508B80).
    pub settled: bool,
    pub sliding: bool,
    /// +0x2C: the slide speed (6.7056 m/s).
    pub speed: f32,
    /// +0x30: the start.
    pub start: Vec3,
}

impl Default for Dolly {
    /// FUN_005089D0.
    fn default() -> Dolly {
        let mut d = Dolly { dir: Vec3::new(0.0, 0.0, 1.0), len: 1.0, p: 0.0, goal: 0.0, offset: 0.0, lift: 0.0, near: 0.0, settled: false, sliding: false, speed: 0.0, start: Vec3::ZERO };
        d.defaults();
        d
    }
}

impl Dolly {
    /// FUN_00508B38.
    fn defaults(&mut self) {
        self.lift = 2.0;
        self.speed = f32::from_bits(0x40D69446);
        self.near = 7.0;
        self.p = 0.0;
        self.goal = 0.0;
        self.settled = false;
        self.sliding = false;
    }

    /// FUN_00508A28: the segment from `a` to `b`, the camera at its start.
    pub fn set(&mut self, a: Vec3, b: Vec3) {
        self.start = a;
        let v = b - a;
        self.len = v.length();
        // A zero length divides by zero (the PS2's FPU gives the largest float; the direction then stays 0).
        let inv = if 0.0 < self.len { 1.0 / self.len } else { f32::MAX };
        self.dir = Vec3::new(if v.x == 0.0 { 0.0 } else { v.x * inv }, if v.y == 0.0 { 0.0 } else { v.y * inv }, if v.z == 0.0 { 0.0 } else { v.z * inv });
        self.offset = self.start.dot(self.dir);
        self.defaults();
    }

    /// The car's projection onto the segment, 0..len.
    fn project(&self, target: Vec3) -> f32 {
        (target.dot(self.dir) - self.offset).clamp(0.0, self.len)
    }

    /// The car's fraction along the segment (0 for a zero-length one, which the game's 0 / 0 leaves undefined).
    fn fraction(&self, target: Vec3) -> f32 {
        if 0.0 < self.len { self.project(target) / self.len } else { 0.0 }
    }

    /// FUN_00508C48(dt, dolly, target): the car's fraction; the camera snaps to it, or while sliding moves toward it by
    /// dt × speed / len until within that step (or 0.005).
    pub fn track(&mut self, dt: f32, target: Vec3) {
        let f = self.fraction(target);
        if self.sliding && !self.settled {
            self.goal = f;
            let step = dt * self.speed / self.len;
            let gap = (self.p - f).abs();
            if step <= gap && 0.005 <= gap {
                self.settled = false;
                self.p = if f <= self.p { self.p - step } else { self.p + step };
            } else {
                self.p = f;
                self.settled = true;
            }
            return;
        }
        self.settled = true;
        self.p = f;
        self.goal = f;
    }

    /// FUN_00508B80(k, dolly, target): the camera starts `k` from the car's fraction, on the side farther from it of
    /// (min(f + k, 1), max(f − k, 0)), and slides in.
    pub fn slide_from(&mut self, k: f32, target: Vec3) {
        let f = self.fraction(target);
        let hi = if f + k < 1.0 { f + k } else { 1.0 };
        let lo = if 0.0 < f - k { f - k } else { 0.0 };
        self.p = if (f - hi).abs() < (f - lo).abs() { lo } else { hi };
        self.settled = false;
        self.sliding = true;
    }

    /// FUN_00508D68(d): the height above the segment at horizontal distance d from the car: max(7 − d, 2) inside 7 m.
    pub fn height(&self, d: f32) -> f32 {
        if d < self.near {
            let x = self.near - d;
            if x < self.lift { self.lift } else { x }
        } else {
            self.lift
        }
    }

    /// The point at the camera's fraction (clamped to 0..1).
    pub fn point(&self) -> Vec3 {
        self.start + self.dir * (self.len * self.p.clamp(0.0, 1.0))
    }
}

/// The crane (shot +0x74): a dome of `radius` and `height` over `centre`; `hit` (+0x14) holds the camera where a probe
/// stopped it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crane {
    pub radius: f32,
    pub height: f32,
    pub centre: Vec3,
    pub hit: bool,
}

/// The orbit (shot +0x8C, FUN_005083A8 / FUN_005083F0): a point turning about a centre in the horizontal plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub centre: Vec3,
    pub point: Vec3,
    /// +0x18: the speed (m/s along the circle before the scale DAT_0061B1A4), +0x1C the radius, +0x20 clockwise.
    pub speed: f32,
    pub radius: f32,
    pub reverse: bool,
}

impl Orbit {
    /// FUN_00508590(dt): the point turned about the centre by DAT_0061B1A4 · speed · dt / radius (negated when
    /// `reverse`), FUN_0023F7B8's rotation about y.
    pub fn step(&mut self, dt: f32) {
        let mut a = ORBIT_RATE * self.speed * dt / self.radius;
        if self.reverse {
            a = -a;
        }
        let (s, c) = a.sin_cos();
        let d = self.point - self.centre;
        self.point = self.centre + Vec3::new(d.x * c + d.z * s, d.y, -d.x * s + d.z * c);
    }
}

/// The shot description (selector +0x40, 0xF0 bytes, reset by FUN_00508D98), copied into the shot camera at each shot
/// (FUN_00509160: camera +0x30 = selector +0x40).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// +0x04: the camera position.
    pub pos: Vec3,
    pub dolly: Dolly,
    /// +0x4C: the FOV divisor (+0x8C in the selector; 1 + rand for a zooming shot).
    pub factor: f32,
    /// +0x50 / +0x51 / +0x54.. / +0x60 / +0x64: the preset's side flip, frame, offsets and angles.
    pub flip: bool,
    pub car_frame: bool,
    pub offset: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    /// +0x68: the camera mode.
    pub mode: u32,
    /// +0x6C: the FOV follows the distance (FUN_0050A7E8).
    pub zoom: bool,
    pub crane: Crane,
    pub orbit: Orbit,
    /// +0xE1: the look-at camera sits 30 m above the car (the chase cut with the fluid flag).
    pub high: bool,
    /// +0xE8 the look-at distance (0: taken at the first update) and +0xEC its goal (FUN_0050A4A8).
    pub dist: f32,
    pub goal: f32,
}

impl Default for Shot {
    /// The selector's constructor FUN_0051D070 (crane radius 35, height 5) and FUN_00508D98.
    fn default() -> Shot {
        let mut s = Shot {
            pos: Vec3::ZERO,
            dolly: Dolly::default(),
            factor: 1.0,
            flip: false,
            car_frame: false,
            offset: Vec3::splat(1.5),
            yaw: 0.0,
            pitch: 0.0,
            mode: 1,
            zoom: true,
            crane: Crane { radius: 35.0, height: 5.0, centre: Vec3::ZERO, hit: false },
            // FUN_005083A8 → FUN_00508450(1, 1, orbit, 0): the point 1 m along −z, speed 1.
            orbit: Orbit { centre: Vec3::ZERO, point: Vec3::new(0.0, 0.0, -1.0), speed: 1.0, radius: 1.0, reverse: false },
            high: false,
            dist: 0.0,
            goal: 0.0,
        };
        s.reset();
        s
    }
}

impl Shot {
    /// FUN_00508D98 (the director's reset FUN_0051E888): everything but the crane's size and the orbit.
    pub fn reset(&mut self) {
        self.pos = Vec3::ZERO;
        self.dolly.defaults();
        self.factor = 1.0;
        self.flip = false;
        self.offset = Vec3::splat(1.5);
        self.yaw = 0.0;
        self.pitch = 0.0;
        self.car_frame = false;
        self.mode = 1;
        self.zoom = true;
        self.high = false;
        self.dist = 0.0;
        self.goal = f32::from_bits(0x40B00000);
    }
}

/// The shot camera (selector +0x30, FUN_00508EA0, 0x150 bytes) and its view camera (+0x0C, a root camera the camera
/// manager holds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotCamera {
    /// +0x30..: its copy of the shot (+0x98 the mode).
    pub shot: Shot,
    /// The view camera's position (+0x0C → +0x34) and rows (+0x10..), looking down −z.
    pub eye: Vec3,
    pub rows: [Vec3; 3],
    /// The view camera's FOV (+0x88, degrees, vertical).
    pub fov: f32,
    /// +0x18: the car's position; +0x24 the radius² the car may leave before a cut.
    pub target: Vec3,
    pub radius_sq: f32,
    /// The traffic draw distance DAT_006B7BC4 this camera last wrote (None before its first shot): 200 m
    /// (DAT_006157D0) at each shot copy (FUN_00509160 0x509394), then 200 + 150 · (75 − FOV) / 75 at every FOV
    /// change (FUN_0050A970, 75 = DAT_0061B19C). It stays until the traffic's next reset (FUN_00219D38).
    pub traffic_draw: Option<f32>,
}

/// FUN_00509AB0's target (+0x18, 0x509ADC..0x509BBC): the car's position (its matrix +0x18 → +0x34); with a thrown
/// bike rider ([`CarView::rider`]) and the shot not 30 m above the car (+0x111, the shot's +0xE1), the mean of the two,
/// but on y the mean of the car's height and the higher of the two (`max.s`), so the target never drops below the car.
pub fn shot_target(car: &CarView, high: bool) -> Vec3 {
    match car.rider {
        Some(r) if !high => {
            let p = car.pos;
            Vec3::new((p.x + r.x) * 0.5, (p.y + p.y.max(r.y)) * 0.5, (p.z + r.z) * 0.5)
        }
        _ => car.pos,
    }
}

/// DAT_006157D0: the traffic draw distance in play (m).
pub const TRAFFIC_DRAW: f32 = 200.0;

impl Default for ShotCamera {
    fn default() -> ShotCamera {
        ShotCamera { shot: Shot::default(), eye: Vec3::ZERO, rows: [Vec3::X, Vec3::Y, Vec3::Z], fov: 65.0, target: Vec3::ZERO, radius_sq: 0.0, traffic_draw: None }
    }
}

impl ShotCamera {
    /// FUN_00509160: the shot copied in; a car-mounted one sets its FOV 60 (FUN_0050A510); the camera moves to the
    /// shot's position; the cut radius is 135 m except for modes 4 / 5.
    pub fn set(&mut self, shot: &Shot) {
        self.shot = *shot;
        self.traffic_draw = Some(TRAFFIC_DRAW);
        if self.shot.mode == 4 {
            self.set_fov(60.0);
        }
        self.eye = shot.pos;
        self.radius_sq = if matches!(self.shot.mode, 4 | 5) { 0.0 } else { SHOT_RADIUS_SQ };
    }

    /// Whether the camera hides the car's body (+0x13C = 0: the car-mounted mode, FUN_00509AB0).
    pub fn hides_car(&self) -> bool {
        self.shot.mode == 4
    }

    /// FUN_005098D8(camera, eye, at): the camera at `eye` looking at `at` (nudged 0.001 on x / z when level with it).
    fn look(&mut self, eye: Vec3, mut at: Vec3) {
        if (eye.x - at.x).abs() < 0.001 {
            at.x += 0.001;
        }
        if (eye.z - at.z).abs() < 0.001 {
            at.z += 0.001;
        }
        self.eye = eye;
        self.rows = look_rows(at - eye);
    }

    /// The look-at step toward `goal` (modes 1 and 2): the distance taken from `p` on the first update, then eased.
    fn ease(&mut self, t: Vec3, p: Vec3, goal: f32, paused: bool) -> Vec3 {
        let v = t - p;
        if self.shot.dist == 0.0 {
            self.shot.dist = v.length();
            self.shot.goal = goal;
        }
        if !paused {
            self.shot.dist = approach(self.shot.goal, self.shot.dist);
        }
        t - v.normalize_or_zero() * self.shot.dist
    }

    /// FUN_00509AB0(dt, camera, finish): the camera's update by its mode, then its FOV (FUN_0050A7E8). Mode 0 (a probe
    /// above the camera) is never chosen by the director.
    pub fn update(&mut self, dt: f32, car: &CarView, scene: &dyn Scene, paused: bool, finish: bool) {
        self.target = shot_target(car, self.shot.high);
        let t = self.target + Vec3::new(0.0, car.lift(), 0.0);
        match self.shot.mode {
            2 => {
                // The dolly: level with the car, raised by FUN_00508D68, eased to 7.5 m from the car.
                self.shot.dolly.track(dt, self.target);
                let mut q = self.shot.dolly.point();
                let d = Vec3::new(q.x - t.x, 0.0, q.z - t.z).length();
                q.y += self.shot.dolly.height(d);
                let eye = self.ease(t, q, 7.5, paused);
                self.look(eye, t);
            }
            4 => {
                // FUN_0050A558: on the roof, 0.4 half-lengths forward, with the car's rows.
                let h = car.half();
                let [x, y, z] = car.rows;
                self.eye = car.pos + y * (h.y + h.y) - z * (h.z * 0.4);
                self.rows = [x, y, z];
            }
            5 => self.preset(car),
            6 => {
                let eye = if self.shot.crane.hit {
                    self.eye
                } else {
                    let (eye, hit) = crane_eye(&self.shot.crane, car, scene);
                    self.shot.crane.hit = hit;
                    eye
                };
                self.look(eye, t);
            }
            7 => {
                // FUN_0050A770: the orbit turns by 1/30 s at every update, looking at the car.
                self.shot.orbit.step(ORBIT_STEP);
                let p = self.shot.orbit.point;
                self.look(p, self.target);
            }
            _ => {
                let p = if self.shot.high { t + Vec3::new(0.0, 30.0, 0.0) } else { self.eye };
                if finish {
                    self.look(p, t);
                } else {
                    let eye = self.ease(t, p, 20.0, paused);
                    self.look(eye, t);
                }
            }
        }
        self.set_fov(if self.shot.zoom { zoom_fov((self.target - self.eye).length(), self.shot.factor) } else { 60.0 / self.shot.factor });
    }

    /// FUN_0050A970: the FOV (+0x88) set; a changed one moves the traffic draw distance with it (a narrower view
    /// draws traffic farther), and the traffic manager's four squared distances +0x148..+0x154 (FUN_0021DDA8 with
    /// 2.5 − (75 − FOV) / 75; no reader traced, not ported).
    fn set_fov(&mut self, fov: f32) {
        if self.fov != fov {
            self.traffic_draw = Some(TRAFFIC_DRAW + (75.0 - fov) / 75.0 * 150.0);
        }
        self.fov = fov;
    }

    /// FUN_00509450: a preset placed in the car's frame (or its heading only), its rows turned by the yaw about the
    /// frame's y and the pitch about the turned x; FOV 60.
    fn preset(&mut self, car: &CarView) {
        let s = &self.shot;
        let rows = if s.car_frame {
            car.rows
        } else {
            let z = Vec3::new(car.rows[2].x, 0.0, car.rows[2].z).normalize_or_zero();
            let x = Vec3::new(z.z, 0.0, -z.x).normalize_or_zero();
            [x, Vec3::Y, z]
        };
        let sign = if s.flip { -1.0 } else { 1.0 };
        let h = car.half();
        self.eye = car.pos + rows[1] * (h.y * s.offset.z) + rows[0] * (h.x * s.offset.x * sign) + rows[2] * (h.z * s.offset.y);
        let turn = |rows: [Vec3; 3], axis: Vec3, a: f32| {
            let q = glam::Quat::from_axis_angle(axis.normalize_or_zero(), a);
            rows.map(|r| q * r)
        };
        let rows = turn(rows, rows[1], s.yaw * 0.017453292 * sign);
        let rows = turn(rows, rows[0], s.pitch * 0.017453292);
        self.rows = rows;
        self.set_fov(60.0);
    }
}

/// FUN_00508718(crane, car, player, frame, out): the car's offset from the crane's centre (at most its radius) through
/// the crane frame (selector +0xF0: FUN_00508D98's rotation by π about y, so the camera swings to the far side), on a
/// dome of the crane's height while the car is inside the radius; a 1 m sphere swept there from 0.5 m up the car's y
/// row + 1.5 m stops it (the hit holds the camera).
pub fn crane_eye(c: &Crane, car: &CarView, scene: &dyn Scene) -> (Vec3, bool) {
    let r2 = c.radius * c.radius;
    let mut v = Vec3::new(car.pos.x - c.centre.x, 0.0, car.pos.z - c.centre.z);
    let d2 = v.length_squared();
    if r2 < d2 {
        v = v * (1.0 / d2.sqrt()) * c.radius;
    }
    let (s, k) = std::f32::consts::PI.sin_cos();
    let w = Vec3::new(v.x * k + v.z * s, 0.0, v.x * -s + v.z * k);
    let mut y = 0.0;
    if d2 <= r2 {
        let f = (r2 - (w.x * w.x + w.z * w.z)).max(0.0);
        y = c.height * (f / r2).sqrt();
    }
    let eye = Vec3::new(w.x + c.centre.x, c.centre.y + y, w.z + c.centre.z);
    let from = car.pos + car.rows[1] * 0.5 + Vec3::new(0.0, 1.5, 0.0);
    sweep_to(scene, PROBE_LARGE, from, eye)
}

/// The finish recorded during the race (FUN_0051D2F8: selector +0x19, the finish time +0x174, the last checkpoint
/// +0x170 (its position +0x110 and `Arrow` value +0x128) and the car's matrix at the finish +0x180..).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    pub time: f32,
    pub gate: Vec3,
    pub arrow: f32,
    pub pos: Vec3,
    pub up: Vec3,
}

/// The road graph's road → signal controller table (graph +0x50, built by FUN_00503E70): 0xFF, then each controller
/// k at the road whose centre (+0x08) is nearest its signals' mean x-z (FUN_005070A8 → FUN_005036A0).
pub fn road_controllers(g: &mc3_assets::roadgraph::RoadGraph) -> Vec<u16> {
    let mut t = vec![0xFF; g.roads.len()];
    for (k, c) in g.controllers.iter().enumerate() {
        if c.signals.is_empty() {
            continue;
        }
        let n = c.signals.len() as f32;
        let (mut x, mut z) = (0.0, 0.0);
        for &s in &c.signals {
            let p = g.signals.get(s as usize).map_or(Vec3::ZERO, |s| s.position);
            x += p.x;
            z += p.z;
        }
        let (x, z) = (x / n, z / n);
        let mut best = (None, f32::MAX);
        for (r, road) in g.roads.iter().enumerate() {
            let d = ((road.unknown_08[0] - x).powi(2) + (road.unknown_08[1] - z).powi(2)).sqrt();
            if d < best.1 {
                best = (Some(r), d);
            }
        }
        if let Some(r) = best.0 {
            t[r] = k as u16;
        }
    }
    t
}

/// FUN_00504598: the road's longest edge (the first strictly longer, from 0), if any.
pub fn longest_edge(g: &mc3_assets::roadgraph::RoadGraph, road: u16) -> Option<u16> {
    let mut best = 0.0f32;
    let mut found = None;
    for &e in &g.roads.get(road as usize)?.edges {
        let len = g.edges.get(e as usize)?.length_dm;
        if ((best * 10.0) as i32 as i16) < len {
            best = len as f32 * 0.1;
            found = Some(e);
        }
    }
    found
}

/// DAT_0061B1EC: the shot selectors built this session (FUN_0051D070 0x51D1E0 counts one up for every player's
/// director, FUN_00514A88, at each race load; nothing counts down).
pub static SELECTORS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// DAT_0061B1F0: 1 in the executable's data, cleared when an orbit starts (0x51DC84); nothing sets it again.
pub static ORBIT_FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// A player's director built at a race load (FUN_0051D070's count).
pub fn selectors_built(players: u32) {
    SELECTORS.fetch_add(players, std::sync::atomic::Ordering::Relaxed);
}

/// The replay director's shot selector (FUN_0051D070, player +0x44 → +0xFC; docs/formats/replay.md §4): it picks
/// shots from the deck, places them (trackside dollies, chase, crane, car-mounted and the presets, each checked with
/// ray tests), cuts on its rules, holds the finish shot from 2.0–2.5 s before the recorded finish and once a replay may
/// pause it for an orbit. Its shot camera is the replay's view.
#[derive(Clone, Debug)]
pub struct Director {
    /// +0x04: an orbit allowed this replay; +0x08 orbits done.
    pub orbit: bool,
    pub orbits: u32,
    /// +0x10: shots taken.
    pub shots: u32,
    /// +0x14: the road of the edge within 5 m of the car (FUN_005053A0), if any.
    pub road: Option<u16>,
    /// +0x18: the finish shot is up; +0x19 the finish recorded (with its record).
    pub finish_active: bool,
    pub finish: Option<Finish>,
    /// +0x1A: orbiting; +0x1B the director paused the replay; +0x1C the car's fluid flag.
    pub orbiting: bool,
    pub holding: bool,
    pub car_flag: bool,
    /// +0x28: Triangle pressed this frame (FUN_0051D7D8), and the press waiting for the director's next frame.
    pub triangle: bool,
    pub pad_triangle: bool,
    /// +0x30 the shot camera, +0x40 the shot.
    pub camera: ShotCamera,
    pub shot: Shot,
    /// +0x138 / +0x13C the shot's minimum and maximum time, +0x14C occluded time, +0x150 shot time, +0x154 visible.
    pub min: f32,
    pub max: f32,
    pub occluded: f32,
    pub time: f32,
    pub visible: bool,
    /// +0x164: the preset cursor (0..7); +0x168 the next orbit's direction.
    pub preset: usize,
    pub orbit_dir: bool,
    /// DAT_0061B1E8: the orbit cooldown (s).
    pub cooldown: f32,
    pub deck: Deck,
    /// A pause (true, FUN_0051E4D8 → FUN_001BF128) or resume (false, FUN_0051E4F8 → FUN_001BF170(0)) of the replay
    /// for the caller.
    pub request: Option<bool>,
}

impl Default for Director {
    fn default() -> Director {
        Director {
            orbit: false,
            orbits: 0,
            shots: 0,
            road: None,
            finish_active: false,
            finish: None,
            orbiting: false,
            holding: false,
            car_flag: false,
            triangle: false,
            pad_triangle: false,
            camera: ShotCamera::default(),
            shot: Shot::default(),
            // FUN_0051ED10.
            min: f32::from_bits(0x40533333),
            max: 7.0,
            occluded: 0.0,
            time: 0.0,
            visible: true,
            preset: 0,
            orbit_dir: false,
            cooldown: 0.0,
            deck: Deck::new(),
            request: None,
        }
    }
}

/// The game's `rand()` as a unit float (rand() · 2⁻¹⁵).
fn unit(rand: &mut impl FnMut() -> u32) -> f32 {
    (rand() & 0x7FFF) as f32 * 3.0517578e-05
}

impl Director {
    /// FUN_0051EDC8: an on-board shot, when the replay still draws the player's own screen effects (FUN_00514A30): the
    /// deck's current entry is a type 5 or 6 (FUN_005208D8) and the shot camera's mode (+0x98) is 4 or 5.
    pub fn on_board(&self) -> bool {
        self.deck.entries.get(self.deck.cursor).is_some_and(|e| matches!(e.0, 5 | 6)) && matches!(self.camera.shot.mode, 4 | 5)
    }

    /// FUN_0051D2F8 (each frame of the race, outside the replay): with the player's racer finished (+0), not out
    /// (+1) or timed out (+2) and its finish time (+0x0C) at least 3 s, the first such frame keeps the time, the last
    /// checkpoint and the car's matrix; otherwise the record is dropped.
    pub fn record_finish(&mut self, time: Option<f32>, gate: Option<(Vec3, f32)>, car: &CarView) {
        let done = time.is_some_and(|t| 3.0 <= t);
        if !done {
            self.finish = None;
            return;
        }
        if self.finish.is_none()
            && let (Some(t), Some((gate, arrow))) = (time, gate)
        {
            self.finish = Some(Finish { time: t, gate, arrow, pos: car.pos, up: car.rows[1] });
        }
    }

    /// FUN_005053A0(5, routing, car) → the edge's road (+0x10).
    fn road_near(f: &Frame) -> Option<u16> {
        let g = f.graph?;
        let e = g.nearest_edge_in_cell(f.car.pos, 5.0, ROAD_TOLERANCE)?;
        g.edges.get(e as usize).map(|e| e.road)
    }

    /// FUN_0051E888 (from the director's reset FUN_0051BBF8): the finish shot and the fluid flag cleared; with fewer
    /// than 5 selectors built (DAT_0061B1EC), or DAT_0061B1F0 clear, an orbit allowed last time is not allowed now,
    /// else one with rand() · 2⁻¹⁵ > 0.75; otherwise always. The orbits and shots counted from 0, the shot reset
    /// (FUN_00508D98), the road found, the deck reshuffled and the first shot picked.
    pub fn reset(&mut self, selectors: u32, orbit_flag: bool, f: &Frame, rand: &mut impl FnMut() -> u32) {
        self.finish_active = false;
        self.car_flag = false;
        self.pad_triangle = false;
        self.request = None;
        self.orbit = if selectors < 5 || !orbit_flag { !self.orbit && 0.75 < unit(rand) } else { true };
        self.orbits = 0;
        self.shots = 0;
        self.shot.reset();
        self.road = Self::road_near(f);
        self.deck.reset(rand);
        self.next_shot(f, rand);
        self.orbiting = false;
    }

    /// One frame of the director (FUN_0051BD30 → FUN_0051D5E8 in app state 3, or the pause hook FUN_0051BD88 →
    /// FUN_0051D708 while the world is paused): live it runs on the world step; paused, an orbit runs on 1/30 s and
    /// its shot time gains another 1/30 s (FUN_0051ECA0), else it runs on 0.
    pub fn update(&mut self, f: &Frame, rand: &mut impl FnMut() -> u32) {
        if !f.paused {
            self.frame(f.step, f, rand);
        } else if self.orbiting {
            self.frame(ORBIT_STEP, f, rand);
            self.timers(ORBIT_STEP, f.step, true);
        } else {
            self.frame(0.0, f, rand);
        }
    }

    /// FUN_0051D608(dt): the road near the car, the timers, the camera and its visibility, then the cut rules.
    pub fn frame(&mut self, dt: f32, f: &Frame, rand: &mut impl FnMut() -> u32) {
        self.road = Self::road_near(f);
        self.timers(dt, f.step, SHOT_TIME_SPEED < f.car.speed && 1e-6 < dt);
        self.view(dt, f);
        self.direct(f, rand);
    }

    /// FUN_0051ECC0: the shot time runs by `dt` while `moving`; the occluded time by the world step unless visible.
    pub fn timers(&mut self, dt: f32, step: f32, moving: bool) {
        if moving {
            self.time += dt;
        }
        if self.visible {
            self.occluded = 0.0;
        } else {
            self.occluded += step;
        }
    }

    /// FUN_0051E838(dt): the shot camera's update (FUN_00509AB0, the finish shot unsmoothed), then whether the car is
    /// seen from it.
    fn view(&mut self, dt: f32, f: &Frame) {
        self.camera.update(dt, &f.car, f.scene, f.paused, self.finish_active);
        self.visible = self.visible_from(self.camera.eye, f);
    }

    /// FUN_0051EAB8(p): the car (its position + half the bound's top) is seen from `p` when within 100 m and the
    /// segments both ways hit nothing.
    pub fn visible_from(&self, p: Vec3, f: &Frame) -> bool {
        let c = f.car.pos + Vec3::new(0.0, f.car.bound_max.y * 0.5, 0.0);
        (c - p).length_squared() <= 10000.0 && !f.scene.segment(c, p) && !f.scene.segment(p, c)
    }

    /// FUN_0051E540(skip_car): outside modes 4 and 2, whether a 0.25 m sphere at the camera overlaps the level.
    fn embedded(&self, f: &Frame, skip_car: bool) -> bool {
        !matches!(self.shot.mode, 4 | 2) && f.scene.sphere(self.camera.eye, PROBE_SMALL, skip_car).is_some()
    }

    /// FUN_0051EA58: the shot's times (FUN_0051E118), the shot copied into the camera (unless both are car-mounted)
    /// and its timers cleared (FUN_0051ED00).
    fn start_shot(&mut self) {
        (self.min, self.max) = shot_times(self.shot.mode, self.triangle);
        if !(self.shot.mode == 4 && self.camera.shot.mode == 4) {
            self.camera.set(&self.shot);
        }
        self.time = 0.0;
        self.occluded = 0.0;
    }

    /// FUN_0051E5F8: (cut, embedded). Embedded: FUN_0051E540 with the car skipped. Cut when the camera is within 3 m
    /// of the car (shot modes other than 4 / 5), or past the minimum time with the car outside the camera's radius
    /// (FUN_005090D8; the radius is 0 for camera modes 4 / 5), or past the maximum, or the car hidden over 0.3 s.
    pub fn cut_due(&self, f: &Frame) -> (bool, bool) {
        let embedded = self.embedded(f, true);
        let near = (self.camera.eye - f.car.pos).length_squared() < CUT_NEAR_SQ;
        let mut cut = if near && !matches!(self.shot.mode, 4 | 5) {
            true
        } else if self.time < self.min {
            false
        } else {
            self.camera.radius_sq <= (self.camera.target - self.camera.eye).length_squared()
        };
        if self.max < self.time {
            cut = true;
        }
        (MAX_OCCLUDED < self.occluded || cut, embedded)
    }

    /// FUN_0051DCA8: the finish shot is due (not in race type 0x15) once the recorded finish is under 2.5 s away
    /// with the shot's minimum time run, or under 2.0 s.
    pub fn finish_due(&self, f: &Frame) -> bool {
        let Some(fin) = &self.finish else { return false };
        if f.race_type == 0x15 {
            return false;
        }
        let t = fin.time - f.clock;
        (t < FINISH_LEAD && self.min <= self.time) || t < FINISH_LEAD_MIN
    }

    /// FUN_0051DD38: the finish shot by the last checkpoint. From the car's finish matrix 2 up rows up (0.5 and 1 m up
    /// while leaning), pushed out of the level (a 1 m sphere), a 1 m sphere swept toward the checkpoint (+1 m) gives
    /// the camera point B; from 1 m above B down to it gives D, and from D toward the car's finish + (2, 0.3 · Arrow,
    /// 2) gives E. With p = 0.25 and D, E more than √3 apart a dolly from D to E (mode 2), else a look-at from B
    /// (mode 1).
    pub fn finish_shot(&mut self, f: &Frame, rand: &mut impl FnMut() -> u32) {
        let Some(fin) = self.finish else { return };
        let mut a = if f.car.lean { fin.pos + fin.up * 0.5 + Vec3::new(0.0, 1.0, 0.0) } else { fin.pos + fin.up * 2.0 };
        if let Some((n, depth)) = f.scene.sphere(a, 1.0, true) {
            a += n * depth;
        }
        let gate = fin.gate + Vec3::new(0.0, 1.0, 0.0);
        let (b, _) = sweep_to(f.scene, PROBE_LARGE, a, gate);
        let c = Vec3::new(fin.pos.x + 2.0, fin.pos.y + fin.arrow * 0.3, fin.pos.z + 2.0);
        let (d, _) = sweep_to(f.scene, PROBE_LARGE, b + Vec3::new(0.0, 1.0, 0.0), b);
        let (e, _) = sweep_to(f.scene, PROBE_LARGE, d, c);
        if unit(rand) < 0.25 && 3.0 < (d - e).length_squared() {
            self.shot.mode = 2;
            self.shot.dolly.set(d, e);
        } else {
            self.shot.pos = b;
            self.shot.mode = 1;
        }
        self.start_shot();
    }

    /// FUN_0051DB50: when this replay still allows an orbit, the largest clear sphere (12..47 m in 5 m steps,
    /// FUN_00520438) round the car + 1 m: the camera orbits at that radius, level with the car + 1 m, starting along
    /// +x, at π/2 × the car's speed (FUN_005083F0), in alternating directions; mode 7, no zoom; the replay is paused
    /// (frozen time). False (no orbit) when 12 m is not clear.
    pub fn orbit_start(&mut self, f: &Frame) -> bool {
        self.orbiting = true;
        if self.orbits < self.orbit as u32 {
            let c = f.car.pos + Vec3::new(0.0, 1.0, 0.0);
            let mut r = None;
            let mut k = 12;
            while k < 0x33 {
                if f.scene.fixed_sphere(c, k as f32) {
                    break;
                }
                r = Some(k as f32);
                k += 5;
            }
            if let Some(r) = r {
                let t = r / f.car.speed;
                let speed = r * std::f32::consts::PI / (t + t);
                let point = c + Vec3::new(r, 0.0, 0.0);
                self.shot.orbit = Orbit { centre: c, point, speed, radius: (point - c).length(), reverse: self.orbit_dir };
                self.shot.mode = 7;
                self.orbit_dir = !self.orbit_dir;
                self.shot.pos = point;
                self.shot.zoom = false;
                self.start_shot();
                self.holding = true;
                self.request = Some(true);
                self.orbits += 1;
                ORBIT_FLAG.store(false, std::sync::atomic::Ordering::Relaxed);
                return true;
            }
        }
        self.orbiting = false;
        false
    }

    /// FUN_0051D878: the cut rules. Triangle (+0x28) is read (and dropped while orbiting); the finish shot starts when
    /// due and is then held until its camera is embedded; else an orbit past its maximum time ends (the cooldown = its
    /// maximum, the replay resumed), the cooldown runs, the cut test runs and with the cooldown spent an orbit may
    /// start. A cut, Triangle or the fluid flag then: with the flag or after an orbit a look-at from where the camera
    /// is (30 m above the car with the flag), else an embedded camera falls back to car-mounted, else the next shot.
    pub fn direct(&mut self, f: &Frame, rand: &mut impl FnMut() -> u32) {
        if 3 < f.race_state {
            self.triangle = std::mem::take(&mut self.pad_triangle);
        }
        if self.orbiting && self.triangle {
            self.triangle = false;
        }
        if self.finish.is_some() && !self.finish_active && self.finish_due(f) {
            self.finish_active = true;
            self.finish_shot(f, rand);
            self.view(f.step, f);
        }
        let (mut cut, mut embedded, mut orbit_end) = (false, false, false);
        if self.finish_active {
            embedded = self.embedded(f, false);
            cut = embedded;
        } else {
            if !self.orbiting {
                if 0.0 < self.cooldown {
                    self.cooldown -= f.step;
                }
                (cut, embedded) = self.cut_due(f);
            } else if self.max < self.time {
                self.cooldown = self.max;
                orbit_end = true;
                cut = true;
                self.orbiting = false;
                self.holding = false;
                self.request = Some(false);
            }
            if !self.orbiting && self.cooldown < 0.001 {
                self.orbit_start(f);
            }
        }
        let fluid = f.car.in_fluid;
        if !f.paused {
            self.car_flag = fluid;
        }
        if !self.triangle && !fluid {
            if self.orbiting || (!cut && !embedded) {
                return;
            }
        }
        if self.car_flag || orbit_end {
            self.shot.mode = 1;
            self.shot.zoom = true;
            self.shot.pos = self.camera.eye;
            self.shot.high = self.car_flag;
            if self.car_flag {
                self.shot.pos = f.car.pos + Vec3::new(0.0, 30.0, 0.0);
            }
            self.shot.factor = 1.0;
            self.start_shot();
        } else if !embedded {
            self.next_shot(f, rand);
        } else {
            self.shot.mode = 4;
            self.start_shot();
        }
        self.view(f.step, f);
    }

    /// FUN_0051E1C0: up to a deck's worth of tries, each the deck's next type (the replay's first shot skips to a
    /// type 0 or 3) placed, the camera put there (FUN_0051E838(0)) and kept when car-mounted or when the car is seen
    /// and the camera not embedded. Then the FOV factor (+0x8C: 1 for a preset, else 1 + rand) and, placed, the shot
    /// started and the deck entry used; with no placement the shot is car-mounted (the camera keeps its last try).
    pub fn next_shot(&mut self, f: &Frame, rand: &mut impl FnMut() -> u32) {
        let n = self.deck.entries.len();
        let road = self.road;
        let mut ok = false;
        let mut tries = 0;
        while n != 0 {
            tries += 1;
            let mut kind = self.deck.step();
            if self.shots == 0 {
                let mut k = 0;
                while kind != 3 && kind != 0 && k < n {
                    k += 1;
                    kind = self.deck.step();
                }
            }
            ok = match kind {
                0..=2 => {
                    let ok = self.trackside(road, f, rand);
                    if 100.0 < self.shot.dolly.len {
                        let g = self.shot.dolly.goal;
                        let k = if 0.2 < g && g < 0.8 { 0.5 } else { f32::from_bits(0x3DCCCCCD) };
                        self.shot.dolly.slide_from(k, f.car.pos);
                    }
                    self.shot.mode = 2;
                    ok
                }
                3 => {
                    let ok = self.chase(f, rand);
                    self.shot.mode = 1;
                    ok
                }
                4 => {
                    let ok = self.crane(road, f, rand);
                    self.shot.mode = 6;
                    ok
                }
                5 => {
                    self.shot.mode = 4;
                    true
                }
                _ => {
                    self.place_preset(self.preset, rand);
                    self.preset = if 7 < self.preset + 1 { 0 } else { self.preset + 1 };
                    true
                }
            };
            if ok {
                self.start_shot();
                self.view(0.0, f);
                if self.camera.shot.mode != 4 {
                    ok = self.visible_from(self.camera.eye, f) && !self.embedded(f, true);
                }
            }
            if ok || n <= tries {
                break;
            }
        }
        if self.shot.mode == 5 {
            self.shot.factor = 1.0;
            self.shot.zoom = false;
        } else {
            self.shot.zoom = true;
            self.shot.factor = unit(rand) + 1.0;
        }
        if ok {
            self.start_shot();
            self.deck.use_current();
        } else {
            self.shot.mode = 4;
        }
        self.shots += 1;
    }

    /// FUN_0051E748: preset k (mode 5) with a random side (p 0.5).
    pub fn place_preset(&mut self, k: usize, rand: &mut impl FnMut() -> u32) {
        let p = PRESETS[k];
        self.shot.mode = 5;
        self.shot.car_frame = p.car_frame;
        self.shot.offset = Vec3::from(p.offset);
        self.shot.yaw = p.yaw;
        self.shot.pitch = p.pitch;
        self.shot.flip = 0.5 < unit(rand);
    }

    /// FUN_0051F2F8: on a road (not a railway) an intersection's dolly (FUN_0051F8D8: road kinds 1 / 5) if it checks
    /// out (FUN_0051F068); else, with the car's x row not vertical, a side dolly on each side (FUN_0051F630, each
    /// checked), the one against the steering (|steer| > 0.05) dropped, the longer kept.
    pub fn trackside(&mut self, road: Option<u16>, f: &Frame, rand: &mut impl FnMut() -> u32) -> bool {
        if let (Some(r), Some(g)) = (road, f.graph)
            && g.roads.get(r as usize).is_some_and(|x| matches!(x.kind, 1 | 5))
        {
            let mut d = self.shot.dolly;
            let placed = intersection_dolly(g, r, &mut d, rand);
            self.shot.dolly = d;
            if placed && self.check_dolly(&mut d, f) {
                self.shot.dolly = d;
                return true;
            }
            self.shot.dolly = d;
        }
        let x = Vec3::new(f.car.rows[0].x, 0.0, f.car.rows[0].z);
        if x.length() < 0.001 {
            return false;
        }
        let n = x.normalize();
        let mut a = Dolly::default();
        self.side_dolly(n, &mut a, f, rand);
        let mut ok_a = self.check_dolly(&mut a, f);
        let mut b = Dolly::default();
        self.side_dolly(-n, &mut b, f, rand);
        let mut ok_b = self.check_dolly(&mut b, f);
        if 0.05 < f.car.steer.abs() {
            if f.car.steer < 0.0 {
                ok_a = false;
            } else {
                ok_b = false;
            }
        }
        if !ok_a && !ok_b {
            return false;
        }
        self.shot.dolly = if ok_a && !(ok_b && a.len <= b.len) { a } else { b };
        true
    }

    /// FUN_0051F630(side): a dolly from beside the car (60 m to `side`, 0.3 m + rand up) to beside the point 200 m
    /// along −z (60 m to `side`, rand up), each a 1 m sphere swept out from the car's line, the far end a 0.25 m
    /// sphere swept from the near one.
    fn side_dolly(&self, side: Vec3, d: &mut Dolly, f: &Frame, rand: &mut impl FnMut() -> u32) {
        let c = f.car.pos + Vec3::new(0.0, 0.3, 0.0);
        let r1 = unit(rand);
        let s = c + side * SHOT_DISTANCE + Vec3::new(0.0, r1, 0.0);
        let (p1, _) = sweep_to(f.scene, PROBE_LARGE, c, s);
        let r2 = unit(rand);
        let back = c + f.car.rows[2] * -SHOT_AHEAD + Vec3::new(0.0, r2, 0.0);
        let (p2, _) = sweep_to(f.scene, PROBE_LARGE, back, back + side * SHOT_DISTANCE);
        let (p3, _) = sweep_to(f.scene, PROBE_SMALL, p1, p2);
        d.set(p1, p3);
    }

    /// FUN_0051F068(dolly, car): false within 5 m of the start; else the dolly shrunk to what 0.25 m spheres swept
    /// from its middle to each end reach, the camera level with the car (FUN_00508C48(0)) and raised (FUN_00508D68),
    /// and true when the car is seen from there.
    fn check_dolly(&self, d: &mut Dolly, f: &Frame) -> bool {
        let s = d.start;
        let e = s + d.dir * d.len;
        if (f.car.pos - s).length_squared() < 25.0 {
            return false;
        }
        let m = s + d.dir * (d.len * 0.5);
        let (a, _) = sweep_to(f.scene, PROBE_SMALL, m, s);
        let (b, _) = sweep_to(f.scene, PROBE_SMALL, m, e);
        d.set(a, b);
        d.track(0.0, f.car.pos);
        let mut q = d.point();
        let h = Vec3::new(q.x - f.car.pos.x, 0.0, q.z - f.car.pos.z).length();
        q.y += d.height(h);
        self.visible_from(q, f)
    }

    /// FUN_0051FCC8: the chase: from the car + 1 m, the car's z row turned ±(5..10)° about y (FUN_00244F20, the sign
    /// p 0.5), 60 m along −z and 4 m up, a 1 m sphere swept there.
    pub fn chase(&mut self, f: &Frame, rand: &mut impl FnMut() -> u32) -> bool {
        let c = f.car.pos + Vec3::new(0.0, 1.0, 0.0);
        let r1 = unit(rand);
        let r2 = unit(rand);
        let z = f.car.rows[2];
        let deg5 = f32::from_bits(0x3DB2B8C2);
        let mut a = r1 * deg5 + deg5;
        if r2 < 0.5 {
            a = -a;
        }
        let (s, k) = a.sin_cos();
        let zt = Vec3::new(z.z * s + z.x * k, z.y, z.z * k - z.x * s);
        let d = -SHOT_DISTANCE;
        let t = Vec3::new(c.x + zt.x * d, c.y + zt.y * d + 4.0, c.z + zt.z * d);
        self.shot.pos = sweep_to(f.scene, PROBE_LARGE, c, t).0;
        true
    }

    /// FUN_0051FEB0: the crane over the road (FUN_0051FF18), else ahead of the car (FUN_005200D8).
    pub fn crane(&mut self, road: Option<u16>, f: &Frame, rand: &mut impl FnMut() -> u32) -> bool {
        self.shot.crane.hit = false;
        if let (Some(r), Some(g)) = (road, f.graph)
            && self.crane_road(g, r, f)
        {
            return true;
        }
        self.crane_ahead(f, rand)
    }

    /// FUN_0051FF18: over the road's centre (+0x08, at its longest edge's mean height + 4 m): the radius the length of
    /// the edge nearest there (FUN_005053A0, unbounded) up to 20 m, the height what a 1 m sphere swept up by the
    /// crane's last height reaches.
    fn crane_road(&mut self, g: &mc3_assets::roadgraph::RoadGraph, road: u16, f: &Frame) -> bool {
        let Some(e) = longest_edge(g, road) else { return false };
        let r = &g.roads[road as usize];
        let edge = &g.edges[e as usize];
        let y = (g.vertices[edge.from as usize].position.y + g.vertices[edge.to as usize].position.y) * 0.5;
        let centre = Vec3::new(r.unknown_08[0], y, r.unknown_08[1]);
        let Some(near) = g.nearest_edge_in_cell(centre, f32::MAX, ROAD_TOLERANCE) else { return false };
        let y0 = centre.y + 4.0;
        let base = Vec3::new(centre.x, y0, centre.z);
        let len = g.edges[near as usize].length_dm as f32 * 0.1;
        let radius = if len < 20.0 { len } else { 20.0 };
        let (top, _) = sweep_to(f.scene, PROBE_LARGE, base, base + Vec3::new(0.0, self.shot.crane.height, 0.0));
        if top.y < y0 {
            return false;
        }
        self.shot.crane = Crane { radius, height: top.y - y0, centre: base, hit: false };
        true
    }

    /// FUN_005200D8: from the car moved 1..3 m (rand) along its x row and 4 m up, a 1 m sphere swept 40 m along −z;
    /// the crane at the middle with half that reach as its radius when it is at least 12 m, its height what a sphere
    /// swept up by the last height reaches.
    fn crane_ahead(&mut self, f: &Frame, rand: &mut impl FnMut() -> u32) -> bool {
        let mut c = f.car.pos;
        let x = f.car.rows[0];
        if x.x != 0.0 || x.z != 0.0 {
            let len2 = x.z * x.z + x.x * x.x;
            let inv = if 0.0 < len2 { 1.0 / len2.sqrt() } else { 0.0 };
            let r = unit(rand);
            let s = r + r + 1.0;
            c.x += x.x * inv * s;
            c.z += x.z * inv * s;
        }
        c.y += 4.0;
        let (p, _) = sweep_to(f.scene, PROBE_LARGE, c, c - f.car.rows[2] * 40.0);
        let m = (c + p) * 0.5;
        let h = (m - c).length();
        if 12.0 <= h {
            let (top, _) = sweep_to(f.scene, PROBE_LARGE, m, m + Vec3::new(0.0, self.shot.crane.height, 0.0));
            if m.y <= top.y {
                self.shot.crane = Crane { radius: h, height: top.y - m.y, centre: m, hit: false };
                return true;
            }
        }
        false
    }
}

/// FUN_0051F950: at an intersection with a signal controller (graph +0x50) of two or more signals, a dolly between a
/// random signal and the next (each end 1 m in), unless either has state bit 0x20 (never set: FUN_00507EC0's callers pass 1 / 2 / 4 / 8, the files 4); otherwise along
/// the road's longest edge 4 m up (FUN_0051FBC8).
pub fn intersection_dolly(g: &mc3_assets::roadgraph::RoadGraph, road: u16, d: &mut Dolly, rand: &mut impl FnMut() -> u32) -> bool {
    let table = road_controllers(g);
    let ctrl = table.get(road as usize).copied().filter(|&c| c != 0xFF).and_then(|c| g.controllers.get(c as usize));
    if let Some(c) = ctrl
        && 1 < c.signals.len()
    {
        let n = c.signals.len();
        let i = (rand() & 0x7FFF) as usize % n;
        let j = (i + 1) % n;
        let (a, b) = (g.signals.get(c.signals[i] as usize), g.signals.get(c.signals[j] as usize));
        if let (Some(a), Some(b)) = (a, b)
            && a.state & 0x20 == 0
            && b.state & 0x20 == 0
        {
            let (p, q) = (a.position, b.position);
            let u = PROBE_LARGE / (q - p).length();
            d.set(p + (q - p) * u, p + (q - p) * (1.0 - u));
            return true;
        }
    }
    let Some(e) = longest_edge(g, road) else { return false };
    let e = &g.edges[e as usize];
    let up = Vec3::new(0.0, 4.0, 0.0);
    d.set(g.vertices[e.from as usize].position + up, g.vertices[e.to as usize].position + up);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(frames: &[Vec<u8>], size: usize) -> Coder {
        let mut c = Coder::new(CAPACITY);
        c.set_size(size);
        c.open_write();
        for f in frames {
            c.frame_start();
            for &b in f {
                c.write(b);
            }
            c.frame_end();
        }
        c
    }

    fn play(c: &mut Coder, lengths: &[usize]) -> Vec<Vec<u8>> {
        assert!(c.open_read());
        lengths
            .iter()
            .map(|&n| {
                c.frame_start();
                let f = (0..n).map(|_| c.read() as u8).collect();
                c.frame_end();
                f
            })
            .collect()
    }

    #[test]
    fn frames_round_trip_with_masks_and_runs() {
        let mut frames = Vec::new();
        for i in 0..40u8 {
            // Bytes 0..14 the packet (byte 3 changes every 10 frames), 12 raw bytes every 30th frame.
            let mut f = vec![0xFF, 0xFF, 1, i / 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7];
            if i % 30 == 29 {
                f.extend([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
            }
            frames.push(f);
        }
        let mut c = record(&frames, 15);
        assert_eq!(c.frames, 40);
        assert_eq!(&c.stream.bytes()[..4], b"RPY1");
        // Frame 0: the mask of bytes 0, 1, 2 and 14 (big-endian 0x4007), then those bytes.
        assert_eq!(&c.stream.bytes()[4..10], &[0x40, 0x07, 0xFF, 0xFF, 1, 7]);
        let back = play(&mut c, &frames.iter().map(|f| f.len()).collect::<Vec<_>>());
        assert_eq!(back, frames);
        assert!(!c.playing());
    }

    #[test]
    fn a_repeat_run_inserts_its_count_after_the_mask() {
        // Frame 0 sets bytes 0 and 1; frames 1..3 change nothing (mask 0 three times: one run of 3).
        let frames = vec![vec![1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], vec![1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], vec![1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], vec![1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]];
        let c = record(&frames, 15);
        // RPY1, [00 03] 01 02, then the mask-0 run: [80 00] 03 (bit 15 set, count 3).
        assert_eq!(c.stream.bytes(), &[b'R', b'P', b'Y', b'1', 0x00, 0x03, 1, 2, 0x80, 0x00, 3]);
        let mut c = c;
        assert_eq!(play(&mut c, &[15; 4]), frames);
    }

    #[test]
    fn writes_past_the_capacity_are_dropped_and_frames_stop_counting() {
        let mut c = Coder::new(16);
        c.set_size(15);
        c.open_write();
        for i in 0..10u8 {
            c.frame_start();
            for k in 0..15 {
                c.write(i.wrapping_add(k));
            }
            c.frame_end();
        }
        assert!(c.stream.len() <= 16);
        assert!(c.frames < 10);
    }

    #[test]
    fn controls_quantise_as_the_controller_writer() {
        assert_eq!(quantise_unit(1.0), (255, 255.0 * 0.003921569));
        assert_eq!(quantise_unit(0.5).0, 127);
        assert_eq!(quantise_signed(-1.0), (0x81, -127.0 * 0.007874016));
        assert_eq!(quantise_signed(0.999).0, 126);
        let mut c = Coder::new(CAPACITY);
        c.set_size(15);
        c.open_write();
        c.frame_start();
        c.write_u16(0xFFFF);
        c.write_u16(1092);
        let live = write_controls(&mut c, &Controls { throttle: 0.7, steer: -0.3, handbrake: true, nitro: true, manual: true, stick_y: 0.5, reset: true, ..Default::default() });
        c.frame_end();
        assert!(c.open_read());
        c.frame_start();
        assert_eq!((c.read_u16(), c.read_u16()), (0xFFFF, 1092));
        let back = read_controls(&mut c, 0.0);
        assert_eq!((back.throttle, back.steer, back.stick_y), (live.throttle, live.steer, live.stick_y));
        assert!(back.handbrake && back.nitro && back.manual && !back.horn);
        // The PC-only reset rides in the action flags' top bit, outside every bit the game sets.
        assert!(live.reset && back.reset);
        assert_eq!(quantise_warp(2.0), 0xFFFF);
        assert_eq!(quantise_step(1.0 / 60.0), 1092);
    }

    #[test]
    fn position_checks_every_thirty_frames_and_flag_a_desync() {
        let mut r = Recorder::new();
        r.start_recording(1, 1234);
        for i in 0..60 {
            r.frame_start();
            r.coder.write_u16(0);
            r.frame_end(Vec3::new(i as f32, 0.0, 0.0));
        }
        assert!(r.start_playback());
        let mut ends = Vec::new();
        for i in 0..60 {
            assert!(r.frame_start());
            r.coder.read_u16();
            let p = if i < 40 { i as f32 } else { -1.0 };
            ends.push(r.frame_end(Vec3::new(p, 0.0, 0.0)));
        }
        assert!(r.desync);
        assert_eq!(r.desync_at.map(|d| d.0), Some(59));
        assert_eq!(ends.last(), Some(&FrameEnd::Exhausted));
        assert!(!r.frame_start());
    }

    #[test]
    fn the_replay_menu_lists_the_state_three_items() {
        let labels = |c: &MenuContext| menu_items(c).into_iter().map(|i| i.label).collect::<Vec<_>>();
        let c = MenuContext { replay: true, ..Default::default() };
        assert_eq!(labels(&c), ["ContinueReplay", "RestartReplay", "RestartRace", "NextRace", "CM_Options", "GE_EXIT_TO_MC3FE"]);
        let c = MenuContext { replay: true, ended: true, career: true, ..Default::default() };
        assert_eq!(labels(&c), ["RestartReplay", "RestartRace", "StartCruise", "CM_Options", "GE_EXIT_TO_MC3FE"]);
    }

    #[test]
    fn the_race_over_menu_offers_the_career_branch() {
        use crate::pause::{Action, RaceFlags};
        let labels = |c: &MenuContext| menu_items(c).into_iter().map(|i| i.label.to_string()).collect::<Vec<_>>();
        // An arcade race: Restart, Next Race, Instant Replay, Options, Change Vehicle, Go to Menus.
        let c = MenuContext::default();
        assert_eq!(labels(&c), ["RestartRace", "NextRace", "InstantReplay", "CM_Options", "CM_ChangeVehicle", "GE_EXIT_TO_MC3FE"]);
        // A career race lost: Restart, Look For Other Races (`StartCruise`), the garage.
        let c = MenuContext { career: true, ..Default::default() };
        assert_eq!(labels(&c), ["RestartRace", "InstantReplay", "StartCruise", "CM_Options", "SD_Garage", "GE_EXIT_TO_MC3FE"]);
        // Won: the constructor's label, Tokyo's in Tokyo.
        let c = MenuContext { career: true, won: true, ..Default::default() };
        assert_eq!(labels(&c), ["ContinueCareer", "InstantReplay", "CM_Options", "SD_Garage", "GE_EXIT_TO_MC3FE"]);
        let c = MenuContext { career: true, won: true, tokyo: true, ..Default::default() };
        assert_eq!(labels(&c)[0], "ContinueTokyoChallenge");
        // With the hookman's next race the label item reads `LookForOtherRaces`.
        let c = MenuContext { career: true, won: true, hookman: Some("Continue Racing X ".into()), ..Default::default() };
        let items = menu_items(&c);
        assert_eq!((items[0].action, items[1].label.as_ref(), items[1].action), (Action::ContinueHookman, "LookForOtherRaces", Action::ContinueLabel));
        // A tournament's race (FUN_004A7400's flags), lost: its flag +6 keeps the branch.
        let flags = RaceFlags { label: Some("ContinueTournament"), restart: false, restart_tournament: true, career_continue: true, flag8: false, replay: false, ..Default::default() };
        let c = MenuContext { career: true, flags, ..Default::default() };
        assert_eq!(labels(&c), ["ContinueTournament", "RestartTournament", "InstantReplay", "StartCruise", "CM_Options", "SD_Garage", "GE_EXIT_TO_MC3FE"]);
    }

    /// A level with nothing in it but, optionally, a wall: spheres of `wall` radius or more and segments crossing
    /// x = `wall` hit.
    struct Level {
        wall: f32,
    }

    impl Scene for Level {
        fn sphere(&self, _: Vec3, radius: f32, _: bool) -> Option<(Vec3, f32)> {
            (self.wall <= radius).then_some((Vec3::Y, radius - self.wall))
        }
        fn sweep(&self, _: f32, from: Vec3, to: Vec3) -> Option<f32> {
            ((from.x - self.wall) * (to.x - self.wall) < 0.0).then(|| (self.wall - from.x) / (to.x - from.x))
        }
        fn segment(&self, from: Vec3, to: Vec3) -> bool {
            (from.x - self.wall) * (to.x - self.wall) < 0.0
        }
    }

    const OPEN: Level = Level { wall: f32::INFINITY };

    fn car(speed: f32) -> CarView {
        CarView { pos: Vec3::new(10.0, 2.0, -5.0), rows: [Vec3::X, Vec3::Y, Vec3::Z], speed, steer: 0.0, in_fluid: false, lean: false, bound_min: Vec3::new(-1.0, 0.25, -2.0), bound_max: Vec3::new(1.0, 1.25, 2.0), rider: None }
    }

    #[test]
    fn a_thrown_riders_point_pulls_the_target() {
        // FUN_00509AB0: x and z the mean; y the mean of the car's and the higher of the two.
        let mut c = car(20.0);
        assert_eq!(shot_target(&c, false), c.pos);
        c.rider = Some(Vec3::new(14.0, 5.0, -9.0));
        assert_eq!(shot_target(&c, false), Vec3::new(12.0, 3.5, -7.0));
        c.rider = Some(Vec3::new(14.0, 0.5, -9.0));
        assert_eq!(shot_target(&c, false), Vec3::new(12.0, 2.0, -7.0));
        // Not for the camera 30 m above the car (+0x111).
        assert_eq!(shot_target(&c, true), c.pos);
        // The look-at camera aims at the moved target, lifted by 1.5 × the bound's height.
        let mut cam = ShotCamera::default();
        cam.set(&Shot { pos: Vec3::new(18.0, 2.0, 20.0), mode: 1, ..Shot::default() });
        cam.update(1.0 / 60.0, &c, &OPEN, false, true);
        assert_eq!(cam.target, Vec3::new(12.0, 2.0, -7.0));
        let at = cam.target + Vec3::new(0.0, c.lift(), 0.0);
        assert!((-cam.rows[2] - (at - cam.eye).normalize()).length() < 1e-5);
    }

    fn frame(scene: &dyn Scene, car: CarView) -> Frame<'_> {
        Frame { car, scene, graph: None, step: 1.0 / 60.0, paused: false, race_state: 4, clock: 0.0, race_type: 7 }
    }

    /// A `rand()` that returns the given values in turn (then 0).
    fn draws(v: &[u32]) -> impl FnMut() -> u32 + '_ {
        let mut i = 0;
        move || {
            i += 1;
            v.get(i - 1).copied().unwrap_or(0)
        }
    }

    #[test]
    fn director_deck_and_times() {
        let d = Deck::new();
        assert_eq!(d.entries.iter().map(|e| e.0).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5, 6, 6, 6, 6, 0]);
        assert_eq!(shot_times(0, false), (2.3, f32::from_bits(0x40299999)));
        assert_eq!(shot_times(4, false), (2.0, 3.0));
        assert_eq!(shot_times(2, false), (2.5, 3.0));
        assert_eq!(shot_times(2, true), (3.3, 7.0));
        let mut r = crate::sound::GameRand::new(1);
        let mut rand = || r.next();
        let f = frame(&OPEN, car(20.0));
        let mut dir = Director::default();
        dir.reset(1, false, &f, &mut rand);
        // The first shot is a trackside dolly (type 0) or a chase (type 3), placed in the open.
        assert!(dir.shot.mode == 2 || dir.shot.mode == 1, "mode {}", dir.shot.mode);
        assert_eq!(dir.camera.shot.mode, dir.shot.mode);
        assert_eq!(dir.shots, 1);
        assert_eq!(dir.deck.entries.iter().map(|e| e.1).sum::<u32>(), 1);
        assert!(dir.visible);
        // Past the maximum time a cut picks the next shot.
        dir.timers(dir.max + 0.1, 1.0 / 60.0, true);
        assert!(dir.cut_due(&f).0);
        dir.cooldown = 10.0;
        dir.direct(&f, &mut rand);
        assert_eq!(dir.shots, 2);
    }

    #[test]
    fn chase_and_crane_placements() {
        let f = frame(&OPEN, car(20.0));
        let mut dir = Director::default();
        // FUN_0051FCC8: r1 = 0x4000 (half): 7.5°; r2 = 0 (< 0.5): negated. 60 m along −z of the turned z row, 1 + 4 m up.
        assert!(dir.chase(&f, &mut draws(&[0x4000, 0])));
        let a = -(0.5 * 0.08726646f32 + 0.08726646);
        let p = dir.shot.pos - f.car.pos;
        assert!((p.y - 5.0).abs() < 1e-5);
        assert!((p.x - (-60.0 * a.sin())).abs() < 1e-3 && (p.z - (-60.0 * a.cos())).abs() < 1e-3, "{p:?}");
        // FUN_005200D8: 1 + 2·0.5 = 2 m along x, 4 m up; 40 m along −z reached, the crane at its middle (radius 20) with
        // the last height (5).
        assert!(dir.crane(None, &f, &mut draws(&[0x4000])));
        let c = dir.shot.crane;
        assert_eq!(c.radius, 20.0);
        assert_eq!(c.height, 5.0);
        assert!((c.centre - (f.car.pos + Vec3::new(2.0, 4.0, -20.0))).length() < 1e-5, "{c:?}");
        // A wall 10 m along x stops the probe sideways only: the crane still goes ahead.
        let wall = Level { wall: 0.0 };
        let f2 = frame(&wall, car(20.0));
        assert!(dir.crane(None, &f2, &mut draws(&[0])));
        // The crane camera swings to the far side of the centre, on the dome.
        let mut cam = ShotCamera::default();
        cam.shot.mode = 6;
        cam.shot.crane = Crane { radius: 20.0, height: 5.0, centre: f.car.pos + Vec3::new(0.0, 4.0, -10.0), hit: false };
        cam.update(0.0, &f.car, &OPEN, false, false);
        let e = cam.eye - cam.shot.crane.centre;
        assert!((e.z - -10.0).abs() < 1e-4 && e.x.abs() < 1e-4, "{e:?}");
        assert!((e.y - 5.0 * (300.0f32 / 400.0).sqrt()).abs() < 1e-4);
    }

    /// FUN_0051EDC8: both the deck's entry (5 / 6) and the camera's mode (4 / 5) must be on board.
    #[test]
    fn on_board_shots() {
        let mut dir = Director::default();
        dir.deck.cursor = 5;
        dir.camera.shot.mode = 4;
        assert!(dir.on_board());
        dir.camera.shot.mode = 2;
        assert!(!dir.on_board());
        dir.camera.shot.mode = 5;
        dir.deck.cursor = 4;
        assert!(!dir.on_board());
    }

    #[test]
    fn trackside_and_mounted_placements() {
        let f = frame(&OPEN, car(20.0));
        let mut dir = Director::default();
        // FUN_0051F630 on each side: rand 0 / 0 then 0x4000 / 0x4000; both check out, equal lengths keep the second.
        assert!(dir.trackside(None, &f, &mut draws(&[0, 0, 0x4000, 0x4000])));
        let d = dir.shot.dolly;
        let c = f.car.pos + Vec3::new(0.0, 0.3, 0.0);
        assert!((d.start - (c + Vec3::new(-60.0, 0.5, 0.0))).length() < 1e-4, "{d:?}");
        assert!((d.len - 200.0).abs() < 1e-3);
        // The camera is level with the car (fraction 0) and sees it.
        assert!(d.settled && d.p == 0.0);
        // Steering left (positive) drops the −x side.
        let mut f3 = frame(&OPEN, car(20.0));
        f3.car.steer = 0.5;
        assert!(dir.trackside(None, &f3, &mut draws(&[0, 0, 0, 0])));
        assert!(0.0 < dir.shot.dolly.start.x - f.car.pos.x);
        // A long dolly starts 0.1 off and slides in.
        let mut d = Dolly::default();
        d.set(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -200.0));
        d.slide_from(0.1, Vec3::new(0.0, 0.0, -100.0));
        assert!((d.p - 0.6).abs() < 1e-6 || (d.p - 0.4).abs() < 1e-6);
        d.track(1.0, Vec3::new(0.0, 0.0, -100.0));
        assert!((d.p - 0.5).abs() > 0.05 && !d.settled);
        assert_eq!(d.height(3.0), 4.0);
        assert_eq!(d.height(6.0), 2.0);
        assert_eq!(d.height(9.0), 2.0);
        // FUN_0050A558: on the roof (2 half heights up), 0.4 half lengths forward (−z).
        let mut cam = ShotCamera::default();
        cam.shot.mode = 4;
        cam.update(0.0, &f.car, &OPEN, false, false);
        assert!((cam.eye - (f.car.pos + Vec3::new(0.0, 1.0, -0.8))).length() < 1e-5);
        assert!(cam.hides_car());
        // Preset 1 (yaw 180°, pitch −20°): 1.6 half lengths ahead (the z row points back), 3.3 half heights up, turned to
        // look back at the car and 20° down.
        dir.place_preset(1, &mut draws(&[0]));
        // FUN_0051E1C0 leaves a preset unzoomed with factor 1.
        dir.shot.zoom = false;
        let mut cam = ShotCamera::default();
        cam.set(&dir.shot);
        cam.update(0.0, &f.car, &OPEN, false, false);
        let e = cam.eye - f.car.pos;
        assert!((e - Vec3::new(0.0, 0.5 * f32::from_bits(0x40533333), 2.0 * f32::from_bits(0xBFCCCCCD))).length() < 1e-4, "{e:?}");
        assert_eq!(cam.fov, 60.0);
        assert!((cam.rows[2] - Vec3::new(0.0, 20f32.to_radians().sin(), -20f32.to_radians().cos())).length() < 1e-5, "{:?}", cam.rows);
    }

    #[test]
    fn finish_shot_starts_before_the_recorded_finish() {
        let mut f = frame(&OPEN, car(20.0));
        let mut dir = Director::default();
        dir.record_finish(Some(2.0), Some((Vec3::ZERO, 4.0)), &f.car);
        assert!(dir.finish.is_none());
        dir.record_finish(Some(40.0), Some((Vec3::new(0.0, 0.0, -30.0), 4.0)), &f.car);
        assert_eq!(dir.finish.map(|x| x.time), Some(40.0));
        // Under 2.0 s always; under 2.5 s once the shot's minimum has run.
        dir.min = 2.0;
        dir.time = 0.0;
        f.clock = 37.9;
        assert!(!dir.finish_due(&f));
        f.clock = 37.6;
        assert!(!dir.finish_due(&f));
        dir.time = 2.0;
        assert!(dir.finish_due(&f));
        dir.time = 0.0;
        f.clock = 38.1;
        assert!(dir.finish_due(&f));
        f.race_type = 0x15;
        assert!(!dir.finish_due(&f));
        f.race_type = 7;
        // In the open the camera point is the checkpoint + 1 m; rand ≥ 0.25 holds a look-at there.
        dir.finish_shot(&f, &mut draws(&[0x4000]));
        assert_eq!(dir.shot.mode, 1);
        assert_eq!(dir.camera.eye, Vec3::new(0.0, 1.0, -30.0));
        // rand < 0.25: a dolly from there toward the finish + (2, 0.3 · Arrow, 2).
        dir.finish_shot(&f, &mut draws(&[0]));
        assert_eq!(dir.shot.mode, 2);
        let d = dir.shot.dolly;
        assert_eq!(d.start, Vec3::new(0.0, 1.0, -30.0));
        let end = d.start + d.dir * d.len;
        assert!((end - (f.car.pos + Vec3::new(2.0, 1.2, 2.0))).length() < 1e-3, "{end:?}");
        // The finish shot is held while the camera is clear.
        dir.finish_active = true;
        dir.shots = 5;
        let shots = dir.shots;
        dir.timers(10.0, 1.0 / 60.0, true);
        dir.direct(&f, &mut draws(&[]));
        assert_eq!(dir.shots, shots);
    }

    #[test]
    fn the_orbit_freezes_time_for_its_maximum() {
        // The clearest sphere round the car: 47 m in the open, 27 m with a wall at 30 m.
        let walled = Level { wall: 30.0 };
        let f = frame(&walled, car(20.0));
        let mut dir = Director { orbit: true, ..Default::default() };
        assert!(dir.orbit_start(&f));
        assert_eq!(dir.shot.orbit.radius, 27.0);
        assert_eq!(dir.shot.mode, 7);
        assert_eq!(dir.request, Some(true));
        assert!(dir.orbiting && dir.holding);
        // Speed π/2 · v; a 1/30 s step turns by 0.13 · speed / 30 / radius.
        let o = dir.shot.orbit;
        assert!((o.speed - std::f32::consts::FRAC_PI_2 * 20.0).abs() < 1e-3);
        let mut o2 = o;
        o2.step(ORBIT_STEP);
        let a = (o2.point - o2.centre).z.atan2((o2.point - o2.centre).x).abs();
        assert!((a - ORBIT_RATE * o.speed * ORBIT_STEP / 27.0).abs() < 1e-5);
        // One orbit per replay.
        let mut once = Director { orbit: true, orbits: 1, ..Default::default() };
        assert!(!once.orbit_start(&f));
        // Paused, each frame adds 1/30 s live (the car is moving) and 1/30 s more (FUN_0051ECA0): past 3 s on the 46th.
        let f = Frame { paused: true, ..frame(&OPEN, car(20.0)) };
        let mut dir = Director { orbit: true, ..Default::default() };
        let mut rand = draws(&[]);
        assert!(dir.orbit_start(&f));
        dir.request = None;
        let mut n = 0;
        while dir.request.is_none() && n < 200 {
            n += 1;
            dir.update(&f, &mut rand);
        }
        assert_eq!(n, 46);
        assert_eq!(dir.request, Some(false));
        assert!(!dir.orbiting && !dir.holding);
        assert_eq!(dir.cooldown, 3.0);
        // After the orbit, a look-at from where the orbit stopped.
        assert_eq!(dir.shot.mode, 1);
        // The cooldown keeps the next orbit away (and this replay has had its one).
        assert!(!dir.orbit_start(&frame(&OPEN, car(20.0))));
    }

    #[test]
    fn a_shot_moves_the_traffic_draw_distance_with_its_fov() {
        // FUN_00509160 puts 200 back; FUN_0050A970 moves it only when the FOV changes.
        let mut cam = ShotCamera::default();
        cam.set(&Shot::default());
        assert_eq!(cam.traffic_draw, Some(200.0));
        cam.set_fov(60.0);
        assert_eq!(cam.traffic_draw, Some(230.0));
        cam.traffic_draw = Some(1.0);
        cam.set_fov(60.0);
        assert_eq!(cam.traffic_draw, Some(1.0));
        cam.set_fov(75.0);
        assert_eq!(cam.traffic_draw, Some(200.0));
    }

    #[test]
    fn shot_camera_fov_and_distance() {
        assert_eq!(approach(20.0, 20.0), 20.0);
        assert!((approach(20.0, 10.0) - (10.0 + 0.7 * 0.25)).abs() < 1e-6);
        assert!((approach(7.5, 25.0) - (25.0 - 0.7)).abs() < 1e-5);
        assert_eq!(zoom_fov(0.0, 1.0), 75.0);
        assert_eq!(zoom_fov(400.0, 4.0), 6.0);
        let d = 30.0f32;
        let want = (d * 0.05 + 90.0 / (d * 0.2345 + 1.0) + (d / 12.0).sin() * 1.7 + (105.0 - d) * 0.3) / 1.5;
        assert!((zoom_fov(d, 1.5) - want).abs() < 1e-5);
        let r = look_rows(Vec3::new(0.0, 0.0, -1.0));
        assert_eq!(r, [Vec3::X, Vec3::Y, Vec3::Z]);
        assert_eq!(PRESETS[4].offset[0], 1.65);
        assert!(PRESETS[5].car_frame && PRESETS[4].car_frame && !PRESETS[7].car_frame);
    }

    /// The stream holds the same driving time at any frame rate, the game's at its own 25 a second.
    #[test]
    fn the_stream_lasts_as_long_at_any_frame_rate() {
        let seconds = |rate: u32| {
            let mut r = Recorder::new();
            r.start_recording(1, 1);
            let mut frames = 0u32;
            loop {
                r.frame_start();
                for k in 0..packet_size(1) {
                    r.coder.write((frames as usize * 7 + k) as u8);
                }
                r.frame_end(Vec3::ZERO);
                r.stretch(1.0 / rate as f32, 1.0 / 25.0);
                if !r.coder.stream.not_at_cap() || r.coder.stream.cap < r.coder.stream.len() + 64 {
                    return (frames as f32 / rate as f32, r.coder.stream.cap);
                }
                frames += 1;
            }
        };
        let (game, cap) = seconds(25);
        assert_eq!(cap, CAPACITY);
        for rate in [60, 144, 240] {
            assert!((seconds(rate).0 / game - 1.0).abs() < 0.01, "{rate}: {} against {game}", seconds(rate).0);
        }
    }
}

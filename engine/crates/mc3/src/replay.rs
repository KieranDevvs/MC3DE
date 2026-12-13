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
}

impl Recorder {
    pub fn new() -> Recorder {
        Recorder { coder: Coder::new(CAPACITY), show_text: true, seeds: Seeds::default(), check: 0, desync: false, desync_at: None }
    }

    /// FUN_001BED30 (the play state's enter, through FUN_001BB188): the stream emptied and opened for writing in mode 1
    /// with the packet size for `players`, then the simulation seed stepped (`seed`, already done by the caller's
    /// `engine_sound::replay_reseed`) and kept.
    pub fn start_recording(&mut self, players: usize, seed: u32) {
        self.coder.set_size(packet_size(players));
        self.coder.open_write();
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

/// The replay menu FUN_0035A9C0 builds in state 3 (heading `Replay`, FUN_00346FD8(0x656B3C)), offline: what it
/// tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuContext {
    /// R+0x38: the replay ended (the heading label becomes `EndReplay`, FUN_00339020(…, 0x656B5F)).
    pub ended: bool,
    /// Career (DAT_00619B00 == 2).
    pub career: bool,
    /// Started from the race editor (DAT_00616467).
    pub editor: bool,
    /// An editor session (session +0x48 with +0x50 < 2).
    pub editor_session: bool,
    pub flags: crate::pause::RaceFlags,
}

/// The offline state-3 items of FUN_0035A9C0 (labels and actions): `ContinueReplay` while not ended, `RestartReplay`,
/// then (outside career, or in career without the pause object's +0x21C / flag +6, the engine's case) flag +5 →
/// `RestartRace`, flag +7 → `RestartTournament`, outside career and the editor `NextRace`, in career with flag +4
/// `StartCruise` (0x14), `CM_Options`, an editor session's `GE_EXIT_TO_RE`, and with flag +0x0C outside the editor
/// `GE_EXIT_TO_MC3FE`. The state-3 guards drop View Replay, the garage and Change Vehicle.
pub fn menu_items(c: &MenuContext) -> Vec<crate::pause::Item> {
    use crate::pause::{Action, Item};
    let mut v = Vec::new();
    let mut push = |label: &'static str, action| v.push(Item { label: label.into(), action, value: false });
    if !c.ended {
        push("ContinueReplay", Action::ContinueReplay);
    }
    push("RestartReplay", Action::RestartReplay);
    if c.flags.restart {
        push("RestartRace", Action::Restart);
    }
    if c.flags.restart_tournament {
        push("RestartTournament", Action::RestartTournament);
    }
    if !c.career && !c.editor {
        push("NextRace", Action::NextRace);
    }
    if c.career && c.flags.look_for_racers {
        push("StartCruise", Action::LookForRacers);
    }
    push("CM_Options", Action::Options);
    if c.editor_session {
        push("GE_EXIT_TO_RE", Action::RaceEditor);
    }
    if !c.editor && c.flags.menus {
        push("GE_EXIT_TO_MC3FE", Action::Menus);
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

/// The director's camera mode for a deck type (FUN_0051E1C0): 0..2 trackside dolly → 2, 3 chase → 1, 4 crane → 6,
/// 5 car-mounted → 4, 6 preset → 5.
pub fn shot_mode(kind: u32) -> u32 {
    match kind {
        0..=2 => 2,
        3 => 1,
        4 => 6,
        5 => 4,
        _ => 5,
    }
}

/// The replay director's shot selector (FUN_0051D070, player +0x44 → +0xFC) as far as the port runs it: the orbit
/// chance, the deck, the shot's mode and times, its timers and the cut test. The shots' placement (ray tests, road
/// nodes, the presets DAT_006F43B0) and how a shot camera becomes the view are not ported (GU-122): the view stays
/// the chase camera.
#[derive(Clone, Debug, Default)]
pub struct Director {
    /// +0x04: an orbit allowed this replay.
    pub orbit: bool,
    /// +0x10: shots taken.
    pub shots: u32,
    /// +0x28: Triangle pressed (a forced chase cut, the long shot times).
    pub triangle: bool,
    /// +0xA8: the shot camera's mode; +0x8C its speed factor.
    pub mode: u32,
    pub factor: f32,
    /// +0x138 / +0x13C: the shot's minimum and maximum time.
    pub min: f32,
    pub max: f32,
    /// +0x14C occluded time, +0x150 shot time, +0x154 visible.
    pub occluded: f32,
    pub time: f32,
    pub visible: bool,
    /// +0x164: the preset cursor (0..7).
    pub preset: u32,
    pub deck: Deck,
}

/// +0x134: a cut when the shot camera comes within 3 m (9.0 = 3²) of the car.
pub const CUT_NEAR_SQ: f32 = 9.0;
/// +0x148: the longest the car may be hidden.
pub const MAX_OCCLUDED: f32 = 0.3;
/// The shot camera's +0x24 radius² (FUN_005090D8): 135².
pub const SHOT_RADIUS_SQ: f32 = 18225.0;
/// FUN_0051D608: the shot time runs while the car's speed (+0xB0) is above this.
pub const SHOT_TIME_SPEED: f32 = 1.38;

impl Director {
    /// FUN_0051E888 (from the director's reset FUN_0051BBF8): with fewer than 5 selectors built (DAT_0061B1EC), or
    /// DAT_0061B1F0 clear, an orbit allowed last replay is not allowed this one, else one with rand() · 2⁻¹⁵ > 0.75;
    /// otherwise always. The shots counted from 0, the deck reshuffled and the first shot picked.
    pub fn reset(&mut self, selectors: u32, orbit_flag: bool, rand: &mut impl FnMut() -> u32) {
        self.triangle = false;
        // The visibility test FUN_0051E838 (two ray tests) is not ported: the car is taken as visible (GU-122).
        self.visible = true;
        self.orbit = if selectors < 5 || !orbit_flag {
            !self.orbit && 0.75 < rand() as f32 * 3.0517578e-05
        } else {
            true
        };
        self.shots = 0;
        self.deck.reset(rand);
        self.next_shot(rand);
    }

    /// FUN_0051E1C0: the deck stepped (the replay's first shot skips to a type 0 or 3, at most 11 steps), the shot's
    /// mode, its speed factor (+0x8C: 1 for a preset, else 1 + rand() · 2⁻¹⁵), the entry used and the times set.
    /// Each shot's placement is taken as found (its tests are not ported, GU-122).
    pub fn next_shot(&mut self, rand: &mut impl FnMut() -> u32) {
        let n = self.deck.entries.len();
        let mut kind = self.deck.step();
        if self.shots == 0 {
            let mut k = 0;
            while kind != 3 && kind != 0 && k < n {
                k += 1;
                kind = self.deck.step();
            }
        }
        self.mode = shot_mode(kind);
        if kind == 6 {
            self.preset = (self.preset + 1) % 8;
        }
        self.factor = if self.mode == 5 { 1.0 } else { rand() as f32 * 3.0517578e-05 + 1.0 };
        self.deck.use_current();
        self.shots += 1;
        self.start_shot();
    }

    /// A shot's timers cleared and its times set (FUN_0051EA58 → FUN_0051E118).
    fn start_shot(&mut self) {
        (self.min, self.max) = shot_times(self.mode, self.triangle);
        self.time = 0.0;
        self.occluded = 0.0;
    }

    /// FUN_0051ECC0: the shot time runs by `dt` while `moving`; the occluded time by the frame's step unless visible.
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

    /// FUN_0051E5F8: cut when the camera is within 3 m of the car (not car-mounted / preset), or past the minimum
    /// time with the car outside the shot's radius (not modes 4 / 5), or past the maximum, or hidden too long.
    pub fn cut_due(&self, camera_to_car_sq: f32) -> bool {
        let mounted = self.mode == 4 || self.mode == 5;
        let mut cut = false;
        if camera_to_car_sq < CUT_NEAR_SQ && !mounted {
            cut = true;
        } else if self.min <= self.time {
            cut = !mounted && SHOT_RADIUS_SQ <= camera_to_car_sq;
        }
        cut || self.max < self.time || MAX_OCCLUDED < self.occluded
    }

    /// One frame of FUN_0051D878 without the finish shot and the orbit (GU-122): Triangle forces a chase cut (mode 1,
    /// the long times), else a due cut picks the next shot. Returns whether the shot changed.
    pub fn update(&mut self, camera_to_car_sq: f32, rand: &mut impl FnMut() -> u32) -> bool {
        // FUN_0051E118 reads +0x28 for the times; where the game clears it is not traced (cleared here after use).
        if self.triangle {
            self.mode = 1;
            self.start_shot();
            self.triangle = false;
            return true;
        }
        if self.cut_due(camera_to_car_sq) {
            self.next_shot(rand);
            return true;
        }
        false
    }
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
        let live = write_controls(&mut c, &Controls { throttle: 0.7, steer: -0.3, handbrake: true, nitro: true, manual: true, stick_y: 0.5, ..Default::default() });
        c.frame_end();
        assert!(c.open_read());
        c.frame_start();
        assert_eq!((c.read_u16(), c.read_u16()), (0xFFFF, 1092));
        let back = read_controls(&mut c, 0.0);
        assert_eq!((back.throttle, back.steer, back.stick_y), (live.throttle, live.steer, live.stick_y));
        assert!(back.handbrake && back.nitro && back.manual && !back.horn);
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
        let c = MenuContext::default();
        assert_eq!(labels(&c), ["ContinueReplay", "RestartReplay", "RestartRace", "NextRace", "CM_Options", "GE_EXIT_TO_MC3FE"]);
        let c = MenuContext { ended: true, career: true, ..Default::default() };
        assert_eq!(labels(&c), ["RestartReplay", "RestartRace", "StartCruise", "CM_Options", "GE_EXIT_TO_MC3FE"]);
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
        let mut dir = Director::default();
        dir.reset(0, false, &mut rand);
        assert!(dir.visible);
        // The first shot is a trackside dolly (type 0) or a chase (type 3).
        assert!(dir.mode == 2 || dir.mode == 1);
        assert_eq!(dir.shots, 1);
        assert_eq!(dir.deck.entries.iter().map(|e| e.1).sum::<u32>(), 1);
        dir.timers(dir.max + 0.1, 1.0 / 60.0, true);
        assert!(dir.cut_due(100.0));
        assert!(dir.update(100.0, &mut rand));
        assert_eq!(dir.shots, 2);
    }
}
